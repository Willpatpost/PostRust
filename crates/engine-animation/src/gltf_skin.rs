//! R4-1b (plan §5, D2-F-29 / NOV29-CORE-06): the typed admission
//! boundary for ONE bounded glTF skin and animation clip — the
//! public typed mesh/animation surface the push-the-crate
//! interaction's art admits through. Everything here CONSUMES the
//! R8/#220 admitted-asset forms ([`crate::asset::SkeletonAsset`],
//! [`crate::asset::ClipAsset`], the `*_into` evaluation trio, the
//! bounded-palette oracle) — none of them is rewritten; this module
//! owns the BOUND between them and the mesh, plus the two gates the
//! plan names: the GPU palette's representability and the pre-upload
//! finiteness sweep.
//!
//! # THE glTF MAPPING (the data shape this boundary admits)
//!
//! | glTF concept | the typed form admitted here |
//! |---|---|
//! | skin.joints (node hierarchy) | [`Joint`] parents/pivots through [`SkeletonAsset::new`](crate::asset::SkeletonAsset::new) |
//! | skin.inverseBindMatrices | [`SkeletonAsset::with_inverse_binds`](crate::asset::SkeletonAsset::with_inverse_binds), or the computed rest bind (the bind-equals-rest case) |
//! | mesh JOINTS_0 / WEIGHTS_0 | [`SkinnedVertex`]'s `joints`/`weights` (4 influences, the byte boundary) |
//! | animation channels + samplers | full-pose [`AssetKeyframe`](crate::asset::AssetKeyframe) tracks through [`ClipAsset::new`](crate::asset::ClipAsset::new) |
//! | sampler.interpolation = LINEAR | the ONE shared [`interpolate_joint_pose`](crate::sample_pose) core both samplers pin |
//!
//! The boundary admits the ENGINE's typed values, not glTF bytes: a
//! glTF file's parse into these values is import-path work (the M5
//! static-mesh reader's shape); what this boundary guarantees is
//! that whatever produced the values, the assembled asset is
//! well-formed before a single byte reaches an evaluation or the
//! GPU palette.
//!
//! # THE REJECT CLASSES (all BEFORE GPU upload — the plan's list)
//!
//! - **invalid indices**: a vertex's WEIGHTED joint index outside
//!   the skeleton (zero-weight slots are not consulted — the
//!   skinning core's own documented skip, kept identical here).
//! - **shape mismatches**: the clip's track joint count vs the
//!   skeleton's (the cross-asset bound; each part's own shape is
//!   its own admission's job).
//! - **nonfinite values**: vertex position/normal/uv/weight
//!   components (the skeleton pivots, bind coefficients and clip
//!   transforms are refused by the consumed admissions).
//! - **unrepresentable palette sizes**: the joint count vs the
//!   shipped GPU palette's fixed 11-matrix stride
//!   ([`crate::POSE_STRIDE`]). The renderer's skinned shader reads
//!   `base = pose_index * 11`; the variable-stride palette is §7's
//!   separate renderer contract (G4/G7), so THIS boundary demands
//!   the compatibility joint count exactly, and the CPU oracles in
//!   [`crate::asset`] keep serving any count ≤
//!   [`crate::asset::MAX_PALETTE_JOINTS`] for callers not riding
//!   the GPU path.
//! - **the glTF weight law**: every weight finite and non-negative
//!   (glTF's `weights MUST be >= 0`); the row's sum is the FIXTURE
//!   spec's authoring discipline (the shipped rows sum to exactly
//!   1.0 in fixed-order f32 — pinned by the fixture battery), not
//!   an admission gate: the skinning equation is defined for any
//!   admitted row, and a sum law with a tolerance would be fuzzy
//!   where this house is bit-exact.
//!
//! # THE PRE-UPLOAD FINITENESS GATE (the #220 disclosed boundary,
//! made typed)
//!
//! FA-17 (merged as #220) made the SAMPLING path finite for every
//! finite key set — that guarantee is CITED here, not re-proven:
//! [`SkinAsset::evaluate_block_into`](crate::gltf_skin::SkinAsset::evaluate_block_into) samples through the same
//! shared interpolation and therefore inherits it. What FA-17
//! explicitly DISCLOSED as open — transform ACCUMULATION: a
//! multi-joint rig with stacked extreme translations overflows in
//! `matrix_multiply_4x4` (`MAX + MAX = inf`, measured in #220's PR
//! body) — is bounded HERE: the evaluated pose block is swept for
//! finiteness before it is handed out, and the first non-finite
//! coefficient refuses typed [`NonFiniteSkinOutput`](crate::gltf_skin::NonFiniteSkinOutput). A fixture
//! whose authored transforms are bounded (the R4-1b fixture spec:
//! |Δpos| ≤ 0.5 m, |Δturn| ≤ 0.30 turn per joint) sits ~38 orders
//! of magnitude below the overflow; the gate exists so a stacked
//! extreme rig can never reach an upload silently.
//!
//! # DETERMINISM CONTRACT
//!
//! The evaluation is the #220 trio in its pinned order
//! (sample → compose → skin → pack), fixed-order libm-free f32
//! arithmetic, `to_bits` packing — identical inputs produce
//! identical blocks and digests on every platform. The digest
//! ([`SkinAsset::pose_block_digest`](crate::gltf_skin::SkinAsset::pose_block_digest)) is the FNV-1a discipline over
//! the packed block sequence, the same fold
//! [`crate::pose_sequence_digest`] uses, so an admitted asset over
//! the humanoid fixture reproduces the compatibility digest bit
//! for bit (pinned below).

