//! The sky-pass GPU resources (Era 1 package 3 — see
//! `docs/CYCLE6-ERA1-BRIEF.md`, swept 2026-11-28, recoverable at
//! `ba46501`): the fullscreen-triangle pipeline
//! that draws `sky.rs`'s equation (`shaders/sky.wgsl`, the scaffold's
//! term-for-term mirror) BEHIND the scene — first in the main render
//! pass, with NO depth test and NO depth write, so the scene's own
//! LESS-tested fragments draw over it exactly as they drew over the
//! clear color (the only visual change is the background itself).
//!
//! ZERO-PER-FRAME-ALLOCATION DISCIPLINE: every object here is created
//! ONCE, lazily, at the first sky frame ([`PipelineState::
//! ensure_sky_resources`] — the region-buffer precedent: the skyless
//! corner path pays nothing and its allocation pins are untouched).
//! The per-frame SkyParams (the inverse view-projection, the
//! palette, and the disc direction) are written into ONE
//! persistently mapped uniform with a disjoint region per frame
//! slot, after the slot's fence wait — the corner/shadow
//! discipline.
//!
//! THE INVERSE: the vertex shader reconstructs the view ray from
//! `sky::mat4_inverse(view_proj)` (the CPU-computed inverse the
//! renderer uploads — the deterministic core's own tested function;
//! the screen-center ray is definitionally the camera's forward axis,
//! which is what the known-answer gate pins against, independent of
//! the reconstruction).

use super::ffi::types as ftypes;
use super::{RendererError, VulkanContext, create_mapped_buffer, descriptors::create_sets};
use crate::config::FRAMES_IN_FLIGHT;
use crate::sky::SkyPalette;
use ash::vk;
// The ash Handle trait — the interior seams' ash→ffi conversions read the
// ash handles' `as_raw` through it (the ffi side's `from_raw` is inherent
// on the transcriptions; no conflict — the L3a pattern).
use ash::vk::Handle;

/// The sky pass's per-frame parameters — `shaders/sky.wgsl`'s
/// SkyParams block, byte-identical (mat4 + four vec4s; the alpha
/// lanes carry nothing and are written 0).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct SkyFrameParams {
    /// The inverse of the corner frame's view-projection (the ray
    /// reconstruction's source; CPU-computed via `sky::mat4_inverse`).
    pub view_proj_inv: [[f32; 4]; 4],
    pub horizon: [f32; 4],
    pub zenith: [f32; 4],
    pub disc_color: [f32; 4],
    /// xyz = the unit direction toward the celestial body.
    pub disc_dir: [f32; 4],
}

const _: () = assert!(size_of::<SkyFrameParams>() == 128);

impl SkyFrameParams {
    /// Builds the block from the palette and the disc direction (the
    /// renderer's own assembly: the direction normalized — the CPU
    /// core's contract — and the alpha lanes zeroed). A NON-FINITE
    /// length (an inf/NaN component, or finite components whose
    /// squares overflow the finite range) takes the same documented
    /// fallback as the zero vector — `[0.0, 1.0, 0.0]`, straight up —
    /// instead of propagating a garbage unit into the GPU uniform
    /// (RENDER-06, nov29audit: the overlay's nonfinite refusals and
    /// the R9 shadow preflight never emit garbage; this pass always
    /// draws, so its arm is the deterministic fallback — a finite,
    /// documented unit, never a NaN or collapsed-zero one).
    pub(crate) fn new(
        view_proj_inv: [[f32; 4]; 4],
        palette: SkyPalette,
        disc_dir: [f32; 3],
    ) -> Self {
        let length =
            (disc_dir[0] * disc_dir[0] + disc_dir[1] * disc_dir[1] + disc_dir[2] * disc_dir[2])
                .sqrt();
        let unit = if length == 0.0 || !length.is_finite() {
            [0.0, 1.0, 0.0]
        } else {
            [
                disc_dir[0] / length,
                disc_dir[1] / length,
                disc_dir[2] / length,
            ]
        };
        let vec4 = |rgb: [f32; 3]| [rgb[0], rgb[1], rgb[2], 0.0];
        SkyFrameParams {
            view_proj_inv,
            horizon: vec4(palette.horizon),
            zenith: vec4(palette.zenith),
            disc_color: vec4(palette.disc),
            disc_dir: [unit[0], unit[1], unit[2], 0.0],
        }
    }
}

