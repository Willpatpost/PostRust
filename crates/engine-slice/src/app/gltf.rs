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

use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::io::{self, Read as _};
use std::ops::Range;
use std::path::Path;

use engine_renderer::lit_mesh::LitVertex;
use engine_renderer::lit_scene::Material;
use engine_renderer::textures::TextureRole;
use engine_renderer::{
    IndexStream, IndexedGeometry, SceneBounds, SceneMesh, SceneProgram, TextureAsset, TextureExtent,
};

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
        .admit()
        .map_err(|error| ImportRefusal::Admission(error.to_string()))?;
    Ok(program)
}

// ═══════════════════ the container split ═══════════════════

/// The input's container form: a bare JSON text document, or a GLB
/// binary container split into its JSON chunk (a `&str` slice of the
/// input) and its optional BIN chunk (a byte slice of the input).
enum Container<'a> {
    /// A `.gltf` JSON text document (the buffer rides a data URI).
    Text(&'a str),
    /// A `.glb` binary container.
    Glb {
        /// The JSON chunk's text.
        json: &'a str,
        /// The BIN chunk's bytes (`None` when the container carries
        /// no BIN chunk — then a buffer needing bytes refuses).
        bin: Option<&'a [u8]>,
    },
}

/// The GLB JSON chunk's type marker — the bytes `"JSON"` read as the
/// little-endian u32 the header carries.
const GLB_JSON_TYPE: u32 = 0x4E4F_534A;
/// The GLB BIN chunk's type marker — the bytes `"BIN\0"` read as the
/// little-endian u32 the header carries.
const GLB_BIN_TYPE: u32 = 0x004E_4942;

/// Splits the input into its container form, refusing every
/// malformed wrapper (magic, version, declared length, chunk
/// headers, chunk alignment, truncation, a third chunk). The JSON
/// text is UTF-8-validated here (a [`ImportRefusal::Json`] refusal
/// — the text's own malformation, wherever it rides).
fn split_container(bytes: &[u8]) -> Result<Container<'_>, ImportRefusal> {
    if bytes.starts_with(b"glTF") {
        if bytes.len() < 12 {
            return Err(ImportRefusal::Container(format!(
                "the GLB container ends inside its 12-byte header ({} bytes present)",
                bytes.len()
            )));
        }
        let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if version != 2 {
            return Err(ImportRefusal::Container(format!(
                "the GLB container declares version {version} — the M5 subset reads \
                 version 2 (glTF 2.0)"
            )));
        }
        let declared = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        if declared as usize != bytes.len() {
            return Err(ImportRefusal::Container(format!(
                "the GLB container declares {declared} bytes but the input carries {} \
                 (truncated or overlong)",
                bytes.len()
            )));
        }
        // The JSON chunk — always first.
        let mut at = 12usize;
        let (json_len, json_type) = read_chunk_header(bytes, at, "JSON")?;
        if json_type != GLB_JSON_TYPE {
            return Err(ImportRefusal::Container(format!(
                "the GLB container's first chunk has type {json_type:#010x} — the JSON \
                 chunk ({GLB_JSON_TYPE:#010x}) must come first"
            )));
        }
        if json_len % 4 != 0 {
            return Err(ImportRefusal::Container(format!(
                "the GLB container's JSON chunk is {json_len} bytes long — chunk lengths \
                 must be multiples of 4"
            )));
        }
        at += 8;
        let json_bytes = chunk_data(bytes, at, json_len, "JSON")?;
        at += json_len as usize;
        let json = std::str::from_utf8(json_bytes).map_err(|error| {
            ImportRefusal::Json(format!("the GLB JSON chunk is not valid UTF-8 ({error})"))
        })?;
        // The optional BIN chunk — always second, always last.
        let bin = if at < bytes.len() {
            let (bin_len, bin_type) = read_chunk_header(bytes, at, "BIN")?;
            if bin_type != GLB_BIN_TYPE {
                return Err(ImportRefusal::Container(format!(
                    "the GLB container's second chunk has type {bin_type:#010x} — only \
                     the BIN chunk ({GLB_BIN_TYPE:#010x}) may follow the JSON chunk"
                )));
            }
            if bin_len % 4 != 0 {
                return Err(ImportRefusal::Container(format!(
                    "the GLB container's BIN chunk is {bin_len} bytes long — chunk \
                     lengths must be multiples of 4"
                )));
            }
            at += 8;
            let chunk = chunk_data(bytes, at, bin_len, "BIN")?;
            at += bin_len as usize;
            if at != bytes.len() {
                return Err(ImportRefusal::Container(
                    "the GLB container carries more than the JSON and BIN chunks — the \
                     M5 subset admits at most the two"
                        .into(),
                ));
            }
            Some(chunk)
        } else {
            None
        };
        Ok(Container::Glb { json, bin })
    } else if bytes.first() == Some(&b'{') {
        let text = std::str::from_utf8(bytes).map_err(|error| {
            ImportRefusal::Json(format!("the JSON text is not valid UTF-8 ({error})"))
        })?;
        Ok(Container::Text(text))
    } else {
        Err(ImportRefusal::Container(
            "neither a GLB container nor a JSON text document — the M5 subset reads the \
             GLB binary form (magic 'glTF') or a bare JSON object"
                .into(),
        ))
    }
}

/// Reads one chunk header (length + type) at `at`, refusing a
/// truncated header. `which` names the chunk in the refusal. The
/// caller's `at` is always ≤ the input's length (the 12-byte header
/// check below, then each chunk's `chunk_data` bounds check before
/// the cursor advances past it), so the remaining-byte count cannot
/// underflow.
fn read_chunk_header(bytes: &[u8], at: usize, which: &str) -> Result<(u32, u32), ImportRefusal> {
    if bytes.len() - at < 8 {
        return Err(ImportRefusal::Container(format!(
            "the GLB container ends inside the {which} chunk's header ({} of the 8 \
             header bytes present)",
            bytes.len() - at
        )));
    }
    let length = u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let kind = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
    Ok((length, kind))
}

/// Returns the `length`-byte chunk data at `at`, refusing an
/// overrunning (truncated) declaration.
fn chunk_data<'a>(
    bytes: &'a [u8],
    at: usize,
    length: u32,
    which: &str,
) -> Result<&'a [u8], ImportRefusal> {
    let available = bytes.len() - at;
    if available < length as usize {
        return Err(ImportRefusal::Container(format!(
            "the GLB container's {which} chunk declares {length} bytes but only \
             {available} remain (truncated)"
        )));
    }
    Ok(&bytes[at..at + length as usize])
}

