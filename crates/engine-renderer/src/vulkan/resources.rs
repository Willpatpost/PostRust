//! Resource allocation and retirement helpers (P4 S4 — design §5.1's
//! resources row): the memory-type lookup, shader-module creation, the
//! static-upload staging path (`with_upload_commands` ->
//! `create_device_local_buffer_with_data`), and the persistently mapped
//! buffer pattern — A20's P5 seam, moved not redesigned. The fault-
//! injection PLAN arithmetic lives here too (the design's resources row
//! owns the fault-injection cells; the cells themselves are
//! `VulkanContext` fields — §5.2 keeps the context's fields exactly —
//! so the movable half, the pure advance logic and its seam tests,
//! lands in this module). Pure move from vulkan.rs (stage S4); no logic
//! changed — only location and visibility.
//!
//! P5 R3 (A20): the per-object staging helpers are now the
//! UNAVAILABLE-POOL fallback — every attach-time buffer upload stages
//! through [`super::staging`]'s pool when a batch exists
//! ([`create_device_local_buffer_staged`], the destination-creation
//! half shared byte-for-byte with the retained helper); the throwaway
//! HOST_VISIBLE pairs survive only for devices that cannot back the
//! pool, keeping exactly the pre-R3 behavior there.
//!
//! L3g (the resource-management band's opener — design §8): the
//! module's Vulkan calls ride the hand-rolled chain end to end — the
//! device surface on `ctx.ffi_device()` (the eighteen-method set the
//! L3g wrapper growth carried: the one-shot staging
//! pool/command-buffer/fence/submit/recording chain, the buffer
//! create/size/bind/map/copy/destroy ladder, the shader-module
//! creation). Two named interior seams remain by ruling: the
//! instance-level memory-properties query rides the ash Instance
//! veneer (the lead's L3c ruling's form — the context exposes no
//! hand-rolled Instance face; collapses at the context-residue
//! landing), and `VulkanContext::allocate_memory` keeps its vk-typed
//! info face (the un-migrated callers constrain the signature).
//! Behaviour is byte-identical: every conversion is a value-identical
//! raw round-trip, named at its edge.

use ash::vk;
// The ash Handle trait — the interior seam's ash→ffi conversions read
// the ash handles' `as_raw` through it (the ffi side's `from_raw` is
// inherent on the transcriptions; no conflict — the L3a pattern).
use ash::vk::Handle;

use super::RendererError;
use super::context::VulkanContext;
use super::ffi::types;
use crate::config::{TargetFaultSite, TargetFaultStage};

pub(super) fn find_memory_type(
    ctx: &VulkanContext,
    type_bits: u32,
    properties: types::MemoryPropertyFlags,
) -> Option<u32> {
    // Interior seam (design §9 — the L2 artifact §3 seam 1; the lead's
    // L3c ruling): the instance-level memory-properties query rides the
    // ash Instance veneer — our Instance wrapper carries no
    // memory-properties method and the context exposes no hand-rolled
    // Instance face (no field, no accessor: the FfiInstance is a `new()`
    // local — an accessor for ONE site would be the coexistence
    // machinery the ruling rejected), so the query rides the veneer,
    // whose closure rides our GIPA (the same loader pointer ash would
    // load). Identical to sky_draw's/corner.rs's property queries — ALL
    // collapse at the context-residue landing (the design §8 band that
    // owns the context's field types), in one stroke.
    // SAFETY: ash FFI — an instance-level query on the context's
    // own live handles (the manifest's Lifetime invariant); the
    // memory properties are a plain copy this scan reads.
    let memory_properties = unsafe {
        ctx.instance
            .get_physical_device_memory_properties(ctx.physical_device)
    };
    for (index, memory_type) in memory_properties.memory_types.iter().enumerate() {
        // The queried flags convert ash→ffi at this seam's edge; the
        // ffi transcription's `contains` is the registry's own subset
        // check (the identical formula — the value-identical round-trip).
        if type_bits & (1 << index) != 0
            && types::MemoryPropertyFlags::from_raw(memory_type.property_flags.as_raw())
                .contains(properties)
        {
            return Some(index as u32);
        }
    }
    None
}

pub(super) fn create_shader_module(
    ctx: &VulkanContext,
    spirv: &[u8],
) -> Result<types::ShaderModule, RendererError> {
    let words: Vec<u32> = spirv
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_le_bytes(*word))
        .collect();
    // The create-info construction is MANUAL (the L2b standing law —
    // the code's size/pointer pair stated explicitly from the same
    // buffer its pointer rides): `code_size` is the words' BYTE size
    // (the registry's size_t field), `p_code` their base — the ash
    // builder's exact derivation, stated instead of implied.
    let info = types::ShaderModuleCreateInfo {
        code_size: words.len() * core::mem::size_of::<u32>(),
        p_code: words.as_ptr(),
        ..Default::default()
    };
    // The wrapper carries the unsafe inside (the Vulkan contract is the
    // caller's): the words vector is alive in scope for the call; the
    // module is the caller's own from creation (the callers track it for
    // exactly-once destruction — the pipeline builder's modules vec, the
    // depth-pipeline builders' local).
    ctx.ffi_device()
        .create_shader_module(&info)
        .map_err(|error| {
            RendererError::vk(vk::Result::from_raw(error.as_raw()), "create_shader_module")
        })
}