use crate::asset::{ClipAsset, SkeletonAsset};
use crate::{HUMANOID_JOINTS, JointPose, SkinnedVertex};

/// One pose block in the renderer's palette shape: 11 column-major
/// skin matrices (the compatibility stride — the admitted joint
/// count, by this boundary's palette rule). The same type
/// engine-slice's population evaluators emit and
/// `engine_renderer`'s `repack_poses` packs.
pub type PoseBlock = [[[f32; 4]; 4]; HUMANOID_JOINTS];

/// The admitted skin's mesh vertex-count ceiling (FA-05, the
/// round-2 review's encode/decode asymmetry closure): the boundary
/// refuses a mesh above this count, so an asset constructed through
/// the public value ops ALWAYS encodes to a payload the canonical
/// source form's decode accepts (the wire's `read_count` consumes
/// this same constant — one bound, both doors, never divergent).
/// The fixture's mesh is 396 vertices; the ceiling is the source
/// form's documented budget.
pub const MAX_SKIN_MESH_VERTICES: usize = 65_536;

/// The admitted skin's clip keyframe-count ceiling (FA-05, the same
/// closure on the timeline half): the boundary refuses a track above
/// this count. The animation CORE's [`crate::asset::ClipAsset`]
/// deliberately stays unbounded (its own long-track domain — the
/// 4096-key binary-search tests); this bound belongs to the SKIN
/// asset form whose canonical bytes must decode, and the layering
/// keeps the core free of the source form's budget.
pub const MAX_SKIN_CLIP_KEYFRAMES: usize = 4096;

/// The typed skin-admission refusal (R4-1b: the whole asset —
/// skeleton, mesh, clip — refuses at the boundary, never at
/// upload; the consumed part admissions carry their own refusals
/// through and are NOT restated here).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SkinAdmissionError {
    /// A mesh with no vertices — a skin that binds nothing.
    EmptyMesh,
    /// The mesh's vertex count is above the boundary's documented
    /// ceiling ([`MAX_SKIN_MESH_VERTICES`]) — the FA-05 closure: an
    /// admitted asset must always encode to bytes the canonical
    /// source form's decode accepts, and the source form's vertex
    /// count is bounded, so the boundary refuses above it (the
    /// wire's `read_count` consumes the same constant — one bound,
    /// both doors).
    TooManyVertices {
        /// The mesh's vertex count.
        count: usize,
        /// The ceiling ([`MAX_SKIN_MESH_VERTICES`]).
        bound: usize,
    },
    /// The skeleton's joint count is not the shipped GPU palette's
    /// fixed stride (11): a pose block for it cannot be represented
    /// in the palette the skinned shader indexes. The CPU oracles
    /// serve any admitted count; riding the GPU path demands the
    /// compatibility shape, and the variable-stride palette is §7's
    /// separate renderer contract.
    PaletteUnrepresentable {
        /// The skeleton's admitted joint count.
        joint_count: usize,
        /// The shipped GPU palette's fixed joint stride.
        gpu_joint_count: usize,
    },
    /// The clip's track joint count differs from the skeleton's —
    /// the cross-asset shape bound (each part's own shape is its
    /// own admission's job; this is the seam BETWEEN them).
    TrackJointCountMismatch {
        /// The skeleton's admitted joint count.
        skeleton: usize,
        /// The clip's track joint count.
        clip: usize,
    },
    /// The clip's keyframe count is above the boundary's documented
    /// ceiling ([`MAX_SKIN_CLIP_KEYFRAMES`]) — the FA-05 closure on
    /// the timeline half (the same one-bound-both-doors law as
    /// [`SkinAdmissionError::TooManyVertices`]). The animation
    /// core's own clip admission deliberately stays unbounded; this
    /// bound belongs to the skin asset form whose canonical bytes
    /// must decode.
    TooManyKeyframes {
        /// The clip's keyframe count.
        keyframes: usize,
        /// The ceiling ([`MAX_SKIN_CLIP_KEYFRAMES`]).
        bound: usize,
    },
    /// A weighted vertex joint index outside the skeleton — the
    /// plan's invalid-index class. Zero-weight slots are not
    /// consulted (the skinning core's documented skip), so only a
    /// nonzero weight reaches this refusal.
    JointIndexOutOfBounds {
        /// The offending vertex's index.
        vertex: usize,
        /// The influence slot (0..4) that carried the index.
        slot: usize,
        /// The joint index the vertex named.
        index: u32,
        /// The skeleton's admitted joint count (the bound violated).
        joint_count: usize,
    },
    /// A non-finite vertex component — position, normal, uv or
    /// weight (the plan's nonfinite class, on the mesh half; the
    /// skeleton and clip halves are the consumed admissions'
    /// refusals).
    NonFiniteVertex {
        /// The offending vertex's index.
        vertex: usize,
        /// The offending field.
        field: VertexField,
        /// The offending axis inside the field.
        axis: usize,
    },
    /// A negative weight component — the glTF weight law
    /// (`weights MUST be >= 0`); the allowed-weights half of the
    /// fixture spec, enforced where the values enter.
    NegativeWeight {
        /// The offending vertex's index.
        vertex: usize,
        /// The influence slot (0..4) that carried the weight.
        slot: usize,
    },
}

/// The vertex field a [`SkinAdmissionError::NonFiniteVertex`]
/// refusal names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexField {
    /// The position component.
    Pos,
    /// The normal component.
    Normal,
    /// The uv component.
    Uv,
    /// The weight component.
    Weight,
}

