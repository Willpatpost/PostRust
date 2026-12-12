//! R4-1b — the skin-admission battery (plan §5, D2-F-29 /
//! NOV29-CORE-06): the ONE bounded glTF skin and animation clip,
//! admitted through engine-animation's public typed boundary, fed
//! to the CPU pose oracle, round-tripped through the canonical
//! source form the scene definition references, and wired as a
//! real scene instance referencing a stable definition. Pure CPU —
//! the file compiles and runs in EVERY feature shape; the
//! renderer-feeding digest comparison and the device legs live in
//! `render_skin_admission.rs` (the presentation battery).
//!
//! FA-17 (merged as #220) is the finite-pose guarantee these
//! witnesses CITE, not re-prove: the fixture's interpolation rides
//! the same shared per-joint core, and the pre-upload finiteness
//! gate over the evaluated blocks is the boundary's own law (the
//! #220-disclosed stacked-extreme compose boundary, made typed in
//! engine-animation's battery).

use engine_animation::asset::skin_vertex_on_palette;
use engine_animation::gltf_skin::{PoseBlock, SkinEvalScratch};
use engine_animation::{BOX_JOINT, HUMANOID_BOXES, pack_pose_bytes};
#[cfg(feature = "sqlite")]
use engine_slice::admitted_skin::pusher_skin_hash;
use engine_slice::admitted_skin::{
    MAX_SOURCE_VERTICES, decode_skin_source, encode_skin_source, pusher_clip, pusher_mesh,
    pusher_pose_grid, pusher_skin_asset, pusher_skin_source_bytes,
};

/// The FNV-1a 64-bit constants (the repo's standard — the same
/// values every crate's digest folds; spelled here because the
/// animation core keeps its own private and the renderer's are
/// behind `presentation`).
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// The digest grid's sample count (the compatibility discipline's
/// own resolution — `pose_sequence_digest`'s pinned grid).
const SAMPLES: usize = 64;

/// THE FIXTURE CONTRACT: the asset admits through the typed
/// boundary, every authored value lies inside the fixture spec's
/// documented bounds, every grid block passes the pre-upload
/// finiteness gate (FA-17's interpolation plus the boundary's own
/// stacked-extreme gate), and the clip actually moves the figure
/// off rest.
#[test]
fn the_pusher_fixture_admits_within_its_specified_bounds() {
    let skin = pusher_skin_asset();

    // The joints: the compatibility rig (the palette stride).
    assert_eq!(skin.joint_count(), engine_animation::HUMANOID_JOINTS);
    assert_eq!(
        skin.skeleton().joints(),
        engine_animation::humanoid_skeleton()
    );

    // The mesh: the skinned humanoid — 11 boxes x 36 vertices, rigid
    // single-influence weight rows, every weighted index inside the
    // skeleton (the boundary's own sweep admits it; the spec pins
    // the SHAPE).
    let mesh = skin.mesh();
    assert_eq!(mesh.len(), 396, "11 boxes x 36 vertices");
    for vertex in mesh {
        assert_eq!(vertex.weights, [1.0, 0.0, 0.0, 0.0], "the rigid weight row");
        assert!((vertex.joints[0] as usize) < skin.joint_count());
    }

    // The clip: the push cycle's shape — duration 1.0 s, 4
    // keyframes, first exactly 0.0, last 0.75 < duration, and every
    // authored transform inside the spec's bounds.
    let clip = skin.clip();
    assert_eq!(clip.duration(), 1.0);
    let keyframes = clip.keyframes();
    assert_eq!(keyframes.len(), 4);
    assert_eq!(keyframes[0].time, 0.0);
    assert_eq!(keyframes[3].time, 0.75);
    for keyframe in keyframes {
        for pose in &keyframe.pose {
            for component in pose.delta_pos {
                assert!(
                    component.abs() <= 0.5,
                    "the spec bounds |Δpos| ≤ 0.5 m — got {component}"
                );
            }
            for turns in pose.delta_turns {
                assert!(
                    turns.abs() <= turn_i16(0.30),
                    "the spec bounds |Δturn| ≤ 0.30 turn — got {turns}"
                );
            }
        }
    }

    // THE PRE-UPLOAD GATE across the whole digest grid: every block
    // finiteness-swept and handed out (the fixture's bounds sit far
    // below the stacked-extreme overflow, so the gate passes — the
    // witness that the finite-pose claim rests on FA-17's merged
    // interpolation plus the boundary's gate, both cited).
    let mut scratch = SkinEvalScratch::new(skin.joint_count());
    let mut blocks = Vec::new();
    pusher_pose_grid(&skin, SAMPLES, &mut scratch, &mut blocks)
        .expect("every fixture block passes the pre-upload gate");
    assert_eq!(blocks.len(), SAMPLES);
    // The clip moves the figure: the grid is not the rest pose.
    let rest = engine_animation::rest_pose_block();
    assert!(
        blocks.iter().any(|block| *block != rest),
        "the push cycle leaves the rest pose"
    );
    // t=0.5 lands exactly on the FULL-PUSH keyframe (the authored
    // extreme): the block is the authored pose, not a blend.
    let mut pushed = PoseBlock::default();
    skin.evaluate_block_into(0.5, &mut scratch, &mut pushed)
        .expect("the full-push keyframe's block is finite");
    assert_ne!(pushed, rest);
    assert_eq!(blocks[32], pushed, "grid sample 32 is exactly t=0.5");

    /// The authoring helper (the fixture's own turn units).
    const fn turn_i16(fraction: f32) -> i16 {
        (fraction * 65536.0) as i16
    }
}

