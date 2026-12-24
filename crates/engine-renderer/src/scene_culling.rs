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

impl crate::SceneProgram {
    /// Replace the spatial partition of a valid, indexed static scene.
    /// Each group stays inside one material and contains at most the
    /// requested number of triangles, in original order. Bounds come
    /// from the fetched positions, including vertices shared across groups.
    /// Rebuild after changing positions, draws or indices.
    ///
    /// This is an authoring step. Smaller groups can reject more geometry
    /// but cost more CPU plane tests and can split draws. Refusal leaves
    /// the previous partition intact. Hand-authored or edited groups can be
    /// checked against the referenced vertices with
    /// [`Self::validate_group_containment`].
    pub fn partition_indexed_draws(
        &mut self,
        max_triangles: std::num::NonZeroU32,
    ) -> Result<(), crate::RendererError> {
        self.validate()?;
        let geometry = self.indexed.as_mut().ok_or_else(|| {
            crate::RendererError::Vulkan("spatial groups require an indexed scene".into())
        })?;
        // u32::MAX is itself a whole number of triangles.
        let step = max_triangles.get().saturating_mul(3);
        let count = geometry
            .draws
            .iter()
            .map(|r| (r.end - r.start).div_ceil(step) as usize)
            .sum();
        geometry.groups.clear();
        geometry.groups.reserve(count);
        let position = |i| self.mesh.vertices[geometry.stream.index(i) as usize].pos;
        for draw in &geometry.draws {
            let mut start = draw.start;
            while start < draw.end {
                let end = start.saturating_add(step).min(draw.end);
                let mut min = position(start);
                let mut max = min;
                for i in start + 1..end {
                    let p = position(i);
                    for axis in 0..3 {
                        min[axis] = min[axis].min(p[axis]);
                        max[axis] = max[axis].max(p[axis]);
                    }
                }
                geometry.groups.push(PrimitiveGroup {
                    range: start..end,
                    bounds: SceneBounds { min, max },
                });
                start = end;
            }
        }
        Ok(())
    }