// ═══════════════════ the JSON reader (hand-rolled) ═══════════════════

/// One parsed JSON value. The subset reader's own DOM — arrays keep
/// file order (deterministic walks), objects keep member order with
/// duplicates refused at parse. Numbers keep their FORM: an integer
/// form stays [`Self::Int`] (exact, for counts and offsets), a
/// decimal or exponent form becomes [`Self::Float`] through the
/// exact-domain conversion (the module doc's determinism section).
enum Json {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Null,
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Whether this is the `null` literal.
    fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }
}

/// The exact-domain power-of-ten table: 10^k for k in −22..=22,
/// correctly rounded (exactly representable for k ≥ 0). One IEEE-754
/// multiply off the mantissa — platform-uniform by construction,
/// never strtod.
const POW10: [f64; 45] = [
    1e-22, 1e-21, 1e-20, 1e-19, 1e-18, 1e-17, 1e-16, 1e-15, 1e-14, 1e-13, 1e-12, 1e-11, 1e-10,
    1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2, 1e-1, 1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7,
    1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// The nesting depth cap — a hand-rolled recursive reader must never
/// turn adversarial nesting into a stack overflow (the na3 law: no
/// panic-equivalent on any public path). glTF's real depth is ~4.
const JSON_MAX_DEPTH: u32 = 64;

/// The mantissa digit cap — the exact-parse domain's u64 bound (19
/// nines still fit; a twentieth digit refuses rather than parsing
/// inexactly).
const JSON_MAX_DIGITS: u32 = 19;

/// The folded-exponent bound — the table's extent (|10^E| ≤ 10^22).
const JSON_MAX_EXPONENT: i32 = 22;

// FA-23 test instrumentation: one count per per-object membership
// operation (the replacement for the old O(N²) scan's comparisons)
// and the membership set's final capacity for the growth/memory
// record. Test-only; production carries no counter.
#[cfg(test)]
thread_local! {
    static JSON_MEMBERSHIP_PROBES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static JSON_MEMBERSHIP_CAPACITY: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Resets the membership-work counters (test-only).
#[cfg(test)]
fn reset_membership_work() {
    JSON_MEMBERSHIP_PROBES.with(|count| count.set(0));
    JSON_MEMBERSHIP_CAPACITY.with(|capacity| capacity.set(0));
}

/// The membership probes and final set capacity (test-only).
#[cfg(test)]
fn membership_work() -> (u64, u64) {
    (
        JSON_MEMBERSHIP_PROBES.with(|count| count.get()),
        JSON_MEMBERSHIP_CAPACITY.with(|capacity| capacity.get()),
    )
}

/// Parses a complete JSON document (one value, trailing whitespace
/// only). Every malformation refuses with the byte position in the
/// message.
fn parse_json(text: &str) -> Result<Json, String> {
    let mut reader = JsonReader {
        bytes: text.as_bytes(),
        pos: 0,
    };
    reader.skip_whitespace();
    let value = reader.read_value(0)?;
    reader.skip_whitespace();
    if reader.pos != reader.bytes.len() {
        return Err(format!(
            "trailing content after the JSON document at byte {}",
            reader.pos
        ));
    }
    Ok(value)
}

/// The byte-cursor JSON reader. Strings collect raw bytes and
/// UTF-8-validate the result (the slice can only cut at `"` bytes,
/// which never appear inside a multi-byte sequence, so the
/// validation is fail-closed belt-and-braces, not a parse step).
struct JsonReader<'t> {
    bytes: &'t [u8],
    pos: usize,
}

impl JsonReader<'_> {
    /// The byte under the cursor, if any.
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    /// Advances past one byte, refusing the end of the text.
    fn advance(&mut self) -> Result<u8, String> {
        let byte = self
            .peek()
            .ok_or_else(|| "the JSON text ends where a value must continue".to_owned())?;
        self.pos += 1;
        Ok(byte)
    }

    /// Skips JSON whitespace (space, tab, LF, CR — RFC 8259's set).
    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    /// Reads one value at the given depth (the cap refuses adversarial
    /// nesting before the recursion can overflow the stack).
    fn read_value(&mut self, depth: u32) -> Result<Json, String> {
        if depth > JSON_MAX_DEPTH {
            return Err(format!(
                "JSON nesting deeper than {JSON_MAX_DEPTH} levels — outside the M5 \
                 subset's exact-parse domain"
            ));
        }
        match self.peek() {
            Some(b'{') => {
                self.pos += 1;
                self.read_object(depth).map(Json::Object)
            }
            Some(b'[') => {
                self.pos += 1;
                self.read_array(depth).map(Json::Array)
            }
            Some(b'"') => {
                self.pos += 1;
                self.read_string().map(Json::Str)
            }
            Some(b't') => self.read_literal(b"true", Json::Bool(true)),
            Some(b'f') => self.read_literal(b"false", Json::Bool(false)),
            Some(b'n') => self.read_literal(b"null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.read_number(),
            Some(byte) => Err(format!(
                "byte {:#04x} at offset {} does not start a JSON value",
                byte, self.pos
            )),
            None => Err("the JSON text is empty".to_owned()),
        }
    }

    /// Reads a keyword literal (`true`/`false`/`null`), refusing a
    /// truncated or corrupted spelling.
    fn read_literal(&mut self, expected: &[u8], value: Json) -> Result<Json, String> {
        if self.bytes.len() - self.pos < expected.len()
            || &self.bytes[self.pos..self.pos + expected.len()] != expected
        {
            return Err(format!(
                "the JSON text at offset {} is not the literal '{}'",
                self.pos,
                String::from_utf8_lossy(expected)
            ));
        }
        self.pos += expected.len();
        Ok(value)
    }

    /// Reads an object — `{` already consumed. Duplicate member names
    /// refuse (a DOM that could disagree with itself is a
    /// malformation, and the subset's lookups are by name).
    ///
    /// FA-23: duplicate detection is a PER-OBJECT membership set, not
    /// a rescan of every preceding member. The set is membership-only
    /// (never iterated), so its hash seed cannot reach any output —
    /// acceptance, member order and the duplicate refusal stay exactly
    /// the old scan's. The value is parsed BEFORE the membership
    /// check, preserving the old error ordering (a malformed value
    /// after a duplicate name still reports the value's error first).
    fn read_object(&mut self, depth: u32) -> Result<Vec<(String, Json)>, String> {
        let mut members: Vec<(String, Json)> = Vec::new();
        let mut names: HashSet<String> = HashSet::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(members);
        }
        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return Err(format!(
                    "expected a member name at byte {} (a quoted string after '{{' or \
                     ',')",
                    self.pos
                ));
            }
            self.pos += 1;
            let name = self.read_string()?;
            self.skip_whitespace();
            if self.advance()? != b':' {
                return Err(format!(
                    "expected ':' after the member name at byte {}",
                    self.pos - 1
                ));
            }
            self.skip_whitespace();
            let value = self.read_value(depth + 1)?;
            #[cfg(test)]
            JSON_MEMBERSHIP_PROBES.with(|count| count.set(count.get() + 1));
            if !names.insert(name.clone()) {
                return Err(format!(
                    "the object declares the member '{name}' twice (duplicate members \
                     are a malformation)"
                ));
            }
            #[cfg(test)]
            JSON_MEMBERSHIP_CAPACITY.with(|capacity| capacity.set(names.capacity() as u64));
            members.push((name, value));
            self.skip_whitespace();
            match self.advance()? {
                b',' => {}
                b'}' => return Ok(members),
                byte => {
                    return Err(format!(
                        "expected ',' or '}}' after a member at byte {:#04x}",
                        byte
                    ));
                }
            }
        }
    }

    /// Reads an array — `[` already consumed. A trailing comma
    /// refuses.
    fn read_array(&mut self, depth: u32) -> Result<Vec<Json>, String> {
        let mut items: Vec<Json> = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(items);
        }
        loop {
            self.skip_whitespace();
            items.push(self.read_value(depth + 1)?);
            self.skip_whitespace();
            match self.advance()? {
                b',' => {}
                b']' => return Ok(items),
                byte => {
                    return Err(format!(
                        "expected ',' or ']' after an array item at byte {:#04x}",
                        byte
                    ));
                }
            }
        }
    }

    /// Reads a string — the opening `"` already consumed. Escapes are
    /// decoded (`\uXXXX` with surrogate pairing); unescaped control
    /// bytes refuse; the collected bytes UTF-8-validate.
    fn read_string(&mut self) -> Result<String, String> {
        let mut out: Vec<u8> = Vec::new();
        loop {
            match self.advance()? {
                b'"' => {
                    return String::from_utf8(out).map_err(|_| {
                        "a JSON string carries invalid UTF-8 after escape decoding".to_owned()
                    });
                }
                b'\\' => match self.advance()? {
                    b'"' => out.push(b'"'),
                    b'\\' => out.push(b'\\'),
                    b'/' => out.push(b'/'),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0C),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'u' => {
                        let first = self.read_hex4()?;
                        let code = if (0xD800..0xDC00).contains(&first) {
                            // A high surrogate must pair with a low one.
                            if self.advance()? != b'\\' || self.advance()? != b'u' {
                                return Err(
                                    "a lone high surrogate in a \\u escape must pair with \
                                     a low surrogate"
                                        .to_owned(),
                                );
                            }
                            let second = self.read_hex4()?;
                            if !(0xDC00..0xE000).contains(&second) {
                                return Err(format!(
                                    "the surrogate pair's second half {second:#06x} is \
                                     not a low surrogate"
                                ));
                            }
                            0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                        } else if (0xDC00..0xE000).contains(&first) {
                            return Err(format!(
                                "the lone low surrogate {first:#06x} in a \\u escape has \
                                 no high half"
                            ));
                        } else {
                            first
                        };
                        let decoded = char::from_u32(code).ok_or_else(|| {
                            format!("the code point {code:#06x} is not a Unicode scalar")
                        })?;
                        let mut buffer = [0u8; 4];
                        out.extend_from_slice(decoded.encode_utf8(&mut buffer).as_bytes());
                    }
                    byte => {
                        return Err(format!(
                            "the escape '\\{}' at byte {} is not a JSON escape",
                            byte as char, self.pos
                        ));
                    }
                },
                byte if byte < 0x20 => {
                    return Err(format!(
                        "the control byte {byte:#04x} inside a JSON string must be escaped"
                    ));
                }
                byte => out.push(byte),
            }
        }
    }

    /// Reads exactly four hex digits (a `\u` escape's payload).
    fn read_hex4(&mut self) -> Result<u32, String> {
        let mut value = 0u32;
        for _ in 0..4 {
            let digit = self.advance()?;
            let nibble = match digit {
                b'0'..=b'9' => u32::from(digit - b'0'),
                b'a'..=b'f' => u32::from(digit - b'a') + 10,
                b'A'..=b'F' => u32::from(digit - b'A') + 10,
                _ => {
                    return Err(format!(
                        "the byte {digit:#04x} at offset {} is not a hex digit (a \\u \
                         escape carries exactly four)",
                        self.pos - 1
                    ));
                }
            };
            value = value * 16 + nibble;
        }
        Ok(value)
    }

    /// Reads one JSON number. Integer forms (no fraction, no
    /// exponent) parse as [`Json::Int`] through checked i64
    /// arithmetic; every other form parses through the exact domain
    /// (≤ [`JSON_MAX_DIGITS`] collected digits, folded exponent
    /// within ±[`JSON_MAX_EXPONENT`], ONE multiply off the
    /// [`POW10`] table) into [`Json::Float`]. Leading zeros refuse
    /// (RFC 8259); so do a bare sign, a fraction without digits, an
    /// exponent without digits, and every out-of-domain form.
    fn read_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        let negative = if self.peek() == Some(b'-') {
            self.pos += 1;
            true
        } else {
            false
        };
        let mut mantissa: u64 = 0;
        let mut digits: u32 = 0;
        let mut frac_digits: i32 = 0;
        let mut decimal = false;
        // The integer part: 0 alone, or a nonzero-leading run.
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                digits += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(self.number_message(start, "carries a leading zero"));
                }
            }
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    let digit = u32::from(self.advance()? - b'0');
                    (mantissa, digits) = self.accumulate(mantissa, digits, digit, start)?;
                }
            }
            _ => return Err(self.number_message(start, "must carry a digit after the sign")),
        }
        // The optional fraction.
        if self.peek() == Some(b'.') {
            self.pos += 1;
            decimal = true;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.number_message(start, "has a fraction without digits"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                let digit = u32::from(self.advance()? - b'0');
                (mantissa, digits) = self.accumulate(mantissa, digits, digit, start)?;
                frac_digits += 1;
            }
        }
        // The optional exponent.
        let mut exponent: i32 = 0;
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            decimal = true;
            let exp_negative = if matches!(self.peek(), Some(b'+' | b'-')) {
                self.advance()? == b'-'
            } else {
                false
            };
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.number_message(start, "has an exponent without digits"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                let digit = i32::from(self.advance()? - b'0');
                exponent = exponent
                    .checked_mul(10)
                    .and_then(|scaled| scaled.checked_add(digit))
                    .ok_or_else(|| self.number_message(start, "carries an unbounded exponent"))?;
                if exponent > JSON_MAX_EXPONENT * 2 {
                    return Err(self.number_message(start, "carries an unbounded exponent"));
                }
            }
            if exp_negative {
                exponent = -exponent;
            }
        }
        if !decimal {
            // The integer form: exact i64.
            let value = if negative && mantissa == i64::MAX as u64 + 1 {
                i64::MIN
            } else {
                i64::try_from(mantissa)
                    .map_err(|_| self.number_message(start, "is outside the i64 domain"))?
            };
            return Ok(Json::Int(if negative { -value } else { value }));
        }
        // The decimal form: the exact-domain table multiply.
        let folded = exponent
            .checked_sub(frac_digits)
            .ok_or_else(|| self.number_message(start, "carries an unbounded exponent"))?;
        if folded.abs() > JSON_MAX_EXPONENT {
            return Err(format!(
                "the number '{}' needs the power 10^{folded} — outside the M5 subset's \
                 exact-parse domain",
                self.scanned(start)
            ));
        }
        let mut value = (mantissa as f64) * POW10[(folded + JSON_MAX_EXPONENT) as usize];
        if negative {
            value = -value;
        }
        Ok(Json::Float(value))
    }

    /// One digit into the mantissa, refusing the digit cap and any
    /// u64 overflow (both are the exact-domain boundary).
    fn accumulate(
        &self,
        mantissa: u64,
        digits: u32,
        digit: u32,
        start: usize,
    ) -> Result<(u64, u32), String> {
        if digits >= JSON_MAX_DIGITS {
            return Err(
                self.number_message(start, "carries more than the exact-parse digit budget")
            );
        }
        let scaled = mantissa
            .checked_mul(10)
            .and_then(|scaled| scaled.checked_add(u64::from(digit)))
            .ok_or_else(|| {
                self.number_message(start, "carries more than the exact-parse digit budget")
            })?;
        Ok((scaled, digits + 1))
    }

    /// Formats `the number '<text>' <tail> — outside the M5 subset's
    /// exact-parse domain` over the scanned text.
    fn number_message(&self, start: usize, tail: &str) -> String {
        format!(
            "the number '{}' {tail} — outside the M5 subset's exact-parse domain",
            self.scanned(start)
        )
    }

    /// The number's scanned text (sign through the last digit read).
    fn scanned(&self, start: usize) -> String {
        String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned()
    }
}

