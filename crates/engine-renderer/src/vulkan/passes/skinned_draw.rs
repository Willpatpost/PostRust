//! The skinned-proxy GPU resources (Era-2 stage 2c — the animation +
//! skinning + proxy shadows package): the per-frame-slot mapped POSE
//! STORAGE buffer (the per-instance skin matrices the
//! `instanced_proxy_skinned` vertex shader reads through binding 5)
//! and the skinned lit pipeline (the NPC kind's path — the vehicle
//! kind stays on the plain proxy pipeline, byte-identical).
//!
//! ZERO-PER-FRAME-ALLOCATION DISCIPLINE (the standing gate): every
//! object here is created ONCE, lazily, outside command recording —
//! the pass-independent half ([`SkinnedRetained`]) at the FIRST
//! populated corner frame EVER, on the renderer's Vulkan context
//! ([`crate::vulkan::VulkanContext::ensure_skinned_retained`] — the
//! region-buffer precedent: the unpopulated path pays nothing, and
//! the unpopulated allocation pins are untouched); the pass-bound
//! pipelines ([`SkinnedProxyResources`]) once per pipeline state.
//! The per-frame pose bytes are the safe layer's repacked blocks
//! ([`crate::animation::repack_poses`] into the renderer's RETAINED
//! Vec — the instance-bytes pattern) copied into THIS slot's mapped
//! region after the slot's fence wait. `renderer.allocations()`
//! therefore stays constant across warmed populated frames.
//!
//! SYNCHRONIZATION: the pose buffer follows the instance buffer's
//! discipline exactly — slot S's region is written only inside the
//! frame that first waited slot S's fence (the previous submission
//! through S, whose vertex shaders read this region, has completed),
//! before the commands reading it are recorded and submitted. The
//! host-visible HOST_COHERENT write is visible to the draws of the
//! submission that follows it (the queue-submit ordering guarantee).
//!
//! THE DESCRIPTOR SETS: one set per corner material (3), each
//! binding the corner's OWN resources — the material's albedo view
//! and immutable nearest sampler at binding 0, the corner uniform
//! buffer's per-slot FrameParams region at binding 2 (the DYNAMIC
//! offset selects the slot — the same `frame_offset` the corner mesh
//! draws bind), the immutable material tail at binding 3 (a STATIC
//! offset), and the pose buffer at binding 5 (STORAGE_BUFFER_DYNAMIC
//! — the dynamic offset selects this slot's region, so the shader's
//! `poses[i]` indexes relative to the slot base). Two dynamic
//! offsets per set bind: [frame_offset, pose_offset] in binding
//! order. The sets are render-pass-AGNOSTIC; only the pipelines are
//! pass-specific (the main-pass pipeline here, the HDR variant
//! lazily at the first populated POST frame — the
//! `ensure_shadowed_hdr` precedent).
//!
//! THE OWNERSHIP SPLIT (the Era-2 follow-up, PR #33's recorded
//! renderer-architecture repair): precisely BECAUSE everything above
//! is pass-agnostic and binds only context-owned corner resources
//! plus the family's own pose buffer, the retained half — the pose
//! storage, the set layout, the pool, the sets, and the pipeline
//! layout — lives on the renderer's [`VulkanContext`] at DEVICE
//! lifetime (the `pipeline_cache` precedent), created once at the
//! first populated frame and INHERITED by every pipeline generation:
//! a forced pipeline replacement (`--replace-pipelines`, the
//! surface-format-change lifecycle) rebuilds only the render-pass-
//! bound pipelines and never re-creates the pool/sets/pose-buffer
//! (the flat replacement tuple the lifecycle gates pin). The
//! shadowed-populated family is deliberately NOT transferred: its
//! sets bind the re-created shadow state's per-slot map views, so it
//! keeps the finding-A per-generation re-ensure.
//!
//! THE ALIGNMENT PROOF (minStorageBufferOffsetAlignment): every
//! slot's dynamic offset is `slot * slot_stride` where `slot_stride`
//! is the carved blocks × [`crate::animation::POSE_STRIDE`] (704).
//! Since P5 §1.3 (A11/R1) the carve is DEMAND-SIZED under the
//! configured pose cap — `max(64, first-demand)` blocks rounded to
//! the power of two, doubling on growth — so the proof covers the
//! QUANTUM, not one constant: 704 = 44 × 16 — a multiple of 16 —
//! and every carve is 64-or-more blocks, hence a multiple of
//! 64 × 704 = 2^6 × 2^6 × 11, hence of every power-of-two
//! alignment ≥ 1 the Vulkan spec permits for storage buffers
//! (minStorageBufferOffsetAlignment ∈ [1, 256]). The constructor and
//! the growth path both still ASSERT the multiple against the live
//! device's limit and fail typed otherwise (the proof covers the
//! spec's minimums; a driver reporting something exotic gets the
//! refusal, not the undefined behavior).
//!
//! THE POSE BLOCK CONTRACT: the caller's blocks are in POSE-INDEX
//! order (block i serves every npc whose `pose_index` is i — the
//! safe layer validates `max(npc pose_index) < blocks.len()` before
//! any frame state is touched); at most the CONFIGURED POSE CAP
//! blocks (the typed refusal, never truncation — the CAP, never the
//! current carve, is the boundary since P5 §1.3).

use super::corner::CornerResources;
use super::ffi::types as ftypes;
use super::{
    RendererError, ScopedMappedBuffer, VulkanContext, create_mapped_buffer, create_shader_module,
    descriptors::create_sets,
};
use crate::animation::POSE_STRIDE;
use crate::config::FRAMES_IN_FLIGHT;
use crate::proxy_instances::INSTANCE_STRIDE;
use crate::proxy_mesh::ProxyVertex;
// The residue sweep retired this module's last designated edges:
// the error surface rides `ftypes::Result`, and the context's
// `pipeline_cache`/`physical_device` fields are the ffi transcriptions.
// Every object, command, and create-info in this module is ffi-typed.

// The FULL-CAP pose stride (the default cap's —
// `crate::animation::MAX_POSE_BLOCKS * POSE_STRIDE`) is the
// closed-form derivation the demand quantum grows toward; since
// P5 §1.3 the LIVE stride is the carved `blocks_capacity *
// POSE_STRIDE` (see the header's alignment proof).

/// The pass families' material-count shape — the attach-time
/// contract's own constant (P4 S2: the lit/shadowed/skinned/
/// reflection descriptor sets are compiled for the corner-era
/// table; `SceneDescription::validate` refuses any other count at
/// attach, so the set sizing below always matches the attached
/// table). One set per material here.
const MATERIAL_COUNT: usize = crate::scene_description::PASS_FAMILY_MATERIAL_COUNT;

// L3j's file-private `ffi_binding` / `ffi_pool_size` pair collapses
// here (design §9): descriptors.rs is migrated and this module now
// constructs directly on its ftypes face. The immutable-sampler
// binding states `descriptor_count` from the samplers' own length —
// the §4b builder-derived-nested-count law (the L3j-4 SEGV class).

/// The proxy vertex form a pipeline reads. The two kinds' mesh
/// bindings differ: the npc kind's 64-byte
/// [`crate::animation::SkinnedVertex`] (locations 0-2 plus the
/// skinning tail 8-9 and the instance params' pose index at 10), the
/// vehicle kind's 32-byte [`ProxyVertex`] (locations 0-2 and the
/// instance columns 3-7 — the 6-E plain proxy pipeline's own input).
/// A pipeline assembled for the wrong form reads the wrong stride
/// against the kind's VBO — the vehicle stream is 32-byte, so a
/// skinned-stride pipeline fetches past its end (the first 4b draft's
/// plain pipelines carried the skinned input; the vertex-form
/// parameter makes that mistake unexpressible).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ProxyVertexForm {
    /// The npc kind: [`crate::animation::SkinnedVertex`], locations
    /// 0-2 + 8-9 at binding 0, 3-7 + 10 at binding 1.
    Skinned,
    /// The vehicle kind: [`ProxyVertex`], locations 0-2 at binding 0,
    /// 3-7 at binding 1.
    Plain,
}

/// The device-lifetime, pass-independent skinned resources (the
/// Era-2 ownership transfer): the mapped pose storage, the skinned
/// set layout/pool/sets, and the skinned pipeline layout — every
/// object that binds no render pass. Owned by
/// [`super::VulkanContext`] (the `pipeline_cache` precedent:
/// created once at the first populated frame, INHERITED by every
/// pipeline generation, released only at context teardown — AFTER
/// the owning Renderer destroyed every PipelineState, so every
/// pipeline that read these objects is already gone). A pipeline
/// replacement therefore rebuilds only the pass-bound pipelines
/// ([`SkinnedProxyResources`]) and never re-creates this state.
pub(crate) struct SkinnedRetained {
    buffer: ftypes::Buffer,
    memory: ftypes::DeviceMemory,
    mapped: *mut core::ffi::c_void,
    slot_stride: u64,
    /// The pose carve's per-slot capacity, BLOCKS (P5 §1.3: the
    /// demand-sized carve `slot_stride` derives from —
    /// `blocks_capacity * POSE_STRIDE == slot_stride`).
    blocks_capacity: u32,
    /// T02 (strict audit IV, §2.3): the pose carve's ALLOCATION
    /// EPOCH — minted at this carve's publication (the creation
    /// here, or the growth commit below; the retained state survives
    /// pipeline replacements, so a replacement does NOT re-mint —
    /// the pose carve's identity is unchanged by it). The population
    /// stamps' pose half carries the epoch of the carve it vouches
    /// for, so a grown carve can never inherit a surviving stamp.
    allocation_epoch: u64,
    set_layout: ftypes::DescriptorSetLayout,
    pool: ftypes::DescriptorPool,
    sets: [ftypes::DescriptorSet; MATERIAL_COUNT],
    /// The skinned pipeline layout (pass-agnostic — it wraps only
    /// the set layout above, so it transfers with the retained
    /// state; the pass-bound pipelines are built on it).
    pipeline_layout: ftypes::PipelineLayout,
}

