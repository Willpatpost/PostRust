//! E8 — stop rebuilding static encounter geometry on every presented
//! frame: the application-level witnesses over the encounter's
//! presentation seam (`encounter_frame::EncounterFrame`). Pure CPU,
//! no shell or renderer: the audit's finding — the encounter clears
//! its world vertex list and re-expands every static courtyard box
//! and rotated cover piece into triangles on EVERY presented frame,
//! so the vertex generation stays proportional to static scene size
//! — made countable through the frame builder's own public data
//! (the retained static architecture's regeneration counter), then
//! differentials: the retained range byte-identical to the unchanged
//! recompute path, the dynamic streams unchanged and independent of
//! the static scale, and the submission accounting (bytes submitted,
//! structural draw calls, the static/dynamic split) the measurement
//! harness records.
//!
//! Presentation-only (the E10 headless configuration never builds
//! this file — the static architecture and the frame adapter are
//! `presentation`-gated with the renderer edge they ride).
#![cfg(feature = "presentation")]

use std::time::Instant;

use engine_core::{CameraMode, MoveIntent};
use engine_renderer::overlay::OverlayVertex;
use engine_renderer::scene::SceneVertex;
use engine_renderer::{RegionStatics, VERTICES_PER_TRIANGLE};
use engine_slice::encounter_demo::{
    ENCOUNTER_BOXES, EncounterConfig, EncounterDemo, EncounterPhase, StaticArchitecture,
    build_encounter_vertices_into, encounter_config,
};
use engine_slice::encounter_frame::{EncounterFrame, assemble_dynamic_batch, assemble_world_batch};
use engine_slice::math::percentile;

/// The benchmark's window (the presentation battery's own extent).
const EXTENT: (u32, u32) = (1280, 720);

/// The authored static architecture's vertex count — the audit's
/// proportionality axis, hand-computed from the authored tables (the
/// F2 rule: an independent literal, never derived from the builder
/// under test): 7 courtyard boxes × 36 vertices (six faces, two
/// triangles each) + 2 rotated cover pieces × 36 + 222 floor-marking
/// vertices (7 x-lane strips + 6 z-lane strips + 2 activation lines
/// × 12 segments, six vertices per strip).
const AUTHORED_STATIC_VERTICES: usize = 7 * 36 + 2 * 36 + 222;

/// One authored box's expansion (six faces × two triangles).
const VERTICES_PER_BOX: usize = 36;

/// A fixture encounter with `count` adversaries, third person, walked
/// across the first activation line so the fight is live (the HUD
/// carries real content and the adversary bodies are awake — the
/// dynamic stream in its presented shape).
fn third_person_active(count: usize) -> EncounterDemo {
    let mut demo = EncounterDemo::new_with_config(EncounterConfig {
        adversary_count: count,
        wave1_count: count,
        ..encounter_config()
    });
    demo.driver.state_mut().camera_mode = CameraMode::ThirdPerson;
    let forward = MoveIntent {
        forward: 1,
        ..MoveIntent::default()
    };
    for _ in 0..600 {
        if demo.encounter.phase == EncounterPhase::Active {
            break;
        }
        demo.tick(forward, false);
    }
    assert_eq!(
        demo.encounter.phase,
        EncounterPhase::Active,
        "the fixture never reached the live fight"
    );
    demo
}

