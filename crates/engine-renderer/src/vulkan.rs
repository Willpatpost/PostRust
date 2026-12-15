//! The Vulkan backend — **all** engine-renderer unsafe code lives here
//! (Stage 2 authorization, item 1). Everything else in this crate stays
//! `unsafe`-free; `engine-core`'s `unsafe_code = deny` is untouched.
//!
//! # Invariants manifest
//!
//! **Ownership** — every raw Vulkan object is owned by exactly one struct
//! field, created in `new`/`recreate` and destroyed exactly once, in
//! [`VulkanContext::destroy`], [`SwapchainState::destroy`],
//! [`PipelineState::destroy`], or [`FrameState::destroy`]. ash handles are
//! non-owning pointers: dropping them destroys nothing, so a handle set to
//! `*::null()` after destruction marks it dead. `Renderer` (the safe
//! wrapper) owns all four states and calls their `destroy` methods from
//! its `Drop` in reverse creation order after `device_wait_idle`.
//!
//! **Lifetime** — every Vulkan call happens while its owning context is
//! alive. The SDL-created surface outlives the instance teardown by being
//! destroyed (via the context's `surface_loader.destroy_surface` — the
//! hand-rolled SurfaceLoader, L2's chain; the ash `khr::surface` loader
//! died at the L3f seam collapse) **before** `destroy_instance`. No
//! borrowed Vulkan reference escapes this module; the safe API exposes
//! only copies, counts, and strings.
//!
//! **Synchronization** — classic frames-in-flight (2 slots): each slot owns
//! one command buffer, one `image_available` semaphore, and one
//! signaled-at-submit fence (`in_flight`). `render_frame` waits/resets the
//! slot fence before acquire, guards against acquiring an image another
//! in-flight submission still reads with per-image fences
//! (`images_in_flight`), and submits with `image_available` waited at
//! `COLOR_ATTACHMENT_OUTPUT`. **Presentation-wait semaphores are indexed by
//! swapchain image, not frame slot** (corrective finding C): the submit
//! fence proves only that the graphics work — including the acquire-wait —
//! finished, never that the presentation engine finished *waiting* on the
//! present semaphore, so slot-indexed reuse could signal a semaphore with
//! an outstanding present wait; indexing by the acquired image ties reuse
//! to re-acquisition of that image, and `device_wait_idle` before every
//! destroy/recreate drains outstanding presents. **Each swapchain image
//! owns its depth attachment** (finding A), so concurrent in-flight
//! submissions into different images never share depth state. **The
//! overlay vertex buffer for each slot grows on demand** after that
//! slot's fence wait. Other slots retain their own allocations. The
//! command pool allows individual command-buffer resets (finding D), and
//! the per-slot fence proves a buffer is no longer pending when its
//! re-record begins. GPU timestamps are written only when the queue family
//! supports them and read only after the slot fence proves that slot's
//! queries resolved at least once (finding E).
//!
//! **Lit materials** - the optional corner owns a static mesh, three image sets
//! and a coherent UBO at device lifetime. The dynamic frame offset selects the
//! fenced slot. Each material descriptor points past all slots into a read-only tail.
//! The render-pass-dependent lit pipeline is released before those descriptors.
//!
//! **Instanced proxies (6-E)** — the optional proxy state (`PipelineState::
//! proxy`, lazily created at the first populated corner frame) owns two
//! device-local mesh VBOs (staged, fence-waited uploads) and one persistently
//! mapped host-visible instance buffer with a disjoint region per frame slot.
//! Slot S's region is written only inside the frame flow that first waited
//! slot S's fence, immediately before recording the draw that reads it. The
//! proxy pipeline and layout die with their `PipelineState`; a replacement
//! re-ensures identical resources before installation (finding A). Proxy
//! descriptor sets are the CORNER's material sets (shared ownership — never
//! destroyed by the proxy state), bound with the corner's per-slot FrameParams
//! dynamic offset.
//!
//! **Indirect proxy commands (6-E2)** — the proxy state's OPTIONAL indirect
//! member (one level lazier: created at the first INDIRECT-mode populated
//! frame only, so the direct path's allocation pins pay nothing) is one
//! persistently mapped host-visible INDIRECT_BUFFER with one 48-byte command
//! block per frame slot — THREE commands in the repack's fixed kind order
//! (npc at +0, vehicle at +16, rain at +32; the Era-2 package C rain kind
//! appended last). The block's shape is defined by `proxy_indirect`'s
//! constants — `INDIRECT_COMMAND_BYTES` (16 per command), `INDIRECT_KINDS`
//! (3), `INDIRECT_SLOT_BYTES` (48), `indirect_kind_offset` (the per-kind
//! offsets above) — the single source this manifest cites: a layout change
//! must move those constants and the packing tests that pin them, and this
//! manifest follows. The bytes are the pure `proxy_indirect` packing with
//! `firstVertex`/`firstInstance` pinned zero, so no `drawIndirectFirstInstance`
//! feature is required. The write discipline is the instance buffer's own:
//! slot S's block is written only inside the frame flow that first waited
//! slot S's fence, immediately before recording the `vkCmdDrawIndirect`
//! (drawCount 1 per kind) that reads it; the HOST_COHERENT write is visible
//! to that submission's draws by queue-submit ordering. A pipeline
//! replacement re-ensures the command buffer with the same resources
//! (finding A). The buffer is destroyed only while the device is idle,
//! after the draws reading it.
//!
//! **Destruction order** — `device_wait_idle` → the frame state's
//! query pool, fences, present semaphores, acquire semaphores,
//! capture pair, overlay slots' mapped buffers, and command pool
//! last (freeing its command buffers) → swapchain
//! framebuffers, views, per-image depth views/images/memories, swapchain
//! (framebuffers **before** the render pass they reference) → pipelines,
//! layouts, render pass and scene buffers → atlas pool, layout, sampler, image
//! view, image and memory → device. Frame slots release
//! their mapped overlay buffers during frame-state teardown. Failed
//! swapchain replacements release the retired chain and leave a pending
//! recreation for the next renderable frame. At context teardown (after
//! every PipelineState) the retained skinned state releases BEFORE the
//! corner it binds (reverse creation order).
//!
//! **The staging pool (P5 R3 / A20)** — one device-lifetime persistently
//! mapped HOST_VISIBLE TRANSFER_SRC backing owned by the context (grown
//! power-of-two on demand, the old backing retired only after the pool's
//! own in-flight fences drain), one command pool, and a bump allocator
//! whose regions recycle ONLY past the retired watermark: every flushed
//! batch owns its fence and its region, and a region is released exactly
//! when its OWN fence has signaled with every earlier batch's already
//! retired. Synchronization follows these actual upload completions —
//! never a frame-slot fence. Attach-time uploads batch per build (one
//! submit, one fence); the texture staging tails are retired (each
//! texture's allocation is the image alone); the per-object machinery
//! survives only as the unavailable-pool fallback.

// Unsafe containment (Stage 2 authorization, item 1): this module-level
// allow overrides the crate-level `#![deny(unsafe_code)]` in lib.rs —
// deny is overridable at closer scope, and this is the ONLY override.
#![allow(unsafe_code)]

// The P4 S4 responsibility split (design §5.1): this file is the mod
// root + the shared error type, the shared fence-wait bound, and the
// re-export surface below; the responsibilities live in the submodule
// tree. The split is a PURE MOVE — every `crate::vulkan::<name>` and
// `super::<name>` path the crate used before S4 still resolves here.
mod capture;
mod context;
mod ffi;
mod frame;
mod loader_stack;
pub(crate) mod pipelines;
mod resources;
pub(crate) mod staging;
mod swapchain;
mod uploads;

/// The narrow crate-visible transcription surface for config's pure
/// policy types (E-5 residue): only the types those policies name. The
/// ffi module and its full transcription closure stay private to this
/// tree, so the module-level dead-code allow keeps its original reach.
pub(crate) mod types {
    pub(crate) use super::ffi::types::{CompositeAlphaFlagsKHR, Format, PresentModeKHR};
}

// The T03/T16 transaction surface (renderer.rs consumes these
// through the `vulkan::` path the S4 split froze).
pub(crate) use staging::UploadTicketAggregate;

// The pass-resource family modules (design §5.1's passes row): the
// files live under `vulkan/passes/` but stay declared HERE — not under
// a `passes` parent module — so their module paths
// (`crate::vulkan::<name>`) and their own `super::` references into
// this root are exactly what they were when the files sat at `src/`.
#[path = "vulkan/passes/corner.rs"]
pub(crate) mod corner;
#[path = "descriptors.rs"]
pub mod descriptors;
#[path = "frame_plan.rs"]
pub(crate) mod frame_plan;
#[path = "frame_prepare.rs"]
pub(crate) mod frame_prepare;
#[path = "vulkan/passes/post_draw.rs"]
pub(crate) mod post_draw;
#[path = "vulkan/passes/proxy_draw.rs"]
pub(crate) mod proxy_draw;
#[path = "vulkan/passes/reflection_draw.rs"]
pub(crate) mod reflection_draw;
#[path = "vulkan/passes/scene_record.rs"]
pub(crate) mod scene_record;
#[path = "vulkan/passes/shadow_draw.rs"]
pub(crate) mod shadow_draw;
#[path = "vulkan/passes/skinned_draw.rs"]
pub(crate) mod skinned_draw;
#[path = "vulkan/passes/sky_draw.rs"]
pub(crate) mod sky_draw;
#[path = "textures.rs"]
pub mod textures;

/// The P4 S5 shader/host layout pins (design §6.4): the WGSL-side
/// uniform-struct layouts the build script resolves from the COMPOSED
/// variant sources (member offsets and sizes from the ENGINE-WGSLC
/// layout calculator over the frontend's IR — the E6-2 switch; the
/// values byte-identical to the former naga-derived pins), cross-checked
/// for agreement across every
/// variant consumer before emission. The host mirrors
/// ([`corner::FrameParams`], [`shadow_draw::ShadowFrameParams`], the
/// material tail's `[f32; 4]`, the depth pass's light-matrix write)
/// assert against these constants: a layout drift between the Rust
/// packing and the WGSL consumption fails the BUILD, on whichever
/// side moved. Generated file — never edited by hand.
pub(crate) mod shader_layout_pins {
    include!(concat!(env!("OUT_DIR"), "/layout_pins.rs"));
}

