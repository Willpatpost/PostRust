# depelim E-5 L2b — the bootstrap gate artifact: Drop/destroy ownership, the failure-path walk, and the seam inventory

**Landing:** E-5 L2b on `ee/depelim-e5` (base `e412f88`, the L2a registry
transcription). **Charter:** design `depelim-e5-design.md` §2/§3/§5/§6/§8-L2/§9
(ruling DE-3); the brief's §2e pins this document as the LANDING GATE — the
WRITTEN comparison of wrapper Drop/destroy ownership with ash, the
failure-path evidence, and the seam inventory. This is not an intent doc:
every claim below carries its source citation (ash/libloading at
`~/.cargo/registry/src/index.crates.io-*/ash-0.38.0+1.3.281/` +
`libloading-0.8.9/`, the tree at the L2b working state) or its command.

---

## 1. The Drop/destroy ownership comparison (ash measured vs ours)

### 1a. ash's measured posture (source-verified)

- **`ash::Entry` holds the library by `Arc`** — `entry.rs:18-24`:
  `pub struct Entry { static_fn, entry_fn_1_0, entry_fn_1_1, _lib_guard:
  Option<alloc::sync::Arc<Library>> }` (the `_lib_guard` at `entry.rs:23`,
  `#[cfg(feature = "loaded")]`). The Entry is `Clone` (`entry.rs:17`); the
  library stays open until the LAST Entry clone drops — then libloading's
  `Library::drop` runs `dlclose` (`libloading-0.8.9/src/os/unix/mod.rs:372-378`).
  **Entry has NO `Drop` impl of its own** — the close is the Arc's refcount
  reaching zero.
- **`ash::Instance` / `ash::Device` have NO Drop** — `instance.rs:14-20`
  (handle + three fn tables, nothing else), `device.rs:12-19` (handle +
  four fn tables). **Zero `impl Drop` in the entire ash 0.38.0+1.3.281
  source tree** (`grep -rn "impl Drop" ash-0.38.0+1.3.281/src/` = 0
  matches, verified at the L2b session). Destruction is ONLY via the
  explicit methods: `Instance::destroy_instance` (`instance.rs:391`),
  `Device::destroy_device` (`device.rs:991`). Dropping an ash Instance or
  Device destroys NOTHING — the handles leak by design until the renderer's
  explicit destroy calls run (the renderer's 7 `destroy_instance` + 2
  `destroy_device` sites — the inventory §3's measured count; the
  teardown manifest is the 7th-instance-site owner at runtime).
- **The consequence ash's posture encodes:** the `Entry` (library) must
  outlive every function pointer and every dispatchable handle's use —
  ash's own docs say it: "No Vulkan functions loaded directly or indirectly
  from this `Entry` may be called after it is dropped" (`entry.rs:41-42`,
  the `Entry::load` safety doc).

### 1b. Our posture (the L2b wrappers)

- **`ffi::platform::LibraryHandle`** (`ffi/platform.rs:250-378`) — the
  owning `dlopen`/`LoadLibraryA` reference; `Drop` closes the library
  (`platform.rs:355-378`: `dlclose`/`FreeLibrary`, exactly-once, the OS
  reference-counted semantics documented there); `Clone` deliberately
  ABSENT (a second owner could close the library under live pointers —
  the minimal honest form; ash's `Arc` duplication existed for Entry
  clones this surface never makes). This is the ash `Arc<Library>` parity:
  one owner, close-on-last-drop, no user-level Drop.
- **`ffi::wrappers::Entry`** (`ffi/wrappers.rs`) — owns the `LibraryHandle`
  + the `EntryTable`; **NO Drop of its own** (the handle's Drop does the
  close — the same division as ash). The context's `entry` field IS the
  lifetime guard: `VulkanContext.entry` (`context.rs`'s field seam, the
  load-bearing never-read field with the item-level `dead_code` allow —
  the contract the field doc states). Drop order note: `entry` is the
  FIRST declared field, so at context drop the library closes BEFORE the
  instance/device veneer fields drop — sound because by then `destroy()`
  has run (every Vulkan object destroyed, no pointer can be called) and
  the veneer fields have no Drop of their own (nothing calls through them
  after the close). This is the ash-era order exactly (ash's `Entry` was
  the first field too; its Arc dropped the same way).
