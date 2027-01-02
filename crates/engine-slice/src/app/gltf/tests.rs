// ═══════════════════ the battery ═══════════════════
// Fixture geometry and refusal variants are hand-constructed from literal
// parts: exact f32 bit patterns, committed JSON text, and targeted edits.
// The committed sample/counter files supply independent identity oracles;
// FA-14 alone uses disposable scratch files. No network or randomness is
// used. Expected values are hand-computed from the documented operation
// order, so a flipped mapping goes RED.

use super::container::{GLB_BIN_TYPE, GLB_JSON_TYPE};
use super::json::{membership_work, reset_membership_work};
use super::*;
use engine_core::{Encoder, SaveError};
use engine_persist::hash::hash_object;
use engine_renderer::{IndexStream, textures::TextureRole};

/// The quad fixture — the primary subset document: 4 unique
/// vertices (a ground quad, +Y normals, unit UVs), 6 u16
/// indices (two triangles), one PBR material. Every component
/// is exactly representable, so the asserts pin exact values,
/// and the POSITION accessor carries min/max metadata (the
/// spec's own required form — admitted and ignored, the bounds
/// come from the importer's walk).
const QUAD_GLB_JSON: &str = r#"{
  "asset": { "version": "2.0" },
  "meshes": [
    {
      "primitives": [
        {
          "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
          "indices": 3,
          "material": 0,
          "mode": 4
        }
      ]
    }
  ],
  "materials": [
    {
      "pbrMetallicRoughness": {
        "baseColorFactor": [0.8, 0.4, 0.2, 1.0],
        "metallicFactor": 0.25,
        "roughnessFactor": 0.5
      }
    }
  ],
  "buffers": [ { "byteLength": 140 } ],
  "bufferViews": [
    { "buffer": 0, "byteOffset": 0, "byteLength": 48, "target": 34962 },
    { "buffer": 0, "byteOffset": 48, "byteLength": 48, "target": 34962 },
    { "buffer": 0, "byteOffset": 96, "byteLength": 32, "target": 34962 },
    { "buffer": 0, "byteOffset": 128, "byteLength": 12, "target": 34963 }
  ],
  "accessors": [
    { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "max": [1.0, 0.0, 1.0], "min": [-1.0, 0.0, 0.0] },
    { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3" },
    { "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2" },
    { "bufferView": 3, "componentType": 5123, "count": 6, "type": "SCALAR" }
  ]
}"#;

/// The SAME document in the JSON text form — identical in every
/// member except the buffer's embedded data URI (the base64 of
/// the quad payload, hand-computed and committed): the two
/// container forms of one content, the agreement witness's
/// other half.
const QUAD_GLTF_JSON: &str = r#"{
  "asset": { "version": "2.0" },
  "meshes": [
    {
      "primitives": [
        {
          "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
          "indices": 3,
          "material": 0,
          "mode": 4
        }
      ]
    }
  ],
  "materials": [
    {
      "pbrMetallicRoughness": {
        "baseColorFactor": [0.8, 0.4, 0.2, 1.0],
        "metallicFactor": 0.25,
        "roughnessFactor": 0.5
      }
    }
  ],
  "buffers": [ { "byteLength": 140, "uri": "data:application/octet-stream;base64,AACAvwAAAAAAAAAAAACAPwAAAAAAAAAAAACAPwAAAAAAAIA/AACAvwAAAAAAAIA/AAAAAAAAgD8AAAAAAAAAAAAAgD8AAAAAAAAAAAAAgD8AAAAAAAAAAAAAgD8AAAAAAAAAAAAAAAAAAIA/AAAAAAAAgD8AAIA/AAAAAAAAgD8AAAEAAgAAAAIAAwA=" } ],
  "bufferViews": [
    { "buffer": 0, "byteOffset": 0, "byteLength": 48, "target": 34962 },
    { "buffer": 0, "byteOffset": 48, "byteLength": 48, "target": 34962 },
    { "buffer": 0, "byteOffset": 96, "byteLength": 32, "target": 34962 },
    { "buffer": 0, "byteOffset": 128, "byteLength": 12, "target": 34963 }
  ],
  "accessors": [
    { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "max": [1.0, 0.0, 1.0], "min": [-1.0, 0.0, 0.0] },
    { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3" },
    { "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2" },
    { "bufferView": 3, "componentType": 5123, "count": 6, "type": "SCALAR" }
  ]
}"#;