// The pre-split surface of this module, re-exported so no sibling
// (renderer.rs, submission.rs, scene_description.rs, lib.rs) and no
// child (the pass families, frame_prepare, frame_plan, scene_record)
// observes the split.
pub use capture::{
    CaptureFormat, CaptureFrameEvent, CaptureHandshake, CapturedFrame, capture_publication,
};
pub(crate) use capture::{
    drain_validation_messages, environment_pending, last_capture_refusal, request_capture,
    request_shadow_readback, take_capture, take_shadow_readback,
};
pub(crate) use context::{
    QuarantineReconciliation, VulkanContext, device_idle, pick_depth_format, pick_surface_format,
};
pub(crate) use frame::{FrameOutcome, FramePolicy, FrameState, InternalFrame, render_frame};
pub(crate) use pipelines::PipelineState;
pub(crate) use swapchain::{
    SurfaceProbeDecision, SwapchainState, consume_recreate, mark_suboptimal, surface_probe_decision,
};
// Names only this module tree reaches (private bindings: a child sees
// its ancestors' private names, so the pass families' `super::<name>`
// import lines are unchanged).
use context::depth_aspect;
use resources::{
    ScopedMappedBuffer, create_device_local_buffer_pair, create_device_local_buffer_staged,
    create_device_local_buffer_with_data, create_mapped_buffer, create_shader_module,
    find_memory_type, with_upload_commands,
};
use swapchain::{drawable_extent, recreate_swapchain};
use textures::{SamplerPool, Texture};

// The private transcription alias (E-5 residue sweep): the type-literal
// consumers inside this tree name the ffi types through it; the ffi
// module itself stays private.
use ffi::types as ftypes;

// Ash-compatible Debug renderings the public error/refusal text and the
// pure-policy tests require. The transcriptions carry the values; the
// enum newtypes deliberately stay narrow, so the registry-name rendering
// lives here at the vulkan root (the ffi files stay untouched by the
// residue sweep's boundary). Unknown values fall back to the raw integer
// exactly as ash's Debug does.
impl core::fmt::Debug for ftypes::Format {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let name = match *self {
            Self::UNDEFINED => "UNDEFINED",
            Self::R5G6B5_UNORM_PACK16 => "R5G6B5_UNORM_PACK16",
            Self::R8_UNORM => "R8_UNORM",
            Self::R8G8B8A8_UNORM => "R8G8B8A8_UNORM",
            Self::R8G8B8A8_SRGB => "R8G8B8A8_SRGB",
            Self::B8G8R8A8_UNORM => "B8G8R8A8_UNORM",
            Self::B8G8R8A8_SRGB => "B8G8R8A8_SRGB",
            Self::B8G8R8A8_SNORM => "B8G8R8A8_SNORM",
            Self::A8B8G8R8_UNORM_PACK32 => "A8B8G8R8_UNORM_PACK32",
            Self::A8B8G8R8_SRGB_PACK32 => "A8B8G8R8_SRGB_PACK32",
            Self::R16G16B16A16_UNORM => "R16G16B16A16_UNORM",
            Self::R16G16B16A16_SFLOAT => "R16G16B16A16_SFLOAT",
            Self::R32G32_SFLOAT => "R32G32_SFLOAT",
            Self::R32G32B32_SFLOAT => "R32G32B32_SFLOAT",
            Self::R32G32B32A32_UINT => "R32G32B32A32_UINT",
            Self::R32G32B32A32_SFLOAT => "R32G32B32A32_SFLOAT",
            Self::D16_UNORM => "D16_UNORM",
            Self::D32_SFLOAT => "D32_SFLOAT",
            Self::D24_UNORM_S8_UINT => "D24_UNORM_S8_UINT",
            _ => return write!(f, "{}", self.as_raw()),
        };
        f.write_str(name)
    }
}

impl core::fmt::Debug for ftypes::PresentModeKHR {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let name = match *self {
            Self::IMMEDIATE => "IMMEDIATE",
            Self::MAILBOX => "MAILBOX",
            Self::FIFO => "FIFO",
            Self::FIFO_RELAXED => "FIFO_RELAXED",
            _ => return write!(f, "{}", self.as_raw()),
        };
        f.write_str(name)
    }
}

/// Ash's `VkResult` Debug spelling as a Display adapter — the error text
/// stays byte-identical for EVERY registry result value, not just the
/// named constants (unknown values print their raw integer, ash's exact
/// fallback). The transcription's own Debug covers its named constants;
/// this adapter closes the extension-value tail at the error surface
/// without touching the ffi boundary.
pub(crate) struct VkResultText(pub(crate) ftypes::Result);

impl VkResultText {
    fn write_to(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let raw = self.0.as_raw();
        match raw {
            0 => f.write_str("SUCCESS"),
            1 => f.write_str("NOT_READY"),
            2 => f.write_str("TIMEOUT"),
            3 => f.write_str("EVENT_SET"),
            4 => f.write_str("EVENT_RESET"),
            5 => f.write_str("INCOMPLETE"),
            -1 => f.write_str("ERROR_OUT_OF_HOST_MEMORY"),
            -2 => f.write_str("ERROR_OUT_OF_DEVICE_MEMORY"),
            -3 => f.write_str("ERROR_INITIALIZATION_FAILED"),
            -4 => f.write_str("ERROR_DEVICE_LOST"),
            -5 => f.write_str("ERROR_MEMORY_MAP_FAILED"),
            -6 => f.write_str("ERROR_LAYER_NOT_PRESENT"),
            -7 => f.write_str("ERROR_EXTENSION_NOT_PRESENT"),
            -8 => f.write_str("ERROR_FEATURE_NOT_PRESENT"),
            -9 => f.write_str("ERROR_INCOMPATIBLE_DRIVER"),
            -10 => f.write_str("ERROR_TOO_MANY_OBJECTS"),
            -11 => f.write_str("ERROR_FORMAT_NOT_SUPPORTED"),
            -12 => f.write_str("ERROR_FRAGMENTED_POOL"),
            -13 => f.write_str("ERROR_UNKNOWN"),
            -1000000000 => f.write_str("ERROR_SURFACE_LOST_KHR"),
            -1000000001 => f.write_str("ERROR_NATIVE_WINDOW_IN_USE_KHR"),
            1000001003 => f.write_str("SUBOPTIMAL_KHR"),
            -1000001004 => f.write_str("ERROR_OUT_OF_DATE_KHR"),
            -1000003001 => f.write_str("ERROR_INCOMPATIBLE_DISPLAY_KHR"),
            -1000011001 => f.write_str("ERROR_VALIDATION_FAILED_EXT"),
            -1000012000 => f.write_str("ERROR_INVALID_SHADER_NV"),
            -1000174001 => f.write_str("ERROR_NOT_PERMITTED_KHR"),
            1000268000 => f.write_str("THREAD_IDLE_KHR"),
            1000268001 => f.write_str("THREAD_DONE_KHR"),
            1000268002 => f.write_str("OPERATION_DEFERRED_KHR"),
            1000268003 => f.write_str("OPERATION_NOT_DEFERRED_KHR"),
            -1000023000 => f.write_str("ERROR_IMAGE_USAGE_NOT_SUPPORTED_KHR"),
            -1000023001 => f.write_str("ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR"),
            -1000023002 => f.write_str("ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR"),
            -1000023003 => f.write_str("ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR"),
            -1000023004 => f.write_str("ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR"),
            -1000023005 => f.write_str("ERROR_VIDEO_STD_VERSION_NOT_SUPPORTED_KHR"),
            -1000158000 => f.write_str("ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT"),
            -1000255000 => f.write_str("ERROR_FULL_SCREEN_EXCLUSIVE_MODE_LOST_EXT"),
            -1000299000 => f.write_str("ERROR_INVALID_VIDEO_STD_PARAMETERS_KHR"),
            -1000257000 => f.write_str("ERROR_INVALID_OPAQUE_CAPTURE_ADDRESS"),
            -1000338000 => f.write_str("ERROR_COMPRESSION_EXHAUSTED_EXT"),
            1000482000 => f.write_str("INCOMPATIBLE_SHADER_BINARY_EXT"),
            -1000069000 => f.write_str("ERROR_OUT_OF_POOL_MEMORY"),
            -1000072003 => f.write_str("ERROR_INVALID_EXTERNAL_HANDLE"),
            -1000161000 => f.write_str("ERROR_FRAGMENTATION"),
            1000297000 => f.write_str("PIPELINE_COMPILE_REQUIRED"),
            x => write!(f, "{x}"),
        }
    }
}

impl core::fmt::Display for VkResultText {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.write_to(f)
    }
}

impl core::fmt::Debug for VkResultText {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.write_to(f)
    }
}

impl core::fmt::Debug for ftypes::ImageAspectFlags {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Ash's `debug_flags` shape (same algorithm as the composite-alpha
        // flags above): known names joined, unknown remainder in binary.
        let mut accum = u64::from(self.as_raw());
        let mut first = true;
        for (bit, name) in [
            (0x1, "COLOR"),
            (0x2, "DEPTH"),
            (0x4, "STENCIL"),
            (0x8, "METADATA"),
            (0x80, "MEMORY_PLANE_0_EXT"),
            (0x100, "MEMORY_PLANE_1_EXT"),
            (0x200, "MEMORY_PLANE_2_EXT"),
            (0x400, "MEMORY_PLANE_3_EXT"),
            (0x10, "PLANE_0"),
            (0x20, "PLANE_1"),
            (0x40, "PLANE_2"),
        ] {
            if accum & bit == bit {
                if !first {
                    f.write_str(" | ")?;
                }
                f.write_str(name)?;
                first = false;
                accum &= !bit;
            }
        }
        if accum != 0 {
            if !first {
                f.write_str(" | ")?;
            }
            write!(f, "{accum:b}")?;
        }
        Ok(())
    }
}
/// Upper bound for any host-side fence wait (nanoseconds). A stuck
/// submission must surface as an error the application can report,
/// never as an unresponsive window (rig finding 2026-10-20: pacing
/// faster than a vsync-locked present mode can drain wedged the frame
/// loop — 240 fps pacing against FIFO on a 60 Hz display).
const WAIT_TIMEOUT_NS: u64 = 2_000_000_000;

