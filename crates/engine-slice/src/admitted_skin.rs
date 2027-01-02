//! R4-1b — the push-the-crate interaction's first landing (plan §5,
//! D2-F-29 / NOV29-CORE-06): the ONE bounded glTF skin and animation
//! clip, admitted through engine-animation's public typed boundary
//! ([`engine_animation::gltf_skin::SkinAsset`]), wired as a real
//! scene instance referencing a stable definition.
//!
//! # THE FIXTURE SPEC (the bounds the plan's "specify allowed
//! joints, weights, transforms, tracks and interpolation" names —
//! every admitted value in the fixture lies inside them)
//!
//! | aspect | the bound |
//! |---|---|
//! | joints | exactly the 11-joint compatibility rig (the shipped GPU palette's stride; the boundary refuses every other count), parent-before-child, pivots within ±2.5 m of the origin |
//! | weights | rigid single-influence rows `[1,0,0,0]` (the shipped renderer mesh's binding — the boundary admits any finite non-negative ≤4-influence row; the blend half is pinned in engine-animation's own battery) |
//! | transforms | every keyframe `|Δpos| ≤ 0.5 m`, `|Δturn| ≤ 0.30` turn per axis — ~38 orders of magnitude below the stacked-extreme compose overflow the pre-upload gate refuses |
//! | tracks | one full-pose track, 4 keyframes at t = 0.00/0.25/0.50/0.75, duration 1.0 s, times finite strictly increasing, first exactly 0.0, last < duration |
//! | interpolation | LINEAR — the ONE shared per-joint core both samplers pin, with FA-17's finite translation fallback riding inside (merged as #220: the fallback is the finite-pose guarantee this fixture CITES, not re-proves) |
//!
//! The mesh is the skinned humanoid the shipped renderer draws —
//! emitted here from engine-animation's own authored table
//! ([`engine_animation::HUMANOID_BOXES`] + [`BOX_JOINT`]), the same
//! emission the renderer's `populated_meshes` performs; the
//! presentation battery pins the two emissions BYTE-EQUAL, so the
//! renderer's uploaded mesh IS the admitted asset's mesh (the
//! fixture's emission exists because engine-animation cannot depend
//! on the renderer — the layering runs the other way — and the
//! headless composition carries the full asset without it).
//!
//! # THE CANONICAL SOURCE FORM (what the definition references)
//!
//! `pusher_asset_ref` names the fixture's canonical source bytes
//! (`postrust/skin-source/1`, the house `Encoder` wire discipline:
//! fixed field order, `f32::to_bits`, documented count ceilings) by
//! their content identity — the SAME SHA-256 the project's asset
//! store mints. The bytes are the asset's file form (what a real
//! `.glb`-carrying skin would be after import; the glTF-file parse
//! itself is import-path work, the M5 static reader's shape).
//! [`decode_skin_source`] re-admits through the SAME typed boundary
//! (FA-05's one-rule-set law: the decode produces typed values and
//! the boundary's own refusals are the only admissions), so the
//! round trip encode → store → read → decode → admit yields the
//! SAME asset the oracle and the renderer were fed.
//!
//! # THE SCENE WIRING (the #221 definition/instance surfaces,
//! consumed)
//!
//! `pusher_scene` builds the authored document through the schema
//! ladder's value surface: one object (the instance), one asset
//! definition (the stable, named, shared reference set holding the
//! skin's `AssetRef`), and the object's instance-reference section
//! naming the definition. The service-level instantiate EDIT OP is
//! the schema ladder's future step — this wiring rides the document
//! value surface the ladder published, exactly as its own battery
//! does.

use engine_animation::gltf_skin::{
    NonFiniteSkinOutput, PoseBlock, SkinAdmissionError, SkinAsset, SkinEvalScratch,
};
use engine_animation::{
    BOX_JOINT, HUMANOID_BOXES, HUMANOID_JOINTS, Joint, JointPose, SkinnedVertex,
    asset::{AssetKeyframe, ClipAsset, SkeletonAsset},
};
use engine_core::{Decoder, Encoder, SaveError};
use engine_persist::hash::{Hash, hash_object};