/// The triangle fixture — the NONINDEXED form: 3 vertices, no
/// indices accessor, three views (36 + 36 + 24 = 96 buffer
/// bytes).
const TRIANGLE_GLB_JSON: &str = r#"{
  "asset": { "version": "2.0" },
  "meshes": [
    {
      "primitives": [
        {
          "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
          "material": 0,
          "mode": 4
        }
      ]
    }
  ],
  "materials": [
    { "pbrMetallicRoughness": { "baseColorFactor": [0.25, 0.5, 0.75, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.9 } }
  ],
  "buffers": [ { "byteLength": 96 } ],
  "bufferViews": [
    { "buffer": 0, "byteOffset": 0, "byteLength": 36, "target": 34962 },
    { "buffer": 0, "byteOffset": 36, "byteLength": 36, "target": 34962 },
    { "buffer": 0, "byteOffset": 72, "byteLength": 24, "target": 34962 }
  ],
  "accessors": [
    { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
    { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3" },
    { "bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC2" }
  ]
}"#;

/// The quad payload — the fixture's attribute bytes, hand-built
/// from the vertex table's exact f32 bit patterns in the glTF
/// member order (positions, normals, UVs, then the u16 index
/// tail — little-endian, 140 bytes).
fn quad_payload() -> Vec<u8> {
    payload(
        &[
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [-1.0, 0.0, 1.0],
        ],
        &[[0.0, 1.0, 0.0]; 4],
        &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        Some(&[0, 1, 2, 0, 2, 3]),
    )
}

/// The triangle payload — the nonindexed fixture's attribute
/// bytes (96 bytes, no index tail).
fn triangle_payload() -> Vec<u8> {
    payload(
        &[[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        &[[0.0, 1.0, 0.0]; 3],
        &[[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]],
        None,
    )
}

/// The shared payload builder: positions, normals and UVs as
/// little-endian f32 rows, then the optional u16 index tail.
fn payload(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: Option<&[u16]>,
) -> Vec<u8> {
    let mut bytes = Vec::new();
    for position in positions {
        for component in position {
            bytes.extend_from_slice(&component.to_le_bytes());
        }
    }
    for normal in normals {
        for component in normal {
            bytes.extend_from_slice(&component.to_le_bytes());
        }
    }
    for uv in uvs {
        for component in uv {
            bytes.extend_from_slice(&component.to_le_bytes());
        }
    }
    if let Some(indices) = indices {
        for index in indices {
            bytes.extend_from_slice(&index.to_le_bytes());
        }
    }
    bytes
}

/// One targeted edit over a committed JSON document — the
/// refusal fixtures' shape changer. The needle must exist (a
/// typo'd edit fails loudly here, never silently passing).
fn edited(json: &str, from: &str, to: &str) -> String {
    assert!(
        json.contains(from),
        "the edit needle is absent — the fixture drifted"
    );
    json.replacen(from, to, 1)
}

/// Composes a well-formed GLB container (space-padded JSON
/// chunk, zero-padded BIN chunk, 4-byte alignment everywhere).
fn glb(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut json_padded = json.as_bytes().to_vec();
    while !json_padded.len().is_multiple_of(4) {
        json_padded.push(b' ');
    }
    let mut bin_padded = bin.to_vec();
    while !bin_padded.len().is_multiple_of(4) {
        bin_padded.push(0);
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(
        &(12 + 8 + json_padded.len() as u32 + 8 + bin_padded.len() as u32).to_le_bytes(),
    );
    out.extend_from_slice(&(json_padded.len() as u32).to_le_bytes());
    out.extend_from_slice(&GLB_JSON_TYPE.to_le_bytes());
    out.extend_from_slice(&json_padded);
    out.extend_from_slice(&(bin_padded.len() as u32).to_le_bytes());
    out.extend_from_slice(&GLB_BIN_TYPE.to_le_bytes());
    out.extend_from_slice(&bin_padded);
    out
}

/// Composes a GLB container whose BIN chunk carries 4 extra
/// padding bytes of `pad` (spec-conformant when zero — the
/// padding witness admits that form and refuses the nonzero
/// one).
fn glb_padded_bin(json: &str, bin: &[u8], pad: u8) -> Vec<u8> {
    let mut padded = bin.to_vec();
    padded.extend_from_slice(&[pad; 4]);
    glb(json, &padded)
}

/// The refusal assert: the import must refuse with EXACTLY this
/// message (a wrong message is a defect), returning the refusal
/// for the class assert.
fn refuse(input: &[u8], message: &str) -> ImportRefusal {
    let refusal = import(input).expect_err("the import admitted a file that must refuse");
    assert_eq!(refusal.to_string(), message);
    refusal
}

/// The primary witness: the subset quad imports from BOTH
/// container forms to the SAME admitted program, with every
/// field hand-computed — the vertices' exact components, the
/// u16 stream, the one-material draw tables, the F0-mapped
/// specular (pinned bits 0x3E6B851F / 0x3E051EB8 / 0x3DA3D70A —
/// the f32-nearest 0.23 / 0.13 / 0.08), the roughness-ladder
/// shininess (0.5 → 32), the quantized flat albedo, the walked
/// bounds, and the dry ground plan.
#[test]
fn the_subset_quad_imports_from_both_container_forms_to_the_same_admitted_program() {
    let from_glb = import(&glb(QUAD_GLB_JSON, &quad_payload()))
        .expect("the subset quad imports from the GLB form");
    let from_text =
        import(QUAD_GLTF_JSON.as_bytes()).expect("the subset quad imports from the JSON text form");
    assert_eq!(
        from_glb, from_text,
        "the two container forms of one content parse to the same admitted program"
    );
    from_glb
        .admit()
        .expect("the imported program admits through the renderer's own contract");

    let vertices = &from_glb.mesh.vertices;
    assert_eq!(vertices.len(), 4, "the quad's unique vertex table");
    assert_eq!(vertices[0].pos, [-1.0, 0.0, 0.0]);
    assert_eq!(vertices[1].pos, [1.0, 0.0, 0.0]);
    assert_eq!(vertices[2].pos, [1.0, 0.0, 1.0]);
    assert_eq!(vertices[3].pos, [-1.0, 0.0, 1.0]);
    for vertex in vertices {
        assert_eq!(vertex.normal, [0.0, 1.0, 0.0]);
    }
    assert_eq!(vertices[0].uv, [0.0, 0.0]);
    assert_eq!(vertices[1].uv, [1.0, 0.0]);
    assert_eq!(vertices[2].uv, [1.0, 1.0]);
    assert_eq!(vertices[3].uv, [0.0, 1.0]);

    assert_eq!(
        from_glb.mesh.draws,
        vec![0u32..4],
        "the one material's vertex span over the referenced buffer"
    );
    let indexed = from_glb.indexed.as_ref().expect("the indexed extension");
    assert!(
        matches!(&indexed.stream, IndexStream::U16(wide) if wide[..] == [0, 1, 2, 0, 2, 3]),
        "the glTF index buffer rides verbatim as the u16 stream"
    );
    assert_eq!(
        indexed.draws,
        vec![0u32..6],
        "the one material's index draw table"
    );
    assert!(
        indexed.groups.is_empty(),
        "no spatial groups at M5 (the no-culling default)"
    );

    let material = &from_glb.materials[0];
    assert_eq!(material.texture, 0, "the one material's albedo index");
    assert_eq!(
        material.specular.map(f32::to_bits),
        [0x3E6B_851F, 0x3E05_1EB8, 0x3DA3_D70A],
        "the glTF F0 mapping (0.04 + (base − 0.04) × 0.25, narrowed once to f32)"
    );
    assert_eq!(
        material.shininess, 16,
        "the roughness ladder at 0.5 (the [0.5, 0.75) rung)"
    );

    let albedo = &from_glb.textures[0];
    assert_eq!(
        albedo.bytes,
        [204, 102, 51, 255],
        "the quantized flat albedo (trunc(c·255 + 0.5))"
    );
    assert_eq!(albedo.extent.width, 1);
    assert_eq!(albedo.extent.height, 1);
    assert_eq!(albedo.extent.bytes_per_texel, 4);
    assert_eq!(albedo.role, TextureRole::ProceduralSceneAlbedo);

    assert_eq!(from_glb.bounds.min, [-1.0, 0.0, 0.0]);
    assert_eq!(from_glb.bounds.max, [1.0, 0.0, 1.0]);
    assert!(
        from_glb.ground.is_none(),
        "an imported static declares no wet roles (a dry scene)"
    );
    assert_eq!(
        indexed.primitive_bounds,
        vec![Some(from_glb.bounds)],
        "the one primitive's local bounds are the walked mesh AABB"
    );
}

/// The double-run identity: the same bytes import twice, both
/// container forms — identical output (the house determinism
/// pillar, over the nontrivial quad).
#[test]
fn the_import_is_deterministic_the_double_run_identity() {
    let bytes = glb(QUAD_GLB_JSON, &quad_payload());
    assert_eq!(
        import(&bytes).expect("run one"),
        import(&bytes).expect("run two"),
        "identical input bytes produce identical output"
    );
    assert_eq!(
        import(QUAD_GLTF_JSON.as_bytes()).expect("text run one"),
        import(QUAD_GLTF_JSON.as_bytes()).expect("text run two"),
        "the text form is deterministic the same way"
    );
}

/// The nonindexed form: no indices accessor — the landed flat
/// shape (no index stream, the vertex order IS the triangle
/// list, the one material's draw covering the whole buffer).
/// The triangle's own factors map fully hand-provably: metallic
/// 0 leaves the dielectric F0 alone (exactly the 0.04 f32),
/// roughness 0.9 takes the ladder's 8 rung.
#[test]
fn the_nonindexed_form_imports_as_the_landed_flat_shape() {
    let program = import(&glb(TRIANGLE_GLB_JSON, &triangle_payload()))
        .expect("the nonindexed triangle imports");
    assert!(program.indexed.is_none(), "no index stream");
    assert_eq!(program.mesh.vertices.len(), 3);
    assert_eq!(program.mesh.draws, vec![0u32..3]);
    assert_eq!(program.mesh.vertices[2].pos, [0.0, 0.0, 1.0]);
    assert_eq!(program.mesh.vertices[2].uv, [0.5, 1.0]);
    assert_eq!(program.materials[0].specular, [0.04, 0.04, 0.04]);
    assert_eq!(program.materials[0].shininess, 8);
    assert_eq!(program.textures[0].bytes, [64, 128, 191, 255]);
}

/// The index widths: the wide u32 stream rides verbatim; the u8
/// width refuses (the admitted stream carries two widths only).
#[test]
fn wide_indices_take_the_stream_width_and_the_unadmitted_u8_refuses() {
    let json = edited(
        &edited(
            &edited(QUAD_GLB_JSON, "\"byteLength\": 140", "\"byteLength\": 152"),
            "\"byteOffset\": 128, \"byteLength\": 12",
            "\"byteOffset\": 128, \"byteLength\": 24",
        ),
        "\"bufferView\": 3, \"componentType\": 5123",
        "\"bufferView\": 3, \"componentType\": 5125",
    );
    let mut payload = quad_payload();
    payload.truncate(128);
    for index in [0u32, 1, 2, 0, 2, 3] {
        payload.extend_from_slice(&index.to_le_bytes());
    }
    let program = import(&glb(&json, &payload)).expect("the wide form imports");
    assert!(
        matches!(&program.indexed.as_ref().expect("indexed").stream, IndexStream::U32(wide) if wide[..] == [0, 1, 2, 0, 2, 3]),
        "the u32 index buffer rides verbatim as the wide stream"
    );

    let narrow = edited(
        QUAD_GLB_JSON,
        "\"bufferView\": 3, \"componentType\": 5123",
        "\"bufferView\": 3, \"componentType\": 5121",
    );
    assert!(matches!(
        refuse(
            &glb(&narrow, &quad_payload()),
            "accessor 3 (the primitive's indices) declares componentType 5121 — \
                 the M5 subset reads UNSIGNED_SHORT (5123) or UNSIGNED_INT (5125)"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// The default material (no materials table, no material
/// reference): glTF's own defaults map to fully hand-provable
/// admitted values — base [1,1,1,1] with metallic 1 lerps F0 to
/// exactly 1.0 per channel, roughness 1 takes the ladder's 8,
/// and the albedo quantizes to full white.
#[test]
fn the_default_material_maps_to_the_admitted_defaults() {
    let json = edited(
        &edited(
            QUAD_GLB_JSON,
            concat!(
                "  \"materials\": [\n",
                "    {\n",
                "      \"pbrMetallicRoughness\": {\n",
                "        \"baseColorFactor\": [0.8, 0.4, 0.2, 1.0],\n",
                "        \"metallicFactor\": 0.25,\n",
                "        \"roughnessFactor\": 0.5\n",
                "      }\n",
                "    }\n",
                "  ],\n"
            ),
            "",
        ),
        "          \"indices\": 3,\n          \"material\": 0,\n",
        "          \"indices\": 3,\n",
    );
    let program = import(&glb(&json, &quad_payload())).expect("the default-material quad imports");
    assert_eq!(program.materials[0].specular, [1.0, 1.0, 1.0]);
    assert_eq!(program.materials[0].shininess, 8);
    assert_eq!(program.textures[0].bytes, [255, 255, 255, 255]);
}

/// The factor domains: every PBR scalar outside [0,1] refuses
/// (the glTF 2.0 domain), and so do the material terms the
/// admitted Blinn-Phong pipeline has no slot for (alpha,
/// double-sidedness, emissive).
#[test]
fn material_factor_domains_refuse_outside_the_admitted_domain() {
    let base = edited(
        QUAD_GLB_JSON,
        "\"baseColorFactor\": [0.8, 0.4, 0.2, 1.0]",
        "\"baseColorFactor\": [1.5, 0.4, 0.2, 1.0]",
    );
    assert!(matches!(
        refuse(
            &glb(&base, &quad_payload()),
            "the base color factor's component 0 is 1.5 — outside [0, 1] (the glTF \
                 2.0 domain)"
        ),
        ImportRefusal::Subset(_)
    ));
    let metallic = edited(
        QUAD_GLB_JSON,
        "\"metallicFactor\": 0.25",
        "\"metallicFactor\": -0.1",
    );
    assert!(matches!(
        refuse(
            &glb(&metallic, &quad_payload()),
            "the metallic factor is -0.1 — outside [0, 1] (the glTF 2.0 domain)"
        ),
        ImportRefusal::Subset(_)
    ));
    let roughness = edited(
        QUAD_GLB_JSON,
        "\"roughnessFactor\": 0.5",
        "\"roughnessFactor\": 2",
    );
    assert!(matches!(
        refuse(
            &glb(&roughness, &quad_payload()),
            "the roughness factor is 2 — outside [0, 1] (the glTF 2.0 domain)"
        ),
        ImportRefusal::Subset(_)
    ));
    let alpha = edited(
        QUAD_GLB_JSON,
        "      \"pbrMetallicRoughness\": {",
        "      \"alphaMode\": \"BLEND\",\n      \"pbrMetallicRoughness\": {",
    );
    assert!(matches!(
        refuse(
            &glb(&alpha, &quad_payload()),
            "the material declares alphaMode 'BLEND' — the M5 subset reads opaque \
                 geometry only (the lit pipelines blend nothing)"
        ),
        ImportRefusal::Subset(_)
    ));
    let double_sided = edited(
        QUAD_GLB_JSON,
        "      \"pbrMetallicRoughness\": {",
        "      \"doubleSided\": true,\n      \"pbrMetallicRoughness\": {",
    );
    assert!(matches!(
        refuse(
            &glb(&double_sided, &quad_payload()),
            "the material declares doubleSided geometry — the M5 subset reads \
                 single-sided (the lit pipelines backface-cull)"
        ),
        ImportRefusal::Subset(_)
    ));
    let emissive = edited(
        QUAD_GLB_JSON,
        "      \"pbrMetallicRoughness\": {",
        "      \"emissiveFactor\": [0.1, 0.0, 0.0],\n      \"pbrMetallicRoughness\": {",
    );
    assert!(matches!(
        refuse(
            &glb(&emissive, &quad_payload()),
            "the material declares emissiveFactor — the admitted Blinn-Phong \
                 pipeline has no emissive term"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// Scene-graph content refuses: the default scene index, the
/// scene table, the node table (§1c's own boundary — the importer
/// reads the mesh table directly).
#[test]
fn scene_graph_content_refuses() {
    let scene = edited(
        QUAD_GLB_JSON,
        "  \"asset\": { \"version\": \"2.0\" },",
        "  \"asset\": { \"version\": \"2.0\" },\n  \"scene\": 0,",
    );
    assert!(matches!(
        refuse(
            &glb(&scene, &quad_payload()),
            "the default scene index is outside the M5 subset — the importer reads \
                 the mesh table directly (scene graphs arrive post-M5)"
        ),
        ImportRefusal::Subset(_)
    ));
    let scenes = edited(
        QUAD_GLB_JSON,
        "  \"asset\": { \"version\": \"2.0\" },",
        "  \"asset\": { \"version\": \"2.0\" },\n  \"scenes\": [ { \"nodes\": [ 0 ] } ],",
    );
    assert!(matches!(
        refuse(
            &glb(&scenes, &quad_payload()),
            "the scene table is outside the M5 subset — the importer reads the mesh \
                 table directly (scene graphs arrive post-M5)"
        ),
        ImportRefusal::Subset(_)
    ));
    let nodes = edited(
        QUAD_GLB_JSON,
        "  \"asset\": { \"version\": \"2.0\" },",
        "  \"asset\": { \"version\": \"2.0\" },\n  \"nodes\": [ { \"mesh\": 0 } ],",
    );
    assert!(matches!(
        refuse(
            &glb(&nodes, &quad_payload()),
            "the node table is outside the M5 subset — the importer reads the mesh \
                 table directly (scene graphs arrive post-M5)"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// Skinning, animation, and morph content refuses — the static
/// mesh boundary.
#[test]
fn skinning_animation_and_morph_content_refuse() {
    let skins = edited(
        QUAD_GLB_JSON,
        "  \"meshes\": [",
        "  \"skins\": [ { } ],\n  \"meshes\": [",
    );
    assert!(matches!(
        refuse(
            &glb(&skins, &quad_payload()),
            "skins are outside the M5 subset (static meshes only)"
        ),
        ImportRefusal::Subset(_)
    ));
    let animations = edited(
        QUAD_GLB_JSON,
        "  \"meshes\": [",
        "  \"animations\": [ { } ],\n  \"meshes\": [",
    );
    assert!(matches!(
        refuse(
            &glb(&animations, &quad_payload()),
            "animations are outside the M5 subset (static meshes only)"
        ),
        ImportRefusal::Subset(_)
    ));
    let targets = edited(
        QUAD_GLB_JSON,
        "          \"material\": 0,",
        "          \"targets\": [ { \"POSITION\": 1 } ],\n          \"material\": 0,",
    );
    assert!(matches!(
        refuse(
            &glb(&targets, &quad_payload()),
            "morph targets are outside the M5 subset (static meshes only)"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// Cameras and extensions refuse (the lighting extension the
/// glTF ecosystem carries is exactly the unadmitted content that
/// must name itself).
#[test]
fn cameras_and_extensions_refuse() {
    let cameras = edited(
        QUAD_GLB_JSON,
        "  \"meshes\": [",
        "  \"cameras\": [ { } ],\n  \"meshes\": [",
    );
    assert!(matches!(
        refuse(
            &glb(&cameras, &quad_payload()),
            "cameras are outside the M5 subset (the editor authors its own camera)"
        ),
        ImportRefusal::Subset(_)
    ));
    let required = edited(
        QUAD_GLB_JSON,
        "  \"asset\": { \"version\": \"2.0\" },",
        "  \"asset\": { \"version\": \"2.0\" },\n  \"extensionsRequired\": [ \"KHR_lights_punctual\" ],",
    );
    assert!(matches!(
        refuse(
            &glb(&required, &quad_payload()),
            "the extension 'KHR_lights_punctual' is outside the M5 subset (none \
                 are admitted)"
        ),
        ImportRefusal::Subset(_)
    ));
    let used = edited(
        QUAD_GLB_JSON,
        "  \"asset\": { \"version\": \"2.0\" },",
        "  \"asset\": { \"version\": \"2.0\" },\n  \"extensionsUsed\": [ \"KHR_materials_unlit\" ],",
    );
    assert!(matches!(
        refuse(
            &glb(&used, &quad_payload()),
            "the extension 'KHR_materials_unlit' is outside the M5 subset (none \
                 are admitted)"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// Image and texture references refuse — PNG/JPEG decode is the
/// asset-image lane's scope, and the material maps through its
/// scalar factors.
#[test]
fn image_and_texture_references_refuse() {
    let images = edited(
        QUAD_GLB_JSON,
        "  \"meshes\": [",
        "  \"images\": [ { } ],\n  \"meshes\": [",
    );
    assert!(matches!(
        refuse(
            &glb(&images, &quad_payload()),
            "images are outside the M5 subset — PNG/JPEG decode is the asset-image \
                 lane's scope, and the material maps through its scalar factors"
        ),
        ImportRefusal::Subset(_)
    ));
    let textures = edited(
        QUAD_GLB_JSON,
        "  \"meshes\": [",
        "  \"textures\": [ { } ],\n  \"meshes\": [",
    );
    assert!(matches!(
        refuse(
            &glb(&textures, &quad_payload()),
            "texture references are outside the M5 subset — the material maps \
                 through its scalar factors (image decode is the asset-image lane's)"
        ),
        ImportRefusal::Subset(_)
    ));
    let samplers = edited(
        QUAD_GLB_JSON,
        "  \"meshes\": [",
        "  \"samplers\": [ { } ],\n  \"meshes\": [",
    );
    assert!(matches!(
        refuse(
            &glb(&samplers, &quad_payload()),
            "texture samplers are outside the M5 subset — the material maps \
                 through its scalar factors"
        ),
        ImportRefusal::Subset(_)
    ));
    let base_color_texture = edited(
        QUAD_GLB_JSON,
        "        \"baseColorFactor\": [0.8, 0.4, 0.2, 1.0],",
        "        \"baseColorTexture\": { \"index\": 0 },\n        \"baseColorFactor\": [0.8, 0.4, 0.2, 1.0],",
    );
    assert!(matches!(
        refuse(
            &glb(&base_color_texture, &quad_payload()),
            "the material's 'baseColorTexture' references a texture — texture \
                 references are outside the M5 subset (the material maps through its \
                 scalar factors)"
        ),
        ImportRefusal::Subset(_)
    ));
    let roughness_texture = edited(
        QUAD_GLB_JSON,
        "        \"metallicFactor\": 0.25,",
        "        \"metallicRoughnessTexture\": { \"index\": 0 },\n        \"metallicFactor\": 0.25,",
    );
    assert!(matches!(
        refuse(
            &glb(&roughness_texture, &quad_payload()),
            "the material's 'metallicRoughnessTexture' references a texture — \
                 texture references are outside the M5 subset (the material maps \
                 through its scalar factors)"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// Exactly one mesh, one primitive, one material — more refuses,
/// and a material reference beyond the one entry refuses.
#[test]
fn exactly_one_mesh_one_primitive_one_material_refuses_more() {
    let two_meshes = edited(
        QUAD_GLB_JSON,
        concat!(
            "  \"meshes\": [\n",
            "    {\n",
            "      \"primitives\": [\n",
            "        {\n",
            "          \"attributes\": { \"POSITION\": 0, \"NORMAL\": 1, \"TEXCOORD_0\": 2 },\n",
            "          \"indices\": 3,\n",
            "          \"material\": 0,\n",
            "          \"mode\": 4\n",
            "        }\n",
            "      ]\n",
            "    }\n",
            "  ],\n"
        ),
        concat!(
            "  \"meshes\": [\n",
            "    {\n",
            "      \"primitives\": [\n",
            "        {\n",
            "          \"attributes\": { \"POSITION\": 0, \"NORMAL\": 1, \"TEXCOORD_0\": 2 },\n",
            "          \"indices\": 3,\n",
            "          \"material\": 0,\n",
            "          \"mode\": 4\n",
            "        }\n",
            "      ]\n",
            "    },\n",
            "    { \"primitives\": [ { \"attributes\": { \"POSITION\": 0, \"NORMAL\": 1, \"TEXCOORD_0\": 2 } } ] }\n",
            "  ],\n"
        ),
    );
    assert!(matches!(
        refuse(
            &glb(&two_meshes, &quad_payload()),
            "the file declares 2 meshes — the M5 subset imports exactly one"
        ),
        ImportRefusal::Subset(_)
    ));
    let two_primitives = edited(
        QUAD_GLB_JSON,
        concat!(
            "          \"material\": 0,\n",
            "          \"mode\": 4\n",
            "        }\n",
            "      ]\n"
        ),
        concat!(
            "          \"material\": 0,\n",
            "          \"mode\": 4\n",
            "        },\n",
            "        { \"attributes\": { \"POSITION\": 0, \"NORMAL\": 1, \"TEXCOORD_0\": 2 } }\n",
            "      ]\n"
        ),
    );
    assert!(matches!(
        refuse(
            &glb(&two_primitives, &quad_payload()),
            "the mesh declares 2 primitives — the M5 subset imports exactly one"
        ),
        ImportRefusal::Subset(_)
    ));
    let two_materials = edited(
        QUAD_GLB_JSON,
        concat!(
            "        \"roughnessFactor\": 0.5\n",
            "      }\n",
            "    }\n",
            "  ],\n"
        ),
        concat!(
            "        \"roughnessFactor\": 0.5\n",
            "      }\n",
            "    },\n",
            "    { \"pbrMetallicRoughness\": { } }\n",
            "  ],\n"
        ),
    );
    assert!(matches!(
        refuse(
            &glb(&two_materials, &quad_payload()),
            "the file declares 2 materials — the M5 subset maps exactly one"
        ),
        ImportRefusal::Subset(_)
    ));
    let reference = edited(QUAD_GLB_JSON, "\"material\": 0,", "\"material\": 1,");
    assert!(matches!(
        refuse(
            &glb(&reference, &quad_payload()),
            "the primitive references material 1 — the M5 subset maps exactly one \
                 material (index 0)"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// TRIANGLES mode with all three attributes — the other modes
/// and the missing/further attributes refuse, while metadata
/// names admit.
#[test]
fn only_triangles_with_all_three_attributes_admit() {
    let mode = edited(QUAD_GLB_JSON, "\"mode\": 4", "\"mode\": 6");
    assert!(matches!(
        refuse(
            &glb(&mode, &quad_payload()),
            "the primitive declares mode 6 — the M5 subset reads TRIANGLES (mode 4) \
                 only"
        ),
        ImportRefusal::Subset(_)
    ));
    let no_normal = edited(
        QUAD_GLB_JSON,
        "\"POSITION\": 0, \"NORMAL\": 1, \"TEXCOORD_0\": 2",
        "\"POSITION\": 0, \"TEXCOORD_0\": 2",
    );
    assert!(matches!(
        refuse(
            &glb(&no_normal, &quad_payload()),
            "the primitive has no NORMAL attribute — the lit pipeline needs normals \
                 (refuse, never synthesize)"
        ),
        ImportRefusal::Subset(_)
    ));
    let no_uv = edited(
        QUAD_GLB_JSON,
        "\"POSITION\": 0, \"NORMAL\": 1, \"TEXCOORD_0\": 2",
        "\"POSITION\": 0, \"NORMAL\": 1",
    );
    assert!(matches!(
        refuse(
            &glb(&no_uv, &quad_payload()),
            "the primitive has no TEXCOORD_0 attribute — the lit-textured pipeline \
                 needs UVs (refuse, never synthesize)"
        ),
        ImportRefusal::Subset(_)
    ));
    let tangent = edited(
        QUAD_GLB_JSON,
        "\"POSITION\": 0, \"NORMAL\": 1, \"TEXCOORD_0\": 2",
        "\"POSITION\": 0, \"NORMAL\": 1, \"TEXCOORD_0\": 2, \"TANGENT\": 0",
    );
    assert!(matches!(
        refuse(
            &glb(&tangent, &quad_payload()),
            "the attribute 'TANGENT' is outside the M5 subset (POSITION, NORMAL and \
                 TEXCOORD_0 only)"
        ),
        ImportRefusal::Subset(_)
    ));
    // The other side: metadata names admit (the subset's
    // documented ignore set).
    let named = edited(
        QUAD_GLB_JSON,
        "  \"meshes\": [\n    {",
        "  \"meshes\": [\n    {\n      \"name\": \"the quad\",",
    );
    import(&glb(&named, &quad_payload())).expect("metadata names admit and carry no semantics");
}

/// Unsupported accessor shapes refuse: the wrong componentType,
/// the wrong type, an empty count, a count disagreement, the
/// normalized flag, sparse storage, a missing bufferView, and an
/// out-of-table reference.
#[test]
fn unsupported_accessor_shapes_refuse() {
    let byte_positions = edited(
        QUAD_GLB_JSON,
        "\"bufferView\": 0, \"componentType\": 5126",
        "\"bufferView\": 0, \"componentType\": 5121",
    );
    assert!(matches!(
        refuse(
            &glb(&byte_positions, &quad_payload()),
            "accessor 0 (the primitive's POSITION) declares componentType 5121 — \
                 the M5 subset reads FLOAT (5126)"
        ),
        ImportRefusal::Subset(_)
    ));
    let scalar_uv = edited(QUAD_GLB_JSON, "\"type\": \"VEC2\"", "\"type\": \"SCALAR\"");
    assert!(matches!(
        refuse(
            &glb(&scalar_uv, &quad_payload()),
            "accessor 2 (the primitive's TEXCOORD_0) declares type 'SCALAR' — the \
                 M5 subset reads 'VEC2'"
        ),
        ImportRefusal::Subset(_)
    ));
    let empty = edited(
        QUAD_GLB_JSON,
        "\"bufferView\": 1, \"componentType\": 5126, \"count\": 4",
        "\"bufferView\": 1, \"componentType\": 5126, \"count\": 0",
    );
    assert!(matches!(
        refuse(
            &glb(&empty, &quad_payload()),
            "accessor 1 (the primitive's NORMAL) declares count 0 — an empty \
                 accessor is outside the M5 subset (the mesh would be empty)"
        ),
        ImportRefusal::Subset(_)
    ));
    let disagree = edited(
        QUAD_GLB_JSON,
        "\"bufferView\": 1, \"componentType\": 5126, \"count\": 4",
        "\"bufferView\": 1, \"componentType\": 5126, \"count\": 3",
    );
    assert!(matches!(
        refuse(
            &glb(&disagree, &quad_payload()),
            "the primitive's NORMAL accessor carries 3 elements but POSITION \
                 carries 4 — one vertex table (the counts must agree)"
        ),
        ImportRefusal::Subset(_)
    ));
    let normalized = edited(
        QUAD_GLB_JSON,
        "{ \"bufferView\": 0, \"componentType\": 5126,",
        "{ \"normalized\": true, \"bufferView\": 0, \"componentType\": 5126,",
    );
    assert!(matches!(
        refuse(
            &glb(&normalized, &quad_payload()),
            "accessor 0 (the primitive's POSITION) declares normalized integer data \
                 — the M5 subset reads FLOAT attributes only"
        ),
        ImportRefusal::Subset(_)
    ));
    let sparse = edited(
        QUAD_GLB_JSON,
        "{ \"bufferView\": 0, \"componentType\": 5126,",
        "{ \"sparse\": { }, \"bufferView\": 0, \"componentType\": 5126,",
    );
    assert!(matches!(
        refuse(
            &glb(&sparse, &quad_payload()),
            "accessor 0 (the primitive's POSITION) declares sparse storage — the M5 \
                 subset reads dense accessors only"
        ),
        ImportRefusal::Subset(_)
    ));
    let unbacked = edited(
        QUAD_GLB_JSON,
        "{ \"bufferView\": 0, \"componentType\": 5126, \"count\": 4",
        "{ \"componentType\": 5126, \"count\": 4",
    );
    assert!(matches!(
        refuse(
            &glb(&unbacked, &quad_payload()),
            "accessor 0 (the primitive's POSITION) has no bufferView — the M5 subset \
                 reads accessors backed by a view"
        ),
        ImportRefusal::Subset(_)
    ));
    let out_of_table = edited(QUAD_GLB_JSON, "\"NORMAL\": 1", "\"NORMAL\": 9");
    assert!(matches!(
        refuse(
            &glb(&out_of_table, &quad_payload()),
            "the primitive's NORMAL names accessor 9 but the table carries 4"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// The count domain's overflow boundary (the owner's 2026-12-01
/// external-audit defect): an accessor count near 2^62 over a
/// 12-byte element multiplies past the usize domain — the
/// unchecked product WRAPPED in release (at exactly 2^62 × 12 it
/// wraps to 0, slipping past the buffer check and the view
/// pairing into the decode's capacity overflow) and panicked in
/// debug. The product is now checked and refuses typed; the
/// count one wrap below (2^60 — the largest admitted count whose
/// product still fits the domain) keeps the honest
/// runs-past-the-buffer refusal, message-exact.
#[test]
fn accessor_counts_past_the_address_domain_refuse_typed() {
    let wrap = edited(
        QUAD_GLB_JSON,
        "\"bufferView\": 0, \"componentType\": 5126, \"count\": 4",
        "\"bufferView\": 0, \"componentType\": 5126, \"count\": 4611686018427387904",
    );
    assert!(matches!(
        refuse(
            &glb(&wrap, &quad_payload()),
            "accessor 0's data (4611686018427387904 × 12 bytes) overflows the \
                 address domain"
        ),
        ImportRefusal::Subset(_)
    ));
    let below = edited(
        QUAD_GLB_JSON,
        "\"bufferView\": 0, \"componentType\": 5126, \"count\": 4",
        "\"bufferView\": 0, \"componentType\": 5126, \"count\": 1152921504606846976",
    );
    assert!(matches!(
        refuse(
            &glb(&below, &quad_payload()),
            "accessor 0's data (1152921504606846976 × 12 bytes at offset 0) runs \
                 past the buffer's 140 bytes"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// Unsupported bufferView shapes refuse: interleaving, the
/// misaligned offsets, the mismatched target, a second buffer, a
/// truncated buffer, an unused view, an unused accessor, and a
/// GLB buffer that names a uri.
#[test]
fn unsupported_buffer_view_shapes_refuse() {
    let interleaved = edited(
        QUAD_GLB_JSON,
        "{ \"buffer\": 0, \"byteOffset\": 0, \"byteLength\": 48, \"target\": 34962 }",
        "{ \"buffer\": 0, \"byteOffset\": 0, \"byteLength\": 48, \"byteStride\": 36, \"target\": 34962 }",
    );
    assert!(matches!(
        refuse(
            &glb(&interleaved, &quad_payload()),
            "bufferView 0 declares byteStride 36 — interleaved buffers are outside \
                 the M5 subset (tightly packed views only)"
        ),
        ImportRefusal::Subset(_)
    ));
    let misaligned_view = edited(
        QUAD_GLB_JSON,
        "{ \"buffer\": 0, \"byteOffset\": 48, \"byteLength\": 48",
        "{ \"buffer\": 0, \"byteOffset\": 50, \"byteLength\": 46",
    );
    assert!(matches!(
        refuse(
            &glb(&misaligned_view, &quad_payload()),
            "bufferView 1 declares byteOffset 50 — not a multiple of 4 (the glTF \
                 container contract)"
        ),
        ImportRefusal::Subset(_)
    ));
    let misaligned_accessor = edited(
        QUAD_GLB_JSON,
        "{ \"bufferView\": 3, \"componentType\": 5123",
        "{ \"bufferView\": 3, \"byteOffset\": 1, \"componentType\": 5123",
    );
    assert!(matches!(
        refuse(
            &glb(&misaligned_accessor, &quad_payload()),
            "accessor 3 (the primitive's indices) declares byteOffset 1 — not a \
                 multiple of its 2-byte element"
        ),
        ImportRefusal::Subset(_)
    ));
    let mismatched_target = edited(
        QUAD_GLB_JSON,
        "{ \"buffer\": 0, \"byteOffset\": 128, \"byteLength\": 12, \"target\": 34963 }",
        "{ \"buffer\": 0, \"byteOffset\": 128, \"byteLength\": 12, \"target\": 34962 }",
    );
    assert!(matches!(
        refuse(
            &glb(&mismatched_target, &quad_payload()),
            "bufferView 3 declares target 34962 but the indices accessor reads it — \
                 the M5 subset matches the glTF target to the use (34963)"
        ),
        ImportRefusal::Subset(_)
    ));
    let second_buffer = edited(
        QUAD_GLB_JSON,
        "{ \"buffer\": 0, \"byteOffset\": 0, \"byteLength\": 48",
        "{ \"buffer\": 1, \"byteOffset\": 0, \"byteLength\": 48",
    );
    assert!(matches!(
        refuse(
            &glb(&second_buffer, &quad_payload()),
            "bufferView 0 names buffer 1 — the M5 subset reads exactly one buffer \
                 (index 0)"
        ),
        ImportRefusal::Subset(_)
    ));
    let truncated = edited(QUAD_GLB_JSON, "\"byteLength\": 140", "\"byteLength\": 132");
    let mut short_payload = quad_payload();
    short_payload.truncate(132);
    assert!(matches!(
        refuse(
            &glb(&truncated, &short_payload),
            "bufferView 3's bytes ([128, 140) run past the buffer's 132 bytes"
        ),
        ImportRefusal::Subset(_)
    ));
    let unused_view = edited(
        QUAD_GLB_JSON,
        "\"byteOffset\": 128, \"byteLength\": 12, \"target\": 34963 }\n  ],",
        "\"byteOffset\": 128, \"byteLength\": 12, \"target\": 34963 },\n    { \"buffer\": 0, \"byteOffset\": 0, \"byteLength\": 4 }\n  ],",
    );
    assert!(matches!(
        refuse(
            &glb(&unused_view, &quad_payload()),
            "bufferView 4 is referenced by no accessor of the one primitive — the M5 \
                 subset admits only the views the primitive reads"
        ),
        ImportRefusal::Subset(_)
    ));
    let unused_accessor = edited(
        QUAD_GLB_JSON,
        "    { \"bufferView\": 3, \"componentType\": 5123, \"count\": 6, \"type\": \"SCALAR\" }\n  ]",
        "    { \"bufferView\": 3, \"componentType\": 5123, \"count\": 6, \"type\": \"SCALAR\" },\n    { \"bufferView\": 0, \"componentType\": 5126, \"count\": 1, \"type\": \"VEC3\" }\n  ]",
    );
    assert!(matches!(
        refuse(
            &glb(&unused_accessor, &quad_payload()),
            "accessor 4 is referenced by no attribute of the one primitive — the M5 \
                 subset admits only the accessors the primitive reads"
        ),
        ImportRefusal::Subset(_)
    ));
    let glb_uri = edited(
        QUAD_GLB_JSON,
        "\"buffers\": [ { \"byteLength\": 140 } ]",
        "\"buffers\": [ { \"byteLength\": 140, \"uri\": \"quad.bin\" } ]",
    );
    assert!(matches!(
        refuse(
            &glb(&glb_uri, &quad_payload()),
            "a GLB buffer must not declare a uri — the BIN chunk is the buffer"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// The index domain and triangle alignment: an out-of-bounds
/// index names the vertex and the position; a count that cannot
/// assemble whole triangles refuses in both forms.
#[test]
fn index_domain_and_triangle_alignment_refuse() {
    let mut payload = quad_payload();
    // The final index (position 5) references vertex 9.
    payload[138..140].copy_from_slice(&9u16.to_le_bytes());
    assert!(matches!(
        refuse(
            &glb(QUAD_GLB_JSON, &payload),
            "the index stream references vertex 9 at position 5 but the mesh \
                 carries 4 vertices"
        ),
        ImportRefusal::Subset(_)
    ));
    let ragged_indices = edited(
        QUAD_GLB_JSON,
        "\"componentType\": 5123, \"count\": 6",
        "\"componentType\": 5123, \"count\": 4",
    );
    assert!(matches!(
        refuse(
            &glb(&ragged_indices, &quad_payload()),
            "the primitive's index count 4 is not a multiple of 3 — TRIANGLES mode \
                 assembles whole triangles"
        ),
        ImportRefusal::Subset(_)
    ));
    let flat = edited(QUAD_GLB_JSON, "          \"indices\": 3,\n", "");
    let flat = edited(
        &flat,
        ",\n    { \"bufferView\": 3, \"componentType\": 5123, \"count\": 6, \"type\": \"SCALAR\" }",
        "",
    );
    let flat = edited(
        &flat,
        ",\n    { \"buffer\": 0, \"byteOffset\": 128, \"byteLength\": 12, \"target\": 34963 }",
        "",
    );
    assert!(matches!(
        refuse(
            &glb(&flat, &quad_payload()),
            "the primitive's vertex count 4 is not a multiple of 3 — TRIANGLES mode \
                 assembles whole triangles (the nonindexed form is a flat triangle \
                 list)"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// Malformed JSON refuses fail-closed: trailing content, the
/// leading zero, the out-of-domain number forms, the bad escape,
/// the control byte, the duplicate member, the depth cap, and
/// the exponent form where an integer is required. (The UTF-8
/// refusal asserts its decisive prefix only — the parenthetical
/// is the standard library's own detail text, not this crate's
/// contract.)
#[test]
fn malformed_json_refuses_fail_closed() {
    let invalid_utf8 = b"{\xff}";
    match import(invalid_utf8).expect_err("invalid UTF-8 refuses") {
        ImportRefusal::Json(message) => assert!(
            message.starts_with("the JSON text is not valid UTF-8 ("),
            "the decisive prefix, at {message}"
        ),
        refusal => panic!("the wrong class: {refusal:?}"),
    }
    let trailing = b"{\"asset\": {\"version\": \"2.0\"}} trailing";
    match import(trailing).expect_err("trailing content refuses") {
        ImportRefusal::Json(message) => assert!(
            message.starts_with("trailing content after the JSON document at byte"),
            "the decisive prefix, at {message}"
        ),
        refusal => panic!("the wrong class: {refusal:?}"),
    }
    let deep = format!("{{\"a\": {}{}}}", "[".repeat(70), "]".repeat(70));
    assert!(matches!(
        refuse(
            deep.as_bytes(),
            "JSON nesting deeper than 64 levels — outside the M5 subset's \
                 exact-parse domain"
        ),
        ImportRefusal::Json(_)
    ));
    let over_digit_budget = edited(
        QUAD_GLB_JSON,
        "\"bufferView\": 1, \"componentType\": 5126, \"count\": 4",
        "\"bufferView\": 1, \"componentType\": 5126, \"count\": 12345678901234567890",
    );
    assert!(matches!(
        refuse(
            glb(&over_digit_budget, &quad_payload()).as_slice(),
            "the number '12345678901234567890' carries more than the exact-parse \
                 digit budget — outside the M5 subset's exact-parse domain"
        ),
        ImportRefusal::Json(_)
    ));
    let over_exponent = edited(
        QUAD_GLB_JSON,
        "\"metallicFactor\": 0.25",
        "\"metallicFactor\": 1e30",
    );
    assert!(matches!(
        refuse(
            glb(&over_exponent, &quad_payload()).as_slice(),
            "the number '1e30' needs the power 10^30 — outside the M5 subset's \
                 exact-parse domain"
        ),
        ImportRefusal::Json(_)
    ));
    let exponent_integer = edited(
        QUAD_GLB_JSON,
        "\"bufferView\": 1, \"componentType\": 5126, \"count\": 4",
        "\"bufferView\": 1, \"componentType\": 5126, \"count\": 4e0",
    );
    assert!(matches!(
        refuse(
            glb(&exponent_integer, &quad_payload()).as_slice(),
            "the member 'count' must be an integer (a decimal or exponent form is \
                 outside the subset's integer domain)"
        ),
        ImportRefusal::Subset(_)
    ));
    let leading_zero = b"{\"asset\": {\"version\": \"2.0\"}, \"x\": 01}";
    assert!(matches!(
        refuse(
            leading_zero,
            "the number '0' carries a leading zero — outside the M5 subset's \
                 exact-parse domain"
        ),
        ImportRefusal::Json(_)
    ));
    let bad_escape = b"{\"asset\": {\"version\": \"2\\.0\"}}";
    match import(bad_escape).expect_err("the bad escape refuses") {
        ImportRefusal::Json(message) => assert!(
            message.starts_with(r"the escape '\.' at byte"),
            "the decisive prefix, at {message}"
        ),
        refusal => panic!("the wrong class: {refusal:?}"),
    }
    let control = b"{\"asset\": {\"version\": \"2.0\x01\"}}";
    assert!(matches!(
        refuse(
            control,
            "the control byte 0x01 inside a JSON string must be escaped"
        ),
        ImportRefusal::Json(_)
    ));
    let duplicate = b"{\"asset\": {\"version\": \"2.0\", \"version\": \"2.1\"}}";
    assert!(matches!(
        refuse(
            duplicate,
            "the object declares the member 'version' twice (duplicate members are \
                 a malformation)"
        ),
        ImportRefusal::Json(_)
    ));
}

/// Malformed GLB containers refuse: the wrong version, the
/// misdeclared length, the truncated header, the wrong chunk
/// types, a third chunk, nonzero BIN padding (zero padding
/// admits — the spec's own form), and the neither-form input.
#[test]
fn malformed_containers_refuse() {
    let mut versioned = glb(QUAD_GLB_JSON, &quad_payload());
    versioned[4..8].copy_from_slice(&1u32.to_le_bytes());
    assert!(matches!(
        refuse(
            &versioned,
            "the GLB container declares version 1 — the M5 subset reads version 2 \
                 (glTF 2.0)"
        ),
        ImportRefusal::Container(_)
    ));
    let mut misdeclared = glb(QUAD_GLB_JSON, &quad_payload());
    let total = u32::from_le_bytes(misdeclared[8..12].try_into().expect("four bytes")) + 4;
    misdeclared[8..12].copy_from_slice(&total.to_le_bytes());
    assert!(matches!(
        refuse(
            &misdeclared,
            &format!(
                "the GLB container declares {total} bytes but the input carries {} \
                     (truncated or overlong)",
                misdeclared.len()
            )
        ),
        ImportRefusal::Container(_)
    ));
    let header_only = {
        let mut out = Vec::new();
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&12u32.to_le_bytes());
        out
    };
    assert!(matches!(
        refuse(
            &header_only,
            "the GLB container ends inside the JSON chunk's header (0 of the 8 \
                 header bytes present)"
        ),
        ImportRefusal::Container(_)
    ));
    let mut wrong_first = glb(QUAD_GLB_JSON, &quad_payload());
    wrong_first[12 + 4..12 + 8].copy_from_slice(&GLB_BIN_TYPE.to_le_bytes());
    assert!(matches!(
        refuse(
            &wrong_first,
            "the GLB container's first chunk has type 0x004e4942 — the JSON chunk \
                 (0x4e4f534a) must come first"
        ),
        ImportRefusal::Container(_)
    ));
    let mut wrong_second = glb(QUAD_GLB_JSON, &quad_payload());
    let json_padded = QUAD_GLB_JSON.len() + (4 - QUAD_GLB_JSON.len() % 4) % 4;
    let bin_header_at = 12 + 8 + json_padded;
    wrong_second[bin_header_at + 4..bin_header_at + 8]
        .copy_from_slice(&GLB_JSON_TYPE.to_le_bytes());
    assert!(matches!(
        refuse(
            &wrong_second,
            "the GLB container's second chunk has type 0x4e4f534a — only the BIN \
                 chunk (0x004e4942) may follow the JSON chunk"
        ),
        ImportRefusal::Container(_)
    ));
    let mut third = glb(QUAD_GLB_JSON, &quad_payload());
    let total = (third.len() + 12) as u32;
    third[8..12].copy_from_slice(&total.to_le_bytes());
    third.extend_from_slice(&4u32.to_le_bytes());
    third.extend_from_slice(&GLB_BIN_TYPE.to_le_bytes());
    third.extend_from_slice(&[0u8; 4]);
    assert!(matches!(
        refuse(
            &third,
            "the GLB container carries more than the JSON and BIN chunks — the M5 \
                 subset admits at most the two"
        ),
        ImportRefusal::Container(_)
    ));
    assert!(matches!(
        refuse(
            &glb_padded_bin(QUAD_GLB_JSON, &quad_payload(), 9),
            "the GLB container's BIN chunk padding carries non-zero bytes (the \
                 spec's zero padding past the buffer's byteLength)"
        ),
        ImportRefusal::Container(_)
    ));
    import(&glb_padded_bin(QUAD_GLB_JSON, &quad_payload(), 0))
        .expect("spec-conformant zero padding admits");
    assert!(matches!(
        refuse(
            b"not a gltf file",
            "neither a GLB container nor a JSON text document — the M5 subset reads \
                 the GLB binary form (magic 'glTF') or a bare JSON object"
        ),
        ImportRefusal::Container(_)
    ));
}

/// The JSON text form's buffer boundaries: external URIs refuse
/// (no I/O beyond the input bytes), the wrong MIME refuses, a
/// malformed base64 payload refuses, and a decoded length that
/// disagrees with the declared byteLength refuses — while the
/// spec's second MIME name admits.
#[test]
fn the_json_text_form_buffer_uri_boundaries_refuse() {
    // The minimal text-form document: the walk reads the asset,
    // the one mesh and the primitive's attributes before the
    // buffer, so a uri refusal fires without any views or
    // accessors — the buffer member carries the whole boundary
    // family.
    const TEXT_FORM: &str = "{\"asset\": {\"version\": \"2.0\"}, \"meshes\": [{\"primitives\": [{\"attributes\": {\"POSITION\": 0, \"NORMAL\": 1, \"TEXCOORD_0\": 2}}]}], \"buffers\": [{\"byteLength\": 3, \"uri\": \"REPLACE\"}]}";
    let with_uri = |uri: &str| edited(TEXT_FORM, "REPLACE", uri).into_bytes();
    let with_length = |byte_length: usize, uri: &str| {
        edited(
            &edited(
                TEXT_FORM,
                "\"byteLength\": 3",
                &format!("\"byteLength\": {byte_length}"),
            ),
            "REPLACE",
            uri,
        )
        .into_bytes()
    };

    assert!(matches!(
        refuse(
            &with_uri("quad.bin"),
            "the buffer's uri 'quad.bin' is outside the M5 subset — only base64 \
                 data URIs carry the buffer in the JSON text form (no I/O beyond the \
                 input bytes)"
        ),
        ImportRefusal::Subset(_)
    ));
    assert!(matches!(
        refuse(
            &with_uri("https://example.invalid/quad.bin"),
            "the buffer's uri 'https://example.invalid/quad.bin' is outside the M5 \
                 subset — only base64 data URIs carry the buffer in the JSON text form \
                 (no I/O beyond the input bytes)"
        ),
        ImportRefusal::Subset(_)
    ));
    assert!(matches!(
        refuse(
            &with_uri("data:image/png;base64,QUFB"),
            "the buffer's data URI declares the MIME 'image/png' — the M5 subset \
                 reads 'application/octet-stream' or 'application/gltf-buffer'"
        ),
        ImportRefusal::Subset(_)
    ));
    // QUFB decodes to three bytes — a declared four refuses.
    assert!(matches!(
        refuse(
            &with_length(4, "data:application/octet-stream;base64,QUFB"),
            "the decoded data URI carries 3 bytes but the buffer declares 4"
        ),
        ImportRefusal::Subset(_)
    ));
    assert!(matches!(
        refuse(
            &with_uri("data:application/octet-stream;base64,QUFBQ"),
            "the buffer's base64 payload is malformed (the length 5 is not a \
                 multiple of 4)"
        ),
        ImportRefusal::Subset(_)
    ));
    assert!(matches!(
        refuse(
            &with_uri("data:application/octet-stream;base64,QUF!"),
            "the buffer's base64 payload is malformed (the character '!' at \
                 position 3 is not in the base64 alphabet)"
        ),
        ImportRefusal::Subset(_)
    ));
    // The spec's second MIME name admits: the uri passes and the
    // walk refuses at the NEXT boundary (no bufferViews member
    // in the minimal document) — the pass is the assertion.
    assert!(matches!(
        refuse(
            &with_uri("data:application/gltf-buffer;base64,QUFB"),
            "the document has no 'bufferViews' member — the one primitive's \
                 accessors read their bytes through views"
        ),
        ImportRefusal::Subset(_)
    ));
}

/// Nonfinite geometry refuses through the ADMISSION boundary —
/// the renderer's own message carried verbatim (the importer
/// admits before returning, so the refusal surfaces at import
/// time, never at attach).
#[test]
fn nonfinite_geometry_refuses_through_the_admission_boundary() {
    let mut payload = quad_payload();
    payload[0..4].copy_from_slice(&f32::NAN.to_le_bytes());
    let refusal =
        import(&glb(QUAD_GLB_JSON, &payload)).expect_err("a NaN position refuses at import time");
    assert!(matches!(refusal, ImportRefusal::Admission(_)));
    assert_eq!(
        refusal.to_string(),
        "Vulkan error: scene mesh vertex 0 carries a nonfinite component (position \
             [NaN, 0.0, 0.0], normal [0.0, 1.0, 0.0], uv [0.0, 0.0] — malformed \
             geometry reaches the shaders silently)"
    );
}

/// FA-14 WITNESS (the source reader's boundary): limit−1 and
/// limit read completely; limit+1 refuses from the opened
/// handle's metadata; the actual read is capped even when the
/// file grows after inspection; a truncation between inspection
/// and read is typed, never a silently short parse.
#[test]
fn fa14_the_source_reader_bounds_the_opened_handle_and_the_actual_read() {
    use std::io::Read as _;
    let root = std::env::temp_dir().join(format!(
        "postrust-fa14-source-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let sparse = |name: &str, len: u64| {
        let path = root.join(name);
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(len).unwrap();
        path
    };
    for (name, len) in [
        ("limit-minus-one.glb", MAX_SOURCE_BYTES - 1),
        ("limit.glb", MAX_SOURCE_BYTES),
    ] {
        let path = sparse(name, len);
        let bytes = read_source(&path).expect("within the ceiling");
        assert_eq!(bytes.len() as u64, len, "the whole file is read");
    }
    let over = sparse("limit-plus-one.glb", MAX_SOURCE_BYTES + 1);
    assert!(matches!(
        read_source(&over),
        Err(SourceReadError::TooLarge { len }) if len == MAX_SOURCE_BYTES + 1
    ));
    let empty = sparse("empty.glb", 0);
    assert!(read_source(&empty).unwrap().is_empty());

    // The read-side guard: a declared-small source that grows
    // past the ceiling is stopped at ceiling + 1, never read
    // whole. (The production metadata call supplies `declared`;
    // this seam drives the same bounded-read half directly.)
    let grown = read_source_bounded(
        std::io::repeat(0x5a).take(MAX_SOURCE_BYTES + 4096),
        1,
        &root.join("grown.glb"),
    );
    assert!(matches!(
        grown,
        Err(SourceReadError::TooLarge { len }) if len == MAX_SOURCE_BYTES + 1
    ));
    // A growth that stays within the ceiling is still a typed
    // refusal (the bytes are not what the metadata promised).
    let grew_within = read_source_bounded(&b"abcd"[..], 2, &root.join("grew.glb"));
    assert!(matches!(
        grew_within,
        Err(SourceReadError::Changed {
            declared: 2,
            read: 4
        })
    ));
    // Truncation between inspection and read: typed, never a
    // silently short parse.
    let truncated = read_source_bounded(&b"abc"[..], 10, &root.join("truncated.glb"));
    assert!(matches!(
        truncated,
        Err(SourceReadError::Changed {
            declared: 10,
            read: 3
        })
    ));
    std::fs::remove_dir_all(root).unwrap();
}

// ═══════════════ FA-23: per-object membership ═══════════════

/// The corpus digest: the SHA-256 of the import result's Debug
/// rendering (accepted program or typed refusal), the same
/// bit-identity probe the base recorded before the membership
/// change.
fn corpus_digest(bytes: &[u8]) -> String {
    let rendered = format!("{:?}", import(bytes));
    engine_core::sha256::digest(rendered.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// FA-23 WITNESS (bit-identical acceptance corpus): accepted
/// programs and typed refusals match the base's recorded
/// digests exactly — the per-object membership set changed the
/// duplicate scan's cost, never its acceptance, member order,
/// error ordering or output bytes.
#[test]
fn fa23_membership_preserves_the_scan_acceptance_corpus() {
    let sample = include_bytes!("../../../../../sample/crate-mesh.glb");
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        // (COOK, 2026-12-18) FOUR asset-bearing corpus cases moved
        // with TextureAsset's OPTIONAL pre-cooked-chain field (THREE
        // distinct old pins — quad-glb and quad-text shared
        // 4984b03f…, triangle f2131645…, sample 27f00002…; the Debug
        // render now carries `cooked: None`; the acceptance
        // semantics, member order and typed refusals are UNCHANGED —
        // the pure-JSON and refusal cases below keep their base
        // digests exactly). MEASURED at this tree.
        (
            "quad-glb",
            glb(QUAD_GLB_JSON, &quad_payload()),
            "ecae61c76f50c7f2ec64a6c7ff8b71b5944c7939edff45bc289fef167de07de2",
        ),
        (
            "quad-text",
            QUAD_GLTF_JSON.as_bytes().to_vec(),
            "ecae61c76f50c7f2ec64a6c7ff8b71b5944c7939edff45bc289fef167de07de2",
        ),
        (
            "triangle-glb",
            glb(TRIANGLE_GLB_JSON, &triangle_payload()),
            "c57ff919bc81499af71fa23c5584155df35e28be52972ca9c81d9c26d305f7f2",
        ),
        (
            "sample",
            sample.to_vec(),
            "0c8d17cae04161a2b7b4aa4461a2eb35698ab51aded609f22d0f12ab66c9c20c",
        ),
        (
            "duplicate-early",
            br#"{"asset":{"version":"2.0","version":"2.1"}}"#.to_vec(),
            "7f659b3b52e4f23e78af4bae2a4e7c0a0ea31aa0337701e8a9d08164c8216000",
        ),
        (
            "duplicate-late",
            br#"{"a":0,"b":1,"c":2,"d":3,"e":4,"f":5,"g":6,"h":7,"a":8}"#.to_vec(),
            "61974aed947bd63f76a9743601df7ec3cf5f4b906fda871666df8dfdfeeba71d",
        ),
        (
            "escaped-equivalent",
            br#"{"asset":{"version":"2.0","vers\u0069on":"2.0"}}"#.to_vec(),
            "7f659b3b52e4f23e78af4bae2a4e7c0a0ea31aa0337701e8a9d08164c8216000",
        ),
        (
            "nested-repeat",
            br#"{"asset":{"version":"2.0"},"a":{"k":1},"b":{"k":2}}"#.to_vec(),
            "2f0c7a0c9e897503c24f7781fd393bc15de22b22222af61186e6850dc5939f03",
        ),
    ];
    for (name, bytes, expected) in cases {
        assert_eq!(corpus_digest(&bytes), expected, "corpus case {name}");
    }
}

/// FA-23 WITNESS (membership work and budgets): at 8/16/32 and
/// larger key counts the parser performs ONE membership probe per
/// member, against the old scan's N(N−1)/2 comparisons. Unique
/// names, escaped-equivalent duplicates, early/late duplicates,
/// and repeated names in distinct objects keep their exact
/// behavior; the depth budget and the byte-bounded member count
/// are unchanged.
#[test]
fn fa23_membership_work_grows_linearly_and_keeps_the_budgets() {
    for n in [8usize, 16, 32, 64, 256, 1024, 65_536] {
        let mut text = String::from("{");
        for index in 0..n {
            if index > 0 {
                text.push(',');
            }
            text.push_str(&format!("\"k{index}\":{index}"));
        }
        text.push('}');
        reset_membership_work();
        let parsed = parse_json(&text).expect("unique names parse");
        let (probes, capacity) = membership_work();
        let Json::Object(members) = parsed else {
            panic!("the root is an object");
        };
        assert_eq!(members.len(), n);
        assert_eq!(probes, n as u64, "one membership probe per member");
        let old_comparisons = n * (n - 1) / 2;
        println!(
            "FA23_KEYS n={n} probes={probes} set_capacity={capacity} \
                 table_bytes~={} old_comparisons={old_comparisons}",
            capacity as usize * std::mem::size_of::<String>()
        );
    }

    // Escaped equivalent keys are the SAME key (the parser's key
    // equality), so they refuse as a duplicate.
    let parse_error = |text: &str| match parse_json(text) {
        Err(error) => error,
        Ok(_) => panic!("the malformed object must refuse"),
    };
    let escaped =
        std::str::from_utf8(br#"{"asset":{"version":"2.0","vers\u0069on":"2.0"}}"#).unwrap();
    assert_eq!(
        parse_error(escaped),
        "the object declares the member 'version' twice (duplicate members \
             are a malformation)"
    );
    // Early and late duplicates keep the same refusal.
    for text in [
        r#"{"a":0,"a":1}"#,
        r#"{"a":0,"b":1,"c":2,"d":3,"e":4,"f":5,"g":6,"h":7,"a":8}"#,
    ] {
        assert_eq!(
            parse_error(text),
            "the object declares the member 'a' twice (duplicate members are \
                 a malformation)"
        );
    }
    // The same spelling in DISTINCT objects is not a duplicate.
    let distinct = parse_json(r#"{"a":{"k":1},"b":{"k":2}}"#).unwrap();
    let Json::Object(members) = distinct else {
        panic!("the root is an object");
    };
    assert_eq!(members.len(), 2);
    // Error ordering: the value is parsed BEFORE the membership
    // check, so a malformed value after a duplicate name reports
    // the value's own error first (the old scan's order).
    let malformed = parse_error(r#"{"a":0,"a": xyz}"#);
    assert!(
        malformed.starts_with("byte") && malformed.contains("does not start a JSON value"),
        "the value error wins: {malformed}"
    );
    // The depth budget is unchanged.
    let deep = format!("{{\"a\": {}{}}}", "[".repeat(70), "]".repeat(70));
    assert_eq!(
        parse_error(&deep),
        "JSON nesting deeper than 64 levels — outside the M5 subset's \
             exact-parse domain"
    );
}

// ═══════════════ store-backed admitted-mesh envelopes ═══════════════

const TEST_ADMITTED_MESH_DOMAIN: &str = "postrust/admitted-mesh/1";

/// Independent wire oracle: this uses only the public Encoder and the
/// documented tag/length form, not the production envelope helper.
fn independent_envelope(domain: &str, source: &[u8]) -> Vec<u8> {
    let mut encoder = Encoder::new();
    encoder.write_str(domain);
    encoder.write_bytes(source);
    encoder.into_bytes()
}

#[test]
fn store_admission_refuses_a_view_shorter_than_its_accessor() {
    let valid = glb(QUAD_GLB_JSON, &quad_payload());
    assert!(
        import_for_store(&valid).is_ok(),
        "the unmodified extent is the positive control"
    );
    let short_view = edited(
        QUAD_GLB_JSON,
        "{ \"buffer\": 0, \"byteOffset\": 0, \"byteLength\": 48, \"target\": 34962 }",
        "{ \"buffer\": 0, \"byteOffset\": 0, \"byteLength\": 44, \"target\": 34962 }",
    );
    match import_for_store(&glb(&short_view, &quad_payload())) {
        Err(ImportRefusal::Subset(message)) => assert_eq!(
            message,
            "accessor 0 reads 48 bytes past its byteOffset 0 but bufferView 0 \
             carries only 44"
        ),
        Err(other) => panic!("wrong extent refusal class: {other:?}"),
        Ok(_) => panic!("a short bufferView produced store output"),
    }
}

#[test]
fn admitted_mesh_identities_match_independent_sample_and_counter_oracles() {
    let cases: [(&str, &[u8], &str); 2] = [
        (
            "sample",
            include_bytes!("../../../../../sample/crate-mesh.glb"),
            "0f1fdfa6a73cd7cc073b8c9acc9b4e343a39166cb5e7155a684faba6bd5d8051",
        ),
        (
            "counter",
            include_bytes!("../../../../../examples/night-counter/counter.glb"),
            "fc736445ac5ec9cba8a7317419f8cc098f3f83c96524e212ad5dc5439a7f4f9a",
        ),
    ];
    for (name, source, expected_identity) in cases {
        let independent = independent_envelope(TEST_ADMITTED_MESH_DOMAIN, source);
        let (program, produced) =
            import_for_store(source).expect("the real admitted mesh imports for store");
        assert_eq!(produced, independent, "{name} independent wire bytes");
        assert_eq!(
            produced,
            admitted_mesh_envelope(source),
            "{name} production helper agrees with the independent oracle"
        );
        assert_eq!(
            admitted_mesh_source(&produced).expect("the canonical envelope decodes"),
            source,
            "{name} source round trip"
        );
        assert_eq!(
            program,
            import(source).expect("the direct public import remains unchanged"),
            "{name} store and direct imports emit the same program"
        );
        assert_eq!(
            hash_object(&produced).hex(),
            expected_identity,
            "{name} identity pin"
        );
        println!(
            "STORE_ART_IDENTITY {name} source_bytes={} envelope_bytes={} sha256={}",
            source.len(),
            produced.len(),
            hash_object(&produced).hex()
        );
    }
}

#[test]
fn admitted_mesh_source_refuses_trailing_foreign_truncated_and_oversized_forms() {
    let valid = independent_envelope(TEST_ADMITTED_MESH_DOMAIN, b"abc");
    // Positive control: the canonical input round-trips. A partial u64 is
    // Truncated; a complete length with insufficient payload is Limit.
    assert_eq!(
        admitted_mesh_source(&valid).expect("the canonical positive control decodes"),
        b"abc"
    );
    let mut trailing = valid.clone();
    trailing.extend_from_slice(&[7, 8, 9]);
    assert!(matches!(
        admitted_mesh_source(&trailing),
        Err(SaveError::Trailing { leftover: 3 })
    ));

    let foreign = independent_envelope("postrust/foreign/1", b"abc");
    assert!(matches!(
        admitted_mesh_source(&foreign),
        Err(SaveError::Domain {
            expected: TEST_ADMITTED_MESH_DOMAIN,
            observed
        }) if observed == "postrust/foreign/1"
    ));

    assert!(matches!(
        admitted_mesh_source(&[]),
        Err(SaveError::Truncated)
    ));
    for end in 0..8 {
        assert!(
            matches!(
                admitted_mesh_source(&valid[..end]),
                Err(SaveError::Truncated)
            ),
            "truncated domain-length prefix of {end} bytes must refuse"
        );
    }
    for end in 8..32 {
        assert!(
            matches!(
                admitted_mesh_source(&valid[..end]),
                Err(SaveError::Limit {
                    section: "domain-tag",
                    kind: "byte-length",
                    value: 24,
                    max
                }) if max == (end - 8) as u64
            ),
            "a complete domain length with only {} payload bytes must refuse typed",
            end - 8
        );
    }
    assert!(matches!(
        admitted_mesh_source(&valid[..32]),
        Err(SaveError::Truncated)
    ));
    let domain_only = independent_envelope(TEST_ADMITTED_MESH_DOMAIN, b"");
    let domain_bytes = domain_only.len() - 8;
    for end in 0..8 {
        let mut truncated = domain_only[..domain_bytes].to_vec();
        truncated.extend_from_slice(&24u64.to_le_bytes()[..end]);
        assert!(
            matches!(admitted_mesh_source(&truncated), Err(SaveError::Truncated)),
            "truncated source-length prefix of {end} bytes must refuse"
        );
    }

    let mut short = Encoder::new();
    short.write_str(TEST_ADMITTED_MESH_DOMAIN);
    short.write_u64(4);
    let mut short = short.into_bytes();
    short.extend_from_slice(b"ab");
    assert!(matches!(
        admitted_mesh_source(&short),
        Err(SaveError::Limit {
            section: TEST_ADMITTED_MESH_DOMAIN,
            kind: "byte-length",
            value: 4,
            max: 2
        })
    ));

    let mut oversized = Encoder::new();
    oversized.write_str(TEST_ADMITTED_MESH_DOMAIN);
    oversized.write_u64(MAX_SOURCE_BYTES + 1);
    assert!(matches!(
        admitted_mesh_source(&oversized.into_bytes()),
        Err(SaveError::Limit {
            section: TEST_ADMITTED_MESH_DOMAIN,
            kind: "byte-length",
            value,
            max: MAX_SOURCE_BYTES
        }) if value == MAX_SOURCE_BYTES + 1
    ));

    let empty = independent_envelope(TEST_ADMITTED_MESH_DOMAIN, b"");
    assert!(
        admitted_mesh_source(&empty)
            .expect("the wire decoder strips a zero-length section")
            .is_empty()
    );
    assert!(
        import_for_store(b"").is_err(),
        "an empty source still refuses admission before store output"
    );
}

#[test]
fn store_admission_refuses_invalid_indices_normals_and_oversized_sources() {
    let mut invalid_index = quad_payload();
    invalid_index[138..140].copy_from_slice(&9u16.to_le_bytes());
    match import_for_store(&glb(QUAD_GLB_JSON, &invalid_index)) {
        Err(ImportRefusal::Subset(message)) => {
            assert!(message.contains("references vertex 9"), "{message}");
        }
        Err(other) => panic!("wrong index refusal class: {other:?}"),
        Ok(_) => panic!("an out-of-bounds index produced store output"),
    }

    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut invalid_normal = quad_payload();
        invalid_normal[48..52].copy_from_slice(&invalid.to_le_bytes());
        match import_for_store(&glb(QUAD_GLB_JSON, &invalid_normal)) {
            Err(ImportRefusal::Admission(message)) => {
                assert!(message.contains("normal"), "{message}");
            }
            Err(other) => panic!("wrong normal refusal class: {other:?}"),
            Ok(_) => panic!("a nonfinite normal produced store output"),
        }
    }

    let oversized = vec![0_u8; MAX_SOURCE_BYTES as usize + 1];
    match import_for_store(&oversized) {
        Err(ImportRefusal::Subset(message)) => {
            assert_eq!(message, "mesh exceeds the M5 source ceiling");
        }
        Err(other) => panic!("wrong oversize refusal class: {other:?}"),
        Ok(_) => panic!("an oversized source produced store output"),
    }
}

#[test]
fn imported_pusher_preserves_the_authored_palette_and_refuses_outside_the_rig() {
    use crate::admitted_skin::{decode_skin_source, encode_skin_source, pusher_skin_asset};
    const SAMPLE: &[u8] = include_bytes!("../../../../../sample/pusher.glb");
    assert!(import(SAMPLE).is_err());
    let skin = import_pusher(SAMPLE).unwrap();
    let bytes = encode_skin_source(&skin);
    let reopened = decode_skin_source(&bytes).unwrap();
    assert_eq!(bytes, encode_skin_source(&reopened));
    assert_eq!(skin.pose_block_digest(60), reopened.pose_block_digest(60));
    assert_eq!(skin.clip().keyframes().len(), 4);
    let reference = pusher_skin_asset();
    for (key, expected) in skin
        .clip()
        .keyframes()
        .iter()
        .zip(reference.clip().keyframes())
    {
        assert_eq!(key.time, expected.time);
        for (joint, fixture) in key.pose.iter().zip(&expected.pose) {
            assert_eq!(joint.delta_turns, fixture.delta_turns);
            for (a, b) in joint.delta_pos.iter().zip(fixture.delta_pos) {
                assert!((a - b).abs() < 1e-6);
            }
        }
    }
    let Container::Glb {
        json,
        bin: Some(bin),
    } = split_container(SAMPLE).unwrap()
    else {
        panic!()
    };
    for (from, to) in [
        ("LINEAR", "CUBICSPLINE"),
        ("\"node\":1,", "\"node\":99,"),
        ("\"skin\":0", "\"skin\":1"),
        ("\"JOINTS_0\":3", "\"JOINTS_0\":4"),
        ("\"count\":396", "\"count\":1844674407370955161"),
        ("\"byteOffset\":0", "\"byteOffset\":999996"),
        ("\"joints\":[0,1", "\"joints\":[0,0"),
        ("\"nodes\":[0,11]", "\"nodes\":[0,0]"),
    ] {
        assert!(json.contains(from));
        assert!(
            import_pusher(&glb(&json.replacen(from, to, 1), bin)).is_err(),
            "{from}"
        );
    }
    let mut corrupt = bin.to_vec();
    corrupt[0] ^= 1;
    assert!(import_pusher(&glb(json, &corrupt)).is_err());
    let mut corrupt = bin.to_vec();
    let end = corrupt.len();
    corrupt[end - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(import_pusher(&glb(json, &corrupt)).is_err());
}
