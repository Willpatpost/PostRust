//! Safe public renderer API (Stage 2). All Vulkan unsafe lives in
//! [`crate::vulkan`]; this module owns the four Vulkan states, exposes the
//! safe surface, and collects instrumentation.

// The L3m render-pass conversion edge is a same-typed handoff now —
// no ash handle trait or raw round-trip remains at this boundary.
use engine_core::timing::TimingSamples;
use std::time::Duration;

use sdl3::video::Window as SdlWindow;

use crate::config::{
    ArenaBudgets, RenderConfig, TargetFaultSite, TargetFaultStage, present_mode_str,
};
use crate::overlay::{AtlasText, OverlayVertex};
use crate::scene::SceneVertex;
use crate::scene_description::{
    RegionStatics, RegionStaticsHandle, SceneDescription, SceneHandle, SceneProgram,
};
use crate::submission::{
    FrameInputs, FrameSubmission, PopulationGenerations, SubmissionPolicy, adapt_frame,
};
use crate::vulkan::{
    self, CapturedFrame, FrameState, InternalFrame, PipelineState, RendererError, SwapchainState,
    VulkanContext, drain_validation_messages, environment_pending, pick_depth_format,
    pick_surface_format,
};

/// One captured shadow-map readback (the 6-F known-answer path): the
/// depth-only pass's map, one f32 per texel, row-major with row 0
/// first, at the map's square extent. The depths are UNBIASED
/// light-space values in [0, 1] (the compare-time analytical bias is
/// applied at lookup, never written) — exactly the CPU raycaster's
/// `t / (far − near)`.
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowMapReadback {
    /// The map's square texel extent.
    pub extent: u32,
    /// `extent × extent` depths, row-major, row 0 first.
    pub depths: Vec<f32>,
}

/// A batch of triangles with its own transform into clip space. A
/// foreground batch typically supplies camera-local vertices and a projection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneLayer<'a> {
    pub vertices: &'a [SceneVertex],
    pub view_proj: &'a [[f32; 4]; 4],
}

/// One proxy population for a populated corner frame: the NPC,
/// vehicle, and RAIN instance lists (the Era-2 package C third
/// kind), the npc kind's evaluated POSE BLOCKS (the Era-2 skinning
/// input), and the per-kind material indices into the corner
/// scene's material table (which specular/shininess set each kind
/// draws with — CALLER policy, not engine policy; the demo and the
/// equivalence gate document their choices). The renderer packs the
/// lists into its retained instance buffer in the fixed
/// npc-then-vehicle-then-rain order (rain LAST), and the pose
/// blocks into its retained pose byte buffer in POSE-INDEX order.
///
/// THE SHADOW EXCLUSION (the Era-2 package C documented contract):
/// rain casts no shadows — translucent streaks have no silhouette —
/// so a shadowed populated frame submits only the npc and vehicle
/// kinds through the shadow depth pass; the rain kind rides the LIT
/// pass alone (drawn through the unlit blended particle pipeline,
/// which receives no shadows by construction).
#[derive(Debug, Clone, Copy)]
pub struct ProxyPopulation<'a> {
    pub npc: &'a [crate::proxy_instances::ProxyInstance],
    /// The npc kind's skin-matrix blocks, in POSE-INDEX order (block
    /// i serves every npc whose `pose_index` is i — usually one
    /// block per npc; fewer blocks than npcs is the dedup shape).
    /// CALLER policy: the evaluated poses for this frame (the walk
    /// cycle's sampled matrices) or the rest block repeated for a
    /// static population. Validated: every populated npc's
    /// `pose_index` must index into this list (a typed refusal), and
    /// the list is bounded by [`crate::animation::MAX_POSE_BLOCKS`].
    pub npc_poses: &'a [[[[f32; 4]; 4]; crate::animation::HUMANOID_JOINTS]],
    pub npc_material: u32,
    pub vehicle: &'a [crate::proxy_instances::ProxyInstance],
    pub vehicle_material: u32,
    /// The rain kind's instance list (the Era-2 package C — the
    /// translucent streaks, submitted LAST in the fixed kind order;
    /// the instances' `alpha` field carries the per-streak
    /// coverage). Empty on the dry path — byte-identical to the
    /// pre-package frames.
    pub rain: &'a [crate::proxy_instances::ProxyInstance],
    /// The rain kind's material index into the corner table (its
    /// set binds the streak texture's albedo/sampler). An EMPTY rain
    /// kind may carry any index (validated only when populated,
    /// exactly like the other kinds).
    pub rain_material: u32,
    /// P5 §3.3 (A18/R2 — the dirty-generation protocol): the
    /// INSTANCE population's generation — the caller-owned claim
    /// that this submission's npc/vehicle/rain bytes are IDENTICAL
    /// to every prior submission at the same nonzero value. **0 =
    /// always-dirty** (today's behavior: the renderer validates and
    /// repacks every populated frame, and every frame slot is
    /// rewritten — the default every un-opted caller keeps). The
    /// renderer tracks, per retained buffer and per frame slot,
    /// which generation's bytes each holds and skips the
    /// regeneration and the mapped write on a match.
    ///
    /// **The ownership contract** (the mutation invariant): bump
    /// this EXACTLY when any instance input changes — a re-packed
    /// crowd, a rebuilt rain pool, a retinted vehicle — and never
    /// reuse a value after its population changed. The generation
    /// space belongs to THIS population source; T05 (strict audit
    /// IV) added the renderer-side identity records checked beside
    /// the generation ([`crate::submission::PopulationGenerations`]),
    /// so a SECOND source interleaving at a colliding generation is
    /// re-admitted by the renderer itself (no caller-side global
    /// identity convention to follow) — but a source that mutates
    /// its own population in place without bumping remains the
    /// protocol's one real hazard, made loud by
    /// [`crate::proxy_instances::verify_population_generation`] in
    /// debug/test builds. The indirect command block rides THIS
    /// generation (its bytes are a pure function of the per-kind
    /// counts, which the renderer now records beside the stamp).
    pub instance_generation: u64,
    /// P5 §3.3: the POSE population's generation — the same
    /// caller-owned claim for `npc_poses` (the garage's split: the
    /// static placement never bumps the instance half, the advancing
    /// walk cycle bumps this one every evaluated frame). **0 =
    /// always-dirty.** Bump exactly when the evaluated blocks change
    /// (a pose advance, a stander/walker transition); the
    /// composition-side dedup (the shared rest block) changes the
    /// BLOCK LIST and therefore bumps this generation once at the
    /// adopting population's next change.
    pub pose_generation: u64,
}

/// How proxy instances are submitted (the 6-E equivalence gate's
/// axis): `Instanced` — one draw per populated proxy kind (the
/// production path, the package's headline); `PerInstance` — one
/// draw per INSTANCE through the same shader, bytes, and descriptor
/// sets (the pre-6-E per-object submission shape, kept as the
/// N-draws reference for the pixel-equivalence gate and the
/// before/after draw-call evidence — production paths never set it);
/// `Indirect` — the 6-E2 mechanism: one `vkCmdDrawIndirect` per
/// populated kind with the instance count read from GPU memory at
/// draw time (the packed [`crate::proxy_indirect`] command block),
/// byte-identical output to `Instanced` — the submission stops
/// carrying the count so a later GPU pass can author it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProxyDrawMode {
    #[default]
    Instanced,
    PerInstance,
    Indirect,
}

/// Actual uploads and draw commands recorded in this frame.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct GeometryStats {
    /// World plus foreground vertices.
    pub scene_drawn: u32,
    /// Portion of `scene_drawn` used by the foreground.
    pub foreground_drawn: u32,
    /// HUD plus diagnostic vertices.
    pub overlay_drawn: u32,
    pub scene_omitted: u32,
    pub overlay_omitted: u32,
    pub dynamic_draw_calls: u32,
    /// Proxy draw calls recorded this frame (the 6-E headline: one
    /// per populated kind in [`ProxyDrawMode::Instanced`] and
    /// [`ProxyDrawMode::Indirect`] alike — the GPU-side count
    /// changes where N lives, never the draw-call count — and one
    /// per instance in [`ProxyDrawMode::PerInstance`]). Counts proxy
    /// submission only — the corner mesh's own material draws are
    /// not included. Zero on unpopulated frames.
    pub proxy_draw_calls: u32,
    /// vkCmdDrawIndirect issuances this frame (the 6-E2 issuance
    /// observation the Era-1 review required of the instancing
    /// gate: the draw-call count cannot distinguish the indirect
    /// submission from the direct one — both are one per populated
    /// kind — and the release fallback silently submits identical
    /// geometry through cmd_draw; this counts the actual
    /// vkCmdDrawIndirect calls at their site). One per populated
    /// kind in [`ProxyDrawMode::Indirect`], zero in every other
    /// mode.
    pub indirect_draws_issued: u32,
    /// Static geometry commands recorded in the camera pass, including
    /// attached materials, resident/demo statics, and the wet receiver.
    /// Zero on deferred or otherwise unrecorded frames.
    pub recorded_camera_static_draws: u64,
    /// Reflected-role commands recorded in the mirror pass. Empty
    /// role/span intersections are excluded by the recorder.
    pub recorded_mirror_static_draws: u64,
    /// Attached static-mesh commands recorded in the shadow depth pass,
    /// excluding proxy casts.
    pub recorded_shadow_static_draws: u64,
    /// Depth draws from the opaque world layer, excluding foreground.
    pub recorded_shadow_world_draws: u64,
    /// Fullscreen bright/blur/composite commands recorded by the post chain.
    /// Zero when the post recorder does not run.
    pub recorded_post_draws: u64,
    /// Overlay draw commands recorded in the main pass.
    pub recorded_overlay_draws: u64,
    pub uploaded_bytes: u64,
}

/// Per-frame result surfaced to the application.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FrameResult {
    pub presented: bool,
    pub recreated: bool,
    pub suboptimal: bool,
    /// The drawable was temporarily unavailable (zero-sized surface
    /// capabilities — minimized or mid-transition): nothing happened;
    /// poll and try again next frame.
    pub deferred: bool,
    /// Rendering was submitted and presentation reported an out-of-date
    /// swapchain. Retry on the next frame so the renderer can recreate it.
    pub present_out_of_date: bool,
    pub gpu_render_ms: Option<f64>,
    pub geometry: GeometryStats,
}

