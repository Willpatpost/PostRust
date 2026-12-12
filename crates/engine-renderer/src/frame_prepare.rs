//! Frame preparation module — Phase A of architectural split (finding 20).
//!
//! Extracted from `render_frame` in vulkan.rs: the preparation phase
//! handles swapchain state checks, lazy state initialization, and target
//! creation BEFORE acquire. This isolation enables:
//!
//! - Finding 3's correction: fallible target preparation before acquire,
//!   so allocation failures don't strand acquired images or signaled
//!   semaphores.
//! - Finding 6's correction: preparation against the replacement
//!   swapchain generation ensures all variants (sky, HDR, reflection)
//!   exist on the first frame after recreation.
//!
//! The seam: acquire, submit, and present remain in the frame coordinator
//! (`render_frame`). The preparation function only handles pre-acquire
//! state that must succeed before any synchronization object is touched.
//! The coordinator owns the OUTCOME FLAGS: `prepare_frame` /
//! `prepare_after_recreation` report `Deferred`/`Recreated`/`Proceeded`,
//! and `render_frame` sets `FrameOutcome::{deferred, recreated}` from
//! those arms — the public poll-and-retry contract
//! (`FrameResult::deferred`, `FrameResult::recreated`) must survive any
//! future reshaping of this seam.
//!
//! **Stage S3 (P4 D2 §4.2/§4.4):** the per-frame pass uses arrive as
//! the frame's EXPLICIT declaration — the [`FramePlan`] carried by the
//! [`InternalFrame`] — instead of the positional
//! `Option`/slice parameters each preparation path re-threaded. The
//! lazy-ensure dispatcher and the extent-target ensures below read
//! the plan's bits; the ONE derivation lives in `frame_plan` (at the
//! `InternalFrame` construction since A04), and this module's two
//! entry points are two of its three consumers (the third is
//! `prepare_frame`'s own `Recreated`-arm re-entry).
//!
//! **Stage A04 (P4 D2 §3.4):** the parameter set collapsed to the
//! four owning states plus the two §3.4 values — [`FramePolicy`]
//! (construction-time config, `Copy`) and [`InternalFrame`] (the
//! validated input bundle carrying the plan). The request-side
//! `capture_pending` bit stays a LIVE read — `frames.capture.pending`
//! is prepare-mutable (a refused capture ensure clears it
//! mid-frame), so freezing it in the plan would change the
//! refused-capture-then-recreate path's behavior; it is read at
//! entry here (the same value the caller passed per call before the
//! collapse — nothing runs between the call and the entry).

use crate::vulkan::ffi::types as ftypes;
use crate::vulkan::frame::{FramePolicy, InternalFrame};
use crate::vulkan::frame_plan::FramePlan;
use ash::vk;

/// Result of the preparation phase, indicating what action the frame
/// coordinator should take next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FramePreparationResult {
    /// The drawable was unavailable or probing is pending — defer the
    /// frame without touching synchronization state.
    Deferred,
    /// The swapchain was recreated — the caller must re-run preparation
    /// against the replacement generation.
    Recreated,
    /// Preparation succeeded — proceed to acquire.
    Proceeded,
}