/// The alignment proof's live check, shared by the construction and
/// the growth path (P5 §1.3: the check RE-RUNS per growth — the
/// header's quantum arithmetic covers the spec's minimums; the
/// device gets the final word).
///
/// The query rides the context's ffi instance face; the wrapper
/// carries the unsafe inside. The physical_device field is the ffi
/// transcription, so the query reads it directly.
fn check_slot_alignment(ctx: &VulkanContext, slot_stride: u64) -> Result<(), RendererError> {
    let limits = ctx
        .ffi_instance()
        .get_physical_device_properties(ctx.physical_device)
        .limits;
    let min_alignment = limits.min_storage_buffer_offset_alignment.max(1);
    if !slot_stride.is_multiple_of(min_alignment) {
        return Err(RendererError::Vulkan(format!(
            "the pose buffer's slot stride {slot_stride} is not a multiple of the \
             device's minStorageBufferOffsetAlignment {min_alignment}"
        )));
    }
    Ok(())
}

impl SkinnedRetained {
    /// Builds the whole retained state against the corner's
    /// resources. `blocks` is the pose carve's per-slot capacity,
    /// BLOCKS (P5 §1.3, A11/R1: the demand quantum's choice at the
    /// first populated frame — `max(64, first-demand)` rounded to
    /// the power of two, clamped to the configured cap; was the
    /// MAX_POSE_BLOCKS constant). Partial-construction safe:
    /// `release` frees exactly what exists (null handles denote
    /// partial construction — the corrective-finding-G discipline).
    pub(super) fn new(
        ctx: &VulkanContext,
        corner: &CornerResources,
        blocks: u32,
    ) -> Result<Self, RendererError> {
        let slot_stride = u64::from(blocks) * POSE_STRIDE as u64;
        // The alignment proof's live check (the header's arithmetic
        // covers the spec minimums; the device gets the final word).
        check_slot_alignment(ctx, slot_stride)?;
        let mut partial = SkinnedRetained {
            buffer: ftypes::Buffer::null(),
            memory: ftypes::DeviceMemory::null(),
            mapped: core::ptr::null_mut(),
            slot_stride,
            blocks_capacity: blocks,
            // T02 §2.3: this carve's publication mints its epoch.
            allocation_epoch: ctx.mint_resource_epoch(),
            set_layout: ftypes::DescriptorSetLayout::null(),
            pool: ftypes::DescriptorPool::null(),
            sets: [ftypes::DescriptorSet::null(); MATERIAL_COUNT],
            pipeline_layout: ftypes::PipelineLayout::null(),
        };
        if let Err(error) = partial.build(ctx, corner) {
            partial.release(ctx);
            return Err(error);
        }
        Ok(partial)
    }