/// Why the renderer could not initialize — environment limitations are
/// distinct from application/runtime errors (Stage 2 authorization, item 1).
#[derive(Clone, PartialEq, Eq)]
pub enum RendererError {
    /// The Vulkan loader library is absent (no Vulkan runtime installed).
    NoLoader(String),
    /// No physical device exposes the required queue + swapchain support.
    NoDevice(String),
    /// RENDER-03 (nov29audit): the device's optimal tiling supports
    /// NONE of the three probed depth formats (D32_SFLOAT,
    /// D24_UNORM_S8_UINT, D16_UNORM) — renderer construction refuses
    /// typed instead of the pre-fix unchecked D16_UNORM final arm,
    /// which contradicted the depth pick's own "never creates an
    /// invalid device state" doc. The refusal decision is
    /// `config::negotiate_depth_format` (pure — a real device cannot
    /// be made to support none of the three, so the matrix battery in
    /// `config` is the witness surface for this edge).
    NoDepthFormat,
    /// RENDER-04 (nov29audit): a physical-device enumeration or
    /// surface query returned a Vulkan error during candidate
    /// selection — typed SEPARATELY from [`Self::NoDevice`] (which
    /// stays the true no-qualifying-device case) so a driver-level
    /// failure never masquerades as a headless machine. `step` names
    /// the failed Vulkan query verbatim (one of the four the
    /// selection ladder issues: `enumerate_physical_devices`,
    /// `get_physical_device_surface_support`,
    /// `enumerate_device_extension_properties`,
    /// `get_physical_device_surface_formats`); `error` carries the
    /// Vulkan result it returned. Fail-closed: the FIRST non-success
    /// query aborts selection — an ICD crashing one query is
    /// environment evidence to report, not a silently-dropped
    /// otherwise-fine GPU (the audit's exact scenario).
    DeviceSelection {
        /// The Vulkan query that failed (verbatim call name).
        step: &'static str,
        /// The Vulkan result the query returned.
        error: ftypes::Result,
    },
    /// A Vulkan call failed at runtime.
    Vulkan(String),
    /// SDL could not provide the window's Vulkan surface.
    Surface(String),
    /// A frame-capture request was refused because another capture is
    /// already outstanding (pending, or recorded but unconsumed) — the
    /// bounded single-flight lifecycle policy (the post-orientation
    /// hardening): a second copy could otherwise overwrite the earlier
    /// readback's destination while it is still unconsumed.
    CaptureOutstanding,
    /// The swapchain's surface format is outside the capture API's
    /// supported 4-byte-per-pixel RGBA8/BGRA8 family — refused with a
    /// typed error BEFORE any GPU copy command is recorded (a fallback
    /// surface format such as R16G16B16A16_SFLOAT needs 8 bytes per
    /// pixel and would overflow the capture destination). The
    /// renderer's own surface-format fallback behavior is unaffected:
    /// only CAPTURE refuses.
    CaptureUnsupportedFormat(String),
    /// The capture destination's byte size overflowed checked
    /// arithmetic (width × height × the format footprint).
    CaptureSizingOverflow,
    /// A pending capture was dropped: the swapchain changed between
    /// the pre-acquire capture preparation and the recording of the
    /// frame (the acquire path may recreate the swapchain), so the
    /// prepared destination no longer matches the image being
    /// recorded. Never recorded against a mismatched destination; the
    /// frame itself renders normally.
    CaptureDropped(String),
    /// A proxy population was refused by the instance packer (the
    /// D2 no-partial-overflow discipline): over-capacity total or an
    /// invalid per-field value. Nothing was rendered and no frame
    /// state was touched.
    ProxyPack(crate::proxy_instances::InstancePackError),
    /// The pose-block repack's typed refusal (over-capacity — the
    /// same no-partial-overflow discipline the instance pack
    /// carries; the Era-2 skinning path).
    PosePack(crate::animation::PosePackError),
    /// P5 R3 (A20, design §4.3): the staging pool's bounded
    /// backpressure refusal — one batch's live staged bytes exceed
    /// the pool's configured ceiling. Nothing was submitted (the
    /// partial batch aborts, its regions reclaimed; every live
    /// object is intact — the D2 no-partial-overflow discipline at
    /// batch scale). `requested` is the byte extent the batch needed
    /// (the open batch's staged bytes plus the refusing item, from
    /// the bump base); `capacity` is the ceiling it would have to
    /// exceed. Retriable only with a smaller batch or a raised
    /// ceiling — never by silent truncation.
    StagingCapacity { requested: u64, capacity: u64 },
    /// A fault deliberately injected through the renderer's diagnostic
    /// seam (the corrective finding 3+8 verification knobs): never
    /// produced by a real Vulkan call. Distinguishes an injected
    /// recoverable construction failure from a genuine device error.
    InjectedFault(String),
    /// CA-10's typed terminal refusal: a post-acquire frame failure
    /// whose RELEASE could not be completed — `source` carries the
    /// frame's original error, `release` the release step that
    /// failed (the empty consume-and-heal submission). The frame
    /// slot's synchronization state (its fence and/or its acquire
    /// semaphore) is unrecoverable: continuing to use this renderer
    /// risks a fence wait timeout or an invalid semaphore signal;
    /// constructing a fresh renderer is the supported path. Never a
    /// silent strand — the failure is typed at the boundary, not
    /// discovered as a 2-second wait on the next frame.
    FrameSlotUnrecoverable {
        source: Box<RendererError>,
        release: Box<RendererError>,
    },
    /// CA-13 (F13, the A14-corrected shape): the device was LOST —
    /// a live operation returned `VK_ERROR_DEVICE_LOST`. `operation`
    /// carries the context (the call that observed it:
    /// "queue_submit", "acquire_next_image", ...). NOT the whole
    /// flattened surface: the out-of-date family keeps the frame
    /// flow's own typed deferral/retry handling
    /// (`acquire_with_retry`, `present_image`), and the acquire
    /// timeout keeps its dedicated message — this variant is the
    /// DEVICE-LOSS class the `Vulkan(String)` conversion used to
    /// swallow into a formatted string.
    ///
    /// Once observed, the renderer LATCHES the loss (see
    /// `DeviceLossLatch`): every later frame/attach/capture entry
    /// refuses with this variant WITHOUT touching the dead device —
    /// repeated submissions on a lost device are prevented, not
    /// retried — and constructing a fresh renderer is the supported
    /// path. Real device removal and remediation stay a separate
    /// owner validation question (the audit's own boundary).
    DeviceLost {
        /// The operation that observed the loss (the error context).
        operation: String,
    },
    /// T06 (strict audit IV, §4.3 of the lifecycle design): a
    /// bounded fence wait timed out and the ONE `get_fence_status`
    /// poll that followed found the fence genuinely unsignaled
    /// (`NOT_READY`) — a stuck submission, classified through the
    /// device BEFORE being called stuck (the audit's
    /// "stuck-fence timeout that's device-loss masquerading as
    /// timeout" corrected: a loss at the poll surfaces as
    /// [`Self::DeviceLost`] instead). The renderer POISONS on this
    /// error (see `RendererLifecycle`): the frame slot's
    /// synchronization can no longer be trusted, every later
    /// device-touching entry refuses with the typed reason, and
    /// constructing a fresh renderer is the supported path — never
    /// a silent 2-second wait discovered on the next frame.
    StuckFence {
        /// The wait that timed out (the classification's site).
        site: &'static str,
    },
}

impl core::fmt::Debug for RendererError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoLoader(message) => f.debug_tuple("NoLoader").field(message).finish(),
            Self::NoDevice(message) => f.debug_tuple("NoDevice").field(message).finish(),
            Self::NoDepthFormat => f.write_str("NoDepthFormat"),
            Self::DeviceSelection { step, error } => f
                .debug_struct("DeviceSelection")
                .field("step", step)
                .field("error", &VkResultText(*error))
                .finish(),
            Self::Vulkan(message) => f.debug_tuple("Vulkan").field(message).finish(),
            Self::Surface(message) => f.debug_tuple("Surface").field(message).finish(),
            Self::CaptureOutstanding => f.write_str("CaptureOutstanding"),
            Self::CaptureUnsupportedFormat(message) => f
                .debug_tuple("CaptureUnsupportedFormat")
                .field(message)
                .finish(),
            Self::CaptureSizingOverflow => f.write_str("CaptureSizingOverflow"),
            Self::CaptureDropped(message) => {
                f.debug_tuple("CaptureDropped").field(message).finish()
            }
            Self::ProxyPack(error) => f.debug_tuple("ProxyPack").field(error).finish(),
            Self::PosePack(error) => f.debug_tuple("PosePack").field(error).finish(),
            Self::StagingCapacity {
                requested,
                capacity,
            } => f
                .debug_struct("StagingCapacity")
                .field("requested", requested)
                .field("capacity", capacity)
                .finish(),
            Self::InjectedFault(message) => f.debug_tuple("InjectedFault").field(message).finish(),
            Self::FrameSlotUnrecoverable { source, release } => f
                .debug_struct("FrameSlotUnrecoverable")
                .field("source", source)
                .field("release", release)
                .finish(),
            Self::DeviceLost { operation } => f
                .debug_struct("DeviceLost")
                .field("operation", operation)
                .finish(),
            Self::StuckFence { site } => f.debug_struct("StuckFence").field("site", site).finish(),
        }
    }
}

impl RendererError {
    pub(crate) fn vk(result: ftypes::Result, what: &str) -> Self {
        // CA-13 (F13/A14): device loss is TYPED at the single choke
        // point every flattened conversion funnels through — the
        // operation context rides the variant and the renderer's
        // entry gates latch it. Every other result keeps the
        // formatted-string conversion (out-of-date is handled typed
        // BEFORE this point at its two sites; the acquire timeout
        // has its own arm).
        if result == ftypes::Result::ERROR_DEVICE_LOST {
            RendererError::DeviceLost {
                operation: what.to_string(),
            }
        } else {
            let result = VkResultText(result);
            RendererError::Vulkan(format!("{what}: {result:?}"))
        }
    }
}

/// CA-13 (F13/A14): the renderer's device-loss latch — the terminal
/// state that prevents repeated submissions on a lost device. The
/// FIRST [`RendererError::DeviceLost`] observed leaving a
/// device-touching entry latches its operation; every later
/// frame/attach/capture entry consults [`Self::refusal`] FIRST and
/// returns the typed refusal without touching the device.
///
/// Pure state (one `Option<String>`) so the discipline is
/// unit-testable without a GPU (the mock-free seam discipline); the
/// REAL-loss path is the classification in [`RendererError::vk`]
/// plus the injected-loss battery run on a live device (the rig
/// leg in engine-slice's `render_lifecycle_faults` —
/// `Renderer::inject_device_loss`, the faithful one-shot
/// `VK_ERROR_DEVICE_LOST` at the acquire site).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct DeviceLossLatch {
    operation: Option<String>,
}

impl DeviceLossLatch {
    /// The entry gate: `Some(DeviceLost)` once latched, carrying the
    /// FIRST observation's operation context (stable across later
    /// observations).
    pub(crate) fn refusal(&self) -> Option<RendererError> {
        self.operation
            .as_ref()
            .map(|operation| RendererError::DeviceLost {
                operation: operation.clone(),
            })
    }

    /// Observes an error on its way OUT of a device-touching entry:
    /// the first device loss latches — top-level, the SOURCE of a
    /// terminal [`RendererError::FrameSlotUnrecoverable`], or (T06,
    /// the FSU release-half gap the lifecycle design's §4.2 named)
    /// the RELEASE half of one: a heal submit that fails lossy
    /// while the source is ordinary is the exact composition
    /// `dispose_failed_acquisition` can produce (the fence
    /// discriminator takes the heal arm on a status *error*, the
    /// heal submit then fails `ERROR_DEVICE_LOST`), and the loss
    /// first APPEARING there latches with the release's operation
    /// context. The source keeps priority (a loss on both halves
    /// reports the source's context — the frame's original error is
    /// the reason the release ladder ran at all). Later
    /// observations never overwrite the first context. Pure.
    pub(crate) fn observe(&mut self, error: &RendererError) {
        let operation = match error {
            RendererError::DeviceLost { operation } => Some(operation.clone()),
            RendererError::FrameSlotUnrecoverable { source, release } => match source.as_ref() {
                RendererError::DeviceLost { operation } => Some(operation.clone()),
                ordinary_source => match release.as_ref() {
                    RendererError::DeviceLost { operation } => Some(operation.clone()),
                    _ => {
                        let _ = ordinary_source;
                        None
                    }
                },
            },
            _ => None,
        };
        if self.operation.is_none() {
            self.operation = operation;
        }
    }
}

