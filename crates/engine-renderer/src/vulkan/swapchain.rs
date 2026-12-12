//! Swapchain and presentation (P4 S4 — design §5.1's swapchain row):
//! the swapchain with its per-image depth attachments and framebuffers,
//! extent clamping and surface-availability probing, the monotonic
//! generation counter, recreation (format-gated pipeline replacement
//! included), and the suboptimal/out-of-date recreation handshake
//! helpers. Pure move from vulkan.rs (stage S4); no logic changed —
//! only location and visibility.
//!
//! L3f (the seam-collapse landing — design §5/§8): the module's Vulkan
//! calls ride the hand-rolled chain end to end — the surface capabilities
//! probes on `ctx.surface_loader` (the ash `surface_ext` loader died),
//! the swapchain lifecycle on `ctx.swapchain_loader` (the ash
//! `swapchain_ext` seam field died), the device surface on
//! `ctx.ffi_device()` — every count/pointer pair stated explicitly (the
//! L2b standing law). **L3l (the frame migration — the L3f-1 row's
//! designated collapse point):** the pub face COLLAPSED — `SwapchainState`'s
//! vk-typed fields flipped to the ffi transcriptions (frame.rs's own
//! migration was the inventory's named landing for the field currency);
//! the boundary conversions at the frame/pipelines/renderer/capture edges
//! are value-identical same-typed handoffs now (the L3b truth-up law —
//! deleted, not accumulated). The ONE creation-input face that stays vk:
//! `new`'s format/color_space/render_pass/depth_format params — their
//! upstreams (`pick_surface_format`'s return, `PipelineState.render_pass`,
//! the config depth pick) hold vk faces until their own migrations (the
//! L3f-1 record's clause), each converting ONCE at this module's head
//! (named, value-identical). Behavior is byte-identical: every flip is a
//! value-identical raw transcription of the same bits.

use ash::vk;
use ash::vk::Handle;

use super::RendererError;
use super::context::{VulkanContext, pick_surface_format};
use super::ffi::types as ftypes;
use super::frame::{FramePolicy, FrameState};
use super::pipelines::PipelineState;
use super::resources::find_memory_type;
use crate::config::{
    CaptureSurfacePreference, CompositeAlphaChoice, FRAMES_IN_FLIGHT, OutputAlphaObligation,
    PresentModePreference, resolve_composite_alpha, resolve_present_mode,
};

/// Swapchain + attachments + framebuffers. Recreated on resize,
/// out-of-date, and suboptimal-present.
pub(crate) struct SwapchainState {
    pub swapchain: ftypes::SwapchainKHR,
    /// Last drawable size requested by the application. A surface can pin
    /// or clamp its actual extent to a different size.
    pub(super) requested_size: (u32, u32),
    /// The raw swapchain images (framebuffer-owner side of the views —
    /// kept for the bounded frame-capture readback, which copies the
    /// presented image; the swapchain itself owns their lifetime).
    pub images: Vec<ftypes::Image>,
    pub views: Vec<ftypes::ImageView>,
    /// The ASH-currency mirror of `views` — the un-migrated post/
    /// reflection targets' face (their ensure paths take
    /// `&[vk::ImageView]`). CACHED, rebuilt ONLY at recreation (the
    /// build below), so the per-frame conversion allocates NOTHING
    /// (the L3l review's HIGH: even the post frame's ensure-key early
    /// return must not pay a collection). A named seam (design §9)
    /// collapsing at post_draw/reflection_draw's own migrations; the
    /// values are the identical raw bits (the L2a parity battery).
    pub(super) views_ash: Vec<vk::ImageView>,
    pub framebuffers: Vec<ftypes::Framebuffer>,
    /// One depth attachment per swapchain image (corrective finding A):
    /// two in-flight submissions render into different images, so they
    /// never share depth state.
    pub depth_images: Vec<ftypes::Image>,
    pub depth_memories: Vec<ftypes::DeviceMemory>,
    pub depth_views: Vec<ftypes::ImageView>,
    pub extent: ftypes::Extent2D,
    pub format: ftypes::Format,
    pub present_mode: ftypes::PresentModeKHR,
    /// R3 (review-audit): the NEGOTIATED composite-alpha row — the
    /// mode every creation requested through
    /// [`resolve_composite_alpha`] plus the output-alpha obligation
    /// it imposes (observable; the run summary reports the mode's
    /// name). The dead-state value is the base's unconditional
    /// request, overwritten by every successful `build`.
    pub composite_alpha: CompositeAlphaChoice,
    pub image_count: u32,
    pub depth_format: ftypes::Format,
    /// Whether the surface's swapchain images support TRANSFER_SRC
    /// usage (the frame-capture readback path; requested at creation
    /// whenever supported).
    pub transfer_src_supported: bool,
    /// Monotonic generation for cache invalidation (corrective finding 7).
    /// Vulkan permits handle reuse, so a numerical view handle could
    /// recur after destruction. The generation increases forever so
    /// retired generations' keys can never recur.
    pub generation: u64,
}

