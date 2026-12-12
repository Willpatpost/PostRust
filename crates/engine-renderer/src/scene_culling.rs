//! R11 (the project-review rendering audit,
//! `docs/engineering-excellence/audits/project-review-rendering.md`):
//! the pure, CPU-verifiable model for preserving indexed geometry
//! and culling at PRIMITIVE-GROUP granularity — the
//! [`resource_growth`](crate::resource_growth) precedent applied to
//! the scene's draw stream. Device-free by construction: every
//! function here is plain arithmetic over the admitted scene's own
//! data (the spatial groups' AABBs, the per-material draw table)
//! and a frustum extracted from a view-projection, unit-pinned in
//! this module's tests, and the device paths run THESE functions at
//! their decision points (the mock-free seam discipline).
//!
//! **What the audit named** (the R11 source trace): the lit pass
//! issues each entire material range and the shadow pass submits
//! the entire static mesh, so even a fully hidden building shares
//! its material's draw and hardware clipping operates only AFTER
//! vertex submission; a large authored world cannot use the
//! renderer's indexed draw through the scene interface. **What this
//! model carries:**
//!
//! - [`FrustumPlanes`] — the six clip planes extracted from ANY
//!   view-projection (the camera's, the light's cascade, the wet
//!   reflection's MIRRORED camera — one extraction, three
//!   consumers, each culled INDEPENDENTLY);
//! - [`aabb_intersects_frustum`] — the CONSERVATIVE AABB test (the
//!   p-vertex form: a group survives when its bounds merely
//!   intersect the frustum — a straddling group draws whole, and an
//!   off-camera shadow caster inside the light's view still
//!   contributes; the conservative direction is correctness
//!   preserved, never a hole);
//! - [`plan_visible_ranges`] — the surviving-range computation: the
//!   visible groups' stream slices MERGED into spans, then
//!   material-sorted against the per-material draw table (the lit
//!   pass's `(material, subrange)` pairs and the wholesale merged
//!   spans the depth and reflection passes draw), computed into a
//!   RETAINED scratch (the frame flow's [`CullScratch`] — reused
//!   across frames, no steady-state reallocation);
//! - the counting oracle — [`draw_call_count`] and
//!   [`vertex_invocation_count`] (the audit's "actual vertex
//!   invocations, draw call count", computable CPU-side over the
//!   plan itself) and [`visibility_fraction`];
//! - [`population_crossover`] — the recorded arithmetic for WHEN
//!   indexed+culling beats the flat list (the invocation and memory
//!   ratios, and the break-even vertex-reuse ratio the index width
//!   implies) — RECORDED, never a threshold gate (the audit's
//!   "establish the population crossover before adding a GPU
//!   culling pass or changing the small-scene default").
//!
//! The DIFFERENTIAL the audit demands is this module's own battery:
//! an all-seeing frustum's surviving ranges equal the unculled
//! table EXACTLY (culled-vs-unculled draw lists equal on visible
//! ranges), a partial frustum drops exactly the off-frustum groups'
//! ranges, the index expansion reproduces the nonindexed fixture's
//! vertex stream byte for byte, and imported vertex splits survive
//! the indexer unwelded.

use std::ops::Range;

use crate::scene_description::PrimitiveGroup;
use crate::submission::SceneBounds;

// ═══════════════ the frustum and the conservative AABB test ═══════════════

/// Six clip planes extracted from a view-projection — the culling
/// consumer's whole view of a camera, light, or MIRRORED camera.
/// Each plane is `[a, b, c, d]` with the INSIDE half-space
/// `a·x + b·y + c·z + d ≥ 0` (the Gribb–Hartmann row sums of the
/// combined matrix, so a point the projection maps inside NDC
/// satisfies every plane).
///
/// THE CONSERVATIVE NEAR PLANE (a documented looseness, by design):
/// the near plane is extracted as `row3 + row2` — the GL-convention
/// bound (`z_ndc ≥ −1`) — rather than the Vulkan `row2`
/// (`z_ndc ≥ 0`). The repo's projections are Vulkan `[0, 1]` depth
/// (`engine-slice`'s `math::perspective`, pinned by its own unit
/// test), for which `row3 + row2` sits at or BEHIND the true near
/// clip: the extracted frustum is a SUPERSET of the rasterized one,
/// so the culler keeps geometry the pipeline would clip — never the
/// reverse (a hole). The left/right/top/bottom planes (`row3 ±
/// row0/row1`) and the far plane (`row3 − row2`) are exact in both
/// conventions. The same looseness covers a caller that hands the
/// model a GL-style matrix.
///
/// Pure: extraction is six row sums.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrustumPlanes {
    planes: [[f32; 4]; 6],
}

impl FrustumPlanes {
    /// Extracts the six planes from a combined view-projection in
    /// the repo's column-major `[[f32; 4]; 4]` storage
    /// (`matrix[column][row]`): plane `r3 ± rc` for the four
    /// side planes and the far, the conservative `r3 + r2` near
    /// (see the type's doc). The planes are NOT normalized — the
    /// AABB test compares against zero, which normalization does
    /// not move.
    pub fn from_view_proj(view_proj: &[[f32; 4]; 4]) -> Self {
        // Row `r` of the clip result, in column-major storage: the
        // row's four factors, one per matrix column.
        let row = |r: usize| {
            [
                view_proj[0][r],
                view_proj[1][r],
                view_proj[2][r],
                view_proj[3][r],
            ]
        };
        let sum = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
        let diff = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
        let w = row(3);
        Self {
            planes: [
                sum(w, row(0)),  // left:  x_ndc ≥ −1
                diff(w, row(0)), // right: x_ndc ≤ 1
                sum(w, row(1)),  // bottom: y_ndc ≥ −1
                diff(w, row(1)), // top:    y_ndc ≤ 1
                sum(w, row(2)),  // near:  the CONSERVATIVE GL bound
                diff(w, row(2)), // far:   z_ndc ≤ 1
            ],
        }
    }