/// Successful Vulkan allocation calls since renderer construction and the
/// resident byte size of the texture allocations. Since P5 R3 (A20) the
/// texture allocations are IMAGE-ONLY on every pooled device (the staging
/// tails retired); the combined-allocation form survives only on the
/// pool-unavailable fallback, where the tail bytes remain in the totals and
/// are attributed by `texture_staging_tail_bytes`.
/// The additional fields count only the Era-1 target builders' Vulkan
/// objects (image, memory, view, framebuffer — post chain, wet chain,
/// shadow chain). Texture/corner/overlay allocations stay outside this
/// scope; the existing fields' semantics are unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocationStats {
    pub device_memory: u64,
    pub texture_memory: u64,
    pub texture_bytes: u64,
    pub descriptor_pools: u64,
    pub descriptor_sets: u64,
    pub samplers: u64,
    /// Monotonic creation count of Era-1 target builder images
    /// (post, wet, shadow).
    pub target_images: u64,
    /// Monotonic creation count of Era-1 target builder image views.
    pub target_image_views: u64,
    /// Monotonic creation count of Era-1 target builder framebuffers.
    pub target_framebuffers: u64,
    /// Monotonic creation count of Era-1 target builder memory allocations.
    pub target_memories: u64,
    /// Monotonic destruction count of Era-1 target builder images.
    pub target_image_frees: u64,
    /// Monotonic destruction count of Era-1 target builder image views.
    pub target_view_frees: u64,
    /// Monotonic destruction count of Era-1 target builder framebuffers.
    pub target_framebuffer_frees: u64,
    /// Monotonic destruction count of Era-1 target builder memory allocations.
    pub target_memory_frees: u64,
    /// P5 R0 (§9.4, the attach/upload census): monotonic count of
    /// staging submissions — since P5 R3 (A20), one per POOLED batch
    /// (the census's submits-per-batch row: a whole build's uploads
    /// ride one submission) plus the retained per-object helper's
    /// one-shot submits on pool-unavailable devices. The helper's
    /// own whole lifetime (fresh pool, command buffer, fence, ONE
    /// queue submit, ONE blocking `wait_for_fences`, destruction)
    /// survives only on that fallback arm; the pooled batch is one
    /// submit + one fence from the SHARED pool. Read-only surface:
    /// recorded at the submit sites, never changed by any
    /// frame-path code.
    pub upload_submits: u64,
    /// P5 R0 (§9.4): accumulated wall-clock nanoseconds blocked
    /// inside the staging submissions' fence waits — the
    /// "blocking-wait total" row. Attach-time only (the frame path's
    /// fence waits are outside this counter). Since P5 R3 the wait
    /// lands where the DEFERRED arm drains it (the attach's
    /// batch-end drain) or at the inline flush — the CPU/GPU overlap
    /// the deferral recovers is exactly this quantity.
    pub upload_blocking_wait_ns: u64,
    /// P5 R0 (§9.4): monotonic count of device-local buffer uploads
    /// staged through a throwaway HOST_VISIBLE pair
    /// (`create_device_local_buffer_with_data`) — each call creates
    /// AND destroys one staging buffer plus one staging memory. The
    /// "staging object counts" row's buffer half. Since P5 R3 this
    /// reads ZERO on every pooled device (the shared pool replaces
    /// the pairs); the counter survives as the pool-unavailable
    /// fallback's census (and the before/after row's evidence).
    pub staged_buffer_uploads: u64,
    /// P5 R0 (§9.4): the PERMANENT per-texture staging tails — for
    /// every uploaded texture, the bytes of its single
    /// device-local allocation beyond the image's own memory
    /// requirement (the staging buffer's bytes plus the alignment
    /// padding between the image and staging regions), resident for
    /// the texture's whole lifetime. Since P5 R3 this reads ZERO on
    /// every pooled device (the tails are RETIRED — each texture's
    /// allocation is the image alone; the counter survives as the
    /// pool-unavailable fallback's census). `texture_bytes` above
    /// INCLUDES these same bytes in its per-texture totals on the
    /// fallback arm, so this field is the attribution slice, not an
    /// additional sum.
    pub texture_staging_tail_bytes: u64,
    /// P5 R3 (A20, §4.5 — the attach census's AFTER row): the
    /// staging pool's current backing capacity in bytes — ONE
    /// shared, persistently mapped, power-of-two-grown backing for
    /// every upload (0 before the first batch; the pool's existence
    /// proof: "objects → 1 pool"). Grows only at a batch that does
    /// not fit (see `staging_pool_growth_events`).
    pub staging_pool_bytes: u64,
    /// P5 R3: monotonic count of staging-pool GROWTH events — every
    /// backing re-creation at a larger size (the demand's power-of-
    /// two quantum, floored at 64 KiB, capped at 64 MiB; the old
    /// backing retired only after the pool's own in-flight fences
    /// drain). Attach-time only; the frame path never grows it.
    pub staging_pool_growth_events: u64,
    /// P5 R3: the bytes currently BOUND by the pool's readiness
    /// tracking — every region staged or submitted past the retired
    /// watermark (the in-flight batches plus any open batch's
    /// staged bytes). Zero exactly when every region has been
    /// retired on its OWN fence's signal; a never-signaling fence
    /// keeps this nonzero forever (the in-flight safety battery's
    /// observable).
    pub staging_bound_region_bytes: u64,
    /// CA-01 (the attach-atomicity census): monotonic creation count
    /// of the corner pipeline group's Vulkan objects (the lit,
    /// proxy, and rain pipelines plus the lit and proxy layouts —
    /// the five handles the group stages before publishing into the
    /// pipeline state). The paired frees counter below counts the
    /// group's scoped-owner releases; a FAILED attach that rolled
    /// back leaves the pair equal (created then released), which is
    /// the no-leak proof the attach battery asserts per injected
    /// fault site.
    pub corner_pipeline_objects: u64,
    /// CA-01: monotonic destruction count of those same corner
    /// pipeline group objects through the group's scoped owner (a
    /// failed or replaced build's partial release). Objects that
    /// COMMIT into the live pipeline state are freed later by the
    /// state's own `destroy` — outside this counter — so the pair
    /// reads equal exactly when every staged object was released.
    pub corner_pipeline_object_frees: u64,
    /// CA-11 (the growth-handle-loss census): monotonic count of
    /// arena-carve replacements STAGED through the scoped mapped-
    /// buffer owner (the region, instance, and pose growth paths'
    /// new buffer+memory pair, created before the old carve dies).
    /// The paired frees counter below counts the owner's releases; a
    /// growth whose fallible idle wait failed leaves the pair equal
    /// (staged then released — the new objects cleaned up, the old
    /// bindings intact), which is the no-leak proof the growth
    /// battery asserts per injected fault site.
    pub arena_replacements: u64,
    /// CA-11: monotonic destruction count of those same staged
    /// replacement pairs through the scoped owner's Drop. A
    /// replacement that COMMIT (retiring the old carve) is freed
    /// later by the owning state's destroy — outside this counter —
    /// so the pair reads equal exactly when every staged replacement
    /// was released.
    pub arena_replacement_frees: u64,
    /// E3 (the sampler-validation census): monotonic count of
    /// descriptor WRITES submitted through the device wrapper — the
    /// write-cost half of the descriptor story, counted at the one
    /// choke point every family's writes ride. Descriptor COUNTS
    /// (the pools/sets fields above) cannot establish write-cost
    /// parity on their own: this counter makes the writes a MEASURED
    /// quantity, read as deltas around the phases a battery compares.
    pub descriptor_writes: u64,
    /// E3: those writes' PAYLOAD bytes — every write's
    /// `descriptor_count` times the size of the info array its
    /// pointer rode (image info 24 B, buffer info 24 B, buffer view
    /// 8 B). The two designs the sampler comparison measures emit
    /// IDENTICAL counts and payload here (the binding-0 write's
    /// sampler field is in the image-info struct either way); the
    /// cost delta between them is the non-immutable binding's
    /// per-draw sampler resolution, measured separately as
    /// attachment cost and frame tails — never conflated with these.
    pub descriptor_write_payload_bytes: u64,
    /// E3: the live per-material sampler table's ENTRY count — the
    /// material-count-sized table `PerMaterialSamplers` attaches
    /// (each entry one pool sampler handle, selected once at
    /// attachment from the material's texture plan). ZERO under the
    /// explicit `ImmutableFirstAsset` control (no table exists).
    pub per_material_sampler_entries: u64,
    /// E3: that table's RETAINED bytes (entries × the sampler handle
    /// width) — the B-only live table storage, measured so the
    /// comparison's storage story is a number, not an assertion.
    pub per_material_sampler_table_bytes: u64,
}

/// Long-lived renderer statistics (Stage 2 authorization, item 4).
///
/// These are instrumentation readings of the simple Stage 2 scene — they
/// are not claims about the first game's performance (TECH-ARCHITECTURE
/// §6, stage-table policy — swept 2026-11-28, recoverable at `ba46501`).
#[derive(Debug, Clone)]
pub struct RenderStats {
    pub gpu_name: String,
    pub device_type: String,
    pub api_version: String,
    pub present_mode: String,
    pub supported_present_modes: Vec<String>,
    /// R3 (review-audit): the NEGOTIATED composite-alpha mode's name
    /// (the first supported entry of the opaque-window policy's
    /// preference order — observable surface facts as strings, the
    /// `present_mode` discipline; the output-alpha obligation it
    /// imposes rides the negotiated choice on the swapchain state).
    pub composite_alpha: String,
    pub surface_format: String,
    pub extent: (u32, u32),
    pub swapchain_images: u32,
    pub frames_presented: u64,
    pub swapchain_recreations: u64,
    pub validation_active: bool,
    /// Synchronization validation requested and ADVERTISEMENT-
    /// VERIFIED on the validation instance (finding 9's explicit
    /// enablement: the VK_EXT_validation_features pNext chained when
    /// `ValidationPreference::On` AND the validation layer's
    /// advertised extension list contains VK_EXT_validation_features
    /// — the layer honors the validation features only when it
    /// advertises the extension, so the advertisement is the
    /// strongest CPU-side acceptance signal; instance-creation
    /// success alone proves nothing about a pNext the layer may have
    /// silently ignored. A failed attempt or an unadvertising layer
    /// falls back with this false alongside `validation_active`, the
    /// run summary naming the gap through the environment
    /// diagnostics channel). When true, the `validation_errors`
    /// count includes the layer's synchronization-hazard findings
    /// (SYNC-HAZARD-*), so every gate asserting
    /// `validation_errors == 0` now also proves the render passes'
    /// execution and memory dependencies.
    pub sync_validation: bool,
    pub gpu_timestamps_supported: bool,
    pub validation_errors: u64,
    pub validation_warnings: u64,
    /// Last validation messages (bounded), most recent last.
    pub recent_validation: Vec<String>,
    /// F-03 Step 1 (fail-visible over fail-silent): cumulative
    /// dynamic-geometry vertices omitted because a frame's supply
    /// exceeded the frame slot's buffer capacity, with the peak
    /// supplied and the per-slot capacity for context. Zero in every
    /// ordinary run (the H3 proof); nonzero is REPORTED in the run
    /// summary, never fatal — the capacity/refusal policy is Step 2,
    /// separately authorized. The region capacity reads 0 until the
    /// lazy region buffer allocates (no region frames).
    pub region_truncated_vertices: u64,
    pub region_supplied_peak_vertices: u32,
    pub region_capacity_vertices: u32,
    pub overlay_truncated_vertices: u64,
    pub overlay_supplied_peak_vertices: u32,
    pub overlay_capacity_vertices: u32,
    /// P5 §1.3 (A11/R1): the instance carve's current per-slot
    /// capacity, instances (the max over frames — the carve only
    /// grows; 0 until the first populated frame, the region
    /// discipline). Landing P4 §3.6's named-but-unlanded
    /// observability: the budget and its use are reported, not a
    /// hidden global.
    pub instance_capacity: u32,
    /// P5 §1.3: the peak total population supplied in one frame
    /// (npc + vehicle + rain — the demand the carve sized against).
    pub instance_peak_used: u32,
    /// P5 §1.3: the pose carve's current per-slot capacity, blocks
    /// (0 until the first populated frame).
    pub pose_capacity: u32,
    /// P5 §1.3: the peak pose blocks supplied in one frame.
    pub pose_peak_used: u32,
    /// P5 §1.6: monotonic count of arena GROWTH events — carve
    /// re-creations at a larger size (the initial demand-sized carve
    /// is not an event; each event stalled its frame once under
    /// `device_wait_idle`, bounded by the pow2 quantum to at most
    /// `log2(cap / 64)` per session and carves never shrink).
    pub arena_growth_events: u64,
    /// P5 §3.3 (A18/R2): monotonic count of population mapped-region
    /// writes the dirty-generation protocol SKIPPED — instance,
    /// pose, and indirect blocks whose per-slot stamp already
    /// recorded the submission's generation (the between-tick and
    /// static-placement frames' whole saving, made observable). Zero
    /// for every un-opted (generation-0) caller.
    pub population_writes_skipped: u64,
    gpu_timing: TimingSamples,
    /// The negotiated depth format (corrective finding 4, F):
    /// the renderer's chosen depth format, reported so tests can
    /// verify fallbacks and the DepthFormatPreference knob.
    pub depth_format: String,
}

impl RenderStats {
    /// GPU render time (timestamp-derived), millisecond percentiles.
    pub fn gpu_ms_p50(&self) -> f64 {
        self.gpu_timing.percentile_ms(0.50)
    }

    pub fn gpu_ms_p95(&self) -> f64 {
        self.gpu_timing.percentile_ms(0.95)
    }

    pub fn gpu_ms_p99(&self) -> f64 {
        self.gpu_timing.percentile_ms(0.99)
    }

    pub fn gpu_ms_max(&self) -> f64 {
        self.gpu_timing.max_ms()
    }

    pub fn gpu_sample_count(&self) -> usize {
        self.gpu_timing.sample_count()
    }
}

/// The Stage 2 Vulkan renderer. Rendering cadence is caller-driven — the
/// renderer imposes no frame-rate ceiling, and rendering is deliberately
/// independent of the future fixed-rate campaign simulation (Stage 3,
/// gated). Drop performs the ordered teardown documented in
/// `crate::vulkan`.
pub struct Renderer {
    ctx: VulkanContext,
    swapchain: SwapchainState,
    pipes: PipelineState,
    frames: FrameState,
    config: RenderConfig,
    stats: RenderStats,
    /// The attached scene's CPU-side facts (P4 S2, completed at S6):
    /// the handle — the material-count bound the population
    /// validation reads. `None` until [`Self::attach_scene`]; the
    /// former `Corner` construction preference (the S2 migration's
    /// auto-attach adapter) is DELETED, so every consumer — the
    /// corner demo included — attaches its own
    /// [`SceneDescription`] through the public API. The description
    /// itself is consumed at attach (the GPU half lives in the
    /// context's scene resources; the shadow cascade's bounds travel
    /// per frame in the submission's [`crate::SceneFrame`], the
    /// authored value the caller holds with the description).
    scene: Option<AttachedScene>,
    /// R10 / G4's F-3: the attach transaction's GENERATION LEDGER —
    /// the landed [`crate::SceneLedger`], wired. Every attach (the
    /// first and every replacement) begins a generation
    /// (`begin_replacement`), publishes it only after the drain
    /// proved the uploads and bindings ready, and RETIRES the
    /// previous generation on its LAST submission fence (the frame
    /// slots the retiring scene's stamps name — see
    /// `FrameState::scene_stamps`); a failed upload ABANDONS its
    /// generation (the number burns, the live generation never
    /// displaced — the T03 quarantine's shape, unified).
    scene_ledger: crate::SceneLedger,
    overlay_enabled: bool,
    overlay_color: [f32; 4],
    /// The F-05 retained overlay-vertex buffer: rebuilt in place every
    /// frame (the capacity from the first frames is reused — no
    /// per-frame allocation or growth; the vertex content is
    /// identical to the allocating form).
    overlay_vertices: Vec<OverlayVertex>,
    atlas_text: AtlasText,
    /// The 6-E retained instance-byte buffer (the same F-05
    /// discipline, applied through
    /// [`crate::proxy_instances::repack_populations`]): repacked in
    /// place every populated frame; the capacity from the first
    /// populated frames is reused — no per-frame allocation or
    /// growth.
    instance_bytes: Vec<u8>,
    /// The retained pose byte buffer (the F-05 discipline applied to
    /// the pose blocks — repacked in place every populated frame,
    /// its capacity from the first frames reused forever).
    pose_bytes: Vec<u8>,
    /// P5 §3.3 (A18/R2): the retained repack buffers' generation
    /// records — which generation's bytes `instance_bytes` and
    /// `pose_bytes` each hold (0 = unknown: the initial state, and
    /// what every generation-0 submission resets to, so an opted-in
    /// generation can never reuse against a buffer holding some
    /// other population's bytes). The CPU half of the
    /// dirty-generation protocol; the per-frame-slot write half
    /// lives in the frame state's stamps.
    population_generations: PopulationGenerations,
    /// R7 — the renderer-owned population store: the retained
    /// immutable snapshots behind
    /// [`Self::retain_population`]/[`Self::update_population`]/
    /// [`Self::release_population`] (generational handles, bounded
    /// live occupancy, the globally-unique revision counter, and
    /// each snapshot's dirty-span log). The snapshot submission
    /// path reads it per frame (a handle resolution and the packed
    /// halves' borrow — no validation, no digest, no repack on a
    /// stable population).
    population_store: crate::population_snapshot::PopulationStore,
    proxy_draw_mode: ProxyDrawMode,
    /// The TEST-ONLY ripple debug mode (finding 15b's separation
    /// fixtures — see [`RippleDebugMode`]). The one retained
    /// renderer-level policy the submission adapter still reads per
    /// frame (with the proxy mode); `Off` by default and in every
    /// production frame.
    ripple_debug: RippleDebugMode,
    /// CA-12 (F12): the three arena budgets VALIDATED at
    /// construction — the shared representable capacity (`u32`, the
    /// pose arena device-checked against the binding-5 storage
    /// range/alignment). The ONE trio every later boundary reads:
    /// the frame policy's carve caps AND the submission policy's
    /// repack caps (widened to `usize` only at the public repack
    /// calls, losslessly), so the CPU typed-refusal boundary and
    /// the device carve ceiling are the same number by construction.
    arena_budgets: ArenaBudgets,
    /// R3 (review-audit, lane `ee/review-g1`): the EXPLICIT
    /// capture-surface mode — the swapchain's `clipped` flag, live
    /// through [`Self::set_capture_surface`] and threaded into every
    /// frame policy so each recreation honors it. Kept OUT of
    /// `RenderConfig` (four exhaustive engine-slice construction
    /// literals this crate does not own); the default `Clipped` is
    /// today's presentation byte-for-byte.
    capture_surface: crate::CaptureSurfacePreference,
    /// T06 (strict audit IV, §4.1): the renderer's LIFECYCLE state —
    /// CA-13's device-loss latch absorbed as the `DeviceLost` state
    /// (first observation wins, stable operation context, `refusal`
    /// delegating — the landed behavior preserved exactly) plus the
    /// NEW terminality: ANY `FrameSlotUnrecoverable` (ordinary
    /// source included) and the §4.3 stuck-fence class POISON, every
    /// device-touching entry refusing with the typed reason. See
    /// [`vulkan::RendererLifecycle`].
    lifecycle: vulkan::RendererLifecycle,
}

