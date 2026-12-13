//! The G4 scene-replacement witnesses (review-audit R4, lane
//! `ee/review-g4` @ base `c849c06`): scenes replaceable, materials
//! and reflection roles described as data.
//!
//! THE WITNESS DISCIPLINE (per the campaign rule: red first,
//! committed before the fix):
//!
//! - `swapped_reflected_ranges_are_refused_at_admission` is the
//!   audit's sharpest defect as a RUNTIME witness: two VALID
//!   reflected ranges swapped pass the base's whole admission
//!   (mesh-wide bounds and alignment hold for both — the audit's
//!   scene_description.rs:685 point), and the reflection recorder
//!   then textures each with the OTHER's material
//!   (reflection_draw.rs:977 picks the material from the range's
//!   ARRAY POSITION). The witness asserts the DESIRED
//!   primitive-validated refusal; it is RED at the literal base
//!   (`c849c06`: `validate` returns `Ok` on the swapped pair).
//! - The five wiring witnesses (`the_recorder_resolves...`,
//!   `a_dry_scene...`, `the_admission_sizes...`,
//!   `texture_dimensions_are_per_asset`,
//!   `scene_generations_publish...`) are source-verified in the
//!   audit's own currency (the G5 lane's pattern for surfaces that
//!   do not exist at the base): they read the real source files and
//!   assert the DESIRED contract's presence. Each names the base's
//!   held answer in its doc; all are RED at `c849c06`.
//! - The remaining tests are the GREEN reference pins: the
//!   un-swapped corner-shaped description still validates, the
//!   legacy attach boundary keeps its documented refusals (the
//!   three-material pass-family shape and the uniform procedural
//!   extent — the S6 boundary, unchanged by this lane), and the
//!   G5 grandfather plan for the procedural set is exactly what
//!   the attach path (corner.rs) consumes today.

use std::ops::Range;

use engine_renderer::lit_mesh::mesh_from_boxes;
use engine_renderer::lit_scene::materials;
use engine_renderer::proc_texture::{ProcTextureSet, TEXTURE_COUNT, procedural_texture};
// L3k's disclosure flip: the plan's format face is the ffi
// transcription now (through textures' re-export) — the same-bit
// comparison rides as_raw (the established ffi-type pattern; the
// transcription carries no Debug). Every assertion's VALUE is the
// registry bit the ash-era vk:: spelling named (retired at the final removal).
use engine_renderer::textures::{AssetSamplerPolicy, ColorSemantics, Format, TextureRole};
use engine_renderer::{
    GroundRoles, PASS_FAMILY_MATERIAL_COUNT, SceneBounds, SceneDescription, SceneMesh,
};

