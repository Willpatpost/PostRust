//! The function-pointer tables — the loaded command surface of the FFI
//! bootstrap (design `FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration` §3, ruling DE-3).
//!
//! **The derivation rule** (design §3): a command enters a table only if the
//! measured call surface (the L2a re-census's 99 commands —
//! `l2a-tools/command-list.txt`) or the bootstrap chain requires it. The
//! split: [`EntryTable`] (the bootstrap proc address + the 2 entry
//! commands), [`InstanceTable`] (the 9 instance commands + the device-level
//! fetch path), [`DeviceTable`] (the 74 device commands), [`SurfaceTable`]
//! (VK_KHR_surface, 5), [`DebugUtilsTable`] (VK_EXT_debug_utils, 2),
//! [`SwapchainTable`] (VK_KHR_swapchain, 5 — LANDED at L3f, the swapchain
//! migration: fetched via `vkGetDeviceProcAddr(device, name)`, ash's exact
//! device-level fetch path for its generated extension loaders).
//!
//! **The bootstrap chain** (design §2, spec-verified against the registry's
//! `vkGetInstanceProcAddr` behavior table):
//!
//! 1. `vkGetInstanceProcAddr` — the ONE symbol dlsym'd/GetProcAddress'd raw
//!    from the loader library ([`crate::vulkan::ffi::platform`]'s
//!    `LibraryHandle`).
//! 2. The 2 entry commands via `vkGetInstanceProcAddr(NULL, name)` — the
//!    spec's global-command set (vkCreateInstance among them).
//! 3. The instance table via `vkGetInstanceProcAddr(instance, name)`.
//! 4. **`vkGetDeviceProcAddr` rides step 3** — the registry's GIPA table
//!    lists exactly four global commands and vkGetDeviceProcAddr is NOT
//!    among them, so `GIPA(NULL, "vkGetDeviceProcAddr")` is not spec-guaranteed;
//!    GIPA with a valid instance IS (every dispatchable command, and the
//!    instance's own dispatch table carries it). This is ash's exact chain
//!    (its `InstanceFnV1_0` loads `get_device_proc_addr` the same way —
//!    verified at source), so the device-level fetch diverges from nothing.
//! 5. The device table via `vkGetDeviceProcAddr(device, name)` — ash's exact
//!    choice (its `Device::load` and the generated device-level extension
//!    loaders both ride `get_device_proc_addr`; verified at source).
//!
//! **The fail-closed law** (design §3): every entry is null-checked at load;
//! a missing REQUIRED command refuses construction with a typed
//! [`RendererError`] naming the command — never a null-deref path. The one
//! optional-capability exception: [`DebugUtilsTable`] constructs
//! unconditionally — when VK_EXT_debug_utils is off, its two entries load as
//! guarded panic trampolines (ash's exact posture for missing extension
//! entry points), and every call site guards on `validation_active` /
//! `messenger != null` exactly as the ash-era loaders' trampolines were
//! unreachable under the same guards.
//!
//! **The resolver seam** (the battery's teeth): every `load` takes a
//! `resolve: &mut impl FnMut(&CStr) -> Option<NonNull<c_void>>` — the
//! production chain binds it to the live GIPA/GDPA; the test module injects
//! a synthetic name→sentinel resolver, which is what makes the
//! roundtrip/fail-closed batteries runnable without a Vulkan loader (the
//! CI/lavapipe-free CPU legs). The roundtrip battery pins that every field
//! loads under ITS OWN registry name; the fail-closed battery pins the typed
//! refusal; the RED doctors (evidence `l2b-red-doctor*.txt`) attack both.
//!
//! This module sits under `vulkan.rs`'s scoped `#![allow(unsafe_code)]` —
//! the crate's only override — with per-block SAFETY comments throughout.

use core::ffi::{CStr, c_void};
use core::ptr::NonNull;

use super::types;
use crate::vulkan::RendererError;

/// Resolves one REQUIRED table entry at a CONCRETE field type — a macro,
/// not a generic fn: the transmute's size check fires per expansion (the
/// generic form is dependently-sized, E0512). Fail-closed (design §3): a
/// missing entry refuses construction with the typed refusal naming the
/// command — never a null-deref path.
macro_rules! load_field {
    ($resolve:expr, $name:expr, $pfn:ty) => {{
        match $resolve($name) {
            Some(ptr) => {
                // SAFETY: the resolver's pointer is a live Vulkan function
                // pointer from the loader's proc-address chain (dlsym/GIPA/
                // GDPA in production; the battery's synthetic sentinel in
                // tests — never called, never dereferenced). Function
                // pointers and raw pointers are both pointer-sized on every
                // target this crate builds for; the transmute's
                // compile-time size check is the witness. The value is
                // STORED here — the table's lifetime law (platform.rs: the
                // library handle outlives every pointer loaded from it) is
                // the caller's contract.
                unsafe { core::mem::transmute::<*mut c_void, $pfn>(ptr.as_ptr()) }
            }
            None => return Err(missing_command($name)),
        }
    }};
}

/// The typed fail-closed refusal for a missing required entry (design §3):
/// names the command. The `Vulkan` arm carries it — `NoLoader`'s Display
/// prefix ("no Vulkan loader available") would misdescribe a loader that IS
/// present but incomplete.
fn missing_command(name: &CStr) -> RendererError {
    RendererError::Vulkan(format!(
        "the Vulkan loader did not provide the required entry point {} — \
         refusing to construct",
        name.to_string_lossy()
    ))
} // ===========================================================================
// GENERATED BODY — l2b-tools/gen-tables.py. The table assignment is pinned to
// l2a-tools/command-list.txt (the 99-command re-census); the generator fails
// closed on any drift between the list, this assignment, and types.rs's PFN
// aliases. Review before landing (L2a generate-and-review precedent).
// ===========================================================================

/// The entry-level table (design §3): the dlsym'd bootstrap proc address
/// itself + the two entry commands, fetched via
/// `vkGetInstanceProcAddr(NULL, name)` — the spec's four GLOBAL commands
/// (vkCreateInstance among them; the registry's GIPA behavior table).
#[derive(Debug)]
pub(crate) struct EntryTable {
    /// `vkGetInstanceProcAddr` — the ONE symbol dlsym'd/GetProcAddress'd raw from the loader (design §2 step 2).
    pub get_instance_proc_addr: types::PFN_vkGetInstanceProcAddr,
    /// `vkEnumerateInstanceExtensionProperties` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub enumerate_instance_extension_properties: types::PFN_vkEnumerateInstanceExtensionProperties,
    /// `vkCreateInstance` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_instance: types::PFN_vkCreateInstance,
}

/// The instance-level table (design §3): the nine measured instance
/// commands + the second bootstrap proc address, ALL fetched via
/// `vkGetInstanceProcAddr(instance, name)` — vkGetDeviceProcAddr is NOT
/// a global command (the registry's GIPA table lists exactly four), so
/// the spec-legal fetch is GIPA with a valid instance — ash's exact
/// chain (its InstanceFnV1_0 loads get_device_proc_addr the same way).
#[derive(Debug)]
pub(crate) struct InstanceTable {
    /// `vkGetDeviceProcAddr` — the device-level fetch path (design §2 step 5; ash's exact choice — Device::load rides it).
    pub get_device_proc_addr: types::PFN_vkGetDeviceProcAddr,
    /// `vkCreateDevice` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_device: types::PFN_vkCreateDevice,
    /// `vkDestroyInstance` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_instance: types::PFN_vkDestroyInstance,
    /// `vkEnumerateDeviceExtensionProperties` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub enumerate_device_extension_properties: types::PFN_vkEnumerateDeviceExtensionProperties,
    /// `vkEnumeratePhysicalDevices` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub enumerate_physical_devices: types::PFN_vkEnumeratePhysicalDevices,
    /// `vkGetPhysicalDeviceFormatProperties` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_physical_device_format_properties: types::PFN_vkGetPhysicalDeviceFormatProperties,
    /// `vkGetPhysicalDeviceImageFormatProperties` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_physical_device_image_format_properties:
        types::PFN_vkGetPhysicalDeviceImageFormatProperties,
    /// `vkGetPhysicalDeviceMemoryProperties` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_physical_device_memory_properties: types::PFN_vkGetPhysicalDeviceMemoryProperties,
    /// `vkGetPhysicalDeviceProperties` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_physical_device_properties: types::PFN_vkGetPhysicalDeviceProperties,
    /// `vkGetPhysicalDeviceQueueFamilyProperties` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_physical_device_queue_family_properties:
        types::PFN_vkGetPhysicalDeviceQueueFamilyProperties,
}