/// The Era-1 sky layer's frame description (the per-frame
/// [`crate::SceneFrame`] field the former sticky `set_sky` setting
/// fed): the palette and the celestial disc's direction. The
/// renderer derives the pass's remaining input (the inverse
/// view-projection) per frame from the camera matrix it is already
/// given — the caller supplies nothing per frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyFrame {
    /// The gradient + disc palette (see [`crate::sky::SkyPalette`];
    /// the day/night presets and `atmosphere_at` provide them).
    pub palette: crate::sky::SkyPalette,
    /// The direction TOWARD the celestial body (the sun by day, the
    /// moon by night; the presets' light directions). The renderer
    /// normalizes it (the CPU core's contract).
    pub disc_dir: [f32; 3],
}

/// The ripple tangent-displacement gain (the finding-19 semantics:
/// METERS of ground-plane push per unit of triangle-bump slope —
/// the shader projects the push into screen UV, so this constant
/// converts the unitless slope `amplitude / width` into world
/// meters, never directly into screen units).
///
/// THE RETUNE DERIVATION (the projection changed the gain's units
/// from raw screen-uv to world meters, so the visible magnitude was
/// re-derived to keep the audit's measured reference — a unit-
/// amplitude fresh band (slope a₀/w = 1/0.35 ≈ 2.857) pushing
/// ~5.85 px horizontally at 1280×720, the pre-corrective tree's
/// 0.0016/0.35 ≈ 0.00457 normalized ≈ 5.85 px): at the demo/gate
/// vantage (the eye [0, 1.7, 15] on the north road, the ground
/// rings 3–13 m out), the projection carries, per world meter of
/// ground-plane push, `½·focal/extent·extent_px = 565 px/m ÷
/// view_distance` — square-pixel equal in both axes (640·focal/
/// aspect == 360·focal at 1280×720). At the representative 8.2 m
/// ring (the gate's [0, 7] ground point) that is 69 px/m, so a
/// push of 2.857·g meters spans 197·g px; g = 0.03 gives 5.9 px —
/// the old visible magnitude, now camera-correct (the nearer
/// forced rings foreshorten to ~15 px at 3.2 m, the farther ones
/// compress to ~4 px at 11.7 m — the perspective the raw add
/// never carried). PROVISIONAL pending the lavapipe ink
/// measurement, as the pre-corrective value was.
pub const RIPPLE_UV_GAIN: f32 = 0.03;
/// The ripple roughen gain: the bump coverage's dimming of the
/// Schlick blend (0.5 = the peak coverage halves the mirror).
pub const RIPPLE_ROUGHEN_GAIN: f32 = 0.5;

/// TEST-ONLY ripple debug mode (the Era-2 audit finding 15b
/// separation fixtures): selects which perturbation term the wet
/// ground re-draw applies, so the ink gate can isolate the UV
/// displacement and the blend dimming into separate fixtures.
/// `Off` is the shipped path — the production packing writes lane
/// 0.0 into the uniform's `rows[1]`.y and every demo frame runs it;
/// the two suppressors ride the SAME spare lane the shader reads
/// (`ground_reflect.wgsl`'s params1.y — the packing's layout
/// contract, documented test-only). The CPU oracle
/// (`planar::ripple_perturbation`) mirrors the SHIPPED mode-0 path
/// term-for-term; the suppressors remove whole terms (never
/// re-shape them), so a suppressed fixture's surviving term is
/// still the oracle's own arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RippleDebugMode {
    /// The shipped path: both the UV displacement and the blend
    /// roughening active (uniform lane 0.0).
    #[default]
    Off,
    /// The UV/displacement term suppressed (uniform lane 1.0):
    /// blend only — the roughening dims the mirror, the sample
    /// position never moves.
    BlendOnly,
    /// The blend/roughen term suppressed (uniform lane 2.0):
    /// displacement only — the sample position moves, the mirror
    /// never dims.
    DisplacementOnly,
}

impl RippleDebugMode {
    /// The uniform lane value (ground_reflect.wgsl's params1.y).
    fn uniform_lane(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::BlendOnly => 1.0,
            Self::DisplacementOnly => 2.0,
        }
    }
}

/// The attached scene's retained fact (the renderer's `scene`
/// field's payload — see its doc): plain `Copy` data distilled from
/// the consumed [`SceneDescription`] at attach. The handle's
/// material count is the population validation bound (the S1-era
/// `lit_scene::materials().len()` read). The shadow cascade's
/// bounds are NOT retained here: the submission's
/// [`crate::SceneFrame`] carries them per frame — authored content
/// the caller holds alongside the description it attached.
#[derive(Debug, Clone, Copy)]
struct AttachedScene {
    handle: SceneHandle,
}

/// Sampler selection for comparisons against the pre-promotion renderer.
/// The explicit policy API is experimental. Normal attachment selects
/// [`Self::PerMaterialSamplers`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentalScenePolicy {
    /// Historical control. The scene pass binds the first asset's sampler
    /// throughout, and the other families share the pool's nearest sampler.
    ImmutableFirstAsset,
    /// Resolve each material's texture plan once during attachment. All
    /// pass families use the same table and the same two pooled samplers.
    PerMaterialSamplers,
}

/// The attach step behind the public API
/// ([`Renderer::attach_scene`]): validate the description WHOLE,
/// device-free (a refusal builds nothing and leaves the context
/// untouched), then upload through the context's scene-resource
/// machinery. Pre-submit failures leave the context unchanged;
/// post-submit failures retain the partial resources and tickets in
/// quarantine, then distill the retained facts. The INSTALL the
/// machinery performs is STAGING: the caller completes the
/// transaction by building the corner pipeline group and publishes
/// the handle only on full success, rolling the install back
/// through [`VulkanContext::release_staged_scene_resources`]
/// otherwise (CA-01 — see the public method's doc). ONE scene per
/// context at a time — the REPLACEMENT's caller (the public method)
/// holds the live scene out for its retirement first, so the
/// context's one-scene budget serves every attach (the swap's abort
/// arm restores the held-out scene — the failed upload never
/// displaces the live generation).
///
/// T03 (the transaction) + R10 (the aggregation): the retained facts
/// travel WITH the build's flushed batches' aggregated tickets — the
/// identity the transaction tracks until the drain proves EVERY
/// upload's readiness (`None` on the pool-unavailable fallback arm;
/// the chunked arm's unresolved tickets join the monolithic arm's
/// deferred one).
fn attach_description(
    ctx: &mut VulkanContext,
    program: SceneProgram,
    policy: ExperimentalScenePolicy,
) -> Result<(AttachedScene, Option<vulkan::UploadTicketAggregate>), RendererError> {
    // R11: the generalized admission — the whole program contract
    // (the legacy checks the description path ran, PLUS the
    // indexed-extension contracts when the program carries them).
    let checked = program.checked()?;
    let material_count = program.materials.len() as u32;
    let ticket = ctx.attach_scene_resources(checked, policy)?;
    Ok((
        AttachedScene {
            handle: SceneHandle { material_count },
        },
        ticket,
    ))
}

/// T03 (strict audit IV, §3.1's contract, the pure half): the
/// transaction's outcome state machine — what a DRAIN failure at the
/// commit point becomes. `(a)` is the success arm (no error); a
/// device loss is `(c)` (the lifecycle latch takes it — every later
/// device-touching entry refused, the quarantine becomes the
/// device-loss teardown); EVERYTHING else is `(b)` (the quarantine:
/// the staged resources retained under their ticket, the budget
/// freed, the handle never published, retry supported). Pure —
/// unit-pinned; the transaction runs THIS function over the real
/// drain error.
fn classify_attach_drain_failure(error: &RendererError) -> AttachDrainOutcome {
    if matches!(error, RendererError::DeviceLost { .. }) {
        AttachDrainOutcome::TerminalLoss
    } else {
        AttachDrainOutcome::QuarantineAndRetry
    }
}

/// T03 §3.1: the transaction's outcome for a drain failure (see
/// [`classify_attach_drain_failure`]).
enum AttachDrainOutcome {
    /// Outcome (b): quarantine the staged resources under the
    /// ticket; the budget frees; the handle never publishes; the
    /// retry is supported.
    QuarantineAndRetry,
    /// Outcome (c): the device-loss latch — every later
    /// device-touching entry refused; the staged resources stay for
    /// the device-loss teardown (destroys proceed on the
    /// loss-abandon semantics).
    TerminalLoss,
}

impl Renderer {
    pub fn new(window: &SdlWindow, config: RenderConfig) -> Result<Renderer, RendererError> {
        Self::new_with_post_filter(window, config, crate::post::PostFilter::Native)
    }

    /// Select a presentation filter without changing the scene, simulation
    /// or the layout of existing render configurations.
    pub fn new_with_post_filter(
        window: &SdlWindow,
        config: RenderConfig,
        filter: crate::post::PostFilter,
    ) -> Result<Renderer, RendererError> {
        Self::new_with_post_filters(
            window,
            config,
            crate::post::PostFilters {
                scene: filter,
                ..Default::default()
            },
        )
    }

    /// Choose the HDR scene and bloom filters independently. Postless frames
    /// bypass both stages.
    pub fn new_with_post_filters(
        window: &SdlWindow,
        config: RenderConfig,
        filters: crate::post::PostFilters,
    ) -> Result<Renderer, RendererError> {
        let atlas_text = AtlasText::default();
        let (mut ctx, validation_active, sync_validation) =
            VulkanContext::new(window, atlas_text.atlas(), &config, filters)?;
        // CA-12 (F12): the shared representable-capacity validation,
        // at construction, against the LIVE device — the audit's
        // "validate a shared representable capacity at construction;
        // include device limits, per-slot sizes and dynamic-offset
        // alignment": the three configured `usize` budgets narrow
        // ONCE here (a budget outside the representable `u32`
        // domain refuses, named — the pre-fix `cap as u32` sites at
        // the carves silently wrapped it to a different number), and
        // the pose budget checks the binding-5 storage range and
        // offset alignment its cap-clamped carve would bind. The
        // ladder discipline: this is the context's own stage — a
        // refusal destroys exactly what exists so far.
        let (max_storage_buffer_range, min_storage_buffer_offset_alignment) =
            ctx.pose_binding_limits();
        let arena_budgets = match ArenaBudgets::validate(
            &config,
            max_storage_buffer_range,
            min_storage_buffer_offset_alignment,
        ) {
            Ok(budgets) => budgets,
            Err(error) => {
                ctx.destroy();
                return Err(error);
            }
        };
        // P4 S6: the `Corner` construction preference is deleted —
        // authored scene content reaches the renderer ONLY through
        // [`Self::attach_scene`] (the demo and every test attach
        // their own description). Construction builds no scene
        // resources; the ladder below is the plain
        // context→format→pipelines→swapchain→frames climb.
        // Cross-stage cleanup (corrective finding G): each constructor
        // cleans up its own partials; this ladder releases completed
        // stages when a later stage fails.
        let (format, color_space) = match pick_surface_format(&ctx) {
            Ok(picked) => picked,
            Err(error) => {
                ctx.destroy();
                return Err(error);
            }
        };
        // The depth format is chosen once and shared by the render pass
        // and every depth attachment (corrective finding F). A device
        // supporting none of the three probed formats refuses typed
        // (RENDER-03) — never the pre-fix unchecked D16_UNORM.
        let depth_format =
            match pick_depth_format(ctx.ffi_instance(), ctx.physical_device, config.depth_format) {
                Ok(format) => format,
                Err(error) => {
                    ctx.destroy();
                    return Err(error);
                }
            };
        // The demo-scene preference is fixed at construction (P3): the
        // static Stage-2 demonstration scene uploads only on the
        // explicit opt-in, and every later pipeline replacement is
        // built with this same live preference.
        let mut pipes = match PipelineState::new(&ctx, format, depth_format, config.demo_scene) {
            Ok(pipes) => pipes,
            Err(error) => {
                ctx.destroy();
                return Err(error);
            }
        };
        let (width, height) = window.size_in_pixels();
        let mut swapchain = match SwapchainState::new(
            &ctx,
            (width, height),
            config.present_mode,
            // R3: the construction-time capture-surface mode — the
            // `Clipped` default (today's behavior, byte-identical);
            // `set_capture_surface` changes it live.
            crate::CaptureSurfacePreference::default(),
            format,
            color_space,
            // Same-typed end to end since the residue sweep: the
            // render_pass face and SwapchainState::new's params are the
            // ffi transcription's own (the L3f-1 creation-input clause
            // closed at RES-1 — no conversion remains at this edge).
            pipes.render_pass,
            depth_format,
            // L3l (the lead's pre-ruled site — the L3f-1 collapse):
            // the swapchain state's own handle currency is the ffi
            // transcription now; the null rides the same route the
            // disclosure class documented (this module's chain to the
            // transcriptions — textures.rs's re-export, lib.rs:56).
            crate::textures::SwapchainKHR::null(),
        ) {
            Ok(swapchain) => swapchain,
            Err(error) => {
                pipes.destroy(&ctx);
                ctx.destroy();
                return Err(error);
            }
        };
        let frames = match FrameState::new(&ctx, swapchain.image_count) {
            Ok(frames) => frames,
            Err(error) => {
                swapchain.destroy(&ctx);
                pipes.destroy(&ctx);
                ctx.destroy();
                return Err(error);
            }
        };
        let stats = RenderStats {
            gpu_name: ctx.gpu_name.clone(),
            device_type: ctx.device_type.clone(),
            api_version: ctx.api_version.clone(),
            // L3l (the L3f-1 collapse — the frame band's consumer
            // reads) + the residue sweep: the state's present_mode,
            // format, composite-alpha and depth-format faces are all
            // the ffi transcriptions now; the stats reads are direct.
            // The Debug rendering is the transcription's ash-compatible
            // form, so the published strings stay byte-identical.
            present_mode: present_mode_str(swapchain.present_mode).to_string(),
            supported_present_modes: ctx
                .supported_present_modes
                .iter()
                .map(|mode| present_mode_str(*mode).to_string())
                .collect(),
            composite_alpha: crate::config::composite_alpha_str(swapchain.composite_alpha.mode)
                .to_string(),
            // The format face is the ffi transcription (the Debug
            // rendering matches ash's variant-name form).
            surface_format: format!("{:?}", swapchain.format),
            extent: (swapchain.extent.width, swapchain.extent.height),
            swapchain_images: swapchain.image_count,
            frames_presented: 0,
            swapchain_recreations: 0,
            validation_active,
            sync_validation,
            gpu_timestamps_supported: frames.timestamps_supported,
            validation_errors: 0,
            validation_warnings: 0,
            recent_validation: Vec::new(),
            region_truncated_vertices: 0,
            region_supplied_peak_vertices: 0,
            region_capacity_vertices: 0,
            overlay_truncated_vertices: 0,
            overlay_supplied_peak_vertices: 0,
            overlay_capacity_vertices: 0,
            instance_capacity: 0,
            instance_peak_used: 0,
            pose_capacity: 0,
            pose_peak_used: 0,
            arena_growth_events: 0,
            population_writes_skipped: 0,
            gpu_timing: TimingSamples::default(),
            depth_format: format!("{:?}", depth_format),
        };
        Ok(Renderer {
            ctx,
            swapchain,
            pipes,
            frames,
            config,
            stats,
            scene: None,
            scene_ledger: crate::SceneLedger::new(),
            overlay_enabled: true,
            overlay_color: [0.72, 1.0, 0.78, 0.85],
            overlay_vertices: Vec::new(),
            atlas_text,
            instance_bytes: Vec::new(),
            pose_bytes: Vec::new(),
            population_generations: PopulationGenerations::default(),
            population_store: crate::population_snapshot::PopulationStore::new(),
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::Off,
            arena_budgets,
            // R3: the capture-surface mode's construction default —
            // `Clipped`, today's presentation byte-for-byte; the
            // explicit opt-in is `set_capture_surface`.
            capture_surface: crate::CaptureSurfacePreference::default(),
            lifecycle: vulkan::RendererLifecycle::new(),
        })
    }

