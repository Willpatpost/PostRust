# depelim E-5.0 — the ash read-only inventory (the measured used surface)

Owner brief `OWNER-BRIEF-2026-12-05-DEPELIM.md` §9 (E-5.0: read-only, any
time after E-0); rulings row DE-3 gates the E-5.1 design doc and every
implementation lane after it. This document is the measured foundation the
E-5.1 design doc will consume: the FULL used surface of `ash` in
engine-renderer, re-measured by the relay lead at main `2482eea`
(2026-12-06) with the baseline §B.4's own commands.

**The headline: the surface is UNMOVED through the E-1/E-2/E-3 landings.**
Every §B.4 number reproduces exactly (the E-0 baseline was measured at
`bb80fe0`; the font8x8/bytemuck/sha2 eliminations touched renderer files
but never a `vk::`-carrying line — verified by this re-measurement, not
assumed).

Nothing here dispatches anything: no E-5.2..n lane exists before the DE-3
ruling lands in `docs/depelim-rulings.md`.

## 1. The `vk::` surface — 2416 lines / 2474 occurrences / 21 files

| file | lines | occurrences |
|---|---|---|
| `config.rs` | 35 | 35 |
| `descriptors.rs` | 29 | 29 |
| `renderer.rs` | 1 | 1 |
| `scene_description.rs` | 7 | 7 |
| `textures.rs` | 186 | 195 |
| `vulkan/capture.rs` | 51 | 53 |
| `vulkan/context.rs` | 98 | 106 |
| `vulkan/frame.rs` | 145 | 148 |
| `vulkan/passes/corner.rs` | 56 | 59 |
| `vulkan/passes/post_draw.rs` | 405 | 411 |
| `vulkan/passes/proxy_draw.rs` | 64 | 64 |
| `vulkan/passes/reflection_draw.rs` | 258 | 264 |
| `vulkan/passes/scene_record.rs` | 19 | 19 |
| `vulkan/passes/shadow_draw.rs` | 203 | 208 |
| `vulkan/passes/skinned_draw.rs` | 219 | 223 |
| `vulkan/passes/sky_draw.rs` | 47 | 50 |
| `vulkan/pipelines.rs` | 271 | 273 |
| `vulkan/resources.rs` | 73 | 80 |
| `vulkan.rs` | 25 | 25 |
| `vulkan/staging.rs` | 163 | 163 |
| `vulkan/swapchain.rs` | 61 | 61 |

The brief §2's "1,145 refs / 13 files" reconciles exactly as the
non-`passes/` subset: 1145 lines over 13 files (config +
descriptors + renderer + scene_description + textures + capture + context
+ frame + pipelines + resources + staging + swapchain + vulkan.rs); the
inventory carries the FULL 21-file surface per the E-0 finding.

**159 unique `vk::`-qualified symbols** (sorted; the test files
introduce no new ones):

