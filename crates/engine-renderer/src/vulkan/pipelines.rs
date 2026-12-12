//! The pass-resource aggregate (P4 S4 — design §5.1's passes
//! responsibility): `PipelineState` — the render pass, the base
//! scene/overlay/lit/proxy/rain pipelines, the scene buffers, and every
//! lazily-created pass-family state (proxy, shadows, sky, post,
//! reflection, skinned, shadowed proxy) with its generation-lifetime
//! ensure/destroy discipline and the S3 plan-driven ensure dispatcher.
//! The per-family modules live under `vulkan/passes/`; the design is
//! silent on a home for the aggregate itself, so it splits out by
//! change reason (pipeline assembly and replacement change together).
//! Pure move from vulkan.rs (stage S4); no logic changed — only
//! location and visibility.

use std::ffi::CStr;

use ash::vk;
// The ash Handle trait — the L3b seam sites' ash-side conversions read
// the handles' `as_raw` through it (the ffi side's `from_raw` is inherent
// on the transcriptions; no conflict — the L3a pattern).
use ash::vk::Handle;

use super::RendererError;
use super::context::VulkanContext;
use super::corner;
use super::ffi::types as ftypes;
use super::frame_plan::FramePlan;
use super::resources::{
    ScopedMappedBuffer, create_device_local_buffer_staged, create_device_local_buffer_with_data,
    create_mapped_buffer, create_shader_module,
};
use super::staging::{FlushDisposition, FlushMode};
use super::swapchain::SwapchainState;
use super::{
    FramePolicy, post_draw, proxy_draw, reflection_draw, shadow_draw, skinned_draw, sky_draw,
};
use crate::config::{DemoScenePreference, FRAMES_IN_FLIGHT};
use crate::overlay::OverlayVertex;
use crate::resource_growth::{
    FrameArenaCaps, FrameArenaCarves, FrameArenaDemands, RetirementGate, plan_frame_arenas,
};
use crate::scene::SceneVertex;

/// Shader entry point for all Stage 2 pipelines.
const ENTRY_MAIN: &CStr = c"main";

/// R10 (the project-review rendering audit): the frame arenas' ONE
/// shared growth window — the coordination the audit's first change
/// item demands ("plan growth once for all affected arenas"). The
/// pure [`plan_frame_arenas`] derives every arena's target once at
/// the ladder's top; the growth sites that need submissions drained
/// (the pose tier's descriptor-set rewrite; the versioned arenas'
/// pressure arm) wait EXACTLY the frame slots' fences through THIS
/// window — once per frame, shared — never the device-wide
/// `device_wait_idle` the base's three independent growth sites each
/// paid (the audit's source trace).
///
/// The window holds only the slot FENCE HANDLES (borrowed from the
/// frame state) and a per-slot drained mask — no context reference,
/// so it never conflicts with the ladder's `&mut` context borrows.
/// Each wait is bounded and CLASSIFIED (the T06 discipline: a
/// timeout surfaces as the typed stuck-fence refusal only when the
/// device itself reports the fence unsignaled; a loss surfaces as
/// the typed loss).
pub(crate) struct GrowthWindow<'a> {
    /// L3l (the frame migration): the frame state's slot fences are the
    /// ffi transcription's currency now — the window borrows the same
    /// handles the frame flow's own waits ride (the wait/poll flip
    /// below follows the field's flip; the behavior is byte-identical —
    /// the same vkWaitForFences/vkGetFenceStatus commands through our
    /// chain).
    fences: &'a [ftypes::Fence],
    /// A STACK ARRAY over the frame state's fixed slot count, never
    /// a heap `Vec`: this constructor runs EVERY FRAME on the render
    /// path (R10's own "growth off the critical path" bar), and the
    /// per-frame `vec![false; n]` was the one host allocation the
    /// instanced battery's warmed-allocation pin caught on the first
    /// automated lavapipe run of this branch (CI run 46289941811,
    /// the ubuntu job — `GrowthWindow::new` in the counted
    /// backtrace; the rig batteries had not run since R10 landed).
    drained: [bool; FRAMES_IN_FLIGHT as usize],
}