/// Prepares the frame against the active swapchain generation and shared
/// attachment ownership code (findings 3-8).
///
/// This is Phase A of finding 20: extract preparation against the active
/// swapchain generation and the shared attachment ownership code touched
/// by findings 3-8. Leave acquire, submit and present in the frame
/// coordinator.
///
/// The function handles:
/// - Minimized/zero-capability surface deferral
/// - Surface probing and recreation decisions
/// - Lazy state initialization (`pipes.ensure_frame_targets_and_resources`)
/// - Swapchain recreation and state re-initialization
/// - Pre-acquire target creation (post, reflection)
/// - Capture resource preparation
///
/// The `FrameOutcome` is updated with `deferred` and `recreated` flags
/// exactly as they were set in the original `render_frame` body.
///
/// # Return
///
/// - `FramePreparationResult::Deferred` if the frame should be skipped
///   (minimized, probing, or recreate pending)
/// - `FramePreparationResult::Recreated` if swapchain was rebuilt and
///   the caller must run the same preparation again
/// - `FramePreparationResult::Proceeded` if preparation succeeded and
///   acquire can proceed
///
/// # Safety
///
/// All Vulkan operations happen while the context and states are valid.
/// The caller must ensure no synchronization state (fences, semaphores)
/// is modified until this function returns.
pub(crate) fn prepare_frame(
    ctx: &mut crate::vulkan::VulkanContext,
    swapchain: &mut crate::vulkan::SwapchainState,
    pipes: &mut crate::vulkan::PipelineState,
    frames: &mut crate::vulkan::FrameState,
    policy: FramePolicy,
    frame: &InternalFrame<'_>,
) -> Result<FramePreparationResult, crate::vulkan::RendererError> {
    let slot = frames.frame_slot;
    let window_size = frame.inputs.window_size;
    let plan = &frame.plan;
    // The request-side capture bit — a LIVE read at entry (see the
    // module docs: the value the caller passed per call before A04;
    // prepare-mutable below, never frozen in the plan).
    let capture_pending = frames.capture.pending;

    // Minimized windows report a zero extent — present nothing.
    if window_size.0 == 0 || window_size.1 == 0 {
        frames.surface_probe_pending = true;
        return Ok(FramePreparationResult::Deferred);
    }

    // A minimized or transitioning surface can report zero-sized
    // capabilities while the application-side window size stays stale
    // and nonzero (Win32: currentExtent and min/max all 0) — the
    // drawable is temporarily unavailable. Defer the whole frame BEFORE
    // any recreation trigger: no swapchain is created, destroyed, or
    // retried and no error is raised; rendering resumes when the
    // surface reports a valid extent again (correction of the 1×1
    // fabrication defect, VUID-VkSwapchainCreateInfoKHR-pNext-07781,
    // found on the rig 2026-10-20).
    let size_changed = swapchain.requested_size != window_size;
    if size_changed || frames.surface_probe_pending || frames.needs_recreate {
        let extent = crate::vulkan::drawable_extent(ctx, window_size)?;
        if crate::vulkan::surface_probe_decision(
            frames.surface_probe_pending || size_changed,
            frames.needs_recreate,
            extent.is_some(),
        ) == crate::vulkan::SurfaceProbeDecision::ProbeDeferred
        {
            frames.surface_probe_pending = true;
            return Ok(FramePreparationResult::Deferred);
        }
        frames.surface_probe_pending = false;
        // A changed application request triggers one recreation even on a
        // surface with a fixed extent. The new swapchain records that request.
        frames.needs_recreate |= size_changed || extent != Some(swapchain.extent);
    }

    // Ensure all lazy frame state before any acquire or recreation
    // decision — the pre-acquire preparation discipline (finding 3's
    // stranded-frame corrective, and finding 6's replacement-variant
    // completeness). Each ensure_* is idempotent (an existence check),
    // so calling it twice (before and after recreation) is safe. The
    // uses arrive as the frame's plan (S3: the ONE derivation, this
    // and the two re-run sites below its three consumers). P5 §1.3:
    // the policy's arena caps ride along — the carves size by the
    // plan's demand counts under them.
    // R10: the ladder takes the frame slots' FENCES — the growth
    // window's shared drain waits them (the pose tier's set rewrite,
    // the versioned arenas' pressure arm), never the device.
    pipes.ensure_frame_targets_and_resources(
        ctx,
        swapchain,
        slot,
        plan,
        policy,
        &frames.in_flight,
    )?;

    // A previous present reported suboptimal — recreate before drawing
    // (verification requirement: suboptimal must eventually trigger
    // recreation).
    if crate::vulkan::consume_recreate(&mut frames.needs_recreate) {
        crate::vulkan::recreate_swapchain(ctx, swapchain, pipes, frames, window_size, policy)?;
        // The generation that draws carries every active variant —
        // calling the helper here ensures sky, reflection, and HDR
        // variant pipelines exist on the new generation (finding 6).
        // The plan is the SAME declaration re-consumed (S3: one
        // derivation, this is the second consumer).
        // R10: the ladder takes the frame slots' FENCES — the growth
        // window's shared drain waits them (the pose tier's set rewrite,
        // the versioned arenas' pressure arm), never the device.
        pipes.ensure_frame_targets_and_resources(
            ctx,
            swapchain,
            slot,
            plan,
            policy,
            &frames.in_flight,
        )?;
        return Ok(FramePreparationResult::Recreated);
    }

    // The capture readback's destination buffer, prepared BEFORE any
    // acquire or fence reset (the post-orientation hardening's
    // frame-sync rule): a refusal here touches no synchronization
    // state, so it can never leave a fence reset-but-unsignaled or an
    // acquired image's semaphore unconsumed. A refused capture
    // (unsupported format, no TRANSFER_SRC, sizing overflow) is NOT a
    // frame error — the request is dropped, recorded as the last
    // refusal, and the frame renders normally; a later request can
    // try again. Deferred frames keep the request alive for the next
    // frame that records.
    if capture_pending && let Err(error) = frames.capture.ensure(ctx, swapchain) {
        frames.capture.pending = false;
        frames.capture.last_refusal = Some(error);
    }

    // The Era-1 post chain's and the wet reflection's extent-bound
    // targets: prepared HERE — BEFORE the slot-fence wait, the fence
    // reset, and the acquire (finding 3's stranded-frame corrective,
    // the capture-ensure discipline above): the swapchain's extent
    // and views are equally live at this point (only a recreation
    // can change them, and every recreation site precedes this
    // block), so a target-creation failure returns with every sync
    // object untouched — no reset-but-unsignaled fence, no signaled
    // acquire semaphore left unconsumed. A rebuild releases the old
    // bundle only when the extent or view set changed, which only a
    // recreation (already device-idle) can cause — the rebuild-safety
    // proof in post_draw's module header. The swapchain generation
    // replaces the view handle for cache invalidation (corrective
    // finding 7): Vulkan permits handle reuse, so a numerical view
    // handle could recur after destruction. S3: the duplicated
    // post/wet target pair this path and the out-of-date path each
    // carried is ONE helper now (`ensure_extent_targets`), driven by
    // the plan's bits.
    ensure_extent_targets(ctx, pipes, swapchain, plan)?;

    Ok(FramePreparationResult::Proceeded)
}

