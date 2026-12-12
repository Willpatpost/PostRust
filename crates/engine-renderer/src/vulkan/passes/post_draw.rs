//! The post-processing GPU resources (Era-1 package 6 — see
//! `docs/CYCLE6-ERA1-BRIEF.md`, swept 2026-11-28, recoverable at
//! `ba46501`): the HDR render-target chain —
//! the scene pass into an offscreen R16G16B16A16_SFLOAT color
//! target (plus its depth attachment), the bloom chain over that
//! target (the bright-passed 1/4 box downsample, then the
//! separable 5-tap blur, ping-ponged between two 1/4-res mips),
//! and the post pass that composites and tonemaps into the
//! swapchain. THE architectural step of the Era-1 ladder: the
//! frame's presentation path changes from "render into the
//! swapchain" to "render into HDR, resolve into the swapchain".
//!
//! THE CHAIN (one frame, one command buffer, in order):
//!   1. the HDR scene pass — the sky, the corner mesh, the proxy
//!      population, the shadowed lit pipeline: exactly the draws
//!      the main pass records (the SAME descriptor sets, uniforms,
//!      and write_frame discipline — only the pipelines differ,
//!      bound to THIS pass's R16G16B16A16 attachments), ending
//!      with the color attachment transitioned to
//!      SHADER_READ_ONLY_OPTIMAL
//!   2. the bright downsample — bloom.wgsl's `fs_bright`, one
//!      fullscreen triangle into this slot's bloom_a (the 2×2
//!      bilinear footprint, post.rs :: downsample_texel +
//!      bright_pass_rgb)
//!   3. the horizontal blur — `fs_blur_h`, bloom_a → bloom_b
//!   4. the vertical blur — `fs_blur_v`, bloom_b → bloom_a (the
//!      final mip)
//!   5. the post pass — post.wgsl's `fs_main` composite over the
//!      HDR target and the final mip, into the acquired swapchain
//!      image, leaving it in PRESENT_SRC_KHR exactly as the main
//!      pass would (the capture path and the present machinery
//!      are untouched)
//!
//! ZERO-PER-FRAME-ALLOCATION DISCIPLINE: every object here is
//! created ONCE, lazily, at the first post frame
//! ([`PipelineState::ensure_post_resources`] — the region-buffer
//! precedent: the postless path pays nothing and its allocation
//! pins are untouched). The chain carries NO per-frame uniforms at
//! all — the PostParams block (the texel sizes and
//! `post.rs::BLOOM_STRENGTH`) is written once per target extent.
//! The extent-bound bundle (the images, framebuffers, and sets) is
//! rebuilt only when the swapchain's extent or view set changes —
//! which can only happen through a swapchain recreation, whose
//! `device_wait_idle` proves no in-flight submission reads the old
//! targets (the rebuild-safety proof; the shadow maps avoid this
//! entirely by running at a fixed extent, but the HDR target is
//! window-sized by nature).
//!
//! SYNCHRONIZATION: the HDR color, bloom_a, and bloom_b images
//! are per-frame-slot PING-PONGS (the shadow-map discipline): slot
//! S's chain overwrites only slot S's images, inside the frame
//! that first waited slot S's fence, so the previous frame's
//! in-flight reads are complete. Between the passes, each bloom
//! render pass carries external subpass dependencies ordering the
//! PREVIOUS pass's color writes (and its final layout transition)
//! before this pass's fragment-shader reads, and — for the passes
//! that write an image a prior pass READ (the vertical blur writes
//! bloom_a, which the horizontal blur read) — the prior reads
//! before this pass's color writes. The post pass carries the
//! read dependency for the scene and final-mip writes (chained
//! through the bloom dependencies) plus the main pass's
//! acquire-side dependency form for the swapchain image itself.
//! The swapchain image stays under the existing disciplines
//! untouched: the acquire semaphore waits at
//! COLOR_ATTACHMENT_OUTPUT, the per-image fence guards reuse, and
//! the capture path's PRESENT_SRC → TRANSFER_SRC transition runs
//! after the post pass exactly as it ran after the main pass.
//!
//! THE KNOWN-ANSWER PATH: the chain is textureLoad-exact (no
//! filtered fetches anywhere in the bloom passes; the post pass's
//! scene fetch is a 1:1 bilinear at pixel centers — a pure texel
//! read — and its bloom fetch is the bilinear upsample post.rs ::
//! bloom_at_pixel mirrors), so `tests/render_post.rs` compares
//! presented pixels against post.rs's chain over the same rays
//! (the 6-B oracle discipline, with the f16 storage quantization
//! and the hardware bilinear's accumulation order folded into the
//! documented tolerance).

use super::corner::FrameParams;
use super::ffi::types as ftypes;
use super::proxy_draw::ProxyFrameUpload;
use super::shadow_draw::ShadowFrameParams;
use super::sky_draw::SkyFrameParams;
use super::{
    PipelineState, RendererError, VulkanContext, create_mapped_buffer, find_memory_type,
    scene_record, shader_layout_pins,
};
use crate::config::{FRAMES_IN_FLIGHT, TargetFaultSite, TargetFaultStage};
use crate::post::BLOOM_STRENGTH;
use ash::vk;
// The ash Handle trait — the L3a post_draw.rs seam's ash→ffi
// conversions read the ash handles' `as_raw` through it.
use ash::vk::Handle;

/// The HDR scene target's color format: 16-bit float per channel —
/// the headroom above 1.0 the tonemap exists to resolve (the sun
/// disc deliberately exceeds 1.0 so it blooms). Required, not
/// negotiated, for this package's scope (core Vulkan; universally
/// supported as a color attachment).
const HDR_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;

/// The post pass's parameter block — post.wgsl's PostParams,
/// byte-identical (a vec4 then a scalar, WGSL uniform layout:
/// offset 0 and 16, size 32; the tail lanes pad). §3.3: the size and
/// member offsets pin against the BUILD-side layout pins (the p4-s5
/// mechanism extended to the post pair — both generations' PostParams
/// agreed at build time before the constants below existed), so a
/// drift between this mirror and either generation's WGSL fails the
/// build on whichever side moved.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PostParams {
    /// xy = the scene texel size (1/width, 1/height), zw = the
    /// bloom mip's (unused by the shader today — carried for the
    /// documented layout).
    pub texel: [f32; 4],
    pub bloom_strength: f32,
    pub _pad: [f32; 3],
}

const _: () = assert!(size_of::<PostParams>() == shader_layout_pins::POST_PARAMS_SIZE);
const _: () = assert!(
    std::mem::offset_of!(PostParams, texel) == shader_layout_pins::POST_PARAMS_SCENE_TEXEL_OFFSET
);
const _: () = assert!(
    std::mem::offset_of!(PostParams, bloom_strength)
        == shader_layout_pins::POST_PARAMS_BLOOM_STRENGTH_OFFSET
);

/// One post frame's recording inputs — the same values the
/// main-pass branch of `vulkan::render_frame` holds (the flat
/// render_frame precedent: the frame flow owns them, the chain
/// consumes them; grouping THIS side keeps the record call
/// readable without restructuring the caller).
pub(crate) struct PostFrameInputs<'a> {
    pub slot: usize,
    pub image_index: u32,
    pub extent: vk::Extent2D,
    /// The HDR scene pass's clear color — the SAME value the main
    /// pass would clear with (the corner/shadowed convention).
    pub clear_color: [f32; 4],
    pub corner_params: Option<&'a FrameParams>,
    pub proxy: Option<&'a ProxyFrameUpload<'a>>,
    /// The per-kind corner material sets the frame flow validated
    /// (npc, vehicle, rain — the rain kind's joined the Era-2
    /// package C; the array grew from two to three).
    pub proxy_sets: Option<[vk::DescriptorSet; 3]>,
    pub shadowed: Option<&'a ShadowFrameParams>,
    pub sky: Option<&'a SkyFrameParams>,
    /// The wet reflection's ground re-draw placement (the frame
    /// plan's derived field, S3 — previously this carried only the
    /// wet bit and the record re-derived `Hdr` from it): the re-draw
    /// lands inside THIS pass (the HDR one) after the mesh draws —
    /// the frame flow's mirrored-scene pass and barrier already
    /// preceded the scene pass; `None` keeps a dry frame off it.
    pub ground: super::scene_record::GroundRedrawPass,
    /// R11: the CAMERA culling plan (the material-sorted surviving
    /// ranges) — the SAME plan the main pass's scene recorder
    /// consumes (one camera, one plan, both pass variants); `None`
    /// is the flat default (whole material ranges, byte-identical).
    pub visible: Option<&'a crate::scene_culling::SurvivingRanges<'a>>,
}

/// The extent-bound half of the post state: the per-slot HDR and
/// bloom images, every framebuffer (including the post pass's own
/// per-swapchain-image set), and the per-slot descriptor sets that
/// bind the images. Rebuilt whenever the swapchain's extent or
/// view set changes (the rebuild-safety proof is the module
/// header's — only a recreation can change either, and a
/// recreation idles the device first).
struct PostTargets {
    extent: (u32, u32),
    /// The swapchain generation when this bundle was created — the
    /// view set's identity (recreation produces a new generation;
    /// Vulkan permits handle reuse, so a numerical view handle could
    /// recur after destruction). (corrective finding 7)
    swapchain_generation: u64,
    hdr_images: Vec<vk::Image>,
    hdr_memories: Vec<vk::DeviceMemory>,
    hdr_views: Vec<vk::ImageView>,
    /// THE B14/R5 TWO-PHASE DEPTH OWNERSHIP: on a CREATING build
    /// (no matching shared bundle) these hold the registered handles
    /// for the fault-injection unwind — a fault anywhere later in
    /// the build releases them via this bundle's `release` — until
    /// the build's COMMIT moves them into the shared bundle, leaving
    /// both vectors EMPTY in a committed bundle (the release drains
    /// are then no-ops). On a REUSING build (the wet-first order)
    /// they stay empty throughout.
    hdr_depth_images: Vec<vk::Image>,
    hdr_depth_memories: Vec<vk::DeviceMemory>,
    hdr_depth_views: Vec<vk::ImageView>,
    bloom_a_images: Vec<vk::Image>,
    bloom_a_memories: Vec<vk::DeviceMemory>,
    bloom_a_views: Vec<vk::ImageView>,
    bloom_b_images: Vec<vk::Image>,
    bloom_b_memories: Vec<vk::DeviceMemory>,
    bloom_b_views: Vec<vk::ImageView>,
    /// Per frame slot (the HDR scene pass's target).
    hdr_framebuffers: Vec<vk::Framebuffer>,
    /// Per frame slot (the bright and vertical-blur passes write
    /// bloom_a; the horizontal blur writes bloom_b).
    bloom_a_framebuffers: Vec<vk::Framebuffer>,
    bloom_b_framebuffers: Vec<vk::Framebuffer>,
    /// Per swapchain image (the post pass's target).
    post_framebuffers: Vec<vk::Framebuffer>,
    /// The bloom chain's per-slot sets: bright (reads the HDR
    /// view), blur_h (reads bloom_a), blur_v (reads bloom_b) —
    /// one pool, the shared single-binding layout.
    bloom_pool: vk::DescriptorPool,
    bright_sets: [vk::DescriptorSet; 2],
    blur_h_sets: [vk::DescriptorSet; 2],
    blur_v_sets: [vk::DescriptorSet; 2],
    /// The post pass's per-slot sets (the HDR view, the final mip
    /// view, the linear sampler, the PostParams uniform).
    post_pool: vk::DescriptorPool,
    post_sets: [vk::DescriptorSet; 2],
}

