//! Device-lifetime scene resources (P4 S2: generalized from the
//! corner constants to the ATTACHED
//! [`SceneProgram`](crate::scene_description::SceneProgram) — the
//! design's "the existing CornerResources machinery generalized";
//! R11 keeps the ONE build path for both authoring tiers, the
//! legacy description bridging in through
//! [`SceneDescription::into_program`](crate::scene_description::SceneDescription::into_program)).
//! Mesh, material blocks and descriptors survive pipeline
//! replacement; only the fenced frame slot is writable. The name
//! keeps its history (the corner was the first — and so far only —
//! attached scene); the CONTENT is caller data now. R11 adds the
//! OPTIONAL index buffer (uploaded through the same staging
//! transaction), the LIVE draw stream's per-material table, and the
//! retained spatial groups the frame flow's conservative CPU
//! culling consumes — every one of them EMPTY/`None` on the landed
//! nonindexed shape, so every existing attach is byte-identical.
use super::descriptors::create_sets_sized;
use super::ffi::types as ftypes;
use super::staging::{
    FlushDisposition, FlushMode, STAGING_CHUNK_BUDGET_BYTES, STAGING_REGION_ALIGN,
    StagingDestination, UploadTicket, UploadTicketAggregate,
};
use super::textures::{MipLevel, TextureUploadPlan, plan_texture_upload, texel_bytes};
use super::{
    RendererError, SamplerPool, Texture, VulkanContext, create_device_local_buffer_pair,
    create_device_local_buffer_staged, create_device_local_buffer_with_data, create_mapped_buffer,
    shader_layout_pins,
};
use crate::config::FRAMES_IN_FLIGHT;
use crate::lit_scene::{LightParams, Material};
use crate::resource_growth::{
    UploadItem, attach_needs_chunks, attach_staging_total, plan_upload_chunks,
};
use crate::scene_description::{GroundPlan, GroundRole, PrimitiveGroup, SceneProgram};
// The context's physical_device field is the ffi transcription (the
// residue sweep's same-typed handoff); no ash handle trait remains.
use engine_animation::pod::{Pod, Zeroable};
use std::mem::offset_of;
use std::ops::Range;

/// Release every staged texture still owned by the failed build. The
/// pending batch's exact destinations are detached before this runs;
/// earlier completed raw images therefore cannot be leaked by an
/// identity-based shortcut.
fn cleanup_chunked_textures(ctx: &VulkanContext, staged: &mut [Option<Texture>]) {
    for texture in staged.iter_mut().flatten() {
        texture.destroy(ctx);
    }
}

fn buffer_touched(destinations: &[StagingDestination], buffer: ftypes::Buffer) -> bool {
    destinations.iter().any(|destination| {
        matches!(
            destination,
            StagingDestination::Buffer {
                buffer: candidate,
                ..
            } if *candidate == buffer
        )
    })
}

fn image_touched(destinations: &[StagingDestination], image: ftypes::Image) -> bool {
    destinations.iter().any(|destination| {
        matches!(
            destination,
            StagingDestination::Image {
                image: candidate,
                ..
            } if *candidate == image
        )
    })
}

/// Transfer exactly the failing batch's destinations to quarantine.
/// Other mesh, index, and texture owners remain in the partial state
/// and are released by the normal cleanup/reconciliation path.
fn detach_chunk_destinations(
    resources: &mut CornerResources,
    staged: &mut [Option<Texture>],
    destinations: &[StagingDestination],
) {
    if resources.vertices != ftypes::Buffer::null()
        && buffer_touched(destinations, resources.vertices)
    {
        resources.vertices = ftypes::Buffer::null();
        resources.vertex_memory = ftypes::DeviceMemory::null();
    }
    if resources
        .indices
        .as_ref()
        .is_some_and(|(buffer, _, _)| buffer_touched(destinations, *buffer))
    {
        resources.indices = None;
    }
    for slot in staged {
        if slot
            .as_ref()
            .is_some_and(|texture| image_touched(destinations, texture.image))
        {
            // Texture has no destructor: dropping the local owner
            // transfers the raw handles and any residency reference to
            // the quarantine destination returned by the flush.
            *slot = None;
        }
    }
}

/// WGSL FrameParams: mat4 followed by three 16-byte lanes. Their spare W
/// components carry eye.xyz without changing the scaffold ABI.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct FrameParams {
    view_proj: [[f32; 4]; 4],
    light_dir: [f32; 4],
    light_color: [f32; 4],
    ambient: [f32; 4],
}

// (depelim E-2) The former `bytemuck::{Pod, Zeroable}` derives are
// hand-written impls against engine-animation's in-tree pod module
// (ruling DE-1) — the per-type SAFETY comments carry the contract.
// SAFETY: FrameParams is inhabited; all-zero bits are a 0.0 matrix
// and three 0.0 lanes — a valid parameter block (every field f32).
unsafe impl Zeroable for FrameParams {}
// SAFETY: FrameParams is #[repr(C)] (no invalid repr); all four
// fields are f32-array lanes whose Pod impls live in
// engine-animation's pod module (all-fields-Pod); and the layout is
// ALREADY pinned dense by the shader_layout_pins const asserts
// directly below (112 bytes total, every field at a 16-lane offset),
// so there is no padding in the middle or on the end, and every bit
// pattern is a valid instance (all-f32 lanes; NaN payloads included).
unsafe impl Pod for FrameParams {}

// The P4 S5 layout pins (design §6.4): this Rust mirror is checked
// against the WGSL-derived layout constants the build emits from the
// COMPOSED shader sources (see `vulkan::shader_layout_pins`) — a
// drift on either side fails the build. The hand-written 112-byte
// size pin this replaces dated from Cycle 6-B; the values are the
// same, now single-sourced from the shader side.
const _: () = assert!(size_of::<FrameParams>() == shader_layout_pins::FRAME_PARAMS_SIZE);
const _: () = assert!(
    offset_of!(FrameParams, view_proj) == shader_layout_pins::FRAME_PARAMS_VIEW_PROJ_OFFSET
);
const _: () = assert!(
    offset_of!(FrameParams, light_dir) == shader_layout_pins::FRAME_PARAMS_LIGHT_DIR_OFFSET
);
const _: () = assert!(
    offset_of!(FrameParams, light_color) == shader_layout_pins::FRAME_PARAMS_LIGHT_COLOR_OFFSET
);
const _: () =
    assert!(offset_of!(FrameParams, ambient) == shader_layout_pins::FRAME_PARAMS_AMBIENT_OFFSET);
// The material tail this module writes is the WGSL MaterialParams
// block's host form (specular rgb + shininess packed as [f32; 4],
// written at the tail start — the block's only member must sit at
// offset 0 for the write to land on it).
const _: () = assert!(size_of::<[f32; 4]>() == shader_layout_pins::MATERIAL_PARAMS_SIZE);
const _: () = assert!(shader_layout_pins::MATERIAL_PARAMS_SPECULAR_OFFSET == 0);

impl FrameParams {
    pub(super) fn clear_color(&self) -> [f32; 4] {
        let [r, g, b, _] = self.ambient;
        [r, g, b, 1.]
    }

    pub(crate) fn new(view_proj: [[f32; 4]; 4], eye: [f32; 3], light: LightParams) -> Self {
        let lane = |[x, y, z]: [f32; 3], w| [x, y, z, w];
        Self {
            view_proj,
            light_dir: lane(light.dir_toward_light, eye[0]),
            light_color: lane(light.light_color, eye[1]),
            ambient: lane(light.ambient, eye[2]),
        }
    }
}

/// R10: one chunk-plan item's destination — the mesh (item 0), the
/// R11 index buffer (item 1, an indexed scene only), or the texture
/// at the table index (the pure plan's `slice.item` indexes the
/// item list this enum zips).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChunkTarget {
    Mesh,
    Indices,
    Texture(usize),
}

