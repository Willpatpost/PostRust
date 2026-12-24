//! Frame synchronization and commands (P4 S4 — design §5.1's frame
//! row): `FrameState` — per-slot command buffers, fences, per-image
//! present-wait semaphores, timestamps, overlay slots — the frame
//! outcome, and the full wait -> acquire -> (recreate) -> record ->
//! submit -> present flow (`render_frame`, the coordinator's host
//! half). The S4 split was a pure move from vulkan.rs; A04 (design
//! §3.4 + §5.4) then collapsed the flow's parameter set and named
//! its phases — no behavior change in either step:
//!
//! **The §3.4 collapse (19 → 6):** the four owning states stay four
//! explicit `&mut` parameters (the ownership argument the original
//! parameter-list comment defended — the design agrees with it and
//! disagrees only about the input half); the fifteen input/policy
//! parameters collapsed into TWO values: [`FramePolicy`]
//! (construction-time config, `Copy`) and [`InternalFrame`] (the
//! validated, repacked submission one level down, plus the [`FramePlan`]
//! derived from it — a borrow bundle). The same Options and slices
//! flow through, named by one struct instead of positional
//! parameters; the preparation pair and `recreate_swapchain` take
//! the same two values (the policy one level down each time).
//!
//! **The §5.4 phases:** `render_frame` is now the phase ladder in
//! call order — `validate_proxy_materials` → `prepare_frame` (the
//! S4-extracted preparation pair) → `wait_slot_fence` →
//! `acquire_with_retry` → `guard_image_and_read_timestamps` →
//! `upload_frame_data` → `present_semaphore_for` →
//! `record_command_buffer` → `commit_slot_fence` →
//! `submit_command_buffer` → `present_image`, with phases 5-8
//! grouped in [`acquire_to_submit`] and every error inside them
//! routed through [`dispose_failed_acquisition`] (CA-10's
//! acquisition disposition — the slot fence's reset is DEFERRED to
//! the commit between record and submit, so no post-acquire failure
//! can strand the slot). Each phase is a
//! private function of this module — not a phase trait, not
//! extensible at runtime; the ordering is the code. Where S3/S4 had
//! already landed a piece of a phase (the preparation pair, the
//! per-family record functions, the plan), the phase below is the
//! remaining wiring only — each phase's doc names the overlap.
//!
//! **Zero-cost statement (§3.4):** [`FramePolicy`] and
//! [`InternalFrame`] are `Copy` borrow bundles — no `Vec`, no `Box`,
//! no trait objects; construction is stack assembly the compiler
//! elides. No per-frame heap allocation and no dyn dispatch were
//! introduced anywhere in the flow. The behavioral half of the proof
//! is the batteries' identical `FrameOutcome`s and allocation
//! counters (the A04 gate set); the type-level half is
//! `policy_tests::the_collapsed_frame_parameters_are_copy_stack_data`.

mod record;
mod upload;
pub(crate) use record::RecordedCaptures;
use record::record_command_buffer;
use upload::upload_frame_data;

use super::RendererError;
use super::WAIT_TIMEOUT_NS;
use super::capture::{
    CaptureFrameEvent, CaptureHandshake, CaptureState, ShadowReadbackState, capture_publication,
    queue_environment_message,
};
use super::context::{RecordedDrawCounts, VulkanContext};
use super::ffi::types as ftypes;
use super::frame_plan::FramePlan;
use super::frame_prepare::{FramePreparationResult, prepare_after_recreation, prepare_frame};
use super::pipelines::PipelineState;
use super::proxy_draw;
use super::resources::create_mapped_buffer;
use super::swapchain::{SwapchainState, mark_suboptimal};
use super::{FenceTimeoutClass, classify_fence_timeout};
use crate::config::{
    CaptureSurfacePreference, DemoScenePreference, DynamicClamp, FRAMES_IN_FLIGHT,
    PresentModePreference,
};
use crate::overlay::OverlayVertex;
use crate::submission::FrameInputs;

/// A single frame slot owns this mapping. The slot fence must have
/// signaled before growing or writing it.
#[derive(Default)]
struct OverlaySlot {
    buffer: ftypes::Buffer,
    memory: ftypes::DeviceMemory,
    mapped: *mut core::ffi::c_void,
    capacity: u32,
}

impl OverlaySlot {
    fn capacity_for(current: u32, required: usize) -> u32 {
        let limit = crate::overlay::overlay_capacity_vertices() / FRAMES_IN_FLIGHT;
        let required = required.min(limit as usize) as u32;
        if required <= current {
            return current;
        }
        required.next_power_of_two().min(limit)
    }

    fn reserve(&mut self, ctx: &VulkanContext, required: usize) -> Result<(), RendererError> {
        let capacity = Self::capacity_for(self.capacity, required);
        if capacity != self.capacity {
            let bytes = u64::from(capacity) * size_of::<OverlayVertex>() as u64;
            // L3l: resources.rs and this module are the ffi
            // transcription's currency now (the L3g-4 carve row's
            // designated collapse — frame.rs's own migration): the
            // helper's return is a SAME-TYPED handoff into this slot's
            // pair (the L3g-era vk round-trips DELETED, not
            // accumulated; the L3b truth-up law).
            let (buffer, memory, mapped) =
                create_mapped_buffer(ctx, ftypes::BufferUsageFlags::VERTEX_BUFFER, bytes)?;
            self.destroy(ctx);
            *self = Self {
                buffer,
                memory,
                mapped,
                capacity,
            };
        }
        Ok(())
    }

    fn destroy(&mut self, ctx: &VulkanContext) {
        if self.capacity > 0 {
            // The pair and its mapping are this slot's own; the
            // manifest's overlay rule — a slot's buffer grows
            // only after that slot's fence wait — makes the reserve
            // replacement safe, and the frame-state teardown runs
            // after the owning Renderer's device idle; the default
            // reset below makes the destroy exactly-once. L3l: the
            // wrappers carry the unsafe inside (the unmap→destroy→
            // free order EXACT).
            ctx.ffi_device().unmap_memory(self.memory);
            ctx.ffi_device().destroy_buffer(self.buffer);
            ctx.ffi_device().free_memory(self.memory);
            *self = Self::default();
        }
    }
}

/// Sync objects, command buffers, and the timestamp pool, per frames-in-
/// flight slot, plus per-swapchain-image state.
pub(crate) struct FrameState {
    overlay_slots: [OverlaySlot; FRAMES_IN_FLIGHT as usize],
    /// P5 §3.3 (A18/R2): the per-slot dirty-generation stamps — the
    /// write half of the dirty-generation protocol. Each stamp
    /// records the population generation whose bytes that slot's
    /// mapped region last consumed, written ONLY together with those
    /// bytes (the upload site), so a matching nonzero generation
    /// PROVES the region already holds byte-identical bytes — the
    /// ping-pong correctness by construction (with
    /// FRAMES_IN_FLIGHT = 2 a stable population pays one write per
    /// slot per generation and then zero). 0 = unknown (the initial
    /// state; what every always-dirty generation-0 write resets to;
    /// and what every resource replacement clears — swapchain
    /// recreation and arena growth both replace the mapped buffers
    /// with no content copy).
    pub population_stamps: PopulationStamps,
    /// R7 — the sparse path's per-slot population records (the
    /// snapshot-sourced uploads' revision tracking; the
    /// compatibility stamps' mirror — see
    /// [`crate::population_snapshot::SparseSlotRecords`]).
    pub(crate) sparse_records: crate::population_snapshot::SparseSlotRecords,
    /// R10 (the F-3 retirement's proof): per frame slot, WHICH scene
    /// generation that slot's last SUBMITTED frame drew (`None` on a
    /// scene-less frame, or before any scene attached). A scene
    /// replacement waits exactly the stamped slots' fences before
    /// releasing the retiring generation — "retire the old backing
    /// after its last referencing fence", per slot, no device-wide
    /// idle. Cleared when a new generation publishes (the stamps are
    /// the OLD generation's references, consumed at its retirement).
    pub(crate) scene_stamps: [Option<crate::SceneGeneration>; FRAMES_IN_FLIGHT as usize],
    /// Created with `RESET_COMMAND_BUFFER` (corrective finding D): the
    /// per-slot command buffers are re-recorded every frame, and the
    /// per-slot fence proves a buffer is no longer pending when its
    /// re-record begins.
    pub command_pool: ftypes::CommandPool,
    pub command_buffers: Vec<ftypes::CommandBuffer>,
    pub image_available: Vec<ftypes::Semaphore>,
    /// Presentation-wait semaphores indexed by **swapchain image**
    /// (corrective finding C): the submit fence proves the graphics work
    /// finished, never that the presentation engine stopped waiting on
    /// the present semaphore — slot-indexed reuse could therefore signal
    /// a semaphore with an outstanding wait. Indexing by image ties reuse
    /// to re-acquisition of that image. Grown on demand; released only
    /// after `device_wait_idle`.
    pub present_semaphores: Vec<ftypes::Semaphore>,
    pub in_flight: Vec<ftypes::Fence>,
    pub images_in_flight: Vec<ftypes::Fence>,
    pub timestamp_pool: ftypes::QueryPool,
    /// False when the graphics queue family exposes no timestamp bits
    /// (corrective finding E).
    pub timestamps_supported: bool,
    /// Whether this slot's queries have resolved at least once (finding
    /// E): never block-read unwritten queries.
    pub timestamps_written: [bool; FRAMES_IN_FLIGHT as usize],
    /// A present reported suboptimal — recreate before the next frame.
    pub needs_recreate: bool,
    /// R11: the retained culling scratch — one buffer set per
    /// INDEPENDENT consumer (the camera for the lit/shadowed
    /// passes, the light for the shadow depth pass, the mirrored
    /// camera for the wet reflection), cleared and refilled by the
    /// pure planner each frame the attached scene carries spatial
    /// groups. The flat default (no groups) never touches it, and
    /// the steady state never reallocates (the scratch reuse the
    /// audit's change item names).
    pub(crate) cull: crate::scene_culling::CullScratch,
    /// T06 (strict audit IV, §4.4): the FIRST-USE tracking — per
    /// swapchain image, whether that image has EVER been presented
    /// or render-submitted (a rendered image ends the frame in
    /// `PRESENT_SRC` via the render pass's final layout). The
    /// release-present of a NEVER-presented image would present it
    /// in its initial `UNDEFINED` layout — the WSI premise the
    /// audit refuses to trust — so the acquisition disposition's
    /// first-use arm submits the minimal `UNDEFINED→PRESENT_SRC`
    /// transition first (see [`dispose_failed_acquisition`]). Reset
    /// at every swapchain recreation (the new chain's images are
    /// fresh); grown with the per-image tables.
    pub image_ever_presented: Vec<bool>,
    /// The 6-F shadow-map readback handshake (single-flight, like
    /// the color capture; survives pipeline replacements).
    pub(crate) shadow_readback: ShadowReadbackState,
    /// Hint-gated surface probing (perf batch 3): true while the
    /// surface's drawable is believed unavailable (the previous frame
    /// deferred), so minimized/transitional surfaces keep probing
    /// until valid while ordinary frames skip the per-frame driver
    /// round-trip entirely.
    pub surface_probe_pending: bool,
    pub frame_slot: usize,
    pub image_index: u32,
    /// The bounded frame-capture readback (lazily allocated on first
    /// request — the orientation corrective's evidence path).
    pub capture: CaptureState,
}

/// The per-slot population stamps (P5 §3.3, A18/R2): one generation
/// record per frame slot per population region — the instance bytes,
/// the pose blocks, and the 6-E2 indirect command block (which rides
/// the INSTANCE generation; its bytes are a pure function of the
/// per-kind counts). The gate itself is
/// [`crate::proxy_instances::generation_write_needed`] — ONE pure
/// decision function shared by this frame state, the upload site,
/// and the census's write leg; the oracle harness at this module's
/// bottom pins the whole protocol against the always-write path.
///
/// **T05 (strict audit IV):** the indirect stamp carries its own
/// per-kind count record (`indirect_counts`) — the indirect-count
/// identity is SEPARATE from the payload identity. A submission can
/// present byte-identical instance bytes under a different
/// npc/vehicle/rain partition (the byte-only oracle's blind spot);
/// the indirect gate then writes on the count change even at a
/// matching generation, because the command block's bytes — the
/// per-kind counts — moved while every byte-length stayed green.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PopulationStamps {
    pub instance: [u64; FRAMES_IN_FLIGHT as usize],
    pub pose: [u64; FRAMES_IN_FLIGHT as usize],
    pub indirect: [u64; FRAMES_IN_FLIGHT as usize],
    /// T05: the per-kind counts each slot's indirect block was last
    /// written with ([npc, vehicle, rain]) — the indirect-count
    /// identity beside the generation.
    pub indirect_counts: [[u32; 3]; FRAMES_IN_FLIGHT as usize],
    /// T02 (strict audit IV, §2.3): the per-slot EPOCH halves — the
    /// allocation epoch of the carve each stamp's bytes were written
    /// INTO, recorded together with those bytes at the upload site.
    /// 0 = unknown (never equal to a minted epoch, which start at 1):
    /// a REPLACED carve (a growth commit's or a pipeline
    /// replacement's fresh publication) can never inherit a previous
    /// identity's stamp — the resource-window half of the gate
    /// [`crate::proxy_instances::population_write_needed`], the
    /// correctness bearer the audit's delayed-invalidation finding
    /// demanded (T05's submission-time clears close the identity
    /// window; the two compose).
    pub instance_epochs: [u64; FRAMES_IN_FLIGHT as usize],
    pub pose_epochs: [u64; FRAMES_IN_FLIGHT as usize],
    pub indirect_epochs: [u64; FRAMES_IN_FLIGHT as usize],
}