/// THE WITNESS (E8's defect shape, countable): the base presentation
/// re-expanded the whole static architecture — the courtyard boxes,
/// the rotated cover pieces, the floor markings — on EVERY presented
/// frame (60 frames ⇒ 60 × the static size in regenerated vertices;
/// the audit's "vertex generation proportional to static scene size
/// on every frame"). The retained static architecture regenerates
/// the range EXACTLY ONCE per frame builder, and the regeneration
/// counter — the frame builder's own public data — stays flat as
/// more frames present.
#[test]
fn static_architecture_regenerates_once_not_per_presented_frame() {
    let demo = third_person_active(4);
    let mut frame = EncounterFrame::default();
    for _ in 0..60 {
        frame.prepare(&demo, EXTENT);
    }
    let statics = frame.static_architecture();
    assert_eq!(
        statics.vertices(),
        AUTHORED_STATIC_VERTICES,
        "the authored static architecture's size (the proportionality axis)"
    );
    assert_eq!(
        statics.regenerated_vertices(),
        AUTHORED_STATIC_VERTICES as u64,
        "60 presented frames regenerated the static range EXACTLY ONCE — \
         the base shape re-expanded it per frame (60 × {} vertices)",
        AUTHORED_STATIC_VERTICES
    );
    // The counter stays flat as more frames present.
    for _ in 0..30 {
        frame.prepare(&demo, EXTENT);
    }
    assert_eq!(
        frame.static_architecture().regenerated_vertices(),
        AUTHORED_STATIC_VERTICES as u64
    );
    // A SECOND builder regenerates its own range exactly once (the
    // retention is per builder — no hidden shared state).
    let mut second = EncounterFrame::default();
    second.prepare_base(&demo, EXTENT);
    second.prepare(&demo, EXTENT);
    assert_eq!(
        second.static_architecture().regenerated_vertices(),
        AUTHORED_STATIC_VERTICES as u64
    );
}

/// THE DIFFERENTIAL (the retention's purity bar, §3.1 edition): the
/// retained static range is byte-identical to the recompute, and the
/// RESIDENT route's [statics ‖ dynamic] split carries exactly the
/// legacy interleaved batch's geometry. The oracle is the UNCHANGED
/// legacy builder — `build_encounter_vertices_into` and
/// `assemble_world_batch`, still regenerating per call by design —
/// so the statics-from-cache retention and the
/// statics-from-resident-range split are both proven
/// vertex-for-vertex against the statics-from-constants assembly
/// (the composite batch-order form is the triangle-set witness
/// below; the byte-identity here is per segment and at the harness's
/// synthetic static scales).
#[test]
fn retained_static_range_is_byte_identical_to_the_recompute() {
    let demo = third_person_active(4);
    // The oracle: the legacy path, regenerating per call (box_proxy
    // = true, no markings — the base shape).
    let mut oracle = Vec::new();
    build_encounter_vertices_into(&mut oracle, &demo);
    let mut frame = EncounterFrame::default();
    frame.prepare_base(&demo, EXTENT);
    // The resident split against the same oracle: the legacy batch
    // IS the retained statics interleaved with the frame's own
    // dynamic-only batch — the statics' three segments equal the
    // oracle's corresponding slices, the dynamics equal the rest.
    let statics = frame.static_architecture();
    assert_eq!(
        &oracle[..statics.boxes().len()],
        statics.boxes(),
        "the oracle's leading segment is the retained boxes"
    );
    let cover_start = oracle.len() - statics.cover().len();
    assert_eq!(
        &oracle[cover_start..],
        statics.cover(),
        "the oracle's trailing static segment is the retained cover"
    );
    assert_eq!(
        &oracle[statics.boxes().len()..cover_start],
        frame.world_vertices(),
        "the oracle's interleaved dynamic segment is the frame's \
         dynamic-only world batch, byte-for-byte"
    );
    // Segment differential: a freshly regenerated architecture is
    // byte-identical to the retained one (the cache never drifts).
    let mut fresh = StaticArchitecture::default();
    fresh.regenerate();
    assert_eq!(fresh.boxes(), statics.boxes());
    assert_eq!(fresh.cover(), statics.cover());
    assert_eq!(fresh.markings(), statics.markings());
    // Scaled differential: at every synthetic static scale, the
    // once-built assembly equals the per-frame-recomputed assembly
    // (the audit's before shape) byte for byte — the cache is a pure
    // retention, never a reordering or re-derivation.
    for extra in [0usize, 9, 60, 240] {
        let mut statics = StaticArchitecture::default();
        statics.regenerate_scaled(extra);
        let mut cached = Vec::new();
        assemble_world_batch(&statics, &demo, false, &mut cached);
        cached.extend_from_slice(statics.markings());
        statics.regenerate_scaled(extra); // the before shape: regenerate EVERY frame
        let mut recomputed = Vec::new();
        assemble_world_batch(&statics, &demo, false, &mut recomputed);
        recomputed.extend_from_slice(statics.markings());
        assert_eq!(cached, recomputed, "static scale +{extra} boxes");
    }
}