    /// P5 §1.3 (A11/R1): grows the pose carve to `target` blocks per
    /// slot when `target` exceeds the current capacity — the
    /// DEVICE-LIFETIME tier's growth path (the design's §1.3): the
    /// pose storage is bound as STORAGE_BUFFER_DYNAMIC with the
    /// concrete per-slot range in the sets, so a growth re-creates
    /// the buffer AND rewrites binding 5 of every set that binds it.
    /// A no-op at or below the current capacity (the steady state).
    ///
    /// # The growth path's sync discipline (the heaviest of the
    /// three tiers)
    /// The frame slots' fences drained FIRST through the shared
    /// growth window (R10's refinement of the base's device-wide
    /// `device_wait_idle` — every pending submission that binds
    /// this buffer is a frame-slot submission, so the slot fences
    /// are the COMPLETE dependency, no unrelated work waits): the
    /// old buffer is read by
    /// (a) pending submissions through ANY pipeline generation's
    /// retained sets and (b) the SHADOWED-POPULATED family's sets
    /// (per-generation, binding 5 against this same buffer — their
    /// stale-binding re-ensure is the pipeline state's own
    /// [`ShadowedProxyResources::ensure_pose_binding`], run by the
    /// ensure ladder right after this call). The new buffer is
    /// created BEFORE the old one dies (a failure leaves the prior
    /// state fully intact); the sets are rewritten while nothing is
    /// in flight; the alignment check RE-RUNS per growth (the
    /// header's quantum proof, against the live device, exactly as
    /// at construction); the event is counted on the context's
    /// monotonic arena-growth counter. No content copy — every
    /// frame that draws from a slot's region first wrote it (the
    /// instance buffer's own argument). The pool, set layout, sets,
    /// and pipeline layout SURVIVE (the pipelines reference the
    /// layout, never the buffer), so no pipeline is rebuilt.
    pub(super) fn ensure_capacity(
        &mut self,
        ctx: &VulkanContext,
        target: u32,
        window: &mut super::pipelines::GrowthWindow<'_>,
    ) -> Result<(), RendererError> {
        if u64::from(target) <= u64::from(self.blocks_capacity) {
            return Ok(());
        }
        let slot_stride = u64::from(target) * POSE_STRIDE as u64;
        check_slot_alignment(ctx, slot_stride)?;
        // CA-11 (the growth-handle-loss fix): the replacement pair
        // lives in a SCOPED OWNER from creation to commit — a
        // failure at the fallible idle wait below drops the guard,
        // which destroys the NEW buffer and memory (the old
        // bindings and their descriptor sets intact), instead of
        // dropping the bare handles on the floor as the pre-fix
        // tuple did. The staging/release events land on the census
        // pair (`arena_replacements`/`arena_replacement_frees`).
        // L3g's named edge collapses here: resources.rs and this
        // module share the ftypes face, so the scoped owner's handles
        // are direct handoffs. The replacement allocation remains
        // outside command recording; only the set rewrites below ride
        // the GrowthWindow-drained path, and every rewrite is a stack
        // local (no conversion allocates where the ash era did not).
        let replacement = ScopedMappedBuffer::create(
            ctx,
            ftypes::BufferUsageFlags::STORAGE_BUFFER,
            slot_stride * FRAMES_IN_FLIGHT as u64,
        )?;
        // R10: the replacement point — everything above can fail with
        // the prior state intact; below the guard's commit the swap is
        // commit-only (update_descriptor_sets cannot fail). The ONE
        // fallible step in the window is the DRAIN: the frame slots'
        // fences waited through the SHARED growth window (every
        // pending submission that binds the retained's binding-5 sets
        // is a frame-slot submission — the staging pool's batches and
        // the captures bind no scene sets — so the frame slots'
        // fences are the COMPLETE dependency, a strict improvement
        // over the base's device-wide `device_wait_idle`: no unrelated
        // work waits). The CA-11 fault knob sits immediately before
        // it: a plan armed there fires with the replacement
        // allocated, the binding-5 sets not yet rewritten, and the
        // old carve still live — the exact leak window the guard
        // closes (the pre-fix comment here claimed "below this line
        // the swap is commit-only", which the fallible wait itself
        // falsified).
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::PoseGrowthIdle)?;
        window.drain_all(ctx)?;
        let (buffer, memory, mapped) = replacement.commit();
        let storage_dynamic = ftypes::DescriptorType::STORAGE_BUFFER_DYNAMIC;
        for set in self.sets {
            let poses = [ftypes::DescriptorBufferInfo {
                buffer,
                offset: 0,
                range: slot_stride,
            }];
            // The write's count/pointer pair is stated from the same
            // one-element slice its pointer rides (§4a). The sets are
            // this state's own and the window drained every reader;
            // the wrapper carries the FFI unsafe inside.
            let writes = [ftypes::WriteDescriptorSet {
                dst_set: set,
                dst_binding: 5,
                descriptor_type: storage_dynamic,
                descriptor_count: poses.len() as u32,
                p_buffer_info: poses.as_ptr(),
                ..Default::default()
            }];
            ctx.ffi_device().update_descriptor_sets(&writes, &[]);
        }
        // The growth window above drained every frame slot's fence —
        // the COMPLETE dependency for the old carve's readers — and
        // the sets were re-pointed before this destruction. The
        // unmap guard keeps the unmap exactly-once; the wrappers
        // carry the documented FFI unsafe inside.
        if !self.mapped.is_null() {
            ctx.ffi_device().unmap_memory(self.memory);
        }
        ctx.ffi_device().destroy_buffer(self.buffer);
        ctx.ffi_device().free_memory(self.memory);
        self.buffer = buffer;
        self.memory = memory;
        self.mapped = mapped;
        self.slot_stride = slot_stride;
        self.blocks_capacity = target;
        // T02 §2.3: the growth COMMIT publishes a new carve identity
        // — mint the fresh epoch HERE (the stamps' epoch comparison
        // at the upload site then forces one rewrite per slot, the
        // correctness bearer; the frame flow's growth-delta clear is
        // the belt beside it).
        self.allocation_epoch = ctx.mint_resource_epoch();
        ctx.record_arena_growth();
        Ok(())
    }

    /// The pose carve's per-slot capacity (blocks) — the
    /// observability read and the growth logic's current value.
    pub(super) fn blocks_capacity(&self) -> u32 {
        self.blocks_capacity
    }

    /// T02 §2.3: the pose carve's allocation epoch — the upload
    /// site's stamp gate compares it.
    pub(super) fn allocation_epoch(&self) -> u64 {
        self.allocation_epoch
    }

    /// The pose carve's per-slot byte stride
    /// (`blocks_capacity * POSE_STRIDE`) — CA-12's admitted-vs-carve
    /// upload backstop reads it beside the block capacity (the
    /// write's true byte bound).
    pub(super) fn slot_stride(&self) -> u64 {
        self.slot_stride
    }

    fn build(
        &mut self,
        ctx: &VulkanContext,
        corner: &CornerResources,
    ) -> Result<(), RendererError> {
        // The mapped pose storage: one disjoint region per frame
        // slot, each holding a full bounded pose population (the
        // instance buffer's carve). L3g's named edge collapses: the
        // helper and this module are same-typed now — direct handoff.
        let (buffer, memory, mapped) = create_mapped_buffer(
            ctx,
            ftypes::BufferUsageFlags::STORAGE_BUFFER,
            self.slot_stride * FRAMES_IN_FLIGHT as u64,
        )?;
        (self.buffer, self.memory, self.mapped) = (buffer, memory, mapped);

        // The skinned set layout: the corner's own binding set (0
        // albedo + immutable sampler, 2 FrameParams dynamic, 3
        // material static) plus binding 5 — the pose storage, read
        // in the VERTEX stage (the Era-2 skinning convention; the
        // build's binding map passes 5 through unchanged).
        let frag = ftypes::ShaderStageFlags::FRAGMENT;
        let vert = ftypes::ShaderStageFlags::VERTEX;
        let combined = ftypes::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let uniform_dynamic = ftypes::DescriptorType::UNIFORM_BUFFER_DYNAMIC;
        let uniform = ftypes::DescriptorType::UNIFORM_BUFFER;
        let storage_dynamic = ftypes::DescriptorType::STORAGE_BUFFER_DYNAMIC;
        // L3c + L3j's named edges collapse together: corner.rs and
        // descriptors.rs share this module's ftypes face now. The
        // first binding's descriptor_count comes from the samplers'
        // own length (§4b); its pointer rides the same slice.
        let samplers = [corner.nearest_sampler()];
        // COOK item 4 (EXPERIMENTAL): under the prototype attach the
        // skinned sets follow the SAME per-material table the scene
        // sets carry (binding 0 NON-immutable, each material's write
        // carrying its own texture's policy sampler — selected once
        // at attachment); every legacy attach keeps the immutable
        // binding byte-identical.
        let per_material = corner.per_material_samplers();
        let skinned_albedo_binding = match per_material {
            Some(_) => ftypes::DescriptorSetLayoutBinding {
                binding: 0,
                descriptor_type: combined,
                descriptor_count: 1,
                stage_flags: frag,
                ..Default::default()
            },
            None => ftypes::DescriptorSetLayoutBinding {
                binding: 0,
                descriptor_type: combined,
                descriptor_count: samplers.len() as u32,
                stage_flags: frag,
                p_immutable_samplers: samplers.as_ptr(),
            },
        };
        let bindings = [
            skinned_albedo_binding,
            ftypes::DescriptorSetLayoutBinding {
                binding: 2,
                descriptor_type: uniform_dynamic,
                descriptor_count: 1,
                stage_flags: frag | vert,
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
                binding: 5,
                descriptor_type: storage_dynamic,
                descriptor_count: 1,
                stage_flags: vert,
                ..Default::default()
            },
        ];
        let sizes = [combined, uniform_dynamic, uniform, storage_dynamic].map(|ty| {
            ftypes::DescriptorPoolSize {
                ty,
                descriptor_count: MATERIAL_COUNT as u32,
            }
        });
        let (pool, set_layout, sets) = create_sets(ctx, &bindings, &sizes, MATERIAL_COUNT as u32)?;

        // The set writes: every binding points at the corner's OWN
        // resources (the texture views, the uniform buffer's
        // FrameParams regions and immutable material tail) plus this
        // state's pose buffer — written ONCE here, before any
        // submission (the corner set writes' discipline). L3c's
        // consumer edges are same-typed handoffs now.
        let frame_range = CornerResources::frame_params_size();
        let uniform_buffer = corner.uniform_buffer();
        for (material, set) in sets.iter().enumerate() {
            let image = [ftypes::DescriptorImageInfo {
                image_view: corner.texture_view(material),
                image_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                // COOK item 4: the prototype's per-material write
                // (null under the landed immutable binding).
                sampler: per_material.map_or(ftypes::Sampler::null(), |table| table[material]),
            }];
            let frame = [ftypes::DescriptorBufferInfo {
                buffer: uniform_buffer,
                offset: 0,
                range: frame_range,
            }];
            let material_info = [ftypes::DescriptorBufferInfo {
                buffer: uniform_buffer,
                offset: corner.material_offset(material),
                range: std::mem::size_of::<[f32; 4]>() as u64,
            }];
            // The pose binding's range is the CONCRETE per-slot
            // region (SLOT_STRIDE), NEVER VK_WHOLE_SIZE: Vulkan
            // forbids a nonzero dynamic offset on a WHOLE_SIZE
            // descriptor (VUID-vkCmdBindDescriptorSets-
            // pDescriptorSets-06715) — slot 0's zero offset passes
            // validation while slot 1's violates it, exactly the
            // half-green trap the first CI run of the gates caught
            // (the violation sat silently through the earlier
            // stages because those gates never asserted
            // validation_errors). With the concrete range the
            // effective view is [pose_offset, pose_offset +
            // slot_stride) — exactly this slot's region, and tighter
            // than WHOLE_SIZE (the shader cannot index past its
            // slot's bound).
            let poses = [ftypes::DescriptorBufferInfo {
                buffer: self.buffer,
                offset: 0,
                range: self.slot_stride,
            }];
            // The §4a count/pointer-pair law at every write; every
            // slice and write is a stack local on the construction
            // path (no conversion allocation).
            let writes = [
                ftypes::WriteDescriptorSet {
                    dst_set: *set,
                    dst_binding: 0,
                    descriptor_type: combined,
                    descriptor_count: image.len() as u32,
                    p_image_info: image.as_ptr(),
                    ..Default::default()
                },
                ftypes::WriteDescriptorSet {
                    dst_set: *set,
                    dst_binding: 2,
                    descriptor_type: uniform_dynamic,
                    descriptor_count: frame.len() as u32,
                    p_buffer_info: frame.as_ptr(),
                    ..Default::default()
                },
                ftypes::WriteDescriptorSet {
                    dst_set: *set,
                    dst_binding: 3,
                    descriptor_type: uniform,
                    descriptor_count: material_info.len() as u32,
                    p_buffer_info: material_info.as_ptr(),
                    ..Default::default()
                },
                ftypes::WriteDescriptorSet {
                    dst_set: *set,
                    dst_binding: 5,
                    descriptor_type: storage_dynamic,
                    descriptor_count: poses.len() as u32,
                    p_buffer_info: poses.as_ptr(),
                    ..Default::default()
                },
            ];
            ctx.ffi_device().update_descriptor_sets(&writes, &[]);
        }
        self.pool = pool;
        self.set_layout = set_layout;
        self.sets = sets;

        // The skinned pipeline layout (pass-agnostic — it wraps only
        // the set layout above, so the retained state owns it; every
        // per-generation pipeline — main-pass and HDR — is built on
        // it, with the SKINNED vertex input and this set family).
        let layouts = [self.set_layout];
        self.pipeline_layout = ctx
            .ffi_device()
            .create_pipeline_layout(&ftypes::PipelineLayoutCreateInfo {
                set_layout_count: layouts.len() as u32,
                p_set_layouts: layouts.as_ptr(),
                ..Default::default()
            })
            .map_err(|e| RendererError::vk(e, "skinned proxy layout"))?;
        Ok(())
    }

    /// The skinned lit pipeline against `render_pass` — the plain
    /// proxy pipeline's states with the SKINNED vertex input (the
    /// one pipeline builder the per-generation family's main-pass
    /// and HDR variants call, on THIS retained state's layout; the
    /// states exist exactly once).
    pub(super) fn build_pipeline(
        &self,
        ctx: &VulkanContext,
        render_pass: ftypes::RenderPass,
        what: &str,
    ) -> Result<ftypes::Pipeline, RendererError> {
        // L3g's named edge collapses: the shader-module helper is
        // same-typed now. The caller still owns the exactly-once drain
        // after pipeline creation.
        let module = create_shader_module(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/instanced_proxy_skinned.spv")),
        )?;
        let result = self.pipeline_from_module(
            ctx,
            module,
            self.pipeline_layout,
            render_pass,
            ProxyVertexForm::Skinned,
            what,
        );
        // Consumed by the pipeline above (or the build failed with
        // none alive); destroyed exactly once (the wrapper carries
        // the FFI unsafe inside).
        ctx.ffi_device().destroy_shader_module(module);
        result
    }

    /// The pipeline assembly proper (the module is the caller's to
    /// destroy — this shape lets a failed build release exactly the
    /// module it created, the assemble_pipelines discipline). The
    /// pipeline is created on `layout` — the CALLER's set layout for
    /// the family this pipeline belongs to (the unshadowed skinned
    /// path passes its own; the shadowed-populated builders pass
    /// their per-family layouts; the plain vehicle depth cast passes
    /// the shadow state's own 6-F depth layout). `form` selects the
    /// vertex input — see [`ProxyVertexForm`]. The first device
    /// execution (CI run 45485839516) is on record for why both are
    /// parameters and never defaults: a pipeline silently built on
    /// the wrong layout or the wrong vertex form passes every
    /// CPU-side gate and fails only where the validation layer can
    /// see it.
    fn pipeline_from_module(
        &self,
        ctx: &VulkanContext,
        module: ftypes::ShaderModule,
        layout: ftypes::PipelineLayout,
        render_pass: ftypes::RenderPass,
        form: ProxyVertexForm,
        what: &str,
    ) -> Result<ftypes::Pipeline, RendererError> {
        // The MANUAL pipeline create-info states every count the ash
        // builders derived (§4a/§4b). The arrays below are stack
        // locals alive through the call; the single-pointer wrapper
        // pins the registry's one-info shape.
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
        // Binding 0: the proxy mesh at VERTEX rate — the form's own
        // stride (the 64-byte SkinnedVertex for the npc kind, the
        // 32-byte ProxyVertex for the vehicle kind). Binding 1: the
        // packed instance bytes at INSTANCE rate (stride
        // INSTANCE_STRIDE; the skinned form's location 10 reads the
        // params vec4's pose index at byte offset 80, the plain form
        // stops at the tint's 64).
        let mesh_binding = ftypes::VertexInputBindingDescription {
            binding: 0,
            stride: match form {
                ProxyVertexForm::Skinned => std::mem::size_of::<crate::animation::SkinnedVertex>(),
                ProxyVertexForm::Plain => std::mem::size_of::<ProxyVertex>(),
            } as u32,
            input_rate: ftypes::VertexInputRate::VERTEX,
        };
        let instance_binding = ftypes::VertexInputBindingDescription {
            binding: 1,
            stride: INSTANCE_STRIDE as u32,
            input_rate: ftypes::VertexInputRate::INSTANCE,
        };
        let bindings = [mesh_binding, instance_binding];
        let vec4 = ftypes::Format::R32G32B32A32_SFLOAT;
        // The shared prefix: the mesh's pos/normal/uv at locations
        // 0-2 and the instance columns at 3-7 — every form's input.
        // The skinned form extends it with the skinning tail
        // (joints R32G32B32A32_UINT at byte 32, weights at 48 — the
        // SkinnedVertex bytes past the ProxyVertex prefix) and the
        // params vec4's pose index at location 10 (byte 80 of the
        // instance stride); the plain form's slice STOPS at the
        // prefix — its 32-byte mesh stride cannot carry the tail
        // (offsets 32/48 would read the next vertex, past the buffer
        // at the last one).
        let all_attributes = [
            ftypes::VertexInputAttributeDescription {
                location: 0,
                binding: 0,
                format: ftypes::Format::R32G32B32_SFLOAT,
                offset: std::mem::offset_of!(ProxyVertex, pos) as u32,
            },
            ftypes::VertexInputAttributeDescription {
                location: 1,
                binding: 0,
                format: ftypes::Format::R32G32B32_SFLOAT,
                offset: std::mem::offset_of!(ProxyVertex, normal) as u32,
            },
            ftypes::VertexInputAttributeDescription {
                location: 2,
                binding: 0,
                format: ftypes::Format::R32G32_SFLOAT,
                offset: std::mem::offset_of!(ProxyVertex, uv) as u32,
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
            ftypes::VertexInputAttributeDescription {
                location: 8,
                binding: 0,
                format: ftypes::Format::R32G32B32A32_UINT,
                offset: 32,
            },
            ftypes::VertexInputAttributeDescription {
                location: 9,
                binding: 0,
                format: vec4,
                offset: 48,
            },
            ftypes::VertexInputAttributeDescription {
                location: 10,
                binding: 1,
                format: vec4,
                offset: 80,
            },
        ];
        let attributes = &all_attributes[..match form {
            ProxyVertexForm::Skinned => 11,
            ProxyVertexForm::Plain => 8,
        }];
        let inputs = ftypes::PipelineVertexInputStateCreateInfo {
            vertex_binding_description_count: bindings.len() as u32,
            p_vertex_binding_descriptions: bindings.as_ptr(),
            vertex_attribute_description_count: attributes.len() as u32,
            p_vertex_attribute_descriptions: attributes.as_ptr(),
            ..Default::default()
        };
        // The plain proxy pipeline's own states: CCW winding, FILL,
        // back-cull, LESS depth with write, one sample, RGBA write,
        // dynamic viewport/scissor.
        let assembly = ftypes::PipelineInputAssemblyStateCreateInfo {
            topology: ftypes::PrimitiveTopology::TRIANGLE_LIST,
            ..Default::default()
        };
        // The era's count-only viewport/scissor setters left their
        // pointers null; the scalar form reproduces those bytes
        // exactly (the sky-era precedent's wording).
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
        let color_blend = ftypes::PipelineColorBlendStateCreateInfo {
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
        let info = ftypes::GraphicsPipelineCreateInfo {
            stage_count: stages.len() as u32,
            p_stages: stages.as_ptr(),
            p_vertex_input_state: &inputs,
            p_input_assembly_state: &assembly,
            p_viewport_state: &viewport_state,
            p_rasterization_state: &rasterizer,
            p_multisample_state: &multisampling,
            p_depth_stencil_state: &depth,
            p_color_blend_state: &color_blend,
            p_dynamic_state: &dynamic_state,
            layout,
            render_pass,
            subpass: 0,
            ..Default::default()
        };
        // The context's pipeline_cache is the ffi transcription; the
        // wrapper takes it directly (the residue sweep's same-typed
        // handoff). The wrapper carries the FFI unsafe inside; the
        // result rides the types::Result choke.
        let cache = ctx.pipeline_cache;
        ctx.ffi_device()
            .create_graphics_pipelines(cache, &info)
            .map_err(|error| RendererError::vk(error, what))
    }

    /// Copies this frame's pose bytes into `slot`'s mapped region.
    ///
    /// # Safety
    /// The caller must own `slot` — its fence wait already passed
    /// (the same contract as the instance buffer's
    /// [`super::proxy_draw::ProxyResources::write_slot`], which the
    /// frame flow satisfies immediately before this call) — and
    /// `bytes` must be at most `slot_stride` long (the safe layer's
    /// validated bound: the repack's capacity refusal caps the
    /// blocks at the CONFIGURED pose cap, and the carve grows to
    /// the demand under that cap before this write).
    pub(super) unsafe fn write_slot(&self, slot: usize, bytes: &[u8]) {
        debug_assert!(bytes.len() <= self.slot_stride as usize);
        // SAFETY: the documented caller contract — this slot's fence
        // wait passed, so the previous submission through this slot
        // (whose vertex shaders read this region) has completed; the
        // length is within the region's bound.
        unsafe {
            let dest = self
                .mapped
                .byte_add(slot * self.slot_stride as usize)
                .cast::<u8>();
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), dest, bytes.len());
        }
    }

    /// The skinned pipeline layout (the recording binds it with the
    /// skinned sets).
    pub(super) fn pipeline_layout(&self) -> ftypes::PipelineLayout {
        self.pipeline_layout
    }

    /// The per-material skinned set (the npc kind's material's set).
    pub(super) fn set(&self, material: u32) -> Option<ftypes::DescriptorSet> {
        self.sets.get(material as usize).copied()
    }

    /// The per-slot region size (bytes).
    pub(super) fn slot_bytes(&self) -> u64 {
        self.slot_stride
    }

    /// The pose storage buffer handle (the shadowed-populated
    /// state's set writes bind it at binding 5).
    pub(super) fn pose_buffer(&self) -> ftypes::Buffer {
        self.buffer
    }

    /// The pose dynamic offset for `slot`'s region (the second
    /// dynamic offset in the skinned set binds).
    pub(super) fn pose_offset(&self, slot: usize) -> u32 {
        (slot as u64 * self.slot_stride) as u32
    }

    /// Builds the skinned depth pipeline (the NPC cast through the
    /// shadow state's depth pass) on `layout` — the skinned depth
    /// family's OWN layout (its set carries the light matrix at
    /// binding 0 and the pose region at binding 5; a pipeline built
    /// on any other layout mismatches the shader's declarations at
    /// the first device draw).
    pub(super) fn build_skinned_depth_pipeline(
        &self,
        ctx: &VulkanContext,
        spv: &[u8],
        depth_render_pass: ftypes::RenderPass,
        layout: ftypes::PipelineLayout,
        what: &str,
    ) -> Result<ftypes::Pipeline, RendererError> {
        // L3g's named edge collapses: the shader-module helper and
        // this module are same-typed now.
        let module = create_shader_module(ctx, spv)?;
        let result = self.pipeline_from_module(
            ctx,
            module,
            layout,
            depth_render_pass,
            ProxyVertexForm::Skinned,
            what,
        );
        // The module was consumed by the pipeline creation inside
        // (Vulkan allows destroying a shader module once every
        // pipeline referencing it is created; a failed creation
        // leaves no pipeline reading it); destroyed exactly once —
        // this line runs on both arms of `result` (the wrapper
        // carries the FFI unsafe inside).
        ctx.ffi_device().destroy_shader_module(module);
        result
    }

    /// Builds the plain depth pipeline (the vehicle cast through the
    /// shadow state's depth pass) on `layout` — the SHADOW state's
    /// own 6-F depth layout (its set carries the light matrix; the
    /// recording binds that very set) — with the PLAIN vertex form
    /// (the vehicle mesh's 32-byte stream).
    pub(super) fn build_plain_depth_pipeline(
        &self,
        ctx: &VulkanContext,
        spv: &[u8],
        depth_render_pass: ftypes::RenderPass,
        layout: ftypes::PipelineLayout,
        what: &str,
    ) -> Result<ftypes::Pipeline, RendererError> {
        // L3g's named edge collapses: the shader-module helper and
        // this module are same-typed now.
        let module = create_shader_module(ctx, spv)?;
        let result = self.pipeline_from_module(
            ctx,
            module,
            layout,
            depth_render_pass,
            ProxyVertexForm::Plain,
            what,
        );
        // The module was consumed by the pipeline creation inside
        // (Vulkan allows destroying a shader module once every
        // pipeline referencing it is created; a failed creation
        // leaves no pipeline reading it); destroyed exactly once —
        // this line runs on both arms of `result` (the wrapper
        // carries the FFI unsafe inside).
        ctx.ffi_device().destroy_shader_module(module);
        result
    }

    /// Builds the skinned shadowed lit pipeline (the NPC receiving
    /// shadows through the main pass) on `layout` — the skinned
    /// shadowed family's own layout (bindings 0/2/3/4/5: the albedo,
    /// the extended shadow FrameParams, the material tail, the slot's
    /// map view, the pose region).
    pub(super) fn build_skinned_lit_pipeline(
        &self,
        ctx: &VulkanContext,
        spv: &[u8],
        render_pass: ftypes::RenderPass,
        layout: ftypes::PipelineLayout,
        what: &str,
    ) -> Result<ftypes::Pipeline, RendererError> {
        // L3g's named edge collapses: the shader-module helper and
        // this module are same-typed now.
        let module = create_shader_module(ctx, spv)?;
        let result = self.pipeline_from_module(
            ctx,
            module,
            layout,
            render_pass,
            ProxyVertexForm::Skinned,
            what,
        );
        // The module was consumed by the pipeline creation inside
        // (Vulkan allows destroying a shader module once every
        // pipeline referencing it is created; a failed creation
        // leaves no pipeline reading it); destroyed exactly once —
        // this line runs on both arms of `result` (the wrapper
        // carries the FFI unsafe inside).
        ctx.ffi_device().destroy_shader_module(module);
        result
    }

    /// Builds the plain shadowed lit pipeline (the vehicle receiving
    /// shadows through the main pass) on `layout` — the plain
    /// shadowed family's own layout (bindings 0/2/3/4, no pose) —
    /// with the PLAIN vertex form.
    pub(super) fn build_plain_lit_pipeline(
        &self,
        ctx: &VulkanContext,
        spv: &[u8],
        render_pass: ftypes::RenderPass,
        layout: ftypes::PipelineLayout,
        what: &str,
    ) -> Result<ftypes::Pipeline, RendererError> {
        // L3g's named edge collapses: the shader-module helper and
        // this module are same-typed now.
        let module = create_shader_module(ctx, spv)?;
        let result = self.pipeline_from_module(
            ctx,
            module,
            layout,
            render_pass,
            ProxyVertexForm::Plain,
            what,
        );
        // The module was consumed by the pipeline creation inside
        // (Vulkan allows destroying a shader module once every
        // pipeline referencing it is created; a failed creation
        // leaves no pipeline reading it); destroyed exactly once —
        // this line runs on both arms of `result` (the wrapper
        // carries the FFI unsafe inside).
        ctx.ffi_device().destroy_shader_module(module);
        result
    }

    /// Releases every handle exactly once; valid for both the
    /// fully-built and the partial state (null handles denote
    /// partial construction).
    pub(super) fn release(&mut self, ctx: &VulkanContext) {
        // Owned by VulkanContext, which releases this state only at
        // its own teardown — AFTER the owning Renderer destroyed
        // every PipelineState (Renderer::drop: frames → swapchain →
        // pipes.destroy → ctx.destroy; the replacement path destroys
        // an outgoing state only after a device wait) — so every
        // pipeline that read these objects is already destroyed, and
        // no in-flight submission references them. The wrappers carry
        // the FFI unsafe inside; the rung order is unchanged.
        if self.pipeline_layout != ftypes::PipelineLayout::null() {
            ctx.ffi_device()
                .destroy_pipeline_layout(self.pipeline_layout);
        }
        if self.pool != ftypes::DescriptorPool::null() {
            ctx.ffi_device().destroy_descriptor_pool(self.pool);
        }
        if self.set_layout != ftypes::DescriptorSetLayout::null() {
            ctx.ffi_device()
                .destroy_descriptor_set_layout(self.set_layout);
        }
        if !self.mapped.is_null() {
            ctx.ffi_device().unmap_memory(self.memory);
            self.mapped = core::ptr::null_mut();
        }
        if self.buffer != ftypes::Buffer::null() {
            ctx.ffi_device().destroy_buffer(self.buffer);
        }
        if self.memory != ftypes::DeviceMemory::null() {
            ctx.ffi_device().free_memory(self.memory);
        }
        self.pipeline_layout = ftypes::PipelineLayout::null();
        self.pool = ftypes::DescriptorPool::null();
        self.set_layout = ftypes::DescriptorSetLayout::null();
        self.buffer = ftypes::Buffer::null();
        self.memory = ftypes::DeviceMemory::null();
    }
}