// ═══════════════════ the JSON member helpers ═══════════════════
// (the subset walk's typed lookups — every shape mismatch refuses
// as an [`ImportRefusal::Subset`]: the JSON itself parsed, but the
// glTF member does not carry the shape the subset reads)

/// Looks one member up by name (duplicates refused at parse, so at
/// most one hit).
fn member<'j>(object: &'j [(String, Json)], name: &str) -> Option<&'j Json> {
    object
        .iter()
        .find(|(taken, _)| taken == name)
        .map(|(_, value)| value)
}

/// An object-typed member, refusing any other shape.
fn expect_object<'j>(value: &'j Json, path: &str) -> Result<&'j [(String, Json)], ImportRefusal> {
    match value {
        Json::Object(members) => Ok(members),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a JSON object"
        ))),
    }
}

/// An array-typed member, refusing any other shape.
fn expect_array<'j>(value: &'j Json, path: &str) -> Result<&'j [Json], ImportRefusal> {
    match value {
        Json::Array(items) => Ok(items),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a JSON array"
        ))),
    }
}

/// A string-typed member, refusing any other shape.
fn expect_str<'j>(value: &'j Json, path: &str) -> Result<&'j str, ImportRefusal> {
    match value {
        Json::Str(text) => Ok(text),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a JSON string"
        ))),
    }
}

