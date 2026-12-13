//! The ABI parity battery — design §10's RED-first tooth at the new
//! seam: every transcribed type's size and alignment must equal BOTH the
//! pinned registry-derived constant AND ash's layout (design §4's
//! byte-identity law — the cross-check's one structural use).
//!
//! The pinned numbers are derived independently from the vk.xml v1.3.281
//! member layout (C ABI rules: exact registry member order, natural
//! member alignment, tail padding to the max member alignment, pointer
//! width 8 — the x86_64/aarch64 assumption recorded in types.rs). The
//! full derivation table lives at
//! `~/.local/state/opencode/wave-e5-evidence/l2a-pinned-layout.tsv`
//! (generated mechanically from the registry by the phase's enumeration
//! tooling; the method is documented in `l2a-report.md`).
//!
//! A mismatch in ANY assertion is transcription drift (or a
//! registry/ash disagreement — a stop-and-record finding per the
//! design), never something to relax.

use super::types;
use ash::vk;
use ash::vk::Handle;

/// Asserts OUR layout, ASH's layout, and the registry-derived pinned
/// constant agree on size and alignment for one type.
fn size_align_parity<T: Sized, Ash: Sized>(pinned_size: usize, pinned_align: usize) {
    let mine_s = core::mem::size_of::<T>();
    let ash_s = core::mem::size_of::<Ash>();
    assert_eq!(
        mine_s,
        pinned_size,
        "our {} size {mine_s} != pinned {pinned_size}",
        core::any::type_name::<T>()
    );
    assert_eq!(
        ash_s,
        pinned_size,
        "ash {} size {ash_s} != pinned {pinned_size}",
        core::any::type_name::<Ash>()
    );
    let mine_a = core::mem::align_of::<T>();
    let ash_a = core::mem::align_of::<Ash>();
    assert_eq!(
        mine_a,
        pinned_align,
        "our {} align {mine_a} != pinned {pinned_align}",
        core::any::type_name::<T>()
    );
    assert_eq!(
        ash_a,
        pinned_align,
        "ash {} align {ash_a} != pinned {pinned_align}",
        core::any::type_name::<Ash>()
    );
}

#[test]
fn layout_parity_typedefs() {
    size_align_parity::<types::Bool32, vk::Bool32>(4, 4);
    size_align_parity::<types::DeviceSize, vk::DeviceSize>(8, 8);
    size_align_parity::<types::SampleMask, vk::SampleMask>(4, 4);
}

#[test]
fn layout_parity_handles() {
    size_align_parity::<types::Instance, vk::Instance>(8, 8);
    size_align_parity::<types::PhysicalDevice, vk::PhysicalDevice>(8, 8);
    size_align_parity::<types::Device, vk::Device>(8, 8);
    size_align_parity::<types::Queue, vk::Queue>(8, 8);
    size_align_parity::<types::CommandBuffer, vk::CommandBuffer>(8, 8);
    size_align_parity::<types::DeviceMemory, vk::DeviceMemory>(8, 8);
    size_align_parity::<types::CommandPool, vk::CommandPool>(8, 8);
    size_align_parity::<types::Buffer, vk::Buffer>(8, 8);
    size_align_parity::<types::BufferView, vk::BufferView>(8, 8);
    size_align_parity::<types::Image, vk::Image>(8, 8);
    size_align_parity::<types::ImageView, vk::ImageView>(8, 8);
    size_align_parity::<types::ShaderModule, vk::ShaderModule>(8, 8);
    size_align_parity::<types::Pipeline, vk::Pipeline>(8, 8);
    size_align_parity::<types::PipelineLayout, vk::PipelineLayout>(8, 8);
    size_align_parity::<types::Sampler, vk::Sampler>(8, 8);
    size_align_parity::<types::DescriptorSet, vk::DescriptorSet>(8, 8);
    size_align_parity::<types::DescriptorSetLayout, vk::DescriptorSetLayout>(8, 8);
    size_align_parity::<types::DescriptorPool, vk::DescriptorPool>(8, 8);
    size_align_parity::<types::Fence, vk::Fence>(8, 8);
    size_align_parity::<types::Semaphore, vk::Semaphore>(8, 8);
    size_align_parity::<types::QueryPool, vk::QueryPool>(8, 8);
    size_align_parity::<types::Framebuffer, vk::Framebuffer>(8, 8);
    size_align_parity::<types::RenderPass, vk::RenderPass>(8, 8);
    size_align_parity::<types::PipelineCache, vk::PipelineCache>(8, 8);
    size_align_parity::<types::SurfaceKHR, vk::SurfaceKHR>(8, 8);
    size_align_parity::<types::SwapchainKHR, vk::SwapchainKHR>(8, 8);
    size_align_parity::<types::DebugUtilsMessengerEXT, vk::DebugUtilsMessengerEXT>(8, 8);
}

#[test]
fn layout_parity_enums() {
    size_align_parity::<types::AttachmentLoadOp, vk::AttachmentLoadOp>(4, 4);
    size_align_parity::<types::AttachmentStoreOp, vk::AttachmentStoreOp>(4, 4);
    size_align_parity::<types::BlendFactor, vk::BlendFactor>(4, 4);
    size_align_parity::<types::BlendOp, vk::BlendOp>(4, 4);
    size_align_parity::<types::BorderColor, vk::BorderColor>(4, 4);
    size_align_parity::<types::ComponentSwizzle, vk::ComponentSwizzle>(4, 4);
    size_align_parity::<types::CommandBufferLevel, vk::CommandBufferLevel>(4, 4);
    size_align_parity::<types::CompareOp, vk::CompareOp>(4, 4);
    size_align_parity::<types::DescriptorType, vk::DescriptorType>(4, 4);
    size_align_parity::<types::DynamicState, vk::DynamicState>(4, 4);
    size_align_parity::<types::PolygonMode, vk::PolygonMode>(4, 4);
    size_align_parity::<types::Format, vk::Format>(4, 4);
    size_align_parity::<types::FrontFace, vk::FrontFace>(4, 4);
    size_align_parity::<types::ImageLayout, vk::ImageLayout>(4, 4);
    size_align_parity::<types::ImageTiling, vk::ImageTiling>(4, 4);
    size_align_parity::<types::ImageType, vk::ImageType>(4, 4);
    size_align_parity::<types::ImageViewType, vk::ImageViewType>(4, 4);
    size_align_parity::<types::SharingMode, vk::SharingMode>(4, 4);
    size_align_parity::<types::IndexType, vk::IndexType>(4, 4);
    size_align_parity::<types::LogicOp, vk::LogicOp>(4, 4);
    size_align_parity::<types::PhysicalDeviceType, vk::PhysicalDeviceType>(4, 4);
    size_align_parity::<types::PipelineBindPoint, vk::PipelineBindPoint>(4, 4);
    size_align_parity::<types::PrimitiveTopology, vk::PrimitiveTopology>(4, 4);
    size_align_parity::<types::QueryType, vk::QueryType>(4, 4);
    size_align_parity::<types::SubpassContents, vk::SubpassContents>(4, 4);
    size_align_parity::<types::Result, vk::Result>(4, 4);
    size_align_parity::<types::StencilOp, vk::StencilOp>(4, 4);
    size_align_parity::<types::StructureType, vk::StructureType>(4, 4);
    size_align_parity::<types::SystemAllocationScope, vk::SystemAllocationScope>(4, 4);
    size_align_parity::<types::InternalAllocationType, vk::InternalAllocationType>(4, 4);
    size_align_parity::<types::SamplerAddressMode, vk::SamplerAddressMode>(4, 4);
    size_align_parity::<types::Filter, vk::Filter>(4, 4);
    size_align_parity::<types::SamplerMipmapMode, vk::SamplerMipmapMode>(4, 4);
    size_align_parity::<types::VertexInputRate, vk::VertexInputRate>(4, 4);
    size_align_parity::<types::ObjectType, vk::ObjectType>(4, 4);
    size_align_parity::<types::ColorSpaceKHR, vk::ColorSpaceKHR>(4, 4);
    size_align_parity::<types::PresentModeKHR, vk::PresentModeKHR>(4, 4);
    size_align_parity::<types::ValidationFeatureEnableEXT, vk::ValidationFeatureEnableEXT>(4, 4);
    size_align_parity::<types::ValidationFeatureDisableEXT, vk::ValidationFeatureDisableEXT>(4, 4);
}

#[test]
fn layout_parity_bitmasks() {
    size_align_parity::<types::FramebufferCreateFlags, vk::FramebufferCreateFlags>(4, 4);
    size_align_parity::<types::QueryPoolCreateFlags, vk::QueryPoolCreateFlags>(4, 4);
    size_align_parity::<types::RenderPassCreateFlags, vk::RenderPassCreateFlags>(4, 4);
    size_align_parity::<types::SamplerCreateFlags, vk::SamplerCreateFlags>(4, 4);
    size_align_parity::<types::PipelineLayoutCreateFlags, vk::PipelineLayoutCreateFlags>(4, 4);
    size_align_parity::<types::PipelineCacheCreateFlags, vk::PipelineCacheCreateFlags>(4, 4);
    size_align_parity::<
        types::PipelineDepthStencilStateCreateFlags,
        vk::PipelineDepthStencilStateCreateFlags,
    >(4, 4);
    size_align_parity::<types::PipelineDynamicStateCreateFlags, vk::PipelineDynamicStateCreateFlags>(
        4, 4,
    );
    size_align_parity::<
        types::PipelineColorBlendStateCreateFlags,
        vk::PipelineColorBlendStateCreateFlags,
    >(4, 4);
    size_align_parity::<
        types::PipelineMultisampleStateCreateFlags,
        vk::PipelineMultisampleStateCreateFlags,
    >(4, 4);
    size_align_parity::<
        types::PipelineRasterizationStateCreateFlags,
        vk::PipelineRasterizationStateCreateFlags,
    >(4, 4);
    size_align_parity::<
        types::PipelineViewportStateCreateFlags,
        vk::PipelineViewportStateCreateFlags,
    >(4, 4);
    size_align_parity::<
        types::PipelineTessellationStateCreateFlags,
        vk::PipelineTessellationStateCreateFlags,
    >(4, 4);
    size_align_parity::<
        types::PipelineInputAssemblyStateCreateFlags,
        vk::PipelineInputAssemblyStateCreateFlags,
    >(4, 4);
    size_align_parity::<
        types::PipelineVertexInputStateCreateFlags,
        vk::PipelineVertexInputStateCreateFlags,
    >(4, 4);
    size_align_parity::<types::PipelineShaderStageCreateFlags, vk::PipelineShaderStageCreateFlags>(
        4, 4,
    );
    size_align_parity::<types::DescriptorSetLayoutCreateFlags, vk::DescriptorSetLayoutCreateFlags>(
        4, 4,
    );
    size_align_parity::<types::InstanceCreateFlags, vk::InstanceCreateFlags>(4, 4);
    size_align_parity::<types::DeviceCreateFlags, vk::DeviceCreateFlags>(4, 4);
    size_align_parity::<types::DeviceQueueCreateFlags, vk::DeviceQueueCreateFlags>(4, 4);
    size_align_parity::<types::QueueFlags, vk::QueueFlags>(4, 4);
    size_align_parity::<types::MemoryPropertyFlags, vk::MemoryPropertyFlags>(4, 4);
    size_align_parity::<types::MemoryHeapFlags, vk::MemoryHeapFlags>(4, 4);
    size_align_parity::<types::AccessFlags, vk::AccessFlags>(4, 4);
    size_align_parity::<types::BufferUsageFlags, vk::BufferUsageFlags>(4, 4);
    size_align_parity::<types::BufferCreateFlags, vk::BufferCreateFlags>(4, 4);
    size_align_parity::<types::ShaderStageFlags, vk::ShaderStageFlags>(4, 4);
    size_align_parity::<types::ImageUsageFlags, vk::ImageUsageFlags>(4, 4);
    size_align_parity::<types::ImageCreateFlags, vk::ImageCreateFlags>(4, 4);
    size_align_parity::<types::ImageViewCreateFlags, vk::ImageViewCreateFlags>(4, 4);
    size_align_parity::<types::PipelineCreateFlags, vk::PipelineCreateFlags>(4, 4);
    size_align_parity::<types::ColorComponentFlags, vk::ColorComponentFlags>(4, 4);
    size_align_parity::<types::FenceCreateFlags, vk::FenceCreateFlags>(4, 4);
    size_align_parity::<types::SemaphoreCreateFlags, vk::SemaphoreCreateFlags>(4, 4);
    size_align_parity::<types::FormatFeatureFlags, vk::FormatFeatureFlags>(4, 4);
    size_align_parity::<types::QueryControlFlags, vk::QueryControlFlags>(4, 4);
    size_align_parity::<types::QueryResultFlags, vk::QueryResultFlags>(4, 4);
    size_align_parity::<types::ShaderModuleCreateFlags, vk::ShaderModuleCreateFlags>(4, 4);
    size_align_parity::<types::CommandPoolCreateFlags, vk::CommandPoolCreateFlags>(4, 4);
    size_align_parity::<types::CommandBufferResetFlags, vk::CommandBufferResetFlags>(4, 4);
    size_align_parity::<types::CommandBufferUsageFlags, vk::CommandBufferUsageFlags>(4, 4);
    size_align_parity::<types::QueryPipelineStatisticFlags, vk::QueryPipelineStatisticFlags>(4, 4);
    size_align_parity::<types::MemoryMapFlags, vk::MemoryMapFlags>(4, 4);
    size_align_parity::<types::ImageAspectFlags, vk::ImageAspectFlags>(4, 4);
    size_align_parity::<types::SubpassDescriptionFlags, vk::SubpassDescriptionFlags>(4, 4);
    size_align_parity::<types::PipelineStageFlags, vk::PipelineStageFlags>(4, 4);
    size_align_parity::<types::SampleCountFlags, vk::SampleCountFlags>(4, 4);
    size_align_parity::<types::AttachmentDescriptionFlags, vk::AttachmentDescriptionFlags>(4, 4);
    size_align_parity::<types::CullModeFlags, vk::CullModeFlags>(4, 4);
    size_align_parity::<types::DescriptorPoolCreateFlags, vk::DescriptorPoolCreateFlags>(4, 4);
    size_align_parity::<types::DependencyFlags, vk::DependencyFlags>(4, 4);
    size_align_parity::<types::CompositeAlphaFlagsKHR, vk::CompositeAlphaFlagsKHR>(4, 4);
    size_align_parity::<types::SurfaceTransformFlagsKHR, vk::SurfaceTransformFlagsKHR>(4, 4);
    size_align_parity::<types::SwapchainCreateFlagsKHR, vk::SwapchainCreateFlagsKHR>(4, 4);
    size_align_parity::<
        types::DebugUtilsMessageSeverityFlagsEXT,
        vk::DebugUtilsMessageSeverityFlagsEXT,
    >(4, 4);
    size_align_parity::<types::DebugUtilsMessageTypeFlagsEXT, vk::DebugUtilsMessageTypeFlagsEXT>(
        4, 4,
    );
    size_align_parity::<
        types::DebugUtilsMessengerCreateFlagsEXT,
        vk::DebugUtilsMessengerCreateFlagsEXT,
    >(4, 4);
    size_align_parity::<
        types::DebugUtilsMessengerCallbackDataFlagsEXT,
        vk::DebugUtilsMessengerCallbackDataFlagsEXT,
    >(4, 4);
}