#[cfg(feature = "sqlite")]
use crate::app::{AssetKind, AssetRef, SceneDocument, SceneObject};

/// The canonical skin-source form's domain tag (the versioned
/// identity of the asset bytes the definition references — a
/// reader that does not know the form refuses it typed at the
/// domain gate, never guesses across versions).
pub const SKIN_SOURCE_DOMAIN: &str = "postrust/skin-source/1";

/// The canonical form's schema version (the dual gate's second
/// half: the domain tag AND this field must both name the form).
const SKIN_SOURCE_VERSION: u32 = 1;

/// The source form's joint-count ceiling — the animation core's own
/// palette bound, single-sourced (a skeleton the core would not
/// admit cannot ride the source form either).
const MAX_SOURCE_JOINTS: u64 = engine_animation::asset::MAX_PALETTE_JOINTS as u64;

/// The source form's vertex-count ceiling — the typed boundary's own
/// bound, single-sourced there ([`MAX_SKIN_MESH_VERTICES`](engine_animation::gltf_skin::MAX_SKIN_MESH_VERTICES)) and
/// consumed here (the FA-05 one-bound-both-doors law: the boundary
/// refuses an asset whose mesh exceeds it, so the wire never carries
/// a count the decode would refuse).
pub const MAX_SOURCE_VERTICES: u64 = engine_animation::gltf_skin::MAX_SKIN_MESH_VERTICES as u64;

/// The source form's keyframe-count ceiling — the typed boundary's
/// own bound, single-sourced there ([`MAX_SKIN_CLIP_KEYFRAMES`]) and
/// consumed here (the same one-bound law on the timeline half).
const MAX_SOURCE_KEYFRAMES: u64 = engine_animation::gltf_skin::MAX_SKIN_CLIP_KEYFRAMES as u64;

/// The typed skin-source refusal: a wire refusal (domain, version,
/// count ceiling, truncation — the house `Decoder`'s own errors), a
/// part admission refusal (the skeleton's or the clip's own gates),
/// or the bound admission refusal carried through from the typed
/// boundary. Every door refuses with its own typed error — the
/// decode produces values, the admissions are the boundary's own,
/// never parallel copies.
#[derive(Debug)]
pub enum SkinSourceError {
    /// The bytes refused at the wire gate (malformed, wrong domain
    /// or version, a count over its ceiling, trailing bytes).
    Wire(SaveError),
    /// The parsed joints refused at the skeleton's own admission.
    Skeleton(engine_animation::asset::SkeletonAdmissionError),
    /// The parsed timeline refused at the clip's own admission.
    Clip(engine_animation::asset::ClipAdmissionError),
    /// The assembled values refused at the typed boundary's bound
    /// gate (the same refusals a direct construction would raise —
    /// the one rule set, both doors).
    Admission(SkinAdmissionError),
}

impl std::fmt::Display for SkinSourceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SkinSourceError::Wire(error) => {
                write!(f, "the skin source bytes refused at the wire: {error}")
            }
            SkinSourceError::Skeleton(error) => {
                write!(
                    f,
                    "the skin source skeleton refused at admission: {error:?}"
                )
            }
            SkinSourceError::Clip(error) => {
                write!(
                    f,
                    "the skin source timeline refused at admission: {error:?}"
                )
            }
            SkinSourceError::Admission(error) => {
                write!(f, "the skin source values refused at the boundary: {error}")
            }
        }
    }
}

impl std::error::Error for SkinSourceError {}

impl From<SaveError> for SkinSourceError {
    fn from(error: SaveError) -> Self {
        SkinSourceError::Wire(error)
    }
}

impl From<engine_animation::asset::SkeletonAdmissionError> for SkinSourceError {
    fn from(error: engine_animation::asset::SkeletonAdmissionError) -> Self {
        SkinSourceError::Skeleton(error)
    }
}

impl From<engine_animation::asset::ClipAdmissionError> for SkinSourceError {
    fn from(error: engine_animation::asset::ClipAdmissionError) -> Self {
        SkinSourceError::Clip(error)
    }
}