#[derive(Default)]
pub(crate) struct CornerResources {
    pub layout: ftypes::DescriptorSetLayout,
    pool: ftypes::DescriptorPool,
    /// One descriptor set per attached material (the description's
    /// table length — validated at attach; the pass families'
    /// compile-time shape pins it at three today).
    sets: Vec<ftypes::DescriptorSet>,
    /// The attached albedo set's uploads, in texture-index order.
    textures: Vec<Texture>,
    sampler: SamplerPool,
    uniforms: ftypes::Buffer,
    uniform_memory: ftypes::DeviceMemory,
    mapped: *mut std::ffi::c_void,
    stride: u32,
    vertices: ftypes::Buffer,
    vertex_memory: ftypes::DeviceMemory,
    /// R11: the OPTIONAL index buffer — the uploaded
    /// [`crate::scene_description::IndexStream`] with its Vulkan
    /// index type (`None` on the landed nonindexed shape; the lit,
    /// depth and reflection draws bind it and issue
    /// `cmd_draw_indexed` when present).
    indices: Option<(ftypes::Buffer, ftypes::DeviceMemory, ftypes::IndexType)>,
    /// R11: the LIVE draw stream's per-material table — the vertex
    /// ranges on the landed nonindexed shape (IDENTICAL to
    /// `draws.ranges()`, the additive byte-identity) and the INDEX
    /// ranges on an indexed scene (the admitted primitives'
    /// [`crate::scene_description::AdmittedPrimitive::indices`]).
    /// Every stream-space consumer — the culling planner's material
    /// table, the reflection's material resolution, the ground
    /// roles — reads THIS table.
    stream_table: Vec<Range<u32>>,
    /// R11: the flat default's lit pairs — `(material, whole stream
    /// range)` in material order, the EXACT list the unculled lit
    /// loop draws (the no-plan arm of [`Self::draw`]; one pair per
    /// material, byte-identical to the landed loop's
    /// sets-zip-ranges sequence).
    default_lit: Vec<(u32, Range<u32>)>,
    /// R11: the admitted SPATIAL GROUPS (the conservative CPU
    /// culling's granularity; EMPTY on the flat default — the frame
    /// flow plans nothing and every draw is whole).
    groups: Vec<PrimitiveGroup>,
    /// The attached material table (kept for the downstream
    /// pass-family builders — the shadow/reflection material tails
    /// and the albedo-index mapping — and the table-length checks
    /// that used to read `lit_scene::materials()` directly).
    materials: Vec<Material>,
    /// The attached wet ground plan (R4's generalized form — `None`
    /// on a DRY scene: no receiver, no reflected roles, the redraws
    /// draw nothing; the legacy bridge always lifts a plan).
    ground: Option<GroundPlan>,
    /// One pooled sampler handle per material, shared across passes.
    /// Only the immutable comparison route omits this table.
    per_material_samplers: Option<Vec<ftypes::Sampler>>,
    /// Unresolved submissions retained if resource construction fails.
    /// The context moves this partial state to scene quarantine instead
    /// of losing the tickets with the builder's error return.
    build_tickets: Option<UploadTicketAggregate>,
}

impl CornerResources {
    fn record_build_ticket(&mut self, ticket: UploadTicket) {
        self.build_tickets
            .get_or_insert_with(UploadTicketAggregate::default)
            .push(ticket);
    }

    /// Builds the scene resources from a VALIDATED description
    /// (the caller — the context's attach step — validates whole
    /// first; a refusal here never happens for a validated
    /// description). A pre-submit construction failure releases its
    /// partials; a post-submit failure moves the partial state and its
    /// unresolved tickets to quarantine instead of destroying live
    /// destinations.
    ///
    /// T03 (the transaction) + R10 (the aggregation): returns the
    /// build's flushed batches' [`UploadTicketAggregate`] too — the
    /// identity the attach transaction tracks until the drain proves
    /// readiness (`None` on the pool-unavailable fallback arm, whose
    /// per-object uploads complete inline; the monolithic path's
    /// aggregate holds at most the one deferred ticket; the chunked
    /// path's holds the chunks' unresolved tickets, publication only
    /// after every chunk succeeded).
    pub fn new(
        ctx: &mut VulkanContext,
        program: &SceneProgram,
        policy: crate::renderer::ExperimentalScenePolicy,
    ) -> Result<(Self, Option<UploadTicketAggregate>), RendererError> {
        let mut state = Self::default();
        let ticket = match state.build(ctx, program, policy) {
            Ok(ticket) => ticket,
            Err(e) => {
                if state
                    .build_tickets
                    .as_ref()
                    .is_some_and(|tickets| !tickets.is_empty())
                {
                    let tickets = state.build_tickets.take();
                    ctx.quarantine_scene_resources(state, tickets);
                } else {
                    state.destroy(ctx);
                }
                return Err(e);
            }
        };
        Ok((state, ticket))
    }