#[test]
fn layout_parity_structs() {
    size_align_parity::<types::Offset2D, vk::Offset2D>(8, 4);
    size_align_parity::<types::Offset3D, vk::Offset3D>(12, 4);
    size_align_parity::<types::Extent2D, vk::Extent2D>(8, 4);
    size_align_parity::<types::Extent3D, vk::Extent3D>(12, 4);
    size_align_parity::<types::Viewport, vk::Viewport>(24, 4);
    size_align_parity::<types::Rect2D, vk::Rect2D>(16, 4);
    size_align_parity::<types::ComponentMapping, vk::ComponentMapping>(16, 4);
    size_align_parity::<types::PhysicalDeviceProperties, vk::PhysicalDeviceProperties>(824, 8);
    size_align_parity::<types::ExtensionProperties, vk::ExtensionProperties>(260, 4);
    size_align_parity::<types::ApplicationInfo, vk::ApplicationInfo<'static>>(48, 8);
    size_align_parity::<types::AllocationCallbacks, vk::AllocationCallbacks<'static>>(48, 8);
    size_align_parity::<types::DeviceQueueCreateInfo, vk::DeviceQueueCreateInfo<'static>>(40, 8);
    size_align_parity::<types::DeviceCreateInfo, vk::DeviceCreateInfo<'static>>(72, 8);
    size_align_parity::<types::InstanceCreateInfo, vk::InstanceCreateInfo<'static>>(64, 8);
    size_align_parity::<types::QueueFamilyProperties, vk::QueueFamilyProperties>(24, 4);
    size_align_parity::<types::PhysicalDeviceMemoryProperties, vk::PhysicalDeviceMemoryProperties>(
        520, 8,
    );
    size_align_parity::<types::MemoryAllocateInfo, vk::MemoryAllocateInfo<'static>>(32, 8);
    size_align_parity::<types::MemoryRequirements, vk::MemoryRequirements>(24, 8);
    size_align_parity::<types::MemoryType, vk::MemoryType>(8, 4);
    size_align_parity::<types::MemoryHeap, vk::MemoryHeap>(16, 8);
    size_align_parity::<types::FormatProperties, vk::FormatProperties>(12, 4);
    size_align_parity::<types::ImageFormatProperties, vk::ImageFormatProperties>(32, 8);
    size_align_parity::<types::DescriptorBufferInfo, vk::DescriptorBufferInfo>(24, 8);
    size_align_parity::<types::DescriptorImageInfo, vk::DescriptorImageInfo>(24, 8);
    size_align_parity::<types::WriteDescriptorSet, vk::WriteDescriptorSet<'static>>(64, 8);
    size_align_parity::<types::CopyDescriptorSet, vk::CopyDescriptorSet<'static>>(56, 8);
    size_align_parity::<types::BufferCreateInfo, vk::BufferCreateInfo<'static>>(56, 8);
    size_align_parity::<types::ImageSubresourceLayers, vk::ImageSubresourceLayers>(16, 4);
    size_align_parity::<types::ImageSubresourceRange, vk::ImageSubresourceRange>(20, 4);
    size_align_parity::<types::MemoryBarrier, vk::MemoryBarrier<'static>>(24, 8);
    size_align_parity::<types::BufferMemoryBarrier, vk::BufferMemoryBarrier<'static>>(56, 8);
    size_align_parity::<types::ImageMemoryBarrier, vk::ImageMemoryBarrier<'static>>(72, 8);
    size_align_parity::<types::ImageCreateInfo, vk::ImageCreateInfo<'static>>(88, 8);
    size_align_parity::<types::ImageViewCreateInfo, vk::ImageViewCreateInfo<'static>>(80, 8);
    size_align_parity::<types::BufferCopy, vk::BufferCopy>(24, 8);
    size_align_parity::<types::BufferImageCopy, vk::BufferImageCopy>(56, 8);
    size_align_parity::<types::ShaderModuleCreateInfo, vk::ShaderModuleCreateInfo<'static>>(40, 8);
    size_align_parity::<types::DescriptorSetLayoutBinding, vk::DescriptorSetLayoutBinding<'static>>(
        24, 8,
    );
    size_align_parity::<
        types::DescriptorSetLayoutCreateInfo,
        vk::DescriptorSetLayoutCreateInfo<'static>,
    >(32, 8);
    size_align_parity::<types::DescriptorPoolSize, vk::DescriptorPoolSize>(8, 4);
    size_align_parity::<types::DescriptorPoolCreateInfo, vk::DescriptorPoolCreateInfo<'static>>(
        40, 8,
    );
    size_align_parity::<types::DescriptorSetAllocateInfo, vk::DescriptorSetAllocateInfo<'static>>(
        40, 8,
    );
    size_align_parity::<types::SpecializationMapEntry, vk::SpecializationMapEntry>(16, 8);
    size_align_parity::<types::SpecializationInfo, vk::SpecializationInfo<'static>>(32, 8);
    size_align_parity::<
        types::PipelineShaderStageCreateInfo,
        vk::PipelineShaderStageCreateInfo<'static>,
    >(48, 8);
    size_align_parity::<types::VertexInputBindingDescription, vk::VertexInputBindingDescription>(
        12, 4,
    );
    size_align_parity::<types::VertexInputAttributeDescription, vk::VertexInputAttributeDescription>(
        16, 4,
    );
    size_align_parity::<
        types::PipelineVertexInputStateCreateInfo,
        vk::PipelineVertexInputStateCreateInfo<'static>,
    >(48, 8);
    size_align_parity::<
        types::PipelineInputAssemblyStateCreateInfo,
        vk::PipelineInputAssemblyStateCreateInfo<'static>,
    >(32, 8);
    size_align_parity::<
        types::PipelineTessellationStateCreateInfo,
        vk::PipelineTessellationStateCreateInfo<'static>,
    >(24, 8);
    size_align_parity::<
        types::PipelineViewportStateCreateInfo,
        vk::PipelineViewportStateCreateInfo<'static>,
    >(48, 8);
    size_align_parity::<
        types::PipelineRasterizationStateCreateInfo,
        vk::PipelineRasterizationStateCreateInfo<'static>,
    >(64, 8);
    size_align_parity::<
        types::PipelineMultisampleStateCreateInfo,
        vk::PipelineMultisampleStateCreateInfo<'static>,
    >(48, 8);
    size_align_parity::<
        types::PipelineColorBlendAttachmentState,
        vk::PipelineColorBlendAttachmentState,
    >(32, 4);
    size_align_parity::<
        types::PipelineColorBlendStateCreateInfo,
        vk::PipelineColorBlendStateCreateInfo<'static>,
    >(56, 8);
    size_align_parity::<
        types::PipelineDynamicStateCreateInfo,
        vk::PipelineDynamicStateCreateInfo<'static>,
    >(32, 8);
    size_align_parity::<types::StencilOpState, vk::StencilOpState>(28, 4);
    size_align_parity::<
        types::PipelineDepthStencilStateCreateInfo,
        vk::PipelineDepthStencilStateCreateInfo<'static>,
    >(104, 8);
    size_align_parity::<types::GraphicsPipelineCreateInfo, vk::GraphicsPipelineCreateInfo<'static>>(
        144, 8,
    );
    size_align_parity::<types::PipelineCacheCreateInfo, vk::PipelineCacheCreateInfo<'static>>(
        40, 8,
    );
    size_align_parity::<types::PushConstantRange, vk::PushConstantRange>(12, 4);
    size_align_parity::<types::PipelineLayoutCreateInfo, vk::PipelineLayoutCreateInfo<'static>>(
        48, 8,
    );
    size_align_parity::<types::SamplerCreateInfo, vk::SamplerCreateInfo<'static>>(80, 8);
    size_align_parity::<types::CommandPoolCreateInfo, vk::CommandPoolCreateInfo<'static>>(24, 8);
    size_align_parity::<types::CommandBufferAllocateInfo, vk::CommandBufferAllocateInfo<'static>>(
        32, 8,
    );
    size_align_parity::<
        types::CommandBufferInheritanceInfo,
        vk::CommandBufferInheritanceInfo<'static>,
    >(56, 8);
    size_align_parity::<types::CommandBufferBeginInfo, vk::CommandBufferBeginInfo<'static>>(32, 8);
    size_align_parity::<types::RenderPassBeginInfo, vk::RenderPassBeginInfo<'static>>(64, 8);
    size_align_parity::<types::ClearDepthStencilValue, vk::ClearDepthStencilValue>(8, 4);
    size_align_parity::<types::AttachmentDescription, vk::AttachmentDescription>(36, 4);
    size_align_parity::<types::AttachmentReference, vk::AttachmentReference>(8, 4);
    size_align_parity::<types::SubpassDescription, vk::SubpassDescription<'static>>(72, 8);
    size_align_parity::<types::SubpassDependency, vk::SubpassDependency>(28, 4);
    size_align_parity::<types::RenderPassCreateInfo, vk::RenderPassCreateInfo<'static>>(64, 8);
    size_align_parity::<types::FenceCreateInfo, vk::FenceCreateInfo<'static>>(24, 8);
    size_align_parity::<types::PhysicalDeviceFeatures, vk::PhysicalDeviceFeatures>(220, 4);
    size_align_parity::<types::PhysicalDeviceSparseProperties, vk::PhysicalDeviceSparseProperties>(
        20, 4,
    );
    size_align_parity::<types::PhysicalDeviceLimits, vk::PhysicalDeviceLimits>(504, 8);
    size_align_parity::<types::SemaphoreCreateInfo, vk::SemaphoreCreateInfo<'static>>(24, 8);
    size_align_parity::<types::QueryPoolCreateInfo, vk::QueryPoolCreateInfo<'static>>(32, 8);
    size_align_parity::<types::FramebufferCreateInfo, vk::FramebufferCreateInfo<'static>>(64, 8);
    size_align_parity::<types::SubmitInfo, vk::SubmitInfo<'static>>(72, 8);
    size_align_parity::<types::SurfaceCapabilitiesKHR, vk::SurfaceCapabilitiesKHR>(52, 4);
    size_align_parity::<types::SurfaceFormatKHR, vk::SurfaceFormatKHR>(8, 4);
    size_align_parity::<types::SwapchainCreateInfoKHR, vk::SwapchainCreateInfoKHR<'static>>(104, 8);
    size_align_parity::<types::PresentInfoKHR, vk::PresentInfoKHR<'static>>(64, 8);
    size_align_parity::<types::ValidationFeaturesEXT, vk::ValidationFeaturesEXT<'static>>(48, 8);
    size_align_parity::<types::DebugUtilsObjectNameInfoEXT, vk::DebugUtilsObjectNameInfoEXT<'static>>(
        40, 8,
    );
    size_align_parity::<types::DebugUtilsLabelEXT, vk::DebugUtilsLabelEXT<'static>>(40, 8);
    size_align_parity::<
        types::DebugUtilsMessengerCreateInfoEXT,
        vk::DebugUtilsMessengerCreateInfoEXT<'static>,
    >(48, 8);
    size_align_parity::<
        types::DebugUtilsMessengerCallbackDataEXT,
        vk::DebugUtilsMessengerCallbackDataEXT<'static>,
    >(96, 8);
}

#[test]
fn layout_parity_unions() {
    size_align_parity::<types::ClearColorValue, vk::ClearColorValue>(16, 4);
    size_align_parity::<types::ClearValue, vk::ClearValue>(16, 4);
}

#[test]
fn layout_parity_registry_funcptrs() {
    size_align_parity::<
        types::PFN_vkInternalAllocationNotification,
        vk::PFN_vkInternalAllocationNotification,
    >(8, 8);
    size_align_parity::<types::PFN_vkInternalFreeNotification, vk::PFN_vkInternalFreeNotification>(
        8, 8,
    );
    size_align_parity::<types::PFN_vkReallocationFunction, vk::PFN_vkReallocationFunction>(8, 8);
    size_align_parity::<types::PFN_vkAllocationFunction, vk::PFN_vkAllocationFunction>(8, 8);
    size_align_parity::<types::PFN_vkFreeFunction, vk::PFN_vkFreeFunction>(8, 8);
    size_align_parity::<types::PFN_vkVoidFunction, vk::PFN_vkVoidFunction>(8, 8);
    size_align_parity::<
        types::PFN_vkDebugUtilsMessengerCallbackEXT,
        vk::PFN_vkDebugUtilsMessengerCallbackEXT,
    >(8, 8);
}

