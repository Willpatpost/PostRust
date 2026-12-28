//! The Vulkan context and device capabilities (P4 S4 — design §5.1's
//! context row): instance/device construction with the partial-
//! initialization cleanup ladder, the extension plan, physical-device
//! and format selection, the allocation/fault diagnostic cells, the
//! device-lifetime retained states (`pipeline_cache`, `skinned_retained`,
//! the attached scene resources), and the teardown manifest. Pure move
//! from vulkan.rs (stage S4); no logic changed — only location and
//! visibility.

use std::cell::Cell;
use std::ffi::{CStr, CString};

use sdl3::video::Window as SdlWindow;

use super::RendererError;
use super::capture::{queue_environment_message, validation_callback};
use super::corner;
use super::descriptors::DescriptorFoundation;
use super::ffi::types;
use super::ffi::wrappers::{
    DebugUtilsLoader, Device as FfiDevice, Instance as FfiInstance, SurfaceLoader, SwapchainLoader,
};
use super::resources::advance_target_fault_plan;
use super::skinned_draw;
use super::staging::{StagingPool, UploadTicketAggregate};
use super::textures::{SamplerPool, Texture};
use crate::config::{DepthFormatPreference, RenderConfig, TargetFaultSite, TargetFaultStage};
use std::cell::RefCell;

/// The KHRONOS validation layer's canonical name, as a C-string
/// literal (RENDER-16): the `c"…"` form makes an interior NUL a
/// COMPILE ERROR, so the CString conversion at the use site is
/// structurally NUL-safe — the pre-fix `&str` + `.unwrap()` relied
/// on the literal's content staying NUL-free by inspection alone.
const VALIDATION_LAYER_NAME: &CStr = c"VK_LAYER_KHRONOS_validation";

/// The extension names the plan reads — the registry's own NUL-terminated
/// names, held here as C-string literals (the ash `khr::*::NAME` /
/// `ext::*::NAME` constants' transcription; c"…" makes an interior NUL a
/// compile error).
const SWAPCHAIN_EXTENSION_NAME: &CStr = c"VK_KHR_swapchain";
const PORTABILITY_ENUMERATION_EXTENSION_NAME: &CStr = c"VK_KHR_portability_enumeration";
const PORTABILITY_SUBSET_EXTENSION_NAME: &CStr = c"VK_KHR_portability_subset";
const DEBUG_UTILS_EXTENSION_NAME: &CStr = c"VK_EXT_debug_utils";

/// RENDER-11's acceptance signal: the extension whose advertisement
/// by the validation layer is the strongest CPU-side proof that the
/// layer will honor the `VK_EXT_validation_features` pNext (the layer
/// only enables the validation features it advertises support for;
/// instance-creation success alone proves nothing about a pNext the
/// layer may have silently ignored).
const VALIDATION_FEATURES_EXTENSION: &str = "VK_EXT_validation_features";

