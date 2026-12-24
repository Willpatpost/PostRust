//! The attach-time scene description (P4 D2 §3.2, stage S2): the
//! immutable, attach-once AUTHORED content one renderer draws —
//! the mesh (vertices + per-material draw ranges), the material
//! table, the procedural albedo set, the shadow cascade's world
//! bounds, and the wet ground's role-tagged ranges. Everything
//! here is DATA the scene author supplies; the renderer's lighting
//! EQUATION ([`crate::lit_scene::lit_surface_color`]), the
//! [`crate::lit_scene::LightParams`]/[`Material`] types, and
//! [`crate::shadows::try_cascade_for`] stay renderer-owned lighting
//! semantics, not content.
//!
//! THE SEPARATION THIS MODULE MAKES: before S2 the corner's
//! geometry/materials/bounds/ground-roles were renderer-internal
//! constants (`lit_scene::intersection_boxes()`/`materials()`,
//! `lit_mesh::corner_mesh()`, and the draw ranges
//! `vulkan::corner::CornerResources` derived) read implicitly by
//! the render path. From S2 the render path reads ONE attached
//! description — [`crate::Renderer::attach_scene`] hands it over,
//! [`SceneHandle`] is the proof it exists — so authored content
//! stopped being a renderer constant and became caller data. S6
//! completed the migration: the `Corner` construction preference
//! and its renderer-side migration shim (`corner_content.rs`) are
//! DELETED, and every description consumers attach is built on
//! their side of the boundary (engine-slice's `corner_scene`
//! holds the corner's; the garage scene holds the second
//! consumer's).
//!
//! VALIDATION (the capture-refusal discipline, attach-time form):
//! [`SceneDescription::validate`] checks the description WHOLE,
//! device-free, BEFORE any resource is built — a refusal builds
//! nothing and leaves the renderer untouched. The checks are the
//! structural contracts the pass machinery relies on: one draw
//! range per material in material order, the ranges contiguous,
//! covering the vertex buffer (the shadow depth pass draws
//! `[0, last.end)`), NON-INVERTED — start ≤ end per range, so
//! the lit pass's `end - start` vertex count is overflow-free by
//! construction on every admitted table (an empty range is the
//! legal draws-nothing case); and TRIANGLE-ALIGNED boundaries
//! (CA-15/F15) — every draw and wet-role boundary a multiple of
//! [`VERTICES_PER_TRIANGLE`], so the depth pass's whole-mesh draw
//! and the lit/reflection passes' per-range draws assemble the
//! SAME primitive set (the mesh draws' typed admission is
//! [`SceneMesh::admit_draws`], the retained
//! [`DrawTable`]); every material's albedo index inside the
//! attached set; the material table's CONTENT finite and coherent
//! (R5 — every specular color finite, every shininess a POSITIVE
//! POWER OF TWO: the shader raises the half-dot by repeated
//! squaring `trailing_zeros(exponent)` times, which equals the
//! exponent only for powers of two, so an authored 12 silently
//! became a fourth power before the check existed); every mesh
//! vertex's position, normal, and UV FINITE (R5 — malformed
//! geometry otherwise reaches the shaders silently); every texture
//! at the TYPED extent's byte
//! contract ([`TextureExtent`] — CA-14's bounded first step);
//! FINITE bounds and mirror-plane height (the shadow cascade's
//! projection math and the wet reflection's mirrored camera
//! consume them — nonfinite input degenerates both silently, so
//! the admission domain is finite-only); the bounds ordered per
//! axis (NaN refuses); and the wet roles inside the mesh.
//! ONE boundary is a compile-time shape, not author freedom: the
//! pass families' descriptor sets (the shadowed, skinned, and
//! reflection per-material sets) are built for
//! [`PASS_FAMILY_MATERIAL_COUNT`] materials — the corner-era
//! table — so attach refuses any other count. THE S6 DISPOSITION
//! of that boundary: the second scene (engine-slice's garage)
//! authors a THREE-material table and fits the compiled shape
//! as-is, so generalizing the fixed arrays is NOT paid for by
//! this stage — the boundary is documented here as the named
//! follow-up (relaxing it means rebuilding the shadowed/skinned/
//! reflection set families against dynamic counts; the design's
//! §7 second scene deliberately stayed inside the compiled
//! shape, and the boundary refuses fail-visibly rather than
//! truncating silently).
//!
//! ZERO-COST PLACEMENT: this is ATTACH-TIME data — `Vec`-backed,
//! built once, consumed once (the GPU copies live in the
//! context's corner resources; the renderer retains only the
//! distilled facts — the handle's material count and the
//! bounds). The per-frame submission stays borrow-only (see
//! [`crate::submission`]).

use std::ops::Range;

use crate::lit_scene::Material;
use crate::submission::SceneBounds;
use crate::vulkan::RendererError;
use crate::vulkan::textures::{TextureRole, TextureUploadPlan, plan_texture_upload, texel_bytes};

pub use crate::lit_mesh::LitVertex;

/// The material count the renderer's pass families are COMPILED
/// for: the lit/shadowed/skinned/reflection descriptor-set
/// families are built per material × slot against fixed-size
/// arrays (shadow_draw's and skinned_draw's `MATERIAL_COUNT`, the
/// reflection state's six reflected sets), and the depth-only
/// pass draws the whole mesh as one range — all corner-era
/// shapes. [`SceneDescription::validate`] refuses any other table
/// length at attach (fail-visible, never a silent truncation).
/// THE S6 BOUNDARY, made explicit: both live scenes (the corner
/// and the second consumer's garage) author THREE-material tables
/// and fit the compiled shape, so the generalization the S2
/// design sketched for this step is NOT exercised — relaxing the
/// count means rebuilding the per-material descriptor-set
/// families against dynamic sizes, deferred until a real scene
/// needs it (the refusal is the named, fail-visible boundary).
/// Public since S6 (the description authors' named boundary): the
/// compiled family shape is part of the attach contract's
/// documented surface, asserted at build sites on the consumer's
/// side of the boundary.
pub const PASS_FAMILY_MATERIAL_COUNT: usize = 3;

/// CA-15 (F15): the number of vertices one primitive of the scene
/// mesh's topology consumes. Every pipeline that draws the attached
/// mesh — the lit pass's per-material ranges
/// (`corner.rs`'s `draw`), the shadow depth pass's whole-mesh draw
/// (`shadow_draw.rs`'s `record_depth_pass`), and the reflection's
/// receiver/redraw and reflected ranges (`reflection_draw.rs`) —
/// assembles it as a NON-INDEXED TRIANGLE LIST (the pipelines'
/// `types::PrimitiveTopology::TRIANGLE_LIST` input-assembly state), so
/// a primitive boundary sits at every vertex index that is a
/// multiple of this constant. A draw/role range boundary that is
/// NOT such a multiple splits a primitive: the whole-buffer draw
/// and the per-range draws then assemble DIFFERENT primitive sets
/// from the same vertices (the audit's disagreement — the depth
/// pass's shadow map covers triangles the lit pass never draws, and
/// vice versa), and a range whose LENGTH is not a multiple assembles
/// an incomplete trailing primitive. The admission
/// ([`SceneMesh::admit_draws`], the [`GroundRoles`] checks in
/// [`SceneDescription::validate`]) rejects both shapes at attach.
pub const VERTICES_PER_TRIANGLE: u32 = 3;

/// CA-15 (F15): whether a vertex index sits ON a primitive boundary
/// of the triangle-list topology (a multiple of
/// [`VERTICES_PER_TRIANGLE`]) — the alignment every admitted draw
/// and wet-role range boundary must carry. Pure.
pub fn triangle_list_boundary(vertex_index: u32) -> bool {
    vertex_index.is_multiple_of(VERTICES_PER_TRIANGLE)
}

/// CA-14 (Q06 — the bounded first step of the scene-contract
/// generalization; see the design record
/// `docs/engineering-excellence/DECISIONS.md#ca-14-scene-contract`
/// for the full plan):
/// the TYPED texture extent. Before this type the admission checked
/// the albedo set's bytes against a magic arithmetic
/// (`TEXTURE_SIZE * TEXTURE_SIZE * 4`) with the extent implicit in
/// the number, and the upload re-stated it as a bare `Extent2D`
/// built from the generator's constant — the first pass family's
/// authored shape was knowledge duplicated at every consumer. The
/// typed extent names the shape ONCE: the admission matches bytes
/// against it ([`Self::matches`]), and the upload consumes the same
/// value ([`SceneDescription::albedo_extent`]) — the generator's
/// constants and the consumers' expectations are single-sourced
/// through the type.
///
/// The first family's single square RGBA8 extent stays the compiled
/// shape today (the same documented boundary as
/// [`PASS_FAMILY_MATERIAL_COUNT`]); per-material extents and
/// non-RGBA8 formats are the design record's migration plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureExtent {
    /// The extent's width in texels.
    pub width: u32,
    /// The extent's height in texels.
    pub height: u32,
    /// The bytes one texel carries (RGBA8 = 4 — the paired upload
    /// format is `types::Format::R8G8B8A8_UNORM`).
    pub bytes_per_texel: u32,
}

impl TextureExtent {
    /// The procedural albedo contract's extent — the first pass
    /// family's authored shape (256×256 RGBA8), single-sourced from
    /// the generator's own constants: the drift the byte-check used
    /// to leave implicit is now a type-level pin (the generator, the
    /// admission, and the upload read the SAME shape).
    pub const PROC_ALBEDO: Self = Self {
        width: crate::proc_texture::TEXTURE_SIZE,
        height: crate::proc_texture::TEXTURE_SIZE,
        bytes_per_texel: 4,
    };

    /// The extent's byte length — the admission's exact-match bound.
    /// Saturating: an absurd authored extent (whose product would
    /// overflow `u64`) never matches a real byte slice, so it
    /// refuses rather than wrapping.
    pub fn byte_len(self) -> u64 {
        (self.width as u64)
            .saturating_mul(self.height as u64)
            .saturating_mul(self.bytes_per_texel as u64)
    }

    /// Whether a byte slice carries exactly this extent's shape
    /// (`width × height × bytes_per_texel` bytes, row-major).
    pub fn matches(self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.byte_len()
    }
}

/// CA-14 + CA-15: the ADMITTED material/draw table — the typed form
/// [`SceneMesh`]'s draw ranges take at admission. Built ONLY by
/// [`SceneMesh::admit_draws`] (the flat form's whole structural
/// contract: one range per material in material order, first start
/// at 0, every range non-inverted, contiguous, covering the whole
/// vertex buffer, and — CA-15's addition — every boundary
/// TRIANGLE-ALIGNED), or — R11, an indexed scene — by
/// `admit_vertex_spans` (the relaxed metadata form over the
/// deduplicated buffer; see its doc), so every consumer reads a
/// table whose ranges assemble the SAME primitive set however they
/// are grouped:
///
/// - the lit pass draws each material's range separately
///   (`firstVertex = range.start`, `vertexCount = end − start`);
/// - the shadow depth pass draws the WHOLE buffer as one range
///   (`[0, whole_mesh_vertex_count)`);
/// - the reflection re-draws the receiver and reflected ranges.
///
/// With every boundary a multiple of
/// [`VERTICES_PER_TRIANGLE`], all three groupings partition the same
/// authored triangles — the pre-fix admission checked ordering,
/// coverage and bounds but NOT alignment, so a boundary inside a
/// triangle (a table contiguous, covering, non-inverted, and
/// misaligned) made the depth pass's absolute-triangle assembly
/// disagree with the lit pass's per-range assembly. The typed
/// retention (the upload path keeps the admitted table, not the raw
/// ranges) is the first step of the CA-14 generalization: the
/// pass families' consumption goes through named admission facts
/// ([`Self::ranges`], [`Self::whole_mesh_vertex_count`]) instead of
/// re-deriving them from the raw table at each draw site.
///
/// `Default` is the PARTIAL-CONSTRUCTION placeholder only (an
/// empty table over zero vertices — `CornerResources`'s build
/// initializes the real table through [`SceneMesh::admit_draws`]
/// before any draw can run); it is never drawn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawTable {
    /// The per-material draw ranges, in material order (validated:
    /// see [`SceneMesh::admit_draws`]).
    ranges: Vec<Range<u32>>,
    /// The whole-buffer vertex count (the last range's end — the
    /// depth pass's whole-mesh draw count, a validated
    /// triangle-aligned tail).
    vertex_count: u32,
}

impl DrawTable {
    /// The per-material draw ranges in material order — the lit
    /// pass's bind-per-range consumption.
    pub fn ranges(&self) -> &[Range<u32>] {
        &self.ranges
    }

    /// The whole-buffer vertex count — the shadow depth pass's
    /// whole-mesh draw (`[0, vertex_count)`), the typed admission
    /// fact the pass reads instead of re-deriving it from the raw
    /// table.
    pub fn whole_mesh_vertex_count(&self) -> u32 {
        self.vertex_count
    }
}

/// One static lit mesh: world-space triangle-list vertices plus
/// ONE draw range per material, in MATERIAL ORDER — range `i`
/// draws material `i`'s triangles through material `i`'s
/// descriptor set (the lit pipelines' bind-per-range shape). The
/// ranges are contiguous and cover the whole vertex buffer
/// (validated: the shadow depth pass draws `[0, last.end)` as the
/// whole scene; an author cannot leave a gap the depth pass
/// would miss), and every range is NON-INVERTED — start ≤ end
/// (validated: the lit pass computes `end - start` as the draw's
/// vertex count, and the admission's chained contracts make that
/// subtraction overflow-free on every admitted table). An empty
/// range is legal (that material draws nothing — a vertexCount-0
/// `cmd_draw` is a Vulkan no-op); the builder over an authored
/// box table ([`crate::lit_mesh::mesh_from_boxes`]) emits the
/// ground quad into material 0's range first — the wet receiver
/// role's position in the corner authoring, and an empty
/// `[n, n)` for any material the box table leaves unpopulated.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneMesh {
    /// The triangle-list vertices (three per primitive, the lit
    /// pipelines' 32-byte input — see [`LitVertex`]).
    pub vertices: Vec<LitVertex>,
    /// One draw range per material, in material order: starting at
    /// 0, contiguous, ending at `vertices.len()`, every range
    /// non-inverted (start ≤ end — an empty range draws nothing) and
    /// every boundary triangle-aligned (a multiple of
    /// [`VERTICES_PER_TRIANGLE`]). Validated whole by
    /// [`Self::admit_draws`] — the typed constructor
    /// [`SceneDescription::validate`] and the upload path both
    /// consume.
    pub draws: Vec<Range<u32>>,
}

impl SceneMesh {
    /// CA-14 + CA-15: admits the draw table WHOLE — the typed
    /// constructor that performs every structural contract the pass
    /// machinery relies on, returning the retained
    /// [`DrawTable`]. A refusal builds nothing (the
    /// capture-refusal discipline, attach-time form). The checks,
    /// in order:
    ///
    /// 1. **One range per material** (`draws.len() ==
    ///    material_count`) — the lit pass binds one descriptor set
    ///    per range.
    /// 2. **First start at 0** — the shadow depth pass draws
    ///    `[0, last.end)` as the whole scene; an author cannot
    ///    leave a gap the depth pass would miss.
    /// 3. **Every range NON-INVERTED** (start ≤ end) — the R01
    ///    hole: the lit pass computes `end - start` as the draw's
    ///    vertex count, a u32 underflow on an inverted table. An
    ///    empty `[n, n)` is legal (a vertexCount-0 `cmd_draw` is a
    ///    Vulkan no-op).
    /// 4. **Contiguous** — range `i`'s end is range `i+1`'s start.
    /// 5. **Covering** — the last range's end is the vertex count.
    /// 6. **Every boundary TRIANGLE-ALIGNED** (CA-15/F15) — every
    ///    range's start AND the vertex count are multiples of
    ///    [`VERTICES_PER_TRIANGLE`]. Together with contiguity and
    ///    coverage this makes EVERY boundary (interior ends
    ///    included, and every range's length) aligned, so the depth
    ///    pass's whole-buffer draw and the lit pass's per-range
    ///    draws assemble the SAME primitive set; before this check
    ///    a boundary inside a triangle passed every legacy check
    ///    and split a primitive between materials.
    ///
    /// THE EMPTY TABLE (R5): the typed domain is `material_count ≥
    /// 1` with a matching NON-EMPTY table. A zero-length table at
    /// material count zero passes the length equality above, and
    /// the pre-R5 first-range check indexed `draws[0]` directly —
    /// a PANIC on the public constructor (re-exported at the crate
    /// root); the empty table now refuses fail-visibly, the same
    /// semantics the scene-level path gives an empty material
    /// table. The VERTEX COUNT is narrowed CHECKED (`u32::try_from`
    /// — R5): the draw table addresses vertices by u32, so a mesh
    /// longer than `u32::MAX` is outside the representable domain
    /// and refuses instead of wrapping the coverage comparison
    /// against a casted count.
    pub fn admit_draws(&self, material_count: usize) -> Result<DrawTable, RendererError> {
        if self.draws.len() != material_count {
            return Err(RendererError::Vulkan(format!(
                "the scene mesh has {} draw ranges but the material table has \
                 {} entries (one range per material, in material order)",
                self.draws.len(),
                material_count
            )));
        }
        // R5: `first()`, never `[0]` — the empty table (which passes
        // the length equality at material count zero) refuses here
        // instead of panicking below.
        let Some(first) = self.draws.first() else {
            return Err(RendererError::Vulkan(
                "the scene mesh's draw table is empty (a scene with zero \
                 materials has no drawable content — the material count must \
                 be at least 1)"
                    .into(),
            ));
        };
        if first.start != 0 {
            return Err(RendererError::Vulkan(format!(
                "the scene mesh's first draw range starts at {} (the ranges \
                 must start at vertex 0 — the shadow depth pass draws the \
                 whole buffer)",
                first.start
            )));
        }
        // ---- the re-audit's R01 hole, closed: every range
        // NON-INVERTED. Before this check the four structural
        // contracts (start at 0, contiguous, covering) all held for
        // an inverted table like [[0,5],[5,3],[3,N]] — contiguity
        // compares end to the NEXT start, so it holds on both
        // sides of an inverted range — and the lit pass's draw
        // loop (corner.rs) then computed `end - start` as the
        // draw's vertex count, a u32 UNDERFLOW (a debug panic; a
        // four-billion-vertex release draw).
        //
        // THE POLICY — start ≤ end, NOT start < end: an empty
        // range [n, n) is a LEGAL draws-nothing table entry.
        // `lit_mesh::mesh_from_boxes` emits exactly that for a
        // material with no boxes in the authored table, and the
        // wet roles already document the same legality for an
        // empty `reflected` range. Downstream, an empty range is
        // consumed SAFELY with no guard needed: `cmd_draw` with
        // vertexCount 0 is a Vulkan no-op (corner.rs's lit loop),
        // and the depth pass's whole-mesh draw reads only the
        // LAST range's end (unchanged by interior empties).
        //
        // THE OVERFLOW-FREE PROOF this check completes: with
        // start ≤ end per range, the four contracts chain into
        //   0 = draws[0].start ≤ draws[0].end = draws[1].start ≤
        //   … ≤ last.end = vertices.len(),
        // so EVERY endpoint of EVERY range sits in
        // [0, vertex_count] — each `end - start` is in
        // [0, vertex_count] and each `start` (the draw's
        // firstVertex) is inside the buffer. The subtraction the
        // lit and reflection recorders perform is overflow-free
        // on EVERY admitted description, by construction. ----
        for (index, range) in self.draws.iter().enumerate() {
            if range.start > range.end {
                return Err(RendererError::Vulkan(format!(
                    "the scene mesh's draw range {index} [{}, {}) is inverted \
                     (every range must satisfy start ≤ end — the lit pass \
                     computes end - start as the draw's vertex count, which \
                     would underflow)",
                    range.start, range.end
                )));
            }
        }
        for (index, pair) in self.draws.windows(2).enumerate() {
            if pair[0].end != pair[1].start {
                return Err(RendererError::Vulkan(format!(
                    "the scene mesh's draw ranges must be contiguous (range \
                     {index} ends at {} but range {} starts at {})",
                    pair[0].end,
                    index + 1,
                    pair[1].start
                )));
            }
        }
        // R5: the checked narrowing — the vertex count the coverage
        // and alignment checks read is the ACTUAL representable
        // count, never a wrapped `as u32` cast of a longer mesh.
        let vertex_count = narrow_vertex_count(self.vertices.len())?;
        if self
            .draws
            .last()
            .is_none_or(|range| range.end != vertex_count)
        {
            return Err(RendererError::Vulkan(format!(
                "the scene mesh's last draw range ends at {} but the mesh has \
                 {} vertices (the ranges must cover the whole buffer)",
                self.draws.last().map_or(0, |range| range.end),
                vertex_count
            )));
        }
        // ---- CA-15 (F15): the triangle-list boundary contract. The
        // checks above prove every boundary sits in
        // [0, vertex_count]; THIS check proves each sits ON a
        // primitive boundary. The failure shape it refuses: a table
        // contiguous, covering, and non-inverted whose boundary
        // falls INSIDE a triangle — the depth pass's whole-buffer
        // draw assembles primitives at absolute indices
        // 0, 3, 6, … while the lit pass's material-`i` draw
        // assembles at `range.start, range.start + 3, …`, so a
        // misaligned boundary makes the two passes assemble
        // DIFFERENT primitive sets from the same vertices (the
        // shadow map covers triangles the lit pass never draws,
        // and vice versa), and a range whose length is not a
        // multiple of 3 assembles an incomplete trailing
        // primitive. Checking every range's start (which, through
        // contiguity, is every interior end) plus the vertex count
        // (the tail) makes every boundary and every range length
        // aligned. ----
        for (index, range) in self.draws.iter().enumerate() {
            if !triangle_list_boundary(range.start) {
                return Err(RendererError::Vulkan(format!(
                    "the scene mesh's draw range {index} starts at vertex {} — \
                     inside a triangle (triangle-list boundaries are multiples \
                     of {}; the depth pass's whole-mesh draw and the lit pass's \
                     per-range draws would assemble different primitive sets)",
                    range.start, VERTICES_PER_TRIANGLE
                )));
            }
        }
        if !triangle_list_boundary(vertex_count) {
            return Err(RendererError::Vulkan(format!(
                "the scene mesh has {vertex_count} vertices — not a multiple of \
                 {} (the tail splits a triangle: the depth pass's whole-mesh \
                 draw would assemble a primitive set the per-range draws \
                 cannot)",
                VERTICES_PER_TRIANGLE
            )));
        }
        Ok(DrawTable {
            ranges: self.draws.clone(),
            vertex_count,
        })
    }
}

/// R5: the vertex count's CHECKED narrowing — the draw table and
/// every pass address vertices by `u32`, so a mesh longer than
/// `u32::MAX` is outside the representable domain and must refuse
/// fail-visibly (the pre-R5 `as u32` cast WRAPPED, silently
/// checking draw coverage against a count the buffer does not
/// carry). Pure, so the narrowing boundary is testable without
/// allocating a giant mesh.
fn narrow_vertex_count(len: usize) -> Result<u32, RendererError> {
    u32::try_from(len).map_err(|_| {
        RendererError::Vulkan(format!(
            "the scene mesh has {len} vertices — beyond the u32 \
             vertex-index domain the draw table addresses (u32::MAX)"
        ))
    })
}