/// Records an init-time transfer on the graphics queue. The staging resources
/// may be released or reused only after the fence signals.
///
/// P5 R0 (§9.4, the attach/upload census): every COMPLETED call
/// records one one-shot staging submission plus its blocking-wait
/// duration through [`VulkanContext::record_upload_submit`] — the
/// helper's whole per-object machinery (fresh pool, command
/// buffer, fence, submit, blocking wait, destruction) is exactly
/// what the census row counts, and exactly what A20/R3's pool
/// replaces. A call that fails before the wait counts nothing
/// (never overcounted); the timing is two `Instant::now()` reads
/// on an attach-only path, never the frame path.
pub(super) fn with_upload_commands(
    ctx: &VulkanContext,
    record: impl FnOnce(types::CommandBuffer),
) -> Result<(), RendererError> {
    let mut pool = types::CommandPool::null();
    let mut fence = types::Fence::null();
    let mut blocking_wait = std::time::Duration::ZERO;
    let result = (|| {
        // The create-info construction is MANUAL (the L2b standing law —
        // every count stated explicitly; this info's only count rides a
        // scalar: the context's own graphics family).
        let pool_info = types::CommandPoolCreateInfo {
            queue_family_index: ctx.graphics_family,
            ..Default::default()
        };
        // The wrapper carries the unsafe inside (the Vulkan contract is
        // the caller's): a fresh device object tracked in the `pool`
        // local for the cleanup below (the finding-G discipline at
        // helper scale); the family is the context's own graphics family.
        pool = ctx
            .ffi_device()
            .create_command_pool(&pool_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "staging command pool")
            })?;
        let command_info = types::CommandBufferAllocateInfo {
            command_pool: pool,
            level: types::CommandBufferLevel::PRIMARY,
            // Exactly one primary buffer — the count stated; the `[0]`
            // read below is in bounds.
            command_buffer_count: 1,
            ..Default::default()
        };
        // Allocated from the pool just created (tracked in the local
        // above); the wrapper returns exactly the info's count handles.
        let command = ctx
            .ffi_device()
            .allocate_command_buffers(&command_info)
            .map_err(|error| {
                RendererError::vk(
                    vk::Result::from_raw(error.as_raw()),
                    "staging command buffer",
                )
            })?[0];
        // The one-shot upload sequence — the command buffer is freshly
        // allocated (initial state, legal to begin), the submit carries
        // no waits and signals the fresh fence tracked in the local, and
        // the blocking wait inside completes the submission before the
        // cleanup below destroys the pool (releasing the buffer with it
        // — the fn doc's release rule). Each step carries its own
        // SAFETY inside the wrapper.
        ctx.ffi_device()
            .begin_command_buffer(
                command,
                &types::CommandBufferBeginInfo {
                    flags: types::CommandBufferUsageFlags::ONE_TIME_SUBMIT,
                    ..Default::default()
                },
            )
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "begin staging")
            })?;
        record(command);
        ctx.ffi_device()
            .end_command_buffer(command)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "end staging")
            })?;
        fence = ctx
            .ffi_device()
            .create_fence(&types::FenceCreateInfo::default())
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "staging fence")
            })?;
        let staging_commands = [command];
        // The create-info construction is MANUAL (the L2b standing law):
        // the command-buffer count/pointer pair rides the one-element
        // slice (the count IS its `len()`); the two semaphore pairs are
        // the stated zeros (no waits, no signals — the pair stays
        // stated: the driver reads both together).
        let submit_info = types::SubmitInfo {
            wait_semaphore_count: 0,
            p_wait_semaphores: core::ptr::null(),
            command_buffer_count: staging_commands.len() as u32,
            p_command_buffers: staging_commands.as_ptr(),
            signal_semaphore_count: 0,
            p_signal_semaphores: core::ptr::null(),
            ..Default::default()
        };
        // The queue handle is the context's own (the ash-typed field —
        // the interior seam; the raw value round-trips identically).
        ctx.ffi_device()
            .queue_submit(
                types::Queue::from_raw(ctx.graphics_queue.as_raw()),
                &[submit_info],
                fence,
            )
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "staging submit")
            })?;
        let wait_started = std::time::Instant::now();
        ctx.ffi_device()
            .wait_for_fences(&[fence], true, u64::MAX)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "staging wait")
            })?;
        blocking_wait = wait_started.elapsed();
        Ok(())
    })();
    if result.is_ok() {
        ctx.record_upload_submit(blocking_wait);
    }
    // A successful submit was waited above (or the device was lost).
    // Destroying the pool also releases its single primary command buffer.
    ctx.ffi_device().destroy_fence(fence);
    ctx.ffi_device().destroy_command_pool(pool);
    result
}