    fn build(
        &mut self,
        ctx: &mut VulkanContext,
        program: &SceneProgram,
        policy: crate::renderer::ExperimentalScenePolicy,
    ) -> Result<Option<UploadTicketAggregate>, RendererError> {
        let materials = &program.materials;
        self.materials = materials.clone();
        // CA-14/CA-15: the TYPED admission — the same whole
        // validation `SceneProgram::admit` performed at attach
        // (idempotent, pure, attach-time-cheap), producing the
        // retained DrawTable. The program is pre-admitted by the
        // attach path, so this cannot refuse; running it here keeps
        // the RETAINED table typed by construction. R11: the whole
        // ADMITTED form is re-derived the same way — the vertex
        // table, the OPTIONAL index stream and its table, the
        // primitives' local bounds, the spatial groups, and the
        // generalized ground plan (the double-validation the landed
        // build already practiced, extended to the program's whole
        // contract).
        let admitted = program.admit()?;
        // R11: the stream's Vulkan index type (None on the flat
        // default — no buffer, no type).
        let index_type = admitted.indices.as_ref().map(|stream| match stream {
            crate::scene_description::IndexStream::U16(_) => ftypes::IndexType::UINT16,
            crate::scene_description::IndexStream::U32(_) => ftypes::IndexType::UINT32,
        });
        self.stream_table = admitted
            .primitives
            .iter()
            .map(|primitive| primitive.draw_range().clone())
            .collect();
        self.default_lit = self
            .stream_table
            .iter()
            .enumerate()
            .map(|(material, range)| (material as u32, range.clone()))
            .collect();
        self.groups = admitted.groups.clone();
        self.ground = admitted.ground.clone();
        // P5 R3 (A20, design §4.3): the attach's whole staging phase —
        // the mesh VBO and EVERY albedo texture — rides ONE pool
        // batch (one submit, one fence). The flush is DEFERRED and
        // sits at the very END of this build: every fallible step
        // above (and every CA-01 knob) fires with the batch still
        // OPEN — an abort reclaims the staged regions with nothing
        // submitted, so the partial-failure destroy below never races
        // a pending copy — while the submission itself overlaps the
        // pipeline-group build that follows this build in
        // `Renderer::attach_scene` (the meaningful independent work:
        // shader compilation), with the wait landing at the attach's
        // drain, before any first use. `None` (the pool unavailable
        // on this device) keeps the retained per-object path.
        // T16 §5.1: the typed begin — `Ok(None)` is the per-object
        // fallback (the sticky unsupported-memory arm, or a TRANSIENT
        // pressure failure that retries the backing next call); a
        // device error at the pool propagates (never masked).
        // R10 (the project-review rendering audit): the joint staging
        // demand is PLANNED from the scene counts BEFORE anything
        // stages — the mesh plus every albedo, alignment-rounded
        // (the pure model's `attach_staging_total`). Two shapes
        // follow:
        //
        // - the JOINT demand fits the pool's cap (every shipped
        //   attach, ~1 MiB): ONE batch exactly as before, its backing
        //   now RESERVED once for the whole demand (the
        //   "reserve from scene counts" item — one growth event
        //   where the per-item growth took two or three; the staged
        //   byte layout and the recorded copies are UNCHANGED, so
        //   every capture/digest pin holds).
        // - the joint demand EXCEEDS the cap (several individually
        //   admissible assets — the audit's scenario, a typed
        //   `StagingCapacity` refusal before this lane): the BOUNDED
        //   CHUNK arm — the pure `plan_upload_chunks` splits the
        //   demand under the chunk budget, each chunk its own batch
        //   flushed and waited INLINE (the region recycles between
        //   chunks, so the backing serves every chunk from the same
        //   quantum), a single texture larger than the budget tiling
        //   its copies on ROW boundaries (the pure
        //   `plan_tiled_copies` arithmetic — the tiles are the chunk
        //   planner's grain-slices, one face), and the flushed
        //   batches' tickets aggregating into the ATTACH
        //   TRANSACTION's identity (publication only after every
        //   chunk succeeds; a stuck chunk's destinations quarantine
        //   under its own ticket — the T03 semantics, per chunk).
        // CA-14 (Q06): the TYPED extent — the upload consumes the
        // same shape the admission matched the bytes against (the
        // description's `albedo_extent`, single-sourced from the
        // generator's constants through `TextureExtent`). R11: the
        // generalized tier's PER-ASSET form — every asset's plan
        // derives from its OWN role and extent
        // ([`plan_texture_upload`]); the legacy bridge's
        // grandfathered set (every asset PROC_ALBEDO, single level)
        // produces the IDENTICAL plans and bytes the uniform form
        // issued, so every existing attach's staging demand, chunk
        // plan and recorded copies are byte-identical.
        let upload_plans: Vec<TextureUploadPlan> = program
            .textures
            .iter()
            .map(|asset| plan_texture_upload(asset.role, (asset.extent.width, asset.extent.height)))
            .collect();
        let mesh_bytes = engine_animation::pod::cast_slice(&program.mesh.vertices);
        // R11: the index stream's bytes (None on the flat default —
        // zero demand, the additive byte-identity).
        let index_bytes: &[u8] = admitted
            .indices
            .as_ref()
            .map_or(&[][..], |stream| stream.bytes());
        let texture_lens: Vec<u64> = program
            .textures
            .iter()
            .map(|asset| asset.bytes.len() as u64)
            .collect();
        // §3.2 (IDEA-BOARD): the chain-bearing plans' OFFLINE chains,
        // generated ONCE here (the same generator call the upload
        // sites ran inline — no second generation) so the packed
        // totals join the pooled demand the reserve covers, and both
        // arms below consume the stored chains. Built ONLY when some
        // plan is chain-bearing: a single-level attach (every shipped
        // scene today — the D-G5-1 grandfather) allocates nothing
        // here and every existing attach is byte-identical.
        let chains: Option<Vec<Option<Vec<MipLevel>>>> =
            if upload_plans.iter().any(|plan| plan.mip_levels > 1) {
                Some(
                    program
                        .textures
                        .iter()
                        .zip(&upload_plans)
                        .map(|(asset, plan)| {
                            if plan.mip_levels > 1 {
                                // COOK (experimental): a PRESENT chain
                                // is consumed as-is — the pre-cooked
                                // levels a cooked artifact carried
                                // (admission validated them against
                                // the plan's own depth and the floor
                                // rule; the bytes are the runtime's
                                // own generator's output by the
                                // cook's central invariant). `None`
                                // is the generate-at-attach
                                // grandfather, byte-identical.
                                if let Some(chain) = &asset.cooked {
                                    return Ok(Some(chain.clone()));
                                }
                                // RENDER-02: the generator refuses a
                                // malformed base typed — no
                                // assert-panic on this public attach
                                // path.
                                Ok(Some(super::textures::generate_mip_chain(
                                    plan.semantics,
                                    ftypes::Extent2D {
                                        width: asset.extent.width,
                                        height: asset.extent.height,
                                    },
                                    &asset.bytes,
                                )?))
                            } else {
                                Ok(None)
                            }
                        })
                        .collect::<Result<Vec<_>, RendererError>>()?,
                )
            } else {
                None
            };
        // §3.2: the per-texture chain slot, by INDEX. `chains` is
        // `None` when no plan is chain-bearing (a single-level
        // attach allocates nothing for chains) — and an absent
        // `chains` is an EMPTY slot list, so the texture loops must
        // NEVER zip against it: zipping an empty iterator TRUNCATES
        // the loop to zero iterations, dropping every texture from
        // the attach (the CI corrective — the lavapipe gate caught
        // the empty-textures attach panicking at the descriptor
        // write, run 46605756221, corner.rs's
        // `self.textures[mat.texture as usize]` with len 0). Indexed
        // access yields `None` per texture instead, exactly the
        // single-level grandfather's shape.
        let chain_at = |index: usize| -> Option<&[MipLevel]> {
            chains.as_ref().and_then(|slots| slots[index].as_deref())
        };
        let mut staging_batch = ctx.begin_staging_batch()?;
        // The POOLED demand: the mesh, the R11 index buffer, and every
        // texture's STAGED bytes — a single-level plan's own bytes, a
        // chain-bearing plan's whole packed chain (§3.2: the chain
        // rides the shared batch through the pooled per-level copies,
        // so its bytes join the joint demand the reserve covers and
        // the cap bounds).
        let pooled_texture_lens: Vec<u64> = program
            .textures
            .iter()
            .zip(&upload_plans)
            .enumerate()
            .map(|(index, (asset, plan))| match chain_at(index) {
                Some(chain) => super::textures::mip_chain_staged_bytes(plan.format, chain),
                None => Ok(asset.bytes.len() as u64),
            })
            .collect::<Result<Vec<_>, RendererError>>()?;
        let pooled_total = attach_staging_total(mesh_bytes.len() as u64, &pooled_texture_lens)
            + (index_bytes.len() as u64).next_multiple_of(STAGING_REGION_ALIGN);
        let chunked = staging_batch.is_some() && attach_needs_chunks(pooled_total);
        self.build_tickets = Some(UploadTicketAggregate::default());
        if chunked {
            // The pool cannot serve the joint demand in one batch:
            // close the just-opened (empty — nothing staged) batch
            // and drive the PURE chunk plan instead.
            drop(staging_batch.take());
            // R10/§3.2: the chain-bearing textures (the G5
            // world-material role) ride the RETAINED per-object arm
            // here — the chunk tiler is single-level, so a chain can
            // neither contribute to the chunk plan nor tile across
            // chunks (their packed totals DO count toward the joint
            // demand that selected this arm — the honest accounting —
            // but their upload stays upload_mip_chain's own submit).
            // The single-level textures are the plan's items, in
            // texture order.
            let mut staged: Vec<Option<Texture>> = (0..texture_lens.len()).map(|_| None).collect();
            let result = (|| -> Result<(), RendererError> {
                let mut groups: Vec<(crate::residency::TextureIdentity, Vec<usize>)> = Vec::new();
                let mut group_positions: std::collections::BTreeMap<
                    crate::residency::TextureIdentity,
                    usize,
                > = std::collections::BTreeMap::new();
                let mut adopted = vec![false; texture_lens.len()];
                let mut chunk_item = vec![true; texture_lens.len()];
                if crate::residency::active(ctx) {
                    for (index, (asset, plan)) in
                        program.textures.iter().zip(&upload_plans).enumerate()
                    {
                        if plan.mip_levels > 1 {
                            continue;
                        }
                        let identity = crate::residency::identity_single_level(
                            plan.format.as_raw(),
                            asset.extent.width,
                            asset.extent.height,
                            &asset.bytes,
                        );
                        if let Some(&position) = group_positions.get(&identity) {
                            groups[position].1.push(index);
                            chunk_item[index] = false;
                        } else {
                            group_positions.insert(identity, groups.len());
                            groups.push((identity, vec![index]));
                        }
                    }
                    for (identity, indices) in &groups {
                        let mut any = false;
                        for &index in indices {
                            if let Some(texture) = crate::residency::adopt(ctx, *identity)? {
                                staged[index] = Some(texture);
                                adopted[index] = true;
                                any = true;
                            }
                        }
                        if any && !indices.iter().all(|index| adopted[*index]) {
                            return Err(RendererError::Vulkan(
                                "inconsistent residency adoption within one chunked row".into(),
                            ));
                        }
                    }
                }
                let mut items: Vec<UploadItem> = Vec::with_capacity(texture_lens.len() + 2);
                let mut targets: Vec<ChunkTarget> = Vec::with_capacity(texture_lens.len() + 2);
                // The mesh first (the monolithic path's own order).
                items.push(UploadItem {
                    bytes: mesh_bytes.len() as u64,
                    grain: 1,
                });
                targets.push(ChunkTarget::Mesh);
                // R11: the index buffer second (an indexed scene's
                // whole-stream draw fetches through it; a buffer's grain
                // is 1 — any byte boundary).
                if !index_bytes.is_empty() {
                    items.push(UploadItem {
                        bytes: index_bytes.len() as u64,
                        grain: 1,
                    });
                    targets.push(ChunkTarget::Indices);
                }
                for (index, (asset, plan)) in program.textures.iter().zip(&upload_plans).enumerate()
                {
                    if plan.mip_levels > 1 {
                        // §3.2 boundary: the chunked attach's chain-bearing
                        // textures keep the RETAINED per-object arm — the
                        // R10 chunk tiler is single-level (a chain's
                        // per-level copies cannot row-tile), so a
                        // jointly-oversized attach uploads its chains
                        // through `upload_mip_chain`'s own submit exactly
                        // as before (recorded; no consumer composes this
                        // shape today).
                        let chain = chain_at(index).expect("a chain-bearing plan holds its chain");
                        staged[index] = Some(Texture::upload_mip_chain(ctx, plan.format, chain)?);
                        continue;
                    }
                    if adopted[index] || !chunk_item[index] {
                        continue;
                    }
                    items.push(UploadItem {
                        bytes: asset.bytes.len() as u64,
                        grain: (asset.extent.width as u64 * texel_bytes(plan.format)?).max(1),
                    });
                    targets.push(ChunkTarget::Texture(index));
                }
                let chunk_plan = plan_upload_chunks(&items, STAGING_CHUNK_BUDGET_BYTES);
                let mut mesh_created = false;

                for chunk in &chunk_plan.chunks {
                    let mut batch = ctx.begin_staging_batch()?.ok_or_else(|| {
                        RendererError::Vulkan(
                            "the chunked attach requires the staging pool (a transient \
                         backing failure — retry the attach)"
                                .into(),
                        )
                    })?;
                    // The chunk's own quantum, reserved once (the region
                    // recycles between chunks — the backing stays at the
                    // chunk budget's power of two, never the joint demand).
                    batch.reserve(chunk.bytes)?;
                    for slice in &chunk.slices {
                        let target = targets[slice.item];
                        let start = slice.byte_range.start as usize;
                        let end = slice.byte_range.end as usize;
                        match target {
                            ChunkTarget::Mesh => {
                                if !mesh_created {
                                    // The pair at the mesh's FULL size;
                                    // the slices copy into their own
                                    // destination offsets. resources.rs
                                    // is migrated (L3g) — the usage flag
                                    // and the returned handles are this
                                    // module's currency: the assignments
                                    // below are same-typed handoffs (the
                                    // seam collapsed at resources.rs's
                                    // own landing — the L3b truth-up
                                    // law).
                                    let (vertices, vertex_memory) =
                                        create_device_local_buffer_pair(
                                            batch.ctx(),
                                            ftypes::BufferUsageFlags::VERTEX_BUFFER,
                                            mesh_bytes.len() as ftypes::DeviceSize,
                                        )?;
                                    self.vertices = vertices;
                                    self.vertex_memory = vertex_memory;
                                    mesh_created = true;
                                    // L3i (the staging migration — the seam
                                    // this site's own comment named as
                                    // collapsing here): staging.rs is this
                                    // module's same currency now — the pair
                                    // is a same-typed handoff (the L3b
                                    // truth-up law).
                                    batch.register_destination(
                                        super::staging::StagingDestination::Buffer {
                                            buffer: self.vertices,
                                            memory: self.vertex_memory,
                                        },
                                    );
                                } else {
                                    // A later chunk's mesh slice: the pair
                                    // registers with EVERY chunk that
                                    // copies into it (the stuck-chunk
                                    // quarantine's ownership). The seam
                                    // above is COLLAPSED for this site too
                                    // (the same-typed handoff).
                                    batch.register_destination(
                                        super::staging::StagingDestination::Buffer {
                                            buffer: self.vertices,
                                            memory: self.vertex_memory,
                                        },
                                    );
                                }
                                let region = batch.stage(&mesh_bytes[start..end])?;
                                batch.record_buffer_copy(
                                    self.vertices,
                                    slice.byte_range.start as ftypes::DeviceSize,
                                    region,
                                );
                                // CA-01 fault knob: the vertex pair exists.
                                ctx.check_lifecycle_fault(
                                    crate::LifecycleFaultSite::SceneVertices,
                                )?;
                            }
                            ChunkTarget::Indices => {
                                // R11: the index buffer — the mesh pair's
                                // own shape with INDEX_BUFFER usage (the
                                // lit/depth/reflection draws fetch through
                                // it on an indexed scene). The FIRST slice
                                // creates the pair at the stream's FULL
                                // size; later chunks only register and copy
                                // into their own offsets (the stuck-chunk
                                // quarantine's ownership, the mesh's own
                                // discipline). resources.rs is migrated
                                // (L3g) — the helper's handles are this
                                // module's currency (the seam collapsed at
                                // its own landing); L3i (the staging
                                // migration): the staged destination below
                                // COLLAPSED too — staging.rs is this
                                // module's same currency now (the same-typed
                                // handoff, the L3b truth-up law).
                                let (buffer, memory) = match self.indices {
                                    Some((buffer, memory, _)) => (buffer, memory),
                                    None => {
                                        let created = create_device_local_buffer_pair(
                                            batch.ctx(),
                                            ftypes::BufferUsageFlags::INDEX_BUFFER,
                                            index_bytes.len() as ftypes::DeviceSize,
                                        )?;
                                        let index_type =
                                            index_type.expect("the staged stream implies the type");
                                        self.indices = Some((created.0, created.1, index_type));

                                        created
                                    }
                                };
                                batch.register_destination(
                                    super::staging::StagingDestination::Buffer { buffer, memory },
                                );
                                let region = batch.stage(&index_bytes[start..end])?;
                                batch.record_buffer_copy(
                                    buffer,
                                    slice.byte_range.start as ftypes::DeviceSize,
                                    region,
                                );
                                // CA-01 fault knob: the scene's vertex-data
                                // site (the index buffer is the mesh's own
                                // lifecycle class — created beside it,
                                // released beside it).
                                ctx.check_lifecycle_fault(
                                    crate::LifecycleFaultSite::SceneVertices,
                                )?;
                            }
                            ChunkTarget::Texture(index) => {
                                if adopted[index] {
                                    continue;
                                }
                                let asset = &program.textures[index];
                                let plan = &upload_plans[index];
                                let extent_2d = ftypes::Extent2D {
                                    width: asset.extent.width,
                                    height: asset.extent.height,
                                };
                                let row_bytes =
                                    (asset.extent.width as u64 * texel_bytes(plan.format)?).max(1);
                                if staged[index].is_none() {
                                    // The image WHOLE (the tiles copy into
                                    // their own row offsets); the packing
                                    // check re-runs inside.
                                    staged[index] = Some(Texture::create_pooled_image(
                                        ctx,
                                        plan.format,
                                        extent_2d,
                                        texture_lens[index],
                                    )?);
                                    // Interior seam: COLLAPSED at L3k —
                                    // textures.rs's faces are the ffi
                                    // transcription now, so the destination
                                    // handles are same-typed handoffs (the
                                    // value-identical raw seams DELETED, not
                                    // accumulated — the L3b truth-up law).
                                    batch.register_destination(
                                        super::staging::StagingDestination::Image {
                                            image: staged[index]
                                                .as_ref()
                                                .expect("just created")
                                                .image,
                                            memory: staged[index]
                                                .as_ref()
                                                .expect("just created")
                                                .memory,
                                            view: staged[index]
                                                .as_ref()
                                                .expect("just created")
                                                .view,
                                            identity: staged[index]
                                                .as_ref()
                                                .expect("just created")
                                                .identity,
                                        },
                                    );
                                } else {
                                    let texture = staged[index].as_ref().expect("created above");
                                    // Interior seam: COLLAPSED at L3k — as
                                    // above (same-typed handoffs; the raw
                                    // seams DELETED, not accumulated).
                                    batch.register_destination(
                                        super::staging::StagingDestination::Image {
                                            image: texture.image,
                                            memory: texture.memory,
                                            view: texture.view,
                                            identity: texture.identity,
                                        },
                                    );
                                }
                                let texture = staged[index].as_ref().expect("created above");
                                // The tile: a contiguous run of WHOLE rows
                                // (the slice's grain is the row bytes).
                                let row_start = (slice.byte_range.start / row_bytes) as u32;
                                let rows = ((end - start) as u64 / row_bytes) as u32;
                                let region = batch.stage(&asset.bytes[start..end])?;
                                let first = slice.byte_range.start == 0;
                                let last = slice.byte_range.end == texture_lens[index];
                                batch.record_tiled_texture_copy(
                                    super::staging::TiledTextureCopySpec {
                                        // Interior seam: COLLAPSED at L3k —
                                        // the texture's image face is this
                                        // module's ffi currency now (same-typed
                                        // handoff; the raw seam DELETED, not
                                        // accumulated).
                                        image: texture.image,
                                        extent: ftypes::Extent3D {
                                            width: asset.extent.width,
                                            height: asset.extent.height,
                                            depth: 1,
                                        },
                                        row_start,
                                        rows,
                                        region,
                                        pre_barrier: first,
                                        post_barrier: last,
                                    },
                                );
                                // CA-01 fault knob: the just-created
                                // texture exists (the ordinal selects).
                                ctx.check_lifecycle_fault(crate::LifecycleFaultSite::SceneTexture)?;
                            }
                        }
                    }
                    // The chunk's ONE submit — INLINE (the region recycles
                    // before the next chunk's staging; the bounded
                    // per-chunk wait is the chunk arm's cost, the joint
                    // cap's price). T03 §3.3 per chunk: a stuck chunk's
                    // destinations move to its ticket's quarantine — the
                    // partial state below DETACHES them so this build's
                    // failure destroy never races the pending copies.
                    match batch.flush(FlushMode::InlineWait) {
                        FlushDisposition::Completed => {}
                        FlushDisposition::NotSubmitted(error) => return Err(error),
                        FlushDisposition::SubmittedUnwaited {
                            error,
                            ticket,
                            destinations,
                        } => {
                            self.record_build_ticket(ticket);
                            detach_chunk_destinations(self, &mut staged, &destinations);
                            return Err(error);
                        }
                        // Structurally impossible in InlineWait mode; the
                        // defended arm tracks the ticket anyway.
                        FlushDisposition::Deferred { ticket } => self.record_build_ticket(ticket),
                    }
                }
                for (identity, indices) in &groups {
                    if adopted[indices[0]] {
                        continue;
                    }
                    let original = indices[0];
                    let texture = staged[original]
                        .as_mut()
                        .expect("the first identity index was staged");
                    crate::residency::record_upload(
                        ctx,
                        *identity,
                        texture,
                        texture_lens[original],
                    );
                    for &duplicate in &indices[1..] {
                        let texture = crate::residency::adopt(ctx, *identity)?
                            .expect("the completed upload is resident");
                        staged[duplicate] = Some(texture);
                        adopted[duplicate] = true;
                    }
                }
                Ok(())
            })();
            if let Err(error) = result {
                cleanup_chunked_textures(ctx, &mut staged);
                return Err(error);
            }
            self.textures = staged
                .into_iter()
                .map(|texture| texture.expect("every texture staged through its chunk slices"))
                .collect();
        } else {
            // The monolithic path (every shipped attach): today's
            // single batch, its backing RESERVED once for the whole
            // scene-count demand (the byte layout unchanged — only
            // the backing's growth consolidates).
            if let Some(batch) = staging_batch.as_mut() {
                batch.reserve(pooled_total)?;
            }
            // resources.rs is migrated (L3g) — the same helpers as the
            // chunked arm; the usage flags and the returned handles are
            // this module's currency: the assignments below are
            // same-typed handoffs (the seam collapsed at resources.rs's
            // own landing — the L3b truth-up law).
            let (vertices, vertex_memory) = match &mut staging_batch {
                Some(batch) => create_device_local_buffer_staged(
                    batch,
                    ftypes::BufferUsageFlags::VERTEX_BUFFER,
                    mesh_bytes,
                ),
                None => create_device_local_buffer_with_data(
                    ctx,
                    ftypes::BufferUsageFlags::VERTEX_BUFFER,
                    mesh_bytes,
                ),
            }?;
            self.vertices = vertices;
            self.vertex_memory = vertex_memory;
            // CA-01 fault knob: the vertex pair exists — a plan armed
            // here fires with it created, exercising this build's own
            // partial-failure release below.
            ctx.check_lifecycle_fault(crate::LifecycleFaultSite::SceneVertices)?;
            // R11: the index buffer rides the SAME batch, directly
            // after the mesh (an indexed scene's whole-stream draws
            // fetch through it; `None` on the flat default stages
            // nothing — the additive byte-identity).
            if !index_bytes.is_empty() {
                let (buffer, memory) = match &mut staging_batch {
                    Some(batch) => create_device_local_buffer_staged(
                        batch,
                        ftypes::BufferUsageFlags::INDEX_BUFFER,
                        index_bytes,
                    ),
                    None => create_device_local_buffer_with_data(
                        ctx,
                        ftypes::BufferUsageFlags::INDEX_BUFFER,
                        index_bytes,
                    ),
                }?;
                let index_type = index_type.expect("the staged stream implies the type");
                // resources.rs is migrated (L3g) — the helper's handles
                // are this module's currency: a same-typed handoff at
                // the assignment (the seam collapsed at resources.rs's
                // own landing).
                self.indices = Some((buffer, memory, index_type));
                // CA-01 fault knob: the scene's vertex-data site (the
                // index pair exists beside the mesh pair).
                ctx.check_lifecycle_fault(crate::LifecycleFaultSite::SceneVertices)?;
            }
            for (index, (asset, plan)) in program.textures.iter().zip(&upload_plans).enumerate() {
                // G5/§3.2: the plan's DEPTH selects the upload form — a
                // single-level plan (the grandfathered procedural role,
                // pixel art, the glyph atlas) rides the existing pooled
                // single-level path byte-identically; a chain-bearing
                // plan (a world-material role) rides the pooled
                // PER-LEVEL COPIES through the OPEN batch (ONE
                // `TextureCopyMips` record, the attach's ONE
                // submission — the staged bytes and the executed
                // command sequence are the retained form's own) when
                // the pool serves it, and the retained form stays the
                // pool-unavailable arm.
                let extent_2d = ftypes::Extent2D {
                    width: asset.extent.width,
                    height: asset.extent.height,
                };
                let texture = if let Some(chain) = chain_at(index) {
                    match &mut staging_batch {
                        Some(batch) => Texture::upload_mip_chain_in(batch, ctx, plan.format, chain),
                        None => Texture::upload_mip_chain(ctx, plan.format, chain),
                    }?
                } else {
                    match &mut staging_batch {
                        Some(batch) => {
                            Texture::upload_in(batch, ctx, plan.format, extent_2d, &asset.bytes)
                        }
                        None => Texture::upload(ctx, plan.format, extent_2d, &asset.bytes),
                    }?
                };
                self.textures.push(texture);
                // CA-01 fault knob: the just-pushed texture exists (the
                // ordinal selects which of the table's textures).
                ctx.check_lifecycle_fault(crate::LifecycleFaultSite::SceneTexture)?;
            }
        }
        self.sampler = SamplerPool::with_address_mode(ctx, ftypes::SamplerAddressMode::REPEAT)?;
        // CA-01 fault knob: the sampler pool exists.
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::SceneSampler)?;
        // Resolve the admitted material indices once. The comparison
        // path alone relies on a single immutable sampler.
        let per_material_samplers = match policy {
            crate::renderer::ExperimentalScenePolicy::ImmutableFirstAsset => None,
            crate::renderer::ExperimentalScenePolicy::PerMaterialSamplers => Some(
                materials
                    .iter()
                    .map(|mat| {
                        let plan = &upload_plans[mat.texture as usize];
                        self.sampler.ensure_for(ctx, plan.filtering)
                    })
                    .collect::<Result<Vec<_>, RendererError>>()?,
            ),
        };
        self.per_material_samplers = per_material_samplers;
        let scene_sampler = self.sampler.ensure_for(
            ctx,
            upload_plans
                .first()
                .map_or(crate::textures::AssetSamplerPolicy::Nearest, |plan| {
                    plan.filtering
                }),
        )?;