/// The wet-ground reflection's role-tagged mesh ranges — the
/// generalization of the corner's `receiver_range()`/
/// `reflected_ranges()` coupling (P4 §3.2): which mesh range the
/// wet re-draw re-rasterizes (the RECEIVER — the ground quad,
/// drawn EQUAL-depth with the mirrored scene sampled at the same
/// screen position), the receiver's world-plane height (the
/// planar mirror's plane — the wet camera reflects across it),
/// and which ranges the mirror reflects toward the receiver (the
/// building masses, in MATERIAL ORDER: position `i` is material
/// `1 + i`, the reflection state's per-material set layout's
/// contract — its reflected sets are indexed
/// `material · slots + slot`).
///
/// The recorder stays a primitive over these ranges exactly as it
/// was over the corner's (finding 20, phase C): the placement
/// logic (the finding-14 ordered blend between the opaque kinds
/// and the translucent rain) is unchanged — only the range SOURCE
/// moved, from the corner's own draw table to the attached
/// description.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GroundRoles {
    /// The receiver's draw range — non-empty (validated): the
    /// ground quad the wet re-draw re-rasterizes.
    pub receiver: Range<u32>,
    /// The receiver's world-plane height: the horizontal plane the
    /// wet camera mirrors across (`planar.rs`'s mirror functions
    /// consume it — the corner's value is the ground at y = 0).
    /// FINITE (validated, the R02 domain): the mirrored camera is
    /// `2 · plane_y − eye` arithmetic, so a NaN or ±inf plane
    /// breaks the reflection silently rather than refusing.
    pub receiver_plane_y: f32,
    /// The reflected masses' draw ranges, in material order
    /// (position `i` ↔ material `1 + i`). May be empty (a range
    /// with `end == start` reflects nothing — a legal no-op draw);
    /// the corner's two building masses fill both.
    pub reflected: [Range<u32>; 2],
}

/// Immutable, attach-once scene content (P4 §3.2): everything the
/// renderer's lit/shadowed/wet/populated passes need that is
/// AUTHORED rather than per-frame. Built by ANY consumer
/// (`engine-slice`'s `corner_scene` holds the corner's builder; the
/// garage scene holds the second consumer's) and handed to
/// [`crate::Renderer::attach_scene`], which validates it whole
/// ([`Self::validate`]) and uploads it once through the corner
/// resources machinery. The per-frame half —
/// cameras, lights, populations, effects — is the submission
/// contract's ([`crate::submission::SceneFrame`]); the shadow
/// cascade's BOUNDS live here at attach while the per-frame bias
/// and the cascade computation stay submission/renderer side.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneDescription {
    /// The static lit mesh (vertices + per-material draw ranges).
    pub mesh: SceneMesh,
    /// The material table, index-stable: the mesh's draw ranges
    /// and the population's per-kind material indices select from
    /// it. Exactly [`PASS_FAMILY_MATERIAL_COUNT`] entries
    /// (validated — the pass families' compiled shape).
    pub materials: Vec<Material>,
    /// The procedural albedo set (see
    /// [`crate::proc_texture::ProcTextureSet`]); each material's
    /// `texture` field indexes it.
    pub textures: crate::proc_texture::ProcTextureSet,
    /// The scene's world AABB — the shadow cascade's projection
    /// domain (the corner route's value folds
    /// `lit_scene::intersection_boxes()` through
    /// `shadows::scene_bounds`; now authored with the scene).
    /// FINITE on every endpoint and ordered min ≤ max per axis
    /// (validated, the R02 domain — `shadows::try_cascade_for`
    /// does span/center arithmetic over these six floats, and
    /// nonfinite endpoints refuse at the constructor rather than
    /// degenerating the light matrix).
    pub bounds: SceneBounds,
    /// The wet ground's role-tagged ranges (see [`GroundRoles`]).
    pub ground: GroundRoles,
}

impl SceneDescription {
    /// Validates the description WHOLE, device-free, before any
    /// resource is built — the attach-time form of the
    /// capture-refusal discipline: a refusal builds nothing and
    /// leaves the renderer (and its context) untouched. Every
    /// check names the structural contract the pass machinery
    /// relies on; the error texts are the typed refusals callers
    /// match on.
    pub fn validate(&self) -> Result<(), RendererError> {
        let SceneDescription {
            mesh,
            materials,
            textures,
            bounds,
            ground,
        } = self;
        // ---- the material table's shape ----
        if materials.is_empty() {
            return Err(RendererError::Vulkan(
                "the scene material table is empty".into(),
            ));
        }
        if materials.len() != PASS_FAMILY_MATERIAL_COUNT {
            return Err(RendererError::Vulkan(format!(
                "the scene material table has {} entries; the pass families' \
                 descriptor sets are built for {} (the corner-era compile-time \
                 shape — generalizing them is the migration's S6 step)",
                materials.len(),
                PASS_FAMILY_MATERIAL_COUNT
            )));
        }
        // ---- the mesh's draw table: the TYPED admission (CA-14's
        // bounded first step — the structural checks moved INTO
        // [`SceneMesh::admit_draws`]'s typed constructor, with
        // CA-15's triangle-alignment contracts added); the admitted
        // table is what the upload path retains. ----
        if mesh.vertices.is_empty() {
            return Err(RendererError::Vulkan("the scene mesh is empty".into()));
        }
        let draws = mesh.admit_draws(materials.len())?;
        let vertex_count = draws.whole_mesh_vertex_count();
        // ---- R5: the mesh's floats are FINITE — position, normal,
        // and UV of every vertex, checked ONCE here at admission.
        // A nonfinite component reaches the shaders' arithmetic
        // silently (a NaN position rasterizes nothing the passes
        // can predict; a NaN normal propagates through the lit
        // equation into every downstream comparison) — the same
        // finite-only domain the bounds and the mirror plane
        // already carry, extended to the geometry itself. ----
        for (index, vertex) in mesh.vertices.iter().enumerate() {
            let finite = vertex
                .pos
                .iter()
                .chain(vertex.normal.iter())
                .chain(vertex.uv.iter())
                .all(|value| value.is_finite());
            if !finite {
                return Err(RendererError::Vulkan(format!(
                    "scene mesh vertex {index} carries a nonfinite component \
                     (position {:?}, normal {:?}, uv {:?} — malformed geometry \
                     reaches the shaders silently)",
                    vertex.pos, vertex.normal, vertex.uv
                )));
            }
        }
        // ---- the albedo set: every material's index inside it, every
        // texture at the TYPED extent's byte contract (CA-14's
        // bounded first step — the extent is named and typed, the
        // same value the upload consumes through
        // [`Self::albedo_extent`]); and — R5 — the material table's
        // CONTENT: the specular exponent must be a positive power of
        // two (the shader raises the half-dot by repeated squaring
        // `trailing_zeros(exponent)` times, which equals the
        // exponent ONLY for powers of two — an authored 12 silently
        // became a fourth power before this check existed), and the
        // specular color must be finite (the lit equation multiplies
        // it into every channel). ----
        for (index, material) in materials.iter().enumerate() {
            if material.texture as usize >= textures.textures.len() {
                return Err(RendererError::Vulkan(format!(
                    "scene material {index}'s albedo texture index {} falls \
                     outside the attached set ({} textures)",
                    material.texture,
                    textures.textures.len()
                )));
            }
            if !material.shininess.is_power_of_two() {
                return Err(RendererError::Vulkan(format!(
                    "scene material {index}'s shininess {} is not a positive \
                     power of two (the specular shader's repeated-squaring \
                     exponent is exact only for powers of two; author 8 or \
                     16 — not 12 or 0)",
                    material.shininess
                )));
            }
            if !material.specular.iter().all(|value| value.is_finite()) {
                return Err(RendererError::Vulkan(format!(
                    "scene material {index}'s specular color {:?} is not \
                     finite (nonfinite coefficients reach the lit shader's \
                     arithmetic silently)",
                    material.specular
                )));
            }
        }
        let extent = self.albedo_extent();
        for (index, texture) in textures.textures.iter().enumerate() {
            if !extent.matches(texture) {
                return Err(RendererError::Vulkan(format!(
                    "scene texture {index} is {} bytes; the procedural albedo \
                     contract is the typed extent {}×{}×{} B/texel ({} bytes)",
                    texture.len(),
                    extent.width,
                    extent.height,
                    extent.bytes_per_texel,
                    extent.byte_len()
                )));
            }
        }
        // ---- the shadow bounds: a sane, FINITE world AABB. The
        // ordering check keeps its NaN refusal (`partial_cmp`
        // returns `None` for NaN operands, so only a true
        // `min ≤ max` passes). The finite check closes the
        // re-audit's R02 hole: `partial_cmp` ORDERS infinities
        // ([-inf, 0] and [-inf, +inf] compare `Less`, [inf, inf]
        // compares `Equal`), so nonfinite endpoints passed the
        // ordering — but the bounds' consumers do ARITHMETIC, not
        // comparisons: `shadows::try_cascade_for`'s 8-corner walk
        // turns ±inf endpoints into infinite spans (the scale
        // `2/span` collapses to 0) and NaN centers
        // ((-inf + inf) · 0.5), so the constructor REFUSES them
        // fail-visibly rather than degenerating the light matrix
        // the depth pass and the shadowed compare both read.
        // FINITE-ONLY is the coherent numerical domain for
        // authored scene floats the pass math consumes — the same
        // discipline the wet mirror's plane height gets below. ----
        for axis in 0..3 {
            if !matches!(
                bounds.min[axis].partial_cmp(&bounds.max[axis]),
                Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
            ) {
                return Err(RendererError::Vulkan(format!(
                    "the scene bounds are degenerate on axis {axis} (min {:?} \
                     vs max {:?})",
                    bounds.min, bounds.max
                )));
            }
            if !bounds.min[axis].is_finite() || !bounds.max[axis].is_finite() {
                return Err(RendererError::Vulkan(format!(
                    "the scene bounds are not finite on axis {axis} (min {} vs \
                     max {} — the shadow cascade's projection math consumes \
                     the AABB and degenerates on nonfinite input)",
                    bounds.min[axis], bounds.max[axis]
                )));
            }
        }
        // ---- the wet ground roles: inside the mesh; the receiver
        // non-empty (an empty receiver would silently disable the wet
        // re-draw); reflected ranges may be EMPTY (a legal no-op draw)
        // but never inverted or outside the mesh; and — CA-15 (F15)
        // — every role boundary TRIANGLE-ALIGNED: the wet re-draw
        // re-rasterizes the receiver with `firstVertex = start` and
        // the mirror pass draws each reflected range the same way,
        // so a role boundary inside a triangle makes the re-draw
        // assemble primitives the lit pass never drew (a receiver
        // [1, 7) over a ground quad authored at [0, 6) rasterizes
        // the slivers (1,2,3)(4,5,6) — geometry no pass authored),
        // and a role LENGTH that is not a multiple of 3 assembles an
        // incomplete trailing primitive. The policy is uniform,
        // empty ranges included: a role range is a position IN the
        // mesh's primitive structure, and an author pointing inside
        // a primitive is an authoring error refused fail-visibly
        // (the builder emits only aligned boundaries — every quad is
        // six vertices). The mirror plane FINITE (the re-audit's
        // R02 class on the reflection's own authored float):
        // `planar.rs` mirrors the wet camera across it
        // (`2 · plane_y − eye`, the mirrored view-projection), and a
        // NaN or ±inf plane propagates straight into the mirrored
        // camera — a silently broken reflection, not a refusal. ----
        if !ground.receiver_plane_y.is_finite() {
            return Err(RendererError::Vulkan(format!(
                "the wet ground's mirror-plane height {} is not finite (the \
                 reflection camera mirrors across it)",
                ground.receiver_plane_y
            )));
        }
        if ground.receiver.start >= ground.receiver.end {
            return Err(RendererError::Vulkan(format!(
                "the wet ground's receiver range [{}, {}) is empty",
                ground.receiver.start, ground.receiver.end
            )));
        }
        if ground.receiver.end > vertex_count {
            return Err(RendererError::Vulkan(format!(
                "the wet ground's receiver range [{}, {}) falls outside the \
                 mesh ({vertex_count} vertices)",
                ground.receiver.start, ground.receiver.end
            )));
        }
        // CA-15: the receiver's two boundaries (start for the
        // re-draw's firstVertex, length for its vertexCount).
        if !triangle_list_boundary(ground.receiver.start) {
            return Err(RendererError::Vulkan(format!(
                "the wet ground's receiver range starts at vertex {} — inside \
                 a triangle (triangle-list boundaries are multiples of {}; the \
                 wet re-draw would rasterize primitives the lit pass never \
                 drew)",
                ground.receiver.start, VERTICES_PER_TRIANGLE
            )));
        }
        if !triangle_list_boundary(ground.receiver.end - ground.receiver.start) {
            return Err(RendererError::Vulkan(format!(
                "the wet ground's receiver range [{}, {}) is {} vertices long — \
                 not a multiple of {} (the wet re-draw would assemble an \
                 incomplete trailing triangle)",
                ground.receiver.start,
                ground.receiver.end,
                ground.receiver.end - ground.receiver.start,
                VERTICES_PER_TRIANGLE
            )));
        }
        for (index, range) in ground.reflected.iter().enumerate() {
            if range.start > range.end {
                return Err(RendererError::Vulkan(format!(
                    "the wet ground's reflected range {index} [{}, {}) is \
                     inverted",
                    range.start, range.end
                )));
            }
            if range.end > vertex_count {
                return Err(RendererError::Vulkan(format!(
                    "the wet ground's reflected range {index} [{}, {}) falls \
                     outside the mesh ({vertex_count} vertices)",
                    range.start, range.end
                )));
            }
            // CA-15: the reflected range's boundaries, the receiver
            // check's own contract (an empty range must still sit ON
            // a boundary — the uniform role policy above).
            if !triangle_list_boundary(range.start) {
                return Err(RendererError::Vulkan(format!(
                    "the wet ground's reflected range {index} starts at vertex \
                     {} — inside a triangle (triangle-list boundaries are \
                     multiples of {}; the mirror pass would draw primitives \
                     the lit pass never drew)",
                    range.start, VERTICES_PER_TRIANGLE
                )));
            }
            if !triangle_list_boundary(range.end - range.start) {
                return Err(RendererError::Vulkan(format!(
                    "the wet ground's reflected range {index} [{}, {}) is {} \
                     vertices long — not a multiple of {} (the mirror pass \
                     would assemble an incomplete trailing triangle)",
                    range.start,
                    range.end,
                    range.end - range.start,
                    VERTICES_PER_TRIANGLE
                )));
            }
        }
        // ---- R4: the reflected-range/primitive AGREEMENT — the
        // silent material-swap defect, closed. The reflection
        // recorder picks the descriptor set from the range's ARRAY
        // POSITION (reflection_draw.rs's set layout: position i ↔
        // material 1+i), and every check above is MESH-WIDE
        // (in-mesh, aligned, non-inverted) — so two VALID reflected
        // ranges swapped passed the whole admission, and the mirror
        // then textured each mass with the OTHER's material: a
        // silent visual corruption no refusal caught. The
        // agreement: each NON-EMPTY reflected range must be a
        // SUBRANGE of the material the set layout textures it with
        // (position i ↔ material 1+i's admitted draw range) — the
        // geometry a range draws belongs to exactly that material.
        // An EMPTY range keeps its documented no-op legality above
        // (it reflects nothing, so no set is ever bound for it —
        // the material choice is moot). Both live scenes (the
        // corner and the garage) author the agreement shape — each
        // reflected range IS its material's own draw range — so
        // every existing capture is unchanged; the recorder gains
        // the matching half (it resolves the material through the
        // owning primitive, not the position). ----
        for (position, range) in ground.reflected.iter().enumerate() {
            let material = 1 + position;
            let primitive = draws.ranges()[material].clone();
            if range.end > range.start
                && (range.start < primitive.start || range.end > primitive.end)
            {
                return Err(RendererError::Vulkan(format!(
                    "the wet ground's reflected range {position} [{}, {}) is not a \
                     subrange of material {material}'s draw range [{}, {}) — the \
                     reflection pass textures reflected position {position} with \
                     material {material}'s descriptor set (the set layout's \
                     contract), so a range drawn from another material's geometry \
                     would sample the WRONG albedo (two valid reflected ranges \
                     swapped silently textured each with the other's material \
                     before this check existed)",
                    range.start, range.end, primitive.start, primitive.end
                )));
            }
        }
        Ok(())
    }

    /// CA-14 (Q06): the albedo set's TYPED extent — the shape every
    /// texture was validated against and the upload's `Extent2D`
    /// source. The first pass family's single square RGBA8 shape
    /// today ([`TextureExtent::PROC_ALBEDO`]); per-set extents are
    /// the design record's migration plan
    /// (`docs/engineering-excellence/DECISIONS.md#ca-14-scene-contract`).
    pub fn albedo_extent(&self) -> TextureExtent {
        TextureExtent::PROC_ALBEDO
    }

    /// R4: distills the VALIDATED legacy description into the
    /// generalized [`AdmittedScene`] — the ONE admitted form both
    /// authoring tiers produce (this bridge and
    /// [`SceneProgram::admit`]). The legacy boundary checks
    /// ([`Self::validate`]'s whole contract, the compiled family
    /// shape and the uniform procedural extent included) run FIRST —
    /// this bridge's domain is the ATTACH domain. The procedural set
    /// enters through the D-G5-1 grandfather EXACTLY as the attach
    /// path applies it (corner.rs's build): every texture at
    /// [`TextureExtent::PROC_ALBEDO`] with
    /// [`TextureRole::ProceduralSceneAlbedo`] — linear data, the
    /// UNORM view, a single level, nearest — so the distilled
    /// scene's upload plans are byte-identical to the live path's.
    /// The legacy [`GroundRoles`] become primitive-referencing
    /// [`GroundRole`]s: the receiver's primitive is resolved from
    /// its first vertex's owning draw range (the corner authoring's
    /// ground quad → primitive 0), and each reflected position's
    /// primitive is the material the set layout textures it with
    /// (`1 + position` — the agreement check's own mapping, so the
    /// distilled role carries exactly the reference the recorder
    /// resolves).
    ///
    /// R11: the legacy description CANNOT carry indexed geometry or
    /// spatial groups (its shape is the landed nonindexed
    /// contract), so the distillation fills every extension with
    /// its default — no index stream, no groups, no primitive index
    /// ranges or local bounds — the additive byte-identity the
    /// whole legacy path depends on. [`Self::into_program`] is the
    /// same lift at the AUTHORING tier (the attach path's bridge).
    pub fn admit(&self) -> Result<AdmittedScene, RendererError> {
        self.validate()?;
        let draws = self.mesh.admit_draws(self.materials.len())?;
        let vertex_count = draws.whole_mesh_vertex_count();
        let primitives: Vec<AdmittedPrimitive> = draws
            .ranges()
            .iter()
            .enumerate()
            .map(|(material, range)| AdmittedPrimitive {
                range: range.clone(),
                material: material as u32,
                indices: None,
                bounds: None,
            })
            .collect();
        let textures: Vec<TextureAsset> = self
            .textures
            .textures
            .iter()
            .map(|bytes| TextureAsset {
                bytes: bytes.clone(),
                extent: TextureExtent::PROC_ALBEDO,
                role: TextureRole::ProceduralSceneAlbedo,
                cooked: None,
            })
            .collect();
        let ground = lift_ground(&self.ground, &primitives);
        Ok(AdmittedScene {
            primitives,
            vertex_count,
            indices: None,
            groups: Vec::new(),
            materials: self.materials.clone(),
            textures,
            bounds: self.bounds,
            ground: Some(ground),
        })
    }

    /// R11: lifts the legacy description into the GENERALIZED
    /// authoring tier — the attach path's bridge (the legacy
    /// [`Self::attach_scene`](crate::Renderer::attach_scene) entry
    /// runs the same one attach path over the program every
    /// [`crate::Renderer::attach_program`] authoring does). The
    /// mesh, the material table and the bounds pass through
    /// VERBATIM; the procedural set enters through the D-G5-1
    /// grandfather exactly as [`Self::admit`] distills it; the wet
    /// roles lift into the primitive-referencing [`GroundPlan`]
    /// through the shared `lift_ground` resolution; and the R11
    /// extension is its DEFAULT (`indexed: None` — the legacy shape
    /// cannot express it). The lifted program ADMITS to exactly the
    /// distilled scene [`Self::admit`] produces (the equivalence
    /// the bridge's unit test pins), so every existing attach is
    /// byte-identical through the generalized path.
    pub fn into_program(self) -> SceneProgram {
        let textures: Vec<TextureAsset> = self
            .textures
            .textures
            .iter()
            .map(|bytes| TextureAsset {
                bytes: bytes.clone(),
                extent: TextureExtent::PROC_ALBEDO,
                role: TextureRole::ProceduralSceneAlbedo,
                cooked: None,
            })
            .collect();
        // The primitives the ground roles resolve against — the
        // vertex-space draw table in material order, the same facts
        // `admit` builds its primitives from (the mesh's draw table
        // IS that table; the resolution below only needs the
        // ranges).
        let primitives: Vec<AdmittedPrimitive> = self
            .mesh
            .draws
            .iter()
            .enumerate()
            .map(|(material, range)| AdmittedPrimitive {
                range: range.clone(),
                material: material as u32,
                indices: None,
                bounds: None,
            })
            .collect();
        SceneProgram {
            mesh: self.mesh,
            indexed: None,
            materials: self.materials,
            textures,
            bounds: self.bounds,
            ground: Some(lift_ground(&self.ground, &primitives)),
        }
    }
}

/// R4 + R11: the shared ground-role LIFT — the legacy
/// position-implied [`GroundRoles`] become primitive-referencing
/// [`GroundRole`]s (the receiver's primitive resolved from its
/// first vertex's owning draw range, each reflected position's
/// primitive the material the reflection set layout textures it
/// with — `1 + position`, the agreement check's own mapping).
/// Shared by [`SceneDescription::admit`] (the distillation) and
/// [`SceneDescription::into_program`] (the authoring lift), so the
/// two bridges can never disagree. Pure.
fn lift_ground(roles: &GroundRoles, primitives: &[AdmittedPrimitive]) -> GroundPlan {
    GroundPlan {
        receiver: GroundRole {
            primitive: owning_primitive(primitives, roles.receiver.start)
                .map(|index| index as u32)
                .unwrap_or(0),
            range: roles.receiver.clone(),
        },
        receiver_plane_y: roles.receiver_plane_y,
        reflected: roles
            .reflected
            .iter()
            .enumerate()
            .map(|(position, range)| GroundRole {
                primitive: 1 + position as u32,
                range: range.clone(),
            })
            .collect(),
    }
}

// ═══════════════════════ the R4 generalized tier ═══════════════════════
// (the audit's "describe materials and reflection roles as data": the
// admitted primitive that names mesh + material once, per-asset
// rectangular textures carrying G5 roles, the OPTIONAL ground plan,
// the generalized admission that produces it, and the scene
// GENERATION ledger modeling publication/retirement. The legacy
// [`SceneDescription`]/[`GroundRoles`] above stay the ATTACH path's
// compatibility input — [`SceneDescription::admit`] is the bridge
// that distills them into this tier's one admitted form.)

