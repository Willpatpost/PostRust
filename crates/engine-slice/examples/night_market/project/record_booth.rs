//! Typed ORBIT project authoring and stored print selection.
//! Mesh qualities use shared definitions; print runs use existing sign binds.

use super::{AssetRef, ProjectService, Result, publish};
use crate::rain::record_booth::{Kit, PrintRun, Quality, locations, sheet};
use engine_slice::app::{AssetKind, SceneObject, gltf};

#[derive(Debug, Clone, Copy)]
pub struct Installation {
    pub booths: [u64; 3],
    pub displays: [u64; 3],
    pub full_definition: u64,
    pub mid_definition: u64,
    pub prints: [AssetRef; 2],
}

pub struct Selection {
    pub kit: Kit,
    pub mesh: AssetRef,
    pub prints: [AssetRef; 3],
}

fn object(project: &ProjectService, name: &str) -> Result<u64> {
    let mut matches = project
        .objects()
        .iter()
        .filter(|object| object.name == name);
    let id = matches
        .next()
        .ok_or_else(|| format!("missing ORBIT object {name}"))?
        .id;
    if matches.next().is_some() {
        return Err(format!("duplicate ORBIT object {name}").into());
    }
    Ok(id)
}

fn definition(project: &ProjectService, name: &str) -> Result<u64> {
    let mut matches = project
        .document()
        .definitions()
        .iter()
        .filter(|definition| definition.name == name);
    let id = matches
        .next()
        .ok_or_else(|| format!("missing ORBIT definition {name}"))?
        .id;
    if matches.next().is_some() {
        return Err(format!("duplicate ORBIT definition {name}").into());
    }
    Ok(id)
}

fn only_asset(project: &ProjectService, id: u64, kind: AssetKind) -> Result<AssetRef> {
    let definition = project
        .definition_with(id)
        .ok_or("missing ORBIT asset definition")?;
    if definition.assets.len() != 1 || definition.assets[0].kind != kind {
        return Err(format!(
            "ORBIT definition {} must contain one {kind:?}",
            definition.name
        )
        .into());
    }
    Ok(definition.assets[0])
}

fn booth_label(slot: usize) -> String {
    format!("ORBIT listening booth {slot}")
}

fn display_label(slot: usize) -> String {
    format!("ORBIT album display {slot}")
}

fn print_reference(project: &ProjectService, run: PrintRun) -> Result<AssetRef> {
    only_asset(
        project,
        definition(project, run.definition_name())?,
        AssetKind::CookedTexture,
    )
}

pub fn install(
    project: &mut ProjectService,
    quality: Quality,
    fault: &mut super::CreationFault,
) -> Result<Installation> {
    let mesh = |quality: Quality| -> Result<AssetRef> {
        let (_, envelope) = gltf::import_for_store(quality.model())?;
        Ok(project
            .register_asset(AssetKind::StaticMesh, envelope)?
            .reference)
    };
    let full_mesh = mesh(Quality::Full)?;
    fault.after("orbit_full_mesh")?;
    let mid_mesh = mesh(Quality::MidDistance)?;
    fault.after("orbit_mid_mesh")?;
    let full_definition =
        project.create_definition(Quality::Full.definition_name().into(), vec![full_mesh])?;
    fault.after("orbit_full_definition")?;
    let mid_definition = project.create_definition(
        Quality::MidDistance.definition_name().into(),
        vec![mid_mesh],
    )?;
    fault.after("orbit_mid_definition")?;
    let print_a = publish(project, sheet(PrintRun::A), "ORBIT original album print A")?;
    fault.after("orbit_print_a")?;
    let print_b = publish(project, sheet(PrintRun::B), "ORBIT alternate album print B")?;
    fault.after("orbit_print_b")?;
    for (run, reference) in [(PrintRun::A, print_a), (PrintRun::B, print_b)] {
        project.create_definition(run.definition_name().into(), vec![reference])?;
        fault.after("orbit_print_definition")?;
    }

    let mut booths = [0; 3];
    let mut displays = [0; 3];
    for (slot, at) in locations().into_iter().enumerate() {
        let booth = project.create_object(booth_label(slot), at)?;
        fault.after("orbit_booth")?;
        project.set_object_definition(
            booth,
            Some(match quality {
                Quality::Full => full_definition,
                Quality::MidDistance => mid_definition,
            }),
        )?;
        fault.after("orbit_assign_booth")?;
        booths[slot] = booth;
        let display = project.create_object(display_label(slot), at)?;
        fault.after("orbit_display")?;
        let run = if slot == 1 { PrintRun::B } else { PrintRun::A };
        project.bind_sign(display, if run == PrintRun::A { print_a } else { print_b })?;
        fault.after("orbit_bind_album")?;
        displays[slot] = display;
    }
    Ok(Installation {
        booths,
        displays,
        full_definition,
        mid_definition,
        prints: [print_a, print_b],
    })
}

