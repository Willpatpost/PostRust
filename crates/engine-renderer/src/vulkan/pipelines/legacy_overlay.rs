//! Draw the otherwise unconsumed overlay pair through a real swapchain.
//! The zero atlas cell makes the runtime shader discard both rectangles.

use crate::{
    DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, RenderConfig,
    Renderer, ValidationPreference, overlay::push_rect_px,
};
use std::cell::Cell;

thread_local! {
    pub(super) static SELECTED: Cell<bool> = const { Cell::new(false) };
}

#[test]
#[ignore = "requires a Vulkan drawable and validation layers"]
fn legacy_overlay_draws_untextured_color_with_one_y_flip() {
    let sdl = sdl3::init().unwrap();
    let video = sdl.video().unwrap();
    let size = (160, 96);
    let window = video
        .window("PostRust overlay check", size.0, size.1)
        .vulkan()
        .build()
        .unwrap();
    let mut hud = Vec::new();
    push_rect_px(&mut hud, size, [12., 8., 40., 16.], [1., 0., 0., 1.]);
    push_rect_px(&mut hud, size, [90., 60., 56., 28.], [0., 1., 0., 1.]);
    for vertex in &mut hud {
        vertex.uv = [
            0.5 / crate::glyph_atlas::ATLAS_WIDTH as f32,
            0.5 / crate::glyph_atlas::ATLAS_HEIGHT as f32,
        ];
    }
    let draw = |legacy| {
        SELECTED.set(legacy);
        let mut renderer = Renderer::new(
            &window,
            RenderConfig {
                demo_scene: DemoScenePreference::Omitted,
                validation: ValidationPreference::On,
                ..Default::default()
            },
        )
        .unwrap();
        SELECTED.set(false);
        renderer.request_frame_capture().unwrap();
        let frame = renderer
            .submit_frame(FrameSubmission {
                camera: FrameCamera {
                    view_proj: [[0.; 4]; 4],
                    eye: [0.; 3],
                },
                output: OutputTarget { window_size: size },
                layers: DynamicLayers {
                    hud: &hud,
                    ..Default::default()
                },
                scene: None,
            })
            .unwrap();
        assert!(frame.presented);
        let pixels = renderer.take_frame_capture().unwrap().unwrap();
        assert_eq!((pixels.width, pixels.height), size);
        let stats = renderer.stats();
        println!(
            "legacy={legacy} gpu={} top={:?} bottom={:?} errors={}",
            stats.gpu_name,
            pixels.pixel_rgba(30, 16),
            pixels.pixel_rgba(115, 72),
            stats.validation_errors
        );
        assert_eq!(stats.validation_errors, 0, "{:?}", stats.recent_validation);
        pixels
    };
    let atlas = draw(false);
    let legacy = draw(true);
    for y in 0..size.1 {
        for x in 0..size.0 {
            let background = atlas.pixel_rgba(x, y);
            let expected = match (x, y) {
                (12..52, 8..24) => [255, 0, 0, 255],
                (90..146, 60..88) => [0, 255, 0, 255],
                _ => background,
            };
            assert_eq!(legacy.pixel_rgba(x, y), expected, "at ({x},{y})");
        }
    }
    assert_ne!(atlas.pixel_rgba(30, 16), legacy.pixel_rgba(30, 16));
    assert_ne!(atlas.pixel_rgba(115, 72), legacy.pixel_rgba(115, 72));
}