/// The per-render-pass skinned pipelines (the Era-2 ownership
/// transfer's other half): the main-pass skinned lit pipeline and
/// its lazily-created HDR variant — every object here IS
/// render-pass-bound. Owned by [`super::PipelineState`] (dies with
/// the state's pipelines; a replacement rebuilds both against the
/// new render pass BEFORE installation — the finding-A discipline),
/// built on the context's RETAINED layout
/// ([`SkinnedRetained::pipeline_layout`]) and recording through the
/// retained sets and pose storage, which the replacement INHERITS
/// (never re-creates — the flat replacement tuple).
pub(crate) struct SkinnedProxyResources {
    /// The main-pass skinned lit pipeline (vs_main/fs_main of
    /// instanced_proxy_skinned.spv).
    pipeline: ftypes::Pipeline,
    /// The HDR-pass variant (created lazily at the first populated
    /// POST frame — the ensure_shadowed_hdr precedent; built on the
    /// same retained layout, which is pass-agnostic).
    skinned_hdr: Option<ftypes::Pipeline>,
}

impl SkinnedProxyResources {
    /// Builds the per-generation pipelines on the RETAINED state's
    /// layout against this state's render pass. A failed build owns
    /// nothing (the builder releases its own shader module on both
    /// paths), so no partial-state dance is needed.
    pub(super) fn new(
        ctx: &VulkanContext,
        retained: &SkinnedRetained,
        main_render_pass: ftypes::RenderPass,
    ) -> Result<Self, RendererError> {
        // The skinned lit pipeline: the SAME rasterizer (the proxy
        // meshes wind CCW about their outward normals), depth
        // contract, and blend as the plain proxy pipeline — the
        // vertex input and the LAYOUT differ (the SkinnedVertex
        // format with joints/weights at locations 8/9, the instance
        // params vec4's pose index at location 10; the skinned set
        // layout with the pose storage).
        Ok(SkinnedProxyResources {
            pipeline: retained.build_pipeline(ctx, main_render_pass, "skinned proxy pipeline")?,
            skinned_hdr: None,
        })
    }

