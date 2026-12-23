//! Disposable generated projects for the Night Market example.
//! Standard projects supply signs. Marquee adds six shared counter instances,
//! a stored mesh, cooked finishes and the Luna cinema artwork.
mod marquee;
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

pub fn create(root: &Path, furnished: bool) -> Result<()> {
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
    let extra = if furnished {
        let (ids, cinema) = marquee::install(&mut project)?;
        format!(",\"counters\":{ids:?},\"cinema\":{cinema}")
    } else {
        String::new()
    };
    let row = Row::read(&project)?;
    project.close()?;
    println!(
        "{{\"object\":{},\"kite\":\"{}\",\"pulse\":\"{}\"{extra}}}",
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
            *object = matches
                .next()
                .ok_or_else(|| format!("missing or renamed Night Market stall {lot}"))?
                .id;
            if matches.next().is_some() {
                return Err(format!("ambiguous Night Market stall {lot}").into());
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
                .ok_or_else(|| format!("missing or renamed market preset {face}"))?
                .assets
                .as_slice()
            else {
                return Err("expected one sign per preset".into());
            };
            if matches.next().is_some() {
                return Err(format!("ambiguous market preset {face}").into());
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

    fn program(&self, project: &ProjectService, shops: bool) -> Result<SceneProgram> {
        let mut signs = Vec::with_capacity(N);
        for &id in &self.objects {
            let (_, reference) = project.active_sign(id).ok_or("missing or ambiguous sign")?;
            signs.push(project.read_cooked_texture(&reference)?.asset);
        }
        Ok(market::with_signs(signs.into_iter(), shops))
    }
}

pub fn load(root: &Path, look: super::Look) -> Result<SceneProgram> {
    let project = ProjectService::open(root)?;
    let result = Row::read(&project)?.program(&project, look.shops())?;
    let kit = if look.marquee() {
        Some(marquee::read(&project)?)
    } else {
        look.shops().then(crate::rain::counter::Kit::embedded)
    };
    project.close()?;
    Ok(look.apply(result, kit))
}

// Reflections and the post chain bind scene resources for their lifetime.
// Retire the old swapchain before creating another on this native window.
fn reload(root: &Path, app: &ShellApp, renderer: Renderer, look: super::Look) -> Result<Renderer> {
    let program = load(root, look)?;
    let stats = renderer.stats();
    assert_eq!(stats.validation_errors, 0, "{:?}", stats.recent_validation);
    let validation = if stats.validation_active {
        ValidationPreference::On
    } else {
        ValidationPreference::Off
    };
    drop(renderer);
    Ok(super::open_renderer(
        app,
        validation,
        program,
        look.filter(),
    )?)
}

pub fn switch(
    root: &Path,
    app: &ShellApp,
    renderer: Renderer,
    look: super::Look,
) -> Result<Renderer> {
    let mut project = ProjectService::open(root)?;
    let row = Row::read(&project)?;
    let next = 1 - row.face(&project)?;
    project.bind_sign(row.objects[EDIT], row.presets[next])?;
    project.close()?;
    // Only the project path crosses the reopen boundary.
    println!("Saved {}", FACES[next]);
    reload(root, app, renderer, look)
        .map_err(|e| format!("Saved. Display refresh failed. {e}").into())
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

/// Capture the current project assignment in a fresh process. The output
/// directory must be new; the two images are independent evidence, not a
/// timing capture.
pub fn capture_project(
    root: &Path,
    dir: &Path,
    app: &mut ShellApp,
    mut renderer: Renderer,
) -> Result<Renderer> {
    std::fs::create_dir(dir)?;
    let project = ProjectService::open(root)?;
    let row = Row::read(&project)?;
    let (_, sign) = project
        .active_sign(row.objects[EDIT])
        .ok_or("missing active market sign")?;
    let face = row.presets.iter().position(|reference| *reference == sign);
    project.close()?;
    assert!(renderer.stats().validation_active);

    let font = GlyphAtlas::new();
    let dry = capture(app, &mut renderer, STALL, false)?;
    if let Some(face) = face {
        rig::lettering(&dry, STALL, FACES[face], &font);
    }
    rig::save(dir, "capture", &dry);
    let pavement = View {
        z: 10.8,
        pitch: -0.10,
        ..STALL
    };
    let wet = capture(app, &mut renderer, pavement, true)?;
    rig::save(dir, "capture-wet", &wet);
    match face {
        Some(face) => println!("CAPTURE {} | dry and wet project frames", FACES[face]),
        None => println!(
            "CAPTURE custom sign {} | dry and wet project frames",
            sign.hash.hex()
        ),
    }
    Ok(renderer)
}

fn blank_sign() -> TextureAsset {
    let mut bytes = vec![0_u8; 512 * 96 * 4];
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[8, 13, 21, 255]);
    }
    paint::texture(512, 96, bytes)
}

fn blurred_sign(source: &TextureAsset) -> TextureAsset {
    assert_eq!(source.extent.bytes_per_texel, 4);
    let width = source.extent.width as usize;
    let height = source.extent.height as usize;
    const RADIUS: i32 = 12;
    const SAMPLES: u32 = (RADIUS * 2 + 1) as u32;
    let mut horizontal = source.bytes.clone();
    for y in 0..height {
        for x in 0..width {
            for channel in 0..3 {
                let mut sum = 0_u32;
                for dx in -RADIUS..=RADIUS {
                    let sx = (x as i32 + dx).clamp(0, width as i32 - 1) as usize;
                    let index = (y * width + sx) * 4 + channel;
                    sum += source.bytes[index] as u32;
                }
                let index = (y * width + x) * 4 + channel;
                horizontal[index] = (sum / SAMPLES) as u8;
            }
        }
    }
    let mut bytes = horizontal.clone();
    for y in 0..height {
        for x in 0..width {
            for channel in 0..3 {
                let mut sum = 0_u32;
                for dy in -RADIUS..=RADIUS {
                    let sy = (y as i32 + dy).clamp(0, height as i32 - 1) as usize;
                    let index = (sy * width + x) * 4 + channel;
                    sum += horizontal[index] as u32;
                }
                let index = (y * width + x) * 4 + channel;
                bytes[index] = (sum / SAMPLES) as u8;
            }
        }
    }
    paint::texture(width as u32, height as u32, bytes)
}

/// Deliberately invalid labels must fail the independent final-pixel
/// lettering oracle, and restoring the original assignment must restore
/// the original presented bytes.
fn negative_controls(
    root: &Path,
    dir: &Path,
    app: &mut ShellApp,
    mut renderer: Renderer,
    expected: usize,
    original: AssetRef,
    original_frame: &CapturedFrame,
) -> Result<Renderer> {
    let font = GlyphAtlas::new();
    let controls = [
        ("wrong", paint::sign(&font, (EDIT + 1) % N)),
        ("blank", blank_sign()),
        ("blurred", blurred_sign(&paint::sign(&font, EDIT))),
    ];
    for (name, source) in controls {
        let mut project = ProjectService::open(root)?;
        let row = Row::read(&project)?;
        let reference = publish(&project, source, &format!("negative control {name}"))?;
        project.bind_sign(row.objects[EDIT], reference)?;
        project.close()?;
        renderer = reload(root, app, renderer, super::Look::Original)?;
        let frame = capture(app, &mut renderer, STALL, false)?;
        rig::lettering_rejected(&frame, STALL, FACES[expected], &font);
        rig::save(dir, name, &frame);
    }

    let mut project = ProjectService::open(root)?;
    let row = Row::read(&project)?;
    project.bind_sign(row.objects[EDIT], original)?;
    project.close()?;
    renderer = reload(root, app, renderer, super::Look::Original)?;
    let restored = capture(app, &mut renderer, STALL, false)?;
    assert_eq!(
        restored.bytes, original_frame.bytes,
        "original sign did not return"
    );
    Ok(renderer)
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
    let (before, original) = {
        let project = ProjectService::open(root)?;
        let row = Row::read(&project)?;
        let before = row.face(&project)?;
        let original = row.presets[before];
        project.close()?;
        (before, original)
    };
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

    renderer = switch(root, app, renderer, super::Look::Original)?;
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
    renderer = reload(root, app, renderer, super::Look::Original)?;
    assert!(
        post.bytes == capture(app, &mut renderer, STALL, false)?.bytes,
        "cold project mismatch"
    );
    assert!(
        after_wet.bytes == capture(app, &mut renderer, pavement, true)?.bytes,
        "reflection mismatch"
    );
    renderer = switch(root, app, renderer, super::Look::Original)?;
    assert!(
        pre.bytes == capture(app, &mut renderer, STALL, false)?.bytes,
        "original did not return"
    );
    assert!(
        wet.bytes == capture(app, &mut renderer, pavement, true)?.bytes,
        "original reflection did not return"
    );
    renderer = negative_controls(root, dir, app, renderer, before, original, &pre)?;
    println!("NEGATIVE_CONTROLS wrong, blank and blurred signs rejected; original restored");
    println!(
        "MARKET_CHECK {} -> {} -> {} | cold reload, neighbour and reflection matched",
        FACES[before],
        FACES[1 - before],
        FACES[before]
    );
    Ok(renderer)
}

/// Author a disposable district project and return its stable object IDs.
/// Every sign goes through the same registration and shared bind command
/// used by the interactive and scripted sign flows.
pub fn create_district(root: &Path, rows: usize) -> Result<(ProjectService, Vec<u64>)> {
    if rows == 0 {
        return Err("the district needs at least one row".into());
    }
    let mut project = ProjectService::create(root)?;
    let font = GlyphAtlas::new();
    let mut objects = Vec::with_capacity(rows * paint::SHOPS.len());
    for row in 0..rows {
        for lot in 0..paint::SHOPS.len() {
            let object = project.create_object(
                format!("District {row} stall {lot}"),
                [8. * lot as f32, 0., row as f32 * 16.],
            )?;
            let source = market::district_sign(&font, row, lot);
            let reference = publish(&project, source, &format!("District {row} {lot}"))?;
            project.bind_sign(object, reference)?;
            objects.push(object);
        }
    }
    Ok((project, objects))
}

/// Resolve every district sign from the reopened project's active
/// assignments, never from the authoring RAM or an original lot descriptor.
pub fn load_district(
    project: &ProjectService,
    rows: usize,
    objects: &[u64],
) -> Result<SceneProgram> {
    if objects.len() != rows * paint::SHOPS.len() {
        return Err("district object count does not match its rows".into());
    }
    let mut signs = Vec::with_capacity(objects.len());
    for &object in objects {
        let (_, reference) = project
            .active_sign(object)
            .ok_or("missing or ambiguous district sign")?;
        signs.push(project.read_cooked_texture(&reference)?.asset);
    }
    Ok(market::district_with_signs(rows, signs.into_iter()))
}

pub fn load_district_root(root: &Path, rows: usize, objects: &[u64]) -> Result<SceneProgram> {
    let project = ProjectService::open(root)?;
    let result = load_district(&project, rows, objects);
    project.close()?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn scratch() -> std::path::PathBuf {
        let sequence = SEQ.fetch_add(1, Ordering::Relaxed);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "postrust-market-row-{}-{sequence}-{nonce}",
            std::process::id()
        ))
    }

    fn lookup_error(project: &ProjectService) -> String {
        match Row::read(project) {
            Ok(_) => panic!("ambiguous or renamed generated row was accepted"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn marquee_reopens_shared_art_and_moves_only_the_selected_counter_and_its_shade() {
        use engine_slice::app::{AssetKind, gltf};
        let root = scratch();
        create(&root, true).unwrap();
        assert!(create(&root, true).is_err());
        let look =
            crate::Look::parse(&["--marquee".into(), "--compact-road".into(), "--rain".into()])
                .unwrap()
                .0;
        let initial = load(&root, look).unwrap();
        initial.validate().unwrap();
        let fixture = look.fixture();
        assert_eq!(initial.mesh.vertices, fixture.mesh.vertices);
        assert_eq!(initial.mesh.draws, fixture.mesh.draws);
        assert_eq!(initial.ground, fixture.ground);
        assert_eq!(initial.textures.len(), 11);
        for (i, (stored, authored)) in initial.textures.iter().zip(&fixture.textures).enumerate() {
            assert!(stored.bytes == authored.bytes, "texture {i}");
            assert_eq!(stored.role, authored.role);
        }
        for i in [9, 10] {
            assert!(initial.textures[i].cooked.is_some());
            assert!(fixture.textures[i].cooked.is_none());
        }
        let mut project = ProjectService::open(&root).unwrap();
        let counters: Vec<_> = project
            .objects()
            .iter()
            .filter(|o| o.name.starts_with("Market counter "))
            .cloned()
            .collect();
        assert_eq!(counters.len(), 6);
        let seat = &counters[0];
        assert!(counters.iter().all(|o| o.definition == seat.definition));
        let kit = project.definition_with(seat.definition.unwrap()).unwrap();
        assert_eq!(kit.assets.len(), 2);
        let model = *kit
            .assets
            .iter()
            .find(|a| a.kind == AssetKind::StaticMesh)
            .unwrap();
        let bytes = project.read_asset(&model).unwrap();
        assert_eq!(
            gltf::admitted_mesh_source(&bytes).unwrap(),
            crate::rain::counter::MODEL
        );
        let mut moved = seat.translation;
        moved[2] = 0.17;
        project.move_object(seat.id, moved).unwrap();
        project.undo().unwrap();
        assert_eq!(
            marquee::read(&project).unwrap().locations[0],
            seat.translation
        );
        project.redo().unwrap();
        assert_eq!(marquee::read(&project).unwrap().locations[0], moved);
        project.close().unwrap();
        let after = load(&root, look).unwrap();
        let span = initial.mesh.draws[9].clone();
        for (i, (a, b)) in initial
            .mesh
            .vertices
            .iter()
            .zip(&after.mesh.vertices)
            .enumerate()
        {
            let mut expected = *a;
            if (span.start..span.start + 5130).contains(&(i as u32)) {
                expected.pos[2] += moved[2];
            }
            assert_eq!(expected, *b, "vertex {i}");
        }
        assert!(initial.textures[0].bytes != after.textures[0].bytes);
        for i in 1..initial.textures.len() {
            assert!(
                initial.textures[i].bytes == after.textures[i].bytes,
                "unrelated texture {i}"
            );
        }
        let mut project = ProjectService::open(&root).unwrap();
        project.move_object(seat.id, [0.; 3]).unwrap();
        assert!(marquee::read(&project).is_err());
        project.undo().unwrap();
        project.close().unwrap();
        let path = root.join("assets").join(model.hash.hex());
        std::fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
        assert!(
            load(&root, look).is_err(),
            "never fall back to embedded art"
        );
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(
            load(&root, look).unwrap().mesh.vertices,
            after.mesh.vertices
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn row_lookup_refuses_duplicate_and_renamed_entries() {
        let root = scratch();
        create(&root, false).unwrap();
        let mut project = ProjectService::open(&root).unwrap();
        let objects = Row::read(&project).unwrap().objects;
        let mut duplicate = project.object_with(objects[1]).unwrap().clone();
        duplicate.name = project.object_with(objects[0]).unwrap().name.clone();
        let next = project.document().with_object(duplicate).unwrap();
        project.save_document(&next).unwrap();
        project.close().unwrap();

        let project = ProjectService::open(&root).unwrap();
        assert!(lookup_error(&project).contains("ambiguous Night Market stall 0"));
        project.close().unwrap();

        let mut project = ProjectService::open(&root).unwrap();
        let mut restore = project.object_with(objects[1]).unwrap().clone();
        restore.name = "Night Market stall 1".to_owned();
        let next = project.document().with_object(restore).unwrap();
        project.save_document(&next).unwrap();
        let mut renamed = project.object_with(objects[0]).unwrap().clone();
        renamed.name = "Renamed stall".to_owned();
        let next = project.document().with_object(renamed).unwrap();
        project.save_document(&next).unwrap();
        project.close().unwrap();

        let project = ProjectService::open(&root).unwrap();
        assert!(lookup_error(&project).contains("missing or renamed Night Market stall 0"));
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
