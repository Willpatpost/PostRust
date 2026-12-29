//! The separate [`import_pusher`] path reads one animated compatibility rig.
//! [`import`] retains the static contract below.
//!
//! The M5 glTF SUBSET importer (the M4M5 chain directive §1c — LAW:
//! the repo-root AGENTS.md dependency pillar, priority 10 + tie-break
//! 5): a pure, headless-callable reader that turns glTF 2.0 bytes
//! into the renderer's ADMITTED scene-authoring shape — one
//! [`SceneProgram`] whose mesh, material and albedo content the
//! lit-textured [`LitVertex`](engine_renderer::lit_mesh::LitVertex) pipeline consumes verbatim through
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
//! [`import`] is the whole parse surface: `bytes ->
//! Result<SceneProgram, ImportRefusal>`. It is PURE (no clock, no
//! filesystem, no network — the only input is the byte slice; the
//! buffer data comes from the GLB BIN chunk or an embedded base64
//! data URI, never an external file), and it ADMITS before returning
//! — the program's own [`SceneProgram::admit`] runs inside
//! [`import`], so a file whose content crosses the renderer's
//! admission boundary (a nonfinite vertex, an inverted range)
//! refuses AT IMPORT TIME as [`ImportRefusal::Admission`], never
//! later at attach. The m5c import action consumes this verbatim;
//! the returned program hands straight to `attach_program`. The
//! UI flow's ONE I/O companion is [`read_source`] (FA-14): it opens
//! the path under the 64 MiB admission ceiling and hands the bounded
//! bytes to `import`; the parse itself stays pure.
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
//!   [`IndexStream`](engine_renderer::IndexStream) carries) becomes the R11 indexed form; a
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
//!   `[0,1]` (the glTF 2.0 domain — outside refuses). Texture
//!   references (`baseColorTexture`, `metallicRoughnessTexture`,
//!   `normalTexture`, `occlusionTexture`, `emissiveTexture`),
//!   `alphaMode` beyond OPAQUE, `doubleSided`, and `emissiveFactor`
//!   all refuse — the admitted Blinn-Phong pipeline has no term for
//!   them (opaque, backface-culled, non-emissive statics).
//!
//! ## The mapping into the admitted shapes
//!
//! - **Geometry:** the glTF vertex `i` is the tuple
//!   (`POSITION[i]`, `NORMAL[i]`, `TEXCOORD_0[i]`) read as little-endian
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
//!   onto the admitted Blinn-Phong [`Material`](engine_renderer::lit_scene::Material): the specular color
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
//!   ([`TextureRole::ProceduralSceneAlbedo`](engine_renderer::textures::TextureRole::ProceduralSceneAlbedo)) — the SAME route the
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
use std::fs;
use std::io::{self, Read as _};
use std::path::Path;

use container::{Container, split_container};
use engine_renderer::SceneProgram;
use json::{Json, parse_json};

mod buffer;
mod envelope;
#[cfg(test)]
pub(crate) use envelope::admitted_mesh_envelope;
pub use envelope::{admitted_mesh_source, import_for_store};
mod container;
mod json;
mod mapping;
mod material;
mod mesh;
mod skin;
mod subset;
pub use skin::import_pusher;

#[cfg(test)]
mod tests;

// ═══════════════════ the public seam ═══════════════════

/// The import source's byte ceiling (the admitted-mesh envelope's
/// documented 64 MiB bound). The UI's source read enforces it on the
/// OPENED handle's metadata BEFORE any whole-file allocation, and the
/// read itself is capped at this plus one so a file that grows after
/// the metadata inspection cannot bypass the admission.
pub const MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

/// Why the import flow's source read refused (FA-14): a missing or
/// unreadable path, an over-ceiling file, or a file that changed size
/// between the metadata inspection and the bounded read. The parser's
/// own refusals stay [`ImportRefusal`]'s.
#[derive(Debug)]
pub enum SourceReadError {
    /// The path could not be opened.
    Open { path: String, source: io::Error },
    /// The opened handle's metadata could not be read.
    Metadata { path: String, source: io::Error },
    /// The file is (or became) larger than the admission ceiling.
    TooLarge { len: u64 },
    /// The file's size changed between inspection and read.
    Changed { declared: u64, read: u64 },
    /// The bounded read itself failed.
    Read { path: String, source: io::Error },
}

impl fmt::Display for SourceReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceReadError::Open { path, source }
            | SourceReadError::Metadata { path, source }
            | SourceReadError::Read { path, source } => {
                write!(f, "read the mesh file {path}: {source}")
            }
            SourceReadError::TooLarge { .. } => {
                f.write_str("the mesh file is larger than the M5 import ceiling")
            }
            SourceReadError::Changed { declared, read } => write!(
                f,
                "the mesh file changed size while it was being read \
                 ({declared} bytes at inspection, {read} read)"
            ),
        }
    }
}