    /// Renders one frame. `window_size` is the current window size in
    /// pixels — the application owns window state (the Stage 1 shell), and
    /// the renderer never queries SDL after construction. A minimized
    /// window (zero extent) presents nothing. `region_scene` is dynamic
    /// per-frame geometry (Stage 4 graphical integration: region area
    /// plates + NPC render proxies) drawn through the scene pipeline from
    /// a per-frame-slot persistently mapped buffer — the overlay's
    /// dynamic-update pattern; an empty slice draws nothing (the Stage
    /// 2/3 default path). `overlay_text` renders the debug overlay when
    /// overlays are enabled.
    pub fn render_frame(
        &mut self,
        view_proj: &[[f32; 4]; 4],
        region_scene: &[SceneVertex],
        overlay_text: Option<&str>,
        window_size: (u32, u32),
    ) -> Result<FrameResult, RendererError> {
        self.render_layers(
            view_proj,
            region_scene,
            None,
            &[],
            overlay_text,
            window_size,
        )
    }

    /// Draws the world, an optional foreground with independent depth,
    /// and one screen-space batch. World and foreground share the same
    /// scene slot, in that order. HUD and diagnostics share the overlay
    /// slot in that order. At capacity, foreground takes precedence over
    /// world geometry and HUD takes precedence over diagnostics. Omitted
    /// vertex counts are returned in `FrameResult::geometry`.
    /// All supplied batches are triangle lists (three
    /// vertices per primitive). The diagnostics toggle controls only the text.
    pub fn render_layers(
        &mut self,
        view_proj: &[[f32; 4]; 4],
        world: &[SceneVertex],
        foreground: Option<SceneLayer<'_>>,
        hud: &[OverlayVertex],
        debug_text: Option<&str>,
        window_size: (u32, u32),
    ) -> Result<FrameResult, RendererError> {
        // CA-13 (F13/A14): the device-loss entry gate — a latched
        // loss refuses without touching the dead device
        // (`render_frame` delegates here, so this gate covers both
        // entries).
        if let Some(refusal) = self.lifecycle.refusal() {
            return Err(refusal);
        }
        // The F-05 overlay-vertex reuse (the audit's measured
        // candidate): the glyph vertices are rebuilt into the
        // renderer's own retained buffer — the capacity from the
        // first frames is reused every frame (no per-frame
        // allocation or growth; the vertex content is identical).
        if self.overlay_enabled {
            if let Some(text) = debug_text {
                self.atlas_text.build_overlay_vertices_into(
                    &mut self.overlay_vertices,
                    text,
                    window_size,
                    self.overlay_color,
                );
            } else {
                self.overlay_vertices.clear();
            }
        } else {
            self.overlay_vertices.clear();
        }
        // The frame flow — the layers-only input set as ONE bundle
        // (A04, design §3.4): the same fifteen positional parameters
        // this call once threaded, with every scene-half input off
        // (the sky layer is a scene-backed-family feature — the
        // submission's `scene.sky` field; the general region path
        // stays skyless. The post chain likewise (the region path
        // stays postless — the layers-only shape's documented
        // scope), and the wet reflection with it).
        let frame = InternalFrame::new(FrameInputs {
            window_size,
            view_proj: *view_proj,
            region_vertices: world,
            foreground,
            hud,
            debug_overlay: &self.overlay_vertices,
            corner_params: None,
            proxy: None,
            shadowed: None,
            sky: None,
            post: false,
            wet: None,
            population_repacked: Default::default(),
        });
        let policy = self.frame_policy();
        let outcome = match vulkan::render_frame(
            &mut self.ctx,
            &mut self.swapchain,
            &mut self.pipes,
            &mut self.frames,
            policy,
            &frame,
        ) {
            Ok(outcome) => outcome,
            // CA-13 (F13/A14) + T06: the error passes the lifecycle
            // on its way out — a device loss latches for every later
            // entry, and a terminal slot failure or a §4.3 stuck
            // fence POISONS it (every later device-touching entry
            // refused with the typed reason).
            Err(error) => {
                self.lifecycle.note_recreate(self.frames.needs_recreate);
                self.lifecycle.observe(&error);
                return Err(error);
            }
        };
        // T06 §4.1: the deferred-recreation intent mirrored into the
        // lifecycle (internal-only, NOT an error state — the next
        // proceeding frame's recreation block consumes it).
        self.lifecycle.note_recreate(self.frames.needs_recreate);
        Ok(self.finish_frame(outcome))
    }

    /// Attaches one scene's authored content (P4 S2 — the design's
    /// §3.2 attach-time surface): the mesh, the material table,
    /// the albedo set, the shadow bounds, and the wet ground's
    /// roles, all as caller data. The description is validated
    /// WHOLE before anything is built (a refusal — an incoherent
    /// mesh/table/roles shape, or a material count outside the
    /// pass families' compiled shape — builds nothing and leaves
    /// the renderer exactly as it was), then uploaded once through
    /// the scene-resource machinery, and the returned
    /// [`SceneHandle`] is the proof the content is live: every
    /// scene-backed frame ([`Self::submit_frame`]'s `scene` half)
    /// draws it.
    ///
    /// ALL-OR-NOTHING (CA-01, the attach-atomicity contract): the
    /// resource upload and the dependent corner-pipeline group are
    /// one STAGED transaction — a failure at ANY creation step
    /// rolls the whole attach back (the staged resources released,
    /// no partial pipeline group, no handle published), so the
    /// renderer is exactly as it was and a RETRY of the same
    /// description is as clean as a first attach.
    ///
    /// ONE LIVE scene at a time, REPLACEABLE in the swappable shape
    /// (R10 / G4's F-3, since this lane): the landed
    /// [`crate::SceneLedger`] drives every attach — a first attach
    /// publishes generation 1 after the drain proved its uploads and
    /// bindings ready, and a LATER attach on a renderer whose
    /// scene-binding pass families have not been built (no
    /// scene-backed frame drew yet — the attach-only shape) is a
    /// REPLACEMENT: the old generation retires on its LAST submission
    /// fence (the frame slots that drew it), its corner pipeline
    /// group and resources releasing only then, and the failed
    /// replacement never displaces the live generation (the retry
    /// mints a fresh generation — the T03 quarantine's shape). A
    /// renderer with any scene-binding family live (the shadow,
    /// skinned, shadowed-populated, reflection, or post families)
    /// keeps the typed refusal naming them — those families bind the
    /// attached mesh/material buffers and need the dynamic-count
    /// rebuild to swap; construct a fresh renderer for that content
    /// today. Since S6 this is the ONLY way authored scene content
    /// reaches the renderer (the `Corner` construction preference
    /// and its migration shim are deleted); the corner demo and
    /// every corner gate attach their own description through this
    /// call, and the second scene (engine-slice's garage) proves the
    /// fresh-renderer boundary.
    ///
    /// R11: the COMPATIBILITY entry — the legacy description cannot
    /// express an index stream or spatial groups, so this call
    /// lifts it into the generalized program
    /// ([`SceneDescription::into_program`], the additive default:
    /// no indices, no groups) and runs the ONE attach transaction
    /// every authoring tier shares. Indexed/culled scenes attach
    /// through [`Self::attach_program`].
    pub fn attach_scene(&mut self, scene: SceneDescription) -> Result<SceneHandle, RendererError> {
        self.attach_program(scene.into_program())
    }

    /// Explicit sampler choice for comparisons with the previous renderer.
    /// Admission, replacement and retirement use the ordinary transaction.
    pub fn attach_program_experimental(
        &mut self,
        program: SceneProgram,
        policy: ExperimentalScenePolicy,
    ) -> Result<SceneHandle, RendererError> {
        self.attach_program_with_policy(program, policy)
    }

    /// R11 (the rendering audit's "a large authored world cannot use
    /// the renderer's existing demo-only indexed draw through this
    /// scene interface"): the GENERALIZED attach entry — the
    /// authored program with the OPTIONAL indexed-geometry extension
    /// (the 16/32-bit index stream, the index draw table, the
    /// primitives' local bounds, and the spatial groups the
    /// conservative CPU culling consumes; `indexed: None` is exactly
    /// the legacy shape). The SAME transaction as
    /// [`Self::attach_scene`]: the quarantine reconciliation, the
    /// replacement gate, the ledger generation, the staged resource
    /// build, the drain-before-publish ordering, and the retirement
    /// — one attach path, two authoring tiers.
    /// Each material uses its texture's sampling policy in every pass,
    /// independently of the order of the texture table.
    pub fn attach_program(&mut self, program: SceneProgram) -> Result<SceneHandle, RendererError> {
        self.attach_program_with_policy(program, ExperimentalScenePolicy::PerMaterialSamplers)
    }

    /// Release a standalone shadow pass before changing preview content.
    /// Waits for GPU idle only when a pass exists. The attached scene
    /// remains usable and the next shadowed frame rebuilds lazily.
    pub fn release_preview_shadows(&mut self) -> Result<(), RendererError> {
        if let Some(refusal) = self.lifecycle.refusal() {
            return Err(refusal);
        }
        let result = self.pipes.release_preview_shadows(&self.ctx, &self.frames);
        if let Err(error) = &result {
            self.lifecycle.observe(error);
        }
        result
    }