/// THE DYNAMIC DIFFERENTIAL: the actor stream is unchanged by the
/// cache and independent of the static scale — the audit's
/// "keeping actor/effect/foreground streams dynamic". The dynamic
/// expansion (the adversary bodies, one authored box each) carries
/// exactly the same vertices at every static scale, and the real
/// frame's world batch (DYNAMIC-ONLY since §3.1) is exactly that
/// same dynamic count (base-only: no markings in the batch, no
/// visuals — the split is exact).
#[test]
fn dynamic_stream_is_unchanged_and_independent_of_static_scale() {
    let demo = third_person_active(4);
    let mut world = Vec::new();
    assemble_dynamic_batch(&demo, false, &mut world);
    let dynamic = world.len();
    assert_eq!(
        dynamic,
        4 * VERTICES_PER_BOX,
        "four adversary bodies, one authored box each"
    );
    // The dynamic count is independent of the static scale, and the
    // static segment grows by exactly one box expansion per extra.
    let mut statics = StaticArchitecture::default();
    for extra in [9usize, 60, 240] {
        statics.regenerate_scaled(extra);
        let mut scaled = Vec::new();
        assemble_world_batch(&statics, &demo, false, &mut scaled);
        assert_eq!(
            scaled.len() - statics.boxes().len() - statics.cover().len(),
            dynamic,
            "static scale +{extra} leaves the dynamic stream untouched"
        );
        assert_eq!(
            statics.boxes().len(),
            (ENCOUNTER_BOXES.len() + extra) * VERTICES_PER_BOX
        );
    }
    // The real frame's accounting carries the same split since §3.1:
    // the world batch is DYNAMIC-ONLY — the four adversary bodies
    // AND the third-person player proxy (the base-only reference
    // workload draws the proxy box; the full presentation replaces
    // it with the operator mesh) — while the RESIDENT range carries
    // the whole static architecture (markings included).
    statics.regenerate();
    let mut frame = EncounterFrame::default();
    frame.prepare_base(&demo, EXTENT);
    let accounting = frame.submission_accounting();
    assert_eq!(
        accounting.world_vertices,
        dynamic + VERTICES_PER_BOX,
        "the adversary bodies plus the third-person player proxy — \
         the world batch carries NO static vertices"
    );
    assert_eq!(
        accounting.static_vertices, AUTHORED_STATIC_VERTICES,
        "the resident range carries the whole architecture, markings \
         included (the range is attached once, whole)"
    );
    // The full frame's dynamic stream is the same shape plus the
    // visuals' world geometry.
    frame.prepare(&demo, EXTENT);
    let full = frame.submission_accounting();
    assert_eq!(full.static_vertices, AUTHORED_STATIC_VERTICES);
    assert_eq!(
        full.dynamic_vertices,
        full.world_vertices + full.foreground_vertices
    );
    assert!(full.world_vertices >= accounting.world_vertices);
}

/// THE ACCOUNTING PROBE: bytes submitted and draw calls, counted
/// from the frame builder's own data. Since §3.1 the region pass
/// draws the RESIDENT statics (one draw), the dynamic world batch
/// and the foreground layer as one draw each, and the overlay pass
/// one (the recorder's exact non-empty conditions), so the
/// structural draw-call count is 3 for a third-person frame (the
/// viewmodel rides the world batch; the foreground layer is empty),
/// 4 for first person (the viewmodel rides the foreground layer),
/// and 2 for the base-only reference workload (no HUD).
#[test]
fn submission_accounting_reports_bytes_and_structural_draw_calls() {
    let demo = third_person_active(4);
    let mut frame = EncounterFrame::default();
    frame.prepare(&demo, EXTENT);
    let third = frame.submission_accounting();
    assert_eq!(third.foreground_vertices, 0, "third person rides the world");
    assert!(third.hud_vertices > 0, "the live fight carries HUD content");
    assert_eq!(third.draw_calls, 3, "resident statics + world + HUD");
    assert_eq!(
        third.bytes,
        (third.world_vertices + third.foreground_vertices) * std::mem::size_of::<SceneVertex>()
            + third.hud_vertices * std::mem::size_of::<OverlayVertex>()
    );
    assert_eq!(
        third.static_vertices, AUTHORED_STATIC_VERTICES,
        "the resident range carries the whole retained static architecture"
    );

    // First person: the viewmodel rides the FOREGROUND layer.
    let mut first = third_person_active(4);
    first.driver.state_mut().camera_mode = CameraMode::FirstPerson;
    let mut first_frame = EncounterFrame::default();
    first_frame.prepare(&first, EXTENT);
    let fp = first_frame.submission_accounting();
    assert!(
        fp.foreground_vertices > 0,
        "first person owns the foreground"
    );
    assert_eq!(
        fp.draw_calls, 4,
        "resident statics + world + foreground + HUD"
    );

    // Base-only: no visuals, no HUD — the resident draw plus one
    // world draw.
    let base = third_person_active(4);
    let mut base_frame = EncounterFrame::default();
    base_frame.prepare_base(&base, EXTENT);
    let bo = base_frame.submission_accounting();
    assert_eq!(bo.hud_vertices, 0);
    assert_eq!(bo.foreground_vertices, 0);
    assert_eq!(bo.draw_calls, 2, "the arena-only reference workload");
}