/// An integer-form number in the subset's usize domain (counts,
/// offsets, indices — all non-negative and pointer-scale), refusing
/// decimals, exponent forms, and negatives.
fn expect_index(value: &Json, path: &str) -> Result<usize, ImportRefusal> {
    match value {
        Json::Int(int) if *int >= 0 => usize::try_from(*int).map_err(|_| {
            ImportRefusal::Subset(format!(
                "the member '{path}' carries the integer {int} — outside the subset's \
                 index domain"
            ))
        }),
        Json::Int(_) => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a non-negative integer"
        ))),
        Json::Float(_) => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be an integer (a decimal or exponent form is \
             outside the subset's integer domain)"
        ))),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be an integer"
        ))),
    }
}

/// A number-typed member as f64 — an integer form converts exactly
/// within ±2^53 (the f64 integer domain), a decimal form passes
/// through (the exact-parse domain already bounded it at parse).
fn expect_f64(value: &Json, path: &str) -> Result<f64, ImportRefusal> {
    match value {
        Json::Float(float) => Ok(*float),
        Json::Int(int) if int.unsigned_abs() <= 1u64 << 53 => Ok(*int as f64),
        Json::Int(int) => Err(ImportRefusal::Subset(format!(
            "the member '{path}' carries the integer {int} — outside the exact f64 \
             domain (|value| ≤ 2^53)"
        ))),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a number"
        ))),
    }
}

/// A bool-typed member, refusing any other shape.
fn expect_bool(value: &Json, path: &str) -> Result<bool, ImportRefusal> {
    match value {
        Json::Bool(flag) => Ok(*flag),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a JSON boolean"
        ))),
    }
}

/// Refuses every member outside `admitted` — the subset's
/// unknown-member discipline: a member the importer does not read is
/// a member that could change the meaning of what it does read, so
/// it names itself and refuses (fail-closed, never a silent skip).
/// `noun` names the object kind ("the root member", "the primitive
/// member", …).
fn refuse_unknown_members(
    object: &[(String, Json)],
    admitted: &[&str],
    noun: &str,
) -> Result<(), ImportRefusal> {
    for (name, _) in object {
        if !admitted.contains(&name.as_str()) {
            return Err(ImportRefusal::Subset(format!(
                "{noun} '{name}' is outside the M5 subset"
            )));
        }
    }
    Ok(())
}

// ═══════════════════ the subset walk ═══════════════════

/// The glTF componentType markers the subset reads.
const COMPONENT_FLOAT: u32 = 5126;
const COMPONENT_UNSIGNED_SHORT: u32 = 5123;
const COMPONENT_UNSIGNED_INT: u32 = 5125;

/// The glTF bufferView targets, matched to the view's use.
const TARGET_ARRAY_BUFFER: u32 = 34962;
const TARGET_ELEMENT_ARRAY_BUFFER: u32 = 34963;

