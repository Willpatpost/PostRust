//! The Entry/Instance/Device wrappers + the three extension loaders (design
//! `FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration` §5-§6, ruling DE-3) — the thin owned surfaces the
//! renderer's creation path rides.
//!
//! **Ownership posture (the DE-3 artifact, written out in
//! `docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md#vulkan-ownership-and-seams`):**
//!
//! - [`Entry`] owns the [`LibraryHandle`] (the `dlopen`/`LoadLibraryA`
//!   reference — its Drop closes the library, ash's `Arc<Library>` parity)
//!   and the [`EntryTable`]. NO `Drop` of its own beyond the handle's —
//!   the context's `entry` field is the lifetime guard (the handle must
//!   outlive every pointer loaded from it — platform.rs's law).
//! - [`Instance`] and [`Device`] are the raw handle + table, with **NO
//!   Drop** — ash's exact posture (ash 0.38's Instance/Device implement no
//!   Drop; destruction is only via the explicit destroy methods, which the
//!   renderer's creation ladders + the teardown manifest call — every site
//!   exactly once per path; the inventory's historical tally (7
//!   `destroy_instance` + 2 `destroy_device`) is the ash-era measurement).
//!   [`Instance::destroy_instance`] / [`Device::destroy_device`]
//!   are the ONE destruction owners each — never a second one.
//! - [`SurfaceLoader`] / [`DebugUtilsLoader`] hold the parent instance
//!   handle + their table (constructed at the context's creation cluster).
//!
//! **The method surface (design §6's derivation rule — EXACTLY the methods
//! this phase's consumers call; the table carries all 99 commands, the
//! wrapper methods grow per landing).** Enumerated against the creation
//! cluster (`context.rs`'s `new()` + `pick_physical_device` + `destroy()`
//! + the query helpers the surface path feeds):
//!
//! - [`Entry`] — `open_by_name` / `open_by_path` (the loader_stack seam's
//!   two acquisition forms), `enumerate_instance_extension_properties`
//!   (×2 sites: the loader-advertised scan + the validation-layer scan),
//!   `create_instance` (×2 sites: the validation attempt + the fallback),
//!   (the ash Instance veneer's proc chain rides
//!   [`Instance::get_proc_addr`] — design §9's raw-handle seam; the
//!   L2-era `instance_proc_addr` method was deleted at the L3f review —
//!   zero callers, the seam audit's seventh finding).
//! - [`Instance`] — `handle` (the raw-handle pass to SDL's surface
//!   creation), `get_proc_addr` (the ash Instance veneer),
//!   `get_device_proc_addr` (the DeviceTable loader + the ash Device
//!   veneer), `enumerate_physical_devices`, `get_physical_device_properties`
//!   (the creation cluster ×2 + the L3h flips: the context's own
//!   `pose_binding_limits`, sky_draw's and corner.rs's identical queries —
//!   the last band's identical queries ride their own landings),
//!   `get_physical_device_queue_family_properties` (×2),
//!   `get_physical_device_image_format_properties` (L3k — the texture
//!   support probe: the last instance-table property field regrown;
//!   the clause below states the L3h-era pending half it retired),
//!   `enumerate_device_extension_properties`, `create_device`,
//!   `destroy_instance` (the partial-init ladder rungs + the teardown
//!   manifest).
//!   L3h clause (the context-residue landing — the instance-query trio
//!   COLLAPSED + the format-properties regrow): the context's
//!   `ffi_instance` field + `ffi_instance()` accessor landed (the L3c
//!   ruling's deferred shape — the `create_instance` local BECOMES the
//!   field: one construction, no re-resolution; the mirror of the
//!   `ffi_device` twin), and `get_physical_device_format_properties` +
//!   `get_physical_device_memory_properties` REGREW — both consumed the
//!   moment they landed: the depth pick flipped onto the `&FfiInstance`
//!   face (the three probes ride the wrapper — the L3g audit fold's
//!   named regrow condition met), and sky_draw's/corner.rs's property
//!   queries + resources.rs `find_memory_type`'s memory-properties query
//!   flipped from the veneer onto the accessor (the identical trio the
//!   L3g record flagged to collapse here, in one stroke; both table
//!   fields' roundtrip batteries + signature probes pre-existed). The
//!   one remaining instance-table property field without a wrapper
//!   method — `get_physical_device_image_format_properties` — was
//!   REGROWN at L3k (the textures migration consumed BOTH of its sites:
//!   validate_extent + the mip chain's device-support check — the table
//!   field loads regardless and its L2 roundtrip battery/probe
//!   pre-existed). The ash `instance` veneer field's remaining riders:
//!   the last band's identical property queries — their own landings
//!   (L3a-1's collapse law).
//! - [`Device`] — `handle`, `get_device_queue`, `create_pipeline_cache`,
//!   `destroy_device` (the pipeline-cache ladder rung) + the L3a record
//!   surface the scene_record migration grew (design §8's first consumer
//!   landing — the module's measured 5-site set): `cmd_bind_pipeline`,
//!   `cmd_bind_descriptor_sets`, `cmd_draw` + the L3b lifecycle surface
//!   the sky_draw migration grew (design §8's second consumer landing —
//!   the module's measured receiver-typed set, two members of which the
//!   survey's line grep missed as multiline chains — the census's duty):
//!   `create_pipeline_layout`, `create_graphics_pipelines`,
//!   `destroy_shader_module`, `update_descriptor_sets`, `unmap_memory`,
//!   `destroy_pipeline`, `destroy_pipeline_layout`, `destroy_descriptor_pool`,
//!   `destroy_descriptor_set_layout`, `destroy_buffer`, `free_memory` +
//!   the L3c record surface the corner migration grew (design §8's third
//!   consumer landing — the module's measured receiver-typed set, THREE
//!   members of which the survey's line grep missed as `ctx.device`⏎`.method(…)`
//!   multiline chains — the L2a/L3b class, the census's duty again):
//!   `cmd_bind_vertex_buffers`, `cmd_bind_index_buffer`, `cmd_draw_indexed`
//!   (`cmd_bind_descriptor_sets`/`cmd_draw`/`update_descriptor_sets` and the
//!   destroy/memory members were already on the surface from L3a/L3b) +
//!   the L3d record surface the proxy_draw migration grew (design §8's
//!   fourth consumer landing — the FIRST CONSUMER BAND'S CLOSER — the
//!   module's measured receiver-typed set: EIGHT methods across 35 call
//!   sites, SEVEN already on the surface; the survey's line grep missed
//!   the two `ctx.device`⏎`.cmd_bind_vertex_buffers(…)` multiline chains
//!   — the L2a/L3b/L3c class, the census's duty once more):
//!   `cmd_draw_indirect` (`cmd_bind_pipeline`/`cmd_bind_descriptor_sets`/
//!   `cmd_bind_vertex_buffers`/`cmd_draw`/`destroy_buffer`/`free_memory`/
//!   `unmap_memory` were already on the surface) + the L3e sync surface
//!   the capture migration grew (design §8's MID BAND OPENER — the
//!   module's measured receiver-typed set: FOUR methods across four call
//!   sites, THREE already on the surface from L3b
//!   (`unmap_memory`/`destroy_buffer`/`free_memory`); the survey's set
//!   missed its fourth member riding the multiline chain
//!   `ctx.device`⏎`.wait_for_fences(…)` — the L2a/L3b/L3c/L3d class,
//!   caught once more): `wait_for_fences`
//!   (`destroy_device`'s manifest sibling `destroy_pipeline_cache` rode
//!   the ash Device veneer at its site back then — retired at L3h; the
//!   L3h clause below enumerates the growth) +
//!   the L3f record surface the swapchain migration grew (design §8's
//!   seam-collapse landing — the module's measured receiver-typed set:
//!   nine methods across swapchain.rs's build/destroy/recreate flow;
//!   every table field + signature probe pre-existed as L2 material —
//!   the 99-command surface — the wrapper methods were the only missing
//!   piece): `create_image`, `create_image_view`,
//!   `get_image_memory_requirements`, `bind_image_memory`,
//!   `create_framebuffer`, `destroy_framebuffer`, `destroy_image`,
//!   `destroy_image_view`, `device_wait_idle` (the recreation's own
//!   wait rode the ash veneer at the L3e era; this growth retires that
//!   ride; the L3e-era note's pending `destroy_pipeline_cache` half
//!   stayed until the L3h clause retired it) + the L3g
//!   record surface the resources migration grew (design §8's MID BAND
//!   THIRD MODULE — the module's measured receiver-typed set: EIGHTEEN
//!   methods across 38 device call sites — the one-shot staging
//!   machinery's pool/command-buffer/fence/submit/recording chain, the
//!   buffer-create/size/bind/map/copy/destroy ladder, and the module's
//!   shader-module creation; FOUR were already on the surface from
//!   earlier landings (`unmap_memory`/`destroy_buffer`/`free_memory` —
//!   L3b; `wait_for_fences` — L3e); every table field + signature probe
//!   pre-existed as L2 material — the 99-command surface — the fourteen
//!   wrapper methods were the only missing piece):
//!   `create_shader_module`, `create_command_pool`,
//!   `allocate_command_buffers`, `begin_command_buffer`,
//!   `end_command_buffer`, `create_fence`, `queue_submit`,
//!   `destroy_fence`, `destroy_command_pool`, `create_buffer`,
//!   `get_buffer_memory_requirements`, `bind_buffer_memory`,
//!   `map_memory`, `cmd_copy_buffer` — PLUS the L3h clause (the
//!   context-residue band — design §8's slice owning the context's own
//!   field types): `destroy_pipeline_cache` (the ONE Device method
//!   grown here — the teardown manifest's cache rung flipped off the
//!   ash veneer; the two creation-ladder rungs + the manifest are
//!   `destroy_device`'s callers now), with the module's remaining
//!   interior rides taking their verdicts: the interior instance query
//!   COLLAPSED (the sky_draw/corner/resources trio — the L3h instance
//!   clause above), while `VulkanContext::allocate_memory`'s info face
//!   stayed a named seam until the residue sweep (its callers then all
//!   constructed the ffi transcription; the wrapper method below
//!   consumed the DeviceTable.allocate_memory field and retired its
//!   mask) + the
//!   L3i record surface the staging migration grew (design §8's MID
//!   BAND — the largest remaining mid-band module; the module's
//!   measured receiver-typed set: TWENTY methods across 45 device-call
//!   sites — the pool's retire/drain/destroy/teardown chains, the
//!   flush's pool/record/submit sequence, and the replay executor's
//!   barrier/copy commands; SIXTEEN were already on the surface from
//!   L3b/L3e/L3f/L3g; the survey's line grep missed the five
//!   `ctx.device`⏎`.method(…)` / `self.ctx`⏎`.device`⏎`.method(…)`
//!   multiline chains — the L2a..L3g class, caught once more):
//!   `get_fence_status` (the classified-poll surface — ash's exact
//!   SUCCESS/NOT_READY mapping verified at source),
//!   `free_command_buffers`, `cmd_pipeline_barrier`,
//!   `cmd_copy_buffer_to_image` — every table field + signature probe +
//!   roundtrip witness pre-existed as L2 material; the four wrapper
//!   methods were the only missing piece.
//! - Plus the L3j record surface the descriptors migration grew (design
//!   §8's MID BAND — the smallest remaining mid-band module: 29 `vk::`
//!   lines measured at the census, the inventory's figure EXACT): SIX
//!   methods across 15 device call sites — the pool/layout/set creation,
//!   the set allocation, the atlas-set write, and the ladder's destroy
//!   siblings; THREE were already on the surface from L3b (the
//!   destroy/update trio: `update_descriptor_sets`,
//!   `destroy_descriptor_pool`, `destroy_descriptor_set_layout`); the
//!   THREE grown here take the SIX create/allocate sites — every table
//!   field + signature probe + roundtrip witness pre-existed as L2
//!   material (the 99-command surface); the wrapper methods were the
//!   only missing piece: `create_descriptor_set_layout`,
//!   `create_descriptor_pool`, `allocate_descriptor_sets`.
//! - Plus the L3k record surface the textures migration grew (design
//!   §8's MID BAND — the RE-EXPORT module, lib.rs's re-export chain via
//!   the vulkan tree): the module's measured set (receiver-typed,
//!   multiline-aware): 18 device methods across 41 device call sites +
//!   2 instance queries (4 sites) — FIFTEEN device methods already rode
//!   L3b/L3e/L3f/L3g (`create_image`/`create_image_view`/
//!   `get_image_memory_requirements`/`bind_image_memory`/`destroy_image`/
//!   `destroy_image_view` — the L3f image set; the buffer ladder,
//!   `map_memory`/`unmap_memory`/`destroy_buffer`/`free_memory` —
//!   L3b/L3g; `cmd_pipeline_barrier`/`cmd_copy_buffer_to_image` — L3i);
//!   the THREE device methods grown here take the pool's sampler pair +
//!   the retained paths' unmappable-VRAM fallback: `create_sampler`,
//!   `destroy_sampler` (the pool's ONE destruction owner),
//!   `cmd_update_buffer` (the data slice IS its count/pointer pair's
//!   source — the L2b law; ash's own `&[u8]` helper form matched); plus
//!   the Instance twin above (`get_physical_device_image_format_
//!   properties` — the two format-probe sites). Every table field +
//!   signature probe + roundtrip witness pre-existed as L2 material —
//!   the 99-command surface; the wrapper methods were the only missing
//!   piece. The module's ONE held device face — the
//!   `VulkanContext::allocate_memory` vk-info seam — COLLAPSED at the
//!   residue sweep: the three texture allocation sites construct the
//!   ffi transcription now and ride the grown `allocate_memory` wrapper
//!   below (swapchain.rs's edge flipped with them; the
//!   DeviceTable.allocate_memory mask retired by consumption).
//! - Plus the L3l record surface the frame migration grew (design §8's
//!   MID BAND — the BIGGEST SEAM HOLDER of the arc, the pub-face collapse
//!   point of the L3f-1 row): the module's measured set
//!   (receiver-typed, multiline-aware): the frame sync/command surface
//!   across 61 device call sites — the per-slot acquire semaphores, the
//!   per-image present-wait table, the slot/per-image fences, the slot
//!   command buffers, the timestamp query pool, the recording chain
//!   (begin/reset-query/write-timestamp/begin-render-pass/set-viewport/
//!   set-scissor/push-constants/end-render-pass/reset-command-buffer) and
//!   the three queue edges; 35 distinct methods — TWENTY already
//!   rode L3b/L3e/L3f/L3g/L3i (the fence family, `wait_for_fences`, the
//!   pool/allocate/begin/end chain, `queue_submit`, the
//!   barrier/copy-buffer-to-image command, the vertex/index/sets bind
//!   trio and the draw pair);
//!   the FIFTEEN grown here take the rest:
//!   `create_semaphore`, `destroy_semaphore`, `reset_fences`,
//!   `create_query_pool`, `destroy_query_pool`,
//!   `get_query_pool_results`, `reset_command_buffer`,
//!   `cmd_reset_query_pool`, `cmd_write_timestamp`,
//!   `cmd_begin_render_pass`, `cmd_end_render_pass`, `cmd_set_viewport`,
//!   `cmd_set_scissor`, `cmd_push_constants`, AND
//!   `cmd_copy_image_to_buffer` — the census correction of this
//!   landing's own first pass: the frame's capture readback rides the
//!   image→buffer copy (vkCmdCopyImageToBuffer), NOT its buffer→image
//!   twin — the table field (tables.rs:324) + the signature probe
//!   (signatures.rs:1017) + the abi parity (abi.rs:449) pre-existed as
//!   L2 material; the WRAPPER method had never grown (the frame rode
//!   the ash veneer for it — the first build caught the missing method:
//!   E0599, the honest-record class). Every one of the fifteen's table
//!   field + signature probe + roundtrip witness pre-existed (the
//!   99-command surface — all fifteen verified pre-edit); the wrapper
//!   methods were the only missing piece. The frame's own vk surface
//!   collapsed to the remaining named holds; the residue sweep retired
//!   the last of them (the error surface's `types::Result` normalization
//!   and `VulkanContext::allocate_memory`'s ffi-info seam).
//! - Plus the L3m record surface the pipelines migration grew (design
//!   §8's MID BAND — the MID BAND'S CLOSER: the pass-resource
//!   aggregate's module measured set, receiver-typed + multiline-aware:
//!   TEN device methods across 45 receiver-typed call sites — the
//!   render pass, the five pipeline families' creation, the five
//!   single-info graphics-pipeline creations (ALL multiline
//!   `ctx.device`⏎`.create_graphics_pipelines(…` chains — the
//!   line-grep-miss class at its purest), and the destroy cluster;
//!   EIGHT were already on the surface from L3b
//!   (`create_pipeline_layout`/`create_graphics_pipelines`/
//!   `destroy_shader_module`/`destroy_pipeline`/`destroy_pipeline_layout`/
//!   `destroy_buffer`/`free_memory`/`unmap_memory`); the TWO grown here
//!   take the render-pass pair: `create_render_pass` +
//!   `destroy_render_pass`. Both table fields + signature probes +
//!   roundtrip witnesses pre-existed as L2 material (the 99-command
//!   surface — verified pre-edit); the wrapper methods were the only
//!   missing piece).
//! - Plus the RESIDUE-SWEEP record: `allocate_memory` (the context's
//!   last ash-Device reader, the L3g-6/L3h-7/L3k-3 bastion's final
//!   edge). The table field, signature probe, and roundtrip witness were
//!   L2 material; the wrapper method was the only missing piece. It
//!   takes the `MemoryAllocateInfo` transcription, passes the same PFN
//!   args (allocator null), and returns the UNMAPPED `types::Result` to
//!   the caller's `RendererError::vk` choke; the context's allocation
//!   counter keeps its exact +1-on-success point. The ash `Device` field
//!   died with this last reader (the L3p instance-veneer collapse's
//!   device twin), and the table field's dead-code mask retired by
//!   consumption (the L3m render-pass-pair precedent).
//! - [`SurfaceLoader`] — `destroy_surface` (the ladders + the teardown
//!   manifest), `get_physical_device_surface_support`,
//!   `get_physical_device_surface_formats`,
//!   `get_physical_device_surface_present_modes` (the creation cluster's
//!   three surface queries), `get_physical_device_surface_capabilities`
//!   (L3f — the swapchain migration's two probes: build + the
//!   availability probe; the ash `surface_ext` loader's last cross-file
//!   consumers, collapsed here).
//! - [`DebugUtilsLoader`] — `create_debug_utils_messenger`,
//!   `destroy_debug_utils_messenger` (all four sites are context-internal).
//! - [`SwapchainLoader`] — `create_swapchain`, `get_swapchain_images`,
//!   `acquire_next_image`, `queue_present`, `destroy_swapchain` (L3f —
//!   the swapchain migration; construction resolves the table through the
//!   instance's `vkGetDeviceProcAddr` — ash's exact device-level fetch
//!   path; the queue rides as an argument per design §1 — no receiver
//!   methods on queues).
//!
//! **The unsafe contract (every call below):** the handles are the
//! context's own live ones (the manifest's Lifetime invariant); allocation
//! callbacks are ALWAYS `null()` (the renderer never customizes allocation
//! — ash parity); the string pointers (extension/layer names) reference
//! caller-owned CStrings kept alive across the call; the create-info
//! pointers reference stack locals alive for the call's duration. Every
//! `unsafe` block carries its own SAFETY comment.

use core::ffi::{CStr, c_void};
use core::fmt;
use core::ptr::{NonNull, null, null_mut};
use std::cell::Cell;

use super::platform::{LibraryHandle, LoadError};
use super::tables::{
    DebugUtilsTable, DeviceTable, EntryTable, InstanceTable, SurfaceTable, SwapchainTable,
};
use super::types;
use crate::vulkan::RendererError;

