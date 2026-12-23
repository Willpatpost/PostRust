//! Application-level layout for a generated Marquee project. Shared mesh
//! and finish live in one definition. The cinema uses the ordinary sign API.
use super::{AssetRef, CreationFault, ProjectService, Result, publish};
use crate::rain::{
    cinema,
    counter::{self, Kit},
};
use engine_slice::app::{AssetError, AssetKind, CookTextureError, gltf};

const CINEMA: &str = "Luna poster sheet";
fn label(slot: usize) -> String {
    format!("Market counter {slot}")
}

pub(super) fn install(
    project: &mut ProjectService,
    fault: &mut CreationFault,
) -> Result<([u64; 6], u64)> {
    let (_, envelope) = gltf::import_for_store(counter::MODEL)?;
    let mesh = project
        .register_asset(AssetKind::StaticMesh, envelope)?
        .reference;
    fault.after("register_counter_mesh")?;
    let finish = publish(project, counter::finish(), "Market counter finishes")?;
    fault.after("publish_counter_finish")?;
    let mut assets = vec![mesh, finish];
    assets.sort_by_key(|r| r.hash);
    let kit = project.create_definition("Market counter kit".into(), assets)?;
    fault.after("create_counter_definition")?;
    let mut ids = [0; 6];
    for (slot, at) in counter::locations().into_iter().enumerate() {
        let id = project.create_object(label(slot), at)?;
        fault.after("create_counter_object")?;
        project.set_object_definition(id, Some(kit))?;
        fault.after("set_counter_definition")?;
        ids[slot] = id;
    }
    let posters = publish(project, cinema::sheet(), "Luna cinema prints")?;
    fault.after("publish_cinema_prints")?;
    let cinema = project.create_object(CINEMA.into(), [24., 0., 0.])?;
    fault.after("create_cinema_object")?;
    project.bind_sign(cinema, posters)?;
    fault.after("bind_cinema_sign")?;
    Ok((ids, cinema))
}