/// THE B14/R5 SHARED DEPTH ATTACHMENTS (P5's aliasing decision —
/// the DEPTH PAIR): the per-slot full-extent depth images the HDR
/// scene pass and the wet reflection pass ALIAS. One image object
/// serves both passes' framebuffers (the "spare-image reuse" form —
/// no `VK_IMAGE_CREATE_ALIAS_BIT`, no second image: the pair's
/// lifetimes are disjoint within the frame by the cascade's fixed
/// pass order — the reflection pass ends before the scene pass
/// begins — and the two passes' depth writes are separated by the
/// explicit WAW barrier the reflection state records between them,
/// `ReflectionResources::record_read_barrier`).
///
/// OWNERSHIP: whichever extent-bound family built FIRST created the
/// images (registered to its own partial for the fault-injection
/// unwind — a fault anywhere in that build releases them — and
/// MOVED here at that build's commit, after every fallible step
/// succeeded); the second family creates only its OWN views over
/// them. The census consequence: a family that builds alone
/// (post-only or wet-only) allocates exactly the images it always
/// did (the shared pair replaces its own one-for-one); only the
/// compositions that run BOTH families drop the duplicate — the
/// measured prize (E-17): 2 × extent-px × depth-bytes per slot
/// pair, 7,372,800 B at 720p/D32 through 66,355,200 B at 4K.
///
/// FRAME-SLOT OWNERSHIP (the ping-pong proof, extended to both
/// passes): slot S's image is written by slot S's reflection pass
/// and slot S's HDR scene pass, inside the frame that first waited
/// slot S's fence — the whole-submission fence covers both passes'
/// writes before the slot's next reuse two frames later.
///
/// RELEASE ORDER (load-bearing): both families' framebuffers bind
/// views of these images, so every family framebuffer and depth
/// view dies BEFORE the images — the coordinated stale release in
/// `frame_prepare::ensure_extent_targets` (post bundle, reflection
/// bundle, then this) and `PipelineState::destroy`'s order
/// (post, reflection, then this) maintain it.
pub(crate) struct SharedDepthTargets {
    extent: (u32, u32),
    /// The swapchain generation when this bundle was created — the
    /// same key domain the post and reflection bundles key on (only
    /// a recreation, already device-idle, can change it).
    swapchain_generation: u64,
    images: Vec<vk::Image>,
    memories: Vec<vk::DeviceMemory>,
}

impl SharedDepthTargets {
    /// The creating family's commit form: takes ownership of the
    /// images + memories that family's partial registered (the
    /// commit point — after every fallible step of that build
    /// succeeded).
    pub(super) fn new(
        extent: (u32, u32),
        swapchain_generation: u64,
        images: Vec<vk::Image>,
        memories: Vec<vk::DeviceMemory>,
    ) -> Self {
        Self {
            extent,
            swapchain_generation,
            images,
            memories,
        }
    }

    /// The extent-bound cache key: this bundle serves a family's
    /// build only when both the extent and the swapchain generation
    /// match (the same test the families' own bundles run).
    pub(super) fn matches(&self, extent: (u32, u32), swapchain_generation: u64) -> bool {
        self.extent == extent && self.swapchain_generation == swapchain_generation
    }

    /// The per-slot images — the second family's view creation and
    /// the reflection state's WAW barrier consume these handles.
    pub(super) fn images(&self) -> &[vk::Image] {
        &self.images
    }

    /// Releases every handle exactly once; valid only while the
    /// device is idle AND after every family framebuffer that binds
    /// a view of these images has been destroyed (the coordinated
    /// release order — see the struct doc).
    pub(super) fn release(&mut self, ctx: &VulkanContext) {
        // SAFETY: owned by this bundle; the callers maintain the
        // idle-device and framebuffer-first ordering proofs.
        unsafe {
            for memory in self.memories.drain(..) {
                ctx.free_target_memory(memory);
            }
            for image in self.images.drain(..) {
                ctx.destroy_target_image(image);
            }
        }
    }

    /// The coordinated stale release's shared half: release when
    /// the key no longer matches. Called only AFTER the families'
    /// own stale bundles released theirs (their framebuffers and
    /// views first) — `frame_prepare::ensure_extent_targets`'s
    /// order.
    pub(super) fn release_if_stale(
        &mut self,
        ctx: &VulkanContext,
        extent: (u32, u32),
        swapchain_generation: u64,
    ) {
        if !self.matches(extent, swapchain_generation) {
            self.release(ctx);
        }
    }
}

/// Creates ONE depth view over an EXISTING shared image (the B14/R5
/// depth pair's second-family arm: the wet-first order's post build,
/// the post-first order's reflection build). Fault-checked at the
/// CREATING family's site so the injection cells keep firing on the
/// reuse path (the late-ordinal Wet View cell counts these).
///
/// # Safety
/// `image` must belong to a live `SharedDepthTargets` that outlives
/// the view being created (the owner's release runs after this
/// family's bundle).
pub(super) fn create_shared_depth_view(
    ctx: &VulkanContext,
    site: TargetFaultSite,
    image: vk::Image,
    format: vk::Format,
    views: &mut Vec<vk::ImageView>,
    what: &str,
) -> Result<(), RendererError> {
    let subresource = vk::ImageSubresourceRange {
        aspect_mask: super::depth_aspect(format),
        level_count: 1,
        layer_count: 1,
        ..Default::default()
    };
    let view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(subresource);
    // Fault check before view creation (the caller family's site).
    ctx.check_target_fault(site, TargetFaultStage::View)?;
    // SAFETY: pushed immediately after creation; the caller's
    // partial-bundle release unwinds it on a later fault (the
    // finding-8 immediate-registration discipline).
    let view = unsafe { ctx.create_target_image_view(&view_info, what) }?;
    views.push(view);
    Ok(())
}

/// The lazily-created post state, owned by [`super::PipelineState`]
/// (dies with the pipelines that read it; a replacement re-ensures
/// an identical set before installation — finding A).
pub(crate) struct PostResources {
    /// The HDR scene pass (RGBA16F color + depth; color's final
    /// layout SHADER_READ_ONLY_OPTIMAL — the bloom and post passes
    /// sample it).
    hdr_pass: vk::RenderPass,
    /// The post pass (the swapchain's color format, no depth; the
    /// composite + tonemap, leaving the image in PRESENT_SRC_KHR).
    post_pass: vk::RenderPass,
    /// The bloom passes (RGBA16F, no depth, load DONT_CARE — the
    /// fullscreen triangle overwrites every texel; final layout
    /// SHADER_READ_ONLY_OPTIMAL).
    bloom_pass: vk::RenderPass,
    /// The renderer's depth format (the HDR depth attachments
    /// share it — the corrective-F discipline).
    depth_format: vk::Format,
    /// The corner lit pipeline bound to the HDR pass (the same
    /// layout, shader, and state as the main one — the render pass
    /// differs, which is the compatibility boundary).
    lit_hdr: vk::Pipeline,
    /// The instanced-proxy pipeline bound to the HDR pass.
    proxy_hdr: vk::Pipeline,
    /// The shadowed lit pipeline bound to the HDR pass — created
    /// at the first SHADOWED post frame (the shadow state's own
    /// lazy existence precedes it; the frame flow ensures that
    /// order).
    shadowed_hdr: Option<vk::Pipeline>,
    /// The sky pipeline bound to the HDR pass — created at the
    /// first SKY post frame (the same ordering argument).
    sky_hdr: Option<vk::Pipeline>,
    /// The rain kind's pipeline bound to the HDR pass (the unlit
    /// blended particle variant — the Era-2 package C third
    /// populated kind), created at the first populated POST frame
    /// (the `ensure_shadowed_hdr` precedent: the same particle
    /// module and corner proxy layout as the main-pass rain
    /// pipeline, built against THIS pass's R16G16B16A16
    /// attachments). Idempotent; re-ensured on replacement.
    rain_hdr: Option<vk::Pipeline>,
    bright_pipeline: vk::Pipeline,
    blur_h_pipeline: vk::Pipeline,
    blur_v_pipeline: vk::Pipeline,
    post_pipeline: vk::Pipeline,
    bloom_layout: vk::DescriptorSetLayout,
    post_layout: vk::DescriptorSetLayout,
    /// The pipeline layouts wrapping the descriptor layouts (the
    /// pipelines bind these; the sets bind the descriptor layouts).
    bloom_pipeline_layout: vk::PipelineLayout,
    post_pipeline_layout: vk::PipelineLayout,
    /// The linear, CLAMP_TO_EDGE sampler the post pass's bilinear
    /// bloom upsample reads through.
    sampler: vk::Sampler,
    params_buffer: vk::Buffer,
    params_memory: vk::DeviceMemory,
    params_mapped: *mut core::ffi::c_void,
    targets: Option<PostTargets>,
}

/// Creates one descriptor set layout (the extent-free half of the
/// `descriptors::create_sets` pattern — the post state's layouts
/// survive target rebuilds, so they are created once here).
fn create_layout(
    ctx: &VulkanContext,
    bindings: &[vk::DescriptorSetLayoutBinding<'_>],
) -> Result<vk::DescriptorSetLayout, RendererError> {
    // SAFETY: fresh object; the caller owns it from creation.
    unsafe {
        ctx.device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(bindings),
            None,
        )
    }
    .map_err(|error| RendererError::vk(error, "post descriptor set layout"))
}

/// Allocates a pool and `N` sets FROM a given layout (the post
/// targets' sets are extent-bound; the layout is not — this is
/// `descriptors::create_sets` split at its seam, with the same
/// allocation counters).
fn create_pool_sets<const N: usize>(
    ctx: &VulkanContext,
    layout: vk::DescriptorSetLayout,
    sizes: &[vk::DescriptorPoolSize],
    capacity: u32,
) -> Result<(vk::DescriptorPool, [vk::DescriptorSet; N]), RendererError> {
    // SAFETY: fresh pool; the sets allocated from it reference the
    // caller's live layout; on allocation failure the pool is
    // released before the error escapes.
    unsafe {
        let pool = ctx
            .device
            .create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(capacity)
                    .pool_sizes(sizes),
                None,
            )
            .map_err(|error| RendererError::vk(error, "post descriptor pool"))?;
        ctx.descriptor_pools.set(ctx.descriptor_pools.get() + 1);
        match ctx.device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(pool)
                .set_layouts(&[layout; N]),
        ) {
            Ok(sets) => {
                ctx.descriptor_sets
                    .set(ctx.descriptor_sets.get() + N as u64);
                Ok((pool, std::array::from_fn(|index| sets[index])))
            }
            Err(error) => {
                ctx.device.destroy_descriptor_pool(pool, None);
                Err(RendererError::vk(error, "post descriptor sets"))
            }
        }
    }
}