/// The device-level table (design §3): the 74 measured device commands,
/// ALL fetched via `vkGetDeviceProcAddr(device, name)` — ash's exact
/// choice (its Device::load and the generated device-level extension
/// loaders both ride get_device_proc_addr; verified at source).
#[derive(Debug)]
pub(crate) struct DeviceTable {
    /// `vkFreeMemory` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub free_memory: types::PFN_vkFreeMemory,
    /// `vkDestroyBuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_buffer: types::PFN_vkDestroyBuffer,
    /// `vkDestroyPipeline` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_pipeline: types::PFN_vkDestroyPipeline,
    /// `vkUnmapMemory` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub unmap_memory: types::PFN_vkUnmapMemory,
    /// `vkDestroyShaderModule` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_shader_module: types::PFN_vkDestroyShaderModule,
    /// `vkCmdPipelineBarrier` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_pipeline_barrier: types::PFN_vkCmdPipelineBarrier,
    /// `vkUpdateDescriptorSets` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub update_descriptor_sets: types::PFN_vkUpdateDescriptorSets,
    /// `vkCmdDraw` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_draw: types::PFN_vkCmdDraw,
    /// `vkDestroyDescriptorPool` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_descriptor_pool: types::PFN_vkDestroyDescriptorPool,
    /// `vkCreatePipelineLayout` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_pipeline_layout: types::PFN_vkCreatePipelineLayout,
    /// `vkCmdBindDescriptorSets` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_bind_descriptor_sets: types::PFN_vkCmdBindDescriptorSets,
    /// `vkDestroyPipelineLayout` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_pipeline_layout: types::PFN_vkDestroyPipelineLayout,
    /// `vkGetFenceStatus` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_fence_status: types::PFN_vkGetFenceStatus,
    /// `vkCmdBindVertexBuffers` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_bind_vertex_buffers: types::PFN_vkCmdBindVertexBuffers,
    /// `vkCmdBindPipeline` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_bind_pipeline: types::PFN_vkCmdBindPipeline,
    /// `vkGetImageMemoryRequirements` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_image_memory_requirements: types::PFN_vkGetImageMemoryRequirements,
    /// `vkDestroyFence` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_fence: types::PFN_vkDestroyFence,
    /// `vkCmdSetViewport` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_set_viewport: types::PFN_vkCmdSetViewport,
    /// `vkGetBufferMemoryRequirements` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_buffer_memory_requirements: types::PFN_vkGetBufferMemoryRequirements,
    /// `vkDestroyDescriptorSetLayout` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_descriptor_set_layout: types::PFN_vkDestroyDescriptorSetLayout,
    /// `vkCmdSetScissor` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_set_scissor: types::PFN_vkCmdSetScissor,
    /// `vkCmdEndRenderPass` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_end_render_pass: types::PFN_vkCmdEndRenderPass,
    /// `vkCmdBeginRenderPass` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_begin_render_pass: types::PFN_vkCmdBeginRenderPass,
    /// `vkDestroyRenderPass` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_render_pass: types::PFN_vkDestroyRenderPass,
    /// `vkDestroyImageView` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_image_view: types::PFN_vkDestroyImageView,
    /// `vkCreateRenderPass` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_render_pass: types::PFN_vkCreateRenderPass,
    /// `vkCmdCopyBufferToImage` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_copy_buffer_to_image: types::PFN_vkCmdCopyBufferToImage,
    /// `vkAllocateDescriptorSets` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub allocate_descriptor_sets: types::PFN_vkAllocateDescriptorSets,
    /// `vkDeviceWaitIdle` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub device_wait_idle: types::PFN_vkDeviceWaitIdle,
    /// `vkDestroyImage` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_image: types::PFN_vkDestroyImage,
    /// `vkCreateSampler` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_sampler: types::PFN_vkCreateSampler,
    /// `vkCreateBuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_buffer: types::PFN_vkCreateBuffer,
    /// `vkBindImageMemory` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub bind_image_memory: types::PFN_vkBindImageMemory,
    /// `vkBindBufferMemory` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub bind_buffer_memory: types::PFN_vkBindBufferMemory,
    /// `vkDestroySemaphore` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_semaphore: types::PFN_vkDestroySemaphore,
    /// `vkDestroyCommandPool` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_command_pool: types::PFN_vkDestroyCommandPool,
    /// `vkCreateImageView` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_image_view: types::PFN_vkCreateImageView,
    /// `vkCreateDescriptorSetLayout` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_descriptor_set_layout: types::PFN_vkCreateDescriptorSetLayout,
    /// `vkCreateCommandPool` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_command_pool: types::PFN_vkCreateCommandPool,
    /// `vkCmdPushConstants` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_push_constants: types::PFN_vkCmdPushConstants,
    /// `vkCmdDrawIndirect` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_draw_indirect: types::PFN_vkCmdDrawIndirect,
    /// `vkCmdDrawIndexed` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_draw_indexed: types::PFN_vkCmdDrawIndexed,
    /// `vkAllocateCommandBuffers` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub allocate_command_buffers: types::PFN_vkAllocateCommandBuffers,
    /// `vkDestroySampler` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_sampler: types::PFN_vkDestroySampler,
    /// `vkDestroyFramebuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_framebuffer: types::PFN_vkDestroyFramebuffer,
    /// `vkDestroyDevice` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_device: types::PFN_vkDestroyDevice,
    /// `vkCreateImage` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_image: types::PFN_vkCreateImage,
    /// `vkCreateFramebuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_framebuffer: types::PFN_vkCreateFramebuffer,
    /// `vkCreateDescriptorPool` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_descriptor_pool: types::PFN_vkCreateDescriptorPool,
    /// `vkCmdWriteTimestamp` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_write_timestamp: types::PFN_vkCmdWriteTimestamp,
    /// `vkCmdUpdateBuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_update_buffer: types::PFN_vkCmdUpdateBuffer,
    /// `vkCmdCopyImageToBuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_copy_image_to_buffer: types::PFN_vkCmdCopyImageToBuffer,
    /// `vkCmdCopyBuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_copy_buffer: types::PFN_vkCmdCopyBuffer,
    /// `vkCmdBindIndexBuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_bind_index_buffer: types::PFN_vkCmdBindIndexBuffer,
    /// `vkResetCommandBuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub reset_command_buffer: types::PFN_vkResetCommandBuffer,
    /// `vkQueueSubmit` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub queue_submit: types::PFN_vkQueueSubmit,
    /// `vkGetQueryPoolResults` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_query_pool_results: types::PFN_vkGetQueryPoolResults,
    /// `vkGetDeviceQueue` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_device_queue: types::PFN_vkGetDeviceQueue,
    /// `vkDestroyQueryPool` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_query_pool: types::PFN_vkDestroyQueryPool,
    /// `vkCreateShaderModule` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_shader_module: types::PFN_vkCreateShaderModule,
    /// `vkCreateQueryPool` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_query_pool: types::PFN_vkCreateQueryPool,
    /// `vkCreatePipelineCache` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_pipeline_cache: types::PFN_vkCreatePipelineCache,
    /// `vkCreateFence` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_fence: types::PFN_vkCreateFence,
    /// `vkAllocateMemory` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub allocate_memory: types::PFN_vkAllocateMemory,
    /// `vkCreateGraphicsPipelines` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_graphics_pipelines: types::PFN_vkCreateGraphicsPipelines,
    /// `vkMapMemory` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub map_memory: types::PFN_vkMapMemory,
    /// `vkWaitForFences` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub wait_for_fences: types::PFN_vkWaitForFences,
    /// `vkFreeCommandBuffers` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub free_command_buffers: types::PFN_vkFreeCommandBuffers,
    /// `vkBeginCommandBuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub begin_command_buffer: types::PFN_vkBeginCommandBuffer,
    /// `vkEndCommandBuffer` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub end_command_buffer: types::PFN_vkEndCommandBuffer,
    /// `vkCreateSemaphore` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_semaphore: types::PFN_vkCreateSemaphore,
    /// `vkResetFences` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub reset_fences: types::PFN_vkResetFences,
    /// `vkDestroyPipelineCache` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_pipeline_cache: types::PFN_vkDestroyPipelineCache,
    /// `vkCmdResetQueryPool` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub cmd_reset_query_pool: types::PFN_vkCmdResetQueryPool,
}

/// The VK_KHR_surface table (design §5): the five measured surface
/// commands, fetched via `vkGetInstanceProcAddr(instance, name)`.
/// REQUIRED at load (fail-closed): the renderer's surface path is
/// unconditional, and every surface extension depends on VK_KHR_surface
/// (a live surface implies the extension implies all five pointers).
#[derive(Debug)]
pub(crate) struct SurfaceTable {
    /// `vkDestroySurfaceKHR` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_surface_khr: types::PFN_vkDestroySurfaceKHR,
    /// `vkGetPhysicalDeviceSurfaceSupportKHR` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_physical_device_surface_support_khr: types::PFN_vkGetPhysicalDeviceSurfaceSupportKHR,
    /// `vkGetPhysicalDeviceSurfacePresentModesKHR` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_physical_device_surface_present_modes_khr:
        types::PFN_vkGetPhysicalDeviceSurfacePresentModesKHR,
    /// `vkGetPhysicalDeviceSurfaceFormatsKHR` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_physical_device_surface_formats_khr: types::PFN_vkGetPhysicalDeviceSurfaceFormatsKHR,
    /// `vkGetPhysicalDeviceSurfaceCapabilitiesKHR` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_physical_device_surface_capabilities_khr:
        types::PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR,
}

/// The VK_EXT_debug_utils table (design §5): the two measured messenger
/// commands, fetched via `vkGetInstanceProcAddr(instance, name)`.
/// OPTIONAL at load: constructed unconditionally — when the extension
/// is off the entries load as guarded panic trampolines (ash's exact
/// posture); every call site is guarded (validation_active /
/// messenger != null) so a trampoline is unreachable by construction.
#[derive(Debug)]
pub(crate) struct DebugUtilsTable {
    /// `vkCreateDebugUtilsMessengerEXT` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_debug_utils_messenger_ext: types::PFN_vkCreateDebugUtilsMessengerEXT,
    /// `vkDestroyDebugUtilsMessengerEXT` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_debug_utils_messenger_ext: types::PFN_vkDestroyDebugUtilsMessengerEXT,
}

/// The VK_KHR_swapchain table (design §5, landed at L3f — the
/// swapchain migration): the five measured swapchain commands, ALL
/// fetched via `vkGetDeviceProcAddr(device, name)` — ash's exact
/// device-level fetch path (its generated extension loaders' `Device::new`
/// rides the instance's get_device_proc_addr; verified at source).
/// REQUIRED at load (fail-closed): swapchain creation/presentation is
/// unconditional once the device serves a surface (VK_KHR_swapchain is
/// enabled with the device — the extension plan's own requirement).
#[derive(Debug)]
pub(crate) struct SwapchainTable {
    /// `vkCreateSwapchainKHR` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub create_swapchain_khr: types::PFN_vkCreateSwapchainKHR,
    /// `vkGetSwapchainImagesKHR` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub get_swapchain_images_khr: types::PFN_vkGetSwapchainImagesKHR,
    /// `vkAcquireNextImageKHR` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub acquire_next_image_khr: types::PFN_vkAcquireNextImageKHR,
    /// `vkQueuePresentKHR` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub queue_present_khr: types::PFN_vkQueuePresentKHR,
    /// `vkDestroySwapchainKHR` — the registry PFN (loaded-then-null-checked data;
    /// the fail-closed law refuses construction on a missing entry).
    pub destroy_swapchain_khr: types::PFN_vkDestroySwapchainKHR,
}

