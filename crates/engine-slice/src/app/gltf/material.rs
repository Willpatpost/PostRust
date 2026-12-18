//! Parse one material and convert its PBR factors in the documented order.
use super::ImportRefusal;
use super::json::{
    Json, expect_array, expect_bool, expect_f64, expect_index, expect_object, expect_str, member,
    refuse_unknown_members,
};
use engine_renderer::lit_scene::Material;
use engine_renderer::textures::TextureRole;
use engine_renderer::{TextureAsset, TextureExtent};

/// The one material's PBR scalar factors, defaulted per the glTF
/// spec when absent.
pub(super) struct Factors {
    base_color: [f64; 4],
    metallic: f64,
    roughness: f64,
}

/// Reads the one material's PBR scalar factors (the module doc's
/// mapping section). `material_member` is the primitive's material
/// index (absent, or 0 — exactly one material); `root` carries the
/// materials table.
pub(super) fn read_factors(
    root: &[(String, Json)],
    material_member: Option<&Json>,
) -> Result<Factors, ImportRefusal> {
    let table = match member(root, "materials") {
        Some(value) => {
            let items = expect_array(value, "materials")?;
            if items.len() != 1 {
                return Err(ImportRefusal::Subset(format!(
                    "the file declares {} materials — the M5 subset maps exactly one",
                    items.len()
                )));
            }
            Some(expect_object(&items[0], "materials[0]")?)
        }
        None => None,
    };
    match (material_member, table) {
        // No material reference on the primitive: the glTF default
        // material (a table may still exist — one entry, unused).
        (None, _) => Ok(Factors {
            base_color: [1.0; 4],
            metallic: 1.0,
            roughness: 1.0,
        }),
        (Some(index), Some(entry)) => {
            let index = expect_index(index, "material")?;
            if index != 0 {
                return Err(ImportRefusal::Subset(format!(
                    "the primitive references material {index} — the M5 subset maps \
                     exactly one material (index 0)"
                )));
            }
            read_pbr(entry)
        }
        (Some(_), None) => Err(ImportRefusal::Subset(
            "the primitive references a material but the file declares no materials \
             table"
                .into(),
        )),
    }
}

