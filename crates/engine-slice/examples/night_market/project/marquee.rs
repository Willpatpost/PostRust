//! Application-level layout for a generated Marquee project. Shared mesh
//! and finish live in one definition. The cinema uses the ordinary sign API.
use super::{AssetRef, ProjectService, Result, publish};
use crate::rain::{
    cinema,
    counter::{self, Kit},
};
use engine_slice::app::{AssetKind, gltf};

const CINEMA: &str = "Luna poster sheet";
fn label(slot: usize) -> String {
    format!("Market counter {slot}")
}

pub(super) fn install(project: &mut ProjectService) -> Result<([u64; 6], u64)> {
    let (_, envelope) = gltf::import_for_store(counter::MODEL)?;
    let mesh = project
        .register_asset(AssetKind::StaticMesh, envelope)?
        .reference;
    let finish = publish(project, counter::finish(), "Market counter finishes")?;
    let mut assets = vec![mesh, finish];
    assets.sort_by_key(|r| r.hash);
    let kit = project.create_definition("Market counter kit".into(), assets)?;
    let mut ids = [0; 6];
    for (slot, at) in counter::locations().into_iter().enumerate() {
        let id = project.create_object(label(slot), at)?;
        project.set_object_definition(id, Some(kit))?;
        ids[slot] = id;
    }
    let posters = publish(project, cinema::sheet(), "Luna cinema prints")?;
    let cinema = project.create_object(CINEMA.into(), [24., 0., 0.])?;
    project.bind_sign(cinema, posters)?;
    Ok((ids, cinema))
}

fn unique(project: &ProjectService, name: &str) -> Result<u64> {
    let mut matches = project.objects().iter().filter(|o| o.name == name);
    let id = matches
        .next()
        .ok_or_else(|| format!("missing Marquee object {name}"))?
        .id;
    if matches.next().is_some() {
        return Err(format!("duplicate Marquee object {name}").into());
    }
    Ok(id)
}

pub(super) fn read(project: &ProjectService) -> Result<Kit> {
    let mut locations = counter::locations();
    let mut shared = None;
    for (slot, at) in locations.iter_mut().enumerate() {
        let id = unique(project, &label(slot))?;
        let object = project.object_with(id).ok_or("missing counter")?;
        let definition = object
            .definition
            .ok_or("counter has no shared definition")?;
        if *shared.get_or_insert(definition) != definition {
            return Err("counter placements must share one definition".into());
        }
        // Preserve the doorway and avoid overlapping adjacent 1.746 m bays.
        // Allow a counter to slide forward on the sidewalk, including its shade.
        let [x, y, z] = object.translation;
        if object.parent.is_some()
            || object.rotation != [0.; 3]
            || object.scale != [1.; 3]
            || (x - at[0]).abs() > 0.03
            || y != 0.
            || !(0.0..=0.2).contains(&z)
        {
            return Err(
                format!("counter {slot} must stay upright in its bay at ground level").into(),
            );
        }
        *at = object.translation;
    }
    let assets = &project
        .definition_with(shared.ok_or("missing kit")?)
        .ok_or("missing kit definition")?
        .assets;
    let typed = |kind| -> Result<AssetRef> {
        assets
            .iter()
            .find(|a| a.kind == kind)
            .copied()
            .ok_or_else(|| format!("counter kit needs {kind:?}").into())
    };
    if assets.len() != 2 {
        return Err("expected one static mesh and one cooked counter finish".into());
    }
    let model = project.read_asset(&typed(AssetKind::StaticMesh)?)?;
    let finish = project
        .read_cooked_texture(&typed(AssetKind::CookedTexture)?)?
        .asset;
    let (_, posters) = project
        .active_sign(unique(project, CINEMA)?)
        .ok_or("missing cinema sheet")?;
    let posters = project.read_cooked_texture(&posters)?.asset;
    Kit::from_store(
        gltf::admitted_mesh_source(&model)?,
        finish,
        locations,
        posters,
    )
}