impl EntryTable {
    /// Loads the entry table. `get_instance_proc_addr` is the dlsym'd
    /// bootstrap (fail-closed before this call); `resolve` fetches the two
    /// entry commands via `vkGetInstanceProcAddr(NULL, name)`.
    pub(crate) fn load(
        get_instance_proc_addr: types::PFN_vkGetInstanceProcAddr,
        resolve: &mut impl FnMut(&CStr) -> Option<NonNull<c_void>>,
    ) -> Result<Self, RendererError> {
        Ok(Self {
            get_instance_proc_addr,
            enumerate_instance_extension_properties: load_field!(
                resolve,
                c"vkEnumerateInstanceExtensionProperties",
                types::PFN_vkEnumerateInstanceExtensionProperties
            ),
            create_instance: load_field!(resolve, c"vkCreateInstance", types::PFN_vkCreateInstance),
        })
    }
}

impl InstanceTable {
    /// Loads the table through `resolve` (the production chain binds
    /// GIPA/GDPA to the live handles; the battery injects a synthetic
    /// resolver). Fail-closed: a missing entry refuses construction with
    /// the typed refusal naming the command (design §3).
    pub(crate) fn load(
        resolve: &mut impl FnMut(&CStr) -> Option<NonNull<c_void>>,
    ) -> Result<Self, RendererError> {
        Ok(Self {
            create_device: load_field!(resolve, c"vkCreateDevice", types::PFN_vkCreateDevice),
            destroy_instance: load_field!(
                resolve,
                c"vkDestroyInstance",
                types::PFN_vkDestroyInstance
            ),
            enumerate_device_extension_properties: load_field!(
                resolve,
                c"vkEnumerateDeviceExtensionProperties",
                types::PFN_vkEnumerateDeviceExtensionProperties
            ),
            enumerate_physical_devices: load_field!(
                resolve,
                c"vkEnumeratePhysicalDevices",
                types::PFN_vkEnumeratePhysicalDevices
            ),
            get_physical_device_format_properties: load_field!(
                resolve,
                c"vkGetPhysicalDeviceFormatProperties",
                types::PFN_vkGetPhysicalDeviceFormatProperties
            ),
            get_physical_device_image_format_properties: load_field!(
                resolve,
                c"vkGetPhysicalDeviceImageFormatProperties",
                types::PFN_vkGetPhysicalDeviceImageFormatProperties
            ),
            get_physical_device_memory_properties: load_field!(
                resolve,
                c"vkGetPhysicalDeviceMemoryProperties",
                types::PFN_vkGetPhysicalDeviceMemoryProperties
            ),
            get_physical_device_properties: load_field!(
                resolve,
                c"vkGetPhysicalDeviceProperties",
                types::PFN_vkGetPhysicalDeviceProperties
            ),
            get_physical_device_queue_family_properties: load_field!(
                resolve,
                c"vkGetPhysicalDeviceQueueFamilyProperties",
                types::PFN_vkGetPhysicalDeviceQueueFamilyProperties
            ),
            get_device_proc_addr: load_field!(
                resolve,
                c"vkGetDeviceProcAddr",
                types::PFN_vkGetDeviceProcAddr
            ),
        })
    }
}

impl DeviceTable {
    /// Loads the table through `resolve` (the production chain binds
    /// GIPA/GDPA to the live handles; the battery injects a synthetic
    /// resolver). Fail-closed: a missing entry refuses construction with
    /// the typed refusal naming the command (design §3).
    pub(crate) fn load(
        resolve: &mut impl FnMut(&CStr) -> Option<NonNull<c_void>>,
    ) -> Result<Self, RendererError> {
        Ok(Self {
            free_memory: load_field!(resolve, c"vkFreeMemory", types::PFN_vkFreeMemory),
            destroy_buffer: load_field!(resolve, c"vkDestroyBuffer", types::PFN_vkDestroyBuffer),
            destroy_pipeline: load_field!(
                resolve,
                c"vkDestroyPipeline",
                types::PFN_vkDestroyPipeline
            ),
            unmap_memory: load_field!(resolve, c"vkUnmapMemory", types::PFN_vkUnmapMemory),
            destroy_shader_module: load_field!(
                resolve,
                c"vkDestroyShaderModule",
                types::PFN_vkDestroyShaderModule
            ),
            cmd_pipeline_barrier: load_field!(
                resolve,
                c"vkCmdPipelineBarrier",
                types::PFN_vkCmdPipelineBarrier
            ),
            update_descriptor_sets: load_field!(
                resolve,
                c"vkUpdateDescriptorSets",
                types::PFN_vkUpdateDescriptorSets
            ),
            cmd_draw: load_field!(resolve, c"vkCmdDraw", types::PFN_vkCmdDraw),
            destroy_descriptor_pool: load_field!(
                resolve,
                c"vkDestroyDescriptorPool",
                types::PFN_vkDestroyDescriptorPool
            ),
            create_pipeline_layout: load_field!(
                resolve,
                c"vkCreatePipelineLayout",
                types::PFN_vkCreatePipelineLayout
            ),
            cmd_bind_descriptor_sets: load_field!(
                resolve,
                c"vkCmdBindDescriptorSets",
                types::PFN_vkCmdBindDescriptorSets
            ),
            destroy_pipeline_layout: load_field!(
                resolve,
                c"vkDestroyPipelineLayout",
                types::PFN_vkDestroyPipelineLayout
            ),
            get_fence_status: load_field!(
                resolve,
                c"vkGetFenceStatus",
                types::PFN_vkGetFenceStatus
            ),
            cmd_bind_vertex_buffers: load_field!(
                resolve,
                c"vkCmdBindVertexBuffers",
                types::PFN_vkCmdBindVertexBuffers
            ),
            cmd_bind_pipeline: load_field!(
                resolve,
                c"vkCmdBindPipeline",
                types::PFN_vkCmdBindPipeline
            ),
            get_image_memory_requirements: load_field!(
                resolve,
                c"vkGetImageMemoryRequirements",
                types::PFN_vkGetImageMemoryRequirements
            ),
            destroy_fence: load_field!(resolve, c"vkDestroyFence", types::PFN_vkDestroyFence),
            cmd_set_viewport: load_field!(
                resolve,
                c"vkCmdSetViewport",
                types::PFN_vkCmdSetViewport
            ),
            get_buffer_memory_requirements: load_field!(
                resolve,
                c"vkGetBufferMemoryRequirements",
                types::PFN_vkGetBufferMemoryRequirements
            ),
            destroy_descriptor_set_layout: load_field!(
                resolve,
                c"vkDestroyDescriptorSetLayout",
                types::PFN_vkDestroyDescriptorSetLayout
            ),
            cmd_set_scissor: load_field!(resolve, c"vkCmdSetScissor", types::PFN_vkCmdSetScissor),
            cmd_end_render_pass: load_field!(
                resolve,
                c"vkCmdEndRenderPass",
                types::PFN_vkCmdEndRenderPass
            ),
            cmd_begin_render_pass: load_field!(
                resolve,
                c"vkCmdBeginRenderPass",
                types::PFN_vkCmdBeginRenderPass
            ),
            destroy_render_pass: load_field!(
                resolve,
                c"vkDestroyRenderPass",
                types::PFN_vkDestroyRenderPass
            ),
            destroy_image_view: load_field!(
                resolve,
                c"vkDestroyImageView",
                types::PFN_vkDestroyImageView
            ),
            create_render_pass: load_field!(
                resolve,
                c"vkCreateRenderPass",
                types::PFN_vkCreateRenderPass
            ),
            cmd_copy_buffer_to_image: load_field!(
                resolve,
                c"vkCmdCopyBufferToImage",
                types::PFN_vkCmdCopyBufferToImage
            ),
            allocate_descriptor_sets: load_field!(
                resolve,
                c"vkAllocateDescriptorSets",
                types::PFN_vkAllocateDescriptorSets
            ),
            device_wait_idle: load_field!(
                resolve,
                c"vkDeviceWaitIdle",
                types::PFN_vkDeviceWaitIdle
            ),
            destroy_image: load_field!(resolve, c"vkDestroyImage", types::PFN_vkDestroyImage),
            create_sampler: load_field!(resolve, c"vkCreateSampler", types::PFN_vkCreateSampler),
            create_buffer: load_field!(resolve, c"vkCreateBuffer", types::PFN_vkCreateBuffer),
            bind_image_memory: load_field!(
                resolve,
                c"vkBindImageMemory",
                types::PFN_vkBindImageMemory
            ),
            bind_buffer_memory: load_field!(
                resolve,
                c"vkBindBufferMemory",
                types::PFN_vkBindBufferMemory
            ),
            destroy_semaphore: load_field!(
                resolve,
                c"vkDestroySemaphore",
                types::PFN_vkDestroySemaphore
            ),
            destroy_command_pool: load_field!(
                resolve,
                c"vkDestroyCommandPool",
                types::PFN_vkDestroyCommandPool
            ),
            create_image_view: load_field!(
                resolve,
                c"vkCreateImageView",
                types::PFN_vkCreateImageView
            ),
            create_descriptor_set_layout: load_field!(
                resolve,
                c"vkCreateDescriptorSetLayout",
                types::PFN_vkCreateDescriptorSetLayout
            ),
            create_command_pool: load_field!(
                resolve,
                c"vkCreateCommandPool",
                types::PFN_vkCreateCommandPool
            ),
            cmd_push_constants: load_field!(
                resolve,
                c"vkCmdPushConstants",
                types::PFN_vkCmdPushConstants
            ),
            cmd_draw_indirect: load_field!(
                resolve,
                c"vkCmdDrawIndirect",
                types::PFN_vkCmdDrawIndirect
            ),
            cmd_draw_indexed: load_field!(
                resolve,
                c"vkCmdDrawIndexed",
                types::PFN_vkCmdDrawIndexed
            ),
            allocate_command_buffers: load_field!(
                resolve,
                c"vkAllocateCommandBuffers",
                types::PFN_vkAllocateCommandBuffers
            ),
            destroy_sampler: load_field!(resolve, c"vkDestroySampler", types::PFN_vkDestroySampler),
            destroy_framebuffer: load_field!(
                resolve,
                c"vkDestroyFramebuffer",
                types::PFN_vkDestroyFramebuffer
            ),
            destroy_device: load_field!(resolve, c"vkDestroyDevice", types::PFN_vkDestroyDevice),
            create_image: load_field!(resolve, c"vkCreateImage", types::PFN_vkCreateImage),
            create_framebuffer: load_field!(
                resolve,
                c"vkCreateFramebuffer",
                types::PFN_vkCreateFramebuffer
            ),
            create_descriptor_pool: load_field!(
                resolve,
                c"vkCreateDescriptorPool",
                types::PFN_vkCreateDescriptorPool
            ),
            cmd_write_timestamp: load_field!(
                resolve,
                c"vkCmdWriteTimestamp",
                types::PFN_vkCmdWriteTimestamp
            ),
            cmd_update_buffer: load_field!(
                resolve,
                c"vkCmdUpdateBuffer",
                types::PFN_vkCmdUpdateBuffer
            ),
            cmd_copy_image_to_buffer: load_field!(
                resolve,
                c"vkCmdCopyImageToBuffer",
                types::PFN_vkCmdCopyImageToBuffer
            ),
            cmd_copy_buffer: load_field!(resolve, c"vkCmdCopyBuffer", types::PFN_vkCmdCopyBuffer),
            cmd_bind_index_buffer: load_field!(
                resolve,
                c"vkCmdBindIndexBuffer",
                types::PFN_vkCmdBindIndexBuffer
            ),
            reset_command_buffer: load_field!(
                resolve,
                c"vkResetCommandBuffer",
                types::PFN_vkResetCommandBuffer
            ),
            queue_submit: load_field!(resolve, c"vkQueueSubmit", types::PFN_vkQueueSubmit),
            get_query_pool_results: load_field!(
                resolve,
                c"vkGetQueryPoolResults",
                types::PFN_vkGetQueryPoolResults
            ),
            get_device_queue: load_field!(
                resolve,
                c"vkGetDeviceQueue",
                types::PFN_vkGetDeviceQueue
            ),
            destroy_query_pool: load_field!(
                resolve,
                c"vkDestroyQueryPool",
                types::PFN_vkDestroyQueryPool
            ),
            create_shader_module: load_field!(
                resolve,
                c"vkCreateShaderModule",
                types::PFN_vkCreateShaderModule
            ),
            create_query_pool: load_field!(
                resolve,
                c"vkCreateQueryPool",
                types::PFN_vkCreateQueryPool
            ),
            create_pipeline_cache: load_field!(
                resolve,
                c"vkCreatePipelineCache",
                types::PFN_vkCreatePipelineCache
            ),
            create_fence: load_field!(resolve, c"vkCreateFence", types::PFN_vkCreateFence),
            allocate_memory: load_field!(resolve, c"vkAllocateMemory", types::PFN_vkAllocateMemory),
            create_graphics_pipelines: load_field!(
                resolve,
                c"vkCreateGraphicsPipelines",
                types::PFN_vkCreateGraphicsPipelines
            ),
            map_memory: load_field!(resolve, c"vkMapMemory", types::PFN_vkMapMemory),
            wait_for_fences: load_field!(resolve, c"vkWaitForFences", types::PFN_vkWaitForFences),
            free_command_buffers: load_field!(
                resolve,
                c"vkFreeCommandBuffers",
                types::PFN_vkFreeCommandBuffers
            ),
            begin_command_buffer: load_field!(
                resolve,
                c"vkBeginCommandBuffer",
                types::PFN_vkBeginCommandBuffer
            ),
            end_command_buffer: load_field!(
                resolve,
                c"vkEndCommandBuffer",
                types::PFN_vkEndCommandBuffer
            ),
            create_semaphore: load_field!(
                resolve,
                c"vkCreateSemaphore",
                types::PFN_vkCreateSemaphore
            ),
            reset_fences: load_field!(resolve, c"vkResetFences", types::PFN_vkResetFences),
            destroy_pipeline_cache: load_field!(
                resolve,
                c"vkDestroyPipelineCache",
                types::PFN_vkDestroyPipelineCache
            ),
            cmd_reset_query_pool: load_field!(
                resolve,
                c"vkCmdResetQueryPool",
                types::PFN_vkCmdResetQueryPool
            ),
        })
    }
}