/// §3.1's CONTRACT WITNESS: the encounter's unlit vertex-colored
/// statics — per-vertex-colored `SceneVertex` geometry through the
/// region pipeline — ADMIT through the scene contract's typed
/// unlit-material kind ([`RegionStatics::admit`]), the same
/// admission discipline every other kind carries (a refusal builds
/// nothing). At the base the kind did not exist: the contract
/// admitted lit textured Blinn-Phong `LitVertex` meshes only, so
/// the encounter's statics were NOT EXPRESSIBLE in the admitted
/// form (the E8 lane's flag — the reason the statics rode the
/// per-frame world-layer copy). The witness pins the honest
/// content's admission AND the refusal teeth on the encounter's own
/// geometry (the admission validates the kind like every other,
/// never a bypass).
#[test]
fn region_statics_admit_through_the_typed_scene_contract() {
    let demo = third_person_active(4);
    let mut frame = EncounterFrame::default();
    frame.prepare(&demo, EXTENT);
    let description = frame.static_architecture().region_statics();
    let admitted = description
        .admit()
        .expect("the encounter's authored statics are valid unlit content");
    assert_eq!(
        admitted.vertex_count(),
        AUTHORED_STATIC_VERTICES as u32,
        "the whole retained architecture: boxes + cover + markings"
    );
    assert_eq!(
        admitted.byte_len(),
        AUTHORED_STATIC_VERTICES as u64 * std::mem::size_of::<SceneVertex>() as u64,
        "13,104 bytes at the authored scale — the one-time upload size"
    );
    // The admitted range is the architecture's three segments in
    // their authored batch order (boxes ‖ cover ‖ markings) — the
    // same vertices the legacy interleaved batch carried, so the
    // resident route draws the authored geometry, never a
    // re-derivation.
    let statics = frame.static_architecture();
    let mut expected = Vec::new();
    expected.extend_from_slice(statics.boxes());
    expected.extend_from_slice(statics.cover());
    expected.extend_from_slice(statics.markings());
    assert_eq!(admitted.vertices(), expected.as_slice());
    assert_eq!(admitted.vertices(), description.vertices());
    // THE REFUSAL TEETH (the admission validates like every other
    // kind): a ragged tail refuses (the range draws as ONE
    // nonindexed triangle-list draw — a count off a primitive
    // boundary would assemble an incomplete trailing triangle),
    // and a nonfinite component refuses (the region vertex shader
    // does view-projection arithmetic on the position; the color
    // writes the framebuffer).
    let mut ragged = description.vertices().to_vec();
    ragged.push(ragged[0]);
    let ragged_refusal = RegionStatics { vertices: ragged }
        .admit()
        .expect_err("a ragged tail refuses admission");
    assert!(
        ragged_refusal.to_string().contains("triangle"),
        "the ragged-tail refusal names the primitive boundary: {ragged_refusal}"
    );
    let mut nonfinite = description.vertices().to_vec();
    nonfinite[0].col[1] = f32::NAN;
    let nonfinite_refusal = RegionStatics {
        vertices: nonfinite,
    }
    .admit()
    .expect_err("a nonfinite color refuses admission");
    assert!(
        nonfinite_refusal.to_string().contains("finite"),
        "the nonfinite refusal names the domain: {nonfinite_refusal}"
    );
    let empty_refusal = RegionStatics {
        vertices: Vec::new(),
    }
    .admit()
    .expect_err("an empty range refuses admission (author no attach)");
    assert!(
        empty_refusal.to_string().contains("empty"),
        "the empty refusal names the unattached case: {empty_refusal}"
    );
}