impl std::fmt::Display for SkinAdmissionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SkinAdmissionError::EmptyMesh => {
                write!(f, "the skin admits no mesh: a vertex list is required")
            }
            SkinAdmissionError::TooManyVertices { count, bound } => write!(
                f,
                "the mesh carries {count} vertices, above the boundary's documented \
                 {bound}-vertex ceiling — an admitted skin must encode to bytes the \
                 source form's decode accepts"
            ),
            SkinAdmissionError::PaletteUnrepresentable {
                joint_count,
                gpu_joint_count,
            } => write!(
                f,
                "the skeleton's {joint_count} joints are not the shipped GPU palette's \
                 fixed {gpu_joint_count}-joint stride — the pose block is unrepresentable \
                 (variable-stride palettes are the separate renderer contract)"
            ),
            SkinAdmissionError::TrackJointCountMismatch { skeleton, clip } => write!(
                f,
                "the clip poses {clip} joints but the skeleton admits {skeleton} — the \
                 track and the rig must name the same joint count"
            ),
            SkinAdmissionError::TooManyKeyframes { keyframes, bound } => write!(
                f,
                "the clip carries {keyframes} keyframes, above the boundary's documented \
                 {bound}-keyframe ceiling — an admitted skin must encode to bytes the \
                 source form's decode accepts"
            ),
            SkinAdmissionError::JointIndexOutOfBounds {
                vertex,
                slot,
                index,
                joint_count,
            } => write!(
                f,
                "vertex {vertex}'s weighted influence slot {slot} names joint {index}, \
                 outside the skeleton's {joint_count} joints"
            ),
            SkinAdmissionError::NonFiniteVertex {
                vertex,
                field,
                axis,
            } => write!(
                f,
                "vertex {vertex}'s {field:?} component {axis} is not finite"
            ),
            SkinAdmissionError::NegativeWeight { vertex, slot } => write!(
                f,
                "vertex {vertex}'s influence slot {slot} carries a negative weight — \
                 glTF weights must be non-negative"
            ),
        }
    }
}

impl std::error::Error for SkinAdmissionError {}

/// The pre-upload finiteness gate's typed refusal: an evaluated pose
/// block carried a non-finite coefficient. This is the #220-disclosed
/// stacked-extreme compose boundary (a parent world at +f32::MAX
/// translation composed with a child local at +f32::MAX overflows in
/// `matrix_multiply_4x4`) made fail-closed at the boundary between
/// evaluation and upload — the plan's "nonfinite values rejected
/// BEFORE GPU upload", on the output half.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NonFiniteSkinOutput {
    /// The sample time that produced the block.
    pub time: f32,
    /// The first offending joint (matrix index).
    pub joint: usize,
    /// The offending matrix column.
    pub col: usize,
    /// The offending matrix row.
    pub row: usize,
}

impl std::fmt::Display for NonFiniteSkinOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the pose block sampled at t={} is not finite at joint {} column {} row {} \
             — a stacked-extreme transform accumulation (the #220 disclosed boundary); \
             it must not reach an upload",
            self.time, self.joint, self.col, self.row
        )
    }
}

impl std::error::Error for NonFiniteSkinOutput {}

/// One admitted glTF skin + animation clip: the consumed
/// [`SkeletonAsset`], the mesh's [`SkinnedVertex`] list, and the
/// consumed [`ClipAsset`], bound together by
/// [`SkinAsset::admit`]'s cross checks. Owned normally (no
/// `'static` borrow anywhere); every evaluation borrows the one
/// retained bind data (R8's admit-once law). `PartialEq` and
/// `Debug` are implemented manually below: the mesh's
/// byte-boundary vertex type deliberately carries no derives (the
/// pod module's layout-pinned form).
pub struct SkinAsset {
    skeleton: SkeletonAsset,
    mesh: Vec<SkinnedVertex>,
    clip: ClipAsset,
}

/// Full value equality: the parts (which derive both) plus the mesh
/// compared field-by-field — the byte-boundary vertex type carries
/// no derives, so the mesh's comparison is spelled here once.
impl PartialEq for SkinAsset {
    fn eq(&self, other: &Self) -> bool {
        self.skeleton == other.skeleton
            && self.clip == other.clip
            && self.mesh.len() == other.mesh.len()
            && self.mesh.iter().zip(other.mesh.iter()).all(|(a, b)| {
                a.pos == b.pos
                    && a.normal == b.normal
                    && a.uv == b.uv
                    && a.joints == b.joints
                    && a.weights == b.weights
            })
    }
}

/// The failure-message form: the parts plus the mesh's COUNT (the
/// mesh's content compares through [`PartialEq`]; a vertex list is
/// not a readable debug payload).
impl std::fmt::Debug for SkinAsset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SkinAsset")
            .field("skeleton", &self.skeleton)
            .field("mesh_vertices", &self.mesh.len())
            .field("clip", &self.clip)
            .finish()
    }
}

