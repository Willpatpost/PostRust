//! The wet-ground planar-reflection GPU resources (Era-1 package 7
//! — see `docs/CYCLE6-ERA1-BRIEF.md`, swept 2026-11-28, recoverable
//! at `ba46501`): the mirrored-scene pass
//! into an offscreen R16G16B16A16_SFLOAT target, and the ground
//! re-draw that samples it Schlick-blended over the already-lit
//! ground.
//!
//! THE PLANAR CONSTRUCTION (the world-mirror form, planar.rs's
//! matrix): the reflection pass renders the MIRRORED world
//! (`ground_reflection_matrix` applied inside the transform —
//! `mirrored_view_projection` = view_proj × M) through the
//! UNCHANGED camera. Every point ON the ground plane lands at
//! exactly its true clip position (the mirror fixes the plane —
//! planar.rs's unit test pins it bit-equal), so the ground's
//! screen footprint samples the mirrored scene behind it at the
//! SAME texel: the ground re-draw reads the reflection target at
//! `frag_coord / extent`, plus the rain ripple's PROJECTED
//! perturbation (Era-2 finding 19's corrective — the shader
//! projects the ground point and its world tangent displacement
//! through the frame block's TRUE view-projection; the mirror
//! fixes the plane, so the true VP and the target's mirrored VP
//! agree bit-exactly on both points — planar.rs's
//! `projected_offset_is_mirror_equivalent_on_the_plane` pins the
//! license). The mirrored buildings live BELOW the plane in this form,
//! so the pass draws ONLY the building ranges (materials 1 and 2)
//! — the ground itself would occlude its own reflection (the
//! mirror surface is the glass, never a rendered object in the
//! mirror).
//!
//! THE WINDING FLIP: the mirror inverts handedness, so the corner
//! mesh's CCW-about-outward-normal faces wind CLOCKWISE in the
//! mirrored render — the reflected lit pipeline sets
//! `front_face CLOCKWISE` (the brief's documented alternative to a
//! viewport Y-flip; the two are equivalent, the pipeline state is
//! the cheaper one). A winding error here empties the mirror
//! (everything culled) — the gate's known-answer pixels catch it.
//!
//! THE BLEND: the ground re-draw runs INSIDE the scene pass (the
//! main pass or the HDR pass — two pipelines, the post package's
//! compatibility discipline), AFTER the mesh draws, with
//! `depth_compare_op EQUAL` and no depth write: the re-draw's
//! quad rasterizes exactly where the ground already drew (the
//! same view-projection, the same vertices — bit-identical depth),
//! and the buildings' nearer depths reject their pixels. The
//! fragment outputs `[reflection.rgb, schlick_blend]` and the
//! fixed-function alpha stage (SRC_ALPHA / ONE_MINUS_SRC_ALPHA)
//! computes `reflection·b + ground·(1−b)` — exactly
//! planar.rs's composite, with the destination being the
//! already-rendered lit ground (the CPU reference's form).
//!
//! ZERO-PER-FRAME-ALLOCATION DISCIPLINE: everything is created
//! ONCE, lazily, at the first wet frame (the region-buffer
//! precedent: the dry path pays nothing and stays byte-identical
//! — the wet re-draw is guarded off it entirely). The extent-bound
//! bundle (the per-slot targets, framebuffers, and sets) rebuilds
//! only when the swapchain's extent or view set changes — only a
//! recreation (already `device_wait_idle`) can cause that; the
//! post package's rebuild-safety proof, verbatim.
//!
//! SYNCHRONIZATION: the per-slot targets are ping-pongs (slot S's
//! reflection overwrites only slot S's images, inside the frame
//! that waited slot S's fence). The reflection pass rides the
//! POST STATE'S OWN HDR RENDER PASS — the attachment descriptions
//! are identical (RGBA16F color, final layout SHADER_READ, + the
//! renderer's depth format), so the passes are compatible and the
//! reflection framebuffers bind it directly (no third render
//! pass, and the HDR lit pipeline family binds the reflection
//! targets without new variants). The reflection pass's writes
//! are ordered before the ground re-draw's fragment reads by an
//! explicit image barrier between the passes (the shadow-map
//! readback's pattern: the pass's final SHADER_READ transition
//! plus a COLOR_ATTACHMENT_OUTPUT → FRAGMENT_SHADER execution
//! dependency).
//!
//! SCOPE (documented, the brief's one-cascade discipline): the
//! mirrored scene is the corner mesh's building masses. The sky
//! and the proxy population are NOT drawn in the mirror (the
//! mirrored sky parameters and the proxy reflections are the
//! documented follow-ups); a wet populated frame renders the
//! population unreflected — a visual simplification, honestly
//! labeled, never a correctness hole.

use super::corner::{CornerResources, FrameParams};
use super::ffi::types;
use super::{RendererError, VulkanContext, create_mapped_buffer, find_memory_type};
use crate::config::{FRAMES_IN_FLIGHT, TargetFaultSite, TargetFaultStage};
use crate::lit_scene::LightParams;
use crate::planar::{mirrored_eye, mirrored_view_projection};
use ash::vk;
// The ash Handle trait — the held raw-handle seams (the context's
// physical_device/pipeline_cache fields, seam 9's error normalization,
// the context target-helper family, post_draw's shared-depth faces)
// read ash handles' `as_raw` through it (the ffi side's `from_raw` is
// inherent on the transcriptions; no conflict — the L3a pattern).
use ash::vk::Handle;

use std::ops::Range;

/// The reflection target's color format — the HDR pass's own
/// (RGBA16F): the reflection samples carry scene-radiance values
/// and the target is read back through the same SHADER_READ
/// machinery; required, not negotiated (the render-pass
/// compatibility with the post state's HDR pass rests on it).
const REFLECTION_FORMAT: types::Format = types::Format::R16G16B16A16_SFLOAT;

/// The ripple uniform's row count: params0, params1, the A19
/// field-extent bound row, then RIPPLE_POOL_BOUND rings
/// (engine-core's bound — the shader's array size and this layout
/// are ONE contract).
///
/// THE A19 VERSIONED CLAIM (P5 — the reserved-row discipline, the
/// pose_index/alpha precedents): rows[2] is the field-extent bound
/// `(bound_center_x, bound_center_z, bound_radius, 0)` — the
/// conservative bounding circle over the live rings the fragment
/// shader's early-out gate reads. The ring rows shifted
/// `rows[2 + i]` → `rows[3 + i]` and this count went 34 → 35 in
/// the same versioned change; the stride/base arithmetic below
/// derives from this constant and follows; the WGSL struct mirrors
/// it (`ground_reflect.wgsl`'s RippleField). No S5 layout pin
/// covers the ripple block (the pins cover FrameParams/
/// MaterialParams/LightMatrix of the composed variants only), so
/// the contract is the packer↔shader term-for-term mirror plus the
/// identity/ink gates — the planar-side layout test pins the
/// cross-side agreement.
pub(crate) const RIPPLE_UNIFORM_ROWS: usize = 3 + engine_core::ripple::RIPPLE_POOL_BOUND;

/// The packed ripple uniform (the GPU view of engine-core's
/// RippleField): rows[0] = (live count, speed, width,
/// tangent-displacement gain m), rows[1] = (roughen gain, the
/// TEST-ONLY RippleDebugMode lane — renderer.rs's separation knobs,
/// 0.0 in every production frame, 0, 0), rows[2] = the A19
/// field-extent bound (center_x, center_z, radius, 0 — the
/// conservative bounding circle over the live prefix, packed by the
/// same pure packer), rows[3 + i] = (center_x, center_z, age,
/// current amplitude). Copy-sized, zero-allocation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RippleUniformData {
    pub rows: [[f32; 4]; RIPPLE_UNIFORM_ROWS],
}

impl RippleUniformData {
    /// The empty field (count 0 — the shader's loop never runs, the
    /// identity gate's no-op; also the rainless wet path's state).
    pub(crate) fn empty() -> Self {
        Self {
            rows: [[0.0; 4]; RIPPLE_UNIFORM_ROWS],
        }
    }
}

/// The wet frame's camera description (the renderer layer builds
/// it from its own arguments — the true view-projection, eye, and
/// light — before the frame flow packages them into the corner or
/// shadowed FrameParams; the reflection pass's mirrored math
/// consumes it directly). The ripple field rides along as the
/// packed uniform the ground re-draw reads (the per-frame camera
/// description's own lane — `render_frame`'s flat parameter list
/// never changes).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct WetCamera {
    pub view_proj: [[f32; 4]; 4],
    pub eye: [f32; 3],
    pub light: LightParams,
    pub ripple: RippleUniformData,
}

/// The extent-bound half: the per-slot reflection targets and the
/// descriptor sets that bind them (the post targets' pattern —
/// same rebuild proof).
struct ReflectionTargets {
    extent: (u32, u32),
    /// The swapchain generation when this bundle was created — the
    /// view set's identity (recreation produces a new generation;
    /// Vulkan permits handle reuse, so a numerical view handle could
    /// recur after destruction). (corrective finding 7)
    swapchain_generation: u64,
    color_images: Vec<types::Image>,
    color_memories: Vec<types::DeviceMemory>,
    color_views: Vec<types::ImageView>,
    /// THE B14/R5 TWO-PHASE DEPTH OWNERSHIP: on a CREATING build
    /// (no matching shared bundle — the wet-first order) these hold
    /// the registered handles for the fault-injection unwind until
    /// the build's COMMIT moves them into the shared bundle, leaving
    /// both vectors EMPTY in a committed bundle; on a REUSING build
    /// (the post-first order) they stay empty throughout — this
    /// family's framebuffers bind its OWN `depth_views` over the
    /// shared images either way.
    depth_images: Vec<types::Image>,
    depth_memories: Vec<types::DeviceMemory>,
    depth_views: Vec<types::ImageView>,
    /// The negotiated depth format's aspect flags (corrective
    /// finding 4's mapping) — the B14/R5 depth WAW barrier's
    /// subresource range over the shared image.
    depth_aspect: types::ImageAspectFlags,
    framebuffers: Vec<types::Framebuffer>,
    /// The reflected lit pipeline's per-material × slot sets —
    /// sized from the ADMITTED material count (R4: "size
    /// descriptors from the admitted material count" — the family's
    /// set count is scene data, not the corner-era compiled six;
    /// the legacy attach boundary admits exactly three materials
    /// today, so the allocation is identical to the fixed array's).
    reflected_pool: types::DescriptorPool,
    reflected_sets: Vec<types::DescriptorSet>,
    /// The ground re-draw's per-slot sets (the reflection view, the
    /// linear sampler, the corner's own frame buffer).
    ground_pool: types::DescriptorPool,
    ground_sets: [types::DescriptorSet; 2],
}

