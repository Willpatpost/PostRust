//! The admitted skeletal-asset model (project-review R8, "admit
//! skeletal assets once and retain their bind data"): the OWNED
//! representation the compatibility [`crate::Clip`] shape could not
//! express — a clip that borrows `&'static [Keyframe]` cannot hold a
//! normally owned runtime asset, and the fixed 11-joint arrays admit
//! no other rig. Everything here is admitted AT CREATION (fallible
//! constructors returning typed refusals) and retained afterward:
//!
//! - **[`crate::asset::SkeletonAsset`]** — an owned joint hierarchy with per-skeleton
//!   joint counts (bounded by [`crate::asset::MAX_PALETTE_JOINTS`]) and its
//!   inverse-bind data computed ONCE at admission (or IMPORTED as
//!   finite full matrices — a rotated bind pose, the DCC-authored
//!   case where bind ≠ rest). Every instance and every evaluation
//!   batch shares the one retained bind. Topology admission requires
//!   parent-before-child; [`crate::asset::SkeletonAsset::import_sorted`] sorts and
//!   remaps a valid acyclic hierarchy that does not carry the order,
//!   and every cycle is rejected.
//! - **[`crate::asset::ClipAsset`]** — an owned keyframe track. Admission demands a
//!   positive finite duration, finite and strictly increasing key
//!   times (first exactly 0.0, last before the duration), matching
//!   non-empty pose lengths and finite transforms. The sampler
//!   brackets keys by BINARY SEARCH (`partition_point`) — the
//!   long-track answer to the audit's linear key scan, PROFILED
//!   before the choice (release, through the two public samplers,
//!   2048 queries x 100 reps): at the fixture's 8 keys the linear
//!   scan is marginally FASTER (~0.9x — the compatibility sampler
//!   keeps its scan, byte-identity), parity at 64 keys, the binary
//!   search wins 1.9x at 512 keys and 10.9x at 4096 (the raw
//!   bracket-search microbench: ~102x at 4096, ~536x at 32768 —
//!   the interpolation cost dilutes the ratio inside the full
//!   sampler; the bracket is the term that scales with the track
//!   length).
//! - **[`crate::asset::SkeletalArena`]** — the transient asset arena — assets live in
//!   normally owned runtime storage for a caller-scoped lifetime and
//!   release wholesale at drop or individually by handle. Released
//!   slots are reclaimed through a LIFO free list with per-slot
//!   generations, so reuse is bounded and every stale handle refuses.
//! - **[`crate::asset::humanoid_admitted_rig`]** — the process-retained admitted
//!   fixture rig (the deterministic 11-joint compatibility shape,
//!   validated through the same admission gate at first use) that
//!   the live corner path borrows instead of reconstructing the
//!   skeleton and its inverse bind once per evaluation batch.
//!
//! # THE PALETTE BOUNDARY (documented for G4/G7 coordination)
//! The renderer's skinned shader indexes the pose palette with a
//! fixed 11-matrix stride (`base = pose_index * 11` in
//! `shaders/core/skinning.wgsl`) and its upload carve is sized by
//! [`crate::POSE_STRIDE`] — the COMPATIBILITY shape this crate must
//! keep byte-identical. The per-instance base OFFSET plumbing
//! already exists in that shader; what is fixed is the stride. This
//! module therefore exposes, per admitted skeleton, the
//! [`crate::asset::SkeletonAsset::joint_count`], [`crate::asset::SkeletonAsset::pose_block_stride`]
//! and [`crate::asset::pack_pose_block`] the renderer needs to adopt variable
//! strides LATER, plus the `*_into` crowd forms of the evaluation trio
//! ([`crate::asset::compose_joint_worlds_into`] /
//! [`crate::asset::skin_matrices_admitted_into`] /
//! [`crate::asset::pack_pose_block_into`] — CORE-05's caller-owned-buffer
//! discipline, the `sample_into` precedent) a per-tick crowd loop
//! composes through; adopting them is renderer-side palette-layout
//! work that coordinates with the G4/G7 program plan and is
//! deliberately NOT done here. Until then, skeletons that want to
//! ride the shipped GPU path must use the 11-joint compatibility
//! shape; the CPU oracles in this module already serve any admitted
//! count.
//!
//! # DETERMINISM CONTRACT (unchanged)
//! The asset path computes through the SAME fixed-order primitives
//! the compatibility surface pins — `crate::compose_local_matrix`,
//! `crate::matrix_multiply_4x4`, `crate::skin_vertex_core` and
//! the shared per-joint interpolation — so an admitted
//! (skeleton, clip) pair over the humanoid fixture reproduces the
//! compatibility digests bit for bit (pinned by the tests below).
//! FA-17's finite translation fallback rides INSIDE that shared
//! interpolation: it engages only where the ordinary lerp was
//! already non-finite (opposite-sign extremes whose difference
//! overflows), so every finite sample — and with it every digest
//! pin — is unchanged.

use crate::{BIND_CONSTRUCTIONS, Joint, JointPose, SKIN_EVALUATIONS};
use std::sync::OnceLock;

/// The palette bound: the maximum joint count an admitted skeleton
/// can carry. Bounds the per-block byte stride
/// ([`SkeletonAsset::pose_block_stride`] ≤ 64 · 64 = 4096 B) so a
/// variable-stride palette keeps a bounded footprint; the shipped
/// GPU path uses the fixed 11-joint compatibility shape (see the
/// module docs' palette boundary).
pub const MAX_PALETTE_JOINTS: usize = 64;

/// One column-major `mat4x4<f32>`'s upload size — 16 f32, 4 B each
/// (the unit of [`crate::POSE_STRIDE`] and of every pose block this
/// module packs).
pub const JOINT_MATRIX_BYTES: usize = 64;

/// The typed skeleton-admission refusal (R8: malformed topology is
/// rejected at creation, never silently composed).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SkeletonAdmissionError {
    /// No joints at all — an asset with nothing to bind.
    Empty,
    /// More joints than the palette bound allows.
    TooManyJoints {
        /// The requested joint count.
        count: usize,
        /// The bound ([`MAX_PALETTE_JOINTS`]).
        bound: usize,
    },
    /// A parent index outside the skeleton (the joint it names does
    /// not exist).
    ParentOutOfBounds {
        /// The offending joint's index.
        joint: usize,
        /// The parent index it named.
        parent: usize,
    },
    /// A parent at or after its child — the documented
    /// parent-before-child order violation (also every cycle in a
    /// finite parent graph, and the audit's parent-1 joint-0
    /// witness). Use [`SkeletonAsset::import_sorted`] for a valid
    /// hierarchy that does not carry the order.
    ParentAfterChild {
        /// The offending joint's index.
        joint: usize,
        /// The parent index it named.
        parent: usize,
    },
    /// A cycle the topological import could not order.
    Cycle {
        /// The first joint the emission stuck on (a cycle member).
        joint: usize,
    },
    /// A non-finite pivot component.
    NonFinitePivot {
        /// The offending joint's index.
        joint: usize,
        /// The offending axis.
        axis: usize,
    },
    /// Imported inverse binds whose count does not match the joints.
    BindCountMismatch {
        /// The admitted joint count.
        joints: usize,
        /// The bind matrices supplied.
        binds: usize,
    },
    /// A non-finite imported inverse-bind coefficient.
    NonFiniteBind {
        /// The offending joint's index.
        joint: usize,
        /// The offending matrix column.
        col: usize,
        /// The offending matrix row.
        row: usize,
    },
}

/// The typed clip-admission refusal (R8: malformed timelines are
/// rejected at creation; the compatibility sampler's zero-duration
/// nonfinite hazard becomes a refusal here).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClipAdmissionError {
    /// A duration that is not positive (zero included — the audit's
    /// witness B input).
    NonPositiveDuration {
        /// The duration supplied.
        duration: f32,
    },
    /// A duration that is not finite (NaN or infinite).
    NonFiniteDuration {
        /// The duration supplied.
        duration: f32,
    },
    /// No keyframes at all.
    Empty,
    /// A keyframe whose pose array is empty — a clip that poses no
    /// joints.
    NoJointPoses,
    /// A keyframe whose pose length differs from the first
    /// keyframe's (the track's self-declared joint count).
    PoseLengthMismatch {
        /// The offending keyframe's index.
        keyframe: usize,
        /// The track's joint count (from keyframe 0).
        expected: usize,
        /// The length this keyframe carried.
        got: usize,
    },
    /// A non-finite keyframe time.
    NonFiniteTime {
        /// The offending keyframe's index.
        keyframe: usize,
    },
    /// A keyframe time that does not strictly increase (equal or
    /// regressing — the wrap interpolation divides by these
    /// differences).
    NonIncreasingTime {
        /// The offending keyframe's index.
        keyframe: usize,
        /// The previous keyframe's time.
        prev: f32,
        /// The offending time.
        time: f32,
    },
    /// The first keyframe is not at time 0.0 (the sampler's domain
    /// starts at the loop origin).
    FirstTimeNotZero {
        /// The time the first keyframe carried.
        time: f32,
    },
    /// The last keyframe is at or after the duration (the wrap
    /// bracket `last → first` would divide by a non-positive
    /// remainder).
    LastTimeNotBeforeDuration {
        /// The last keyframe's time.
        time: f32,
        /// The clip duration.
        duration: f32,
    },
    /// A non-finite pose translation component.
    NonFiniteDeltaPos {
        /// The offending keyframe's index.
        keyframe: usize,
        /// The offending joint's index.
        joint: usize,
        /// The offending axis.
        axis: usize,
    },
}

/// One keyframe in an admitted clip: a time in seconds and the full
/// pose at that time (the owned twin of [`crate::Keyframe`], with a
/// per-skeleton pose length instead of the fixed 11-joint array).
#[derive(Debug, Clone, PartialEq)]
pub struct AssetKeyframe {
    /// Time in seconds; the track admission pins the sequence
    /// finite, strictly increasing, first at 0.0, last < duration.
    pub time: f32,
    /// The full joint pose at this keyframe (length = the track's
    /// joint count, every transform finite).
    pub pose: Vec<JointPose>,
}

/// An admitted skeletal clip: the duration and the owned keyframe
/// track, admitted once at [`ClipAsset::new`] and sampled through
/// the binary-search bracket (see the module docs' profiling note).
#[derive(Debug, Clone, PartialEq)]
pub struct ClipAsset {
    duration: f32,
    keyframes: Vec<AssetKeyframe>,
    joint_count: usize,
}

impl ClipAsset {
    /// Admits the clip: positive finite duration; non-empty
    /// keyframes; every pose the same non-zero length with finite
    /// transforms; finite, strictly increasing times with the first
    /// exactly 0.0 and the last before the duration.
    pub fn new(duration: f32, keyframes: Vec<AssetKeyframe>) -> Result<Self, ClipAdmissionError> {
        if !duration.is_finite() {
            return Err(ClipAdmissionError::NonFiniteDuration { duration });
        }
        if duration <= 0.0 {
            return Err(ClipAdmissionError::NonPositiveDuration { duration });
        }
        let Some(first) = keyframes.first() else {
            return Err(ClipAdmissionError::Empty);
        };
        if first.pose.is_empty() {
            return Err(ClipAdmissionError::NoJointPoses);
        }
        let joint_count = first.pose.len();
        for (idx, keyframe) in keyframes.iter().enumerate() {
            if keyframe.pose.len() != joint_count {
                return Err(ClipAdmissionError::PoseLengthMismatch {
                    keyframe: idx,
                    expected: joint_count,
                    got: keyframe.pose.len(),
                });
            }
            if !keyframe.time.is_finite() {
                return Err(ClipAdmissionError::NonFiniteTime { keyframe: idx });
            }
            if idx == 0 {
                if keyframe.time != 0.0 {
                    return Err(ClipAdmissionError::FirstTimeNotZero {
                        time: keyframe.time,
                    });
                }
            } else if keyframe.time <= keyframes[idx - 1].time {
                return Err(ClipAdmissionError::NonIncreasingTime {
                    keyframe: idx,
                    prev: keyframes[idx - 1].time,
                    time: keyframe.time,
                });
            }
            for (joint, joint_pose) in keyframe.pose.iter().enumerate() {
                for axis in 0..3 {
                    if !joint_pose.delta_pos[axis].is_finite() {
                        return Err(ClipAdmissionError::NonFiniteDeltaPos {
                            keyframe: idx,
                            joint,
                            axis,
                        });
                    }
                }
            }
        }
        let last = keyframes[keyframes.len() - 1].time;
        if last >= duration {
            return Err(ClipAdmissionError::LastTimeNotBeforeDuration {
                time: last,
                duration,
            });
        }
        Ok(ClipAsset {
            duration,
            keyframes,
            joint_count,
        })
    }

    /// Admits the OWNED twin of a compatibility [`crate::Clip`] (the
    /// shipped fixtures admit — the bridge the retained-rig path and
    /// the digest-equivalence tests ride).
    pub fn from_compat(clip: &crate::Clip) -> Result<Self, ClipAdmissionError> {
        let keyframes = clip
            .keyframes
            .iter()
            .map(|kf| AssetKeyframe {
                time: kf.time,
                pose: kf.pose.to_vec(),
            })
            .collect();
        Self::new(clip.duration, keyframes)
    }

    /// The admitted duration (positive finite, by construction).
    pub fn duration(&self) -> f32 {
        self.duration
    }

    /// The admitted keyframes (finite, strictly increasing, first at
    /// 0.0, last < duration — by construction).
    pub fn keyframes(&self) -> &[AssetKeyframe] {
        &self.keyframes
    }

    /// The track's joint count (every keyframe's pose length).
    pub fn joint_count(&self) -> usize {
        self.joint_count
    }

    /// Samples the pose at time t (modulo the admitted duration)
    /// into the CALLER'S buffer — cleared and refilled to the joint
    /// count, capacity retained (zero allocation after the first
    /// sample). TOTAL: a non-finite t returns the rest pose; the
    /// duration is positive finite by admission. The bracket is the
    /// BINARY SEARCH (module docs) with the same fixed interpolation
    /// core the compatibility sampler pins — including FA-17's
    /// finite translation fallback: extreme opposite-sign keys
    /// (whose difference overflows f32) sample their authored values
    /// bit-exactly at the keys and finite convex combinations
    /// between them, while every previously-finite sample keeps its
    /// ordinary bits (the fallback engages only on a non-finite
    /// ordinary result).
    pub fn sample_into(&self, t: f32, out: &mut Vec<JointPose>) {
        out.clear();
        out.resize(
            self.joint_count,
            JointPose {
                delta_pos: [0.0; 3],
                delta_turns: [0; 3],
            },
        );
        // The totality seam (the compatibility sampler's own guard,
        // mirrored): a non-finite sample time returns rest.
        if !t.is_finite() {
            return;
        }
        let t = t.rem_euclid(self.duration);
        let n = self.keyframes.len();
        if n == 1 {
            out.copy_from_slice(&self.keyframes[0].pose);
            return;
        }
        // The binary-search bracket: the count of keyframes at or
        // before t. For an admitted timeline this selects the SAME
        // pair the linear scan selects (t >= kf[i].time && t <
        // kf[i+1].time; t at/after the last wraps last → first).
        let at_or_before = self.keyframes.partition_point(|kf| kf.time <= t);
        let (t0_idx, t1_idx) = match at_or_before {
            0 => (0, 1), // unreachable for admitted timelines (first is 0.0, t >= 0)
            count if count == n => (n - 1, 0),
            count => (count - 1, count),
        };
        let kf0 = &self.keyframes[t0_idx];
        let kf1 = &self.keyframes[t1_idx];
        let t0 = kf0.time;
        let t1 = kf1.time;
        let alpha = if t1_idx == 0 && t0_idx == n - 1 {
            // Wrap case: t1 is first, t0 is last.
            (t - t0) / (self.duration - t0)
        } else {
            (t - t0) / (t1 - t0)
        };
        // Defensive totality: admitted timelines always land alpha in
        // [0, 1]; clamp keeps the unreachable arithmetic honest.
        let alpha = alpha.clamp(0.0, 1.0);
        for (joint, out_joint) in out.iter_mut().enumerate() {
            *out_joint = crate::interpolate_joint_pose(&kf0.pose[joint], &kf1.pose[joint], alpha);
        }
    }