/// RENDER-11's pure acceptance predicate: whether the validation
/// layer's advertised extension list contains
/// [`VALIDATION_FEATURES_EXTENSION`] — fail-closed (an empty list —
/// layer absent, unenumerable, or too old — and a list without the
/// extension both refuse the chaining).
fn layer_advertises_validation_features(advertised: &[String]) -> bool {
    advertised
        .iter()
        .any(|name| name == VALIDATION_FEATURES_EXTENSION)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecordedDrawCounts {
    pub camera_static: u64,
    pub mirror_static: u64,
    pub shadow_static: u64,
    pub shadow_world: u64,
    pub post_fullscreen: u64,
    pub overlay: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordedDrawFamily {
    CameraStatic,
    MirrorStatic,
    ShadowStatic,
    ShadowWorld,
    PostFullscreen,
    Overlay,
}

/// Core Vulkan objects. Created once; destroyed once in `destroy`.
pub(crate) struct VulkanContext {
    pub(crate) post_filters: crate::post::PostFilters,
    // Load-bearing lifetime field (never read — the dead_code allow
    // is exactly this contract): the hand-rolled FFI entry owns the
    // loaded Vulkan loader (the `LibraryHandle` — its Drop closes the
    // library, ash's `Arc<Library>` parity; design §6) — dropping it
    // while the instance is alive would unload the library under live
    // handles. The context field is that guard (platform.rs's lifetime
    // law); the Drop/destroy ownership artifact is
    // `docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md#vulkan-ownership-and-seams`.
    #[allow(dead_code)]
    pub entry: super::ffi::wrappers::Entry,
    /// OUR instance wrapper (design §9's raw-handle seam — the twin of
    /// `ffi_device`'s shape; L3h): the SAME `create_instance`
    /// construction — ONE construction, no re-resolution (the L3c
    /// ruling's deferred collapse — the `create_instance` local BECOMES
    /// this field). The context's own queries + the collapsed interior
    /// seams read through [`Self::ffi_instance`]. L3p: the ash Instance
    /// veneer that stood beside it (the cross-file seam's field) is
    /// RETIRED — reflection_draw's property query was its last reader,
    /// so the field died with its last consumer (design §9's collapse
    /// law; the final landing removes the ash types themselves). This
    /// wrapper is the surviving instance face.
    pub(crate) ffi_instance: FfiInstance,
    pub messenger: types::DebugUtilsMessengerEXT,
    /// OUR debug-utils loader (design §5-§6) — ALL of its call sites are
    /// context-internal (the validation attempt + the ladders + the
    /// teardown manifest).
    pub debug_utils: DebugUtilsLoader,
    /// OUR VK_KHR_surface loader (design §5-§6) — the creation
    /// cluster's three surface queries (support/formats/present modes),
    /// the capabilities L3f added (the swapchain migration's two probes),
    /// and EVERY `destroy_surface` site (the partial-init ladders + the
    /// teardown manifest). The ash `surface_ext` loader that served the
    /// cross-file capabilities sites died at L3f (the seam collapse —
    /// `docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md#vulkan-ownership-and-seams` §3's seam 3).
    pub surface_loader: SurfaceLoader,
    /// OUR VK_KHR_swapchain loader (design §5 — LANDED at L3f, the
    /// swapchain migration; the table resolves through this instance's
    /// `vkGetDeviceProcAddr`, ash's exact device-level fetch path). It
    /// serves swapchain.rs's lifecycle trio (create/images/destroy) and
    /// frame.rs's acquire/present quintet; the ash `swapchain_ext` seam
    /// field died with it (seam 4's collapse).
    pub swapchain_loader: SwapchainLoader,
    /// The selected physical device (the ffi transcription).
    pub physical_device: types::PhysicalDevice,
    /// OUR device wrapper — the context's sole device face (E-5
    /// residue): the ash `Device` veneer that stood beside it died with
    /// its last reader (`VulkanContext::allocate_memory`, the L3g-6/
    /// L3h-7/L3k-3 bastion), and the wrapper's `allocate_memory` method
    /// retired the `DeviceTable.allocate_memory` mask by consumption.
    /// Every migrated pass calls through [`Self::ffi_device`] with the
    /// transcriptions — zero per-call conversions.
    pub(crate) ffi_device: FfiDevice,
    /// The context's graphics queue — L3l (the frame band — the L3i-3
    /// record named this landing: "the frame band owns the field's
    /// flip"): the field is the ffi transcription's currency now (ONE
    /// `get_device_queue` construction — the same handle the veneer-era
    /// field carried, the raw bits identical). The frame band's queue
    /// edges ride it value-identically; the staging flush + the
    /// `with_upload_commands` helper's former convert-at-edge round-
    /// trips are same-typed handoffs now (DELETED, not accumulated —
    /// the L3b truth-up law).
    pub graphics_queue: types::Queue,
    pub graphics_family: u32,
    pub surface: types::SurfaceKHR,
    pub timestamp_period_ns: f64,
    /// Timestamp valid bits for the graphics queue family; 0 means the
    /// family supports no timestamp queries (corrective finding E).
    pub timestamp_valid_bits: u32,
    pub gpu_name: String,
    pub device_type: String,
    pub api_version: String,
    pub supported_present_modes: Vec<types::PresentModeKHR>,
    /// The renderer's pipeline cache, owned at DEVICE lifetime (the
    /// batch-3 review's lifecycle finding 2): created once with the
    /// context and destroyed at its teardown — AFTER every pipeline
    /// state that used it — so swapchain recreations and pipeline
    /// replacements REUSE the warmed cache instead of each building a
    /// fresh empty one that dies with its state.
    pub pipeline_cache: types::PipelineCache,
    pub(crate) corner: Option<corner::CornerResources>,
    /// §3.1 (IDEA-BOARD): the RESIDENT unlit static range — the
    /// device-local vertex buffer an `attach_region_statics` call
    /// uploaded ONCE, drawn through the region pipeline every
    /// layers-path frame. Context-held for the SAME reason the
    /// corner resources and the retained skinned state are: the
    /// buffer must SURVIVE swapchain recreations and pipeline
    /// replacements (each new `PipelineState` rebinds it by handle —
    /// the bytes never re-upload), released only at a replacement
    /// attach (after the in-flight frames drained) or this context's
    /// teardown. `None` until the first attach (the layers-only
    /// renderers that never attach statics pay nothing).
    pub(crate) region_statics: Option<RegionStaticsResources>,
    /// R10 (the F-3 wiring): the LIVE scene's generation — the
    /// frame flow's per-slot scene stamps read it (which generation
    /// each submitted frame drew), so a replacement can wait exactly
    /// the stamped slots' fences before releasing the retiring
    /// generation. `None` while no scene is live (the swap's build
    /// window included — the renderer holds `&mut` through it, so no
    /// frame reads the transient).
    pub(super) live_scene_generation: Option<crate::SceneGeneration>,
    /// The skinned family's PASS-INDEPENDENT resources (the Era-2
    /// ownership transfer): the mapped pose storage, the skinned set
    /// layout/pool/sets, and the skinned pipeline layout — created
    /// LAZILY once at the first populated frame EVER, then INHERITED
    /// by every pipeline generation (the `pipeline_cache` precedent:
    /// device-lifetime objects shared across swapchain recreations
    /// and pipeline replacements, so a replacement rebuilds only the
    /// pass-bound pipelines and the allocation counters stay flat
    /// across the replacement lifecycle). Valid because these
    /// objects bind no render pass — only the corner's own resources
    /// (ctx-owned, same lifetime) plus the family's own pose buffer.
    /// Released at context teardown, BEFORE the corner (reverse
    /// creation order), and after every PipelineState whose
    /// pipelines read it (the Renderer's drop order guarantees
    /// pipes.destroy precedes ctx.destroy).
    pub(crate) skinned_retained: Option<skinned_draw::SkinnedRetained>,
    pub(super) texture: Texture,
    pub(super) samplers: SamplerPool,
    pub(super) descriptors: DescriptorFoundation,
    memory_allocations: Cell<u64>,
    pub(super) texture_allocations: Cell<u64>,
    pub(super) descriptor_pools: Cell<u64>,
    pub(super) descriptor_sets: Cell<u64>,
    pub(super) sampler_creations: Cell<u64>,
    /// vkCmdDrawIndirect issuances since renderer construction —
    /// the 6-E2 ISSUANCE observation (the Era-1 review's
    /// gate-by-gate disposition for render_instanced: "one command
    /// trace or recording assertion that verifies vkCmdDrawIndirect
    /// was issued"). The proxy draw-call count cannot distinguish
    /// the indirect submission from the direct one (both count one
    /// per populated kind — by design, the headline), and the
    /// release-build fallback silently submits the identical
    /// geometry through cmd_draw when the indirect state is
    /// somehow missing; this counter is incremented AT the
    /// cmd_draw_indirect call site, so a frame that claims the
    /// indirect path but fell back observes as zero. Monotonic
    /// like the allocation counters (frame deltas, not live
    /// counts; survives pipeline replacement).
    pub(super) indirect_draws_issued: Cell<u64>,
    /// Direct-draw issuances by family since renderer construction. The
    /// frame flow samples per-frame deltas; these are not planner or
    /// GPU-completion counts.
    recorded_draw_counts: Cell<RecordedDrawCounts>,
    /// P5 §1.6 (A11/R1): arena growth events since renderer
    /// construction — every RE-CREATION of a mapped carve at a
    /// larger size (the instance/pose/region arenas' overlay-style
    /// growth; the initial demand-sized carve is not an event:
    /// nothing existed to replace). Each event stalls its frame once
    /// under `device_wait_idle` (the growth paths' documented
    /// discipline); the frame flow reads the DELTA per frame (the
    /// indirect-issuance observation's exact shape) into
    /// `FrameOutcome::arena_growth_events` → `RenderStats`.
    pub(super) arena_growth_events: Cell<u64>,
    /// T02 (strict audit IV, §2.3 of the lifecycle design): the
    /// RESOURCE EPOCH source — a context-monotonic counter minted
    /// once per PUBLICATION of a resource identity (a mapped carve's
    /// creation or growth-commit replacement). The population
    /// stamps carry the epoch of the carve they vouch for, so a
    /// replaced carve (a fresh epoch — the counter never repeats)
    /// can never inherit a previous identity's stamps: resource
    /// creation, replacement, and reset cannot collide with a
    /// surviving stamp. Composes with T05's submission-time clears
    /// (the identity window) — the epoch closes the RESOURCE window.
    pub(super) resource_epochs: Cell<u64>,
    /// Diagnostic fault-injection seam: arms a one-shot plan for the
    /// corrective finding 3+8 verification. The `u32` ordinal is
    /// 1-based and decrements per MATCHING check across the renderer's
    /// lifetime (the plan is NOT reset when consumed, only when the
    /// ordinal reaches 0). This cumulative decrement allows the same
    /// site/stage to fire multiple times across multiple target
    /// builders (e.g., shadow's per-slot loop). The plan is NEVER
    /// touched by real device calls — it is test-only and diagnostic.
    target_fault: Cell<Option<(TargetFaultSite, TargetFaultStage, u32)>>,
    /// Diagnostic fault-injection seam for the LIFECYCLE paths (the
    /// CA-01/CA-10/CA-11 verification knobs — the same one-shot
    /// plan/ordinal discipline as `target_fault` above, one flat
    /// site enum naming a single fallible step: see
    /// [`crate::LifecycleFaultSite`]). Test-only, diagnostic-only:
    /// never touched by real device calls.
    lifecycle_fault: Cell<Option<(crate::LifecycleFaultSite, u32)>>,
    /// CA-01 census counters (see `crate::AllocationStats`'s
    /// `corner_pipeline_objects` / `corner_pipeline_object_frees` —
    /// the field docs are the contract): creation counts of the
    /// corner pipeline group's staged objects, and the scoped
    /// owner's destruction counts.
    corner_pipeline_objects: Cell<u64>,
    corner_pipeline_object_frees: Cell<u64>,
    /// CA-11 census counters (see `crate::AllocationStats`'s
    /// `arena_replacements` / `arena_replacement_frees`): staging
    /// counts of the arena growth paths' replacement buffer pairs,
    /// and the scoped owner's destruction counts.
    arena_replacements: Cell<u64>,
    arena_replacement_frees: Cell<u64>,
    /// The one-shot acquire-out-of-date injection (finding 6's
    /// verification knob — the driver-forced
    /// `VK_ERROR_OUT_OF_DATE_KHR` acquire path, unreachable from the
    /// test API otherwise). Diagnostic-only, test-only: consumed at
    /// the FIRST acquire site of the next frame so the retry acquire
    /// inside the out-of-date arm is structurally real.
    acquire_out_of_date_armed: Cell<bool>,
    /// CA-13's one-shot acquire DEVICE-LOSS injection (F13/A14's
    /// verification knob — the `VK_ERROR_DEVICE_LOST` acquire path,
    /// unreachable from the test API otherwise): consumed at the
    /// FIRST acquire site of the next frame, where the generic error
    /// arm converts it through [`RendererError::vk`] into the TYPED
    /// [`RendererError::DeviceLost`] the renderer's latch consumes.
    /// Diagnostic-only, test-only.
    acquire_device_lost_armed: Cell<bool>,
    /// Creation counts for Era-1 target builders' Vulkan objects (the
    /// review's finding 8 acquisitions: image, memory, view, framebuffer
    /// — post chain, wet chain, shadow chain). These are monotonic
    /// counters, recorded only on success. (Destructions count every
    /// call since release paths drain owned vectors exactly once.)
    target_images: Cell<u64>,
    target_image_views: Cell<u64>,
    target_framebuffers: Cell<u64>,
    target_memories: Cell<u64>,
    /// Destruction counts for the same objects — recorded on every
    /// destroy call (not just on success, since release paths always
    /// free what they own).
    target_image_frees: Cell<u64>,
    target_view_frees: Cell<u64>,
    target_framebuffer_frees: Cell<u64>,
    target_memory_frees: Cell<u64>,
    /// P5 R0 (§9.4, the attach/upload census): the one-shot staging
    /// submission count and its accumulated blocking-wait time (see
    /// `crate::AllocationStats::upload_submits` /
    /// `upload_blocking_wait_ns` — the field docs are the contract).
    /// Interior-mutable like every counter here: the upload helpers
    /// take `&VulkanContext`.
    upload_submits: Cell<u64>,
    upload_blocking_wait_ns: Cell<u64>,
    /// P5 R0 (§9.4): the throwaway staging-pair count
    /// (`staged_buffer_uploads`).
    staged_buffer_uploads: Cell<u64>,
    /// P5 R0 (§9.4): the permanent per-texture staging tail bytes
    /// (`texture_staging_tail_bytes`).
    texture_staging_tail_bytes: Cell<u64>,
    /// P5 R3 (A20, design §4.3): the device-lifetime STAGING POOL —
    /// one shared, persistently mapped, power-of-two-grown backing
    /// replacing every per-object staging pair and the per-texture
    /// tails. Interior-mutable like every counter here (the callers
    /// hold `&VulkanContext`); confined to the renderer's single
    /// owning thread (the mapped pointer makes it `!Send`/`!Sync`).
    /// See [`super::staging`] — the module doc is the design.
    pub(super) staging: RefCell<StagingPool>,
    /// T03 (strict audit IV, §3.2): the QUARANTINED attaches — staged
    /// scene resources retained under their ticket after a
    /// drain-failure (never destroyed on that arm; never published).
    /// Normally empty; at most one live entry (the one-scene budget's
    /// shadow — a second attach is refused while any quarantine
    /// exists). See [`QuarantinedScene`].
    pub(super) quarantined_scenes: Vec<QuarantinedScene>,
    /// T03 §3.4: the rollback's classified idle/drain failure — the
    /// typed diagnostic recorded when the release path's fallback
    /// could not PROVE the device idle (the rollback stays
    /// infallible by contract; the original error propagates, this
    /// record surfaces the residual risk through
    /// [`crate::Renderer::last_release_idle_failure`]).
    pub(super) last_release_idle_failure: Option<RendererError>,
    /// R4 (owner ruling, bounded single-scene prototype): the
    /// content-addressed residency state — `Some` only on a
    /// `ContentAddressed` renderer (see [`crate::residency`]); `None`
    /// on every `Off` renderer, so the landed whole-program law runs
    /// with zero behavioral bytes. The thread bookmark
    /// (the census's read door) registers here at construction and
    /// releases (ptr-equality-guarded) at destruction.
    residency: Option<std::rc::Rc<std::cell::RefCell<crate::residency::ResidencyState>>>,
}

/// T03 (strict audit IV, §3.2 of the lifecycle design): one
/// QUARANTINED attach — the staged scene resources whose deferred
/// upload's drain FAILED (a stuck fence or another non-loss drain
/// error) retained UNDER THEIR TICKET instead of destroyed or
/// published. A timeout is not completion: the in-flight copies may
/// still reference these resources, so they are NEVER destroyed on
/// the quarantine arm — the NEXT attach attempt reconciles the
/// ticket (the T16 typed poll: completed → released, pending → the
/// attach refuses typed, retry later), and the teardown's classified
/// idle makes the destroys legal if the fence never signals. At most
/// one live quarantined attach per renderer (a second attach is
/// refused while any quarantine exists — the one-scene budget's
/// shadow).
pub(crate) struct QuarantinedScene {
    pub(crate) resources: corner::CornerResources,
    /// The flushed batches' aggregated identity (R10: the chunked
    /// arm's unresolved tickets join the monolithic arm's deferred
    /// one) — `None` on the pool-unavailable fallback arm
    /// (reconciled by a bounded drain attempt instead of the
    /// non-blocking poll).
    pub(crate) ticket: Option<UploadTicketAggregate>,
}

/// T03 §3.2: the quarantine reconciliation's decision — the attach
/// retry's step 0 (the device work lives in
/// [`VulkanContext::probe_quarantined_scene`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum QuarantineReconciliation {
    /// No quarantine exists — the attach proceeds.
    None,
    /// The ticket completed — release the quarantine (the pipeline
    /// group FIRST, then the resources) and proceed with the attach.
    Released,
    /// The ticket is still in flight — the attach refuses typed;
    /// retry after the upload completes (outcome (b)).
    StillInFlight,
    /// The reconciliation observed a device loss — the lifecycle
    /// latch takes it (outcome (c)).
    Failed(RendererError),
}

/// §3.1 (IDEA-BOARD): the RESIDENT unlit static range's device
/// resources — the upload-once, device-local vertex buffer
/// [`VulkanContext::attach_region_statics`] installs. Plain owned
/// handles in the corner resources' own shape: `release` returns
/// them to the device, and the buffer binds by handle in the region
/// pass (no per-frame write ever touches it — the measured prize).
pub(crate) struct RegionStaticsResources {
    /// L3l (the frame band — the L3h-5 record named this landing: "the
    /// field flip merges into frame.rs's own migration"): the pair is
    /// the ffi transcription's currency now (resources.rs's own
    /// currency — the L3g-4 install's vk round-trips are same-typed
    /// handoffs, DELETED not accumulated; frame.rs's bind site rides
    /// the same-typed value).
    pub(crate) buffer: types::Buffer,
    memory: types::DeviceMemory,
    /// The admitted range's vertex count — the resident draw's
    /// `vertexCount` (validated triangle-aligned at admission).
    pub(crate) vertex_count: u32,
}

impl RegionStaticsResources {
    /// Releases the pair (the replacement arm and the context's
    /// teardown — both AFTER the readers drained or the owning
    /// Renderer's states died).
    fn release(self, ctx: &VulkanContext) {
        // The handles are owned (created at the attach, never aliased);
        // no submission reads them past the drain that preceded every
        // release site. L3l: the wrappers carry the unsafe inside (the
        // L3h-5 chain form — the pair is this file's own ffi currency).
        ctx.ffi_device().destroy_buffer(self.buffer);
        ctx.ffi_device().free_memory(self.memory);
    }
}

impl VulkanContext {
    pub(crate) fn new(
        window: &SdlWindow,
        atlas: &crate::glyph_atlas::GlyphAtlas,
        config: &RenderConfig,
        post_filters: crate::post::PostFilters,
    ) -> Result<(VulkanContext, bool, bool), RendererError> {
        // The loader acquisition is one module's concern (the P2
        // ruling): both loader entry points — the hand-rolled FFI entry
        // and SDL's process-global handle, in the ordering the extension
        // query below requires — plus the bundled-stack detection, the
        // self-configuration, and the fail-closed refusals.
        let entry = super::loader_stack::open()?;

        let sdl_extensions = window
            .vulkan_instance_extensions()
            .map_err(|error| RendererError::Surface(format!("{error}")))?;

        let want_validation = match config.validation {
            crate::config::ValidationPreference::Off => false,
            crate::config::ValidationPreference::On => true,
            crate::config::ValidationPreference::Auto => cfg!(debug_assertions),
        };

        // Mac 2, change A: the loader's advertised instance extensions
        // decide portability enumeration. Enumeration failure is an
        // environment limitation, not an application error — an empty
        // advertised set preserves the pre-Mac-2 behavior exactly — but
        // it is recorded through the renderer's existing diagnostics
        // queue so the run summary makes the limitation explicit (Mac 2
        // review follow-up B).
        let loader_advertised: Vec<String> =
            match entry.enumerate_instance_extension_properties(None) {
                Ok(properties) => properties
                    .iter()
                    .map(|property| {
                        // SAFETY: the extension-name array is a
                        // Vulkan string property — spec-guaranteed
                        // NUL-terminated within its fixed size — in
                        // a loader-owned struct that outlives this
                        // read.
                        unsafe { CStr::from_ptr(property.extension_name.as_ptr()) }
                            .to_string_lossy()
                            .into_owned()
                    })
                    .collect(),
                Err(error) => {
                    let error = super::VkResultText(error);
                    queue_environment_message(format!(
                        "vkEnumerateInstanceExtensionProperties failed ({error:?}) — \
                         VK_KHR_portability_enumeration not enabled: environment \
                         limitation, not an application error"
                    ));
                    Vec::new()
                }
            };
        let mut plan =
            InstanceExtensionPlan::select(&sdl_extensions, &loader_advertised, want_validation);
        let mut layer_cstrings: Vec<CString> = Vec::new();
        // RENDER-11: whether the KHRONOS layer ADVERTISES
        // VK_EXT_validation_features — the acceptance signal for the
        // synchronization-validation pNext below. Instance-creation
        // success alone proves nothing about a pNext the layer may
        // have silently ignored; the layer honors the validation
        // features only when it advertises the extension. A layer
        // that cannot be enumerated (not installed) takes the
        // create-instance fallback below exactly as before.
        let mut chain_sync_features = false;
        if want_validation {
            layer_cstrings.push(VALIDATION_LAYER_NAME.to_owned());
            let layer_advertised: Vec<String> =
                // The enumeration targets the validation layer by name
                // and returns the layer's own advertised extensions
                // as a plain copy; the failure arm treats an
                // unenumerable layer as unadvertising (fail-closed
                // on the chaining claim, never on the instance
                // attempt itself, which keeps its own fallback).
                match entry.enumerate_instance_extension_properties(Some(VALIDATION_LAYER_NAME)) {
                    Ok(properties) => properties
                        .iter()
                        .map(|property| {
                            // SAFETY: the extension-name array is a
                            // Vulkan string property — spec-guaranteed
                            // NUL-terminated within its fixed size — in
                            // a loader-owned struct that outlives this
                            // read.
                            unsafe { CStr::from_ptr(property.extension_name.as_ptr()) }
                                .to_string_lossy()
                                .into_owned()
                        })
                        .collect(),
                    Err(_) => Vec::new(),
                };
            chain_sync_features = layer_advertises_validation_features(&layer_advertised);
        }

        let api_version = types::make_api_version(0, 1, 1, 0);
        let app_info = types::ApplicationInfo {
            p_application_name: c"PostRust".as_ptr(),
            application_version: types::make_api_version(0, 0, 2, 0),
            p_engine_name: c"PostRust engine".as_ptr(),
            engine_version: types::make_api_version(0, 0, 2, 0),
            api_version,
            ..Default::default()
        };

        let mut instance = None;
        let mut validation_active = false;
        let mut sync_validation = false;
        if want_validation {
            // Try with validation; failure here is an environment
            // limitation (no layer installed), not an application error.
            // The fallback drops ONLY the validation extension/layer —
            // portability enumeration and its flag survive (Mac 2
            // authorization §4), so a missing layer can never hide
            // MoltenVK devices.
            let (_extension_cstrings, extension_names) =
                extension_name_pointers(&plan.extensions());
            let layer_names: Vec<*const core::ffi::c_char> =
                layer_cstrings.iter().map(|c| c.as_ptr()).collect();
            // Finding 9's explicitly-enabled synchronization validation
            // (the Era-1 review's check: the sync-proof gaps were
            // exercised under core validation only — sync modeling was
            // off). Chained ONLY on the validation attempt (never the
            // fallback), and since RENDER-11 only when the layer
            // ADVERTISED VK_EXT_validation_features (the enumeration
            // above): VK_EXT_validation_features is a layer-side
            // pNext — the loader passes it through and the KHRONOS
            // layer activates its synchronization modeling only when
            // it advertises the extension (the negative-control
            // proof: neutralizing the shadow pass's producer-side
            // subpass dependency on this exact build fires
            // SYNC-HAZARD-WRITE-AFTER-WRITE +
            // SYNC-HAZARD-READ-AFTER-WRITE at the map's sampled reads,
            // 44 errors the gates' validation_errors == 0 assertions
            // catch). Auto (debug builds) keeps core validation only —
            // no development-loop cost; On is the diagnostics arm.
            let sync_enables = [types::ValidationFeatureEnableEXT::SYNCHRONIZATION_VALIDATION];
            let validation_features = types::ValidationFeaturesEXT {
                enabled_validation_feature_count: sync_enables.len() as u32,
                p_enabled_validation_features: sync_enables.as_ptr(),
                ..Default::default()
            };
            // The pNext chain (the ash builders' `push_next` order,
            // spelled out): create_info -> debug_info, and the sync
            // features behind the messenger info when the layer
            // advertised the extension.
            let sync_features_pnext = if chain_sync_features {
                (&validation_features as *const types::ValidationFeaturesEXT)
                    .cast::<core::ffi::c_void>()
            } else {
                core::ptr::null()
            };
            let debug_info = types::DebugUtilsMessengerCreateInfoEXT {
                message_severity:
                    // RENDER-18: ERROR and WARNING only — the mask
                    // requests exactly what the diagnostics pipeline
                    // consumes (the per-frame drain counts classes 2
                    // and 1; INFO messages were requested, queued, and
                    // discarded, paying the callback's string copy for
                    // nothing and crowding the queue's 256-entry bound
                    // the errors and warnings need).
                    types::DebugUtilsMessageSeverityFlagsEXT::ERROR
                        | types::DebugUtilsMessageSeverityFlagsEXT::WARNING,
                message_type:
                    types::DebugUtilsMessageTypeFlagsEXT::GENERAL
                        | types::DebugUtilsMessageTypeFlagsEXT::VALIDATION
                        | types::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE,
                pfn_user_callback: Some(validation_callback),
                p_next: sync_features_pnext,
                ..Default::default()
            };
            let create_info = types::InstanceCreateInfo {
                p_application_info: &app_info,
                flags: plan.create_flags(),
                enabled_extension_count: extension_names.len() as u32,
                pp_enabled_extension_names: extension_names.as_ptr(),
                enabled_layer_count: layer_names.len() as u32,
                pp_enabled_layer_names: layer_names.as_ptr(),
                p_next: (&debug_info as *const types::DebugUtilsMessengerCreateInfoEXT)
                    .cast::<core::ffi::c_void>(),
                ..Default::default()
            };
            // The creation rides the hand-rolled entry table (the
            // bootstrap's teeth — design §2/§8 L2); the Vulkan-failure
            // refusal names the step and result inside the wrapper (the
            // message shape the fallback arm's old mapping produced).
            match entry.create_instance(&create_info) {
                Ok(created) => {
                    instance = Some(created);
                    validation_active = true;
                    // RENDER-11: the flag reports the ADVERTISEMENT-
                    // VERIFIED chaining, not mere instance success —
                    // and an active validation layer without the
                    // extension gets the run summary's honest gap
                    // notice (the diagnostics queue's environment
                    // channel, never a silent false).
                    sync_validation = chain_sync_features;
                    if !chain_sync_features {
                        queue_environment_message(
                            "VK_EXT_validation_features not advertised by the \
                             validation layer — synchronization validation NOT \
                             active (core validation only)"
                                .into(),
                        );
                    }
                }
                Err(_) => {
                    plan = plan.without_validation();
                    layer_cstrings.clear();
                }
            }
        }
        let instance = match instance {
            Some(created) => created,
            None => {
                // The fallback differs from the attempt above only in
                // validation — portability enumeration and its flag are
                // the same decision in both attempts.
                let (_extension_cstrings, extension_names) =
                    extension_name_pointers(&plan.extensions());
                let create_info = types::InstanceCreateInfo {
                    p_application_info: &app_info,
                    flags: plan.create_flags(),
                    enabled_extension_count: extension_names.len() as u32,
                    pp_enabled_extension_names: extension_names.as_ptr(),
                    ..Default::default()
                };
                // The created instance is this constructor's
                // own (the Ownership invariant — the ladders and
                // `destroy` release it exactly once).
                entry.create_instance(&create_info)?
            }
        };

        // Partial-initialization cleanup (corrective finding G): every
        // fallible step from here on releases what was already created
        // before returning the error, so no path leaks or double-frees.
        // Every destroy below routes through the hand-rolled chain's
        // owner for its object (our loaders/methods on the creation
        // path; the teardown manifest keeps its own order — the
        // Drop/destroy ownership artifact is
        // `docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md#vulkan-ownership-and-seams`).

        // L3p: the ash Instance veneer that stood here (rebuilt from
        // our proc chain for the then-un-migrated cross-file callers)
        // is RETIRED — reflection_draw's property query was its last
        // reader (design §9's collapse law; the final landing removes
        // the ash types themselves). The `ffi_instance` field below is
        // the ONE surviving instance face.
        let instance_handle = instance.handle();
        // SAFETY: SDL FFI — the window reference outlives the call
        // and the instance handle is the live one just created; the
        // surface is an instance child destroyed before
        // `destroy_instance` on every path (the manifest's Lifetime
        // invariant). sdl3's `ash` feature is off (ruling DE-3), so
        // the raw instance handle crosses the seam explicitly; the
        // returned raw surface handle re-enters the context's ffi
        // transcription (the loader sites use it directly).
        let surface = match unsafe {
            window.vulkan_create_surface(instance_handle.as_raw() as sdl3::video::VkInstance)
        } {
            Ok(surface) => types::SurfaceKHR::from_raw(surface as u64),
            Err(error) => {
                // The partial-init ladder (finding G) — the
                // instance is this scope's own, nothing was created
                // from it yet, and the error returns immediately
                // (exactly once).
                instance.destroy_instance();
                return Err(RendererError::Surface(format!("{error}")));
            }
        };
        // The raw surface handle in the loaders' currency (the
        // creation path's surface queries + every destroy route
        // through it; the context field holds the same transcription).
        let surface_ffi = surface;

        // Our surface loader — constructed AFTER the window surface
        // exists: every surface extension depends on VK_KHR_surface,
        // so a live surface implies the extension implies all five
        // pointers — the fail-closed load is a true backstop, never a
        // refusal path in practice (and the pre-surface corner keeps
        // the SDL surface error as the user-facing refusal, the
        // ash-era shape exactly).
        let surface_loader = match SurfaceLoader::new(&instance) {
            Ok(loader) => loader,
            Err(error) => {
                // The partial-init ladder (finding G) — the pathological
                // arm (a spec-violating loader returning NULL for enabled
                // extension functions; unreachable with a conforming
                // loader), restated at L3f: the ash `surface_ext` loader
                // that formerly owned `vkDestroySurfaceKHR` on this arm
                // DIED (seam 3's collapse) — the one-shot destroy fn now
                // resolves through OUR instance GIPA chain (the same
                // path `SurfaceLoader::new` walks; the create-succeeded
                // table-failed rungs' destroy-resolution precedent). If
                // our own chain cannot even resolve the destroy entry
                // (the loader also lies about this very command — a
                // deeper violation), the surface cannot be released: the
                // refusal is fully typed, and the gate artifact's rung-1b
                // restatement records the bounded leak (the spec's object
                // model wants children released before the parent — the
                // arm remains unreachable with any conforming loader).
                // The instance still dies EXACTLY ONCE (the exactly-once
                // law holds: one destroy attempt, then the instance).
                let destroy = instance.get_proc_addr(c"vkDestroySurfaceKHR");
                if !destroy.is_null() {
                    // SAFETY: the transmute reinterprets the loader's
                    // void-function pointer as the transcribed PFN shape —
                    // the ABI-identical registry signature (the L2a parity
                    // battery pins both shapes; the same reinterpretation
                    // as `create_instance`/`create_device`'s own destroy
                    // resolutions).
                    let destroy: types::PFN_vkDestroySurfaceKHR =
                        unsafe { core::mem::transmute(destroy) };
                    // SAFETY: the surface is this scope's own (created
                    // above, alive); the instance is this scope's own;
                    // the call runs exactly once on this rung (the error
                    // returns immediately).
                    unsafe { destroy(instance.handle(), surface_ffi, core::ptr::null()) };
                }
                instance.destroy_instance();
                return Err(error);
            }
        };
        // The debug-utils loader is constructed UNCONDITIONALLY (the
        // optional-capability law — `ffi::tables`): when the extension
        // is off, the entries are guarded trampolines and the call
        // sites guard on `validation_active` / `messenger != null`
        // exactly as the ash-era loaders' trampolines were unreachable
        // under the same guards.
        let debug_utils = DebugUtilsLoader::new(&instance);
        let messenger = if validation_active {
            let info = types::DebugUtilsMessengerCreateInfoEXT {
                message_severity: types::DebugUtilsMessageSeverityFlagsEXT::ERROR
                    | types::DebugUtilsMessageSeverityFlagsEXT::WARNING,
                message_type: types::DebugUtilsMessageTypeFlagsEXT::GENERAL
                    | types::DebugUtilsMessageTypeFlagsEXT::VALIDATION
                    | types::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE,
                pfn_user_callback: Some(validation_callback),
                ..Default::default()
            };
            // The callback pointer is a static `extern "system"` fn
            // matching the transcribed PFN (the compiler checked the
            // signature at the `Some` coercion); the messenger is an
            // instance child, destroyed before the instance on every
            // path (the manifest's destruction ladder).
            match debug_utils.create_debug_utils_messenger(&info) {
                Ok(messenger) => messenger,
                Err(error) => {
                    // The partial-init ladder (finding G) —
                    // reverse creation order (surface, then
                    // instance), each exactly once, and the error
                    // returns immediately.
                    surface_loader.destroy_surface(surface_ffi);
                    instance.destroy_instance();
                    let error = super::VkResultText(error);
                    return Err(RendererError::Vulkan(format!("messenger: {error:?}")));
                }
            }
        } else {
            types::DebugUtilsMessengerEXT::null()
        };

        // RENDER-04 (nov29audit): selection is fail-closed — a failed
        // enumeration/query returns the typed `DeviceSelection` error
        // (destroying exactly what exists so far, the finding-G ladder
        // discipline), while `Ok(None)` keeps the original
        // no-qualifying-device refusal below verbatim. The ladder's
        // queries ride OUR Instance + SurfaceLoader (the wrappers carry
        // the FFI contract; the unsafe lives inside them, SAFETY-
        // commented at the call).
        let picked = match pick_physical_device(&instance, &surface_loader, surface_ffi) {
            Ok(picked) => picked,
            Err(error) => {
                // The partial-init ladder (finding G) —
                // reverse creation order (messenger, surface,
                // instance), each exactly once; nothing was created
                // from the picked state yet.
                if !messenger.is_null() {
                    debug_utils.destroy_debug_utils_messenger(messenger);
                }
                surface_loader.destroy_surface(surface_ffi);
                instance.destroy_instance();
                return Err(error);
            }
        };
        let Some((physical_device, graphics_family, portability_subset)) = picked else {
            // The partial-init ladder (finding G) — the same
            // reverse order (messenger, surface, instance), each
            // exactly once; the no-device refusal returns
            // immediately.
            if !messenger.is_null() {
                debug_utils.destroy_debug_utils_messenger(messenger);
            }
            surface_loader.destroy_surface(surface_ffi);
            instance.destroy_instance();
            return Err(RendererError::NoDevice(
                "no device with graphics+present queues, swapchain extension, and surface formats"
                    .into(),
            ));
        };

        // The instance-level queries ride our Instance (the manifest's
        // Lifetime invariant); the properties are a plain copy this
        // scope owns. The name read beside it is a Vulkan string
        // property — spec-guaranteed NUL-terminated within its fixed
        // size, inside that copy.
        let properties = instance.get_physical_device_properties(physical_device);
        // SAFETY: the device-name array is a Vulkan string property
        // — spec-guaranteed NUL-terminated within its fixed size,
        // inside the properties copy above.
        let gpu_name = unsafe { CStr::from_ptr(properties.device_name.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        let device_type = match properties.device_type {
            types::PhysicalDeviceType::DISCRETE_GPU => "discrete",
            types::PhysicalDeviceType::INTEGRATED_GPU => "integrated",
            types::PhysicalDeviceType::VIRTUAL_GPU => "virtual",
            types::PhysicalDeviceType::CPU => "cpu",
            _ => "other",
        }
        .to_string();
        let api_version = format!(
            "{}.{}.{}",
            types::api_version_major(properties.api_version),
            types::api_version_minor(properties.api_version),
            types::api_version_patch(properties.api_version)
        );
        let timestamp_period_ns = f64::from(properties.limits.timestamp_period);
        // Timestamp support is a queue-family property (corrective
        // finding E): 0 valid bits means timestamps are unsupported and
        // the frame path skips query writes and reads entirely.
        // `graphics_family` indexes the family list this same call
        // returns (the selection ladder chose it from a per-device
        // family list), so the indexed read below is in bounds by
        // construction.
        let timestamp_valid_bits = instance
            .get_physical_device_queue_family_properties(physical_device)
            .get(graphics_family as usize)
            .map_or(0, |family| family.timestamp_valid_bits);

        // The instance-level surface query: a failure degrades to the
        // empty list (the unwrap_or_default arm — presentation-mode
        // preference only).
        let supported_present_modes = surface_loader
            .get_physical_device_surface_present_modes(physical_device, surface_ffi)
            .unwrap_or_default();

        // Mac 2, change B: swapchain always; portability subset when the
        // chosen device advertises it (required when advertised —
        // VUID-VkDeviceCreateInfo-pProperties-04451; MoltenVK device
        // creation fails without it). Inert on devices that don't.
        let device_extension_names: Vec<*const core::ffi::c_char> =
            select_device_extensions(portability_subset)
                .iter()
                .map(|name| name.as_ptr())
                .collect();
        let queue_priorities = [1.0f32];
        let queue_info = types::DeviceQueueCreateInfo {
            queue_family_index: graphics_family,
            // The count/pointer pair ash's builder derived from the
            // slice — our manual construction states it explicitly
            // (the lavapipe validation layer caught the missing count:
            // VUID-VkDeviceQueueCreateInfo-queueCount-arraylength).
            queue_count: queue_priorities.len() as u32,
            p_queue_priorities: queue_priorities.as_ptr(),
            ..Default::default()
        };
        let queue_infos = [queue_info];
        let device_create = types::DeviceCreateInfo {
            queue_create_info_count: queue_infos.len() as u32,
            p_queue_create_infos: queue_infos.as_ptr(),
            enabled_extension_count: device_extension_names.len() as u32,
            pp_enabled_extension_names: device_extension_names.as_ptr(),
            ..Default::default()
        };
        // Device creation rides OUR InstanceTable (create_device); the
        // DeviceTable itself loads through the device's GDPA (design §2
        // step 5 — ash's exact choice). On success the device is this
        // constructor's own, destroyed exactly once (the manifest's
        // Ownership invariant — after every state that uses it).
        let device = match instance.create_device(physical_device, &device_create) {
            Ok(device) => device,
            Err(error) => {
                // The partial-init ladder (finding G) —
                // reverse creation order (messenger, surface,
                // instance), each exactly once; nothing was created
                // from the device yet.
                if !messenger.is_null() {
                    debug_utils.destroy_debug_utils_messenger(messenger);
                }
                surface_loader.destroy_surface(surface_ffi);
                instance.destroy_instance();
                return Err(error);
            }
        };
        // The family and index are exactly the ones the device was
        // created with (the queue_info above), so the returned handle
        // is valid; queues cannot be destroyed, so there is no
        // ownership to track.
        let graphics_queue = device.get_device_queue(graphics_family, 0);
        // The swapchain presentation rides OUR SwapchainLoader (L3f — the
        // ash `swapchain_ext` seam field is dead; the loader's table
        // resolves through this instance's `vkGetDeviceProcAddr` — ash's
        // exact device-level fetch path for its extension loaders).
        // Fail-closed: a missing KHR_swapchain entry refuses, and the
        // refusal needs its own partial-init rung (a spec-violating
        // loader — unreachable with a conforming one; VK_KHR_swapchain is
        // enabled unconditionally by the device extension plan).
        let swapchain_loader = match SwapchainLoader::new(&instance, &device) {
            Ok(loader) => loader,
            Err(error) => {
                // The partial-init ladder (finding G) — reverse creation
                // order (messenger, device, surface, instance), each
                // exactly once; no swapchain exists yet (the rung is
                // pre-construction).
                if !messenger.is_null() {
                    debug_utils.destroy_debug_utils_messenger(messenger);
                }
                device.destroy_device();
                surface_loader.destroy_surface(surface_ffi);
                instance.destroy_instance();
                return Err(error);
            }
        };
        // The device-lifetime pipeline cache (the batch-3 review's
        // lifecycle finding 2): created once with the context, so
        // every pipeline build — initial, swapchain-recreation, and
        // format-change replacement alike — goes through the SAME
        // warmed cache; destroyed at context teardown, after every
        // pipeline state that used it (Renderer::drop destroys the
        // pipeline state before the context). An empty
        // PipelineCacheCreateInfo starts a fresh in-memory cache (disk
        // persistence remains a separately authorized follow-up).
        // Failure here runs the established partial-initialization
        // cleanup (the batch-3 review's P2): the messenger, device,
        // surface, and instance all exist at this point and are
        // released before the error escapes - never leaked. The
        // creation rides OUR DeviceTable; the result rides UNMAPPED to
        // the `RendererError::vk` choke point (the CA-13 device-loss
        // typing stays exactly where every flattened conversion
        // funnels through — no drift).
        let pipeline_cache =
            match device.create_pipeline_cache(&types::PipelineCacheCreateInfo::default()) {
                Ok(cache) => cache,
                Err(error) => {
                    // The partial-init ladder (finding G) —
                    // reverse creation order (messenger, device,
                    // surface, instance), each exactly once; no
                    // pipeline was ever created from the cache.
                    if !messenger.is_null() {
                        debug_utils.destroy_debug_utils_messenger(messenger);
                    }
                    device.destroy_device();
                    surface_loader.destroy_surface(surface_ffi);
                    instance.destroy_instance();
                    return Err(RendererError::vk(error, "pipeline cache creation"));
                }
            };

        let mut context = VulkanContext {
            entry,
            // L3p: the ash Instance veneer that stood beside this
            // field is RETIRED (its last reader, reflection_draw's
            // property query, rides `ffi_instance` now).
            // The SAME creation's our-wrapper (the handle + the table the
            // bootstrap loaded — one construction, no re-resolution; the
            // field doc states the coexistence — L3h).
            ffi_instance: instance,
            messenger,
            debug_utils,
            surface_loader,
            swapchain_loader,
            physical_device,
            // The SAME creation's our-wrapper (the handle + the table
            // `create_device` loaded — one load, no second GDPA walk;
            // the field doc states the coexistence).
            ffi_device: device,
            // L3l: the graphics queue is the ffi transcription's
            // currency now — the `get_device_queue` return IS the
            // field's type (same-typed assignment; the L2b-era vk
            // round-trip DELETED, not accumulated).
            graphics_queue,
            graphics_family,
            surface,
            timestamp_period_ns,
            timestamp_valid_bits,
            gpu_name,
            device_type,
            api_version,
            supported_present_modes,
            pipeline_cache,
            corner: None,
            region_statics: None,
            live_scene_generation: None,
            skinned_retained: None,
            texture: Default::default(),
            samplers: Default::default(),
            descriptors: Default::default(),
            memory_allocations: Cell::new(0),
            texture_allocations: Cell::new(0),
            descriptor_pools: Cell::new(0),
            descriptor_sets: Cell::new(0),
            sampler_creations: Cell::new(0),
            indirect_draws_issued: Cell::new(0),
            recorded_draw_counts: Cell::new(RecordedDrawCounts::default()),
            arena_growth_events: Cell::new(0),
            resource_epochs: Cell::new(0),
            target_fault: Cell::new(None),
            lifecycle_fault: Cell::new(None),
            corner_pipeline_objects: Cell::new(0),
            corner_pipeline_object_frees: Cell::new(0),
            arena_replacements: Cell::new(0),
            arena_replacement_frees: Cell::new(0),
            acquire_out_of_date_armed: Cell::new(false),
            acquire_device_lost_armed: Cell::new(false),
            target_images: Cell::new(0),
            target_image_views: Cell::new(0),
            target_framebuffers: Cell::new(0),
            target_memories: Cell::new(0),
            target_image_frees: Cell::new(0),
            target_view_frees: Cell::new(0),
            target_framebuffer_frees: Cell::new(0),
            target_memory_frees: Cell::new(0),
            upload_submits: Cell::new(0),
            upload_blocking_wait_ns: Cell::new(0),
            staged_buffer_uploads: Cell::new(0),
            texture_staging_tail_bytes: Cell::new(0),
            staging: RefCell::new(StagingPool::new()),
            quarantined_scenes: Vec::new(),
            post_filters,
            last_release_idle_failure: None,
            residency: match config.residency {
                crate::residency::ResidencyPreference::Off => None,
                crate::residency::ResidencyPreference::ContentAddressed => {
                    let state = std::rc::Rc::new(std::cell::RefCell::new(
                        crate::residency::ResidencyState::default(),
                    ));
                    crate::residency::register_trace(&state);
                    Some(state)
                }
            },
        };
        if let Err(e) = context.init_atlas(atlas) {
            context.destroy();
            return Err(e);
        }
        // The corner content NO LONGER uploads here (P4 S2, completed
        // at S6): construction builds NO scene resources — every
        // description (the corner's included) reaches the context
        // through `VulkanContext::attach_scene_resources` behind the
        // `SceneDescription` handle, called by
        // `Renderer::attach_scene` on the consumer's side of the
        // boundary.
        Ok((context, validation_active, sync_validation))
    }

    pub(crate) fn note_recorded_draw(&self, family: RecordedDrawFamily) {
        let mut counts = self.recorded_draw_counts();
        match family {
            RecordedDrawFamily::CameraStatic => counts.camera_static += 1,
            RecordedDrawFamily::MirrorStatic => counts.mirror_static += 1,
            RecordedDrawFamily::ShadowStatic => counts.shadow_static += 1,
            RecordedDrawFamily::ShadowWorld => counts.shadow_world += 1,
            RecordedDrawFamily::PostFullscreen => counts.post_fullscreen += 1,
            RecordedDrawFamily::Overlay => counts.overlay += 1,
        }
        self.recorded_draw_counts.set(counts);
    }

    pub(crate) fn recorded_draw_counts(&self) -> RecordedDrawCounts {
        self.recorded_draw_counts.get()
    }

    /// The hand-rolled device chain (design §9 — L3a's accessor): OUR
    /// [`FfiDevice`] — the SAME raw handle + the SAME device table the
    /// context's creation cluster loaded (constructed once; one load,
    /// no second GDPA walk). Migrated passes call
    /// `ctx.ffi_device().method(...)` with our types — zero per-call
    /// conversions.
    pub(crate) fn ffi_device(&self) -> &FfiDevice {
        &self.ffi_device
    }

    /// The hand-rolled instance chain (design §9 — L3h's accessor, the
    /// twin of [`Self::ffi_device`]): OUR [`FfiInstance`] — the SAME raw
    /// handle + the SAME instance table the creation cluster loaded
    /// (constructed ONCE: the `create_instance` local becomes this field,
    /// no second construction, no re-resolution — the L3c ruling's
    /// deferred shape). The context's own instance queries + the
    /// collapsed interior seams (sky_draw's, corner.rs's, resources.rs's
    /// — the L3g record's trio) read through here; the veneer + this
    /// accessor BOTH die at the last consumer's landing.
    pub(crate) fn ffi_instance(&self) -> &FfiInstance {
        &self.ffi_instance
    }

    /// Attaches the scene's device-lifetime resources (P4 S2 — the
    /// design's §3.2 attach step): builds the corner resource set
    /// from a VALIDATED description (the caller validates whole,
    /// device-free, first — a refusal builds nothing). ONE scene
    /// per context: the device-lifetime pass families (the
    /// retained skinned state, the shadow/reflection per-material
    /// sets) bind these buffers, so a second attachment would
    /// orphan them — refused here, and a fresh renderer is the
    /// supported path for different content. A pre-submit failed build
    /// releases its own partials and leaves `corner` `None`; a
    /// post-submit failed build retains the partial resources and
    /// tickets in `quarantined_scenes` instead of destroying pending
    /// destinations. Since CA-01 the INSTALL is itself a STAGING step: the caller
    /// (`Renderer::attach_scene`) completes the attach by building
    /// the dependent corner pipeline group, and rolls back through
    /// [`Self::release_staged_scene_resources`] if THAT fails — so
    /// the one-scene budget is consumed only by a fully-completed
    /// attach.
    pub(crate) fn attach_scene_resources(
        &mut self,
        program: crate::scene_description::CheckedProgram<'_>,
        policy: crate::renderer::ExperimentalScenePolicy,
    ) -> Result<Option<super::staging::UploadTicketAggregate>, RendererError> {
        if self.corner.is_some() {
            return Err(RendererError::Vulkan(
                "a scene is already attached (one scene per renderer — \
                 construct a fresh renderer to attach different content)"
                    .into(),
            ));
        }
        let (resources, ticket) = corner::CornerResources::new(self, program, policy)?;
        self.corner = Some(resources);
        Ok(ticket)
    }

    /// §3.1 (IDEA-BOARD): installs the ADMITTED unlit static range —
    /// the device half of [`crate::Renderer::attach_region_statics`].
    /// The bytes upload ONCE here (a device-local vertex buffer
    /// through the pooled staging batch when the pool serves this
    /// device, the retained per-object helper otherwise — the corner
    /// mesh's own two forms, byte-identical destination semantics),
    /// the flush WAITS INLINE (the range is complete when the attach
    /// returns — no readiness tracking, no quarantine), and the
    /// install is ATOMIC against the old range: the new pair is
    /// created and uploaded FIRST, and only a successful upload
    /// releases the old pair — a failure leaves the live range
    /// exactly as it was (the refusal-builds-nothing discipline; the
    /// caller drains the in-flight frames BEFORE this call so the
    /// release is safe). The buffer is context-held (retained through
    /// swapchain/pipeline replacement — see the field's doc).
    pub(crate) fn attach_region_statics(
        &mut self,
        admitted: &crate::scene_description::AdmittedRegionStatics,
    ) -> Result<(), RendererError> {
        let bytes = engine_animation::pod::cast_slice(admitted.vertices());
        let (buffer, memory) = match self.begin_staging_batch()? {
            Some(mut batch) => {
                // L3h (the context-residue landing): resources.rs's
                // handles are this file's own currency now — the
                // helper's return is a SAME-TYPED handoff into the
                // local pair (the L3g edge conversions are deleted,
                // not accumulated); L3l: the install below is a
                // same-typed handoff into the retained type too (the
                // field's vk-face hold collapsed with frame.rs's own
                // migration — the L3h-5 record named this landing).
                let pair = super::resources::create_device_local_buffer_staged(
                    &mut batch,
                    types::BufferUsageFlags::VERTEX_BUFFER,
                    bytes,
                )?;
                // T16/T03's typed dispositions, the corner chunk arm's
                // own ownership rules: `Completed` proves the copy
                // (the inline wait returned); `NotSubmitted` means no
                // submission was successfully made — THIS helper
                // releases the pair (its caller has no staging cleanup
                // of its own) and propagates; `SubmittedUnwaited` leaves
                // the pair in flight under its ticket (the pool's
                // quarantine owns its release — never destroyed
                // here); `Deferred` is structurally impossible under
                // `InlineWait` (the flush's own contract) and the
                // defended arm refuses fail-visibly rather than
                // treating an unwaited copy as complete. Every error
                // arm leaves the LIVE range below untouched.
                match batch.flush(super::staging::FlushMode::InlineWait) {
                    super::staging::FlushDisposition::Completed => {}
                    super::staging::FlushDisposition::NotSubmitted(error) => {
                        // The wrapper carries the unsafe inside (nothing
                        // pending references the pair — the disposition's
                        // contract). L3h: the pair is this file's own ffi
                        // currency now; the release rides our chain.
                        self.ffi_device().destroy_buffer(pair.0);
                        self.ffi_device().free_memory(pair.1);
                        return Err(error);
                    }
                    super::staging::FlushDisposition::SubmittedUnwaited { error, .. } => {
                        return Err(error);
                    }
                    super::staging::FlushDisposition::Deferred { .. } => {
                        return Err(RendererError::Vulkan(
                            "the region statics' inline upload flush reported a deferred \
                             ticket (structurally impossible under InlineWait — the copy \
                             may still be in flight; retry the attach)"
                                .into(),
                        ));
                    }
                }
                pair
            }
            None => {
                // L3h: as above (the retained helper's arm — the
                // same-typed handoff).
                super::resources::create_device_local_buffer_with_data(
                    self,
                    types::BufferUsageFlags::VERTEX_BUFFER,
                    bytes,
                )?
            }
        };
        if let Some(old) = self.region_statics.take() {
            old.release(self);
        }
        self.region_statics = Some(RegionStaticsResources {
            // L3l (the L3h-5 record's designated collapse): the field
            // IS the ffi currency now — the local pair (resources.rs's
            // own currency) is a SAME-TYPED handoff (the L3g-4/L3h-era
            // vk round-trips DELETED, not accumulated).
            buffer,
            memory,
            vertex_count: admitted.vertex_count(),
        });
        Ok(())
    }

    /// R10 / G4's F-3: the live-scene SWAP's first half — the old
    /// scene's resources leave the context (held by the CALLER for
    /// their retirement; the one-scene budget frees for the
    /// replacement's build, which reuses
    /// [`Self::attach_scene_resources`] exactly). The live
    /// generation clears with it (the frame stamps are the OLD
    /// generation's references, consumed at its retirement; the
    /// renderer holds `&mut` through the whole transaction, so no
    /// frame reads the transient).
    pub(crate) fn take_live_scene(&mut self) -> Option<corner::CornerResources> {
        self.live_scene_generation = None;
        self.corner.take()
    }

    /// R10 / G4's F-3: the swap's ABORT arm — the failed replacement
    /// never displaces the live generation (the ledger's
    /// `abandon_upload` shape): the held-out scene restores as the
    /// live one, its generation with it.
    pub(crate) fn restore_live_scene(
        &mut self,
        old: corner::CornerResources,
        generation: crate::SceneGeneration,
    ) {
        self.corner = Some(old);
        self.live_scene_generation = Some(generation);
    }

    /// R10 / G4's F-3: the swap's COMMIT arm — the new generation
    /// goes live (the frame stamps begin referencing it).
    pub(crate) fn note_live_scene_generation(&mut self, generation: crate::SceneGeneration) {
        self.live_scene_generation = Some(generation);
    }

    /// T03 (strict audit IV, §3.2 step 5): QUARANTINES the staged
    /// scene resources under their ticket — the drain-failure arm of
    /// the attach transaction. The one-scene budget frees (`corner`
    /// is `None` again, so a retry builds fresh resources); the
    /// scene handle was never published; the RESOURCES survive (a
    /// timeout is not completion: the in-flight copies may still
    /// reference them — never destroyed on this arm). The next
    /// attach attempt reconciles the ticket
    /// ([`Self::probe_quarantined_scene`]); the teardown's classified
    /// idle releases them if the fence never signals.
    pub(crate) fn quarantine_scene_resources(
        &mut self,
        resources: corner::CornerResources,
        ticket: Option<super::staging::UploadTicketAggregate>,
    ) {
        self.quarantined_scenes
            .push(QuarantinedScene { resources, ticket });
    }

    pub(crate) fn quarantine_staged_scene(
        &mut self,
        ticket: Option<super::staging::UploadTicketAggregate>,
    ) {
        if let Some(resources) = self.corner.take() {
            self.quarantine_scene_resources(resources, ticket);
        }
    }

    /// T03 §3.2 (the retry's step 0): the quarantine's reconciliation
    /// DECISION — non-destructive (the caller releases the dependent
    /// corner pipeline group FIRST, then
    /// [`Self::release_quarantined_scene`]). The ticket's completion
    /// is the T16 typed poll: completed → `Released` (the fence
    /// signaled — or the entry already retired); pending →
    /// `StillInFlight` (the attach refuses typed, retry later — the
    /// outcome-(b) contract); a loss at the poll → `Failed` (the
    /// lifecycle latch takes it — outcome (c)). The fallback-arm
    /// quarantine (no ticket of its own) reconciles by a bounded
    /// drain attempt.
    pub(crate) fn probe_quarantined_scene(&self) -> QuarantineReconciliation {
        let Some(quarantined) = self.quarantined_scenes.first() else {
            return QuarantineReconciliation::None;
        };
        match &quarantined.ticket {
            Some(tickets) => match tickets.completed(self) {
                Ok(true) => match self.drain_staging() {
                    Ok(()) => QuarantineReconciliation::Released,
                    Err(RendererError::DeviceLost { .. }) => {
                        QuarantineReconciliation::Failed(RendererError::DeviceLost {
                            operation: "staging drain (quarantine reconciliation)".into(),
                        })
                    }
                    Err(_) => QuarantineReconciliation::StillInFlight,
                },
                Ok(false) => QuarantineReconciliation::StillInFlight,
                Err(error) => QuarantineReconciliation::Failed(error),
            },
            None => match self.drain_staging() {
                Ok(()) => QuarantineReconciliation::Released,
                Err(RendererError::DeviceLost { .. }) => {
                    QuarantineReconciliation::Failed(RendererError::DeviceLost {
                        operation: "staging drain (quarantine reconciliation)".into(),
                    })
                }
                Err(_) => QuarantineReconciliation::StillInFlight,
            },
        }
    }

    /// T03 §3.2: releases the FIRST quarantined scene — called only
    /// after [`Self::probe_quarantined_scene`] reported `Released`
    /// (the ticket completed) or from the teardown (after the
    /// staging pool's classified idle made every destroy legal).
    /// SAFETY/legality: the quarantined ticket's fence signaled, or
    /// the teardown's idle completed/was loss-abandoned — no pending
    /// submission reads these resources.
    pub(crate) fn release_quarantined_scene(&mut self) {
        if let Some(quarantined) = self.quarantined_scenes.first_mut() {
            let resources = std::mem::take(&mut quarantined.resources);
            resources.destroy(self);
            self.quarantined_scenes.remove(0);
        }
    }

    /// CA-01 (attach atomicity): releases the STAGED scene resources
    /// — the set `attach_scene_resources` installed while the attach
    /// was still assembling its dependent pipeline group. Called
    /// only from [`crate::Renderer::attach_scene`]'s rollback guard
    /// when the corner-pipeline ensure fails: the context returns to
    /// exactly its pre-attach state (no installed resources, the
    /// one-scene budget unconsumed), so a retry of the SAME
    /// description is as clean as a first attach. This is NOT a
    /// detach API for attached scenes — a scene whose pipelines
    /// committed stays for the renderer's lifetime (the pass
    /// families bind its buffers); only a never-completed attach's
    /// staging is releasable.
    ///
    /// P5 R3 (A20): the attach's staging batch may be IN FLIGHT here
    /// (the build's deferred flush; the pipeline-group failure this
    /// rollback serves happens after it) — the batch's copies write
    /// the very images and buffers being released, so the pool
    /// drains FIRST (the actual resource dependency).
    ///
    /// T03 §3.4 — THE IDLE AUDIT: the rollback stays infallible by
    /// contract (the ORIGINAL error propagates, never this cleanup's)
    /// but every device call's error here is now CLASSIFIED or
    /// RECORDED, never silently discarded: a drain failure that is a
    /// device loss skips the idle entirely (a lost device fails the
    /// idle with the same loss — no information gained) and proceeds
    /// with the destroys on the loss-abandon semantics (the spec's
    /// supported teardown path after `ERROR_DEVICE_LOST`), the loss
    /// recorded on [`Self::last_release_idle_failure`] for the
    /// renderer's observe; a stuck drain falls back to
    /// `device_wait_idle` (the stuck-fence protocol — teardown's own
    /// shape) with the idle's result classified the same way (a loss
    /// records and proceeds on loss-abandon; any other idle failure
    /// records and proceeds — the residual risk that pending copies
    /// race the destroys is documented here rather than converted
    /// into an unrecoverable renderer, which propagating would make
    /// of a CA-01 rollback — the audit's outcome (b) forbids that
    /// for a CLEANUP failure).
    pub(crate) fn release_staged_scene_resources(&mut self) {
        // P5 R3: the in-flight check first (the Ref borrow must end
        // before the drain's mutable borrow begins).
        let staging_in_flight = self.staging.borrow().has_in_flight();
        if staging_in_flight {
            match self.drain_staging() {
                Ok(()) => {} // drained: the destroys below are legal
                Err(drain_error) => {
                    if matches!(drain_error, RendererError::DeviceLost { .. }) {
                        // §3.4: a lost device gains nothing from the
                        // idle (it fails with the same loss) — skip it,
                        // proceed on the loss-abandon semantics, record.
                        self.last_release_idle_failure = Some(drain_error);
                    } else {
                        // The wrapper carries the unsafe inside (the
                        // rollback's last resort — the stuck fence cannot
                        // be waited, so the whole device idles before any
                        // destroy (teardown's own protocol); the result
                        // is classified below, never discarded). L3h: the
                        // wait rides our chain; the error converts at the
                        // choke point (value-identical raw seam — both
                        // shapes are the registry's own codes).
                        match self.ffi_device().device_wait_idle() {
                            Ok(()) => {}
                            Err(idle_result) => {
                                self.last_release_idle_failure = Some(RendererError::vk(
                                    idle_result,
                                    "device_wait_idle (release staged scene resources)",
                                ));
                            }
                        }
                    }
                }
            }
        }
        if let Some(resources) = self.corner.take() {
            resources.destroy(self);
        }
    }

    /// T03 §3.4: takes the recorded release-idle failure — the
    /// renderer's attach-rollback arm observes it into the lifecycle
    /// (the disposal observing); the public
    /// [`crate::Renderer::last_release_idle_failure`] surface reads
    /// it non-destructively before that.
    pub(crate) fn take_release_idle_failure(&mut self) -> Option<RendererError> {
        self.last_release_idle_failure.take()
    }

    /// T03 §3.4: the recorded release-idle failure, if any (the
    /// observability read — `None` in the ordinary rollback).
    pub(crate) fn release_idle_failure(&self) -> Option<&RendererError> {
        self.last_release_idle_failure.as_ref()
    }

    fn init_atlas(&mut self, atlas: &crate::glyph_atlas::GlyphAtlas) -> Result<(), RendererError> {
        use crate::glyph_atlas::{ATLAS_HEIGHT, ATLAS_WIDTH};
        // L3k: the textures faces are the ffi transcription now — the
        // atlas call's format/extent arguments are this file's typed
        // handoffs (the edge is named here; the same-typed handoff
        // law — the L3g-4 class).
        self.texture = Texture::upload(
            self,
            types::Format::R8_UNORM,
            types::Extent2D {
                width: ATLAS_WIDTH,
                height: ATLAS_HEIGHT,
            },
            atlas.atlas_bitmap(),
        )?;
        self.samplers = SamplerPool::new(self)?;
        // The atlas view + the pool's nearest sampler are same-typed
        // handoffs (descriptors.rs's new() params flipped with the
        // producer's landing — the L3j-3 designated collapse).
        self.descriptors =
            DescriptorFoundation::new(self, self.texture.view, self.samplers.nearest())?;
        Ok(())
    }

    /// SAFETY: callers pass allocation info for this device and own the returned memory.
    ///
    /// The context's device-memory allocation seam (E-5 residue): the
    /// info face is the ffi transcription and the call rides the
    /// grown `FfiDevice::allocate_memory` wrapper — the old ash Device
    /// veneer's last reader retired here, and the
    /// `DeviceTable.allocate_memory` mask retired by consumption (the
    /// L3m render-pass-pair precedent). The allocation counter keeps
    /// its exact +1-on-success point; the failure arm propagates the
    /// wrapper's unmapped result.
    pub(super) unsafe fn allocate_memory(
        &self,
        info: &types::MemoryAllocateInfo,
    ) -> Result<types::DeviceMemory, types::Result> {
        // SAFETY: the enclosing unsafe fn's documented contract —
        // the info is valid for this device and the caller owns the
        // returned memory; the wrapper carries the call's own contract.
        let memory = self.ffi_device().allocate_memory(info)?;
        self.memory_allocations
            .set(self.memory_allocations.get() + 1);
        Ok(memory)
    }

    pub(crate) fn allocations(&self) -> crate::AllocationStats {
        crate::AllocationStats {
            device_memory: self.memory_allocations.get(),
            texture_memory: self.texture_allocations.get(),
            // R4: the ContentAddressed mode counts each resident
            // device image EXACTLY ONCE — through the residency
            // table's entries (the scene table holds re-bind clones
            // whose allocation bytes read zero by design; the entries
            // carry the unique device-memory truth, quarantined
            // stagers included). Every Off renderer keeps the landed
            // census verbatim (the atlas counter + the scene table
            // sum — no entries exist to count).
            texture_bytes: match self.residency.as_ref() {
                Some(state) => state.borrow().live_allocation_bytes(),
                None => {
                    self.texture.allocation_bytes
                        + self.corner.as_ref().map_or(0, |r| r.texture_bytes())
                }
            },
            descriptor_pools: self.descriptor_pools.get(),
            descriptor_sets: self.descriptor_sets.get(),
            samplers: self.sampler_creations.get(),
            target_images: self.target_images.get(),
            target_image_views: self.target_image_views.get(),
            target_framebuffers: self.target_framebuffers.get(),
            target_memories: self.target_memories.get(),
            target_image_frees: self.target_image_frees.get(),
            target_view_frees: self.target_view_frees.get(),
            target_framebuffer_frees: self.target_framebuffer_frees.get(),
            target_memory_frees: self.target_memory_frees.get(),
            upload_submits: self.upload_submits.get(),
            upload_blocking_wait_ns: self.upload_blocking_wait_ns.get(),
            staged_buffer_uploads: self.staged_buffer_uploads.get(),
            texture_staging_tail_bytes: self.texture_staging_tail_bytes.get(),
            staging_pool_bytes: self.staging.borrow().capacity_bytes(),
            staging_pool_growth_events: self.staging.borrow().growth_events(),
            staging_bound_region_bytes: self.staging.borrow().bound_region_bytes(),
            corner_pipeline_objects: self.corner_pipeline_objects.get(),
            corner_pipeline_object_frees: self.corner_pipeline_object_frees.get(),
            arena_replacements: self.arena_replacements.get(),
            arena_replacement_frees: self.arena_replacement_frees.get(),
            descriptor_writes: self.ffi_device.descriptor_write_census().0,
            descriptor_write_payload_bytes: self.ffi_device.descriptor_write_census().1,
            per_material_sampler_entries: self
                .corner
                .as_ref()
                .and_then(|corner| corner.per_material_samplers())
                .map_or(0, |table| table.len() as u64),
            per_material_sampler_table_bytes: self
                .corner
                .as_ref()
                .and_then(|corner| corner.per_material_samplers())
                .map_or(0, |table| std::mem::size_of_val(table) as u64),
        }
    }

    /// P5 R0 (§9.4): records one COMPLETED one-shot staging
    /// submission (the `with_upload_commands` helper's whole
    /// lifetime — pool, buffer, fence, submit, blocking wait,
    /// destruction) together with the wall time spent blocked in its
    /// `wait_for_fences`. Called only after the wait succeeded, so a
    /// failed upload counts neither the submit nor its partial wait
    /// (fail-visible, never overcounted). Since P5 R3 the SAME census
    /// carries the pooled batches: one submit per flush (inline or
    /// deferred — the deferred arm's blocking time lands here
    /// through [`Self::record_upload_wait`] at the drain that waits
    /// it).
    pub(super) fn record_upload_submit(&self, blocking_wait: std::time::Duration) {
        self.upload_submits.set(self.upload_submits.get() + 1);
        self.record_upload_wait(blocking_wait);
    }

    /// P5 R3 (§9.4): the wait-time half of the upload census on its
    /// own — the deferred flush counts its submit at submission and
    /// its blocking time only when the drain actually waits the
    /// fence (never overcounted, never lost).
    pub(super) fn record_upload_wait(&self, blocking_wait: std::time::Duration) {
        let ns = u64::try_from(blocking_wait.as_nanos()).unwrap_or(u64::MAX);
        self.upload_blocking_wait_ns
            .set(self.upload_blocking_wait_ns.get().saturating_add(ns));
    }

    /// P5 R0 (§9.4): records one device-local buffer upload staged
    /// through a throwaway HOST_VISIBLE pair (the
    /// `create_device_local_buffer_with_data` helper — one staging
    /// buffer plus one staging memory created and destroyed per
    /// call). Called only after the upload succeeded.
    pub(super) fn record_staged_buffer_upload(&self) {
        self.staged_buffer_uploads
            .set(self.staged_buffer_uploads.get() + 1);
    }

    /// P5 R0 (§9.4): records one texture's PERMANENT staging tail —
    /// the bytes of the texture's single device-local allocation
    /// beyond the image's own memory requirement (staging buffer +
    /// alignment padding), resident for the texture's lifetime.
    /// Called only after the allocation succeeded.
    pub(super) fn record_texture_staging_tail(&self, tail_bytes: u64) {
        self.texture_staging_tail_bytes.set(
            self.texture_staging_tail_bytes
                .get()
                .saturating_add(tail_bytes),
        );
    }

    /// Arms a one-shot target-construction fault plan. The `ordinal`
    /// is 1-based and decrements per MATCHING check across the
    /// renderer's lifetime (cumulative, not per-builder). The plan
    /// is consumed only when the ordinal reaches 0. Diagnostic-only,
    /// test-only: never produced by real device calls.
    pub(crate) fn set_target_fault(
        &self,
        site: TargetFaultSite,
        stage: TargetFaultStage,
        ordinal: u32,
    ) {
        // A zero ordinal can never fire (it would underflow below);
        // clamp to 1 so an armed plan is always fireable by its first
        // matching check.
        self.target_fault.set(Some((site, stage, ordinal.max(1))));
    }

    /// Checks if a fault should be injected for the given site and
    /// stage. Returns `Ok(())` immediately if no plan is armed or if
    /// the site/stage don't match (branch-cheap; runs only during
    /// construction, never per-frame). On match: decrements the
    /// ordinal; when it reaches 0, consumes the plan and returns
    /// `Err(RendererError::InjectedFault)`. The logic lives in
    /// [`advance_target_fault_plan`] (pure, unit-tested without a
    /// device — the mock-free seam tests below).
    pub(crate) fn check_target_fault(
        &self,
        site: TargetFaultSite,
        stage: TargetFaultStage,
    ) -> Result<(), RendererError> {
        let mut plan = self.target_fault.get();
        match advance_target_fault_plan(&mut plan, site, stage) {
            Some(error) => {
                self.target_fault.set(plan);
                Err(error)
            }
            None => {
                self.target_fault.set(plan);
                Ok(())
            }
        }
    }

    /// Arms a one-shot lifecycle fault plan (the CA-01/CA-10/CA-11
    /// verification knobs — the `target_fault` discipline on the
    /// lifecycle site enum). The `ordinal` is 1-based and decrements
    /// per MATCHING check across the renderer's lifetime; the plan
    /// is consumed when the ordinal reaches 0. Diagnostic-only,
    /// test-only: never produced by real device calls.
    pub(crate) fn set_lifecycle_fault(&self, site: crate::LifecycleFaultSite, ordinal: u32) {
        // A zero ordinal can never fire (it would underflow below);
        // clamp to 1 so an armed plan is always fireable by its
        // first matching check — the target-fault seam's own rule.
        self.lifecycle_fault.set(Some((site, ordinal.max(1))));
    }

    /// R4: the prototype's state handle (ContentAddressed mode only —
    /// see [`crate::residency`]): the upload funnels' probes and the
    /// lifecycle bookkeeping ride it; every `Off` renderer returns
    /// `None` (the landed law, zero behavioral bytes).
    pub(crate) fn residency_state(
        &self,
    ) -> Option<&std::rc::Rc<std::cell::RefCell<crate::residency::ResidencyState>>> {
        self.residency.as_ref()
    }

    /// Checks a lifecycle fault plan for the named step. Identical
    /// semantics to [`Self::check_target_fault`]: `Ok(())` when no
    /// plan matches; on match the ordinal decrements and the fault
    /// fires (consuming the plan) at zero. The advance logic lives
    /// in [`super::resources::advance_lifecycle_fault_plan`] (pure,
    /// unit-tested without a device — the mock-free discipline).
    pub(crate) fn check_lifecycle_fault(
        &self,
        site: crate::LifecycleFaultSite,
    ) -> Result<(), RendererError> {
        let mut plan = self.lifecycle_fault.get();
        match super::resources::advance_lifecycle_fault_plan(&mut plan, site) {
            Some(error) => {
                self.lifecycle_fault.set(plan);
                Err(error)
            }
            None => {
                self.lifecycle_fault.set(plan);
                Ok(())
            }
        }
    }

    /// CA-01: records the creation of one corner pipeline group
    /// object (the group's staged layouts and pipelines — the
    /// census pair's creation half).
    pub(super) fn record_corner_pipeline_object(&self) {
        self.corner_pipeline_objects
            .set(self.corner_pipeline_objects.get() + 1);
    }

    /// CA-01: records the scoped owner's release of one corner
    /// pipeline group object (the census pair's destruction half).
    pub(super) fn record_corner_pipeline_object_free(&self) {
        self.corner_pipeline_object_frees
            .set(self.corner_pipeline_object_frees.get() + 1);
    }

    /// CA-11: records one staged arena-carve replacement (the scoped
    /// mapped-buffer owner's creation half).
    pub(super) fn record_arena_replacement_staged(&self) {
        self.arena_replacements
            .set(self.arena_replacements.get() + 1);
    }

    /// CA-11: records the scoped owner's release of one staged
    /// arena-carve replacement (the destruction half).
    pub(super) fn record_arena_replacement_released(&self) {
        self.arena_replacement_frees
            .set(self.arena_replacement_frees.get() + 1);
    }

    /// Arms a one-shot acquire-out-of-date injection (finding 6's
    /// verification knob — the driver-forced
    /// `VK_ERROR_OUT_OF_DATE_KHR` acquire path, unreachable from the
    /// test API otherwise). Diagnostic-only, test-only: the plan is
    /// consumed at the first acquire site of the next frame so the
    /// retry acquire inside the out-of-date arm is structurally
    /// real.
    pub(crate) fn set_acquire_out_of_date(&self) {
        self.acquire_out_of_date_armed.set(true);
    }

    /// Returns and disarms the one-shot acquire-out-of-date plan.
    /// `true` exactly once after `set_acquire_out_of_date`, then
    /// `false` until the next arm. The `Cell::replace(false)` pattern
    /// ensures consumption in a single frame.
    pub(crate) fn take_acquire_out_of_date(&self) -> bool {
        self.acquire_out_of_date_armed.replace(false)
    }

    /// Arms the one-shot acquire DEVICE-LOSS injection (CA-13's
    /// verification knob — F13/A14: the `VK_ERROR_DEVICE_LOST`
    /// acquire path, unreachable from the test API otherwise; real
    /// device removal stays a separate validation question, the
    /// audit's own boundary). Diagnostic-only, test-only: consumed
    /// at the FIRST acquire site of the next frame, where the
    /// generic error arm converts it through [`RendererError::vk`]
    /// into the typed [`RendererError::DeviceLost`] — the faithful
    /// driver contract (DEVICE_LOST means no image was acquired),
    /// the same argument as the out-of-date knob.
    pub(crate) fn set_acquire_device_lost(&self) {
        self.acquire_device_lost_armed.set(true);
    }

    /// Returns and disarms the one-shot acquire device-loss plan.
    /// `true` exactly once after `set_acquire_device_lost`, then
    /// `false` until the next arm.
    pub(crate) fn take_acquire_device_lost(&self) -> bool {
        self.acquire_device_lost_armed.replace(false)
    }

    /// CA-12 (F12): the pose arena's binding-5 descriptor facts,
    /// read once at construction for the shared representable-
    /// capacity validation
    /// ([`crate::config::ArenaBudgets::validate`]): the
    /// `STORAGE_BUFFER_DYNAMIC` range ceiling
    /// (`maxStorageBufferRange`) and offset-alignment requirement
    /// (`minStorageBufferOffsetAlignment`) the pose carve's per-slot
    /// stride must fit. SAFETY: querying the live physical device
    /// this context was built on (the corner's own build does the
    /// same).
    pub(crate) fn pose_binding_limits(&self) -> (u64, u64) {
        // L3h: the query rides our instance chain (the wrapper carries
        // the unsafe inside — the fn doc's contract: querying the live
        // physical device this context was built on; the handles are
        // the context's own, alive for the call — the manifest's
        // Lifetime invariant). The context's physical-device field is
        // the ffi transcription, so the query reads it directly.
        let limits = self
            .ffi_instance()
            .get_physical_device_properties(self.physical_device)
            .limits;
        (
            u64::from(limits.max_storage_buffer_range),
            limits.min_storage_buffer_offset_alignment.max(1),
        )
    }

    /// Create a target image, incrementing the creation counter on
    /// success. The caller's `what` string is used for error
    /// reporting. SAFETY: callers pass valid image create info for
    /// this device and own the returned image.
    pub(super) unsafe fn create_target_image(
        &self,
        info: &types::ImageCreateInfo,
        what: &str,
    ) -> Result<types::Image, RendererError> {
        // The wrapper carries the call's unsafe contract; the caller
        // owns the fresh image from creation.
        let image = self
            .ffi_device()
            .create_image(info)
            .map_err(|error| RendererError::vk(error, what))?;
        self.target_images.set(self.target_images.get() + 1);
        Ok(image)
    }

    /// Create a target image view, incrementing the creation counter
    /// on success. SAFETY: callers pass valid view create info for
    /// this device and own the returned view.
    pub(super) unsafe fn create_target_image_view(
        &self,
        info: &types::ImageViewCreateInfo,
        what: &str,
    ) -> Result<types::ImageView, RendererError> {
        // The wrapper carries the call's unsafe contract; the caller
        // owns the fresh view from creation.
        let view = self
            .ffi_device()
            .create_image_view(info)
            .map_err(|error| RendererError::vk(error, what))?;
        self.target_image_views
            .set(self.target_image_views.get() + 1);
        Ok(view)
    }

    /// Create a target framebuffer, incrementing the creation counter
    /// on success. SAFETY: callers pass valid framebuffer create info
    /// for this device and own the returned framebuffer.
    pub(super) unsafe fn create_target_framebuffer(
        &self,
        info: &types::FramebufferCreateInfo,
        what: &str,
    ) -> Result<types::Framebuffer, RendererError> {
        // The wrapper carries the call's unsafe contract; the caller
        // owns the fresh framebuffer from creation.
        let framebuffer = self
            .ffi_device()
            .create_framebuffer(info)
            .map_err(|error| RendererError::vk(error, what))?;
        self.target_framebuffers
            .set(self.target_framebuffers.get() + 1);
        Ok(framebuffer)
    }

    /// Allocate target memory, incrementing BOTH the target memory
    /// counter AND the device_memory counter (so device_memory stays
    /// complete renderer-wide). SAFETY: callers pass valid memory
    /// allocate info for this device and own the returned memory.
    pub(super) unsafe fn allocate_target_memory(
        &self,
        info: &types::MemoryAllocateInfo,
        what: &str,
    ) -> Result<types::DeviceMemory, RendererError> {
        // SAFETY: callers pass allocation info for this device and
        // own the returned memory.
        match unsafe { self.allocate_memory(info) } {
            Ok(memory) => {
                self.target_memories.set(self.target_memories.get() + 1);
                Ok(memory)
            }
            Err(result) => Err(RendererError::vk(result, what)),
        }
    }

    /// Destroy a target image, incrementing the destruction counter.
    /// The caller must own the image. This is called on every
    /// destruction path since release always drains owned vectors.
    pub(super) unsafe fn destroy_target_image(&self, image: types::Image) {
        // SAFETY: the fn doc's contract — the caller owns the image,
        // and the owning-vector discipline releases every drained
        // handle exactly once; the counter below records this one.
        // The caller's handle is the ffi transcription; the destroy
        // rides our chain directly (the wrapper carries the unsafe
        // inside).
        self.ffi_device().destroy_image(image);
        self.target_image_frees
            .set(self.target_image_frees.get() + 1);
    }

    /// Destroy a target image view, incrementing the destruction
    /// counter.
    pub(super) unsafe fn destroy_target_image_view(&self, view: types::ImageView) {
        // SAFETY: the fn doc's contract — the caller owns the view;
        // exactly-once by the owning-vector discipline (the image
        // helper's own argument). As destroy_target_image's note: the
        // L3h edge conversion + our chain.
        self.ffi_device().destroy_image_view(view);
        self.target_view_frees.set(self.target_view_frees.get() + 1);
    }

    /// Destroy a target framebuffer, incrementing the destruction
    /// counter.
    pub(super) unsafe fn destroy_target_framebuffer(&self, framebuffer: types::Framebuffer) {
        // SAFETY: the fn doc's contract — the caller owns the
        // framebuffer; exactly-once by the owning-vector discipline.
        // As destroy_target_image's note: the L3h edge conversion + our
        // chain.
        self.ffi_device().destroy_framebuffer(framebuffer);
        self.target_framebuffer_frees
            .set(self.target_framebuffer_frees.get() + 1);
    }

    /// Free target memory, incrementing the destruction counter.
    pub(super) unsafe fn free_target_memory(&self, memory: types::DeviceMemory) {
        // SAFETY: the fn doc's contract — the caller owns the
        // memory; exactly-once by the owning-vector discipline.
        // As destroy_target_image's note: the L3h edge conversion + our
        // chain.
        self.ffi_device().free_memory(memory);
        self.target_memory_frees
            .set(self.target_memory_frees.get() + 1);
    }

    /// Allocates the skinned family's PASS-INDEPENDENT resources on
    /// the first populated frame EVER (the same lazy discipline as
    /// the pipeline states, one level up in ownership: the state
    /// lives HERE, at device lifetime, so every pipeline generation
    /// inherits it and a replacement never re-creates it). The
    /// unpopulated path pays nothing.
    ///
    /// Since P5 §1.3 (A11/R1) the pose carve is DEMAND-SIZED under
    /// the configured cap: the first populated frame carves
    /// `max(64, first-demand)` blocks (pow2, clamped to the cap),
    /// and a later frame whose pose-block supply exceeds the carve
    /// (still under the cap) grows it once through
    /// [`SkinnedRetained::ensure_capacity`] — the device-lifetime
    /// tier's `device_wait_idle` re-ensure, counted on the arena
    /// counter. `required` is this frame's block demand (the frame
    /// plan's `pose_demand_blocks`).
    pub(crate) fn ensure_skinned_retained(
        &mut self,
        required_blocks: u32,
        cap: u32,
        step: crate::resource_growth::ArenaStep,
        window: &mut super::pipelines::GrowthWindow<'_>,
    ) -> Result<(), RendererError> {
        // The growth dispatch: take the retained state out so the
        // growth path can borrow the context (its device, its
        // counters) beside the &mut state — put back on BOTH arms
        // (the growth path is failure-atomic: it creates the new
        // buffer before the old one dies, so an error leaves the
        // prior state exactly as it was). R10: the GROWTH target is
        // the pure plan's step (the same quantum the inline
        // computation produced at the base — the model's
        // reservation-equals-the-sums oracle); the CREATE arm below
        // keeps its own documented floor formula.
        if let Some(mut retained) = self.skinned_retained.take() {
            let target = step.target().unwrap_or_else(|| retained.blocks_capacity());
            let result = retained.ensure_capacity(self, target, window);
            self.skinned_retained = Some(retained);
            return result;
        }
        let corner = self.corner.as_ref().ok_or_else(|| {
            RendererError::Vulkan("skinned proxy requires an attached scene".into())
        })?;
        // The carve's first demand: the quantum's floor applies (an
        // empty pose supply still carves the floor so the binding-5
        // vertex input always has a live buffer — a populated frame
        // with no npc blocks yet draws zero npc instances, never
        // binds a null buffer). The creation floor is 1 block: a
        // degenerate zero-cap config refuses every non-empty pose
        // supply at the CAP while the empty supply keeps a valid
        // (704 B, 16-aligned) buffer — a zero-sized VkBuffer is
        // spec-invalid, never created. (CA-12: `cap` is the
        // construction-VALIDATED u32 — device-checked against the
        // binding-5 range/alignment at `Renderer::new`.)
        let capacity = crate::config::arena_capacity_for(0, required_blocks.max(1), cap).max(1);
        let retained = skinned_draw::SkinnedRetained::new(self, corner, capacity)?;
        self.skinned_retained = Some(retained);
        Ok(())
    }

    /// P5 §1.6 (A11/R1): records one arena growth event (a carve
    /// RE-CREATION at a larger size — see the field's doc). Called
    /// by the three growth paths only, after the replacement
    /// committed.
    pub(crate) fn record_arena_growth(&self) {
        self.arena_growth_events
            .set(self.arena_growth_events.get() + 1);
    }

    /// T02 §2.3: mints the next resource epoch — called at exactly
    /// the sites that publish a mapped carve's IDENTITY (the carve's
    /// initial creation and each growth-commit replacement; the
    /// pipeline-replacement path assigns fresh epochs because the
    /// replacement carves are fresh publications). The first minted
    /// epoch is 1: the stamps' 0 means UNKNOWN and can never equal a
    /// minted epoch, so a fresh carve can never inherit a stamp.
    pub(crate) fn mint_resource_epoch(&self) -> u64 {
        let next = self.resource_epochs.get() + 1;
        self.resource_epochs.set(next);
        next
    }

    /// Full teardown in manifest order (assumes swapchain/pipelines/frames
    /// were already destroyed by the owning Renderer).
    pub(crate) fn destroy(&mut self) {
        // R4: the residency cache goes ABANDON-FIRST — every cache-aware
        // destroy below switches to the abandon-release ledger (one
        // device destroy per shared identity — the re-bind clones and
        // their originals share handles), and the thread bookmark
        // releases (ptr-equality — a shadowing context is never
        // unregistered by this one). The state is BORROWED, never
        // taken: the corner destroy that follows still consults it
        // through `residency_state()` (a take would leave every
        // destroy raw — the clones' shared handles destroyed twice).
        if let Some(state) = self.residency.as_ref() {
            state.borrow_mut().abandon();
            crate::residency::unregister_trace(state);
        }
        // The retained skinned state FIRST (reverse creation order:
        // the corner exists from construction, the retained state
        // from the first populated frame). Valid because every
        // PipelineState — whose skinned pipelines read these objects
        // — was already destroyed by the owning Renderer
        // (Renderer::drop: frames → swapchain → pipes.destroy →
        // ctx.destroy).
        if let Some(mut retained) = self.skinned_retained.take() {
            retained.release(self);
        }
        if let Some(corner) = self.corner.take() {
            corner.destroy(self);
        }
        // §3.1: the resident unlit static range releases beside the
        // corner (the same device-lifetime ownership — every
        // PipelineState whose region pass drew it was already
        // destroyed by the owning Renderer).
        if let Some(statics) = self.region_statics.take() {
            statics.release(self);
        }
        std::mem::take(&mut self.descriptors).destroy(self);
        std::mem::take(&mut self.samplers).destroy(self);
        std::mem::take(&mut self.texture).destroy(self);
        // The staging pool LAST of the resource owners (reverse
        // creation order: its backing may carry the atlas/attach
        // batches staged through it, and its teardown idles the
        // device first when anything is still in flight — the
        // stuck-fence protocol; see [`super::staging`]). Valid after
        // every state above: no pool region outlives its batch.
        // Taken out of the context first so the pool's `&mut` and
        // the context's `&` never alias.
        let mut staging = std::mem::take(&mut self.staging);
        staging.get_mut().destroy(self);
        // T03 §3.2: the quarantined scenes release AFTER the staging
        // pool's teardown — its classified idle (which ran above if
        // anything was in flight) or the completed retirements prove
        // no pending submission reads these resources; the corner
        // they bound was already released above if it was live.
        while !self.quarantined_scenes.is_empty() {
            self.release_quarantined_scene();
        }
        // The teardown manifest keeps its order; the messenger + the
        // surface route through OUR loaders with their transcription
        // handles directly, and the pipeline cache, the device, and the
        // instance ride OUR chain TOO (L3h — the last three
        // ash-veneer rungs flipped; the same raw handles, the same
        // loader pointers our tables loaded). Each object is still
        // destroyed EXACTLY ONCE by its manifest rung — the
        // Drop/destroy ownership artifact is
        // `docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md#vulkan-ownership-and-seams`.
        if self.messenger != types::DebugUtilsMessengerEXT::null() {
            // SAFETY: the live instance + the messenger this context
            // created (the field's non-null guard — the optional-
            // capability law's witness); the raw-handle conversion is
            // value-identical (the registry's u64 handle).
            self.debug_utils
                .destroy_debug_utils_messenger(self.messenger);
            self.messenger = types::DebugUtilsMessengerEXT::null();
        }
        // The destruction-order manifest (vulkan.rs) — the owning
        // Renderer idled the device and destroyed the frame,
        // swapchain, and pipeline states before calling here (its
        // Drop's ladder: frames → swapchain → pipes → ctx); each
        // handle below is this context's own field, released
        // exactly once in manifest order — the pipeline cache (a
        // device object, before the device), the device, the surface
        // (before the instance), the instance last. The wrappers
        // carry the unsafe inside (the manifest's Lifetime invariant:
        // every handle is the context's own and live).
        {
            // The pipeline cache is a device object: released before
            // the device, after every pipeline state that used it
            // (destroyed by the owning Renderer before this teardown).
            // The field is the ffi transcription; the rung is direct.
            self.ffi_device()
                .destroy_pipeline_cache(self.pipeline_cache);
            self.ffi_device().destroy_device();
            // The surface destroy through OUR loader with the
            // transcription handle directly; the surface is an instance
            // child released before `destroy_instance` (the manifest's
            // Lifetime invariant).
            self.surface_loader.destroy_surface(self.surface);
            self.ffi_instance().destroy_instance();
        }
    }
}

/// Instance-creation extension plan (Mac 2, change A; corrected per the
/// Mac 2 review follow-up A): the enabled extension list is **derived**
/// from three components rather than stored — SDL's driver-required
/// extensions (deduplicated, first occurrence first), the
/// portability-enumeration decision, and validation-**added**
/// debug-utils state. Derivation makes the review's correctness
/// properties structural: no input can produce a duplicate entry, and
/// `without_validation` clears only validation-added state, so an
/// SDL-required extension (including an SDL-required
/// `VK_EXT_debug_utils`) can never be removed by the fallback. The
/// Mac 0-era `pop()` ordering hazard and the name-filter hazard are
/// both eliminated by construction.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InstanceExtensionPlan {
    /// SDL's driver-required extensions, deduplicated, first occurrence
    /// first — never removed by any later state change.
    sdl_required: Vec<String>,
    /// `VK_KHR_portability_enumeration` is enabled — appended at
    /// creation time unless SDL itself required it; the instance must
    /// set `ENUMERATE_PORTABILITY_KHR`.
    portability_enumeration: bool,
    /// Validation-added `VK_EXT_debug_utils` state — appended at
    /// creation time unless SDL itself required it; the only component
    /// the validation fallback clears.
    validation: bool,
}

impl InstanceExtensionPlan {
    /// SDL's required list is deduplicated (first occurrence first);
    /// the loader's advertised extensions enable portability
    /// enumeration unless SDL already required it; validation wanting
    /// adds debug-utils state.
    fn select(
        sdl_required: &[String],
        loader_advertised: &[String],
        want_validation: bool,
    ) -> InstanceExtensionPlan {
        let portability = PORTABILITY_ENUMERATION_EXTENSION_NAME
            .to_string_lossy()
            .into_owned();
        let advertised = loader_advertised.contains(&portability);
        let sdl_requires_portability = sdl_required.contains(&portability);
        // THE OFFSCREEN-SURFACE PARITY (the local-lavapipe
        // corrective): SDL's offscreen driver advertises
        // VK_EXT_headless_surface itself on Linux, but on Windows
        // it names no window-system surface at all - starving the
        // instance of the only surface path an offscreen window
        // can use (the surface path's offscreen branch then fails
        // with "VK_EXT_headless_surface extension is not enabled").
        //
        // THE SIGN-OFF REVIEW'S FINDING 23 CORRECTIVE, two parts:
        // (1) THE PREREQUISITE - VK_EXT_headless_surface DEPENDS on
        // VK_KHR_surface (the instance-extension dependency in its
        // specification): enabling headless alone produces an
        // invalid extension list the validation layer flags and a
        // lenient driver might still accept - the plan now enables
        // BOTH, each exactly once, whenever it adds the headless
        // one, and adds NEITHER when the loader cannot supply the
        // prerequisite (a loader advertising headless without
        // KHR_surface is itself malformed - the honest behavior is
        // the SDL list untouched, the surface path failing visibly
        // at creation, never a spec-invalid instance).
        // (2) THE PLATFORM CONDITION - the pre-corrective substring
        // test (`e.contains("surface")`) let SDL's GENERIC
        // VK_KHR_surface alone satisfy it, blocking the fallback
        // for a list that names no PLATFORM surface (no
        // win32/metal/xlib/wayland/android/headless backend) - the
        // driver-less generic name cannot create any window
        // surface. The condition now requires an actual platform
        // backend extension; a windowed SDL list is never touched,
        // and a real-GPU loader that lacks the headless extension
        // is unchanged.
        // The correct extension for macOS is VK_EXT_metal_surface.
        // VK_KHR_metal_surface does not exist (removed by the P1-B09 fix).
        // VK_MVK_macos_surface is deprecated and superseded by
        // VK_EXT_metal_surface (2020-07-31), but it IS a real extension
        // name legacy MoltenVK loaders advertise — it stays in the list so
        // a legacy windowed macOS list is still classified as having a
        // platform surface and never receives the headless fallback.
        // VK_KHR_display_surface does not exist; display WSI is
        // VK_KHR_display (which provides vkCreateDisplayPlaneSurfaceKHR),
        // a different name no SDL list carries, so no entry is needed here.
        const PLATFORM_SURFACE_EXTENSIONS: &[&str] = &[
            "VK_KHR_win32_surface",
            "VK_KHR_xlib_surface",
            "VK_KHR_xcb_surface",
            "VK_KHR_wayland_surface",
            "VK_KHR_android_surface",
            "VK_EXT_metal_surface",
            "VK_EXT_headless_surface",
            "VK_MVK_macos_surface",
            "VK_GGP_stream_descriptor_surface",
            "VK_NN_vi_surface",
            "VK_FUCHSIA_imagepipe_surface",
            "VK_QNX_screen_surface",
        ];
        let headless = "VK_EXT_headless_surface".to_string();
        let khr_surface = "VK_KHR_surface".to_string();
        let mut required: Vec<String> = sdl_required.to_vec();
        let has_platform_surface = required
            .iter()
            .any(|e| PLATFORM_SURFACE_EXTENSIONS.contains(&e.as_str()));
        let can_supply_prerequisite =
            required.contains(&khr_surface) || loader_advertised.contains(&khr_surface);
        if !has_platform_surface && loader_advertised.contains(&headless) && can_supply_prerequisite
        {
            if !required.contains(&khr_surface) {
                required.push(khr_surface);
            }
            if !required.contains(&headless) {
                required.push(headless);
            }
        }
        InstanceExtensionPlan {
            sdl_required: dedup_keep_first(&required),
            portability_enumeration: advertised || sdl_requires_portability,
            validation: want_validation,
        }
    }

    /// The enabled extension list in creation order: SDL-required
    /// (deduplicated) first, then portability enumeration when enabled
    /// and not already required, then the validation-added debug-utils
    /// extension when wanted and not already required. No duplicates by
    /// construction.
    fn extensions(&self) -> Vec<String> {
        let mut extensions = self.sdl_required.clone();
        let portability = PORTABILITY_ENUMERATION_EXTENSION_NAME
            .to_string_lossy()
            .into_owned();
        if self.portability_enumeration && !extensions.contains(&portability) {
            extensions.push(portability);
        }
        if self.validation {
            let debug_utils = DEBUG_UTILS_EXTENSION_NAME.to_string_lossy().into_owned();
            if !extensions.contains(&debug_utils) {
                extensions.push(debug_utils);
            }
        }
        extensions
    }

    /// Validation fallback: clear the validation-ADDED component only —
    /// SDL-required entries (including an SDL-required debug-utils) and
    /// the portability decision are untouched, so the instance flag
    /// survives too.
    fn without_validation(&self) -> InstanceExtensionPlan {
        InstanceExtensionPlan {
            sdl_required: self.sdl_required.clone(),
            portability_enumeration: self.portability_enumeration,
            validation: false,
        }
    }

    /// Instance flags derived from the same plan that produces the
    /// extension list — flag and extension cannot diverge in either
    /// creation attempt.
    fn create_flags(&self) -> types::InstanceCreateFlags {
        if self.portability_enumeration {
            types::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR
        } else {
            types::InstanceCreateFlags::empty()
        }
    }
}

/// First-occurrence deduplication of a name list (Mac 2 review
/// follow-up A): SDL's required list is authoritative but not
/// guaranteed duplicate-free.
fn dedup_keep_first(items: &[String]) -> Vec<String> {
    let mut unique: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        if !unique.contains(item) {
            unique.push(item.clone());
        }
    }
    unique
}

/// Owned CString copies of an extension list plus raw pointers into
/// them; the CStrings live as long as the pointers' use (both drop
/// together at the end of each creation attempt).
fn extension_name_pointers(extensions: &[String]) -> (Vec<CString>, Vec<*const core::ffi::c_char>) {
    let owned: Vec<CString> = extensions
        .iter()
        .map(|name| CString::new(name.as_str()).unwrap_or_default())
        .collect();
    let pointers = owned.iter().map(|c| c.as_ptr()).collect();
    (owned, pointers)
}

/// Device-extension capability scan (Mac 2, change B): which
/// policy-relevant extensions a candidate device advertises.
/// `VK_KHR_swapchain` stays mandatory for candidacy;
/// `VK_KHR_portability_subset` only parameterizes device creation — the
/// spec requires enabling it when advertised
/// (`VUID-VkDeviceCreateInfo-pProperties-04451`), which is why MoltenVK
/// device creation fails without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DeviceExtensionCapabilities {
    swapchain: bool,
    portability_subset: bool,
}

