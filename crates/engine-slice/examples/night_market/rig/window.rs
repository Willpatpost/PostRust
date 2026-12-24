//! Synchronous residency experiment for the market's parallel rows.
//! Fixed forward stops keep the far plane perpendicular to Z in both
//! camera and mirror. This is not a free-camera streaming policy.
use super::{Instant, Path, Renderer, ShellApp, View, capture_district, project, save};
use engine_renderer::{ValidationPreference, post::PostFilter};
use engine_slice::app::ProjectService;
use std::ops::Range;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const STRIDE: f32 = 16.;
const EYE_OFFSET: f32 = 6.;
const BACK: f32 = -5.;
const FRONT: f32 = 2.;
// At the eighth previous row the nearest point is 132 m away.
// The next row starts 5 m behind us. No partial-row requests.
const LIMIT: usize = 8;
const _: () =
    assert!(LIMIT as f32 * STRIDE + EYE_OFFSET - FRONT > crate::FAR && STRIDE + BACK > EYE_OFFSET);

fn stops(rows: usize) -> [usize; 5] {
    [0, 1.min(rows - 1), rows / 2, rows - 1, 0]
}

fn bounds(row: usize) -> Range<usize> {
    (row + 1).saturating_sub(LIMIT)..row + 1
}

fn pose(row: usize) -> View {
    View {
        x: 16.,
        z: row as f32 * STRIDE + EYE_OFFSET,
        yaw: 0.,
        pitch: 0.,
    }
}

pub(super) fn reference(
    app: &mut ShellApp,
    renderer: &mut Renderer,
    rows: usize,
    dir: &Path,
) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for (step, row) in stops(rows).into_iter().enumerate() {
        let image = capture_district(app, renderer, pose(row))?;
        save(dir, &format!("stop-{step}"), &image);
    }
    Ok(())
}

pub fn run(app: &mut ShellApp, root: &Path, rows: usize, objects: &[u64]) -> Result<()> {
    let dir = std::env::var_os("DISTRICT_EVIDENCE_DIR").map(std::path::PathBuf::from);
    if let Some(dir) = &dir {
        std::fs::create_dir_all(dir)?;
    }
    // The document and ID list span the project. Only the selected signs
    // are opened. Each cold stop drops its renderer before the next read.
    let project = ProjectService::open(root)?;
    let mut first = None;
    for (step, row) in stops(rows).into_iter().enumerate() {
        let active = bounds(row);
        let begin = Instant::now();
        let mut scene = project::load_district(&project, rows, objects, active.clone())?;
        let read_us = begin.elapsed().as_micros();
        let signs = scene.textures.len() - 2;
        assert!(signs <= active.len() * super::SHOPS.len());
        let pack = Instant::now();
        project::pack_district(&mut scene)?;
        let pack_us = pack.elapsed().as_micros();
        let geometry_bytes = std::mem::size_of_val(scene.mesh.vertices.as_slice()) as u64
            + scene.indexed.as_ref().unwrap().stream.byte_len() as u64;
        let attach = Instant::now();
        let mut renderer =
            crate::open_renderer(app, ValidationPreference::On, scene, PostFilter::Native)?;
        let init_attach_us = attach.elapsed().as_micros();
        let draw = Instant::now();
        let image = capture_district(app, &mut renderer, pose(row))?;
        let capture_us = draw.elapsed().as_micros();
        let stats = renderer.stats();
        assert!(stats.validation_active);
        assert_eq!(stats.validation_errors, 0, "{:?}", stats.recent_validation);
        let allocation = renderer.allocations();
        let digest = engine_core::sha256::digest(&image.bytes);
        if row == 0 {
            assert_eq!(
                *first.get_or_insert(digest),
                digest,
                "cold backtrack changed"
            );
        }
        if let Some(dir) = &dir {
            save(dir, &format!("stop-{step}"), &image);
        }
        println!(
            r#"DISTRICT_WINDOW {{"step":{step},"rows":{rows},"first":{},"end":{},"signs":{signs},"geometry_bytes":{geometry_bytes},"texture_bytes":{},"texture_memory":{},"upload_submits":{},"read_compose_us":{read_us},"pack_validate_us":{pack_us},"init_attach_us":{init_attach_us},"capture_us":{capture_us}}}"#,
            active.start,
            active.end,
            allocation.texture_bytes,
            allocation.texture_memory,
            allocation.upload_submits
        );
    }
    project.close()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn row_envelope_covers_every_sign_and_body_and_excludes_only_clipped_rows() {
        let scene = crate::market::district(2);
        // The receiver spans the whole project and is always resident.
        for (i, draw) in scene.mesh.draws.iter().skip(1).enumerate() {
            let row = (i / super::super::SHOPS.len()) % 2;
            for v in &scene.mesh.vertices[draw.start as usize..draw.end as usize] {
                assert!((BACK..=FRONT).contains(&(v.pos[2] - row as f32 * STRIDE)));
            }
        }
        for n in [1, 2, 8, 9, 16, 64, 4096] {
            for row in stops(n) {
                let active = bounds(row);
                assert!(active.len() <= LIMIT && active.contains(&row) && active.end <= n);
                for other in 0..n {
                    if !active.contains(&other) {
                        let depth = pose(row).z - other as f32 * STRIDE;
                        assert!(depth - FRONT > crate::FAR || depth - BACK < 0.);
                    }
                }
            }
        }
    }
}
