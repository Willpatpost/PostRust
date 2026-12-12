//! Validate document and primitive structure in refusal order.
use super::ImportRefusal;
use super::json::{
    Json, expect_array, expect_index, expect_object, expect_str, member, refuse_unknown_members,
};

pub(super) struct Primitive<'a> {
    pub position_index: usize,
    pub normal_index: usize,
    pub uv_index: usize,
    pub indices_member: Option<&'a Json>,
    pub material_member: Option<&'a Json>,
}

pub(super) fn validate_root(root: &[(String, Json)]) -> Result<(), ImportRefusal> {
    // ---- the asset block: glTF 2.0 exactly ----
    let asset = member(root, "asset").ok_or_else(|| {
        ImportRefusal::Subset("the document has no 'asset' member — glTF 2.0 requires it".into())
    })?;
    let asset = expect_object(asset, "asset")?;
    refuse_unknown_members(asset, &["version", "minVersion"], "the asset member")?;
    let version = expect_str(
        member(asset, "version").ok_or_else(|| {
            ImportRefusal::Subset("the asset block has no 'version' member".into())
        })?,
        "asset.version",
    )?;
    if version != "2.0" {
        return Err(ImportRefusal::Subset(format!(
            "the asset declares glTF version '{version}' — the M5 subset reads '2.0' only"
        )));
    }
    if let Some(min) = member(asset, "minVersion") {
        let min = expect_str(min, "asset.minVersion")?;
        if min != "2.0" {
            return Err(ImportRefusal::Subset(format!(
                "the asset requires minVersion '{min}' — the M5 subset reads '2.0' only"
            )));
        }
    }

    // ---- the refusing families: present content the subset cannot
    // vouch for names itself and refuses (§1c's own list) ----
    if let Some(scene) = member(root, "scene")
        && !scene.is_null()
    {
        return Err(ImportRefusal::Subset(
            "the default scene index is outside the M5 subset — the importer reads the \
             mesh table directly (scene graphs arrive post-M5)"
                .into(),
        ));
    }
    refuse_non_empty(
        root,
        "scenes",
        "the scene table is outside the M5 subset — the \
     importer reads the mesh table directly (scene graphs arrive post-M5)",
    )?;
    refuse_non_empty(
        root,
        "nodes",
        "the node table is outside the M5 subset — the \
     importer reads the mesh table directly (scene graphs arrive post-M5)",
    )?;
    refuse_non_empty(
        root,
        "animations",
        "animations are outside the M5 subset (static \
     meshes only)",
    )?;
    refuse_non_empty(
        root,
        "skins",
        "skins are outside the M5 subset (static meshes \
     only)",
    )?;
    refuse_non_empty(
        root,
        "cameras",
        "cameras are outside the M5 subset (the editor \
     authors its own camera)",
    )?;
    refuse_non_empty(
        root,
        "images",
        "images are outside the M5 subset — PNG/JPEG decode \
     is the asset-image lane's scope, and the material maps through its scalar \
     factors",
    )?;
    refuse_non_empty(
        root,
        "textures",
        "texture references are outside the M5 subset — \
     the material maps through its scalar factors (image decode is the asset-image \
     lane's)",
    )?;
    refuse_non_empty(
        root,
        "samplers",
        "texture samplers are outside the M5 subset — the \
     material maps through its scalar factors",
    )?;
    for list in ["extensionsUsed", "extensionsRequired"] {
        if let Some(entries) = member(root, list) {
            let entries = expect_array(entries, list)?;
            if let Some(first) = entries.first() {
                let name = expect_str(first, &format!("{list}[0]"))?;
                return Err(ImportRefusal::Subset(format!(
                    "the extension '{name}' is outside the M5 subset (none are admitted)"
                )));
            }
        }
    }
    refuse_unknown_members(
        root,
        &[
            "asset",
            "scene",
            "scenes",
            "nodes",
            "meshes",
            "materials",
            "buffers",
            "bufferViews",
            "accessors",
            "animations",
            "skins",
            "cameras",
            "images",
            "textures",
            "samplers",
            "extensionsUsed",
            "extensionsRequired",
        ],
        "the root member",
    )?;

    Ok(())
}

