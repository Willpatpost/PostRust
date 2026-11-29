//! The G8 resource-growth witnesses (review-audit R10 + G4's flagged
//! F-3 follow-up, lane `ee/review-g8` @ base `726a573`): keep
//! resource growth and upload batch size off the critical frame
//! path, and wire the landed `SceneLedger` retirement contract into
//! `Renderer::attach_scene`.
//!
//! THE WITNESS DISCIPLINE (per the campaign rule: red first,
//! committed before the fix). Every witness below is a RUNTIME
//! witness that compiles at the literal base `726a573` and FAILS
//! there — either a source-verified contract (the G4/G5 pattern for
//! surfaces that do not exist at the base: read the real source
//! files and assert the DESIRED contract's presence, each doc naming
//! the base's held answer) or a behavioral witness over the base's
//! own public API showing the defect's shape. The last section is
//! the GREEN reference pins: the landed pure contracts this lane
//! CONSUMES (G4's `SceneLedger`), pinned here so the integration
//! witness is independent of the crate's private test module — they
//! pass at the base and must keep passing after the fix.
//!
//! The audit's own words (R10, `project-review-rendering.md`):
//! region, instance and pose growth each call the device-wide idle
//! helper independently; scene attachment enqueues mesh plus every
//! albedo into ONE staging batch; the pool has a 64 MiB cap and
//! refuses a batch beyond it, so several individually admissible
//! resources can jointly exceed the configured staging footprint.
//! The change: plan growth once for all affected arenas and reserve
//! from scene counts where possible; version backing buffers and
//! their descriptor sets, each slot adopting the new generation when
//! safe, the old backing retiring after its last referencing fence;
//! bound old-plus-new memory and handle pressure explicitly; split
//! asset uploads into bounded chunks, aggregate their tickets and
//! publish only after all chunks succeed; tile a texture larger than
//! a staging chunk on row/block boundaries; retain the retry and
//! quarantine guarantees.