impl SurfaceTable {
    /// Loads the table through `resolve` (the production chain binds
    /// GIPA/GDPA to the live handles; the battery injects a synthetic
    /// resolver). Fail-closed: a missing entry refuses construction with
    /// the typed refusal naming the command (design §3).
    pub(crate) fn load(
        resolve: &mut impl FnMut(&CStr) -> Option<NonNull<c_void>>,
    ) -> Result<Self, RendererError> {
        Ok(Self {
            destroy_surface_khr: load_field!(
                resolve,
                c"vkDestroySurfaceKHR",
                types::PFN_vkDestroySurfaceKHR
            ),
            get_physical_device_surface_support_khr: load_field!(
                resolve,
                c"vkGetPhysicalDeviceSurfaceSupportKHR",
                types::PFN_vkGetPhysicalDeviceSurfaceSupportKHR
            ),
            get_physical_device_surface_present_modes_khr: load_field!(
                resolve,
                c"vkGetPhysicalDeviceSurfacePresentModesKHR",
                types::PFN_vkGetPhysicalDeviceSurfacePresentModesKHR
            ),
            get_physical_device_surface_formats_khr: load_field!(
                resolve,
                c"vkGetPhysicalDeviceSurfaceFormatsKHR",
                types::PFN_vkGetPhysicalDeviceSurfaceFormatsKHR
            ),
            get_physical_device_surface_capabilities_khr: load_field!(
                resolve,
                c"vkGetPhysicalDeviceSurfaceCapabilitiesKHR",
                types::PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR
            ),
        })
    }
}

impl SwapchainTable {
    /// Loads the table through `resolve` (the production chain binds
    /// GIPA/GDPA to the live handles; the battery injects a synthetic
    /// resolver). Fail-closed: a missing entry refuses construction with
    /// the typed refusal naming the command (design §3).
    pub(crate) fn load(
        resolve: &mut impl FnMut(&CStr) -> Option<NonNull<c_void>>,
    ) -> Result<Self, RendererError> {
        Ok(Self {
            create_swapchain_khr: load_field!(
                resolve,
                c"vkCreateSwapchainKHR",
                types::PFN_vkCreateSwapchainKHR
            ),
            get_swapchain_images_khr: load_field!(
                resolve,
                c"vkGetSwapchainImagesKHR",
                types::PFN_vkGetSwapchainImagesKHR
            ),
            acquire_next_image_khr: load_field!(
                resolve,
                c"vkAcquireNextImageKHR",
                types::PFN_vkAcquireNextImageKHR
            ),
            queue_present_khr: load_field!(
                resolve,
                c"vkQueuePresentKHR",
                types::PFN_vkQueuePresentKHR
            ),
            destroy_swapchain_khr: load_field!(
                resolve,
                c"vkDestroySwapchainKHR",
                types::PFN_vkDestroySwapchainKHR
            ),
        })
    }
}

impl DebugUtilsTable {
    /// Loads the table through `resolve`. OPTIONAL law: a missing entry
    /// loads a guarded panic trampoline instead of refusing (the extension
    /// may be off; every call site guards on validation_active /
    /// messenger != null, exactly as the ash-era loaders' trampolines were
    /// unreachable under the same guards).
    pub(crate) fn load(resolve: &mut impl FnMut(&CStr) -> Option<NonNull<c_void>>) -> Self {
        let create_debug_utils_messenger_ext: types::PFN_vkCreateDebugUtilsMessengerEXT =
            match resolve(c"vkCreateDebugUtilsMessengerEXT") {
                Some(ptr) => {
                    // SAFETY: as `load_field` — the pointer-sized transmute's
                    // compile-time size check is the witness; the resolver's
                    // pointer is a live Vulkan function pointer (production)
                    // or the battery's synthetic sentinel (tests, never called).
                    unsafe {
                        core::mem::transmute::<*mut c_void, types::PFN_vkCreateDebugUtilsMessengerEXT>(
                            ptr.as_ptr(),
                        )
                    }
                }
                // The optional-capability law: the extension may be off —
                // the guarded trampoline keeps the field a typed stop instead
                // of a null call (the call-site guards make it unreachable).
                None => missing_create_debug_utils_messenger_ext,
            };
        let destroy_debug_utils_messenger_ext: types::PFN_vkDestroyDebugUtilsMessengerEXT =
            match resolve(c"vkDestroyDebugUtilsMessengerEXT") {
                Some(ptr) => {
                    // SAFETY: as the create sibling above — the pointer-sized
                    // transmute's compile-time size check is the witness.
                    unsafe {
                        core::mem::transmute::<
                            *mut c_void,
                            types::PFN_vkDestroyDebugUtilsMessengerEXT,
                        >(ptr.as_ptr())
                    }
                }
                None => missing_destroy_debug_utils_messenger_ext,
            };
        Self {
            create_debug_utils_messenger_ext,
            destroy_debug_utils_messenger_ext,
        }
    }
}