`vk::AccessFlags`, `vk::ApplicationInfo`, `vk::AttachmentDescription`, `vk::AttachmentLoadOp`, `vk::AttachmentReference`, `vk::AttachmentStoreOp`
`vk::BlendFactor`, `vk::BlendOp`, `vk::Bool32`, `vk::BorderColor`, `vk::Buffer`, `vk::BufferCopy`
`vk::BufferCreateInfo`, `vk::BufferImageCopy`, `vk::BufferMemoryBarrier`, `vk::BufferUsageFlags`, `vk::ClearColorValue`, `vk::ClearDepthStencilValue`
`vk::ClearValue`, `vk::ColorComponentFlags`, `vk::ColorSpaceKHR`, `vk::CommandBuffer`, `vk::CommandBufferAllocateInfo`, `vk::CommandBufferBeginInfo`
`vk::CommandBufferLevel`, `vk::CommandBufferResetFlags`, `vk::CommandBufferUsageFlags`, `vk::CommandPool`, `vk::CommandPoolCreateFlags`, `vk::CommandPoolCreateInfo`
`vk::CompareOp`, `vk::CompositeAlphaFlagsKHR`, `vk::CullModeFlags`, `vk::DebugUtilsMessageSeverityFlagsEXT`, `vk::DebugUtilsMessageTypeFlagsEXT`, `vk::DebugUtilsMessengerCallbackDataEXT`
`vk::DebugUtilsMessengerCreateInfoEXT`, `vk::DebugUtilsMessengerEXT`, `vk::DependencyFlags`, `vk::DescriptorBufferInfo`, `vk::DescriptorImageInfo`, `vk::DescriptorPool`
`vk::DescriptorPoolCreateInfo`, `vk::DescriptorPoolSize`, `vk::DescriptorSet`, `vk::DescriptorSetAllocateInfo`, `vk::DescriptorSetLayout`, `vk::DescriptorSetLayoutBinding`
`vk::DescriptorSetLayoutCreateInfo`, `vk::DescriptorType`, `vk::DeviceCreateInfo`, `vk::DeviceMemory`, `vk::DeviceQueueCreateInfo`, `vk::DeviceSize`
`vk::DynamicState`, `vk::Extent2D`, `vk::Extent3D`, `vk::FALSE`, `vk::Fence`, `vk::FenceCreateFlags`
`vk::FenceCreateInfo`, `vk::Filter`, `vk::Format`, `vk::FormatFeatureFlags`, `vk::Framebuffer`, `vk::FramebufferCreateInfo`
`vk::FrontFace`, `vk::GraphicsPipelineCreateInfo`, `vk::Handle`, `vk::Image`, `vk::ImageAspectFlags`, `vk::ImageCreateFlags`
`vk::ImageCreateInfo`, `vk::ImageLayout`, `vk::ImageMemoryBarrier`, `vk::ImageSubresourceLayers`, `vk::ImageSubresourceRange`, `vk::ImageTiling`
`vk::ImageType`, `vk::ImageUsageFlags`, `vk::ImageView`, `vk::ImageViewCreateInfo`, `vk::ImageViewType`, `vk::IndexType`
`vk::InstanceCreateFlags`, `vk::InstanceCreateInfo`, `vk::MemoryAllocateInfo`, `vk::MemoryBarrier`, `vk::MemoryMapFlags`, `vk::MemoryPropertyFlags`
`vk::Offset2D`, `vk::Offset3D`, `vk::PhysicalDevice`, `vk::PhysicalDeviceType`, `vk::Pipeline`, `vk::PipelineBindPoint`
`vk::PipelineCache`, `vk::PipelineCacheCreateInfo`, `vk::PipelineColorBlendAttachmentState`, `vk::PipelineColorBlendStateCreateInfo`, `vk::PipelineDepthStencilStateCreateInfo`, `vk::PipelineDynamicStateCreateInfo`
`vk::PipelineInputAssemblyStateCreateInfo`, `vk::PipelineLayout`, `vk::PipelineLayoutCreateInfo`, `vk::PipelineMultisampleStateCreateInfo`, `vk::PipelineRasterizationStateCreateInfo`, `vk::PipelineShaderStageCreateInfo`
`vk::PipelineStageFlags`, `vk::PipelineVertexInputStateCreateInfo`, `vk::PipelineViewportStateCreateInfo`, `vk::PolygonMode`, `vk::PresentInfoKHR`, `vk::PresentModeKHR`
`vk::PrimitiveTopology`, `vk::PushConstantRange`, `vk::QUEUE_FAMILY_IGNORED`, `vk::QueryPool`, `vk::QueryPoolCreateInfo`, `vk::QueryResultFlags`
`vk::QueryType`, `vk::Queue`, `vk::QueueFlags`, `vk::Rect2D`, `vk::RenderPass`, `vk::RenderPassBeginInfo`
`vk::RenderPassCreateInfo`, `vk::Result`, `vk::SUBPASS_EXTERNAL`, `vk::SampleCountFlags`, `vk::Sampler`, `vk::SamplerAddressMode`
`vk::SamplerCreateInfo`, `vk::SamplerMipmapMode`, `vk::Semaphore`, `vk::SemaphoreCreateInfo`, `vk::ShaderModule`, `vk::ShaderModuleCreateInfo`
`vk::ShaderStageFlags`, `vk::SharingMode`, `vk::SubmitInfo`, `vk::SubpassContents`, `vk::SubpassDependency`, `vk::SubpassDescription`
`vk::SurfaceCapabilitiesKHR`, `vk::SurfaceKHR`, `vk::SwapchainCreateInfoKHR`, `vk::SwapchainKHR`, `vk::ValidationFeatureEnableEXT`, `vk::ValidationFeaturesEXT`
`vk::VertexInputAttributeDescription`, `vk::VertexInputBindingDescription`, `vk::VertexInputRate`, `vk::Viewport`, `vk::WriteDescriptorSet`, `vk::api_version_major`
`vk::api_version_minor`, `vk::api_version_patch`, `vk::make_api_version`

