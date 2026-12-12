//! The directional-shadow GPU resources (Cycle 6-F — see
//! `docs/AUTONOMOUS-CYCLE-PROTOCOL.md` §2 item 2 — swept 2026-11-28,
//! recoverable at `ba46501`): the per-slot
//! shadow maps, the depth-only pass that fills them, the shadowed
//! lit pipeline that samples them, and the readback path the
//! known-answer gate captures through. ONE CASCADE, the corner
//! scene, no framework.
//!
//! ZERO-PER-FRAME-ALLOCATION DISCIPLINE: every object here is
//! created ONCE, lazily, at the first shadowed corner frame
//! ([`PipelineState::ensure_shadow_resources`] — the region-buffer
//! precedent: the unshadowed corner path pays nothing and its
//! existing allocation pins are untouched). The per-frame extended
//! FrameParams (view/light matrices + the shadow control) are
//! written into ONE persistently mapped uniform with a disjoint
//! region per frame slot, after the slot's fence wait — the
//! corner/region/overlay discipline.
//!
//! SYNCHRONIZATION: the shadow map is a per-frame-slot PING-PONG —
//! slot S's depth pass overwrites slot S's image only inside the
//! frame that first waited slot S's fence, so the previous frame's
//! in-flight fragment reads of that image are complete. Within a
//! frame, the depth pass's final subpass dependency
//! (`LATE_FRAGMENT_TESTS`/`DEPTH_STENCIL_ATTACHMENT_WRITE` →
//! `FRAGMENT_SHADER`/`SHADER_READ`) orders the map's writes before
//! the main pass's texel fetches, and the pass's final layout is
//! `SHADER_READ_ONLY_OPTIMAL` (the transition happens inside the
//! pass). The readback copy transitions `SHADER_READ` →
//! `TRANSFER_SRC` inside the same command buffer, after the main
//! pass, so the submission fence proves the copy complete before
//! `take` reads it (the color-capture lifecycle, applied to depth).
//! The transfer-to-host visibility is established via a buffer
//! memory barrier after the copy (the fence proves completion, the
//! barrier makes the write visible to the host reader).
//!
//! THE KNOWN-ANSWER PATH: the depth-only pass writes UNBIASED
//! light-space depths (the compare-time analytical bias lives in the
//! shadowed shader and the CPU oracle), so every texel is exactly
//! the CPU raycaster's `t / (far − near)` — the capture gate pins
//! the whole map against `shadows::texel_ray_origin` +
//! `shadow_ray_hit`.

use super::corner::CornerResources;
use super::ffi::types as ftypes;
use super::shader_layout_pins;
use super::{RendererError, VulkanContext, create_mapped_buffer, descriptors::create_sets};
use crate::config::{FRAMES_IN_FLIGHT, TargetFaultSite, TargetFaultStage};
use crate::shadows::SHADOW_MAP_EXTENT;
use ash::vk;
// The ash Handle trait — the HELD seam faces still read through it (the
// context's target-helper family's vk-typed info faces — the images/
// views/framebuffers/memory returns round-trip at their edges; the
// pipeline_cache interior seam's raw read; seam 9's error normalization
// — the value-identical classes; the L3a pattern).
use ash::vk::Handle;
use std::mem::offset_of;

// Sibling modules (same `vulkan` parent)
use super::proxy_draw;
use super::skinned_draw;

/// The pass families' material-count shape — the attach-time
/// contract's own constant (P4 S2: the lit/shadowed/skinned/
/// reflection descriptor sets are compiled for the corner-era
/// table; `SceneDescription::validate` refuses any other count at
/// attach, so this belt check compares the attached table against
/// the same single source). The shadowed sets' fixed count: one
/// set per material × frame slot.
const MATERIAL_COUNT: usize = crate::scene_description::PASS_FAMILY_MATERIAL_COUNT;

/// The shadow map's depth format: D32_SFLOAT — one f32 per texel,
/// exactly what the known-answer readback and `textureLoad`'s
/// `texture_depth_2d` consume (no UNORM quantization between the
/// rasterized depth and the compared value). Required, not
/// negotiated, for this package's one-cascade scope.
///
/// L3n: the module's currency is the ffi transcription's — the two
/// value-identical conversions at the context target-helper seams
/// below (`vk::Format::from_raw(SHADOW_FORMAT.as_raw())`) are the
/// held-face edges (the L3h-7 record's class); they die with the seam.
const SHADOW_FORMAT: ftypes::Format = ftypes::Format::D32_SFLOAT;

/// The extended FrameParams block the shadowed lit shader reads (the
/// unshadowed shader reads only the 112-byte prefix; the light
/// matrix repeats at the region's aligned tail for the depth pass's
/// own set — see `light_offset`).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct ShadowFrameParams {
    pub view_proj: [[f32; 4]; 4],
    pub light_dir: [f32; 4],
    pub light_color: [f32; 4],
    pub ambient: [f32; 4],
    pub light_view_proj: [[f32; 4]; 4],
    /// x = map extent (texels), y = bias constant, z = bias slope
    /// scale, w = 0.
    pub shadow_control: [f32; 4],
}

// The P4 S5 layout pins (design §6.4): this Rust mirror is checked
// against the WGSL-derived layout constants the build emits from the
// COMPOSED shadowed variants (see `vulkan::shader_layout_pins`) — a
// drift on either side fails the build. The base members assert
// against the PLAIN block's pins because the shadowed block's base
// is build-checked to pin-identically to it (the unshadowed shader
// reads the same 112-byte prefix — the prefix invariant). The
// hand-written 192-byte size pin this replaces dated from 6-F; the
// values are the same, now single-sourced from the shader side.
const _: () =
    assert!(size_of::<ShadowFrameParams>() == shader_layout_pins::SHADOW_FRAME_PARAMS_SIZE);
const _: () = assert!(
    offset_of!(ShadowFrameParams, view_proj) == shader_layout_pins::FRAME_PARAMS_VIEW_PROJ_OFFSET
);
const _: () = assert!(
    offset_of!(ShadowFrameParams, light_dir) == shader_layout_pins::FRAME_PARAMS_LIGHT_DIR_OFFSET
);
const _: () = assert!(
    offset_of!(ShadowFrameParams, light_color)
        == shader_layout_pins::FRAME_PARAMS_LIGHT_COLOR_OFFSET
);
const _: () = assert!(
    offset_of!(ShadowFrameParams, ambient) == shader_layout_pins::FRAME_PARAMS_AMBIENT_OFFSET
);
const _: () = assert!(
    offset_of!(ShadowFrameParams, light_view_proj)
        == shader_layout_pins::SHADOW_FRAME_PARAMS_LIGHT_VIEW_PROJ_OFFSET
);
const _: () = assert!(
    offset_of!(ShadowFrameParams, shadow_control)
        == shader_layout_pins::SHADOW_FRAME_PARAMS_SHADOW_CONTROL_OFFSET
);
// The depth-only pass's LightMatrix host form: the light matrix this
// module re-writes at `light_offset` for the depth set's binding 0 —
// pinned to the WGSL LightMatrix block the depth variants declare
// (the block's only member must sit at offset 0 for the matrix write
// to land on it).
const _: () = assert!(size_of::<[[f32; 4]; 4]>() == shader_layout_pins::LIGHT_MATRIX_SIZE);
const _: () = assert!(shader_layout_pins::LIGHT_MATRIX_LIGHT_VIEW_PROJ_OFFSET == 0);

/// The extended FrameParams block's byte size (the shadowed proxy
/// sets' binding-2 range — pub for the sibling state's set writes;
/// skinned_draw's two range reads consume it).
pub(super) const SHADOW_FRAME_PARAMS_SIZE: u64 = size_of::<ShadowFrameParams>() as u64;

impl ShadowFrameParams {
    /// The clear color (the ambient sky tone, the corner's own
    /// convention — the shadowed frame clears identically).
    pub(crate) fn clear_color(&self) -> [f32; 4] {
        let [r, g, b, _] = self.ambient;
        [r, g, b, 1.]
    }
}