impl GrowthWindow<'_> {
    pub(crate) fn new(fences: &[ftypes::Fence]) -> GrowthWindow<'_> {
        // The mask covers exactly the frame state's slot array; a
        // longer slice is a construction error, a shorter one simply
        // leaves the tail mask entries unused.
        assert!(
            fences.len() <= FRAMES_IN_FLIGHT as usize,
            "the growth window's drained mask covers exactly the frame slots"
        );
        GrowthWindow {
            fences,
            drained: [false; FRAMES_IN_FLIGHT as usize],
        }
    }

    /// Waits the named slots' fences ONCE per window (a slot already
    /// drained this frame is free). The fences are the frame state's
    /// own slot fences, waited WITHOUT reset — the Phase-3
    /// `wait_slot_fence` re-wait is then instant, and no slot-recycle
    /// protocol is disturbed (only `commit_slot_fence` resets). L3l:
    /// the wait/poll ride our chain (the wrappers carry the unsafe
    /// inside); the classification's exact shape as the frame path's
    /// (the L3i staging migration's — the ffi result converts at the
    /// classifier's edge, seam 9's name).
    pub(crate) fn drain(
        &mut self,
        ctx: &VulkanContext,
        slots: &[usize],
    ) -> Result<(), RendererError> {
        for &slot in slots {
            if slot >= self.fences.len() || self.drained[slot] {
                continue;
            }
            let fence = self.fences[slot];
            if fence == ftypes::Fence::null() {
                self.drained[slot] = true;
                continue;
            }
            // The fence is owned by the frame state; the wait is
            // bounded by the frame path's own timeout.
            let waited = ctx
                .ffi_device()
                .wait_for_fences(&[fence], true, super::WAIT_TIMEOUT_NS);
            match waited {
                Ok(()) => self.drained[slot] = true,
                Err(ftypes::Result::TIMEOUT) => {
                    // T06 §4.3: classify the timeout through ONE
                    // status poll before calling the fence stuck.
                    // The fence is owned by the frame state.
                    let polled = ctx
                        .ffi_device()
                        .get_fence_status(fence)
                        .map_err(|error| vk::Result::from_raw(error.as_raw()));
                    match super::classify_fence_timeout(polled) {
                        super::FenceTimeoutClass::Signaled => self.drained[slot] = true,
                        super::FenceTimeoutClass::Stuck => {
                            return Err(RendererError::StuckFence {
                                site: "GrowthWindow::drain (the growth pressure drain)",
                            });
                        }
                        super::FenceTimeoutClass::DeviceLost => {
                            return Err(RendererError::DeviceLost {
                                operation: "get_fence_status (growth window drain, after timeout)"
                                    .into(),
                            });
                        }
                        super::FenceTimeoutClass::PollError(error) => {
                            return Err(RendererError::vk(
                                error,
                                "get_fence_status (growth window drain)",
                            ));
                        }
                    }
                }
                Err(error) => {
                    return Err(RendererError::vk(
                        vk::Result::from_raw(error.as_raw()),
                        "wait_for_fences (growth window)",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Drains EVERY frame slot (the pose tier's set-rewrite hazard
    /// needs every pending submission that binds the sets done — the
    /// frame slots' fences are exactly those submissions, a strict
    /// improvement over the base's device-wide idle: the staging
    /// pool's in-flight batches bind no descriptor sets).
    pub(crate) fn drain_all(&mut self, ctx: &VulkanContext) -> Result<(), RendererError> {
        let slots: Vec<usize> = (0..self.fences.len()).collect();
        self.drain(ctx, &slots)
    }
}

/// R10: one RETIRING region carve — the versioned growth's retained
/// old backing. The carve's readers are the frame slots' pending
/// submissions; each slot adopts (its fence wait passed) through the
/// embedded [`RetirementGate`], and the carve releases at the reap
/// when every slot adopted ("retire the old backing after its last
/// referencing fence").
struct RetiringRegionCarve {
    buffer: ftypes::Buffer,
    memory: ftypes::DeviceMemory,
    mapped: *mut core::ffi::c_void,
    slot_bytes: ftypes::DeviceSize,
    gate: RetirementGate,
}

/// Render pass, pipelines, and the scene/overlay vertex + index buffers.
pub(crate) struct PipelineState {
    pub render_pass: ftypes::RenderPass,
    pub(super) lit_pipeline: ftypes::Pipeline,
    pub(super) lit_layout: ftypes::PipelineLayout,
    pub(super) proxy_pipeline: ftypes::Pipeline,
    /// The Era-2 package C rain pipeline (the third populated kind):
    /// the unlit blended particle pipeline — ONE object,
    /// render-pass-bound (created in the corner branch of pipeline
    /// assembly beside the proxy pipeline, from particle.spv; the
    /// HDR variant is the post state's lazy `rain_hdr` family). The
    /// same proxy vertex input and corner layout as the proxy
    /// pipeline; the depth WRITE flipped off and the overlay blend
    /// attachment (the translucent-streak contract —
    /// particle.wgsl's header). Destroyed in the proxy pipeline's
    /// release path; re-created by the replacement discipline (a
    /// replacement rebuilds it in its own assembly).
    pub(super) rain_pipeline: ftypes::Pipeline,
    pub(super) proxy_layout: ftypes::PipelineLayout,
    pub scene_pipeline: ftypes::Pipeline,
    pub scene_layout: ftypes::PipelineLayout,
    pub overlay_pipeline: ftypes::Pipeline,
    pub overlay_layout: ftypes::PipelineLayout,
    pub scene_vbo: ftypes::Buffer,
    pub scene_vbo_memory: ftypes::DeviceMemory,
    pub scene_ibo: ftypes::Buffer,
    pub scene_ibo_memory: ftypes::DeviceMemory,
    pub scene_index_count: u32,
    pub region_vbo: ftypes::Buffer,
    pub region_vbo_memory: ftypes::DeviceMemory,
    /// The Cycle 6-E instanced-proxy resources (the two mesh VBOs +
    /// the mapped per-slot instance buffer), created LAZILY at the
    /// first populated corner frame — the region-buffer precedent:
    /// the unpopulated path pays nothing. Dies with this state (the
    /// proxy pipeline reading it does); a replacement re-ensures an
    /// identical set before installation (finding A).
    pub proxy: Option<proxy_draw::ProxyResources>,
    /// The Cycle 6-F shadow state (the per-slot shadow maps, the
    /// depth-only pass, the shadowed lit pipeline, and the readback
    /// path), created LAZILY at the first shadowed corner frame —
    /// the region-buffer precedent: the unshadowed corner path pays
    /// nothing and its allocation pins are untouched. Dies with this
    /// state (the pipelines reading it do); a replacement re-ensures
    /// an identical set before installation (finding A).
    pub shadows: Option<shadow_draw::ShadowResources>,
    /// The Era-1 sky state (the fullscreen-triangle pipeline + the
    /// mapped per-slot SkyParams uniform), created LAZILY at the
    /// first sky frame — the region-buffer precedent: the skyless
    /// path pays nothing and its allocation pins are untouched. Dies
    /// with this state (the pipeline reading it does); a replacement
    /// re-ensures an identical set before installation (finding A).
    pub sky: Option<sky_draw::SkyResources>,
    /// The Era-1 post state (the HDR render-target chain: the HDR
    /// scene pass, the bloom mip chain, and the composite pass),
    /// created LAZILY at the first post frame — the region-buffer
    /// precedent: the postless path pays nothing and its allocation
    /// pins are untouched (a postless frame's bytes are identical
    /// to the pre-package renderer's). Dies with this state; a
    /// replacement re-ensures an identical set before installation
    /// (finding A).
    pub post: Option<post_draw::PostResources>,
    /// The Era-1 wet-ground reflection state (the mirrored-scene
    /// pass + the ground re-draw), created LAZILY at the first wet
    /// frame — the same discipline: the dry path pays nothing and
    /// stays byte-identical. Depends on the POST STATE'S HDR RENDER
    /// PASS OBJECT (the reflection pass is render-pass-compatible
    /// with it — the identical attachment descriptions), so a wet
    /// renderer always carries the post state; the post CHAIN
    /// itself stays optional.
    pub reflection: Option<reflection_draw::ReflectionResources>,
    /// THE B14/R5 SHARED DEPTH ATTACHMENTS (P5's aliasing decision —
    /// the depth pair): the per-slot full-extent depth images the
    /// HDR scene pass and the wet reflection pass ALIAS (one image,
    /// both families' framebuffers). Created by whichever
    /// extent-bound family built first (post or wet — the creation
    /// registered to that family's partial for the fault-injection
    /// unwind, then MOVED here at its build's commit); the second
    /// family creates only its own views. Released AFTER both
    /// families' bundles (their framebuffers bind views of these
    /// images — the coordinated stale release in `frame_prepare`
    /// and this struct's `destroy` order below maintain it).
    pub shared_depth: Option<post_draw::SharedDepthTargets>,
    /// The skinned proxy family's PASS-BOUND pipelines (the
    /// main-pass skinned lit pipeline + the lazy HDR variant),
    /// created LAZILY at the first populated frame — the
    /// region-buffer precedent: the unpopulated path pays nothing.
    /// Dies with this state; a replacement rebuilds the pipelines
    /// before installation (finding A) on the CONTEXT's inherited
    /// retained skinned state (the pass-independent pose storage /
    /// pool / sets / layout — never re-created; see
    /// [`VulkanContext::skinned_retained`]).
    pub skinned: Option<skinned_draw::SkinnedProxyResources>,
    /// The shadowed-populated proxy state (the NPC and vehicle
    /// casting/receiving paths through the shadow family), created
    /// LAZILY at the first SHADOWED POPULATED corner frame — one
    /// level deeper than the skinned state (the indirect-command
    /// precedent): the unshadowed populated path pays nothing for a
    /// mechanism it never draws through. Dies with this state (the
    /// pipelines reading it do); a replacement re-ensures an
    /// identical set before installation (finding A).
    pub shadowed_proxy: Option<skinned_draw::ShadowedProxyResources>,
    /// Per-slot vertex capacity of the dynamic region-scene buffer
    /// (Stage 4 graphical integration — the same disjoint per-slot
    /// pattern as the overlay).
    pub region_capacity: u32,
    /// Byte size of one frame slot's region-scene region.
    pub region_slot_bytes: ftypes::DeviceSize,
    /// T02 (strict audit IV, §2.3): the region carve's ALLOCATION
    /// EPOCH — minted at this carve's publications (the initial
    /// carve and the growth commit), keeping the carve-identity
    /// protocol uniform across the three mapped carves. No stamp
    /// consults it TODAY (region bytes carry no population stamps —
    /// `upload_layers` runs unconditionally every frame, the
    /// design's §2.2(f)); the field exists for the streaming
    /// refinements that will stamp region content.
    /// (dead_code allowed: written at every carve publication, read
    /// by no landed code — those future streaming stamps are the
    /// named reader, so the minting protocol keeps its uniform
    /// shape.)
    #[allow(dead_code)]
    pub region_allocation_epoch: u64,
    pub(super) region_mapped: *mut core::ffi::c_void,
    /// R10: the region carve's RETIRING generations (the versioned
    /// growth's retained old backings — at most one under the
    /// old+new bound; the pressure arm drains and reaps before any
    /// second install). Released at the reap (every slot adopted) or
    /// at this state's destroy (the recreation/teardown idle).
    region_retiring: Vec<RetiringRegionCarve>,
}

/// The corner-family pipeline group held by a SCOPED OWNER while
/// unpublished (CA-01 — the attach-atomicity fix): the lit, proxy,
/// and rain pipelines plus the lit and proxy layouts — the five
/// handles [`PipelineState::assemble_corner_pipelines`] creates
/// against the attached scene's descriptor layout.
///
/// BEFORE CA-01 the assembly wrote these handles DIRECTLY into a
/// `&mut PipelineState`: on the attach path that state is LIVE, so
/// a mid-assembly failure (e.g. the rain pipeline's creation)
/// installed a PARTIAL group — `lit_pipeline` non-null with
/// `proxy_pipeline`/`rain_pipeline` null — while the attach's `?`
/// propagated the error and the caller's rollback (the context's
/// staged scene resources) never ran. The renderer was left with
/// installed resources, no published scene handle, a REFUSED retry
/// (the context's one-scene guard), and — even if the retry had
/// been allowed — [`PipelineState::ensure_corner_pipelines`]'s
/// first-lit-non-null readiness heuristic would have skipped the
/// rebuild and the first scene-backed frame would bind a null
/// pipeline (the S6 rig-found access-violation class).
///
/// This guard closes the window: the assembly writes into the
/// GROUP, [`Drop`] releases exactly what exists (every `?` inside
/// the assembly is leak-free and state-neutral by construction),
/// and [`Self::adopt_into`] moves the completed set into the live
/// pipeline state at the commit point — the only place the handles
/// become reachable by frames. The construction path (the
/// swapchain-recreation arm, where the whole `PipelineState` is
/// itself partial and discarded wholesale on failure) adopts
/// through the same commit; its own destroy handles the null
/// handles a failed build leaves behind.
///
/// The group's objects are counted on the context's census pair
/// (`corner_pipeline_objects` / `corner_pipeline_object_frees`) —
/// the target-images/target-frees counters' own discipline — so
/// the attach battery can prove a failed-and-rolled-back attach
/// released every staged object.
struct CornerPipelineGroup {
    lit_layout: ftypes::PipelineLayout,
    lit_pipeline: ftypes::Pipeline,
    proxy_layout: ftypes::PipelineLayout,
    proxy_pipeline: ftypes::Pipeline,
    rain_pipeline: ftypes::Pipeline,
    /// The context that created the objects — `Drop` reaches the
    /// device through it.
    ///
    /// SAFETY (RENDER-08, the ctx-outlives-self invariant): the raw
    /// borrow is sound because the context outlives every
    /// `CornerPipelineGroup` — the group exists only inside one
    /// assembly call on the renderer's single owning thread and is
    /// adopted or dropped before that call returns, while the
    /// `Renderer` that owns the context is still alive; its `Drop`
    /// destroys the context LAST, after `device_wait_idle`, per the
    /// destruction-order manifest in `vulkan.rs` (the guarantor of
    /// exactly that order). Never dereferenced outside `drop`.
    ctx: *const VulkanContext,
}

impl CornerPipelineGroup {
    fn new(ctx: &VulkanContext) -> Self {
        Self {
            lit_layout: ftypes::PipelineLayout::null(),
            lit_pipeline: ftypes::Pipeline::null(),
            proxy_layout: ftypes::PipelineLayout::null(),
            proxy_pipeline: ftypes::Pipeline::null(),
            rain_pipeline: ftypes::Pipeline::null(),
            ctx,
        }
    }

    /// Moves the completed set into the live pipeline state — the
    /// commit point. Disarms the guard (nulls every field) so its
    /// `Drop` cannot double-release what the state now owns; the
    /// state's own `destroy` releases the adopted handles at end of
    /// life (outside the census pair, exactly like committed target
    /// objects).
    fn adopt_into(mut self, state: &mut PipelineState) {
        state.lit_layout = self.lit_layout;
        state.lit_pipeline = self.lit_pipeline;
        state.proxy_layout = self.proxy_layout;
        state.proxy_pipeline = self.proxy_pipeline;
        state.rain_pipeline = self.rain_pipeline;
        self.lit_layout = ftypes::PipelineLayout::null();
        self.lit_pipeline = ftypes::Pipeline::null();
        self.proxy_layout = ftypes::PipelineLayout::null();
        self.proxy_pipeline = ftypes::Pipeline::null();
        self.rain_pipeline = ftypes::Pipeline::null();
    }
}

impl Drop for CornerPipelineGroup {
    fn drop(&mut self) {
        // SAFETY: (RENDER-08, ctx-outlives-self) dereferencing
        // `self.ctx` is sound because the group never outlives its
        // context — it is dropped (or adopted, its handles nulled by
        // `adopt_into`) before the assembly call that created it
        // returns, on the renderer's single owning thread; the
        // `Renderer`'s `Drop` destroys the context LAST, after
        // `device_wait_idle`, per the destruction-order manifest in
        // `vulkan.rs` (the guarantor). The pointer is confined to
        // that thread (see the field's SAFETY note).
        let ctx = unsafe { &*self.ctx };
        // Vulkan's per-object destroy calls accept null handles
        // silently, so the unconditional releases are safe for a
        // partially-built group; the census pair below counts only
        // the non-null releases (one per object the group still
        // owns — the destruction half of the no-leak proof).
        // L3m: the group's staged set releases through our chain (the
        // wrappers carry the unsafe inside — the SAFETY contract rides
        // as a comment): the handles are this group's own staged set
        // (or null no-ops per that spec rule); each is destroyed
        // exactly once — `adopt_into` nulls the handles it moved
        // into the live state, and a dropped group was never
        // installed, so no command buffer ever bound its pipelines
        // (the CA-01 staging discipline).
        ctx.ffi_device().destroy_pipeline(self.lit_pipeline);
        ctx.ffi_device().destroy_pipeline_layout(self.lit_layout);
        ctx.ffi_device().destroy_pipeline(self.proxy_pipeline);
        ctx.ffi_device().destroy_pipeline(self.rain_pipeline);
        ctx.ffi_device().destroy_pipeline_layout(self.proxy_layout);
        if self.lit_pipeline != ftypes::Pipeline::null() {
            ctx.record_corner_pipeline_object_free();
        }
        if self.lit_layout != ftypes::PipelineLayout::null() {
            ctx.record_corner_pipeline_object_free();
        }
        if self.proxy_pipeline != ftypes::Pipeline::null() {
            ctx.record_corner_pipeline_object_free();
        }
        if self.rain_pipeline != ftypes::Pipeline::null() {
            ctx.record_corner_pipeline_object_free();
        }
        if self.proxy_layout != ftypes::PipelineLayout::null() {
            ctx.record_corner_pipeline_object_free();
        }
    }
}

impl PipelineState {
    /// `depth_format` comes from the renderer's single pick (corrective
    /// finding F) so the render pass matches the swapchain's depth
    /// attachments exactly. `demo_scene` is the P3 preference: the
    /// static Stage-2 demonstration scene is uploaded ONLY on the
    /// explicit opt-in — an omitted renderer owns no scene buffers and
    /// the record step's guarded draw skips the static scene.
    pub(crate) fn new(
        ctx: &VulkanContext,
        color_format: vk::Format,
        depth_format: vk::Format,
        demo_scene: DemoScenePreference,
    ) -> Result<PipelineState, RendererError> {
        // Partial-initialization cleanup (corrective finding G): handles
        // start dead; on failure `destroy` releases exactly what exists.
        let mut state = PipelineState {
            render_pass: ftypes::RenderPass::null(),
            lit_pipeline: ftypes::Pipeline::null(),
            lit_layout: ftypes::PipelineLayout::null(),
            proxy_pipeline: ftypes::Pipeline::null(),
            rain_pipeline: ftypes::Pipeline::null(),
            proxy_layout: ftypes::PipelineLayout::null(),
            scene_pipeline: ftypes::Pipeline::null(),
            scene_layout: ftypes::PipelineLayout::null(),
            overlay_pipeline: ftypes::Pipeline::null(),
            overlay_layout: ftypes::PipelineLayout::null(),
            scene_vbo: ftypes::Buffer::null(),
            scene_vbo_memory: ftypes::DeviceMemory::null(),
            scene_ibo: ftypes::Buffer::null(),
            scene_ibo_memory: ftypes::DeviceMemory::null(),
            scene_index_count: 0,
            region_vbo: ftypes::Buffer::null(),
            region_vbo_memory: ftypes::DeviceMemory::null(),
            region_capacity: 0,
            region_slot_bytes: 0,
            region_allocation_epoch: 0,
            region_mapped: core::ptr::null_mut(),
            region_retiring: Vec::new(),
            proxy: None,
            shadows: None,
            sky: None,
            post: None,
            reflection: None,
            shared_depth: None,
            skinned: None,
            shadowed_proxy: None,
        };
        if let Err(error) = state.build(ctx, color_format, depth_format, demo_scene) {
            state.destroy(ctx);
            return Err(error);
        }
        Ok(state)
    }

    fn build(
        &mut self,
        ctx: &VulkanContext,
        color_format: vk::Format,
        depth_format: vk::Format,
        demo_scene: DemoScenePreference,
    ) -> Result<(), RendererError> {
        Self::create_pipelines(ctx, color_format, depth_format, self)?;

        // Scene buffers: upload once through a staging buffer into
        // device-local memory — ONLY on the explicit opt-in (Cycle 3
        // P3): the reusable renderer must not impose the Stage-2
        // demonstration content on a game's scene. `Omitted` leaves
        // the handles null and `scene_index_count` 0, so the record
        // step's guarded draw skips the static scene entirely and the
        // renderer pays no scene-buffer allocation at all.
        if demo_scene == DemoScenePreference::Included {
            let (vertices, indices) = crate::scene::build_scene();
            self.scene_index_count = indices.len() as u32;
            // P5 R3 (A20): the Included scene's VBO and IBO ride ONE
            // pool batch, flushed INLINE — this build's remaining
            // steps (the frames' sync objects) are µs-scale, so no
            // meaningful independent work overlaps the copy; the
            // inline wait is the honest first-milestone shape here.
            // The pool-unavailable arm keeps the per-object helper.
            let mut staging_batch = ctx.begin_staging_batch()?;
            let vertex_bytes = engine_animation::pod::cast_slice(&vertices);
            // L3g seam (design §9 — COLLAPSED at this landing — the
            // L3b truth-up law): resources.rs is migrated AND this
            // module migrated with it — the usage flags, the returned
            // buffer/memory handles, and the state's fields are one
            // currency: the assignments are same-typed handoffs (the
            // era's raw-value round-trips DELETED, not accumulated).
            let (scene_vbo, scene_vbo_memory) = match &mut staging_batch {
                Some(batch) => create_device_local_buffer_staged(
                    batch,
                    ftypes::BufferUsageFlags::VERTEX_BUFFER,
                    vertex_bytes,
                ),
                None => create_device_local_buffer_with_data(
                    ctx,
                    ftypes::BufferUsageFlags::VERTEX_BUFFER,
                    vertex_bytes,
                ),
            }?;
            self.scene_vbo = scene_vbo;
            self.scene_vbo_memory = scene_vbo_memory;
            // L3g seam (design §9 — COLLAPSED at this landing, as the
            // VBO pair above).
            let index_bytes = engine_animation::pod::cast_slice(&indices);
            let (scene_ibo, scene_ibo_memory) = match &mut staging_batch {
                Some(batch) => create_device_local_buffer_staged(
                    batch,
                    ftypes::BufferUsageFlags::INDEX_BUFFER,
                    index_bytes,
                ),
                None => create_device_local_buffer_with_data(
                    ctx,
                    ftypes::BufferUsageFlags::INDEX_BUFFER,
                    index_bytes,
                ),
            }?;
            self.scene_ibo = scene_ibo;
            self.scene_ibo_memory = scene_ibo_memory;
            if let Some(batch) = staging_batch.as_mut() {
                // T16/T03: the flush's TYPED disposition. On
                // `SubmittedUnwaited` the scene VBO/IBO destinations
                // are IN FLIGHT under the ticket (registered with the
                // batch at their creation; the flush moved the
                // registrations to the ticket's quarantine) — this
                // partial state must NOT destroy them: the handles
                // detach here so the construction-failure cleanup's
                // null destroys are no-ops, and the quarantine
                // releases them when the ticket completes.
                match batch.flush(FlushMode::InlineWait) {
                    FlushDisposition::Completed | FlushDisposition::Deferred { .. } => {}
                    FlushDisposition::NotSubmitted(error) => return Err(error),
                    FlushDisposition::SubmittedUnwaited { error, .. } => {
                        self.scene_vbo = ftypes::Buffer::null();
                        self.scene_vbo_memory = ftypes::DeviceMemory::null();
                        self.scene_ibo = ftypes::Buffer::null();
                        self.scene_ibo_memory = ftypes::DeviceMemory::null();
                        return Err(error);
                    }
                }
            }
        }

        // Dynamic region-scene buffer (Stage 4 graphical integration):
        // NOT created here — it is allocated lazily on first use
        // (`ensure_region_capacity`) so the default renderer path
        // (no dynamic region geometry) pays no allocation, mapping, or
        // memory cost (Stage 4 final-verification finding). The pattern
        // itself is the overlay's: persistently mapped, disjoint
        // per-slot regions, fenced-slot writes.
        Ok(())
    }

    /// Allocates the dynamic region-scene buffer on first use (the
    /// overlay's mapped-buffer pattern): persistently mapped host
    /// visible memory with one disjoint region per frame slot.
    /// Called from `render_frame` OUTSIDE command recording whenever
    /// a frame carries region geometry; a no-op once allocated.
    /// Partial-state safe: `destroy` handles the null handles this
    /// leaves on the default path.
    ///
    /// Since P5 §1.3 (A11/R1) the carve is DEMAND-SIZED under the
    /// configured per-slot budget (`cap` — `RenderConfig`'s
    /// `region_capacity`, default the closed form's 36,800; the
    /// literal `8 + 1000` demo arithmetic no longer sizes this
    /// buffer — the A05-coupling closure). `required` is this
    /// frame's world+foreground vertex supply (the frame plan's
    /// `region_demand_vertices`); the first region frame carves
    /// `max(64, first-demand)` vertices (pow2, clamped to the cap),
    /// and a later frame whose supply exceeds the carve (still
    /// under the cap) grows it once. The F-03 clamp/truncation
    /// machinery is UNTOUCHED: the cap is still the boundary, the
    /// counters still count every truncation (growth never masks —
    /// the counter is not cleared), and a supply at or above the cap
    /// carves exactly the cap (byte-identical with the pre-P5
    /// full-carve behavior the overflow gates pin).
    pub(crate) fn ensure_region_capacity(
        &mut self,
        ctx: &VulkanContext,
        step: crate::resource_growth::ArenaStep,
        window: &mut GrowthWindow<'_>,
    ) -> Result<(), RendererError> {
        // R10: the target is the PLAN's (the pure model's per-arena
        // quantum — the reservation-equals-the-sums oracle proves it
        // is exactly the number this ensure computed on its own at
        // the base).
        let target = step.target().unwrap_or(self.region_capacity);
        if self.region_vbo != ftypes::Buffer::null() {
            if target <= self.region_capacity {
                return Ok(());
            }
            // R10: VERSIONED growth — NO device-wide idle on the
            // frame path. The region VBO is one buffer object every
            // slot's draws read through DISJOINT per-slot regions,
            // so the replacement installs as the new CURRENT carve
            // (every frame after the growth records against it —
            // the record path reads the current fields), and the
            // OLD carve RETIRES: retained behind a fresh
            // [`RetirementGate`], each frame slot adopting it at its
            // own Phase-3 fence wait
            // ([`Self::note_slot_fence_waited`]), released at the
            // reap when every slot adopted — "retire the old backing
            // after its last referencing fence", where the
            // referencing fences are the frame slots' own. No
            // content copy: every frame that DRAWS from a slot's
            // region first WROTE it (the fence-before-write
            // discipline) — the overlay growth's own argument.
            //
            // The pressure rule (the model's old+new bound): at most
            // ONE retiring carve at a time. The ramp case (two
            // growths inside one slot cycle) drains EXACTLY the
            // pending carve's unadopted slots' fences through the
            // shared window — the TARGETED, bounded, classified wait
            // — and reaps; a stuck fence surfaces as the typed
            // stuck-fence refusal (never a silent stall, never the
            // device-wide idle).
            self.drain_region_pressure(ctx, window)?;
            let region_capacity = target;
            let region_slot_bytes = region_capacity as ftypes::DeviceSize
                * std::mem::size_of::<SceneVertex>() as ftypes::DeviceSize;
            let region_size = region_slot_bytes * FRAMES_IN_FLIGHT as ftypes::DeviceSize;
            // CA-11 (the growth-handle-loss fix): the replacement
            // pair lives in a SCOPED OWNER from creation to commit —
            // a failure below drops the guard, which destroys the
            // NEW buffer and memory (the old bindings intact). The
            // staging/release events land on the census pair
            // (`arena_replacements`/`arena_replacement_frees`).
            // L3g seam (design §9 — COLLAPSED at this landing, the
            // L3b truth-up law): resources.rs is migrated AND this
            // module migrated with it — the guard's usage-flag face,
            // the committed handles, and the state's fields are one
            // currency (the size rides as the same u64).
            let replacement = ScopedMappedBuffer::create(
                ctx,
                ftypes::BufferUsageFlags::VERTEX_BUFFER,
                region_size,
            )?;
            // The replacement point: the new buffer exists before
            // the old one dies (a failure above leaves the prior
            // state fully intact), and the event is counted. The
            // CA-11 fault knob sits at the same state shape as the
            // pre-R10 growth (the replacement allocated, the old
            // carve still live — the exact leak window the guard
            // closes); the stall it guarded (device_wait_idle) is
            // GONE from this path.
            ctx.check_lifecycle_fault(crate::LifecycleFaultSite::RegionGrowthIdle)?;
            let (region_vbo, region_vbo_memory, region_mapped) = replacement.commit();
            // The old carve RETIRES (retained until every slot
            // adopts — never destroyed here).
            self.region_retiring.push(RetiringRegionCarve {
                buffer: self.region_vbo,
                memory: self.region_vbo_memory,
                mapped: self.region_mapped,
                slot_bytes: self.region_slot_bytes,
                gate: RetirementGate::new(FRAMES_IN_FLIGHT as usize),
            });
            self.region_vbo = region_vbo;
            self.region_vbo_memory = region_vbo_memory;
            self.region_mapped = region_mapped;
            self.region_capacity = region_capacity;
            self.region_slot_bytes = region_slot_bytes;
            // T02 §2.3: the growth commit publishes a new carve
            // identity — mint the fresh epoch.
            self.region_allocation_epoch = ctx.mint_resource_epoch();
            ctx.record_arena_growth();
            return Ok(());
        }
        if target == 0 {
            // No demand and nothing allocated (the replacement path's
            // unallocated shape, or a zero-budget cap): nothing to
            // carve.
            return Ok(());
        }
        self.region_capacity = target;
        self.region_slot_bytes = self.region_capacity as ftypes::DeviceSize
            * std::mem::size_of::<SceneVertex>() as ftypes::DeviceSize;
        let region_size = self.region_slot_bytes * FRAMES_IN_FLIGHT as ftypes::DeviceSize;
        // L3g seam (design §9 — COLLAPSED at this landing, as the
        // replacement path's arm above).
        let (region_vbo, region_vbo_memory, region_mapped) =
            create_mapped_buffer(ctx, ftypes::BufferUsageFlags::VERTEX_BUFFER, region_size)?;
        self.region_vbo = region_vbo;
        self.region_vbo_memory = region_vbo_memory;
        self.region_mapped = region_mapped;
        // T02 §2.3: the initial carve's publication mints its epoch.
        self.region_allocation_epoch = ctx.mint_resource_epoch();
        Ok(())
    }

    /// R10: the versioned region growth's PRESSURE arm — a retiring
    /// carve whose slots have not all adopted (two growths inside
    /// one slot cycle, the demand ramp). The explicit handling: drain
    /// EXACTLY the unadopted slots' fences (the targeted, bounded,
    /// classified wait through the shared window), mark them adopted,
    /// and reap — the install then proceeds against a drained
    /// registry. A stuck fence surfaces typed (the window's refusal);
    /// a still-unready registry after the drain (structurally
    /// unreachable — every unadopted slot was waited) refuses typed
    /// with the numbers: the old+new bound, never a silent stall.
    fn drain_region_pressure(
        &mut self,
        ctx: &VulkanContext,
        window: &mut GrowthWindow<'_>,
    ) -> Result<(), RendererError> {
        let unadopted: Vec<usize> = self
            .region_retiring
            .iter()
            .flat_map(|carve| carve.gate.unadopted_slots())
            .collect();
        if !unadopted.is_empty() {
            window.drain(ctx, &unadopted)?;
            for carve in &mut self.region_retiring {
                // RENDER-15: adopt PER CARVE — the union above is the
                // shared window's WAIT list, never a blanket adoption
                // list; each carve takes exactly its own unadopted
                // slots through the drain's proof (the gate's
                // `adopt_drained`), and the refusal propagates typed
                // instead of an unreachable expect on the growth path.
                carve.gate.adopt_drained(&unadopted).map_err(|refused| {
                    RendererError::Vulkan(format!(
                        "the region pressure adoption refused for slot {} — the \
                         growth window's drain list did not prove it (the D-G8-2 \
                         proof rule)",
                        refused.slot
                    ))
                })?;
            }
            self.reap_region_retired(ctx);
        }
        if let Some(carve) = self.region_retiring.first() {
            return Err(RendererError::Vulkan(format!(
                "the region carve's replacement is bounded to ONE retiring generation \
                 ({} unadopted slot(s), {} bytes per slot old+new — the typed growth \
                 pressure refusal; the outstanding slots' fences did not signal)",
                carve.gate.unadopted_slots().len(),
                carve.slot_bytes + self.region_slot_bytes
            )));
        }
        Ok(())
    }

    /// R10: reaps the region carve's READY retirements (every slot
    /// adopted — the last referencing fence signaled). SAFETY: every
    /// frame slot's fence wait passed since the install, so no
    /// pending submission reads the released backing.
    fn reap_region_retired(&mut self, ctx: &VulkanContext) {
        let mut index = 0;
        while index < self.region_retiring.len() {
            if self.region_retiring[index].gate.ready() {
                let carve = self.region_retiring.remove(index);
                // L3m: the release rides our chain (the wrappers carry
                // the unsafe inside — the SAFETY contract rides as a
                // comment): the backing is this state's own; every
                // referencing submission's fence signaled (the
                // adoption proof).
                if !carve.mapped.is_null() {
                    ctx.ffi_device().unmap_memory(carve.memory);
                }
                ctx.ffi_device().destroy_buffer(carve.buffer);
                ctx.ffi_device().free_memory(carve.memory);
            } else {
                index += 1;
            }
        }
    }

    /// R10: the Phase-3 adoption hook — the frame flow calls this
    /// after `wait_slot_fence(slot)` proved the slot's prior
    /// submission complete: the slot ADOPTS every retiring carve,
    /// and the ready retirements reap (their last referencing fence
    /// signaled). The release is the spec's own destroy semantics
    /// over proven-idle handles; the adoption's proof rule makes the
    /// refusal structurally unreachable (the caller's wait passed),
    /// and RENDER-15 propagates that Result typed anyway — no
    /// unreachable `expect` on the frame path.
    pub(crate) fn note_slot_fence_waited(
        &mut self,
        ctx: &VulkanContext,
        slot: usize,
    ) -> Result<(), RendererError> {
        for carve in &mut self.region_retiring {
            // The caller's proof: this slot's fence WAIT passed.
            carve.gate.adopt(slot, true).map_err(|refused| {
                RendererError::Vulkan(format!(
                    "the region Phase-3 adoption refused for slot {} — the \
                     caller's fence-wait proof rule broke",
                    refused.slot
                ))
            })?;
        }
        self.reap_region_retired(ctx);
        if let Some(proxy) = self.proxy.as_mut() {
            proxy.note_slot_fence_waited(ctx, slot)?;
        }
        Ok(())
    }

    /// Allocates the Cycle 6-E proxy resources on first populated
    /// corner frame (the same lazy discipline as the region buffer:
    /// the unpopulated corner path pays nothing). A no-op once
    /// allocated. Partial-state safe: `destroy` handles the `None`
    /// this leaves on the unpopulated path.
    ///
    /// Since P5 §1.3 (A11/R1) the instance carve is DEMAND-SIZED
    /// under the configured cap (`cap` — `RenderConfig`'s
    /// `instance_capacity`, default MAX_INSTANCES): the first
    /// populated frame carves `max(64, first-demand)` instances
    /// (pow2, clamped to the cap) — the repack's typed refusal at
    /// the CAP is unchanged, and the carve grows toward it on
    /// demand.
    pub(crate) fn ensure_proxy_resources(
        &mut self,
        ctx: &VulkanContext,
        step: crate::resource_growth::ArenaStep,
        window: &mut GrowthWindow<'_>,
    ) -> Result<(), RendererError> {
        let existing = self.proxy.as_ref().map_or(0, |state| state.capacity());
        // R10: the target is the PLAN's (over the FLOORED demand —
        // the ladder floors it before planning, so the quantum is
        // the same one this ensure computed on its own at the base);
        // the creation floor is this ensure's own (see below).
        let target = step.target().unwrap_or(existing);
        // The creation floor is 1 instance (96 B): a degenerate
        // zero-cap config still refuses every non-empty population
        // at the CAP (the typed boundary) while an EMPTY population
        // keeps a live buffer for the instance-rate vertex binding —
        // a zero-sized VkBuffer is spec-invalid, never created.
        // (CA-12: the cap entered the plan's quantum construction-
        // VALIDATED — the same number the CPU repack refuses above,
        // no re-narrowing.)
        match &mut self.proxy {
            // R10: the instance carve's growth is VERSIONED like the
            // region carve's (no device-wide idle; the retiring
            // generation adopts per slot at Phase 3) — the window is
            // its pressure arm's drain.
            Some(state) => state.ensure_capacity(ctx, target, window)?,
            None => {
                self.proxy = Some(proxy_draw::ProxyResources::new(ctx, target.max(1))?);
            }
        }
        Ok(())
    }

    /// Ensures the skinned family on the first populated frame (the
    /// same lazy discipline: the unpopulated path pays nothing — its
    /// allocation pins are untouched). TWO halves since the Era-2
    /// ownership transfer: the PASS-INDEPENDENT resources (pose
    /// storage, pool, sets, layout) are ensured ON THE CONTEXT —
    /// once ever, inherited by every pipeline generation — and only
    /// the PASS-BOUND pipelines (this state's main-pass skinned
    /// pipeline, rendering inside THIS state's render pass) are
    /// built here, once per state. A pipeline replacement therefore
    /// re-runs this ensure against the inherited retained state and
    /// rebuilds ONLY the pipelines (the flat replacement tuple).
    ///
    /// Since P5 §1.3 (A11/R1) the pose carve is DEMAND-SIZED under
    /// the configured cap through the CONTEXT's ensure (the
    /// device-lifetime tier), and — because this state's
    /// SHADOWED-POPULATED family keeps its own binding-5 sets
    /// against the retained pose buffer — a growth leaves them
    /// stale until the re-ensure below rewrites them (the
    /// staleness token is the buffer handle; the shadowed family's
    /// own ladder step re-checks it too).
    pub(crate) fn ensure_skinned_resources(
        &mut self,
        ctx: &mut VulkanContext,
        pose_cap: u32,
        required_blocks: u32,
        step: crate::resource_growth::ArenaStep,
        window: &mut GrowthWindow<'_>,
    ) -> Result<(), RendererError> {
        ctx.ensure_skinned_retained(required_blocks, pose_cap, step, window)?;
        if let Some(shadowed) = &mut self.shadowed_proxy {
            let retained = ctx.skinned_retained.as_ref().expect(
                "the retained ensure above makes a missing retained \
                 state unreachable",
            );
            shadowed.ensure_pose_binding(ctx, retained)?;
        }
        if self.skinned.is_none() {
            let retained = ctx.skinned_retained.as_ref().expect(
                "the retained ensure above makes a missing retained \
                 state unreachable",
            );
            // L3o (the L3m record's designated collapse — skinned_draw's
            // own migration): the pass-bound family's construction face
            // is the ffi transcription's now; this same-typed handoff
            // replaces the era's conversion.
            self.skinned = Some(skinned_draw::SkinnedProxyResources::new(
                ctx,
                retained,
                self.render_pass,
            )?);
        }
        Ok(())
    }

    /// Allocates the Cycle 6-F shadow state on the first shadowed
    /// corner frame (the same lazy discipline: the unshadowed corner
    /// path pays nothing — its allocation pins are untouched). The
    /// shadowed lit pipeline renders inside THIS state's render pass,
    /// so the ensure carries it; a no-op once allocated.
    pub(crate) fn ensure_shadow_resources(
        &mut self,
        ctx: &VulkanContext,
    ) -> Result<(), RendererError> {
        if self.shadows.is_some() {
            return Ok(());
        }
        let corner = ctx
            .corner
            .as_ref()
            .ok_or_else(|| RendererError::Vulkan("shadows require an attached scene".into()))?;
        // L3n (the L3m record's designated collapse — shadow_draw's
        // own migration): the shadow state's construction face is the
        // ffi transcription's now — a same-typed handoff (the era's
        // same-bits conversion DELETED, not accumulated — the L3b
        // truth-up law). This state remains the shadow resources' ONE
        // owner (unchanged).
        self.shadows = Some(shadow_draw::ShadowResources::new(
            ctx,
            self.render_pass,
            corner,
        )?);
        Ok(())
    }

    /// Allocates the shadowed-populated proxy state on the first
    /// shadowed populated corner frame (one level deeper than the
    /// skinned state — the indirect-command precedent: the
    /// unshadowed populated path pays nothing for a mechanism it
    /// never draws through). The state needs shadows, the context's
    /// RETAINED skinned state (the pose buffer its sets bind), AND
    /// a corner — a no-op once allocated.
    ///
    /// Since P5 §1.3 (A11/R1) the existing-state arm re-ensures the
    /// family's binding-5 sets against the retained pose buffer's
    /// CURRENT handle: a pose-carve growth re-created that buffer,
    /// and this family's sets (per-generation, unlike the retained's
    /// own) would otherwise point at a destroyed buffer.
    pub(crate) fn ensure_shadowed_proxy_resources(
        &mut self,
        ctx: &VulkanContext,
    ) -> Result<(), RendererError> {
        if let Some(shadowed) = &mut self.shadowed_proxy {
            // The frame flow's ensure order (skinned before the
            // shadowed-populated gate) makes the retained state's
            // existence unreachable to miss here.
            let retained = ctx.skinned_retained.as_ref().expect(
                "the skinned ensure discipline makes a missing retained \
                 state unreachable on a shadowed populated frame",
            );
            return shadowed.ensure_pose_binding(ctx, retained);
        }
        let corner = ctx.corner.as_ref().ok_or_else(|| {
            RendererError::Vulkan("shadowed proxy requires an attached scene".into())
        })?;
        let shadows = self.shadows.as_ref().ok_or_else(|| {
            RendererError::Vulkan(
                "shadowed proxy needs shadows (ensure_shadow_resources first)".into(),
            )
        })?;
        // The pose buffer comes from the CONTEXT's retained skinned
        // state — the frame flow's ensure order (skinned before the
        // shadowed-populated gate) makes its absence unreachable on
        // a shadowed populated frame.
        let retained = ctx.skinned_retained.as_ref().expect(
            "the skinned ensure discipline makes a missing retained \
             state unreachable on a shadowed populated frame",
        );
        // L3o (the L3m record's designated collapse — skinned_draw's
        // own migration): the shadowed-populated family's construction
        // face is the ffi transcription's now; direct handoff.
        self.shadowed_proxy = Some(skinned_draw::ShadowedProxyResources::new(
            ctx,
            shadows,
            retained,
            corner,
            self.render_pass,
        )?);
        Ok(())
    }

    /// Allocates the Era-1 sky state on the first sky frame (the
    /// same lazy discipline: the skyless path pays nothing — its
    /// allocation pins are untouched). The sky pipeline renders
    /// inside THIS state's render pass, so the ensure carries it; a
    /// no-op once allocated.
    pub(crate) fn ensure_sky_resources(
        &mut self,
        ctx: &VulkanContext,
    ) -> Result<(), RendererError> {
        if self.sky.is_some() {
            return Ok(());
        }
        // L3b seam (design §9 — COLLAPSED at this landing — the L3b
        // truth-up law): sky_draw is migrated AND this module migrated
        // with it — the render pass is this module's currency AND
        // sky_draw's consumption face: a same-typed handoff (the
        // era's raw-value conversion DELETED, not accumulated). This
        // state remains sky resources' ONE owner (unchanged).
        self.sky = Some(sky_draw::SkyResources::new(ctx, self.render_pass)?);
        Ok(())
    }

    /// Allocates the Era-1 post state on the first post frame (the
    /// same lazy discipline: the postless path pays nothing — its
    /// allocation pins are untouched, and a postless frame's bytes
    /// are identical to the pre-package renderer's). The state's
    /// extent-bound targets are NOT built here (they need the
    /// live swapchain's extent and views — the frame flow ensures
    /// them after the acquire); a no-op once allocated.
    ///
    /// L3m (the L3l-3 record's designated point — this module's own
    /// migration): the format/depth faces flipped to the ffi
    /// transcription's currency — the swapchain state's format edges
    /// (frame.rs's migration flipped those fields) are same-typed
    /// handoffs now; post_draw's construction face stays vk-typed
    /// (design §8's LAST band — its own migration owns that flip)
    /// and the same-bits conversion happens at the PostResources::new
    /// edge below (named, value-identical).
    pub(crate) fn ensure_post_resources(
        &mut self,
        ctx: &VulkanContext,
        swapchain_format: ftypes::Format,
        depth_format: ftypes::Format,
    ) -> Result<(), RendererError> {
        if self.post.is_some() {
            return Ok(());
        }
        if ctx.corner.is_none() {
            return Err(RendererError::Vulkan(
                "the post chain requires an attached scene".into(),
            ));
        }
        // L3m named edges (the final band's construction face): post_draw
        // takes vk-typed formats + layouts; this module's faces are the
        // ffi transcription's now — the same-bits conversions happen at
        // THESE edges (value-identical).
        self.post = Some(post_draw::PostResources::new(
            ctx,
            vk::Format::from_raw(swapchain_format.as_raw()),
            vk::Format::from_raw(depth_format.as_raw()),
            vk::PipelineLayout::from_raw(self.lit_layout.as_raw()),
            vk::PipelineLayout::from_raw(self.proxy_layout.as_raw()),
        )?);
        Ok(())
    }

    /// Allocates the Era-1 wet-ground reflection state on the first
    /// wet frame (the same lazy discipline: the dry path pays
    /// nothing and stays byte-identical). The reflection pass rides
    /// the POST STATE'S HDR RENDER PASS — a wet renderer always
    /// carries the post state (the pass object), whether or not
    /// the post chain itself runs.
    pub(crate) fn ensure_reflection_resources(
        &mut self,
        ctx: &VulkanContext,
    ) -> Result<(), RendererError> {
        if self.reflection.is_some() {
            return Ok(());
        }
        let corner = ctx.corner.as_ref().ok_or_else(|| {
            RendererError::Vulkan("the wet reflection requires an attached scene".into())
        })?;
        let post = self.post.as_ref().ok_or_else(|| {
            RendererError::Vulkan(
                "the wet reflection requires the post state's HDR render pass".into(),
            )
        })?;
        // L3m named edge: reflection_draw's construction face stays
        // vk-typed (design §8's LAST band — its own migration owns the
        // flip; the HDR pass rides post_draw's vk face already); this
        // module's render pass is the ffi transcription's now — the
        // same-bits conversion happens at THIS edge (value-identical).
        self.reflection = Some(reflection_draw::ReflectionResources::new(
            ctx,
            corner,
            post.hdr_render_pass(),
            vk::RenderPass::from_raw(self.render_pass.as_raw()),
        )?);
        Ok(())
    }

    /// Ensures every state the CURRENT frame's active layers need,
    /// against the live swapchain generation — idempotent (each
    /// ensure_* is an existence check), called BEFORE the recreation
    /// decision (so the replacement knows which lazy states to
    /// replicate — the finding-A discipline) and AGAIN after any
    /// recreation (so the generation that draws carries every active
    /// variant — review finding 6: the replacement replicates only
    /// proxy/indirect/shadow/post, never sky, reflection, or the HDR
    /// variants).
    ///
    /// THE S3 CONSUMER (P4 D2 §4.2): the uses this dispatcher derives
    /// arrive as the frame's EXPLICIT declaration — the
    /// [`FramePlan`] built once per frame at the top of
    /// `render_frame` — instead of being re-derived from the
    /// positional `Option` parameters at each of the THREE call
    /// sites (`prepare_frame`'s pre-recreation ensure, the
    /// `Recreated` arm's re-run, and `prepare_after_recreation`). The
    /// boolean ladder below is unchanged condition-for-condition
    /// (each `uses` bit IS the former `Option` check — the
    /// equivalence is pinned by `frame_plan`'s unit test); only the
    /// derivation moved. The layered family-growth conditions
    /// (`shadowed && proxy`, `post && proxy`, …) are now written
    /// once against the plan's bits.
    pub(super) fn ensure_frame_targets_and_resources(
        &mut self,
        ctx: &mut VulkanContext,
        swapchain: &SwapchainState,
        slot: usize,
        plan: &FramePlan,
        policy: FramePolicy,
        slot_fences: &[ftypes::Fence],
    ) -> Result<(), RendererError> {
        let uses = &plan.uses;
        // R10 (the audit's first change item): growth is planned ONCE
        // for all three affected arenas — the pure
        // [`plan_frame_arenas`] over (current carves, this frame's
        // demand counts, the configured caps). The per-arena targets
        // are EXACTLY each arena's own quantum (the model's
        // reservation-equals-the-sums oracle), so nothing per arena
        // moves; what changes is the COORDINATION: every growth site
        // in this ladder shares ONE [`GrowthWindow`] — the region and
        // instance tiers grow VERSIONED (zero drains on the frame
        // path), the pose tier's set-rewrite drains the frame slots'
        // fences through the same window (once per frame, shared),
        // and the base's per-arena device-wide idles are gone.
        let growth_plan = plan_frame_arenas(
            FrameArenaCarves {
                region_vertices: self.region_capacity,
                instances: self
                    .proxy
                    .as_ref()
                    .map_or(0, proxy_draw::ProxyResources::capacity),
                pose_blocks: ctx.skinned_retained.as_ref().map_or(0, |retained| {
                    skinned_draw::SkinnedRetained::blocks_capacity(retained)
                }),
            },
            FrameArenaDemands {
                region_vertices: plan.region_demand_vertices,
                // The instance quantum's own floor (the ensure's
                // historical `required.max(1)` — an empty population
                // keeps a live buffer for the instance-rate binding):
                // floored BEFORE planning so the plan's step is the
                // same quantum the ensure computed on its own.
                instances: plan.instance_demand.max(1),
                pose_blocks: plan.pose_demand_blocks,
            },
            FrameArenaCaps {
                region_vertices: policy.region_capacity,
                instances: policy.instance_capacity,
                pose_blocks: policy.pose_capacity,
            },
        );
        let mut window = GrowthWindow::new(slot_fences);
        // Lazy region-scene buffer (Stage 4 final-verification finding):
        // allocated on first use only, outside command recording — the
        // default renderer path (no dynamic region geometry) pays no
        // allocation, mapping, or memory cost. P5 §1.3: the carve is
        // sized by THIS frame's demand (the plan's count) under the
        // configured per-slot budget (the policy's cap).
        if uses.region_layers {
            self.ensure_region_capacity(ctx, growth_plan.region, &mut window)?;
        }

        // The 6-E lazy proxy resources (the same discipline): created at
        // the first populated frame only, outside command recording —
        // the unpopulated corner path pays nothing. Structural invariant:
        // a proxy upload implies corner resources (the safe layer's
        // scene-preference gate), hence `ctx.corner` in the pattern.
        // P5 §1.3: the instance and pose carves size by this frame's
        // demand under the configured caps. The 6-E2 indirect command
        // state is one level lazier still: created at the first
        // INDIRECT-mode populated frame only, so the direct instanced
        // path's allocation pins (the 6-E gates) pay nothing for the
        // mechanism they never touch.
        if uses.populated && ctx.corner.is_some() {
            self.ensure_proxy_resources(ctx, growth_plan.instances, &mut window)?;
            // The Era-2 companion: the npc kind ALWAYS skins (the
            // pose storage + the skinned pipeline exist from the
            // first populated frame; the vehicle kind's plain path
            // never reads them). One level deeper: the HDR variant
            // waits for a populated POST frame (the family-growth
            // block below).
            self.ensure_skinned_resources(
                ctx,
                policy.pose_capacity,
                plan.pose_demand_blocks,
                growth_plan.pose_blocks,
                &mut window,
            )?;
            if uses.indirect
                && let Some(proxy_state) = self.proxy.as_mut()
            {
                proxy_state.ensure_indirect(ctx)?;
            }
        }

        // The 6-F lazy shadow state (the same discipline): created at
        // the first shadowed frame only, outside command recording — the
        // unshadowed corner path pays nothing. Structural invariant: a
        // shadowed frame implies corner resources (the safe layer's
        // scene-preference gate), which the ensure itself re-checks.
        if uses.shadow_depth {
            self.ensure_shadow_resources(ctx)?;
        }
        // The shadowed-populated proxy state: one level deeper than the
        // skinned state (the indirect-command precedent). The frame
        // flow's ensure discipline guarantees shadows AND skinned exist
        // before the shadowed populated path is reached (shadows and
        // skinned are ensured above, so this is safe).
        if uses.shadow_depth && uses.populated && self.skinned.is_some() {
            self.ensure_shadowed_proxy_resources(ctx)?;
        }

        // The Era-1 lazy sky state (the same discipline): created at the
        // first sky frame only, outside command recording — the skyless
        // path pays nothing, and a pipeline replacement re-ensures an
        // identical set at the next sky frame (the 6-F finding-A shape).
        if uses.sky {
            self.ensure_sky_resources(ctx)?;
        }

        // The Era-1 lazy post state (the same discipline): created at
        // the first post frame only, outside command recording — the
        // postless path pays nothing and stays byte-identical. The
        // family pipelines that depend on LAZY states (the shadowed
        // and sky HDR variants) are ensured in the same order the
        // frame flow ensures their states (shadows, then sky, then
        // post — so the layouts exist by the time the variant
        // pipelines bind them).
        if uses.post {
            // L3l (the L3f-1 row's consumer edge — frame.rs's migration):
            // the swapchain state's format/depth_format fields are the
            // ffi transcription's now. L3m (this module's own migration
            // — the L3l-3 record's designated point):
            // `ensure_post_resources`'s format faces flipped with them —
            // the arguments are same-typed handoffs now (the era's
            // same-bits conversions DELETED, not accumulated; the
            // method's conversion to post_draw's vk construction face
            // is named at that edge).
            self.ensure_post_resources(ctx, swapchain.format, swapchain.depth_format)?;
            if uses.shadow_depth
                && let (Some(post_state), Some(shadow_state)) = (&mut self.post, &self.shadows)
            {
                // L3n named edge: the shadow state's layout face is the
                // ffi transcription's now (its own migration);
                // post_draw's construction face stays vk-typed (design
                // §8's LAST band — its own migration owns the flip) —
                // the same-bits conversion happens at THIS edge
                // (value-identical; the L3m ensure_post_resources
                // sibling's exact form).
                let layout = shadow_state.shadowed(slot).1;
                post_state
                    .ensure_shadowed_hdr(ctx, vk::PipelineLayout::from_raw(layout.as_raw()))?;
            }
            // The Era-2 companion: a populated POST frame needs the
            // skinned state's HDR pipeline variant (the post chain's
            // scene pass renders the proxies into the HDR target —
            // the same family-growth shape as the shadowed HDR
            // variant above; the skinned state itself was ensured
            // with the populated frame above).
            if uses.populated
                && let (Some(post_state), Some(skinned_state)) = (&mut self.post, &mut self.skinned)
            {
                let retained = ctx.skinned_retained.as_ref().expect(
                    "the skinned ensure discipline makes a populated frame's \
                     missing retained state unreachable",
                );
                // L3o: this module's skinned HDR face is ffi-typed now.
                // post_draw's HDR render-pass handle remains vk-typed by
                // design §8's LAST-band hold, so the named consumer edge
                // converts into ftypes at this call.
                let hdr_render_pass =
                    ftypes::RenderPass::from_raw(post_state.hdr_render_pass().as_raw());
                skinned_state.ensure_hdr(ctx, retained, hdr_render_pass)?;
            }
            // The Era-2 package C companion: a populated POST frame
            // needs the rain kind's HDR pipeline variant (the HDR
            // scene pass draws rain through the unlit blended
            // pipeline against the HDR attachments — the same
            // family-growth shape as the skinned HDR variant above;
            // the rain kind itself needs no state beyond the proxy
            // family, so this ensure is only the pass-bound
            // pipeline). Per-frame idempotent, so the
            // pipeline-replacement path re-ensures against the new
            // pass exactly like the skinned HDR variant (the
            // finding-A discipline: the replacement replicates the
            // base states, the variants re-ensure lazily).
            if uses.populated
                && let Some(post_state) = &mut self.post
            {
                // L3m named edge: post_draw's ensure_rain_hdr construction
                // face stays vk-typed (design §8's LAST band); this
                // module's layout is the ffi transcription's now — the
                // same-bits conversion happens at THIS edge
                // (value-identical).
                let proxy_layout = vk::PipelineLayout::from_raw(self.proxy_layout.as_raw());
                post_state.ensure_rain_hdr(ctx, proxy_layout)?;
            }
            // The Era-2 companion's shadowed half: a populated SHADOWED
            // POST frame needs the shadowed-populated state's HDR pipeline
            // variants (the HDR scene pass's shadowed arm draws the proxies
            // through them — the same family-growth shape as the skinned
            // ensure above; the shadowed-proxy state itself was ensured with
            // the shadowed populated frame, before this block). Per-frame
            // idempotent, so the pipeline-replacement path re-ensures against
            // the new pass exactly like the skinned HDR variant (the finding-A
            // discipline: the replacement replicates the base states, the
            // variants re-ensure lazily).
            if uses.populated
                && uses.shadow_depth
                && let (Some(post_state), Some(shadowed_proxy_state)) =
                    (&mut self.post, &mut self.shadowed_proxy)
            {
                let retained = ctx.skinned_retained.as_ref().expect(
                    "the skinned ensure discipline makes a populated frame's \
                     missing retained state unreachable",
                );
                // L3o: this module's shadowed HDR face is ffi-typed now.
                // post_draw's HDR render-pass handle remains vk-typed by
                // design §8's LAST-band hold, so the named consumer edge
                // converts into ftypes at this call.
                let hdr_render_pass =
                    ftypes::RenderPass::from_raw(post_state.hdr_render_pass().as_raw());
                shadowed_proxy_state.ensure_hdr(ctx, retained, hdr_render_pass)?;
            }
            if uses.sky
                && let (Some(post_state), Some(sky_state)) = (&mut self.post, &self.sky)
            {
                // L3b seam (design §9 — HELD, named: the L3b-4 record's
                // ensure_sky_hdr PARAMETER half): sky_draw's
                // set_and_layout hands back its ffi-typed layout (that
                // module migrated at L3b — this side collapsed at L3m
                // above); post_draw.rs is UN-migrated — its ensure_sky_hdr
                // takes the ash-typed layout face (design §8's LAST band
                // owns that flip). The raw-value conversion stays at THIS
                // edge until post_draw's own landing.
                let layout = sky_state.set_and_layout().1;
                post_state.ensure_sky_hdr(ctx, vk::PipelineLayout::from_raw(layout.as_raw()))?;
            }
        }

        // The Era-1 lazy wet-reflection state (the same discipline): a
        // wet renderer always carries the post state (the reflection
        // pass rides its HDR render pass object) — ensured ABOVE the
        // post chain's own ensure so the pass exists; the chain itself
        // stays optional.
        if uses.wet {
            // L3l/L3m (as the post arm above): the swapchain state's
            // format/depth_format fields are the ffi transcription's
            // and `ensure_post_resources` flipped with them — the
            // arguments are same-typed handoffs now (the era's
            // conversions DELETED, not accumulated).
            self.ensure_post_resources(ctx, swapchain.format, swapchain.depth_format)?;
            self.ensure_reflection_resources(ctx)?;
        }

        Ok(())
    }

    /// Builds the render pass + pipelines for a (possibly new) swapchain
    /// format into `out`. Handles are assigned as they are created
    /// (corrective finding G): a mid-build failure leaves them owned by
    /// the caller's partial state, whose `destroy` releases them.
    fn create_pipelines(
        ctx: &VulkanContext,
        color_format: vk::Format,
        depth_format: vk::Format,
        out: &mut PipelineState,
    ) -> Result<(), RendererError> {
        // Shader modules are consumed by the pipelines; tracked so they
        // are destroyed exactly once whether the build succeeds or fails.
        let mut modules: Vec<ftypes::ShaderModule> = Vec::new();
        let result = Self::assemble_pipelines(ctx, color_format, depth_format, out, &mut modules);
        // The modules were consumed by the pipeline creations inside
        // (Vulkan allows destroying a shader module once every pipeline
        // referencing it is created); each is destroyed exactly once —
        // the vec drains here (L3m: through our chain — resources.rs
        // returned them in this currency already; no round-trip), and
        // the failure arm's partial state owns its created pipeline
        // objects separately (finding G's discipline).
        for module in modules.drain(..) {
            ctx.ffi_device().destroy_shader_module(module);
        }
        result
    }

    fn assemble_pipelines(
        ctx: &VulkanContext,
        color_format: vk::Format,
        depth_format: vk::Format,
        out: &mut PipelineState,
        modules: &mut Vec<ftypes::ShaderModule>,
    ) -> Result<(), RendererError> {
        // L3m — the module head (the L3l-3 creation-input precedent):
        // PipelineState::new's format faces HOLD their vk currency — the
        // config's construction-time pick (renderer.rs) and the
        // swapchain's recreate path each hold their own upstream faces
        // (the type-literal residue's owners — final landing). This
        // module's bodies are the ffi transcription's currency now; the
        // conversion happens ONCE here, named (value-identical — the
        // same registry bits).
        let color_format = ftypes::Format::from_raw(color_format.as_raw());
        let depth_format = ftypes::Format::from_raw(depth_format.as_raw());
        // The attachment descriptions are MANUAL (the L2b standing
        // law — the fields the ash-era builder chained are stated
        // explicitly; the un-statted stencil ops keep the Default the
        // era's zero-fill left for the color attachment).
        let color_attachment = ftypes::AttachmentDescription {
            format: color_format,
            samples: ftypes::SampleCountFlags::TYPE_1,
            load_op: ftypes::AttachmentLoadOp::CLEAR,
            store_op: ftypes::AttachmentStoreOp::STORE,
            initial_layout: ftypes::ImageLayout::UNDEFINED,
            final_layout: ftypes::ImageLayout::PRESENT_SRC_KHR,
            ..Default::default()
        };
        // The depth attachment's stencil ops are DONT_CARE for the
        // same reason post_draw.rs and shadow_draw.rs state
        // (corrective finding 4): no pipeline in this renderer
        // performs stencil operations — the attachment is depth
        // testing only. Explicit rather than defaulted: the
        // transcription's zero-fill leaves stencil_load_op = 0 (LOAD),
        // which the validation layer rejects for a stencil-capable
        // format (the D24 fallback) with an UNDEFINED initialLayout —
        // VUID-VkAttachmentDescription-format-06700 (the forced-D24
        // post-lifecycle gate caught exactly this: the pass was silent
        // on D32 only because D32_SFLOAT has no stencil aspect).
        let depth_attachment = ftypes::AttachmentDescription {
            format: depth_format,
            samples: ftypes::SampleCountFlags::TYPE_1,
            load_op: ftypes::AttachmentLoadOp::CLEAR,
            store_op: ftypes::AttachmentStoreOp::DONT_CARE,
            stencil_load_op: ftypes::AttachmentLoadOp::DONT_CARE,
            stencil_store_op: ftypes::AttachmentStoreOp::DONT_CARE,
            initial_layout: ftypes::ImageLayout::UNDEFINED,
            final_layout: ftypes::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            ..Default::default()
        };
        let attachments = [color_attachment, depth_attachment];
        let color_reference = ftypes::AttachmentReference {
            attachment: 0,
            layout: ftypes::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        };
        let depth_reference = ftypes::AttachmentReference {
            attachment: 1,
            layout: ftypes::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let color_references = [color_reference];
        // The count/pointer-pair law (the ash-era builder derived the
        // count from the slice's len() invisibly — stated instead):
        // color_attachment_count IS the same slice p_color_attachments
        // rides.
        let subpass = ftypes::SubpassDescription {
            pipeline_bind_point: ftypes::PipelineBindPoint::GRAPHICS,
            color_attachment_count: color_references.len() as u32,
            p_color_attachments: color_references.as_ptr(),
            p_depth_stencil_attachment: &depth_reference,
            ..Default::default()
        };
        let dependency = ftypes::SubpassDependency {
            src_subpass: ftypes::SUBPASS_EXTERNAL,
            dst_subpass: 0,
            src_stage_mask: ftypes::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | ftypes::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
            src_access_mask: ftypes::AccessFlags::empty(),
            dst_stage_mask: ftypes::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | ftypes::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
            dst_access_mask: ftypes::AccessFlags::COLOR_ATTACHMENT_WRITE
                | ftypes::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            ..Default::default()
        };
        let subpasses = [subpass];
        let dependencies = [dependency];
        // The render pass's create-info is MANUAL (the L2b standing
        // law): the THREE count/pointer pairs are each stated from the
        // same slice its pointer rides (the ash-era builder's
        // count-derivation is stated instead of implied).
        let render_pass_info = ftypes::RenderPassCreateInfo {
            attachment_count: attachments.len() as u32,
            p_attachments: attachments.as_ptr(),
            subpass_count: subpasses.len() as u32,
            p_subpasses: subpasses.as_ptr(),
            dependency_count: dependencies.len() as u32,
            p_dependencies: dependencies.as_ptr(),
            ..Default::default()
        };
        // L3m: the create rides our chain (the wrapper carries the
        // unsafe inside — the create-info's arrays are stack locals
        // alive for the call); the fresh pass is `out`'s own from
        // creation (the partial state's finding-G discipline:
        // `destroy` releases exactly what exists). The error rides the
        // seam-9 choke (the vk::Result normalization — the error
        // surface's own migration is the final landing's).
        out.render_pass = ctx
            .ffi_device()
            .create_render_pass(&render_pass_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "create_render_pass")
            })?;

        let scene_vert = include_bytes!(concat!(env!("OUT_DIR"), "/scene.vert.spv"));
        let scene_frag = include_bytes!(concat!(env!("OUT_DIR"), "/scene.frag.spv"));
        let atlas_spv = include_bytes!(concat!(env!("OUT_DIR"), "/overlay_atlas.spv"));

        // L3g seam (design §9 — COLLAPSED at this landing, the L3b
        // truth-up law — all FOUR module sites): resources.rs is
        // migrated AND this module migrated with it — the returned
        // module is this module's currency AND the stages' consumption
        // face (the era's raw round-trips DELETED, not accumulated;
        // the module-drain + stage reads ride the same value).
        let scene_vert_module = create_shader_module(ctx, scene_vert)?;
        modules.push(scene_vert_module);
        let scene_frag_module = create_shader_module(ctx, scene_frag)?;
        modules.push(scene_frag_module);
        let overlay_vert_module = create_shader_module(ctx, atlas_spv)?;
        modules.push(overlay_vert_module);
        let overlay_frag_module = create_shader_module(ctx, atlas_spv)?;
        modules.push(overlay_frag_module);

        let push_range = ftypes::PushConstantRange {
            stage_flags: ftypes::ShaderStageFlags::VERTEX,
            offset: 0,
            size: 64,
        };
        let push_ranges = [push_range];
        // The count/pointer-pair law: push_constant_range_count IS the
        // same slice p_push_constant_ranges rides.
        let scene_layout_info = ftypes::PipelineLayoutCreateInfo {
            push_constant_range_count: push_ranges.len() as u32,
            p_push_constant_ranges: push_ranges.as_ptr(),
            ..Default::default()
        };
        out.scene_layout = ctx
            .ffi_device()
            .create_pipeline_layout(&scene_layout_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "scene layout")
            })?;
        // L3j seam (design §9 — COLLAPSED at this landing — the L3b
        // truth-up law): the foundation's layout face is the ffi
        // transcription's currency (descriptors.rs migrated at L3j)
        // and this module's own now — the set-layouts slice is a
        // same-typed handoff (the era's raw round-trip DELETED).
        let layouts = [ctx.descriptors.layout];
        // The count/pointer-pair law: set_layout_count IS the same
        // slice p_set_layouts rides. The set layout referenced is the
        // context's own live descriptor foundation (it outlives every
        // pipeline state — the manifest's Ownership invariant); the
        // created layout is `out`'s own.
        let overlay_layout_info = ftypes::PipelineLayoutCreateInfo {
            set_layout_count: layouts.len() as u32,
            p_set_layouts: layouts.as_ptr(),
            ..Default::default()
        };
        out.overlay_layout = ctx
            .ffi_device()
            .create_pipeline_layout(&overlay_layout_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "overlay layout")
            })?;

        let scene_binding = ftypes::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<SceneVertex>() as u32,
            input_rate: ftypes::VertexInputRate::VERTEX,
        };
        let scene_attributes = [
            ftypes::VertexInputAttributeDescription {
                binding: 0,
                location: 0,
                format: ftypes::Format::R32G32B32_SFLOAT,
                offset: 0,
            },
            ftypes::VertexInputAttributeDescription {
                binding: 0,
                location: 1,
                format: ftypes::Format::R32G32B32_SFLOAT,
                offset: 12,
            },
        ];
        let overlay_binding = ftypes::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<OverlayVertex>() as u32,
            input_rate: ftypes::VertexInputRate::VERTEX,
        };
        let overlay_attributes = [
            ftypes::VertexInputAttributeDescription {
                binding: 0,
                location: 0,
                format: ftypes::Format::R32G32_SFLOAT,
                offset: 0,
            },
            ftypes::VertexInputAttributeDescription {
                binding: 0,
                location: 1,
                format: ftypes::Format::R32G32B32A32_SFLOAT,
                offset: 8,
            },
            ftypes::VertexInputAttributeDescription {
                binding: 0,
                location: 2,
                format: ftypes::Format::R32G32_SFLOAT,
                offset: std::mem::offset_of!(OverlayVertex, uv) as u32,
            },
        ];

        // The viewport/scissor ride the DYNAMIC states — the counts
        // state what the ash-era builder stated (its scalar setters
        // left the pointers null; the bytes are reproduced exactly;
        // the smoke-proven sky form the audits pin).
        let viewport_state = ftypes::PipelineViewportStateCreateInfo {
            viewport_count: 1,
            scissor_count: 1,
            ..Default::default()
        };
        // The orientation corrective (A5 — the winding audit): with
        // `perspective()` no longer negating Y, exactly ONE Y flip
        // remains on every geometry chain — the shader-boundary
        // conversion — so every triangle's screen-space winding is
        // REVERSED relative to the old double-flip chain, and BOTH
        // pipelines treat CLOCKWISE framebuffer winding as
        // front-facing. The overlay's glyph quads face the SAME
        // direction as the scene geometry (both authored for the
        // y-up, pre-flip convention): under the old shared
        // COUNTER_CLOCKWISE state they were BACK-facing and CULLED —
        // measured on the software ICD (0 glyph pixels with
        // COUNTER_CLOCKWISE, correct top-left glyphs with the facing
        // corrected) — no earlier test ever asserted overlay pixels,
        // so the glyphs had never actually rendered. Both pipelines
        // still cull BACK faces.
        let scene_rasterizer = ftypes::PipelineRasterizationStateCreateInfo {
            polygon_mode: ftypes::PolygonMode::FILL,
            cull_mode: ftypes::CullModeFlags::BACK,
            front_face: ftypes::FrontFace::CLOCKWISE,
            line_width: 1.0,
            ..Default::default()
        };
        let overlay_rasterizer = ftypes::PipelineRasterizationStateCreateInfo {
            polygon_mode: ftypes::PolygonMode::FILL,
            cull_mode: ftypes::CullModeFlags::BACK,
            front_face: ftypes::FrontFace::CLOCKWISE,
            line_width: 1.0,
            ..Default::default()
        };
        let multisampling = ftypes::PipelineMultisampleStateCreateInfo {
            rasterization_samples: ftypes::SampleCountFlags::TYPE_1,
            ..Default::default()
        };
        let dynamic_states = [
            ftypes::DynamicState::VIEWPORT,
            ftypes::DynamicState::SCISSOR,
        ];
        // The count/pointer-pair law: dynamic_state_count IS the same
        // slice p_dynamic_states rides.
        let dynamic_state = ftypes::PipelineDynamicStateCreateInfo {
            dynamic_state_count: dynamic_states.len() as u32,
            p_dynamic_states: dynamic_states.as_ptr(),
            ..Default::default()
        };
        let color_blend_attachment = ftypes::PipelineColorBlendAttachmentState {
            color_write_mask: ftypes::ColorComponentFlags::RGBA,
            ..Default::default()
        };
        let color_blend_attachments = [color_blend_attachment];
        // The count/pointer-pair law: attachment_count IS the same
        // slice p_attachments rides.
        let color_blend = ftypes::PipelineColorBlendStateCreateInfo {
            attachment_count: color_blend_attachments.len() as u32,
            p_attachments: color_blend_attachments.as_ptr(),
            ..Default::default()
        };

        let scene_depth = ftypes::PipelineDepthStencilStateCreateInfo {
            depth_test_enable: ftypes::TRUE,
            depth_write_enable: ftypes::TRUE,
            depth_compare_op: ftypes::CompareOp::LESS,
            ..Default::default()
        };
        let scene_bindings = [scene_binding];
        // The count/pointer-pair laws: each count IS the same slice
        // its pointer rides.
        let scene_vertex_input = ftypes::PipelineVertexInputStateCreateInfo {
            vertex_binding_description_count: scene_bindings.len() as u32,
            p_vertex_binding_descriptions: scene_bindings.as_ptr(),
            vertex_attribute_description_count: scene_attributes.len() as u32,
            p_vertex_attribute_descriptions: scene_attributes.as_ptr(),
            ..Default::default()
        };
        let scene_input_assembly = ftypes::PipelineInputAssemblyStateCreateInfo {
            topology: ftypes::PrimitiveTopology::TRIANGLE_LIST,
            ..Default::default()
        };
        let scene_stages = [
            ftypes::PipelineShaderStageCreateInfo {
                stage: ftypes::ShaderStageFlags::VERTEX,
                module: scene_vert_module,
                p_name: ENTRY_MAIN.as_ptr(),
                ..Default::default()
            },
            ftypes::PipelineShaderStageCreateInfo {
                stage: ftypes::ShaderStageFlags::FRAGMENT,
                module: scene_frag_module,
                p_name: ENTRY_MAIN.as_ptr(),
                ..Default::default()
            },
        ];
        // The graphics-pipeline create-info is MANUAL (the L2b
        // standing law — the §4a count/pointer-pair state at every
        // array; the era's builder-derived counts are stated instead
        // of implied). The state pointers ride the stack locals above,
        // alive for the call; the tail Default reproduces the era's
        // zero-fill (base_pipeline_handle/index included — the bytes
        // are the ash-era's exactly).
        let scene_info = ftypes::GraphicsPipelineCreateInfo {
            stage_count: scene_stages.len() as u32,
            p_stages: scene_stages.as_ptr(),
            p_vertex_input_state: &scene_vertex_input,
            p_input_assembly_state: &scene_input_assembly,
            p_viewport_state: &viewport_state,
            p_rasterization_state: &scene_rasterizer,
            p_multisample_state: &multisampling,
            p_depth_stencil_state: &scene_depth,
            p_color_blend_state: &color_blend,
            p_dynamic_state: &dynamic_state,
            layout: out.scene_layout,
            render_pass: out.render_pass,
            subpass: 0,
            ..Default::default()
        };
        // The creation rides our chain (the wrapper carries the unsafe
        // inside — the SAFETY contract: every handle the create-info
        // references is live: the shader modules are tracked in
        // `modules` (destroyed only after this function returns), the
        // layout and render pass were created into `out` above, and
        // the pipeline cache is the context's own device-lifetime
        // object; the single requested creation produces no valid
        // handle on failure, so nothing leaks; the created pipeline is
        // `out`'s own (finding G)). Interior seam (design §9): the
        // context's pipeline_cache field is ash-typed — the raw
        // round-trip collapses at the context-residue landing that
        // owns the field type (the named edge the L3b sky-era
        // precedent carries).
        let cache = ftypes::PipelineCache::from_raw(ctx.pipeline_cache.as_raw());
        out.scene_pipeline = ctx
            .ffi_device()
            .create_graphics_pipelines(cache, &scene_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "scene pipeline")
            })?;

        if let Some(corner) = &ctx.corner {
            // CA-01: the corner group STAGES here too — the
            // construction path's whole `PipelineState` is partial
            // and discarded wholesale on failure, but the group's
            // own scoped release keeps the partial state's destroy
            // from depending on handles this branch never installed.
            let group = Self::assemble_corner_pipelines(ctx, corner, out.render_pass)?;
            group.adopt_into(out);
        }

        let overlay_blend_attachment = ftypes::PipelineColorBlendAttachmentState {
            color_write_mask: ftypes::ColorComponentFlags::RGBA,
            blend_enable: ftypes::TRUE,
            src_color_blend_factor: ftypes::BlendFactor::SRC_ALPHA,
            dst_color_blend_factor: ftypes::BlendFactor::ONE_MINUS_SRC_ALPHA,
            color_blend_op: ftypes::BlendOp::ADD,
            src_alpha_blend_factor: ftypes::BlendFactor::ONE,
            dst_alpha_blend_factor: ftypes::BlendFactor::ZERO,
            alpha_blend_op: ftypes::BlendOp::ADD,
        };
        let overlay_blend_attachments = [overlay_blend_attachment];
        // The count/pointer-pair law: attachment_count IS the same
        // slice p_attachments rides.
        let overlay_blend = ftypes::PipelineColorBlendStateCreateInfo {
            attachment_count: overlay_blend_attachments.len() as u32,
            p_attachments: overlay_blend_attachments.as_ptr(),
            ..Default::default()
        };
        let overlay_no_depth = ftypes::PipelineDepthStencilStateCreateInfo {
            depth_test_enable: 0,
            depth_write_enable: 0,
            ..Default::default()
        };
        let overlay_bindings = [overlay_binding];
        // The count/pointer-pair laws: each count IS the same slice
        // its pointer rides.
        let overlay_vertex_input = ftypes::PipelineVertexInputStateCreateInfo {
            vertex_binding_description_count: overlay_bindings.len() as u32,
            p_vertex_binding_descriptions: overlay_bindings.as_ptr(),
            vertex_attribute_description_count: overlay_attributes.len() as u32,
            p_vertex_attribute_descriptions: overlay_attributes.as_ptr(),
            ..Default::default()
        };
        let overlay_input_assembly = ftypes::PipelineInputAssemblyStateCreateInfo {
            topology: ftypes::PrimitiveTopology::TRIANGLE_LIST,
            ..Default::default()
        };
        let overlay_stages = [
            ftypes::PipelineShaderStageCreateInfo {
                stage: ftypes::ShaderStageFlags::VERTEX,
                module: overlay_vert_module,
                p_name: c"vs_main".as_ptr(),
                ..Default::default()
            },
            ftypes::PipelineShaderStageCreateInfo {
                stage: ftypes::ShaderStageFlags::FRAGMENT,
                module: overlay_frag_module,
                p_name: c"fs_main".as_ptr(),
                ..Default::default()
            },
        ];
        // The graphics-pipeline create-info is MANUAL (as the scene
        // pipeline's above — the §4a state at every array; the tail
        // Default reproduces the era's zero-fill exactly).
        let overlay_info = ftypes::GraphicsPipelineCreateInfo {
            stage_count: overlay_stages.len() as u32,
            p_stages: overlay_stages.as_ptr(),
            p_vertex_input_state: &overlay_vertex_input,
            p_input_assembly_state: &overlay_input_assembly,
            p_viewport_state: &viewport_state,
            p_rasterization_state: &overlay_rasterizer,
            p_multisample_state: &multisampling,
            p_depth_stencil_state: &overlay_no_depth,
            p_color_blend_state: &overlay_blend,
            p_dynamic_state: &dynamic_state,
            layout: out.overlay_layout,
            render_pass: out.render_pass,
            subpass: 0,
            ..Default::default()
        };
        // The creation rides our chain (the same live-reference
        // discipline as the scene pipeline above — the tracked modules,
        // `out`'s layout and render pass, the context's cache; the
        // single requested creation produces no valid handle on
        // failure; the created pipeline is `out`'s own;
        // `pipeline_cache`'s interior seam is named at the scene
        // creation above).
        out.overlay_pipeline = ctx
            .ffi_device()
            .create_graphics_pipelines(cache, &overlay_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "overlay pipeline")
            })?;

        Ok(())
    }

    /// Assembles the scene-backed (corner-family) pipelines — the lit
    /// mesh, the Cycle 6-E instanced proxy, and the Era-2 package C
    /// rain object — against the ATTACHED scene's descriptor layout
    /// and the given render pass. THE P4 S6 EXTRACTION: this body was
    /// `assemble_pipelines`' corner branch, runnable only when the
    /// scene predates the pipeline state (the deleted `Corner`
    /// construction preference's guarantee). With the public
    /// [`crate::Renderer::attach_scene`] attaching AFTER
    /// construction, the same assembly runs at attach time through
    /// [`Self::ensure_corner_pipelines`] — one body, two call sites
    /// (the swapchain-recreation path still builds at pipeline-state
    /// creation, where the scene already exists). The config structs
    /// below are the branch's own, rebuilt verbatim — plain
    /// deterministic data, no ctx-derived handles.
    ///
    /// CA-01 (attach atomicity): the assembly STAGES its five
    /// handles into a returned [`CornerPipelineGroup`] — a scoped
    /// owner whose `Drop` releases exactly what exists — so a
    /// failure at ANY creation step is state-neutral and leak-free
    /// for the caller's live pipeline state. The two call sites
    /// `adopt_into` the completed group only on full success: the
    /// attach path's rollback (see
    /// [`crate::Renderer::attach_scene`]) can therefore restore the
    /// renderer to exactly its pre-attach state, and the readiness
    /// heuristic in [`Self::ensure_corner_pipelines`] is sound (a
    /// non-null `lit_pipeline` implies the WHOLE group committed).
    /// The three shader modules are consumed by pipeline creation and
    /// released here (the caller's `modules` list is uninvolved —
    /// module objects may be destroyed once the pipelines that
    /// captured them exist).
    fn assemble_corner_pipelines(
        ctx: &VulkanContext,
        corner: &corner::CornerResources,
        render_pass: ftypes::RenderPass,
    ) -> Result<CornerPipelineGroup, RendererError> {
        // The branch's shared config, verbatim (the scene pipeline's
        // own assembly above defines each value's contract) — MANUAL
        // transcriptions of the era's builder chains (the L2b
        // standing law; the tail Defaults reproduce the era's
        // zero-fill exactly).
        let scene_binding = ftypes::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<SceneVertex>() as u32,
            input_rate: ftypes::VertexInputRate::VERTEX,
        };
        let scene_attributes = [
            ftypes::VertexInputAttributeDescription {
                binding: 0,
                location: 0,
                format: ftypes::Format::R32G32B32_SFLOAT,
                offset: 0,
            },
            ftypes::VertexInputAttributeDescription {
                binding: 0,
                location: 1,
                format: ftypes::Format::R32G32B32_SFLOAT,
                offset: 12,
            },
        ];
        let viewport_state = ftypes::PipelineViewportStateCreateInfo {
            viewport_count: 1,
            scissor_count: 1,
            ..Default::default()
        };
        let scene_rasterizer = ftypes::PipelineRasterizationStateCreateInfo {
            polygon_mode: ftypes::PolygonMode::FILL,
            cull_mode: ftypes::CullModeFlags::BACK,
            front_face: ftypes::FrontFace::CLOCKWISE,
            line_width: 1.0,
            ..Default::default()
        };
        let multisampling = ftypes::PipelineMultisampleStateCreateInfo {
            rasterization_samples: ftypes::SampleCountFlags::TYPE_1,
            ..Default::default()
        };
        let dynamic_states = [
            ftypes::DynamicState::VIEWPORT,
            ftypes::DynamicState::SCISSOR,
        ];
        // The count/pointer-pair law: dynamic_state_count IS the same
        // slice p_dynamic_states rides.
        let dynamic_state = ftypes::PipelineDynamicStateCreateInfo {
            dynamic_state_count: dynamic_states.len() as u32,
            p_dynamic_states: dynamic_states.as_ptr(),
            ..Default::default()
        };
        let color_blend_attachment = ftypes::PipelineColorBlendAttachmentState {
            color_write_mask: ftypes::ColorComponentFlags::RGBA,
            ..Default::default()
        };
        let color_blend_attachments = [color_blend_attachment];
        // The count/pointer-pair law: attachment_count IS the same
        // slice p_attachments rides.
        let color_blend = ftypes::PipelineColorBlendStateCreateInfo {
            attachment_count: color_blend_attachments.len() as u32,
            p_attachments: color_blend_attachments.as_ptr(),
            ..Default::default()
        };
        let scene_depth = ftypes::PipelineDepthStencilStateCreateInfo {
            depth_test_enable: ftypes::TRUE,
            depth_write_enable: ftypes::TRUE,
            depth_compare_op: ftypes::CompareOp::LESS,
            ..Default::default()
        };
        let scene_input_assembly = ftypes::PipelineInputAssemblyStateCreateInfo {
            topology: ftypes::PrimitiveTopology::TRIANGLE_LIST,
            ..Default::default()
        };
        let stage = |flags: ftypes::ShaderStageFlags, module: ftypes::ShaderModule, name: &CStr| {
            ftypes::PipelineShaderStageCreateInfo {
                stage: flags,
                module,
                p_name: name.as_ptr(),
                ..Default::default()
            }
        };

        // The lit mesh pipeline (lit_scene.spv — the shader pair the
        // S5 composition serves): the scene binding at the LIT
        // 32-byte stride, the normal/uv attributes at the LitVertex
        // offsets, CCW front face (the lit meshes wind about their
        // outward normals).
        let mut modules: Vec<ftypes::ShaderModule> = Vec::new();
        let mut group = CornerPipelineGroup::new(ctx);
        let result = Self::assemble_corner_pipeline_objects(
            ctx,
            corner,
            render_pass,
            &mut group,
            &scene_binding,
            &scene_attributes,
            &viewport_state,
            &scene_rasterizer,
            &multisampling,
            &color_blend,
            &scene_depth,
            &scene_input_assembly,
            &dynamic_state,
            stage,
            &mut modules,
        );
        // The modules were consumed by the pipeline creations above
        // (or the build failed — the pipelines that captured a module
        // exist only after its creation call succeeded); each is
        // destroyed exactly once — the vec drains here through our
        // chain (L3m: resources.rs returned them in this currency
        // already; no round-trip).
        for module in modules.drain(..) {
            ctx.ffi_device().destroy_shader_module(module);
        }
        result.map(|()| group)
    }

    /// The corner branch's pipeline-creation body (module lifetime
    /// owned by the caller for exactly-once release). See
    /// [`Self::assemble_corner_pipelines`] for the extraction's
    /// contract — and for the CA-01 group-staging discipline this
    /// body's `group` parameter carries (the writes land in the
    /// scoped owner, never directly in a live pipeline state).
    #[allow(clippy::too_many_arguments)]
    fn assemble_corner_pipeline_objects(
        ctx: &VulkanContext,
        corner: &corner::CornerResources,
        render_pass: ftypes::RenderPass,
        group: &mut CornerPipelineGroup,
        scene_binding: &ftypes::VertexInputBindingDescription,
        scene_attributes: &[ftypes::VertexInputAttributeDescription; 2],
        viewport_state: &ftypes::PipelineViewportStateCreateInfo,
        scene_rasterizer: &ftypes::PipelineRasterizationStateCreateInfo,
        multisampling: &ftypes::PipelineMultisampleStateCreateInfo,
        color_blend: &ftypes::PipelineColorBlendStateCreateInfo,
        scene_depth: &ftypes::PipelineDepthStencilStateCreateInfo,
        scene_input_assembly: &ftypes::PipelineInputAssemblyStateCreateInfo,
        dynamic_state: &ftypes::PipelineDynamicStateCreateInfo,
        stage: impl Fn(
            ftypes::ShaderStageFlags,
            ftypes::ShaderModule,
            &'static std::ffi::CStr,
        ) -> ftypes::PipelineShaderStageCreateInfo,
        modules: &mut Vec<ftypes::ShaderModule>,
    ) -> Result<(), RendererError> {
        use crate::lit_mesh::LitVertex;
        // L3g seam (design §9 — COLLAPSED at this landing — the
        // L3b truth-up law, all THREE module arms): resources.rs is
        // migrated AND this module migrated with it — the returned
        // module is this module's currency AND the stages' consumption
        // face (the era's raw round-trips DELETED, not accumulated;
        // the module-drain + stage reads ride the same value).
        let module = create_shader_module(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/lit_scene.spv")),
        )?;
        modules.push(module);
        // CA-01 fault knob: the step succeeded — a plan armed here
        // fires with the module created, exercising the caller's
        // module-drain release.
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::LitModule)?;
        // L3c seam (design §9 — COLLAPSED at this landing — the
        // L3b truth-up law): corner.rs is migrated AND this module
        // migrated with it — the layout field is this module's
        // currency now (the era's raw round-trip DELETED). The
        // pipeline layout's create-info is MANUAL (the count/pointer
        // law — `set_layout_count` states the same slice its pointer
        // rides). The contract comment rides on (the wrapper carries
        // the unsafe inside): corner owns its descriptor layout across
        // pipeline replacements; the group's scoped owner owns the
        // pipeline layout immediately.
        let layouts = [corner.layout];
        let lit_layout_info = ftypes::PipelineLayoutCreateInfo {
            set_layout_count: layouts.len() as u32,
            p_set_layouts: layouts.as_ptr(),
            ..Default::default()
        };
        group.lit_layout = ctx
            .ffi_device()
            .create_pipeline_layout(&lit_layout_info)
            .map_err(|e| RendererError::vk(vk::Result::from_raw(e.as_raw()), "lit layout"))?;
        ctx.record_corner_pipeline_object();
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::LitLayout)?;
        let stages = [
            stage(ftypes::ShaderStageFlags::VERTEX, module, c"vs_main"),
            stage(ftypes::ShaderStageFlags::FRAGMENT, module, c"fs_main"),
        ];
        let bindings = [ftypes::VertexInputBindingDescription {
            stride: size_of::<LitVertex>() as u32,
            ..*scene_binding
        }];
        let attributes = [
            scene_attributes[0],
            ftypes::VertexInputAttributeDescription {
                offset: std::mem::offset_of!(LitVertex, normal) as u32,
                ..scene_attributes[1]
            },
            ftypes::VertexInputAttributeDescription {
                location: 2,
                binding: 0,
                format: ftypes::Format::R32G32_SFLOAT,
                offset: std::mem::offset_of!(LitVertex, uv) as u32,
            },
        ];
        // The count/pointer-pair laws: each count IS the same slice
        // its pointer rides.
        let inputs = ftypes::PipelineVertexInputStateCreateInfo {
            vertex_binding_description_count: bindings.len() as u32,
            p_vertex_binding_descriptions: bindings.as_ptr(),
            vertex_attribute_description_count: attributes.len() as u32,
            p_vertex_attribute_descriptions: attributes.as_ptr(),
            ..Default::default()
        };
        // The corner mesh winds CCW about its outward normals.
        let mut raster = *scene_rasterizer;
        raster.front_face = ftypes::FrontFace::COUNTER_CLOCKWISE;
        // The graphics-pipeline create-info is MANUAL (the L2b
        // standing law — the §4a state at every array; the tail
        // Default reproduces the era's zero-fill exactly).
        let info = ftypes::GraphicsPipelineCreateInfo {
            stage_count: stages.len() as u32,
            p_stages: stages.as_ptr(),
            p_vertex_input_state: &inputs,
            p_input_assembly_state: scene_input_assembly,
            p_viewport_state: viewport_state,
            p_rasterization_state: &raster,
            p_multisample_state: multisampling,
            p_depth_stencil_state: scene_depth,
            p_color_blend_state: color_blend,
            p_dynamic_state: dynamic_state,
            layout: group.lit_layout,
            render_pass,
            subpass: 0,
            ..Default::default()
        };
        // The creation rides our chain (the same live-reference
        // discipline as the scene pipeline — the tracked modules, the
        // group's layout, the render pass, the context's cache; the
        // single requested creation produces no valid handle on
        // failure, so nothing leaks; created handle goes to the group's
        // scoped owner (CA-01); the same render pass, depth and
        // viewport contract as the world pipeline). `pipeline_cache`'s
        // interior seam (the ash-typed field) is the named edge the
        // L3b sky-era precedent carries — it collapses at the
        // context-residue landing that owns the field type.
        let cache = ftypes::PipelineCache::from_raw(ctx.pipeline_cache.as_raw());
        group.lit_pipeline = ctx
            .ffi_device()
            .create_graphics_pipelines(cache, &info)
            .map_err(|e| RendererError::vk(vk::Result::from_raw(e.as_raw()), "lit pipeline"))?;
        ctx.record_corner_pipeline_object();
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::LitPipeline)?;

        // The Cycle 6-E instanced-proxy pipeline (see
        // docs/CYCLE6-6E-BRIEF.md, swept 2026-11-28, recoverable at
        // `ba46501`): the SAME render pass,
        // descriptor layout, rasterizer (the proxy meshes wind
        // CCW about their outward normals — the lit convention),
        // and depth contract as the lit pipeline. The vertex
        // input carries TWO bindings: binding 0 the proxy mesh at
        // VERTEX rate (the lit 32-byte pos/normal/uv format,
        // locations 0-2), binding 1 the packed instance bytes at
        // INSTANCE rate (stride INSTANCE_STRIDE, locations 3-7
        // as R32G32B32A32_SFLOAT: the four column-major matrix
        // columns then the tint vec4 — the
        // proxy_instances::pack layout, byte-pinned by tests).
        // L3g seam (design §9 — COLLAPSED at this landing, as the
        // lit module's arm above — the L3b truth-up law).
        let module = create_shader_module(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/instanced_proxy.spv")),
        )?;
        modules.push(module);
        // CA-01 fault knob: the proxy module exists — the drain below
        // releases it when a later step's plan fires.
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::ProxyModule)?;
        // The same corner-owned layout, the same MANUAL
        // count/pointer-pair create-info (the SAFETY contract rides on
        // as a comment — the wrapper carries the unsafe inside):
        // corner owns its descriptor layout across pipeline
        // replacements; the group's scoped owner owns the pipeline
        // layout immediately.
        let proxy_layout_info = ftypes::PipelineLayoutCreateInfo {
            set_layout_count: layouts.len() as u32,
            p_set_layouts: layouts.as_ptr(),
            ..Default::default()
        };
        group.proxy_layout = ctx
            .ffi_device()
            .create_pipeline_layout(&proxy_layout_info)
            .map_err(|e| RendererError::vk(vk::Result::from_raw(e.as_raw()), "proxy layout"))?;
        ctx.record_corner_pipeline_object();
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::ProxyLayout)?;
        let proxy_stages = [
            stage(ftypes::ShaderStageFlags::VERTEX, module, c"vs_main"),
            stage(ftypes::ShaderStageFlags::FRAGMENT, module, c"fs_main"),
        ];
        let mesh_binding = ftypes::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<crate::proxy_mesh::ProxyVertex>() as u32,
            input_rate: ftypes::VertexInputRate::VERTEX,
        };
        let instance_binding = ftypes::VertexInputBindingDescription {
            binding: 1,
            stride: crate::proxy_instances::INSTANCE_STRIDE as u32,
            input_rate: ftypes::VertexInputRate::INSTANCE,
        };
        let proxy_bindings = [mesh_binding, instance_binding];
        let vec4 = ftypes::Format::R32G32B32A32_SFLOAT;
        let proxy_attributes = [
            scene_attributes[0],
            scene_attributes[1],
            ftypes::VertexInputAttributeDescription {
                location: 2,
                binding: 0,
                format: ftypes::Format::R32G32_SFLOAT,
                offset: std::mem::offset_of!(crate::proxy_mesh::ProxyVertex, uv) as u32,
            },
            ftypes::VertexInputAttributeDescription {
                location: 3,
                binding: 1,
                format: vec4,
                offset: 0,
            },
            ftypes::VertexInputAttributeDescription {
                location: 4,
                binding: 1,
                format: vec4,
                offset: 16,
            },
            ftypes::VertexInputAttributeDescription {
                location: 5,
                binding: 1,
                format: vec4,
                offset: 32,
            },
            ftypes::VertexInputAttributeDescription {
                location: 6,
                binding: 1,
                format: vec4,
                offset: 48,
            },
            ftypes::VertexInputAttributeDescription {
                location: 7,
                binding: 1,
                format: vec4,
                offset: 64,
            },
        ];
        // The count/pointer-pair laws: each count IS the same slice
        // its pointer rides.
        let proxy_inputs = ftypes::PipelineVertexInputStateCreateInfo {
            vertex_binding_description_count: proxy_bindings.len() as u32,
            p_vertex_binding_descriptions: proxy_bindings.as_ptr(),
            vertex_attribute_description_count: proxy_attributes.len() as u32,
            p_vertex_attribute_descriptions: proxy_attributes.as_ptr(),
            ..Default::default()
        };
        // The graphics-pipeline create-info is MANUAL (as the lit
        // pipeline's above — the §4a state at every array; the tail
        // Default reproduces the era's zero-fill exactly).
        let proxy_info = ftypes::GraphicsPipelineCreateInfo {
            stage_count: proxy_stages.len() as u32,
            p_stages: proxy_stages.as_ptr(),
            p_vertex_input_state: &proxy_inputs,
            p_input_assembly_state: scene_input_assembly,
            p_viewport_state: viewport_state,
            p_rasterization_state: &raster,
            p_multisample_state: multisampling,
            p_depth_stencil_state: scene_depth,
            p_color_blend_state: color_blend,
            p_dynamic_state: dynamic_state,
            layout: group.proxy_layout,
            render_pass,
            subpass: 0,
            ..Default::default()
        };
        // The creation rides our chain (as the lit pipeline's above —
        // `cache`'s interior seam is named there; the same render
        // pass, depth and viewport contract as the lit pipeline).
        group.proxy_pipeline = ctx
            .ffi_device()
            .create_graphics_pipelines(cache, &proxy_info)
            .map_err(|e| RendererError::vk(vk::Result::from_raw(e.as_raw()), "proxy pipeline"))?;
        ctx.record_corner_pipeline_object();
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::ProxyPipeline)?;

        // The Era-2 package C rain pipeline (the THIRD populated
        // kind — the mission's "particle shader variant ... or
        // unlit tinted quads" option, the documented choice in
        // particle.wgsl's header): the SAME vertex input state
        // (the two proxy bindings, locations 0-7), raster,
        // input assembly, viewport, and multisample as the proxy
        // pipeline above — no new pipeline CLASS, one more
        // object through the identical assembly. The DEPTH
        // contract copies `scene_depth` and flips the write flag
        // (a dedicated `rain_depth` value: TEST on, WRITE off —
        // rain is occluded by geometry, never occludes). The
        // COLOR BLEND is the OVERLAY precedent's attachment
        // state verbatim (SRC_ALPHA/ONE_MINUS_SRC_ALPHA, ADD;
        // alpha ONE/ZERO, ADD). The layout is the SAME corner
        // proxy layout, so the rain material's corner sets bind
        // unchanged.
        // L3g seam (design §9 — COLLAPSED at this landing, as the
        // module arms above — the L3b truth-up law).
        let rain_module = create_shader_module(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/particle.spv")),
        )?;
        modules.push(rain_module);
        // CA-01 fault knob: the rain module exists — the drain below
        // releases it when the rain pipeline's plan fires.
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::RainModule)?;
        let rain_stages = [
            stage(ftypes::ShaderStageFlags::VERTEX, rain_module, c"vs_main"),
            stage(ftypes::ShaderStageFlags::FRAGMENT, rain_module, c"fs_main"),
        ];
        let mut rain_depth = *scene_depth;
        rain_depth.depth_write_enable = 0;
        let rain_blend_attachment = ftypes::PipelineColorBlendAttachmentState {
            color_write_mask: ftypes::ColorComponentFlags::RGBA,
            blend_enable: ftypes::TRUE,
            src_color_blend_factor: ftypes::BlendFactor::SRC_ALPHA,
            dst_color_blend_factor: ftypes::BlendFactor::ONE_MINUS_SRC_ALPHA,
            color_blend_op: ftypes::BlendOp::ADD,
            src_alpha_blend_factor: ftypes::BlendFactor::ONE,
            dst_alpha_blend_factor: ftypes::BlendFactor::ZERO,
            alpha_blend_op: ftypes::BlendOp::ADD,
        };
        let rain_blend_attachments = [rain_blend_attachment];
        // The count/pointer-pair law: attachment_count IS the same
        // slice p_attachments rides.
        let rain_blend = ftypes::PipelineColorBlendStateCreateInfo {
            attachment_count: rain_blend_attachments.len() as u32,
            p_attachments: rain_blend_attachments.as_ptr(),
            ..Default::default()
        };
        // The graphics-pipeline create-info is MANUAL (as the proxy
        // pipeline's above — the §4a state at every array; the tail
        // Default reproduces the era's zero-fill exactly).
        let rain_info = ftypes::GraphicsPipelineCreateInfo {
            stage_count: rain_stages.len() as u32,
            p_stages: rain_stages.as_ptr(),
            p_vertex_input_state: &proxy_inputs,
            p_input_assembly_state: scene_input_assembly,
            p_viewport_state: viewport_state,
            p_rasterization_state: &raster,
            p_multisample_state: multisampling,
            p_depth_stencil_state: &rain_depth,
            p_color_blend_state: &rain_blend,
            p_dynamic_state: dynamic_state,
            layout: group.proxy_layout,
            render_pass,
            subpass: 0,
            ..Default::default()
        };
        // The creation rides our chain (as the proxy pipeline's above
        // — `cache`'s interior seam is named there; the same render
        // pass and viewport contract; the module/layout are the live
        // objects above).
        group.rain_pipeline = ctx
            .ffi_device()
            .create_graphics_pipelines(cache, &rain_info)
            .map_err(|e| RendererError::vk(vk::Result::from_raw(e.as_raw()), "rain pipeline"))?;
        ctx.record_corner_pipeline_object();
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::RainPipeline)?;
        Ok(())
    }

    /// The attach-time corner-pipeline ensure (P4 S6): with the scene
    /// attached AFTER construction (the public
    /// [`crate::Renderer::attach_scene`] — the only path since the
    /// `Corner` construction preference's deletion), the corner-family
    /// pipelines are assembled HERE, against the live render pass and
    /// the attached scene's descriptor layout — exactly the objects
    /// [`Self::assemble_pipelines`] builds when the scene predates the
    /// pipeline state (the swapchain-recreation path). IDEMPOTENT: a
    /// state that already carries the objects (a prior ensure, or a
    /// construction-time build on the recreation path) returns
    /// unchanged; a state with no attached scene returns unchanged
    /// (the pre-S6 Omitted shape — no scene, no corner pipelines).
    ///
    /// CA-01 (attach atomicity): the readiness test below —
    /// `lit_pipeline` non-null — is SOUND only because the assembly
    /// stages its whole group in a [`CornerPipelineGroup`] and adopts
    /// it in ONE commit: a non-null `lit_pipeline` therefore implies
    /// the lit/proxy/rain pipelines AND both layouts exist. Before
    /// the group staging, a mid-assembly failure could leave
    /// `lit_pipeline` set with `proxy_pipeline`/`rain_pipeline`
    /// null, and this test would have skipped the rebuild — the
    /// null-pipeline bind the S6 rig found as an access violation.
    /// The attach caller's rollback guard releases the staged scene
    /// resources when THIS fails, so the failed attach leaves the
    /// renderer exactly as before and the retry rebuilds everything.
    pub(crate) fn ensure_corner_pipelines(
        &mut self,
        ctx: &VulkanContext,
    ) -> Result<(), RendererError> {
        if self.lit_pipeline != ftypes::Pipeline::null() {
            return Ok(());
        }
        let Some(corner) = ctx.corner.as_ref() else {
            return Ok(());
        };
        let render_pass = self.render_pass;
        let group = Self::assemble_corner_pipelines(ctx, corner, render_pass)?;
        group.adopt_into(self);
        Ok(())
    }

    /// R10 / G4's F-3 (the live-scene swap's honest boundary): the
    /// pass families that BIND the attached scene's resources — the
    /// shadow depth family (the corner's materials/mesh), the
    /// skinned family (the retained binding-5 sets against the
    /// corner's uniform buffer and albedo), the shadowed-populated
    /// family, the wet reflection (the corner's sets/textures/mesh),
    /// and the post chain (its pipelines bind the corner group's
    /// layouts) — cannot survive a live-scene swap without a rebuild
    /// against the NEW scene's resources (the dynamic-count
    /// generalization the CA-14 design record's migration plan
    /// flags,
    /// `docs/engineering-excellence/designs/CA-14-scene-contract.md`).
    /// A replacement attach on a renderer with ANY of
    /// these live refuses typed, naming them; the swappable shape is
    /// the attach-only renderer (no scene-backed frame drew yet —
    /// the CI/test shape and the author-then-replace flow). The
    /// families that do NOT bind the scene (the proxy carve, the
    /// sky, the overlay) survive every swap.
    pub(crate) fn scene_binding_families_live(&self, ctx: &VulkanContext) -> Option<String> {
        let mut blockers: Vec<&'static str> = Vec::new();
        if self.shadows.is_some() {
            blockers.push("the shadow depth family");
        }
        if ctx.skinned_retained.is_some() || self.skinned.is_some() {
            blockers.push("the skinned family");
        }
        if self.shadowed_proxy.is_some() {
            blockers.push("the shadowed-populated family");
        }
        if self.reflection.is_some() {
            blockers.push("the wet reflection family");
        }
        if self.post.is_some() {
            blockers.push("the post chain");
        }
        if blockers.is_empty() {
            return None;
        }
        Some(blockers.join(", "))
    }

    /// T03 (strict audit IV, §3.2 — the quarantine's retry): releases
    /// the COMMITTED corner pipeline group. Called when a quarantined
    /// scene's resources release (the reconciliation's `Released`
    /// arm): the group's pipelines were built against THAT scene's
    /// descriptor set layout, and the retry's fresh resources bring a
    /// FRESH layout — the group must rebuild through
    /// [`Self::ensure_corner_pipelines`] against it (the non-null
    /// readiness heuristic below then rebuilds rather than skips).
    ///
    /// SAFETY/legality: no command buffer ever BOUND these pipelines —
    /// the quarantined scene's handle was never published (the frame
    /// flow's corner paths gate on `ctx.corner`, which the quarantine
    /// emptied), and the failed attach itself held the renderer's
    /// `&mut` through the whole transaction. Pipeline objects may be
    /// destroyed while no pending command buffer references them —
    /// proven here by construction. The releases count on the CA-01
    /// census pair (the group Drop's own discipline), so a
    /// quarantined-then-retried attach leaves the pair equal, the
    /// same proof a rolled-back attach carries.
    pub(crate) fn release_corner_group(&mut self, ctx: &VulkanContext) {
        // The handles are this state's own (adopted from the group's
        // commit); the null-handle destroys are no-ops per the spec's
        // destroy semantics. L3m: the releases ride our chain (the
        // wrappers carry the unsafe inside — the SAFETY contract rides
        // as this comment); the census-pair counts below ride
        // unchanged.
        ctx.ffi_device().destroy_pipeline(self.lit_pipeline);
        ctx.ffi_device().destroy_pipeline_layout(self.lit_layout);
        ctx.ffi_device().destroy_pipeline(self.proxy_pipeline);
        ctx.ffi_device().destroy_pipeline(self.rain_pipeline);
        ctx.ffi_device().destroy_pipeline_layout(self.proxy_layout);
        if self.lit_pipeline != ftypes::Pipeline::null() {
            ctx.record_corner_pipeline_object_free();
        }
        if self.lit_layout != ftypes::PipelineLayout::null() {
            ctx.record_corner_pipeline_object_free();
        }
        if self.proxy_pipeline != ftypes::Pipeline::null() {
            ctx.record_corner_pipeline_object_free();
        }
        if self.rain_pipeline != ftypes::Pipeline::null() {
            ctx.record_corner_pipeline_object_free();
        }
        if self.proxy_layout != ftypes::PipelineLayout::null() {
            ctx.record_corner_pipeline_object_free();
        }
        self.lit_pipeline = ftypes::Pipeline::null();
        self.lit_layout = ftypes::PipelineLayout::null();
        self.proxy_pipeline = ftypes::Pipeline::null();
        self.rain_pipeline = ftypes::Pipeline::null();
        self.proxy_layout = ftypes::PipelineLayout::null();
    }

    pub(crate) fn destroy(&mut self, ctx: &VulkanContext) {
        // The destruction-order manifest (vulkan.rs) — the caller (the
        // owning Renderer's Drop, or the recreation swap after its
        // device wait) already idled the device, so no pending
        // submission references anything below; the family states
        // release first, the shared-depth images only AFTER both
        // families' bundles (the load-bearing order noted inside), the
        // mapped region unmaps before its buffer and memory die, and
        // every plain handle is this state's own field released exactly
        // once (null entries are no-ops per the spec — finding G's
        // partial-state discipline). L3m: every release below rides our
        // chain (the wrappers carry the unsafe inside — the SAFETY
        // contract rides as this comment); the ORDER is unchanged rung
        // for rung.
        if let Some(proxy) = self.proxy.take() {
            proxy.destroy(ctx);
        }
        if let Some(shadows) = self.shadows.take() {
            shadows.destroy(ctx);
        }
        if let Some(sky) = self.sky.take() {
            sky.destroy(ctx);
        }
        if let Some(post) = self.post.take() {
            post.destroy(ctx);
        }
        if let Some(reflection) = self.reflection.take() {
            reflection.destroy(ctx);
        }
        // THE B14/R5 RELEASE ORDER (load-bearing): the shared depth
        // images die only AFTER both families' bundles — their
        // framebuffers bound views of these images, and the
        // object-lifetime rule requires every view (and the
        // framebuffers referencing it) destroyed before the image it
        // views.
        if let Some(mut shared_depth) = self.shared_depth.take() {
            shared_depth.release(ctx);
        }
        if let Some(mut skinned) = self.skinned.take() {
            skinned.release(ctx);
        }
        if let Some(mut shadowed_proxy) = self.shadowed_proxy.take() {
            shadowed_proxy.release(ctx);
        }
        if !self.region_mapped.is_null() {
            ctx.ffi_device().unmap_memory(self.region_vbo_memory);
            self.region_mapped = core::ptr::null_mut();
        }
        ctx.ffi_device().destroy_buffer(self.region_vbo);
        ctx.ffi_device().free_memory(self.region_vbo_memory);
        // R10: the retiring region carves release under the same
        // proof (this destroy runs only while the device is idle — the
        // recreation/teardown waits — so no pending submission reads
        // them).
        for carve in self.region_retiring.drain(..) {
            if !carve.mapped.is_null() {
                ctx.ffi_device().unmap_memory(carve.memory);
            }
            ctx.ffi_device().destroy_buffer(carve.buffer);
            ctx.ffi_device().free_memory(carve.memory);
        }
        ctx.ffi_device().destroy_buffer(self.scene_ibo);
        ctx.ffi_device().free_memory(self.scene_ibo_memory);
        ctx.ffi_device().destroy_buffer(self.scene_vbo);
        ctx.ffi_device().free_memory(self.scene_vbo_memory);
        ctx.ffi_device().destroy_pipeline(self.lit_pipeline);
        ctx.ffi_device().destroy_pipeline_layout(self.lit_layout);
        ctx.ffi_device().destroy_pipeline(self.proxy_pipeline);
        ctx.ffi_device().destroy_pipeline(self.rain_pipeline);
        ctx.ffi_device().destroy_pipeline_layout(self.proxy_layout);
        ctx.ffi_device().destroy_pipeline(self.overlay_pipeline);
        ctx.ffi_device()
            .destroy_pipeline_layout(self.overlay_layout);
        ctx.ffi_device().destroy_pipeline(self.scene_pipeline);
        ctx.ffi_device().destroy_pipeline_layout(self.scene_layout);
        ctx.ffi_device().destroy_render_pass(self.render_pass);
    }
}