/// The guarded trampoline for a missing `vkCreateDebugUtilsMessengerEXT`:
/// panics if ever called — which the messenger guards make unreachable
/// (the extension is off => validation_active is false => no create call;
/// ash's generated loaders install the same panic posture for missing
/// extension entry points).
unsafe extern "system" fn missing_create_debug_utils_messenger_ext(
    _instance: types::Instance,
    _create_info: *const types::DebugUtilsMessengerCreateInfoEXT,
    _allocation_callbacks: *const types::AllocationCallbacks,
    _messenger: *mut types::DebugUtilsMessengerEXT,
) -> types::Result {
    panic!(
        "VK_EXT_debug_utils is not enabled — the guarded call paths must never reach vkCreateDebugUtilsMessengerEXT"
    )
}

/// The guarded trampoline for a missing `vkDestroyDebugUtilsMessengerEXT`
/// (the same optional-capability law as its create sibling).
unsafe extern "system" fn missing_destroy_debug_utils_messenger_ext(
    _instance: types::Instance,
    _messenger: types::DebugUtilsMessengerEXT,
    _allocation_callbacks: *const types::AllocationCallbacks,
) {
    panic!(
        "VK_EXT_debug_utils is not enabled — the guarded call paths must never reach vkDestroyDebugUtilsMessengerEXT"
    )
}

#[cfg(test)]
mod tests {
    use super::{
        DebugUtilsTable, DeviceTable, EntryTable, InstanceTable, RendererError, SurfaceTable,
        SwapchainTable, missing_create_debug_utils_messenger_ext,
        missing_destroy_debug_utils_messenger_ext, types,
    };
    use core::ffi::{CStr, c_void};
    use core::ptr::NonNull;

    /// FNV-1a (the engine's hash precedent) — the synthetic resolver's
    /// sentinel source: every registry name gets a distinct non-null
    /// sentinel, so a field carrying the WRONG command's pointer (a
    /// cross-wired load) fails the roundtrip assert that names it.
    fn fnv1a(bytes: &[u8]) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for &byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    fn sentinel(name: &CStr) -> usize {
        // The +0x1000 offset keeps every sentinel non-null by construction
        // (an FNV-1a result of zero would otherwise read as 'missing').
        fnv1a(name.to_bytes()) as usize + 0x1000
    }

    /// The recording resolver: returns the name's sentinel and records
    /// every name it was asked for — the battery's witness that each
    /// table field loads under ITS OWN registry name.
    struct RecordingResolver {
        asked: Vec<String>,
        deny: Vec<String>,
    }

    impl RecordingResolver {
        fn new() -> Self {
            Self {
                asked: Vec::new(),
                deny: Vec::new(),
            }
        }

        fn denying(names: &[&str]) -> Self {
            Self {
                asked: Vec::new(),
                deny: names.iter().map(|n| n.to_string()).collect(),
            }
        }

        fn resolve(&mut self, name: &CStr) -> Option<NonNull<c_void>> {
            let text = name.to_string_lossy().into_owned();
            if self.deny.iter().any(|denied| denied == &text) {
                return None;
            }
            self.asked.push(text);
            // SAFETY (test-only): the sentinel is a synthetic address the
            // battery NEVER calls and NEVER dereferences — it exists only to
            // be compared against the loaded table fields.
            NonNull::new(sentinel(name) as *mut c_void)
        }
    }

    /// Reads a table field's pointer value (never called, never dereferenced).
    /// A macro, not a generic fn: the transmute's size check fires per
    /// expansion at the concrete field type (the generic form is
    /// dependently-sized — E0512).
    macro_rules! field_ptr {
        ($f:expr) => {{
            // The fn pointer reinterpreted as a raw pointer — a safe
            // pointer cast (both pointer-sized; the value is never called,
            // never dereferenced — the battery only compares it).
            ($f as *mut c_void) as usize
        }};
    }

    /// The EntryTable roundtrip's synthetic bootstrap symbol (production
    /// dlsym's the real one; the battery only witnesses its carry-through).
    unsafe extern "system" fn synthetic_gipa(
        _instance: types::Instance,
        _name: *const core::ffi::c_char,
    ) -> types::PFN_vkVoidFunction {
        None
    }

    /// WITNESS (the table roundtrip): every entry_table field loads under its
    /// OWN registry name — the sentinel match ties each field to the exact
    /// command the loader asked for, and the asked-set check pins that NO
    /// command is asked twice and none is skipped (the 'corrupted loader
    /// name' class the RED doctors attack).
    #[test]
    fn the_entry_table_roundtrip_places_every_command_under_its_registry_name() {
        let mut resolver = RecordingResolver::new();
        let gipa: types::PFN_vkGetInstanceProcAddr = synthetic_gipa;
        let table = EntryTable::load(gipa, &mut |name| resolver.resolve(name))
            .expect("the synthetic resolver supplies every entry");
        let mut expected: Vec<String> = vec![
            "vkEnumerateInstanceExtensionProperties".into(),
            "vkCreateInstance".into(),
        ];
        expected.sort();
        let mut asked_set = resolver.asked.clone();
        asked_set.sort();
        assert_eq!(
            asked_set, expected,
            "the asked-command set drifts from the table assignment"
        );
        assert_eq!(
            field_ptr!(table.get_instance_proc_addr),
            field_ptr!(gipa),
            "the bootstrap symbol rides through the table"
        );
        assert_eq!(
            field_ptr!(table.enumerate_instance_extension_properties),
            sentinel(c"vkEnumerateInstanceExtensionProperties"),
            "`vkEnumerateInstanceExtensionProperties` did not land in `enumerate_instance_extension_properties`"
        );
        assert_eq!(
            field_ptr!(table.create_instance),
            sentinel(c"vkCreateInstance"),
            "`vkCreateInstance` did not land in `create_instance`"
        );
    }

    /// WITNESS (the table roundtrip): every instance_table field loads under its
    /// OWN registry name — the sentinel match ties each field to the exact
    /// command the loader asked for, and the asked-set check pins that NO
    /// command is asked twice and none is skipped (the 'corrupted loader
    /// name' class the RED doctors attack).
    #[test]
    fn the_instance_table_roundtrip_places_every_command_under_its_registry_name() {
        let mut resolver = RecordingResolver::new();
        let table = InstanceTable::load(&mut |name| resolver.resolve(name))
            .expect("the synthetic resolver supplies every entry");
        let mut expected: Vec<String> = vec![
            "vkCreateDevice".into(),
            "vkDestroyInstance".into(),
            "vkEnumerateDeviceExtensionProperties".into(),
            "vkEnumeratePhysicalDevices".into(),
            "vkGetPhysicalDeviceFormatProperties".into(),
            "vkGetPhysicalDeviceImageFormatProperties".into(),
            "vkGetPhysicalDeviceMemoryProperties".into(),
            "vkGetPhysicalDeviceProperties".into(),
            "vkGetPhysicalDeviceQueueFamilyProperties".into(),
            "vkGetDeviceProcAddr".into(),
        ];
        expected.sort();
        let mut asked_set = resolver.asked.clone();
        asked_set.sort();
        assert_eq!(
            asked_set, expected,
            "the asked-command set drifts from the table assignment"
        );
        assert_eq!(
            field_ptr!(table.create_device),
            sentinel(c"vkCreateDevice"),
            "`vkCreateDevice` did not land in `create_device`"
        );
        assert_eq!(
            field_ptr!(table.destroy_instance),
            sentinel(c"vkDestroyInstance"),
            "`vkDestroyInstance` did not land in `destroy_instance`"
        );
        assert_eq!(
            field_ptr!(table.enumerate_device_extension_properties),
            sentinel(c"vkEnumerateDeviceExtensionProperties"),
            "`vkEnumerateDeviceExtensionProperties` did not land in `enumerate_device_extension_properties`"
        );
        assert_eq!(
            field_ptr!(table.enumerate_physical_devices),
            sentinel(c"vkEnumeratePhysicalDevices"),
            "`vkEnumeratePhysicalDevices` did not land in `enumerate_physical_devices`"
        );
        assert_eq!(
            field_ptr!(table.get_physical_device_format_properties),
            sentinel(c"vkGetPhysicalDeviceFormatProperties"),
            "`vkGetPhysicalDeviceFormatProperties` did not land in `get_physical_device_format_properties`"
        );
        assert_eq!(
            field_ptr!(table.get_physical_device_image_format_properties),
            sentinel(c"vkGetPhysicalDeviceImageFormatProperties"),
            "`vkGetPhysicalDeviceImageFormatProperties` did not land in `get_physical_device_image_format_properties`"
        );
        assert_eq!(
            field_ptr!(table.get_physical_device_memory_properties),
            sentinel(c"vkGetPhysicalDeviceMemoryProperties"),
            "`vkGetPhysicalDeviceMemoryProperties` did not land in `get_physical_device_memory_properties`"
        );
        assert_eq!(
            field_ptr!(table.get_physical_device_properties),
            sentinel(c"vkGetPhysicalDeviceProperties"),
            "`vkGetPhysicalDeviceProperties` did not land in `get_physical_device_properties`"
        );
        assert_eq!(
            field_ptr!(table.get_physical_device_queue_family_properties),
            sentinel(c"vkGetPhysicalDeviceQueueFamilyProperties"),
            "`vkGetPhysicalDeviceQueueFamilyProperties` did not land in `get_physical_device_queue_family_properties`"
        );
        assert_eq!(
            field_ptr!(table.get_device_proc_addr),
            sentinel(c"vkGetDeviceProcAddr"),
            "`vkGetDeviceProcAddr` did not land in `get_device_proc_addr`"
        );
    }