impl Default for PopulationStamps {
    fn default() -> Self {
        Self {
            instance: [0; FRAMES_IN_FLIGHT as usize],
            pose: [0; FRAMES_IN_FLIGHT as usize],
            indirect: [0; FRAMES_IN_FLIGHT as usize],
            indirect_counts: [[0; 3]; FRAMES_IN_FLIGHT as usize],
            instance_epochs: [0; FRAMES_IN_FLIGHT as usize],
            pose_epochs: [0; FRAMES_IN_FLIGHT as usize],
            indirect_epochs: [0; FRAMES_IN_FLIGHT as usize],
        }
    }
}

impl PopulationStamps {
    /// RESOURCE-REPLACEMENT INVALIDATION (P5 §3.3's mandated
    /// correctness rule): clear every stamp to unknown. Called at
    /// the two replacement sites — swapchain recreation (the
    /// replacement pipeline state re-creates the instance and
    /// indirect buffers with NO content copy) and arena growth (the
    /// ensure ladder's `device_wait_idle` re-creation of a mapped
    /// carve at a larger size, again with no content copy). After a
    /// replacement, no stamp can vouch for any slot's content, so
    /// every population write re-fires for one frame — correctness
    /// first, the growth events' log-bounded frequency keeps the
    /// cost negligible.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// T05 (strict audit IV) — the INSTANCE half's REPACK
    /// invalidation: no slot's instance or indirect stamp may keep
    /// vouching after the CPU half regenerated the retained bytes.
    /// The hazard is the COLLIDING generation: a second source's own
    /// counter can present the SAME nonzero number the stamps
    /// already record, so the bare-generation gate would skip and
    /// the mapped regions would keep the FIRST source's bytes. The
    /// renderer calls this on every repacked instance half (the
    /// [`crate::submission::PopulationRepacked`] signal), at
    /// SUBMISSION time — before the frame flow, so a deferred or
    /// failed frame has already invalidated (a later frame of the
    /// new source re-admits through the CPU gate and writes both
    /// slots). Every slot is cleared: the OTHER slot's stamp is
    /// exactly the one that can equal the colliding generation. One
    /// redundant rewrite per slot per regeneration event — a bump
    /// already rewrote every slot once under the bare-generation
    /// rule, so single-source write counts do not move.
    pub(crate) fn clear_instance(&mut self) {
        self.instance = [0; FRAMES_IN_FLIGHT as usize];
        self.indirect = [0; FRAMES_IN_FLIGHT as usize];
        self.indirect_counts = [[0; 3]; FRAMES_IN_FLIGHT as usize];
        self.instance_epochs = [0; FRAMES_IN_FLIGHT as usize];
        self.indirect_epochs = [0; FRAMES_IN_FLIGHT as usize];
    }

    /// T05 — the POSE half's repack invalidation (the instance
    /// method's mirror, scoped to the pose stamps alone: the
    /// garage's split keeps the static instance half's skips while
    /// the advancing pose half rewrites).
    pub(crate) fn clear_pose(&mut self) {
        self.pose = [0; FRAMES_IN_FLIGHT as usize];
        self.pose_epochs = [0; FRAMES_IN_FLIGHT as usize];
    }

    /// R7 — the cross-path invalidation, PER SLOT: a snapshot-sourced
    /// write replaced this slot's INSTANCE and INDIRECT regions, so
    /// no compatibility stamp may keep vouching for them (the safe
    /// direction — a later borrowed-input frame at a colliding
    /// generation rewrites instead of skipping). The other slot's
    /// stamps survive (its regions were not touched).
    pub(crate) fn note_sparse_instance(&mut self, slot: usize) {
        self.instance[slot] = 0;
        self.instance_epochs[slot] = 0;
        self.indirect[slot] = 0;
        self.indirect_epochs[slot] = 0;
        self.indirect_counts[slot] = [0; 3];
    }

    /// R7 — the pose half's per-slot cross-invalidation (the sparse
    /// pose write's mirror).
    pub(crate) fn note_sparse_pose(&mut self, slot: usize) {
        self.pose[slot] = 0;
        self.pose_epochs[slot] = 0;
    }
}

impl FrameState {
    pub(crate) fn new(
        ctx: &VulkanContext,
        swapchain_image_count: u32,
    ) -> Result<FrameState, RendererError> {
        // Partial-initialization cleanup (corrective finding G).
        let mut state = FrameState {
            overlay_slots: std::array::from_fn(|_| OverlaySlot::default()),
            population_stamps: PopulationStamps::default(),
            sparse_records: crate::population_snapshot::SparseSlotRecords::new(),
            scene_stamps: std::array::from_fn(|_| None),
            command_pool: ftypes::CommandPool::null(),
            command_buffers: Vec::new(),
            image_available: Vec::new(),
            present_semaphores: Vec::new(),
            in_flight: Vec::new(),
            images_in_flight: vec![ftypes::Fence::null(); swapchain_image_count as usize],
            timestamp_pool: ftypes::QueryPool::null(),
            timestamps_supported: ctx.timestamp_valid_bits > 0,
            timestamps_written: [false; FRAMES_IN_FLIGHT as usize],
            needs_recreate: false,
            image_ever_presented: Vec::new(),
            surface_probe_pending: false,
            shadow_readback: ShadowReadbackState::default(),
            frame_slot: 0,
            image_index: 0,
            capture: CaptureState::dead(),
            // R11: the retained culling scratch (one buffer set per
            // independent consumer — camera, light, mirrored
            // camera; reused across frames, never reallocated in
            // the steady state; untouched by the flat default).
            cull: crate::scene_culling::CullScratch::default(),
        };
        if let Err(error) = state.build(ctx, swapchain_image_count) {
            state.destroy(ctx);
            return Err(error);
        }
        Ok(state)
    }

    fn build(
        &mut self,
        ctx: &VulkanContext,
        swapchain_image_count: u32,
    ) -> Result<(), RendererError> {
        // The create-info is MANUAL (the L2b standing law — the ash
        // builder sugar is gone with the module's currency; NO
        // builder-derived count exists in this construction: the pool
        // info carries no slice, the allocate info's count IS the
        // state's own slot constant, the query info's count the
        // per-slot pair — every value below the builder-era derived is
        // stated here, bit-identical).
        let pool_info = ftypes::CommandPoolCreateInfo {
            flags: ftypes::CommandPoolCreateFlags::RESET_COMMAND_BUFFER,
            queue_family_index: ctx.graphics_family,
            ..Default::default()
        };
        // A fresh device object owned by this state from creation (the
        // manifest's Ownership invariant; released in `destroy`); the
        // create-info references the local in scope, and the family is
        // the context's own graphics family. The callbacks null; the
        // result rides UNMAPPED to the `RendererError::vk` choke (the
        // device-loss typing stays — no drift).
        self.command_pool = ctx
            .ffi_device()
            .create_command_pool(&pool_info)
            .map_err(|error| RendererError::vk(error, "create_command_pool"))?;
        // Allocated from the pool just created (installed above,
        // alive); the count is FRAMES_IN_FLIGHT, so every slot's buffer
        // is a distinct fresh handle owned by this state (the pool's
        // destroy releases them with it).
        let allocate_info = ftypes::CommandBufferAllocateInfo {
            command_pool: self.command_pool,
            level: ftypes::CommandBufferLevel::PRIMARY,
            command_buffer_count: FRAMES_IN_FLIGHT,
            ..Default::default()
        };
        self.command_buffers = ctx
            .ffi_device()
            .allocate_command_buffers(&allocate_info)
            .map_err(|error| RendererError::vk(error, "allocate_command_buffers"))?;

        for _ in 0..FRAMES_IN_FLIGHT {
            // A fresh device object (this slot's acquire semaphore)
            // owned by this state; the manifest's sync contract pairs it
            // with the slot fence below.
            let semaphore = ctx
                .ffi_device()
                .create_semaphore(&ftypes::SemaphoreCreateInfo::default())
                .map_err(|error| RendererError::vk(error, "create_semaphore"))?;
            self.image_available.push(semaphore);
            // A fresh device object (this slot's submission fence)
            // created SIGNALED, so the slot's first fence wait passes
            // immediately (the manifest's frames-in-flight contract).
            // The create-info states the flag explicitly (the
            // builder-era `.flags(SIGNALED)` is the same bit).
            let fence = ctx
                .ffi_device()
                .create_fence(&ftypes::FenceCreateInfo {
                    flags: ftypes::FenceCreateFlags::SIGNALED,
                    ..Default::default()
                })
                .map_err(|error| RendererError::vk(error, "create_fence"))?;
            self.in_flight.push(fence);
        }
        self.sync_present_semaphores(ctx, swapchain_image_count)?;

        if self.timestamps_supported {
            // A fresh device object owned by this state; the query count
            // matches the per-slot pair the record path writes and the
            // read path consumes (finding E's policy — written only when
            // the family supports timestamps, read only once resolved).
            let query_info = ftypes::QueryPoolCreateInfo {
                query_type: ftypes::QueryType::TIMESTAMP,
                query_count: FRAMES_IN_FLIGHT * 2,
                ..Default::default()
            };
            self.timestamp_pool = ctx
                .ffi_device()
                .create_query_pool(&query_info)
                .map_err(|error| RendererError::vk(error, "create_query_pool"))?;
        }
        Ok(())
    }

    /// Grows the per-image presentation-wait semaphore table (corrective
    /// finding C). Entries are never removed — recreation idles the
    /// device first, so outstanding present waits have drained.
    fn sync_present_semaphores(
        &mut self,
        ctx: &VulkanContext,
        image_count: u32,
    ) -> Result<(), RendererError> {
        let needed = present_semaphore_len_for(self.present_semaphores.len(), image_count as usize);
        while self.present_semaphores.len() < needed {
            // A fresh device object entering the per-image present-wait
            // table; the manifest's finding-C rule — entries are never
            // removed and released only after `device_wait_idle` —
            // holds for every later use.
            let semaphore = ctx
                .ffi_device()
                .create_semaphore(&ftypes::SemaphoreCreateInfo::default())
                .map_err(|error| RendererError::vk(error, "create present semaphore"))?;
            self.present_semaphores.push(semaphore);
        }
        // T06 §4.4: the first-use table grows with the per-image
        // tables (the grown entries are fresh — never presented).
        while self.image_ever_presented.len() < needed {
            self.image_ever_presented.push(false);
        }
        Ok(())
    }

    /// Returns the present-wait semaphore for the acquired image
    /// (corrective finding C), growing the table if the index exceeds it.
    fn present_semaphore_for(
        &mut self,
        ctx: &VulkanContext,
        image_index: u32,
    ) -> Result<ftypes::Semaphore, RendererError> {
        // CA-10 fault knob: the PRESENT-SEMAPHORE boundary (Phase
        // 6.5, post-acquire) — a plan armed here fires before the
        // creation, with the slot fence still signaled and nothing
        // recorded (the fail-fast position this growth already
        // holds).
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::FramePresentSemaphore)?;
        self.sync_present_semaphores(ctx, image_index + 1)?;
        Ok(self.present_semaphores[image_index as usize])
    }

    /// Re-syncs the per-image tables for a new swapchain (the image count
    /// may change across recreation).
    pub(crate) fn resize_images(
        &mut self,
        ctx: &VulkanContext,
        swapchain_image_count: u32,
    ) -> Result<(), RendererError> {
        self.images_in_flight = vec![ftypes::Fence::null(); swapchain_image_count as usize];
        // T06 §4.4: the new chain's images are FRESH (initial layout
        // UNDEFINED, never presented) — the first-use table resets.
        self.image_ever_presented = vec![false; swapchain_image_count as usize];
        self.sync_present_semaphores(ctx, swapchain_image_count)
    }

    pub(crate) fn destroy(&mut self, ctx: &VulkanContext) {
        // The destruction-order manifest (vulkan.rs) — the owning
        // Renderer idled the device before this teardown (its Drop's
        // ladder), so no pending submission or outstanding present wait
        // references any handle below; every handle is this state's own
        // field or vector entry, released exactly once in manifest
        // order — the query pool, the fences, the present semaphores,
        // the acquire semaphores, the capture pair, the overlay slots'
        // mapped buffers, and the command pool last (freeing its
        // buffers). L3l: the handles are the ffi currency now — the
        // wrappers carry the unsafe inside; the ORDER and GUARDS are
        // byte-unchanged.
        ctx.ffi_device().destroy_query_pool(self.timestamp_pool);
        for fence in &self.in_flight {
            ctx.ffi_device().destroy_fence(*fence);
        }
        self.in_flight.clear();
        for semaphore in &self.present_semaphores {
            ctx.ffi_device().destroy_semaphore(*semaphore);
        }
        self.present_semaphores.clear();
        for semaphore in &self.image_available {
            ctx.ffi_device().destroy_semaphore(*semaphore);
        }
        self.image_available.clear();
        self.capture.destroy(ctx);
        for overlay in &mut self.overlay_slots {
            overlay.destroy(ctx);
        }
        ctx.ffi_device().destroy_command_pool(self.command_pool);
    }
}