fn source(relative: &str) -> String {
    let path = format!("{}/{}", env!("CARGO_MANIFEST_DIR"), relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {path}: {error}"))
}

/// The witness fixtures' valid baseline: a synthetic three-material
/// description in the corner's own authoring SHAPE (a ground quad +
/// one mass per remaining material), built through the same PUBLIC
/// builder every consumer's description uses — the same fixture the
/// admission contract's own in-file battery stands on, reproduced
/// here so the integration witness is independent of the crate's
/// private test module.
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

// ═══════════════════ the RED witnesses ═══════════════════

/// THE SILENT MATERIAL-SWAP WITNESS (audit R4, the reflection
/// recorder's defect — reflection_draw.rs:977 picks the reflected
/// material from the range's ARRAY POSITION, and admission checks
/// only mesh-wide bounds/alignment, so two VALID reflected ranges
/// swapped silently texture each with the other's material). RED at
/// the literal base `c849c06`: the swapped pair below passes
/// `validate` — every boundary stays triangle-aligned, in-mesh, and
/// non-inverted; only the range↔material AGREEMENT is broken, and
/// the base has no such check. The DESIRED contract: the admission
/// validates each non-empty reflected range as a SUBRANGE of the
/// material the reflection set layout textures it with (position i
/// ↔ material 1+i), so the swapped pair refuses fail-visibly.
#[test]
fn swapped_reflected_ranges_are_refused_at_admission() {
    let mut scene = corner_shaped_scene();
    let material_one = scene.ground.reflected[0].clone();
    let material_two = scene.ground.reflected[1].clone();
    assert!(
        material_one.end <= material_two.start,
        "the fixture's masses are disjoint in material order ({material_one:?} then \
         {material_two:?}) — the swap below crosses the materials"
    );
    // THE SWAP: both ranges individually valid (aligned, in-mesh,
    // non-inverted) but each now drawn from the OTHER material's
    // geometry — the recorder would texture material 1's walls with
    // material 2's albedo and vice versa, silently.
    scene.ground.reflected = [material_two, material_one];
    let error = scene.validate().expect_err(
        "two valid reflected ranges swapped must refuse (each would be \
                     textured with the other's material)",
    );
    let engine_renderer::RendererError::Vulkan(text) = &error else {
        panic!("the refusal is a Vulkan error: {error:?}");
    };
    assert!(
        text.contains("is not a subrange of material 1's draw range"),
        "the refusal names the range/primitive agreement: {text}"
    );
    // The control beside the witness: the UN-swapped pair (each
    // range its own material's) still admits — the check discriminates
    // the swap, not the shape.
    corner_shaped_scene()
        .validate()
        .expect("the un-swapped baseline still admits");
}

/// WITNESS (the recorder's position-based material pick — audit
/// reflection_draw.rs:977): the reflection pass must resolve each
/// reflected range's material through the REFERENCED PRIMITIVE (the
/// draw-table range that owns the geometry), never the array
/// position alone. Red at base: the recorder computes
/// `let material = 1 + position as u32;` with no draw-table
/// consultation.
#[test]
fn the_recorder_resolves_the_reflected_material_through_the_primitive() {
    let recorder = source("src/vulkan/passes/reflection_draw.rs");
    assert!(
        recorder.contains("fn owning_material("),
        "reflection_draw.rs resolves a reflected range's material through the \
         draw table's owning primitive (the R4 primitive reference)"
    );
    assert!(
        recorder.contains("owning_material("),
        "the record loop routes the material through the primitive resolution"
    );
}

/// WITNESS (the mandatory wet receiver — audit scene_description.rs
/// :749 "an empty receiver would silently disable the wet re-draw",
/// the ground field mandatory on every description): a DRY scene
/// must be expressible WITHOUT manufacturing wet-ground roles. Red
/// at base: `SceneDescription.ground` is a mandatory `GroundRoles`
/// — a dry author must fabricate a receiver and empty reflected
/// ranges to attach at all. The DESIRED surface: the generalized
/// admission carries the ground plan as `Option` — `None` is a dry
/// scene, no roles manufactured.
#[test]
fn a_dry_scene_is_expressible_without_manufacturing_wet_roles() {
    let admission = source("src/scene_description.rs");
    assert!(
        admission.contains("pub struct SceneProgram"),
        "the generalized admission surface exists (the R4 scene program)"
    );
    assert!(
        admission.contains("ground: Option<GroundPlan>"),
        "the ground plan is OPTIONAL at the generalized admission — a dry scene \
         authors None instead of manufacturing wet roles"
    );
}

/// WITNESS (the fixed material count — audit scene_description.rs
/// :101/:587 pin the table to PASS_FAMILY_MATERIAL_COUNT): the
/// generalized admission must size from the ADMITTED material
/// count (a five-material scene is admissible data), and the
/// reflection set family must size its per-material sets from the
/// same count. Red at base: the admission refuses every count but
/// three, and the reflection targets allocate a FIXED six sets.
#[test]
fn the_admission_sizes_from_the_admitted_material_count() {
    let admission = source("src/scene_description.rs");
    assert!(
        admission.contains("pub struct SceneProgram"),
        "the generalized admission surface exists"
    );
    let reflection = source("src/vulkan/passes/reflection_draw.rs");
    assert!(
        reflection.contains("material_count * slots"),
        "the reflected set family sizes its pool and sets from the admitted \
         material count, not a compiled six"
    );
}

/// WITNESS (the uniform 256² RGBA8 extent — audit
/// scene_description.rs:732/:737 check every texture against the
/// single PROC_ALBEDO shape): texture dimensions must be PER ASSET
/// (rectangular extents admissible), with each asset's G5 role
/// carried beside its bytes. Red at base: the only texture input is
/// the uniform procedural set.
#[test]
fn texture_dimensions_are_per_asset() {
    let admission = source("src/scene_description.rs");
    assert!(
        admission.contains("pub struct TextureAsset"),
        "the per-asset texture input exists (bytes + extent + role)"
    );
    assert!(
        admission.contains("extent: TextureExtent"),
        "the asset carries its OWN typed extent — rectangular shapes admissible"
    );
    assert!(
        admission.contains("role: TextureRole"),
        "the asset carries its G5 role (the plan_texture_upload wiring surface)"
    );
}

/// WITNESS (the one-scene-per-lifetime limit — audit
/// scene_description.rs:838 and context.rs:659 refuse a second
/// attachment for the renderer's whole lifetime): scene replacement
/// must be a GENERATION CONTRACT — a new generation publishes only
/// AFTER its uploads and bindings are ready, the previous retires
/// on its LAST submission fence, and its resources are retained
/// while pending captures need them (the existing attach quarantine
/// and allocation epoch machinery generalized). Red at base: no
/// publication/retirement surface exists — the refusal is the whole
/// contract.
#[test]
fn scene_generations_publish_after_uploads_and_retire_on_the_last_fence() {
    let admission = source("src/scene_description.rs");
    assert!(
        admission.contains("pub struct SceneLedger"),
        "the publication/retirement ledger exists (the R4 generation contract)"
    );
    assert!(
        admission.contains("pub struct SceneGeneration"),
        "a published scene carries a generation identity"
    );
}

// ═══════════════════ the GREEN reference pins ═══════════════════

/// The existing shape's baseline pin: the corner-authored
/// three-material description (both live scenes' shape — the corner
/// and the garage author exactly this table) validates. The
/// agreement check this lane adds must keep it valid: each
/// reflected range IS its material's own draw range in every live
/// authoring.
#[test]
fn the_existing_corner_shaped_description_still_validates() {
    corner_shaped_scene()
        .validate()
        .expect("the corner/garage shape admits unchanged");
}

/// The legacy attach boundary pin (the S6 disposition, unchanged by
/// this lane): the ATTACH path keeps its compile-time family shape
/// — a four-material legacy description refuses with the documented
/// pass-family refusal. The generalized admission (the red witness
/// above) is the data-model half; rebuilding the shadowed/skinned
/// set families against dynamic counts stays the flagged follow-up.
#[test]
fn the_legacy_attach_boundary_keeps_its_pass_family_refusal() {
    let mut scene = corner_shaped_scene();
    scene.materials.push(scene.materials[0]);
    scene.mesh.draws.push(scene.mesh.draws[2].clone());
    let error = scene
        .validate()
        .expect_err("four materials must keep refusing at the ATTACH boundary");
    let engine_renderer::RendererError::Vulkan(text) = &error else {
        panic!("the refusal is a Vulkan error: {error:?}");
    };
    assert!(
        text.contains("the pass families' descriptor sets are built for 3"),
        "the S6 boundary refusal is unchanged: {text}"
    );
}

/// The uniform-extent boundary pin (the attach path's documented
/// procedural contract, unchanged by this lane): a legacy
/// description whose textures are not the uniform 256² RGBA8 set
/// keeps its typed refusal — rectangular assets enter through the
/// GENERALIZED admission (the red witness above), not the legacy
/// attach path.
#[test]
fn the_legacy_attach_boundary_keeps_its_uniform_extent_refusal() {
    let mut scene = corner_shaped_scene();
    scene.textures.textures[2] = vec![0_u8; 128 * 256 * 4];
    let error = scene
        .validate()
        .expect_err("a rectangular texture must keep refusing at the LEGACY boundary");
    let engine_renderer::RendererError::Vulkan(text) = &error else {
        panic!("the refusal is a Vulkan error: {error:?}");
    };
    assert!(
        text.contains("the procedural albedo contract"),
        "the uniform-extent refusal is unchanged: {text}"
    );
}

/// The G5 grandfather pin (D-G5-1, the wiring surface this lane
/// consumes): the procedural set's plan is exactly what corner.rs
/// uploads today — LINEAR data, the UNORM view format, ONE mip
/// level, NEAREST filtering — so the existing scenes' device
/// behavior (every capture/digest pin) is byte-identical through
/// the unchanged procedural path.
#[test]
fn the_procedural_grandfather_plan_is_what_the_attach_path_consumes() {
    let plan = engine_renderer::textures::plan_texture_upload(
        TextureRole::ProceduralSceneAlbedo,
        (256, 256),
    );
    assert_eq!(plan.semantics, ColorSemantics::LinearData);
    // L3k: same-bit comparison via as_raw (the established ffi-type
    // pattern).
    assert_eq!(plan.format.as_raw(), Format::R8G8B8A8_UNORM.as_raw());
    assert_eq!(plan.mip_levels, 1);
    assert_eq!(plan.filtering, AssetSamplerPolicy::Nearest);
    // The authored-material role beside it (the WorldMaterial half
    // of the wiring): sRGB semantics, the _SRGB decode view, the
    // offline chain, trilinear.
    let authored =
        engine_renderer::textures::plan_texture_upload(TextureRole::WorldMaterial, (256, 256));
    assert_eq!(authored.semantics, ColorSemantics::Srgb);
    assert_eq!(authored.format.as_raw(), Format::R8G8B8A8_SRGB.as_raw());
    assert_eq!(authored.mip_levels, 9);
    assert_eq!(authored.filtering, AssetSamplerPolicy::Trilinear);
}

/// A GREEN helper retained for the fix-side battery: the fixture's
/// reflected ranges are exactly the materials' own draw ranges (the
/// agreement shape every live scene authors). Compiles green at the
/// base and pins the witness fixture's coherence.
#[test]
fn the_fixture_authors_the_agreement_shape() {
    let scene = corner_shaped_scene();
    let draws: &[Range<u32>] = scene.mesh.draws.as_slice();
    assert_eq!(scene.ground.reflected[0], draws[1]);
    assert_eq!(scene.ground.reflected[1], draws[2]);
    assert_eq!(scene.ground.receiver, draws[0]);
}