pub(super) fn create_device_local_buffer_with_data(
    ctx: &VulkanContext,
    usage: types::BufferUsageFlags,
    data: &[u8],
) -> Result<(types::Buffer, types::DeviceMemory), RendererError> {
    let size = data.len() as types::DeviceSize;
    // Partial-initialization cleanup (corrective finding G): tracked
    // handles are released when any step fails; the success path inside
    // the closure releases the one-shot upload resources itself and
    // nulls them so "non-null ⇒ needs release" always holds.
    let mut buffer = types::Buffer::null();
    let mut memory = types::DeviceMemory::null();
    let mut staging = types::Buffer::null();
    let mut staging_memory = types::DeviceMemory::null();
    let result = (|| -> Result<(), RendererError> {
        // The create-info construction is MANUAL (the L2b standing law):
        // the sharing-mode family pair is the stated zeros (EXCLUSIVE —
        // no per-queue family list; the pair stays stated: the driver
        // reads both together).
        let buffer_info = types::BufferCreateInfo {
            size,
            // The staging copy's destination must allow transfers
            // (VUID-vkCmdCopyBuffer-dstBuffer-00120 — surfaced by the
            // CI validation-enabled smoke, invisible to the layer-less
            // pod kit).
            usage: usage | types::BufferUsageFlags::TRANSFER_DST,
            sharing_mode: types::SharingMode::EXCLUSIVE,
            queue_family_index_count: 0,
            p_queue_family_indices: core::ptr::null(),
            ..Default::default()
        };
        // A fresh device object tracked in the `buffer` local (the
        // finding-G cleanup below releases exactly what exists, null
        // until created); the create-info references locals in scope.
        buffer = ctx
            .ffi_device()
            .create_buffer(&buffer_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "create_buffer")
            })?;
        // The buffer was just created and tracked; the requirements query
        // is a plain copy (the wrapper carries the unsafe inside).
        let requirements = ctx.ffi_device().get_buffer_memory_requirements(buffer);
        let memory_index = find_memory_type(
            ctx,
            requirements.memory_type_bits,
            types::MemoryPropertyFlags::DEVICE_LOCAL,
        )
        .ok_or_else(|| RendererError::NoDevice("no DEVICE_LOCAL memory".into()))?;
        // Interior seam (design §9): VulkanContext::allocate_memory keeps
        // its ash-typed info face (the un-migrated callers constrain the
        // signature) — the construction + conversion pair value-identical.
        let memory_info = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size)
            .memory_type_index(memory_index);
        // SAFETY: the unsafe fn's documented contract — the info is
        // valid for this device (the type index from the requirements
        // above) and the caller owns the returned memory (tracked in the
        // `memory` local; the ffi transcription is the raw value's
        // round-trip).
        let allocated = unsafe { ctx.allocate_memory(&memory_info) }.map_err(|error| {
            RendererError::vk(vk::Result::from_raw(error.as_raw()), "allocate_memory")
        })?;
        memory = types::DeviceMemory::from_raw(allocated.as_raw());
        // The buffer and memory are this helper's own fresh tracked pair,
        // each never bound before (Vulkan allows exactly one binding),
        // sized by the requirements the same pair produced.
        ctx.ffi_device()
            .bind_buffer_memory(buffer, memory, 0)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "bind_buffer_memory")
            })?;

        // Staging upload: HOST_VISIBLE staging buffer → copy command → fence wait.
        let staging_info = types::BufferCreateInfo {
            size,
            usage: types::BufferUsageFlags::TRANSFER_SRC,
            sharing_mode: types::SharingMode::EXCLUSIVE,
            queue_family_index_count: 0,
            p_queue_family_indices: core::ptr::null(),
            ..Default::default()
        };
        // A fresh device object tracked in the `staging` local (the same
        // finding-G cleanup).
        staging = ctx
            .ffi_device()
            .create_buffer(&staging_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "create staging")
            })?;
        // The staging buffer was just created and tracked; the
        // requirements query is a plain copy.
        let staging_requirements = ctx.ffi_device().get_buffer_memory_requirements(staging);
        let staging_index = find_memory_type(
            ctx,
            staging_requirements.memory_type_bits,
            types::MemoryPropertyFlags::HOST_VISIBLE | types::MemoryPropertyFlags::HOST_COHERENT,
        )
        .ok_or_else(|| RendererError::NoDevice("no HOST_VISIBLE memory".into()))?;
        // Interior seam: allocate_memory's ash-typed info face (as above).
        let staging_memory_info = vk::MemoryAllocateInfo::default()
            .allocation_size(staging_requirements.size)
            .memory_type_index(staging_index);
        // SAFETY: the unsafe fn's documented contract — the info is
        // valid for this device and the caller owns the returned memory
        // (tracked in the `staging_memory` local; the ffi transcription
        // is the raw value's round-trip).
        let allocated_staging =
            unsafe { ctx.allocate_memory(&staging_memory_info) }.map_err(|error| {
                RendererError::vk(
                    vk::Result::from_raw(error.as_raw()),
                    "allocate staging memory",
                )
            })?;
        staging_memory = types::DeviceMemory::from_raw(allocated_staging.as_raw());
        // The staging pair is this helper's own fresh tracked pair, each
        // never bound before (Vulkan allows exactly one binding).
        ctx.ffi_device()
            .bind_buffer_memory(staging, staging_memory, 0)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "bind staging memory")
            })?;
        // The staging memory is this helper's own HOST_VISIBLE|HOST_COHERENT
        // pair (the type selection above); the map covers `size` bytes
        // within the requirements-sized allocation, the copy writes exactly
        // `data.len()` == `size` bytes, and the unmap closes the mapping
        // before any failure-path cleanup runs.
        let mapped = ctx
            .ffi_device()
            .map_memory(staging_memory, 0, size, types::MemoryMapFlags::empty())
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "map staging")
            })?;
        // SAFETY: the staging memory is this helper's own
        // HOST_VISIBLE|HOST_COHERENT pair (the type selection above);
        // the map covers `size` bytes within the
        // requirements-sized allocation, the copy writes exactly
        // `data.len()` == `size` bytes into the mapped region, and the
        // unmap below closes the mapping before any failure-path
        // cleanup runs.
        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr(), mapped as *mut u8, data.len());
        }
        ctx.ffi_device().unmap_memory(staging_memory);

        // The closure records into the command buffer the helper has
        // begun (its own block's contract above); the staged copy's source
        // and destination are this helper's own live pair with the same
        // `size`, and the helper's fence wait completes the copy before
        // either is released.
        with_upload_commands(ctx, |command| {
            ctx.ffi_device().cmd_copy_buffer(
                command,
                staging,
                buffer,
                &[types::BufferCopy {
                    src_offset: 0,
                    dst_offset: 0,
                    size,
                }],
            );
        })?;
        // The with_upload_commands wait above completed the copy — no
        // pending submission reads the pair — and each handle is destroyed
        // exactly once (nulled immediately; the failure cleanup below then
        // sees dead handles).
        ctx.ffi_device().destroy_buffer(staging);
        staging = types::Buffer::null();
        ctx.ffi_device().free_memory(staging_memory);
        staging_memory = types::DeviceMemory::null();
        Ok(())
    })();
    match result {
        Ok(()) => {
            // P5 R0 (§9.4): one completed device-local buffer upload
            // through a throwaway HOST_VISIBLE staging pair (created
            // and destroyed inside the closure above) — the census
            // row's buffer-half staging object count.
            ctx.record_staged_buffer_upload();
            Ok((buffer, memory))
        }
        Err(error) => {
            // The finding-G cleanup — exactly the tracked handles, each
            // exactly once (null until created); any failed submit inside
            // was waited or never happened (the helper's own discipline),
            // so nothing pending references them.
            if staging != types::Buffer::null() {
                ctx.ffi_device().destroy_buffer(staging);
            }
            if staging_memory != types::DeviceMemory::null() {
                ctx.ffi_device().free_memory(staging_memory);
            }
            if buffer != types::Buffer::null() {
                ctx.ffi_device().destroy_buffer(buffer);
            }
            if memory != types::DeviceMemory::null() {
                ctx.ffi_device().free_memory(memory);
            }
            Err(error)
        }
    }
}