impl SwapchainState {
    /// `depth_format` is chosen once by the owning renderer and shared
    /// with the pipeline state, so the render pass and the depth
    /// attachments cannot drift apart (corrective finding F).
    /// `old_swapchain` is set during recreation: creating the replacement
    /// while the current swapchain still owns the native window is the
    /// documented `VkSwapchainCreateInfoKHR::oldSwapchain` flow — without
    /// it, native-window platforms (Win32) fail with
    /// ERROR_NATIVE_WINDOW_IN_USE_KHR, found on the lead's rig when
    /// maximizing (corrective follow-up, 2026-10-20). Null for a fresh
    /// renderer.
    ///
    /// L3l (the L3f-1 collapse): `old_swapchain` is the state's own
    /// currency now (the field flipped). The four creation-input params
    /// keep their vk face (the L3f-1 record's clause — their upstreams
    /// hold vk faces until their own migrations: `pick_surface_format`'s
    /// return, `PipelineState::render_pass`, the config depth pick); each
    /// converts ONCE at this module's head (value-identical raw
    /// transcription — named, interior).
    // Swapchain creation inputs plus the recreation linkage; bundling
    // would hide which object pairs with which lifetime.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        ctx: &VulkanContext,
        window_size: (u32, u32),
        preference: PresentModePreference,
        capture_surface: CaptureSurfacePreference,
        format: vk::Format,
        color_space: vk::ColorSpaceKHR,
        render_pass: vk::RenderPass,
        depth_format: vk::Format,
        old_swapchain: ftypes::SwapchainKHR,
    ) -> Result<SwapchainState, RendererError> {
        // The creation-input vk faces convert at the module boundary
        // (the L3f-1 clause above — every conversion value-identical;
        // `build` and the state's fields are the ffi transcription's
        // currency from here on).
        let format = ftypes::Format::from_raw(format.as_raw());
        let color_space = ftypes::ColorSpaceKHR::from_raw(color_space.as_raw());
        let render_pass = ftypes::RenderPass::from_raw(render_pass.as_raw());
        let depth_format = ftypes::Format::from_raw(depth_format.as_raw());
        // Partial-initialization cleanup (corrective finding G): build
        // into a state whose handles start dead; on failure `destroy`
        // releases exactly what was created (null/empty entries are
        // no-ops per the Vulkan spec).
        let mut state = SwapchainState {
            swapchain: ftypes::SwapchainKHR::null(),
            requested_size: window_size,
            images: Vec::new(),
            views: Vec::new(),
            views_ash: Vec::new(),
            framebuffers: Vec::new(),
            depth_images: Vec::new(),
            depth_memories: Vec::new(),
            depth_views: Vec::new(),
            extent: ftypes::Extent2D::default(),
            format,
            present_mode: ftypes::PresentModeKHR::FIFO,
            composite_alpha: CompositeAlphaChoice {
                mode: vk::CompositeAlphaFlagsKHR::OPAQUE,
                output_alpha: OutputAlphaObligation::IgnoredByCompositor,
            },
            image_count: 0,
            depth_format,
            transfer_src_supported: false,
            generation: next_swapchain_generation(),
        };
        if let Err(error) = state.build(
            ctx,
            window_size,
            preference,
            capture_surface,
            format,
            color_space,
            render_pass,
            old_swapchain,
        ) {
            state.destroy(ctx);
            return Err(error);
        }
        Ok(state)
    }

    // Same rationale as `new`: the creation inputs plus the recreation
    // linkage, spread for lifetime clarity. L3l: the params are the ffi
    // transcription's currency now (`new` converts its vk creation-input
    // face at its head — the L3f-1 clause); the private fn's flip is the
    // L3i-1 census class (ONE caller).
    #[allow(clippy::too_many_arguments)]
    fn build(
        &mut self,
        ctx: &VulkanContext,
        window_size: (u32, u32),
        preference: PresentModePreference,
        capture_surface: CaptureSurfacePreference,
        format: ftypes::Format,
        color_space: ftypes::ColorSpaceKHR,
        render_pass: ftypes::RenderPass,
        old_swapchain: ftypes::SwapchainKHR,
    ) -> Result<(), RendererError> {
        let surface = ctx.surface;
        // The capabilities query rides OUR SurfaceLoader (L3f — the ash
        // `surface_ext` loader died; the wrapper carries the FFI contract,
        // the manifest's Lifetime invariant). The context's ash-typed
        // handles convert at the boundary (value-identical raw
        // round-trips — the context's physical_device/surface field faces
        // hold vk until the error-surface/field migration — seam 8's
        // owner, the final landing); the failure is typed at the map
        // below.
        let capabilities = ctx
            .surface_loader
            .get_physical_device_surface_capabilities(
                ftypes::PhysicalDevice::from_raw(ctx.physical_device.as_raw()),
                ftypes::SurfaceKHR::from_raw(surface.as_raw()),
            )
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "surface capabilities")
            })?;

        let extent = clamp_extent(window_size, &capabilities);
        if extent.width == 0 || extent.height == 0 {
            return Err(RendererError::Vulkan(
                "zero window extent (minimized?)".into(),
            ));
        }
        // The state's field is the ffi extent currency now (the L3f-1
        // collapse): `clamp_extent` already returns the transcription —
        // the assignment is a same-typed handoff (the L3b truth-up law:
        // the L3f-era vk field-copy conversion DELETED, not accumulated).
        self.extent = extent;
        // The resolved present mode arrives vk-typed (config's face — the
        // type-literal residue's hold) and the state's field is the ffi
        // transcription: the bit converts at this ONE edge (named — the
        // config residue's own migration dies the conversion).
        self.present_mode = ftypes::PresentModeKHR::from_raw(
            resolve_present_mode(preference, &ctx.supported_present_modes).as_raw(),
        );

        let desired_images = (capabilities.min_image_count + 1).max(FRAMES_IN_FLIGHT);
        let max_images = if capabilities.max_image_count == 0 {
            desired_images
        } else {
            capabilities.max_image_count
        };
        let image_count = desired_images.min(max_images);

        // Frame-capture readback (the orientation corrective): the
        // bounded capture path copies the presented image to the host,
        // which requires TRANSFER_SRC usage on the swapchain images —
        // requested whenever the surface supports it (the spec only
        // guarantees COLOR_ATTACHMENT; universal in practice).
        self.transfer_src_supported = capabilities
            .supported_usage_flags
            .contains(ftypes::ImageUsageFlags::TRANSFER_SRC);
        let mut image_usage = ftypes::ImageUsageFlags::COLOR_ATTACHMENT;
        if self.transfer_src_supported {
            image_usage |= ftypes::ImageUsageFlags::TRANSFER_SRC;
        }

        // R3 (review-audit, the surface negotiation): the
        // composite-alpha mode is NEGOTIATED against the surface's
        // capabilities table — the first entry of the opaque-window
        // policy's preference order the table supports (OPAQUE, then
        // PRE_MULTIPLIED, then POST_MULTIPLIED, then INHERIT). The
        // base requested OPAQUE unconditionally, which the Vulkan
        // specification forbids against a table without it (a
        // supported mode is REQUIRED — strict drivers refuse the
        // creation). A table supporting no mode at all is an unusable
        // surface: refuse fail-visibly, never a silent guess.
        // Interior seam (design §9): config.rs's pure selection
        // consumes the ash-typed flags — its own face stays until its
        // landing; the ffi supported-table bits convert at the edge
        // (value-identical — the registry's own bits).
        let supported_table =
            vk::CompositeAlphaFlagsKHR::from_raw(capabilities.supported_composite_alpha.as_raw());
        let composite_alpha = resolve_composite_alpha(supported_table).ok_or_else(|| {
            RendererError::Vulkan(format!(
                "no supported composite-alpha mode on this surface (supported: {:?}) — \
                 the surface cannot present",
                supported_table
            ))
        })?;
        self.composite_alpha = composite_alpha;

        // The create-info construction is MANUAL (the L2b standing law —
        // every count stated explicitly from the same slice its pointer
        // rides; the singular count/pointer pair here is the sharing-mode
        // family list, empty by construction for EXCLUSIVE): the ash
        // builder sugar is gone with the ash-era loader.
        let create_info = ftypes::SwapchainCreateInfoKHR {
            surface: ftypes::SurfaceKHR::from_raw(surface.as_raw()),
            min_image_count: image_count,
            image_format: format,
            image_color_space: color_space,
            image_extent: extent,
            image_array_layers: 1,
            image_usage,
            image_sharing_mode: ftypes::SharingMode::EXCLUSIVE,
            // EXCLUSIVE: no per-queue family list — the count is zero and
            // the pointer null (the pair stays stated: the driver reads
            // both together).
            queue_family_index_count: 0,
            p_queue_family_indices: core::ptr::null(),
            pre_transform: capabilities.current_transform,
            composite_alpha: ftypes::CompositeAlphaFlagsKHR::from_raw(
                composite_alpha.mode.as_raw(),
            ),
            present_mode: self.present_mode,
            // R3: the clipping flag is the EXPLICIT capture-surface
            // mode's resolution — `clipped(true)` (today's default,
            // byte-identical presentation) or the unclipped form the
            // deterministic full-frame capture mode opts into through
            // `Renderer::set_capture_surface` (one probe-gated
            // recreation; the renderer's passes are full-frame, the
            // unclipped contract's obligation on the application).
            clipped: capture_surface.present_clipped() as ftypes::Bool32,
            old_swapchain,
            ..Default::default()
        };
        // The create rides OUR SwapchainLoader (L3f — the ash
        // `swapchain_ext` seam field died); the result rides UNMAPPED to
        // the `RendererError::vk` choke point (the device-loss typing
        // stays exactly where every flattened conversion funnels — no
        // drift). On success the swapchain is this state's own (the
        // manifest's Ownership invariant — destroyed exactly once in
        // `destroy`; the `old_swapchain` linkage above retires the caller's
        // previous handle per the documented flow).
        let created = ctx
            .swapchain_loader
            .create_swapchain(&create_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "create_swapchain")
            })?;
        // L3l (the L3f-1 collapse): the state's field IS the ffi handle
        // currency now — the assignment is a same-typed handoff (the
        // L3f-era vk round-trip DELETED, not accumulated; the L3b
        // truth-up law).
        self.swapchain = created;
        // The image handles stay owned by the swapchain itself (only the
        // handles are kept — the field's doc), alive until `destroy`
        // releases the chain.
        let images = ctx
            .swapchain_loader
            .get_swapchain_images(created)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "get_swapchain_images")
            })?;
        self.image_count = images.len() as u32;
        // Kept for the capture readback (CopyImageToBuffer needs the
        // raw images; the views are the rendering side) — same-typed
        // handoff now (the L3f-era vk round-trip DELETED — L3l).
        self.images = images;

        let subresource = ftypes::ImageSubresourceRange {
            aspect_mask: ftypes::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        };
        for image in &self.images {
            let view_info = ftypes::ImageViewCreateInfo {
                // L3l: the field is this state's own ffi handle currency
                // now — the view_info rides the same-typed value (the
                // L3f-era edge conversion DELETED); the view is this
                // state's own from creation, released in `destroy`
                // before the chain (the manifest's ladder).
                image: *image,
                view_type: ftypes::ImageViewType::TYPE_2D,
                format,
                subresource_range: subresource,
                ..Default::default()
            };
            let view = ctx
                .ffi_device()
                .create_image_view(&view_info)
                .map_err(|error| {
                    RendererError::vk(vk::Result::from_raw(error.as_raw()), "create_image_view")
                })?;
            self.views.push(view);
            // The ash mirror grows WITH the ffi views (the cached
            // conversion — one allocation per RECREATION, never per
            // frame; the review HIGH's fix).
            self.views_ash.push(vk::ImageView::from_raw(view.as_raw()));
        }

        // One depth attachment per swapchain image (corrective finding
        // A): in-flight submissions into different images never share
        // depth state.
        for _ in &self.images {
            // One depth attachment per swapchain image (corrective finding
            // A): in-flight submissions into different images never share
            // depth state. The create-info is manual (the L2b standing
            // law — every count stated; the sharing-mode family list is
            // empty by construction for EXCLUSIVE).
            let depth_info = ftypes::ImageCreateInfo {
                image_type: ftypes::ImageType::TYPE_2D,
                extent: ftypes::Extent3D {
                    width: extent.width,
                    height: extent.height,
                    depth: 1,
                },
                mip_levels: 1,
                array_layers: 1,
                format: self.depth_format,
                tiling: ftypes::ImageTiling::OPTIMAL,
                initial_layout: ftypes::ImageLayout::UNDEFINED,
                usage: ftypes::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
                samples: ftypes::SampleCountFlags::TYPE_1,
                sharing_mode: ftypes::SharingMode::EXCLUSIVE,
                queue_family_index_count: 0,
                p_queue_family_indices: core::ptr::null(),
                ..Default::default()
            };
            // A fresh device object (this image's depth attachment, one
            // per swapchain image — finding A) owned by this state from
            // creation.
            let depth_image = ctx
                .ffi_device()
                .create_image(&depth_info)
                .map_err(|error| {
                    RendererError::vk(vk::Result::from_raw(error.as_raw()), "create depth image")
                })?;
            // L3l: the state's field is the ffi handle currency now —
            // same-typed handoff (the L3f-era vk round-trip DELETED).
            self.depth_images.push(depth_image);
            // The requirements query is a plain copy (the wrapper carries
            // the FFI contract).
            let memory_requirements = ctx.ffi_device().get_image_memory_requirements(depth_image);
            let depth_memory_index = find_memory_type(
                ctx,
                memory_requirements.memory_type_bits,
                // resources.rs and this module are ffi-currency now (the
                // L3f-1 collapse — L3l): the DEVICE_LOCAL request is a
                // same-typed named constant (the L3f-era vk round-trip
                // DELETED, not accumulated).
                ftypes::MemoryPropertyFlags::DEVICE_LOCAL,
            )
            .ok_or_else(|| RendererError::NoDevice("no DEVICE_LOCAL memory type".into()))?;
            let allocate_info = vk::MemoryAllocateInfo::default()
                .allocation_size(memory_requirements.size)
                .memory_type_index(depth_memory_index);
            // Interior seam (design §9): VulkanContext::allocate_memory
            // keeps its ash-typed info face (the un-migrated callers ride
            // it — the L3g-6/L3h-7/L3k-3 bastion records stand; the
            // DeviceTable.allocate_memory field stays masked with it) —
            // the conversion pair value-identical.
            // SAFETY: the unsafe fn's documented contract — the info
            // is valid for this device (the type index came from the
            // requirements above) and this state owns the returned
            // memory from the push below.
            let depth_memory = unsafe { ctx.allocate_memory(&allocate_info) }
                .map_err(|error| RendererError::vk(error, "allocate depth memory"))?;
            // The allocate_memory seam holds (the L3g-6 clause) — the
            // returned vk handle converts to the state's ffi field at
            // this ONE edge (named; value-identical). Dies with the seam.
            self.depth_memories
                .push(ftypes::DeviceMemory::from_raw(depth_memory.as_raw()));
            // The image and memory are this iteration's own fresh pair
            // (created and pushed above, each never bound before — Vulkan
            // allows exactly one binding), sized by the requirements the
            // same pair produced. The memory converts at the same named
            // seam edge (the allocate_memory's vk face — held).
            ctx.ffi_device()
                .bind_image_memory(
                    depth_image,
                    ftypes::DeviceMemory::from_raw(depth_memory.as_raw()),
                    0,
                )
                .map_err(|error| {
                    RendererError::vk(vk::Result::from_raw(error.as_raw()), "bind depth memory")
                })?;
            let depth_view_info = ftypes::ImageViewCreateInfo {
                image: depth_image,
                view_type: ftypes::ImageViewType::TYPE_2D,
                format: self.depth_format,
                subresource_range: ftypes::ImageSubresourceRange {
                    aspect_mask: ftypes::ImageAspectFlags::DEPTH,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                },
                ..Default::default()
            };
            // The depth image is this state's own (just created); the view
            // is likewise this state's own from creation, with the aspect
            // matching the picked depth format.
            let depth_view = ctx
                .ffi_device()
                .create_image_view(&depth_view_info)
                .map_err(|error| {
                    RendererError::vk(vk::Result::from_raw(error.as_raw()), "create depth view")
                })?;
            self.depth_views.push(depth_view);
        }

        for index in 0..self.views.len() {
            // L3l: the state's fields are the ffi handle currency now —
            // the attachments are same-typed values (the L3f-era edge
            // conversions DELETED).
            let attachments = [self.views[index], self.depth_views[index]];
            // The create-info is manual (the L2b standing law): the
            // attachment COUNT is the same slice's len() its pointer
            // rides (the pair stated explicitly — the count/pointer-pair
            // law's one pair in this builder).
            let framebuffer_info = ftypes::FramebufferCreateInfo {
                render_pass,
                attachment_count: attachments.len() as u32,
                p_attachments: attachments.as_ptr(),
                width: extent.width,
                height: extent.height,
                layers: 1,
                ..Default::default()
            };
            // The attachments are this state's own live views (created
            // in the loops above, index-aligned with the images), and
            // `render_pass` is the one the fn doc's finding-F discipline
            // guarantees compatible (the caller builds framebuffers
            // against the pass that will be current — the same format
            // pick); the framebuffer is this state's own from creation.
            let framebuffer = ctx
                .ffi_device()
                .create_framebuffer(&framebuffer_info)
                .map_err(|error| {
                    RendererError::vk(vk::Result::from_raw(error.as_raw()), "create_framebuffer")
                })?;
            self.framebuffers.push(framebuffer);
        }

        Ok(())
    }

    pub(crate) fn destroy(&mut self, ctx: &VulkanContext) {
        // The destruction-order manifest (vulkan.rs) — the caller idled
        // the device first (the owning Renderer's Drop or the recreation
        // path's wait), so no pending submission or outstanding present
        // wait references anything below; framebuffers release before
        // the views they reference, the per-image depth views/images/memories
        // follow, then the swapchain views, and the swapchain itself last
        // (the raw images are the swapchain's own — only the handles are
        // dropped); every handle is this state's own vector entry released
        // exactly once (the clears below). All destroy calls ride our
        // chain (L3f): the Device wrapper members + the SwapchainLoader.
        // L3l (the L3f-1 collapse): the state's handles ARE the ffi
        // currency now — every former edge conversion is a same-typed
        // handoff (DELETED, not accumulated — the L3b truth-up law);
        // the ORDER and GUARDS are byte-unchanged.
        for framebuffer in &self.framebuffers {
            ctx.ffi_device().destroy_framebuffer(*framebuffer);
        }
        self.framebuffers.clear();
        for view in &self.depth_views {
            ctx.ffi_device().destroy_image_view(*view);
        }
        self.depth_views.clear();
        for image in &self.depth_images {
            ctx.ffi_device().destroy_image(*image);
        }
        self.depth_images.clear();
        for memory in &self.depth_memories {
            ctx.ffi_device().free_memory(*memory);
        }
        self.depth_memories.clear();
        for view in &self.views {
            ctx.ffi_device().destroy_image_view(*view);
        }
        self.views.clear();
        // The ash mirror dies with the views it mirrors (the handles
        // are the swapchain's own — the mirror holds copies only).
        self.views_ash.clear();
        // The raw swapchain images are owned by the swapchain
        // itself (destroyed below) — only the handles are dropped.
        self.images.clear();
        if self.swapchain != ftypes::SwapchainKHR::null() {
            ctx.swapchain_loader.destroy_swapchain(self.swapchain);
            self.swapchain = ftypes::SwapchainKHR::null();
        }
    }
}