/// Outcome of one `render_frame` call.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct FrameOutcome {
    pub presented: bool,
    pub recreated: bool,
    pub suboptimal: bool,
    /// The drawable was temporarily unavailable (zero-sized surface
    /// capabilities) — nothing was created, destroyed, or presented.
    pub deferred: bool,
    /// Presentation rejected the submitted frame because the swapchain is out of date.
    pub present_out_of_date: bool,
    pub gpu_render_ms: Option<f64>,
    /// F-03 Step 1: the frame's region-scene and overlay capacity
    /// decisions (supplied / per-slot capacity / drawn / omitted). Both
    /// stay default — all zero — on deferred or minimized frames, which
    /// record nothing; the overlay capacity is the current slot's
    /// allocation, while the region capacity
    /// reads 0 until the lazy region buffer allocates. Nonzero omitted
    /// counts are REPORTED upstream, never fatal here.
    pub region: DynamicClamp,
    pub foreground_drawn: u32,
    pub overlay: DynamicClamp,
    /// The proxy draw calls recorded this frame (the 6-E headline:
    /// one per populated kind instanced; one per instance in the
    /// per-object reference). Zero on unpopulated and deferred
    /// frames. The corner mesh's own material draws are NOT counted
    /// here — this counts proxy submission only.
    pub proxy_draw_calls: u32,
    /// vkCmdDrawIndirect issuances THIS frame (the 6-E2 issuance
    /// observation — the delta of the context's monotonic counter
    /// across this frame's recording). One per populated kind in
    /// the indirect mode and ZERO in every other mode; zero on a
    /// deferred frame. Distinguishes the indirect submission from
    /// the direct one, which the draw-call count deliberately
    /// cannot (the release fallback draws the identical geometry
    /// through cmd_draw — this field is what observes the
    /// difference).
    pub indirect_draws_issued: u32,
    /// Actual static camera-pass commands recorded this frame. These are
    /// per-frame deltas of the context's command-site counters, not planner
    /// totals, queue submissions, or presented work. Zero on deferred frames.
    pub recorded_camera_static_draws: u64,
    /// Actual nonempty reflected-role/merged-span commands recorded this frame.
    pub recorded_mirror_static_draws: u64,
    /// Actual attached static-mesh depth commands recorded this frame,
    /// excluding proxy casts.
    pub recorded_shadow_static_draws: u64,
    /// Actual post-fullscreen commands recorded this frame; four when the
    /// post recorder runs and zero when it does not.
    pub recorded_post_draws: u64,
    /// Actual overlay commands recorded this frame.
    pub recorded_overlay_draws: u64,
    /// P5 §1.3 (A11/R1): the frame's instance-arena facts — the
    /// population supplied (npc + vehicle + rain) and the carve's
    /// per-slot capacity AFTER this frame's ensure (0 on unpopulated
    /// and deferred frames, the region discipline). The safe layer
    /// accumulates them into `RenderStats`' capacity/peak-used
    /// fields.
    pub instance_supplied: u32,
    pub instance_capacity: u32,
    /// P5 §1.3: the frame's pose-arena facts — blocks supplied and
    /// the carve's per-slot block capacity after the ensure (0 on
    /// unpopulated and deferred frames).
    pub pose_supplied: u32,
    pub pose_capacity: u32,
    /// P5 §1.6: arena growth events THIS frame (the delta of the
    /// context's monotonic counter — the indirect-issuance
    /// observation's exact discipline). A growth event is a carve
    /// RE-CREATION at a larger size (the initial demand-sized carve
    /// is not an event: nothing existed to replace, nothing could
    /// have referenced it, no stall); each event stalls the frame
    /// once under `device_wait_idle`, bounded by the power-of-two
    /// quantum to at most `log2(cap / 64)` per session. Deferred
    /// frames record nothing at their own return; the counter is
    /// monotonic, so a growth that preceded an acquire-time
    /// deferral (the one deferral arm after the ensure ladder)
    /// lands on the NEXT frame's delta — no event is ever lost,
    /// at most attributed to the following frame.
    pub arena_growth_events: u32,
    /// P5 §3.3 (A18/R2): population mapped-region writes the
    /// dirty-generation protocol SKIPPED this frame (instance, pose,
    /// and indirect blocks whose per-slot stamp already recorded the
    /// submission's generation — the between-tick and
    /// static-placement frames' whole saving). Zero on unpopulated,
    /// deferred, and every generation-0 (un-opted) frame; at most 3
    /// (one per region). The safe layer accumulates it into
    /// `RenderStats::population_writes_skipped`.
    pub population_writes_skipped: u32,
}

/// Construction-time frame policy (P4 D2 §3.4, stage A04): the
/// `RenderConfig` values the frame flow reads per call, collapsed
/// from three positional parameters into one `Copy` value — the
/// policy half of the 19 → 6 parameter collapse. The four owning
/// states stay four explicit `&mut` parameters through every
/// internal function (the design's §5.2 anti-god-object rule); this
/// struct carries ONLY configuration, never state.
///
/// **The design's `scene_attached` adaptation (documented):** §3.4
/// sketched the third field as `scene_attached: bool`, written when
/// the `Corner` construction preference was the scene-carrying arm.
/// S6 deleted that arm — authored scene content now reaches the
/// renderer only through `attach_scene`, and the attached handle's
/// state IS `ctx.corner` (read directly by the flow; §3.4's own
/// "the attached handle's state (was ctx.corner)" note). The
/// preference that remains is the static Stage-2 demonstration
/// scene's `Included` opt-in (design §3.2 keeps it), and the
/// pipeline-replacement path consumes it
/// (`recreate_swapchain` → `PipelineState::new`) — so the policy
/// carries the preference itself, verbatim, and the attached-scene
/// fact needs no boolean mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FramePolicy {
    /// The present-mode preference a recreation re-resolves against
    /// (`RenderConfig::present_mode`).
    pub present_preference: PresentModePreference,
    /// The verification seam that forces pipeline replacement on
    /// every recreation (`RenderConfig::replace_pipelines`,
    /// `--replace-pipelines`).
    pub replace_pipelines: bool,
    /// The static demonstration scene's opt-in (P3,
    /// `RenderConfig::demo_scene`) — the LIVE preference every
    /// replacement pipeline is built with.
    pub demo_scene: DemoScenePreference,
    /// P5 §1.3 (A11/R1) + CA-12 (F12): the instance arena's
    /// VALIDATED cap — the construction-time
    /// [`crate::config::ArenaBudgets`] value (`RenderConfig`'s
    /// `instance_capacity` budget after the shared representable-
    /// capacity narrowing), the lazy-ensure ladder's growth ceiling
    /// for the instance carve. `u32` — the ONE domain the carve, the
    /// growth quantum, and the CPU repack's refusal boundary share
    /// (the pre-fix `usize` here re-narrowed at the carve sites).
    pub instance_capacity: u32,
    /// P5 §1.3 + CA-12: the pose arena's VALIDATED cap (the
    /// `ArenaBudgets` value — device-checked against the binding-5
    /// storage range and offset alignment at construction) — the
    /// retained pose storage's growth ceiling, the same number the
    /// CPU pose repack refuses above.
    pub pose_capacity: u32,
    /// P5 §1.3: the region arena's configured per-slot vertex budget
    /// (`RenderConfig::region_capacity`) — the region carve's growth
    /// ceiling AND the F-03 clamp's boundary (unchanged semantics:
    /// truncation above it stays fail-visible with the counters).
    pub region_capacity: u32,
    /// R3 (review-audit): the EXPLICIT capture-surface mode — the
    /// swapchain's `clipped` flag every creation and recreation
    /// resolves through (`CaptureSurfacePreference::present_clipped`).
    /// The default `Clipped` keeps today's presentation
    /// byte-for-byte; `Renderer::set_capture_surface` is the live
    /// setter (the `RenderConfig` field was ruled out — four
    /// exhaustive engine-slice construction literals this crate does
    /// not own), so the preference rides here exactly like the
    /// present-mode preference it sits beside.
    pub capture_surface: CaptureSurfacePreference,
}

/// One validated frame, one level down (P4 D2 §3.4, stage A04): the
/// input half of a `render_frame` call as ONE value — the
/// [`FrameInputs`] the safe layer's adapter built from a validated
/// `FrameSubmission` (S1's equivalence target), plus the
/// [`FramePlan`] derived from it ONCE (S3's single derivation, now
/// at this bundle's construction). This is the frame half of the
/// 19 → 6 collapse: the same Options and slices that flowed through
/// fifteen positional parameters, named by one struct.
///
/// **Zero-cost statement (§3.4):** a borrow bundle — `Copy`, no
/// `Vec`, no `Box`, no trait objects; construction is stack assembly
/// the compiler elides. The batteries' identical `FrameOutcome`s and
/// allocation counters are the behavioral half of the proof.
///
/// **The design's field-list adaptation (documented):** §3.4 sketched
/// `{ submission, scene, ripple_debug }` — pre-S1 text, written
/// before the submission contract landed. The landed shape: the
/// SUBMISSION arrives already validated and repacked (the adapter
/// runs in the safe layer, device-free, per the §3.3
/// validate-whole-before-any-frame-state invariant — `FrameInputs`
/// is "the validated submission, one level down"); the SCENE stays
/// `ctx.corner` — a reference carved out of the context cannot
/// coexist with the `&mut ctx` the four-state ownership rule
/// requires, and post-S6 `ctx.corner` IS the attached handle's
/// state; and `ripple_debug` is folded at adaptation time into the
/// wet camera's packed ripple uniform (the retained test-only
/// sticky's only consumer, through `adapt_frame`'s policy
/// parameter).
#[derive(Debug, Clone, Copy)]
pub(crate) struct InternalFrame<'a> {
    /// The validated, repacked input set (the safe layer adapter's
    /// output — `adapt_frame`, or the layers-only literal).
    pub inputs: FrameInputs<'a>,
    /// The frame's explicit pass-uses declaration, derived once at
    /// construction (S3's `FramePlan`, consumed by the preparation
    /// pair and the record cascade).
    pub plan: FramePlan,
}

impl<'a> InternalFrame<'a> {
    /// Builds the flow's frame bundle from the adapter's output,
    /// deriving the [`FramePlan`] ONCE — the S3 single derivation,
    /// performed at exactly the same point relative to the flow as
    /// when it sat inline at the top of `render_frame`'s body
    /// (before any synchronization state is touched, on the same
    /// flat facts every route hands the frame flow).
    pub(crate) fn new(inputs: FrameInputs<'a>) -> Self {
        // THE FRAME PLAN (P4 D2 §4.2, stage S3): the explicit pass-uses
        // declaration, derived ONCE here from the input set — the same
        // flat facts every route hands the frame flow. The THREE
        // preparation sites below (the pre-recreation ensure, the
        // Recreated arm's re-run, and the out-of-date path's
        // re-preparation) and the record cascade's pass-variant decisions
        // (the post/main branch, the wet ground's placement, the overlay
        // upload gate) consume it instead of re-deriving the uses from
        // the positional Options — the preparation triplication the
        // design's §1.4 finding named. The equivalence to the implicit
        // derivation this flow previously performed at each site is
        // pinned by `frame_plan`'s unit test (the S1/S2 pattern).
        let foreground_vertices = inputs.foreground.map_or(&[][..], |layer| layer.vertices);
        let plan = FramePlan::derive(
            inputs.region_vertices,
            foreground_vertices,
            inputs.hud,
            inputs.debug_overlay,
            inputs.proxy.as_ref(),
            inputs.shadowed.as_ref(),
            inputs.sky.as_ref(),
            inputs.post,
            inputs.wet.as_ref(),
        );
        Self { inputs, plan }
    }
}

/// The acquire phase's result (§5.4): an acquired image, or the
/// deferral signal (every deferred arm inside `acquire_with_retry`
/// already latched what it owes — the recreation intent in
/// `frames.needs_recreate` — exactly as the inline arms did).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Acquisition {
    Acquired {
        image_index: u32,
        suboptimal: bool,
        /// The out-of-date arm performed the inline recreation (the
        /// public `recreated` contract: callers learn the generation
        /// changed).
        recreated: bool,
    },
    Deferred,
}

