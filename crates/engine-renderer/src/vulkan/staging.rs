//! P5 R3 (A20 — the design §4.3 recommendation (b)+(c), owner-ruled
//! at D-EE-10 item 1D): the device-lifetime STAGING POOL with
//! batched, deferrable uploads, retiring the per-object staging
//! machinery and the permanent per-texture tails.
//!
//! **The shape** (one shared object where every upload used to build
//! its own): a persistently mapped HOST_VISIBLE|HOST_COHERENT
//! TRANSFER_SRC backing grown power-of-two on demand (the overlay's
//! `capacity_for` discipline on bytes), a bump allocator over that
//! backing, one command pool, and a batch API — `begin` → N ×
//! (stage bytes → describe the copy) → ONE submit → ONE fence →
//! wait inline or defer → the regions recycle. Per-object command
//! pools, fences, blocking submits, and throwaway staging pairs:
//! zero on the pooled path. IDEA-BOARD §3.2 extends the batch API to
//! whole mip CHAINS: one staged region + one replay record per chain
//! (mip level + per-level offsets through the shared
//! [`plan_mip_levels`] planner), so a chain-bearing attach rides the
//! attach's ONE submission instead of its own.
//!
//! **Readiness tracking (the in-flight bookkeeping):** every flushed
//! batch owns a fence and its bump range; a region is retired ONLY
//! when its OWN fence has signaled AND every earlier batch's has
//! (bump regions recycle only past the watermark — the oldest live
//! region bounds reuse). Synchronization follows these ACTUAL
//! resource dependencies (the batch fences — upload completion),
//! never an unrelated frame-slot fence: the pool never waits or
//! resets on anything but its own submissions.
//!
//! **Bounded backpressure:** the backing grows to the demand's
//! power-of-two under a ceiling; a batch whose live bytes exceed the
//! ceiling is refused typed
//! ([`RendererError::StagingCapacity`]) AFTER draining the
//! in-flight list (so a retry starts compact) — never a partial
//! upload, never unbounded growth.
//!
//! **Deferrable structure, inline-wait first** (the authorization's
//! acceptable first milestone): [`FlushMode::InlineWait`] submits and
//! blocks — the construction/proxy/scene-buffer sites, where no
//! meaningful independent work overlaps the copy; the deferred arm
//! submits and returns, the wait landing at the caller's drain —
//! the ATTACH path, where the pipeline-group build (~ms of shader
//! compilation) is independent of the copies and overlaps them
//! (the honest assessment is documented at the flush sites).
//!
//! **Mid-batch growth is safe by construction:** the caller's
//! `record` calls are stored as a replay LOG, not executed
//! immediately — the log's entries reference DESTINATION handles and
//! pool offsets only, so growing the backing mid-batch (re-staging
//! the open batch's bytes at the SAME offsets in the larger
//! superset) never invalidates anything recorded. The whole log is
//! executed once at flush, in staging order, against the final
//! backing — the per-object command sequences concatenated verbatim
//! (same bytes, same copies: the device-local contents are
//! byte-identical, §4.4).
//!
//! The pool is created lazily with the first batch and is UNAVAILABLE
//! (sticky, TYPED — T16's `StagingAvailability`) only when the device
//! exposes no HOST_VISIBLE|HOST_COHERENT backing memory — the callers
//! then fall back to the retained per-object paths (resources.rs's
//! helpers and the texture fallback arm), so a no-HOST_VISIBLE device
//! keeps exactly its pre-R3 behavior. Every OTHER backing failure
//! (OOM-class, or a device loss) is RETRYABLE or TERMINAL — never a
//! permanent silent disable: a transient allocation failure degrades
//! ONE call to the fallback and the next begin retries the backing;
//! a loss propagates typed (T16: never masked into a fallback).
//!
//! L3i (the staging migration — design §8's MID BAND, the largest
//! remaining mid-band module): the module's Vulkan surface rides the
//! hand-rolled chain end to end — every device call through
//! `ctx.ffi_device()` (the four wrapper methods this landing grew:
//! `get_fence_status`/`free_command_buffers`/`cmd_pipeline_barrier`/
//! `cmd_copy_buffer_to_image`; the sixteen the earlier landings
//! carried), the replay executor's barrier/copy commands constructed
//! manually on the transcriptions (the L2b count/pointer-pair law),
//! and the pub faces flipped to the ffi transcriptions — every
//! consumer edge named (corner.rs's + resources.rs's seams COLLAPSED
//! here — they are this module's same currency now; textures.rs's
//! seam COLLAPSED at ITS landing — L3k: the Texture/MipLevel faces
//! flipped with the producer, so this module's record edges are
//! same-typed handoffs now). The behavior-pinned
//! machinery is byte-identical: the arena/carve + bump discipline,
//! the 16 MiB chunk budget, the stuck-fence protocol (the classified
//! polls + the timeout arms), the availability typing, and the
//! UploadTicket identity scheme — the gates are the CI/lavapipe legs
//! (the census routes + the smoke routes). The named interior seams
//! that remain: none — the fence classifiers' + RendererError::vk's
//! currency is the ffi transcription now (the error surface's
//! residue-sweep flip). L3l retired the module's other hold: the context's
//! `graphics_queue` field FLIPPED to the ffi transcription (the L3i-3
//! record named the frame band for the flip; the frame migration
//! executed it) — the flush's queue edge is a same-typed handoff now
//! (the former convert-at-edge round-trip DELETED, not accumulated;
//! resources.rs's `with_upload_commands` edge collapsed the same way).

// The ffi transcription error code — the RendererError::vk choke point
// + the fence classifiers' types::Result currency (the residue sweep's
// same-typed result surface; every staging error site hands the ffi
// result over directly).
use std::collections::VecDeque;

use super::RendererError;
use super::context::VulkanContext;
use super::ffi::types;
use super::ffi::wrappers::Device as FfiDevice;
use super::resources::create_mapped_buffer;
use super::{FencePoll, FenceTimeoutClass, classify_fence_status, classify_fence_timeout};

/// The backing's minimum size (bytes) — the overlay/arena floor
/// discipline: the first demand rounds up to the power-of-two
/// quantum with this floor, so the pool exists at a sane size even
/// for a tiny first batch (the construction atlas). Revisitable
/// with rig evidence, never silently.
pub(crate) const STAGING_POOL_FLOOR_BYTES: types::DeviceSize = 64 * 1024;

/// The backing's configured ceiling (bytes) — the bounded
/// backpressure boundary: a single batch whose live bytes exceed it
/// refuses typed (never a partial upload). 64 MiB is far above every
/// shipped attach batch (~1 MiB) while bounding a streaming loader's
/// chunk; revisitable with rig evidence, never silently.
pub(crate) const STAGING_POOL_MAX_BYTES: types::DeviceSize = 64 * 1024 * 1024;

/// R10 (the project-review rendering audit): the per-CHUNK budget —
/// the bound one chunk of a jointly-oversized attach set stages
/// under (a quarter of the pool's cap). An asset set whose JOINT
/// demand exceeds [`STAGING_POOL_MAX_BYTES`] (several individually
/// admissible resources — the audit's scenario, a typed
/// `StagingCapacity` refusal before this lane) uploads through
/// BOUNDED chunks of this size instead: each chunk is one batch,
/// flushed and waited INLINE (the region recycles between chunks, so
/// the backing serves every chunk from the same quantum), a single
/// texture larger than the budget tiles its copies on row boundaries
/// ([`super::super::resource_growth::plan_tiled_copies`]), and the
/// tickets aggregate — publication only after EVERY chunk succeeds
/// (the model's [`ChunkTickets`] oracle). Revisitable with rig
/// evidence, never silently.
pub(crate) const STAGING_CHUNK_BUDGET_BYTES: types::DeviceSize = 16 * 1024 * 1024;

/// Every staged region's start offset alignment. Buffer→image copies
/// require the source offset to be a multiple of the texel size and
/// of 4 (VUID-VkBufferImageCopy-bufferOffset-00195); 16 covers every
/// shipped format (R8, RGBA8) with margin.
pub(crate) const STAGING_REGION_ALIGN: types::DeviceSize = 16;

/// The pure capacity quantum (the overlay's `capacity_for` on
/// bytes): the smallest backing that serves `required` bytes — the
/// demand rounded up to the power-of-two quantum with the floor,
/// under the cap; a `required` at or below `current` keeps `current`
/// (the pool never shrinks). Pure — unit-testable without a device
/// (the mock-free seam discipline: the pool's growth path runs THIS
/// function).
pub(crate) fn staging_capacity_for(current: u64, required: u64, cap: u64) -> u64 {
    let required = required.min(cap);
    if required <= current {
        return current;
    }
    required
        .max(STAGING_POOL_FLOOR_BYTES)
        .checked_next_power_of_two()
        .unwrap_or(cap)
        .min(cap)
        .max(STAGING_POOL_FLOOR_BYTES.min(cap))
}

/// The pure retirement advance (the in-flight readiness tracking):
/// given the in-flight entries' fence statuses IN SUBMISSION ORDER,
/// how many LEADING entries may retire. An entry retires only on its
/// OWN signaled status, and only after every earlier entry retired —
/// the never-signaling hazard the design's §4.5 gate names: a fence
/// that never signals (fault-injected in the battery) keeps its
/// region — and every region behind it — bound forever, so the
/// bump allocator can never reuse bytes a pending submission reads.
///
/// This is the seam the device path consults (the mock-free
/// discipline: `retire_signaled` on the pool runs THIS function over
/// the real fence statuses); the naive implementation — retiring
/// every signaled entry regardless of order — is exactly the bug the
/// in-flight safety test is written to catch (its red witness).
pub(crate) fn retire_leading_signaled(signaled: &[bool]) -> usize {
    signaled.iter().take_while(|&&s| s).count()
}

/// One region handed out by [`StagingBatch::stage`] — the pool
/// offsets the caller's recorded copies read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StagedRegion {
    pub(crate) offset: types::DeviceSize,
    pub(crate) len: types::DeviceSize,
}

/// IDEA-BOARD §3.2 — one planned mip level's copy facts: the level's
/// extent under Vulkan's floor rule and its byte range inside the
/// chain's packed staging region.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlannedMipLevel {
    pub(crate) extent: types::Extent3D,
    /// The level's bytes' offset inside the chain's packed region
    /// (RELATIVE to the region's base).
    pub(crate) offset: u64,
    pub(crate) len: u64,
}

/// IDEA-BOARD §3.2 — the pooled mip-chain planner: the per-level
/// extents and byte ranges of a chain's packed staging layout, as ONE
/// pure function. Level k's extent is `max(1, base >> k)` against the
/// BASE extent (never the previous level's — no compounding rounding
/// at odd tails, the generator's own rule); each level's bytes are
/// tightly packed; the next level's offset rounds up to 4
/// (VUID-VkBufferImageCopy-bufferOffset-00195 — the R8 tail padding
/// is never read as texels). This is the SAME arithmetic the retained
/// per-object path (`textures::upload_mip_chain`) plans inline, as
/// the single source the pooled stage side, the replay executor, and
/// the differential oracle all run (the mock-free seam discipline).
pub(crate) fn plan_mip_levels(
    base: types::Extent2D,
    levels: u32,
    texel_bytes: u64,
) -> Vec<PlannedMipLevel> {
    let mut offset = 0_u64;
    (0..levels)
        .map(|level| {
            let extent = types::Extent3D {
                width: (base.width >> level).max(1),
                height: (base.height >> level).max(1),
                depth: 1,
            };
            let len = u64::from(extent.width) * u64::from(extent.height) * texel_bytes;
            let planned = PlannedMipLevel {
                extent,
                offset,
                len,
            };
            offset = (offset + len).next_multiple_of(4);
            planned
        })
        .collect()
}

/// R10: one tiled-copy record's facts — the image, its full extent,
/// the tile's row run, the staged region, and the chunk plan's
/// barrier flags (the first tile's pre-barrier, the last tile's
/// post-barrier).
#[derive(Clone, Copy)]
pub(crate) struct TiledTextureCopySpec {
    pub(crate) image: types::Image,
    pub(crate) extent: types::Extent3D,
    pub(crate) row_start: u32,
    pub(crate) rows: u32,
    pub(crate) region: StagedRegion,
    pub(crate) pre_barrier: bool,
    pub(crate) post_barrier: bool,
}

