//! The portable alpha's sample legs (M4M5 §1e — the m5d lane, the
//! M5 exit-demonstration prep): the determinism witnesses over the
//! ALPHA'S OWN SAMPLE CONTENT, the committed
//! [`sample/crate-mesh.glb`](../../../sample/crate-mesh.glb) — a
//! real file on disk, NOT a synthetic in-test fixture. The owner's
//! clean-machine walkthrough imports THIS file and opens a project
//! authored around it; these witnesses pin what that walkthrough
//! will see, before it runs.
//!
//! ## What is pinned (and what is pending)
//!
//! * **The import contract** (presentation legs): the sample file
//!   imports through the landed subset importer
//!   ([`engine_slice::app::gltf::import`]) to ONE admitted program
//!   whose every field is hand-computed here from the mesh's own
//!   definition — the 24-vertex box (the reference room's crate
//!   local bounds, one quad walk per face), the 36-index u16
//!   stream, the dielectric F0 specular (metallic 0 lerps F0 to
//!   exactly `[0.04; 3]` — the m5a battery's own hand-provable
//!   case), the default-roughness ladder rung, and the quantized
//!   timber albedo. The double-run identity is the house pillar
//!   over the real bytes.
//! * **The identity contract** (headless-clean — no presentation
//!   needed): the file's content hash and the ADMITTED-MESH
//!   IDENTITY the m5c import flow mints for it (the
//!   `postrust/admitted-mesh/1` envelope over the source bytes,
//!   hashed through the persistence store's existing SHA-256 form).
//!   The envelope is re-derived here from its DOCUMENTED wire form
//!   with the public `Encoder`/`hash_object` primitives — an oracle
//!   independent of the hub's private builder (the m5b battery's
//!   hand-built base-form control precedent), so the pinned hex is
//!   the contract: a change to the envelope form or the sample
//!   bytes moves it, loudly.
//! * **The failed-reimport refusal** (presentation leg): the
//!   walkthrough's "repeat with a failed reimport" step corrupts
//!   the mesh file and imports it again — the typed
//!   [`ImportRefusal::Container`] messages are pinned here over the
//!   sample's own bytes (the magic-flipped and truncated forms).
//!
//! The project-level legs LANDED in-crate (the m5e lane, Route A
//! of the m5d stop-and-record, ratified): the sample-project
//! generator and its battery live in
//! [`engine_slice::app::sample`](../src/app/sample.rs) — a
//! test-tier module behind one `app.rs` declaration — because the
//! authoring seam (`ProjectService::register_asset`/`attach_asset`) is
//! `pub(in crate::app)` and Route A keeps it exactly that way (no
//! public API change; Route B stays the owner's call). The
//! generator drives the hub's own durable decision sequence (the
//! import-first order, the envelope, register, attach, the save
//! gesture, the close) and writes the project to a target path;
//! its battery — in the engine-slice lib, presentation-gated with
//! the importer — witnesses the two-run byte-identity over the
//! honest save surfaces, the reopen round-trip, the missing-asset
//! refusal through the generated project, and the location
//! binding; the exact assembly command and the constraints live in
//! `docs/engineering-excellence/ALPHA-PORTABLE.md`'s assembly
//! recipe. This battery keeps the mesh-side legs (the import
//! contract, the double-run identity, the headless-clean identity
//! pins, the failed-reimport refusals); no `Project` is opened
//! here, so the close-before-cleanup discipline has no surface in
//! this binary.

mod common;

use std::fs;
use std::path::PathBuf;

use engine_core::Encoder;
use engine_persist::hash::hash_object;

#[cfg(feature = "presentation")]
use engine_renderer::IndexStream;
#[cfg(feature = "presentation")]
use engine_renderer::textures::TextureRole;
#[cfg(feature = "presentation")]
use engine_slice::app::gltf::{ImportRefusal, import};