/// The lazily-created reflection state, owned by
/// [`super::PipelineState`] (dies with the pipelines that read it;
/// a replacement re-ensures an identical set before installation —
/// finding A).
pub(crate) struct ReflectionResources {
    /// The mirrored-scene lit pipeline (the HDR lit pipeline's
    /// exact config with FRONT_FACE CLOCKWISE — the winding flip —
    /// bound to the reflection sets' layout).
    lit_reflected: types::Pipeline,
    reflected_layout: types::DescriptorSetLayout,
    reflected_pipeline_layout: types::PipelineLayout,
    /// The ground re-draw inside the MAIN render pass (the dry
    /// renderer's LDR path).
    ground_main: types::Pipeline,
    /// The ground re-draw inside the HDR scene pass (the post
    /// chain's path — the reflection then rides the tonemap).
    ground_hdr: types::Pipeline,
    ground_layout: types::DescriptorSetLayout,
    ground_pipeline_layout: types::PipelineLayout,
    /// The linear, CLAMP_TO_EDGE sampler for the 1:1 screen-uv
    /// read (CLAMP covers the sub-pixel edges).
    linear_sampler: types::Sampler,
    /// The mirrored FrameParams uniform: per-slot regions + the
    /// immutable material tail (the shadow state's buffer shape).
    params_buffer: types::Buffer,
    params_memory: types::DeviceMemory,
    params_mapped: *mut core::ffi::c_void,
    params_stride: u32,
    tail_stride: u32,
    /// The ripple uniform's per-slot stride (the same align
    /// discipline as params_stride — the ripple regions are dynamic
    /// uniform descriptors).
    ripple_stride: u32,
    /// The ripple regions' base byte offset inside the SAME params
    /// buffer: after the per-slot FrameParams regions and the
    /// immutable material tail (binding 4's descriptor write points
    /// here; the per-frame dynamic offset adds slot × stride).
    ripple_base: u32,
    /// The attached scene's mirror-plane height (P4 S2: the wet
    /// ground role's `receiver_plane_y` — the S1-era read of
    /// `lit_scene::GROUND_Y`, now the description's own authored
    /// plane, carried here at the state's construction).
    ground_plane_y: f32,
    targets: Option<ReflectionTargets>,
}

impl ReflectionResources {
    /// Builds the extent-free half. The HDR render pass comes from
    /// the post state — WET REQUIRES POST'S HDR PASS OBJECT: the
    /// reflection pass is render-pass-compatible with it (the
    /// identical attachment descriptions), and the state is
    /// created at the first wet frame regardless of whether the
    /// post CHAIN itself is on (the pass object exists once the
    /// post state exists; the frame flow ensures the post state
    /// before the reflection state — the wet mode's documented
    /// dependency, the shadow/sky lazy-state orderings' shape).
    pub(super) fn new(
        ctx: &VulkanContext,
        corner: &CornerResources,
        // HELD (post_draw's face — the LAST band's closer): the HDR
        // pass is the post state's ash-typed object; it converts at
        // this module's pipeline/begin edges.
        hdr_pass: vk::RenderPass,
        // L3m's named hold, FLIPPED here: pipelines' own render pass
        // is the ffi transcription's — a same-typed handoff.
        main_render_pass: types::RenderPass,
    ) -> Result<Self, RendererError> {
        let mut partial = ReflectionResources {
            lit_reflected: types::Pipeline::null(),
            reflected_layout: types::DescriptorSetLayout::null(),
            reflected_pipeline_layout: types::PipelineLayout::null(),
            ground_main: types::Pipeline::null(),
            ground_hdr: types::Pipeline::null(),
            ground_layout: types::DescriptorSetLayout::null(),
            ground_pipeline_layout: types::PipelineLayout::null(),
            linear_sampler: types::Sampler::null(),
            params_buffer: types::Buffer::null(),
            params_memory: types::DeviceMemory::null(),
            params_mapped: core::ptr::null_mut(),
            params_stride: 0,
            tail_stride: 0,
            ripple_stride: 0,
            ripple_base: 0,
            ground_plane_y: 0.0,
            targets: None,
        };
        if let Err(error) = partial.build(ctx, corner, hdr_pass, main_render_pass) {
            partial.release(ctx);
            return Err(error);
        }
        Ok(partial)
    }

