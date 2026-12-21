//! (E10: this battery drives the presentation surface — the SDL
//! shell, the Vulkan renderer, the render census, or the graphical
//! campaign route — and compiles only under the default-on
//! `presentation` feature. The headless configuration builds it as
//! an EMPTY test binary; every headless battery lives in the
//! feature-independent files.)
#![cfg(feature = "presentation")]

//! F-03 Step 1 oversize smoke: the REAL render path under a software
//! Vulkan ICD — the actual `Renderer` (instance, swapchain,
//! persistently-mapped slot buffers, command buffers) driven exactly as
//! `render_demo` drives it, synthetic ONLY in input sizes.
//!
//! `#[ignore]`d like the s6 graphical smoke: it requires
//! `SDL_VIDEODRIVER=offscreen` plus a software Vulkan ICD (lavapipe).
//! The dev pod currently has NO Vulkan loader (verified 2026-11-14), so
//! local execution needs the user-local ICD setup; CI-Linux runners
//! install mesa-vulkan-drivers (see the workflow's render smokes).
//! The Cycle-1 corrective R1 (the ChatGPT review 2026-11-15) adds an
//! ENFORCED Linux CI step that executes this test with `--ignored
//! --nocapture` — the per-stage `println!` evidence below is what the
//! CI log must show (actual execution with exact counter values, not
//! a compile or an ignored-skip). Run explicitly:
//!
//! ```sh
//! SDL_VIDEODRIVER=offscreen cargo test -p engine-slice --test render_overflow -- \
//!     --ignored --nocapture
//! ```
//!
//! T04 (strict-audit-IV, D-EE-10 §1E) re-pinned this smoke to the
//! complete-primitive admission contract: the region's 36,800 cap is
//! NOT triangle-aligned (≡ 2 mod 3), so the oversize 37,800 supply
//! now admits the 36,798 floor and omits 1,002 per frame — 334 whole
//! triangles, never a partial primitive (the pre-T04 pins of
//! 1,000/2,000 drew two vertices into the 12,267th triangle). The
//! overlay boundary (300,000) IS aligned, so its pins are unchanged.

use engine_renderer::scene::{SceneVertex, push_box};
use engine_renderer::{
    DemoScenePreference, DepthFormatPreference, InstanceCapacity, PoseCapacity,
    PresentModePreference, RegionCapacity, RenderConfig, Renderer, ValidationPreference,
};
use engine_shell::{DriverPreference, ShellApp, ShellConfig};

use engine_slice::render_demo::{TruncationReport, truncation_report_lines};

/// Any valid view-projection works — the clamps sit upstream of
/// rasterization, so the matrix content is irrelevant to the capacity
/// decision.
const IDENTITY_VIEW_PROJ: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// The oversize region scene: 1,050 `push_box` boxes × 36 verts =
/// 37,800 supplied vs the 36,800 per-slot capacity. T04's
/// complete-primitive admission: the capacity's TRIANGLE FLOOR is
/// 36,800 − 36,800 mod 3 = 36,798 (36,800 ≡ 2 mod 3), so the
/// well-formed 37,800 supply (12,600 triangles) admits 36,798
/// (12,266 triangles) and omits exactly 1,002 per frame — 334
/// complete triangles, never a partial primitive. The pre-T04 clamp
/// omitted 1,000, drawing 36,800 — two vertices INTO the 12,267th
/// triangle (the mid-primitive cut this smoke now refuses); the
/// mod-36 note stands as the audit trail: `push_box` emits 36
/// verts/call and 36,800 ≡ 8 (mod 36).
fn oversize_region_scene() -> Vec<SceneVertex> {
    let mut vertices = Vec::new();
    for index in 0..1_050_u32 {
        let x = -32.0 + (index % 35) as f32 * 2.0;
        let z = -32.0 + (index / 35) as f32 * 2.0;
        push_box(&mut vertices, [x, 0.0, z], 0.5, 1.0, [0.85, 0.45, 0.20]);
    }
    assert_eq!(vertices.len(), 1_050 * 36, "36 verts per push_box call");
    vertices
}

/// An in-capacity control scene (100 boxes = 3,600 verts — far below
/// the 36,800 slot capacity).
fn in_capacity_region_scene() -> Vec<SceneVertex> {
    let mut vertices = Vec::new();
    for index in 0..100_u32 {
        let x = -10.0 + (index % 10) as f32 * 2.0;
        let z = -10.0 + (index / 10) as f32 * 2.0;
        push_box(&mut vertices, [x, 0.0, z], 0.5, 1.0, [0.20, 0.45, 0.85]);
    }
    vertices
}

