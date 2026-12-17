//! The GIZMO-2 transform gizmos: the visible, pickable handle
//! geometry for the selected object, the handle pick, the constrained
//! drag math, and the deterministic snap quantization (EDITOR-ROADMAP
//! §8 Phase 2).
//!
//! WHAT THIS MODULE OWNS: the three gizmo forms' GEOMETRY (the
//! translation shafts and plane slabs, the rotation rings, the scale
//! shafts — thin boxes emitted on the world layer beside the object
//! boxes, in the SAME [`SceneVertex`] vocabulary), the PICK over that
//! geometry (the nearest-hit oriented-slab form — one slab test over
//! each handle's box, the ray transformed into the handle's frame,
//! never re-derived in two places), the DRAG MATH the edit machine
//! applies per handle (the axis closest-approach coordinate, the
//! plane intersection, the ring angle, the scale ratio — all
//! anchor-derived pure functions), and the SNAP quantization
//! (libm-free, fixed-order f32 — see [`snap_to_step`]). Pure CPU, no
//! window, no wall clock: the same discipline as [`super::edit`].
//!
//! THE GIZMO FORMS (the Phase-2 design, GIZMO2-DESIGN.md): one mode
//! at a time — W translates (three axis shafts from the box-form
//! pivot plus three plane slabs between the axis pairs), E rotates
//! (three rings, one per Euler axis), R scales (three axis shafts).
//! The modes' handle sets are DISJOINT (a press picks at most one
//! handle unambiguously; within a mode the nearest ray entry wins and
//! an exact tie keeps the lower canonical index — deterministic).
//! The FRAME is world (the current behavior — the basis is the
//! identity) or LOCAL (the selected object's own Euler rotation
//! basis — see [`frame_basis`]; the ancestor boundary that gates it
//! lives in the hub, fail-closed per the standing TRS escalation).
//!
//! DETERMINISM (the house pillar): every constant is an exact f32;
//! the ring beams' frames are the closed-form arc tangent/radial
//! pairs (unit by construction — no normalization on the path); the
//! basis rides engine-core's bit-portable [`sin_cos`] through
//! [`crate::math::camera_rotation`], and the ring drag's angle
//! recovery rides engine-core's bit-portable [`engine_core::atan2`]
//! (the DEAUTH landing — the one recorded residual on the
//! authored-rotation path, closed). The REMAINING host-libm
//! residuals on the input-math chain — [`super::viewport`]'s
//! pointer ray (the half-FOV `tan`, `waypoint_orientation`'s
//! `atan2`/`hypot`) — are the recorded OPEN class
//! [`super::input_math`]'s trace dispositions (they feed the
//! projection and the pick together; the owner's closure call),
//! measured by its cross-platform byte-comparison protocol.
//!
//! THE SNAP LAW: [`snap_to_step`] quantizes a value to multiples of
//! a configured step with NO libm — the round is the saturating
//! f32→i64 cast (a fully specified conversion: truncation toward
//! zero with NaN→0 and saturation at the integer range), applied to
//! the magnitude biased by 0.5 (round-half-away-from-zero). A
//! non-finite input returns unchanged (never laundered into a finite
//! value); a non-positive or non-finite step disables the snap.

use engine_renderer::scene::SceneVertex;

use crate::math::camera_rotation;

/// One gizmo mode's visible form (the W/E/R keys' state).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GizmoMode {
    /// The translation form: three axis shafts plus three plane
    /// slabs (the two-axis handles).
    Translate,
    /// The rotation form: three rings (one per Euler axis).
    Rotate,
    /// The scale form: three axis shafts.
    Scale,
}

/// The frame the handles align to (the L key's state).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GizmoFrame {
    /// The world axes — the current behavior (the basis is the
    /// identity).
    World,
    /// The object's LOCAL axes — its own Euler rotation basis. The
    /// hub refuses this frame while any ancestor contributes
    /// rotation or non-uniform/negative scale (the standing TRS
    /// escalation's fail-closed boundary — deriving the local frame
    /// through such a chain needs the deferred semantics).
    Local,
}

/// One pickable gizmo handle (the press's target — the handle named
/// at the press owns the gesture).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HandleId {
    /// A translation shaft along frame axis `usize`.
    Axis(usize),
    /// A translation plane slab normal to frame axis `usize` (it
    /// drags the OTHER two axes).
    Plane(usize),
    /// A rotation ring around frame axis `usize` (it drags that
    /// Euler component).
    Ring(usize),
    /// A scale shaft along frame axis `usize`.
    ScaleAxis(usize),
}