    /// The allocating convenience form of [`ClipAsset::sample_into`].
    pub fn sample(&self, t: f32) -> Vec<JointPose> {
        let mut out = Vec::new();
        self.sample_into(t, &mut out);
        out
    }
}

/// An admitted skeleton: the owned joint hierarchy (per-skeleton
/// joint count, parent-before-child, finite pivots, within the
/// palette bound) PLUS the retained inverse-bind data — computed
/// from the rest chain at admission (the [`crate::SkinBind`] math)
/// or IMPORTED as finite full matrices (a rotated bind pose). One
/// admitted skeleton serves every instance and every evaluation
/// batch: the bind data is constructed exactly once, here.
///
/// VALUE EQUALITY (the round-2 review's LOW, restored to the base
/// semantics): two skeletons are equal when their JOINTS and their
/// RETAINED MATRICES are equal — a computed bind and an imported
/// copy of the same matrices are the same VALUE. The bind
/// PROVENANCE ([`Self::binds_imported`]) is deliberately excluded
/// from equality: it is canonical-form metadata (what the source
/// encode writes), not value identity, and the base tree's derived
/// equality never saw it.
#[derive(Debug, Clone)]
pub struct SkeletonAsset {
    joints: Vec<Joint>,
    inv_bind: Vec<[[f32; 4]; 4]>,
    /// Whether the retained binds were IMPORTED (the DCC-authored
    /// case) rather than computed from the rest chain — the
    /// provenance a canonical source form encodes so an
    /// imported-bind asset round-trips to the SAME matrices (R4-1b's
    /// skin source form is the first consumer). Excluded from
    /// [`PartialEq`] (see the struct doc).
    binds_imported: bool,
}

/// The base semantics, spelled: joints and matrices — the
/// provenance excluded (see the struct doc).
impl PartialEq for SkeletonAsset {
    fn eq(&self, other: &Self) -> bool {
        self.joints == other.joints && self.inv_bind == other.inv_bind
    }
}

impl SkeletonAsset {
    /// Admits the skeleton in PARENT-BEFORE-CHILD order (the
    /// documented invariant the compatibility composer enforces):
    /// non-empty, within [`MAX_PALETTE_JOINTS`], every parent
    /// in-bounds and strictly before its child (which rejects every
    /// cycle), every pivot finite. The inverse binds are computed
    /// from the rest chain at admission — the same fixed operation
    /// order as [`crate::SkinBind::from_skeleton`], so the humanoid
    /// fixture's digests carry over bit for bit.
    pub fn new(joints: &[Joint]) -> Result<Self, SkeletonAdmissionError> {
        validate_topology(joints)?;
        Ok(Self {
            joints: joints.to_vec(),
            inv_bind: computed_inverse_binds(joints),
            binds_imported: false,
        })
    }

    /// Admits the skeleton with IMPORTED inverse binds — finite full
    /// 4x4 matrices, one per joint (the DCC-authored case where the
    /// bind pose is not the evaluation rest pose, e.g. a rotated
    /// bind). The topology checks are the same as
    /// [`SkeletonAsset::new`]; the bind data is the caller's, used
    /// as-is by every skin evaluation that borrows this asset.
    pub fn with_inverse_binds(
        joints: &[Joint],
        inv_bind: &[[[f32; 4]; 4]],
    ) -> Result<Self, SkeletonAdmissionError> {
        validate_topology(joints)?;
        if inv_bind.len() != joints.len() {
            return Err(SkeletonAdmissionError::BindCountMismatch {
                joints: joints.len(),
                binds: inv_bind.len(),
            });
        }
        for (joint, matrix) in inv_bind.iter().enumerate() {
            for (col, column) in matrix.iter().enumerate() {
                for (row, &coeff) in column.iter().enumerate() {
                    if !coeff.is_finite() {
                        return Err(SkeletonAdmissionError::NonFiniteBind { joint, col, row });
                    }
                }
            }
        }
        BIND_CONSTRUCTIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(Self {
            joints: joints.to_vec(),
            inv_bind: inv_bind.to_vec(),
            binds_imported: true,
        })
    }

    /// Imports a valid hierarchy that does NOT carry the
    /// parent-before-child order: validates bounds, finiteness and
    /// ACYCLICITY, then emits the topological parent-before-child
    /// order and remaps every parent index to it. Returns the
    /// admitted asset plus the emission order `order[k] = old
    /// index of the joint now at position k` — a clip authored
    /// against the import order samples its old joint `order[k]`
    /// at the asset's position `k`.
    pub fn import_sorted(joints: &[Joint]) -> Result<(Self, Vec<usize>), SkeletonAdmissionError> {
        // The order-independent checks first.
        if joints.is_empty() {
            return Err(SkeletonAdmissionError::Empty);
        }
        if joints.len() > MAX_PALETTE_JOINTS {
            return Err(SkeletonAdmissionError::TooManyJoints {
                count: joints.len(),
                bound: MAX_PALETTE_JOINTS,
            });
        }
        for (idx, joint) in joints.iter().enumerate() {
            if let Some(parent) = joint.parent
                && parent >= joints.len()
            {
                return Err(SkeletonAdmissionError::ParentOutOfBounds { joint: idx, parent });
            }
            for axis in 0..3 {
                if !joint.pivot[axis].is_finite() {
                    return Err(SkeletonAdmissionError::NonFinitePivot { joint: idx, axis });
                }
            }
        }
        // The topological emission: repeatedly take any unemitted
        // joint whose parent is emitted (or absent). A full pass
        // that emits nothing means every remaining joint waits on a
        // parent that is itself waiting — a cycle.
        let mut emitted = vec![false; joints.len()];
        let mut order: Vec<usize> = Vec::with_capacity(joints.len());
        while order.len() < joints.len() {
            let mut progressed = false;
            for (idx, joint) in joints.iter().enumerate() {
                if emitted[idx] {
                    continue;
                }
                let ready = match joint.parent {
                    None => true,
                    Some(parent) => emitted[parent],
                };
                if ready {
                    emitted[idx] = true;
                    order.push(idx);
                    progressed = true;
                }
            }
            if !progressed {
                let stuck = (0..joints.len())
                    .find(|&idx| !emitted[idx])
                    .expect("an unemitted joint remains");
                return Err(SkeletonAdmissionError::Cycle { joint: stuck });
            }
        }
        // Remap: new_index[old] and the parent translation.
        let mut new_index = vec![0usize; joints.len()];
        for (new, &old) in order.iter().enumerate() {
            new_index[old] = new;
        }
        let mut sorted: Vec<Joint> = Vec::with_capacity(joints.len());
        for &old in &order {
            let mut joint = joints[old];
            if let Some(parent) = joint.parent {
                joint.parent = Some(new_index[parent]);
            }
            sorted.push(joint);
        }
        // The sorted hierarchy satisfies validate_topology by
        // construction; compute its retained binds BEFORE the move.
        validate_topology(&sorted).expect("the topological order satisfies admission");
        let inv_bind = computed_inverse_binds(&sorted);
        Ok((
            Self {
                joints: sorted,
                inv_bind,
                binds_imported: false,
            },
            order,
        ))
    }

    /// The admitted joint count (>= 1, <= [`MAX_PALETTE_JOINTS`]).
    pub fn joint_count(&self) -> usize {
        self.joints.len()
    }

    /// The admitted joints (parent-before-child, finite pivots).
    pub fn joints(&self) -> &[Joint] {
        &self.joints
    }

    /// The retained inverse-bind matrices — computed at admission
    /// or imported — shared by every skin evaluation that borrows
    /// this asset (R8: "admit once and retain the bind data").
    pub fn inverse_binds(&self) -> &[[[f32; 4]; 4]] {
        &self.inv_bind
    }

    /// Whether the retained binds were IMPORTED (the DCC-authored
    /// case) rather than computed from the rest chain — the
    /// provenance a canonical source form encodes so an
    /// imported-bind asset round-trips to the SAME matrices (the
    /// R4-1b skin source form is the first consumer).
    pub fn binds_imported(&self) -> bool {
        self.binds_imported
    }

    /// This skeleton's pose-block byte stride:
    /// `joint_count · [`JOINT_MATRIX_BYTES`]` — the variable-stride
    /// data the renderer's palette would adopt (see the module docs'
    /// palette boundary; the shipped GPU path stays 11-joint).
    pub fn pose_block_stride(&self) -> usize {
        self.joints.len() * JOINT_MATRIX_BYTES
    }
}

/// The topology admission shared by [`SkeletonAsset::new`] and
/// **[`SkeletonAsset::with_inverse_binds`]** — non-empty, within the
/// palette bound, parents in-bounds AND strictly before their child
/// (which rejects self-parents, forward references and every cycle
/// in a finite parent graph), pivots finite.
fn validate_topology(joints: &[Joint]) -> Result<(), SkeletonAdmissionError> {
    if joints.is_empty() {
        return Err(SkeletonAdmissionError::Empty);
    }
    if joints.len() > MAX_PALETTE_JOINTS {
        return Err(SkeletonAdmissionError::TooManyJoints {
            count: joints.len(),
            bound: MAX_PALETTE_JOINTS,
        });
    }
    for (idx, joint) in joints.iter().enumerate() {
        if let Some(parent) = joint.parent {
            if parent >= joints.len() {
                return Err(SkeletonAdmissionError::ParentOutOfBounds { joint: idx, parent });
            }
            if parent >= idx {
                return Err(SkeletonAdmissionError::ParentAfterChild { joint: idx, parent });
            }
        }
        for axis in 0..3 {
            if !joint.pivot[axis].is_finite() {
                return Err(SkeletonAdmissionError::NonFinitePivot { joint: idx, axis });
            }
        }
    }
    Ok(())
}

/// The retained inverse binds computed from the rest chain — the
/// SAME fixed operation order as [`crate::SkinBind::from_skeleton`]
/// (compose the all-zero pose, take each rest world's translation,
/// build translate(-bind_world)), so the fixture digests carry over
/// bit for bit. Counts one bind construction (the R8 audit seam).
fn computed_inverse_binds(joints: &[Joint]) -> Vec<[[f32; 4]; 4]> {
    BIND_CONSTRUCTIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let rest = vec![
        JointPose {
            delta_pos: [0.0; 3],
            delta_turns: [0; 3],
        };
        joints.len()
    ];
    // The rest pose is built at the skeleton's own joint count, so
    // the typed length refusal is unreachable here by construction
    // (the messaged-expect pattern the module's own admission
    // internals use).
    let worlds = compose_worlds_slice(joints, &rest)
        .expect("the rest pose is built at the skeleton's own joint count");
    worlds
        .iter()
        .map(|world| {
            crate::compose_transform_matrix(
                [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                [-world[3][0], -world[3][1], -world[3][2]],
            )
        })
        .collect()
}

/// The typed composition-length refusal (CORE-11, nov29audit): a
/// pose or world-matrices slice whose length does not match the
/// skeleton's admitted joint count — previously an assert-panic at
/// the private composition core, now a typed refusal at every pub
/// surface (the house law: typed refusals over panics). THE PRICED
/// ARMS (recorded per the lane brief): (a) THIS typed refusal —
/// fail-closed, the malformed slice composes NOTHING and the
/// caller's buffer is left untouched; the workspace census shows
/// zero out-of-crate callers of the four pub surfaces, so the
/// ripple is confined to this module's own fixtures; (b) the
/// `*_into`-resize alternative — the `into` forms would silently
/// truncate or zero-pad the slice to the joint count and compose
/// the normalized shape: REFUSED as fail-open (a wrong-length
/// caller would get plausible-looking garbage with no signal —
/// exactly the silent-corruption class the admission disciplines
/// exist to close), and it offers nothing the typed arm lacks (the
/// buffer-resize allocation discipline is already the `_into`
/// forms' own). Arm (a) taken.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PoseLengthMismatch {
    /// A pose slice whose length is not the admitted joint count
    /// (the compose surfaces).
    Pose {
        /// The skeleton's admitted joint count.
        expected: usize,
        /// The pose slice's length.
        observed: usize,
    },
    /// A world-matrices slice whose length is not the admitted joint
    /// count (the skin surfaces).
    Worlds {
        /// The skeleton's admitted joint count.
        expected: usize,
        /// The world-matrices slice's length.
        observed: usize,
    },
}

/// The slice-based parent-before-child world walk (the admitted
/// asset path's twin of the fixed-11 [`crate::compose_joint_matrices`]
/// loop — the SAME per-joint primitives in the SAME order, so the
/// outputs are bit-identical for the same hierarchy; admission, not
/// a runtime check, guarantees parent < idx here). The `_into` core
/// writes into the CALLER'S buffer — cleared and refilled to the
/// joint count, capacity retained (the [`ClipAsset::sample_into`]
/// discipline) — so a crowd tick's per-character world composition
/// allocates nothing after the first call (CORE-05). A pose whose
/// length is not the joint count refuses typed
/// [`PoseLengthMismatch::Pose`] BEFORE any mutation — the caller's
/// buffer is left untouched (CORE-11).
fn compose_worlds_slice_into(
    joints: &[Joint],
    pose: &[JointPose],
    out: &mut Vec<[[f32; 4]; 4]>,
) -> Result<(), PoseLengthMismatch> {
    if pose.len() != joints.len() {
        return Err(PoseLengthMismatch::Pose {
            expected: joints.len(),
            observed: pose.len(),
        });
    }
    out.clear();
    out.resize(joints.len(), [[0.0; 4]; 4]);
    for (idx, joint) in joints.iter().enumerate() {
        let local = crate::compose_local_matrix(joints, joint, &pose[idx]);
        match joint.parent {
            // The filler is never read before it is overwritten:
            // admission guarantees parent < idx, and the root arm
            // writes the slot outright.
            Some(parent) => out[idx] = crate::matrix_multiply_4x4(out[parent], local),
            None => out[idx] = local,
        }
    }
    Ok(())
}

/// The allocating form of [`compose_worlds_slice_into`] — the
/// admission-time bind computation's one-shot convenience (computed
/// binds are built once per skeleton, never per tick).
fn compose_worlds_slice(
    joints: &[Joint],
    pose: &[JointPose],
) -> Result<Vec<[[f32; 4]; 4]>, PoseLengthMismatch> {
    let mut out = Vec::with_capacity(joints.len());
    compose_worlds_slice_into(joints, pose, &mut out)?;
    Ok(out)
}

/// Composes the joint world matrices for an admitted skeleton's
/// pose into the CALLER'S buffer — cleared and refilled to the
/// joint count, capacity retained, zero allocation after the first
/// call (the [`ClipAsset::sample_into`] discipline): the per-tick
/// crowd form (CORE-05). Bit-identical to the allocating
/// [`compose_joint_worlds`] and through it to the compatibility
/// composer over the same hierarchy. A pose whose length is not
/// the admitted joint count refuses typed
/// [`PoseLengthMismatch::Pose`] before any mutation — the buffer
/// is left untouched, nothing is composed (CORE-11, nov29audit:
/// previously an assert-panic).
pub fn compose_joint_worlds_into(
    skeleton: &SkeletonAsset,
    pose: &[JointPose],
    out: &mut Vec<[[f32; 4]; 4]>,
) -> Result<(), PoseLengthMismatch> {
    compose_worlds_slice_into(&skeleton.joints, pose, out)
}

/// Composes the joint world matrices for an admitted skeleton's
/// pose (the asset path; bit-identical to the compatibility composer
/// over the same hierarchy — see the private `compose_worlds_slice`).
/// The allocating convenience form of [`compose_joint_worlds_into`].
/// A pose whose length is not the admitted joint count refuses typed
/// [`PoseLengthMismatch::Pose`] (CORE-11, nov29audit: previously an
/// assert-panic).
pub fn compose_joint_worlds(
    skeleton: &SkeletonAsset,
    pose: &[JointPose],
) -> Result<Vec<[[f32; 4]; 4]>, PoseLengthMismatch> {
    compose_worlds_slice(&skeleton.joints, pose)
}

