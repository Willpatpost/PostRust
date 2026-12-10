//! The Entry/Instance/Device wrappers + the two extension loaders (design
//! `depelim-e5-design.md` §5-§6, ruling DE-3) — the thin owned surfaces the
//! renderer's creation path rides.
//!
//! **Ownership posture (the DE-3 artifact, written out in
//! `docs/depelim-e5-l2-bootstrap.md`):**
//!
//! - [`Entry`] owns the [`LibraryHandle`] (the `dlopen`/`LoadLibraryA`
//!   reference — its Drop closes the library, ash's `Arc<Library>` parity)
//!   and the [`EntryTable`]. NO `Drop` of its own beyond the handle's —
//!   the context's `entry` field is the lifetime guard (the handle must
//!   outlive every pointer loaded from it — platform.rs's law).
//! - [`Instance`] and [`Device`] are the raw handle + table, with **NO
//!   Drop** — ash's exact posture (ash 0.38's Instance/Device implement no
//!   Drop; destruction is only via the explicit destroy methods, which the
//!   renderer calls at its 7 `destroy_instance` + 2 `destroy_device`
//!   sites). [`Instance::destroy_instance`] / [`Device::destroy_device`]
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
//!   `instance_proc_addr` (the ash Instance veneer's proc chain — design
//!   §9's raw-handle seam).
//! - [`Instance`] — `handle` (the raw-handle pass to SDL's surface
//!   creation), `get_proc_addr` (the ash Instance veneer),
//!   `get_device_proc_addr` (the DeviceTable loader + the ash Device
//!   veneer), `enumerate_physical_devices`, `get_physical_device_properties`
//!   (×2), `get_physical_device_queue_family_properties` (×2),
//!   `get_physical_device_format_properties` (×3 — the depth-format pick),
//!   `enumerate_device_extension_properties`, `create_device`,
//!   `destroy_instance` (the 6 partial-init ladder rungs).
//!   (`get_physical_device_image_format_properties` ×2 and
//!   `get_physical_device_memory_properties` ×1 ride the ash veneer at
//!   their cross-file sites — textures.rs/resources.rs — until their
//!   landings; the table fields load regardless.)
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
//!   (`destroy_device`'s manifest sibling `destroy_pipeline_cache` and
//!   `device_wait_idle` ride the ash Device veneer at their sites — the
//!   table fields load regardless.)
//! - [`SurfaceLoader`] — `destroy_surface` (the ladders + the teardown
//!   manifest), `get_physical_device_surface_support`,
//!   `get_physical_device_surface_formats`,
//!   `get_physical_device_surface_present_modes` (the creation cluster's
//!   three surface queries). The capabilities method does NOT land this
//!   phase — swapchain.rs's two call sites ride the ash loader until
//!   swapchain.rs's own landing (the table field loads regardless).
//! - [`DebugUtilsLoader`] — `create_debug_utils_messenger`,
//!   `destroy_debug_utils_messenger` (all four sites are context-internal).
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

use super::platform::{LibraryHandle, LoadError};
use super::tables::{DebugUtilsTable, DeviceTable, EntryTable, InstanceTable, SurfaceTable};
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

    /// The GIPA seam (design §9's raw-handle coexistence): resolves `name`
    /// against `instance` — the ash Instance veneer's proc chain rides
    /// this; the pointers are identical to what ash would load (the same
    /// loader, the same table).
    pub fn instance_proc_addr(&self, instance: types::Instance, name: &CStr) -> *mut c_void {
        // SAFETY: the live loader's GIPA (fail-closed loaded at open);
        // `instance` is a valid handle or NULL; `name` is NUL-terminated.
        pfn_to_ptr(unsafe { (self.table.get_instance_proc_addr)(instance, name.as_ptr()) })
            .map_or(null_mut(), core::ptr::NonNull::as_ptr)
    }

    /// The bootstrap symbol's raw pointer — the dlsym'd
    /// `vkGetInstanceProcAddr` itself. The seam's ash-veneer
    /// reconstruction rides it (design §9): ash's `StaticFn` carries
    /// exactly this symbol, so the ash surface loader rebuilt on this
    /// pointer loads the SAME table entries ash would dlsym — no second
    /// dlopen, no pointer divergence.
    pub fn bootstrap_gipa(&self) -> *mut c_void {
        // The dlsym'd fn pointer reinterpreted as a raw pointer — a safe
        // pointer cast (both pointer-sized); the value is the live loader's
        // entry point, valid while the library handle lives
        // (platform.rs's law).
        self.table.get_instance_proc_addr as *mut c_void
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
    /// three probes (the plain copy feeds the pure negotiation).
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
        Ok(Device { handle, table })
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
    pub fn free_memory(&self, memory: types::DeviceMemory) {
        // SAFETY: the live device's table command (loaded through this
        // device's GDPA); `memory` is this device's allocation and the
        // caller's to free exactly once (the caller's documented
        // contract — the sky state's release owns it); allocator null;
        // nothing references the allocation (the caller's ordering).
        unsafe { (self.table.free_memory)(self.handle, memory, null()) };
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

    /// `vkDestroyDevice` — the ONE device destruction (NO Drop on this
    /// wrapper — ash's exact posture; the pipeline-cache ladder rung is
    /// this phase's caller; the teardown manifest rides the ash Device
    /// veneer — same raw handle, same exactly-once discipline).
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