impl From<SkinAdmissionError> for SkinSourceError {
    fn from(error: SkinAdmissionError) -> Self {
        SkinSourceError::Admission(error)
    }
}

// ------------------------------------------------------------------
// THE FIXTURE

/// The fixture's skeleton: the 11-joint compatibility rig with its
/// inverse binds computed from the rest chain (the glTF
/// bind-equals-rest case; the imported-bind case is engine-animation's
/// own rotated-bind witness). A fixture regression is loud: the
/// constructor expects the part's own admission.
pub fn pusher_skeleton() -> SkeletonAsset {
    SkeletonAsset::new(&engine_animation::humanoid_skeleton())
        .expect("the fixture skeleton passes its own admission gate")
}

/// Emits one quad as six vertices — the renderer's
/// `populated_meshes` emission conventions, transcribed against
/// engine-animation's authored table (the presentation battery pins
/// the two emissions byte-equal). Every vertex is rigidly bound to
/// `joint`.
fn quad(
    vertices: &mut Vec<SkinnedVertex>,
    corners: [[f32; 3]; 4],
    normal: [f32; 3],
    axes: [usize; 2],
    joint: u32,
) {
    for i in [0, 1, 2, 0, 2, 3] {
        let pos = corners[i];
        vertices.push(SkinnedVertex {
            pos,
            normal,
            uv: axes.map(|axis| pos[axis] / 4.0),
            joints: [joint, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        });
    }
}

/// All six faces of one axis-aligned box, rigidly bound to `joint`
/// (every vertex carries the joint index with weight 1 — the
/// fixture spec's rigid weight rows).
fn box_faces(vertices: &mut Vec<SkinnedVertex>, lo: [f32; 3], hi: [f32; 3], joint: u32) {
    let [x, y, z] = lo;
    let [r, t, f] = hi;
    quad(
        vertices,
        [[x, y, f], [r, y, f], [r, t, f], [x, t, f]],
        [0., 0., 1.],
        [0, 1],
        joint,
    );
    quad(
        vertices,
        [[r, y, z], [x, y, z], [x, t, z], [r, t, z]],
        [0., 0., -1.],
        [0, 1],
        joint,
    );
    quad(
        vertices,
        [[r, y, f], [r, y, z], [r, t, z], [r, t, f]],
        [1., 0., 0.],
        [2, 1],
        joint,
    );
    quad(
        vertices,
        [[x, y, z], [x, y, f], [x, t, f], [x, t, z]],
        [-1., 0., 0.],
        [2, 1],
        joint,
    );
    quad(
        vertices,
        [[x, t, f], [r, t, f], [r, t, z], [x, t, z]],
        [0., 1., 0.],
        [0, 2],
        joint,
    );
    quad(
        vertices,
        [[x, y, z], [r, y, z], [r, y, f], [x, y, f]],
        [0., -1., 0.],
        [0, 2],
        joint,
    );
}

/// The fixture's mesh: the skinned humanoid — 11 boxes × 36
/// vertices = 396, emitted from [`HUMANOID_BOXES`] in table order,
/// each box rigidly bound to its [`BOX_JOINT`] joint. The renderer's
/// own mesh derives from the same table; the presentation battery
/// pins the emissions byte-equal.
pub fn pusher_mesh() -> Vec<SkinnedVertex> {
    let mut vertices = Vec::with_capacity(HUMANOID_JOINTS * 36);
    for (box_index, &(lo, hi)) in HUMANOID_BOXES.iter().enumerate() {
        let joint = BOX_JOINT[box_index] as u32;
        box_faces(&mut vertices, lo, hi, joint);
    }
    vertices
}

/// The authoring helper: a turn FRACTION of a full rotation to its
/// signed i16 units (truncation toward zero — deterministic; the
/// walk clip's own authoring method, so the fixture's turns are the
/// same frozen-integer discipline).
const fn turn_i16(fraction: f32) -> i16 {
    (fraction * 65536.0) as i16
}

/// The fixture's clip: the PUSH CYCLE — a figure leaning into a
/// crate push, four phases over one second (ready → contact → full
/// push → recover), wrapping recover → ready over the final quarter.
/// Every field is an authored constant (offline-frozen turn
/// fractions and translations — the runtime path never evaluates a
/// transcendental, the libm-free discipline).
///
/// The gait model (local +Z is forward; positive pitch leans the
/// UP-axis torso forward and swings a HANGING limb backward, so a
/// forward limb reach is NEGATIVE pitch — the pinned convention):
/// - pelvis: Δz +0.03→+0.07 m through the cycle with a −8 mm drop
///   at full push (the stance widens under load);
/// - torso: forward lean 0.008→0.032 turn (2.9°→11.5°);
/// - head: counter-pitch −0.008→−0.014 turn (the gaze stays level
///   under the lean);
/// - upper arms: forward reach −0.06→−0.125 turn (21.6°→45°);
/// - lower arms: elbow extension −0.02→−0.06 turn;
/// - legs: a stagger stance — the lead leg forward, the trail leg
///   back, ±0.015→±0.04 turn.
pub fn pusher_clip() -> ClipAsset {
    /// One full-pose keyframe at the fixture's 11 joints.
    fn keyframe(
        time: f32,
        pelvis: [f32; 3],
        lean: f32,
        head: f32,
        arm: f32,
        elbow: f32,
        lead: f32,
    ) -> AssetKeyframe {
        let pose = |joint: usize| JointPose {
            delta_pos: if joint == 0 { pelvis } else { [0.0; 3] },
            delta_turns: match joint {
                1 => [turn_i16(lean), 0, 0],
                2 => [turn_i16(head), 0, 0],
                3 | 4 => [turn_i16(arm), 0, 0],
                5 | 6 => [turn_i16(elbow), 0, 0],
                7 => [turn_i16(lead), 0, 0],
                8 => [turn_i16(-lead), 0, 0],
                _ => [0; 3],
            },
        };
        AssetKeyframe {
            time,
            pose: (0..HUMANOID_JOINTS).map(pose).collect(),
        }
    }

    ClipAsset::new(
        1.0,
        vec![
            // Phase 0 (t=0.00): READY — arms low-forward, slight lean.
            keyframe(0.00, [0.0, 0.0, 0.0], 0.008, -0.008, -0.06, -0.02, -0.015),
            // Phase 1 (t=0.25): CONTACT — hands on the crate.
            keyframe(0.25, [0.0, 0.0, 0.03], 0.02, -0.008, -0.10, -0.04, -0.025),
            // Phase 2 (t=0.50): FULL PUSH — the lean and reach peak.
            keyframe(
                0.50,
                [0.0, -0.008, 0.07],
                0.032,
                -0.014,
                -0.125,
                -0.06,
                -0.04,
            ),
            // Phase 3 (t=0.75): RECOVER — easing off.
            keyframe(0.75, [0.0, 0.0, 0.03], 0.014, -0.006, -0.08, -0.03, -0.02),
        ],
    )
    .expect("the fixture clip passes its own admission gate")
}

/// The fixture's admitted asset: the skeleton, the mesh and the
/// clip bound through the typed boundary. A fixture regression is
/// loud (the constructor expects the boundary's own admission — the
/// process-retained rig's own pattern).
pub fn pusher_skin_asset() -> SkinAsset {
    SkinAsset::admit(pusher_skeleton(), pusher_mesh(), pusher_clip())
        .expect("the fixture passes its own admission gate")
}

// ------------------------------------------------------------------
// THE CANONICAL SOURCE FORM

/// Encodes the admitted asset's authoring data into the canonical
/// source bytes (the form the definition references and the store
/// holds): the domain tag, the schema version, the skeleton (joint
/// count, per joint the parent tag + index and the pivot bits, the
/// bind provenance), the mesh (vertex count, per vertex the
/// position/normal/uv bits, the four joint indices and the four
/// weight bits), then the clip (the duration bits, the keyframe
/// count, per keyframe the time bits and each joint's pose — the
/// delta_pos bits and the delta_turns as u16 two's complement).
/// Fixed field order, `f32::to_bits`, identical logical assets
/// encode byte-identically on every platform.
pub fn encode_skin_source(skin: &SkinAsset) -> Vec<u8> {
    let skeleton = skin.skeleton();
    let mut encoder = Encoder::new();
    encoder.write_str(SKIN_SOURCE_DOMAIN);
    encoder.write_u32(SKIN_SOURCE_VERSION);
    // The skeleton. The boundary pins the joint count to the
    // compatibility stride, so the count fits every ceiling by
    // construction; the provenance tag records whether the binds
    // were computed from rest (the fixture's case) or imported.
    encoder.write_count(skeleton.joint_count());
    for joint in skeleton.joints() {
        match joint.parent {
            None => encoder.write_u8(0),
            Some(parent) => {
                encoder.write_u8(1);
                encoder.write_u64(parent as u64);
            }
        }
        for component in joint.pivot {
            encoder.write_u32(component.to_bits());
        }
    }
    // The bind provenance: 0 = computed from rest (nothing stored —
    // the decode recomputes the identical binds through the same
    // fixed operation order), 1 = imported (the full matrices, so
    // an imported-bind asset round-trips to the SAME data).
    if skeleton.binds_imported() {
        encoder.write_u8(1);
        encoder.write_count(skeleton.inverse_binds().len());
        for matrix in skeleton.inverse_binds() {
            for column in matrix {
                for coefficient in column {
                    encoder.write_u32(coefficient.to_bits());
                }
            }
        }
    } else {
        encoder.write_u8(0);
    }
    // The mesh.
    encoder.write_count(skin.mesh().len());
    for vertex in skin.mesh() {
        for component in vertex.pos {
            encoder.write_u32(component.to_bits());
        }
        for component in vertex.normal {
            encoder.write_u32(component.to_bits());
        }
        for component in vertex.uv {
            encoder.write_u32(component.to_bits());
        }
        for index in vertex.joints {
            encoder.write_u32(index);
        }
        for weight in vertex.weights {
            encoder.write_u32(weight.to_bits());
        }
    }
    // The clip.
    let clip = skin.clip();
    encoder.write_u32(clip.duration().to_bits());
    encoder.write_count(clip.keyframes().len());
    for keyframe in clip.keyframes() {
        encoder.write_u32(keyframe.time.to_bits());
        for pose in &keyframe.pose {
            for component in pose.delta_pos {
                encoder.write_u32(component.to_bits());
            }
            // The turn words: the u16 range only (the CANONICAL form
            // — the decode refuses a nonzero high half, so the
            // encode's output is always the decodable spelling).
            for turns in pose.delta_turns {
                encoder.write_u32(u32::from(turns as u16));
            }
        }
    }
    encoder.into_bytes()
}

/// Decodes the canonical source bytes back through the SAME typed
/// boundary (FA-05's one rule set: the wire gates are the decode's
/// own — domain, version, count ceilings — and every value
/// admission is the boundary's, never a parallel copy). The result
/// is the asset the bytes encode, or the typed refusal that stopped
/// the parse.
pub fn decode_skin_source(bytes: &[u8]) -> Result<SkinAsset, SkinSourceError> {
    let mut decoder = Decoder::new(bytes);
    decoder.read_domain(SKIN_SOURCE_DOMAIN)?;
    let version = decoder.read_u32()?;
    if version != SKIN_SOURCE_VERSION {
        return Err(SaveError::Version {
            observed: version,
            supported: SKIN_SOURCE_VERSION,
        }
        .into());
    }
    // The skeleton: the joints, then the bind provenance.
    let joint_count = decoder.read_count(MAX_SOURCE_JOINTS, SKIN_SOURCE_DOMAIN, "joint count")?;
    let mut joints: Vec<Joint> = Vec::with_capacity(joint_count as usize);
    for _ in 0..joint_count {
        let parent = match decoder.read_u8()? {
            0 => None,
            1 => Some(decoder.read_u64()? as usize),
            other => {
                return Err(SaveError::Enum {
                    section: SKIN_SOURCE_DOMAIN,
                    discriminant: other as u64,
                }
                .into());
            }
        };
        let pivot = [
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
        ];
        joints.push(Joint { parent, pivot });
    }
    let skeleton = match decoder.read_u8()? {
        0 => SkeletonAsset::new(&joints)?,
        1 => {
            let bind_count =
                decoder.read_count(MAX_SOURCE_JOINTS, SKIN_SOURCE_DOMAIN, "inverse-bind count")?;
            let mut binds: Vec<[[f32; 4]; 4]> = Vec::with_capacity(bind_count as usize);
            for _ in 0..bind_count {
                let mut matrix = [[0.0f32; 4]; 4];
                for column in &mut matrix {
                    for coefficient in column {
                        *coefficient = f32::from_bits(decoder.read_u32()?);
                    }
                }
                binds.push(matrix);
            }
            SkeletonAsset::with_inverse_binds(&joints, &binds)?
        }
        other => {
            return Err(SaveError::Enum {
                section: SKIN_SOURCE_DOMAIN,
                discriminant: other as u64,
            }
            .into());
        }
    };
    // The mesh.
    let vertex_count =
        decoder.read_count(MAX_SOURCE_VERTICES, SKIN_SOURCE_DOMAIN, "vertex count")?;
    let mut mesh: Vec<SkinnedVertex> = Vec::with_capacity(vertex_count as usize);
    for _ in 0..vertex_count {
        let pos = [
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
        ];
        let normal = [
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
        ];
        let uv = [
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
        ];
        let joints = [
            decoder.read_u32()?,
            decoder.read_u32()?,
            decoder.read_u32()?,
            decoder.read_u32()?,
        ];
        let weights = [
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
        ];
        mesh.push(SkinnedVertex {
            pos,
            normal,
            uv,
            joints,
            weights,
        });
    }
    // The clip.
    let duration = f32::from_bits(decoder.read_u32()?);
    let keyframe_count =
        decoder.read_count(MAX_SOURCE_KEYFRAMES, SKIN_SOURCE_DOMAIN, "keyframe count")?;
    let mut keyframes: Vec<AssetKeyframe> = Vec::with_capacity(keyframe_count as usize);
    for _ in 0..keyframe_count {
        let time = f32::from_bits(decoder.read_u32()?);
        let mut pose: Vec<JointPose> = Vec::with_capacity(joint_count as usize);
        for _ in 0..joint_count {
            let delta_pos = [
                f32::from_bits(decoder.read_u32()?),
                f32::from_bits(decoder.read_u32()?),
                f32::from_bits(decoder.read_u32()?),
            ];
            let delta_turns = [
                read_turn_word(&mut decoder)?,
                read_turn_word(&mut decoder)?,
                read_turn_word(&mut decoder)?,
            ];
            pose.push(JointPose {
                delta_pos,
                delta_turns,
            });
        }
        keyframes.push(AssetKeyframe { time, pose });
    }
    decoder.finish()?;
    let clip = ClipAsset::new(duration, keyframes)?;
    Ok(SkinAsset::admit(skeleton, mesh, clip)?)
}

/// Reads one turn word — the wire form of an i16 turn fraction.
///
/// CANONICAL FORM (the round-2 review's aliasing closure): the word
/// is `u32`-wide (the house `Encoder` has no `u16` write) but
/// carries only the `u16` range — the high half MUST be zero. A
/// word with high bits set would truncate to the SAME i16 (the
/// decode succeeding) while hashing differently and re-encoding
/// differently — a noncanonical alias of one semantic asset under
/// many content identities, exactly what the canonical-wire law
/// refuses. Refused typed, never repaired (the scene form's own
/// law for noncanonical collections).
fn read_turn_word(decoder: &mut Decoder) -> Result<i16, SaveError> {
    let word = decoder.read_u32()?;
    let low = word as u16;
    if u32::from(low) != word {
        return Err(SaveError::Integrity("skin-source/noncanonical-turn-word"));
    }
    Ok(low as i16)
}

/// The fixture's canonical source bytes (the asset's file form).
pub fn pusher_skin_source_bytes() -> Vec<u8> {
    encode_skin_source(&pusher_skin_asset())
}

/// The fixture's content identity — the SHA-256 the project's asset
/// store mints over the canonical source bytes (REUSED here through
/// the same hash function, never re-derived differently).
pub fn pusher_skin_hash() -> Hash {
    hash_object(&pusher_skin_source_bytes())
}

#[cfg(feature = "sqlite")]
/// The fixture's asset reference: the content identity plus the
/// kind naming the admitted pipeline the bytes feed (the skinned
/// path — the R4-1b pipeline kind).
pub fn pusher_asset_ref() -> AssetRef {
    AssetRef {
        kind: AssetKind::SkinnedMesh,
        hash: pusher_skin_hash(),
    }
}

#[cfg(feature = "sqlite")]
/// The wired scene: the document value holding the instance object
/// and its stable definition, built through the schema ladder's own
/// value surface (`create` → `create_definition` → `with_object`
/// with the instance-reference section). The definition's id is
/// stable across reorder, delete and reopen (the ladder's
/// never-reuse watermark law); the object's instance-reference
/// section names it.
pub fn pusher_scene() -> Result<PusherScene, SaveError> {
    let mut document = SceneDocument::empty();
    let object_id = document.create("Pusher".to_owned(), [0.0, 0.0, 0.0])?;
    let definition_id =
        document.create_definition("Pusher skin".to_owned(), vec![pusher_asset_ref()])?;
    let instance = SceneObject {
        definition: Some(definition_id),
        ..document
            .objects()
            .iter()
            .find(|object| object.id == object_id)
            .cloned()
            .expect("the minted object is held")
    };
    let document = document.with_object(instance)?;
    Ok(PusherScene {
        document,
        object_id,
        definition_id,
    })
}

#[cfg(feature = "sqlite")]
/// The wired scene's parts (see `pusher_scene`).
pub struct PusherScene {
    /// The authored document (the instance object + the definition).
    pub document: SceneDocument,
    /// The instance object's stable id.
    pub object_id: u64,
    /// The definition's stable id.
    pub definition_id: u64,
}

// ------------------------------------------------------------------
// THE RENDERER FEEDING (the pose half — pure CPU, presentation-free)

/// Evaluates the fixture's pose blocks over the digest grid (the
/// [`engine_animation::pose_sequence_digest`] expression, `t = i ·
/// duration / samples`) into the renderer's palette shape, through
/// the boundary's GATED evaluation — every block finiteness-swept
/// before it is handed out (the pre-upload law). The caller's list
/// is cleared and refilled, capacity retained.
pub fn pusher_pose_grid(
    skin: &SkinAsset,
    samples: usize,
    scratch: &mut SkinEvalScratch,
    out: &mut Vec<PoseBlock>,
) -> Result<(), NonFiniteSkinOutput> {
    out.clear();
    out.reserve(samples);
    for i in 0..samples {
        let t = (i as f32) * skin.clip().duration() / (samples as f32);
        let mut block = PoseBlock::default();
        skin.evaluate_block_into(t, scratch, &mut block)?;
        out.push(block);
    }
    Ok(())
}

/// The renderer uploads one fixed mesh. Reject a different vertex stream
/// before assigning an animation to it, including signed-zero changes.
#[cfg(any(feature = "presentation", feature = "sqlite"))]
pub(crate) fn check_pusher_mesh(
    mesh: &[SkinnedVertex],
    expected: &[SkinnedVertex],
) -> Result<(), &'static str> {
    if mesh.len() != expected.len()
        || mesh.iter().zip(expected).any(|(a, b)| {
            a.pos.map(f32::to_bits) != b.pos.map(f32::to_bits)
                || a.normal.map(f32::to_bits) != b.normal.map(f32::to_bits)
                || a.uv.map(f32::to_bits) != b.uv.map(f32::to_bits)
                || a.joints != b.joints
                || a.weights.map(f32::to_bits) != b.weights.map(f32::to_bits)
        })
    {
        Err("mesh does not match the resident Pusher vertex stream")
    } else {
        Ok(())
    }
}