fn clamp_extent(
    window_size: (u32, u32),
    capabilities: &ftypes::SurfaceCapabilitiesKHR,
) -> ftypes::Extent2D {
    let current = capabilities.current_extent;
    // Zero-sized inputs are deliberately NOT forced to 1: a zero extent
    // means the drawable is temporarily unavailable, which render_frame
    // defers before any swapchain is created — the 1×1 fabrication was
    // the Win32 minimize/transition defect (VUID
    // VkSwapchainCreateInfoKHR-pNext-07781, found on the rig 2026-10-20).
    // max == 0 reads as unbounded, per the swapchain extension's
    // convention for extent limits.
    let clamp =
        |value: u32, min: u32, max: u32| value.clamp(min, if max == 0 { u32::MAX } else { max });
    let (width, height) = if current.width == u32::MAX && current.height == u32::MAX {
        window_size
    } else {
        (current.width, current.height)
    };
    ftypes::Extent2D {
        width: clamp(
            width,
            capabilities.min_image_extent.width,
            capabilities.max_image_extent.width,
        ),
        height: clamp(
            height,
            capabilities.min_image_extent.height,
            capabilities.max_image_extent.height,
        ),
    }
}

/// True when the surface's drawable is temporarily unavailable — a
/// zero-sized current extent (Win32 reports (0,0) for minimized and
/// mid-transition surfaces; with min/max also 0 there is provably no
/// valid extent). Pure policy over the capabilities.
pub(crate) fn surface_extent_unavailable(capabilities: &ftypes::SurfaceCapabilitiesKHR) -> bool {
    capabilities.current_extent.width == 0 || capabilities.current_extent.height == 0
}