fn device_extension_capabilities(advertised: &[String]) -> DeviceExtensionCapabilities {
    let has = |name: &CStr| advertised.contains(&name.to_string_lossy().into_owned());
    DeviceExtensionCapabilities {
        swapchain: has(SWAPCHAIN_EXTENSION_NAME),
        portability_subset: has(PORTABILITY_SUBSET_EXTENSION_NAME),
    }
}

/// Device-extension selection for the chosen device (Mac 2, change B):
/// swapchain always; portability subset only when advertised. The
/// single source for device creation — no second selection path.
fn select_device_extensions(portability_subset: bool) -> Vec<&'static CStr> {
    let mut extensions = vec![SWAPCHAIN_EXTENSION_NAME];
    if portability_subset {
        extensions.push(PORTABILITY_SUBSET_EXTENSION_NAME);
    }
    extensions
}

/// Candidate selection; the result carries the chosen device's
/// portability-subset capability alongside the queue family (Mac 2,
/// change B) — an extension of the existing tuple, not a divergent
/// selection path.
///
/// RENDER-04 (nov29audit): every enumeration/query the ladder issues
/// is fail-closed — the first non-success Vulkan result aborts
/// selection as [`RendererError::DeviceSelection`] (the failed step
/// named verbatim + the result), never swallowed into a skipped
/// device or the caller's generic no-device refusal; `Ok(None)`
/// stays the true no-qualifying-device case. The pre-fix ladder
/// swallowed all four (`.ok()?`, `.unwrap_or(false)`,
/// `.unwrap_or_default()` twice), so a driver-level failure was
/// indistinguishable from a headless machine and an ICD crashing one
/// query silently dropped an otherwise-fine GPU.
fn pick_physical_device(
    instance: &FfiInstance,
    surface_loader: &SurfaceLoader,
    surface: types::SurfaceKHR,
) -> Result<Option<(types::PhysicalDevice, u32, bool)>, RendererError> {
    // The ladder's queries ride OUR Instance + SurfaceLoader (the
    // wrappers carry the FFI contract — the unsafe lives inside them,
    // SAFETY-commented at the call); the returned device handles are
    // plain copies valid while the instance lives (the manifest's
    // Lifetime invariant), and the failure is typed below (RENDER-04's
    // fail-closed ladder).
    let devices = instance
        .enumerate_physical_devices()
        .map_err(|error| device_query_failed("enumerate_physical_devices", error))?;
    let mut best: Option<(u64, types::PhysicalDevice, u32, bool)> = None;
    for device in devices {
        // The properties + family list are plain copies (the candidacy
        // scan's inputs).
        let properties = instance.get_physical_device_properties(device);
        let score = match properties.device_type {
            types::PhysicalDeviceType::DISCRETE_GPU => 100,
            types::PhysicalDeviceType::INTEGRATED_GPU => 10,
            _ => 1,
        };
        let families = instance.get_physical_device_queue_family_properties(device);
        let mut chosen_family = None;
        for (index, family) in families.iter().enumerate() {
            if family.queue_flags.contains(types::QueueFlags::GRAPHICS) {
                // The surface query's failure is typed at the map below
                // (the fail-closed ladder); the surface handle is the
                // caller's live one (the manifest's Lifetime invariant).
                let presents = surface_loader
                    .get_physical_device_surface_support(device, index as u32, surface)
                    .map_err(|error| {
                        device_query_failed("get_physical_device_surface_support", error)
                    })?;
                if presents {
                    chosen_family = Some(index as u32);
                    break;
                }
            }
        }
        let Some(family) = chosen_family else {
            continue;
        };
        let advertised: Vec<String> =
            // The extension properties are a plain copy (the failure
            // typed at the map below), and each name read in the map is
            // a spec-guaranteed NUL-terminated string property inside
            // that copy.
            instance
                .enumerate_device_extension_properties(device)
                .map_err(|error| {
                    device_query_failed("enumerate_device_extension_properties", error)
                })?
                .iter()
                .map(|property| {
                    // SAFETY: the extension-name array is a Vulkan
                    // string property — spec-guaranteed NUL-
                    // terminated within its fixed size — inside the
                    // copy the enumeration above returned.
                    unsafe { CStr::from_ptr(property.extension_name.as_ptr()) }
                        .to_string_lossy()
                        .into_owned()
                })
                .collect();
        // Mac 2, change B: swapchain stays mandatory; portability subset
        // is recorded for device creation, not for candidacy.
        let capabilities = device_extension_capabilities(&advertised);
        if !capabilities.swapchain {
            continue;
        }
        // The caller's live handles; the failure is typed at the map
        // below (the fail-closed ladder); an empty offering skips the
        // candidate.
        let formats = surface_loader
            .get_physical_device_surface_formats(device, surface)
            .map_err(|error| device_query_failed("get_physical_device_surface_formats", error))?;
        if formats.is_empty() {
            continue;
        }
        if best.is_none_or(|(best_score, _, _, _)| score > best_score) {
            best = Some((score, device, family, capabilities.portability_subset));
        }
    }
    Ok(best.map(|(_, device, family, portability_subset)| (device, family, portability_subset)))
}

