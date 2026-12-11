//! Renderer-lifetime descriptors. Each material set is written once and
//! survives swapchain changes and pipeline replacement.
use super::ffi::types as ftypes;
use super::{RendererError, VulkanContext};
// The ash Handle trait — the kept vk faces' (textures.rs's currency)
// `as_raw` reads go through it (the ffi side's `from_raw` is inherent on
// the transcriptions; no conflict — the L3a pattern).
use ash::vk::Handle;
// The error surface's currency holds (design §9 seam 9 — the final
// landing owns the error surface): [`RendererError::vk`]'s vk::Result
// face. The three create results ride UNMAPPED from the wrapper's
// typed Result and convert at each map_err edge, value-identical (the
// L3e/L3g/L3h/L3i choke-point shape).
use ash::vk;

/// One live atlas set and one spare set's worth of pool capacity.
const POOL_SETS: u32 = 2;

#[derive(Default)]
pub struct DescriptorFoundation {
    pub pool: ftypes::DescriptorPool,
    pub layout: ftypes::DescriptorSetLayout,
    pub set: ftypes::DescriptorSet,
}

impl DescriptorFoundation {
    pub(crate) fn new(
        ctx: &VulkanContext,
        atlas_view: vk::ImageView,
        sampler: vk::Sampler,
    ) -> Result<Self, RendererError> {
        let ty = ftypes::DescriptorType::COMBINED_IMAGE_SAMPLER;
        // Named interior seam (design §9): the sampler rides the binding's
        // immutable list and its face is textures.rs's UN-MIGRATED
        // sampler currency (SamplerPool); the value-identical raw
        // round-trip sits here — collapses at textures.rs's landing. The
        // handles are pointer-sized in both transcriptions (the L2a
        // size/align battery pins the layout parity).
        let samplers = [ftypes::Sampler::from_raw(sampler.as_raw())];
        // The count/pointer-pair law, EXTENDED to the binding's nested
        // pair (the CI smoke's SEGV caught the miss — the same class as
        // the L2 queueCount finding): ash's `immutable_samplers(&slice)`
        // builder derives descriptor_count = slice.len()
        // (definitions.rs:3537-3538, the queue_priorities sugar's twin).
        // The original binding was descriptorCount=1; this transcription
        // states it explicitly.
        let bindings = [ftypes::DescriptorSetLayoutBinding {
            binding: 0,
            descriptor_type: ty,
            descriptor_count: samplers.len() as u32,
            stage_flags: ftypes::ShaderStageFlags::FRAGMENT,
            p_immutable_samplers: samplers.as_ptr(),
        }];
        let sizes = [ftypes::DescriptorPoolSize {
            ty,
            descriptor_count: POOL_SETS,
        }];
        let (pool, layout, [set]) = create_sets(ctx, &bindings, &sizes, POOL_SETS)?;
        // Named interior seam (design §9): the atlas view's face is
        // textures.rs's UN-MIGRATED Texture::view currency; the
        // value-identical raw round-trip sits at this write edge —
        // collapses at textures.rs's landing.
        let image = [ftypes::DescriptorImageInfo {
            image_view: ftypes::ImageView::from_raw(atlas_view.as_raw()),
            image_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            ..Default::default()
        }];
        let write = ftypes::WriteDescriptorSet {
            dst_set: set,
            dst_binding: 0,
            descriptor_type: ty,
            // The count/pointer-pair law: descriptor_count IS the same
            // slice's len() its pointer rides.
            descriptor_count: image.len() as u32,
            p_image_info: image.as_ptr(),
            ..Default::default()
        };
        // SAFETY: fresh set; its immutable sampler and image outlive the
        // pool (the wrapper carries the unsafe inside; the Vulkan
        // contract is the caller's).
        ctx.ffi_device().update_descriptor_sets(&[write], &[]);
        Ok(Self { pool, layout, set })
    }
    pub(crate) fn destroy(&mut self, ctx: &VulkanContext) {
        // Pipeline layouts and all submitted users are gone. The pool
        // owns the set; null handles from partial/repeated teardown are
        // valid (the wrapper carries the unsafe inside).
        ctx.ffi_device()
            .destroy_descriptor_set_layout(std::mem::take(&mut self.layout));
        ctx.ffi_device()
            .destroy_descriptor_pool(std::mem::take(&mut self.pool));
        self.set = ftypes::DescriptorSet::null();
    }
}

/// Creates one immutable layout and allocates all its sets at initialization.
pub(super) fn create_sets<const N: usize>(
    ctx: &VulkanContext,
    bindings: &[ftypes::DescriptorSetLayoutBinding],
    sizes: &[ftypes::DescriptorPoolSize],
    capacity: u32,
) -> Result<
    (
        ftypes::DescriptorPool,
        ftypes::DescriptorSetLayout,
        [ftypes::DescriptorSet; N],
    ),
    RendererError,