/// T06 (strict audit IV, §4.1 of the lifecycle design): the
/// renderer's LIFECYCLE state machine — the terminal-state
/// discipline around CA-13's latch. `Ready` is the ordinary state;
/// `RecreateRequired` is the frame flow's own deferred-recreation
/// intent (internal-only, NOT an error state — frames still run,
/// the recreation block consumes it; [`Self::note_recreate`] mirrors
/// the frame state's `needs_recreate` flag into it for
/// observability); `DeviceLost` IS CA-13's latch (the struct remains
/// the implementation — first observation wins, stable operation
/// context, [`Self::refusal`] delegates — the landed behavior
/// preserved exactly); `Poisoned` is the NEW terminality: ANY
/// [`RendererError::FrameSlotUnrecoverable`] (ordinary source
/// included — the audit's "non-device-loss terminal slot error is
/// not evidently permanently latched") and the stuck-fence class
/// (§4.3) poison, every device-touching entry refusing with the
/// typed reason; `Destroying` is the drop observability state
/// (§4.2's disposal observations — nothing further is refused, drop
/// must complete, but a loss observed at the disposal is recorded
/// through the same classification).
///
/// Pure state (one enum word plus the latch it wraps) so the whole
/// discipline is unit-testable without a GPU (the mock-free seam
/// discipline); the REAL-loss path is the classification in
/// [`RendererError::vk`] plus the injected-loss battery run on a
/// live device (the rig leg in engine-slice's
/// `render_lifecycle_faults`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RendererLifecycle {
    Ready,
    /// The frame flow latched `needs_recreate` — the deferred
    /// recreation arm's own state, consumed by the next proceeding
    /// frame's recreation block (unchanged behavior; carried here
    /// so the lifecycle can name it).
    RecreateRequired,
    /// CA-13's latch, absorbed: the field stays, the enum wraps it.
    DeviceLost {
        latch: DeviceLossLatch,
    },
    /// Terminal, non-loss: every device-touching entry refused with
    /// the typed reason.
    Poisoned {
        reason: PoisonReason,
    },
    /// Drop entered — the disposal observations' state.
    Destroying,
}

/// The typed reason a [`RendererLifecycle`] poisoned (T06 §4.1):
/// the original error is RETAINED (the refusal reconstructs it, so
/// a refused entry reports the terminal failure that caused the
/// poison, never a generic message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PoisonReason {
    /// A post-acquire release could not complete (CA-10's terminal
    /// wrap) with NO device loss on either half — the slot is
    /// stranded, the device is not gone.
    FrameSlotUnrecoverable {
        source: Box<RendererError>,
        release: Box<RendererError>,
    },
    /// A bounded fence wait timed out and the §4.3 classification
    /// found the fence genuinely unsignaled.
    StuckFence {
        site: &'static str,
        error: Box<RendererError>,
    },
    /// §3.4's non-loss release-idle failure, IF ever escalated to
    /// terminal. The design's §3.4 ruled the opposite for today —
    /// the rollback stays infallible by contract and the idle
    /// failure is RECORDED as a typed diagnostic on the context
    /// (`last_release_idle_failure`) instead — so this arm is
    /// RESERVED: never constructed by the landed code, kept because
    /// the design's enum names it as the escalation path a future
    /// owner decision could take.
    #[allow(dead_code)]
    ReleaseFailed(Box<RendererError>),
}

impl PoisonReason {
    /// The poison classes of §4.1 — consulted only AFTER the loss
    /// latch found no device loss on the error (a loss-carrying FSU
    /// latches instead; see [`RendererLifecycle::observe`]). Pure.
    fn from_error(error: &RendererError) -> Option<Self> {
        match error {
            RendererError::FrameSlotUnrecoverable { source, release } => {
                Some(Self::FrameSlotUnrecoverable {
                    source: source.clone(),
                    release: release.clone(),
                })
            }
            RendererError::StuckFence { site } => Some(Self::StuckFence {
                site,
                error: Box::new(error.clone()),
            }),
            _ => None,
        }
    }

    /// The typed refusal a poisoned renderer returns: the ORIGINAL
    /// terminal error, reconstructed (never a generic message).
    fn refusal(&self) -> RendererError {
        match self {
            Self::FrameSlotUnrecoverable { source, release } => {
                RendererError::FrameSlotUnrecoverable {
                    source: source.clone(),
                    release: release.clone(),
                }
            }
            Self::StuckFence { error, .. } => (**error).clone(),
            Self::ReleaseFailed(error) => (**error).clone(),
        }
    }
}

impl RendererLifecycle {
    pub(crate) const fn new() -> Self {
        Self::Ready
    }

    /// The entry gate every device-touching public entry consults
    /// FIRST (§4.1): `Some` once terminal — the latched loss
    /// (CA-13's refusal, delegated) or the poison's typed reason.
    /// `Ready`, `RecreateRequired` (not an error state), and
    /// `Destroying` (drop must complete; nothing further is
    /// refused) refuse nothing.
    pub(crate) fn refusal(&self) -> Option<RendererError> {
        match self {
            Self::Ready | Self::RecreateRequired | Self::Destroying => None,
            Self::DeviceLost { latch } => latch.refusal(),
            Self::Poisoned { reason } => Some(reason.refusal()),
        }
    }

    /// §4.2 — OBSERVE ON EVERY EXIT, disposals included: an error
    /// leaving a device-touching entry (or a disposal's device call)
    /// passes here. In the latched state the latch keeps CA-13's
    /// first-observation-wins discipline; in the poisoned state the
    /// first poison is terminal; otherwise the error is classified:
    /// a device loss (top-level, or an FSU's source — priority — or
    /// its release half, the §4.2 gap) latches; an FSU with no loss
    /// on either half POISONS (the audit's stranded-slot terminal
    /// class); a §4.3 stuck fence poisons. In `Destroying` the same
    /// classification runs — the record — while nothing further is
    /// refused (drop does not consult the gate).
    pub(crate) fn observe(&mut self, error: &RendererError) {
        match self {
            Self::DeviceLost { latch } => latch.observe(error),
            Self::Poisoned { .. } => {}
            Self::Ready | Self::RecreateRequired | Self::Destroying => {
                // The loss decision first, through CA-13's own latch
                // (its observe now inspects the FSU's release half
                // too — one classification, both consumers).
                let mut latch = DeviceLossLatch::default();
                latch.observe(error);
                if latch.refusal().is_some() {
                    *self = Self::DeviceLost { latch };
                    return;
                }
                // No loss: the poison classes.
                if let Some(reason) = PoisonReason::from_error(error) {
                    *self = Self::Poisoned { reason };
                }
            }
        }
    }

    /// Mirrors the frame flow's `needs_recreate` flag (§4.1's
    /// internal-only state: NOT an error — frames still run, the
    /// recreation block consumes the intent; carried for lifecycle
    /// observability, never consulted by the entry gate).
    pub(crate) fn note_recreate(&mut self, pending: bool) {
        if pending {
            if matches!(self, Self::Ready) {
                *self = Self::RecreateRequired;
            }
        } else if matches!(self, Self::RecreateRequired) {
            *self = Self::Ready;
        }
    }

    /// §4.2: drop entered — the disposal observations' state. Only
    /// the non-terminal states transition (a latched loss or a
    /// poison stays recorded through the teardown); nothing further
    /// is refused either way.
    pub(crate) fn begin_destroy(&mut self) {
        if matches!(self, Self::Ready | Self::RecreateRequired) {
            *self = Self::Destroying;
        }
    }
}

impl Default for RendererLifecycle {
    fn default() -> Self {
        Self::new()
    }
}

/// T06 §4.3: the classification of the ONE `get_fence_status` poll
/// issued after a bounded fence wait timed out — the device is
/// consulted BEFORE the fence is called stuck. `Signaled` means the
/// fence signaled between the wait and the poll (proceed); `Stuck`
/// is the poll's `NOT_READY` (genuinely unsignaled — the stuck-fence
/// class; ash surfaces it as `Ok(false)`); `DeviceLost` is the loss surfacing through the poll (the
/// masquerading-timeout case the audit named); `PollError` is any
/// other poll failure (propagate typed at the call site). Pure —
/// unit-pinned CPU-side; the real-loss arms are rig-only.
pub(crate) enum FenceTimeoutClass {
    Signaled,
    Stuck,
    DeviceLost,
    PollError(ftypes::Result),
}

pub(crate) fn classify_fence_timeout(poll: Result<bool, ftypes::Result>) -> FenceTimeoutClass {
    match poll {
        Ok(signaled) if signaled => FenceTimeoutClass::Signaled,
        Ok(_) => FenceTimeoutClass::Stuck,
        Err(ftypes::Result::ERROR_DEVICE_LOST) => FenceTimeoutClass::DeviceLost,
        Err(error) => FenceTimeoutClass::PollError(error),
    }
}

/// T16 §5.2: the classified poll feeding the staging pool's
/// ordered-prefix retirement — `Signaled` retires the entry,
/// `Pending` stops the prefix, `DeviceLost` returns the typed loss
/// (propagates to the caller's observe/latch — T06's composition),
/// `Failed` propagates typed. The twin of [`classify_fence_timeout`]
/// for the non-blocking poll path. Pure — unit-pinned.
pub(crate) enum FencePoll {
    Signaled,
    Pending,
    DeviceLost,
    Failed(ftypes::Result),
}

pub(crate) fn classify_fence_status(poll: Result<bool, ftypes::Result>) -> FencePoll {
    match poll {
        Ok(signaled) if signaled => FencePoll::Signaled,
        Ok(_) => FencePoll::Pending,
        Err(ftypes::Result::ERROR_DEVICE_LOST) => FencePoll::DeviceLost,
        Err(error) => FencePoll::Failed(error),
    }
}