impl PostResources {
    /// Builds the extent-free half of the post state: the three
    /// render passes, the scene pipelines (the corner lit and
    /// proxy pipelines always — their layouts exist from
    /// construction; the shadowed and sky variants lazily), the
    /// bloom and post pipelines, the descriptor layouts, the
    /// sampler, and the PostParams uniform. Partial-construction
    /// safe: `release` frees exactly what exists.
    pub(super) fn new(
        ctx: &VulkanContext,
        swapchain_format: vk::Format,
        depth_format: vk::Format,
        lit_layout: vk::PipelineLayout,
        proxy_layout: vk::PipelineLayout,
    ) -> Result<Self, RendererError> {
        let mut partial = PostResources {
            hdr_pass: vk::RenderPass::null(),
            post_pass: vk::RenderPass::null(),
            bloom_pass: vk::RenderPass::null(),
            depth_format,
            lit_hdr: vk::Pipeline::null(),
            proxy_hdr: vk::Pipeline::null(),
            shadowed_hdr: None,
            sky_hdr: None,
            rain_hdr: None,
            bright_pipeline: vk::Pipeline::null(),
            blur_h_pipeline: vk::Pipeline::null(),
            blur_v_pipeline: vk::Pipeline::null(),
            post_pipeline: vk::Pipeline::null(),
            bloom_layout: vk::DescriptorSetLayout::null(),
            post_layout: vk::DescriptorSetLayout::null(),
            bloom_pipeline_layout: vk::PipelineLayout::null(),
            post_pipeline_layout: vk::PipelineLayout::null(),
            sampler: vk::Sampler::null(),
            params_buffer: vk::Buffer::null(),
            params_memory: vk::DeviceMemory::null(),
            params_mapped: core::ptr::null_mut(),
            targets: None,
        };
        if let Err(error) = partial.build(ctx, swapchain_format, lit_layout, proxy_layout) {
            partial.release(ctx);
            return Err(error);
        }
        Ok(partial)
    }