/// §3.1's UPLOAD-COUNT WITNESS: the statics LEAVE the per-frame
/// world-layer copy ENTIRELY. At the base every presented frame's
/// world batch carried the whole static architecture — 546 vertices,
/// 13,104 bytes PER FRAME (measured at the base tree: the
/// third-person full frame world=3,882 = 546 static + 3,336 dynamic,
/// bytes=104,112; 60 frames carried 786,240 static bytes) — through
/// the per-frame mapped-buffer copy `render_layers` performs. Under
/// the resident route the world batch is DYNAMIC-ONLY, the statics'
/// byte contribution appears ONCE at attach (the admitted range's
/// 13,104 bytes — `resident_static_bytes`) and never again in any
/// frame's submitted bytes, and the structural draw-call count gains
/// exactly the one resident draw.
#[test]
fn statics_leave_the_per_frame_batch_entirely() {
    let demo = third_person_active(4);
    let mut frame = EncounterFrame::default();
    for _ in 0..60 {
        frame.prepare(&demo, EXTENT);
    }
    let accounting = frame.submission_accounting();
    assert_eq!(
        accounting.static_vertices, AUTHORED_STATIC_VERTICES,
        "the resident range carries the whole static architecture"
    );
    assert_eq!(
        accounting.world_vertices,
        accounting.dynamic_vertices - accounting.foreground_vertices,
        "the world batch is DYNAMIC-ONLY — zero static vertices ride \
         the per-frame copy"
    );
    assert_eq!(
        accounting.bytes,
        (accounting.world_vertices + accounting.foreground_vertices)
            * std::mem::size_of::<SceneVertex>()
            + accounting.hud_vertices * std::mem::size_of::<OverlayVertex>(),
        "the per-frame submitted bytes are the dynamic layers plus the \
         HUD — the statics' 13,104 appear in NO frame's bytes"
    );
    assert_eq!(
        accounting.resident_static_bytes,
        AUTHORED_STATIC_VERTICES as u64 * std::mem::size_of::<SceneVertex>() as u64,
        "the statics' bytes appear ONCE — the resident range's upload \
         size, never a per-frame term"
    );
    // The measured drop: the base tree's third-person full frame
    // submitted 104,112 bytes (world 3,882); the resident route
    // submits the dynamic-only 3,336-vertex world — 13,104 bytes
    // fewer on EVERY frame.
    assert_eq!(
        accounting.world_vertices, 3_336,
        "the dynamic stream the base carried beside the statics"
    );
    assert_eq!(
        accounting.draw_calls, 3,
        "the resident statics draw + the dynamic world draw + the HUD draw"
    );
    // Base-only: the reference workload's world batch is the dynamic
    // bodies plus the proxy — the statics (markings included) draw
    // from the resident range, so the arena-only frame's submitted
    // bytes drop by the statics it carried at the base (12,096 ->
    // 4,320: world 504 -> 180).
    let mut base_frame = EncounterFrame::default();
    base_frame.prepare_base(&demo, EXTENT);
    let base = base_frame.submission_accounting();
    assert_eq!(base.world_vertices, 180);
    assert_eq!(
        base.bytes,
        180 * std::mem::size_of::<SceneVertex>(),
        "the arena-only frame submits ONLY its dynamic geometry"
    );
    assert_eq!(
        base.draw_calls, 2,
        "the resident statics draw + the dynamic world draw"
    );
}