/// R4: one ADMITTED PRIMITIVE — an immutable mesh range and the
/// material that range draws, named ONCE. The legacy authoring
/// path carries the two halves SEPARATELY (the mesh's draw table
/// in material order, the material table beside it), so every
/// consumer re-derives the coupling at each read — the reflection
/// recorder's set pick (`material = 1 + position`) is exactly such
/// a re-derivation, and it is the coupling the material-swap
/// defect broke. The admitted form names the pair once; a consumer
/// that needs "the material this geometry draws" reads it here.
///
/// R11 (the rendering audit's extension, LANDED): the primitive
/// additionally carries its OPTIONAL index draw range
/// ([`Self::indices`]) and its OPTIONAL local bounds
/// ([`Self::bounds`]). The `range` field keeps its landed meaning —
/// the VERTEX-space draw range, the nonindexed shadow — and when
/// the scene carries an index stream the primitive's DRAW is
/// `indices` (a slice of the stream); [`Self::draw_range`] names
/// the LIVE stream's range (the indices when present, the vertex
/// range otherwise), the coordinates every stream-space consumer
/// (the ground roles, the culling planner, the pass draw loops)
/// reads. The scene-level bounds live on
/// [`AdmittedScene::bounds`]; the spatial groups the CPU culling
/// consumes live on [`AdmittedScene::groups`].
#[derive(Debug, Clone, PartialEq)]
pub struct AdmittedPrimitive {
    /// The mesh range (a triangle-aligned, contiguous slice of the
    /// whole-mesh draw — the whole [`SceneMesh::admit_draws`]
    /// contract, retained). VERTEX space — the nonindexed shadow;
    /// on an indexed scene this is the flat expansion's range, and
    /// the primitive's live draw is [`Self::indices`].
    pub range: Range<u32>,
    /// The material this range draws (an index into
    /// [`AdmittedScene::materials`], in-bounds by construction —
    /// `primitives[i].material == i as u32`).
    pub material: u32,
    /// R11: the primitive's OPTIONAL index draw range — a slice of
    /// the scene's [`IndexStream`] (in-bounds, non-inverted,
    /// triangle-aligned at both boundaries, validated at
    /// admission). `None` on every nonindexed scene (the landed
    /// shape); `Some` on every primitive of an indexed scene, the
    /// ranges together forming the same one-per-material,
    /// contiguous, covering table the vertex shadow carries — the
    /// depth pass's whole-stream draw and the lit pass's per-range
    /// draws assemble the same primitive set through EITHER table.
    pub indices: Option<Range<u32>>,
    /// R11: the primitive's OPTIONAL local bounds — its own AABB
    /// (world space; the mesh's vertices are world-space). Finite
    /// and ordered per axis when present (the R02 domain). Retained
    /// for the counting oracle, the census and the future GPU
    /// culling pass; the conservative CPU culling consumes the
    /// spatial GROUPS ([`AdmittedScene::groups`]), never these.
    pub bounds: Option<SceneBounds>,
}

impl AdmittedPrimitive {
    /// R11: the primitive's LIVE draw range — the index range when
    /// the scene carries an index stream, the vertex range
    /// otherwise. Every stream-space consumer (the ground-role
    /// subrange checks, the culling planner's material table, the
    /// reflection's material resolution) reads this, so the
    /// nonindexed shape's facts are VERBATIM the landed vertex
    /// facts (the additive byte-identity).
    pub fn draw_range(&self) -> &Range<u32> {
        self.indices.as_ref().unwrap_or(&self.range)
    }
}

/// R11: the optional whole-mesh index stream — the authored
/// triangle list as REFERENCES into the vertex buffer, in either
/// width the audit names. The stream NEVER rewrites the vertex
/// buffer: imported vertex splits (UV seams, per-face normals,
/// skin weights — vertices that share a position but differ in any
/// attribute) stay separate vertices the stream references
/// individually (NO WELDING — the admission is bounds-checking
/// only). Built for authors by the exact-equality indexer
/// ([`crate::lit_mesh::indexed_from_flat`]) or hand-authored from
/// an importer.
///
/// The width is the STREAM's own property (one buffer, one type):
/// `U16` when every reference fits a `u16` (the indexer's choice
/// below 65 536 unique vertices), `U32` otherwise. Vulkan's
/// `types::IndexType` maps 1:1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexStream {
    /// 16-bit indices (2 bytes each).
    U16(Vec<u16>),
    /// 32-bit indices (4 bytes each).
    U32(Vec<u32>),
}

impl IndexStream {
    /// Whether the stream carries no indices at all (the admission
    /// refuses an empty `Some` — author the nonindexed form — but
    /// the fact stays observable).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The stream's length in indices (the whole-stream draw count;
    /// validated a multiple of [`VERTICES_PER_TRIANGLE`] at
    /// admission — the depth pass's whole-stream draw assembles
    /// whole triangles exactly as the whole-mesh vertex draw does).
    pub fn len(&self) -> u32 {
        match self {
            Self::U16(indices) => indices.len() as u32,
            Self::U32(indices) => indices.len() as u32,
        }
    }

    /// The vertex index at `position` (the draw's fetch order).
    pub fn index(&self, position: u32) -> u32 {
        match self {
            Self::U16(indices) => indices[position as usize] as u32,
            Self::U32(indices) => indices[position as usize],
        }
    }

    /// The stream's byte length (the upload's demand and the
    /// census's resident-bytes term).
    pub fn byte_len(&self) -> u64 {
        match self {
            Self::U16(indices) => indices.len() as u64 * size_of::<u16>() as u64,
            Self::U32(indices) => indices.len() as u64 * size_of::<u32>() as u64,
        }
    }

    /// The bytes one index carries (the width in bytes — 2 or 4).
    pub fn width_bytes(&self) -> u64 {
        match self {
            Self::U16(_) => size_of::<u16>() as u64,
            Self::U32(_) => size_of::<u32>() as u64,
        }
    }

    /// The stream's tightly packed bytes (the staging upload's
    /// source — row-agnostic, a plain buffer copy).
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::U16(indices) => engine_animation::pod::cast_slice(indices),
            Self::U32(indices) => engine_animation::pod::cast_slice(indices),
        }
    }

    /// R11's differential oracle: the EXPANSION of a stream range —
    /// the nonindexed vertex list the range's indices fetch, in
    /// draw order. The indexed-vs-nonindexed fixture differential
    /// demands this equal the authored flat list BYTE FOR BYTE
    /// (the same triangles, the same fetch order); the split-
    /// preservation witness demands it keep UV-seam and normal
    /// splits separate (the expansion references vertices, it never
    /// merges them).
    pub fn expand_against(&self, vertices: &[LitVertex], range: Range<u32>) -> Vec<LitVertex> {
        let mut expanded = Vec::with_capacity((range.end - range.start) as usize);
        for position in range {
            expanded.push(vertices[self.index(position) as usize]);
        }
        expanded
    }
}

/// R11: one SPATIAL GROUP — a contiguous slice of the scene's LIVE
/// draw stream plus the AABB of the geometry that slice draws. The
/// conservative CPU culling's granularity (the audit's "cull at
/// primitive-group granularity"): a group survives a frustum when
/// its bounds merely INTERSECT (the conservative direction — a
/// straddling group draws whole), and the surviving ranges are the
/// union of the surviving groups' stream slices, material-sorted
/// per pass. Authored with the indexed extension
/// ([`IndexedGeometry::groups`]); an EMPTY group table is the
/// landed flat default (no culling — every draw whole,
/// byte-identical).
#[derive(Debug, Clone, PartialEq)]
pub struct PrimitiveGroup {
    /// The group's contiguous draw-stream range (vertex stream on a
    /// nonindexed scene, index stream on an indexed one): validated
    /// non-inverted, triangle-aligned at both boundaries, and —
    /// across the table — starting at 0, contiguous and covering
    /// the whole live stream (a partition: no vertex of authored
    /// geometry sits outside every group, so culling can never drop
    /// ungrouped content).
    pub range: Range<u32>,
    /// The group's AABB (world space — the mesh is world-space).
    /// FINITE and ordered per axis (validated, the R02 domain): the
    /// conservative frustum test does support-point arithmetic over
    /// these six floats, and nonfinite endpoints degenerate it
    /// silently. Default admission does NOT check that the box contains
    /// the referenced vertices; authors of hand-edited groups can request
    /// [`crate::SceneProgram::validate_group_containment`].
    pub bounds: SceneBounds,
}

/// R11: the OPTIONAL indexed-geometry extension of a
/// [`SceneProgram`] — everything the audit's first change item
/// adds to the authoring tier, in ONE optional value. `None` (the
/// default, and every legacy bridge lift) is the landed nonindexed
/// shape: whole-material vertex ranges, no groups, no index buffer
/// — every existing admission and draw path byte-identical.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexedGeometry {
    /// The whole-mesh index stream (16/32-bit — see
    /// [`IndexStream`]). The vertex buffer is NOT rewritten: the
    /// stream references its vertices, splits included.
    pub stream: IndexStream,
    /// One index range per material, in material order — the draw
    /// table, index-stream edition: the SAME contract the vertex
    /// shadow carries ([`SceneMesh::admit_draws`]) over the stream
    /// (first start 0, non-inverted, contiguous, covering the
    /// stream, triangle-aligned at every boundary, and each range's
    /// emptiness AGREEING with the vertex shadow's — the two tables
    /// describe the same geometry).
    pub draws: Vec<Range<u32>>,
    /// One OPTIONAL local AABB per material, in material order (the
    /// admitted primitives' [`AdmittedPrimitive::bounds`] source);
    /// `None` entries carry no bounds. Finite and ordered when
    /// present (validated).
    pub primitive_bounds: Vec<Option<SceneBounds>>,
    /// The spatial-group partition of the LIVE draw stream (see
    /// [`PrimitiveGroup`]); EMPTY is the no-culling default (the
    /// indexed draws still go through the index buffer, but every
    /// range draws whole).
    pub groups: Vec<PrimitiveGroup>,
}

/// R4: one authored texture ASSET — the bytes, their OWN typed
/// extent (RECTANGULAR shapes admissible; the legacy path's uniform
/// [`TextureExtent::PROC_ALBEDO`] is this type's grandfathered
/// special case), and the G5 [`TextureRole`] that fixes the asset's
/// semantics, filtering and mip chain through
/// [`plan_texture_upload`] BEFORE any upload is planned. This is
/// the color/sampling contract's wiring surface: an authored
/// world-material albedo enters as [`TextureRole::WorldMaterial`]
/// and gains the sRGB decode view, the offline chain and the
/// trilinear sampler; the procedural set keeps its D-G5-1
/// grandfather (linear data, UNORM, single level, nearest) exactly
/// as the attach path applies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureAsset {
    /// The tightly packed RGBA8 texels (row-major,
    /// `extent.width × extent.height × 4` bytes — validated
    /// against the asset's OWN extent at admission).
    pub bytes: Vec<u8>,
    /// The asset's own extent — per-asset dimensions.
    pub extent: TextureExtent,
    /// The G5 role (the upload plan's source).
    pub role: TextureRole,
    /// COOK (experimental): the OPTIONAL pre-cooked mip chain — the
    /// levels a cooked artifact carried, validated at admission
    /// against the plan's own depth and the floor rule (the G01
    /// ladder's steps 1–2). `None` — every existing authoring site —
    /// is the generate-at-attach grandfather, byte-identical; the
    /// corner attach consumes a present chain instead of generating
    /// one (the SAME bytes the runtime's own generator produces —
    /// the cook's central invariant, pinned by the round-trip
    /// battery). A single-level plan never carries a chain (an
    /// admission refusal).
    pub cooked: Option<Vec<crate::textures::MipLevel>>,
}

/// R4: one wet-ground role as DATA — the mesh subrange the role
/// re-draws plus the PRIMITIVE it references (the role's material
/// is the referenced primitive's material, read through the
/// admitted table — never a position in a role array). The legacy
/// [`GroundRoles`] shape (a fixed two-entry array whose position
/// implied the material) is the compatibility input
/// [`SceneDescription::admit`] distills from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundRole {
    /// The referenced primitive (an index into
    /// [`AdmittedScene::primitives`], validated in-bounds at
    /// admission).
    pub primitive: u32,
    /// The role's mesh subrange — validated a SUBRANGE of the
    /// referenced primitive's range when non-empty (the
    /// material-swap refusal's generalized form); an empty role
    /// re-draws nothing and keeps the no-op legality.
    pub range: Range<u32>,
}

/// R4: the wet-ground PLAN — the generalized [`GroundRoles`]: the
/// receiver is the ground quad the wet re-draw re-rasterizes (the
/// mirrored scene sampled at the same screen position), the plane
/// is the height the wet camera mirrors across, and the reflected
/// roles are the masses the mirror draws toward the receiver —
/// each referencing its primitive.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundPlan {
    /// The receiver role (NON-EMPTY — validated; a subrange of its
    /// referenced primitive, the ground material's geometry in the
    /// corner authoring).
    pub receiver: GroundRole,
    /// The receiver's world-plane height (FINITE — validated; the
    /// mirrored camera's `2 · plane_y − eye` arithmetic consumes
    /// it).
    pub receiver_plane_y: f32,
    /// The reflected roles — ANY count (the strict-subset
    /// reflection the audit's five-material witness exercises; may
    /// be empty wholesale: a mirror that reflects nothing).
    pub reflected: Vec<GroundRole>,
}

/// R4: the GENERALIZED scene authoring input — the data-driven
/// successor to [`SceneDescription`] at the ADMISSION level. The
/// differences from the legacy shape, each the audit's own word:
/// the material table carries ANY count ≥ 1 (the descriptor
/// families size from the ADMITTED count — the legacy attach path
/// keeps its compiled three-material boundary as the documented S6
/// refusal until the shadowed/skinned set families are rebuilt
/// against dynamic counts, the flagged follow-up this tier is the
/// data contract for); the textures are PER-ASSET rectangular
/// extents with G5 roles; and the ground plan is OPTIONAL (`None`
/// is a DRY scene — no wet roles manufactured).
#[derive(Debug, Clone, PartialEq)]
pub struct SceneProgram {
    /// The static lit mesh (the same [`SceneMesh`] contract — the
    /// vertices plus the NONINDEXED vertex-space draw table, the
    /// shadow every indexed scene carries beside its stream so the
    /// indexed-vs-nonindexed differential has its other half).
    pub mesh: SceneMesh,
    /// R11: the OPTIONAL indexed-geometry extension (the index
    /// stream, the index draw table, the primitives' local bounds,
    /// and the spatial groups) — `None` is the landed nonindexed
    /// shape, additive in every direction.
    pub indexed: Option<IndexedGeometry>,
    /// The material table, index-stable, ANY count ≥ 1.
    pub materials: Vec<Material>,
    /// The texture assets, per-asset extent + role.
    pub textures: Vec<TextureAsset>,
    /// The scene's world AABB (the shadow cascade's projection
    /// domain — FINITE and ordered, the legacy path's own checks).
    pub bounds: SceneBounds,
    /// The wet-ground plan — `None` for a DRY scene.
    pub ground: Option<GroundPlan>,
}

/// R4: the ADMITTED SCENE — the immutable, validated form the
/// generalized consumers read: the per-material primitives (mesh +
/// material named once), the material table, the per-asset
/// textures, the world bounds, and the OPTIONAL wet-ground plan.
/// Produced ONLY by admission ([`SceneProgram::admit`], the
/// generalized path, or [`SceneDescription::admit`], the legacy
/// bridge) — every structural contract is checked at that boundary
/// and nothing downstream re-derives it.
#[derive(Debug, Clone, PartialEq)]
pub struct AdmittedScene {
    /// One primitive per material, in material order (the admitted
    /// draw table).
    pub primitives: Vec<AdmittedPrimitive>,
    /// The whole-mesh vertex count (the depth pass's whole-mesh
    /// draw — the typed admission fact).
    pub vertex_count: u32,
    /// R11: the whole-mesh index stream, `Some` on an indexed scene
    /// (retained for the device upload and the census —
    /// [`Self::resident_device_bytes`] counts its bytes) and the
    /// source of every primitive's [`AdmittedPrimitive::indices`].
    pub indices: Option<IndexStream>,
    /// R11: the spatial-group partition of the LIVE draw stream
    /// (EMPTY on the flat default — no conservative CPU culling;
    /// the frame flow plans nothing and every draw range is whole,
    /// byte-identical to the landed shape).
    pub groups: Vec<PrimitiveGroup>,
    /// The material table (validated content: positive-power-of-two
    /// shininess, finite specular, in-set texture indices).
    pub materials: Vec<Material>,
    /// The texture assets (validated: bytes match their OWN
    /// extents).
    pub textures: Vec<TextureAsset>,
    /// The scene's world AABB.
    pub bounds: SceneBounds,
    /// The wet-ground plan — `None` on a dry scene (no wet roles
    /// manufactured).
    pub ground: Option<GroundPlan>,
}

/// R4: the primitive whose range CONTAINS a vertex — the owning
/// primitive a role's material resolves through (the recorder's
/// `owning_material` mirrors this resolution over the live draw
/// table). The first non-empty range with `start ≤ vertex < end`
/// wins (the table is contiguous and covering, so exactly one
/// non-empty primitive contains any in-mesh vertex; a vertex at an
/// empty range's position belongs to the next non-empty range).
/// Pure.
fn owning_primitive(primitives: &[AdmittedPrimitive], vertex: u32) -> Option<usize> {
    primitives
        .iter()
        .position(|primitive| primitive.range.start <= vertex && vertex < primitive.range.end)
}

impl AdmittedScene {
    /// The admitted material count — the descriptor families'
    /// sizing source (R4: "size descriptors from the admitted
    /// material count"; the reflection set family reads exactly
    /// this).
    pub fn material_count(&self) -> usize {
        self.materials.len()
    }

    /// R11: the LIVE draw stream's length — the index stream's
    /// length on an indexed scene, the whole-mesh vertex count
    /// otherwise. The depth pass's whole-stream draw, the group
    /// partition's covering bound, and the counting oracle's
    /// denominator all read this ONE fact.
    pub fn draw_stream_len(&self) -> u32 {
        self.indices
            .as_ref()
            .map_or(self.vertex_count, |stream| stream.len())
    }

    /// The upload plans for the admitted assets, in asset order —
    /// G5's [`plan_texture_upload`] applied per asset through its
    /// OWN role and extent (the wiring surface: the procedural
    /// grandfather keeps the attach path's exact plan — linear
    /// data, UNORM, one level, nearest; an authored world material
    /// gains the sRGB decode view, the offline chain and the
    /// trilinear sampler).
    pub fn texture_upload_plans(&self) -> Vec<TextureUploadPlan> {
        self.textures
            .iter()
            .map(|asset| plan_texture_upload(asset.role, (asset.extent.width, asset.extent.height)))
            .collect()
    }

    /// R4 + D-G5-4: the generation's RESIDENT device-memory
    /// estimate — the census surface for the replacement peak (the
    /// audit's "measure peak memory during replacement"; RSS is
    /// owner-rig, the documented estimate is the CPU-verifiable
    /// form): every texture asset's storage — the base level plus
    /// the OFFLINE CHAIN's floor-rule levels when the role plans
    /// one, the exact byte sum `mip_chain_storage_bytes` reports
    /// for a generated chain — plus the mesh's vertex bytes plus
    /// the per-material uniform tails ([f32; 4] each). A
    /// replacement's PEAK is this value summed over the ledger's
    /// [`SceneLedger::peak_resident_generations`] — during a swap
    /// the retiring and the publishing generation are both
    /// resident.
    pub fn resident_device_bytes(&self) -> u64 {
        let mut bytes = 0_u64;
        for (asset, plan) in self.textures.iter().zip(self.texture_upload_plans()) {
            bytes += planned_chain_storage_bytes(asset.extent, plan.mip_levels);
        }
        bytes += u64::from(self.vertex_count) * size_of::<LitVertex>() as u64;
        // R11: an indexed scene's device memory carries the index
        // buffer beside the vertex buffer (the census surface —
        // the audit's memory comparison).
        if let Some(stream) = &self.indices {
            bytes += stream.byte_len();
        }
        bytes += self.materials.len() as u64 * size_of::<[f32; 4]>() as u64;
        bytes
    }
}

/// R4 + D-G5-4: the storage a planned mip chain occupies — the
/// floor-rule level extents (`max(1, base >> k)`, Vulkan's own
/// arithmetic — the same rule `generate_mip_chain` applies against
/// the BASE extent), summed with the extent's bytes per texel.
/// EXACT, not an approximation: it equals
/// `mip_chain_storage_bytes(&generate_mip_chain(..))` for the same
/// extent and plan depth (the in-file battery pins this on
/// rectangular shapes) — the estimate needs no generated chain.
/// Pure.
fn planned_chain_storage_bytes(extent: TextureExtent, mip_levels: u32) -> u64 {
    let mut bytes = 0_u64;
    for level in 0..mip_levels {
        let width = (extent.width >> level).max(1);
        let height = (extent.height >> level).max(1);
        bytes += u64::from(width) * u64::from(height) * u64::from(extent.bytes_per_texel);
    }
    bytes
}

/// A successful validation tied to the exact program checked. Only the
/// validator can construct it. The immutable borrow covers the resource
/// build so no index or texture can change between validation and upload.
pub(crate) struct CheckedProgram<'a> {
    program: &'a SceneProgram,
    primitives: Vec<AdmittedPrimitive>,
    vertex_count: u32,
}

impl CheckedProgram<'_> {
    pub(crate) fn program(&self) -> &SceneProgram {
        self.program
    }

    pub(crate) fn primitives(&self) -> &[AdmittedPrimitive] {
        &self.primitives
    }
}

impl SceneProgram {
    /// Run the complete admission checks without retaining a snapshot
    /// or copying index, texture or mip data.
    pub fn validate(&self) -> Result<(), RendererError> {
        self.checked().map(drop)
    }

    /// R4: admits the program WHOLE, device-free — the generalized
    /// admission ([`SceneDescription::validate`]'s contracts minus
    /// the compiled-family boundary, plus the per-asset and
    /// primitive-reference contracts). A refusal builds nothing
    /// (the capture-refusal discipline, attach-time form). The
    /// checks, in order: the material table non-empty (ANY count ≥
    /// 1 — the families size from the admitted count); the mesh's
    /// draw table through the SAME typed admission
    /// ([`SceneMesh::admit_draws`]); the mesh's floats finite (the
    /// R5 domain); the material table's CONTENT (the R5 checks) and
    /// every texture index inside the ASSET set; every asset's
    /// bytes at its OWN typed extent (rectangular shapes
    /// admissible) and its texel size exactly the ROLE's planned
    /// format (RENDER-02: the upload consumes the role's format —
    /// RGBA8, 4 B/texel today); the bounds FINITE and ordered (the R02 domain);
    /// R11's indexed extension (see [`Self::admit`]'s
    /// `admit_indexed_geometry` step: every stream index inside
    /// the vertex buffer, the index draw table carrying the whole
    /// [`SceneMesh::admit_draws`] contract over the stream, the
    /// primitives' local bounds finite and ordered, and the spatial
    /// groups a triangle-aligned contiguous covering PARTITION of
    /// the live draw stream); and the ground plan — `None` passes
    /// untouched (the DRY scene), `Some` checks the receiver
    /// (non-empty, in-stream, triangle-aligned, a subrange of its
    /// referenced primitive), the mirror plane (finite), and every
    /// reflected role (the primitive reference in-bounds, the range
    /// non-inverted, in-stream, triangle-aligned, and — when
    /// non-empty — a SUBRANGE of its referenced primitive's LIVE
    /// draw range: the material-swap refusal's generalized form, by
    /// construction rather than by position).
    pub fn admit(&self) -> Result<AdmittedScene, RendererError> {
        let checked = self.checked()?;
        Ok(AdmittedScene {
            primitives: checked.primitives,
            vertex_count: checked.vertex_count,
            indices: self.indexed.as_ref().map(|i| i.stream.clone()),
            groups: self
                .indexed
                .as_ref()
                .map_or_else(Vec::new, |i| i.groups.clone()),
            materials: self.materials.clone(),
            textures: self.textures.clone(),
            bounds: self.bounds,
            ground: self.ground.clone(),
        })
    }