/// Computes the skin matrices `M_j = J_j · inv_bind_j` from an
/// admitted skeleton's RETAINED bind data (computed or imported at
/// admission — never reconstructed here) into the CALLER'S buffer —
/// cleared and refilled, capacity retained, zero allocation after
/// the first call (the [`ClipAsset::sample_into`] discipline): the
/// per-tick crowd form (CORE-05). Counts one skin evaluation (the
/// R8 per-character audit seam — the twin counts exactly what the
/// allocating form counted, one per call). A world-matrices slice
/// whose length is not the admitted joint count refuses typed
/// [`PoseLengthMismatch::Worlds`] before any mutation — the buffer
/// is left untouched, nothing is skinned (CORE-11, nov29audit:
/// previously an assert-panic).
pub fn skin_matrices_admitted_into(
    joint_worlds: &[[[f32; 4]; 4]],
    skeleton: &SkeletonAsset,
    out: &mut Vec<[[f32; 4]; 4]>,
) -> Result<(), PoseLengthMismatch> {
    if joint_worlds.len() != skeleton.joints.len() {
        return Err(PoseLengthMismatch::Worlds {
            expected: skeleton.joints.len(),
            observed: joint_worlds.len(),
        });
    }
    SKIN_EVALUATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    out.clear();
    out.extend(
        joint_worlds
            .iter()
            .zip(skeleton.inv_bind.iter())
            .map(|(world, inv)| crate::matrix_multiply_4x4(*world, *inv)),
    );
    Ok(())
}

/// Computes the skin matrices from an admitted skeleton's RETAINED
/// bind data through the allocating convenience form of
/// [`skin_matrices_admitted_into`] (one fresh buffer per call). A
/// world-matrices slice whose length is not the admitted joint
/// count refuses typed [`PoseLengthMismatch::Worlds`] (CORE-11,
/// nov29audit: previously an assert-panic).
pub fn skin_matrices_admitted(
    joint_worlds: &[[[f32; 4]; 4]],
    skeleton: &SkeletonAsset,
) -> Result<Vec<[[f32; 4]; 4]>, PoseLengthMismatch> {
    let mut out = Vec::new();
    skin_matrices_admitted_into(joint_worlds, skeleton, &mut out)?;
    Ok(out)
}

/// Packs a pose block into the CALLER'S byte buffer — cleared and
/// refilled, capacity retained, zero allocation after the first
/// call (the [`ClipAsset::sample_into`] discipline): the per-tick
/// crowd form (CORE-05).
///
/// One column-major f32-bits little-endian matrix per joint, joint
/// order 0..n, the SAME fixed field order as
/// [`crate::pack_pose_bytes`] (the variable-count twin —
/// `joint_count · `[`JOINT_MATRIX_BYTES`]` bytes).
pub fn pack_pose_block_into(mats: &[[[f32; 4]; 4]], out: &mut Vec<u8>) {
    out.clear();
    for mat in mats.iter() {
        for col in mat.iter() {
            for &f in col.iter() {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
    }
}

/// Packs a pose block into bytes through the allocating convenience
/// form of [`pack_pose_block_into`] (one fresh buffer per call):
/// one column-major f32-bits little-endian matrix per joint, joint
/// order 0..n, the SAME fixed field order as [`crate::pack_pose_bytes`]
/// (the variable-count twin — `joint_count · `[`JOINT_MATRIX_BYTES`]`
/// bytes).
pub fn pack_pose_block(mats: &[[[f32; 4]; 4]]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(mats.len() * JOINT_MATRIX_BYTES);
    pack_pose_block_into(mats, &mut bytes);
    bytes
}

/// The CPU skinning oracle over a bounded palette of ANY admitted
/// joint count (the [`crate::skin_vertex`] equation — ONE core,
/// `crate::skin_vertex_core`). The vertex's weighted joint indices
/// must lie inside the palette (the bounded-palette contract);
/// zero-weight indices are not consulted, matching the core.
pub fn skin_vertex_on_palette(
    vertex: &crate::SkinnedVertex,
    mats: &[[[f32; 4]; 4]],
) -> ([f32; 3], [f32; 3]) {
    for i in 0..4 {
        if vertex.weights[i] != 0.0 {
            assert!(
                (vertex.joints[i] as usize) < mats.len(),
                "joint index {} outside the palette bound {} — the bounded-palette contract (R8)",
                vertex.joints[i],
                mats.len()
            );
        }
    }
    crate::skin_vertex_core(vertex, mats)
}

/// The admitted, process-retained humanoid rig (R8's "admit once and
/// retain" for the shipped fixture): the deterministic 11-joint
/// compatibility skeleton, validated through the SAME admission gate
/// as any imported skeleton at first use, with its inverse-bind data
/// computed ONCE and shared by every instance and every evaluation
/// batch for the process lifetime. The live corner path borrows this
/// rig instead of reconstructing the skeleton and its bind per
/// batch (the audit's corner_demo/corner_routes trace); the bind is
/// bit-identical to [`crate::SkinBind::from_skeleton`] over the same
/// skeleton (the same fixed operation order).
pub struct HumanoidRig {
    /// The admitted fixture skeleton (the compatibility shape:
    /// exactly [`crate::HUMANOID_JOINTS`] joints, parent-before-child).
    pub skeleton: [Joint; crate::HUMANOID_JOINTS],
    /// The retained inverse-bind data (bit-identical to
    /// [`crate::SkinBind::from_skeleton`] over `skeleton`).
    pub bind: crate::SkinBind,
}

static HUMANOID_RIG: OnceLock<HumanoidRig> = OnceLock::new();

/// The process-retained admitted humanoid rig (see
/// [`HumanoidRig`]): constructed at first use — the fixture passes
/// its own admission gate (a fixture regression is loud) — and
/// returned by reference forever after. Pointer-comparing the
/// result across evaluation batches proves the retention.
pub fn humanoid_admitted_rig() -> &'static HumanoidRig {
    HUMANOID_RIG.get_or_init(|| {
        let skeleton = crate::humanoid_skeleton();
        validate_topology(&skeleton)
            .expect("the humanoid fixture passes the skeleton admission gate");
        HumanoidRig {
            bind: crate::SkinBind::from_skeleton(&skeleton),
            skeleton,
        }
    })
}

/// The process-local arena identity carried by every handle. It is
/// NOT a deterministic product value: handles are transient,
/// non-serializable capabilities, and the identity never enters
/// asset bytes, poses, saves or fingerprints. Its only job is to make
/// a handle from another arena a typed refusal instead of a silent
/// alias (two arenas' first slots share index and generation).
static NEXT_ARENA_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

fn next_arena_id() -> usize {
    // A compare-exchange loop rather than `fetch_update`: the latter
    // is deprecated in the pinned toolchain, and the workspace MSRV
    // (1.91) predates its `try_update` rename.
    let mut id = NEXT_ARENA_ID.load(std::sync::atomic::Ordering::Relaxed);
    loop {
        let next = id.checked_add(1).expect("arena identity space exhausted");
        match NEXT_ARENA_ID.compare_exchange_weak(
            id,
            next,
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
        ) {
            Ok(_) => return id,
            Err(actual) => id = actual,
        }
    }
}

/// The generation-safe handle payload shared by the two public
/// handle types: the issuing arena, the slot index, and the
/// generation the handle names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ArenaHandle {
    arena: usize,
    index: u32,
    generation: u32,
}

/// An opaque, generation-safe handle to a skeleton owned by a
/// [`SkeletalArena`]. Handles are transient capabilities, not
/// serializable data: the issuing arena's identity is part of the
/// handle, so a handle from another arena refuses, and a slot reused
/// after release refuses every older generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SkeletonHandle(ArenaHandle);

impl SkeletonHandle {
    /// The slot index within the issuing arena. Stable across reuse;
    /// the generation is what distinguishes successive occupants.
    pub const fn slot(self) -> u32 {
        self.0.index
    }

    /// The generation this handle names.
    pub const fn generation(self) -> u32 {
        self.0.generation
    }
}

/// An opaque, generation-safe handle to a clip owned by a
/// [`SkeletalArena`] (the clip twin of [`SkeletonHandle`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClipHandle(ArenaHandle);

impl ClipHandle {
    /// The slot index within the issuing arena.
    pub const fn slot(self) -> u32 {
        self.0.index
    }

    /// The generation this handle names.
    pub const fn generation(self) -> u32 {
        self.0.generation
    }
}

/// A slot-reuse admission failure: the arena refused to mint a
/// handle rather than risk aliasing a stale one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaExhausted {
    /// The slot's generation counter is exhausted. Reusing it would
    /// wrap onto an older generation, so the slot is retired.
    GenerationExhausted,
    /// The slot index space (or its backing allocation) is
    /// exhausted; no new slot can be represented.
    SlotSpaceExhausted,
}

/// The combined admission refusal for [`SkeletalArena::admit_skeleton`]
/// / [`SkeletalArena::admit_clip`]: the payload's own admission gate,
/// or the arena's slot store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaAdmitError<E> {
    /// The asset itself was refused by its admission gate.
    Admission(E),
    /// The asset admitted, but no generation-safe slot could be
    /// assigned.
    Exhausted(ArenaExhausted),
}

/// A typed runtime-release refusal. Every variant is fail-closed:
/// the arena and its other handles are unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaReleaseError {
    /// The handle was issued by a different arena.
    ForeignArena,
    /// The handle names a slot this arena never allocated.
    UnknownSlot,
    /// The slot has been reused since this handle was issued; the
    /// handle's generation is stale.
    StaleHandle,
    /// The slot is empty and its generation still matches: the same
    /// handle was already released (double release).
    AlreadyReleased,
}

#[derive(Debug)]
struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

/// The bounded slot store behind both arena halves: a slot vector
/// whose released indices ride a LIFO free list, so a fixed live set
/// retains a fixed slot high-water and lookup is one indexed access.
/// Generations make reuse safe; the free list never holds a slot
/// twice because every release validates the handle first.
#[derive(Debug)]
struct SlotMap<T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    live: usize,
}

impl<T> SlotMap<T> {
    const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            live: 0,
        }
    }

    /// Places `value` in a reused or fresh slot and returns its
    /// (index, generation). A reused slot's generation is bumped
    /// BEFORE the value becomes visible, so every older handle is
    /// stale before any caller can observe the new occupant.
    fn insert(&mut self, value: T) -> Result<(u32, u32), ArenaExhausted> {
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            debug_assert!(
                slot.value.is_none(),
                "a free-list slot must be empty before reuse"
            );
            let Some(generation) = slot.generation.checked_add(1) else {
                // Retire the slot: leave it empty and off the free
                // list forever. Wrapping would alias a stale handle.
                return Err(ArenaExhausted::GenerationExhausted);
            };
            slot.generation = generation;
            slot.value = Some(value);
            self.live += 1;
            return Ok((index, generation));
        }
        let index =
            u32::try_from(self.slots.len()).map_err(|_| ArenaExhausted::SlotSpaceExhausted)?;
        self.slots
            .try_reserve(1)
            .map_err(|_| ArenaExhausted::SlotSpaceExhausted)?;
        // The slot's eventual release must be infallible: reserve
        // capacity for EVERY live slot's release entry now, while
        // admission can still refuse. Reserving one entry per
        // admission call is not enough — fresh admissions can outrun
        // the allocator's minimum capacity (the review's HIGH: five
        // fresh admissions, then the fifth release, broke the old
        // one-entry reserve).
        let release_entries = self.free.len() + self.live + 1;
        self.free
            .try_reserve(release_entries)
            .map_err(|_| ArenaExhausted::SlotSpaceExhausted)?;
        self.slots.push(Slot {
            generation: 1,
            value: Some(value),
        });
        self.live += 1;
        debug_assert!(
            self.free.capacity() >= self.free.len() + self.live,
            "free-list capacity must cover every live slot's release"
        );
        Ok((index, 1))
    }

    fn get(&self, index: u32, generation: u32) -> Option<&T> {
        let slot = self.slots.get(index as usize)?;
        if slot.generation != generation {
            return None;
        }
        slot.value.as_ref()
    }

    fn release(&mut self, index: u32, generation: u32) -> Result<(), ArenaReleaseError> {
        let slot = self
            .slots
            .get_mut(index as usize)
            .ok_or(ArenaReleaseError::UnknownSlot)?;
        if slot.generation != generation {
            return Err(ArenaReleaseError::StaleHandle);
        }
        if slot.value.is_none() {
            return Err(ArenaReleaseError::AlreadyReleased);
        }
        // `insert` reserved this slot's free-list entry before the
        // slot could become live, so the push cannot allocate. The
        // assertion precedes the mutations: a capacity-invariant
        // violation must never leave a release half-applied.
        debug_assert!(
            self.free.capacity() >= self.free.len() + self.live,
            "free-list capacity must cover every live slot's release"
        );
        slot.value = None;
        self.live -= 1;
        self.free.push(index);
        Ok(())
    }

    fn len(&self) -> usize {
        self.live
    }
}

/// A transient arena for admitted skeletal assets (R8's
/// asset-lifetime acceptance shape): owns skeletons and clips in
/// NORMALLY OWNED runtime storage for a caller-scoped lifetime — no
/// `'static` borrow anywhere, the compatibility clip's constraint —
/// and releases wholesale at drop, or individually by handle
/// ([`SkeletalArena::release_skeleton`] /
/// [`SkeletalArena::release_clip`] — the handle dies, the asset's
/// memory frees, every other handle stays valid).
///
/// SLOTS AND GENERATIONS (FA-08). Released slots are reclaimed
/// through a LIFO free list, so a fixed live set retains a bounded
/// slot high-water instead of one slot per admission. Every handle
/// carries its slot's generation: reuse bumps the generation before
/// publishing the new occupant, so every stale handle refuses even
/// after reuse. Handles also carry the arena's process-local
/// identity, so a handle from another arena refuses instead of
/// aliasing the same slot/generation. Release is a typed,
/// fail-closed operation ([`ArenaReleaseError`]): foreign arena,
/// unknown slot, stale generation, and double release are distinct
/// refusals, and a failed release never mutates the arena.
#[derive(Debug)]
pub struct SkeletalArena {
    id: usize,
    skeletons: SlotMap<SkeletonAsset>,
    clips: SlotMap<ClipAsset>,
}

impl Default for SkeletalArena {
    fn default() -> Self {
        Self::new()
    }
}

impl SkeletalArena {
    /// An empty arena with a fresh process-local identity.
    pub fn new() -> Self {
        Self {
            id: next_arena_id(),
            skeletons: SlotMap::new(),
            clips: SlotMap::new(),
        }
    }

    /// Admits a skeleton from raw joints (the same admission as
    /// [`SkeletonAsset::new`]) and returns its handle.
    pub fn admit_skeleton(
        &mut self,
        joints: &[Joint],
    ) -> Result<SkeletonHandle, ArenaAdmitError<SkeletonAdmissionError>> {
        let asset = SkeletonAsset::new(joints).map_err(ArenaAdmitError::Admission)?;
        self.adopt_skeleton(asset)
            .map_err(ArenaAdmitError::Exhausted)
    }

    /// Takes an already-admitted skeleton into ownership.
    pub fn adopt_skeleton(
        &mut self,
        asset: SkeletonAsset,
    ) -> Result<SkeletonHandle, ArenaExhausted> {
        let (index, generation) = self.skeletons.insert(asset)?;
        Ok(SkeletonHandle(ArenaHandle {
            arena: self.id,
            index,
            generation,
        }))
    }

    /// Admits a clip from raw track data (the same admission as
    /// [`ClipAsset::new`]) and returns its handle.
    pub fn admit_clip(
        &mut self,
        duration: f32,
        keyframes: Vec<AssetKeyframe>,
    ) -> Result<ClipHandle, ArenaAdmitError<ClipAdmissionError>> {
        let asset = ClipAsset::new(duration, keyframes).map_err(ArenaAdmitError::Admission)?;
        self.adopt_clip(asset).map_err(ArenaAdmitError::Exhausted)
    }

    /// Takes an already-admitted clip into ownership.
    pub fn adopt_clip(&mut self, asset: ClipAsset) -> Result<ClipHandle, ArenaExhausted> {
        let (index, generation) = self.clips.insert(asset)?;
        Ok(ClipHandle(ArenaHandle {
            arena: self.id,
            index,
            generation,
        }))
    }

    /// The skeleton at `handle`, or `None` if the handle is foreign,
    /// unknown, stale, or its asset was released. A reused slot
    /// refuses every handle from an older generation.
    pub fn skeleton(&self, handle: SkeletonHandle) -> Option<&SkeletonAsset> {
        if handle.0.arena != self.id {
            return None;
        }
        self.skeletons.get(handle.0.index, handle.0.generation)
    }