/// The snap configuration the machine holds (the hub syncs it from
/// the persisted preferences and the momentary Shift toggle): the
/// three per-mode steps — translation and scale in world units,
/// rotation in DEGREES (the human-authored preference unit; the
/// machine consumes [`Self::rotation_step`]'s radians) — and the
/// momentary invert flag (Shift held during a drag toggles the
/// configured snap for that drag). A step of `0.0` disables the
/// mode's snap outright (the ladder's off rung — Shift cannot snap
/// what has no step).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SnapConfig {
    pub translation: f32,
    pub rotation_degrees: f32,
    pub scale: f32,
    /// Whether the momentary toggle inverts the configured steps for
    /// the drag in flight.
    pub invert: bool,
}

impl SnapConfig {
    /// The translation grid step in effect (0 = no snap).
    pub fn translation_step(&self) -> f32 {
        if self.invert { 0.0 } else { self.translation }
    }

    /// The rotation step in effect, in RADIANS (0 = no snap).
    pub fn rotation_step(&self) -> f32 {
        if self.invert {
            0.0
        } else {
            self.rotation_degrees.to_radians()
        }
    }

    /// The scale step in effect (0 = no snap).
    pub fn scale_step(&self) -> f32 {
        if self.invert { 0.0 } else { self.scale }
    }
}

/// The gizmo's pivot offset from the object's composed world
/// translation: the box-form CENTER (the crate's bottom-centre pivot
/// rises by half its height — the same box convention the world
/// layer's object boxes render at, the documented Phase-2 form:
/// a mesh-placed object keeps the box-form pivot).
pub(super) const PIVOT_OFFSET: [f32; 3] = [0.0, viewport_crate_height() / 2.0, 0.0];

/// The crate box's height (the pivot offset's own input — the
/// viewport's constant, restated through a const fn so this module
/// owns no duplicate number).
const fn viewport_crate_height() -> f32 {
    super::viewport::CRATE_HEIGHT
}

/// The translation/scale shaft geometry: the span along the frame
/// axis from the pivot (leaving the pivot's own square clear) and
/// the shaft's half-thickness across it.
const SHAFT_START: f32 = 0.45;
const SHAFT_END: f32 = 1.95;
const SHAFT_HALF: f32 = 0.045;

/// The plane slab geometry: the square's span in the two moved axes
/// (measured from the pivot) and the slab's half-thickness along its
/// normal.
const PLANE_MIN: f32 = 0.55;
const PLANE_MAX: f32 = 1.05;
const PLANE_HALF: f32 = 0.05;

/// The ring geometry: the radius around the pivot, the segment
/// count (fixed — the beam construction is deterministic), and the
/// beam's half-thickness.
const RING_RADIUS: f32 = 1.45;
const RING_SEGMENTS: usize = 24;
const RING_HALF: f32 = 0.05;

/// The handle colors — the conventional RGB-per-axis palette over
/// the editor chrome's accent family (the shaft/slab/ring for axis
/// `i` carries `AXIS_COLORS[i]`; the dragged handle brightens by the
/// fixed multiplier, clamped at 1 — a deterministic constant, never
/// a time-varying effect).
pub(super) const AXIS_COLORS: [[f32; 3]; 3] =
    [[0.91, 0.33, 0.33], [0.38, 0.85, 0.44], [0.36, 0.55, 0.95]];
/// The dragged handle's brightness multiplier.
const ACTIVE_BRIGHTEN: f32 = 1.35;

/// The two frame axes other than `axis`, in ascending order (the
/// plane slab's moved pair and the ring's in-plane basis — one
/// canonical order, never re-derived differently in two places).
pub(super) fn other_axes(axis: usize) -> (usize, usize) {
    match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    }
}

/// The frame basis for a gizmo: the identity for the world frame
/// (the current behavior), or the object's own Euler rotation basis
/// for the local frame — the columns of
/// `camera_rotation(yaw = ry, pitch = rx, roll = rz)` (the ONE
/// tested composition in [`crate::math`]; rotation `[rx, ry, rz]`
/// maps pitch/yaw/roll so the basis column `i` is the image of the
/// unit axis `i` under the object's rotation). Bit-portable through
/// engine-core's `sin_cos`; deterministic (the same triple yields
/// the same bits).
pub(super) fn frame_basis(rotation: [f32; 3], frame: GizmoFrame) -> [[f32; 3]; 3] {
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    match frame {
        GizmoFrame::World => identity,
        GizmoFrame::Local => {
            let rotation_matrix = camera_rotation(rotation[1], rotation[0], rotation[2]);
            std::array::from_fn(|column| {
                [
                    rotation_matrix[column][0],
                    rotation_matrix[column][1],
                    rotation_matrix[column][2],
                ]
            })
        }
    }
}