    /// Creates the HDR-pass skinned pipeline variant if absent (the
    /// lazy discipline one level deeper: the first populated POST
    /// frame pays the one-time pipeline; postless populated frames
    /// never do). A failure leaves the prior state fully intact.
    pub(super) fn ensure_hdr(
        &mut self,
        ctx: &VulkanContext,
        retained: &SkinnedRetained,
        hdr_render_pass: ftypes::RenderPass,
    ) -> Result<(), RendererError> {
        if self.skinned_hdr.is_some() {
            return Ok(());
        }
        let pipeline =
            retained.build_pipeline(ctx, hdr_render_pass, "skinned proxy hdr pipeline")?;
        self.skinned_hdr = Some(pipeline);
        Ok(())
    }

    /// The main-pass skinned pipeline handle.
    pub(super) fn pipeline(&self) -> ftypes::Pipeline {
        self.pipeline
    }

    /// The HDR-pass skinned pipeline handle, when ensured.
    pub(super) fn skinned_hdr(&self) -> Option<ftypes::Pipeline> {
        self.skinned_hdr
    }

    /// Releases every handle exactly once; valid for both the
    /// fully-built and the partial state (null/absent handles denote
    /// partial construction).
    pub(super) fn release(&mut self, ctx: &VulkanContext) {
        // Owned by this state; the owning PipelineState is destroyed
        // only while the device is idle (replacement waits; teardown
        // waits). The RETAINED layout/sets/pose-buffer these pipelines
        // read are the context's and outlive this state. The wrapper
        // carries the FFI unsafe inside.
        if let Some(hdr) = self.skinned_hdr.take() {
            ctx.ffi_device().destroy_pipeline(hdr);
        }
        if self.pipeline != ftypes::Pipeline::null() {
            ctx.ffi_device().destroy_pipeline(self.pipeline);
        }
        self.pipeline = ftypes::Pipeline::null();
    }
}

/// The shadowed-populated proxy state (Era-2 stage 4b — the NPC and vehicle
/// casting/receiving paths through the shadow family), created LAZILY at the
/// first SHADOWED POPULATED corner frame — one level deeper than the skinned
/// state (the indirect-command precedent).
pub(crate) struct ShadowedProxyResources {
    /// The npc cast pipeline (the shadow state's depth pass).
    skinned_depth_pipeline: ftypes::Pipeline,
    skinned_depth_layout: ftypes::PipelineLayout,
    skinned_depth_set: ftypes::DescriptorSet,
    skinned_depth_pool: ftypes::DescriptorPool,
    skinned_depth_set_layout: ftypes::DescriptorSetLayout,
    /// The vehicle cast pipeline (reuses the shadow state's own
    /// depth set at record time — no descriptors here).
    plain_depth_pipeline: ftypes::Pipeline,
    /// The npc receiving pipeline (the main render pass).
    skinned_shadowed_pipeline: ftypes::Pipeline,
    skinned_shadowed_layout: ftypes::PipelineLayout,
    skinned_shadowed_sets: [ftypes::DescriptorSet; MATERIAL_COUNT * 2],
    skinned_shadowed_pool: ftypes::DescriptorPool,
    skinned_shadowed_set_layout: ftypes::DescriptorSetLayout,
    /// The vehicle receiving pipeline (the main render pass).
    plain_shadowed_pipeline: ftypes::Pipeline,
    plain_shadowed_layout: ftypes::PipelineLayout,
    plain_shadowed_sets: [ftypes::DescriptorSet; MATERIAL_COUNT * 2],
    plain_shadowed_pool: ftypes::DescriptorPool,
    plain_shadowed_set_layout: ftypes::DescriptorSetLayout,
    /// The npc receiving pipeline's HDR variant (the post chain's HDR
    /// scene pass — the same shader module, layout, and sets as the
    /// main-pass pipeline, built against the post state's HDR render
    /// pass; lazily created at the first populated SHADOWED POST frame,
    /// the `SkinnedProxyResources::ensure_hdr` precedent).
    skinned_shadowed_hdr: Option<ftypes::Pipeline>,
    /// The vehicle receiving pipeline's HDR variant (the same shape).
    plain_shadowed_hdr: Option<ftypes::Pipeline>,
    /// The pose buffer handle this state's binding-5 sets were
    /// written against (P5 §1.3, A11/R1): the staleness token for
    /// [`Self::ensure_pose_binding`]. The retained pose storage can
    /// GROW mid-session (a re-created buffer at a larger per-slot
    /// stride), and this family's sets — unlike the retained's own,
    /// which the growth rewrites — are PER-GENERATION, so a growth
    /// leaves them pointing at a destroyed buffer until this
    /// re-ensure rewrites them.
    pose_binding_buffer: ftypes::Buffer,
    /// The pose region RANGE this state's binding-5 sets were
    /// written with (the retained's live slot stride at build time —
    /// re-recorded together with the buffer above).
    pose_binding_range: u64,
}

impl ShadowedProxyResources {
    /// Builds the shadowed-populated proxy state against the shadow
    /// state's depth pass, its extended uniform, its per-slot map
    /// views, and the context's RETAINED skinned pose buffer.
    /// Partial-construction safe (the release discipline).
    pub(super) fn new(
        ctx: &VulkanContext,
        shadows: &super::shadow_draw::ShadowResources,
        retained: &SkinnedRetained,
        corner: &CornerResources,
        main_render_pass: ftypes::RenderPass,
    ) -> Result<Self, RendererError> {
        let _slots = FRAMES_IN_FLIGHT as usize;
        let mut partial = ShadowedProxyResources {
            skinned_depth_pipeline: ftypes::Pipeline::null(),
            skinned_depth_layout: ftypes::PipelineLayout::null(),
            skinned_depth_set: ftypes::DescriptorSet::null(),
            skinned_depth_pool: ftypes::DescriptorPool::null(),
            skinned_depth_set_layout: ftypes::DescriptorSetLayout::null(),
            plain_depth_pipeline: ftypes::Pipeline::null(),
            skinned_shadowed_pipeline: ftypes::Pipeline::null(),
            skinned_shadowed_layout: ftypes::PipelineLayout::null(),
            skinned_shadowed_sets: [ftypes::DescriptorSet::null(); MATERIAL_COUNT * 2],
            skinned_shadowed_pool: ftypes::DescriptorPool::null(),
            skinned_shadowed_set_layout: ftypes::DescriptorSetLayout::null(),
            plain_shadowed_pipeline: ftypes::Pipeline::null(),
            plain_shadowed_layout: ftypes::PipelineLayout::null(),
            plain_shadowed_sets: [ftypes::DescriptorSet::null(); MATERIAL_COUNT * 2],
            plain_shadowed_pool: ftypes::DescriptorPool::null(),
            plain_shadowed_set_layout: ftypes::DescriptorSetLayout::null(),
            skinned_shadowed_hdr: None,
            plain_shadowed_hdr: None,
            pose_binding_buffer: retained.pose_buffer(),
            pose_binding_range: retained.slot_bytes(),
        };
        if let Err(error) = partial.build(ctx, shadows, retained, corner, main_render_pass) {
            partial.release(ctx);
            return Err(error);
        }
        Ok(partial)
    }

