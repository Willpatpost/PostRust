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
//!   `destroy_device` (the pipeline-cache ladder rung). (`destroy_device`'s
//!   manifest sibling `destroy_pipeline_cache` and `device_wait_idle` ride
//!   the ash Device veneer at their sites — the table fields load
//!   regardless.)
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
/// list-returning command — the shape ash's own `read_into_uninitialized_vector`
/// helpers implement, with the buffer default-filled instead of
/// MaybeUninit (the values are overwritten by the fill call on success; a
/// failed fill returns before any read). `null_value` seeds the buffer
/// (handles seed null; data structs seed their `Default`).
fn enumerate<T: Copy>(
    null_value: T,
    mut call: impl FnMut(*mut u32, *mut T) -> types::Result,
) -> Result<Vec<T>, types::Result> {
    let mut count: u32 = 0;
    // SAFETY (the caller's block names the command): the count query writes
    // only `count`; a null data pointer is the registry's documented
    // count-only form.
    let result = call(&mut count, null_mut());
    if result != types::Result::SUCCESS {
        return Err(result);
    }
    let mut items = vec![null_value; count as usize];
    if count > 0 {
        let result = call(&mut count, items.as_mut_ptr());
        if result != types::Result::SUCCESS {
            return Err(result);
        }
    }
    Ok(items)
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
        let table = InstanceTable::load(&mut gipa_resolver(
            self.table.get_instance_proc_addr,
            handle,
        ))?;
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
        let table = DeviceTable::load(&mut gdpa_resolver(self.table.get_device_proc_addr, handle))?;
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
