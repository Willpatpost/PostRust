//! The Vulkan registry transcription — the `repr(C)` type surface the
//! measured renderer call closure requires.
//!
//! **Provenance (design `depelim-e5-design.md` §4, ruling DE-3):** every
//! type below is transcribed from the Khronos Vulkan registry, tag
//! **v1.3.281** (Apache-2.0 OR MIT; ash's own registry pin, so the parity
//! battery can cross-check byte-for-byte), via `vk.xml` — the registry is
//! the source of record; ash 0.38.0+1.3.281 is a CROSS-CHECK ONLY (its
//! constant NAMES are the vocabulary the 21-file surface already reads,
//! its layouts the battery's comparison oracle). No speculative coverage:
//! a type exists here only if the 99-command measured call surface
//! reaches it (parameters, returns, struct/array members, pNext chains)
//! or the binding constants the surface reads require it.
//!
//! **Scope:** 227 registry types + 99 table PFN aliases (the closure
//! enumeration and its counts live in
//! `~/.local/state/opencode/wave-e5-evidence/l2a-enumeration-WIP.md`).
//!
//! **Naming rules (mechanical, registry → Rust):**
//! - `VkX` → `X` (CamelCase kept); members `camelCase` → `snake_case`
//!   with acronym runs kept whole (`pipelineCacheUUID` →
//!   `pipeline_cache_uuid`); the Rust keyword `type` renames to `ty`
//!   (ash's own rename of `VkDescriptorPoolSize::type`).
//! - The registry's `Vk*FlagBits` member/parameter types transcribe as
//!   the corresponding `Vk*Flags` newtype (ash's convention; both are
//!   u32) — the FlagBits enums are the VALUE SOURCE for the Flags
//!   constants, not standalone types.
//! - Registry `api="vulkansc"` member variants are dropped (the Vulkan
//!   profile only).
//!
//! **Representation laws:** `#[repr(C)]` structs/unions in exact
//! registry member order; handles `#[repr(transparent)]` over
//! `*mut c_void` (dispatchable: Instance, PhysicalDevice, Device, Queue,
//! CommandBuffer) or `u64` (non-dispatchable) — the registry's own
//! split, both pointer-sized on x86_64/aarch64 (the recorded width
//! assumption); enums/bitmasks `#[repr(transparent)]` newtypes over
//! i32/u32 (unknown values stay representable — a driver extension
//! never becomes UB); fixed arrays `[T; N]` with the registry's literal
//! N; `pNext` chains as `*const c_void`.
//!
//! **Unsafe containment:** this module sits under `vulkan.rs`'s scoped
//! `#![allow(unsafe_code)]` — the crate's only override — and every
//! `unsafe` block below carries a per-block SAFETY comment. The types
//! themselves are plain data; the union accessors and `zeroed` Defaults
//! are the only unsafe expressions, each documented at its site.
//!
//! **Constants discipline:** bit constants and enum variants are
//! transcribed only where the measured surface names them (the 137
//! `vk::Type::CONSTANT` tokens; the enumeration rule and the full table
//! live in the evidence file). `Result` carries the 10-value protocol
//! set the wrapper/seam reads (SUCCESS, NOT_READY, TIMEOUT,
//! SUBOPTIMAL_KHR, INCOMPLETE, and the six error codes `vulkan.rs` maps
//! or the poll/enumeration paths produce) — no more.
//!
//! L2b consumes this module for the function tables (`ffi/tables.rs`)
//! and wrappers; L3's consumer landings migrate onto these types module
//! by module through the raw-handle seams (design §9).

// The PFN_* type names are the registry/spec's own C identifiers (the
// vulkan_core.h PFN naming convention — see types.rs's docs). Renaming
// them to CamelCase would break the mechanical vk.xml name mapping, so
// the C names are kept deliberately (ash's vk module carries the same
// allow for the same reason).
#![allow(non_camel_case_types)]

use core::ffi::{c_char, c_void};
use core::ptr::{null, null_mut};

// ---------------------------------------------------------------------------
// API constants (vk.xml <enums name="API Constants">, VK 1.0)
// ---------------------------------------------------------------------------

/// `VK_FALSE` — vk.xml API Constants (VK 1.0 · registry 1.3.281).
pub const FALSE: Bool32 = 0;
/// `VK_TRUE` — vk.xml API Constants (VK 1.0 · registry 1.3.281).
pub const TRUE: Bool32 = 1;
/// `VK_QUEUE_FAMILY_IGNORED` (`~0U`) — vk.xml API Constants (VK 1.0 ·
/// registry 1.3.281); the queue-family wildcard the sharing-mode paths
/// and the barrier helpers read (26 surface sites).
pub const QUEUE_FAMILY_IGNORED: u32 = !0;
/// `VK_SUBPASS_EXTERNAL` (`~0U`) — vk.xml API Constants (VK 1.0 ·
/// registry 1.3.281); the render-pass boundary subpass index the
/// dependency wiring reads (9 surface sites).
pub const SUBPASS_EXTERNAL: u32 = !0;
/// `VK_MAX_EXTENSION_NAME_SIZE` (256) — vk.xml API Constants (VK 1.0 ·
/// registry 1.3.281); the bound of `ExtensionProperties::extension_name`.
pub const MAX_EXTENSION_NAME_SIZE: u32 = 256;
/// `VK_MAX_PHYSICAL_DEVICE_NAME_SIZE` (256) — vk.xml API Constants
/// (VK 1.0 · registry 1.3.281); the bound of
/// `PhysicalDeviceProperties::device_name`.
pub const MAX_PHYSICAL_DEVICE_NAME_SIZE: u32 = 256;
/// `VK_UUID_SIZE` (16) — vk.xml API Constants (VK 1.0 · registry
/// 1.3.281); the bound of `PhysicalDeviceProperties::pipeline_cache_uuid`
/// (the registry and ash both name it `UUID_SIZE` — no invented MAX_).
pub const UUID_SIZE: u32 = 16;
/// `VK_MAX_MEMORY_TYPES` (32) — vk.xml API Constants (VK 1.0 · registry
/// 1.3.281); the bound of `PhysicalDeviceMemoryProperties::memory_types`.
pub const MAX_MEMORY_TYPES: u32 = 32;
/// `VK_MAX_MEMORY_HEAPS` (16) — vk.xml API Constants (VK 1.0 · registry
/// 1.3.281); the bound of `PhysicalDeviceMemoryProperties::memory_heaps`.
pub const MAX_MEMORY_HEAPS: u32 = 16;

// ---------------------------------------------------------------------------
// VK_MAKE_API_VERSION / VK_API_VERSION_* (vk.xml feature VK_VERSION_1_0;
// the renderer requests 1.1 — context.rs's `make_api_version(0, 1, 1, 0)`)
// ---------------------------------------------------------------------------