## 2. The `ash::` direct paths — 39 grep tokens (38 code paths + the brace import)

| count | path |
|---|---|
| 27 | `ash::vk` |
| 3 | `ash::vk::Handle` |
| 2 | `ash::vk::Format::R8G8B8A8_UNORM` |
| 1 | `ash::vk::Format::R8G8B8A8_SRGB` |
| 1 | `ash::vk::Extent2D` |
| 1 | `ash::khr` |
| 1 | `ash::ext` |
| 1 | `ash::Entry` |
| 1 | `ash::Device` |
| 1 | `ash::` |

The `39` tokens = the baseline's 38 path-form occurrences plus
the brace-form import `use ash::{Device, Entry, Instance}`
(vulkan/context.rs:16), which the path-form census folds differently. The
two explicit type-path sites: `use ash::Entry` (vulkan/loader_stack.rs:92)
and `device: &ash::Device` (vulkan/staging.rs:1457). `use ash` import
sites: 34 across the surface.

## 3. The Entry/Instance/Device wrapper call surface (the FFI scope)

Methodology: histograms over `entry.` / `instance.` / `device.`
method-call tokens in engine-renderer/src (`grep -roh | sort | uniq -c`);
the ash-genuine subset is identified by ash-0.38 API membership, with
non-ash same-name locals excluded and named below. Per-site receiver
typing is E-5.1 design work; these are the measured bounds.

> **RE-MEASUREMENT NOTE (2026-12-09 — the 99-command re-census, E-5
> L2a/L2b).** The histograms and lists below are the ORIGINAL
> line-regex measurement: they grep `device\.[a-z_]*` per LINE and miss
> every multi-line method chain (the receiver ends its line,
> `.method(` starts the next). A receiver-typed multiline-aware
> re-census (each hit inspected against ash-0.38 API membership) finds
> **99 unique commands**: entry 2 + bootstrap 2 + instance 9 + device
> 74 + surface 5 + debug_utils 2 + swapchain 5. The authoritative
> command list + the closure enumeration live in the durable evidence
> (`~/.local/state/opencode/wave-e5-evidence/l2a-tools/command-list.txt`
> + `closure-report.txt`), including the per-command additions.
> Confirmed example sites: `create_graphics_pipelines` ×14
> (pipelines.rs ×5 + the pass families ×9), `wait_for_fences` ×8,
> `map_memory` ×2 (resources.rs); the device additions also include
> `free_command_buffers` ×5, `begin_command_buffer`/`end_command_buffer`
> ×4 each, `create_semaphore` ×3, `reset_fences`/
> `destroy_pipeline_cache`/`cmd_reset_query_pool` ×1. The
> unique-command counts below are RE-PINNED to the re-census; the site
> histograms remain the original measurement (the re-census also found
> additional sites for several existing commands — e.g. `queue_submit`
> 1→5, `cmd_bind_vertex_buffers` 8→17, `destroy_pipeline_layout`
> 10→17 — same line-regex cause; only the unique-command set matters
> for the tables).