/// §3.1's PIXEL-IDENTITY CPU HALF: the resident route draws the SAME
/// TRIANGLE SET as the byte-identical batch path. The legacy path
/// interleaved the static segments with the dynamic bodies (boxes,
/// bodies, cover, markings); the resident route draws the statics as
/// one leading range and the dynamics after — a reordering of
/// TRIANGLE-ALIGNED segments (every segment length is a multiple of
/// [`VERTICES_PER_TRIANGLE`]), so the triangle multiset is exactly
/// preserved. Every segment is opaque, depth-tested (LESS) with
/// depth write and backface-culled, and the only exactly-coplanar
/// pairs in the authored content are up-facing floor markings
/// against down-facing box bottoms (never rasterized from an above
/// camera) — so the depth buffer resolves the same image whatever
/// the intra-frame order. The device half of the bar is the
/// encounter framebuffer regression + the rig's fixed-camera compare.
#[test]
fn the_resident_route_draws_the_same_triangle_set_as_the_batch_path() {
    let demo = third_person_active(4);
    let mut frame = EncounterFrame::default();
    frame.prepare_base(&demo, EXTENT);
    // The batch path's oracle: the legacy interleaved assembly (the
    // unchanged `assemble_world_batch`) plus the trailing markings —
    // the exact vertex list the base tree submitted per frame.
    let statics = frame.static_architecture();
    let mut batch_path = Vec::new();
    assemble_world_batch(statics, &demo, true, &mut batch_path);
    batch_path.extend_from_slice(statics.markings());
    // The resident route: the statics as one range, the dynamics
    // after — the frame's own dynamic-only world batch plus the
    // admitted static range.
    let resident_statics = frame
        .static_architecture()
        .region_statics()
        .admit()
        .expect("the authored statics admit");
    let mut resident_route = resident_statics.vertices().to_vec();
    resident_route.extend_from_slice(frame.world_vertices());
    // Triangle multisets equal: chunk both into primitives (every
    // segment boundary is triangle-aligned, so no primitive straddles
    // the reordering) and compare sorted.
    let key = |vertices: &[SceneVertex]| {
        vertices
            .chunks(VERTICES_PER_TRIANGLE as usize)
            .map(|triangle| {
                let mut keys: Vec<[u32; 6]> = triangle
                    .iter()
                    .map(|vertex| {
                        let pos = vertex.pos.map(f32::to_bits);
                        let col = vertex.col.map(f32::to_bits);
                        [pos[0], pos[1], pos[2], col[0], col[1], col[2]]
                    })
                    .collect();
                keys.sort();
                keys
            })
            .collect::<Vec<_>>()
    };
    let mut from_batch = key(&batch_path);
    let mut from_resident = key(&resident_route);
    from_batch.sort();
    from_resident.sort();
    assert_eq!(
        from_batch.len(),
        (statics.vertices() + frame.world_vertices().len()) / VERTICES_PER_TRIANGLE as usize,
        "both routes draw the same primitive count"
    );
    assert_eq!(
        from_batch, from_resident,
        "the resident route's triangle multiset equals the batch \
         path's — the same geometry, only the segment order"
    );
}

