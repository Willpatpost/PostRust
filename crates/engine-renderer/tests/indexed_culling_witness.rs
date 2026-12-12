//! The G9 indexed-geometry witnesses (review-audit R11, lane
//! `ee/review-g9` @ base `b6164ed`): preserve indexed geometry and
//! cull at primitive-group granularity — the renderer half (E8's
//! engine-slice files are the S7 lane's; this file is
//! engine-renderer only).
//!
//! THE WITNESS DISCIPLINE (per the campaign rule: red first,
//! committed before the fix). Every witness below is a RUNTIME
//! witness that compiles at the literal base `b6164ed` and FAILS
//! there — the G4/G5 pattern for surfaces that do not exist at the
//! base: read the real source files and assert the DESIRED
//! contract's presence, each doc naming the base's held answer.
//! Where the audit's defect is COUNTABLE over the base's own public
//! API, the witness counts it FIRST (the defect's arithmetic,
//! asserted — it passes at the base AND after the fix, because the
//! nonindexed default keeps today's emission byte-identical) and
//! then demands the fix's surface. The last section is the GREEN
//! reference pins: the landed admission contracts this lane's
//! extension builds on, pinned here so the integration witness is
//! independent of the crate's private test module — they pass at
//! the base and must keep passing after the fix.
//!
//! The audit's own words (R11, `project-review-rendering.md`):
//! `lit_mesh.rs:19` emits six complete 32-byte vertices per quad.
//! The public static scene accepts a triangle list grouped only by
//! material. The lit pass issues each entire material range, and
//! the shadow pass submits the entire static mesh. A large authored
//! world cannot use the renderer's existing demo-only indexed draw
//! through this scene interface. Even a fully hidden building
//! shares its material's draw. Hardware clipping still operates
//! after vertex submission. The change: extend the admitted
//! primitive with optional 16/32-bit indices, local bounds, material
//! and draw range; preserve imported vertex splits; start with
//! conservative CPU culling of spatial groups, independently for the
//! camera, light and mirrored camera; reuse scratch buffers and
//! material-sort surviving ranges; compare indexed and nonindexed
//! fixture pixels, vertex invocations, draw call count, visibility
//! fraction, memory and frame-time percentiles; establish the
//! population crossover before adding a GPU culling pass or changing
//! the small-scene default. (The pixel comparisons and the GPU
//! frame-time percentiles are the owner rig's — the CPU-verifiable
//! half is this lane's bar.)

use engine_renderer::lit_mesh::mesh_from_boxes;
use engine_renderer::lit_scene::materials;
use engine_renderer::proc_texture::{ProcTextureSet, TEXTURE_COUNT, procedural_texture};
use engine_renderer::{
    GroundRoles, PASS_FAMILY_MATERIAL_COUNT, SceneBounds, SceneDescription, SceneMesh,
    VERTICES_PER_TRIANGLE,
};