- **`ffi::wrappers::Instance` / `Device`** — the raw handle + table,
  **NO Drop** (ash's exact posture). `Instance::destroy_instance` /
  `Device::destroy_device` are the ONE destruction owners each (wrappers.rs
  — the method docs state the single-owner law). The render path calls
  them at exactly the sites the ash era called ash's equivalents: the
  partial-init ladders (our chain, §2 below) and the teardown manifest
  (L3h: OUR chain TOO — the manifest's cache/device/instance rungs
  flipped off the ash veneers; every rung's order unchanged); never
  twice on any path.
- **The extension loaders** (`SurfaceLoader` / `DebugUtilsLoader` /
  `SwapchainLoader` — the third lands at L3f) own no resources beyond the
  parent handle copy + the fn tables — nothing to drop; their destroy
  methods (`destroy_surface`, `destroy_debug_utils_messenger`,
  `destroy_swapchain`) are the single owners of their objects, called at
  the same sites as the ash era (the swapchain object's create/destroy
  lifecycle — including the recreation create+destroy cycle — is documented
  in the migration report's ownership table).

### 1c. The optional-capability rule (the DebugUtils law)

`DebugUtilsTable` is the one table that does NOT refuse on a missing
entry (`ffi/tables.rs` — the optional-capability law, stated in the
struct doc + the load doc): constructed UNCONDITIONALLY — when
VK_EXT_debug_utils is off, its two entries load as guarded panic
trampolines (ash's exact posture for missing extension entry points —
ash's generated loaders install the same panic trampolines; verified at
`ash-0.38.0+1.3.281/src/extensions_generated.rs`'s `InstanceFn::load`
shape). Every call site guards exactly as the ash-era code did:
`create_debug_utils_messenger` ONLY when `validation_active` (the
instance was created with VK_EXT_debug_utils in the enabled list —
creation success implies the extension is supported AND enabled, so the
entry loaded); `destroy_debug_utils_messenger` ONLY when the messenger
handle is non-null (it exists only if create ran). Verified at the
context sites: the validation attempt chains the messenger create inside
`if want_validation` with `validation_active` set ONLY on success
(`context.rs`'s new(), the validation-attempt arm); the four destroy
sites all guard on the non-null messenger (the ladders + the teardown
manifest). Reach semantics: the trampolines are `extern "system"` — the
language's panic-at-the-FFI-boundary law makes a reached trampoline an
ABORT (a typed stop, never UB, never a null call) — unreachable by the
guards above. (The L2b session measured a related toolchain fact while
doctoring: Debug-formatting a NULL fn pointer crashes this rustc build —
a doctor-only artifact; the production path never holds a null fn
pointer, since every non-optional table refuses construction instead.)

The `SurfaceTable` is REQUIRED at load (fail-closed like the core
tables): the renderer's surface path is unconditional, and every surface
extension depends on VK_KHR_surface — a live surface implies the
extension implies all five pointers. The loader is constructed AFTER the
window surface exists (the creation cluster, `context.rs`'s new()) so
the fail-closed load is a true backstop and the pre-surface corner keeps
the SDL surface error as the user-facing refusal (the ash-era shape
exactly — the ash-era loaders were constructed pre-surface but could not
fail; the observable refusal sequence is unchanged).

---

## 2. The failure-path evidence (every rung, exactly once, correct owner)

The creation cluster (`VulkanContext::new`, `context.rs`) walks the
partial-init cleanup ladder (corrective finding G) unchanged in ORDER and
exactly-once discipline — now through the hand-rolled chain's owner for
each object. Every rung below is the migrated code at the L2b working
state (line numbers from the current tree):

| # | Failure point | Objects alive at the rung | Destroyed (in order) | Owners |
|---|---|---|---|---|
| 1 | SDL surface creation fails (`context.rs:648`) | instance | instance | `Instance::destroy_instance` (our chain) |
| 1a | **`InstanceTable::load` refuses after `vkCreateInstance` succeeded** (the Ergo review round's finding 3 — a loader present but missing one instance-level entry; `wrappers.rs`'s create rung) | instance | instance | `Instance::destroy_instance` resolved through the bootstrap's GIPA and called INSIDE the constructor (the wrapper created the handle and cannot return it — it is the one owner on this path; the handle never leaves the scope, so no caller can double-destroy). Witness: `failure_rungs::instance_table_failure_destroys_the_created_instance_exactly_once` (the scripted-GIPA battery). |
| 1b | `SurfaceLoader::new` refuses (the pathological arm — a spec-violating loader returning NULL for enabled extension functions; unreachable with a conforming loader: a live surface implies VK_KHR_surface implies all five pointers). **RESTATED at L3f** (seam 3's collapse): the ash `surface_ext` loader that used to own `vkDestroySurfaceKHR` on this arm is DEAD — the one-shot destroy fn now resolves through OUR instance GIPA chain (`instance.get_proc_addr(c"vkDestroySurfaceKHR")` — the same path `SurfaceLoader::new` walks; the 1a/5a create-succeeded/table-failed rungs' destroy-resolution precedent). If our own chain cannot resolve even that entry (the loader lies about the destroy command itself — a deeper violation), the surface CANNOT be released: a bounded leak confined to an arm unreachable with any conforming loader (the spec's object model wants children released before the parent; the refusal is typed and recorded here). | surface, instance | surface (best-effort — one-shot GIPA resolution), instance | surface: the `vkDestroySurfaceKHR` fn resolved one-shot through the instance's GIPA on this arm (the exactly-once law: ONE attempt, then the instance — never twice); instance: `Instance::destroy_instance` (our chain) |
| 2 | messenger creation fails (`context.rs:728-729`) | surface, instance | surface, instance | `SurfaceLoader::destroy_surface` + `Instance::destroy_instance` (our chain) |
| 3 | `pick_physical_device` errors (`context.rs:753-756`) | messenger?, surface, instance | messenger (if non-null), surface, instance | `DebugUtilsLoader::destroy_debug_utils_messenger` + surface/instance owners (our chain) |
| 4 | no qualifying device (`context.rs:766-769`) | messenger?, surface, instance | same as rung 3 | same as rung 3 |
| 5 | `create_device` errors (`context.rs:858-861`) | messenger?, surface, instance | same as rung 3 (the device does not exist — the failure is pre-construction) | same as rung 3 |
| 5a | **`DeviceTable::load` refuses after `vkCreateDevice` succeeded** (the Ergo review round's finding 3 — the device EXISTS but the table cannot load; without this rung the caller's ladder would destroy the INSTANCE with a live device attached — the spec's object-model violation the review named) | messenger?, surface, instance, DEVICE | messenger (if non-null), surface, instance + the DEVICE FIRST | `Device::destroy_device` resolved through the instance's GIPA (`vkDestroyDevice` is device-level but GIPA(instance) resolves any dispatchable command) and called INSIDE `create_device` — then the normal ladder rung for the caller's objects. Witness: `failure_rungs::device_table_failure_destroys_the_created_device_exactly_once`. |
| 5b | **`SwapchainLoader::new` refuses** (L3f — the fail-closed KHR_swapchain table load; unreachable with a conforming loader: VK_KHR_swapchain is enabled unconditionally by the device extension plan) | messenger?, device, surface, instance | messenger (if non-null), device, surface, instance | `DebugUtilsLoader` + `Device::destroy_device` (our chain) + `SurfaceLoader`/`Instance` owners (our chain) — the loader builds AFTER the device exists, so its refusal destroys the device it would have served. No scripted witness on this path (the load resolves through the live instance's GDPA — no injection seam); the fail-closed refusal ITSELF is witnessed at the table level: `a_missing_swapchain_table_entry_refuses_construction_naming_the_command`. |
| 6 | pipeline-cache creation fails (`context.rs:921-925`) | messenger?, device, surface, instance | messenger (if non-null), device, surface, instance | `DebugUtilsLoader` + `Device::destroy_device` (our chain) + surface/instance owners |
| 7 | the teardown manifest (`destroy()`, `context.rs:1791+`) | messenger?, pipeline_cache, device, surface, instance | messenger (if non-null) → pipeline_cache → device → surface → instance | messenger: our `DebugUtilsLoader`; surface: our `SurfaceLoader`; pipeline_cache/device/instance: **L3h — OUR chain** (the last three ash-veneer rungs flipped: the cache destroy via the Device wrapper's grown `destroy_pipeline_cache`, the device + instance via their ONE-destruction owners; the same raw handles, the same loader pointers — each object still destroyed exactly once by its manifest rung; the rung's order + guards unchanged) |

**Exactly-once invariants (the law each rung upholds):**

- The instance is destroyed on EXACTLY ONE path: either a creation-path
  ladder (rung 1-6 — the context is never built, the field never exists)
  or the teardown manifest (rung 7 — the context was built). The two
  paths are mutually exclusive by construction (the ladders all
  `return Err` before the context literal; the manifest runs only on a
  built context).
- The device likewise: rung 6's `destroy_device` (our chain) OR the
  manifest (the veneer) — never both (rung 6 returns before the context
  literal).
- The messenger: destroyed by its non-null guard at every rung — the
  guard (`!messenger.is_null()`) is the same predicate the ash era used
  (`messenger != vk::DebugUtilsMessengerEXT::null()`), on the same
  handle value.
- The surface: destroyed by the loaders/manifest at every rung after its
  creation succeeded; rung 1 (the creation failure) destroys nothing
  surface-wise (the surface does not exist) — the ash-era shape exactly.
  L3f restatement: on rung 1b's pathological arm the destroy fn resolves
  one-shot through the instance's GIPA (seam 3's ash owner is dead); if
  even that resolution fails, the surface cannot be released — the
  bounded, typed, documented leak (the arm is unreachable with a
  conforming loader).
- The library (`entry`): closed ONLY at context drop (the field's
  LibraryHandle Drop) — after `destroy()` ran (the Renderer's drop ladder:
  frames → swapchain → pipes → `ctx.destroy()` → the context's field
  drops; `renderer.rs:2120` + the field-drop order). The ash-era Arc
  semantics, preserved.

**The cross-referenced batteries.** The teardown discipline is pinned by:

1. **The code structure itself** — the finding-G ladders (each rung's
   contract comment) + the destruction-order manifest (`destroy()`'s
   SAFETY block, `context.rs`) — the same pins the ash era carried (the
   brief's law: the ladders stay EXACTLY as they are, now through the
   correct owner).
2. **The lifecycle batteries** (the state machines around teardown —
   CPU-side, the legs this pod runs): `vulkan.rs`'s 12 lib tests —
   including `device_lost_is_typed_at_the_conversion_choke_point`,
   `the_renderer_lifecycle_poisons_terminal_slot_and_stuck_fence_errors`,
   `the_fence_poll_classifications_table_every_arm` — and `renderer.rs`'s
   `the_attach_drain_failure_outcome_table` +
   `ripple_uniform_packing_known_answers` (2 tests). The integration
   witnesses exercise the owned-resource release paths end-to-end:
   `resource_growth_witness` (11), `scene_replacement` (11),
   `population_sparse` (15), `capture_publication_witness` (13),
   `color_contract` (17), `indexed_culling_witness` (11),
   `population_identity` (4) — 82 integration tests, all green at the
   L2b state (the full-suite count: 441/0/0 — §4 below).
3. **What those batteries do NOT pin (disclosed):** the actual Vulkan
   destroy CALLS need a loader + device — the CPU legs never construct a
   `VulkanContext` (`VulkanContext::new`'s only caller is `renderer.rs:742`,
   unexercised without a runtime). The Vulkan-side creation/destroy path
   is gated by the CI/lavapipe correctness legs (paired protocol) and —
   for the final landing — the DE-4 owner-rig gate (design §10). The L2b
   legs' own teeth for the bootstrap are the table batteries (§4) + the
   RED doctors (the evidence files).

**The RED doctors (captured BEFORE the landing is believed — the
evidence files `~/.local/state/opencode/wave-e5-evidence/l2b-red-doctor*.txt`):**

- **Doctor 1 — the corrupted loader name** (`l2b-red-doctor-tables.txt`):
  the `DeviceTable` load's `free_memory` entry doctored to request
  `vkDestroyBuffer` (the wrong symbol name — the field type stays). The
  roundtrip battery went RED — the asked-set check caught the drift
  (`vkFreeMemory` never asked, `vkDestroyBuffer` asked twice) AND the
  fail-closed witness for the device table went RED (the denied name was
  never requested, so no refusal fired). `test result: FAILED. 7 passed;
  2 failed` — captured, reverted, 9/9 green again.
- **Doctor 2 — the neutered fail-closed check** (`l2b-red-doctor-failclosed.txt`):
  the `load_field!` macro's None arm doctored to load a fake entry
  (0x1234) instead of refusing. ALL FOUR fail-closed batteries went RED
  (each `expect_err` failing with the doctored table dumped in the
  panic message — the fake 0x1234 entry visible in each). `test result:
  FAILED. 5 passed; 4 failed` — captured, reverted, 9/9 green again.
  (A null-valued variant of this doctor was tried first and crashed the
  test process — Debug-formatting a NULL fn pointer on this toolchain;
  the fake-pointer variant gives the clean RED evidence above. Doctor-
  only artifact; see §1c's note.)
- A third doctor class is STRUCTURAL, not runtime: the typed PFN fields
  make cross-signature wiring swaps a COMPILE error (the L2b session
  measured this while arming doctor 1 — swapping `free_memory` ↔
  `destroy_buffer` assignments fails compilation: the field types carry
  the handle parameters). The runtime roundtrip battery covers the
  same-signature class.

---

## 3. The seam inventory (design §9's raw-handle coexistence — each named, each with its collapse landing)

| # | Seam | What rides it | Collapse landing |
|---|---|---|---|
| 1 | `VulkanContext.instance: ash::Instance` — the veneer REBUILT FROM OUR PROC CHAIN (`Instance::load_with` — the PUBLIC ash 0.38 constructor, `instance.rs:30`; the closure rides our `Instance::get_proc_addr` → our GIPA; the pointers identical to what ash would load) | every cross-file consumer's instance-level call: `resources.rs:36-37` (memory properties), `textures.rs:626/:1085` (image format properties), the pass families' instance queries (`shadow_draw.rs:402`, `corner.rs:749`, `sky_draw.rs:143`, `reflection_draw.rs:309`, `skinned_draw.rs:180`), `pick_depth_format` (renderer.rs:789) | module-by-module through L3.. — the field dies when the last ash-typed instance consumer migrates; the final landing removes it with ash. **PARTIAL COLLAPSE at L3h** (context-residue landing — §3a rows L3h-1..4): the context's `ffi_instance` field + accessor landed (the L3c ruling's form — the `create_instance` local BECOMES the field); the interior trio COLLAPSED (sky_draw's + corner.rs's property queries + resources.rs `find_memory_type`'s memory-properties query — the wrapper's regrown methods); `pick_depth_format` flipped onto `&FfiInstance` (renderer.rs:789's one-line caller conversion). Remaining riders: the last band's identical property queries (shadow/reflection/skinned — their own landings) — textures.rs ×2 (image format properties) RETIRED at L3k: both sites flipped onto `ctx.ffi_instance()` + the regrown Instance wrapper method (the §3a row L3k-2's growth) |
| 2 | `VulkanContext.device: ash::Device` — the veneer twin (`Device::load_with` — `device.rs:29`; the closure rides our GDPA via `Instance::get_device_proc_addr` — ash's exact device-level fetch path) | every cross-file device call (the passes, staging, capture, frame, swapchain — the 74-command surface's consumers) | same — L3.. module-by-module |
| 3 | `VulkanContext.surface_ext: ash::khr::surface::Instance` — KEPT for the CROSS-FILE consumers: `swapchain.rs:149/:456` (the capabilities queries) + `pick_surface_format` (context.rs, called from swapchain.rs:557). Rebuilt from an ash Entry constructed on OUR GIPA (`Entry::from_static_fn` + the public `StaticFn` field — both verified at source; NO second dlopen — `Entry::load` was NOT called; the transient ash Entry holds only the pointers). It ALSO served as the `vkDestroySurfaceKHR` owner for rung 1b's ladder (§2's L3f restatement). **Divergence record:** the brief's §2d premise ("surface_ext's call sites are ALL context-internal") is falsified by the tree — swapchain.rs's two capabilities sites are cross-file; swapchain.rs is not in this phase's ownership, so the field stayed ash for those consumers and the context-internal sites (the creation cluster's support/formats/present-modes queries + EVERY destroy_surface site) rode our `SurfaceLoader` instead. Two surface loaders coexisted; neither double-destroyed (only our loader destroyed on every normal path — the ash loader's sole destroy site was rung 1b's pathological arm, where it was the only available owner). | the brief's §2d intent (context-internal sites on our chain) is honored; the ash field was the named temporary | **COLLAPSED at L3f** (the swapchain landing — §3a rows L3f-1..): the capabilities method joined our `SurfaceLoader` (`get_physical_device_surface_capabilities`), swapchain.rs's two probes + `pick_surface_format` rerouted through it, and the ash field DIED with its transient Entry (seam 6) |
| 4 | `VulkanContext.swapchain_ext: ash::khr::swapchain::Device::new(&instance_veneer, &device_veneer)` (context.rs's new() — the `(&Instance, &Device)` signature verified at `extensions_generated.rs:9788`; its proc source: the instance veneer's `get_device_proc_addr` — our GDPA) | the 8 cross-file swapchain consumers (swapchain.rs's create/images/destroy trio + frame.rs's acquire ×2 + queue_present ×3) | **COLLAPSED at L3f** — `SwapchainTable` + `SwapchainLoader` landed (the five PFNs + table fields + signature probes pre-existed as L2 material — the 99-command surface; the wrapper/loader/method surface is this landing's growth); the loader's table resolves through the instance's `vkGetDeviceProcAddr` (ash's exact device-level fetch path — its generated swapchain loader's receivers verified at source: `extensions/khr/swapchain.rs`'s methods ride `self.handle` = the DEVICE) |
| 5 | `VulkanContext.entry: ffi::wrappers::Entry` — OUR type (the lifetime guard; the load-bearing never-read `library` field) | the library's whole lifetime | never collapses — it IS the survivor (the final landing removes ash, not this) |
| 6 | The transient ash Entry inside `new()` (`Entry::from_static_fn` on our GIPA — seam 3's construction vehicle) | the ash surface_ext construction only | **COLLAPSED at L3f with seam 3** — the `Entry::from_static_fn`/`StaticFn` block died with the field; `Entry::bootstrap_gipa` (built as ITS vehicle — the doc named the ash-veneer reconstruction) was removed as dead material (zero remaining callers; the ash Instance veneer's reconstruction rides **`Instance::get_proc_addr`** — context.rs's `load_with` closure, the actual path; the L2-era `Entry::instance_proc_addr` method named here originally was ITSELF dead — zero callers, masked by the module-level dead_code allow — deleted at the L3f review's seam audit, the seventh finding, with the doc truth-upped). The rung-1b destroy owner restated (§2). |
| 7 | `capture.rs`'s `validation_callback` — the four parameter types + return now the ffi transcriptions (`types::DebugUtilsMessageSeverityFlagsEXT` / `MessageTypeFlagsEXT` / `*const types::DebugUtilsMessengerCallbackDataEXT` / `-> types::Bool32`); the signature parity was proven by L2a's battery (`debug_utils_callback_pfn_signature_shape`) and re-proven by the compiler at the `Some(validation_callback)` coercions in `context.rs` (the ffi `DebugUtilsMessengerCreateInfoEXT.pfn_user_callback` field) | the validation messenger's callback chain | already collapsed (the signature is ffi-native; no ash type rides it) |
| 8 | The raw-handle conversions at the destroy/field sites — `types::DebugUtilsMessengerEXT::from_raw(messenger.as_raw())` (the manifest's messenger destroy), `types::SurfaceKHR::from_raw(surface.as_raw())` (the manifest + ladders' surface destroys), the context-literal conversions (physical_device/graphics_queue/pipeline_cache/messenger/supported_present_modes: ffi → ash via `from_raw`) | the ash-typed fields meeting our loaders' currency | the final landing (the fields become ffi types when their consumers migrate) |
| 9 | `RendererError::DeviceSelection.error: ash::vk::Result` — the selection ladder's typed errors convert our `types::Result` via `vk::Result::from_raw(error.as_raw())` (`context.rs`'s `device_query_failed` — the value-identical raw seam; both shapes are the registry's i32 codes, the L2a parity battery pins the variant values) | the fail-closed selection refusals + their Display consumers | the final landing (the error surface's own migration) |
| 10 | The three creation-path message sites (`create_instance`/`create_device`/`messenger`) moved from ash's `Result` Display (human-readable descriptions) to our `Result`'s Debug (ash-identical variant names — L2a's message-shape design; the same form `RendererError::vk` itself uses). Same codes, same refusals, same arms — the text form changed, recorded here as the bounded intentional text change (the brief's no-drift list — Vulkan 1.1, extension plan, validation gating, teardown order — is untouched) | the refusal messages | never — the house form IS the variant-name Debug (the ash Display sugar was ash's own) |

**The bootstrap-chain divergence record (the brief's §2a table split,
spec-corrected):** the brief places "the bootstrap proc-address fns"
(plural) in `EntryTable`. The registry's `vkGetInstanceProcAddr`
behavior table (fetched at the L2b session, KhronosGroup/Vulkan-Docs
v1.3-extensions man page) lists exactly FOUR global commands
(`vkEnumerateInstanceVersion`, `vkEnumerateInstanceExtensionProperties`,
`vkEnumerateInstanceLayerProperties`, `vkCreateInstance`) —
`vkGetDeviceProcAddr` is NOT among them, so `GIPA(NULL,
"vkGetDeviceProcAddr")` is not spec-guaranteed (pre-1.2 loaders may
return NULL). The spec-legal fetch is GIPA with a VALID instance —
which is ash's exact chain (its `InstanceFnV1_0` loads
`get_device_proc_addr` via `GIPA(instance, name)` — `instance.rs`'s
`load_with` closure + `tables.rs`'s InstanceFnV1_0). The landed shape:
`EntryTable` = GIPA (the dlsym'd bootstrap) + the 2 entry commands;
`InstanceTable` = the 9 instance commands + `get_device_proc_addr` (the
10th field, loaded via GIPA(instance)); `DeviceTable` via GDPA(device)
(ash's exact choice — `device.rs:22-27`'s `Device::load` rides
`instance_fn.get_device_proc_addr`; the generated device-level extension
loaders do too — `extensions_generated.rs`'s `Device::new` at :9788
rides `instance.get_device_proc_addr`). The design §3's own wording
("the proc-address bootstrap ITSELF", singular) is what the landed shape
follows; the brief's plural phrasing is recorded here as superseded by
the spec table + ash's source.

---

## 4. The landing's gate numbers (the record)

### 4a. The CI fix round (2026-12-09, post-push — the lavapipe + windows teeth doing their work)

The first CI run on PR #216 caught three defects the local pod could not
see (no lavapipe device locally; the sdl3-sys MSVC build script walls off
local windows-target checks):

1. **`queueCount = 0` in the migrated `DeviceQueueCreateInfo`** — the
   lavapipe validation layer refused device creation
   (`VUID-VkDeviceQueueCreateInfo-queueCount-arraylength` +
   the follow-on `vkGetDeviceQueue` queueIndex error — exactly 2
   validation errors, both this root cause). ash's `queue_priorities(&[1.0])`
   builder derived the count from the slice; our manual construction
   stated the pointer but not the count. **The standing law this sets for
   EVERY later consumer landing: a manual `*CreateInfo` construction must
   state each count/pointer pair explicitly (count = the same slice's
   `len()` as the pointer rides) — ash's builder sugar enforced this
   invisibly, the transcription does not.** The fix names the pair at the
   site; every other count/pointer pair in the migrated cluster was
   audited correct (`enabled_extension_count`/`pp_enabled_extension_names`,
   `enabled_layer_count`/`pp_enabled_layer_names`,
   `enabled_validation_feature_count`/`p_enabled_validation_features`,
   `queue_create_info_count`/`p_queue_create_infos` — all `.len()`-derived
   from the same slice the pointer reads).
2. **The windows arm's `c_int` import was unused** (the unix externs use
   it; the windows arm typed `FreeLibrary`'s BOOL return as bare `i32`) —
   fixed by typing it `c_int` (the C truth; keeps the shared import live
   on both arms). Caught by windows clippy, which compiles the cfg arm
   the Linux pod never sees.
3. **A doc comment on the windows extern block** (the same defect class
   as the unix one fixed pre-landing) — converted to a regular comment.

The validation-enabled smoke leg catching a real construction defect at
the FIRST real-device execution of the hand-rolled chain is the paired
protocol working as designed: CI/lavapipe is correctness-only, and it
earned its keep before any rig time was spent.

**Round 2 (bd29903): the count-symmetry law.** CI round 2 caught the
Windows renderer legs at 439 vs 441 — the platform battery was cfg-gated
per arm (the fail-closed test cfg(unix); the flags pair split
linux-family/apple with no Windows arm), breaking the crate's standing
zero-cfg-gated-tests law (the workflow's cross-platform count inference
grep-verifies it) and leaving the LoadLibraryA arm — the DE-4 rig's arm
— untested. Ruling (lead, with the standing orchestrator): EQUALIZE,
never per-OS pins. The restructure: the fail-closed test runs everywhere
(its body was already platform-independent); the flags tests merged into
one `loading_configuration` test with cfg statements inside — unix
`OPEN_FLAGS == RTLD_LAZY`, apple `1 | 4`, Windows the ANSI loader-name
form. Three platform tests on every platform; the count is 441
everywhere. **Standing law for every future landing: no `#[cfg]`-gated
`#[test]` in engine-renderer — per-platform arms ride cfg statements
inside one test, and the push-time gate includes a grep for cfg-gated
tests.**

- **Test suite:** 432/0/0 at base `e412f88` (the L2a landing's measured
  baseline — `l2b-baseline-tests.txt`) → **441/0/0 at the L2b state**
  (`l2b-tests-final.txt`). The +9, itemized (every added test named):
  the `ffi::tables` battery (9 tests — `tables.rs`'s test module):
  1. `the_entry_table_roundtrip_places_every_command_under_its_registry_name`
  2. `the_instance_table_roundtrip_places_every_command_under_its_registry_name`
  3. `the_device_table_roundtrip_places_every_command_under_its_registry_name`
  4. `the_surface_table_roundtrip_places_every_command_under_its_registry_name`
  5. `the_debug_utils_table_loads_unconditionally_with_guarded_trampolines`
  6. `a_missing_entry_table_entry_refuses_construction_naming_the_command`
  7. `a_missing_instance_table_entry_refuses_construction_naming_the_command`
  8. `a_missing_device_table_entry_refuses_construction_naming_the_command`
  9. `a_missing_surface_table_entry_refuses_construction_naming_the_command`
  No existing test weakened or removed; the capture/publication oracles
  EXACT (the 82 integration tests byte-unchanged — their counts move
  13/17/11/4/15/11/11 + the lib's 350→359).
- **A tenth candidate test was NOT landed:** a should_panic test calling
  the debug-utils trampoline — measured: the trampoline is
  `extern "system"`, so the language's panic-at-the-FFI-boundary law
  makes it an ABORT (uncatchable by should_panic). The trampoline
  witness is the field-equality battery (#5) + the documented reach
  semantics (§1c). Recorded, not faked.
- **fmt:** `cargo fmt --all -- --check` exit 0.
- **clippy:** `cargo clippy --locked --workspace --all-targets -- -D
  warnings` exit 0 (`l2b-clippy-run4.txt`). The `ffi/mod.rs` module-level
  `dead_code` allow is KEPT, dated + refreshed for L2b: the unconsumed
  remainder after L2b is the L3-phase transcription types + the table
  fields without wrapper methods yet (the design's derivation rule —
  the table carries all 99 commands; the methods grow per landing) +
  the swapchain-adjacent PFNs. The allow's collapse law stands (removed
  the moment the remainder is empty; MUST NOT survive the final landing).
- **CI gate scripts:** `scripts/ci-count-gate-selftest.sh` exit 0 +
  `scripts/ci-docs-gate.sh` exit 0 (`l2b-ci-count-gate.txt` /
  `l2b-ci-docs-gate.txt`).
- **The workflow count pin is STALE at base (pre-existing, disclosed):**
  `.github/workflows/engine-ci.yml` pins `expected=411` (the renderer
  shard, :2013 + the release step :649) while the base `e412f88`
  measures 432 (the L2a landing's +21) — the pin update belongs to the
  lead's PR assembly (workflows are outside this lane's file ownership;
  recorded here so the lead's gate run does not attribute the mismatch
  to L2b). The L2b state measures 441 — the pin must move 411→441 (or
  the lead's chosen landing-time number) with the itemized reason above.
- **Refusal-string equivalence (both loader arms — the brief's §2c
  duty):** the library-open failure path is byte-identical in shape —
  ash's `LoadingError::LibraryLoadFailure(libloading::Error)` Display
  delegates to libloading's `Error::DlOpen { desc }` Display = the raw
  `dlerror()` text (`libloading-0.8.9/src/error.rs`'s `DlOpen` arm +
  `os/unix/mod.rs:205`'s capture; `ash`'s `LoadingError` Display at
  `entry.rs:378-386`); our `LoadError`'s Display writes the captured
  text verbatim with libloading's `DlOpenUnknown` fallback wording
  (`ffi/platform.rs:199-228` — L2a's verified parity). System arm:
  `no_stack_refusal(&format!("{error}"), ...)` folds it into
  "no system Vulkan loader ({text})..." — unchanged composition
  (`loader_stack.rs`). Bundled arm: "the bundled Vulkan loader {path}
  could not be opened ({text}); restore the alpha's original files" —
  unchanged composition. NEW failure class (recorded): a missing
  required entry (the `EntryError::Missing` arm) surfaces the typed
  refusal DIRECTLY ("Vulkan error: the Vulkan loader did not provide the
  required entry point vkX — refusing to construct") rather than folded
  into a NoLoader parenthetical — the loader is present but incomplete,
  and "no system Vulkan loader available" would misdescribe it. The
  bundled arm's CStr conversion of the loader path gains an
  interior-NUL impossible-corner typed refusal ("the bundled Vulkan
  loader path is not a C string" — the same discipline
  `open_sdl_loader` already applies to the same path; impossible on the
  POSIX filesystems the bundled arm runs on).
- **The census re-pin:** inventory §3 + design §1/§3/§5 re-pinned to the
  99-command re-census (entry 2, bootstrap 2, instance 9, device 74,
  surface 5, debug_utils 2, swapchain 5) with the dated
  re-measurement note — the surgical-edits-only law honored (the
  original histograms stand as the original measurement; the note
  supersedes the unique counts + carries the methodology + the
  evidence pointers). Site-count citation correction (the brief's
  examples vs the measured tree): `create_graphics_pipelines` ×14
  TOTAL (pipelines.rs ×5 + the pass families ×9 — the brief's "×14
  pipelines.rs" reads as pipelines.rs-only); `map_memory` ×2
  (resources.rs:245/:472 — the brief's "×27 staging.rs" does not match
  the tree at `e412f88`; `rg -c "\.map_memory\(" vulkan/` = 2, measured
  at the L2b session); `wait_for_fences` ×8 (6 files). The durable
  note cites the MEASURED numbers.

---

## 5. What this artifact does not claim

- No Vulkan-side runtime verification happened (no loader on this pod —
  the CPU legs only); the creation path's first live exercise is the CI/
  lavapipe correctness legs + the owner's rig. The bootstrap's teeth
  here are the table batteries + the RED doctors + the fail-closed
  construction law.
- The seam inventory is the L2b state's seams — L3's landings add/close
  seams as neighbors migrate; the final landing removes ash AND every
  remaining seam atomically (design §9).
---

### §4b — the law's second extension (2026-12-11, the L3j smoke catch)

The CI offscreen smoke SEGV'd on the L3j head (exit 139, no validation
error — a raw crash): the atlas binding's manual transcription left
`descriptor_count` at Default (0) while `p_immutable_samplers` rode a
1-sampler array. **ash's `immutable_samplers(&slice)` builder derives
`descriptor_count = slice.len()`** (definitions.rs:3537-3538 — the
`queue_priorities` sugar's exact twin), so the original binding was
descriptorCount=1; the landing's "the builder left it unset" reading
was a rationalization, and the crash was the proof. **The
count/pointer-pair law EXTENDS to every BUILDER-DERIVED count in
NESTED structs** — not just create-info-level pairs: any field a slice
pointer rides, in any struct of the construction, states its count
explicitly from that slice's len (immutable_samplers now joins
queue_priorities and the descriptor-write pairs). The other two
binding sites of the landing were verified correct (corner states 1
explicitly; shadow's converter copies the builder-derived value).

## 5. The Ergo review round (2026-12-09) — the four findings and their fixes

The review of PR #216 returned REQUEST-CHANGES with three code defects and
one doc/impl mismatch; all four are fixed at the review-round commits, each
with the discipline the review asked the landing to bank:

1. **BLOCKER — wrong PFN signatures** (types.rs): `PFN_vkCreateSwapchainKHR`
   carried FIVE parameters (the duplicated create-info traces to the
   REGISTRY'S OWN DATA at tag v1.3.281 — vk.xml declares `pCreateInfo`
   twice, the second with `api="vulkansc"`, the Vulkan-SC profile variant
   the transcription's naming law drops; the L2a PFN missed the filter
   there); `PFN_vkAllocationFunction`/`PFN_vkReallocationFunction`
   returned `()` instead of `*mut c_void` (ash definitions.rs:527-544 and
   the registry both say `void*`). **The discipline that makes the class
   impossible to recur: `ffi/signatures.rs` — 99 compile-time signature
   probes generated FROM vk.xml by an independent fail-closed generator
   (`~/.local/state/opencode/wave-e5-evidence/gen-signatures.py`), each
   assigning a registry-derived expected shape to the transcription's PFN
   alias. A wrong param count, duplication, order, or return type is a
   COMPILE ERROR — the class the size/align battery is blind to (any two
   fn pointers are pointer-sized). RED doctor: re-breaking the swapchain
   PFN fails compilation with a self-describing error
   (`l2b-red-doctor-signatures.txt`). The probe generation itself caught
   the vulkansc duplication BEFORE the doctor did.
2. **HIGH — enumeration not ash-equivalent** (wrappers.rs's `enumerate`):
   one fill + `Err(INCOMPLETE)` where ash retries, and the original-length
   vector kept phantom default-filled entries when the driver writes a
   smaller final count. Fixed to ash's exact `read_into_defaulted_vector`
   loop (prelude.rs): the count/fill pair repeats on INCOMPLETE; on
   SUCCESS the vector truncates to the WRITTEN count. Witnesses: the four
   `enumeration_*` tests (retry-until-complete, truncate-on-shrink,
   count-query error, empty list).
3. **HIGH — create-success + table-load-failure leaked live handles**
   (wrappers.rs): `create_instance`/`create_device` returned the typed
   refusal via `?` AFTER the Vulkan object existed — the instance leaked,
   and the device path let the caller's ladder destroy the instance with
   a live device attached. Fixed with the two rungs 1a/5a above (the
   constructor destroys its own just-created handle through the GIPA
   chain before the refusal escapes) + the scripted-GIPA failure-rungs
   battery proving exactly-once by the correct owner. The seam:
   `create_instance_with_gipa` (the battery's injection point; production
   passes the bootstrap's real GIPA).
4. **LOW — loader diagnostics overclaim** (platform.rs): the docs claimed
   post-dlsym dlerror capture/disambiguation; `symbol()` only clears
   dlerror and merges the two NULL arms. The DOC is corrected to the
   merged-None semantics — ash's own exact behavior
   (`StaticFn::load_checked` maps both the lookup error and the null
   symbol value to the same null pointer; entry.rs:330-340) — with the
   open-failure path's capture (which IS implemented) distinguished.

Also fixed in the round (found by the lead while landing the rung battery):
`LibraryHandle`'s Drop now skips a NULL inner handle — only the battery's
unopened handle ever holds one (production opens fail before
construction), and `dlclose(NULL)` is not a POSIX contract; without the
guard a panicking test's unwind-drop segfaulted.

**The count pin moves once more with this round:** the renderer suite is
**447/0/0** (441 + 4 enumerate-semantics tests + 2 failure-rung tests;
every existing test untouched).

### §3a — the consumer-band seam inventory (the L3.. landings' rows; folded as each lands)

| # | Seam | What rides it | Collapse landing |
|---|---|---|---|
| L3a-1 | `VulkanContext.ffi_device` (OURS) coexisting with `VulkanContext.device` (the ash veneer) — ONE `create_device` call, ONE DeviceTable load, two wrapper faces | the migrated passes' device surface vs every un-migrated caller's | the LAST consumer's landing — the veneer and the accessor die together (design §9) |
| L3a-2 | frame.rs's seam pair (the SceneTargetPipelines construction + the record_corner_scene call) | the main frame pass's ash-typed pipelines/cmd/sets meeting scene_record's ffi pub interface | frame.rs's own migration (the design §8 mid band) |
| L3a-3 | post_draw.rs's seam pair (the same two shapes, the HDR arm) | the HDR pass's ash-typed pipelines/cmd/sets meeting the same interface | post_draw.rs's own migration (the design's LAST band item) |
| L3a-4 | scene_record's 15 interior crossings | scene_record's ffi types meeting 7 un-migrated callee modules (reflection_draw, proxy_draw, corner, sky_draw, shadow_draw, skinned_draw, pipelines) | each callee's own landing (each site's comment names it) |
| L3b-1 | sky_draw's interior crossings — the migrated state meeting un-migrated producers + context fields: `create_mapped_buffer` (resources.rs — the ash-typed usage flag + the returned buffer/memory handles), `create_sets` + the ash-typed `DescriptorSetLayoutBinding`/`DescriptorPoolSize` construction feeding it (descriptors.rs — the returned pool/layout/set; **COLLAPSED at L3j — the descriptors migration**: sky_draw's construction is ftypes-currency now and the pool/layout/set assignments are same-typed handoffs, the write-block's identity round-trip folded per the L3b truth-up law — §3a row L3j-3), `create_shader_module` (resources.rs — the returned module), the ash Instance veneer's property query (`ctx.instance`/`ctx.physical_device`), and `ctx.pipeline_cache` (ash-typed field) | sky_draw's ffi-typed state meeting the ash-typed helpers + context fields — each conversion a value-identical raw round-trip named at sky_draw's edge | PARTIAL COLLAPSE through the owners' landings: resources.rs's seam COLLAPSED at L3g (L3g-3); the descriptors.rs seam COLLAPSED at L3j (§3a row L3j-1..4); the context-residue landing closed the instance-query + pipeline_cache halves (L3h-1..5 rows) — the remaining sky_draw seams: NONE (every named crossing on this row has a collapse record now) |
| L3b-2 | scene_record.rs's sky bind (:406 `set_and_layout` — L3a-4 crossing #4's designated collapse point) | sky_draw's ffi returns meeting scene_record's bind call | **COLLAPSED** — the lead's ruling (2026-12-09) extended ownership to the site (the census had found it outside the named three; STOP-AND-RECORD held the landing); the L3b follow-up truth-up commit folded the identity round-trip into the same-typed handoff (the landing that made a seam stale owns its truth-up) |
| L3b-3 | frame.rs's SceneTargetPipelines sky field (:2687 `pipes.sky…map(…s.pipeline()…)`) | sky_draw's ffi pipeline handle meeting frame.rs's ffi SceneTargetPipelines field | **the site's conversion COLLAPSED** — the ruling + the L3b follow-up truth-up commit (same class as L3b-2); the site stays NAMED as part of frame.rs's seam, awaiting frame.rs's own migration for its REST of crossings (the design §8 mid band) |
| L3b-4 | pipelines.rs's seam pair (:1013 `ensure_sky_resources`'s render_pass conversion + :1301 `set_and_layout().1` → `ensure_sky_hdr`'s layout conversion) | pipelines' ash-typed render pass + post_draw's ash-typed layout parameter meeting sky_draw's ffi surface | pipelines.rs's own migration (the design §8 mid band; the ensure_sky_hdr parameter half collapses at post_draw.rs's landing) |
| L3c-1 | corner.rs's interior crossings — the migrated state meeting un-migrated producers + helpers + context fields: `create_mapped_buffer` + `create_device_local_buffer_pair`/`_staged`/`_with_data` (resources.rs — the ash-typed usage flags + the returned buffer/memory handles), `create_sets_sized` + the ash-typed `DescriptorSetLayoutBinding`/`DescriptorPoolSize` construction feeding it (descriptors.rs — the returned pool/layout/sets; **COLLAPSED at L3j — the descriptors migration**: corner's construction is ftypes-currency now and the pool/layout/sets assignments are same-typed handoffs; the scene_sampler's textures.rs sampler face keeps its named edge — `ftypes::Sampler::from_raw(scene_sampler.as_raw())` at the construction, collapsing at textures.rs's landing — §3a row L3j-3), `Texture::upload*`/`create_pooled_image`/`generate_mip_chain` (textures.rs — the ash extents + views), `SamplerPool::with_address_mode`/`ensure_for`/`nearest` (textures.rs — the samplers), the staging batch edges `StagingDestination`/`record_buffer_copy`/`record_tiled_texture_copy` (staging.rs — flipped to the ffi faces at L3i; corner's buffer/record sites are same-typed handoffs now, its image/spec sites convert the Texture's ash handles at their edges — named, collapsing at textures.rs's landing), and the ash Instance veneer's property query (`ctx.instance`/`ctx.physical_device`) | corner's ffi-typed state meeting the ash-typed helpers + context fields — each conversion a value-identical raw round-trip named at corner's edge | each owner's landing: resources.rs + descriptors.rs + textures.rs + staging.rs (the design §8 mid-module band) — PARTIAL COLLAPSE at L3i (the staging migration): staging.rs's edges COLLAPSED (the faces are ffi now — the L3i-3 row's dispositions; the remainder keeps its named seams). PARTIAL COLLAPSE at L3j (the descriptors migration): the descriptors.rs edges COLLAPSED (the faces are ffi — the L3j-3 row's dispositions; corner's construction is ftypes-currency now, its sampler edge keeps the named textures.rs seam). The instance query → the context-residue landing (the lead's L3c RULING: our Instance wrapper ALREADY carries `get_physical_device_properties` — what is missing is the context's Instance face (no field, no accessor; the FfiInstance is a `new()` local); the accessor would add coexistence machinery for ONE site, so the query stays the sky_draw interior-seam form — sky_draw's IDENTICAL query collapses at the same landing, in one stroke) |
| L3c-2 | frame.rs's `validate_proxy_materials` (:1083-1085 — `material_set` ×3 → the `[vk::DescriptorSet; 3]` return feeding the proxy draws) | corner's ffi sets meeting the ash-typed return proxy_draw.rs consumes | proxy_draw.rs's landing (design §8's small-pass band — the next consumer) |
| L3c-3 | scene_record.rs's two `draw` crossings (:465 the shadowed arm — layout/sets from shadow_draw's ash-typed `shadowed()`; :653 the ordinary arm — `pipes.lit_layout`) | the L3a-4 row's designated corner collapse point — ARRIVED at this landing | the cmd argument COLLAPSED here (same-typed ffi handoff — the lead's L3b truth-up law); the layout/sets arguments stay named conversions — the shadowed arm's collapse at shadow_draw.rs's landing (L3c-5's owner), the ordinary arm's at pipelines.rs's landing (L3c-4's owner) |
| L3c-4 | pipelines.rs's `assemble_corner_pipeline_objects` (:1821 — `corner.layout` → the ash `create_pipeline_layout`'s set-layouts slice) | corner's ffi layout field meeting pipelines' ash-typed layout creation (the group's scoped owner, unchanged) | pipelines.rs's own migration (the design §8 mid band) |
| L3c-5 | shadow_draw.rs's corner seams (:445 `repeat_sampler` → the ash immutable-sampler binding; :481 `albedo_view` → the ash image write; :833/:886 `mesh`/`index_binding` → the ash vertex/index buffer binds; the two pure-Option `index_binding` reads at the visible-plan arms compile through unchanged) | corner's ffi handles meeting shadow_draw's ash binding/binding-path currency (the whole-object `&CornerResources` passes are crossings-free) | shadow_draw.rs's own migration (the design §8 LAST band — the large draw passes) |
| L3c-6 | reflection_draw.rs's corner seams (:414 `repeat_sampler`; :968/:992 the lit pass's `mesh`/`index_binding` binds; :1225/:1257 the ground re-draw's; :1606 `albedo_view` → the ash image write; :1671 `frame_buffer` → the ash buffer write; the two pure-Option `index_binding` reads compile through unchanged) | corner's ffi handles meeting reflection_draw's ash binding/write currency | reflection_draw.rs's own migration (the design §8 LAST band) |
| L3c-7 | skinned_draw.rs's corner seams (:403/:1242 `nearest_sampler` → the ash immutable-sampler bindings; :433/:1267/:1366 `texture_view` → the ash image writes; :436/:439/:1269/:1368 `uniform_buffer` → the ash buffer writes; `frame_params_size`/`material_offset` are CPU — no crossing) | corner's ffi handles meeting skinned_draw's ash binding/write currency (the `shadows.frame_buffer()`/`retained.pose_buffer()` reads are the shadow/skinned states' own — no crossing) | skinned_draw.rs's own migration (the design §8 LAST band) |
| L3d-1 | proxy_draw.rs's interior crossings — the migrated state meeting un-migrated producers + helpers: `create_mapped_buffer` (resources.rs — the ash usage flag + the returned buffer/memory handles, ×2 sites: the indirect carve's construction + the instance carve's creation), `create_device_local_buffer_staged`/`_with_data` (resources.rs — the three mesh-VBO pairs, each a staged/monolithic tournament), `ScopedMappedBuffer::create`/`commit` (resources.rs — the CA-11 growth guard, ash-typed committed handles), and the staging batch edges (`begin_staging_batch`/`flush` — CPU-typed at proxy's edge; the VBO destination registrations live INSIDE the un-migrated helpers) | proxy_draw's ffi-typed state meeting the ash-typed helpers — every conversion a value-identical raw round-trip named at proxy_draw's edge (helper arguments keep the ash usage flags — the sky_draw seam #2 form); the surviving `vk::` code reads are exactly these nine usage flags + the Handle trait import | each owner's landing: resources.rs (+ staging.rs registrations) — the design §8 mid-module band |
| L3d-2 | scene_record.rs's proxy family — 7 COLLAPSES (the draw_opaque_kinds/draw_rain_kind cmd crossings — the L3a-4 class's proxy half, ARRIVED; ProxyPipelines ×2 arms — SceneTargetPipelines is ffi since L3a; shadowed arm's rain_bind.set + ordinary arm's vehicle/rain bind sets — the proxy_sets array has been ffi-typed since L3a) + 7 NEW named conversions at the caller's edge (the shadowed family's layout/set from skinned_draw.rs's ShadowedProxyResources bind accessors; the ordinary arm's retained pipeline_layout/set — the base "NO L3a seam" premise inverted by this landing, the value crosses the ffi chain now; the bind-struct layouts from pipelines.rs's `proxy_layout` ×3) | proxy_draw's ffi bind structs meeting skinned_draw.rs's + pipelines.rs's un-migrated currency — each conversion value-identical (the lead's L3b truth-up law applied to the collapses) | skinned_draw.rs's landing (family layout/set + the retained accessors) + pipelines.rs's landing (proxy_layout) — designs §8 mid/LAST bands |
| L3d-3 | skinned_draw.rs's record_depth_casts proxy seams ×6 — bind_kind_buffers's cmd ×2 (ffi cmd parameter), the instance carve's handle ×2 (`proxy.instances()` → this file's ash bind currency), the indirect buffer's handle ×2 (`indirect.buffer()` → this file's ash cmd_draw_indirect) — plus the `ftypes` import the cmd conversions ride | proxy_draw's ffi handles meeting skinned_draw's un-migrated ash recording signatures (the depth-cast path's WHOLE-STATE param passes carry no handle crossing) | skinned_draw.rs's own migration (the design §8 LAST band — the file takes all six) |
| L3d-4 | frame.rs's validate_proxy_materials :1083-1099 — the L3c-2 seam's premise REFUTED by this landing's tree-walk: the binder migrated, but the `[vk::DescriptorSet; 3]` return never fed it — the array is frame.rs's OWN plumbing currency (the scene recorder's feed at the record_corner_scene call edge — the L3a-2 pair — and the post chain's recorder through post_draw.rs's `PostFrameInputs.proxy_sets` field, same class) | corner's ffi sets validated into frame's ash-typed array; the corpus of consumers is scene_record + post_draw, both via their own edges | frame.rs's own migration (the design §8 mid band — with the L3a-2 pair); the three from_raw conversions stay NAMED (comment truth-up folded into the L3d landing — the truth-up law) |
| L3e-1 | capture.rs's interior crossings (the L3d-1's exact class, one module later): `create_mapped_buffer` (resources.rs — the ash `TRANSFER_DST` usage flag + `DeviceSize` cast ride its un-migrated signature; the returned buffer/memory pair round-trips value-identically to ffi at ensure's construction — the sky_draw seam #2 / L3d-1 form), the swapchain `swapchain.format` read (ensure's footprint arg + the reuse/matches format comparisons — swapchain.rs is the un-migrated mid-band NEIGHBOR: `capture_format_footprint(format: vk::Format)`'s ash signature face is the seam, matching() converts its parameter inside), frame.rs's ash `in_flight` fence feeding the ffi `wait_for_fences` wrapper (the take-path fence-proof edge — same-typed handoff at frame.rs's migration), the `RendererError::vk` error-result seam (the wrapper's ffi Result converts through `vk::Result::from_raw` at take_capture's map_err — the L2b artifact seam #9's exact shape; the error surface's own migration is the final landing's), and shadow_draw.rs's ash `readback_buffer()` meeting the ffi `ShadowReadbackState.buffer` identity compare in take_shadow_readback (the L3c-7 class — the LAST band) | capture.rs's ffi-typed readback state + record/take functions meeting the un-migrated producers/helpers — each conversion a value-identical raw round-trip named at its edge; the module's own device surface (4 sites — unmap/destroy_buffer/free_memory via L3b members + wait_for_fences grown this landing) wholly on `ctx.ffi_device()` | each owner's landing: resources.rs (the usage-flag/handle halves — the L3d-1 owner), swapchain.rs (the format face, this band's NEXT), frame.rs (the fence + in_flight — the L3a-2 pair), shadow_draw.rs (the readback pair — the LAST band), the error surface (the final landing) |
| L3e-2 | frame.rs's capture-path conversion region ×3 — the DEST-buffer round-trip at `cmd_copy_image_to_buffer` (the :3044 call's buffer arg), the same handle at the buffer-barrier's `.buffer(...)` (:3058), and the ffi `shadow_readback.buffer` publish assignment (:3153 — the shadow state's ash `readback_buffer()` output; collapse rides shadow_draw.rs's migration). The `matches(..., swapchain.format, ...)` call (:2998) needs NO conversion this landing — both faces ash until swapchain.rs migrates (named at capture.rs's interior seam instead) | capture.rs's ffi-typed readback-state fields meeting frame.rs's un-migrated ash record/barrier/publication currency | frame.rs's own migration (the design §8 mid band — the L3a-2 pair's file); shadow_draw.rs for the :3153 half |
| L3e-3 | wrappers.rs's L3e growth — EXACTLY ONE method (`wait_for_fences`: the four-site receiver-typed set minus the three L3b members already on the surface; the survey's fourth member is a multiline chain — the L2a/L3b/L3c/L3d class, caught once more; table field :369 + load :785 + roundtrip witness :1563 + signature probe signatures.rs:374-384 all pre-existed as L2 material — the wrapper was the only missing piece; the count/pointer pair law stated — fenceCount = the slice's len(); waitAll = VK_TRUE/VK_FALSE 1/0; the Result rides UNMAPPED the create_pipeline_cache shape) + the module doc's L3e clause | the capture take's fence-wait (the take path's fence proof — the only wait this module performs; the tree's other `wait_for_fences` sites ride the ash veneer until their owners' landings) — ZERO Instance methods grew (capture carries no instance-level query — the proxy_draw §2d pattern) | the final landing (the ash veneer dies with its last consumer — L3a-1's collapse law) |
| L3e-4 | the pub-shape holding (this landing's distinctive law — the DE-4 harness commitment): capture.rs's FIVE pub items (`CapturedFrame`, `CaptureFormat`, `CaptureHandshake`, `CaptureFrameEvent`, `capture_publication`) are pure-CPU — zero vk:: rides them — and byte-identical before/after (the diff-level listing: `wave-e5-evidence/l3e-pub-shape.txt`, 23 declarations, extractor diff exit 0); the engine-slice/engine-shell harness consumes them via the lib.rs re-export chain — the pub-shape is HELD with no seam needed at the pub edge. `capture_format_footprint`'s `vk::Format` parameter (the brief's named tripwire) verified: pub(crate) — ZERO external consumers, structurally impossible in engine-slice/engine-shell (compiler-enforced) — internal-only reads (ensure + the module's own tests); its signature HELD as an ash face (the swapchain.rs seam, L3e-1) rather than churned | the DE-4 capture harness + every engine-slice render leg (the request/take veneer on renderer.rs — untouched — carries the CapturedFrame values; capture_publication_witness + census_composition legs compile/execute unchanged); the policy_tests' cache-validation pair adapted WIRING-ONLY (field currencies to the ffi transcriptions — the same handle value `from_raw(1)` and the same format codes; the matches/footprint calls ride the kept ash faces — zero semantic movement, zero weakened assertions) | n/a — the seam IS the record (this row's evidence); the harness's pub contract survives every remaining mid-band landing unchanged |
| L3f-1 | swapchain.rs's pub FACE holds its ash currency (the brief's "wholly ffi" premise falsified by the ownership wall — the fifth landing's census-correction class): `SwapchainState`'s fields, `new()`'s params, `drawable_extent`'s return stay `vk::`-typed; the frame-currency boundary conversions (handles/enums ↔ ffi, all value-identical raw round-trips, named at each site) collapse only when the field-currency consumers migrate. Consumers: renderer.rs (owns the state; ::new; destroy; present_mode/alpha/format/extent reads), frame_prepare.rs (extent/generation/views/depth_format/drawable_extent), pipelines.rs (:1231/:1312 format+depth_format args), capture.rs (format/extent/transfer_src reads — the L3f-4 record: byte-identical, ZERO edits, outside ownership), frame.rs (acquire/present — L3f-3) — ALL outside this landing's file ownership except frame's seam sites (the review's correction: capture.rs is byte-identical and never an ownership exception — only the frame seam sites belong); dropping the field types here would have forced edits into four forbidden files. ONE intentional pub-crate signature flip: `surface_extent_unavailable`'s parameter (vk → ffi — zero external consumers, not re-exported by vulkan.rs; only drawable_extent + the module's own tests call it; the evidence `wave-e5-evidence/l3f-pub-shape.txt`: 28 declarations, this is the sole diff) | the pub face vs the un-migrated callers' currency | the field-currency collapse rides frame.rs's own migration (§8 mid band) — by then every boundary conversion is a same-typed handoff |
| L3f-2 | the three L2-era seams COLLAPSED (§3's rows 3/4/6): `surface_ext` + the transient ash Entry (seam 6; `bootstrap_gipa` — its vehicle — removed as dead material, zero remaining callers), `swapchain_ext` (seam 4) → `SwapchainLoader::new(&instance, &device)` with its own fail-closed ladder rung (§2's 5b); the capabilities method joined `SurfaceLoader` (`get_physical_device_surface_capabilities`) and `pick_surface_format` rerouted through it (the offered pairs convert to the decision function's ash-typed currency inside — `textures::surface_format_decision` stays ash until textures.rs's landing) | context.rs's surface/swapchain loader fields vs every former ash seam site | DONE (this row IS the collapse; the rung-1b owner restated at §2) |
| L3f-3 | frame.rs's acquire/present quintet — the named conversions at the seam sites: the swapchain/semaphore/queue handles convert vk→ffi (`from_raw` — the state's fields stay ash currency until frame.rs's own migration); the three `PresentInfoKHR` constructions are now MANUAL (TWO count/pointer pairs — `wait_semaphore_count` = the wait slice's `len()` riding `p_wait_semaphores`, and `swapchain_count` = the swapchain slice's `len()` riding `p_swapchains` AND bounding `p_image_indices` (the registry's own pairing — there is no third image-index count; the review's correction); the L2b count/pointer-pair law; `p_results` null, ash parity); the result arms normalize `types::Result` → `vk::Result` at the call edge (value-identical — both chains carry the registry's own codes; the `RendererError::vk` choke point + the ERROR_OUT_OF_DATE/TIMEOUT match arms unchanged) | the migrated loader calls vs frame.rs's own ash recording currency (the scene_record/post_draw seams on the same file stay named for frame.rs's own migration) | frame.rs's own migration (design §8 mid band — the L3a-2 pair's file; every conversion then a same-typed handoff) |
| L3f-4 | L3e-1's footprint-face seam (#1/#2/#4) stays NAMED, not collapsed: the brief's expected capture-side update ("footprint's param goes ffi") was premised on swapchain being wholly ffi — falsified by L3f-1 (swapchain.format stays `vk::` because pipelines.rs's `ensure_post_resources` args + frame.rs's `matches` edge + renderer.rs's Debug read consume that face outside this landing's ownership). `capture_format_footprint`'s param + ensure's interior conversion + matches' ash face hold byte-identical; capture.rs got ZERO edits this landing (the census correction the five-landing pattern banks) | capture.rs's kept ash faces vs the held swapchain.format currency | the format-face flip merges into frame.rs's/pipelines.rs's migrations (§8 mid band — one consumer set, one flip) |
| L3f-5 | the test-surface corrections (the DISCLOSED class): tests/scene_replacement.rs ZERO edits — the brief's predicted flip did not materialize (its two `vk::` lines are `plan_texture_upload` format asserts — textures.rs currency, un-migrated here — not `resolve_composite_alpha` consumers; that fn's signature is untouched, config.rs outside ownership). The landing's ONLY test movement: swapchain.rs's policy_tests `capabilities()` helper rebuilds its input in the ffi transcription (the pure-policy sites consume it now) — WIRING-ONLY, every assertion line byte-identical (evidence `wave-e5-evidence/l3f-test-flip-proof.txt`: 11 assertion lines identical before/after; surface_probe_tests byte-identical; the suite count moved only by the two new table batteries) | the pure-policy helpers' input currency | DONE |
| L3f-6 | the table/loader/wrapper growth (the census receiver-typed, multiline-aware): `SwapchainTable` (5 fields — the 99-command material pre-existed; generator `l2b-tools/gen-tables.py` extended to emit it + its roundtrip/fail-closed batteries, RED-doctor captured: corrupted loader name → roundtrip RED "asked-command set drifts" → reverted → 11/11 green); `SwapchainLoader` (the five methods; the queue rides as an argument per design §1 — no receiver methods on queues; acquire/present reproduce ash's exact SUBOPTIMAL_KHR→Ok(true) result mapping — verified at `extensions/khr/swapchain.rs:66-91`); `SurfaceLoader::get_physical_device_surface_capabilities`; the Device wrapper's NINE-method L3f set (`create_image`, `create_image_view`, `get_image_memory_requirements`, `bind_image_memory`, `create_framebuffer`, `destroy_framebuffer`, `destroy_image`, `destroy_image_view`, `device_wait_idle` — every table field + signature probe pre-existed); the wrapper-module doc's L3e clause truth-upped (`device_wait_idle` no longer rides the veneer) | swapchain.rs's wholly-ffi call surface vs the wrapper surface | the final landing (the ash veneer dies with its last consumer — L3a-1's collapse law) |
| L3g-1 | resources.rs's instance-query SHAPE verified pre-edit (the brief's "verify the current context surface first — the L3c ruling's form"): the L3c ruling's shape HOLDS — the context carries the ash Instance veneer field (`ctx.instance`), the ffi Device accessor (`ctx.ffi_device`), and NO hand-rolled Instance face (no field, no accessor — the FfiInstance is a `new()` local). The brief's wrapper premise corrects at the METHOD level: the Instance wrapper carries NO `get_physical_device_memory_properties` method (only the L2-era table FIELD at tables.rs:153 loads — the 9-instance-command surface); growing the method would leave it with ZERO reachable callers (the design §6 derivation rule + the audit clause's no-dead-methods law) — so the query rides the ash veneer EXACTLY as sky_draw's/corner.rs's identical property queries do (the L3c ruling's recorded form), named as an interior seam, flagged to collapse at the context-residue landing in one stroke. STARS converged: the context surface was unchanged since L3c; no STOP-AND-RECORD fired. Context-method interior seams verified as ruled: `VulkanContext::allocate_memory` keeps its vk-typed info face (the un-migrated callers constrain the signature — the L3f report's interior-seam row); `find_memory_type`'s flags face FLIPPED here (this landing owns it — the L3f report named it resources.rs's vk-flags consumer) | the resources.rs instance query (`find_memory_type`'s memory-properties read) vs the missing context Instance face | **DONE at L3h** (this row IS the collapse — the context's `ffi_instance` field + accessor landed per the ruling's deferred shape; resources.rs's query rides the wrapper's grown `get_physical_device_memory_properties` method — the zero-caller analysis that deferred it is REVERSED by consumption, its one caller being the flip itself; sky_draw's/corner.rs's identical property queries collapsed in the same stroke — §3a rows L3h-1..4) |
| L3g-2 | the Device wrapper's FOURTEEN-method L3g set (the census receiver-typed, multiline-aware — the module's EIGHTEEN-method device surface across 39 call sites (the review's correction — the method multiplicities' sum); FOUR already on it: `unmap_memory`/`destroy_buffer`/`free_memory` (L3b) + `wait_for_fences` (L3e); the survey's three multiline `ctx.device`⏎`.method(…)` chains — begin/end/queue-submit + create_fence — caught once more, the L2a/L3b/L3c/L3d/L3e class): `create_shader_module`, `create_command_pool`, `allocate_command_buffers` (the null-seeded Vec form — the Info's own count the vector's length; the PFN writes every slot; the Err arm drops unobserved), `begin_command_buffer`, `end_command_buffer`, `create_fence`, `queue_submit` (the count/pointer pair from the submit slice), `destroy_fence`, `destroy_command_pool`, `create_buffer`, `get_buffer_memory_requirements`, `bind_buffer_memory`, `map_memory`, `cmd_copy_buffer` (the region slice's count/pointer pair) — every table field + signatures.rs probe pre-existed as L2 material (the 99-command surface; all fourteen probes verified before the edit); the wrapper-module doc gained the L3g clause + the Instance-section parenthetical truth-upped (the memory-properties ride's collapse owner stated — the wrappers.rs module doc's L3c-ruling record); ZERO Instance methods grew (L3g-1's census) | resources.rs's wholly-ffi device surface vs the wrapper surface | the final landing (the ash veneer dies with its last consumer — L3a-1's collapse law) |
| L3g-3 | the five migrated callers' EDGE COLLAPSES (the L3b truth-up law — the landing that made a seam stale owns its truth-up; every site's old "Collapses at resources.rs's own landing" comment replaced with the collapse record): sky_draw (create_mapped_buffer + create_shader_module — ftypes flags/handoffs, the two from_raw round-trips DEAD), corner (the chunked mesh/index pair arms + the monolithic vertex/index arms + the mapped uniform — the indices match's two-arm currencies UNIFIED on ffi (the Some arm's vk round-trip deleted; the staging edges keep their named vk conversions), the four from_raw-pair assignments → same-typed handoffs), proxy_draw (the indirect carve + the three mesh-VBO pairs + the instance carve + the ScopedMappedBuffer growth — ALL NINE usage-flag sites the L3d-1 row recorded are ffi-typed now; the file's `use ash::vk` + `use ash::vk::Handle` DIED — the nine flags + the trait import WERE its entire ash read surface (measured: zero `vk::` reads remain), deleted-not-accumulated), capture (the readback destination — the from_raw pair dead, the field assignment a handoff), swapchain (the depth attachment's find_memory_type flags — vk→ffi `from_raw` at the call edge, the L3f-1 field-hold's currency kept) | the migrated consumers of resources.rs vs the module's now-ffi faces | DONE (each collapse IS the record) |
| L3g-4 | the NINE un-migrated consumers' seam sites — the named, collapse-commented edge conversions (the L3c-5..7 consumer-edge class, inverted direction — the producers migrated HERE): textures.rs (`find_memory_type` ×3 flag conversions + the two `with_upload_commands` closure heads shadow the ffi cmd into its ash twin — one conversion per closure; `use super::ffi::types` added), context.rs (the region-statics attach's two helper calls — flags ffi at the call, the pair converts to the field's ash currency at ONE named edge each; the file's existing `types` import ridden), pipelines.rs (the scene VBO/IBO pairs + the region growth guard + commit + the initial carve + the SEVEN module creations — each module's round-trip at its creation edge so the drain + stage reads ride the ash value; `ftypes` ridden), shadow_draw (find_memory_type + the frame uniform pair + the readback pair + the two modules), post_draw (find_memory_type + the params pair + the SEVEN modules), reflection_draw (find_memory_type + the params pair + the three modules), skinned_draw (the growth guard + commit pair + the initial mapped pair + the FIVE modules), staging.rs (the backing growth + the lazy first backing — the Backing fields' ash currency kept; `types` + the Handle trait imports added), frame.rs (the overlay slot's carve — the struct literal's two fields convert, the raw pointer rides). Every conversion value-identical; every site named with its collapse landing (the consumer's own migration / the context-residue landing for allocate_memory's face) | the un-migrated consumers of resources.rs vs the module's now-ffi faces | each consumer's own migration (design §8 — frame/pipelines/textures mid band; the pass families LAST band); allocate_memory's info face at the context-residue landing |
| L3g-5 | the pub-shape verdict (the L3e/L3f extractor's rule): resources.rs's fourteen declarations captured before (1c4d356) vs after — the diff is the NINE intentional signature flips (the usage-flag params + the returned handles + the callback's command-buffer type + find_memory_type's flags param — every one a `vk::`→`types::` transcription of the same value); the FIVE pure-CPU items (`advance_target_fault_plan`, `advance_lifecycle_fault_plan`, the struct/impl/Drop headers) BYTE-IDENTICAL; the whole surface is `pub(super)` — PRIVATE to the vulkan module tree (the vulkan.rs:208-212 import block is a private binding; lib.rs re-exports NONE of it) — ZERO external consumers structurally impossible (compiler-envided externality, the workspace compile the witness). Evidence `wave-e5-evidence/l3g-pub-shape.txt` (14 declarations ×2, the nine flips listed) | the pub edge vs the un-migrated callers | n/a — the seam IS the record; no external consumer existed to collide |
| L3g-6 | the test surface + the allow audit: tests/ ZERO edits (git-diff empty — no test wiring moved; the L2b/PR-#232's disclosure class did not fire); the suite HELD 449/0/0 debug (the eight-two integration witnesses byte-untouched — resource_growth_witness's source-read legs green on the migrated texts; the lib's eight fault-seam tests byte-identical (the two batteries ×4) — the advance plans' region untouched, the brief's byte-identity requirement met by deletion-not-modification); the masking test (the charter's audit clause): `#![allow(dead_code)]` removed from ffi/mod.rs → clippy → the remaining masked set = the legitimate not-yet-consumed surface ONLY: the Instance-table fields awaiting the textures/context-residue landings (`get_physical_device_image_format_properties`, `get_physical_device_memory_properties` — L3g-1's record), the Device-table fields without wrapper methods yet (the 99-command surface's remainder), the unconsumed transcription types/constants, the battery-only constants — ZERO dead methods created or left by this landing (the fourteen grew AND ride resources.rs; the Instance-method non-growth per L3g-1 kept the surface clean); the allow restored (the collapse law stands — it MUST NOT survive the final landing) | the ffi module's inert-phase allow | the final landing (the allow's removal law) |
| L3h-1 | the FfiInstance field + accessor (context.rs — the L3c ruling's deferred shape, landed): the `create_instance` local BECOMES the context field `ffi_instance` (ONE construction, no re-resolution — the bootstrap's instance and the context's handle/table are the SAME objects the veneer was rebuilt from); `ffi_instance()` accessor mirrors `ffi_device()`; the ash `instance` veneer field SURVIVES (mid band's remainder holds ctx.device/instance sites — seams 1/2 stand until their last consumers); the context's OWN query (`pose_binding_limits`) flips through the accessor. The field's doc states the coexistence + the mutual death law (L3a-1's shape, instance-level twin) | the context's instance reads + the collapsed interior trio's queries vs the missing hand-rolled Instance face | DONE (this row IS the landing — §3 seam 1's PARTIAL COLLAPSE record) |
| L3h-2 | the wrapper regrowth (ffi/wrappers.rs — THREE methods, EVERY one consumed the moment it landed — the audit law's no-dead-method clause; the table fields tables.rs:146/:153/:387 + the signature probes signatures.rs:104/:116 + the roundtrip witnesses all pre-existed as L2 material — verified pre-edit): `Instance::get_physical_device_format_properties` (the de4c333 deletion's REGROW condition met — the depth pick consumes it, the fold's named condition), `Instance::get_physical_device_memory_properties` (find_memory_type consumes it — L3g-1's zero-caller analysis REVERSED by consumption: its one caller is the flip itself), `Device::destroy_pipeline_cache` (the manifest's cache rung consumes it — the destroy_device sibling the L3e/L3f notes left pending, retired here); the module doc gained the L3h clauses + the two pending-half retirements truth-upped | the three migrated reads (depth pick ×3 probes / find_memory_type / manifest rung) vs the wrapper surface | the final landing (the veneers die with their last consumers — L3a-1's collapse law) |
| L3h-3 | the depth pick onto the wrapper (context.rs + renderer.rs): `pick_depth_format`'s instance param flips `&ash::Instance` → `&FfiInstance` (the pub-shape extractor's ONLY diff — 55→56 declarations: the new `ffi_instance` accessor (additive) + this param flip; every other declaration byte-identical — l3h-pub-shape evidence); the three probes ride the wrapper with the types' registry-format constants (D32=126 / D24_S8=129 / D16=124 — the identical bits) + ONE physical-device handle conversion at the fn head (`types::PhysicalDevice::from_raw` — the param's vk face + the `vk::Format` return face HELD: config's negotiate/resolve + renderer.rs's consumers hold the vk currency — the type-literal residue, design §8); the bools cross unchanged into `config::negotiate_depth_format`/`resolve_depth_format`; renderer.rs:789's ONE-LINE caller conversion (`&ctx.instance` → `ctx.ffi_instance()`) — the lead's PRE-RULED seam (the brief's :820 `vk::SwapchainKHR::null()` untouched — it rides the frame band's currency flip) | the depth-format pick (construction-time, once per renderer) vs the instance face | DONE (the pub-crate flip's sole consumer converted at the pre-ruled edge) |
| L3h-4 | the interior trio COLLAPSED (the L3c ruling's + L3g-1's designated collapse point — sky_draw.rs, corner.rs, resources.rs): each site's `ctx.instance.get_physical_device_*(ctx.physical_device)` (unsafe ash block) → `ctx.ffi_instance().get_physical_device_*(<types>::PhysicalDevice::from_raw(ctx.physical_device.as_raw()))` (the wrapper carries the unsafe inside — the callers' unsafe blocks + SAFETY comments die; the manifest's Lifetime invariant unchanged); the seam paragraphs → COLLAPSED records; resources.rs's loop round-trip (`from_raw(...).contains(...)`) deleted — the queried flags are that module's own currency now (the identical subset formula, one conversion less). **THE OWNERSHIP RECORD (the brief's tension, resolved + disclosed):** the FILE OWNERSHIP line named context.rs/wrappers.rs/renderer.rs:789/docs, while §1+§2 commanded the trio's collapse with "each site's comment updates to COLLAPSED" and the L3c ruling/L3g-1 designated THIS landing as the collapse point — the three site edits executed here (the L3b/L3c precedent's ownership-extension pattern, recorded for review; STOP-AND-RECORD's ambiguity trigger considered — the commands' specificity + the wake template's "<N> interior seams COLLAPSED" slot resolved it toward executing the command) | the trio's migrated queries vs the context Instance face | DONE (each COLLAPSED comment IS the record) |
| L3h-5 | the residue's remaining device/instance call flips (context.rs — the census's device-call list): `destroy_target_image`/`_image_view`/`_framebuffer`/`free_target_memory` ×4 — edge handle conversions (`types::*::from_raw(x.as_raw())` — value-identical raw seams; the pass families' ash currency is THEIR migrations') + the destroys ride `ffi_device()` (the `unsafe fn` signatures HELD — API + contract exact; the census counters unchanged); `device_wait_idle` ×2 (`release_staged_scene_resources`' rollback idle + `device_idle`) onto `ffi_device()` with the choke-point conversion (`vk::Result::from_raw` — seam 9's shape; the classifying `RendererError::vk` unchanged); the teardown manifest's LAST THREE veneer rungs (pipeline_cache → device → instance) onto our chain — the cache handle converts at its rung edge, the order + guards EXACT (rung 7's row restated in §2), the outer `unsafe` block retires (the wrappers carry the unsafe inside — the SAFETY contract text rides on as a comment); the region-statics local (attach_region_statics): the resources helper's pair is a SAME-TYPED handoff now (the L3g edge conversions deleted, not accumulated), the NotSubmitted arm's release flipped, the install converts at the field's ONE named edge — `RegionStaticsResources`' vk field faces HELD (frame.rs:2885's `cmd_bind_vertex_buffers` binds the vk face — the field flip merges into frame.rs's own migration, L3f-1's face-hold class) | the context's own device/instance calls vs the veneers | DONE for the named flips; the field-face holds named (frame.rs's + textures.rs's own migrations) |
| L3h-6 | `create_flags`' face flip (the plan helper's last vk:: return — `types::InstanceCreateFlags`, the same 0x1/0x0 bits) + its TWO create-info call sites (`from_raw(...as_raw())` conversions dead) + the FOUR policy-test assertion rewires (`.as_raw()` comparison — the established ffi-flag pattern, abi.rs:2064's form; the flag types derive no Debug; same-value comparisons, zero weakened assertions — the L3f-5 wiring-only class, IN-FILE tests only; tests/ ZERO edits) | the instance-create flags face vs the plan helper's consumers | DONE |
| L3h-7 | the HELD faces (the census's enumerated residues — unflipped, each with its owner): `allocate_memory` (vk info face — textures.rs ×3 + swapchain.rs pin the signature; the L3g-6 clause STANDS: the DeviceTable.allocate_memory field stays masked until those consumers migrate; the def's doc now names the seam); `create_target_image`/`_image_view`/`_framebuffer` + `allocate_target_memory` (vk info faces pinned by the pass families' construction currency — their interiors ride the veneer); `init_atlas`'s args (`Texture::upload`'s textures face); `pick_surface_format`'s return + `depth_aspect` (renderer/swapchain/post/reflection consumers hold the vk faces — the type-literal residue); `device_query_failed`'s error conversion + the context-literal conversions + the veneer constructions (seams 8/9/10 — the error surface + the kept fields' faces — the final landing). The ALLOW AUDIT (gate 7): the masking test's item-level delta vs HEAD — ZERO regressions; the three regrown methods' table fields LEAVE the masked set (consumed); the allow restored (git diff empty on ffi/mod.rs); the suite HELD 449/0/0 debug+release (the 82 witnesses byte-untouched — no new batteries; the +0 is the measured actual) | the un-migrated consumers' pinned faces vs the migration | each owner's landing (textures/frame/pipelines/the pass families — design §8) + the final landing for the error surface |
| L3i-1 | the staging migration's census (receiver-typed, multiline-aware, tree 0b699d4): staging.rs measures **166 `vk::` lines** (the design §8 inventory's "~163" is its own line-regex histogram's axis — the L3e/L3h census-correction class); the device surface = **TWENTY methods across 45 device-call sites** — SIXTEEN already on the wrapper surface from L3b/L3e/L3f/L3g (27 sites: destroy/free/unmap family, the fence family, the L3g pool/command-buffer/fence/submit chain, `wait_for_fences`, `cmd_copy_buffer`), FOUR grown here (18 sites: `get_fence_status` ×4, `free_command_buffers` ×5, `cmd_pipeline_barrier` ×6, `cmd_copy_buffer_to_image` ×3 — the survey's line grep missed the five `ctx.device`⏎`.method(…)` / `self.ctx`⏎`.device`⏎`.method(…)` multiline chains — the L2a..L3g class, caught once more; every table field + signature probe + roundtrip witness pre-existed as L2 material — the 99-command surface). The `execute_records` bare-`&ash::Device` parameter class (the inventory's :1457 naming): a PRIVATE fn with ONE caller (the flush) — flipped to `&FfiDevice` in-landing (the census decides each; no pub face carries it). The pub-consumer census (tree-walk): textures.rs (UN-MIGRATED) / corner.rs + resources.rs (MIGRATED — their named interior seams) / the dispatch-level consumers (context.rs, renderer.rs, vulkan.rs, resource_growth.rs, pipelines.rs, proxy_draw.rs — dispatch-level API only). NO consumer outside the census; the surface is pub(crate) via vulkan.rs's private binding chain (lib.rs re-exports NONE of the vulkan tree) — ZERO external consumers structurally possible (the STOP-AND-RECORD trigger unfired) | the staging module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3i-2/3/4) |
| L3i-2 | the wrapper regrowth (ffi/wrappers.rs — FOUR methods, EVERY one consumed the moment it landed — the audit law's no-dead-method clause; the table fields tables.rs:186/:207/:249/:372 + the signature probes signatures.rs:365/:819/:1001/:1045 + the roundtrip witnesses all pre-existed as L2 material — verified pre-edit): `get_fence_status` (the classified-poll surface — ash's exact SUCCESS→true/NOT_READY→false mapping verified at source `device.rs:2447-2454`; the other results ride UNMAPPED the `wait_for_fences` shape — the classifiers' device-loss typing unchanged), `free_command_buffers` (the retire surface — the count/pointer pair from the slice, the L2b law), `cmd_pipeline_barrier` (the replay executor's barrier commands — THREE count/pointer pairs, each from its own slice; the empty slices ride zero counts; the registry's OWN parameter list — the documented `too_many_arguments` allow), `cmd_copy_buffer_to_image` (the replay executor's image copies — the region count from the slice); the module doc gained the L3i clause | the staging pool's retire/drain/teardown chains + the flush's recording sequence + the replay executor vs the wrapper surface | the final landing (the veneers die with their last consumers — L3a-1's collapse law) |
| L3i-3 | the pub-face dispositions (the module's distinctive risk — the census's enumeration): the FACE FLIPS (vk::→types:: — the consumer set rules, every edge named): the STAGING_* constants' DeviceSize face (u64 aliases — zero-visible to consumers), `plan_mip_levels`' base param, `record_buffer_copy`/`record_texture_copy`/`stage_mip_chain`/`record_texture_mip_chain`'s handle/extent params, `StagedRegion`/`PlannedMipLevel`/`TiledTextureCopySpec`/`StagingRecord`/`UploadTicket.fence`/`StagingDestination`'s field faces (the extractor's field-exclusion rule; every consumer enumerated). The consumer edges: **corner.rs + resources.rs (MIGRATED) — their named interior seams COLLAPSED here** (the same-typed handoffs — the L3b truth-up law; the sites' own comments named this landing); **textures.rs (UN-MIGRATED) — the named edge seams** (the base-extent locals + the Texture handles' from_raw conversions, collapse-commented at textures.rs's own landing — its Texture/MipLevel fields flip with it; **COLLAPSED at L3k** — §3a row L3k-4); the dispatch-level consumers **ZERO edits** (FlushMode/FlushDisposition/tickets/census reads — unchanged; the constants' aliases zero-visible). The HELD faces (named, each with its owner): the ERROR SURFACE's 13 `vk::Result::from_raw` choke-point conversions (the classifiers' + `RendererError::vk`'s vk::Result currency — shared with the un-migrated frame/pipelines bands; seam 9's final-landing owner), the context's ash-typed `graphics_queue` field (converted at the flush's ONE edge — resources.rs's `with_upload_commands` queue edge's exact shape; the frame band owns the field's flip), the tests' `generate_mip_chain` vk face (textures.rs's own currency). The Debug-derive drops (PlannedMipLevel/TiledTextureCopySpec/StagingRecord/UploadTicket/UploadTicketAggregate/FlushDisposition/StagingDestination — the transcriptions carry no Debug; the landed ffied-state structs' precedent — ZERO consumers format these types, grep-verified) | the pub faces vs the consumers' currencies | textures.rs's landing (the named seams' collapse) + the frame band (the queue field) + the final landing (the error surface) |
| L3i-4 | the behavior-pinned machinery (byte-identical — the CI/lavapipe legs pin; the owner-rig rows ride UNCHANGED): the arena/bump discipline, the 16 MiB chunk budget (`STAGING_CHUNK_BUDGET_BYTES`), the stuck-fence protocol (the classified polls + the timeout arms + the quarantine + the drain's release sweep), the availability typing (`StagingAvailability`/`classify_backing_failure`), the UploadTicket identity scheme (the pool-minted ids + the fence — the aggregate untouched); the ownership table (report §1e — the pool's buffers/memories/fences/command pools: creator → ONE destroyer → holding state; the manifest's staging-destroy rung rides via `StagingPool::destroy` — the call site byte-unchanged); the in-file test rewires (WIRING-ONLY, disclosed: the mip oracle's literals to the ffi faces; `generate_mip_chain`'s vk face kept — textures.rs's currency); **tests/ ZERO edits** (git-diff empty — the 82 witnesses byte-untouched); the suite HELD **449/0/0** debug+release (no new batteries — the +0 is the measured actual); the two RED doctors captured (the corrupted loader name → the roundtrip battery RED "asked-command set drifts"; the structural wiring swap → COMPILE E0061 — both reverted, green again); the pub-shape extractor's 49→49 declarations, the 9 diffs ALL the intentional flips (the l3e..l3h rule); the dead-doc-link truth-up (the `staging_destroy_idle_failure` dangling intra-doc reference — pre-existing, no such method on the tree; the field's doc restated to the current truth) | the migration's behavior surface + the pinned contracts | DONE (the gates' evidence — l3i-report.md §3) |
| L3j-1 | the descriptors migration's census (receiver-typed, multiline-aware, tree 7ef6e54): descriptors.rs measures **29 `vk::` lines — the design §8 inventory's figure EXACT** (the L3e/L3h correction class did not fire — the module is small enough that the histogram axis matched the receiver-typed walk); the device surface = **6 methods across 15 device-call sites** (`update_descriptor_sets` ×1 — the atlas write; `destroy_descriptor_set_layout` ×5 — the foundation destroy + the two helpers' failure arms; `destroy_descriptor_pool` ×3 — the same arms; `create_descriptor_set_layout` ×2 / `create_descriptor_pool` ×2 / `allocate_descriptor_sets` ×2 — the two helpers' creation chains), THREE (the L3b destroy/update siblings) already on the wrapper surface; the survey's line-grep-miss class caught once more (the `ctx`⏎`.device`⏎`.create_descriptor_set_layout(…)` let-chains in both helpers; shadow_draw's `create_sets::<{ MATERIAL_COUNT * 2 }>(` arg-split call — the line grep's blind spot, the census's duty). The PUB-consumer census (tree-walk): the module is **RE-EXPORTED — lib.rs:56 `pub use vulkan::{descriptors, textures}`** (this landing's distinctive fact — the L3e..L3i surfaces were pub(crate)-only; the compiler-enforced externality claim does not apply here) — the whole-workspace tree-walk found **ZERO external consumers** (`DescriptorFoundation` appears ONLY inside engine-renderer; the engine-persist/engine-slice grep hits are the unrelated `equivalent_location_descriptors` symbol); in-crate consumers: context.rs (the field + `Default` + construct + the manifest destroy rung — ALL type-neutral, **the file got ZERO edits**), pipelines.rs:1489 (the `.layout` read), frame.rs:2968 (the `.set` read), the four passes — **EIGHT call sites** (sky_draw :190, corner :872 sized, shadow_draw :492 + :561, skinned_draw :450 + :1217 + :1308 + :1411). The wrapper premise verified PRE-EDIT: every table field + signature probe + roundtrip witness pre-existed as L2 material (the 99-command surface) — the THREE wrapper methods were the only missing piece (the L3g/L3h/L3i pattern) | the module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3j-2/3/4) |
| L3j-2 | the wrapper regrowth (ffi/wrappers.rs — THREE methods, EVERY one consumed the moment it landed — the audit law's no-dead-methods clause): `create_descriptor_set_layout` (the foundation + per-family layouts — create_pipeline_cache's shape: null-seeded out-param, the UNMAPPED Result (the caller's choke keeps the device-loss typing), allocator null), `create_descriptor_pool` (the pool — the ONE destruction owner of its sets, per the L3b destroy siblings' docs), `allocate_descriptor_sets` (the one-shot allocation — the L3g `allocate_command_buffers`' EXACT shape: the count from the info's own `descriptor_set_count`, the null-seeded vec the PFN fills every slot, the Err arm drops unobserved); the module doc gained the L3j clause (the SIX create/allocate sites + the L3b trio's pre-existence). Consumers: the two helpers' creation chains — descriptors.rs's create_sets/create_sets_sized are the ONLY reachable riders (the STOP-AND-RECORD trigger unfired; zero consumers outside the census) | the descriptors module's create/allocate surface vs the wrapper surface | the final landing (the veneer dies with its last consumer — L3a-1's collapse law) |
| L3j-3 | the pub-face dispositions (the extractor's 6→6 verdict — l3j-pub-shape.txt; the two declaration diffs are the ONLY diffs): the TWO helper parameter flips (`create_sets`/`create_sets_sized`'s binding + pool-size params vk::→ftypes::) + the THREE struct field faces (pool/layout/set vk::→ftypes:: — the extractor's field-exclusion rule; every consumer enumerated by the census: pipelines.rs:1489 + frame.rs:2968 + context.rs's type-neutral sites) + the `new`'s params **HELD** (the vk::ImageView/vk::Sampler faces pinned by textures.rs's UN-MIGRATED view/sampler currency — the L3h-7 hold class; new()'s interior carries the TWO named value-identical raw round-trips — the sampler's immutable-samplers edge + the atlas view's write edge — collapsing at textures.rs's landing (**COLLAPSED at L3k**: new()'s params flipped to the ffi faces, both round-trips DELETED — §3a rows L3k-3/L3k-4; the L2a size/align battery pins the handle parity either way) + the ERROR SURFACE's SIX choke points (the two helpers' create/alloc arms — `vk::Result::from_raw(e.as_raw())` at each map_err — seam 9's shape, the final landing's owner). The consumer edges: **sky_draw + corner (MIGRATED) — their named interior seams COLLAPSED here** (the bindings/pool-sizes construction flipped to ftypes currency — builders to struct literals; the returned handles are same-typed handoffs now — the `from_raw` triples DELETED, not accumulated; the write-block identity round-trips folded per the L3b truth-up law); **shadow_draw + skinned_draw (UN-MIGRATED) — the named edge conversions** (TWO file-private `ffi_binding`/`ffi_pool_size` helper pairs — the value-identical raw round-trips incl. the pointer-identical immutable-sampler array reads (the pointer-sized dispatchable handles, both transcriptions' layouts pinned); the SIX call sites' args converted at the calls (the review's correction: shadow_draw ×2 + skinned_draw ×4 — the clause's original 'eight' wrongly folded in the sky/corner COLLAPSED seams, which are same-typed handoffs, not call-edge conversions; L3j-1's four-pass total and report §1d tally correctly); the returns converted BACK to this-currency ash handles right at each destructure — every downstream read (the state fields, the pipeline-layout slices, the ash writes, the teardown guards) BYTE-UNCHANGED); **pipelines.rs + frame.rs (UN-MIGRATED) — the single-site edge conversions** (the `.layout`/`.set` reads convert at their one site each — the collapse-comments name their own migrations). The externallity note: the field flips are crate-ROOT-visible in principle (the re-export) — ZERO external consumers verified; the raw bits are identical (u64 non-dispatchable handles) even for a hypothetical reader. The Debug posture: the transcriptions carry no Debug for the flipped handle types; DescriptorFoundation derives only Default (required by the fields) — ZERO consumers format the type (grep-verified) | the pub faces vs the consumers' currencies | textures.rs's landing (the `new` params' collapse + corner's sampler edge) — **ARRIVED at L3k** (the params flipped; corner's sampler edge COLLAPSED — §3a row L3k-4) + shadow_draw's/skinned_draw's/pipelines.rs's/frame.rs's own migrations (the named edges) + the final landing (the error surface) |
| L3j-4 | the behavior-pinned machinery (byte-identical — the CI/lavapipe legs pin; the owner-rig rows ride UNCHANGED): the foundation's atlas capacity (POOL_SETS=2 — one live + one spare), the atlas layout's COMBINED_IMAGE_SAMPLER binding (**TRUTH-UP at db2e59b — this row's original claim was FALSE**: the landing read "the ash-era builder left the binding's descriptor_count at ash's Default 0" and emitted Default-0 — but the ash-era chain's `.immutable_samplers(&slice)` builder DERIVES `descriptor_count = slice.len()` (definitions.rs:3537-3538, the queue_priorities sugar's twin), so the original binding carried descriptorCount=1; the zero-descriptor binding + non-null immutable list SEGV'd the offscreen smoke (exit 139 — CI round 1 on PR #239); FIXED by stating the pair explicitly (`descriptor_count: samplers.len() as u32`, the Default tail removed — all five fields explicit); the LAW EXTENDED at §4b (builder-derived counts in NESTED structs join the count/pointer-pair law); the landing author's source-verified sweep of every builder in the landing found ZERO further instances (report §8b — image_info/buffer_info/bindings/pool_sizes/set_layouts all stated len()-derived, max_sets + the plain setters derivation-free, the shadow/skinned converters copy runtime values); the create_sets pair's counter + failure discipline (descriptor_pools +1 after the pool succeeds and BEFORE the alloc — the alloc-failure arm destroys pool+layout WITHOUT decrementing the counter — the ash-era's EXACT shape, preserved bit-for-bit; the error-message strings identical ("create descriptor set layout"/"create descriptor pool"/"allocate descriptor sets")), the destroy orders (destroy(): layout-then-pool; the helpers' alloc-failure arm: pool-then-layout — both exactly as the ash era ran). **The ownership table** (report §1e): the FOUNDATION pool/layout/set — creator `DescriptorFoundation::new` (the init_atlas chain — context.rs:1446) / destroyer `DescriptorFoundation::destroy` (the manifest's rung — context.rs:1955's `std::mem::take(&mut self.descriptors).destroy(self)` — call site BYTE-UNCHANGED; context.rs got ZERO edits); the PER-FAMILY pools/layouts/sets — creator `create_sets`/`create_sets_sized` (the EIGHT call sites) / destroyer the OWNING state's release (sky_draw :419-421 + corner :1317-1318 — our chain since their own landings; shadow_draw :1269-1276 + skinned_draw :1006-1010/:1753-1762 — the ash veneer until their own migrations — the L3a-1 law); **post_draw/reflection_draw's descriptor machinery is OUTSIDE this landing's surface** (their own ash create/destroy paths — they never rode descriptors.rs's helpers; their own landings); the sets' writes: the exactly-once fresh-set write discipline (update_descriptor_sets at creation — the wrapper's count/pointer pair from the write slice). The gates: suite **449/0/0 HELD debug+release** (NO count movement — no new batteries; the three grown methods ride the pre-existing L2 table fields/probes/witnesses; tests/ **ZERO edits** — git-diff empty; the 82 integration witnesses byte-untouched); fmt 0; clippy 0 (the 0-cfg-lines diff grep — every changed line cfg-neutral; the windows arm walls off locally per the L2b record — the standing disclosure); the count+docs CI gates 0+0; the TWO RED doctors (the corrupted loader name → the device-table roundtrip battery's asked-set drift RED — "vkCreateDescriptorPool never asked, vkDestroyDescriptorPool asked twice"; the structural wiring swap → E0061+E0308 compile RED); the extractor's 6→6 PROCEED; the allow audit **ZERO wiring regressions** (8 retirements — 5 consumption proofs + 3 cluster-granularity retractions; 2 cluster-duplicate re-attributions; 407→401; the allow RESTORED — git-diff empty on ffi/mod.rs) | the migration's behavior surface + the pinned contracts | DONE (the gates' evidence — l3j-report.md §3) |
| L3k-1 | The textures migration's census (receiver-typed, multiline-aware, tree 8b719fb): textures.rs measures **188 `vk::` lines / 197 occurrences** (the design §8 inventory's ~186/~195 is its line-regex histogram axis — the L3e/L3h correction class; the receiver-typed walk is the measured actual); the device surface = **18 methods across 41 device-call sites** + the **2 instance queries** (4 sites — `get_physical_device_image_format_properties` ×2 + `get_physical_device_properties` ×2); FIFTEEN device methods already rode L3b/L3e/L3f/L3g; the three grown take the sampler pair + the unmappable-VRAM fallback (every table field + probe + witness pre-existed — verified pre-edit); the module is **the RE-EXPORT MODULE** (lib.rs:56 — the L3j flag's full circle): the whole-workspace tree-walk's external consumers are the **five engine-slice pure-CPU reads** (TextureRole variants ×3, `ColorSemantics::decode_texel`, `srgb_encode_unit`) — **ZERO vk:: readers; the collision trigger UNFIRED**; the `pub use ash::vk` re-export is HELD with a named owner — `capture_publication_witness`'s `vk::CompositeAlphaFlagsKHR` reads ride config.rs's ash face (`resolve_composite_alpha`/`CompositeAlphaChoice` — the type-literal residue, design §8: config is outside this landing), and the re-export is their only crate-reachable path (it dies with that residue — the final landing); `surface_format_decision`'s census verdict: **FLIPPED** (the L3f-2 record named this landing as its collapse — `pick_surface_format` converts at its OWN exit, its renderer/swapchain consumers hold the vk faces with ZERO edits — L3f-1's face-hold class) | the module's wholesale Vulkan surface vs the wrapper surface + the pub-face law's consumer set | DONE (this row + L3k-2..6) |
| L3k-2 | The wrapper regrowth (ffi/wrappers.rs — FOUR methods, EVERY one consumed at landing — the audit law): `create_sampler` (the pool pair's creation half — the create_image shape: null-seeded out-param, UNMAPPED Result, allocator null), `destroy_sampler` (the pool's ONE destruction owner), `cmd_update_buffer` (the retained paths' unmappable-VRAM fallback — the data slice IS the count/pointer pair's source: `dataSize` = the same slice's `len()` its pointer rides, the L2b law; ash's own `&[u8]` helper form matched — the FK's parameter list verified at signatures.rs:1032-1044 + the tables' roundtrip at :1549-1551), `Instance::get_physical_device_image_format_properties` (the LAST instance-table property field without a wrapper method — the L3h clause's pending half retired: the regrow condition's consumer set = the module's own two probes; UNMAPPED Result — the caller's choke keeps the device-loss typing; the plain copy feeds the extent-ceiling check); the module doc gained the L3k clauses + the L3h clause's pending-half retirement. Consumers: textures.rs's call sites ONLY (zero riders elsewhere — the census's closure) | the module's device/instance surface vs the wrapper surface | the final landing (the veneers die with their last consumers — L3a-1's collapse law) |
| L3k-3 | The pub-face dispositions (the re-export module's distinctive risk — the brief's census rule: flip where the consumer set rules, name the edge where it doesn't): **FLIPPED** — every vk-typed face of the contract + the states (display_transfer_for's params, the two SUPPORTED tables, surface_format_decision's offered/return, TextureUploadPlan.format, ColorSemantics::vulkan_format, MipLevel.extent, generate_mip_chain's extent param, texel_bytes, Texture's five fields, SamplerPool's three fields + every method's faces) — vk::→types::, every consumer enumerated by L3k-1's walk; **the three-type re-export ADDED** (`pub use super::ffi::types::{ColorSpaceKHR, Extent2D, Format}` — the disclosure class's access route: the integration witnesses + scene_description's in-file generator test name the transcription types through textures' re-export chain — the ffi tree itself stays private (vulkan.rs's `mod ffi`); named items only; zero external consumers read them — the tree-walk). **HELD + NAMED** (each with its owner): (a) the `pub use ash::vk` re-export — the capture witness's config reads (the config type-literal migration owns its death); (b) `VulkanContext::allocate_memory`'s vk-info face — the three texture-alloc sites ride it with named comments at each site (swapchain.rs's own edge still constrains the signature — the L3g-6/L3h-7 clause stands; DeviceTable.allocate_memory stays masked with it); (c) the error surface's **19 choke-point conversions** (`vk::Result::from_raw(e.as_raw())` at every device-result `map_err` — seam 9's shape, the final landing's owner); (d) `ctx.physical_device`'s ash-handle edges at the two instance queries (the field's currency is the last band's face). The Debug posture: TextureUploadPlan + MipLevel's Debug derives DROPPED (the flipped fields carry no Debug; ZERO formatters — grep-verified across src/ + tests/); the TWO error-message shapes are bounded intentional text changes (seam 10's form — same codes, same refusals, same arms): surface_format_decision's refusal renders the supported tables by their registry NAMES (the literals tied to the tables' own bytes — the G5 contract's words) + the offered pairs as registry codes (unknown formats stay honest), generate_mip_chain's extent renders WIDTH×HEIGHT (the RECORD-02 refusal's both-sides-naming text + its witnesses' substring pins byte-kept) | the pub faces vs the consumers' currencies | textures.rs's landing (this row) + the config type-literal migration (the re-export) + swapchain/error-surface landings (the named holds) |
| L3k-4 | The consumer edges (the ten-landing pattern): **COLLAPSED** — corner.rs's NAMED seams (generate_mip_chain's extent literal, the two `extent_2d` construction literals, the REPEAT sampler arg, the binding's sampler-write edge, the albedo image_view write, the tiled-copy's image edge, BOTH staging-destination clusters, + the four accessor round-trips texture_view/nearest_sampler/albedo_view/repeat_sampler — each site's comment was THIS landing's name; the value-identical raw seams DELETED, not accumulated — the L3b truth-up law; corner's `use ash::vk` DIED — its ash read surface is the physical_device edge's Handle import alone now, re-documented); descriptors.rs's `new` params flipped + its TWO interior seams collapsed (the L3j-3 designated point — sampler edge + atlas write edge same-typed handoffs; its Handle import died with its last from_raw); context.rs's `init_atlas` (the atlas call's format/extent args are the ffi faces now + the new()-call comment) + `pick_surface_format` (the offered vector stays ffi — the down-convert map deleted; the chosen pair converts back at ONE named exit edge); post_draw.rs's display_transfer_for call site (the format arg converts at the edge — swapchain.format's face holds per L3f-1; the error's `{swapchain_format:?}` Debug read untouched); scene_description.rs's in-file tests (the three format asserts to as_raw + the generator's extent literal through the re-export); staging.rs's in-file tests (the two extent literals + `use ash::vk` deleted + the module doc's seam sentence truth-upped — textures' row now COLLAPSED). The dispatch-level consumers — ZERO edits (renderer.rs/vulkan.rs/frame.rs's Texture/SamplerPool imports are type-neutral private bindings) | the migrated module's pub faces vs every consumer's currency | DONE (each collapse IS the record) |
| L3k-5 | The test surface (the DISCLOSURE class — the brief's enumeration): tests/color_contract.rs + tests/scene_replacement.rs flip their WIRING — vk literals to the re-exported transcription names (`vk::Format::` → `Format::` etc.), the non-Debug comparisons to the same-bit as_raw form (the established ffi-type pattern — L3h-6), the two `expect_err` sites to match-form rewires (expect_err's exact semantics — the Debug-free Ok types), PASS_THROUGH_EXT to `from_raw(1_000_104_013)` (the registry's own code — offset 13 of extension 105; the named-constants set carries only measured variants; the RC round's correction: the original from_raw(2) was an undefined value wearing a false provenance comment), and ONE source-read leg truth-upped (`.mip_level(` → `mip_level: level as u32` — the ash builder's mechanism is gone; the field-set states the same invariant, the leg's string tracks the surviving construction — recorded line-by-line in the disclosure proof l3k-disclosure-proof.txt); **capture_publication_witness: ZERO edits** (its `vk` import rides the HELD re-export — its config reads are unchanged); the 82 witnesses' COUNTS hold (the seven integration binaries sum 82 — 13+17+11+4+15+11+11; the FULL suite is 367 lib + 82 = 449; the review's correction: this line's original '= 449 total' conflated the integration sum with the suite total); zero cfg-gated tests (the 0-cfg-lines diff grep); the suite's 449/0/0 HELD (the §3 gates) | the contract witnesses' currency vs the module's flip | DONE (the disclosure proof IS the record) |
| L3k-6 | The behavior-pinned machinery + the ownership table (byte-identical where pinned; the CI/lavapipe legs + the atlas routes are the texture gates): the creation sequence (validate → image → allocation → bind → view), the barrier pair + the ONE copy per path (the staging replay executor's idiom transcribed 1:1 — the barrier base + its two derived snapshots mirror the ash builder's consume-by-value chain), the per-level region construction (buffer_offset + mip_level + per-level extent), the UpdateBuffer fallback's chunk arithmetic (64 KiB/4-word rules + the partial-tail's last-buffer form) + the chain's per-level offsets, `texture_allocations`/`sampler_creations`' +1 points + the staging-tail recording, every error string verbatim, the counters' failure orders, the destroy orders (view→image→memory; sampler nearest→trilinear) + the `mem::take` ownership-reset discipline. **The ownership table**: the SamplerPool's samplers — creator `with_address_mode` (nearest, at new) + `ensure_for` (trilinear, lazily) → ONE destroyer `SamplerPool::destroy` (the manifest rung — context.rs's `std::mem::take(&mut self.samplers).destroy(self)` — call site BYTE-UNCHANGED); the Texture states' image/view/memory — creator `create_image_levels`/`upload_pooled`/`upload_unpooled`/`upload_mip_chain`/`upload_mip_chain_in` (the pooled forms' destroy-on-failure arms + the manifest rung context.rs's `std::mem::take(&mut self.texture).destroy(self)` — BYTE-UNCHANGED; the partial-init ladder releases through the same destroy) → ONE destroyer `Texture::destroy`; the quarantine-destination rule UNCHANGED (batch.register_destination's quarantine move; the in-flight-destination comment carried verbatim — a submitted copy's image belongs to the ticket's quarantine, never the caller's destroy); the create-infos MANUAL (the L2b law + the §4b builder-derived-count extension — the ash-source sweep: EVERY setter the landing's chains used is a plain field assignment (verified at definitions.rs — the image/view/sampler/buffer/barrier/copy builders derive NOTHING); the queue-family pairs (ImageCreateInfo/BufferCreateInfo) ride the EXCLUSIVE-sharing zeros — stated as 0/null at each info, mirroring the Default the builder-era left); the staging pool's own machinery is outside this surface (L3i's record stands). The gates: suite 449/0/0 debug+release HELD; fmt 0; clippy 0; count/docs 0; the RED doctors (l3k-red-doctor-*.txt); the extractor's verdict (l3k-pub-shape.txt); the allow audit's item-level delta (l3k-allow-audit.txt) | the migration's behavior surface + the pinned contracts | DONE (the gates' evidence — l3k-report.md §3) |