**The bootstrap (what the hand-rolled FFI replaces first):**
`vulkan/loader_stack.rs::open() -> Result<Entry, RendererError>` (:364)
acquires ash's `Entry` by exactly two forms — `Entry::load()` (:388, the
platform default search) or `Entry::load_from(&loader)` (:406, the
explicit bundled path). The module (887 lines, the pp2m RATIFIED record)
opens BOTH entry points — ash's `Entry` and SDL's
`SDL_Vulkan_LoadLibrary` handle — under the ordering contract: SDL holds
the loader open before the window's `vulkan_instance_extensions` query.

**Entry methods — 2 unique / 4 sites:** `enumerate_instance_extension_properties` ×2,
`create_instance` ×2. (Excluded: `entry.is_finite` ×4 — float locals, not
ash.)

**Instance methods — 9 unique Vulkan commands (+ `handle`) / 16+ sites
(RE-PINNED to the re-census — see the note above):** `create_device`,
`enumerate_physical_devices`, `enumerate_device_extension_properties`,
`get_physical_device_properties` ×2,
`get_physical_device_image_format_properties` ×2,
`get_physical_device_queue_family_properties`,
`get_physical_device_format_properties` ×3 (context.rs:2183-2200, the
depth-format selection — added by the re-census),
`get_physical_device_memory_properties` ×1 (resources.rs:36-37,
memory-type selection — added by the re-census), `destroy_instance` ×7,
`handle` ×1 (the raw-handle pass to SDL's surface creation,
context.rs:575). (Excluded: `instance.validate` ×3, `instance.spans` ×1,
`instance.is_dense` ×1 — scene locals.)

**Device methods — 74 unique (RE-PINNED to the re-census — the
histogram below is the ORIGINAL 64-command line-regex measurement; see
the note above) / 430+ sites**, the full histogram:

| method | sites | method | sites |
|---|---|---|---|
| `device.free_memory` | 39 | `device.destroy_buffer` | 37 |
| `device.destroy_pipeline` | 29 | `device.unmap_memory` | 23 |
| `device.destroy_shader_module` | 20 | `device.cmd_pipeline_barrier` | 18 |
| `device.update_descriptor_sets` | 15 | `device.cmd_draw` | 15 |
| `device.destroy_descriptor_pool` | 14 | `device.create_pipeline_layout` | 14 |
| `device.cmd_bind_descriptor_sets` | 13 | `device.destroy_pipeline_layout` | 10 |
| `device.get_fence_status` | 8 | `device.cmd_bind_vertex_buffers` | 8 |
| `device.cmd_bind_pipeline` | 8 | `device.get_image_memory_requirements` | 7 |
| `device.destroy_fence` | 7 | `device.cmd_set_viewport` | 7 |
| `device.get_buffer_memory_requirements` | 6 | `device.destroy_descriptor_set_layout` | 6 |
| `device.cmd_set_scissor` | 6 | `device.cmd_end_render_pass` | 6 |
| `device.cmd_begin_render_pass` | 6 | `device.destroy_render_pass` | 5 |
| `device.destroy_image_view` | 5 | `device.create_render_pass` | 5 |
| `device.cmd_copy_buffer_to_image` | 5 | `device.allocate_descriptor_sets` | 5 |
| `device.device_wait_idle` | 4 | `device.destroy_image` | 4 |
| `device.create_sampler` | 4 | `device.create_buffer` | 4 |
| `device.bind_image_memory` | 4 | `device.bind_buffer_memory` | 4 |
| `device.destroy_semaphore` | 3 | `device.destroy_command_pool` | 3 |
| `device.create_image_view` | 3 | `device.create_descriptor_set_layout` | 3 |
| `device.create_command_pool` | 3 | `device.cmd_push_constants` | 3 |
| `device.cmd_draw_indirect` | 3 | `device.cmd_draw_indexed` | 3 |
| `device.allocate_command_buffers` | 3 | `device.destroy_sampler` | 2 |
| `device.destroy_framebuffer` | 2 | `device.destroy_device` | 2 |
| `device.create_image` | 2 | `device.create_framebuffer` | 2 |
| `device.create_descriptor_pool` | 2 | `device.cmd_write_timestamp` | 2 |
| `device.cmd_update_buffer` | 2 | `device.cmd_copy_image_to_buffer` | 2 |
| `device.cmd_copy_buffer` | 2 | `device.cmd_bind_index_buffer` | 2 |
| `device.reset_command_buffer` | 1 | `device.queue_submit` | 1 |
| `device.get_query_pool_results` | 1 | `device.get_device_queue` | 1 |
| `device.destroy_query_pool` | 1 | `device.create_shader_module` | 1 |
| `device.create_query_pool` | 1 | `device.create_pipeline_cache` | 1 |
| `device.create_fence` | 1 | `device.allocate_memory` | 1 |

