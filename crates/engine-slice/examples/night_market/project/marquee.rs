//! Application-level layout for a generated Marquee project. Shared mesh
//! and finish live in one definition. The cinema uses the ordinary sign API.
use super::{AssetRef, CreationFault, ProjectService, Result, publish};
use crate::rain::{
    cinema,
    counter::{self, Kit},
};
use engine_persist::hash::Hash;
use engine_slice::app::{AssetError, AssetKind, CookTextureError, gltf};
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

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

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ArtCensus {
    pub add_use_calls: u64,
    pub hash_lookups: u64,
    pub hash_inserts: u64,
    pub kind_inserts: u64,
    pub set_inserts: u64,
    pub kind_comparisons: u64,
    pub name_comparisons: u64,
}

#[cfg(test)]
thread_local! {
    static ART_CENSUS: std::cell::Cell<ArtCensus> = const {
        std::cell::Cell::new(ArtCensus {
            add_use_calls: 0,
            hash_lookups: 0,
            hash_inserts: 0,
            kind_inserts: 0,
            set_inserts: 0,
            kind_comparisons: 0,
            name_comparisons: 0,
        })
    };
}

#[cfg(test)]
pub(super) fn reset_art_census() {
    ART_CENSUS.with(|census| census.set(ArtCensus::default()));
}

#[cfg(test)]
pub(super) fn art_census() -> ArtCensus {
    ART_CENSUS.with(std::cell::Cell::get)
}

#[cfg(test)]
fn note_add_use() {
    ART_CENSUS.with(|census| {
        let mut current = census.get();
        current.add_use_calls += 1;
        current.hash_lookups += 1;
        census.set(current);
    });
}

#[cfg(test)]
fn note_hash_insert() {
    ART_CENSUS.with(|census| {
        let mut current = census.get();
        current.hash_inserts += 1;
        census.set(current);
    });
}

#[cfg(test)]
fn note_kind_insert() {
    ART_CENSUS.with(|census| {
        let mut current = census.get();
        current.kind_inserts += 1;
        census.set(current);
    });
}

#[cfg(test)]
fn note_set_insert() {
    ART_CENSUS.with(|census| {
        let mut current = census.get();
        current.set_inserts += 1;
        census.set(current);
    });
}

#[cfg(test)]
fn note_kind_comparison() {
    ART_CENSUS.with(|census| {
        let mut current = census.get();
        current.kind_comparisons += 1;
        census.set(current);
    });
}

#[cfg(test)]
fn note_name_comparison() {
    ART_CENSUS.with(|census| {
        let mut current = census.get();
        current.name_comparisons += 1;
        census.set(current);
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ArtName(String);

impl Ord for ArtName {
    fn cmp(&self, other: &Self) -> Ordering {
        #[cfg(test)]
        note_name_comparison();
        self.0.cmp(&other.0)
    }
}

impl PartialOrd for ArtName {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Default)]
struct OrderedNames {
    order: Vec<String>,
    membership: BTreeSet<ArtName>,
}

impl OrderedNames {
    fn insert(&mut self, value: String) {
        #[cfg(test)]
        note_set_insert();
        if self.membership.insert(ArtName(value.clone())) {
            self.order.push(value);
        }
    }
}

struct ArtUse {
    reference: AssetRef,
    definitions: OrderedNames,
    objects: OrderedNames,
}

// Content-hash buckets give expected constant-time outer lookup. Each inner
// vector is bounded by the admitted kinds and uses PartialEq only; the ordered
// vector preserves first-insertion output independently of HashMap iteration.
#[derive(Default)]
struct ArtUses {
    by_hash: HashMap<Hash, Vec<(AssetKind, usize)>>,
    ordered: Vec<ArtUse>,
}

fn add_use(
    uses: &mut ArtUses,
    reference: AssetRef,
    definition: Option<String>,
    object: Option<String>,
) {
    #[cfg(test)]
    note_add_use();
    let entries = uses.by_hash.entry(reference.hash).or_insert_with(|| {
        #[cfg(test)]
        note_hash_insert();
        Vec::new()
    });
    let existing = entries.iter().find(|(kind, _)| {
        #[cfg(test)]
        note_kind_comparison();
        *kind == reference.kind
    });
    let index = match existing {
        Some(&(_, index)) => index,
        None => {
            #[cfg(test)]
            note_kind_insert();
            let index = uses.ordered.len();
            entries.push((reference.kind, index));
            uses.ordered.push(ArtUse {
                reference,
                definitions: OrderedNames::default(),
                objects: OrderedNames::default(),
            });
            index
        }
    };
    let held = &mut uses.ordered[index];
    if let Some(definition) = definition {
        held.definitions.insert(definition);
    }
    if let Some(object) = object {
        held.objects.insert(object);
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
        AssetKind::SkinnedMesh => match project.verify_asset(&reference) {
            Err(AssetError::Missing { hash }) => Some((
                ArtIssueKind::Missing,
                format!("the skinned-mesh file {hash} is missing"),
            )),
            Err(error) => Some((ArtIssueKind::Corrupt, error.to_string())),
            Ok(()) => Some((
                ArtIssueKind::Unsupported,
                "identity verified; this example has no skinned-art structural reader".to_owned(),
            )),
        },
    }
}

/// Inspect an already-open project without opening, closing, recovering,
/// checkpointing, repairing, or writing anything. Shared references are read
/// once, while every affected definition and object is named in the report.
pub(super) fn diagnose_art(project: &ProjectService) -> ArtDiagnosis {
    let mut uses = ArtUses::default();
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
    for held in uses.ordered {
        diagnosis.asset_reads += 1;
        if let Some((kind, detail)) = inspect_art(project, held.reference) {
            diagnosis.issues.push(ArtIssue {
                reference: held.reference,
                kind,
                detail,
                definitions: held.definitions.order,
                objects: held.objects.order,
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