    /// The six planes, in `[left, right, bottom, top, near, far]`
    /// order (the counting oracle's and the tests' inspection
    /// surface).
    pub fn planes(&self) -> &[[f32; 4]; 6] {
        &self.planes
    }
}

/// The CONSERVATIVE AABB-versus-frustum test (the audit's "start
/// with conservative CPU culling"): a box survives when EVERY plane
/// has some corner of the box on its inside half-space — the
/// p-vertex form, evaluated per plane as the box's support point
/// along the plane's outward normal. A box that merely STRADDLES a
/// plane survives (it draws whole — the group is the cull
/// granularity, never the triangle); a box fully behind any single
/// plane is outside. This is the conservative direction: the test
/// keeps everything the rasterizer would draw plus some it would
/// clip, NEVER drops something visible (a hole), and an off-camera
/// shadow caster inside the LIGHT's frustum still contributes
/// through the depth pass's own independent plan. Pure.
pub fn aabb_intersects_frustum(bounds: &SceneBounds, frustum: &FrustumPlanes) -> bool {
    for plane in frustum.planes() {
        // The box's support point along the plane's normal: the
        // corner maximizing `n · p` (componentwise max/min picks).
        let support = [
            if plane[0] >= 0.0 {
                bounds.max[0]
            } else {
                bounds.min[0]
            },
            if plane[1] >= 0.0 {
                bounds.max[1]
            } else {
                bounds.min[1]
            },
            if plane[2] >= 0.0 {
                bounds.max[2]
            } else {
                bounds.min[2]
            },
        ];
        let distance =
            plane[0] * support[0] + plane[1] * support[1] + plane[2] * support[2] + plane[3];
        if distance < 0.0 {
            // The box's nearest corner to this plane is fully
            // outside it: no corner can be inside the frustum.
            return false;
        }
    }
    true
}

// ═══════════════ the surviving-range plan ═══════════════

/// One culling consumer's retained plan buffers (the scratch the
/// frame flow reuses across frames — cleared and refilled per
/// frame, never reallocated in the steady state). The frame flow
/// holds three (the camera, the light, the mirrored camera), one
/// per INDEPENDENT cull.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct PlanBuffers {
    /// The material-sorted surviving ranges — `(material, stream
    /// range)` pairs in material order, merged within each
    /// material: the lit pass's draws (one descriptor bind and one
    /// draw per pair, exactly the landed loop's shape).
    lit: Vec<(u32, Range<u32>)>,
    /// The merged surviving stream spans, ordered and disjoint (the
    /// visible groups' contiguous slices coalesced): the wholesale
    /// draws — the shadow depth pass's and the reflection's.
    merged: Vec<Range<u32>>,
}

/// The frame flow's RETAINED culling scratch — one
/// [`PlanBuffers`] per independent consumer (the camera for the
/// lit/shadowed passes, the light for the depth pass, the mirrored
/// camera for the reflection). Cleared and refilled by
/// [`plan_visible_ranges`] each frame it plans; the flat default (a
/// scene without spatial groups) never touches it.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct CullScratch {
    /// The main camera's plan (the lit and shadowed passes).
    pub camera: PlanBuffers,
    /// The light's plan (the shadow depth pass — independent, so
    /// off-camera casters inside the light's view survive).
    pub light: PlanBuffers,
    /// The mirrored camera's plan (the wet reflection's
    /// mirrored-scene pass).
    pub mirror: PlanBuffers,
}

/// The plan's borrowed output view — the two consumer shapes of one
/// cull: the material-sorted pairs the lit loop draws and the
/// merged wholesale spans the depth and reflection passes draw.
/// Borrowed from the retained [`PlanBuffers`] it was planned into
/// (the scratch reuse), valid until the next plan into those
/// buffers.
#[derive(Debug, Clone, Copy)]
pub struct SurvivingRanges<'a> {
    /// `(material, stream range)` pairs, material order, merged
    /// within each material — the lit pass's draws.
    pub lit: &'a [(u32, Range<u32>)],
    /// The merged surviving stream spans, ordered and disjoint —
    /// the depth and reflection passes' wholesale draws.
    pub merged: &'a [Range<u32>],
}