/// The lazily-created shadow state, owned by [`super::PipelineState`]
/// (dies with the pipelines that read it; a replacement re-ensures an
/// identical set before installation — finding A).
pub(crate) struct ShadowResources {
    extent: u32,
    /// Per-slot shadow maps + their depth-pass framebuffers.
    images: Vec<ftypes::Image>,
    memories: Vec<ftypes::DeviceMemory>,
    views: Vec<ftypes::ImageView>,
    framebuffers: Vec<ftypes::Framebuffer>,
    /// The depth-only pass and pipeline (draws the corner mesh with
    /// the light matrix; no color attachments).
    depth_pass: ftypes::RenderPass,
    depth_pipeline: ftypes::Pipeline,
    depth_layout: ftypes::PipelineLayout,
    depth_pool: ftypes::DescriptorPool,
    depth_set_layout: ftypes::DescriptorSetLayout,
    depth_set: ftypes::DescriptorSet,
    /// The shadowed lit pipeline (runs in the MAIN render pass).
    shadowed_pipeline: ftypes::Pipeline,
    shadowed_layout: ftypes::PipelineLayout,
    shadowed_pool: ftypes::DescriptorPool,
    shadowed_set_layout: ftypes::DescriptorSetLayout,
    /// Per material × slot (binding 4 — the map view — differs per
    /// slot; the FrameParams dynamic offset selects the region).
    shadowed_sets: [ftypes::DescriptorSet; MATERIAL_COUNT * 2],
    /// The mapped extended-FrameParams uniform: per-slot regions
    /// (each holding the block plus the light matrix at the aligned
    /// `light_offset`) and the immutable material tail.
    frame_buffer: ftypes::Buffer,
    frame_memory: ftypes::DeviceMemory,
    frame_mapped: *mut core::ffi::c_void,
    frame_stride: u32,
    light_offset: u32,
    /// The known-answer readback: one tightly packed f32 per texel,
    /// copied inside the recording frame's command buffer. The
    /// request/ready handshake lives in `FrameState` (it must
    /// survive pipeline replacements, like the color capture's);
    /// this buffer is the shadow state's own.
    readback: ftypes::Buffer,
    readback_memory: ftypes::DeviceMemory,
    readback_mapped: *mut core::ffi::c_void,
}

impl ShadowResources {
    /// Builds the whole shadow state against the MAIN render pass
    /// (the shadowed lit pipeline renders inside it) and the corner's
    /// textures/sampler/mesh. Partial-construction safe: `release`
    /// frees exactly what exists.
    ///
    /// L3n: the caller's face is the ffi transcription's currency now
    /// (the construction face flipped with the module — pipelines.rs's
    /// ensure carries the same-typed handoff; the era's same-bits
    /// conversion DELETED, the L3b truth-up law).
    pub(super) fn new(
        ctx: &VulkanContext,
        main_render_pass: ftypes::RenderPass,
        corner: &CornerResources,
    ) -> Result<Self, RendererError> {
        let mut partial = ShadowResources {
            extent: SHADOW_MAP_EXTENT,
            images: Vec::new(),
            memories: Vec::new(),
            views: Vec::new(),
            framebuffers: Vec::new(),
            depth_pass: ftypes::RenderPass::null(),
            depth_pipeline: ftypes::Pipeline::null(),
            depth_layout: ftypes::PipelineLayout::null(),
            depth_pool: ftypes::DescriptorPool::null(),
            depth_set_layout: ftypes::DescriptorSetLayout::null(),
            depth_set: ftypes::DescriptorSet::null(),
            shadowed_pipeline: ftypes::Pipeline::null(),
            shadowed_layout: ftypes::PipelineLayout::null(),
            shadowed_pool: ftypes::DescriptorPool::null(),
            shadowed_set_layout: ftypes::DescriptorSetLayout::null(),
            shadowed_sets: [ftypes::DescriptorSet::null(); MATERIAL_COUNT * 2],
            frame_buffer: ftypes::Buffer::null(),
            frame_memory: ftypes::DeviceMemory::null(),
            frame_mapped: core::ptr::null_mut(),
            frame_stride: 0,
            light_offset: 0,
            readback: ftypes::Buffer::null(),
            readback_memory: ftypes::DeviceMemory::null(),
            readback_mapped: core::ptr::null_mut(),
        };
        if let Err(error) = partial.build(ctx, main_render_pass, corner) {
            partial.release(ctx);
            return Err(error);
        }
        Ok(partial)
    }

    fn build(
        &mut self,
        ctx: &VulkanContext,
        main_render_pass: ftypes::RenderPass,
        corner: &CornerResources,
    ) -> Result<(), RendererError> {
        let slots = FRAMES_IN_FLIGHT as usize;
        // The attached scene's material table (P4 S2: the S1-era read
        // of `lit_scene::materials()` — the description's own values,
        // pinned equal to the reference table by the shim-equality
        // gate while both exist).
        let material_count = corner.materials().len();
        if material_count != MATERIAL_COUNT {
            return Err(RendererError::Vulkan(format!(
                "the scene material table changed ({material_count} entries, \
                 the shadowed sets are built for {MATERIAL_COUNT})"
            )));
        }

        // --- the per-slot shadow maps (image + memory + view) and
        // the depth-only render pass + framebuffers.
        // The create-infos are MANUAL (the L2b standing law — each
        // count the same slice's len() its pointer rides; the era's
        // builder-derived counts are stated instead of implied).
        let depth_attachment = ftypes::AttachmentDescription {
            format: SHADOW_FORMAT,
            samples: ftypes::SampleCountFlags::TYPE_1,
            load_op: ftypes::AttachmentLoadOp::CLEAR,
            store_op: ftypes::AttachmentStoreOp::STORE,
            stencil_load_op: ftypes::AttachmentLoadOp::DONT_CARE,
            stencil_store_op: ftypes::AttachmentStoreOp::DONT_CARE,
            initial_layout: ftypes::ImageLayout::UNDEFINED,
            final_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            ..Default::default()
        };
        let depth_reference = ftypes::AttachmentReference {
            attachment: 0,
            layout: ftypes::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let subpass = ftypes::SubpassDescription {
            pipeline_bind_point: ftypes::PipelineBindPoint::GRAPHICS,
            // The single-pointer form — the registry's own parameter
            // list (no count for the depth attachment).
            p_depth_stencil_attachment: &depth_reference,
            ..Default::default()
        };
        // The ordering the whole package rests on: the map's depth
        // writes (the pass's LATE_FRAGMENT_TESTS, including its
        // final-layout transition) happen-before the main pass's
        // fragment-shader texel fetches.
        let dependency = ftypes::SubpassDependency {
            src_subpass: 0,
            dst_subpass: ftypes::SUBPASS_EXTERNAL,
            src_stage_mask: ftypes::PipelineStageFlags::LATE_FRAGMENT_TESTS,
            src_access_mask: ftypes::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            dst_stage_mask: ftypes::PipelineStageFlags::FRAGMENT_SHADER,
            dst_access_mask: ftypes::AccessFlags::SHADER_READ,
            ..Default::default()
        };
        let dependencies = [dependency];
        let attachments = [depth_attachment];
        let subpasses = [subpass];
        // The count/pointer-pair law at all THREE arrays (each count
        // the same slice's len() its pointer rides).
        let render_pass_info = ftypes::RenderPassCreateInfo {
            attachment_count: attachments.len() as u32,
            p_attachments: attachments.as_ptr(),
            subpass_count: subpasses.len() as u32,
            p_subpasses: subpasses.as_ptr(),
            dependency_count: dependencies.len() as u32,
            p_dependencies: dependencies.as_ptr(),
            ..Default::default()
        };
        // The creation rides our chain (the wrapper carries the unsafe
        // inside — the device is this context's own live device; the
        // create-info's slices live through the call; the single
        // created pass is `self`'s own from the assignment below —
        // `release` frees exactly what exists). Seam 9's shape: the
        // wrapper's ffi Result normalizes through the vk choke (the
        // registry's own i32 codes — value-identical).
        self.depth_pass = ctx
            .ffi_device()
            .create_render_pass(&render_pass_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "shadow render pass")
            })?;

