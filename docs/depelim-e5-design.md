# depelim E-5.1 — the ash design doc (rulings DE-3; TABLED FOR RATIFICATION)

Owner brief `OWNER-BRIEF-2026-12-05-DEPELIM.md` §9 (E-5.1: design doc →
owner ratification before ANY implementation); rulings row DE-3. This
document tables the design for the owner's ruling. It consumes the E-5.0
inventory ([docs/depelim-e5-inventory.md](depelim-e5-inventory.md), landed
at main `2a62023`) — every scope number below is that inventory's
measurement, re-derived at nothing.

**No E-5.2..n lane dispatches before the ruling lands in
`docs/depelim-rulings.md`.** Nothing in this document is implemented,
branched, or scheduled by existing it.

## 1. The measured scope the design must cover (from the inventory)

- **The wrapper surface** (RE-PINNED 2026-12-09 to the 99-command
  re-census — the inventory §3's re-measurement note; the original
  line-regex histograms undercounted multiline method chains):
  Entry 2 methods / 4 sites; Instance 9 commands (+ `handle`) / 16+
  sites; Device 74 / 430+ sites. Plus the bootstrap:
  `loader_stack::open()` acquires the entry by exactly two forms
  (the hand-rolled `Entry::open_by_name` / `Entry::open_by_path` —
  the system + bundled arms the original `Entry::load()` /
  `Entry::load_from(&loader)` formed).
- **The extension loaders**: khr::surface 5 fns / 9+ sites (the
  re-census added `vkGetPhysicalDeviceSurfaceCapabilitiesKHR` ×2 —
  swapchain.rs:149/456);
  ext::debug_utils 2 fns / 5 sites; khr::swapchain 5 fns / 8 sites
  (create_swapchain, get_swapchain_images, acquire_next_image ×2,
  queue_present ×3, destroy_swapchain).
- **Queues carry no receiver methods** — they ride as arguments
  (`device.queue_submit(ctx.graphics_queue, …)`,
  `swapchain_ext.queue_present(ctx.graphics_queue, …)`). Queues are
  therefore plain handle types in the new module.
- **The type surface**: 159 unique `vk::`-qualified symbols over 21
  files (2,416 lines / 2,474 occurrences), plus their transitive
  parameter/field closure.
- **The version pins**: the renderer requests **Vulkan 1.1**
  (`context.rs:440`, `vk::make_api_version(0, 1, 1, 0)` — unchanged, the
  tie-break law: no version bumps); ash is locked `0.38.0+1.3.281`, so
  the **registry cross-check pin is spec 1.3.281**.
- **The census stake**: the final landing removes `ash` AND its
  `libloading` edge (one elimination, two registry crates out of every
  presentation-carrying shape; the sdl3 `ash` feature leaves with it).

## 2. The FFI core (module layout, the loaders, the bootstrap, the seam)

A new module tree `crates/engine-renderer/src/vulkan/ffi/`, declared
from `vulkan.rs`:

- `ffi/platform.rs` — the hand-rolled library loading, **raw extern
  blocks, zero new dependencies** (the DE-3 law: no `libloading`):
  `cfg(unix)` declares `dlopen`/`dlsym`/`dlclose`/`dlerror`; `cfg(windows)`
  declares `LoadLibraryA`/`GetProcAddress`/`FreeLibrary`. A `LibraryHandle`
  owns the open handle with the fail-closed refusal surface
  (`RendererError::NoLoader`, the loader_stack law).
- `ffi/types.rs` — the `repr(C)` transcriptions (§4).
- `ffi/tables.rs` — the function-pointer tables (§3).
- `ffi/wrappers.rs` — the Entry/Instance/Device wrappers (§6).