/// The full frame flow: wait → acquire → (recreate if needed) → record →
/// submit → present. Called by the safe [`crate::Renderer`] wrapper.
// Private frame orchestration (P4 D2 §3.4, stage A04): the four owning
// states stay four explicit `&mut` parameters — the ownership argument
// this list always defended — and the fifteen input/policy parameters
// collapsed into the `Copy` policy and the borrow-only frame bundle
// (see [`FramePolicy`] and [`InternalFrame`]). The body below is the
// §5.4 phase ladder in call order; each phase function carries its own
// verbatim-moved comments and safety arguments.
pub(crate) fn render_frame(
    ctx: &mut VulkanContext,
    swapchain: &mut SwapchainState,
    pipes: &mut PipelineState,
    frames: &mut FrameState,
    policy: FramePolicy,
    frame: &InternalFrame<'_>,
) -> Result<FrameOutcome, RendererError> {
    let mut outcome = FrameOutcome::default();
    let slot = frames.frame_slot;
    // The 6-E2 issuance observation's frame baseline: the recording
    // below (this frame's command buffer) increments the context's
    // monotonic vkCmdDrawIndirect counter at each call site; the
    // delta lands on the outcome after the submission. Deferred and
    // refused frames record nothing, so their delta is zero.
    let indirect_issued_before = ctx.indirect_draws_issued.get();
    // Command-site draw counters use the same fresh-baseline discipline.
    // Every error return abandons this outcome; the next call takes a new
    // baseline, so partial recording cannot leak into a later frame's delta.
    let recorded_draws_before = ctx.recorded_draw_counts();
    // P5 §1.6's arena-growth baseline, the same discipline: the
    // lazy-ensure ladder (prepare, below) may re-create a carve at a
    // larger size under `device_wait_idle`; the monotonic counter's
    // delta is this frame's growth events. Deferred frames record
    // nothing at their own return; a growth that preceded an
    // acquire-time deferral lands on the next frame's delta (the
    // counter is monotonic — no event is lost).
    let arena_growth_before = ctx.arena_growth_events.get();

    // Phase 1 — validate_inputs: the proxy material validation,
    // before ANY synchronization state is touched.
    let proxy_sets = validate_proxy_materials(ctx, frame.inputs.proxy.as_ref())?;

    // Phase 2 — prepare: swapchain checks, lazy state, and target
    // creation before acquire (finding 20, Phase A; findings 3-8).
    // The coordinator owns the outcome flags: the preparation pair
    // reports Deferred/Recreated/Proceeded and this match sets
    // FrameOutcome::{deferred, recreated} from those arms.
    match prepare_frame(ctx, swapchain, pipes, frames, policy, frame)? {
        FramePreparationResult::Deferred => {
            outcome.deferred = true;
            return Ok(outcome);
        }
        FramePreparationResult::Recreated => {
            outcome.recreated = true;
            // Re-run preparation against the new generation.
            match prepare_frame(ctx, swapchain, pipes, frames, policy, frame)? {
                FramePreparationResult::Deferred => {
                    outcome.deferred = true;
                    return Ok(outcome);
                }
                FramePreparationResult::Recreated => {
                    // This should never happen - recreate once per frame.
                    // If it does, we'll retry in the acquire loop.
                    frames.needs_recreate = true;
                    outcome.deferred = true;
                    return Ok(outcome);
                }
                FramePreparationResult::Proceeded => {}
            }
        }
        FramePreparationResult::Proceeded => {}
    }

    // Phase 3 — wait_slot_fence (plus this slot's overlay growth,
    // which the design's §1.2 inventory grouped with the wait).
    wait_slot_fence(ctx, frames, frame, slot)?;
    // R10: the Phase-3 ADOPTION — this slot's fence wait proved its
    // prior submission complete, so the slot adopts every retiring
    // arena carve (the versioned growth's per-slot retirement gate;
    // the ready retirements release here, after their LAST
    // referencing fence). The adoption's refusal is structurally
    // unreachable behind that wait; RENDER-15 propagates it typed
    // anyway — no unreachable expect on the frame path.
    pipes.note_slot_fence_waited(ctx, slot)?;

    // Phase 4 — acquire_with_retry: the out-of-date inline recreation
    // and the retry acquire live inside.
    let acquisition = acquire_with_retry(ctx, swapchain, pipes, frames, policy, frame, slot)?;
    let (image_index, suboptimal) = match acquisition {
        Acquisition::Acquired {
            image_index,
            suboptimal,
            recreated,
        } => {
            outcome.recreated |= recreated;
            (image_index, suboptimal)
        }
        Acquisition::Deferred => {
            outcome.deferred = true;
            return Ok(outcome);
        }
    };
    outcome.suboptimal = suboptimal;
    frames.image_index = image_index;

    // P5 §3.3 (A18/R2) — RESOURCE-REPLACEMENT INVALIDATION, the
    // growth arm — DEMOTED TO A BELT by T02 (strict audit IV, §2.3):
    // the epoch gate at the upload site
    // ([`crate::proxy_instances::population_write_needed`], the
    // carve's minted allocation epoch beside the generation) is the
    // CORRECTNESS BEARER — a replaced carve's fresh epoch can never
    // equal a surviving stamp's, so the delayed-invariant hazard the
    // audit sketched (a growth event swallowed by a later error
    // before this clear runs, the next frame's baseline absorbing
    // the counter) is closed at the RESOURCE side, not by the call
    // sequence. The clear is KEPT as defense-in-depth (one redundant
    // rewrite per growth event — the growth events are log-bounded,
    // and the belt also covers the conservative region-growth arm
    // below); the recreation arm of the invalidation lives in
    // `recreate_swapchain` (the pipeline replacement re-publishes
    // the instance and indirect carves with FRESH EPOCHS there —
    // the same rule at the replacement site).
    if ctx.arena_growth_events.get() != arena_growth_before {
        frames.population_stamps.clear();
        // R7: the sparse records ride the same replacement rule — no
        // record may keep vouching after the carves were replaced.
        frames.sparse_records.clear();
    }

    // Phases 5-8 — `acquire_to_submit`: everything between the
    // acquisition and the submission. CA-10 (the stranded slot): the
    // slot fence's RESET and the per-image ownership PUBLISH are
    // DEFERRED to the commit step between record and submit (see
    // [`commit_slot_fence`]), so every fallible step below runs with
    // the fence still carrying its previous signal — a failure at
    // ANY of them cannot strand the slot. Any error inside gets the
    // acquisition's disposition (the release in
    // [`dispose_failed_acquisition`]) instead of propagating raw.
    let submitted = acquire_to_submit(
        ctx,
        swapchain,
        pipes,
        frames,
        frame,
        proxy_sets,
        &mut outcome,
        slot,
        image_index,
    );
    let (gpu_render_ms, _world_drawn, present_semaphore) = match submitted {
        Ok(triple) => {
            // R10 (the F-3 retirement's proof): this slot's submission
            // is committed — stamp WHICH scene generation it drew (the
            // frame's scene half referencing the attached corner's
            // mesh/material sets; a scene-less frame stamps None). A
            // later replacement waits exactly the stamped slots'
            // fences before releasing the retiring scene — the
            // last-referencing-fence proof, per slot.
            // The scene half's flow-level fact: `corner_params` is
            // `Some` on every scene-backed frame (the submission
            // adapter's mapping — the conservative over-stamp is
            // safe: a stamped slot's fence is waited at the
            // retirement, never skipped).
            frames.scene_stamps[slot] = if frame.inputs.corner_params.is_some() {
                ctx.live_scene_generation
            } else {
                None
            };
            triple
        }
        Err(error) => {
            return Err(dispose_failed_acquisition(
                ctx,
                swapchain,
                frames,
                slot,
                image_index,
                error,
            ));
        }
    };

    // Phase 9 — present.
    present_image(
        ctx,
        swapchain,
        frames,
        image_index,
        present_semaphore,
        &mut outcome,
    )?;

    outcome.gpu_render_ms = gpu_render_ms;
    outcome.indirect_draws_issued =
        (ctx.indirect_draws_issued.get() - indirect_issued_before) as u32;
    let recorded_draws_after = ctx.recorded_draw_counts();
    assign_recorded_draw_deltas(&mut outcome, recorded_draws_before, recorded_draws_after);
    outcome.arena_growth_events = (ctx.arena_growth_events.get() - arena_growth_before) as u32;
    frames.frame_slot = (slot + 1) % FRAMES_IN_FLIGHT as usize;
    Ok(outcome)
}

fn assign_recorded_draw_deltas(
    outcome: &mut FrameOutcome,
    before: RecordedDrawCounts,
    after: RecordedDrawCounts,
) {
    outcome.recorded_camera_static_draws = after.camera_static - before.camera_static;
    outcome.recorded_mirror_static_draws = after.mirror_static - before.mirror_static;
    outcome.recorded_shadow_static_draws = after.shadow_static - before.shadow_static;
    outcome.recorded_post_draws = after.post_fullscreen - before.post_fullscreen;
    outcome.recorded_overlay_draws = after.overlay - before.overlay;
}

/// Phases 5-8 (§5.4, CA-10's restructure): the per-image guard wait
/// and timestamp read, the frame's uploads, the present-wait
/// semaphore, the command-buffer recording, the slot-fence COMMIT
/// (the deferred reset + per-image ownership publish), and the
/// submission. The slot fence stays SIGNALLED through everything
/// before the commit — the property that makes every error below
/// strand-free — and the commit is the last fallible step before
/// the submit (the reset itself is the one CA-10 boundary whose
/// failure leaves the fence state indeterminate; its disposition is
/// the fence-state discriminator in [`dispose_failed_acquisition`]).
#[allow(clippy::too_many_arguments)]
fn acquire_to_submit(
    ctx: &VulkanContext,
    swapchain: &SwapchainState,
    pipes: &PipelineState,
    frames: &mut FrameState,
    frame: &InternalFrame<'_>,
    proxy_sets: Option<[ftypes::DescriptorSet; 3]>,
    outcome: &mut FrameOutcome,
    slot: usize,
    image_index: u32,
) -> Result<(Option<f64>, u32, ftypes::Semaphore), RendererError> {
    // Phase 5 — guard_and_timestamps: the per-image guard wait (the
    // LAST wait that can reference this slot's previous signal —
    // the reset is still deferred) and the previous use's timestamp
    // read (Phase 3's slot-fence wait proved them resolved).
    let gpu_render_ms = guard_image_and_read_timestamps(ctx, frames, slot, image_index)?;

    // Phase 6 — upload_frame_data: the mapped-slot writes this
    // slot's fence wait now owns (infallible today — the Result is
    // the boundary contract; the CA-10 fault knob sits at its top).
    let world_drawn = upload_frame_data(ctx, pipes, frames, frame, outcome, slot)?;

    // The present-wait semaphore is owned by the acquired image
    // (corrective finding C). Grown BEFORE recording begins (the
    // fail-fast discipline: a creation failure must not leave a
    // recorded-but-unsubmitted command buffer against a reset fence
    // and an acquired image) — and since CA-10, BEFORE the fence
    // commit as well, so the failure stays strand-free by
    // construction.
    let present_semaphore = frames.present_semaphore_for(ctx, image_index)?;

    // Phase 7 — record: the pass cascade into this slot's command
    // buffer. R1: the cascade RETURNS its copy intents — the
    // publication is deferred past the submission (below).
    let recorded = record_command_buffer(
        ctx,
        swapchain,
        pipes,
        frames,
        frame,
        proxy_sets,
        slot,
        image_index,
        world_drawn,
        outcome,
    )?;

    // Phase 7.5 — the slot-fence COMMIT (CA-10): the reset and the
    // per-image ownership publish, deferred until every fallible
    // step before the submission has succeeded.
    commit_slot_fence(ctx, frames, slot)?;

    // Phase 8 — submit.
    submit_command_buffer(ctx, frames, present_semaphore, slot)?;

    // R1 (review-audit) — the publication boundary: the queue
    // ACCEPTED the command buffer, so the recorded capture copies
    // are real GPU work this slot's fence will prove — publish the
    // pending-to-ready transition, buffer identity and slot NOW,
    // before presenting. Every failure above (the uploads, the
    // semaphore, the recording, the fence commit, the submission
    // itself) returned through dispose_failed_acquisition WITHOUT
    // publishing: the request stays pending for retry, never a
    // fence-vouched copy that never executed.
    publish_recorded_captures(frames, recorded, slot);

    Ok((gpu_render_ms, world_drawn, present_semaphore))
}