/// The gizmo pivot for an object at `world` (its composed world
/// translation): the box-form center — see [`PIVOT_OFFSET`].
pub(super) fn gizmo_pivot(world: [f32; 3]) -> [f32; 3] {
    [
        world[0] + PIVOT_OFFSET[0],
        world[1] + PIVOT_OFFSET[1],
        world[2] + PIVOT_OFFSET[2],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale3(vector: [f32; 3], factor: f32) -> [f32; 3] {
    [vector[0] * factor, vector[1] * factor, vector[2] * factor]
}

/// One thin box's pick shape: a center, a frame of three axes (unit
/// by construction), and the half-extents along them.
struct HandleBox {
    center: [f32; 3],
    axes: [[f32; 3]; 3],
    halves: [f32; 3],
}

/// The shaft pick box for frame axis `axis` (the translate and
/// scale forms share the geometry; the handle ID differs).
fn shaft_box(basis: &[[f32; 3]; 3], pivot: [f32; 3], axis: usize) -> HandleBox {
    let mid = (SHAFT_START + SHAFT_END) / 2.0;
    HandleBox {
        center: add(pivot, scale3(basis[axis], mid)),
        axes: [basis[axis], basis[(axis + 1) % 3], basis[(axis + 2) % 3]],
        halves: [(SHAFT_END - SHAFT_START) / 2.0, SHAFT_HALF, SHAFT_HALF],
    }
}

/// The plane slab's pick box for the plane normal to frame axis
/// `normal` (it drags the other two axes).
fn plane_box(basis: &[[f32; 3]; 3], pivot: [f32; 3], normal: usize) -> HandleBox {
    let (a, b) = other_axes(normal);
    let mid = (PLANE_MIN + PLANE_MAX) / 2.0;
    HandleBox {
        center: add(pivot, add(scale3(basis[a], mid), scale3(basis[b], mid))),
        axes: [basis[a], basis[b], basis[normal]],
        halves: [
            (PLANE_MAX - PLANE_MIN) / 2.0,
            (PLANE_MAX - PLANE_MIN) / 2.0,
            PLANE_HALF,
        ],
    }
}

/// One ring segment's pick box: the beam between the segment's end
/// points, framed by the closed-form arc tangent (unit by
/// construction — the chord direction's own trigonometric identity)
/// and the arc radial (unit by construction), with the ring axis as
/// the tube's third direction.
fn ring_segment_box(
    basis: &[[f32; 3]; 3],
    pivot: [f32; 3],
    axis: usize,
    segment: usize,
) -> HandleBox {
    let (e1, e2) = other_axes(axis);
    let step = std::f32::consts::TAU / RING_SEGMENTS as f32;
    let theta = |index: usize| step * index as f32;
    // The arc points and the closed-form frame pairs all ride
    // engine-core's bit-portable sin_cos (never the host f32
    // sin/cos — the house libm discipline; see the module doc).
    let point = |angle: f32| {
        let (sin, cos) = engine_core::sin_cos(angle);
        add(
            pivot,
            add(
                scale3(basis[e1], RING_RADIUS * cos),
                scale3(basis[e2], RING_RADIUS * sin),
            ),
        )
    };
    let start = point(theta(segment));
    let end = point(theta(segment + 1));
    let middle = theta(segment) + step / 2.0;
    // The closed-form unit tangent and radial at the segment's arc
    // midpoint (e1 ⊥ e2, both unit — the pairs are unit without any
    // normalization on the path).
    let (middle_sin, middle_cos) = engine_core::sin_cos(middle);
    let tangent = add(
        scale3(basis[e1], -middle_sin),
        scale3(basis[e2], middle_cos),
    );
    let radial = add(scale3(basis[e1], middle_cos), scale3(basis[e2], middle_sin));
    let chord = sub(end, start);
    HandleBox {
        center: add(start, scale3(chord, 0.5)),
        axes: [tangent, radial, basis[axis]],
        halves: [dot(chord, chord).sqrt() / 2.0, RING_HALF, RING_HALF],
    }
}

/// The oriented slab test over one handle box: the ray transformed
/// into the box's frame, the viewport slab form's own semantics
/// (a zero direction component tests containment; the span clips to
/// the forward half-line; a miss is `None`). Returns the ray ENTRY
/// distance (an origin inside the box enters at 0 — a press on the
/// handle always picks it).
fn box_entry(origin: [f32; 3], direction: [f32; 3], handle: &HandleBox) -> Option<f32> {
    let mut span = [0.0f32, f32::INFINITY];
    for axis in 0..3 {
        let o = dot(sub(origin, handle.center), handle.axes[axis]);
        let d = dot(direction, handle.axes[axis]);
        let half = handle.halves[axis];
        if d == 0.0 {
            if o < -half || o > half {
                return None;
            }
        } else {
            let (near, far) = if d > 0.0 {
                ((-half - o) / d, (half - o) / d)
            } else {
                ((half - o) / d, (-half - o) / d)
            };
            span[0] = span[0].max(near);
            span[1] = span[1].min(far);
        }
    }
    (span[0] <= span[1]).then_some(span[0].max(0.0))
}

/// The handle a finite pick ray reaches in `mode`, if any — the
/// NEAREST hit wins (the smallest ray entry; an exact tie keeps the
/// earlier handle in canonical order — Axis/Plane/Ring 0, 1, 2, the
/// ring segments in index order — deterministic). The modes' handle
/// sets are disjoint by construction, so one pass suffices.
pub(super) fn pick_handle(
    origin: [f32; 3],
    direction: [f32; 3],
    mode: GizmoMode,
    basis: &[[f32; 3]; 3],
    pivot: [f32; 3],
) -> Option<HandleId> {
    let mut best: Option<(f32, HandleId)> = None;
    let mut consider = |handle: HandleId, handle_box: HandleBox| {
        if let Some(entry) = box_entry(origin, direction, &handle_box)
            && best.is_none_or(|(best_entry, _)| entry < best_entry)
        {
            best = Some((entry, handle));
        }
    };
    match mode {
        GizmoMode::Translate => {
            for axis in 0..3 {
                consider(HandleId::Axis(axis), shaft_box(basis, pivot, axis));
            }
            for normal in 0..3 {
                consider(HandleId::Plane(normal), plane_box(basis, pivot, normal));
            }
        }
        GizmoMode::Rotate => {
            for axis in 0..3 {
                for segment in 0..RING_SEGMENTS {
                    consider(
                        HandleId::Ring(axis),
                        ring_segment_box(basis, pivot, axis, segment),
                    );
                }
            }
        }
        GizmoMode::Scale => {
            for axis in 0..3 {
                consider(HandleId::ScaleAxis(axis), shaft_box(basis, pivot, axis));
            }
        }
    }
    best.map(|(_, handle)| handle)
}

/// Emits the gizmo's whole visible form for `mode` into the world
/// layer's warmed buffer (cleared and refilled by the caller's own
/// rebuild — this appends after the object boxes): the handle boxes
/// in canonical order, the dragged handle (`active`) brightened by
/// the fixed multiplier. Deterministic: the same inputs emit the
/// same vertices (the battery pins the count and the bytes).
pub(super) fn push_gizmo(
    vertices: &mut Vec<SceneVertex>,
    mode: GizmoMode,
    basis: &[[f32; 3]; 3],
    pivot: [f32; 3],
    active: Option<HandleId>,
) {
    let mut emit = |handle: HandleId, handle_box: HandleBox| {
        let color = AXIS_COLORS[handle_axis(&handle)];
        let color = if active == Some(handle) {
            [
                (color[0] * ACTIVE_BRIGHTEN).min(1.0),
                (color[1] * ACTIVE_BRIGHTEN).min(1.0),
                (color[2] * ACTIVE_BRIGHTEN).min(1.0),
            ]
        } else {
            color
        };
        push_oriented_box(vertices, &handle_box, color);
    };
    match mode {
        GizmoMode::Translate => {
            for axis in 0..3 {
                emit(HandleId::Axis(axis), shaft_box(basis, pivot, axis));
            }
            for normal in 0..3 {
                emit(HandleId::Plane(normal), plane_box(basis, pivot, normal));
            }
        }
        GizmoMode::Rotate => {
            for axis in 0..3 {
                for segment in 0..RING_SEGMENTS {
                    emit(
                        HandleId::Ring(axis),
                        ring_segment_box(basis, pivot, axis, segment),
                    );
                }
            }
        }
        GizmoMode::Scale => {
            for axis in 0..3 {
                emit(HandleId::ScaleAxis(axis), shaft_box(basis, pivot, axis));
            }
        }
    }
}

/// The handle's color axis (the shaft/ring for frame axis `i` and
/// the plane normal to `i` all carry `AXIS_COLORS[i]` — the plane's
/// color names its NORMAL, the axis it turns off).
fn handle_axis(handle: &HandleId) -> usize {
    match handle {
        HandleId::Axis(axis)
        | HandleId::Plane(axis)
        | HandleId::Ring(axis)
        | HandleId::ScaleAxis(axis) => *axis,
    }
}

/// The gizmo's vertex count for `mode` (the world-layer budget's own
/// census: 36 vertices per handle box, the ring's 24 segments per
/// axis — bounded, per selected object, into the caller's warmed
/// buffer). Test-only: the emission battery pins the count against
/// it (the production path measures nothing — the warmed buffer's
/// own law).
#[cfg(test)]
pub(super) fn vertex_count(mode: GizmoMode) -> usize {
    match mode {
        GizmoMode::Translate => 6 * 36,
        GizmoMode::Rotate => 3 * RING_SEGMENTS * 36,
        GizmoMode::Scale => 3 * 36,
    }
}

/// Emits one oriented box — six faces, six vertices per face, the
/// [`engine_renderer::scene::push_box`] convention generalized to an
/// arbitrary frame (the face shades follow the same multiplier
/// table: the frame's third axis's + face 1.0 and − face 0.45, the
/// second axis's faces 0.80, the first's 0.65 — the depth cue the
/// object boxes carry). The rasterizer draws both sides (no
/// back-face culling on the region pipeline), so the winding is a
/// convention, never a visibility dependency.
fn push_oriented_box(vertices: &mut Vec<SceneVertex>, handle: &HandleBox, color: [f32; 3]) {
    let corner = |signs: [f32; 3]| {
        let mut point = handle.center;
        for (axis, sign) in signs.iter().enumerate() {
            point = add(point, scale3(handle.axes[axis], handle.halves[axis] * sign));
        }
        point
    };
    let shade = |mult: f32| [color[0] * mult, color[1] * mult, color[2] * mult];
    let face = |vertices: &mut Vec<SceneVertex>, quad: [[f32; 3]; 4], color: [f32; 3]| {
        for point in [quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]] {
            vertices.push(SceneVertex {
                pos: point,
                col: color,
            });
        }
    };
    // The push_box sign-quad pattern in the handle frame's own axis
    // order (u, v, w = the frame's 0, 1, 2).
    let face_quads: [([[f32; 3]; 4], f32); 6] = [
        (
            [
                [-1.0, 1.0, 1.0],
                [-1.0, -1.0, 1.0],
                [1.0, -1.0, 1.0],
                [1.0, 1.0, 1.0],
            ],
            1.0,
        ),
        (
            [
                [-1.0, -1.0, -1.0],
                [-1.0, 1.0, -1.0],
                [1.0, 1.0, -1.0],
                [1.0, -1.0, -1.0],
            ],
            0.45,
        ),
        (
            [
                [1.0, 1.0, 1.0],
                [1.0, -1.0, 1.0],
                [1.0, -1.0, -1.0],
                [1.0, 1.0, -1.0],
            ],
            0.80,
        ),
        (
            [
                [-1.0, 1.0, -1.0],
                [-1.0, 1.0, 1.0],
                [-1.0, -1.0, 1.0],
                [-1.0, -1.0, -1.0],
            ],
            0.80,
        ),
        (
            [
                [-1.0, 1.0, -1.0],
                [1.0, 1.0, -1.0],
                [1.0, 1.0, 1.0],
                [-1.0, 1.0, 1.0],
            ],
            0.65,
        ),
        (
            [
                [1.0, -1.0, -1.0],
                [-1.0, -1.0, -1.0],
                [-1.0, -1.0, 1.0],
                [1.0, -1.0, 1.0],
            ],
            0.65,
        ),
    ];
    for (quad, mult) in face_quads {
        face(
            vertices,
            [
                corner(quad[0]),
                corner(quad[1]),
                corner(quad[2]),
                corner(quad[3]),
            ],
            shade(mult),
        );
    }
}

/// The pointer ray's closest-approach coordinate along an axis line
/// through `pivot` (the axis-constrained drag's anchor math): the
/// standard two-line closest point, `None` when the ray runs
/// parallel to the axis (the drag then holds — no coordinate exists
/// to derive). Fixed-order f32; the axis is unit by construction.
pub(super) fn axis_coordinate(
    origin: [f32; 3],
    direction: [f32; 3],
    pivot: [f32; 3],
    axis: [f32; 3],
) -> Option<f32> {
    let w0 = sub(pivot, origin);
    let b = dot(axis, direction);
    let c = dot(direction, direction);
    let d0 = dot(axis, w0);
    let e = dot(direction, w0);
    let denominator = c - b * b;
    if !denominator.is_finite() || denominator.abs() <= f32::EPSILON * c {
        return None;
    }
    let coordinate = (b * e - c * d0) / denominator;
    coordinate.is_finite().then_some(coordinate)
}

/// Where a ray meets the plane through `pivot` with normal `normal`
/// (the plane-constrained drag's and the ring's anchor math): `None`
/// when the ray runs parallel to the plane or meets it behind the
/// eye (the forward half-line discipline the pick holds). Fixed-
/// order f32.
pub(super) fn plane_point(
    origin: [f32; 3],
    direction: [f32; 3],
    pivot: [f32; 3],
    normal: [f32; 3],
) -> Option<[f32; 3]> {
    let denominator = dot(direction, normal);
    if !denominator.is_finite() || denominator.abs() <= f32::EPSILON {
        return None;
    }
    let distance = dot(sub(pivot, origin), normal) / denominator;
    if !distance.is_finite() || distance <= 0.0 {
        return None;
    }
    let point = add(origin, scale3(direction, distance));
    point.iter().all(|value| value.is_finite()).then_some(point)
}

/// The pointer ray's angle in the plane through `pivot` spanned by
/// the orthonormal pair `(e1, e2)` (the ring drag's anchor math):
/// the ray meets the plane, and the meeting point's offset from the
/// pivot recovers its angle through engine-core's bit-portable
/// [`engine_core::atan2`] (the DEAUTH seam swap — the former host
/// `atan2` residual, closed; the pick ray's own `tan`/`hypot`
/// residuals are the OPEN class [`super::input_math`]'s trace
/// dispositions). `None` when the ray misses the plane forward or
/// meets it too close to the pivot for a stable angle (the drag
/// holds).
pub(super) fn ring_angle(
    origin: [f32; 3],
    direction: [f32; 3],
    pivot: [f32; 3],
    e1: [f32; 3],
    e2: [f32; 3],
) -> Option<f32> {
    let normal = [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ];
    let point = plane_point(origin, direction, pivot, normal)?;
    let offset = sub(point, pivot);
    let along = dot(offset, e1);
    let across = dot(offset, e2);
    if along * along + across * across < 1e-8 {
        return None;
    }
    Some(engine_core::atan2(across, along))
}

/// Wraps a ring-drag delta into `(−π, π]` — both ends come from
/// [`ring_angle`] (each in `(−π, π]`), so the raw delta lies in
/// `(−2π, 2π)` and ONE adjustment always suffices (bounded by
/// construction, never a loop).
pub(super) fn wrap_angle(delta: f32) -> f32 {
    if delta > std::f32::consts::PI {
        delta - std::f32::consts::TAU
    } else if delta <= -std::f32::consts::PI {
        delta + std::f32::consts::TAU
    } else {
        delta
    }
}

/// Quantizes `value` to multiples of `step` — the deterministic
/// snap (NO libm): the round is the saturating f32→i64 cast (a
/// fully specified conversion — truncation toward zero, NaN to 0,
/// saturation at the integer range) applied to the step-quotient's
/// magnitude biased by 0.5, i.e. round-half-away-from-zero. A
/// non-positive or non-finite step, or a non-finite value, returns
/// the value unchanged (a snap never launders state the store could
/// not hold, and never invents a step).
pub(super) fn snap_to_step(value: f32, step: f32) -> f32 {
    if step <= 0.0 || !step.is_finite() || !value.is_finite() {
        return value;
    }
    let quotient = value / step;
    // (quotient ± 0.5) as i64 truncates toward zero: floor for the
    // positive bias, ceil for the negative — round-half-away.
    let rounded = if quotient >= 0.0 {
        (quotient + 0.5) as i64
    } else {
        (quotient - 0.5) as i64
    } as f32;
    rounded * step
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The world-frame identity basis (the batteries' default).
    fn world() -> [[f32; 3]; 3] {
        frame_basis([0.0; 3], GizmoFrame::World)
    }

    /// A ray from `eye` toward `target` (the test camera's own
    /// shape — the direction need not be normalized for the slab and
    /// plane math).
    fn ray_toward(eye: [f32; 3], target: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        (eye, sub(target, eye))
    }

    /// The born crate's gizmo pivot (the box-form center at the
    /// origin's crate).
    fn born_pivot() -> [f32; 3] {
        gizmo_pivot([0.0; 3])
    }

    #[test]
    fn the_world_basis_is_identity_and_the_local_basis_follows_rotation() {
        assert_eq!(world(), [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        // A zero rotation's local basis is the identity too.
        let identity = frame_basis([0.0; 3], GizmoFrame::Local);
        for axis in 0..3 {
            for component in 0..3 {
                assert!(
                    (identity[axis][component]
                        - [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]][axis][component])
                        .abs()
                        < 1e-6,
                    "the identity rotation's basis is the identity"
                );
            }
        }
        // A quarter-turn around Y (the Euler yaw): the local X axis
        // turns to −Z, Z to +X (the right-handed yaw), Y holds.
        let yawed = frame_basis([0.0, std::f32::consts::FRAC_PI_2, 0.0], GizmoFrame::Local);
        assert!((yawed[0][0] - 0.0).abs() < 1e-6 && (yawed[0][2] + 1.0).abs() < 1e-6);
        assert!((yawed[2][0] - 1.0).abs() < 1e-6 && (yawed[2][2] - 0.0).abs() < 1e-6);
        assert!((yawed[1][1] - 1.0).abs() < 1e-6);
        // Determinism: the same triple yields the same bits.
        assert_eq!(
            frame_basis([0.3, -0.7, 1.1], GizmoFrame::Local).map(|axis| axis.map(f32::to_bits)),
            frame_basis([0.3, -0.7, 1.1], GizmoFrame::Local).map(|axis| axis.map(f32::to_bits))
        );
    }

    #[test]
    fn the_translate_handles_pick_at_the_designs_press_points() {
        let basis = world();
        let pivot = born_pivot();
        // The +X shaft's mid-span (the design's witness point).
        let (origin, direction) = ray_toward([5.0, 4.0, 7.0], [1.2, 0.5, 0.0]);
        assert_eq!(
            pick_handle(origin, direction, GizmoMode::Translate, &basis, pivot),
            Some(HandleId::Axis(0)),
            "the shaft mid-span picks the +X shaft"
        );
        // The XY plane slab's center (normal to Z).
        let (origin, direction) = ray_toward([5.0, 4.0, 7.0], [0.8, 1.3, 0.0]);
        assert_eq!(
            pick_handle(origin, direction, GizmoMode::Translate, &basis, pivot),
            Some(HandleId::Plane(2)),
            "the plane corner picks the XY slab (normal Z)"
        );
        // A miss: above the whole form, aiming past it.
        let (origin, direction) = ray_toward([5.0, 4.0, 7.0], [0.0, 2.8, -4.1]);
        assert_eq!(
            pick_handle(origin, direction, GizmoMode::Translate, &basis, pivot),
            None,
            "a ray past the form picks nothing"
        );
    }

    #[test]
    fn the_ring_picks_at_its_camera_side_point() {
        let basis = world();
        let pivot = born_pivot();
        // The Y ring's camera-side 45° point (radius 1.45 in the XZ
        // plane through the pivot).
        let point = [
            RING_RADIUS * std::f32::consts::FRAC_1_SQRT_2,
            0.5,
            RING_RADIUS * std::f32::consts::FRAC_1_SQRT_2,
        ];
        let (origin, direction) = ray_toward([5.0, 4.0, 7.0], point);
        assert_eq!(
            pick_handle(origin, direction, GizmoMode::Rotate, &basis, pivot),
            Some(HandleId::Ring(1)),
            "the ring's camera-side point picks the Y ring"
        );
        // The scale form's shaft (the same geometry, its own handle
        // identity).
        let (origin, direction) = ray_toward([5.0, 4.0, 7.0], [1.2, 0.5, 0.0]);
        assert_eq!(
            pick_handle(origin, direction, GizmoMode::Scale, &basis, pivot),
            Some(HandleId::ScaleAxis(0))
        );
    }

    #[test]
    fn the_emission_is_deterministic_and_bounded() {
        let basis = world();
        let pivot = born_pivot();
        for mode in [GizmoMode::Translate, GizmoMode::Rotate, GizmoMode::Scale] {
            let mut first = Vec::new();
            push_gizmo(&mut first, mode, &basis, pivot, None);
            assert_eq!(
                first.len(),
                vertex_count(mode),
                "the census matches the emission"
            );
            let mut second = Vec::new();
            push_gizmo(&mut second, mode, &basis, pivot, None);
            assert_eq!(
                engine_animation::pod::cast_slice::<_, u8>(&first),
                engine_animation::pod::cast_slice::<_, u8>(&second),
                "the same inputs emit the same bytes"
            );
            // Every vertex sits within the form's outer extent of
            // the pivot (the geometry's own bound).
            let extent = SHAFT_END.max(RING_RADIUS + RING_HALF) + SHAFT_HALF;
            for vertex in &first {
                for (component, pivot_axis) in vertex.pos.iter().zip(pivot) {
                    assert!(
                        (component - pivot_axis).abs() <= extent + 1e-3,
                        "the handle geometry stays within its extent"
                    );
                }
            }
        }
        // The active handle brightens exactly the dragged box (the
        // same count, one box's color off the palette).
        let mut active = Vec::new();
        push_gizmo(
            &mut active,
            GizmoMode::Translate,
            &basis,
            pivot,
            Some(HandleId::Axis(0)),
        );
        assert_eq!(active.len(), vertex_count(GizmoMode::Translate));
        let mut plain = Vec::new();
        push_gizmo(&mut plain, GizmoMode::Translate, &basis, pivot, None);
        assert_ne!(
            engine_animation::pod::cast_slice::<_, u8>(&active),
            engine_animation::pod::cast_slice::<_, u8>(&plain),
            "the active handle is visibly distinct"
        );
    }

    /// The snap battery (the libm-free law): exact multiples land on
    /// themselves, halves round away from zero, negatives mirror,
    /// the off steps pass through, non-finite values pass through
    /// unchanged (never laundered), and a huge quotient saturates
    /// rather than panicking.
    #[test]
    fn the_snap_quantization_is_exact_libm_free_and_total() {
        // Exact multiples hold their bits.
        for (value, step) in [(0.5, 0.5), (1.0, 0.5), (-1.5, 0.5), (0.75, 0.25)] {
            assert_eq!(snap_to_step(value, step).to_bits(), value.to_bits());
        }
        // Halves round AWAY from zero (the documented tie rule).
        assert_eq!(snap_to_step(0.25, 0.5), 0.5);
        assert_eq!(snap_to_step(-0.25, 0.5), -0.5);
        assert_eq!(snap_to_step(0.75, 0.5), 1.0);
        assert_eq!(snap_to_step(1.24, 0.5), 1.0);
        assert_eq!(snap_to_step(1.26, 0.5), 1.5);
        // The rotation ladder's shape (radians consumed by the
        // machine, quantized on the DELTA).
        let step = 15.0f32.to_radians();
        assert!(
            (snap_to_step(0.3, step) - step).abs() < 1e-6,
            "a positive delta below the half-step rounds to the step"
        );
        assert_eq!(snap_to_step(0.0, step).to_bits(), 0.0f32.to_bits());
        // Off and invalid steps pass the value through.
        assert_eq!(snap_to_step(1.37, 0.0).to_bits(), 1.37f32.to_bits());
        assert_eq!(snap_to_step(1.37, -0.5).to_bits(), 1.37f32.to_bits());
        // Non-finite values pass through unchanged — a snap never
        // launders state a store could not hold.
        assert!(snap_to_step(f32::NAN, 0.5).is_nan());
        assert_eq!(snap_to_step(f32::INFINITY, 0.5), f32::INFINITY);
        // A huge quotient saturates (the cast's own law) rather than
        // panicking; the finiteness guards up-stream hold the result
        // out of the working state.
        assert!(snap_to_step(1e30, 0.5).is_finite());
        assert!(snap_to_step(-1e30, 0.5).is_finite());
        // Determinism: the same inputs yield the same bits.
        assert_eq!(
            snap_to_step(1.26, 0.5).to_bits(),
            snap_to_step(1.26, 0.5).to_bits()
        );
    }

    /// The ring wrap: every raw delta from two angles in (−π, π]
    /// lands in (−π, π] with the shortest-turn semantics.
    #[test]
    fn the_ring_wrap_lands_in_the_shortest_turn_span() {
        assert_eq!(wrap_angle(0.0).to_bits(), 0.0f32.to_bits());
        assert!((wrap_angle(std::f32::consts::PI) - std::f32::consts::PI).abs() < 1e-6);
        assert!((wrap_angle(-std::f32::consts::PI) - std::f32::consts::PI).abs() < 1e-6);
        assert!(
            (wrap_angle(3.0 * std::f32::consts::FRAC_PI_2) + std::f32::consts::FRAC_PI_2).abs()
                < 1e-6
        );
        assert!(
            (wrap_angle(-3.0 * std::f32::consts::FRAC_PI_2) - std::f32::consts::FRAC_PI_2).abs()
                < 1e-6
        );
    }

    /// The axis coordinate and the plane point (the drag anchor
    /// math): a perpendicular ray lands exactly on the pressed
    /// point's coordinate; a parallel ray and a parallel plane
    /// refuse (the drag holds).
    #[test]
    fn the_axis_and_plane_anchor_math_is_exact_and_refuses_degenerate_rays() {
        let basis = world();
        let pivot = born_pivot();
        // A ray aimed straight at the point 1.2 m along +X from the
        // pivot, from a camera position off the axis: the closest
        // approach lands within the pixel round trip's own error of
        // 1.2 (the batteries drive the real camera ray through the
        // same helper — the machine's witnesses own the tolerance).
        let (origin, direction) = ray_toward([5.0, 4.0, 7.0], [1.2, 0.5, 0.0]);
        let coordinate =
            axis_coordinate(origin, direction, pivot, basis[0]).expect("the ray meets the axis");
        assert!(
            (coordinate - 1.2).abs() < 0.01,
            "the coordinate lands on the press"
        );
        // A ray parallel to the axis refuses.
        assert_eq!(
            axis_coordinate([0.0, 5.0, 0.0], [1.0, 0.0, 0.0], pivot, basis[0]),
            None
        );
        // The plane through the pivot normal to Y (the ground form's
        // own shape): a downward ray meets it at the pivot's XZ.
        let point = plane_point([0.0, 5.0, 0.0], [0.0, -1.0, 0.0], pivot, basis[1])
            .expect("the ray meets the plane");
        assert_eq!(point[1], 0.5);
        // A ray parallel to the plane refuses.
        assert_eq!(
            plane_point([0.0, 5.0, 0.0], [1.0, 0.0, 0.0], pivot, basis[1]),
            None
        );
        // The ring angle: a ray at the ring's 45° point recovers the
        // angle (within the bit-portable atan2 route's own precision).
        let (origin, direction) = ray_toward(
            [5.0, 4.0, 7.0],
            [
                RING_RADIUS * std::f32::consts::FRAC_1_SQRT_2,
                0.5,
                RING_RADIUS * std::f32::consts::FRAC_1_SQRT_2,
            ],
        );
        let angle = ring_angle(origin, direction, pivot, basis[0], basis[2])
            .expect("the ray meets the ring plane");
        assert!((angle - std::f32::consts::FRAC_PI_4).abs() < 0.01);
    }
}