fn unique(project: &ProjectService, name: &str) -> Result<u64> {
    #[cfg(test)]
    super::note_lookup();
    let mut matches = project
        .objects()
        .iter()
        .filter(|o| super::names_equal(&o.name, name));
    let id = matches
        .next()
        .ok_or_else(|| format!("missing Marquee object {name}"))?
        .id;
    if matches.next().is_some() {
        return Err(format!("duplicate Marquee object {name}").into());
    }
    Ok(id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArtIssueKind {
    Missing,
    Corrupt,
    Unsupported,
}

#[derive(Debug)]
pub(super) struct ArtIssue {
    pub reference: AssetRef,
    pub kind: ArtIssueKind,
    pub detail: String,
    pub definitions: Vec<String>,
    pub objects: Vec<String>,
}

#[derive(Debug)]
pub(super) struct ArtDiagnosis {
    pub asset_reads: usize,
    pub issues: Vec<ArtIssue>,
}

struct ArtUse {
    reference: AssetRef,
    definitions: Vec<String>,
    objects: Vec<String>,
}

fn add_use(
    uses: &mut Vec<ArtUse>,
    reference: AssetRef,
    definition: Option<String>,
    object: Option<String>,
) {
    let index = uses
        .iter()
        .position(|held| held.reference == reference)
        .unwrap_or_else(|| {
            uses.push(ArtUse {
                reference,
                definitions: Vec::new(),
                objects: Vec::new(),
            });
            uses.len() - 1
        });
    let held = &mut uses[index];
    if let Some(definition) = definition
        && !held.definitions.contains(&definition)
    {
        held.definitions.push(definition);
    }
    if let Some(object) = object
        && !held.objects.contains(&object)
    {
        held.objects.push(object);
    }
}

fn inspect_art(project: &ProjectService, reference: AssetRef) -> Option<(ArtIssueKind, String)> {
    match reference.kind {
        AssetKind::StaticMesh => match project.read_asset(&reference) {
            Err(AssetError::Missing { hash }) => Some((
                ArtIssueKind::Missing,
                format!("the static-mesh file {hash} is missing"),
            )),
            Err(error) => Some((ArtIssueKind::Corrupt, error.to_string())),
            Ok(bytes) => {
                let validated = gltf::admitted_mesh_source(&bytes)
                    .map_err(|error| error.to_string())
                    .and_then(|source| {
                        gltf::import(source)
                            .map(|_| ())
                            .map_err(|error| error.to_string())
                    });
                validated
                    .err()
                    .map(|detail| (ArtIssueKind::Corrupt, detail))
            }
        },
        AssetKind::CookedTexture => match project.read_cooked_texture(&reference) {
            Ok(_) => None,
            Err(CookTextureError::Store(AssetError::Missing { hash })) => Some((
                ArtIssueKind::Missing,
                format!("the cooked-texture file {hash} is missing"),
            )),
            Err(error) => Some((ArtIssueKind::Corrupt, error.to_string())),
        },
        AssetKind::SkinnedMesh => Some((
            ArtIssueKind::Unsupported,
            "this example has no skinned-art structural reader".to_owned(),
        )),
    }
}

/// Inspect an already-open project without opening, closing, recovering,
/// checkpointing, repairing, or writing anything. Shared references are read
/// once, while every affected definition and object is named in the report.
pub(super) fn diagnose_art(project: &ProjectService) -> ArtDiagnosis {
    let mut uses = Vec::new();
    for definition in project.document().definitions() {
        for &reference in &definition.assets {
            add_use(
                &mut uses,
                reference,
                Some(format!("{} (id {})", definition.name, definition.id)),
                None,
            );
        }
    }
    for object in project.objects() {
        let label = format!("{} (id {})", object.name, object.id);
        for &reference in &object.assets {
            add_use(&mut uses, reference, None, Some(label.clone()));
        }
        if let Some(definition) = object.definition.and_then(|id| project.definition_with(id)) {
            for &reference in &definition.assets {
                add_use(&mut uses, reference, None, Some(label.clone()));
            }
        }
    }

    let mut diagnosis = ArtDiagnosis {
        asset_reads: 0,
        issues: Vec::new(),
    };
    for held in uses {
        diagnosis.asset_reads += 1;
        if let Some((kind, detail)) = inspect_art(project, held.reference) {
            diagnosis.issues.push(ArtIssue {
                reference: held.reference,
                kind,
                detail,
                definitions: held.definitions,
                objects: held.objects,
            });
        }
    }
    diagnosis
}

fn format_issue(issue: &ArtIssue) -> String {
    format!(
        "{:?} {:?} {}: {}; definitions [{}]; objects [{}]",
        issue.kind,
        issue.reference.kind,
        issue.reference.hash.hex(),
        issue.detail,
        issue.definitions.join(", "),
        issue.objects.join(", ")
    )
}

pub(super) fn read_with_diagnosis(project: &ProjectService) -> Result<Kit> {
    read(project).map_err(|error| {
        let diagnosis = diagnose_art(project);
        if diagnosis.issues.is_empty() {
            return error;
        }
        let details = diagnosis
            .issues
            .iter()
            .map(format_issue)
            .collect::<Vec<_>>()
            .join(" | ");
        format!("{error} | art diagnosis: {details}").into()
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn project_with_names(names: &[&str]) -> (std::path::PathBuf, ProjectService) {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "postrust-marquee-unique-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        let mut project = ProjectService::create(&root.join("project")).unwrap();
        let born = project.object().id;
        project.remove_object(born).unwrap();
        for name in names {
            project.create_object((*name).to_owned(), [0.0; 3]).unwrap();
        }
        (root, project)
    }

    #[test]
    fn unique_preserves_exact_success_missing_and_duplicate_errors() {
        let (root, project) = project_with_names(&["Market counter 0"]);
        let expected = project.objects()[0].id;
        assert_eq!(unique(&project, "Market counter 0").unwrap(), expected);
        assert_eq!(
            unique(&project, "missing").unwrap_err().to_string(),
            "missing Marquee object missing"
        );
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();

        let (root, project) = project_with_names(&["Market counter 0", "Market counter 0"]);
        assert_eq!(
            unique(&project, "Market counter 0")
                .unwrap_err()
                .to_string(),
            "duplicate Marquee object Market counter 0"
        );
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