        // COLLAPSED at the context-residue landing (L3h — the L3c
        // ruling's designated collapse point, the lead's one-stroke
        // trio): the context's `ffi_instance` face landed (the
        // `create_instance` local BECAME the field), so this
        // instance-level property query rides our instance chain — the
        // wrapper carries the unsafe inside; the manifest's Lifetime
        // invariant (the context's own live handles) is unchanged, and
        // the limits are a plain copy this build reads. The
        // physical-device field is the ffi transcription, so the query
        // reads it directly. Identical to sky_draw's query.
        let limits = ctx
            .ffi_instance()
            .get_physical_device_properties(ctx.physical_device)
            .limits;
        let stride = (size_of::<FrameParams>() as u64)
            .next_multiple_of(limits.min_uniform_buffer_offset_alignment.max(1));
        self.stride = u32::try_from(stride)
            .map_err(|_| RendererError::Vulkan("dynamic UBO offset exceeds u32".into()))?;
        // resources.rs is migrated (L3g) — the usage flag and the
        // returned handles are this module's currency: the assignments
        // below are same-typed handoffs (the seam collapsed at
        // resources.rs's own landing — the sky_draw seam #2's
        // designated collapse point, the L3b truth-up law).
        let (uniforms, uniform_memory, mapped) = create_mapped_buffer(
            ctx,
            ftypes::BufferUsageFlags::UNIFORM_BUFFER,
            stride * (u64::from(FRAMES_IN_FLIGHT) + materials.len() as u64),
        )?;
        self.uniforms = uniforms;
        self.uniform_memory = uniform_memory;
        self.mapped = mapped;
        // CA-01 fault knob: the mapped uniform pair exists.
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::SceneUniforms)?;
        // The binding + pool-size construction feeds descriptors.rs —
        // migrated at L3j: the faces are this module's ftypes currency
        // (the interior seam of design §9 COLLAPSED here — the L3b
        // truth-up law). scene_sampler's face is textures.rs's sampler
        // currency — COLLAPSED at L3k: the pool's ensure_for serves
        // this module's ftypes Sampler directly (the value-identical
        // raw round-trip DELETED, not accumulated — the L3b truth-up
        // law).
        let combined = ftypes::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let dynamic = ftypes::DescriptorType::UNIFORM_BUFFER_DYNAMIC;
        let uniform = ftypes::DescriptorType::UNIFORM_BUFFER;
        let frag = ftypes::ShaderStageFlags::FRAGMENT;
        let samplers = [scene_sampler];
        // COOK item 4: binding 0's sampler POLICY — the immutable control
        // bakes ONE immutable sampler (the first asset's plan) into
        // the layout; the default leaves binding 0 NON-immutable
        // (each material's WRITE carries its own texture's policy
        // sampler — the per-material table above). The binding's
        // type, count and stages are IDENTICAL either way (the
        // comparison's descriptor-count law).
        let albedo_binding = match &self.per_material_samplers {
            Some(_) => ftypes::DescriptorSetLayoutBinding {
                binding: 0,
                descriptor_type: combined,
                descriptor_count: 1,
                stage_flags: frag,
                ..Default::default()
            },
            None => ftypes::DescriptorSetLayoutBinding {
                binding: 0,
                descriptor_type: combined,
                descriptor_count: samplers.len() as u32,
                stage_flags: frag,
                p_immutable_samplers: samplers.as_ptr(),
            },
        };
        let bindings = [
            albedo_binding,
            ftypes::DescriptorSetLayoutBinding {
                binding: 2,
                descriptor_type: dynamic,
                descriptor_count: 1,
                stage_flags: frag | ftypes::ShaderStageFlags::VERTEX,
                ..Default::default()
            },
            ftypes::DescriptorSetLayoutBinding {
                binding: 3,
                descriptor_type: uniform,
                descriptor_count: 1,
                stage_flags: frag,
                ..Default::default()
            },
        ];
        let count = materials.len() as u32;
        let sizes = [combined, dynamic, uniform].map(|ty| ftypes::DescriptorPoolSize {
            ty,
            descriptor_count: count,
        });
        let (pool, layout, sets) = create_sets_sized(ctx, &bindings, &sizes, count)?;
        // The registration MUST precede the fault knob: the check
        // fires with the set group created, and the rollback
        // (this build's own partial-failure destroy) can only
        // release what `self` owns — the battery's validator
        // caught exactly this ordering (the set group leaked when
        // the knob sat between the creation and the assignment).
        // Interior seam (design §9): COLLAPSED at L3j — create_sets_sized
        // (descriptors.rs) is migrated; the assignments are same-typed
        // handoffs (the L3b truth-up law).
        self.pool = pool;
        self.layout = layout;
        self.sets = sets;
        // CA-01 fault knob: the descriptor set group exists.
        ctx.check_lifecycle_fault(crate::LifecycleFaultSite::SceneDescriptors)?;
        for (i, mat) in materials.iter().enumerate() {
            let offset = (u64::from(FRAMES_IN_FLIGHT) + i as u64) * stride;
            let [r, g, b] = mat.specular;
            let params = [r, g, b, mat.shininess as f32];
            // Interior seam: COLLAPSED at L3k — the attached albedo
            // view is this module's ffi currency now (the raw round-
            // trip DELETED, not accumulated — the L3b truth-up law).
            // COOK item 4: under the default the write CARRIES the
            // material's own policy sampler (binding 0 is
            // non-immutable there); under the immutable control the
            // field stays null and the layout's immutable sampler
            // governs (Vulkan: pImmutableSamplers makes the write's
            // sampler field ignored).
            let image = [ftypes::DescriptorImageInfo {
                image_view: self.textures[mat.texture as usize].view,
                image_layout: ftypes::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                sampler: self
                    .per_material_samplers
                    .as_ref()
                    .map_or(ftypes::Sampler::null(), |table| table[i]),
            }];
            let frame = [ftypes::DescriptorBufferInfo {
                buffer: self.uniforms,
                offset: 0,
                range: size_of::<FrameParams>() as u64,
            }];
            let material = [ftypes::DescriptorBufferInfo {
                buffer: self.uniforms,
                offset,
                range: size_of_val(&params) as u64,
            }];
            let write = ftypes::WriteDescriptorSet {
                dst_set: self.sets[i],
                ..Default::default()
            };
            // SAFETY: disjoint aligned material tail in coherent memory, written
            // once before submission. All three descriptors stay valid until idle teardown.
            unsafe {
                self.mapped
                    .byte_add(offset as usize)
                    .cast::<[f32; 4]>()
                    .write(params);
            }
            // Fresh set from a live pool; the uniform outlives the pool
            // (the wrapper carries the unsafe inside; the Vulkan
            // contract is the caller's — the same recording the
            // unmigrated block ran, now on the same table pointers).
            ctx.ffi_device().update_descriptor_sets(
                &[
                    ftypes::WriteDescriptorSet {
                        dst_binding: 0,
                        descriptor_type: combined,
                        // The count/pointer-pair law: descriptor_count
                        // IS the same slice's len() its pointer rides.
                        descriptor_count: image.len() as u32,
                        p_image_info: image.as_ptr(),
                        ..write
                    },
                    ftypes::WriteDescriptorSet {
                        dst_binding: 2,
                        descriptor_type: dynamic,
                        descriptor_count: frame.len() as u32,
                        p_buffer_info: frame.as_ptr(),
                        ..write
                    },
                    ftypes::WriteDescriptorSet {
                        dst_binding: 3,
                        descriptor_type: uniform,
                        descriptor_count: material.len() as u32,
                        p_buffer_info: material.as_ptr(),
                        ..write
                    },
                ],
                &[],
            );
        }
        // THE BATCH'S ONE SUBMIT — deferred, and the build's LAST
        // fallible-adjacent statement by design (see the batch's
        // opening comment): everything above ran with the batch open
        // (an abort reclaims the regions, nothing submitted), and
        // from here the submission overlaps the caller's
        // pipeline-group build until the attach's drain waits it.
        // T16/T03 + R10: the flush's TYPED disposition — the Deferred
        // success carries the batch's ticket into the AGGREGATE (the
        // identity the attach transaction tracks to readiness; the
        // chunked arm's unresolved tickets joined it above), and a
        // `NotSubmitted` failure (nothing pending — the submit
        // failed) propagates as before.
        if let Some(batch) = staging_batch.as_mut() {
            match batch.flush(FlushMode::Deferred) {
                FlushDisposition::Completed => {}
                FlushDisposition::Deferred { ticket: flushed } => self.record_build_ticket(flushed),
                FlushDisposition::NotSubmitted(error) => return Err(error),
                // Structurally impossible in Deferred mode (no wait
                // runs); defended anyway — propagate, never swallow.
                FlushDisposition::SubmittedUnwaited { error, .. } => return Err(error),
            }
        }
        let tickets = self.build_tickets.take();
        Ok(
            if tickets.as_ref().is_some_and(|tickets| tickets.is_empty()) {
                None
            } else {
                tickets
            },
        )
    }

    pub fn texture_bytes(&self) -> u64 {
        self.textures.iter().map(|t| t.allocation_bytes).sum()
    }

    /// The FrameParams dynamic-uniform offset stride (one per frame
    /// slot) — the proxy draws' 6-E companion path binds the same
    /// per-slot offsets the corner mesh draws use.
    pub(crate) fn dynamic_stride(&self) -> u32 {
        self.stride
    }

    /// The material set for a material table index, or `None` outside
    /// the table (the proxy frame flow validates before recording).
    pub(crate) fn material_set(&self, material: u32) -> Option<ftypes::DescriptorSet> {
        self.sets.get(material as usize).copied()
    }

    /// The attached material table (the downstream pass-family
    /// builders' source — the shadow/reflection material tails and
    /// the table-length checks that read `lit_scene::materials()`
    /// before S2).
    pub(crate) fn materials(&self) -> &[Material] {
        &self.materials
    }

    /// Called inside the lit render pass only after this slot's fence
    /// wait (the caller writes the slot's FrameParams first — the
    /// 6-F split, so the shadowed path can write the EXTENDED block
    /// into the shadow state's own uniform instead). The 6-F
    /// parameterized form: `sets` are the per-material descriptor
    /// sets to bind (the corner's own for the unshadowed path; the
    /// shadow state's per-slot sets for the shadowed path) and
    /// `frame_offset` the FrameParams dynamic offset matching those
    /// sets' uniform buffer.
    ///
    /// R11 — the surviving-range and indexed forms, both ADDITIVE:
    /// `visible` is the frame's CAMERA culling plan (the material-
    /// sorted surviving ranges); `None` — the flat default, every
    /// scene without spatial groups — draws the retained
    /// `default_lit` pairs, the EXACT one-bind-one-draw-per-material
    /// sequence the landed loop recorded (byte-identical command
    /// stream). A plan draws only the surviving subranges (one bind
    /// and draw per `(material, range)` pair, the same call shape).
    /// An indexed scene binds its index buffer once and issues
    /// `cmd_draw_indexed` per range (the pipelines' TRIANGLE_LIST
    /// input assembly is index-agnostic — the same primitive set
    /// through either fetch path).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        ctx: &VulkanContext,
        cmd: ftypes::CommandBuffer,
        layout: ftypes::PipelineLayout,
        sets: &[ftypes::DescriptorSet],
        frame_offset: u32,
        visible: Option<&crate::scene_culling::SurvivingRanges<'_>>,
    ) {
        // SAFETY: the bound vertex buffer is the attached mesh's own
        // (and the index buffer, when the scene carries one, is the
        // admitted stream's own — every index validated in-bounds at
        // admission); all draws refer to complete triangle ranges in
        // the live stream (the typed admission's contracts: one
        // range per material, contiguous, covering, and
        // TRIANGLE-ALIGNED at every boundary — CA-15 — preserved
        // through the culling planner's whole-span intersections).
        // The sets' frame regions were written after the slot's
        // fence wait (the caller's write, the coherent-buffer
        // discipline). The wrapper methods carry the unsafe inside
        // (L2b posture) — the contract above is their precondition.
        ctx.ffi_device()
            .cmd_bind_vertex_buffers(cmd, 0, &[self.vertices], &[0]);
        if let Some(index_type) = self.index_type() {
            let (buffer, _) = self.index_binding().expect("the type implies the pair");
            ctx.ffi_device()
                .cmd_bind_index_buffer(cmd, buffer, 0, index_type);
        }
        let lit: &[(u32, Range<u32>)] = match visible {
            Some(plan) => plan.lit,
            None => &self.default_lit,
        };
        for &(material, ref range) in lit {
            let Some(set) = sets.get(material as usize) else {
                continue;
            };
            ctx.ffi_device().cmd_bind_descriptor_sets(
                cmd,
                ftypes::PipelineBindPoint::GRAPHICS,
                layout,
                0,
                &[*set],
                &[frame_offset],
            );
            if self.index_type().is_some() {
                ctx.ffi_device().cmd_draw_indexed(
                    cmd,
                    range.end - range.start,
                    1,
                    range.start,
                    0,
                    0,
                );
            } else {
                ctx.ffi_device()
                    .cmd_draw(cmd, range.end - range.start, 1, range.start, 0);
            }
        }
    }

    /// The scene's own per-material descriptor sets (the unshadowed
    /// path's `draw` binding).
    pub(crate) fn sets(&self) -> &[ftypes::DescriptorSet] {
        &self.sets
    }

    /// The skinned proxy path's descriptor companions (the Era-2
    /// sibling sets bind the scene's OWN uniform/texture/sampler
    /// resources — the accessors skinned_draw's set writes need).
    /// The uniform buffer handle (FrameParams regions + the material
    /// tail).
    pub(crate) fn uniform_buffer(&self) -> ftypes::Buffer {
        self.uniforms
    }
    /// The plain FrameParams block's byte size (binding 2's range).
    pub(crate) fn frame_params_size() -> u64 {
        std::mem::size_of::<FrameParams>() as u64
    }
    /// Material `i`'s immutable tail offset in the uniform buffer
    /// (binding 3's static offset — the same arithmetic the scene's
    /// own set writes use).
    pub(crate) fn material_offset(&self, material: usize) -> u64 {
        (u64::from(FRAMES_IN_FLIGHT) + material as u64) * u64::from(self.stride)
    }
    /// Material `i`'s albedo texture view (mapped through the
    /// attached table — the material's OWN texture index, which the
    /// corner authoring happens to make equal to the material
    /// index).
    pub(crate) fn texture_view(&self, material: usize) -> ftypes::ImageView {
        // Interior seam: COLLAPSED at L3k — the attached texture table
        // is this module's ffi currency now (same-typed handoff; the
        // raw round-trip DELETED, not accumulated — the L3b truth-up
        // law).
        self.textures[self.materials[material].texture as usize].view
    }
    /// The nearest-addressing sampler (binding 0's immutable
    /// sampler — the scene sets' own choice). G5: the attached set's
    /// policy sampler — the grandfathered procedural role's NEAREST
    /// (the proxy companions match the scene set's sampling exactly; a
    /// role-bearing description routes this through the policy when
    /// G4 lands its per-texture roles).
    pub(crate) fn nearest_sampler(&self) -> ftypes::Sampler {
        // Interior seam: COLLAPSED at L3k — the sampler pool is this
        // module's ffi currency now (same-typed handoff; the raw
        // round-trip DELETED, not accumulated — the L3b truth-up law).
        self.sampler.nearest()
    }

    /// The FrameParams dynamic-uniform stride (the unshadowed path's
    /// per-slot offsets).
    pub(crate) fn frame_stride(&self) -> u32 {
        self.stride
    }

    /// Writes one slot's FrameParams region (the write half of `draw`,
    /// split for the 6-F shadowed path, which writes the EXTENDED
    /// block into the shadow state's own uniform instead).
    ///
    /// # Safety
    /// `slot` must be owned (its fence wait passed).
    pub(crate) unsafe fn write_frame(&self, slot: usize, params: &FrameParams) {
        let offset = slot as u32 * self.stride;
        // SAFETY: the coherent frame regions do not overlap other
        // slots or the immutable material tail.
        unsafe {
            self.mapped
                .byte_add(offset as usize)
                .cast::<FrameParams>()
                .write(*params);
        }
    }

    /// The scene's own FrameParams uniform buffer (the Era-1 wet
    /// reflection's ground re-draw binds THE TRUE camera's regions
    /// — the same buffer the scene mesh draws read — at its own
    /// binding 3).
    pub(crate) fn frame_buffer(&self) -> ftypes::Buffer {
        self.uniforms
    }

    /// The attached mesh's vertex buffer and the LIVE draw stream's
    /// per-material ranges (the typed admission's stream-space view
    /// — the vertex ranges on the flat default, VERBATIM the landed
    /// fact; the INDEX ranges on an indexed scene). The shadow
    /// state's depth-only pass, the reflection's receiver/redraws
    /// and the mirror pass's material resolution draw through them.
    pub(crate) fn mesh(&self) -> (ftypes::Buffer, &[Range<u32>]) {
        (self.vertices, &self.stream_table)
    }

    /// R11: the optional index binding — the uploaded stream's
    /// buffer and its Vulkan index type (U16/U32), `None` on the
    /// landed nonindexed shape.
    pub(crate) fn index_binding(&self) -> Option<(ftypes::Buffer, ftypes::IndexType)> {
        let (buffer, _, index_type) = self.indices?;
        Some((buffer, index_type))
    }

    /// R11: the index TYPE alone (the draw arms that already hold
    /// the buffer).
    fn index_type(&self) -> Option<ftypes::IndexType> {
        self.index_binding().map(|(_, index_type)| index_type)
    }

    /// R11: the LIVE draw stream's whole length — the vertex count
    /// on the flat default (the depth pass's whole-mesh draw count,
    /// the typed admission fact), the index stream's length on an
    /// indexed scene (the whole-stream `cmd_draw_indexed` count).
    /// The stream table's covering contract makes its last end the
    /// stream's length in EITHER space.
    pub(crate) fn draw_stream_len(&self) -> u32 {
        self.stream_table.last().map_or(0, |range| range.end)
    }

    /// R11: the admitted SPATIAL GROUPS (the conservative CPU
    /// culling's granularity; EMPTY on the flat default — the frame
    /// flow plans nothing and every draw is whole).
    pub(crate) fn groups(&self) -> &[PrimitiveGroup] {
        &self.groups
    }

    /// R11: the LIVE draw stream's per-material table (the culling
    /// planner's material sort source).
    pub(crate) fn stream_table(&self) -> &[Range<u32>] {
        &self.stream_table
    }

    /// The ground quad's draw range — the planar mirror's RECEIVER:
    /// the range the wet re-draw re-rasterizes (EQUAL depth) with
    /// the mirrored scene sampled at the same screen position, in
    /// the LIVE draw stream's coordinates. The ATTACHED scene's own
    /// planar intent (`None` on a DRY scene — no receiver, the
    /// re-draw draws nothing); since S2 the range lives in the
    /// description's ground roles, since R4 in the generalized
    /// ground plan the bridge lifts them into.
    pub(crate) fn receiver_range(&self) -> Option<Range<u32>> {
        self.ground.as_ref().map(|plan| plan.receiver.range.clone())
    }

    /// The reflected building masses' ROLES (the generalized
    /// ground plan's own shape: each role's referenced PRIMITIVE —
    /// whose material the mirror pass textures it with, the
    /// admission's agreement — and its stream range). The masses
    /// the planar mirror reflects toward the receiver — the
    /// ATTACHED scene's planar intent; EMPTY on a dry scene (a
    /// mirror that reflects nothing).
    pub(crate) fn reflected_roles(&self) -> &[GroundRole] {
        self.ground.as_ref().map_or(&[], |plan| &plan.reflected)
    }

    /// The wet ground's mirror-plane height (the receiver's world
    /// plane — the reflection camera's mirrored math reflects
    /// across it; the corner authoring's ground plate at y = 0; 0.0
    /// on a dry scene, whose wet frames draw nothing in the mirror
    /// anyway).
    pub(crate) fn ground_plane_y(&self) -> f32 {
        self.ground
            .as_ref()
            .map_or(0.0, |plan| plan.receiver_plane_y)
    }

    /// The albedo texture view for a material index (the shadowed
    /// sets bind the same textures the scene's own sets do — mapped
    /// through the attached table).
    pub(crate) fn albedo_view(&self, material: u32) -> Option<ftypes::ImageView> {
        let mat = self.materials.get(material as usize)?;
        // Interior seam: COLLAPSED at L3k — as above (same-typed
        // handoff; the raw round-trip DELETED, not accumulated).
        Some(self.textures[mat.texture as usize].view)
    }

    /// The nearest repeat sampler used by the immutable comparison passes.
    pub(crate) fn repeat_sampler(&self) -> ftypes::Sampler {
        // Interior seam: COLLAPSED at L3k — as above (same-typed
        // handoff; the raw round-trip DELETED, not accumulated).
        self.sampler.nearest()
    }

    /// Shared table for every family. None selects the old layout.
    pub(crate) fn per_material_samplers(&self) -> Option<&[ftypes::Sampler]> {
        self.per_material_samplers.as_deref()
    }

    pub fn destroy(mut self, ctx: &VulkanContext) {
        // Owned by this state — each object's ONE destruction owner
        // within the module's state (the L2 artifact §2's exactly-once
        // discipline): destroyed only while the device is idle (the
        // attach's drain / the replacement's wait precede this), after
        // the pipelines that reference these objects. Null handles from
        // the partial state are valid spec no-ops; the pool owns all
        // the sets (destroying it releases them — the exact ash-era
        // shape). The ORDER is the ash-era order exactly (pool → set
        // layout → unmap → uniform buffer → uniform memory → vertex
        // buffer → vertex memory → the index pair → sampler →
        // textures); the destroy calls ride this context's own live
        // device through the same table pointers the ash veneer loaded
        // (the veneer's closures ride our GDPA — design §9; the ffi
        // Device wrapper carries the unsafe inside, the Vulkan contract
        // above is its precondition).
        ctx.ffi_device().destroy_descriptor_pool(self.pool);
        ctx.ffi_device().destroy_descriptor_set_layout(self.layout);
        if !self.mapped.is_null() {
            ctx.ffi_device().unmap_memory(self.uniform_memory);
        }
        ctx.ffi_device().destroy_buffer(self.uniforms);
        ctx.ffi_device().free_memory(self.uniform_memory);
        ctx.ffi_device().destroy_buffer(self.vertices);
        ctx.ffi_device().free_memory(self.vertex_memory);
        // R11: the index pair, when the scene carried one (the
        // quarantine arms null/detach it — the same partial-
        // construction discipline the mesh pair carries).
        if let Some((index_buffer, index_memory, _)) = self.indices.take() {
            if index_buffer != ftypes::Buffer::null() {
                ctx.ffi_device().destroy_buffer(index_buffer);
            }
            if index_memory != ftypes::DeviceMemory::null() {
                ctx.ffi_device().free_memory(index_memory);
            }
        }
        self.sampler.destroy(ctx);
        for texture in &mut self.textures {
            texture.destroy(ctx);
        }
    }
}