    /// The attach transaction both entries share (the experimental
    /// knob's only seam: the policy travels to the corner resource
    /// build, which derives binding 0's sampler policy from it —
    /// everything else, the whole T03 transaction, is identical).
    fn attach_program_with_policy(
        &mut self,
        program: SceneProgram,
        policy: ExperimentalScenePolicy,
    ) -> Result<SceneHandle, RendererError> {
        // CA-13 (F13/A14) + T06: the lifecycle entry gate — attach is
        // a device-touching entry (uploads, pipeline creation); a
        // latched loss or a poison refuses without touching the
        // dead device.
        if let Some(refusal) = self.lifecycle.refusal() {
            return Err(refusal);
        }
        // T03 (the transaction) — STEP 0, THE QUARANTINE
        // RECONCILIATION: a previous attach's deferred upload may
        // still be in flight under its ticket. The ticket's
        // completion is the T16 typed poll: completed → release the
        // quarantine (the committed corner pipeline group FIRST —
        // its pipelines were built against the quarantined
        // resources' descriptor layout, and the fresh attach below
        // rebuilds it against the fresh layout — then the resources
        // themselves) and proceed; pending → the attach refuses
        // typed, retry after the upload completes (outcome (b));
        // a loss at the poll → outcome (c).
        match self.ctx.probe_quarantined_scene() {
            vulkan::QuarantineReconciliation::None => {}
            vulkan::QuarantineReconciliation::Released => {
                self.pipes.release_corner_group(&self.ctx);
                self.ctx.release_quarantined_scene();
            }
            vulkan::QuarantineReconciliation::StillInFlight => {
                return Err(RendererError::Vulkan(
                    "a previous attach's upload is still in flight (quarantined \
                     under its ticket — a timeout is not completion); retry \
                     after it completes"
                        .into(),
                ));
            }
            vulkan::QuarantineReconciliation::Failed(error) => {
                self.lifecycle.observe(&error);
                return Err(error);
            }
        }
        // R10 / G4's F-3 — THE REPLACEMENT GATE: a second attach on a
        // renderer whose scene is still live is a REPLACEMENT (the
        // landed [`crate::SceneLedger`]'s contract), not the base's
        // lifetime refusal — but only in the swappable shape: the
        // pass families that BIND the live scene's resources (the
        // shadow, skinned, shadowed-populated, reflection, and post
        // families) cannot survive the swap without a rebuild against
        // the new scene (the dynamic-count generalization the
        // CA-14 design record's migration plan flags,
        // `docs/engineering-excellence/DECISIONS.md#ca-14-scene-contract`),
        // so a
        // renderer with ANY of them live keeps the typed refusal,
        // naming the blockers. The swappable shape — no scene-backed
        // frame drew yet (the attach-only renderer) — holds the old
        // scene OUT for its retirement below.
        let old_scene: Option<(vulkan::corner::CornerResources, crate::SceneGeneration)> =
            if self.ctx.corner.is_some() {
                if let Some(families) = self.pipes.scene_binding_families_live(&self.ctx) {
                    return Err(RendererError::Vulkan(format!(
                        "a scene is attached and {families} bind its resources — one \
                         scene per renderer while the scene-binding families live (the \
                         dynamic-count rebuild is the flagged generalization; construct \
                         a fresh renderer for different content)"
                    )));
                }
                let old_generation = self
                    .scene_ledger
                    .live()
                    .expect("a live scene carries its ledger generation");
                Some((
                    self.ctx
                        .take_live_scene()
                        .expect("the corner existed above"),
                    old_generation,
                ))
            } else {
                None
            };
        // The ledger's generation — the FIRST attach and every
        // replacement alike mint through `begin_replacement` (the
        // in-flight refusal here is the quarantine's own shape;
        // every prior attach published or abandoned, so it is
        // structurally unreachable — the old scene restores on the
        // defended arm).
        let generation = match self.scene_ledger.begin_replacement() {
            Ok(generation) => generation,
            Err(error) => {
                if let Some((old, old_generation)) = old_scene {
                    self.ctx.restore_live_scene(old, old_generation);
                }
                return Err(error);
            }
        };
        // CA-01 (attach atomicity): the attach is a STAGED
        // transaction. The resources install FIRST (the pipeline
        // group binds their descriptor layout), but until the group
        // commits they are STAGING — and if the group's assembly
        // fails, the guard below releases them, leaving the
        // renderer exactly as it was: no installed resources (the
        // context's one-scene budget unconsumed), no partial
        // pipeline group, no published handle — and the RETRY of the
        // same description is as clean as a first attach. The
        // replacement's abort arm additionally RESTORES the held-out
        // old scene (the ledger's abandon: the failed number burns,
        // the live generation never displaced).
        let (attached, tickets) = match attach_description(&mut self.ctx, program, policy) {
            Ok(attached) => attached,
            Err(error) => {
                self.abort_replacement(old_scene, generation);
                self.lifecycle.observe(&error);
                return Err(error);
            }
        };
        // R10 / F-3 — THE RETIREMENT GATE: wait the OLD generation's
        // LAST REFERENCING FENCES — the frame slots whose submissions
        // drew it (the per-slot scene stamps) — BEFORE releasing the
        // old corner group (its pipelines were bound by exactly those
        // submissions) and the old resources. The wait is the growth
        // window's own bounded, classified drain (no device-wide
        // idle); a stuck fence surfaces typed and takes the T03
        // quarantine arm below (the new scene's deferred batch may
        // still be in flight under its ticket).
        if let Some((_, old_generation)) = &old_scene
            && let Err(error) = self.wait_scene_reference_fences(*old_generation)
        {
            self.lifecycle.observe(&error);
            match classify_attach_drain_failure(&error) {
                AttachDrainOutcome::TerminalLoss => {
                    self.retire_on_terminal_loss(old_scene, generation);
                    return Err(error);
                }
                AttachDrainOutcome::QuarantineAndRetry => {
                    self.ctx.quarantine_staged_scene(tickets);
                    self.abort_replacement(old_scene, generation);
                    return Err(error);
                }
            }
        }
        // The old group releases NOW (its referencing submissions'
        // fences signaled above); the new group builds against the
        // new layout immediately after (the ensure's non-null
        // heuristic rebuilds because the release nulled the fields —
        // the T03 reconciliation's own shape).
        if old_scene.is_some() {
            self.pipes.release_corner_group(&self.ctx);
        }
        // The corner-family pipelines (P4 S6): the scene attaches
        // AFTER construction, so the lit/proxy/rain objects — which
        // bind the ATTACHED scene's descriptor layout — are assembled
        // here (idempotent; the swapchain-recreation path builds them
        // at pipeline-state creation because the scene predates the
        // new state there). Before this ensure, a scene attached
        // after construction left those handles null and the first
        // scene-backed frame bound a null pipeline — found as an
        // access violation on the rig GPU, invisible to every
        // pre-S6 path (the Corner preference attached before
        // construction; the Omitted path never drew the scene
        // family).
        if let Err(error) = self.pipes.ensure_corner_pipelines(&self.ctx) {
            // The rollback guard: the staged resources die here, the
            // pipeline state was never written (the group staging),
            // and the error propagates — the retry re-runs the whole
            // attach from a clean context. The replacement's abort
            // arm restores the old scene and REBUILDS its corner
            // group (the T03 reconciliation's own retry shape).
            self.ctx.release_staged_scene_resources();
            // T06 §3.4/§4.2: a loss observed INSIDE the rollback's
            // disposal (the classified idle/drain record) surfaces to
            // the lifecycle — the disposal observing.
            if let Some(disposal) = self.ctx.take_release_idle_failure() {
                self.lifecycle.observe(&disposal);
            }
            if old_scene.is_some() {
                // The held-out old scene returns live, its group
                // rebuilt against its OWN (still-live) descriptor
                // layout — a failure here rides the lifecycle
                // observe below (the original error rules; the
                // rebuilt group is the retry's path).
                if let Err(rebuild) = self.pipes.ensure_corner_pipelines(&self.ctx) {
                    self.lifecycle.observe(&rebuild);
                }
            }
            self.abort_replacement(old_scene, generation);
            // CA-13: the pipeline creation is device work — the loss
            // latches here too.
            self.lifecycle.observe(&error);
            return Err(error);
        }
        // T03 (the transaction) — STEP 4, THE DRAIN MOVED BEFORE THE
        // PUBLISH: the scene and its handle become frame-visible
        // only on PROVEN upload readiness (R10: EVERY chunk's
        // readiness — the aggregate's unresolved tickets drain with
        // the pool). The pre-fix order published first and drained
        // later — a drain failure then returned `Err` with the scene
        // already live and the committed pipeline group un-releasable
        // (the CA-01 discipline ends at the commit). The deferral's
        // PERFORMANCE value is preserved: the pipeline-group build
        // above still overlaps the copies; only the publication moves
        // behind the drain.
        if let Err(error) = self.ctx.drain_staging() {
            // CA-13 + T06: the drain is device work — the loss
            // latches/poisons on its way out like every other
            // device-touching step.
            self.lifecycle.observe(&error);
            match classify_attach_drain_failure(&error) {
                // Outcome (c): every later device-touching entry
                // refused; the staged resources stay installed for
                // the DEVICE-LOSS TEARDOWN (destroys proceed on the
                // loss-abandon semantics — the spec's supported path
                // after ERROR_DEVICE_LOST; the held-out old scene
                // releases under the same semantics).
                AttachDrainOutcome::TerminalLoss => {
                    self.retire_on_terminal_loss(old_scene, generation);
                    return Err(error);
                }
                // Outcome (b): QUARANTINE, do not destroy — the
                // staged resources move under their tickets (the
                // in-flight copies may still reference them; a
                // timeout is not completion), the one-scene budget
                // frees for the RESTORED old scene (the replacement
                // never displaced the live generation — the ledger's
                // abandon), and the handle was never published: the
                // renderer is exactly as it was, and the RETRY is
                // supported (the reconciliation above re-drains the
                // tickets and releases on completion).
                AttachDrainOutcome::QuarantineAndRetry => {
                    self.ctx.quarantine_staged_scene(tickets);
                    self.abort_replacement(old_scene, generation);
                    return Err(error);
                }
            }
        }
        // R10 / F-3 — THE PUBLISH: the new generation goes live (the
        // ledger's single visibility point, after the drain proved
        // every upload ready); the old generation (if any) RETIRES —
        // its last referencing fences already signaled above, so the
        // signal + reap release it NOW (its corner group released,
        // its resources destroyed — the retirement's end), and the
        // per-slot scene stamps clear (the new generation's stamps
        // begin; the old stamps were the retirement's proof,
        // consumed).
        self.scene_ledger
            .publish(generation, true)
            .expect("the attach's own uploading generation publishes");
        if let Some((old, old_generation)) = old_scene {
            self.scene_ledger
                .signal_last_fence(old_generation)
                .expect("the retiring generation stays in the ledger");
            let released = self.scene_ledger.reap();
            debug_assert_eq!(
                released,
                vec![old_generation],
                "the reaper releases exactly the retired generation"
            );
            // SAFETY: every referencing submission's fence signaled
            // (the wait above) and the pending-capture count is zero
            // (the device captures reference swapchain images, never
            // the scene's resources — the ledger's capture arm stays
            // available for a future capture-rebind consumer).
            old.destroy(&self.ctx);
            self.frames.scene_stamps = std::array::from_fn(|_| None);
        }
        self.ctx.note_live_scene_generation(generation);
        // Full success — publish the retained facts and the handle
        // together (the one place the attach becomes visible to
        // frames; T03's single visibility point).
        let handle = attached.handle;
        self.scene = Some(attached);
        Ok(handle)
    }

    /// R10 / F-3: the replacement's ABORT arm — the failed upload (or
    /// assembly, or drain) never displaces the live generation: the
    /// held-out old scene restores, and the failed generation's
    /// number BURNS (the ledger's `abandon_upload`; the retry mints
    /// fresh, never reuses). The first attach's abort is the same
    /// call with nothing to restore.
    fn abort_replacement(
        &mut self,
        old_scene: Option<(vulkan::corner::CornerResources, crate::SceneGeneration)>,
        generation: crate::SceneGeneration,
    ) {
        if let Some((old, old_generation)) = old_scene {
            self.ctx.restore_live_scene(old, old_generation);
        }
        // The failed number burns; best-effort by construction (the
        // generation is Uploading — the only arm the ledger refuses
        // is a structural double-abandon, defended against).
        let _ = self.scene_ledger.abandon_upload(generation);
    }

    /// R10 / F-3: the terminal-loss arm's held-out old scene — the
    /// device is dead (the lifecycle latch refuses every later entry;
    /// the teardown destroys on the loss-abandon semantics), so the
    /// held-out resources release under those same semantics instead
    /// of leaking in the local, and the failed generation burns.
    fn retire_on_terminal_loss(
        &mut self,
        old_scene: Option<(vulkan::corner::CornerResources, crate::SceneGeneration)>,
        generation: crate::SceneGeneration,
    ) {
        if let Some((old, _)) = old_scene {
            // SAFETY: the loss-abandon semantics (the spec's supported
            // teardown path after ERROR_DEVICE_LOST — the same proof
            // the teardown's own destroys carry).
            old.destroy(&self.ctx);
        }
        let _ = self.scene_ledger.abandon_upload(generation);
    }

    /// R10 / F-3: waits the RETIRING generation's LAST REFERENCING
    /// FENCES — the frame slots whose last submitted frame drew that
    /// generation (the per-slot scene stamps) — through the growth
    /// window's bounded, classified drain (a stuck fence surfaces as
    /// the typed stuck-fence refusal; a loss as the typed loss; no
    /// device-wide idle). A generation no slot stamped (the
    /// attach-only scene) waits nothing.
    fn wait_scene_reference_fences(
        &mut self,
        generation: crate::SceneGeneration,
    ) -> Result<(), RendererError> {
        let slots: Vec<usize> = (0..crate::config::FRAMES_IN_FLIGHT as usize)
            .filter(|&slot| self.frames.scene_stamps[slot] == Some(generation))
            .collect();
        if slots.is_empty() {
            return Ok(());
        }
        let mut window = vulkan::pipelines::GrowthWindow::new(&self.frames.in_flight);
        window.drain(&self.ctx, &slots)
    }

    /// The currently attached scene's handle, if any (the
    /// material-count bound and the attach proof — see
    /// [`SceneHandle`]).
    pub fn scene(&self) -> Option<SceneHandle> {
        self.scene.map(|scene| scene.handle)
    }

    /// §3.1 (IDEA-BOARD): attaches the UNLIT vertex-colored static
    /// range — the scene contract's unlit-material kind, drawn
    /// through the region pipeline (the same shader, depth
    /// attachment, and camera push-constant as the dynamic world
    /// layer) from an upload-once, DEVICE-LOCAL buffer retained
    /// through swapchain and pipeline replacement. ADMISSION
    /// CONSUMED, never bypassed: [`RegionStatics::admit`] validates
    /// the range WHOLE, device-free, FIRST — the same
    /// capture-refusal discipline every other kind carries — so a
    /// refusal (an empty range, a nonfinite component, a ragged
    /// triangle tail) builds nothing and leaves the renderer (and a
    /// live range) exactly as it was.
    ///
    /// UPLOAD-ONCE, THE MEASURED PRIZE: the admitted bytes copy to
    /// the device exactly here (13,104 at the E8 encounter's
    /// authored scale, 3,456 for the M2 reference room) and NEVER
    /// again — the statics leave the per-frame world-layer copy
    /// (`render_layers`'s mapped-buffer write) entirely, while the
    /// dynamic layers keep today's path unchanged.
    ///
    /// ONE RANGE PER RENDERER, REPLACABLE: a later attach REPLACES a
    /// live range — the in-flight frame slots drain first (the
    /// growth window's own bounded, classified fence wait; the
    /// range's readers are exactly the submitted layers-path frames),
    /// then the new pair installs and the old releases (the
    /// retirement/admission lifecycle the scene contract's own
    /// generations model; eviction never happens any other way short
    /// of the renderer's teardown). The install is atomic against
    /// the old range: a failed upload leaves it live.
    ///
    /// The resident draw LEADS the dynamic world layer (the
    /// statics-first order; every segment of an authored range is
    /// triangle-aligned opaque depth-tested geometry, so the frame's
    /// resolved image is order-independent within the pass — the
    /// pixel-identity bar's CPU argument, confirmed by the encounter
    /// framebuffer regression and the rig's fixed-camera compare).
    pub fn attach_region_statics(
        &mut self,
        statics: RegionStatics,
    ) -> Result<RegionStaticsHandle, RendererError> {
        // CA-13 (F13/A14): the lifecycle entry gate — attach is a
        // device-touching entry; a latched loss or a poison refuses
        // without touching the dead device.
        if let Some(refusal) = self.lifecycle.refusal() {
            return Err(refusal);
        }
        // The typed admission FIRST, device-free — a refusal builds
        // nothing (a live range stays untouched).
        let admitted = statics.admit()?;
        // The REPLACEMENT drain: every submitted layers-path frame
        // since the attach drew the live range, so its retirement
        // waits every in-flight slot's fence — the growth window's
        // bounded, classified wait (a stuck fence surfaces typed; a
        // loss latches through the observe below).
        if self.ctx.region_statics.is_some() {
            let mut window = vulkan::pipelines::GrowthWindow::new(&self.frames.in_flight);
            if let Err(error) = window.drain_all(&self.ctx) {
                self.lifecycle.observe(&error);
                return Err(error);
            }
        }
        if let Err(error) = self.ctx.attach_region_statics(&admitted) {
            // A failed install left the live range exactly as it was
            // (the context helper's atomicity) — the loss-shaped
            // failures latch.
            self.lifecycle.observe(&error);
            return Err(error);
        }
        Ok(RegionStaticsHandle {
            vertex_count: admitted.vertex_count(),
        })
    }