/// Plans the surviving draw ranges of ONE cull: the groups whose
/// bounds conservatively intersect `frustum` contribute their
/// stream slices, the slices MERGE into contiguous spans (adjacent
/// visible groups coalesce — fewer wholesale draws), and each
/// material's draw range intersects the spans into the
/// material-sorted pairs the lit loop consumes. The output lands in
/// the caller's RETAINED `buffers` (cleared and refilled — the
/// scratch reuse; no steady-state allocation) and is returned as a
/// borrowed view.
///
/// THE CALLER CONTRACT: `groups` is the admitted, non-empty spatial
/// partition (the frame flow plans ONLY when the attached scene
/// carries groups; the flat default passes no plan at all and every
/// pass draws whole, byte-identical to the landed shape), and
/// `table` is the per-material draw table in the LIVE stream's
/// coordinates (vertex ranges on a nonindexed scene, index ranges
/// on an indexed one — [`crate::CornerResources::stream_table`]).
/// An empty `groups` slice is the defended degenerate: the plan
/// keeps everything (the full table), never the reverse.
///
/// THE DIFFERENTIAL (the audit's acceptance, unit-pinned below): an
/// all-seeing frustum produces EXACTLY the unculled table (every
/// material's whole range, one pair per material), and a partial
/// frustum drops EXACTLY the off-frustum groups' ranges — culled
/// and unculled draw lists agree on the visible ranges to the
/// position.
pub fn plan_visible_ranges<'a>(
    buffers: &'a mut PlanBuffers,
    groups: &[PrimitiveGroup],
    table: &[Range<u32>],
    frustum: &FrustumPlanes,
) -> SurvivingRanges<'a> {
    buffers.lit.clear();
    buffers.merged.clear();
    if groups.is_empty() {
        // The defended degenerate (the caller contract keeps the
        // frame flow off this arm): keep everything — the full
        // table, one span over its whole extent.
        let whole = Range {
            start: table.first().map(|range| range.start).unwrap_or(0),
            end: table.last().map(|range| range.end).unwrap_or(0),
        };
        if whole.end > whole.start {
            buffers.merged.push(whole);
        }
        for (material, range) in table.iter().enumerate() {
            buffers.lit.push((material as u32, range.clone()));
        }
        return SurvivingRanges {
            lit: &buffers.lit,
            merged: &buffers.merged,
        };
    }
    // 1. The visible groups' slices, MERGED: the partition is
    //    contiguous, so adjacent visible groups coalesce into one
    //    span (the wholesale draw count is the visible RUN count,
    //    never the visible group count).
    let mut span: Option<Range<u32>> = None;
    for group in groups {
        if !aabb_intersects_frustum(&group.bounds, frustum) {
            continue;
        }
        match span {
            Some(open) if open.end == group.range.start => {
                span = Some(open.start..group.range.end);
            }
            Some(open) => {
                buffers.merged.push(open);
                span = Some(group.range.clone());
            }
            None => span = Some(group.range.clone()),
        }
    }
    if let Some(open) = span {
        buffers.merged.push(open);
    }
    // 2. The material sort: each material's draw range intersected
    //    with the merged spans, in material order (the lit loop's
    //    bind-then-draw shape, one pair per surviving subrange).
    // The merged spans are ordered and disjoint. Seek independently
    // for each material so arbitrary material order remains valid.
    for (material, range) in table.iter().enumerate() {
        let first = buffers
            .merged
            .partition_point(|span| span.end <= range.start);
        for surviving in &buffers.merged[first..] {
            if surviving.start >= range.end {
                break;
            }
            let start = range.start.max(surviving.start);
            let end = range.end.min(surviving.end);
            if start < end {
                buffers.lit.push((material as u32, start..end));
            }
        }
    }
    SurvivingRanges {
        lit: &buffers.lit,
        merged: &buffers.merged,
    }
}

// ═══════════════ the counting oracle ═══════════════

/// The lit pass's DRAW CALL COUNT over a plan (one bind-and-draw per
/// surviving `(material, range)` pair) — the audit's "draw call
/// count", computable CPU-side over the plan itself. The flat
/// default's count is the table's length (one whole-range draw per
/// material); the differential is the plan's pair count against it.
/// Pure.
pub fn draw_call_count(pairs: &[(u32, Range<u32>)]) -> u64 {
    pairs.len() as u64
}

/// The VERTEX INVOCATIONS a set of stream ranges costs — the sum of
/// the ranges' lengths (each stream position is one vertex-shader
/// invocation, fetched through the index buffer on an indexed scene
/// or directly from the vertex stream on the flat one). The audit's
/// "actual vertex invocations": the flat default's cost is the
/// whole stream (`vertex_count` on the flat shape, the stream
/// length on an indexed one — one whole-range draw), the culled
/// cost is the plan's surviving positions. Pure.
pub fn vertex_invocation_count(ranges: &[Range<u32>]) -> u64 {
    ranges
        .iter()
        .map(|range| u64::from(range.end - range.start))
        .sum()
}

/// The plan's VISIBILITY FRACTION — the surviving positions over the
/// whole stream (`1.0` on an empty stream, the vacuous everything).
/// The audit's recorded metric, never a gate. Pure.
pub fn visibility_fraction(surviving: u64, whole: u64) -> f64 {
    if whole == 0 {
        1.0
    } else {
        surviving as f64 / whole as f64
    }
}

// ═══════════════ the population crossover (recorded, never gated) ═══════════════