    fn build(
        &mut self,
        ctx: &VulkanContext,
        shadows: &super::shadow_draw::ShadowResources,
        retained: &SkinnedRetained,
        corner: &CornerResources,
        main_render_pass: ftypes::RenderPass,
    ) -> Result<(), RendererError> {
        let frag = ftypes::ShaderStageFlags::FRAGMENT;
        let vert = ftypes::ShaderStageFlags::VERTEX;
        let both = vert | frag;
        let combined = ftypes::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let uniform_dynamic = ftypes::DescriptorType::UNIFORM_BUFFER_DYNAMIC;
        let uniform = ftypes::DescriptorType::UNIFORM_BUFFER;
        let sampled = ftypes::DescriptorType::SAMPLED_IMAGE;
        let storage_dynamic = ftypes::DescriptorType::STORAGE_BUFFER_DYNAMIC;

        // --- The skinned DEPTH set (the npc cast): binding 0 = the
        // light matrix (the shadow uniform's light-matrix region at
        // the static light_offset, the DYNAMIC offset selecting the
        // slot — the corner depth set's own scheme), binding 5 = the
        // pose buffer (the per-slot region range — NEVER
        // VK_WHOLE_SIZE with a dynamic offset, VUID-06715). The
        // shader's OWN declarations (shadow_depth_skinned.wgsl) are
        // the layout's source of truth.
        let binding = |index: u32, ty: ftypes::DescriptorType, stages: ftypes::ShaderStageFlags| {
            ftypes::DescriptorSetLayoutBinding {
                binding: index,
                descriptor_type: ty,
                descriptor_count: 1,
                stage_flags: stages,
                ..Default::default()
            }
        };
        let depth_bindings = [
            binding(0, uniform_dynamic, vert),
            binding(5, storage_dynamic, vert),
        ];
        let depth_sizes = [uniform_dynamic, storage_dynamic].map(|ty| ftypes::DescriptorPoolSize {
            ty,
            descriptor_count: 1,
        });
        // L3j + L3c's named edges collapse: descriptors.rs, shadow_draw,
        // and this module share one ftypes face. The returned pool /
        // layout / sets are direct handoffs.
        let (pool, layout, [set]) =
            super::descriptors::create_sets::<1>(ctx, &depth_bindings, &depth_sizes, 1)?;
        let light = [ftypes::DescriptorBufferInfo {
            buffer: shadows.frame_buffer(),
            offset: u64::from(shadows.light_offset()),
            range: 64,
        }];
        let poses = [ftypes::DescriptorBufferInfo {
            buffer: retained.pose_buffer(),
            offset: 0,
            range: retained.slot_bytes(),
        }];
        // Fresh set; the shadow uniform and pose buffer outlive this
        // pool. Each write's count is its own slice's length (§4a);
        // every local is stack-resident.
        let writes = [
            ftypes::WriteDescriptorSet {
                dst_set: set,
                dst_binding: 0,
                descriptor_type: uniform_dynamic,
                descriptor_count: light.len() as u32,
                p_buffer_info: light.as_ptr(),
                ..Default::default()
            },
            ftypes::WriteDescriptorSet {
                dst_set: set,
                dst_binding: 5,
                descriptor_type: storage_dynamic,
                descriptor_count: poses.len() as u32,
                p_buffer_info: poses.as_ptr(),
                ..Default::default()
            },
        ];
        ctx.ffi_device().update_descriptor_sets(&writes, &[]);
        self.skinned_depth_pool = pool;
        self.skinned_depth_set_layout = layout;
        self.skinned_depth_set = set;
        // The layout is owned by this state from creation; release
        // unwinds exactly what exists (finding G). The wrapper carries
        // the FFI unsafe inside; the result rides the types::Result
        // choke.
        let layouts = [layout];
        self.skinned_depth_layout = ctx
            .ffi_device()
            .create_pipeline_layout(&ftypes::PipelineLayoutCreateInfo {
                set_layout_count: layouts.len() as u32,
                p_set_layouts: layouts.as_ptr(),
                ..Default::default()
            })
            .map_err(|e| RendererError::vk(e, "skinned shadow depth layout"))?;
        self.skinned_depth_pipeline = retained.build_skinned_depth_pipeline(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/shadow_depth_skinned.spv")),
            shadows.depth_render_pass(),
            self.skinned_depth_layout,
            "skinned shadow depth pipeline",
        )?;
        // The vehicle cast: the PLAIN vertex input against the shadow
        // state's depth pass, laid out for the shadow state's OWN
        // depth set/layout (the recording binds them).
        self.plain_depth_pipeline = retained.build_plain_depth_pipeline(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/shadow_depth_instanced.spv")),
            shadows.depth_render_pass(),
            shadows.depth_layout(),
            "plain shadow depth pipeline",
        )?;

        // --- The SHADOWED skinned lit sets (the npc kind receiving,
        // per material × slot — the map view differs per slot):
        // binding 0 = the corner albedo view + immutable sampler,
        // binding 2 = the shadow uniform's EXTENDED FrameParams
        // (the 192-byte block, dynamic — the shadow stride's slot
        // offset at bind time), binding 3 = the corner material
        // tail, binding 4 = this slot's shadow map view, binding 5 =
        // the pose buffer's per-slot region. The shaders' OWN
        // declarations (instanced_proxy_skinned_shadowed.wgsl) are
        // the layout's source of truth.
        // L3c's consumer edges collapse: corner/shadow are same-typed
        // now. Binding 0's count comes from the samplers' own length
        // (§4b); its pointer rides the same slice.
        let samplers = [corner.nearest_sampler()];
        // COOK item 4 (EXPERIMENTAL): the shadowed skinned + plain
        // families follow the corner's per-material table under the
        // prototype (binding 0 NON-immutable, the writes carrying
        // each material's own policy sampler); legacy attaches keep
        // the immutable binding byte-identical.
        let per_material = corner.per_material_samplers();
        let shadowed_albedo_binding = match per_material {
            Some(_) => ftypes::DescriptorSetLayoutBinding {
                binding: 0,
                descriptor_type: combined,
                descriptor_count: 1,
                stage_flags: frag,
                ..Default::default()
            },
            None => ftypes::DescriptorSetLayoutBinding {
                binding: 0,
                descriptor_type: combined,
                descriptor_count: samplers.len() as u32,
                stage_flags: frag,
                p_immutable_samplers: samplers.as_ptr(),
            },
        };
        let skinned_bindings = [
            shadowed_albedo_binding,
            binding(2, uniform_dynamic, both),
            binding(3, uniform, frag),
            binding(4, sampled, frag),
            binding(5, storage_dynamic, vert),
        ];
        let set_count = (MATERIAL_COUNT * 2) as u32;
        let slots = FRAMES_IN_FLIGHT as usize;
        let skinned_sizes =
            [combined, uniform_dynamic, uniform, sampled, storage_dynamic].map(|ty| {
                ftypes::DescriptorPoolSize {
                    ty,
                    descriptor_count: set_count,
                }
            });
        let (skinned_pool, skinned_layout, skinned_sets) =
            super::descriptors::create_sets::<{ MATERIAL_COUNT * 2 }>(
                ctx,
                &skinned_bindings,
                &skinned_sizes,
                set_count,
            )?;
        let uniform_buffer = corner.uniform_buffer();
        let shadow_frame_buffer = shadows.frame_buffer();
        for material in 0..MATERIAL_COUNT {
            let view = corner.texture_view(material);
            let material_info = [ftypes::DescriptorBufferInfo {
                buffer: uniform_buffer,
                offset: corner.material_offset(material),
                range: std::mem::size_of::<[f32; 4]>() as u64,
            }];
            for slot in 0..slots {
                let set = skinned_sets[material * slots + slot];
                let image = [ftypes::DescriptorImageInfo {
                    image_view: view,
                    image_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    // COOK item 4: the prototype's per-material write.
                    sampler: per_material.map_or(ftypes::Sampler::null(), |table| table[material]),
                }];
                let map = [ftypes::DescriptorImageInfo {
                    image_view: shadows.map_view(slot),
                    image_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    ..Default::default()
                }];
                let frame = [ftypes::DescriptorBufferInfo {
                    buffer: shadow_frame_buffer,
                    offset: 0,
                    range: super::shadow_draw::SHADOW_FRAME_PARAMS_SIZE,
                }];
                let poses = [ftypes::DescriptorBufferInfo {
                    buffer: retained.pose_buffer(),
                    offset: 0,
                    range: retained.slot_bytes(),
                }];
                // Every write's count is its own slice's length; all
                // locals are stack-resident on the construction path.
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
                        descriptor_type: uniform_dynamic,
                        descriptor_count: frame.len() as u32,
                        p_buffer_info: frame.as_ptr(),
                        ..Default::default()
                    },
                    ftypes::WriteDescriptorSet {
                        dst_set: set,
                        dst_binding: 3,
                        descriptor_type: uniform,
                        descriptor_count: material_info.len() as u32,
                        p_buffer_info: material_info.as_ptr(),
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
                    ftypes::WriteDescriptorSet {
                        dst_set: set,
                        dst_binding: 5,
                        descriptor_type: storage_dynamic,
                        descriptor_count: poses.len() as u32,
                        p_buffer_info: poses.as_ptr(),
                        ..Default::default()
                    },
                ];
                ctx.ffi_device().update_descriptor_sets(&writes, &[]);
            }
        }
        self.skinned_shadowed_pool = skinned_pool;
        self.skinned_shadowed_set_layout = skinned_layout;
        self.skinned_shadowed_sets = skinned_sets;
        // The layout is owned by this state from installation; the
        // wrapper carries the FFI unsafe inside; the result rides the
        // types::Result choke.
        let layouts = [skinned_layout];
        self.skinned_shadowed_layout = ctx
            .ffi_device()
            .create_pipeline_layout(&ftypes::PipelineLayoutCreateInfo {
                set_layout_count: layouts.len() as u32,
                p_set_layouts: layouts.as_ptr(),
                ..Default::default()
            })
            .map_err(|e| RendererError::vk(e, "skinned shadowed layout"))?;
        self.skinned_shadowed_pipeline = retained.build_skinned_lit_pipeline(
            ctx,
            include_bytes!(concat!(
                env!("OUT_DIR"),
                "/instanced_proxy_skinned_shadowed.spv"
            )),
            main_render_pass,
            self.skinned_shadowed_layout,
            "skinned shadowed proxy pipeline",
        )?;