/// One bufferView as the subset reads it — the validated facts the
/// accessor reads consume (the messages name the table indices at
/// the error sites, from the walk's own locals).
struct ViewSpec {
    byte_offset: usize,
    byte_length: usize,
    target: Option<u32>,
}

/// One accessor as the subset reads it, with the role that pinned
/// its expectations (POSITION, NORMAL, TEXCOORD_0, indices).
struct AccessorSpec {
    component: u32,
    count: usize,
    /// The accessor's element size in bytes — the validated shape's
    /// row width (the slice arithmetic's unit, carried so the decode
    /// never re-derives it).
    element: usize,
    /// The accessor's data start inside the whole buffer — the
    /// decode's base offset (the slice bounds were validated at
    /// read).
    data_at: usize,
}

/// The one material's PBR scalar factors, defaulted per the glTF
/// spec when absent.
struct Factors {
    base_color: [f64; 4],
    metallic: f64,
    roughness: f64,
}

/// The parsed buffer, wherever it rode in (the GLB BIN chunk — a
/// slice of the input — or the JSON text form's decoded data URI).
enum BufferSource<'a> {
    Chunk(&'a [u8]),
    Decoded(Vec<u8>),
}

impl BufferSource<'_> {
    /// The buffer's bytes.
    fn bytes(&self) -> &[u8] {
        match self {
            BufferSource::Chunk(bytes) => bytes,
            BufferSource::Decoded(bytes) => bytes,
        }
    }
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

    // ---- the one material's scalar factors ----
    let factors = read_factors(root, material_member)?;

    // ---- the one buffer (the GLB BIN chunk, or the JSON text
    // form's embedded base64 data URI — the recorded choice) ----
    let buffers = member(root, "buffers").ok_or_else(|| {
        ImportRefusal::Subset(
            "the document has no 'buffers' member — the M5 subset \
             reads exactly one buffer"
                .into(),
        )
    })?;
    let buffers = expect_array(buffers, "buffers")?;
    if buffers.len() != 1 {
        return Err(ImportRefusal::Subset(format!(
            "the file declares {} buffers — the M5 subset reads exactly one",
            buffers.len()
        )));
    }
    let buffer = expect_object(&buffers[0], "buffers[0]")?;
    refuse_unknown_members(buffer, &["name", "byteLength", "uri"], "the buffer member")?;
    let byte_length = expect_index(
        member(buffer, "byteLength")
            .ok_or_else(|| ImportRefusal::Subset("the buffer has no 'byteLength' member".into()))?,
        "buffers[0].byteLength",
    )?;
    let source = resolve_buffer(&container, buffer, byte_length)?;
    let data = source.bytes();

    // ---- the bufferViews ----
    let views_table = member(root, "bufferViews").ok_or_else(|| {
        ImportRefusal::Subset(
            "the document has no 'bufferViews' member — the one primitive's accessors \
             read their bytes through views"
                .into(),
        )
    })?;
    let views_table = expect_array(views_table, "bufferViews")?;
    if views_table.is_empty() {
        return Err(ImportRefusal::Subset(
            "the bufferViews table is empty — the one primitive's accessors need \
             views"
                .into(),
        ));
    }
    let mut views: Vec<ViewSpec> = Vec::with_capacity(views_table.len());
    for (index, view) in views_table.iter().enumerate() {
        let view = expect_object(view, &format!("bufferViews[{index}]"))?;
        refuse_unknown_members(
            view,
            &[
                "name",
                "buffer",
                "byteOffset",
                "byteLength",
                "byteStride",
                "target",
            ],
            "the bufferView member",
        )?;
        let named = member(view, "buffer")
            .ok_or_else(|| ImportRefusal::Subset("a bufferView has no 'buffer' member".into()))?;
        let named = expect_index(named, "buffer")?;
        if named != 0 {
            return Err(ImportRefusal::Subset(format!(
                "bufferView {index} names buffer {named} — the M5 subset reads exactly \
                 one buffer (index 0)"
            )));
        }
        let byte_offset = match member(view, "byteOffset") {
            Some(value) => {
                let offset = expect_index(value, "byteOffset")?;
                if offset % 4 != 0 {
                    return Err(ImportRefusal::Subset(format!(
                        "bufferView {index} declares byteOffset {offset} — not a \
                         multiple of 4 (the glTF container contract)"
                    )));
                }
                offset
            }
            None => 0,
        };
        if let Some(stride) = member(view, "byteStride") {
            let stride = expect_index(stride, "byteStride")?;
            return Err(ImportRefusal::Subset(format!(
                "bufferView {index} declares byteStride {stride} — interleaved buffers \
                 are outside the M5 subset (tightly packed views only)"
            )));
        }
        let byte_length = expect_index(
            member(view, "byteLength").ok_or_else(|| {
                ImportRefusal::Subset("a bufferView has no 'byteLength' member".into())
            })?,
            "byteLength",
        )?;
        // The checked end is reused in the refusal's message — an
        // overflow refuses here rather than recomputing the sum
        // unchecked to print it.
        let view_end = byte_offset.checked_add(byte_length).ok_or_else(|| {
            ImportRefusal::Subset(format!(
                "bufferView {index}'s bytes (offset {byte_offset} + length \
                 {byte_length}) overflows the address domain"
            ))
        })?;
        if view_end > data.len() {
            return Err(ImportRefusal::Subset(format!(
                "bufferView {index}'s bytes ([{byte_offset}, {view_end}) run past the \
                 buffer's {} bytes",
                data.len()
            )));
        }
        let target = match member(view, "target") {
            Some(value) => Some(expect_index(value, "target")? as u32),
            None => None,
        };
        views.push(ViewSpec {
            byte_offset,
            byte_length,
            target,
        });
    }

    // ---- the accessors (the three attributes, plus the optional
    // index stream), each validated against its role ----
    let accessors_table = member(root, "accessors").ok_or_else(|| {
        ImportRefusal::Subset(
            "the document has no 'accessors' member — the one primitive's attributes \
             name accessors"
                .into(),
        )
    })?;
    let accessors_table = expect_array(accessors_table, "accessors")?;
    if accessors_table.is_empty() {
        return Err(ImportRefusal::Subset(
            "the accessors table is empty — the one primitive's attributes name \
             accessors"
                .into(),
        ));
    }
    let mut used_accessors = vec![false; accessors_table.len()];
    let mut used_views = vec![false; views.len()];
    let position = read_accessor(
        accessors_table,
        &views,
        &mut used_accessors,
        &mut used_views,
        "POSITION",
        position_index,
        data,
    )?;
    let normal = read_accessor(
        accessors_table,
        &views,
        &mut used_accessors,
        &mut used_views,
        "NORMAL",
        normal_index,
        data,
    )?;
    let uv = read_accessor(
        accessors_table,
        &views,
        &mut used_accessors,
        &mut used_views,
        "TEXCOORD_0",
        uv_index,
        data,
    )?;
    if normal.count != position.count {
        return Err(ImportRefusal::Subset(format!(
            "the primitive's NORMAL accessor carries {} elements but POSITION carries \
             {} — one vertex table (the counts must agree)",
            normal.count, position.count
        )));
    }
    if uv.count != position.count {
        return Err(ImportRefusal::Subset(format!(
            "the primitive's TEXCOORD_0 accessor carries {} elements but POSITION \
             carries {} — one vertex table (the counts must agree)",
            uv.count, position.count
        )));
    }
    let indices = match indices_member {
        Some(value) => {
            let index = expect_index(value, "indices")?;
            Some(read_accessor(
                accessors_table,
                &views,
                &mut used_accessors,
                &mut used_views,
                "indices",
                index,
                data,
            )?)
        }
        None => None,
    };
    // Every accessor and every view in the file must be one the
    // primitive reads — unreferenced entries are content the subset
    // cannot vouch for.
    for (index, used) in used_accessors.iter().enumerate() {
        if !used {
            return Err(ImportRefusal::Subset(format!(
                "accessor {index} is referenced by no attribute of the one primitive — \
                 the M5 subset admits only the accessors the primitive reads"
            )));
        }
    }
    for (index, used) in used_views.iter().enumerate() {
        if !used {
            return Err(ImportRefusal::Subset(format!(
                "bufferView {index} is referenced by no accessor of the one primitive — \
                 the M5 subset admits only the views the primitive reads"
            )));
        }
    }

    // ---- the decode: the vertex table as LitVertex tuples, the
    // index stream in its own width ----
    let count = position.count;
    let mut vertices: Vec<LitVertex> = Vec::with_capacity(count);
    for step in 0..count {
        let at = position.data_at + step * position.element;
        let pos = [
            read_f32(data, at),
            read_f32(data, at + 4),
            read_f32(data, at + 8),
        ];
        let at = normal.data_at + step * normal.element;
        let normal = [
            read_f32(data, at),
            read_f32(data, at + 4),
            read_f32(data, at + 8),
        ];
        let at = uv.data_at + step * uv.element;
        let uv = [read_f32(data, at), read_f32(data, at + 4)];
        vertices.push(LitVertex { pos, normal, uv });
    }
    let stream = match &indices {
        None => {
            // The nonindexed form: TRIANGLES mode over a flat vertex
            // list — the count must assemble whole triangles.
            if count % 3 != 0 {
                return Err(ImportRefusal::Subset(format!(
                    "the primitive's vertex count {count} is not a multiple of 3 — \
                     TRIANGLES mode assembles whole triangles (the nonindexed form is \
                     a flat triangle list)"
                )));
            }
            None
        }
        Some(indices) => {
            if indices.count % 3 != 0 {
                return Err(ImportRefusal::Subset(format!(
                    "the primitive's index count {} is not a multiple of 3 — TRIANGLES \
                     mode assembles whole triangles",
                    indices.count
                )));
            }
            let width = indices.element;
            let mut wide: Vec<u32> = Vec::with_capacity(indices.count);
            for step in 0..indices.count {
                let at = indices.data_at + step * width;
                let index = match indices.component {
                    COMPONENT_UNSIGNED_SHORT => {
                        u32::from(u16::from_le_bytes([data[at], data[at + 1]]))
                    }
                    _ => u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]),
                };
                if index as usize >= count {
                    return Err(ImportRefusal::Subset(format!(
                        "the index stream references vertex {index} at position {step} \
                         but the mesh carries {count} vertices"
                    )));
                }
                wide.push(index);
            }
            Some(if indices.component == COMPONENT_UNSIGNED_SHORT {
                IndexStream::U16(wide.into_iter().map(|index| index as u16).collect())
            } else {
                IndexStream::U32(wide)
            })
        }
    };

    // ---- the mapping into the admitted shapes ----
    let (material, albedo) = map_material(&factors);
    let bounds = mesh_bounds(&vertices);
    let vertex_count = u32::try_from(vertices.len())
        .map_err(|_| ImportRefusal::Admission("the mesh exceeds the u32 vertex domain".into()))?;
    // The one material's draw tables: a single span covering the
    // whole buffer (the vertex shadow) and the whole stream (the
    // live draws) — one entry per material, the M5 count.
    let vertex_spans: Vec<Range<u32>> = std::iter::once(0..vertex_count).collect();
    let (draws, indexed) = match &stream {
        None => (vertex_spans, None),
        Some(stream) => (
            vertex_spans,
            Some(IndexedGeometry {
                stream: stream.clone(),
                draws: std::iter::once(0..stream.len()).collect(),
                primitive_bounds: vec![Some(bounds)],
                groups: Vec::new(),
            }),
        ),
    };
    Ok(SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed,
        materials: vec![material],
        textures: vec![albedo],
        bounds,
        ground: None,
    })
}