#[cfg(test)]
mod ownership_tests {
    use super::{CornerResources, detach_chunk_destinations};
    use crate::vulkan::ffi::types;
    use crate::vulkan::textures::Texture;

    #[test]
    fn split_destinations_detach_without_touching_unrelated_images() {
        let mut resources = CornerResources {
            vertices: types::Buffer::from_raw(1),
            vertex_memory: types::DeviceMemory::from_raw(2),
            indices: Some((
                types::Buffer::from_raw(3),
                types::DeviceMemory::from_raw(4),
                types::IndexType::UINT16,
            )),
            ..Default::default()
        };
        let touched = Texture {
            image: types::Image::from_raw(5),
            memory: types::DeviceMemory::from_raw(6),
            view: types::ImageView::from_raw(7),
            ..Default::default()
        };
        let unrelated = Texture {
            image: types::Image::from_raw(8),
            memory: types::DeviceMemory::from_raw(9),
            view: types::ImageView::from_raw(10),
            ..Default::default()
        };
        let mut staged = vec![Some(touched), Some(unrelated)];
        let destinations = vec![
            super::StagingDestination::Buffer {
                buffer: types::Buffer::from_raw(1),
                memory: types::DeviceMemory::from_raw(2),
            },
            super::StagingDestination::Buffer {
                buffer: types::Buffer::from_raw(3),
                memory: types::DeviceMemory::from_raw(4),
            },
            super::StagingDestination::Image {
                image: types::Image::from_raw(5),
                memory: types::DeviceMemory::from_raw(6),
                view: types::ImageView::from_raw(7),
                identity: None,
            },
        ];
        detach_chunk_destinations(&mut resources, &mut staged, &destinations);
        assert!(resources.vertices == types::Buffer::null());
        assert!(resources.vertex_memory == types::DeviceMemory::null());
        assert!(resources.indices.is_none());
        assert!(staged[0].is_none(), "the pending image moved to quarantine");
        assert!(
            staged[1].is_some(),
            "the completed unrelated image stays owned"
        );
    }
}