/// THE CROSS-CRATE POSE DIGEST (the headless half): the CPU pose
/// oracle's digest — computed inside engine-animation through the
/// #220 evaluation trio and the asset packer — equals the digest
/// this crate folds over the blocks IT evaluates for the renderer,
/// packed through the COMPATIBILITY packer (`pack_pose_bytes`, the
/// array form the renderer's palette reads). Two packers, two call
/// paths, one byte stream: the renderer's palette shape carries
/// exactly the oracle's pose bytes. (The renderer's own
/// `repack_poses` packing is pinned to the same digest in the
/// presentation battery.)
#[test]
fn the_pose_digest_matches_across_crates() {
    let skin = pusher_skin_asset();
    let oracle = skin.pose_block_digest(SAMPLES);

    // The engine-slice side: evaluate the grid through the boundary
    // (the renderer-feeding path), then fold the packed blocks with
    // the compatibility array packer.
    let mut scratch = SkinEvalScratch::new(skin.joint_count());
    let mut blocks = Vec::new();
    pusher_pose_grid(&skin, SAMPLES, &mut scratch, &mut blocks)
        .expect("the fixture's blocks pass the gate");
    let mut slice_side = FNV_OFFSET_BASIS;
    for block in &blocks {
        let bytes = pack_pose_bytes(block);
        slice_side = fnv_over_bytes_iter(slice_side, &bytes);
    }
    assert_eq!(
        oracle, slice_side,
        "the oracle's digest and the slice's renderer-feeding digest agree"
    );

    // THE FROZEN PIN (the placeholder-pin discipline: this test
    // moves ONLY on a math, table, or packing change, never
    // silently): the fixture's own pose-block digest at the grid.
    const PINNED_PUSHER_POSE_DIGEST: u64 = 291_760_919_847_700_685;
    assert_eq!(
        oracle, PINNED_PUSHER_POSE_DIGEST,
        "the push cycle's pose-block digest is pinned"
    );

    // And both differ from the REST-pose digest at the same grid
    // (the comparison has discriminating power: a boundary that
    // evaluated only rest would still self-agree).
    let mut rest_side = FNV_OFFSET_BASIS;
    for _ in 0..SAMPLES {
        let bytes = pack_pose_bytes(&engine_animation::rest_pose_block());
        rest_side = fnv_over_bytes_iter(rest_side, &bytes);
    }
    assert_ne!(oracle, rest_side, "the push cycle's digest is not rest's");
}