#[test]
fn layout_parity_command_pfns() {
    size_align_parity::<types::PFN_vkAcquireNextImageKHR, vk::PFN_vkAcquireNextImageKHR>(8, 8);
    size_align_parity::<types::PFN_vkAllocateCommandBuffers, vk::PFN_vkAllocateCommandBuffers>(
        8, 8,
    );
    size_align_parity::<types::PFN_vkAllocateDescriptorSets, vk::PFN_vkAllocateDescriptorSets>(
        8, 8,
    );
    size_align_parity::<types::PFN_vkAllocateMemory, vk::PFN_vkAllocateMemory>(8, 8);
    size_align_parity::<types::PFN_vkBeginCommandBuffer, vk::PFN_vkBeginCommandBuffer>(8, 8);
    size_align_parity::<types::PFN_vkBindBufferMemory, vk::PFN_vkBindBufferMemory>(8, 8);
    size_align_parity::<types::PFN_vkBindImageMemory, vk::PFN_vkBindImageMemory>(8, 8);
    size_align_parity::<types::PFN_vkCmdBeginRenderPass, vk::PFN_vkCmdBeginRenderPass>(8, 8);
    size_align_parity::<types::PFN_vkCmdBindDescriptorSets, vk::PFN_vkCmdBindDescriptorSets>(8, 8);
    size_align_parity::<types::PFN_vkCmdBindIndexBuffer, vk::PFN_vkCmdBindIndexBuffer>(8, 8);
    size_align_parity::<types::PFN_vkCmdBindPipeline, vk::PFN_vkCmdBindPipeline>(8, 8);
    size_align_parity::<types::PFN_vkCmdBindVertexBuffers, vk::PFN_vkCmdBindVertexBuffers>(8, 8);
    size_align_parity::<types::PFN_vkCmdCopyBuffer, vk::PFN_vkCmdCopyBuffer>(8, 8);
    size_align_parity::<types::PFN_vkCmdCopyBufferToImage, vk::PFN_vkCmdCopyBufferToImage>(8, 8);
    size_align_parity::<types::PFN_vkCmdCopyImageToBuffer, vk::PFN_vkCmdCopyImageToBuffer>(8, 8);
    size_align_parity::<types::PFN_vkCmdDraw, vk::PFN_vkCmdDraw>(8, 8);
    size_align_parity::<types::PFN_vkCmdDrawIndexed, vk::PFN_vkCmdDrawIndexed>(8, 8);
    size_align_parity::<types::PFN_vkCmdDrawIndirect, vk::PFN_vkCmdDrawIndirect>(8, 8);
    size_align_parity::<types::PFN_vkCmdEndRenderPass, vk::PFN_vkCmdEndRenderPass>(8, 8);
    size_align_parity::<types::PFN_vkCmdPipelineBarrier, vk::PFN_vkCmdPipelineBarrier>(8, 8);
    size_align_parity::<types::PFN_vkCmdPushConstants, vk::PFN_vkCmdPushConstants>(8, 8);
    size_align_parity::<types::PFN_vkCmdResetQueryPool, vk::PFN_vkCmdResetQueryPool>(8, 8);
    size_align_parity::<types::PFN_vkCmdSetScissor, vk::PFN_vkCmdSetScissor>(8, 8);
    size_align_parity::<types::PFN_vkCmdSetViewport, vk::PFN_vkCmdSetViewport>(8, 8);
    size_align_parity::<types::PFN_vkCmdUpdateBuffer, vk::PFN_vkCmdUpdateBuffer>(8, 8);
    size_align_parity::<types::PFN_vkCmdWriteTimestamp, vk::PFN_vkCmdWriteTimestamp>(8, 8);
    size_align_parity::<types::PFN_vkCreateBuffer, vk::PFN_vkCreateBuffer>(8, 8);
    size_align_parity::<types::PFN_vkCreateCommandPool, vk::PFN_vkCreateCommandPool>(8, 8);
    size_align_parity::<
        types::PFN_vkCreateDebugUtilsMessengerEXT,
        vk::PFN_vkCreateDebugUtilsMessengerEXT,
    >(8, 8);
    size_align_parity::<types::PFN_vkCreateDescriptorPool, vk::PFN_vkCreateDescriptorPool>(8, 8);
    size_align_parity::<types::PFN_vkCreateDescriptorSetLayout, vk::PFN_vkCreateDescriptorSetLayout>(
        8, 8,
    );
    size_align_parity::<types::PFN_vkCreateDevice, vk::PFN_vkCreateDevice>(8, 8);
    size_align_parity::<types::PFN_vkCreateFence, vk::PFN_vkCreateFence>(8, 8);
    size_align_parity::<types::PFN_vkCreateFramebuffer, vk::PFN_vkCreateFramebuffer>(8, 8);
    size_align_parity::<types::PFN_vkCreateGraphicsPipelines, vk::PFN_vkCreateGraphicsPipelines>(
        8, 8,
    );
    size_align_parity::<types::PFN_vkCreateImage, vk::PFN_vkCreateImage>(8, 8);
    size_align_parity::<types::PFN_vkCreateImageView, vk::PFN_vkCreateImageView>(8, 8);
    size_align_parity::<types::PFN_vkCreateInstance, vk::PFN_vkCreateInstance>(8, 8);
    size_align_parity::<types::PFN_vkCreatePipelineCache, vk::PFN_vkCreatePipelineCache>(8, 8);
    size_align_parity::<types::PFN_vkCreatePipelineLayout, vk::PFN_vkCreatePipelineLayout>(8, 8);
    size_align_parity::<types::PFN_vkCreateQueryPool, vk::PFN_vkCreateQueryPool>(8, 8);
    size_align_parity::<types::PFN_vkCreateRenderPass, vk::PFN_vkCreateRenderPass>(8, 8);
    size_align_parity::<types::PFN_vkCreateSampler, vk::PFN_vkCreateSampler>(8, 8);
    size_align_parity::<types::PFN_vkCreateSemaphore, vk::PFN_vkCreateSemaphore>(8, 8);
    size_align_parity::<types::PFN_vkCreateShaderModule, vk::PFN_vkCreateShaderModule>(8, 8);
    size_align_parity::<types::PFN_vkCreateSwapchainKHR, vk::PFN_vkCreateSwapchainKHR>(8, 8);
    size_align_parity::<types::PFN_vkDestroyBuffer, vk::PFN_vkDestroyBuffer>(8, 8);
    size_align_parity::<types::PFN_vkDestroyCommandPool, vk::PFN_vkDestroyCommandPool>(8, 8);
    size_align_parity::<
        types::PFN_vkDestroyDebugUtilsMessengerEXT,
        vk::PFN_vkDestroyDebugUtilsMessengerEXT,
    >(8, 8);
    size_align_parity::<types::PFN_vkDestroyDescriptorPool, vk::PFN_vkDestroyDescriptorPool>(8, 8);
    size_align_parity::<
        types::PFN_vkDestroyDescriptorSetLayout,
        vk::PFN_vkDestroyDescriptorSetLayout,
    >(8, 8);
    size_align_parity::<types::PFN_vkDestroyDevice, vk::PFN_vkDestroyDevice>(8, 8);
    size_align_parity::<types::PFN_vkDestroyFence, vk::PFN_vkDestroyFence>(8, 8);
    size_align_parity::<types::PFN_vkDestroyFramebuffer, vk::PFN_vkDestroyFramebuffer>(8, 8);
    size_align_parity::<types::PFN_vkDestroyImage, vk::PFN_vkDestroyImage>(8, 8);
    size_align_parity::<types::PFN_vkDestroyImageView, vk::PFN_vkDestroyImageView>(8, 8);
    size_align_parity::<types::PFN_vkDestroyInstance, vk::PFN_vkDestroyInstance>(8, 8);
    size_align_parity::<types::PFN_vkDestroyPipeline, vk::PFN_vkDestroyPipeline>(8, 8);
    size_align_parity::<types::PFN_vkDestroyPipelineCache, vk::PFN_vkDestroyPipelineCache>(8, 8);
    size_align_parity::<types::PFN_vkDestroyPipelineLayout, vk::PFN_vkDestroyPipelineLayout>(8, 8);
    size_align_parity::<types::PFN_vkDestroyQueryPool, vk::PFN_vkDestroyQueryPool>(8, 8);
    size_align_parity::<types::PFN_vkDestroyRenderPass, vk::PFN_vkDestroyRenderPass>(8, 8);
    size_align_parity::<types::PFN_vkDestroySampler, vk::PFN_vkDestroySampler>(8, 8);
    size_align_parity::<types::PFN_vkDestroySemaphore, vk::PFN_vkDestroySemaphore>(8, 8);
    size_align_parity::<types::PFN_vkDestroyShaderModule, vk::PFN_vkDestroyShaderModule>(8, 8);
    size_align_parity::<types::PFN_vkDestroySurfaceKHR, vk::PFN_vkDestroySurfaceKHR>(8, 8);
    size_align_parity::<types::PFN_vkDestroySwapchainKHR, vk::PFN_vkDestroySwapchainKHR>(8, 8);
    size_align_parity::<types::PFN_vkDeviceWaitIdle, vk::PFN_vkDeviceWaitIdle>(8, 8);
    size_align_parity::<types::PFN_vkEndCommandBuffer, vk::PFN_vkEndCommandBuffer>(8, 8);
    size_align_parity::<
        types::PFN_vkEnumerateDeviceExtensionProperties,
        vk::PFN_vkEnumerateDeviceExtensionProperties,
    >(8, 8);
    size_align_parity::<
        types::PFN_vkEnumerateInstanceExtensionProperties,
        vk::PFN_vkEnumerateInstanceExtensionProperties,
    >(8, 8);
    size_align_parity::<types::PFN_vkEnumeratePhysicalDevices, vk::PFN_vkEnumeratePhysicalDevices>(
        8, 8,
    );
    size_align_parity::<types::PFN_vkFreeCommandBuffers, vk::PFN_vkFreeCommandBuffers>(8, 8);
    size_align_parity::<types::PFN_vkFreeMemory, vk::PFN_vkFreeMemory>(8, 8);
    size_align_parity::<
        types::PFN_vkGetBufferMemoryRequirements,
        vk::PFN_vkGetBufferMemoryRequirements,
    >(8, 8);
    size_align_parity::<types::PFN_vkGetDeviceProcAddr, vk::PFN_vkGetDeviceProcAddr>(8, 8);
    size_align_parity::<types::PFN_vkGetDeviceQueue, vk::PFN_vkGetDeviceQueue>(8, 8);
    size_align_parity::<types::PFN_vkGetFenceStatus, vk::PFN_vkGetFenceStatus>(8, 8);
    size_align_parity::<
        types::PFN_vkGetImageMemoryRequirements,
        vk::PFN_vkGetImageMemoryRequirements,
    >(8, 8);
    size_align_parity::<types::PFN_vkGetInstanceProcAddr, vk::PFN_vkGetInstanceProcAddr>(8, 8);
    size_align_parity::<
        types::PFN_vkGetPhysicalDeviceFormatProperties,
        vk::PFN_vkGetPhysicalDeviceFormatProperties,
    >(8, 8);
    size_align_parity::<
        types::PFN_vkGetPhysicalDeviceImageFormatProperties,
        vk::PFN_vkGetPhysicalDeviceImageFormatProperties,
    >(8, 8);
    size_align_parity::<
        types::PFN_vkGetPhysicalDeviceMemoryProperties,
        vk::PFN_vkGetPhysicalDeviceMemoryProperties,
    >(8, 8);
    size_align_parity::<
        types::PFN_vkGetPhysicalDeviceProperties,
        vk::PFN_vkGetPhysicalDeviceProperties,
    >(8, 8);
    size_align_parity::<
        types::PFN_vkGetPhysicalDeviceQueueFamilyProperties,
        vk::PFN_vkGetPhysicalDeviceQueueFamilyProperties,
    >(8, 8);
    size_align_parity::<
        types::PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR,
        vk::PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR,
    >(8, 8);
    size_align_parity::<
        types::PFN_vkGetPhysicalDeviceSurfaceFormatsKHR,
        vk::PFN_vkGetPhysicalDeviceSurfaceFormatsKHR,
    >(8, 8);
    size_align_parity::<
        types::PFN_vkGetPhysicalDeviceSurfacePresentModesKHR,
        vk::PFN_vkGetPhysicalDeviceSurfacePresentModesKHR,
    >(8, 8);
    size_align_parity::<
        types::PFN_vkGetPhysicalDeviceSurfaceSupportKHR,
        vk::PFN_vkGetPhysicalDeviceSurfaceSupportKHR,
    >(8, 8);
    size_align_parity::<types::PFN_vkGetQueryPoolResults, vk::PFN_vkGetQueryPoolResults>(8, 8);
    size_align_parity::<types::PFN_vkGetSwapchainImagesKHR, vk::PFN_vkGetSwapchainImagesKHR>(8, 8);
    size_align_parity::<types::PFN_vkMapMemory, vk::PFN_vkMapMemory>(8, 8);
    size_align_parity::<types::PFN_vkQueuePresentKHR, vk::PFN_vkQueuePresentKHR>(8, 8);
    size_align_parity::<types::PFN_vkQueueSubmit, vk::PFN_vkQueueSubmit>(8, 8);
    size_align_parity::<types::PFN_vkResetCommandBuffer, vk::PFN_vkResetCommandBuffer>(8, 8);
    size_align_parity::<types::PFN_vkResetFences, vk::PFN_vkResetFences>(8, 8);
    size_align_parity::<types::PFN_vkUnmapMemory, vk::PFN_vkUnmapMemory>(8, 8);
    size_align_parity::<types::PFN_vkUpdateDescriptorSets, vk::PFN_vkUpdateDescriptorSets>(8, 8);
    size_align_parity::<types::PFN_vkWaitForFences, vk::PFN_vkWaitForFences>(8, 8);
}