        // --- The SHADOWED plain lit sets (the vehicle kind
        // receiving): the same shape without the pose binding — the
        // PLAIN vehicle shader (instanced_proxy_shadowed.spv,
        // locations 0-7) is the pipeline's own input.
        let plain_bindings = [
            shadowed_albedo_binding,
            binding(2, uniform_dynamic, both),
            binding(3, uniform, frag),
            binding(4, sampled, frag),
        ];
        let plain_sizes =
            [combined, uniform_dynamic, uniform, sampled].map(|ty| ftypes::DescriptorPoolSize {
                ty,
                descriptor_count: set_count,
            });
        let (plain_pool, plain_layout, plain_sets) =
            super::descriptors::create_sets::<{ MATERIAL_COUNT * 2 }>(
                ctx,
                &plain_bindings,
                &plain_sizes,
                set_count,
            )?;
        for material in 0..MATERIAL_COUNT {
            let view = corner.texture_view(material);
            let material_info = [ftypes::DescriptorBufferInfo {
                buffer: uniform_buffer,
                offset: corner.material_offset(material),
                range: std::mem::size_of::<[f32; 4]>() as u64,
            }];
            for slot in 0..slots {
                let set = plain_sets[material * slots + slot];
                let image = [ftypes::DescriptorImageInfo {
                    image_view: view,
                    image_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    // COOK item 4: the prototype's per-material write.
                    sampler: per_material.map_or(ftypes::Sampler::null(), |table| table[material]),
                }];
                let map = [ftypes::DescriptorImageInfo {
                    image_view: shadows.map_view(slot),
                    image_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    ..Default::default()
                }];
                let frame = [ftypes::DescriptorBufferInfo {
                    buffer: shadow_frame_buffer,
                    offset: 0,
                    range: super::shadow_draw::SHADOW_FRAME_PARAMS_SIZE,
                }];
                // As above: each count is its own slice's length; the
                // arrays and writes are stack locals.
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
                        descriptor_type: uniform_dynamic,
                        descriptor_count: frame.len() as u32,
                        p_buffer_info: frame.as_ptr(),
                        ..Default::default()
                    },
                    ftypes::WriteDescriptorSet {
                        dst_set: set,
                        dst_binding: 3,
                        descriptor_type: uniform,
                        descriptor_count: material_info.len() as u32,
                        p_buffer_info: material_info.as_ptr(),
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
                ctx.ffi_device().update_descriptor_sets(&writes, &[]);
            }
        }
        self.plain_shadowed_pool = plain_pool;
        self.plain_shadowed_set_layout = plain_layout;
        self.plain_shadowed_sets = plain_sets;
        // The layout is owned by this state from installation; the
        // wrapper carries the FFI unsafe inside; the result rides the
        // types::Result choke.
        let layouts = [plain_layout];
        self.plain_shadowed_layout = ctx
            .ffi_device()
            .create_pipeline_layout(&ftypes::PipelineLayoutCreateInfo {
                set_layout_count: layouts.len() as u32,
                p_set_layouts: layouts.as_ptr(),
                ..Default::default()
            })
            .map_err(|e| RendererError::vk(e, "plain shadowed proxy layout"))?;
        // The VEHICLE kind's shader — instanced_proxy_shadowed.spv
        // (the PLAIN vertex input), never the skinned variant: the
        // skinned module's locations 8-10 do not exist in the
        // 32-byte ProxyVertex stream (the first 4b draft built this
        // pipeline from the skinned shader — caught in this repair).
        self.plain_shadowed_pipeline = retained.build_plain_lit_pipeline(
            ctx,
            include_bytes!(concat!(env!("OUT_DIR"), "/instanced_proxy_shadowed.spv")),
            main_render_pass,
            self.plain_shadowed_layout,
            "plain shadowed proxy pipeline",
        )?;