/// E8's CPU measurement leg — the audit's recorded measurements:
/// bytes submitted, CPU preparation percentiles, and draw calls with
/// INDEPENDENTLY SCALED static and dynamic geometry. The static axis
/// scales the retained architecture with synthetic courtyard boxes
/// (the same expansion mechanism — `regenerate_scaled`); the dynamic
/// axis scales the adversary count through the encounter's own
/// config. For every (static × dynamic) row the leg times BOTH
/// shapes — BEFORE (the audit's defect: the static range regenerated
/// every frame) and AFTER (the retained range) — and records the
/// resident upload-once comparison (the static bytes that would
/// leave the per-frame batch entirely under the scene contract's
/// resident route; the encounter's unlit material is not yet
/// expressible there — the flagged engine-renderer follow-up).
///
/// RECORDED, NEVER GATED (the campaign rule): the percentile columns
/// are measurements, not assertions. Run explicitly:
/// `cargo test -p engine-slice --test encounter_static_range -- --ignored --nocapture`.
#[test]
#[ignore = "E8's CPU measurement leg: records the static/dynamic scaling table (bytes, CPU prep p50/p95, draw calls) — run explicitly with --ignored --nocapture"]
fn e8_cpu_measurement_scaling_table() {
    const WARMUP: usize = 60;
    const SAMPLES: usize = 240;
    println!(
        "E8 static-geometry CPU measurement | warmup {WARMUP} + samples {SAMPLES} per shape | \
         before = per-frame static regeneration (the audit's defect), after = retained static range"
    );
    println!(
        "row: adversaries x extra_static_boxes | static_bytes dynamic_vertices | \
         submitted_bytes(before=after) draw_calls | prep_ms_p50/p95 before -> after | \
         resident_comparison: per-frame dynamic-only bytes + one-time static bytes"
    );
    for adversaries in [4usize, 32, 128] {
        let demo = third_person_active(adversaries);
        for extra in [0usize, 60, 240] {
            // BEFORE: the static range regenerated on every frame.
            let mut statics = StaticArchitecture::default();
            let mut world = Vec::new();
            let mut before = Vec::with_capacity(SAMPLES);
            for frame_index in 0..WARMUP + SAMPLES {
                let start = Instant::now();
                statics.regenerate_scaled(extra);
                assemble_world_batch(&statics, &demo, false, &mut world);
                world.extend_from_slice(statics.markings());
                let ms = start.elapsed().as_secs_f64() * 1_000.0;
                if frame_index >= WARMUP {
                    before.push(ms);
                }
            }
            let before_regenerated = statics.regenerated_vertices();
            // AFTER: the range built once, then assembled per frame.
            statics.regenerate_scaled(extra);
            let static_bytes = statics.bytes();
            let static_vertices = statics.vertices();
            let mut after = Vec::with_capacity(SAMPLES);
            for frame_index in 0..WARMUP + SAMPLES {
                let start = Instant::now();
                assemble_world_batch(&statics, &demo, false, &mut world);
                world.extend_from_slice(statics.markings());
                let ms = start.elapsed().as_secs_f64() * 1_000.0;
                if frame_index >= WARMUP {
                    after.push(ms);
                }
            }
            let after_regenerated = statics.regenerated_vertices();
            let dynamic_vertices = world.len() - static_vertices;
            let submitted_bytes = world.len() * std::mem::size_of::<SceneVertex>();
            println!(
                "row: {adversaries} x +{extra} | static_bytes={static_bytes} \
                 dynamic_vertices={dynamic_vertices} | submitted_bytes={submitted_bytes} \
                 draw_calls=1(world) | prep_ms p50/p95 before {:.6}/{:.6} -> after {:.6}/{:.6} | \
                 regenerated before={before_regenerated} after={after_regenerated} | \
                 resident: per-frame {} bytes + one-time {static_bytes} bytes",
                percentile(&before, 0.50),
                percentile(&before, 0.95),
                percentile(&after, 0.50),
                percentile(&after, 0.95),
                dynamic_vertices * std::mem::size_of::<SceneVertex>(),
            );
        }
    }
    // The delivered end-to-end path: the real frame's own
    // preparation (camera, statics, dynamics, visuals, HUD) and its
    // submission accounting.
    let demo = third_person_active(4);
    let mut frame = EncounterFrame::default();
    let mut samples = Vec::with_capacity(SAMPLES);
    for frame_index in 0..WARMUP + SAMPLES {
        let start = Instant::now();
        frame.prepare(&demo, EXTENT);
        let ms = start.elapsed().as_secs_f64() * 1_000.0;
        if frame_index >= WARMUP {
            samples.push(ms);
        }
    }
    let accounting = frame.submission_accounting();
    println!(
        "real frame (4 adversaries, authored statics): prep_ms p50/p95 {:.6}/{:.6} | \
         world={} foreground={} hud={} static={} dynamic={} bytes={} draw_calls={}",
        percentile(&samples, 0.50),
        percentile(&samples, 0.95),
        accounting.world_vertices,
        accounting.foreground_vertices,
        accounting.hud_vertices,
        accounting.static_vertices,
        accounting.dynamic_vertices,
        accounting.bytes,
        accounting.draw_calls,
    );
    assert_eq!(
        frame.static_architecture().regenerated_vertices(),
        AUTHORED_STATIC_VERTICES as u64,
        "the real frame's static range regenerated exactly once across the leg"
    );
}
