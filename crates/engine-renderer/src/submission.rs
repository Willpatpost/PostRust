//! The scene-independent frame submission contract (P4 D1, stage S1).
//!
//! One typed, borrow-only struct — [`FrameSubmission`] — carries
//! everything one frame needs: the camera, the output size, the
//! dynamic layer batches (world/foreground/HUD/debug text), and the
//! optional scene half ([`SceneFrame`]) declaring this frame's pass
//! requirements (light, shadows, population, sky, post, wet). No
//! method-per-feature-combination exists: a pass runs when its field
//! is set — the one-Option-per-layer shape the internal frame flow
//! already consumes, now named by one struct instead of positional
//! parameters.
//!
//! **The contract invariant** (the safe layer's existing validation
//! discipline, made the contract's own): a submission is validated
//! WHOLE, before any frame state is touched. A refused submission
//! renders nothing, touches no synchronization state, and leaves
//! every sticky setting and capture request intact. The order
//! (R1, D-EE-11 — the CA-10 deferred-commit discipline): scene/
//! preference coherence (checked by [`crate::Renderer::submit_frame`]),
//! then material indices, then the pose-index-vs-blocks admission
//! check, then the instance and pose repacks — every PURE validation
//! runs before any buffer or record mutation, so a refusal commits
//! nothing an identical retry could reuse (the one documented
//! refusal-precedence change: a population invalid in both an
//! instance field and a pose index reports the pose-index refusal
//! first; pre-R1 the instance pack error fired first).
//!
//! **Zero-cost statement:** every type here is a borrow bundle —
//! `Copy`, no `Vec`, no `Box`, no trait objects. The adapter
//! ([`adapt_frame`]) is stack assembly the compiler can elide
//! entirely; it introduces no per-frame heap allocation anywhere.
//!
//! **Stage S1 scope (additive, completed at S6):** the four
//! `render_corner*` methods and `render_layers` kept their routes
//! while [`crate::Renderer::submit_frame`] was proven against
//! them — the S1 gate's byte-equality and the type-level proof
//! below. S6 then deleted the four corner entries and the sticky
//! sky/post/wet setters: `submit_frame` is THE scene-backed
//! production route, and the sky/post/wet state is PER FRAME
//! here (the contract's shape — the submission is the one
//! declaration of the frame's passes). The two renderer-level
//! policies the adapter still reads — the proxy submission mode
//! and the TEST-ONLY ripple debug lane — ride
//! [`SubmissionPolicy`] until their own migration steps.
//!
//! **Stage S2 extension:** the population validation's
//! material-table bound moved behind the attach-time scene
//! handle — [`adapt_frame`] now takes the ATTACHED table's
//! length (the S1-era read of `lit_scene::materials().len()`;
//! the corner's value is pinned to the reference table by the
//! slice-side `corner_scene` equality gate) instead of reading a
//! renderer-internal constant.

use engine_core::ripple::RippleField;

use crate::lit_scene::LightParams;
use crate::overlay::OverlayVertex;
use crate::renderer::{ProxyDrawMode, ProxyPopulation, RippleDebugMode, SceneLayer, SkyFrame};
use crate::scene::SceneVertex;
use crate::shadows::ShadowBias;
use crate::vulkan::{self, RendererError};

/// Everything one frame needs, scene-independent. Validated whole,
/// BEFORE any frame state is touched (the capture-refusal
/// discipline) — see the module docs for the invariant.
#[derive(Debug, Clone, Copy)]
pub struct FrameSubmission<'a> {
    /// The one main camera (the foreground layer's independent
    /// projection is the second camera — the existing two-camera
    /// shape, no speculative multi-viewport).
    pub camera: FrameCamera,
    /// The frame's output: the current window size in pixels.
    pub output: OutputTarget,
    /// The dynamic layer batches (the `render_layers` path's inputs).
    pub layers: DynamicLayers<'a>,
    /// This frame's retained-scene requirements — `None` is the
    /// layers-only shape (every corner-family pass off); `Some(_)`
    /// declares which scene passes run (see [`SceneFrame`]).
    pub scene: Option<SceneFrame<'a>>,
}

/// The frame's main camera: the view-projection matrix and the world
/// eye position (the corner family's own argument pair, unified).
#[derive(Debug, Clone, Copy)]
pub struct FrameCamera {
    pub view_proj: [[f32; 4]; 4],
    pub eye: [f32; 3],
}

/// The frame's output target: the current window size in pixels (the
/// application owns window state — the Stage 1 shell discipline; the
/// renderer never queries SDL after construction). A zero extent (a
/// minimized window) presents nothing — the frame flow's own
/// contract.
#[derive(Debug, Clone, Copy)]
pub struct OutputTarget {
    pub window_size: (u32, u32),
}

/// The frame's dynamic layer batches, in the fixed draw order the
/// frame flow already records: world and foreground share the scene
/// slot (world first), HUD and the built debug text share the
/// overlay slot (HUD first). At capacity, foreground takes precedence
/// over world geometry and HUD over diagnostics — `render_layers`'s
/// documented policy, unchanged.
///
/// **R4 (2026-11-29) — the whole-object authoring rule:** callers
/// whose authored objects (36-vert boxes, 6-vert quads) must
/// render whole author each layer as an exact multiple of its unit
/// and stay under the layer's floor — sufficient by the lattice
/// argument on `crate::config::DynamicClamp` (an under-cap
/// unit-multiple supply is always admitted whole). At overflow the
/// engine's cut is the triangle floor, generically mid-unit; the
/// caller-side lever is a unit-aligned `RegionCapacity` (see its
/// docs). The engine-owned per-layer unit descriptors remain parked
/// for the first caller needing whole objects AT overflow.
#[derive(Debug, Clone, Copy, Default)]
pub struct DynamicLayers<'a> {
    /// The world batch (the `render_layers` path's region geometry;
    /// an empty slice draws nothing). On shadowed main-pass frames
    /// this opaque prefix also casts into the directional map.
    pub world: &'a [SceneVertex],
    /// The optional foreground batch with its own projection (kept:
    /// the independent-depth second camera).
    pub foreground: Option<SceneLayer<'a>>,
    /// The HUD overlay vertices.
    pub hud: &'a [OverlayVertex],
    /// The debug text (built into the retained overlay buffer exactly
    /// like `render_layers`'s path; `None` clears it).
    pub debug_text: Option<&'a str>,
}

/// What the attached scene contributes THIS FRAME — the
/// pass-requirements declaration. Each field names a pass and its
/// data; `None`/`false` means the pass does not run. No
/// method-per-combination can exist (the contract's point).
#[derive(Debug, Clone, Copy)]
pub struct SceneFrame<'a> {
    /// The directional light (shared by the lit, shadowed, and wet
    /// passes).
    pub light: LightParams,
    /// The shadow pass: the compare-time bias plus the scene bounds
    /// the cascade is computed over — AUTHORED content, supplied
    /// with the attached scene's description (the corner route's
    /// value — `shadows::scene_bounds(lit_scene::intersection_boxes())`
    /// — is authored in engine-slice's `corner_scene` since S6; a
    /// `submit_frame` caller authors their own).
    pub shadows: Option<ShadowFrame>,
    /// The proxy population (the existing typed struct, verbatim:
    /// npc/vehicle/rain kinds, the npc pose blocks, per-kind material
    /// indices) — the COMPATIBILITY path's borrowed inputs (fully
    /// validated every populated frame; R7 cheapened the admission's
    /// unused work but kept the semantics whole).
    pub population: Option<ProxyPopulation<'a>>,
    /// R7 — the SNAPSHOT path's population declaration: a handle to
    /// a renderer-retained immutable population
    /// ([`crate::Renderer::retain_population`]). Mutually exclusive
    /// with `population` (one declaration of the frame's population
    /// half — both set refuses); a snapshot frame validates NOTHING
    /// per frame (the store validated at retain and at every
    /// mutation), digests NOTHING (the minted revision IS the
    /// identity), and repacks NOTHING stable (the snapshot's packed
    /// halves upload directly, the lagging slots receiving the dirty
    /// spans).
    pub population_snapshot: Option<crate::population_snapshot::PopulationHandle>,
    /// The sky pass (per frame here; the sticky `set_sky` setting fed
    /// the old routes).
    pub sky: Option<SkyFrame>,
    /// Whether the frame renders through the HDR post chain (the
    /// sticky `set_post` setting fed the old routes).
    pub post: bool,
    /// The wet-ground reflection (the sticky `set_wet`/`
    /// set_ripple_field` settings fed the old routes; the camera and
    /// light are derived from the frame).
    pub wet: Option<WetFrame<'a>>,
}

/// The shadow pass's declaration: the compare-time bias parameters
/// (caller policy, shared verbatim by the shader and the CPU oracle)
/// and the scene bounds the single cascade covers.
///
/// R9 — THE BOUNDS' ADMISSION AT THE SUBMISSION: the bounds are the
/// caller's per-frame declaration (a caller may move them frame to
/// frame; the attached scene's own value is what the live callers
/// echo). They are validated when the cascade is built — the
/// PREFLIGHT ahead of the population admission — and the cascade
/// construction pads flat dimensions (a horizontal plane lit
/// straight down) and refuses nonfinite light vectors, inverted
/// bounds, and unrepresentable projections fail-visibly, so no
/// shadowed frame records a nonfinite matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowFrame {
    pub bias: ShadowBias,
    pub bounds: SceneBounds,
}

/// A scene's world axis-aligned bounding box — the shadow cascade's
/// projection domain. Plain data: the scene author supplies it (the
/// corner route's value folds `lit_scene::intersection_boxes()`
/// through `shadows::scene_bounds`); the `SceneDescription` carries
/// it at attach time and the caller echoes it into the submission's
/// [`SceneFrame`] on shadowed frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// The wet-ground reflection's per-frame data: the ripple field (if
/// any). The reflection camera and light derive from the frame's own
/// camera and the scene's light — the caller supplies nothing
/// duplicated.
#[derive(Clone, Copy)]
pub struct WetFrame<'a> {
    /// The live ripple field (`None` is the rainless wet path — the
    /// empty uniform, byte-identical to Era-1's).
    pub ripple: Option<&'a RippleField>,
}

impl std::fmt::Debug for WetFrame<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The field is engine-core state without a Debug impl; the
        // presence bit is the submission-level fact.
        f.debug_struct("WetFrame")
            .field("ripple", &self.ripple.is_some())
            .finish()
    }
}

/// The renderer-level policy the S1 adapter still reads per frame:
/// the two settings that stay renderer-owned (set through
/// [`crate::Renderer::set_proxy_draw_mode`] and
/// [`crate::Renderer::set_ripple_debug_mode`]) until their migration
/// steps move them into the submission, PLUS the two population
/// caps (P5 §1.3, A11/R1) — the construction-time budget fields
/// ([`crate::config::InstanceCapacity`] /
/// [`crate::config::PoseCapacity`]) the adapter's repacks bound
/// against, collected here so the typed refusals fire at the
/// CONFIGURED cap (defaults = today's constants; the CAP, never the
/// current carve, is the boundary). `Copy` — collected from the
/// renderer before the mutable frame flow begins.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SubmissionPolicy {
    /// The proxy submission mode (the equivalence gate's axis — see
    /// [`ProxyDrawMode`]; the production default is `Instanced`).
    pub proxy_draw_mode: ProxyDrawMode,
    /// The TEST-ONLY ripple debug lane (see [`RippleDebugMode`]);
    /// `Off` in every production frame.
    pub ripple_debug: RippleDebugMode,
    /// P5 §1.3: the instance arena's configured cap — the instance
    /// repack's typed-refusal boundary.
    pub instance_capacity: usize,
    /// P5 §1.3: the pose arena's configured cap — the pose repack's
    /// typed-refusal boundary.
    pub pose_capacity: usize,
}

/// The retained repack buffers' generation records (P5 §3.3,
/// A18/R2): which generation's bytes `Renderer`'s `instance_bytes`
/// and `pose_bytes` each hold. This is the CPU half of the
/// dirty-generation protocol — the adapter's gate consults and
/// updates it beside the buffers it describes, so the retained
/// bytes and their record can never disagree. 0 = unknown (the
/// initial state, and what every generation-0 — always-dirty —
/// submission resets to). The per-frame-slot write half lives in
/// `FrameState`'s stamps; the two levels are independent by design
/// (the buffer always ends up holding the declared generation's
/// bytes; the slot stamp decides only whether those bytes need
/// copying into THIS slot's mapped region).
///
/// **T05 (strict audit IV) — the identity records beside the
/// generation:** the raw caller generation is a PER-SOURCE counter
/// (every demo's starts at 1), so the number alone cannot say WHO
/// submitted it. `instance_source` / `pose_source` record the
/// source token whose bytes each buffer holds; the adapter resets
/// the generation record to unknown whenever a submission's token
/// differs (a second source interleaving, or the same source after
/// its storage moved), which forces the repack below — two LIVE
/// sources with colliding generation spaces cannot wrongly skip
/// (the audit's demonstrated collision, made unrepresentable at the
/// renderer's own seam, with no caller-side identity convention to
/// follow). See [`crate::proxy_instances::InstanceSourceToken`]'s
/// docs for the collision contract.
///
/// **R1 (D-EE-11) — the lifetime scope beside the token:** a
/// pointer-derived token cannot see a lifetime end — allocator
/// address recycling can hand a dropped source's exact addresses
/// (and thus its token) to a new source. `instance_digest` /
/// `pose_digest` record the CONTENT digest of the population whose
/// bytes each buffer holds (the FNV-1a over the same byte stream
/// the packing writes, taken at every repack); the adapter resets
/// the generation record to unknown whenever a would-reuse at a
/// matching token and generation carries a DIFFERENT digest — so a
/// recycled source (or any missed bump) re-admits instead of
/// inheriting the prior source's validated generation. Fail-safe in
/// both directions: a reset never vouches for anything, and a
/// re-admission is one redundant repack, never a stale skip.
///
/// **RENDER-07 (nov29audit) — the cohort cadence beside the
/// digests:** `instance_verify_frames` / `pose_verify_frames` count
/// each half's would-reuse frames since its record was last written
/// (or since its last full digest) — the deterministic clock that
/// schedules the full-population digest every
/// `REUSE_DIGEST_FULL_CADENCE`th reuse frame while the cheap
/// packing-order prefix cohort (`REUSE_DIGEST_COHORT_INSTANCES`
/// instances / `REUSE_DIGEST_COHORT_POSE_BLOCKS` blocks) runs
/// every frame. Pure admission-tick arithmetic retained in this
/// record — no wall-clock, no randomness: identical submission
/// sequences produce identical digest schedules on every platform.
/// `instance_cohort_digest` / `pose_cohort_digest` record the prefix
/// cohort's digest beside the full digest, written only together
/// with a successful repack (0 = unknown, the default and
/// generation-zero shape — a value a would-reuse comparison only
/// ever reads after the repack that wrote it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PopulationGenerations {
    /// The generation whose bytes the retained instance buffer
    /// holds (the packed npc+vehicle+rain population).
    pub instance: u64,
    /// The generation whose bytes the retained pose buffer holds
    /// (the packed pose-block palette).
    pub pose: u64,
    /// T05: the source whose bytes the retained instance buffer
    /// holds (the default all-zero token matches no live
    /// submission — the first submission always re-admits).
    pub instance_source: crate::proxy_instances::InstanceSourceToken,
    /// T05: the source whose bytes the retained pose buffer holds.
    pub pose_source: crate::animation::PoseSourceToken,
    /// R1: the content digest of the instance population whose
    /// bytes the retained instance buffer holds (the
    /// [`crate::proxy_instances::population_digest`] of the admitted
    /// submission, recorded at every repack). 0 = unknown — the
    /// default record; a live population's digest is the FNV offset
    /// basis at minimum, never 0.
    pub instance_digest: u64,
    /// R1: the pose half's mirror — the content digest of the pose
    /// blocks whose bytes the retained pose buffer holds (this
    /// module's `pose_blocks_digest` of the admitted submission).
    pub pose_digest: u64,
    /// RENDER-07: the instance half's prefix-cohort digest — the
    /// content digest of the population's fixed packing-order
    /// prefix (the first `REUSE_DIGEST_COHORT_INSTANCES` instances
    /// of the npc→vehicle→rain chain), recorded beside the full
    /// digest at every repack. The would-reuse frame's cheap check:
    /// a prefix divergence re-admits the same frame.
    pub instance_cohort_digest: u64,
    /// RENDER-07: the pose half's mirror — the digest of the first
    /// `REUSE_DIGEST_COHORT_POSE_BLOCKS` pose blocks.
    pub pose_cohort_digest: u64,
    /// RENDER-07: the instance half's reuse-frame tick — the
    /// would-reuse frames since the half's record was last written
    /// or last ran its full digest (the cadence clock; see the
    /// struct docs).
    pub instance_verify_frames: u64,
    /// RENDER-07: the pose half's reuse-frame tick.
    pub pose_verify_frames: u64,
}

/// R1 (D-EE-11) — the POSE population's content digest: FNV-1a over
/// the pose blocks' f32 bit patterns in the exact stream
/// `engine_animation::pack_pose_bytes` writes (joint-major,
/// column-major, little-endian — the digest equals the FNV of the
/// packed pose bytes by construction, not by duplication). The pose
/// half's lifetime scope beside
/// [`crate::animation::PoseSourceToken`]: recorded at every pose
/// repack, consulted on every would-reuse, so a recycled pose source
/// (or a missed pose bump) re-admits instead of inheriting a prior
/// source's validated generation. Private here (the adapter is its
/// only caller; the instance half's digest lives beside its packing
/// in `proxy_instances.rs` as `population_digest`).
fn pose_blocks_digest(blocks: &[[[[f32; 4]; 4]; crate::animation::HUMANOID_JOINTS]]) -> u64 {
    use crate::proxy_instances::{FNV_OFFSET_BASIS, FNV_PRIME};
    let mut hash = FNV_OFFSET_BASIS;
    for block in blocks {
        for matrix in block {
            for column in matrix {
                for value in column {
                    for byte in value.to_bits().to_le_bytes() {
                        hash ^= byte as u64;
                        hash = hash.wrapping_mul(FNV_PRIME);
                    }
                }
            }
        }
    }
    hash
}