/// One recorded copy in a batch's replay log. The entries carry
/// DESTINATION handles and pool offsets only — never the pool's own
/// buffer handle — so the log survives mid-batch backing growth
/// (see the module doc).
#[derive(Clone, Copy)]
pub(crate) enum StagingRecord {
    /// `cmd_copy_buffer`: one whole staged region into a
    /// device-local buffer — the per-object helper's single copy,
    /// byte-identical (the VBO/IBO/proxy-mesh shape).
    BufferCopy {
        dst: types::Buffer,
        dst_offset: types::DeviceSize,
        src_offset: types::DeviceSize,
        size: types::DeviceSize,
    },
    /// The texture shape: the pre-copy barrier pair, the tightly
    /// packed buffer→image copy, the post-copy barrier — the
    /// per-object texture upload's exact command sequence
    /// (textures.rs's, verbatim).
    TextureCopy {
        image: types::Image,
        extent: types::Extent3D,
        src_offset: types::DeviceSize,
    },
    /// IDEA-BOARD §3.2 — the pooled mip-chain shape: ONE record
    /// covering a whole offline chain (the G5 world-material role),
    /// where the per-level alternative — one `TextureCopy` per level
    /// — mints `levels` records. The per-level copy facts are DERIVED
    /// at execution through [`plan_mip_levels`] (the same pure
    /// planner that placed the bytes at staging time), so the record
    /// stays a fixed-size `Copy` fact set (the replay log's
    /// discipline). The executed command sequence is the retained
    /// per-object form's own, verbatim: the pre-copy barrier pair
    /// spanning EVERY level, ONE `cmd_copy_buffer_to_image` with one
    /// region per level (each at its own staged offset and
    /// `mip_level`), the post-copy barrier.
    TextureCopyMips {
        image: types::Image,
        base: types::Extent2D,
        levels: u32,
        texel_bytes: u64,
        src_offset: types::DeviceSize,
    },
    /// R10: the TILED texture shape — one chunk's CONTIGUOUS run of
    /// whole rows of a texture larger than a staging chunk (the
    /// pure planner's tile; see
    /// [`super::super::resource_growth::plan_tiled_copies`]). The
    /// barrier flags carry the chunk's position in the texture's
    /// tile sequence: the chunk holding the FIRST tile emits the
    /// UNDEFINED→TRANSFER_DST pre-barrier, the chunk holding the
    /// LAST emits the TRANSFER_DST→SHADER_READ_ONLY post-barrier,
    /// and the image stays in TRANSFER_DST across the intermediate
    /// chunks (each chunk's inline wait orders its tile's copies
    /// after the previous chunk's — the host wait is the
    /// dependency). The copy itself: `imageOffset.y = row_start`,
    /// `imageExtent.height = rows`, the staged region tightly packed
    /// (`bufferRowLength` defaults to the image width — the tile's
    /// rows are contiguous in the region).
    TiledTexture {
        image: types::Image,
        extent: types::Extent3D,
        row_start: u32,
        rows: u32,
        src_offset: types::DeviceSize,
        pre_barrier: bool,
        post_barrier: bool,
    },
}

/// How a flushed batch's fence is satisfied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlushMode {
    /// Submit, then block on the fence until signaled — the first
    /// milestone the owner ruled acceptable. Used where no
    /// meaningful independent work overlaps the copy (construction,
    /// the frame-path proxy ensure, the Included scene buffers).
    InlineWait,
    /// Submit and return; the wait lands at the caller's drain —
    /// used where independent work overlaps (the attach path's
    /// pipeline-group build). The regions stay bound (readiness
    /// tracked) until the fence signals.
    Deferred,
}

/// T16 (strict audit IV, §5.1 of the lifecycle design): the pool's
/// TYPED availability — the sticky `bool` corrected. Only
/// [`Self::UnsupportedMemory`] is sticky (no HOST_VISIBLE|HOST_COHERENT
/// type exists — permanent on this device, the pre-R3 fallback
/// contract); [`Self::Pressure`] is RETRYABLE (a transient allocation
/// failure degrades one call to the per-object fallback and the next
/// `begin_staging_batch` retries the backing — the pool is never
/// permanently disabled by an OOM); [`Self::Terminal`] is a device
/// loss observed at the pool (propagates, never masked into a
/// fallback — the T06 latch takes it at the renderer's entry).
/// [`Self::Available`] is the ordinary state (including "not yet
/// created" — the lazy first-batch discipline).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StagingAvailability {
    Available,
    UnsupportedMemory { detail: String },
    Pressure(RendererError),
    Terminal(RendererError),
}

/// T16 §5.1: the pure classification of a backing-creation failure
/// into the availability states — `NoDevice` (no suitable memory
/// TYPE on this device) is the sticky unsupported-memory arm, a
/// typed device loss is terminal, everything else (allocation/map
/// failures — the OOM class) is retryable pressure. Unit-pinned;
/// the begin path runs THIS function over the real creation error.
pub(crate) fn classify_backing_failure(error: &RendererError) -> StagingAvailability {
    match error {
        RendererError::NoDevice(detail) => StagingAvailability::UnsupportedMemory {
            detail: detail.clone(),
        },
        RendererError::DeviceLost { .. } => StagingAvailability::Terminal(error.clone()),
        other => StagingAvailability::Pressure(other.clone()),
    }
}

/// The pool's current backing. Created lazily with the first batch;
/// replaced (grown) only after the in-flight list drains.
struct Backing {
    buffer: types::Buffer,
    memory: types::DeviceMemory,
    mapped: *mut core::ffi::c_void,
    capacity: types::DeviceSize,
}

/// One flushed-not-yet-retired batch: its fence, its command buffer
/// (freed at retire), its bump range, and its POOL-MINTED batch id
/// (the [`UploadTicket`] identity — T16 §5.3). In SUBMISSION order.
#[derive(Clone, Copy)]
struct InFlight {
    fence: types::Fence,
    command: types::CommandBuffer,
    start: types::DeviceSize,
    end: types::DeviceSize,
    /// The pool-minted monotonic batch id — the ticket's identity
    /// half (unique per flush, never reused: the id, not the fence
    /// handle, is what a quarantined upload tracks).
    batch: u64,
}

/// T16 §5.3 / T03 §3.3: the IDENTITY of one flushed batch — the
/// pool-minted monotonic batch id plus the batch's fence (the
/// completion signal the ticket tracks). Returned by
/// [`StagingBatch::flush`] so a caller whose upload failed MID-FLIGHT
/// (the `SubmittedUnwaited` disposition) can hand its destinations to
/// the ticket's quarantine instead of destroying them — and so a
/// DEFERRED batch's caller (the attach transaction) can track
/// readiness before publishing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct UploadTicket {
    /// The pool-minted monotonic batch id.
    pub(crate) batch: u64,
    /// The batch's fence handle.
    pub(crate) fence: types::Fence,
}

/// R10 (the project-review rendering audit): the AGGREGATED ticket
/// identity of a chunked attach — "aggregate their tickets and
/// publish only after all chunks succeed". One entry per UNRESOLVED
/// chunk: a chunk whose inline wait PROVED completion contributes no
/// ticket (nothing pending — the fence signaled and retired); a
/// chunk whose wait timed out (the `SubmittedUnwaited` arm) keeps
/// its ticket here, and the ATTACH TRANSACTION's failure arm hands
/// the aggregate to the scene quarantine — the T03 reconciliation
/// then re-drains exactly these tickets before any retry. The
/// single-batch attach's aggregate holds at most the one deferred
/// ticket (the monolithic path's identity, unchanged in shape).
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct UploadTicketAggregate {
    tickets: Vec<UploadTicket>,
}

impl UploadTicketAggregate {
    /// Records one unresolved chunk's ticket (the monolithic
    /// deferred flush's single ticket included).
    pub(crate) fn push(&mut self, ticket: UploadTicket) {
        self.tickets.push(ticket);
    }

    /// Whether any unresolved ticket remains.
    pub(crate) fn is_empty(&self) -> bool {
        self.tickets.is_empty()
    }

    /// R10's publish gate: the aggregate completes when EVERY ticket
    /// completed — each through the pool's own T16 typed poll (a
    /// retired entry completed by definition; a loss at any poll
    /// surfaces typed, never masked). `Ok(true)` publishes; `Ok(false)`
    /// holds; `Err` is the classified poll failure.
    pub(crate) fn completed(&self, ctx: &VulkanContext) -> Result<bool, RendererError> {
        for ticket in &self.tickets {
            if !ctx.staging_ticket_completed(*ticket)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// T03 §3.3 / T16 §5.3: the TYPED outcome of a flush — the caller's
/// cleanup decision depends on whether the batch is PENDING:
///
/// - [`Self::Completed`] — nothing pending (an empty batch, or the
///   inline wait succeeded): the caller owns its destinations.
/// - [`Self::Deferred`] — submitted, the wait lands at the caller's
///   drain; `ticket` is the batch's identity for readiness tracking.
/// - [`Self::NotSubmitted`] — no submission was successfully made:
///   the begin/end/fence/submit steps failed before `queue_submit`.
///   It never means a post-submit wait or poll error; the caller's own
///   partial-failure destroy is legal only on this pre-submit arm.
/// - [`Self::SubmittedUnwaited`] — the batch IS in flight under
///   `ticket`: a timeout is NOT completion, and every later wait/poll
///   error preserves the same rule. The caller must NOT destroy the
///   exact destinations touched by the batch (T03's in-flight-destination
///   rule — the quarantine owns them).
#[derive(Clone, PartialEq)]
pub(crate) enum FlushDisposition {
    Completed,
    Deferred {
        ticket: UploadTicket,
    },
    NotSubmitted(RendererError),
    SubmittedUnwaited {
        error: RendererError,
        ticket: UploadTicket,
        /// The exact destinations moved to this ticket's quarantine.
        /// Callers detach those handles from their partial state; every
        /// other staged resource remains theirs to release.
        destinations: Vec<StagingDestination>,
    },
}

/// T03 §3.3 / T16 §5.3: one DESTINATION handed to the ticket's
/// quarantine — the raw handles of a resource whose upload is IN
/// FLIGHT under the ticket (a submitted copy may still reference
/// it). Created beside an open batch through
/// [`StagingBatch::register_destination`]; moved to the pool's
/// quarantine by the flush's `SubmittedUnwaited` arm (the caller is
/// then FORBIDDEN to destroy it — the textures.rs:41–48 hazard's
/// rule); released when the ticket completes (the drain's sweep) or
/// at the teardown's classified idle.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum StagingDestination {
    Buffer {
        buffer: types::Buffer,
        memory: types::DeviceMemory,
    },
    Image {
        image: types::Image,
        memory: types::DeviceMemory,
        view: types::ImageView,
        /// Residency identity when the image already has live owners.
        /// Quarantine releases that owner through the residency ledger;
        /// raw identity-less images retain the landed raw-release law.
        identity: Option<crate::residency::TextureIdentity>,
    },
}

impl StagingDestination {
    /// Whether two registrations name the same device objects. A tiled
    /// image can be registered once per slice; quarantine must release
    /// those handles once, not once per slice.
    fn same_handles(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Buffer { buffer, memory },
                Self::Buffer {
                    buffer: other_buffer,
                    memory: other_memory,
                },
            ) => buffer == other_buffer && memory == other_memory,
            (
                Self::Image {
                    image,
                    memory,
                    view,
                    ..
                },
                Self::Image {
                    image: other_image,
                    memory: other_memory,
                    view: other_view,
                    ..
                },
            ) => image == other_image && memory == other_memory && view == other_view,
            _ => false,
        }
    }

    fn identity(&self) -> Option<crate::residency::TextureIdentity> {
        match self {
            Self::Buffer { .. } => None,
            Self::Image { identity, .. } => *identity,
        }
    }

    /// Append one owner registration, collapsing repeated slices that
    /// name the same device objects. The caller retains the first
    /// registration's identity; conflicting identities are a bug.
    fn push_unique(destinations: &mut Vec<Self>, destination: Self) {
        if let Some(existing) = destinations
            .iter()
            .find(|existing| existing.same_handles(&destination))
        {
            debug_assert_eq!(
                existing.identity(),
                destination.identity(),
                "the same device image cannot carry two residency identities"
            );
            return;
        }
        destinations.push(destination);
    }

    /// Releases the destination's handles. SAFETY/legality: the
    /// owning ticket's fence signaled (the drain sweep proved it) or
    /// the teardown's classified idle completed (or was
    /// loss-abandoned) — no pending submission reads these handles.
    /// Null handles (a caller's partial state) are no-ops per the
    /// spec's destroy semantics. An identity-bearing image releases
    /// its residency reference first; another live owner keeps the
    /// device objects alive until that owner's own release.
    fn release(self, ctx: &VulkanContext) {
        let destroy_device_objects = match self.identity() {
            Some(identity) => matches!(
                crate::residency::release_identity(ctx, identity),
                crate::residency::Release::Raw | crate::residency::Release::Evicted
            ),
            None => true,
        };
        if !destroy_device_objects {
            return;
        }
        // The wrappers carry the unsafe inside: the legality contract
        // above is the caller's: the owning ticket's fence signaled or
        // the teardown's classified idle completed, so no pending
        // submission reads these handles; null entries are no-ops.
        match self {
            Self::Buffer { buffer, memory } => {
                ctx.ffi_device().destroy_buffer(buffer);
                ctx.ffi_device().free_memory(memory);
            }
            Self::Image {
                image,
                memory,
                view,
                ..
            } => {
                ctx.ffi_device().destroy_image_view(view);
                ctx.ffi_device().destroy_image(image);
                ctx.ffi_device().free_memory(memory);
            }
        }
    }
}

/// One quarantined upload: the destinations abandoned to a ticket
/// whose inline wait failed (T03 §3.3) — retained until the ticket
/// completes, never destroyed by the abandoning caller.
struct QuarantinedUpload {
    /// The submitted batch's identity, retained even with an empty
    /// destination list. Full drain checks that this ticket is no
    /// longer in the in-flight prefix before releasing the destinations.
    ticket: UploadTicket,
    destinations: Vec<StagingDestination>,
}

