//! Disposable generated projects for the Night Market example.
//! Standard projects supply signs. Marquee adds six shared counter instances,
//! a stored mesh, cooked finishes and the Luna cinema artwork.
mod marquee;
mod record_booth;
use super::{SIZE, View, draw, market, paint, rig};
use crate::rain::record_booth::Quality;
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

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct LookupCensus {
    lookups: u64,
    comparisons: u64,
    body_copies: u64,
}

#[cfg(test)]
thread_local! {
    static LOOKUP_CENSUS: std::cell::Cell<LookupCensus> =
        const { std::cell::Cell::new(LookupCensus { lookups: 0, comparisons: 0, body_copies: 0 }) };
}

#[cfg(test)]
fn reset_lookup_census() {
    LOOKUP_CENSUS.with(|census| census.set(LookupCensus::default()));
}

#[cfg(test)]
fn lookup_census() -> LookupCensus {
    LOOKUP_CENSUS.with(std::cell::Cell::get)
}

#[cfg(test)]
fn note_lookup() {
    LOOKUP_CENSUS.with(|census| {
        let mut current = census.get();
        current.lookups += 1;
        census.set(current);
    });
}

fn names_equal(left: &str, right: &str) -> bool {
    #[cfg(test)]
    LOOKUP_CENSUS.with(|census| {
        let mut current = census.get();
        current.comparisons += 1;
        census.set(current);
    });
    left == right
}

#[cfg(test)]
fn clone_body_for_census<T: Clone>(value: &T) -> T {
    LOOKUP_CENSUS.with(|census| {
        let mut current = census.get();
        current.body_copies += 1;
        census.set(current);
    });
    value.clone()
}

#[cfg(test)]
thread_local! {
    static LOOKUP_CLONE_MUTATION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn lookup_clone_mutation() -> bool {
    LOOKUP_CLONE_MUTATION.with(std::cell::Cell::get)
}

#[cfg(test)]
struct LookupCloneMutationGuard;

#[cfg(test)]
impl LookupCloneMutationGuard {
    fn arm() -> Self {
        LOOKUP_CLONE_MUTATION.with(|armed| armed.set(true));
        Self
    }
}

#[cfg(test)]
impl Drop for LookupCloneMutationGuard {
    fn drop(&mut self) {
        LOOKUP_CLONE_MUTATION.with(|armed| armed.set(false));
    }
}

#[derive(Default)]
struct CreationFault {
    step: usize,
    fail_after: Option<usize>,
}

impl CreationFault {
    fn after(&mut self, operation: &str) -> Result<()> {
        self.step += 1;
        if self.fail_after == Some(self.step) {
            return Err(format!(
                "injected creation failure after step {} ({operation})",
                self.step
            )
            .into());
        }
        Ok(())
    }
}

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
    create_with_fault(root, furnished, None, None)
}

pub fn create_orbit(root: &Path, quality: Quality) -> Result<()> {
    create_with_fault(root, true, Some(quality), None)
}