/// Phase 1 — `validate_inputs` (§5.4): the proxy materials are
/// validated before ANY synchronization state is touched (the
/// capture-refusal discipline: a refusal here can never leave a fence
/// reset-but-unsignaled or an acquired image's semaphore unconsumed).
/// A populated kind whose material index falls outside the attached
/// scene's table is a typed error; an EMPTY kind may carry any index
/// (it draws nothing). The Era-2 package C rain kind joins the
/// validation exactly like the other kinds. Extracted verbatim from
/// `render_frame`'s body at A04; `ctx` is an immutable reborrow — the
/// validation only reads the attached scene's material table.
fn validate_proxy_materials(
    ctx: &VulkanContext,
    proxy: Option<&proxy_draw::ProxyFrameUpload<'_>>,
) -> Result<Option<[ftypes::DescriptorSet; 3]>, RendererError> {
    let proxy_sets = match (ctx.corner.as_ref(), proxy) {
        (Some(corner), Some(upload)) => {
            // L3l (the L3c-2/L3d-4 rows' designated collapse — frame.rs's
            // own migration): corner.rs is migrated and THIS array is
            // this file's plumbing currency — the material sets are the
            // ffi transcription's now, the array is ffi-typed, and the
            // L3d-era `ftypes::DescriptorSet::from_raw` round-trips are
            // DELETED, not accumulated (the L3b truth-up law). The
            // array feeds the scene recorder's ffi call edge and the
            // post chain's recorder through post_draw.rs's
            // `PostFrameInputs` field as same-typed handoffs (both
            // faces are the ffi transcription now).
            let npc_set = corner.material_set(upload.npc_material);
            let vehicle_set = corner.material_set(upload.vehicle_material);
            let rain_set = corner.material_set(upload.rain_material);
            if (upload.npc_count > 0 && npc_set.is_none())
                || (upload.vehicle_count > 0 && vehicle_set.is_none())
                || (upload.rain_count > 0 && rain_set.is_none())
            {
                return Err(RendererError::Vulkan(format!(
                    "proxy material index outside the scene material table \
                     (npc {}, vehicle {}, rain {})",
                    upload.npc_material, upload.vehicle_material, upload.rain_material
                )));
            }
            Some([
                npc_set.unwrap_or(ftypes::DescriptorSet::null()),
                vehicle_set.unwrap_or(ftypes::DescriptorSet::null()),
                rain_set.unwrap_or(ftypes::DescriptorSet::null()),
            ])
        }
        // A proxy upload without scene resources is structurally
        // unreachable (the safe layer requires an attached scene —
        // attach_scene is the only path, and it sets the context's
        // scene resources) — treated as the
        // unpopulated frame rather than an error.
        (None, Some(_)) | (None, None) | (Some(_), None) => None,
    };
    Ok(proxy_sets)
}

/// Phase 3 — `wait_slot_fence` (§5.4, the slot-fence wait plus the
/// overlay slot growth the design's §1.2 inventory grouped with it
/// at the wait's line range): waits for this slot's previous
/// submission, then grows only the fenced slot's overlay buffer —
/// before acquire, so a failure leaves the image-available semaphore
/// and fence reusable.
fn wait_slot_fence(
    ctx: &VulkanContext,
    frames: &mut FrameState,
    frame: &InternalFrame<'_>,
    slot: usize,
) -> Result<(), RendererError> {
    // Wait for this slot's previous submission. The fence is reset only
    // AFTER the per-image guard below: under present backpressure the
    // driver can hand a slot the image that slot last rendered, and
    // resetting first would leave that guard waiting on a fence only
    // THIS frame's submission will signal — the 240-pacing-against-FIFO
    // wedge (rig finding, 2026-10-20: "wait image fence timed out").
    //
    // T06 §4.3: a TIMEOUT is classified through ONE `get_fence_status`
    // before the fence is called stuck — the wait's bounded timeout
    // surfaces as the TYPED stuck-fence refusal only when the device
    // itself reports the fence unsignaled (a loss at the poll surfaces
    // as the typed loss instead; a fence that signaled between the
    // wait and the poll proceeds — never a false stuck report).
    // L3l: the wait/poll ride our chain (the wrappers carry the unsafe
    // inside); the fence is this slot's own (created SIGNALED at build);
    // the wait is bounded by WAIT_TIMEOUT_NS (the manifest's
    // fence-wait bound) and vkWaitForFences never resets (a later wait
    // on the same signal passes immediately).
    let waited = ctx
        .ffi_device()
        .wait_for_fences(&[frames.in_flight[slot]], true, WAIT_TIMEOUT_NS);
    match waited {
        Ok(()) => {}
        // L3l: the timeout classification's exact shape (the L3i
        // staging migration's — the poll is the classification's one
        // read; the ffi result rides the types::Result choke at the
        // classifier's edge).
        Err(ftypes::Result::TIMEOUT) => {
            match classify_fence_timeout(ctx.ffi_device().get_fence_status(frames.in_flight[slot]))
            {
                FenceTimeoutClass::Signaled => {}
                FenceTimeoutClass::Stuck => {
                    return Err(RendererError::StuckFence {
                        site: "wait_slot_fence (the slot's previous submission)",
                    });
                }
                FenceTimeoutClass::DeviceLost => {
                    return Err(RendererError::DeviceLost {
                        operation: "get_fence_status (slot fence, after wait timeout)".into(),
                    });
                }
                FenceTimeoutClass::PollError(error) => {
                    return Err(RendererError::vk(error, "get_fence_status (slot fence)"));
                }
            }
        }
        Err(error) => {
            return Err(RendererError::vk(
                error,
                "wait_for_fences (slot fence timed out — a submission never completed; \
                 presenting faster than the present mode drains?)",
            ));
        }
    }

    // Allocation can fail. Grow only the fenced slot, before acquire, so
    // a failure leaves the image-available semaphore and fence reusable.
    frames.overlay_slots[slot].reserve(
        ctx,
        frame
            .inputs
            .hud
            .len()
            .saturating_add(frame.inputs.debug_overlay.len()),
    )?;
    Ok(())
}

/// Phase 4 — `acquire_with_retry` (§5.4): the first acquire, the
/// injected-out-of-date simulation, the out-of-date inline recreation
/// (through `prepare_after_recreation`), and the retry acquire.
/// OUT_OF_DATE retries once. The fence stays signaled until an image
/// has actually been acquired, including when both attempts defer.
fn acquire_with_retry(
    ctx: &mut VulkanContext,
    swapchain: &mut SwapchainState,
    pipes: &mut PipelineState,
    frames: &mut FrameState,
    policy: FramePolicy,
    frame: &InternalFrame<'_>,
    slot: usize,
) -> Result<Acquisition, RendererError> {
    // The one-shot fault knobs, checked in arm order (device loss
    // first — CA-13's knob models the terminal outcome, so it wins
    // over the recoverable out-of-date when both are armed; only
    // the TAKEN plan is consumed, the other stays armed for the
    // next frame — the one-shot discipline holds for both):
    //
    // - CA-13's device-loss plan (F13/A14): the FIRST acquire site
    //   returns VK_ERROR_DEVICE_LOST instead of the real call — the
    //   faithful driver contract (DEVICE_LOST means no image was
    //   acquired), the same argument as the out-of-date knob below.
    //   The final match's generic arm converts it through
    //   RendererError::vk into the TYPED DeviceLost classification
    //   whose operation context ("acquire_next_image") rides the
    //   variant; the renderer's entry gates latch it.
    // - Finding 6's out-of-date plan: the injected result models the
    //   driver contract exactly (ERROR_OUT_OF_DATE_KHR means no
    //   image was acquired and the semaphore is untouched —
    //   precisely the state the out-of-date arm below already
    //   handles; skipping the real call is therefore the faithful
    //   simulation, not an approximation). The plan is consumed at
    //   the first site only, so the retry acquire inside the
    //   out-of-date arm remains structurally real.
    let mut acquire_result = if ctx.take_acquire_device_lost() {
        Err(ftypes::Result::ERROR_DEVICE_LOST)
    } else if ctx.take_acquire_out_of_date() {
        Err(ftypes::Result::ERROR_OUT_OF_DATE_KHR)
    } else {
        // L3l (the L3f-3 quintet's COLLAPSE — frame.rs's own migration):
        // the acquire command rides OUR SwapchainLoader (the ash
        // `swapchain_ext` seam field DIED — this is one of its five
        // collapsed consumers) and BOTH state handles are the ffi
        // transcription's currency now — the former vk→ffi round-trips
        // are same-typed handoffs, DELETED not accumulated (the L3b
        // truth-up law); the result rides the types::Result choke (the
        // error surface's residue-sweep flip). Vulkan contract (the
        // replaced call's safety,
        // unchanged): the swapchain and acquire-semaphore handles are
        // the live states' own; the semaphore is unsignaled at this call
        // (the slot's previous acquire's signal was consumed by that
        // frame's submit-wait or its release disposition — the CA-10
        // drain/replacement proof; a fresh slot's semaphore starts
        // unsignaled), and the null fence means no fence signal to
        // reconcile on error.
        ctx.swapchain_loader.acquire_next_image(
            swapchain.swapchain,
            100_000_000,
            frames.image_available[slot],
            ftypes::Fence::null(),
        )
    };
    let mut recreated = false;
    if let Err(ftypes::Result::ERROR_OUT_OF_DATE_KHR) = acquire_result {
        // The out-of-date inline recreation uses prepare_after_recreation
        // to handle probe, recreate, state-ensure, target-ensure, capture-ensure,
        // and retry acquire (finding 20, Phase A; findings 3-8).
        match prepare_after_recreation(ctx, swapchain, pipes, frames, policy, frame)? {
            FramePreparationResult::Deferred => {
                return Ok(Acquisition::Deferred);
            }
            FramePreparationResult::Recreated => {
                // This should never happen - prepare_after_recreation already
                // retried acquire. If it returns Recreated, something went wrong.
                frames.needs_recreate = true;
                return Ok(Acquisition::Deferred);
            }
            FramePreparationResult::Proceeded => {
                // The inline recreation happened inside the helper — the
                // original arm reported it on the outcome (the public
                // recreated contract: callers learn the generation changed).
                recreated = true;
                // Retry acquire after preparation — L3l (the L3f-3
                // quintet's COLLAPSE, as the first site above): the
                // same same-typed handle discipline on the recreated
                // chain (the prepare helper installed it and its
                // images); the semaphore is still unsignaled — the
                // out-of-date acquire signaled nothing (the driver
                // contract the injected knob models verbatim).
                acquire_result = ctx.swapchain_loader.acquire_next_image(
                    swapchain.swapchain,
                    100_000_000,
                    frames.image_available[slot],
                    ftypes::Fence::null(),
                );
            }
        }
    }
    match acquire_result {
        Ok((image_index, suboptimal)) => Ok(Acquisition::Acquired {
            image_index,
            suboptimal,
            recreated,
        }),
        Err(ftypes::Result::ERROR_OUT_OF_DATE_KHR) => {
            frames.needs_recreate = true;
            Ok(Acquisition::Deferred)
        }
        Err(ftypes::Result::TIMEOUT) => Err(RendererError::Vulkan(
            "acquire_next_image timed out: no swapchain image became available in 100 ms \
             (present mode not draining — vsync-locked FIFO paced beyond the display rate?)"
                .into(),
        )),
        Err(error) => Err(RendererError::vk(error, "acquire_next_image")),
    }
}

/// Phase 5 — `guard_image_and_read_timestamps` (§5.4; the per-image
/// guard wait, CA-10's restructure of the old
/// `reset_and_timestamps`): guards against acquiring an image
/// another in-flight submission still reads, then reads the previous
/// use's timestamps. THE WAIT DISCIPLINE IS UNCHANGED from the
/// pre-CA-10 code — this is still "the last wait that can reference
/// this slot's previous signal" — but the RESET that used to follow
/// it here is DEFERRED to [`commit_slot_fence`] between record and
/// submit: every fallible step between this guard and the commit
/// (the uploads, the present semaphore, the recording) now runs with
/// the slot fence still carrying its previous signal, so a failure
/// at any of them leaves the fence waitable and the slot reusable
/// (the stranded-slot fix — see [`dispose_failed_acquisition`]).
fn guard_image_and_read_timestamps(
    ctx: &VulkanContext,
    frames: &mut FrameState,
    slot: usize,
    image_index: u32,
) -> Result<Option<f64>, RendererError> {
    if let Some(image_fence) = mut_at(&mut frames.images_in_flight, image_index as usize) {
        if *image_fence != ftypes::Fence::null() {
            // The per-image fence is the frame state's own table entry
            // (a slot fence a previous guard published; null entries
            // skip above); the wait is the manifest's per-image guard —
            // acquiring an image another in-flight submission still
            // reads — bounded by WAIT_TIMEOUT_NS. L3l: the wait/poll
            // ride our chain (the wrappers carry the unsafe inside); the
            // classification's exact shape as the slot wait (the L3i
            // migration's — the types::Result choke).
            let waited = ctx
                .ffi_device()
                .wait_for_fences(&[*image_fence], true, WAIT_TIMEOUT_NS);
            match waited {
                Ok(()) => {}
                // T06 §4.3: the same one-poll classification as the
                // slot wait — a timeout is stuck only when the device
                // says so, and a loss at the poll surfaces typed.
                Err(ftypes::Result::TIMEOUT) => {
                    // The guarded image's own fence; the poll is the
                    // classification's one read (the pure classifier).
                    let polled = ctx.ffi_device().get_fence_status(*image_fence);
                    match classify_fence_timeout(polled) {
                        FenceTimeoutClass::Signaled => {}
                        FenceTimeoutClass::Stuck => {
                            return Err(RendererError::StuckFence {
                                site: "guard_image (the image's previous submission)",
                            });
                        }
                        FenceTimeoutClass::DeviceLost => {
                            return Err(RendererError::DeviceLost {
                                operation: "get_fence_status (image fence, after wait timeout)"
                                    .into(),
                            });
                        }
                        FenceTimeoutClass::PollError(error) => {
                            return Err(RendererError::vk(error, "get_fence_status (image fence)"));
                        }
                    }
                }
                Err(error) => {
                    return Err(RendererError::vk(
                        error,
                        "wait image fence (timed out — a submission never completed)",
                    ));
                }
            }
        }
        // The per-image ownership STAGING (CA-10): the slot fence is
        // recorded as the image's owner BEFORE the fence is reset —
        // publishing here is safe because the slot fence is still
        // SIGNALED (a future guard waiting on it passes immediately)
        // and the PUBLISHING slot is the one this frame is about to
        // reset-and-submit; if anything below fails before the
        // commit, `dispose_failed_acquisition` restores the previous
        // owner or nulls the entry (the frame that would have
        // signaled it never ran).
        *image_fence = frames.in_flight[slot];
    }

    // Timestamps from this slot's previous use are resolved now —
    // Phase 3's slot-fence wait proved the submission complete (the
    // fence is still signaled; the read does not consume it). The
    // first use of a slot has no samples yet, and unsupported
    // timestamps are never queried (corrective finding E).
    let gpu_render_ms =
        if timestamp_sample_ready(frames.timestamps_supported, frames.timestamps_written[slot]) {
            read_timestamps(ctx, frames, slot)
        } else {
            None
        };
    Ok(gpu_render_ms)
}