impl SkinAsset {
    /// Admits the assembled asset. The parts are ALREADY admitted
    /// (constructed through their own fallible admissions — the
    /// #220 forms, consumed); this gate owns the BOUND between them
    /// and the mesh: the mesh and timeline count ceilings (the FA-05
    /// closure — see [`MAX_SKIN_MESH_VERTICES`] /
    /// [`MAX_SKIN_CLIP_KEYFRAMES`]), the palette representability,
    /// the track/joint count match, and the per-vertex
    /// index/finiteness/weight sweep, in that documented order,
    /// refusing typed before any part is retained.
    pub fn admit(
        skeleton: SkeletonAsset,
        mesh: Vec<SkinnedVertex>,
        clip: ClipAsset,
    ) -> Result<Self, SkinAdmissionError> {
        if mesh.is_empty() {
            return Err(SkinAdmissionError::EmptyMesh);
        }
        // THE FA-05 CEILINGS (the round-2 review's asymmetry
        // closure): the mesh and timeline counts are bounded at the
        // boundary by the SAME constants the canonical source form's
        // decode enforces, so an admitted asset always encodes to
        // bytes its own decoder accepts — the encode never writes
        // what the decode refuses, structurally (no dead defensive
        // check on the encode side: its input is an admitted asset).
        if mesh.len() > MAX_SKIN_MESH_VERTICES {
            return Err(SkinAdmissionError::TooManyVertices {
                count: mesh.len(),
                bound: MAX_SKIN_MESH_VERTICES,
            });
        }
        let joint_count = skeleton.joint_count();
        if joint_count != HUMANOID_JOINTS {
            return Err(SkinAdmissionError::PaletteUnrepresentable {
                joint_count,
                gpu_joint_count: HUMANOID_JOINTS,
            });
        }
        if clip.joint_count() != joint_count {
            return Err(SkinAdmissionError::TrackJointCountMismatch {
                skeleton: joint_count,
                clip: clip.joint_count(),
            });
        }
        if clip.keyframes().len() > MAX_SKIN_CLIP_KEYFRAMES {
            return Err(SkinAdmissionError::TooManyKeyframes {
                keyframes: clip.keyframes().len(),
                bound: MAX_SKIN_CLIP_KEYFRAMES,
            });
        }
        for (vertex, v) in mesh.iter().enumerate() {
            for axis in 0..3 {
                if !v.pos[axis].is_finite() {
                    return Err(SkinAdmissionError::NonFiniteVertex {
                        vertex,
                        field: VertexField::Pos,
                        axis,
                    });
                }
                if !v.normal[axis].is_finite() {
                    return Err(SkinAdmissionError::NonFiniteVertex {
                        vertex,
                        field: VertexField::Normal,
                        axis,
                    });
                }
            }
            for axis in 0..2 {
                if !v.uv[axis].is_finite() {
                    return Err(SkinAdmissionError::NonFiniteVertex {
                        vertex,
                        field: VertexField::Uv,
                        axis,
                    });
                }
            }
            for slot in 0..4 {
                if !v.weights[slot].is_finite() {
                    return Err(SkinAdmissionError::NonFiniteVertex {
                        vertex,
                        field: VertexField::Weight,
                        axis: slot,
                    });
                }
                if v.weights[slot] < 0.0 {
                    return Err(SkinAdmissionError::NegativeWeight { vertex, slot });
                }
                // Zero-weight slots are not consulted (the skinning
                // core's documented IEEE-exact skip) — the index
                // bound fires only under a nonzero weight.
                if v.weights[slot] != 0.0 && v.joints[slot] as usize >= joint_count {
                    return Err(SkinAdmissionError::JointIndexOutOfBounds {
                        vertex,
                        slot,
                        index: v.joints[slot],
                        joint_count,
                    });
                }
            }
        }
        Ok(Self {
            skeleton,
            mesh,
            clip,
        })
    }

    /// The admitted skeleton (bind data retained at its own
    /// admission — R8's admit-once law).
    pub fn skeleton(&self) -> &SkeletonAsset {
        &self.skeleton
    }

    /// The admitted mesh (indices in bounds, components finite,
    /// weights non-negative — by construction).
    pub fn mesh(&self) -> &[SkinnedVertex] {
        &self.mesh
    }

    /// The admitted clip (finite strictly increasing timeline — by
    /// construction).
    pub fn clip(&self) -> &ClipAsset {
        &self.clip
    }

    /// The admitted joint count (the GPU palette's fixed stride, by
    /// admission).
    pub fn joint_count(&self) -> usize {
        self.skeleton.joint_count()
    }

    /// Samples the clip's pose at `t` into the caller's buffer (the
    /// [`ClipAsset::sample_into`] delegation: cleared and refilled,
    /// capacity retained, non-finite `t` rest — FA-17's finite
    /// interpolation rides inside, unchanged).
    pub fn sample_pose_into(&self, t: f32, out: &mut Vec<JointPose>) {
        self.clip.sample_into(t, out);
    }

    /// Evaluates the pose BLOCK at `t` — the renderer's palette
    /// shape — through the #220 evaluation trio
    /// (`sample_into` → `compose_joint_worlds_into` →
    /// `skin_matrices_admitted_into`), in its pinned order, into
    /// the caller's scratch (zero allocation after the first call)
    /// and the caller's block. THE PRE-UPLOAD GATE: every
    /// coefficient of the evaluated block is swept for finiteness
    /// and the first non-finite one refuses typed
    /// [`NonFiniteSkinOutput`] — the stacked-extreme compose
    /// boundary #220 disclosed, fail-closed here, BEFORE the block
    /// can reach an upload. The caller's block is left untouched on
    /// refusal.
    pub fn evaluate_block_into(
        &self,
        t: f32,
        scratch: &mut SkinEvalScratch,
        out: &mut PoseBlock,
    ) -> Result<(), NonFiniteSkinOutput> {
        self.clip.sample_into(t, &mut scratch.pose);
        crate::asset::compose_joint_worlds_into(&self.skeleton, &scratch.pose, &mut scratch.worlds)
            .expect("admission pinned the pose length to the joint count");
        crate::asset::skin_matrices_admitted_into(
            &scratch.worlds,
            &self.skeleton,
            &mut scratch.skins,
        )
        .expect("admission pinned the worlds length to the joint count");
        for (joint, matrix) in scratch.skins.iter().enumerate() {
            for (col, column) in matrix.iter().enumerate() {
                for (row, &coefficient) in column.iter().enumerate() {
                    if !coefficient.is_finite() {
                        return Err(NonFiniteSkinOutput {
                            time: t,
                            joint,
                            col,
                            row,
                        });
                    }
                }
            }
        }
        out.copy_from_slice(&scratch.skins);
        Ok(())
    }