impl std::fmt::Display for RendererError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RendererError::NoLoader(message) => write!(
                f,
                "no Vulkan loader available — is a Vulkan runtime installed? ({message})"
            ),
            RendererError::NoDevice(message) => {
                write!(f, "no suitable Vulkan device ({message})")
            }
            RendererError::NoDepthFormat => write!(
                f,
                "no supported depth format: the device's optimal tiling supports none of the \
                 probed formats (D32_SFLOAT / D24_UNORM_S8_UINT / D16_UNORM)"
            ),
            RendererError::DeviceSelection { step, error } => {
                let error = VkResultText(*error);
                write!(
                    f,
                    "physical-device selection failed at {step}: {error:?} (a Vulkan query error, \
                 not the no-qualifying-device case)"
                )
            }
            RendererError::Vulkan(message) => write!(f, "Vulkan error: {message}"),
            RendererError::Surface(message) => {
                write!(f, "SDL could not create the Vulkan surface: {message}")
            }
            RendererError::CaptureOutstanding => write!(
                f,
                "frame capture refused: another capture is outstanding (take it before \
                 requesting again)"
            ),
            RendererError::CaptureUnsupportedFormat(format) => write!(
                f,
                "frame capture refused: the surface format {format} is outside the \
                 supported 4-byte RGBA8/BGRA8 family"
            ),
            RendererError::CaptureSizingOverflow => write!(
                f,
                "frame capture refused: the destination size overflowed checked arithmetic"
            ),
            RendererError::CaptureDropped(reason) => {
                write!(f, "frame capture dropped: {reason}")
            }
            RendererError::ProxyPack(error) => write!(
                f,
                "proxy population refused (no partial buffer was produced): {error:?}"
            ),
            RendererError::PosePack(error) => write!(
                f,
                "pose blocks refused (no partial buffer was produced): {error:?}"
            ),
            RendererError::InjectedFault(message) => write!(
                f,
                "injected fault: {message} (diagnostic-only, not a device error)"
            ),
            RendererError::StagingCapacity {
                requested,
                capacity,
            } => write!(
                f,
                "staging pool capacity exceeded: one batch needs {requested} bytes of \
                 live staging against the {capacity}-byte ceiling (no partial upload was \
                 submitted; split the batch or raise the ceiling)"
            ),
            RendererError::FrameSlotUnrecoverable { source, release } => write!(
                f,
                "frame slot unrecoverable: the post-acquire release for the frame error \
                 ({source}) itself failed ({release}) — this renderer's frame-slot \
                 synchronization can no longer be trusted; construct a fresh renderer"
            ),
            RendererError::DeviceLost { operation } => write!(
                f,
                "the Vulkan device was lost ({operation}); the renderer refuses further \
                 device work on it — construct a fresh renderer"
            ),
            RendererError::StuckFence { site } => write!(
                f,
                "a stuck fence at {site}: the bounded wait timed out and the device \
                 reports the fence genuinely unsignaled (a submission that never \
                 completed); this renderer's frame-slot synchronization can no longer \
                 be trusted — construct a fresh renderer"
            ),
        }
    }
}

impl From<crate::proxy_instances::InstancePackError> for RendererError {
    fn from(error: crate::proxy_instances::InstancePackError) -> Self {
        RendererError::ProxyPack(error)
    }
}

impl std::error::Error for RendererError {}

#[cfg(test)]
mod policy_tests {
    use super::*;

    /// The 6-E per-kind instance ranges: the fixed
    /// npc-then-vehicle-then-rain order (rain LAST — the Era-2
    /// package C third kind) partitions the slot (disjoint,
    /// contiguous, covering the total), and the draw-call count is
    /// the pinned headline — one per populated kind instanced, one
    /// per instance in the per-object reference.
    #[test]
    fn proxy_kind_ranges_and_draw_call_counts() {
        use crate::ProxyDrawMode;
        use proxy_draw::{ProxyKind, kind_instance_range, proxy_draw_call_count};

        let stride = crate::proxy_instances::INSTANCE_STRIDE as u64;
        // A mixed population: npc [0, 3), vehicle [3, 5), rain [5, 6).
        let npc = kind_instance_range(3, 2, 1, ProxyKind::Npc);
        let vehicle = kind_instance_range(3, 2, 1, ProxyKind::Vehicle);
        let rain = kind_instance_range(3, 2, 1, ProxyKind::Rain);
        assert_eq!(npc, 0..3);
        assert_eq!(vehicle, 3..5);
        assert_eq!(rain, 5..6);
        assert_eq!(npc.end, vehicle.start, "contiguous");
        assert_eq!(vehicle.end, rain.start, "contiguous");
        assert_eq!(rain.end, 6, "covers the total");
        // Byte offsets (the vertex-buffer binding arithmetic).
        assert_eq!(npc.start * stride, 0);
        assert_eq!(vehicle.start * stride, 3 * stride);
        assert_eq!(rain.start * stride, 5 * stride);

        // The pinned integers: the populated corner scene's proxy
        // submission count under each mode. The 6-E2 indirect mode
        // records the SAME count as the direct instanced mode — the
        // GPU-side count changes where N lives, never how many draws
        // submit (the headline must not regress). The rain kind
        // joins every arm exactly like the other kinds.
        assert_eq!(
            proxy_draw_call_count(ProxyDrawMode::Instanced, 24, 2, 0),
            2,
            "one per kind (the rain kind empty — the renderer-kind \
             stage's dry path)"
        );
        assert_eq!(
            proxy_draw_call_count(ProxyDrawMode::Instanced, 24, 2, 512),
            3,
            "one per kind with rain populated"
        );
        assert_eq!(
            proxy_draw_call_count(ProxyDrawMode::Indirect, 24, 2, 512),
            3,
            "the indirect mode: still one per kind"
        );
        assert_eq!(
            proxy_draw_call_count(ProxyDrawMode::PerInstance, 24, 2, 0),
            26,
            "one per instance"
        );
        assert_eq!(
            proxy_draw_call_count(ProxyDrawMode::PerInstance, 24, 2, 512),
            538,
            "one per instance with rain populated"
        );
        assert_eq!(
            proxy_draw_call_count(ProxyDrawMode::Indirect, 0, 2, 0),
            1,
            "empty kind draws nothing"
        );
        assert_eq!(
            proxy_draw_call_count(ProxyDrawMode::Indirect, 0, 0, 512),
            1,
            "a rain-only population is one draw"
        );
        assert_eq!(
            proxy_draw_call_count(ProxyDrawMode::PerInstance, 0, 0, 0),
            0
        );
        assert_eq!(
            proxy_draw_call_count(ProxyDrawMode::Indirect, 0, 0, 0),
            0,
            "empty population"
        );
    }

    /// CA-13 (F13/A14): the classification choke point —
    /// `VK_ERROR_DEVICE_LOST` maps to the TYPED variant carrying the
    /// operation context; every other result keeps the formatted
    /// string (out-of-date is handled typed BEFORE this point at its
    /// two frame-flow sites, so it appears here only as the generic
    /// arm's string form).
    #[test]
    fn device_lost_is_typed_at_the_conversion_choke_point() {
        for (result, what) in [
            (ftypes::Result::ERROR_DEVICE_LOST, "acquire_next_image"),
            (ftypes::Result::ERROR_DEVICE_LOST, "queue_submit"),
            (ftypes::Result::ERROR_DEVICE_LOST, "queue_present"),
            (ftypes::Result::ERROR_DEVICE_LOST, "device_wait_idle"),
            (ftypes::Result::ERROR_DEVICE_LOST, "wait image fence"),
        ] {
            match RendererError::vk(result, what) {
                RendererError::DeviceLost { operation } => {
                    assert_eq!(operation, what, "the operation context rides the variant")
                }
                other => panic!("{what}: expected the typed device loss, got {other:?}"),
            }
        }
        // The neighbors stay strings — the audit's own correction:
        // ONLY the device-loss class is lifted out of the flattening.
        assert!(matches!(
            RendererError::vk(ftypes::Result::ERROR_OUT_OF_DATE_KHR, "queue_present"),
            RendererError::Vulkan(_)
        ));
        assert!(matches!(
            RendererError::vk(ftypes::Result::ERROR_INITIALIZATION_FAILED, "create_buffer"),
            RendererError::Vulkan(_)
        ));
        let RendererError::Vulkan(text) =
            RendererError::vk(ftypes::Result::ERROR_OUT_OF_DATE_KHR, "queue_present")
        else {
            unreachable!("checked above")
        };
        assert_eq!(text, "queue_present: ERROR_OUT_OF_DATE_KHR");
        // The Display names the loss and the supported path.
        let lost = RendererError::DeviceLost {
            operation: "queue_submit".into(),
        };
        let text = lost.to_string();
        assert!(
            text.contains("device was lost") && text.contains("queue_submit"),
            "the display carries the operation: {text}"
        );
    }

    /// RENDER-03 (nov29audit): the none-supported depth refusal is
    /// TYPED and names the three probed formats — a device whose
    /// optimal tiling supports none of D32_SFLOAT /
    /// D24_UNORM_S8_UINT / D16_UNORM refuses construction with this
    /// arm (the pre-fix `pick_depth_format` final arm returned an
    /// unchecked D16_UNORM, contradicting the pick's own "never
    /// creates an invalid device state" doc). The Display contract
    /// is pinned so the refusal's diagnostic can never silently
    /// degrade to a generic failure that hides which formats were
    /// probed.
    #[test]
    fn no_depth_format_refusal_names_the_three_probed_formats() {
        let text = RendererError::NoDepthFormat.to_string();
        assert!(text.contains("D32_SFLOAT"), "names D32: {text}");
        assert!(text.contains("D24_UNORM_S8_UINT"), "names D24_S8: {text}");
        assert!(text.contains("D16_UNORM"), "names D16: {text}");
    }

    /// RENDER-04 (nov29audit): a physical-device enumeration/query
    /// failure is typed SEPARATELY from `NoDevice` (which stays the
    /// true no-qualifying-device case) — a driver-level failure must
    /// never masquerade as a headless machine. The Display names the
    /// failed step (the verbatim Vulkan call) and the Vulkan result,
    /// and must NOT read as the no-suitable-device case: flattening
    /// this arm into `NoDevice`'s string would reintroduce exactly
    /// the masquerade this finding is about.
    #[test]
    fn device_selection_failure_names_step_and_vk_error() {
        let text = RendererError::DeviceSelection {
            step: "enumerate_physical_devices",
            error: ftypes::Result::ERROR_INITIALIZATION_FAILED,
        }
        .to_string();
        assert!(
            text.contains("enumerate_physical_devices"),
            "names the failed step: {text}"
        );
        assert!(
            text.contains("ERROR_INITIALIZATION_FAILED"),
            "names the vk error: {text}"
        );
        assert!(
            !text.contains("no suitable Vulkan device"),
            "a query failure must not read as the no-device case: {text}"
        );
    }