/// P5 R3 (A20, design §4.3): the POOLED form of
/// [`create_device_local_buffer_with_data`] — the destination's
/// creation is the retained helper's own (byte-identical: the same
/// buffer, memory-type, and binding steps, the same partial-failure
/// discipline), while the staging rides the CALLER'S batch (one
/// shared, persistently mapped pool region instead of a throwaway
/// HOST_VISIBLE pair; the copy is recorded into the batch's replay
/// log and executes at the batch's ONE submit). Callers with no
/// batch (the pool unavailable on this device) keep the retained
/// per-object helper — exactly the pre-R3 behavior.
pub(super) fn create_device_local_buffer_staged(
    batch: &mut super::staging::StagingBatch<'_>,
    usage: types::BufferUsageFlags,
    data: &[u8],
) -> Result<(types::Buffer, types::DeviceMemory), RendererError> {
    let ctx = batch.ctx();
    let (buffer, memory) =
        create_device_local_buffer_pair(ctx, usage, data.len() as types::DeviceSize)?;
    // The pooled staging: one region in the shared backing, one
    // recorded copy — the bytes and the destination semantics
    // identical to the per-object path's pair-and-copy. T03 §3.3:
    // the DESTINATION registers with the open batch — on a
    // `SubmittedUnwaited` flush the registration moves to the
    // ticket's quarantine (the caller is then forbidden to
    // destroy these handles: a submitted copy may still reference
    // them); on every other disposition the registration is
    // discarded (the caller owns the pair).
    let region = batch.stage(data)?;
    // Interior seam (design §9): staging.rs is un-migrated — the
    // destination's `dst` handle + the enum's pair round-trip at these
    // edges (value-identical). Collapses at staging.rs's own landing.
    batch.record_buffer_copy(vk::Buffer::from_raw(buffer.as_raw()), 0, region);
    batch.register_destination(super::staging::StagingDestination::Buffer {
        buffer: vk::Buffer::from_raw(buffer.as_raw()),
        memory: vk::DeviceMemory::from_raw(memory.as_raw()),
    });
    Ok((buffer, memory))
}