/// Live availability probe used once per frame before any recreation
/// trigger: a deferred frame creates nothing, destroys nothing, and
/// errors on nothing. L3l (the L3f-1 collapse): the probed extent rides
/// the ffi transcription's currency end to end (the L3f-era vk
/// field-copy at the return DELETED) — frame_prepare.rs compares it
/// against the state's field as a same-typed handoff.
pub(super) fn drawable_extent(
    ctx: &VulkanContext,
    window_size: (u32, u32),
) -> Result<Option<ftypes::Extent2D>, RendererError> {
    // The capabilities query rides OUR SurfaceLoader (L3f); the context's
    // ash-typed handles convert at the boundary (the context's
    // physical_device/surface field faces hold vk until the error-surface
    // / field migration — seam 8's owner, the final landing).
    let capabilities = ctx
        .surface_loader
        .get_physical_device_surface_capabilities(
            ftypes::PhysicalDevice::from_raw(ctx.physical_device.as_raw()),
            ftypes::SurfaceKHR::from_raw(ctx.surface.as_raw()),
        )
        .map_err(|error| {
            RendererError::vk(vk::Result::from_raw(error.as_raw()), "surface capabilities")
        })?;
    Ok((!surface_extent_unavailable(&capabilities))
        .then(|| clamp_extent(window_size, &capabilities)))
}