    pub(crate) fn checked(&self) -> Result<CheckedProgram<'_>, RendererError> {
        let SceneProgram {
            mesh,
            indexed,
            materials,
            textures,
            bounds,
            ground,
        } = self;
        // ---- the material table's shape: ANY count ≥ 1 (the
        // descriptor families size from the admitted count — the
        // legacy attach boundary is NOT re-imposed here; the
        // attach path keeps its own documented refusal) ----
        if materials.is_empty() {
            return Err(RendererError::Vulkan(
                "the scene material table is empty".into(),
            ));
        }
        // ---- the mesh's draw table + the R5 finite-vertex domain:
        // the SAME typed admission and checks the legacy path runs
        // (shared verbatim — one contract, two authoring inputs) --
        if mesh.vertices.is_empty() {
            return Err(RendererError::Vulkan("the scene mesh is empty".into()));
        }
        // ---- the mesh's vertex draw table + the R5 finite-vertex
        // domain: the SAME typed admission and checks the legacy
        // path runs on the flat default (shared verbatim — one
        // contract, two authoring inputs). An INDEXED scene runs
        // the RELAXED metadata form instead: its vertex buffer is
        // the DEDUPLICATED set the stream references, whose
        // per-material unique spans are generally NOT contiguous
        // (an importer's shape), so only the table's length,
        // non-inversion and in-buffer bounds are enforceable — the
        // DRAWS are the index table's, and the two tables' per-
        // material EMPTINESS must agree (they describe the same
        // geometry). ----
        let draws = match indexed {
            None => mesh.admit_draws(materials.len())?,
            Some(_) => admit_vertex_spans(mesh, materials.len())?,
        };
        let vertex_count = draws.whole_mesh_vertex_count();
        for (index, vertex) in mesh.vertices.iter().enumerate() {
            let finite = vertex
                .pos
                .iter()
                .chain(vertex.normal.iter())
                .chain(vertex.uv.iter())
                .all(|value| value.is_finite());
            if !finite {
                return Err(RendererError::Vulkan(format!(
                    "scene mesh vertex {index} carries a nonfinite component \
                     (position {:?}, normal {:?}, uv {:?} — malformed geometry \
                     reaches the shaders silently)",
                    vertex.pos, vertex.normal, vertex.uv
                )));
            }
        }
        // ---- the material table's content (R5) and the per-asset
        // extents: every texture index inside the ASSET set, every
        // shininess a positive power of two, every specular color
        // finite, every asset's bytes at its OWN typed extent (the
        // per-asset dimensions — rectangular shapes included), and
        // every asset's texel size exactly its ROLE's planned
        // format (RENDER-02: the upload consumes the role's
        // format — RGBA8, 4 B/texel today)
        // ----
        for (index, material) in materials.iter().enumerate() {
            if material.texture as usize >= textures.len() {
                return Err(RendererError::Vulkan(format!(
                    "scene material {index}'s albedo texture index {} falls \
                     outside the attached set ({} assets)",
                    material.texture,
                    textures.len()
                )));
            }
            if !material.shininess.is_power_of_two() {
                return Err(RendererError::Vulkan(format!(
                    "scene material {index}'s shininess {} is not a positive \
                     power of two (the specular shader's repeated-squaring \
                     exponent is exact only for powers of two; author 8 or \
                     16 — not 12 or 0)",
                    material.shininess
                )));
            }
            if !material.specular.iter().all(|value| value.is_finite()) {
                return Err(RendererError::Vulkan(format!(
                    "scene material {index}'s specular color {:?} is not \
                     finite (nonfinite coefficients reach the lit shader's \
                     arithmetic silently)",
                    material.specular
                )));
            }
        }
        for (index, asset) in textures.iter().enumerate() {
            if !asset.extent.matches(&asset.bytes) {
                return Err(RendererError::Vulkan(format!(
                    "scene texture asset {index} is {} bytes; its own typed \
                     extent is {}×{}×{} B/texel ({} bytes) — per-asset \
                     dimensions, rectangular shapes included",
                    asset.bytes.len(),
                    asset.extent.width,
                    asset.extent.height,
                    asset.extent.bytes_per_texel,
                    asset.extent.byte_len()
                )));
            }
            // RENDER-02: the per-asset TEXEL-SIZE cross-check. The
            // byte-count contract above validates the bytes against
            // the extent's OWN claimed texel size, but the upload
            // plan's format comes from the ROLE (RGBA8 today) — an
            // authored extent at another texel size admitted here
            // and reached the upload path, where a chain-bearing
            // role hit the mip generator's assert inside
            // `Renderer::attach_program` (a public safe API — the
            // crate's contract keeps refusals device-free, whole,
            // before anything is built) and a single-level role
            // read the bytes at the wrong stride. The extent must
            // carry exactly the bytes the ROLE's planned format
            // packs per texel.
            let planned_texel_bytes = texel_bytes(
                plan_texture_upload(asset.role, (asset.extent.width, asset.extent.height)).format,
            )?;
            if u64::from(asset.extent.bytes_per_texel) != planned_texel_bytes {
                return Err(RendererError::Vulkan(format!(
                    "scene texture asset {index} authors {} B/texel but its \
                     role {:?} plans {} B/texel (RGBA8) — the upload consumes \
                     the ROLE's format, so a mismatched texel size reads the \
                     bytes at the wrong stride (author 4-byte RGBA8 texels)",
                    asset.extent.bytes_per_texel, asset.role, planned_texel_bytes
                )));
            }
            // COOK (experimental): a PRESENT chain validates against
            // the plan's own depth and the floor rule — the same
            // device-free contracts the loader ran, re-derived here
            // (the admission never trusts the loader's caller). A
            // single-level plan never carries a chain (nothing to
            // cook); a chain-bearing plan's chain must hold exactly
            // the levels the planner promises, each at its floor-rule
            // extent and tightly packed RGBA8 length, with level 0
            // IDENTICAL to the asset's own bytes (the artifact's base
            // IS the base).
            if let Some(chain) = &asset.cooked {
                let plan =
                    plan_texture_upload(asset.role, (asset.extent.width, asset.extent.height));
                if plan.mip_levels == 1 {
                    return Err(RendererError::Vulkan(format!(
                        "scene texture asset {index} carries a cooked chain but its \
                         role {:?} plans a single level (nothing to cook — the \
                         chain belongs to chain-bearing roles only)",
                        asset.role
                    )));
                }
                if chain.len() as u32 != plan.mip_levels {
                    return Err(RendererError::Vulkan(format!(
                        "scene texture asset {index} carries a {}-level cooked \
                         chain but its role plans {} levels for {}×{} (the \
                         planner is the single source of the chain depth)",
                        chain.len(),
                        plan.mip_levels,
                        asset.extent.width,
                        asset.extent.height
                    )));
                }
                for (level, mip) in chain.iter().enumerate() {
                    let floor_width = (asset.extent.width >> level).max(1);
                    let floor_height = (asset.extent.height >> level).max(1);
                    if (mip.extent.width, mip.extent.height) != (floor_width, floor_height) {
                        return Err(RendererError::Vulkan(format!(
                            "scene texture asset {index}'s cooked level {level} is \
                             {}×{} but the floor rule against the base {}×{} is \
                             {}×{}",
                            mip.extent.width,
                            mip.extent.height,
                            asset.extent.width,
                            asset.extent.height,
                            floor_width,
                            floor_height
                        )));
                    }
                    if mip.texels.len() as u64
                        != u64::from(floor_width) * u64::from(floor_height) * 4
                    {
                        return Err(RendererError::Vulkan(format!(
                            "scene texture asset {index}'s cooked level {level} is \
                             {} bytes but {}×{} RGBA8 tightly packs {} (the \
                             upload consumes tightly packed texels)",
                            mip.texels.len(),
                            floor_width,
                            floor_height,
                            u64::from(floor_width) * u64::from(floor_height) * 4
                        )));
                    }
                }
                if chain[0].texels != asset.bytes {
                    return Err(RendererError::Vulkan(format!(
                        "scene texture asset {index}'s cooked chain's base level \
                         differs from the asset's own bytes (the artifact's \
                         level 0 IS the base — a mismatch means the chain and \
                         the bytes disagree on the source)"
                    )));
                }
            }
        }
        // ---- the bounds: FINITE and ordered per axis (the R02
        // domain, shared with the legacy path) ----
        for axis in 0..3 {
            if !matches!(
                bounds.min[axis].partial_cmp(&bounds.max[axis]),
                Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
            ) || !bounds.min[axis].is_finite()
                || !bounds.max[axis].is_finite()
            {
                return Err(RendererError::Vulkan(format!(
                    "the scene bounds are degenerate or nonfinite on axis \
                     {axis} (min {} vs max {} — the shadow cascade's \
                     projection math consumes the AABB and degenerates on \
                     nonfinite input)",
                    bounds.min[axis], bounds.max[axis]
                )));
            }
        }
        // ---- R11: the indexed extension, admitted WHOLE before any
        // primitive references it (the stream's indices in-bounds,
        // the index draw table carrying the vertex table's own
        // contract over the stream, the local bounds finite, and
        // the spatial groups a partition of the LIVE draw stream).
        // `None` skips everything — the landed nonindexed shape. --
        admit_indexed_geometry(indexed, &draws, vertex_count)?;
        let extension = indexed.as_ref();
        let stream_len = extension.map_or(vertex_count, |admitted| admitted.stream.len());
        // ---- the primitives: the admitted draw table with the
        // material named once per range, the R11 index ranges and
        // local bounds attached ----
        let primitives: Vec<AdmittedPrimitive> = draws
            .ranges()
            .iter()
            .enumerate()
            .map(|(material, range)| AdmittedPrimitive {
                range: range.clone(),
                material: material as u32,
                indices: extension.map(|admitted| admitted.draws[material].clone()),
                bounds: extension.and_then(|admitted| admitted.primitive_bounds[material]),
            })
            .collect();
        // ---- the ground plan: OPTIONAL. `None` is the DRY scene —
        // no wet roles manufactured (the audit's word: "make ground
        // roles optional"); `Some` admits the plan's roles against
        // their REFERENCED primitives, in the LIVE draw stream's
        // coordinates (the vertex stream on the flat default —
        // VERBATIM the landed checks — the index stream on an
        // indexed scene). ----
        if let Some(plan) = ground {
            if !plan.receiver_plane_y.is_finite() {
                return Err(RendererError::Vulkan(format!(
                    "the wet ground's mirror-plane height {} is not finite \
                         (the reflection camera mirrors across it)",
                    plan.receiver_plane_y
                )));
            }
            admit_ground_role(&plan.receiver, &primitives, stream_len, "receiver", true)?;
            for (index, role) in plan.reflected.iter().enumerate() {
                admit_ground_role(
                    role,
                    &primitives,
                    stream_len,
                    format_args!("reflected role {index}"),
                    false,
                )?;
            }
        }
        Ok(CheckedProgram {
            program: self,
            primitives,
            vertex_count,
        })
    }
}

/// R11: admits an INDEXED scene's vertex-span table — the relaxed
/// metadata form of [`SceneMesh::admit_draws`]: the table's LENGTH
/// is the material count and every range is non-inverted and
/// inside the (deduplicated) vertex buffer. The covering/
/// contiguity/alignment contracts of the flat form are NOT
/// imposed: the stream's references make no per-material
/// contiguity promise over the unique buffer (an importer's
/// arbitrary vertex order), and the DRAWS are the index table's —
/// the emptiness agreement between the two tables (in
/// [`admit_indexed_geometry`]) is the coupling that keeps them
/// describing the same geometry. Pure.
fn admit_vertex_spans(mesh: &SceneMesh, material_count: usize) -> Result<DrawTable, RendererError> {
    if mesh.draws.len() != material_count {
        return Err(RendererError::Vulkan(format!(
            "the scene mesh has {} vertex-span entries but the material table has \
             {} (one span per material — the index draw table carries the draws)",
            mesh.draws.len(),
            material_count
        )));
    }
    if mesh.draws.is_empty() {
        return Err(RendererError::Vulkan(
            "the scene mesh's vertex-span table is empty (an indexed scene with a \
             nonempty material table draws through its index ranges)"
                .into(),
        ));
    }
    let vertex_count = narrow_vertex_count(mesh.vertices.len())?;
    for (index, span) in mesh.draws.iter().enumerate() {
        if span.start > span.end {
            return Err(RendererError::Vulkan(format!(
                "the scene mesh's vertex span {index} [{}, {}) is inverted",
                span.start, span.end
            )));
        }
        if span.end > vertex_count {
            return Err(RendererError::Vulkan(format!(
                "the scene mesh's vertex span {index} [{}, {}) falls outside the \
                 vertex buffer ({vertex_count} vertices)",
                span.start, span.end
            )));
        }
    }
    // The retained whole count is the buffer's own length (the
    // census's vertex term).
    Ok(DrawTable {
        ranges: mesh.draws.clone(),
        vertex_count,
    })
}

/// R11: admits the OPTIONAL indexed extension WHOLE, device-free —
/// a refusal builds nothing. The contracts, in order:
///
/// 1. **The stream non-empty** — `Some` MEANS indexed authoring; an
///    empty stream is an authoring error (the nonindexed form is
///    the default), refused fail-visible rather than silently
///    drawing nothing.
/// 2. **The stream TRIANGLE-ALIGNED** — its length a multiple of
///    [`VERTICES_PER_TRIANGLE`], so the depth pass's whole-stream
///    draw assembles whole triangles exactly as the whole-mesh
///    vertex draw does (CA-15's contract, stream edition).
/// 3. **Every index IN BOUNDS** — each references a vertex of the
///    mesh's buffer; a bad index is an out-of-bounds vertex fetch
///    on the GPU (silently undefined), refused with the number.
/// 4. **The index draw table** — the vertex table's own whole
///    contract over the stream: one range per material, first
///    start 0, non-inverted, contiguous, covering, every boundary
///    triangle-aligned, and each range's EMPTINESS agreeing with
///    the vertex shadow's (the two tables describe the same
///    geometry — a material drawing through one while absent from
///    the other is an authoring disagreement, not a legal shape).
/// 5. **The primitives' local bounds** — one entry per material
///    (None carries none); every `Some` FINITE and ordered per
///    axis (the R02 domain: the conservative frustum test does
///    support-point arithmetic over these floats).
/// 6. **The spatial groups** — a PARTITION of the live draw stream:
///    first start 0, non-inverted, contiguous, covering the whole
///    stream, every boundary triangle-aligned (a group boundary
///    inside a triangle would make the culler's surviving ranges
///    assemble primitives no whole draw ever authored), and every
///    group's bounds finite and ordered (the same R02 domain — the
///    conservative AABB-frustum test consumes them).
///
/// The vertex buffer is NEVER rewritten: the stream references its
/// vertices, imported splits included (no welding — the audit's
/// own word).
fn admit_indexed_geometry(
    indexed: &Option<IndexedGeometry>,
    vertex_table: &DrawTable,
    vertex_count: u32,
) -> Result<(), RendererError> {
    let Some(IndexedGeometry {
        stream,
        draws,
        primitive_bounds,
        groups,
    }) = indexed
    else {
        return Ok(());
    };
    // 1. The stream is non-empty.
    let stream_len = stream.len();
    if stream_len == 0 {
        return Err(RendererError::Vulkan(
            "the scene's index stream is empty (author the nonindexed form — \
             an indexed scene draws through its stream)"
                .into(),
        ));
    }
    // 2. The whole-stream draw's triangle alignment (CA-15).
    if !triangle_list_boundary(stream_len) {
        return Err(RendererError::Vulkan(format!(
            "the scene's index stream carries {stream_len} indices — not a \
             multiple of {VERTICES_PER_TRIANGLE} (the depth pass's \
             whole-stream draw would assemble an incomplete trailing \
             triangle)"
        )));
    }
    // 3. Every index inside the vertex buffer (checked ONCE here;
    // the GPU fetch is silently undefined outside it).
    for position in 0..stream_len {
        let index = stream.index(position);
        if index >= vertex_count {
            return Err(RendererError::Vulkan(format!(
                "the scene's index stream references vertex {index} at \
                 position {position} but the mesh carries {vertex_count} \
                 vertices (an out-of-bounds index is an undefined vertex \
                 fetch on the device)"
            )));
        }
    }
    // 4. The index draw table — the vertex table's whole contract
    // over the stream (the table-length equality first, so the
    // per-range loop below cannot under-index).
    if draws.len() != vertex_table.ranges().len() {
        return Err(RendererError::Vulkan(format!(
            "the scene's index draw table has {} ranges but the vertex table \
             carries {} (one index range per material, in material order — \
             the two tables describe the same geometry)",
            draws.len(),
            vertex_table.ranges().len()
        )));
    }
    let Some(first) = draws.first() else {
        return Err(RendererError::Vulkan(
            "the scene's index draw table is empty (an indexed scene with a \
             nonempty material table draws through its index ranges)"
                .into(),
        ));
    };
    if first.start != 0 {
        return Err(RendererError::Vulkan(format!(
            "the scene's first index draw range starts at {} (the ranges must \
             start at index 0 — the depth pass draws the whole stream)",
            first.start
        )));
    }
    for (index, range) in draws.iter().enumerate() {
        if range.start > range.end {
            return Err(RendererError::Vulkan(format!(
                "the scene's index draw range {index} [{}, {}) is inverted \
                 (every range must satisfy start ≤ end)",
                range.start, range.end
            )));
        }
        // CA-15: both boundaries on primitive boundaries of the
        // stream's triangle-list topology.
        if !triangle_list_boundary(range.start) || !triangle_list_boundary(range.end) {
            return Err(RendererError::Vulkan(format!(
                "the scene's index draw range {index} [{}, {}) is not \
                 triangle-aligned (triangle-list boundaries are multiples of \
                 {}; the depth pass's whole-stream draw and the lit pass's \
                 per-range draws would assemble different primitive sets)",
                range.start, range.end, VERTICES_PER_TRIANGLE
            )));
        }
        // The emptiness agreement: the vertex shadow and the index
        // table describe the same geometry, so a material drawing
        // through one table while absent from the other refuses.
        let shadow = &vertex_table.ranges()[index];
        let shadow_empty = shadow.start == shadow.end;
        let stream_empty = range.start == range.end;
        if shadow_empty != stream_empty {
            return Err(RendererError::Vulkan(format!(
                "the scene's index draw range {index} [{}, {}) disagrees with \
                 the vertex shadow [{}, {}) — one is empty while the other \
                 draws (the two tables describe the same geometry; a \
                 material drawing through only one is an authoring error)",
                range.start, range.end, shadow.start, shadow.end
            )));
        }
    }
    for (index, pair) in draws.windows(2).enumerate() {
        if pair[0].end != pair[1].start {
            return Err(RendererError::Vulkan(format!(
                "the scene's index draw ranges must be contiguous (range \
                 {index} ends at {} but range {} starts at {})",
                pair[0].end,
                index + 1,
                pair[1].start
            )));
        }
    }
    if draws.last().is_none_or(|range| range.end != stream_len) {
        return Err(RendererError::Vulkan(format!(
            "the scene's last index draw range ends at {} but the stream \
             carries {stream_len} indices (the ranges must cover the whole \
             stream)",
            draws.last().map_or(0, |range| range.end)
        )));
    }
    // 5. The primitives' local bounds.
    if primitive_bounds.len() != vertex_table.ranges().len() {
        return Err(RendererError::Vulkan(format!(
            "the scene's primitive local-bounds table has {} entries but the \
             material table carries {} (one OPTIONAL bounds per material)",
            primitive_bounds.len(),
            vertex_table.ranges().len()
        )));
    }
    for (index, bounds) in primitive_bounds.iter().enumerate() {
        if let Some(bounds) = bounds
            && !bounds_finite_ordered(bounds)
        {
            return Err(RendererError::Vulkan(format!(
                "the scene's primitive {index}'s local bounds are degenerate \
                 or nonfinite (min {:?} vs max {:?} — the conservative \
                 frustum test does support-point arithmetic over them and \
                 degenerates silently)",
                bounds.min, bounds.max
            )));
        }
    }
    // 6. The spatial groups — the partition of the live draw stream.
    admit_group_partition(groups, stream_len)
}

/// R11: admits the spatial-GROUP table as a PARTITION of the live
/// draw stream — first start 0, every range non-inverted and
/// triangle-aligned, contiguous, covering the whole stream (so the
/// conservative culler can never drop ungrouped authored geometry:
/// every stream position belongs to exactly one group), and every
/// group's AABB finite and ordered (the R02 domain). An EMPTY table
/// is the flat default (no culling) and admits untouched. Pure.
fn admit_group_partition(groups: &[PrimitiveGroup], stream_len: u32) -> Result<(), RendererError> {
    let Some(first) = groups.first() else {
        return Ok(());
    };
    if first.range.start != 0 {
        return Err(RendererError::Vulkan(format!(
            "the scene's first spatial group starts at stream position {} \
             (the groups must start at 0 and cover the whole draw stream — \
             geometry outside every group could never be culled away \
             correctly)",
            first.range.start
        )));
    }
    for (index, group) in groups.iter().enumerate() {
        if group.range.start > group.range.end {
            return Err(RendererError::Vulkan(format!(
                "the scene's spatial group {index} [{}, {}) is inverted",
                group.range.start, group.range.end
            )));
        }
        if group.range.end > stream_len {
            return Err(RendererError::Vulkan(format!(
                "the scene's spatial group {index} [{}, {}) falls outside the \
                 draw stream ({stream_len} positions)",
                group.range.start, group.range.end
            )));
        }
        if !triangle_list_boundary(group.range.start) || !triangle_list_boundary(group.range.end) {
            return Err(RendererError::Vulkan(format!(
                "the scene's spatial group {index} [{}, {}) is not \
                 triangle-aligned (triangle-list boundaries are multiples of \
                 {}; a cull boundary inside a triangle would make the \
                 surviving ranges assemble primitives no whole draw authored)",
                group.range.start, group.range.end, VERTICES_PER_TRIANGLE
            )));
        }
        if !bounds_finite_ordered(&group.bounds) {
            return Err(RendererError::Vulkan(format!(
                "the scene's spatial group {index}'s bounds are degenerate or \
                 nonfinite (min {:?} vs max {:?} — the conservative \
                 AABB-frustum test consumes them and degenerates silently)",
                group.bounds.min, group.bounds.max
            )));
        }
    }
    for (index, pair) in groups.windows(2).enumerate() {
        if pair[0].range.end != pair[1].range.start {
            return Err(RendererError::Vulkan(format!(
                "the scene's spatial groups must be contiguous (group {index} \
                 ends at {} but group {} starts at {})",
                pair[0].range.end,
                index + 1,
                pair[1].range.start
            )));
        }
    }
    if groups
        .last()
        .is_none_or(|group| group.range.end != stream_len)
    {
        return Err(RendererError::Vulkan(format!(
            "the scene's last spatial group ends at {} but the draw stream \
             carries {stream_len} positions (the groups must cover the whole \
             stream — a gap is geometry no cull decision ever sees)",
            groups.last().map_or(0, |group| group.range.end)
        )));
    }
    Ok(())
}

/// R02's domain check, shared by the group bounds and the
/// primitives' local bounds: FINITE on every endpoint and ordered
/// min ≤ max per axis (a NaN refuses through the ordering, the
/// infinities through the finiteness). Pure.
fn bounds_finite_ordered(bounds: &SceneBounds) -> bool {
    (0..3).all(|axis| {
        bounds.min[axis].is_finite()
            && bounds.max[axis].is_finite()
            && matches!(
                bounds.min[axis].partial_cmp(&bounds.max[axis]),
                Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
            )
    })
}