/// The lazily-created sky state, owned by [`super::PipelineState`]
/// (dies with the pipelines that read it; a replacement re-ensures an
/// identical set before installation — finding A).
pub(crate) struct SkyResources {
    /// The mapped per-slot SkyParams uniform (one dynamic set; the
    /// dynamic offset selects the slot's region).
    frame_buffer: ftypes::Buffer,
    frame_memory: ftypes::DeviceMemory,
    frame_mapped: *mut core::ffi::c_void,
    frame_stride: u32,
    sky_pipeline: ftypes::Pipeline,
    sky_layout: ftypes::PipelineLayout,
    sky_pool: ftypes::DescriptorPool,
    sky_set_layout: ftypes::DescriptorSetLayout,
    sky_set: ftypes::DescriptorSet,
}

impl SkyResources {
    /// Builds the whole sky state against the MAIN render pass (the
    /// sky draws first inside it). Partial-construction safe:
    /// `release` frees exactly what exists.
    pub(super) fn new(
        ctx: &VulkanContext,
        main_render_pass: ftypes::RenderPass,
    ) -> Result<Self, RendererError> {
        let mut partial = SkyResources {
            frame_buffer: ftypes::Buffer::null(),
            frame_memory: ftypes::DeviceMemory::null(),
            frame_mapped: core::ptr::null_mut(),
            frame_stride: 0,
            sky_pipeline: ftypes::Pipeline::null(),
            sky_layout: ftypes::PipelineLayout::null(),
            sky_pool: ftypes::DescriptorPool::null(),
            sky_set_layout: ftypes::DescriptorSetLayout::null(),
            sky_set: ftypes::DescriptorSet::null(),
        };
        if let Err(error) = partial.build(ctx, main_render_pass) {
            partial.release(ctx);
            return Err(error);
        }
        Ok(partial)
    }