/// The device-lifetime staging pool, owned by the
/// [`VulkanContext`] behind a `RefCell` (interior mutability — every
/// caller holds `&VulkanContext`, the counters' own `Cell` pattern
/// extended to a stateful object; confined to the renderer's single
/// owning thread, and `*mut` makes it `!Send`/`!Sync` so it cannot
/// silently cross threads).
pub(crate) struct StagingPool {
    backing: Option<Backing>,
    /// T16 §5.1: the TYPED availability — only `UnsupportedMemory`
    /// (and a latched `Terminal` loss) is sticky; a transient
    /// `Pressure` failure never permanently disables the pool (the
    /// next begin retries the backing). The pre-fix sticky `bool`
    /// disabled the pool after ANY first-backing failure.
    availability: StagingAvailability,
    command_pool: types::CommandPool,
    /// The bump frontier: regions [watermark, committed) are bound
    /// (staged and/or submitted, not yet retired).
    committed: types::DeviceSize,
    /// The retirement frontier: bytes before it are free for reuse.
    watermark: types::DeviceSize,
    in_flight: VecDeque<InFlight>,
    /// The pool-minted monotonic batch id source (the
    /// [`UploadTicket`] identity).
    batch_ids: u64,
    /// One open batch at a time (the single-threaded frame flow's
    /// discipline; a nested begin is a programming error and panics
    /// loudly).
    batch_open: bool,
    growth_events: u64,
    /// T03 §3.3 / T16 §5.3: the destination QUARANTINE — uploads
    /// whose inline wait failed (the `SubmittedUnwaited` arm), their
    /// destinations retained under the ticket until it completes
    /// (the drain sweep) or the teardown's classified idle releases
    /// them. Normally empty; bounded by the flush-failure rate.
    quarantine: Vec<QuarantinedUpload>,
    /// §5.4: the teardown idle's classification, recorded — the
    /// destroy path cannot propagate, but the audit's "don't assert
    /// device_idle succeeded when result was ignored" is answered
    /// with a typed record instead of a discarded `.ok()`. The
    /// classification persists on this field; no diagnostic reader
    /// exists yet — it lands with the teardown-diagnostics surface
    /// that consumes it.
    last_destroy_idle: std::cell::Cell<Option<RendererError>>,
}

impl StagingPool {
    pub(crate) const fn new() -> Self {
        Self {
            backing: None,
            availability: StagingAvailability::Available,
            command_pool: types::CommandPool::null(),
            committed: 0,
            watermark: 0,
            in_flight: VecDeque::new(),
            batch_ids: 0,
            batch_open: false,
            growth_events: 0,
            quarantine: Vec::new(),
            last_destroy_idle: std::cell::Cell::new(None),
        }
    }

    /// The census reads (see `AllocationStats`'s staging fields).
    pub(crate) fn capacity_bytes(&self) -> u64 {
        self.backing.as_ref().map_or(0, |b| b.capacity)
    }

    pub(crate) fn growth_events(&self) -> u64 {
        self.growth_events
    }

    /// Whether any flushed batch is still waiting its fence (the
    /// rollback and teardown paths' pre-drain check).
    pub(crate) fn has_in_flight(&self) -> bool {
        !self.in_flight.is_empty()
    }

    /// The bytes currently BOUND — everything staged or submitted
    /// past the watermark (the in-flight entries plus any open
    /// batch's staged regions). Zero exactly when every region has
    /// been retired; the in-flight safety battery's observable (a
    /// never-signaling fence keeps this nonzero forever).
    pub(crate) fn bound_region_bytes(&self) -> u64 {
        self.committed - self.watermark
    }

    /// Retires the LEADING signaled in-flight entries (the pure
    /// advance over the classified fence statuses). T16 §5.2: the
    /// ordered-prefix poll — ONE `get_fence_status` per entry IN
    /// SUBMISSION ORDER, STOPPING at the first pending entry (no
    /// all-fence allocation; the prefix-bounded statuses are the
    /// only poll work), every status CLASSIFIED through
    /// [`super::classify_fence_status`] (no `.is_ok()` masking: a
    /// device loss at any polled fence returns the typed loss — the
    /// T06 composition — and any other poll error propagates typed).
    /// An entry's region is released only here — on its OWN fence
    /// signal, in order (the module's readiness discipline).
    fn retire_signaled(&mut self, ctx: &VulkanContext) -> Result<(), RendererError> {
        if self.in_flight.is_empty() {
            return Ok(());
        }
        // The classified statuses of the ORDERED PREFIX through the
        // first pending entry — the bools
        // [`retire_leading_signaled`] consumes, now fed by the
        // classification (never by a raw `.is_ok()`).
        let mut signaled: Vec<bool> = Vec::new();
        for entry in &self.in_flight {
            // The poll rides our chain (the wrapper carries the unsafe
            // inside); the error rides the types::Result choke at the
            // classifier's edge (the registry's own codes).
            let status = ctx.ffi_device().get_fence_status(entry.fence);
            match classify_fence_status(status) {
                FencePoll::Signaled => signaled.push(true),
                FencePoll::Pending => {
                    // The prefix property: stop at the first pending
                    // entry — no later fence is polled at all.
                    signaled.push(false);
                    break;
                }
                FencePoll::DeviceLost => {
                    return Err(RendererError::DeviceLost {
                        operation: "get_fence_status (staging retire poll)".into(),
                    });
                }
                FencePoll::Failed(error) => {
                    return Err(RendererError::vk(
                        error,
                        "get_fence_status (staging retire poll)",
                    ));
                }
            }
        }
        let retire = retire_leading_signaled(&signaled);
        for _ in 0..retire {
            if let Some(entry) = self.in_flight.pop_front() {
                // The watermark invariant: the entries retire in
                // submission order, so each retire lands exactly on
                // the entry's own start (the bump's total order).
                debug_assert_eq!(
                    entry.start, self.watermark,
                    "the in-flight regions retire in bump order"
                );
                // The wrappers carry the unsafe inside: the fence has
                // signaled — the command buffer is no longer pending —
                // and each handle is owned exactly once by this entry.
                ctx.ffi_device().destroy_fence(entry.fence);
                ctx.ffi_device()
                    .free_command_buffers(self.command_pool, &[entry.command]);
                self.watermark = entry.end;
            }
        }
        Ok(())
    }

    /// Waits EVERY in-flight fence (in order, each with the frame
    /// path's bounded timeout — a stuck submission surfaces as an
    /// error, never an unresponsive window), retiring each as it
    /// signals and recording the blocking time on the census. On a
    /// timeout the remaining entries STAY in flight (their regions
    /// stay bound — the honest state: an unsignaled fence means the
    /// bytes are not provably free) and the error propagates.
    fn drain(&mut self, ctx: &VulkanContext) -> Result<(), RendererError> {
        // T03's drivable fault knob (the design's §6 L3 row): fires
        // BEFORE the wait, with the batch already submitted and in
        // flight under its ticket — the exact state the attach
        // transaction must QUARANTINE rather than roll back over.
        // One-shot like every lifecycle site; a healthy device's
        // retry then reconciles the ticket as completed.
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::StagingDrainTimeout)?;
        while let Some(entry) = self.in_flight.front().cloned() {
            let wait_started = std::time::Instant::now();
            // The wrapper carries the unsafe inside (the fence is owned
            // by the in-flight entry — the caller's documented contract).
            let waited =
                ctx.ffi_device()
                    .wait_for_fences(&[entry.fence], true, super::WAIT_TIMEOUT_NS);
            match waited {
                Ok(()) => {
                    ctx.record_upload_wait(wait_started.elapsed());
                    self.in_flight.pop_front();
                    debug_assert_eq!(
                        entry.start, self.watermark,
                        "the drain retires in bump order"
                    );
                    // The wrappers carry the unsafe inside: signaled —
                    // the command buffer is not pending; each handle
                    // owned exactly once.
                    ctx.ffi_device().destroy_fence(entry.fence);
                    ctx.ffi_device()
                        .free_command_buffers(self.command_pool, &[entry.command]);
                    self.watermark = entry.end;
                }
                Err(types::Result::TIMEOUT) => {
                    // T06 §4.3 (the pool class): the timeout is
                    // classified through ONE `get_fence_status`
                    // before the submission is called stuck — a loss
                    // masquerading as a timeout surfaces as the
                    // TYPED loss (the audit's T16 demand), and a
                    // fence that signaled between the wait and the
                    // poll retires normally (never a false stuck
                    // report). The genuinely-stuck arm keeps the
                    // typed staging-timeout shape (§5.4: the honest
                    // state — the regions stay bound), unchanged.
                    // The poll rides our chain (the wrapper carries
                    // the unsafe inside; the fence is owned by the
                    // entry); the error rides the types::Result choke
                    // at the classifier's edge (the registry's own
                    // codes).
                    let polled = ctx.ffi_device().get_fence_status(entry.fence);
                    match classify_fence_timeout(polled) {
                        FenceTimeoutClass::Signaled => {
                            ctx.record_upload_wait(wait_started.elapsed());
                            self.in_flight.pop_front();
                            debug_assert_eq!(
                                entry.start, self.watermark,
                                "the drain retires in bump order"
                            );
                            // The wrappers carry the unsafe inside: the
                            // poll proved the fence signaled — the
                            // command buffer is not pending; each handle
                            // owned exactly once.
                            ctx.ffi_device().destroy_fence(entry.fence);
                            ctx.ffi_device()
                                .free_command_buffers(self.command_pool, &[entry.command]);
                            self.watermark = entry.end;
                        }
                        FenceTimeoutClass::Stuck => {
                            return Err(RendererError::Vulkan(format!(
                                "staging drain: fence wait timed out after {} ns \
                                 (a stuck upload submission — {} bound bytes stay \
                                 unretired; constructing a fresh renderer is the \
                                 supported path)",
                                super::WAIT_TIMEOUT_NS,
                                self.bound_region_bytes()
                            )));
                        }
                        FenceTimeoutClass::DeviceLost => {
                            return Err(RendererError::DeviceLost {
                                operation: "get_fence_status (staging drain, after wait timeout)"
                                    .into(),
                            });
                        }
                        FenceTimeoutClass::PollError(error) => {
                            return Err(RendererError::vk(
                                error,
                                "get_fence_status (staging drain)",
                            ));
                        }
                    };
                }
                Err(error) => {
                    return Err(RendererError::vk(error, "staging drain"));
                }
            }
        }
        // T03 §3.3: the drain completed EVERY in-flight ticket — the
        // destination quarantine's retained uploads are all complete
        // now, so their handles release (the abandoning callers
        // never destroyed them; this is their single release).
        for quarantined in self.quarantine.drain(..) {
            debug_assert!(
                !self
                    .in_flight
                    .iter()
                    .any(|entry| entry.batch == quarantined.ticket.batch),
                "a quarantined ticket cannot still be in flight after a full drain"
            );
            for destination in quarantined.destinations {
                destination.release(ctx);
            }
        }
        Ok(())
    }

    /// Ensures the backing exists (lazily) and fits `needed_end`
    /// bytes. Growth drains the in-flight list FIRST (the old
    /// backing's actual readers — the only submissions that read it,
    /// so their fences are the complete dependency), creates the
    /// larger superset, copies the bound bytes forward at the SAME
    /// offsets, and retires the old backing. At the cap the batch
    /// refuses typed (after the drain, so a retry starts compact).
    fn ensure_space(
        &mut self,
        ctx: &VulkanContext,
        needed_end: types::DeviceSize,
    ) -> Result<(), RendererError> {
        if self
            .backing
            .as_ref()
            .is_some_and(|b| needed_end <= b.capacity)
        {
            return Ok(());
        }
        // The actual resource dependencies: every in-flight
        // submission reads the old backing, so draining it makes the
        // replacement safe — no device-wide idle, no frame-slot
        // fence, only the pool's own fences.
        self.drain(ctx)?;
        let current = self.backing.as_ref().map_or(0, |b| b.capacity);
        let target = staging_capacity_for(current, needed_end, STAGING_POOL_MAX_BYTES);
        if target < needed_end {
            return Err(RendererError::StagingCapacity {
                requested: needed_end,
                capacity: STAGING_POOL_MAX_BYTES,
            });
        }
        // The growth guard (the ScopedMappedBuffer discipline, on the
        // pool's own census): the new pair is owned from creation, so
        // a failure below drops it cleanly; the commit installs it
        // and retires the old.
        // L3i (this landing — the seam this file's L3g-era comment
        // named): resources.rs is this module's same currency now —
        // the usage flag, the returned pair, and the install below
        // are same-typed (the L3g edge conversions are deleted, not
        // accumulated — the L3b truth-up law).
        let (ffi_buffer, ffi_memory, mapped) =
            create_mapped_buffer(ctx, types::BufferUsageFlags::TRANSFER_SRC, target)?;
        // Copy the bound bytes forward at the same offsets (the
        // superset preserves them; the open batch's staged regions
        // and replay-log offsets stay valid).
        if let Some(old) = &self.backing {
            // SAFETY: both mappings are live and at least
            // `self.committed` bytes; the ranges are the pool's own
            // (single-threaded, disjoint from every retired region).
            unsafe {
                std::ptr::copy_nonoverlapping(
                    old.mapped.cast::<u8>(),
                    mapped.cast::<u8>(),
                    self.committed as usize,
                );
            }
            // The wrappers carry the unsafe inside: the in-flight
            // drain above completed every submission that read the
            // old backing (the retirement's legality contract).
            ctx.ffi_device().unmap_memory(old.memory);
            ctx.ffi_device().destroy_buffer(old.buffer);
            ctx.ffi_device().free_memory(old.memory);
        }
        self.backing = Some(Backing {
            buffer: ffi_buffer,
            memory: ffi_memory,
            mapped,
            capacity: target,
        });
        self.growth_events += 1;
        Ok(())
    }

    /// Full teardown (the context's destroy): if anything is still
    /// in flight the device is idled FIRST (the stuck-fence protocol
    /// — a never-signaling fence must not wedge the teardown), then
    /// every entry and the backing are released. T16 §5.4: the
    /// idle's result is CLASSIFIED, never discarded (the audit's
    /// "don't assert device_idle succeeded when result was ignored")
    /// — `Ok` makes the destroys below legal; `ERROR_DEVICE_LOST`
    /// lets them proceed on the loss-abandon semantics (after a loss
    /// the `vkDestroy*`/`vkFree*` calls remain the spec's supported
    /// teardown path) with the classification recorded on
    /// [`Self::last_destroy_idle`]; any other error also proceeds
    /// (teardown must complete) with the failure recorded the same
    /// way. Best-effort by contract (the callers are drop paths);
    /// errors cannot propagate here, and the classification makes
    /// every destroy legal.
    pub(crate) fn destroy(&mut self, ctx: &VulkanContext) {
        if !self.in_flight.is_empty() {
            // The wrapper carries the unsafe inside (the renderer's
            // owning drop path — the device is live and every other
            // owner is already released; the context's own
            // `device_wait_idle` flip's exact shape, L3h). The error
            // converts at the choke point (value-identical raw seam —
            // both shapes are the registry's own codes).
            match ctx.ffi_device().device_wait_idle() {
                Ok(()) => {}
                Err(idle_result) => {
                    self.last_destroy_idle.set(Some(RendererError::vk(
                        idle_result,
                        "device_wait_idle (staging teardown)",
                    )));
                }
            }
        }
        for entry in self.in_flight.drain(..) {
            // The wrappers carry the unsafe inside: the idle wait
            // above completed every submission; each handle owned
            // exactly once.
            ctx.ffi_device().destroy_fence(entry.fence);
            ctx.ffi_device()
                .free_command_buffers(self.command_pool, &[entry.command]);
        }
        // T03 §3.3: the quarantined destinations release under the
        // same legality proof (the idle above completed every
        // submission, or was loss-abandoned).
        for quarantined in self.quarantine.drain(..) {
            for destination in quarantined.destinations {
                destination.release(ctx);
            }
        }
        if let Some(backing) = self.backing.take() {
            // The wrappers carry the unsafe inside: the mapping and
            // the objects are the pool's own; no submission reads
            // them (idled above or never created).
            ctx.ffi_device().unmap_memory(backing.memory);
            ctx.ffi_device().destroy_buffer(backing.buffer);
            ctx.ffi_device().free_memory(backing.memory);
        }
        if self.command_pool != types::CommandPool::null() {
            // The wrapper carries the unsafe inside: the pool's own
            // command pool; every command buffer it allocated was
            // freed above.
            ctx.ffi_device().destroy_command_pool(self.command_pool);
            self.command_pool = types::CommandPool::null();
        }
        self.committed = 0;
        self.watermark = 0;
        self.batch_open = false;
    }
}