    fn build(
        &mut self,
        ctx: &VulkanContext,
        swapchain_format: vk::Format,
        lit_layout: vk::PipelineLayout,
        proxy_layout: vk::PipelineLayout,
    ) -> Result<(), RendererError> {
        // --- the HDR scene render pass: RGBA16F color (final
        // layout SHADER_READ — the bloom/post passes sample it) +
        // the renderer's own depth format. The external dependency
        // is the main pass's own form (the color/depth write
        // availability barrier — consistent with the pass it
        // replaces; the acquire's COLOR_ATTACHMENT_OUTPUT wait
        // covers it either way).
        let color_attachment = vk::AttachmentDescription::default()
            .format(HDR_FORMAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
        // The depth attachment's stencil ops are DONT_CARE because the
        // depth pass writes only depth (no stencil operations), and
        // the HDR depth attachment is used only for depth testing,
        // not for stencil. The format may be D24_S8, but the
        // attachment doesn't use stencil operations (corrective
        // finding 4).
        let depth_attachment = vk::AttachmentDescription::default()
            .format(self.depth_format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::DONT_CARE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
        let attachments = [color_attachment, depth_attachment];
        let color_reference = vk::AttachmentReference {
            attachment: 0,
            layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        };
        let depth_reference = vk::AttachmentReference {
            attachment: 1,
            layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let color_references = [color_reference];
        let subpass = vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color_references)
            .depth_stencil_attachment(&depth_reference);
        let dependency = vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                    | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
            )
            .src_access_mask(vk::AccessFlags::empty())
            .dst_stage_mask(
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                    | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
            )
            .dst_access_mask(
                vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                    | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            );
        // The ordering the bloom and composite passes rely on (finding 9):
        // the color writes (and final transition to SHADER_READ) happen
        // before the bloom pass's fragment reads and the composite's
        // final fragment reads. Vulkan orders the final transition before
        // the visibility operations of outgoing external dependencies.
        let outgoing_dependency = vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        let subpasses = [subpass];
        let dependencies = [dependency, outgoing_dependency];
        let render_pass_info = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpasses)
            .dependencies(&dependencies);
        // SAFETY: fresh object; the partial state owns it from
        // creation and `release` frees it exactly once.
        self.hdr_pass = unsafe { ctx.device.create_render_pass(&render_pass_info, None) }
            .map_err(|error| RendererError::vk(error, "post HDR render pass"))?;

        // --- the bloom render pass: one RGBA16F attachment (load
        // DONT_CARE — the fullscreen triangle overwrites every
        // texel; final layout SHADER_READ). TWO external
        // dependencies: the prior pass's color writes (and its
        // final layout transition) happen-before this pass's
        // fragment reads, and the prior READS happen-before this
        // pass's color writes (the vertical blur writes the image
        // the horizontal blur just read).
        let bloom_attachment = vk::AttachmentDescription::default()
            .format(HDR_FORMAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::DONT_CARE)
            .store_op(vk::AttachmentStoreOp::STORE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
        let bloom_attachments = [bloom_attachment];
        let bloom_color_reference = vk::AttachmentReference {
            attachment: 0,
            layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        };
        let bloom_color_references = [bloom_color_reference];
        let bloom_subpass = vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&bloom_color_references);
        let read_dependency = vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        let write_dependency = vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::SHADER_READ)
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE);
        // The ordering the composite pass relies on (finding 9): the
        // bloom pass's color writes (and final transition to SHADER_READ)
        // happen before the composite's fragment reads. Vulkan orders
        // the final transition before the visibility operations of
        // outgoing external dependencies.
        let outgoing_dependency = vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        let bloom_subpasses = [bloom_subpass];
        let bloom_dependencies = [read_dependency, write_dependency, outgoing_dependency];
        let bloom_pass_info = vk::RenderPassCreateInfo::default()
            .attachments(&bloom_attachments)
            .subpasses(&bloom_subpasses)
            .dependencies(&bloom_dependencies);
        // SAFETY: as above.
        self.bloom_pass = unsafe { ctx.device.create_render_pass(&bloom_pass_info, None) }
            .map_err(|error| RendererError::vk(error, "post bloom render pass"))?;

        // --- the post render pass: the swapchain's color format,
        // no depth, load DONT_CARE (the fullscreen triangle
        // overwrites), final layout PRESENT_SRC_KHR — the image
        // leaves the frame exactly as the main pass leaves it (the
        // capture path's PRESENT_SRC → TRANSFER_SRC transition and
        // the present machinery are untouched). The dependencies:
        // the composite's fragment reads of the HDR target and the
        // final mip (ordered behind every prior pass's writes by
        // the chained bloom dependencies), plus the main pass's
        // acquire-side form for the swapchain image itself.
        let post_attachment = vk::AttachmentDescription::default()
            .format(swapchain_format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::DONT_CARE)
            .store_op(vk::AttachmentStoreOp::STORE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::PRESENT_SRC_KHR);
        let post_attachments = [post_attachment];
        let post_color_reference = vk::AttachmentReference {
            attachment: 0,
            layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        };
        let post_color_references = [post_color_reference];
        let post_subpass = vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&post_color_references);
        let post_read_dependency = vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        let post_acquire_dependency = vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(vk::AccessFlags::empty())
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE);
        let post_subpasses = [post_subpass];
        let post_dependencies = [post_read_dependency, post_acquire_dependency];
        let post_pass_info = vk::RenderPassCreateInfo::default()
            .attachments(&post_attachments)
            .subpasses(&post_subpasses)
            .dependencies(&post_dependencies);
        // SAFETY: as above.
        self.post_pass = unsafe { ctx.device.create_render_pass(&post_pass_info, None) }
            .map_err(|error| RendererError::vk(error, "post render pass"))?;

        // --- the PostParams uniform (written once per extent at
        // target build; NO per-frame writes — the chain's only
        // uniform is extent-static).
        // L3g seam (design §9): resources.rs is migrated — this file
        // keeps its ash currency, so the usage flag converts at the
        // call and the handles round-trip at the binding below
        // (value-identical). Collapses at post_draw.rs's own migration.
        let (ffi_params_buffer, ffi_params_memory, params_mapped) = create_mapped_buffer(
            ctx,
            ftypes::BufferUsageFlags::UNIFORM_BUFFER,
            size_of::<PostParams>() as u64,
        )?;
        let params_buffer = vk::Buffer::from_raw(ffi_params_buffer.as_raw());
        let params_memory = vk::DeviceMemory::from_raw(ffi_params_memory.as_raw());
        self.params_buffer = params_buffer;
        self.params_memory = params_memory;
        self.params_mapped = params_mapped;

        // --- the linear sampler (the post pass's bilinear bloom
        // upsample; CLAMP_TO_EDGE so the sub-divisible extent tail
        // and the borders read the edge texels).
        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        // SAFETY: one live device owns this sampler until the
        // state's teardown.
        self.sampler = unsafe { ctx.device.create_sampler(&sampler_info, None) }
            .map_err(|error| RendererError::vk(error, "post sampler"))?;
        // SAFETY: the allocation counter is the context's own
        // (every sampler creation increments it — the textures
        // module's discipline).
        ctx.sampler_creations.set(ctx.sampler_creations.get() + 1);

        // --- the descriptor layouts. The bloom chain's: one
        // sampled image (the source of whichever pass binds it).
        // The post pass's: post.wgsl's finalized map — 0 the HDR
        // scene, 1 the final bloom mip, 2 the sampler, 3 the
        // PostParams uniform.
        let sampled = vk::DescriptorType::SAMPLED_IMAGE;
        let frag = vk::ShaderStageFlags::FRAGMENT;
        let bloom_bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(sampled)
            .descriptor_count(1)
            .stage_flags(frag)];
        // SAFETY: fresh object; the partial state owns it.
        self.bloom_layout = create_layout(ctx, &bloom_bindings)?;
        let post_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(sampled)
                .descriptor_count(1)
                .stage_flags(frag),
            // Binding 4 — NOT 1 — for the mip: post.wgsl's header
            // documents the build's binding-map remap (WGSL binding
            // 1 compiles onto descriptor 0, the 6-A atlas share —
            // a binding-1 mip would alias the scene target).
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(sampled)
                .descriptor_count(1)
                .stage_flags(frag),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(frag),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(frag),
        ];
        // SAFETY: as above.
        self.post_layout = create_layout(ctx, &post_bindings)?;
        // The pipeline layouts wrapping them (the bloom and post
        // pipelines bind these).
        let layouts = [self.bloom_layout];
        // SAFETY: the descriptor layout is owned above; the partial
        // state owns the pipeline layout immediately.
        self.bloom_pipeline_layout = unsafe {
            ctx.device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
                None,
            )
        }
        .map_err(|error| RendererError::vk(error, "post bloom pipeline layout"))?;
        let layouts = [self.post_layout];
        // SAFETY: as above.
        self.post_pipeline_layout = unsafe {
            ctx.device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
                None,
            )
        }
        .map_err(|error| RendererError::vk(error, "post pipeline layout"))?;

        // --- the pipelines. The scene variants mirror the main
        // pass's exactly (the same shader modules, vertex inputs,
        // rasterizers, depth, and blend — only the bound render
        // pass and layout owner differ, which is the whole
        // compatibility boundary).
        // L3g seam (design §9): resources.rs is migrated — the
        // returned module is ffi-typed; the round-trip sits at
        // the creation edge so the stage/pipeline builders + the
        // exactly-once drain below ride the ash value.
        // Collapses at post_draw.rs's own migration.
        let lit_module = vk::ShaderModule::from_raw(
            super::create_shader_module(
                ctx,
                include_bytes!(concat!(env!("OUT_DIR"), "/lit_scene.spv")),
            )?
            .as_raw(),
        );
        let lit_result = Self::scene_pipeline(
            ctx,
            lit_module,
            lit_layout,
            self.hdr_pass,
            "post lit hdr pipeline",
            false,
        );
        // SAFETY: consumed by the pipeline above (or failed with
        // none alive); destroyed exactly once.
        unsafe { ctx.device.destroy_shader_module(lit_module, None) };
        self.lit_hdr = lit_result?;

        // L3g seam: as above.
        let proxy_module = vk::ShaderModule::from_raw(
            super::create_shader_module(
                ctx,
                include_bytes!(concat!(env!("OUT_DIR"), "/instanced_proxy.spv")),
            )?
            .as_raw(),
        );
        let proxy_result = Self::scene_pipeline(
            ctx,
            proxy_module,
            proxy_layout,
            self.hdr_pass,
            "post proxy hdr pipeline",
            true,
        );
        // SAFETY: as above.
        unsafe { ctx.device.destroy_shader_module(proxy_module, None) };
        self.proxy_hdr = proxy_result?;

        // --- the bloom and post pipelines (the fullscreen-
        // triangle form — no vertex input, no depth, no culling,
        // dynamic viewport/scissor; the sky pipeline's own shape).
        // L3g seam: as above.
        let bloom_module = vk::ShaderModule::from_raw(
            super::create_shader_module(
                ctx,
                include_bytes!(concat!(env!("OUT_DIR"), "/bloom.spv")),
            )?
            .as_raw(),
        );
        let bloom_result: Result<(), RendererError> = (|| {
            for (entry, which) in [(c"fs_bright", 0usize), (c"fs_blur_h", 1), (c"fs_blur_v", 2)] {
                let pipeline = Self::fullscreen_pipeline(
                    ctx,
                    bloom_module,
                    entry,
                    self.bloom_pipeline_layout,
                    self.bloom_pass,
                    "post bloom pipeline",
                )?;
                match which {
                    0 => self.bright_pipeline = pipeline,
                    1 => self.blur_h_pipeline = pipeline,
                    _ => self.blur_v_pipeline = pipeline,
                }
            }
            Ok(())
        })();
        // SAFETY: as above.
        unsafe { ctx.device.destroy_shader_module(bloom_module, None) };
        bloom_result?;

        // --- the post pipeline. §3.3 (the sRGB post generation,
        // IDEA-BOARD / D-G5-3's flagged follow-up): the generation is
        // selected AT PIPELINE BUILD by the display transfer the
        // swapchain's format requires — the contract's "precisely
        // one display transfer per pair": the ENCODE generation
        // (post.spv, the plain-UNORM pairs' application-side
        // transfer — unchanged, byte-identical) or the NO-ENCODE
        // generation (post_srgb.spv, the `*_SRGB` attachments — the
        // hardware encodes on write, the shader stays linear). A
        // format outside the presentation contract refuses typed
        // here (the belt behind the surface ladder's own refusal —
        // never a silent double-encode).
        let transfer = crate::textures::display_transfer_for(
            ftypes::Format::from_raw(swapchain_format.as_raw()),
            ftypes::ColorSpaceKHR::SRGB_NONLINEAR,
        )
        .ok_or_else(|| {
            RendererError::Vulkan(format!(
                "the post generation serves the presentation contract's pairs (plain UNORM \
                 or _SRGB under SRGB_NONLINEAR); the swapchain's {swapchain_format:?} is \
                 outside it"
            ))
        })?;
        let post_spv: &[u8] = match transfer {
            crate::textures::DisplayTransfer::HardwareSrgbWrite => {
                include_bytes!(concat!(env!("OUT_DIR"), "/post_srgb.spv"))
            }
            crate::textures::DisplayTransfer::ShaderSrgbEncode => {
                include_bytes!(concat!(env!("OUT_DIR"), "/post.spv"))
            }
        };
        // L3g seam: as above.
        let post_module =
            vk::ShaderModule::from_raw(super::create_shader_module(ctx, post_spv)?.as_raw());
        let post_result = Self::fullscreen_pipeline(
            ctx,
            post_module,
            c"fs_main",
            self.post_pipeline_layout,
            self.post_pass,
            "post composite pipeline",
        );
        // SAFETY: as above.
        unsafe { ctx.device.destroy_shader_module(post_module, None) };
        self.post_pipeline = post_result?;

        Ok(())
    }

    /// The corner lit / proxy scene pipeline against the HDR pass —
    /// the exact config `PipelineState::assemble_pipelines`
    /// builds (the same vertex input, the lit CCW front face, the
    /// LESS depth, the plain color write), parameterized by the
    /// shader module and layout. `proxy` selects the two-binding
    /// instance-rate vertex input.
    fn scene_pipeline(
        ctx: &VulkanContext,
        module: vk::ShaderModule,
        layout: vk::PipelineLayout,
        render_pass: vk::RenderPass,
        what: &str,
        proxy: bool,
    ) -> Result<vk::Pipeline, RendererError> {
        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(module)
                .name(c"vs_main"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(module)
                .name(c"fs_main"),
        ];
        use crate::lit_mesh::LitVertex;
        use crate::proxy_mesh::ProxyVertex;
        let mesh_binding = vk::VertexInputBindingDescription {
            binding: 0,
            stride: if proxy {
                size_of::<ProxyVertex>() as u32
            } else {
                size_of::<LitVertex>() as u32
            },
            input_rate: vk::VertexInputRate::VERTEX,
        };
        let base_attributes = [
            vk::VertexInputAttributeDescription {
                binding: 0,
                location: 0,
                format: vk::Format::R32G32B32_SFLOAT,
                offset: 0,
            },
            vk::VertexInputAttributeDescription {
                binding: 0,
                location: 1,
                format: vk::Format::R32G32B32_SFLOAT,
                offset: 12,
            },
            vk::VertexInputAttributeDescription {
                binding: 0,
                location: 2,
                format: vk::Format::R32G32_SFLOAT,
                offset: if proxy {
                    std::mem::offset_of!(ProxyVertex, uv) as u32
                } else {
                    std::mem::offset_of!(LitVertex, uv) as u32
                },
            },
        ];
        // The 6-E instance-rate binding for the proxy variant: the
        // packed transform + tint columns (the
        // proxy_instances::pack layout).
        let instance_binding = vk::VertexInputBindingDescription {
            binding: 1,
            stride: crate::proxy_instances::INSTANCE_STRIDE as u32,
            input_rate: vk::VertexInputRate::INSTANCE,
        };
        let vec4 = vk::Format::R32G32B32A32_SFLOAT;
        let instance_attributes =
            [3, 4, 5, 6, 7].map(|location| vk::VertexInputAttributeDescription {
                binding: 1,
                location,
                format: vec4,
                offset: (location - 3) * 16,
            });
        let (bindings, attributes): (&[_], &[_]) = if proxy {
            (
                &[mesh_binding, instance_binding],
                &[
                    base_attributes[0],
                    base_attributes[1],
                    base_attributes[2],
                    instance_attributes[0],
                    instance_attributes[1],
                    instance_attributes[2],
                    instance_attributes[3],
                    instance_attributes[4],
                ],
            )
        } else {
            (&[mesh_binding], &base_attributes)
        };
        let inputs = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(bindings)
            .vertex_attribute_descriptions(attributes);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        // The corner and proxy meshes wind CCW about their outward
        // normals (the lit convention).
        let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::BACK)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .line_width(1.0);
        let multisampling = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(true)
            .depth_write_enable(true)
            .depth_compare_op(vk::CompareOp::LESS);
        let blend_attachments = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend =
            vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_attachments);
        let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic_state =
            vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&inputs)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&rasterizer)
            .multisample_state(&multisampling)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic_state)
            .layout(layout)
            .render_pass(render_pass)
            .subpass(0);
        // SAFETY: the module/layout/render pass are the caller's
        // live objects; the pipeline is returned to the state that
        // owns it.
        unsafe {
            ctx.device
                .create_graphics_pipelines(ctx.pipeline_cache, &[info], None)
        }
        .map_err(|(_, error)| RendererError::vk(error, what))
        .map(|pipelines| pipelines[0])
    }

    /// The shadowed lit pipeline against the HDR pass (created at
    /// the first shadowed post frame; the shadow state — ensured
    /// before the post ensure by the frame flow — owns the layout).
    pub(super) fn ensure_shadowed_hdr(
        &mut self,
        ctx: &VulkanContext,
        shadowed_layout: vk::PipelineLayout,
    ) -> Result<(), RendererError> {
        if self.shadowed_hdr.is_some() {
            return Ok(());
        }
        // L3g seam: as above.
        let module = vk::ShaderModule::from_raw(
            super::create_shader_module(
                ctx,
                include_bytes!(concat!(env!("OUT_DIR"), "/lit_scene_shadowed.spv")),
            )?
            .as_raw(),
        );
        let result = Self::scene_pipeline(
            ctx,
            module,
            shadowed_layout,
            self.hdr_pass,
            "post shadowed hdr pipeline",
            false,
        );
        // SAFETY: consumed by the pipeline above (or failed with
        // none alive); destroyed exactly once.
        unsafe { ctx.device.destroy_shader_module(module, None) };
        self.shadowed_hdr = Some(result?);
        Ok(())
    }

    /// The sky pipeline against the HDR pass (created at the first
    /// sky post frame; the sky state owns the layout).
    pub(super) fn ensure_sky_hdr(
        &mut self,
        ctx: &VulkanContext,
        sky_layout: vk::PipelineLayout,
    ) -> Result<(), RendererError> {
        if self.sky_hdr.is_some() {
            return Ok(());
        }
        // L3g seam: as above.
        let module = vk::ShaderModule::from_raw(
            super::create_shader_module(ctx, include_bytes!(concat!(env!("OUT_DIR"), "/sky.spv")))?
                .as_raw(),
        );
        // The sky pipeline's own shape: no vertex input, NO depth
        // test and NO write, no culling (the fullscreen triangle).
        let result = Self::fullscreen_pipeline(
            ctx,
            module,
            c"fs_main",
            sky_layout,
            self.hdr_pass,
            "post sky hdr pipeline",
        );
        // SAFETY: consumed by the pipeline above (or failed with
        // none alive); destroyed exactly once.
        unsafe { ctx.device.destroy_shader_module(module, None) };
        self.sky_hdr = Some(result?);
        Ok(())
    }

    /// The rain kind's pipeline against the HDR pass (created at
    /// the first populated post frame — the `ensure_shadowed_hdr`
    /// precedent; the corner proxy layout is the caller's — the
    /// live pipeline state's own, the same layout the main-pass rain
    /// pipeline binds, so the corner material sets bind unchanged).
    /// Idempotent; a failure leaves the prior state fully intact.
    pub(super) fn ensure_rain_hdr(
        &mut self,
        ctx: &VulkanContext,
        proxy_layout: vk::PipelineLayout,
    ) -> Result<(), RendererError> {
        if self.rain_hdr.is_some() {
            return Ok(());
        }
        // L3g seam: as above.
        let module = vk::ShaderModule::from_raw(
            super::create_shader_module(
                ctx,
                include_bytes!(concat!(env!("OUT_DIR"), "/particle.spv")),
            )?
            .as_raw(),
        );
        let result = Self::rain_hdr_pipeline(
            ctx,
            module,
            proxy_layout,
            self.hdr_pass,
            "post rain hdr pipeline",
        );
        // SAFETY: consumed by the pipeline above (or failed with
        // none alive); destroyed exactly once.
        unsafe { ctx.device.destroy_shader_module(module, None) };
        self.rain_hdr = Some(result?);
        Ok(())
    }

    /// The rain kind's scene pipeline against the HDR pass — the
    /// EXACT config `PipelineState::assemble_pipelines` builds for
    /// the main pass (the same two-binding proxy vertex input, the
    /// lit CCW front face, the depth TEST kept and the WRITE flipped
    /// off, the overlay blend attachment — the translucent-streak
    /// contract particle.wgsl's header documents), parameterized by
    /// the corner proxy layout. Not the `scene_pipeline` helper: the
    /// depth-write and blend states differ from every scene pipeline
    /// that helper builds, and folding them in would parameterize
    /// the helper for one caller.
    fn rain_hdr_pipeline(
        ctx: &VulkanContext,
        module: vk::ShaderModule,
        layout: vk::PipelineLayout,
        render_pass: vk::RenderPass,
        what: &str,
    ) -> Result<vk::Pipeline, RendererError> {
        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(module)
                .name(c"vs_main"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(module)
                .name(c"fs_main"),
        ];
        use crate::proxy_mesh::ProxyVertex;
        let mesh_binding = vk::VertexInputBindingDescription {
            binding: 0,
            stride: size_of::<ProxyVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        };
        // The 6-E instance-rate binding: the packed transform + tint
        // columns (the proxy_instances::pack layout — location 7's
        // .a is the instance alpha, the Era-2 package C claim).
        let instance_binding = vk::VertexInputBindingDescription {
            binding: 1,
            stride: crate::proxy_instances::INSTANCE_STRIDE as u32,
            input_rate: vk::VertexInputRate::INSTANCE,
        };
        let bindings = [mesh_binding, instance_binding];
        let vec4 = vk::Format::R32G32B32A32_SFLOAT;
        // The mesh's pos/normal/uv at locations 0-2 (the normal is
        // present in the format and ignored by the shader).
        let mesh_attributes = [
            vk::VertexInputAttributeDescription {
                binding: 0,
                location: 0,
                format: vk::Format::R32G32B32_SFLOAT,
                offset: 0,
            },
            vk::VertexInputAttributeDescription {
                binding: 0,
                location: 1,
                format: vk::Format::R32G32B32_SFLOAT,
                offset: 12,
            },
            vk::VertexInputAttributeDescription {
                binding: 0,
                location: 2,
                format: vk::Format::R32G32_SFLOAT,
                offset: std::mem::offset_of!(ProxyVertex, uv) as u32,
            },
        ];
        let instance_attributes =
            [3, 4, 5, 6, 7].map(|location| vk::VertexInputAttributeDescription {
                binding: 1,
                location,
                format: vec4,
                offset: (location - 3) * 16,
            });
        let all_attributes = [
            mesh_attributes[0],
            mesh_attributes[1],
            mesh_attributes[2],
            instance_attributes[0],
            instance_attributes[1],
            instance_attributes[2],
            instance_attributes[3],
            instance_attributes[4],
        ];
        let inputs = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&all_attributes);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        // The corner and proxy meshes wind CCW about their outward
        // normals (the lit convention); the rain streak quad follows
        // it.
        let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::BACK)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .line_width(1.0);
        let multisampling = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        // The rain contract: depth TEST on, depth WRITE off — rain
        // is occluded by geometry, never occludes.
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(true)
            .depth_write_enable(false)
            .depth_compare_op(vk::CompareOp::LESS);
        // The overlay precedent's attachment state verbatim.
        let blend_attachments = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ZERO)
            .alpha_blend_op(vk::BlendOp::ADD)];
        let blend =
            vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_attachments);
        let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic_state =
            vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&inputs)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&rasterizer)
            .multisample_state(&multisampling)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic_state)
            .layout(layout)
            .render_pass(render_pass)
            .subpass(0);
        // SAFETY: the module/layout/render pass are the caller's
        // live objects; the pipeline is returned to the state that
        // owns it.
        unsafe {
            ctx.device
                .create_graphics_pipelines(ctx.pipeline_cache, &[info], None)
        }
        .map_err(|(_, error)| RendererError::vk(error, what))
        .map(|pipelines| pipelines[0])
    }

    /// A fullscreen-triangle pipeline (the bloom and post passes'
    /// shape — no vertex input, no depth, no culling, dynamic
    /// viewport/scissor).
    fn fullscreen_pipeline(
        ctx: &VulkanContext,
        module: vk::ShaderModule,
        fragment_entry: &core::ffi::CStr,
        layout: vk::PipelineLayout,
        render_pass: vk::RenderPass,
        what: &str,
    ) -> Result<vk::Pipeline, RendererError> {
        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(module)
                .name(c"vs_main"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(module)
                .name(fragment_entry),
        ];
        let inputs = vk::PipelineVertexInputStateCreateInfo::default();
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .line_width(1.0);
        let multisampling = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(false)
            .depth_write_enable(false);
        let blend_attachments = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend =
            vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_attachments);
        let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic_state =
            vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&inputs)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&rasterizer)
            .multisample_state(&multisampling)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic_state)
            .layout(layout)
            .render_pass(render_pass)
            .subpass(0);
        // SAFETY: the module/layout/render pass are the caller's
        // live objects; the pipeline is returned to the state that
        // owns it.
        unsafe {
            ctx.device
                .create_graphics_pipelines(ctx.pipeline_cache, &[info], None)
        }
        .map_err(|(_, error)| RendererError::vk(error, what))
        .map(|pipelines| pipelines[0])
    }

    /// The HDR scene render pass object (the wet reflection's pass
    /// rides it — the attachment descriptions are identical, so the
    /// reflection framebuffers bind this pass directly).
    pub(super) fn hdr_render_pass(&self) -> vk::RenderPass {
        self.hdr_pass
    }

    /// Builds (or rebuilds) the extent-bound target bundle when the
    /// swapchain's extent or view set changed — a no-op when they
    /// match. SAFETY ARGUMENT (the rebuild proof): the extent and
    /// the swapchain views change ONLY through a swapchain
    /// recreation, and every recreation path in this renderer
    /// begins with `device_wait_idle` — so at the moment an
    /// existing bundle is released, no in-flight submission can
    /// still be reading or writing its images. The FIRST build has
    /// nothing in flight by definition (the state itself was just
    /// created). Called outside command recording.
    ///
    /// THE B14/R5 STALE-PATH CONTRACT: the coordinated stale release
    /// in `frame_prepare::ensure_extent_targets` — which runs before
    /// this with the same key — owns releasing a STALE bundle (both
    /// families' framebuffers must die before the shared depth
    /// images they view, so no family may release its own stale
    /// bundle unilaterally); a Some-but-stale bundle here is an
    /// internal ordering defect and fails visibly rather than
    /// risking the cross-family view lifetime.
    pub(super) fn ensure_targets(
        &mut self,
        ctx: &VulkanContext,
        extent: vk::Extent2D,
        swapchain_views: &[vk::ImageView],
        swapchain_generation: u64,
        shared_depth: &mut Option<SharedDepthTargets>,
    ) -> Result<(), RendererError> {
        if swapchain_views.is_empty() {
            return Err(RendererError::Vulkan(
                "the post chain requires swapchain views".into(),
            ));
        }
        if let Some(targets) = &self.targets
            && targets.extent == (extent.width, extent.height)
            && targets.swapchain_generation == swapchain_generation
        {
            return Ok(());
        }
        if self.targets.is_some() {
            return Err(RendererError::Vulkan(
                "the post targets are stale past the coordinated extent release".into(),
            ));
        }
        self.targets = Some(PostTargets::build(
            ctx,
            extent,
            swapchain_views,
            self.hdr_pass,
            self.bloom_pass,
            self.post_pass,
            self.bloom_layout,
            self.post_layout,
            self.sampler,
            self.depth_format,
            self.params_buffer,
            self.params_mapped,
            swapchain_generation,
            shared_depth,
        )?);
        Ok(())
    }

    /// The coordinated stale release's post half (B14/R5): release
    /// this state's extent-bound bundle when its key no longer
    /// matches — BEFORE the shared depth images (the framebuffers
    /// inside bind views of them). `frame_prepare` calls this, then
    /// the reflection state's twin, then the shared bundle's own
    /// `release_if_stale`.
    pub(super) fn release_stale_targets(
        &mut self,
        ctx: &VulkanContext,
        extent: vk::Extent2D,
        swapchain_generation: u64,
    ) {
        let stale = self.targets.as_ref().is_some_and(|targets| {
            targets.extent != (extent.width, extent.height)
                || targets.swapchain_generation != swapchain_generation
        });
        if stale {
            // SAFETY: the coordinated release runs only on the
            // stale key (a recreation path — already device-idle);
            // this family's framebuffers die before the shared
            // images it views (the caller's order).
            if let Some(mut targets) = self.targets.take() {
                targets.release(ctx);
            }
        }
    }

    /// Records the whole post chain for this frame — the five
    /// passes of the module header, replacing the main render pass
    /// (the postless frames never enter here; their path is
    /// byte-identical to the pre-package renderer). Returns the
    /// proxy draw calls recorded (the main-pass branch's own
    /// contract).
    ///
    /// # Safety
    /// `cmd` must be recording (past the shadow depth pass, before
    /// the capture/timestamp tail); `slot`'s fence wait passed (the
    /// sky/corner uniform regions this writes are disjoint per
    /// slot); the targets match the CURRENT swapchain (the frame
    /// flow ensured them after the acquire); `image_index` is the
    /// acquired image.
    pub(super) unsafe fn record(
        &self,
        ctx: &VulkanContext,
        pipes: &PipelineState,
        cmd: vk::CommandBuffer,
        inputs: &PostFrameInputs<'_>,
    ) -> u32 {
        let targets = self
            .targets
            .as_ref()
            .expect("the frame flow ensures the targets before recording");
        let slot = inputs.slot;
        let clear = [
            vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: inputs.clear_color,
                },
            },
            vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            },
        ];
        let full_viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: inputs.extent.width as f32,
            height: inputs.extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let full_scissor = vk::Rect2D {
            extent: inputs.extent,
            offset: vk::Offset2D { x: 0, y: 0 },
        };
        let bloom_extent = crate::post::bloom_extent((inputs.extent.width, inputs.extent.height));
        let bloom_viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: bloom_extent.0 as f32,
            height: bloom_extent.1 as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let bloom_scissor = vk::Rect2D {
            extent: vk::Extent2D {
                width: bloom_extent.0,
                height: bloom_extent.1,
            },
            offset: vk::Offset2D { x: 0, y: 0 },
        };
        let mut proxy_calls = 0;

        // 1. the HDR scene pass — the main pass's draw sequence,
        //    verbatim, through the HDR pipelines.
        // SAFETY: this slot's framebuffer and the per-slot images;
        // the draw states are the same disciplines the main pass
        // records (each write_frame happens after the slot's fence
        // wait — the frame flow's own proof).
        unsafe {
            ctx.device.cmd_begin_render_pass(
                cmd,
                &vk::RenderPassBeginInfo::default()
                    .render_pass(self.hdr_pass)
                    .framebuffer(targets.hdr_framebuffers[slot])
                    .render_area(full_scissor)
                    .clear_values(&clear),
                vk::SubpassContents::INLINE,
            );
            ctx.device.cmd_set_viewport(cmd, 0, &[full_viewport]);
            ctx.device.cmd_set_scissor(cmd, 0, &[full_scissor]);
            // The unified corner-scene recorder (finding 20, Phase B):
            // extracts the shared sky/corner/shadowed-ordinary/proxy sequence
            // from the HDR pass. Returns Some(proxy_calls) when corner-family
            // (shadowed or ordinary) was recorded, None when neither occurred
            // (the recorder's belt-check style guards skip un-ensured variants).
            // L3a seam (design §9 — the raw-handle conversion at the
            // un-migrated caller's edge): scene_record's
            // SceneTargetPipelines is ffi-typed (L3a migrated it wholly).
            // This module's OWN HDR pipelines remain ash-created until
            // post_draw.rs's migration (design §8's last pass); the
            // aggregate's faces are ffi since L3m, and skinned_draw's
            // producer faces are ffi since L3o. Their raw conversions
            // collapse at post_draw.rs's own migration; the three direct
            // skinned reads below are already one currency.
            let targets = scene_record::SceneTargetPipelines {
                sky: self.sky_hdr.map(|p| ftypes::Pipeline::from_raw(p.as_raw())),
                lit: Some(ftypes::Pipeline::from_raw(self.lit_hdr.as_raw())),
                shadowed: self
                    .shadowed_hdr
                    .map(|p| ftypes::Pipeline::from_raw(p.as_raw())),
                proxy: Some(ftypes::Pipeline::from_raw(self.proxy_hdr.as_raw())),
                // The rain kind's HDR variant — ensured at the first
                // populated post frame (the frame flow's
                // family-growth block); the belt-check guard below
                // stays as the not-yet-ensured safety net (the
                // sky_hdr shape).
                proxy_rain: self
                    .rain_hdr
                    .map(|p| ftypes::Pipeline::from_raw(p.as_raw())),
                // The npc kind's HDR skinned variant — ensured at the
                // first populated post frame (the frame flow's
                // family-growth block); a postless populated frame
                // never reaches this pass, and an unpopulated one
                // never draws proxies (the belt-check guard below).
                // L3o: the producer face is ffi-typed now — direct
                // handoff replaces the era's value-identical round-trip.
                proxy_skinned: pipes.skinned.as_ref().and_then(|s| s.skinned_hdr()),
                // The shadowed arm's HDR variant — ensured at the first
                // populated SHADOWED POST frame (the frame flow's
                // family-growth block); the belt-check below stays as the
                // not-yet-ensured safety net (the sky_hdr shape). L3o:
                // both producer faces are ffi-typed now — direct
                // handoffs replace the era's value-identical round-trips.
                shadowed_proxy_skinned: pipes
                    .shadowed_proxy
                    .as_ref()
                    .and_then(|s| s.skinned_shadowed_hdr()),
                shadowed_proxy_vehicle: pipes
                    .shadowed_proxy
                    .as_ref()
                    .and_then(|s| s.plain_shadowed_hdr()),
            };
            // The wet receiver's placement (finding 14): the ground
            // re-draw moved INSIDE the scene recorder, between the
            // opaque kinds and the translucent rain kind — the
            // ordered blend (the recorder's own comments document
            // the defect this corrects; the main pass passes its
            // own Main variant). The placement arrives as the frame
            // plan's derived field (S3) — the HDR variant for a wet
            // post frame, `None` on the dry one.
            let ground = inputs.ground;
            match scene_record::record_corner_scene(
                ctx,
                pipes,
                // L3a seam (design §9 — as the construction above):
                // post_draw.rs is un-migrated, so the command buffer and
                // the proxy sets arrive ash-typed; the raw-value
                // conversions collapse at post_draw.rs's own migration.
                ftypes::CommandBuffer::from_raw(cmd.as_raw()),
                slot,
                targets,
                inputs.corner_params,
                inputs.shadowed,
                inputs.sky,
                inputs.proxy,
                inputs
                    .proxy_sets
                    .map(|sets| sets.map(|set| ftypes::DescriptorSet::from_raw(set.as_raw()))),
                ground,
                inputs.visible,
            ) {
                Some(calls) => {
                    proxy_calls = calls;
                }
                None => {
                    // Neither corner-family draw ran; the recorder's belt-check
                    // guards skipped the un-ensured variants (e.g. self.sky_hdr
                    // or self.shadowed_hdr not yet created).
                }
            }
            // The Era-1 wet reflection's ground re-draw inside the
            // HDR scene pass moved INTO the recorder (finding 14 —
            // see the ground argument above; the mirrored-scene pass
            // and its barrier preceded this pass, the frame flow's
            // recording order).
            ctx.device.cmd_end_render_pass(cmd);
        }

        // 2–4. the bloom chain: bright (hdr → bloom_a), blur H
        //      (bloom_a → bloom_b), blur V (bloom_b → bloom_a, the
        //      final mip). One render pass, three framebuffers.
        // SAFETY: the per-slot targets and sets; the passes'
        // external dependencies order the writes and reads (the
        // module header's synchronization notes).
        unsafe {
            let passes = [
                (
                    self.bright_pipeline,
                    targets.bright_sets[slot],
                    targets.bloom_a_framebuffers[slot],
                ),
                (
                    self.blur_h_pipeline,
                    targets.blur_h_sets[slot],
                    targets.bloom_b_framebuffers[slot],
                ),
                (
                    self.blur_v_pipeline,
                    targets.blur_v_sets[slot],
                    targets.bloom_a_framebuffers[slot],
                ),
            ];
            for (pipeline, set, framebuffer) in passes {
                ctx.device.cmd_begin_render_pass(
                    cmd,
                    &vk::RenderPassBeginInfo::default()
                        .render_pass(self.bloom_pass)
                        .framebuffer(framebuffer)
                        .render_area(bloom_scissor)
                        .clear_values(&[]),
                    vk::SubpassContents::INLINE,
                );
                ctx.device.cmd_set_viewport(cmd, 0, &[bloom_viewport]);
                ctx.device.cmd_set_scissor(cmd, 0, &[bloom_scissor]);
                ctx.device
                    .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
                ctx.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.bloom_pipeline_layout,
                    0,
                    &[set],
                    &[],
                );
                ctx.device.cmd_draw(cmd, 3, 1, 0, 0);
                ctx.device.cmd_end_render_pass(cmd);
            }
        }

        // 5. the post pass — the composite + tonemap into the
        //    acquired swapchain image, leaving it in PRESENT_SRC.
        // SAFETY: the framebuffer is this frame's acquired image's;
        // the set binds this slot's HDR and final-mip views; the
        // pass's dependencies order the scene and blur writes
        // before the composite's reads, and the acquire semaphore
        // (waited at COLOR_ATTACHMENT_OUTPUT by the submission)
        // covers the swapchain image.
        unsafe {
            ctx.device.cmd_begin_render_pass(
                cmd,
                &vk::RenderPassBeginInfo::default()
                    .render_pass(self.post_pass)
                    .framebuffer(targets.post_framebuffers[inputs.image_index as usize])
                    .render_area(full_scissor)
                    .clear_values(&[]),
                vk::SubpassContents::INLINE,
            );
            ctx.device.cmd_set_viewport(cmd, 0, &[full_viewport]);
            ctx.device.cmd_set_scissor(cmd, 0, &[full_scissor]);
            ctx.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.post_pipeline);
            ctx.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.post_pipeline_layout,
                0,
                &[targets.post_sets[slot]],
                &[],
            );
            ctx.device.cmd_draw(cmd, 3, 1, 0, 0);
            ctx.device.cmd_end_render_pass(cmd);
        }
        proxy_calls
    }

    pub(super) fn destroy(mut self, ctx: &VulkanContext) {
        self.release(ctx);
    }

    /// Releases every handle exactly once; valid for both the
    /// fully-built and the partial state.
    fn release(&mut self, ctx: &VulkanContext) {
        // SAFETY: owned by this state; destroyed only while the
        // device is idle (replacement waits; teardown waits), after
        // the pipelines that reference these objects.
        unsafe {
            if let Some(mut targets) = self.targets.take() {
                targets.release(ctx);
            }
            if !self.params_mapped.is_null() {
                ctx.device.unmap_memory(self.params_memory);
                self.params_mapped = core::ptr::null_mut();
            }
            ctx.device.destroy_buffer(self.params_buffer, None);
            ctx.device.free_memory(self.params_memory, None);
            ctx.device.destroy_sampler(self.sampler, None);
            ctx.device.destroy_pipeline(self.post_pipeline, None);
            ctx.device.destroy_pipeline(self.blur_v_pipeline, None);
            ctx.device.destroy_pipeline(self.blur_h_pipeline, None);
            ctx.device.destroy_pipeline(self.bright_pipeline, None);
            if let Some(pipeline) = self.sky_hdr.take() {
                ctx.device.destroy_pipeline(pipeline, None);
            }
            if let Some(pipeline) = self.rain_hdr.take() {
                ctx.device.destroy_pipeline(pipeline, None);
            }
            if let Some(pipeline) = self.shadowed_hdr.take() {
                ctx.device.destroy_pipeline(pipeline, None);
            }
            ctx.device.destroy_pipeline(self.proxy_hdr, None);
            ctx.device.destroy_pipeline(self.lit_hdr, None);
            // Framebuffers before the render passes they reference.
            ctx.device.destroy_render_pass(self.post_pass, None);
            ctx.device.destroy_render_pass(self.bloom_pass, None);
            ctx.device.destroy_render_pass(self.hdr_pass, None);
            ctx.device
                .destroy_descriptor_set_layout(self.post_layout, None);
            ctx.device
                .destroy_descriptor_set_layout(self.bloom_layout, None);
            // The pipeline layouts die with the pipelines they
            // feed (after them — the vkDestroyDevice object-tracking
            // check that caught this order the first execution).
            ctx.device
                .destroy_pipeline_layout(self.bloom_pipeline_layout, None);
            ctx.device
                .destroy_pipeline_layout(self.post_pipeline_layout, None);
        }
    }
}