/// RENDER-04: the fail-closed mapping for a failed selection query —
/// the step (the verbatim Vulkan call the ladder issued) rides the
/// typed [`RendererError::DeviceSelection`] arm alongside the result.
/// The result conversion is the typed seam (design §9): both Result
/// shapes are the registry's i32 codes (the L2a parity battery pins the
/// variant values); the arm carries the ffi transcription for its
/// Display/Debug consumers.
fn device_query_failed(step: &'static str, error: types::Result) -> RendererError {
    RendererError::DeviceSelection { step, error }
}

/// Picks the surface format (BGRA8_UNORM + sRGB non-linear preferred — the
/// classic 24-bit surface). Called once before pipelines, which bake the
/// format into the render pass; recreation re-picks and rebuilds if it
/// changed (rare).
///
/// G5 (audit R2): the pick routes through the CONTRACT LADDER
/// (`textures::surface_format_decision`) — the supported (format,
/// color space) pairs are explicit, each carrying exactly one display
/// transfer (`textures::display_transfer_for`; the plain-UNORM pair's
/// transfer is post.wgsl's `presentation_encode`), and an offering
/// with no supported pair REFUSES fail-visibly (naming what was
/// offered and the follow-up arms) instead of taking the first
/// available format. On the classic window surface the pick is
/// UNCHANGED: B8G8R8A8_UNORM + SRGB_NONLINEAR, wherever it sits in
/// the list.
pub(crate) fn pick_surface_format(
    ctx: &VulkanContext,
) -> Result<(types::Format, types::ColorSpaceKHR), RendererError> {
    // The formats query rides OUR SurfaceLoader (L3f — the ash
    // `surface_ext` loader that served this site died with seam 3's
    // collapse; the wrapper carries the FFI contract). The offered
    // pairs and the chosen pair are the decision function's ffi
    // currency; the context's physical_device/surface fields are the
    // same transcription, so every handoff here is direct.
    let formats = ctx
        .surface_loader
        .get_physical_device_surface_formats(ctx.physical_device, ctx.surface)
        .map_err(|error| RendererError::vk(error, "surface formats"))?;
    let offered: Vec<(types::Format, types::ColorSpaceKHR)> = formats
        .iter()
        .map(|format| (format.format, format.color_space))
        .collect();
    let (format, color_space, _transfer) = super::textures::surface_format_decision(&offered)?;
    Ok((format, color_space))
}