> {
    // Every create-info's count rides its own slice's len() (the L2b
    // count/pointer-pair law — the manual construction states the pair
    // the ash builder derived invisibly). The wrapper carries the unsafe
    // inside; create-info slices live through their calls. On failure
    // release the partial pool/layout (the same order + arms as the
    // ash era); on success the caller owns both.
    let layout = ctx
        .ffi_device()
        .create_descriptor_set_layout(&ftypes::DescriptorSetLayoutCreateInfo {
            binding_count: bindings.len() as u32,
            p_bindings: bindings.as_ptr(),
            ..Default::default()
        })
        .map_err(|e| {
            RendererError::vk(
                vk::Result::from_raw(e.as_raw()),
                "create descriptor set layout",
            )
        })?;
    let pool = match ctx
        .ffi_device()
        .create_descriptor_pool(&ftypes::DescriptorPoolCreateInfo {
            max_sets: capacity,
            pool_size_count: sizes.len() as u32,
            p_pool_sizes: sizes.as_ptr(),
            ..Default::default()
        }) {
        Ok(pool) => pool,
        Err(e) => {
            ctx.ffi_device().destroy_descriptor_set_layout(layout);
            return Err(RendererError::vk(
                vk::Result::from_raw(e.as_raw()),
                "create descriptor pool",
            ));
        }
    };
    ctx.descriptor_pools.set(ctx.descriptor_pools.get() + 1);
    let layouts = [layout; N];
    match ctx
        .ffi_device()
        .allocate_descriptor_sets(&ftypes::DescriptorSetAllocateInfo {
            descriptor_pool: pool,
            descriptor_set_count: layouts.len() as u32,
            p_set_layouts: layouts.as_ptr(),
            ..Default::default()
        }) {
        Ok(sets) => {
            ctx.descriptor_sets
                .set(ctx.descriptor_sets.get() + N as u64);
            Ok((pool, layout, std::array::from_fn(|i| sets[i])))
        }
        Err(e) => {
            ctx.ffi_device().destroy_descriptor_pool(pool);
            ctx.ffi_device().destroy_descriptor_set_layout(layout);
            Err(RendererError::vk(
                vk::Result::from_raw(e.as_raw()),
                "allocate descriptor sets",
            ))
        }
    }
}

/// The runtime-count sibling of [`create_sets`] (P4 S2): the same
/// layout + pool + one-shot allocation discipline, for callers
/// whose set count is the ATTACHED scene's material count rather
/// than a compile-time family shape (the corner resources' own
/// per-material sets). Identical counters and failure discipline
/// — for the same capacity the allocation behavior is
/// byte-identical to the const form.
pub(super) fn create_sets_sized(
    ctx: &VulkanContext,
    bindings: &[ftypes::DescriptorSetLayoutBinding],
    sizes: &[ftypes::DescriptorPoolSize],
    capacity: u32,
) -> Result<
    (
        ftypes::DescriptorPool,
        ftypes::DescriptorSetLayout,
        Vec<ftypes::DescriptorSet>,
    ),
    RendererError,
> {
    // As create_sets (the const form's own contract): every create-info's
    // count rides its own slice's len() (the L2b count/pointer-pair law);
    // all create-info slices live through their calls; on failure release
    // the partial pool/layout; on success the caller owns both (the
    // wrapper carries the unsafe inside).
    let layout = ctx
        .ffi_device()
        .create_descriptor_set_layout(&ftypes::DescriptorSetLayoutCreateInfo {
            binding_count: bindings.len() as u32,
            p_bindings: bindings.as_ptr(),
            ..Default::default()
        })
        .map_err(|e| {
            RendererError::vk(
                vk::Result::from_raw(e.as_raw()),
                "create descriptor set layout",
            )
        })?;
    let pool = match ctx
        .ffi_device()
        .create_descriptor_pool(&ftypes::DescriptorPoolCreateInfo {
            max_sets: capacity,
            pool_size_count: sizes.len() as u32,
            p_pool_sizes: sizes.as_ptr(),
            ..Default::default()
        }) {
        Ok(pool) => pool,
        Err(e) => {
            ctx.ffi_device().destroy_descriptor_set_layout(layout);
            return Err(RendererError::vk(
                vk::Result::from_raw(e.as_raw()),
                "create descriptor pool",
            ));
        }
    };
    ctx.descriptor_pools.set(ctx.descriptor_pools.get() + 1);
    let layouts = vec![layout; capacity as usize];
    match ctx
        .ffi_device()
        .allocate_descriptor_sets(&ftypes::DescriptorSetAllocateInfo {
            descriptor_pool: pool,
            descriptor_set_count: layouts.len() as u32,
            p_set_layouts: layouts.as_ptr(),
            ..Default::default()
        }) {
        Ok(sets) => {
            ctx.descriptor_sets
                .set(ctx.descriptor_sets.get() + sets.len() as u64);
            Ok((pool, layout, sets))
        }
        Err(e) => {
            ctx.ffi_device().destroy_descriptor_pool(pool);
            ctx.ffi_device().destroy_descriptor_set_layout(layout);
            Err(RendererError::vk(
                vk::Result::from_raw(e.as_raw()),
                "allocate descriptor sets",
            ))
        }
    }
}