    /// CA-13 (F13/A14): the latch's discipline, pure — the first
    /// device loss latches its operation, later observations never
    /// overwrite the first context, non-loss errors never latch, and
    /// the terminal FrameSlotUnrecoverable whose SOURCE is a device
    /// loss latches through the wrap (a lost device also fails the
    /// release ladder; the loss is the reason the slot could not be
    /// released).
    #[test]
    fn the_device_loss_latch_is_first_observation_wins() {
        let mut latch = DeviceLossLatch::default();
        assert_eq!(latch.refusal(), None, "a fresh latch refuses nothing");
        // A non-loss error observes nothing.
        latch.observe(&RendererError::Vulkan("queue_present: ...".into()));
        latch.observe(&RendererError::InjectedFault("FrameSubmit".into()));
        assert_eq!(latch.refusal(), None, "ordinary errors never latch");
        // The first loss latches with its operation.
        latch.observe(&RendererError::DeviceLost {
            operation: "acquire_next_image".into(),
        });
        match latch.refusal() {
            Some(RendererError::DeviceLost { operation }) => {
                assert_eq!(operation, "acquire_next_image")
            }
            other => panic!("the latched refusal is the typed loss: {other:?}"),
        }
        // A LATER loss at another operation never overwrites the
        // first context (the entry gate reports the original site).
        latch.observe(&RendererError::DeviceLost {
            operation: "queue_submit".into(),
        });
        match latch.refusal() {
            Some(RendererError::DeviceLost { operation }) => {
                assert_eq!(
                    operation, "acquire_next_image",
                    "the first observation's context is stable"
                )
            }
            other => panic!("the latched refusal is the typed loss: {other:?}"),
        }
        // The terminal wrap whose source is a loss latches through
        // the FrameSlotUnrecoverable shell (a fresh latch proves the
        // wrap alone latches; the source's operation is the context).
        let mut wrap_latch = DeviceLossLatch::default();
        let wrap = RendererError::FrameSlotUnrecoverable {
            source: Box::new(RendererError::DeviceLost {
                operation: "queue_submit".into(),
            }),
            release: Box::new(RendererError::DeviceLost {
                operation: "release submit (fence heal)".into(),
            }),
        };
        wrap_latch.observe(&wrap);
        match wrap_latch.refusal() {
            Some(RendererError::DeviceLost { operation }) => {
                assert_eq!(
                    operation, "queue_submit",
                    "the wrap's SOURCE is the context"
                )
            }
            other => panic!("the wrap latches as the typed loss: {other:?}"),
        }
        // A terminal wrap from an ORDINARY failure (the CA-10 class)
        // does not latch a device loss — the slot is stranded, the
        // device is not gone.
        let mut ordinary_wrap = DeviceLossLatch::default();
        ordinary_wrap.observe(&RendererError::FrameSlotUnrecoverable {
            source: Box::new(RendererError::InjectedFault("FrameSubmit".into())),
            release: Box::new(RendererError::Vulkan("release failed".into())),
        });
        assert_eq!(
            ordinary_wrap.refusal(),
            None,
            "an ordinary terminal wrap is not a device loss"
        );
        // T06 §4.2 — THE RELEASE HALF (the FSU release-half gap): a
        // loss that first appears in the RELEASE ladder latches with
        // the release's operation context. This is the exact
        // composition `dispose_failed_acquisition` can produce: the
        // fence-state discriminator takes the heal arm on a status
        // *error*, the heal submit then fails `ERROR_DEVICE_LOST`
        // while the frame's original error was ordinary.
        let mut release_loss = DeviceLossLatch::default();
        release_loss.observe(&RendererError::FrameSlotUnrecoverable {
            source: Box::new(RendererError::InjectedFault("FrameSubmit".into())),
            release: Box::new(RendererError::DeviceLost {
                operation: "release submit (fence heal)".into(),
            }),
        });
        match release_loss.refusal() {
            Some(RendererError::DeviceLost { operation }) => {
                assert_eq!(
                    operation, "release submit (fence heal)",
                    "the RELEASE half's loss latches with its own operation context"
                )
            }
            other => panic!("the release-half loss latches: {other:?}"),
        }
        // The SOURCE keeps priority when both halves are losses (the
        // frame's original error is the reason the release ran).
        let mut both_loss = DeviceLossLatch::default();
        both_loss.observe(&RendererError::FrameSlotUnrecoverable {
            source: Box::new(RendererError::DeviceLost {
                operation: "queue_submit".into(),
            }),
            release: Box::new(RendererError::DeviceLost {
                operation: "release submit (fence heal)".into(),
            }),
        });
        match both_loss.refusal() {
            Some(RendererError::DeviceLost { operation }) => {
                assert_eq!(operation, "queue_submit", "the source's context wins")
            }
            other => panic!("the both-loss wrap latches: {other:?}"),
        }
    }

    /// T06 (§4.1): the LIFECYCLE state machine — the terminal-state
    /// discipline around the latch. Pure, device-free: the CA-13
    /// semantics preserved (a loss latches, first context stable),
    /// the NEW poison classes landing (ANY FrameSlotUnrecoverable —
    /// ordinary source included — and the §4.3 stuck fence), the
    /// first poison terminal, and the internal-only states
    /// (RecreateRequired, Destroying) refusing nothing.
    #[test]
    fn the_renderer_lifecycle_poisons_terminal_slot_and_stuck_fence_errors() {
        use super::{PoisonReason, RendererLifecycle};

        // A fresh lifecycle refuses nothing; ordinary errors observe
        // nothing (the pre-fix behavior for non-terminal errors).
        let mut lifecycle = RendererLifecycle::new();
        assert_eq!(
            lifecycle.refusal(),
            None,
            "a fresh lifecycle refuses nothing"
        );
        lifecycle.observe(&RendererError::Vulkan("queue_present: ...".into()));
        lifecycle.observe(&RendererError::InjectedFault("FrameSubmit".into()));
        assert_eq!(
            lifecycle.refusal(),
            None,
            "ordinary errors never terminalize"
        );

        // CA-13 PRESERVED: a device loss latches with its operation,
        // and a later loss at another operation never overwrites.
        lifecycle.observe(&RendererError::DeviceLost {
            operation: "acquire_next_image".into(),
        });
        match lifecycle.refusal() {
            Some(RendererError::DeviceLost { operation }) => {
                assert_eq!(operation, "acquire_next_image")
            }
            other => panic!("the loss latches as before: {other:?}"),
        }
        lifecycle.observe(&RendererError::DeviceLost {
            operation: "queue_submit".into(),
        });
        match lifecycle.refusal() {
            Some(RendererError::DeviceLost { operation }) => {
                assert_eq!(operation, "acquire_next_image", "first context stable")
            }
            other => panic!("the latch keeps first-wins: {other:?}"),
        }

        // The FSU whose SOURCE is a loss latches (CA-13's wrap arm —
        // the source's context, NOT a poison).
        let mut wrap_lifecycle = RendererLifecycle::new();
        wrap_lifecycle.observe(&RendererError::FrameSlotUnrecoverable {
            source: Box::new(RendererError::DeviceLost {
                operation: "queue_submit".into(),
            }),
            release: Box::new(RendererError::Vulkan("release failed".into())),
        });
        assert!(matches!(
            wrap_lifecycle.refusal(),
            Some(RendererError::DeviceLost { .. })
        ));

        // T06's FSU release-half arm: an ordinary source with a LOSS
        // release latches with the release's context (no poison —
        // the loss is the terminal class).
        let mut release_lifecycle = RendererLifecycle::new();
        release_lifecycle.observe(&RendererError::FrameSlotUnrecoverable {
            source: Box::new(RendererError::InjectedFault("FrameSubmit".into())),
            release: Box::new(RendererError::DeviceLost {
                operation: "release submit (fence heal)".into(),
            }),
        });
        match release_lifecycle.refusal() {
            Some(RendererError::DeviceLost { operation }) => {
                assert_eq!(operation, "release submit (fence heal)")
            }
            other => panic!("the release-half loss latches: {other:?}"),
        }

        // THE NEW POISON: an FSU with NO loss on either half — the
        // audit's stranded-slot terminal class — poisons, and the
        // refusal RECONSTRUCTS the original terminal error (the
        // typed reason, never a generic message).
        let mut poisoned = RendererLifecycle::new();
        let stranded = RendererError::FrameSlotUnrecoverable {
            source: Box::new(RendererError::InjectedFault("FrameRecord".into())),
            release: Box::new(RendererError::Vulkan("release failed".into())),
        };
        poisoned.observe(&stranded);
        assert_eq!(
            poisoned.refusal(),
            Some(stranded.clone()),
            "an ordinary-source FSU poisons with the original error as the refusal"
        );
        // The first poison is terminal: a later loss does not
        // overwrite the poison class.
        poisoned.observe(&RendererError::DeviceLost {
            operation: "queue_submit".into(),
        });
        assert_eq!(
            poisoned.refusal(),
            Some(stranded),
            "the poison is terminal — a later loss does not replace it"
        );

        // The §4.3 stuck-fence class poisons the same way.
        let mut stuck = RendererLifecycle::new();
        let stuck_error = RendererError::StuckFence {
            site: "wait_slot_fence (the slot's previous submission)",
        };
        stuck.observe(&stuck_error);
        assert_eq!(
            stuck.refusal(),
            Some(stuck_error),
            "a stuck fence poisons with the typed error as the refusal"
        );
        assert!(matches!(
            stuck,
            RendererLifecycle::Poisoned {
                reason: PoisonReason::StuckFence { .. }
            }
        ));

        // The internal-only states refuse nothing (§4.1):
        // RecreateRequired is the deferred-recreation intent, NOT an
        // error state, and note_recreate's mirror is reversible.
        let mut recreating = RendererLifecycle::new();
        recreating.note_recreate(true);
        assert!(matches!(recreating, RendererLifecycle::RecreateRequired));
        assert_eq!(
            recreating.refusal(),
            None,
            "RecreateRequired refuses nothing (frames still run)"
        );
        recreating.note_recreate(false);
        assert!(matches!(recreating, RendererLifecycle::Ready));
        // A terminal state ignores the recreate mirror.
        let mut terminal = RendererLifecycle::new();
        terminal.observe(&RendererError::StuckFence { site: "x" });
        terminal.note_recreate(true);
        assert!(matches!(terminal, RendererLifecycle::Poisoned { .. }));

        // Destroying (§4.2): drop's observability state — refuses
        // nothing, and a loss observed at the disposal records
        // through the normal classification (nothing consults the
        // gate afterward; drop must complete).
        let mut destroying = RendererLifecycle::new();
        destroying.begin_destroy();
        assert!(matches!(destroying, RendererLifecycle::Destroying));
        assert_eq!(destroying.refusal(), None);
        destroying.observe(&RendererError::DeviceLost {
            operation: "device_wait_idle".into(),
        });
        assert!(matches!(destroying, RendererLifecycle::DeviceLost { .. }));
        // A terminal state does not un-terminalize at destroy.
        let mut poisoned_to_destroy = RendererLifecycle::new();
        poisoned_to_destroy.observe(&RendererError::StuckFence { site: "x" });
        poisoned_to_destroy.begin_destroy();
        assert!(matches!(
            poisoned_to_destroy,
            RendererLifecycle::Poisoned { .. }
        ));
    }