    /// The CPU pose-oracle digest: FNV-1a over the packed pose-block
    /// sequence at `samples` uniformly spaced times
    /// (`t = i · duration / samples`, the [`crate::pose_sequence_digest`]
    /// grid), each block packed through
    /// [`crate::asset::pack_pose_block_into`] — little-endian f32
    /// bits, the fixed field order. The oracle runs the UNGATED trio
    /// (the raw reference: what the math produces, bit-determined
    /// even where the upload gate would refuse); the fixture
    /// batteries pin that every grid block passes the gate and that
    /// this digest equals what the renderer's own palette packing
    /// produces over the same blocks — the cross-crate pose-digest
    /// comparison R4-1b names.
    pub fn pose_block_digest(&self, samples: usize) -> u64 {
        let mut scratch = SkinEvalScratch::new(self.joint_count());
        let mut bytes = Vec::new();
        let mut hasher = crate::FNV_OFFSET_BASIS;
        for i in 0..samples {
            let t = (i as f32) * self.clip.duration() / (samples as f32);
            self.clip.sample_into(t, &mut scratch.pose);
            crate::asset::compose_joint_worlds_into(
                &self.skeleton,
                &scratch.pose,
                &mut scratch.worlds,
            )
            .expect("admission pinned the pose length to the joint count");
            crate::asset::skin_matrices_admitted_into(
                &scratch.worlds,
                &self.skeleton,
                &mut scratch.skins,
            )
            .expect("admission pinned the worlds length to the joint count");
            crate::asset::pack_pose_block_into(&scratch.skins, &mut bytes);
            for &byte in bytes.iter() {
                hasher ^= u64::from(byte);
                hasher = hasher.wrapping_mul(crate::FNV_PRIME);
            }
        }
        hasher
    }
}

/// Caller-owned scratch for [`SkinAsset::evaluate_block_into`] —
/// the pose, world-matrix and skin-matrix buffers the evaluation
/// trio reuses (cleared and refilled, capacity retained: zero
/// allocation after the first call — the crowd-loop discipline).
pub struct SkinEvalScratch {
    pose: Vec<JointPose>,
    worlds: Vec<[[f32; 4]; 4]>,
    skins: Vec<[[f32; 4]; 4]>,
}