#[test]
#[ignore = "requires SDL_VIDEODRIVER=offscreen and a software Vulkan ICD (lavapipe); the dev pod has no Vulkan loader (verified 2026-11-14)"]
fn oversized_region_and_overlay_report_exact_truncation() {
    if std::env::var("SDL_VIDEODRIVER").is_err() {
        panic!(
            "SDL_VIDEODRIVER is not set — run this smoke under the offscreen driver \
             with a software Vulkan ICD (see the test's doc comment)"
        );
    }
    // Renderer configuration, stated for checkability (the offscreen
    // smokes' discipline — challenge F-5): FIFO via Auto (always
    // supported, works offscreen), validation requested ON (an absent
    // layer is an environment limitation, not an error), overlay
    // enabled (the frame-4 assertions depend on it), no
    // pipeline-replacement scenario, and the P3 explicit demo-scene
    // opt-in — this smoke drives the renderer exactly as render_demo
    // does, and render_demo demonstrates the original Stage-2 scene.
    let config = RenderConfig {
        present_mode: PresentModePreference::Auto,
        validation: ValidationPreference::On,
        replace_pipelines: false,
        demo_scene: DemoScenePreference::Included,
        depth_format: DepthFormatPreference::Auto,
        // R4: the residency prototype's OFF default, stated for
        // checkability (the landed whole-program law).
        residency: Default::default(),
        // P5 R1 (A11): the arena budgets at their DEFAULTS, stated
        // for checkability — the region budget IS this smoke's
        // 36,800-per-slot boundary (the closed form's per-slot
        // share, now the configured cap the demand-sized carve grows
        // toward; the oversize 37,800 supply admits the cap's
        // triangle floor 36,798 and omits exactly 1,002, the pins
        // below — T04's complete-primitive contract).
        instance_capacity: InstanceCapacity::default(),
        pose_capacity: PoseCapacity::default(),
        region_capacity: RegionCapacity::default(),
    };
    let mut app = ShellApp::new(ShellConfig {
        title: "Sektor7 F-03 Step 1 oversize smoke".to_string(),
        width: 1280,
        height: 720,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell initializes");
    let mut renderer = Renderer::new(app.window(), config)
        .expect("the renderer constructs under the software ICD");
    renderer.set_overlay_enabled(true);

    let mut frame = |renderer: &mut Renderer,
                     region: &[SceneVertex],
                     hud: &[engine_renderer::overlay::OverlayVertex],
                     overlay: Option<&str>| {
        let _snapshot = app.frame();
        renderer
            .render_layers(
                &IDENTITY_VIEW_PROJ,
                region,
                None,
                hud,
                overlay,
                app.window().size_in_pixels(),
            )
            .expect("the frame renders");
    };

    // Frame 1 (control): empty region, short overlay — the lazy region
    // buffer must stay unallocated and nothing may be counted.
    let short_text = "F-03 Step 1 oversize smoke";
    frame(&mut renderer, &[], &[], Some(short_text));
    let stats = renderer.stats();
    assert_eq!(stats.region_truncated_vertices, 0);
    assert_eq!(
        stats.region_capacity_vertices, 0,
        "lazy region buffer unallocated"
    );
    assert_eq!(stats.overlay_truncated_vertices, 0);
    assert_eq!(
        stats.overlay_capacity_vertices,
        stats.overlay_supplied_peak_vertices.next_power_of_two(),
        "a short overlay allocates only the next growth bucket"
    );
    println!(
        "[overflow-smoke] stage 1 control: region_truncated=0 region_capacity=0 \
         (lazy buffer unallocated) overlay_truncated=0"
    );

    // Frame 2: the oversize region — exactly 1,002 omitted after ONE
    // frame (334 complete triangles refused at the 36,798 floor —
    // T04: the omission itself is whole-triangle; the pre-T04
    // behavior omitted 1,000 and drew two vertices into the next
    // triangle). The double-count guard: one physical truncation must
    // read 1,002, NOT 2,004 (the two historical min() clamps now
    // consume one decision).
    let oversize = oversize_region_scene();
    frame(&mut renderer, &oversize, &[], Some(short_text));
    let stats = renderer.stats();
    assert_eq!(stats.region_truncated_vertices, 1_002);
    assert_eq!(
        stats.region_truncated_vertices % 3,
        0,
        "T04: a well-formed supply's omission is whole-triangle"
    );
    assert_eq!(stats.region_supplied_peak_vertices, 37_800);
    assert_eq!(stats.region_capacity_vertices, 36_800);
    assert_eq!(stats.overlay_truncated_vertices, 0, "overlay untouched");
    println!(
        "[overflow-smoke] stage 2 region oversize (ONE frame): \
         region_truncated={} (double-count guard: exactly 1002, not 2004; \
         whole-triangle omission at the 36798 floor) \
         region_peak={} region_capacity={} overlay_truncated=0",
        stats.region_truncated_vertices,
        stats.region_supplied_peak_vertices,
        stats.region_capacity_vertices
    );

    // Frame 3: the same oversize again (the second frame slot) — the
    // counters accumulate per recorded frame.
    frame(&mut renderer, &oversize, &[], Some(short_text));
    let stats = renderer.stats();
    assert_eq!(stats.region_truncated_vertices, 2_004);
    println!(
        "[overflow-smoke] stage 3 second oversize frame (second slot): \
         region_truncated={} (per-frame accumulation)",
        stats.region_truncated_vertices
    );

    // Frame 4: 48,000 solid rectangles (288,000 vertices), 4,000 HUD
    // glyphs (24,000) and 4,000 diagnostic glyphs (24,000). The HUD
    // fills the slot first, truncating 12,000 HUD + 24,000 diagnostic
    // vertices. The overlay pins are UNCHANGED under T04's
    // complete-primitive admission: the 300,000 overlay capacity is
    // triangle-aligned (300,000 ≡ 0 mod 3), so its floor equals the
    // capacity and the admitted counts were already whole-triangle.
    // Keep the original 336,000 / 300,000 / 36,000 pins.
    let big_text = "A".repeat(4_000);
    let mut hud = Vec::with_capacity(312_000);
    for _ in 0..48_000 {
        engine_renderer::overlay::push_rect_px(&mut hud, (1280, 720), [0., 0., 1., 1.], [1.; 4]);
    }
    engine_renderer::overlay::AtlasText::default().push_text_px(
        &mut hud,
        (1280, 720),
        [0., 0.],
        1.,
        &big_text,
        [1.; 4],
    );
    assert_eq!(hud.len(), 312_000);
    let in_capacity = in_capacity_region_scene();
    frame(&mut renderer, &in_capacity, &hud, Some(&big_text));
    let stats = renderer.stats();
    assert_eq!(stats.overlay_truncated_vertices, 36_000);
    assert_eq!(stats.overlay_supplied_peak_vertices, 336_000);
    assert_eq!(stats.overlay_capacity_vertices, 300_000);
    assert_eq!(
        stats.region_truncated_vertices, 2_004,
        "region untouched (cross-contamination guard)"
    );
    println!(
        "[overflow-smoke] stage 4 overlay oversize: overlay_truncated={} \
         overlay_peak={} overlay_capacity={} region_truncated={} \
         (cross-contamination guard: region unchanged)",
        stats.overlay_truncated_vertices,
        stats.overlay_supplied_peak_vertices,
        stats.overlay_capacity_vertices,
        stats.region_truncated_vertices
    );

    // Frame 5 (control): in-capacity inputs only — the counters must
    // not move (in-capacity geometry is never counted).
    frame(&mut renderer, &in_capacity, &[], Some(short_text));
    let stats = renderer.stats();
    assert_eq!(stats.region_truncated_vertices, 2_004);
    assert_eq!(stats.overlay_truncated_vertices, 36_000);
    println!(
        "[overflow-smoke] stage 5 in-capacity control: counters unchanged \
         (region_truncated={} overlay_truncated={})",
        stats.region_truncated_vertices, stats.overlay_truncated_vertices
    );

    // The REPORTED requirement: the run-summary lines carry the exact
    // numbers through the same formatter the demos print.
    let report = TruncationReport::from_stats(renderer.stats());
    let lines = truncation_report_lines(&report);
    assert!(lines.contains(
        &"REGION TRUNCATION: 2004 vertices omitted (peak 37800 / capacity 36800)".to_string()
    ));
    assert!(lines.contains(
        &"OVERLAY TRUNCATION: 36000 vertices omitted (peak 336000 / capacity 300000)".to_string()
    ));
    for line in &lines {
        println!("[overflow-smoke] report line: {line}");
    }

    // Validation corroboration, scoped per the P1 challenge F-2: a
    // clean validation run corroborates no whole-buffer overflow and
    // no other Vulkan misuse on the oversize path; the per-slot
    // bounds are guarded structurally (the single decision) and by
    // the clamp unit tests — this assertion is corroboration, not the
    // primary guard.
    assert_eq!(renderer.stats().validation_errors, 0);
    println!(
        "[overflow-smoke] validation errors={} (clean run corroborated) — \
         EXECUTED through the real render path, all assertions held",
        renderer.stats().validation_errors
    );
}