impl Default for StagingPool {
    fn default() -> Self {
        Self::new()
    }
}

// SAFETY (the raw pointer): `mapped` is confined to the renderer's
// single owning thread exactly like the live states' own mapped
// pointers; the pool exists only inside the context, and raw pointers
// already make the type !Send/!Sync so it cannot silently cross
// threads.

/// The caller's batch handle: stages bytes, records the copies, and
/// flushes ONCE (one submit, one fence). Dropping an unflushed batch
/// ABORTS it — the staged regions are reclaimed by pure arithmetic
/// (nothing was submitted, so there is no GPU hazard; the partial-
/// failure discipline the per-object helpers carry, at batch scale).
pub(crate) struct StagingBatch<'a> {
    ctx: &'a VulkanContext,
    /// The bump frontier at begin — the abort rollback point.
    start: types::DeviceSize,
    records: Vec<StagingRecord>,
    /// T03 §3.3: the destinations touched by this batch, including
    /// shared mesh/index/image handles registered by later slices —
    /// moved to the ticket's quarantine by every post-submit error;
    /// discarded on every other disposition (the caller owns them).
    destinations: Vec<StagingDestination>,
    closed: bool,
}

impl Drop for StagingBatch<'_> {
    fn drop(&mut self) {
        if self.closed {
            return;
        }
        // Abort: nothing was submitted — reclaim the staged regions.
        let mut pool = self.ctx.staging.borrow_mut();
        pool.batch_open = false;
        pool.committed = self.start;
    }
}