    /// T06 §4.3 / T16 §5.2: the pure fence-poll classification
    /// tables — the device consulted BEFORE a timed-out fence is
    /// called stuck. `vkGetFenceStatus` returns `SUCCESS` /
    /// `NOT_READY` / `ERROR_DEVICE_LOST` / other errors; the tables
    /// pin every arm of both consumers (the post-timeout
    /// classification and the ordered-prefix retirement poll). The
    /// real-loss arms are rig-only; the TABLES are CPU-pinned.
    #[test]
    fn the_fence_poll_classifications_table_every_arm() {
        use super::{FencePoll, FenceTimeoutClass, classify_fence_status, classify_fence_timeout};

        // The post-timeout classification (§4.3): the frame-slot class.
        // ash surfaces vkGetFenceStatus's SUCCESS as Ok(true) and its
        // NOT_READY as Ok(false) — the poll's own results, never a
        // wait-timeout result.
        assert!(matches!(
            classify_fence_timeout(Ok(true)),
            FenceTimeoutClass::Signaled
        ));
        assert!(matches!(
            classify_fence_timeout(Ok(false)),
            FenceTimeoutClass::Stuck
        ));
        assert!(matches!(
            classify_fence_timeout(Err(ftypes::Result::ERROR_DEVICE_LOST)),
            FenceTimeoutClass::DeviceLost
        ));
        for other in [
            ftypes::Result::ERROR_OUT_OF_DEVICE_MEMORY,
            ftypes::Result::ERROR_INITIALIZATION_FAILED,
            ftypes::Result::ERROR_SURFACE_LOST_KHR,
        ] {
            assert!(matches!(
                classify_fence_timeout(Err(other)),
                FenceTimeoutClass::PollError(result) if result == other
            ));
        }
        // The fence signaled between the wait and the poll is NOT a
        // timeout class at all — the poll's SUCCESS means proceed.
        assert!(!matches!(
            classify_fence_timeout(Ok(true)),
            FenceTimeoutClass::Stuck
        ));

        // The ordered-prefix poll (§5.2): the staging pool's twin.
        assert!(matches!(
            classify_fence_status(Ok(true)),
            FencePoll::Signaled
        ));
        assert!(matches!(
            classify_fence_status(Ok(false)),
            FencePoll::Pending
        ));
        assert!(matches!(
            classify_fence_status(Err(ftypes::Result::ERROR_DEVICE_LOST)),
            FencePoll::DeviceLost
        ));
        assert!(matches!(
            classify_fence_status(Err(ftypes::Result::ERROR_OUT_OF_DEVICE_MEMORY)),
            FencePoll::Failed(ftypes::Result::ERROR_OUT_OF_DEVICE_MEMORY)
        ));
    }
}

#[cfg(test)]
mod orientation {
    const SCENE_VERT_SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/scene.vert.spv"));
    const OVERLAY_VERT_SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/overlay.vert.spv"));
    const SCENE_FRAG_SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/scene.frag.spv"));
    const OVERLAY_FRAG_SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/overlay.frag.spv"));

    /// Re-parses a build-emitted SPIR-V module through the pinned
    /// naga, WITHOUT the front end's own coordinate re-adjustment
    /// (naga's spv-in `Options::adjust_coordinate_space` defaults to
    /// true and would fold the flip away — the pin must observe the
    /// emitted words exactly as the GPU receives them).
    fn parse_emitted(bytes: &[u8], name: &str) -> naga::Module {
        let options = naga::front::spv::Options {
            adjust_coordinate_space: false,
            ..Default::default()
        };
        naga::front::spv::parse_u8_slice(bytes, &options).unwrap_or_else(|error| {
            panic!("the build-emitted {name} re-parses through naga: {error:?}")
        })
    }

    /// The orientation pin's REPRESENTATION-ROBUST form (the batch-3
    /// review's corrective item 4): checks the EMITTED WORDS' dataflow
    /// directly — an access chain into the Position builtin's Y
    /// component (index 1), loaded, negated, and stored back — instead
    /// of a naga-round-trip whose expression arrangement depends on
    /// how a particular naga build reconstructs the module. The
    /// emitted shader carries the adjustment whenever this dataflow
    /// exists, however the instructions are ordered or numbered; the
    /// former structural matcher failed on equivalent-but-differently-
    /// arranged emissions (reproduced: the isolated release-profile
    /// build-script emission).
    fn spv_negates_position_y(bytes: &[u8]) -> bool {
        use std::collections::HashSet;
        // Stable SPIR-V core opcode and enum numbers.
        const OP_STORE: u32 = 62;
        const OP_LOAD: u32 = 61;
        const OP_ACCESS_CHAIN: u32 = 65;
        const OP_CONSTANT: u32 = 43;
        const OP_DECORATE: u32 = 71;
        const OP_FNEGATE: u32 = 127;
        // OpDecorate's operands are [target, Decoration, ...params]:
        // the Decoration enum value for BuiltIn, then the BuiltIn enum
        // value for Position.
        const DECORATION_BUILTIN: u32 = 11;
        const BUILTIN_POSITION: u32 = 0;

        let words: Vec<u32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| u32::from_le_bytes(*word))
            .collect();
        if words.len() < 5 || words[0] != 0x0723_0203 {
            return false;
        }
        // (opcode, operands) pairs in stream order; a malformed stream
        // (zero count or overrun) is not the adjustment.
        let mut instructions: Vec<(u32, Vec<u32>)> = Vec::new();
        let mut cursor = 5;
        while cursor < words.len() {
            let head = words[cursor];
            let count = (head >> 16) as usize;
            if count == 0 || cursor + count > words.len() {
                return false;
            }
            instructions.push((head & 0xffff, words[cursor + 1..cursor + count].to_vec()));
            cursor += count;
        }
        // The ids decorated BuiltIn Position (the gl_Position output):
        // OpDecorate [target, BuiltIn(11), Position(0)].
        let position_vars: HashSet<u32> = instructions
            .iter()
            .filter(|(opcode, operands)| {
                *opcode == OP_DECORATE
                    && operands.len() >= 3
                    && operands[1] == DECORATION_BUILTIN
                    && operands[2] == BUILTIN_POSITION
            })
            .map(|(_, operands)| operands[0])
            .collect();
        if position_vars.is_empty() {
            return false;
        }
        // The scalar-1 constant ids (the Y component's index).
        let one_constants: HashSet<u32> = instructions
            .iter()
            .filter(|(opcode, operands)| {
                *opcode == OP_CONSTANT && operands.len() == 3 && operands[2] == 1
            })
            .map(|(_, operands)| operands[1])
            .collect();
        // The dataflow: accessChain(position, 1) -> load -> negate ->
        // store back into the same access chain.
        for (opcode, operands) in &instructions {
            // [result type, result, base, index] — exactly one index.
            if *opcode != OP_ACCESS_CHAIN
                || operands.len() != 4
                || !position_vars.contains(&operands[2])
                || !one_constants.contains(&operands[3])
            {
                continue;
            }
            let access = operands[1];
            let load = instructions.iter().find_map(|(op, o)| {
                (*op == OP_LOAD && o.len() == 3 && o[2] == access).then(|| o[1])
            });
            let Some(load) = load else { continue };
            let negate = instructions.iter().find_map(|(op, o)| {
                (*op == OP_FNEGATE && o.len() == 3 && o[2] == load).then(|| o[1])
            });
            let Some(negate) = negate else { continue };
            if instructions
                .iter()
                .any(|(op, o)| *op == OP_STORE && o.len() == 2 && o[0] == access && o[1] == negate)
            {
                return true;
            }
        }
        false
    }

    /// The orientation corrective's A4 pin: the BUILD-EMITTED vertex
    /// shaders carry the compiler-generated Y-coordinate adjustment
    /// (naga 29.0.4's default `WriterFlags::ADJUST_COORDINATE_SPACE`
    /// epilogue — the OpFNegate on `gl_Position.y`), and the emitted
    /// fragment shaders carry none. This is the single authoritative
    /// Vulkan Y-axis conversion the corrected `perspective()` relies
    /// on: if a future naga/toolchain change stops emitting the
    /// adjustment, the world flips upside down again and THIS pin
    /// fails — the exact failure mode that caused the owner-reported
    /// defect (the projection used to compensate with its own second
    /// flip).
    #[test]
    fn emitted_vertex_shaders_carry_the_position_y_adjustment() {
        // Well-formedness prelude: the emitted bytes re-parse through
        // the pinned naga (the raw matcher below checks the semantics;
        // this keeps the re-parse property the pin always had).
        let _ = parse_emitted(SCENE_VERT_SPV, "scene.vert.spv");
        let _ = parse_emitted(OVERLAY_VERT_SPV, "overlay.vert.spv");
        let _ = parse_emitted(SCENE_FRAG_SPV, "scene.frag.spv");
        let _ = parse_emitted(OVERLAY_FRAG_SPV, "overlay.frag.spv");
        // The semantic pin, representation-robust (the raw dataflow on
        // the emitted words — profile- and arrangement-independent).
        assert!(
            spv_negates_position_y(SCENE_VERT_SPV),
            "the emitted scene.vert.spv must negate gl_Position.y (the naga \
             ADJUST_COORDINATE_SPACE epilogue) — its absence flips the world"
        );
        assert!(
            spv_negates_position_y(OVERLAY_VERT_SPV),
            "the emitted overlay.vert.spv must negate gl_Position.y — the \
             overlay's NDC authoring is correct only WITH the adjustment"
        );
        // Negative controls: no Position output, no adjustment to find.
        assert!(
            !spv_negates_position_y(SCENE_FRAG_SPV),
            "the fragment shader has no position output — a match here means \
             the matcher matches structure that is not the adjustment"
        );
        assert!(
            !spv_negates_position_y(OVERLAY_FRAG_SPV),
            "the fragment shader has no position output — a match here means \
             the matcher matches structure that is not the adjustment"
        );
    }
}

#[cfg(test)]
mod position_invariance {
    //! The Era-1 review's finding 19 pin: the three pipelines whose
    //! vertex position outputs must be bit-identical across
    //! separately compiled pipelines — the ordinary lit scene, the
    //! shadowed lit scene, and the wet ground's EQUAL re-draw —
    //! carry the SPIR-V `Invariant` decoration on their position
    //! outputs, emitted by the SAME pinned naga (29.0.4) that
    //! build.rs compiles them with. Equal inputs and operation
    //! order do not establish bit-identical clip positions across
    //! separately compiled pipelines (the Vulkan invariance rules);
    //! the decoration is what constrains the driver, and this pin
    //! is what observes it — if a future naga/toolchain change
    //! stops emitting `Invariant` for `@invariant`, the wet
    //! ground's EQUAL depth test loses its portability guarantee
    //! and THIS test fails.
    const LIT_SCENE_SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lit_scene.spv"));
    const LIT_SCENE_SHADOWED_SPV: &[u8] =
        include_bytes!(concat!(env!("OUT_DIR"), "/lit_scene_shadowed.spv"));
    const GROUND_REFLECT_SPV: &[u8] =
        include_bytes!(concat!(env!("OUT_DIR"), "/ground_reflect.spv"));
    // Negative controls: pipelines with position outputs that are
    // NOT part of the wet ground's EQUAL contract — the instanced
    // proxies (their instances never cover the ground quad the
    // overlay re-draws) and the sky (drawn before the scene, never
    // EQUAL-matched by the overlay). A match here means the matcher
    // fires on structure that is not the decoration.
    const INSTANCED_PROXY_SPV: &[u8] =
        include_bytes!(concat!(env!("OUT_DIR"), "/instanced_proxy.spv"));
    const SKY_SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sky.spv"));

    /// Re-parses a build-emitted SPIR-V module through the pinned
    /// naga (the orientation pin's own prelude — well-formedness of
    /// the exact bytes the GPU receives, without the front end's
    /// coordinate re-adjustment folding anything away).
    fn parse_emitted(bytes: &[u8], name: &str) -> naga::Module {
        let options = naga::front::spv::Options {
            adjust_coordinate_space: false,
            ..Default::default()
        };
        naga::front::spv::parse_u8_slice(bytes, &options).unwrap_or_else(|error| {
            panic!("the build-emitted {name} re-parses through naga: {error:?}")
        })
    }