impl std::error::Error for SourceReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SourceReadError::Open { source, .. }
            | SourceReadError::Metadata { source, .. }
            | SourceReadError::Read { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Reads one import source under [`MAX_SOURCE_BYTES`] (FA-14): open
/// first, inspect the OPENED handle's metadata, refuse an oversize
/// file before allocating, and bound the actual read at
/// `MAX_SOURCE_BYTES + 1` so a file that grows after the inspection
/// cannot bypass the ceiling. A file that shrinks (or grows within
/// the ceiling) between inspection and read is a typed refusal, not
/// a silently truncated parse. The parser itself stays pure
/// ([`import`] takes bytes); this is the UI flow's I/O boundary.
pub fn read_source(path: &Path) -> Result<Vec<u8>, SourceReadError> {
    let file = fs::File::open(path).map_err(|source| SourceReadError::Open {
        path: path.display().to_string(),
        source,
    })?;
    let declared = file
        .metadata()
        .map_err(|source| SourceReadError::Metadata {
            path: path.display().to_string(),
            source,
        })?
        .len();
    if declared > MAX_SOURCE_BYTES {
        return Err(SourceReadError::TooLarge { len: declared });
    }
    read_source_bounded(file, declared, path)
}

/// The bounded-read half of [`read_source`], split out so the
/// truncation/growth arms are witnessable over an in-memory reader
/// with the declared length the metadata call would have supplied.
fn read_source_bounded(
    reader: impl io::Read,
    declared: u64,
    path: &Path,
) -> Result<Vec<u8>, SourceReadError> {
    if declared > MAX_SOURCE_BYTES {
        return Err(SourceReadError::TooLarge { len: declared });
    }
    let mut bytes = Vec::with_capacity(declared as usize);
    let read = reader
        .take(MAX_SOURCE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| SourceReadError::Read {
            path: path.display().to_string(),
            source,
        })?;
    if read as u64 > MAX_SOURCE_BYTES {
        // The file grew past the ceiling after metadata inspection:
        // the read stopped at ceiling + 1, never at the grown size.
        return Err(SourceReadError::TooLarge { len: read as u64 });
    }
    if read as u64 != declared {
        return Err(SourceReadError::Changed {
            declared,
            read: read as u64,
        });
    }
    Ok(bytes)
}

/// Why a glTF input refused import — the typed, fail-closed refusal
/// the m5c import action surfaces verbatim (never a panic on any
/// public path — the na3 law). Four classes, each carrying its
/// boundary-naming message:
///
/// - [`Self::Container`] — the GLB wrapper is malformed (magic,
///   version, declared length, chunk headers, alignment, padding,
///   truncation, more than the two chunks).
/// - [`Self::Json`] — the JSON text is malformed (UTF-8, structure,
///   string escapes, number forms, nesting depth).
/// - [`Self::Subset`] — the input names content outside the M5
///   subset (the module doc's table — the refusal contract the
///   battery witnesses message-for-message).
/// - [`Self::Admission`] — the content crossed the RENDERER's
///   admission boundary (the [`SceneProgram::admit`] contract —
///   a nonfinite vertex, a degenerate table); the message is the
///   renderer's own, carried verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportRefusal {
    /// The GLB container is malformed.
    Container(String),
    /// The JSON text is malformed.
    Json(String),
    /// The input names content outside the M5 subset.
    Subset(String),
    /// The content crossed the renderer's admission boundary.
    Admission(String),
}

impl fmt::Display for ImportRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportRefusal::Container(message)
            | ImportRefusal::Json(message)
            | ImportRefusal::Subset(message)
            | ImportRefusal::Admission(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ImportRefusal {}

/// Imports glTF 2.0 bytes as the renderer's admitted scene-authoring
/// shape — the m5c seam (the module doc's contract). Pure and
/// headless-callable: the only input is the byte slice, and the
/// output admits (the program's own [`SceneProgram::admit`] runs
/// here), so every refusal — container, JSON, subset, admission —
/// surfaces at import time with the typed message. See the module
/// doc for the full subset and the mapping.
pub fn import(bytes: &[u8]) -> Result<SceneProgram, ImportRefusal> {
    let program = build_program(bytes)?;
    program
        .validate()
        .map_err(|error| ImportRefusal::Admission(error.to_string()))?;
    Ok(program)
}

/// Builds the admitted [`SceneProgram`] from the input bytes — the
/// whole subset walk (the module doc's contract, in read order:
/// container, JSON, asset, the refusing families, the one mesh's
/// one primitive, the one material's factors, the one buffer, the
/// views and accessors, then the decode and the mapping).
fn build_program(bytes: &[u8]) -> Result<SceneProgram, ImportRefusal> {
    // ---- the container and the JSON document ----
    let container = split_container(bytes)?;
    let json_text = match &container {
        Container::Text(text) => text,
        Container::Glb { json, .. } => json,
    };
    let root = parse_json(json_text).map_err(ImportRefusal::Json)?;
    let root = match &root {
        Json::Object(members) => members,
        _ => {
            return Err(ImportRefusal::Subset(
                "the glTF document's top level must be a JSON object".into(),
            ));
        }
    };

    subset::validate_root(root)?;
    let primitive = subset::primitive(root)?;
    let factors = material::read_factors(root, primitive.material_member)?;
    let source = buffer::read(root, &container)?;
    let (vertices, stream) = mesh::read(root, primitive, source.bytes())?;
    mapping::program(vertices, stream, factors)
}