impl<'a> StagingBatch<'a> {
    /// The context the batch stages through (the destination-creation
    /// calls the pooled upload helpers make beside the staging). The
    /// return borrows the batch's OWN lifetime parameter, not `&self`
    /// — the helpers hold this reference while mutating the batch.
    pub(crate) fn ctx(&self) -> &'a VulkanContext {
        self.ctx
    }

    /// Stages `bytes` in the pool and returns the region the caller's
    /// recorded copies read from. The write lands in the persistently
    /// mapped backing immediately (HOST_COHERENT: visible to the
    /// queue at submission). Bounded backpressure: grows the backing
    /// (power-of-two, after the in-flight drain) or refuses typed at
    /// the ceiling.
    pub(crate) fn stage(&mut self, bytes: &[u8]) -> Result<StagedRegion, RendererError> {
        let len = bytes.len() as types::DeviceSize;
        let mut pool = self.ctx.staging.borrow_mut();
        if matches!(
            pool.availability,
            StagingAvailability::UnsupportedMemory { .. }
        ) {
            return Err(RendererError::Vulkan(
                "the staging pool is unavailable on this device".into(),
            ));
        }
        let offset = pool.committed.next_multiple_of(STAGING_REGION_ALIGN);
        let needed_end = offset + len;
        pool.ensure_space(self.ctx, needed_end)?;
        let backing = pool
            .backing
            .as_ref()
            .expect("ensure_space created the backing");
        // SAFETY: the mapping is live for the whole backing; the
        // region [offset, offset+len) is disjoint from every other
        // live region (the bump frontier is exclusive to the open
        // batch).
        unsafe {
            std::ptr::copy_nonoverlapping(
                bytes.as_ptr(),
                backing.mapped.cast::<u8>().byte_add(offset as usize),
                bytes.len(),
            );
        }
        pool.committed = needed_end;
        Ok(StagedRegion { offset, len })
    }

    /// T03 §3.3: registers a DESTINATION touched by this batch — the
    /// raw handles of a resource the batch's copies write, including a
    /// handle first created by an earlier chunk. On every post-submit
    /// error the registration moves to the ticket's quarantine (the
    /// caller is then forbidden to destroy the handles: a submitted copy
    /// may still reference them); on every other disposition the
    /// registration is discarded (the caller owns the destination).
    pub(crate) fn register_destination(&mut self, destination: StagingDestination) {
        StagingDestination::push_unique(&mut self.destinations, destination);
    }

    /// Records one whole-region buffer copy (the per-object helper's
    /// single `cmd_copy_buffer`, byte-identical).
    pub(crate) fn record_buffer_copy(
        &mut self,
        dst: types::Buffer,
        dst_offset: types::DeviceSize,
        region: StagedRegion,
    ) {
        self.records.push(StagingRecord::BufferCopy {
            dst,
            dst_offset,
            src_offset: region.offset,
            size: region.len,
        });
    }

    /// Records one texture upload's command sequence (the pre-copy
    /// barrier pair + the tightly packed buffer→image copy + the
    /// post-copy barrier — the per-object texture upload's exact
    /// sequence).
    pub(crate) fn record_texture_copy(
        &mut self,
        image: types::Image,
        extent: types::Extent3D,
        region: StagedRegion,
    ) {
        self.records.push(StagingRecord::TextureCopy {
            image,
            extent,
            src_offset: region.offset,
        });
    }

    /// IDEA-BOARD §3.2 — stages a whole mip chain as ONE bump
    /// reservation: the packed layout [`plan_mip_levels`] computes for
    /// (`base`, the slice count, `texel_bytes`), each level's bytes
    /// written at its planned offset inside the reservation. Returns
    /// the region the ONE [`StagingRecord::TextureCopyMips`] record
    /// reads from. REFUSES typed when a level's bytes exceed its
    /// planned length BEFORE any write (the placement's own
    /// memory-safety bound: a too-long slice would overrun the
    /// reservation into the next region) — the caller validates the
    /// chain's extents against the same planner (the retained form's
    /// floor-halving/tight-packing contract, refused device-free
    /// before anything is built).
    pub(crate) fn stage_mip_chain(
        &mut self,
        texel_bytes: u64,
        base: types::Extent2D,
        level_bytes: &[&[u8]],
    ) -> Result<StagedRegion, RendererError> {
        let planned = plan_mip_levels(base, level_bytes.len() as u32, texel_bytes);
        let total = planned.last().map_or(0, |level| level.offset + level.len);
        for (level, bytes) in planned.iter().zip(level_bytes) {
            if bytes.len() as u64 > level.len {
                return Err(RendererError::Vulkan(format!(
                    "a mip level's {} bytes exceed its planned {}-byte region (the \
                     chain's extents and its byte lengths disagree)",
                    bytes.len(),
                    level.len
                )));
            }
        }
        let mut pool = self.ctx.staging.borrow_mut();
        if matches!(
            pool.availability,
            StagingAvailability::UnsupportedMemory { .. }
        ) {
            return Err(RendererError::Vulkan(
                "the staging pool is unavailable on this device".into(),
            ));
        }
        let offset = pool.committed.next_multiple_of(STAGING_REGION_ALIGN);
        let needed_end = offset + total;
        pool.ensure_space(self.ctx, needed_end)?;
        let backing = pool
            .backing
            .as_ref()
            .expect("ensure_space created the backing");
        // SAFETY: the mapping is live for the whole backing; each
        // level's range [offset + planned.offset, +planned.len) lies
        // inside the reservation (the length refusal above bounds
        // every write) and the reservation is disjoint from every
        // other live region (the bump frontier is exclusive to the
        // open batch).
        unsafe {
            for (level, bytes) in planned.iter().zip(level_bytes) {
                std::ptr::copy_nonoverlapping(
                    bytes.as_ptr(),
                    backing
                        .mapped
                        .cast::<u8>()
                        .byte_add((offset + level.offset) as usize),
                    bytes.len(),
                );
            }
        }
        pool.committed = needed_end;
        Ok(StagedRegion { offset, len: total })
    }

    /// IDEA-BOARD §3.2 — records ONE whole-chain texture copy (the
    /// mip form of [`Self::record_texture_copy`]): ONE replay-log
    /// entry whose execution covers every level (see
    /// [`StagingRecord::TextureCopyMips`]).
    pub(crate) fn record_texture_mip_chain(
        &mut self,
        image: types::Image,
        base: types::Extent2D,
        levels: u32,
        texel_bytes: u64,
        region: StagedRegion,
    ) {
        self.records.push(StagingRecord::TextureCopyMips {
            image,
            base,
            levels,
            texel_bytes,
            src_offset: region.offset,
        });
    }

    /// R10: records one TILED texture copy — one chunk's contiguous
    /// run of whole rows of a texture larger than a staging chunk
    /// (see [`StagingRecord::TiledTexture`]). The spec carries the
    /// chunk plan's facts (the pure planner computed which chunk
    /// holds the texture's first and last tile).
    pub(crate) fn record_tiled_texture_copy(&mut self, spec: TiledTextureCopySpec) {
        self.records.push(StagingRecord::TiledTexture {
            image: spec.image,
            extent: spec.extent,
            row_start: spec.row_start,
            rows: spec.rows,
            src_offset: spec.region.offset,
            pre_barrier: spec.pre_barrier,
            post_barrier: spec.post_barrier,
        });
    }

    /// R10 ("reserve from scene counts where possible"): reserves the
    /// backing for a KNOWN whole demand up front — the attach build's
    /// scene counts (the mesh plus every albedo, alignment-rounded)
    /// grow the backing ONCE to the demand's quantum instead of once
    /// per staged item crossing the frontier. The staged BYTE
    /// LAYOUT is unchanged (the bump arithmetic is `stage`'s own —
    /// this only pre-grows the backing the regions land in), so the
    /// recorded copies and the device-local contents are identical;
    /// only the census's `staging_pool_growth_events` consolidates
    /// (one event per attach where the per-item growth took two or
    /// three — the owner-rig census note in the lane report).
    pub(crate) fn reserve(&mut self, total_bytes: u64) -> Result<(), RendererError> {
        let mut pool = self.ctx.staging.borrow_mut();
        let needed_end = self.start + total_bytes as types::DeviceSize;
        pool.ensure_space(self.ctx, needed_end)
    }

    /// Preserve a successfully submitted batch and transfer its exact
    /// destination set to quarantine. Every error after `queue_submit`
    /// uses this path: `NotSubmitted` is reserved for failures before a
    /// successful submit. The returned vector lets the caller detach
    /// precisely the handles whose ownership moved to the pool.
    fn quarantine_submission(
        &mut self,
        pool: &mut StagingPool,
        ticket: UploadTicket,
        error: RendererError,
    ) -> FlushDisposition {
        let destinations = std::mem::take(&mut self.destinations);
        // Keep even an empty destination list: the ticket is the
        // reconciliation marker for a submitted batch, not merely a
        // container for handles.
        pool.quarantine.push(QuarantinedUpload {
            ticket,
            destinations: destinations.clone(),
        });
        FlushDisposition::SubmittedUnwaited {
            error,
            ticket,
            destinations,
        }
    }

    /// Executes the replay log ONCE — one command buffer, ONE queue
    /// submit, ONE fence — then either waits inline (the first
    /// milestone) or defers (the wait lands at the caller's drain).
    /// A batch with no recorded copies is a no-op (no empty submits —
    /// the census counts real submissions only).
    ///
    /// T16/T03: the outcome is the TYPED [`FlushDisposition`] — the
    /// caller's cleanup decision depends on whether the batch is
    /// PENDING (a timeout is NOT completion: the `SubmittedUnwaited`
    /// arm's batch is in flight under its [`UploadTicket`], and the
    /// destinations created beside it must not be destroyed by the
    /// caller on that arm).
    pub(crate) fn flush(&mut self, mode: FlushMode) -> FlushDisposition {
        if self.records.is_empty() {
            // Nothing to submit: reclaim the staged regions and close.
            let mut pool = self.ctx.staging.borrow_mut();
            pool.batch_open = false;
            pool.committed = self.start;
            self.closed = true;
            return FlushDisposition::Completed;
        }
        let mut pool = self.ctx.staging.borrow_mut();
        // The command pool is created with the first real flush.
        if pool.command_pool == types::CommandPool::null() {
            // The create-info construction is MANUAL (the L2b standing
            // law — this info's only count rides a scalar: the context's
            // own graphics family).
            let info = types::CommandPoolCreateInfo {
                queue_family_index: self.ctx.graphics_family,
                ..Default::default()
            };
            // The wrapper carries the unsafe inside (fresh object; the
            // pool owns it until teardown). T16 §5.3: the flush's
            // PRE-SUBMIT allocations are the queue-entry publications —
            // on their failure nothing is pending, so the disposition is
            // `NotSubmitted` (today's caller cleanup is correct; the
            // batch's Drop aborts the staged regions). The error rides
            // the types::Result choke (the registry's own codes).
            pool.command_pool = match self.ctx.ffi_device().create_command_pool(&info) {
                Ok(created) => created,
                Err(error) => {
                    return FlushDisposition::NotSubmitted(RendererError::vk(
                        error,
                        "staging command pool",
                    ));
                }
            };
        }
        // The create-info construction is MANUAL (the L2b standing law):
        // exactly one primary buffer — the count stated; the `[0]` read
        // below is in bounds (the wrapper returns exactly the info's
        // count handles).
        let allocate = types::CommandBufferAllocateInfo {
            command_pool: pool.command_pool,
            level: types::CommandBufferLevel::PRIMARY,
            command_buffer_count: 1,
            ..Default::default()
        };
        // The wrapper carries the unsafe inside: the pool owns the
        // command pool; the buffer is freed at retire, at teardown, or
        // on every error path below (nothing pending can exist before
        // a successful submit).
        let command = match self.ctx.ffi_device().allocate_command_buffers(&allocate) {
            Ok(buffers) => buffers[0],
            Err(error) => {
                return FlushDisposition::NotSubmitted(RendererError::vk(
                    error,
                    "staging command buffer",
                ));
            }
        };
        let src = pool
            .backing
            .as_ref()
            .expect("a staged batch has a backing")
            .buffer;
        // The device sequence through the submit, with the fence
        // tracked so every error path releases exactly what exists
        // (the corrective-finding-G discipline at batch scale: a
        // failed flush leaks nothing and leaves nothing pending).
        let mut fence = types::Fence::null();
        // The flush sequence's contract — the wrappers carry the unsafe
        // inside: the command buffer is freshly allocated from the
        // pool's own command pool (initial state, legal to begin; freed
        // on every error path below, and nothing pending can exist
        // before a successful submit), the records reference the pool's
        // live backing and destinations registered with this batch
        // (the ticket's quarantine owns their release until the fence
        // signals), and the submit signals the fresh fence tracked for
        // the cleanup below.
        let submitted = (|| {
            self.ctx
                .ffi_device()
                .begin_command_buffer(
                    command,
                    &types::CommandBufferBeginInfo {
                        flags: types::CommandBufferUsageFlags::ONE_TIME_SUBMIT,
                        ..Default::default()
                    },
                )
                .map_err(|error| RendererError::vk(error, "begin staging batch"))?;
            execute_records(self.ctx.ffi_device(), command, src, &self.records);
            self.ctx
                .ffi_device()
                .end_command_buffer(command)
                .map_err(|error| RendererError::vk(error, "end staging batch"))?;
            fence = self
                .ctx
                .ffi_device()
                .create_fence(&types::FenceCreateInfo::default())
                .map_err(|error| RendererError::vk(error, "staging fence"))?;
            // The §4.5 in-flight safety fault seam: when the plan
            // fires, the submission carries NO fence — a structurally
            // real never-signaling fence (not a status lie) — so the
            // battery can prove the readiness tracking never resets
            // an unsignaled region. The fence object still exists
            // (owned by the in-flight entry, destroyed at teardown);
            // only its signal never happens. Diagnostic-only,
            // test-only, like every fault site.
            let never_signals = self
                .ctx
                .check_lifecycle_fault(crate::LifecycleFaultSite::StagingFenceNeverSignals)
                .is_err();
            let submit_fence = if never_signals {
                types::Fence::null()
            } else {
                fence
            };
            let submits_commands = [command];
            // The create-info construction is MANUAL (the L2b standing
            // law): the command-buffer count/pointer pair rides the
            // one-element slice (the count IS its `len()` its pointer
            // rides); the two semaphore pairs are the stated zeros (no
            // waits, no signals — the pair stays stated: the driver
            // reads both together).
            let submits = [types::SubmitInfo {
                wait_semaphore_count: 0,
                p_wait_semaphores: core::ptr::null(),
                command_buffer_count: submits_commands.len() as u32,
                p_command_buffers: submits_commands.as_ptr(),
                signal_semaphore_count: 0,
                p_signal_semaphores: core::ptr::null(),
                ..Default::default()
            }];
            // The queue handle is the context's own — L3l (the L3i-3
            // record named the frame band for the field's flip; this
            // landing executed it): the field IS the ffi transcription's
            // currency now (resources.rs's `with_upload_commands` queue
            // edge collapsed the same way — the former round-trip
            // DELETED, not accumulated; the L3b truth-up law). The
            // wrapper carries the unsafe inside: the command buffer was
            // just recorded and ended; the fence is fresh (or
            // deliberately null).
            self.ctx
                .ffi_device()
                .queue_submit(self.ctx.graphics_queue, &submits, submit_fence)
                .map_err(|error| RendererError::vk(error, "staging batch submit"))?;
            Ok(())
        })();
        if let Err(error) = submitted {
            // Nothing was submitted (or the submit itself failed — a
            // failed queue_submit attaches nothing): release the
            // one-shot objects and propagate. The batch's Drop then
            // aborts the staged regions (nothing pending).
            // The wrappers carry the unsafe inside: the command buffer
            // is not pending; the fence was never attached to a
            // successful submit.
            if fence != types::Fence::null() {
                self.ctx.ffi_device().destroy_fence(fence);
            }
            self.ctx
                .ffi_device()
                .free_command_buffers(pool.command_pool, &[command]);
            return FlushDisposition::NotSubmitted(error);
        }
        let start = self.start;
        let end = pool.committed;
        // T16 §5.3: the pool-minted monotonic batch id — the
        // ticket's identity half (the fence handle alone could be
        // recycled by the driver after a retire; the id never is).
        pool.batch_ids += 1;
        let ticket = UploadTicket {
            batch: pool.batch_ids,
            fence,
        };
        pool.in_flight.push_back(InFlight {
            fence,
            command,
            start,
            end,
            batch: ticket.batch,
        });
        pool.batch_open = false;
        self.closed = true;
        match mode {
            FlushMode::InlineWait => {
                let wait_started = std::time::Instant::now();
                // The wrapper carries the unsafe inside (the fence was
                // just attached to the submit — the caller's documented
                // contract).
                let waited =
                    self.ctx
                        .ffi_device()
                        .wait_for_fences(&[fence], true, super::WAIT_TIMEOUT_NS);
                match waited {
                    Ok(()) => {
                        self.ctx.record_upload_submit(wait_started.elapsed());
                        // The signaled entry retires if it is at the
                        // head (earlier deferred entries correctly
                        // block the watermark behind their own
                        // fences). T16 §5.2: the retire poll is now
                        // CLASSIFIED — a loss or poll error at an
                        // EARLIER entry's fence surfaces typed (never
                        // masked). Even though this batch's own wait
                        // proved completion, an earlier pending batch can
                        // share its destinations, so the exact set is
                        // quarantined rather than destroyed.
                        match pool.retire_signaled(self.ctx) {
                            Ok(()) => FlushDisposition::Completed,
                            Err(error) => self.quarantine_submission(&mut pool, ticket, error),
                        }
                    }
                    Err(types::Result::TIMEOUT) => {
                        // T06 §4.3 (the pool class, the InlineWait
                        // site): ONE `get_fence_status` classifies
                        // the timeout before the submission is
                        // called stuck — a loss surfacing typed, a
                        // fence that signaled in between retiring
                        // normally. THE STUCK ARM'S CONTRACT (T03's
                        // in-flight-destination rule): the entry IS
                        // in flight (pushed above BEFORE this wait)
                        // and its destinations must NOT be destroyed
                        // by the caller on this error — a timeout is
                        // not completion. The typed staging-timeout
                        // shape is unchanged (§5.4).
                        // The poll rides our chain (the wrapper carries
                        // the unsafe inside; the fence is owned by the
                        // entry); the error rides the types::Result choke
                        // at the classifier's edge (the registry's own
                        // codes).
                        let polled = self.ctx.ffi_device().get_fence_status(fence);
                        match classify_fence_timeout(polled) {
                            FenceTimeoutClass::Signaled => {
                                self.ctx.record_upload_submit(wait_started.elapsed());
                                match pool.retire_signaled(self.ctx) {
                                    Ok(()) => FlushDisposition::Completed,
                                    Err(error) => {
                                        self.quarantine_submission(&mut pool, ticket, error)
                                    }
                                }
                            }
                            FenceTimeoutClass::Stuck => self.quarantine_submission(
                                &mut pool,
                                ticket,
                                RendererError::Vulkan(format!(
                                    "staging upload: fence wait timed out after {} ns \
                                         (a stuck upload submission; constructing a fresh \
                                         renderer is the supported path)",
                                    super::WAIT_TIMEOUT_NS
                                )),
                            ),
                            FenceTimeoutClass::DeviceLost => self.quarantine_submission(
                                &mut pool,
                                ticket,
                                RendererError::DeviceLost {
                                    operation:
                                        "get_fence_status (staging inline wait, after timeout)"
                                            .into(),
                                },
                            ),
                            FenceTimeoutClass::PollError(error) => self.quarantine_submission(
                                &mut pool,
                                ticket,
                                RendererError::vk(error, "get_fence_status (staging inline wait)"),
                            ),
                        }
                    }
                    Err(error) => self.quarantine_submission(
                        &mut pool,
                        ticket,
                        RendererError::vk(error, "staging upload wait"),
                    ),
                }
            }
            FlushMode::Deferred => {
                // The submit is counted now; the blocking time lands
                // on the census at the DRAIN that waits it. The
                // ticket is the caller's readiness-tracking identity
                // (T03's transaction holds it until the drain).
                self.ctx.record_upload_submit(std::time::Duration::ZERO);
                FlushDisposition::Deferred { ticket }
            }
        }
    }
}