    /// WITNESS (the table roundtrip): every device_table field loads under its
    /// OWN registry name — the sentinel match ties each field to the exact
    /// command the loader asked for, and the asked-set check pins that NO
    /// command is asked twice and none is skipped (the 'corrupted loader
    /// name' class the RED doctors attack).
    #[test]
    fn the_device_table_roundtrip_places_every_command_under_its_registry_name() {
        let mut resolver = RecordingResolver::new();
        let table = DeviceTable::load(&mut |name| resolver.resolve(name))
            .expect("the synthetic resolver supplies every entry");
        let mut expected: Vec<String> = vec![
            "vkFreeMemory".into(),
            "vkDestroyBuffer".into(),
            "vkDestroyPipeline".into(),
            "vkUnmapMemory".into(),
            "vkDestroyShaderModule".into(),
            "vkCmdPipelineBarrier".into(),
            "vkUpdateDescriptorSets".into(),
            "vkCmdDraw".into(),
            "vkDestroyDescriptorPool".into(),
            "vkCreatePipelineLayout".into(),
            "vkCmdBindDescriptorSets".into(),
            "vkDestroyPipelineLayout".into(),
            "vkGetFenceStatus".into(),
            "vkCmdBindVertexBuffers".into(),
            "vkCmdBindPipeline".into(),
            "vkGetImageMemoryRequirements".into(),
            "vkDestroyFence".into(),
            "vkCmdSetViewport".into(),
            "vkGetBufferMemoryRequirements".into(),
            "vkDestroyDescriptorSetLayout".into(),
            "vkCmdSetScissor".into(),
            "vkCmdEndRenderPass".into(),
            "vkCmdBeginRenderPass".into(),
            "vkDestroyRenderPass".into(),
            "vkDestroyImageView".into(),
            "vkCreateRenderPass".into(),
            "vkCmdCopyBufferToImage".into(),
            "vkAllocateDescriptorSets".into(),
            "vkDeviceWaitIdle".into(),
            "vkDestroyImage".into(),
            "vkCreateSampler".into(),
            "vkCreateBuffer".into(),
            "vkBindImageMemory".into(),
            "vkBindBufferMemory".into(),
            "vkDestroySemaphore".into(),
            "vkDestroyCommandPool".into(),
            "vkCreateImageView".into(),
            "vkCreateDescriptorSetLayout".into(),
            "vkCreateCommandPool".into(),
            "vkCmdPushConstants".into(),
            "vkCmdDrawIndirect".into(),
            "vkCmdDrawIndexed".into(),
            "vkAllocateCommandBuffers".into(),
            "vkDestroySampler".into(),
            "vkDestroyFramebuffer".into(),
            "vkDestroyDevice".into(),
            "vkCreateImage".into(),
            "vkCreateFramebuffer".into(),
            "vkCreateDescriptorPool".into(),
            "vkCmdWriteTimestamp".into(),
            "vkCmdUpdateBuffer".into(),
            "vkCmdCopyImageToBuffer".into(),
            "vkCmdCopyBuffer".into(),
            "vkCmdBindIndexBuffer".into(),
            "vkResetCommandBuffer".into(),
            "vkQueueSubmit".into(),
            "vkGetQueryPoolResults".into(),
            "vkGetDeviceQueue".into(),
            "vkDestroyQueryPool".into(),
            "vkCreateShaderModule".into(),
            "vkCreateQueryPool".into(),
            "vkCreatePipelineCache".into(),
            "vkCreateFence".into(),
            "vkAllocateMemory".into(),
            "vkCreateGraphicsPipelines".into(),
            "vkMapMemory".into(),
            "vkWaitForFences".into(),
            "vkFreeCommandBuffers".into(),
            "vkBeginCommandBuffer".into(),
            "vkEndCommandBuffer".into(),
            "vkCreateSemaphore".into(),
            "vkResetFences".into(),
            "vkDestroyPipelineCache".into(),
            "vkCmdResetQueryPool".into(),
        ];
        expected.sort();
        let mut asked_set = resolver.asked.clone();
        asked_set.sort();
        assert_eq!(
            asked_set, expected,
            "the asked-command set drifts from the table assignment"
        );
        assert_eq!(
            field_ptr!(table.free_memory),
            sentinel(c"vkFreeMemory"),
            "`vkFreeMemory` did not land in `free_memory`"
        );
        assert_eq!(
            field_ptr!(table.destroy_buffer),
            sentinel(c"vkDestroyBuffer"),
            "`vkDestroyBuffer` did not land in `destroy_buffer`"
        );
        assert_eq!(
            field_ptr!(table.destroy_pipeline),
            sentinel(c"vkDestroyPipeline"),
            "`vkDestroyPipeline` did not land in `destroy_pipeline`"
        );
        assert_eq!(
            field_ptr!(table.unmap_memory),
            sentinel(c"vkUnmapMemory"),
            "`vkUnmapMemory` did not land in `unmap_memory`"
        );
        assert_eq!(
            field_ptr!(table.destroy_shader_module),
            sentinel(c"vkDestroyShaderModule"),
            "`vkDestroyShaderModule` did not land in `destroy_shader_module`"
        );
        assert_eq!(
            field_ptr!(table.cmd_pipeline_barrier),
            sentinel(c"vkCmdPipelineBarrier"),
            "`vkCmdPipelineBarrier` did not land in `cmd_pipeline_barrier`"
        );
        assert_eq!(
            field_ptr!(table.update_descriptor_sets),
            sentinel(c"vkUpdateDescriptorSets"),
            "`vkUpdateDescriptorSets` did not land in `update_descriptor_sets`"
        );
        assert_eq!(
            field_ptr!(table.cmd_draw),
            sentinel(c"vkCmdDraw"),
            "`vkCmdDraw` did not land in `cmd_draw`"
        );
        assert_eq!(
            field_ptr!(table.destroy_descriptor_pool),
            sentinel(c"vkDestroyDescriptorPool"),
            "`vkDestroyDescriptorPool` did not land in `destroy_descriptor_pool`"
        );
        assert_eq!(
            field_ptr!(table.create_pipeline_layout),
            sentinel(c"vkCreatePipelineLayout"),
            "`vkCreatePipelineLayout` did not land in `create_pipeline_layout`"
        );
        assert_eq!(
            field_ptr!(table.cmd_bind_descriptor_sets),
            sentinel(c"vkCmdBindDescriptorSets"),
            "`vkCmdBindDescriptorSets` did not land in `cmd_bind_descriptor_sets`"
        );
        assert_eq!(
            field_ptr!(table.destroy_pipeline_layout),
            sentinel(c"vkDestroyPipelineLayout"),
            "`vkDestroyPipelineLayout` did not land in `destroy_pipeline_layout`"
        );
        assert_eq!(
            field_ptr!(table.get_fence_status),
            sentinel(c"vkGetFenceStatus"),
            "`vkGetFenceStatus` did not land in `get_fence_status`"
        );
        assert_eq!(
            field_ptr!(table.cmd_bind_vertex_buffers),
            sentinel(c"vkCmdBindVertexBuffers"),
            "`vkCmdBindVertexBuffers` did not land in `cmd_bind_vertex_buffers`"
        );
        assert_eq!(
            field_ptr!(table.cmd_bind_pipeline),
            sentinel(c"vkCmdBindPipeline"),
            "`vkCmdBindPipeline` did not land in `cmd_bind_pipeline`"
        );
        assert_eq!(
            field_ptr!(table.get_image_memory_requirements),
            sentinel(c"vkGetImageMemoryRequirements"),
            "`vkGetImageMemoryRequirements` did not land in `get_image_memory_requirements`"
        );
        assert_eq!(
            field_ptr!(table.destroy_fence),
            sentinel(c"vkDestroyFence"),
            "`vkDestroyFence` did not land in `destroy_fence`"
        );
        assert_eq!(
            field_ptr!(table.cmd_set_viewport),
            sentinel(c"vkCmdSetViewport"),
            "`vkCmdSetViewport` did not land in `cmd_set_viewport`"
        );
        assert_eq!(
            field_ptr!(table.get_buffer_memory_requirements),
            sentinel(c"vkGetBufferMemoryRequirements"),
            "`vkGetBufferMemoryRequirements` did not land in `get_buffer_memory_requirements`"
        );
        assert_eq!(
            field_ptr!(table.destroy_descriptor_set_layout),
            sentinel(c"vkDestroyDescriptorSetLayout"),
            "`vkDestroyDescriptorSetLayout` did not land in `destroy_descriptor_set_layout`"
        );
        assert_eq!(
            field_ptr!(table.cmd_set_scissor),
            sentinel(c"vkCmdSetScissor"),
            "`vkCmdSetScissor` did not land in `cmd_set_scissor`"
        );
        assert_eq!(
            field_ptr!(table.cmd_end_render_pass),
            sentinel(c"vkCmdEndRenderPass"),
            "`vkCmdEndRenderPass` did not land in `cmd_end_render_pass`"
        );
        assert_eq!(
            field_ptr!(table.cmd_begin_render_pass),
            sentinel(c"vkCmdBeginRenderPass"),
            "`vkCmdBeginRenderPass` did not land in `cmd_begin_render_pass`"
        );
        assert_eq!(
            field_ptr!(table.destroy_render_pass),
            sentinel(c"vkDestroyRenderPass"),
            "`vkDestroyRenderPass` did not land in `destroy_render_pass`"
        );
        assert_eq!(
            field_ptr!(table.destroy_image_view),
            sentinel(c"vkDestroyImageView"),
            "`vkDestroyImageView` did not land in `destroy_image_view`"
        );
        assert_eq!(
            field_ptr!(table.create_render_pass),
            sentinel(c"vkCreateRenderPass"),
            "`vkCreateRenderPass` did not land in `create_render_pass`"
        );
        assert_eq!(
            field_ptr!(table.cmd_copy_buffer_to_image),
            sentinel(c"vkCmdCopyBufferToImage"),
            "`vkCmdCopyBufferToImage` did not land in `cmd_copy_buffer_to_image`"
        );
        assert_eq!(
            field_ptr!(table.allocate_descriptor_sets),
            sentinel(c"vkAllocateDescriptorSets"),
            "`vkAllocateDescriptorSets` did not land in `allocate_descriptor_sets`"
        );
        assert_eq!(
            field_ptr!(table.device_wait_idle),
            sentinel(c"vkDeviceWaitIdle"),
            "`vkDeviceWaitIdle` did not land in `device_wait_idle`"
        );
        assert_eq!(
            field_ptr!(table.destroy_image),
            sentinel(c"vkDestroyImage"),
            "`vkDestroyImage` did not land in `destroy_image`"
        );
        assert_eq!(
            field_ptr!(table.create_sampler),
            sentinel(c"vkCreateSampler"),
            "`vkCreateSampler` did not land in `create_sampler`"
        );
        assert_eq!(
            field_ptr!(table.create_buffer),
            sentinel(c"vkCreateBuffer"),
            "`vkCreateBuffer` did not land in `create_buffer`"
        );
        assert_eq!(
            field_ptr!(table.bind_image_memory),
            sentinel(c"vkBindImageMemory"),
            "`vkBindImageMemory` did not land in `bind_image_memory`"
        );
        assert_eq!(
            field_ptr!(table.bind_buffer_memory),
            sentinel(c"vkBindBufferMemory"),
            "`vkBindBufferMemory` did not land in `bind_buffer_memory`"
        );
        assert_eq!(
            field_ptr!(table.destroy_semaphore),
            sentinel(c"vkDestroySemaphore"),
            "`vkDestroySemaphore` did not land in `destroy_semaphore`"
        );
        assert_eq!(
            field_ptr!(table.destroy_command_pool),
            sentinel(c"vkDestroyCommandPool"),
            "`vkDestroyCommandPool` did not land in `destroy_command_pool`"
        );
        assert_eq!(
            field_ptr!(table.create_image_view),
            sentinel(c"vkCreateImageView"),
            "`vkCreateImageView` did not land in `create_image_view`"
        );
        assert_eq!(
            field_ptr!(table.create_descriptor_set_layout),
            sentinel(c"vkCreateDescriptorSetLayout"),
            "`vkCreateDescriptorSetLayout` did not land in `create_descriptor_set_layout`"
        );
        assert_eq!(
            field_ptr!(table.create_command_pool),
            sentinel(c"vkCreateCommandPool"),
            "`vkCreateCommandPool` did not land in `create_command_pool`"
        );
        assert_eq!(
            field_ptr!(table.cmd_push_constants),
            sentinel(c"vkCmdPushConstants"),
            "`vkCmdPushConstants` did not land in `cmd_push_constants`"
        );
        assert_eq!(
            field_ptr!(table.cmd_draw_indirect),
            sentinel(c"vkCmdDrawIndirect"),
            "`vkCmdDrawIndirect` did not land in `cmd_draw_indirect`"
        );
        assert_eq!(
            field_ptr!(table.cmd_draw_indexed),
            sentinel(c"vkCmdDrawIndexed"),
            "`vkCmdDrawIndexed` did not land in `cmd_draw_indexed`"
        );
        assert_eq!(
            field_ptr!(table.allocate_command_buffers),
            sentinel(c"vkAllocateCommandBuffers"),
            "`vkAllocateCommandBuffers` did not land in `allocate_command_buffers`"
        );
        assert_eq!(
            field_ptr!(table.destroy_sampler),
            sentinel(c"vkDestroySampler"),
            "`vkDestroySampler` did not land in `destroy_sampler`"
        );
        assert_eq!(
            field_ptr!(table.destroy_framebuffer),
            sentinel(c"vkDestroyFramebuffer"),
            "`vkDestroyFramebuffer` did not land in `destroy_framebuffer`"
        );
        assert_eq!(
            field_ptr!(table.destroy_device),
            sentinel(c"vkDestroyDevice"),
            "`vkDestroyDevice` did not land in `destroy_device`"
        );
        assert_eq!(
            field_ptr!(table.create_image),
            sentinel(c"vkCreateImage"),
            "`vkCreateImage` did not land in `create_image`"
        );
        assert_eq!(
            field_ptr!(table.create_framebuffer),
            sentinel(c"vkCreateFramebuffer"),
            "`vkCreateFramebuffer` did not land in `create_framebuffer`"
        );
        assert_eq!(
            field_ptr!(table.create_descriptor_pool),
            sentinel(c"vkCreateDescriptorPool"),
            "`vkCreateDescriptorPool` did not land in `create_descriptor_pool`"
        );
        assert_eq!(
            field_ptr!(table.cmd_write_timestamp),
            sentinel(c"vkCmdWriteTimestamp"),
            "`vkCmdWriteTimestamp` did not land in `cmd_write_timestamp`"
        );
        assert_eq!(
            field_ptr!(table.cmd_update_buffer),
            sentinel(c"vkCmdUpdateBuffer"),
            "`vkCmdUpdateBuffer` did not land in `cmd_update_buffer`"
        );
        assert_eq!(
            field_ptr!(table.cmd_copy_image_to_buffer),
            sentinel(c"vkCmdCopyImageToBuffer"),
            "`vkCmdCopyImageToBuffer` did not land in `cmd_copy_image_to_buffer`"
        );
        assert_eq!(
            field_ptr!(table.cmd_copy_buffer),
            sentinel(c"vkCmdCopyBuffer"),
            "`vkCmdCopyBuffer` did not land in `cmd_copy_buffer`"
        );
        assert_eq!(
            field_ptr!(table.cmd_bind_index_buffer),
            sentinel(c"vkCmdBindIndexBuffer"),
            "`vkCmdBindIndexBuffer` did not land in `cmd_bind_index_buffer`"
        );
        assert_eq!(
            field_ptr!(table.reset_command_buffer),
            sentinel(c"vkResetCommandBuffer"),
            "`vkResetCommandBuffer` did not land in `reset_command_buffer`"
        );
        assert_eq!(
            field_ptr!(table.queue_submit),
            sentinel(c"vkQueueSubmit"),
            "`vkQueueSubmit` did not land in `queue_submit`"
        );
        assert_eq!(
            field_ptr!(table.get_query_pool_results),
            sentinel(c"vkGetQueryPoolResults"),
            "`vkGetQueryPoolResults` did not land in `get_query_pool_results`"
        );
        assert_eq!(
            field_ptr!(table.get_device_queue),
            sentinel(c"vkGetDeviceQueue"),
            "`vkGetDeviceQueue` did not land in `get_device_queue`"
        );
        assert_eq!(
            field_ptr!(table.destroy_query_pool),
            sentinel(c"vkDestroyQueryPool"),
            "`vkDestroyQueryPool` did not land in `destroy_query_pool`"
        );
        assert_eq!(
            field_ptr!(table.create_shader_module),
            sentinel(c"vkCreateShaderModule"),
            "`vkCreateShaderModule` did not land in `create_shader_module`"
        );
        assert_eq!(
            field_ptr!(table.create_query_pool),
            sentinel(c"vkCreateQueryPool"),
            "`vkCreateQueryPool` did not land in `create_query_pool`"
        );
        assert_eq!(
            field_ptr!(table.create_pipeline_cache),
            sentinel(c"vkCreatePipelineCache"),
            "`vkCreatePipelineCache` did not land in `create_pipeline_cache`"
        );
        assert_eq!(
            field_ptr!(table.create_fence),
            sentinel(c"vkCreateFence"),
            "`vkCreateFence` did not land in `create_fence`"
        );
        assert_eq!(
            field_ptr!(table.allocate_memory),
            sentinel(c"vkAllocateMemory"),
            "`vkAllocateMemory` did not land in `allocate_memory`"
        );
        assert_eq!(
            field_ptr!(table.create_graphics_pipelines),
            sentinel(c"vkCreateGraphicsPipelines"),
            "`vkCreateGraphicsPipelines` did not land in `create_graphics_pipelines`"
        );
        assert_eq!(
            field_ptr!(table.map_memory),
            sentinel(c"vkMapMemory"),
            "`vkMapMemory` did not land in `map_memory`"
        );
        assert_eq!(
            field_ptr!(table.wait_for_fences),
            sentinel(c"vkWaitForFences"),
            "`vkWaitForFences` did not land in `wait_for_fences`"
        );
        assert_eq!(
            field_ptr!(table.free_command_buffers),
            sentinel(c"vkFreeCommandBuffers"),
            "`vkFreeCommandBuffers` did not land in `free_command_buffers`"
        );
        assert_eq!(
            field_ptr!(table.begin_command_buffer),
            sentinel(c"vkBeginCommandBuffer"),
            "`vkBeginCommandBuffer` did not land in `begin_command_buffer`"
        );
        assert_eq!(
            field_ptr!(table.end_command_buffer),
            sentinel(c"vkEndCommandBuffer"),
            "`vkEndCommandBuffer` did not land in `end_command_buffer`"
        );
        assert_eq!(
            field_ptr!(table.create_semaphore),
            sentinel(c"vkCreateSemaphore"),
            "`vkCreateSemaphore` did not land in `create_semaphore`"
        );
        assert_eq!(
            field_ptr!(table.reset_fences),
            sentinel(c"vkResetFences"),
            "`vkResetFences` did not land in `reset_fences`"
        );
        assert_eq!(
            field_ptr!(table.destroy_pipeline_cache),
            sentinel(c"vkDestroyPipelineCache"),
            "`vkDestroyPipelineCache` did not land in `destroy_pipeline_cache`"
        );
        assert_eq!(
            field_ptr!(table.cmd_reset_query_pool),
            sentinel(c"vkCmdResetQueryPool"),
            "`vkCmdResetQueryPool` did not land in `cmd_reset_query_pool`"
        );
    }