    fn build(
        &mut self,
        ctx: &VulkanContext,
        main_render_pass: ftypes::RenderPass,
    ) -> Result<(), RendererError> {
        let slots = FRAMES_IN_FLIGHT as usize;
        // --- the mapped per-slot SkyParams uniform (binding 2, the
        // scaffold shader's own layout choice; one dynamic set).
        // Interior seam (design §9 — the L2 artifact §3 seam 1): the
        // instance-level property query rides the ash Instance veneer —
        // the context carries no hand-rolled Instance accessor on this
        // landing; the veneer's closure rides our GIPA, so the query is
        // the same loader pointer ash would load. Collapses at the
        // context-residue landing (the design §8 band that owns the
        // context's field types).
        // SAFETY: ash FFI — an instance-level query on the context's own
        // live handles (the manifest's Lifetime invariant); the limits
        // are a plain copy this build reads.
        let limits = unsafe {
            ctx.instance
                .get_physical_device_properties(ctx.physical_device)
        }
        .limits;
        let align = limits.min_uniform_buffer_offset_alignment.max(1);
        let block = size_of::<SkyFrameParams>() as u64;
        let frame_stride = block.max(align).next_multiple_of(align) as u32;
        let total = u64::from(frame_stride) * slots as u64;
        // Interior seam (design §9): create_mapped_buffer (resources.rs)
        // is un-migrated — the ash-typed usage flag + the ash-typed
        // handles ride its signature; the ownership transfer below is a
        // value-identical raw round-trip. Collapses at resources.rs's
        // own landing.
        let (frame_buffer, frame_memory, frame_mapped) =
            create_mapped_buffer(ctx, vk::BufferUsageFlags::UNIFORM_BUFFER, total)?;
        self.frame_buffer = ftypes::Buffer::from_raw(frame_buffer.as_raw());
        self.frame_memory = ftypes::DeviceMemory::from_raw(frame_memory.as_raw());
        self.frame_mapped = frame_mapped;
        self.frame_stride = frame_stride;
        // The binding + pool-size arrays feed the un-migrated
        // descriptors::create_sets (design §9 interior seam: ash-typed
        // construction + ash-typed results; collapses at descriptors.rs's
        // own landing).
        let dynamic = vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC;
        let bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(2)
            .descriptor_type(dynamic)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)];
        let sizes = [vk::DescriptorPoolSize {
            ty: dynamic,
            descriptor_count: 1,
        }];
        let (sky_pool, sky_set_layout, [sky_set]) = create_sets(ctx, &bindings, &sizes, 1)?;
        self.sky_pool = ftypes::DescriptorPool::from_raw(sky_pool.as_raw());
        self.sky_set_layout = ftypes::DescriptorSetLayout::from_raw(sky_set_layout.as_raw());
        self.sky_set = ftypes::DescriptorSet::from_raw(sky_set.as_raw());
        let buffer = [ftypes::DescriptorBufferInfo {
            buffer: self.frame_buffer,
            offset: 0,
            range: block,
        }];
        let writes = [ftypes::WriteDescriptorSet {
            dst_set: self.sky_set,
            dst_binding: 2,
            descriptor_type: ftypes::DescriptorType::from_raw(dynamic.as_raw()),
            // The count/pointer-pair law: descriptor_count IS the same
            // slice's len() its pointer rides.
            descriptor_count: buffer.len() as u32,
            p_buffer_info: buffer.as_ptr(),
            ..Default::default()
        }];
        // Fresh set from a live pool; the buffer outlives the pool
        // (released after it below — the wrapper carries the unsafe
        // inside; the Vulkan contract is the caller's).
        ctx.ffi_device().update_descriptor_sets(&writes, &[]);

        // --- the fullscreen-triangle pipeline (no vertex input; NO
        // depth test and NO depth write — drawn FIRST, the scene's
        // own depth-tested fragments then draw over it exactly as
        // they drew over the clear).
        // Interior seam (design §9): create_shader_module (resources.rs)
        // is un-migrated — it returns the ash-typed module; the round-
        // trip below is value-identical. Collapses at resources.rs's own
        // landing. The module is destroyed exactly once below.
        let module =
            super::create_shader_module(ctx, include_bytes!(concat!(env!("OUT_DIR"), "/sky.spv")))?;
        let module = ftypes::ShaderModule::from_raw(module.as_raw());
        let sky_result: Result<ftypes::Pipeline, RendererError> = (|| {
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
            // No vertex buffers: the triangle is vertex_index-driven.
            let inputs = ftypes::PipelineVertexInputStateCreateInfo::default();
            let assembly = ftypes::PipelineInputAssemblyStateCreateInfo {
                topology: ftypes::PrimitiveTopology::TRIANGLE_LIST,
                ..Default::default()
            };
            // The frame's viewport/scissor ride the dynamic states —
            // the counts state what the ash-era builder stated (its
            // scalar setters left the pointers null; the bytes are
            // reproduced exactly).
            let viewport_state = ftypes::PipelineViewportStateCreateInfo {
                viewport_count: 1,
                scissor_count: 1,
                ..Default::default()
            };
            let rasterizer = ftypes::PipelineRasterizationStateCreateInfo {
                polygon_mode: ftypes::PolygonMode::FILL,
                // The fullscreen triangle needs no culling.
                cull_mode: ftypes::CullModeFlags::NONE,
                line_width: 1.0,
                ..Default::default()
            };
            let multisampling = ftypes::PipelineMultisampleStateCreateInfo {
                rasterization_samples: ftypes::SampleCountFlags::TYPE_1,
                ..Default::default()
            };
            // THE SKY'S DEPTH CONTRACT: no test, no write — the sky
            // never touches the depth attachment, so the scene's
            // LESS-tested draws see the cleared 1.0 exactly as they
            // did before the sky existed (the unchanged-path proof).
            let depth = ftypes::PipelineDepthStencilStateCreateInfo {
                depth_test_enable: 0,
                depth_write_enable: 0,
                ..Default::default()
            };
            let blend_attachments = [ftypes::PipelineColorBlendAttachmentState {
                color_write_mask: ftypes::ColorComponentFlags::RGBA,
                ..Default::default()
            }];
            // The count/pointer-pair law: attachment_count IS the same
            // slice's len() its pointer rides.
            let blend = ftypes::PipelineColorBlendStateCreateInfo {
                attachment_count: blend_attachments.len() as u32,
                p_attachments: blend_attachments.as_ptr(),
                ..Default::default()
            };
            let dynamic_states = [
                ftypes::DynamicState::VIEWPORT,
                ftypes::DynamicState::SCISSOR,
            ];
            // The count/pointer-pair law: dynamic_state_count IS the same
            // slice's len() its pointer rides.
            let dynamic_state = ftypes::PipelineDynamicStateCreateInfo {
                dynamic_state_count: dynamic_states.len() as u32,
                p_dynamic_states: dynamic_states.as_ptr(),
                ..Default::default()
            };
            let layouts = [self.sky_set_layout];
            // The set layout is owned above; the partial state owns the
            // pipeline layout immediately (the wrapper carries the unsafe
            // inside). The count/pointer-pair law: set_layout_count IS
            // the same slice's len() its pointer rides.
            let layout = ctx
                .ffi_device()
                .create_pipeline_layout(&ftypes::PipelineLayoutCreateInfo {
                    set_layout_count: layouts.len() as u32,
                    p_set_layouts: layouts.as_ptr(),
                    ..Default::default()
                })
                .map_err(|e| RendererError::vk(vk::Result::from_raw(e.as_raw()), "sky layout"))?;
            self.sky_layout = layout;
            // The count/pointer-pair law: stage_count IS the same slice's
            // len() its p_stages pointer rides; the remaining pointers
            // carry the stack locals above.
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
            // The caller's main render pass owns the compatibility; the
            // partial state owns the pipeline (the wrapper carries the
            // unsafe inside). Interior seam (design §9): the context's
            // pipeline_cache field is ash-typed — the raw round-trip
            // collapses at the context-residue landing that owns the
            // field type.
            let cache = ftypes::PipelineCache::from_raw(ctx.pipeline_cache.as_raw());
            ctx.ffi_device()
                .create_graphics_pipelines(cache, &info)
                .map_err(|e| RendererError::vk(vk::Result::from_raw(e.as_raw()), "sky pipeline"))
        })();
        // Consumed by the pipelines above (or failed with none alive);
        // destroyed exactly once.
        ctx.ffi_device().destroy_shader_module(module);
        self.sky_pipeline = sky_result?;
        Ok(())
    }

    /// Writes this slot's SkyParams region.
    ///
    /// # Safety
    /// `slot` must be owned (its fence wait passed).
    pub(super) unsafe fn write_frame(&self, slot: usize, params: &SkyFrameParams) {
        let base = slot as u32 * self.frame_stride;
        // SAFETY: the documented caller contract — this slot's region
        // is disjoint from every other live reader.
        unsafe {
            self.frame_mapped
                .byte_add(base as usize)
                .cast::<SkyFrameParams>()
                .write(*params);
        }
    }

    /// The sky draw's descriptor set and pipeline layout (the
    /// Era-1 post chain's HDR sky pass binds ITS OWN pipeline
    /// against the same set — the state, uniform, and layout are
    /// shared, only the render pass differs).
    pub(super) fn set_and_layout(&self) -> (ftypes::DescriptorSet, ftypes::PipelineLayout) {
        (self.sky_set, self.sky_layout)
    }

    /// The sky params' per-slot dynamic-uniform stride (the HDR sky
    /// pass binds the same per-slot offsets the main one does).
    pub(super) fn frame_stride(&self) -> u32 {
        self.frame_stride
    }

    /// The target-compatible pipeline handle for the unified scene
    /// recorder — the main pass's own; the HDR arm passes the state's
    /// `sky_hdr` instead.
    pub(super) fn pipeline(&self) -> ftypes::Pipeline {
        self.sky_pipeline
    }

    // (Finding 20, phase B) The main pass's own sky-record method is
    // retired: the unified scene recorder (scene_record.rs) inlines
    // this draw sequence with the target-compatible pipeline handle
    // (the main pass passes this state's `pipeline()`, the HDR arm
    // its `sky_hdr`), so the sequence exists exactly once.

    pub(super) fn destroy(mut self, ctx: &VulkanContext) {
        self.release(ctx);
    }

    /// Releases every handle exactly once; valid for both the
    /// fully-built and the partial state.
    fn release(&mut self, ctx: &VulkanContext) {
        // Owned by this state — each object's ONE destruction owner
        // within the module's state (the L2 artifact §2's exactly-once
        // discipline): destroyed only while the device is idle
        // (replacement waits; teardown waits), after the pipeline that
        // references these objects. Null handles from the partial state
        // are valid spec no-ops. The ORDER is the ash-era order exactly
        // (unmap → pipeline → layout → pool → set layout → buffer →
        // memory); the destroy calls ride this context's own live device
        // through the same table pointers the ash veneer loaded (the
        // veneer's closures ride our GDPA — design §9; the ffi Device
        // wrapper carries the unsafe inside, the Vulkan contract above
        // is its precondition).
        if !self.frame_mapped.is_null() {
            ctx.ffi_device().unmap_memory(self.frame_memory);
            self.frame_mapped = core::ptr::null_mut();
        }
        ctx.ffi_device().destroy_pipeline(self.sky_pipeline);
        ctx.ffi_device().destroy_pipeline_layout(self.sky_layout);
        ctx.ffi_device().destroy_descriptor_pool(self.sky_pool);
        ctx.ffi_device()
            .destroy_descriptor_set_layout(self.sky_set_layout);
        ctx.ffi_device().destroy_buffer(self.frame_buffer);
        ctx.ffi_device().free_memory(self.frame_memory);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RENDER-06 WITNESS (nov29audit, committed red at base):
    /// [`SkyFrameParams::new`] normalized `disc_dir` guarding only
    /// `length == 0` — an inf or NaN component (or finite components
    /// whose squares overflow the finite range) produced a garbage
    /// unit (NaN lanes, or a collapsed zero unit) that propagated
    /// straight into the GPU uniform: a garbage sky with no
    /// diagnostic. Non-finite length now takes the SAME documented
    /// fallback as the zero vector — `[0.0, 1.0, 0.0]`, straight up —
    /// so the pass always uploads a finite unit (the overlay's
    /// nonfinite-refusal discipline, in this pass's always-draws
    /// form), and the finite path normalizes exactly as before.
    #[test]
    fn sky_disc_dir_nonfinite_falls_back_like_the_zero_vector() {
        let palette = crate::sky::day_sky();
        let view_proj_inv = [[0.0f32; 4]; 4];
        // Zero (the pre-existing arm) and every non-finite class (the
        // extended arm) take the same documented unit.
        for disc_dir in [
            [0.0, 0.0, 0.0],
            [f32::INFINITY, 0.0, 0.0],
            [f32::NEG_INFINITY, 3.0, 4.0],
            [f32::NAN, 1.0, 0.0],
            [0.0, f32::NAN, f32::NAN],
            [1e30, 0.0, 0.0], // finite components, squares overflow to inf
        ] {
            let params = SkyFrameParams::new(view_proj_inv, palette, disc_dir);
            assert_eq!(
                params.disc_dir,
                [0.0, 1.0, 0.0, 0.0],
                "disc_dir {disc_dir:?} must fall back to the documented unit"
            );
        }
        // The valid path is unchanged: finite directions normalize.
        let params = SkyFrameParams::new(view_proj_inv, palette, [0.0, 2.0, 0.0]);
        assert_eq!(params.disc_dir, [0.0, 1.0, 0.0, 0.0]);
        let params = SkyFrameParams::new(view_proj_inv, palette, [3.0, 4.0, 0.0]);
        assert_eq!(params.disc_dir, [0.6, 0.8, 0.0, 0.0]);
    }
}