        // Interior seam (design §9 — the L3h-7 held record): the
        // extent rides the seam's vk info face (the construction below
        // keeps the era's form; the value-identical twin of the
        // module's ffi currency).
        let extent = vk::Extent3D {
            width: self.extent,
            height: self.extent,
            depth: 1,
        };
        for _slot in 0..slots {
            // Interior seam (design §9 — the L3h-7 held record): the
            // context's `create_target_image` keeps its vk-typed info
            // face (the counter-carrying target-helper family — pinned
            // by the remaining pass families' construction currency;
            // the rig's target-counter rows ride the same calls). The
            // construction stays the era's form byte-for-byte; the
            // returned handle converts to this module's ffi currency
            // at the registration edge below (value-identical raw
            // seam). The face dies with the seam's own migration.
            let image_info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(vk::Format::from_raw(SHADOW_FORMAT.as_raw()))
                .extent(extent)
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                // The depth pass writes it; the main pass samples it;
                // the known-answer readback copies it out.
                .usage(
                    vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT
                        | vk::ImageUsageFlags::SAMPLED
                        | vk::ImageUsageFlags::TRANSFER_SRC,
                )
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            // Fault check before image creation (site: Shadow, stage: Image)
            ctx.check_target_fault(TargetFaultSite::Shadow, TargetFaultStage::Image)?;
            // SAFETY: ash FFI — a fresh device object; the
            // immediate-registration discipline below pushes it to
            // this state's vectors so any later failure unwinds
            // through `release` (finding 8's shape).
            let image = unsafe { ctx.create_target_image(&image_info, "shadow image") }?;
            // Immediate registration (corrective finding 8): the
            // handle is owned from creation, so any later failure in
            // this slot's construction unwinds through `release` —
            // the post/reflection target builders' pattern. The
            // registration edge converts the helper's vk handle to
            // this module's ffi currency (named; value-identical —
            // the L3h-5 edge class).
            let image = ftypes::Image::from_raw(image.as_raw());
            self.images.push(image);
            // The requirements query rides our chain now (the wrapper
            // carries the unsafe inside — a plain copy).
            let requirements = ctx.ffi_device().get_image_memory_requirements(image);
            // Fault check before memory type lookup (site: Shadow, stage: MemoryLookup)
            ctx.check_target_fault(TargetFaultSite::Shadow, TargetFaultStage::MemoryLookup)?;
            // Interior seam: COLLAPSED at L3n — resources.rs's
            // `find_memory_type` is migrated; the DEVICE_LOCAL request
            // is a same-typed named constant (the era's vk round-trip
            // DELETED, not accumulated — the L3b truth-up law).
            let memory_index = super::find_memory_type(
                ctx,
                requirements.memory_type_bits,
                ftypes::MemoryPropertyFlags::DEVICE_LOCAL,
            )
            .ok_or_else(|| RendererError::NoDevice("no DEVICE_LOCAL memory".into()))?;
            // Interior seam (design §9 — the L3g-6/L3h-7 bastion
            // records stand): `allocate_target_memory` keeps its
            // vk-typed info face (the un-migrated callers constrain
            // the signature; the DeviceTable.allocate_memory field
            // stays masked with it) — the construction stays the
            // era's form; the returned handle converts at the
            // registration edge below (value-identical).
            let memory_info = vk::MemoryAllocateInfo::default()
                .allocation_size(requirements.size)
                .memory_type_index(memory_index);
            // Fault check before memory allocation (site: Shadow, stage: Memory)
            ctx.check_target_fault(TargetFaultSite::Shadow, TargetFaultStage::Memory)?;
            let memory =
                // SAFETY: the unsafe fn's documented contract — the
                // info is valid for this device (the type index from
                // the requirements above) and this state owns the
                // returned memory from the push below.
                unsafe { ctx.allocate_target_memory(&memory_info, "shadow image memory") }?;
            let memory = ftypes::DeviceMemory::from_raw(memory.as_raw());
            self.memories.push(memory);
            // Fault check before memory binding (site: Shadow, stage: Bind)
            ctx.check_target_fault(TargetFaultSite::Shadow, TargetFaultStage::Bind)?;
            // The image and memory are this state's own fresh pushed
            // pair, each never bound before (Vulkan allows exactly one
            // binding), sized by the requirements the same pair
            // produced. The bind rides our chain (the wrapper carries
            // the unsafe inside); seam 9's shape at the choke.
            ctx.ffi_device()
                .bind_image_memory(image, memory, 0)
                .map_err(|error| {
                    RendererError::vk(vk::Result::from_raw(error.as_raw()), "bind shadow image")
                })?;
            // Interior seam (design §9 — the L3h-7 held record): as
            // the image arm above — `create_target_image_view` keeps
            // its vk-typed info face; the era's construction is
            // byte-unchanged (the subresource range rides the seam's
            // ash face); the returned handle converts at the
            // registration edge.
            let subresource = vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::DEPTH,
                level_count: 1,
                layer_count: 1,
                ..Default::default()
            };
            let view_info = vk::ImageViewCreateInfo::default()
                .image(vk::Image::from_raw(image.as_raw()))
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(vk::Format::from_raw(SHADOW_FORMAT.as_raw()))
                .subresource_range(subresource);
            // Fault check before view creation (site: Shadow, stage: View)
            ctx.check_target_fault(TargetFaultSite::Shadow, TargetFaultStage::View)?;
            // SAFETY: ash FFI — the image is this state's own
            // pushed handle; the view is likewise this state's own
            // from the push below (the immediate-registration
            // discipline).
            let view = unsafe { ctx.create_target_image_view(&view_info, "shadow image view") }?;
            let view = ftypes::ImageView::from_raw(view.as_raw());
            self.views.push(view);
            // The attachment rides the seam's ash face (the view's
            // value-identical twin — as the image/format edges above).
            let framebuffer_attachments = [vk::ImageView::from_raw(view.as_raw())];
            // Interior seam (design §9 — the L3h-7 held record): as the
            // arms above — `create_target_framebuffer` keeps its
            // vk-typed info face (the render pass converts into the
            // seam at the named edge — value-identical); the returned
            // handle converts at the registration edge.
            let framebuffer_info = vk::FramebufferCreateInfo::default()
                .render_pass(vk::RenderPass::from_raw(self.depth_pass.as_raw()))
                .attachments(&framebuffer_attachments)
                .width(self.extent)
                .height(self.extent)
                .layers(1);
            // Fault check before framebuffer creation (site: Shadow, stage: Framebuffer)
            ctx.check_target_fault(TargetFaultSite::Shadow, TargetFaultStage::Framebuffer)?;
            let framebuffer =
                // SAFETY: ash FFI — the attachment is this state's
                // own live view (pushed above), and the render pass
                // is the shadow family's own depth pass the state
                // was built against; the framebuffer is this
                // state's own from the push below.
                unsafe { ctx.create_target_framebuffer(&framebuffer_info, "shadow framebuffer") }?;
            let framebuffer = ftypes::Framebuffer::from_raw(framebuffer.as_raw());
            self.framebuffers.push(framebuffer);
        }

        // --- the mapped extended-FrameParams uniform: per-slot
        // regions (block + the light matrix at the aligned tail
        // offset) + the immutable material tail.
        // L3h-4's form: the query rides our instance chain (the
        // wrapper carries the unsafe inside — the manifest's Lifetime
        // invariant: the context's own live handles); the context
        // field's ash handle converts at the call edge (value-
        // identical raw seam; the field's currency belongs to the
        // context's own residue owners).
        let limits = ctx
            .ffi_instance()
            .get_physical_device_properties(ftypes::PhysicalDevice::from_raw(
                ctx.physical_device.as_raw(),
            ))
            .limits;
        let align = limits.min_uniform_buffer_offset_alignment.max(1);
        let light_offset = (size_of::<ShadowFrameParams>() as u64).next_multiple_of(align) as u32;
        let frame_stride = ((light_offset as u64) + 64).next_multiple_of(align) as u32;
        let tail_stride = (size_of::<[f32; 4]>() as u64).max(align);
        let total =
            u64::from(frame_stride) * slots as u64 + tail_stride * corner.materials().len() as u64;
        // Interior seam: COLLAPSED at L3n — resources.rs's
        // `create_mapped_buffer` is migrated; the handles are
        // same-typed handoffs now (the L3g-era round-trips DELETED,
        // not accumulated — the L3b truth-up law).
        let (frame_buffer, frame_memory, frame_mapped) =
            create_mapped_buffer(ctx, ftypes::BufferUsageFlags::UNIFORM_BUFFER, total)?;
        self.frame_buffer = frame_buffer;
        self.frame_memory = frame_memory;
        self.frame_mapped = frame_mapped;
        self.frame_stride = frame_stride;
        self.light_offset = light_offset;
        // The immutable material tail, written once (the attached
        // scene's own values — the description's table, the same
        // values the corner's own uniform tail carries).
        // SAFETY: disjoint aligned tail in coherent memory, written
        // once before any submission.
        unsafe {
            for (index, mat) in corner.materials().iter().enumerate() {
                let offset =
                    (slots as u64 * frame_stride as u64 + index as u64 * tail_stride) as usize;
                let params = [
                    mat.specular[0],
                    mat.specular[1],
                    mat.specular[2],
                    mat.shininess as f32,
                ];
                self.frame_mapped
                    .byte_add(offset)
                    .cast::<[f32; 4]>()
                    .write(params);
            }
        }

        // --- the shadowed lit pipeline's descriptor sets: per
        // material × slot (binding 4 differs per slot).
        let frag = ftypes::ShaderStageFlags::FRAGMENT;
        let both = frag | ftypes::ShaderStageFlags::VERTEX;
        // L3c-5's designated collapse — corner.rs is migrated and so
        // is this module now: the sampler is a same-typed handoff
        // (the era's raw round-trip DELETED, not accumulated — the
        // L3b truth-up law).
        let samplers = [corner.repeat_sampler()];
        let combined = ftypes::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let dynamic = ftypes::DescriptorType::UNIFORM_BUFFER_DYNAMIC;
        let uniform = ftypes::DescriptorType::UNIFORM_BUFFER;
        let sampled = ftypes::DescriptorType::SAMPLED_IMAGE;
        // The L3j file-private `ffi_binding`/`ffi_pool_size` pair
        // COLLAPSED here (design §9 — the landing that made a seam
        // stale owns its truth-up): the construction is the ftypes
        // face directly (the §4b law at the immutable-sampler
        // binding — `descriptor_count` STATED from the samplers' own
        // len(); the era's chain both stated 1 explicitly and derived
        // the same 1 through `immutable_samplers` — the same bytes).
        let shadowed_bindings = [
            ftypes::DescriptorSetLayoutBinding {
                binding: 0,
                descriptor_type: combined,
                descriptor_count: samplers.len() as u32,
                stage_flags: frag,
                p_immutable_samplers: samplers.as_ptr(),
            },
            ftypes::DescriptorSetLayoutBinding {
                binding: 2,
                descriptor_type: dynamic,
                descriptor_count: 1,
                stage_flags: both,
                ..Default::default()
            },
            ftypes::DescriptorSetLayoutBinding {
                binding: 3,
                descriptor_type: uniform,
                descriptor_count: 1,
                stage_flags: frag,
                ..Default::default()
            },
            ftypes::DescriptorSetLayoutBinding {
                binding: 4,
                descriptor_type: sampled,
                descriptor_count: 1,
                stage_flags: frag,
                ..Default::default()
            },
        ];
        let material_count = MATERIAL_COUNT as u32;
        let set_count = material_count * slots as u32;
        let shadowed_sizes =
            [combined, dynamic, uniform, sampled].map(|ty| ftypes::DescriptorPoolSize {
                ty,
                descriptor_count: set_count,
            });
        // Interior seam: COLLAPSED at L3n — descriptors.rs's
        // `create_sets` is migrated; the bindings/sizes are this
        // module's currency and the returns are same-typed handoffs
        // (the L3j-era conversions DELETED, not accumulated).
        let (shadowed_pool, shadowed_set_layout, shadowed_sets) =
            create_sets::<{ MATERIAL_COUNT * 2 }>(
                ctx,
                &shadowed_bindings,
                &shadowed_sizes,
                set_count,
            )?;
        self.shadowed_pool = shadowed_pool;
        self.shadowed_set_layout = shadowed_set_layout;
        for material in 0..material_count as usize {
            // L3c-5's designated collapse — the albedo view is the
            // same-typed handoff now (the era's round-trip DELETED).
            let view = corner
                .albedo_view(material as u32)
                .ok_or_else(|| RendererError::Vulkan("corner material out of table".into()))?;
            let tail_offset =
                slots as u64 * u64::from(frame_stride) + material as u64 * tail_stride;
            for slot in 0..slots {
                let set = shadowed_sets[material * slots + slot];
                let image = [ftypes::DescriptorImageInfo {
                    image_view: view,
                    image_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    ..Default::default()
                }];
                let frame = [ftypes::DescriptorBufferInfo {
                    buffer: frame_buffer,
                    range: size_of::<ShadowFrameParams>() as u64,
                    ..Default::default()
                }];
                let material_params = [ftypes::DescriptorBufferInfo {
                    buffer: frame_buffer,
                    offset: tail_offset,
                    range: 16,
                }];
                let map = [ftypes::DescriptorImageInfo {
                    image_view: self.views[slot],
                    image_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    ..Default::default()
                }];
                // The count/pointer-pair law at every write: each
                // descriptor_count IS the same slice's len() its
                // pointer rides (the era's builders derived them).
                let writes = [
                    ftypes::WriteDescriptorSet {
                        dst_set: set,
                        dst_binding: 0,
                        descriptor_type: combined,
                        descriptor_count: image.len() as u32,
                        p_image_info: image.as_ptr(),
                        ..Default::default()
                    },
                    ftypes::WriteDescriptorSet {
                        dst_set: set,
                        dst_binding: 2,
                        descriptor_type: dynamic,
                        descriptor_count: frame.len() as u32,
                        p_buffer_info: frame.as_ptr(),
                        ..Default::default()
                    },
                    ftypes::WriteDescriptorSet {
                        dst_set: set,
                        dst_binding: 3,
                        descriptor_type: uniform,
                        descriptor_count: material_params.len() as u32,
                        p_buffer_info: material_params.as_ptr(),
                        ..Default::default()
                    },
                    ftypes::WriteDescriptorSet {
                        dst_set: set,
                        dst_binding: 4,
                        descriptor_type: sampled,
                        descriptor_count: map.len() as u32,
                        p_image_info: map.as_ptr(),
                        ..Default::default()
                    },
                ];
                // Fresh sets from a live pool; every referenced
                // object (views, buffer, sampler) outlives the pool.
                // The update rides our chain (the wrapper carries
                // the unsafe inside — the Vulkan contract is the
                // caller's, the same the ash-era block ran).
                ctx.ffi_device().update_descriptor_sets(&writes, &[]);
            }
        }
        self.shadowed_sets = shadowed_sets;
        // --- the depth pass's light-matrix set (binding 0: the
        // light matrix at `light_offset`, selected per slot by the
        // dynamic offset).
        let depth_bindings = [ftypes::DescriptorSetLayoutBinding {
            binding: 0,
            descriptor_type: dynamic,
            descriptor_count: 1,
            stage_flags: ftypes::ShaderStageFlags::VERTEX,
            ..Default::default()
        }];
        let depth_sizes = [ftypes::DescriptorPoolSize {
            ty: dynamic,
            descriptor_count: 1,
        }];
        // Interior seam: COLLAPSED at L3n — as the shadowed family
        // above (same-typed bindings + same-typed returns).
        let (depth_pool, depth_set_layout, [depth_set]) =
            create_sets(ctx, &depth_bindings, &depth_sizes, 1)?;
        self.depth_pool = depth_pool;
        self.depth_set_layout = depth_set_layout;
        self.depth_set = depth_set;
        let light = [ftypes::DescriptorBufferInfo {
            buffer: frame_buffer,
            offset: u64::from(light_offset),
            range: 64,
        }];
        // The count/pointer-pair law: descriptor_count IS the same
        // slice's len() its pointer rides.
        let light_write = [ftypes::WriteDescriptorSet {
            dst_set: depth_set,
            dst_binding: 0,
            descriptor_type: dynamic,
            descriptor_count: light.len() as u32,
            p_buffer_info: light.as_ptr(),
            ..Default::default()
        }];
        // Fresh set; the buffer outlives the pool. The update rides
        // our chain (the wrapper carries the unsafe inside — the
        // Vulkan contract is the caller's, the same the ash-era
        // block ran).
        ctx.ffi_device().update_descriptor_sets(&light_write, &[]);

        // --- the depth-only pipeline (the corner mesh's vertex
        // format, no color attachments, depth write on).
        // Interior seam: COLLAPSED at L3n — resources.rs's
        // `create_shader_module` is migrated; the module is this
        // module's currency now (the stage builder + the exactly-once
        // drain ride the same value; the L3g-era round-trip DELETED).
        let module = super::create_shader_module(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/shadow_depth.spv")),
        )?;
        let depth_result: Result<ftypes::Pipeline, RendererError> = (|| {
            let stages = [ftypes::PipelineShaderStageCreateInfo {
                stage: ftypes::ShaderStageFlags::VERTEX,
                module,
                p_name: c"vs_main".as_ptr(),
                ..Default::default()
            }];
            let bindings = [ftypes::VertexInputBindingDescription {
                binding: 0,
                stride: size_of::<crate::lit_mesh::LitVertex>() as u32,
                input_rate: ftypes::VertexInputRate::VERTEX,
            }];
            let attributes = [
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
                ftypes::VertexInputAttributeDescription {
                    binding: 0,
                    location: 2,
                    format: ftypes::Format::R32G32_SFLOAT,
                    offset: 24,
                },
            ];
            // The count/pointer-pair law: each count IS the same
            // slice's len() its pointer rides (the era's builders
            // derived them).
            let inputs = ftypes::PipelineVertexInputStateCreateInfo {
                vertex_binding_description_count: bindings.len() as u32,
                p_vertex_binding_descriptions: bindings.as_ptr(),
                vertex_attribute_description_count: attributes.len() as u32,
                p_vertex_attribute_descriptions: attributes.as_ptr(),
                ..Default::default()
            };
            let assembly = ftypes::PipelineInputAssemblyStateCreateInfo {
                topology: ftypes::PrimitiveTopology::TRIANGLE_LIST,
                ..Default::default()
            };
            // The era's COUNT-ONLY setters left the pointers null —
            // the scalar form reproduces the setter bytes exactly
            // (the sky-era precedent's own wording).
            let viewport_state = ftypes::PipelineViewportStateCreateInfo {
                viewport_count: 1,
                scissor_count: 1,
                ..Default::default()
            };
            // The corner mesh winds CCW about its outward normals;
            // from the light's viewpoint those are the lit faces.
            let rasterizer = ftypes::PipelineRasterizationStateCreateInfo {
                polygon_mode: ftypes::PolygonMode::FILL,
                cull_mode: ftypes::CullModeFlags::BACK,
                front_face: ftypes::FrontFace::COUNTER_CLOCKWISE,
                line_width: 1.0,
                ..Default::default()
            };
            let multisampling = ftypes::PipelineMultisampleStateCreateInfo {
                rasterization_samples: ftypes::SampleCountFlags::TYPE_1,
                ..Default::default()
            };
            let depth = ftypes::PipelineDepthStencilStateCreateInfo {
                depth_test_enable: ftypes::TRUE,
                depth_write_enable: ftypes::TRUE,
                depth_compare_op: ftypes::CompareOp::LESS,
                ..Default::default()
            };
            let dynamic_states = [
                ftypes::DynamicState::VIEWPORT,
                ftypes::DynamicState::SCISSOR,
            ];
            let dynamic_state = ftypes::PipelineDynamicStateCreateInfo {
                dynamic_state_count: dynamic_states.len() as u32,
                p_dynamic_states: dynamic_states.as_ptr(),
                ..Default::default()
            };
            let layouts = [depth_set_layout];
            // The set layout is owned above; the partial state owns
            // the pipeline layout immediately. The creation rides
            // our chain (the wrapper carries the unsafe inside; the
            // info's slice lives through the call; seam 9's shape at
            // the choke).
            let layout = ctx
                .ffi_device()
                .create_pipeline_layout(&ftypes::PipelineLayoutCreateInfo {
                    set_layout_count: layouts.len() as u32,
                    p_set_layouts: layouts.as_ptr(),
                    ..Default::default()
                })
                .map_err(|e| {
                    RendererError::vk(vk::Result::from_raw(e.as_raw()), "shadow depth layout")
                })?;
            self.depth_layout = layout;
            // The graphics-pipeline create-info is MANUAL (the L2b
            // standing law — the era's builder-derived counts are
            // stated instead of implied); the state pointers ride
            // the stack locals above, alive for the call; the tail
            // Default reproduces the era's zero-fill (the
            // base_pipeline_handle/index included — the bytes are the
            // ash-era's exactly).
            let info = ftypes::GraphicsPipelineCreateInfo {
                stage_count: stages.len() as u32,
                p_stages: stages.as_ptr(),
                p_vertex_input_state: &inputs,
                p_input_assembly_state: &assembly,
                p_viewport_state: &viewport_state,
                p_rasterization_state: &rasterizer,
                p_multisample_state: &multisampling,
                p_depth_stencil_state: &depth,
                p_dynamic_state: &dynamic_state,
                layout,
                render_pass: self.depth_pass,
                subpass: 0,
                ..Default::default()
            };
            // Interior seam (design §9): the context's
            // pipeline_cache field is ash-typed — the raw round-trip
            // collapses at the context-residue landing that owns the
            // field type (the named edge the L3b sky-era precedent
            // carries). The creation rides our chain (the wrapper
            // carries the unsafe inside; the depth pass above owns
            // the compatibility; the single requested creation
            // produces no valid handle on failure, so nothing leaks;
            // the created pipeline is `self`'s own — finding G);
            // seam 9's shape at the choke.
            let cache = ftypes::PipelineCache::from_raw(ctx.pipeline_cache.as_raw());
            ctx.ffi_device()
                .create_graphics_pipelines(cache, &info)
                .map_err(|error| {
                    RendererError::vk(
                        vk::Result::from_raw(error.as_raw()),
                        "shadow depth pipeline",
                    )
                })
        })();
        // Consumed by the pipelines above (or failed with none
        // alive); destroyed exactly once (the wrapper carries the
        // unsafe inside).
        ctx.ffi_device().destroy_shader_module(module);
        self.depth_pipeline = depth_result?;

        // --- the shadowed lit pipeline (lit_scene's vertex input,
        // rasterizer, depth, and blend; the shadowed shader's
        // bindings).
        // Interior seam: COLLAPSED at L3n — as the shadow_depth arm
        // above (the module is this module's currency now).
        let module = super::create_shader_module(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/lit_scene_shadowed.spv")),
        )?;
        let shadowed_result: Result<ftypes::Pipeline, RendererError> = (|| {
            let stages = [
                ftypes::PipelineShaderStageCreateInfo {
                    stage: ftypes::ShaderStageFlags::VERTEX,
                    module,
                    p_name: c"vs_main".as_ptr(),
                    ..Default::default()
                },
                ftypes::PipelineShaderStageCreateInfo {
                    stage: ftypes::ShaderStageFlags::FRAGMENT,
                    module,
                    p_name: c"fs_main".as_ptr(),
                    ..Default::default()
                },
            ];
            let bindings = [ftypes::VertexInputBindingDescription {
                binding: 0,
                stride: size_of::<crate::lit_mesh::LitVertex>() as u32,
                input_rate: ftypes::VertexInputRate::VERTEX,
            }];
            let attributes = [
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
                ftypes::VertexInputAttributeDescription {
                    binding: 0,
                    location: 2,
                    format: ftypes::Format::R32G32_SFLOAT,
                    offset: 24,
                },
            ];
            // The count/pointer-pair law at both arrays (as above).
            let inputs = ftypes::PipelineVertexInputStateCreateInfo {
                vertex_binding_description_count: bindings.len() as u32,
                p_vertex_binding_descriptions: bindings.as_ptr(),
                vertex_attribute_description_count: attributes.len() as u32,
                p_vertex_attribute_descriptions: attributes.as_ptr(),
                ..Default::default()
            };
            let assembly = ftypes::PipelineInputAssemblyStateCreateInfo {
                topology: ftypes::PrimitiveTopology::TRIANGLE_LIST,
                ..Default::default()
            };
            // The era's COUNT-ONLY setters left the pointers null —
            // the scalar form reproduces the setter bytes exactly.
            let viewport_state = ftypes::PipelineViewportStateCreateInfo {
                viewport_count: 1,
                scissor_count: 1,
                ..Default::default()
            };
            let rasterizer = ftypes::PipelineRasterizationStateCreateInfo {
                polygon_mode: ftypes::PolygonMode::FILL,
                cull_mode: ftypes::CullModeFlags::BACK,
                front_face: ftypes::FrontFace::COUNTER_CLOCKWISE,
                line_width: 1.0,
                ..Default::default()
            };
            let multisampling = ftypes::PipelineMultisampleStateCreateInfo {
                rasterization_samples: ftypes::SampleCountFlags::TYPE_1,
                ..Default::default()
            };
            let depth = ftypes::PipelineDepthStencilStateCreateInfo {
                depth_test_enable: ftypes::TRUE,
                depth_write_enable: ftypes::TRUE,
                depth_compare_op: ftypes::CompareOp::LESS,
                ..Default::default()
            };
            let blend_attachments = [ftypes::PipelineColorBlendAttachmentState {
                color_write_mask: ftypes::ColorComponentFlags::RGBA,
                ..Default::default()
            }];
            // The count/pointer-pair law: attachment_count IS the
            // same slice's len() its pointer rides.
            let blend = ftypes::PipelineColorBlendStateCreateInfo {
                attachment_count: blend_attachments.len() as u32,
                p_attachments: blend_attachments.as_ptr(),
                ..Default::default()
            };
            let dynamic_states = [
                ftypes::DynamicState::VIEWPORT,
                ftypes::DynamicState::SCISSOR,
            ];
            let dynamic_state = ftypes::PipelineDynamicStateCreateInfo {
                dynamic_state_count: dynamic_states.len() as u32,
                p_dynamic_states: dynamic_states.as_ptr(),
                ..Default::default()
            };
            let layouts = [shadowed_set_layout];
            // The set layout is owned above; the partial state owns
            // the pipeline layout immediately (our chain; seam 9's
            // shape at the choke).
            let layout = ctx
                .ffi_device()
                .create_pipeline_layout(&ftypes::PipelineLayoutCreateInfo {
                    set_layout_count: layouts.len() as u32,
                    p_set_layouts: layouts.as_ptr(),
                    ..Default::default()
                })
                .map_err(|e| {
                    RendererError::vk(vk::Result::from_raw(e.as_raw()), "shadowed layout")
                })?;
            self.shadowed_layout = layout;
            // MANUAL (the L2b standing law — as the depth arm above;
            // the tail Default reproduces the era's zero-fill bytes).
            let info = ftypes::GraphicsPipelineCreateInfo {
                stage_count: stages.len() as u32,
                p_stages: stages.as_ptr(),
                p_vertex_input_state: &inputs,
                p_input_assembly_state: &assembly,
                p_viewport_state: &viewport_state,
                p_rasterization_state: &rasterizer,
                p_multisample_state: &multisampling,
                p_depth_stencil_state: &depth,
                p_color_blend_state: &blend,
                p_dynamic_state: &dynamic_state,
                layout,
                render_pass: main_render_pass,
                subpass: 0,
                ..Default::default()
            };
            // Interior seam: the pipeline_cache raw round-trip — as
            // the depth arm above (the context-residue landlord's
            // named edge). The caller's main render pass owns the
            // compatibility; the partial state owns the pipeline (our
            // chain; seam 9's shape at the choke).
            let cache = ftypes::PipelineCache::from_raw(ctx.pipeline_cache.as_raw());
            ctx.ffi_device()
                .create_graphics_pipelines(cache, &info)
                .map_err(|error| {
                    RendererError::vk(vk::Result::from_raw(error.as_raw()), "shadowed pipeline")
                })
        })();
        // Consumed by the pipelines above (or failed with none
        // alive); destroyed exactly once (the wrapper carries the
        // unsafe inside).
        ctx.ffi_device().destroy_shader_module(module);
        self.shadowed_pipeline = shadowed_result?;

        // --- the known-answer readback buffer (one f32 per texel).
        let readback_bytes =
            u64::from(self.extent) * u64::from(self.extent) * size_of::<f32>() as u64;
        // Interior seam: COLLAPSED at L3n — as the shadow state's
        // mapped-buffer arm above (same-typed handoffs; the L3g-era
        // round-trips DELETED, not accumulated).
        let (readback, readback_memory, readback_mapped) =
            create_mapped_buffer(ctx, ftypes::BufferUsageFlags::TRANSFER_DST, readback_bytes)?;
        self.readback = readback;
        self.readback_memory = readback_memory;
        self.readback_mapped = readback_mapped;
        Ok(())
    }

    /// Writes this slot's extended FrameParams region (the block at
    /// the region start, the light matrix again at `light_offset`
    /// for the depth pass's set).
    ///
    /// # Safety
    /// `slot` must be owned (its fence wait passed).
    pub(super) unsafe fn write_frame(&self, slot: usize, params: &ShadowFrameParams) {
        let base = slot as u32 * self.frame_stride;
        // SAFETY: the documented caller contract — this slot's
        // region is disjoint from every other live reader.
        unsafe {
            self.frame_mapped
                .byte_add(base as usize)
                .cast::<ShadowFrameParams>()
                .write(*params);
            self.frame_mapped
                .byte_add((base + self.light_offset) as usize)
                .cast::<[[f32; 4]; 4]>()
                .write(params.light_view_proj);
        }
    }

    /// Records the depth-only shadow pass for this slot: clear to
    /// 1.0, draw the corner mesh once through the light matrix,
    /// then the populated proxy casts (npc skins, vehicle plain)
    /// through the shadow map. Must run BEFORE the main pass in the
    /// same command buffer (the pass's final subpass dependency
    /// orders the map's writes before the main pass's fragment
    /// reads).
    ///
    /// R11 — the surviving-range and indexed forms, both ADDITIVE:
    /// `visible` is the LIGHT frustum's culling plan (computed
    /// INDEPENDENTLY of the camera's — an off-camera caster inside
    /// the light's view still contributes, the audit's conservative
    /// direction); `None` — the flat default, every scene without
    /// spatial groups — issues the LANDED single whole-stream draw,
    /// byte-identical. A plan draws the merged surviving spans (one
    /// draw per span). An indexed scene binds its index buffer and
    /// issues `cmd_draw_indexed` (whole-stream or per-span).
    ///
    /// # Safety
    /// `cmd` must be recording (pre-main-pass); `slot`'s map is
    /// written here and read by the main pass that follows.
    /// `shadowed_proxy`, `proxy`, and `retained` must be the frame
    /// flow's ensure-discipline states (shadows, proxy, the
    /// context's retained skinned state).
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn record_depth_pass(
        &self,
        ctx: &VulkanContext,
        cmd: ftypes::CommandBuffer,
        corner: &CornerResources,
        slot: usize,
        shadowed_proxy: Option<&skinned_draw::ShadowedProxyResources>,
        proxy: Option<&proxy_draw::ProxyResources>,
        retained: Option<&skinned_draw::SkinnedRetained>,
        upload: Option<&proxy_draw::ProxyFrameUpload<'_>>,
        visible: Option<&crate::scene_culling::SurvivingRanges<'_>>,
    ) {
        // The whole attached stream, one draw on the flat default:
        // the count is the TYPED admission's whole-stream fact
        // (CA-14/CA-15 — the retained stream table's covering end, a
        // validated triangle-list boundary in the live stream's
        // space): the ranges are contiguous, covering, and
        // triangle-aligned, so `[0, count)` assembles exactly the
        // primitive set the lit pass's per-material ranges
        // assemble.
        let (vertices, _) = corner.mesh();
        let total = corner.draw_stream_len();
        let clear = [ftypes::ClearValue {
            depth_stencil: ftypes::ClearDepthStencilValue {
                depth: 1.0,
                stencil: 0,
            },
        }];
        let render_area = ftypes::Rect2D {
            extent: ftypes::Extent2D {
                width: self.extent,
                height: self.extent,
            },
            offset: ftypes::Offset2D { x: 0, y: 0 },
        };
        // L3n: every device call rides our chain (the wrappers carry
        // the unsafe inside — the era's whole-block `unsafe` died with
        // them, its contract preserved here in the doc + this note):
        // the framebuffer and set are this slot's; the map region was
        // written after the slot's fence wait; the mesh ranges are the
        // uploaded corner mesh's own. ZERO-PER-FRAME-ALLOCATION: every
        // construction below is a stack local (the Copy handle moves
        // allocate nothing — the era's bytes, the era's allocation
        // posture).
        // The begin-info is MANUAL (the L2b law — the clear count is
        // the same slice's len() its pointer rides).
        ctx.ffi_device().cmd_begin_render_pass(
            cmd,
            &ftypes::RenderPassBeginInfo {
                render_pass: self.depth_pass,
                framebuffer: self.framebuffers[slot],
                render_area,
                clear_value_count: clear.len() as u32,
                p_clear_values: clear.as_ptr(),
                ..Default::default()
            },
            ftypes::SubpassContents::INLINE,
        );
        ctx.ffi_device().cmd_bind_pipeline(
            cmd,
            ftypes::PipelineBindPoint::GRAPHICS,
            self.depth_pipeline,
        );
        ctx.ffi_device().cmd_bind_descriptor_sets(
            cmd,
            ftypes::PipelineBindPoint::GRAPHICS,
            self.depth_layout,
            0,
            &[self.depth_set],
            &[slot as u32 * self.frame_stride],
        );
        let viewport = ftypes::Viewport {
            x: 0.0,
            y: 0.0,
            width: self.extent as f32,
            height: self.extent as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        ctx.ffi_device().cmd_set_viewport(cmd, 0, &[viewport]);
        ctx.ffi_device().cmd_set_scissor(cmd, 0, &[render_area]);
        // L3c-5's designated collapse — corner.rs is migrated and so
        // is this module now: the vertex handle is a same-typed
        // handoff (the era's round-trip DELETED, the L3b truth-up law).
        ctx.ffi_device()
            .cmd_bind_vertex_buffers(cmd, 0, &[vertices], &[0]);
        // R11: an indexed scene fetches through its index buffer
        // (the whole stream or the surviving spans — the same
        // TRIANGLE_LIST input assembly, the same primitive set).
        if let Some((index_buffer, index_type)) = corner.index_binding() {
            // L3c-5's designated collapse — as above (same-typed
            // handoff; the era's round-trips DELETED).
            ctx.ffi_device()
                .cmd_bind_index_buffer(cmd, index_buffer, 0, index_type);
        }
        match visible {
            // The flat default: the LANDED single whole-stream
            // draw, byte-identical (an indexed scene's
            // whole-stream `cmd_draw_indexed` — the same span,
            // the same count, through the fetch path).
            None => match corner.index_binding() {
                Some(_) => {
                    ctx.ffi_device().cmd_draw_indexed(cmd, total, 1, 0, 0, 0);
                }
                None => {
                    ctx.ffi_device().cmd_draw(cmd, total, 1, 0, 0);
                }
            },
            // The light frustum's surviving spans: one draw per
            // merged span (the conservative plan — off-camera
            // casters inside the light's view survive it).
            Some(plan) => {
                for range in plan.merged {
                    let count = range.end - range.start;
                    if count == 0 {
                        continue;
                    }
                    if corner.index_binding().is_some() {
                        ctx.ffi_device()
                            .cmd_draw_indexed(cmd, count, 1, range.start, 0, 0);
                    } else {
                        ctx.ffi_device().cmd_draw(cmd, count, 1, range.start, 0);
                    }
                }
            }
        }

        // The proxy casts (npc skins, vehicle plain) if the
        // shadowed-populated path is active.
        if let (Some(shadowed_proxy), Some(proxy_state), Some(retained_state), Some(upload_state)) =
            (shadowed_proxy, proxy, retained, upload)
        {
            // Named edge (design §9 — the LAST band, inverted
            // direction): skinned_draw's `record_depth_casts` keeps
            // its vk-typed command face (the un-migrated neighbor —
            // its own landing owns the flip; the L3d-3 row's class).
            // The frame's command converts here (value-identical raw
            // handoff). SAFETY: the sub-recorder's documented
            // contract — the depth-pass recording, this slot's state.
            unsafe {
                shadowed_proxy.record_depth_casts(
                    ctx,
                    vk::CommandBuffer::from_raw(cmd.as_raw()),
                    corner,
                    self,
                    retained_state,
                    slot,
                    upload_state,
                    proxy_state,
                );
            }
        }

        ctx.ffi_device().cmd_end_render_pass(cmd);
    }

    /// The shadowed lit pipeline + the per-material sets for this
    /// slot (the main pass's corner draws bind these instead of the
    /// corner's own).
    /// The shadowed-proxy state's companions (the Era-2 stage-4b
    /// accessors — the populated shadowed path binds the shadow
    /// state's own resources through its sibling state in
    /// skinned_draw.rs).
    /// This slot's shadow map view (binding 4's image).
    pub(super) fn map_view(&self, slot: usize) -> ftypes::ImageView {
        self.views[slot]
    }
    /// The extended-FrameParams uniform buffer (the shadowed sets'
    /// binding 2) and its per-slot dynamic stride.
    pub(super) fn frame_buffer(&self) -> ftypes::Buffer {
        self.frame_buffer
    }
    pub(super) fn frame_stride(&self) -> u32 {
        self.frame_stride
    }
    /// The light matrix's aligned offset inside each slot's region
    /// (the depth sets' binding-0 static offset; skinned_draw's set
    /// write consumes it).
    pub(super) fn light_offset(&self) -> u32 {
        self.light_offset
    }
    /// The depth-only render pass (the proxy-cast pipelines' pass).
    pub(super) fn depth_render_pass(&self) -> ftypes::RenderPass {
        self.depth_pass
    }
    /// The depth pass's own pipeline layout (the vehicle cast
    /// pipeline binds the shadow state's own depth set).
    pub(super) fn depth_layout(&self) -> ftypes::PipelineLayout {
        self.depth_layout
    }
    /// The depth pass's own descriptor set (the vehicle cast binds
    /// this set with the frame offset dynamic offset).
    pub(super) fn depth_set(&self) -> ftypes::DescriptorSet {
        self.depth_set
    }

    pub(super) fn shadowed(
        &self,
        slot: usize,
    ) -> (
        ftypes::Pipeline,
        ftypes::PipelineLayout,
        [ftypes::DescriptorSet; 3],
        u32,
    ) {
        let slots = FRAMES_IN_FLIGHT as usize;
        let sets = [
            self.shadowed_sets[slot],
            self.shadowed_sets[slots + slot],
            self.shadowed_sets[2 * slots + slot],
        ];
        (
            self.shadowed_pipeline,
            self.shadowed_layout,
            sets,
            slot as u32 * self.frame_stride,
        )
    }

    /// Records the map-to-buffer copy for this slot (AFTER the main
    /// render pass: the map sits in SHADER_READ; transition to
    /// TRANSFER_SRC, copy, and leave the transition to the next
    /// frame's depth pass, whose initial layout is UNDEFINED). The
    /// request/ready handshake is the caller's (FrameState — it
    /// survives pipeline replacements).
    ///
    /// The buffer memory barrier establishes a transfer-to-host
    /// visibility dependency (the fence proves completion, the
    /// barrier makes the copy's writes visible to the host reader).
    ///
    /// # Safety
    /// `cmd` must be recording, past the main render pass; `slot` is
    /// this frame's slot.
    pub(super) unsafe fn record_readback(
        &self,
        ctx: &VulkanContext,
        cmd: ftypes::CommandBuffer,
        slot: usize,
    ) {
        // L3n: every device call rides our chain (the wrappers carry
        // the unsafe inside — the era's whole-block `unsafe` died with
        // them, its contract preserved in the doc + this note).
        // ZERO-PER-FRAME-ALLOCATION: every construction below is a
        // stack local (the Copy handle moves allocate nothing — the
        // era's bytes, the era's allocation posture).
        let subresource = ftypes::ImageSubresourceRange {
            aspect_mask: ftypes::ImageAspectFlags::DEPTH,
            level_count: 1,
            layer_count: 1,
            ..Default::default()
        };
        let to_transfer = ftypes::ImageMemoryBarrier {
            old_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            new_layout: ftypes::ImageLayout::TRANSFER_SRC_OPTIMAL,
            image: self.images[slot],
            subresource_range: subresource,
            src_access_mask: ftypes::AccessFlags::SHADER_READ,
            dst_access_mask: ftypes::AccessFlags::TRANSFER_READ,
            src_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
            ..Default::default()
        };
        // This frame's main-pass fragment reads of the map are
        // recorded above in the same command buffer; the pipeline
        // barrier orders them before the copy.
        ctx.ffi_device().cmd_pipeline_barrier(
            cmd,
            ftypes::PipelineStageFlags::FRAGMENT_SHADER,
            ftypes::PipelineStageFlags::TRANSFER,
            ftypes::DependencyFlags::empty(),
            &[],
            &[],
            &[to_transfer],
        );
        // The region is MANUAL (the L2b law — the era's builder
        // setters stated; the tail Default leaves the image offset
        // zero, the era's bytes).
        let copy = ftypes::BufferImageCopy {
            buffer_offset: 0,
            buffer_row_length: self.extent,
            buffer_image_height: self.extent,
            image_subresource: ftypes::ImageSubresourceLayers {
                aspect_mask: ftypes::ImageAspectFlags::DEPTH,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            },
            image_extent: ftypes::Extent3D {
                width: self.extent,
                height: self.extent,
                depth: 1,
            },
            ..Default::default()
        };
        ctx.ffi_device().cmd_copy_image_to_buffer(
            cmd,
            self.images[slot],
            ftypes::ImageLayout::TRANSFER_SRC_OPTIMAL,
            self.readback,
            &[copy],
        );
        // The transfer write must be visible to the host reader.
        // The buffer is HOST_VISIBLE|HOST_COHERENT (create_mapped_buffer),
        // so no explicit invalidate is needed — the barrier establishes
        // the availability/visibility dependency.
        let buffer_barrier = ftypes::BufferMemoryBarrier {
            src_access_mask: ftypes::AccessFlags::TRANSFER_WRITE,
            dst_access_mask: ftypes::AccessFlags::HOST_READ,
            buffer: self.readback,
            offset: 0,
            size: self.extent as ftypes::DeviceSize * self.extent as ftypes::DeviceSize * 4,
            src_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: ftypes::QUEUE_FAMILY_IGNORED,
            ..Default::default()
        };
        ctx.ffi_device().cmd_pipeline_barrier(
            cmd,
            ftypes::PipelineStageFlags::TRANSFER,
            ftypes::PipelineStageFlags::HOST,
            ftypes::DependencyFlags::empty(),
            &[],
            &[buffer_barrier],
            &[],
        );
    }

    /// The readback destination's identity — the frame-state handshake
    /// pins the producing generation.
    pub(super) fn readback_buffer(&self) -> ftypes::Buffer {
        self.readback
    }

    /// Reads the readback buffer's depths (row-major, row 0 first).
    /// The caller owns the handshake: only call after the recording
    /// slot's fence proved the copy complete.
    ///
    /// # Safety
    /// The passed fence must be the recording frame's own.
    pub(super) unsafe fn readback_depths(
        &self,
        ctx: &VulkanContext,
        slot_fence: ftypes::Fence,
    ) -> Result<Vec<f32>, RendererError> {
        // The recording frame's submission fence — proven signaled
        // before the mapped bytes are read. The wait rides our chain
        // (the wrapper carries the unsafe inside; the Result rides
        // UNMAPPED — seam 9's shape at the choke keeps the
        // device-loss typing).
        ctx.ffi_device()
            .wait_for_fences(&[slot_fence], true, super::WAIT_TIMEOUT_NS)
            .map_err(|error| {
                RendererError::vk(
                    vk::Result::from_raw(error.as_raw()),
                    "wait_for_fences (shadow readback)",
                )
            })?;
        let texels = self.extent as usize * self.extent as usize;
        let mut depths = vec![0f32; texels];
        // SAFETY: the fence above proves the copy completed into the
        // coherent mapping.
        unsafe {
            std::ptr::copy_nonoverlapping(
                self.readback_mapped.cast::<f32>(),
                depths.as_mut_ptr(),
                texels,
            );
        }
        Ok(depths)
    }

    pub(super) fn destroy(mut self, ctx: &VulkanContext) {
        self.release(ctx);
    }

    /// Releases every handle exactly once; valid for both the
    /// fully-built and the partial state.
    fn release(&mut self, ctx: &VulkanContext) {
        // L3n: every destroy/free/unmap rides our chain (the
        // wrappers carry the unsafe inside — the era's whole-block
        // `unsafe` died with them, its contract preserved here: the
        // objects are owned by this state; they are destroyed only
        // while the device is idle (replacement waits; teardown
        // waits), after the pipelines that reference these objects).
        // The ORDER is the era's rung-for-rung (the counters, the
        // strings, and the partial-state's null-handle no-ops all
        // ride unchanged).
        if !self.frame_mapped.is_null() {
            ctx.ffi_device().unmap_memory(self.frame_memory);
            self.frame_mapped = core::ptr::null_mut();
        }
        if !self.readback_mapped.is_null() {
            ctx.ffi_device().unmap_memory(self.readback_memory);
            self.readback_mapped = core::ptr::null_mut();
        }
        ctx.ffi_device().destroy_buffer(self.readback);
        ctx.ffi_device().free_memory(self.readback_memory);
        ctx.ffi_device().destroy_pipeline(self.shadowed_pipeline);
        ctx.ffi_device()
            .destroy_pipeline_layout(self.shadowed_layout);
        ctx.ffi_device().destroy_descriptor_pool(self.shadowed_pool);
        ctx.ffi_device()
            .destroy_descriptor_set_layout(self.shadowed_set_layout);
        ctx.ffi_device().destroy_pipeline(self.depth_pipeline);
        ctx.ffi_device().destroy_pipeline_layout(self.depth_layout);
        ctx.ffi_device().destroy_descriptor_pool(self.depth_pool);
        ctx.ffi_device()
            .destroy_descriptor_set_layout(self.depth_set_layout);
        // SAFETY: the drains ride context.rs's target-helper family
        // (each unsafe fn's documented contract — the caller owns the
        // handle; the exactly-once discipline via the owning-vector
        // releases; the device idle as above); the handles convert to
        // the helpers' held ash faces at the edges (the L3h-7 class —
        // value-identical raw seams; the helpers' faces die with
        // their own migration). Independent drains, not zipped — a
        // partial slot (the finding-8 fault points between image and
        // memory registration) leaves the vectors unbalanced, and a
        // zip would then destroy NEITHER side (the leak the fault
        // gate caught on the post chain: VUID-vkDestroyDevice-device-
        // 05137).
        unsafe {
            for framebuffer in self.framebuffers.drain(..) {
                ctx.destroy_target_framebuffer(vk::Framebuffer::from_raw(framebuffer.as_raw()));
            }
            for view in self.views.drain(..) {
                ctx.destroy_target_image_view(vk::ImageView::from_raw(view.as_raw()));
            }
            for memory in self.memories.drain(..) {
                ctx.free_target_memory(vk::DeviceMemory::from_raw(memory.as_raw()));
            }
            for image in self.images.drain(..) {
                ctx.destroy_target_image(vk::Image::from_raw(image.as_raw()));
            }
        }
        // Framebuffers before the render pass they reference.
        ctx.ffi_device().destroy_render_pass(self.depth_pass);
        ctx.ffi_device().destroy_buffer(self.frame_buffer);
        ctx.ffi_device().free_memory(self.frame_memory);
    }
}