    /// The clip at `handle`, or `None` if the handle is foreign,
    /// unknown, stale, or its asset was released.
    pub fn clip(&self, handle: ClipHandle) -> Option<&ClipAsset> {
        if handle.0.arena != self.id {
            return None;
        }
        self.clips.get(handle.0.index, handle.0.generation)
    }

    /// Runtime asset release: drops the handle's skeleton. A foreign
    /// handle, an unknown slot, a stale generation, and a double
    /// release are distinct typed refusals; a failed release leaves
    /// the arena unchanged.
    pub fn release_skeleton(&mut self, handle: SkeletonHandle) -> Result<(), ArenaReleaseError> {
        if handle.0.arena != self.id {
            return Err(ArenaReleaseError::ForeignArena);
        }
        self.skeletons.release(handle.0.index, handle.0.generation)
    }

    /// Runtime asset release: drops the handle's clip (the clip twin
    /// of [`SkeletalArena::release_skeleton`]).
    pub fn release_clip(&mut self, handle: ClipHandle) -> Result<(), ArenaReleaseError> {
        if handle.0.arena != self.id {
            return Err(ArenaReleaseError::ForeignArena);
        }
        self.clips.release(handle.0.index, handle.0.generation)
    }

    /// The number of LIVE skeleton assets (released slots excluded).
    pub fn live_skeletons(&self) -> usize {
        self.skeletons.len()
    }

    /// The number of LIVE clip assets (released slots excluded).
    pub fn live_clips(&self) -> usize {
        self.clips.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rest joint pose (the tests' zero fixture).
    fn rest_joint() -> JointPose {
        JointPose {
            delta_pos: [0.0; 3],
            delta_turns: [0; 3],
        }
    }

    /// A differently-sized 5-joint chain (NOT the humanoid's 11 —
    /// the acceptance battery's "differently sized" rig): a hip
    /// root, a chest, two arms and a leg.
    fn five_joint_skeleton() -> [Joint; 5] {
        [
            Joint {
                parent: None,
                pivot: [0.0, 1.0, 0.0],
            },
            Joint {
                parent: Some(0),
                pivot: [0.0, 1.5, 0.0],
            },
            Joint {
                parent: Some(1),
                pivot: [-0.3, 1.5, 0.0],
            },
            Joint {
                parent: Some(1),
                pivot: [0.3, 1.5, 0.0],
            },
            Joint {
                parent: Some(0),
                pivot: [0.0, 0.5, 0.0],
            },
        ]
    }

    #[test]
    fn skeleton_admission_refuses_malformed_topology() {
        // THE PARENT-1-JOINT-0 WITNESS at the admission boundary: the
        // audit caller's exact change is now a typed refusal.
        let mut skeleton = crate::humanoid_skeleton();
        skeleton[0].parent = Some(1);
        assert_eq!(
            SkeletonAsset::new(&skeleton),
            Err(SkeletonAdmissionError::ParentAfterChild {
                joint: 0,
                parent: 1
            })
        );
        // Out of bounds.
        let mut skeleton = crate::humanoid_skeleton();
        skeleton[10].parent = Some(11);
        assert_eq!(
            SkeletonAsset::new(&skeleton),
            Err(SkeletonAdmissionError::ParentOutOfBounds {
                joint: 10,
                parent: 11
            })
        );
        // Self-parent.
        let mut skeleton = crate::humanoid_skeleton();
        skeleton[5].parent = Some(5);
        assert_eq!(
            SkeletonAsset::new(&skeleton),
            Err(SkeletonAdmissionError::ParentAfterChild {
                joint: 5,
                parent: 5
            })
        );
        // Empty.
        assert_eq!(SkeletonAsset::new(&[]), Err(SkeletonAdmissionError::Empty));
        // Over the palette bound.
        let big: Vec<Joint> = (0..=MAX_PALETTE_JOINTS)
            .map(|i| Joint {
                parent: if i == 0 { None } else { Some(i - 1) },
                pivot: [0.0, i as f32, 0.0],
            })
            .collect();
        assert_eq!(
            SkeletonAsset::new(&big),
            Err(SkeletonAdmissionError::TooManyJoints {
                count: MAX_PALETTE_JOINTS + 1,
                bound: MAX_PALETTE_JOINTS,
            })
        );
        // Non-finite pivot.
        let mut skeleton = crate::humanoid_skeleton();
        skeleton[2].pivot[0] = f32::NAN;
        assert_eq!(
            SkeletonAsset::new(&skeleton),
            Err(SkeletonAdmissionError::NonFinitePivot { joint: 2, axis: 0 })
        );
        // The fixture itself admits, and so does a differently-sized
        // rig (the positive controls).
        assert!(SkeletonAsset::new(&crate::humanoid_skeleton()).is_ok());
        assert!(SkeletonAsset::new(&five_joint_skeleton()).is_ok());
    }

    #[test]
    fn import_sorted_remaps_a_parent_after_child_hierarchy() {
        // The audit caller's SHAPE (joint 0 parented to 1) as a
        // VALID acyclic hierarchy the import must accept: the root
        // simply sits at index 1.
        let joints = [
            Joint {
                parent: Some(1),
                pivot: [0.0, 1.5, 0.0],
            },
            Joint {
                parent: None,
                pivot: [0.0, 1.0, 0.0],
            },
            Joint {
                parent: Some(0),
                pivot: [-0.3, 1.5, 0.0],
            },
        ];
        let (asset, order) =
            SkeletonAsset::import_sorted(&joints).expect("a valid acyclic hierarchy sorts");
        // The root emits first; children follow in scan order.
        assert_eq!(order, vec![1, 0, 2]);
        let sorted = asset.joints();
        assert_eq!(sorted[0].parent, None);
        assert_eq!(
            sorted[1].parent,
            Some(0),
            "the chest's parent remapped to the root's NEW index"
        );
        assert_eq!(sorted[2].parent, Some(1));
        // The pivots are absolute mesh-space data: reordering
        // preserves them.
        assert_eq!(sorted[0].pivot, [0.0, 1.0, 0.0]);
        assert_eq!(sorted[1].pivot, [0.0, 1.5, 0.0]);
        assert_eq!(sorted[2].pivot, [-0.3, 1.5, 0.0]);
        // The composed rest worlds are the pure translations to the
        // SAME pivots (the rest-is-translation proof on the remapped
        // hierarchy — what the hand-written in-order twin produces).
        let rest = vec![rest_joint(); 3];
        let worlds = compose_joint_worlds(&asset, &rest)
            .expect("the rest pose is joint-count by construction");
        for (idx, world) in worlds.iter().enumerate() {
            let pivot = sorted[idx].pivot;
            for axis in 0..3 {
                assert!(
                    (world[3][axis] - pivot[axis]).abs() < 1e-6,
                    "joint {idx}: the rest world is the pivot translation"
                );
            }
            assert_eq!(world[0], [1.0, 0.0, 0.0, 0.0]);
            assert_eq!(world[1], [0.0, 1.0, 0.0, 0.0]);
            assert_eq!(world[2], [0.0, 0.0, 1.0, 0.0]);
        }
        // An already-sorted hierarchy imports as the identity order.
        let (identity, order) = SkeletonAsset::import_sorted(&crate::humanoid_skeleton()).unwrap();
        assert_eq!(order, (0..crate::HUMANOID_JOINTS).collect::<Vec<_>>());
        assert_eq!(identity.joints(), crate::humanoid_skeleton().as_slice());
    }

    #[test]
    fn import_sorted_rejects_cycles() {
        // The minimal 2-cycle.
        let two_cycle = [
            Joint {
                parent: Some(1),
                pivot: [0.0, 1.0, 0.0],
            },
            Joint {
                parent: Some(0),
                pivot: [0.0, 0.5, 0.0],
            },
        ];
        assert_eq!(
            SkeletonAsset::import_sorted(&two_cycle),
            Err(SkeletonAdmissionError::Cycle { joint: 0 })
        );
        // The self-cycle.
        let self_cycle = [Joint {
            parent: Some(0),
            pivot: [0.0, 1.0, 0.0],
        }];
        assert_eq!(
            SkeletonAsset::import_sorted(&self_cycle),
            Err(SkeletonAdmissionError::Cycle { joint: 0 })
        );
        // A cycle deeper in an otherwise-valid skeleton.
        let deep = [
            Joint {
                parent: None,
                pivot: [0.0, 1.0, 0.0],
            },
            Joint {
                parent: Some(2),
                pivot: [0.0, 0.8, 0.0],
            },
            Joint {
                parent: Some(1),
                pivot: [0.0, 0.6, 0.0],
            },
        ];
        assert_eq!(
            SkeletonAsset::import_sorted(&deep),
            Err(SkeletonAdmissionError::Cycle { joint: 1 })
        );
    }

    #[test]
    fn clip_admission_refuses_malformed_timelines() {
        let kf = |time: f32| AssetKeyframe {
            time,
            pose: vec![rest_joint(); crate::HUMANOID_JOINTS],
        };
        // THE ZERO-DURATION WITNESS at the admission boundary (the
        // audit's nonfinite 11/11 input is now a typed refusal).
        assert_eq!(
            ClipAsset::new(0.0, vec![kf(0.0), kf(0.5)]),
            Err(ClipAdmissionError::NonPositiveDuration { duration: 0.0 })
        );
        assert_eq!(
            ClipAsset::new(-1.0, vec![kf(0.0), kf(0.5)]),
            Err(ClipAdmissionError::NonPositiveDuration { duration: -1.0 })
        );
        assert_eq!(
            ClipAsset::new(f32::INFINITY, vec![kf(0.0), kf(0.5)]),
            Err(ClipAdmissionError::NonFiniteDuration {
                duration: f32::INFINITY
            })
        );
        // The NaN duration: the payload is NaN (never == under
        // PartialEq) — match the variant and check the payload.
        let nan_duration = ClipAsset::new(f32::NAN, vec![kf(0.0), kf(0.5)]).unwrap_err();
        assert!(
            matches!(nan_duration, ClipAdmissionError::NonFiniteDuration { .. }),
            "the NaN duration refuses as non-finite: {nan_duration:?}"
        );
        // No keyframes.
        assert_eq!(ClipAsset::new(1.0, vec![]), Err(ClipAdmissionError::Empty));
        // No joint poses.
        let empty_pose = AssetKeyframe {
            time: 0.0,
            pose: vec![],
        };
        assert_eq!(
            ClipAsset::new(1.0, vec![empty_pose]),
            Err(ClipAdmissionError::NoJointPoses)
        );
        // Pose length mismatch: keyframe 0 declares the short count
        // (10), keyframe 1 carries the fixture's 11.
        let mut short = kf(0.0);
        short.pose.pop();
        assert_eq!(
            ClipAsset::new(1.0, vec![short, kf(0.5)]),
            Err(ClipAdmissionError::PoseLengthMismatch {
                keyframe: 1,
                expected: crate::HUMANOID_JOINTS - 1,
                got: crate::HUMANOID_JOINTS,
            })
        );
        // Non-finite time.
        assert_eq!(
            ClipAsset::new(1.0, vec![kf(f32::NAN), kf(0.5)]),
            Err(ClipAdmissionError::NonFiniteTime { keyframe: 0 })
        );
        // Non-increasing times.
        assert_eq!(
            ClipAsset::new(1.0, vec![kf(0.0), kf(0.0)]),
            Err(ClipAdmissionError::NonIncreasingTime {
                keyframe: 1,
                prev: 0.0,
                time: 0.0,
            })
        );
        assert_eq!(
            ClipAsset::new(1.0, vec![kf(0.0), kf(0.5), kf(0.25)]),
            Err(ClipAdmissionError::NonIncreasingTime {
                keyframe: 2,
                prev: 0.5,
                time: 0.25,
            })
        );
        // First not at 0.0.
        assert_eq!(
            ClipAsset::new(1.0, vec![kf(0.1), kf(0.5)]),
            Err(ClipAdmissionError::FirstTimeNotZero { time: 0.1 })
        );
        // Last at/after the duration.
        assert_eq!(
            ClipAsset::new(1.0, vec![kf(0.0), kf(1.0)]),
            Err(ClipAdmissionError::LastTimeNotBeforeDuration {
                time: 1.0,
                duration: 1.0,
            })
        );
        assert_eq!(
            ClipAsset::new(0.4, vec![kf(0.0), kf(0.5)]),
            Err(ClipAdmissionError::LastTimeNotBeforeDuration {
                time: 0.5,
                duration: 0.4,
            })
        );
        // Non-finite pose translation.
        let mut nan_pos = kf(0.0);
        nan_pos.pose[3].delta_pos[1] = f32::NAN;
        assert_eq!(
            ClipAsset::new(1.0, vec![nan_pos, kf(0.5)]),
            Err(ClipAdmissionError::NonFiniteDeltaPos {
                keyframe: 0,
                joint: 3,
                axis: 1,
            })
        );
        // The shipped fixture admits (the positive control — the
        // bridge every digest-equivalence test rides).
        assert!(ClipAsset::from_compat(&crate::walk_clip()).is_ok());
    }

    #[test]
    fn admitted_sampling_matches_the_compatibility_sampler() {
        let compat = crate::walk_clip();
        let clip = ClipAsset::from_compat(&compat).expect("the walk clip admits");
        let mut pose = Vec::new();
        // The whole walk cycle at the zero-crossing battery's own
        // resolution, plus the wrap side and beyond-duration times.
        for i in 0..220 {
            let t = i as f32 * 1.1 / 220.0;
            clip.sample_into(t, &mut pose);
            let expected = crate::sample_pose(&compat, t);
            assert_eq!(pose.len(), crate::HUMANOID_JOINTS, "the joint count");
            assert_eq!(
                &pose[..],
                &expected[..],
                "t={t}: the binary-search bracket and the linear scan agree"
            );
        }
        for t in [0.9625, 1.05, 1.099_999, 1.1, 1.5, -0.05, 2.2] {
            clip.sample_into(t, &mut pose);
            let expected = crate::sample_pose(&compat, t);
            assert_eq!(
                &pose[..],
                &expected[..],
                "t={t}: wrap and beyond-duration agree"
            );
        }
        // The totality seam: a non-finite t is rest.
        clip.sample_into(f32::NAN, &mut pose);
        assert_eq!(
            &pose[..],
            &[crate::JointPose {
                delta_pos: [0.0; 3],
                delta_turns: [0; 3]
            }; crate::HUMANOID_JOINTS][..]
        );
    }

    /// FA-17 helpers: the adjacent representable sample times —
    /// bit-exact neighbors of a non-negative f32 (the audit's
    /// "adjacent representable times"), no libm.
    fn next_time_up(t: f32) -> f32 {
        assert!(t.is_finite() && (0.0..f32::MAX).contains(&t));
        f32::from_bits(t.to_bits() + 1)
    }

    fn next_time_down(t: f32) -> f32 {
        assert!(t.is_finite() && t > 0.0);
        f32::from_bits(t.to_bits() - 1)
    }

    /// FA-17's one-joint admitted witness: opposite-sign `f32::MAX`
    /// translation keys — the first key, the exact next key, the
    /// midpoint and the adjacent representable times all sample
    /// finite, with the authored keys bit-exact; every translation
    /// component surveyed; same-sign extremes and ordinary clips
    /// keep the ordinary pinned bits (the determinism law); the wrap
    /// interval and the arena admission path carry the same
    /// guarantees.
    #[test]
    fn admitted_extreme_clips_sample_finite_every_family() {
        let max = f32::MAX;
        let extreme_clip = |first: f32, second: f32, axis: usize| {
            let pose_at = |value: f32| JointPose {
                delta_pos: [
                    if axis == 0 { value } else { 0.0 },
                    if axis == 1 { value } else { 0.0 },
                    if axis == 2 { value } else { 0.0 },
                ],
                delta_turns: [0; 3],
            };
            ClipAsset::new(
                1.0,
                vec![
                    AssetKeyframe {
                        time: 0.0,
                        pose: vec![pose_at(first)],
                    },
                    AssetKeyframe {
                        time: 0.5,
                        pose: vec![pose_at(second)],
                    },
                ],
            )
            .expect("finite extreme keys admit — admission checks finiteness, not magnitude")
        };
        for axis in 0..3 {
            // OPPOSITE-SIGN EXTREMES: the audit's reproduced family.
            for (first, second) in [(max, -max), (-max, max)] {
                let clip = extreme_clip(first, second, axis);
                let mut pose = Vec::new();
                // The authored first key, bit-exact.
                clip.sample_into(0.0, &mut pose);
                assert_eq!(
                    pose[0].delta_pos[axis].to_bits(),
                    first.to_bits(),
                    "axis {axis}: the authored first key returns its authored value"
                );
                // The exact next key, bit-exact (the bracket shifts to
                // the wrap pair at α=0).
                clip.sample_into(0.5, &mut pose);
                assert_eq!(
                    pose[0].delta_pos[axis].to_bits(),
                    second.to_bits(),
                    "axis {axis}: the exact next key returns its authored value"
                );
                // The midpoint: finite, exactly the documented
                // two-product convex combination.
                clip.sample_into(0.25, &mut pose);
                assert!(pose[0].delta_pos[axis].is_finite());
                assert_eq!(
                    pose[0].delta_pos[axis].to_bits(),
                    ((1.0 - 0.5) * first + 0.5 * second).to_bits(),
                    "axis {axis}: the midpoint is the fallback's convex combination"
                );
                // Adjacent representable times around every witness
                // time, both sides of the bracket.
                for t in [
                    next_time_up(0.0),
                    next_time_up(0.25),
                    next_time_down(0.25),
                    next_time_down(0.5),
                    next_time_up(0.5),
                ] {
                    clip.sample_into(t, &mut pose);
                    assert!(
                        pose[0].delta_pos[axis].is_finite(),
                        "axis {axis}: t={t:e} is finite"
                    );
                }
                // The wrap interval (last → first over the duration's
                // remainder) is itself an opposite-sign interval here.
                clip.sample_into(0.75, &mut pose);
                assert!(pose[0].delta_pos[axis].is_finite(), "the wrap midpoint");
                clip.sample_into(next_time_down(1.0), &mut pose);
                assert!(
                    pose[0].delta_pos[axis].is_finite(),
                    "just inside the duration"
                );
                // t=duration wraps to the first key exactly.
                clip.sample_into(1.0, &mut pose);
                assert_eq!(pose[0].delta_pos[axis].to_bits(), first.to_bits());
                // Beyond-duration and negative times wrap the same.
                for t in [1.5f32, 2.2, -0.25] {
                    clip.sample_into(t, &mut pose);
                    assert!(pose[0].delta_pos[axis].is_finite(), "t={t:e} wraps finite");
                }
                // The untouched axes keep the ordinary zero bits.
                for other in 0..3 {
                    if other != axis {
                        clip.sample_into(0.25, &mut pose);
                        assert_eq!(
                            pose[0].delta_pos[other].to_bits(),
                            0.0f32.to_bits(),
                            "axis {other}: an ordinary component keeps its bits"
                        );
                    }
                }
                // The arena admission path carries the same exactness.
                let mut arena = SkeletalArena::new();
                let handle = arena
                    .admit_clip(
                        1.0,
                        vec![
                            AssetKeyframe {
                                time: 0.0,
                                pose: vec![clip.keyframes()[0].pose[0]],
                            },
                            AssetKeyframe {
                                time: 0.5,
                                pose: vec![clip.keyframes()[1].pose[0]],
                            },
                        ],
                    )
                    .expect("the extreme clip admits through the arena");
                let via_arena = arena.clip(handle).expect("the handle is live");
                let mut arena_pose = Vec::new();
                for t in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
                    via_arena.sample_into(t, &mut arena_pose);
                    assert!(
                        arena_pose[0].delta_pos[axis].is_finite(),
                        "t={t}: the arena-sampled pose is finite"
                    );
                }
                assert_eq!(
                    via_arena.sample(0.0)[0].delta_pos[axis].to_bits(),
                    first.to_bits(),
                    "the arena path returns the authored first key exactly"
                );
            }
            // SAME-SIGN EXTREMES + ORDINARY CLIPS: the difference never
            // overflows, the ordinary expression stays finite — the
            // fallback must not move a single bit.
            for (first, second) in [
                (max, max),
                (max, max / 2.0),
                (max / 2.0, max),
                (-max, -max),
                (-max, -max / 2.0),
                (-max / 2.0, -max),
                (1.5, -2.5),
            ] {
                let clip = extreme_clip(first, second, axis);
                let ordinary = |t: f32| {
                    let t = t.rem_euclid(1.0);
                    if t < 0.5 {
                        first + (second - first) * (t / 0.5)
                    } else {
                        second + (first - second) * ((t - 0.5) / (1.0 - 0.5))
                    }
                };
                let mut pose = Vec::new();
                for t in [
                    0.0,
                    next_time_up(0.0),
                    0.125,
                    0.25,
                    0.375,
                    next_time_down(0.5),
                    0.5,
                    0.75,
                    next_time_down(1.0),
                    1.0,
                    1.5,
                    -0.25,
                ] {
                    clip.sample_into(t, &mut pose);
                    assert_eq!(
                        pose[0].delta_pos[axis].to_bits(),
                        ordinary(t).to_bits(),
                        "axis {axis} first={first:e} second={second:e} t={t:e}: ordinary bits"
                    );
                }
            }
        }
    }

    /// FA-17 (review rounds): α reaches EXACTLY 1.0 inside brackets
    /// of ADMITTED timelines too, under f32 rounding — by two
    /// routes. This one is the WRAP bracket's double tie: duration
    /// 3.0, last key `0.5 − 2^−23`, sampled at the representable
    /// below the duration, where `t − t_last` and `duration −
    /// t_last` land on the ties below and above 2.5 and BOTH round
    /// to 2.5 (ties-to-even), so the sampler's α is exactly
    /// `2.5/2.5 = 1.0`. The other route is the INTERIOR bracket of a
    /// three-or-more-key clip (the reviewer's t0=0.001/t1=0.003
    /// construction rides the admitted surface verbatim as interior
    /// keys — refused only as the FIRST key, by `FirstTimeNotZero`;
    /// pinned by the interior twin test below). The FIRST bracket
    /// alone cannot produce α=1 (admission pins its t0 at exactly
    /// 0.0, making both subtractions exact and the quotient strictly
    /// below 1) — every other bracket rounds. Here the final-add
    /// overflow family (`p0 = 2^126 − 2^103` with `p1 = f32::MAX`,
    /// whose ordinary expression rounds to +inf at α=1) returns the
    /// wrap target — the FIRST key's authored value — bit-exactly
    /// through the fallback, on the admitted sampler.
    #[test]
    fn admitted_alpha_one_returns_the_exact_next_key_finitely() {
        let duration = 3.0f32;
        let t_last = 0.5f32 - 2.0f32.powi(-23);
        let t = next_time_down(duration);
        // The construction, verified through the sampler's own wrap
        // arithmetic: both subtractions land on the ties around 2.5
        // and round to it, so α is exactly 1.0.
        assert_eq!(t - t_last, 2.5f32);
        assert_eq!(duration - t_last, 2.5f32);
        assert_eq!((t - t_last) / (duration - t_last), 1.0);
        let max = f32::MAX;
        let tie_low = f32::from_bits(0x7e7ffffe); // 2^126 − 2^103
        // The wrap pair at α=1 interpolates last → first: p0 is the
        // LAST key's value, p1 the FIRST key's.
        for (last_value, first_value) in [(max, -max), (-max, max), (tie_low, max)] {
            let clip = ClipAsset::new(
                duration,
                vec![
                    AssetKeyframe {
                        time: 0.0,
                        pose: vec![JointPose {
                            delta_pos: [first_value, 0.0, 0.0],
                            delta_turns: [0; 3],
                        }],
                    },
                    AssetKeyframe {
                        time: t_last,
                        pose: vec![JointPose {
                            delta_pos: [last_value, 0.0, 0.0],
                            delta_turns: [0; 3],
                        }],
                    },
                ],
            )
            .expect("finite keys at representable times admit");
            let mut pose = Vec::new();
            clip.sample_into(t, &mut pose);
            assert_eq!(
                pose[0].delta_pos[0].to_bits(),
                first_value.to_bits(),
                "last={last_value:e}: α=1 returns the wrap target (the first key) exactly"
            );
        }
    }

    /// FA-17 (review round 2): the admitted surface's INTERIOR α=1
    /// route — the confirmation's counterexample to round 1's
    /// "only the wrap bracket" claim. A three-key admitted clip
    /// (first key exactly 0.0 as admission demands; the interior
    /// pair at t0=0.001, t1=0.003 — the reviewer's construction
    /// riding the admitted surface verbatim as interior keys),
    /// sampled at the representable below t1: the partition-point
    /// bracket is the interior pair (1, 2), and both subtractions
    /// tie-round-to-even to 0x3b03126e, so the sampler's α is
    /// exactly 1.0. The final-add overflow family (and the
    /// opposite-sign family) return the exact next key through the
    /// fallback — RED-able with the fallback disabled like every
    /// other α=1 witness.
    #[test]
    fn admitted_interior_alpha_one_returns_the_exact_next_key_finitely() {
        let (t0, t1) = (0.001f32, 0.003f32);
        let t = next_time_down(t1);
        // The construction, verified through the sampler's own
        // bracket arithmetic: both subtractions round to the same
        // f32, so α is exactly 1.0.
        assert_eq!(
            (t - t0).to_bits(),
            (t1 - t0).to_bits(),
            "the confirmation's construction: equal rounded subtractions"
        );
        assert_eq!((t - t0) / (t1 - t0), 1.0);
        let max = f32::MAX;
        let tie_low = f32::from_bits(0x7e7ffffe); // 2^126 − 2^103
        for (first, second) in [(max, -max), (-max, max), (tie_low, max)] {
            // Key 0 (exactly 0.0, never consulted by this bracket)
            // carries a distinct ordinary value so a wrong bracket
            // fails loudly.
            let clip = ClipAsset::new(
                1.0,
                vec![
                    AssetKeyframe {
                        time: 0.0,
                        pose: vec![JointPose {
                            delta_pos: [42.0, 0.0, 0.0],
                            delta_turns: [0; 3],
                        }],
                    },
                    AssetKeyframe {
                        time: t0,
                        pose: vec![JointPose {
                            delta_pos: [first, 0.0, 0.0],
                            delta_turns: [0; 3],
                        }],
                    },
                    AssetKeyframe {
                        time: t1,
                        pose: vec![JointPose {
                            delta_pos: [second, 0.0, 0.0],
                            delta_turns: [0; 3],
                        }],
                    },
                ],
            )
            .expect("the three-key interior clip admits");
            let mut pose = Vec::new();
            clip.sample_into(t, &mut pose);
            assert_eq!(
                pose[0].delta_pos[0].to_bits(),
                second.to_bits(),
                "first={first:e}: interior α=1 returns the exact next key"
            );
        }
    }

    /// FA-17's proof chain (the finite-output claim R4-1b's skinning
    /// work leans on): the finite extreme poses actually SURVIVE pose
    /// packing and the CPU skinning oracle — sample → joint worlds →
    /// skin matrices → packed pose block (every LE f32 coefficient
    /// finite) → skinned vertex position and normal finite, at every
    /// witness time of the one-joint extreme clip, on every
    /// translation component.
    #[test]
    fn extreme_poses_survive_packing_and_the_cpu_skinning_oracle() {
        let max = f32::MAX;
        let skeleton = SkeletonAsset::new(&[Joint {
            parent: None,
            pivot: [0.0, 1.0, 0.0],
        }])
        .expect("one joint admits");
        let mut pose = Vec::new();
        let mut worlds = Vec::new();
        let mut skins = Vec::new();
        let mut block = Vec::new();
        for axis in 0..3 {
            for (first, second) in [(max, -max), (-max, max), (max, max)] {
                let pose_at = |value: f32| JointPose {
                    delta_pos: [
                        if axis == 0 { value } else { 0.0 },
                        if axis == 1 { value } else { 0.0 },
                        if axis == 2 { value } else { 0.0 },
                    ],
                    delta_turns: [0; 3],
                };
                let clip = ClipAsset::new(
                    1.0,
                    vec![
                        AssetKeyframe {
                            time: 0.0,
                            pose: vec![pose_at(first)],
                        },
                        AssetKeyframe {
                            time: 0.5,
                            pose: vec![pose_at(second)],
                        },
                    ],
                )
                .expect("the extreme clip admits");
                for t in [
                    0.0,
                    next_time_up(0.0),
                    0.25,
                    next_time_down(0.25),
                    0.5,
                    next_time_up(0.5),
                    0.75,
                    next_time_down(1.0),
                ] {
                    clip.sample_into(t, &mut pose);
                    assert!(
                        pose[0].delta_pos.iter().all(|d| d.is_finite()),
                        "axis {axis} t={t}: the sampled pose is finite"
                    );
                    compose_joint_worlds_into(&skeleton, &pose, &mut worlds)
                        .expect("the pose is joint-count by construction");
                    assert!(
                        worlds[0]
                            .iter()
                            .all(|col| col.iter().all(|f| f.is_finite())),
                        "axis {axis} t={t}: the joint world is finite"
                    );
                    skin_matrices_admitted_into(&worlds, &skeleton, &mut skins)
                        .expect("the worlds are joint-count by construction");
                    assert!(
                        skins[0].iter().all(|col| col.iter().all(|f| f.is_finite())),
                        "axis {axis} t={t}: the skin matrix is finite"
                    );
                    pack_pose_block_into(&skins, &mut block);
                    assert_eq!(
                        block.len(),
                        JOINT_MATRIX_BYTES,
                        "one joint packs one matrix"
                    );
                    for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
                        let f = f32::from_le_bytes(*chunk);
                        assert!(
                            f.is_finite(),
                            "axis {axis} t={t}: packed coefficient {i} is finite"
                        );
                    }
                    // The CPU skinning oracle over the same matrices.
                    let vertex = crate::SkinnedVertex {
                        pos: [0.5, 1.0, 0.5],
                        normal: [0.0, 1.0, 0.0],
                        uv: [0.0, 0.0],
                        joints: [0, 0, 0, 0],
                        weights: [1.0, 0.0, 0.0, 0.0],
                    };
                    let (skinned_pos, skinned_normal) = skin_vertex_on_palette(&vertex, &skins);
                    assert!(
                        skinned_pos.iter().all(|f| f.is_finite()),
                        "axis {axis} t={t}: the skinned position is finite"
                    );
                    assert!(
                        skinned_normal.iter().all(|f| f.is_finite()),
                        "axis {axis} t={t}: the skinned normal is finite"
                    );
                }
            }
        }
    }

