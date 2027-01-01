//! Stage 2 Vulkan presentation and first render (lead-authorized 2026-10-19;
//! TECH-ARCHITECTURE §6 Stage 2 — swept 2026-11-28, recoverable at
//! `ba46501`).
//!
//! Scope: direct Vulkan as the single rendering backend (T-02) through
//! the hand-rolled FFI transcription (the ash dependency retired at
//! E-5's final removal, PR #266 — 57fc375f); SDL3-window integration
//! (surface + instance extensions through the raw-handle
//! SDL seam, ruling DE-3); instance, physical-device selection, logical device,
//! graphics/presentation queues, swapchain with out-of-date/suboptimal/
//! minimization handling; a depth-correct 3D scene with a 6-DoF camera
//! (camera policy lives in the application, not here); a minimal
//! WGSL→SPIR-V path (the hand-rolled engine-wgslc at build time, depelim
//! E-6); GPU timestamps, CPU-side
//! stats, validation-layer routing through engine-core's Diagnostics
//! tradition, and a minimal bitmap-font debug overlay.
//!
//! **Presentation direction (lead, 2026-10-19):** the engine's long-term
//! target is exceptionally smooth operation, including sustained 240+
//! native-rendered FPS where hardware, resolution, scene complexity, and
//! settings permit — a performance objective, NOT a claim the Stage 2
//! scene validates. This renderer imposes **no frame-rate ceiling**;
//! pacing (60/144/240/uncapped) is application policy, and rendering
//! cadence is independent of the future fixed-rate campaign simulation
//! (Stage 3, gated).
//!
//! **Unsafe policy (Stage 2 authorization, item 1):** all Vulkan-specific
//! unsafe code lives in the private `vulkan` module, which opens with
//! an invariants manifest (ownership, lifetime, synchronization,
//! destruction order). Outside Vulkan, the only exceptions are local
//! vertex Pod and Zeroable implementations with explicit layout proofs.
//!
//! Strictly excluded (Stage 2 authorization, item 6): Stage 3+ work
//! (campaign clock, NPC simulation, region LOD, persistence,
//! multiplayer), gameplay combat, production physics, editor, scripting,
//! audio, speculative threading — and no second graphics backend.

// Unsafe containment (Stage 2 authorization, item 1): this crate denies
// unsafe code at the source level; the private `vulkan` module overrides
// the deny with its own `#![allow(unsafe_code)]` plus an invariants
// manifest. (Cargo's `[lints.rust]` deny is passed on the rustc command
// line, which in-source allows cannot override — hence the attribute
// here instead.) `engine-core`'s Cargo-level deny is untouched.
// (depelim E-2, 2026-12-06) The byte-boundary Pod impls add the SECOND
// exception shape: hand-written `unsafe impl` `Pod`/`Zeroable` blocks —
// engine-animation's in-tree pod module owns the traits (the former
// bytemuck derives, ruling DE-1), and this crate's five local types
// (LitVertex, OverlayVertex, ProxyVertex, SceneVertex, FrameParams)
// impl them AT their defining files, each block under its own item-level
// `#[allow(unsafe_code)]` with a per-type SAFETY comment and const
// layout pins — the four non-vulkan files carry the item-level allow
// (nothing else in them is uncovered); FrameParams sits inside the
// `vulkan` module tree, already covered by its allow.
#![deny(unsafe_code)]

pub mod animation;
pub mod config;
// COOK (the graphics-B first slice): the EXPERIMENTAL, in-tree,
// dependency-free RGBA8 cook + load path — the on-disk layout it
// emits is a PROPOSAL returned for owner approval (never persisted
// as project data; no public contract). See the module's doc for
// the format and the fail-closed bounded-read law.
pub mod cook;
pub use vulkan::{descriptors, textures};
// The embedded 8x8 font table (depelim E-1): the generated const that
// replaced the font8x8 registry dependency — pub(crate), consumed by
// glyph_atlas and overlay, provenance + capture witness inside.
pub(crate) mod font_basic_legacy;
pub mod glyph_atlas;
pub mod lit_mesh;
pub mod lit_scene;
pub mod overlay;
pub mod planar;
pub mod populated_meshes;
pub mod population_snapshot;
pub mod post;
pub mod proc_texture;
pub mod proxy_indirect;
pub mod proxy_instances;
pub mod proxy_mesh;
mod quad_packing;
pub mod resource_growth;
// R4 (owner ruling, bounded single-scene prototype): the content-addressed
// texture-residency MECHANISM core — identity digestion, the per-context
// state, the per-thread census bookmark. The slice-side policy lives in
// engine-slice; the renderer stays a mechanism (no storage knowledge).
pub mod residency;
pub mod scene;
pub mod scene_culling;
pub mod shadow_filter;
pub mod shadows;
pub mod sky;