/// Depth format aspect flags for a given Vulkan format.
///
/// D32_SFLOAT and D16_UNORM → `DEPTH`
/// D24_UNORM_S8_UINT → `DEPTH | STENCIL`
/// Other formats → `COLOR` (only valid where the caller knows the format
/// is a depth format and the caller is responsible for ensuring this).
///
/// Pure function — unit-testable without a GPU.
pub(crate) fn depth_aspect(format: types::Format) -> types::ImageAspectFlags {
    match format {
        types::Format::D32_SFLOAT | types::Format::D16_UNORM => types::ImageAspectFlags::DEPTH,
        types::Format::D24_UNORM_S8_UINT => {
            types::ImageAspectFlags::DEPTH | types::ImageAspectFlags::STENCIL
        }
        // For color images and depth formats we don't explicitly handle,
        // COLOR is the safe default (the caller must not pass a depth
        // format this doesn't cover).
        _ => types::ImageAspectFlags::COLOR,
    }
}

#[cfg(test)]
mod depth_format_tests {
    use super::depth_aspect;
    use super::types;

    #[test]
    fn d32_sfloat_uses_depth_aspect() {
        assert_eq!(
            depth_aspect(types::Format::D32_SFLOAT),
            types::ImageAspectFlags::DEPTH
        );
    }