impl PostTargets {
    /// Builds the whole extent-bound bundle. Partial-construction
    /// safe: `release` frees exactly what exists.
    #[allow(clippy::too_many_arguments)]
    fn build(
        ctx: &VulkanContext,
        extent: vk::Extent2D,
        swapchain_views: &[vk::ImageView],
        hdr_pass: vk::RenderPass,
        bloom_pass: vk::RenderPass,
        post_pass: vk::RenderPass,
        bloom_layout: vk::DescriptorSetLayout,
        post_layout: vk::DescriptorSetLayout,
        sampler: vk::Sampler,
        depth_format: vk::Format,
        params_buffer: vk::Buffer,
        params_mapped: *mut core::ffi::c_void,
        swapchain_generation: u64,
        shared_depth: &mut Option<SharedDepthTargets>,
    ) -> Result<PostTargets, RendererError> {
        let mut partial = PostTargets {
            extent: (extent.width, extent.height),
            swapchain_generation,
            hdr_images: Vec::new(),
            hdr_memories: Vec::new(),
            hdr_views: Vec::new(),
            hdr_depth_images: Vec::new(),
            hdr_depth_memories: Vec::new(),
            hdr_depth_views: Vec::new(),
            bloom_a_images: Vec::new(),
            bloom_a_memories: Vec::new(),
            bloom_a_views: Vec::new(),
            bloom_b_images: Vec::new(),
            bloom_b_memories: Vec::new(),
            bloom_b_views: Vec::new(),
            hdr_framebuffers: Vec::new(),
            bloom_a_framebuffers: Vec::new(),
            bloom_b_framebuffers: Vec::new(),
            post_framebuffers: Vec::new(),
            bloom_pool: vk::DescriptorPool::null(),
            bright_sets: [vk::DescriptorSet::null(); 2],
            blur_h_sets: [vk::DescriptorSet::null(); 2],
            blur_v_sets: [vk::DescriptorSet::null(); 2],
            post_pool: vk::DescriptorPool::null(),
            post_sets: [vk::DescriptorSet::null(); 2],
        };
        if let Err(error) = partial.build_targets(
            ctx,
            extent,
            swapchain_views,
            hdr_pass,
            bloom_pass,
            post_pass,
            bloom_layout,
            post_layout,
            sampler,
            depth_format,
            params_buffer,
            params_mapped,
            swapchain_generation,
            shared_depth,
        ) {
            partial.release(ctx);
            return Err(error);
        }
        // THE B14/R5 COMMIT (the depth pair's creating arm): every
        // fallible step succeeded, so the depth images and memories
        // this build registered become the SHARED bundle — the
        // reflection state's next build (and this one's own
        // framebuffers) bind views of them. The vectors empty here,
        // making this bundle's own release a no-op for them; the
        // fault path above already released whatever existed. A
        // reusing build (the wet-first order) created none — the
        // vectors are empty and nothing commits.
        if !partial.hdr_depth_images.is_empty() {
            let shared = SharedDepthTargets::new(
                (extent.width, extent.height),
                swapchain_generation,
                std::mem::take(&mut partial.hdr_depth_images),
                std::mem::take(&mut partial.hdr_depth_memories),
            );
            // The coordinated stale release in `frame_prepare` owns
            // a prior bundle's death; this belt covers an impossible
            // stale survivor without leaking it.
            if let Some(mut old) = shared_depth.replace(shared) {
                old.release(ctx);
            }
        }
        Ok(partial)
    }