pub(super) fn primitive(root: &[(String, Json)]) -> Result<Primitive<'_>, ImportRefusal> {
    // ---- the one mesh's one primitive ----
    let meshes = member(root, "meshes").ok_or_else(|| {
        ImportRefusal::Subset(
            "the document has no 'meshes' member — the M5 subset \
             imports exactly one mesh"
                .into(),
        )
    })?;
    let meshes = expect_array(meshes, "meshes")?;
    if meshes.len() != 1 {
        return Err(ImportRefusal::Subset(format!(
            "the file declares {} meshes — the M5 subset imports exactly one",
            meshes.len()
        )));
    }
    let mesh = expect_object(&meshes[0], "meshes[0]")?;
    refuse_unknown_members(mesh, &["name", "primitives"], "the mesh member")?;
    let primitives = member(mesh, "primitives")
        .ok_or_else(|| ImportRefusal::Subset("the mesh has no 'primitives' member".into()))?;
    let primitives = expect_array(primitives, "meshes[0].primitives")?;
    if primitives.len() != 1 {
        return Err(ImportRefusal::Subset(format!(
            "the mesh declares {} primitives — the M5 subset imports exactly one",
            primitives.len()
        )));
    }
    let primitive = expect_object(&primitives[0], "meshes[0].primitives[0]")?;
    if primitive.iter().any(|(name, _)| name == "targets") {
        return Err(ImportRefusal::Subset(
            "morph targets are outside the M5 subset (static meshes only)".into(),
        ));
    }
    refuse_unknown_members(
        primitive,
        &["attributes", "indices", "material", "mode"],
        "the primitive member",
    )?;
    // mode: TRIANGLES only (absent means 4, the glTF default).
    let mode = match member(primitive, "mode") {
        Some(value) => expect_index(value, "mode")?,
        None => 4,
    };
    if mode != 4 {
        return Err(ImportRefusal::Subset(format!(
            "the primitive declares mode {mode} — the M5 subset reads TRIANGLES (mode \
             4) only"
        )));
    }
    // The attributes: exactly the three the lit pipeline consumes.
    let attributes = member(primitive, "attributes")
        .ok_or_else(|| ImportRefusal::Subset("the primitive has no 'attributes' member".into()))?;
    let attributes = expect_object(attributes, "attributes")?;
    for (name, _) in attributes {
        if !matches!(name.as_str(), "POSITION" | "NORMAL" | "TEXCOORD_0") {
            return Err(ImportRefusal::Subset(format!(
                "the attribute '{name}' is outside the M5 subset (POSITION, NORMAL and \
                 TEXCOORD_0 only)"
            )));
        }
    }
    let position_index = attribute_accessor(attributes, "POSITION")?;
    let normal_index = attribute_accessor(attributes, "NORMAL")?;
    let uv_index = attribute_accessor(attributes, "TEXCOORD_0")?;
    let indices_member = member(primitive, "indices");
    let material_member = member(primitive, "material");

    Ok(Primitive {
        position_index,
        normal_index,
        uv_index,
        indices_member,
        material_member,
    })
}

/// Refuses a root member that is a NON-EMPTY array (the absent and
/// empty forms admit — a file that merely reserves the member is
/// inside the subset).
fn refuse_non_empty(
    root: &[(String, Json)],
    name: &str,
    message: &str,
) -> Result<(), ImportRefusal> {
    if let Some(value) = member(root, name) {
        let items = expect_array(value, name)?;
        if !items.is_empty() {
            return Err(ImportRefusal::Subset(message.to_owned()));
        }
    }
    Ok(())
}

/// Reads one attribute's accessor index, refusing the absent case
/// with the attribute's own boundary message.
fn attribute_accessor(attributes: &[(String, Json)], name: &str) -> Result<usize, ImportRefusal> {
    let refusal = |message: &str| ImportRefusal::Subset(message.to_owned());
    let index = member(attributes, name).ok_or_else(|| {
        refusal(match name {
            "POSITION" => {
                "the primitive has no POSITION attribute — a mesh cannot import \
                 without positions"
            }
            "NORMAL" => {
                "the primitive has no NORMAL attribute — the lit pipeline needs \
                 normals (refuse, never synthesize)"
            }
            _ => {
                "the primitive has no TEXCOORD_0 attribute — the lit-textured \
                 pipeline needs UVs (refuse, never synthesize)"
            }
        })
    })?;
    expect_index(index, &format!("attributes.{name}"))
}