**The bootstrap chain** (what replaces ash's `Entry`):

1. `LibraryHandle::open_by_name(soname)` — the system arm
   (`libvulkan.so.1` / `vulkan-1.dll` / the macOS loader name) — or
   `LibraryHandle::open_by_path(path)` — the bundled arm.
2. `dlsym`/`GetProcAddress` → **`vkGetInstanceProcAddr`** (the one
   symbol loaded raw from the library; the loader's own entry point).
3. The entry-level commands (`vkEnumerateInstanceExtensionProperties`,
   `vkCreateInstance`) via `vkGetInstanceProcAddr(NULL, name)`.
4. The instance table via `vkGetInstanceProcAddr(instance, name)`.
5. The device table via `vkGetDeviceProcAddr(device, name)` — the
   dispatch-correct path for device-level commands; the exact choice
   ash makes is verified as a cross-check at implementation, and any
   divergence is stop-and-record.

**The seam**: `loader_stack::open()` keeps its signature, contract, and
the whole `StackPlan` machinery (the scan, the plan, the refusals, the
ICD self-configuration, the SDL arm — all untouched); only the two
`Entry` acquisition forms swap to the hand-rolled bootstrap. The
module's 887-line RATIFIED record (pp2m) survives verbatim; the
`open_sdl_loader` arm already calls raw `sdl3::sys::vulkan` and is
untouched.

## 3. The function-pointer tables

One table struct per wrapper level, fields typed
`unsafe extern "system" fn(…) -> …` over the transcribed types:

- **`EntryTable`** — the measured 2 entry commands + the proc-address
  bootstrap itself.
- **`InstanceTable`** — the re-census's 9 instance commands
  (`vkCreateDevice`, `vkEnumeratePhysicalDevices`,
  `vkEnumerateDeviceExtensionProperties`,
  `vkGetPhysicalDeviceProperties`,
  `vkGetPhysicalDeviceImageFormatProperties`,
  `vkGetPhysicalDeviceQueueFamilyProperties`, `vkDestroyInstance`, …)
  + the device-level fetch path (`vkGetDeviceProcAddr` — loaded via
  GIPA with a valid instance: it is NOT one of the spec's four global
  commands, so GIPA(NULL) is not the spec-legal fetch; ash's exact
  chain).
- **`DeviceTable`** — the re-census's 74 device commands (the
  mechanical snake_case ↔ `vk*` mapping of the inventory's histogram:
  `free_memory` → `vkFreeMemory`, `cmd_pipeline_barrier` →
  `vkCmdPipelineBarrier`, `queue_submit` → `vkQueueSubmit`, …).
- **The three extension tables** (§5).

Total: **99 unique commands** (RE-PINNED 2026-12-09 to the re-census:
entry 2 + bootstrap 2 + instance 9 + device 74 + surface 5 +
debug_utils 2 + swapchain 5 — the original ~85 estimate (2 + 8 + 64 +
11) was the line-regex undercount; the inventory §3's
re-measurement note carries the methodology + the authoritative
command list). The lane enumerated the exact `vk*` names against the
registry (ash's tables as the cross-check), loads each with a
null-check, and refuses construction on any missing entry (fail-closed,
never a null-deref). The derivation rule is the design's commitment:
**a command enters the tables only if the inventory's call surface (or
the bootstrap chain) requires it** — no speculative coverage of the
Vulkan API.

## 4. The `repr(C)` transcription plan

- **Source of record: the Khronos Vulkan registry, Apache-2.0, pinned
  at spec 1.3.281** (ash's own pin — the cross-check alignment). ash's
  tables are a **cross-check only, never a source** (the DE-3 law;
  provenance stays registry-clean).
- **Per-type citation**: every transcribed type carries a doc comment
  naming its registry provenance and introduced-version (e.g. `/// VK
  1.0 · registry 1.3.281 · Khronos Vulkan registry, Apache-2.0`), the
  `font8x8`/SDL vendoring precedent's discipline.
- **The rules**: `#[repr(C)]` structs; `#[repr(transparent)]` handles
  over `NonNull<c_void>`; flags as plain newtype constants (no new
  dependencies); s-type arrays fixed `[T; N]`; every union the surface
  touches transcribed `#[repr(C)]` with the accessor discipline the
  registry defines.
- **The scope**: the 159 measured symbols plus the transitive
  parameter/field closure — enumerated by the implementation lane
  against the pinned registry, cross-checked against ash's definitions,
  with the count recorded at the lane (never extrapolated here). The
  binding constants the surface reads (`StructureType` tags, the
  `vk::Result` codes `vulkan.rs` maps) are part of the closure.
- **Byte-identity law**: transcribed layout is verified against ash's
  `size_of`/`align_of` for every type at the first FFI landing (a
  mismatch is stop-and-record) — the cross-check's one structural use.

## 5. The extension loaders

Three loader structs mirroring the measured shape (constructed at
`context.rs:568/569/760`, held in the context fields at `:67-69`):

- **`SurfaceLoader`** (khr::surface): `destroy_surface` (6 sites),
  `get_physical_device_surface_support`, `…_present_modes`, `…_formats`,
  and (the re-census's 5th command — RE-PINNED 2026-12-09)
  `…_capabilities_khr` ×2 (swapchain.rs:149/456).
- **`DebugUtilsLoader`** (ext::debug_utils): `create_debug_utils_messenger`,
  `destroy_debug_utils_messenger` (4 sites).
- **`SwapchainLoader`** (khr::swapchain): `create_swapchain`,
  `get_swapchain_images`, `acquire_next_image` (2),
  `queue_present` (3), `destroy_swapchain`.

Each holds its table (loaded through the instance/device proc-address
chain under the `VK_KHR_*`/`VK_EXT_*` names) plus the parent handle.
The extension absence refusal keeps the existing fail-closed shape.

## 6. The Entry/Instance/Device wrappers

Thin, lifetime-carrying, **exactly the measured method surface** (2/8/64
+ the loader constructors) — no speculative methods:

- **`Entry`** — the `LibraryHandle` + `EntryTable`; the two acquisition
  constructors (`open_by_name` / `open_by_path`) sit at the
  loader_stack seam.
- **`Instance`** — the handle + `InstanceTable`; destruction semantics
  match ash's exactly (the renderer calls `destroy_instance` explicitly
  at 7 sites — the wrapper's Drop behavior is verified against ash's
  at the first landing and never invents a second destroy).
- **`Device`** — the handle + `DeviceTable`; **queues are plain handle
  types** (no receiver methods measured; they ride as arguments).
- The error surface stays `RendererError::vk` (the existing typed
  mapping at `vulkan.rs`).

## 7. The sdl3 `ash`-feature re-point (EARLY — the arc's first landing)

The inventory bounds the coupling to the feature flag
(`Cargo.toml:32`) + exactly TWO wrapper consumers
(`context.rs:353` `vulkan_instance_extensions()` — extension NAMES, no
handle typing — and `context.rs:575`
`window.vulkan_create_surface(instance.handle())`). The re-point:

1. Drop `"ash"` from the sdl3 feature list.
2. `context.rs:575` passes the **raw instance handle** (the wrapper's
   `handle().as_raw()` form) to the surface-creation call.
3. The call's shape is a **lane verification with two candidate forms**:
   (a) sdl3's non-`ash` API exposes the raw-handle surface directly;
   (b) a direct `sdl3::sys::vulkan::SDL_Vulkan_CreateSurface` extern —
   the exact precedent already live at `loader_stack.rs:473`
   (`SDL_Vulkan_LoadLibrary` is raw sys today). Either form severs the
   type coupling; the lane picks the smaller surface and records it.

This landing is independent of the FFI core (it needs no new module —
ash remains the renderer's dependency until the final landing; only
the TYPE coupling to sdl3 dies here). Census effect: none (the tree
still carries ash; the feature flag is not a tree edge).

## 8. The migration order (module-by-module)

Principle: **one module per landing, switched wholly, seams at its pub
interfaces only**; the creation path migrates with the FFI core; leaves
before hubs; the largest draw passes late; the residue with its
consumers.

1. **L1 — the sdl3 re-point** (§7; bounded, first).
2. **L2 — the FFI core + the loader_stack seam + `context.rs`'s
   creation path** (the `:440`–`:760` cluster: instance/device/queue/
   loader construction). The first landing carrying the bootstrap
   teeth.
3. **L3.. — the consumers outward**: the small passes first
   (`scene_record` 19 → `sky_draw` 47 → `corner` 56 → `proxy_draw` 64),
   then the mid modules (`capture` 51, `swapchain` 61, `resources` 73,
   `context`'s residue 98, `staging` 163, `descriptors` 29,
   `textures` 186, `frame` 145, `pipelines` 271), then the large draw
   passes (`shadow_draw` 203, `skinned_draw` 219,
   `reflection_draw` 258, `post_draw` 405), with the type-literal
   residue (`config` 35, `scene_description` 7, `renderer.rs` 1,
   `vulkan.rs` 25) riding the landings that own their types. The exact
   sequence within a band is the lead's dispatch order, refined at
   each landing (the standing campaign flexibility), always one writer
   per file.
4. **The final landing — the ash removal**: `ash` (and `libloading`)
   leave `Cargo.toml`/`Cargo.lock`; every remaining seam dies with
   them. Carries the DE-4 rig gate.

## 9. The coexistence strategy (ash lives until the final landing)

- `ash` stays a dependency until the final landing (the DE-3 law); the
  hand-rolled module and ash coexist by **raw-handle seams**: a
  migrated module's pub interfaces convert handles to/from the raw
  form where they meet un-migrated callers (both sides already expose
  `as_raw`/`from_raw`-equivalents). The seams are temporary, named,
  and collapse as neighbors migrate; the final landing removes ash and
  every remaining seam atomically.
- **Rejected on the record**: type-aliasing ash's types from the new
  module (it would couple the migration to ash's definitions and
  undermine the registry-as-source provenance law).
- The `unsafe_code` discipline: the scoped, documented exception shape
  the engine already ratifies (SHELL-15, the E-2 pod precedent) —
  `ffi/` carries the scoped allow with per-block SAFETY comments; the
  transcribed types carry their provenance comments (§4).

## 10. The teeth (every landing; the final landing's rig gate)

- **Every landing**: the renderer shard **411/0/9 BOTH profiles**
  byte-identical; the capture/publication oracles EXACT; the fp/save
  UNMOVABLE pins untouched; fmt + clippy `-D warnings` 0; the census
  gate; the count pins moved only from measured actuals; **RED-first
  doctors at the new seams** (a doctored table entry or a transcribed
  field offset must turn the dependent battery RED before the landing
  is believed); the DE-5 determinism law on every pinned surface;
  SPIR-V pins untouched (naga unchanged).
- **The final landing only**: the DE-4 named owner-rig gate — the
  capture-publication byte-equality proofs (S1g, plain + composed),
  GPU timestamps live, the Vulkan allocation census byte-identical,
  the CD-05 corner route on the physical GPU. **No merge before the
  rig session**; CI/lavapipe is correctness-only (the paired protocol).

## 11. What this document is not, and the ask

No implementation, no branch beyond this doc, no dispatch, no
schedule. The ask recorded for the owner: **ratify this design or
amend it** — the module layout and bootstrap chain (§2), the table
derivation rule and the fail-closed loading (§3), the
registry-as-source transcription plan with the 1.3.281 pin (§4), the
loader/wrapper shapes (§5–§6), the sdl3 re-point as the first landing
with its two candidate call forms (§7), the migration order and the
raw-handle coexistence (§8–§9), and the per-landing teeth with the
DE-4 rig gate (§10). The ruling lands in `docs/depelim-rulings.md`
DE-3; no E-5.2..n lane exists before it.