    #[test]
    fn d24_unorm_s8_uint_uses_depth_stencil_aspect() {
        assert_eq!(
            depth_aspect(types::Format::D24_UNORM_S8_UINT),
            types::ImageAspectFlags::DEPTH | types::ImageAspectFlags::STENCIL
        );
    }

    #[test]
    fn d16_unorm_uses_depth_aspect() {
        assert_eq!(
            depth_aspect(types::Format::D16_UNORM),
            types::ImageAspectFlags::DEPTH
        );
    }

    #[test]
    fn color_formats_use_color_aspect() {
        assert_eq!(
            depth_aspect(types::Format::B8G8R8A8_UNORM),
            types::ImageAspectFlags::COLOR
        );
    }
}

/// Depth format for the graphics device; chosen **once per renderer** and
/// shared by the render pass and every depth attachment, so they cannot
/// drift apart (corrective finding F).
///
/// Uses the preference to override the negotiated pick only if the device's
/// optimal tiling supports the forced format; otherwise falls back to the
/// negotiated pick. Never creates an invalid device state — including the
/// none-supported edge (RENDER-03, nov29audit): a device whose optimal
/// tiling supports none of the three probed formats refuses typed
/// ([`RendererError::NoDepthFormat`]) instead of the pre-fix unchecked
/// D16_UNORM final arm. The refusal decision itself is
/// `config::negotiate_depth_format` (pure, unit-witnessed without a GPU).
pub(crate) fn pick_depth_format(
    instance: &FfiInstance,
    physical_device: types::PhysicalDevice,
    preference: DepthFormatPreference,
) -> Result<types::Format, RendererError> {
    // Query support for each format once for the fallback logic. L3h:
    // the probes ride OUR instance wrapper (the wrapper carries the
    // unsafe inside — the caller's live instance + physical device, the
    // manifest's Lifetime invariant; the three reads are plain copies
    // feeding the pure negotiation below). The physical-device handle
    // and the negotiated/returned format are all the ffi transcription;
    // config's pure negotiation shares that currency (the type-literal
    // residue flipped with this sweep).
    let supports_d32 = instance
        .get_physical_device_format_properties(physical_device, types::Format::D32_SFLOAT)
        .optimal_tiling_features
        .contains(types::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT);
    let supports_d24_s8 = instance
        .get_physical_device_format_properties(physical_device, types::Format::D24_UNORM_S8_UINT)
        .optimal_tiling_features
        .contains(types::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT);
    let supports_d16 = instance
        .get_physical_device_format_properties(physical_device, types::Format::D16_UNORM)
        .optimal_tiling_features
        .contains(types::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT);

    // The negotiated pick (D32 > D24_S8 > D16), REFUSED typed when the
    // device supports none of the three — the pure decision in
    // `config::negotiate_depth_format` (RENDER-03; the pre-fix final
    // arm returned D16_UNORM unchecked on this edge).
    let negotiated =
        crate::config::negotiate_depth_format(supports_d32, supports_d24_s8, supports_d16)
            .ok_or(RendererError::NoDepthFormat)?;
    // Resolve the preference: use the forced format only if supported.
    Ok(crate::config::resolve_depth_format(
        preference,
        supports_d24_s8,
        supports_d16,
        negotiated,
    ))
}