/// The Entry-construction failure surface — the loader_stack seam's single
/// error type for BOTH acquisition arms:
///
/// - [`EntryError::Library`] — the library-open failure, carrying
///   platform's [`LoadError`] (the captured `dlerror`/`GetLastError` text —
///   the shape the seam's refusals have always folded with `{error}`), or
///   the bootstrap symbol the loader does not export.
/// - [`EntryError::Missing`] — the fail-closed table refusal (design §3):
///   the typed [`RendererError`] naming the missing required command. The
///   seam surfaces it DIRECTLY (not folded into a NoLoader parenthetical):
///   the loader IS present but incomplete, and "no system Vulkan loader
///   available" would misdescribe it.
///
/// The Display delegates verbatim to the carried error — the library-open
/// refusal strings stay byte-identical to the ash era.
pub(crate) enum EntryError {
    /// The library open (or the bootstrap symbol lookup) failed.
    Library(LoadError),
    /// A required entry command is missing — the typed refusal.
    Missing(RendererError),
}

impl fmt::Display for EntryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Library(error) => fmt::Display::fmt(error, f),
            Self::Missing(error) => fmt::Display::fmt(error, f),
        }
    }
}

impl fmt::Debug for EntryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Library(error) => f.debug_tuple("Library").field(error).finish(),
            Self::Missing(error) => f.debug_tuple("Missing").field(error).finish(),
        }
    }
}

impl std::error::Error for EntryError {}

/// The PFN_vkVoidFunction → raw-pointer conversion. `Option<extern fn>` is
/// pointer-sized via the null niche (the L2a ABI battery's witness), so
/// `None` IS the null pointer — the loader's own "not found" signal, kept
/// as `None` for the fail-closed table loaders.
fn pfn_to_ptr(pfn: types::PFN_vkVoidFunction) -> Option<NonNull<c_void>> {
    pfn.map(|f| {
        // SAFETY: the fn pointer value of `Some(f)` is a valid code address
        // from the live loader (never null); the `as` cast reinterprets the
        // pointer-sized value — Option<extern fn>'s null-niche layout is
        // the L2a ABI battery's witness.
        unsafe { NonNull::new_unchecked(f as *mut c_void) }
    })
}

/// The GIPA resolver bound to one dispatch handle — the table loaders'
/// `resolve` for every instance-level fetch (the production chain).
fn gipa_resolver(
    gipa: types::PFN_vkGetInstanceProcAddr,
    instance: types::Instance,
) -> impl FnMut(&CStr) -> Option<NonNull<c_void>> {
    move |name| {
        // SAFETY: `gipa` is the live loader's vkGetInstanceProcAddr
        // (fail-closed loaded at Entry open); `instance` is a valid handle
        // or NULL (the entry-level commands); `name` is a NUL-terminated
        // registry name. The returned pointer is the loader's own function
        // table entry — valid while the library handle lives (platform.rs's
        // lifetime law).
        pfn_to_ptr(unsafe { gipa(instance, name.as_ptr()) })
    }
}

/// The GDPA resolver bound to one device — the DeviceTable loader's
/// `resolve` (the production chain; ash's exact device-level fetch path).
fn gdpa_resolver(
    gdpa: types::PFN_vkGetDeviceProcAddr,
    device: types::Device,
) -> impl FnMut(&CStr) -> Option<NonNull<c_void>> {
    move |name| {
        // SAFETY: as `gipa_resolver` — `gdpa` is the live loader's
        // vkGetDeviceProcAddr (loaded through the instance's GIPA — the
        // spec-legal fetch, tables.rs's module doc); `device` is the valid
        // device just created; `name` is a NUL-terminated registry name.
        pfn_to_ptr(unsafe { gdpa(device, name.as_ptr()) })
    }
}

/// The two-call enumeration protocol (count, then fill) shared by every
/// list-returning command — ash's exact `read_into_defaulted_vector`
/// semantics (prelude.rs): the count/fill pair REPEATS while the driver
/// returns INCOMPLETE (the count grew between calls), and on success the
/// vector's length is set to the count the driver WROTE — a driver
/// writing fewer items than requested truncates the default-filled tail
/// (phantom entries are never returned). `null_value` seeds the buffer
/// (handles seed null; data structs seed their `Default`); a failed
/// count query or a non-INCOMPLETE fill error returns before any read.
fn enumerate<T: Copy>(
    null_value: T,
    mut call: impl FnMut(*mut u32, *mut T) -> types::Result,
) -> Result<Vec<T>, types::Result> {
    loop {
        let mut count: u32 = 0;
        // SAFETY (the caller's block names the command): the count query
        // writes only `count`; a null data pointer is the registry's
        // documented count-only form.
        let result = call(&mut count, null_mut());
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        let mut items = vec![null_value; count as usize];
        if count == 0 {
            return Ok(items);
        }
        // SAFETY: `items` holds `count` default-filled values; the fill
        // call overwrites a prefix of them and updates `count` to the
        // number actually written.
        let result = call(&mut count, items.as_mut_ptr());
        if result == types::Result::INCOMPLETE {
            // The count grew between the two calls — retry the pair at
            // the fresh count (ash's loop; the buffer is re-seeded).
            continue;
        }
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        // The driver may have written FEWER than requested — truncate to
        // the written count (ash's `set_vec_len_on_success`; the
        // default-filled tail never escapes as phantom entries).
        items.truncate(count as usize);
        return Ok(items);
    }
}

// ---------------------------------------------------------------------------
// Entry
// ---------------------------------------------------------------------------

/// The bootstrap entry — the owning library handle + the entry table. The
/// context's `entry` field is the lifetime guard (the handle must outlive
/// every pointer loaded from it — platform.rs's law); `Clone` is deliberately
/// absent (a second owner could close the library under live pointers —
/// ash's `Arc` duplication existed for entry clones this surface never
/// makes).
pub(crate) struct Entry {
    /// The owning `dlopen`/`LoadLibraryA` reference — its Drop closes the
    /// library (ash's `Arc<Library>` parity). Load-bearing, never read.
    /// (The final removal's collapse law: the MODULE-level dead_code allow
    /// retired; this field keeps its own ITEM-level exception — the L2b
    /// lifetime-guard contract, the one legitimate never-read in the tree.)
    #[allow(dead_code)]
    library: LibraryHandle,
    table: EntryTable,
}

impl Entry {
    /// Opens the platform's default Vulkan loader by soname (the system
    /// arm — `loader_stack`'s `StackPlan::System`). Fail-closed: a library
    /// open failure carries the captured system text; a missing bootstrap
    /// symbol or entry command refuses with the typed table message.
    pub fn open_by_name(soname: &CStr) -> Result<Self, EntryError> {
        Self::open(LibraryHandle::open_by_name(soname).map_err(EntryError::Library)?)
    }

    /// Opens the Vulkan loader by explicit path (the bundled arm — the
    /// scan-verified loader beside the executable). Same fail-closed
    /// surface.
    pub fn open_by_path(path: &CStr) -> Result<Self, EntryError> {
        Self::open(LibraryHandle::open_by_path(path).map_err(EntryError::Library)?)
    }

    fn open(library: LibraryHandle) -> Result<Self, EntryError> {
        // The ONE raw symbol: vkGetInstanceProcAddr (design §2 step 2).
        let gipa_ptr = library.symbol(c"vkGetInstanceProcAddr").ok_or_else(|| {
            // The loader IS present but incomplete — the missing-entry
            // class (the bootstrap symbol is the chain's first required
            // entry): the typed refusal names it, and the seam surfaces the
            // Missing arm directly rather than misdescribing it as an
            // absent loader.
            EntryError::Missing(RendererError::Vulkan(
                "the Vulkan loader library does not export vkGetInstanceProcAddr — \
                 refusing to construct"
                    .into(),
            ))
        })?;
        // SAFETY: the symbol is a live function pointer exported by the
        // library this handle owns (dlsym/GetProcAddress succeeded); function
        // pointers and raw pointers are both pointer-sized on every target
        // this crate builds for (the transmute's compile-time size check is
        // the witness). The value is the loader's own entry point — valid
        // while the handle lives.
        let gipa: types::PFN_vkGetInstanceProcAddr =
            unsafe { core::mem::transmute(gipa_ptr.as_ptr()) };
        // The two entry commands via GIPA(NULL, name) — the spec's global-
        // command set (tables.rs's module doc). A missing entry refuses
        // typed, naming the command (fail-closed, design §3).
        let table = EntryTable::load(gipa, &mut gipa_resolver(gipa, types::Instance::null()))
            .map_err(EntryError::Missing)?;
        Ok(Self { library, table })
    }

    /// `vkEnumerateInstanceExtensionProperties` — the loader-advertised
    /// scan (`layer: None`) and the validation-layer scan (`Some(layer)`).
    /// The environment-limitation error handling is the caller's (the
    /// creation cluster's documented arms).
    pub fn enumerate_instance_extension_properties(
        &self,
        layer: Option<&CStr>,
    ) -> Result<Vec<types::ExtensionProperties>, types::Result> {
        let f = self.table.enumerate_instance_extension_properties;
        // SAFETY: the live loader's entry command; `layer` is a NUL-terminated
        // static CStr or null; the two-call protocol (count, then fill) is
        // the registry's documented form; the fill writes caller-owned
        // storage.
        enumerate(types::ExtensionProperties::default(), |count, data| {
            // SAFETY: as above — the per-call contract.
            unsafe { f(layer.map_or(null(), CStr::as_ptr), count, data) }
        })
    }

    /// `vkCreateInstance` — creates the instance and loads its
    /// [`InstanceTable`] through the new instance's GIPA (the bootstrap
    /// chain's step 3-4). The Vulkan-failure refusal names the step and the
    /// result (the creation cluster's existing message shape); a missing
    /// table entry refuses typed, naming the command (fail-closed, design
    /// §3).
    pub fn create_instance(
        &self,
        create_info: &types::InstanceCreateInfo,
    ) -> Result<Instance, RendererError> {
        self.create_instance_with_gipa(create_info, self.table.get_instance_proc_addr)
    }

    /// The GIPA-injectable create seam — the battery's vehicle for the
    /// create-succeeded/table-failed rung (a scripted GIPA serves the
    /// create + the destroy-name fetch, omits one table entry, and
    /// records the destroy call). The production `create_instance` is
    /// this seam with the bootstrap's real GIPA; the destroy rung below
    /// resolves `vkDestroyInstance` through the SAME gipa (the created
    /// handle's own resolution path).
    pub(crate) fn create_instance_with_gipa(
        &self,
        create_info: &types::InstanceCreateInfo,
        gipa: types::PFN_vkGetInstanceProcAddr,
    ) -> Result<Instance, RendererError> {
        let mut handle = types::Instance::null();
        // SAFETY: the live loader's entry command; `create_info` and its
        // pNext chain reference caller-owned locals alive for the call;
        // allocation callbacks are null (the renderer never customizes
        // allocation — ash parity); the created instance is this
        // constructor's own (the Ownership invariant — destroyed exactly
        // once on every path: the partial-init ladders below or the
        // teardown manifest).
        let result = unsafe { (self.table.create_instance)(create_info, null(), &mut handle) };
        if result != types::Result::SUCCESS {
            return Err(RendererError::Vulkan(format!(
                "create_instance: {result:?}"
            )));
        }
        let table = match InstanceTable::load(&mut gipa_resolver(gipa, handle)) {
            Ok(table) => table,
            Err(error) => {
                // The create-succeeded/table-failed rung (the Ergo
                // review's finding 3): the instance EXISTS but cannot be
                // returned — this constructor is its ONE owner on this
                // path, so it destroys it through the bootstrap's GIPA
                // (vkDestroyInstance is instance-level; the fetch needs
                // no table) BEFORE the typed refusal escapes. No path
                // leaks; no caller can double-destroy (the handle never
                // left this scope).
                // SAFETY: GIPA on the just-created valid instance for the
                // registry's destroy name — a non-null return is the
                // loader's vkDestroyInstance; the instance handle is this
                // scope's own, alive; allocation callbacks null.
                let destroy = unsafe { gipa(handle, c"vkDestroyInstance".as_ptr()) };
                if let Some(destroy) = destroy {
                    // SAFETY: the transmute reinterprets the loader's
                    // void-function pointer as the transcribed PFN shape —
                    // the ABI-identical registry signature (the signature
                    // probes pin the PFN shape; ash's own extension
                    // loaders use the same reinterpretation).
                    let destroy: types::PFN_vkDestroyInstance =
                        unsafe { core::mem::transmute(destroy) };
                    // SAFETY: the instance is this scope's own created
                    // handle, alive; allocation callbacks null; the
                    // destroy call is the rung's exactly-once owner.
                    unsafe { destroy(handle, null()) };
                }
                return Err(error);
            }
        };
        Ok(Instance {
            handle,
            table,
            gipa: self.table.get_instance_proc_addr,
        })
    }
}

// ---------------------------------------------------------------------------
// Instance
// ---------------------------------------------------------------------------

/// A live Vulkan instance — the raw handle + the instance table + the
/// bootstrap's GIPA (the instance-level resolution path: the veneer seam,
/// the extension loaders' tables). NO Drop (ash's exact posture):
/// [`Instance::destroy_instance`] is the ONE destruction owner.
pub(crate) struct Instance {
    handle: types::Instance,
    table: InstanceTable,
    /// The bootstrap's `vkGetInstanceProcAddr` (copied from the Entry's
    /// table at creation — the same pointer for the instance's whole
    /// life): the instance-level name resolution the veneer seam + the
    /// extension loaders ride.
    gipa: types::PFN_vkGetInstanceProcAddr,
}

impl Instance {
    /// The raw handle — the SDL surface-creation seam passes it across
    /// (design §7's raw-handle form; the context's field conversion rides
    /// it too).
    pub fn handle(&self) -> types::Instance {
        self.handle
    }

    /// The GIPA seam for the ash Instance veneer (design §9): the closure
    /// ash's `Instance::load_with` rides resolves every instance-level name
    /// through the live loader's table — the pointers identical to what ash
    /// would load.
    pub fn get_proc_addr(&self, name: &CStr) -> *const c_void {
        // SAFETY: the live loader's GIPA (the bootstrap's, fail-closed
        // loaded at Entry open); `name` is NUL-terminated; the returned
        // pointer is the loader's own table entry, valid while the library
        // handle lives.
        pfn_to_ptr(unsafe { (self.gipa)(self.handle, name.as_ptr()) })
            .map_or(null(), |p| p.as_ptr() as *const c_void)
    }

    /// The GDPA seam: resolves a device-level name against `device` — the
    /// [`Device`] table loader and the ash Device veneer both ride this
    /// (ash's exact device-level fetch path).
    pub fn get_device_proc_addr(&self, device: types::Device, name: &CStr) -> *mut c_void {
        // SAFETY: the live loader's vkGetDeviceProcAddr (loaded through this
        // instance's GIPA — the spec-legal fetch); `device` is a valid
        // device; `name` is NUL-terminated.
        pfn_to_ptr(unsafe { (self.table.get_device_proc_addr)(device, name.as_ptr()) })
            .map_or(null_mut(), core::ptr::NonNull::as_ptr)
    }

    /// `vkEnumeratePhysicalDevices` — the selection ladder's enumeration.
    pub fn enumerate_physical_devices(&self) -> Result<Vec<types::PhysicalDevice>, types::Result> {
        let f = self.table.enumerate_physical_devices;
        let handle = self.handle;
        // SAFETY: the live instance's table command; the two-call protocol
        // is the registry's documented form; the fill writes caller-owned
        // storage.
        enumerate(types::PhysicalDevice::null(), |count, data| {
            // SAFETY: as above — the per-call contract.
            unsafe { f(handle, count, data) }
        })
    }

    /// `vkGetPhysicalDeviceProperties` — a plain copy (the name read beside
    /// it is a spec-guaranteed NUL-terminated string property inside it).
    pub fn get_physical_device_properties(
        &self,
        physical_device: types::PhysicalDevice,
    ) -> types::PhysicalDeviceProperties {
        let mut properties = types::PhysicalDeviceProperties::default();
        // SAFETY: the live instance's table command; `physical_device` came
        // from this instance's enumeration (valid while the instance lives —
        // the manifest's Lifetime invariant); the call writes the caller's
        // plain copy.
        unsafe { (self.table.get_physical_device_properties)(physical_device, &mut properties) };
        properties
    }

    /// `vkGetPhysicalDeviceQueueFamilyProperties` — the family list (the
    /// candidacy scan + the timestamp-valid-bits read). The Vulkan result
    /// degrades to the EMPTY list on failure — the ash-era observable
    /// exactly (ash's own method ignores the result: its closure always
    /// returns SUCCESS, so a failed query yielded an empty vec there too);
    /// the two call sites' documented degradations (candidacy skip / zero
    /// timestamp bits) are unchanged.
    pub fn get_physical_device_queue_family_properties(
        &self,
        physical_device: types::PhysicalDevice,
    ) -> Vec<types::QueueFamilyProperties> {
        let f = self.table.get_physical_device_queue_family_properties;
        // SAFETY: the live instance's table command; the two-call protocol
        // is the registry's documented form; the fill writes caller-owned
        // storage.
        enumerate(types::QueueFamilyProperties::default(), |count, data| {
            // SAFETY: as above — the per-call contract. The command is
            // void-result; its failure surfaces as the empty family list
            // (`.unwrap_or_default()` below — the ash-era observable
            // exactly, ash's own method ignoring the result the same way).
            unsafe { f(physical_device, count, data) };
            types::Result::SUCCESS
        })
        .unwrap_or_default()
    }

    /// `vkGetPhysicalDeviceFormatProperties` — the depth-format pick's
    /// three probes (the plain copy feeds the pure negotiation). L3h:
    /// REGROWN and consumed — the depth pick flipped onto the
    /// instance wrapper's face (the ash-era `&ash::Instance` veneer is
    /// retired — the final removal's truth-up) (the L3g audit fold's named regrow
    /// condition: it returns THE MOMENT the context-residue landing
    /// consumes the wrapper; the probes formerly rode the ash veneer
    /// via `pick_depth_format`'s `&ash::Instance`).
    pub fn get_physical_device_format_properties(
        &self,
        physical_device: types::PhysicalDevice,
        format: types::Format,
    ) -> types::FormatProperties {
        let mut properties = types::FormatProperties::default();
        // SAFETY: the live instance's table command; `physical_device` is
        // this instance's enumerated device; `format` is a registry value;
        // the call writes the caller's plain copy.
        unsafe {
            (self.table.get_physical_device_format_properties)(
                physical_device,
                format,
                &mut properties,
            )
        };
        properties
    }

    /// `vkGetPhysicalDeviceMemoryProperties` — the memory-type scan's
    /// query (`find_memory_type`'s per-choice loop, L3h: the interior
    /// instance seam COLLAPSED — the context's `ffi_instance` face
    /// landed at the same landing, so the query has its one caller
    /// here instead of riding the ash veneer).
    pub fn get_physical_device_memory_properties(
        &self,
        physical_device: types::PhysicalDevice,
    ) -> types::PhysicalDeviceMemoryProperties {
        let mut properties = types::PhysicalDeviceMemoryProperties::default();
        // SAFETY: the live instance's table command; `physical_device` is
        // this instance's enumerated device; the call writes the caller's
        // plain copy.
        unsafe {
            (self.table.get_physical_device_memory_properties)(physical_device, &mut properties)
        };
        properties
    }