/// The hint-gated probe decision (pure over the frame-state flags —
/// extracted for the state-transition regression, the batch-3 review's
/// corrective item 3). THE LIFECYCLE CONTRACT (finding 1): a
/// `ProbeDeferred` outcome defers the frame WITHOUT touching
/// `needs_recreate` — a pending recreation's intent survives the
/// deferral and is consumed only by the recreate block on a frame
/// where the probe reports the drawable available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SurfaceProbeDecision {
    /// No evidence of trouble — no driver round-trip this frame.
    Skip,
    /// A probe was warranted and the drawable is available: clear the
    /// deferral hint; a pending recreation proceeds to its own
    /// consume-and-recreate block.
    ProbeAvailable,
    /// A probe was warranted and the drawable is unavailable: defer
    /// the frame, latch the deferral hint, and PRESERVE any pending
    /// recreation intent.
    ProbeDeferred,
}

/// The pure decision table: `surface_available` is the probed answer,
/// consulted only when the hints warrant a probe.
pub(crate) fn surface_probe_decision(
    surface_probe_pending: bool,
    needs_recreate: bool,
    surface_available: bool,
) -> SurfaceProbeDecision {
    if !surface_probe_pending && !needs_recreate {
        SurfaceProbeDecision::Skip
    } else if surface_available {
        SurfaceProbeDecision::ProbeAvailable
    } else {
        SurfaceProbeDecision::ProbeDeferred
    }
}

/// Monotonic swapchain generation counter for cache invalidation.
/// Vulkan permits handle reuse, so a numerical view handle could recur
/// after destruction. The generation is host-side bookkeeping only,
/// never packed into any deterministic byte path; it increases forever
/// so retired generations' keys can never recur. (corrective finding 7)
pub(crate) static SWAPCHAIN_GENERATION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);