        Ok(())
    }

    /// P5 §1.3 (A11/R1): re-ensures this state's binding-5 sets
    /// against the RETAINED pose storage's CURRENT buffer and range.
    /// A no-op while the recorded binding matches (the steady state
    /// — the staleness token is the buffer handle and slot range the
    /// build wrote); after a pose-carve GROWTH the retained buffer
    /// was re-created, so this rewrites the skinned DEPTH set and
    /// every skinned shadowed receiving set's binding 5 (the plain
    /// vehicle family has no pose binding — the build's own shape).
    ///
    /// # The sync discipline
    /// The rewrite happens only when STALE, under
    /// `device_wait_idle`: a previously-submitted command buffer may
    /// still bind these sets (the growth already drained the device,
    /// but this re-ensure also covers the shadowed frame that FOLLOWS
    /// a growth by a frame or more — the frame whose ladder reaches
    /// the shadowed family after the growth frame's did not), and
    /// updating a descriptor set while a pending command buffer
    /// references it is the hazard the stall precludes. Bounded by
    /// the growth-event count (rare, counted on the context's
    /// monotonic arena counter — this stall is that event's tail,
    /// not a new one).
    pub(super) fn ensure_pose_binding(
        &mut self,
        ctx: &VulkanContext,
        retained: &SkinnedRetained,
    ) -> Result<(), RendererError> {
        let buffer = retained.pose_buffer();
        let range = retained.slot_bytes();
        if self.pose_binding_buffer == buffer && self.pose_binding_range == range {
            return Ok(());
        }
        // SAFETY: device_wait_idle proves no pending command buffer
        // binds these sets; the sets are this state's own, allocated
        // for exactly this binding (the build's own write shape).
        // The stall is the renderer's own ordered-teardown helper.
        super::device_idle(ctx)?;
        let storage_dynamic = ftypes::DescriptorType::STORAGE_BUFFER_DYNAMIC;
        let poses = [ftypes::DescriptorBufferInfo {
            buffer,
            offset: 0,
            range,
        }];
        let write = |set: ftypes::DescriptorSet| ftypes::WriteDescriptorSet {
            dst_set: set,
            dst_binding: 5,
            descriptor_type: storage_dynamic,
            descriptor_count: poses.len() as u32,
            p_buffer_info: poses.as_ptr(),
            ..Default::default()
        };
        // The depth set first, then every skinned receiving set (the
        // plain vehicle family has no pose binding — the build's own
        // shape); two updates. The fixed-size map result is an array,
        // not a heap collection: the GrowthWindow-driven pose-tier
        // rewrite keeps the ash era's zero-allocation posture.
        ctx.ffi_device()
            .update_descriptor_sets(&[write(self.skinned_depth_set)], &[]);
        let receiving = self.skinned_shadowed_sets.map(write);
        ctx.ffi_device().update_descriptor_sets(&receiving, &[]);
        self.pose_binding_buffer = buffer;
        self.pose_binding_range = range;
        Ok(())
    }

    /// The npc kind's skinned shadowed pipeline layout and set for
    /// `material` and `slot`, plus the dynamic offsets ([frame,
    /// pose]). The caller must validate `material < MATERIAL_COUNT`.
    /// Note: the pose offset comes from the external `skinned` state
    /// passed to `record_depth_casts`, not stored in this structure.
    pub(super) fn skinned_shadowed_bind(
        &self,
        material: u32,
        slot: usize,
        shadows_frame_stride: u32,
        skinned_pose_offset: u32,
    ) -> (ftypes::PipelineLayout, ftypes::DescriptorSet, [u32; 2]) {
        let set = self.skinned_shadowed_sets[material as usize * 2 + slot];
        (
            self.skinned_shadowed_layout,
            set,
            [slot as u32 * shadows_frame_stride, skinned_pose_offset],
        )
    }

    /// The vehicle kind's plain shadowed pipeline layout and set for
    /// `material` and `slot`, plus the dynamic offset ([frame]).
    pub(super) fn plain_shadowed_bind(
        &self,
        material: u32,
        slot: usize,
        shadows_frame_stride: u32,
    ) -> (ftypes::PipelineLayout, ftypes::DescriptorSet, u32) {
        let set = self.plain_shadowed_sets[material as usize * 2 + slot];
        (
            self.plain_shadowed_layout,
            set,
            slot as u32 * shadows_frame_stride,
        )
    }

    /// The main-pass skinned shadowed pipeline handle.
    pub(super) fn skinned_shadowed_pipeline(&self) -> ftypes::Pipeline {
        self.skinned_shadowed_pipeline
    }

    /// The main-pass plain shadowed pipeline handle.
    pub(super) fn plain_shadowed_pipeline(&self) -> ftypes::Pipeline {
        self.plain_shadowed_pipeline
    }

    /// Creates the HDR-pass shadowed proxy pipeline variants if absent
    /// (the lazy discipline one level deeper: the first populated
    /// SHADOWED POST frame pays the two one-time pipelines; postless
    /// and unshadowed-populated frames never do). The SAME shader
    /// modules, pipeline layouts, and descriptor sets serve both passes
    /// — only the render pass (and its color attachment format) differs,
    /// so nothing else is created. A failure between the two builds
    /// leaves the built one owned by this state (released at teardown
    /// exactly once — the partial-construction discipline); the method
    /// is idempotent and re-ensures only what is missing.
    pub(super) fn ensure_hdr(
        &mut self,
        ctx: &VulkanContext,
        retained: &SkinnedRetained,
        hdr_render_pass: ftypes::RenderPass,
    ) -> Result<(), RendererError> {
        if self.skinned_shadowed_hdr.is_none() {
            self.skinned_shadowed_hdr = Some(retained.build_skinned_lit_pipeline(
                ctx,
                include_bytes!(concat!(
                    env!("OUT_DIR"),
                    "/instanced_proxy_skinned_shadowed.spv"
                )),
                hdr_render_pass,
                self.skinned_shadowed_layout,
                "skinned shadowed proxy hdr pipeline",
            )?);
        }
        if self.plain_shadowed_hdr.is_none() {
            self.plain_shadowed_hdr = Some(retained.build_plain_lit_pipeline(
                ctx,
                include_bytes!(concat!(env!("OUT_DIR"), "/instanced_proxy_shadowed.spv")),
                hdr_render_pass,
                self.plain_shadowed_layout,
                "plain shadowed proxy hdr pipeline",
            )?);
        }
        Ok(())
    }

    /// The npc kind's HDR-pass shadowed pipeline handle, when ensured.
    pub(super) fn skinned_shadowed_hdr(&self) -> Option<ftypes::Pipeline> {
        self.skinned_shadowed_hdr
    }

    /// The vehicle kind's HDR-pass shadowed pipeline handle, when ensured.
    pub(super) fn plain_shadowed_hdr(&self) -> Option<ftypes::Pipeline> {
        self.plain_shadowed_hdr
    }

    /// Releases every handle exactly once; valid for both the
    /// fully-built and the partial state (null handles denote
    /// partial construction).
    pub(super) fn release(&mut self, ctx: &VulkanContext) {
        // Owned by this state; the owning PipelineState is destroyed
        // only while the device is idle (replacement waits; teardown
        // waits), after the pipelines reading the shadow state's depth
        // pass and the skinned state's pose buffer. The wrappers carry
        // the FFI unsafe inside; the four destruction rungs keep their
        // exact order.
        for pipeline in [
            self.skinned_depth_pipeline,
            self.plain_depth_pipeline,
            self.skinned_shadowed_pipeline,
            self.plain_shadowed_pipeline,
            self.skinned_shadowed_hdr
                .unwrap_or(ftypes::Pipeline::null()),
            self.plain_shadowed_hdr.unwrap_or(ftypes::Pipeline::null()),
        ] {
            if pipeline != ftypes::Pipeline::null() {
                ctx.ffi_device().destroy_pipeline(pipeline);
            }
        }
        for layout in [
            self.skinned_depth_layout,
            self.skinned_shadowed_layout,
            self.plain_shadowed_layout,
        ] {
            if layout != ftypes::PipelineLayout::null() {
                ctx.ffi_device().destroy_pipeline_layout(layout);
            }
        }
        for pool in [
            self.skinned_depth_pool,
            self.skinned_shadowed_pool,
            self.plain_shadowed_pool,
        ] {
            if pool != ftypes::DescriptorPool::null() {
                ctx.ffi_device().destroy_descriptor_pool(pool);
            }
        }
        for layout in [
            self.skinned_depth_set_layout,
            self.skinned_shadowed_set_layout,
            self.plain_shadowed_set_layout,
        ] {
            if layout != ftypes::DescriptorSetLayout::null() {
                ctx.ffi_device().destroy_descriptor_set_layout(layout);
            }
        }
        self.skinned_depth_pipeline = ftypes::Pipeline::null();
        self.plain_depth_pipeline = ftypes::Pipeline::null();
        self.skinned_shadowed_pipeline = ftypes::Pipeline::null();
        self.plain_shadowed_pipeline = ftypes::Pipeline::null();
        self.skinned_shadowed_hdr = None;
        self.plain_shadowed_hdr = None;
        self.skinned_depth_layout = ftypes::PipelineLayout::null();
        self.skinned_shadowed_layout = ftypes::PipelineLayout::null();
        self.plain_shadowed_layout = ftypes::PipelineLayout::null();
        self.skinned_depth_pool = ftypes::DescriptorPool::null();
        self.skinned_shadowed_pool = ftypes::DescriptorPool::null();
        self.plain_shadowed_pool = ftypes::DescriptorPool::null();
        self.skinned_depth_set_layout = ftypes::DescriptorSetLayout::null();
        self.skinned_shadowed_set_layout = ftypes::DescriptorSetLayout::null();
        self.plain_shadowed_set_layout = ftypes::DescriptorSetLayout::null();
    }

    /// Records the proxy casts into this slot's shadow map, INSIDE
    /// the depth pass's render pass (the caller has begun it and
    /// drawn the corner mesh; this binds each populated kind's depth
    /// pipeline and draws the same instance ranges the lit pass will
    /// draw). Returns the recorded draw-call count.
    ///
    /// THE RAIN KIND NEVER CASTS (the Era-2 package C documented
    /// exclusion): translucent streaks have no silhouette, so this
    /// pass submits the npc and vehicle kinds ONLY — there is no
    /// rain arm here by design; the shadowed populated path carries
    /// rain through the LIT pass alone.
    ///
    /// # Safety
    /// `cmd` is recording INSIDE the depth pass; the slot's instance
    /// and pose regions hold this frame's bytes (written after the
    /// fence wait, before the pass began).
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn record_depth_casts(
        &self,
        ctx: &VulkanContext,
        cmd: ftypes::CommandBuffer,
        _corner: &CornerResources,
        shadows: &super::shadow_draw::ShadowResources,
        retained: &SkinnedRetained,
        slot: usize,
        upload: &super::proxy_draw::ProxyFrameUpload<'_>,
        proxy: &super::proxy_draw::ProxyResources,
    ) -> u32 {
        let frame_offset = slot as u32 * shadows.frame_stride();
        let pose_offset = retained.pose_offset(slot);
        let mut calls = 0;

        // NPC kind (the skinned depth pipeline)
        if upload.npc_count > 0 {
            // The command buffer is recording inside the shadow depth
            // pass; the pipeline, layout, set, instance buffer, and
            // indirect buffer are live owner state. The wrappers carry
            // the documented FFI unsafe inside. L3d's cmd / proxy-handle
            // seams collapse: every value is already ftypes-typed.
            ctx.ffi_device().cmd_bind_pipeline(
                cmd,
                ftypes::PipelineBindPoint::GRAPHICS,
                self.skinned_depth_pipeline,
            );
            ctx.ffi_device().cmd_bind_descriptor_sets(
                cmd,
                ftypes::PipelineBindPoint::GRAPHICS,
                self.skinned_depth_layout,
                0,
                &[self.skinned_depth_set],
                &[frame_offset, pose_offset],
            );
            proxy.bind_kind_buffers(ctx, cmd, super::proxy_draw::ProxyKind::Npc, slot, upload);
            match upload.mode {
                crate::ProxyDrawMode::PerInstance => {
                    let range = super::proxy_draw::kind_instance_range(
                        upload.npc_count,
                        upload.vehicle_count,
                        upload.rain_count,
                        super::proxy_draw::ProxyKind::Npc,
                    );
                    let base =
                        proxy.slot_bytes() * slot as u64 + range.start * INSTANCE_STRIDE as u64;
                    for index in 0..upload.npc_count as u64 {
                        ctx.ffi_device().cmd_bind_vertex_buffers(
                            cmd,
                            1,
                            &[proxy.instances()],
                            &[base + index * INSTANCE_STRIDE as u64],
                        );
                        ctx.ffi_device()
                            .cmd_draw(cmd, proxy.npc_vertices(), 1, 0, 0);
                        calls += 1;
                    }
                }
                crate::ProxyDrawMode::Instanced => {
                    ctx.ffi_device()
                        .cmd_draw(cmd, proxy.npc_vertices(), upload.npc_count, 0, 0);
                    calls += 1;
                }
                crate::ProxyDrawMode::Indirect => {
                    let indirect = proxy.indirect.as_ref().expect(
                        "the indirect ensure discipline makes a missing \
                         command buffer unreachable",
                    );
                    let offset = (slot * crate::proxy_indirect::INDIRECT_SLOT_BYTES) as u64;
                    ctx.ffi_device().cmd_draw_indirect(
                        cmd,
                        indirect.buffer(),
                        offset,
                        1,
                        crate::proxy_indirect::INDIRECT_COMMAND_BYTES as u32,
                    );
                    ctx.indirect_draws_issued
                        .set(ctx.indirect_draws_issued.get() + 1);
                    calls += 1;
                }
            }
        }

        // Vehicle kind (the plain depth pipeline)
        if upload.vehicle_count > 0 {
            // The same depth-pass recording contract: the shadow
            // state's own depth layout and set, this slot's validated
            // offset, and proxy_draw's same-typed handles.
            ctx.ffi_device().cmd_bind_pipeline(
                cmd,
                ftypes::PipelineBindPoint::GRAPHICS,
                self.plain_depth_pipeline,
            );
            ctx.ffi_device().cmd_bind_descriptor_sets(
                cmd,
                ftypes::PipelineBindPoint::GRAPHICS,
                shadows.depth_layout(),
                0,
                &[shadows.depth_set()],
                &[frame_offset],
            );
            proxy.bind_kind_buffers(
                ctx,
                cmd,
                super::proxy_draw::ProxyKind::Vehicle,
                slot,
                upload,
            );
            match upload.mode {
                crate::ProxyDrawMode::PerInstance => {
                    let range = super::proxy_draw::kind_instance_range(
                        upload.npc_count,
                        upload.vehicle_count,
                        upload.rain_count,
                        super::proxy_draw::ProxyKind::Vehicle,
                    );
                    let base =
                        proxy.slot_bytes() * slot as u64 + range.start * INSTANCE_STRIDE as u64;
                    for index in 0..upload.vehicle_count as u64 {
                        ctx.ffi_device().cmd_bind_vertex_buffers(
                            cmd,
                            1,
                            &[proxy.instances()],
                            &[base + index * INSTANCE_STRIDE as u64],
                        );
                        ctx.ffi_device()
                            .cmd_draw(cmd, proxy.vehicle_vertices(), 1, 0, 0);
                        calls += 1;
                    }
                }
                crate::ProxyDrawMode::Instanced => {
                    ctx.ffi_device().cmd_draw(
                        cmd,
                        proxy.vehicle_vertices(),
                        upload.vehicle_count,
                        0,
                        0,
                    );
                    calls += 1;
                }
                crate::ProxyDrawMode::Indirect => {
                    let indirect = proxy.indirect.as_ref().expect(
                        "the indirect ensure discipline makes a missing \
                         command buffer unreachable",
                    );
                    let offset = (slot * crate::proxy_indirect::INDIRECT_SLOT_BYTES
                        + crate::proxy_indirect::INDIRECT_COMMAND_BYTES)
                        as u64;
                    ctx.ffi_device().cmd_draw_indirect(
                        cmd,
                        indirect.buffer(),
                        offset,
                        1,
                        crate::proxy_indirect::INDIRECT_COMMAND_BYTES as u32,
                    );
                    ctx.indirect_draws_issued
                        .set(ctx.indirect_draws_issued.get() + 1);
                    calls += 1;
                }
            }
        }

        calls
    }
}