    fn build(
        &mut self,
        ctx: &VulkanContext,
        corner: &CornerResources,
        hdr_pass: vk::RenderPass,
        main_render_pass: types::RenderPass,
    ) -> Result<(), RendererError> {
        let slots = FRAMES_IN_FLIGHT as usize;
        // The attached scene's material table (P4 S2: the S1-era read
        // of `lit_scene::materials()` — the description's own values,
        // pinned equal to the reference table by the shim-equality
        // gate while both exist).
        let material_count = corner.materials().len();

        // --- the mirrored FrameParams uniform (per-slot regions +
        // the material tail — the shadow state's buffer shape).
        // The query rides our instance chain (the wrapper carries the
        // unsafe inside — the manifest's Lifetime invariant: the
        // context's own live handles); the context field's ash handle
        // converts at the call edge (value-identical raw seam — the
        // field's currency belongs to the context's own residue
        // owners; seam 8, the final landing).
        let limits = ctx
            .ffi_instance()
            .get_physical_device_properties(types::PhysicalDevice::from_raw(
                ctx.physical_device.as_raw(),
            ))
            .limits;
        let align = limits.min_uniform_buffer_offset_alignment.max(1);
        let params_stride = ((size_of::<FrameParams>() as u64)
            .max(align)
            .next_multiple_of(align)) as u32;
        let tail_stride = (size_of::<[f32; 4]>() as u64).max(align) as u32;
        // The ripple uniform's per-slot regions (Era-2 package C
        // recursive item 1): the same buffer, sized with the same
        // align discipline as params_stride. The regions live AFTER
        // the material tail — NO new Vulkan object rides the ripple
        // (the Era-1 wet allocation delta pin (7,2,8,2) in
        // tests/render_reflection.rs is untouched: one buffer, one
        // mapped memory, the same pools and sets — binding 4 is a
        // write into the EXISTING ground sets).
        let ripple_stride = ((RIPPLE_UNIFORM_ROWS as u64 * 16)
            .max(align)
            .next_multiple_of(align)) as u32;
        let ripple_base = slots as u64 * u64::from(params_stride)
            + material_count as u64 * u64::from(tail_stride);
        let total = u64::from(params_stride) * slots as u64
            + u64::from(tail_stride) * material_count as u64
            + u64::from(ripple_stride) * slots as u64;
        // L3g seam COLLAPSED here: resources.rs's `create_mapped_buffer`
        // is migrated — the handles are same-typed handoffs now (the
        // era's round-trips DELETED, not accumulated — the L3b truth-up
        // law).
        let (params_buffer, params_memory, params_mapped) =
            create_mapped_buffer(ctx, types::BufferUsageFlags::UNIFORM_BUFFER, total)?;
        self.params_buffer = params_buffer;
        self.params_memory = params_memory;
        self.params_mapped = params_mapped;
        self.params_stride = params_stride;
        self.tail_stride = tail_stride;
        self.ripple_stride = ripple_stride;
        self.ripple_base = ripple_base as u32;
        // The wet ground's mirror plane (the attached description's
        // receiver plane — the value the camera math below reflects
        // across; the corner's is the ground at y = 0).
        self.ground_plane_y = corner.ground_plane_y();
        // The immutable material tail, written once (the attached
        // scene's own values — the description's table, the same
        // values the corner's own uniform tail carries).
        // SAFETY: disjoint aligned tail in coherent memory, written
        // once before any submission.
        unsafe {
            for (index, mat) in corner.materials().iter().enumerate() {
                let offset = (slots as u64 * u64::from(params_stride)
                    + index as u64 * u64::from(tail_stride)) as usize;
                let params = [
                    mat.specular[0],
                    mat.specular[1],
                    mat.specular[2],
                    mat.shininess as f32,
                ];
                self.params_mapped
                    .byte_add(offset)
                    .cast::<[f32; 4]>()
                    .write(params);
            }
        }
        // The ripple span, ZEROED at construction (the belt): mapped
        // memory is not guaranteed zeroed, and the FIRST frames of a
        // rainless wet session read the uniform before any
        // `set_ripple_field` call — write_frame writes the region
        // before every GPU read too (the suspenders; both documented).
        // The span is whole slots × stride in vec4 rows, starting at
        // ripple_base (the stride is a multiple of 16 — the align
        // discipline's power-of-two align and the 544-byte minimum).
        // SAFETY: disjoint aligned span in coherent memory, written
        // once before any submission.
        unsafe {
            let rows = slots as u64 * u64::from(ripple_stride) / 16;
            for row in 0..rows {
                let offset = (ripple_base + row * 16) as usize;
                self.params_mapped
                    .byte_add(offset)
                    .cast::<[f32; 4]>()
                    .write([0.0f32; 4]);
            }
        }

        // --- the linear sampler.
        // The create-info is MANUAL (the L2b standing law): the era's
        // builder setters are plain field assignments (the ash-source
        // sweep — no count/pointer pair rides this struct); the
        // `..Default::default()` tail reproduces the era's zero-fill.
        let sampler_info = types::SamplerCreateInfo {
            mag_filter: types::Filter::LINEAR,
            min_filter: types::Filter::LINEAR,
            mipmap_mode: types::SamplerMipmapMode::NEAREST,
            address_mode_u: types::SamplerAddressMode::CLAMP_TO_EDGE,
            address_mode_v: types::SamplerAddressMode::CLAMP_TO_EDGE,
            address_mode_w: types::SamplerAddressMode::CLAMP_TO_EDGE,
            ..Default::default()
        };
        // The creation rides our chain (the wrapper carries the unsafe
        // inside); seam 9's shape at the choke.
        self.linear_sampler = ctx
            .ffi_device()
            .create_sampler(&sampler_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "reflection sampler")
            })?;
        // SAFETY: the allocation counter is the context's own (the
        // textures module's discipline).
        ctx.sampler_creations.set(ctx.sampler_creations.get() + 1);

        // --- the reflected lit pipeline's descriptor layout: the
        // corner's own bindings (0 = the combined albedo sampler, 2
        // = the dynamic FrameParams, 3 = the material) with binding
        // 2 pointing at THIS state's mirrored-params buffer.
        let combined = types::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let dynamic = types::DescriptorType::UNIFORM_BUFFER_DYNAMIC;
        let uniform = types::DescriptorType::UNIFORM_BUFFER;
        let frag = types::ShaderStageFlags::FRAGMENT;
        let both = frag | types::ShaderStageFlags::VERTEX;
        // L3c-6 COLLAPSED here: corner.rs is migrated and so is this
        // module — the sampler is a same-typed handoff (the era's raw
        // round-trip DELETED, not accumulated — the L3b truth-up law).
        let samplers = [corner.repeat_sampler()];
        // The create-infos are MANUAL (the L2b standing law): the
        // immutable-samplers binding's `descriptor_count` states the
        // samplers' len() (the §4b law — the builder derived it), the
        // other bindings state 1, and the layout info's count is its
        // slice's len().
        let reflected_bindings = [
            types::DescriptorSetLayoutBinding {
                binding: 0,
                descriptor_type: combined,
                descriptor_count: samplers.len() as u32,
                stage_flags: frag,
                p_immutable_samplers: samplers.as_ptr(),
            },
            types::DescriptorSetLayoutBinding {
                binding: 2,
                descriptor_type: dynamic,
                descriptor_count: 1,
                stage_flags: both,
                ..Default::default()
            },
            types::DescriptorSetLayoutBinding {
                binding: 3,
                descriptor_type: uniform,
                descriptor_count: 1,
                stage_flags: frag,
                ..Default::default()
            },
        ];
        // The creation rides our chain (the wrapper carries the unsafe
        // inside — the binding slice lives through the call); seam 9's
        // shape at the choke.
        self.reflected_layout = ctx
            .ffi_device()
            .create_descriptor_set_layout(&types::DescriptorSetLayoutCreateInfo {
                binding_count: reflected_bindings.len() as u32,
                p_bindings: reflected_bindings.as_ptr(),
                ..Default::default()
            })
            .map_err(|error| {
                RendererError::vk(
                    vk::Result::from_raw(error.as_raw()),
                    "reflection set layout",
                )
            })?;
        let layouts = [self.reflected_layout];
        // The descriptor layout is owned above; the partial state owns
        // the pipeline layout immediately (the wrapper carries the
        // unsafe inside); seam 9's shape at the choke.
        self.reflected_pipeline_layout = ctx
            .ffi_device()
            .create_pipeline_layout(&types::PipelineLayoutCreateInfo {
                set_layout_count: layouts.len() as u32,
                p_set_layouts: layouts.as_ptr(),
                ..Default::default()
            })
            .map_err(|error| {
                RendererError::vk(
                    vk::Result::from_raw(error.as_raw()),
                    "reflection pipeline layout",
                )
            })?;

        // --- the ground re-draw's layout: 0 = the reflection view,
        // 2 = the sampler, 3 = the corner's own frame buffer
        // (ground_reflect.wgsl's documented map — binding 1 is the
        // atlas share, unusable), 4 = the ripple field (this state's
        // own params buffer, the free slot the shader documents).
        let sampled = types::DescriptorType::SAMPLED_IMAGE;
        // The create-infos are MANUAL (the L2b standing law — every
        // count from its own slice's len(); no immutable sampler rides
        // these bindings, so descriptor_count is the plain stated 1).
        let ground_bindings = [
            types::DescriptorSetLayoutBinding {
                binding: 0,
                descriptor_type: sampled,
                descriptor_count: 1,
                stage_flags: frag,
                ..Default::default()
            },
            types::DescriptorSetLayoutBinding {
                binding: 2,
                descriptor_type: types::DescriptorType::SAMPLER,
                descriptor_count: 1,
                stage_flags: frag,
                ..Default::default()
            },
            types::DescriptorSetLayoutBinding {
                binding: 3,
                descriptor_type: dynamic,
                descriptor_count: 1,
                stage_flags: both,
                ..Default::default()
            },
            // The ripple field (Era-2 package C recursive item 1):
            // UNIFORM_BUFFER_DYNAMIC like binding 3 (the per-slot
            // regions in this state's own params buffer), FRAGMENT
            // only — the perturbation never touches the vertex
            // stage.
            types::DescriptorSetLayoutBinding {
                binding: 4,
                descriptor_type: dynamic,
                descriptor_count: 1,
                stage_flags: frag,
                ..Default::default()
            },
        ];
        // The creation rides our chain (the wrapper carries the unsafe
        // inside); seam 9's shape at the choke.
        self.ground_layout = ctx
            .ffi_device()
            .create_descriptor_set_layout(&types::DescriptorSetLayoutCreateInfo {
                binding_count: ground_bindings.len() as u32,
                p_bindings: ground_bindings.as_ptr(),
                ..Default::default()
            })
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "ground set layout")
            })?;
        let layouts = [self.ground_layout];
        // The descriptor layout is owned above; the partial state owns
        // the pipeline layout immediately (the wrapper carries the
        // unsafe inside); seam 9's shape at the choke.
        self.ground_pipeline_layout = ctx
            .ffi_device()
            .create_pipeline_layout(&types::PipelineLayoutCreateInfo {
                set_layout_count: layouts.len() as u32,
                p_set_layouts: layouts.as_ptr(),
                ..Default::default()
            })
            .map_err(|error| {
                RendererError::vk(
                    vk::Result::from_raw(error.as_raw()),
                    "ground pipeline layout",
                )
            })?;

        // --- the pipelines.
        // L3g seam COLLAPSED here: resources.rs's `create_shader_module`
        // is migrated — the module is this module's currency now (the
        // stage builder + the exactly-once drains ride the same value;
        // the L3g-era round-trips DELETED). The HDR render pass is
        // post_draw's HELD vk face — it converts at this named edge
        // (value-identical raw seam; post_draw's landing owns the
        // flip).
        let hdr_pass_ffi = types::RenderPass::from_raw(hdr_pass.as_raw());
        let lit_module = super::create_shader_module(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/lit_scene.spv")),
        )?;
        let lit_result = Self::lit_pipeline(
            ctx,
            lit_module,
            self.reflected_pipeline_layout,
            hdr_pass_ffi,
            "reflection lit pipeline",
            types::FrontFace::CLOCKWISE,
        );
        // Consumed by the pipeline above (or failed with none alive);
        // destroyed exactly once (the wrapper carries the unsafe
        // inside).
        ctx.ffi_device().destroy_shader_module(lit_module);
        self.lit_reflected = lit_result?;

        // L3g seam: as above.
        let ground_module = super::create_shader_module(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/ground_reflect.spv")),
        )?;
        let ground_result = Self::ground_pipeline(
            ctx,
            ground_module,
            self.ground_pipeline_layout,
            hdr_pass_ffi,
            "reflection ground pipeline (HDR)",
        );
        // As above.
        ctx.ffi_device().destroy_shader_module(ground_module);
        self.ground_hdr = ground_result?;
        // L3g seam: as above.
        let ground_module = super::create_shader_module(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/ground_reflect.spv")),
        )?;
        let ground_result = Self::ground_pipeline(
            ctx,
            ground_module,
            self.ground_pipeline_layout,
            main_render_pass,
            "reflection ground pipeline (main)",
        );
        // As above.
        ctx.ffi_device().destroy_shader_module(ground_module);
        self.ground_main = ground_result?;
        Ok(())
    }

    /// The lit pipeline against the reflection pass — the HDR lit
    /// pipeline's exact config (the lit vertex input, the CCW
    /// convention's rasterizer, the LESS depth) with the FRONT FACE
    /// FLIPPED (the mirror inverts handedness; the winding flip is
    /// the documented alternative to a viewport Y-flip).
    fn lit_pipeline(
        ctx: &VulkanContext,
        module: types::ShaderModule,
        layout: types::PipelineLayout,
        render_pass: types::RenderPass,
        what: &str,
        front_face: types::FrontFace,
    ) -> Result<types::Pipeline, RendererError> {
        // The create-infos are MANUAL (the L2b standing law + the §4b
        // extension — every count the same slice's len() its pointer
        // rides; the ash-source sweep verified every setter at
        // `ash-0.38.0+1.3.281/src/vk/definitions.rs`).
        let stages = [
            types::PipelineShaderStageCreateInfo {
                stage: types::ShaderStageFlags::VERTEX,
                module,
                p_name: c"vs_main".as_ptr(),
                ..Default::default()
            },
            types::PipelineShaderStageCreateInfo {
                stage: types::ShaderStageFlags::FRAGMENT,
                module,
                p_name: c"fs_main".as_ptr(),
                ..Default::default()
            },
        ];
        use crate::lit_mesh::LitVertex;
        let bindings = [types::VertexInputBindingDescription {
            binding: 0,
            stride: size_of::<LitVertex>() as u32,
            input_rate: types::VertexInputRate::VERTEX,
        }];
        let attributes = [
            types::VertexInputAttributeDescription {
                binding: 0,
                location: 0,
                format: types::Format::R32G32B32_SFLOAT,
                offset: 0,
            },
            types::VertexInputAttributeDescription {
                binding: 0,
                location: 1,
                format: types::Format::R32G32B32_SFLOAT,
                offset: 12,
            },
            types::VertexInputAttributeDescription {
                binding: 0,
                location: 2,
                format: types::Format::R32G32_SFLOAT,
                offset: std::mem::offset_of!(LitVertex, uv) as u32,
            },
        ];
        let inputs = types::PipelineVertexInputStateCreateInfo {
            vertex_binding_description_count: bindings.len() as u32,
            p_vertex_binding_descriptions: bindings.as_ptr(),
            vertex_attribute_description_count: attributes.len() as u32,
            p_vertex_attribute_descriptions: attributes.as_ptr(),
            ..Default::default()
        };
        let assembly = types::PipelineInputAssemblyStateCreateInfo {
            topology: types::PrimitiveTopology::TRIANGLE_LIST,
            ..Default::default()
        };
        // The era's COUNT-ONLY setters left the pointers null — the
        // scalar form reproduces the setter bytes exactly (the sky-era
        // precedent's own wording).
        let viewport_state = types::PipelineViewportStateCreateInfo {
            viewport_count: 1,
            scissor_count: 1,
            ..Default::default()
        };
        let rasterizer = types::PipelineRasterizationStateCreateInfo {
            polygon_mode: types::PolygonMode::FILL,
            cull_mode: types::CullModeFlags::BACK,
            front_face,
            line_width: 1.0,
            ..Default::default()
        };
        let multisampling = types::PipelineMultisampleStateCreateInfo {
            rasterization_samples: types::SampleCountFlags::TYPE_1,
            ..Default::default()
        };
        let depth = types::PipelineDepthStencilStateCreateInfo {
            depth_test_enable: types::TRUE,
            depth_write_enable: types::TRUE,
            depth_compare_op: types::CompareOp::LESS,
            ..Default::default()
        };
        let blend_attachments = [types::PipelineColorBlendAttachmentState {
            color_write_mask: types::ColorComponentFlags::RGBA,
            ..Default::default()
        }];
        let blend = types::PipelineColorBlendStateCreateInfo {
            attachment_count: blend_attachments.len() as u32,
            p_attachments: blend_attachments.as_ptr(),
            ..Default::default()
        };
        let dynamic_states = [types::DynamicState::VIEWPORT, types::DynamicState::SCISSOR];
        let dynamic_state = types::PipelineDynamicStateCreateInfo {
            dynamic_state_count: dynamic_states.len() as u32,
            p_dynamic_states: dynamic_states.as_ptr(),
            ..Default::default()
        };
        // The `..Default::default()` tail reproduces the era's
        // zero-fill (base_pipeline_handle/index included — the bytes
        // are the ash era's exactly).
        let info = types::GraphicsPipelineCreateInfo {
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
            render_pass,
            subpass: 0,
            ..Default::default()
        };
        // Interior seam (design §9): the context's pipeline_cache field
        // is ash-typed — the raw round-trip collapses at the context-
        // residue landing that owns the field type (the named edge the
        // L3b sky-era precedent carries). The creation rides our chain
        // (the wrapper carries the unsafe inside; the single requested
        // creation produces no valid handle on failure, so nothing
        // leaks; the created pipeline is the caller state's own);
        // seam 9's shape at the choke.
        let cache = types::PipelineCache::from_raw(ctx.pipeline_cache.as_raw());
        ctx.ffi_device()
            .create_graphics_pipelines(cache, &info)
            .map_err(|error| RendererError::vk(vk::Result::from_raw(error.as_raw()), what))
    }

    /// The ground re-draw pipeline: the lit vertex input, the
    /// ground_reflect fragment, NO culling (the re-draw's quad is
    /// the ground's own winding), depth COMPARE EQUAL with no
    /// write (the re-draw lands exactly on the ground's own depth;
    /// the buildings' nearer depths reject their pixels), and the
    /// fixed-function SRC_ALPHA / ONE_MINUS_SRC_ALPHA blend — the
    /// CPU composite `reflection·b + ground·(1−b)`.
    fn ground_pipeline(
        ctx: &VulkanContext,
        module: types::ShaderModule,
        layout: types::PipelineLayout,
        render_pass: types::RenderPass,
        what: &str,
    ) -> Result<types::Pipeline, RendererError> {
        // The create-infos are MANUAL (the L2b standing law + the §4b
        // extension — every count the same slice's len() its pointer
        // rides; the ash-source sweep's verdict).
        let stages = [
            types::PipelineShaderStageCreateInfo {
                stage: types::ShaderStageFlags::VERTEX,
                module,
                p_name: c"vs_main".as_ptr(),
                ..Default::default()
            },
            types::PipelineShaderStageCreateInfo {
                stage: types::ShaderStageFlags::FRAGMENT,
                module,
                p_name: c"fs_main".as_ptr(),
                ..Default::default()
            },
        ];
        use crate::lit_mesh::LitVertex;
        let bindings = [types::VertexInputBindingDescription {
            binding: 0,
            stride: size_of::<LitVertex>() as u32,
            input_rate: types::VertexInputRate::VERTEX,
        }];
        let attributes = [
            types::VertexInputAttributeDescription {
                binding: 0,
                location: 0,
                format: types::Format::R32G32B32_SFLOAT,
                offset: 0,
            },
            types::VertexInputAttributeDescription {
                binding: 0,
                location: 1,
                format: types::Format::R32G32B32_SFLOAT,
                offset: 12,
            },
            types::VertexInputAttributeDescription {
                binding: 0,
                location: 2,
                format: types::Format::R32G32_SFLOAT,
                offset: std::mem::offset_of!(LitVertex, uv) as u32,
            },
        ];
        let inputs = types::PipelineVertexInputStateCreateInfo {
            vertex_binding_description_count: bindings.len() as u32,
            p_vertex_binding_descriptions: bindings.as_ptr(),
            vertex_attribute_description_count: attributes.len() as u32,
            p_vertex_attribute_descriptions: attributes.as_ptr(),
            ..Default::default()
        };
        let assembly = types::PipelineInputAssemblyStateCreateInfo {
            topology: types::PrimitiveTopology::TRIANGLE_LIST,
            ..Default::default()
        };
        // The era's COUNT-ONLY setters left the pointers null — the
        // scalar form reproduces the setter bytes exactly (the sky-era
        // precedent's own wording).
        let viewport_state = types::PipelineViewportStateCreateInfo {
            viewport_count: 1,
            scissor_count: 1,
            ..Default::default()
        };
        let rasterizer = types::PipelineRasterizationStateCreateInfo {
            polygon_mode: types::PolygonMode::FILL,
            cull_mode: types::CullModeFlags::NONE,
            line_width: 1.0,
            ..Default::default()
        };
        let multisampling = types::PipelineMultisampleStateCreateInfo {
            rasterization_samples: types::SampleCountFlags::TYPE_1,
            ..Default::default()
        };
        let depth = types::PipelineDepthStencilStateCreateInfo {
            depth_test_enable: types::TRUE,
            depth_write_enable: 0,
            depth_compare_op: types::CompareOp::EQUAL,
            ..Default::default()
        };
        // THE COLOR WRITE MASK is not optional: the state's default
        // is ZERO (no components written — a legal, validation-
        // silent no-op pipeline; found on the first execution: the
        // re-draw recorded, rasterized, and wrote nothing). Every
        // pipeline in this module sets it explicitly; this one must
        // too.
        let blend_attachments = [types::PipelineColorBlendAttachmentState {
            blend_enable: types::TRUE,
            src_color_blend_factor: types::BlendFactor::SRC_ALPHA,
            dst_color_blend_factor: types::BlendFactor::ONE_MINUS_SRC_ALPHA,
            color_blend_op: types::BlendOp::ADD,
            src_alpha_blend_factor: types::BlendFactor::ONE,
            dst_alpha_blend_factor: types::BlendFactor::ZERO,
            alpha_blend_op: types::BlendOp::ADD,
            color_write_mask: types::ColorComponentFlags::RGBA,
        }];
        let blend = types::PipelineColorBlendStateCreateInfo {
            attachment_count: blend_attachments.len() as u32,
            p_attachments: blend_attachments.as_ptr(),
            ..Default::default()
        };
        let dynamic_states = [types::DynamicState::VIEWPORT, types::DynamicState::SCISSOR];
        let dynamic_state = types::PipelineDynamicStateCreateInfo {
            dynamic_state_count: dynamic_states.len() as u32,
            p_dynamic_states: dynamic_states.as_ptr(),
            ..Default::default()
        };
        // The `..Default::default()` tail reproduces the era's
        // zero-fill (base_pipeline_handle/index included — the bytes
        // are the ash era's exactly).
        let info = types::GraphicsPipelineCreateInfo {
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
            render_pass,
            subpass: 0,
            ..Default::default()
        };
        // The pipeline cache's raw round-trip is the L3b sky-era named
        // edge (the context-residue landlord owns the field type); the
        // creation rides our chain (the wrapper carries the unsafe
        // inside); seam 9's shape at the choke.
        let cache = types::PipelineCache::from_raw(ctx.pipeline_cache.as_raw());
        ctx.ffi_device()
            .create_graphics_pipelines(cache, &info)
            .map_err(|error| RendererError::vk(vk::Result::from_raw(error.as_raw()), what))
    }

    /// Builds (or rebuilds) the extent-bound target bundle — a
    /// no-op when the extent and view set match. The cache key is the extent
    /// plus the swapchain GENERATION (corrective finding 7): a
    /// retired chain's numerical view handle could recur after
    /// destruction (Vulkan permits handle reuse), but a generation
    /// never repeats, and a larger image count on the new chain
    /// forces a rebuild instead of indexing past the bundle's
    /// framebuffers.
    ///
    /// THE B14/R5 STALE-PATH CONTRACT: the coordinated stale release
    /// in `frame_prepare::ensure_extent_targets` — which runs before
    /// this with the same key — owns releasing a STALE bundle (both
    /// families' framebuffers must die before the shared depth
    /// images they view, so no family may release its own stale
    /// bundle unilaterally); a Some-but-stale bundle here is an
    /// internal ordering defect and fails visibly rather than
    /// risking the cross-family view lifetime.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ensure_targets(
        &mut self,
        ctx: &VulkanContext,
        extent: types::Extent2D,
        corner: &CornerResources,
        // HELD (post_draw's face — the LAST band's closer): the HDR
        // pass converts at this module's framebuffer/pipeline edges.
        hdr_pass: vk::RenderPass,
        swapchain_generation: u64,
        depth_format: types::Format,
        // HELD (post_draw's face): the shared-depth bundle is the
        // post state's ash-typed ownership record; the commit converts
        // at this named edge.
        shared_depth: &mut Option<super::post_draw::SharedDepthTargets>,
    ) -> Result<(), RendererError> {
        if let Some(targets) = &self.targets
            && targets.extent == (extent.width, extent.height)
            && targets.swapchain_generation == swapchain_generation
        {
            return Ok(());
        }
        if self.targets.is_some() {
            return Err(RendererError::Vulkan(
                "the reflection targets are stale past the coordinated extent release".into(),
            ));
        }
        self.targets = Some(ReflectionTargets::build(
            ctx,
            extent,
            corner,
            hdr_pass,
            swapchain_generation,
            self.reflected_layout,
            self.ground_layout,
            self.linear_sampler,
            self.params_buffer,
            self.params_stride,
            self.tail_stride,
            self.ripple_base,
            self.ripple_stride,
            depth_format,
            shared_depth,
        )?);
        Ok(())
    }

    /// The coordinated stale release's reflection half (B14/R5):
    /// release this state's extent-bound bundle when its key no
    /// longer matches — BEFORE the shared depth images (the
    /// framebuffers inside bind views of them). `frame_prepare`
    /// calls the post state's twin first, then this, then the shared
    /// bundle's own `release_if_stale`.
    pub(super) fn release_stale_targets(
        &mut self,
        ctx: &VulkanContext,
        extent: types::Extent2D,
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

    /// Writes this slot's MIRRORED FrameParams region (the
    /// reflection pass's own camera math: the mirrored
    /// view-projection and the mirrored eye, planar.rs's functions;
    /// the light unchanged — a directional light's reflection is
    /// the lit mirrored world) AND this slot's ripple region (the
    /// packed uniform from the camera description — the ground
    /// re-draw's binding 4 reads it; written every frame, before
    /// any GPU read, the construction-time zeroing's suspenders).
    ///
    /// # Safety
    /// `slot` must be owned (its fence wait passed).
    pub(super) unsafe fn write_frame(&self, slot: usize, camera: &WetCamera) {
        let mirrored = FrameParams::new(
            mirrored_view_projection(&camera.view_proj, self.ground_plane_y),
            mirrored_eye(camera.eye, self.ground_plane_y),
            camera.light,
        );
        let base = slot as u32 * self.params_stride;
        // SAFETY: the documented caller contract — this slot's
        // region is disjoint from every other live reader.
        unsafe {
            self.params_mapped
                .byte_add(base as usize)
                .cast::<FrameParams>()
                .write(mirrored);
        }
        // The ripple half: this slot's region in the same mapped
        // buffer, after the material tail (ripple_base), at the
        // ripple stride — the fixed-size Copy write, zero
        // allocation. The same slot-ownership proof as the
        // mirrored-params write above (the fence wait owns the
        // slot; the regions are disjoint per slot and from the
        // FrameParams regions and the material tail).
        let ripple_offset = self.ripple_base + slot as u32 * self.ripple_stride;
        // SAFETY: as above — this slot's ripple region, disjoint,
        // written after the fence wait.
        unsafe {
            self.params_mapped
                .byte_add(ripple_offset as usize)
                .cast::<[[f32; 4]; RIPPLE_UNIFORM_ROWS]>()
                .write(camera.ripple.rows);
        }
    }

    /// Records the mirrored-scene pass (BEFORE the scene pass): the
    /// HDR render pass over this slot's reflection target, drawing
    /// ONLY the building ranges (materials 1 and 2 — the mirrored
    /// buildings live below the plane; the ground would occlude
    /// its own reflection), through the winding-flipped lit
    /// pipeline with this slot's mirrored FrameParams. The render
    /// pass is the POST STATE'S HDR PASS (the frame flow passes it
    /// — the attachment descriptions are identical, so the
    /// reflection framebuffers bind it; the wet mode's documented
    /// dependency on the post state's existence, never its chain).
    ///
    /// R11 — the mirrored-camera culling and the indexed form, both
    /// ADDITIVE: `visible` is the MIRRORED camera's culling plan
    /// (computed independently from the true camera's — the mirror
    /// sees a different half-space); `None` — the flat default —
    /// draws each reflected role whole, byte-identical. A plan draws
    /// each role's INTERSECTION with the surviving spans (a role
    /// the mirror cannot see draws nothing). An indexed scene binds
    /// its index buffer and issues `cmd_draw_indexed`.
    ///
    /// # Safety
    /// `cmd` must be recording, before the scene pass; `slot`'s
    /// mirrored params were written after the slot's fence wait;
    /// the targets match the live extent and were built against
    /// this same pass object.
    // The recording plumbing's flat parameter list (the render_frame
    // precedent: the context, target, pass object, slot, extent, and
    // clear color are exactly what the record step holds).
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn record_reflection_pass(
        &self,
        ctx: &VulkanContext,
        corner: &CornerResources,
        cmd: types::CommandBuffer,
        // HELD (post_draw's face — the LAST band's closer): the HDR
        // pass converts at this named begin-info edge.
        hdr_pass: vk::RenderPass,
        slot: usize,
        extent: types::Extent2D,
        clear_color: [f32; 4],
        reflected: &[crate::scene_description::GroundRole],
        visible: Option<&crate::scene_culling::SurvivingRanges<'_>>,
    ) {
        let targets = self
            .targets
            .as_ref()
            .expect("the frame flow ensures the targets before recording");
        let clear = [
            types::ClearValue {
                color: types::ClearColorValue {
                    float32: clear_color,
                },
            },
            types::ClearValue {
                depth_stencil: types::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            },
        ];
        let scissor = types::Rect2D {
            extent,
            offset: types::Offset2D { x: 0, y: 0 },
        };
        let viewport = types::Viewport {
            x: 0.0,
            y: 0.0,
            width: extent.width as f32,
            height: extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let slots = FRAMES_IN_FLIGHT as usize;
        let (vertices, draws) = corner.mesh();
        // HELD (post_draw's face): the HDR pass converts at this named
        // begin-info edge (value-identical raw seam).
        let hdr_pass = types::RenderPass::from_raw(hdr_pass.as_raw());
        // The begin-info is MANUAL (the L2b law — the clear count is
        // the same slice's len() its pointer rides). ZERO-PER-FRAME-
        // ALLOCATION: every construction below is a stack local (the
        // Copy handle moves allocate nothing — the era's bytes, the
        // era's allocation posture; the L3l CI lesson's own law).
        ctx.ffi_device().cmd_begin_render_pass(
            cmd,
            &types::RenderPassBeginInfo {
                render_pass: hdr_pass,
                framebuffer: targets.framebuffers[slot],
                render_area: scissor,
                clear_value_count: clear.len() as u32,
                p_clear_values: clear.as_ptr(),
                ..Default::default()
            },
            types::SubpassContents::INLINE,
        );
        ctx.ffi_device().cmd_set_viewport(cmd, 0, &[viewport]);
        ctx.ffi_device().cmd_set_scissor(cmd, 0, &[scissor]);
        ctx.ffi_device().cmd_bind_pipeline(
            cmd,
            types::PipelineBindPoint::GRAPHICS,
            self.lit_reflected,
        );
        // L3c-6 COLLAPSED here: the corner's ffi vertex/index handles
        // are same-typed handoffs (the era's round-trips DELETED).
        ctx.ffi_device()
            .cmd_bind_vertex_buffers(cmd, 0, &[vertices], &[0]);
        // R11: an indexed scene fetches through its index buffer (the
        // roles' spans or their surviving intersections — the same
        // winding-flipped TRIANGLE_LIST pipeline).
        if let Some((index_buffer, index_type)) = corner.index_binding() {
            ctx.ffi_device()
                .cmd_bind_index_buffer(cmd, index_buffer, 0, index_type);
        }
        // The building ranges only (the masses the mirror reflects —
        // the ground is the mirror's glass, never drawn). R4: the
        // material comes from the role's REFERENCED PRIMITIVE — the
        // admitted primitive whose stream range owns the reflected
        // role's geometry (`owning_material` below) — never the role
        // array's position ALONE. The admission's reflected-range/
        // primitive agreement (scene_description.rs) guarantees the
        // resolution lands on the referenced primitive on every
        // admitted description — the sets are laid out per MATERIAL
        // (0-based: material·slots + slot), so the building material N
        // binds its OWN set (the first version handed the buildings
        // the ground's asphalt texture — the mirror rendered dark
        // asphalt walls); this resolution is the recorder's half of
        // the same contract, so a range the admission did not check
        // renders with its OWN material instead of silently sampling
        // another's albedo (the audit's swapped-pairs defect). An
        // empty role at a position no non-empty primitive contains
        // falls back to the REFERENCED primitive (the range draws
        // zero vertices; no set is observed).
        for (position, role) in reflected.iter().enumerate() {
            let material = owning_material(draws, &role.range).unwrap_or(role.primitive);
            debug_assert_eq!(
                material, role.primitive,
                "the admitted reflected role {position} ({:?}) disagrees with its \
                     referenced primitive — the admission's range/primitive agreement \
                     was bypassed",
                role.range
            );
            let set = targets.reflected_sets[material as usize * slots + slot];
            ctx.ffi_device().cmd_bind_descriptor_sets(
                cmd,
                types::PipelineBindPoint::GRAPHICS,
                self.reflected_pipeline_layout,
                0,
                &[set],
                &[slot as u32 * self.params_stride],
            );
            // R11 — the MIRRORED camera's culling, additive: no plan
            // draws the role whole (the landed draw, byte-identical);
            // a plan draws the role's intersections with the surviving
            // spans (a mass the mirrored camera cannot see draws
            // nothing — the spans are ordered and disjoint, so the
            // intersections are exact and allocation-free).
            let surviving: &[Range<u32>] = match visible {
                Some(plan) => plan.merged,
                None => std::slice::from_ref(&role.range),
            };
            for span in surviving {
                let start = role.range.start.max(span.start);
                let end = role.range.end.min(span.end);
                let count = end.saturating_sub(start);
                if count == 0 {
                    continue;
                }
                // CA-15 (F15): the role's boundaries are validated
                // triangle-list boundary pairs (the admission's
                // ground-role checks) and the planner's spans preserve
                // the alignment — this draw assembles exactly the
                // primitives the lit pass drew over the same stream.
                if corner.index_binding().is_some() {
                    ctx.ffi_device()
                        .cmd_draw_indexed(cmd, count, 1, start, 0, 0);
                } else {
                    ctx.ffi_device().cmd_draw(cmd, count, 1, start, 0);
                }
            }
        }
        ctx.ffi_device().cmd_end_render_pass(cmd);
    }

    /// The barrier ordering the reflection pass's writes before the
    /// ground re-draw's fragment reads (the shadow-map readback's
    /// pattern — the pass's final SHADER_READ transition plus the
    /// execution dependency). The mirrored-scene pass's own outgoing
    /// dependency (finding 9) provides the producer-side scope for
    /// the final transition, making the barrier belt-and-suspenders.
    ///
    /// THE B14/R5 DEPTH-PAIR WAW (the aliasing's synchronization):
    /// when `shared_depth_image` is Some — exactly the frames whose
    /// scene pass is the HDR one (wet AND post; the frame flow passes
    /// the shared image only there) — the scene pass that follows
    /// clears and writes the SAME depth image the reflection pass
    /// just wrote, and the pass object's own in-dependency carries an
    /// EMPTY src access mask (finding 9's form), so the WAW's
    /// availability needs this explicit scope: the reflection pass's
    /// depth writes (EARLY and LATE fragment tests) made available
    /// and visible before the scene pass's depth clear and writes.
    /// This is the ONLY new synchronization the aliasing introduces
    /// — one extra barrier call on wet+post frames, ordering passes
    /// the render-pass sequence already orders.
    ///
    /// # Safety
    /// `cmd` must be recording, between the reflection pass and the
    /// scene pass; `slot` is this frame's slot; `shared_depth_image`
    /// is Some only when this frame's scene pass binds the shared
    /// depth image (the HDR scene pass) and is that slot's image
    /// handle from the live shared bundle.
    pub(super) unsafe fn record_read_barrier(
        &self,
        ctx: &VulkanContext,
        cmd: types::CommandBuffer,
        slot: usize,
        // HELD (post_draw's face): the shared-depth image is the post
        // state's ash handle — it converts at this named barrier edge.
        shared_depth_image: Option<vk::Image>,
    ) {
        let targets = self
            .targets
            .as_ref()
            .expect("the frame flow ensures the targets before recording");
        // The barriers are MANUAL (the L2b standing law — the
        // subresource range is a plain struct; no count rides it; the
        // era's builder setters are plain assignments, verified at
        // the ash-source sweep). Stack locals — zero per-frame
        // allocation (the L3l law).
        let to_read = types::ImageMemoryBarrier {
            old_layout: types::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            new_layout: types::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            image: targets.color_images[slot],
            subresource_range: types::ImageSubresourceRange {
                aspect_mask: types::ImageAspectFlags::COLOR,
                level_count: 1,
                layer_count: 1,
                ..Default::default()
            },
            src_access_mask: types::AccessFlags::COLOR_ATTACHMENT_WRITE,
            dst_access_mask: types::AccessFlags::SHADER_READ,
            src_queue_family_index: types::QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: types::QUEUE_FAMILY_IGNORED,
            ..Default::default()
        };
        // The barrier orders this frame's reflection-pass writes
        // (already transitioned to SHADER_READ by the pass) before the
        // ground re-draw's fragment reads inside the scene pass that
        // follows (the wrapper carries the unsafe inside).
        ctx.ffi_device().cmd_pipeline_barrier(
            cmd,
            types::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            types::PipelineStageFlags::FRAGMENT_SHADER,
            types::DependencyFlags::empty(),
            &[],
            &[],
            &[to_read],
        );
        if let Some(image) = shared_depth_image {
            // HELD (post_draw's face): the shared-depth image converts
            // at this named barrier edge (value-identical raw seam).
            let image = types::Image::from_raw(image.as_raw());
            let depth_waw = types::ImageMemoryBarrier {
                old_layout: types::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                new_layout: types::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                image,
                subresource_range: types::ImageSubresourceRange {
                    aspect_mask: targets.depth_aspect,
                    level_count: 1,
                    layer_count: 1,
                    ..Default::default()
                },
                src_access_mask: types::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
                dst_access_mask: types::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
                src_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                dst_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                ..Default::default()
            };
            // The reflection pass above wrote this slot's shared depth
            // image (its framebuffer binds a view of it); the scene
            // pass that follows clears and writes the same image (its
            // framebuffer binds its own view). The barrier makes the
            // reflection pass's depth writes available and visible
            // before the scene pass's — the WAW the shared image
            // introduces; both stages cover the depth writes (the
            // tests at EARLY, the shader-side writes at LATE) and the
            // scene pass's clear (ordered at EARLY by its own
            // in-dependency, which chains after this barrier's dst
            // scope).
            ctx.ffi_device().cmd_pipeline_barrier(
                cmd,
                types::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                    | types::PipelineStageFlags::LATE_FRAGMENT_TESTS,
                types::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                    | types::PipelineStageFlags::LATE_FRAGMENT_TESTS,
                types::DependencyFlags::empty(),
                &[],
                &[],
                &[depth_waw],
            );
        }
    }

    /// Records the ground re-draw — INSIDE the scene pass (the main
    /// pass or the HDR pass, selected by `in_hdr`), after the mesh
    /// draws: the ground quad re-rasterized (EQUAL depth, no
    /// write) with the reflection sampled at the same screen
    /// position and the Schlick blend on the alpha stage. Uses the
    /// CORNER's own FrameParams regions (the TRUE view-projection
    /// and eye — the ground draws at its true position).
    ///
    /// R11, additive: the receiver is OPTIONAL (`None` on a dry
    /// scene — no receiver role, the re-draw records nothing), and
    /// an indexed scene issues its receiver draw through the bound
    /// index buffer (the SAME stream positions — the EQUAL-depth
    /// property holds through either fetch path: the same
    /// primitives, the same depths). The receiver is deliberately
    /// NEVER culled: it is the composite's target (one quad — the
    /// audit's own small-object note), and a receiver the true
    /// camera cannot see rasterizes nothing regardless.
    ///
    /// # Safety
    /// `cmd` must be recording INSIDE the scene pass, after the
    /// corner mesh draws; `slot`'s corner FrameParams region holds
    /// this frame's true values (the frame flow's write); the
    /// reflection barrier was recorded before the scene pass.
    pub(super) unsafe fn record_ground_redraw(
        &self,
        ctx: &VulkanContext,
        corner: &CornerResources,
        cmd: types::CommandBuffer,
        slot: usize,
        in_hdr: bool,
        receiver: Option<Range<u32>>,
    ) {
        let Some(receiver) = receiver else {
            return;
        };
        let targets = self
            .targets
            .as_ref()
            .expect("the frame flow ensures the targets before recording");
        let pipeline = if in_hdr {
            self.ground_hdr
        } else {
            self.ground_main
        };
        let (vertices, _) = corner.mesh();
        // The pipeline matches the recording render pass (the frame
        // flow selects it); the set binds this slot's reflection view
        // and the corner's own frame region (the TRUE camera — the
        // ground's own draw); the EQUAL depth lands exactly on the
        // ground's own depth (the same view-projection, the same
        // vertices). The TWO dynamic offsets apply to the set's
        // dynamic bindings in ascending binding order — binding 3
        // (the corner's frame buffer, base offset 0, so slot x
        // frame_stride) then binding 4 (this state's ripple region,
        // base offset ripple_base already in the descriptor write, so
        // slot x ripple_stride — the effective offset is ripple_base +
        // slot x stride, inside the buffer's sized span).
        // ZERO-PER-FRAME-ALLOCATION: every value is a Copy stack local
        // (the L3l law).
        ctx.ffi_device()
            .cmd_bind_pipeline(cmd, types::PipelineBindPoint::GRAPHICS, pipeline);
        ctx.ffi_device().cmd_bind_descriptor_sets(
            cmd,
            types::PipelineBindPoint::GRAPHICS,
            self.ground_pipeline_layout,
            0,
            &[targets.ground_sets[slot]],
            &[
                slot as u32 * corner.frame_stride(),
                slot as u32 * self.ripple_stride,
            ],
        );
        // L3c-6 COLLAPSED here: the corner's ffi handles are
        // same-typed handoffs (the era's round-trips DELETED).
        ctx.ffi_device()
            .cmd_bind_vertex_buffers(cmd, 0, &[vertices], &[0]);
        // R11: an indexed scene's receiver draw fetches through the
        // bound index buffer (the same stream positions).
        if let Some((index_buffer, index_type)) = corner.index_binding() {
            ctx.ffi_device()
                .cmd_bind_index_buffer(cmd, index_buffer, 0, index_type);
        }
        // CA-15 (F15): the receiver is a validated triangle-list
        // boundary pair (the admission's ground-role check) — the
        // EQUAL-depth re-draw rasterizes exactly the primitives the
        // lit pass drew over the same stream, so the depth equality
        // the receiver relies on holds.
        if corner.index_binding().is_some() {
            ctx.ffi_device().cmd_draw_indexed(
                cmd,
                receiver.end - receiver.start,
                1,
                receiver.start,
                0,
                0,
            );
        } else {
            ctx.ffi_device()
                .cmd_draw(cmd, receiver.end - receiver.start, 1, receiver.start, 0);
        }
    }

    pub(super) fn destroy(mut self, ctx: &VulkanContext) {
        self.release(ctx);
    }

    /// Releases every handle exactly once; valid for both the
    /// fully-built and the partial state.
    fn release(&mut self, ctx: &VulkanContext) {
        // Owned by this state; destroyed only while the device is idle
        // (replacement waits; teardown waits), after the pipelines
        // that reference these objects. The wrappers carry the unsafe
        // inside; the target-helper drains keep their own block (the
        // helpers are unsafe fns).
        if let Some(mut targets) = self.targets.take() {
            targets.release(ctx);
        }
        if !self.params_mapped.is_null() {
            ctx.ffi_device().unmap_memory(self.params_memory);
            self.params_mapped = core::ptr::null_mut();
        }
        ctx.ffi_device().destroy_buffer(self.params_buffer);
        ctx.ffi_device().free_memory(self.params_memory);
        ctx.ffi_device().destroy_sampler(self.linear_sampler);
        ctx.ffi_device().destroy_pipeline(self.ground_main);
        ctx.ffi_device().destroy_pipeline(self.ground_hdr);
        ctx.ffi_device().destroy_pipeline(self.lit_reflected);
        ctx.ffi_device()
            .destroy_pipeline_layout(self.ground_pipeline_layout);
        ctx.ffi_device()
            .destroy_descriptor_set_layout(self.ground_layout);
        ctx.ffi_device()
            .destroy_pipeline_layout(self.reflected_pipeline_layout);
        ctx.ffi_device()
            .destroy_descriptor_set_layout(self.reflected_layout);
    }
}

impl ReflectionTargets {
    #[allow(clippy::too_many_arguments)]
    fn build(
        ctx: &VulkanContext,
        extent: types::Extent2D,
        corner: &CornerResources,
        // HELD (post_draw's face): the HDR pass converts at the
        // framebuffer helper edge.
        hdr_pass: vk::RenderPass,
        swapchain_generation: u64,
        reflected_layout: types::DescriptorSetLayout,
        ground_layout: types::DescriptorSetLayout,
        linear_sampler: types::Sampler,
        params_buffer: types::Buffer,
        params_stride: u32,
        tail_stride: u32,
        ripple_base: u32,
        ripple_stride: u32,
        depth_format: types::Format,
        shared_depth: &mut Option<super::post_draw::SharedDepthTargets>,
    ) -> Result<ReflectionTargets, RendererError> {
        // The depth-format/aspect cross the held context/post faces
        // once here (value-identical raw seams); the state holds the
        // ffi transcription.
        let depth_aspect = types::ImageAspectFlags::from_raw(
            super::depth_aspect(vk::Format::from_raw(depth_format.as_raw())).as_raw(),
        );
        let mut partial = ReflectionTargets {
            extent: (extent.width, extent.height),
            swapchain_generation,
            color_images: Vec::new(),
            color_memories: Vec::new(),
            color_views: Vec::new(),
            depth_images: Vec::new(),
            depth_memories: Vec::new(),
            depth_views: Vec::new(),
            depth_aspect,
            framebuffers: Vec::new(),
            reflected_pool: types::DescriptorPool::null(),
            reflected_sets: Vec::new(),
            ground_pool: types::DescriptorPool::null(),
            ground_sets: [types::DescriptorSet::null(); 2],
        };
        if let Err(error) = partial.build_targets(
            ctx,
            extent,
            corner,
            hdr_pass,
            reflected_layout,
            ground_layout,
            linear_sampler,
            params_buffer,
            params_stride,
            tail_stride,
            ripple_base,
            ripple_stride,
            swapchain_generation,
            depth_format,
            shared_depth,
        ) {
            partial.release(ctx);
            return Err(error);
        }
        // THE B14/R5 COMMIT (the depth pair's creating arm — the
        // wet-first order): every fallible step succeeded, so the
        // depth images and memories this build registered become the
        // SHARED bundle (this family's framebuffers above bound its
        // own views of them; the post chain's next build creates its
        // views over them). The vectors empty here, making this
        // bundle's release a no-op for them; the fault path above
        // already released whatever existed.
        if !partial.depth_images.is_empty() {
            // HELD (post_draw's face): the shared-depth bundle's
            // constructor takes ash vectors — the owning state's
            // currency converts at this named ownership edge (the
            // build-time allocation the era's Vec move did not need;
            // the record path is untouched — the zero-allocation law
            // is per-frame, the L3l law).
            let images = std::mem::take(&mut partial.depth_images)
                .into_iter()
                .map(|image| vk::Image::from_raw(image.as_raw()))
                .collect();
            let memories = std::mem::take(&mut partial.depth_memories)
                .into_iter()
                .map(|memory| vk::DeviceMemory::from_raw(memory.as_raw()))
                .collect();
            let shared = super::post_draw::SharedDepthTargets::new(
                (extent.width, extent.height),
                swapchain_generation,
                images,
                memories,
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
        extent: types::Extent2D,
        corner: &CornerResources,
        // HELD (post_draw's face): the HDR pass converts at the
        // framebuffer helper edge.
        hdr_pass: vk::RenderPass,
        reflected_layout: types::DescriptorSetLayout,
        ground_layout: types::DescriptorSetLayout,
        linear_sampler: types::Sampler,
        params_buffer: types::Buffer,
        params_stride: u32,
        tail_stride: u32,
        ripple_base: u32,
        ripple_stride: u32,
        swapchain_generation: u64,
        depth_format: types::Format,
        shared_depth: &Option<super::post_draw::SharedDepthTargets>,
    ) -> Result<(), RendererError> {
        let slots = FRAMES_IN_FLIGHT as usize;
        // The depth-format/aspect cross the held context/post faces
        // once here (value-identical raw seams); everything the module
        // owns is the ffi transcription.
        let depth_format_vk = vk::Format::from_raw(depth_format.as_raw());
        let depth_aspect_vk = super::depth_aspect(depth_format_vk);
        let depth_aspect = types::ImageAspectFlags::from_raw(depth_aspect_vk.as_raw());
        // The shared-depth view helper (post_draw's held face) writes
        // an ash vector — one reusable scratch slot, converted into
        // this bundle's ffi vector immediately (the build-time seam;
        // no per-frame path).
        let mut shared_view_scratch: Vec<vk::ImageView> = Vec::with_capacity(1);

        // --- the per-slot reflection targets (RGBA16F color + the
        // renderer's depth format — the HDR pass's attachments).
        //
        // The create_image closure takes an explicit aspect mask so it
        // can handle depth formats correctly (corrective finding 4).
        // It pushes each handle immediately after successful creation
        // to the partial bundle's vectors (corrective finding 8:
        // immediate registration to avoid leaks on partial failure).
        //
        // The diagnostic fault-injection seam (corrective findings 3+8)
        // checks before each fallible step. On the first matching fault,
        // returns RendererError::InjectedFault instead of proceeding.
        // The create-infos here stay the era's ash builders because the
        // context's target-helper family HOLDS its vk info faces (the
        // L3h-7 bastion record — the counters ride those helpers; the
        // era's constructions ride byte-for-byte at the seam, the
        // handles convert at the registration/drain edges). The device
        // calls themselves ride our chain.
        let create_image = |format: types::Format,
                            usage: types::ImageUsageFlags,
                            aspect: types::ImageAspectFlags,
                            images: &mut Vec<types::Image>,
                            memories: &mut Vec<types::DeviceMemory>,
                            views: &mut Vec<types::ImageView>,
                            what: &str|
         -> Result<(), RendererError> {
            let image_info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(vk::Format::from_raw(format.as_raw()))
                .extent(vk::Extent3D {
                    width: extent.width,
                    height: extent.height,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::from_raw(usage.as_raw()))
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            // Fault check before image creation (site: Wet, stage: Image)
            ctx.check_target_fault(TargetFaultSite::Wet, TargetFaultStage::Image)?;
            // SAFETY: fresh object; push it to the partial bundle's
            // image vector immediately so release() can free it on error.
            let image = unsafe { ctx.create_target_image(&image_info, what) }?;
            let image = types::Image::from_raw(image.as_raw());
            images.push(image);
            // The image was just created and pushed (the immediate-
            // registration discipline); the requirements query is a
            // plain copy through our chain.
            let requirements = ctx.ffi_device().get_image_memory_requirements(image);
            // Fault check before memory type lookup (site: Wet, stage: MemoryLookup)
            ctx.check_target_fault(TargetFaultSite::Wet, TargetFaultStage::MemoryLookup)?;
            // L3g seam COLLAPSED here: resources.rs's `find_memory_type`
            // is migrated — the flags are the same-typed constant now.
            let memory_index = find_memory_type(
                ctx,
                requirements.memory_type_bits,
                types::MemoryPropertyFlags::DEVICE_LOCAL,
            )
            .ok_or_else(|| RendererError::NoDevice("no DEVICE_LOCAL memory".into()))?;
            let memory_info = vk::MemoryAllocateInfo::default()
                .allocation_size(requirements.size)
                .memory_type_index(memory_index);
            // Fault check before memory allocation (site: Wet, stage: Memory)
            ctx.check_target_fault(TargetFaultSite::Wet, TargetFaultStage::Memory)?;
            // SAFETY: push the memory immediately after allocation
            // (it's bound to the image we just pushed).
            let memory = unsafe { ctx.allocate_target_memory(&memory_info, what) }?;
            let memory = types::DeviceMemory::from_raw(memory.as_raw());
            memories.push(memory);
            // Fault check before memory binding (site: Wet, stage: Bind)
            ctx.check_target_fault(TargetFaultSite::Wet, TargetFaultStage::Bind)?;
            // The image and memory are the partial bundle's own fresh
            // pair (both pushed above, index-aligned), each never bound
            // before (Vulkan allows exactly one binding), sized by the
            // requirements the same pair produced. The bind rides our
            // chain; seam 9's shape at the choke.
            ctx.ffi_device()
                .bind_image_memory(image, memory, 0)
                .map_err(|error| RendererError::vk(vk::Result::from_raw(error.as_raw()), what))?;
            let subresource = vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::from_raw(aspect.as_raw()),
                level_count: 1,
                layer_count: 1,
                ..Default::default()
            };
            let view_info = vk::ImageViewCreateInfo::default()
                .image(vk::Image::from_raw(image.as_raw()))
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(vk::Format::from_raw(format.as_raw()))
                .subresource_range(subresource);
            // Fault check before view creation (site: Wet, stage: View)
            ctx.check_target_fault(TargetFaultSite::Wet, TargetFaultStage::View)?;
            // SAFETY: push the view immediately after creation.
            let view = unsafe { ctx.create_target_image_view(&view_info, what) }?;
            views.push(types::ImageView::from_raw(view.as_raw()));
            Ok(())
        };
        let color_usage =
            types::ImageUsageFlags::COLOR_ATTACHMENT | types::ImageUsageFlags::SAMPLED;
        // THE B14/R5 DEPTH PAIR (the shared images): when the shared
        // bundle already matches this extent and generation (the
        // POST-FIRST order — the post chain's build created the
        // images), this family creates only its OWN views over them
        // (the reuse arm — the views are this bundle's own, released
        // with it; the framebuffers below bind them); otherwise (the
        // WET-FIRST order, or the first build after the coordinated
        // stale release of a recreation) this build creates the
        // images + memories into its own partial — the
        // fault-injection registration — which the build's COMMIT
        // moves into the shared bundle.
        let shared_matches = shared_depth.as_ref().is_some_and(|shared| {
            shared.matches((extent.width, extent.height), swapchain_generation)
        });
        for slot in 0..slots {
            // Color images: aspect is COLOR.
            create_image(
                REFLECTION_FORMAT,
                color_usage,
                types::ImageAspectFlags::COLOR,
                &mut self.color_images,
                &mut self.color_memories,
                &mut self.color_views,
                "reflection color image",
            )?;
            // The HDR depth attachment's format is the renderer's
            // negotiated depth format (corrective finding 4), passed
            // as `depth_format`.
            if let Some(shared) = shared_depth.as_ref()
                && shared_matches
            {
                // HELD (post_draw's face): the shared-depth view
                // helper takes ash handles — the values convert at
                // this named edge, the view converts back immediately
                // (the shared bundle outlives this bundle — the
                // release order; the view is registered to this
                // partial immediately).
                shared_view_scratch.clear();
                super::post_draw::create_shared_depth_view(
                    ctx,
                    TargetFaultSite::Wet,
                    shared.images()[slot],
                    depth_format_vk,
                    &mut shared_view_scratch,
                    "reflection depth view (shared image)",
                )?;
                debug_assert_eq!(shared_view_scratch.len(), 1);
                self.depth_views
                    .push(types::ImageView::from_raw(shared_view_scratch[0].as_raw()));
            } else {
                create_image(
                    depth_format,
                    types::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
                    depth_aspect,
                    &mut self.depth_images,
                    &mut self.depth_memories,
                    &mut self.depth_views,
                    "reflection depth image",
                )?;
            }
        }
        for slot in 0..slots {
            // The target-helper family's vk info face (the L3h-7
            // bastion — the era's builder rides byte-for-byte); the
            // returned framebuffer converts at the registration edge.
            let attachments = [
                vk::ImageView::from_raw(self.color_views[slot].as_raw()),
                vk::ImageView::from_raw(self.depth_views[slot].as_raw()),
            ];
            let info = vk::FramebufferCreateInfo::default()
                .render_pass(hdr_pass)
                .attachments(&attachments)
                .width(extent.width)
                .height(extent.height)
                .layers(1);
            // Fault check before framebuffer creation (site: Wet, stage: Framebuffer)
            ctx.check_target_fault(TargetFaultSite::Wet, TargetFaultStage::Framebuffer)?;
            // SAFETY: fresh object; the partial state owns it.
            let framebuffer =
                unsafe { ctx.create_target_framebuffer(&info, "reflection framebuffer") }?;
            self.framebuffers
                .push(types::Framebuffer::from_raw(framebuffer.as_raw()));
        }

        // --- the reflected lit pipeline's sets: material × slot
        // (binding 0 = the corner's own albedo + repeat sampler,
        // binding 2 = this state's mirrored-params regions, binding
        // 3 = the material tail — the shadow state's set shape).
        // R4: the family's count is the ADMITTED material count ×
        // slots — scene data, not the corner-era compiled six (the
        // legacy attach boundary admits three materials, so the
        // pool and set counts are identical to the fixed array's).
        let material_count = corner.materials().len();
        let set_count = material_count * slots;
        let combined = types::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let dynamic = types::DescriptorType::UNIFORM_BUFFER_DYNAMIC;
        let uniform = types::DescriptorType::UNIFORM_BUFFER;
        let reflected_sizes = [combined, dynamic, uniform].map(|ty| types::DescriptorPoolSize {
            ty,
            descriptor_count: set_count as u32,
        });
        // SAFETY: fresh pool; the sets reference the corner's
        // textures and this state's buffer, which share or outlive
        // this bundle's lifetime.
        let (reflected_pool, reflected_sets) =
            alloc_sets_sized(ctx, reflected_layout, &reflected_sizes, set_count)?;
        self.reflected_pool = reflected_pool;
        self.reflected_sets = reflected_sets;
        for material in 0..material_count {
            // L3c-6 COLLAPSED here: the albedo view is a same-typed
            // handoff (the era's round-trip DELETED).
            let view = corner
                .albedo_view(material as u32)
                .ok_or_else(|| RendererError::Vulkan("corner material out of table".into()))?;
            let tail_offset =
                slots as u64 * u64::from(params_stride) + material as u64 * u64::from(tail_stride);
            for slot in 0..slots {
                let set = self.reflected_sets[material * slots + slot];
                let image = [types::DescriptorImageInfo {
                    image_view: view,
                    image_layout: types::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    ..Default::default()
                }];
                let frame = [types::DescriptorBufferInfo {
                    buffer: params_buffer,
                    range: size_of::<FrameParams>() as u64,
                    ..Default::default()
                }];
                let material_params = [types::DescriptorBufferInfo {
                    buffer: params_buffer,
                    offset: tail_offset,
                    range: 16,
                }];
                // The count/pointer-pair law at every write: each
                // descriptor_count IS the same slice's len() its
                // pointer rides (the era's builders derived them —
                // the §4b extension included).
                let writes = [
                    types::WriteDescriptorSet {
                        dst_set: set,
                        dst_binding: 0,
                        descriptor_type: combined,
                        descriptor_count: image.len() as u32,
                        p_image_info: image.as_ptr(),
                        ..Default::default()
                    },
                    types::WriteDescriptorSet {
                        dst_set: set,
                        dst_binding: 2,
                        descriptor_type: dynamic,
                        descriptor_count: frame.len() as u32,
                        p_buffer_info: frame.as_ptr(),
                        ..Default::default()
                    },
                    types::WriteDescriptorSet {
                        dst_set: set,
                        dst_binding: 3,
                        descriptor_type: uniform,
                        descriptor_count: material_params.len() as u32,
                        p_buffer_info: material_params.as_ptr(),
                        ..Default::default()
                    },
                ];
                // Fresh set from a live pool; every referenced object
                // shares or outlives this bundle. The update rides our
                // chain (the wrapper carries the unsafe inside).
                ctx.ffi_device().update_descriptor_sets(&writes, &[]);
            }
        }
        // --- the ground re-draw's per-slot sets: the reflection
        // view, the linear sampler, THE CORNER's own frame buffer
        // (the TRUE camera — the ground's own draw reads it), and
        // THIS state's ripple regions at binding 4 (the same buffer
        // the mirrored FrameParams live in — no new Vulkan object).
        let sampled = types::DescriptorType::SAMPLED_IMAGE;
        let ground_sizes = [
            types::DescriptorPoolSize {
                ty: sampled,
                descriptor_count: 2,
            },
            types::DescriptorPoolSize {
                ty: types::DescriptorType::SAMPLER,
                descriptor_count: 2,
            },
            types::DescriptorPoolSize {
                ty: dynamic,
                // Two dynamic bindings per set now (3 = the corner
                // frame, 4 = the ripple field) x 2 slots.
                descriptor_count: 4,
            },
        ];
        // Fresh pool; the sets reference the corner's textures and
        // this state's buffer, which share or outlive this bundle's
        // lifetime.
        let (ground_pool, ground_sets) = alloc_sets::<2>(ctx, ground_layout, &ground_sizes, 2)?;
        self.ground_pool = ground_pool;
        for (slot, &color_view) in self.color_views.iter().enumerate() {
            let image = [types::DescriptorImageInfo {
                image_view: color_view,
                image_layout: types::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                ..Default::default()
            }];
            let sampler_info = [types::DescriptorImageInfo {
                sampler: linear_sampler,
                ..Default::default()
            }];
            // L3c-6 COLLAPSED here: the corner's frame buffer is a
            // same-typed handoff (the era's round-trip DELETED).
            let buffer = [types::DescriptorBufferInfo {
                buffer: corner.frame_buffer(),
                range: size_of::<FrameParams>() as u64,
                ..Default::default()
            }];
            // The ripple region's base write: binding 4 points at
            // THIS state's params buffer at ripple_base (the
            // per-frame dynamic offset adds slot x ripple_stride —
            // binding 3's base offset is 0, this one's is
            // ripple_base, both in their own writes). The stride
            // contract the record-time dynamic offset and the
            // construction-time zeroing both rely on: at least the
            // packed uniform's size, a multiple of 16 (the align
            // discipline's power-of-two align over the 560-byte
            // block — 35 rows, the A19 bound row included).
            debug_assert!(ripple_stride >= (RIPPLE_UNIFORM_ROWS * 16) as u32);
            debug_assert!(ripple_stride.is_multiple_of(16));
            let ripple = [types::DescriptorBufferInfo {
                buffer: params_buffer,
                offset: u64::from(ripple_base),
                range: (RIPPLE_UNIFORM_ROWS * 16) as u64,
            }];
            // The count/pointer-pair law at every write (the era's
            // builders derived the counts — the §4b extension
            // included).
            let writes = [
                types::WriteDescriptorSet {
                    dst_set: ground_sets[slot],
                    dst_binding: 0,
                    descriptor_type: sampled,
                    descriptor_count: image.len() as u32,
                    p_image_info: image.as_ptr(),
                    ..Default::default()
                },
                types::WriteDescriptorSet {
                    dst_set: ground_sets[slot],
                    dst_binding: 2,
                    descriptor_type: types::DescriptorType::SAMPLER,
                    descriptor_count: sampler_info.len() as u32,
                    p_image_info: sampler_info.as_ptr(),
                    ..Default::default()
                },
                types::WriteDescriptorSet {
                    dst_set: ground_sets[slot],
                    dst_binding: 3,
                    descriptor_type: dynamic,
                    descriptor_count: buffer.len() as u32,
                    p_buffer_info: buffer.as_ptr(),
                    ..Default::default()
                },
                types::WriteDescriptorSet {
                    dst_set: ground_sets[slot],
                    dst_binding: 4,
                    descriptor_type: dynamic,
                    descriptor_count: ripple.len() as u32,
                    p_buffer_info: ripple.as_ptr(),
                    ..Default::default()
                },
            ];
            // Fresh set from a live pool; every referenced object
            // shares or outlives this bundle. The update rides our
            // chain (the wrapper carries the unsafe inside).
            ctx.ffi_device().update_descriptor_sets(&writes, &[]);
            self.ground_sets[slot] = ground_sets[slot];
        }
        Ok(())
    }

    /// Releases every handle exactly once (the bundle's own).
    fn release(&mut self, ctx: &VulkanContext) {
        // Owned by this bundle; destroyed only while the device is
        // idle (the rebuild proof), after the pipelines. The target-
        // helper drains keep their own unsafe block (the helpers are
        // unsafe fns) and convert at the named raw edges (the L3h-7
        // bastion); the descriptor pools ride our chain.
        // SAFETY: as above — the device is idle.
        unsafe {
            for framebuffer in self.framebuffers.drain(..) {
                ctx.destroy_target_framebuffer(vk::Framebuffer::from_raw(framebuffer.as_raw()));
            }
        }
        ctx.ffi_device().destroy_descriptor_pool(self.ground_pool);
        ctx.ffi_device()
            .destroy_descriptor_pool(self.reflected_pool);
        // Independent drains, not zips — the partial-construction case
        // leaves the vectors unbalanced (the finding-8 fault points);
        // a zip would destroy neither side.
        // SAFETY: as above — the device is idle.
        unsafe {
            for memory in self.depth_memories.drain(..) {
                ctx.free_target_memory(vk::DeviceMemory::from_raw(memory.as_raw()));
            }
            for image in self.depth_images.drain(..) {
                ctx.destroy_target_image(vk::Image::from_raw(image.as_raw()));
            }
            for view in self.depth_views.drain(..) {
                ctx.destroy_target_image_view(vk::ImageView::from_raw(view.as_raw()));
            }
            for memory in self.color_memories.drain(..) {
                ctx.free_target_memory(vk::DeviceMemory::from_raw(memory.as_raw()));
            }
            for image in self.color_images.drain(..) {
                ctx.destroy_target_image(vk::Image::from_raw(image.as_raw()));
            }
            for view in self.color_views.drain(..) {
                ctx.destroy_target_image_view(vk::ImageView::from_raw(view.as_raw()));
            }
        }
    }
}

/// R4: the material a reflected range's geometry BELONGS to —
/// resolved through the live draw table (the admitted primitive
/// whose range contains the reflected range's first vertex), never
/// the role array's position alone. The draw table is contiguous,
/// covering, and non-inverted (the admission's whole contract), so
/// exactly one NON-EMPTY material range contains any in-mesh
/// vertex; a vertex at an empty range's position belongs to the
/// next non-empty range. `None` for a vertex outside every
/// non-empty range (an empty role at the mesh tail) — the caller's
/// position fallback (the range draws zero vertices). Pure.
fn owning_material(draws: &[Range<u32>], range: &Range<u32>) -> Option<u32> {
    draws
        .iter()
        .position(|primitive| primitive.start <= range.start && range.start < primitive.end)
        .map(|material| material as u32)
}

/// Allocates a pool and `N` sets from a given layout (the post
/// package's `create_pool_sets` shape, with the same allocation
/// counters).
fn alloc_sets<const N: usize>(
    ctx: &VulkanContext,
    layout: types::DescriptorSetLayout,
    sizes: &[types::DescriptorPoolSize],
    capacity: u32,
) -> Result<(types::DescriptorPool, [types::DescriptorSet; N]), RendererError> {
    // The create-infos are MANUAL (the L2b standing law): max_sets is
    // a plain scalar; the pool-size count is its slice's len(); the
    // allocation's set-layout count is the layouts array's len().
    let pool_info = types::DescriptorPoolCreateInfo {
        max_sets: capacity,
        pool_size_count: sizes.len() as u32,
        p_pool_sizes: sizes.as_ptr(),
        ..Default::default()
    };
    // Fresh pool; the sets reference the caller's live layout; on
    // allocation failure the pool is released before the error
    // escapes. The creation rides our chain (the wrapper carries the
    // unsafe inside); seam 9's shape at the choke.
    let pool = ctx
        .ffi_device()
        .create_descriptor_pool(&pool_info)
        .map_err(|error| {
            RendererError::vk(
                vk::Result::from_raw(error.as_raw()),
                "reflection descriptor pool",
            )
        })?;
    ctx.descriptor_pools.set(ctx.descriptor_pools.get() + 1);
    let layouts = [layout; N];
    let allocate_info = types::DescriptorSetAllocateInfo {
        descriptor_pool: pool,
        descriptor_set_count: layouts.len() as u32,
        p_set_layouts: layouts.as_ptr(),
        ..Default::default()
    };
    match ctx.ffi_device().allocate_descriptor_sets(&allocate_info) {
        Ok(sets) => {
            ctx.descriptor_sets
                .set(ctx.descriptor_sets.get() + N as u64);
            Ok((pool, std::array::from_fn(|index| sets[index])))
        }
        Err(error) => {
            ctx.ffi_device().destroy_descriptor_pool(pool);
            Err(RendererError::vk(
                vk::Result::from_raw(error.as_raw()),
                "reflection descriptor sets",
            ))
        }
    }
}

/// Allocates a pool and `count` sets from a given layout — the
/// fixed-`N` form's dynamic-count generalization (R4: the reflected
/// family's set count is the ADMITTED material count × slots, scene
/// data). The same allocation counters as [`alloc_sets`].
fn alloc_sets_sized(
    ctx: &VulkanContext,
    layout: types::DescriptorSetLayout,
    sizes: &[types::DescriptorPoolSize],
    count: usize,
) -> Result<(types::DescriptorPool, Vec<types::DescriptorSet>), RendererError> {
    // The create-infos are MANUAL (the L2b standing law): max_sets is
    // a plain scalar; the pool-size count is its slice's len(); the
    // allocation's set-layout count is the layouts vector's len().
    let pool_info = types::DescriptorPoolCreateInfo {
        max_sets: count as u32,
        pool_size_count: sizes.len() as u32,
        p_pool_sizes: sizes.as_ptr(),
        ..Default::default()
    };
    // Fresh pool; the sets reference the caller's live layout; on
    // allocation failure the pool is released before the error
    // escapes. The creation rides our chain (the wrapper carries the
    // unsafe inside); seam 9's shape at the choke.
    let pool = ctx
        .ffi_device()
        .create_descriptor_pool(&pool_info)
        .map_err(|error| {
            RendererError::vk(
                vk::Result::from_raw(error.as_raw()),
                "reflection descriptor pool",
            )
        })?;
    ctx.descriptor_pools.set(ctx.descriptor_pools.get() + 1);
    let layouts = vec![layout; count];
    let allocate_info = types::DescriptorSetAllocateInfo {
        descriptor_pool: pool,
        descriptor_set_count: layouts.len() as u32,
        p_set_layouts: layouts.as_ptr(),
        ..Default::default()
    };
    match ctx.ffi_device().allocate_descriptor_sets(&allocate_info) {
        Ok(sets) => {
            ctx.descriptor_sets
                .set(ctx.descriptor_sets.get() + count as u64);
            Ok((pool, sets))
        }
        Err(error) => {
            ctx.ffi_device().destroy_descriptor_pool(pool);
            Err(RendererError::vk(
                vk::Result::from_raw(error.as_raw()),
                "reflection descriptor sets",
            ))
        }
    }
}