    /// The emitted words as (opcode, operands) pairs in stream
    /// order; `None` on a malformed stream (not a valid module).
    fn instructions(bytes: &[u8]) -> Option<Vec<(u32, Vec<u32>)>> {
        let words: Vec<u32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| u32::from_le_bytes(*word))
            .collect();
        if words.len() < 5 || words[0] != 0x0723_0203 {
            return None;
        }
        let mut parsed = Vec::new();
        let mut cursor = 5;
        while cursor < words.len() {
            let head = words[cursor];
            let count = (head >> 16) as usize;
            if count == 0 || cursor + count > words.len() {
                return None;
            }
            parsed.push((head & 0xffff, words[cursor + 1..cursor + count].to_vec()));
            cursor += count;
        }
        Some(parsed)
    }

    // Stable SPIR-V core opcode and enum numbers (the orientation
    // pin's own convention): OpMemberDecorate decorates a struct
    // member, OpDecorate a whole object; the Decoration enum values
    // BuiltIn = 11 and Invariant = 18; the BuiltIn enum value
    // Position = 0.
    const OP_DECORATE: u32 = 71;
    const OP_MEMBER_DECORATE: u32 = 64;
    const DECORATION_BUILTIN: u32 = 11;
    const DECORATION_INVARIANT: u32 = 18;
    const BUILTIN_POSITION: u32 = 0;

    /// The (struct, member) pairs whose member decoration is
    /// `decoration` (with the BuiltIn parameter when required).
    fn member_pairs(
        instructions: &[(u32, Vec<u32>)],
        decoration: u32,
        parameter: Option<u32>,
    ) -> Vec<(u32, u32)> {
        instructions
            .iter()
            .filter(|(opcode, operands)| {
                *opcode == OP_MEMBER_DECORATE
                    && operands.len() >= 3
                    && operands[2] == decoration
                    && parameter.is_none_or(|value| operands.get(3) == Some(&value))
            })
            .map(|(_, operands)| (operands[0], operands[1]))
            .collect()
    }

    /// The object ids decorated `decoration` (with the BuiltIn
    /// parameter when required).
    fn decorated_ids(
        instructions: &[(u32, Vec<u32>)],
        decoration: u32,
        parameter: Option<u32>,
    ) -> Vec<u32> {
        instructions
            .iter()
            .filter(|(opcode, operands)| {
                *opcode == OP_DECORATE
                    && operands.len() >= 2
                    && operands[1] == decoration
                    && parameter.is_none_or(|value| operands.get(2) == Some(&value))
            })
            .map(|(_, operands)| operands[0])
            .collect()
    }

    /// The semantic pin: SOME position output — a struct member
    /// carrying BOTH BuiltIn(Position) and Invariant, or a whole
    /// object carrying both — exists in the emitted words. The
    /// member form is what the pinned naga emits for a WGSL struct
    /// output (`@invariant @builtin(position)`); the object form is
    /// accepted too so the pin survives an equivalent-but-rearranged
    /// emission (the orientation pin's representation-robustness
    /// lesson).
    fn marks_a_position_output_invariant(bytes: &[u8]) -> bool {
        let Some(instructions) = instructions(bytes) else {
            return false;
        };
        let position_members =
            member_pairs(&instructions, DECORATION_BUILTIN, Some(BUILTIN_POSITION));
        let invariant_members = member_pairs(&instructions, DECORATION_INVARIANT, None);
        if position_members
            .iter()
            .any(|pair| invariant_members.contains(pair))
        {
            return true;
        }
        let position_ids = decorated_ids(&instructions, DECORATION_BUILTIN, Some(BUILTIN_POSITION));
        let invariant_ids = decorated_ids(&instructions, DECORATION_INVARIANT, None);
        position_ids.iter().any(|id| invariant_ids.contains(id))
    }

    #[test]
    fn wet_equal_pipelines_mark_the_position_output_invariant() {
        // Well-formedness prelude: the emitted bytes re-parse through
        // the pinned naga before the raw matcher checks their words.
        let _ = parse_emitted(LIT_SCENE_SPV, "lit_scene.spv");
        let _ = parse_emitted(LIT_SCENE_SHADOWED_SPV, "lit_scene_shadowed.spv");
        let _ = parse_emitted(GROUND_REFLECT_SPV, "ground_reflect.spv");
        let _ = parse_emitted(INSTANCED_PROXY_SPV, "instanced_proxy.spv");
        let _ = parse_emitted(SKY_SPV, "sky.spv");
        // The semantic pin, one per EQUAL-contract pipeline.
        assert!(
            marks_a_position_output_invariant(LIT_SCENE_SPV),
            "lit_scene.spv must decorate its position output Invariant (finding 19) — \
             the wet ground's EQUAL depth test loses its cross-pipeline guarantee"
        );
        assert!(
            marks_a_position_output_invariant(LIT_SCENE_SHADOWED_SPV),
            "lit_scene_shadowed.spv must decorate its position output Invariant \
             (finding 19) — the shadowed scene must write bit-identical ground depth"
        );
        assert!(
            marks_a_position_output_invariant(GROUND_REFLECT_SPV),
            "ground_reflect.spv must decorate its position output Invariant (finding \
             19) — the EQUAL re-draw must reproduce the scene's clip positions"
        );
        // Negative controls: unmarked position outputs do not match.
        assert!(
            !marks_a_position_output_invariant(INSTANCED_PROXY_SPV),
            "instanced_proxy.spv carries no @invariant — a match here means the \
             matcher fires on structure that is not the decoration"
        );
        assert!(
            !marks_a_position_output_invariant(SKY_SPV),
            "sky.spv carries no @invariant — a match here means the matcher fires \
             on structure that is not the decoration"
        );
    }
}

#[cfg(test)]
mod shader_composition {
    //! The P4 S5 composition guard (design §6.3 + §8-S5's removal
    //! condition, made executable): the variant shells under
    //! `shaders/variants/` compose from the shared fragments under
    //! `shaders/core/` at `// @core:<name>` anchor lines; the build
    //! script performs the splice and fails on a missing core. These
    //! tests pin the SOURCE TREE's shape so a regression — a pasted-
    //! back equation, an orphaned fragment, a restored monolith —
    //! fails `cargo test`, not just review.

    use std::fs;
    use std::path::PathBuf;

    fn shaders_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("shaders")
    }

    /// (file name, text) for every `.wgsl` under `shaders/<sub>`.
    fn wgsl_sources(sub: &str) -> Vec<(String, String)> {
        let dir = shaders_dir().join(sub);
        let mut out = Vec::new();
        for entry in
            fs::read_dir(&dir).unwrap_or_else(|error| panic!("read {}: {error}", dir.display()))
        {
            let path = entry
                .unwrap_or_else(|error| panic!("read {}: {error}", dir.display()))
                .path();
            if path.extension().is_some_and(|ext| ext == "wgsl") {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                let text = fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
                out.push((name, text));
            }
        }
        out
    }

    /// A marker hits `text` only on a NON-COMMENT line: the shells'
    /// headers document the equations (the pre-S5 documentation
    /// sketches), and those comment lines are not live equation text.
    fn carries_marker(text: &str, marker: &str) -> bool {
        text.lines().any(|line| {
            let trimmed = line.trim_start();
            !trimmed.starts_with("//") && trimmed.contains(marker)
        })
    }

    /// The composition's integrity: every anchor resolves to an
    /// existing core, and every core is spliced by at least one shell
    /// (no orphaned fragments).
    #[test]
    fn every_anchor_resolves_and_every_core_is_used() {
        let mut referenced: Vec<String> = Vec::new();
        for (shell, text) in wgsl_sources("variants") {
            for line in text.lines() {
                let Some(core) = line.trim().strip_prefix("// @core:") else {
                    continue;
                };
                let core = core.trim();
                let path = shaders_dir().join("core").join(format!("{core}.wgsl"));
                assert!(
                    path.is_file(),
                    "{shell}: anchor @core:{core} does not resolve — every anchor must name a \
                     shaders/core/{core}.wgsl"
                );
                referenced.push(core.to_owned());
            }
        }
        assert!(
            !referenced.is_empty(),
            "no anchors found — the variants tree lost its composition"
        );
        for (core, _) in wgsl_sources("core") {
            let stem = core.trim_end_matches(".wgsl");
            assert!(
                referenced.iter().any(|name| name == stem),
                "core {core} is orphaned — no variant shell splices it (delete it or wire it)"
            );
        }
    }

    /// The S5 removal condition: the shared lighting/shadow/skinning/
    /// layout semantics live ONCE, in `shaders/core/` — no shell
    /// re-declares them, and each still exists somewhere (only the
    /// duplication is gone, never the semantic).
    #[test]
    fn variant_shells_carry_no_duplicated_equation_text() {
        const MARKERS: &[&str] = &[
            "fn shadow_factor",
            "fn tap_offset",
            "fn square_pow",
            "fn trailing_zeros",
            "let base = u32(i_pose.x) * 11u;",
            "let m0 = poses[base + joints.x];",
            "var shadow_map: texture_depth_2d;",
            "var<storage, read> poses: array<mat4x4<f32>>;",
            "struct FrameParams {",
            "struct MaterialParams {",
            "struct LightMatrix {",
            "let m = mat4x4<f32>(i_col0, i_col1, i_col2, i_col3);",
            "let squarings = trailing_zeros(u32(material.specular.a));",
            "let spec = square_pow(n_dot_h, squarings);",
            "shadow = shadow_factor(world_pos, n);",
            "let lit = albedo *",
        ];
        let shells = wgsl_sources("variants");
        let cores = wgsl_sources("core");
        for marker in MARKERS {
            for (shell, text) in &shells {
                assert!(
                    !carries_marker(text, marker),
                    "{shell} re-declares `{marker}` — the shared semantics must be composed \
                     from shaders/core, never duplicated in a shell"
                );
            }
            assert!(
                cores.iter().any(|(_, text)| carries_marker(text, marker)),
                "no core carries `{marker}` — the semantic went missing, not just its \
                 duplication"
            );
        }
    }

    /// The no-dual-source rule (design §8-S5): the nine pre-S5
    /// monolithic variant sources stay deleted — the composed shells
    /// are the only source of truth for the variant set.
    #[test]
    fn the_legacy_monolithic_variant_sources_are_gone() {
        const LEGACY: &[&str] = &[
            "lit_scene.wgsl",
            "lit_scene_shadowed.wgsl",
            "instanced_proxy.wgsl",
            "instanced_proxy_shadowed.wgsl",
            "instanced_proxy_skinned.wgsl",
            "instanced_proxy_skinned_shadowed.wgsl",
            "shadow_depth.wgsl",
            "shadow_depth_instanced.wgsl",
            "shadow_depth_skinned.wgsl",
        ];
        for name in LEGACY {
            assert!(
                !shaders_dir().join(name).exists(),
                "{name} exists at the shaders root — the monolithic source must stay deleted \
                 (no dual source; the composed variant owns the name now)"
            );
        }
    }
}