/// The sample crate mesh's committed location (compile-time
/// absolute — the engine-renderer batteries' own `CARGO_MANIFEST_DIR`
/// file-reading pattern; the alpha's copy list ships this file beside
/// the exe).
fn sample_mesh() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../sample/crate-mesh.glb")
}

/// The mesh's own definition — the six faces in fixed order (top,
/// bottom, right, left, front, back), each four corners as a quad
/// walk with its outward normal. The box is the reference room's
/// crate local bounds (`[-0.5, 0, -0.5]..[0.5, 1, 0.5]`, bottom-centre
/// pivot), so the imported replacement occupies exactly the volume
/// the built-in crate box rendered — the pick target and the placed
/// mesh agree. Every coordinate is an exact binary fraction, so the
/// bytes (and every pinned derivative below) are stable.
#[cfg(feature = "presentation")]
const FACES: [([[f32; 3]; 4], [f32; 3]); 6] = [
    (
        [
            [-0.5, 1.0, -0.5],
            [0.5, 1.0, -0.5],
            [0.5, 1.0, 0.5],
            [-0.5, 1.0, 0.5],
        ],
        [0.0, 1.0, 0.0],
    ),
    (
        [
            [-0.5, 0.0, -0.5],
            [-0.5, 0.0, 0.5],
            [0.5, 0.0, 0.5],
            [0.5, 0.0, -0.5],
        ],
        [0.0, -1.0, 0.0],
    ),
    (
        [
            [0.5, 0.0, -0.5],
            [0.5, 1.0, -0.5],
            [0.5, 1.0, 0.5],
            [0.5, 0.0, 0.5],
        ],
        [1.0, 0.0, 0.0],
    ),
    (
        [
            [-0.5, 0.0, -0.5],
            [-0.5, 0.0, 0.5],
            [-0.5, 1.0, 0.5],
            [-0.5, 1.0, -0.5],
        ],
        [-1.0, 0.0, 0.0],
    ),
    (
        [
            [-0.5, 0.0, 0.5],
            [0.5, 0.0, 0.5],
            [0.5, 1.0, 0.5],
            [-0.5, 1.0, 0.5],
        ],
        [0.0, 0.0, 1.0],
    ),
    (
        [
            [-0.5, 0.0, -0.5],
            [-0.5, 1.0, -0.5],
            [0.5, 1.0, -0.5],
            [0.5, 0.0, -0.5],
        ],
        [0.0, 0.0, -1.0],
    ),
];

/// The quad-walk UV corner pattern every face carries (the m5a
/// fixtures' own corner order).
#[cfg(feature = "presentation")]
const FACE_UVS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// The sample's committed bytes — read from the tree (the same file
/// the alpha's copy list ships and the walkthrough imports).
fn sample_bytes() -> Vec<u8> {
    let path = sample_mesh();
    fs::read(&path)
        .unwrap_or_else(|error| panic!("read the sample crate mesh {}: {error}", path.display()))
}