/// Phase 7.5 — `commit_slot_fence` (CA-10's deferred reset): resets
/// this slot's fence at the LAST fallible boundary before the
/// submit, completing the per-image ownership publication the guard
/// phase staged (the slot fence it recorded there becomes the image's
/// real owner the moment this frame's submission signals it). The
/// reset must precede the submission (a submit signals the fence; it
/// must be unsignaled), and every wait that can reference the slot's
/// PREVIOUS signal (Phase 3's slot wait, the per-image guard) has
/// completed by construction — the pre-CA-10 proof, preserved with
/// the reset simply moved later in the same frame.
fn commit_slot_fence(
    ctx: &VulkanContext,
    frames: &mut FrameState,
    slot: usize,
) -> Result<(), RendererError> {
    // Safe to reset only now: every wait that can reference this
    // slot's previous signal has run (Phase 3's wait; the image
    // guard in Phase 5 — the last one). L3l: the reset rides our chain
    // (the wrapper carries the unsafe inside); the fence is this slot's
    // own; the reset is legal at exactly this point because the commit
    // is the last fallible boundary before the submit (the CA-10
    // deferred-reset contract this fn's doc carries).
    ctx.ffi_device()
        .reset_fences(&[frames.in_flight[slot]])
        .map_err(|error| RendererError::vk(error, "reset_fences"))?;
    Ok(())
}