    #[test]
    fn long_tracks_sample_exact_through_the_binary_search() {
        // A 4096-key track — the long-track domain the profiling
        // motivated the binary search for (at this length the linear
        // scan costs ~102x more per bracket).
        const N: usize = 4096;
        let keyframes: Vec<AssetKeyframe> = (0..N)
            .map(|i| AssetKeyframe {
                time: i as f32 / N as f32,
                pose: vec![
                    JointPose {
                        delta_pos: [0.0, i as f32, 0.0],
                        delta_turns: [(i % 1000) as i16, 0, 0],
                    },
                    rest_joint(),
                ],
            })
            .collect();
        let clip = ClipAsset::new(1.0, keyframes).expect("the long track admits");
        assert_eq!(clip.joint_count(), 2);
        let mut pose = Vec::new();
        // Exact at keyframes (alpha lands on exactly 0.0 — the same
        // authored t expression).
        for &i in &[0usize, 1, 7, 100, 2048, 4095] {
            let t = i as f32 / N as f32;
            clip.sample_into(t, &mut pose);
            assert_eq!(pose[0].delta_pos[1], i as f32, "keyframe {i} exact");
            assert_eq!(pose[0].delta_turns[0], (i % 1000) as i16);
        }
        // Between keyframes 2048 and 2049: finite, between the two.
        clip.sample_into(2048.5 / N as f32, &mut pose);
        let y = pose[0].delta_pos[1];
        assert!(y > 2048.0 && y < 2049.0, "the midpoint interpolates: {y}");
        assert!(pose[0].delta_pos.iter().all(|d| d.is_finite()));
        // The wrap side (t at/after the last keyframe) stays finite
        // and inside the authored envelope.
        clip.sample_into(0.999_999, &mut pose);
        assert!(pose[0].delta_pos[1] < 4096.0);
    }