/// Folds bytes into a running FNV-1a state (the digest's per-block
/// continuation — the same fold order the one-shot form uses).
fn fnv_over_bytes_iter(mut hasher: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hasher ^= u64::from(byte);
        hasher = hasher.wrapping_mul(FNV_PRIME);
    }
    hasher
}

/// THE CPU SKINNING ORACLE over the admitted mesh's surface (the
/// same asset the renderer draws): the torso's front-face corners —
/// rigid to the torso joint — skinned through the full-push block,
/// with the derivation crosses the device legs reuse (the rigid
/// binding preserves the authored extents; the affine model agrees
/// with the oracle; the posed normal leaves rest).
#[test]
fn the_cpu_oracle_skins_the_admitted_meshs_surface() {
    let skin = pusher_skin_asset();
    let mut scratch = SkinEvalScratch::new(skin.joint_count());
    let mut block = PoseBlock::default();
    skin.evaluate_block_into(0.5, &mut scratch, &mut block)
        .expect("the full-push block is finite");

    // The torso box (emission box 1) and its joint.
    let (lo, hi) = HUMANOID_BOXES[1];
    assert_eq!((lo, hi), ([-0.21, 1.06, -0.12], [0.21, 1.60, 0.12]));
    let joint = BOX_JOINT[1];
    assert_eq!(joint, 1, "the torso box binds to the torso joint");
    let skin_at = |pos: [f32; 3], normal: [f32; 3]| {
        skin_vertex_on_palette(
            &engine_animation::SkinnedVertex {
                pos,
                normal,
                uv: [0.0, 0.0],
                joints: [joint as u32, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            },
            &block,
        )
    };
    let corners = [
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ];
    let skinned: Vec<_> = corners
        .iter()
        .map(|corner| skin_at(*corner, [0.0, 0.0, 1.0]).0)
        .collect();
    for point in &skinned {
        assert!(point.iter().all(|c| c.is_finite()));
    }

    // The rigid binding preserves the authored rectangle: the edge
    // lengths are the authored extents to the turn machinery's
    // documented precision.
    let edge = |a: [f32; 3], b: [f32; 3]| {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    };
    let width = edge(skinned[0], skinned[1]);
    let height = edge(skinned[0], skinned[3]);
    assert!(
        (width - (hi[0] - lo[0])).abs() < 1e-4 && (height - (hi[1] - lo[1])).abs() < 1e-4,
        "the skinned rectangle preserves the authored extents: {width} x {height}"
    );

    // The affine model agrees with the oracle: the face center's
    // affine image equals the corners' midpoint.
    let center_local = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, hi[2]];
    let affine_center = skin_at(center_local, [0.0, 0.0, 1.0]).0;
    let midpoint = [
        (skinned[0][0] + skinned[2][0]) / 2.0,
        (skinned[0][1] + skinned[2][1]) / 2.0,
        (skinned[0][2] + skinned[2][2]) / 2.0,
    ];
    for axis in 0..3 {
        assert!(
            (affine_center[axis] - midpoint[axis]).abs() < 1e-5,
            "the affine model agrees with the oracle on axis {axis}"
        );
    }

    // The posed surface leaves rest: the skinned normal differs
    // from the authored one (the lean tilts the face — the
    // discrimination the device legs' pixel oracle rides).
    let (posed_normal, _) = skin_at(corners[0], [0.0, 0.0, 1.0]);
    let rest = engine_animation::rest_pose_block();
    let (rest_normal, _) = skin_vertex_on_palette(
        &engine_animation::SkinnedVertex {
            pos: corners[0],
            normal: [0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
            joints: [joint as u32, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        },
        &rest,
    );
    assert_ne!(posed_normal, rest_normal, "the push lean tilts the normal");
    assert!(
        (posed_normal[1] - rest_normal[1]).abs() > 1e-3,
        "the lean's pitch is visible in the normal: {posed_normal:?}"
    );
}

/// THE CANONICAL SOURCE FORM: the encode → decode round trip
/// yields the SAME admitted asset, the form is canonical (re-encoding
/// the decode is the identity on bytes), and the wire gates refuse
/// malformed inputs typed — the wrong domain, the wrong version,
/// truncation, and a doctored non-finite vertex value (the wire
/// parses; the BOUNDARY refuses).
#[test]
fn the_skin_source_round_trips_through_the_canonical_form() {
    let skin = pusher_skin_asset();
    let bytes = pusher_skin_source_bytes();
    assert!(!bytes.is_empty());
    // The round trip: decode → the same asset (parts and mesh).
    let decoded = decode_skin_source(&bytes).expect("the canonical form decodes");
    assert_eq!(decoded, skin);
    // Canonical stability: encode(decode(bytes)) == bytes.
    assert_eq!(encode_skin_source(&decoded), bytes);
    // A second encode of the same asset is the identity on bytes.
    assert_eq!(encode_skin_source(&skin), bytes);

    // THE IMPORTED-BIND PROVENANCE round-trips: the humanoid joints
    // with the compatibility bind's matrices IMPORTED (the
    // DCC-authored case) encode with provenance 1 and decode to the
    // SAME asset — and the imported matrices are bit-identical to
    // the computed ones (the compat bridge: `SkinBind::
    // from_skeleton` over the same joints).
    let compat_bind =
        engine_animation::SkinBind::from_skeleton(&engine_animation::humanoid_skeleton());
    let imported = engine_animation::asset::SkeletonAsset::with_inverse_binds(
        &engine_animation::humanoid_skeleton(),
        compat_bind.inverse_binds(),
    )
    .expect("the compat matrices admit as imported binds");
    let imported_skin =
        engine_animation::gltf_skin::SkinAsset::admit(imported, pusher_mesh(), pusher_clip())
            .expect("the imported-bind asset admits");
    let imported_bytes = encode_skin_source(&imported_skin);
    assert_ne!(
        imported_bytes, bytes,
        "the imported provenance encodes its own form (the matrices ride the bytes)"
    );
    let decoded_imported =
        decode_skin_source(&imported_bytes).expect("the imported-provenance form decodes");
    assert_eq!(decoded_imported, imported_skin);
    // PROVENANCE PRESERVATION (the approval's tracked LOW, folded):
    // with the provenance excluded from value equality, the
    // equality above would pass even if the decode DROPPED it (the
    // imported matrices are the computed ones, bit for bit) — so
    // the provenance is pinned directly, and the encode-stability
    // check on the imported bytes carries it transitively (a
    // dropped provenance would re-encode to the computed form).
    assert!(
        decoded_imported.skeleton().binds_imported(),
        "the imported provenance survives the round trip"
    );
    assert_eq!(
        encode_skin_source(&decoded_imported),
        imported_bytes,
        "re-encoding the decoded imported asset is the identity on the imported bytes"
    );
    assert_eq!(
        decoded_imported.skeleton().inverse_binds(),
        pusher_skin_asset().skeleton().inverse_binds(),
        "the imported matrices are the computed ones, bit for bit"
    );

    // The wire gates: the wrong domain refuses.
    let mut wrong_domain = bytes.clone();
    wrong_domain[8] = b'X';
    assert!(decode_skin_source(&wrong_domain).is_err());
    // The wrong version refuses (the dual gate's second half).
    let mut wrong_version = bytes.clone();
    let version_at = 8 + engine_slice::admitted_skin::SKIN_SOURCE_DOMAIN.len() + 1;
    wrong_version[version_at] = 9;
    let refusal = decode_skin_source(&wrong_version).unwrap_err();
    assert!(
        refusal.to_string().contains("version"),
        "the version refusal names itself: {refusal}"
    );
    // Truncation refuses (the house decoder's own shape).
    assert!(decode_skin_source(&bytes[..bytes.len() - 4]).is_err());
    // Trailing bytes refuse.
    let mut trailing = bytes.clone();
    trailing.extend_from_slice(&[0u8; 4]);
    assert!(decode_skin_source(&trailing).is_err());

    // The BOUNDARY refusal through the wire: a doctored vertex
    // position (NaN bits in the first vertex's y) parses on the
    // wire and refuses at the typed boundary — the one rule set,
    // both doors.
    let mut doctored = bytes.clone();
    let mesh_start = mesh_vertex_field_offset(&doctored);
    let nan_bits = f32::NAN.to_bits().to_le_bytes();
    doctored[mesh_start + 4..mesh_start + 8].copy_from_slice(&nan_bits);
    let refusal = decode_skin_source(&doctored).unwrap_err();
    assert!(
        refusal.to_string().contains("not finite"),
        "the boundary's finiteness refusal carries through: {refusal}"
    );

    // THE NONCANONICAL TURN WORD (the round-2 review's aliasing
    // closure, RED at the round-1 head): setting the high half of a
    // turn word used to truncate to the SAME i16 — one semantic
    // asset aliased under many content identities, re-encoding
    // differently. The canonical-wire law refuses it typed, never
    // repairs it.
    let mut noncanonical = bytes.clone();
    let turn_at = first_turn_word_offset(&noncanonical);
    let word = u32::from_le_bytes(noncanonical[turn_at..turn_at + 4].try_into().unwrap());
    let doctored_word = word | 0x0001_0000;
    assert_ne!(
        doctored_word, word,
        "the doctoring sets a high bit the canonical form never carries"
    );
    noncanonical[turn_at..turn_at + 4].copy_from_slice(&doctored_word.to_le_bytes());
    let refusal = decode_skin_source(&noncanonical).unwrap_err();
    assert!(
        refusal.to_string().contains("noncanonical-turn-word"),
        "the noncanonical turn word refuses typed: {refusal}"
    );
}

/// Locates the first keyframe's first turn word inside the canonical
/// bytes (the probe form the noncanonical-word witness uses — the
/// layout is fixed, so the offset is derived by parsing the header
/// the same way the decode does, then walking the mesh and the clip
/// header).
fn first_turn_word_offset(bytes: &[u8]) -> usize {
    let mesh_start = mesh_vertex_field_offset(bytes);
    // The vertex count word (u64 LE) sits immediately before the
    // first vertex's fields (the mesh_vertex_field_offset helper
    // returns the position AFTER it).
    let vertices = u64::from_le_bytes(bytes[mesh_start - 8..mesh_start].try_into().unwrap());
    // Past the mesh (16 u32 words per vertex: 3 pos + 3 normal + 2
    // uv + 4 joint indices + 4 weights): the duration word, the
    // keyframe count (u64 — 2 words), keyframe 0's time, then joint
    // 0's three delta_pos words — the next word is the first turn
    // word.
    let words_after_mesh = 16 * vertices as usize + 7;
    mesh_start + 4 * words_after_mesh
}

/// THE FA-05 CEILING CLOSURE at the source form's boundary shapes
/// (the round-2 review's encode/decode asymmetry): the at-ceiling
/// asset — 65,536 vertices and 4,096 keyframes, the largest the
/// boundary admits — encodes to bytes its own decode accepts and
/// round-trips to the SAME asset. The encode never writes what the
/// decode refuses, at any admitted shape.
#[test]
fn the_at_ceiling_asset_round_trips_through_the_source_form() {
    use engine_animation::gltf_skin::{MAX_SKIN_CLIP_KEYFRAMES, MAX_SKIN_MESH_VERTICES, SkinAsset};
    use engine_animation::{JointPose, SkinnedVertex};

    let vertex = SkinnedVertex {
        pos: [0.0, 1.0, 0.0],
        normal: [0.0, 1.0, 0.0],
        uv: [0.0, 0.0],
        joints: [0, 0, 0, 0],
        weights: [1.0, 0.0, 0.0, 0.0],
    };
    let mesh: Vec<SkinnedVertex> = (0..MAX_SKIN_MESH_VERTICES).map(|_| vertex).collect();
    let keyframes: Vec<_> = (0..MAX_SKIN_CLIP_KEYFRAMES)
        .map(|i| engine_animation::asset::AssetKeyframe {
            time: i as f32 / (MAX_SKIN_CLIP_KEYFRAMES as f32 + 1.0),
            pose: vec![
                JointPose {
                    delta_pos: [0.0, i as f32, 0.0],
                    delta_turns: [0; 3],
                };
                engine_animation::HUMANOID_JOINTS
            ],
        })
        .collect();
    let clip =
        engine_animation::asset::ClipAsset::new(1.0, keyframes).expect("the core admits the track");
    let skeleton = engine_slice::admitted_skin::pusher_skeleton();
    let skin = SkinAsset::admit(skeleton, mesh, clip)
        .expect("the at-ceiling asset admits through the boundary");
    let bytes = encode_skin_source(&skin);
    let decoded = decode_skin_source(&bytes)
        .expect("the at-ceiling bytes decode — the encode never writes what the decode refuses");
    assert_eq!(decoded, skin);
    assert_eq!(encode_skin_source(&decoded), bytes);
}

/// Locates the mesh section's first vertex position field inside
/// the canonical bytes (the probe form the doctored-value witness
/// uses — the layout is fixed, so the offset is derived by parsing
/// the header the same way the decode does).
fn mesh_vertex_field_offset(bytes: &[u8]) -> usize {
    use engine_core::Decoder;
    let mut decoder = Decoder::new(bytes);
    decoder
        .read_domain(engine_slice::admitted_skin::SKIN_SOURCE_DOMAIN)
        .unwrap();
    decoder.read_u32().unwrap(); // version
    let joints = decoder
        .read_count(
            engine_animation::asset::MAX_PALETTE_JOINTS as u64,
            engine_slice::admitted_skin::SKIN_SOURCE_DOMAIN,
            "joint count",
        )
        .unwrap();
    for _ in 0..joints {
        match decoder.read_u8().unwrap() {
            0 => {}
            1 => {
                decoder.read_u64().unwrap();
            }
            _ => unreachable!("the canonical form's parent tags"),
        }
        for _ in 0..3 {
            decoder.read_u32().unwrap();
        }
    }
    let provenance = decoder.read_u8().unwrap();
    assert_eq!(provenance, 0, "the fixture's binds are computed");
    decoder
        .read_count(
            MAX_SOURCE_VERTICES,
            engine_slice::admitted_skin::SKIN_SOURCE_DOMAIN,
            "vertex count",
        )
        .unwrap();
    bytes.len() - decoder.remaining()
}

/// THE SCENE WIRING (the #221 definition/instance surfaces): the
/// document holds a real instance object whose instance-reference
/// section names a stable definition, the definition's reference
/// set holds the skin's content identity, and the document's own
/// encode/decode round trip carries both — plus the ladder's
/// dangling-instance law through this wiring (an instance naming an
/// absent definition refuses at the document's admission).
#[cfg(feature = "sqlite")]
#[test]
fn the_scene_document_holds_a_real_instance_referencing_a_stable_definition() {
    #[cfg(feature = "sqlite")]
    use engine_slice::admitted_skin::pusher_skin_hash;
    use engine_slice::admitted_skin::{pusher_asset_ref, pusher_scene};
    use engine_slice::app::{AssetKind, DocumentDecodeLimits};

    let scene = pusher_scene().expect("the wiring builds");
    let document = &scene.document;

    // The instance: one object, referencing the definition.
    let objects = document.objects();
    assert_eq!(objects.len(), 1);
    let instance = &objects[0];
    assert_eq!(instance.id, scene.object_id);
    assert_eq!(instance.name, "Pusher");
    assert_eq!(instance.definition, Some(scene.definition_id));

    // The definition: stable id 1 (the first mint), named, holding
    // exactly the skin's reference.
    let definitions = document.definitions();
    assert_eq!(definitions.len(), 1);
    let definition = &definitions[0];
    assert_eq!(definition.id, scene.definition_id);
    assert_eq!(definition.id, 1, "the first definition mint");
    assert_eq!(definition.name, "Pusher skin");
    let expected_ref = pusher_asset_ref();
    assert_eq!(definition.assets, vec![expected_ref]);
    assert_eq!(expected_ref.kind, AssetKind::SkinnedMesh);
    assert_eq!(expected_ref.hash, pusher_skin_hash());

    // The document's own round trip carries both collections (the
    // ladder's wire form — the production-scale decode budget).
    let limits = DocumentDecodeLimits::new(64 * 1024 * 1024);
    let encoded = document.encode();
    let decoded = engine_slice::app::SceneDocument::decode(&encoded, &limits)
        .expect("the wired document decodes");
    assert_eq!(decoded.objects(), document.objects());
    assert_eq!(decoded.definitions(), document.definitions());

    // The ladder's dangling-instance law at the wiring's own door:
    // an instance naming a definition the document does not hold
    // refuses at the value surface's admission (fail-closed, never
    // partially installed — the same law the ladder's wire door
    // pins in its own battery).
    let mut dangling = instance.clone();
    dangling.definition = Some(99);
    assert!(
        document.with_object(dangling).is_err(),
        "the value surface refuses the dangling instance reference"
    );
}

/// THE STORE INTEGRATION: the skin's canonical bytes register in a
/// real project's asset store under the skinned pipeline kind, read
/// back byte-equal, verified, and decode to the SAME admitted asset
/// — the content-addressed chain the definition's reference names.
/// A re-registration of the same bytes dedups onto the one identity
/// (the store's own law, exercised through the new kind).
#[cfg(feature = "sqlite")]
#[test]
fn the_skin_asset_registers_in_a_real_project_store() {
    use engine_slice::admitted_skin::pusher_skin_asset;
    use engine_slice::app::{AssetDurability, AssetKind, ProjectService};

    let parent = scratch_root();
    let root = parent.join("project");
    let service = ProjectService::create(&root).expect("the project creates");
    let bytes = pusher_skin_source_bytes();

    let registered = service
        .register_asset(AssetKind::SkinnedMesh, bytes.clone())
        .expect("the skin source bytes register");
    assert_eq!(registered.reference.kind, AssetKind::SkinnedMesh);
    assert_eq!(registered.reference.hash, pusher_skin_hash());
    assert!(
        matches!(registered.durability, AssetDurability::Published { .. }),
        "the first publication writes: {:?}",
        registered.durability
    );

    // The read-back: byte-equal, verified, and the SAME asset.
    let read = service
        .read_asset(&registered.reference)
        .expect("the registered asset reads");
    assert_eq!(read, bytes);
    service
        .verify_asset(&registered.reference)
        .expect("the registered asset verifies");
    assert_eq!(
        decode_skin_source(&read).expect("the stored bytes decode"),
        pusher_skin_asset()
    );

    // The dedup: the same bytes register onto the one identity.
    let again = service
        .register_asset(AssetKind::SkinnedMesh, bytes)
        .expect("the re-registration dedups");
    assert_eq!(again.reference, registered.reference);
    assert_eq!(again.durability, AssetDurability::Reused);
}

/// A per-process scratch project root (the m5b battery's own nonce
/// discipline: pid + counter + nanoseconds cannot collide).
#[cfg(feature = "sqlite")]
fn scratch_root() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "postrust-r41b-skin-{}-{seq}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    root
}