    /// WITNESS (the table roundtrip): every surface_table field loads under its
    /// OWN registry name — the sentinel match ties each field to the exact
    /// command the loader asked for, and the asked-set check pins that NO
    /// command is asked twice and none is skipped (the 'corrupted loader
    /// name' class the RED doctors attack).
    #[test]
    fn the_surface_table_roundtrip_places_every_command_under_its_registry_name() {
        let mut resolver = RecordingResolver::new();
        let table = SurfaceTable::load(&mut |name| resolver.resolve(name))
            .expect("the synthetic resolver supplies every entry");
        let mut expected: Vec<String> = vec![
            "vkDestroySurfaceKHR".into(),
            "vkGetPhysicalDeviceSurfaceSupportKHR".into(),
            "vkGetPhysicalDeviceSurfacePresentModesKHR".into(),
            "vkGetPhysicalDeviceSurfaceFormatsKHR".into(),
            "vkGetPhysicalDeviceSurfaceCapabilitiesKHR".into(),
        ];
        expected.sort();
        let mut asked_set = resolver.asked.clone();
        asked_set.sort();
        assert_eq!(
            asked_set, expected,
            "the asked-command set drifts from the table assignment"
        );
        assert_eq!(
            field_ptr!(table.destroy_surface_khr),
            sentinel(c"vkDestroySurfaceKHR"),
            "`vkDestroySurfaceKHR` did not land in `destroy_surface_khr`"
        );
        assert_eq!(
            field_ptr!(table.get_physical_device_surface_support_khr),
            sentinel(c"vkGetPhysicalDeviceSurfaceSupportKHR"),
            "`vkGetPhysicalDeviceSurfaceSupportKHR` did not land in `get_physical_device_surface_support_khr`"
        );
        assert_eq!(
            field_ptr!(table.get_physical_device_surface_present_modes_khr),
            sentinel(c"vkGetPhysicalDeviceSurfacePresentModesKHR"),
            "`vkGetPhysicalDeviceSurfacePresentModesKHR` did not land in `get_physical_device_surface_present_modes_khr`"
        );
        assert_eq!(
            field_ptr!(table.get_physical_device_surface_formats_khr),
            sentinel(c"vkGetPhysicalDeviceSurfaceFormatsKHR"),
            "`vkGetPhysicalDeviceSurfaceFormatsKHR` did not land in `get_physical_device_surface_formats_khr`"
        );
        assert_eq!(
            field_ptr!(table.get_physical_device_surface_capabilities_khr),
            sentinel(c"vkGetPhysicalDeviceSurfaceCapabilitiesKHR"),
            "`vkGetPhysicalDeviceSurfaceCapabilitiesKHR` did not land in `get_physical_device_surface_capabilities_khr`"
        );
    }