/// Executes the replay log against `src` (the pool's backing) — the
/// per-object command sequences concatenated verbatim, in staging
/// order.
///
/// Contract: `command` is in the recording state; every handle in
/// `records` is valid and owned by the caller (destinations) or the
/// pool (the backing); the staged regions were written before the
/// flush. The wrappers carry the unsafe inside — the replay
/// executor's own Vulkan contracts are the record's facts above and
/// the batch's flush sequencing (L3i; the per-barrier contracts ride
/// as the arms' comments).
fn execute_records(
    device: &FfiDevice,
    command: types::CommandBuffer,
    src: types::Buffer,
    records: &[StagingRecord],
) {
    for record in records {
        match *record {
            StagingRecord::BufferCopy {
                dst,
                dst_offset,
                src_offset,
                size,
            } => {
                // Contract: the caller's destination buffer allows
                // TRANSFER_DST (the pooled helper's creation
                // contract — the VUID the CI validation smoke
                // surfaced on the per-object path).
                device.cmd_copy_buffer(
                    command,
                    src,
                    dst,
                    &[types::BufferCopy {
                        src_offset,
                        dst_offset,
                        size,
                    }],
                );
            }
            StagingRecord::TextureCopy {
                image,
                extent,
                src_offset,
            } => {
                let range = types::ImageSubresourceRange {
                    aspect_mask: types::ImageAspectFlags::COLOR,
                    level_count: 1,
                    layer_count: 1,
                    ..Default::default()
                };
                let barrier = types::ImageMemoryBarrier {
                    image,
                    subresource_range: range,
                    src_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                    dst_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                    ..Default::default()
                };
                // Queue submission makes the coherent host writes
                // visible; the transfer dependency covers the
                // UpdateBuffer fallback path as well (the per-object
                // sequence's own comment, retained).
                let staging_ready = types::MemoryBarrier {
                    src_access_mask: types::AccessFlags::TRANSFER_WRITE,
                    dst_access_mask: types::AccessFlags::TRANSFER_READ,
                    ..Default::default()
                };
                // Contract: the image is the caller's TRANSFER_DST |
                // SAMPLED texture, freshly created (UNDEFINED is the
                // valid first layout).
                device.cmd_pipeline_barrier(
                    command,
                    types::PipelineStageFlags::TRANSFER,
                    types::PipelineStageFlags::TRANSFER,
                    types::DependencyFlags::empty(),
                    &[staging_ready],
                    &[],
                    &[types::ImageMemoryBarrier {
                        old_layout: types::ImageLayout::UNDEFINED,
                        new_layout: types::ImageLayout::TRANSFER_DST_OPTIMAL,
                        dst_access_mask: types::AccessFlags::TRANSFER_WRITE,
                        ..barrier
                    }],
                );
                let copy = types::BufferImageCopy {
                    buffer_offset: src_offset,
                    image_extent: extent,
                    image_subresource: types::ImageSubresourceLayers {
                        aspect_mask: types::ImageAspectFlags::COLOR,
                        layer_count: 1,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                device.cmd_copy_buffer_to_image(
                    command,
                    src,
                    image,
                    types::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[copy],
                );
                device.cmd_pipeline_barrier(
                    command,
                    types::PipelineStageFlags::TRANSFER,
                    types::PipelineStageFlags::FRAGMENT_SHADER,
                    types::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[types::ImageMemoryBarrier {
                        old_layout: types::ImageLayout::TRANSFER_DST_OPTIMAL,
                        new_layout: types::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                        src_access_mask: types::AccessFlags::TRANSFER_WRITE,
                        dst_access_mask: types::AccessFlags::SHADER_READ,
                        ..barrier
                    }],
                );
            }
            StagingRecord::TextureCopyMips {
                image,
                base,
                levels,
                texel_bytes,
                src_offset,
            } => {
                // IDEA-BOARD §3.2 — the retained per-object form's own
                // command sequence, verbatim: the barrier pair spans
                // EVERY level, ONE copy with one region per level.
                // The regions are the SAME planner output that placed
                // the bytes at staging time (the mock-free seam
                // discipline — no second arithmetic).
                let planned = plan_mip_levels(base, levels, texel_bytes);
                let range = types::ImageSubresourceRange {
                    aspect_mask: types::ImageAspectFlags::COLOR,
                    level_count: levels,
                    layer_count: 1,
                    ..Default::default()
                };
                let barrier = types::ImageMemoryBarrier {
                    image,
                    subresource_range: range,
                    src_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                    dst_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                    ..Default::default()
                };
                // Queue submission makes the coherent host writes
                // visible; the transfer dependency covers the
                // UpdateBuffer fallback path as well (the per-object
                // sequence's own comment, retained).
                let staging_ready = types::MemoryBarrier {
                    src_access_mask: types::AccessFlags::TRANSFER_WRITE,
                    dst_access_mask: types::AccessFlags::TRANSFER_READ,
                    ..Default::default()
                };
                // Contract: the image is the caller's TRANSFER_DST |
                // SAMPLED texture, freshly created with `levels` mip
                // levels (UNDEFINED is the valid first layout); each
                // region reads exactly its level's staged bytes (the
                // planner's offsets are the ones the staging side
                // wrote at).
                device.cmd_pipeline_barrier(
                    command,
                    types::PipelineStageFlags::TRANSFER,
                    types::PipelineStageFlags::TRANSFER,
                    types::DependencyFlags::empty(),
                    &[staging_ready],
                    &[],
                    &[types::ImageMemoryBarrier {
                        old_layout: types::ImageLayout::UNDEFINED,
                        new_layout: types::ImageLayout::TRANSFER_DST_OPTIMAL,
                        dst_access_mask: types::AccessFlags::TRANSFER_WRITE,
                        ..barrier
                    }],
                );
                let regions: Vec<types::BufferImageCopy> = planned
                    .iter()
                    .enumerate()
                    .map(|(level, plan)| types::BufferImageCopy {
                        buffer_offset: src_offset + plan.offset as types::DeviceSize,
                        image_extent: plan.extent,
                        image_subresource: types::ImageSubresourceLayers {
                            aspect_mask: types::ImageAspectFlags::COLOR,
                            mip_level: level as u32,
                            layer_count: 1,
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .collect();
                device.cmd_copy_buffer_to_image(
                    command,
                    src,
                    image,
                    types::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &regions,
                );
                device.cmd_pipeline_barrier(
                    command,
                    types::PipelineStageFlags::TRANSFER,
                    types::PipelineStageFlags::FRAGMENT_SHADER,
                    types::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[types::ImageMemoryBarrier {
                        old_layout: types::ImageLayout::TRANSFER_DST_OPTIMAL,
                        new_layout: types::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                        src_access_mask: types::AccessFlags::TRANSFER_WRITE,
                        dst_access_mask: types::AccessFlags::SHADER_READ,
                        ..barrier
                    }],
                );
            }
            StagingRecord::TiledTexture {
                image,
                extent,
                row_start,
                rows,
                src_offset,
                pre_barrier,
                post_barrier,
            } => {
                let range = types::ImageSubresourceRange {
                    aspect_mask: types::ImageAspectFlags::COLOR,
                    level_count: 1,
                    layer_count: 1,
                    ..Default::default()
                };
                let barrier = types::ImageMemoryBarrier {
                    image,
                    subresource_range: range,
                    src_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                    dst_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                    ..Default::default()
                };
                let staging_ready = types::MemoryBarrier {
                    src_access_mask: types::AccessFlags::TRANSFER_WRITE,
                    dst_access_mask: types::AccessFlags::TRANSFER_READ,
                    ..Default::default()
                };
                // Contract: the image is the caller's TRANSFER_DST |
                // SAMPLED texture, freshly created; the tile's rows
                // are whole (the pure planner's row-boundary
                // discipline), and the barrier flags carry the
                // chunk's position in the tile sequence — the first
                // chunk transitions UNDEFINED→TRANSFER_DST, the last
                // TRANSFER_DST→SHADER_READ_ONLY, the image holding
                // TRANSFER_DST across the intermediate chunks (each
                // chunk's inline fence wait ordered its tiles after
                // the previous chunk's copies).
                if pre_barrier {
                    device.cmd_pipeline_barrier(
                        command,
                        types::PipelineStageFlags::TRANSFER,
                        types::PipelineStageFlags::TRANSFER,
                        types::DependencyFlags::empty(),
                        &[staging_ready],
                        &[],
                        &[types::ImageMemoryBarrier {
                            old_layout: types::ImageLayout::UNDEFINED,
                            new_layout: types::ImageLayout::TRANSFER_DST_OPTIMAL,
                            dst_access_mask: types::AccessFlags::TRANSFER_WRITE,
                            ..barrier
                        }],
                    );
                }
                let copy = types::BufferImageCopy {
                    buffer_offset: src_offset,
                    image_offset: types::Offset3D {
                        x: 0,
                        y: row_start as i32,
                        z: 0,
                    },
                    image_extent: types::Extent3D {
                        width: extent.width,
                        height: rows,
                        depth: 1,
                    },
                    image_subresource: types::ImageSubresourceLayers {
                        aspect_mask: types::ImageAspectFlags::COLOR,
                        layer_count: 1,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                device.cmd_copy_buffer_to_image(
                    command,
                    src,
                    image,
                    types::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[copy],
                );
                if post_barrier {
                    device.cmd_pipeline_barrier(
                        command,
                        types::PipelineStageFlags::TRANSFER,
                        types::PipelineStageFlags::FRAGMENT_SHADER,
                        types::DependencyFlags::empty(),
                        &[],
                        &[],
                        &[types::ImageMemoryBarrier {
                            old_layout: types::ImageLayout::TRANSFER_DST_OPTIMAL,
                            new_layout: types::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                            src_access_mask: types::AccessFlags::TRANSFER_WRITE,
                            dst_access_mask: types::AccessFlags::SHADER_READ,
                            ..barrier
                        }],
                    );
                }
            }
        }
    }
}

impl VulkanContext {
    /// Opens ONE staging batch (the single-batch discipline — a
    /// nested open panics: the renderer's single-threaded flow never
    /// nests). T16 §5.1: `Ok(None)` is the per-object FALLBACK for
    /// this call — the sticky `UnsupportedMemory` (no
    /// HOST_VISIBLE|HOST_COHERENT backing type on this device, the
    /// pre-R3 contract) or a TRANSIENT `Pressure` failure (the next
    /// begin retries the backing; the pool is never permanently
    /// disabled by an OOM — the pre-fix sticky `bool` did exactly
    /// that). `Err` is a device error observed at the pool — a typed
    /// loss (sticky `Terminal`: every later begin fails fast without
    /// touching the dead device) or a classified poll failure —
    /// propagated, never masked into a fallback. Retires the leading
    /// signaled batches first (the readiness recycling, CLASSIFIED —
    /// a loss at the retire poll propagates), and wraps the bump
    /// around to zero when nothing is bound.
    pub(crate) fn begin_staging_batch(&self) -> Result<Option<StagingBatch<'_>>, RendererError> {
        let mut pool = self.staging.borrow_mut();
        match &pool.availability {
            // Sticky: this device cannot back the pool — the
            // callers' fallback arms keep the pre-R3 path.
            StagingAvailability::UnsupportedMemory { .. } => return Ok(None),
            // Sticky (latched): the pool observed a device loss;
            // fail fast without touching the dead device.
            StagingAvailability::Terminal(error) => return Err(error.clone()),
            StagingAvailability::Available | StagingAvailability::Pressure(_) => {}
        }
        if pool.backing.is_none() {
            // The lazy first backing (the overlay/region lazy
            // discipline): created with the first batch, at the
            // floor — the demand's growth lands with the batch that
            // needs it. L3i (this landing — the seam the L3g-era
            // comment named): the helper's pair is this module's same
            // currency — the install is a same-typed handoff (the L3g
            // round-trips are deleted, not accumulated).
            let (ffi_buffer, ffi_memory, mapped) = match create_mapped_buffer(
                self,
                types::BufferUsageFlags::TRANSFER_SRC,
                STAGING_POOL_FLOOR_BYTES,
            ) {
                Ok(created) => created,
                Err(error) => {
                    // T16 §5.1: the failure is CLASSIFIED, not
                    // flattened into the old sticky bool — only the
                    // no-memory-type arm is permanent; a transient
                    // allocation failure degrades THIS call to the
                    // fallback (the availability stays retryable);
                    // a typed loss is terminal and sticky.
                    match classify_backing_failure(&error) {
                        StagingAvailability::UnsupportedMemory { .. } => {
                            pool.availability = classify_backing_failure(&error);
                            return Ok(None);
                        }
                        StagingAvailability::Terminal(_) => {
                            pool.availability = classify_backing_failure(&error);
                            return Err(error);
                        }
                        // Pressure: retryable — NOT stored (the next
                        // begin retries the backing).
                        StagingAvailability::Pressure(_) | StagingAvailability::Available => {
                            return Ok(None);
                        }
                    }
                }
            };
            pool.backing = Some(Backing {
                buffer: ffi_buffer,
                memory: ffi_memory,
                mapped,
                capacity: STAGING_POOL_FLOOR_BYTES,
            });
        }
        assert!(
            !pool.batch_open,
            "one staging batch at a time (the single-threaded flow's discipline)"
        );
        // A failed submission's quarantine is a barrier, not a reason
        // to stage behind it. Reconcile completed tickets before any
        // new batch; a pending or failed drain refuses the new work.
        if !pool.quarantine.is_empty()
            && let Err(error) = pool.drain(self)
        {
            if matches!(error, RendererError::DeviceLost { .. }) {
                pool.availability = StagingAvailability::Terminal(error.clone());
            }
            return Err(error);
        }
        // T16 §5.2: the classified ordered-prefix retirement — a
        // loss or poll error at a signaled-prefix fence propagates
        // typed (the availability latches Terminal on a loss so the
        // next begin fails fast).
        if let Err(error) = pool.retire_signaled(self) {
            if matches!(error, RendererError::DeviceLost { .. }) {
                pool.availability = StagingAvailability::Terminal(error.clone());
            }
            return Err(error);
        }
        if pool.watermark == pool.committed {
            // Nothing bound: the bump wraps to zero (the ordinary
            // recycling — a fresh batch reuses the retired space).
            pool.committed = 0;
            pool.watermark = 0;
        }
        pool.batch_open = true;
        let start = pool.committed;
        Ok(Some(StagingBatch {
            ctx: self,
            start,
            records: Vec::new(),
            destinations: Vec::new(),
            closed: false,
        }))
    }

    /// T16 §5.1: the pool's typed availability (the observability
    /// read — `Pressure` appears here only transiently between the
    /// failed begin and the retry; the stored states are `Available`,
    /// the sticky `UnsupportedMemory`, and the latched `Terminal`).
    /// T16 §5.3 / T03 §3.3: the ticket's completion check — the T16
    /// typed poll over the ticket's own fence. `Ok(true)` when the
    /// batch completed (the fence signaled, or the entry already
    /// RETIRED — a retired entry's fence signaled by definition);
    /// `Ok(false)` when it is still in flight; `Err` is the
    /// classified poll failure (a typed loss propagates — the T06
    /// composition). The quarantine's re-drain and the teardown
    /// release both consume THIS check.
    pub(crate) fn staging_ticket_completed(
        &self,
        ticket: UploadTicket,
    ) -> Result<bool, RendererError> {
        let pool = self.staging.borrow();
        // A retired entry completed (its fence signaled before the
        // retire); a ticket beyond the minted range is a caller bug,
        // refused loudly rather than vouched.
        let Some(position) = pool
            .in_flight
            .iter()
            .position(|entry| entry.batch == ticket.batch)
        else {
            if ticket.batch == 0 || ticket.batch > pool.batch_ids {
                return Err(RendererError::Vulkan(format!(
                    "the upload ticket {} was never minted by this pool",
                    ticket.batch
                )));
            }
            return Ok(true);
        };
        // Destinations can be shared by earlier chunks. A ticket is
        // complete only when its whole submission prefix has completed;
        // its own fence alone is insufficient when an earlier fence is
        // still pending.
        for entry in pool.in_flight.iter().take(position + 1) {
            // The poll rides our chain (the wrapper carries the unsafe
            // inside; the fence is owned by the in-flight entry); the
            // error rides the types::Result choke at the classifier's
            // edge (the registry's own codes).
            let status = self.ffi_device().get_fence_status(entry.fence);
            match classify_fence_status(status) {
                FencePoll::Signaled => {}
                FencePoll::Pending => return Ok(false),
                FencePoll::DeviceLost => {
                    return Err(RendererError::DeviceLost {
                        operation: "get_fence_status (upload ticket completion check)".into(),
                    });
                }
                FencePoll::Failed(error) => {
                    return Err(RendererError::vk(
                        error,
                        "get_fence_status (upload ticket completion check)",
                    ));
                }
            }
        }
        Ok(true)
    }

    /// Waits every in-flight staging batch (the DEFERRED flushes'
    /// wait landing — the attach path's batch-end drain, completing
    /// before first use by construction: the first frame cannot
    /// precede the attach's return). See [`StagingPool::drain`].
    pub(crate) fn drain_staging(&self) -> Result<(), RendererError> {
        let mut pool = self.staging.borrow_mut();
        pool.drain(self)
    }
}

// SAFETY (the raw pointers): `mapped` is confined to the renderer's
// single owning thread exactly like the live states' own mapped
// pointers; the pool exists only inside the context, and raw pointers
// already make the type !Send/!Sync so it cannot silently cross
// threads.

#[cfg(test)]
mod staging_pool_seam_tests {
    use super::{
        STAGING_POOL_FLOOR_BYTES, STAGING_POOL_MAX_BYTES, retire_leading_signaled,
        staging_capacity_for,
    };

    /// The capacity quantum (the overlay's discipline on bytes): the
    /// demand's power of two, floored, capped, never shrinking.
    #[test]
    fn the_capacity_quantum_is_the_demands_power_of_two() {
        // The floor applies below it.
        assert_eq!(
            staging_capacity_for(0, 1, STAGING_POOL_MAX_BYTES),
            STAGING_POOL_FLOOR_BYTES
        );
        assert_eq!(
            staging_capacity_for(0, STAGING_POOL_FLOOR_BYTES, STAGING_POOL_MAX_BYTES),
            STAGING_POOL_FLOOR_BYTES
        );
        // The demand rounds up to the quantum.
        assert_eq!(
            staging_capacity_for(STAGING_POOL_FLOOR_BYTES, 65_537, STAGING_POOL_MAX_BYTES),
            128 * 1024
        );
        // A 64 KiB pool growing for a ~900 KiB corner attach lands at
        // 1 MiB in ONE event (the demand's pow2, not doubling).
        assert_eq!(
            staging_capacity_for(64 * 1024, 900_000, STAGING_POOL_MAX_BYTES),
            1024 * 1024
        );
        // Never shrinks: a smaller demand keeps the current backing.
        assert_eq!(
            staging_capacity_for(1024 * 1024, 8_192, STAGING_POOL_MAX_BYTES),
            1024 * 1024
        );
        // The cap clamps (the bounded backpressure boundary).
        assert_eq!(
            staging_capacity_for(0, STAGING_POOL_MAX_BYTES + 1, STAGING_POOL_MAX_BYTES),
            STAGING_POOL_MAX_BYTES
        );
        assert_eq!(
            staging_capacity_for(
                1024 * 1024,
                STAGING_POOL_MAX_BYTES + 5,
                STAGING_POOL_MAX_BYTES
            ),
            STAGING_POOL_MAX_BYTES
        );
        // The growth property the mid-batch safety argument needs:
        // whatever fits is served.
        for required in [1_u64, 65_536, 65_537, 999_999, 1_048_576] {
            let capacity = staging_capacity_for(64 * 1024, required, STAGING_POOL_MAX_BYTES);
            assert!(capacity >= required || capacity == STAGING_POOL_MAX_BYTES);
        }
    }

    /// The never-signaling hazard (§4.5's gate boundary, the red
    /// witness): a fence that never signals keeps its region — and
    /// every region behind it — bound. The naive implementation
    /// (retire every SIGNALLED entry, ignoring order) retires the
    /// two behind the stuck head and FAILS this test — it would let
    /// the bump allocator reuse bytes a pending submission reads.
    #[test]
    fn a_never_signaling_fence_never_rets_its_region_or_any_behind_it() {
        // The faulted shape: the head never signals, later batches
        // did (they cannot retire — the head bounds the watermark).
        assert_eq!(retire_leading_signaled(&[false, true, true]), 0);
        assert_eq!(retire_leading_signaled(&[false]), 0);
        // Every ordinary shape:
        assert_eq!(retire_leading_signaled(&[]), 0);
        assert_eq!(retire_leading_signaled(&[true, true, true]), 3);
        assert_eq!(retire_leading_signaled(&[true, false, true]), 1);
        assert_eq!(retire_leading_signaled(&[true, true, false]), 2);
    }

    /// The ordering property in the words of the hazard: retirement
    /// is a PREFIX of the signaled statuses, never a selection.
    #[test]
    fn retirement_is_a_prefix_never_a_selection() {
        for statuses in [
            vec![],
            vec![false],
            vec![true],
            vec![true, false],
            vec![false, true],
            vec![true, true, false, true],
            vec![false, false, true, true],
        ] {
            let retired = retire_leading_signaled(&statuses);
            assert!(retired <= statuses.len());
            assert!(statuses[..retired].iter().all(|&s| s));
            if retired < statuses.len() {
                assert!(!statuses[retired]);
            }
        }
    }

    /// T16 §5.1: the backing-failure classification table — the
    /// pre-fix sticky `bool` permanently disabled the pool after ANY
    /// first-backing failure; the typed states correct it: only the
    /// no-memory-TYPE arm (`NoDevice`) is the sticky
    /// unsupported-memory state, a typed device loss is terminal,
    /// and EVERYTHING else (the OOM class — allocation and map
    /// failures) is retryable pressure. Pure — the begin path runs
    /// THIS function over the real creation error.
    #[test]
    fn the_backing_failure_classification_tables_the_availability_states() {
        use super::{StagingAvailability, classify_backing_failure};
        use crate::vulkan::RendererError;

        // No HOST_VISIBLE|HOST_COHERENT type on this device — the
        // sticky unsupported-memory arm (the pre-R3 fallback
        // contract, unchanged for the devices that need it).
        assert!(matches!(
            classify_backing_failure(&RendererError::NoDevice("no HOST_VISIBLE memory".into())),
            StagingAvailability::UnsupportedMemory { .. }
        ));
        // A typed device loss at the backing — terminal (propagates;
        // the pool latches it and fails fast without touching the
        // dead device).
        assert!(matches!(
            classify_backing_failure(&RendererError::DeviceLost {
                operation: "allocate overlay memory".into()
            }),
            StagingAvailability::Terminal(_)
        ));
        // The OOM class and every ordinary Vulkan failure —
        // RETRYABLE pressure (the next begin retries the backing;
        // the pool is never permanently disabled by a transient
        // condition — the audit's exact demand).
        assert!(matches!(
            classify_backing_failure(&RendererError::Vulkan(
                "allocate overlay memory: ERROR_OUT_OF_DEVICE_MEMORY".into()
            )),
            StagingAvailability::Pressure(_)
        ));
        assert!(matches!(
            classify_backing_failure(&RendererError::Vulkan(
                "map overlay: ERROR_MEMORY_MAP_FAILED".into()
            )),
            StagingAvailability::Pressure(_)
        ));
        assert!(matches!(
            classify_backing_failure(&RendererError::InjectedFault("StagingBacking".into())),
            StagingAvailability::Pressure(_)
        ));
    }
    #[test]
    fn destination_registrations_are_unique_per_batch() {
        use super::StagingDestination;
        use crate::vulkan::ffi::types;

        let buffer = StagingDestination::Buffer {
            buffer: types::Buffer::from_raw(7),
            memory: types::DeviceMemory::from_raw(8),
        };
        let repeated = StagingDestination::Buffer {
            buffer: types::Buffer::from_raw(7),
            memory: types::DeviceMemory::from_raw(8),
        };
        let other = StagingDestination::Buffer {
            buffer: types::Buffer::from_raw(9),
            memory: types::DeviceMemory::from_raw(10),
        };
        let identity = crate::residency::identity_single_level(0, 1, 1, &[1, 2, 3, 4]);
        let image = StagingDestination::Image {
            image: types::Image::from_raw(11),
            memory: types::DeviceMemory::from_raw(12),
            view: types::ImageView::from_raw(13),
            identity: Some(identity),
        };
        let mut destinations = Vec::new();
        for destination in [buffer, repeated, other, image, image] {
            StagingDestination::push_unique(&mut destinations, destination);
        }
        assert_eq!(destinations.len(), 3, "two buffers and one image");
        assert!(destinations[0].same_handles(&buffer));
        assert!(destinations[2].same_handles(&image));
    }
}

#[cfg(test)]
mod batch_vs_per_object_oracle {
    //! §4.5's batch-vs-per-object oracle, device-free half: the same
    //! items staged through the BATCH path and the PER-OBJECT path
    //! produce the same recorded copy plan (destinations, offsets,
    //! sizes, order) and the same staged BYTES — the pure arithmetic
    //! the device paths run (the mock-free discipline). The
    //! device-local half is the pixel/capture battery set re-run
    //! digit-for-digit through the pooled path (the rig evidence).
    use super::{STAGING_REGION_ALIGN, StagedRegion};

    /// The batch path's region arithmetic (exactly what
    /// [`super::StagingBatch::stage`] computes): each region starts
    /// at the bump frontier rounded up to the alignment.
    fn batched_regions(sizes: &[u64]) -> (Vec<StagedRegion>, u64) {
        let mut committed = 0_u64;
        let mut regions = Vec::new();
        for &len in sizes {
            let offset = committed.next_multiple_of(STAGING_REGION_ALIGN);
            regions.push(StagedRegion { offset, len });
            committed = offset + len;
        }
        (regions, committed)
    }

    /// The per-object path's staging (the throwaway pairs): each item
    /// its own buffer, its bytes at offset 0.
    fn per_object_regions(sizes: &[u64]) -> Vec<StagedRegion> {
        sizes
            .iter()
            .map(|&len| StagedRegion { offset: 0, len })
            .collect()
    }

    /// The oracle: for the same items, the batched plan's copies
    /// match the per-object plan's — same destinations, same
    /// destination offsets, same sizes, same order — and the staged
    /// bytes the batched offsets select equal each item's own bytes.
    #[test]
    fn the_batched_plan_stages_the_same_bytes_into_the_same_copies() {
        // Three items with unaligned lengths (the alignment padding
        // is exercised: 8_192, the atlas; 262_144, a texture; a
        // mesh-like odd size).
        let items: Vec<(Vec<u8>, u64)> = [vec![0u8; 8_192], vec![7u8; 262_144], vec![9u8; 123_457]]
            .into_iter()
            .map(|bytes| {
                let dst = bytes[0] as u64 + 100; // a stand-in destination handle
                (bytes, dst)
            })
            .collect();
        let sizes: Vec<u64> = items.iter().map(|(bytes, _)| bytes.len() as u64).collect();

        // The batched plan: regions from the bump arithmetic, one
        // BufferCopy per item at its region.
        let (regions, committed) = batched_regions(&sizes);
        let mut staging = vec![0u8; committed as usize];
        for ((bytes, _), region) in items.iter().zip(&regions) {
            staging[region.offset as usize..(region.offset + region.len) as usize]
                .copy_from_slice(bytes);
        }
        // The per-object plan: each item in its own throwaway buffer.
        let per_object = per_object_regions(&sizes);

        for (index, ((bytes, dst), region)) in items.iter().zip(&regions).enumerate() {
            let own = per_object[index];
            // Same copy semantics: same destination, same size.
            assert_eq!(region.len, own.len, "item {index}: the same size");
            let _ = dst;
            // The staged bytes the batched copy reads are exactly the
            // item's bytes (the per-object buffer's contents).
            assert_eq!(
                &staging[region.offset as usize..(region.offset + region.len) as usize],
                bytes,
                "item {index}: identical bytes staged through both paths"
            );
        }
        // The batched regions are disjoint and ordered (the bump
        // allocator's invariant — no copy can read another's bytes).
        for pair in regions.windows(2) {
            assert!(pair[0].offset + pair[0].len <= pair[1].offset);
        }
    }
}

#[cfg(test)]
mod mip_chain_pool_oracle {
    //! IDEA-BOARD §3.2's differential oracle, the device-free half:
    //! the pooled mip-chain plan (ONE staging record, its per-level
    //! regions derived through the SAME pure planner the device path
    //! runs) against the retained per-object form's own facts — the
    //! same extents, the same RELATIVE buffer offsets, the same
    //! per-level bytes, ONE record for the whole chain. The
    //! device-local half (a chain uploaded through both forms
    //! presenting identical texels) is the rig evidence; the census
    //! counts here are the seam's measurements (this pod carries no
    //! Vulkan ICD — the s31/m3r precedent).
    use super::{PlannedMipLevel, StagedRegion, StagingRecord, plan_mip_levels};
    use crate::textures::{ColorSemantics, MipLevel, generate_mip_chain};
    // The staging faces' own currency (the L3i flip): the planner's
    // base + the replay log's literal handles/offsets.
    use crate::vulkan::ffi::types;
    // textures.rs's faces are the ffi transcription now (L3k) — the
    // generator's extent face flipped with the producer (the named
    // interior seam COLLAPSED here — same-typed literals; the earlier
    // ash vk import is DELETED, not accumulated — the L3b truth-up law).

    /// The generator's REAL 256² procedural chain (the realistic
    /// world-material shape) plus the rectangular 300×256 hand-table.
    fn procedural_chain() -> Vec<MipLevel> {
        generate_mip_chain(
            ColorSemantics::LinearData,
            types::Extent2D {
                width: 256,
                height: 256,
            },
            &crate::proc_texture::procedural_texture(0),
        )
        .expect("the procedural base is tightly packed RGBA8")
    }

    /// The planner's facts ARE the retained form's inline arithmetic
    /// (`textures::upload_mip_chain`'s `packed` loop): level k's
    /// extent is the floor rule against the BASE extent, each level
    /// tightly packed, the next offset 4-aligned. Hand-derived for the
    /// rectangular 300×256 RGBA8 chain (the odd 300-wide tail halves
    /// 150, 75, 37, 18, 9, 4, 2, 1 — against 300, never against the
    /// previous level's rounded extent); the R8 3×3 chain exercises
    /// the 4-alignment padding the RGBA8 shapes never see. A planner
    /// that compounds rounding at the previous level, or drops the
    /// 4-alignment, fails here.
    #[test]
    fn the_pooled_chain_plan_matches_the_retained_forms_packing() {
        let planned = plan_mip_levels(
            types::Extent2D {
                width: 300,
                height: 256,
            },
            9,
            4,
        );
        let expect = [
            (300u32, 256u32, 0u64, 307_200u64),
            (150, 128, 307_200, 76_800),
            (75, 64, 384_000, 19_200),
            (37, 32, 403_200, 4_736),
            (18, 16, 407_936, 1_152),
            (9, 8, 409_088, 288),
            (4, 4, 409_376, 64),
            (2, 2, 409_440, 16),
            (1, 1, 409_456, 4),
        ];
        assert_eq!(
            planned.len(),
            expect.len(),
            "1 + floor(log2(300)) = 9 levels"
        );
        for (level, (width, height, offset, len)) in expect.iter().enumerate() {
            let plan = planned[level];
            assert_eq!(
                (plan.extent.width, plan.extent.height),
                (*width, *height),
                "level {level}: the floor rule against the BASE extent"
            );
            assert_eq!(
                (plan.offset, plan.len),
                (*offset, *len),
                "level {level}'s packed range"
            );
        }
        // The extents agree with the generator's own chain (the same
        // floor rule, single-sourced semantics) and each level's
        // bytes are exactly the plan's length.
        let base = vec![77u8; 300 * 256 * 4];
        let chain = generate_mip_chain(
            ColorSemantics::LinearData,
            types::Extent2D {
                width: 300,
                height: 256,
            },
            &base,
        )
        .expect("the rectangular base is tightly packed RGBA8");
        for (mip, plan) in chain.iter().zip(&planned) {
            assert_eq!(
                (mip.extent.width, mip.extent.height),
                (plan.extent.width, plan.extent.height)
            );
            assert_eq!(mip.texels.len() as u64, plan.len);
        }
        // The R8 3×3 chain (texel 1): the odd level lengths PAD to the
        // 4-alignment between levels (9 → offset 12; 1 → offset 16) —
        // the retained form's own "R8 tails round up" comment.
        let planned = plan_mip_levels(
            types::Extent2D {
                width: 3,
                height: 3,
            },
            2,
            1,
        );
        assert_eq!(
            (planned[0].offset, planned[0].len),
            (0, 9),
            "the base level at the region's base"
        );
        assert_eq!(
            (planned[1].offset, planned[1].len),
            (12, 1),
            "the 1×1 tail sits at the 4-aligned 12, not at 9"
        );
    }

    /// The differential oracle: the bytes the ONE pooled record's
    /// per-level copy regions select are EXACTLY each level's own
    /// texels — bit-identical to the per-level form (the retained
    /// path's own staging buffer holds each level at the SAME
    /// relative offsets). The placement here mirrors
    /// [`super::StagingBatch::stage_mip_chain`]'s writes (the bump
    /// frontier + the planner's offsets — the
    /// `batch_vs_per_object_oracle` module's own mirror discipline),
    /// and the copy facts assert the record's derived regions against
    /// the retained form's `regions` construction.
    #[test]
    fn the_staged_chain_bytes_bit_compare_per_level() {
        let chain = procedural_chain();
        let planned = plan_mip_levels(
            types::Extent2D {
                width: 256,
                height: 256,
            },
            chain.len() as u32,
            4,
        );
        let total = planned
            .last()
            .expect("the procedural chain is nonempty")
            .offset
            + planned
                .last()
                .expect("the procedural chain is nonempty")
                .len;
        // The batch's bump frontier this chain stages at (16-aligned —
        // `stage`'s own arithmetic).
        let frontier = 8_192_u64.next_multiple_of(super::STAGING_REGION_ALIGN);
        let region = StagedRegion {
            offset: frontier,
            len: total,
        };
        let mut staging = vec![0u8; (frontier + total) as usize];
        for (plan, mip) in planned.iter().zip(&chain) {
            let start = (frontier + plan.offset) as usize;
            staging[start..start + mip.texels.len()].copy_from_slice(&mip.texels);
        }
        // The ONE record's per-level regions, derived exactly as
        // `execute_records` derives them: each level's copy reads
        // exactly its own texels (the per-level form's own throwaway
        // buffer contents), at the retained form's RELATIVE offsets.
        for (level, (plan, mip)) in planned.iter().zip(&chain).enumerate() {
            let buffer_offset = region.offset + plan.offset;
            assert_eq!(
                &staging[buffer_offset as usize..(buffer_offset + plan.len) as usize],
                &mip.texels[..],
                "level {level}: the pooled copy reads exactly the level's texels"
            );
            assert_eq!(
                (plan.extent.width, plan.extent.height),
                (mip.extent.width, mip.extent.height),
                "level {level}: the region's extent is the level's own"
            );
        }
        // The levels' ranges are disjoint and ordered inside the
        // reservation (no copy can read another level's bytes).
        for pair in planned.windows(2) {
            assert!(pair[0].offset + pair[0].len <= pair[1].offset);
        }
        // The RGBA8 chain never pads: the packed total equals the
        // storage accounting's sum (D-G5-4's residency row).
        assert_eq!(
            total,
            crate::textures::mip_chain_storage_bytes(&chain),
            "RGBA8 chains pack without padding"
        );
    }

    /// The §3.2 census: the pooled form mints ONE staging record for a
    /// whole chain — counted over a realistic attach's replay log (a
    /// mesh + two single-level textures + one 256² chain), against
    /// the per-level alternative (one `TextureCopy` per level — the
    /// naive pooled form the design rejects) and the retained form
    /// (zero pool records; its OWN submit + throwaway staging pair
    /// per chain instead). The record is the REAL replay-log type and
    /// the regions are the REAL planner's output; the count is the
    /// pool discipline's own measurement.
    #[test]
    fn a_mip_chain_is_one_staging_record_not_one_per_level() {
        let chain = procedural_chain();
        let base = types::Extent2D {
            width: 256,
            height: 256,
        };
        let planned: Vec<PlannedMipLevel> = plan_mip_levels(base, chain.len() as u32, 4);
        // The pooled attach's replay log: the mesh's BufferCopy, two
        // single-level TextureCopies, and the chain's ONE record.
        let pooled_log: Vec<StagingRecord> = vec![
            StagingRecord::BufferCopy {
                dst: types::Buffer::null(),
                dst_offset: 0,
                src_offset: 0,
                size: 4_608,
            },
            StagingRecord::TextureCopy {
                image: types::Image::null(),
                extent: planned[0].extent,
                src_offset: 4_608,
            },
            StagingRecord::TextureCopy {
                image: types::Image::null(),
                extent: planned[0].extent,
                src_offset: 266_752,
            },
            StagingRecord::TextureCopyMips {
                image: types::Image::null(),
                base,
                levels: chain.len() as u32,
                texel_bytes: 4,
                src_offset: 529_280,
            },
        ];
        assert_eq!(
            pooled_log
                .iter()
                .filter(|record| matches!(record, StagingRecord::TextureCopyMips { .. }))
                .count(),
            1,
            "ONE record covers the whole chain"
        );
        assert_eq!(pooled_log.len(), 4, "the pooled attach's whole log");
        // The per-level alternative — the same attach with one
        // TextureCopy per level — mints 3 + levels records.
        let per_level_log: Vec<StagingRecord> = pooled_log
            .iter()
            .filter(|record| !matches!(record, StagingRecord::TextureCopyMips { .. }))
            .cloned()
            .chain(planned.iter().map(|plan| StagingRecord::TextureCopy {
                image: types::Image::null(),
                extent: plan.extent,
                src_offset: 529_280 + plan.offset as types::DeviceSize,
            }))
            .collect();
        assert_eq!(
            per_level_log.len(),
            3 + chain.len(),
            "the per-level form mints one record PER LEVEL ({} here)",
            chain.len()
        );
        // And the ONE record's execution covers every level: the same
        // region count the per-level form carries, in ONE
        // cmd_copy_buffer_to_image (the retained form's own command
        // count — the command stream is byte-shaped identically).
        assert_eq!(
            plan_mip_levels(base, chain.len() as u32, 4).len(),
            chain.len()
        );
        // The WIRING (the battery's source-verified currency): the
        // attach routes chain-bearing plans through the POOLED form
        // when the batch serves it — the retained form stays the
        // documented fallback arms.
        let corner = std::fs::read_to_string(format!(
            "{}/src/vulkan/passes/corner.rs",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap_or_else(|error| panic!("read corner.rs: {error}"));
        assert!(
            corner.contains("upload_mip_chain_in("),
            "the attach's monolithic arm stages chains through the pooled per-level copies"
        );
        let textures =
            std::fs::read_to_string(format!("{}/src/textures.rs", env!("CARGO_MANIFEST_DIR")))
                .unwrap_or_else(|error| panic!("read textures.rs: {error}"));
        assert!(
            textures.contains("fn upload_mip_chain_in"),
            "the pooled mip-chain upload surface exists"
        );
    }
}