    /// `vkGetPhysicalDeviceImageFormatProperties` — the texture-format
    /// support probe (L3k — the textures migration: the one remaining
    /// instance-table property field without a wrapper method, retired
    /// here; BOTH call sites are textures.rs's own — validate_extent's
    /// query and the mip chain's device-support check, the identical
    /// five-argument probe). The result rides UNMAPPED (the caller's
    /// choke point keeps the device-loss typing — the same posture as
    /// every create/query method above); the plain copy the registry
    /// writes feeds the module's extent-ceiling check. Vulkan contract
    /// (the caller's documented safety): `physical_device` is this
    /// instance's enumerated device; the arguments are registry values
    /// the caller states; the call writes the caller's plain copy only
    /// on success.
    #[allow(clippy::too_many_arguments)]
    pub fn get_physical_device_image_format_properties(
        &self,
        physical_device: types::PhysicalDevice,
        format: types::Format,
        image_type: types::ImageType,
        tiling: types::ImageTiling,
        usage: types::ImageUsageFlags,
        flags: types::ImageCreateFlags,
    ) -> Result<types::ImageFormatProperties, types::Result> {
        let mut properties = types::ImageFormatProperties::default();
        // SAFETY: the live instance's table command; `physical_device` is
        // this instance's enumerated device; the remaining arguments are
        // registry values the caller states; the call writes the
        // caller's plain copy only on success.
        let result = unsafe {
            (self.table.get_physical_device_image_format_properties)(
                physical_device,
                format,
                image_type,
                tiling,
                usage,
                flags,
                &mut properties,
            )
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(properties)
    }

    /// `vkEnumerateDeviceExtensionProperties` — the candidate device's
    /// advertised extensions (the capability scan).
    pub fn enumerate_device_extension_properties(
        &self,
        physical_device: types::PhysicalDevice,
    ) -> Result<Vec<types::ExtensionProperties>, types::Result> {
        let f = self.table.enumerate_device_extension_properties;
        // SAFETY: the live instance's table command; `physical_device` is
        // this instance's enumerated device; the layer name is null (the
        // device-level form); the two-call protocol.
        enumerate(types::ExtensionProperties::default(), |count, data| {
            // SAFETY: as above — the per-call contract.
            unsafe { f(physical_device, null(), count, data) }
        })
    }

    /// `vkCreateDevice` — creates the device and loads its
    /// [`DeviceTable`] through the device's GDPA (the bootstrap chain's
    /// step 5 — ash's exact choice). The Vulkan-failure refusal names the
    /// step and the result; a missing table entry refuses typed, naming the
    /// command (fail-closed, design §3).
    pub fn create_device(
        &self,
        physical_device: types::PhysicalDevice,
        create_info: &types::DeviceCreateInfo,
    ) -> Result<Device, RendererError> {
        let mut handle = types::Device::null();
        // SAFETY: the live instance's table command; `physical_device` is
        // this instance's picked device; `create_info` and its queue/
        // extension pointers reference caller-owned locals alive for the
        // call; allocation callbacks are null; on success the device is
        // this constructor's own, destroyed exactly once (the manifest's
        // Ownership invariant).
        let result = unsafe {
            (self.table.create_device)(physical_device, create_info, null(), &mut handle)
        };
        if result != types::Result::SUCCESS {
            return Err(RendererError::Vulkan(format!("create_device: {result:?}")));
        }
        let table =
            match DeviceTable::load(&mut gdpa_resolver(self.table.get_device_proc_addr, handle)) {
                Ok(table) => table,
                Err(error) => {
                    // The create-succeeded/table-failed rung (the Ergo review's
                    // finding 3): the device EXISTS but cannot be returned —
                    // this constructor is its ONE owner on this path, so it
                    // destroys it BEFORE the typed refusal escapes (through
                    // the instance's GIPA: vkDestroyDevice is device-level but
                    // GIPA(instance) resolves any dispatchable command — the
                    // spec-legal fetch, tables.rs's module doc). Without this
                    // rung the caller's ladder would destroy the INSTANCE with
                    // a live device attached — the spec's object-model
                    // violation the review named.
                    // SAFETY: GIPA on the live instance (this wrapper's own)
                    // for the registry's destroy name; the device handle is
                    // this scope's own, alive; allocation callbacks null.
                    let destroy = unsafe { (self.gipa)(self.handle, c"vkDestroyDevice".as_ptr()) };
                    if let Some(destroy) = destroy {
                        // SAFETY: the transmute reinterprets the loader's
                        // void-function pointer as the transcribed PFN shape —
                        // the ABI-identical registry signature (the signature
                        // probes pin the PFN shape; ash's extension loaders
                        // use the same reinterpretation).
                        let destroy: types::PFN_vkDestroyDevice =
                            unsafe { core::mem::transmute(destroy) };
                        // SAFETY: the device is this scope's own created
                        // handle, alive; allocation callbacks null; the
                        // destroy call is the rung's exactly-once owner.
                        unsafe { destroy(handle, null()) };
                    }
                    return Err(error);
                }
            };
        Ok(Device {
            handle,
            table,
            descriptor_writes: Cell::new(0),
            descriptor_write_payload_bytes: Cell::new(0),
        })
    }

    /// `vkDestroyInstance` — the ONE instance destruction (NO Drop on this
    /// wrapper — ash's exact posture; the renderer's ladders and the
    /// teardown manifest are the only callers, each exactly once per path).
    pub fn destroy_instance(&self) {
        // SAFETY: the instance is this context's own and live (the caller
        // owns the exactly-once discipline); allocation callbacks null;
        // after this call the handle and every pointer loaded through it
        // are dead (the library handle — the context's `entry` field —
        // outlives this call and closes after, the drop-order contract).
        unsafe { (self.table.destroy_instance)(self.handle, null()) };
    }
}

// ---------------------------------------------------------------------------
// Device
// ---------------------------------------------------------------------------

/// A live Vulkan device — the raw handle + the device table. NO Drop (ash's
/// exact posture): [`Device::destroy_device`] is the ONE device destruction
/// owner. Queues are plain handle types (no receiver methods measured —
/// they ride as arguments; design §6).
pub(crate) struct Device {
    handle: types::Device,
    table: DeviceTable,
    /// E3 (the sampler-validation census): monotonic count of
    /// descriptor WRITES submitted through this wrapper — the
    /// write-cost half of the descriptor story, counted at the ONE
    /// choke point every family's writes ride. Descriptor COUNTS
    /// (pools, sets) cannot establish write-cost parity on their
    /// own; this counter makes the writes a measured quantity.
    descriptor_writes: Cell<u64>,
    /// E3: those writes' PAYLOAD bytes — every write's
    /// `descriptor_count` times the size of the info array its
    /// pointer rides (image info, buffer info, or buffer view).
    descriptor_write_payload_bytes: Cell<u64>,
}

impl Device {
    /// The raw handle (the context's field conversion + the ash Device
    /// veneer's construction ride it).
    pub fn handle(&self) -> types::Device {
        self.handle
    }

    /// `vkGetDeviceQueue` — the family/index are exactly the ones the
    /// device was created with, so the returned handle is valid; queues
    /// cannot be destroyed, so there is no ownership to track.
    pub fn get_device_queue(&self, queue_family_index: u32, queue_index: u32) -> types::Queue {
        let mut queue = types::Queue::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the family/index match the device's creation;
        // the call writes the caller's handle slot.
        unsafe {
            (self.table.get_device_queue)(self.handle, queue_family_index, queue_index, &mut queue)
        };
        queue
    }

    /// `vkCreatePipelineCache` — the device-lifetime pipeline cache. The
    /// Vulkan result rides to the caller UNMAPPED (the creation cluster's
    /// `RendererError::vk` choke point keeps the device-loss typing — no
    /// drift).
    pub fn create_pipeline_cache(
        &self,
        create_info: &types::PipelineCacheCreateInfo,
    ) -> Result<types::PipelineCache, types::Result> {
        let mut cache = types::PipelineCache::null();
        // SAFETY: the live device's table command; `create_info` references
        // a caller-owned local (the default/empty create info); allocation
        // callbacks null; the cache is owned by the context from
        // installation and destroyed in `destroy` after every pipeline
        // state that used it (the manifest's destruction ladder).
        let result = unsafe {
            (self.table.create_pipeline_cache)(self.handle, create_info, null(), &mut cache)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(cache)
    }

    /// `vkCmdBindPipeline` — binds [`types::Pipeline`] to the recording
    /// command buffer's bind point (L3a — the scene_record migration's
    /// record surface). Vulkan contract (the caller's documented safety):
    /// the command buffer is recording inside a render pass compatible
    /// with the pipeline (the frame flow's pass-variant selection) and
    /// the pipeline is live (created from this device, not destroyed).
    pub fn cmd_bind_pipeline(
        &self,
        command_buffer: types::CommandBuffer,
        pipeline_bind_point: types::PipelineBindPoint,
        pipeline: types::Pipeline,
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the registry's vkCmdBindPipeline signature
        // takes NO device argument (the command buffer carries the
        // dispatch — vk.xml's own parameter list); `command_buffer` is
        // recording inside the caller's render pass and compatible with
        // `pipeline` (the caller's documented contract); the device is
        // this context's own and live.
        unsafe { (self.table.cmd_bind_pipeline)(command_buffer, pipeline_bind_point, pipeline) };
    }

    /// `vkCmdBindDescriptorSets` — binds descriptor sets to the command
    /// buffer from `first_set` under `layout` (L3a — the scene_record
    /// migration's record surface). The count/pointer pairs are derived
    /// from the slices themselves — the L2b standing law: each count IS
    /// the same slice's `len()` its pointer rides (the transcription
    /// states what ash's builder sugar derived invisibly). Vulkan
    /// contract (the caller's documented safety): `layout` is compatible
    /// with the pipeline bound to the command buffer, and each set in
    /// `descriptor_sets` matches the layout's bindings (the frame flow's
    /// material validation precedes recording).
    pub fn cmd_bind_descriptor_sets(
        &self,
        command_buffer: types::CommandBuffer,
        pipeline_bind_point: types::PipelineBindPoint,
        layout: types::PipelineLayout,
        first_set: u32,
        descriptor_sets: &[types::DescriptorSet],
        dynamic_offsets: &[u32],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the registry's vkCmdBindDescriptorSets
        // signature takes NO device argument (the command buffer
        // carries the dispatch); `command_buffer` is recording (the
        // caller's contract); `layout` is compatible with the bound
        // pipeline and each set matches its bindings (the caller's
        // documented contract); `descriptor_sets.len()` and
        // `dynamic_offsets.len()` are the counts the pointers ride (the
        // count/pointer-pair law); the device is this context's own and
        // live.
        unsafe {
            (self.table.cmd_bind_descriptor_sets)(
                command_buffer,
                pipeline_bind_point,
                layout,
                first_set,
                descriptor_sets.len() as u32,
                descriptor_sets.as_ptr(),
                dynamic_offsets.len() as u32,
                dynamic_offsets.as_ptr(),
            )
        };
    }

    /// `vkCmdBindVertexBuffers` — binds vertex buffers to the recording
    /// command buffer from `first_binding` (L3c — the corner migration's
    /// record surface). The count is derived from the buffer slice —
    /// the L2b standing law: the count IS the same slice's `len()` its
    /// pointer rides (the transcription states what ash's builder sugar
    /// derived invisibly). The registry's signature carries ONE count —
    /// `bindingCount`; `pOffsets` rides it implicitly (its length MUST
    /// equal `buffers`' length — the caller's contract: the two slices
    /// are parallel by construction; the gathered draw binds pass one
    /// offset per buffer, the VUID-arraylength law). Vulkan contract
    /// (the caller's documented safety): the command buffer is recording;
    /// every bound buffer is live (created from this device, not
    /// destroyed; the offset state's binding range covers each buffer's
    /// whole extent for the recorded draws); the device is this context's
    /// own and live.
    pub fn cmd_bind_vertex_buffers(
        &self,
        command_buffer: types::CommandBuffer,
        first_binding: u32,
        buffers: &[types::Buffer],
        offsets: &[types::DeviceSize],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the registry's vkCmdBindVertexBuffers takes
        // FIVE arguments (commandBuffer, firstBinding, bindingCount,
        // pBuffers, pOffsets — no separate offsets count; pOffsets
        // rides bindingCount, equal length by the caller's contract);
        // `command_buffer` is recording (the caller's contract);
        // `buffers`/`offsets` are caller-owned live slices alive across
        // the call and `buffers`' length is the count its pointer rides
        // (the count/pointer-pair law); the device is this context's own
        // and live.
        unsafe {
            (self.table.cmd_bind_vertex_buffers)(
                command_buffer,
                first_binding,
                buffers.len() as u32,
                buffers.as_ptr(),
                offsets.as_ptr(),
            )
        };
    }

    /// `vkCmdBindIndexBuffer` — binds the index buffer to the recording
    /// command buffer (L3c — the corner migration's record surface:
    /// the OPTIONAL R11 index stream's pair). Vulkan contract (the
    /// caller's documented safety): the command buffer is recording;
    /// `buffer` is live (created from this device, not destroyed);
    /// `memory_offset` sits inside the buffer's bound range (the
    /// caller's contract — the index stream's own offset, 0 on the
    /// whole-buffer binding the built paths issue); the device is this
    /// context's own and live.
    pub fn cmd_bind_index_buffer(
        &self,
        command_buffer: types::CommandBuffer,
        buffer: types::Buffer,
        memory_offset: types::DeviceSize,
        index_type: types::IndexType,
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the registry's vkCmdBindIndexBuffer signature
        // takes NO device argument (the command buffer carries the
        // dispatch); `command_buffer` is recording (the caller's
        // contract); `buffer`/`memory_offset`/`index_type` are the
        // caller's live values (the registry's own parameter list —
        // `DeviceSize` is the u64 alias, `IndexType` the i32 enum, both
        // transcribed at the registry's widths); the device is this
        // context's own and live.
        unsafe {
            (self.table.cmd_bind_index_buffer)(command_buffer, buffer, memory_offset, index_type)
        };
    }

    /// `vkCmdDraw` — issues a non-indexed draw from the command
    /// buffer's currently bound state (L3a — the scene_record
    /// migration's record surface). Vulkan contract (the caller's
    /// documented safety): the bound vertex state, pipeline, and
    /// descriptor sets are valid and compatible with the draw.
    pub fn cmd_draw(
        &self,
        command_buffer: types::CommandBuffer,
        vertex_count: u32,
        instance_count: u32,
        first_vertex: u32,
        first_instance: u32,
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the registry's vkCmdDraw signature takes NO
        // device argument (the command buffer carries the dispatch);
        // `command_buffer` is recording with bound state compatible
        // with the draw (the caller's documented contract — the frame
        // flow's bind order); the device is this context's own and live.
        unsafe {
            (self.table.cmd_draw)(
                command_buffer,
                vertex_count,
                instance_count,
                first_vertex,
                first_instance,
            )
        };
    }

    /// `vkCmdDrawIndexed` — issues an indexed draw from the command
    /// buffer's currently bound state (L3c — the corner migration's
    /// record surface: the OPTIONAL R11 index stream's draw arm). The
    /// counts are plain scalars (the registry's parameter list). Vulkan
    /// contract (the caller's documented safety): the bound vertex
    /// state, index buffer, pipeline, and descriptor sets are valid and
    /// compatible with the draw (the frame flow's bind order — one
    /// bind, then the per-range draws).
    pub fn cmd_draw_indexed(
        &self,
        command_buffer: types::CommandBuffer,
        index_count: u32,
        instance_count: u32,
        first_index: u32,
        vertex_offset: i32,
        first_instance: u32,
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the registry's vkCmdDrawIndexed signature
        // takes NO device argument (the command buffer carries the
        // dispatch); `command_buffer` is recording with bound state
        // compatible with the draw (the caller's documented contract —
        // the frame flow's bind order); the device is this context's
        // own and live.
        unsafe {
            (self.table.cmd_draw_indexed)(
                command_buffer,
                index_count,
                instance_count,
                first_index,
                vertex_offset,
                first_instance,
            )
        };
    }

    /// `vkCmdDrawIndirect` — issues draws from command data read out of
    /// a buffer at record time (L3d — the proxy_draw migration's record
    /// surface: the 6-E2 per-kind submission reads the packed command
    /// blocks from the proxy indirect buffer). The arguments are the
    /// registry's own parameter list (the signatures.rs probe pins the
    /// shape): `offset` is a `DeviceSize` byte offset into `buffer`;
    /// `drawCount`/`stride` are the u32 command count and byte spacing
    /// (the registry's scalar form — no pointer pair rides the command's
    /// handles). Vulkan contract (the caller's documented safety): the
    /// command buffer is recording; `buffer` was created with the
    /// `INDIRECT_BUFFER` usage, has memory bound, and `offset` sits
    /// inside its bound range (the command the data names draws within
    /// bounds the caller guarantees); `drawCount` is what the caller
    /// issues (the indirect block's fixed one-per-kind discipline needs
    /// no multiDrawIndirect feature at drawCount 1); the bound vertex
    /// state, pipeline, and descriptor sets are valid and compatible
    /// with the draw.
    pub fn cmd_draw_indirect(
        &self,
        command_buffer: types::CommandBuffer,
        buffer: types::Buffer,
        offset: types::DeviceSize,
        draw_count: u32,
        stride: u32,
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the registry's vkCmdDrawIndirect signature
        // takes NO device argument (the command buffer carries the
        // dispatch); `command_buffer` is recording with bound state
        // compatible with the draw (the caller's documented contract —
        // the proxy flow's bind order); `buffer`/`offset`/`draw_count`/
        // `stride` are the caller's live values at the registry's own
        // widths; the device is this context's own and live.
        unsafe {
            (self.table.cmd_draw_indirect)(command_buffer, buffer, offset, draw_count, stride)
        };
    }

    /// `vkCreatePipelineLayout` — creates the pipeline layout (L3b — the
    /// sky_draw migration's build surface). The Vulkan result rides to
    /// the caller UNMAPPED (the creation cluster's `RendererError::vk`
    /// choke point keeps the device-loss typing — no drift; the
    /// `create_pipeline_cache` shape). Vulkan contract (the caller's
    /// documented safety): every set layout named by the create info is
    /// live (the sky state owns its layout immediately below the call);
    /// allocation callbacks are null (the renderer never customizes
    /// allocation — ash parity).
    pub fn create_pipeline_layout(
        &self,
        create_info: &types::PipelineLayoutCreateInfo,
    ) -> Result<types::PipelineLayout, types::Result> {
        let mut layout = types::PipelineLayout::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` and its set-layout slice reference
        // caller-owned locals alive across the call (the caller's
        // contract — every count stated from the same slice its pointer
        // rides, the L2b count/pointer-pair law); allocation callbacks
        // null; the layout is owned by the caller from installation and
        // destroyed exactly once by its one owner (the sky state's
        // release).
        let result = unsafe {
            (self.table.create_pipeline_layout)(self.handle, create_info, null(), &mut layout)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(layout)
    }

    /// `vkCreateGraphicsPipelines` — creates ONE graphics pipeline
    /// (L3b — the sky_draw migration's build surface; the measured
    /// consumer requests a single pipeline — the module's fullscreen
    /// triangle). The transcribed PFN's output parameter is the
    /// registry's single-pointer form, so the contract is one pipeline
    /// per call: `create_info` is the single info, and the registry's
    /// `createInfoCount` is the one the lone pointer rides (the
    /// count/pointer-pair symmetry by construction). The Vulkan result
    /// rides to the caller UNMAPPED (the `RendererError::vk` choke
    /// point); on failure the single requested creation produces no
    /// valid handle, so nothing leaks. The ash-era caller discarded
    /// ash's error payload wholesale — measured truth: it was NOT an
    /// empty vector; ash's method sets the output vector's length to
    /// `create_infos.len()` BEFORE the result match and returns it on
    /// the error arm too (ash 0.38's `device.rs:2165-2168`:
    /// `pipelines.set_len(create_infos.len());` before `match err_code`
    /// — a LENGTH-N vector of the failed creation's driver-written
    /// non-handles, N=1 at the sky-era single-info call, whose
    /// `.map_err(|(_, e)| …)` threw it away). Our single-pointer form
    /// has no vector to carry — same leak-freedom, no discarded buffer.
    /// Allocator null (ash parity).
    pub fn create_graphics_pipelines(
        &self,
        pipeline_cache: types::PipelineCache,
        create_info: &types::GraphicsPipelineCreateInfo,
    ) -> Result<types::Pipeline, types::Result> {
        let mut pipeline = types::Pipeline::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `pipeline_cache` is the context's live
        // device-lifetime cache (the field's own contract);
        // `create_info` and its stage/slice pointers reference
        // caller-owned locals alive across the call (the caller's
        // contract — every count stated from the same slice its pointer
        // rides, the L2b count/pointer-pair law); allocation callbacks
        // null; the pipeline is owned by the caller from installation
        // and destroyed exactly once by its one owner (the sky state's
        // release).
        let result = unsafe {
            (self.table.create_graphics_pipelines)(
                self.handle,
                pipeline_cache,
                1,
                create_info,
                null(),
                &mut pipeline,
            )
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(pipeline)
    }

    /// `vkCreateRenderPass` — creates the render pass (L3m — the
    /// pipelines migration's build surface: the pass-resource aggregate's
    /// ONE render pass, created once per pipeline state). The Vulkan
    /// result rides to the caller UNMAPPED (the creation cluster's
    /// `RendererError::vk` choke point keeps the device-loss typing — no
    /// drift; the `create_pipeline_cache` shape). Vulkan contract (the
    /// caller's documented safety): the create info's attachment/
    /// subpass/dependency arrays are caller-owned locals alive across the
    /// call and every count is stated from the same slice its pointer
    /// rides (the L2b count/pointer-pair law); allocation callbacks are
    /// null (the renderer never customizes allocation — ash parity); the
    /// pass is owned by the caller from creation and destroyed exactly
    /// once by its one owner (the aggregate's destroy ladder).
    pub fn create_render_pass(
        &self,
        create_info: &types::RenderPassCreateInfo,
    ) -> Result<types::RenderPass, types::Result> {
        let mut render_pass = types::RenderPass::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` and its array pointers reference
        // caller-owned locals alive across the call (the caller's
        // contract — every count stated from the same slice its pointer
        // rides, the L2b count/pointer-pair law); allocation callbacks
        // null; the pass is owned by the caller from installation and
        // destroyed exactly once by its one owner (the aggregate's
        // destroy ladder).
        let result = unsafe {
            (self.table.create_render_pass)(self.handle, create_info, null(), &mut render_pass)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(render_pass)
    }

    /// `vkUpdateDescriptorSets` — records the descriptor writes (L3b —
    /// the sky_draw migration's build surface: the sky set's dynamic
    /// uniform binding). The count/pointer pairs are derived from the
    /// slices themselves — the L2b standing law: each count IS the same
    /// slice's `len()` its pointer rides (the transcription states what
    /// ash's builder sugar derived invisibly). Vulkan contract (the
    /// caller's documented safety): each destination set is live and
    /// matches its writes (a fresh pool's set), and the buffers the
    /// writes reference are live (the sky state's mapped uniform
    /// outlives the pool).
    pub fn update_descriptor_sets(
        &self,
        descriptor_writes: &[types::WriteDescriptorSet],
        descriptor_copies: &[types::CopyDescriptorSet],
    ) {
        // E3 (the sampler-validation census): the write-cost half of
        // the descriptor story, counted HERE — the single choke point
        // every family's writes ride. The payload is each write's
        // `descriptor_count` times the size of the info array its
        // pointer rides; a write carrying no pointer (a structural
        // impossibility in this engine's usage, but defended) counts
        // its descriptor count against the buffer-view size so the
        // total never silently drops to zero.
        let payload = descriptor_writes
            .iter()
            .map(|write| {
                let count = u64::from(write.descriptor_count);
                if !write.p_image_info.is_null() {
                    count * size_of::<types::DescriptorImageInfo>() as u64
                } else if !write.p_buffer_info.is_null() {
                    count * size_of::<types::DescriptorBufferInfo>() as u64
                } else {
                    count * size_of::<types::BufferView>() as u64
                }
            })
            .sum::<u64>();
        self.descriptor_writes
            .set(self.descriptor_writes.get() + descriptor_writes.len() as u64);
        self.descriptor_write_payload_bytes
            .set(self.descriptor_write_payload_bytes.get() + payload);
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the registry's vkUpdateDescriptorSets takes no
        // allocator; `descriptor_writes.len()`/`descriptor_copies.len()`
        // are the counts the pointers ride (the count/pointer-pair law);
        // the sets and buffers the writes reference are live (the
        // caller's documented contract); the device is this context's
        // own and live.
        unsafe {
            (self.table.update_descriptor_sets)(
                self.handle,
                descriptor_writes.len() as u32,
                descriptor_writes.as_ptr(),
                descriptor_copies.len() as u32,
                descriptor_copies.as_ptr(),
            )
        };
    }

    /// E3: the descriptor-write census — `(write count, payload
    /// bytes)` monotonic over this device's whole lifetime. The
    /// renderer's allocation census surfaces it; batteries read
    /// DELTAS around the phases they compare (the counter is
    /// session-wide, never per frame).
    pub fn descriptor_write_census(&self) -> (u64, u64) {
        (
            self.descriptor_writes.get(),
            self.descriptor_write_payload_bytes.get(),
        )
    }

    /// `vkDestroyShaderModule` — the shader module's ONE destruction
    /// (L3b — the sky_draw migration's teardown surface: the module is
    /// consumed by the pipeline builds and destroyed exactly once, by
    /// this module's state — the exactly-once discipline, the L2
    /// artifact §2). Vulkan contract (the caller's documented safety):
    /// the module is no longer in use by any command (the device is
    /// idle — the caller's teardown/ladder ordering); allocator null
    /// (ash parity).
    pub fn destroy_shader_module(&self, shader_module: types::ShaderModule) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `shader_module` was created from this device
        // and is the caller's to destroy exactly once (the caller's
        // documented contract — the sky state's build/release owns it);
        // allocator null; the module must not be in use (the caller's
        // idle-discipline).
        unsafe { (self.table.destroy_shader_module)(self.handle, shader_module, null()) };
    }

    /// `vkDestroyPipeline` — the pipeline's ONE destruction (L3b — the
    /// sky_draw migration's teardown surface; the sky state's own
    /// pipeline, destroyed exactly once by its state — the exactly-once
    /// discipline). Vulkan contract (the caller's documented safety):
    /// the pipeline is no longer in use by any command (the device is
    /// idle — the caller's teardown/replacement ordering); null handles
    /// from the partial state are valid spec no-ops; allocator null (ash
    /// parity).
    pub fn destroy_pipeline(&self, pipeline: types::Pipeline) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `pipeline` was created from this device and is
        // the caller's to destroy exactly once (the caller's documented
        // contract — the sky state's release owns it); allocator null;
        // the pipeline must not be in use (the caller's idle-discipline).
        unsafe { (self.table.destroy_pipeline)(self.handle, pipeline, null()) };
    }