/// Offset parity on the padding-sensitive structs (the brief's ten):
/// ours == ash == the registry-derived pinned offset, member by member.
type AshApplicationInfo = vk::ApplicationInfo<'static>;
type AshInstanceCreateInfo = vk::InstanceCreateInfo<'static>;
type AshDeviceQueueCreateInfo = vk::DeviceQueueCreateInfo<'static>;
type AshDeviceCreateInfo = vk::DeviceCreateInfo<'static>;
type AshSubmitInfo = vk::SubmitInfo<'static>;
type AshImageMemoryBarrier = vk::ImageMemoryBarrier<'static>;
type AshDebugUtilsMessengerCreateInfoEXT = vk::DebugUtilsMessengerCreateInfoEXT<'static>;
type AshSwapchainCreateInfoKHR = vk::SwapchainCreateInfoKHR<'static>;
type AshRenderPassBeginInfo = vk::RenderPassBeginInfo<'static>;
type AshWriteDescriptorSet = vk::WriteDescriptorSet<'static>;

/// The padding-sensitive structs' member offsets: ours == ash ==
/// the registry-derived pinned constant, at the fields where C ABI
/// padding rules make drift likeliest (pointer/count interleaves,
/// arrays after scalars, unions).
// ash marks DeviceCreateInfo's enabled_layer_count /
// pp_enabled_layer_names deprecated (device-level layers stopped
// operating in Vulkan 1.1) — the MEMBERS remain part of the struct's
// ABI layout, so the offset assertions on this test legitimately
// touch them; layout parity is this battery's concern, not the
// members' runtime semantics.
#[allow(deprecated)]
#[test]
fn offset_parity_padding_sensitive_structs() {
    // ApplicationInfo (pinned size 48, align 8)
    assert_eq!(core::mem::offset_of!(types::ApplicationInfo, s_type), 0);
    assert_eq!(core::mem::offset_of!(AshApplicationInfo, s_type), 0);
    assert_eq!(core::mem::offset_of!(types::ApplicationInfo, p_next), 8);
    assert_eq!(core::mem::offset_of!(AshApplicationInfo, p_next), 8);
    assert_eq!(
        core::mem::offset_of!(types::ApplicationInfo, p_application_name),
        16
    );
    assert_eq!(
        core::mem::offset_of!(AshApplicationInfo, p_application_name),
        16
    );
    assert_eq!(
        core::mem::offset_of!(types::ApplicationInfo, application_version),
        24
    );
    assert_eq!(
        core::mem::offset_of!(AshApplicationInfo, application_version),
        24
    );
    assert_eq!(
        core::mem::offset_of!(types::ApplicationInfo, p_engine_name),
        32
    );
    assert_eq!(core::mem::offset_of!(AshApplicationInfo, p_engine_name), 32);
    assert_eq!(
        core::mem::offset_of!(types::ApplicationInfo, engine_version),
        40
    );
    assert_eq!(
        core::mem::offset_of!(AshApplicationInfo, engine_version),
        40
    );
    assert_eq!(
        core::mem::offset_of!(types::ApplicationInfo, api_version),
        44
    );
    assert_eq!(core::mem::offset_of!(AshApplicationInfo, api_version), 44);
    // InstanceCreateInfo (pinned size 64, align 8)
    assert_eq!(core::mem::offset_of!(types::InstanceCreateInfo, s_type), 0);
    assert_eq!(core::mem::offset_of!(AshInstanceCreateInfo, s_type), 0);
    assert_eq!(core::mem::offset_of!(types::InstanceCreateInfo, p_next), 8);
    assert_eq!(core::mem::offset_of!(AshInstanceCreateInfo, p_next), 8);
    assert_eq!(core::mem::offset_of!(types::InstanceCreateInfo, flags), 16);
    assert_eq!(core::mem::offset_of!(AshInstanceCreateInfo, flags), 16);
    assert_eq!(
        core::mem::offset_of!(types::InstanceCreateInfo, p_application_info),
        24
    );
    assert_eq!(
        core::mem::offset_of!(AshInstanceCreateInfo, p_application_info),
        24
    );
    assert_eq!(
        core::mem::offset_of!(types::InstanceCreateInfo, enabled_layer_count),
        32
    );
    assert_eq!(
        core::mem::offset_of!(AshInstanceCreateInfo, enabled_layer_count),
        32
    );
    assert_eq!(
        core::mem::offset_of!(types::InstanceCreateInfo, pp_enabled_layer_names),
        40
    );
    assert_eq!(
        core::mem::offset_of!(AshInstanceCreateInfo, pp_enabled_layer_names),
        40
    );
    assert_eq!(
        core::mem::offset_of!(types::InstanceCreateInfo, enabled_extension_count),
        48
    );
    assert_eq!(
        core::mem::offset_of!(AshInstanceCreateInfo, enabled_extension_count),
        48
    );
    assert_eq!(
        core::mem::offset_of!(types::InstanceCreateInfo, pp_enabled_extension_names),
        56
    );
    assert_eq!(
        core::mem::offset_of!(AshInstanceCreateInfo, pp_enabled_extension_names),
        56
    );
    // DeviceQueueCreateInfo (pinned size 40, align 8)
    assert_eq!(
        core::mem::offset_of!(types::DeviceQueueCreateInfo, s_type),
        0
    );
    assert_eq!(core::mem::offset_of!(AshDeviceQueueCreateInfo, s_type), 0);
    assert_eq!(
        core::mem::offset_of!(types::DeviceQueueCreateInfo, p_next),
        8
    );
    assert_eq!(core::mem::offset_of!(AshDeviceQueueCreateInfo, p_next), 8);
    assert_eq!(
        core::mem::offset_of!(types::DeviceQueueCreateInfo, flags),
        16
    );
    assert_eq!(core::mem::offset_of!(AshDeviceQueueCreateInfo, flags), 16);
    assert_eq!(
        core::mem::offset_of!(types::DeviceQueueCreateInfo, queue_family_index),
        20
    );
    assert_eq!(
        core::mem::offset_of!(AshDeviceQueueCreateInfo, queue_family_index),
        20
    );
    assert_eq!(
        core::mem::offset_of!(types::DeviceQueueCreateInfo, queue_count),
        24
    );
    assert_eq!(
        core::mem::offset_of!(AshDeviceQueueCreateInfo, queue_count),
        24
    );
    assert_eq!(
        core::mem::offset_of!(types::DeviceQueueCreateInfo, p_queue_priorities),
        32
    );
    assert_eq!(
        core::mem::offset_of!(AshDeviceQueueCreateInfo, p_queue_priorities),
        32
    );
    // DeviceCreateInfo (pinned size 72, align 8)
    assert_eq!(core::mem::offset_of!(types::DeviceCreateInfo, s_type), 0);
    assert_eq!(core::mem::offset_of!(AshDeviceCreateInfo, s_type), 0);
    assert_eq!(core::mem::offset_of!(types::DeviceCreateInfo, p_next), 8);
    assert_eq!(core::mem::offset_of!(AshDeviceCreateInfo, p_next), 8);
    assert_eq!(core::mem::offset_of!(types::DeviceCreateInfo, flags), 16);
    assert_eq!(core::mem::offset_of!(AshDeviceCreateInfo, flags), 16);
    assert_eq!(
        core::mem::offset_of!(types::DeviceCreateInfo, queue_create_info_count),
        20
    );
    assert_eq!(
        core::mem::offset_of!(AshDeviceCreateInfo, queue_create_info_count),
        20
    );
    assert_eq!(
        core::mem::offset_of!(types::DeviceCreateInfo, p_queue_create_infos),
        24
    );
    assert_eq!(
        core::mem::offset_of!(AshDeviceCreateInfo, p_queue_create_infos),
        24
    );
    assert_eq!(
        core::mem::offset_of!(types::DeviceCreateInfo, enabled_layer_count),
        32
    );
    assert_eq!(
        core::mem::offset_of!(AshDeviceCreateInfo, enabled_layer_count),
        32
    );
    assert_eq!(
        core::mem::offset_of!(types::DeviceCreateInfo, pp_enabled_layer_names),
        40
    );
    assert_eq!(
        core::mem::offset_of!(AshDeviceCreateInfo, pp_enabled_layer_names),
        40
    );
    assert_eq!(
        core::mem::offset_of!(types::DeviceCreateInfo, enabled_extension_count),
        48
    );
    assert_eq!(
        core::mem::offset_of!(AshDeviceCreateInfo, enabled_extension_count),
        48
    );
    assert_eq!(
        core::mem::offset_of!(types::DeviceCreateInfo, pp_enabled_extension_names),
        56
    );
    assert_eq!(
        core::mem::offset_of!(AshDeviceCreateInfo, pp_enabled_extension_names),
        56
    );
    assert_eq!(
        core::mem::offset_of!(types::DeviceCreateInfo, p_enabled_features),
        64
    );
    assert_eq!(
        core::mem::offset_of!(AshDeviceCreateInfo, p_enabled_features),
        64
    );
    // SubmitInfo (pinned size 72, align 8)
    assert_eq!(core::mem::offset_of!(types::SubmitInfo, s_type), 0);
    assert_eq!(core::mem::offset_of!(AshSubmitInfo, s_type), 0);
    assert_eq!(core::mem::offset_of!(types::SubmitInfo, p_next), 8);
    assert_eq!(core::mem::offset_of!(AshSubmitInfo, p_next), 8);
    assert_eq!(
        core::mem::offset_of!(types::SubmitInfo, wait_semaphore_count),
        16
    );
    assert_eq!(
        core::mem::offset_of!(AshSubmitInfo, wait_semaphore_count),
        16
    );
    assert_eq!(
        core::mem::offset_of!(types::SubmitInfo, p_wait_semaphores),
        24
    );
    assert_eq!(core::mem::offset_of!(AshSubmitInfo, p_wait_semaphores), 24);
    assert_eq!(
        core::mem::offset_of!(types::SubmitInfo, p_wait_dst_stage_mask),
        32
    );
    assert_eq!(
        core::mem::offset_of!(AshSubmitInfo, p_wait_dst_stage_mask),
        32
    );
    assert_eq!(
        core::mem::offset_of!(types::SubmitInfo, command_buffer_count),
        40
    );
    assert_eq!(
        core::mem::offset_of!(AshSubmitInfo, command_buffer_count),
        40
    );
    assert_eq!(
        core::mem::offset_of!(types::SubmitInfo, p_command_buffers),
        48
    );
    assert_eq!(core::mem::offset_of!(AshSubmitInfo, p_command_buffers), 48);
    assert_eq!(
        core::mem::offset_of!(types::SubmitInfo, signal_semaphore_count),
        56
    );
    assert_eq!(
        core::mem::offset_of!(AshSubmitInfo, signal_semaphore_count),
        56
    );
    assert_eq!(
        core::mem::offset_of!(types::SubmitInfo, p_signal_semaphores),
        64
    );
    assert_eq!(
        core::mem::offset_of!(AshSubmitInfo, p_signal_semaphores),
        64
    );
    // ImageMemoryBarrier (pinned size 72, align 8)
    assert_eq!(core::mem::offset_of!(types::ImageMemoryBarrier, s_type), 0);
    assert_eq!(core::mem::offset_of!(AshImageMemoryBarrier, s_type), 0);
    assert_eq!(core::mem::offset_of!(types::ImageMemoryBarrier, p_next), 8);
    assert_eq!(core::mem::offset_of!(AshImageMemoryBarrier, p_next), 8);
    assert_eq!(
        core::mem::offset_of!(types::ImageMemoryBarrier, src_access_mask),
        16
    );
    assert_eq!(
        core::mem::offset_of!(AshImageMemoryBarrier, src_access_mask),
        16
    );
    assert_eq!(
        core::mem::offset_of!(types::ImageMemoryBarrier, dst_access_mask),
        20
    );
    assert_eq!(
        core::mem::offset_of!(AshImageMemoryBarrier, dst_access_mask),
        20
    );
    assert_eq!(
        core::mem::offset_of!(types::ImageMemoryBarrier, old_layout),
        24
    );
    assert_eq!(core::mem::offset_of!(AshImageMemoryBarrier, old_layout), 24);
    assert_eq!(
        core::mem::offset_of!(types::ImageMemoryBarrier, new_layout),
        28
    );
    assert_eq!(core::mem::offset_of!(AshImageMemoryBarrier, new_layout), 28);
    assert_eq!(
        core::mem::offset_of!(types::ImageMemoryBarrier, src_queue_family_index),
        32
    );
    assert_eq!(
        core::mem::offset_of!(AshImageMemoryBarrier, src_queue_family_index),
        32
    );
    assert_eq!(
        core::mem::offset_of!(types::ImageMemoryBarrier, dst_queue_family_index),
        36
    );
    assert_eq!(
        core::mem::offset_of!(AshImageMemoryBarrier, dst_queue_family_index),
        36
    );
    assert_eq!(core::mem::offset_of!(types::ImageMemoryBarrier, image), 40);
    assert_eq!(core::mem::offset_of!(AshImageMemoryBarrier, image), 40);
    assert_eq!(
        core::mem::offset_of!(types::ImageMemoryBarrier, subresource_range),
        48
    );
    assert_eq!(
        core::mem::offset_of!(AshImageMemoryBarrier, subresource_range),
        48
    );
    // BufferImageCopy (pinned size 56, align 8)
    assert_eq!(
        core::mem::offset_of!(types::BufferImageCopy, buffer_offset),
        0
    );
    assert_eq!(core::mem::offset_of!(vk::BufferImageCopy, buffer_offset), 0);
    assert_eq!(
        core::mem::offset_of!(types::BufferImageCopy, buffer_row_length),
        8
    );
    assert_eq!(
        core::mem::offset_of!(vk::BufferImageCopy, buffer_row_length),
        8
    );
    assert_eq!(
        core::mem::offset_of!(types::BufferImageCopy, buffer_image_height),
        12
    );
    assert_eq!(
        core::mem::offset_of!(vk::BufferImageCopy, buffer_image_height),
        12
    );
    assert_eq!(
        core::mem::offset_of!(types::BufferImageCopy, image_subresource),
        16
    );
    assert_eq!(
        core::mem::offset_of!(vk::BufferImageCopy, image_subresource),
        16
    );
    assert_eq!(
        core::mem::offset_of!(types::BufferImageCopy, image_offset),
        32
    );
    assert_eq!(core::mem::offset_of!(vk::BufferImageCopy, image_offset), 32);
    assert_eq!(
        core::mem::offset_of!(types::BufferImageCopy, image_extent),
        44
    );
    assert_eq!(core::mem::offset_of!(vk::BufferImageCopy, image_extent), 44);
    // PhysicalDeviceProperties (pinned size 824, align 8)
    assert_eq!(
        core::mem::offset_of!(types::PhysicalDeviceProperties, api_version),
        0
    );
    assert_eq!(
        core::mem::offset_of!(vk::PhysicalDeviceProperties, api_version),
        0
    );
    assert_eq!(
        core::mem::offset_of!(types::PhysicalDeviceProperties, driver_version),
        4
    );
    assert_eq!(
        core::mem::offset_of!(vk::PhysicalDeviceProperties, driver_version),
        4
    );
    assert_eq!(
        core::mem::offset_of!(types::PhysicalDeviceProperties, vendor_id),
        8
    );
    assert_eq!(
        core::mem::offset_of!(vk::PhysicalDeviceProperties, vendor_id),
        8
    );
    assert_eq!(
        core::mem::offset_of!(types::PhysicalDeviceProperties, device_id),
        12
    );
    assert_eq!(
        core::mem::offset_of!(vk::PhysicalDeviceProperties, device_id),
        12
    );
    assert_eq!(
        core::mem::offset_of!(types::PhysicalDeviceProperties, device_type),
        16
    );
    assert_eq!(
        core::mem::offset_of!(vk::PhysicalDeviceProperties, device_type),
        16
    );
    assert_eq!(
        core::mem::offset_of!(types::PhysicalDeviceProperties, device_name),
        20
    );
    assert_eq!(
        core::mem::offset_of!(vk::PhysicalDeviceProperties, device_name),
        20
    );
    assert_eq!(
        core::mem::offset_of!(types::PhysicalDeviceProperties, pipeline_cache_uuid),
        276
    );
    assert_eq!(
        core::mem::offset_of!(vk::PhysicalDeviceProperties, pipeline_cache_uuid),
        276
    );
    assert_eq!(
        core::mem::offset_of!(types::PhysicalDeviceProperties, limits),
        296
    );
    assert_eq!(
        core::mem::offset_of!(vk::PhysicalDeviceProperties, limits),
        296
    );
    assert_eq!(
        core::mem::offset_of!(types::PhysicalDeviceProperties, sparse_properties),
        800
    );
    assert_eq!(
        core::mem::offset_of!(vk::PhysicalDeviceProperties, sparse_properties),
        800
    );
    // DebugUtilsMessengerCreateInfoEXT (pinned size 48, align 8)
    assert_eq!(
        core::mem::offset_of!(types::DebugUtilsMessengerCreateInfoEXT, s_type),
        0
    );
    assert_eq!(
        core::mem::offset_of!(AshDebugUtilsMessengerCreateInfoEXT, s_type),
        0
    );
    assert_eq!(
        core::mem::offset_of!(types::DebugUtilsMessengerCreateInfoEXT, p_next),
        8
    );
    assert_eq!(
        core::mem::offset_of!(AshDebugUtilsMessengerCreateInfoEXT, p_next),
        8
    );
    assert_eq!(
        core::mem::offset_of!(types::DebugUtilsMessengerCreateInfoEXT, flags),
        16
    );
    assert_eq!(
        core::mem::offset_of!(AshDebugUtilsMessengerCreateInfoEXT, flags),
        16
    );
    assert_eq!(
        core::mem::offset_of!(types::DebugUtilsMessengerCreateInfoEXT, message_severity),
        20
    );
    assert_eq!(
        core::mem::offset_of!(AshDebugUtilsMessengerCreateInfoEXT, message_severity),
        20
    );
    assert_eq!(
        core::mem::offset_of!(types::DebugUtilsMessengerCreateInfoEXT, message_type),
        24
    );
    assert_eq!(
        core::mem::offset_of!(AshDebugUtilsMessengerCreateInfoEXT, message_type),
        24
    );
    assert_eq!(
        core::mem::offset_of!(types::DebugUtilsMessengerCreateInfoEXT, pfn_user_callback),
        32
    );
    assert_eq!(
        core::mem::offset_of!(AshDebugUtilsMessengerCreateInfoEXT, pfn_user_callback),
        32
    );
    assert_eq!(
        core::mem::offset_of!(types::DebugUtilsMessengerCreateInfoEXT, p_user_data),
        40
    );
    assert_eq!(
        core::mem::offset_of!(AshDebugUtilsMessengerCreateInfoEXT, p_user_data),
        40
    );
    // SwapchainCreateInfoKHR (pinned size 104, align 8)
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, s_type),
        0
    );
    assert_eq!(core::mem::offset_of!(AshSwapchainCreateInfoKHR, s_type), 0);
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, p_next),
        8
    );
    assert_eq!(core::mem::offset_of!(AshSwapchainCreateInfoKHR, p_next), 8);
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, flags),
        16
    );
    assert_eq!(core::mem::offset_of!(AshSwapchainCreateInfoKHR, flags), 16);
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, surface),
        24
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, surface),
        24
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, min_image_count),
        32
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, min_image_count),
        32
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, image_format),
        36
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, image_format),
        36
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, image_color_space),
        40
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, image_color_space),
        40
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, image_extent),
        44
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, image_extent),
        44
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, image_array_layers),
        52
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, image_array_layers),
        52
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, image_usage),
        56
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, image_usage),
        56
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, image_sharing_mode),
        60
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, image_sharing_mode),
        60
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, queue_family_index_count),
        64
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, queue_family_index_count),
        64
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, p_queue_family_indices),
        72
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, p_queue_family_indices),
        72
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, pre_transform),
        80
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, pre_transform),
        80
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, composite_alpha),
        84
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, composite_alpha),
        84
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, present_mode),
        88
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, present_mode),
        88
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, clipped),
        92
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, clipped),
        92
    );
    assert_eq!(
        core::mem::offset_of!(types::SwapchainCreateInfoKHR, old_swapchain),
        96
    );
    assert_eq!(
        core::mem::offset_of!(AshSwapchainCreateInfoKHR, old_swapchain),
        96
    );
}