    /// §3.1: the live resident static range's handle, if any (the
    /// attach proof — the frame builders' single-range idempotence
    /// check: an attached range is not re-attached per frame).
    pub fn region_statics(&self) -> Option<RegionStaticsHandle> {
        self.ctx
            .region_statics
            .as_ref()
            .map(|statics| RegionStaticsHandle {
                vertex_count: statics.vertex_count,
            })
    }

    /// Renders one frame from a typed, scene-independent submission
    /// (the P4 D1 contract's entry point — since S6 THE production
    /// entry point for scene-backed frames). The submission is
    /// validated WHOLE before any frame state is touched — a refusal
    /// renders nothing and leaves every capture request intact —
    /// then mapped onto the frame flow's inputs through
    /// `crate::submission`'s adapter, which produces the same
    /// parameter set the former per-feature entry points constructed
    /// inline (that equivalence was pinned at the type level by the
    /// submission module's unit test and on-device by the S1 gate's
    /// byte-equality; both pins survive the entries' S6 deletion —
    /// the expectations are hand-built in the tests).
    ///
    /// `scene: None` is the [`Self::render_layers`] shape (dynamic
    /// layers only); `scene: Some(_)` is the scene-backed family's —
    /// the light, the optional shadows/population, and the per-frame
    /// sky/post/wet state (the former sticky setters' fields, per
    /// frame since S3; the stickies themselves are deleted at S6 —
    /// the submission is the one declaration of the frame's passes).
    /// The debug overlay builds exactly like `render_layers`'s path
    /// (the F-05 retained rebuild) whenever `layers.debug_text` is
    /// set. The proxy submission mode and the TEST-ONLY ripple debug
    /// lane stay renderer-level settings, read per frame.
    pub fn submit_frame(
        &mut self,
        submission: FrameSubmission<'_>,
    ) -> Result<FrameResult, RendererError> {
        // CA-13 (F13/A14): the device-loss entry gate — a latched
        // loss refuses without touching the dead device (repeated
        // submissions on a lost device are prevented, not retried).
        if let Some(refusal) = self.lifecycle.refusal() {
            return Err(refusal);
        }
        // Scene/attach coherence (the design's §3.3 order step 1):
        // a SceneFrame requires an ATTACHED scene — attach_scene is
        // the only way to bring one (the Corner preference's
        // construction adapter is deleted). The layers-only shape
        // (`scene: None`) needs none. The attached table's length
        // rides down to the adapter for the population validation
        // (0 on the layers-only shape — unread there).
        let material_table = match (&submission.scene, self.scene) {
            (None, _) => 0,
            (Some(_), Some(scene)) => scene.handle.material_count,
            (Some(_), None) => {
                return Err(RendererError::Vulkan(
                    "submit_frame with a scene requires an attached scene \
                     (attach the SceneDescription first)"
                        .into(),
                ));
            }
        };
        // The skinned and shadowed-proxy families still have fixed
        // descriptor tables. Refuse before preparing or indexing them.
        if material_table as usize != crate::scene_description::PASS_FAMILY_MATERIAL_COUNT
            && submission
                .scene
                .is_some_and(|s| s.population.is_some() || s.population_snapshot.is_some())
        {
            return Err(RendererError::Vulkan(
                "proxy populations require the three-material pass family".into(),
            ));
        }
        // The F-05 overlay-vertex rebuild (render_layers' own
        // discipline, verbatim): the glyph vertices are built into
        // the retained buffer — the capacity from the first frames is
        // reused every frame (no per-frame allocation or growth; the
        // vertex content is identical); no debug text clears it.
        if self.overlay_enabled {
            if let Some(text) = submission.layers.debug_text {
                self.atlas_text.build_overlay_vertices_into(
                    &mut self.overlay_vertices,
                    text,
                    submission.output.window_size,
                    self.overlay_color,
                );
            } else {
                self.overlay_vertices.clear();
            }
        } else {
            self.overlay_vertices.clear();
        }
        // Validate + repack + build the input set (the adapter —
        // device-free, whole-submission validation before the frame
        // flow). The frame policy is collected BEFORE the adapter
        // runs (it reads `self.config` while the adapter's output
        // holds the repack buffers' borrows — disjoint fields, but
        // collected once up front either way: it is `Copy`
        // construction-time config, never state).
        let policy = SubmissionPolicy {
            proxy_draw_mode: self.proxy_draw_mode,
            ripple_debug: self.ripple_debug,
            // CA-12 (F12): the CONSTRUCTION-VALIDATED budgets — the
            // same `u32` numbers the device carve clamps against
            // (widened losslessly to the public repack's `usize`
            // boundary), so the CPU typed refusal and the carve
            // ceiling are one number.
            instance_capacity: self.arena_budgets.instance as usize,
            pose_capacity: self.arena_budgets.pose as usize,
        };
        let frame_policy = self.frame_policy();
        let inputs = adapt_frame(
            policy,
            &submission,
            material_table,
            &self.overlay_vertices,
            &mut self.instance_bytes,
            &mut self.pose_bytes,
            &mut self.population_generations,
            &self.population_store,
        )?;
        // T05 (strict audit IV) — THE STAMP INVALIDATION AT
        // SUBMISSION TIME: the adapter's regeneration report says
        // the retained population bytes CHANGED this frame (an
        // identity change, a count change, a bump, or the
        // always-dirty generation-0 shape). No frame-slot stamp may
        // keep vouching for bytes that were just regenerated — the
        // colliding-generation hazard is exactly a second source
        // re-admitting at the SAME nonzero number some slot's stamp
        // already records, which the bare-generation gate would
        // treat as a skip. Invalidating HERE (before the frame flow,
        // where a deferred or failed frame never reaches the upload
        // site) means the new source's next submission re-admits
        // through the CPU gate and rewrites every slot once — the
        // safe direction; a stable between-tick frame reports no
        // regeneration and keeps its skips (the R2 win, and a bump
        // already rewrote every slot once under the bare rule, so
        // single-source write counts do not move).
        if inputs.population_repacked.instance {
            self.frames.population_stamps.clear_instance();
        }
        if inputs.population_repacked.pose {
            self.frames.population_stamps.clear_pose();
        }
        // The frame flow — the validated input set as ONE bundle
        // (A04, design §3.4): the same parameter set the former
        // entries handed `vulkan::render_frame` through fifteen
        // positional parameters, with the frame plan derived once
        // at the bundle's construction.
        let frame = InternalFrame::new(inputs);
        let outcome = match vulkan::render_frame(
            &mut self.ctx,
            &mut self.swapchain,
            &mut self.pipes,
            &mut self.frames,
            frame_policy,
            &frame,
        ) {
            Ok(outcome) => outcome,
            // CA-13 (F13/A14) + T06: the error passes the lifecycle
            // on its way out — a device loss latches for every later
            // entry, and a terminal slot failure or a §4.3 stuck
            // fence POISONS it (every later device-touching entry
            // refused with the typed reason).
            Err(error) => {
                self.lifecycle.note_recreate(self.frames.needs_recreate);
                self.lifecycle.observe(&error);
                return Err(error);
            }
        };
        // T06 §4.1: the deferred-recreation intent mirrored into the
        // lifecycle (internal-only, NOT an error state — the next
        // proceeding frame's recreation block consumes it).
        self.lifecycle.note_recreate(self.frames.needs_recreate);
        Ok(self.finish_frame(outcome))
    }

    /// Sets the proxy submission mode (the equivalence gate's axis —
    /// see [`ProxyDrawMode`]; the default is the production
    /// `Instanced` mode).
    pub fn set_proxy_draw_mode(&mut self, mode: ProxyDrawMode) {
        self.proxy_draw_mode = mode;
    }

    /// R7 — retains a fully validated immutable copy of `population`
    /// as a renderer-owned snapshot and returns its GENERATIONAL
    /// handle (submit it through
    /// [`FrameSubmission::scene`]'s `population_snapshot` field).
    /// The counts reject against the renderer's CONFIGURED
    /// capacities ahead of any packing; every element validates and
    /// both halves pack ONCE (the borrowed-input path's own repack
    /// discipline, one implementation); the material indices stay
    /// per-submit facts (validated against the attached scene's
    /// table at submission, like the borrowed path — the attached
    /// table can change). A stable snapshot then submits with ZERO
    /// per-frame population work (the R7 headline).
    pub fn retain_population(
        &mut self,
        population: &ProxyPopulation<'_>,
    ) -> Result<crate::population_snapshot::PopulationHandle, RendererError> {
        self.population_store.retain(
            population,
            self.arena_budgets.instance as usize,
            self.arena_budgets.pose as usize,
        )
    }

    /// R7 — the bounded update API: validates the changed elements
    /// and the affected pose references IMMEDIATELY (the whole batch
    /// before anything mints — an unsuccessful update establishes
    /// nothing), applies, mints ONE content revision, and records
    /// the dirty spans (lagging frame slots receive exactly those
    /// bytes; layout changes and dense edits take the full-copy
    /// fallback). See
    /// [`crate::population_snapshot::PopulationUpdate`].
    pub fn update_population(
        &mut self,
        handle: crate::population_snapshot::PopulationHandle,
        update: crate::population_snapshot::PopulationUpdate<'_>,
    ) -> Result<crate::population_snapshot::PopulationWork, RendererError> {
        self.population_store.update(handle, update)
    }

    /// R7 — drops a retained snapshot (the store slot recycles at a
    /// NEW generation — the stale handle refuses on every later
    /// use). In-flight slots holding this snapshot's bytes are
    /// repaired by the next source's full copy.
    pub fn release_population(
        &mut self,
        handle: crate::population_snapshot::PopulationHandle,
    ) -> Result<(), RendererError> {
        self.population_store.release(handle)
    }

    /// The current proxy submission mode.
    pub fn proxy_draw_mode(&self) -> ProxyDrawMode {
        self.proxy_draw_mode
    }

    /// Sets the TEST-ONLY ripple debug mode for subsequent wet
    /// frames (finding 15b's separation fixtures — see
    /// [`RippleDebugMode`]). The mode rides the packed ripple
    /// uniform's `rows[1]`.y spare lane; it NEVER appears in a
    /// production frame (the default is [`RippleDebugMode::Off`],
    /// the shipped path). The one retained renderer-level policy
    /// the submission adapter reads per frame (with the proxy
    /// mode): applies at the next wet submission's packing.
    pub fn set_ripple_debug_mode(&mut self, mode: RippleDebugMode) {
        self.ripple_debug = mode;
    }

    /// R3 (review-audit): sets the EXPLICIT capture-surface mode —
    /// the swapchain's `clipped` flag. The default
    /// [`CaptureSurfacePreference::Clipped`](crate::CaptureSurfacePreference::Clipped) is today's presentation
    /// byte-for-byte (the presentation engine MAY discard obscured
    /// pixels; a capture of a partly occluded window may read
    /// undefined texels). [`CaptureSurfacePreference::Unclipped`](crate::CaptureSurfacePreference::Unclipped) is
    /// the deterministic full-frame capture form: the renderer's
    /// passes are full-frame (it writes every pixel every frame —
    /// exactly the unclipped contract's obligation on the
    /// application), so captures read defined texels even while the
    /// window is partly occluded.
    ///
    /// The flag is swapchain-CREATE-time state, so a CHANGE takes
    /// effect through ONE probe-gated swapchain recreation at the
    /// next frame's preparation (this latches the recreation intent;
    /// the frame flow's probe defers while the drawable is
    /// unavailable, and the recreation itself runs the device-idle
    /// discipline — never inline here). A no-op when the preference
    /// is already live.
    pub fn set_capture_surface(&mut self, preference: crate::CaptureSurfacePreference) {
        if self.capture_surface != preference {
            self.capture_surface = preference;
            self.frames.needs_recreate = true;
        }
    }

    /// The live capture-surface mode (see [`Self::set_capture_surface`]).
    pub fn capture_surface(&self) -> crate::CaptureSurfacePreference {
        self.capture_surface
    }

    /// Requests the NEXT shadowed frame's shadow-map readback (the
    /// 6-F known-answer path — the depth-only pass's map, one f32
    /// per texel, row-major). Single-flight like the color capture.
    /// Ensures the shadow state if no shadowed frame has run yet
    /// (the lazy discipline's request-side completion — the request
    /// precedes the frame it wants recorded). A plain frame does NOT
    /// consume the request — it survives until the next SHADOWED
    /// frame runs the depth pass.
    pub fn request_shadow_map_capture(&mut self) -> Result<(), RendererError> {
        // CA-13 (F13/A14): the device-loss entry gate — the shadow
        // state's lazy ensure is device work.
        if let Some(refusal) = self.lifecycle.refusal() {
            return Err(refusal);
        }
        if self.pipes.shadows.is_none() {
            if self.scene.is_none() {
                return Err(RendererError::Vulkan(
                    "shadow capture requires an attached scene \
                     (attach the SceneDescription first)"
                        .into(),
                ));
            }
            if let Err(error) = self.pipes.ensure_shadow_resources(&self.ctx) {
                self.lifecycle.observe(&error);
                return Err(error);
            }
        }
        vulkan::request_shadow_readback(&mut self.frames)
    }