/// Re-runs preparation after a swapchain recreation (out-of-date arm).
///
/// This is the reusable helper for the out-of-date inline recreation
/// path. It:
/// 1. Re-creates the swapchain
/// 2. Re-ensures all lazy frame state
/// 3. Re-runs post/target and capture preparation
///
/// The caller must have already detected OUT_OF_DATE and handled the
/// probe decision.
///
/// # Return
///
/// - `FramePreparationResult::Recreated` if swapchain was rebuilt
/// - `FramePreparationResult::Deferred` if probe decision is deferred
/// - `FramePreparationResult::Proceeded` if preparation succeeded
pub(crate) fn prepare_after_recreation(
    ctx: &mut crate::vulkan::VulkanContext,
    swapchain: &mut crate::vulkan::SwapchainState,
    pipes: &mut crate::vulkan::PipelineState,
    frames: &mut crate::vulkan::FrameState,
    policy: FramePolicy,
    frame: &InternalFrame<'_>,
) -> Result<FramePreparationResult, crate::vulkan::RendererError> {
    let window_size = frame.inputs.window_size;
    let plan = &frame.plan;
    // The request-side capture bit — a LIVE read at entry (the same
    // value the caller passed per call before A04; see the module
    // docs for why it is never frozen in the plan).
    let capture_pending = frames.capture.pending;
    // The out-of-date inline recreation ALSO probes first (the
    // batch-3 review's directive: every recreation path checks
    // surface availability before recreating) — a mid-transition
    // surface must not be recreated into. Unavailable: PRESERVE
    // the already-signaled slot fence (vkWaitForFences does not
    // consume a signaled fence — it stays signaled until the next
    // submission's owner resets it, so the next frame's wait
    // passes and every images_in_flight reference stays valid;
    // destroying and recreating the fence here would leave
    // per-image references to a dead handle — the review's fence
    // finding), latch the deferral hint, PRESERVE the recreation
    // intent, and defer. No image was acquired, so no semaphore
    // waits.
    if crate::vulkan::surface_probe_decision(
        false,
        true,
        crate::vulkan::drawable_extent(ctx, window_size)?.is_some(),
    ) == crate::vulkan::SurfaceProbeDecision::ProbeDeferred
    {
        crate::vulkan::mark_suboptimal(&mut frames.needs_recreate);
        frames.surface_probe_pending = true;
        return Ok(FramePreparationResult::Deferred);
    }

    crate::vulkan::recreate_swapchain(ctx, swapchain, pipes, frames, window_size, policy)?;

    // The generation that draws carries every active variant —
    // re-running the state-ensure helper here creates sky,
    // reflection, and the HDR variant pipelines on the new
    // generation (finding 6: the replacement replicates only
    // proxy/indirect/shadow/post; without this call the first
    // frame after THIS recreation silently skips sky and wet
    // passes). The plan is the SAME declaration re-consumed (S3:
    // one derivation, this is the third consumer).
    let slot = frames.frame_slot;
    // R10: the ladder takes the frame slots' FENCES — the growth
    // window's shared drain waits them (the pose tier's set rewrite,
    // the versioned arenas' pressure arm), never the device.
    pipes.ensure_frame_targets_and_resources(
        ctx,
        swapchain,
        slot,
        plan,
        policy,
        &frames.in_flight,
    )?;

    // The targets were ensured pre-acquire against the OLD
    // generation — repeat preparation against the replacement
    // before retrying the out-of-date acquire (finding 3's
    // stranded-frame corrective; the same frame-sync discipline,
    // still before any acquire of the new chain). The swapchain
    // generation replaces the view handle for cache invalidation
    // (corrective finding 7). S3: the duplicated post/wet target
    // pair this path and prepare_frame each carried is ONE helper
    // now (`ensure_extent_targets`), driven by the plan's bits.
    ensure_extent_targets(ctx, pipes, swapchain, plan)?;
    // The capture ensure is repeated here too (the same frame-sync
    // discipline: a failure here cannot strand a frame). NOTE the
    // position: THIS path ensures the capture destination AFTER the
    // extent targets where `prepare_frame` ensures it BEFORE them —
    // the order is observable through the refusal state when a
    // later fatal ensure fails (a refused capture records
    // `last_refusal` and clears `pending`; an extent-target failure
    // errors the frame), so each path keeps its own documented
    // order rather than sharing one folded sequence.
    if capture_pending && let Err(error) = frames.capture.ensure(ctx, swapchain) {
        frames.capture.pending = false;
        frames.capture.last_refusal = Some(error);
    }

    Ok(FramePreparationResult::Proceeded)
}