(The `device.queue_submit` site is the v1_0 raw-command form taking the
queue as its first argument — frame.rs:1787
`ctx.device.queue_submit(ctx.graphics_queue, &[], fence)` — a genuine
Device-table call.)

## 4. The extension loaders (the FFI surface's first consumers)

- `khr::surface::Instance::new(&entry, &instance)` — context.rs:568
- `ext::debug_utils::Instance::new(&entry, &instance)` — context.rs:569
- `khr::swapchain::Device::new(&instance, &device)` — context.rs:760
- the context fields carrying them: context.rs:67-69

## 5. The tests (the migration companions) — 3 files, 57 lines / 59 occurrences

`tests/capture_publication_witness.rs` 19/21, `tests/color_contract.rs`
36/36, `tests/scene_replacement.rs` 2/2. The brief §2's "~32 test refs"
stands as the E-0-recorded divergence (measured 59; recorded, not
repined).

## 6. The named sdl3-ash coupling (the re-point surface — bounded)

`crates/engine-renderer/Cargo.toml:32`:

`sdl3 = { version = "=0.20.0", default-features = false, features = ["build-from-source-static", "ash"] }`

— the `ash` feature makes sdl3's `VkInstance`/`VkSurfaceKHR` types alias
ash's handles directly (the manifest comment at :30-31). The consumers
(the entire re-point surface):

- context.rs:353 — `.vulkan_instance_extensions()` (the SDL extension
  names query feeding instance creation)
- context.rs:575 — `window.vulkan_create_surface(instance.handle())`
  (surface creation from ash's raw instance handle)
- loader_stack.rs:473 —
  `sdl3::sys::vulkan::SDL_Vulkan_LoadLibrary(raw_path)` (ALREADY a raw
  sys call — no ash typing rides it)

The re-point is therefore TWO wrapper calls plus the feature flag (and
whatever handle plumbing those two sites carry) — bounded, early in the
arc per the brief ("the sdl3 re-point early").

## 7. The loader records (consumed first, per the brief)

- `vulkan/loader_stack.rs` — 887 lines, the pp2m RATIFIED record (the
  recorded trade lives at
  `docs/engineering-excellence/DECISION-P2-macos-runtime-stack.md`): the
  bundled-stack detection, the self-configuration, the fail-closed
  refusals, both loader entry points, the ordering contract. The FFI
  bootstrap's home.
- `.github/workflows/macos-molvk-research.yml` — 62 lines, the read-only
  non-gating research probes of the hosted macOS runner (SDK/MoltenVK
  availability, brew formulas, LunarG reachability); workflow_dispatch
  only.

## 8. The census position

`ash` + its `libloading` edge sit in every presentation-carrying shape
(the post-E-2 census on main: 15/7/0/51/70). The final ash-removal
landing takes both out of every tree shape; local-only is already ZERO
(E-3's named landing). Expected deltas are the E-5 lanes' own
measurements, never extrapolated here.

## What this document is not

No design, no implementation, no dispatch, no ruling. The E-5.1 design
doc (DE-3's deliverable — the FFI core, the function-pointer tables, the
`repr(C)` transcription plan from the Khronos registry, the
extension-loader shape, the Entry/Instance/Device wrappers, the
module-by-module migration order, the coexistence strategy, the sdl3
re-point) consumes this inventory and tables for the owner's
ratification; no E-5.2..n lane dispatches before that ruling lands in
`docs/depelim-rulings.md`.