    /// Takes the completed shadow-map readback, if one is ready (the
    /// recording slot's fence is waited — the color capture's take
    /// discipline). The depths are the UNBIASED light-space depths
    /// the depth-only pass rasterized. Propagates fence-wait errors
    /// (timeout/device lost) so the caller may retry; returns
    /// `CaptureDropped` if the shadow state was replaced after the
    /// readback recorded (the recording buffer was destroyed with it).
    pub fn take_shadow_map_capture(&mut self) -> Result<Option<ShadowMapReadback>, RendererError> {
        // CA-13 (F13/A14): the device-loss entry gate — the readback
        // fence wait is device work.
        if let Some(refusal) = self.lifecycle.refusal() {
            return Err(refusal);
        }
        let depths =
            match vulkan::take_shadow_readback(&self.ctx, &mut self.pipes, &mut self.frames) {
                Ok(depths) => depths,
                Err(error) => {
                    self.lifecycle.observe(&error);
                    return Err(error);
                }
            };
        Ok(depths.map(|depths| ShadowMapReadback {
            extent: crate::shadows::SHADOW_MAP_EXTENT,
            depths,
        }))
    }

    /// The frame flow's construction-time policy (P4 D2 §3.4, stage
    /// A04): the `RenderConfig` values `vulkan::render_frame` reads
    /// per call, collected as one `Copy` value. The four owning
    /// states stay separate `&mut` parameters (the design's §5.2
    /// rule); this carries ONLY configuration.
    fn frame_policy(&self) -> vulkan::FramePolicy {
        vulkan::FramePolicy {
            present_preference: self.config.present_mode,
            replace_pipelines: self.config.replace_pipelines,
            demo_scene: self.config.demo_scene,
            // CA-12 (F12): the CONSTRUCTION-VALIDATED budgets — the
            // `u32` domain the carves and the repack share (the
            // pre-fix `usize` fields re-narrowed at the carve sites,
            // the audit's two-domains defect).
            instance_capacity: self.arena_budgets.instance,
            pose_capacity: self.arena_budgets.pose,
            region_capacity: self.arena_budgets.region,
            // R3: the LIVE capture-surface mode — every recreation
            // resolves the clipped flag through this value.
            capture_surface: self.capture_surface,
        }
    }

    fn finish_frame(&mut self, outcome: vulkan::FrameOutcome) -> FrameResult {
        // F-03 Step 1: accumulate the frame's capacity decisions —
        // cumulative omitted vertices, peak supplied, and the per-slot
        // capacities (region stays 0 until its lazy buffer allocates).
        // Deferred/minimized frames carry all-zero decisions, so they
        // contribute nothing. Nonzero truncation is REPORTED in the run
        // summary, never fatal.
        self.stats.region_truncated_vertices += u64::from(outcome.region.truncated);
        self.stats.region_supplied_peak_vertices = self
            .stats
            .region_supplied_peak_vertices
            .max(outcome.region.supplied);
        self.stats.region_capacity_vertices = self
            .stats
            .region_capacity_vertices
            .max(outcome.region.capacity);
        self.stats.overlay_truncated_vertices += u64::from(outcome.overlay.truncated);
        self.stats.overlay_supplied_peak_vertices = self
            .stats
            .overlay_supplied_peak_vertices
            .max(outcome.overlay.supplied);
        self.stats.overlay_capacity_vertices = self
            .stats
            .overlay_capacity_vertices
            .max(outcome.overlay.capacity);
        // P5 §1.3 (A11/R1): the arena facts, the same accumulate
        // discipline (capacities are maxima — the carves only grow;
        // peaks are maxima; growth events accumulate). Deferred and
        // unpopulated frames carry zeros, contributing nothing.
        self.stats.instance_capacity = self.stats.instance_capacity.max(outcome.instance_capacity);
        self.stats.instance_peak_used =
            self.stats.instance_peak_used.max(outcome.instance_supplied);
        self.stats.pose_capacity = self.stats.pose_capacity.max(outcome.pose_capacity);
        self.stats.pose_peak_used = self.stats.pose_peak_used.max(outcome.pose_supplied);
        self.stats.arena_growth_events += u64::from(outcome.arena_growth_events);
        // P5 §3.3 (A18/R2): the protocol's observable saving —
        // gated-out mapped writes accumulate like the growth events
        // (deferred and unpopulated frames carry zeros).
        self.stats.population_writes_skipped += u64::from(outcome.population_writes_skipped);
        if outcome.presented {
            self.stats.frames_presented += 1;
        }
        if outcome.recreated {
            self.stats.swapchain_recreations += 1;
            self.stats.extent = (self.swapchain.extent.width, self.swapchain.extent.height);
            self.stats.swapchain_images = self.swapchain.image_count;
        }
        if let Some(duration) = outcome
            .gpu_render_ms
            .and_then(|ms| Duration::try_from_secs_f64(ms / 1000.0).ok())
        {
            self.stats.gpu_timing.record(duration);
        }
        // The validation drain is gated (perf batch 3, corrected per
        // the review's P2): an inactive validation layer takes no
        // per-frame mutex round-trip — EXCEPT while environment
        // diagnostics (loader limitations recorded through the queue)
        // are pending, which a cheap atomic check catches; the hint
        // clears after that drain, so the ordinary inactive frame
        // stays round-trip-free without ever suppressing the
        // environment warnings.
        if self.stats.validation_active || environment_pending() {
            for (class, message) in drain_validation_messages() {
                match class {
                    2 => {
                        self.stats.validation_errors += 1;
                        self.push_validation_message(message);
                    }
                    1 => {
                        self.stats.validation_warnings += 1;
                        self.push_validation_message(message);
                    }
                    _ => {}
                }
            }
        }
        FrameResult {
            presented: outcome.presented,
            recreated: outcome.recreated,
            suboptimal: outcome.suboptimal,
            deferred: outcome.deferred,
            present_out_of_date: outcome.present_out_of_date,
            gpu_render_ms: outcome.gpu_render_ms,
            geometry: GeometryStats {
                scene_drawn: outcome.region.drawn,
                foreground_drawn: outcome.foreground_drawn,
                overlay_drawn: outcome.overlay.drawn,
                scene_omitted: outcome.region.truncated,
                overlay_omitted: outcome.overlay.truncated,
                dynamic_draw_calls: u32::from(outcome.region.drawn > outcome.foreground_drawn)
                    + u32::from(outcome.foreground_drawn > 0)
                    + u32::from(outcome.overlay.drawn > 0),
                proxy_draw_calls: outcome.proxy_draw_calls,
                indirect_draws_issued: outcome.indirect_draws_issued,
                recorded_camera_static_draws: outcome.recorded_camera_static_draws,
                recorded_mirror_static_draws: outcome.recorded_mirror_static_draws,
                recorded_shadow_static_draws: outcome.recorded_shadow_static_draws,
                recorded_shadow_world_draws: outcome.recorded_shadow_world_draws,
                recorded_post_draws: outcome.recorded_post_draws,
                recorded_overlay_draws: outcome.recorded_overlay_draws,
                uploaded_bytes: u64::from(outcome.region.drawn) * size_of::<SceneVertex>() as u64
                    + u64::from(outcome.overlay.drawn) * size_of::<OverlayVertex>() as u64,
            },
        }
    }

    /// Reads cumulative allocation counters on demand.
    pub fn allocations(&self) -> AllocationStats {
        self.ctx.allocations()
    }

    /// Arms a one-shot target-construction fault (the corrective
    /// finding 3+8 verification knob): the ordinal-th matching
    /// fallible step in the named builder returns
    /// [`RendererError::InjectedFault`]. The ordinal is 1-based and
    /// decrements per MATCHING check (across all target builders of
    /// the same site). The plan is consumed only when the ordinal
    /// reaches 0. Diagnostic-only, test-only: never produced by real
    /// device calls. The `&mut self` is intentional: the one-shot
    /// intent is encoded in the type (a caller must mutably borrow to
    /// arm it).
    pub fn inject_target_fault(
        &mut self,
        site: TargetFaultSite,
        stage: TargetFaultStage,
        ordinal: u32,
    ) {
        self.ctx.set_target_fault(site, stage, ordinal);
    }

    /// Arms a one-shot LIFECYCLE fault (the CA-01/CA-10/CA-11
    /// verification knobs — the target-fault seam's own discipline
    /// on the lifecycle site enum): the ordinal-th matching
    /// fallible step named by [`site`](crate::LifecycleFaultSite)
    /// returns [`RendererError::InjectedFault`] instead of its real
    /// device call — a scene-attach creation step, a post-acquire
    /// frame boundary, or an arena growth's idle window. The
    /// ordinal is 1-based and decrements per MATCHING check across
    /// the renderer's lifetime; the plan is consumed when the
    /// ordinal reaches 0. Diagnostic-only, test-only: never
    /// produced by real device calls. The `&mut self` is
    /// intentional (the one-shot intent encoded in the type, the
    /// target seam's own rule).
    pub fn inject_lifecycle_fault(&mut self, site: crate::LifecycleFaultSite, ordinal: u32) {
        self.ctx.set_lifecycle_fault(site, ordinal);
    }

    /// Arms a one-shot acquire-out-of-date injection (finding 6's
    /// verification knob — the driver-forced
    /// `VK_ERROR_OUT_OF_DATE_KHR` acquire path, unreachable from the
    /// test API otherwise). Diagnostic-only, test-only: the plan is
    /// consumed at the first acquire site of the next frame so the
    /// retry acquire inside the out-of-date arm is structurally
    /// real. The `&mut self` is intentional: the one-shot intent is
    /// encoded in the type (a caller must mutably borrow to arm it).
    pub fn inject_acquire_out_of_date(&mut self) {
        self.ctx.set_acquire_out_of_date();
    }

    /// Arms a one-shot DEVICE-LOSS injection (CA-13's verification
    /// knob — F13/A14): the next frame's FIRST acquire site returns
    /// `VK_ERROR_DEVICE_LOST` instead of the real call, so the typed
    /// classification ([`RendererError::DeviceLost`], the operation
    /// context riding the variant) and the entry-gate latch are
    /// exercisable on a live device — real device removal stays a
    /// separate validation question (the audit's own boundary).
    /// Diagnostic-only, test-only: never produced by a real device
    /// call. The `&mut self` is intentional (the one-shot intent
    /// encoded in the type — the seam's own rule).
    pub fn inject_device_loss(&mut self) {
        self.ctx.set_acquire_device_lost();
    }

    pub fn stats(&self) -> &RenderStats {
        &self.stats
    }

    pub fn set_overlay_enabled(&mut self, enabled: bool) {
        self.overlay_enabled = enabled;
    }

    pub fn overlay_enabled(&self) -> bool {
        self.overlay_enabled
    }

    /// Requests that the NEXT rendered frame be copied back to the
    /// host (the bounded frame-capture readback). ONE capture
    /// outstanding at a time: refused with a typed error while an
    /// earlier request is pending or ready-but-unconsumed (the
    /// single-flight lifecycle policy — a second copy could otherwise
    /// overwrite the earlier readback's destination). A capture
    /// REFUSAL never poisons frame synchronization: the frame renders
    /// normally and a later request can try again.
    pub fn request_frame_capture(&mut self) -> Result<(), RendererError> {
        // CA-13 (F13/A14): the device-loss entry gate — a capture on
        // a latched-dead renderer can never complete; refuse without
        // touching the device.
        if let Some(refusal) = self.lifecycle.refusal() {
            return Err(refusal);
        }
        vulkan::request_capture(&mut self.frames)
    }

    /// Takes the completed frame capture, if one is ready: waits the
    /// recording frame's submission fence and returns the presented
    /// image's texels (top row first, the swapchain's channel order).
    /// `Ok(None)` when no capture completed. Read promptly — a later
    /// capture overwrites the shared destination buffer.
    pub fn take_frame_capture(&mut self) -> Result<Option<CapturedFrame>, RendererError> {
        // CA-13 (F13/A14): the device-loss entry gate — the fence
        // wait is device work on a dead device.
        if let Some(refusal) = self.lifecycle.refusal() {
            return Err(refusal);
        }
        match vulkan::take_capture(&self.ctx, &mut self.frames) {
            Ok(capture) => Ok(capture),
            Err(error) => {
                self.lifecycle.observe(&error);
                Err(error)
            }
        }
    }

    /// The most recent capture refusal or drop, if any (`None` in the
    /// ordinary path) — observable for diagnosis. A refused or
    /// dropped capture is never a frame error: the frame rendered
    /// normally regardless.
    pub fn last_capture_refusal(&self) -> Option<&RendererError> {
        vulkan::last_capture_refusal(&self.frames)
    }

    /// T03 (strict audit IV, §3.4): the rollback's recorded
    /// release-idle failure, if any — the TYPED diagnostic left when
    /// the attach-rollback's fallback could not PROVE the device
    /// idle before releasing the staged resources (the rollback is
    /// infallible by contract: the ORIGINAL error propagated; this
    /// record is the residual risk made observable, the
    /// `last_capture_refusal`-style surface the design named).
    /// `None` in the ordinary rollback (the drain or the idle
    /// proved the device idle).
    pub fn last_release_idle_failure(&self) -> Option<&RendererError> {
        self.ctx.release_idle_failure()
    }