/// The acquisition's disposition (CA-10): EVERY error after a
/// successful acquire gets an explicit release instead of
/// propagating raw. The pre-CA-10 code reset the slot fence before
/// the fallible upload/semaphore/record/submit chain, so any error
/// in that chain left the fence reset-but-never-signaled — the next
/// frame on the slot blocked the full 2 s
/// [`WAIT_TIMEOUT_NS`][super::WAIT_TIMEOUT_NS] and failed with the
/// slot-fence timeout, and the acquired image's
/// `image_available` signal stayed pending for the slot's next
/// acquire (signaling an already-signaled binary semaphore). This
/// release defines the disposition for each piece:
///
/// **The acquired image + the acquire semaphore** — RETURNED
/// together through the T06 §4.4 first-use disposition: a
/// PREVIOUSLY-PRESENTED image (the presentation engine hands it
/// back effectively in `PRESENT_SRC`) takes the WSI-canonical
/// release — presenting it WAITING `image_available[slot]` (the
/// sync-validation WRITE_AFTER_READ the rig caught when an earlier
/// draft presented with no waits, the wait consuming the signal at
/// the presentation — one operation returning the image to the pool
/// and retiring the semaphore's signal; the content is whatever the
/// image last held, a visible one-frame staleness on an
/// already-reported error path). A NEVER-presented image (the first
/// acquisition on a fresh swapchain, the frame failing before
/// recording) is in its initial `UNDEFINED` layout, and presenting
/// it in that state is the WSI premise the audit refuses to trust —
/// that arm submits the MINIMAL `UNDEFINED → PRESENT_SRC_KHR`
/// transition first (one barrier, no accesses, `TOP_OF_PIPE →
/// BOTTOM_OF_PIPE`), the submit waiting `image_available[slot]` at
/// the barrier's source stage and signaling the image's present
/// semaphore, then presents waiting THAT semaphore: the release is
/// layout-legal BY CONSTRUCTION, premise-independent (the rig's
/// core validation remains the arbiter of the premise itself). An
/// out-of-date refusal is the normal path's own deferred-recreation
/// arm (latch the intent, probe next frame); because a REJECTED
/// present may not have consumed its wait, the direct arm REPLACES
/// the acquire semaphore (below) and the transition arm REPLACES
/// the present semaphore (the transition submit already consumed
/// the acquire wait). A HARD present failure holds the image (the
/// pool shrinks by one, fail-visible as the typed acquire timeout
/// once failures exhaust it) and replaces the same semaphore.
///
/// **The slot fence** — healed when the fence-state discriminator
/// (`get_fence_status`) finds it unsignaled: the fence is SIGNALED
/// for every failure before the commit (never reset this frame),
/// and NOT_READY after a committed reset whose submission failed or
/// never ran (including a reset that itself failed indeterminately
/// — the status reports the actual state). The heal is ONE empty
/// submission (no command buffers, no waits) carrying the fence —
/// the canonical signal-a-fence idiom — and a status error (device
/// lost) takes the heal arm as the conservative direction.
///
/// **The drain proof** — after the release operations, ONE
/// `queue_wait_idle` proves the presentation's semaphore wait (and
/// the heal submission) COMPLETED before this function returns:
/// the next frame's acquire requires the semaphore with NO pending
/// operations, and a queue-asynchronous consume would race the
/// reuse (the rig's second catch — the pending-operations
/// validation error). The idle is bounded by the presentation
/// engine's drain (a FIFO present processes within a vblank or
/// two) — tens of milliseconds against the strand's 2 seconds.
///
/// **The per-image ownership** — nulled when the discriminator
/// found the fence reset (the publishing frame never submitted, so
/// no work references the image; the image's previous real owner
/// completed — the guard waited on it — so the null costs a future
/// acquirer nothing but a skipped wait). Left UNTOUCHED when the
/// fence is still signaled (the previous owner's entry may still be
/// legitimately waited on; the guard's own wait failure returned
/// before the publication).
///
/// **The recorded command buffer** — reset (best-effort): a
/// mid-recording failure leaves the buffer in the recording state,
/// which the next frame's `begin_command_buffer` would refuse; the
/// pool's `RESET_COMMAND_BUFFER` flag makes the reset legal at any
/// time after the slot's previous submission completed (Phase 3's
/// wait proved it). A failed reset surfaces at the next frame's
/// begin as a typed error — fail-visible, never a silent strand.
///
/// **Escalation** — if the heal submission, the drain, or the
/// rejected-present semaphore replacement fails, the slot's
/// synchronization state is unrecoverable: the ORIGINAL error is
/// wrapped in [`RendererError::FrameSlotUnrecoverable`], the typed
/// terminal refusal — the caller must treat this renderer as
/// failed and construct a fresh one. Never a silent strand.
fn dispose_failed_acquisition(
    ctx: &VulkanContext,
    swapchain: &SwapchainState,
    frames: &mut FrameState,
    slot: usize,
    image_index: u32,
    error: RendererError,
) -> RendererError {
    // Best-effort command-buffer reset (a recording-state buffer
    // would refuse the next frame's begin; a clean buffer resets
    // harmlessly — see the doc above). L3l: the reset rides our chain
    // (the wrapper carries the unsafe inside); the command buffer is
    // this slot's own, and the pool's RESET_COMMAND_BUFFER flag makes
    // the reset legal at any time after the slot's previous submission
    // completed (Phase 3's wait proved it); the result is deliberately
    // discarded (the doc above — a failure surfaces at the next
    // begin, fail-visible).
    let _ = ctx.ffi_device().reset_command_buffer(
        frames.command_buffers[slot],
        ftypes::CommandBufferResetFlags::empty(),
    );
    // The fence-state discriminator (see the doc above). L3l: the poll
    // rides our chain; the fence is this slot's own; the read is the
    // discriminator the doc names (a status error reads as unsignaled —
    // the conservative heal direction).
    let fence_signaled = ctx
        .ffi_device()
        .get_fence_status(frames.in_flight[slot])
        .unwrap_or(false);
    let heal_fence = !fence_signaled;
    if heal_fence {
        // The ownership published at the guard must not survive a
        // frame that never submitted: null it.
        if let Some(image_fence) = mut_at(&mut frames.images_in_flight, image_index as usize) {
            *image_fence = ftypes::Fence::null();
        }
    }
    // The image return + the acquire semaphore's consume. T06 §4.4 —
    // THE FIRST-USE DISPOSITION: a previously-presented (or
    // render-submitted) image is effectively in `PRESENT_SRC` when
    // the presentation engine hands it back, and the WSI-canonical
    // release presents it WAITING `image_available[slot]` (today's
    // behavior, unchanged — the sync-validation WRITE_AFTER_READ the
    // rig caught when an earlier draft presented with no waits, the
    // wait consuming the signal at the presentation). A
    // NEVER-presented image (the first acquisition on a fresh
    // swapchain, the frame failing before recording) is in its
    // initial `UNDEFINED` layout — presenting it in that state is
    // the WSI premise the audit refuses to trust, so that arm
    // submits the MINIMAL transition instead: one-barrier command
    // buffer (`UNDEFINED → PRESENT_SRC_KHR`, `srcAccessMask = 0`,
    // `dstAccessMask = 0` — the WSI-acquire idiom; general queue
    // families in scope since the barrier's stages are
    // `TOP_OF_PIPE → BOTTOM_OF_PIPE`), submitted waiting
    // `image_available[slot]` at the barrier's source stage and
    // signaling the image's present semaphore, then the present
    // waits THAT semaphore. The transition submit carries no fence
    // (the slot fence's heal is the separate empty-submit idiom
    // below, and signaling an already-signaled fence is invalid) —
    // the DRAIN PROOF below completes it before this function
    // returns, so nothing pending survives the disposition.
    let ever_presented = frames
        .image_ever_presented
        .get(image_index as usize)
        .copied()
        .unwrap_or(false);
    // Which semaphore may hold an unconsumed signal when the
    // release present was rejected or failed (the replacement arm
    // below): the direct arm's acquire semaphore, the transition
    // arm's present semaphore (the transition submit consumed the
    // acquire wait itself).
    let mut replace_present_semaphore = false;
    let semaphore_trusted = if !first_use_release_needs_transition(ever_presented) {
        // THE PREVIOUSLY-PRESENTED ARM — today's direct release.
        // L3l (the L3f-3 quintet's COLLAPSE — frame.rs's own
        // migration): the present rides OUR SwapchainLoader (the ash
        // `swapchain_ext` seam field DIED); the info's waits/
        // swapchains/indices construct MANUALLY with each count stated
        // from the SAME slice its pointer rides (the L2b
        // count/pointer-pair law — the state's handles are the ffi
        // transcription's now, the former vk→ffi round-trips DELETED,
        // not accumulated); the result rides the types::Result choke
        // (the error surface's residue-sweep flip). Vulkan contract
        // (the replaced call's safety,
        // unchanged): the WSI-canonical release present — the swapchain
        // and image index are the acquired live ones, and the wait
        // consumes the acquire semaphore's signal at the presentation
        // (the sync-validation-proven idiom); a rejected or failed
        // present leaves the semaphore untrusted and the replacement
        // arm below handles it.
        let present_wait_semaphores = [frames.image_available[slot]];
        let present_swapchains = [swapchain.swapchain];
        let present_image_indices = [image_index];
        let present_info = ftypes::PresentInfoKHR {
            wait_semaphore_count: present_wait_semaphores.len() as u32,
            p_wait_semaphores: present_wait_semaphores.as_ptr(),
            swapchain_count: present_swapchains.len() as u32,
            p_swapchains: present_swapchains.as_ptr(),
            p_image_indices: present_image_indices.as_ptr(),
            ..Default::default()
        };
        match ctx
            .swapchain_loader
            .queue_present(ctx.graphics_queue, &present_info)
        {
            Ok(suboptimal) => {
                if suboptimal {
                    mark_suboptimal(&mut frames.needs_recreate);
                }
                // A processed present consumed the wait: the
                // semaphore is trusted idle once the drain below
                // completes. The image is now in the presentation
                // engine's hands in PRESENT_SRC — the first-use
                // tracking marks it.
                if let Some(ever) = frames.image_ever_presented.get_mut(image_index as usize) {
                    *ever = true;
                }
                true
            }
            Err(ftypes::Result::ERROR_OUT_OF_DATE_KHR) => {
                // The normal present path's own deferred arm: the
                // presentation is gone, the recreation intent and the
                // deferral hint latch. A rejected present may not have
                // consumed the wait — the semaphore is replaced below.
                mark_suboptimal(&mut frames.needs_recreate);
                frames.surface_probe_pending = true;
                false
            }
            Err(_present_error) => {
                // RENDER-13: the hard-failure arm latches the same
                // recovery hints as the out-of-date arm above — the
                // presentation is gone (SURFACE_LOST and family), so
                // the next frame probes and recreates instead of
                // presenting into a dead surface. The image stays
                // held (pool shrinkage, fail-visible as the typed
                // acquire timeout once failures exhaust it); the
                // semaphore may hold its signal — replaced below.
                mark_suboptimal(&mut frames.needs_recreate);
                frames.surface_probe_pending = true;
                false
            }
        }
    } else {
        // THE FIRST-USE ARM — the minimal transition submit, then
        // the present waiting the PRESENT semaphore.
        let present_semaphore = match frames.present_semaphore_for(ctx, image_index) {
            Ok(semaphore) => semaphore,
            Err(release_error) => {
                return RendererError::FrameSlotUnrecoverable {
                    source: Box::new(error),
                    release: Box::new(release_error),
                };
            }
        };
        let command = frames.command_buffers[slot];
        let image = swapchain.images[image_index as usize];
        // Wait at the barrier's source stage so the layout transition
        // executes after the presentation engine has released the image.
        let acquire_stage = ftypes::PipelineStageFlags::TOP_OF_PIPE;
        // The first-use release-transition sequence on this slot's own
        // command buffer — the begin is legal because the disposal's
        // reset above discarded any partial recording and Phase 3's
        // fence wait proved the buffer's previous submission complete
        // (the pool's RESET_COMMAND_BUFFER flag); the barrier and
        // submit inside carry their own notes. L3l: every command rides
        // our chain (the wrappers carry the unsafe inside); the barrier
        // and submit info are MANUAL transcriptions (the L2b
        // count/pointer-pair law — each count IS the same slice's len()
        // its pointer rides; the create-infos carry NO builder-derived
        // count — the §4b law's audit at this construction). The
        // command buffer was just recorded and ended: the dispose's
        // reset above discarded any partial recording (its begin is the
        // one CA-10 boundary whose failure leaves the fence state
        // indeterminate — the doc's discriminator).
        let transition = (|| {
            ctx.ffi_device()
                .begin_command_buffer(
                    command,
                    &ftypes::CommandBufferBeginInfo {
                        flags: ftypes::CommandBufferUsageFlags::ONE_TIME_SUBMIT,
                        ..Default::default()
                    },
                )
                .map_err(|error| RendererError::vk(error, "release transition begin"))?;
            // The command buffer is recording; the image is the acquired
            // swapchain image (the reset at the top of this disposal
            // discarded any partial recording — the frame's commands
            // never executed, so the image's layout is its initial
            // UNDEFINED); the barrier is the WSI first-use idiom (no
            // accesses, top-of-pipe to bottom-of-pipe).
            ctx.ffi_device().cmd_pipeline_barrier(
                command,
                acquire_stage,
                ftypes::PipelineStageFlags::BOTTOM_OF_PIPE,
                ftypes::DependencyFlags::empty(),
                &[],
                &[],
                &[ftypes::ImageMemoryBarrier {
                    src_access_mask: ftypes::AccessFlags::empty(),
                    dst_access_mask: ftypes::AccessFlags::empty(),
                    old_layout: ftypes::ImageLayout::UNDEFINED,
                    new_layout: ftypes::ImageLayout::PRESENT_SRC_KHR,
                    src_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
                    dst_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
                    image,
                    subresource_range: ftypes::ImageSubresourceRange {
                        aspect_mask: ftypes::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    },
                    ..Default::default()
                }],
            );
            ctx.ffi_device()
                .end_command_buffer(command)
                .map_err(|error| RendererError::vk(error, "release transition end"))?;
            let wait_semaphores = [frames.image_available[slot]];
            let wait_stages = [acquire_stage];
            let signal_semaphores = [present_semaphore];
            let commands = [command];
            // The submit info is MANUAL (the L2b standing law): EVERY
            // count/pointer pair stated from the same slice its pointer
            // rides (the registry's own parameter list — the §4b
            // builder-derived-count check at this construction: the
            // slice forms derive NOTHING; each count is stated).
            let submits = [ftypes::SubmitInfo {
                wait_semaphore_count: wait_semaphores.len() as u32,
                p_wait_semaphores: wait_semaphores.as_ptr(),
                p_wait_dst_stage_mask: wait_stages.as_ptr(),
                command_buffer_count: commands.len() as u32,
                p_command_buffers: commands.as_ptr(),
                signal_semaphore_count: signal_semaphores.len() as u32,
                p_signal_semaphores: signal_semaphores.as_ptr(),
                ..Default::default()
            }];
            // The command buffer was just recorded and ended; no fence
            // (the drain proof below completes the submission before
            // this disposal returns).
            ctx.ffi_device()
                .queue_submit(ctx.graphics_queue, &submits, ftypes::Fence::null())
                .map_err(|error| RendererError::vk(error, "release transition submit"))
        })();
        if let Err(release_error) = transition {
            return RendererError::FrameSlotUnrecoverable {
                source: Box::new(error),
                release: Box::new(release_error),
            };
        }
        // The transition submit consumed the acquire wait: the
        // ACQUIRE semaphore is trusted (the drain below completes
        // the submission). The present now waits the PRESENT
        // semaphore the transition signaled. L3l (the L3f-3 quintet's
        // COLLAPSE, as the direct-release arm above): the present rides
        // OUR SwapchainLoader; the info counts state each slice's own
        // length (the L2b count/pointer-pair law — the handles are the
        // ffi transcription's now, the former round-trips DELETED).
        // Vulkan contract (the replaced call's safety, unchanged): the
        // first-use arm's release present — it waits the PRESENT
        // semaphore the transition submit just signaled (the acquire
        // wait was consumed inside that submit), on the acquired live
        // swapchain and index; the rejection arms below never leave a
        // semaphore silently trusted (the replacement flags).
        let present_wait_semaphores = [present_semaphore];
        let present_swapchains = [swapchain.swapchain];
        let present_image_indices = [image_index];
        let present_info = ftypes::PresentInfoKHR {
            wait_semaphore_count: present_wait_semaphores.len() as u32,
            p_wait_semaphores: present_wait_semaphores.as_ptr(),
            swapchain_count: present_swapchains.len() as u32,
            p_swapchains: present_swapchains.as_ptr(),
            p_image_indices: present_image_indices.as_ptr(),
            ..Default::default()
        };
        match ctx
            .swapchain_loader
            .queue_present(ctx.graphics_queue, &present_info)
        {
            Ok(suboptimal) => {
                if suboptimal {
                    mark_suboptimal(&mut frames.needs_recreate);
                }
                if let Some(ever) = frames.image_ever_presented.get_mut(image_index as usize) {
                    *ever = true;
                }
                true
            }
            Err(ftypes::Result::ERROR_OUT_OF_DATE_KHR) => {
                mark_suboptimal(&mut frames.needs_recreate);
                frames.surface_probe_pending = true;
                // The acquire semaphore was consumed by the
                // transition submit; the PRESENT semaphore may hold
                // its signal (a rejected present may not have
                // consumed the wait) — the replacement arm below
                // replaces it.
                replace_present_semaphore = true;
                true
            }
            Err(_present_error) => {
                // RENDER-13: the hard-failure arm latches the recovery
                // hints exactly like the out-of-date arm above (the
                // presentation is gone — the next frame probes and
                // recreates). The acquire semaphore was consumed by
                // the transition submit; the PRESENT semaphore may
                // hold its signal — the replacement arm below
                // replaces it.
                mark_suboptimal(&mut frames.needs_recreate);
                frames.surface_probe_pending = true;
                replace_present_semaphore = true;
                true
            }
        }
    };
    // The fence heal (see the doc above): one empty submission
    // carrying the slot fence, only when the discriminator found it
    // unsignaled.
    if heal_fence {
        let fence = frames.in_flight[slot];
        if let Err(release_error) = ctx
            .ffi_device()
            // An empty-batch submission with the fence — the
            // signal-a-fence idiom; no command buffers, no waits.
            .queue_submit(ctx.graphics_queue, &[], fence)
            .map_err(|error| RendererError::vk(error, "release submit (fence heal)"))
        {
            return RendererError::FrameSlotUnrecoverable {
                source: Box::new(error),
                release: Box::new(release_error),
            };
        }
    }
    // The drain proof (see the doc above): the presentation's
    // semaphore wait and the heal submission are complete when this
    // returns — the slot's next acquire finds no pending operation.
    if let Err(release_error) = super::device_idle(ctx) {
        return RendererError::FrameSlotUnrecoverable {
            source: Box::new(error),
            release: Box::new(release_error),
        };
    }
    let replacement = if !semaphore_trusted {
        // A failed direct release may leave an unconsumed acquire signal.
        Some((
            &mut frames.image_available[slot],
            "release (acquire semaphore replacement)",
        ))
    } else if replace_present_semaphore {
        // The first-use transition consumed the acquire signal. A failed
        // presentation can leave its separate present signal unconsumed.
        Some((
            &mut frames.present_semaphores[image_index as usize],
            "release (present semaphore replacement)",
        ))
    } else {
        None
    };
    if let Some((owned, operation)) = replacement {
        // A fresh device object replacing the stale semaphore; the
        // drain proof above (the queue idle) completed before this arm
        // runs, so nothing references the stale handle when the closure
        // below destroys it; a failed creation leaves the old handle in
        // place (the helper's contract).
        let fresh = ctx
            .ffi_device()
            .create_semaphore(&ftypes::SemaphoreCreateInfo::default());
        // The closure destroys the stale semaphore only after the fresh
        // handle exists and the drain proof above completed (no pending
        // operation can reference the stale handle); the helper swaps
        // the slot first, so a failed creation never reaches the
        // destroy.
        if let Err(release_error) = replace_idle_semaphore(owned, fresh, |stale| {
            ctx.ffi_device().destroy_semaphore(stale)
        }) {
            return RendererError::FrameSlotUnrecoverable {
                source: Box::new(error),
                // L3l: the helper's refusal rides the types::Result
                // choke (the error surface's residue-sweep flip; the
                // ffi result's registry code is value-identical).
                release: Box::new(RendererError::vk(release_error, operation)),
            };
        }
    }
    error
}

/// Replaces a semaphore after draining all GPU work that could refer to it.
/// Allocation failure leaves the old handle owned by frame teardown.
fn replace_idle_semaphore(
    owned: &mut ftypes::Semaphore,
    fresh: Result<ftypes::Semaphore, ftypes::Result>,
    destroy: impl FnOnce(ftypes::Semaphore),
) -> Result<(), ftypes::Result> {
    let stale = std::mem::replace(owned, fresh?);
    if stale != ftypes::Semaphore::null() {
        destroy(stale);
    }
    Ok(())
}

/// R1 (review-audit, lane `ee/review-g1`) — the PUBLICATION
/// boundary: publish the frame's recorded capture copies, called by
/// [`acquire_to_submit`] only AFTER `queue_submit` accepted the
/// command buffer and BEFORE presenting (the audit's rule: "Publish
/// the pending-to-ready transition, buffer identity and slot only
/// after the queue accepts that command buffer"). Both families map
/// their frame-state handshake through the pure
/// [`capture_publication`][super::capture_publication] table's
/// accepted-submission row: the request consumes, readiness lands,
/// the recording slot stamps, and the shadow family's buffer
/// identity publishes from the recording's returned intent.
///
/// Infallible by construction — the queue already accepted the
/// buffer, so the copies are real GPU work this slot's fence will
/// prove complete before either take reads. A frame that fails
/// BEFORE the submission never reaches this function: the recording
/// left the request pending (the retry arm — the disposition's
/// command-buffer reset and empty heal submission cannot fake a
/// fence-proven copy), and a presentation-only failure AFTER the
/// publication cannot un-run the submission (the readback stays
/// valid — the pure table's `PresentFailedAfterPublish` row).
fn publish_recorded_captures(frames: &mut FrameState, recorded: RecordedCaptures, slot: usize) {
    if let Some(buffer) = recorded.shadow {
        let published = capture_publication(
            CaptureHandshake {
                pending: frames.shadow_readback.pending,
                ready: frames.shadow_readback.ready,
                slot: frames.shadow_readback.slot,
            },
            CaptureFrameEvent::RecordedAndSubmitted,
            slot,
        );
        frames.shadow_readback.pending = published.pending;
        frames.shadow_readback.ready = published.ready;
        frames.shadow_readback.slot = published.slot;
        // Interior seam: COLLAPSED at L3n (the L3e-2 record's held
        // edge — shadow_draw's own migration) — the recorded buffer
        // is shadow_draw's readback_buffer(), the ffi transcription's
        // currency on both sides now: a same-typed handoff (the
        // era's round-trip DELETED, not accumulated — the L3b
        // truth-up law).
        frames.shadow_readback.buffer = buffer;
    }
    if recorded.color {
        let published = capture_publication(
            CaptureHandshake {
                pending: frames.capture.pending,
                ready: frames.capture.ready,
                slot: frames.capture.slot,
            },
            CaptureFrameEvent::RecordedAndSubmitted,
            slot,
        );
        frames.capture.pending = published.pending;
        frames.capture.ready = published.ready;
        frames.capture.slot = published.slot;
    }
}