mod renderer;
mod scene_description;
mod submission;
mod vulkan;

// The root animation surface (E-S3, DECISION-A06 §4's recommended arm):
// every `engine_renderer::<Symbol>` path stays STABLE — the 19 pure-core
// items re-pointed at `engine_animation` (their home since E-S1), the
// packing items still at the `animation` module (defined there), and the
// mesh derivation at `populated_meshes` (its home since E-S1). The
// `animation` module's own public path now carries ONLY the packing
// layer; `SkinBind`/`skin_matrices_bound` remain module-path-only in
// `engine_animation` (the §3 P6 API-pass fold, unchanged here).
pub use animation::{MAX_POSE_BLOCKS, PosePackError, repack_poses, repack_poses_bounded};
pub use config::{
    CaptureSurfacePreference, DemoScenePreference, DepthFormatPreference, InstanceCapacity,
    LifecycleFaultSite, PoseCapacity, PresentModePreference, RegionCapacity, RenderConfig,
    TargetFaultSite, TargetFaultStage, ValidationPreference,
};
pub use engine_animation::{
    BOX_JOINT, Clip, HUMANOID_BOXES, HUMANOID_JOINTS, Joint, JointPose, Keyframe, POSE_STRIDE,
    SkinnedVertex, compose_joint_matrices, humanoid_skeleton, pack_pose_bytes,
    pose_sequence_digest, posed_box_bounds, rest_pose_block, sample_pose, skin_matrices,
    skin_vertex, walk_clip,
};
pub use populated_meshes::skinned_humanoid_mesh;
pub use population_snapshot::{
    ByteSpan, InstanceReplacement, MAX_DIRTY_SPANS, MAX_LIVE_SNAPSHOTS, PopulationHandle,
    PopulationRangeEdit, PopulationStore, PopulationUpdate, PopulationWork, PoseBlock,
    PoseReplacement, ProxyKind, REVISION_LOG_ENTRIES, SpanSet, SparseSlotRecords, SparseWritePlan,
    apply_spans, sparse_pose_write_plan, sparse_write_plan, write_instance_region_sparse,
    write_pose_region_sparse,
};
pub use renderer::{
    AllocationStats, ExperimentalScenePolicy, FrameResult, GeometryStats, ProxyDrawMode,
    ProxyPopulation, RIPPLE_ROUGHEN_GAIN, RIPPLE_UV_GAIN, RenderStats, Renderer, RippleDebugMode,
    SceneLayer, ShadowMapReadback, SkyFrame,
};
pub use scene_description::{
    AdmittedPrimitive, AdmittedRegionStatics, AdmittedScene, DrawTable, GroundPlan, GroundRole,
    GroundRoles, IndexStream, IndexedGeometry, LitVertex, PASS_FAMILY_MATERIAL_COUNT,
    PrimitiveGroup, RegionStatics, RegionStaticsHandle, SceneDescription, SceneGeneration,
    SceneHandle, SceneLedger, SceneMesh, SceneProgram, TextureAsset, TextureExtent,
    VERTICES_PER_TRIANGLE, triangle_list_boundary,
};
pub use submission::{
    DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, PopulationAdmission,
    PopulationGenerations, SceneBounds, SceneFrame, ShadowFrame, WetFrame, population_admission,
};
pub use vulkan::{
    CaptureFormat, CaptureFrameEvent, CaptureHandshake, CapturedFrame, RendererError,
    capture_publication,
};