    #[test]
    fn sample_into_reuses_the_callers_buffer() {
        let clip = ClipAsset::from_compat(&crate::walk_clip()).unwrap();
        let mut pose = Vec::new();
        clip.sample_into(0.0, &mut pose);
        let capacity = pose.capacity();
        assert!(capacity >= crate::HUMANOID_JOINTS);
        for i in 1..64 {
            clip.sample_into(i as f32 * 1.1 / 64.0, &mut pose);
            assert_eq!(pose.len(), crate::HUMANOID_JOINTS);
        }
        assert_eq!(
            pose.capacity(),
            capacity,
            "no reallocation across samples (the crowd loop's zero-allocation discipline)"
        );
    }

    #[test]
    fn computed_binds_preserve_the_rest_identity_on_the_asset_path() {
        // The rest-identity proof on a DIFFERENTLY-SIZED skeleton:
        // the asset path's computed binds make the zero pose skin to
        // bit-exact identity per joint.
        let skeleton = SkeletonAsset::new(&five_joint_skeleton()).unwrap();
        let rest = vec![rest_joint(); skeleton.joint_count()];
        let worlds = compose_joint_worlds(&skeleton, &rest)
            .expect("the rest pose is joint-count by construction");
        let skins = skin_matrices_admitted(&worlds, &skeleton)
            .expect("the worlds are joint-count by construction");
        let identity = [
            [1.0f32, 0.0, 0.0, 0.0],
            [0.0f32, 1.0, 0.0, 0.0],
            [0.0f32, 0.0, 1.0, 0.0],
            [0.0f32, 0.0, 0.0, 1.0],
        ];
        for (idx, mat) in skins.iter().enumerate() {
            for col in 0..4 {
                assert_eq!(
                    mat[col].map(f32::to_bits),
                    identity[col].map(f32::to_bits),
                    "skin matrix {idx} column {col} is bit-exact identity"
                );
            }
        }
        // The imported form of the SAME binds keeps the identity
        // (imported and computed binds integrate identically).
        let imported =
            SkeletonAsset::with_inverse_binds(&five_joint_skeleton(), skeleton.inverse_binds())
                .unwrap();
        let skins = skin_matrices_admitted(&worlds, &imported)
            .expect("the worlds are joint-count by construction");
        for mat in skins.iter() {
            for col in 0..4 {
                assert_eq!(mat[col].map(f32::to_bits), identity[col].map(f32::to_bits));
            }
        }
        // Imported-bind admission refusals: count mismatch and a
        // non-finite coefficient.
        assert_eq!(
            SkeletonAsset::with_inverse_binds(
                &five_joint_skeleton(),
                &skeleton.inverse_binds()[..4]
            ),
            Err(SkeletonAdmissionError::BindCountMismatch {
                joints: 5,
                binds: 4
            })
        );
        let mut bad = skeleton.inverse_binds().to_vec();
        bad[2][3][1] = f32::NAN;
        assert_eq!(
            SkeletonAsset::with_inverse_binds(&five_joint_skeleton(), &bad),
            Err(SkeletonAdmissionError::NonFiniteBind {
                joint: 2,
                col: 3,
                row: 1
            })
        );
    }

    #[test]
    fn a_rotated_bind_skeleton_skins_a_known_vertex() {
        // THE DIFFERENTLY-SIZED, ROTATED-BIND ACCEPTANCE: a 5-joint
        // rig whose bind pose (the DCC-authored frames) is every
        // bone's frame pitched a quarter — the inverse binds are
        // IMPORTED full rotation matrices, not translations.
        //
        // The authored bind: B_j = translate(pivot_j) · R_pitch(quarter)
        // with the EXACT quarter matrix (col0 = +X, col1 = +Z·? —
        // written literally below). Its inverse:
        // B_j^-1 = R_pitch(quarter)^T · translate(-pivot_j) —
        // [R^T | -R^T · pivot_j] in column-major form.
        //
        // The evaluation pose: a quarter YAW at the root (through the
        // crate's own turn machinery). Expected skinned position of
        // the known vertex v = (0, 0, 1), rigid to joint 0:
        //   B_0^-1 · v   = R^T·(0,0,1) + (0,0,1) = (0, 1, 1)
        //     (R^T maps +Z to +Y — the transpose of the quarter pitch
        //      that maps +Y to +Z; the bind translation -R^T·(0,1,0)
        //      = -(0,0,-1) = (0,0,1))
        //   J_0 · (0,1,1) = R_yaw(quarter)·(0,1,1) + pivot_0
        //                 = (1, 1, 0) + (0, 1, 0) = (1, 2, 0)
        //   (the quarter yaw maps +Z to +X and leaves +Y alone).
        // The +Y NORMAL composes R_yaw·R^T: R^T maps +Y to -Z, the
        // quarter yaw maps -Z to -X — the skinned normal is
        // ≈ (-1, 0, 0).
        let joints = five_joint_skeleton();
        // R_pitch(quarter): col0 = (1,0,0), col1 = (0,0,1), col2 = (0,-1,0).
        // R^T:                col0 = (1,0,0), col1 = (0,0,-1), col2 = (0,1,0).
        let r_t = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let inv_binds: Vec<[[f32; 4]; 4]> = joints
            .iter()
            .map(|joint| {
                // -R^T · pivot (the rotation part is r_t's upper 3x3).
                let p = joint.pivot;
                let t = [
                    -(r_t[0][0] * p[0] + r_t[1][0] * p[1] + r_t[2][0] * p[2]),
                    -(r_t[0][1] * p[0] + r_t[1][1] * p[1] + r_t[2][1] * p[2]),
                    -(r_t[0][2] * p[0] + r_t[1][2] * p[1] + r_t[2][2] * p[2]),
                ];
                [r_t[0], r_t[1], r_t[2], [t[0], t[1], t[2], 1.0]]
            })
            .collect();
        let skeleton = SkeletonAsset::with_inverse_binds(&joints, &inv_binds)
            .expect("the rotated bind admits");

        // The evaluation pose: quarter yaw at the root only.
        let mut pose = vec![rest_joint(); skeleton.joint_count()];
        pose[0].delta_turns = [0, 16384, 0];
        let worlds = compose_joint_worlds(&skeleton, &pose)
            .expect("the fixture pose is joint-count by construction");
        let skins = skin_matrices_admitted(&worlds, &skeleton)
            .expect("the worlds are joint-count by construction");

        // The known vertex, rigid to joint 0.
        let vertex = crate::SkinnedVertex {
            pos: [0.0, 0.0, 1.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0; 2],
            joints: [0, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        let (pos, normal) = skin_vertex_on_palette(&vertex, &skins);
        // The hand-derived expected value (within the turn
        // machinery's documented 2e-6 trig error).
        for (axis, expected) in [(0usize, 1.0), (1, 2.0), (2, 0.0)] {
            assert!(
                (pos[axis] - expected).abs() < 1e-4,
                "axis {axis}: the rotated-bind known answer is ({expected}) — got {pos:?}"
            );
        }
        // The +Y normal through the same composition: the bind's R^T
        // maps +Y to -Z, and the quarter yaw maps -Z to -X (it maps
        // +Z to +X) — expecting ≈ (-1, 0, 0).
        assert!(
            (normal[0] + 1.0).abs() < 1e-4,
            "the normal: {normal:?} — expected (-1, 0, 0)"
        );
        assert!(normal[1].abs() < 1e-4 && normal[2].abs() < 1e-4);

        // The palette bound is enforced for weighted indices
        // (zero-weight slots are not consulted).
        let out_of_palette = crate::SkinnedVertex {
            pos: [0.0, 0.0, 1.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0; 2],
            joints: [5, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        let result = std::panic::catch_unwind(|| skin_vertex_on_palette(&out_of_palette, &skins));
        assert!(
            result.is_err(),
            "a weighted joint index outside the palette is refused"
        );
    }

    /// CORE-11 witness (nov29audit, RED at base 4fb12af, toothed at
    /// the fix): the pub composition surfaces assert-panicked on a
    /// pose whose length does not match the skeleton's admitted
    /// joint count — a caller-authored slice at a pub boundary,
    /// where every sibling admission surface refuses typed (these
    /// were the residual the audit names). Both directions of the
    /// mismatch, both pub forms (the allocating convenience and the
    /// caller-owned-buffer `_into` core — they share the private
    /// core). The fix refuses typed `PoseLengthMismatch::Pose`
    /// naming both lengths, BEFORE any mutation — the caller's
    /// buffer is left untouched (the fail-closed property).
    #[test]
    fn compose_worlds_refuses_a_pose_length_mismatch_typed() {
        let skeleton = SkeletonAsset::new(&five_joint_skeleton()).expect("the fixture admits");
        for observed in [skeleton.joints.len() - 1, skeleton.joints.len() + 3] {
            let pose = vec![rest_joint(); observed];
            assert_eq!(
                compose_joint_worlds(&skeleton, &pose),
                Err(PoseLengthMismatch::Pose {
                    expected: skeleton.joints.len(),
                    observed
                })
            );
            let mut out = vec![[[9.9f32; 4]; 4]; 2];
            assert_eq!(
                compose_joint_worlds_into(&skeleton, &pose, &mut out),
                Err(PoseLengthMismatch::Pose {
                    expected: skeleton.joints.len(),
                    observed
                })
            );
            assert_eq!(
                out,
                vec![[[9.9f32; 4]; 4]; 2],
                "the refusal leaves the caller's buffer untouched"
            );
        }
    }

    /// CORE-11 witness (nov29audit, RED at base 4fb12af, toothed at
    /// the fix): the skin surfaces assert-panicked on a
    /// world-matrices slice whose length does not match the
    /// skeleton's admitted joint count — the same
    /// caller-authored-slice-at-a-pub-boundary defect on the
    /// post-composition half. The fix refuses typed
    /// `PoseLengthMismatch::Worlds` before any mutation, the
    /// buffer untouched.
    #[test]
    fn skin_matrices_refuses_a_worlds_length_mismatch_typed() {
        let skeleton = SkeletonAsset::new(&five_joint_skeleton()).expect("the fixture admits");
        for observed in [skeleton.joints.len() - 1, skeleton.joints.len() + 2] {
            let worlds = vec![
                [
                    [1.0f32, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ];
                observed
            ];
            assert_eq!(
                skin_matrices_admitted(&worlds, &skeleton),
                Err(PoseLengthMismatch::Worlds {
                    expected: skeleton.joints.len(),
                    observed
                })
            );
            let mut out = vec![[[9.9f32; 4]; 4]; 2];
            assert_eq!(
                skin_matrices_admitted_into(&worlds, &skeleton, &mut out),
                Err(PoseLengthMismatch::Worlds {
                    expected: skeleton.joints.len(),
                    observed
                })
            );
            assert_eq!(
                out,
                vec![[[9.9f32; 4]; 4]; 2],
                "the refusal leaves the caller's buffer untouched"
            );
        }
    }

    #[test]
    fn the_asset_path_reproduces_the_pinned_humanoid_pose_digest() {
        // THE COMPATIBILITY BRIDGE: the owned, admitted asset path
        // (SkeletonAsset + ClipAsset + the slice compose/skin/pack)
        // over the humanoid fixture reproduces the compatibility
        // sampler's pinned digest bit for bit — the same sampling
        // grid, the same fixed-order math, the same bytes.
        let compat = crate::walk_clip();
        let skeleton = SkeletonAsset::new(&crate::humanoid_skeleton()).expect("the fixture admits");
        let clip = ClipAsset::from_compat(&compat).expect("the walk clip admits");
        let mut hasher = crate::FNV_OFFSET_BASIS;
        let mut pose = Vec::new();
        let mut worlds = Vec::new();
        let mut skins = Vec::new();
        let mut bytes = Vec::new();
        for i in 0..64usize {
            let t = (i as f32) * clip.duration() / 64.0;
            clip.sample_into(t, &mut pose);
            compose_joint_worlds_into(&skeleton, &pose, &mut worlds)
                .expect("the fixture pose is joint-count by construction");
            skin_matrices_admitted_into(&worlds, &skeleton, &mut skins)
                .expect("the worlds are joint-count by construction");
            pack_pose_block_into(&skins, &mut bytes);
            assert_eq!(
                bytes.len(),
                crate::POSE_STRIDE,
                "the fixture's block stride is the compatibility POSE_STRIDE"
            );
            for &byte in bytes.iter() {
                hasher ^= u64::from(byte);
                hasher = hasher.wrapping_mul(crate::FNV_PRIME);
            }
        }
        // The pose_sequence_digest pin's own MEASURED value (the
        // placeholder-pin discipline — this test moves ONLY on a
        // math, table, or packing change, never silently).
        const PINNED_FNV: u64 = 2_694_074_108_253_436_588;
        assert_eq!(
            hasher, PINNED_FNV,
            "the admitted asset path moved off the compatibility digest"
        );
    }

    #[test]
    fn the_humanoid_fixture_admits_once_and_is_retained() {
        let a = humanoid_admitted_rig();
        let b = humanoid_admitted_rig();
        assert!(
            std::ptr::eq(a, b),
            "the admitted rig is process-retained, not reconstructed per call"
        );
        assert!(std::ptr::eq(
            a.bind.inverse_binds().as_ptr(),
            b.bind.inverse_binds().as_ptr()
        ));
        // The retained bind is bit-identical to the compatibility
        // construction over the same skeleton.
        let compat = crate::SkinBind::from_skeleton(&crate::humanoid_skeleton());
        assert_eq!(a.bind.inverse_binds(), compat.inverse_binds());
        // The fixture passed its own admission gate (a regression
        // here would have panicked at rig construction instead).
        assert_eq!(a.skeleton, crate::humanoid_skeleton());
    }

    /// The VALUE-EQUALITY semantics (the R4-1b round-2 review's LOW,
    /// pinned so it cannot drift again): a computed bind and an
    /// IMPORTED copy of the same matrices are the same VALUE — the
    /// provenance flag is canonical-form metadata, excluded from
    /// equality. (RED at the round-1 head, where the derived
    /// PartialEq included the flag and these compared unequal.)
    #[test]
    fn computed_and_imported_copies_of_the_same_binds_are_equal_values() {
        let joints = [Joint {
            parent: None,
            pivot: [0.0, 1.0, 0.0],
        }];
        let computed = SkeletonAsset::new(&joints).expect("the single joint admits");
        let imported = SkeletonAsset::with_inverse_binds(&joints, computed.inverse_binds())
            .expect("the same matrices admit as imported");
        assert_ne!(
            computed.binds_imported(),
            imported.binds_imported(),
            "the provenance accessor still distinguishes the two forms"
        );
        assert_eq!(
            computed, imported,
            "value equality is the joints and the matrices, not the provenance"
        );
    }

    #[test]
    fn a_transient_arena_owns_admits_and_releases_assets() {
        // THE TRANSIENT-ASSET-ARENA ACCEPTANCE: an admitted clip owned
        // by a scoped arena (a normally owned runtime asset — the
        // compatibility Clip's &'static constraint is gone), sampled
        // through the arena's handles, released at runtime, and
        // re-admitted fresh.
        let compat = crate::walk_clip();
        let mut arena = SkeletalArena::new();
        let skeleton_handle = arena
            .admit_skeleton(&crate::humanoid_skeleton())
            .expect("the fixture admits");
        let clip_handle = arena
            .adopt_clip(ClipAsset::from_compat(&compat).expect("the walk clip admits"))
            .expect("the clip slot admits");
        assert_eq!(arena.live_skeletons(), 1);
        assert_eq!(arena.live_clips(), 1);

        // Sample through the arena's handles — borrows tied to the
        // owning arena's lifetime, no 'static anywhere.
        let clip = arena.clip(clip_handle).expect("the clip is live");
        let skeleton = arena
            .skeleton(skeleton_handle)
            .expect("the skeleton is live");
        let mut pose = Vec::new();
        clip.sample_into(0.5, &mut pose);
        let expected = crate::sample_pose(&compat, 0.5);
        assert_eq!(
            &pose[..],
            &expected[..],
            "the arena-owned clip samples the fixture"
        );
        let worlds = compose_joint_worlds(skeleton, &pose)
            .expect("the fixture pose is joint-count by construction");
        let skins = skin_matrices_admitted(&worlds, skeleton)
            .expect("the worlds are joint-count by construction");
        for mat in &skins {
            for col in mat {
                assert!(col.iter().all(|f| f.is_finite()));
            }
        }

        // Runtime asset release: the handle dies, the live count
        // drops, a second release refuses typed, other handles stay
        // valid.
        assert_eq!(arena.release_clip(clip_handle), Ok(()));
        assert!(arena.clip(clip_handle).is_none(), "the handle is dead");
        assert_eq!(
            arena.release_clip(clip_handle),
            Err(ArenaReleaseError::AlreadyReleased),
            "double release refuses"
        );
        let unknown = ClipHandle(ArenaHandle {
            arena: arena.id,
            index: 999,
            generation: 1,
        });
        assert_eq!(
            arena.release_clip(unknown),
            Err(ArenaReleaseError::UnknownSlot),
            "unknown handle refuses"
        );
        assert_eq!(arena.live_clips(), 0);
        assert!(
            arena.skeleton(skeleton_handle).is_some(),
            "the skeleton's handle survives the clip's release"
        );

        // Re-admission after release reuses the slot with a bumped
        // generation: a fresh live asset, never the old handle.
        let again = arena
            .adopt_clip(ClipAsset::from_compat(&compat).unwrap())
            .expect("the clip slot admits");
        assert_eq!(again.slot(), clip_handle.slot(), "the slot is reused");
        assert_eq!(
            again.generation(),
            clip_handle.generation() + 1,
            "the generation advances"
        );
        assert_ne!(again, clip_handle, "the old handle stays dead");
        assert_eq!(arena.live_clips(), 1);
        assert!(arena.clip(again).is_some());

        // Scoped wholesale release: a second, transient arena admits,
        // serves, and drops within the scope (the compile-level
        // proof that owned assets release with their arena).
        let scoped = {
            let mut transient = SkeletalArena::new();
            let handle = transient
                .admit_clip(
                    1.0,
                    vec![AssetKeyframe {
                        time: 0.0,
                        pose: vec![rest_joint(); 3],
                    }],
                )
                .expect("admits");
            assert_eq!(transient.live_clips(), 1);
            let clip = transient.clip(handle).expect("live");
            assert_eq!(clip.joint_count(), 3);
            drop(transient);
            handle // the handle outlives the arena; the asset does not.
        };
        let mut fresh = SkeletalArena::new();
        let own = fresh
            .admit_clip(
                1.0,
                vec![AssetKeyframe {
                    time: 0.0,
                    pose: vec![rest_joint(); 3],
                }],
            )
            .expect("the fresh arena admits its own clip");
        assert_eq!(
            (own.slot(), own.generation()),
            (scoped.slot(), scoped.generation()),
            "the two arenas' first slots share index and generation"
        );
        assert!(
            fresh.clip(scoped).is_none(),
            "a foreign arena's handle resolves to nothing here"
        );
        assert_eq!(
            fresh.release_clip(scoped),
            Err(ArenaReleaseError::ForeignArena),
            "a foreign handle refuses typed"
        );
        assert!(
            fresh.clip(own).is_some(),
            "the refused foreign handle left the arena's own asset intact"
        );
    }

    /// The crowd-tick allocation census seam (CORE-05's cost witness
    /// — the engine-persist journal's `hash_stream_alloc_seam`
    /// precedent: an inline `#[cfg(test)]` counting allocator,
    /// thread-attributed, so the lib battery measures the identical
    /// code without a new integration target).
    ///
    /// SAFETY (the `unsafe impl GlobalAlloc`): every method delegates
    /// to `std::alloc::System` unchanged, inheriting its guarantees;
    /// the counting state is `thread_local!` `Cell`s updated with no
    /// allocation inside the allocator path (no reentrancy hazard);
    /// `thread_local!` access inside `alloc` is sound for the
    /// pre-initialized const form used here (a `Cell<bool>` fast-path
    /// read without destructors, so no registration/alloc can occur
    /// on first access). The workspace denies `unsafe_code`; this
    /// test-support module needs the one `unsafe impl GlobalAlloc` a
    /// counting allocator IS — the scoped allow keeps the deny
    /// everywhere else (the shipped library code carries none).
    mod crowd_alloc_seam {
        #![allow(unsafe_code)]

        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            static MEASURING: Cell<bool> = const { Cell::new(false) };
            static EVENTS: Cell<u64> = const { Cell::new(0) };
            static BYTES: Cell<u64> = const { Cell::new(0) };
        }

        #[global_allocator]
        static CROWD_ALLOC: CrowdAlloc = CrowdAlloc;

        /// Enables allocation-event counting for the current thread
        /// until dropped. The counters start at zero on creation.
        pub struct CrowdAllocScope;

        impl CrowdAllocScope {
            pub fn new() -> Self {
                EVENTS.with(|events| events.set(0));
                BYTES.with(|bytes| bytes.set(0));
                MEASURING.with(|measuring| measuring.set(true));
                CrowdAllocScope
            }

            /// The allocation events and bytes counted so far in
            /// this scope.
            pub fn counted(&self) -> (u64, u64) {
                (
                    EVENTS.with(|events| events.get()),
                    BYTES.with(|bytes| bytes.get()),
                )
            }
        }

        impl Drop for CrowdAllocScope {
            fn drop(&mut self) {
                MEASURING.with(|measuring| measuring.set(false));
            }
        }

        struct CrowdAlloc;

        impl CrowdAlloc {
            fn charge(&self, size: usize) {
                MEASURING.with(|measuring| {
                    if measuring.get() {
                        EVENTS.with(|events| events.set(events.get() + 1));
                        BYTES.with(|bytes| bytes.set(bytes.get().saturating_add(size as u64)));
                    }
                });
            }
        }

        // SAFETY: the impl header's counterpart of the module-doc
        // rationale above — every method forwards unchanged to
        // `std::alloc::System` and the counting path allocates
        // nothing (no reentrancy hazard).
        unsafe impl GlobalAlloc for CrowdAlloc {
            // SAFETY: forwarded unchanged to the system allocator
            // (which satisfies the global allocator contract); the
            // counting increments cannot reenter allocation.
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                self.charge(layout.size());
                // SAFETY: forwarded unchanged.
                unsafe { System.alloc(layout) }
            }

            // SAFETY: forwarded unchanged; dealloc charges nothing
            // (the census counts allocation events, not frees).
            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                // SAFETY: forwarded unchanged.
                unsafe { System.dealloc(ptr, layout) }
            }

            // SAFETY: forwarded unchanged; realloc charges as one
            // event at the new size.
            unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
                self.charge(new_size);
                // SAFETY: forwarded unchanged.
                unsafe { System.realloc(ptr, layout, new_size) }
            }

            // SAFETY: forwarded unchanged.
            unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
                self.charge(layout.size());
                // SAFETY: forwarded unchanged.
                unsafe { System.alloc_zeroed(layout) }
            }
        }
    }