/// RENDER-07 (nov29audit) — the would-reuse digest's COHORT BOUND,
/// instance half: the fixed packing-order prefix every reuse frame
/// digests (32 instances = 3072 B of the npc→vehicle→rain chain).
/// A population AT OR UNDER the cohort pays the full digest every
/// frame by definition (the prefix IS the population — the corner-
/// and garage-scale crowds keep the exact pre-RENDER-07 semantics);
/// a population over it pays O(cohort) per reuse frame — flat in
/// population, the K-slope discipline.
pub(crate) const REUSE_DIGEST_COHORT_INSTANCES: usize = 32;

/// RENDER-07 — the cohort bound, pose half: the first 4 pose blocks
/// (2816 B) of the palette every reuse frame digests. The same
/// at-or-under rule: palettes of 4 blocks or fewer keep the full
/// digest every frame.
pub(crate) const REUSE_DIGEST_COHORT_POSE_BLOCKS: usize = 4;

/// RENDER-07 — the CADENCE: the number of would-reuse frames
/// between full-population digests. The missed-bump re-admission
/// BOUND: a content change outside the cohort is noticed at the
/// next cadence frame — at most this many reuse frames later —
/// while a change inside the cohort, or one landing on a cadence
/// frame, is noticed the same frame. Test/debug builds stay loud on
/// EVERY divergent reuse frame (the missed-bump verify's re-pack
/// and byte-compare); the cadence bounds only the
/// release-production detection latency, and never the direction:
/// a noticed divergence always re-admits (the fail-safe side), it
/// is one redundant repack, never a stale skip.
pub(crate) const REUSE_DIGEST_FULL_CADENCE: u64 = 64;

/// RENDER-07 — the instance population's fixed packing-order prefix
/// (the first `cohort` instances of the npc→vehicle→rain chain, the
/// SAME order the packing and the full content digest emit). The
/// FNV-1a state after those instances IS
/// [`crate::proxy_instances::population_digest`] of the returned
/// slices — the fold is sequential over the same per-instance
/// emission, so the cohort digest is the full digest's own prefix
/// state by construction, never a second byte order that could
/// drift. The would-reuse frame's token and footprint checks pin
/// the per-kind counts, so the cohort always covers the same
/// elements' positions as the recorded frame's.
fn instance_cohort_prefix<'a>(
    npc: &'a [crate::proxy_instances::ProxyInstance],
    vehicle: &'a [crate::proxy_instances::ProxyInstance],
    rain: &'a [crate::proxy_instances::ProxyInstance],
    cohort: usize,
) -> (
    &'a [crate::proxy_instances::ProxyInstance],
    &'a [crate::proxy_instances::ProxyInstance],
    &'a [crate::proxy_instances::ProxyInstance],
) {
    let npc_len = npc.len().min(cohort);
    let vehicle_len = vehicle.len().min(cohort - npc_len);
    let rain_len = rain.len().min(cohort - npc_len - vehicle_len);
    (&npc[..npc_len], &vehicle[..vehicle_len], &rain[..rain_len])
}

/// T05 (strict audit IV) — the population halves' regeneration
/// report the frame state consumes: whether this frame's CPU gate
/// REPACKED the retained bytes (identity change, count change,
/// generation bump, or the always-dirty generation-0 shape). The
/// renderer uses it to invalidate the per-slot population stamps
/// BEFORE the frame flow runs — a slot stamp records "this slot's
/// mapped region holds THAT generation's bytes", and after a
/// repack at a COLLIDING generation number (the second source's
/// own counter presenting the same value) no stamp may keep
/// vouching: the write half rewrites every slot once, the safe
/// direction. A stable between-tick frame reports `false` for both
/// halves and keeps its skips (the R2 win, unchanged — a bump
/// already rewrote every slot once under the bare-generation rule,
/// so single-source write counts do not move).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PopulationRepacked {
    /// The instance half (npc+vehicle+rain bytes) regenerated.
    pub instance: bool,
    /// The pose half (the pose-block palette) regenerated.
    pub pose: bool,
}

/// The input half of one `vulkan::render_frame` call, typed — the
/// parameter set the S1 adapter builds from a validated submission.
/// Field-for-field the existing per-feature entries' inline
/// arguments (the four owning states and the construction-time
/// config stay out: they are the renderer's own). This struct is the
/// equivalence proof's comparison target — the module test builds
/// `render_corner`'s parameter set by hand and asserts the adapter
/// reproduces it. Since A04 (design §3.4) the frame flow consumes
/// this set wrapped in
/// [`InternalFrame`](crate::vulkan::frame::InternalFrame) — the same
/// bundle carrying the derived
/// [`FramePlan`](crate::vulkan::frame_plan::FramePlan) — as ONE
/// parameter beside the `Copy`
/// [`FramePolicy`](crate::vulkan::frame::FramePolicy).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FrameInputs<'x> {
    /// The current window size in pixels.
    pub window_size: (u32, u32),
    /// The main camera's view-projection.
    pub view_proj: [[f32; 4]; 4],
    /// The world batch.
    pub region_vertices: &'x [SceneVertex],
    /// The independent-projection foreground batch.
    pub foreground: Option<SceneLayer<'x>>,
    /// The HUD vertices.
    pub hud: &'x [OverlayVertex],
    /// The built debug-overlay vertices (the retained F-05 buffer's
    /// content for this frame; empty when no debug text was given).
    pub debug_overlay: &'x [OverlayVertex],
    /// The corner family's FrameParams — `Some` on every scene-backed
    /// frame (the ground re-draw needs the current camera in the
    /// corner buffer regardless of the lighting branch).
    pub corner_params: Option<vulkan::corner::FrameParams>,
    /// The repacked proxy population (validated and repacked whole
    /// before this struct exists).
    pub proxy: Option<vulkan::proxy_draw::ProxyFrameUpload<'x>>,
    /// The shadowed lit params (the extended FrameParams block plus
    /// the cascade matrix).
    pub shadowed: Option<vulkan::shadow_draw::ShadowFrameParams>,
    /// The sky pass's parameters.
    pub sky: Option<vulkan::sky_draw::SkyFrameParams>,
    /// Whether the frame renders through the HDR post chain.
    pub post: bool,
    /// The wet reflection's camera description (`None` keeps the dry
    /// path).
    pub wet: Option<vulkan::reflection_draw::WetCamera>,
    /// T05: the population halves' regeneration report — whether
    /// this frame's CPU gate repacked the retained instance/pose
    /// bytes. The renderer invalidates the frame state's population
    /// stamps on it before the frame flow runs (see
    /// [`PopulationRepacked`]); `false` on every unpopulated shape
    /// (nothing regenerated).
    pub population_repacked: PopulationRepacked,
}

/// The missed-bump verify dispatch (P5 §3.3, A18/R2): on any reuse,
/// debug and test builds re-pack through the FULL-REPACK FALLBACK
/// and byte-compare (the independent reference path — a missed bump
/// is loud); the release-production stub is empty (never a
/// production frame's cost). Both arms share one signature so the
/// adapter's call site is configuration-independent.
#[cfg(any(debug_assertions, test))]
fn verify_population_reuse(
    population: &ProxyPopulation<'_>,
    policy: SubmissionPolicy,
    instance_bytes: &[u8],
    pose_bytes: &[u8],
    instance_decision: crate::proxy_instances::GenerationDecision,
    pose_decision: crate::proxy_instances::GenerationDecision,
) -> Result<(), RendererError> {
    use crate::proxy_instances::GenerationDecision;
    if instance_decision == GenerationDecision::Reused {
        crate::proxy_instances::verify_population_generation(
            instance_bytes,
            population.npc,
            population.vehicle,
            population.rain,
            policy.instance_capacity,
        )
        .map_err(RendererError::ProxyPack)?;
    }
    if pose_decision == GenerationDecision::Reused {
        crate::animation::verify_pose_generation(
            pose_bytes,
            population.npc_poses,
            policy.pose_capacity,
        )
        .map_err(RendererError::PosePack)?;
    }
    Ok(())
}

#[cfg(not(any(debug_assertions, test)))]
fn verify_population_reuse(
    _population: &ProxyPopulation<'_>,
    _policy: SubmissionPolicy,
    _instance_bytes: &[u8],
    _pose_bytes: &[u8],
    _instance_decision: crate::proxy_instances::GenerationDecision,
    _pose_decision: crate::proxy_instances::GenerationDecision,
) -> Result<(), RendererError> {
    Ok(())
}

/// R7 — the population admission's report (the adapter's populated
/// half's outcome): the repack decisions, the regeneration report
/// the renderer's stamp invalidation consumes, and the admission's
/// digest-work observables (0 = the work was OMITTED — the
/// generation-zero contract; the census and the witness battery
/// COUNT them, never time them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopulationAdmission {
    /// The instance half's repack decision.
    pub instance_decision: crate::proxy_instances::GenerationDecision,
    /// The pose half's repack decision.
    pub pose_decision: crate::proxy_instances::GenerationDecision,
    /// The regeneration report (the renderer's stamp invalidation).
    pub repacked: PopulationRepacked,
    /// The instance content digest this admission computed
    /// (0 = omitted — generation zero, or an over-capacity refusal).
    /// RENDER-07: on a would-reuse frame this is the COHORT prefix
    /// digest, except on the cadence frames (and on every frame at
    /// or under the cohort, where the prefix IS the population) —
    /// the value the comparison actually ran on.
    pub instance_digest: u64,
    /// The pose content digest this admission computed (0 = omitted;
    /// the cohort rule above applies to this half equally).
    pub pose_digest: u64,
    /// The instance bytes fed to the content digest (0 = omitted —
    /// generation zero, or an over-capacity refusal). RENDER-07: the
    /// cohort bytes on a non-cadence reuse frame, the full bytes on
    /// a cadence frame and on every repack — the COUNTED per-frame
    /// digest cost the census reads (never timed in a gate).
    pub hashed_instance_bytes: u64,
    /// The pose bytes fed to the content digest (0 = omitted; the
    /// cohort rule above applies equally).
    pub hashed_pose_bytes: u64,
}

/// R7 — the population admission (the adapter's populated half,
/// extracted as ONE construction so the compatibility path's
/// cheapened flow exists exactly once, and so the census can time
/// the full admission beside its packing legs through the public
/// [`population_admission`] seam — the acceptance's
/// independent-interpretation ask).
///
/// **The R7 cheapening, semantics preserved:** the counts still
/// reject AHEAD of any digest (R6's preflights, first); the content
/// digests are computed only when they can be USED — a nonzero
/// declared generation's would-reuse comparison or record write. A
/// GENERATION-ZERO admission omits both halves' digest work
/// entirely: the comparison arm requires `declared != 0`, and the
/// record a generation-zero repack would write is DEAD (a
/// consultation requires `generations.<half> == declared != 0`, but
/// a generation-zero repack leaves the record at 0 — only a later
/// nonzero-generation repack rewrites both, recomputing the digest
/// it records). The record stays at unknown (0), vouching for
/// nothing. On the repack fallback the digest FOLDS into the same
/// emit pass ([`crate::proxy_instances::repack_populations_generation_combined`])
/// when it is needed and not already computed — validate, pack, and
/// digest in two passes, not three.
///
/// Everything else is the adapter's verbatim sequence: the material
/// indices against the attached table, both capacity preflights, the
/// T05/R1 identity gate (token mismatch or digest divergence at a
/// would-reuse resets the record — fail-safe), the T18 pose-index
/// admission predicate (skipped only on the fully-reused frame),
/// the generation-gated repacks, and the debug missed-bump verify.
///
/// **RENDER-07 (nov29audit) — the cohort-gated would-reuse digest:**
/// the missed-bump check the identity gate runs on a would-reuse
/// frame no longer digests the FULL population every frame (O(n)
/// host work per frame for a perfectly static crowd — the audit's
/// finding, counted but never bounded). Each half now digests its
/// fixed packing-order PREFIX cohort
/// ([`REUSE_DIGEST_COHORT_INSTANCES`] instances /
/// [`REUSE_DIGEST_COHORT_POSE_BLOCKS`] blocks) on every reuse frame
/// and the full population every [`REUSE_DIGEST_FULL_CADENCE`]th
/// reuse frame — the cadence tick is the half's own would-reuse
/// count retained in [`PopulationGenerations`] (pure admission-tick
/// arithmetic: no wall-clock, no randomness, identical submission
/// sequences produce identical digest schedules on every platform).
/// The FAIL-SAFE DIRECTION IS UNCHANGED: a divergence in either arm
/// resets the record and re-admits — the cohort changes WHEN the
/// missed-bump check runs, never its direction, and a re-admission
/// remains one redundant repack, never a stale skip. The bound: a
/// content change outside the cohort is noticed at the next cadence
/// frame (at most 64 reuse frames — the witness battery pins the
/// schedule); inside the cohort, or landing on a cadence frame, the
/// same frame. Populations at or under the cohort keep the exact
/// pre-RENDER-07 semantics (the prefix IS the population).
#[allow(clippy::too_many_arguments)]
pub(crate) fn admit_population(
    policy: SubmissionPolicy,
    material_table: u32,
    population: &ProxyPopulation<'_>,
    instance_bytes: &mut Vec<u8>,
    pose_bytes: &mut Vec<u8>,
    generations: &mut PopulationGenerations,
) -> Result<PopulationAdmission, RendererError> {
    if population.npc_material >= material_table
        || population.vehicle_material >= material_table
        || population.rain_material >= material_table
    {
        return Err(RendererError::Vulkan(format!(
            "proxy material index outside the scene material table \
             ({} materials, npc {}, vehicle {}, rain {})",
            material_table,
            population.npc_material,
            population.vehicle_material,
            population.rain_material
        )));
    }
    // R6 — THE TRANSACTION PREFLIGHT: both packed halves' capacity
    // bounds, checked BEFORE the content digests, the identity gate,
    // and either repack (an over-budget population refuses with
    // NOTHING committed — the prior validated state survives whole;
    // the cheap count checks stay ahead of the full-input digests,
    // the R7 direction).
    let total = population.npc.len() + population.vehicle.len() + population.rain.len();
    crate::proxy_instances::ensure_instance_capacity(policy.instance_capacity, total)
        .map_err(RendererError::ProxyPack)?;
    crate::animation::ensure_pose_capacity(policy.pose_capacity, population.npc_poses.len())
        .map_err(RendererError::PosePack)?;
    // T05 (strict audit IV) + R1 (D-EE-11) — THE LIFETIME-SCOPED
    // IDENTITY GATE BESIDE THE GENERATION (see the record type's
    // docs): the submission's source tokens, and — R7 — the content
    // digests computed ONLY where they are read (the would-reuse
    // comparison arm; the repack's record write folds its own).
    let instance_source = crate::proxy_instances::InstanceSourceToken::of(
        population.npc,
        population.vehicle,
        population.rain,
    );
    let pose_source = crate::animation::PoseSourceToken::of(population.npc_poses);
    // R7 — THE DIGEST LAZINESS: a half's digest is needed exactly
    // when the declared generation is nonzero (the comparison arm
    // below, or the record a repack writes for the NEXT would-reuse).
    // Generation zero needs neither (see this function's docs — the
    // record such a repack would write is dead), so the work is
    // omitted there entirely.
    let instance_digest_needed = population.instance_generation != 0;
    let pose_digest_needed = population.pose_generation != 0;
    let mut instance_digest = 0_u64;
    let mut pose_digest = 0_u64;
    // RENDER-07 — the cohort gate's per-frame accounting: whether
    // each half's digest value is the FULL population's (the
    // record's comparison basis — the value a repack records) or
    // the cohort prefix's, and the bytes actually fed this frame
    // (the census's counted, never timed, cost).
    let mut instance_digest_is_full = false;
    let mut pose_digest_is_full = false;
    let mut instance_hashed_bytes = 0_u64;
    let mut pose_hashed_bytes = 0_u64;
    if generations.instance_source != instance_source {
        generations.instance_source = instance_source;
        generations.instance = 0;
    } else if instance_digest_needed
        && generations.instance == population.instance_generation
        && instance_bytes.len() == total * crate::proxy_instances::INSTANCE_STRIDE
    {
        // RENDER-07 — THE COHORT-GATED WOULD-REUSE DIGEST: the
        // detector's own tick (one per would-reuse frame, retained
        // in the record — deterministic admission arithmetic, no
        // wall-clock) schedules the cheap packing-order prefix
        // cohort every frame and the full population every
        // CADENCE-th. FAIL-SAFE in both arms: a divergence resets
        // the record and re-admits below — the gate changes WHEN
        // the missed-bump check runs, never its direction.
        generations.instance_verify_frames += 1;
        if generations.instance_verify_frames >= REUSE_DIGEST_FULL_CADENCE {
            // The cadence frame: the complete missed-bump check,
            // exactly the pre-RENDER-07 comparison.
            generations.instance_verify_frames = 0;
            instance_digest = crate::proxy_instances::population_digest(
                population.npc,
                population.vehicle,
                population.rain,
            );
            instance_digest_is_full = true;
            instance_hashed_bytes = (total * crate::proxy_instances::INSTANCE_STRIDE) as u64;
            if generations.instance_digest != instance_digest {
                generations.instance = 0;
            }
        } else {
            // The cohort frame: the fixed packing-order prefix (the
            // full digest's own prefix state — see
            // `instance_cohort_prefix`). At or under the cohort the
            // prefix IS the population (the small-crowd shape keeps
            // the full check every frame).
            let (npc_cohort, vehicle_cohort, rain_cohort) = instance_cohort_prefix(
                population.npc,
                population.vehicle,
                population.rain,
                REUSE_DIGEST_COHORT_INSTANCES,
            );
            instance_digest =
                crate::proxy_instances::population_digest(npc_cohort, vehicle_cohort, rain_cohort);
            instance_digest_is_full = total <= REUSE_DIGEST_COHORT_INSTANCES;
            instance_hashed_bytes = (total.min(REUSE_DIGEST_COHORT_INSTANCES)
                * crate::proxy_instances::INSTANCE_STRIDE)
                as u64;
            if generations.instance_cohort_digest != instance_digest {
                generations.instance = 0;
            }
        }
    }
    if generations.pose_source != pose_source {
        generations.pose_source = pose_source;
        generations.pose = 0;
    } else if pose_digest_needed
        && generations.pose == population.pose_generation
        && pose_bytes.len() == population.npc_poses.len() * crate::animation::POSE_STRIDE
    {
        // RENDER-07 — the pose half's mirror: the same cohort
        // cadence over the palette's first blocks.
        generations.pose_verify_frames += 1;
        if generations.pose_verify_frames >= REUSE_DIGEST_FULL_CADENCE {
            generations.pose_verify_frames = 0;
            pose_digest = pose_blocks_digest(population.npc_poses);
            pose_digest_is_full = true;
            pose_hashed_bytes = (population.npc_poses.len() * crate::animation::POSE_STRIDE) as u64;
            if generations.pose_digest != pose_digest {
                generations.pose = 0;
            }
        } else {
            let cohort_len = population
                .npc_poses
                .len()
                .min(REUSE_DIGEST_COHORT_POSE_BLOCKS);
            pose_digest = pose_blocks_digest(&population.npc_poses[..cohort_len]);
            pose_digest_is_full = population.npc_poses.len() <= REUSE_DIGEST_COHORT_POSE_BLOCKS;
            pose_hashed_bytes = (cohort_len * crate::animation::POSE_STRIDE) as u64;
            if generations.pose_cohort_digest != pose_digest {
                generations.pose = 0;
            }
        }
    }
    // T18/T05 — THE POSE-INDEX ADMISSION PREDICATE (the per-npc
    // pose-index scan runs when the population is (re)admitted, not
    // on a fully-reused frame — change-proportional validation).
    let full_reuse = population.instance_generation != 0
        && population.pose_generation != 0
        && generations.instance == population.instance_generation
        && generations.pose == population.pose_generation
        && instance_bytes.len() == total * crate::proxy_instances::INSTANCE_STRIDE
        && pose_bytes.len() == population.npc_poses.len() * crate::animation::POSE_STRIDE;
    // R1 (D-EE-11, Arm B) — the CA-10 deferred-commit discipline:
    // this check runs BEFORE both repacks, so an unsuccessful
    // admission establishes NOTHING. RENDER-01: the scan itself is
    // the SHARED predicate — the same one-implementation form
    // `PopulationStore::retain` and `update`'s post-state re-run
    // carry.
    if !full_reuse
        && let Some((_, highest)) = crate::population_snapshot::pose_index_beyond_blocks(
            population.npc,
            population.npc_poses.len(),
        )
    {
        return Err(RendererError::Vulkan(format!(
            "a npc pose index falls outside the supplied pose blocks \
             ({} blocks, highest index {})",
            population.npc_poses.len(),
            highest
        )));
    }
    // The instance repack — R7: the digest FOLDS into the emit pass
    // when needed and not already computed (the comparison arm's
    // value passes through); at generation zero no digest work runs
    // at all (the dead record stays unknown). RENDER-07: the sink
    // condition is the digest's FULLNESS, not its nonzero-ness — a
    // cohort frame's divergence holds the PREFIX value, and the
    // repack below must fold the FULL digest the record writes (the
    // pass-through is reserved for a value that already IS the full
    // population's).
    let instance_sink: Option<&mut u64> = if instance_digest_needed && !instance_digest_is_full {
        Some(&mut instance_digest)
    } else {
        None
    };
    let instance_decision = crate::proxy_instances::repack_populations_generation_combined(
        instance_bytes,
        population.npc,
        population.vehicle,
        population.rain,
        policy.instance_capacity,
        population.instance_generation,
        &mut generations.instance,
        instance_sink,
    )
    .map_err(RendererError::ProxyPack)?;
    // R1: the record's digest follows the bytes — written ONLY
    // together with a successful regeneration. R7: a generation-zero
    // repack records UNKNOWN (the value such a frame would compute
    // is dead — never consulted before the next repack overwrites
    // it; unknown vouches for nothing). RENDER-07: the record write
    // also resets the half's cadence tick (the schedule restarts at
    // each re-admission) and records the cohort digest beside the
    // full one; the hashed-byte accounting becomes the fold's full
    // pass whenever the bytes regenerated (the fold hashed
    // everything it emitted).
    if instance_decision == crate::proxy_instances::GenerationDecision::Repacked {
        generations.instance_verify_frames = 0;
        if instance_digest_needed {
            instance_hashed_bytes = (total * crate::proxy_instances::INSTANCE_STRIDE) as u64;
            generations.instance_digest = instance_digest;
            generations.instance_cohort_digest = if total <= REUSE_DIGEST_COHORT_INSTANCES {
                instance_digest
            } else {
                let (npc_cohort, vehicle_cohort, rain_cohort) = instance_cohort_prefix(
                    population.npc,
                    population.vehicle,
                    population.rain,
                    REUSE_DIGEST_COHORT_INSTANCES,
                );
                crate::proxy_instances::population_digest(npc_cohort, vehicle_cohort, rain_cohort)
            };
        } else {
            generations.instance_digest = 0;
            generations.instance_cohort_digest = 0;
        }
    }
    let pose_sink: Option<&mut u64> = if pose_digest_needed && !pose_digest_is_full {
        Some(&mut pose_digest)
    } else {
        None
    };
    let pose_decision = crate::animation::repack_poses_generation_combined(
        pose_bytes,
        population.npc_poses,
        policy.pose_capacity,
        population.pose_generation,
        &mut generations.pose,
        pose_sink,
    )
    .map_err(RendererError::PosePack)?;
    if pose_decision == crate::proxy_instances::GenerationDecision::Repacked {
        generations.pose_verify_frames = 0;
        if pose_digest_needed {
            pose_hashed_bytes = (population.npc_poses.len() * crate::animation::POSE_STRIDE) as u64;
            generations.pose_digest = pose_digest;
            generations.pose_cohort_digest =
                if population.npc_poses.len() <= REUSE_DIGEST_COHORT_POSE_BLOCKS {
                    pose_digest
                } else {
                    let cohort_len = population
                        .npc_poses
                        .len()
                        .min(REUSE_DIGEST_COHORT_POSE_BLOCKS);
                    pose_blocks_digest(&population.npc_poses[..cohort_len])
                };
        } else {
            generations.pose_digest = 0;
            generations.pose_cohort_digest = 0;
        }
    }
    debug_assert!(
        full_reuse
            == (instance_decision == crate::proxy_instances::GenerationDecision::Reused
                && pose_decision == crate::proxy_instances::GenerationDecision::Reused),
        "the pose-index admission predicate and the repack gates \
         disagree — the identity layer drifted from the core gates"
    );
    // The missed-bump debug verify (P5 §3.3's mandated mitigation):
    // on any reuse, debug and test builds re-pack through the
    // full-repack fallback and byte-compare — the independent
    // reference path, never a release production frame's cost.
    verify_population_reuse(
        population,
        policy,
        instance_bytes,
        pose_bytes,
        instance_decision,
        pose_decision,
    )?;
    Ok(PopulationAdmission {
        instance_decision,
        pose_decision,
        repacked: PopulationRepacked {
            instance: instance_decision == crate::proxy_instances::GenerationDecision::Repacked,
            pose: pose_decision == crate::proxy_instances::GenerationDecision::Repacked,
        },
        instance_digest,
        pose_digest,
        hashed_instance_bytes: instance_hashed_bytes,
        hashed_pose_bytes: pose_hashed_bytes,
    })
}