    #[allow(clippy::too_many_arguments)]
    fn build_targets(
        &mut self,
        ctx: &VulkanContext,
        extent: vk::Extent2D,
        swapchain_views: &[vk::ImageView],
        hdr_pass: vk::RenderPass,
        bloom_pass: vk::RenderPass,
        post_pass: vk::RenderPass,
        bloom_layout: vk::DescriptorSetLayout,
        post_layout: vk::DescriptorSetLayout,
        sampler: vk::Sampler,
        depth_format: vk::Format,
        params_buffer: vk::Buffer,
        params_mapped: *mut core::ffi::c_void,
        swapchain_generation: u64,
        shared_depth: &Option<SharedDepthTargets>,
    ) -> Result<(), RendererError> {
        let slots = FRAMES_IN_FLIGHT as usize;
        let scene_extent = (extent.width, extent.height);
        let bloom_extent = crate::post::bloom_extent(scene_extent);

        // The PostParams block, written once for this extent (no
        // per-frame uniforms anywhere in the chain).
        // SAFETY: the coherent mapping is written before any
        // submission that reads it (the sets below bind it).
        unsafe {
            params_mapped.cast::<PostParams>().write(PostParams {
                texel: [
                    1.0 / scene_extent.0 as f32,
                    1.0 / scene_extent.1 as f32,
                    1.0 / bloom_extent.0 as f32,
                    1.0 / bloom_extent.1 as f32,
                ],
                bloom_strength: BLOOM_STRENGTH,
                _pad: [0.0; 3],
            });
        }

        // --- the per-slot images: the HDR color target + its depth
        // attachment at the scene extent, the two bloom mips at
        // the 1/4 extent (the shadow-map creation pattern).
        //
        // The create_image closure takes an explicit aspect mask so it
        // can handle depth formats correctly (corrective finding 4):
        // D32_SFLOAT and D16_UNORM → DEPTH, D24_UNORM_S8_UINT →
        // DEPTH | STENCIL, color → COLOR.
        //
        // The closure now takes the partial bundle's image/memory/view
        // vectors as parameters, and pushes each handle immediately
        // after its successful creation (corrective finding 8:
        // immediate registration to avoid leaks on partial failure).
        //
        // The diagnostic fault-injection seam (corrective findings 3+8)
        // checks before each fallible step. On the first matching fault,
        // returns RendererError::InjectedFault instead of proceeding.
        let create_image = |format: vk::Format,
                            image_extent: (u32, u32),
                            usage: vk::ImageUsageFlags,
                            aspect: vk::ImageAspectFlags,
                            images: &mut Vec<vk::Image>,
                            memories: &mut Vec<vk::DeviceMemory>,
                            views: &mut Vec<vk::ImageView>,
                            what: &str|
         -> Result<(), RendererError> {
            let image_info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(vk::Extent3D {
                    width: image_extent.0,
                    height: image_extent.1,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            // Fault check before image creation (site: Post, stage: Image)
            ctx.check_target_fault(TargetFaultSite::Post, TargetFaultStage::Image)?;
            // SAFETY: fresh object; push it to the partial bundle's
            // image vector immediately so release() can free it on error.
            let image = unsafe { ctx.create_target_image(&image_info, what) }?;
            images.push(image);
            // SAFETY: ash FFI — the image was just created and
            // pushed to the partial bundle (the immediate-
            // registration discipline); the requirements query is a
            // plain copy.
            let requirements = unsafe { ctx.device.get_image_memory_requirements(image) };
            // Fault check before memory type lookup (site: Post, stage: MemoryLookup)
            ctx.check_target_fault(TargetFaultSite::Post, TargetFaultStage::MemoryLookup)?;
            // L3g seam (design §9): resources.rs is migrated — this
            // file keeps its ash currency, so the flags request converts
            // at this edge (value-identical). Collapses at post_draw.rs's
            // own migration.
            let memory_index = find_memory_type(
                ctx,
                requirements.memory_type_bits,
                ftypes::MemoryPropertyFlags::from_raw(
                    vk::MemoryPropertyFlags::DEVICE_LOCAL.as_raw(),
                ),
            )
            .ok_or_else(|| RendererError::NoDevice("no DEVICE_LOCAL memory".into()))?;
            let memory_info = vk::MemoryAllocateInfo::default()
                .allocation_size(requirements.size)
                .memory_type_index(memory_index);
            // Fault check before memory allocation (site: Post, stage: Memory)
            ctx.check_target_fault(TargetFaultSite::Post, TargetFaultStage::Memory)?;
            // SAFETY: push the memory immediately after allocation
            // (it's bound to the image we just pushed).
            let memory = unsafe { ctx.allocate_target_memory(&memory_info, what) }?;
            memories.push(memory);
            // Fault check before memory binding (site: Post, stage: Bind)
            ctx.check_target_fault(TargetFaultSite::Post, TargetFaultStage::Bind)?;
            // SAFETY: the image and memory are the partial bundle's
            // own fresh pair (both pushed above, index-aligned),
            // each never bound before (Vulkan allows exactly one
            // binding), sized by the requirements the same pair
            // produced.
            unsafe { ctx.device.bind_image_memory(image, memory, 0) }
                .map_err(|error| RendererError::vk(error, what))?;
            let subresource = vk::ImageSubresourceRange {
                aspect_mask: aspect,
                level_count: 1,
                layer_count: 1,
                ..Default::default()
            };
            let view_info = vk::ImageViewCreateInfo::default()
                .image(image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(subresource);
            // Fault check before view creation (site: Post, stage: View)
            ctx.check_target_fault(TargetFaultSite::Post, TargetFaultStage::View)?;
            // SAFETY: push the view immediately after creation.
            let view = unsafe { ctx.create_target_image_view(&view_info, what) }?;
            views.push(view);
            Ok(())
        };
        let color_usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED;
        for _slot in 0..slots {
            // Color images: aspect is COLOR.
            create_image(
                HDR_FORMAT,
                scene_extent,
                color_usage,
                vk::ImageAspectFlags::COLOR,
                &mut self.hdr_images,
                &mut self.hdr_memories,
                &mut self.hdr_views,
                "post HDR image",
            )?;
            create_image(
                HDR_FORMAT,
                bloom_extent,
                color_usage,
                vk::ImageAspectFlags::COLOR,
                &mut self.bloom_a_images,
                &mut self.bloom_a_memories,
                &mut self.bloom_a_views,
                "post bloom_a image",
            )?;
            create_image(
                HDR_FORMAT,
                bloom_extent,
                color_usage,
                vk::ImageAspectFlags::COLOR,
                &mut self.bloom_b_images,
                &mut self.bloom_b_memories,
                &mut self.bloom_b_views,
                "post bloom_b image",
            )?;
        }
        // The depth attachments: the renderer's own depth format,
        // DEPTH_STENCIL_ATTACHMENT usage only (nothing reads it
        // after the pass). Use the negotiated depth format's aspect
        // flags (corrective finding 4: D32/D16 → DEPTH, D24_S8 →
        // DEPTH | STENCIL).
        //
        // THE B14/R5 DEPTH PAIR (the shared images): when the shared
        // bundle already matches this extent and generation (the
        // WET-FIRST order — the reflection state's build created the
        // images), this family creates only its OWN views over them
        // (the reuse arm; the framebuffers below bind those views);
        // otherwise (the POST-FIRST order, or the first build after
        // the coordinated stale release of a recreation) this build
        // creates the images + memories into its own partial — the
        // fault-injection registration — which the build's COMMIT
        // moves into the shared bundle. Either way this family's
        // `hdr_depth_views` are its own, released with its bundle.
        if let Some(shared) = shared_depth
            && shared.matches(scene_extent, swapchain_generation)
        {
            for &image in shared.images() {
                // SAFETY: the shared bundle outlives this bundle
                // (the release order); the view is registered to
                // this partial immediately.
                create_shared_depth_view(
                    ctx,
                    TargetFaultSite::Post,
                    image,
                    depth_format,
                    &mut self.hdr_depth_views,
                    "post HDR depth view (shared image)",
                )?;
            }
        } else {
            for _slot in 0..slots {
                create_image(
                    depth_format,
                    scene_extent,
                    vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
                    super::depth_aspect(depth_format),
                    &mut self.hdr_depth_images,
                    &mut self.hdr_depth_memories,
                    &mut self.hdr_depth_views,
                    "post HDR depth image",
                )?;
            }
        }
        // The HDR scene framebuffers: color + depth per slot.
        for slot in 0..slots {
            let attachments = [self.hdr_views[slot], self.hdr_depth_views[slot]];
            let info = vk::FramebufferCreateInfo::default()
                .render_pass(hdr_pass)
                .attachments(&attachments)
                .width(extent.width)
                .height(extent.height)
                .layers(1);
            // Fault check before framebuffer creation (site: Post, stage: Framebuffer)
            ctx.check_target_fault(TargetFaultSite::Post, TargetFaultStage::Framebuffer)?;
            let framebuffer =
                // SAFETY: fresh object; the partial state owns it.
                unsafe { ctx.create_target_framebuffer(&info, "post HDR framebuffer") }?;
            self.hdr_framebuffers.push(framebuffer);
        }
        // The bloom framebuffers: one per mip target per slot
        // (both mip targets share the bloom render pass —
        // identical attachment descriptions).
        let create_framebuffer = |pass: vk::RenderPass,
                                  view: vk::ImageView,
                                  fb_extent: (u32, u32),
                                  what: &str|
         -> Result<vk::Framebuffer, RendererError> {
            let attachments = [view];
            let info = vk::FramebufferCreateInfo::default()
                .render_pass(pass)
                .attachments(&attachments)
                .width(fb_extent.0)
                .height(fb_extent.1)
                .layers(1);
            // Fault check before framebuffer creation (site: Post, stage: Framebuffer)
            ctx.check_target_fault(TargetFaultSite::Post, TargetFaultStage::Framebuffer)?;
            // SAFETY: fresh object; the partial state owns it.
            unsafe { ctx.create_target_framebuffer(&info, what) }
        };
        for slot in 0..slots {
            let framebuffer = create_framebuffer(
                bloom_pass,
                self.bloom_a_views[slot],
                bloom_extent,
                "post bloom_a framebuffer",
            )?;
            self.bloom_a_framebuffers.push(framebuffer);
            let framebuffer = create_framebuffer(
                bloom_pass,
                self.bloom_b_views[slot],
                bloom_extent,
                "post bloom_b framebuffer",
            )?;
            self.bloom_b_framebuffers.push(framebuffer);
        }
        // The post framebuffers: one per swapchain image.
        for view in swapchain_views {
            let framebuffer =
                create_framebuffer(post_pass, *view, scene_extent, "post swapchain framebuffer")?;
            self.post_framebuffers.push(framebuffer);
        }

        // --- the per-slot descriptor sets: the bloom chain's
        // (bright reads the HDR view, blur_h reads bloom_a, blur_v
        // reads bloom_b) and the post pass's (the HDR view, the
        // final mip view, the sampler, the uniform).
        let sampled = vk::DescriptorType::SAMPLED_IMAGE;
        let bloom_sizes = [vk::DescriptorPoolSize {
            ty: sampled,
            descriptor_count: 6,
        }];
        // SAFETY: fresh pool; the sets reference this bundle's own
        // views and the caller's live layout.
        let (bloom_pool, bloom_sets) =
            create_pool_sets::<6>(ctx, bloom_layout, &bloom_sizes, slots as u32 * 3)?;
        self.bloom_pool = bloom_pool;
        for slot in 0..slots {
            let sources = [
                (bloom_sets[slot], self.hdr_views[slot]),
                (bloom_sets[slots + slot], self.bloom_a_views[slot]),
                (bloom_sets[2 * slots + slot], self.bloom_b_views[slot]),
            ];
            let images: Vec<_> = sources
                .iter()
                .map(|&(_, view)| {
                    vk::DescriptorImageInfo::default()
                        .image_view(view)
                        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                })
                .collect();
            let writes: Vec<_> = sources
                .iter()
                .zip(&images)
                .map(|(&(set, _), image)| {
                    vk::WriteDescriptorSet::default()
                        .dst_set(set)
                        .dst_binding(0)
                        .descriptor_type(sampled)
                        .image_info(std::slice::from_ref(image))
                })
                .collect();
            // SAFETY: fresh sets from a live pool; the views and
            // the pool share this bundle's lifetime.
            unsafe { ctx.device.update_descriptor_sets(&writes, &[]) };
            self.bright_sets[slot] = bloom_sets[slot];
            self.blur_h_sets[slot] = bloom_sets[slots + slot];
            self.blur_v_sets[slot] = bloom_sets[2 * slots + slot];
        }
        let post_sizes = [
            vk::DescriptorPoolSize {
                ty: sampled,
                descriptor_count: 4,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLER,
                descriptor_count: 2,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::UNIFORM_BUFFER,
                descriptor_count: 2,
            },
        ];
        // SAFETY: as above.
        let (post_pool, post_sets) =
            create_pool_sets::<2>(ctx, post_layout, &post_sizes, slots as u32)?;
        self.post_pool = post_pool;
        for (slot, &set) in post_sets.iter().enumerate() {
            let images = [
                vk::DescriptorImageInfo::default()
                    .image_view(self.hdr_views[slot])
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                vk::DescriptorImageInfo::default()
                    .image_view(self.bloom_a_views[slot])
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
                vk::DescriptorImageInfo::default().sampler(sampler),
            ];
            let buffer = [vk::DescriptorBufferInfo::default()
                .buffer(params_buffer)
                .range(size_of::<PostParams>() as u64)];
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(0)
                    .descriptor_type(sampled)
                    .image_info(std::slice::from_ref(&images[0])),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(4)
                    .descriptor_type(sampled)
                    .image_info(std::slice::from_ref(&images[1])),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(std::slice::from_ref(&images[2])),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&buffer),
            ];
            // SAFETY: fresh set from a live pool; every referenced
            // object shares or outlives this bundle's lifetime.
            unsafe { ctx.device.update_descriptor_sets(&writes, &[]) };
            self.post_sets[slot] = set;
        }
        Ok(())
    }

    /// Releases every handle exactly once (the bundle's own — the
    /// render passes, layouts, sampler, and uniform belong to the
    /// parent state).
    fn release(&mut self, ctx: &VulkanContext) {
        // SAFETY: owned by this bundle; destroyed only while the
        // device is idle (the rebuild proof — a swapchain
        // recreation preceded every release of a live bundle), and
        // the parent state's pipelines are destroyed after this.
        unsafe {
            // Framebuffers before the render passes they reference
            // (the passes themselves are the parent's).
            for framebuffer in self.post_framebuffers.drain(..) {
                ctx.destroy_target_framebuffer(framebuffer);
            }
            for framebuffer in self.bloom_b_framebuffers.drain(..) {
                ctx.destroy_target_framebuffer(framebuffer);
            }
            for framebuffer in self.bloom_a_framebuffers.drain(..) {
                ctx.destroy_target_framebuffer(framebuffer);
            }
            for framebuffer in self.hdr_framebuffers.drain(..) {
                ctx.destroy_target_framebuffer(framebuffer);
            }
            ctx.device.destroy_descriptor_pool(self.post_pool, None);
            ctx.device.destroy_descriptor_pool(self.bloom_pool, None);
            // The images and memories drain INDEPENDENTLY, not zipped:
            // a partial construction (the finding-8 fault points —
            // memory lookup, allocation, or bind failing after the
            // image was registered) leaves the vectors unbalanced, and
            // a zip would then destroy NEITHER side (the leak the
            // fault gate caught: VUID-vkDestroyDevice-device-05137).
            // For a fully-built bundle the vectors are balanced and
            // this destroys exactly what the zip did.
            for memory in self.bloom_b_memories.drain(..) {
                ctx.free_target_memory(memory);
            }
            for image in self.bloom_b_images.drain(..) {
                ctx.destroy_target_image(image);
            }
            for view in self.bloom_b_views.drain(..) {
                ctx.destroy_target_image_view(view);
            }
            for memory in self.bloom_a_memories.drain(..) {
                ctx.free_target_memory(memory);
            }
            for image in self.bloom_a_images.drain(..) {
                ctx.destroy_target_image(image);
            }
            for view in self.bloom_a_views.drain(..) {
                ctx.destroy_target_image_view(view);
            }
            for memory in self.hdr_depth_memories.drain(..) {
                ctx.free_target_memory(memory);
            }
            for image in self.hdr_depth_images.drain(..) {
                ctx.destroy_target_image(image);
            }
            for view in self.hdr_depth_views.drain(..) {
                ctx.destroy_target_image_view(view);
            }
            for memory in self.hdr_memories.drain(..) {
                ctx.free_target_memory(memory);
            }
            for image in self.hdr_images.drain(..) {
                ctx.destroy_target_image(image);
            }
            for view in self.hdr_views.drain(..) {
                ctx.destroy_target_image_view(view);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::FRAMES_IN_FLIGHT;

    /// THE B14/R5 ALIASING DECISION TABLE (device-free — the
    /// ownership rule the rig census verifies with live counters):
    /// the per-slot full-extent depth images are created exactly
    /// ONCE per extent generation, by whichever extent-bound family
    /// built first (the ensure ladder's order makes that the post
    /// chain on a frame that runs both); the second family creates
    /// only its own views. A family that runs ALONE therefore
    /// allocates exactly the target images it always did — the
    /// shared pair replaces its own one-for-one, holding every
    /// single-family allocation pin (render_post's (11,3,9,1,0),
    /// render_reflection's (7,2,8,2)) — and only the compositions
    /// running BOTH families drop the duplicate pair.
    #[test]
    fn the_depth_pair_allocation_table() {
        let slots = FRAMES_IN_FLIGHT;
        // Each family's OWN target-image count: the post chain's
        // six color/bloom images (HDR + bloom_a + bloom_b per slot)
        // plus the depth pair when it is the creator; the
        // reflection's color images plus the depth pair when it is.
        let post_images = |creates_depth: bool| 2 + 4 + u32::from(creates_depth) * slots;
        let wet_images = |creates_depth: bool| 2 + u32::from(creates_depth) * slots;
        // Post alone: the post build creates the shared pair (the
        // census +post row's 8 images, unchanged by the aliasing).
        assert_eq!(post_images(true), 8);
        // Wet alone (the post state exists for its HDR render pass,
        // but no post targets were built): the reflection build
        // creates the shared pair (the census +wet row's 4 images,
        // unchanged).
        assert_eq!(wet_images(true), 4);
        // Wet+post — the ensure ladder builds the post targets
        // first, so the post build creates the shared pair and the
        // reflection reuses: 10 images where the unaliased renderer
        // carried 12 (the census +wet+post row's after-shape).
        assert_eq!(post_images(true) + wet_images(false), 10);
        // The wet-first order composes to the same total (the
        // reflection creates, the post reuses) — the counts are
        // order-independent even though the creating family differs.
        assert_eq!(wet_images(true) + post_images(false), 10);
        // The saving is exactly ONE duplicate depth pair per
        // composition — never more: the pair is shared, not
        // per-family.
        assert_eq!(
            post_images(true) + wet_images(true) - (post_images(true) + wet_images(false)),
            slots,
            "one depth image per frame slot saved per both-family composition"
        );
    }

    /// THE MEASURED PRIZE (the census arithmetic this lane's
    /// decision rests on): the duplicate depth pair's bytes at the
    /// census extents — `FRAMES_IN_FLIGHT × extent-pixels × depth
    /// bytes` (the rig's negotiated D32_SFLOAT: 4 B/px). This is
    /// the absolute saving per composition that runs both families,
    /// linear in extent (the 4K cell is exactly 9× the 720p cell).
    #[test]
    fn the_depth_pair_savings_at_the_census_extents() {
        let cases: [((u32, u32), u64); 4] = [
            ((1280, 720), 7_372_800),
            ((1920, 1080), 16_588_800),
            ((2560, 1440), 29_491_200),
            ((3840, 2160), 66_355_200),
        ];
        for (extent, expected) in cases {
            let pixels = u64::from(extent.0) * u64::from(extent.1);
            assert_eq!(
                FRAMES_IN_FLIGHT as u64 * pixels * 4,
                expected,
                "the duplicate D32 depth pair at {extent:?}"
            );
        }
        let (base, uhd) = (cases[0].1, cases[3].1);
        assert_eq!(
            uhd,
            9 * base,
            "linear in extent — the §6.1 scaling property"
        );
    }

    /// The REJECTED color pair, for the record (the decision's other
    /// half): the bloom mips' whole residency is 1/8 of ONE
    /// reflection color image — the pair rides at the 1/4 extent —
    /// so aliasing reflection color ↔ bloom saves the bloom pair's
    /// bytes only (4 × quarter-extent pixels × 8 B), 3.7–4.0% of the
    /// maximal composition's target residency at every census
    /// extent: below the heuristic the owner demoted to a
    /// non-gate, and behind a mechanism the extent mismatch (full
    /// vs 1/4) forces into ALIAS_BIT + a cross-family shared
    /// allocation the lazy family order cannot size without either
    /// regressing the post-only composition 8× or growing at
    /// composition boundaries. NO-CHANGE, trigger recorded in
    /// E-17.
    #[test]
    fn the_rejected_color_pair_savings_at_the_census_extents() {
        let cases: [((u32, u32), u64); 4] = [
            ((1280, 720), 1_843_200),
            ((1920, 1080), 4_147_200),
            ((2560, 1440), 7_372_800),
            ((3840, 2160), 16_588_800),
        ];
        for (extent, expected) in cases {
            let quarter = (extent.0 / 4) as u64 * (extent.1 / 4) as u64;
            assert_eq!(
                2 * FRAMES_IN_FLIGHT as u64 * quarter * 8,
                expected,
                "both slots' bloom mip pairs at {extent:?}"
            );
        }
        // The depth pair's prize is 4× the color pair's at every
        // extent (the full-extent depth vs the quarter-extent color
        // mips, both 4 B/px vs 8 B/px) — the split decision's
        // arithmetic.
        assert_eq!(66_355_200 / 16_588_800, 4);
    }
}