    /// Strictly checks that every spatial group's AABB contains every
    /// position referenced by its live stream range.
    ///
    /// This is an OPT-IN, slow authoring oracle. Default [`Self::validate`]
    /// and [`Self::admit`] intentionally retain their existing acceptance
    /// domain: finite, ordered bounds are checked there, but containment is
    /// not. Consequently a finite hand-authored AABB can still cull visible
    /// geometry unless the caller requests this check. Changing that default
    /// is a compatibility decision, not a side effect of this method.
    ///
    /// The walk is independent of [`Self::partition_indexed_draws`] and costs
    /// one vertex fetch per grouped stream position. Non-indexed scenes and
    /// indexed scenes without groups pass after ordinary validation.
    pub fn validate_group_containment(&self) -> Result<(), crate::RendererError> {
        self.validate()?;
        let Some(geometry) = &self.indexed else {
            return Ok(());
        };
        for (group_index, group) in geometry.groups.iter().enumerate() {
            for position in group.range.clone() {
                let vertex_index = geometry.stream.index(position);
                let vertex = &self.mesh.vertices[vertex_index as usize];
                for axis in 0..3 {
                    let coordinate = vertex.pos[axis];
                    if coordinate < group.bounds.min[axis] || coordinate > group.bounds.max[axis] {
                        return Err(crate::RendererError::Vulkan(format!(
                            "the scene's spatial group {group_index} bounds do not contain \
                             stream position {position} (vertex {vertex_index}) on axis {axis}: \
                             coordinate {coordinate} is outside [{}, {}]",
                            group.bounds.min[axis], group.bounds.max[axis]
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}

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
    /// `|row3| + |rowN|` for each extracted plane. These original-row
    /// magnitudes scale the conservative floating-point allowance at the
    /// support point; the rounded plane coefficients alone cannot bound the
    /// extraction error after cancellation.
    magnitudes: [[f32; 4]; 6],
}

impl FrustumPlanes {
    /// Extracts the six planes from a combined view-projection in
    /// the repo's column-major `[[f32; 4]; 4]` storage
    /// (`matrix[column][row]`): plane `r3 ± rc` for the four
    /// side planes and the far, the conservative `r3 + r2` near
    /// (see the type's doc). The planes are NOT normalized. The AABB
    /// test uses a scale-aware conservative roundoff allowance, which
    /// normalization would also leave scale-equivalent.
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
        let magnitude = |a: [f32; 4], b: [f32; 4]| {
            [
                a[0].abs() + b[0].abs(),
                a[1].abs() + b[1].abs(),
                a[2].abs() + b[2].abs(),
                a[3].abs() + b[3].abs(),
            ]
        };
        let (right, up, depth, w) = (row(0), row(1), row(2), row(3));
        Self {
            planes: [
                sum(w, right),  // left:  x_ndc ≥ −1
                diff(w, right), // right: x_ndc ≤ 1
                sum(w, up),     // bottom: y_ndc ≥ −1
                diff(w, up),    // top:    y_ndc ≤ 1
                sum(w, depth),  // near:  the CONSERVATIVE GL bound
                diff(w, depth), // far:   z_ndc ≤ 1
            ],
            magnitudes: [
                magnitude(w, right),
                magnitude(w, right),
                magnitude(w, up),
                magnitude(w, up),
                magnitude(w, depth),
                magnitude(w, depth),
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
/// clip. Visible geometry is retained when the bounds contain it and
/// roundoff is within the documented allowance. An off-camera shadow
/// caster inside the LIGHT's frustum still contributes through the depth
/// pass's own independent plan. Hand-authored bounds can violate that containment precondition;
/// use [`crate::SceneProgram::validate_group_containment`] as the strict
/// opt-in oracle. A scale-aware eight-ulp allowance keeps extraction and
/// evaluation roundoff on the conservative (extra-draw) side at tangencies.
/// Finite allowances are also capped to eight ulps of the distance and
/// rounded-product magnitude (floored at one), so original-row scale cannot
/// create an enormous absolute tolerance. If that scale overflows, an f64
/// evaluation-only allowance is used; if the
/// rounded products are also non-finite, the archived base sign test,
/// including its NaN retain behavior, is the finite last resort. No infinity
/// clamp or new cull-on-NaN policy is introduced.
/// Pure.
pub fn aabb_intersects_frustum(bounds: &SceneBounds, frustum: &FrustumPlanes) -> bool {
    for (index, plane) in frustum.planes().iter().enumerate() {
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
        let products = [
            plane[0] * support[0],
            plane[1] * support[1],
            plane[2] * support[2],
            plane[3],
        ];
        let distance = products[0] + products[1] + products[2] + products[3];
        // Extraction and evaluation both round. Bound their scale with the
        // original row magnitudes as well as the rounded products, then keep
        // an eight-ulp near-zero region INSIDE. This can retain a few extra
        // draws at a tangent instead of treating near-zero cancellation as
        // proof of separation. The operation order is fixed and uses no libm
        // calls.
        let mut scale = 0.0f32;
        for axis in 0..4 {
            let coordinate = if axis < 3 { support[axis] } else { 1.0 };
            scale += products[axis].abs() + frustum.magnitudes[index][axis] * coordinate.abs();
        }
        let allowance = 8.0 * f32::EPSILON * scale;
        if allowance.is_finite() {
            // Keep the extraction/evaluation bound when it is smaller, but
            // never let original-row scale turn a few-ulp tangent tolerance
            // into an enormous absolute one. The floor preserves the ordinary
            // near-zero tangent correction; non-finite fallbacks are unchanged.
            let evaluation_magnitude = products
                .iter()
                .fold(distance.abs(), |magnitude, product| {
                    magnitude.max(product.abs())
                })
                .max(1.0);
            let bounded_allowance =
                allowance.min(8.0 * f32::EPSILON * evaluation_magnitude);
            if distance < -bounded_allowance {
                // The support point is outside by more than the conservative
                // extraction/evaluation allowance: no corner can be inside.
                return false;
            }
        } else {
            // Finite inputs can overflow the original-row magnitude term.
            // Rebuild an evaluation-only allowance in f64 from the rounded
            // products instead of clamping the scale or retaining every draw.
            // The fixed summation order is deterministic and uses no libm.
            let wide_scale = products
                .iter()
                .fold(0.0f64, |total, product| total + f64::from(product.abs()));
            let wide_allowance = 8.0 * f64::from(f32::EPSILON) * wide_scale;
            if wide_allowance.is_finite() {
                let wide_distance = products
                    .iter()
                    .fold(0.0f64, |total, product| total + f64::from(*product));
                if wide_distance < -wide_allowance {
                    return false;
                }
            } else if distance < 0.0 {
                // The rounded products themselves are non-finite. Preserve the
                // archived base sign decision as the finite last resort: negative
                // infinity culls, while positive infinity and NaN follow the
                // base retain comparison. No infinite allowance is manufactured.
                return false;
            }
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
/// on an indexed one — `crate::CornerResources::stream_table`).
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
    //    The merged spans are ordered and disjoint by construction;
    //    the table's order is NOT assumed, so the intersection picks
    //    the cheaper of the two order-preserving paths (see
    //    `intersect_material_ranges`).
    intersect_material_ranges(&mut buffers.lit, &buffers.merged, table);
    SurvivingRanges {
        lit: &buffers.lit,
        merged: &buffers.merged,
    }
}

// ═══════════════ the material-range × span intersection ═══════════════

/// Whether `table`'s ranges start in non-decreasing order — the
/// production [`crate::scene_description::DrawTable`] shape
/// (material order, contiguous, covering) and the precondition for
/// the linear sweep. The planner does NOT require it: an arbitrary
/// material order takes the indexed seek below.
fn ranges_start_sorted(table: &[Range<u32>]) -> bool {
    table.windows(2).all(|pair| pair[0].start <= pair[1].start)
}

/// `floor(log2(n))` (0 for `n <= 1`) — the seek's per-range probe
/// bound in the [`sweep_is_cheaper`] cost model.
fn floor_log2(n: usize) -> u32 {
    if n <= 1 {
        0
    } else {
        (usize::BITS - 1) - n.leading_zeros()
    }
}

/// THE STRUCTURE CHOICE, measured: the merged spans are ordered and
/// disjoint, so a range's intersections are one contiguous slice of
/// them. Two order-preserving ways to find that slice exist:
///
/// - the INDEXED SEEK — a binary search per material, O(log S) span
///   probes, valid for ANY material order (the retained
///   generality);
/// - the SWEEP — one monotone cursor across the spans for all
///   materials, O(R + S) inspections, valid when the table's starts
///   are non-decreasing (the production shape).
///
/// The sweep only wins when its span-advance inspections beat the
/// seek's probes: with the compiled THREE-material table a sparse
/// visibility pattern leaves hundreds of thousands of spans, and
/// the seek's ~3·log2(S) probes crush an O(S) sweep. The audited
/// one-material-per-group shape is the opposite (R ≈ S), where the
/// sweep wins. Both produce the identical material-ordered pairs.
fn sweep_is_cheaper(ranges: usize, spans: usize) -> bool {
    if spans == 0 {
        return false;
    }
    let seek_probes = (ranges as u64).saturating_mul(u64::from(floor_log2(spans)) + 1);
    let sweep_inspections = (spans as u64).saturating_add(ranges as u64);
    sweep_inspections < seek_probes
}

/// Whether `table` takes the sweep: its starts must be ordered, and
/// the measured cost model must prefer it.
fn use_sweep(table: &[Range<u32>], merged: &[Range<u32>]) -> bool {
    ranges_start_sorted(table) && sweep_is_cheaper(table.len(), merged.len())
}

/// The material sort's two paths behind one selection. Both emit
/// exactly the old nested loop's pairs — material order, then span
/// order within the material — so the output is bit-identical to
/// the exhaustive oracle (the tests' differential).
fn intersect_material_ranges(
    lit: &mut Vec<(u32, Range<u32>)>,
    merged: &[Range<u32>],
    table: &[Range<u32>],
) {
    if use_sweep(table, merged) {
        sweep_material_ranges::<false>(lit, merged, table);
    } else {
        seek_material_ranges::<false>(lit, merged, table);
    }
}

/// The INDEXED SEEK: each material independently binary-searches the
/// first span ending past its start, then walks the intersecting
/// slice. Arbitrary material order stays valid — every range seeks
/// on its own. The binary search is written out (rather than
/// `partition_point`) so the test census can count its probes.
/// (review LOW-2 truth-up) The base-seek comparison column in the
/// PR body counts THIS written-out probe shape; the true 64766cfb
/// base rode `std::partition_point`, whose measured counts on the
/// same fixture are HIGHER (384/2048/10240 probes → totals
/// 478/2430/11774 → 3.8/4.8/5.8x below the sweep) — the published
/// seek-base ratios are therefore conservative, never overstated.
fn seek_material_ranges<const COUNT: bool>(
    lit: &mut Vec<(u32, Range<u32>)>,
    merged: &[Range<u32>],
    table: &[Range<u32>],
) {
    for (material, range) in table.iter().enumerate() {
        let mut lo = 0usize;
        let mut hi = merged.len();
        while lo < hi {
            if COUNT {
                note_probe();
            }
            let mid = lo + (hi - lo) / 2;
            if merged[mid].end <= range.start {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut index = lo;
        while index < merged.len() {
            if COUNT {
                note_visit();
            }
            let surviving = &merged[index];
            if surviving.start >= range.end {
                break;
            }
            let start = range.start.max(surviving.start);
            let end = range.end.min(surviving.end);
            if start < end {
                lit.push((material as u32, start..end));
                if COUNT {
                    note_emit();
                }
            }
            index += 1;
        }
    }
}

/// The SWEEP: one monotone cursor across the ordered, disjoint
/// spans for every material in table order. Requires non-decreasing
/// range starts ([`ranges_start_sorted`]); the cursor never rewinds,
/// so a span that ended at or before an earlier range's start can
/// never intersect a later one. Within each material the walk emits
/// the same ordered intersections the seek does.
fn sweep_material_ranges<const COUNT: bool>(
    lit: &mut Vec<(u32, Range<u32>)>,
    merged: &[Range<u32>],
    table: &[Range<u32>],
) {
    let mut first = 0usize;
    for (material, range) in table.iter().enumerate() {
        while first < merged.len() && merged[first].end <= range.start {
            if COUNT {
                note_advance();
            }
            first += 1;
        }
        let mut index = first;
        while index < merged.len() {
            if COUNT {
                note_visit();
            }
            let surviving = &merged[index];
            if surviving.start >= range.end {
                break;
            }
            let start = range.start.max(surviving.start);
            let end = range.end.min(surviving.end);
            if start < end {
                lit.push((material as u32, start..end));
                if COUNT {
                    note_emit();
                }
            }
            index += 1;
        }
    }
}

/// The test-only comparison census (the charter's "count range×span
/// comparisons"): binary-search probes, sweep advances, inner-loop
/// span visits and emitted pairs. Compiled out of every non-test
/// build — the production paths call the same functions with
/// `COUNT = false`, so the counters cost nothing outside tests.
#[cfg(test)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct IntersectionCensus {
    probes: u64,
    advances: u64,
    visits: u64,
    emits: u64,
}

#[cfg(test)]
mod census {
    use std::cell::Cell;

    use super::IntersectionCensus;

    thread_local! {
        static CENSUS: Cell<IntersectionCensus> = const { Cell::new(IntersectionCensus {
            probes: 0,
            advances: 0,
            visits: 0,
            emits: 0,
        }) };
    }

    pub(super) fn reset() {
        CENSUS.with(|cell| cell.set(IntersectionCensus::default()));
    }

    pub(super) fn take() -> IntersectionCensus {
        let census = CENSUS.with(Cell::get);
        reset();
        census
    }

    fn update(f: impl FnOnce(&mut IntersectionCensus)) {
        CENSUS.with(|cell| {
            let mut census = cell.get();
            f(&mut census);
            cell.set(census);
        });
    }

    pub(super) fn probe() {
        update(|census| census.probes += 1);
    }

    pub(super) fn advance() {
        update(|census| census.advances += 1);
    }

    pub(super) fn visit() {
        update(|census| census.visits += 1);
    }

    pub(super) fn emit() {
        update(|census| census.emits += 1);
    }
}

#[inline]
fn note_probe() {
    #[cfg(test)]
    census::probe();
}

#[inline]
fn note_advance() {
    #[cfg(test)]
    census::advance();
}

#[inline]
fn note_visit() {
    #[cfg(test)]
    census::visit();
}

#[inline]
fn note_emit() {
    #[cfg(test)]
    census::emit();
}

/// The measured twin of [`intersect_material_ranges`]: the same
/// selection and the same path, with the census armed. Test-only.
#[cfg(test)]
fn measured_intersections(
    lit: &mut Vec<(u32, Range<u32>)>,
    merged: &[Range<u32>],
    table: &[Range<u32>],
) -> IntersectionCensus {
    census::reset();
    if use_sweep(table, merged) {
        sweep_material_ranges::<true>(lit, merged, table);
    } else {
        seek_material_ranges::<true>(lit, merged, table);
    }
    census::take()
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

    /// The test table/span vector type (the clippy type-complexity
    /// alias) and the one-element literal (the single-range-in-vec
    /// lint's named form).
    type Ranges = Vec<Range<u32>>;

    fn one_span(range: Range<u32>) -> Ranges {
        vec![range]
    }

    /// The old nested-loop material sort — the DIFFERENTIAL ORACLE
    /// (kept verbatim in shape: every material × every span, in
    /// order, no seek and no sweep). The charter's bit-identity bar
    /// is equality against THIS path.
    fn exhaustive_intersections(
        merged: &[Range<u32>],
        table: &[Range<u32>],
    ) -> Vec<(u32, Range<u32>)> {
        let mut expected = Vec::new();
        for (material, range) in table.iter().enumerate() {
            for span in merged {
                let start = range.start.max(span.start);
                let end = range.end.min(span.end);
                if start < end {
                    expected.push((material as u32, start..end));
                }
            }
        }
        expected
    }

    /// Every selected path equals the exhaustive oracle, in order,
    /// for one case. `sweep_valid` marks the sweep's precondition
    /// (non-decreasing table starts); the seek is always valid.
    fn check_against_exhaustive(merged: &[Range<u32>], table: &[Range<u32>], sweep_valid: bool) {
        let expected = exhaustive_intersections(merged, table);
        let mut adaptive = Vec::new();
        intersect_material_ranges(&mut adaptive, merged, table);
        assert_eq!(
            adaptive, expected,
            "adaptive path, merged={merged:?} table={table:?}"
        );
        let mut sought = Vec::new();
        seek_material_ranges::<false>(&mut sought, merged, table);
        assert_eq!(
            sought, expected,
            "seek path, merged={merged:?} table={table:?}"
        );
        if sweep_valid {
            assert!(ranges_start_sorted(table), "the sweep's precondition");
            let mut swept = Vec::new();
            sweep_material_ranges::<false>(&mut swept, merged, table);
            assert_eq!(
                swept, expected,
                "sweep path, merged={merged:?} table={table:?}"
            );
        }
    }

    /// Deterministic xorshift — the fuzz's only randomness (no
    /// dependency, replayable from its seed).
    fn xorshift(state: &mut u64) -> u64 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x
    }

    /// Random ordered, non-adjacent spans (the merged-span
    /// invariant), including the empty set.
    fn random_spans(state: &mut u64, max_spans: usize) -> Vec<Range<u32>> {
        let count = (xorshift(state) % (max_spans as u64 + 1)) as usize;
        let mut spans = Vec::with_capacity(count);
        let mut cursor = 0u32;
        for _ in 0..count {
            let start = cursor + (xorshift(state) % 5) as u32;
            let len = 1 + (xorshift(state) % 8) as u32;
            spans.push(start..start + len);
            cursor = start + len + 1;
        }
        spans
    }

    /// Random material ranges (empty ones included), sorted by start
    /// on request — the production order when `sorted`.
    fn random_table(
        state: &mut u64,
        extent: u32,
        max_ranges: usize,
        sorted: bool,
    ) -> Vec<Range<u32>> {
        let count = (xorshift(state) % (max_ranges as u64 + 1)) as usize;
        let mut table: Vec<Range<u32>> = (0..count)
            .map(|_| {
                let a = (xorshift(state) % u64::from(extent + 1)) as u32;
                let b = (xorshift(state) % u64::from(extent + 1)) as u32;
                a.min(b)..a.max(b)
            })
            .collect();
        if sorted {
            table.sort_by_key(|range| range.start);
        }
        table
    }

    /// THE DIFFERENTIAL (the charter's RED-first oracle): the
    /// adaptive path, the seek and the sweep all reproduce the old
    /// nested loop's pairs bit-for-bit — sparse, dense, overlapping,
    /// disjoint, zero-draw, complete-overlap, boundary-clipped,
    /// unsorted-table and 500 deterministic fuzz cases.
    #[test]
    fn the_sweep_and_seek_match_the_exhaustive_material_intersection() {
        let cases: Vec<(Ranges, Ranges)> = vec![
            // No spans / no ranges.
            (vec![], one_span(0..3)),
            (one_span(0..10), vec![]),
            // Complete overlap.
            (one_span(0..10), one_span(0..10)),
            // One span, many relations: cover, interior, touching,
            // empty (draws nothing).
            (vec![0..10, 20..30], vec![0..30, 5..25, 10..20, 20..20]),
            // Zero draws: the ranges miss the spans entirely.
            (one_span(0..10), vec![20..30, 30..40]),
            // Boundary clips: exact edges, one past, one inside.
            (
                vec![10..20, 30..40],
                vec![10..20, 9..21, 11..19, 20..30, 20..29, 29..31],
            ),
            // Overlapping material ranges (multi-material groups).
            (vec![0..10, 20..30], vec![0..15, 5..25, 10..30]),
            // Adjacent ranges and spans at every shared edge.
            (
                vec![0..3, 6..9, 12..15],
                vec![0..3, 3..6, 6..9, 9..12, 12..15],
            ),
        ];
        for (merged, table) in &cases {
            check_against_exhaustive(merged, table, ranges_start_sorted(table));
        }
        // An UNSORTED material table: the adaptive path must not
        // sweep (the seek retains the old generality) and must match.
        let merged = vec![0..10, 20..30];
        let unsorted = vec![20..30, 0..10, 5..25];
        assert!(!ranges_start_sorted(&unsorted));
        assert!(!use_sweep(&unsorted, &merged));
        check_against_exhaustive(&merged, &unsorted, false);
        // The deterministic fuzz.
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        for _ in 0..500 {
            let spans = random_spans(&mut state, 12);
            let extent = spans.last().map_or(8, |span| span.end + 4);
            let sorted_table = random_table(&mut state, extent, 12, true);
            check_against_exhaustive(&spans, &sorted_table, true);
            let arbitrary_table = random_table(&mut state, extent, 12, false);
            let ordered = ranges_start_sorted(&arbitrary_table);
            check_against_exhaustive(&spans, &arbitrary_table, ordered);
        }
    }

    /// The audited fixture's shape: one material and one 3-vertex
    /// group per material, alternating visibility — `n` ranges, `n/2`
    /// disjoint spans, `n/2` emitted draws.
    fn alternating_fixture(n: u32) -> (Vec<Range<u32>>, Vec<Range<u32>>) {
        let table: Vec<_> = (0..n).map(|i| i * 3..i * 3 + 3).collect();
        let merged: Vec<_> = (0..n).step_by(2).map(|i| i * 3..i * 3 + 3).collect();
        (merged, table)
    }

    fn measured(
        merged: &[Range<u32>],
        table: &[Range<u32>],
    ) -> (Vec<(u32, Range<u32>)>, IntersectionCensus) {
        let mut lit = Vec::new();
        let census = measured_intersections(&mut lit, merged, table);
        (lit, census)
    }

    /// THE AUDITED-COUNT RE-RUN (64/256/1,024 groups): the old
    /// nested loop made 2,048/32,768/524,288 intersection checks;
    /// the selected structure's TOTAL span inspections stay within a
    /// linear bound of the group count. This is the RED test: it
    /// fails on the seek-only base (the binary probes alone exceed
    /// the bound) and passes with the sweep.
    #[test]
    fn the_ordered_many_material_sweep_stays_within_a_linear_comparison_bound() {
        for n in [64u32, 256, 1024] {
            let (merged, table) = alternating_fixture(n);
            let (lit, census) = measured(&merged, &table);
            assert_eq!(lit, exhaustive_intersections(&merged, &table));
            let total = census.probes + census.advances + census.visits;
            let audited_checks = u64::from(n) * merged.len() as u64;
            println!(
                "alternating groups={n} spans={} ranges={n} probes={} advances={} visits={} emits={} TOTAL={total} audited_checks={audited_checks}",
                merged.len(),
                census.probes,
                census.advances,
                census.visits,
                census.emits,
            );
            assert_eq!(census.emits, u64::from(n / 2));
            assert!(
                total <= 4 * u64::from(n),
                "linear comparison bound at {n} groups: {total} > {}",
                4 * n
            );
            assert!(
                use_sweep(&table, &merged),
                "the many-material shape takes the sweep"
            );
        }
    }

    /// THE K-SLOPE BATTERY: doubling the groups doubles the work —
    /// per-material comparisons stay flat (bounded), never the
    /// audited O(K) growth per material.
    #[test]
    fn comparison_cost_is_flat_per_material_as_groups_double() {
        for n in [64u32, 128, 256, 512, 1024, 2048, 4096, 8192] {
            let (merged, table) = alternating_fixture(n);
            let (lit, census) = measured(&merged, &table);
            assert_eq!(lit, exhaustive_intersections(&merged, &table));
            let total = census.probes + census.advances + census.visits;
            let per_material = total as f64 / f64::from(n);
            println!(
                "K-slope groups={n} spans={} probes={} advances={} visits={} emits={} total={total} per_material={per_material:.3}",
                merged.len(),
                census.probes,
                census.advances,
                census.visits,
                census.emits,
            );
            assert!(
                per_material <= 4.0,
                "flat-or-bounded per-material comparisons at {n}: {per_material:.3}"
            );
        }
    }

    /// THE PRODUCTION SHAPE: the compiled three-material table over
    /// sparse alternating spans. The sweep would be O(spans) per
    /// material, so the measured selection keeps the seek: probes
    /// stay logarithmically bounded and visits stay at the emitted
    /// intersections plus one break per material.
    #[test]
    fn the_three_material_sparse_shape_stays_logarithmically_bounded() {
        for n in [64u32, 256, 1024, 4096] {
            let table = vec![0..n, n..2 * n, 2 * n..3 * n];
            let merged: Vec<_> = (0..n).step_by(2).map(|i| i * 3..i * 3 + 3).collect();
            let (lit, census) = measured(&merged, &table);
            assert_eq!(lit, exhaustive_intersections(&merged, &table));
            assert!(
                !use_sweep(&table, &merged),
                "the sparse production shape seeks"
            );
            let probe_bound = 3 * (u64::from(floor_log2(merged.len())) + 1);
            println!(
                "sparse groups={n} spans={} probes={} (bound {probe_bound}) visits={} emits={} advances={}",
                merged.len(),
                census.probes,
                census.visits,
                census.emits,
                census.advances,
            );
            assert_eq!(census.advances, 0, "the seek advances no sweep cursor");
            assert!(
                census.probes <= probe_bound,
                "logarithmic probe bound at {n}: {} > {probe_bound}",
                census.probes
            );
            assert!(
                census.visits <= census.emits + 3,
                "one non-emitting break per material at most: {} > {} + 3",
                census.visits,
                census.emits
            );
        }
    }

    /// THE ALL-VISIBLE WORST CASE, reported separately (the
    /// charter's acceptance): one merged span, every material draws.
    /// One probe + one visit per material, linear; the retained
    /// scratch's capacity is the memory the plan costs.
    #[test]
    fn the_all_visible_worst_case_is_linear_and_reports_its_memory() {
        for n in [64u32, 256, 1024] {
            let table: Vec<_> = (0..n).map(|i| i * 3..i * 3 + 3).collect();
            let groups: Vec<_> = table
                .iter()
                .map(|range| PrimitiveGroup {
                    range: range.clone(),
                    bounds: box_at([-10.0; 3], [10.0; 3]),
                })
                .collect();
            let mut buffers = PlanBuffers::default();
            let frustum = FrustumPlanes::from_view_proj(&ortho_over([-100.0; 3], [100.0; 3]));
            let plan = plan_visible_ranges(&mut buffers, &groups, &table, &frustum);
            assert_eq!(plan.lit.len(), n as usize);
            assert_eq!(plan.merged.len(), 1);
            assert_eq!(plan.merged[0], 0..n * 3);
            let merged = plan.merged.to_vec();
            let (lit, census) = measured(&merged, &table);
            assert_eq!(lit, plan.lit);
            let total = census.probes + census.advances + census.visits;
            let lit_bytes = buffers.lit.capacity() * std::mem::size_of::<(u32, Range<u32>)>();
            let merged_bytes = buffers.merged.capacity() * std::mem::size_of::<Range<u32>>();
            println!(
                "all-visible groups={n} probes={} advances={} visits={} emits={} TOTAL={total} lit_capacity={} merged_capacity={} retained_bytes={}",
                census.probes,
                census.advances,
                census.visits,
                census.emits,
                buffers.lit.capacity(),
                buffers.merged.capacity(),
                lit_bytes + merged_bytes,
            );
            assert_eq!(census.emits, u64::from(n));
            assert!(
                total <= 2 * u64::from(n),
                "one probe + one visit per material at {n}: {total}"
            );
        }
    }
}
