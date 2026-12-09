//! The PFN signature probes — the compile-time tooth for the class the
//! size/align battery cannot see (any two fn pointers are pointer-sized;
//! param count, duplication, order, and return type are INVISIBLE to
//! layout checks). Every probe's shape is derived FROM THE REGISTRY
//! (vk.xml v1.3.281, the pinned tag) by gen-signatures.py — independent
//! of the transcription — and assigned to the transcription's PFN alias:
//! a wrong signature anywhere is a compile error. Regenerate with
//! ~/.local/state/opencode/wave-e5-evidence/l2a-tools/../gen-signatures.py
//! (fail-closed on unmapped types); a diff between regenerated and landed
//! probes is a review finding. The unreachable!() bodies are never
//! called — only type-checked.

#![allow(non_snake_case)]
// The registry's own C parameter identifiers (camelCase: pCreateInfo,
// pAllocator…) are kept verbatim — the provenance discipline types.rs
// applies to the PFN_* names (its `non_camel_case_types` allow); the
// probes are generated, and diffing them against the registry is the
// review discipline.

use super::types::*;

/// vkCreateInstance — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_instance(
    _pCreateInfo: *const InstanceCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pInstance: *mut Instance,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateInstance = expected_create_instance;
    let _ = probe;
};
/// vkDestroyInstance — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_instance(
    _instance: Instance,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyInstance = expected_destroy_instance;
    let _ = probe;
};
/// vkEnumeratePhysicalDevices — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_enumerate_physical_devices(
    _instance: Instance,
    _pPhysicalDeviceCount: *mut u32,
    _pPhysicalDevices: *mut PhysicalDevice,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkEnumeratePhysicalDevices = expected_enumerate_physical_devices;
    let _ = probe;
};
/// vkGetDeviceProcAddr — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_device_proc_addr(
    _device: Device,
    _pName: *const core::ffi::c_char,
) -> PFN_vkVoidFunction {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetDeviceProcAddr = expected_get_device_proc_addr;
    let _ = probe;
};
/// vkGetInstanceProcAddr — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_instance_proc_addr(
    _instance: Instance,
    _pName: *const core::ffi::c_char,
) -> PFN_vkVoidFunction {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetInstanceProcAddr = expected_get_instance_proc_addr;
    let _ = probe;
};
/// vkGetPhysicalDeviceProperties — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_physical_device_properties(
    _physicalDevice: PhysicalDevice,
    _pProperties: *mut PhysicalDeviceProperties,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetPhysicalDeviceProperties = expected_get_physical_device_properties;
    let _ = probe;
};
/// vkGetPhysicalDeviceQueueFamilyProperties — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_physical_device_queue_family_properties(
    _physicalDevice: PhysicalDevice,
    _pQueueFamilyPropertyCount: *mut u32,
    _pQueueFamilyProperties: *mut QueueFamilyProperties,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetPhysicalDeviceQueueFamilyProperties =
        expected_get_physical_device_queue_family_properties;
    let _ = probe;
};
/// vkGetPhysicalDeviceMemoryProperties — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_physical_device_memory_properties(
    _physicalDevice: PhysicalDevice,
    _pMemoryProperties: *mut PhysicalDeviceMemoryProperties,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetPhysicalDeviceMemoryProperties =
        expected_get_physical_device_memory_properties;
    let _ = probe;
};
/// vkGetPhysicalDeviceFormatProperties — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_physical_device_format_properties(
    _physicalDevice: PhysicalDevice,
    _format: Format,
    _pFormatProperties: *mut FormatProperties,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetPhysicalDeviceFormatProperties =
        expected_get_physical_device_format_properties;
    let _ = probe;
};
/// vkGetPhysicalDeviceImageFormatProperties — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_physical_device_image_format_properties(
    _physicalDevice: PhysicalDevice,
    _format: Format,
    _type: ImageType,
    _tiling: ImageTiling,
    _usage: ImageUsageFlags,
    _flags: ImageCreateFlags,
    _pImageFormatProperties: *mut ImageFormatProperties,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetPhysicalDeviceImageFormatProperties =
        expected_get_physical_device_image_format_properties;
    let _ = probe;
};
/// vkCreateDevice — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_device(
    _physicalDevice: PhysicalDevice,
    _pCreateInfo: *const DeviceCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pDevice: *mut Device,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateDevice = expected_create_device;
    let _ = probe;
};
/// vkDestroyDevice — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_device(
    _device: Device,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyDevice = expected_destroy_device;
    let _ = probe;
};
/// vkEnumerateInstanceExtensionProperties — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_enumerate_instance_extension_properties(
    _pLayerName: *const core::ffi::c_char,
    _pPropertyCount: *mut u32,
    _pProperties: *mut ExtensionProperties,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkEnumerateInstanceExtensionProperties =
        expected_enumerate_instance_extension_properties;
    let _ = probe;
};
/// vkEnumerateDeviceExtensionProperties — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_enumerate_device_extension_properties(
    _physicalDevice: PhysicalDevice,
    _pLayerName: *const core::ffi::c_char,
    _pPropertyCount: *mut u32,
    _pProperties: *mut ExtensionProperties,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkEnumerateDeviceExtensionProperties =
        expected_enumerate_device_extension_properties;
    let _ = probe;
};
/// vkGetDeviceQueue — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_device_queue(
    _device: Device,
    _queueFamilyIndex: u32,
    _queueIndex: u32,
    _pQueue: *mut Queue,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetDeviceQueue = expected_get_device_queue;
    let _ = probe;
};
/// vkQueueSubmit — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_queue_submit(
    _queue: Queue,
    _submitCount: u32,
    _pSubmits: *const SubmitInfo,
    _fence: Fence,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkQueueSubmit = expected_queue_submit;
    let _ = probe;
};
/// vkDeviceWaitIdle — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_device_wait_idle(_device: Device) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDeviceWaitIdle = expected_device_wait_idle;
    let _ = probe;
};
/// vkAllocateMemory — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_allocate_memory(
    _device: Device,
    _pAllocateInfo: *const MemoryAllocateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pMemory: *mut DeviceMemory,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkAllocateMemory = expected_allocate_memory;
    let _ = probe;
};
/// vkFreeMemory — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_free_memory(
    _device: Device,
    _memory: DeviceMemory,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkFreeMemory = expected_free_memory;
    let _ = probe;
};
/// vkMapMemory — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_map_memory(
    _device: Device,
    _memory: DeviceMemory,
    _offset: DeviceSize,
    _size: DeviceSize,
    _flags: MemoryMapFlags,
    _ppData: *mut *mut core::ffi::c_void,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkMapMemory = expected_map_memory;
    let _ = probe;
};
/// vkUnmapMemory — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_unmap_memory(_device: Device, _memory: DeviceMemory) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkUnmapMemory = expected_unmap_memory;
    let _ = probe;
};
/// vkGetBufferMemoryRequirements — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_buffer_memory_requirements(
    _device: Device,
    _buffer: Buffer,
    _pMemoryRequirements: *mut MemoryRequirements,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetBufferMemoryRequirements = expected_get_buffer_memory_requirements;
    let _ = probe;
};
/// vkBindBufferMemory — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_bind_buffer_memory(
    _device: Device,
    _buffer: Buffer,
    _memory: DeviceMemory,
    _memoryOffset: DeviceSize,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkBindBufferMemory = expected_bind_buffer_memory;
    let _ = probe;
};
/// vkGetImageMemoryRequirements — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_image_memory_requirements(
    _device: Device,
    _image: Image,
    _pMemoryRequirements: *mut MemoryRequirements,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetImageMemoryRequirements = expected_get_image_memory_requirements;
    let _ = probe;
};
/// vkBindImageMemory — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_bind_image_memory(
    _device: Device,
    _image: Image,
    _memory: DeviceMemory,
    _memoryOffset: DeviceSize,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkBindImageMemory = expected_bind_image_memory;
    let _ = probe;
};
/// vkCreateFence — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_fence(
    _device: Device,
    _pCreateInfo: *const FenceCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pFence: *mut Fence,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateFence = expected_create_fence;
    let _ = probe;
};
/// vkDestroyFence — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_fence(
    _device: Device,
    _fence: Fence,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyFence = expected_destroy_fence;
    let _ = probe;
};
/// vkResetFences — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_reset_fences(
    _device: Device,
    _fenceCount: u32,
    _pFences: *const Fence,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkResetFences = expected_reset_fences;
    let _ = probe;
};
/// vkGetFenceStatus — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_fence_status(_device: Device, _fence: Fence) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetFenceStatus = expected_get_fence_status;
    let _ = probe;
};
/// vkWaitForFences — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_wait_for_fences(
    _device: Device,
    _fenceCount: u32,
    _pFences: *const Fence,
    _waitAll: Bool32,
    _timeout: u64,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkWaitForFences = expected_wait_for_fences;
    let _ = probe;
};
/// vkCreateSemaphore — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_semaphore(
    _device: Device,
    _pCreateInfo: *const SemaphoreCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pSemaphore: *mut Semaphore,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateSemaphore = expected_create_semaphore;
    let _ = probe;
};
/// vkDestroySemaphore — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_semaphore(
    _device: Device,
    _semaphore: Semaphore,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroySemaphore = expected_destroy_semaphore;
    let _ = probe;
};
/// vkCreateQueryPool — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_query_pool(
    _device: Device,
    _pCreateInfo: *const QueryPoolCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pQueryPool: *mut QueryPool,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateQueryPool = expected_create_query_pool;
    let _ = probe;
};
/// vkDestroyQueryPool — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_query_pool(
    _device: Device,
    _queryPool: QueryPool,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyQueryPool = expected_destroy_query_pool;
    let _ = probe;
};
/// vkGetQueryPoolResults — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_query_pool_results(
    _device: Device,
    _queryPool: QueryPool,
    _firstQuery: u32,
    _queryCount: u32,
    _dataSize: usize,
    _pData: *mut core::ffi::c_void,
    _stride: DeviceSize,
    _flags: QueryResultFlags,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetQueryPoolResults = expected_get_query_pool_results;
    let _ = probe;
};
/// vkCreateBuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_buffer(
    _device: Device,
    _pCreateInfo: *const BufferCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pBuffer: *mut Buffer,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateBuffer = expected_create_buffer;
    let _ = probe;
};
/// vkDestroyBuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_buffer(
    _device: Device,
    _buffer: Buffer,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyBuffer = expected_destroy_buffer;
    let _ = probe;
};
/// vkCreateImage — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_image(
    _device: Device,
    _pCreateInfo: *const ImageCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pImage: *mut Image,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateImage = expected_create_image;
    let _ = probe;
};
/// vkDestroyImage — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_image(
    _device: Device,
    _image: Image,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyImage = expected_destroy_image;
    let _ = probe;
};
/// vkCreateImageView — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_image_view(
    _device: Device,
    _pCreateInfo: *const ImageViewCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pView: *mut ImageView,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateImageView = expected_create_image_view;
    let _ = probe;
};
/// vkDestroyImageView — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_image_view(
    _device: Device,
    _imageView: ImageView,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyImageView = expected_destroy_image_view;
    let _ = probe;
};
/// vkCreateShaderModule — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_shader_module(
    _device: Device,
    _pCreateInfo: *const ShaderModuleCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pShaderModule: *mut ShaderModule,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateShaderModule = expected_create_shader_module;
    let _ = probe;
};
/// vkDestroyShaderModule — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_shader_module(
    _device: Device,
    _shaderModule: ShaderModule,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyShaderModule = expected_destroy_shader_module;
    let _ = probe;
};
/// vkCreatePipelineCache — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_pipeline_cache(
    _device: Device,
    _pCreateInfo: *const PipelineCacheCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pPipelineCache: *mut PipelineCache,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreatePipelineCache = expected_create_pipeline_cache;
    let _ = probe;
};
/// vkDestroyPipelineCache — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_pipeline_cache(
    _device: Device,
    _pipelineCache: PipelineCache,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyPipelineCache = expected_destroy_pipeline_cache;
    let _ = probe;
};
/// vkCreateGraphicsPipelines — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_graphics_pipelines(
    _device: Device,
    _pipelineCache: PipelineCache,
    _createInfoCount: u32,
    _pCreateInfos: *const GraphicsPipelineCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pPipelines: *mut Pipeline,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateGraphicsPipelines = expected_create_graphics_pipelines;
    let _ = probe;
};
/// vkDestroyPipeline — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_pipeline(
    _device: Device,
    _pipeline: Pipeline,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyPipeline = expected_destroy_pipeline;
    let _ = probe;
};
/// vkCreatePipelineLayout — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_pipeline_layout(
    _device: Device,
    _pCreateInfo: *const PipelineLayoutCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pPipelineLayout: *mut PipelineLayout,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreatePipelineLayout = expected_create_pipeline_layout;
    let _ = probe;
};
/// vkDestroyPipelineLayout — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_pipeline_layout(
    _device: Device,
    _pipelineLayout: PipelineLayout,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyPipelineLayout = expected_destroy_pipeline_layout;
    let _ = probe;
};
/// vkCreateSampler — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_sampler(
    _device: Device,
    _pCreateInfo: *const SamplerCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pSampler: *mut Sampler,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateSampler = expected_create_sampler;
    let _ = probe;
};
/// vkDestroySampler — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_sampler(
    _device: Device,
    _sampler: Sampler,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroySampler = expected_destroy_sampler;
    let _ = probe;
};
/// vkCreateDescriptorSetLayout — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_descriptor_set_layout(
    _device: Device,
    _pCreateInfo: *const DescriptorSetLayoutCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pSetLayout: *mut DescriptorSetLayout,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateDescriptorSetLayout = expected_create_descriptor_set_layout;
    let _ = probe;
};
/// vkDestroyDescriptorSetLayout — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_descriptor_set_layout(
    _device: Device,
    _descriptorSetLayout: DescriptorSetLayout,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyDescriptorSetLayout = expected_destroy_descriptor_set_layout;
    let _ = probe;
};
/// vkCreateDescriptorPool — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_descriptor_pool(
    _device: Device,
    _pCreateInfo: *const DescriptorPoolCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pDescriptorPool: *mut DescriptorPool,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateDescriptorPool = expected_create_descriptor_pool;
    let _ = probe;
};
/// vkDestroyDescriptorPool — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_descriptor_pool(
    _device: Device,
    _descriptorPool: DescriptorPool,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyDescriptorPool = expected_destroy_descriptor_pool;
    let _ = probe;
};
/// vkAllocateDescriptorSets — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_allocate_descriptor_sets(
    _device: Device,
    _pAllocateInfo: *const DescriptorSetAllocateInfo,
    _pDescriptorSets: *mut DescriptorSet,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkAllocateDescriptorSets = expected_allocate_descriptor_sets;
    let _ = probe;
};
/// vkUpdateDescriptorSets — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_update_descriptor_sets(
    _device: Device,
    _descriptorWriteCount: u32,
    _pDescriptorWrites: *const WriteDescriptorSet,
    _descriptorCopyCount: u32,
    _pDescriptorCopies: *const CopyDescriptorSet,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkUpdateDescriptorSets = expected_update_descriptor_sets;
    let _ = probe;
};
/// vkCreateFramebuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_framebuffer(
    _device: Device,
    _pCreateInfo: *const FramebufferCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pFramebuffer: *mut Framebuffer,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateFramebuffer = expected_create_framebuffer;
    let _ = probe;
};
/// vkDestroyFramebuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_framebuffer(
    _device: Device,
    _framebuffer: Framebuffer,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyFramebuffer = expected_destroy_framebuffer;
    let _ = probe;
};
/// vkCreateRenderPass — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_render_pass(
    _device: Device,
    _pCreateInfo: *const RenderPassCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pRenderPass: *mut RenderPass,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateRenderPass = expected_create_render_pass;
    let _ = probe;
};
/// vkDestroyRenderPass — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_render_pass(
    _device: Device,
    _renderPass: RenderPass,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyRenderPass = expected_destroy_render_pass;
    let _ = probe;
};
/// vkCreateCommandPool — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_command_pool(
    _device: Device,
    _pCreateInfo: *const CommandPoolCreateInfo,
    _pAllocator: *const AllocationCallbacks,
    _pCommandPool: *mut CommandPool,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateCommandPool = expected_create_command_pool;
    let _ = probe;
};
/// vkDestroyCommandPool — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_command_pool(
    _device: Device,
    _commandPool: CommandPool,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyCommandPool = expected_destroy_command_pool;
    let _ = probe;
};
/// vkAllocateCommandBuffers — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_allocate_command_buffers(
    _device: Device,
    _pAllocateInfo: *const CommandBufferAllocateInfo,
    _pCommandBuffers: *mut CommandBuffer,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkAllocateCommandBuffers = expected_allocate_command_buffers;
    let _ = probe;
};
/// vkFreeCommandBuffers — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_free_command_buffers(
    _device: Device,
    _commandPool: CommandPool,
    _commandBufferCount: u32,
    _pCommandBuffers: *const CommandBuffer,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkFreeCommandBuffers = expected_free_command_buffers;
    let _ = probe;
};
/// vkBeginCommandBuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_begin_command_buffer(
    _commandBuffer: CommandBuffer,
    _pBeginInfo: *const CommandBufferBeginInfo,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkBeginCommandBuffer = expected_begin_command_buffer;
    let _ = probe;
};
/// vkEndCommandBuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_end_command_buffer(_commandBuffer: CommandBuffer) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkEndCommandBuffer = expected_end_command_buffer;
    let _ = probe;
};
/// vkResetCommandBuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_reset_command_buffer(
    _commandBuffer: CommandBuffer,
    _flags: CommandBufferResetFlags,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkResetCommandBuffer = expected_reset_command_buffer;
    let _ = probe;
};
/// vkCmdBindPipeline — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_bind_pipeline(
    _commandBuffer: CommandBuffer,
    _pipelineBindPoint: PipelineBindPoint,
    _pipeline: Pipeline,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdBindPipeline = expected_cmd_bind_pipeline;
    let _ = probe;
};
/// vkCmdSetViewport — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_set_viewport(
    _commandBuffer: CommandBuffer,
    _firstViewport: u32,
    _viewportCount: u32,
    _pViewports: *const Viewport,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdSetViewport = expected_cmd_set_viewport;
    let _ = probe;
};
/// vkCmdSetScissor — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_set_scissor(
    _commandBuffer: CommandBuffer,
    _firstScissor: u32,
    _scissorCount: u32,
    _pScissors: *const Rect2D,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdSetScissor = expected_cmd_set_scissor;
    let _ = probe;
};
/// vkCmdBindDescriptorSets — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_bind_descriptor_sets(
    _commandBuffer: CommandBuffer,
    _pipelineBindPoint: PipelineBindPoint,
    _layout: PipelineLayout,
    _firstSet: u32,
    _descriptorSetCount: u32,
    _pDescriptorSets: *const DescriptorSet,
    _dynamicOffsetCount: u32,
    _pDynamicOffsets: *const u32,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdBindDescriptorSets = expected_cmd_bind_descriptor_sets;
    let _ = probe;
};
/// vkCmdBindIndexBuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_bind_index_buffer(
    _commandBuffer: CommandBuffer,
    _buffer: Buffer,
    _offset: DeviceSize,
    _indexType: IndexType,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdBindIndexBuffer = expected_cmd_bind_index_buffer;
    let _ = probe;
};
/// vkCmdBindVertexBuffers — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_bind_vertex_buffers(
    _commandBuffer: CommandBuffer,
    _firstBinding: u32,
    _bindingCount: u32,
    _pBuffers: *const Buffer,
    _pOffsets: *const DeviceSize,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdBindVertexBuffers = expected_cmd_bind_vertex_buffers;
    let _ = probe;
};
/// vkCmdDraw — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_draw(
    _commandBuffer: CommandBuffer,
    _vertexCount: u32,
    _instanceCount: u32,
    _firstVertex: u32,
    _firstInstance: u32,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdDraw = expected_cmd_draw;
    let _ = probe;
};
/// vkCmdDrawIndexed — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_draw_indexed(
    _commandBuffer: CommandBuffer,
    _indexCount: u32,
    _instanceCount: u32,
    _firstIndex: u32,
    _vertexOffset: i32,
    _firstInstance: u32,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdDrawIndexed = expected_cmd_draw_indexed;
    let _ = probe;
};
/// vkCmdDrawIndirect — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_draw_indirect(
    _commandBuffer: CommandBuffer,
    _buffer: Buffer,
    _offset: DeviceSize,
    _drawCount: u32,
    _stride: u32,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdDrawIndirect = expected_cmd_draw_indirect;
    let _ = probe;
};
/// vkCmdCopyBuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_copy_buffer(
    _commandBuffer: CommandBuffer,
    _srcBuffer: Buffer,
    _dstBuffer: Buffer,
    _regionCount: u32,
    _pRegions: *const BufferCopy,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdCopyBuffer = expected_cmd_copy_buffer;
    let _ = probe;
};
/// vkCmdCopyBufferToImage — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_copy_buffer_to_image(
    _commandBuffer: CommandBuffer,
    _srcBuffer: Buffer,
    _dstImage: Image,
    _dstImageLayout: ImageLayout,
    _regionCount: u32,
    _pRegions: *const BufferImageCopy,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdCopyBufferToImage = expected_cmd_copy_buffer_to_image;
    let _ = probe;
};
/// vkCmdCopyImageToBuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_copy_image_to_buffer(
    _commandBuffer: CommandBuffer,
    _srcImage: Image,
    _srcImageLayout: ImageLayout,
    _dstBuffer: Buffer,
    _regionCount: u32,
    _pRegions: *const BufferImageCopy,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdCopyImageToBuffer = expected_cmd_copy_image_to_buffer;
    let _ = probe;
};
/// vkCmdUpdateBuffer — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_update_buffer(
    _commandBuffer: CommandBuffer,
    _dstBuffer: Buffer,
    _dstOffset: DeviceSize,
    _dataSize: DeviceSize,
    _pData: *const core::ffi::c_void,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdUpdateBuffer = expected_cmd_update_buffer;
    let _ = probe;
};
/// vkCmdPipelineBarrier — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_pipeline_barrier(
    _commandBuffer: CommandBuffer,
    _srcStageMask: PipelineStageFlags,
    _dstStageMask: PipelineStageFlags,
    _dependencyFlags: DependencyFlags,
    _memoryBarrierCount: u32,
    _pMemoryBarriers: *const MemoryBarrier,
    _bufferMemoryBarrierCount: u32,
    _pBufferMemoryBarriers: *const BufferMemoryBarrier,
    _imageMemoryBarrierCount: u32,
    _pImageMemoryBarriers: *const ImageMemoryBarrier,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdPipelineBarrier = expected_cmd_pipeline_barrier;
    let _ = probe;
};
/// vkCmdResetQueryPool — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_reset_query_pool(
    _commandBuffer: CommandBuffer,
    _queryPool: QueryPool,
    _firstQuery: u32,
    _queryCount: u32,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdResetQueryPool = expected_cmd_reset_query_pool;
    let _ = probe;
};
/// vkCmdWriteTimestamp — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_write_timestamp(
    _commandBuffer: CommandBuffer,
    _pipelineStage: PipelineStageFlags,
    _queryPool: QueryPool,
    _query: u32,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdWriteTimestamp = expected_cmd_write_timestamp;
    let _ = probe;
};
/// vkCmdPushConstants — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_push_constants(
    _commandBuffer: CommandBuffer,
    _layout: PipelineLayout,
    _stageFlags: ShaderStageFlags,
    _offset: u32,
    _size: u32,
    _pValues: *const core::ffi::c_void,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdPushConstants = expected_cmd_push_constants;
    let _ = probe;
};
/// vkCmdBeginRenderPass — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_begin_render_pass(
    _commandBuffer: CommandBuffer,
    _pRenderPassBegin: *const RenderPassBeginInfo,
    _contents: SubpassContents,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdBeginRenderPass = expected_cmd_begin_render_pass;
    let _ = probe;
};
/// vkCmdEndRenderPass — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_cmd_end_render_pass(_commandBuffer: CommandBuffer) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCmdEndRenderPass = expected_cmd_end_render_pass;
    let _ = probe;
};
/// vkDestroySurfaceKHR — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_surface_k_h_r(
    _instance: Instance,
    _surface: SurfaceKHR,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroySurfaceKHR = expected_destroy_surface_k_h_r;
    let _ = probe;
};
/// vkGetPhysicalDeviceSurfaceSupportKHR — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_physical_device_surface_support_k_h_r(
    _physicalDevice: PhysicalDevice,
    _queueFamilyIndex: u32,
    _surface: SurfaceKHR,
    _pSupported: *mut Bool32,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetPhysicalDeviceSurfaceSupportKHR =
        expected_get_physical_device_surface_support_k_h_r;
    let _ = probe;
};
/// vkGetPhysicalDeviceSurfaceCapabilitiesKHR — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_physical_device_surface_capabilities_k_h_r(
    _physicalDevice: PhysicalDevice,
    _surface: SurfaceKHR,
    _pSurfaceCapabilities: *mut SurfaceCapabilitiesKHR,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR =
        expected_get_physical_device_surface_capabilities_k_h_r;
    let _ = probe;
};
/// vkGetPhysicalDeviceSurfaceFormatsKHR — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_physical_device_surface_formats_k_h_r(
    _physicalDevice: PhysicalDevice,
    _surface: SurfaceKHR,
    _pSurfaceFormatCount: *mut u32,
    _pSurfaceFormats: *mut SurfaceFormatKHR,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetPhysicalDeviceSurfaceFormatsKHR =
        expected_get_physical_device_surface_formats_k_h_r;
    let _ = probe;
};
/// vkGetPhysicalDeviceSurfacePresentModesKHR — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_physical_device_surface_present_modes_k_h_r(
    _physicalDevice: PhysicalDevice,
    _surface: SurfaceKHR,
    _pPresentModeCount: *mut u32,
    _pPresentModes: *mut PresentModeKHR,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetPhysicalDeviceSurfacePresentModesKHR =
        expected_get_physical_device_surface_present_modes_k_h_r;
    let _ = probe;
};
/// vkCreateSwapchainKHR — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_swapchain_k_h_r(
    _device: Device,
    _pCreateInfo: *const SwapchainCreateInfoKHR,
    _pAllocator: *const AllocationCallbacks,
    _pSwapchain: *mut SwapchainKHR,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateSwapchainKHR = expected_create_swapchain_k_h_r;
    let _ = probe;
};
/// vkDestroySwapchainKHR — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_swapchain_k_h_r(
    _device: Device,
    _swapchain: SwapchainKHR,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroySwapchainKHR = expected_destroy_swapchain_k_h_r;
    let _ = probe;
};
/// vkGetSwapchainImagesKHR — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_get_swapchain_images_k_h_r(
    _device: Device,
    _swapchain: SwapchainKHR,
    _pSwapchainImageCount: *mut u32,
    _pSwapchainImages: *mut Image,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkGetSwapchainImagesKHR = expected_get_swapchain_images_k_h_r;
    let _ = probe;
};
/// vkAcquireNextImageKHR — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_acquire_next_image_k_h_r(
    _device: Device,
    _swapchain: SwapchainKHR,
    _timeout: u64,
    _semaphore: Semaphore,
    _fence: Fence,
    _pImageIndex: *mut u32,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkAcquireNextImageKHR = expected_acquire_next_image_k_h_r;
    let _ = probe;
};
/// vkQueuePresentKHR — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_queue_present_k_h_r(
    _queue: Queue,
    _pPresentInfo: *const PresentInfoKHR,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkQueuePresentKHR = expected_queue_present_k_h_r;
    let _ = probe;
};
/// vkCreateDebugUtilsMessengerEXT — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_create_debug_utils_messenger_e_x_t(
    _instance: Instance,
    _pCreateInfo: *const DebugUtilsMessengerCreateInfoEXT,
    _pAllocator: *const AllocationCallbacks,
    _pMessenger: *mut DebugUtilsMessengerEXT,
) -> Result {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkCreateDebugUtilsMessengerEXT = expected_create_debug_utils_messenger_e_x_t;
    let _ = probe;
};
/// vkDestroyDebugUtilsMessengerEXT — the registry's own signature (vk.xml v1.3.281), independently derived.
unsafe extern "system" fn expected_destroy_debug_utils_messenger_e_x_t(
    _instance: Instance,
    _messenger: DebugUtilsMessengerEXT,
    _pAllocator: *const AllocationCallbacks,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDestroyDebugUtilsMessengerEXT = expected_destroy_debug_utils_messenger_e_x_t;
    let _ = probe;
};
/// PFN_vkInternalAllocationNotification — the registry's own funcpointer signature (vk.xml v1.3.281), independently derived (the host-callback probes the command set does not cover).
unsafe extern "system" fn expected_vk_internal_allocation_notification(
    _a: *mut core::ffi::c_void,
    _b: usize,
    _c: InternalAllocationType,
    _d: SystemAllocationScope,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkInternalAllocationNotification =
        Some(expected_vk_internal_allocation_notification);
    let _ = probe;
};
/// PFN_vkInternalFreeNotification — the registry's own funcpointer signature (vk.xml v1.3.281), independently derived (the host-callback probes the command set does not cover).
unsafe extern "system" fn expected_vk_internal_free_notification(
    _a: *mut core::ffi::c_void,
    _b: usize,
    _c: InternalAllocationType,
    _d: SystemAllocationScope,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkInternalFreeNotification = Some(expected_vk_internal_free_notification);
    let _ = probe;
};
/// PFN_vkReallocationFunction — the registry's own funcpointer signature (vk.xml v1.3.281), independently derived (the host-callback probes the command set does not cover).
unsafe extern "system" fn expected_vk_reallocation_function(
    _a: *mut core::ffi::c_void,
    _b: *mut core::ffi::c_void,
    _c: usize,
    _d: usize,
    _e: SystemAllocationScope,
) -> *mut core::ffi::c_void {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkReallocationFunction = Some(expected_vk_reallocation_function);
    let _ = probe;
};
/// PFN_vkAllocationFunction — the registry's own funcpointer signature (vk.xml v1.3.281), independently derived (the host-callback probes the command set does not cover).
unsafe extern "system" fn expected_vk_allocation_function(
    _a: *mut core::ffi::c_void,
    _b: usize,
    _c: usize,
    _d: SystemAllocationScope,
) -> *mut core::ffi::c_void {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkAllocationFunction = Some(expected_vk_allocation_function);
    let _ = probe;
};
/// PFN_vkFreeFunction — the registry's own funcpointer signature (vk.xml v1.3.281), independently derived (the host-callback probes the command set does not cover).
unsafe extern "system" fn expected_vk_free_function(
    _a: *mut core::ffi::c_void,
    _b: *mut core::ffi::c_void,
) -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkFreeFunction = Some(expected_vk_free_function);
    let _ = probe;
};
/// PFN_vkVoidFunction — the registry's own funcpointer signature (vk.xml v1.3.281), independently derived (the host-callback probes the command set does not cover).
unsafe extern "system" fn expected_vk_void_function() -> () {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkVoidFunction = Some(expected_vk_void_function);
    let _ = probe;
};
/// PFN_vkDebugUtilsMessengerCallbackEXT — the registry's own funcpointer signature (vk.xml v1.3.281), independently derived (the host-callback probes the command set does not cover).
unsafe extern "system" fn expected_vk_debug_utils_messenger_callback_e_x_t(
    _a: DebugUtilsMessageSeverityFlagsEXT,
    _b: DebugUtilsMessageTypeFlagsEXT,
    _c: *const DebugUtilsMessengerCallbackDataEXT,
    _d: *mut core::ffi::c_void,
) -> Bool32 {
    unreachable!()
}
const _: () = {
    let probe: PFN_vkDebugUtilsMessengerCallbackEXT =
        Some(expected_vk_debug_utils_messenger_callback_e_x_t);
    let _ = probe;
};