/// Value parity for every named constant the measured surface reads:
/// our value == ash's value (both were already verified against the
/// registry at generation; this pins them at runtime too).
#[test]
fn named_constant_value_parity() {
    assert_eq!(
        types::AccessFlags::COLOR_ATTACHMENT_WRITE.as_raw(),
        vk::AccessFlags::COLOR_ATTACHMENT_WRITE.as_raw(),
        "AccessFlags::COLOR_ATTACHMENT_WRITE"
    );
    assert_eq!(
        types::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE.as_raw(),
        vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE.as_raw(),
        "AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE"
    );
    assert_eq!(
        types::AccessFlags::HOST_READ.as_raw(),
        vk::AccessFlags::HOST_READ.as_raw(),
        "AccessFlags::HOST_READ"
    );
    assert_eq!(
        types::AccessFlags::SHADER_READ.as_raw(),
        vk::AccessFlags::SHADER_READ.as_raw(),
        "AccessFlags::SHADER_READ"
    );
    assert_eq!(
        types::AccessFlags::TRANSFER_READ.as_raw(),
        vk::AccessFlags::TRANSFER_READ.as_raw(),
        "AccessFlags::TRANSFER_READ"
    );
    assert_eq!(
        types::AccessFlags::TRANSFER_WRITE.as_raw(),
        vk::AccessFlags::TRANSFER_WRITE.as_raw(),
        "AccessFlags::TRANSFER_WRITE"
    );
    assert_eq!(
        types::AttachmentLoadOp::CLEAR.as_raw(),
        vk::AttachmentLoadOp::CLEAR.as_raw(),
        "AttachmentLoadOp::CLEAR"
    );
    assert_eq!(
        types::AttachmentLoadOp::DONT_CARE.as_raw(),
        vk::AttachmentLoadOp::DONT_CARE.as_raw(),
        "AttachmentLoadOp::DONT_CARE"
    );
    assert_eq!(
        types::AttachmentStoreOp::DONT_CARE.as_raw(),
        vk::AttachmentStoreOp::DONT_CARE.as_raw(),
        "AttachmentStoreOp::DONT_CARE"
    );
    assert_eq!(
        types::AttachmentStoreOp::STORE.as_raw(),
        vk::AttachmentStoreOp::STORE.as_raw(),
        "AttachmentStoreOp::STORE"
    );
    assert_eq!(
        types::BlendFactor::ONE.as_raw(),
        vk::BlendFactor::ONE.as_raw(),
        "BlendFactor::ONE"
    );
    assert_eq!(
        types::BlendFactor::ONE_MINUS_SRC_ALPHA.as_raw(),
        vk::BlendFactor::ONE_MINUS_SRC_ALPHA.as_raw(),
        "BlendFactor::ONE_MINUS_SRC_ALPHA"
    );
    assert_eq!(
        types::BlendFactor::SRC_ALPHA.as_raw(),
        vk::BlendFactor::SRC_ALPHA.as_raw(),
        "BlendFactor::SRC_ALPHA"
    );
    assert_eq!(
        types::BlendFactor::ZERO.as_raw(),
        vk::BlendFactor::ZERO.as_raw(),
        "BlendFactor::ZERO"
    );
    assert_eq!(
        types::BlendOp::ADD.as_raw(),
        vk::BlendOp::ADD.as_raw(),
        "BlendOp::ADD"
    );
    assert_eq!(
        types::BorderColor::FLOAT_OPAQUE_WHITE.as_raw(),
        vk::BorderColor::FLOAT_OPAQUE_WHITE.as_raw(),
        "BorderColor::FLOAT_OPAQUE_WHITE"
    );
    assert_eq!(
        types::BufferUsageFlags::INDEX_BUFFER.as_raw(),
        vk::BufferUsageFlags::INDEX_BUFFER.as_raw(),
        "BufferUsageFlags::INDEX_BUFFER"
    );
    assert_eq!(
        types::BufferUsageFlags::INDIRECT_BUFFER.as_raw(),
        vk::BufferUsageFlags::INDIRECT_BUFFER.as_raw(),
        "BufferUsageFlags::INDIRECT_BUFFER"
    );
    assert_eq!(
        types::BufferUsageFlags::STORAGE_BUFFER.as_raw(),
        vk::BufferUsageFlags::STORAGE_BUFFER.as_raw(),
        "BufferUsageFlags::STORAGE_BUFFER"
    );
    assert_eq!(
        types::BufferUsageFlags::TRANSFER_DST.as_raw(),
        vk::BufferUsageFlags::TRANSFER_DST.as_raw(),
        "BufferUsageFlags::TRANSFER_DST"
    );
    assert_eq!(
        types::BufferUsageFlags::TRANSFER_SRC.as_raw(),
        vk::BufferUsageFlags::TRANSFER_SRC.as_raw(),
        "BufferUsageFlags::TRANSFER_SRC"
    );
    assert_eq!(
        types::BufferUsageFlags::UNIFORM_BUFFER.as_raw(),
        vk::BufferUsageFlags::UNIFORM_BUFFER.as_raw(),
        "BufferUsageFlags::UNIFORM_BUFFER"
    );
    assert_eq!(
        types::BufferUsageFlags::VERTEX_BUFFER.as_raw(),
        vk::BufferUsageFlags::VERTEX_BUFFER.as_raw(),
        "BufferUsageFlags::VERTEX_BUFFER"
    );
    assert_eq!(
        types::ColorComponentFlags::RGBA.as_raw(),
        vk::ColorComponentFlags::RGBA.as_raw(),
        "ColorComponentFlags::RGBA"
    );
    assert_eq!(
        types::ColorSpaceKHR::SRGB_NONLINEAR.as_raw(),
        vk::ColorSpaceKHR::SRGB_NONLINEAR.as_raw(),
        "ColorSpaceKHR::SRGB_NONLINEAR"
    );
    assert_eq!(
        types::CommandBufferLevel::PRIMARY.as_raw(),
        vk::CommandBufferLevel::PRIMARY.as_raw(),
        "CommandBufferLevel::PRIMARY"
    );
    assert_eq!(
        types::CommandBufferUsageFlags::ONE_TIME_SUBMIT.as_raw(),
        vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT.as_raw(),
        "CommandBufferUsageFlags::ONE_TIME_SUBMIT"
    );
    assert_eq!(
        types::CommandPoolCreateFlags::RESET_COMMAND_BUFFER.as_raw(),
        vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER.as_raw(),
        "CommandPoolCreateFlags::RESET_COMMAND_BUFFER"
    );
    assert_eq!(
        types::CompareOp::EQUAL.as_raw(),
        vk::CompareOp::EQUAL.as_raw(),
        "CompareOp::EQUAL"
    );
    assert_eq!(
        types::CompareOp::LESS.as_raw(),
        vk::CompareOp::LESS.as_raw(),
        "CompareOp::LESS"
    );
    assert_eq!(
        types::CompositeAlphaFlagsKHR::OPAQUE.as_raw(),
        vk::CompositeAlphaFlagsKHR::OPAQUE.as_raw(),
        "CompositeAlphaFlagsKHR::OPAQUE"
    );
    assert_eq!(
        types::CullModeFlags::BACK.as_raw(),
        vk::CullModeFlags::BACK.as_raw(),
        "CullModeFlags::BACK"
    );
    assert_eq!(
        types::CullModeFlags::NONE.as_raw(),
        vk::CullModeFlags::NONE.as_raw(),
        "CullModeFlags::NONE"
    );
    assert_eq!(
        types::DebugUtilsMessageSeverityFlagsEXT::ERROR.as_raw(),
        vk::DebugUtilsMessageSeverityFlagsEXT::ERROR.as_raw(),
        "DebugUtilsMessageSeverityFlagsEXT::ERROR"
    );
    assert_eq!(
        types::DebugUtilsMessageSeverityFlagsEXT::WARNING.as_raw(),
        vk::DebugUtilsMessageSeverityFlagsEXT::WARNING.as_raw(),
        "DebugUtilsMessageSeverityFlagsEXT::WARNING"
    );
    assert_eq!(
        types::DebugUtilsMessageTypeFlagsEXT::GENERAL.as_raw(),
        vk::DebugUtilsMessageTypeFlagsEXT::GENERAL.as_raw(),
        "DebugUtilsMessageTypeFlagsEXT::GENERAL"
    );
    assert_eq!(
        types::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE.as_raw(),
        vk::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE.as_raw(),
        "DebugUtilsMessageTypeFlagsEXT::PERFORMANCE"
    );
    assert_eq!(
        types::DebugUtilsMessageTypeFlagsEXT::VALIDATION.as_raw(),
        vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION.as_raw(),
        "DebugUtilsMessageTypeFlagsEXT::VALIDATION"
    );
    assert_eq!(
        types::DescriptorType::COMBINED_IMAGE_SAMPLER.as_raw(),
        vk::DescriptorType::COMBINED_IMAGE_SAMPLER.as_raw(),
        "DescriptorType::COMBINED_IMAGE_SAMPLER"
    );
    assert_eq!(
        types::DescriptorType::SAMPLED_IMAGE.as_raw(),
        vk::DescriptorType::SAMPLED_IMAGE.as_raw(),
        "DescriptorType::SAMPLED_IMAGE"
    );
    assert_eq!(
        types::DescriptorType::SAMPLER.as_raw(),
        vk::DescriptorType::SAMPLER.as_raw(),
        "DescriptorType::SAMPLER"
    );
    assert_eq!(
        types::DescriptorType::STORAGE_BUFFER_DYNAMIC.as_raw(),
        vk::DescriptorType::STORAGE_BUFFER_DYNAMIC.as_raw(),
        "DescriptorType::STORAGE_BUFFER_DYNAMIC"
    );
    assert_eq!(
        types::DescriptorType::UNIFORM_BUFFER.as_raw(),
        vk::DescriptorType::UNIFORM_BUFFER.as_raw(),
        "DescriptorType::UNIFORM_BUFFER"
    );
    assert_eq!(
        types::DescriptorType::UNIFORM_BUFFER_DYNAMIC.as_raw(),
        vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC.as_raw(),
        "DescriptorType::UNIFORM_BUFFER_DYNAMIC"
    );
    assert_eq!(
        types::DynamicState::SCISSOR.as_raw(),
        vk::DynamicState::SCISSOR.as_raw(),
        "DynamicState::SCISSOR"
    );
    assert_eq!(
        types::DynamicState::VIEWPORT.as_raw(),
        vk::DynamicState::VIEWPORT.as_raw(),
        "DynamicState::VIEWPORT"
    );
    assert_eq!(
        types::FenceCreateFlags::SIGNALED.as_raw(),
        vk::FenceCreateFlags::SIGNALED.as_raw(),
        "FenceCreateFlags::SIGNALED"
    );
    assert_eq!(
        types::Filter::LINEAR.as_raw(),
        vk::Filter::LINEAR.as_raw(),
        "Filter::LINEAR"
    );
    assert_eq!(
        types::Filter::NEAREST.as_raw(),
        vk::Filter::NEAREST.as_raw(),
        "Filter::NEAREST"
    );
    assert_eq!(
        types::Format::A8B8G8R8_SRGB_PACK32.as_raw(),
        vk::Format::A8B8G8R8_SRGB_PACK32.as_raw(),
        "Format::A8B8G8R8_SRGB_PACK32"
    );
    assert_eq!(
        types::Format::A8B8G8R8_UNORM_PACK32.as_raw(),
        vk::Format::A8B8G8R8_UNORM_PACK32.as_raw(),
        "Format::A8B8G8R8_UNORM_PACK32"
    );
    assert_eq!(
        types::Format::B8G8R8A8_SNORM.as_raw(),
        vk::Format::B8G8R8A8_SNORM.as_raw(),
        "Format::B8G8R8A8_SNORM"
    );
    assert_eq!(
        types::Format::B8G8R8A8_SRGB.as_raw(),
        vk::Format::B8G8R8A8_SRGB.as_raw(),
        "Format::B8G8R8A8_SRGB"
    );
    assert_eq!(
        types::Format::B8G8R8A8_UNORM.as_raw(),
        vk::Format::B8G8R8A8_UNORM.as_raw(),
        "Format::B8G8R8A8_UNORM"
    );
    assert_eq!(
        types::Format::D16_UNORM.as_raw(),
        vk::Format::D16_UNORM.as_raw(),
        "Format::D16_UNORM"
    );
    assert_eq!(
        types::Format::D24_UNORM_S8_UINT.as_raw(),
        vk::Format::D24_UNORM_S8_UINT.as_raw(),
        "Format::D24_UNORM_S8_UINT"
    );
    assert_eq!(
        types::Format::D32_SFLOAT.as_raw(),
        vk::Format::D32_SFLOAT.as_raw(),
        "Format::D32_SFLOAT"
    );
    assert_eq!(
        types::Format::R16G16B16A16_SFLOAT.as_raw(),
        vk::Format::R16G16B16A16_SFLOAT.as_raw(),
        "Format::R16G16B16A16_SFLOAT"
    );
    assert_eq!(
        types::Format::R16G16B16A16_UNORM.as_raw(),
        vk::Format::R16G16B16A16_UNORM.as_raw(),
        "Format::R16G16B16A16_UNORM"
    );
    assert_eq!(
        types::Format::R32G32B32A32_SFLOAT.as_raw(),
        vk::Format::R32G32B32A32_SFLOAT.as_raw(),
        "Format::R32G32B32A32_SFLOAT"
    );
    assert_eq!(
        types::Format::R32G32B32A32_UINT.as_raw(),
        vk::Format::R32G32B32A32_UINT.as_raw(),
        "Format::R32G32B32A32_UINT"
    );
    assert_eq!(
        types::Format::R32G32B32_SFLOAT.as_raw(),
        vk::Format::R32G32B32_SFLOAT.as_raw(),
        "Format::R32G32B32_SFLOAT"
    );
    assert_eq!(
        types::Format::R32G32_SFLOAT.as_raw(),
        vk::Format::R32G32_SFLOAT.as_raw(),
        "Format::R32G32_SFLOAT"
    );
    assert_eq!(
        types::Format::R5G6B5_UNORM_PACK16.as_raw(),
        vk::Format::R5G6B5_UNORM_PACK16.as_raw(),
        "Format::R5G6B5_UNORM_PACK16"
    );
    assert_eq!(
        types::Format::R8G8B8A8_SRGB.as_raw(),
        vk::Format::R8G8B8A8_SRGB.as_raw(),
        "Format::R8G8B8A8_SRGB"
    );
    assert_eq!(
        types::Format::R8G8B8A8_UNORM.as_raw(),
        vk::Format::R8G8B8A8_UNORM.as_raw(),
        "Format::R8G8B8A8_UNORM"
    );
    assert_eq!(
        types::Format::R8_UNORM.as_raw(),
        vk::Format::R8_UNORM.as_raw(),
        "Format::R8_UNORM"
    );
    assert_eq!(
        types::Format::UNDEFINED.as_raw(),
        vk::Format::UNDEFINED.as_raw(),
        "Format::UNDEFINED"
    );
    assert_eq!(
        types::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT.as_raw(),
        vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT.as_raw(),
        "FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT"
    );
    assert_eq!(
        types::FrontFace::CLOCKWISE.as_raw(),
        vk::FrontFace::CLOCKWISE.as_raw(),
        "FrontFace::CLOCKWISE"
    );
    assert_eq!(
        types::FrontFace::COUNTER_CLOCKWISE.as_raw(),
        vk::FrontFace::COUNTER_CLOCKWISE.as_raw(),
        "FrontFace::COUNTER_CLOCKWISE"
    );
    assert_eq!(
        types::ImageAspectFlags::COLOR.as_raw(),
        vk::ImageAspectFlags::COLOR.as_raw(),
        "ImageAspectFlags::COLOR"
    );
    assert_eq!(
        types::ImageAspectFlags::DEPTH.as_raw(),
        vk::ImageAspectFlags::DEPTH.as_raw(),
        "ImageAspectFlags::DEPTH"
    );
    assert_eq!(
        types::ImageAspectFlags::STENCIL.as_raw(),
        vk::ImageAspectFlags::STENCIL.as_raw(),
        "ImageAspectFlags::STENCIL"
    );
    assert_eq!(
        types::ImageLayout::COLOR_ATTACHMENT_OPTIMAL.as_raw(),
        vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL.as_raw(),
        "ImageLayout::COLOR_ATTACHMENT_OPTIMAL"
    );
    assert_eq!(
        types::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL.as_raw(),
        vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL.as_raw(),
        "ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL"
    );
    assert_eq!(
        types::ImageLayout::PRESENT_SRC_KHR.as_raw(),
        vk::ImageLayout::PRESENT_SRC_KHR.as_raw(),
        "ImageLayout::PRESENT_SRC_KHR"
    );
    assert_eq!(
        types::ImageLayout::SHADER_READ_ONLY_OPTIMAL.as_raw(),
        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL.as_raw(),
        "ImageLayout::SHADER_READ_ONLY_OPTIMAL"
    );
    assert_eq!(
        types::ImageLayout::TRANSFER_DST_OPTIMAL.as_raw(),
        vk::ImageLayout::TRANSFER_DST_OPTIMAL.as_raw(),
        "ImageLayout::TRANSFER_DST_OPTIMAL"
    );
    assert_eq!(
        types::ImageLayout::TRANSFER_SRC_OPTIMAL.as_raw(),
        vk::ImageLayout::TRANSFER_SRC_OPTIMAL.as_raw(),
        "ImageLayout::TRANSFER_SRC_OPTIMAL"
    );
    assert_eq!(
        types::ImageLayout::UNDEFINED.as_raw(),
        vk::ImageLayout::UNDEFINED.as_raw(),
        "ImageLayout::UNDEFINED"
    );
    assert_eq!(
        types::ImageTiling::OPTIMAL.as_raw(),
        vk::ImageTiling::OPTIMAL.as_raw(),
        "ImageTiling::OPTIMAL"
    );
    assert_eq!(
        types::ImageType::TYPE_2D.as_raw(),
        vk::ImageType::TYPE_2D.as_raw(),
        "ImageType::TYPE_2D"
    );
    assert_eq!(
        types::ImageUsageFlags::COLOR_ATTACHMENT.as_raw(),
        vk::ImageUsageFlags::COLOR_ATTACHMENT.as_raw(),
        "ImageUsageFlags::COLOR_ATTACHMENT"
    );
    assert_eq!(
        types::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT.as_raw(),
        vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT.as_raw(),
        "ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT"
    );
    assert_eq!(
        types::ImageUsageFlags::SAMPLED.as_raw(),
        vk::ImageUsageFlags::SAMPLED.as_raw(),
        "ImageUsageFlags::SAMPLED"
    );
    assert_eq!(
        types::ImageUsageFlags::TRANSFER_DST.as_raw(),
        vk::ImageUsageFlags::TRANSFER_DST.as_raw(),
        "ImageUsageFlags::TRANSFER_DST"
    );
    assert_eq!(
        types::ImageUsageFlags::TRANSFER_SRC.as_raw(),
        vk::ImageUsageFlags::TRANSFER_SRC.as_raw(),
        "ImageUsageFlags::TRANSFER_SRC"
    );
    assert_eq!(
        types::ImageViewType::TYPE_2D.as_raw(),
        vk::ImageViewType::TYPE_2D.as_raw(),
        "ImageViewType::TYPE_2D"
    );
    assert_eq!(
        types::IndexType::UINT16.as_raw(),
        vk::IndexType::UINT16.as_raw(),
        "IndexType::UINT16"
    );
    assert_eq!(
        types::IndexType::UINT32.as_raw(),
        vk::IndexType::UINT32.as_raw(),
        "IndexType::UINT32"
    );
    assert_eq!(
        types::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR.as_raw(),
        vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR.as_raw(),
        "InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR"
    );
    assert_eq!(
        types::MemoryPropertyFlags::DEVICE_LOCAL.as_raw(),
        vk::MemoryPropertyFlags::DEVICE_LOCAL.as_raw(),
        "MemoryPropertyFlags::DEVICE_LOCAL"
    );
    assert_eq!(
        types::MemoryPropertyFlags::HOST_COHERENT.as_raw(),
        vk::MemoryPropertyFlags::HOST_COHERENT.as_raw(),
        "MemoryPropertyFlags::HOST_COHERENT"
    );
    assert_eq!(
        types::MemoryPropertyFlags::HOST_VISIBLE.as_raw(),
        vk::MemoryPropertyFlags::HOST_VISIBLE.as_raw(),
        "MemoryPropertyFlags::HOST_VISIBLE"
    );
    assert_eq!(
        types::PhysicalDeviceType::CPU.as_raw(),
        vk::PhysicalDeviceType::CPU.as_raw(),
        "PhysicalDeviceType::CPU"
    );
    assert_eq!(
        types::PhysicalDeviceType::DISCRETE_GPU.as_raw(),
        vk::PhysicalDeviceType::DISCRETE_GPU.as_raw(),
        "PhysicalDeviceType::DISCRETE_GPU"
    );
    assert_eq!(
        types::PhysicalDeviceType::INTEGRATED_GPU.as_raw(),
        vk::PhysicalDeviceType::INTEGRATED_GPU.as_raw(),
        "PhysicalDeviceType::INTEGRATED_GPU"
    );
    assert_eq!(
        types::PhysicalDeviceType::VIRTUAL_GPU.as_raw(),
        vk::PhysicalDeviceType::VIRTUAL_GPU.as_raw(),
        "PhysicalDeviceType::VIRTUAL_GPU"
    );
    assert_eq!(
        types::PipelineBindPoint::GRAPHICS.as_raw(),
        vk::PipelineBindPoint::GRAPHICS.as_raw(),
        "PipelineBindPoint::GRAPHICS"
    );
    assert_eq!(
        types::PipelineStageFlags::BOTTOM_OF_PIPE.as_raw(),
        vk::PipelineStageFlags::BOTTOM_OF_PIPE.as_raw(),
        "PipelineStageFlags::BOTTOM_OF_PIPE"
    );
    assert_eq!(
        types::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT.as_raw(),
        vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT.as_raw(),
        "PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT"
    );
    assert_eq!(
        types::PipelineStageFlags::EARLY_FRAGMENT_TESTS.as_raw(),
        vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS.as_raw(),
        "PipelineStageFlags::EARLY_FRAGMENT_TESTS"
    );
    assert_eq!(
        types::PipelineStageFlags::FRAGMENT_SHADER.as_raw(),
        vk::PipelineStageFlags::FRAGMENT_SHADER.as_raw(),
        "PipelineStageFlags::FRAGMENT_SHADER"
    );
    assert_eq!(
        types::PipelineStageFlags::HOST.as_raw(),
        vk::PipelineStageFlags::HOST.as_raw(),
        "PipelineStageFlags::HOST"
    );
    assert_eq!(
        types::PipelineStageFlags::LATE_FRAGMENT_TESTS.as_raw(),
        vk::PipelineStageFlags::LATE_FRAGMENT_TESTS.as_raw(),
        "PipelineStageFlags::LATE_FRAGMENT_TESTS"
    );
    assert_eq!(
        types::PipelineStageFlags::TOP_OF_PIPE.as_raw(),
        vk::PipelineStageFlags::TOP_OF_PIPE.as_raw(),
        "PipelineStageFlags::TOP_OF_PIPE"
    );
    assert_eq!(
        types::PipelineStageFlags::TRANSFER.as_raw(),
        vk::PipelineStageFlags::TRANSFER.as_raw(),
        "PipelineStageFlags::TRANSFER"
    );
    assert_eq!(
        types::PolygonMode::FILL.as_raw(),
        vk::PolygonMode::FILL.as_raw(),
        "PolygonMode::FILL"
    );
    assert_eq!(
        types::PresentModeKHR::FIFO.as_raw(),
        vk::PresentModeKHR::FIFO.as_raw(),
        "PresentModeKHR::FIFO"
    );
    assert_eq!(
        types::PresentModeKHR::FIFO_RELAXED.as_raw(),
        vk::PresentModeKHR::FIFO_RELAXED.as_raw(),
        "PresentModeKHR::FIFO_RELAXED"
    );
    assert_eq!(
        types::PresentModeKHR::IMMEDIATE.as_raw(),
        vk::PresentModeKHR::IMMEDIATE.as_raw(),
        "PresentModeKHR::IMMEDIATE"
    );
    assert_eq!(
        types::PresentModeKHR::MAILBOX.as_raw(),
        vk::PresentModeKHR::MAILBOX.as_raw(),
        "PresentModeKHR::MAILBOX"
    );
    assert_eq!(
        types::PrimitiveTopology::TRIANGLE_LIST.as_raw(),
        vk::PrimitiveTopology::TRIANGLE_LIST.as_raw(),
        "PrimitiveTopology::TRIANGLE_LIST"
    );
    assert_eq!(
        types::QueryResultFlags::TYPE_64.as_raw(),
        vk::QueryResultFlags::TYPE_64.as_raw(),
        "QueryResultFlags::TYPE_64"
    );
    assert_eq!(
        types::QueryResultFlags::WAIT.as_raw(),
        vk::QueryResultFlags::WAIT.as_raw(),
        "QueryResultFlags::WAIT"
    );
    assert_eq!(
        types::QueryType::TIMESTAMP.as_raw(),
        vk::QueryType::TIMESTAMP.as_raw(),
        "QueryType::TIMESTAMP"
    );
    assert_eq!(
        types::QueueFlags::GRAPHICS.as_raw(),
        vk::QueueFlags::GRAPHICS.as_raw(),
        "QueueFlags::GRAPHICS"
    );
    assert_eq!(
        types::SampleCountFlags::TYPE_1.as_raw(),
        vk::SampleCountFlags::TYPE_1.as_raw(),
        "SampleCountFlags::TYPE_1"
    );
    assert_eq!(
        types::SamplerAddressMode::CLAMP_TO_BORDER.as_raw(),
        vk::SamplerAddressMode::CLAMP_TO_BORDER.as_raw(),
        "SamplerAddressMode::CLAMP_TO_BORDER"
    );
    assert_eq!(
        types::SamplerAddressMode::CLAMP_TO_EDGE.as_raw(),
        vk::SamplerAddressMode::CLAMP_TO_EDGE.as_raw(),
        "SamplerAddressMode::CLAMP_TO_EDGE"
    );
    assert_eq!(
        types::SamplerAddressMode::REPEAT.as_raw(),
        vk::SamplerAddressMode::REPEAT.as_raw(),
        "SamplerAddressMode::REPEAT"
    );
    assert_eq!(
        types::SamplerMipmapMode::LINEAR.as_raw(),
        vk::SamplerMipmapMode::LINEAR.as_raw(),
        "SamplerMipmapMode::LINEAR"
    );
    assert_eq!(
        types::SamplerMipmapMode::NEAREST.as_raw(),
        vk::SamplerMipmapMode::NEAREST.as_raw(),
        "SamplerMipmapMode::NEAREST"
    );
    assert_eq!(
        types::ShaderStageFlags::FRAGMENT.as_raw(),
        vk::ShaderStageFlags::FRAGMENT.as_raw(),
        "ShaderStageFlags::FRAGMENT"
    );
    assert_eq!(
        types::ShaderStageFlags::VERTEX.as_raw(),
        vk::ShaderStageFlags::VERTEX.as_raw(),
        "ShaderStageFlags::VERTEX"
    );
    assert_eq!(
        types::SharingMode::EXCLUSIVE.as_raw(),
        vk::SharingMode::EXCLUSIVE.as_raw(),
        "SharingMode::EXCLUSIVE"
    );
    assert_eq!(
        types::SubpassContents::INLINE.as_raw(),
        vk::SubpassContents::INLINE.as_raw(),
        "SubpassContents::INLINE"
    );
    assert_eq!(
        types::ValidationFeatureEnableEXT::SYNCHRONIZATION_VALIDATION.as_raw(),
        vk::ValidationFeatureEnableEXT::SYNCHRONIZATION_VALIDATION.as_raw(),
        "ValidationFeatureEnableEXT::SYNCHRONIZATION_VALIDATION"
    );
    assert_eq!(
        types::VertexInputRate::INSTANCE.as_raw(),
        vk::VertexInputRate::INSTANCE.as_raw(),
        "VertexInputRate::INSTANCE"
    );
    assert_eq!(
        types::VertexInputRate::VERTEX.as_raw(),
        vk::VertexInputRate::VERTEX.as_raw(),
        "VertexInputRate::VERTEX"
    );
    assert_eq!(
        types::Result::SUCCESS.as_raw(),
        vk::Result::SUCCESS.as_raw(),
        "Result::SUCCESS"
    );
    assert_eq!(
        types::Result::NOT_READY.as_raw(),
        vk::Result::NOT_READY.as_raw(),
        "Result::NOT_READY"
    );
    assert_eq!(
        types::Result::TIMEOUT.as_raw(),
        vk::Result::TIMEOUT.as_raw(),
        "Result::TIMEOUT"
    );
    assert_eq!(
        types::Result::SUBOPTIMAL_KHR.as_raw(),
        vk::Result::SUBOPTIMAL_KHR.as_raw(),
        "Result::SUBOPTIMAL_KHR"
    );
    assert_eq!(
        types::Result::INCOMPLETE.as_raw(),
        vk::Result::INCOMPLETE.as_raw(),
        "Result::INCOMPLETE"
    );
    assert_eq!(
        types::Result::ERROR_OUT_OF_DEVICE_MEMORY.as_raw(),
        vk::Result::ERROR_OUT_OF_DEVICE_MEMORY.as_raw(),
        "Result::ERROR_OUT_OF_DEVICE_MEMORY"
    );
    assert_eq!(
        types::Result::ERROR_INITIALIZATION_FAILED.as_raw(),
        vk::Result::ERROR_INITIALIZATION_FAILED.as_raw(),
        "Result::ERROR_INITIALIZATION_FAILED"
    );
    assert_eq!(
        types::Result::ERROR_DEVICE_LOST.as_raw(),
        vk::Result::ERROR_DEVICE_LOST.as_raw(),
        "Result::ERROR_DEVICE_LOST"
    );
    assert_eq!(
        types::Result::ERROR_SURFACE_LOST_KHR.as_raw(),
        vk::Result::ERROR_SURFACE_LOST_KHR.as_raw(),
        "Result::ERROR_SURFACE_LOST_KHR"
    );
    assert_eq!(
        types::Result::ERROR_OUT_OF_DATE_KHR.as_raw(),
        vk::Result::ERROR_OUT_OF_DATE_KHR.as_raw(),
        "Result::ERROR_OUT_OF_DATE_KHR"
    );
}

