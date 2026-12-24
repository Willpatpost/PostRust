//! Record the acquired image and return copy intents for publication after submission.
use super::{
    FrameOutcome, FrameState, InternalFrame, PipelineState, RendererError, SwapchainState,
    VulkanContext,
};
use crate::renderer::SceneLayer;
use crate::vulkan::{
    context::RecordedDrawFamily, corner, ffi::types as ftypes, post_draw, scene_record,
};
// The error surface's normalization and the swapchain-format read are
// same-typed ffi handoffs now (the residue sweep's collapse).
/// R1 (review-audit, lane `ee/review-g1`): the copy intents command
/// recording returns — WHICH capture families this frame's command
/// buffer carries copy commands for, so the frame flow can publish
/// them ONLY after the queue accepts that buffer (the audit's first
/// change word: "Return the two recorded copy intents from command
/// recording"). Recording places the commands; it never marks a
/// destination ready (see [`record_command_buffer`]'s R1 note).
// L3n: the Debug derive DROPPED — the shadow field is the ffi
// transcription's now (the transcriptions carry no Debug; the L3i
// landed-ffied-state precedent — ZERO consumers format this type,
// grep-verified: the struct's only reads are its two fields).
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecordedCaptures {
    /// The color capture's whole-image copy recorded this frame
    /// against the prepared destination (publishes post-submit with
    /// the recording slot; the destination buffer's identity is the
    /// frame state's own prepared `CaptureState`).
    pub color: bool,
    /// The shadow readback's map copy recorded this frame, carrying
    /// the producing shadow state's buffer identity (the generation
    /// pin the take compares against a later replacement). L3n (the
    /// L3e-2 record's held edge — shadow_draw's own migration): the
    /// field is the ffi transcription's currency — the recorded
    /// buffer is shadow_draw's `readback_buffer()` directly (the
    /// era's vk-face hold DELETED, the L3b truth-up law).
    pub shadow: Option<ftypes::Buffer>,
}

/// The foreground layer's near depth window: disjoint window-depth
/// intervals allow self-occlusion in both layers using one depth
/// attachment, without a clear, barrier or extra pass. Even D16
/// gives a viewmodel 4096 depth levels. Leave one full D16 quantum
/// between intervals, including both clip-plane endpoints (the
/// world batch's `min_depth` sits one quantum above this window).
const FOREGROUND_MAX_DEPTH: f32 = 1.0 / 16.0;

/// Records the frame's DYNAMIC region layers — the world batch
/// first, then the optional near foreground — through the scene
/// pipeline from this slot's mapped region carve. ONE
/// implementation, TWO call sites in the corner-recorder match
/// below: the layers-only else-branch (which bound the pipeline
/// and pushed the frame camera for the resident statics ahead of
/// this call) and — since the m3r lit-material integration — the
/// scene-backed arm (the corner family recorded first, leaving its
/// own pipelines bound; that caller re-binds and re-pushes before
/// calling). Before m3r the world layer drew ONLY on layers-only
/// frames (the stage-A latent defect: a scene-backed frame
/// uploaded the dynamic layers but never drew them, so the
/// editor's crate was invisible the moment the room rode the lit
/// route). The scene-backed draw is a COMMAND-LEVEL NO-OP for
/// every consumer that submits empty dynamic layers — which is
/// every scene-backed consumer but the editor hub (the corner and
/// garage routes submit `DynamicLayers::default()`): the guard
/// below skips the whole block when nothing uploaded.
///
/// The world batch is OPAQUE, depth-tested (LESS) with depth
/// write and backface-culled, so drawing it after the corner
/// family's opaque draws is order-independent within the pass
/// (the §3.1 resident-statics argument, the same shape). The
/// family's one TRANSLUCENT kind (rain) would blend before the
/// world batch — a composition no consumer declares today (a
/// populated frame carries no world-layer geometry), the named
/// boundary recorded here.
#[allow(clippy::too_many_arguments)]
fn record_region_dynamic_layers(
    ctx: &VulkanContext,
    pipes: &PipelineState,
    command: ftypes::CommandBuffer,
    slot: usize,
    viewport: ftypes::Viewport,
    foreground: Option<SceneLayer<'_>>,
    world_drawn: u32,
    outcome: &FrameOutcome,
) {
    if outcome.region.drawn == 0 {
        return;
    }
    // The command buffer is inside the main render pass past the scene
    // draws; this slot's fence wait passed (the mapped region carve
    // holds this frame's uploaded bytes, the counts clamped to the
    // carve's capacity); the scene pipeline is bound with the frame
    // camera pushed (each call site's contract); the buffer and layout
    // are live PipelineState handles (the manifest's Ownership
    // invariant). L3l: the commands ride our chain (the wrappers carry
    // the unsafe inside). L3m (pipelines.rs's own migration — the
    // L3l-4 record's designated collapse): the pipelines' faces are
    // ONE currency with this file now — the binds are same-typed
    // handoffs (the era's conversions DELETED, not accumulated; the L3b
    // truth-up law).
    let region_offset = (slot as u64) * pipes.region_slot_bytes;
    ctx.ffi_device()
        .cmd_bind_vertex_buffers(command, 0, &[pipes.region_vbo], &[region_offset]);
    if world_drawn > 0 {
        ctx.ffi_device().cmd_draw(command, world_drawn, 1, 0, 0);
    }
    if let Some(layer) = foreground.filter(|_| outcome.foreground_drawn > 0) {
        let near_viewport = ftypes::Viewport {
            min_depth: 0.0,
            max_depth: FOREGROUND_MAX_DEPTH,
            ..viewport
        };
        ctx.ffi_device()
            .cmd_set_viewport(command, 0, &[near_viewport]);
        ctx.ffi_device().cmd_push_constants(
            command,
            pipes.scene_layout,
            ftypes::ShaderStageFlags::VERTEX,
            0,
            engine_animation::pod::bytes_of(layer.view_proj),
        );
        ctx.ffi_device()
            .cmd_draw(command, outcome.foreground_drawn, 1, world_drawn, 0);
    }
}

