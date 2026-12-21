//! Disposable generated projects for the Night Market example.
//! Only the five sign faces come from the store. Geometry and paving
//! remain the same procedural scene as the independent reference.
use super::{SIZE, View, draw, market, paint, rig};
use engine_renderer::{
    CapturedFrame, Renderer, SceneProgram, TextureAsset, ValidationPreference,
    cook::{SourceIdentity, cook_asset},
    glyph_atlas::GlyphAtlas,
};
use engine_shell::ShellApp;
use engine_slice::app::{AssetRef, ProjectService};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const STALL: View = View {
    x: 16.,
    z: 6.,
    yaw: 0.,
    pitch: 0.1,
};
const EDIT: usize = 2;
const N: usize = paint::SHOPS.len();
const FACES: [&str; 2] = ["KITE", "PULSE"];

fn publish(project: &ProjectService, source: TextureAsset, name: &str) -> Result<AssetRef> {
    let cooked = cook_asset(
        &source,
        &SourceIdentity {
            name: name.into(),
            license: "Generated Night Market artwork".into(),
            source_sha256: engine_core::sha256::digest(&source.bytes),
        },
    )?;
    Ok(project.register_cooked_texture(&cooked)?.reference)
}

pub fn create(root: &Path) -> Result<()> {
    if root.try_exists()? {
        return Err("Choose a new directory for the generated market.".into());
    }
    let mut project = ProjectService::create(root)?;
    let font = GlyphAtlas::new();
    for (lot, &(name, _, _)) in paint::SHOPS.iter().enumerate() {
        let id = project.create_object(
            format!("Night Market stall {lot}"),
            [8. * lot as f32, 0., 0.],
        )?;
        let sign = publish(&project, paint::sign(&font, lot), name)?;
        project.bind_sign(id, sign)?;
        if lot == EDIT {
            // Both choices remain available after restart, even when neither
            // is active. No external catalog, source image or generated fallback.
            let pulse = publish(&project, paint::pulse(&font), FACES[1])?;
            for (face, reference) in FACES.into_iter().zip([sign, pulse]) {
                project.create_definition(format!("Market preset {face}"), vec![reference])?;
            }
        }
    }
    let row = Row::read(&project)?;
    project.close()?;
    println!(
        "{{\"object\":{},\"kite\":\"{}\",\"pulse\":\"{}\"}}",
        row.objects[EDIT],
        row.presets[0].hash.hex(),
        row.presets[1].hash.hex()
    );
    Ok(())
}

struct Row {
    objects: [u64; N],
    presets: [AssetRef; 2],
}

impl Row {
    fn read(project: &ProjectService) -> Result<Self> {
        let mut objects = [0; N];
        for (lot, object) in objects.iter_mut().enumerate() {
            let name = format!("Night Market stall {lot}");
            let mut matches = project.objects().iter().filter(|o| o.name == name);
            *object = matches.next().ok_or("missing Night Market stall")?.id;
            if matches.next().is_some() {
                return Err("ambiguous Night Market stall".into());
            }
        }
        let preset = |face: &str| -> Result<AssetRef> {
            let name = format!("Market preset {face}");
            let mut matches = project
                .document()
                .definitions()
                .iter()
                .filter(|d| d.name == name);
            let [asset] = matches
                .next()
                .ok_or("missing market preset")?
                .assets
                .as_slice()
            else {
                return Err("expected one sign per preset".into());
            };
            if matches.next().is_some() {
                return Err("ambiguous market preset".into());
            }
            Ok(*asset)
        };
        let presets = [preset(FACES[0])?, preset(FACES[1])?];
        if presets[0] == presets[1] {
            return Err("the two market presets must differ".into());
        }
        Ok(Self { objects, presets })
    }

    fn face(&self, project: &ProjectService) -> Result<usize> {
        let (_, sign) = project
            .active_sign(self.objects[EDIT])
            .ok_or("missing active market sign")?;
        self.presets.iter().position(|r| *r == sign).ok_or_else(|| {
            "The stall has a custom sign. Choose KITE or PULSE before switching.".into()
        })
    }

    fn program(&self, project: &ProjectService) -> Result<SceneProgram> {
        let mut signs = Vec::with_capacity(N);
        for &id in &self.objects {
            let (_, reference) = project.active_sign(id).ok_or("missing or ambiguous sign")?;
            signs.push(project.read_cooked_texture(&reference)?.asset);
        }
        Ok(market::with_signs(signs.into_iter()))
    }
}

pub fn load(root: &Path) -> Result<SceneProgram> {
    let project = ProjectService::open(root)?;
    let result = Row::read(&project)?.program(&project)?;
    project.close()?;
    Ok(result)
}