/// R4 + R11: admits ONE ground role against the primitive table — the
/// generalized tier's per-role contract (the legacy path's
/// mesh-wide checks + the primitive REFERENCE): the referenced
/// primitive exists; the range is non-inverted, inside the LIVE
/// draw stream, and TRIANGLE-ALIGNED at both boundaries (the CA-15
/// uniform role policy); non-empty when the role requires content
/// (the receiver); and — the material-swap refusal's generalized
/// form — a NON-EMPTY range must be a SUBRANGE of its referenced
/// primitive's LIVE draw range ([`AdmittedPrimitive::draw_range`]:
/// the vertex range on the flat default — VERBATIM the landed
/// check — the index range on an indexed scene), so the role's
/// re-draw samples exactly the material the referenced geometry
/// draws. An empty range keeps the no-op legality (it re-draws
/// nothing; the primitive reference still must resolve).
fn admit_ground_role(
    role: &GroundRole,
    primitives: &[AdmittedPrimitive],
    stream_len: u32,
    what: impl std::fmt::Display,
    require_non_empty: bool,
) -> Result<(), RendererError> {
    let Some(primitive) = primitives.get(role.primitive as usize) else {
        return Err(RendererError::Vulkan(format!(
            "the wet ground's {what} references primitive {} but the admitted \
             table carries {} primitives",
            role.primitive,
            primitives.len()
        )));
    };
    if role.range.start > role.range.end {
        return Err(RendererError::Vulkan(format!(
            "the wet ground's {what} range [{}, {}) is inverted",
            role.range.start, role.range.end
        )));
    }
    if role.range.end > stream_len {
        return Err(RendererError::Vulkan(format!(
            "the wet ground's {what} range [{}, {}) falls outside the draw \
             stream ({stream_len} positions)",
            role.range.start, role.range.end
        )));
    }
    if require_non_empty && role.range.start >= role.range.end {
        return Err(RendererError::Vulkan(format!(
            "the wet ground's {what} range [{}, {}) is empty",
            role.range.start, role.range.end
        )));
    }
    if !triangle_list_boundary(role.range.start) {
        return Err(RendererError::Vulkan(format!(
            "the wet ground's {what} range starts at stream position {} — \
             inside a triangle (triangle-list boundaries are multiples of {}; \
             the wet re-draw would rasterize primitives the lit pass never drew)",
            role.range.start, VERTICES_PER_TRIANGLE
        )));
    }
    if !triangle_list_boundary(role.range.end - role.range.start) {
        return Err(RendererError::Vulkan(format!(
            "the wet ground's {what} range [{}, {}) is {} positions long — not \
             a multiple of {} (the wet re-draw would assemble an incomplete \
             trailing triangle)",
            role.range.start,
            role.range.end,
            role.range.end - role.range.start,
            VERTICES_PER_TRIANGLE
        )));
    }
    let draw_range = primitive.draw_range().clone();
    if role.range.end > role.range.start
        && (role.range.start < draw_range.start || role.range.end > draw_range.end)
    {
        return Err(RendererError::Vulkan(format!(
            "the wet ground's {what} range [{}, {}) is not a subrange of its \
             referenced primitive {}'s draw range [{}, {}) — the role's \
             re-draw samples exactly the material the referenced geometry \
             draws, so a range drawn from another primitive's geometry would \
             sample the WRONG albedo (the material-swap defect, refused at \
             the reference)",
            role.range.start, role.range.end, role.primitive, draw_range.start, draw_range.end
        )));
    }
    Ok(())
}

// ═══════════════ the R4 scene GENERATION ledger ═══════════════

/// R4: the identity of one scene GENERATION — the monotonic tag a
/// published scene carries (the population/carve dirty-generation
/// protocol's scene-level counterpart; pending captures reference
/// it, and a replacement's retirement is keyed on it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SceneGeneration(u64);

impl SceneGeneration {
    /// The first generation a fresh [`SceneLedger`] mints.
    pub const FIRST: Self = Self(1);

    /// The next generation in the monotonic sequence (failures burn
    /// numbers — a retried replacement mints fresh, never reuses).
    pub fn next(self) -> Self {
        Self(self.0 + 1)
    }

    /// The raw sequence number (diagnostics and the battery's
    /// burn-proof).
    pub fn sequence(self) -> u64 {
        self.0
    }
}

/// R4: one ledger entry's lifecycle phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerationPhase {
    /// UPLOADING: the generation's uploads and bindings are
    /// building — NOT published (the pre-publication quarantine
    /// shape: a failure here never touches the live generation).
    Uploading,
    /// LIVE: the renderer's one published scene (at most one at a
    /// time).
    Live,
    /// RETIRING: replaced by a newer LIVE generation; its resources
    /// are RETAINED until its last submission fence signaled AND
    /// every pending capture referencing it completed.
    Retiring,
}

/// One generation's ledger entry.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LedgerEntry {
    generation: SceneGeneration,
    phase: GenerationPhase,
    /// Whether the generation's LAST submission fence has signaled
    /// (the fence-owning caller's report — the frame slots' fences;
    /// a Retiring generation releases only after this).
    last_fence_signaled: bool,
    /// Pending captures still referencing the generation (the
    /// retention count — "retaining its resources while pending
    /// captures need them").
    pending_captures: u32,
}

/// R4: the publication/retirement LEDGER — the pure, CPU-verifiable
/// model of the audit's replacement contract:
///
/// - a new scene generation publishes ONLY AFTER its uploads and
///   bindings are ready (the T03 attach transaction's
///   drain-before-publish discipline, generalized from the first
///   attach to every replacement);
/// - at most ONE live generation at a time (the renderer's scene);
/// - publishing a new generation RETIRES the previous one on its
///   LAST submission fence, RETAINING its resources while pending
///   captures need them (the existing attach quarantine and
///   allocation-epoch machinery's semantics — the quarantine
///   retains a failed attach's staged resources under its ticket;
///   this ledger extends the same retention to a REPLACED live
///   generation);
/// - a FAILED upload never displaces the live generation (the
///   quarantine's catch — the failed number burns, the retry mints
///   fresh).
///
/// WIRING STATUS (current truth): the live attach path IS this
/// ledger, wired. Every `Renderer::attach_scene`/`attach_program`
/// mints a generation, publishes it only after the drain proves its
/// uploads and bindings ready, and retires the previous generation
/// on its LAST submission fence — the T03 quarantine's
/// abandon-then-retry shape on failure, and the corner pipeline
/// group's release-on-retirement on success (`renderer.rs:1048-1060`,
/// `:1131-1226`, `:1321-1406`). One boundary remains: a renderer with
/// any scene-binding pass family live (shadow, skinned,
/// shadowed-populated, reflection, post) keeps the typed
/// family-specific REPLACEMENT REFUSAL — those families bind the
/// attached mesh/material buffers and need the dynamic-count rebuild
/// to swap; construct a fresh renderer for that content today. This
/// ledger is the data contract both paths share.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneLedger {
    /// The last-minted generation (monotonic; `None` before the
    /// first).
    last_minted: Option<SceneGeneration>,
    /// The entries (uploading, live, retiring), in mint order.
    entries: Vec<LedgerEntry>,
    /// The high-water mark of simultaneously-RESIDENT generations
    /// (live + retiring) — the replacement's peak-memory shape:
    /// during a swap the retiring and the publishing generation are
    /// BOTH resident (the documented estimate multiplies this by
    /// the admitted scene's [`AdmittedScene::resident_device_bytes`]).
    peak_resident: usize,
}

impl SceneLedger {
    /// A fresh ledger (no generations minted).
    pub fn new() -> Self {
        Self::default()
    }

    /// Begins a replacement: mints the next generation in the
    /// UPLOADING phase (nothing published — the pre-publication
    /// quarantine shape). Refuses while another replacement's
    /// upload is still in flight (the attach quarantine's
    /// reconciliation contract — "a timeout is not completion"; the
    /// in-flight upload must be published or abandoned first).
    pub fn begin_replacement(&mut self) -> Result<SceneGeneration, RendererError> {
        if self
            .entries
            .iter()
            .any(|entry| entry.phase == GenerationPhase::Uploading)
        {
            return Err(RendererError::Vulkan(
                "a previous replacement's upload is still in flight (the \
                 attach quarantine's shape — publish or abandon it before \
                 beginning another)"
                    .into(),
            ));
        }
        let generation = self
            .last_minted
            .map_or(SceneGeneration::FIRST, SceneGeneration::next);
        self.last_minted = Some(generation);
        self.entries.push(LedgerEntry {
            generation,
            phase: GenerationPhase::Uploading,
            last_fence_signaled: false,
            pending_captures: 0,
        });
        Ok(generation)
    }

    /// Publishes a generation — ONLY after its uploads and bindings
    /// are ready (the caller's proof; publishing unready content is
    /// the typed refusal the T03 drain-before-publish step enforces
    /// on the live path). The previous live generation (if any)
    /// RETIRES: retained until its last submission fence signals
    /// and its pending captures complete. At most one LIVE
    /// generation exists after every publish.
    pub fn publish(
        &mut self,
        generation: SceneGeneration,
        uploads_and_bindings_ready: bool,
    ) -> Result<(), RendererError> {
        let index = self.entry_index(generation)?;
        if self.entries[index].phase != GenerationPhase::Uploading {
            return Err(RendererError::Vulkan(format!(
                "scene generation {} is not awaiting publication (its phase is \
                 {:?} — only an uploading generation publishes)",
                generation.sequence(),
                self.entries[index].phase
            )));
        }
        if !uploads_and_bindings_ready {
            return Err(RendererError::Vulkan(
                "a scene generation publishes only AFTER its uploads and \
                 bindings are ready (the drain-before-publish discipline — \
                 a timeout is not completion)"
                    .into(),
            ));
        }
        for entry in &mut self.entries {
            if entry.phase == GenerationPhase::Live {
                entry.phase = GenerationPhase::Retiring;
            }
        }
        self.entries[index].phase = GenerationPhase::Live;
        self.peak_resident = self.peak_resident.max(self.resident_generations());
        Ok(())
    }

    /// The FAILED-upload arm (the quarantine's catch): the building
    /// generation is abandoned — its number BURNS (a retry mints
    /// fresh) — and the live generation is untouched (a failed
    /// upload never displaces it). Only an UPLOADING generation can
    /// be abandoned.
    pub fn abandon_upload(&mut self, generation: SceneGeneration) -> Result<(), RendererError> {
        let index = self.entry_index(generation)?;
        if self.entries[index].phase != GenerationPhase::Uploading {
            return Err(RendererError::Vulkan(format!(
                "scene generation {} is not uploading (its phase is {:?} — \
                 only a building generation can be abandoned)",
                generation.sequence(),
                self.entries[index].phase
            )));
        }
        self.entries.remove(index);
        Ok(())
    }

    /// Reports a generation's LAST submission fence signaled (the
    /// fence-owning caller's report — the frame slots' fences; the
    /// last fence is the final slot that submitted against the
    /// generation). Idempotent; typed for an unknown generation.
    pub fn signal_last_fence(&mut self, generation: SceneGeneration) -> Result<(), RendererError> {
        let index = self.entry_index(generation)?;
        self.entries[index].last_fence_signaled = true;
        Ok(())
    }

    /// Records a pending capture referencing a generation (the
    /// retention count — a retiring generation's resources stay
    /// while captures need them). Typed for an unknown generation.
    pub fn capture_referenced(&mut self, generation: SceneGeneration) -> Result<(), RendererError> {
        let index = self.entry_index(generation)?;
        self.entries[index].pending_captures = self.entries[index]
            .pending_captures
            .checked_add(1)
            .ok_or_else(|| {
                RendererError::Vulkan(format!(
                    "scene generation {}'s pending-capture count overflowed",
                    generation.sequence()
                ))
            })?;
        Ok(())
    }

    /// Completes one pending capture referencing a generation.
    /// Typed: a completion without a matching reference refuses
    /// (the count never underflows).
    pub fn capture_completed(&mut self, generation: SceneGeneration) -> Result<(), RendererError> {
        let index = self.entry_index(generation)?;
        if self.entries[index].pending_captures == 0 {
            return Err(RendererError::Vulkan(format!(
                "scene generation {} has no pending capture to complete",
                generation.sequence()
            )));
        }
        self.entries[index].pending_captures -= 1;
        Ok(())
    }

    /// REAPS the releasable generations: every RETIRING entry whose
    /// last submission fence signaled AND whose pending captures
    /// completed leaves the ledger (its resources may release — the
    /// retirement's end). Returns the released generations, oldest
    /// first. A live or uploading generation is never reaped.
    pub fn reap(&mut self) -> Vec<SceneGeneration> {
        let mut released = Vec::new();
        let mut index = 0;
        while index < self.entries.len() {
            let entry = &self.entries[index];
            if entry.phase == GenerationPhase::Retiring
                && entry.last_fence_signaled
                && entry.pending_captures == 0
            {
                released.push(entry.generation);
                self.entries.remove(index);
            } else {
                index += 1;
            }
        }
        released
    }

    /// The LIVE generation (at most one — the renderer's scene).
    pub fn live(&self) -> Option<SceneGeneration> {
        self.entries
            .iter()
            .find(|entry| entry.phase == GenerationPhase::Live)
            .map(|entry| entry.generation)
    }

    /// The RESIDENT generation count (live + retiring) — the
    /// replacement's instantaneous memory shape.
    pub fn resident_generations(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.phase,
                    GenerationPhase::Live | GenerationPhase::Retiring
                )
            })
            .count()
    }

    /// The high-water mark of resident generations across the
    /// ledger's life — the replacement's PEAK-memory shape (the
    /// documented estimate's multiplier).
    pub fn peak_resident_generations(&self) -> usize {
        self.peak_resident
    }

    /// A generation's retention facts (its fence state and pending
    /// capture count), or `None` for an unknown generation.
    pub fn retention(&self, generation: SceneGeneration) -> Option<(bool, u32)> {
        self.entries
            .iter()
            .find(|entry| entry.generation == generation)
            .map(|entry| (entry.last_fence_signaled, entry.pending_captures))
    }

    fn entry_index(&self, generation: SceneGeneration) -> Result<usize, RendererError> {
        self.entries
            .iter()
            .position(|entry| entry.generation == generation)
            .ok_or_else(|| {
                RendererError::Vulkan(format!(
                    "scene generation {} is not in the ledger",
                    generation.sequence()
                ))
            })
    }
}

/// The proof an attached scene exists (P4 §3.2): returned by
/// [`crate::Renderer::attach_scene`] and carried by the renderer
/// while that generation is live. At most ONE live generation
/// exists at a time. A later attach on the attach-only shape is a
/// replacement: the old generation retires on its last submission
/// fence. Once any scene-binding pass family (shadow, skinned,
/// shadowed-populated, reflection, post) is live, replacement keeps
/// the typed family-specific refusal — those families bind the
/// attached mesh/material buffers, so a fresh renderer is the
/// supported path for that content today.
///
/// Plain `Copy` data, not an index: the handle carries the facts
/// callers need to author against the attachment — the material
/// table's count (the population material-index validation bound;
/// the corner's value is 3) — so a population can be validated
/// before it is ever submitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneHandle {
    /// The attached table's material count: every
    /// [`crate::renderer::ProxyPopulation`] material index must be
    /// strictly below it (the submission's typed refusal).
    pub material_count: u32,
}

// ═══════════════════ the §3.1 unlit-material kind ═══════════════════
// (IDEA-BOARD §3.1 — the E8 resident upload-once route's contract
// half: the unlit vertex-colored static range the R4/G4 contract
// could not express before this lane. The admission lives HERE,
// beside every other kind's; the device half — the upload-once
// device-local buffer retained through swapchain/pipeline
// replacement — is [`crate::Renderer::attach_region_statics`].)

/// IDEA-BOARD §3.1: the scene contract's UNLIT-MATERIAL KIND — an
/// immutable, per-vertex-colored static range drawn through the
/// REGION pipeline (the unlit route the dynamic world layer rides:
/// the same [`crate::scene::SceneVertex`] form, the same shader,
/// depth attachment, and camera push-constant). Before this kind
/// the contract admitted lit textured Blinn-Phong [`LitVertex`]
/// meshes ONLY, so unlit vertex-colored content — the encounter's
/// courtyard statics, the M2 reference room — was not expressible
/// in the admitted form and rode the per-frame world-layer copy
/// instead (the E8 lane's flag: 13,104 bytes per presented frame at
/// the encounter's authored scale; the room's 144 statics, 3,456
/// bytes, on the same route).
///
/// ADMISSION ([`Self::admit`]), the same capture-refusal discipline
/// every other kind carries — device-free, WHOLE, a refusal builds
/// nothing: the range non-empty (an empty range is the UNATTACHED
/// case — author no attach, not an empty one; the [`IndexStream`]
/// precedent), every vertex's position AND color FINITE (the R5
/// domain: the region vertex shader does view-projection arithmetic
/// on the position, and the color writes the framebuffer), the
/// count inside the u32 draw domain (the checked narrowing the mesh
/// path shares), and the count TRIANGLE-ALIGNED — a multiple of
/// [`VERTICES_PER_TRIANGLE`], the whole-range form of CA-15: the
/// retained range draws as ONE nonindexed triangle-list draw, so a
/// ragged tail would assemble an incomplete trailing primitive.
///
/// The two landed consumers (the second-consumer rule — no
/// speculative generality beyond them): the E8 encounter comparator
/// (`engine_slice::encounter_demo::StaticArchitecture::region_statics`
/// — the courtyard boxes, rotated cover, and floor markings as one
/// range) and the M2 editor room
/// (`engine_slice::app::viewport::room_statics` — the four
/// layout-order boxes). Both attach through
/// [`crate::Renderer::attach_region_statics`] and drop out of the
/// per-frame batch entirely.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionStatics {
    /// The triangle-list vertices (three per primitive, the region
    /// pipeline's 24-byte input — see [`crate::scene::SceneVertex`]),
    /// in draw order.
    pub vertices: Vec<crate::scene::SceneVertex>,
}

impl RegionStatics {
    /// The authored vertices, in draw order.
    pub fn vertices(&self) -> &[crate::scene::SceneVertex] {
        &self.vertices
    }

    /// Admits the range WHOLE, device-free — the typed constructor
    /// that performs every structural contract the resident route
    /// relies on (see the type's doc), returning the retained
    /// [`AdmittedRegionStatics`]. A refusal builds nothing.
    pub fn admit(&self) -> Result<AdmittedRegionStatics, RendererError> {
        if self.vertices.is_empty() {
            return Err(RendererError::Vulkan(
                "the region statics range is empty (an empty range is the \
                 unattached case — author no attach, not an empty one)"
                    .into(),
            ));
        }
        for (index, vertex) in self.vertices.iter().enumerate() {
            let finite = vertex
                .pos
                .iter()
                .chain(vertex.col.iter())
                .all(|value| value.is_finite());
            if !finite {
                return Err(RendererError::Vulkan(format!(
                    "region statics vertex {index} carries a nonfinite \
                     component (position {:?}, color {:?} — the region \
                     shader's view-projection arithmetic and the framebuffer \
                     write degenerate silently on nonfinite input)",
                    vertex.pos, vertex.col
                )));
            }
        }
        // The checked narrowing the mesh path shares: the draw
        // addresses vertices by u32.
        let vertex_count = narrow_vertex_count(self.vertices.len())?;
        // CA-15's whole-range form: the retained range draws as ONE
        // nonindexed triangle-list draw, so the COUNT itself must sit
        // on a primitive boundary — a ragged tail assembles an
        // incomplete trailing primitive exactly the way a misaligned
        // draw-table boundary does.
        if !triangle_list_boundary(vertex_count) {
            return Err(RendererError::Vulkan(format!(
                "the region statics range carries {vertex_count} vertices — \
                 not a multiple of {VERTICES_PER_TRIANGLE} (the range draws \
                 as one triangle-list draw; a ragged tail would assemble an \
                 incomplete trailing triangle)"
            )));
        }
        Ok(AdmittedRegionStatics {
            vertex_count,
            vertices: self.vertices.clone(),
        })
    }
}

/// The ADMITTED unlit static range — the immutable, validated form
/// [`crate::Renderer::attach_region_statics`] uploads once. Produced
/// ONLY by [`RegionStatics::admit`]; every structural contract is
/// checked at that boundary and nothing downstream re-derives it.
#[derive(Debug, Clone, PartialEq)]
pub struct AdmittedRegionStatics {
    vertices: Vec<crate::scene::SceneVertex>,
    vertex_count: u32,
}

impl AdmittedRegionStatics {
    /// The admitted vertices, in draw order (the upload's source).
    pub fn vertices(&self) -> &[crate::scene::SceneVertex] {
        &self.vertices
    }

    /// The whole-range vertex count (the resident draw's
    /// `vertexCount` — validated triangle-aligned at admission).
    pub fn vertex_count(&self) -> u32 {
        self.vertex_count
    }

    /// The range's byte length (the ONE-TIME upload's demand — the
    /// bytes that leave the per-frame world-layer copy entirely).
    pub fn byte_len(&self) -> u64 {
        u64::from(self.vertex_count) * size_of::<crate::scene::SceneVertex>() as u64
    }
}