    fn push_validation_message(&mut self, message: String) {
        self.stats.recent_validation.push(message);
        let len = self.stats.recent_validation.len();
        if len > 16 {
            self.stats.recent_validation.drain(0..len - 16);
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // T06 §4.2 — observe-on-every-exit, DISPOSALS INCLUDED: the
        // pre-teardown idle's result is no longer discarded
        // (`.ok()`): the lifecycle enters `Destroying` and a loss
        // observed at the idle is recorded through the same
        // classification (nothing further is refused — drop must
        // complete — and the destroy sequence below proceeds on the
        // loss-abandon semantics: after `ERROR_DEVICE_LOST` the
        // `vkDestroy*`/`vkFree*` calls remain the spec's supported
        // teardown path).
        self.lifecycle.begin_destroy();
        if let Err(error) = vulkan::device_idle(&self.ctx) {
            self.lifecycle.observe(&error);
        }
        self.frames.destroy(&self.ctx);
        // Framebuffers before the render pass they reference.
        self.swapchain.destroy(&self.ctx);
        self.pipes.destroy(&self.ctx);
        self.ctx.destroy();
    }
}

/// The ripple field's uniform packing (the pure core behind the
/// submission adapter's wet path — device-free, the unit test's
/// target; the former `set_ripple_field` sticky was this function's
/// one-line delegation, and the per-frame `WetFrame` packs it on
/// every wet submission now). Fixed order, one pass, zero
/// allocation: rows[0] =
/// (active count — exact for ≤ 32, the pool's bound, policy speed,
/// policy width, [`RIPPLE_UV_GAIN`]); rows[1] =
/// ([`RIPPLE_ROUGHEN_GAIN`], the [`RippleDebugMode`] uniform lane,
/// 0, 0); rows[2] = the A19 field-extent bound
/// `(center_x, center_z, radius, 0)` — the conservative bounding
/// circle over the LIVE prefix, [`crate::planar::ripple_field_bound`]'s
/// one shared implementation (the shader's early-out gate; the
/// empty prefix packs zeros, moot under the count gate);
/// rows[3 + i] = (center_x, center_z, age, amplitude *
/// (1.0 - age / lifetime) — the fade at read time, the core's
/// pinned order). `None` packs the EMPTY uniform (all zeros — the
/// shader's identity no-op, the rainless wet path's byte-identity;
/// the debug lane reads 0 there too, but the count gate makes the
/// question moot).
///
/// THE (b) TAIL — CPU-SIDE RECEIVER-RECT RING CULLING — DEFERRED,
/// NOT FOLDED (the design §5.3(3)'s optional-tail provision): the
/// cull's plumbing is not cheap where it matters — the packer↔
/// oracle↔shader term-for-term mirror would ALL need the receiver
/// rect (the oracle's gate-side row builders construct rows
/// independently of this packer, so the mirror contract widens
/// with every consumer), and the cull drops NOTHING on every
/// shipped workload: the corner and garage receivers are the full
/// ~80 m ground plate, and every demo, gate, and census ring lands
/// on it. TRIGGER to fold it: a scene whose receiver is a strict
/// subset of the ripple spawn area (the small-puddle shape) — then
/// [`crate::scene_description::GroundRoles`]'s receiver range
/// becomes the world rect at attach (pure description data), one
/// more packer parameter, with the oracle/helper mirrors moved in
/// the same versioned change.
pub(crate) fn pack_ripple_field(
    field: Option<&engine_core::ripple::RippleField>,
    debug: RippleDebugMode,
) -> vulkan::reflection_draw::RippleUniformData {
    let Some(field) = field else {
        return vulkan::reflection_draw::RippleUniformData::empty();
    };
    let policy = field.policy();
    let mut rows = [[0.0f32; 4]; vulkan::reflection_draw::RIPPLE_UNIFORM_ROWS];
    rows[0] = [
        field.active_count() as f32,
        policy.speed,
        policy.width,
        RIPPLE_UV_GAIN,
    ];
    rows[1] = [RIPPLE_ROUGHEN_GAIN, debug.uniform_lane(), 0.0, 0.0];
    // The A19 bound row (the versioned rows[2] claim): the
    // conservative circle over the LIVE prefix only — the shader's
    // loop reads rings[0..count], so the bound covers exactly the
    // rings the loop visits (dead pool slots never widen it).
    let live = &field.rings()[..field.active_count()];
    let (bound_center, bound_radius) =
        crate::planar::ripple_field_bound(live, policy.speed, policy.width);
    rows[2] = [bound_center[0], bound_center[1], bound_radius, 0.0];
    for (i, ring) in field.rings().iter().enumerate() {
        rows[3 + i] = [
            ring.center[0],
            ring.center[1],
            ring.age,
            ring.amplitude * (1.0 - ring.age / policy.lifetime),
        ];
    }
    vulkan::reflection_draw::RippleUniformData { rows }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T03 (strict audit IV, §3.1's contract — the transaction's
    /// outcome state machine, the PURE half): the table mapping a
    /// drain failure at the commit point to its outcome. A device
    /// loss is (c) — the lifecycle latch (every later entry refused;
    /// the staged resources stay for the device-loss teardown).
    /// EVERYTHING else is (b) — the quarantine (the staged resources
    /// retained under their ticket, the budget freed, the handle
    /// never published, retry supported): the typed staging-timeout
    /// string, an ordinary Vulkan error, and the injected
    /// StagingDrainTimeout fault the rig witness drives all take the
    /// same arm. The success arm (a) is the absence of an error —
    /// the publish path.
    #[test]
    fn the_attach_drain_failure_outcome_table() {
        // (c): the loss class.
        assert!(matches!(
            classify_attach_drain_failure(&RendererError::DeviceLost {
                operation: "staging drain".into()
            }),
            AttachDrainOutcome::TerminalLoss
        ));
        // (b): the stuck-fence drain timeout (the typed
        // staging-timeout shape — a Vulkan string carrying the
        // bound-bytes context).
        assert!(matches!(
            classify_attach_drain_failure(&RendererError::Vulkan(
                "staging drain: fence wait timed out after 2000000000 ns".into()
            )),
            AttachDrainOutcome::QuarantineAndRetry
        ));
        // (b): an ordinary Vulkan drain error.
        assert!(matches!(
            classify_attach_drain_failure(&RendererError::Vulkan(
                "staging drain: ERROR_OUT_OF_DEVICE_MEMORY".into()
            )),
            AttachDrainOutcome::QuarantineAndRetry
        ));
        // (b): the injected drivable timeout (the rig witness's
        // knob — a healthy device, the retry reconciles).
        assert!(matches!(
            classify_attach_drain_failure(&RendererError::InjectedFault(
                "StagingDrainTimeout LifecycleFaultSite".into()
            )),
            AttachDrainOutcome::QuarantineAndRetry
        ));
        // (b): a stuck-fence classification surfacing at the drain
        // (the frame-slot class propagated through a nested path).
        assert!(matches!(
            classify_attach_drain_failure(&RendererError::StuckFence {
                site: "wait_slot_fence (the slot's previous submission)"
            }),
            AttachDrainOutcome::QuarantineAndRetry
        ));
    }

    /// The test-authored ripple policy (the demo's
    /// corner_weather::RIPPLE_POLICY numbers, verbatim): lifetime
    /// 2.5 s, expansion 0.8 m/s, band half-width 0.35 m, peak
    /// amplitude 1.0, one ring per landing drop.
    fn ripple_policy() -> engine_core::ripple::RipplePolicy {
        engine_core::ripple::RipplePolicy {
            lifetime: 2.5,
            speed: 0.8,
            width: 0.35,
            amplitude: 1.0,
            decimation: 1,
        }
    }

    /// THE PACKING KNOWN ANSWERS (the pure core behind the wet
    /// submission path — device-free; the per-frame `WetFrame`
    /// packing is this function's one-line call site, so the None
    /// branch below IS the `WetFrame { ripple: None }` branch): a
    /// RippleField driven
    /// by hand, every expected value written as the SAME f32
    /// expression the packing performs. The layout contract is the
    /// shader's (ground_reflect.wgsl's RippleField block,
    /// term-for-term): rows[0] = (count, speed, width,
    /// tangent-displacement gain), rows[1] = (roughen gain, the
    /// RippleDebugMode lane, 0, 0), rows[2 + i] = (center_x,
    /// center_z, age, faded amplitude). The debug-lane coverage
    /// (finding 15b's test-only separation knobs) pins each mode's
    /// lane value beside the default's 0.0.
    #[test]
    fn ripple_uniform_packing_known_answers() {
        let dt = 1.0f32 / 60.0f32;
        let mut field =
            engine_core::ripple::RippleField::new(ripple_policy()).expect("the policy validates");
        // One observed kill death at a known position, then one
        // tick: the ring's age is exactly `0.0 + dt`.
        assert_eq!(field.observe_death([-3.5, 1.7, 8.25]), None);
        let report = field
            .tick(dt)
            .expect("the fixture dt is finite and nonnegative");
        assert_eq!(report.active, 1);
        let packed = pack_ripple_field(Some(&field), RippleDebugMode::Off);
        assert_eq!(
            packed.rows[0],
            [1.0, 0.8, 0.35, RIPPLE_UV_GAIN],
            "rows[0]: the live count and the policy's speed/width over the uv gain"
        );
        assert_eq!(
            packed.rows[1],
            [RIPPLE_ROUGHEN_GAIN, 0.0, 0.0, 0.0],
            "rows[1]: the roughen gain over the DEFAULT (Off) debug lane 0.0 — the \
             shipped path every production frame packs"
        );
        // The test-only debug lane (finding 15b's separation
        // fixtures): each mode's lane value, the packing's own
        // mapping — the shader's params1.y reads exactly these.
        assert_eq!(
            pack_ripple_field(Some(&field), RippleDebugMode::BlendOnly).rows[1],
            [RIPPLE_ROUGHEN_GAIN, 1.0, 0.0, 0.0],
            "BlendOnly packs lane 1.0 (the UV term suppressed)"
        );
        assert_eq!(
            pack_ripple_field(Some(&field), RippleDebugMode::DisplacementOnly).rows[1],
            [RIPPLE_ROUGHEN_GAIN, 2.0, 0.0, 0.0],
            "DisplacementOnly packs lane 2.0 (the blend term suppressed)"
        );
        let age = 0.0f32 + dt;
        // THE A19 BOUND ROW (the versioned rows[2] claim): the single
        // live ring's own outer reach around its center (the bbox
        // center of one ring IS its center), padded by the ULP travel
        // budget — the same f32 expressions the packing performs.
        let bound_radius =
            (0.0f32 + 0.8f32 * age + 0.35f32) * crate::planar::RIPPLE_BOUND_ULP_TRAVEL;
        assert_eq!(
            packed.rows[2],
            [-3.5, 8.25, bound_radius, 0.0],
            "rows[2]: the field-extent bound — the live prefix's bbox center and \
             the padded conservative radius"
        );
        assert_eq!(
            packed.rows[3],
            [-3.5, 8.25, age, 1.0f32 * (1.0f32 - age / 2.5f32)],
            "rows[3]: the landing column, the accumulated age, the faded amplitude"
        );
        // The unused ring rows stay zero (the shader reads only
        // rings[0..count] — the tail is never observed, but the
        // packing's full-row initialization keeps it exact zeros).
        for row in &packed.rows[4..] {
            assert_eq!(*row, [0.0; 4], "the unused ring rows are zero");
        }

        // More deaths + ticks: the count row and the per-ring ages.
        // Ring 0 has aged 3 ticks; rings 1 and 2 (observed after
        // tick 1) have aged 2 — each age is its OWN f32
        // accumulation, replicated here in the tick order, never
        // n*dt directly.
        assert_eq!(field.observe_death([1.0, 1.7, -2.0]), None);
        assert_eq!(field.observe_death([2.5, 1.7, 4.0]), None);
        let mut age_first = 0.0f32;
        let mut age_rest = 0.0f32;
        age_first += dt; // tick 1 (ring 0 alive, rings 1/2 not yet born)
        age_first += dt; // tick 2 (all three alive)
        age_rest += dt;
        age_first += dt; // tick 3
        age_rest += dt;
        let _report = field
            .tick(dt)
            .expect("the fixture dt is finite and nonnegative"); // tick 2
        let report = field
            .tick(dt)
            .expect("the fixture dt is finite and nonnegative"); // tick 3
        assert_eq!(report.active, 3);
        let packed = pack_ripple_field(Some(&field), RippleDebugMode::Off);
        assert_eq!(packed.rows[0][0], 3.0, "three live rings");
        assert_eq!(packed.rows[0][1], 0.8);
        assert_eq!(packed.rows[0][2], 0.35);
        assert_eq!(packed.rows[0][3], RIPPLE_UV_GAIN);
        // The three-ring bound: the centers' bbox center, the max
        // over the live rings of the padded per-ring reach — the
        // same f32 expressions the packing performs (the offsets in
        // the shader's own sqrt-of-dot form).
        let bc = [(-3.5f32 + 2.5f32) * 0.5, (-2.0f32 + 8.25f32) * 0.5];
        let reach = |center: [f32; 2], ring_age: f32| {
            let dx = center[0] - bc[0];
            let dz = center[1] - bc[1];
            (dx * dx + dz * dz).sqrt() + 0.8f32 * ring_age + 0.35f32
        };
        let bound_radius = 0.0f32
            .max(reach([-3.5, 8.25], age_first))
            .max(reach([1.0, -2.0], age_rest))
            .max(reach([2.5, 4.0], age_rest))
            * crate::planar::RIPPLE_BOUND_ULP_TRAVEL;
        assert_eq!(
            packed.rows[2],
            [bc[0], bc[1], bound_radius, 0.0],
            "rows[2]: the three-ring field-extent bound (the bbox center, the \
             padded max reach)"
        );
        assert_eq!(
            packed.rows[3],
            [
                -3.5,
                8.25,
                age_first,
                1.0f32 * (1.0f32 - age_first / 2.5f32)
            ],
            "ring 0: three accumulated ticks"
        );
        assert_eq!(
            packed.rows[4],
            [1.0, -2.0, age_rest, 1.0f32 * (1.0f32 - age_rest / 2.5f32)],
            "ring 1: two accumulated ticks"
        );
        assert_eq!(
            packed.rows[5],
            [2.5, 4.0, age_rest, 1.0f32 * (1.0f32 - age_rest / 2.5f32)],
            "ring 2: two accumulated ticks"
        );
        for row in &packed.rows[6..] {
            assert_eq!(*row, [0.0; 4]);
        }
        // Double-run determinism (the rig gates' byte-equality's CPU
        // half): the packing is a pure function of the field and the
        // debug mode — packing the same field again yields the
        // identical rows, the bound row included.
        assert_eq!(
            pack_ripple_field(Some(&field), RippleDebugMode::Off),
            packed,
            "packing the same field twice is byte-identical"
        );

        // The rainless wet path — the exact branch it runs — packs
        // the EMPTY uniform (all zeros; the shader's count gate
        // makes it the bit-identity no-op).
        let cleared = pack_ripple_field(None, RippleDebugMode::DisplacementOnly);
        assert_eq!(
            cleared,
            vulkan::reflection_draw::RippleUniformData::empty(),
            "None clears to the empty uniform — the debug mode cannot leak into it \
             (all zeros, lane included)"
        );
        for row in &cleared.rows {
            assert_eq!(*row, [0.0; 4], "the empty rows are all zeros");
        }
    }
}