/// R10 (the chunked attach arm's creation half): the DEVICE-LOCAL
/// pair alone — the retained helper's creation steps (buffer,
/// DEVICE_LOCAL memory, binding, the TRANSFER_DST usage bit the
/// staged copy's VUID needs), WITHOUT any staging. The monolithic
/// pooled helper above composes this with the whole-item staging;
/// the chunked arm creates the pair ONCE at the mesh's full size and
/// stages its SLICES across the chunks (each slice a
/// `record_buffer_copy` at its own destination offset). Partial-
/// failure safe (the tracked handles release on any step's failure).
pub(super) fn create_device_local_buffer_pair(
    ctx: &VulkanContext,
    usage: types::BufferUsageFlags,
    size: types::DeviceSize,
) -> Result<(types::Buffer, types::DeviceMemory), RendererError> {
    // Partial-initialization cleanup (corrective finding G), the
    // retained helper's own discipline: tracked handles are released
    // when any step fails.
    let mut buffer = types::Buffer::null();
    let mut memory = types::DeviceMemory::null();
    let result = (|| -> Result<(), RendererError> {
        // The create-info construction is MANUAL (the L2b standing law):
        // the sharing-mode family pair is the stated zeros (EXCLUSIVE).
        let buffer_info = types::BufferCreateInfo {
            size,
            // The staging copy's destination must allow transfers
            // (VUID-VkCmdCopyBuffer-dstBuffer-00120 — surfaced by the
            // CI validation-enabled smoke, invisible to the layer-less
            // pod kit).
            usage: usage | types::BufferUsageFlags::TRANSFER_DST,
            sharing_mode: types::SharingMode::EXCLUSIVE,
            queue_family_index_count: 0,
            p_queue_family_indices: core::ptr::null(),
            ..Default::default()
        };
        // A fresh device object tracked in the `buffer` local (the
        // finding-G cleanup below); the create-info references locals in
        // scope.
        buffer = ctx
            .ffi_device()
            .create_buffer(&buffer_info)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "create_buffer")
            })?;
        // The buffer was just created and tracked; the requirements query
        // is a plain copy.
        let requirements = ctx.ffi_device().get_buffer_memory_requirements(buffer);
        let memory_index = find_memory_type(
            ctx,
            requirements.memory_type_bits,
            types::MemoryPropertyFlags::DEVICE_LOCAL,
        )
        .ok_or_else(|| RendererError::NoDevice("no DEVICE_LOCAL memory".into()))?;
        // Interior seam (design §9): VulkanContext::allocate_memory keeps
        // its ash-typed info face (the un-migrated callers constrain the
        // signature) — the construction + conversion pair value-identical.
        let memory_info = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size)
            .memory_type_index(memory_index);
        // SAFETY: the unsafe fn's documented contract — the info is
        // valid for this device and the caller owns the returned memory
        // (tracked in the `memory` local; the ffi transcription is the
        // raw value's round-trip).
        let allocated = unsafe { ctx.allocate_memory(&memory_info) }.map_err(|error| {
            RendererError::vk(vk::Result::from_raw(error.as_raw()), "allocate_memory")
        })?;
        memory = types::DeviceMemory::from_raw(allocated.as_raw());
        // The pair is this helper's own fresh tracked pair, each never
        // bound before (Vulkan allows exactly one binding), sized by the
        // requirements the same pair produced.
        ctx.ffi_device()
            .bind_buffer_memory(buffer, memory, 0)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "bind_buffer_memory")
            })?;
        Ok(())
    })();
    match result {
        Ok(()) => Ok((buffer, memory)),
        Err(error) => {
            // Exactly the handles created above, each exactly once (null
            // until created).
            if buffer != types::Buffer::null() {
                ctx.ffi_device().destroy_buffer(buffer);
            }
            if memory != types::DeviceMemory::null() {
                ctx.ffi_device().free_memory(memory);
            }
            Err(error)
        }
    }
}

pub(super) fn create_mapped_buffer(
    ctx: &VulkanContext,
    usage: types::BufferUsageFlags,
    size: types::DeviceSize,
) -> Result<(types::Buffer, types::DeviceMemory, *mut core::ffi::c_void), RendererError> {
    // Partial-initialization cleanup (corrective finding G).
    let mut buffer = types::Buffer::null();
    let mut memory = types::DeviceMemory::null();
    let result = (|| -> Result<*mut core::ffi::c_void, RendererError> {
        // The create-info construction is MANUAL (the L2b standing law):
        // the sharing-mode family pair is the stated zeros (EXCLUSIVE).
        let buffer_info = types::BufferCreateInfo {
            size,
            usage,
            sharing_mode: types::SharingMode::EXCLUSIVE,
            queue_family_index_count: 0,
            p_queue_family_indices: core::ptr::null(),
            ..Default::default()
        };
        // A fresh device object tracked in the `buffer` local (the
        // finding-G cleanup below); the create-info references locals in
        // scope.
        buffer = ctx
            .ffi_device()
            .create_buffer(&buffer_info)
            .map_err(|error| {
                RendererError::vk(
                    vk::Result::from_raw(error.as_raw()),
                    "create overlay buffer",
                )
            })?;
        // The buffer was just created and tracked; the requirements query
        // is a plain copy.
        let requirements = ctx.ffi_device().get_buffer_memory_requirements(buffer);
        let memory_index = find_memory_type(
            ctx,
            requirements.memory_type_bits,
            types::MemoryPropertyFlags::HOST_VISIBLE | types::MemoryPropertyFlags::HOST_COHERENT,
        )
        .ok_or_else(|| RendererError::NoDevice("no HOST_VISIBLE memory".into()))?;
        // Interior seam (design §9): VulkanContext::allocate_memory keeps
        // its ash-typed info face (the un-migrated callers constrain the
        // signature) — the construction + conversion pair value-identical.
        let memory_info = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size)
            .memory_type_index(memory_index);
        // SAFETY: the unsafe fn's documented contract — the info is
        // valid for this device and the caller owns the returned memory
        // (tracked in the `memory` local; the ffi transcription is the
        // raw value's round-trip).
        let allocated = unsafe { ctx.allocate_memory(&memory_info) }.map_err(|error| {
            RendererError::vk(
                vk::Result::from_raw(error.as_raw()),
                "allocate overlay memory",
            )
        })?;
        memory = types::DeviceMemory::from_raw(allocated.as_raw());
        // The pair is this helper's own fresh tracked pair, each never
        // bound before (Vulkan allows exactly one binding).
        ctx.ffi_device()
            .bind_buffer_memory(buffer, memory, 0)
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "bind overlay memory")
            })?;
        // The memory is this helper's own HOST_VISIBLE pair (the type
        // selection above); the map covers `size` bytes within the
        // requirements-sized allocation (offset 0) and the returned
        // pointer is the caller's from creation — every caller unmaps it
        // in its own destroy (the overlay slot, the capture state, the
        // scoped guard, the states' releases).
        let mapped = ctx
            .ffi_device()
            .map_memory(memory, 0, size, types::MemoryMapFlags::empty())
            .map_err(|error| {
                RendererError::vk(vk::Result::from_raw(error.as_raw()), "map overlay")
            })?;
        Ok(mapped)
    })();
    match result {
        Ok(mapped) => Ok((buffer, memory, mapped)),
        Err(error) => {
            // The finding-G cleanup — exactly the tracked handles, each
            // exactly once (null until created; the map is the last
            // fallible step, so a failure path never holds a mapping).
            if buffer != types::Buffer::null() {
                ctx.ffi_device().destroy_buffer(buffer);
            }
            if memory != types::DeviceMemory::null() {
                ctx.ffi_device().free_memory(memory);
            }
            Err(error)
        }
    }
}