/// The extent-bound target ensures the frame's post and wet passes
/// need — ONE implementation for both preparation paths (P4 D2
/// §4.4, stage S3): the post chain's HDR/bloom/framebuffer bundle
/// and the wet reflection's offscreen mirrored-scene target, both
/// rebuilt only when the swapchain's extent or view generation
/// changed (which only a recreation — already device-idle — can
/// cause; the rebuild-safety proofs live in the owning modules'
/// headers). Before S3 this pair existed twice, verbatim, in
/// `prepare_frame` and `prepare_after_recreation`.
///
/// THE B14/R5 COORDINATED STALE RELEASE (the shared-depth
/// ownership rule): both families' framebuffers bind views of the
/// SHARED per-slot depth images (the aliasing), so a stale-key
/// release must take the families' bundles FIRST — their
/// framebuffers and their own depth views — and the shared images
/// LAST; no family may release its own stale bundle unilaterally
/// (the other family's framebuffers could still hold views of the
/// images being destroyed). The three releases below run in exactly
/// that order on the same key, before either family's build.
///
/// The CAPTURE destination ensure deliberately stays OUT (each path
/// calls it at its own position — `prepare_frame` before this pair,
/// `prepare_after_recreation` after it; the order difference is
/// observable through the capture refusal state when a later fatal
/// ensure fails, so folding it in would change one path's
/// behavior).
fn ensure_extent_targets(
    ctx: &mut crate::vulkan::VulkanContext,
    pipes: &mut crate::vulkan::PipelineState,
    swapchain: &crate::vulkan::SwapchainState,
    plan: &FramePlan,
) -> Result<(), crate::vulkan::RendererError> {
    // L3l (the L3f-1 row's consumer edges — frame.rs's migration): the
    // swapchain state's extent/views/depth_format fields are the ffi
    // transcription's now. L3p (the L3l-3 row's designated reflection
    // edge): reflection's faces flipped with its own migration — its
    // extent/depth_format are same-typed handoffs now (the era's
    // conversions DELETED, the L3b truth-up law). post_draw's faces
    // HOLD (the LAST band's closer): its extent converts at THIS
    // function's named edge (value-identical raw handoff; the extent's
    // u32 fields carry the same bits either way).
    let extent = vk::Extent2D {
        width: swapchain.extent.width,
        height: swapchain.extent.height,
    };
    let reflection_extent = ftypes::Extent2D {
        width: swapchain.extent.width,
        height: swapchain.extent.height,
    };
    // THE B14/R5 COORDINATED STALE RELEASE: post bundle, reflection
    // bundle, then the shared depth images (every family framebuffer
    // and depth view dies before the images it views — the
    // object-lifetime rule the sharing makes load-bearing). All
    // three keys move together (only a recreation changes them), so
    // this is all-or-nothing per recreation; a no-op on the steady
    // key.
    if let Some(post_state) = &mut pipes.post {
        post_state.release_stale_targets(ctx, extent, swapchain.generation);
    }
    if let Some(reflection_state) = &mut pipes.reflection {
        reflection_state.release_stale_targets(ctx, reflection_extent, swapchain.generation);
    }
    if let Some(shared_depth) = &mut pipes.shared_depth {
        shared_depth.release_if_stale(
            ctx,
            (swapchain.extent.width, swapchain.extent.height),
            swapchain.generation,
        );
    }
    if plan.uses.post
        && let Some(post_state) = &mut pipes.post
    {
        // The views ride the SWAPCHAIN STATE'S cached ash mirror
        // (the review HIGH's fix — the f70445e form still allocated
        // on every POST frame before the ensure-key early return):
        // the mirror is rebuilt ONLY at recreation (alongside the
        // ffi views it mirrors), so NO frame path allocates — neither
        // the steady ordinary frame NOR the post frame's warmed gate.
        // The ash era passed &swapchain.views by reference (zero
        // allocations); the ZERO-ALLOCATION DISCIPLINE (AGENTS.md
        // priority 6) holds on every path.
        post_state.ensure_targets(
            ctx,
            extent,
            &swapchain.views_ash,
            swapchain.generation,
            &mut pipes.shared_depth,
        )?;
    }
    if plan.uses.wet
        && let (Some(post_state), Some(reflection_state), Some(corner)) =
            (&pipes.post, &mut pipes.reflection, ctx.corner.as_ref())
    {
        reflection_state.ensure_targets(
            ctx,
            reflection_extent,
            corner,
            // HELD (post_draw's face): the HDR pass rides the post
            // state's ash-typed object (the LAST band's closer owns
            // the flip).
            post_state.hdr_render_pass(),
            swapchain.generation,
            // L3p: the depth format is a same-typed handoff now (the
            // era's conversion DELETED).
            swapchain.depth_format,
            &mut pipes.shared_depth,
        )?;
    }
    Ok(())
}
