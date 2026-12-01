//! The M5 glTF SUBSET importer (the M4M5 chain directive §1c — LAW:
//! the repo-root AGENTS.md dependency pillar, priority 10 + tie-break
//! 5): a pure, headless-callable reader that turns glTF 2.0 bytes
//! into the renderer's ADMITTED scene-authoring shape — one
//! [`SceneProgram`] whose mesh, material and albedo content the
//! lit-textured [`LitVertex`] pipeline consumes verbatim through
//! [`engine_renderer::Renderer::attach_program`] (the R4 generalized
//! authoring tier; the R11 indexed extension's own doc names
//! "hand-authored from an importer" as the index stream's second
//! builder beside the exact-equality indexer). M3r's reference room
//! proved that pipeline the hard way (the D-G5-1 albedo route, the
//! Blinn-Phong day preset); THIS module is the asset side — the
//! first authored content that enters the editor from outside the
//! program's own source.
//!
//! ZERO new dependencies (the hand-roll law — the engine has
//! hand-rolled its own SHA-256 and collision core): the JSON reader,
//! the GLB container reader and the base64 decoder all live in this
//! module. No serde, no gltf crate, nothing from crates.io.
//!
//! ## The seam (the m5c contract)
//!
//! [`import`] is the whole surface: `bytes -> Result<SceneProgram,
//! ImportRefusal>`. It is PURE (no clock, no filesystem, no network
//! — the only input is the byte slice; the buffer data comes from
//! the GLB BIN chunk or an embedded base64 data URI, never an
//! external file), and it ADMITS before returning — the program's
//! own [`SceneProgram::admit`] runs inside [`import`], so a file
//! whose content crosses the renderer's admission boundary (a
//! nonfinite vertex, an inverted range) refuses AT IMPORT TIME as
//! [`ImportRefusal::Admission`], never later at attach. The m5c
//! import action consumes this verbatim; the returned program hands
//! straight to `attach_program`.
//!
//! ## The subset (fail-closed, typed — the admission discipline)
//!
//! ONE static mesh, ONE material, triangles. Everything the subset
//! does not read REFUSES with a typed message naming the crossed
//! boundary — never a panic on any public path (the na3 law), never
//! a silent skip. The admitted glTF shape, in full:
//!
//! - **Container:** a GLB binary container (magic `glTF`, version 2)
//!   or a bare JSON text document. The GLB form carries the buffer
//!   as its BIN chunk; the JSON text form carries it as a base64
//!   data URI (`data:application/octet-stream;base64,` or
//!   `data:application/gltf-buffer;base64,` — the two MIME forms the
//!   glTF 2.0 spec names for buffers). External URIs (file paths,
//!   http) refuse: the importer does no I/O beyond the input bytes.
//!   This is the recorded choice the brief leaves to the lane; a
//!   hermetic importer cannot follow a path, and a JSON text
//!   document without embedded data cannot parse at all.
//! - **Structure:** `asset.version` `"2.0"` (minVersion, when
//!   present, also `"2.0"`); exactly ONE mesh holding exactly ONE
//!   primitive; at most ONE material. `scene`/`scenes`/`nodes`
//!   (scene graphs), `skins`, `animations`, primitive `targets`
//!   (morph targets), `cameras`, and every extension
//!   (`extensionsUsed`/`extensionsRequired` entries, extension
//!   objects) refuse — the owner's §1c ruling verbatim ("no skins,
//!   animations, morph targets, or scene graphs at M5"). Images,
//!   textures and samplers refuse: PNG/JPEG decode is outside the
//!   M5 subset (the roadmap's own line — "beginning with a static
//!   mesh and material"), and the material maps through its scalar
//!   factors. POSITION `min`/`max` metadata is admitted and IGNORED
//!   — the mesh bounds come from the importer's own fixed-order
//!   walk over the position data, never from advisory numbers a
//!   file could get wrong.
//! - **The primitive:** `mode` 4 (TRIANGLES) only; attributes
//!   exactly `POSITION`, `NORMAL` and `TEXCOORD_0` (missing normals
//!   or UVs refuse — the lit pipeline needs them, never synthesize;
//!   any further attribute — TANGENT, COLOR_0, a second UV set,
//!   skin weights — refuses). Indices are OPTIONAL: an indexed
//!   primitive (componentType 5123 UNSIGNED_SHORT or 5125
//!   UNSIGNED_INT — the two widths the renderer's
//!   [`IndexStream`] carries) becomes the R11 indexed form; a
//!   nonindexed primitive becomes the landed flat form (the
//!   identity semantics: the stream is the vertex order itself).
//!   u8 indices (5121) refuse — no third width exists to carry
//!   them. All attribute accessors are FLOAT (5126) of the right
//!   type (VEC3/VEC3/VEC2); normalized or sparse accessors refuse.
//! - **BufferViews:** tightly packed and non-interleaved — a
//!   declared `byteStride` refuses; `byteOffset` (when present)
//!   must be a multiple of 4 (the glTF container contract) and the
//!   accessor's `byteOffset` a multiple of its element size;
//!   `target`, when declared, must match the view's use (34962 for
//!   attributes, 34963 for indices). Every view and every accessor
//!   in the file must be one the primitive reads — an unreferenced
//!   entry is content the subset cannot vouch for, so it refuses.
//!   A GLB buffer must not declare a `uri` (the BIN chunk IS the
//!   buffer); its `byteLength` must fit the chunk, and the chunk's
//!   padding past `byteLength` must be zeros.
//! - **The material:** `pbrMetallicRoughness` scalar factors only.
//!   `baseColorFactor` (default `[1,1,1,1]`), `metallicFactor`
//!   (default 1) and `roughnessFactor` (default 1), each inside
//!   [0,1] (the glTF 2.0 domain — outside refuses). Texture
//!   references (`baseColorTexture`, `metallicRoughnessTexture`,
//!   `normalTexture`, `occlusionTexture`, `emissiveTexture`),
//!   `alphaMode` beyond OPAQUE, `doubleSided`, and `emissiveFactor`
//!   all refuse — the admitted Blinn-Phong pipeline has no term for
//!   them (opaque, backface-culled, non-emissive statics).
//!
//! ## The mapping into the admitted shapes
//!
//! - **Geometry:** the glTF vertex `i` is the tuple
//!   (POSITION[i], NORMAL[i], TEXCOORD_0[i]) read as little-endian
//!   f32 bits — a pure byte unpacking, no arithmetic, so the bits
//!   pass through untouched (the m4c fixture's byte-packed
//!   discipline). NO WELDING: the vertex buffer is the file's own
//!   table and the index stream references it as-is (R11's rule —
//!   "the admission is bounds-checking only"). The one material's
//!   draw covers the whole mesh: `[0..vertex_count]` as the vertex
//!   span, `[0..index_count]` as the index draw table (one entry —
//!   one material). The primitive's local bounds and the scene
//!   bounds are the SAME whole-mesh AABB from the importer's
//!   fixed-order walk. The ground plan is `None` — an imported
//!   static declares no wet roles (a DRY scene; the editor's room
//!   authoring owns the wet composition).
//! - **The material** maps glTF's own dielectric-metallic model
//!   onto the admitted Blinn-Phong [`Material`]: the specular color
//!   is the glTF F0 reflectance (the spec's own approximation —
//!   dielectric 0.04 lerped toward the base color by the metallic
//!   factor), computed in f64 with one fixed operation order and
//!   narrowed once to f32; the shininess is a documented
//!   power-of-two ladder over the roughness factor (the R5 domain —
//!   the shader's repeated-squaring exponent is exact only for
//!   powers of two):
//!
//!   | roughnessFactor | shininess |
//!   |---|---|
//!   | < 0.125 | 128 |
//!   | < 0.25 | 64 |
//!   | < 0.5 | 32 |
//!   | < 0.75 | 16 |
//!   | otherwise | 8 |
//!
//! - **The albedo:** the admitted pipeline is lit-TEXTURED — the
//!   material's `texture` field must index a non-empty asset set —
//!   so the base color rides a synthesized 1×1 RGBA8 flat albedo:
//!   each component quantized round-half-up (`trunc(c·255 + 0.5)`,
//!   one fptoui cast — no libm surface). The asset enters through
//!   the D-G5-1 linear-data grandfather role
//!   ([`TextureRole::ProceduralSceneAlbedo`]) — the SAME route the
//!   landed reference room's albedo takes: the glTF base color
//!   factor is a LINEAR color, the grandfather's UNORM view passes
//!   linear bytes undecoded, and nearest filtering over a uniform
//!   texel grid is exact. The sRGB `WorldMaterial` route is the
//!   image-decode lane's (an authored PNG carries sRGB bytes for
//!   it) — computing the sRGB ENCODE here would need a
//!   transcendental, and the house arithmetic is libm-free. The
//!   recorded approximation is the 1/255 quantization alone. The
//!   alpha byte carries the authored factor quantized; the lit
//!   equation reads rgb only (opaque statics).
//!
//! ## Determinism (the house pillar)
//!
//! Identical input bytes produce identical output on every
//! platform. The JSON number reader is exact-domain: an integer
//! form parses as i64 (checked); a decimal form parses as a ≤
//! 19-digit u64 mantissa times a correctly-rounded power of ten
//! from a 45-entry table (10^k for k in −22..=22 — exactly
//! representable for k ≥ 0, correctly rounded below), ONE IEEE-754
//! multiply, then the single f64→f32 narrowing at the mapping.
//! Number forms outside that domain (more digits, larger folded
//! exponents) refuse rather than parsing inexactly — every
//! real-world exporter float is well inside it. No strtod (locale
//! and platform rounding variance), no transcendentals anywhere in
//! the parse (the m4c discipline). The geometry is byte-unpacked
//! f32; the bounds walk is a fixed-order f32 min/max fold; the two
//! container forms of the same content parse to the SAME program
//! (the battery's agreement witness).
//!
//! ## Gating
//!
//! The module is `presentation`-gated: it references
//! engine-renderer's authoring types ([`SceneProgram`] and its
//! fields), and engine-renderer is engine-slice's OPTIONAL
//! dependency resolved only through that feature (the E10 shape).
//! The reading itself is pure CPU over the input bytes — no SDL, no
//! Vulkan, no device — so the headless composition simply compiles
//! without this module, exactly as it does without the viewport.

use std::fmt;
use std::ops::Range;

use engine_renderer::lit_mesh::LitVertex;
use engine_renderer::lit_scene::Material;
use engine_renderer::textures::TextureRole;
use engine_renderer::{
    IndexStream, IndexedGeometry, SceneBounds, SceneMesh, SceneProgram, TextureAsset, TextureExtent,
};

#[cfg(test)]
mod tests {
    use super::*;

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
        let from_text = import(QUAD_GLTF_JSON.as_bytes())
            .expect("the subset quad imports from the JSON text form");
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
        let program =
            import(&glb(&json, &quad_payload())).expect("the default-material quad imports");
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
        let refusal = import(&glb(QUAD_GLB_JSON, &payload))
            .expect_err("a NaN position refuses at import time");
        assert!(matches!(refusal, ImportRefusal::Admission(_)));
        assert_eq!(
            refusal.to_string(),
            "Vulkan error: scene mesh vertex 0 carries a nonfinite component (position \
             [NaN, 0.0, 0.0], normal [0.0, 1.0, 0.0], uv [0.0, 0.0] — malformed \
             geometry reaches the shaders silently)"
        );
    }
}