/// The fault plan's pure advance logic, extracted so the seam is
/// unit-testable without a Vulkan device (the mock-free discipline:
/// the tests below exercise THIS function, the one
/// [`VulkanContext::check_target_fault`] actually runs).
///
/// A plan matches only when both the site and the stage equal the
/// check's; a match decrements the ordinal, and the fault fires when
/// it reaches zero (consuming the plan). Non-matching checks leave
/// the plan untouched. The ordinal is 1-based; `set_target_fault`
/// clamps it to at least 1.
pub(super) fn advance_target_fault_plan(
    plan: &mut Option<(TargetFaultSite, TargetFaultStage, u32)>,
    site: TargetFaultSite,
    stage: TargetFaultStage,
) -> Option<RendererError> {
    let (plan_site, plan_stage, ordinal) = (*plan)?;
    if plan_site != site || plan_stage != stage {
        return None;
    }
    let remaining = ordinal - 1;
    if remaining == 0 {
        *plan = None;
        Some(RendererError::InjectedFault(format!("{site:?} {stage:?}")))
    } else {
        *plan = Some((plan_site, plan_stage, remaining));
        None
    }
}

/// The LIFECYCLE fault plan's advance logic (CA-01/CA-10/CA-11's
/// seam — the target plan's own discipline on the flat lifecycle
/// site enum): extracted pure so the seam is unit-testable without
/// a Vulkan device, exactly as [`advance_target_fault_plan`] is.
///
/// A plan matches only when the site equals the check's; a match
/// decrements the ordinal, and the fault fires when it reaches zero
/// (consuming the plan). Non-matching checks leave the plan
/// untouched. The ordinal is 1-based; `set_lifecycle_fault` clamps
/// it to at least 1.
pub(super) fn advance_lifecycle_fault_plan(
    plan: &mut Option<(crate::LifecycleFaultSite, u32)>,
    site: crate::LifecycleFaultSite,
) -> Option<RendererError> {
    let (plan_site, ordinal) = (*plan)?;
    if plan_site != site {
        return None;
    }
    let remaining = ordinal - 1;
    if remaining == 0 {
        *plan = None;
        Some(RendererError::InjectedFault(format!("{site:?}")))
    } else {
        *plan = Some((plan_site, remaining));
        None
    }
}

/// A mapped buffer held by a SCOPED OWNER while unpublished (CA-11
/// — the growth-handle-loss fix): [`create_mapped_buffer`] returns
/// a bare `(buffer, memory, mapped)` tuple with no destructor, so
/// any fallible step between the allocation and the replacement
/// point (the arena growth paths' `device_idle`) propagated the
/// error while DROPPING the new handles on the floor — the old
/// bindings stayed intact but the new buffer and its memory leaked
/// for the device's remaining lifetime.
///
/// This guard closes the window: it owns the triple from creation,
/// [`Drop`] destroys exactly what exists (so every `?` between
/// [`Self::create`] and [`Self::commit`] is leak-free by
/// construction), and `commit` disarms it at the replacement point
/// — the one place the caller installs the pieces into live state
/// and retirement of the old carve begins. The design alternative —
/// reordering so the fallible idle wait PRECEDES the allocation —
/// was considered and rejected: it would pin the discipline to
/// today's single fallible step, while the guard covers any future
/// fallible step in the window (the audit's stated shape), at an
/// identical stall profile (one `device_wait_idle` per growth
/// event either way).
///
/// The staging/release events are counted on the context's census
/// pair (`arena_replacements` / `arena_replacement_frees`) so the
/// growth battery can prove the release ran — the
/// target-images/target-frees counters' own discipline.
pub(super) struct ScopedMappedBuffer {
    buffer: types::Buffer,
    memory: types::DeviceMemory,
    /// SAFETY: the mapped pointer is confined to the renderer's
    /// single owning thread exactly like the live states' own mapped
    /// pointers (raw pointers already make this type !Send/!Sync, so
    /// it cannot silently cross threads); valid until `drop` unmaps
    /// the memory it came from.
    mapped: *mut core::ffi::c_void,
    /// The context that created the pair — `Drop` reaches the device
    /// through it.
    ///
    /// SAFETY (RENDER-08, the ctx-outlives-self invariant): the raw
    /// borrow is sound because the context outlives every guard —
    /// the guard exists only inside one ensure/growth call on the
    /// renderer's single owning thread and is committed or dropped
    /// before that call returns, while the `Renderer` that owns the
    /// context is still alive; its `Drop` destroys the context LAST,
    /// after `device_wait_idle`, per the destruction-order manifest
    /// in `vulkan.rs` (the guarantor of exactly that order). Never
    /// dereferenced outside `drop`.
    ctx: *const VulkanContext,
}