    /// WITNESS (the table roundtrip): every swapchain_table field loads under its
    /// OWN registry name — the sentinel match ties each field to the exact
    /// command the loader asked for, and the asked-set check pins that NO
    /// command is asked twice and none is skipped (the 'corrupted loader
    /// name' class the RED doctors attack).
    #[test]
    fn the_swapchain_table_roundtrip_places_every_command_under_its_registry_name() {
        let mut resolver = RecordingResolver::new();
        let table = SwapchainTable::load(&mut |name| resolver.resolve(name))
            .expect("the synthetic resolver supplies every entry");
        let mut expected: Vec<String> = vec![
            "vkCreateSwapchainKHR".into(),
            "vkGetSwapchainImagesKHR".into(),
            "vkAcquireNextImageKHR".into(),
            "vkQueuePresentKHR".into(),
            "vkDestroySwapchainKHR".into(),
        ];
        expected.sort();
        let mut asked_set = resolver.asked.clone();
        asked_set.sort();
        assert_eq!(
            asked_set, expected,
            "the asked-command set drifts from the table assignment"
        );
        assert_eq!(
            field_ptr!(table.create_swapchain_khr),
            sentinel(c"vkCreateSwapchainKHR"),
            "`vkCreateSwapchainKHR` did not land in `create_swapchain_khr`"
        );
        assert_eq!(
            field_ptr!(table.get_swapchain_images_khr),
            sentinel(c"vkGetSwapchainImagesKHR"),
            "`vkGetSwapchainImagesKHR` did not land in `get_swapchain_images_khr`"
        );
        assert_eq!(
            field_ptr!(table.acquire_next_image_khr),
            sentinel(c"vkAcquireNextImageKHR"),
            "`vkAcquireNextImageKHR` did not land in `acquire_next_image_khr`"
        );
        assert_eq!(
            field_ptr!(table.queue_present_khr),
            sentinel(c"vkQueuePresentKHR"),
            "`vkQueuePresentKHR` did not land in `queue_present_khr`"
        );
        assert_eq!(
            field_ptr!(table.destroy_swapchain_khr),
            sentinel(c"vkDestroySwapchainKHR"),
            "`vkDestroySwapchainKHR` did not land in `destroy_swapchain_khr`"
        );
    }

    /// WITNESS (the optional-capability law): the debug-utils table loads
    /// UNCONDITIONALLY — even with both entries missing — as the guarded
    /// trampolines (the field comparison proves a missing entry lands as
    /// the trampoline — never a null pointer, never a synthetic sentinel).
    /// REACH SEMANTICS: the trampolines are `extern "system"` — the
    /// language's panic-at-the-FFI-boundary law makes a reached trampoline
    /// an ABORT (a typed stop, ash's exact posture), never a null call and
    /// never UB; the call-site guards (validation_active / messenger !=
    /// null) make them unreachable by construction, which is why no test
    /// reaches one.
    #[test]
    fn the_debug_utils_table_loads_unconditionally_with_guarded_trampolines() {
        let mut resolver = RecordingResolver::denying(&[
            "vkCreateDebugUtilsMessengerEXT",
            "vkDestroyDebugUtilsMessengerEXT",
        ]);
        let table = DebugUtilsTable::load(&mut |name| resolver.resolve(name));
        let create_trampoline: types::PFN_vkCreateDebugUtilsMessengerEXT =
            missing_create_debug_utils_messenger_ext;
        let destroy_trampoline: types::PFN_vkDestroyDebugUtilsMessengerEXT =
            missing_destroy_debug_utils_messenger_ext;
        assert_eq!(
            field_ptr!(table.create_debug_utils_messenger_ext),
            field_ptr!(create_trampoline),
            "the missing create entry must land as the guarded trampoline"
        );
        assert_eq!(
            field_ptr!(table.destroy_debug_utils_messenger_ext),
            field_ptr!(destroy_trampoline),
            "the missing destroy entry must land as the guarded trampoline"
        );
    }

    /// WITNESS (the fail-closed law, design §3): a missing entry refuses
    /// entry_table construction with the typed refusal NAMING the command —
    /// never a null-deref path, never a silent skip.
    #[test]
    fn a_missing_entry_table_entry_refuses_construction_naming_the_command() {
        let mut resolver = RecordingResolver::denying(&["vkEnumerateInstanceExtensionProperties"]);
        let error = EntryTable::load(synthetic_gipa, &mut |name| resolver.resolve(name))
            .expect_err("a missing entry must refuse");
        let RendererError::Vulkan(message) = error else {
            panic!("the refusal is the typed Vulkan arm: {error:?}")
        };
        assert!(
            message.contains("vkEnumerateInstanceExtensionProperties"),
            "the refusal names the missing command: {message}"
        );
    }

    /// WITNESS (the fail-closed law, design §3): a missing entry refuses
    /// instance_table construction with the typed refusal NAMING the command —
    /// never a null-deref path, never a silent skip.
    #[test]
    fn a_missing_instance_table_entry_refuses_construction_naming_the_command() {
        let mut resolver = RecordingResolver::denying(&["vkCreateDevice"]);
        let error = InstanceTable::load(&mut |name| resolver.resolve(name))
            .expect_err("a missing entry must refuse");
        let RendererError::Vulkan(message) = error else {
            panic!("the refusal is the typed Vulkan arm: {error:?}")
        };
        assert!(
            message.contains("vkCreateDevice"),
            "the refusal names the missing command: {message}"
        );
    }

    /// WITNESS (the fail-closed law, design §3): a missing entry refuses
    /// device_table construction with the typed refusal NAMING the command —
    /// never a null-deref path, never a silent skip.
    #[test]
    fn a_missing_device_table_entry_refuses_construction_naming_the_command() {
        let mut resolver = RecordingResolver::denying(&["vkFreeMemory"]);
        let error = DeviceTable::load(&mut |name| resolver.resolve(name))
            .expect_err("a missing entry must refuse");
        let RendererError::Vulkan(message) = error else {
            panic!("the refusal is the typed Vulkan arm: {error:?}")
        };
        assert!(
            message.contains("vkFreeMemory"),
            "the refusal names the missing command: {message}"
        );
    }

    /// WITNESS (the fail-closed law, design §3): a missing entry refuses
    /// surface_table construction with the typed refusal NAMING the command —
    /// never a null-deref path, never a silent skip.
    #[test]
    fn a_missing_surface_table_entry_refuses_construction_naming_the_command() {
        let mut resolver = RecordingResolver::denying(&["vkDestroySurfaceKHR"]);
        let error = SurfaceTable::load(&mut |name| resolver.resolve(name))
            .expect_err("a missing entry must refuse");
        let RendererError::Vulkan(message) = error else {
            panic!("the refusal is the typed Vulkan arm: {error:?}")
        };
        assert!(
            message.contains("vkDestroySurfaceKHR"),
            "the refusal names the missing command: {message}"
        );
    }

    /// WITNESS (the fail-closed law, design §3): a missing entry refuses
    /// swapchain_table construction with the typed refusal NAMING the command —
    /// never a null-deref path, never a silent skip.
    #[test]
    fn a_missing_swapchain_table_entry_refuses_construction_naming_the_command() {
        let mut resolver = RecordingResolver::denying(&["vkCreateSwapchainKHR"]);
        let error = SwapchainTable::load(&mut |name| resolver.resolve(name))
            .expect_err("a missing entry must refuse");
        let RendererError::Vulkan(message) = error else {
            panic!("the refusal is the typed Vulkan arm: {error:?}")
        };
        assert!(
            message.contains("vkCreateSwapchainKHR"),
            "the refusal names the missing command: {message}"
        );
    }
}