fn source(relative: &str) -> String {
    let path = format!("{}/{}", env!("CARGO_MANIFEST_DIR"), relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {path}: {error}"))
}

/// The witness fixtures' valid baseline (the same corner-shaped
/// three-material description every landed admission battery uses —
/// the G4 `scene_replacement` fixture, reproduced so this file is
/// independent of the crate's private modules).
fn corner_shaped_scene() -> SceneDescription {
    let boxes = [
        engine_renderer::lit_scene::SceneBox {
            min: [6.0, 0.0, 6.0],
            max: [24.0, 18.0, 24.0],
            material: 1,
        },
        engine_renderer::lit_scene::SceneBox {
            min: [-24.0, 0.0, -24.0],
            max: [-6.0, 9.0, -6.0],
            material: 2,
        },
    ];
    let (vertices, draws) = mesh_from_boxes(&boxes, 24.0, 0.0, PASS_FAMILY_MATERIAL_COUNT);
    let (min, max) = engine_renderer::shadows::scene_bounds(&boxes);
    SceneDescription {
        mesh: SceneMesh {
            vertices,
            draws: draws.clone(),
        },
        materials: materials().to_vec(),
        textures: ProcTextureSet {
            textures: (0..TEXTURE_COUNT).map(procedural_texture).collect(),
        },
        bounds: SceneBounds { min, max },
        ground: GroundRoles {
            receiver: draws[0].clone(),
            receiver_plane_y: 0.0,
            reflected: [draws[1].clone(), draws[2].clone()],
        },
    }
}

/// The audit's defect arithmetic, counted over the base's own public
/// builder: every quad emits SIX complete 32-byte vertices
/// (`lit_mesh.rs`'s `quad()`: `[0, 1, 2, 0, 2, 3]`) where FOUR
/// unique vertices suffice — the two shared corners are byte-identical
/// duplicates (same position, same face normal, the same UV the
/// position derives). This counter PASSES at the base and must keep
/// passing after the fix (the nonindexed default keeps today's
/// emission byte-identical — the additive contract); it documents
/// the defect the optional index stream removes for authored worlds.
fn quad_expansion_defect(vertices: &[engine_renderer::LitVertex]) -> (usize, usize) {
    let key = |vertex: &engine_renderer::LitVertex| {
        (
            vertex.pos.map(f32::to_bits),
            vertex.normal.map(f32::to_bits),
            vertex.uv.map(f32::to_bits),
        )
    };
    let mut unique = std::collections::HashSet::new();
    for vertex in vertices {
        unique.insert(key(vertex));
    }
    (vertices.len(), unique.len())
}

// ═══════════════════ the RED witnesses ═══════════════════

/// WITNESS (audit R11, first change item — "extend the admitted
/// primitive in R4 with optional 16/32-bit indices, local bounds,
/// material and draw range"): the admitted primitive must carry the
/// OPTIONAL index range and LOCAL bounds beside its material and
/// vertex draw range, and the authoring tier must name the optional
/// indexed geometry (a 16/32-bit index stream, the per-material
/// index draw table, per-primitive local bounds, and the spatial
/// groups the CPU culling consumes). Red at base `b6164ed`: the
/// admitted primitive carries only `range` + `material` — no index
/// range, no local bounds, no spatial vocabulary exists anywhere in
/// the scene contract.
#[test]
fn the_admitted_primitive_carries_optional_indices_and_local_bounds() {
    let model = source("src/scene_description.rs");
    assert!(
        model.contains("pub enum IndexStream {"),
        "the optional 16/32-bit index stream exists (U16/U32 — the widths the audit names)"
    );
    assert!(
        model.contains("pub struct PrimitiveGroup {"),
        "the spatial group exists (a contiguous draw-stream range + its local bounds — the \
         culling granularity)"
    );
    assert!(
        model.contains("pub struct IndexedGeometry {"),
        "the authoring tier's indexed-geometry extension exists (stream + index draw table + \
         primitive local bounds + groups)"
    );
    assert!(
        model.contains("pub indexed: Option<IndexedGeometry>,"),
        "the generalized program carries the extension OPTIONALLY (None is the landed \
         nonindexed shape — additive)"
    );
    assert!(
        model.contains("pub indices: Option<Range<u32>>,"),
        "the admitted primitive carries its OPTIONAL index draw range"
    );
    assert!(
        model.contains("pub bounds: Option<SceneBounds>,"),
        "the admitted primitive carries its OPTIONAL local bounds"
    );
}

/// WITNESS (audit R11 — "a large authored world cannot use the
/// renderer's existing demo-only indexed draw through this scene
/// interface"): the scene attach must accept indexed geometry — a
/// generalized entry beside the legacy description (which cannot
/// express an index stream), and the legacy bridge that lifts a
/// `SceneDescription` into the generalized tier unchanged. Red at
/// base: the ONLY indexed draw is the demo opt-in behind the region
/// pipeline (`vulkan/frame.rs`'s `scene_index_count` path — the
/// non-corner family), unreachable from `attach_scene`; the attach
/// consumes the legacy description only.
#[test]
fn indexed_scenes_attach_through_the_scene_interface() {
    let renderer = source("src/renderer.rs");
    assert!(
        renderer.contains("pub fn attach_program("),
        "the generalized attach entry exists (the indexed authoring surface)"
    );
    let model = source("src/scene_description.rs");
    assert!(
        model.contains("pub fn into_program("),
        "the legacy description lifts into the generalized program (the compatibility \
         bridge — every existing attach unchanged)"
    );
}

/// WITNESS (audit R11 — "`lit_mesh.rs:19` emits six complete 32-byte
/// vertices per quad"): the flat builder's corner duplication must be
/// recoverable through a PUBLIC exact-equality indexer (the audit's
/// "preserve imported vertex splits": only byte-identical vertices
/// merge — a UV-seam or normal split stays split, never welded). The
/// defect is counted FIRST over the base's own builder (six vertices
/// per quad where four unique suffice — passes at the base and after,
/// the default emission unchanged); the indexer's existence is the
/// red half. Red at base: no indexer exists — `lit_mesh.rs` emits
/// only the flat six-vertex-per-quad form.
#[test]
fn quads_stop_duplicating_their_shared_corners() {
    // The defect's arithmetic (the audit's own count, over the
    // base's public API): the corner fixture is 11 quads (the ground
    // + two boxes' five faces each) at SIX full vertices per quad.
    let (vertices, _) = mesh_from_boxes(
        &[
            engine_renderer::lit_scene::SceneBox {
                min: [6.0, 0.0, 6.0],
                max: [24.0, 18.0, 24.0],
                material: 1,
            },
            engine_renderer::lit_scene::SceneBox {
                min: [-24.0, 0.0, -24.0],
                max: [-6.0, 9.0, -6.0],
                material: 2,
            },
        ],
        24.0,
        0.0,
        PASS_FAMILY_MATERIAL_COUNT,
    );
    let (total, unique) = quad_expansion_defect(&vertices);
    assert_eq!(total, 66, "eleven quads at six vertices per quad");
    assert_eq!(unique, 44, "four unique vertices per quad suffice");
    assert_eq!(
        total * 2 / 3,
        unique,
        "the audit's defect shape: one third of the flat stream is duplicated corners"
    );
    // The fix's surface: the public exact-equality indexer.
    let mesh = source("src/lit_mesh.rs");
    assert!(
        mesh.contains("pub fn indexed_from_flat("),
        "the exact-equality indexer exists (dedup by whole-vertex equality — splits \
         preserved, never welded; the 16/32-bit width follows the unique count)"
    );
}

/// WITNESS (audit R11 — "the lit pass issues each entire material
/// range" / "even a fully hidden building shares its material's
/// draw"): the lit pass must draw the SURVIVING subranges per
/// material (the culling plan's material-sorted ranges) instead of
/// each whole material range, and the indexed scene's lit draws go
/// through bound index buffers. The defect is documented over the
/// base's own admission (the draw table IS whole material ranges —
/// passes at the base and after, the default's shape); the surviving
/// consumption is the red half. Red at base: `corner.rs`'s `draw`
/// loops `sets.iter().zip(self.draws.ranges())` — one whole-range
/// `cmd_draw` per material, always.
#[test]
fn the_lit_pass_draws_surviving_ranges_per_material() {
    // The defect's arithmetic over the base's public admission: the
    // admitted table's ranges ARE the whole material ranges (a fully
    // hidden building still shares its material's draw).
    let scene = corner_shaped_scene();
    let draws = scene
        .mesh
        .admit_draws(PASS_FAMILY_MATERIAL_COUNT)
        .expect("the corner-shaped baseline admits");
    assert_eq!(draws.ranges().len(), PASS_FAMILY_MATERIAL_COUNT);
    assert_eq!(draws.whole_mesh_vertex_count(), 66);
    // The fix's surface: the surviving-range consumption + the
    // indexed draw form in the lit loop.
    let corner = source("src/vulkan/passes/corner.rs");
    assert!(
        corner.contains("SurvivingRanges"),
        "the lit loop draws the culling plan's surviving ranges per material"
    );
    assert!(
        corner.contains("cmd_draw_indexed"),
        "an indexed scene's lit draws go through the bound index buffer"
    );
}

/// WITNESS (audit R11 — "the shadow pass submits the entire static
/// mesh" / "hardware clipping still operates after vertex
/// submission"): the depth pass must draw the LIGHT-frustum's
/// surviving ranges (a conservative cull — off-camera casters inside
/// the light's view still contribute) instead of one whole-mesh
/// draw. The defect is documented over the base's own admission
/// (`whole_mesh_vertex_count` is the whole buffer — passes at the
/// base and after); the surviving consumption is the red half. Red
/// at base: `shadow_draw.rs`'s `record_depth_pass` issues exactly one
/// `cmd_draw(total, 1, 0, 0)` over the whole mesh, always.
#[test]
fn the_shadow_depth_pass_culls_against_the_light_frustum() {
    // The defect's arithmetic over the base's public admission: the
    // depth pass's draw count IS the whole mesh (nothing is ever
    // culled — the GPU clips after submission).
    let scene = corner_shaped_scene();
    let draws = scene
        .mesh
        .admit_draws(PASS_FAMILY_MATERIAL_COUNT)
        .expect("the corner-shaped baseline admits");
    assert_eq!(
        draws.whole_mesh_vertex_count(),
        scene.mesh.vertices.len() as u32,
        "the base's depth pass submits every authored vertex"
    );
    // The fix's surface.
    let shadow = source("src/vulkan/passes/shadow_draw.rs");
    assert!(
        shadow.contains("SurvivingRanges"),
        "the depth pass consumes the light frustum's surviving ranges (conservative — \
         off-camera casters may still contribute)"
    );
}

/// WITNESS (audit R11 — the culling is "independently for the
/// camera, light and mirrored camera"): the reflection pass (the
/// MIRRORED camera's consumer) must draw the mirror plan's surviving
/// ranges, not the reflected roles wholesale. Red at base:
/// `reflection_draw.rs`'s `record_reflection_pass` draws each
/// reflected role range whole, with no visibility input at all.
#[test]
fn the_reflection_pass_culls_against_the_mirrored_camera() {
    let reflection = source("src/vulkan/passes/reflection_draw.rs");
    assert!(
        reflection.contains("SurvivingRanges"),
        "the mirrored-scene pass consumes the mirrored camera's surviving ranges"
    );
}

/// WITNESS (audit R11 — "start with conservative CPU culling of
/// spatial groups"): the pure, CPU-verifiable culling model must
/// exist (the `resource_growth` precedent) — the frustum extraction
/// from a view-projection, the conservative AABB-intersection test,
/// the surviving-range planner over the spatial groups, and the
/// population-crossover arithmetic (recorded, never a threshold
/// gate). Red at base: no culling model exists anywhere in the
/// renderer — `src/scene_culling.rs` is absent.
#[test]
fn the_pure_culling_planner_exists() {
    let model = source("src/scene_culling.rs");
    assert!(
        model.contains("pub struct FrustumPlanes"),
        "the frustum plane extraction exists (from a view-projection — camera, light, \
         and mirrored camera alike)"
    );
    assert!(
        model.contains("pub fn aabb_intersects_frustum("),
        "the conservative AABB-frustum intersection test exists (a straddling group \
         survives — the conservative direction)"
    );
    assert!(
        model.contains("pub fn plan_visible_ranges"),
        "the surviving-range planner exists (pure, differentially testable: culled vs \
         unculled draw lists equal exactly on visible ranges)"
    );
    assert!(
        model.contains("pub fn population_crossover("),
        "the population-crossover arithmetic exists (when indexed+culling beats the flat \
         list — recorded, no threshold gates)"
    );
}

/// WITNESS (audit R11 — "reuse scratch buffers and material-sort
/// surviving ranges"): the frame flow must plan the visibility ONCE
/// per frame for all three consumers (the camera, the light, the
/// mirrored camera), through a RETAINED scratch (no per-frame
/// reallocation in the steady state), and thread the plans through
/// the scene recorder and the post chain's HDR scene pass. Red at
/// base: the frame flow plans nothing — no scratch, no visibility
/// threading anywhere in `frame.rs`, `scene_record.rs`, or
/// `post_draw.rs`.
#[test]
fn the_frame_flow_plans_visibility_for_all_three_consumers() {
    let frame = source("src/vulkan/frame.rs");
    assert!(
        frame.contains("CullScratch"),
        "the frame state retains the culling scratch (reused across frames — never \
         reallocated in the steady state)"
    );
    assert!(frame.contains("let recorded = record_command_buffer("));
    let record = source("src/vulkan/frame/record.rs");
    assert!(
        record.contains("frames.cull.camera"),
        "the camera's plan is computed for the lit/shadowed passes"
    );
    assert!(
        record.contains("frames.cull.light"),
        "the light's plan is computed independently for the depth pass"
    );
    assert!(
        record.contains("frames.cull.mirror"),
        "the mirrored camera's plan is computed independently for the reflection pass"
    );
    let recorder = source("src/vulkan/passes/scene_record.rs");
    assert!(
        recorder.contains("SurvivingRanges"),
        "the unified scene recorder threads the camera plan into the lit draws"
    );
    let post = source("src/vulkan/passes/post_draw.rs");
    assert!(
        post.contains("SurvivingRanges"),
        "the post chain's HDR scene pass threads the same camera plan"
    );
}

// ═══════════════════ the GREEN reference pins ═══════════════════

/// The landed admission contract this lane's extension builds on
/// (pinned green at the base and after): the corner-shaped legacy
/// description validates whole and distills into the generalized
/// admitted scene — the bridge my indexed extension must leave
/// byte-identical for every existing attach.
#[test]
fn the_legacy_admission_contract_stands() {
    let scene = corner_shaped_scene();
    scene
        .validate()
        .expect("the corner-shaped baseline admits unchanged");
    let admitted = scene
        .admit()
        .expect("the legacy bridge distills the admitted scene");
    assert_eq!(admitted.primitives.len(), PASS_FAMILY_MATERIAL_COUNT);
    assert_eq!(admitted.vertex_count, 66);
    assert!(admitted.ground.is_some(), "the corner authoring is wet");
    for (material, primitive) in admitted.primitives.iter().enumerate() {
        assert_eq!(primitive.material, material as u32);
    }
}

/// The nonindexed default's draw facts (pinned green at the base and
/// after — the additive contract's anchor): the admitted table's
/// ranges are the whole material ranges, contiguous and covering,
/// and the whole-mesh count is the full buffer — exactly what the
/// default path draws when no spatial groups are authored.
#[test]
fn the_nonindexed_default_draw_facts_stand() {
    let scene = corner_shaped_scene();
    let draws = scene
        .mesh
        .admit_draws(PASS_FAMILY_MATERIAL_COUNT)
        .expect("the corner-shaped baseline admits");
    assert_eq!(draws.ranges()[0].start, 0);
    assert_eq!(
        draws.ranges().last().map(|range| range.end),
        Some(draws.whole_mesh_vertex_count())
    );
    for pair in draws.ranges().windows(2) {
        assert_eq!(pair[0].end, pair[1].start, "contiguous in material order");
    }
    for range in draws.ranges() {
        assert!(
            (range.start % VERTICES_PER_TRIANGLE) == 0 && (range.end % VERTICES_PER_TRIANGLE) == 0,
            "every boundary triangle-aligned (CA-15)"
        );
    }
}

/// The CA-15 triangle-alignment refusal (pinned green at the base
/// and after — the contract my index-space and group tables reuse):
/// a draw boundary inside a triangle refuses fail-visible.
#[test]
fn the_triangle_alignment_refusals_stand() {
    let mut scene = corner_shaped_scene();
    // Split material 1's range one vertex inside its first triangle.
    let split = scene.mesh.draws[1].start + 1;
    scene.mesh.draws[1].start = split;
    scene.mesh.draws[0].end = split;
    scene
        .validate()
        .expect_err("a boundary inside a triangle refuses (CA-15)");
}