/// Resolves the one buffer's bytes from the container form — the
/// GLB BIN chunk (first `byte_length` bytes, zero padding beyond)
/// or the JSON text form's base64 data URI (the two MIME forms the
/// glTF 2.0 spec names for buffers). External URIs refuse: the
/// importer does no I/O beyond the input bytes.
fn resolve_buffer<'a>(
    container: &Container<'a>,
    buffer: &[(String, Json)],
    byte_length: usize,
) -> Result<BufferSource<'a>, ImportRefusal> {
    match container {
        Container::Glb { bin, .. } => {
            if member(buffer, "uri").is_some() {
                return Err(ImportRefusal::Subset(
                    "a GLB buffer must not declare a uri — the BIN chunk is the \
                     buffer"
                        .into(),
                ));
            }
            let chunk = bin.ok_or_else(|| {
                ImportRefusal::Subset(format!(
                    "the buffer needs {byte_length} bytes but the GLB container \
                     carries no BIN chunk"
                ))
            })?;
            if byte_length > chunk.len() {
                return Err(ImportRefusal::Subset(format!(
                    "the buffer declares {byte_length} bytes but the BIN chunk \
                     carries {}",
                    chunk.len()
                )));
            }
            if chunk[byte_length..].iter().any(|byte| *byte != 0) {
                return Err(ImportRefusal::Container(
                    "the GLB container's BIN chunk padding carries non-zero bytes \
                     (the spec's zero padding past the buffer's byteLength)"
                        .into(),
                ));
            }
            Ok(BufferSource::Chunk(&chunk[..byte_length]))
        }
        Container::Text(_) => {
            let uri = member(buffer, "uri").ok_or_else(|| {
                ImportRefusal::Subset(
                    "the JSON text form's buffer has no uri — the data must ride a \
                     base64 data URI"
                        .into(),
                )
            })?;
            let uri = expect_str(uri, "uri")?;
            let (mime, payload) = uri
                .strip_prefix("data:")
                .and_then(|rest| rest.split_once(";base64,"))
                .ok_or_else(|| {
                    ImportRefusal::Subset(format!(
                        "the buffer's uri '{uri}' is outside the M5 subset — only \
                         base64 data URIs carry the buffer in the JSON text form (no \
                         I/O beyond the input bytes)"
                    ))
                })?;
            if mime != "application/octet-stream" && mime != "application/gltf-buffer" {
                return Err(ImportRefusal::Subset(format!(
                    "the buffer's data URI declares the MIME '{mime}' — the M5 subset \
                     reads 'application/octet-stream' or 'application/gltf-buffer'"
                )));
            }
            let decoded = decode_base64(payload).map_err(|detail| {
                ImportRefusal::Subset(format!(
                    "the buffer's base64 payload is malformed ({detail})"
                ))
            })?;
            if decoded.len() != byte_length {
                return Err(ImportRefusal::Subset(format!(
                    "the decoded data URI carries {} bytes but the buffer declares \
                     {byte_length}",
                    decoded.len()
                )));
            }
            Ok(BufferSource::Decoded(decoded))
        }
    }
}