    /// `vkDestroyPipelineLayout` — the pipeline layout's ONE destruction
    /// (L3b — the sky_draw migration's teardown surface; the sky state's
    /// own layout, destroyed exactly once by its state — the
    /// exactly-once discipline). Vulkan contract (the caller's
    /// documented safety): no pipeline referencing the layout is in use
    /// (the device is idle — the caller destroys the layout only after
    /// the pipeline that reads it); null handles from the partial state
    /// are valid spec no-ops; allocator null (ash parity).
    pub fn destroy_pipeline_layout(&self, pipeline_layout: types::PipelineLayout) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `pipeline_layout` was created from this device
        // and is the caller's to destroy exactly once (the caller's
        // documented contract — the sky state's release owns it);
        // allocator null; the layout must not be referenced by any live
        // pipeline (the caller's ordering).
        unsafe { (self.table.destroy_pipeline_layout)(self.handle, pipeline_layout, null()) };
    }

    /// `vkDestroyRenderPass` — the render pass's ONE destruction
    /// (L3m — the pipelines migration's teardown surface: the aggregate's
    /// own render pass, destroyed exactly once by the destroy ladder —
    /// the exactly-once discipline; the last rung, after every pipeline
    /// that references it and every framebuffer's objects). Vulkan
    /// contract (the caller's documented safety): no pipeline or
    /// framebuffer referencing the pass is in use (the device is idle);
    /// null handles from the partial state are valid spec no-ops;
    /// allocator null (ash parity).
    pub fn destroy_render_pass(&self, render_pass: types::RenderPass) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `render_pass` was created from this device and
        // is the caller's to destroy exactly once (the caller's
        // documented contract — the aggregate's destroy ladder owns it);
        // allocator null; the pass must not be referenced by any live
        // pipeline/framebuffer (the caller's destroy ordering).
        unsafe { (self.table.destroy_render_pass)(self.handle, render_pass, null()) };
    }

    /// `vkDestroyDescriptorPool` — the descriptor pool's ONE destruction
    /// (L3b — the sky_draw migration's teardown surface; the pool owns
    /// its sets — destroying it releases the sky set with it, the exact
    /// ash-era shape). Vulkan contract (the caller's documented
    /// safety): no descriptor set allocated from the pool is in use (the
    /// device is idle); null handles from the partial state are valid
    /// spec no-ops; allocator null (ash parity).
    pub fn destroy_descriptor_pool(&self, descriptor_pool: types::DescriptorPool) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `descriptor_pool` was created from this device
        // and is the caller's to destroy exactly once (the caller's
        // documented contract — the sky state's release owns it);
        // allocator null; the pool's sets must not be in use (the
        // caller's idle-discipline).
        unsafe { (self.table.destroy_descriptor_pool)(self.handle, descriptor_pool, null()) };
    }

    /// `vkDestroyDescriptorSetLayout` — the descriptor set layout's ONE
    /// destruction (L3b — the sky_draw migration's teardown surface; the
    /// sky state's own layout, destroyed exactly once by its state — the
    /// exactly-once discipline; the pool is destroyed before this, so no
    /// set from it can outlive the layout). Vulkan contract (the caller's
    /// documented safety): no descriptor set or pipeline layout
    /// referencing the layout is in use (the device is idle); null
    /// handles from the partial state are valid spec no-ops; allocator
    /// null (ash parity).
    pub fn destroy_descriptor_set_layout(&self, descriptor_set_layout: types::DescriptorSetLayout) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `descriptor_set_layout` was created from this
        // device and is the caller's to destroy exactly once (the
        // caller's documented contract — the sky state's release owns
        // it); allocator null; the layout must not be referenced (the
        // caller's ordering — the pool's destruction precedes this).
        unsafe {
            (self.table.destroy_descriptor_set_layout)(self.handle, descriptor_set_layout, null())
        };
    }

    /// `vkCreateDescriptorSetLayout` — creates the immutable set layout
    /// (L3j — the descriptors migration grew the creation/allocate trio
    /// beside the L3b destroy siblings: the foundation's layout and the
    /// per-family layouts). The Vulkan result rides to the caller
    /// UNMAPPED (the caller's choke point keeps the device-loss typing —
    /// no drift). Vulkan contract (the caller's documented safety):
    /// `create_info` references caller-owned locals alive across the
    /// call (the binding slice lives through it); allocation callbacks
    /// null (ash parity); the layout is the caller's own from creation
    /// until its ONE destruction site (the state's release owns it).
    pub fn create_descriptor_set_layout(
        &self,
        create_info: &types::DescriptorSetLayoutCreateInfo,
    ) -> Result<types::DescriptorSetLayout, types::Result> {
        let mut layout = types::DescriptorSetLayout::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references caller-owned locals
        // (the binding/pool-size arrays outlive the call); allocation
        // callbacks null; the layout is the caller's own from creation.
        let result = unsafe {
            (self.table.create_descriptor_set_layout)(self.handle, create_info, null(), &mut layout)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(layout)
    }

    /// `vkCreateDescriptorPool` — creates the descriptor pool (L3j — the
    /// descriptors migration's creation trio: the pool is the ONE
    /// destruction owner of its sets — the destroy siblings' docs state
    /// the ownership). The Vulkan result rides to the caller UNMAPPED
    /// (the caller's choke point keeps the device-loss typing — no
    /// drift). Vulkan contract (the caller's documented safety):
    /// `create_info` references caller-owned locals alive across the
    /// call (the pool-size slice lives through it); allocation callbacks
    /// null (ash parity); the pool is the caller's own from creation
    /// until its ONE destruction site.
    pub fn create_descriptor_pool(
        &self,
        create_info: &types::DescriptorPoolCreateInfo,
    ) -> Result<types::DescriptorPool, types::Result> {
        let mut pool = types::DescriptorPool::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references caller-owned locals
        // (the pool-size array outlives the call); allocation callbacks
        // null; the pool is the caller's own from creation.
        let result = unsafe {
            (self.table.create_descriptor_pool)(self.handle, create_info, null(), &mut pool)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(pool)
    }

    /// `vkAllocateDescriptorSets` — allocates the layout's sets from the
    /// pool (L3j — the descriptors migration's creation trio; the result
    /// is the ONE allocation owner of the returned sets — destroying
    /// their pool releases them). The Vulkan result rides to the caller
    /// UNMAPPED (the caller's choke point keeps the device-loss typing —
    /// no drift). Vulkan contract (the caller's documented safety):
    /// `allocate_info` references caller-owned locals alive across the
    /// call (the layout array lives through it); allocation callbacks
    /// null (ash parity).
    pub fn allocate_descriptor_sets(
        &self,
        allocate_info: &types::DescriptorSetAllocateInfo,
    ) -> Result<Vec<types::DescriptorSet>, types::Result> {
        let count = allocate_info.descriptor_set_count as usize;
        // Null-seeded slots: the PFN overwrites every one on success (the
        // registry's contract — it writes all `descriptor_set_count`
        // handles); on failure the Err arm drops the vector unobserved
        // (the L3g allocate_command_buffers' shape — the same
        // count-from-the-info discipline).
        let mut sets = vec![types::DescriptorSet::null(); count];
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `allocate_info` references a caller-owned local
        // (its count IS the caller's declared allocation — the vector
        // holds exactly that many initialized slots for the call to
        // write); the pool is live and from this device.
        let result = unsafe {
            (self.table.allocate_descriptor_sets)(self.handle, allocate_info, sets.as_mut_ptr())
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(sets)
    }

    /// `vkDestroyBuffer` — the buffer's ONE destruction (L3b — the
    /// sky_draw migration's teardown surface; the frame buffer,
    /// unmapped + its memory freed by the state's release in the asset
    /// order below — buffer, then memory). Vulkan contract (the caller's
    /// documented safety): the buffer is no longer bound or in use (the
    /// device is idle; the state unmaps first); null handles from the
    /// partial state are valid spec no-ops; allocator null (ash parity).
    pub fn destroy_buffer(&self, buffer: types::Buffer) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `buffer` was created from this device and is
        // the caller's to destroy exactly once (the caller's documented
        // contract — the sky state's release owns it); allocator null;
        // the buffer must not be in use (the caller's idle-discipline).
        unsafe { (self.table.destroy_buffer)(self.handle, buffer, null()) };
    }

    /// `vkUnmapMemory` — unmaps the mapped memory region (L3b — the
    /// sky_draw migration's teardown surface: the frame region's mapped
    /// pointer is invalidated BEFORE the memory dies — the state's
    /// release order). The registry signature takes no allocator.
    /// Vulkan contract (the caller's documented safety): no host access
    /// to the region is in flight (the caller's slot contract).
    pub fn unmap_memory(&self, memory: types::DeviceMemory) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `memory` is this device's allocation and is
        // mapped (the caller's documented contract — the state tracks
        // the mapped flag and clears it here); no host access is in
        // flight (the caller's slot contract).
        unsafe { (self.table.unmap_memory)(self.handle, memory) };
    }

    /// `vkFreeMemory` — the allocation's ONE release (L3b — the sky_draw
    /// migration's teardown surface; the frame memory, unmapped and its
    /// buffer destroyed before it — the state's release order). The
    /// allocation's creator (the helper's allocate path) hands ownership
    /// to the caller at return; this is the state's one disposer. Vulkan
    /// contract (the caller's documented safety): nothing references the
    /// allocation (the buffer is destroyed first); allocator null (ash
    /// parity).
    /// `vkAllocateMemory` — allocates one device-memory region (E-5
    /// residue: the context's last ash-Device reader moves onto this
    /// wrapper; the `DeviceTable.allocate_memory` field was L2 material
    /// and now leaves the module's dead-code mask by consumption). The
    /// info is the caller's `MemoryAllocateInfo`; allocation callbacks
    /// are null (the renderer's standing choice); the returned memory is
    /// the caller's own from success and is freed exactly once by its
    /// one owner (the `free_memory` sibling). The result rides UNMAPPED
    /// (the caller's `RendererError::vk` choke keeps the device-loss
    /// typing — the `create_image` shape).
    pub fn allocate_memory(
        &self,
        allocate_info: &types::MemoryAllocateInfo,
    ) -> Result<types::DeviceMemory, types::Result> {
        let mut memory = types::DeviceMemory::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `allocate_info` references a caller-owned local
        // alive across the call; allocation callbacks null; on success
        // the memory is the caller's own exactly-once allocation.
        let result = unsafe {
            (self.table.allocate_memory)(self.handle, allocate_info, null(), &mut memory)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(memory)
    }

    pub fn free_memory(&self, memory: types::DeviceMemory) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `memory` is this device's allocation and the
        // caller's to free exactly once (the caller's documented
        // contract — the sky state's release owns it); allocator null;
        // nothing references the allocation (the caller's ordering).
        unsafe { (self.table.free_memory)(self.handle, memory, null()) };
    }

    /// `vkCreateSampler` — creates the sampler (L3k — the textures
    /// migration's sampler-pool surface: the pool's NEAREST sampler at
    /// creation + the TRILINEAR sampler at its lazy first request). The
    /// result rides UNMAPPED (the caller's choke point keeps the
    /// device-loss typing — no drift; the `create_image` shape). Vulkan
    /// contract (the caller's documented safety): `create_info`
    /// references caller-owned locals alive across the call; allocation
    /// callbacks null (the renderer's standing choice); the sampler is
    /// owned by the caller from creation and destroyed exactly once by
    /// its one owner (the pool's destroy).
    pub fn create_sampler(
        &self,
        create_info: &types::SamplerCreateInfo,
    ) -> Result<types::Sampler, types::Result> {
        let mut sampler = types::Sampler::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references caller-owned locals
        // alive across the call; allocation callbacks null; the sampler
        // is the caller's own from creation (the pool's destroy owns the
        // exactly-once release).
        let result =
            unsafe { (self.table.create_sampler)(self.handle, create_info, null(), &mut sampler) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(sampler)
    }

    /// `vkDestroySampler` — the sampler's ONE destruction owner (L3k —
    /// the textures migration's pool surface: `SamplerPool::destroy`
    /// mem::take's both slots and calls this exactly once per slot —
    /// null handles from partial/repeated teardown are valid (the L3b
    /// destroy sibling's exact posture)). The registry command is
    /// void-result (`signatures.rs`'s probe pins the shape). Vulkan
    /// contract (the caller's documented safety): `sampler` was created
    /// from this device and is the caller's to release exactly once;
    /// allocator null (the renderer's standing choice).
    pub fn destroy_sampler(&self, sampler: types::Sampler) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `sampler` is this device's and the caller's
        // to release exactly once (the pool's destroy owns the
        // ordering); allocator null.
        unsafe { (self.table.destroy_sampler)(self.handle, sampler, null()) };
    }

    /// `vkGetFenceStatus` — polls a fence's signal state WITHOUT
    /// blocking (L3i — the staging migration's readiness-tracking
    /// poll: the retire sweep's classified prefix, the drain's and the
    /// flush's timeout classifications, and the ticket-completion check
    /// all ride it). ash's exact mapping, verified at source
    /// (`device.rs`'s measured posture): SUCCESS → `Ok(true)`
    /// (signaled), NOT_READY → `Ok(false)` (pending); every other
    /// result rides to the caller UNMAPPED (the classifier's
    /// device-loss typing — no drift, the `wait_for_fences` shape).
    /// Vulkan contract (the caller's documented safety): `fence` is a
    /// live fence of this device, owned exactly once by the caller
    /// (the staging pool's own in-flight entries / tickets).
    pub fn get_fence_status(&self, fence: types::Fence) -> Result<bool, types::Result> {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `fence` is the caller's live fence (the
        // caller's documented contract — the staging pool owns its
        // fences exactly once each until the retire/destroy).
        let result = unsafe { (self.table.get_fence_status)(self.handle, fence) };
        match result {
            types::Result::SUCCESS => Ok(true),
            types::Result::NOT_READY => Ok(false),
            other => Err(other),
        }
    }

    /// `vkWaitForFences` — blocks until the fences signal (L3e — the
    /// capture migration's take-path fence wait: the take waits the
    /// recording slot's submission fence, proving the recorded copy
    /// complete before the readback reads it). The arguments are the
    /// registry's own parameter list (the signatures.rs probe pins the
    /// shape): `fenceCount` rides `fences.len()` (the L2b standing law —
    /// each count IS the same slice's `len()` its pointer rides);
    /// `waitAll` is the registry's VK_TRUE/VK_FALSE (1/0 — bool's cast
    /// is the registry's own encoding); `timeout` is nanoseconds. The
    /// Vulkan result rides to the caller UNMAPPED (the caller's
    /// `RendererError` choke point keeps the device-loss typing — no
    /// drift; the `create_pipeline_cache` shape). Vulkan contract (the
    /// caller's documented safety): every fence in the slice is a live,
    /// signalable fence of this device (the caller's slot contract — the
    /// recording frame's own fence).
    pub fn wait_for_fences(
        &self,
        fences: &[types::Fence],
        wait_all: bool,
        timeout: u64,
    ) -> Result<(), types::Result> {
        let f = self.table.wait_for_fences;
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `fences` is a caller-lived slice of valid live
        // fences (the caller's documented contract); the count/pointer
        // pair rides the slice itself; `waitAll` carries the registry's
        // VK_TRUE/VK_FALSE values; the device is this context's own and
        // live.
        let result = unsafe {
            (f)(
                self.handle,
                fences.len() as u32,
                fences.as_ptr(),
                wait_all as types::Bool32,
                timeout,
            )
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(())
    }

    /// `vkCreateImage` — creates the image (L3f — the swapchain
    /// migration's build surface: the per-image depth attachment, one per
    /// swapchain image — corrective finding A). The Vulkan result rides
    /// to the caller UNMAPPED (the creation cluster's `RendererError::vk`
    /// choke point keeps the device-loss typing — no drift; the
    /// `create_pipeline_layout` shape). Vulkan contract (the caller's
    /// documented safety): `create_info` references caller-owned locals
    /// alive across the call (every count/pointer pair stated from the
    /// same slice its pointer rides — the L2b standing law); allocation
    /// callbacks null (ash parity); the image is owned by the caller from
    /// creation and destroyed exactly once by its one owner (the swapchain
    /// state's destroy).
    pub fn create_image(
        &self,
        create_info: &types::ImageCreateInfo,
    ) -> Result<types::Image, types::Result> {
        let mut image = types::Image::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references caller-owned locals
        // alive across the call; allocation callbacks null; the image is
        // the caller's own from creation (the swapchain state's destroy
        // owns the exactly-once release).
        let result =
            unsafe { (self.table.create_image)(self.handle, create_info, null(), &mut image) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(image)
    }

    /// `vkCreateImageView` — creates the image view (L3f — the swapchain
    /// migration's build surface: the per-image color view and the
    /// per-image depth view). The result rides UNMAPPED (the caller's
    /// choke point keeps the device-loss typing — no drift). Vulkan
    /// contract (the caller's documented safety): the image is live and
    /// owned by the caller's device (the swapchain state's own); allocation
    /// callbacks null; the view is owned by the caller from creation and
    /// destroyed exactly once by its one owner (the state's destroy).
    pub fn create_image_view(
        &self,
        create_info: &types::ImageViewCreateInfo,
    ) -> Result<types::ImageView, types::Result> {
        let mut view = types::ImageView::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references caller-owned locals
        // alive across the call; the image is this device's live one
        // (the caller's documented contract); allocation callbacks null;
        // the view is the caller's own from creation (the state's destroy
        // owns the exactly-once release).
        let result =
            unsafe { (self.table.create_image_view)(self.handle, create_info, null(), &mut view) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(view)
    }

    /// `vkGetImageMemoryRequirements` — the plain copy (L3f — the swapchain
    /// migration's build surface: the depth attachment's sizing input to
    /// the memory-type pick). The registry command is void-result
    /// (`signatures.rs`'s probe pins the shape); the copy feeds the pure
    /// pick. Vulkan contract (the caller's documented safety): the image
    /// was created from this device and is live (the caller's build owns
    /// it from creation).
    pub fn get_image_memory_requirements(&self, image: types::Image) -> types::MemoryRequirements {
        let mut requirements = types::MemoryRequirements::default();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `image` is this device's live one (the caller's
        // documented contract); the call writes the caller's plain copy.
        unsafe {
            (self.table.get_image_memory_requirements)(self.handle, image, &mut requirements)
        };
        requirements
    }

    /// `vkBindImageMemory` — binds the image's allocation (L3f — the
    /// swapchain migration's build surface: the depth attachment's
    /// memory, sized by the requirements above and owned by the caller's
    /// state from the bind). Vulkan contract (the caller's documented
    /// safety): `memory_offset` is zero (the full allocation), the image
    /// has never been bound before (Vulkan allows exactly one binding),
    /// and the allocation was sized by this image's own requirements;
    /// allocation callbacks null (the registry takes none).
    pub fn bind_image_memory(
        &self,
        image: types::Image,
        memory: types::DeviceMemory,
        memory_offset: types::DeviceSize,
    ) -> Result<(), types::Result> {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the image/memory pair is this iteration's own
        // fresh pair (the caller's documented contract — created and
        // pushed above each, never bound before, sized by the
        // requirements pair produced); the device is this context's own
        // and live.
        let result =
            unsafe { (self.table.bind_image_memory)(self.handle, image, memory, memory_offset) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(())
    }

    /// `vkCreateFramebuffer` — creates the framebuffer (L3f — the
    /// swapchain migration's build surface: the per-view framebuffers,
    /// index-aligned with the swapchain images). The result rides
    /// UNMAPPED (the caller's choke point keeps the device-loss typing —
    /// no drift). Vulkan contract (the caller's documented safety):
    /// `create_info`'s attachment slice is live-state-owned views and the
    /// count IS the same slice's `len()` the pointer rides (the L2b
    /// count/pointer-pair law); `render_pass` is the one the caller's
    /// pipeline discipline guarantees compatible; allocation callbacks
    /// null; the framebuffer is owned by the caller from creation and
    /// destroyed exactly once by its one owner (the swapchain state's
    /// destroy).
    pub fn create_framebuffer(
        &self,
        create_info: &types::FramebufferCreateInfo,
    ) -> Result<types::Framebuffer, types::Result> {
        let mut framebuffer = types::Framebuffer::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` and its attachment slice reference
        // caller-owned locals alive across the call; allocation callbacks
        // null; the framebuffer is the caller's own from creation (the
        // state's destroy owns the exactly-once release).
        let result = unsafe {
            (self.table.create_framebuffer)(self.handle, create_info, null(), &mut framebuffer)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(framebuffer)
    }

    /// `vkDestroyFramebuffer` — the framebuffer's ONE destruction (L3f —
    /// the swapchain migration's teardown surface; the framebuffers are
    /// the swapchain state's own, released before the views they
    /// reference — the state's destroy order). Vulkan contract (the
    /// caller's documented safety): no pending submission or outstanding
    /// present wait references the framebuffer (the caller idled the
    /// device first — the manifest's ladder); allocator null (ash parity).
    pub fn destroy_framebuffer(&self, framebuffer: types::Framebuffer) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `framebuffer` was created from this device and
        // is the caller's to destroy exactly once (the caller's documented
        // contract — the swapchain state's destroy owns it); allocator
        // null; the device is idle (the caller's manifest discipline).
        unsafe { (self.table.destroy_framebuffer)(self.handle, framebuffer, null()) };
    }

    /// `vkDestroyImage` — the image's ONE destruction (L3f — the swapchain
    /// migration's teardown surface; the per-image depth attachments are
    /// the swapchain state's own, released after their views and before
    /// their memories — the state's destroy order). Vulkan contract (the
    /// caller's documented safety): the image is no longer bound or in use
    /// (the device is idle — the caller's manifest discipline); its memory
    /// is released by the caller immediately after (the state's order);
    /// allocator null (ash parity).
    pub fn destroy_image(&self, image: types::Image) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `image` was created from this device and is the
        // caller's to destroy exactly once (the caller's documented
        // contract — the swapchain state's destroy owns it); allocator
        // null; the image is not in use (the caller's idle-discipline).
        unsafe { (self.table.destroy_image)(self.handle, image, null()) };
    }

    /// `vkDestroyImageView` — the image view's ONE destruction (L3f — the
    /// swapchain migration's teardown surface; the color views and the
    /// per-image depth views are the swapchain state's own — the state's
    /// destroy order releases each before the swapchain and the images
    /// behind them). Vulkan contract (the caller's documented safety): the
    /// image is still live (the state destroys the views before the
    /// images); the device is idle; allocator null (ash parity).
    pub fn destroy_image_view(&self, image_view: types::ImageView) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `image_view` was created from this device and is
        // the caller's to destroy exactly once (the caller's documented
        // contract — the swapchain state's destroy owns it); allocator
        // null; the device is idle (the caller's manifest discipline).
        unsafe { (self.table.destroy_image_view)(self.handle, image_view, null()) };
    }

    /// `vkDeviceWaitIdle` — blocks until the device is idle (L3f — the
    /// swapchain migration's recreation drain: the manifest's rule that
    /// every destroy/recreate runs after device idle, outstanding presents
    /// drained — the present semaphores' never-removed entries stay valid).
    /// The Vulkan result rides to the caller UNMAPPED (the caller's choke
    /// point keeps the device-loss typing — no drift). Vulkan contract (the
    /// caller's documented safety): the device is this context's own and
    /// live; nothing below is destroyed concurrently (the caller's
    /// recreation ladder owns that ordering).
    pub fn device_wait_idle(&self) -> Result<(), types::Result> {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the wait touches nothing but the device's own
        // completion state; the device is this context's own and live.
        let result = unsafe { (self.table.device_wait_idle)(self.handle) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(())
    }

    /// `vkCreateShaderModule` — creates the shader module (L3g — the
    /// resources migration's module-creation surface: every pipeline
    /// builder's stage modules). The Vulkan result rides to the caller
    /// UNMAPPED (the caller's `RendererError::vk` choke point keeps the
    /// device-loss typing — no drift; the `create_pipeline_cache` shape).
    /// Vulkan contract (the caller's documented safety): `create_info`'s
    /// `p_code`/`code_size` pair describes caller-owned SPIR-V words kept
    /// alive across the call (the resources helper's owned words vec);
    /// allocation callbacks null (ash parity); the module is owned by the
    /// caller from creation and destroyed exactly once by its one owner
    /// (the pipeline builders' module vecs / local scopes).
    pub fn create_shader_module(
        &self,
        create_info: &types::ShaderModuleCreateInfo,
    ) -> Result<types::ShaderModule, types::Result> {
        let mut shader_module = types::ShaderModule::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references caller-owned locals
        // alive across the call (the code words vector outlives it);
        // allocation callbacks null; the module is the caller's own from
        // creation (the caller's documented contract).
        let result = unsafe {
            (self.table.create_shader_module)(self.handle, create_info, null(), &mut shader_module)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(shader_module)
    }

    /// `vkCreateCommandPool` — creates the command pool (L3g — the
    /// resources migration's one-shot staging machinery: the upload
    /// command pools). The Vulkan result rides to the caller UNMAPPED
    /// (the caller's choke point keeps the device-loss typing — no
    /// drift). Vulkan contract (the caller's documented safety):
    /// `create_info`'s queue family is one of the device's creation
    /// families (the context's own graphics family); allocation callbacks
    /// null; the pool is owned by the caller from creation and destroyed
    /// exactly once by its one owner (the helper's cleanup releasing the
    /// pool releases its command buffers with it).
    pub fn create_command_pool(
        &self,
        create_info: &types::CommandPoolCreateInfo,
    ) -> Result<types::CommandPool, types::Result> {
        let mut command_pool = types::CommandPool::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references a caller-owned local
        // (the queue family rides the context's own graphics family);
        // allocation callbacks null; the pool is the caller's own from
        // creation (the helper's cleanup owns the exactly-once release).
        let result = unsafe {
            (self.table.create_command_pool)(self.handle, create_info, null(), &mut command_pool)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(command_pool)
    }

    /// `vkAllocateCommandBuffers` — allocates command buffers from the
    /// pool (L3g — the resources migration's one-shot staging machinery).
    /// The registry's count rides `allocate_info`'s own
    /// `command_buffer_count` (the caller states it as the same slice's
    /// `len()` its pointer rides — the L2b standing law applied at the
    /// caller's create-info construction); the returned vector holds
    /// exactly that many handles. The Vulkan result rides to the caller
    /// UNMAPPED (the caller's choke point keeps the device-loss typing —
    /// no drift). Vulkan contract (the caller's documented safety): the
    /// pool is live and belongs to this device; the buffers are owned by
    /// the caller from allocation and die with the pool's destroy (never
    /// freed individually by this surface).
    pub fn allocate_command_buffers(
        &self,
        allocate_info: &types::CommandBufferAllocateInfo,
    ) -> Result<Vec<types::CommandBuffer>, types::Result> {
        let count = allocate_info.command_buffer_count as usize;
        // Null-seeded slots: the PFN overwrites every one on success (the
        // registry's contract — it writes all `command_buffer_count`
        // handles); on failure the Err arm drops the vector unobserved.
        let mut buffers = vec![types::CommandBuffer::null(); count];
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `allocate_info` references a caller-owned local
        // (its count IS the caller's declared allocation — the vector
        // holds exactly that many initialized slots for the call to
        // write); the device is this context's own and live.
        let result = unsafe {
            (self.table.allocate_command_buffers)(self.handle, allocate_info, buffers.as_mut_ptr())
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(buffers)
    }

    /// `vkBeginCommandBuffer` — begins recording into the command
    /// buffer (L3g — the resources migration's one-shot staging
    /// machinery: the recording's first call). The registry signature
    /// takes NO device argument (the command buffer carries the
    /// dispatch — vk.xml's own parameter list). The Vulkan result rides
    /// to the caller UNMAPPED (the caller's choke point keeps the
    /// device-loss typing — no drift). Vulkan contract (the caller's
    /// documented safety): the command buffer is freshly allocated
    /// (initial state, legal to begin) of a live pool of this device.
    pub fn begin_command_buffer(
        &self,
        command_buffer: types::CommandBuffer,
        begin_info: &types::CommandBufferBeginInfo,
    ) -> Result<(), types::Result> {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording-eligible (the
        // caller's documented contract — the freshly allocated staging
        // buffer); `begin_info` references a caller-owned local; the
        // device is this context's own and live.
        let result = unsafe { (self.table.begin_command_buffer)(command_buffer, begin_info) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(())
    }

    /// `vkEndCommandBuffer` — ends recording (L3g — the resources
    /// migration's one-shot staging machinery: the recording's last
    /// call). The registry signature takes NO device argument. The
    /// Vulkan result rides to the caller UNMAPPED (the caller's choke
    /// point keeps the device-loss typing — no drift). Vulkan contract
    /// (the caller's documented safety): the command buffer is currently
    /// recording (begun above and not yet ended/submitted).
    pub fn end_command_buffer(
        &self,
        command_buffer: types::CommandBuffer,
    ) -> Result<(), types::Result> {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording (the caller's
        // documented contract — begun above, not yet ended).
        let result = unsafe { (self.table.end_command_buffer)(command_buffer) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(())
    }

    /// `vkCreateFence` — creates the fence (L3g — the resources
    /// migration's one-shot staging machinery: the upload submission's
    /// completion proof). The Vulkan result rides to the caller UNMAPPED
    /// (the caller's choke point keeps the device-loss typing — no
    /// drift). Vulkan contract (the caller's documented safety):
    /// allocation callbacks null; the fence is owned by the caller from
    /// creation and destroyed exactly once by its one owner (the helper's
    /// cleanup after the blocking wait).
    pub fn create_fence(
        &self,
        create_info: &types::FenceCreateInfo,
    ) -> Result<types::Fence, types::Result> {
        let mut fence = types::Fence::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references a caller-owned local;
        // allocation callbacks null; the fence is the caller's own from
        // creation (the helper's cleanup owns the exactly-once release).
        let result =
            unsafe { (self.table.create_fence)(self.handle, create_info, null(), &mut fence) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(fence)
    }

    /// `vkQueueSubmit` — submits the recordings to the queue (L3g — the
    /// resources migration's one-shot staging machinery: the upload
    /// submission). The count/pointer pair is derived from the submit
    /// slice itself — the L2b standing law: `submitCount` IS the same
    /// slice's `len()` its pointer rides. The Vulkan result rides to the
    /// caller UNMAPPED (the caller's choke point keeps the device-loss
    /// typing — no drift). Vulkan contract (the caller's documented
    /// safety): `queue` is a live queue of this device (the context's own
    /// graphics queue); every command buffer in every submit was begun
    /// and ended; the optional `fence` is live (the helper's fresh staging
    /// fence).
    pub fn queue_submit(
        &self,
        queue: types::Queue,
        submits: &[types::SubmitInfo],
        fence: types::Fence,
    ) -> Result<(), types::Result> {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA — the queue's dispatch rides the queue handle);
        // `submits` is a caller-owned live slice, its length the count its
        // pointer rides (the count/pointer-pair law); `fence` is the
        // caller's fresh one (null is the registry's own "no signal" form
        // — valid, and the helper always passes its own); the device is
        // this context's own and live.
        let result = unsafe {
            (self.table.queue_submit)(queue, submits.len() as u32, submits.as_ptr(), fence)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(())
    }

    /// `vkDestroyFence` — the fence's ONE release (L3g — the resources
    /// migration's one-shot staging machinery: released after the
    /// blocking wait proves the submission complete). Vulkan contract
    /// (the caller's documented safety): the fence is no longer in use
    /// (the wait completed); allocator null (ash parity); null handles
    /// from the partial state are valid spec no-ops.
    pub fn destroy_fence(&self, fence: types::Fence) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `fence` was created from this device and the
        // caller's wait completed (the caller's documented contract);
        // allocator null.
        unsafe { (self.table.destroy_fence)(self.handle, fence, null()) };
    }

    /// `vkDestroyCommandPool` — the pool's ONE release (L3g — the
    /// resources migration's one-shot staging machinery: releasing the
    /// pool releases its single command buffer with it). Vulkan contract
    /// (the caller's documented safety): nothing references the pool's
    /// command buffers (the helper's blocking wait completed the
    /// submission); allocator null; null handles from the partial state
    /// are valid spec no-ops.
    pub fn destroy_command_pool(&self, command_pool: types::CommandPool) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_pool` was created from this device and
        // its recording is complete (the caller's documented contract —
        // the one-shot wait above); allocator null.
        unsafe { (self.table.destroy_command_pool)(self.handle, command_pool, null()) };
    }

    /// `vkFreeCommandBuffers` — frees the command buffers allocated
    /// from the pool WITHOUT destroying the pool (L3i — the staging
    /// migration's retire surface: a retired in-flight entry's command
    /// buffer is freed as its fence signals, while the pool persists
    /// for the next batch). The count/pointer pair is derived from the
    /// slice itself — the L2b standing law: `commandBufferCount` IS the
    /// same slice's `len()` its pointer rides. Vulkan contract (the
    /// caller's documented safety): every buffer in the slice was
    /// allocated from `command_pool` and is not pending (the caller's
    /// retire/destroy discipline — the fence signaled or the device
    /// idled before the free); the pool stays live for later
    /// allocations.
    pub fn free_command_buffers(
        &self,
        command_pool: types::CommandPool,
        command_buffers: &[types::CommandBuffer],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffers` is a caller-owned live
        // slice whose length is the count its pointer rides (the
        // count/pointer-pair law); every buffer was allocated from the
        // live pool and is not pending (the caller's documented
        // retire discipline); the device is this context's own and
        // live.
        unsafe {
            (self.table.free_command_buffers)(
                self.handle,
                command_pool,
                command_buffers.len() as u32,
                command_buffers.as_ptr(),
            )
        };
    }

    /// `vkCreateBuffer` — creates the buffer (L3g — the resources
    /// migration's core surface: every device-local pair and mapped
    /// buffer this module creates). The Vulkan result rides to the caller
    /// UNMAPPED (the caller's choke point keeps the device-loss typing —
    /// no drift). Vulkan contract (the caller's documented safety):
    /// `create_info` references caller-owned locals alive across the call
    /// (every count/pointer pair stated from the same slice its pointer
    /// rides — the L2b standing law); allocation callbacks null (ash
    /// parity); the buffer is owned by the caller from creation and
    /// destroyed exactly once by its one owner (the helper's finding-G
    /// cleanup or the installed state's release).
    pub fn create_buffer(
        &self,
        create_info: &types::BufferCreateInfo,
    ) -> Result<types::Buffer, types::Result> {
        let mut buffer = types::Buffer::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references caller-owned locals
        // alive across the call; allocation callbacks null; the buffer is
        // the caller's own from creation (the caller's documented
        // contract — tracked for exactly once release).
        let result =
            unsafe { (self.table.create_buffer)(self.handle, create_info, null(), &mut buffer) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(buffer)
    }

    /// `vkGetBufferMemoryRequirements` — the plain copy (L3g — the
    /// resources migration's sizing input to every memory-type pick).
    /// The registry command is void-result (`signatures.rs`'s probe pins
    /// the shape); the copy feeds the pure pick. Vulkan contract (the
    /// caller's documented safety): the buffer was created from this
    /// device and is live (the caller's helpers own it from creation).
    pub fn get_buffer_memory_requirements(
        &self,
        buffer: types::Buffer,
    ) -> types::MemoryRequirements {
        let mut requirements = types::MemoryRequirements::default();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `buffer` is this device's live one (the caller's
        // documented contract); the call writes the caller's plain copy.
        unsafe {
            (self.table.get_buffer_memory_requirements)(self.handle, buffer, &mut requirements)
        };
        requirements
    }

    /// `vkBindBufferMemory` — binds the buffer's allocation (L3g — the
    /// resources migration's pairing step: every buffer/memory pair this
    /// module creates binds exactly once). Vulkan contract (the caller's
    /// documented safety): `memory_offset` is the caller's stated offset
    /// (zero for the whole-allocation binds; the staging-tail's offset
    /// rides the combined-allocation path), the buffer has never been
    /// bound before (Vulkan allows exactly one binding), and the
    /// allocation was sized by this buffer's own requirements; allocation
    /// callbacks null (the registry takes none).
    pub fn bind_buffer_memory(
        &self,
        buffer: types::Buffer,
        memory: types::DeviceMemory,
        memory_offset: types::DeviceSize,
    ) -> Result<(), types::Result> {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the buffer/memory pair is this iteration's own
        // fresh pair (the caller's documented contract — created and
        // tracked above each, never bound before, sized by the
        // requirements pair produced); the device is this context's own
        // and live.
        let result =
            unsafe { (self.table.bind_buffer_memory)(self.handle, buffer, memory, memory_offset) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(())
    }

    /// `vkMapMemory` — maps the memory region for host access (L3g — the
    /// resources migration's mapped-buffer surface: the staging copy's
    /// window and the persistently mapped buffers). The returned pointer
    /// is the driver's host view — owned by the caller's contract (the
    /// caller unmaps before the memory dies; every caller of the
    /// resources helpers does so in its own destroy/release). The Vulkan
    /// result rides to the caller UNMAPPED (the caller's choke point
    /// keeps the device-loss typing — no drift). Vulkan contract (the
    /// caller's documented safety): `memory` is this device's live
    /// HOST_VISIBLE mapping-capable allocation, `[offset, offset + size)`
    /// lies within it, and no host access outside this mapping is in
    /// flight.
    pub fn map_memory(
        &self,
        memory: types::DeviceMemory,
        memory_offset: types::DeviceSize,
        size: types::DeviceSize,
        flags: types::MemoryMapFlags,
    ) -> Result<*mut c_void, types::Result> {
        let mut mapped: *mut c_void = null_mut();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); the caller-owned region within the allocation
        // (the caller's documented contract — the mapped-buffer helpers
        // size it from the requirements just produced); the call writes
        // the caller's pointer slot only on success.
        let result = unsafe {
            (self.table.map_memory)(self.handle, memory, memory_offset, size, flags, &mut mapped)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(mapped)
    }

    /// `vkCmdCopyBuffer` — records the buffer-to-buffer copy (L3g — the
    /// resources migration's staging copy: the throwaway pair's upload
    /// and the pooled batch's recorded copy). The count/pointer pair is
    /// derived from the region slice itself — the L2b standing law:
    /// `regionCount` IS the same slice's `len()` its pointer rides. The
    /// registry signature takes NO device argument (the command buffer
    /// carries the dispatch — vk.xml's own parameter list). Vulkan
    /// contract (the caller's documented safety): the command buffer is
    /// recording; the source and destination buffers are live with the
    /// stated extent (the caller's pair discipline — same size, both
    /// bound).
    pub fn cmd_copy_buffer(
        &self,
        command_buffer: types::CommandBuffer,
        src_buffer: types::Buffer,
        dst_buffer: types::Buffer,
        regions: &[types::BufferCopy],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording (the caller's
        // documented contract); `regions` is a caller-owned live slice,
        // its length the count its pointer rides (the count/pointer-pair
        // law); the buffers are this device's live pair with the stated
        // extent; the device is this context's own and live.
        unsafe {
            (self.table.cmd_copy_buffer)(
                command_buffer,
                src_buffer,
                dst_buffer,
                regions.len() as u32,
                regions.as_ptr(),
            )
        };
    }

    /// `vkCmdUpdateBuffer` — stages host bytes into a buffer (L3k —
    /// the textures migration's retained-path fallback: the
    /// unmappable-VRAM arm copies the texels through this command
    /// instead of a mapped write — the single-level path's whole-buffer
    /// form and the mip chain's per-level form both ride it). The data
    /// slice IS the count/pointer pair's source (the L2b standing law:
    /// `dataSize` is the same slice's `len()` its pointer rides — the
    /// registry takes the byte count + a const pointer; ash's own
    /// `&[u8]` helper form matched). Vulkan contract (the caller's
    /// documented safety): the command buffer is recording;
    /// `dst_buffer` is live and the stated `[dst_offset, dst_offset +
    /// dataSize)` range stays inside it; the data slice is
    /// caller-owned and outlives the call.
    pub fn cmd_update_buffer(
        &self,
        command_buffer: types::CommandBuffer,
        dst_buffer: types::Buffer,
        dst_offset: types::DeviceSize,
        data: &[u8],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording (the caller's
        // documented contract); the bytes lie inside the buffer's stated
        // range (the caller's documented contract); `data` is a
        // caller-owned slice alive across the call — its length is the
        // `dataSize` its pointer rides (the count/pointer-pair law).
        unsafe {
            (self.table.cmd_update_buffer)(
                command_buffer,
                dst_buffer,
                dst_offset,
                data.len() as u64,
                data.as_ptr().cast(),
            )
        };
    }

    /// `vkCmdCopyBufferToImage` — copies from a buffer into an image
    /// (L3i — the staging migration's replay-executor surface: the
    /// batch's replay log's texture copies execute through it — the
    /// single-level texture, the per-level mip chain (ONE record, one
    /// region per level), and the tiled texture's row runs). The
    /// registry signature takes NO device argument (the command buffer
    /// carries the dispatch — vk.xml's own parameter list). The region
    /// count/pointer pair rides the slice itself — the L2b standing
    /// law: `regionCount` IS the same slice's `len()` its pointer
    /// rides. Vulkan contract (the caller's documented safety): the
    /// command buffer is recording; the source buffer is live across
    /// the stated offsets (the staging pool's own backing); the
    /// destination image is live in the stated layout (the record's
    /// barrier pair establishes it); the device is this context's own
    /// and live.
    pub fn cmd_copy_buffer_to_image(
        &self,
        command_buffer: types::CommandBuffer,
        src_buffer: types::Buffer,
        dst_image: types::Image,
        dst_image_layout: types::ImageLayout,
        regions: &[types::BufferImageCopy],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording (the caller's
        // documented contract); `regions` is a caller-owned live slice,
        // its length the count its pointer rides (the count/pointer-pair
        // law); the buffer/image are live with the stated offsets and
        // layouts (the caller's documented contract); the device is
        // this context's own and live.
        unsafe {
            (self.table.cmd_copy_buffer_to_image)(
                command_buffer,
                src_buffer,
                dst_image,
                dst_image_layout,
                regions.len() as u32,
                regions.as_ptr(),
            )
        };
    }

    /// `vkCmdCopyImageToBuffer` — copies from an image into a buffer
    /// (L3l — the frame migration's bounded capture readback: the whole
    /// acquired swapchain image copied into the mapped destination —
    /// the transpose ride of `cmd_copy_buffer_to_image`). The count
    /// rides the region slice's own `len()` — the L2b standing law. The
    /// registry signature takes NO device argument. Vulkan contract (the
    /// caller's documented safety): the command buffer is recording;
    /// the image/buffer are live of this device (the caller's states);
    /// the stated layout matches the image's current layout (the
    /// caller's barrier discipline — TRANSFER_SRC here); each region's
    /// offsets/sizes lie within the image and the buffer (the caller's
    /// record discipline — the sizing is the destination formation's).
    pub fn cmd_copy_image_to_buffer(
        &self,
        command_buffer: types::CommandBuffer,
        src_image: types::Image,
        src_image_layout: types::ImageLayout,
        dst_buffer: types::Buffer,
        regions: &[types::BufferImageCopy],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording (the caller's
        // documented contract); `regions` is a caller-owned live slice,
        // its length the count its pointer rides (the count/pointer-pair
        // law); the image/buffer are live with the stated layout (the
        // caller's record + barrier discipline); the device is this
        // context's own and live.
        unsafe {
            (self.table.cmd_copy_image_to_buffer)(
                command_buffer,
                src_image,
                src_image_layout,
                dst_buffer,
                regions.len() as u32,
                regions.as_ptr(),
            )
        };
    }

    /// `vkCmdPipelineBarrier` — the execution/memory dependency
    /// barrier of a recording (L3i — the staging migration's
    /// replay-executor surface: the replay log's barrier pairs execute
    /// through it — the coherent host-write visibility dependency and
    /// the image layout transitions, byte-identical to the per-object
    /// sequence's own). The registry signature takes NO device
    /// argument (the command buffer carries the dispatch). The THREE
    /// count/pointer pairs each ride their own slice — the L2b
    /// standing law (each count IS the same slice's `len()` its
    /// pointer rides); an empty slice rides its zero count (the
    /// registry's documented form — the pointer is unread). Vulkan
    /// contract (the caller's documented safety): the command buffer is
    /// recording; the barriers reference live objects of this device
    /// (the caller's record discipline); the stage masks and dependency
    /// flags are the caller's recorded values.
    // The registry's OWN parameter list (vkCmdPipelineBarrier's vk.xml
    // signature — the PFN alias in types.rs carries the identical
    // shape; the transcription's 1:1 law). Splitting the three barrier
    // groups would obscure the registry's shape for the lint's count.
    #[allow(clippy::too_many_arguments)]
    pub fn cmd_pipeline_barrier(
        &self,
        command_buffer: types::CommandBuffer,
        src_stage_mask: types::PipelineStageFlags,
        dst_stage_mask: types::PipelineStageFlags,
        dependency_flags: types::DependencyFlags,
        memory_barriers: &[types::MemoryBarrier],
        buffer_memory_barriers: &[types::BufferMemoryBarrier],
        image_memory_barriers: &[types::ImageMemoryBarrier],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording (the caller's
        // documented contract); each of the three barrier slices is a
        // caller-owned live slice whose length IS its own pointer's
        // count (the count/pointer-pair law ×3); the barriers reference
        // live objects of this device (the caller's record discipline);
        // the device is this context's own and live.
        unsafe {
            (self.table.cmd_pipeline_barrier)(
                command_buffer,
                src_stage_mask,
                dst_stage_mask,
                dependency_flags,
                memory_barriers.len() as u32,
                memory_barriers.as_ptr(),
                buffer_memory_barriers.len() as u32,
                buffer_memory_barriers.as_ptr(),
                image_memory_barriers.len() as u32,
                image_memory_barriers.as_ptr(),
            )
        };
    }

    /// `vkCreateSemaphore` — creates the binary semaphore (L3l — the
    /// frame migration's acquisition/presentation sync objects: the
    /// per-slot acquire semaphores and the per-image present-wait table).
    /// The create-info's flags are the caller's stated state
    /// (`SIGNALED` for the slot fences' sibling shape — the frame build's
    /// own create-infos are manual, the L2b law); the Vulkan result rides
    /// to the caller UNMAPPED (the caller's choke point keeps the
    /// device-loss typing — no drift). Vulkan contract (the caller's
    /// documented safety): allocation callbacks null; the semaphore is
    /// owned by the caller from creation and destroyed exactly once by
    /// its one owner (the frame state's destroy ladder).
    pub fn create_semaphore(
        &self,
        create_info: &types::SemaphoreCreateInfo,
    ) -> Result<types::Semaphore, types::Result> {
        let mut semaphore = types::Semaphore::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references a caller-owned local;
        // allocation callbacks null; the semaphore is the caller's own
        // from creation.
        let result = unsafe {
            (self.table.create_semaphore)(self.handle, create_info, null(), &mut semaphore)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(semaphore)
    }

    /// `vkDestroySemaphore` — the semaphore's ONE destruction (L3l — the
    /// frame state's teardown ladder and the failed-acquisition
    /// replacement arm's stale-handle retirement; allocation callbacks
    /// null). Vulkan contract (the caller's documented safety): the
    /// semaphore was created by this device and no pending submission or
    /// present wait references it (the caller's drain discipline).
    pub fn destroy_semaphore(&self, semaphore: types::Semaphore) {
        // SAFETY: the device is this context's own and live (the caller
        // owns the exactly-once discipline); allocation callbacks null;
        // the semaphore is the caller's own released handle.
        unsafe { (self.table.destroy_semaphore)(self.handle, semaphore, null()) };
    }

    /// `vkResetFences` — resets the fences to unsignaled (L3l — the frame
    /// path's commit-step reset and the failed-acquisition arms' fence
    /// state repair). The count rides the fence slice's own `len()` —
    /// the L2b standing law (each count IS the same slice's `len()` its
    /// pointer rides); an empty slice rides its zero count. The Vulkan
    /// result rides UNMAPPED (the caller's choke point). Vulkan contract
    /// (the caller's documented safety): every fence is a live fence of
    /// this device and no wait references its current state.
    pub fn reset_fences(&self, fences: &[types::Fence]) -> Result<(), types::Result> {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `fences` is a caller-owned live slice whose
        // length is its pointer's count (the count/pointer-pair law);
        // the device is this context's own and live.
        let result =
            unsafe { (self.table.reset_fences)(self.handle, fences.len() as u32, fences.as_ptr()) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(())
    }

    /// `vkCreateQueryPool` — creates the query pool (L3l — the frame
    /// state's timestamp pool: the GPU-render-time measurement's storage,
    /// one slot-pair per frame slot). The create-info carries the
    /// registry's stated `query_type`/`query_count` (the frame build
    /// states both from its own slot arithmetic — the L2b law). The Vulkan
    /// result rides UNMAPPED (the caller's choke point). Vulkan contract
    /// (the caller's documented safety): allocation callbacks null; the
    /// pool is owned by the caller from creation and destroyed exactly
    /// once by its one owner (the frame state's destroy ladder).
    pub fn create_query_pool(
        &self,
        create_info: &types::QueryPoolCreateInfo,
    ) -> Result<types::QueryPool, types::Result> {
        let mut query_pool = types::QueryPool::null();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `create_info` references a caller-owned local;
        // allocation callbacks null; the pool is the caller's own from
        // creation.
        let result = unsafe {
            (self.table.create_query_pool)(self.handle, create_info, null(), &mut query_pool)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(query_pool)
    }

    /// `vkDestroyQueryPool` — the query pool's ONE destruction (L3l — the
    /// frame state's teardown ladder; allocation callbacks null). Vulkan
    /// contract (the caller's documented safety): the pool was created by
    /// this device and every query it holds resolved (the caller's
    /// timestamps_written gate).
    pub fn destroy_query_pool(&self, query_pool: types::QueryPool) {
        // SAFETY: the device is this context's own and live (the caller
        // owns the exactly-once discipline); allocation callbacks null;
        // the pool is the caller's own released handle.
        unsafe { (self.table.destroy_query_pool)(self.handle, query_pool, null()) };
    }

    /// `vkGetQueryPoolResults` — reads the query results (L3l — the frame
    /// state's before-presentation timestamp read). The count, data size,
    /// and stride are DERIVED from the typed result slice: `queryCount`
    /// IS the slice's `len()`, `dataSize` the slice's byte length, and
    /// `stride` the u64 element size — the count/pointer-pair law applied
    /// at the caller's typed buffer (the L2b law on the slice itself; the
    /// TYPE_64 flag obligates the 64-bit form). The Vulkan result rides
    /// UNMAPPED (the caller's choke point types a failed read as the
    /// environment-diagnostics record). Vulkan contract (the caller's
    /// documented safety): every queried query range was written by a
    /// completed submission (the caller's wait/resolve discipline —
    /// finding E's never-block-read-unwritten-queries policy) and the
    /// slice outlives the call.
    pub fn get_query_pool_results(
        &self,
        query_pool: types::QueryPool,
        first_query: u32,
        data: &mut [u64],
        flags: types::QueryResultFlags,
    ) -> Result<(), types::Result> {
        let element_size = size_of::<u64>();
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `data` is a caller-owned live buffer — the
        // count IS its length and the byte span its whole allocation
        // (the stride is the element size under the TYPE_64 form); the
        // queries referenced were written and resolved (the caller's
        // discipline); the device is this context's own and live.
        let result = unsafe {
            (self.table.get_query_pool_results)(
                self.handle,
                query_pool,
                first_query,
                data.len() as u32,
                // The byte span IS the slice's own allocation (the
                // clippy-endorsed form of `len * element_size` —
                // identical value; TYPE_64's 64-bit element contract
                // keeps the stride the element size).
                core::mem::size_of_val(data),
                data.as_mut_ptr().cast(),
                element_size as types::DeviceSize,
                flags,
            )
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(())
    }

    /// `vkResetCommandBuffer` — resets a command buffer to its initial
    /// state (L3l — the failed-acquisition disposition's best-effort
    /// reset of a possibly-recorded slot buffer; the registry signature
    /// takes NO device argument — the command buffer carries the
    /// dispatch). The Vulkan result rides UNMAPPED (the caller
    /// deliberately discards it — a failed reset surfaces at the next
    /// frame's begin as a typed error, fail-visible). Vulkan contract
    /// (the caller's documented safety): the buffer belongs to a live
    /// pool of this device and its prior submission completed (the
    /// caller's fence-wait proof).
    pub fn reset_command_buffer(
        &self,
        command_buffer: types::CommandBuffer,
        flags: types::CommandBufferResetFlags,
    ) -> Result<(), types::Result> {
        // SAFETY: the command buffer is the caller's own (the recorded
        // pool's); the flags are the caller's reset posture; the buffer
        // is not pending (the caller's discipline).
        let result = unsafe { (self.table.reset_command_buffer)(command_buffer, flags) };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(())
    }

    /// `vkCmdResetQueryPool` — resets a query range (L3l — the frame
    /// recording's per-slot timestamp-pair reset before the write). The
    /// registry signature takes NO device argument. Vulkan contract (the
    /// caller's documented safety): the command buffer is recording; the
    /// range lies inside the live pool's `queryCount` (the caller's
    /// slot arithmetic).
    pub fn cmd_reset_query_pool(
        &self,
        command_buffer: types::CommandBuffer,
        query_pool: types::QueryPool,
        first_query: u32,
        query_count: u32,
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording (the caller's
        // documented contract); `query_pool` is live of this device and
        // `[first_query, first_query + query_count)` lies within it.
        unsafe {
            (self.table.cmd_reset_query_pool)(command_buffer, query_pool, first_query, query_count)
        };
    }

    /// `vkCmdWriteTimestamp` — writes the GPU timestamp at a pipeline
    /// stage (L3l — the frame recording's per-slot begin/end pair,
    /// correct's finding E's measurement points). The registry signature
    /// takes NO device argument. Vulkan contract (the caller's documented
    /// safety): the command buffer is recording; the stage is reached by
    /// the recorded pass; the query lies inside the live pool's
    /// `queryCount`.
    pub fn cmd_write_timestamp(
        &self,
        command_buffer: types::CommandBuffer,
        pipeline_stage: types::PipelineStageFlags,
        query_pool: types::QueryPool,
        query: u32,
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording; `query_pool` is
        // live of this device and `query` lies within its `queryCount`.
        unsafe {
            (self.table.cmd_write_timestamp)(command_buffer, pipeline_stage, query_pool, query)
        };
    }

    /// `vkCmdBeginRenderPass` — begins the inline-subpass render pass
    /// (L3l — the frame recording's main pass). The begin-info's
    /// `clear_value_count`/`p_clear_values` pair is the caller's
    /// create-info discipline (the L2b law stated at the caller's
    /// construction — the count IS the same array's `len()` its pointer
    /// rides). The registry signature takes NO device argument. Vulkan
    /// contract (the caller's documented safety): the command buffer is
    /// recording and newly begun; the render pass/framebuffer are live of
    /// this device (the caller's states); the clear values match the
    /// attachments' formats/layout.
    pub fn cmd_begin_render_pass(
        &self,
        command_buffer: types::CommandBuffer,
        render_pass_begin: &types::RenderPassBeginInfo,
        contents: types::SubpassContents,
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording;
        // `render_pass_begin` references caller-owned locals alive for
        // the call (its count/pointer pair stated at construction).
        unsafe { (self.table.cmd_begin_render_pass)(command_buffer, render_pass_begin, contents) };
    }

    /// `vkEndRenderPass` — ends the current render pass (L3l — the frame
    /// recording's main-pass close). The registry signature takes NO
    /// device argument. Vulkan contract (the caller's documented safety):
    /// the command buffer is recording with an inline subpass content
    /// state begun above.
    pub fn cmd_end_render_pass(&self, command_buffer: types::CommandBuffer) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `command_buffer` is recording with an open
        // inline render pass.
        unsafe { (self.table.cmd_end_render_pass)(command_buffer) };
    }

    /// `vkCmdSetViewport` — sets the viewports (L3l — the frame
    /// recording's per-slot viewport pair and the foreground's depth-
    /// window override). The count rides the viewport slice's own
    /// `len()` — the L2b standing law (the count IS the same slice's
    /// `len()` its pointer rides). The registry signature takes NO
    /// device argument. Vulkan contract (the caller's documented safety):
    /// the command buffer is recording; `firstViewport + count` lies
    /// within the bound pipeline's viewport range.
    pub fn cmd_set_viewport(
        &self,
        command_buffer: types::CommandBuffer,
        first_viewport: u32,
        viewports: &[types::Viewport],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `viewports` is a caller-owned live slice whose
        // length is its pointer's count (the count/pointer-pair law);
        // `command_buffer` is recording.
        unsafe {
            (self.table.cmd_set_viewport)(
                command_buffer,
                first_viewport,
                viewports.len() as u32,
                viewports.as_ptr(),
            )
        };
    }

    /// `vkCmdSetScissor` — sets the scissors (L3l — the frame recording's
    /// per-slot scissor). The count rides the scissor slice's own
    /// `len()` — the L2b standing law. The registry signature takes NO
    /// device argument. Vulkan contract (the caller's documented safety):
    /// the command buffer is recording; `firstScissor + count` lies
    /// within the bound pipeline's scissor range.
    pub fn cmd_set_scissor(
        &self,
        command_buffer: types::CommandBuffer,
        first_scissor: u32,
        scissors: &[types::Rect2D],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `scissors` is a caller-owned live slice whose
        // length is its pointer's count (the count/pointer-pair law);
        // `command_buffer` is recording.
        unsafe {
            (self.table.cmd_set_scissor)(
                command_buffer,
                first_scissor,
                scissors.len() as u32,
                scissors.as_ptr(),
            )
        };
    }

    /// `vkCmdPushConstants` — pushes the constants into the bound layout's
    /// range (L3l — the frame recording's per-pass camera push). The
    /// `size` rides the values slice's own `len()` — the L2b standing law
    /// (the byte slice IS the count/pointer pair's source — the
    /// `cmd_update_buffer` form; the caller's pod bytes are the slice).
    /// The registry signature takes NO device argument. Vulkan contract
    /// (the caller's documented safety): the command buffer is recording
    /// with the layout bound; `[offset, offset + size)` lies within the
    /// staged range and the values are fully initialized.
    pub fn cmd_push_constants(
        &self,
        command_buffer: types::CommandBuffer,
        layout: types::PipelineLayout,
        stage_flags: types::ShaderStageFlags,
        offset: u32,
        values: &[u8],
    ) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `values` is a caller-owned live byte slice —
        // its length IS the registry's `size` (the count/pointer-pair
        // law); `layout` is live of this device and bound with `stage_flags`
        // in scope; `command_buffer` is recording.
        unsafe {
            (self.table.cmd_push_constants)(
                command_buffer,
                layout,
                stage_flags,
                offset,
                values.len() as u32,
                values.as_ptr().cast(),
            )
        };
    }

    /// `vkDestroyPipelineCache` — the pipeline cache's ONE destruction
    /// (L3h: the teardown manifest's rung — retired its ash-veneer ride;
    /// `destroy_device`'s manifest sibling. The cache is a device object,
    /// released BEFORE the device, after every pipeline state that used
    /// it — the manifest's order; allocation callbacks null, the renderer's
    /// standing choice).
    pub fn destroy_pipeline_cache(&self, pipeline_cache: types::PipelineCache) {
        // SAFETY: the device is this context's own and live (the caller
        // owns the exactly-once discipline); allocation callbacks null;
        // every pipeline state that used the cache was already destroyed
        // (the manifest's order — the Renderer's drop ladder precedes
        // teardown).
        unsafe { (self.table.destroy_pipeline_cache)(self.handle, pipeline_cache, null()) };
    }

    /// `vkDestroyDevice` — the ONE device destruction (NO Drop on this
    /// wrapper — ash's exact posture; the pipeline-cache ladder rung AND
    /// the teardown manifest are its callers — each path exactly once,
    /// the two rungs mutually exclusive by construction).
    pub fn destroy_device(&self) {
        // SAFETY: the device is this context's own and live (the caller
        // owns the exactly-once discipline); allocation callbacks null;
        // every object the device created is already destroyed (the
        // manifest's order) — after this call the handle and every pointer
        // loaded through it are dead.
        unsafe { (self.table.destroy_device)(self.handle, null()) };
    }
}

// ---------------------------------------------------------------------------
// The extension loaders (design §5)
// ---------------------------------------------------------------------------

/// The VK_KHR_surface loader (design §5) — the parent instance handle +
/// the surface table. Constructed AFTER the window surface exists: every
/// surface extension depends on VK_KHR_surface, so a live surface implies
/// the extension implies all five pointers — the fail-closed load is a
/// true backstop, never a refusal path in practice.
pub(crate) struct SurfaceLoader {
    /// The parent instance handle — the surface commands' first argument
    /// (the registry's own dispatch handle).
    instance: types::Instance,
    table: SurfaceTable,
}

impl SurfaceLoader {
    /// Constructs from our [`Instance`] (the parent handle + the instance
    /// proc chain). Fail-closed: a missing KHR_surface entry refuses typed,
    /// naming the command (the five commands are the renderer's surface
    /// path's own requirement).
    pub fn new(instance: &Instance) -> Result<Self, RendererError> {
        let table = SurfaceTable::load(&mut gipa_resolver(instance.gipa, instance.handle))?;
        Ok(Self {
            instance: instance.handle,
            table,
        })
    }

    /// `vkDestroySurfaceKHR` — the surface's ONE destruction (the
    /// partial-init ladders and the teardown manifest; the surface is an
    /// instance child destroyed before `destroy_instance` on every path —
    /// the manifest's Lifetime invariant).
    pub fn destroy_surface(&self, surface: types::SurfaceKHR) {
        // SAFETY: the live instance + the surface this context's SDL call
        // created (valid until this call — the caller owns the
        // exactly-once discipline); allocation callbacks null.
        unsafe { (self.table.destroy_surface_khr)(self.instance, surface, null()) };
    }

    /// `vkGetPhysicalDeviceSurfaceSupportKHR` — the candidacy scan's
    /// per-family query.
    pub fn get_physical_device_surface_support(
        &self,
        physical_device: types::PhysicalDevice,
        queue_family_index: u32,
        surface: types::SurfaceKHR,
    ) -> Result<bool, types::Result> {
        let mut supported: types::Bool32 = 0;
        // SAFETY: the live instance's table command; `physical_device` is
        // this instance's enumerated device; `surface` is this context's
        // live surface; the call writes the caller's Bool32 slot.
        let result = unsafe {
            (self.table.get_physical_device_surface_support_khr)(
                physical_device,
                queue_family_index,
                surface,
                &mut supported,
            )
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(supported != 0)
    }

    /// `vkGetPhysicalDeviceSurfaceFormatsKHR` — the offering list (the
    /// contract ladder's input).
    pub fn get_physical_device_surface_formats(
        &self,
        physical_device: types::PhysicalDevice,
        surface: types::SurfaceKHR,
    ) -> Result<Vec<types::SurfaceFormatKHR>, types::Result> {
        let f = self.table.get_physical_device_surface_formats_khr;
        // SAFETY: the live instance's table command; the handles are this
        // context's own live ones; the two-call protocol; the fill writes
        // caller-owned storage.
        enumerate(types::SurfaceFormatKHR::default(), |count, data| {
            // SAFETY: as above — the per-call contract.
            unsafe { f(physical_device, surface, count, data) }
        })
    }

    /// `vkGetPhysicalDeviceSurfacePresentModesKHR` — the presentation-mode
    /// preference list (the creation cluster's documented degradation: a
    /// failure degrades to the empty list — the `unwrap_or_default` arm
    /// stays the caller's).
    pub fn get_physical_device_surface_present_modes(
        &self,
        physical_device: types::PhysicalDevice,
        surface: types::SurfaceKHR,
    ) -> Result<Vec<types::PresentModeKHR>, types::Result> {
        let f = self.table.get_physical_device_surface_present_modes_khr;
        // SAFETY: as `get_physical_device_surface_formats` — the same
        // handles, the same two-call protocol.
        enumerate(types::PresentModeKHR::default(), |count, data| {
            // SAFETY: as above — the per-call contract.
            unsafe { f(physical_device, surface, count, data) }
        })
    }

    /// `vkGetPhysicalDeviceSurfaceCapabilitiesKHR` — the capabilities copy
    /// (L3f — the swapchain migration's two probes: the creation build's
    /// extent/usage/composite-alpha inputs and the frame path's
    /// availability probe). The plain copy feeds the pure clamping/
    /// availability policy; the failure is typed at the caller's map.
    /// Vulkan contract (the caller's documented safety): the handles are
    /// this context's own live ones (the manifest's Lifetime invariant).
    pub fn get_physical_device_surface_capabilities(
        &self,
        physical_device: types::PhysicalDevice,
        surface: types::SurfaceKHR,
    ) -> Result<types::SurfaceCapabilitiesKHR, types::Result> {
        let mut capabilities = types::SurfaceCapabilitiesKHR::default();
        // SAFETY: the live instance's table command (loaded through the
        // instance's GIPA); `physical_device` is this instance's
        // enumerated device; `surface` is this context's live surface; the
        // call writes the caller's plain copy.
        let result = unsafe {
            (self.table.get_physical_device_surface_capabilities_khr)(
                physical_device,
                surface,
                &mut capabilities,
            )
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(capabilities)
    }
}

/// The VK_EXT_debug_utils loader (design §5) — the parent instance handle +
/// the messenger table. Constructed UNCONDITIONALLY (the optional-
/// capability law — tables.rs): when the extension is off, the entries are
/// guarded panic trampolines and every call site guards on
/// `validation_active` / `messenger != null` exactly as the ash-era
/// loaders' trampolines were unreachable under the same guards.
pub(crate) struct DebugUtilsLoader {
    instance: types::Instance,
    table: DebugUtilsTable,
}

impl DebugUtilsLoader {
    /// Constructs from our [`Instance`] (the parent handle + the instance
    /// proc chain). Infallible by law (the optional-capability rule).
    pub fn new(instance: &Instance) -> Self {
        let table = DebugUtilsTable::load(&mut gipa_resolver(instance.gipa, instance.handle));
        Self {
            instance: instance.handle,
            table,
        }
    }

    /// `vkCreateDebugUtilsMessengerEXT` — the validation messenger. Called
    /// ONLY when `validation_active` (the instance was created with
    /// VK_EXT_debug_utils enabled — the extension is on, the entry loaded);
    /// the caller guards exactly as the ash-era code did.
    pub fn create_debug_utils_messenger(
        &self,
        create_info: &types::DebugUtilsMessengerCreateInfoEXT,
    ) -> Result<types::DebugUtilsMessengerEXT, types::Result> {
        let mut messenger = types::DebugUtilsMessengerEXT::null();
        // SAFETY: the live instance's table command (the guard makes the
        // trampoline unreachable — validation_active implies the extension
        // is enabled); `create_info` references a caller-owned local; the
        // callback pointer is a static `extern "system"` fn matching the
        // transcribed PFN (the compiler checked the signature at the `Some`
        // coercion); allocation callbacks null; the messenger is an
        // instance child destroyed before the instance on every path.
        let result = unsafe {
            (self.table.create_debug_utils_messenger_ext)(
                self.instance,
                create_info,
                null(),
                &mut messenger,
            )
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(messenger)
    }

    /// `vkDestroyDebugUtilsMessengerEXT` — the messenger's ONE destruction.
    /// Called ONLY when the messenger handle is non-null (the caller's
    /// guard — the trampoline unreachable).
    pub fn destroy_debug_utils_messenger(&self, messenger: types::DebugUtilsMessengerEXT) {
        // SAFETY: the live instance + the messenger this loader created
        // (the caller's non-null guard); allocation callbacks null; the
        // messenger is destroyed before the instance on every path (the
        // manifest's destruction ladder).
        unsafe { (self.table.destroy_debug_utils_messenger_ext)(self.instance, messenger, null()) };
    }
}

/// The VK_KHR_swapchain loader (design §5 — LANDED at L3f, the swapchain
/// migration) — the DEVICE handle + the swapchain table (all five commands
/// are device-level; ash's `khr::swapchain::Device` rides its methods on
/// the device handle the same way — `self.handle` at each call site,
/// verified at source). Constructed at the context's creation cluster from
/// the (instance, device) pair, resolving the table through the instance's
/// `vkGetDeviceProcAddr` — ash's exact device-level fetch path for its
/// generated extension loaders (its `Device::new` rides
/// `instance.get_device_proc_addr`; verified at source). Fail-closed: a
/// missing KHR_swapchain entry refuses typed, naming the command — VK_KHR_
/// swapchain is enabled unconditionally by the device extension plan, so a
/// served surface implies all five pointers.
pub(crate) struct SwapchainLoader {
    /// The device handle — the first argument of every command (the
    /// registry's own dispatch handle; the queue rides as an argument of
    /// `queue_present` per design §1 — queues carry no receiver methods).
    device: types::Device,
    table: SwapchainTable,
}

impl SwapchainLoader {
    /// Constructs from our [`Instance`] (the GDPA path — the
    /// instance-level `vkGetDeviceProcAddr` resolution chain) + our
    /// [`Device`] (the dispatch handle). Fail-closed: a missing
    /// KHR_swapchain entry refuses with the typed refusal naming the
    /// command (design §3).
    pub fn new(instance: &Instance, device: &Device) -> Result<Self, RendererError> {
        let device_handle = device.handle();
        let table = SwapchainTable::load(&mut |name| {
            // The instance's gdpa seam resolves device-level names against
            // `device_handle` — the same fetch ash's generated extension
            // loader rides (its `Device::new`); a missing entry surfaces as
            // None and the table load refuses.
            NonNull::new(instance.get_device_proc_addr(device_handle, name))
        })?;
        Ok(Self {
            device: device_handle,
            table,
        })
    }

    /// `vkCreateSwapchainKHR` — creates the swapchain (L3f — the swapchain
    /// migration's creation path: the state owns it from installation and
    /// releases it exactly once in its destroy — the creation's `old_swapchain`
    /// field retires the previous chain through the documented linkage).
    /// The Vulkan result rides to the caller UNMAPPED (the caller's choke
    /// point keeps the device-loss typing — no drift; the
    /// `create_pipeline_cache` shape). Vulkan contract (the caller's
    /// documented safety): `create_info` references caller-owned locals
    /// alive across the call (every count stated from the same slice its
    /// pointer rides — the L2b standing law); allocation callbacks null
    /// (ash parity).
    pub fn create_swapchain(
        &self,
        create_info: &types::SwapchainCreateInfoKHR,
    ) -> Result<types::SwapchainKHR, types::Result> {
        let mut swapchain = types::SwapchainKHR::null();
        // SAFETY: the live device's table command (loaded through the
        // instance's GDPA); `create_info` and its pNext chain reference
        // caller-owned locals alive across the call; allocation callbacks
        // null; the swapchain is the caller's own from installation (the
        // recreation linkage's `old_swapchain` is the caller's live handle
        // or null — both legal, the fn body's documented contract).
        let result = unsafe {
            (self.table.create_swapchain_khr)(self.device, create_info, null(), &mut swapchain)
        };
        if result != types::Result::SUCCESS {
            return Err(result);
        }
        Ok(swapchain)
    }

    /// `vkGetSwapchainImagesKHR` — the swapchain's raw images (the handles
    /// only — the images' lifetime is the swapchain's own; the caller keeps
    /// handles for framebuffer/capture reads, never destroying them). The
    /// two-call protocol rides the shared [`enumerate`] helper — ash's
    /// `read_into_uninitialized_vector` contract's observable shape (the
    /// count/fill pair repeats on INCOMPLETE; the written count truncates
    /// the buffer on SUCCESS — a seeded null never escapes as a phantom
    /// entry; handles are Copy, so the defaulted seed is value-equivalent
    /// to the uninitialized seed read-after-write).
    pub fn get_swapchain_images(
        &self,
        swapchain: types::SwapchainKHR,
    ) -> Result<Vec<types::Image>, types::Result> {
        let f = self.table.get_swapchain_images_khr;
        let device = self.device;
        // SAFETY: the live device's table command (loaded through the
        // instance's GDPA); `device`/`swapchain` are this device's own
        // live handles (the caller's contract — the state owns the
        // swapchain from installation); the two-call protocol; the fill
        // writes caller-owned storage.
        enumerate(types::Image::null(), |count, data| {
            // SAFETY: as above — the per-call contract.
            unsafe { f(device, swapchain, count, data) }
        })
    }

    /// `vkAcquireNextImageKHR` — acquires the next image (L3f — the frame
    /// path's acquire). On success returns the image index and whether the
    /// swapchain is suboptimal — ash's exact result mapping (SUCCESS →
    /// (index, false); SUBOPTIMAL_KHR → (index, true) — the image is
    /// valid, the surface configuration differs from the request); any
    /// other code rides the error arm UNMAPPED (OUT_OF_DATE — no image,
    /// the semaphore untouched; TIMEOUT — the caller's typed message;
    /// DEVICE_LOST — the loss classification): verified against ash
    /// 0.38's `khr::swapchain::Device::acquire_next_image` (its match arms
    /// are the registry's own result codes, not an out-of-band flag).
    /// Vulkan contract (the caller's documented safety): `swapchain` and
    /// `semaphore` are live handles of this device (the acquire semaphore
    /// unsignaled at the call); `fence` null means no signal (the caller's
    /// slot discipline); the registry takes no allocator.
    pub fn acquire_next_image(
        &self,
        swapchain: types::SwapchainKHR,
        timeout: u64,
        semaphore: types::Semaphore,
        fence: types::Fence,
    ) -> Result<(u32, bool), types::Result> {
        let mut image_index = 0u32;
        // SAFETY: the live device's table command (loaded through the
        // instance's GDPA); `swapchain`/`semaphore` are the caller's live
        // handles (the caller's documented contract); the index slot is a
        // caller local read only on the SUCCESS/SUBOPTIMAL arms (the
        // zero seed is value-equivalent to ash's MaybeUninit seed for
        // read-after-write).
        let result = unsafe {
            (self.table.acquire_next_image_khr)(
                self.device,
                swapchain,
                timeout,
                semaphore,
                fence,
                &mut image_index,
            )
        };
        match result {
            types::Result::SUCCESS => Ok((image_index, false)),
            types::Result::SUBOPTIMAL_KHR => Ok((image_index, true)),
            _ => Err(result),
        }
    }

    /// `vkQueuePresentKHR` — submits the presentation to the queue (L3f —
    /// the frame path's present; the queue rides as an argument per design
    /// §1 — queues carry no receiver methods). On success returns whether
    /// the swapchain is suboptimal — ash's exact result mapping (SUCCESS →
    /// false; SUBOPTIMAL_KHR → true; any other code rides the error arm
    /// UNMAPPED — OUT_OF_DATE: the presentation is gone; the SURFACE_LOST
    /// family: the hard-failure arms), verified against ash 0.38's
    /// `khr::swapchain::Device::queue_present`. Vulkan contract (the
    /// caller's documented safety): `queue` is the device's presentation
    /// queue (the context's graphics queue); `present_info` references
    /// caller-owned locals alive across the call (every count stated from
    /// the same slice its pointer rides — the L2b count/pointer-pair law);
    /// `p_results` is null (no per-swapchain result demanded — ash
    /// parity); the registry takes no allocator.
    pub fn queue_present(
        &self,
        queue: types::Queue,
        present_info: &types::PresentInfoKHR,
    ) -> Result<bool, types::Result> {
        // SAFETY: the live device's table command (loaded through the
        // instance's GDPA); `queue` is this device's live queue (the
        // caller's contract — the context's graphics queue); `present_info`
        // references caller-owned locals alive across the call.
        let result = unsafe { (self.table.queue_present_khr)(queue, present_info) };
        match result {
            types::Result::SUCCESS => Ok(false),
            types::Result::SUBOPTIMAL_KHR => Ok(true),
            _ => Err(result),
        }
    }

    /// `vkDestroySwapchainKHR` — the swapchain's ONE destruction (L3f —
    /// the swapchain state's destroy is its one owner; the raw swapchain
    /// images die with the chain — only the caller's handle slots are
    /// dropped, the field's own doc's contract). The retirement linkage is
    /// the creation's `old_swapchain` field (the caller's contract — the
    /// state passes the retiring handle there); this destroy releases the
    /// chain the handles belong to. Allocation callbacks null (ash parity).
    pub fn destroy_swapchain(&self, swapchain: types::SwapchainKHR) {
        // SAFETY: the live device's table command (loaded through the
        // instance's GDPA); `swapchain` was created from this device and
        // is the caller's to destroy exactly once (the caller's documented
        // contract — the swapchain state's destroy owns it); allocation
        // callbacks null; the caller's manifest ladder idled the device
        // first.
        unsafe { (self.table.destroy_swapchain_khr)(self.device, swapchain, null()) };
    }
}

#[cfg(test)]
mod tests {
    use super::enumerate;
    use crate::vulkan::ffi::types;

    /// A scripted two-call driver: the count query (null data pointer)
    /// reports the next queued count; the fill call (non-null pointer)
    /// writes `written` values, updates the count param to `written`,
    /// and returns the queued result.
    struct ScriptedDriver {
        count_query_result: types::Result,
        counts: Vec<u32>,
        fill_results: Vec<types::Result>,
        /// PER-FILL written counts — each fill writes at most ITS OWN
        /// advertised count (the enumerate helper's allocation), the
        /// registry's own contract (the review's finding: a first fill
        /// writing more than the count-query's answer overflows the
        /// helper's buffer — a driver doing that is spec-violating, and
        /// the test must not model a violating driver to prove the
        /// retry).
        writtens: Vec<u32>,
        fill_calls: usize,
    }

    impl ScriptedDriver {
        fn call(&mut self, count: *mut u32, data: *mut u64) -> types::Result {
            if data.is_null() {
                // SAFETY: the count query's out-pointer is the wrapper's
                // own local (the two-call protocol's first arm).
                unsafe { *count = self.counts[0] };
                self.counts.remove(0);
                self.count_query_result
            } else {
                self.fill_calls += 1;
                let written = self.writtens.remove(0);
                for i in 0..written as usize {
                    // SAFETY: the fill's data pointer is the vector the
                    // enumerate helper allocated at the queued count; the
                    // per-fill written count stays within it by
                    // construction (this driver's own script).
                    unsafe { *data.add(i) = (i + 1) as u64 };
                }
                // SAFETY: as the count arm — the fill updates the count.
                unsafe { *count = written };
                self.fill_results.remove(0)
            }
        }
    }

    /// ash's retry law: an INCOMPLETE fill (the count grew between the
    /// two calls) repeats the count/fill pair — never surfaces INCOMPLETE
    /// to the caller, never reads the stale buffer.
    #[test]
    fn enumeration_retries_until_the_driver_completes() {
        let mut driver = ScriptedDriver {
            count_query_result: types::Result::SUCCESS,
            counts: vec![2, 3],
            fill_results: vec![types::Result::INCOMPLETE, types::Result::SUCCESS],
            writtens: vec![2, 3],
            fill_calls: 0,
        };
        let items = enumerate(0u64, |count, data| driver.call(count, data))
            .expect("the retried enumeration completes");
        assert_eq!(items, vec![1, 2, 3], "the fresh count's fill is returned");
        assert_eq!(driver.fill_calls, 2, "the INCOMPLETE fill retried once");
    }

    /// The count-shrink law: a driver writing FEWER items than requested
    /// (a SUCCESS fill with a smaller final count) truncates the
    /// default-filled tail — phantom seed entries never escape.
    #[test]
    fn enumeration_truncates_when_the_driver_writes_fewer_than_requested() {
        let mut driver = ScriptedDriver {
            count_query_result: types::Result::SUCCESS,
            counts: vec![5],
            fill_results: vec![types::Result::SUCCESS],
            writtens: vec![2],
            fill_calls: 0,
        };
        let items = enumerate(0u64, |count, data| driver.call(count, data))
            .expect("the shrunk fill still succeeds");
        assert_eq!(
            items,
            vec![1, 2],
            "exactly the written items — no phantom tail"
        );
    }

    /// A failed count query returns the typed error before any buffer
    /// exists (the caller's fail-closed path).
    #[test]
    fn enumeration_propagates_count_query_errors() {
        let mut driver = ScriptedDriver {
            count_query_result: types::Result::ERROR_INITIALIZATION_FAILED,
            counts: vec![4],
            fill_results: vec![],
            writtens: vec![],
            fill_calls: 0,
        };
        let err = enumerate(0u64, |count, data| driver.call(count, data))
            .expect_err("the count query's error propagates");
        assert_eq!(err, types::Result::ERROR_INITIALIZATION_FAILED);
        assert_eq!(driver.fill_calls, 0, "no fill call was made");
    }

    /// A zero count short-circuits to the empty vector (the registry's
    /// empty-list form).
    #[test]
    fn enumeration_returns_empty_for_a_zero_count() {
        let mut driver = ScriptedDriver {
            count_query_result: types::Result::SUCCESS,
            counts: vec![0],
            fill_results: vec![],
            writtens: vec![],
            fill_calls: 0,
        };
        let items = enumerate(0u64, |count, data| driver.call(count, data))
            .expect("an empty enumeration succeeds");
        assert!(items.is_empty());
        assert_eq!(driver.fill_calls, 0);
    }
}

/// The create-succeeded/table-failed rungs' battery (the Ergo review's
/// finding 3): a scripted GIPA serves the creates and the destroy-name
/// fetches, omits exactly one table entry to trip the fail-closed load,
/// and records the destroy calls — the exactly-once, correct-owner
/// witness the gate artifact's rung table claims.
#[cfg(test)]
mod failure_rungs {
    use super::*;
    use crate::vulkan::ffi::platform::LibraryHandle;
    use crate::vulkan::ffi::tables::EntryTable;
    use crate::vulkan::ffi::types;
    use core::cell::RefCell;
    use core::ffi::c_char;

    /// The rungs' witness state — THREAD-LOCAL (the review's finding:
    /// the renderer shard runs the plain parallel test harness, so
    /// shared statics interleave across tests). Each test owns its
    /// thread's cell; every fake is called synchronously from the
    /// driving test's thread, so the fakes and the resets always see
    /// the same cell — no cross-test sharing, no lock ordering, no
    /// serialization needed.
    #[derive(Default)]
    struct RungState {
        destroy_count: u32,
        last_destroyed: u64,
        /// Serve everything, or omit `vkEnumeratePhysicalDevices` (the
        /// instance rung's trip).
        omit_instance_entry: bool,
    }

    thread_local! {
        static STATE: RefCell<RungState> = RefCell::new(RungState::default());
    }

    fn reset() {
        STATE.with(|state| *state.borrow_mut() = RungState::default());
    }

    /// The recorded `vkDestroyInstance` fake — the rung's witness.
    unsafe extern "system" fn fake_destroy_instance(
        instance: types::Instance,
        _allocator: *const types::AllocationCallbacks,
    ) {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.destroy_count += 1;
            state.last_destroyed = instance.as_raw();
        });
    }

    /// The recorded `vkDestroyDevice` fake — the device rung's witness.
    unsafe extern "system" fn fake_destroy_device(
        device: types::Device,
        _allocator: *const types::AllocationCallbacks,
    ) {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.destroy_count += 1;
            state.last_destroyed = device.as_raw();
        });
    }

    /// The generic never-called stub every other table slot receives
    /// (the fail-closed loaders only null-check; the shapes are pinned
    /// by the signature probes, the values never fire in these tests).
    unsafe extern "system" fn stub() {}

    /// The scripted GIPA: serves the destroy fns, omits ONE configurable
    /// instance-level name (the omitted entry trips the table load), and
    /// stubs everything else.
    unsafe extern "system" fn fake_gipa(
        instance: types::Instance,
        name: *const c_char,
    ) -> types::PFN_vkVoidFunction {
        // SAFETY: the name is one of this module's own NUL-terminated
        // literals (the tables' load names or the rung's destroy fetch).
        let name = unsafe { CStr::from_ptr(name) };
        let omit = STATE.with(|state| state.borrow().omit_instance_entry);
        if omit && name == c"vkEnumeratePhysicalDevices" {
            return None;
        }
        if name == c"vkDestroyInstance" {
            // SAFETY: the fake's pointer reinterpreted as the void-fn PFN the
            // GIPA contract returns — pointer-sized, called only through the
            // matching transmute at the consumer.
            return unsafe {
                core::mem::transmute::<types::PFN_vkDestroyInstance, types::PFN_vkVoidFunction>(
                    fake_destroy_instance,
                )
            };
        }
        if name == c"vkDestroyDevice" {
            // SAFETY: the fake's pointer reinterpreted as the void-fn PFN the
            // GIPA contract returns — pointer-sized, called only through the
            // matching transmute at the consumer.
            return unsafe {
                core::mem::transmute::<types::PFN_vkDestroyDevice, types::PFN_vkVoidFunction>(
                    fake_destroy_device,
                )
            };
        }
        if name == c"vkGetDeviceProcAddr" {
            // SAFETY: the fake's pointer reinterpreted as the void-fn PFN the
            // GIPA contract returns — pointer-sized, called only through the
            // matching transmute at the consumer.
            return unsafe {
                core::mem::transmute::<types::PFN_vkGetDeviceProcAddr, types::PFN_vkVoidFunction>(
                    fake_gdpa,
                )
            };
        }
        if name == c"vkCreateDevice" {
            // SAFETY: the fake's pointer reinterpreted as the void-fn PFN the
            // GIPA contract returns — pointer-sized, called only through the
            // matching transmute at the consumer.
            return unsafe {
                core::mem::transmute::<types::PFN_vkCreateDevice, types::PFN_vkVoidFunction>(
                    fake_create_device,
                )
            };
        }
        let _ = instance;
        Some(stub)
    }

    /// The scripted GDPA (fetched through the fake GIPA — the spec-legal
    /// chain): omits ONE device-level name; stubs everything else.
    unsafe extern "system" fn fake_gdpa(
        _device: types::Device,
        name: *const c_char,
    ) -> types::PFN_vkVoidFunction {
        // SAFETY: as `fake_gipa`.
        let name = unsafe { CStr::from_ptr(name) };
        if name == c"vkFreeMemory" {
            return None;
        }
        Some(stub)
    }

    /// The scripted `vkCreateInstance` — writes the marker handle.
    unsafe extern "system" fn fake_create_instance(
        _create_info: *const types::InstanceCreateInfo,
        _allocator: *const types::AllocationCallbacks,
        out_instance: *mut types::Instance,
    ) -> types::Result {
        // SAFETY: the out-pointer is the wrapper's own local.
        unsafe { *out_instance = types::Instance::from_raw(0x_C0FF_EE01) };
        types::Result::SUCCESS
    }

    /// The scripted `vkCreateDevice` — writes the marker handle.
    unsafe extern "system" fn fake_create_device(
        _physical_device: types::PhysicalDevice,
        _create_info: *const types::DeviceCreateInfo,
        _allocator: *const types::AllocationCallbacks,
        out_device: *mut types::Device,
    ) -> types::Result {
        // SAFETY: the out-pointer is the wrapper's own local.
        unsafe { *out_device = types::Device::from_raw(0x_C0FF_EE02) };
        types::Result::SUCCESS
    }

    fn battery_entry() -> Entry {
        Entry {
            library: LibraryHandle::unopened_for_battery(),
            table: EntryTable {
                get_instance_proc_addr: fake_gipa,
                enumerate_instance_extension_properties: unsafe {
                    // SAFETY: the stub pointer reinterpreted as the slot's
                    // PFN shape — never called in these tests (the load
                    // only null-checks).
                    core::mem::transmute::<
                        unsafe extern "system" fn(),
                        types::PFN_vkEnumerateInstanceExtensionProperties,
                    >(stub)
                },
                create_instance: fake_create_instance,
            },
        }
    }

    /// THE INSTANCE RUNG: create succeeds, the instance table's load
    /// refuses (the omitted `vkEnumeratePhysicalDevices`) — the rung
    /// destroys the JUST-CREATED instance exactly once, by the correct
    /// owner (this constructor), through the same GIPA chain.
    #[test]
    fn instance_table_failure_destroys_the_created_instance_exactly_once() {
        reset();
        STATE.with(|state| state.borrow_mut().omit_instance_entry = true);
        let entry = battery_entry();
        let info = types::InstanceCreateInfo::default();
        let error = match entry.create_instance_with_gipa(&info, fake_gipa) {
            Err(error) => error,
            Ok(_) => panic!("the omitted table entry must refuse construction"),
        };
        assert!(
            matches!(error, crate::RendererError::Vulkan(_)),
            "the refusal is the typed missing-entry error (the Vulkan arm — \
             missing_command's documented law)"
        );
        STATE.with(|state| {
            let state = state.borrow();
            assert_eq!(state.destroy_count, 1, "exactly one destroy call");
            assert_eq!(
                state.last_destroyed, 0x_C0FF_EE01,
                "the destroyed handle is the created one"
            );
        });
        // The battery Entry drops normally — the null-guarded Drop
        // (platform.rs) skips the never-opened handle safely.
        drop(entry);
    }

    /// THE DEVICE RUNG: create succeeds, the device table's load refuses
    /// (the omitted `vkFreeMemory`) — the rung destroys the JUST-CREATED
    /// device exactly once, BEFORE the typed refusal escapes (so no
    /// caller ladder can destroy the instance with a live device
    /// attached).
    #[test]
    fn device_table_failure_destroys_the_created_device_exactly_once() {
        reset();
        let entry = battery_entry();
        let info = types::InstanceCreateInfo::default();
        let instance = entry
            .create_instance_with_gipa(&info, fake_gipa)
            .expect("the fully-served instance table loads");
        let device_info = types::DeviceCreateInfo::default();
        let error = match instance.create_device(types::PhysicalDevice::from_raw(1), &device_info) {
            Err(error) => error,
            Ok(_) => panic!("the omitted device entry must refuse construction"),
        };
        assert!(
            matches!(error, crate::RendererError::Vulkan(_)),
            "the refusal is the typed missing-entry error (the Vulkan arm — \
             missing_command's documented law)"
        );
        STATE.with(|state| {
            let state = state.borrow();
            assert_eq!(
                state.destroy_count, 1,
                "exactly one destroy call — the device, never anything else"
            );
            assert_eq!(
                state.last_destroyed, 0x_C0FF_EE02,
                "the destroyed handle is the created device"
            );
        });
        core::mem::forget(entry);
    }
}