fn validate_transform(object: &SceneObject, expected: [f32; 3], label: &str) -> Result<()> {
    let [x, y, z] = object.translation;
    if !x.is_finite()
        || object.parent.is_some()
        || object.rotation != [0.; 3]
        || object.scale != [1.; 3]
        || (x - expected[0]).abs() > 0.03
        || y != 0.
        || !(0.0..=0.2).contains(&z)
    {
        return Err(
            format!("{label} must stay upright in its non-door bay at ground level").into(),
        );
    }
    Ok(())
}

pub fn read(project: &ProjectService, quality: Quality) -> Result<Selection> {
    let definition = definition(project, quality.definition_name())?;
    let mesh = only_asset(project, definition, AssetKind::StaticMesh)?;
    let allowed_prints = [
        print_reference(project, PrintRun::A)?,
        print_reference(project, PrintRun::B)?,
    ];
    let expected = locations();
    let mut actual = expected;
    let mut print_refs = Vec::with_capacity(3);
    let mut print_assets = Vec::with_capacity(2);
    let mut unique = Vec::with_capacity(2);
    let mut slots = [0; 3];
    for (slot, expected) in expected.into_iter().enumerate() {
        let booth_id = object(project, &booth_label(slot))?;
        let booth = project.object_with(booth_id).ok_or("missing ORBIT booth")?;
        if booth.definition != Some(definition) {
            return Err(format!(
                "ORBIT booth {slot} does not hold the explicitly requested {:?} definition",
                quality
            )
            .into());
        }
        validate_transform(booth, expected, &booth_label(slot))?;
        actual[slot] = booth.translation;
        let display_id = object(project, &display_label(slot))?;
        let display = project
            .object_with(display_id)
            .ok_or("missing ORBIT display")?;
        validate_transform(display, booth.translation, &display_label(slot))?;
        if display.translation != booth.translation {
            return Err("ORBIT display and booth pivots must move together".into());
        }
        let (_, reference) = project
            .active_sign(display_id)
            .ok_or("missing ORBIT stored print reference")?;
        if !allowed_prints.contains(&reference) {
            return Err("ORBIT display holds an unapproved print reference".into());
        }
        // One read and one upload per live identity, even after a rebind.
        slots[slot] = if let Some(i) = unique.iter().position(|r| *r == reference) {
            i
        } else {
            let i = unique.len();
            print_assets.push(project.read_cooked_texture(&reference)?.asset);
            unique.push(reference);
            i
        };
        print_refs.push(reference);
    }
    let prints: [AssetRef; 3] = print_refs
        .try_into()
        .map_err(|_| "expected three ORBIT print references")?;
    let bytes = project.read_asset(&mesh)?;
    let kit = Kit::from_store(
        gltf::admitted_mesh_source(&bytes)?,
        print_assets,
        slots,
        actual,
        quality,
    )?;
    Ok(Selection { kit, mesh, prints })
}