/// Reads one accessor against its role, marking the accessor and
/// its view used and returning the spec with its data offset
/// resolved into the buffer. Every shape the role cannot read
/// refuses with the boundary named (componentType, type, count,
/// normalized, sparse, alignment, the slice bounds).
fn read_accessor(
    table: &[Json],
    views: &[ViewSpec],
    used_accessors: &mut [bool],
    used_views: &mut [bool],
    role: &'static str,
    index: usize,
    data: &[u8],
) -> Result<AccessorSpec, ImportRefusal> {
    let entry = table.get(index).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "the primitive's {role} names accessor {index} but the table carries {}",
            table.len()
        ))
    })?;
    let entry = expect_object(entry, &format!("accessors[{index}]"))?;
    refuse_unknown_members(
        entry,
        &[
            "name",
            "bufferView",
            "byteOffset",
            "componentType",
            "count",
            "type",
            "min",
            "max",
            "normalized",
            "sparse",
        ],
        "the accessor member",
    )?;
    if let Some(normalized) = member(entry, "normalized")
        && expect_bool(normalized, "normalized")?
    {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) declares normalized integer \
             data — the M5 subset reads FLOAT attributes only"
        )));
    }
    if member(entry, "sparse").is_some() {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) declares sparse storage — the \
             M5 subset reads dense accessors only"
        )));
    }
    // min/max: admitted POSITION metadata, validated as well-formed
    // and IGNORED — the bounds come from the importer's own walk.
    for name in ["min", "max"] {
        if let Some(bounds) = member(entry, name) {
            let bounds = expect_array(bounds, name)?;
            let expected = if role == "TEXCOORD_0" { 2 } else { 3 };
            if bounds.len() != expected {
                return Err(ImportRefusal::Subset(format!(
                    "accessor {index}'s {name} carries {} components — the {role} \
                     form carries {expected}",
                    bounds.len()
                )));
            }
            for value in bounds {
                expect_f64(value, name)?;
            }
        }
    }
    let view_index = expect_index(
        member(entry, "bufferView").ok_or_else(|| {
            ImportRefusal::Subset(format!(
                "accessor {index} (the primitive's {role}) has no bufferView — the M5 \
                 subset reads accessors backed by a view"
            ))
        })?,
        "bufferView",
    )?;
    let view = views.get(view_index).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) names bufferView {view_index} \
             but the table carries {}",
            views.len()
        ))
    })?;
    let component = expect_index(
        member(entry, "componentType").ok_or_else(|| {
            ImportRefusal::Subset(format!(
                "accessor {index} (the primitive's {role}) has no componentType"
            ))
        })?,
        "componentType",
    )? as u32;
    let (admitted, expected_type, element) = match role {
        "POSITION" | "NORMAL" => (component == COMPONENT_FLOAT, "VEC3", 12),
        "TEXCOORD_0" => (component == COMPONENT_FLOAT, "VEC2", 8),
        _ => (
            component == COMPONENT_UNSIGNED_SHORT || component == COMPONENT_UNSIGNED_INT,
            "SCALAR",
            if component == COMPONENT_UNSIGNED_SHORT {
                2
            } else {
                4
            },
        ),
    };
    if !admitted {
        let readable = if role == "indices" {
            "UNSIGNED_SHORT (5123) or UNSIGNED_INT (5125)"
        } else {
            "FLOAT (5126)"
        };
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) declares componentType \
             {component} — the M5 subset reads {readable}"
        )));
    }
    let declared_type = expect_str(
        member(entry, "type").ok_or_else(|| {
            ImportRefusal::Subset(format!(
                "accessor {index} (the primitive's {role}) has no type"
            ))
        })?,
        "type",
    )?;
    if declared_type != expected_type {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) declares type '{declared_type}' \
             — the M5 subset reads '{expected_type}'"
        )));
    }
    let count = expect_index(
        member(entry, "count").ok_or_else(|| {
            ImportRefusal::Subset(format!(
                "accessor {index} (the primitive's {role}) has no count"
            ))
        })?,
        "count",
    )?;
    if count == 0 {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) declares count 0 — an empty \
             accessor is outside the M5 subset (the mesh would be empty)"
        )));
    }
    let byte_offset = match member(entry, "byteOffset") {
        Some(value) => {
            let offset = expect_index(value, "byteOffset")?;
            if offset % element != 0 {
                return Err(ImportRefusal::Subset(format!(
                    "accessor {index} (the primitive's {role}) declares byteOffset \
                     {offset} — not a multiple of its {element}-byte element"
                )));
            }
            offset
        }
        None => 0,
    };
    // The view's target, when declared, must match its use.
    if let Some(target) = view.target {
        let expected = if role == "indices" {
            TARGET_ELEMENT_ARRAY_BUFFER
        } else {
            TARGET_ARRAY_BUFFER
        };
        if target != expected {
            return Err(ImportRefusal::Subset(format!(
                "bufferView {view_index} declares target {target} but the {role} \
                 accessor reads it — the M5 subset matches the glTF target to the \
                 use ({expected})"
            )));
        }
    }
    // The slice: the accessor's rows must sit inside the buffer.
    // Every magnitude feeding a bound here is user-declared, so every
    // combination is checked before a bound consumes it: an
    // unchecked count × element wraps in release (at 2^62 × 12 it
    // wraps to 0, slipping past both bounds checks into the decode's
    // capacity overflow) and panics in debug.
    let data_at = view.byte_offset.checked_add(byte_offset).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "accessor {index}'s data offset (bufferView offset {} + byteOffset \
             {byte_offset}) overflows the address domain",
            view.byte_offset
        ))
    })?;
    let span = count.checked_mul(element).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "accessor {index}'s data ({count} × {element} bytes) overflows the \
             address domain"
        ))
    })?;
    let end = data_at.checked_add(span).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "accessor {index}'s data ({count} × {element} bytes at offset {data_at}) \
             overflows the address domain"
        ))
    })?;
    if end > data.len() {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index}'s data ({count} × {element} bytes at offset {data_at}) \
             runs past the buffer's {} bytes",
            data.len()
        )));
    }
    // The view must carry the accessor's rows (a view shorter than
    // its accessor's read is a malformed pairing). The read's own
    // extent is checked too — the plain sum is provably bounded on
    // this target (byteOffset is i64-domain, span is buffer-bounded
    // by the end check above), but the never-panic contract is
    // enforced locally, not coupled to that proof.
    let read_end = byte_offset.checked_add(span).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "accessor {index}'s read (byteOffset {byte_offset} + {span} bytes) \
             overflows the address domain"
        ))
    })?;
    if read_end > view.byte_length {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} reads {span} bytes past its byteOffset {byte_offset} but \
             bufferView {view_index} carries only {}",
            view.byte_length
        )));
    }
    used_accessors[index] = true;
    used_views[view_index] = true;
    Ok(AccessorSpec {
        component,
        count,
        element,
        data_at,
    })
}