    /// CORE-05's cost witness: the admitted crowd path's per-tick
    /// evaluation allocates NOTHING after the first frame. Stated
    /// crowd: N = 64 characters (one shared admitted skeleton and
    /// walk clip, per-character phase offsets — the corner demo's
    /// crowd shape), 60 presented ticks; the measured window is the
    /// STEADY STATE (frame 2 onward, every buffer's capacity
    /// retained — the pose buffer already rode the `sample_into`
    /// discipline the audit names as the landed half, the trio's
    /// buffers are the fix). The recorded baseline at the pre-fix
    /// tree (the witness commit, the allocating trio per character):
    /// (192, 135,168) per steady tick — exactly 3 events × N
    /// characters, the audit's arithmetic. The per-frame
    /// FNV digest over the packed pose blocks proves the loop did
    /// real, moving work. The wall-clock row prints beside
    /// (pod-observational, never gated).
    #[test]
    fn admitted_crowd_ticks_allocate_nothing_after_the_first_frame() {
        const CROWD: usize = 64;
        const TICKS: usize = 60;
        let skeleton = SkeletonAsset::new(&crate::humanoid_skeleton()).expect("the fixture admits");
        let clip = ClipAsset::from_compat(&crate::walk_clip()).expect("the walk clip admits");
        // The pose buffer is the caller-owned discipline that already
        // exists (`sample_into`); the trio's buffers are the finding.
        let mut pose = Vec::new();
        let mut digests: Vec<u64> = Vec::new();
        let mut steady_ns: Vec<u64> = Vec::new();
        let mut counts: Vec<(usize, (u64, u64))> = Vec::new();
        // The caller-owned buffers the crowd retains across every
        // character and tick (the `sample_into` discipline extended
        // to the whole trio — CORE-05's fix).
        let mut worlds = Vec::new();
        let mut skins = Vec::new();
        let mut bytes = Vec::new();
        for tick in 0..=TICKS {
            let digest_of = |tick: usize, character: usize| {
                (tick as f32 / 60.0 + character as f32 / 65536.0 * 1.1).rem_euclid(clip.duration())
            };
            let scope = crowd_alloc_seam::CrowdAllocScope::new();
            let started = std::time::Instant::now();
            let mut digest: u64 = crate::FNV_OFFSET_BASIS;
            for character in 0..CROWD {
                clip.sample_into(digest_of(tick, character), &mut pose);
                compose_joint_worlds_into(&skeleton, &pose, &mut worlds)
                    .expect("the fixture pose is joint-count by construction");
                skin_matrices_admitted_into(&worlds, &skeleton, &mut skins)
                    .expect("the worlds are joint-count by construction");
                pack_pose_block_into(&skins, &mut bytes);
                for &byte in bytes.iter() {
                    digest ^= u64::from(byte);
                    digest = digest.wrapping_mul(crate::FNV_PRIME);
                }
            }
            let elapsed = started.elapsed();
            let counted = scope.counted();
            drop(scope);
            digests.push(digest);
            if tick > 0 {
                steady_ns.push(elapsed.as_nanos() as u64);
                counts.push((tick, counted));
            }
        }
        let distinct = {
            let mut sorted = digests.clone();
            sorted.sort_unstable();
            sorted.dedup();
            sorted.len()
        };
        assert!(
            distinct >= 3,
            "the crowd moves across ticks ({distinct} distinct frame digests)"
        );
        steady_ns.sort_unstable();
        println!(
            "crowd tick at {CROWD} characters x 11 joints: {} ns median per steady tick \
             (60 frames, the per-frame FNV over {CROWD} packed blocks)",
            steady_ns[steady_ns.len() / 2]
        );
        // The counted gate — asserted AFTER the rows print, so a red
        // run still carries the timing evidence.
        for &(frame, counted) in &counts {
            assert_eq!(
                counted,
                (0, 0),
                "steady frame {frame}: the crowd tick allocates nothing after the first \
                 frame (the caller-owned-buffer discipline across the whole trio)"
            );
        }
    }

    /// CORE-05's identity pin: the `*_into` twins' outputs are
    /// bit-identical to the allocating forms' over the same inputs —
    /// the `sample_into` equivalence discipline extended to the whole
    /// trio. Covers the 11-joint fixture and the five-joint import
    /// (a different admitted joint count), rest and posed samples,
    /// repeated calls into the SAME buffers (the reuse path the
    /// crowd loop rides), and the packed byte blocks exactly.
    #[test]
    fn the_into_twins_match_the_allocating_forms_bit_for_bit() {
        let cases: Vec<SkeletonAsset> = vec![
            SkeletonAsset::new(&crate::humanoid_skeleton()).expect("the fixture admits"),
            SkeletonAsset::new(&five_joint_skeleton()).expect("the five-joint skeleton admits"),
        ];
        let clip = ClipAsset::from_compat(&crate::walk_clip()).expect("the walk clip admits");
        let mut pose = Vec::new();
        let mut worlds = Vec::new();
        let mut skins = Vec::new();
        let mut bytes = Vec::new();
        for skeleton in &cases {
            for t in [0.0f32, 0.25, 0.5, 0.77, 1.05, f32::NAN] {
                clip.sample_into(t, &mut pose);
                // The joint-count guard: the compat clip's pose only
                // fits the 11-joint skeleton, so the five-joint case
                // samples through its own clip below instead.
                if pose.len() != skeleton.joint_count() {
                    continue;
                }
                let alloc_worlds = compose_joint_worlds(skeleton, &pose)
                    .expect("the fixture pose is joint-count by construction");
                let alloc_skins = skin_matrices_admitted(&alloc_worlds, skeleton)
                    .expect("the worlds are joint-count by construction");
                let alloc_bytes = pack_pose_block(&alloc_skins);
                compose_joint_worlds_into(skeleton, &pose, &mut worlds)
                    .expect("the fixture pose is joint-count by construction");
                skin_matrices_admitted_into(&worlds, skeleton, &mut skins)
                    .expect("the worlds are joint-count by construction");
                pack_pose_block_into(&skins, &mut bytes);
                assert_eq!(&alloc_worlds[..], &worlds[..], "t={t}: the worlds match");
                assert_eq!(&alloc_skins[..], &skins[..], "t={t}: the skins match");
                assert_eq!(
                    &alloc_bytes[..],
                    &bytes[..],
                    "t={t}: the packed bytes match"
                );
            }
        }
        // The five-joint skeleton through its own two-keyframe clip
        // (the differing joint count's own samples).
        let five_clip = ClipAsset::new(
            1.0,
            vec![
                AssetKeyframe {
                    time: 0.0,
                    pose: vec![rest_joint(); 5],
                },
                AssetKeyframe {
                    time: 0.5,
                    pose: vec![rest_joint(); 5],
                },
            ],
        )
        .expect("the five-joint clip admits");
        let skeleton = &cases[1];
        for t in [0.0f32, 0.3, 0.9] {
            five_clip.sample_into(t, &mut pose);
            let alloc_worlds = compose_joint_worlds(skeleton, &pose)
                .expect("the fixture pose is joint-count by construction");
            let alloc_skins = skin_matrices_admitted(&alloc_worlds, skeleton)
                .expect("the worlds are joint-count by construction");
            let alloc_bytes = pack_pose_block(&alloc_skins);
            compose_joint_worlds_into(skeleton, &pose, &mut worlds)
                .expect("the fixture pose is joint-count by construction");
            skin_matrices_admitted_into(&worlds, skeleton, &mut skins)
                .expect("the worlds are joint-count by construction");
            pack_pose_block_into(&skins, &mut bytes);
            assert_eq!(
                &alloc_worlds[..],
                &worlds[..],
                "five-joint t={t}: the worlds match"
            );
            assert_eq!(
                &alloc_skins[..],
                &skins[..],
                "five-joint t={t}: the skins match"
            );
            assert_eq!(
                &alloc_bytes[..],
                &bytes[..],
                "five-joint t={t}: the packed bytes match"
            );
        }
    }

    #[test]
    fn released_skeletons_and_clips_retain_bounded_slots_and_refuse_stale_handles() {
        let mut arena = SkeletalArena::new();
        let joints = crate::humanoid_skeleton();
        let clip = crate::walk_clip();
        let mut previous_skeleton = None;
        let mut previous_clip = None;
        for i in 0..4096u32 {
            let handle = arena.admit_skeleton(&joints).unwrap();
            let clip_handle = arena
                .adopt_clip(ClipAsset::from_compat(&clip).unwrap())
                .unwrap();
            // One slot serves every cycle; only the generation moves.
            assert_eq!(clip_handle.slot(), 0);
            assert_eq!(clip_handle.generation(), i + 1);
            if let Some(stale) = previous_clip {
                assert!(arena.clip(stale).is_none());
                assert_eq!(
                    arena.release_clip(stale),
                    Err(ArenaReleaseError::StaleHandle),
                    "a reused slot refuses the previous generation"
                );
            }
            assert_eq!(arena.release_clip(clip_handle), Ok(()));
            assert_eq!(
                arena.release_clip(clip_handle),
                Err(ArenaReleaseError::AlreadyReleased),
                "double release refuses"
            );
            assert_eq!(arena.clips.live, 0);
            assert_eq!(arena.clips.slots.len(), 1, "one retained clip slot");
            assert_eq!(handle.slot(), 0);
            assert_eq!(handle.generation(), i + 1);
            if let Some(stale) = previous_skeleton {
                assert!(arena.skeleton(stale).is_none());
                assert_eq!(
                    arena.release_skeleton(stale),
                    Err(ArenaReleaseError::StaleHandle),
                    "a reused slot refuses the previous generation"
                );
            }
            assert_eq!(arena.release_skeleton(handle), Ok(()));
            assert_eq!(
                arena.release_skeleton(handle),
                Err(ArenaReleaseError::AlreadyReleased),
                "double release refuses"
            );
            assert_eq!(arena.skeletons.live, 0);
            assert_eq!(arena.skeletons.slots.len(), 1, "one retained skeleton slot");
            if [1, 64, 1024, 4096].contains(&(i + 1)) {
                println!(
                    "cycles={} skeleton_slots={} clip_slots={}",
                    i + 1,
                    arena.skeletons.slots.len(),
                    arena.clips.slots.len()
                );
                #[cfg(target_os = "linux")]
                println!(
                    "{}",
                    std::fs::read_to_string("/proc/self/status")
                        .unwrap()
                        .lines()
                        .find(|line| line.starts_with("VmHWM:"))
                        .unwrap()
                );
            }
            previous_skeleton = Some(handle);
            previous_clip = Some(clip_handle);
        }
    }