fn create_with_fault(
    root: &Path,
    furnished: bool,
    orbit: Option<Quality>,
    fail_after: Option<usize>,
) -> Result<()> {
    if root.try_exists()? {
        return Err("Choose a new directory for the generated market.".into());
    }
    let mut fault = CreationFault {
        fail_after,
        ..CreationFault::default()
    };
    let mut project = ProjectService::create(root)?;
    // Service-internal bootstrap writes retain STAR-ART-CREATE-001's explicit
    // partial-project limitation; this seam marks the example-level call.
    fault.after("ProjectService::create")?;
    let font = GlyphAtlas::new();
    for (lot, &(name, _, _)) in paint::SHOPS.iter().enumerate() {
        let id = project.create_object(
            format!("Night Market stall {lot}"),
            [8. * lot as f32, 0., 0.],
        )?;
        fault.after("create_object")?;
        let sign = publish(&project, paint::sign(&font, lot), name)?;
        fault.after("publish_sign")?;
        project.bind_sign(id, sign)?;
        fault.after("bind_sign")?;
        if lot == EDIT {
            // Both choices remain available after restart, even when neither
            // is active. No external catalog, source image or generated fallback.
            let pulse = publish(&project, paint::pulse(&font), FACES[1])?;
            fault.after("publish_alternate_sign")?;
            for (face, reference) in FACES.into_iter().zip([sign, pulse]) {
                project.create_definition(format!("Market preset {face}"), vec![reference])?;
                fault.after("create_preset_definition")?;
            }
        }
    }
    let mut extra = if furnished {
        let (ids, cinema) = marquee::install(&mut project, &mut fault)?;
        format!(",\"counters\":{ids:?},\"cinema\":{cinema}")
    } else {
        String::new()
    };
    if let Some(quality) = orbit {
        let installed = record_booth::install(&mut project, quality, &mut fault)?;
        extra.push_str(&format!(
            r#","booths":{:?},"displays":{:?},"full":{},"mid":{},"print_a":"{}","print_b":"{}""#,
            installed.booths,
            installed.displays,
            installed.full_definition,
            installed.mid_definition,
            installed.prints[0].hash.hex(),
            installed.prints[1].hash.hex()
        ));
    }
    let row = Row::read(&project)?;
    project.close()?;
    fault.after("close")?;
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
            #[cfg(test)]
            note_lookup();
            let name = format!("Night Market stall {lot}");
            let mut matches = project
                .objects()
                .iter()
                .filter(|o| names_equal(&o.name, &name));
            let matched = matches
                .next()
                .ok_or_else(|| format!("missing or renamed Night Market stall {lot}"))?;
            #[cfg(test)]
            if lookup_clone_mutation() {
                let _ = clone_body_for_census(matched);
            }
            *object = matched.id;
            if matches.next().is_some() {
                return Err(format!("ambiguous Night Market stall {lot}").into());
            }
        }
        let preset = |face: &str| -> Result<AssetRef> {
            #[cfg(test)]
            note_lookup();
            let name = format!("Market preset {face}");
            let mut matches = project
                .document()
                .definitions()
                .iter()
                .filter(|d| names_equal(&d.name, &name));
            let matched = matches
                .next()
                .ok_or_else(|| format!("missing or renamed market preset {face}"))?;
            #[cfg(test)]
            if lookup_clone_mutation() {
                let _ = clone_body_for_census(matched);
            }
            let [asset] = matched.assets.as_slice() else {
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

    fn program(&self, project: &ProjectService, look: super::Look) -> Result<SceneProgram> {
        let mut signs = Vec::with_capacity(N);
        for &id in &self.objects {
            let (_, reference) = project.active_sign(id).ok_or("missing or ambiguous sign")?;
            signs.push(project.read_cooked_texture(&reference)?.asset);
        }
        Ok(market::with_signs(
            signs.into_iter(),
            look.shops(),
            look.orbit().is_some(),
        ))
    }
}

pub fn load(root: &Path, look: super::Look) -> Result<SceneProgram> {
    let project = ProjectService::open(root)?;
    let result = Row::read(&project)?.program(&project, look)?;
    let kit = if look.marquee() {
        Some(marquee::read_with_diagnosis(&project)?)
    } else {
        look.shops().then(crate::rain::counter::Kit::embedded)
    };
    let orbit = if let Some(quality) = look.orbit() {
        let selection = record_booth::read(&project, quality)?;
        println!(
            "orbit={quality:?} mesh={} prints={:?}",
            selection.mesh.hash.hex(),
            selection.prints.map(|p| p.hash.hex())
        );
        Some(selection.kit)
    } else {
        None
    };
    project.close()?;
    Ok(look.apply(result, kit, orbit))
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
        look.filters(),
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

fn district_lots(rows: usize) -> Result<usize> {
    // The generated project includes the starter object. Refuse before
    // allocating a table or creating a directory for an impossible input.
    let lots = rows
        .checked_mul(paint::SHOPS.len())
        .filter(|&n| n > 0 && n < (1 << 16))
        .ok_or("district rows exceed the scene document object domain")?;
    Ok(lots)
}

/// Author a disposable district project and return its stable object IDs.
/// Every sign goes through the same registration and shared bind command
/// used by the interactive and scripted sign flows.
pub fn create_district(root: &Path, rows: usize) -> Result<(ProjectService, Vec<u64>)> {
    let lots = district_lots(rows)?;
    let mut project = ProjectService::create(root)?;
    let font = GlyphAtlas::new();
    let mut objects = Vec::with_capacity(lots);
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
    active: std::ops::Range<usize>,
) -> Result<SceneProgram> {
    if objects.len() != district_lots(rows)? {
        return Err("district object count does not match its rows".into());
    }
    if active.is_empty() || active.end > rows {
        return Err("district window outside project".into());
    }
    let objects = &objects[active.start * paint::SHOPS.len()..active.end * paint::SHOPS.len()];
    // active_sign admits only CookedTexture. Reuse the first slot per
    // exact identity, without depending on hash table traversal order.
    let mut by_hash = std::collections::HashMap::with_capacity(objects.len());
    let mut signs = Vec::with_capacity(objects.len());
    let mut slots = Vec::with_capacity(objects.len());
    for &object in objects {
        let (_, reference) = project
            .active_sign(object)
            .ok_or("missing or ambiguous district sign")?;
        let slot = match by_hash.entry(reference.hash) {
            std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let slot = signs.len() as u32;
                signs.push(project.read_cooked_texture(&reference)?.asset);
                *entry.insert(slot)
            }
        };
        slots.push(slot);
    }
    Ok(market::district_with_bindings(rows, active, signs, &slots))
}

pub fn load_district_root(
    root: &Path,
    rows: usize,
    objects: &[u64],
    culled: bool,
) -> Result<SceneProgram> {
    let project = ProjectService::open(root)?;
    let result = load_district(&project, rows, objects, 0..rows);
    project.close()?;
    let mut scene = result?;
    if culled {
        pack_district(&mut scene)?;
    }
    Ok(scene)
}

pub fn pack_district(scene: &mut SceneProgram) -> Result<()> {
    if !scene.pack_quad_runs()? {
        return Err("district failed to pack".into());
    }
    // Sign quads and shop bodies are already separate draws. One
    // exact bound per draw avoids splitting a visible shop into spans.
    scene.partition_indexed_draws(std::num::NonZeroU32::MAX)?;
    scene.validate_group_containment()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_slice::app::{AssetKind, SceneDefinition};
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

    #[test]
    fn district_windows_read_only_active_signs_and_preserve_shared_bindings() {
        let root = scratch();
        for rows in [0, usize::MAX] {
            assert!(create_district(&root, rows).is_err());
            assert!(!root.exists());
        }
        let (mut project, objects) = create_district(&root, 2).unwrap();
        let sign = project.active_sign(objects[0]).unwrap().1;
        let last = project.active_sign(*objects.last().unwrap()).unwrap().1;
        project.bind_sign(objects[1], sign).unwrap();
        project.close().unwrap();
        std::fs::remove_file(root.join("assets").join(last.hash.hex())).unwrap();
        let project = ProjectService::open(&root).unwrap();
        let mut first = load_district(&project, 2, &objects, 0..1).unwrap();
        assert_eq!(first.textures.len(), 1 + N - 1 + 1);
        assert_eq!(first.materials[1].texture, first.materials[2].texture);
        assert!(
            first.materials[1 + N..]
                .iter()
                .all(|m| m.texture == first.materials[1 + N].texture)
        );
        pack_district(&mut first).unwrap();
        assert_eq!(first.indexed.unwrap().groups.len(), 1 + N * 2);
        for invalid in [1..2, 0..2, 0..0, 2..3] {
            assert!(load_district(&project, 2, &objects, invalid).is_err());
        }
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    fn lookup_error(project: &ProjectService) -> String {
        match Row::read(project) {
            Ok(_) => panic!("ambiguous or renamed generated row was accepted"),
            Err(error) => error.to_string(),
        }
    }

    fn repeated_project(kits: usize) -> (std::path::PathBuf, ProjectService) {
        assert!(kits > 0);
        let root = scratch();
        std::fs::create_dir(&root).unwrap();
        let mut project = ProjectService::create(&root.join("project")).unwrap();
        let born = project.object().id;
        project.remove_object(born).unwrap();
        for kit in 0..kits {
            let target = kit + 1 == kits;
            for lot in 0..N {
                let name = if target {
                    format!("Night Market stall {lot}")
                } else {
                    format!("Kit {kit} stall {lot}")
                };
                project
                    .create_object(name, [8.0 * lot as f32, 0.0, kit as f32])
                    .unwrap();
            }
            for face in FACES {
                let name = if target {
                    format!("Market preset {face}")
                } else {
                    format!("Kit {kit} preset {face}")
                };
                let hash = engine_persist::hash::hash_object(
                    format!("kit {kit} preset {face}").as_bytes(),
                );
                project
                    .create_definition(
                        name,
                        vec![AssetRef {
                            kind: AssetKind::StaticMesh,
                            hash,
                        }],
                    )
                    .unwrap();
            }
        }
        (root, project)
    }

    fn shared_diagnosis_project(kits: usize) -> (std::path::PathBuf, ProjectService) {
        let (root, mut project) = repeated_project(kits);
        let definition = project.document().definitions()[0].id;
        let objects: Vec<u64> = project.objects().iter().map(|object| object.id).collect();
        for object in objects {
            project
                .set_object_definition(object, Some(definition))
                .unwrap();
        }
        (root, project)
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
        assert_eq!(lookup_error(&project), "ambiguous Night Market stall 0");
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
        assert_eq!(
            lookup_error(&project),
            "missing or renamed Night Market stall 0"
        );
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn definition_lookup_preserves_exact_duplicate_and_missing_name_errors() {
        let (root, mut project) = repeated_project(1);
        let preset = project
            .document()
            .definitions()
            .iter()
            .find(|definition| definition.name == "Market preset KITE")
            .unwrap()
            .clone();
        project
            .create_definition(preset.name.clone(), preset.assets.clone())
            .unwrap();
        assert_eq!(lookup_error(&project), "ambiguous market preset KITE");
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();

        let (root, mut project) = repeated_project(1);
        let preset = project
            .document()
            .definitions()
            .iter()
            .find(|definition| definition.name == "Market preset KITE")
            .unwrap()
            .clone();
        let removed = project.remove_definition(preset.id).unwrap();
        project
            .restore_definition(SceneDefinition {
                name: "Renamed preset".to_owned(),
                ..removed
            })
            .unwrap();
        assert_eq!(
            lookup_error(&project),
            "missing or renamed market preset KITE"
        );
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn lookup_census_has_a_clone_positive_control() {
        let (root, project) = repeated_project(1);
        reset_lookup_census();
        let _ = clone_body_for_census(project.objects().first().unwrap());
        assert_eq!(lookup_census().body_copies, 1);
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn row_read_clone_mutation_is_counted_and_restored() {
        let (root, project) = repeated_project(1);
        let selected = project
            .objects()
            .iter()
            .find(|object| object.name == "Night Market stall 2")
            .unwrap()
            .id;
        reset_lookup_census();
        let mutated = {
            let _guard = LookupCloneMutationGuard::arm();
            let row = Row::read(&project).unwrap();
            assert_eq!(row.objects[EDIT], selected);
            lookup_census()
        };
        assert_eq!(mutated.lookups, (N + 2) as u64);
        assert_eq!(mutated.comparisons, (N * N + 4) as u64);
        assert_eq!(mutated.body_copies, (N + 2) as u64);

        reset_lookup_census();
        let restored = {
            let _ = Row::read(&project).unwrap();
            lookup_census()
        };
        assert_eq!(restored.lookups, mutated.lookups);
        assert_eq!(restored.comparisons, mutated.comparisons);
        assert_eq!(restored.body_copies, 0);
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn repeated_kit_lookup_census_preserves_the_simple_path_contract() {
        const REPS: u32 = 64;
        for kits in [1_usize, 4, 16, 64, 256] {
            let (root, project) = repeated_project(kits);
            let selected = Row::read(&project).unwrap().objects[EDIT];
            reset_lookup_census();
            let mut times = Vec::with_capacity(REPS as usize);
            let (events, bytes, _) = crate::test_allocations::measure(REPS, || {
                let started = std::time::Instant::now();
                let row = Row::read(&project).unwrap();
                times.push(started.elapsed().as_nanos());
                assert_eq!(row.objects[EDIT], selected);
                assert_ne!(row.presets[0], row.presets[1]);
            });
            let census = lookup_census();
            assert_eq!(census.lookups, u64::from(REPS * (N as u32 + 2)));
            assert_eq!(
                census.comparisons,
                (kits * (N * N + 4)) as u64 * u64::from(REPS)
            );
            assert_eq!(census.body_copies, 0);
            times.sort_unstable();
            let median = times[(REPS as usize * 50).div_ceil(100) - 1];
            let p99 = times[(REPS as usize * 99).div_ceil(100) - 1];
            println!(
                "STORE_ART_LOOKUP kits={kits} selected={selected} reps={REPS} lookups={} comparisons={} body_copies={} alloc_events={events} alloc_bytes={bytes} median_ns={median} p99_ns={p99}",
                census.lookups, census.comparisons, census.body_copies
            );
            project.close().unwrap();
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn diagnosis_buckets_content_hash_then_compares_kind() {
        let root = scratch();
        std::fs::create_dir(&root).unwrap();
        let mut project = ProjectService::create(&root.join("project")).unwrap();
        let born = project.object().id;
        project.remove_object(born).unwrap();
        let mut encoder = engine_core::Encoder::new();
        encoder.write_str("postrust/diagnosis-fixture/1");
        encoder.write_bytes(b"not an admitted mesh");
        let reference = project
            .register_asset(AssetKind::StaticMesh, encoder.into_bytes())
            .unwrap()
            .reference;
        let skinned = AssetRef {
            kind: AssetKind::SkinnedMesh,
            hash: reference.hash,
        };
        project
            .create_definition("Static fixture".to_owned(), vec![reference])
            .unwrap();
        project
            .create_definition("Skinned fixture".to_owned(), vec![skinned])
            .unwrap();

        let before = tree_snapshot(&root);
        marquee::reset_art_census();
        let diagnosis = marquee::diagnose_art(&project);
        let census = marquee::art_census();
        assert_eq!(diagnosis.asset_reads, 2);
        assert_eq!(diagnosis.issues.len(), 2);
        assert_eq!(diagnosis.issues[0].reference, reference);
        assert_eq!(diagnosis.issues[0].kind, marquee::ArtIssueKind::Corrupt);
        assert_eq!(diagnosis.issues[1].reference, skinned);
        assert_eq!(diagnosis.issues[1].kind, marquee::ArtIssueKind::Unsupported);
        assert_eq!(
            diagnosis.issues[0].definitions,
            vec!["Static fixture (id 1)".to_owned()]
        );
        assert_eq!(
            diagnosis.issues[1].definitions,
            vec!["Skinned fixture (id 2)".to_owned()]
        );
        assert!(diagnosis.issues[0].objects.is_empty());
        assert!(diagnosis.issues[1].objects.is_empty());
        assert_eq!(census.add_use_calls, 2);
        assert_eq!(census.hash_lookups, 2);
        assert_eq!(census.hash_inserts, 1);
        assert_eq!(census.kind_inserts, 2);
        assert_eq!(census.kind_comparisons, 1);
        assert_eq!(census.name_lookups, 2);
        assert_eq!(census.name_inserts, 2);
        assert_eq!(tree_snapshot(&root), before);
        println!(
            "STORE_ART_DIAGNOSIS_KIND hash_lookups={} hash_inserts={} kind_inserts={} kind_comparisons={} name_lookups={} name_inserts={} asset_reads={}",
            census.hash_lookups,
            census.hash_inserts,
            census.kind_inserts,
            census.kind_comparisons,
            census.name_lookups,
            census.name_inserts,
            diagnosis.asset_reads
        );
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn diagnosis_accumulation_scales_with_content_hash_buckets() {
        for kits in [1_usize, 4, 16, 64, 256] {
            let setup_started = std::time::Instant::now();
            let (root, project) = shared_diagnosis_project(kits);
            let setup_ms = setup_started.elapsed().as_secs_f64() * 1000.0;
            let before = tree_snapshot(&root);
            marquee::reset_art_census();
            let diagnosis_started = std::time::Instant::now();
            let diagnosis = marquee::diagnose_art(&project);
            let diagnosis_us = diagnosis_started.elapsed().as_micros();
            let census = marquee::art_census();
            let expected_calls = ((N + 2) * kits) as u64;
            assert_eq!(census.add_use_calls, expected_calls);
            assert_eq!(census.hash_lookups, expected_calls);
            assert_eq!(census.hash_inserts, (2 * kits) as u64);
            assert_eq!(census.kind_inserts, (2 * kits) as u64);
            // New outer buckets compare no inner kinds; each repeated object
            // reference compares once against the single admitted kind here.
            assert_eq!(census.kind_comparisons, (N * kits) as u64);
            assert_eq!(census.name_lookups, expected_calls);
            assert_eq!(census.name_inserts, expected_calls);
            assert_eq!(diagnosis.asset_reads, 2 * kits);
            assert_eq!(diagnosis.issues.len(), 2 * kits);
            assert_eq!(tree_snapshot(&root), before);
            println!(
                "STORE_ART_DIAGNOSIS kits={kits} objects={} definitions={} add_use_calls={} hash_lookups={} hash_inserts={} kind_inserts={} kind_comparisons={} name_lookups={} name_inserts={} asset_reads={} setup_ms={setup_ms:.3} diagnosis_us={diagnosis_us}",
                N * kits,
                2 * kits,
                census.add_use_calls,
                census.hash_lookups,
                census.hash_inserts,
                census.kind_inserts,
                census.kind_comparisons,
                census.name_lookups,
                census.name_inserts,
                diagnosis.asset_reads
            );
            project.close().unwrap();
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn missing_and_corrupt_shared_art_diagnosis_names_users_without_mutating() {
        let root = scratch();
        create(&root, true).unwrap();
        let project = ProjectService::open(&root).unwrap();
        let definition = project
            .document()
            .definitions()
            .iter()
            .find(|definition| definition.name == "Market counter kit")
            .unwrap();
        let mesh = definition
            .assets
            .iter()
            .find(|reference| reference.kind == AssetKind::StaticMesh)
            .copied()
            .unwrap();
        let finish = definition
            .assets
            .iter()
            .find(|reference| reference.kind == AssetKind::CookedTexture)
            .copied()
            .unwrap();
        let definition_label = format!("{} (id {})", definition.name, definition.id);
        let expected_issue_order: Vec<AssetRef> = definition
            .assets
            .iter()
            .copied()
            .filter(|reference| *reference == mesh || *reference == finish)
            .collect();
        let object_labels: Vec<String> = project
            .objects()
            .iter()
            .filter(|object| object.name.starts_with("Market counter "))
            .map(|object| format!("{} (id {})", object.name, object.id))
            .collect();
        project.close().unwrap();

        std::fs::remove_file(root.join("assets").join(mesh.hash.hex())).unwrap();
        std::fs::write(root.join("assets").join(finish.hash.hex()), b"tampered").unwrap();
        let project = ProjectService::open(&root).unwrap();
        let before = tree_snapshot(&root);
        let diagnosis = marquee::diagnose_art(&project);
        assert_eq!(
            diagnosis.asset_reads,
            project.document().asset_table().len()
        );
        assert_eq!(diagnosis.issues.len(), 2);
        let actual_issue_order: Vec<AssetRef> = diagnosis
            .issues
            .iter()
            .map(|issue| issue.reference)
            .collect();
        assert_eq!(actual_issue_order, expected_issue_order);
        for (reference, expected_kind) in [
            (mesh, marquee::ArtIssueKind::Missing),
            (finish, marquee::ArtIssueKind::Corrupt),
        ] {
            let issue = diagnosis
                .issues
                .iter()
                .find(|issue| issue.reference == reference)
                .unwrap();
            assert_eq!(issue.kind, expected_kind);
            assert_eq!(issue.definitions, vec![definition_label.clone()]);
            assert_eq!(issue.objects, object_labels);
        }
        let error = match marquee::read_with_diagnosis(&project) {
            Ok(_) => panic!("damaged shared art was accepted"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains("art diagnosis"), "{error}");
        assert!(error.contains("Missing"), "{error}");
        assert!(error.contains("Corrupt"), "{error}");
        assert!(error.contains("Market counter kit"), "{error}");
        assert!(error.contains("Market counter 0"), "{error}");
        assert!(error.contains("Market counter 5"), "{error}");
        assert_eq!(tree_snapshot(&root), before);
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    fn tree_snapshot(root: &std::path::Path) -> Vec<(String, String)> {
        fn walk(
            root: &std::path::Path,
            directory: &std::path::Path,
            rows: &mut Vec<(String, String)>,
        ) {
            let mut entries: Vec<_> = std::fs::read_dir(directory)
                .unwrap()
                .map(|entry| entry.unwrap())
                .collect();
            entries.sort_by_key(|entry| entry.file_name());
            for entry in entries {
                let path = entry.path();
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                let file_type = entry.file_type().unwrap();
                if file_type.is_symlink() {
                    rows.push((
                        relative,
                        format!("symlink:{}", std::fs::read_link(path).unwrap().display()),
                    ));
                } else if file_type.is_dir() {
                    rows.push((format!("{relative}/"), "directory".to_owned()));
                    walk(root, &path, rows);
                } else {
                    // A live journal holds an exclusive Windows byte-range lock
                    // on its empty sidecar. Its exact contents are known from
                    // length. Still include it and read every nonempty file.
                    let bytes = if entry.metadata().unwrap().len() == 0 {
                        Vec::new()
                    } else {
                        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
                    };
                    rows.push((relative, engine_persist::hash::hash_object(&bytes).hex()));
                }
            }
        }
        let mut rows = Vec::new();
        walk(root, root, &mut rows);
        rows
    }

    #[test]
    fn creation_faults_preserve_partial_evidence_and_refuse_retry() {
        for (furnished, orbit) in [(false, None), (true, None), (true, Some(Quality::Full))] {
            let mut witnessed = 0;
            let mut completed = false;
            for step in 1..=64 {
                let root = scratch();
                std::fs::create_dir(&root).unwrap();
                let project = root.join("project");
                match create_with_fault(&project, furnished, orbit, Some(step)) {
                    Err(error) => {
                        let message = error.to_string();
                        assert!(
                            message.starts_with("injected creation failure after step "),
                            "step {step} failed before the injected boundary: {message}"
                        );
                        witnessed += 1;
                        assert!(project.exists(), "step {step} left no partial evidence");
                        std::fs::write(root.join("user-sentinel"), b"preserve me").unwrap();
                        let before_retry = tree_snapshot(&root);
                        assert!(create_with_fault(&project, furnished, orbit, None).is_err());
                        assert_eq!(
                            tree_snapshot(&root),
                            before_retry,
                            "retry changed the partial project or user sentinel at step {step}"
                        );
                        std::fs::remove_dir_all(root).unwrap();
                    }
                    Ok(()) => {
                        assert_eq!(step, witnessed + 1);
                        let expected = 3 * N
                            + 5
                            + if furnished { 18 } else { 0 }
                            + if orbit.is_some() { 20 } else { 0 };
                        assert_eq!(witnessed, expected);
                        std::fs::remove_dir_all(root).unwrap();
                        completed = true;
                        break;
                    }
                }
            }
            assert!(completed, "the fault matrix did not reach a clean control");
        }
    }

    #[test]
    fn creation_collisions_and_symlinks_are_never_overwritten() {
        let root = scratch();
        std::fs::create_dir(&root).unwrap();
        let empty = root.join("empty-directory");
        std::fs::create_dir(&empty).unwrap();
        let nonempty = root.join("nonempty-directory");
        std::fs::create_dir(&nonempty).unwrap();
        std::fs::write(nonempty.join("user-work"), b"keep").unwrap();
        let file = root.join("ordinary-file");
        std::fs::write(&file, b"keep").unwrap();
        for project in [&empty, &nonempty, &file] {
            let before = tree_snapshot(&root);
            assert!(create(project, true).is_err());
            assert_eq!(tree_snapshot(&root), before);
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let target = root.join("symlink-target");
            std::fs::create_dir(&target).unwrap();
            std::fs::write(target.join("user-work"), b"keep").unwrap();
            let link = root.join("project-symlink");
            symlink(&target, &link).unwrap();
            let before = tree_snapshot(&root);
            assert!(create(&link, true).is_err());
            assert_eq!(tree_snapshot(&root), before);

            let dangling = root.join("dangling-symlink");
            let missing = root.join("missing-target");
            symlink(&missing, &dangling).unwrap();
            let before = tree_snapshot(&root);
            assert!(create(&dangling, true).is_err());
            assert_eq!(tree_snapshot(&root), before);
            assert!(!missing.exists());
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