/// R7 — the census seam: the population admission (the adapter's
/// populated half) at the PUBLIC surface, so the census times the
/// ADAPTER beside its packing legs and the two timings are
/// interpreted independently (the acceptance's ask). The policy is
/// the production defaults (the instanced mode, the shipped debug
/// lane) over the caller's capacities; the flow is
/// `admit_population` itself — one implementation, no duplicate.
#[allow(clippy::too_many_arguments)]
pub fn population_admission(
    instance_capacity: usize,
    pose_capacity: usize,
    material_table: u32,
    population: &ProxyPopulation<'_>,
    instance_bytes: &mut Vec<u8>,
    pose_bytes: &mut Vec<u8>,
    generations: &mut PopulationGenerations,
) -> Result<PopulationAdmission, RendererError> {
    admit_population(
        SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity,
            pose_capacity,
        },
        material_table,
        population,
        instance_bytes,
        pose_bytes,
        generations,
    )
}

/// Maps a submission onto the frame flow's input set — the
/// submission adapter (device-free by construction: the repack
/// buffers are caller-owned; [`crate::Renderer::submit_frame`]
/// passes its retained F-05 buffers), so the mapping is
/// unit-testable without a GPU: the module test builds the
/// former `render_corner` entry's argument shape and asserts the
/// produced [`FrameInputs`] equals the parameter set that entry
/// constructed inline (the expectation is hand-built in the
/// test, so the proof survives the entry's S6 deletion).
///
/// Validation order — the populated entries' own sequence with the
/// R1/CA-10 and R6 corrections, and R9's shadow preflight ahead of
/// all of it: the shadow cascade over the frame's declared bounds
/// (validated, f64-repaired where the f32 arithmetic would
/// overflow, flat dimensions padded, unrepresentable output
/// refused — BEFORE anything commits), then material indices vs
/// the ATTACHED scene's table (the S2 parameter — the corner
/// routes' former `lit_scene::materials().len()` read, now the
/// handle's count), then BOTH packed halves' capacity preflights
/// (R6: the cheap count checks, ahead of the digests), then the
/// pose-index admission check, then the instance repack, then the
/// pose repack.
/// Every refusal is a typed error that leaves both repack buffers,
/// the generation/identity records, and all frame state untouched
/// (an atomic repack, never a partial buffer — and, since R1, never
/// a committed record a refused frame could hand to its own retry;
/// since R6, that guarantee covers the capacity arms too, so the
/// two halves' bytes, records, and the GPU invalidation report
/// commit together at the tail of an admission that can no longer
/// fail between them).
///
/// **P5 §3.3 (A18/R2) — the dirty-generation protocol's CPU half:**
/// both repacks are GENERATION-GATED (see
/// [`crate::proxy_instances::repack_populations_generation`]) —
/// validation always runs (the typed refusals stay per-frame), the
/// byte regeneration skips when the caller's declared generation
/// matches the retained buffer's record at the same packed
/// footprint. `generations` is the buffers' record, passed by the
/// renderer beside the buffers. On a reuse, debug and test builds
/// re-pack through the FULL-REPACK FALLBACK and byte-compare (the
/// independent reference path — a missed bump is loud; never a
/// release production frame's cost).
///
/// **T05 (strict audit IV) + R1 (D-EE-11) — the lifetime-scoped
/// identity contract beside the generation:** `generations` also
/// records each buffer's SOURCE token and CONTENT digest; a
/// submission whose token differs (a second population source
/// interleaving, the storage moved, or the per-kind partition
/// changed at a stable total) OR whose content digest diverges at a
/// would-be reuse (a recycled address presenting a dropped source's
/// exact token, or any missed in-place bump) resets that half's
/// generation record to unknown and re-admits — two live sources
/// with colliding generation spaces cannot wrongly skip, and
/// neither can a dead source's recycled addresses inherit its
/// validated generation. The pose-index admission check rides the
/// same evidence: it runs on every admitted/changed frame and skips
/// only the fully-reused between-tick frame (change-proportional
/// validation, the T18 direction). The output carries the halves'
/// regeneration report ([`PopulationRepacked`]) for the renderer's
/// stamp invalidation.
///
/// `material_table` is the attached scene's material count — the
/// population validation's bound. `0` on the layers-only shape
/// (unread there: no population path runs without a scene half).
#[allow(clippy::too_many_arguments)]
pub(crate) fn adapt_frame<'a, 'x>(
    policy: SubmissionPolicy,
    submission: &'x FrameSubmission<'a>,
    material_table: u32,
    debug_overlay: &'x [OverlayVertex],
    instance_bytes: &'x mut Vec<u8>,
    pose_bytes: &'x mut Vec<u8>,
    generations: &'x mut PopulationGenerations,
    population_store: &'x crate::population_snapshot::PopulationStore,
) -> Result<FrameInputs<'x>, RendererError> {
    let camera = submission.camera;
    let layers = &submission.layers;
    // The layers-only shape (`render_layers`'): every scene-half
    // input stays off — no corner params, no population, no shadows,
    // no sky, no post chain, no wet reflection.
    let Some(scene) = &submission.scene else {
        return Ok(FrameInputs {
            window_size: submission.output.window_size,
            view_proj: camera.view_proj,
            region_vertices: layers.world,
            foreground: layers.foreground,
            hud: layers.hud,
            debug_overlay,
            corner_params: None,
            proxy: None,
            shadowed: None,
            sky: None,
            post: false,
            wet: None,
            population_repacked: PopulationRepacked::default(),
        });
    };
    let light = scene.light;
    let eye = camera.eye;
    let view_proj = camera.view_proj;
    // R9 — THE SHADOW CASCADE PREFLIGHT: the shadow frame's bounds
    // and the light vector are validated and the cascade BUILT
    // here, ahead of the population admission's commit phase (the
    // R6 transactional discipline, extended to the shadow domain:
    // a refusal commits nothing). Before R9 the cascade was
    // constructed at the frame inputs' tail — AFTER the population
    // repacks had committed their bytes — and UNGUARDED: a
    // degenerate override (equal finite endpoints under a vertical
    // light, a legitimate planar or point scene) produced a matrix
    // with 12 nonfinite coefficients that flowed straight into the
    // recorded `ShadowFrameParams`. The bounds stay the caller's
    // per-frame declaration (a caller may move them frame to
    // frame); `shadows::try_cascade_for` itself is the total
    // constructor — it validates the light vector and the bounds'
    // finiteness and ordering, computes in f64 where the f32
    // arithmetic would overflow, pads flat dimensions by a
    // scale-appropriate margin (preserving legitimate planar
    // geometry), and refuses unrepresentable output fail-visibly.
    let shadow_cascade = match scene.shadows {
        Some(shadows) => Some((
            shadows.bias,
            crate::shadows::try_cascade_for(
                light.dir_toward_light,
                shadows.bounds.min,
                shadows.bounds.max,
            )?,
        )),
        None => None,
    };
    // The population (R7): ONE of the two sources — the
    // compatibility path's borrowed inputs (validated whole every
    // populated frame; the admission cheapened per R7 but the
    // semantics kept) or the snapshot path's renderer-retained
    // handle (no per-frame population work). Both set is an
    // ambiguous declaration (the contract's one-declaration rule);
    // neither set skips every check exactly like the unpopulated
    // entries.
    let mut population_repacked = PopulationRepacked::default();
    let proxy = match (&scene.population, scene.population_snapshot) {
        (Some(population), None) => {
            let admission = admit_population(
                policy,
                material_table,
                population,
                instance_bytes,
                pose_bytes,
                generations,
            )?;
            population_repacked = admission.repacked;
            Some(vulkan::proxy_draw::ProxyFrameUpload {
                bytes: instance_bytes.as_slice(),
                pose_bytes: pose_bytes.as_slice(),
                npc_count: population.npc.len() as u32,
                vehicle_count: population.vehicle.len() as u32,
                rain_count: population.rain.len() as u32,
                npc_material: population.npc_material,
                vehicle_material: population.vehicle_material,
                rain_material: population.rain_material,
                mode: policy.proxy_draw_mode,
                instance_generation: population.instance_generation,
                pose_generation: population.pose_generation,
                sparse: None,
            })
        }
        (None, Some(handle)) => {
            // R7 — THE SNAPSHOT PATH: the renderer-retained immutable
            // population. No validation, no digest, no repack — the
            // store validated the elements at retain and at every
            // mutation (the bounded update API), the packed halves
            // ARE the upload's bytes, and the minted revision IS the
            // identity (no borrowed caller storage exists to
            // re-prove). The material indices stay per-submit facts
            // (the attached table can change between frames).
            let snapshot = population_store.resolve(handle)?;
            let [npc_material, vehicle_material, rain_material] = snapshot.materials();
            if npc_material >= material_table
                || vehicle_material >= material_table
                || rain_material >= material_table
            {
                return Err(RendererError::Vulkan(format!(
                    "proxy material index outside the scene material table \
                     ({} materials, npc {npc_material}, vehicle {vehicle_material}, \
                     rain {rain_material})",
                    material_table
                )));
            }
            Some(vulkan::proxy_draw::ProxyFrameUpload {
                bytes: snapshot.instance_bytes(),
                pose_bytes: snapshot.pose_bytes(),
                npc_count: snapshot.npc_count(),
                vehicle_count: snapshot.vehicle_count(),
                rain_count: snapshot.rain_count(),
                npc_material,
                vehicle_material,
                rain_material,
                mode: policy.proxy_draw_mode,
                // The revision rides the generation fields (the
                // compat branch's stamps are never consumed on the
                // sparse path; the census and tests read them).
                instance_generation: snapshot.revision(),
                pose_generation: snapshot.revision(),
                sparse: Some(vulkan::proxy_draw::SparsePopulationUpload {
                    identity: snapshot.identity(),
                    revision: snapshot.revision(),
                    log: snapshot.log(),
                }),
            })
        }
        (None, None) => None,
        (Some(_), Some(_)) => {
            return Err(RendererError::Vulkan(
                "the frame declares both a borrowed population and a snapshot \
                 handle — exactly one population source per frame"
                    .into(),
            ));
        }
    };
    // The shadowed lit params (`render_corner_shadowed`'s own
    // construction, verbatim): the preflighted cascade over the
    // bounds the submission declares (R9: built and validated
    // BEFORE the population admission committed — see the preflight
    // block above), and the extended FrameParams block the
    // shadowed shader reads.
    let shadowed = shadow_cascade.map(|(bias, cascade)| {
        let [r, g, b] = light.ambient;
        vulkan::shadow_draw::ShadowFrameParams {
            view_proj,
            light_dir: [
                light.dir_toward_light[0],
                light.dir_toward_light[1],
                light.dir_toward_light[2],
                eye[0],
            ],
            light_color: [
                light.light_color[0],
                light.light_color[1],
                light.light_color[2],
                eye[1],
            ],
            ambient: [r, g, b, eye[2]],
            light_view_proj: cascade.matrix,
            shadow_control: [
                crate::shadows::SHADOW_MAP_EXTENT as f32,
                bias.constant,
                bias.slope_scale,
                0.0,
            ],
        }
    });
    // The corner FrameParams — ALWAYS on a scene-backed frame (the
    // shadowed entries pass it too: the ground re-draw needs the
    // current camera in the corner buffer regardless of the lighting
    // branch).
    let corner_params = vulkan::corner::FrameParams::new(view_proj, eye, light);
    // The sky pass's parameters (`Renderer::sky_params`'s body,
    // verbatim: the CPU-computed inverse the ray reconstruction
    // consumes).
    let sky = scene.sky.map(|frame| {
        vulkan::sky_draw::SkyFrameParams::new(
            crate::sky::mat4_inverse(&view_proj),
            frame.palette,
            frame.disc_dir,
        )
    });
    // The wet reflection's camera description (`Renderer::wet_camera`'s
    // body): the true camera plus the packed ripple uniform — packed
    // HERE from the submission's field exactly as `set_ripple_field`
    // packs the sticky one (the same pure function, the same debug
    // lane).
    let wet = scene.wet.map(|wet| vulkan::reflection_draw::WetCamera {
        view_proj,
        eye,
        light,
        ripple: crate::renderer::pack_ripple_field(wet.ripple, policy.ripple_debug),
    });
    Ok(FrameInputs {
        window_size: submission.output.window_size,
        view_proj,
        region_vertices: layers.world,
        foreground: layers.foreground,
        hud: layers.hud,
        debug_overlay,
        corner_params: Some(corner_params),
        proxy,
        shadowed,
        sky,
        post: scene.post,
        wet,
        population_repacked,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::pack_ripple_field;

    /// THE S1 EQUIVALENCE PROOF (device-free, the type-level bar):
    /// a [`FrameSubmission`] shaped exactly like the former
    /// `render_corner` entry's argument list — camera, light,
    /// window size, no population, no shadows, no dynamic layers —
    /// maps through [`adapt_frame`] onto the IDENTICAL parameter
    /// set that entry constructed inline and handed
    /// `vulkan::render_frame` (the expectation below is built from
    /// the SAME expressions the entry contained, cited per field —
    /// the proof survives the entry's S6 deletion because the
    /// expectation is hand-built here). If either side drifts,
    /// this fails. Two configurations are proven: the all-off
    /// plain frame, and the effects-on frame (sky + post + wet
    /// with a live ripple field — the state the demo carried per
    /// frame through the submission's fields where the deleted
    /// sticky setters once fed the old route).
    #[test]
    fn plain_corner_submission_maps_to_render_corner_parameter_set() {
        // The former render_corner entry's argument shape
        // (renderer.rs at its S1-era lines): a view-projection, an
        // eye, the day preset, a window size.
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let eye = [4.0, 1.7, 12.0];
        let light = crate::lit_scene::day_preset();
        let size = (1280_u32, 720_u32);
        // The renderer-level policy the entry reads from its own
        // fields: the production proxy mode, the shipped debug lane,
        // and the default population caps (P5 §1.3 — the constants).
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };

        // ---- Configuration 1: the plain all-off frame ----
        let submission = FrameSubmission {
            camera: FrameCamera {
                view_proj: matrix,
                eye,
            },
            output: OutputTarget { window_size: size },
            layers: DynamicLayers::default(),
            scene: Some(SceneFrame {
                light,
                shadows: None,
                population_snapshot: None,
                population: None,
                sky: None,
                post: false,
                wet: None,
            }),
        };
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        // The adapter's generation records (P5 §3.3): fresh — every
        // first submission repacks, exactly like the renderer's
        // construction-time state.
        let mut generations = PopulationGenerations::default();
        // The attached table's length (S2): the corner routes' own
        // bound — `lit_scene::materials().len()` (the former inline
        // read), pinned to the slice-side corner builder's table by
        // the corner_scene equality gate.
        let population_store = crate::population_snapshot::PopulationStore::new();
        let inputs = adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the plain corner submission validates");
        // The entry's own construction: the corner FrameParams,
        // empty dynamic layers, and — every effect off — no sky, no
        // post, no wet camera.
        let expected = FrameInputs {
            window_size: size,
            view_proj: matrix,
            region_vertices: &[],
            foreground: None,
            hud: &[],
            debug_overlay: &[],
            corner_params: Some(vulkan::corner::FrameParams::new(matrix, eye, light)),
            proxy: None,
            shadowed: None,
            sky: None,
            post: false,
            wet: None,
            population_repacked: PopulationRepacked::default(),
        };
        assert_eq!(
            inputs, expected,
            "the plain corner frame's full parameter set"
        );

        // ---- Configuration 2: sky + post + wet on ----
        // The effects-on frame: the entry's former sky_params and
        // wet_camera bodies read the sticky members set through the
        // deleted setters; the submission carries the same state per
        // frame. The expected values below replicate those bodies —
        // the same expressions, the same pure functions.
        let field = ripple_field();
        let sky = SkyFrame {
            palette: crate::sky::day_sky(),
            disc_dir: [-0.5, 0.707_106_77, -0.5],
        };
        let submission = FrameSubmission {
            camera: FrameCamera {
                view_proj: matrix,
                eye,
            },
            output: OutputTarget { window_size: size },
            layers: DynamicLayers::default(),
            scene: Some(SceneFrame {
                light,
                shadows: None,
                population_snapshot: None,
                population: None,
                sky: Some(sky),
                post: true,
                wet: Some(WetFrame {
                    ripple: Some(&field),
                }),
            }),
        };
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        let population_store = crate::population_snapshot::PopulationStore::new();
        let inputs = adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the sticky-on submission validates");
        let expected = FrameInputs {
            window_size: size,
            view_proj: matrix,
            region_vertices: &[],
            foreground: None,
            hud: &[],
            debug_overlay: &[],
            corner_params: Some(vulkan::corner::FrameParams::new(matrix, eye, light)),
            proxy: None,
            shadowed: None,
            // sky_params' former body: SkyFrameParams::new over the
            // CPU-computed inverse, the palette, the disc direction.
            sky: Some(vulkan::sky_draw::SkyFrameParams::new(
                crate::sky::mat4_inverse(&matrix),
                sky.palette,
                sky.disc_dir,
            )),
            post: true,
            // wet_camera's former body: the true camera and light
            // plus the ripple uniform packed exactly as the wet
            // submission path packs it (the same pure function).
            wet: Some(vulkan::reflection_draw::WetCamera {
                view_proj: matrix,
                eye,
                light,
                ripple: pack_ripple_field(Some(&field), RippleDebugMode::Off),
            }),
            population_repacked: PopulationRepacked::default(),
        };
        assert_eq!(
            inputs, expected,
            "the sticky-on corner frame's full parameter set"
        );
    }

    /// THE S2 EQUIVALENCE EXTENSION (device-free, the type-level
    /// bar): the population material validation reads the ATTACHED
    /// scene's table length — the parameter the renderer fills from
    /// the [`crate::SceneHandle`] — not a renderer-internal
    /// constant. The corner's attached value (3, pinned to
    /// `lit_scene::materials()` by the slice-side `corner_scene`
    /// equality gate) refuses index 3 with EXACTLY the populated
    /// entries' own refusal text (the S2 wording — "scene" for
    /// "corner"); a LARGER attached table accepts the same index —
    /// the boundary is the attachment's, proving the validation
    /// follows the handle.
    #[test]
    fn population_material_validation_reads_the_attached_table() {
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };
        // An empty-kind population carrying material index 3: no
        // repack work, no pose blocks — the validation is the only
        // code that runs (the index is checked regardless of kind
        // population, exactly like the entries'). The generations
        // default to 0 — the un-opted caller's always-dirty shape.
        let population = crate::renderer::ProxyPopulation {
            npc: &[],
            npc_poses: &[],
            npc_material: 3,
            vehicle: &[],
            vehicle_material: 0,
            rain: &[],
            rain_material: 0,
            instance_generation: 0,
            pose_generation: 0,
        };
        let submission = FrameSubmission {
            camera: FrameCamera {
                view_proj: matrix,
                eye: [4.0, 1.7, 12.0],
            },
            output: OutputTarget {
                window_size: (1280, 720),
            },
            layers: DynamicLayers::default(),
            scene: Some(SceneFrame {
                light,
                shadows: None,
                population_snapshot: None,
                population: Some(population),
                sky: None,
                post: false,
                wet: None,
            }),
        };
        // Against the corner's attached table (3 materials): the
        // typed refusal, the entries' own text.
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        let population_store = crate::population_snapshot::PopulationStore::new();
        let error = adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect_err("index 3 must refuse against the corner table");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert_eq!(
            text,
            "proxy material index outside the scene material table \
             (3 materials, npc 3, vehicle 0, rain 0)",
            "the entries' own refusal text (the S2 wording)"
        );
        // Against a FOUR-material attached table: the same
        // submission validates — the empty kinds repack to nothing
        // and the upload carries the (now in-table) indices.
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        let population_store = crate::population_snapshot::PopulationStore::new();
        let inputs = adapt_frame(
            policy,
            &submission,
            4,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("index 3 is inside a four-material table");
        let proxy = inputs.proxy.expect("the population maps to an upload");
        assert_eq!(proxy.npc_material, 3, "the in-table index rides through");
        assert_eq!(proxy.npc_count, 0, "the empty kinds repack to nothing");
    }

    /// The ripple fixture (renderer.rs's own test policy, verbatim):
    /// one observed kill death at a known position, one tick — one
    /// live ring, so the wet packing runs over real data (the empty
    /// field is the trivial all-zeros case).
    fn ripple_field() -> RippleField {
        let policy = engine_core::ripple::RipplePolicy {
            lifetime: 2.5,
            speed: 0.8,
            width: 0.35,
            amplitude: 1.0,
            decimation: 1,
        };
        let mut field = RippleField::new(policy).expect("the policy validates");
        assert_eq!(field.observe_death([-3.5, 1.7, 8.25]), None);
        let report = field
            .tick(1.0 / 60.0)
            .expect("the fixture dt is finite and nonnegative");
        assert_eq!(report.active, 1);
        field
    }

    /// P5 §3.3 (A18/R2) — THE ADAPTER-LEVEL GENERATION EQUIVALENCE:
    /// a fuzzed (generation, population) sequence maps through the
    /// generation-gated adapter onto BYTE-IDENTICAL repack buffers
    /// to the always-repack path — the same-generation submissions
    /// reuse (nothing regenerated), the bumped submissions repack,
    /// and the generation-0 submissions (today's behavior) repack
    /// every frame regardless. The oracle runs the SAME sequence
    /// through the generations zeroed (the un-opted shape — the
    /// full-repack fallback), comparing both buffers after every
    /// frame. This is the CPU half of the §3.5 oracle harness (the
    /// write half lives in `vulkan::frame`'s stamp tests).
    #[test]
    fn generation_gated_adaptation_matches_the_always_repack_oracle() {
        use crate::animation::{
            HUMANOID_JOINTS, JointPose, compose_joint_matrices, humanoid_skeleton, rest_pose_block,
            skin_matrices,
        };
        use crate::proxy_instances::{InstanceTransform, ProxyInstance};
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };
        // The population fixture: two npcs (one rest, one walking),
        // advanced by a deterministic pseudo-random walk — the shape
        // a render-then-step crowd drives (ticks bump, between-tick
        // frames do not).
        let rest = rest_pose_block();
        let skeleton = humanoid_skeleton();
        let walker_at = |turn: i16| {
            let mut pose = [JointPose {
                delta_pos: [0.0; 3],
                delta_turns: [0; 3],
            }; HUMANOID_JOINTS];
            pose[7].delta_turns = [turn, 0, 0];
            let joint_worlds = compose_joint_matrices(&skeleton, &pose);
            skin_matrices(&joint_worlds, &skeleton)
        };
        let mut instances = vec![
            ProxyInstance {
                transform: InstanceTransform {
                    pos: [1.0, 0.02, -2.0],
                    turn: 1000,
                    scale: 1.0,
                },
                tint: [0.9, 0.9, 0.9],
                alpha: 1.0,
                pose_index: 0,
            },
            ProxyInstance {
                transform: InstanceTransform {
                    pos: [-3.0, 0.02, 4.0],
                    turn: 40000,
                    scale: 1.0,
                },
                tint: [0.8, 0.6, 0.5],
                alpha: 1.0,
                pose_index: 1,
            },
        ];
        let mut poses = vec![rest, walker_at(9000)];
        // The gated state (what the renderer owns) and the oracle
        // state (the same buffers driven always-dirty).
        let mut gated_bytes = Vec::new();
        let mut gated_poses = Vec::new();
        let mut generations = PopulationGenerations::default();
        let mut oracle_bytes = Vec::new();
        let mut oracle_poses = Vec::new();
        let mut oracle_generations = PopulationGenerations::default();
        let mut rng: u64 = 0x243F_6A88_85A3_08D3;
        let mut instance_generation = 1_u64;
        let mut pose_generation = 1_u64;
        // The submission builder: a local fn (a closure cannot
        // express the shared parameter lifetime), taking the
        // population slices as parameters so the same construction
        // serves the gated path, the always-dirty oracle, and the
        // same-generation resubmission after the sequence.
        fn build<'a>(
            instances: &'a [ProxyInstance],
            poses: &'a [[[[f32; 4]; 4]; crate::animation::HUMANOID_JOINTS]],
            instance_generation: u64,
            pose_generation: u64,
            matrix: [[f32; 4]; 4],
            light: crate::lit_scene::LightParams,
        ) -> FrameSubmission<'a> {
            FrameSubmission {
                camera: FrameCamera {
                    view_proj: matrix,
                    eye: [4.0, 1.7, 12.0],
                },
                output: OutputTarget {
                    window_size: (1280, 720),
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light,
                    shadows: None,
                    population_snapshot: None,
                    population: Some(crate::renderer::ProxyPopulation {
                        npc: instances,
                        npc_poses: poses,
                        npc_material: 0,
                        vehicle: &[],
                        vehicle_material: 0,
                        rain: &[],
                        rain_material: 0,
                        instance_generation,
                        pose_generation,
                    }),
                    sky: None,
                    post: false,
                    wet: None,
                }),
            }
        }
        for frame in 0..16_u64 {
            rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let bump_instances = frame % 3 == 0;
            let bump_poses = frame % 2 == 0;
            if bump_instances {
                instance_generation += 1;
                instances[0].transform.pos[0] += (rng % 100) as f32 * 0.01;
            }
            if bump_poses {
                pose_generation += 1;
                poses[1] = walker_at(((rng >> 16) % 16_384) as i16);
            }
            // The gated path (the renderer's own state threading).
            let gated_submission = build(
                &instances,
                &poses,
                instance_generation,
                pose_generation,
                matrix,
                light,
            );
            let population_store = crate::population_snapshot::PopulationStore::new();
            let inputs = adapt_frame(
                policy,
                &gated_submission,
                3,
                &[],
                &mut gated_bytes,
                &mut gated_poses,
                &mut generations,
                &population_store,
            )
            .expect("the gated submission validates");
            // The oracle path: the SAME population declared
            // always-dirty (generation 0) — the full-repack
            // fallback, today's behavior.
            let oracle_submission = build(&instances, &poses, 0, 0, matrix, light);
            let population_store = crate::population_snapshot::PopulationStore::new();
            let oracle = adapt_frame(
                policy,
                &oracle_submission,
                3,
                &[],
                &mut oracle_bytes,
                &mut oracle_poses,
                &mut oracle_generations,
                &population_store,
            )
            .expect("the oracle submission validates");
            // The scalar facts first (the FrameInputs borrow the
            // repack buffers — extracting the plain values ends
            // those borrows before the buffer comparison).
            let gated_facts = inputs.proxy.map(|upload| {
                (
                    upload.npc_count,
                    upload.rain_count,
                    upload.instance_generation,
                    upload.pose_generation,
                )
            });
            let oracle_facts = oracle
                .proxy
                .map(|upload| (upload.npc_count, upload.rain_count));
            assert_eq!(
                gated_bytes, oracle_bytes,
                "frame {frame}: the instance bytes"
            );
            assert_eq!(gated_poses, oracle_poses, "frame {frame}: the pose bytes");
            let (gated_npc, gated_rain, gated_instance_gen, gated_pose_gen) =
                gated_facts.expect("the gated frame is populated");
            let (oracle_npc, oracle_rain) = oracle_facts.expect("the oracle frame is populated");
            assert_eq!(
                (gated_npc, gated_rain),
                (oracle_npc, oracle_rain),
                "frame {frame}: the mapped counts agree"
            );
            assert_eq!(
                gated_instance_gen, instance_generation,
                "frame {frame}: the declared generation rides the upload"
            );
            assert_eq!(
                gated_pose_gen, pose_generation,
                "frame {frame}: the declared pose generation rides the upload"
            );
        }
        // After the sequence the gated records hold the LAST
        // declared generations, and a same-generation resubmission
        // reuses (nothing regenerated — the between-tick shape).
        let before = gated_bytes.clone();
        let pose_before = gated_poses.clone();
        let resubmission = build(
            &instances,
            &poses,
            instance_generation,
            pose_generation,
            matrix,
            light,
        );
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &resubmission,
            3,
            &[],
            &mut gated_bytes,
            &mut gated_poses,
            &mut generations,
            &population_store,
        )
        .expect("the same-generation resubmission validates");
        assert_eq!(gated_bytes, before, "the reuse regenerated nothing");
        assert_eq!(gated_poses, pose_before);
        assert_eq!(
            (generations.instance, generations.pose),
            (instance_generation, pose_generation),
            "the records hold the declared generations"
        );
    }

    /// T05 (strict audit IV) — THE ADAPTER-LEVEL COLLISION WITNESS:
    /// two population SOURCES with colliding generation spaces (each
    /// an independently owned crowd whose counters start at 1 — the
    /// audit's exact scenario, `corner_demo`'s shape submitted by a
    /// second owner) submit in succession at the SAME nonzero
    /// generation with the SAME per-kind counts and DIFFERENT
    /// content. The raw-generation CPU gate alone returns Reused and
    /// the retained buffer keeps the FIRST source's bytes — in
    /// debug/test the missed-bump verify panics on exactly this
    /// (RED WITNESS: this test's pre-fix failure IS that panic), and
    /// in a release production frame nothing catches it: the GPU
    /// draws the wrong crowd. The identity contract (the source
    /// records beside the generation) must make the second source
    /// RE-ADMIT: repack, and the retained bytes become source B's.
    #[test]
    fn colliding_generation_spaces_re_admit_the_second_source() {
        use crate::animation::{HUMANOID_JOINTS, rest_pose_block};
        use crate::proxy_instances::{InstanceTransform, ProxyInstance, repack_populations};
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };
        // Two sources' instance lists — same per-kind counts (2 npc,
        // 1 vehicle), different content, separately owned storage.
        let instance = |x: f32, y: f32, turn: u16, tint: [f32; 3]| ProxyInstance {
            transform: InstanceTransform {
                pos: [x, 0.02, y],
                turn,
                scale: 1.0,
            },
            tint,
            alpha: 1.0,
            pose_index: 0,
        };
        let source_a = vec![
            instance(1.0, -2.0, 1000, [0.9, 0.9, 0.9]),
            instance(-3.0, 4.0, 40000, [0.8, 0.6, 0.5]),
            instance(7.0, 1.0, 8192, [0.2, 0.4, 0.9]),
        ];
        let source_b = vec![
            instance(12.0, 5.0, 2000, [0.1, 0.9, 0.3]),
            instance(-8.0, -6.0, 30000, [0.5, 0.5, 0.1]),
            instance(9.0, 3.0, 4096, [0.3, 0.2, 0.7]),
        ];
        // Each source's own pose palette (the same rest content —
        // the instance half is this witness's subject).
        let poses_a: Vec<[[[f32; 4]; 4]; HUMANOID_JOINTS]> =
            vec![rest_pose_block(), rest_pose_block()];
        let poses_b: Vec<[[[f32; 4]; 4]; HUMANOID_JOINTS]> =
            vec![rest_pose_block(), rest_pose_block()];
        // The submission builder: a local fn (a closure cannot
        // express the shared parameter lifetime — the fuzz test's
        // own note), taking the population slices as parameters so
        // the same construction serves both sources and the stable
        // resubmission.
        fn build<'a>(
            instances: &'a [ProxyInstance],
            poses: &'a [[[[f32; 4]; 4]; HUMANOID_JOINTS]],
            matrix: [[f32; 4]; 4],
            light: crate::lit_scene::LightParams,
        ) -> FrameSubmission<'a> {
            FrameSubmission {
                camera: FrameCamera {
                    view_proj: matrix,
                    eye: [4.0, 1.7, 12.0],
                },
                output: OutputTarget {
                    window_size: (1280, 720),
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light,
                    shadows: None,
                    population_snapshot: None,
                    population: Some(crate::renderer::ProxyPopulation {
                        npc: &instances[..2],
                        npc_poses: poses,
                        npc_material: 0,
                        vehicle: &instances[2..],
                        vehicle_material: 0,
                        rain: &[],
                        rain_material: 0,
                        instance_generation: 5,
                        pose_generation: 5,
                    }),
                    sky: None,
                    post: false,
                    wet: None,
                }),
            }
        }
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        // Source A admitted at generation 5.
        let submission_a = build(&source_a, &poses_a, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission_a,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("source A validates and admits");
        let a_bytes = instance_bytes.clone();
        // Source B — its OWN generation space, also at 5, the same
        // counts, different content — must RE-ADMIT (repack), not
        // reuse A's bytes. Pre-fix this is the RED arm: the raw gate
        // reuses and the debug missed-bump verify panics (MISSED
        // BUMP) — the release shape would silently draw A's crowd.
        let submission_b = build(&source_b, &poses_b, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission_b,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("source B re-admits through the identity contract");
        let mut b_expected = Vec::new();
        repack_populations(&mut b_expected, &source_b[..2], &source_b[2..], &[]).unwrap();
        assert_eq!(
            instance_bytes, b_expected,
            "the retained bytes are source B's, not A's stale crowd"
        );
        assert_ne!(instance_bytes, a_bytes);
        // And the new source's between-tick frames keep their R2
        // reuse (the identity layer must not over-fire): a second B
        // submission at the same generation reuses byte-identically.
        let submission_b_again = build(&source_b, &poses_b, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission_b_again,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("source B's stable resubmission validates");
        assert_eq!(instance_bytes, b_expected, "the reuse regenerated nothing");
    }

    /// R1 (D-EE-11, Arm A) — THE ADDRESS-RECYCLING WITNESS (the T05
    /// token's documented residual): source A is admitted at
    /// generation 5 and DROPPED; source B — a different population
    /// whose Vec lands at A's EXACT recycled addresses (the
    /// deterministic harness: two same-layout allocations with an
    /// explicit drop between; the immediate same-size realloc is the
    /// allocator's observed behavior on this platform) — submits at
    /// its own colliding generation 5 with the same per-kind counts
    /// and DIFFERENT content. The pointer-derived token alone cannot
    /// distinguish the sources (that is the documented residual);
    /// the lifetime-scoped identity beside it must: B RE-ADMITS and
    /// the retained bytes become B's. Pre-fix this is the RED arm —
    /// the recycled token matched, the raw gate reused A's bytes,
    /// and the missed-bump verify panicked (the red run's captured
    /// panic is itself the proof the recycling presented A's token);
    /// in a release production frame the same state rendered A's
    /// stale crowd silently.
    #[test]
    fn recycled_address_cannot_inherit_a_prior_sources_generation() {
        use crate::animation::{HUMANOID_JOINTS, rest_pose_block};
        use crate::proxy_instances::{
            InstanceSourceToken, InstanceTransform, ProxyInstance, repack_populations,
        };
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };
        let instance = |x: f32, y: f32, turn: u16, tint: [f32; 3]| ProxyInstance {
            transform: InstanceTransform {
                pos: [x, 0.02, y],
                turn,
                scale: 1.0,
            },
            tint,
            alpha: 1.0,
            pose_index: 0,
        };
        // The stable pose palette — this witness's subject is the
        // instance half, so the pose source stays LIVE and unchanged
        // (its own half keeps its honest reuse throughout).
        let poses: Vec<[[[f32; 4]; 4]; HUMANOID_JOINTS]> =
            vec![rest_pose_block(), rest_pose_block()];
        fn build<'a>(
            instances: &'a [ProxyInstance],
            poses: &'a [[[[f32; 4]; 4]; HUMANOID_JOINTS]],
            matrix: [[f32; 4]; 4],
            light: crate::lit_scene::LightParams,
        ) -> FrameSubmission<'a> {
            FrameSubmission {
                camera: FrameCamera {
                    view_proj: matrix,
                    eye: [4.0, 1.7, 12.0],
                },
                output: OutputTarget {
                    window_size: (1280, 720),
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light,
                    shadows: None,
                    population_snapshot: None,
                    population: Some(crate::renderer::ProxyPopulation {
                        npc: &instances[..2],
                        npc_poses: poses,
                        npc_material: 0,
                        vehicle: &instances[2..],
                        vehicle_material: 0,
                        rain: &[],
                        rain_material: 0,
                        instance_generation: 5,
                        pose_generation: 5,
                    }),
                    sky: None,
                    post: false,
                    wet: None,
                }),
            }
        }
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        let mut a_packed = Vec::new();
        let a_token;
        {
            let source_a = vec![
                instance(1.0, -2.0, 1000, [0.9, 0.9, 0.9]),
                instance(-3.0, 4.0, 40000, [0.8, 0.6, 0.5]),
                instance(7.0, 1.0, 8192, [0.2, 0.4, 0.9]),
            ];
            let submission_a = build(&source_a, &poses, matrix, light);
            let population_store = crate::population_snapshot::PopulationStore::new();
            adapt_frame(
                policy,
                &submission_a,
                3,
                &[],
                &mut instance_bytes,
                &mut pose_bytes,
                &mut generations,
                &population_store,
            )
            .expect("source A validates and admits");
            repack_populations(&mut a_packed, &source_a[..2], &source_a[2..], &[]).unwrap();
            a_token = InstanceSourceToken::of(&source_a[..2], &source_a[2..], &[]);
        }
        // source_a is DROPPED here — its 3-instance heap block returns
        // to the allocator, and the immediate same-layout allocation
        // below lands at the exact same addresses on this platform's
        // allocator (the recycling the token cannot see).
        let source_b = vec![
            instance(12.0, 5.0, 2000, [0.1, 0.9, 0.3]),
            instance(-8.0, -6.0, 30000, [0.5, 0.5, 0.1]),
            instance(9.0, 3.0, 4096, [0.3, 0.2, 0.7]),
        ];
        let b_token = InstanceSourceToken::of(&source_b[..2], &source_b[2..], &[]);
        let recycled = a_token == b_token;
        let submission_b = build(&source_b, &poses, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission_b,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("source B re-admits through the lifetime-scoped identity");
        let mut b_expected = Vec::new();
        repack_populations(&mut b_expected, &source_b[..2], &source_b[2..], &[]).unwrap();
        assert_eq!(
            instance_bytes, b_expected,
            "the retained bytes are source B's, never A's stale crowd \
             (the allocator recycled A's exact addresses: {recycled})"
        );
        assert_ne!(instance_bytes, a_packed);
        // B's between-tick frames keep the R2 reuse (the composed
        // identity must not over-fire on the new source's stable
        // frames).
        let submission_b_again = build(&source_b, &poses, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission_b_again,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("source B's stable resubmission validates");
        assert_eq!(instance_bytes, b_expected, "the reuse regenerated nothing");
    }

    /// R1 — THE CONTENT-DIGEST ROAD, deterministic (no allocator
    /// cooperation): the SAME source storage (the token matches),
    /// the SAME generation, the content CHANGED in place — the
    /// missed-bump shape, and exactly the state a recycled address
    /// presents under a matching token. This is the release-side
    /// hazard T05 documented as its narrow trade (risk 3: a missed
    /// in-place bump renders stale in release; only the debug verify
    /// panicked); the lifetime-scoped identity closes it: the
    /// recorded content digest diverges, the half re-admits, and the
    /// retained bytes are the CURRENT population's. Pre-fix RED: the
    /// raw gate reused and the missed-bump verify panicked here.
    #[test]
    fn missed_bump_at_a_matching_token_re_admits_through_the_content_digest() {
        use crate::animation::{HUMANOID_JOINTS, rest_pose_block};
        use crate::proxy_instances::{InstanceTransform, ProxyInstance, repack_populations};
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };
        let instance = |x: f32, y: f32, turn: u16, tint: [f32; 3]| ProxyInstance {
            transform: InstanceTransform {
                pos: [x, 0.02, y],
                turn,
                scale: 1.0,
            },
            tint,
            alpha: 1.0,
            pose_index: 0,
        };
        let poses: Vec<[[[f32; 4]; 4]; HUMANOID_JOINTS]> =
            vec![rest_pose_block(), rest_pose_block()];
        fn build<'a>(
            instances: &'a [ProxyInstance],
            poses: &'a [[[[f32; 4]; 4]; HUMANOID_JOINTS]],
            matrix: [[f32; 4]; 4],
            light: crate::lit_scene::LightParams,
        ) -> FrameSubmission<'a> {
            FrameSubmission {
                camera: FrameCamera {
                    view_proj: matrix,
                    eye: [4.0, 1.7, 12.0],
                },
                output: OutputTarget {
                    window_size: (1280, 720),
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light,
                    shadows: None,
                    population_snapshot: None,
                    population: Some(crate::renderer::ProxyPopulation {
                        npc: &instances[..2],
                        npc_poses: poses,
                        npc_material: 0,
                        vehicle: &instances[2..],
                        vehicle_material: 0,
                        rain: &[],
                        rain_material: 0,
                        instance_generation: 5,
                        pose_generation: 5,
                    }),
                    sky: None,
                    post: false,
                    wet: None,
                }),
            }
        }
        let mut source = vec![
            instance(1.0, -2.0, 1000, [0.9, 0.9, 0.9]),
            instance(-3.0, 4.0, 40000, [0.8, 0.6, 0.5]),
            instance(7.0, 1.0, 8192, [0.2, 0.4, 0.9]),
        ];
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        let submission = build(&source, &poses, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the population admits at generation 5");
        let admitted = instance_bytes.clone();
        // THE MISSED BUMP: the content changes in place, the declared
        // generation does not — the token still matches (same
        // storage, same counts), so only the content identity can
        // catch it.
        source[1].transform.pos[0] += 9.0;
        source[1].tint = [0.3, 0.3, 0.3];
        let submission = build(&source, &poses, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the diverged content re-admits through the content digest");
        let mut expected = Vec::new();
        repack_populations(&mut expected, &source[..2], &source[2..], &[]).unwrap();
        assert_eq!(
            instance_bytes, expected,
            "the retained bytes are the CURRENT population's, never the stale ones"
        );
        assert_ne!(instance_bytes, admitted);
        // The now-honest between-tick frame keeps its R2 reuse.
        let submission = build(&source, &poses, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the stable resubmission validates");
        assert_eq!(instance_bytes, expected, "the reuse regenerated nothing");
    }

    /// R1 — THE POSE HALF'S DIGEST ROAD: the same pose storage (the
    /// pose token matches), the same pose generation, but the
    /// evaluated blocks changed in place (the pose-side missed bump —
    /// and the exact shape a recycled pose source presents). The
    /// pose half's recorded content digest diverges → re-admit → the
    /// retained pose bytes are the CURRENT blocks'; the instance
    /// half (unchanged, honestly declared) keeps its reuse through
    /// the same frames. Pre-fix RED: the raw pose gate reused and
    /// the pose missed-bump verify panicked here.
    #[test]
    fn pose_missed_bump_at_a_matching_token_re_admits() {
        use crate::animation::{
            HUMANOID_JOINTS, JointPose, compose_joint_matrices, humanoid_skeleton, rest_pose_block,
            skin_matrices,
        };
        use crate::proxy_instances::{InstanceTransform, ProxyInstance};
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };
        let skeleton = humanoid_skeleton();
        let walker_at = |turn: i16| {
            let mut pose = [JointPose {
                delta_pos: [0.0; 3],
                delta_turns: [0; 3],
            }; HUMANOID_JOINTS];
            pose[7].delta_turns = [turn, 0, 0];
            let joint_worlds = compose_joint_matrices(&skeleton, &pose);
            skin_matrices(&joint_worlds, &skeleton)
        };
        let instance = |x: f32, y: f32, turn: u16, pose_index: u32| ProxyInstance {
            transform: InstanceTransform {
                pos: [x, 0.02, y],
                turn,
                scale: 1.0,
            },
            tint: [0.8, 0.7, 0.6],
            alpha: 1.0,
            pose_index,
        };
        let instances = vec![
            instance(1.0, -2.0, 1000, 0),
            instance(-3.0, 4.0, 40000, 1),
            instance(7.0, 1.0, 8192, 0),
        ];
        fn build<'a>(
            instances: &'a [ProxyInstance],
            poses: &'a [[[[f32; 4]; 4]; HUMANOID_JOINTS]],
            matrix: [[f32; 4]; 4],
            light: crate::lit_scene::LightParams,
        ) -> FrameSubmission<'a> {
            FrameSubmission {
                camera: FrameCamera {
                    view_proj: matrix,
                    eye: [4.0, 1.7, 12.0],
                },
                output: OutputTarget {
                    window_size: (1280, 720),
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light,
                    shadows: None,
                    population_snapshot: None,
                    population: Some(crate::renderer::ProxyPopulation {
                        npc: &instances[..2],
                        npc_poses: poses,
                        npc_material: 0,
                        vehicle: &instances[2..],
                        vehicle_material: 0,
                        rain: &[],
                        rain_material: 0,
                        instance_generation: 5,
                        pose_generation: 5,
                    }),
                    sky: None,
                    post: false,
                    wet: None,
                }),
            }
        }
        let mut poses = vec![rest_pose_block(), walker_at(9000)];
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        let submission = build(&instances, &poses, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the population admits at generation 5");
        let admitted = pose_bytes.clone();
        // THE POSE-SIDE MISSED BUMP: the evaluated blocks change in
        // place, the declared pose generation does not.
        poses[1] = walker_at(-9000);
        let submission = build(&instances, &poses, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the diverged pose content re-admits through the content digest");
        let mut expected = Vec::new();
        crate::animation::repack_poses(&mut expected, &poses).unwrap();
        assert_eq!(
            pose_bytes, expected,
            "the retained pose bytes are the CURRENT blocks', never the stale ones"
        );
        assert_ne!(pose_bytes, admitted);
        // The now-honest between-tick frame keeps its R2 reuse.
        let submission = build(&instances, &poses, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the stable resubmission validates");
        assert_eq!(pose_bytes, expected, "the reuse regenerated nothing");
    }

    /// R1 (D-EE-11, Arm B) — THE SUBMISSION-ORDERING WITNESS (the
    /// reviewer's regression hypothesis): an INVALID changed
    /// instance population (a bumped generation 6 whose npc carries
    /// an out-of-range pose index — field-valid, so the instance
    /// repack itself succeeds), an UNCHANGED pose source and
    /// generation, an initial refusal (the pose-index admission
    /// rejects), then an IDENTICAL retry. Pre-fix RED: the instance
    /// repack ran BEFORE the pose-index check, so the refused frame
    /// had already COMMITTED `generations.instance = 6` and the
    /// repacked `instance_bytes` — the identical retry then computed
    /// `full_reuse = true` against the record the REFUSAL
    /// established, the pose-index check was SKIPPED, and the
    /// identical invalid population ADMITTED (an out-of-range GPU
    /// pose-block read). An unsuccessful admission must not
    /// establish a reusable validated generation. Post-fix (the
    /// CA-10 deferred-commit discipline): the pose-index check runs
    /// BEFORE any buffer or record mutation, the refusal leaves the
    /// prior validated state fully intact, identical retries refuse
    /// identically, and the caller's FIXED population (valid
    /// indices, the same generation 6) admits cleanly.
    #[test]
    fn an_unsuccessful_admission_leaves_no_reusable_validated_generation() {
        use crate::animation::{HUMANOID_JOINTS, rest_pose_block};
        use crate::proxy_instances::{InstanceTransform, ProxyInstance, repack_populations};
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };
        let instance = |x: f32, y: f32, turn: u16, pose_index: u32| ProxyInstance {
            transform: InstanceTransform {
                pos: [x, 0.02, y],
                turn,
                scale: 1.0,
            },
            tint: [0.8, 0.7, 0.6],
            alpha: 1.0,
            pose_index,
        };
        let poses: Vec<[[[f32; 4]; 4]; HUMANOID_JOINTS]> =
            vec![rest_pose_block(), rest_pose_block()];
        fn build<'a>(
            instances: &'a [ProxyInstance],
            poses: &'a [[[[f32; 4]; 4]; HUMANOID_JOINTS]],
            instance_generation: u64,
            pose_generation: u64,
            matrix: [[f32; 4]; 4],
            light: crate::lit_scene::LightParams,
        ) -> FrameSubmission<'a> {
            FrameSubmission {
                camera: FrameCamera {
                    view_proj: matrix,
                    eye: [4.0, 1.7, 12.0],
                },
                output: OutputTarget {
                    window_size: (1280, 720),
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light,
                    shadows: None,
                    population_snapshot: None,
                    population: Some(crate::renderer::ProxyPopulation {
                        npc: &instances[..2],
                        npc_poses: poses,
                        npc_material: 0,
                        vehicle: &instances[2..],
                        vehicle_material: 0,
                        rain: &[],
                        rain_material: 0,
                        instance_generation,
                        pose_generation,
                    }),
                    sky: None,
                    post: false,
                    wet: None,
                }),
            }
        }
        let mut source = vec![
            instance(1.0, -2.0, 1000, 0),
            instance(-3.0, 4.0, 40000, 1),
            instance(7.0, 1.0, 8192, 0),
        ];
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        // The honest history: the source is admitted at instance
        // generation 5 / pose generation 3 with VALID indices.
        let submission = build(&source, &poses, 5, 3, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the valid population admits");
        let admitted_bytes = instance_bytes.clone();
        let admitted_digest = generations.instance_digest;
        assert_eq!(generations.instance, 5);
        // THE INVALID CHANGED POPULATION: the content moves (pos and
        // the npc's pose index), the generation honestly bumps to 6,
        // but npc[0]'s pose index now falls outside the 2 supplied
        // blocks — the pose-index admission must refuse, and the
        // refusal must leave the prior validated state intact.
        source[0].transform.pos[0] += 4.0;
        source[0].pose_index = 9;
        let submission = build(&source, &poses, 6, 3, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        let error = adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect_err("the out-of-range pose index refuses");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert_eq!(
            text,
            "a npc pose index falls outside the supplied pose blocks \
              (2 blocks, highest index 9)"
        );
        // CA-10: nothing was committed by the refused frame — the
        // records still vouch for exactly the PRIOR validated state.
        assert_eq!(
            generations.instance, 5,
            "an unsuccessful admission must not advance the record"
        );
        assert_eq!(
            generations.instance_digest, admitted_digest,
            "an unsuccessful admission must not commit new content"
        );
        assert_eq!(
            instance_bytes, admitted_bytes,
            "an unsuccessful admission must not touch the retained bytes"
        );
        // THE IDENTICAL RETRY: same population, same generations —
        // it must refuse IDENTICALLY (pre-fix RED: the refused frame
        // had already established the reusable record, the retry's
        // full_reuse skipped the check, and this expect panicked).
        let submission = build(&source, &poses, 6, 3, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        let retry_error = adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect_err(
            "the identical retry refuses identically — a refused \
                 frame must not have established a validated generation",
        );
        assert_eq!(
            format!("{retry_error:?}"),
            format!("{error:?}"),
            "the retry's refusal is the same refusal"
        );
        assert_eq!(generations.instance, 5);
        assert_eq!(instance_bytes, admitted_bytes);
        // THE CALLER'S FIX: the pose index returns in range at the
        // SAME bumped generation 6 — the admission now succeeds, the
        // repack runs, and the records advance WITH the success.
        source[0].pose_index = 1;
        let submission = build(&source, &poses, 6, 3, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the fixed population admits at generation 6");
        let mut expected = Vec::new();
        repack_populations(&mut expected, &source[..2], &source[2..], &[]).unwrap();
        assert_eq!(instance_bytes, expected);
        assert_eq!(generations.instance, 6, "the success commits the record");
        // And the fixed population's between-tick frame keeps its
        // R2 reuse (the CA-10 discipline costs nothing on the happy
        // path).
        let submission = build(&source, &poses, 6, 3, matrix, light);
        let population_store = crate::population_snapshot::PopulationStore::new();
        adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the stable resubmission validates");
        assert_eq!(instance_bytes, expected, "the reuse regenerated nothing");
        assert_eq!(generations.instance, 6);
    }

    /// R6 — THE POSE-CAPACITY TRANSACTION WITNESS (the audit's
    /// executed CPU half, committed as the regression): population A
    /// admitted at caller generations (ia, pa); population B — a
    /// DIFFERENT same-count source at its OWN generations (ib, pb)
    /// — submits with MORE pose blocks than the configured limit
    /// (the one-block limit here) but VALID instance pose indices
    /// against the blocks it supplies, so every fallible input
    /// check except the pose-capacity bound passes; the corrected
    /// retry submits B's UNCHANGED instance storage with fewer
    /// valid poses. Pre-fix RED: the instance repack ran BEFORE the
    /// pose repack's capacity check, so the refused frame had
    /// already committed B's instance bytes, source token,
    /// generation record, and content digest — the corrected retry
    /// then found its own B bytes as "reused" (same token, same
    /// generation, same footprint, same digest) and reported NO
    /// instance repack: the missing invalidation signal toward the
    /// GPU's slot stamps, where a slot still vouching A at the
    /// colliding generation could skip B's upload and render A's
    /// transforms/tints beside B's pose data. Post-fix (the R6
    /// transactional admission): both capacity bounds preflight
    /// BEFORE any digest, record, or buffer byte is touched, the
    /// refusal commits NOTHING (the prior validated state survives
    /// whole), and the corrected retry REPACKS the instance half —
    /// the always-upload-B oracle's bytes. Run at the audit's
    /// colliding shape (both sources at generation 1) and at
    /// distinct caller generations: the transaction property is
    /// generation-independent.
    #[test]
    fn a_pose_capacity_refusal_commits_neither_half_of_the_admission() {
        use crate::animation::rest_pose_block;
        use crate::proxy_instances::{InstanceTransform, ProxyInstance, repack_populations};
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let instance = |x: f32, y: f32, turn: u16, tint: [f32; 3], pose_index: u32| ProxyInstance {
            transform: InstanceTransform {
                pos: [x, 0.02, y],
                turn,
                scale: 1.0,
            },
            tint,
            alpha: 1.0,
            pose_index,
        };
        fn build<'a>(
            instances: &'a [ProxyInstance],
            poses: &'a [[[[f32; 4]; 4]; crate::animation::HUMANOID_JOINTS]],
            instance_generation: u64,
            pose_generation: u64,
            matrix: [[f32; 4]; 4],
            light: crate::lit_scene::LightParams,
        ) -> FrameSubmission<'a> {
            FrameSubmission {
                camera: FrameCamera {
                    view_proj: matrix,
                    eye: [4.0, 1.7, 12.0],
                },
                output: OutputTarget {
                    window_size: (1280, 720),
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light,
                    shadows: None,
                    population_snapshot: None,
                    population: Some(crate::renderer::ProxyPopulation {
                        npc: &instances[..2],
                        npc_poses: poses,
                        npc_material: 0,
                        vehicle: &instances[2..],
                        vehicle_material: 0,
                        rain: &[],
                        rain_material: 0,
                        instance_generation,
                        pose_generation,
                    }),
                    sky: None,
                    post: false,
                    wet: None,
                }),
            }
        }
        // THE ONE-BLOCK POSE LIMIT (the audit's acceptance shape):
        // B's two-block palette is legal input, wrongly SIZED for
        // the configured budget — the exact half that must refuse
        // before the instance half commits anything.
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: 1,
        };
        let sequence = |a: (u64, u64), b: (u64, u64)| {
            let mut instance_bytes = Vec::new();
            let mut pose_bytes = Vec::new();
            let mut generations = PopulationGenerations::default();
            // Population A: 2 npc + 1 vehicle, all pose indices 0,
            // ONE rest block — admitted at A's own generations.
            let source_a = vec![
                instance(1.0, -2.0, 1000, [0.9, 0.9, 0.9], 0),
                instance(-3.0, 4.0, 40000, [0.8, 0.6, 0.5], 0),
                instance(7.0, 1.0, 8192, [0.2, 0.4, 0.9], 0),
            ];
            let poses_a = vec![rest_pose_block()];
            let submission = build(&source_a, &poses_a, a.0, a.1, matrix, light);
            let population_store = crate::population_snapshot::PopulationStore::new();
            adapt_frame(
                policy,
                &submission,
                3,
                &[],
                &mut instance_bytes,
                &mut pose_bytes,
                &mut generations,
                &population_store,
            )
            .expect("population A admits and warms the records");
            let admitted_instance_bytes = instance_bytes.clone();
            let admitted_pose_bytes = pose_bytes.clone();
            // Population B: the SAME per-kind counts (the same-size
            // collision shape), different transforms/tints, all pose
            // indices 0 — VALID against the two blocks it supplies
            // (and against the one block the corrected retry will).
            let source_b = vec![
                instance(2.5, -1.0, 2000, [0.1, 0.9, 0.3], 0),
                instance(-1.5, 3.0, 8100, [0.9, 0.2, 0.8], 0),
                instance(5.0, 2.0, 4096, [0.5, 0.5, 0.1], 0),
            ];
            let shifted = {
                let mut block = rest_pose_block();
                block[0][0][3] += 0.5;
                block
            };
            // THE OVER-LIMIT PALETTE: two legal blocks against the
            // one-block budget (block 1 supplied but unreferenced —
            // the indices stay valid, isolating the capacity arm).
            let poses_b_over = vec![rest_pose_block(), shifted];
            let submission = build(&source_b, &poses_b_over, b.0, b.1, matrix, light);
            let population_store = crate::population_snapshot::PopulationStore::new();
            let error = adapt_frame(
                policy,
                &submission,
                3,
                &[],
                &mut instance_bytes,
                &mut pose_bytes,
                &mut generations,
                &population_store,
            )
            .expect_err("the over-limit pose palette refuses");
            let RendererError::PosePack(crate::animation::PosePackError::Capacity {
                capacity,
                requested,
            }) = &error
            else {
                panic!("the refusal is the pose-capacity typed error: {error:?}");
            };
            assert_eq!(
                (*capacity, *requested),
                (1, 2),
                "the audit's executed witness: PosePack(Capacity {{ capacity: 1, \
                      requested: 2 }})"
            );
            // THE TRANSACTION: the refusal committed NOTHING — every
            // record and buffer still vouches for exactly A. Pre-fix
            // RED: the instance half had already moved to B (bytes,
            // token, generation, digest) and the pose half's identity
            // record had already reset — the half-committed admission
            // this finding is about.
            assert_eq!(
                generations.instance, a.0,
                "an unsuccessful admission must not advance the instance record"
            );
            assert_eq!(
                generations.instance_source,
                crate::proxy_instances::InstanceSourceToken::of(
                    &source_a[..2],
                    &source_a[2..],
                    &[]
                ),
                "an unsuccessful admission must not commit B's instance token"
            );
            assert_eq!(
                generations.instance_digest,
                crate::proxy_instances::population_digest(&source_a[..2], &source_a[2..], &[]),
                "an unsuccessful admission must not commit B's content digest"
            );
            assert_eq!(
                generations.pose, a.1,
                "an unsuccessful admission must not advance the pose record"
            );
            assert_eq!(
                generations.pose_source,
                crate::animation::PoseSourceToken::of(&poses_a),
                "an unsuccessful admission must not reset the pose identity either"
            );
            assert_eq!(
                instance_bytes, admitted_instance_bytes,
                "an unsuccessful admission must not touch the retained instance bytes"
            );
            assert_eq!(
                pose_bytes, admitted_pose_bytes,
                "an unsuccessful admission must not touch the retained pose bytes"
            );
            // THE CORRECTED RETRY: B's UNCHANGED instance storage,
            // fewer valid poses (one block — the indices were built
            // valid against it above). It must admit, and the
            // instance half must REPACK — the invalidation signal
            // the renderer's stamp clearing consumes. Pre-fix RED:
            // the refused frame's own records vouched for B's bytes,
            // the retry reused, and the signal stayed `false`.
            let poses_b_fixed = vec![shifted];
            let submission = build(&source_b, &poses_b_fixed, b.0, b.1, matrix, light);
            let population_store = crate::population_snapshot::PopulationStore::new();
            let inputs = adapt_frame(
                policy,
                &submission,
                3,
                &[],
                &mut instance_bytes,
                &mut pose_bytes,
                &mut generations,
                &population_store,
            )
            .expect("the corrected population admits");
            assert!(
                inputs.population_repacked.instance,
                "the corrected retry must REPACK the instance half — the GPU \
                      invalidation signal (pre-fix: the refused frame's records \
                      made the retry reuse B's own bytes)"
            );
            assert!(
                inputs.population_repacked.pose,
                "the corrected retry repacks the pose half (a new palette source)"
            );
            // The always-upload-B oracle: the retained bytes are
            // exactly what a fresh, unconditional pack of B produces.
            let mut expected = Vec::new();
            repack_populations(&mut expected, &source_b[..2], &source_b[2..], &[]).unwrap();
            assert_eq!(
                instance_bytes, expected,
                "both slots' eventual source is B's bytes, never A's stale crowd"
            );
            let mut expected_poses = Vec::new();
            crate::animation::repack_poses(&mut expected_poses, &poses_b_fixed).unwrap();
            assert_eq!(pose_bytes, expected_poses, "the pose palette is B's");
            assert_eq!(generations.instance, b.0, "the success commits the record");
            assert_eq!(generations.pose, b.1);
            // And the corrected population's between-tick frame keeps
            // its R2 reuse (the transaction costs nothing on the
            // happy path).
            let submission = build(&source_b, &poses_b_fixed, b.0, b.1, matrix, light);
            let population_store = crate::population_snapshot::PopulationStore::new();
            let inputs = adapt_frame(
                policy,
                &submission,
                3,
                &[],
                &mut instance_bytes,
                &mut pose_bytes,
                &mut generations,
                &population_store,
            )
            .expect("the stable resubmission validates");
            assert!(!inputs.population_repacked.instance);
            assert!(!inputs.population_repacked.pose);
            assert_eq!(instance_bytes, expected, "the reuse regenerated nothing");
        };
        // The audit's exact shape: both sources at generation 1 —
        // the colliding space a warmed slot's stamp records.
        sequence((1, 1), (1, 1));
        // The same sequence under distinct caller generations: the
        // transaction property does not lean on the collision.
        sequence((4, 2), (9, 7));
    }

    /// THE R9 WITNESS at the submission boundary (rendering audit
    /// §R9 — verified RED at this lane's base `a9b66bd` as one
    /// refusal test over the point-scene override): the shadow
    /// frame's bounds are caller-supplied EVERY shadowed frame and
    /// flowed to the shadow cascade constructor UNGUARDED — a point-sized
    /// override under the day preset produced a matrix with 12
    /// nonfinite coefficients that `adapt_frame` RECORDED into
    /// `ShadowFrameParams` and returned Ok, with the population
    /// admission already committed. Post-fix the semantics split by
    /// representability, and this test pins the REFUSAL half: an
    /// override whose cascade is not representable in f32 (the
    /// flat extreme dimension's padded scale times its 3.4e38
    /// center overflows the translation) refuses the frame in the
    /// PREFLIGHT — ahead of the population admission's commit phase
    /// (the R6 transactional discipline extended to the shadow
    /// domain) — committing nothing.
    #[test]
    fn unrepresentable_shadow_bounds_refuse_the_frame_before_any_commit() {
        use crate::animation::rest_pose_block;
        use crate::proxy_instances::{InstanceTransform, ProxyInstance};
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let instances = [ProxyInstance {
            transform: InstanceTransform {
                pos: [1.0, 0.02, -2.0],
                turn: 1000,
                scale: 1.0,
            },
            tint: [0.9, 0.9, 0.9],
            alpha: 1.0,
            pose_index: 0,
        }];
        let poses = [rest_pose_block()];
        let unrepresentable = FrameSubmission {
            camera: FrameCamera {
                view_proj: matrix,
                eye: [4.0, 1.7, 12.0],
            },
            output: OutputTarget {
                window_size: (1280, 720),
            },
            layers: DynamicLayers::default(),
            scene: Some(SceneFrame {
                light,
                shadows: Some(ShadowFrame {
                    bias: crate::shadows::ShadowBias {
                        constant: 0.001,
                        slope_scale: 0.005,
                    },
                    // The unrepresentable override: a flat extreme
                    // dimension — the padded scale times the center
                    // overflows f32.
                    bounds: SceneBounds {
                        min: [3.4e38, -1.0, -1.0],
                        max: [3.4e38, 1.0, 1.0],
                    },
                }),
                population_snapshot: None,
                population: Some(crate::renderer::ProxyPopulation {
                    npc: &instances,
                    npc_poses: &poses,
                    npc_material: 0,
                    vehicle: &[],
                    vehicle_material: 0,
                    rain: &[],
                    rain_material: 0,
                    instance_generation: 1,
                    pose_generation: 1,
                }),
                sky: None,
                post: false,
                wet: None,
            }),
        };
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        let population_store = crate::population_snapshot::PopulationStore::new();
        let error = adapt_frame(
            policy,
            &unrepresentable,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect_err("the unrepresentable shadow override must refuse the frame");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("not representable"),
            "the refusal names the representability domain: {text}"
        );
        // The R6 transaction property extended to the shadow
        // preflight: the refusal commits NOTHING — no repacked
        // byte, no generation record (the same assertions the pose
        // capacity witness makes).
        assert!(
            instance_bytes.is_empty() && pose_bytes.is_empty(),
            "no packed byte is committed by a refused frame"
        );
        assert_eq!(
            generations,
            PopulationGenerations::default(),
            "no generation record is committed by a refused frame"
        );
    }

    /// THE R9 WITNESS's representable half (verified RED at the
    /// base — the same frame returned Ok with a NONFINITE recorded
    /// matrix): a degenerate-but-representable override — a
    /// point-sized cascade domain, and a horizontal plane under the
    /// day preset — now RECORDS a finite matrix. The prescription's
    /// padding arm: legitimate planar geometry stays renderable,
    /// never divided by zero.
    #[test]
    fn degenerate_shadow_overrides_record_finite_matrices() {
        use crate::animation::rest_pose_block;
        use crate::proxy_instances::{InstanceTransform, ProxyInstance};
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let instances = [ProxyInstance {
            transform: InstanceTransform {
                pos: [1.0, 0.02, -2.0],
                turn: 1000,
                scale: 1.0,
            },
            tint: [0.9, 0.9, 0.9],
            alpha: 1.0,
            pose_index: 0,
        }];
        let poses = [rest_pose_block()];
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };
        for bounds in [
            // The point-sized cascade domain (equal endpoints).
            SceneBounds {
                min: [5.0, 5.0, 5.0],
                max: [5.0, 5.0, 5.0],
            },
            // A horizontal plane (zero extent along the day preset's
            // tilted light is not zero, but along y the quad is flat
            // — the audit's planar shape through the submission).
            SceneBounds {
                min: [0.0, 0.0, 0.0],
                max: [10.0, 0.0, 10.0],
            },
        ] {
            let submission = FrameSubmission {
                camera: FrameCamera {
                    view_proj: matrix,
                    eye: [4.0, 1.7, 12.0],
                },
                output: OutputTarget {
                    window_size: (1280, 720),
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light,
                    shadows: Some(ShadowFrame {
                        bias: crate::shadows::ShadowBias {
                            constant: 0.001,
                            slope_scale: 0.005,
                        },
                        bounds,
                    }),
                    population_snapshot: None,
                    population: Some(crate::renderer::ProxyPopulation {
                        npc: &instances,
                        npc_poses: &poses,
                        npc_material: 0,
                        vehicle: &[],
                        vehicle_material: 0,
                        rain: &[],
                        rain_material: 0,
                        instance_generation: 1,
                        pose_generation: 1,
                    }),
                    sky: None,
                    post: false,
                    wet: None,
                }),
            };
            let mut instance_bytes = Vec::new();
            let mut pose_bytes = Vec::new();
            let mut generations = PopulationGenerations::default();
            let population_store = crate::population_snapshot::PopulationStore::new();
            let inputs = adapt_frame(
                policy,
                &submission,
                3,
                &[],
                &mut instance_bytes,
                &mut pose_bytes,
                &mut generations,
                &population_store,
            )
            .unwrap_or_else(|error| panic!("the degenerate override {bounds:?} pads: {error:?}"));
            let shadowed = inputs
                .shadowed
                .as_ref()
                .expect("the shadowed frame records its params");
            for column in &shadowed.light_view_proj {
                for entry in column {
                    assert!(
                        entry.is_finite(),
                        "the recorded cascade matrix is finite for {bounds:?}: {entry}"
                    );
                }
            }
        }
    }

    /// R9's WIRING PIN — the preflight records EXACTLY the
    /// constructor's cascade: a shadowed frame over the corner's
    /// own bounds under the day preset carries, bit for bit, the
    /// matrix `shadows::try_cascade_for` returns for the same
    /// inputs (the preflight hoist must not change a byte the
    /// shadowed uniform records on valid scenes).
    #[test]
    fn a_valid_shadowed_submission_records_the_constructors_matrix() {
        use crate::animation::rest_pose_block;
        use crate::proxy_instances::{InstanceTransform, ProxyInstance};
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let light = crate::lit_scene::day_preset();
        let (min, max) = crate::shadows::scene_bounds(crate::lit_scene::intersection_boxes());
        let instances = [ProxyInstance {
            transform: InstanceTransform {
                pos: [1.0, 0.02, -2.0],
                turn: 1000,
                scale: 1.0,
            },
            tint: [0.9, 0.9, 0.9],
            alpha: 1.0,
            pose_index: 0,
        }];
        let poses = [rest_pose_block()];
        let submission = FrameSubmission {
            camera: FrameCamera {
                view_proj: matrix,
                eye: [4.0, 1.7, 12.0],
            },
            output: OutputTarget {
                window_size: (1280, 720),
            },
            layers: DynamicLayers::default(),
            scene: Some(SceneFrame {
                light,
                shadows: Some(ShadowFrame {
                    bias: crate::shadows::ShadowBias {
                        constant: 0.001,
                        slope_scale: 0.005,
                    },
                    bounds: SceneBounds { min, max },
                }),
                population_snapshot: None,
                population: Some(crate::renderer::ProxyPopulation {
                    npc: &instances,
                    npc_poses: &poses,
                    npc_material: 0,
                    vehicle: &[],
                    vehicle_material: 0,
                    rain: &[],
                    rain_material: 0,
                    instance_generation: 1,
                    pose_generation: 1,
                }),
                sky: None,
                post: false,
                wet: None,
            }),
        };
        let policy = SubmissionPolicy {
            proxy_draw_mode: ProxyDrawMode::default(),
            ripple_debug: RippleDebugMode::default(),
            instance_capacity: crate::proxy_instances::MAX_INSTANCES,
            pose_capacity: crate::animation::MAX_POSE_BLOCKS,
        };
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        let population_store = crate::population_snapshot::PopulationStore::new();
        let inputs = adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
            &population_store,
        )
        .expect("the corner-shaped shadowed submission validates");
        let cascade = crate::shadows::try_cascade_for(light.dir_toward_light, min, max)
            .expect("the corner scene's day-preset cascade is valid");
        let shadowed = inputs
            .shadowed
            .as_ref()
            .expect("the shadowed frame records its params");
        for (recorded, built) in shadowed
            .light_view_proj
            .iter()
            .flatten()
            .zip(cascade.matrix.iter().flatten())
        {
            assert_eq!(
                recorded.to_bits(),
                built.to_bits(),
                "the recorded matrix is the constructor's, bit for bit"
            );
        }
    }

    /// RENDER-07 (nov29audit) — THE PER-REUSE-FRAME DIGEST COST
    /// WITNESS (the audit's "counted, never timed" cost made
    /// visible AND bounded): a generation-opted static crowd — 96
    /// npc instances over an 8-block pose palette, both halves OVER
    /// the cohort bound — submitted across 130 stable between-tick
    /// frames pays the COHORT digest on every reuse frame (the
    /// fixed packing-order prefix: 32 instances / 4 pose blocks)
    /// and the FULL population digest only on every 64th reuse
    /// frame (the cadence — the missed bump's re-admission bound),
    /// with the amortized total pinned. Every honest frame still
    /// REUSES (bit-identity: nothing regenerated, the retained
    /// bytes unchanged). The pre-fix behavior — the FULL population
    /// digested on EVERY reuse frame, O(n) host work for a
    /// perfectly static crowd — fails this RED: the first cohort
    /// frame reports the full 9216 B where the bound says 3072 B.
    #[test]
    fn reuse_frame_digest_work_is_cohort_bounded() {
        use crate::animation::{
            HUMANOID_JOINTS, JointPose, compose_joint_matrices, humanoid_skeleton, skin_matrices,
        };
        use crate::proxy_instances::{InstanceTransform, ProxyInstance};
        let skeleton = humanoid_skeleton();
        let walker_at = |turn: i16| {
            let mut pose = [JointPose {
                delta_pos: [0.0; 3],
                delta_turns: [0; 3],
            }; HUMANOID_JOINTS];
            pose[7].delta_turns = [turn, 0, 0];
            let joint_worlds = compose_joint_matrices(&skeleton, &pose);
            skin_matrices(&joint_worlds, &skeleton)
        };
        // The static crowd: 96 instances over an 8-block palette —
        // both halves over the cohort bound, so the cohort arm is
        // the exercised one (a population inside the cohort pays the
        // full digest every frame by definition — the corner-scale
        // shapes keep today's semantics exactly).
        let npc: Vec<ProxyInstance> = (0..96)
            .map(|i| ProxyInstance {
                transform: InstanceTransform {
                    pos: [(i % 10) as f32, 0.02, (i / 10) as f32 - 5.0],
                    turn: ((i % 4) * 16_384) as u16,
                    scale: 1.0,
                },
                tint: [0.8, 0.7, 0.6],
                alpha: 1.0,
                pose_index: (i % 8) as u32,
            })
            .collect();
        let poses: Vec<[[[f32; 4]; 4]; HUMANOID_JOINTS]> =
            (0..8).map(|i| walker_at(i as i16 * 2000)).collect();
        let population = crate::renderer::ProxyPopulation {
            npc: &npc,
            npc_poses: &poses,
            npc_material: 0,
            vehicle: &[],
            vehicle_material: 0,
            rain: &[],
            rain_material: 0,
            instance_generation: 5,
            pose_generation: 5,
        };
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        // The admitting frame: the repack folds BOTH full digests —
        // the records the reuse gate compares against.
        let admission = population_admission(
            crate::proxy_instances::MAX_INSTANCES,
            crate::animation::MAX_POSE_BLOCKS,
            3,
            &population,
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
        )
        .expect("the static crowd admits at generation 5");
        assert_eq!(
            admission.instance_decision,
            crate::proxy_instances::GenerationDecision::Repacked
        );
        assert_eq!(
            admission.pose_decision,
            crate::proxy_instances::GenerationDecision::Repacked
        );
        assert_eq!(
            admission.hashed_instance_bytes,
            96 * crate::proxy_instances::INSTANCE_STRIDE as u64
        );
        assert_eq!(
            admission.hashed_pose_bytes,
            8 * crate::animation::POSE_STRIDE as u64
        );
        let packed = instance_bytes.clone();
        let packed_poses = pose_bytes.clone();
        // The cohort contract this witness pins (the literals ARE
        // the pin — the implementation's constants must match them):
        // the per-reuse-frame digest is the fixed packing-order
        // prefix cohort (32 instances / 4 pose blocks), the full
        // population digest every 64th reuse frame.
        const FRAMES: u64 = 130;
        const CADENCE: u64 = 64;
        const INSTANCE_COHORT: u64 = 32;
        const POSE_COHORT: u64 = 4;
        let mut total_instance_hashed = 0_u64;
        let mut total_pose_hashed = 0_u64;
        for frame in 1..=FRAMES {
            let admission = population_admission(
                crate::proxy_instances::MAX_INSTANCES,
                crate::animation::MAX_POSE_BLOCKS,
                3,
                &population,
                &mut instance_bytes,
                &mut pose_bytes,
                &mut generations,
            )
            .expect("the honest between-tick frame validates");
            // Bit-identity first: an honest static crowd keeps its
            // reuse on EVERY frame — the cohort gate may change the
            // digest WORK, never the admission decision.
            assert_eq!(
                admission.instance_decision,
                crate::proxy_instances::GenerationDecision::Reused,
                "frame {frame}: the honest frame reuses the instance half"
            );
            assert_eq!(
                admission.pose_decision,
                crate::proxy_instances::GenerationDecision::Reused,
                "frame {frame}: the honest frame reuses the pose half"
            );
            assert_eq!(instance_bytes, packed, "frame {frame}: nothing regenerated");
            assert_eq!(
                pose_bytes, packed_poses,
                "frame {frame}: nothing regenerated"
            );
            // The cost census: the cohort bytes on every reuse frame,
            // the full bytes exactly on the cadence frames.
            let full = frame % CADENCE == 0;
            let expect_instance = if full { 96 } else { INSTANCE_COHORT }
                * crate::proxy_instances::INSTANCE_STRIDE as u64;
            let expect_pose =
                if full { 8 } else { POSE_COHORT } * crate::animation::POSE_STRIDE as u64;
            assert_eq!(
                admission.hashed_instance_bytes, expect_instance,
                "frame {frame}: the instance digest work (cohort vs full)"
            );
            assert_eq!(
                admission.hashed_pose_bytes, expect_pose,
                "frame {frame}: the pose digest work (cohort vs full)"
            );
            total_instance_hashed += admission.hashed_instance_bytes;
            total_pose_hashed += admission.hashed_pose_bytes;
        }
        // The amortized bound: over the window, each half's total
        // digest work is the cohort bytes per frame plus the full
        // population exactly on the cadence frames — flat in
        // population beyond the cohort (the K-slope discipline: the
        // base's 130 x full is O(n) per frame, this is O(cohort)).
        let full_frames = FRAMES / CADENCE;
        assert_eq!(full_frames, 2, "the window spans two cadence cycles");
        assert_eq!(
            total_instance_hashed,
            full_frames * 96 * crate::proxy_instances::INSTANCE_STRIDE as u64
                + (FRAMES - full_frames)
                    * INSTANCE_COHORT
                    * crate::proxy_instances::INSTANCE_STRIDE as u64,
            "the amortized instance digest work"
        );
        assert_eq!(
            total_pose_hashed,
            full_frames * 8 * crate::animation::POSE_STRIDE as u64
                + (FRAMES - full_frames) * POSE_COHORT * crate::animation::POSE_STRIDE as u64,
            "the amortized pose digest work"
        );
    }

    /// RENDER-07 — THE COHORT RECORD'S CONSTRUCTION IDENTITY: the
    /// prefix digest a repack records beside the full digest IS
    /// `population_digest` of the population's first
    /// cohort-bound instances (the FNV-1a's own state after those
    /// elements — the sequential fold over the one emission order),
    /// and the pose half's mirror holds `pose_blocks_digest` of the
    /// first cohort-bound blocks. This is the equivalence the
    /// cohort comparison leans on: the recorded prefix and the
    /// per-frame prefix are the same byte stream's prefix, never a
    /// second order that could drift.
    #[test]
    fn cohort_records_are_the_packing_order_prefix() {
        use crate::animation::{
            HUMANOID_JOINTS, JointPose, compose_joint_matrices, humanoid_skeleton, skin_matrices,
        };
        use crate::proxy_instances::{InstanceTransform, ProxyInstance};
        let skeleton = humanoid_skeleton();
        let walker_at = |turn: i16| {
            let mut pose = [JointPose {
                delta_pos: [0.0; 3],
                delta_turns: [0; 3],
            }; HUMANOID_JOINTS];
            pose[7].delta_turns = [turn, 0, 0];
            let joint_worlds = compose_joint_matrices(&skeleton, &pose);
            skin_matrices(&joint_worlds, &skeleton)
        };
        let npc: Vec<ProxyInstance> = (0..96)
            .map(|i| ProxyInstance {
                transform: InstanceTransform {
                    pos: [(i % 10) as f32, 0.02, (i / 10) as f32 - 5.0],
                    turn: ((i % 4) * 16_384) as u16,
                    scale: 1.0,
                },
                tint: [0.8, 0.7, 0.6],
                alpha: 1.0,
                pose_index: (i % 8) as u32,
            })
            .collect();
        let poses: Vec<[[[f32; 4]; 4]; HUMANOID_JOINTS]> =
            (0..8).map(|i| walker_at(i as i16 * 2000)).collect();
        let population = crate::renderer::ProxyPopulation {
            npc: &npc,
            npc_poses: &poses,
            npc_material: 0,
            vehicle: &[],
            vehicle_material: 0,
            rain: &[],
            rain_material: 0,
            instance_generation: 5,
            pose_generation: 5,
        };
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        population_admission(
            crate::proxy_instances::MAX_INSTANCES,
            crate::animation::MAX_POSE_BLOCKS,
            3,
            &population,
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
        )
        .expect("the population admits");
        let (npc_cohort, vehicle_cohort, rain_cohort) =
            instance_cohort_prefix(&npc, &[], &[], REUSE_DIGEST_COHORT_INSTANCES);
        assert_eq!(
            generations.instance_digest,
            crate::proxy_instances::population_digest(&npc, &[], &[]),
            "the full record is the population's content digest"
        );
        assert_eq!(
            generations.instance_cohort_digest,
            crate::proxy_instances::population_digest(npc_cohort, vehicle_cohort, rain_cohort),
            "the cohort record is the packing-order prefix's digest"
        );
        let pose_cohort_len = poses.len().min(REUSE_DIGEST_COHORT_POSE_BLOCKS);
        assert_eq!(
            generations.pose_digest,
            pose_blocks_digest(&poses),
            "the pose full record is the palette's content digest"
        );
        assert_eq!(
            generations.pose_cohort_digest,
            pose_blocks_digest(&poses[..pose_cohort_len]),
            "the pose cohort record is the palette prefix's digest"
        );
        assert_eq!(generations.instance_verify_frames, 0);
        assert_eq!(generations.pose_verify_frames, 0);
    }

    /// RENDER-07 — THE BOUND WITNESS (the brief's bar: a
    /// cohort-gated digest that delays re-admission must still
    /// re-admit within its bound): a missed bump OUTSIDE the cohort
    /// (instance 40 and block 6, both past the prefix) lands when
    /// the half's tick sits at CADENCE-1 — the next frame is the
    /// cadence frame, the FULL digest runs, the divergence resets
    /// the record, and the admission RE-PACKS the current
    /// population's bytes the same frame. This is the release
    /// production shape end-to-end (no panic path involved); the
    /// loud arm below pins the test/debug backstop between cadence
    /// frames.
    #[test]
    fn an_out_of_cohort_missed_bump_re_admits_at_the_cadence_frame() {
        use crate::animation::{
            HUMANOID_JOINTS, JointPose, compose_joint_matrices, humanoid_skeleton, skin_matrices,
        };
        use crate::proxy_instances::{InstanceTransform, ProxyInstance, repack_populations};
        let skeleton = humanoid_skeleton();
        let walker_at = |turn: i16| {
            let mut pose = [JointPose {
                delta_pos: [0.0; 3],
                delta_turns: [0; 3],
            }; HUMANOID_JOINTS];
            pose[7].delta_turns = [turn, 0, 0];
            let joint_worlds = compose_joint_matrices(&skeleton, &pose);
            skin_matrices(&joint_worlds, &skeleton)
        };
        let mut npc: Vec<ProxyInstance> = (0..96)
            .map(|i| ProxyInstance {
                transform: InstanceTransform {
                    pos: [(i % 10) as f32, 0.02, (i / 10) as f32 - 5.0],
                    turn: ((i % 4) * 16_384) as u16,
                    scale: 1.0,
                },
                tint: [0.8, 0.7, 0.6],
                alpha: 1.0,
                pose_index: (i % 8) as u32,
            })
            .collect();
        let mut poses: Vec<[[[f32; 4]; 4]; HUMANOID_JOINTS]> =
            (0..8).map(|i| walker_at(i as i16 * 2000)).collect();
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        let admit = |npc: &[ProxyInstance],
                     poses: &[[[[f32; 4]; 4]; HUMANOID_JOINTS]],
                     instance_bytes: &mut Vec<u8>,
                     pose_bytes: &mut Vec<u8>,
                     generations: &mut PopulationGenerations| {
            let population = crate::renderer::ProxyPopulation {
                npc,
                npc_poses: poses,
                npc_material: 0,
                vehicle: &[],
                vehicle_material: 0,
                rain: &[],
                rain_material: 0,
                instance_generation: 5,
                pose_generation: 5,
            };
            population_admission(
                crate::proxy_instances::MAX_INSTANCES,
                crate::animation::MAX_POSE_BLOCKS,
                3,
                &population,
                instance_bytes,
                pose_bytes,
                generations,
            )
        };
        admit(
            &npc,
            &poses,
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
        )
        .expect("the population admits at generation 5");
        // Drive honest frames until each half's tick sits at
        // CADENCE-1 — the next frame is the cadence frame.
        while generations.instance_verify_frames < REUSE_DIGEST_FULL_CADENCE - 1
            || generations.pose_verify_frames < REUSE_DIGEST_FULL_CADENCE - 1
        {
            admit(
                &npc,
                &poses,
                &mut instance_bytes,
                &mut pose_bytes,
                &mut generations,
            )
            .expect("the honest between-tick frame validates");
        }
        assert_eq!(
            generations.instance_verify_frames,
            REUSE_DIGEST_FULL_CADENCE - 1
        );
        assert_eq!(
            generations.pose_verify_frames,
            REUSE_DIGEST_FULL_CADENCE - 1
        );
        // THE OUT-OF-COHORT MISSED BUMP: instance 40 and block 6,
        // both past the cohort prefix, change in place at a stable
        // declared generation.
        npc[40].transform.pos[0] += 9.0;
        npc[40].tint = [0.3, 0.3, 0.3];
        poses[6] = walker_at(-9000);
        let admission = admit(
            &npc,
            &poses,
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
        )
        .expect("the cadence frame re-admits the diverged content");
        assert_eq!(
            admission.instance_decision,
            crate::proxy_instances::GenerationDecision::Repacked,
            "the full digest at the cadence frame catches the out-of-cohort bump"
        );
        assert_eq!(
            admission.pose_decision,
            crate::proxy_instances::GenerationDecision::Repacked,
            "the pose half's cadence frame catches its out-of-cohort bump"
        );
        let mut expected = Vec::new();
        repack_populations(&mut expected, &npc, &[], &[]).unwrap();
        assert_eq!(
            instance_bytes, expected,
            "the retained bytes are the CURRENT population's"
        );
        let mut expected_poses = Vec::new();
        crate::animation::repack_poses(&mut expected_poses, &poses).unwrap();
        assert_eq!(pose_bytes, expected_poses, "the pose bytes are current");
        assert_eq!(generations.instance_verify_frames, 0);
        assert_eq!(generations.pose_verify_frames, 0);
        // The re-admitted population's between-tick frames keep
        // their reuse (the bound costs nothing once honest again).
        let admission = admit(
            &npc,
            &poses,
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
        )
        .expect("the honest frame after the re-admission validates");
        assert_eq!(
            admission.instance_decision,
            crate::proxy_instances::GenerationDecision::Reused
        );
        assert_eq!(
            admission.pose_decision,
            crate::proxy_instances::GenerationDecision::Reused
        );
    }

    /// RENDER-07 — THE LOUD WINDOW (the fail-safe direction's
    /// test/debug half): the same out-of-cohort missed bump landing
    /// BETWEEN cadence frames is not silently skipped even for one
    /// frame in a test/debug build — the cohort arm does not reset
    /// the record, the admission reports Reused, and the missed-bump
    /// verify (the independent reference path, always compiled into
    /// test builds) re-packs and PANICS on the divergence. In a
    /// release production frame the verify is compiled out and the
    /// re-admission lands at the next cadence frame — the bound the
    /// witness above pins; this panic is what keeps the window loud
    /// everywhere the verify runs.
    #[test]
    #[should_panic(expected = "MISSED BUMP")]
    fn an_out_of_cohort_missed_bump_off_cadence_is_loud_in_test_builds() {
        use crate::animation::{
            HUMANOID_JOINTS, JointPose, compose_joint_matrices, humanoid_skeleton, skin_matrices,
        };
        use crate::proxy_instances::{InstanceTransform, ProxyInstance};
        let skeleton = humanoid_skeleton();
        let walker_at = |turn: i16| {
            let mut pose = [JointPose {
                delta_pos: [0.0; 3],
                delta_turns: [0; 3],
            }; HUMANOID_JOINTS];
            pose[7].delta_turns = [turn, 0, 0];
            let joint_worlds = compose_joint_matrices(&skeleton, &pose);
            skin_matrices(&joint_worlds, &skeleton)
        };
        let mut npc: Vec<ProxyInstance> = (0..96)
            .map(|i| ProxyInstance {
                transform: InstanceTransform {
                    pos: [(i % 10) as f32, 0.02, (i / 10) as f32 - 5.0],
                    turn: ((i % 4) * 16_384) as u16,
                    scale: 1.0,
                },
                tint: [0.8, 0.7, 0.6],
                alpha: 1.0,
                pose_index: (i % 8) as u32,
            })
            .collect();
        let poses: Vec<[[[f32; 4]; 4]; HUMANOID_JOINTS]> =
            (0..8).map(|i| walker_at(i as i16 * 2000)).collect();
        // The per-call population construction (the borrowed struct
        // cannot outlive the mutation below — the build-fn pattern
        // the module's other witnesses use).
        let admit = |npc: &[ProxyInstance],
                     poses: &[[[[f32; 4]; 4]; HUMANOID_JOINTS]],
                     instance_bytes: &mut Vec<u8>,
                     pose_bytes: &mut Vec<u8>,
                     generations: &mut PopulationGenerations| {
            let population = crate::renderer::ProxyPopulation {
                npc,
                npc_poses: poses,
                npc_material: 0,
                vehicle: &[],
                vehicle_material: 0,
                rain: &[],
                rain_material: 0,
                instance_generation: 5,
                pose_generation: 5,
            };
            population_admission(
                crate::proxy_instances::MAX_INSTANCES,
                crate::animation::MAX_POSE_BLOCKS,
                3,
                &population,
                instance_bytes,
                pose_bytes,
                generations,
            )
        };
        let mut instance_bytes = Vec::new();
        let mut pose_bytes = Vec::new();
        let mut generations = PopulationGenerations::default();
        admit(
            &npc,
            &poses,
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
        )
        .expect("the population admits at generation 5");
        // One honest between-tick frame: the tick sits at 1, far
        // from the cadence — the NEXT frame's cohort check cannot
        // see instance 40.
        admit(
            &npc,
            &poses,
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
        )
        .expect("the honest between-tick frame validates");
        // THE OUT-OF-COHORT MISSED BUMP, off cadence: the cohort
        // arm misses it, the admission reports Reused, and the
        // missed-bump verify panics (the loud backstop).
        npc[40].transform.pos[0] += 9.0;
        admit(
            &npc,
            &poses,
            &mut instance_bytes,
            &mut pose_bytes,
            &mut generations,
        )
        .expect("unreachable in a test build: the verify panics first");
    }

    /// RENDER-07 — THE DIFFERENTIAL (the tie-break law's
    /// bit-identity bar): one deterministic corpus driven through
    /// TWO admission states — the natural cohort cadence, and the
    /// SLOWER PATH (the pre-RENDER-07 semantics: the full population
    /// digest on EVERY would-reuse frame, forced by parking each
    /// half's tick at CADENCE-1 before every submission, which the
    /// retained record's public fields make expressible through the
    /// SAME production code, never a test-local reimplementation).
    /// The corpus spans honest frames across a cadence boundary, an
    /// in-cohort missed bump (caught the same frame by both), a
    /// declared generation bump, a count change, and a second
    /// source's token change: on every frame the two paths' DECISIONS
    /// are equal and their retained bytes byte-identical — the cohort
    /// gate changes only WHEN the digest work runs, never what the
    /// admission decides or the bytes it holds.
    #[test]
    fn cohort_gated_decisions_match_the_full_digest_path() {
        use crate::animation::{
            HUMANOID_JOINTS, JointPose, compose_joint_matrices, humanoid_skeleton, skin_matrices,
        };
        use crate::proxy_instances::{InstanceTransform, ProxyInstance};
        let skeleton = humanoid_skeleton();
        let walker_at = |turn: i16| {
            let mut pose = [JointPose {
                delta_pos: [0.0; 3],
                delta_turns: [0; 3],
            }; HUMANOID_JOINTS];
            pose[7].delta_turns = [turn, 0, 0];
            let joint_worlds = compose_joint_matrices(&skeleton, &pose);
            skin_matrices(&joint_worlds, &skeleton)
        };
        let instance = |i: usize, tint: [f32; 3]| ProxyInstance {
            transform: InstanceTransform {
                pos: [(i % 10) as f32, 0.02, (i / 10) as f32 - 5.0],
                turn: ((i % 4) * 16_384) as u16,
                scale: 1.0,
            },
            tint,
            alpha: 1.0,
            pose_index: (i % 8) as u32,
        };
        let mut npc: Vec<ProxyInstance> = (0..96).map(|i| instance(i, [0.8, 0.7, 0.6])).collect();
        let poses: Vec<[[[f32; 4]; 4]; HUMANOID_JOINTS]> =
            (0..8).map(|i| walker_at(i as i16 * 2000)).collect();
        // One submission through both paths: the natural state, and
        // the forced-full state (the slower path's every-frame full
        // digest). Returns both paths' decisions; asserts the two
        // paths' retained bytes byte-identical on every frame.
        let submit = |npc: &[ProxyInstance],
                      poses: &[[[[f32; 4]; 4]; HUMANOID_JOINTS]],
                      instance_generation: u64,
                      pose_generation: u64,
                      natural: &mut (Vec<u8>, Vec<u8>, PopulationGenerations),
                      forced: &mut (Vec<u8>, Vec<u8>, PopulationGenerations)| {
            let population = crate::renderer::ProxyPopulation {
                npc,
                npc_poses: poses,
                npc_material: 0,
                vehicle: &[],
                vehicle_material: 0,
                rain: &[],
                rain_material: 0,
                instance_generation,
                pose_generation,
            };
            let natural_admission = population_admission(
                crate::proxy_instances::MAX_INSTANCES,
                crate::animation::MAX_POSE_BLOCKS,
                3,
                &population,
                &mut natural.0,
                &mut natural.1,
                &mut natural.2,
            )
            .expect("the natural path validates");
            // The slower path: park each tick one frame short of
            // the cadence so the would-reuse arm below takes the
            // FULL digest on every frame — the pre-RENDER-07
            // semantics, through the same production code.
            forced.2.instance_verify_frames = REUSE_DIGEST_FULL_CADENCE - 1;
            forced.2.pose_verify_frames = REUSE_DIGEST_FULL_CADENCE - 1;
            let forced_admission = population_admission(
                crate::proxy_instances::MAX_INSTANCES,
                crate::animation::MAX_POSE_BLOCKS,
                3,
                &population,
                &mut forced.0,
                &mut forced.1,
                &mut forced.2,
            )
            .expect("the forced-full path validates");
            assert_eq!(natural.0, forced.0, "the instance bytes agree");
            assert_eq!(natural.1, forced.1, "the pose bytes agree");
            (
                natural_admission.instance_decision,
                natural_admission.pose_decision,
                forced_admission.instance_decision,
                forced_admission.pose_decision,
            )
        };
        let mut natural = (Vec::new(), Vec::new(), PopulationGenerations::default());
        let mut forced = (Vec::new(), Vec::new(), PopulationGenerations::default());
        // The admitting frame.
        let (na, np, fa, fp) = submit(&npc, &poses, 5, 5, &mut natural, &mut forced);
        assert_eq!((na, np), (fa, fp));
        assert_eq!(
            (na, np),
            (
                crate::proxy_instances::GenerationDecision::Repacked,
                crate::proxy_instances::GenerationDecision::Repacked,
            )
        );
        // 70 honest between-tick frames — spanning the natural
        // path's first cadence boundary (frame 64). ONE storage
        // throughout (the token is pointer-derived: a fresh Vec
        // would re-admit by design, not by cadence).
        for _ in 0..70 {
            let (na, np, fa, fp) = submit(&npc, &poses, 5, 5, &mut natural, &mut forced);
            assert_eq!((na, np), (fa, fp), "the honest frame's decisions agree");
            assert_eq!(
                (na, np),
                (
                    crate::proxy_instances::GenerationDecision::Reused,
                    crate::proxy_instances::GenerationDecision::Reused,
                ),
                "the honest frame reuses on both paths"
            );
        }
        // The IN-COHORT missed bump (instance 5, inside the prefix):
        // both paths catch it the SAME frame — the cohort arm via
        // the prefix, the slower path via the full digest.
        npc[5].transform.pos[0] += 3.0;
        npc[5].tint = [0.4, 0.4, 0.4];
        let (na, np, fa, fp) = submit(&npc, &poses, 5, 5, &mut natural, &mut forced);
        assert_eq!((na, np), (fa, fp), "the in-cohort bump's decisions agree");
        assert_eq!(
            (na, np),
            (
                crate::proxy_instances::GenerationDecision::Repacked,
                crate::proxy_instances::GenerationDecision::Reused,
            ),
            "the in-cohort bump re-admits the instance half on both paths"
        );
        // Ten more honest frames.
        for _ in 0..10 {
            let (na, np, fa, fp) = submit(&npc, &poses, 5, 5, &mut natural, &mut forced);
            assert_eq!((na, np), (fa, fp));
            assert_eq!(
                (na, np),
                (
                    crate::proxy_instances::GenerationDecision::Reused,
                    crate::proxy_instances::GenerationDecision::Reused,
                )
            );
        }
        // The declared generation bump (the honest caller's route).
        let (na, np, fa, fp) = submit(&npc, &poses, 6, 5, &mut natural, &mut forced);
        assert_eq!((na, np), (fa, fp));
        assert_eq!(
            na,
            crate::proxy_instances::GenerationDecision::Repacked,
            "the declared bump repacks on both paths"
        );
        // The count change (a shorter population, same storage).
        let (na, np, fa, fp) = submit(&npc[..80], &poses, 7, 5, &mut natural, &mut forced);
        assert_eq!((na, np), (fa, fp));
        assert_eq!(
            na,
            crate::proxy_instances::GenerationDecision::Repacked,
            "the count change re-admits on both paths"
        );
        // The second source (a fresh storage at its own generation).
        let source_b: Vec<ProxyInstance> = (0..80).map(|i| instance(i, [0.2, 0.5, 0.9])).collect();
        let (na, np, fa, fp) = submit(&source_b, &poses, 8, 5, &mut natural, &mut forced);
        assert_eq!((na, np), (fa, fp));
        assert_eq!(
            na,
            crate::proxy_instances::GenerationDecision::Repacked,
            "the second source re-admits on both paths"
        );
        // The final honest frame, and the end-state identity: both
        // paths hold the same generations, full digests, and cohort
        // digests (only the cadence ticks differ, by construction).
        let (na, np, fa, fp) = submit(&source_b, &poses, 8, 5, &mut natural, &mut forced);
        assert_eq!((na, np), (fa, fp));
        assert_eq!(
            (na, np),
            (
                crate::proxy_instances::GenerationDecision::Reused,
                crate::proxy_instances::GenerationDecision::Reused,
            )
        );
        assert_eq!(natural.2.instance, forced.2.instance);
        assert_eq!(natural.2.pose, forced.2.pose);
        assert_eq!(natural.2.instance_digest, forced.2.instance_digest);
        assert_eq!(natural.2.pose_digest, forced.2.pose_digest);
        assert_eq!(
            natural.2.instance_cohort_digest,
            forced.2.instance_cohort_digest
        );
        assert_eq!(natural.2.pose_cohort_digest, forced.2.pose_cohort_digest);
        assert_eq!(natural.0, forced.0, "the end-state bytes agree");
        assert_eq!(natural.1, forced.1, "the end-state pose bytes agree");
    }
}