/// The sample crate mesh imports through the landed subset importer
/// to ONE admitted program — every field hand-computed from
/// [`FACES`]: the 24-vertex table (position, the face's outward
/// normal, the quad-walk UVs), the one-material draw tables, the u16
/// index stream as two triangles per face, the dielectric F0
/// specular (metallic 0 lerps `0.04 + (base − 0.04) × 0` to exactly
/// the f32-nearest 0.04 per channel), the default-roughness ladder
/// rung (1.0 → 8), the quantized timber albedo
/// (`trunc(c·255 + 0.5)` over 0.6/0.4/0.2/1.0 → 153/102/51/255 — the
/// quantization's half-byte margin absorbs the decimal parse's
/// last-ulp), and the walked bounds equal to the crate's local box.
#[cfg(feature = "presentation")]
#[test]
fn the_sample_crate_mesh_imports_to_the_admitted_program() {
    let program =
        import(&sample_bytes()).expect("the sample crate mesh imports through the M5 subset");

    // The vertex table, face by face — the oracle is the mesh's own
    // definition, independent of the importer's code path.
    let mut expected = Vec::new();
    for (corners, normal) in &FACES {
        for (position, uv) in corners.iter().zip(FACE_UVS) {
            expected.push((*position, *normal, uv));
        }
    }
    let vertices = &program.mesh.vertices;
    assert_eq!(vertices.len(), expected.len(), "six quad faces");
    for (vertex, (position, normal, uv)) in vertices.iter().zip(expected) {
        assert_eq!(vertex.pos, position);
        assert_eq!(vertex.normal, normal);
        assert_eq!(vertex.uv, uv);
    }
    assert_eq!(
        program.mesh.draws,
        vec![0u32..24],
        "the one material's vertex span"
    );

    // The index stream: two triangles over each quad walk, in face
    // order — [0, 1, 2, 0, 2, 3] re-based per face.
    let mut stream = Vec::new();
    for face in 0..6u16 {
        let base = face * 4;
        stream.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let indexed = program.indexed.as_ref().expect("the indexed extension");
    assert!(
        matches!(&indexed.stream, IndexStream::U16(wide) if wide[..] == stream[..]),
        "the glTF index buffer rides verbatim as the u16 stream"
    );
    assert_eq!(
        indexed.draws,
        vec![0u32..36],
        "the one material's index draw table"
    );
    assert!(
        indexed.groups.is_empty(),
        "no spatial groups at M5 (the no-culling default)"
    );

    // The material: fully dielectric (metallic 0) maps F0 to exactly
    // [0.04; 3] — the m5a battery's hand-provable case — and the
    // default roughness (1.0) takes the ladder's 8 rung.
    let material = &program.materials[0];
    assert_eq!(material.texture, 0, "the one material's albedo index");
    assert_eq!(
        material.specular, [0.04; 3],
        "the glTF F0 mapping at metallic 0 (0.04 + (base − 0.04) × 0, narrowed once)"
    );
    assert_eq!(
        material.shininess, 8,
        "the roughness ladder at 1.0 (the final rung)"
    );

    // The synthesized flat albedo: the quantized timber tone.
    let albedo = &program.textures[0];
    assert_eq!(
        albedo.bytes,
        [153, 102, 51, 255],
        "the quantized flat albedo (trunc(c·255 + 0.5))"
    );
    assert_eq!(albedo.extent.width, 1);
    assert_eq!(albedo.extent.height, 1);
    assert_eq!(albedo.extent.bytes_per_texel, 4);
    assert_eq!(albedo.role, TextureRole::ProceduralSceneAlbedo);

    // The walked bounds are the crate's local box — the replacement
    // is dimension-honest (the pick target and the mesh agree).
    assert_eq!(program.bounds.min, [-0.5, 0.0, -0.5]);
    assert_eq!(program.bounds.max, [0.5, 1.0, 0.5]);
    assert!(
        program.ground.is_none(),
        "an imported static declares no wet roles (a dry scene)"
    );
    assert_eq!(
        indexed.primitive_bounds,
        vec![Some(program.bounds)],
        "the one primitive's local bounds are the walked mesh AABB"
    );

    program
        .admit()
        .expect("the sample's imported program admits through the renderer's own contract");
}

/// The double-run identity over the REAL file bytes — the house
/// determinism pillar on the alpha's own content (the walkthrough's
/// two imports of one file place the same mesh twice).
#[cfg(feature = "presentation")]
#[test]
fn the_sample_import_is_deterministic_the_double_run_identity() {
    let bytes = sample_bytes();
    assert_eq!(
        import(&bytes).expect("run one"),
        import(&bytes).expect("run two"),
        "identical input bytes produce identical output"
    );
}

/// The identity contract, HEADLESS-CLEAN (no presentation needed):
/// the committed file's content hash and the ADMITTED-MESH IDENTITY
/// the m5c import flow mints for it — the
/// `postrust/admitted-mesh/1` envelope (the length-prefixed domain
/// tag, then the source bytes under their own length prefix, the
/// DOCUMENTED wire form) hashed through the persistence store's
/// existing SHA-256. Re-derived here with the public primitives as
/// an oracle independent of the hub's private builder, so the pinned
/// hex IS the contract: the sample project the generator authors
/// will record exactly this reference.
#[test]
fn the_sample_file_and_its_admitted_mesh_identity_are_pinned() {
    let source = sample_bytes();
    assert_eq!(
        source.len(),
        2056,
        "the committed container's size (the generator's own output)"
    );
    assert_eq!(
        hash_object(&source).hex(),
        "ddc12a3b5d1791bb47128cdf68ccd6ea3f153ae474e0e4dcb85e04a170f64b0c",
        "the committed file's content hash"
    );

    // The envelope over the source — the m5c flow's registered bytes:
    // the same form the hub's private `admitted_mesh_envelope` mints
    // (its doc is the wire contract), built through the public
    // Encoder so this witness owns no copy of the hub's code.
    let mut envelope = Encoder::new();
    envelope.write_str("postrust/admitted-mesh/1");
    envelope.write_bytes(&source);
    let identity = hash_object(&envelope.into_bytes());
    assert_eq!(
        identity.hex(),
        "0f1fdfa6a73cd7cc073b8c9acc9b4e343a39166cb5e7155a684faba6bd5d8051",
        "the admitted-mesh identity the import flow registers (dedup and \
         reimport detection are this hash)"
    );
}

/// The failed-reimport leg's importer half over the sample's OWN
/// bytes: the walkthrough's "repeat with a failed reimport" step
/// corrupts the mesh file and imports it again — both corruptions
/// refuse TYPED (the m5c flow surfaces these messages in the import
/// form's error line, the form stays live, and the working asset is
/// untouched — the hub battery's own legs; this witness pins the
/// messages the walkthrough will read).
#[cfg(feature = "presentation")]
#[test]
fn a_corrupted_sample_mesh_refuses_typed_like_the_failed_reimport_leg() {
    let source = sample_bytes();

    // The magic-flipped form — the m5c battery's own corrupt-file
    // shape (a file that is neither container nor JSON text).
    let mut flipped = source.clone();
    flipped[0] = b'x';
    let refusal = import(&flipped).expect_err("the corrupted file must refuse");
    assert!(matches!(refusal, ImportRefusal::Container(_)));
    assert_eq!(
        refusal.to_string(),
        "neither a GLB container nor a JSON text document — the M5 subset reads \
         the GLB binary form (magic 'glTF') or a bare JSON object"
    );

    // The truncated form — the container's declared length no longer
    // matches the bytes that arrived.
    let truncated = &source[..source.len() - 16];
    let refusal = import(truncated).expect_err("the truncated file must refuse");
    assert!(matches!(refusal, ImportRefusal::Container(_)));
    assert_eq!(
        refusal.to_string(),
        "the GLB container declares 2056 bytes but the input carries 2040 \
         (truncated or overlong)"
    );
}

/// FA-14 (wave-2c): the source ceiling is enforced on the OPENED
/// handle's metadata, so an over-ceiling file costs no whole-file
/// allocation. The peak is measured through the shared
/// thread-attributed allocator scope over the public source reader —
/// the UI's own I/O boundary.
#[cfg(feature = "presentation")]
#[test]
fn an_over_ceiling_source_refuses_without_a_whole_file_allocation() {
    use engine_slice::app::gltf::{MAX_SOURCE_BYTES, SourceReadError, read_source};

    let root = common::temp_root("postrust-fa14-peak");
    let path = root.join("huge.glb");
    let file = fs::File::create(&path).unwrap();
    file.set_len(MAX_SOURCE_BYTES + 1).unwrap();
    drop(file);

    let scope = common::PeakBytesScope::new();
    let refused = read_source(&path);
    let peak = scope.peak();
    drop(scope);

    assert!(matches!(
        refused,
        Err(SourceReadError::TooLarge { len }) if len == MAX_SOURCE_BYTES + 1
    ));
    assert!(
        peak < 1024 * 1024,
        "the metadata refusal must not allocate the file (peak {peak} bytes)"
    );
    println!("FA14_SOURCE_PEAK peak_bytes={peak}");
    fs::remove_dir_all(root).unwrap();
}

/// FA-16 (wave-2c): verify-only, reimport and decode callers keep
/// their memory contracts distinct. Verification streams the
/// existing hash domain through a bounded buffer, so its peak is
/// flat in asset size; a same-content reimport holds only the
/// caller's one offered copy; the decode caller that must return
/// bytes retains exactly the file's own buffer.
#[cfg(feature = "presentation")]
#[test]
fn fa16_verification_memory_is_bounded_while_decode_retains_the_bytes() {
    use engine_slice::app::{AssetKind, ProjectService};

    let root = common::temp_root("postrust-fa16-peak");
    let dir = root.join("project");
    let project = ProjectService::create(&dir).unwrap();

    let envelope = |payload_len: usize| {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/admitted-mesh/1");
        encoder.write_bytes(&vec![0x5a; payload_len]);
        encoder.into_bytes()
    };
    let envelope_len = |payload_len: usize| 8 + "postrust/admitted-mesh/1".len() + 8 + payload_len;

    for payload_len in [0usize, 1, 4096, 1 << 20, 8 << 20, 32 << 20] {
        let bytes = envelope(payload_len);
        let registered = project
            .register_asset(AssetKind::StaticMesh, bytes)
            .unwrap();
        let reference = registered.reference;

        // VERIFY-ONLY: bounded buffer, peak independent of size.
        let scope = common::PeakBytesScope::new();
        let verified = project.verify_asset(&reference);
        let verify_peak = scope.peak();
        drop(scope);
        assert!(verified.is_ok(), "the stored asset verifies");
        println!("FA16_VERIFY payload_bytes={payload_len} peak_bytes={verify_peak}");
        assert!(
            verify_peak < 1024 * 1024,
            "verify-only must stay bounded (payload {payload_len}, peak {verify_peak})"
        );

        // DECODE: the caller needs the bytes, so it retains exactly
        // the file's own buffer (plus the allocator's granularity).
        let scope = common::PeakBytesScope::new();
        let read = project.read_asset(&reference).unwrap();
        let read_peak = scope.peak();
        drop(scope);
        assert_eq!(read.len(), envelope_len(payload_len));
        println!("FA16_DECODE payload_bytes={payload_len} peak_bytes={read_peak}");
        assert!(
            read_peak >= read.len() as u64,
            "the decode caller retains the bytes it returns"
        );
        drop(read);
    }

    // REIMPORT (same content): the caller's offered bytes are the
    // one resident copy; the store's verification must not add a
    // second whole-file allocation.
    let payload_len = 16usize << 20;
    let bytes = envelope(payload_len);
    let first = project
        .register_asset(AssetKind::StaticMesh, bytes.clone())
        .unwrap();
    let scope = common::PeakBytesScope::new();
    let reused = project
        .register_asset(AssetKind::StaticMesh, bytes)
        .unwrap();
    let reimport_peak = scope.peak();
    drop(scope);
    assert_eq!(reused.reference, first.reference);
    println!("FA16_REIMPORT payload_bytes={payload_len} peak_bytes={reimport_peak}");
    assert!(
        reimport_peak < (payload_len as u64) + 4 * 1024 * 1024,
        "the reimport must not add a second whole-file copy (peak {reimport_peak})"
    );

    project.close().unwrap();
    fs::remove_dir_all(root).unwrap();
}