/// Reads one material entry's pbrMetallicRoughness factors with the
/// glTF defaults for absent members, refusing every term outside
/// the subset (texture references, alpha, double-sidedness,
/// emissive) and every factor outside [0,1].
fn read_pbr(entry: &[(String, Json)]) -> Result<Factors, ImportRefusal> {
    for (name, value) in entry {
        match name.as_str() {
            "name" | "pbrMetallicRoughness" => {}
            "alphaMode" => {
                let mode = expect_str(value, "alphaMode")?;
                if mode != "OPAQUE" {
                    return Err(ImportRefusal::Subset(format!(
                        "the material declares alphaMode '{mode}' — the M5 subset reads \
                         opaque geometry only (the lit pipelines blend nothing)"
                    )));
                }
            }
            "doubleSided" => {
                if expect_bool(value, "doubleSided")? {
                    return Err(ImportRefusal::Subset(
                        "the material declares doubleSided geometry — the M5 subset \
                         reads single-sided (the lit pipelines backface-cull)"
                            .into(),
                    ));
                }
            }
            "emissiveFactor" => {
                let factor = expect_array(value, "emissiveFactor")?;
                if factor.len() != 3 || factor.iter().any(|value| !is_zero(value)) {
                    return Err(ImportRefusal::Subset(
                        "the material declares emissiveFactor — the admitted \
                         Blinn-Phong pipeline has no emissive term"
                            .into(),
                    ));
                }
            }
            "baseColorTexture"
            | "metallicRoughnessTexture"
            | "normalTexture"
            | "occlusionTexture"
            | "emissiveTexture" => {
                return Err(ImportRefusal::Subset(format!(
                    "the material's '{name}' references a texture — texture references \
                     are outside the M5 subset (the material maps through its scalar \
                     factors)"
                )));
            }
            _ => {
                return Err(ImportRefusal::Subset(format!(
                    "the material member '{name}' is outside the M5 subset"
                )));
            }
        }
    }
    let mut factors = Factors {
        base_color: [1.0; 4],
        metallic: 1.0,
        roughness: 1.0,
    };
    if let Some(pbr) = member(entry, "pbrMetallicRoughness") {
        let pbr = expect_object(pbr, "pbrMetallicRoughness")?;
        for (name, _) in pbr {
            if matches!(
                name.as_str(),
                "baseColorTexture" | "metallicRoughnessTexture"
            ) {
                return Err(ImportRefusal::Subset(format!(
                    "the material's '{name}' references a texture — texture references \
                     are outside the M5 subset (the material maps through its scalar \
                     factors)"
                )));
            }
        }
        refuse_unknown_members(
            pbr,
            &["baseColorFactor", "metallicFactor", "roughnessFactor"],
            "the pbrMetallicRoughness member",
        )?;
        if let Some(color) = member(pbr, "baseColorFactor") {
            let color = expect_array(color, "baseColorFactor")?;
            if color.len() != 4 {
                return Err(ImportRefusal::Subset(format!(
                    "the baseColorFactor carries {} components — the glTF 2.0 form is \
                     four",
                    color.len()
                )));
            }
            for (slot, value) in color.iter().enumerate() {
                factors.base_color[slot] = expect_f64(value, "baseColorFactor")?;
            }
            for (slot, value) in factors.base_color.iter().enumerate() {
                if !(0.0..=1.0).contains(value) {
                    return Err(ImportRefusal::Subset(format!(
                        "the base color factor's component {slot} is {value} — outside \
                         [0, 1] (the glTF 2.0 domain)"
                    )));
                }
            }
        }
        if let Some(metallic) = member(pbr, "metallicFactor") {
            factors.metallic = expect_f64(metallic, "metallicFactor")?;
            if !(0.0..=1.0).contains(&factors.metallic) {
                return Err(ImportRefusal::Subset(format!(
                    "the metallic factor is {} — outside [0, 1] (the glTF 2.0 domain)",
                    factors.metallic
                )));
            }
        }
        if let Some(roughness) = member(pbr, "roughnessFactor") {
            factors.roughness = expect_f64(roughness, "roughnessFactor")?;
            if !(0.0..=1.0).contains(&factors.roughness) {
                return Err(ImportRefusal::Subset(format!(
                    "the roughness factor is {} — outside [0, 1] (the glTF 2.0 domain)",
                    factors.roughness
                )));
            }
        }
    }
    Ok(factors)
}

/// Whether a JSON value is the number zero (the emissiveFactor
/// default check).
fn is_zero(value: &Json) -> bool {
    match value {
        Json::Int(int) => *int == 0,
        Json::Float(float) => *float == 0.0,
        _ => false,
    }
}

/// glTF's own dielectric-metallic F0 — the spec's reflectance
/// approximation the specular mapping lerps from.
const DIELECTRIC_F0: f64 = 0.04;

/// Maps the one material's PBR factors into the admitted shapes: the
/// Blinn-Phong [`Material`] (the F0 specular color, the
/// power-of-two shininess ladder over roughness — both documented in
/// the module doc) and the synthesized 1×1 RGBA8 flat albedo (each
/// component quantized round-half-up through one fptoui cast — no
/// libm surface) entering through the D-G5-1 linear-data grandfather
/// role. Pure.
pub(super) fn map_material(factors: &Factors) -> (Material, TextureAsset) {
    let specular = [
        (DIELECTRIC_F0 + (factors.base_color[0] - DIELECTRIC_F0) * factors.metallic) as f32,
        (DIELECTRIC_F0 + (factors.base_color[1] - DIELECTRIC_F0) * factors.metallic) as f32,
        (DIELECTRIC_F0 + (factors.base_color[2] - DIELECTRIC_F0) * factors.metallic) as f32,
    ];
    let shininess = if factors.roughness < 0.125 {
        128
    } else if factors.roughness < 0.25 {
        64
    } else if factors.roughness < 0.5 {
        32
    } else if factors.roughness < 0.75 {
        16
    } else {
        8
    };
    let quantize = |value: f64| (value * 255.0 + 0.5) as u8;
    let bytes = factors.base_color.map(quantize);
    (
        Material {
            texture: 0,
            specular,
            shininess,
        },
        TextureAsset {
            bytes: vec![bytes[0], bytes[1], bytes[2], bytes[3]],
            extent: TextureExtent {
                width: 1,
                height: 1,
                bytes_per_texel: 4,
            },
            role: TextureRole::ProceduralSceneAlbedo,
            cooked: None,
        },
    )
}