/// The api-version helpers must reproduce VK_MAKE_API_VERSION semantics
/// bit-for-bit (the renderer requests 1.1 through this exact call).
#[test]
fn api_version_helpers_match_the_registry_packing() {
    assert_eq!(
        types::make_api_version(0, 1, 1, 0),
        vk::make_api_version(0, 1, 1, 0)
    );
    assert_eq!(types::make_api_version(0, 1, 1, 0), 0x0040_1000);
    assert_eq!(
        types::make_api_version(1, 1, 3, 281),
        vk::make_api_version(1, 1, 3, 281)
    );
    for version in [
        types::make_api_version(0, 1, 1, 0),
        types::make_api_version(1, 1, 3, 281),
        0,
    ] {
        assert_eq!(
            types::api_version_major(version),
            vk::api_version_major(version)
        );
        assert_eq!(
            types::api_version_minor(version),
            vk::api_version_minor(version)
        );
        assert_eq!(
            types::api_version_patch(version),
            vk::api_version_patch(version)
        );
        assert_eq!(
            types::api_version_variant(version),
            vk::api_version_variant(version)
        );
    }
}

/// The binding constants the creation path reads.
#[test]
fn binding_constants_parity() {
    assert_eq!(types::FALSE, vk::FALSE);
    assert_eq!(types::TRUE, vk::TRUE);
    assert_eq!(types::QUEUE_FAMILY_IGNORED, vk::QUEUE_FAMILY_IGNORED);
    assert_eq!(types::SUBPASS_EXTERNAL, vk::SUBPASS_EXTERNAL);
    assert_eq!(
        types::MAX_EXTENSION_NAME_SIZE as usize,
        vk::MAX_EXTENSION_NAME_SIZE
    );
    assert_eq!(
        types::MAX_PHYSICAL_DEVICE_NAME_SIZE as usize,
        vk::MAX_PHYSICAL_DEVICE_NAME_SIZE
    );
    assert_eq!(types::UUID_SIZE as usize, vk::UUID_SIZE);
    assert_eq!(types::MAX_MEMORY_TYPES as usize, vk::MAX_MEMORY_TYPES);
    assert_eq!(types::MAX_MEMORY_HEAPS as usize, vk::MAX_MEMORY_HEAPS);
}