impl ScopedMappedBuffer {
    /// Creates the replacement pair through the existing
    /// partial-failure-safe helper and takes ownership of it (the
    /// census pair's staging half counted here). The caller must
    /// keep `ctx` alive and the device valid for the guard's
    /// lifetime (the renderer's single-threaded frame flow owns
    /// both).
    pub(super) fn create(
        ctx: &VulkanContext,
        usage: types::BufferUsageFlags,
        size: types::DeviceSize,
    ) -> Result<Self, RendererError> {
        let (buffer, memory, mapped) = create_mapped_buffer(ctx, usage, size)?;
        ctx.record_arena_replacement_staged();
        Ok(Self {
            buffer,
            memory,
            mapped,
            ctx,
        })
    }

    /// Disarms the guard and hands the pieces to the caller at the
    /// replacement point — the caller installs them into live
    /// state immediately (the steps below the commit are
    /// commit-only). After this call the guard's `Drop` is a no-op.
    pub(super) fn commit(mut self) -> (types::Buffer, types::DeviceMemory, *mut core::ffi::c_void) {
        let pieces = (self.buffer, self.memory, self.mapped);
        self.buffer = types::Buffer::null();
        self.memory = types::DeviceMemory::null();
        self.mapped = core::ptr::null_mut();
        pieces
    }
}

impl Drop for ScopedMappedBuffer {
    fn drop(&mut self) {
        if self.buffer != types::Buffer::null() {
            // SAFETY: (RENDER-08, ctx-outlives-self) dereferencing
            // `self.ctx` is sound because the guard never outlives
            // its context — it is committed (disarmed, its handles
            // nulled) or dropped inside the one ensure/growth call
            // that created it, on the renderer's single owning
            // thread; the `Renderer`'s `Drop` destroys the context
            // LAST, after `device_wait_idle`, per the
            // destruction-order manifest in `vulkan.rs` (the
            // guarantor). The pointer is confined to that thread
            // (see the field's SAFETY note). The releases below run
            // only for a live (non-committed) pair.
            let ctx = unsafe { &*self.ctx };
            // SAFETY: the releases the note above scopes — a live
            // (non-committed) pair only (the enclosing check skips
            // the disarmed null handles), and a non-committed pair
            // is the never-installed replacement: created but never
            // bound to any descriptor set or submitted (the CA-11
            // growth comment's own argument — the commit path
            // installs the pair and disarms the guard only after
            // the drain); the mapping guard makes the unmap
            // exactly-once.
            if !self.mapped.is_null() {
                ctx.ffi_device().unmap_memory(self.memory);
            }
            ctx.ffi_device().destroy_buffer(self.buffer);
            ctx.ffi_device().free_memory(self.memory);
            ctx.record_arena_replacement_released();
        }
    }
}

#[cfg(test)]
mod target_fault_seam_tests {
    use super::advance_target_fault_plan;
    use crate::RendererError;
    use crate::{TargetFaultSite, TargetFaultStage};

    /// A fired plan is consumed: the second matching check passes.
    #[test]
    fn plan_fires_once_then_stays_consumed() {
        let mut plan = Some((TargetFaultSite::Post, TargetFaultStage::Image, 1));
        assert!(
            advance_target_fault_plan(&mut plan, TargetFaultSite::Post, TargetFaultStage::Image)
                .is_some()
        );
        assert_eq!(plan, None);
        assert!(
            advance_target_fault_plan(&mut plan, TargetFaultSite::Post, TargetFaultStage::Image)
                .is_none()
        );
        assert_eq!(plan, None);
    }

    /// Only a matching site AND stage decrements the ordinal; every
    /// other check combination leaves the plan untouched.
    #[test]
    fn ordinal_decrements_only_on_matching_site_and_stage() {
        let mut plan = Some((TargetFaultSite::Post, TargetFaultStage::Image, 3));
        for (site, stage) in [
            (TargetFaultSite::Wet, TargetFaultStage::Image),
            (TargetFaultSite::Shadow, TargetFaultStage::Image),
            (TargetFaultSite::Post, TargetFaultStage::Memory),
            (TargetFaultSite::Post, TargetFaultStage::Framebuffer),
        ] {
            assert!(advance_target_fault_plan(&mut plan, site, stage).is_none());
            assert_eq!(
                plan,
                Some((TargetFaultSite::Post, TargetFaultStage::Image, 3))
            );
        }
        // Three matching checks: the first two decrement, the third fires.
        assert!(
            advance_target_fault_plan(&mut plan, TargetFaultSite::Post, TargetFaultStage::Image)
                .is_none()
        );
        assert_eq!(
            plan,
            Some((TargetFaultSite::Post, TargetFaultStage::Image, 2))
        );
        assert!(
            advance_target_fault_plan(&mut plan, TargetFaultSite::Post, TargetFaultStage::Image)
                .is_none()
        );
        assert_eq!(
            plan,
            Some((TargetFaultSite::Post, TargetFaultStage::Image, 1))
        );
        assert!(
            advance_target_fault_plan(&mut plan, TargetFaultSite::Post, TargetFaultStage::Image)
                .is_some()
        );
        assert_eq!(plan, None);
    }