// Reflections and the post chain bind scene resources for their lifetime.
// Retire the old swapchain before creating another on this native window.
fn reload(root: &Path, app: &ShellApp, renderer: Renderer) -> Result<Renderer> {
    let program = load(root)?;
    let stats = renderer.stats();
    assert_eq!(stats.validation_errors, 0, "{:?}", stats.recent_validation);
    let validation = if stats.validation_active {
        ValidationPreference::On
    } else {
        ValidationPreference::Off
    };
    drop(renderer);
    Ok(super::open_renderer(app, validation, program)?)
}

pub fn switch(root: &Path, app: &ShellApp, renderer: Renderer) -> Result<Renderer> {
    let mut project = ProjectService::open(root)?;
    let row = Row::read(&project)?;
    let next = 1 - row.face(&project)?;
    project.bind_sign(row.objects[EDIT], row.presets[next])?;
    project.close()?;
    // Only the project path crosses the reopen boundary.
    println!("Saved {}", FACES[next]);
    reload(root, app, renderer).map_err(|e| format!("Saved. Display refresh failed. {e}").into())
}

fn capture(
    app: &mut ShellApp,
    renderer: &mut Renderer,
    view: View,
    wet: bool,
) -> Result<CapturedFrame> {
    let _ = app.frame();
    renderer.request_frame_capture()?;
    if !draw(renderer, SIZE, view, wet).presented {
        return Err("no presented frame".into());
    }
    renderer
        .take_frame_capture()?
        .ok_or_else(|| "missing market capture".into())
}

/// Keep the expected word independent of the pixel-producing path.
pub fn check(
    root: &Path,
    dir: &Path,
    app: &mut ShellApp,
    mut renderer: Renderer,
) -> Result<Renderer> {
    std::fs::create_dir(dir)?;
    assert!(renderer.stats().validation_active);
    let project = ProjectService::open(root)?;
    let before = Row::read(&project)?.face(&project)?;
    project.close()?;
    let font = GlyphAtlas::new();
    // At the six-metre gallery pose the edited sign is visible on
    // the right edge. Move close enough to isolate the entire neighbour.
    let neighbour = View {
        x: 8.,
        z: 4.,
        pitch: 0.24,
        ..STALL
    };
    let neighbour_pre = capture(app, &mut renderer, neighbour, false)?;
    let pre = capture(app, &mut renderer, STALL, false)?;
    rig::lettering(&pre, STALL, FACES[before], &font);
    rig::save(dir, "before", &pre);
    // See both the kiosk and its virtual image below the paving.
    let pavement = View {
        z: 10.8,
        pitch: -0.10,
        ..STALL
    };
    let wet = capture(app, &mut renderer, pavement, true)?;
    rig::save(dir, "before-wet", &wet);

    renderer = switch(root, app, renderer)?;
    let post = capture(app, &mut renderer, STALL, false)?;
    rig::lettering(&post, STALL, FACES[1 - before], &font);
    assert!(pre.bytes != post.bytes, "the sign must change");
    rig::save(dir, "after", &post);
    let after_wet = capture(app, &mut renderer, pavement, true)?;
    rig::save(dir, "after-wet", &after_wet);
    assert!(wet.bytes != after_wet.bytes);
    let lower = wet.bytes.len() * 3 / 4;
    assert!(
        wet.bytes[lower..] != after_wet.bytes[lower..],
        "the reflected sign must change"
    );
    assert!(
        pre.bytes[lower..] == post.bytes[lower..],
        "the dry pavement stays fixed"
    );
    assert!(
        capture(app, &mut renderer, neighbour, false)?.bytes == neighbour_pre.bytes,
        "unrelated storefront changed"
    );
    renderer = reload(root, app, renderer)?;
    assert!(
        post.bytes == capture(app, &mut renderer, STALL, false)?.bytes,
        "cold project mismatch"
    );
    assert!(
        after_wet.bytes == capture(app, &mut renderer, pavement, true)?.bytes,
        "reflection mismatch"
    );
    renderer = switch(root, app, renderer)?;
    assert!(
        pre.bytes == capture(app, &mut renderer, STALL, false)?.bytes,
        "original did not return"
    );
    assert!(
        wet.bytes == capture(app, &mut renderer, pavement, true)?.bytes,
        "original reflection did not return"
    );
    println!(
        "MARKET_CHECK {} -> {} -> {} | cold reload, neighbour and reflection matched",
        FACES[before],
        FACES[1 - before],
        FACES[before]
    );
    Ok(renderer)
}