    /// FA-08 K-slope battery: a fixed live set churned through
    /// increasing N. The slot high-water, retained capacity, and
    /// steady-state bookkeeping allocations must be INDEPENDENT of N,
    /// and lookup work must stay flat in both churn age and the live
    /// population (the generation-safe slot design's measured
    /// acceptance).
    #[test]
    fn fa08_churn_k_slope_bounded_slots_and_lookup() {
        use std::time::Instant;

        #[cfg(target_os = "linux")]
        fn status_kb(key: &str) -> u64 {
            std::fs::read_to_string("/proc/self/status")
                .unwrap()
                .lines()
                .find(|line| line.starts_with(key))
                .and_then(|line| line.split_whitespace().nth(1))
                .and_then(|field| field.parse().ok())
                .unwrap_or(0)
        }
        #[cfg(not(target_os = "linux"))]
        fn status_kb(_key: &str) -> u64 {
            0
        }

        fn forged_stale(arena: &SkeletalArena, handle: SkeletonHandle) -> SkeletonHandle {
            SkeletonHandle(ArenaHandle {
                arena: arena.id,
                index: handle.slot(),
                generation: handle.generation().wrapping_add(1),
            })
        }

        fn lookup_ns(arena: &SkeletalArena, live: SkeletonHandle, stale: SkeletonHandle) -> u64 {
            const ITERS: u64 = 200_000;
            let started = Instant::now();
            let mut found = 0usize;
            for i in 0..ITERS {
                let handle = std::hint::black_box(if i % 2 == 0 { live } else { stale });
                if arena.skeleton(handle).is_some() {
                    found += 1;
                }
            }
            std::hint::black_box(found);
            (started.elapsed().as_nanos() as u64) / ITERS
        }

        let joints = crate::humanoid_skeleton();
        let mut out = String::new();
        out.push_str("FA08-CANDIDATE fixed_live_set=1\n");
        for &n in &[0usize, 1, 64, 1024, 4096, 16384] {
            let mut arena = SkeletalArena::new();
            let live = arena.admit_skeleton(&joints).unwrap();
            // Warm the reused slot once so the measured window is the
            // steady state, not first-allocation growth.
            let warm = arena
                .adopt_skeleton(SkeletonAsset::new(&joints).unwrap())
                .unwrap();
            assert_eq!(arena.release_skeleton(warm), Ok(()));
            let (mut events, mut bytes) = (0u64, 0u64);
            for _ in 0..n {
                // The asset's own payload allocations stay OUTSIDE the
                // scope; only the arena's bookkeeping is counted.
                let asset = SkeletonAsset::new(&joints).unwrap();
                let scope = crowd_alloc_seam::CrowdAllocScope::new();
                let handle = arena.adopt_skeleton(asset).unwrap();
                assert_eq!(arena.release_skeleton(handle), Ok(()));
                let counted = scope.counted();
                events += counted.0;
                bytes += counted.1;
                drop(scope);
            }
            let stale = forged_stale(&arena, live);
            let lookup = lookup_ns(&arena, live, stale);
            out.push_str(&format!(
                "N={n} live={} slots={} slot_capacity={} free={} reused_generation={} \
                 churn_alloc_events={events} churn_alloc_bytes={bytes} \
                 rss_kb={} hwm_kb={} lookup_ns={lookup}\n",
                arena.live_skeletons(),
                arena.skeletons.slots.len(),
                arena.skeletons.slots.capacity(),
                arena.skeletons.free.len(),
                arena.skeletons.slots[1].generation,
                status_kb("VmRSS:"),
                status_kb("VmHWM:"),
            ));
            // The K-slope invariant: churn age does not grow the slot
            // high-water, retained capacity, or steady-state work.
            assert_eq!(arena.live_skeletons(), 1);
            assert_eq!(
                arena.skeletons.slots.len(),
                2,
                "one live slot plus one reused slot"
            );
            assert_eq!(arena.skeletons.free.len(), 1);
            assert_eq!(events, 0, "steady-state reuse allocates nothing");
            assert_eq!(bytes, 0);
            assert_eq!(arena.skeletons.slots[1].generation, n as u32 + 1);
            assert_eq!(arena.release_skeleton(live), Ok(()));
            out.push_str(&format!(
                "N={n} after_release_all live={} slots={} free={} rss_kb={}\n",
                arena.live_skeletons(),
                arena.skeletons.slots.len(),
                arena.skeletons.free.len(),
                status_kb("VmRSS:"),
            ));
        }
        // Lookup work against a growing LIVE population at zero churn:
        // the old BTreeMap's logarithmic term, now one indexed access.
        for &live_count in &[1usize, 64, 1024, 4096] {
            let mut arena = SkeletalArena::new();
            let mut handles = Vec::new();
            for _ in 0..live_count {
                handles.push(arena.admit_skeleton(&joints).unwrap());
            }
            let mid = handles[live_count / 2];
            let stale = forged_stale(&arena, mid);
            let lookup = lookup_ns(&arena, mid, stale);
            out.push_str(&format!(
                "LIVE={live_count} lookup_ns={lookup} live={} slots={}\n",
                arena.live_skeletons(),
                arena.skeletons.slots.len()
            ));
        }
        print!("{out}");
    }

    /// FA-08 regression (the review's HIGH): N FRESH admissions
    /// followed by N valid releases must stay debug-clean and
    /// allocate nothing on the release path. The free list must hold
    /// capacity for every live slot's eventual release, not one entry
    /// per admission call. At f665d6f1 the capacity stayed at the
    /// allocator's minimum 4 while five slots went live, so the fifth
    /// release tripped the debug assertion (and allocated in release).
    #[test]
    fn fa08_growing_live_release_all_is_debug_clean_and_allocation_free() {
        let joints = crate::humanoid_skeleton();
        let mut arena = SkeletalArena::new();
        let mut handles = Vec::new();
        for _ in 0..64 {
            handles.push(arena.admit_skeleton(&joints).unwrap());
        }
        assert_eq!(arena.live_skeletons(), 64);
        let scope = crowd_alloc_seam::CrowdAllocScope::new();
        for handle in handles {
            assert_eq!(arena.release_skeleton(handle), Ok(()));
        }
        let (events, bytes) = scope.counted();
        drop(scope);
        assert_eq!(arena.live_skeletons(), 0);
        assert_eq!(arena.skeletons.free.len(), 64);
        assert_eq!(events, 0, "the release path allocates nothing");
        assert_eq!(bytes, 0);
    }

    /// FA-08: after a released slot is reused, every handle from the
    /// previous generation refuses — for both asset kinds — while the
    /// new occupant stays fully usable. The failed stale releases
    /// leave the arena unchanged.
    #[test]
    fn fa08_stale_handle_after_reuse_refuses_for_skeleton_and_clip() {
        let joints = crate::humanoid_skeleton();
        let compat = crate::walk_clip();
        let mut arena = SkeletalArena::new();
        let old_skeleton = arena.admit_skeleton(&joints).unwrap();
        let old_clip = arena
            .adopt_clip(ClipAsset::from_compat(&compat).unwrap())
            .unwrap();
        assert_eq!(arena.release_skeleton(old_skeleton), Ok(()));
        assert_eq!(arena.release_clip(old_clip), Ok(()));

        let new_skeleton = arena.admit_skeleton(&joints).unwrap();
        let new_clip = arena
            .adopt_clip(ClipAsset::from_compat(&compat).unwrap())
            .unwrap();
        assert_eq!(new_skeleton.slot(), old_skeleton.slot());
        assert_eq!(new_clip.slot(), old_clip.slot());
        assert_eq!(
            new_skeleton.generation(),
            old_skeleton.generation() + 1,
            "the skeleton slot's generation advances"
        );
        assert_eq!(
            new_clip.generation(),
            old_clip.generation() + 1,
            "the clip slot's generation advances"
        );

        assert!(arena.skeleton(old_skeleton).is_none());
        assert!(arena.clip(old_clip).is_none());
        assert_eq!(
            arena.release_skeleton(old_skeleton),
            Err(ArenaReleaseError::StaleHandle)
        );
        assert_eq!(
            arena.release_clip(old_clip),
            Err(ArenaReleaseError::StaleHandle)
        );
        assert_eq!(arena.live_skeletons(), 1);
        assert_eq!(arena.live_clips(), 1);
        assert!(arena.skeleton(new_skeleton).is_some());
        assert!(arena.clip(new_clip).is_some());
    }

    /// FA-08: a double release is a distinct typed refusal and never
    /// duplicates the slot on the free list — two live admissions
    /// after two releases still occupy two distinct slots.
    #[test]
    fn fa08_double_release_does_not_duplicate_the_free_slot() {
        let joints = crate::humanoid_skeleton();
        let mut arena = SkeletalArena::new();
        let first = arena.admit_skeleton(&joints).unwrap();
        let second = arena.admit_skeleton(&joints).unwrap();
        assert_ne!(first.slot(), second.slot());
        assert_eq!(arena.release_skeleton(first), Ok(()));
        assert_eq!(
            arena.release_skeleton(first),
            Err(ArenaReleaseError::AlreadyReleased)
        );
        assert_eq!(arena.release_skeleton(second), Ok(()));
        assert_eq!(
            arena.skeletons.free.len(),
            2,
            "two releases, two free entries"
        );
        let third = arena.admit_skeleton(&joints).unwrap();
        let fourth = arena.admit_skeleton(&joints).unwrap();
        assert_ne!(
            third.slot(),
            fourth.slot(),
            "the free list has no duplicate"
        );
        assert_eq!(arena.live_skeletons(), 2);
        assert!(arena.skeletons.free.is_empty());
        assert!(arena.skeleton(third).is_some());
        assert!(arena.skeleton(fourth).is_some());
    }

    /// FA-08: generation exhaustion is a typed refusal. The exhausted
    /// slot is retired (never wrapped), the next admission uses a
    /// fresh slot, and no old handle can alias it.
    #[test]
    fn fa08_generation_exhaustion_refuses_typed_and_retires_slot() {
        let joints = crate::humanoid_skeleton();
        let mut arena = SkeletalArena::new();
        let first = arena.admit_skeleton(&joints).unwrap();
        assert_eq!(first.generation(), 1);
        assert_eq!(arena.release_skeleton(first), Ok(()));
        // Force the slot to the last representable generation: the
        // next reuse would have to wrap to stay in this slot.
        arena.skeletons.slots[first.slot() as usize].generation = u32::MAX;
        assert_eq!(
            arena.adopt_skeleton(SkeletonAsset::new(&joints).unwrap()),
            Err(ArenaExhausted::GenerationExhausted)
        );
        assert_eq!(arena.skeletons.slots.len(), 1);
        assert!(
            arena.skeletons.free.is_empty(),
            "the exhausted slot is retired off the free list"
        );
        assert_eq!(arena.live_skeletons(), 0);
        let second = arena.admit_skeleton(&joints).unwrap();
        assert_eq!(second.slot(), 1, "a fresh slot serves the retry");
        assert_eq!(second.generation(), 1);
        assert!(arena.skeleton(first).is_none());
        assert_eq!(
            arena.release_skeleton(first),
            Err(ArenaReleaseError::StaleHandle),
            "the retired slot's old handle never aliases"
        );
        assert!(arena.skeleton(second).is_some());
    }

    /// FA-08: two arenas' first slots share index and generation, so
    /// only the arena identity can keep a foreign handle from
    /// aliasing. Lookup and release both refuse it, and the refusal
    /// leaves the owning arena untouched.
    #[test]
    fn fa08_cross_arena_handles_refuse_typed() {
        let joints = crate::humanoid_skeleton();
        let mut first_arena = SkeletalArena::new();
        let mut second_arena = SkeletalArena::new();
        let first = first_arena.admit_skeleton(&joints).unwrap();
        let second = second_arena.admit_skeleton(&joints).unwrap();
        assert_eq!(
            (first.slot(), first.generation()),
            (second.slot(), second.generation()),
            "the slots collide without arena identity"
        );
        assert_ne!(first, second, "arena identity distinguishes the handles");
        assert!(second_arena.skeleton(first).is_none());
        assert_eq!(
            second_arena.release_skeleton(first),
            Err(ArenaReleaseError::ForeignArena)
        );
        assert_eq!(second_arena.live_skeletons(), 1);
        assert!(second_arena.skeleton(second).is_some());
        assert_eq!(first_arena.release_skeleton(first), Ok(()));
    }

    /// FA-08 acceptance: assets re-admitted through reused slots
    /// produce poses bit-identical to their first admission and to
    /// the direct (slow-path) construction over the same inputs.
    #[test]
    fn fa08_readmitted_assets_produce_bit_identical_poses() {
        let joints = crate::humanoid_skeleton();
        let compat = crate::walk_clip();
        let times = [0.0f32, 0.25, 0.5, 0.77, 1.05];
        let mut arena = SkeletalArena::new();
        let mut baseline: Option<Vec<Vec<u8>>> = None;
        for cycle in 0..8u32 {
            let skeleton_handle = arena.admit_skeleton(&joints).unwrap();
            let clip_handle = arena
                .adopt_clip(ClipAsset::from_compat(&compat).unwrap())
                .unwrap();
            let skeleton = arena.skeleton(skeleton_handle).unwrap();
            let clip = arena.clip(clip_handle).unwrap();
            let mut pose = Vec::new();
            let mut worlds = Vec::new();
            let mut skins = Vec::new();
            let mut bytes = Vec::new();
            let mut digests = Vec::new();
            for &t in &times {
                clip.sample_into(t, &mut pose);
                compose_joint_worlds_into(skeleton, &pose, &mut worlds).unwrap();
                skin_matrices_admitted_into(&worlds, skeleton, &mut skins).unwrap();
                pack_pose_block_into(&skins, &mut bytes);
                digests.push(bytes.clone());
            }
            // The direct construction path is the slow oracle.
            let direct_skeleton = SkeletonAsset::new(&joints).unwrap();
            let direct_clip = ClipAsset::from_compat(&compat).unwrap();
            for (&t, via_arena) in times.iter().zip(&digests) {
                let mut direct_pose = Vec::new();
                direct_clip.sample_into(t, &mut direct_pose);
                let direct_worlds = compose_joint_worlds(&direct_skeleton, &direct_pose).unwrap();
                let direct_skins =
                    skin_matrices_admitted(&direct_worlds, &direct_skeleton).unwrap();
                let direct_bytes = pack_pose_block(&direct_skins);
                assert_eq!(
                    &direct_bytes, via_arena,
                    "cycle {cycle} t={t}: arena path is bit-identical to the direct path"
                );
            }
            if let Some(first) = &baseline {
                assert_eq!(
                    &digests, first,
                    "cycle {cycle}: the re-admitted assets reproduce the first cycle's bytes"
                );
            } else {
                baseline = Some(digests);
            }
            assert_eq!(arena.release_skeleton(skeleton_handle), Ok(()));
            assert_eq!(arena.release_clip(clip_handle), Ok(()));
        }
        assert_eq!(arena.skeletons.slots.len(), 1);
        assert_eq!(arena.clips.slots.len(), 1);
        assert_eq!(arena.live_skeletons(), 0);
        assert_eq!(arena.live_clips(), 0);
    }
}