pub(crate) fn next_swapchain_generation() -> u64 {
    SWAPCHAIN_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Swapchain recreation (corrective findings F + G): idle the device
/// (draining outstanding presents), then build replacement resources.
/// Passing oldSwapchain retires it even when vkCreateSwapchainKHR fails.
/// A failed replacement releases the retired handle and retries with a
/// fresh swapchain before the next image acquisition.
/// When the surface format changed, the replacement pipelines are built
/// first — framebuffers are always created against the render pass that
/// will be current after the swap, never a stale one.
/// A04 (P4 D2 §3.4): the three trailing configuration parameters
/// collapsed into the `Copy` [`FramePolicy`] — the same value
/// `render_frame` and the preparation pair carry (6 parameters).
pub(super) fn recreate_swapchain(
    ctx: &mut VulkanContext,
    swapchain: &mut SwapchainState,
    pipes: &mut PipelineState,
    frames: &mut FrameState,
    window_size: (u32, u32),
    policy: FramePolicy,
) -> Result<(), RendererError> {
    // Keep the request pending across failures, including an error before
    // the replacement reaches vkCreateSwapchainKHR.
    frames.needs_recreate = true;
    // P5 §3.3 (A18/R2) — RESOURCE-REPLACEMENT INVALIDATION, the
    // recreation arm: the replacement pipeline state re-creates the
    // instance carve and the 6-E2 indirect command buffer with NO
    // content copy (the finding-A replication discipline — every
    // frame that draws from a slot's region first wrote it), so no
    // population stamp can vouch for any slot's content on the new
    // generation. Clearing forces one rewrite per slot after the
    // recreation — the stamp protocol's correctness rule, never a
    // stale skip against uninitialized mapped memory.
    frames.population_stamps.clear();
    // R7: the sparse records ride the same replacement rule — no
    // record may keep vouching after the carves were replaced.
    frames.sparse_records.clear();
    // The recreation's own drain rides our Device wrapper (L3f — the
    // manifest's rule that every destroy/recreate runs after
    // device_wait_idle, outstanding presents drained — the present
    // semaphores' never-removed entries stay valid); the error propagates
    // typed with nothing destroyed yet (the arms below own every
    // cleanup). The result rides UNMAPPED to the choke point (the
    // device-loss typing stays — no drift).
    ctx.ffi_device().device_wait_idle().map_err(|error| {
        RendererError::vk(vk::Result::from_raw(error.as_raw()), "device_wait_idle")
    })?;
    let depth_format = swapchain.depth_format;
    let (new_format, new_color_space) = pick_surface_format(ctx)?;
    // Build the replacement pipelines first when the format changed
    // (finding F) — or when the verification flag forces the
    // replacement path (`--replace-pipelines`, exercising the
    // format-change lifecycle without a real format change; the CI
    // resize smoke cannot otherwise reach it because resizing keeps
    // the surface format). On failure the old state is untouched and
    // the partial replacement cleans itself up (finding G). The
    // replacement is built with the LIVE demo-scene preference (P3):
    // a recreated pipeline renders exactly what its predecessor did —
    // an omitted renderer must not gain demo content by recreating,
    // and an opted-in demonstration must not lose it.
    let replacement_pipes = if policy.replace_pipelines
        // L3l (the L3f-1 collapse): the state's format field is the ffi
        // transcription now; the freshly picked format arrives vk-typed
        // (pick_surface_format's held face — the type-literal residue's
        // owner) — the same-bits comparison converts AT THIS ONE EDGE
        // (value-identical; named — the swapchain field converts to the
        // comparison's vk currency, the freshly picked face untouched).
        || new_format != vk::Format::from_raw(swapchain.format.as_raw())
    {
        // L3m (pipelines.rs's own migration): `PipelineState::new`'s
        // format faces hold their vk currency as a DESIGNED
        // creation-input face (the config-currency holds — the
        // upstreams' faces, the L3l-3 creation-input precedent; the
        // module converts them ONCE at its head, named); the state's
        // ffi depth format converts at the call edge (named;
        // value-identical).
        let mut replacement = PipelineState::new(
            ctx,
            new_format,
            vk::Format::from_raw(depth_format.as_raw()),
            policy.demo_scene,
        )?;
        // Stage 4 final-review finding A: a replacement pipeline must
        // be fully prepared for dynamic region drawing BEFORE it
        // becomes active. If the outgoing state owns a lazily
        // allocated region-scene buffer, the replacement allocates its
        // own before installation — a failure destroys the replacement
        // and leaves the old state valid (the finding-G discipline),
        // so no half-installed pipeline state and, afterward, no null
        // mapped-buffer writes or null region-VBO draws. The default
        // `--render` path never has a region buffer, so it never pays
        // this allocation.
        // R10: the replication rides the growth-window shape too —
        // a FRESH window over the frame slots' fences (the device is
        // ALREADY idle here: the recreation's own wait above, so the
        // window's drains are all no-ops — the shape stays uniform
        // with the frame path's ladder).
        let mut replication_window = super::pipelines::GrowthWindow::new(&frames.in_flight);
        // L3m (pipelines.rs's own migration): PipelineState's region_vbo
        // face is the ffi transcription's now — the compare is
        // same-typed (the value and the semantics unchanged; the null
        // sentinel is the same zero bit).
        if pipes.region_vbo != ftypes::Buffer::null()
            && let Err(error) = replacement.ensure_region_capacity(
                ctx,
                // Replicate the OUTGOING carve exactly (the plan's
                // step form: the target IS the outgoing carve — the
                // quantum is idempotent at required == current): the
                // replacement's region buffer is the same size the
                // outgoing state carved — the finding-A replication,
                // with P5 §1.3's demand-sized carve carried across
                // the replacement (the tuple pins hold: same count,
                // same size).
                crate::resource_growth::ArenaStep::Carve(pipes.region_capacity),
                &mut replication_window,
            )
        {
            replacement.destroy(ctx);
            return Err(error);
        }
        // The 6-E companion: a populated renderer's proxy resources
        // must likewise exist on the replacement BEFORE installation
        // (the same finding-A discipline — the replacement pipeline
        // reads the same lazily-created mesh VBOs and instance
        // buffer, so a half-installed state must never draw through
        // null handles). The 6-E2 indirect command state re-ensures
        // the same way when the outgoing state owned one: the
        // replacement's indirect draws read the same lazily-created
        // command buffer.
        if pipes.proxy.is_some() {
            if let Err(error) = replacement.ensure_proxy_resources(
                ctx,
                // Replicate the OUTGOING instance carve exactly (the
                // plan's step form; the P5 §1.3 demand-sized carve
                // carried across the replacement — same count, same
                // size; the tuple pins hold).
                crate::resource_growth::ArenaStep::Carve(
                    pipes.proxy.as_ref().map_or(0, |state| state.capacity()),
                ),
                &mut replication_window,
            ) {
                replacement.destroy(ctx);
                return Err(error);
            }
            if pipes
                .proxy
                .as_ref()
                .is_some_and(|state| state.indirect.is_some())
                && let Some(state) = replacement.proxy.as_mut()
                && let Err(error) = state.ensure_indirect(ctx)
            {
                replacement.destroy(ctx);
                return Err(error);
            }
        }
        // The 6-F companion: a shadowed renderer's shadow state must
        // likewise exist on the replacement BEFORE installation (the
        // same finding-A discipline — the replacement's shadowed
        // pipeline renders inside the replacement's own render pass,
        // against the replacement's own maps).
        if pipes.shadows.is_some()
            && let Err(error) = replacement.ensure_shadow_resources(ctx)
        {
            replacement.destroy(ctx);
            return Err(error);
        }
        // The Era-2 companion: a populated renderer's SKINNED
        // pipelines must likewise exist on the replacement BEFORE
        // installation (the same finding-A discipline — the
        // replacement's skinned pipeline renders inside the
        // replacement's own render pass; a half-installed state must
        // never draw through null handles). The ownership transfer
        // halves the cost: the PASS-INDEPENDENT resources (pose
        // storage, pool, sets, pipeline layout) live on the context
        // and are INHERITED — this ensure is a no-op for them (their
        // counters stay flat across the replacement, the lifecycle
        // gates' pin) — so only the replacement's main-pass pipeline
        // rebuilds here.
        if pipes.skinned.is_some()
            && let Err(error) = replacement.ensure_skinned_resources(
                ctx,
                policy.pose_capacity,
                0,
                // R10: the plan's step form — no growth here (the
                // retained pose carve is INHERITED across the
                // replacement; the step is Keep by construction).
                crate::resource_growth::ArenaStep::Keep,
                &mut replication_window,
            )
        {
            replacement.destroy(ctx);
            return Err(error);
        }
        // The shadowed-populated companion: the replacement's
        // shadowed-proxy state must exist before installation (the
        // same finding-A discipline — the replacement's shadowed
        // pipelines render inside the replacement's own render pass,
        // and its draws read the same lazily-created state). The
        // frame flow's ensure discipline guarantees shadows AND
        // skinned exist on the replacement (they're ensured above),
        // so this can safely access them.
        if pipes.shadowed_proxy.is_some()
            && let Err(error) = replacement.ensure_shadowed_proxy_resources(ctx)
        {
            replacement.destroy(ctx);
            return Err(error);
        }
        // The Era-1 post companion: a post renderer's post state
        // must likewise exist on the replacement BEFORE
        // installation (the same finding-A discipline — the
        // replacement's post pass targets the NEW swapchain
        // format, so the state is rebuilt against it here; the
        // extent-bound targets build at the replacement's first
        // frame, against the live views). The shadowed/sky HDR
        // VARIANTS are NOT built here: they bind the shadow/sky
        // states' OWN pipeline layouts, and the replacement's
        // shadow/sky states may not exist yet — the frame flow's
        // family-growth block creates them against the LIVE
        // states' layouts at the first frame that needs them.
        if pipes.post.is_some()
            // L3m (the L3l-3 record's designated point —
            // pipelines.rs's own migration):
            // ensure_post_resources' format faces flipped to the ffi
            // transcription's currency; `new_format` arrives vk-typed
            // (pick_surface_format's held face — the type-literal
            // residue's owner) and converts at THIS named edge
            // (value-identical); the state's ffi depth format is a
            // same-typed handoff now (the era's conversion DELETED —
            // the L3b truth-up law).
            && let Err(error) = replacement
                .ensure_post_resources(ctx, ftypes::Format::from_raw(new_format.as_raw()), depth_format)
        {
            replacement.destroy(ctx);
            return Err(error);
        }
        Some(replacement)
    } else {
        None
    };
    // L3m (pipelines.rs's own migration): PipelineState's render_pass
    // face is the ffi transcription's now; SwapchainState::new keeps its
    // vk creation-input param (the L3f-1 clause — new()'s four head
    // conversions), so the same-bits conversion happens at THIS named
    // edge (value-identical — both arms of the map_or).
    let render_pass_for_new = vk::RenderPass::from_raw(
        replacement_pipes
            .as_ref()
            .map_or(pipes.render_pass, |replacement| replacement.render_pass)
            .as_raw(),
    );
    match SwapchainState::new(
        ctx,
        window_size,
        policy.present_preference,
        // R3: every recreation honors the LIVE capture-surface mode
        // (the frame policy threads the setter's value; the clipped
        // flag is create-time state, so a mode change lands through
        // this exact path).
        policy.capture_surface,
        new_format,
        new_color_space,
        render_pass_for_new,
        // L3l: new()'s depth_format param is one of the kept vk
        // creation-input faces (its upstream holds — the fn doc's
        // clause); the state's ffi depth format converts at this named
        // edge (value-identical — one of new()'s four head conversions
        // feeds the state from here).
        vk::Format::from_raw(depth_format.as_raw()),
        // After a failed replacement, this is null and the native window
        // is free. Otherwise Vulkan requires the current live handle.
        swapchain.swapchain,
    ) {
        Ok(mut new_state) => {
            // The old handle is already retired.
            if let Err(error) = frames.resize_images(ctx, new_state.image_count) {
                new_state.destroy(ctx);
                swapchain.destroy(ctx);
                if let Some(mut replacement) = replacement_pipes {
                    replacement.destroy(ctx);
                }
                return Err(error);
            }
            // Install, then release the old state — framebuffers before
            // the render pass they reference.
            let mut old_swapchain = std::mem::replace(swapchain, new_state);
            let old_pipes =
                replacement_pipes.map(|replacement| std::mem::replace(pipes, replacement));
            old_swapchain.destroy(ctx);
            if let Some(mut old_pipes) = old_pipes {
                old_pipes.destroy(ctx);
            }
            frames.needs_recreate = false;
            Ok(())
        }
        Err(error) => {
            // The constructor cleaned its partial replacement. Discard
            // the old chain even if the failure preceded retirement.
            swapchain.destroy(ctx);
            if let Some(mut replacement) = replacement_pipes {
                replacement.destroy(ctx);
            }
            Err(error)
        }
    }
}

/// Records that a present reported suboptimal — the next frame recreates
/// before drawing.
pub(crate) fn mark_suboptimal(needs_recreate: &mut bool) {
    *needs_recreate = true;
}

/// Consumes a pending recreation request; true when one was scheduled.
pub(crate) fn consume_recreate(needs_recreate: &mut bool) -> bool {
    let pending = *needs_recreate;
    *needs_recreate = false;
    pending
}

#[cfg(test)]
mod surface_probe_tests {
    use super::{SurfaceProbeDecision, surface_probe_decision};

    /// The hint-gated probe state table (the batch-3 review's
    /// corrective item 3) - the lifecycle transitions the render loop
    /// implements over this pure decision:
    /// - an ordinary frame (no hints) NEVER probes - no driver
    ///   round-trip;
    /// - a pending recreation on an available surface proceeds (the
    ///   recreation is consumed by its own block - the decision never
    ///   touches the flag);
    /// - a pending recreation on an UNAVAILABLE surface defers AND
    ///   PRESERVES the intent (the review's finding 1: the flag
    ///   survives the deferral; the recreation happens on recovery);
    /// - a prior deferral re-probes until available, then clears the
    ///   hint (recovery);
    /// - the stale-nonzero-window mid-transition case reaches the same
    ///   table through the pending-recreation hint the out-of-date
    ///   acquire path sets.
    ///
    /// The corrective-round extension: EVERY recreation entry point
    /// now routes through this table — the proactive-resize path
    /// (extent mismatch) and the out-of-date PRESENT path both latch
    /// the recreation intent plus the deferral hint and defer, so
    /// their recreation happens only on a frame where the probe
    /// reports the drawable available (ProbeAvailable); and NO
    /// deferral path destroys the slot fence — vkWaitForFences does
    /// not consume a signaled fence, so every images_in_flight
    /// reference stays valid by construction across acquisition
    /// failure, deferral, and recovery (the review's fence finding).
    #[test]
    fn probe_decision_table_preserves_recreation_intent_through_deferral() {
        // Ordinary frame: no evidence of trouble, no probe - the
        // availability answer is not even consulted.
        assert_eq!(
            surface_probe_decision(false, false, true),
            SurfaceProbeDecision::Skip
        );
        assert_eq!(
            surface_probe_decision(false, false, false),
            SurfaceProbeDecision::Skip
        );
        // Pending recreation, drawable available: proceed - the
        // consume-and-recreate block runs this frame.
        assert_eq!(
            surface_probe_decision(false, true, true),
            SurfaceProbeDecision::ProbeAvailable
        );
        // Pending recreation, drawable unavailable: DEFER - and the
        // decision's contract keeps needs_recreate untouched, so the
        // intent survives to the recovery frame (finding 1).
        assert_eq!(
            surface_probe_decision(false, true, false),
            SurfaceProbeDecision::ProbeDeferred
        );
        assert_eq!(
            surface_probe_decision(true, true, false),
            SurfaceProbeDecision::ProbeDeferred
        );
        // Recovery: the deferred hint re-probes; available clears it.
        assert_eq!(
            surface_probe_decision(true, false, true),
            SurfaceProbeDecision::ProbeAvailable
        );
        assert_eq!(
            surface_probe_decision(true, true, true),
            SurfaceProbeDecision::ProbeAvailable
        );
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;

    #[test]
    fn suboptimal_present_schedules_recreation_until_consumed() {
        let mut needs_recreate = false;
        mark_suboptimal(&mut needs_recreate);
        assert!(needs_recreate);
        assert!(consume_recreate(&mut needs_recreate));
        assert!(!needs_recreate);
        assert!(!consume_recreate(&mut needs_recreate));
    }

    // Wiring flip (L3f — the DISCLOSED test edit's only movement): the
    // helper builds the pure policy's input in the ffi transcription the
    // probe sites now consume (the values are identical — the same u32
    // extent fields; no assertion line moves).
    fn capabilities(
        current: [u32; 2],
        min: [u32; 2],
        max: [u32; 2],
    ) -> ftypes::SurfaceCapabilitiesKHR {
        ftypes::SurfaceCapabilitiesKHR {
            current_extent: ftypes::Extent2D {
                width: current[0],
                height: current[1],
            },
            min_image_extent: ftypes::Extent2D {
                width: min[0],
                height: min[1],
            },
            max_image_extent: ftypes::Extent2D {
                width: max[0],
                height: max[1],
            },
            ..Default::default()
        }
    }

    #[test]
    fn zero_sized_surface_capabilities_defer_rendering() {
        // The Win32 minimize/transition signal: current, min, and max
        // all report (0,0) — no valid extent exists.
        assert!(surface_extent_unavailable(&capabilities(
            [0, 0],
            [0, 0],
            [0, 0]
        )));
        assert!(surface_extent_unavailable(&capabilities(
            [0, 720],
            [0, 0],
            [0, 0]
        )));
    }

    #[test]
    fn valid_and_unspecified_surfaces_remain_renderable() {
        assert!(!surface_extent_unavailable(&capabilities(
            [1280, 720],
            [1, 1],
            [2560, 1440]
        )));
        // Unspecified extent (headless/software surfaces) stays
        // renderable — the application drives the size.
        assert!(!surface_extent_unavailable(&capabilities(
            [u32::MAX, u32::MAX],
            [1, 1],
            [2560, 1440]
        )));
    }

    #[test]
    fn extent_selection_never_fabricates_nonzero_from_zero() {
        // The rig defect: clamping must not invent a 1×1 swapchain from
        // zero-sized capabilities. The frame path defers before any
        // swapchain ever sees this result.
        let extent = clamp_extent((1280, 720), &capabilities([0, 0], [0, 0], [0, 0]));
        assert_eq!((extent.width, extent.height), (0, 0));
    }

    #[test]
    fn extent_selection_respects_pinned_and_unspecified_surfaces() {
        let pinned = clamp_extent(
            (1280, 720),
            &capabilities([1920, 1080], [1, 1], [3840, 2160]),
        );
        assert_eq!((pinned.width, pinned.height), (1920, 1080));
        let driven = clamp_extent(
            (1280, 720),
            &capabilities([u32::MAX, u32::MAX], [1, 1], [3840, 2160]),
        );
        assert_eq!((driven.width, driven.height), (1280, 720));
    }
}