/// Handle null/raw roundtrips and the null-comparison discipline the
/// context's partial-init ladder depends on (messenger != null).
#[test]
fn handle_null_and_raw_roundtrip() {
    let fence = types::Fence::from_raw(7);
    assert_eq!(fence.as_raw(), 7);
    assert!(!fence.is_null());
    assert!(types::Fence::null().is_null());
    assert_eq!(types::Fence::null().as_raw(), vk::Fence::null().as_raw());
    let messenger = types::DebugUtilsMessengerEXT::null();
    assert!(messenger.is_null());
    assert_eq!(
        messenger.as_raw(),
        vk::DebugUtilsMessengerEXT::null().as_raw()
    );
    let device = types::Device::from_raw(0xdead_beef);
    assert_eq!(device.as_raw(), 0xdead_beef);
    assert!(!device.is_null());
    assert_eq!(types::Device::null().as_raw(), vk::Device::null().as_raw());
}

/// Result's Debug must print ash's exact variant names — the refusal
/// messages format it with `{result:?}` at vulkan.rs's choke point.
#[test]
fn result_debug_names_match_ash() {
    assert_eq!(format!("{:?}", types::Result::SUCCESS), "SUCCESS");
    assert_eq!(format!("{:?}", types::Result::NOT_READY), "NOT_READY");
    assert_eq!(format!("{:?}", types::Result::TIMEOUT), "TIMEOUT");
    assert_eq!(
        format!("{:?}", types::Result::SUBOPTIMAL_KHR),
        "SUBOPTIMAL_KHR"
    );
    assert_eq!(format!("{:?}", types::Result::INCOMPLETE), "INCOMPLETE");
    assert_eq!(
        format!("{:?}", types::Result::ERROR_OUT_OF_DEVICE_MEMORY),
        "ERROR_OUT_OF_DEVICE_MEMORY"
    );
    assert_eq!(
        format!("{:?}", types::Result::ERROR_INITIALIZATION_FAILED),
        "ERROR_INITIALIZATION_FAILED"
    );
    assert_eq!(
        format!("{:?}", types::Result::ERROR_DEVICE_LOST),
        "ERROR_DEVICE_LOST"
    );
    assert_eq!(
        format!("{:?}", types::Result::ERROR_SURFACE_LOST_KHR),
        "ERROR_SURFACE_LOST_KHR"
    );
    assert_eq!(
        format!("{:?}", types::Result::ERROR_OUT_OF_DATE_KHR),
        "ERROR_OUT_OF_DATE_KHR"
    );
}