/// Phase 7 — `record` (§4.2(2), the cascade): the pass recording
/// into this slot's command buffer, in the fixed order the module
/// manifest documents — shadow depth → wet mirrored-scene (+barrier)
/// → the scene pass (the post chain's HDR passes or the main pass
/// with the corner scene recorder / region layers) → the shadow
/// readback → timestamps → the capture readback. The per-family
/// record functions (`record_depth_pass`, `record_reflection_pass`,
/// `post_state.record`, `record_corner_scene`) were already
/// extracted (finding 20 Phase B / S2-S4); this phase is the WIRING
/// the design's §5.4 named — the ladder that sequences them and owns
/// the pass-variant branch (the plan's `post` bit) and the overlay
/// draw. `ctx`, `pipes`, and `swapchain` are immutable here: the
/// cascade records through the states; only the frame state's
/// readback handshake bits mutate.
///
/// R1 (review-audit): the cascade RETURNS its copy intents as
/// [`RecordedCaptures`] and no longer marks either readback ready —
/// "recording no longer marks buffers ready itself". The
/// pending-to-ready transition, buffer identity and slot publish
/// ONLY after the queue accepts this command buffer (see
/// [`publish_recorded_captures`], called by [`acquire_to_submit`]
/// after the submission): ending the buffer, resetting the fence and
/// submitting all remain fallible after the recording, and the
/// failure disposition's command-buffer reset plus empty heal
/// submission would leave a record-time `ready` flag vouching for a
/// copy that never executed — the stale-bytes defect.
#[allow(clippy::too_many_arguments)]
pub(super) fn record_command_buffer(
    ctx: &VulkanContext,
    swapchain: &SwapchainState,
    pipes: &PipelineState,
    frames: &mut FrameState,
    frame: &InternalFrame<'_>,
    proxy_sets: Option<[ftypes::DescriptorSet; 3]>,
    slot: usize,
    image_index: u32,
    world_drawn: u32,
    outcome: &mut FrameOutcome,
) -> Result<RecordedCaptures, RendererError> {
    let frame_inputs = &frame.inputs;
    let plan = &frame.plan;
    // R1: the copy intents this cascade records (returned — the
    // recording itself never flips a handshake; the publication is
    // acquire_to_submit's post-submit boundary).
    let mut captures = RecordedCaptures::default();
    // CA-10 fault knob: the RECORD boundary (Phase 7, post-acquire,
    // after the semaphore growth) — a plan armed here fires with
    // nothing recorded and the slot fence still signaled; the
    // release's command-buffer reset covers the mid-recording shape
    // (a failure later in this cascade) identically.
    ctx.check_lifecycle_fault(crate::LifecycleFaultSite::FrameRecord)?;
    let corner_params = frame_inputs.corner_params.as_ref();
    let proxy = frame_inputs.proxy.as_ref();
    let shadowed = frame_inputs.shadowed.as_ref();
    let sky = frame_inputs.sky.as_ref();
    let wet = frame_inputs.wet.as_ref();
    let view_proj = &frame_inputs.view_proj;
    let foreground = frame_inputs.foreground;

    // R11 — the frame's SCENE-VISIBILITY PLANS, computed ONCE per
    // frame for all three independent consumers (the audit's
    // "independently for the camera, light and mirrored camera"),
    // through the retained scratch (the reuse — no steady-state
    // allocation) and the PURE planner. A scene without spatial
    // groups (the flat default, every legacy attach) plans NOTHING:
    // every plan is `None` and every pass draws its landed whole
    // ranges, byte-identical. The plans borrow the scratch's
    // buffers; their last use precedes the readback handshake
    // below, so the later `frames` mutations never overlap the
    // borrow (the disjoint-field discipline the borrow checker
    // proves here).
    let (camera_visibility, light_visibility, mirror_visibility) = match ctx.corner.as_ref() {
        Some(corner) if !corner.groups().is_empty() => {
            let groups = corner.groups();
            let table = corner.stream_table();
            let camera = Some(crate::scene_culling::plan_visible_ranges(
                &mut frames.cull.camera,
                groups,
                table,
                &crate::scene_culling::FrustumPlanes::from_view_proj(view_proj),
            ));
            // The LIGHT's own frustum — the depth pass's caster
            // view (the cascade's matrix, INDEPENDENT of the main
            // camera: an off-camera caster inside the light's view
            // still contributes — the conservative direction).
            let light = shadowed.map(|params| {
                crate::scene_culling::plan_visible_ranges(
                    &mut frames.cull.light,
                    groups,
                    table,
                    &crate::scene_culling::FrustumPlanes::from_view_proj(&params.light_view_proj),
                )
            });
            // The MIRRORED camera — the wet reflection's own view
            // (the planar mirror's matrix over the frame camera,
            // the same pure math `reflection_draw::write_frame`
            // applies to the uniform).
            let mirror = wet.map(|camera| {
                crate::scene_culling::plan_visible_ranges(
                    &mut frames.cull.mirror,
                    groups,
                    table,
                    &crate::scene_culling::FrustumPlanes::from_view_proj(
                        &crate::planar::mirrored_view_projection(
                            &camera.view_proj,
                            corner.ground_plane_y(),
                        ),
                    ),
                )
            });
            (camera, light, mirror)
        }
        _ => (None, None, None),
    };

    // Record.
    let command = frames.command_buffers[slot];
    let framebuffer = swapchain.framebuffers[image_index as usize];
    let extent = swapchain.extent;
    // The clear color (hoisted: the Era-1 post chain's HDR scene
    // pass clears the SAME color the main pass would — the value
    // is identical, only the attachment's format differs).
    let clear_color = corner_params.map_or_else(
        || shadowed.map_or([0.02, 0.02, 0.04, 1.0], |params| params.clear_color()),
        corner::FrameParams::clear_color,
    );
    // L3l: the clear values are MANUAL transcriptions (the L2b law —
    // the union arms are the construction's own; the §4b
    // builder-derived-count check: the clear-value COUNT/pointer pair
    // is stated at the begin-info's construction below, from this
    // array's own len()).
    let clear_values = [
        ftypes::ClearValue {
            color: ftypes::ClearColorValue {
                float32: clear_color,
            },
        },
        ftypes::ClearValue {
            depth_stencil: ftypes::ClearDepthStencilValue {
                depth: 1.0,
                stencil: 0,
            },
        },
    ];

    // Disjoint window-depth intervals (the module-level
    // FOREGROUND_MAX_DEPTH's own comment): the world batch's min
    // depth sits one D16 quantum above the foreground window when
    // a foreground drew.
    let world_min_depth = if outcome.foreground_drawn > 0 {
        FOREGROUND_MAX_DEPTH + 1.0 / 65535.0
    } else {
        0.0
    };
    let viewport = ftypes::Viewport {
        x: 0.0,
        y: 0.0,
        width: extent.width as f32,
        height: extent.height as f32,
        min_depth: world_min_depth,
        max_depth: 1.0,
    };
    let scissor = ftypes::Rect2D {
        extent,
        offset: ftypes::Offset2D { x: 0, y: 0 },
    };

    // The targets were ensured pre-acquire — finding 3's stranded-frame
    // corrective. This comment marks the original call sites (removed).

    // The whole record cascade on this slot's command buffer — the
    // begin is legal because the pool carries RESET_COMMAND_BUFFER and
    // Phase 3's fence wait proved the buffer's previous submission
    // complete; every pipeline, buffer, and descriptor bound below is a
    // live state's own handle (the manifest's Ownership invariant — the
    // owning Renderer holds them for its lifetime); the per-slot mapped
    // writes inside are the fence-gated uploads Phase 3 owns; the
    // sub-recorders carry their own SAFETY notes at their calls. L3l:
    // the frame's own commands ride our chain (the wrappers carry the
    // unsafe inside — the block dies with them); the sub-recorders'
    // ffi faces (shadow_draw/reflection_draw/post_draw — design §8's
    // LAST band) convert at THEIR call edges, named.
    ctx.ffi_device()
        .begin_command_buffer(
            command,
            &ftypes::CommandBufferBeginInfo {
                flags: ftypes::CommandBufferUsageFlags::ONE_TIME_SUBMIT,
                ..Default::default()
            },
        )
        .map_err(|error| RendererError::vk(error, "begin_command_buffer"))?;

    if frames.timestamps_supported {
        ctx.ffi_device()
            .cmd_reset_query_pool(command, frames.timestamp_pool, (slot as u32) * 2, 2);
        ctx.ffi_device().cmd_write_timestamp(
            command,
            ftypes::PipelineStageFlags::TOP_OF_PIPE,
            frames.timestamp_pool,
            (slot as u32) * 2,
        );
    }

    // The 6-F shadow depth pass — recorded BEFORE the main render
    // pass (the pass's final subpass dependency orders the map's
    // writes before the main pass's fragment reads). The extended
    // FrameParams + light matrix are written into this slot's
    // mapped region first (the fence wait above owns the slot).
    if let (Some(corner), Some(shadow_state), Some(params)) =
        (&ctx.corner, &pipes.shadows, shadowed)
    {
        // The sub-recorders below are the LAST band's unsafe fn
        // contracts (shadow_draw — unchanged from the frame's former
        // whole-cascade block; the unsafe stays at THEIR call sites —
        // the frame's own commands ride the wrappers, which carry the
        // unsafe inside).
        unsafe {
            // SAFETY: the frame's recorded commands below reference
            // live handles of the owning states (the manifest's
            // Ownership invariant); this slot's fence wait passed
            // (Phase 3 — the mapped region the params write is
            // disjoint per slot); the sub-recorder's documented
            // contract holds (the shadow state's own SAFETY notes at
            // its calls).
            shadow_state.write_frame(slot, params);
            // L3n (the L3l record's designated collapse — shadow_draw's
            // own migration): the recording face is the ffi
            // transcription's now — the command is a same-typed
            // handoff (the era's conversion DELETED, not accumulated —
            // the L3b truth-up law).
            shadow_state.record_depth_pass(
                ctx,
                command,
                corner,
                slot,
                pipes.shadowed_proxy.as_ref(),
                pipes.proxy.as_ref(),
                ctx.skinned_retained.as_ref(),
                proxy,
                // The main-pass world layer is opaque. Use the exact
                // uploaded prefix, never foreground/HUD or a requested
                // count beyond the slot. HDR does not draw that layer.
                (world_drawn > 0 && !plan.uses.post).then_some((
                    pipes.region_vbo,
                    slot as u64 * pipes.region_slot_bytes,
                    world_drawn,
                )),
                // R11: the LIGHT frustum's plan (None on the flat
                // default — the landed whole-mesh draw).
                light_visibility.as_ref(),
            );
        }
    }

    // The Era-1 wet reflection's mirrored-scene pass (package 7)
    // — recorded BEFORE the scene pass: the mirrored world
    // rendered into this slot's offscreen target (the world-
    // mirror construction, planar.rs's matrix), then the
    // barrier ordering its writes before the ground re-draw's
    // fragment reads inside the scene pass that follows. The
    // ground re-draw itself lands INSIDE whichever scene pass
    // runs (the post branch's or the main one's), after the
    // mesh draws.
    if let (Some(corner), Some(reflection_state), Some(post_state), Some(camera)) =
        (&ctx.corner, &pipes.reflection, &pipes.post, wet)
    {
        // This slot's fence wait passed above (the mirrored params
        // region is disjoint per slot); the command buffer is
        // recording, before the scene pass; the targets were
        // ensured against the live extent and this same HDR pass
        // object after the acquire. L3p/L3q (the L3l-4 row's
        // designated collapse): reflection's command/extent faces and
        // post_draw's HDR pass are the ffi transcription's now — the
        // frame's values are same-typed handoffs (the era's
        // conversions DELETED, the L3b truth-up law). The sub-recorder
        // is an unsafe fn contract — the unsafe stays at its call site
        // (the frame's former whole-cascade block's contract,
        // unchanged).
        unsafe {
            // SAFETY: the mirrored params region is disjoint per slot
            // and this slot's fence wait passed (Phase 3 — the frame
            // flow's ownership discipline); the command buffer is
            // recording; the reflection targets were ensured against
            // the live extent and the same HDR pass object after the
            // acquire (the ensure ladder's contract); the sub-
            // recorder's documented contract holds.
            reflection_state.write_frame(slot, camera);
            reflection_state.record_reflection_pass(
                ctx,
                corner,
                command,
                post_state.hdr_render_pass(),
                slot,
                ftypes::Extent2D {
                    width: extent.width,
                    height: extent.height,
                },
                clear_color,
                corner.reflected_roles(),
                // R11: the MIRRORED camera's plan (None on the flat
                // default — the landed whole reflected roles).
                mirror_visibility.as_ref(),
            );
        }
        // THE B14/R5 DEPTH-PAIR WAW: the barrier's depth entry
        // rides exactly the frames whose scene pass is the HDR
        // one (this wet frame renders through the post chain) —
        // this slot's shared depth image, the same image the
        // reflection pass above just wrote and the HDR scene
        // pass below clears and writes. The ensure ladder above
        // built (or matched) both families' extent targets with
        // the shared bundle on this plan, so the expect is the
        // ensure discipline's own invariant.
        // The barrier's depth entry's contract as above (the
        // sub-recorder is an unsafe fn — the unsafe stays at its
        // call site).
        unsafe {
            // SAFETY: the command buffer is recording (begun above,
            // not yet ended); the shared-depth bundle is live of this
            // device (the ensure ladder built it on this plan — the
            // expect above is the ensure discipline's own invariant);
            // this slot's fence wait passed (Phase 3 — the frame
            // flow's ownership discipline).
            reflection_state.record_read_barrier(
                ctx,
                command,
                slot,
                // L3q: post_draw's shared-depth bundle is the ffi
                // transcription's now — the image is a same-typed
                // handoff (the era's raw seam COLLAPSED).
                plan.depth_pair_waw().then(|| {
                    pipes
                        .shared_depth
                        .as_ref()
                        .expect("a wet+post frame's ensures created the shared depth bundle")
                        .images()[slot]
                }),
            );
        }
    }

    // The Era-1 post chain (package 6): a post frame REPLACES
    // the main render pass with the HDR chain — the scene pass
    // into the offscreen R16G16B16A16 target, the bloom mips,
    // and the composite + tonemap into the acquired swapchain
    // image (post_draw's module header documents the whole
    // sequence and its synchronization). A postless frame takes
    // the main pass below, byte-identical to the pre-package
    // renderer (the post state may exist — the belt check
    // keeps a postless frame off the chain regardless). The
    // branch is the plan's post bit — the scene-pass variant
    // declaration (S3).
    if plan.uses.post
        && let Some(post_state) = &pipes.post
    {
        let inputs = post_draw::PostFrameInputs {
            slot,
            image_index,
            // L3q: post_draw's input faces are the ffi
            // transcription's now — the extent and proxy sets are
            // same-typed handoffs (the era's raw conversions
            // DELETED, the L3b truth-up law; the L3d-4/L3a-3 rows).
            extent,
            clear_color,
            corner_params,
            proxy,
            proxy_sets,
            shadowed,
            sky,
            // The wet receiver's placement, derived once in the
            // plan (the HDR variant here — the post chain's scene
            // pass is the one a wet post frame records through).
            ground: plan.ground,
            // R11: the SAME camera plan the main pass's recorder
            // consumes (one camera, one plan, both variants).
            visible: camera_visibility.as_ref(),
        };
        // The command buffer is recording past the shadow depth
        // pass; this slot's fence wait passed (the uniform writes
        // inside are disjoint per slot); the targets were ensured
        // against the live swapchain after the acquire;
        // `image_index` is the acquired image. L3q: post_draw's
        // recording face is the ffi transcription's — the frame's
        // command is a same-typed handoff; the recorder is an
        // unsafe fn (the unsafe stays at its call site — the
        // frame's former whole-cascade block's contract, unchanged).
        outcome.proxy_draw_calls = unsafe {
            // SAFETY: the command buffer is recording past the shadow
            // depth pass; this slot's fence wait passed (the uniform
            // writes inside are disjoint per slot); the targets were
            // ensured against the live swapchain after the acquire;
            // `image_index` is the acquired image (the ensure
            // discipline's contract; the sub-recorder's documented
            // contract holds).
            post_state.record(ctx, pipes, command, &inputs)
        };
    } else {
        // The main pass begins — L3l: the begin-info is MANUAL (the
        // L2b law — the count/pointer pair stated from the clear
        // array's own len()). L3m (pipelines.rs's own migration — the
        // L3l-4 record's designated collapse): the pipelines'
        // render_pass face is ONE currency with this file now — a
        // same-typed handoff (the era's conversion DELETED; the L3b
        // truth-up law); the framebuffer/extent ride the state's ffi
        // currency same-typed as they already were.
        ctx.ffi_device().cmd_begin_render_pass(
            command,
            &ftypes::RenderPassBeginInfo {
                render_pass: pipes.render_pass,
                framebuffer,
                render_area: scissor,
                clear_value_count: clear_values.len() as u32,
                p_clear_values: clear_values.as_ptr(),
                ..Default::default()
            },
            ftypes::SubpassContents::INLINE,
        );
        ctx.ffi_device().cmd_set_viewport(command, 0, &[viewport]);
        ctx.ffi_device().cmd_set_scissor(command, 0, &[scissor]);
        // The unified corner-scene recorder (finding 20, Phase B):
        // extracts the shared sky/corner/shadowed-ordinary/proxy sequence
        // from the main pass and HDR pass. Returns Some(proxy_calls) when
        // corner-family (shadowed or ordinary) was recorded, None when
        // neither occurred (the else-branch body runs below).
        // L3a-2 (frame.rs's own migration — L3l): scene_record's
        // SceneTargetPipelines is ffi-typed (L3a migrated it wholly);
        // frame.rs's side of the L3a-2 pair (the command + the proxy
        // sets) COLLAPSED at L3l (see the record_corner_scene call).
        // L3m (pipelines.rs's own migration): this module's pipelines'
        // faces COLLAPSED too — the lit/proxy/rain fields below are
        // same-typed handoffs now (the era's conversions DELETED, not
        // accumulated — the L3b truth-up law; pipelines.rs remains
        // their ONE create/destroy owner, unchanged).
        // L3n (shadow_draw's own migration) collapsed the shadowed
        // field's source. L3o (skinned_draw's own migration) collapses
        // the final three reads below: every pipeline face consumed by
        // SceneTargetPipelines is one ffi currency now.
        let targets = scene_record::SceneTargetPipelines {
            // The sky field is a same-typed handoff — the L3a
            // ash→ffi conversion stood here while sky_draw was
            // formerly un-migrated; sky_draw's L3b landing made the producer
            // ffi and the round-trip collapsed (the lead's ruling:
            // the landing that made a conversion stale owns the
            // truth-up).
            sky: pipes.sky.as_ref().map(|s| s.pipeline()),
            lit: Some(pipes.lit_pipeline),
            // L3n (the L3m record's designated collapse — shadow_draw's
            // own migration): the pipeline face is the ffi
            // transcription's now — a same-typed handoff (the era's
            // conversion DELETED, not accumulated — the L3b truth-up
            // law).
            shadowed: pipes.shadows.as_ref().map(|s| s.shadowed(slot).0),
            proxy: Some(pipes.proxy_pipeline),
            // The rain kind's main-pass pipeline (the unlit
            // blended particle object — the third populated
            // kind).
            proxy_rain: Some(pipes.rain_pipeline),
            // L3o (skinned_draw's own migration): the three pipeline
            // faces are the ffi transcription's now — direct handoffs.
            proxy_skinned: pipes.skinned.as_ref().map(|s| s.pipeline()),
            shadowed_proxy_skinned: pipes
                .shadowed_proxy
                .as_ref()
                .map(|s| s.skinned_shadowed_pipeline()),
            shadowed_proxy_vehicle: pipes
                .shadowed_proxy
                .as_ref()
                .map(|s| s.plain_shadowed_pipeline()),
        };
        // The wet receiver's placement (finding 14): the ground
        // re-draw moved INSIDE the scene recorder, between the
        // opaque kinds and the translucent rain kind — the
        // ordered blend (the reflection over the opaque ground,
        // the rain over the reflection). The recorder's own
        // comments document the defect this corrects. The
        // placement is the plan's ground field — derived once
        // (the Main variant on a wet postless frame; the HDR
        // variant routes through the post chain's own recorder).
        let ground = plan.ground;
        // L3l: record_corner_scene is an unsafe fn (the
        // sub-recorder contract — unchanged from the frame's
        // former whole-cascade block; the unsafe stays at its
        // call site; the L3a-2 pair's frame side is same-typed
        // now — see the arguments).
        match unsafe {
            // SAFETY: the whole record call records into this slot's
            // live command buffer (the pool carries
            // RESET_COMMAND_BUFFER and Phase 3's fence wait proved the
            // buffer's previous submission complete); every pipeline,
            // buffer, and descriptor argument is a live state's own
            // handle (the manifest's Ownership invariant — the owning
            // Renderer holds them for its lifetime); the per-slot
            // mapped writes inside are the fence-gated uploads Phase 3
            // owns; the recorder's documented contract holds.
            scene_record::record_corner_scene(
                ctx,
                pipes,
                // L3a-2's COLLAPSE (frame.rs's own migration — L3l):
                // the command buffer and the proxy sets are the ffi
                // transcription's currency now — same-typed handoffs
                // (the L3f-era round-trips DELETED, not accumulated;
                // the L3b truth-up law).
                command,
                slot,
                targets,
                corner_params,
                shadowed,
                sky,
                proxy,
                proxy_sets,
                ground,
                // R11: the CAMERA's plan (None on the flat default —
                // the landed whole material ranges).
                camera_visibility.as_ref(),
            )
        } {
            Some(calls) => {
                outcome.proxy_draw_calls = calls;
                // m3r (the lit-material integration): the
                // DYNAMIC region layers draw on the
                // scene-backed frame too — the stage-A latent
                // defect (a scene-backed frame uploaded the
                // world layer but drew only the corner family)
                // closed. The editor's crate rides the world
                // layer; its room rides the attached lit
                // scene; BOTH halves compose on the one frame.
                // Opaque, depth-tested, backface-culled
                // geometry after the family's opaque draws is
                // order-independent within the pass (the §3.1
                // resident-statics argument); the family's
                // translucent rain kind would blend before the
                // world batch — the named boundary in
                // [`record_region_dynamic_layers`]'s docs. A
                // command-level no-op when the frame's dynamic
                // layers are empty (every scene-backed consumer
                // but the editor hub).
                if outcome.region.drawn > 0 {
                    // L3l: the frame's own commands ride our chain
                    // (the wrappers carry the unsafe inside). L3m
                    // (pipelines.rs's own migration — the L3l-4
                    // record's designated collapse): the pipelines'
                    // scene faces are ONE currency with this file now —
                    // same-typed handoffs (the era's conversions
                    // DELETED; the L3b truth-up law).
                    ctx.ffi_device().cmd_bind_pipeline(
                        command,
                        ftypes::PipelineBindPoint::GRAPHICS,
                        pipes.scene_pipeline,
                    );
                    ctx.ffi_device().cmd_push_constants(
                        command,
                        pipes.scene_layout,
                        ftypes::ShaderStageFlags::VERTEX,
                        0,
                        engine_animation::pod::bytes_of(view_proj),
                    );
                    record_region_dynamic_layers(
                        ctx,
                        pipes,
                        command,
                        slot,
                        viewport,
                        foreground,
                        world_drawn,
                        outcome,
                    );
                }
            }
            None => {
                // The Stage-2 scene_pipeline/region/foreground else-branch body
                // (the non-corner path: static scene + dynamic region/foreground).
                // L3m (pipelines.rs's own migration — the L3l-4 record's
                // designated collapse): the pipelines' faces (the scene
                // pipeline/layout, the overlay pipeline/layout, the
                // scene VBO/IBO) are ONE currency with this file now —
                // same-typed handoffs (the era's conversions DELETED;
                // the L3b truth-up law); the frame's own commands ride
                // our chain.
                ctx.ffi_device().cmd_bind_pipeline(
                    command,
                    ftypes::PipelineBindPoint::GRAPHICS,
                    pipes.scene_pipeline,
                );
                ctx.ffi_device().cmd_push_constants(
                    command,
                    pipes.scene_layout,
                    ftypes::ShaderStageFlags::VERTEX,
                    0,
                    engine_animation::pod::bytes_of(view_proj),
                );
                // §3.1 (IDEA-BOARD): the RESIDENT unlit static
                // range — the context-held device-local buffer an
                // `attach_region_statics` call uploaded ONCE,
                // drawn through the SAME scene pipeline, depth
                // attachment, and camera push-constant as the
                // dynamic layers below (the comparison path; the
                // statics LEAD the world layer). The buffer is
                // bound by handle — swapchain recreations and
                // pipeline replacements rebind it without ever
                // re-uploading the bytes (the retention), and no
                // per-frame write touches it (the statics left
                // the mapped world-layer copy entirely). L3l (the
                // L3h-5 record's designated merge): the retained
                // pair is the ffi transcription's currency now —
                // the bind is a same-typed handoff (the wrapper
                // carries the unsafe inside; the buffer is owned
                // by the context and outlives every pipeline
                // state; the count is the admitted range's
                // triangle-aligned vertex count).
                if let Some(statics) = &ctx.region_statics {
                    ctx.ffi_device()
                        .cmd_bind_vertex_buffers(command, 0, &[statics.buffer], &[0]);
                    ctx.ffi_device()
                        .cmd_draw(command, statics.vertex_count, 1, 0, 0);
                    ctx.note_recorded_draw(RecordedDrawFamily::CameraStatic);
                }
                // The static demonstration scene draws only when the explicit
                // opt-in uploaded it (`scene_index_count > 0`, P3) — an
                // omitted renderer binds nothing and draws nothing here; the
                // scene pipeline below still draws the dynamic region
                // geometry through the same bound state.
                if pipes.scene_index_count > 0 {
                    ctx.ffi_device()
                        .cmd_bind_vertex_buffers(command, 0, &[pipes.scene_vbo], &[0]);
                    ctx.ffi_device().cmd_bind_index_buffer(
                        command,
                        pipes.scene_ibo,
                        0,
                        ftypes::IndexType::UINT32,
                    );
                    ctx.ffi_device()
                        .cmd_draw_indexed(command, pipes.scene_index_count, 1, 0, 0, 0);
                    ctx.note_recorded_draw(RecordedDrawFamily::CameraStatic);
                }

                // The dynamic region layers — the shared draw
                // (the pipeline and camera are bound above for
                // the resident statics; the helper owns the
                // buffer bind and the world/foreground draws).
                record_region_dynamic_layers(
                    ctx,
                    pipes,
                    command,
                    slot,
                    viewport,
                    foreground,
                    world_drawn,
                    outcome,
                );

                // The Era-1 wet reflection's ground re-draw for
                // the NON-CORNER path (the recorder never ran —
                // the corner family's redraw lives inside it
                // now, finding 14; this else-branch keeps the
                // pre-corrective position, after the draws,
                // byte-identical for the static-scene frames).
                // The gate is the plan's wet bit (the frame's
                // explicit declaration). The command buffer is
                // inside the main render pass, past the scene
                // draws; this slot's corner FrameParams region
                // holds the true camera (the frame flow's write).
                // L3p (the L3l-4 row's designated collapse):
                // reflection's recording face is the ffi
                // transcription's now — the command is a same-typed
                // handoff (the era's conversion DELETED, the L3b
                // truth-up law); the sub-recorder is an unsafe fn (the
                // unsafe stays at its call site — the frame's former
                // whole-cascade block's contract, unchanged).
                if plan.uses.wet
                    && let (Some(reflection_state), Some(corner)) = (&pipes.reflection, &ctx.corner)
                {
                    unsafe {
                        // SAFETY: the command buffer is inside the main
                        // render pass, past the scene draws; this slot's
                        // corner FrameParams region holds the true
                        // camera (the frame flow's write); the
                        // sub-recorder's documented contract holds.
                        reflection_state.record_ground_redraw(
                            ctx,
                            corner,
                            command,
                            slot,
                            false,
                            corner.receiver_range(),
                        );
                    }
                }
            }
        }

        if outcome.overlay.drawn > 0 {
            ctx.ffi_device().cmd_bind_pipeline(
                command,
                ftypes::PipelineBindPoint::GRAPHICS,
                pipes.overlay_pipeline,
            );
            ctx.ffi_device().cmd_bind_vertex_buffers(
                command,
                0,
                &[frames.overlay_slots[slot].buffer],
                &[0],
            );
            ctx.ffi_device().cmd_bind_descriptor_sets(
                command,
                ftypes::PipelineBindPoint::GRAPHICS,
                pipes.overlay_layout,
                0,
                // L3j-3's named site COLLAPSED (frame.rs's own
                // migration — L3l): the foundation's set face is
                // the ffi transcription's currency (descriptors.rs
                // migrated at L3j) and this file's bind is ffi now
                // — a same-typed handoff (the L3j-era raw handle
                // DELETED, not accumulated; the L3b truth-up law).
                // L3m: the overlay layout is a same-typed handoff now
                // (pipelines.rs's own migration — the L3l-4 record's
                // designated collapse).
                &[ctx.descriptors.set],
                &[],
            );
            ctx.ffi_device()
                .cmd_draw(command, outcome.overlay.drawn, 1, 0, 0);
            ctx.note_recorded_draw(RecordedDrawFamily::Overlay);
        }

        // The Era-1 wet reflection's ground re-draw inside the
        // MAIN pass moved INTO the scene recorder (finding 14:
        // between the opaque kinds and the translucent rain
        // kind — the ordered blend; see the recorder's comments
        // and the GroundRedrawPass::Main argument above). The
        // non-corner else-branch keeps its own call above. The
        // mirrored-scene pass and its barrier preceded this pass
        // (the frame flow's recording order, above the post
        // branch).

        ctx.ffi_device().cmd_end_render_pass(command);
    }
    // The 6-F known-answer readback: after the main pass the
    // shadow map sits in SHADER_READ — transition to TRANSFER_SRC
    // and copy the recording slot's map into the mapped buffer
    // (the submission fence proves the copy complete before
    // `take_shadow_map_capture` reads it). The handshake lives in
    // the frame state (replacement-safe). The request is consumed
    // ONLY when the frame actually ran the depth pass — the SAME
    // triple the depth-pass block above requires (corner scene,
    // shadow state, shadowed params) — so a plain frame leaves
    // `pending` untouched and the next shadowed frame records it
    // (the capture survives deferred frames until a frame
    // actually produces the map; the old-layout declaration
    // SHADER_READ below is then always the depth pass's final
    // layout, never a stale one).
    if frames.shadow_readback.pending
        && let (Some(_), Some(shadow_state), Some(_)) = (&ctx.corner, &pipes.shadows, shadowed)
    {
        // L3n (the L3l record's designated collapse — shadow_draw's
        // own migration): the recording face is the ffi transcription's
        // now — the command is a same-typed handoff (the era's
        // conversion DELETED); the sub-recorder is an unsafe fn (the
        // unsafe stays at its call site — the frame's former
        // whole-cascade block's contract, unchanged).
        unsafe {
            // SAFETY: the command buffer is recording (the main pass
            // ended above — the readback records after it, inside the
            // same buffer); the shadow map's write (the depth pass
            // above) is ordered before this copy by the pass's final
            // subpass dependency; the shadow state's handles are live
            // of this device (the manifest's Ownership invariant); the
            // sub-recorder's documented contract holds.
            shadow_state.record_readback(ctx, command, slot);
        }
        // R1: the intent returns — the readback's pending→ready
        // transition, buffer identity and slot publish only after
        // the queue accepts this command buffer
        // (publish_recorded_captures); the base flipped all three
        // HERE, before the fallible end/reset/submit chain, so a
        // recovered pre-submit failure left `ready` vouching for
        // a copy the reset discarded (the heal submission's empty
        // fence signal made the take read stale or never-written
        // bytes as success). L3n (the L3e-2 record's held edge —
        // shadow_draw's own migration): the readback buffer is the
        // ffi transcription's currency on BOTH sides now — the
        // publication is a same-typed handoff (the era's vk-face
        // hold DELETED, the L3b truth-up law); the state's ffi
        // handshake field converts no more.
        captures.shadow = Some(shadow_state.readback_buffer());
    }
    if frames.timestamps_supported {
        ctx.ffi_device().cmd_write_timestamp(
            command,
            ftypes::PipelineStageFlags::BOTTOM_OF_PIPE,
            frames.timestamp_pool,
            (slot as u32) * 2 + 1,
        );
    }
    // The bounded frame-capture readback (the orientation
    // corrective's evidence path): after the render pass the image
    // sits in PRESENT_SRC — transition to TRANSFER_SRC, copy the
    // whole image into the mapped buffer, and transition back, all
    // inside this frame's own command buffer so the submission
    // fence proves the copy complete before `take_capture` reads.
    // The record-time guard (the post-orientation hardening + the
    // cache-validation corrective): the acquire path may have
    // recreated the swapchain AFTER the pre-acquire preparation —
    // a destination mismatched in extent, format, OR transfer-
    // source capability is never copied into; the capture is
    // DROPPED (a typed, observable drop) and the frame renders
    // normally.
    if frames.capture.pending {
        if frames.capture.matches(
            extent.width,
            extent.height,
            swapchain.format,
            swapchain.transfer_src_supported,
        ) {
            // L3l (the L3e-2 row's designated collapse — frame.rs's
            // own migration): the capture destination buffer is the
            // ffi transcription's currency on BOTH sides now
            // (capture.rs migrated at L3e; this file is ffi now) —
            // the copy/buffer-barrier edges are same-typed handoffs
            // (the L3e-era vk round-trips DELETED, not accumulated;
            // the L3b truth-up law). The state's images/locale read
            // value-identically (the L3f-1 collapse). The barrier/
            // copy constructions are MANUAL (the L2b law — the
            // §4b builder-derived-count check: every count below is
            // a stated literal or the region slice's own len() at
            // the wrapper's call).
            let image = swapchain.images[image_index as usize];
            let subresource = ftypes::ImageSubresourceRange {
                aspect_mask: ftypes::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            };
            let to_transfer = ftypes::ImageMemoryBarrier {
                old_layout: ftypes::ImageLayout::PRESENT_SRC_KHR,
                new_layout: ftypes::ImageLayout::TRANSFER_SRC_OPTIMAL,
                image,
                subresource_range: subresource,
                src_access_mask: ftypes::AccessFlags::COLOR_ATTACHMENT_WRITE,
                dst_access_mask: ftypes::AccessFlags::TRANSFER_READ,
                src_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
                dst_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
                ..Default::default()
            };
            ctx.ffi_device().cmd_pipeline_barrier(
                command,
                ftypes::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                ftypes::PipelineStageFlags::TRANSFER,
                ftypes::DependencyFlags::empty(),
                &[],
                &[],
                &[to_transfer],
            );
            let copy = ftypes::BufferImageCopy {
                buffer_offset: 0,
                buffer_row_length: 0,
                buffer_image_height: 0,
                image_subresource: ftypes::ImageSubresourceLayers {
                    aspect_mask: ftypes::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                },
                image_offset: ftypes::Offset3D { x: 0, y: 0, z: 0 },
                image_extent: ftypes::Extent3D {
                    width: extent.width,
                    height: extent.height,
                    depth: 1,
                },
            };
            ctx.ffi_device().cmd_copy_image_to_buffer(
                command,
                image,
                ftypes::ImageLayout::TRANSFER_SRC_OPTIMAL,
                frames.capture.buffer,
                &[copy],
            ); // The transfer write must be visible to the host reader.
            // The buffer is HOST_VISIBLE|HOST_COHERENT (create_mapped_buffer),
            // so no explicit invalidate is needed — the barrier establishes
            // the availability/visibility dependency.
            let buffer_barrier = ftypes::BufferMemoryBarrier {
                src_access_mask: ftypes::AccessFlags::TRANSFER_WRITE,
                dst_access_mask: ftypes::AccessFlags::HOST_READ,
                // L3l: the same ffi capture destination handle as
                // the copy above — same-typed handoff now (the
                // L3e-era conversion DELETED).
                buffer: frames.capture.buffer,
                offset: 0,
                size: frames.capture.byte_len as ftypes::DeviceSize,
                src_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
                dst_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
                ..Default::default()
            };
            ctx.ffi_device().cmd_pipeline_barrier(
                command,
                ftypes::PipelineStageFlags::TRANSFER,
                ftypes::PipelineStageFlags::HOST,
                ftypes::DependencyFlags::empty(),
                &[],
                &[buffer_barrier],
                &[],
            );
            let to_present = ftypes::ImageMemoryBarrier {
                old_layout: ftypes::ImageLayout::TRANSFER_SRC_OPTIMAL,
                new_layout: ftypes::ImageLayout::PRESENT_SRC_KHR,
                image,
                subresource_range: subresource,
                src_access_mask: ftypes::AccessFlags::TRANSFER_READ,
                dst_access_mask: ftypes::AccessFlags::empty(),
                src_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
                dst_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
                ..Default::default()
            };
            ctx.ffi_device().cmd_pipeline_barrier(
                command,
                ftypes::PipelineStageFlags::TRANSFER,
                ftypes::PipelineStageFlags::BOTTOM_OF_PIPE,
                ftypes::DependencyFlags::empty(),
                &[],
                &[],
                &[to_present],
            );
            // R1: the intent returns — the publication (the
            // pending→ready transition and the slot) is the
            // post-submit boundary's, never the recording's (the
            // base's `:2691-2693` flips; the same stale-bytes
            // defect as the shadow family's).
            captures.color = true;
        } else {
            // The prepared destination does not match the image
            // being recorded (the swapchain changed mid-frame —
            // its extent, format, or transfer-source capability):
            // drop the request — never copy into a mismatched or
            // unsupported destination — and record the typed,
            // observable drop.
            frames.capture.pending = false;
            frames.capture.last_refusal = Some(RendererError::CaptureDropped(format!(
                "the swapchain changed between the capture preparation and the \
                     recording (extent {}×{}, format {:?}, transfer-src {})",
                extent.width,
                extent.height,
                // L3l + the residue sweep: the state's format field
                // is the ffi transcription; the refusal message
                // renders the SAME registry bits through its
                // ash-compatible Debug rendering (the text stays
                // byte-identical).
                swapchain.format,
                swapchain.transfer_src_supported
            )));
        }
    }
    ctx.ffi_device()
        .end_command_buffer(command)
        .map_err(|error| RendererError::vk(error, "end_command_buffer"))?;
    Ok(captures)
}