/// Reads one little-endian f32 out of the buffer (a pure byte
/// unpacking — no arithmetic, the bits pass through untouched).
fn read_f32(data: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

/// Decodes a standard base64 payload (the RFC 4648 alphabet, `=`
/// padding, no whitespace) — the JSON text form's embedded buffer.
/// Every malformed shape refuses with the detail named.
fn decode_base64(text: &str) -> Result<Vec<u8>, String> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err(format!("the length {} is not a multiple of 4", bytes.len()));
    }
    let groups = bytes.len() / 4;
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for group in 0..groups {
        let at = group * 4;
        let mut sextets = [0u32; 4];
        let mut pad = 0usize;
        for slot in 0..4 {
            let byte = bytes[at + slot];
            if byte == b'=' {
                // Padding: the FINAL group's tail only, never
                // followed by data, never emptying the group.
                if group != groups - 1 {
                    return Err(format!(
                        "the padding at position {} is not in the final group",
                        at + slot
                    ));
                }
                if slot < 2 {
                    return Err(format!(
                        "the padding at position {at_pos} is misplaced (base64 pads \
                         the group's tail)",
                        at_pos = at + slot
                    ));
                }
                pad += 1;
                continue;
            }
            if pad > 0 {
                return Err("payload continues after the padding".to_owned());
            }
            sextets[slot] = match byte {
                b'A'..=b'Z' => u32::from(byte - b'A'),
                b'a'..=b'z' => u32::from(byte - b'a') + 26,
                b'0'..=b'9' => u32::from(byte - b'0') + 52,
                b'+' => 62,
                b'/' => 63,
                _ => {
                    return Err(format!(
                        "the character '{}' at position {at_pos} is not in the base64 \
                         alphabet",
                        byte as char,
                        at_pos = at + slot
                    ));
                }
            };
        }
        if pad > 2 {
            return Err(format!(
                "the final group pads {pad} characters (two at most)"
            ));
        }
        let packed = (sextets[0] << 18) | (sextets[1] << 12) | (sextets[2] << 6) | sextets[3];
        out.push((packed >> 16) as u8);
        if pad < 2 {
            out.push((packed >> 8) as u8);
        }
        if pad < 1 {
            out.push(packed as u8);
        }
    }
    Ok(out)
}

// ═══════════════════ the mapping ═══════════════════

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
fn map_material(factors: &Factors) -> (Material, TextureAsset) {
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
        },
    )
}

/// The whole mesh's world AABB — the importer's OWN fixed-order walk
/// over the position data (never the file's advisory min/max, which
/// a file could get wrong; determinism owns the bounds). Pure.
fn mesh_bounds(vertices: &[LitVertex]) -> SceneBounds {
    let mut min = vertices[0].pos;
    let mut max = vertices[0].pos;
    for vertex in &vertices[1..] {
        for axis in 0..3 {
            min[axis] = min[axis].min(vertex.pos[axis]);
            max[axis] = max[axis].max(vertex.pos[axis]);
        }
    }
    SceneBounds { min, max }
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

/// Reads the one material's PBR scalar factors (the module doc's
/// mapping section). `material_member` is the primitive's material
/// index (absent, or 0 — exactly one material); `root` carries the
/// materials table.
fn read_factors(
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

// ═══════════════════ the battery ═══════════════════
// (hermetic: every input is hand-constructed from literal parts —
// the quad/triangle payloads from exact f32 bit patterns, the JSON
// documents as committed text, the refusal variants as one targeted
// edit over the committed text; no files, no network, no paths, no
// randomness. The expected values are hand-computed — the mapping
// literals pinned from the documented operation order, so a flipped
// mapping goes RED)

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
        let sample = include_bytes!("../../../../sample/crate-mesh.glb");
        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "quad-glb",
                glb(QUAD_GLB_JSON, &quad_payload()),
                "4984b03f9c7f3a091eb231e36ebbde21e70a8ac983c121c9a38938ad28c19f83",
            ),
            (
                "quad-text",
                QUAD_GLTF_JSON.as_bytes().to_vec(),
                "4984b03f9c7f3a091eb231e36ebbde21e70a8ac983c121c9a38938ad28c19f83",
            ),
            (
                "triangle-glb",
                glb(TRIANGLE_GLB_JSON, &triangle_payload()),
                "f21316455b05a1d61178773539d44f6f649400961c2a7bf9928a5eeba8ac46d9",
            ),
            (
                "sample",
                sample.to_vec(),
                "27f000025699b8ed7a99adb9d3f3e22001c8e9633b63a33f86e749dc380aab60",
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
}