/// Phase 8 — `submit` (§5.4): queue the recorded buffer — waiting
/// the acquire semaphore, signaling the image's present-wait
/// semaphore (corrective finding C) and the slot fence.
fn submit_command_buffer(
    ctx: &VulkanContext,
    frames: &mut FrameState,
    present_semaphore: ftypes::Semaphore,
    slot: usize,
) -> Result<(), RendererError> {
    // CA-10 fault knob: the SUBMIT boundary (Phase 8) — the one
    // post-acquire failure that lands AFTER the fence commit (the
    // reset ran, the ownership published): a plan armed here fires
    // with the fence reset-but-unsignaled, exercising the release's
    // heal arm (the discriminator finds NOT_READY; the empty
    // release submission re-signals the fence while consuming the
    // acquire semaphore).
    ctx.check_lifecycle_fault(crate::LifecycleFaultSite::FrameSubmit)?;
    let command = frames.command_buffers[slot];
    let wait_stage = [ftypes::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
    let wait_semaphores = [frames.image_available[slot]];
    let signal_semaphores = [present_semaphore];
    let commands = [command];
    // The submit info is MANUAL (the L2b standing law): EVERY
    // count/pointer pair stated from the same slice its pointer rides
    // (the registry's own parameter list — the §4b
    // builder-derived-count check at this construction: the slice
    // forms derive NOTHING; each count is stated).
    let submit_info = ftypes::SubmitInfo {
        wait_semaphore_count: wait_semaphores.len() as u32,
        p_wait_semaphores: wait_semaphores.as_ptr(),
        p_wait_dst_stage_mask: wait_stage.as_ptr(),
        command_buffer_count: commands.len() as u32,
        p_command_buffers: commands.as_ptr(),
        signal_semaphore_count: signal_semaphores.len() as u32,
        p_signal_semaphores: signal_semaphores.as_ptr(),
        ..Default::default()
    };
    // The submission the manifest's sync contract names: it waits this
    // slot's acquire semaphore at COLOR_ATTACHMENT_OUTPUT (its signal
    // pending from this frame's acquire), signals the image's present
    // semaphore (indexed by swapchain image — the finding-C rule) and
    // the slot fence (reset at the commit above), and carries the
    // command buffer this frame just recorded and ended. L3l: the
    // submission rides our chain (the wrapper carries the unsafe
    // inside); the result rides UNMAPPED to the choke (the
    // device-loss typing stays — no drift).
    ctx.ffi_device()
        .queue_submit(ctx.graphics_queue, &[submit_info], frames.in_flight[slot])
        .map_err(|error| RendererError::vk(error, "queue_submit"))?;
    // T06 §4.4: a COMPLETED render submission leaves the acquired
    // image in `PRESENT_SRC` (the render pass's final layout) — the
    // first-use tracking marks it, so a later failed frame's
    // release-present takes the previously-presented arm (the
    // direct release idiom) rather than the transition submit.
    if let Some(ever) = frames
        .image_ever_presented
        .get_mut(frames.image_index as usize)
    {
        *ever = true;
    }
    if frames.timestamps_supported {
        frames.timestamps_written[slot] = true;
    }
    Ok(())
}

/// Phase 9 — `present` (§5.4): hand the acquired image to the
/// presentation engine, waiting the image's present semaphore. An
/// out-of-date present is DEFERRED, not inline (the batch-3 review's
/// lifecycle finding: every recreation entry point honors surface
/// availability) — the presentation is gone; the recreation intent
/// and the deferral hint latch, and this frame's submission fence
/// still signals normally.
fn present_image(
    ctx: &VulkanContext,
    swapchain: &SwapchainState,
    frames: &mut FrameState,
    image_index: u32,
    present_semaphore: ftypes::Semaphore,
    outcome: &mut FrameOutcome,
) -> Result<(), RendererError> {
    // L3l (the L3f-3 quintet's COLLAPSE, as the release arms above):
    // the present rides OUR SwapchainLoader; the info counts state each
    // slice's own length (the L2b count/pointer-pair law — the handles
    // are the ffi transcription's now, the former round-trips DELETED);
    // the result rides the types::Result choke (the error surface's
    // residue-sweep flip). Vulkan
    // contract (the replaced call's safety, unchanged): it waits the
    // image's present semaphore (signaled by the submission above) on
    // the acquired live swapchain and index; the result arms below
    // never touch synchronization state (the deferred out-of-date
    // discipline — this frame's fence still signals normally).
    let present_wait_semaphores = [present_semaphore];
    let present_swapchains = [swapchain.swapchain];
    let present_image_indices = [image_index];
    let present_info = ftypes::PresentInfoKHR {
        wait_semaphore_count: present_wait_semaphores.len() as u32,
        p_wait_semaphores: present_wait_semaphores.as_ptr(),
        swapchain_count: present_swapchains.len() as u32,
        p_swapchains: present_swapchains.as_ptr(),
        p_image_indices: present_image_indices.as_ptr(),
        ..Default::default()
    };
    let result = ctx
        .swapchain_loader
        .queue_present(ctx.graphics_queue, &present_info);
    record_present_result(
        result,
        outcome,
        &mut frames.needs_recreate,
        &mut frames.surface_probe_pending,
    )?;
    Ok(())
}

fn record_present_result(
    result: Result<bool, ftypes::Result>,
    outcome: &mut FrameOutcome,
    needs_recreate: &mut bool,
    surface_probe_pending: &mut bool,
) -> Result<(), RendererError> {
    match result {
        Ok(present_suboptimal) => {
            outcome.presented = true;
            if present_suboptimal || outcome.suboptimal {
                outcome.suboptimal = true;
                mark_suboptimal(needs_recreate);
            }
        }
        Err(ftypes::Result::ERROR_OUT_OF_DATE_KHR) => {
            // DEFERRED, not inline (the batch-3 review's lifecycle
            // finding: every recreation entry point honors surface
            // availability): the presentation is gone; latch the
            // recreation intent and the deferral hint — the next
            // frame's probe-gated consume-and-recreate block rebuilds
            // once the drawable is available again. This frame's
            // submission completed and its fence will signal normally;
            // no synchronization state is touched here.
            outcome.present_out_of_date = true;
            mark_suboptimal(needs_recreate);
            *surface_probe_pending = true;
        }
        Err(error) => {
            // RENDER-13: a hard present failure (SURFACE_LOST —
            // anything outside the deferred out-of-date family)
            // latches the same recovery hints as the out-of-date arm:
            // the presentation is gone, so the next frame's
            // probe-gated consume-and-recreate block rebuilds once
            // the drawable is available instead of re-presenting
            // into a dead surface forever. The error still surfaces
            // typed below — the hints are the recovery intent, never
            // a swallow; this frame's submission completed and its
            // fence signals normally; no synchronization state is
            // touched here.
            mark_suboptimal(needs_recreate);
            *surface_probe_pending = true;
            return Err(RendererError::vk(error, "queue_present"));
        }
    }
    Ok(())
}

fn mut_at<T>(slice: &mut [T], index: usize) -> Option<&mut T> {
    slice.get_mut(index)
}

fn read_timestamps(ctx: &VulkanContext, frames: &FrameState, slot: usize) -> Option<f64> {
    let mut stamps = [0u64; 2];
    // The query pool is this state's own and the slot's pair was written
    // by a submission this slot's fence proved complete (the
    // timestamps_written gate at the caller — finding E's
    // never-block-read-unwritten-queries policy), so the WAIT flag
    // cannot hang; the flags request exactly two u64 results into the
    // two-element array. L3l: the read rides our chain (the wrapper
    // carries the unsafe inside; the count/data-size/stride derive
    // from the typed slice — the wrapper's L2b law).
    let result = ctx.ffi_device().get_query_pool_results(
        frames.timestamp_pool,
        (slot as u32) * 2,
        &mut stamps,
        ftypes::QueryResultFlags::TYPE_64 | ftypes::QueryResultFlags::WAIT,
    );
    if let Err(error) = result {
        // RENDER-12: a query-pool read failure is a device-level
        // anomaly the run summary must be able to name — ONE bounded
        // queue record per failed read through the existing
        // environment-diagnostics channel (class 1), never a silent
        // `None` indistinguishable from "no timing this frame".
        let error = super::VkResultText(error);
        queue_environment_message(format!(
            "vkGetQueryPoolResults failed ({error:?}) — GPU timing for the \
             frame unavailable"
        ));
        return None;
    }
    // Timestamp counters may be narrower than 64 bits (corrective
    // finding E): mask the difference to the valid width so a wrapped
    // counter still yields the correct interval.
    let bits = ctx.timestamp_valid_bits.min(64);
    let mask = if bits >= 64 {
        u64::MAX
    } else {
        (1u64 << bits) - 1
    };
    let delta = stamps[1].wrapping_sub(stamps[0]) & mask;
    Some(delta as f64 * ctx.timestamp_period_ns / 1_000_000.0)
}

/// Timestamp read policy (corrective finding E): query results are read
/// only when the queue family supports timestamps AND the slot's queries
/// have resolved at least once — never block-read unwritten queries.
pub(crate) fn timestamp_sample_ready(supported: bool, written: bool) -> bool {
    supported && written
}

/// T06 (strict audit IV, §4.4): the release-present's ARM SELECTION —
/// the previously-presented arm keeps the direct release (the
/// WSI-canonical idiom); a NEVER-presented image (never presented and
/// never render-submitted — initial layout `UNDEFINED`) takes the
/// minimal transition submit, making the release layout-legal BY
/// CONSTRUCTION. Pure — the arm-selection half only; the WSI premise
/// itself (whether a direct present of an UNDEFINED image would be
/// accepted) is the rig's core-validation question, deliberately NOT
/// relied upon.
pub(crate) fn first_use_release_needs_transition(ever_presented: bool) -> bool {
    !ever_presented
}

/// Presentation-wait semaphore table growth (corrective finding C): the
/// table only ever grows to cover the required length — entries are never
/// invalidated, because recreation idles the device first.
pub(crate) fn present_semaphore_len_for(current_len: usize, required: usize) -> usize {
    current_len.max(required)
}

#[cfg(test)]
mod policy_tests;

#[cfg(test)]
mod geometry_recorder_tests {
    use super::*;

    #[test]
    fn recorded_draw_deltas_are_per_family_after_minus_before() {
        let before = RecordedDrawCounts {
            camera_static: 11,
            mirror_static: 7,
            shadow_static: 5,
            post_fullscreen: 3,
            overlay: 2,
        };
        let after = RecordedDrawCounts {
            camera_static: 15,
            mirror_static: 10,
            shadow_static: 5,
            post_fullscreen: 7,
            overlay: 2,
        };
        let mut outcome = FrameOutcome::default();
        assign_recorded_draw_deltas(&mut outcome, before, after);
        assert_eq!(outcome.recorded_camera_static_draws, 4);
        assert_eq!(outcome.recorded_mirror_static_draws, 3);
        assert_eq!(outcome.recorded_shadow_static_draws, 0);
        assert_eq!(outcome.recorded_post_draws, 4);
        assert_eq!(outcome.recorded_overlay_draws, 0);
    }

    #[test]
    fn recorded_draw_deltas_survive_an_out_of_date_present() {
        let mut outcome = FrameOutcome {
            recorded_camera_static_draws: 4,
            recorded_mirror_static_draws: 3,
            recorded_shadow_static_draws: 2,
            recorded_post_draws: 4,
            recorded_overlay_draws: 1,
            ..Default::default()
        };
        let mut needs_recreate = false;
        let mut surface_probe_pending = false;
        record_present_result(
            Err(ftypes::Result::ERROR_OUT_OF_DATE_KHR),
            &mut outcome,
            &mut needs_recreate,
            &mut surface_probe_pending,
        )
        .unwrap();
        assert!(!outcome.presented && outcome.present_out_of_date);
        assert!(needs_recreate && surface_probe_pending);
        assert_eq!(outcome.recorded_camera_static_draws, 4);
        assert_eq!(outcome.recorded_mirror_static_draws, 3);
        assert_eq!(outcome.recorded_shadow_static_draws, 2);
        assert_eq!(outcome.recorded_post_draws, 4);
        assert_eq!(outcome.recorded_overlay_draws, 1);
    }
}