/// The flags ops the creation path and the validation callback use:
/// OR-composition and the severity contains check (capture.rs).
#[test]
fn flags_ops_semantics() {
    let usage = types::ImageUsageFlags::COLOR_ATTACHMENT | types::ImageUsageFlags::SAMPLED;
    assert!(usage.contains(types::ImageUsageFlags::SAMPLED));
    assert!(usage.contains(types::ImageUsageFlags::COLOR_ATTACHMENT));
    assert!(!usage.contains(types::ImageUsageFlags::TRANSFER_SRC));
    let severity = types::DebugUtilsMessageSeverityFlagsEXT::ERROR
        | types::DebugUtilsMessageSeverityFlagsEXT::WARNING;
    assert!(severity.contains(types::DebugUtilsMessageSeverityFlagsEXT::ERROR));
    assert!(severity.contains(types::DebugUtilsMessageSeverityFlagsEXT::WARNING));
    // a bit outside the requested mask (INFO is 0x10, VERBOSE 0x1 — neither
    // is named by the surface; the check uses a raw outside bit)
    assert!(!severity.contains(types::DebugUtilsMessageSeverityFlagsEXT::from_raw(0x2000)));
    assert_eq!(types::ImageUsageFlags::empty().as_raw(), 0);
}

/// Struct Default must set the registry s_type tag and null the
/// pointers — the construction discipline ash's Defaults established
/// (the creation path builds on it).
#[test]
fn struct_defaults_set_stype_tags_and_null_pointers() {
    let d = types::ApplicationInfo::default();
    assert_eq!(
        d.s_type.as_raw(),
        types::ApplicationInfo::STRUCTURE_TYPE.as_raw()
    );
    assert_eq!(
        d.s_type.as_raw(),
        AshApplicationInfo::default().s_type.as_raw(),
        "ApplicationInfo s_type vs ash"
    );
    assert!(d.p_next.is_null());
    let d = types::InstanceCreateInfo::default();
    assert_eq!(
        d.s_type.as_raw(),
        types::InstanceCreateInfo::STRUCTURE_TYPE.as_raw()
    );
    assert_eq!(
        d.s_type.as_raw(),
        AshInstanceCreateInfo::default().s_type.as_raw(),
        "InstanceCreateInfo s_type vs ash"
    );
    assert!(d.p_next.is_null());
    let d = types::DeviceQueueCreateInfo::default();
    assert_eq!(
        d.s_type.as_raw(),
        types::DeviceQueueCreateInfo::STRUCTURE_TYPE.as_raw()
    );
    assert_eq!(
        d.s_type.as_raw(),
        AshDeviceQueueCreateInfo::default().s_type.as_raw(),
        "DeviceQueueCreateInfo s_type vs ash"
    );
    assert!(d.p_next.is_null());
    let d = types::DeviceCreateInfo::default();
    assert_eq!(
        d.s_type.as_raw(),
        types::DeviceCreateInfo::STRUCTURE_TYPE.as_raw()
    );
    assert_eq!(
        d.s_type.as_raw(),
        AshDeviceCreateInfo::default().s_type.as_raw(),
        "DeviceCreateInfo s_type vs ash"
    );
    assert!(d.p_next.is_null());
    let d = types::SubmitInfo::default();
    assert_eq!(
        d.s_type.as_raw(),
        types::SubmitInfo::STRUCTURE_TYPE.as_raw()
    );
    assert_eq!(
        d.s_type.as_raw(),
        AshSubmitInfo::default().s_type.as_raw(),
        "SubmitInfo s_type vs ash"
    );
    assert!(d.p_next.is_null());
    let d = types::DebugUtilsMessengerCreateInfoEXT::default();
    assert_eq!(
        d.s_type.as_raw(),
        types::DebugUtilsMessengerCreateInfoEXT::STRUCTURE_TYPE.as_raw()
    );
    assert_eq!(
        d.s_type.as_raw(),
        AshDebugUtilsMessengerCreateInfoEXT::default()
            .s_type
            .as_raw(),
        "DebugUtilsMessengerCreateInfoEXT s_type vs ash"
    );
    assert!(d.p_next.is_null());
    let d = types::SwapchainCreateInfoKHR::default();
    assert_eq!(
        d.s_type.as_raw(),
        types::SwapchainCreateInfoKHR::STRUCTURE_TYPE.as_raw()
    );
    assert_eq!(
        d.s_type.as_raw(),
        AshSwapchainCreateInfoKHR::default().s_type.as_raw(),
        "SwapchainCreateInfoKHR s_type vs ash"
    );
    assert!(d.p_next.is_null());
    let d = types::RenderPassBeginInfo::default();
    assert_eq!(
        d.s_type.as_raw(),
        types::RenderPassBeginInfo::STRUCTURE_TYPE.as_raw()
    );
    assert_eq!(
        d.s_type.as_raw(),
        AshRenderPassBeginInfo::default().s_type.as_raw(),
        "RenderPassBeginInfo s_type vs ash"
    );
    assert!(d.p_next.is_null());
    let d = types::WriteDescriptorSet::default();
    assert_eq!(
        d.s_type.as_raw(),
        types::WriteDescriptorSet::STRUCTURE_TYPE.as_raw()
    );
    assert_eq!(
        d.s_type.as_raw(),
        AshWriteDescriptorSet::default().s_type.as_raw(),
        "WriteDescriptorSet s_type vs ash"
    );
    assert!(d.p_next.is_null());
    let app = types::ApplicationInfo::default();
    assert!(app.p_application_name.is_null());
    assert_eq!(app.api_version, 0);
}

/// The union discipline: ClearValue's color arm is 4 floats; the
/// passes build exactly this shape today.
#[test]
fn clear_value_union_layout_and_construction() {
    let value = types::ClearValue {
        color: types::ClearColorValue {
            float32: [0.0, 0.25, 0.5, 1.0],
        },
    };
    // SAFETY: reading the arm that was just written — the union
    // discipline's one legal read.
    let floats = unsafe { value.color.float32 };
    assert_eq!(floats, [0.0, 0.25, 0.5, 1.0]);
    assert_eq!(core::mem::size_of::<types::ClearValue>(), 16);
}

/// The callback PFN shape must be callable as capture.rs's
/// validation_callback is today (signature parity with ash's PFN).
#[test]
fn debug_utils_callback_pfn_signature_shape() {
    fn accepts(_f: types::PFN_vkDebugUtilsMessengerCallbackEXT) {}
    fn accepts_ash(_f: vk::PFN_vkDebugUtilsMessengerCallbackEXT) {}
    // SAFETY: a no-op callback trampoline matching the registry
    // signature — never called, only type-checked against both PFNs.
    unsafe extern "system" fn trampoline(
        _severity: types::DebugUtilsMessageSeverityFlagsEXT,
        _types: types::DebugUtilsMessageTypeFlagsEXT,
        _data: *const types::DebugUtilsMessengerCallbackDataEXT,
        _user: *mut core::ffi::c_void,
    ) -> types::Bool32 {
        types::FALSE
    }
    // SAFETY: as above, on ash's types.
    unsafe extern "system" fn ash_trampoline(
        _severity: vk::DebugUtilsMessageSeverityFlagsEXT,
        _types: vk::DebugUtilsMessageTypeFlagsEXT,
        _data: *const vk::DebugUtilsMessengerCallbackDataEXT,
        _user: *mut core::ffi::c_void,
    ) -> vk::Bool32 {
        vk::FALSE
    }
    accepts(Some(trampoline));
    accepts_ash(Some(ash_trampoline));
}

/// RES-2 (the #263 review BLOCKER's battery — the full ash-parity walk): the
/// renderer's Result Debug adapter (`vulkan::VkResultText`) must reproduce
/// ash 0.38.0+1.3.281's OWN `Debug` for EVERY named result constant — the
/// complete 47-name set, not a sampled subset (the residue sweep's first
/// 37-value pass missed the extension tail and raw-fell 10 codes; this walk
/// makes the class impossible to recur). Retires WITH ash at the final
/// landing (this module's standing fate).
#[test]
fn result_debug_adapter_matches_ash_for_every_named_constant() {
    use crate::vulkan::VkResultText;
    let ash_results: [vk::Result; 47] = [
        vk::Result::SUCCESS,
        vk::Result::NOT_READY,
        vk::Result::TIMEOUT,
        vk::Result::EVENT_SET,
        vk::Result::EVENT_RESET,
        vk::Result::INCOMPLETE,
        vk::Result::ERROR_OUT_OF_HOST_MEMORY,
        vk::Result::ERROR_OUT_OF_DEVICE_MEMORY,
        vk::Result::ERROR_INITIALIZATION_FAILED,
        vk::Result::ERROR_DEVICE_LOST,
        vk::Result::ERROR_MEMORY_MAP_FAILED,
        vk::Result::ERROR_LAYER_NOT_PRESENT,
        vk::Result::ERROR_EXTENSION_NOT_PRESENT,
        vk::Result::ERROR_FEATURE_NOT_PRESENT,
        vk::Result::ERROR_INCOMPATIBLE_DRIVER,
        vk::Result::ERROR_TOO_MANY_OBJECTS,
        vk::Result::ERROR_FORMAT_NOT_SUPPORTED,
        vk::Result::ERROR_FRAGMENTED_POOL,
        vk::Result::ERROR_UNKNOWN,
        vk::Result::ERROR_SURFACE_LOST_KHR,
        vk::Result::ERROR_NATIVE_WINDOW_IN_USE_KHR,
        vk::Result::SUBOPTIMAL_KHR,
        vk::Result::ERROR_OUT_OF_DATE_KHR,
        vk::Result::ERROR_INCOMPATIBLE_DISPLAY_KHR,
        vk::Result::ERROR_VALIDATION_FAILED_EXT,
        vk::Result::ERROR_INVALID_SHADER_NV,
        vk::Result::ERROR_IMAGE_USAGE_NOT_SUPPORTED_KHR,
        vk::Result::ERROR_VIDEO_PICTURE_LAYOUT_NOT_SUPPORTED_KHR,
        vk::Result::ERROR_VIDEO_PROFILE_OPERATION_NOT_SUPPORTED_KHR,
        vk::Result::ERROR_VIDEO_PROFILE_FORMAT_NOT_SUPPORTED_KHR,
        vk::Result::ERROR_VIDEO_PROFILE_CODEC_NOT_SUPPORTED_KHR,
        vk::Result::ERROR_VIDEO_STD_VERSION_NOT_SUPPORTED_KHR,
        vk::Result::ERROR_INVALID_DRM_FORMAT_MODIFIER_PLANE_LAYOUT_EXT,
        vk::Result::ERROR_NOT_PERMITTED_KHR,
        vk::Result::ERROR_FULL_SCREEN_EXCLUSIVE_MODE_LOST_EXT,
        vk::Result::THREAD_IDLE_KHR,
        vk::Result::THREAD_DONE_KHR,
        vk::Result::OPERATION_DEFERRED_KHR,
        vk::Result::OPERATION_NOT_DEFERRED_KHR,
        vk::Result::ERROR_INVALID_VIDEO_STD_PARAMETERS_KHR,
        vk::Result::ERROR_COMPRESSION_EXHAUSTED_EXT,
        vk::Result::INCOMPATIBLE_SHADER_BINARY_EXT,
        vk::Result::ERROR_OUT_OF_POOL_MEMORY,
        vk::Result::ERROR_INVALID_EXTERNAL_HANDLE,
        vk::Result::ERROR_FRAGMENTATION,
        vk::Result::ERROR_INVALID_OPAQUE_CAPTURE_ADDRESS,
        vk::Result::PIPELINE_COMPILE_REQUIRED,
    ];
    for code in ash_results {
        let ash_text = format!("{code:?}");
        let ours = format!("{:?}", VkResultText(types::Result::from_raw(code.as_raw())));
        assert_eq!(
            ours,
            ash_text,
            "raw {} must render ash's own Debug name",
            code.as_raw()
        );
    }
    // The raw-unknown fallback keeps ash's numeric form too.
    let unknown = 123456789i32;
    assert_eq!(
        format!("{:?}", VkResultText(types::Result::from_raw(unknown))),
        format!("{:?}", vk::Result::from_raw(unknown)),
        "unknown codes keep ash's raw-numeric fallback"
    );
}