impl SkinEvalScratch {
    /// Scratch sized for `joint_count` joints (the admitted count).
    pub fn new(joint_count: usize) -> Self {
        Self {
            pose: Vec::with_capacity(joint_count),
            worlds: Vec::with_capacity(joint_count),
            skins: Vec::with_capacity(joint_count),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Joint;
    use crate::asset::AssetKeyframe;
    use crate::asset::skin_vertex_on_palette;

    /// The minimal positive-control mesh: one vertex rigid to the
    /// root joint (the smallest list `admit` accepts).
    fn root_rigid_vertex() -> Vec<SkinnedVertex> {
        vec![SkinnedVertex {
            pos: [0.0, 1.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
            joints: [0, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        }]
    }

    /// The rest joint pose (the tests' zero fixture).
    fn rest_joint() -> JointPose {
        JointPose {
            delta_pos: [0.0; 3],
            delta_turns: [0; 3],
        }
    }

    /// A full-pose keyframe list at the humanoid's 11 joints.
    fn humanoid_keyframe(time: f32, pose: impl Fn(usize) -> JointPose) -> AssetKeyframe {
        AssetKeyframe {
            time,
            pose: (0..HUMANOID_JOINTS).map(pose).collect(),
        }
    }

    #[test]
    fn admission_refuses_every_reject_class_before_upload() {
        let skeleton = SkeletonAsset::new(&crate::humanoid_skeleton()).unwrap();
        let clip = ClipAsset::from_compat(&crate::walk_clip()).unwrap();
        // THE POSITIVE CONTROL: the compatibility rig + a valid mesh
        // + the shipped clip admits.
        assert!(SkinAsset::admit(skeleton.clone(), root_rigid_vertex(), clip.clone()).is_ok());

        // Empty mesh.
        assert_eq!(
            SkinAsset::admit(skeleton.clone(), Vec::new(), clip.clone()),
            Err(SkinAdmissionError::EmptyMesh)
        );

        // Unrepresentable palette sizes — both directions of the
        // fixed-stride mismatch: a 5-joint rig (CPU-oracle-legal,
        // no shipped GPU mesh) and a 12-joint rig (past the
        // stride). Both refuse BEFORE the track check runs.
        let five: Vec<Joint> = (0..5)
            .map(|i| Joint {
                parent: if i == 0 { None } else { Some(i - 1) },
                pivot: [0.0, i as f32, 0.0],
            })
            .collect();
        let five_skeleton = SkeletonAsset::new(&five).unwrap();
        let five_clip = ClipAsset::new(
            1.0,
            vec![AssetKeyframe {
                time: 0.0,
                pose: vec![rest_joint(); 5],
            }],
        )
        .unwrap();
        assert_eq!(
            SkinAsset::admit(
                five_skeleton.clone(),
                root_rigid_vertex(),
                five_clip.clone()
            ),
            Err(SkinAdmissionError::PaletteUnrepresentable {
                joint_count: 5,
                gpu_joint_count: HUMANOID_JOINTS,
            })
        );
        let twelve: Vec<Joint> = (0..12)
            .map(|i| Joint {
                parent: if i == 0 { None } else { Some(i - 1) },
                pivot: [0.0, i as f32, 0.0],
            })
            .collect();
        let twelve_skeleton = SkeletonAsset::new(&twelve).unwrap();
        assert_eq!(
            SkinAsset::admit(
                twelve_skeleton,
                root_rigid_vertex(),
                ClipAsset::new(
                    1.0,
                    vec![AssetKeyframe {
                        time: 0.0,
                        pose: vec![rest_joint(); 12],
                    }]
                )
                .unwrap()
            ),
            Err(SkinAdmissionError::PaletteUnrepresentable {
                joint_count: 12,
                gpu_joint_count: HUMANOID_JOINTS,
            })
        );

        // Shape mismatch: an 11-joint skeleton against a 10-joint
        // track (each part's own shape is legal; the BOUND is not).
        let ten_clip = ClipAsset::new(
            1.0,
            vec![AssetKeyframe {
                time: 0.0,
                pose: vec![rest_joint(); 10],
            }],
        )
        .unwrap();
        assert_eq!(
            SkinAsset::admit(skeleton.clone(), root_rigid_vertex(), ten_clip),
            Err(SkinAdmissionError::TrackJointCountMismatch {
                skeleton: HUMANOID_JOINTS,
                clip: 10,
            })
        );

        // Invalid indices: a weighted influence outside the
        // skeleton.
        let mut indexed = root_rigid_vertex();
        indexed[0].joints = [HUMANOID_JOINTS as u32, 0, 0, 0];
        indexed[0].weights = [1.0, 0.0, 0.0, 0.0];
        assert_eq!(
            SkinAsset::admit(skeleton.clone(), indexed, clip.clone()),
            Err(SkinAdmissionError::JointIndexOutOfBounds {
                vertex: 0,
                slot: 0,
                index: HUMANOID_JOINTS as u32,
                joint_count: HUMANOID_JOINTS,
            })
        );

        // Non-finite vertex values: position, normal, uv, weight.
        for (field, mutate) in [
            (
                VertexField::Pos,
                (|v: &mut SkinnedVertex| v.pos[1] = f32::NAN) as fn(&mut SkinnedVertex),
            ),
            (VertexField::Normal, |v: &mut SkinnedVertex| {
                v.normal[2] = f32::INFINITY
            }),
            (VertexField::Uv, |v: &mut SkinnedVertex| v.uv[0] = f32::NAN),
            (VertexField::Weight, |v: &mut SkinnedVertex| {
                v.weights[3] = f32::NAN
            }),
        ] {
            let mut mesh = root_rigid_vertex();
            mutate(&mut mesh[0]);
            let axis = match field {
                VertexField::Pos => 1,
                VertexField::Normal => 2,
                VertexField::Uv => 0,
                VertexField::Weight => 3,
            };
            assert_eq!(
                SkinAsset::admit(skeleton.clone(), mesh, clip.clone()),
                Err(SkinAdmissionError::NonFiniteVertex {
                    vertex: 0,
                    field,
                    axis,
                }),
                "the {field:?} component refuses"
            );
        }

        // Negative weight — the glTF weight law.
        let mut weighted = root_rigid_vertex();
        weighted[0].joints = [0, 1, 0, 0];
        weighted[0].weights = [0.5, -0.5, 0.0, 0.0];
        assert_eq!(
            SkinAsset::admit(skeleton, weighted, clip),
            Err(SkinAdmissionError::NegativeWeight { vertex: 0, slot: 1 })
        );
    }

    /// THE FA-05 CEILING BOUNDARY SHAPES (the round-2 review's RED
    /// tests): the mesh at exactly 65,536 vertices ADMITS and one
    /// past refuses typed; the clip at exactly 4,096 keyframes
    /// ADMITS and one past refuses typed — the boundary and the
    /// canonical source form's decode share the one bound, so an
    /// admitted asset never encodes to bytes its own decoder
    /// refuses.
    #[test]
    fn the_mesh_and_timeline_ceilings_admit_at_and_refuse_past() {
        let skeleton = SkeletonAsset::new(&crate::humanoid_skeleton()).unwrap();
        let clip = ClipAsset::from_compat(&crate::walk_clip()).unwrap();
        let vertex = || SkinnedVertex {
            pos: [0.0, 1.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
            joints: [0, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        // The mesh at the ceiling admits.
        let at_ceiling: Vec<SkinnedVertex> =
            (0..MAX_SKIN_MESH_VERTICES).map(|_| vertex()).collect();
        assert_eq!(at_ceiling.len(), MAX_SKIN_MESH_VERTICES);
        assert!(SkinAsset::admit(skeleton.clone(), at_ceiling, clip.clone()).is_ok());
        // One past refuses typed.
        let mut over = Vec::with_capacity(MAX_SKIN_MESH_VERTICES + 1);
        over.extend((0..MAX_SKIN_MESH_VERTICES).map(|_| vertex()));
        over.push(vertex());
        assert_eq!(
            SkinAsset::admit(skeleton.clone(), over, clip.clone()),
            Err(SkinAdmissionError::TooManyVertices {
                count: MAX_SKIN_MESH_VERTICES + 1,
                bound: MAX_SKIN_MESH_VERTICES,
            })
        );

        // The timeline at the ceiling admits (the animation core's
        // own 4096-key long-track domain rides the boundary's bound
        // exactly); one past refuses typed.
        let keyframe = |i: usize| {
            humanoid_keyframe(i as f32 / (MAX_SKIN_CLIP_KEYFRAMES as f32 + 1.0), |_| {
                rest_joint()
            })
        };
        let at_ceiling: Vec<_> = (0..MAX_SKIN_CLIP_KEYFRAMES).map(keyframe).collect();
        assert_eq!(at_ceiling.len(), MAX_SKIN_CLIP_KEYFRAMES);
        let at_ceiling =
            ClipAsset::new(1.0, at_ceiling).expect("the core admits the at-ceiling track");
        assert!(SkinAsset::admit(skeleton.clone(), vec![vertex()], at_ceiling.clone()).is_ok());
        let mut over: Vec<_> = (0..MAX_SKIN_CLIP_KEYFRAMES).map(keyframe).collect();
        over.push(keyframe(MAX_SKIN_CLIP_KEYFRAMES));
        let over = ClipAsset::new(1.0, over).expect("the core itself stays unbounded");
        assert_eq!(
            SkinAsset::admit(skeleton, vec![vertex()], over),
            Err(SkinAdmissionError::TooManyKeyframes {
                keyframes: MAX_SKIN_CLIP_KEYFRAMES + 1,
                bound: MAX_SKIN_CLIP_KEYFRAMES,
            })
        );
    }

    /// Zero-weight influence slots are not consulted — a huge joint
    /// index under a zero weight admits and skins (the skinning
    /// core's documented IEEE-exact skip, identical at this
    /// boundary), while the SAME index under a nonzero weight
    /// refuses.
    #[test]
    fn zero_weight_slots_are_not_consulted() {
        let skeleton = SkeletonAsset::new(&crate::humanoid_skeleton()).unwrap();
        let clip = ClipAsset::from_compat(&crate::walk_clip()).unwrap();
        let mut mesh = root_rigid_vertex();
        mesh[0].joints = [u32::MAX, 0, 999, 0];
        mesh[0].weights = [0.0, 1.0, 0.0, 0.0];
        let skin =
            SkinAsset::admit(skeleton, mesh, clip).expect("zero-weight slots are unconsulted");
        // And it skins through the bounded-palette oracle: at the
        // walk clip's keyframe 0 the pelvis carries Δy = −0.02, so
        // the rigid root vertex [0, 1, 0] skins to [0, 0.98, 0] —
        // the authored position under the posed root translation,
        // whatever the UNREAD zero-weight slots carry (the pure
        // translation leaves the normal untouched).
        let mut scratch = SkinEvalScratch::new(skin.joint_count());
        let mut block = PoseBlock::default();
        skin.evaluate_block_into(0.0, &mut scratch, &mut block)
            .expect("the walked block is finite");
        let (pos, normal) = skin_vertex_on_palette(&skin.mesh()[0], &block);
        assert_eq!(
            pos,
            [0.0, 0.98, 0.0],
            "the posed root translation moves the rigid vertex exactly"
        );
        assert_eq!(normal, [0.0, 1.0, 0.0]);
    }

    /// THE COMPATIBILITY DIGEST BRIDGE: the boundary's oracle digest
    /// over the humanoid fixture and the admitted walk clip equals
    /// [`crate::pose_sequence_digest`] — the compatibility sampler's
    /// own cross-platform pin — at the same grid. The boundary rides
    /// the #220 forms, so it rides their proven bit-identity.
    #[test]
    fn the_boundary_rides_the_compatibility_digest() {
        let skeleton = SkeletonAsset::new(&crate::humanoid_skeleton()).unwrap();
        let clip = ClipAsset::from_compat(&crate::walk_clip()).unwrap();
        let skin = SkinAsset::admit(skeleton, root_rigid_vertex(), clip).unwrap();
        for samples in [16usize, 64, 220] {
            assert_eq!(
                skin.pose_block_digest(samples),
                crate::pose_sequence_digest(
                    &crate::walk_clip(),
                    &crate::humanoid_skeleton(),
                    samples
                ),
                "the boundary's oracle digest equals the compatibility pin at {samples} samples"
            );
        }
    }

    /// The evaluated BLOCK is the compatibility trio's array,
    /// bit-for-bit (the block form adds only the copy and the gate).
    #[test]
    fn the_block_form_is_the_compatibility_trio() {
        let skeleton = SkeletonAsset::new(&crate::humanoid_skeleton()).unwrap();
        let clip = ClipAsset::from_compat(&crate::walk_clip()).unwrap();
        let skin = SkinAsset::admit(skeleton, root_rigid_vertex(), clip).unwrap();
        let mut scratch = SkinEvalScratch::new(skin.joint_count());
        let mut block = PoseBlock::default();
        for t in [0.0f32, 0.1375, 0.55, 0.75, 0.9625, 1.05] {
            skin.evaluate_block_into(t, &mut scratch, &mut block)
                .expect("the walk fixture's blocks are finite");
            let pose = crate::sample_pose(&crate::walk_clip(), t);
            let worlds = crate::compose_joint_matrices(&crate::humanoid_skeleton(), &pose);
            let expected = crate::skin_matrices(&worlds, &crate::humanoid_skeleton());
            assert_eq!(
                block, expected,
                "t={t}: the block is the compatibility trio's array"
            );
        }
    }

    /// THE PRE-UPLOAD GATE — the #220 disclosed stacked-extreme
    /// compose boundary, made typed: a multi-joint rig whose PARENT
    /// AND CHILD both carry +f32::MAX translations composes to a
    /// non-finite world in `matrix_multiply_4x4` (`MAX + MAX = inf`,
    /// #220's measured disclosure). Every component is FINITE at
    /// admission (finiteness, not magnitude, is the parts' law), so
    /// the asset admits — and the EVALUATION refuses, naming the
    /// first non-finite coefficient, before any byte could upload.
    #[test]
    fn evaluation_gates_the_stacked_extreme_compose_boundary() {
        let skeleton = SkeletonAsset::new(&crate::humanoid_skeleton()).unwrap();
        let max = f32::MAX;
        // Pelvis (the root) and torso (its child) both at +MAX on
        // the y axis: the torso's world translation is
        // MAX + MAX = inf.
        let clip = ClipAsset::new(
            1.0,
            vec![
                humanoid_keyframe(0.0, |joint| JointPose {
                    delta_pos: if joint == 0 || joint == 1 {
                        [0.0, max, 0.0]
                    } else {
                        [0.0; 3]
                    },
                    delta_turns: [0; 3],
                }),
                humanoid_keyframe(0.5, |_| rest_joint()),
            ],
        )
        .expect("finite keys at representable times admit — admission checks finiteness");
        let skin = SkinAsset::admit(skeleton, root_rigid_vertex(), clip)
            .expect("every component is finite: the stacked-extreme rig admits");
        let mut scratch = SkinEvalScratch::new(skin.joint_count());
        let mut block = PoseBlock::default();
        // Before the overflow key: the ordinary interpolation is
        // finite (FA-17's fallback holds the sampled pose finite
        // between the keys; only the ACCUMULATION overflows).
        skin.evaluate_block_into(0.25, &mut scratch, &mut block)
            .expect("the midpoint samples finite poses (FA-17)");
        // At the overflow key: the torso's world composes to a
        // non-finite matrix — the gate refuses, the caller's block
        // is untouched. (MEASURED: the multiply's pinned operation
        // order surfaces the overflow at COLUMN 0 first — the
        // parent's MAX-scale translation enters every product
        // column through the homogeneous row — so the refusal names
        // column 0, not the translation column.)
        let sentinel = [[[9.9f32; 4]; 4]; HUMANOID_JOINTS];
        block = sentinel;
        let refusal = skin
            .evaluate_block_into(0.0, &mut scratch, &mut block)
            .expect_err("the stacked-extreme world must refuse before upload");
        assert_eq!(refusal.time, 0.0);
        assert_eq!(refusal.joint, 1, "the torso carries the overflowed world");
        assert_eq!(
            refusal.col, 0,
            "the multiply's first non-finite coefficient"
        );
        assert_eq!(block, sentinel, "the refusal leaves the block untouched");
        // The pelvis (joint 0, MAX alone, no stacking) stays finite:
        // the gate names the FIRST non-finite joint, not the family.
        let message = refusal.to_string();
        assert!(
            message.contains("joint 1"),
            "the refusal names the joint: {message}"
        );
    }

    /// The smooth-weight half of the fixture spec's allowed weights:
    /// a two-influence blend admits, and the CPU oracle skins it as
    /// the fixed-order weighted sum of the two rigid oracle answers
    /// (the linearity pin — the blend is computed through the same
    /// equation the rigid answers rode, in the same order).
    #[test]
    fn smooth_weights_skin_as_the_weighted_sum_of_rigid_answers() {
        let skeleton = SkeletonAsset::new(&crate::humanoid_skeleton()).unwrap();
        let clip = ClipAsset::from_compat(&crate::walk_clip()).unwrap();
        let blend = SkinnedVertex {
            pos: [0.0, 1.3, 0.1],
            normal: [0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
            joints: [1, 3, 0, 0],
            weights: [0.5, 0.5, 0.0, 0.0],
        };
        let rigid_a = SkinnedVertex {
            joints: [1, 1, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
            ..blend
        };
        let rigid_b = SkinnedVertex {
            joints: [3, 3, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
            ..blend
        };
        let skin = SkinAsset::admit(skeleton, vec![blend, rigid_a, rigid_b], clip)
            .expect("the smooth blend admits");
        let mut scratch = SkinEvalScratch::new(skin.joint_count());
        let mut block = PoseBlock::default();
        skin.evaluate_block_into(0.55, &mut scratch, &mut block)
            .expect("the walk fixture's block is finite");
        let (blended, _) = skin_vertex_on_palette(&skin.mesh()[0], &block);
        let (a, _) = skin_vertex_on_palette(&skin.mesh()[1], &block);
        let (b, _) = skin_vertex_on_palette(&skin.mesh()[2], &block);
        for axis in 0..3 {
            assert_eq!(
                blended[axis].to_bits(),
                (0.5f32 * a[axis] + 0.5f32 * b[axis]).to_bits(),
                "axis {axis}: the blend is the fixed-order weighted sum of the rigid answers"
            );
        }
        // At the TRUE rest block (the engine's cached rest — the
        // all-zero pose, bit-exact identity skin per joint) the
        // convex blend returns the authored position exactly: the
        // rest-identity proof extended over smooth weights.
        let rest = crate::rest_pose_block();
        let (rest_pos, _) = skin_vertex_on_palette(&skin.mesh()[0], &rest);
        assert_eq!(rest_pos, [0.0, 1.3, 0.1]);
    }
}