#[cfg(test)]
/// Select only a print already retained by the project. No source fallback or
/// new asset publication occurs on this path.
pub fn set_print_run(
    project: &mut ProjectService,
    display: u64,
    run: PrintRun,
) -> Result<AssetRef> {
    let reference = print_reference(project, run)?;
    project.bind_sign(display, reference)?;
    Ok(reference)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static SEQUENCE: AtomicU64 = AtomicU64::new(0);

    fn scratch() -> std::path::PathBuf {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "postrust-orbit-booth-{}-{sequence}-{nonce}",
            std::process::id()
        ))
    }

    #[test]
    fn each_live_print_uploads_once_and_a_slide_changes_only_the_local_pavement() {
        let root = scratch();
        super::super::create_orbit(&root, Quality::MidDistance).unwrap();
        let args = ["--compact-road", "--orbit-booth", "mid", "--rain"].map(String::from);
        let look = crate::Look::parse(&args).unwrap().0;
        let before = super::super::load(&root, look).unwrap();
        let count = before.materials.len();
        let bindings = |scene: &engine_renderer::SceneProgram| {
            [count - 3, count - 2, count - 1].map(|i| scene.materials[i].texture)
        };
        let [a, b, c] = bindings(&before);
        assert_eq!(a, c);
        assert_ne!(a, b);
        let mut project = ProjectService::open(&root).unwrap();
        let booth = object(&project, &booth_label(0)).unwrap();
        let display = object(&project, &display_label(0)).unwrap();
        let other = object(&project, &display_label(1)).unwrap();
        let mut at = locations()[0];
        at[2] = 0.17;
        project.move_object(booth, at).unwrap();
        project.move_object(display, at).unwrap();
        set_print_run(&mut project, other, PrintRun::A).unwrap();
        project.close().unwrap();
        let after = super::super::load(&root, look).unwrap();
        after.validate().unwrap();
        assert_eq!(bindings(&after), [a; 3]);
        assert_eq!(after.textures.len() + 1, before.textures.len());
        let mut changes = 0;
        for (i, (p, q)) in before.textures[0]
            .bytes
            .chunks_exact(4)
            .zip(after.textures[0].bytes.chunks_exact(4))
            .enumerate()
        {
            if p != q {
                changes += 1;
                let x = (i % 1024) as f32 * 40. / 1024. - 4.;
                let z = (i / 1024) as f32 * 12. / 320.;
                assert!((x - at[0]).abs() < 1. && z < 1.5);
            }
        }
        assert!(changes > 0);
        let moved = before.mesh.draws[count - 3].clone();
        for (i, (p, q)) in before
            .mesh
            .vertices
            .iter()
            .zip(&after.mesh.vertices)
            .enumerate()
        {
            let mut expected = p.pos;
            if moved.contains(&(i as u32)) {
                expected[2] += 0.17;
            }
            assert_eq!(q.pos, expected);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stored_print_and_explicit_quality_survive_reopen_without_fallback() {
        let root = scratch();
        let mut project = ProjectService::create(&root).unwrap();
        let installed = install(&mut project, Quality::Full, &mut Default::default()).unwrap();
        project.close().unwrap();

        let project = ProjectService::open(&root).unwrap();
        let initial = read(&project, Quality::Full).unwrap();
        assert_eq!(
            initial.prints,
            [
                installed.prints[0],
                installed.prints[1],
                installed.prints[0]
            ]
        );
        assert_eq!(initial.kit.locations, locations());
        let initial_stamps = initial.kit.contact_stamps();
        assert!(read(&project, Quality::MidDistance).is_err());
        let bytes = project.read_asset(&initial.mesh).unwrap();
        assert_eq!(
            gltf::admitted_mesh_source(&bytes).unwrap(),
            Quality::Full.model()
        );
        project.close().unwrap();

        let mut project = ProjectService::open(&root).unwrap();
        let original = locations()[0];
        let mut moved = original;
        moved[2] = 0.17;
        project.move_object(installed.booths[0], moved).unwrap();
        assert!(read(&project, Quality::Full).is_err());
        project.move_object(installed.displays[0], moved).unwrap();
        let shifted = read(&project, Quality::Full).unwrap();
        assert_eq!(
            shifted.kit.contact_stamps()[0][1],
            initial_stamps[0][1] + 0.17
        );
        project.move_object(installed.booths[0], original).unwrap();
        project
            .move_object(installed.displays[0], original)
            .unwrap();
        set_print_run(&mut project, installed.displays[0], PrintRun::B).unwrap();
        for booth in installed.booths {
            project
                .set_object_definition(booth, Some(installed.mid_definition))
                .unwrap();
        }
        project.close().unwrap();

        let project = ProjectService::open(&root).unwrap();
        let changed = read(&project, Quality::MidDistance).unwrap();
        assert_eq!(
            changed.prints,
            [
                installed.prints[1],
                installed.prints[1],
                installed.prints[0]
            ]
        );
        assert_eq!(
            gltf::admitted_mesh_source(&project.read_asset(&changed.mesh).unwrap()).unwrap(),
            Quality::MidDistance.model()
        );
        let alternating = project
            .read_cooked_texture(&changed.prints[0])
            .unwrap()
            .asset;
        let other = project
            .read_cooked_texture(&installed.prints[0])
            .unwrap()
            .asset;
        assert_ne!(alternating.bytes, other.bytes);
        project.close().unwrap();

        let mut project = ProjectService::open(&root).unwrap();
        set_print_run(&mut project, installed.displays[0], PrintRun::A).unwrap();
        for booth in installed.booths {
            project
                .set_object_definition(booth, Some(installed.full_definition))
                .unwrap();
        }
        project.close().unwrap();
        let project = ProjectService::open(&root).unwrap();
        let restored = read(&project, Quality::Full).unwrap();
        assert_eq!(restored.prints, initial.prints);
        let path = root.join("assets").join(restored.mesh.hash.hex());
        let bytes = project.read_asset(&restored.mesh).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
        assert!(read(&project, Quality::Full).is_err());
        std::fs::write(&path, bytes).unwrap();
        assert!(read(&project, Quality::Full).is_ok());
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