/// `VK_MAKE_API_VERSION` — `variant<<29 | major<<22 | minor<<12 | patch`
/// (vk.xml, VK_VERSION_1_0 · registry 1.3.281; ash's identical formula).
pub const fn make_api_version(variant: u32, major: u32, minor: u32, patch: u32) -> u32 {
    (variant << 29) | (major << 22) | (minor << 12) | patch
}
/// `VK_API_VERSION_VARIANT` — the variant field of a packed version.
pub const fn api_version_variant(version: u32) -> u32 {
    version >> 29
}
/// `VK_API_VERSION_MAJOR` — the 7-bit major field.
pub const fn api_version_major(version: u32) -> u32 {
    (version >> 22) & 0x7f
}
/// `VK_API_VERSION_MINOR` — the 10-bit minor field.
pub const fn api_version_minor(version: u32) -> u32 {
    (version >> 12) & 0x3ff
}
/// `VK_API_VERSION_PATCH` — the 12-bit patch field.
pub const fn api_version_patch(version: u32) -> u32 {
    version & 0xfff
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml type name="VkBool32".
pub type Bool32 = u32;

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml type name="VkDeviceSize".
pub type DeviceSize = u64;

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml type name="VkSampleMask".
pub type SampleMask = u32;

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkInstance" — dispatchable (pointer-sized on x86_64/aarch64; width assumption recorded).
///
/// # Safety discipline
///
/// Raw pointer representation (`*mut c_void`, ash's shape): the handle can be
/// null (the surface's `null()` comparisons); `Send`/`Sync` mirror ash's exact
/// contract (opaque values; cross-thread calls obey the loader's discipline).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instance(*mut c_void);
impl Instance {
    pub const fn null() -> Self {
        Self(null_mut())
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x as *mut c_void)
    }
    pub fn as_raw(self) -> u64 {
        self.0 as u64
    }
    pub const fn is_null(self) -> bool {
        self.0.is_null()
    }
}
impl Default for Instance {
    fn default() -> Self {
        Self::null()
    }
}
// SAFETY: ash's exact contract for Instance — an opaque handle value; sharing the token across threads obeys the loader's discipline.
unsafe impl Send for Instance {}
// SAFETY: as the Send impl above — the same opaque-value argument.
unsafe impl Sync for Instance {}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkPhysicalDevice" — dispatchable (pointer-sized on x86_64/aarch64; width assumption recorded).
///
/// # Safety discipline
///
/// Raw pointer representation (`*mut c_void`, ash's shape): the handle can be
/// null (the surface's `null()` comparisons); `Send`/`Sync` mirror ash's exact
/// contract (opaque values; cross-thread calls obey the loader's discipline).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PhysicalDevice(*mut c_void);
impl PhysicalDevice {
    pub const fn null() -> Self {
        Self(null_mut())
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x as *mut c_void)
    }
    pub fn as_raw(self) -> u64 {
        self.0 as u64
    }
    pub const fn is_null(self) -> bool {
        self.0.is_null()
    }
}
impl Default for PhysicalDevice {
    fn default() -> Self {
        Self::null()
    }
}
// SAFETY: ash's exact contract for PhysicalDevice — an opaque handle value; sharing the token across threads obeys the loader's discipline.
unsafe impl Send for PhysicalDevice {}
// SAFETY: as the Send impl above — the same opaque-value argument.
unsafe impl Sync for PhysicalDevice {}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkDevice" — dispatchable (pointer-sized on x86_64/aarch64; width assumption recorded).
///
/// # Safety discipline
///
/// Raw pointer representation (`*mut c_void`, ash's shape): the handle can be
/// null (the surface's `null()` comparisons); `Send`/`Sync` mirror ash's exact
/// contract (opaque values; cross-thread calls obey the loader's discipline).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Device(*mut c_void);
impl Device {
    pub const fn null() -> Self {
        Self(null_mut())
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x as *mut c_void)
    }
    pub fn as_raw(self) -> u64 {
        self.0 as u64
    }
    pub const fn is_null(self) -> bool {
        self.0.is_null()
    }
}
impl Default for Device {
    fn default() -> Self {
        Self::null()
    }
}
// SAFETY: ash's exact contract for Device — an opaque handle value; sharing the token across threads obeys the loader's discipline.
unsafe impl Send for Device {}
// SAFETY: as the Send impl above — the same opaque-value argument.
unsafe impl Sync for Device {}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkQueue" — dispatchable (pointer-sized on x86_64/aarch64; width assumption recorded).
///
/// # Safety discipline
///
/// Raw pointer representation (`*mut c_void`, ash's shape): the handle can be
/// null (the surface's `null()` comparisons); `Send`/`Sync` mirror ash's exact
/// contract (opaque values; cross-thread calls obey the loader's discipline).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Queue(*mut c_void);
impl Queue {
    pub const fn null() -> Self {
        Self(null_mut())
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x as *mut c_void)
    }
    pub fn as_raw(self) -> u64 {
        self.0 as u64
    }
    pub const fn is_null(self) -> bool {
        self.0.is_null()
    }
}
impl Default for Queue {
    fn default() -> Self {
        Self::null()
    }
}
// SAFETY: ash's exact contract for Queue — an opaque handle value; sharing the token across threads obeys the loader's discipline.
unsafe impl Send for Queue {}
// SAFETY: as the Send impl above — the same opaque-value argument.
unsafe impl Sync for Queue {}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkCommandBuffer" — dispatchable (pointer-sized on x86_64/aarch64; width assumption recorded).
///
/// # Safety discipline
///
/// Raw pointer representation (`*mut c_void`, ash's shape): the handle can be
/// null (the surface's `null()` comparisons); `Send`/`Sync` mirror ash's exact
/// contract (opaque values; cross-thread calls obey the loader's discipline).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandBuffer(*mut c_void);
impl CommandBuffer {
    pub const fn null() -> Self {
        Self(null_mut())
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x as *mut c_void)
    }
    pub fn as_raw(self) -> u64 {
        self.0 as u64
    }
    pub const fn is_null(self) -> bool {
        self.0.is_null()
    }
}
impl Default for CommandBuffer {
    fn default() -> Self {
        Self::null()
    }
}
// SAFETY: ash's exact contract for CommandBuffer — an opaque handle value; sharing the token across threads obeys the loader's discipline.
unsafe impl Send for CommandBuffer {}
// SAFETY: as the Send impl above — the same opaque-value argument.
unsafe impl Sync for CommandBuffer {}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkDeviceMemory" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DeviceMemory(u64);
impl DeviceMemory {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkCommandPool" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CommandPool(u64);
impl CommandPool {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkBuffer" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Buffer(u64);
impl Buffer {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkBufferView" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BufferView(u64);
impl BufferView {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkImage" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Image(u64);
impl Image {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkImageView" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ImageView(u64);
impl ImageView {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkShaderModule" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ShaderModule(u64);
impl ShaderModule {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkPipeline" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Pipeline(u64);
impl Pipeline {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkPipelineLayout" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineLayout(u64);
impl PipelineLayout {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkSampler" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Sampler(u64);
impl Sampler {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkDescriptorSet" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DescriptorSet(u64);
impl DescriptorSet {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkDescriptorSetLayout" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DescriptorSetLayout(u64);
impl DescriptorSetLayout {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkDescriptorPool" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DescriptorPool(u64);
impl DescriptorPool {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkFence" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Fence(u64);
impl Fence {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkSemaphore" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Semaphore(u64);
impl Semaphore {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkQueryPool" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct QueryPool(u64);
impl QueryPool {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkFramebuffer" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Framebuffer(u64);
impl Framebuffer {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkRenderPass" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct RenderPass(u64);
impl RenderPass {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkPipelineCache" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineCache(u64);
impl PipelineCache {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK_KHR_surface · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkSurfaceKHR" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SurfaceKHR(u64);
impl SurfaceKHR {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK_KHR_swapchain · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkSwapchainKHR" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SwapchainKHR(u64);
impl SwapchainKHR {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK_EXT_debug_utils · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml handle name="VkDebugUtilsMessengerEXT" — non-dispatchable (u64, the registry's own type).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DebugUtilsMessengerEXT(u64);
impl DebugUtilsMessengerEXT {
    pub const fn null() -> Self {
        Self(0)
    }
    pub const fn from_raw(x: u64) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u64 {
        self.0
    }
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkFramebufferCreateFlags" — bits from vk.xml <enums name="VkFramebufferCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FramebufferCreateFlags(u32);
impl FramebufferCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for FramebufferCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for FramebufferCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for FramebufferCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for FramebufferCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkQueryPoolCreateFlags" — bits from vk.xml <enums name="VkQueryPoolCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct QueryPoolCreateFlags(u32);
impl QueryPoolCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for QueryPoolCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for QueryPoolCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for QueryPoolCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for QueryPoolCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkRenderPassCreateFlags" — bits from vk.xml <enums name="VkRenderPassCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct RenderPassCreateFlags(u32);
impl RenderPassCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for RenderPassCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for RenderPassCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for RenderPassCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for RenderPassCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkSamplerCreateFlags" — bits from vk.xml <enums name="VkSamplerCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SamplerCreateFlags(u32);
impl SamplerCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for SamplerCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for SamplerCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for SamplerCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for SamplerCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineLayoutCreateFlags" — bits from vk.xml <enums name="VkPipelineLayoutCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineLayoutCreateFlags(u32);
impl PipelineLayoutCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineLayoutCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineLayoutCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineLayoutCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineLayoutCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineCacheCreateFlags" — bits from vk.xml <enums name="VkPipelineCacheCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineCacheCreateFlags(u32);
impl PipelineCacheCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineCacheCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineCacheCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineCacheCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineCacheCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineDepthStencilStateCreateFlags" — bits from vk.xml <enums name="VkPipelineDepthStencilStateCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineDepthStencilStateCreateFlags(u32);
impl PipelineDepthStencilStateCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineDepthStencilStateCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineDepthStencilStateCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineDepthStencilStateCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineDepthStencilStateCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineDynamicStateCreateFlags" — bits from vk.xml <enums name="VkPipelineDynamicStateCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineDynamicStateCreateFlags(u32);
impl PipelineDynamicStateCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineDynamicStateCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineDynamicStateCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineDynamicStateCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineDynamicStateCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineColorBlendStateCreateFlags" — bits from vk.xml <enums name="VkPipelineColorBlendStateCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineColorBlendStateCreateFlags(u32);
impl PipelineColorBlendStateCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineColorBlendStateCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineColorBlendStateCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineColorBlendStateCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineColorBlendStateCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineMultisampleStateCreateFlags" — bits from vk.xml <enums name="VkPipelineMultisampleStateCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineMultisampleStateCreateFlags(u32);
impl PipelineMultisampleStateCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineMultisampleStateCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineMultisampleStateCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineMultisampleStateCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineMultisampleStateCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineRasterizationStateCreateFlags" — bits from vk.xml <enums name="VkPipelineRasterizationStateCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineRasterizationStateCreateFlags(u32);
impl PipelineRasterizationStateCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineRasterizationStateCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineRasterizationStateCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineRasterizationStateCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineRasterizationStateCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineViewportStateCreateFlags" — bits from vk.xml <enums name="VkPipelineViewportStateCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineViewportStateCreateFlags(u32);
impl PipelineViewportStateCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineViewportStateCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineViewportStateCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineViewportStateCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineViewportStateCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineTessellationStateCreateFlags" — bits from vk.xml <enums name="VkPipelineTessellationStateCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineTessellationStateCreateFlags(u32);
impl PipelineTessellationStateCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineTessellationStateCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineTessellationStateCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineTessellationStateCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineTessellationStateCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineInputAssemblyStateCreateFlags" — bits from vk.xml <enums name="VkPipelineInputAssemblyStateCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineInputAssemblyStateCreateFlags(u32);
impl PipelineInputAssemblyStateCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineInputAssemblyStateCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineInputAssemblyStateCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineInputAssemblyStateCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineInputAssemblyStateCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineVertexInputStateCreateFlags" — bits from vk.xml <enums name="VkPipelineVertexInputStateCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineVertexInputStateCreateFlags(u32);
impl PipelineVertexInputStateCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineVertexInputStateCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineVertexInputStateCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineVertexInputStateCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineVertexInputStateCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineShaderStageCreateFlags" — bits from vk.xml <enums name="VkPipelineShaderStageCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineShaderStageCreateFlags(u32);
impl PipelineShaderStageCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineShaderStageCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineShaderStageCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineShaderStageCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineShaderStageCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkDescriptorSetLayoutCreateFlags" — bits from vk.xml <enums name="VkDescriptorSetLayoutCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DescriptorSetLayoutCreateFlags(u32);
impl DescriptorSetLayoutCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for DescriptorSetLayoutCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for DescriptorSetLayoutCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for DescriptorSetLayoutCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for DescriptorSetLayoutCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkInstanceCreateFlags" — bits from vk.xml <enums name="VkInstanceCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct InstanceCreateFlags(u32);
impl InstanceCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl InstanceCreateFlags {
    pub const ENUMERATE_PORTABILITY_KHR: Self = Self(0x1);
}
impl core::ops::BitOr for InstanceCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for InstanceCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for InstanceCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for InstanceCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkDeviceCreateFlags" — bits from vk.xml <enums name="VkDeviceCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DeviceCreateFlags(u32);
impl DeviceCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for DeviceCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for DeviceCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for DeviceCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for DeviceCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkDeviceQueueCreateFlags" — bits from vk.xml <enums name="VkDeviceQueueCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DeviceQueueCreateFlags(u32);
impl DeviceQueueCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for DeviceQueueCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for DeviceQueueCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for DeviceQueueCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for DeviceQueueCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkQueueFlags" — bits from vk.xml <enums name="VkQueueFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct QueueFlags(u32);
impl QueueFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl QueueFlags {
    pub const GRAPHICS: Self = Self(0x1);
}
impl core::ops::BitOr for QueueFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for QueueFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for QueueFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for QueueFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkMemoryPropertyFlags" — bits from vk.xml <enums name="VkMemoryPropertyFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct MemoryPropertyFlags(u32);
impl MemoryPropertyFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl MemoryPropertyFlags {
    pub const DEVICE_LOCAL: Self = Self(0x1);
    pub const HOST_COHERENT: Self = Self(0x4);
    pub const HOST_VISIBLE: Self = Self(0x2);
}
impl core::ops::BitOr for MemoryPropertyFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for MemoryPropertyFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for MemoryPropertyFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for MemoryPropertyFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkMemoryHeapFlags" — bits from vk.xml <enums name="VkMemoryHeapFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct MemoryHeapFlags(u32);
impl MemoryHeapFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for MemoryHeapFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for MemoryHeapFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for MemoryHeapFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for MemoryHeapFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkAccessFlags" — bits from vk.xml <enums name="VkAccessFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct AccessFlags(u32);
impl AccessFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl AccessFlags {
    pub const COLOR_ATTACHMENT_WRITE: Self = Self(0x100);
    pub const DEPTH_STENCIL_ATTACHMENT_WRITE: Self = Self(0x400);
    pub const HOST_READ: Self = Self(0x2000);
    pub const SHADER_READ: Self = Self(0x20);
    pub const TRANSFER_READ: Self = Self(0x800);
    pub const TRANSFER_WRITE: Self = Self(0x1000);
}
impl core::ops::BitOr for AccessFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for AccessFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for AccessFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for AccessFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkBufferUsageFlags" — bits from vk.xml <enums name="VkBufferUsageFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BufferUsageFlags(u32);
impl BufferUsageFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl BufferUsageFlags {
    pub const INDEX_BUFFER: Self = Self(0x40);
    pub const INDIRECT_BUFFER: Self = Self(0x100);
    pub const STORAGE_BUFFER: Self = Self(0x20);
    pub const TRANSFER_DST: Self = Self(0x2);
    pub const TRANSFER_SRC: Self = Self(0x1);
    pub const UNIFORM_BUFFER: Self = Self(0x10);
    pub const VERTEX_BUFFER: Self = Self(0x80);
}
impl core::ops::BitOr for BufferUsageFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for BufferUsageFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for BufferUsageFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for BufferUsageFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkBufferCreateFlags" — bits from vk.xml <enums name="VkBufferCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BufferCreateFlags(u32);
impl BufferCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for BufferCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for BufferCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for BufferCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for BufferCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkShaderStageFlags" — bits from vk.xml <enums name="VkShaderStageFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ShaderStageFlags(u32);
impl ShaderStageFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl ShaderStageFlags {
    pub const FRAGMENT: Self = Self(0x10);
    pub const VERTEX: Self = Self(0x1);
}
impl core::ops::BitOr for ShaderStageFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for ShaderStageFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for ShaderStageFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for ShaderStageFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkImageUsageFlags" — bits from vk.xml <enums name="VkImageUsageFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ImageUsageFlags(u32);
impl ImageUsageFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl ImageUsageFlags {
    pub const COLOR_ATTACHMENT: Self = Self(0x10);
    pub const DEPTH_STENCIL_ATTACHMENT: Self = Self(0x20);
    pub const SAMPLED: Self = Self(0x4);
    pub const TRANSFER_DST: Self = Self(0x2);
    pub const TRANSFER_SRC: Self = Self(0x1);
}
impl core::ops::BitOr for ImageUsageFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for ImageUsageFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for ImageUsageFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for ImageUsageFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkImageCreateFlags" — bits from vk.xml <enums name="VkImageCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ImageCreateFlags(u32);
impl ImageCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for ImageCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for ImageCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for ImageCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for ImageCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkImageViewCreateFlags" — bits from vk.xml <enums name="VkImageViewCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ImageViewCreateFlags(u32);
impl ImageViewCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for ImageViewCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for ImageViewCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for ImageViewCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for ImageViewCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineCreateFlags" — bits from vk.xml <enums name="VkPipelineCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineCreateFlags(u32);
impl PipelineCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for PipelineCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkColorComponentFlags" — bits from vk.xml <enums name="VkColorComponentFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ColorComponentFlags(u32);
impl ColorComponentFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl ColorComponentFlags {
    pub const RGBA: Self = Self(0xf);
}
impl core::ops::BitOr for ColorComponentFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for ColorComponentFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for ColorComponentFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for ColorComponentFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkFenceCreateFlags" — bits from vk.xml <enums name="VkFenceCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FenceCreateFlags(u32);
impl FenceCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl FenceCreateFlags {
    pub const SIGNALED: Self = Self(0x1);
}
impl core::ops::BitOr for FenceCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for FenceCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for FenceCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for FenceCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkSemaphoreCreateFlags" — bits from vk.xml <enums name="VkSemaphoreCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SemaphoreCreateFlags(u32);
impl SemaphoreCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for SemaphoreCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for SemaphoreCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for SemaphoreCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for SemaphoreCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkFormatFeatureFlags" — bits from vk.xml <enums name="VkFormatFeatureFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FormatFeatureFlags(u32);
impl FormatFeatureFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl FormatFeatureFlags {
    pub const DEPTH_STENCIL_ATTACHMENT: Self = Self(0x200);
}
impl core::ops::BitOr for FormatFeatureFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for FormatFeatureFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for FormatFeatureFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for FormatFeatureFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkQueryControlFlags" — bits from vk.xml <enums name="VkQueryControlFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct QueryControlFlags(u32);
impl QueryControlFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for QueryControlFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for QueryControlFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for QueryControlFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for QueryControlFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkQueryResultFlags" — bits from vk.xml <enums name="VkQueryResultFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct QueryResultFlags(u32);
impl QueryResultFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl QueryResultFlags {
    pub const TYPE_64: Self = Self(0x1);
    pub const WAIT: Self = Self(0x2);
}
impl core::ops::BitOr for QueryResultFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for QueryResultFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for QueryResultFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for QueryResultFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkShaderModuleCreateFlags" — bits from vk.xml <enums name="VkShaderModuleCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ShaderModuleCreateFlags(u32);
impl ShaderModuleCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for ShaderModuleCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for ShaderModuleCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for ShaderModuleCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for ShaderModuleCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkCommandPoolCreateFlags" — bits from vk.xml <enums name="VkCommandPoolCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CommandPoolCreateFlags(u32);
impl CommandPoolCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl CommandPoolCreateFlags {
    pub const RESET_COMMAND_BUFFER: Self = Self(0x2);
}
impl core::ops::BitOr for CommandPoolCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for CommandPoolCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for CommandPoolCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for CommandPoolCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkCommandBufferResetFlags" — bits from vk.xml <enums name="VkCommandBufferResetFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CommandBufferResetFlags(u32);
impl CommandBufferResetFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for CommandBufferResetFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for CommandBufferResetFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for CommandBufferResetFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for CommandBufferResetFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkCommandBufferUsageFlags" — bits from vk.xml <enums name="VkCommandBufferUsageFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CommandBufferUsageFlags(u32);
impl CommandBufferUsageFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl CommandBufferUsageFlags {
    pub const ONE_TIME_SUBMIT: Self = Self(0x1);
}
impl core::ops::BitOr for CommandBufferUsageFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for CommandBufferUsageFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for CommandBufferUsageFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for CommandBufferUsageFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkQueryPipelineStatisticFlags" — bits from vk.xml <enums name="VkQueryPipelineStatisticFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct QueryPipelineStatisticFlags(u32);
impl QueryPipelineStatisticFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for QueryPipelineStatisticFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for QueryPipelineStatisticFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for QueryPipelineStatisticFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for QueryPipelineStatisticFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkMemoryMapFlags" — bits from vk.xml <enums name="VkMemoryMapFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct MemoryMapFlags(u32);
impl MemoryMapFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for MemoryMapFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for MemoryMapFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for MemoryMapFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for MemoryMapFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkImageAspectFlags" — bits from vk.xml <enums name="VkImageAspectFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ImageAspectFlags(u32);
impl ImageAspectFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl ImageAspectFlags {
    pub const COLOR: Self = Self(0x1);
    pub const DEPTH: Self = Self(0x2);
    pub const STENCIL: Self = Self(0x4);
}
impl core::ops::BitOr for ImageAspectFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for ImageAspectFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for ImageAspectFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for ImageAspectFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkSubpassDescriptionFlags" — bits from vk.xml <enums name="VkSubpassDescriptionFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SubpassDescriptionFlags(u32);
impl SubpassDescriptionFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for SubpassDescriptionFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for SubpassDescriptionFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for SubpassDescriptionFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for SubpassDescriptionFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkPipelineStageFlags" — bits from vk.xml <enums name="VkPipelineStageFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineStageFlags(u32);
impl PipelineStageFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl PipelineStageFlags {
    pub const BOTTOM_OF_PIPE: Self = Self(0x2000);
    pub const COLOR_ATTACHMENT_OUTPUT: Self = Self(0x400);
    pub const EARLY_FRAGMENT_TESTS: Self = Self(0x100);
    pub const FRAGMENT_SHADER: Self = Self(0x80);
    pub const HOST: Self = Self(0x4000);
    pub const LATE_FRAGMENT_TESTS: Self = Self(0x200);
    pub const TOP_OF_PIPE: Self = Self(0x1);
    pub const TRANSFER: Self = Self(0x1000);
}
impl core::ops::BitOr for PipelineStageFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for PipelineStageFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for PipelineStageFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for PipelineStageFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkSampleCountFlags" — bits from vk.xml <enums name="VkSampleCountFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SampleCountFlags(u32);
impl SampleCountFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl SampleCountFlags {
    pub const TYPE_1: Self = Self(0x1);
}
impl core::ops::BitOr for SampleCountFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for SampleCountFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for SampleCountFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for SampleCountFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkAttachmentDescriptionFlags" — bits from vk.xml <enums name="VkAttachmentDescriptionFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct AttachmentDescriptionFlags(u32);
impl AttachmentDescriptionFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for AttachmentDescriptionFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for AttachmentDescriptionFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for AttachmentDescriptionFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for AttachmentDescriptionFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkCullModeFlags" — bits from vk.xml <enums name="VkCullModeFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CullModeFlags(u32);
impl CullModeFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl CullModeFlags {
    pub const BACK: Self = Self(0x2);
    pub const NONE: Self = Self(0x0);
}
impl core::ops::BitOr for CullModeFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for CullModeFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for CullModeFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for CullModeFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkDescriptorPoolCreateFlags" — bits from vk.xml <enums name="VkDescriptorPoolCreateFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DescriptorPoolCreateFlags(u32);
impl DescriptorPoolCreateFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for DescriptorPoolCreateFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for DescriptorPoolCreateFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for DescriptorPoolCreateFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for DescriptorPoolCreateFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkDependencyFlags" — bits from vk.xml <enums name="VkDependencyFlagBits">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DependencyFlags(u32);
impl DependencyFlags {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for DependencyFlags {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for DependencyFlags {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for DependencyFlags {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for DependencyFlags {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK_KHR_surface · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkCompositeAlphaFlagsKHR" — bits from vk.xml <enums name="VkCompositeAlphaFlagBitsKHR">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CompositeAlphaFlagsKHR(u32);
impl CompositeAlphaFlagsKHR {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl CompositeAlphaFlagsKHR {
    pub const OPAQUE: Self = Self(0x1);
}
impl core::ops::BitOr for CompositeAlphaFlagsKHR {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for CompositeAlphaFlagsKHR {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for CompositeAlphaFlagsKHR {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for CompositeAlphaFlagsKHR {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK_KHR_display · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkSurfaceTransformFlagsKHR" — bits from vk.xml <enums name="VkSurfaceTransformFlagBitsKHR">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SurfaceTransformFlagsKHR(u32);
impl SurfaceTransformFlagsKHR {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for SurfaceTransformFlagsKHR {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for SurfaceTransformFlagsKHR {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for SurfaceTransformFlagsKHR {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for SurfaceTransformFlagsKHR {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK_KHR_swapchain · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkSwapchainCreateFlagsKHR" — bits from vk.xml <enums name="VkSwapchainCreateFlagBitsKHR">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SwapchainCreateFlagsKHR(u32);
impl SwapchainCreateFlagsKHR {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for SwapchainCreateFlagsKHR {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for SwapchainCreateFlagsKHR {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for SwapchainCreateFlagsKHR {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for SwapchainCreateFlagsKHR {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK_EXT_debug_utils · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkDebugUtilsMessageSeverityFlagsEXT" — bits from vk.xml <enums name="VkDebugUtilsMessageSeverityFlagBitsEXT">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DebugUtilsMessageSeverityFlagsEXT(u32);
impl DebugUtilsMessageSeverityFlagsEXT {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl DebugUtilsMessageSeverityFlagsEXT {
    pub const ERROR: Self = Self(0x1000);
    pub const WARNING: Self = Self(0x100);
}
impl core::ops::BitOr for DebugUtilsMessageSeverityFlagsEXT {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for DebugUtilsMessageSeverityFlagsEXT {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for DebugUtilsMessageSeverityFlagsEXT {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for DebugUtilsMessageSeverityFlagsEXT {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK_EXT_debug_utils · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkDebugUtilsMessageTypeFlagsEXT" — bits from vk.xml <enums name="VkDebugUtilsMessageTypeFlagBitsEXT">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DebugUtilsMessageTypeFlagsEXT(u32);
impl DebugUtilsMessageTypeFlagsEXT {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl DebugUtilsMessageTypeFlagsEXT {
    pub const GENERAL: Self = Self(0x1);
    pub const PERFORMANCE: Self = Self(0x4);
    pub const VALIDATION: Self = Self(0x2);
}
impl core::ops::BitOr for DebugUtilsMessageTypeFlagsEXT {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for DebugUtilsMessageTypeFlagsEXT {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for DebugUtilsMessageTypeFlagsEXT {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for DebugUtilsMessageTypeFlagsEXT {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK_EXT_debug_utils · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkDebugUtilsMessengerCreateFlagsEXT" — bits from vk.xml <enums name="VkDebugUtilsMessengerCreateFlagBitsEXT">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DebugUtilsMessengerCreateFlagsEXT(u32);
impl DebugUtilsMessengerCreateFlagsEXT {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for DebugUtilsMessengerCreateFlagsEXT {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for DebugUtilsMessengerCreateFlagsEXT {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for DebugUtilsMessengerCreateFlagsEXT {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for DebugUtilsMessengerCreateFlagsEXT {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK_EXT_debug_utils · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml bitmask name="VkDebugUtilsMessengerCallbackDataFlagsEXT" — bits from vk.xml <enums name="VkDebugUtilsMessengerCallbackDataFlagBitsEXT">.
/// Named constants: exactly the bits the measured 21-file surface reads
/// (enumeration rule recorded in the module docs; ash names verified).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DebugUtilsMessengerCallbackDataFlagsEXT(u32);
impl DebugUtilsMessengerCallbackDataFlagsEXT {
    pub const fn from_raw(x: u32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> u32 {
        self.0
    }
    pub const fn empty() -> Self {
        Self(0)
    }
    /// True when `other`'s bits are a subset of `self`'s (ash's `contains`.
    /// Justified consumer: capture.rs's validation callback severity check.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
impl core::ops::BitOr for DebugUtilsMessengerCallbackDataFlagsEXT {
    type Output = Self;
    fn bitor(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }
}
impl core::ops::BitOrAssign for DebugUtilsMessengerCallbackDataFlagsEXT {
    fn bitor_assign(&mut self, r: Self) {
        *self = *self | r
    }
}
impl core::ops::BitAnd for DebugUtilsMessengerCallbackDataFlagsEXT {
    type Output = Self;
    fn bitand(self, r: Self) -> Self {
        Self(self.0 & r.0)
    }
}
impl core::ops::Not for DebugUtilsMessengerCallbackDataFlagsEXT {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkAttachmentLoadOp".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct AttachmentLoadOp(i32);
impl AttachmentLoadOp {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl AttachmentLoadOp {
    pub const CLEAR: Self = Self(1);
    pub const DONT_CARE: Self = Self(2);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkAttachmentStoreOp".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct AttachmentStoreOp(i32);
impl AttachmentStoreOp {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl AttachmentStoreOp {
    pub const DONT_CARE: Self = Self(1);
    pub const STORE: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkBlendFactor".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BlendFactor(i32);
impl BlendFactor {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl BlendFactor {
    pub const ONE: Self = Self(1);
    pub const ONE_MINUS_SRC_ALPHA: Self = Self(7);
    pub const SRC_ALPHA: Self = Self(6);
    pub const ZERO: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkBlendOp".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BlendOp(i32);
impl BlendOp {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl BlendOp {
    pub const ADD: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkBorderColor".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BorderColor(i32);
impl BorderColor {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl BorderColor {
    pub const FLOAT_OPAQUE_WHITE: Self = Self(4);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkComponentSwizzle".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ComponentSwizzle(i32);
impl ComponentSwizzle {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkCommandBufferLevel".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CommandBufferLevel(i32);
impl CommandBufferLevel {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl CommandBufferLevel {
    pub const PRIMARY: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkCompareOp".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CompareOp(i32);
impl CompareOp {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl CompareOp {
    pub const EQUAL: Self = Self(2);
    pub const LESS: Self = Self(1);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkDescriptorType".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DescriptorType(i32);
impl DescriptorType {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl DescriptorType {
    pub const COMBINED_IMAGE_SAMPLER: Self = Self(1);
    pub const SAMPLED_IMAGE: Self = Self(2);
    pub const SAMPLER: Self = Self(0);
    pub const STORAGE_BUFFER_DYNAMIC: Self = Self(9);
    pub const UNIFORM_BUFFER: Self = Self(6);
    pub const UNIFORM_BUFFER_DYNAMIC: Self = Self(8);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkDynamicState".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DynamicState(i32);
impl DynamicState {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl DynamicState {
    pub const SCISSOR: Self = Self(1);
    pub const VIEWPORT: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkPolygonMode".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PolygonMode(i32);
impl PolygonMode {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl PolygonMode {
    pub const FILL: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkFormat".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Format(i32);
impl Format {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl Format {
    pub const A8B8G8R8_SRGB_PACK32: Self = Self(57);
    pub const A8B8G8R8_UNORM_PACK32: Self = Self(51);
    pub const B8G8R8A8_SNORM: Self = Self(45);
    pub const B8G8R8A8_SRGB: Self = Self(50);
    pub const B8G8R8A8_UNORM: Self = Self(44);
    pub const D16_UNORM: Self = Self(124);
    pub const D24_UNORM_S8_UINT: Self = Self(129);
    pub const D32_SFLOAT: Self = Self(126);
    pub const R16G16B16A16_SFLOAT: Self = Self(97);
    pub const R16G16B16A16_UNORM: Self = Self(91);
    pub const R32G32B32A32_SFLOAT: Self = Self(109);
    pub const R32G32B32A32_UINT: Self = Self(107);
    pub const R32G32B32_SFLOAT: Self = Self(106);
    pub const R32G32_SFLOAT: Self = Self(103);
    pub const R5G6B5_UNORM_PACK16: Self = Self(4);
    pub const R8G8B8A8_SRGB: Self = Self(43);
    pub const R8G8B8A8_UNORM: Self = Self(37);
    pub const R8_UNORM: Self = Self(9);
    pub const UNDEFINED: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkFrontFace".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FrontFace(i32);
impl FrontFace {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl FrontFace {
    pub const CLOCKWISE: Self = Self(1);
    pub const COUNTER_CLOCKWISE: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkImageLayout".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ImageLayout(i32);
impl ImageLayout {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl ImageLayout {
    pub const COLOR_ATTACHMENT_OPTIMAL: Self = Self(2);
    pub const DEPTH_STENCIL_ATTACHMENT_OPTIMAL: Self = Self(3);
    pub const PRESENT_SRC_KHR: Self = Self(1000001002);
    pub const SHADER_READ_ONLY_OPTIMAL: Self = Self(5);
    pub const TRANSFER_DST_OPTIMAL: Self = Self(7);
    pub const TRANSFER_SRC_OPTIMAL: Self = Self(6);
    pub const UNDEFINED: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkImageTiling".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ImageTiling(i32);
impl ImageTiling {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl ImageTiling {
    pub const OPTIMAL: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkImageType".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ImageType(i32);
impl ImageType {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl ImageType {
    pub const TYPE_2D: Self = Self(1);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkImageViewType".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ImageViewType(i32);
impl ImageViewType {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl ImageViewType {
    pub const TYPE_2D: Self = Self(1);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkSharingMode".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SharingMode(i32);
impl SharingMode {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl SharingMode {
    pub const EXCLUSIVE: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkIndexType".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct IndexType(i32);
impl IndexType {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl IndexType {
    pub const UINT16: Self = Self(0);
    pub const UINT32: Self = Self(1);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkLogicOp".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct LogicOp(i32);
impl LogicOp {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkPhysicalDeviceType".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PhysicalDeviceType(i32);
impl PhysicalDeviceType {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl PhysicalDeviceType {
    pub const CPU: Self = Self(4);
    pub const DISCRETE_GPU: Self = Self(2);
    pub const INTEGRATED_GPU: Self = Self(1);
    pub const VIRTUAL_GPU: Self = Self(3);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkPipelineBindPoint".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PipelineBindPoint(i32);
impl PipelineBindPoint {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl PipelineBindPoint {
    pub const GRAPHICS: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkPrimitiveTopology".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PrimitiveTopology(i32);
impl PrimitiveTopology {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl PrimitiveTopology {
    pub const TRIANGLE_LIST: Self = Self(3);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkQueryType".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct QueryType(i32);
impl QueryType {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl QueryType {
    pub const TIMESTAMP: Self = Self(2);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkSubpassContents".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SubpassContents(i32);
impl SubpassContents {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl SubpassContents {
    pub const INLINE: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkResult".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Result(i32);
impl Result {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl Result {
    pub const SUCCESS: Self = Self(0);
    pub const NOT_READY: Self = Self(1);
    pub const TIMEOUT: Self = Self(2);
    pub const SUBOPTIMAL_KHR: Self = Self(1000001003);
    pub const INCOMPLETE: Self = Self(5);
    pub const ERROR_OUT_OF_DEVICE_MEMORY: Self = Self(-2);
    pub const ERROR_INITIALIZATION_FAILED: Self = Self(-3);
    pub const ERROR_DEVICE_LOST: Self = Self(-4);
    pub const ERROR_SURFACE_LOST_KHR: Self = Self(-1000000000);
    pub const ERROR_OUT_OF_DATE_KHR: Self = Self(-1000001004);
}
/// ash-identical variant names for the refusal-message shape
/// (`RendererError::vk` formats `{result:?}`); unknown values print
/// honestly as `Result(<n>)` instead of UB-naming a bare enum.
impl core::fmt::Debug for Result {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            x if x == Self::SUCCESS.0 => f.write_str("SUCCESS"),
            x if x == Self::NOT_READY.0 => f.write_str("NOT_READY"),
            x if x == Self::TIMEOUT.0 => f.write_str("TIMEOUT"),
            x if x == Self::SUBOPTIMAL_KHR.0 => f.write_str("SUBOPTIMAL_KHR"),
            x if x == Self::INCOMPLETE.0 => f.write_str("INCOMPLETE"),
            x if x == Self::ERROR_OUT_OF_DEVICE_MEMORY.0 => {
                f.write_str("ERROR_OUT_OF_DEVICE_MEMORY")
            }
            x if x == Self::ERROR_INITIALIZATION_FAILED.0 => {
                f.write_str("ERROR_INITIALIZATION_FAILED")
            }
            x if x == Self::ERROR_DEVICE_LOST.0 => f.write_str("ERROR_DEVICE_LOST"),
            x if x == Self::ERROR_SURFACE_LOST_KHR.0 => f.write_str("ERROR_SURFACE_LOST_KHR"),
            x if x == Self::ERROR_OUT_OF_DATE_KHR.0 => f.write_str("ERROR_OUT_OF_DATE_KHR"),
            x => write!(f, "Result({x})"),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkStencilOp".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct StencilOp(i32);
impl StencilOp {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkStructureType".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct StructureType(i32);
impl StructureType {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkSystemAllocationScope".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SystemAllocationScope(i32);
impl SystemAllocationScope {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkInternalAllocationType".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct InternalAllocationType(i32);
impl InternalAllocationType {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkSamplerAddressMode".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SamplerAddressMode(i32);
impl SamplerAddressMode {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl SamplerAddressMode {
    pub const CLAMP_TO_BORDER: Self = Self(3);
    pub const CLAMP_TO_EDGE: Self = Self(2);
    pub const REPEAT: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkFilter".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Filter(i32);
impl Filter {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl Filter {
    pub const LINEAR: Self = Self(1);
    pub const NEAREST: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkSamplerMipmapMode".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SamplerMipmapMode(i32);
impl SamplerMipmapMode {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl SamplerMipmapMode {
    pub const LINEAR: Self = Self(1);
    pub const NEAREST: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkVertexInputRate".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct VertexInputRate(i32);
impl VertexInputRate {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl VertexInputRate {
    pub const INSTANCE: Self = Self(1);
    pub const VERTEX: Self = Self(0);
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkObjectType".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ObjectType(i32);
impl ObjectType {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}

/// VK_KHR_surface · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkColorSpaceKHR".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ColorSpaceKHR(i32);
impl ColorSpaceKHR {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl ColorSpaceKHR {
    pub const SRGB_NONLINEAR: Self = Self(0);
}

/// VK_KHR_surface · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkPresentModeKHR".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PresentModeKHR(i32);
impl PresentModeKHR {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl PresentModeKHR {
    pub const FIFO: Self = Self(2);
    pub const FIFO_RELAXED: Self = Self(3);
    pub const IMMEDIATE: Self = Self(0);
    pub const MAILBOX: Self = Self(1);
}

/// VK_EXT_validation_features · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkValidationFeatureEnableEXT".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ValidationFeatureEnableEXT(i32);
impl ValidationFeatureEnableEXT {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}
impl ValidationFeatureEnableEXT {
    pub const SYNCHRONIZATION_VALIDATION: Self = Self(4);
}

/// VK_EXT_validation_features · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml enum name="VkValidationFeatureDisableEXT".
/// Named constants: exactly the variants the measured surface reads
/// (unknown i32 values stay representable — the newtype keeps driver
/// extensions from becoming UB, unlike a bare Rust enum).
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ValidationFeatureDisableEXT(i32);
impl ValidationFeatureDisableEXT {
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }
    pub const fn as_raw(self) -> i32 {
        self.0
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkOffset2D".
/// Layout: size 8, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Offset2D {
    pub x: i32,
    pub y: i32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkOffset3D".
/// Layout: size 12, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Offset3D {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkExtent2D".
/// Layout: size 8, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Extent2D {
    pub width: u32,
    pub height: u32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkExtent3D".
/// Layout: size 12, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Extent3D {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkViewport".
/// Layout: size 24, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}
impl Default for Viewport {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            min_depth: 0.0,
            max_depth: 0.0,
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkRect2D".
/// Layout: size 16, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rect2D {
    pub offset: Offset2D,
    pub extent: Extent2D,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkComponentMapping".
/// Layout: size 16, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ComponentMapping {
    pub r: ComponentSwizzle,
    pub g: ComponentSwizzle,
    pub b: ComponentSwizzle,
    pub a: ComponentSwizzle,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPhysicalDeviceProperties".
/// Layout: size 824, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PhysicalDeviceProperties {
    pub api_version: u32,
    pub driver_version: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    pub device_type: PhysicalDeviceType,
    pub device_name: [c_char; 256],
    pub pipeline_cache_uuid: [u8; 16],
    pub limits: PhysicalDeviceLimits,
    pub sparse_properties: PhysicalDeviceSparseProperties,
}
impl Default for PhysicalDeviceProperties {
    fn default() -> Self {
        Self {
            api_version: Default::default(),
            driver_version: Default::default(),
            vendor_id: Default::default(),
            device_id: Default::default(),
            device_type: Default::default(),
            device_name: [0; 256],
            pipeline_cache_uuid: [0; 16],
            limits: Default::default(),
            sparse_properties: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkExtensionProperties".
/// Layout: size 260, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExtensionProperties {
    pub extension_name: [c_char; 256],
    pub spec_version: u32,
}
impl Default for ExtensionProperties {
    fn default() -> Self {
        Self {
            extension_name: [0; 256],
            spec_version: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkApplicationInfo".
/// Layout: size 48, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ApplicationInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub p_application_name: *const c_char,
    pub application_version: u32,
    pub p_engine_name: *const c_char,
    pub engine_version: u32,
    pub api_version: u32,
}
impl ApplicationInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(0);
}
impl Default for ApplicationInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            p_application_name: null(),
            application_version: Default::default(),
            p_engine_name: null(),
            engine_version: Default::default(),
            api_version: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkAllocationCallbacks".
/// Layout: size 48, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AllocationCallbacks {
    pub p_user_data: *mut c_void,
    pub pfn_allocation: PFN_vkAllocationFunction,
    pub pfn_reallocation: PFN_vkReallocationFunction,
    pub pfn_free: PFN_vkFreeFunction,
    pub pfn_internal_allocation: PFN_vkInternalAllocationNotification,
    pub pfn_internal_free: PFN_vkInternalFreeNotification,
}
impl Default for AllocationCallbacks {
    fn default() -> Self {
        Self {
            p_user_data: null_mut(),
            pfn_allocation: None,
            pfn_reallocation: None,
            pfn_free: None,
            pfn_internal_allocation: None,
            pfn_internal_free: None,
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDeviceQueueCreateInfo".
/// Layout: size 40, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceQueueCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: DeviceQueueCreateFlags,
    pub queue_family_index: u32,
    pub queue_count: u32,
    pub p_queue_priorities: *const f32,
}
impl DeviceQueueCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(2);
}
impl Default for DeviceQueueCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            queue_family_index: Default::default(),
            queue_count: Default::default(),
            p_queue_priorities: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDeviceCreateInfo".
/// Layout: size 72, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: DeviceCreateFlags,
    pub queue_create_info_count: u32,
    pub p_queue_create_infos: *const DeviceQueueCreateInfo,
    pub enabled_layer_count: u32,
    pub pp_enabled_layer_names: *const *const c_char,
    pub enabled_extension_count: u32,
    pub pp_enabled_extension_names: *const *const c_char,
    pub p_enabled_features: *const PhysicalDeviceFeatures,
}
impl DeviceCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(3);
}
impl Default for DeviceCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            queue_create_info_count: Default::default(),
            p_queue_create_infos: null(),
            enabled_layer_count: Default::default(),
            pp_enabled_layer_names: null(),
            enabled_extension_count: Default::default(),
            pp_enabled_extension_names: null(),
            p_enabled_features: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkInstanceCreateInfo".
/// Layout: size 64, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct InstanceCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: InstanceCreateFlags,
    pub p_application_info: *const ApplicationInfo,
    pub enabled_layer_count: u32,
    pub pp_enabled_layer_names: *const *const c_char,
    pub enabled_extension_count: u32,
    pub pp_enabled_extension_names: *const *const c_char,
}
impl InstanceCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(1);
}
impl Default for InstanceCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            p_application_info: null(),
            enabled_layer_count: Default::default(),
            pp_enabled_layer_names: null(),
            enabled_extension_count: Default::default(),
            pp_enabled_extension_names: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkQueueFamilyProperties".
/// Layout: size 24, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct QueueFamilyProperties {
    pub queue_flags: QueueFlags,
    pub queue_count: u32,
    pub timestamp_valid_bits: u32,
    pub min_image_transfer_granularity: Extent3D,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPhysicalDeviceMemoryProperties".
/// Layout: size 520, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PhysicalDeviceMemoryProperties {
    pub memory_type_count: u32,
    pub memory_types: [MemoryType; 32],
    pub memory_heap_count: u32,
    pub memory_heaps: [MemoryHeap; 16],
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkMemoryAllocateInfo".
/// Layout: size 32, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemoryAllocateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub allocation_size: DeviceSize,
    pub memory_type_index: u32,
}
impl MemoryAllocateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(5);
}
impl Default for MemoryAllocateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            allocation_size: Default::default(),
            memory_type_index: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkMemoryRequirements".
/// Layout: size 24, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MemoryRequirements {
    pub size: DeviceSize,
    pub alignment: DeviceSize,
    pub memory_type_bits: u32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkMemoryType".
/// Layout: size 8, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MemoryType {
    pub property_flags: MemoryPropertyFlags,
    pub heap_index: u32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkMemoryHeap".
/// Layout: size 16, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MemoryHeap {
    pub size: DeviceSize,
    pub flags: MemoryHeapFlags,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkFormatProperties".
/// Layout: size 12, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FormatProperties {
    pub linear_tiling_features: FormatFeatureFlags,
    pub optimal_tiling_features: FormatFeatureFlags,
    pub buffer_features: FormatFeatureFlags,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkImageFormatProperties".
/// Layout: size 32, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ImageFormatProperties {
    pub max_extent: Extent3D,
    pub max_mip_levels: u32,
    pub max_array_layers: u32,
    pub sample_counts: SampleCountFlags,
    pub max_resource_size: DeviceSize,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDescriptorBufferInfo".
/// Layout: size 24, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct DescriptorBufferInfo {
    pub buffer: Buffer,
    pub offset: DeviceSize,
    pub range: DeviceSize,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDescriptorImageInfo".
/// Layout: size 24, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct DescriptorImageInfo {
    pub sampler: Sampler,
    pub image_view: ImageView,
    pub image_layout: ImageLayout,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkWriteDescriptorSet".
/// Layout: size 64, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct WriteDescriptorSet {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub dst_set: DescriptorSet,
    pub dst_binding: u32,
    pub dst_array_element: u32,
    pub descriptor_count: u32,
    pub descriptor_type: DescriptorType,
    pub p_image_info: *const DescriptorImageInfo,
    pub p_buffer_info: *const DescriptorBufferInfo,
    pub p_texel_buffer_view: *const BufferView,
}
impl WriteDescriptorSet {
    pub const STRUCTURE_TYPE: StructureType = StructureType(35);
}
impl Default for WriteDescriptorSet {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            dst_set: Default::default(),
            dst_binding: Default::default(),
            dst_array_element: Default::default(),
            descriptor_count: Default::default(),
            descriptor_type: Default::default(),
            p_image_info: null(),
            p_buffer_info: null(),
            p_texel_buffer_view: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkCopyDescriptorSet".
/// Layout: size 56, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CopyDescriptorSet {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub src_set: DescriptorSet,
    pub src_binding: u32,
    pub src_array_element: u32,
    pub dst_set: DescriptorSet,
    pub dst_binding: u32,
    pub dst_array_element: u32,
    pub descriptor_count: u32,
}
impl CopyDescriptorSet {
    pub const STRUCTURE_TYPE: StructureType = StructureType(36);
}
impl Default for CopyDescriptorSet {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            src_set: Default::default(),
            src_binding: Default::default(),
            src_array_element: Default::default(),
            dst_set: Default::default(),
            dst_binding: Default::default(),
            dst_array_element: Default::default(),
            descriptor_count: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkBufferCreateInfo".
/// Layout: size 56, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct BufferCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: BufferCreateFlags,
    pub size: DeviceSize,
    pub usage: BufferUsageFlags,
    pub sharing_mode: SharingMode,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
}
impl BufferCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(12);
}
impl Default for BufferCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            size: Default::default(),
            usage: Default::default(),
            sharing_mode: Default::default(),
            queue_family_index_count: Default::default(),
            p_queue_family_indices: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkImageSubresourceLayers".
/// Layout: size 16, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ImageSubresourceLayers {
    pub aspect_mask: ImageAspectFlags,
    pub mip_level: u32,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkImageSubresourceRange".
/// Layout: size 20, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ImageSubresourceRange {
    pub aspect_mask: ImageAspectFlags,
    pub base_mip_level: u32,
    pub level_count: u32,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkMemoryBarrier".
/// Layout: size 24, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemoryBarrier {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub src_access_mask: AccessFlags,
    pub dst_access_mask: AccessFlags,
}
impl MemoryBarrier {
    pub const STRUCTURE_TYPE: StructureType = StructureType(46);
}
impl Default for MemoryBarrier {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            src_access_mask: Default::default(),
            dst_access_mask: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkBufferMemoryBarrier".
/// Layout: size 56, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct BufferMemoryBarrier {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub src_access_mask: AccessFlags,
    pub dst_access_mask: AccessFlags,
    pub src_queue_family_index: u32,
    pub dst_queue_family_index: u32,
    pub buffer: Buffer,
    pub offset: DeviceSize,
    pub size: DeviceSize,
}
impl BufferMemoryBarrier {
    pub const STRUCTURE_TYPE: StructureType = StructureType(44);
}
impl Default for BufferMemoryBarrier {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            src_access_mask: Default::default(),
            dst_access_mask: Default::default(),
            src_queue_family_index: Default::default(),
            dst_queue_family_index: Default::default(),
            buffer: Default::default(),
            offset: Default::default(),
            size: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkImageMemoryBarrier".
/// Layout: size 72, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageMemoryBarrier {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub src_access_mask: AccessFlags,
    pub dst_access_mask: AccessFlags,
    pub old_layout: ImageLayout,
    pub new_layout: ImageLayout,
    pub src_queue_family_index: u32,
    pub dst_queue_family_index: u32,
    pub image: Image,
    pub subresource_range: ImageSubresourceRange,
}
impl ImageMemoryBarrier {
    pub const STRUCTURE_TYPE: StructureType = StructureType(45);
}
impl Default for ImageMemoryBarrier {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            src_access_mask: Default::default(),
            dst_access_mask: Default::default(),
            old_layout: Default::default(),
            new_layout: Default::default(),
            src_queue_family_index: Default::default(),
            dst_queue_family_index: Default::default(),
            image: Default::default(),
            subresource_range: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkImageCreateInfo".
/// Layout: size 88, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: ImageCreateFlags,
    pub image_type: ImageType,
    pub format: Format,
    pub extent: Extent3D,
    pub mip_levels: u32,
    pub array_layers: u32,
    pub samples: SampleCountFlags,
    pub tiling: ImageTiling,
    pub usage: ImageUsageFlags,
    pub sharing_mode: SharingMode,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
    pub initial_layout: ImageLayout,
}
impl ImageCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(14);
}
impl Default for ImageCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            image_type: Default::default(),
            format: Default::default(),
            extent: Default::default(),
            mip_levels: Default::default(),
            array_layers: Default::default(),
            samples: Default::default(),
            tiling: Default::default(),
            usage: Default::default(),
            sharing_mode: Default::default(),
            queue_family_index_count: Default::default(),
            p_queue_family_indices: null(),
            initial_layout: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkImageViewCreateInfo".
/// Layout: size 80, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageViewCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: ImageViewCreateFlags,
    pub image: Image,
    pub view_type: ImageViewType,
    pub format: Format,
    pub components: ComponentMapping,
    pub subresource_range: ImageSubresourceRange,
}
impl ImageViewCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(15);
}
impl Default for ImageViewCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            image: Default::default(),
            view_type: Default::default(),
            format: Default::default(),
            components: Default::default(),
            subresource_range: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkBufferCopy".
/// Layout: size 24, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BufferCopy {
    pub src_offset: DeviceSize,
    pub dst_offset: DeviceSize,
    pub size: DeviceSize,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkBufferImageCopy".
/// Layout: size 56, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BufferImageCopy {
    pub buffer_offset: DeviceSize,
    pub buffer_row_length: u32,
    pub buffer_image_height: u32,
    pub image_subresource: ImageSubresourceLayers,
    pub image_offset: Offset3D,
    pub image_extent: Extent3D,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkShaderModuleCreateInfo".
/// Layout: size 40, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShaderModuleCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: ShaderModuleCreateFlags,
    pub code_size: usize,
    pub p_code: *const u32,
}
impl ShaderModuleCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(16);
}
impl Default for ShaderModuleCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            code_size: Default::default(),
            p_code: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDescriptorSetLayoutBinding".
/// Layout: size 24, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DescriptorSetLayoutBinding {
    pub binding: u32,
    pub descriptor_type: DescriptorType,
    pub descriptor_count: u32,
    pub stage_flags: ShaderStageFlags,
    pub p_immutable_samplers: *const Sampler,
}
impl Default for DescriptorSetLayoutBinding {
    fn default() -> Self {
        Self {
            binding: Default::default(),
            descriptor_type: Default::default(),
            descriptor_count: Default::default(),
            stage_flags: Default::default(),
            p_immutable_samplers: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDescriptorSetLayoutCreateInfo".
/// Layout: size 32, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DescriptorSetLayoutCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: DescriptorSetLayoutCreateFlags,
    pub binding_count: u32,
    pub p_bindings: *const DescriptorSetLayoutBinding,
}
impl DescriptorSetLayoutCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(32);
}
impl Default for DescriptorSetLayoutCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            binding_count: Default::default(),
            p_bindings: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDescriptorPoolSize".
/// Layout: size 8, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct DescriptorPoolSize {
    pub ty: DescriptorType,
    pub descriptor_count: u32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDescriptorPoolCreateInfo".
/// Layout: size 40, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DescriptorPoolCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: DescriptorPoolCreateFlags,
    pub max_sets: u32,
    pub pool_size_count: u32,
    pub p_pool_sizes: *const DescriptorPoolSize,
}
impl DescriptorPoolCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(33);
}
impl Default for DescriptorPoolCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            max_sets: Default::default(),
            pool_size_count: Default::default(),
            p_pool_sizes: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDescriptorSetAllocateInfo".
/// Layout: size 40, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DescriptorSetAllocateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub descriptor_pool: DescriptorPool,
    pub descriptor_set_count: u32,
    pub p_set_layouts: *const DescriptorSetLayout,
}
impl DescriptorSetAllocateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(34);
}
impl Default for DescriptorSetAllocateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            descriptor_pool: Default::default(),
            descriptor_set_count: Default::default(),
            p_set_layouts: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkSpecializationMapEntry".
/// Layout: size 16, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SpecializationMapEntry {
    pub constant_id: u32,
    pub offset: u32,
    pub size: usize,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkSpecializationInfo".
/// Layout: size 32, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpecializationInfo {
    pub map_entry_count: u32,
    pub p_map_entries: *const SpecializationMapEntry,
    pub data_size: usize,
    pub p_data: *const c_void,
}
impl Default for SpecializationInfo {
    fn default() -> Self {
        Self {
            map_entry_count: Default::default(),
            p_map_entries: null(),
            data_size: Default::default(),
            p_data: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineShaderStageCreateInfo".
/// Layout: size 48, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipelineShaderStageCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineShaderStageCreateFlags,
    pub stage: ShaderStageFlags,
    pub module: ShaderModule,
    pub p_name: *const c_char,
    pub p_specialization_info: *const SpecializationInfo,
}
impl PipelineShaderStageCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(18);
}
impl Default for PipelineShaderStageCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            stage: Default::default(),
            module: Default::default(),
            p_name: null(),
            p_specialization_info: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkVertexInputBindingDescription".
/// Layout: size 12, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct VertexInputBindingDescription {
    pub binding: u32,
    pub stride: u32,
    pub input_rate: VertexInputRate,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkVertexInputAttributeDescription".
/// Layout: size 16, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct VertexInputAttributeDescription {
    pub location: u32,
    pub binding: u32,
    pub format: Format,
    pub offset: u32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineVertexInputStateCreateInfo".
/// Layout: size 48, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipelineVertexInputStateCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineVertexInputStateCreateFlags,
    pub vertex_binding_description_count: u32,
    pub p_vertex_binding_descriptions: *const VertexInputBindingDescription,
    pub vertex_attribute_description_count: u32,
    pub p_vertex_attribute_descriptions: *const VertexInputAttributeDescription,
}
impl PipelineVertexInputStateCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(19);
}
impl Default for PipelineVertexInputStateCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            vertex_binding_description_count: Default::default(),
            p_vertex_binding_descriptions: null(),
            vertex_attribute_description_count: Default::default(),
            p_vertex_attribute_descriptions: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineInputAssemblyStateCreateInfo".
/// Layout: size 32, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipelineInputAssemblyStateCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineInputAssemblyStateCreateFlags,
    pub topology: PrimitiveTopology,
    pub primitive_restart_enable: Bool32,
}
impl PipelineInputAssemblyStateCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(20);
}
impl Default for PipelineInputAssemblyStateCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            topology: Default::default(),
            primitive_restart_enable: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineTessellationStateCreateInfo".
/// Layout: size 24, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipelineTessellationStateCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineTessellationStateCreateFlags,
    pub patch_control_points: u32,
}
impl PipelineTessellationStateCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(21);
}
impl Default for PipelineTessellationStateCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            patch_control_points: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineViewportStateCreateInfo".
/// Layout: size 48, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipelineViewportStateCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineViewportStateCreateFlags,
    pub viewport_count: u32,
    pub p_viewports: *const Viewport,
    pub scissor_count: u32,
    pub p_scissors: *const Rect2D,
}
impl PipelineViewportStateCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(22);
}
impl Default for PipelineViewportStateCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            viewport_count: Default::default(),
            p_viewports: null(),
            scissor_count: Default::default(),
            p_scissors: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineRasterizationStateCreateInfo".
/// Layout: size 64, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineRasterizationStateCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineRasterizationStateCreateFlags,
    pub depth_clamp_enable: Bool32,
    pub rasterizer_discard_enable: Bool32,
    pub polygon_mode: PolygonMode,
    pub cull_mode: CullModeFlags,
    pub front_face: FrontFace,
    pub depth_bias_enable: Bool32,
    pub depth_bias_constant_factor: f32,
    pub depth_bias_clamp: f32,
    pub depth_bias_slope_factor: f32,
    pub line_width: f32,
}
impl PipelineRasterizationStateCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(23);
}
impl Default for PipelineRasterizationStateCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            depth_clamp_enable: Default::default(),
            rasterizer_discard_enable: Default::default(),
            polygon_mode: Default::default(),
            cull_mode: Default::default(),
            front_face: Default::default(),
            depth_bias_enable: Default::default(),
            depth_bias_constant_factor: 0.0,
            depth_bias_clamp: 0.0,
            depth_bias_slope_factor: 0.0,
            line_width: 0.0,
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineMultisampleStateCreateInfo".
/// Layout: size 48, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineMultisampleStateCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineMultisampleStateCreateFlags,
    pub rasterization_samples: SampleCountFlags,
    pub sample_shading_enable: Bool32,
    pub min_sample_shading: f32,
    pub p_sample_mask: *const SampleMask,
    pub alpha_to_coverage_enable: Bool32,
    pub alpha_to_one_enable: Bool32,
}
impl PipelineMultisampleStateCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(24);
}
impl Default for PipelineMultisampleStateCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            rasterization_samples: Default::default(),
            sample_shading_enable: Default::default(),
            min_sample_shading: 0.0,
            p_sample_mask: null(),
            alpha_to_coverage_enable: Default::default(),
            alpha_to_one_enable: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineColorBlendAttachmentState".
/// Layout: size 32, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PipelineColorBlendAttachmentState {
    pub blend_enable: Bool32,
    pub src_color_blend_factor: BlendFactor,
    pub dst_color_blend_factor: BlendFactor,
    pub color_blend_op: BlendOp,
    pub src_alpha_blend_factor: BlendFactor,
    pub dst_alpha_blend_factor: BlendFactor,
    pub alpha_blend_op: BlendOp,
    pub color_write_mask: ColorComponentFlags,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineColorBlendStateCreateInfo".
/// Layout: size 56, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineColorBlendStateCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineColorBlendStateCreateFlags,
    pub logic_op_enable: Bool32,
    pub logic_op: LogicOp,
    pub attachment_count: u32,
    pub p_attachments: *const PipelineColorBlendAttachmentState,
    pub blend_constants: [f32; 4],
}
impl PipelineColorBlendStateCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(26);
}
impl Default for PipelineColorBlendStateCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            logic_op_enable: Default::default(),
            logic_op: Default::default(),
            attachment_count: Default::default(),
            p_attachments: null(),
            blend_constants: [0.0; 4],
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineDynamicStateCreateInfo".
/// Layout: size 32, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipelineDynamicStateCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineDynamicStateCreateFlags,
    pub dynamic_state_count: u32,
    pub p_dynamic_states: *const DynamicState,
}
impl PipelineDynamicStateCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(27);
}
impl Default for PipelineDynamicStateCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            dynamic_state_count: Default::default(),
            p_dynamic_states: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkStencilOpState".
/// Layout: size 28, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct StencilOpState {
    pub fail_op: StencilOp,
    pub pass_op: StencilOp,
    pub depth_fail_op: StencilOp,
    pub compare_op: CompareOp,
    pub compare_mask: u32,
    pub write_mask: u32,
    pub reference: u32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineDepthStencilStateCreateInfo".
/// Layout: size 104, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PipelineDepthStencilStateCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineDepthStencilStateCreateFlags,
    pub depth_test_enable: Bool32,
    pub depth_write_enable: Bool32,
    pub depth_compare_op: CompareOp,
    pub depth_bounds_test_enable: Bool32,
    pub stencil_test_enable: Bool32,
    pub front: StencilOpState,
    pub back: StencilOpState,
    pub min_depth_bounds: f32,
    pub max_depth_bounds: f32,
}
impl PipelineDepthStencilStateCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(25);
}
impl Default for PipelineDepthStencilStateCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            depth_test_enable: Default::default(),
            depth_write_enable: Default::default(),
            depth_compare_op: Default::default(),
            depth_bounds_test_enable: Default::default(),
            stencil_test_enable: Default::default(),
            front: Default::default(),
            back: Default::default(),
            min_depth_bounds: 0.0,
            max_depth_bounds: 0.0,
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkGraphicsPipelineCreateInfo".
/// Layout: size 144, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct GraphicsPipelineCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineCreateFlags,
    pub stage_count: u32,
    pub p_stages: *const PipelineShaderStageCreateInfo,
    pub p_vertex_input_state: *const PipelineVertexInputStateCreateInfo,
    pub p_input_assembly_state: *const PipelineInputAssemblyStateCreateInfo,
    pub p_tessellation_state: *const PipelineTessellationStateCreateInfo,
    pub p_viewport_state: *const PipelineViewportStateCreateInfo,
    pub p_rasterization_state: *const PipelineRasterizationStateCreateInfo,
    pub p_multisample_state: *const PipelineMultisampleStateCreateInfo,
    pub p_depth_stencil_state: *const PipelineDepthStencilStateCreateInfo,
    pub p_color_blend_state: *const PipelineColorBlendStateCreateInfo,
    pub p_dynamic_state: *const PipelineDynamicStateCreateInfo,
    pub layout: PipelineLayout,
    pub render_pass: RenderPass,
    pub subpass: u32,
    pub base_pipeline_handle: Pipeline,
    pub base_pipeline_index: i32,
}
impl GraphicsPipelineCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(28);
}
impl Default for GraphicsPipelineCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            stage_count: Default::default(),
            p_stages: null(),
            p_vertex_input_state: null(),
            p_input_assembly_state: null(),
            p_tessellation_state: null(),
            p_viewport_state: null(),
            p_rasterization_state: null(),
            p_multisample_state: null(),
            p_depth_stencil_state: null(),
            p_color_blend_state: null(),
            p_dynamic_state: null(),
            layout: Default::default(),
            render_pass: Default::default(),
            subpass: Default::default(),
            base_pipeline_handle: Default::default(),
            base_pipeline_index: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineCacheCreateInfo".
/// Layout: size 40, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipelineCacheCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineCacheCreateFlags,
    pub initial_data_size: usize,
    pub p_initial_data: *const c_void,
}
impl PipelineCacheCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(17);
}
impl Default for PipelineCacheCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            initial_data_size: Default::default(),
            p_initial_data: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPushConstantRange".
/// Layout: size 12, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PushConstantRange {
    pub stage_flags: ShaderStageFlags,
    pub offset: u32,
    pub size: u32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPipelineLayoutCreateInfo".
/// Layout: size 48, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipelineLayoutCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: PipelineLayoutCreateFlags,
    pub set_layout_count: u32,
    pub p_set_layouts: *const DescriptorSetLayout,
    pub push_constant_range_count: u32,
    pub p_push_constant_ranges: *const PushConstantRange,
}
impl PipelineLayoutCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(30);
}
impl Default for PipelineLayoutCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            set_layout_count: Default::default(),
            p_set_layouts: null(),
            push_constant_range_count: Default::default(),
            p_push_constant_ranges: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkSamplerCreateInfo".
/// Layout: size 80, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SamplerCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: SamplerCreateFlags,
    pub mag_filter: Filter,
    pub min_filter: Filter,
    pub mipmap_mode: SamplerMipmapMode,
    pub address_mode_u: SamplerAddressMode,
    pub address_mode_v: SamplerAddressMode,
    pub address_mode_w: SamplerAddressMode,
    pub mip_lod_bias: f32,
    pub anisotropy_enable: Bool32,
    pub max_anisotropy: f32,
    pub compare_enable: Bool32,
    pub compare_op: CompareOp,
    pub min_lod: f32,
    pub max_lod: f32,
    pub border_color: BorderColor,
    pub unnormalized_coordinates: Bool32,
}
impl SamplerCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(31);
}
impl Default for SamplerCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            mag_filter: Default::default(),
            min_filter: Default::default(),
            mipmap_mode: Default::default(),
            address_mode_u: Default::default(),
            address_mode_v: Default::default(),
            address_mode_w: Default::default(),
            mip_lod_bias: 0.0,
            anisotropy_enable: Default::default(),
            max_anisotropy: 0.0,
            compare_enable: Default::default(),
            compare_op: Default::default(),
            min_lod: 0.0,
            max_lod: 0.0,
            border_color: Default::default(),
            unnormalized_coordinates: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkCommandPoolCreateInfo".
/// Layout: size 24, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandPoolCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: CommandPoolCreateFlags,
    pub queue_family_index: u32,
}
impl CommandPoolCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(39);
}
impl Default for CommandPoolCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            queue_family_index: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkCommandBufferAllocateInfo".
/// Layout: size 32, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandBufferAllocateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub command_pool: CommandPool,
    pub level: CommandBufferLevel,
    pub command_buffer_count: u32,
}
impl CommandBufferAllocateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(40);
}
impl Default for CommandBufferAllocateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            command_pool: Default::default(),
            level: Default::default(),
            command_buffer_count: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkCommandBufferInheritanceInfo".
/// Layout: size 56, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandBufferInheritanceInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub render_pass: RenderPass,
    pub subpass: u32,
    pub framebuffer: Framebuffer,
    pub occlusion_query_enable: Bool32,
    pub query_flags: QueryControlFlags,
    pub pipeline_statistics: QueryPipelineStatisticFlags,
}
impl CommandBufferInheritanceInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(41);
}
impl Default for CommandBufferInheritanceInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            render_pass: Default::default(),
            subpass: Default::default(),
            framebuffer: Default::default(),
            occlusion_query_enable: Default::default(),
            query_flags: Default::default(),
            pipeline_statistics: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkCommandBufferBeginInfo".
/// Layout: size 32, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandBufferBeginInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: CommandBufferUsageFlags,
    pub p_inheritance_info: *const CommandBufferInheritanceInfo,
}
impl CommandBufferBeginInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(42);
}
impl Default for CommandBufferBeginInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            p_inheritance_info: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkRenderPassBeginInfo".
/// Layout: size 64, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RenderPassBeginInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub render_pass: RenderPass,
    pub framebuffer: Framebuffer,
    pub render_area: Rect2D,
    pub clear_value_count: u32,
    pub p_clear_values: *const ClearValue,
}
impl RenderPassBeginInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(43);
}
impl Default for RenderPassBeginInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            render_pass: Default::default(),
            framebuffer: Default::default(),
            render_area: Default::default(),
            clear_value_count: Default::default(),
            p_clear_values: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml union name="VkClearColorValue".
/// Layout: size 16, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
///
/// # Union discipline
///
/// `#[repr(C)]` union: reading a field other than the one last written is
/// unsafe (the vulkan.rs manifest's discipline — the passes construct
/// ClearValue color/depth arms explicitly; reads only via the arm the
/// driver was told to read).
#[repr(C)]
#[derive(Clone, Copy)]
pub union ClearColorValue {
    pub float32: [f32; 4],
    pub int32: [i32; 4],
    pub uint32: [u32; 4],
}
impl Default for ClearColorValue {
    fn default() -> Self {
        // SAFETY: the registry's zero-init contract for clear values —
        // all-zero bits are a valid (empty) value for every arm the
        // surface reads (color floats/integers and depth/stencil).
        unsafe { core::mem::zeroed() }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkClearDepthStencilValue".
/// Layout: size 8, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClearDepthStencilValue {
    pub depth: f32,
    pub stencil: u32,
}
impl Default for ClearDepthStencilValue {
    fn default() -> Self {
        Self {
            depth: 0.0,
            stencil: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml union name="VkClearValue".
/// Layout: size 16, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
///
/// # Union discipline
///
/// `#[repr(C)]` union: reading a field other than the one last written is
/// unsafe (the vulkan.rs manifest's discipline — the passes construct
/// ClearValue color/depth arms explicitly; reads only via the arm the
/// driver was told to read).
#[repr(C)]
#[derive(Clone, Copy)]
pub union ClearValue {
    pub color: ClearColorValue,
    pub depth_stencil: ClearDepthStencilValue,
}
impl Default for ClearValue {
    fn default() -> Self {
        // SAFETY: the registry's zero-init contract for clear values —
        // all-zero bits are a valid (empty) value for every arm the
        // surface reads (color floats/integers and depth/stencil).
        unsafe { core::mem::zeroed() }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkAttachmentDescription".
/// Layout: size 36, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AttachmentDescription {
    pub flags: AttachmentDescriptionFlags,
    pub format: Format,
    pub samples: SampleCountFlags,
    pub load_op: AttachmentLoadOp,
    pub store_op: AttachmentStoreOp,
    pub stencil_load_op: AttachmentLoadOp,
    pub stencil_store_op: AttachmentStoreOp,
    pub initial_layout: ImageLayout,
    pub final_layout: ImageLayout,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkAttachmentReference".
/// Layout: size 8, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AttachmentReference {
    pub attachment: u32,
    pub layout: ImageLayout,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkSubpassDescription".
/// Layout: size 72, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubpassDescription {
    pub flags: SubpassDescriptionFlags,
    pub pipeline_bind_point: PipelineBindPoint,
    pub input_attachment_count: u32,
    pub p_input_attachments: *const AttachmentReference,
    pub color_attachment_count: u32,
    pub p_color_attachments: *const AttachmentReference,
    pub p_resolve_attachments: *const AttachmentReference,
    pub p_depth_stencil_attachment: *const AttachmentReference,
    pub preserve_attachment_count: u32,
    pub p_preserve_attachments: *const u32,
}
impl Default for SubpassDescription {
    fn default() -> Self {
        Self {
            flags: Default::default(),
            pipeline_bind_point: Default::default(),
            input_attachment_count: Default::default(),
            p_input_attachments: null(),
            color_attachment_count: Default::default(),
            p_color_attachments: null(),
            p_resolve_attachments: null(),
            p_depth_stencil_attachment: null(),
            preserve_attachment_count: Default::default(),
            p_preserve_attachments: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkSubpassDependency".
/// Layout: size 28, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SubpassDependency {
    pub src_subpass: u32,
    pub dst_subpass: u32,
    pub src_stage_mask: PipelineStageFlags,
    pub dst_stage_mask: PipelineStageFlags,
    pub src_access_mask: AccessFlags,
    pub dst_access_mask: AccessFlags,
    pub dependency_flags: DependencyFlags,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkRenderPassCreateInfo".
/// Layout: size 64, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RenderPassCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: RenderPassCreateFlags,
    pub attachment_count: u32,
    pub p_attachments: *const AttachmentDescription,
    pub subpass_count: u32,
    pub p_subpasses: *const SubpassDescription,
    pub dependency_count: u32,
    pub p_dependencies: *const SubpassDependency,
}
impl RenderPassCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(38);
}
impl Default for RenderPassCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            attachment_count: Default::default(),
            p_attachments: null(),
            subpass_count: Default::default(),
            p_subpasses: null(),
            dependency_count: Default::default(),
            p_dependencies: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkFenceCreateInfo".
/// Layout: size 24, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FenceCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: FenceCreateFlags,
}
impl FenceCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(8);
}
impl Default for FenceCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPhysicalDeviceFeatures".
/// Layout: size 220, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PhysicalDeviceFeatures {
    pub robust_buffer_access: Bool32,
    pub full_draw_index_uint32: Bool32,
    pub image_cube_array: Bool32,
    pub independent_blend: Bool32,
    pub geometry_shader: Bool32,
    pub tessellation_shader: Bool32,
    pub sample_rate_shading: Bool32,
    pub dual_src_blend: Bool32,
    pub logic_op: Bool32,
    pub multi_draw_indirect: Bool32,
    pub draw_indirect_first_instance: Bool32,
    pub depth_clamp: Bool32,
    pub depth_bias_clamp: Bool32,
    pub fill_mode_non_solid: Bool32,
    pub depth_bounds: Bool32,
    pub wide_lines: Bool32,
    pub large_points: Bool32,
    pub alpha_to_one: Bool32,
    pub multi_viewport: Bool32,
    pub sampler_anisotropy: Bool32,
    pub texture_compression_etc2: Bool32,
    pub texture_compression_astc_ldr: Bool32,
    pub texture_compression_bc: Bool32,
    pub occlusion_query_precise: Bool32,
    pub pipeline_statistics_query: Bool32,
    pub vertex_pipeline_stores_and_atomics: Bool32,
    pub fragment_stores_and_atomics: Bool32,
    pub shader_tessellation_and_geometry_point_size: Bool32,
    pub shader_image_gather_extended: Bool32,
    pub shader_storage_image_extended_formats: Bool32,
    pub shader_storage_image_multisample: Bool32,
    pub shader_storage_image_read_without_format: Bool32,
    pub shader_storage_image_write_without_format: Bool32,
    pub shader_uniform_buffer_array_dynamic_indexing: Bool32,
    pub shader_sampled_image_array_dynamic_indexing: Bool32,
    pub shader_storage_buffer_array_dynamic_indexing: Bool32,
    pub shader_storage_image_array_dynamic_indexing: Bool32,
    pub shader_clip_distance: Bool32,
    pub shader_cull_distance: Bool32,
    pub shader_float64: Bool32,
    pub shader_int64: Bool32,
    pub shader_int16: Bool32,
    pub shader_resource_residency: Bool32,
    pub shader_resource_min_lod: Bool32,
    pub sparse_binding: Bool32,
    pub sparse_residency_buffer: Bool32,
    pub sparse_residency_image2_d: Bool32,
    pub sparse_residency_image3_d: Bool32,
    pub sparse_residency2_samples: Bool32,
    pub sparse_residency4_samples: Bool32,
    pub sparse_residency8_samples: Bool32,
    pub sparse_residency16_samples: Bool32,
    pub sparse_residency_aliased: Bool32,
    pub variable_multisample_rate: Bool32,
    pub inherited_queries: Bool32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPhysicalDeviceSparseProperties".
/// Layout: size 20, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PhysicalDeviceSparseProperties {
    pub residency_standard2_d_block_shape: Bool32,
    pub residency_standard2_d_multisample_block_shape: Bool32,
    pub residency_standard3_d_block_shape: Bool32,
    pub residency_aligned_mip_size: Bool32,
    pub residency_non_resident_strict: Bool32,
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPhysicalDeviceLimits".
/// Layout: size 504, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PhysicalDeviceLimits {
    pub max_image_dimension1_d: u32,
    pub max_image_dimension2_d: u32,
    pub max_image_dimension3_d: u32,
    pub max_image_dimension_cube: u32,
    pub max_image_array_layers: u32,
    pub max_texel_buffer_elements: u32,
    pub max_uniform_buffer_range: u32,
    pub max_storage_buffer_range: u32,
    pub max_push_constants_size: u32,
    pub max_memory_allocation_count: u32,
    pub max_sampler_allocation_count: u32,
    pub buffer_image_granularity: DeviceSize,
    pub sparse_address_space_size: DeviceSize,
    pub max_bound_descriptor_sets: u32,
    pub max_per_stage_descriptor_samplers: u32,
    pub max_per_stage_descriptor_uniform_buffers: u32,
    pub max_per_stage_descriptor_storage_buffers: u32,
    pub max_per_stage_descriptor_sampled_images: u32,
    pub max_per_stage_descriptor_storage_images: u32,
    pub max_per_stage_descriptor_input_attachments: u32,
    pub max_per_stage_resources: u32,
    pub max_descriptor_set_samplers: u32,
    pub max_descriptor_set_uniform_buffers: u32,
    pub max_descriptor_set_uniform_buffers_dynamic: u32,
    pub max_descriptor_set_storage_buffers: u32,
    pub max_descriptor_set_storage_buffers_dynamic: u32,
    pub max_descriptor_set_sampled_images: u32,
    pub max_descriptor_set_storage_images: u32,
    pub max_descriptor_set_input_attachments: u32,
    pub max_vertex_input_attributes: u32,
    pub max_vertex_input_bindings: u32,
    pub max_vertex_input_attribute_offset: u32,
    pub max_vertex_input_binding_stride: u32,
    pub max_vertex_output_components: u32,
    pub max_tessellation_generation_level: u32,
    pub max_tessellation_patch_size: u32,
    pub max_tessellation_control_per_vertex_input_components: u32,
    pub max_tessellation_control_per_vertex_output_components: u32,
    pub max_tessellation_control_per_patch_output_components: u32,
    pub max_tessellation_control_total_output_components: u32,
    pub max_tessellation_evaluation_input_components: u32,
    pub max_tessellation_evaluation_output_components: u32,
    pub max_geometry_shader_invocations: u32,
    pub max_geometry_input_components: u32,
    pub max_geometry_output_components: u32,
    pub max_geometry_output_vertices: u32,
    pub max_geometry_total_output_components: u32,
    pub max_fragment_input_components: u32,
    pub max_fragment_output_attachments: u32,
    pub max_fragment_dual_src_attachments: u32,
    pub max_fragment_combined_output_resources: u32,
    pub max_compute_shared_memory_size: u32,
    pub max_compute_work_group_count: [u32; 3],
    pub max_compute_work_group_invocations: u32,
    pub max_compute_work_group_size: [u32; 3],
    pub sub_pixel_precision_bits: u32,
    pub sub_texel_precision_bits: u32,
    pub mipmap_precision_bits: u32,
    pub max_draw_indexed_index_value: u32,
    pub max_draw_indirect_count: u32,
    pub max_sampler_lod_bias: f32,
    pub max_sampler_anisotropy: f32,
    pub max_viewports: u32,
    pub max_viewport_dimensions: [u32; 2],
    pub viewport_bounds_range: [f32; 2],
    pub viewport_sub_pixel_bits: u32,
    pub min_memory_map_alignment: usize,
    pub min_texel_buffer_offset_alignment: DeviceSize,
    pub min_uniform_buffer_offset_alignment: DeviceSize,
    pub min_storage_buffer_offset_alignment: DeviceSize,
    pub min_texel_offset: i32,
    pub max_texel_offset: u32,
    pub min_texel_gather_offset: i32,
    pub max_texel_gather_offset: u32,
    pub min_interpolation_offset: f32,
    pub max_interpolation_offset: f32,
    pub sub_pixel_interpolation_offset_bits: u32,
    pub max_framebuffer_width: u32,
    pub max_framebuffer_height: u32,
    pub max_framebuffer_layers: u32,
    pub framebuffer_color_sample_counts: SampleCountFlags,
    pub framebuffer_depth_sample_counts: SampleCountFlags,
    pub framebuffer_stencil_sample_counts: SampleCountFlags,
    pub framebuffer_no_attachments_sample_counts: SampleCountFlags,
    pub max_color_attachments: u32,
    pub sampled_image_color_sample_counts: SampleCountFlags,
    pub sampled_image_integer_sample_counts: SampleCountFlags,
    pub sampled_image_depth_sample_counts: SampleCountFlags,
    pub sampled_image_stencil_sample_counts: SampleCountFlags,
    pub storage_image_sample_counts: SampleCountFlags,
    pub max_sample_mask_words: u32,
    pub timestamp_compute_and_graphics: Bool32,
    pub timestamp_period: f32,
    pub max_clip_distances: u32,
    pub max_cull_distances: u32,
    pub max_combined_clip_and_cull_distances: u32,
    pub discrete_queue_priorities: u32,
    pub point_size_range: [f32; 2],
    pub line_width_range: [f32; 2],
    pub point_size_granularity: f32,
    pub line_width_granularity: f32,
    pub strict_lines: Bool32,
    pub standard_sample_locations: Bool32,
    pub optimal_buffer_copy_offset_alignment: DeviceSize,
    pub optimal_buffer_copy_row_pitch_alignment: DeviceSize,
    pub non_coherent_atom_size: DeviceSize,
}
impl Default for PhysicalDeviceLimits {
    fn default() -> Self {
        Self {
            max_image_dimension1_d: Default::default(),
            max_image_dimension2_d: Default::default(),
            max_image_dimension3_d: Default::default(),
            max_image_dimension_cube: Default::default(),
            max_image_array_layers: Default::default(),
            max_texel_buffer_elements: Default::default(),
            max_uniform_buffer_range: Default::default(),
            max_storage_buffer_range: Default::default(),
            max_push_constants_size: Default::default(),
            max_memory_allocation_count: Default::default(),
            max_sampler_allocation_count: Default::default(),
            buffer_image_granularity: Default::default(),
            sparse_address_space_size: Default::default(),
            max_bound_descriptor_sets: Default::default(),
            max_per_stage_descriptor_samplers: Default::default(),
            max_per_stage_descriptor_uniform_buffers: Default::default(),
            max_per_stage_descriptor_storage_buffers: Default::default(),
            max_per_stage_descriptor_sampled_images: Default::default(),
            max_per_stage_descriptor_storage_images: Default::default(),
            max_per_stage_descriptor_input_attachments: Default::default(),
            max_per_stage_resources: Default::default(),
            max_descriptor_set_samplers: Default::default(),
            max_descriptor_set_uniform_buffers: Default::default(),
            max_descriptor_set_uniform_buffers_dynamic: Default::default(),
            max_descriptor_set_storage_buffers: Default::default(),
            max_descriptor_set_storage_buffers_dynamic: Default::default(),
            max_descriptor_set_sampled_images: Default::default(),
            max_descriptor_set_storage_images: Default::default(),
            max_descriptor_set_input_attachments: Default::default(),
            max_vertex_input_attributes: Default::default(),
            max_vertex_input_bindings: Default::default(),
            max_vertex_input_attribute_offset: Default::default(),
            max_vertex_input_binding_stride: Default::default(),
            max_vertex_output_components: Default::default(),
            max_tessellation_generation_level: Default::default(),
            max_tessellation_patch_size: Default::default(),
            max_tessellation_control_per_vertex_input_components: Default::default(),
            max_tessellation_control_per_vertex_output_components: Default::default(),
            max_tessellation_control_per_patch_output_components: Default::default(),
            max_tessellation_control_total_output_components: Default::default(),
            max_tessellation_evaluation_input_components: Default::default(),
            max_tessellation_evaluation_output_components: Default::default(),
            max_geometry_shader_invocations: Default::default(),
            max_geometry_input_components: Default::default(),
            max_geometry_output_components: Default::default(),
            max_geometry_output_vertices: Default::default(),
            max_geometry_total_output_components: Default::default(),
            max_fragment_input_components: Default::default(),
            max_fragment_output_attachments: Default::default(),
            max_fragment_dual_src_attachments: Default::default(),
            max_fragment_combined_output_resources: Default::default(),
            max_compute_shared_memory_size: Default::default(),
            max_compute_work_group_count: [0; 3],
            max_compute_work_group_invocations: Default::default(),
            max_compute_work_group_size: [0; 3],
            sub_pixel_precision_bits: Default::default(),
            sub_texel_precision_bits: Default::default(),
            mipmap_precision_bits: Default::default(),
            max_draw_indexed_index_value: Default::default(),
            max_draw_indirect_count: Default::default(),
            max_sampler_lod_bias: 0.0,
            max_sampler_anisotropy: 0.0,
            max_viewports: Default::default(),
            max_viewport_dimensions: [0; 2],
            viewport_bounds_range: [0.0; 2],
            viewport_sub_pixel_bits: Default::default(),
            min_memory_map_alignment: Default::default(),
            min_texel_buffer_offset_alignment: Default::default(),
            min_uniform_buffer_offset_alignment: Default::default(),
            min_storage_buffer_offset_alignment: Default::default(),
            min_texel_offset: Default::default(),
            max_texel_offset: Default::default(),
            min_texel_gather_offset: Default::default(),
            max_texel_gather_offset: Default::default(),
            min_interpolation_offset: 0.0,
            max_interpolation_offset: 0.0,
            sub_pixel_interpolation_offset_bits: Default::default(),
            max_framebuffer_width: Default::default(),
            max_framebuffer_height: Default::default(),
            max_framebuffer_layers: Default::default(),
            framebuffer_color_sample_counts: Default::default(),
            framebuffer_depth_sample_counts: Default::default(),
            framebuffer_stencil_sample_counts: Default::default(),
            framebuffer_no_attachments_sample_counts: Default::default(),
            max_color_attachments: Default::default(),
            sampled_image_color_sample_counts: Default::default(),
            sampled_image_integer_sample_counts: Default::default(),
            sampled_image_depth_sample_counts: Default::default(),
            sampled_image_stencil_sample_counts: Default::default(),
            storage_image_sample_counts: Default::default(),
            max_sample_mask_words: Default::default(),
            timestamp_compute_and_graphics: Default::default(),
            timestamp_period: 0.0,
            max_clip_distances: Default::default(),
            max_cull_distances: Default::default(),
            max_combined_clip_and_cull_distances: Default::default(),
            discrete_queue_priorities: Default::default(),
            point_size_range: [0.0; 2],
            line_width_range: [0.0; 2],
            point_size_granularity: 0.0,
            line_width_granularity: 0.0,
            strict_lines: Default::default(),
            standard_sample_locations: Default::default(),
            optimal_buffer_copy_offset_alignment: Default::default(),
            optimal_buffer_copy_row_pitch_alignment: Default::default(),
            non_coherent_atom_size: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkSemaphoreCreateInfo".
/// Layout: size 24, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SemaphoreCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: SemaphoreCreateFlags,
}
impl SemaphoreCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(9);
}
impl Default for SemaphoreCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkQueryPoolCreateInfo".
/// Layout: size 32, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct QueryPoolCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: QueryPoolCreateFlags,
    pub query_type: QueryType,
    pub query_count: u32,
    pub pipeline_statistics: QueryPipelineStatisticFlags,
}
impl QueryPoolCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(11);
}
impl Default for QueryPoolCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            query_type: Default::default(),
            query_count: Default::default(),
            pipeline_statistics: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkFramebufferCreateInfo".
/// Layout: size 64, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FramebufferCreateInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: FramebufferCreateFlags,
    pub render_pass: RenderPass,
    pub attachment_count: u32,
    pub p_attachments: *const ImageView,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
}
impl FramebufferCreateInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(37);
}
impl Default for FramebufferCreateInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            render_pass: Default::default(),
            attachment_count: Default::default(),
            p_attachments: null(),
            width: Default::default(),
            height: Default::default(),
            layers: Default::default(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkSubmitInfo".
/// Layout: size 72, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubmitInfo {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub wait_semaphore_count: u32,
    pub p_wait_semaphores: *const Semaphore,
    pub p_wait_dst_stage_mask: *const PipelineStageFlags,
    pub command_buffer_count: u32,
    pub p_command_buffers: *const CommandBuffer,
    pub signal_semaphore_count: u32,
    pub p_signal_semaphores: *const Semaphore,
}
impl SubmitInfo {
    pub const STRUCTURE_TYPE: StructureType = StructureType(4);
}
impl Default for SubmitInfo {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            wait_semaphore_count: Default::default(),
            p_wait_semaphores: null(),
            p_wait_dst_stage_mask: null(),
            command_buffer_count: Default::default(),
            p_command_buffers: null(),
            signal_semaphore_count: Default::default(),
            p_signal_semaphores: null(),
        }
    }
}

/// VK_KHR_surface · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkSurfaceCapabilitiesKHR".
/// Layout: size 52, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SurfaceCapabilitiesKHR {
    pub min_image_count: u32,
    pub max_image_count: u32,
    pub current_extent: Extent2D,
    pub min_image_extent: Extent2D,
    pub max_image_extent: Extent2D,
    pub max_image_array_layers: u32,
    pub supported_transforms: SurfaceTransformFlagsKHR,
    pub current_transform: SurfaceTransformFlagsKHR,
    pub supported_composite_alpha: CompositeAlphaFlagsKHR,
    pub supported_usage_flags: ImageUsageFlags,
}

/// VK_KHR_surface · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkSurfaceFormatKHR".
/// Layout: size 8, align 4 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SurfaceFormatKHR {
    pub format: Format,
    pub color_space: ColorSpaceKHR,
}

/// VK_KHR_swapchain · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkSwapchainCreateInfoKHR".
/// Layout: size 104, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SwapchainCreateInfoKHR {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: SwapchainCreateFlagsKHR,
    pub surface: SurfaceKHR,
    pub min_image_count: u32,
    pub image_format: Format,
    pub image_color_space: ColorSpaceKHR,
    pub image_extent: Extent2D,
    pub image_array_layers: u32,
    pub image_usage: ImageUsageFlags,
    pub image_sharing_mode: SharingMode,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
    pub pre_transform: SurfaceTransformFlagsKHR,
    pub composite_alpha: CompositeAlphaFlagsKHR,
    pub present_mode: PresentModeKHR,
    pub clipped: Bool32,
    pub old_swapchain: SwapchainKHR,
}
impl SwapchainCreateInfoKHR {
    pub const STRUCTURE_TYPE: StructureType = StructureType(1000001000);
}
impl Default for SwapchainCreateInfoKHR {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            surface: Default::default(),
            min_image_count: Default::default(),
            image_format: Default::default(),
            image_color_space: Default::default(),
            image_extent: Default::default(),
            image_array_layers: Default::default(),
            image_usage: Default::default(),
            image_sharing_mode: Default::default(),
            queue_family_index_count: Default::default(),
            p_queue_family_indices: null(),
            pre_transform: Default::default(),
            composite_alpha: Default::default(),
            present_mode: Default::default(),
            clipped: Default::default(),
            old_swapchain: Default::default(),
        }
    }
}

/// VK_KHR_swapchain · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkPresentInfoKHR".
/// Layout: size 64, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PresentInfoKHR {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub wait_semaphore_count: u32,
    pub p_wait_semaphores: *const Semaphore,
    pub swapchain_count: u32,
    pub p_swapchains: *const SwapchainKHR,
    pub p_image_indices: *const u32,
    pub p_results: *mut Result,
}
impl PresentInfoKHR {
    pub const STRUCTURE_TYPE: StructureType = StructureType(1000001001);
}
impl Default for PresentInfoKHR {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            wait_semaphore_count: Default::default(),
            p_wait_semaphores: null(),
            swapchain_count: Default::default(),
            p_swapchains: null(),
            p_image_indices: null(),
            p_results: null_mut(),
        }
    }
}

/// VK_EXT_validation_features · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkValidationFeaturesEXT".
/// Layout: size 48, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ValidationFeaturesEXT {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub enabled_validation_feature_count: u32,
    pub p_enabled_validation_features: *const ValidationFeatureEnableEXT,
    pub disabled_validation_feature_count: u32,
    pub p_disabled_validation_features: *const ValidationFeatureDisableEXT,
}
impl ValidationFeaturesEXT {
    pub const STRUCTURE_TYPE: StructureType = StructureType(1000247000);
}
impl Default for ValidationFeaturesEXT {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            enabled_validation_feature_count: Default::default(),
            p_enabled_validation_features: null(),
            disabled_validation_feature_count: Default::default(),
            p_disabled_validation_features: null(),
        }
    }
}

/// VK_EXT_debug_utils · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDebugUtilsObjectNameInfoEXT".
/// Layout: size 40, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DebugUtilsObjectNameInfoEXT {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub object_type: ObjectType,
    pub object_handle: u64,
    pub p_object_name: *const c_char,
}
impl DebugUtilsObjectNameInfoEXT {
    pub const STRUCTURE_TYPE: StructureType = StructureType(1000128000);
}
impl Default for DebugUtilsObjectNameInfoEXT {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            object_type: Default::default(),
            object_handle: Default::default(),
            p_object_name: null(),
        }
    }
}

/// VK_EXT_debug_utils · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDebugUtilsLabelEXT".
/// Layout: size 40, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DebugUtilsLabelEXT {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub p_label_name: *const c_char,
    pub color: [f32; 4],
}
impl DebugUtilsLabelEXT {
    pub const STRUCTURE_TYPE: StructureType = StructureType(1000128002);
}
impl Default for DebugUtilsLabelEXT {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            p_label_name: null(),
            color: [0.0; 4],
        }
    }
}

/// VK_EXT_debug_utils · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDebugUtilsMessengerCreateInfoEXT".
/// Layout: size 48, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DebugUtilsMessengerCreateInfoEXT {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: DebugUtilsMessengerCreateFlagsEXT,
    pub message_severity: DebugUtilsMessageSeverityFlagsEXT,
    pub message_type: DebugUtilsMessageTypeFlagsEXT,
    pub pfn_user_callback: PFN_vkDebugUtilsMessengerCallbackEXT,
    pub p_user_data: *mut c_void,
}
impl DebugUtilsMessengerCreateInfoEXT {
    pub const STRUCTURE_TYPE: StructureType = StructureType(1000128004);
}
impl Default for DebugUtilsMessengerCreateInfoEXT {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            message_severity: Default::default(),
            message_type: Default::default(),
            pfn_user_callback: None,
            p_user_data: null_mut(),
        }
    }
}

/// VK_EXT_debug_utils · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml struct name="VkDebugUtilsMessengerCallbackDataEXT".
/// Layout: size 96, align 8 (C ABI: member order above, natural
/// alignment, tail padding to max member alignment; pointer width 8).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DebugUtilsMessengerCallbackDataEXT {
    pub s_type: StructureType,
    pub p_next: *const c_void,
    pub flags: DebugUtilsMessengerCallbackDataFlagsEXT,
    pub p_message_id_name: *const c_char,
    pub message_id_number: i32,
    pub p_message: *const c_char,
    pub queue_label_count: u32,
    pub p_queue_labels: *const DebugUtilsLabelEXT,
    pub cmd_buf_label_count: u32,
    pub p_cmd_buf_labels: *const DebugUtilsLabelEXT,
    pub object_count: u32,
    pub p_objects: *const DebugUtilsObjectNameInfoEXT,
}
impl DebugUtilsMessengerCallbackDataEXT {
    pub const STRUCTURE_TYPE: StructureType = StructureType(1000128003);
}
impl Default for DebugUtilsMessengerCallbackDataEXT {
    fn default() -> Self {
        Self {
            s_type: Self::STRUCTURE_TYPE,
            p_next: null(),
            flags: Default::default(),
            p_message_id_name: null(),
            message_id_number: Default::default(),
            p_message: null(),
            queue_label_count: Default::default(),
            p_queue_labels: null(),
            cmd_buf_label_count: Default::default(),
            p_cmd_buf_labels: null(),
            object_count: Default::default(),
            p_objects: null(),
        }
    }
}

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml type category="funcpointer" name="PFN_vkInternalAllocationNotification" — signature transcribed from the
/// registry's own argument list (VKAPI_PTR = extern "system").
pub type PFN_vkInternalAllocationNotification = Option<
    unsafe extern "system" fn(
        *mut c_void,
        usize,
        InternalAllocationType,
        SystemAllocationScope,
    ) -> (),
>;

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml type category="funcpointer" name="PFN_vkInternalFreeNotification" — signature transcribed from the
/// registry's own argument list (VKAPI_PTR = extern "system").
pub type PFN_vkInternalFreeNotification = Option<
    unsafe extern "system" fn(
        *mut c_void,
        usize,
        InternalAllocationType,
        SystemAllocationScope,
    ) -> (),
>;

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml type category="funcpointer" name="PFN_vkReallocationFunction" — signature transcribed from the
/// registry's own argument list (VKAPI_PTR = extern "system").
pub type PFN_vkReallocationFunction = Option<
    unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        usize,
        usize,
        SystemAllocationScope,
    ) -> *mut c_void,
>;

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml type category="funcpointer" name="PFN_vkAllocationFunction" — signature transcribed from the
/// registry's own argument list (VKAPI_PTR = extern "system").
pub type PFN_vkAllocationFunction = Option<
    unsafe extern "system" fn(*mut c_void, usize, usize, SystemAllocationScope) -> *mut c_void,
>;

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml type category="funcpointer" name="PFN_vkFreeFunction" — signature transcribed from the
/// registry's own argument list (VKAPI_PTR = extern "system").
pub type PFN_vkFreeFunction = Option<unsafe extern "system" fn(*mut c_void, *mut c_void) -> ()>;

/// VK 1.0 · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml type category="funcpointer" name="PFN_vkVoidFunction" — signature transcribed from the
/// registry's own argument list (VKAPI_PTR = extern "system").
pub type PFN_vkVoidFunction = Option<unsafe extern "system" fn() -> ()>;

/// VK_EXT_debug_utils · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml type category="funcpointer" name="PFN_vkDebugUtilsMessengerCallbackEXT" — signature transcribed from the
/// registry's own argument list (VKAPI_PTR = extern "system").
pub type PFN_vkDebugUtilsMessengerCallbackEXT = Option<
    unsafe extern "system" fn(
        DebugUtilsMessageSeverityFlagsEXT,
        DebugUtilsMessageTypeFlagsEXT,
        *const DebugUtilsMessengerCallbackDataEXT,
        *mut c_void,
    ) -> Bool32,
>;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkAcquireNextImageKHR" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkAcquireNextImageKHR =
    unsafe extern "system" fn(Device, SwapchainKHR, u64, Semaphore, Fence, *mut u32) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkAllocateCommandBuffers" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkAllocateCommandBuffers = unsafe extern "system" fn(
    Device,
    *const CommandBufferAllocateInfo,
    *mut CommandBuffer,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkAllocateDescriptorSets" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkAllocateDescriptorSets = unsafe extern "system" fn(
    Device,
    *const DescriptorSetAllocateInfo,
    *mut DescriptorSet,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkAllocateMemory" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkAllocateMemory = unsafe extern "system" fn(
    Device,
    *const MemoryAllocateInfo,
    *const AllocationCallbacks,
    *mut DeviceMemory,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkBeginCommandBuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkBeginCommandBuffer =
    unsafe extern "system" fn(CommandBuffer, *const CommandBufferBeginInfo) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkBindBufferMemory" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkBindBufferMemory =
    unsafe extern "system" fn(Device, Buffer, DeviceMemory, DeviceSize) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkBindImageMemory" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkBindImageMemory =
    unsafe extern "system" fn(Device, Image, DeviceMemory, DeviceSize) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdBeginRenderPass" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdBeginRenderPass =
    unsafe extern "system" fn(CommandBuffer, *const RenderPassBeginInfo, SubpassContents) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdBindDescriptorSets" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdBindDescriptorSets = unsafe extern "system" fn(
    CommandBuffer,
    PipelineBindPoint,
    PipelineLayout,
    u32,
    u32,
    *const DescriptorSet,
    u32,
    *const u32,
) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdBindIndexBuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdBindIndexBuffer =
    unsafe extern "system" fn(CommandBuffer, Buffer, DeviceSize, IndexType) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdBindPipeline" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdBindPipeline =
    unsafe extern "system" fn(CommandBuffer, PipelineBindPoint, Pipeline) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdBindVertexBuffers" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdBindVertexBuffers =
    unsafe extern "system" fn(CommandBuffer, u32, u32, *const Buffer, *const DeviceSize) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdCopyBuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdCopyBuffer =
    unsafe extern "system" fn(CommandBuffer, Buffer, Buffer, u32, *const BufferCopy) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdCopyBufferToImage" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdCopyBufferToImage = unsafe extern "system" fn(
    CommandBuffer,
    Buffer,
    Image,
    ImageLayout,
    u32,
    *const BufferImageCopy,
) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdCopyImageToBuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdCopyImageToBuffer = unsafe extern "system" fn(
    CommandBuffer,
    Image,
    ImageLayout,
    Buffer,
    u32,
    *const BufferImageCopy,
) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdDraw" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdDraw = unsafe extern "system" fn(CommandBuffer, u32, u32, u32, u32) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdDrawIndexed" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdDrawIndexed =
    unsafe extern "system" fn(CommandBuffer, u32, u32, u32, i32, u32) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdDrawIndirect" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdDrawIndirect =
    unsafe extern "system" fn(CommandBuffer, Buffer, DeviceSize, u32, u32) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdEndRenderPass" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdEndRenderPass = unsafe extern "system" fn(CommandBuffer) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdPipelineBarrier" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdPipelineBarrier = unsafe extern "system" fn(
    CommandBuffer,
    PipelineStageFlags,
    PipelineStageFlags,
    DependencyFlags,
    u32,
    *const MemoryBarrier,
    u32,
    *const BufferMemoryBarrier,
    u32,
    *const ImageMemoryBarrier,
) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdPushConstants" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdPushConstants = unsafe extern "system" fn(
    CommandBuffer,
    PipelineLayout,
    ShaderStageFlags,
    u32,
    u32,
    *const c_void,
) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdResetQueryPool" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdResetQueryPool =
    unsafe extern "system" fn(CommandBuffer, QueryPool, u32, u32) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdSetScissor" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdSetScissor =
    unsafe extern "system" fn(CommandBuffer, u32, u32, *const Rect2D) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdSetViewport" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdSetViewport =
    unsafe extern "system" fn(CommandBuffer, u32, u32, *const Viewport) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdUpdateBuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdUpdateBuffer =
    unsafe extern "system" fn(CommandBuffer, Buffer, DeviceSize, DeviceSize, *const c_void) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCmdWriteTimestamp" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCmdWriteTimestamp =
    unsafe extern "system" fn(CommandBuffer, PipelineStageFlags, QueryPool, u32) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateBuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateBuffer = unsafe extern "system" fn(
    Device,
    *const BufferCreateInfo,
    *const AllocationCallbacks,
    *mut Buffer,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateCommandPool" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateCommandPool = unsafe extern "system" fn(
    Device,
    *const CommandPoolCreateInfo,
    *const AllocationCallbacks,
    *mut CommandPool,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateDebugUtilsMessengerEXT" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateDebugUtilsMessengerEXT = unsafe extern "system" fn(
    Instance,
    *const DebugUtilsMessengerCreateInfoEXT,
    *const AllocationCallbacks,
    *mut DebugUtilsMessengerEXT,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateDescriptorPool" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateDescriptorPool = unsafe extern "system" fn(
    Device,
    *const DescriptorPoolCreateInfo,
    *const AllocationCallbacks,
    *mut DescriptorPool,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateDescriptorSetLayout" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateDescriptorSetLayout = unsafe extern "system" fn(
    Device,
    *const DescriptorSetLayoutCreateInfo,
    *const AllocationCallbacks,
    *mut DescriptorSetLayout,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateDevice" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateDevice = unsafe extern "system" fn(
    PhysicalDevice,
    *const DeviceCreateInfo,
    *const AllocationCallbacks,
    *mut Device,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateFence" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateFence = unsafe extern "system" fn(
    Device,
    *const FenceCreateInfo,
    *const AllocationCallbacks,
    *mut Fence,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateFramebuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateFramebuffer = unsafe extern "system" fn(
    Device,
    *const FramebufferCreateInfo,
    *const AllocationCallbacks,
    *mut Framebuffer,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateGraphicsPipelines" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateGraphicsPipelines = unsafe extern "system" fn(
    Device,
    PipelineCache,
    u32,
    *const GraphicsPipelineCreateInfo,
    *const AllocationCallbacks,
    *mut Pipeline,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateImage" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateImage = unsafe extern "system" fn(
    Device,
    *const ImageCreateInfo,
    *const AllocationCallbacks,
    *mut Image,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateImageView" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateImageView = unsafe extern "system" fn(
    Device,
    *const ImageViewCreateInfo,
    *const AllocationCallbacks,
    *mut ImageView,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateInstance" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateInstance = unsafe extern "system" fn(
    *const InstanceCreateInfo,
    *const AllocationCallbacks,
    *mut Instance,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreatePipelineCache" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreatePipelineCache = unsafe extern "system" fn(
    Device,
    *const PipelineCacheCreateInfo,
    *const AllocationCallbacks,
    *mut PipelineCache,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreatePipelineLayout" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreatePipelineLayout = unsafe extern "system" fn(
    Device,
    *const PipelineLayoutCreateInfo,
    *const AllocationCallbacks,
    *mut PipelineLayout,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateQueryPool" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateQueryPool = unsafe extern "system" fn(
    Device,
    *const QueryPoolCreateInfo,
    *const AllocationCallbacks,
    *mut QueryPool,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateRenderPass" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateRenderPass = unsafe extern "system" fn(
    Device,
    *const RenderPassCreateInfo,
    *const AllocationCallbacks,
    *mut RenderPass,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateSampler" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateSampler = unsafe extern "system" fn(
    Device,
    *const SamplerCreateInfo,
    *const AllocationCallbacks,
    *mut Sampler,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateSemaphore" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateSemaphore = unsafe extern "system" fn(
    Device,
    *const SemaphoreCreateInfo,
    *const AllocationCallbacks,
    *mut Semaphore,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateShaderModule" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateShaderModule = unsafe extern "system" fn(
    Device,
    *const ShaderModuleCreateInfo,
    *const AllocationCallbacks,
    *mut ShaderModule,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkCreateSwapchainKHR" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkCreateSwapchainKHR = unsafe extern "system" fn(
    Device,
    *const SwapchainCreateInfoKHR,
    *const AllocationCallbacks,
    *mut SwapchainKHR,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyBuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyBuffer =
    unsafe extern "system" fn(Device, Buffer, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyCommandPool" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyCommandPool =
    unsafe extern "system" fn(Device, CommandPool, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyDebugUtilsMessengerEXT" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyDebugUtilsMessengerEXT =
    unsafe extern "system" fn(Instance, DebugUtilsMessengerEXT, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyDescriptorPool" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyDescriptorPool =
    unsafe extern "system" fn(Device, DescriptorPool, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyDescriptorSetLayout" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyDescriptorSetLayout =
    unsafe extern "system" fn(Device, DescriptorSetLayout, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyDevice" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyDevice = unsafe extern "system" fn(Device, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyFence" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyFence =
    unsafe extern "system" fn(Device, Fence, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyFramebuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyFramebuffer =
    unsafe extern "system" fn(Device, Framebuffer, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyImage" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyImage =
    unsafe extern "system" fn(Device, Image, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyImageView" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyImageView =
    unsafe extern "system" fn(Device, ImageView, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyInstance" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyInstance =
    unsafe extern "system" fn(Instance, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyPipeline" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyPipeline =
    unsafe extern "system" fn(Device, Pipeline, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyPipelineCache" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyPipelineCache =
    unsafe extern "system" fn(Device, PipelineCache, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyPipelineLayout" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyPipelineLayout =
    unsafe extern "system" fn(Device, PipelineLayout, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyQueryPool" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyQueryPool =
    unsafe extern "system" fn(Device, QueryPool, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyRenderPass" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyRenderPass =
    unsafe extern "system" fn(Device, RenderPass, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroySampler" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroySampler =
    unsafe extern "system" fn(Device, Sampler, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroySemaphore" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroySemaphore =
    unsafe extern "system" fn(Device, Semaphore, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroyShaderModule" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroyShaderModule =
    unsafe extern "system" fn(Device, ShaderModule, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroySurfaceKHR" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroySurfaceKHR =
    unsafe extern "system" fn(Instance, SurfaceKHR, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDestroySwapchainKHR" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDestroySwapchainKHR =
    unsafe extern "system" fn(Device, SwapchainKHR, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkDeviceWaitIdle" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkDeviceWaitIdle = unsafe extern "system" fn(Device) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkEndCommandBuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkEndCommandBuffer = unsafe extern "system" fn(CommandBuffer) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkEnumerateDeviceExtensionProperties" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkEnumerateDeviceExtensionProperties = unsafe extern "system" fn(
    PhysicalDevice,
    *const c_char,
    *mut u32,
    *mut ExtensionProperties,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkEnumerateInstanceExtensionProperties" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkEnumerateInstanceExtensionProperties =
    unsafe extern "system" fn(*const c_char, *mut u32, *mut ExtensionProperties) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkEnumeratePhysicalDevices" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkEnumeratePhysicalDevices =
    unsafe extern "system" fn(Instance, *mut u32, *mut PhysicalDevice) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkFreeCommandBuffers" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkFreeCommandBuffers =
    unsafe extern "system" fn(Device, CommandPool, u32, *const CommandBuffer) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkFreeMemory" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkFreeMemory =
    unsafe extern "system" fn(Device, DeviceMemory, *const AllocationCallbacks) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetBufferMemoryRequirements" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetBufferMemoryRequirements =
    unsafe extern "system" fn(Device, Buffer, *mut MemoryRequirements) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetDeviceProcAddr" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetDeviceProcAddr =
    unsafe extern "system" fn(Device, *const c_char) -> PFN_vkVoidFunction;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetDeviceQueue" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetDeviceQueue = unsafe extern "system" fn(Device, u32, u32, *mut Queue) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetFenceStatus" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetFenceStatus = unsafe extern "system" fn(Device, Fence) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetImageMemoryRequirements" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetImageMemoryRequirements =
    unsafe extern "system" fn(Device, Image, *mut MemoryRequirements) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetInstanceProcAddr" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetInstanceProcAddr =
    unsafe extern "system" fn(Instance, *const c_char) -> PFN_vkVoidFunction;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetPhysicalDeviceFormatProperties" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetPhysicalDeviceFormatProperties =
    unsafe extern "system" fn(PhysicalDevice, Format, *mut FormatProperties) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetPhysicalDeviceImageFormatProperties" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetPhysicalDeviceImageFormatProperties = unsafe extern "system" fn(
    PhysicalDevice,
    Format,
    ImageType,
    ImageTiling,
    ImageUsageFlags,
    ImageCreateFlags,
    *mut ImageFormatProperties,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetPhysicalDeviceMemoryProperties" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetPhysicalDeviceMemoryProperties =
    unsafe extern "system" fn(PhysicalDevice, *mut PhysicalDeviceMemoryProperties) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetPhysicalDeviceProperties" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetPhysicalDeviceProperties =
    unsafe extern "system" fn(PhysicalDevice, *mut PhysicalDeviceProperties) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetPhysicalDeviceQueueFamilyProperties" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetPhysicalDeviceQueueFamilyProperties =
    unsafe extern "system" fn(PhysicalDevice, *mut u32, *mut QueueFamilyProperties) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetPhysicalDeviceSurfaceCapabilitiesKHR" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR =
    unsafe extern "system" fn(PhysicalDevice, SurfaceKHR, *mut SurfaceCapabilitiesKHR) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetPhysicalDeviceSurfaceFormatsKHR" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetPhysicalDeviceSurfaceFormatsKHR = unsafe extern "system" fn(
    PhysicalDevice,
    SurfaceKHR,
    *mut u32,
    *mut SurfaceFormatKHR,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetPhysicalDeviceSurfacePresentModesKHR" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetPhysicalDeviceSurfacePresentModesKHR =
    unsafe extern "system" fn(PhysicalDevice, SurfaceKHR, *mut u32, *mut PresentModeKHR) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetPhysicalDeviceSurfaceSupportKHR" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetPhysicalDeviceSurfaceSupportKHR =
    unsafe extern "system" fn(PhysicalDevice, u32, SurfaceKHR, *mut Bool32) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetQueryPoolResults" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetQueryPoolResults = unsafe extern "system" fn(
    Device,
    QueryPool,
    u32,
    u32,
    usize,
    *mut c_void,
    DeviceSize,
    QueryResultFlags,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkGetSwapchainImagesKHR" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkGetSwapchainImagesKHR =
    unsafe extern "system" fn(Device, SwapchainKHR, *mut u32, *mut Image) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkMapMemory" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkMapMemory = unsafe extern "system" fn(
    Device,
    DeviceMemory,
    DeviceSize,
    DeviceSize,
    MemoryMapFlags,
    *mut *mut c_void,
) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkQueuePresentKHR" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkQueuePresentKHR = unsafe extern "system" fn(Queue, *const PresentInfoKHR) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkQueueSubmit" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkQueueSubmit =
    unsafe extern "system" fn(Queue, u32, *const SubmitInfo, Fence) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkResetCommandBuffer" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkResetCommandBuffer =
    unsafe extern "system" fn(CommandBuffer, CommandBufferResetFlags) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkResetFences" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkResetFences = unsafe extern "system" fn(Device, u32, *const Fence) -> Result;

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkUnmapMemory" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkUnmapMemory = unsafe extern "system" fn(Device, DeviceMemory) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkUpdateDescriptorSets" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkUpdateDescriptorSets = unsafe extern "system" fn(
    Device,
    u32,
    *const WriteDescriptorSet,
    u32,
    *const CopyDescriptorSet,
) -> ();

/// registry · Khronos Vulkan registry, tag v1.3.281 (Apache-2.0 OR MIT) · vk.xml command name="vkWaitForFences" — the function-pointer shape for the L2b tables
/// (PFN naming per the vulkan_core.h convention; extern "system" = VKAPI_PTR).
pub type PFN_vkWaitForFences =
    unsafe extern "system" fn(Device, u32, *const Fence, Bool32, u64) -> Result;