use engine_renderer::lit_mesh::mesh_from_boxes;
use engine_renderer::lit_scene::materials;
use engine_renderer::proc_texture::{ProcTextureSet, TEXTURE_COUNT, procedural_texture};
use engine_renderer::{
    GroundRoles, PASS_FAMILY_MATERIAL_COUNT, SceneBounds, SceneDescription, SceneGeneration,
    SceneLedger, SceneMesh,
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

// ═══════════════════ the RED witnesses ═══════════════════

/// WITNESS (audit R10, first change item — "plan growth once for all
/// affected arenas"): the three frame arenas' growth (region
/// `pipelines.rs:486`, instance `proxy_draw.rs:622`, pose
/// `skinned_draw.rs:293` at the audit's SHA) must be planned ONCE
/// per frame by a pure model, and the idle-needing tiers must share
/// ONE coordination window instead of each calling the device-wide
/// idle helper independently. Red at base `726a573`: no growth-plan
/// model exists (`src/resource_growth.rs` is absent), the ensure
/// ladder contains no `GrowthWindow`, and each growth site calls
/// `device_idle` on its own.
#[test]
fn growth_is_planned_once_for_all_three_arenas() {
    let model = source("src/resource_growth.rs");
    assert!(
        model.contains("pub fn plan_frame_arenas("),
        "the pure growth-plan model exists (one plan for region, instance and pose)"
    );
    let pipelines = source("src/vulkan/pipelines.rs");
    assert!(
        pipelines.contains("GrowthWindow"),
        "the ensure ladder coordinates the arenas' growth through ONE shared window"
    );
    assert!(
        pipelines.contains("plan_frame_arenas("),
        "the frame-path ensure ladder consults the pure plan (targets derived once)"
    );
}

/// WITNESS (audit R10, second change item — "version backing
/// buffers... each slot adopts the new generation when safe; retire
/// the old backing after its last referencing fence"): the region and
/// instance arenas' growth must NOT destroy the old backing behind a
/// device-wide idle — the old backing is RETAINED as a retiring
/// generation, each frame slot adopts it after its own fence wait
/// (Phase 3 of the frame flow), and the retirement reaps only when
/// every slot adopted. Red at base: both growth sites destroy the old
/// buffer immediately behind `device_idle` (the audit's exact
/// complaint), no `retiring` state exists, and the frame flow has no
/// slot-fence adoption hook.
#[test]
fn region_and_instance_growth_retire_after_the_last_referencing_fence() {
    let proxy = source("src/vulkan/passes/proxy_draw.rs");
    assert!(
        proxy.contains("retiring"),
        "the instance carve keeps its replaced backing as a RETIRING generation (versioned)"
    );
    let pipelines = source("src/vulkan/pipelines.rs");
    assert!(
        pipelines.contains("retiring"),
        "the region carve keeps its replaced backing as a RETIRING generation (versioned)"
    );
    let frame = source("src/vulkan/frame.rs");
    assert!(
        frame.contains("note_slot_fence_waited"),
        "the frame flow's slot-fence wait (Phase 3) adopts the retiring generations — \
         the per-slot adoption the audit names"
    );
    let model = source("src/resource_growth.rs");
    assert!(
        model.contains("pub struct VersionedBackings"),
        "the versioned-backing retirement model exists (the pure contract)"
    );
}

/// WITNESS (audit R10, third change item — "bound old-plus-new
/// memory and handle pressure explicitly"): the retirement registry
/// bounds the transient old+new residency and REFUSES typed when a
/// growth would exceed it (the refusal/quarantine vocabulary, never a
/// silent stall and never unbounded growth). Red at base: no
/// pressure vocabulary exists anywhere in the growth path.
#[test]
fn old_plus_new_memory_is_bounded_with_a_typed_refusal() {
    let model = source("src/resource_growth.rs");
    assert!(
        model.contains("PressureRefused"),
        "the growth model's pressure refusal is TYPED (old+new bytes against the bound)"
    );
    assert!(
        model.contains("pub fn resident_bytes"),
        "the registry's old+new residency is observable (the bound's currency)"
    );
}

/// WITNESS (audit R10, fourth change item — "split asset uploads into
/// bounded chunks, aggregate their tickets and publish only after all
/// chunks succeed"): an asset set whose JOINT staging demand exceeds
/// the pool's 64 MiB cap (several individually admissible resources —
/// the audit's exact scenario, refused `StagingCapacity` at base)
/// must upload through bounded chunks with an aggregated ticket set.
/// Red at base: the pool has no chunk budget, no ticket aggregate,
/// and corner.rs enqueues mesh plus every albedo into ONE batch.
#[test]
fn jointly_admissible_assets_chunk_under_the_staging_cap() {
    let staging = source("src/vulkan/staging.rs");
    assert!(
        staging.contains("STAGING_CHUNK_BUDGET_BYTES"),
        "the staging pool defines a per-chunk budget below the cap"
    );
    assert!(
        staging.contains("UploadTicketAggregate"),
        "the flushed batches' tickets aggregate (the publish gate's identity)"
    );
    let corner = source("src/vulkan/passes/corner.rs");
    assert!(
        corner.contains("plan_upload_chunks("),
        "the attach build plans its chunks through the pure model before staging"
    );
}

/// WITNESS (audit R10, fifth change item — "handle a single texture
/// larger than a staging chunk by tiling copies on row/block
/// boundaries"): a texture bigger than a staging chunk must tile its
/// copies on row boundaries (pure arithmetic, differentially
/// testable against the linear copy). Red at base: no tiling math
/// exists — a texture larger than the pool cap refuses the whole
/// attach.
#[test]
fn oversized_texture_uploads_tile_on_row_boundaries() {
    let model = source("src/resource_growth.rs");
    assert!(
        model.contains("pub fn plan_tiled_copies("),
        "the tiling math exists as a pure, differentially testable function"
    );
    let staging = source("src/vulkan/staging.rs");
    assert!(
        staging.contains("TiledTextureCopy"),
        "the replay log carries tiled texture copies (image offsets on row boundaries)"
    );
}

/// WITNESS (audit R10, first item's second half — "reserve from scene
/// counts where possible"): the attach build knows the scene's counts
/// up front (the mesh bytes and every albedo's bytes), so the staging
/// backing reserves ONCE from that total instead of growing per
/// staged item. Red at base: `StagingBatch` has no reserve and the
/// corner build grows the backing item by item.
#[test]
fn scene_counts_reserve_the_staging_backing_once() {
    let staging = source("src/vulkan/staging.rs");
    assert!(
        staging.contains("fn reserve("),
        "the staging batch reserves the backing for a known total up front"
    );
    let corner = source("src/vulkan/passes/corner.rs");
    assert!(
        corner.contains(".reserve("),
        "the attach build reserves from the description's counts before staging"
    );
}

/// WITNESS (G4's flagged F-3 follow-up — the landed `SceneLedger`'s
/// retirement half wired into the attach transaction): the FIRST
/// attach and every REPLACEMENT drive the ledger — `begin_replacement`
/// mints the generation, a failed upload `abandon`s it (the number
/// burns, the live generation never displaced), and the publication
/// moves behind the drain. Red at base: `renderer.rs` contains no
/// `SceneLedger` at all — the one-scene-per-renderer refusal is the
/// whole contract (the G4 report's F-3 flag).
#[test]
fn the_attach_transaction_wires_the_scene_ledger() {
    let renderer = source("src/renderer.rs");
    assert!(
        renderer.contains("SceneLedger"),
        "the renderer owns a SceneLedger (the landed contract, wired)"
    );
    assert!(
        renderer.contains("begin_replacement("),
        "the attach begins a ledger generation (first attach and replacement alike)"
    );
    assert!(
        renderer.contains("abandon_upload("),
        "a failed upload abandons its generation — the number burns, the retry mints fresh"
    );
}

/// WITNESS (G4's F-3 — "the corner pipeline group's release-on-
/// retirement and the context's live-scene swap"): a second attach on
/// a renderer whose scene-binding pass families have not been built
/// (no scene-backed frame drew yet) must SWAP the live scene — the
/// old generation retiring after its LAST submission fence (the frame
/// slots that drew it), its corner pipeline group and resources
/// released only then. Red at base: the context refuses any second
/// attachment for the renderer's whole lifetime and `attach_scene`
/// has no retirement arm at all.
#[test]
fn the_live_scene_swap_retires_the_old_generation_on_its_last_fence() {
    let renderer = source("src/renderer.rs");
    assert!(
        renderer.contains("signal_last_fence("),
        "the retirement reports the old generation's last fence (the ledger's gate)"
    );
    assert!(
        renderer.contains("scene_binding_families_live"),
        "the swap gates on the scene-binding pass families (the honest F-2 boundary)"
    );
    let context = source("src/vulkan/context.rs");
    assert!(
        context.contains("take_live_scene("),
        "the context's live-scene swap exists (the old scene held out for retirement)"
    );
    assert!(
        context.contains("restore_live_scene("),
        "the swap's abort arm restores the live scene (the failed upload never displaces it)"
    );
    let frame = source("src/vulkan/frame.rs");
    assert!(
        frame.contains("scene_stamps"),
        "the frame flow stamps which scene generation each slot's submission drew — \
         the last-referencing-fence proof"
    );
}

// ═══════════════════ the GREEN reference pins ═══════════════════

/// The landed ledger contract this lane CONSUMES (G4, pinned green at
/// the base and after): publication is refused until the uploads and
/// bindings are ready, and a replacement cannot begin while another's
/// upload is in flight.
#[test]
fn the_ledger_pure_contract_stands() {
    let mut ledger = SceneLedger::new();
    let first = ledger
        .begin_replacement()
        .expect("the first generation mints");
    assert_eq!(first, SceneGeneration::FIRST);
    ledger
        .publish(first, false)
        .expect_err("an unready generation never publishes (the drain-before-publish rule)");
    ledger
        .publish(first, true)
        .expect("a ready generation publishes");
    // A LIVE generation does not block the replacement's begin (the
    // swap's whole point); a second begin while the replacement's
    // upload is still UPLOADING refuses — the in-flight rule.
    let second = ledger
        .begin_replacement()
        .expect("the replacement begins while the live generation stays");
    ledger
        .begin_replacement()
        .expect_err("an in-flight replacement upload refuses a second begin");
    assert_eq!(ledger.live(), Some(first), "exactly one live generation");
    ledger.abandon_upload(second).expect("cleanup");
}

/// The landed retirement ordering (G4, pinned green): publishing the
/// second generation retires the first; the reaper releases it only
/// after its last fence signaled AND its pending captures completed —
/// both orderings (reap before the fence → nothing; after → the
/// generation).
#[test]
fn the_ledger_retirement_ordering_stands() {
    let mut ledger = SceneLedger::new();
    let first = ledger.begin_replacement().expect("mint");
    ledger.publish(first, true).expect("publish");
    let second = ledger.begin_replacement().expect("the replacement mints");
    ledger
        .publish(second, true)
        .expect("the replacement publishes");
    assert!(
        ledger.reap().is_empty(),
        "the retiring generation stays while its last fence is unsignaled"
    );
    ledger
        .signal_last_fence(first)
        .expect("the fence report is typed");
    assert_eq!(
        ledger.reap(),
        vec![first],
        "the retiring generation releases after its last fence"
    );
    assert_eq!(
        ledger.live(),
        Some(second),
        "exactly one live generation remains"
    );
}

/// The landed burn semantics (G4, pinned green): an abandoned upload
/// burns its number — the retry mints FRESH, never reuses.
#[test]
fn scene_generations_burn_on_abandon() {
    let mut ledger = SceneLedger::new();
    let first = ledger.begin_replacement().expect("mint");
    ledger
        .abandon_upload(first)
        .expect("the failed upload burns");
    let retry = ledger.begin_replacement().expect("the retry mints fresh");
    assert_eq!(
        retry,
        SceneGeneration::FIRST.next(),
        "the abandoned number is never reused"
    );
    assert_eq!(
        ledger.live(),
        None,
        "no generation published — the failed upload displaced nothing"
    );
    // The reference control: the corner-shaped description still
    // validates whole (the admission contract the wired transaction
    // stands on).
    let control = corner_shaped_scene();
    control
        .validate()
        .expect("the corner-shaped baseline admits unchanged");
    assert!(!control.mesh.draws.is_empty());
}