/// The RECORDED crossover arithmetic (the audit's "establish the
/// population crossover before adding a GPU culling pass or
/// changing the small-scene default"): the indexed-plus-culling
/// form's costs against the flat list's, as plain numbers. NOTHING
/// here gates behavior — the small-scene default stays the flat
/// list until the owner reads these against rig measurements (the
/// GPU frame-time percentiles are owner-rig material; the CPU half
/// is this record).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrossoverRecord {
    /// The flat list's vertex invocations (every authored stream
    /// position, every frame — hardware clipping operates only
    /// after submission).
    pub flat_invocations: u64,
    /// The indexed-plus-culling form's invocations (the surviving
    /// stream positions only).
    pub culled_invocations: u64,
    /// `culled / flat` (below 1.0: the culling wins on invocations;
    /// the flat list's whole-stream draw is the 1.0 anchor).
    pub invocation_ratio: f64,
    /// The flat form's resident geometry bytes (the whole flat
    /// vertex stream).
    pub flat_resident_bytes: u64,
    /// The indexed form's resident geometry bytes (the deduplicated
    /// vertex buffer PLUS the index stream).
    pub indexed_resident_bytes: u64,
    /// `indexed / flat` resident bytes.
    pub memory_ratio: f64,
    /// The BREAK-EVEN VERTEX-REUSE RATIO the index width implies:
    /// the indexed form's resident bytes beat the flat list's
    /// exactly when the stream's reuse (`stream_len / unique
    /// vertices`) exceeds `32 / (32 − width_bytes)` — a 2-byte
    /// index breaks even at ≈ 1.07, a 4-byte one at ≈ 1.14. BELOW
    /// that reuse the index stream costs more memory than the
    /// dedup saves (a mesh with no shared vertices should stay
    /// flat).
    pub break_even_reuse_ratio: f64,
    /// The bytes one index of the compared stream carries (2 or 4).
    pub index_width_bytes: u64,
}

/// Computes the crossover record from the two forms' measured
/// costs: the invocation and memory ratios, and the break-even
/// vertex-reuse ratio the index width implies (`32 / (32 − width)`
/// — see [`CrossoverRecord::break_even_reuse_ratio`]). Pure
/// arithmetic over counts the caller computes from its own fixtures
/// (the flat invocations are the whole stream's positions, the
/// culled ones the plan's surviving positions, the resident bytes
/// the two forms' geometry buffers). RECORDED, never a threshold
/// gate.
pub fn population_crossover(
    flat_invocations: u64,
    culled_invocations: u64,
    flat_resident_bytes: u64,
    indexed_resident_bytes: u64,
    index_width_bytes: u64,
) -> CrossoverRecord {
    let ratio = |part: u64, whole: u64| {
        if whole == 0 {
            1.0
        } else {
            part as f64 / whole as f64
        }
    };
    CrossoverRecord {
        flat_invocations,
        culled_invocations,
        invocation_ratio: ratio(culled_invocations, flat_invocations),
        flat_resident_bytes,
        indexed_resident_bytes,
        memory_ratio: ratio(indexed_resident_bytes, flat_resident_bytes),
        break_even_reuse_ratio: 32.0 / (32.0 - index_width_bytes as f64).max(1.0),
        index_width_bytes,
    }
}