/// Safe-to-call device idle used by the renderer's ordered teardown.
pub(crate) fn device_idle(ctx: &VulkanContext) -> Result<(), RendererError> {
    // L3h: the wait rides our chain (the wrapper carries the unsafe
    // inside — the device handle is the context's own and live; the
    // wait is the destruction-order ladder's own drain, the manifest
    // running it before every destroy/recreate). The error converts at
    // the choke point (value-identical raw seam) and is classified
    // through `RendererError::vk` (a device loss surfaces typed).
    ctx.ffi_device()
        .device_wait_idle()
        .map_err(|error| RendererError::vk(error, "device_wait_idle"))
}

#[cfg(test)]
mod policy_tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    /// RENDER-11: the synchronization-features pNext chains only on
    /// the layer's OWN advertisement of VK_EXT_validation_features —
    /// fail-closed on the claim. An empty list (the layer absent,
    /// unenumerable, or too old) and a list without the extension
    /// both refuse the chaining; instance-creation success alone
    /// never sets the flag.
    #[test]
    fn sync_features_chain_only_when_the_layer_advertises_the_extension() {
        assert!(layer_advertises_validation_features(&strings(&[
            "VK_EXT_validation_features"
        ])));
        assert!(!layer_advertises_validation_features(&[]));
        assert!(!layer_advertises_validation_features(&strings(&[
            "VK_EXT_validation_cache",
            "VK_EXT_debug_report",
        ])));
    }

    #[test]
    fn portability_enumeration_enabled_with_flag_when_advertised() {
        let plan = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface", "VK_EXT_metal_surface"]),
            &strings(&[
                "VK_KHR_surface",
                "VK_KHR_portability_enumeration",
                "VK_EXT_debug_utils",
            ]),
            false,
        );
        assert!(plan.portability_enumeration);
        assert_eq!(
            plan.create_flags().as_raw(),
            types::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR.as_raw()
        );
        assert_eq!(
            plan.extensions(),
            strings(&[
                "VK_KHR_surface",
                "VK_EXT_metal_surface",
                "VK_KHR_portability_enumeration",
            ])
        );
    }

    #[test]
    fn portability_enumeration_absent_keeps_existing_behavior() {
        let plan = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface", "VK_EXT_headless_surface"]),
            &strings(&["VK_KHR_surface", "VK_EXT_debug_utils"]),
            false,
        );
        assert!(!plan.portability_enumeration);
        assert_eq!(
            plan.create_flags().as_raw(),
            types::InstanceCreateFlags::empty().as_raw()
        );
        assert_eq!(
            plan.extensions(),
            strings(&["VK_KHR_surface", "VK_EXT_headless_surface"])
        );
    }

    #[test]
    fn offscreen_sdl_without_a_surface_gets_headless_from_the_loader() {
        // THE WINDOWS OFFSCREEN PARITY: SDL's offscreen driver on
        // Windows names no window-system surface; the loader
        // (lavapipe) offers the headless one - the plan must add
        // BOTH it and its VK_KHR_surface prerequisite, each exactly
        // once (the sign-off review's finding 23 corrective: the
        // pre-corrective plan enabled headless alone - an invalid
        // extension list under the extension's own dependency).
        let plan = InstanceExtensionPlan::select(
            &[],
            &strings(&["VK_KHR_surface", "VK_EXT_headless_surface"]),
            false,
        );
        assert_eq!(
            plan.extensions(),
            strings(&["VK_KHR_surface", "VK_EXT_headless_surface"])
        );
        // A windowed SDL list is never touched.
        let windowed = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface", "VK_KHR_win32_surface"]),
            &strings(&["VK_KHR_surface", "VK_EXT_headless_surface"]),
            false,
        );
        assert_eq!(
            windowed.extensions(),
            strings(&["VK_KHR_surface", "VK_KHR_win32_surface"])
        );
        // No loader offer, no addition (the real-GPU offscreen case
        // is unchanged - it still fails at the surface path, as
        // before).
        let gpu = InstanceExtensionPlan::select(&[], &strings(&["VK_KHR_surface"]), false);
        assert!(gpu.extensions().is_empty());
        // THE GENERIC-ONLY LIST (finding 23's second half): SDL
        // naming just the base VK_KHR_surface carries no platform
        // backend - the pre-corrective substring test let it block
        // the fallback; the platform condition now adds the
        // headless backend beside it.
        let generic_only = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface"]),
            &strings(&["VK_KHR_surface", "VK_EXT_headless_surface"]),
            false,
        );
        assert_eq!(
            generic_only.extensions(),
            strings(&["VK_KHR_surface", "VK_EXT_headless_surface"]),
            "the generic-only list gets the headless backend (no platform surface named)"
        );
        // A list that already carries headless is untouched (no
        // duplicate, the prerequisite already implied).
        let already_headless = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface", "VK_EXT_headless_surface"]),
            &strings(&["VK_KHR_surface", "VK_EXT_headless_surface"]),
            false,
        );
        assert_eq!(
            already_headless.extensions(),
            strings(&["VK_KHR_surface", "VK_EXT_headless_surface"])
        );
        // THE LOADER MISSING THE PREREQUISITE: a loader advertising
        // headless without KHR_surface is itself malformed - the
        // plan adds NEITHER (the SDL list untouched, the surface
        // path failing visibly at creation, never a spec-invalid
        // instance).
        let malformed_loader =
            InstanceExtensionPlan::select(&[], &strings(&["VK_EXT_headless_surface"]), false);
        assert!(
            malformed_loader.extensions().is_empty(),
            "no prerequisite, no headless - never an invalid extension list"
        );
    }

    #[test]
    fn sdl_required_extensions_preserved_without_duplicates() {
        // SDL's list keeps its order and content; portability enumeration
        // is appended exactly once even when the loader also advertises
        // it, and never appended on top of an SDL-required entry.
        let plan = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface", "VK_EXT_metal_surface"]),
            &strings(&["VK_KHR_portability_enumeration"]),
            false,
        );
        assert_eq!(
            plan.extensions(),
            strings(&[
                "VK_KHR_surface",
                "VK_EXT_metal_surface",
                "VK_KHR_portability_enumeration",
            ])
        );
        // Defensive: if SDL itself required the extension, it is not
        // duplicated — but the flag decision still holds.
        let already = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface", "VK_KHR_portability_enumeration"]),
            &strings(&["VK_KHR_portability_enumeration"]),
            false,
        );
        assert_eq!(
            already.extensions(),
            strings(&["VK_KHR_surface", "VK_KHR_portability_enumeration"])
        );
        assert!(already.portability_enumeration);
    }

    #[test]
    fn validation_fallback_keeps_portability_and_drops_only_debug_utils() {
        // Mac 2 authorization §4 hazard: the fallback must remove the
        // validation-only extension by name — never the portability
        // extension that precedes it — and the flag decision survives.
        let with = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface", "VK_EXT_metal_surface"]),
            &strings(&["VK_KHR_portability_enumeration"]),
            true,
        );
        assert!(with.validation);
        let without = with.without_validation();
        assert!(!without.validation);
        assert!(without.portability_enumeration);
        assert_eq!(
            without.create_flags().as_raw(),
            with.create_flags().as_raw()
        );
        assert_eq!(
            without.extensions(),
            strings(&[
                "VK_KHR_surface",
                "VK_EXT_metal_surface",
                "VK_KHR_portability_enumeration",
            ])
        );
    }

    #[test]
    fn validation_disabled_adds_no_debug_utils_extension() {
        let plan = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface"]),
            &strings(&["VK_KHR_portability_enumeration"]),
            false,
        );
        assert!(!plan.validation);
        assert!(
            !plan
                .extensions()
                .contains(&"VK_EXT_debug_utils".to_string())
        );
        // Fallback on a plan that never had validation is a no-op.
        assert_eq!(plan.without_validation(), plan);
    }

    #[test]
    fn device_portability_subset_enabled_only_when_advertised() {
        assert_eq!(
            select_device_extensions(true),
            vec![SWAPCHAIN_EXTENSION_NAME, PORTABILITY_SUBSET_EXTENSION_NAME]
        );
        assert_eq!(
            select_device_extensions(false),
            vec![SWAPCHAIN_EXTENSION_NAME]
        );
    }

    #[test]
    fn device_capability_scan_keeps_swapchain_mandatory() {
        // Swapchain absence disqualifies a device (candidacy enforces
        // the scan's verdict); portability subset alone neither
        // qualifies nor disqualifies — it only parameterizes creation.
        let neither = device_extension_capabilities(&strings(&["VK_KHR_maintenance1"]));
        assert!(!neither.swapchain);
        assert!(!neither.portability_subset);

        let both = device_extension_capabilities(&strings(&[
            "VK_KHR_swapchain",
            "VK_KHR_portability_subset",
            "VK_KHR_something_else",
        ]));
        assert!(both.swapchain);
        assert!(both.portability_subset);

        let subset_only = device_extension_capabilities(&strings(&["VK_KHR_portability_subset"]));
        assert!(!subset_only.swapchain);
        assert!(subset_only.portability_subset);
    }

    #[test]
    fn sdl_input_duplicates_are_deduplicated_first_occurrence_first() {
        // Mac 2 review follow-up A: SDL's required list is authoritative
        // but not guaranteed duplicate-free — the enabled list must be.
        let plan = InstanceExtensionPlan::select(
            &strings(&[
                "VK_KHR_surface",
                "VK_KHR_surface",
                "VK_EXT_metal_surface",
                "VK_KHR_surface",
            ]),
            &strings(&["VK_KHR_portability_enumeration"]),
            false,
        );
        assert_eq!(
            plan.extensions(),
            strings(&[
                "VK_KHR_surface",
                "VK_EXT_metal_surface",
                "VK_KHR_portability_enumeration",
            ])
        );
    }

    #[test]
    fn validation_fallback_preserves_sdl_required_debug_utils() {
        // Mac 2 review follow-up A: if SDL itself required
        // VK_EXT_debug_utils, the fallback removes only the
        // validation-ADDED state — the required entry survives,
        // unduplicated.
        let with = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface", "VK_EXT_debug_utils"]),
            &strings(&["VK_KHR_portability_enumeration"]),
            true,
        );
        // Validation wanting adds no duplicate on top of the required
        // entry.
        assert_eq!(
            with.extensions(),
            strings(&[
                "VK_KHR_surface",
                "VK_EXT_debug_utils",
                "VK_KHR_portability_enumeration",
            ])
        );
        let without = with.without_validation();
        assert!(!without.validation);
        assert_eq!(
            without.extensions(),
            strings(&[
                "VK_KHR_surface",
                "VK_EXT_debug_utils",
                "VK_KHR_portability_enumeration",
            ])
        );
        assert_eq!(
            without.create_flags().as_raw(),
            with.create_flags().as_raw()
        );
    }

    #[test]
    fn macos_windowed_sdl_list_with_metal_surface_does_not_get_headless_fallback() {
        // P1-B09 corrective test: a macOS windowed SDL list advertising
        // VK_EXT_metal_surface must NOT get VK_EXT_headless_surface added,
        // even if the loader offers it. The metal surface extension is a
        // platform surface, so has_platform_surface is true and the
        // headless fallback is blocked. This test specifically validates
        // the fix for the wrong "VK_KHR_metal_surface" literal that was
        // misclassifying macOS windowed lists as headless candidates.
        let plan = InstanceExtensionPlan::select(
            &strings(&["VK_KHR_surface", "VK_EXT_metal_surface"]),
            &strings(&["VK_KHR_surface", "VK_EXT_headless_surface"]),
            false,
        );
        // The SDL list is untouched: metal surface is recognized, so no
        // headless fallback is added.
        assert_eq!(
            plan.extensions(),
            strings(&["VK_KHR_surface", "VK_EXT_metal_surface"])
        );
        // Verify the loader offer did not trigger the fallback.
        assert!(
            !plan
                .extensions()
                .contains(&"VK_EXT_headless_surface".to_string())
        );
    }
}
