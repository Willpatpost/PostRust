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
use engine_slice::encounter_demo::{
    ENCOUNTER_BOXES, EncounterConfig, EncounterDemo, EncounterPhase, StaticArchitecture,
    build_encounter_vertices_into, encounter_config,
};
use engine_slice::encounter_frame::{EncounterFrame, assemble_world_batch};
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

/// THE DIFFERENTIAL (the cache's purity bar): the retained static
/// range is byte-identical to the recompute. The oracle is the
/// UNCHANGED legacy builder — `build_encounter_vertices_into`, the
/// playable seam's path, which still regenerates per call by design
/// (box_proxy = true, no markings) — and the composite check runs
/// through the frame's own assembled batch at the same box-proxy
/// shape (`prepare_base`), so the statics-from-cache assembly is
/// proven vertex-for-vertex, in order, against the statics-from-
/// constants assembly. The segment and scaled checks then pin the
/// same property per segment and at the harness's synthetic static
/// scales.
#[test]
fn retained_static_range_is_byte_identical_to_the_recompute() {
    let demo = third_person_active(4);
    // The oracle: the legacy path, regenerating per call.
    let mut oracle = Vec::new();
    build_encounter_vertices_into(&mut oracle, &demo);
    // The retained path at the same shape: base-only (box_proxy =
    // true, no markings, no visuals).
    let mut frame = EncounterFrame::default();
    frame.prepare_base(&demo, EXTENT);
    assert_eq!(
        frame.world_vertices(),
        oracle,
        "the cached-static assembly must equal the legacy recompute \
         byte-for-byte, in the same batch order"
    );
    // Segment differential: a freshly regenerated architecture is
    // byte-identical to the retained one (the cache never drifts).
    let mut fresh = StaticArchitecture::default();
    fresh.regenerate();
    let retained = frame.static_architecture();
    assert_eq!(fresh.boxes(), retained.boxes());
    assert_eq!(fresh.cover(), retained.cover());
    assert_eq!(fresh.markings(), retained.markings());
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
/// frame's accounting splits the world batch into the retained
/// static range and that same dynamic count (base-only: no
/// markings, no visuals — the split is exact).
#[test]
fn dynamic_stream_is_unchanged_and_independent_of_static_scale() {
    let demo = third_person_active(4);
    let mut statics = StaticArchitecture::default();
    statics.regenerate();
    let mut world = Vec::new();
    assemble_world_batch(&statics, &demo, false, &mut world);
    let dynamic = world.len() - statics.boxes().len() - statics.cover().len();
    assert_eq!(
        dynamic,
        4 * VERTICES_PER_BOX,
        "four adversary bodies, one authored box each"
    );
    // The dynamic count is independent of the static scale, and the
    // static segment grows by exactly one box expansion per extra.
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
    // The real frame's accounting carries the same split: base-only
    // excludes the markings segment, so the world batch is exactly
    // the retained statics plus the dynamic bodies — the four
    // adversary bodies AND the third-person player proxy (the
    // base-only reference workload draws the proxy box; the full
    // presentation replaces it with the operator mesh).
    statics.regenerate();
    let static_without_markings = statics.boxes().len() + statics.cover().len();
    let mut frame = EncounterFrame::default();
    frame.prepare_base(&demo, EXTENT);
    let accounting = frame.submission_accounting();
    assert_eq!(
        accounting.static_vertices, static_without_markings,
        "base-only carries the courtyard boxes and cover, never the markings"
    );
    assert_eq!(
        accounting.world_vertices,
        accounting.static_vertices + dynamic + VERTICES_PER_BOX,
        "the adversary bodies plus the third-person player proxy"
    );
    // The full frame carries the markings segment too.
    frame.prepare(&demo, EXTENT);
    let full = frame.submission_accounting();
    assert_eq!(full.static_vertices, AUTHORED_STATIC_VERTICES);
    assert_eq!(
        full.dynamic_vertices,
        full.world_vertices - full.static_vertices + full.foreground_vertices
    );
}

/// THE ACCOUNTING PROBE: bytes submitted and draw calls, counted
/// from the frame builder's own data. The region pass draws the
/// world batch and the foreground layer as one draw each and the
/// overlay pass one (the recorder's exact non-empty conditions), so
/// the structural draw-call count is 2 for a third-person frame
/// (the viewmodel rides the world batch; the foreground layer is
/// empty), 3 for first person (the viewmodel rides the foreground
/// layer), and 1 for the base-only reference workload (no HUD).
#[test]
fn submission_accounting_reports_bytes_and_structural_draw_calls() {
    let demo = third_person_active(4);
    let mut frame = EncounterFrame::default();
    frame.prepare(&demo, EXTENT);
    let third = frame.submission_accounting();
    assert_eq!(third.foreground_vertices, 0, "third person rides the world");
    assert!(third.hud_vertices > 0, "the live fight carries HUD content");
    assert_eq!(third.draw_calls, 2, "world + HUD");
    assert_eq!(
        third.bytes,
        (third.world_vertices + third.foreground_vertices) * std::mem::size_of::<SceneVertex>()
            + third.hud_vertices * std::mem::size_of::<OverlayVertex>()
    );
    assert_eq!(
        third.static_vertices, AUTHORED_STATIC_VERTICES,
        "the full frame carries the whole retained static range"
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
    assert_eq!(fp.draw_calls, 3, "world + foreground + HUD");

    // Base-only: no markings, no visuals, no HUD — one world draw.
    let base = third_person_active(4);
    let mut base_frame = EncounterFrame::default();
    base_frame.prepare_base(&base, EXTENT);
    let bo = base_frame.submission_accounting();
    assert_eq!(bo.hud_vertices, 0);
    assert_eq!(bo.foreground_vertices, 0);
    assert_eq!(bo.draw_calls, 1, "the arena-only reference workload");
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