// ═══════════════ the model's own battery ═══════════════

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lit_mesh::{indexed_from_flat, mesh_from_boxes};
    use crate::scene_description::{IndexStream, LitVertex};
    use engine_animation::pod::cast_slice;

    /// The corner-shaped fixture shared by the battery: two boxes
    /// over the ground plate (the audit's own demo shape — 11
    /// quads, 66 flat vertices, the three-material table the landed
    /// admission pins), grouped spatially: the ground quad one
    /// group, each box's five faces one group (a per-building
    /// partition — the authored-world shape the audit culls).
    fn grouped_corner_fixture() -> (Vec<Range<u32>>, Vec<PrimitiveGroup>) {
        let boxes = [
            crate::lit_scene::SceneBox {
                min: [6.0, 0.0, 6.0],
                max: [24.0, 18.0, 24.0],
                material: 1,
            },
            crate::lit_scene::SceneBox {
                min: [-24.0, 0.0, -24.0],
                max: [-6.0, 9.0, -6.0],
                material: 2,
            },
        ];
        let (_, draws) = mesh_from_boxes(&boxes, 24.0, 0.0, 3);
        let groups = vec![
            PrimitiveGroup {
                range: 0..6,
                bounds: SceneBounds {
                    min: [-24.0, 0.0, -24.0],
                    max: [24.0, 0.0, 24.0],
                },
            },
            PrimitiveGroup {
                range: 6..36,
                bounds: SceneBounds {
                    min: [6.0, 0.0, 6.0],
                    max: [24.0, 18.0, 24.0],
                },
            },
            PrimitiveGroup {
                range: 36..66,
                bounds: SceneBounds {
                    min: [-24.0, 0.0, -24.0],
                    max: [-6.0, 9.0, -6.0],
                },
            },
        ];
        (draws, groups)
    }

    /// An ORTHOGRAPHIC view-projection over a world-space box (the
    /// test's own camera kit — the same column-major
    /// `matrix[column][row]` storage the repo's math uses, Vulkan
    /// `[0, 1]` depth: `z_ndc = z/(2·half) + 0.5`): points inside
    /// `world` land inside NDC.
    fn ortho_over(min: [f32; 3], max: [f32; 3]) -> [[f32; 4]; 4] {
        let center = |axis: usize| (min[axis] + max[axis]) / 2.0;
        let half = |axis: usize| ((max[axis] - min[axis]) / 2.0).max(1.0);
        let mut matrix = [[0.0f32; 4]; 4];
        matrix[0][0] = 1.0 / half(0);
        matrix[3][0] = -center(0) / half(0);
        matrix[1][1] = 1.0 / half(1);
        matrix[3][1] = -center(1) / half(1);
        matrix[2][2] = 1.0 / (2.0 * half(2));
        matrix[3][2] = -center(2) / (2.0 * half(2)) + 0.5;
        matrix[3][3] = 1.0;
        matrix
    }

    /// A small world-space box.
    fn box_at(min: [f32; 3], max: [f32; 3]) -> SceneBounds {
        SceneBounds { min, max }
    }

    /// THE CONE EXTRACTION: the repo's own Vulkan `[0, 1]`
    /// perspective (engine-slice `math::perspective`'s form,
    /// replicated device-free) over a rigid view — a box centered
    /// in front of the camera is inside every extracted plane, and
    /// the same box pushed far off the camera's axis is outside the
    /// side planes (the extraction reproduces the projection's own
    /// clip decision on both).
    #[test]
    fn frustum_planes_extract_the_true_camera_cone() {
        let focal = 1.0 / (std::f32::consts::FRAC_PI_3 / 2.0).tan();
        let (near, far) = (0.1_f32, 100.0_f32);
        let mut projection = [[0.0f32; 4]; 4];
        projection[0][0] = focal / (16.0 / 9.0);
        projection[1][1] = focal;
        projection[2][2] = far / (near - far);
        projection[2][3] = -1.0;
        projection[3][2] = near * far / (near - far);
        // The identity view: the camera at the origin looking down
        // −Z (the repo's forward).
        let frustum = FrustumPlanes::from_view_proj(&projection);
        // A box centered on the axis, well inside the cone: inside.
        let centered = box_at([-1.0, -1.0, -12.0], [1.0, 1.0, -10.0]);
        assert!(
            aabb_intersects_frustum(&centered, &frustum),
            "the cone's centered content survives"
        );
        // The same box pushed far off the axis (outside the FOV):
        // outside the side planes.
        let off_axis = box_at([80.0, -1.0, -12.0], [82.0, 1.0, -10.0]);
        assert!(
            !aabb_intersects_frustum(&off_axis, &frustum),
            "content far outside the FOV culls"
        );
        // Behind the FAR plane: outside.
        let beyond_far = box_at([-1.0, -1.0, -200.0], [1.0, 1.0, -150.0]);
        assert!(
            !aabb_intersects_frustum(&beyond_far, &frustum),
            "content beyond the far plane culls"
        );
        // Between the GL-near bound and the TRUE near plane (z ∈
        // (−0.1, −0.05) here: `z_ndc ∈ (−1, 0)` — clipped by the
        // rasterizer's Vulkan near, KEPT by the extracted frustum):
        // SURVIVES the conservative near (the extracted frustum is a
        // superset of the rasterized one — the documented direction:
        // the culler never drops geometry the pipeline might draw).
        let inside_near = box_at([-0.1, -0.1, -0.09], [0.1, 0.1, -0.06]);
        assert!(
            aabb_intersects_frustum(&inside_near, &frustum),
            "the conservative near plane keeps pre-near content (the superset \
             direction — a hole is never acceptable, an extra draw is)"
        );
    }

    /// THE CONSERVATIVE DIRECTION (the audit's "off-camera shadow
    /// casters may still contribute"): a group whose bounds merely
    /// STRADDLE a frustum plane survives — the group is the cull
    /// granularity, never the triangle, so a partially visible
    /// building draws WHOLE.
    #[test]
    fn a_straddling_group_survives_the_conservative_test() {
        let (_, groups) = grouped_corner_fixture();
        // An ortho box covering x ∈ [10, 110]: box 1 (x ∈ [6, 24])
        // straddles the left plane, box 2 (x ∈ [−24, −6]) is fully
        // outside it.
        let frustum =
            FrustumPlanes::from_view_proj(&ortho_over([10.0, -50.0, -50.0], [110.0, 50.0, 50.0]));
        assert!(
            aabb_intersects_frustum(&groups[1].bounds, &frustum),
            "the straddling box survives (the conservative direction)"
        );
        assert!(
            !aabb_intersects_frustum(&groups[2].bounds, &frustum),
            "the fully-off-frustum box culls"
        );
        // The ground plate (x ∈ [−24, 24]) also straddles: whole.
        assert!(aabb_intersects_frustum(&groups[0].bounds, &frustum));
    }

    /// THE CULLED-VS-UNCULLED DIFFERENTIAL (the audit's acceptance):
    /// an all-seeing frustum's surviving ranges equal the unculled
    /// table EXACTLY — one `(material, whole range)` pair per
    /// material, in material order, and the merged spans cover the
    /// whole stream. The visible ranges are the flat default's own
    /// draw list, to the position.
    #[test]
    fn an_all_seeing_camera_keeps_every_group() {
        let (table, groups) = grouped_corner_fixture();
        let mut buffers = PlanBuffers::default();
        let frustum = FrustumPlanes::from_view_proj(&ortho_over(
            [-100.0, -100.0, -100.0],
            [100.0, 100.0, 100.0],
        ));
        let plan = plan_visible_ranges(&mut buffers, &groups, &table, &frustum);
        let expected: Vec<(u32, Range<u32>)> = table
            .iter()
            .enumerate()
            .map(|(material, range)| (material as u32, range.clone()))
            .collect();
        assert_eq!(plan.lit, expected.as_slice(), "equal on visible ranges");
        assert_eq!(plan.merged.len(), 1, "one span over the whole stream");
        assert_eq!(plan.merged[0], 0..66);
        assert_eq!(draw_call_count(plan.lit), 3, "one draw per material");
        assert_eq!(vertex_invocation_count(plan.merged), 66);
    }

    /// THE PARTIAL CULL: a frustum that excludes exactly one group
    /// drops exactly that group's ranges — the surviving pairs are
    /// the table intersected with the visible groups' union, the
    /// dropped material draws NOTHING, and the survivors keep their
    /// whole ranges (group granularity: a surviving group draws
    /// whole). A straddling group survives whole (the conservative
    /// direction pinned above, now through the planner).
    #[test]
    fn an_off_camera_group_drops_only_its_ranges() {
        let (table, groups) = grouped_corner_fixture();
        let mut buffers = PlanBuffers::default();
        // x ∈ [10, 110]: box 2 (group [36, 66)) fully outside; the
        // ground and box 1 (straddling) survive.
        let frustum =
            FrustumPlanes::from_view_proj(&ortho_over([10.0, -50.0, -50.0], [110.0, 50.0, 50.0]));
        let plan = plan_visible_ranges(&mut buffers, &groups, &table, &frustum);
        assert_eq!(
            plan.lit,
            &[(0_u32, 0..6_u32), (1_u32, 6..36_u32)],
            "the ground and the straddling box survive whole; box 2's \
             material draws nothing"
        );
        assert_eq!(
            plan.merged,
            &[Range { start: 0, end: 36 }],
            "the visible groups' contiguous slices merge into one span"
        );
        // The counting oracle over the plan: two draws (the dropped
        // material contributes none), 36 of 66 invocations.
        assert_eq!(draw_call_count(plan.lit), 2);
        assert_eq!(vertex_invocation_count(plan.merged), 36);
        assert!((visibility_fraction(36, 66) - 36.0 / 66.0).abs() < 1e-12);
        // The flat default's counts for the same scene: three
        // draws, 66 invocations — the differential the crossover
        // record consumes.
        assert_eq!(vertex_invocation_count(&[Range { start: 0, end: 66 }]), 66);
    }

    /// THE COUNTING ORACLE (the audit's "actual vertex invocations,
    /// draw call count"): the plan's counts are computable CPU-side
    /// from the ranges themselves — every draw the pass records has
    /// a pair, every invocation a stream position — and the
    /// split-material shape (one material's range cut by a culled
    /// middle group) counts each surviving subrange separately.
    #[test]
    fn the_counting_oracle_counts_draws_and_invocations() {
        // A table whose material 1 spans two groups with a culled
        // group between them (the material-sorted split).
        let table = vec![0..6_u32, 6..60_u32];
        let groups = vec![
            PrimitiveGroup {
                range: 0..6,
                bounds: box_at([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]),
            },
            PrimitiveGroup {
                range: 6..30,
                bounds: box_at([100.0, 0.0, 0.0], [110.0, 10.0, 10.0]),
            },
            PrimitiveGroup {
                range: 30..36,
                bounds: box_at([-500.0, 0.0, 0.0], [-400.0, 10.0, 10.0]),
            },
            PrimitiveGroup {
                range: 36..60,
                bounds: box_at([200.0, 0.0, 0.0], [210.0, 10.0, 10.0]),
            },
        ];
        let mut buffers = PlanBuffers::default();
        // An ortho covering the survivors' x ∈ [0, 210] but NOT the
        // culled group's x ∈ [−500, −400].
        let frustum =
            FrustumPlanes::from_view_proj(&ortho_over([-10.0, -50.0, -50.0], [220.0, 50.0, 50.0]));
        let plan = plan_visible_ranges(&mut buffers, &groups, &table, &frustum);
        assert_eq!(
            plan.merged,
            [0..30, 36..60],
            "the culled middle group splits the surviving spans"
        );
        assert_eq!(
            plan.lit,
            [(0_u32, 0..6_u32), (1_u32, 6..30_u32), (1_u32, 36..60_u32)],
            "material 1 draws TWO surviving subranges (the material sort)"
        );
        assert_eq!(draw_call_count(plan.lit), 3);
        assert_eq!(vertex_invocation_count(&[0..30, 36..60]), 54);
        // The flat default: two draws, 60 invocations.
        assert_eq!(draw_call_count(&[(0_u32, 0..6_u32), (1_u32, 6..60_u32)]), 2);
    }

    /// THE CROSSOVER RECORD (the audit's "establish the population
    /// crossover"): the recorded arithmetic on the corner fixture —
    /// the flat form's 66 invocations and 2 112 resident bytes
    /// against the indexed form's deduplicated 44 vertices (1 408
    /// bytes) plus the 66-index u16 stream (132 bytes), all-visible.
    /// The break-even reuse the u16 width implies (32/30 ≈ 1.067)
    /// sits BELOW the fixture's actual reuse (66/44 = 1.5), so the
    /// indexed form's memory beats the flat list's — a recorded
    /// fact, never a gate (the small-scene default stays flat until
    /// the owner reads it against the rig's frame-time percentiles).
    #[test]
    fn the_visibility_fraction_and_crossover_record() {
        let boxes = [
            crate::lit_scene::SceneBox {
                min: [6.0, 0.0, 6.0],
                max: [24.0, 18.0, 24.0],
                material: 1,
            },
            crate::lit_scene::SceneBox {
                min: [-24.0, 0.0, -24.0],
                max: [-6.0, 9.0, -6.0],
                material: 2,
            },
        ];
        let (flat, _) = mesh_from_boxes(&boxes, 24.0, 0.0, 3);
        let (unique, stream) = indexed_from_flat(&flat);
        assert!(matches!(stream, IndexStream::U16(_)));
        let flat_bytes = flat.len() as u64 * 32;
        let indexed_bytes = unique.len() as u64 * 32 + stream.byte_len();
        let record = population_crossover(66, 66, flat_bytes, indexed_bytes, 2);
        assert_eq!(record.flat_invocations, 66);
        assert_eq!(record.culled_invocations, 66);
        assert!((record.invocation_ratio - 1.0).abs() < 1e-12, "all visible");
        assert_eq!(record.flat_resident_bytes, 66 * 32);
        assert_eq!(record.indexed_resident_bytes, 44 * 32 + 132);
        assert!(
            record.memory_ratio < 1.0,
            "the indexed form's resident bytes beat the flat list's at reuse 1.5 \
             (recorded, never gated): {}",
            record.memory_ratio
        );
        assert!(
            (record.break_even_reuse_ratio - 32.0 / 30.0).abs() < 1e-12,
            "the u16 break-even reuse is 32/(32−2)"
        );
        // The fixture's actual reuse sits above the break-even —
        // the recorded population fact (the quad corners' 1.5).
        let reuse = 66.0f64 / 44.0;
        assert!(reuse > record.break_even_reuse_ratio);
        // A 4-byte stream's break-even is 32/28.
        let wide = population_crossover(66, 66, flat_bytes, indexed_bytes, 4);
        assert!((wide.break_even_reuse_ratio - 32.0 / 28.0).abs() < 1e-12);
        // The visibility fraction's vacuous arm.
        assert_eq!(visibility_fraction(0, 0), 1.0);
    }

    /// THE INDEXED-VS-NONINDEXED DIFFERENTIAL (the audit's
    /// acceptance): the exact-equality indexer over the corner
    /// fixture produces a stream whose EXPANSION reproduces the
    /// nonindexed list byte for byte (the same triangles, the same
    /// fetch order) — the two authoring forms draw the same
    /// primitive set through either table.
    #[test]
    fn the_index_expansion_reproduces_the_flat_stream_byte_for_byte() {
        let boxes = [
            crate::lit_scene::SceneBox {
                min: [6.0, 0.0, 6.0],
                max: [24.0, 18.0, 24.0],
                material: 1,
            },
            crate::lit_scene::SceneBox {
                min: [-24.0, 0.0, -24.0],
                max: [-6.0, 9.0, -6.0],
                material: 2,
            },
        ];
        let (flat, _) = mesh_from_boxes(&boxes, 24.0, 0.0, 3);
        let (unique, stream) = indexed_from_flat(&flat);
        assert_eq!(unique.len(), 44, "four unique vertices per quad");
        assert_eq!(stream.len(), 66, "one index per flat position");
        let expanded = stream.expand_against(&unique, 0..stream.len());
        assert_eq!(expanded.len(), flat.len());
        // BYTE for byte, not merely value-equal.
        assert_eq!(
            cast_slice::<LitVertex, u8>(&expanded),
            cast_slice::<LitVertex, u8>(&flat),
            "the expansion reproduces the flat list byte for byte"
        );
    }

    /// The WIDE arm: a 32-bit stream expands identically (the width
    /// changes the fetch encoding, never the triangles), and the
    /// width selection flips only past the u16 domain.
    #[test]
    fn the_wide_index_stream_expands_identically() {
        // A hand-authored mesh of two triangles sharing ONE vertex
        // position with DIFFERENT UVs (a seam): the stream is
        // authored U32 directly (the importer's wide form).
        let vertices = vec![
            LitVertex {
                pos: [0.0, 0.0, 0.0],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 0.0],
            },
            LitVertex {
                pos: [1.0, 0.0, 0.0],
                normal: [0.0, 1.0, 0.0],
                uv: [1.0, 0.0],
            },
            LitVertex {
                pos: [0.0, 0.0, 1.0],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 1.0],
            },
            // The seam's second face: the SAME corner position, a
            // DIFFERENT UV (the split the indexer must preserve).
            LitVertex {
                pos: [0.0, 0.0, 0.0],
                normal: [0.0, 1.0, 0.0],
                uv: [2.0, 2.0],
            },
            LitVertex {
                pos: [0.0, 0.0, 1.0],
                normal: [0.0, 1.0, 0.0],
                uv: [3.0, 2.0],
            },
            LitVertex {
                pos: [1.0, 0.0, 1.0],
                normal: [0.0, 1.0, 0.0],
                uv: [2.0, 3.0],
            },
        ];
        let stream = IndexStream::U32(vec![0, 1, 2, 3, 4, 5]);
        let expanded = stream.expand_against(&vertices, 0..6);
        assert_eq!(expanded, vertices, "the wide expansion is the identity");
        assert_eq!(stream.byte_len(), 24, "four bytes per index");
        assert_eq!(stream.width_bytes(), 4);
    }

    /// THE SPLIT PRESERVATION (the audit's "preserve imported
    /// vertex splits for UV seams, normals and skin weights"): the
    /// exact-equality indexer merges ONLY byte-identical vertices —
    /// the seam fixture's shared position with differing UVs stays
    /// TWO vertices the stream references individually (NO
    /// WELDING), while the byte-identical corners still merge; the
    /// expansion returns the authored list exactly.
    #[test]
    fn imported_vertex_splits_are_preserved_not_welded() {
        let seam = vec![
            // Face A: three vertices.
            LitVertex {
                pos: [0.0, 0.0, 0.0],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 0.0],
            },
            LitVertex {
                pos: [1.0, 0.0, 0.0],
                normal: [0.0, 1.0, 0.0],
                uv: [1.0, 0.0],
            },
            LitVertex {
                pos: [0.0, 0.0, 1.0],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 1.0],
            },
            // Face B shares the corner POSITION with a different UV
            // and normal (a UV-seam split): welding would break the
            // seam's sampling.
            LitVertex {
                pos: [0.0, 0.0, 0.0],
                normal: [0.0, -1.0, 0.0],
                uv: [5.0, 5.0],
            },
            LitVertex {
                pos: [0.0, 0.0, 1.0],
                normal: [0.0, -1.0, 0.0],
                uv: [6.0, 5.0],
            },
            LitVertex {
                pos: [1.0, 0.0, 1.0],
                normal: [0.0, -1.0, 0.0],
                uv: [5.0, 6.0],
            },
            // A byte-identical REPEAT of face A's second vertex (the
            // duplicated-corner shape the quad builder emits): this
            // one merges.
            LitVertex {
                pos: [1.0, 0.0, 0.0],
                normal: [0.0, 1.0, 0.0],
                uv: [1.0, 0.0],
            },
        ];
        let (unique, stream) = indexed_from_flat(&seam);
        // Six unique: the seam split keeps both [0,0,0] vertices
        // (different normal/UV), and the byte-identical repeat
        // merges with its twin.
        assert_eq!(
            unique.len(),
            6,
            "the seam split stays, the exact repeat merges"
        );
        assert_eq!(stream.len(), 7);
        let expanded = stream.expand_against(&unique, 0..stream.len());
        assert_eq!(
            cast_slice::<LitVertex, u8>(&expanded),
            cast_slice::<LitVertex, u8>(&seam),
            "no welding: the expansion returns the authored splits exactly"
        );
    }

    /// The ALIGNMENT INVARIANT (CA-15 through the planner): every
    /// surviving range boundary sits on a primitive boundary of the
    /// triangle-list topology — the groups' validated alignment and
    /// the planner's whole-span intersections preserve it, so the
    /// culled draws assemble exactly the primitives the whole draws
    /// do (never a split or trailing partial triangle).
    #[test]
    fn surviving_ranges_never_split_a_triangle() {
        let (table, groups) = grouped_corner_fixture();
        let mut buffers = PlanBuffers::default();
        let frustum =
            FrustumPlanes::from_view_proj(&ortho_over([10.0, -50.0, -50.0], [110.0, 50.0, 50.0]));
        let plan = plan_visible_ranges(&mut buffers, &groups, &table, &frustum);
        for (_, range) in plan.lit {
            assert!(range.start.is_multiple_of(3) && range.end.is_multiple_of(3));
        }
        for range in plan.merged {
            assert!(range.start.is_multiple_of(3) && range.end.is_multiple_of(3));
        }
        // The retained scratch is REUSED, not reallocated: planning
        // again into the same buffers keeps the capacity (the
        // steady-state contract the frame flow depends on).
        let capacity = buffers.lit.capacity();
        let frustum_all = FrustumPlanes::from_view_proj(&ortho_over(
            [-100.0, -100.0, -100.0],
            [100.0, 100.0, 100.0],
        ));
        let _ = plan_visible_ranges(&mut buffers, &groups, &table, &frustum_all);
        assert!(
            buffers.lit.capacity() >= capacity,
            "the scratch's capacity survives the replan (the reuse)"
        );
        assert_eq!(buffers.lit.len(), 3);
    }

    #[test]
    fn alternating_visibility_matches_the_exhaustive_intersection() {
        let mut buffers = PlanBuffers::default();
        let frustum = FrustumPlanes::from_view_proj(&ortho_over([-2.; 3], [2.; 3]));
        for n in [64, 256, 1024] {
            let table: Vec<_> = (0..n).map(|i| i * 3..i * 3 + 3).collect();
            let groups: Vec<_> = table
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let x = if i % 2 == 0 { 0. } else { 10. };
                    PrimitiveGroup {
                        range: r.clone(),
                        bounds: box_at([x; 3], [x + 1.; 3]),
                    }
                })
                .collect();
            let mut ns = [0; 128];
            let mut reference_ns = [0; 128];
            let mut expected = Vec::with_capacity(n as usize);
            for (elapsed, reference) in ns.iter_mut().zip(&mut reference_ns) {
                let now = std::time::Instant::now();
                let plan = plan_visible_ranges(&mut buffers, &groups, &table, &frustum);
                *elapsed = now.elapsed().as_nanos();
                let now = std::time::Instant::now();
                expected.clear();
                for (i, r) in table.iter().enumerate() {
                    for span in plan.merged {
                        let range = r.start.max(span.start)..r.end.min(span.end);
                        if !range.is_empty() {
                            expected.push((i as u32, range));
                        }
                    }
                }
                *reference = now.elapsed().as_nanos();
                assert_eq!(plan.lit, expected.as_slice());
                assert_eq!(plan.lit.len(), n as usize / 2);
            }
            ns.sort_unstable();
            reference_ns.sort_unstable();
            println!(
                "materials={n} plan median_ns={} p99_ns={} exhaustive intersections median_ns={} p99_ns={}",
                ns[64], ns[126], reference_ns[64], reference_ns[126]
            );
        }
    }
}