    /// The fired error names the site and stage (the gate asserts the
    /// variant; the message carries the cell for diagnostics).
    #[test]
    fn the_fired_fault_is_the_injected_variant_naming_its_cell() {
        let mut plan = Some((TargetFaultSite::Shadow, TargetFaultStage::Bind, 1));
        match advance_target_fault_plan(&mut plan, TargetFaultSite::Shadow, TargetFaultStage::Bind)
        {
            Some(RendererError::InjectedFault(message)) => {
                assert!(message.contains("Shadow"), "message: {message}");
                assert!(message.contains("Bind"), "message: {message}");
            }
            other => panic!("expected InjectedFault, got {other:?}"),
        }
    }

    /// An unarmed plan (None) never fires and stays None.
    #[test]
    fn an_unarmed_plan_never_fires() {
        let mut plan = None;
        for site in [
            TargetFaultSite::Post,
            TargetFaultSite::Wet,
            TargetFaultSite::Shadow,
        ] {
            for stage in [
                TargetFaultStage::Image,
                TargetFaultStage::MemoryLookup,
                TargetFaultStage::Memory,
                TargetFaultStage::Bind,
                TargetFaultStage::View,
                TargetFaultStage::Framebuffer,
            ] {
                assert!(advance_target_fault_plan(&mut plan, site, stage).is_none());
            }
        }
        assert_eq!(plan, None);
    }
}

#[cfg(test)]
mod lifecycle_fault_seam_tests {
    use super::advance_lifecycle_fault_plan;
    use crate::LifecycleFaultSite;
    use crate::RendererError;

    /// A fired plan is consumed: the second matching check passes
    /// (the target seam's own first rule, on the lifecycle enum).
    #[test]
    fn plan_fires_once_then_stays_consumed() {
        let mut plan = Some((LifecycleFaultSite::LitPipeline, 1));
        assert!(advance_lifecycle_fault_plan(&mut plan, LifecycleFaultSite::LitPipeline).is_some());
        assert_eq!(plan, None);
        assert!(advance_lifecycle_fault_plan(&mut plan, LifecycleFaultSite::LitPipeline).is_none());
        assert_eq!(plan, None);
    }

    /// Only the MATCHING site decrements the ordinal; every other
    /// site's check leaves the plan untouched — the property that
    /// lets one renderer walk an attach retry through several
    /// injections without cross-talk between the clusters.
    #[test]
    fn ordinal_decrements_only_on_the_matching_site() {
        let mut plan = Some((LifecycleFaultSite::PoseGrowthIdle, 3));
        for site in [
            LifecycleFaultSite::RegionGrowthIdle,
            LifecycleFaultSite::InstanceGrowthIdle,
            LifecycleFaultSite::SceneVertices,
            LifecycleFaultSite::FrameSubmit,
            LifecycleFaultSite::ProxyPipeline,
        ] {
            assert!(advance_lifecycle_fault_plan(&mut plan, site).is_none());
            assert_eq!(plan, Some((LifecycleFaultSite::PoseGrowthIdle, 3)));
        }
        // Three matching checks: the first two decrement, the third
        // fires and consumes the plan.
        assert!(
            advance_lifecycle_fault_plan(&mut plan, LifecycleFaultSite::PoseGrowthIdle).is_none()
        );
        assert_eq!(plan, Some((LifecycleFaultSite::PoseGrowthIdle, 2)));
        assert!(
            advance_lifecycle_fault_plan(&mut plan, LifecycleFaultSite::PoseGrowthIdle).is_none()
        );
        assert_eq!(plan, Some((LifecycleFaultSite::PoseGrowthIdle, 1)));
        assert!(
            advance_lifecycle_fault_plan(&mut plan, LifecycleFaultSite::PoseGrowthIdle).is_some()
        );
        assert_eq!(plan, None);
    }

    /// The fired error is the InjectedFault variant naming the site
    /// (the batteries assert the variant; the message carries the
    /// step for diagnostics).
    #[test]
    fn the_fired_fault_is_the_injected_variant_naming_its_step() {
        let mut plan = Some((LifecycleFaultSite::FrameSubmit, 1));
        match advance_lifecycle_fault_plan(&mut plan, LifecycleFaultSite::FrameSubmit) {
            Some(RendererError::InjectedFault(message)) => {
                assert!(message.contains("FrameSubmit"), "message: {message}");
            }
            other => panic!("expected InjectedFault, got {other:?}"),
        }
    }

    /// An unarmed plan (None) never fires and stays None, for every
    /// lifecycle site.
    #[test]
    fn an_unarmed_plan_never_fires() {
        let mut plan = None;
        for site in [
            LifecycleFaultSite::SceneVertices,
            LifecycleFaultSite::SceneTexture,
            LifecycleFaultSite::SceneSampler,
            LifecycleFaultSite::SceneUniforms,
            LifecycleFaultSite::SceneDescriptors,
            LifecycleFaultSite::LitModule,
            LifecycleFaultSite::LitLayout,
            LifecycleFaultSite::LitPipeline,
            LifecycleFaultSite::ProxyModule,
            LifecycleFaultSite::ProxyLayout,
            LifecycleFaultSite::ProxyPipeline,
            LifecycleFaultSite::RainModule,
            LifecycleFaultSite::RainPipeline,
            LifecycleFaultSite::FrameUpload,
            LifecycleFaultSite::FramePresentSemaphore,
            LifecycleFaultSite::FrameRecord,
            LifecycleFaultSite::FrameSubmit,
            LifecycleFaultSite::RegionGrowthIdle,
            LifecycleFaultSite::InstanceGrowthIdle,
            LifecycleFaultSite::PoseGrowthIdle,
        ] {
            assert!(advance_lifecycle_fault_plan(&mut plan, site).is_none());
        }
        assert_eq!(plan, None);
    }
}