/// The proof an unlit static range is live (§3.1): returned by
/// [`crate::Renderer::attach_region_statics`] — the range is
/// device-local, uploaded ONCE at attach, retained through swapchain
/// and pipeline replacement, and evicted only through a later
/// attach's replacement (the in-flight frames drained first) or the
/// renderer's teardown. Plain `Copy` data in the [`SceneHandle`]
/// precedent: the facts the consumers' submission accounting reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionStaticsHandle {
    /// The resident range's vertex count (the draw's `vertexCount`;
    /// the frame-builder accounting's static term).
    pub vertex_count: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The validation fixtures' valid baseline: a synthetic
    /// three-material description in the corner's own authoring
    /// SHAPE (a ground quad + one mass per remaining material),
    /// built through the same public builder every consumer's
    /// description uses (`lit_mesh::mesh_from_boxes`). The
    /// corner's CONTENT moved to engine-slice at S6
    /// (`corner_scene`, carrying the drift gate that pins it to
    /// the `lit_scene` reference tables); this renderer-local
    /// fixture keeps the ADMISSION contract's tests device-free
    /// and content-independent — what each refusal below mutates
    /// is the table's STRUCTURE, never which scene built it.
    fn valid_scene() -> SceneDescription {
        let boxes = [
            crate::lit_scene::SceneBox {
                min: [6.0, 0.0, 6.0],
                max: [24.0, 18.0, 24.0],
                material: 1,
            },
            crate::lit_scene::SceneBox {
                min: [-24.0, 0.0, -24.0],
                max: [-6.0, 9.0, -6.0],
                material: 2,
            },
        ];
        let (vertices, draws) =
            crate::lit_mesh::mesh_from_boxes(&boxes, 24.0, 0.0, PASS_FAMILY_MATERIAL_COUNT);
        let (min, max) = crate::shadows::scene_bounds(&boxes);
        SceneDescription {
            mesh: SceneMesh {
                vertices,
                draws: draws.clone(),
            },
            materials: crate::lit_scene::materials().to_vec(),
            textures: crate::proc_texture::ProcTextureSet {
                textures: (0..crate::proc_texture::TEXTURE_COUNT)
                    .map(crate::proc_texture::procedural_texture)
                    .collect(),
            },
            bounds: SceneBounds { min, max },
            ground: GroundRoles {
                receiver: draws[0].clone(),
                receiver_plane_y: 0.0,
                reflected: [draws[1].clone(), draws[2].clone()],
            },
        }
    }

    /// The valid baseline passes: the synthetic description is
    /// coherent (the attach path accepts exactly this shape).
    #[test]
    fn the_valid_baseline_description_validates() {
        valid_scene()
            .validate()
            .expect("the baseline content is valid");
    }

    /// The pass-family count boundary: a table whose length is not
    /// the compiled family shape is refused AT ATTACH (fail-visible
    /// before any resource is built — the shadowed/skinned/reflection
    /// sets' fixed arrays would otherwise be the failure point, or
    /// worse, a silent truncation).
    #[test]
    fn a_table_outside_the_pass_family_shape_is_refused() {
        let mut scene = valid_scene();
        // Four materials: one MORE than the families are built for.
        scene.materials.push(scene.materials[0]);
        scene.mesh.draws.push(scene.mesh.draws[2].clone());
        let error = scene.validate().expect_err("four materials must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("the pass families' descriptor sets are built for 3"),
            "the refusal names the compiled shape: {text}"
        );
        // Two materials: one FEWER refuses the same way (the check is
        // equality, not an upper bound).
        let mut scene = valid_scene();
        scene.materials.pop();
        scene.mesh.draws.pop();
        assert!(scene.validate().is_err(), "two materials must refuse");
        // The empty table has its own refusal.
        let mut scene = valid_scene();
        scene.materials.clear();
        scene.mesh.draws.clear();
        let error = scene.validate().expect_err("an empty table must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert_eq!(text, "the scene material table is empty");
    }

    /// The mesh's range contract: one range per material, starting
    /// at 0, contiguous, covering the buffer — the shadow depth
    /// pass draws `[0, last.end)` as the whole scene, so a gap or a
    /// short tail would silently drop geometry from the shadow map.
    #[test]
    fn mesh_range_contract_violations_are_refused() {
        // A range-count mismatch.
        let mut scene = valid_scene();
        scene.mesh.draws.push(scene.mesh.draws[2].clone());
        let error = scene.validate().expect_err("a spare range must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("one range per material"),
            "the refusal names the per-material contract: {text}"
        );
        // A gap between ranges.
        let mut scene = valid_scene();
        let end = scene.mesh.draws[0].end;
        scene.mesh.draws[1].start = end + 6;
        let error = scene.validate().expect_err("a gap must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("contiguous"),
            "the refusal names contiguity: {text}"
        );
        // A tail that does not reach the buffer's end.
        let mut scene = valid_scene();
        scene.mesh.vertices.push(scene.mesh.vertices[0]);
        let error = scene.validate().expect_err("a short tail must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("cover the whole buffer"),
            "the refusal names coverage: {text}"
        );
        // A first range that does not start at 0.
        let mut scene = valid_scene();
        scene.mesh.draws[0].start = 3;
        assert!(scene.validate().is_err(), "a nonzero start must refuse");
        // An empty mesh.
        let mut scene = valid_scene();
        scene.mesh.vertices.clear();
        let error = scene.validate().expect_err("an empty mesh must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert_eq!(text, "the scene mesh is empty");
    }

    /// The albedo set's contract: a material's texture index must
    /// select a supplied texture, and every texture must carry the
    /// generator's byte length (the upload reads TEXTURE_SIZE²
    /// RGBA8 with no runtime shape check).
    #[test]
    fn albedo_set_contract_violations_are_refused() {
        let mut scene = valid_scene();
        scene.materials[1].texture = 9;
        let error = scene
            .validate()
            .expect_err("an out-of-set index must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("falls outside the attached set"),
            "the refusal names the set boundary: {text}"
        );
        let mut scene = valid_scene();
        scene.textures.textures[2] = Vec::new();
        let error = scene
            .validate()
            .expect_err("a malformed texture must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("the procedural albedo contract"),
            "the refusal names the byte contract: {text}"
        );
    }

    /// The bounds and wet-role contracts: a degenerate (or NaN)
    /// AABB refuses; a receiver or reflected range outside the mesh
    /// refuses; an empty receiver refuses (it would silently
    /// disable the wet re-draw).
    #[test]
    fn bounds_and_ground_role_violations_are_refused() {
        let mut scene = valid_scene();
        scene.bounds.min[1] = scene.bounds.max[1] + 1.0;
        let error = scene.validate().expect_err("an inverted AABB must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("degenerate on axis 1"),
            "the refusal names the axis: {text}"
        );
        let mut scene = valid_scene();
        scene.bounds.min[0] = f32::NAN;
        assert!(scene.validate().is_err(), "a NaN bound must refuse");
        let mut scene = valid_scene();
        scene.ground.receiver.end = u32::MAX;
        let error = scene
            .validate()
            .expect_err("an out-of-mesh receiver must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("receiver range") && text.contains("falls outside the mesh"),
            "the refusal names the receiver and the mesh: {text}"
        );
        let mut scene = valid_scene();
        scene.ground.receiver.start = scene.ground.receiver.end;
        let error = scene.validate().expect_err("an empty receiver must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("receiver range") && text.contains("is empty"),
            "the refusal names the empty receiver: {text}"
        );
        // An EMPTY reflected range is legal (a no-op draw — the mirror
        // reflects fewer masses); only out-of-mesh ranges refuse.
        let mut scene = valid_scene();
        scene.ground.reflected[1] = 0..0;
        scene
            .validate()
            .expect("an empty reflected range is a legal no-op");
        let mut scene = valid_scene();
        scene.ground.reflected[0].end = u32::MAX;
        assert!(
            scene.validate().is_err(),
            "an out-of-mesh reflected range must refuse"
        );
    }

    /// THE R01 WITNESS (the re-audit's confirmed pass-today shape,
    /// verified RED at the lane's base `600bff2`: the table
    /// [[0,5],[5,3],[3,N]] over the fixture's own vertex count
    /// passed validate — contiguity compares end to the NEXT
    /// start, so it holds on both sides of an inverted range, and
    /// the coverage check only reads the LAST end). The lit pass's
    /// draw loop would then compute `3 - 5` as a u32 vertex count:
    /// a debug panic, a four-billion-vertex release draw. The
    /// non-inversion admission refuses it.
    // The witness IS the inverted range the clippy lint exists to
    // catch in production code — here it is the INPUT the refusal
    // is proven on, so the lint is allowed for the literal alone.
    #[allow(clippy::reversed_empty_ranges)]
    #[test]
    fn inverted_draw_ranges_are_refused() {
        let mut scene = valid_scene();
        let vertex_count = scene.mesh.vertices.len() as u32;
        scene.mesh.draws[0] = 0..5;
        scene.mesh.draws[1] = 5..3;
        scene.mesh.draws[2] = 3..vertex_count;
        let error = scene.validate().expect_err("an inverted range must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("draw range 1") && text.contains("inverted"),
            "the refusal names the inverted range: {text}"
        );
        // The same inversion in the LAST range: the tail's start
        // exceeds its end while every legacy check still holds —
        // contiguity at the shared boundary (draws[1]'s end ==
        // the tail's fabricated start), coverage at the end value
        // itself (the vertex count).
        let mut scene = valid_scene();
        let vertex_count = scene.mesh.vertices.len() as u32;
        scene.mesh.draws[1] = scene.mesh.draws[0].end..vertex_count + 1;
        scene.mesh.draws[2] = vertex_count + 1..vertex_count;
        let error = scene.validate().expect_err("the inverted tail must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("draw range 2") && text.contains("inverted"),
            "the refusal names the inverted tail: {text}"
        );
    }

    /// THE EMPTY-RANGE POLICY PIN (the R01 policy decision,
    /// investigated and documented): admission requires
    /// start ≤ end, NOT start < end — an empty material draw is
    /// legal. The builder itself emits one
    /// (`mesh_from_boxes` over a table that leaves a material
    /// unpopulated emits `[n, n)` for it), and the downstream
    /// consumption is safe with NO guard: a vertexCount-0
    /// `cmd_draw` is a Vulkan no-op, and the depth pass's
    /// whole-mesh draw reads only the last range's end. This
    /// description — the baseline's masses minus material 1's — is
    /// the builder-faithful shape, empty middle range and empty
    /// reflected role both, and it admits.
    #[test]
    fn an_empty_material_draw_is_legal() {
        // A table with material-2 boxes ONLY: material 1's range
        // comes out empty from the real builder.
        let boxes = [crate::lit_scene::SceneBox {
            min: [6.0, 0.0, -40.0],
            max: [40.0, 9.0, -6.0],
            material: 2,
        }];
        let (vertices, draws) =
            crate::lit_mesh::mesh_from_boxes(&boxes, 40.0, 0.0, PASS_FAMILY_MATERIAL_COUNT);
        assert_eq!(
            draws[1],
            draws[0].end..draws[0].end,
            "the builder emits the empty range for the unpopulated material"
        );
        let mut scene = valid_scene();
        scene.mesh = SceneMesh {
            vertices,
            draws: draws.clone(),
        };
        scene.ground = GroundRoles {
            receiver: draws[0].clone(),
            receiver_plane_y: 0.0,
            // The empty reflected role: the mirror reflects the
            // material-1 mass that no longer exists — the
            // documented legal no-op.
            reflected: [draws[1].clone(), draws[2].clone()],
        };
        scene
            .validate()
            .expect("an empty material draw is a legal no-op draw");
    }

    /// THE R02 WITNESSES (the re-audit's confirmed pass-today
    /// shapes, verified RED at the lane's base `600bff2`:
    /// `partial_cmp` ORDERS infinities, so all of these passed
    /// min ≤ max — [-inf, 0] and [-inf, +inf] compare `Less`,
    /// [inf, inf] compares `Equal`). The bounds' consumer does
    /// arithmetic, not comparisons — the cascade constructor's
    /// 8-corner walk over ±inf endpoints yields infinite spans
    /// (scale `2/span` = 0) and NaN centers, and `try_cascade_for`
    /// REFUSES such bounds — so the admission domain is
    /// finite-only.
    #[test]
    fn nonfinite_scene_bounds_are_refused() {
        // [-inf, 0] on axis 0.
        let mut scene = valid_scene();
        scene.bounds.min[0] = f32::NEG_INFINITY;
        scene.bounds.max[0] = 0.0;
        let error = scene.validate().expect_err("[-inf, 0] bounds must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("not finite on axis 0"),
            "the refusal names the axis and the domain: {text}"
        );
        // [0, +inf] on axis 0.
        let mut scene = valid_scene();
        scene.bounds.min[0] = 0.0;
        scene.bounds.max[0] = f32::INFINITY;
        let error = scene.validate().expect_err("[0, +inf] bounds must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("not finite on axis 0"),
            "the refusal names the axis and the domain: {text}"
        );
        // [-inf, +inf] on axis 0.
        let mut scene = valid_scene();
        scene.bounds.min[0] = f32::NEG_INFINITY;
        scene.bounds.max[0] = f32::INFINITY;
        let error = scene
            .validate()
            .expect_err("[-inf, +inf] bounds must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("not finite on axis 0"),
            "the refusal names the axis and the domain: {text}"
        );
        // [inf, inf] — the Equal shape that ALSO ordered before
        // the finite check (partial_cmp returns Some(Equal)).
        let mut scene = valid_scene();
        scene.bounds.min[1] = f32::INFINITY;
        scene.bounds.max[1] = f32::INFINITY;
        let error = scene.validate().expect_err("[inf, inf] bounds must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("not finite on axis 1"),
            "the refusal names the axis and the domain: {text}"
        );
    }

    /// The R02 finite domain on the reflection's own authored
    /// float (verified RED at the lane's base: a NaN mirror plane
    /// passed validate): the wet camera mirrors across the plane
    /// (`2 · plane_y − eye` in `planar.rs`), so a nonfinite plane
    /// propagates into the mirrored view-projection instead of
    /// refusing.
    #[test]
    fn a_nonfinite_mirror_plane_is_refused() {
        for plane in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut scene = valid_scene();
            scene.ground.receiver_plane_y = plane;
            let error = scene
                .validate()
                .expect_err("a nonfinite mirror plane must refuse");
            let RendererError::Vulkan(text) = &error else {
                panic!("the refusal is a Vulkan error: {error:?}");
            };
            assert!(
                text.contains("mirror-plane height"),
                "the refusal names the plane: {text}"
            );
        }
    }

    /// THE CA-15 WITNESS (F15 — the triangle-list boundary split,
    /// verified against the pre-fix admission at the lane's base):
    /// a table CONTIGUOUS, COVERING, and NON-INVERTED — passing
    /// every legacy check — whose boundary falls INSIDE a triangle.
    /// The baseline's ground quad is [0, 6); a boundary at 5 splits
    /// its second triangle (verts 3, 4, 5): the depth pass's
    /// whole-buffer draw assembles triangles at absolute indices
    /// 0, 3, 6, … while material 0's lit draw assembles at 0, 3 and
    /// material 1's starts at 5 — different primitive sets from the
    /// same vertices (the shadow map covers triangles the lit pass
    /// never draws, and vice versa). The triangle-aligned admission
    /// refuses it, next to the VALID three-vertex boundary that
    /// admits (the split sits one vertex from a legal boundary).
    #[test]
    fn misaligned_draw_boundaries_are_refused() {
        // A boundary inside the ground quad's second triangle.
        let mut scene = valid_scene();
        scene.mesh.draws[0] = 0..5;
        scene.mesh.draws[1] = 5..scene.mesh.draws[1].end;
        let error = scene
            .validate()
            .expect_err("a mid-triangle draw boundary must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("draw range 1") && text.contains("inside a triangle"),
            "the refusal names the range and the split: {text}"
        );
        // The same split one material later (a boundary inside a
        // box's wall quad): [0, 6), [6, 37), [37, 66).
        let mut scene = valid_scene();
        let end = scene.mesh.draws[1].end;
        scene.mesh.draws[1] = scene.mesh.draws[1].start..end + 1;
        scene.mesh.draws[2] = end + 1..scene.mesh.draws[2].end;
        let error = scene
            .validate()
            .expect_err("a mid-mesh misaligned boundary must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("draw range 2") && text.contains("inside a triangle"),
            "the refusal names the range and the split: {text}"
        );
        // THE TAIL: a vertex count that is not a multiple of 3 —
        // contiguous and covering (the last range ends exactly at
        // the buffer) but the whole-mesh draw would assemble a
        // primitive set the per-range draws cannot.
        let mut scene = valid_scene();
        scene.mesh.vertices.push(scene.mesh.vertices[0]);
        let last = scene.mesh.draws.last_mut().expect("three ranges");
        last.end += 1;
        let error = scene
            .validate()
            .expect_err("a misaligned vertex count must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("not a multiple of 3"),
            "the refusal names the tail split: {text}"
        );
        // The VALID three-vertex boundary one vertex away admits —
        // the baseline itself (the ink gates' scenes: the corner and
        // garage tables are exactly this shape, so their captures
        // are unchanged by the admission).
        valid_scene()
            .validate()
            .expect("the aligned baseline still admits");
    }

    /// CA-15 on the WET ROLES: a receiver or reflected range that
    /// starts inside a triangle (the re-draw would rasterize
    /// primitives no pass authored) or carries a length that is not
    /// a multiple of 3 (an incomplete trailing primitive) refuses —
    /// and an EMPTY reflected range must still sit ON a boundary
    /// (the uniform role policy: a role range is a position in the
    /// mesh's primitive structure).
    #[test]
    fn misaligned_wet_role_boundaries_are_refused() {
        // A receiver starting inside the ground quad's first
        // triangle: [1, 7) — start misaligned, length aligned.
        let mut scene = valid_scene();
        scene.ground.receiver = 1..7;
        let error = scene
            .validate()
            .expect_err("a misaligned receiver start must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("receiver range") && text.contains("inside a triangle"),
            "the refusal names the receiver split: {text}"
        );
        // A receiver whose LENGTH splits a triangle: [0, 5) — start
        // aligned, length misaligned.
        let mut scene = valid_scene();
        scene.ground.receiver = 0..5;
        let error = scene
            .validate()
            .expect_err("a misaligned receiver length must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("receiver range")
                && text.contains("not a multiple of 3")
                && text.contains("incomplete trailing triangle"),
            "the refusal names the incomplete primitive: {text}"
        );
        // A reflected range with both splits: [7, 12).
        let mut scene = valid_scene();
        scene.ground.reflected[0] = 7..12;
        let error = scene
            .validate()
            .expect_err("a misaligned reflected range must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("reflected range 0") && text.contains("inside a triangle"),
            "the refusal names the reflected split: {text}"
        );
        // A reflected range whose length splits a triangle: [6, 11).
        let mut scene = valid_scene();
        scene.ground.reflected[0] = 6..11;
        let error = scene
            .validate()
            .expect_err("a misaligned reflected length must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("reflected range 0") && text.contains("not a multiple of 3"),
            "the refusal names the reflected length: {text}"
        );
        // An EMPTY reflected range at a misaligned position refuses
        // under the uniform policy (it draws nothing, but the author
        // is pointing inside a primitive — fail-visible, never a
        // silent oddity).
        let mut scene = valid_scene();
        scene.ground.reflected[1] = 4..4;
        let error = scene
            .validate()
            .expect_err("an empty-but-misaligned reflected range must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("reflected range 1") && text.contains("inside a triangle"),
            "the refusal names the empty-but-misaligned range: {text}"
        );
        // The VALID shapes next to every split above admit: the
        // baseline's roles (the builder's own boundaries).
        valid_scene()
            .validate()
            .expect("the aligned roles still admit");
    }

    /// CA-14 + CA-15's valid-case pin (the ink-gate coherence): the
    /// shared builder's output is triangle-aligned at EVERY
    /// boundary (each quad is exactly six vertices — two complete
    /// triangles), and the typed admission reproduces the raw
    /// table's facts. Every live scene (the corner, the garage, the
    /// fixtures) builds through this builder, so the alignment
    /// admission changes none of them — the rig's capture gates
    /// (the ink gates) keep their exact color/depth agreement.
    #[test]
    fn the_builder_output_is_triangle_aligned_and_the_admission_reproduces_it() {
        let scene = valid_scene();
        let table = scene
            .mesh
            .admit_draws(PASS_FAMILY_MATERIAL_COUNT)
            .expect("the builder's table admits");
        // Every boundary (each start, each end) is a multiple of 3.
        for range in table.ranges() {
            assert!(
                triangle_list_boundary(range.start),
                "start {} is a primitive boundary",
                range.start
            );
            assert!(
                triangle_list_boundary(range.end),
                "end {} is a primitive boundary",
                range.end
            );
            assert!(triangle_list_boundary(range.end - range.start));
        }
        // The typed table reproduces the raw table's facts.
        assert_eq!(table.ranges(), scene.mesh.draws.as_slice());
        assert_eq!(
            table.whole_mesh_vertex_count(),
            scene.mesh.vertices.len() as u32
        );
        // The builder's own quads: six vertices each, so every
        // material's range is a multiple of 6 (two triangles per
        // quad — the alignment is structural, not incidental).
        for range in table.ranges() {
            assert_eq!(
                (range.end - range.start) % 6,
                0,
                "the box-authored range [{}, {}) is quad-multiples",
                range.start,
                range.end
            );
        }
    }

    /// CA-14 (Q06): the typed texture extent pins the procedural
    /// contract — the extent's facts are the generator's own
    /// constants (single-sourced), the byte length is the exact
    /// match bound, and the admission's texture check reads the
    /// typed shape (the refusal names the extent, not a magic
    /// byte count).
    #[test]
    fn the_typed_texture_extent_pins_the_procedural_contract() {
        let extent = TextureExtent::PROC_ALBEDO;
        assert_eq!(extent.width, crate::proc_texture::TEXTURE_SIZE);
        assert_eq!(extent.height, crate::proc_texture::TEXTURE_SIZE);
        assert_eq!(extent.bytes_per_texel, 4);
        assert_eq!(
            extent.byte_len(),
            u64::from(crate::proc_texture::TEXTURE_SIZE * crate::proc_texture::TEXTURE_SIZE * 4)
        );
        assert_eq!(extent.byte_len(), 262_144, "256×256×4");
        // The generator's own output matches the typed extent (the
        // single-sourcing pin: generator, admission, and upload read
        // one shape).
        assert!(extent.matches(&crate::proc_texture::procedural_texture(0)));
        assert!(!extent.matches(&[]));
        assert!(!extent.matches(&vec![0_u8; 262_143]));
        assert!(!extent.matches(&vec![0_u8; 262_145]));
        // An absurd authored extent saturates instead of wrapping —
        // and therefore never matches a real byte slice.
        let absurd = TextureExtent {
            width: u32::MAX,
            height: u32::MAX,
            bytes_per_texel: u32::MAX,
        };
        assert_eq!(absurd.byte_len(), u64::MAX);
        assert!(!absurd.matches(&vec![0_u8; 1_000]));
        // The description's accessor hands the same typed shape to
        // the upload path.
        assert_eq!(valid_scene().albedo_extent(), TextureExtent::PROC_ALBEDO);
    }

    /// THE R5 WITNESS (rendering audit §R5, first half — verified
    /// against this lane's base `060931a`): the PUBLIC draw-table
    /// constructor over an EMPTY draw vector with material count
    /// ZERO passes the length equality (`0 == 0`) and then indexes
    /// `draws[0]` directly — a PANIC. The scene-level path refuses
    /// the empty material table first, but the constructor is
    /// re-exported at the crate root (`engine_renderer::SceneMesh`),
    /// so a linked caller hits the panic without ever building a
    /// description. The typed admission must DEFINE the empty table
    /// — refused fail-visibly, never indexed.
    #[test]
    fn an_empty_draw_table_refuses_rather_than_panicking() {
        let mesh = SceneMesh {
            vertices: Vec::new(),
            draws: Vec::new(),
        };
        let error = mesh
            .admit_draws(0)
            .expect_err("the empty draw table must refuse (material count 0)");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("draw table is empty"),
            "the refusal names the empty table: {text}"
        );
        // The same refusal covers a nonzero material count paired
        // with the empty table through the length-equality arm
        // (already typed before R5 — the pin beside the fix).
        let error = mesh
            .admit_draws(3)
            .expect_err("zero ranges over three materials must refuse");
        let RendererError::Vulkan(count_text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            count_text.contains("one range per material"),
            "the count mismatch keeps its own refusal: {count_text}"
        );
    }

    /// THE R5 WITNESS (rendering audit §R5, second half — verified
    /// RED at this lane's base `060931a`): the material table's
    /// CONTENT is unvalidated. A legal-looking authored shininess of
    /// 12 — and the degenerate 0 — both PASS `validate` today, yet
    /// the specular shader raises the half-dot by repeated squaring
    /// `trailing_zeros(exponent)` times, which equals the exponent
    /// ONLY for positive powers of two (an authored 12 silently
    /// becomes a FOURTH power: 0.25 where the mathematics of x¹²
    /// gives 0.015625). Nonfinite specular colors reach the lit
    /// shader's arithmetic the same way. The admission must refuse
    /// both shapes once, at attach.
    #[test]
    fn malformed_material_content_is_refused() {
        // An authored 12: legal-looking, silently wrong on the GPU.
        let mut scene = valid_scene();
        scene.materials[1].shininess = 12;
        let error = scene
            .validate()
            .expect_err("a non-power-of-two shininess must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("shininess 12") && text.contains("power of two"),
            "the refusal names the exponent and the contract: {text}"
        );
        // The degenerate zero exponent (x⁰ = 1 mathematically; the
        // shader's trailing-zero squarings compute x^(2³²)).
        let mut scene = valid_scene();
        scene.materials[2].shininess = 0;
        let error = scene.validate().expect_err("a zero shininess must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("shininess 0"),
            "the refusal names the zero exponent: {text}"
        );
        // A nonfinite specular color.
        let mut scene = valid_scene();
        scene.materials[0].specular[1] = f32::NAN;
        let error = scene
            .validate()
            .expect_err("a NaN specular color must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("material 0") && text.contains("not finite"),
            "the refusal names the material and the domain: {text}"
        );
        let mut scene = valid_scene();
        scene.materials[2].specular[2] = f32::INFINITY;
        assert!(
            scene.validate().is_err(),
            "an infinite specular color must refuse"
        );
    }

    /// THE R5 WITNESS (rendering audit §R5's geometry half —
    /// verified RED at this lane's base `060931a`): nonfinite
    /// vertex components (position, normal, UV) PASS `validate`
    /// today and reach the shaders' arithmetic silently — a NaN
    /// position rasterizes nothing the passes can predict, and the
    /// lit equation propagates the NaN into every downstream
    /// comparison. The finite-only domain the bounds and mirror
    /// plane already carry extends to the mesh's own floats,
    /// checked ONCE at admission.
    #[test]
    fn nonfinite_vertex_components_are_refused() {
        for (axis, value) in [(0, f32::NAN), (1, f32::INFINITY), (2, f32::NEG_INFINITY)] {
            let mut scene = valid_scene();
            scene.mesh.vertices[7].pos[axis] = value;
            let error = scene
                .validate()
                .expect_err("a nonfinite position must refuse");
            let RendererError::Vulkan(text) = &error else {
                panic!("the refusal is a Vulkan error: {error:?}");
            };
            assert!(
                text.contains("vertex 7") && text.contains("nonfinite"),
                "the refusal names the vertex and the domain: {text}"
            );
        }
        let mut scene = valid_scene();
        scene.mesh.vertices[3].normal[0] = f32::NAN;
        let error = scene.validate().expect_err("a NaN normal must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("vertex 3") && text.contains("normal"),
            "the refusal names the normal: {text}"
        );
        let mut scene = valid_scene();
        scene.mesh.vertices[11].uv[1] = f32::INFINITY;
        assert!(scene.validate().is_err(), "an infinite UV must refuse");
    }

    /// R5: the vertex count's CHECKED NARROWING BOUNDARY, tested
    /// without allocating a giant mesh — the pure conversion is the
    /// boundary. A mesh of more than `u32::MAX` vertices is outside
    /// the u32 vertex-index domain every draw table and pass
    /// addresses; the pre-R5 `as u32` cast WRAPPED such a length
    /// (a 2³²-vertex mesh read as zero), so the coverage and
    /// alignment checks compared against a count the buffer does
    /// not carry. The boundary itself refuses; the last
    /// representable count admits.
    #[test]
    fn the_vertex_count_narrowing_boundary_refuses_beyond_u32() {
        // The last representable count narrows exactly.
        assert_eq!(
            narrow_vertex_count(u32::MAX as usize).expect("u32::MAX is representable"),
            u32::MAX
        );
        // One past the boundary — and wider lengths — refuse with
        // the typed narrowing error (never a wrap).
        for len in [u32::MAX as usize + 1, (u32::MAX as usize) * 2, usize::MAX] {
            let error = narrow_vertex_count(len).expect_err("a length beyond u32::MAX must refuse");
            let RendererError::Vulkan(text) = &error else {
                panic!("the refusal is a Vulkan error: {error:?}");
            };
            assert!(
                text.contains("beyond the u32 vertex-index domain"),
                "the refusal names the domain: {text}"
            );
        }
    }

    // ═════════════ the R4 generalized-tier battery ═════════════
    // (the audit's acceptance, CPU-verifiable form: one DRY scene,
    // one FIVE-MATERIAL scene with rectangular textures and a
    // strict subset reflected, the bridge's lossless distillation,
    // the storage-estimate exactness, and the generation ledger's
    // publication/retirement contract.)

    /// R4: the agreement check's LEGAL strict-subset case — a
    /// NON-EMPTY reflected range that is a PROPER subrange of its
    /// material's draw range admits (the mirror may reflect part of
    /// a mass; only ranges drawn from ANOTHER material's geometry
    /// refuse). Both cuts stay triangle-aligned.
    #[test]
    fn a_strict_subrange_of_the_referenced_material_is_legal() {
        let mut scene = valid_scene();
        let material_one = scene.ground.reflected[0].clone();
        // A strict interior subrange of material 1's range: quad
        // boundaries (multiples of 6) stay aligned, the range is
        // non-empty and inside [start, end).
        scene.ground.reflected[0] = material_one.start + 6..material_one.end - 6;
        scene
            .validate()
            .expect("a strict subrange of the referenced material admits");
        // A range SPANNING two materials' geometry refuses: it
        // crosses material 1's end into material 2's, so no single
        // material's set can texture it.
        let mut scene = valid_scene();
        let boundary = scene.mesh.draws[1].end;
        let last = scene.mesh.draws[2].end;
        scene.ground.reflected[0] = boundary - 6..(boundary + 6).min(last);
        let error = scene
            .validate()
            .expect_err("a range spanning two materials must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("is not a subrange of material 1's draw range"),
            "the refusal names the agreement: {text}"
        );
    }

    /// THE R4 DRY-SCENE WITNESS: a program whose ground plan is
    /// `None` admits with NO wet roles manufactured — the admitted
    /// form carries `ground: None` (before R4 the description's
    /// ground field was mandatory, so a dry author fabricated a
    /// receiver and empty reflected ranges to attach at all).
    #[test]
    fn a_dry_scene_admits_without_manufacturing_wet_roles() {
        let program = corner_shaped_program(None);
        let admitted = program
            .admit()
            .expect("a dry scene (no ground plan) admits");
        assert!(
            admitted.ground.is_none(),
            "the admitted form carries no wet roles for a dry scene"
        );
        assert_eq!(admitted.material_count(), 3);
        assert_eq!(admitted.primitives.len(), 3);
    }

    /// THE R4 FIVE-MATERIAL WITNESS (the audit's acceptance): a
    /// five-material program with RECTANGULAR textures (per-asset
    /// extents — 128×64 and 96×160 authored WorldMaterial assets
    /// beside the procedural grandfather) and a STRICT SUBSET
    /// reflected (a proper interior subrange of primitive 2 plus
    /// primitive 4's whole range). Admits; the material count comes
    /// from the table; the upload plans wire the roles through G5's
    /// planner (authored = sRGB + trilinear + the offline chain;
    /// procedural = the corner.rs grandfather); the reflected
    /// roles' materials resolve through their PRIMITIVE IDs.
    #[test]
    fn a_five_material_scene_with_rectangular_textures_admits() {
        let program = five_material_program();
        let admitted = program
            .admit()
            .expect("the five-material rectangular program admits");
        assert_eq!(admitted.material_count(), 5, "the count is table data");
        assert_eq!(admitted.primitives.len(), 5);
        assert_eq!(admitted.vertex_count, program.mesh.vertices.len() as u32);
        // The primitives name mesh + material ONCE, in table order.
        for (index, primitive) in admitted.primitives.iter().enumerate() {
            assert_eq!(primitive.material, index as u32);
            assert_eq!(primitive.range, program.mesh.draws[index]);
        }
        // The strict-subset reflected plan survives with its
        // primitive references intact.
        let ground = admitted.ground.as_ref().expect("the program is wet");
        assert_eq!(ground.reflected.len(), 2);
        assert_eq!(ground.reflected[0].primitive, 2);
        assert_eq!(ground.reflected[1].primitive, 4);
        // The roles resolve materials THROUGH the primitive IDs.
        let material_of = |role: &GroundRole| admitted.primitives[role.primitive as usize].material;
        assert_eq!(material_of(&ground.reflected[0]), 2);
        assert_eq!(material_of(&ground.reflected[1]), 4);
        // The strict subset: role 0's range is a PROPER subrange of
        // primitive 2's range (the audit's "a strict subset
        // reflected").
        let primitive_two = admitted.primitives[2].range.clone();
        let subset = ground.reflected[0].range.clone();
        assert!(subset.start > primitive_two.start || subset.end < primitive_two.end);
        assert!(subset.start >= primitive_two.start && subset.end <= primitive_two.end);
        // The upload plans: the authored assets through the
        // WorldMaterial role (sRGB semantics, the _SRGB decode view,
        // the offline chain at the asset's OWN rectangular depth,
        // trilinear); the procedural grandfather exactly as the
        // attach path consumes it.
        let plans = admitted.texture_upload_plans();
        assert_eq!(plans.len(), 5);
        let grandfather = plans[0];
        // L3k: plan.format's face is the ffi transcription now — the
        // same-bit comparison rides as_raw (the established ffi-type
        // pattern; the transcription carries no Debug).
        assert_eq!(
            grandfather.format.as_raw(),
            crate::vulkan::textures::Format::R8G8B8A8_UNORM.as_raw()
        );
        assert_eq!(grandfather.mip_levels, 1);
        assert_eq!(
            grandfather.filtering,
            crate::vulkan::textures::AssetSamplerPolicy::Nearest
        );
        let authored = plans[3];
        assert_eq!(
            authored.format.as_raw(),
            crate::vulkan::textures::Format::R8G8B8A8_SRGB.as_raw()
        );
        // 128×64: the chain's depth is ilog2(max(128, 64)) + 1 = 8.
        assert_eq!(authored.mip_levels, 8);
        assert_eq!(
            authored.filtering,
            crate::vulkan::textures::AssetSamplerPolicy::Trilinear
        );
        let tall = plans[4];
        assert_eq!(tall.mip_levels, 8, "96×160: ilog2(160) + 1");
    }

    /// R4: the generalized admission's role-reference refusals — a
    /// role referencing a primitive outside the table, and a
    /// non-empty role range drawn from another primitive's
    /// geometry (the material-swap defect refused AT THE REFERENCE,
    /// by construction rather than by position).
    #[test]
    fn the_generalized_admission_refuses_role_disagreement() {
        // An out-of-table primitive reference.
        let mut program = corner_shaped_program(None);
        program.ground = Some(GroundPlan {
            receiver: GroundRole {
                primitive: 0,
                range: 0..6,
            },
            receiver_plane_y: 0.0,
            reflected: vec![GroundRole {
                primitive: 7,
                range: 6..12,
            }],
        });
        let error = program
            .admit()
            .expect_err("an out-of-table primitive reference must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("references primitive 7"),
            "the refusal names the reference: {text}"
        );
        // A role whose range is drawn from another primitive's
        // geometry (the swap, generalized form).
        let mut program = corner_shaped_program(None);
        let draws = program.mesh.draws.clone();
        program.ground = Some(GroundPlan {
            receiver: GroundRole {
                primitive: 0,
                range: draws[0].clone(),
            },
            receiver_plane_y: 0.0,
            reflected: vec![GroundRole {
                primitive: 1,
                range: draws[2].clone(),
            }],
        });
        let error = program
            .admit()
            .expect_err("a role drawn from another primitive's geometry must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("is not a subrange of its referenced primitive 1's draw range"),
            "the refusal names the referenced primitive: {text}"
        );
        // The receiver's own contracts: empty refuses, non-finite
        // plane refuses (the legacy checks, generalized).
        let mut program = corner_shaped_program(None);
        program.ground = Some(GroundPlan {
            receiver: GroundRole {
                primitive: 0,
                range: 0..0,
            },
            receiver_plane_y: 0.0,
            reflected: Vec::new(),
        });
        assert!(
            program.admit().is_err(),
            "an empty receiver must refuse at the generalized admission"
        );
        let mut program = corner_shaped_program(None);
        program.ground = Some(GroundPlan {
            receiver: GroundRole {
                primitive: 0,
                range: 0..6,
            },
            receiver_plane_y: f32::NAN,
            reflected: Vec::new(),
        });
        assert!(
            program.admit().is_err(),
            "a nonfinite mirror plane must refuse at the generalized admission"
        );
        // An EMPTY reflected role keeps the no-op legality (its
        // primitive reference still must resolve).
        let mut program = corner_shaped_program(None);
        let draws = program.mesh.draws.clone();
        program.ground = Some(GroundPlan {
            receiver: GroundRole {
                primitive: 0,
                range: draws[0].clone(),
            },
            receiver_plane_y: 0.0,
            reflected: vec![GroundRole {
                primitive: 2,
                range: draws[2].start..draws[2].start,
            }],
        });
        program
            .admit()
            .expect("an empty reflected role is a legal no-op");
    }

    /// R4: the generalized admission's per-asset extent refusal —
    /// an asset whose bytes do not match its OWN typed extent
    /// refuses (rectangular shapes are admissible; mismatched bytes
    /// are not), and the material-content checks (R5) apply
    /// unchanged to the generalized table.
    #[test]
    fn the_generalized_admission_checks_assets_and_material_content() {
        let mut program = corner_shaped_program(None);
        program.textures[1].bytes = vec![0_u8; 128 * 64 * 4];
        program.materials[1].texture = 1;
        let error = program
            .admit()
            .expect_err("bytes that do not match the asset's own extent must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("its own typed extent is 256×256×4 B/texel"),
            "the refusal names the asset's own extent: {text}"
        );
        let mut program = corner_shaped_program(None);
        program.materials[2].shininess = 12;
        let error = program
            .admit()
            .expect_err("the R5 content checks apply to the generalized table");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("shininess 12"),
            "the refusal names the exponent: {text}"
        );
    }

    /// RENDER-02 (nov29audit, the admission half): the per-asset
    /// TEXEL-SIZE cross-check against the ROLE's planned format.
    /// The byte-count contract alone admits a mismatch — an
    /// authored extent may claim 2 B/texel and carry its matching
    /// bytes while every role plans RGBA8 (4 B/texel). Red at the
    /// pre-fix tree: such an asset admitted and reached the upload
    /// path, where a chain-bearing role (WorldMaterial, mips > 1)
    /// hit the mip generator's assert INSIDE
    /// `Renderer::attach_program` — a public safe API, where the
    /// crate's contract keeps refusals device-free, whole, before
    /// anything is built — and a single-level role read the bytes
    /// at the wrong stride. The cross-check refuses at the
    /// per-asset step, device-free.
    ///
    /// COOK (experimental): a VALID pre-cooked chain admits — the
    /// chain the runtime's own generator produces for the same
    /// bytes, exactly the loader's output.
    #[test]
    fn a_valid_cooked_chain_admits() {
        let mut program = corner_shaped_program(None);
        let bytes = vec![9_u8; 65 * 65 * 4];
        let chain = crate::vulkan::textures::generate_mip_chain(
            crate::textures::ColorSemantics::Srgb,
            crate::textures::Extent2D {
                width: 65,
                height: 65,
            },
            &bytes,
        )
        .expect("the generated base is tightly packed");
        program.textures[1] = TextureAsset {
            bytes,
            extent: TextureExtent {
                width: 65,
                height: 65,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: Some(chain),
        };
        let admitted = program.admit().expect("the valid cooked chain admits");
        assert_eq!(
            admitted.textures[1]
                .cooked
                .as_ref()
                .expect("the chain rides the admitted asset")
                .len(),
            7,
            "65×65 carries the plan's seven levels"
        );
    }

    /// COOK: a chain off the plan's own DEPTH refuses at admission
    /// (the planner is the single source — a stale cook never
    /// reaches the upload).
    #[test]
    fn a_cooked_chain_off_the_plans_depth_refuses_at_admission() {
        let mut program = corner_shaped_program(None);
        let bytes = vec![9_u8; 65 * 65 * 4];
        let chain = crate::vulkan::textures::generate_mip_chain(
            crate::textures::ColorSemantics::Srgb,
            crate::textures::Extent2D {
                width: 65,
                height: 65,
            },
            &bytes,
        )
        .expect("the generated base is tightly packed");
        let stale = chain[..3].to_vec();
        program.textures[1] = TextureAsset {
            bytes,
            extent: TextureExtent {
                width: 65,
                height: 65,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: Some(stale),
        };
        let error = program
            .admit()
            .expect_err("a stale cooked chain refuses at admission");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("single source of the chain depth"),
            "the refusal names the planner's authority: {text}"
        );
    }

    /// COOK: a chain whose level extents diverge from the floor rule
    /// refuses at admission, and a chain whose base level differs
    /// from the asset's own bytes refuses (the artifact's level 0 IS
    /// the base).
    #[test]
    fn a_cooked_chain_off_the_floor_rule_or_base_refuses_at_admission() {
        let mut program = corner_shaped_program(None);
        let bytes = vec![9_u8; 65 * 65 * 4];
        let mut chain = crate::vulkan::textures::generate_mip_chain(
            crate::textures::ColorSemantics::Srgb,
            crate::textures::Extent2D {
                width: 65,
                height: 65,
            },
            &bytes,
        )
        .expect("the generated base is tightly packed");
        chain[1].extent.width = 33; // off the floor rule (32)
        program.textures[1] = TextureAsset {
            bytes: bytes.clone(),
            extent: TextureExtent {
                width: 65,
                height: 65,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: Some(chain),
        };
        let error = program
            .admit()
            .expect_err("a floor-rule divergence refuses at admission");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("floor rule"),
            "the refusal names the rule: {text}"
        );

        let mut program = corner_shaped_program(None);
        let mut chain = crate::vulkan::textures::generate_mip_chain(
            crate::textures::ColorSemantics::Srgb,
            crate::textures::Extent2D {
                width: 65,
                height: 65,
            },
            &bytes,
        )
        .expect("the generated base is tightly packed");
        chain[0].texels[0] ^= 0x01; // the base disagrees with the bytes
        program.textures[1] = TextureAsset {
            bytes,
            extent: TextureExtent {
                width: 65,
                height: 65,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: Some(chain),
        };
        let error = program
            .admit()
            .expect_err("a base mismatch refuses at admission");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("the artifact's level 0 IS the base"),
            "the refusal names the base law: {text}"
        );
    }

    /// COOK: a SINGLE-LEVEL role never carries a chain (nothing to
    /// cook — the pixel-art/procedural grandfather).
    #[test]
    fn a_single_level_role_with_a_cooked_chain_refuses_at_admission() {
        let mut program = corner_shaped_program(None);
        let bytes = vec![9_u8; 33 * 33 * 4];
        let chain = vec![crate::textures::MipLevel {
            extent: crate::textures::Extent2D {
                width: 33,
                height: 33,
            },
            texels: bytes.clone(),
        }];
        program.textures[1] = TextureAsset {
            bytes,
            extent: TextureExtent {
                width: 33,
                height: 33,
                bytes_per_texel: 4,
            },
            role: TextureRole::PixelArt,
            cooked: Some(chain),
        };
        let error = program
            .admit()
            .expect_err("a single-level role with a chain refuses");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("nothing to cook"),
            "the refusal names the single-level law: {text}"
        );
    }

    #[test]
    fn an_authored_texel_size_off_the_roles_planned_format_refuses() {
        let mut program = corner_shaped_program(None);
        program.textures[1] = TextureAsset {
            bytes: vec![7_u8; 128 * 128 * 2],
            extent: TextureExtent {
                width: 128,
                height: 128,
                bytes_per_texel: 2,
            },
            role: TextureRole::WorldMaterial,
            cooked: None,
        };
        let error = program
            .admit()
            .expect_err("a texel size off the role's planned format refuses");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("authors 2 B/texel") && text.contains("plans 4 B/texel"),
            "the refusal names both sides of the disagreement: {text}"
        );
    }

    /// R4: the BRIDGE — the legacy description distills into the
    /// admitted form LOSSLESSLY: the same primitives (the draw
    /// table with materials named), the grandfathered texture
    /// assets (PROC_ALBEDO extent + ProceduralSceneAlbedo role —
    /// exactly what corner.rs's attach consumes, so the upload
    /// plans are byte-identical to the live path's), and the ground
    /// roles carrying the primitive references the recorder
    /// resolves (receiver → the ground quad's primitive 0, each
    /// reflected position → its material's primitive).
    #[test]
    fn the_legacy_description_distills_into_the_admitted_form() {
        let scene = valid_scene();
        let admitted = scene
            .admit()
            .expect("the validated legacy description distills");
        assert_eq!(admitted.material_count(), PASS_FAMILY_MATERIAL_COUNT);
        assert_eq!(admitted.vertex_count, scene.mesh.vertices.len() as u32);
        for (index, primitive) in admitted.primitives.iter().enumerate() {
            assert_eq!(primitive.range, scene.mesh.draws[index]);
            assert_eq!(primitive.material, index as u32);
        }
        for asset in &admitted.textures {
            assert_eq!(asset.extent, TextureExtent::PROC_ALBEDO);
            assert_eq!(asset.role, TextureRole::ProceduralSceneAlbedo);
        }
        // The plans are the grandfather's: identical to what
        // plan_texture_upload serves the attach path for the
        // procedural set.
        for plan in admitted.texture_upload_plans() {
            // L3k: same-bit comparison via as_raw (the transcription
            // carries no Debug — the established ffi-type pattern).
            assert_eq!(
                plan.format.as_raw(),
                crate::vulkan::textures::Format::R8G8B8A8_UNORM.as_raw()
            );
            assert_eq!(plan.mip_levels, 1);
        }
        let ground = admitted.ground.as_ref().expect("the legacy scene is wet");
        assert_eq!(ground.receiver.primitive, 0, "the ground quad's primitive");
        assert_eq!(ground.receiver.range, scene.ground.receiver);
        assert_eq!(ground.receiver_plane_y, scene.ground.receiver_plane_y);
        for (position, role) in ground.reflected.iter().enumerate() {
            assert_eq!(role.primitive, 1 + position as u32);
            assert_eq!(role.range, scene.ground.reflected[position]);
        }
        // The bridge runs the legacy boundary FIRST: a four-material
        // legacy description refuses at the attach boundary even
        // though the generalized tier would admit the count.
        let mut scene = valid_scene();
        scene.materials.push(scene.materials[0]);
        scene.mesh.draws.push(scene.mesh.draws[2].clone());
        assert!(
            scene.admit().is_err(),
            "the bridge's domain is the ATTACH domain (the S6 boundary)"
        );
    }

    /// R4 + D-G5-4: the storage ESTIMATE is exact — for rectangular
    /// and square extents, the floor-rule arithmetic equals the
    /// byte sum of the chain `generate_mip_chain` actually produces
    /// (the estimate needs no generated chain), and a nearest role
    /// stores exactly its base level.
    #[test]
    fn the_storage_estimate_is_the_generated_chains_exact_bytes() {
        for (width, height) in [(256_u32, 256_u32), (128, 64), (96, 160), (13, 7)] {
            let extent = TextureExtent {
                width,
                height,
                bytes_per_texel: 4,
            };
            let plan = plan_texture_upload(TextureRole::WorldMaterial, (width, height));
            let base = vec![7_u8; extent.byte_len() as usize];
            let chain = crate::vulkan::textures::generate_mip_chain(
                crate::vulkan::textures::ColorSemantics::Srgb,
                // L3k: the generator's extent face is the ffi
                // transcription now (textures.rs's landing — the
                // re-exported type is this file's only route; the
                // literal's fields are identical u32s).
                crate::vulkan::textures::Extent2D { width, height },
                &base,
            )
            .expect("the exact-estimate fixture's base is tightly packed RGBA8");
            assert_eq!(
                planned_chain_storage_bytes(extent, plan.mip_levels),
                crate::vulkan::textures::mip_chain_storage_bytes(&chain),
                "the estimate equals the generated chain's storage at {width}×{height}"
            );
            // A nearest role plans a single level: the base alone.
            let nearest = plan_texture_upload(TextureRole::ProceduralSceneAlbedo, (width, height));
            assert_eq!(
                planned_chain_storage_bytes(extent, nearest.mip_levels),
                extent.byte_len()
            );
        }
    }

    /// R4: the resident-bytes accounting — the estimate is the
    /// scene-shaped allocation census: every asset's planned
    /// storage (chains included) plus the vertex bytes plus the
    /// per-material uniform tails, hand-computed here against the
    /// five-material fixture.
    #[test]
    fn resident_device_bytes_accounts_the_scene_shaped_allocations() {
        let admitted = five_material_program()
            .admit()
            .expect("the five-material fixture admits");
        let mut expected = 0_u64;
        for (asset, plan) in admitted
            .textures
            .iter()
            .zip(admitted.texture_upload_plans())
        {
            expected += planned_chain_storage_bytes(asset.extent, plan.mip_levels);
        }
        expected += u64::from(admitted.vertex_count) * size_of::<LitVertex>() as u64;
        expected += admitted.materials.len() as u64 * size_of::<[f32; 4]>() as u64;
        assert_eq!(admitted.resident_device_bytes(), expected);
        // The replacement peak during a swap of this scene against
        // the corner-shaped one: BOTH residents (the documented
        // estimate the report carries).
        let other = corner_shaped_program(None)
            .admit()
            .expect("the corner-shaped program admits");
        let peak = admitted.resident_device_bytes() + other.resident_device_bytes();
        assert!(peak > admitted.resident_device_bytes());
    }

    /// R4: the LEDGER — repeated swaps inside ONE ledger: each
    /// publish retires the previous live generation; a reaped
    /// generation left the ledger only after its last fence
    /// signaled; at most one LIVE generation exists at any time;
    /// and the peak resident count during a replacement is TWO
    /// (the retiring and the publishing generation both resident —
    /// the replacement's memory shape).
    #[test]
    fn generations_publish_retire_and_reap_through_repeated_swaps() {
        let mut ledger = SceneLedger::new();
        assert_eq!(ledger.live(), None, "a fresh ledger has no live scene");
        // The first scene.
        let first = ledger.begin_replacement().expect("the first mint");
        assert_eq!(first, SceneGeneration::FIRST);
        ledger.publish(first, true).expect("the first publish");
        assert_eq!(ledger.live(), Some(first));
        assert_eq!(ledger.peak_resident_generations(), 1);
        // The second: the first RETIRES on publish.
        let second = ledger.begin_replacement().expect("the second mint");
        assert_eq!(second, first.next());
        ledger.publish(second, true).expect("the second publish");
        assert_eq!(ledger.live(), Some(second));
        assert_eq!(ledger.resident_generations(), 2, "the retiring + the live");
        assert_eq!(ledger.peak_resident_generations(), 2);
        // The first cannot release before its last fence signals.
        assert_eq!(ledger.reap(), Vec::new());
        ledger.signal_last_fence(first).expect("the fence report");
        assert_eq!(ledger.reap(), vec![first], "the first releases");
        assert_eq!(ledger.resident_generations(), 1);
        // The third swap, repeated inside the SAME ledger.
        let third = ledger.begin_replacement().expect("the third mint");
        ledger.publish(third, true).expect("the third publish");
        assert_eq!(ledger.live(), Some(third));
        assert_eq!(ledger.peak_resident_generations(), 2);
        ledger.signal_last_fence(second).expect("the fence report");
        assert_eq!(ledger.reap(), vec![second]);
        assert_eq!(ledger.live(), Some(third));
        assert_eq!(ledger.resident_generations(), 1);
    }

    /// R4: the ledger's FAILED-UPLOAD arm (the quarantine's catch) —
    /// a failed upload never displaces the live generation, the
    /// failed number BURNS (the retry mints fresh), and the retry
    /// publishes cleanly (the T03 quarantine's shape, generalized).
    #[test]
    fn a_failed_upload_never_displaces_the_live_generation() {
        let mut ledger = SceneLedger::new();
        let first = ledger.begin_replacement().expect("the first mint");
        ledger.publish(first, true).expect("the first publish");
        // The failed replacement: abandoned mid-upload.
        let failed = ledger.begin_replacement().expect("the failed mint");
        ledger.abandon_upload(failed).expect("the abandonment");
        assert_eq!(
            ledger.live(),
            Some(first),
            "a failed upload never displaces the live generation"
        );
        assert_eq!(ledger.resident_generations(), 1);
        // The retry mints a FRESH number (the failed one burned).
        let retry = ledger.begin_replacement().expect("the retry mint");
        assert_eq!(retry, failed.next(), "the failed number burned");
        assert_ne!(retry, failed);
        ledger.publish(retry, true).expect("the retry publishes");
        assert_eq!(ledger.live(), Some(retry));
        assert_eq!(ledger.retention(first), Some((false, 0)));
    }

    /// R4: the ledger's typed refusals — publishing before the
    /// uploads and bindings are ready refuses (the
    /// drain-before-publish discipline), beginning a second
    /// replacement while one is in flight refuses (the attach
    /// quarantine's reconciliation shape), and unknown generations
    /// refuse every operation.
    #[test]
    fn the_ledger_refuses_unready_publication_and_in_flight_begins() {
        let mut ledger = SceneLedger::new();
        let first = ledger.begin_replacement().expect("the mint");
        // Publishing UNREADY content refuses; nothing publishes.
        let error = ledger
            .publish(first, false)
            .expect_err("publishing before readiness must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("only AFTER its uploads and bindings are ready"),
            "the refusal names the discipline: {text}"
        );
        assert_eq!(ledger.live(), None);
        ledger.publish(first, true).expect("the ready publish");
        // A second replacement while one is in flight refuses (the
        // quarantine's reconciliation contract).
        let second = ledger.begin_replacement().expect("the second mint");
        let error = ledger
            .begin_replacement()
            .expect_err("a second in-flight replacement must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("still in flight"),
            "the refusal names the in-flight upload: {text}"
        );
        // Double publication refuses (the phase contract).
        assert!(ledger.publish(first, true).is_err());
        // Unknown generations refuse every operation.
        let unknown = second.next();
        assert!(ledger.publish(unknown, true).is_err());
        assert!(ledger.signal_last_fence(unknown).is_err());
        assert!(ledger.capture_referenced(unknown).is_err());
        assert!(ledger.capture_completed(unknown).is_err());
        assert!(ledger.abandon_upload(unknown).is_err());
        assert_eq!(ledger.retention(unknown), None);
    }

    /// R4: the ledger's CAPTURE RETENTION — a retiring generation's
    /// resources stay while a pending capture references it (the
    /// fence alone does not release), and release once the capture
    /// completes; the completion count never underflows.
    #[test]
    fn pending_captures_retain_a_retired_generation() {
        let mut ledger = SceneLedger::new();
        let first = ledger.begin_replacement().expect("the first mint");
        ledger.publish(first, true).expect("the first publish");
        // A capture referencing the LIVE generation (a readback in
        // flight when the replacement lands).
        ledger
            .capture_referenced(first)
            .expect("the capture reference");
        let second = ledger.begin_replacement().expect("the second mint");
        ledger.publish(second, true).expect("the second publish");
        // The fence signaled, but the capture still needs the
        // generation's resources.
        ledger.signal_last_fence(first).expect("the fence report");
        assert_eq!(
            ledger.reap(),
            Vec::new(),
            "the capture retains the resources"
        );
        assert_eq!(ledger.retention(first), Some((true, 1)));
        ledger
            .capture_completed(first)
            .expect("the capture completes");
        assert_eq!(ledger.reap(), vec![first]);
        // A completion without a matching reference refuses.
        let error = ledger
            .capture_completed(second)
            .expect_err("an unmatched completion must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("no pending capture to complete"),
            "the refusal names the count: {text}"
        );
    }

    // The witness fixtures' generalized builders.

    /// The corner-shaped program: the admission fixture's own shape
    /// as a [`SceneProgram`] (three materials, the procedural
    /// grandfather assets, and the ground plan given by the caller
    /// — `None` for the dry variant, the agreement shape for the
    /// wet one).
    fn corner_shaped_program(ground: Option<GroundPlan>) -> SceneProgram {
        let scene = valid_scene();
        let textures = scene
            .textures
            .textures
            .iter()
            .map(|bytes| TextureAsset {
                bytes: bytes.clone(),
                extent: TextureExtent::PROC_ALBEDO,
                role: TextureRole::ProceduralSceneAlbedo,
                cooked: None,
            })
            .collect();
        // The caller's ground plan passes through VERBATIM — `None`
        // is the DRY variant (this helper must not manufacture wet
        // roles: the very defect the audit names).
        SceneProgram {
            mesh: scene.mesh,
            indexed: None,
            materials: scene.materials,
            textures,
            bounds: scene.bounds,
            ground,
        }
    }

    /// The audit's five-material acceptance fixture: FIVE materials
    /// (the procedural three plus two authored), RECTANGULAR
    /// authored assets (128×64 and 96×160 WorldMaterial), and a
    /// wet plan whose reflected roles are a STRICT SUBSET of
    /// primitive 2's range plus primitive 4's whole range.
    fn five_material_program() -> SceneProgram {
        let boxes = [
            crate::lit_scene::SceneBox {
                min: [6.0, 0.0, 6.0],
                max: [24.0, 18.0, 24.0],
                material: 1,
            },
            crate::lit_scene::SceneBox {
                min: [-24.0, 0.0, -24.0],
                max: [-6.0, 9.0, -6.0],
                material: 2,
            },
            crate::lit_scene::SceneBox {
                min: [6.0, 0.0, -24.0],
                max: [24.0, 12.0, -6.0],
                material: 3,
            },
            crate::lit_scene::SceneBox {
                min: [-24.0, 0.0, 6.0],
                max: [-6.0, 15.0, 24.0],
                material: 4,
            },
        ];
        let (vertices, draws) = crate::lit_mesh::mesh_from_boxes(&boxes, 24.0, 0.0, 5);
        let (min, max) = crate::shadows::scene_bounds(&boxes);
        // The procedural grandfather set (the reference table's
        // three) plus two AUTHORED rectangular assets.
        let mut materials = crate::lit_scene::materials().to_vec();
        materials.push(Material {
            texture: 3,
            specular: [0.3, 0.28, 0.24],
            shininess: 32,
        });
        materials.push(Material {
            texture: 4,
            specular: [0.4, 0.36, 0.3],
            shininess: 64,
        });
        let mut textures: Vec<TextureAsset> = (0..crate::proc_texture::TEXTURE_COUNT)
            .map(|index| TextureAsset {
                bytes: crate::proc_texture::procedural_texture(index),
                extent: TextureExtent::PROC_ALBEDO,
                role: TextureRole::ProceduralSceneAlbedo,
                cooked: None,
            })
            .collect();
        textures.push(TextureAsset {
            bytes: vec![9_u8; 128 * 64 * 4],
            extent: TextureExtent {
                width: 128,
                height: 64,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: None,
        });
        textures.push(TextureAsset {
            bytes: vec![11_u8; 96 * 160 * 4],
            extent: TextureExtent {
                width: 96,
                height: 160,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: None,
        });
        // The receiver: the ground quad (primitive 0). The
        // reflected roles: a STRICT SUBSET of primitive 2's range
        // (one quad in from each end — quad boundaries stay
        // triangle-aligned) and primitive 4's whole range.
        let reflected_subset = draws[2].start + 6..draws[2].end - 6;
        SceneProgram {
            mesh: SceneMesh {
                vertices,
                draws: draws.clone(),
            },
            indexed: None,
            materials,
            textures,
            bounds: SceneBounds { min, max },
            ground: Some(GroundPlan {
                receiver: GroundRole {
                    primitive: 0,
                    range: draws[0].clone(),
                },
                receiver_plane_y: 0.0,
                reflected: vec![
                    GroundRole {
                        primitive: 2,
                        range: reflected_subset,
                    },
                    GroundRole {
                        primitive: 4,
                        range: draws[4].clone(),
                    },
                ],
            }),
        }
    }

    // ═══════════════ the R11 indexed-geometry battery ═══════════════

    /// R11: an INDEXED corner-shaped program — the same fixture's
    /// flat mesh through the exact-equality indexer (the 44-vertex
    /// deduplicated buffer + the 66-index stream), the index draw
    /// table mirroring the flat table's split (the indexer preserves
    /// the fetch order), the per-material vertex SPANS over the
    /// deduplicated buffer (each material's min/max unique
    /// reference — the relaxed metadata the indexed admission
    /// takes), the primitives' local bounds, the per-building
    /// spatial-group partition, and the wet plan in stream
    /// coordinates (the mirrored split's own values).
    fn indexed_corner_program() -> SceneProgram {
        let mut program = corner_shaped_program(None);
        let (unique, stream) = crate::lit_mesh::indexed_from_flat(&program.mesh.vertices);
        let flat = program.mesh.draws.clone();
        // The vertex spans: each material's min/max unique reference,
        // walked from the stream through the flat table's split.
        let mut spans: Vec<Range<u32>> = vec![0..0; flat.len()];
        for position in 0..stream.len() {
            let index = stream.index(position);
            let material = flat
                .iter()
                .position(|range| range.contains(&position))
                .expect("the flat table covers the whole stream");
            let span = &mut spans[material];
            if span.end <= span.start {
                *span = index..index + 1;
            } else {
                span.start = span.start.min(index);
                span.end = span.end.max(index + 1);
            }
        }
        let ground_bounds = SceneBounds {
            min: [-24.0, 0.0, -24.0],
            max: [24.0, 0.0, 24.0],
        };
        let box_one = SceneBounds {
            min: [6.0, 0.0, 6.0],
            max: [24.0, 18.0, 24.0],
        };
        let box_two = SceneBounds {
            min: [-24.0, 0.0, -24.0],
            max: [-6.0, 9.0, -6.0],
        };
        program.mesh = SceneMesh {
            vertices: unique,
            draws: spans,
        };
        program.ground = Some(GroundPlan {
            receiver: GroundRole {
                primitive: 0,
                range: flat[0].clone(),
            },
            receiver_plane_y: 0.0,
            reflected: vec![
                GroundRole {
                    primitive: 1,
                    range: flat[1].clone(),
                },
                GroundRole {
                    primitive: 2,
                    range: flat[2].clone(),
                },
            ],
        });
        program.indexed = Some(IndexedGeometry {
            stream,
            draws: flat.clone(),
            primitive_bounds: vec![Some(ground_bounds), Some(box_one), Some(box_two)],
            groups: vec![
                PrimitiveGroup {
                    range: flat[0].clone(),
                    bounds: ground_bounds,
                },
                PrimitiveGroup {
                    range: flat[1].clone(),
                    bounds: box_one,
                },
                PrimitiveGroup {
                    range: flat[2].clone(),
                    bounds: box_two,
                },
            ],
        });
        program
    }

    /// R11: the indexed extension admits and distills — every
    /// primitive carries its index range and local bounds, the
    /// stream and the spatial groups are retained on the admitted
    /// scene, the draw-stream length is the STREAM's (the census
    /// counts the index bytes beside the deduplicated vertices'),
    /// and the ground roles live in stream coordinates (each a
    /// subrange of its referenced primitive's LIVE draw range).
    #[test]
    fn the_indexed_program_admits_and_distills() {
        let program = indexed_corner_program();
        let admitted = program.admit().expect("the indexed fixture admits");
        assert_eq!(admitted.vertex_count, 44, "the deduplicated buffer");
        assert_eq!(admitted.draw_stream_len(), 66, "the stream's length");
        assert!(admitted.indices.is_some(), "the stream is retained");
        assert_eq!(admitted.groups.len(), 3, "the spatial partition");
        for (material, primitive) in admitted.primitives.iter().enumerate() {
            assert_eq!(primitive.material, material as u32);
            assert!(
                primitive.indices.is_some(),
                "every primitive carries its index range"
            );
            assert!(primitive.bounds.is_some(), "the authored local bounds");
            assert_eq!(
                primitive.draw_range(),
                primitive.indices.as_ref().unwrap(),
                "the live draw range is the INDEX range on an indexed scene"
            );
        }
        assert_eq!(admitted.primitives[1].indices, Some(6..36));
        assert_eq!(admitted.primitives[2].indices, Some(36..66));
        // The census: the indexed form's resident geometry bytes are
        // the deduplicated vertices PLUS the stream, against the
        // flat twin's whole-buffer vertices (the audit's memory
        // comparison, as a differential over the same assets).
        let flat_admitted = corner_shaped_program(None)
            .admit()
            .expect("the flat twin admits");
        // The signed form: the indexed geometry is SMALLER here (the
        // dedup's 1.5 reuse outruns the u16 stream's overhead).
        let delta =
            admitted.resident_device_bytes() as i64 - flat_admitted.resident_device_bytes() as i64;
        assert_eq!(
            delta,
            (44_i64 * 32 + 132) - 66_i64 * 32,
            "44 unique vertices + the 66-index u16 stream, against the flat 66"
        );
        // The wet plan admits in stream coordinates (the mirrored
        // split — the receiver and both masses whole).
        let ground = admitted.ground.as_ref().expect("the wet plan");
        assert_eq!(ground.receiver.range, 0..6);
        assert_eq!(ground.reflected[0].range, 6..36);
        assert_eq!(ground.reflected[1].range, 36..66);
    }

    /// R11: every stream index must reference a vertex of the
    /// (deduplicated) buffer — an out-of-bounds index is an
    /// undefined vertex fetch on the device, refused with the
    /// number at admission.
    #[test]
    fn an_index_stream_out_of_bounds_refuses() {
        let mut program = indexed_corner_program();
        let Some(indexed) = program.indexed.as_mut() else {
            panic!("the fixture carries the extension");
        };
        let IndexStream::U16(indices) = &mut indexed.stream else {
            panic!("the fixture's stream fits u16");
        };
        indices[9] = 44; // one past the deduplicated buffer.
        let error = program.admit().expect_err("the bad index must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("references vertex 44"),
            "the refusal names the number: {text}"
        );
    }

    /// R11 (CA-15's contract, stream edition): an index draw range
    /// boundary inside a triangle refuses — the depth pass's
    /// whole-stream draw and the lit pass's per-range draws would
    /// assemble different primitive sets.
    #[test]
    fn an_unaligned_index_table_refuses() {
        let mut program = indexed_corner_program();
        let Some(indexed) = program.indexed.as_mut() else {
            panic!("the fixture carries the extension");
        };
        // Split material 1's index range one position inside its
        // first triangle (and keep the table contiguous).
        indexed.draws[1].start += 1;
        indexed.draws[0].end += 1;
        let error = program
            .admit()
            .expect_err("the misaligned table must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("triangle-aligned"),
            "the refusal names the alignment: {text}"
        );
    }

    /// R11: the spatial groups must PARTITION the live draw stream —
    /// a gap is geometry no cull decision ever sees (the conservative
    /// culler would drop it wholesale on every off-frustum plan).
    #[test]
    fn a_non_covering_group_table_refuses() {
        let mut program = indexed_corner_program();
        let Some(indexed) = program.indexed.as_mut() else {
            panic!("the fixture carries the extension");
        };
        // Shrink the middle group: the table no longer covers the
        // stream (a gap [18, 24) nothing owns).
        indexed.groups[1].range = 6..18;
        let error = program
            .admit()
            .expect_err("the non-covering group table must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("groups must be contiguous") || text.contains("cover the whole"),
            "the refusal names the partition: {text}"
        );
        // The same defect from the other end: the last group stops
        // short of the stream's tail.
        let mut program = indexed_corner_program();
        let indexed = program.indexed.as_mut().expect("the extension");
        indexed.groups[2].range = 36..60;
        assert!(
            program.admit().is_err(),
            "the short tail must refuse (the covering contract)"
        );
    }

    /// R11 (the R02 domain on the culler's own authored floats): a
    /// group whose bounds are nonfinite or unordered refuses — the
    /// conservative AABB-frustum test does support-point arithmetic
    /// over these six floats and degenerates silently on bad input.
    #[test]
    fn degenerate_group_bounds_refuse() {
        let mut program = indexed_corner_program();
        let Some(indexed) = program.indexed.as_mut() else {
            panic!("the fixture carries the extension");
        };
        indexed.groups[2].bounds.min[1] = f32::NAN;
        let error = program
            .admit()
            .expect_err("the nonfinite group bounds must refuse");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains("degenerate or nonfinite"),
            "the refusal names the domain: {text}"
        );
        // An inverted (unordered) bounds refuses the same way.
        let mut program = indexed_corner_program();
        let indexed = program.indexed.as_mut().expect("the extension");
        indexed.groups[0].bounds.max[0] = -30.0;
        assert!(program.admit().is_err(), "the inverted bounds must refuse");
        // And a nonfinite PRIMITIVE bound (the local-bounds table's
        // own check).
        let mut program = indexed_corner_program();
        let indexed = program.indexed.as_mut().expect("the extension");
        indexed.primitive_bounds[1] = Some(SceneBounds {
            min: [f32::NEG_INFINITY, 0.0, 0.0],
            max: [10.0, 10.0, 10.0],
        });
        assert!(
            program.admit().is_err(),
            "a nonfinite primitive bound must refuse"
        );
    }

    /// R11: the legacy bridge — `into_program` lifts the legacy
    /// description into the generalized authoring tier so
    /// `attach_scene` runs the ONE attach path over it — and the
    /// lifted program admits to EXACTLY the distilled scene the
    /// legacy `admit` produces (the whole-`AdmittedScene` equality:
    /// the additive defaults everywhere, the ground plan's shared
    /// lift, byte-identical behavior for every existing attach).
    #[test]
    fn the_legacy_bridge_lifts_the_description_unchanged() {
        let scene = valid_scene();
        let via_program = scene
            .clone()
            .into_program()
            .admit()
            .expect("the lifted program admits");
        let direct = scene.admit().expect("the legacy distillation admits");
        assert_eq!(
            via_program, direct,
            "the bridge and the legacy distillation agree on the whole admitted scene"
        );
        // The lifted program carries the extension's DEFAULTS (the
        // legacy shape cannot express them).
        let program = valid_scene().into_program();
        assert!(program.indexed.is_none());
        let admitted = program.admit().expect("admits");
        assert!(admitted.indices.is_none());
        assert!(admitted.groups.is_empty());
        assert!(
            admitted
                .primitives
                .iter()
                .all(|primitive| { primitive.indices.is_none() && primitive.bounds.is_none() })
        );
        assert_eq!(admitted.draw_stream_len(), admitted.vertex_count);
    }

    // ---- §3.1: the unlit-material kind's admission battery ----

    /// The unlit-kind fixture: one authored quad (two triangles) of
    /// per-vertex-colored region vertices — the minimal honest
    /// content, in the region pipeline's own vertex form.
    fn valid_statics_vertex_count() -> u32 {
        2 * VERTICES_PER_TRIANGLE
    }

    fn valid_region_statics() -> RegionStatics {
        let quad = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let mut vertices = Vec::new();
        for index in [0, 1, 2, 0, 2, 3] {
            vertices.push(crate::scene::SceneVertex {
                pos: quad[index],
                col: [0.5, 0.5, 0.5],
            });
        }
        RegionStatics { vertices }
    }

    /// The honest content admits: the whole range, the triangle
    /// count, the one-time byte size, and the vertices retained
    /// verbatim in draw order.
    #[test]
    fn valid_region_statics_admit() {
        let statics = valid_region_statics();
        let admitted = statics.admit().expect("the honest range admits");
        assert_eq!(admitted.vertex_count(), valid_statics_vertex_count());
        assert_eq!(
            admitted.byte_len(),
            u64::from(valid_statics_vertex_count()) * size_of::<crate::scene::SceneVertex>() as u64
        );
        assert_eq!(admitted.vertices(), statics.vertices());
        assert_eq!(admitted, statics.admit().expect("admission is pure"));
    }

    /// An EMPTY range refuses — the unattached case is authoring NO
    /// attach, never an empty one (the [`IndexStream`] precedent:
    /// `Some` MEANS content).
    #[test]
    fn empty_region_statics_refuse() {
        let refusal = RegionStatics {
            vertices: Vec::new(),
        }
        .admit()
        .expect_err("the empty range refuses");
        assert!(refusal.to_string().contains("empty"), "{refusal}");
    }

    /// A RAGGED TAIL refuses — the whole-range form of CA-15: the
    /// range draws as ONE nonindexed triangle-list draw, so the
    /// count itself must sit on a primitive boundary.
    #[test]
    fn ragged_region_statics_refuse() {
        let mut ragged = valid_region_statics();
        ragged.vertices.push(ragged.vertices[0]);
        let refusal = ragged.admit().expect_err("the ragged tail refuses");
        assert!(refusal.to_string().contains("triangle"), "{refusal}");
    }

    /// A NONFINITE component refuses — the R5 domain for the unlit
    /// vertex form: the position feeds the region shader's
    /// view-projection arithmetic, the color writes the framebuffer.
    /// Both halves bite independently.
    #[test]
    fn nonfinite_region_statics_refuse() {
        let mut position = valid_region_statics();
        position.vertices[1].pos[2] = f32::NAN;
        let refusal = position
            .admit()
            .expect_err("the nonfinite position refuses");
        assert!(refusal.to_string().contains("finite"), "{refusal}");
        let mut color = valid_region_statics();
        color.vertices[2].col[0] = f32::INFINITY;
        let refusal = color.admit().expect_err("the nonfinite color refuses");
        assert!(refusal.to_string().contains("finite"), "{refusal}");
    }
}
