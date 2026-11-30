//! The M2 editor viewport: the reference room composed onto the
//! renderer's REGION route — unlit, resident, in the dry viewport
//! (EDITOR-ROADMAP M2 stage A; the §3.1 unlit-material adoption).
//!
//! WHAT THIS MODULE OWNS (the contract, from
//! `crates/engine-slice/assets/reference-room/layout.json` — the
//! content contract): the four static boxes in layout order (a
//! floor and three walls, concrete) built as FULL box faces — 144
//! static vertices — attached once through
//! [`engine_renderer::Renderer::attach_region_statics`] as the
//! scene contract's unlit-material kind (a
//! [`engine_renderer::RegionStatics`]: per-vertex-colored
//! [`engine_renderer::scene::SceneVertex`] geometry through the
//! region pipeline); the crate as a SEPARATE 36-vertex box
//! (authored object ID 1, bottom-centre pivot, local bounds
//! [-0.5, 0, -0.5]..[0.5, 1, 0.5]) rendered per frame on the
//! submission's world layer from its local bounds plus its CURRENT
//! authored translation; the layout's editor camera (eye [5, 4, 7],
//! target [0, 0.5, 0], vertical FOV 50°); and the pick math that
//! selects the crate against those same local bounds +
//! translation — the PIXEL→ray unprojection through that camera
//! ([`pointer_ray`]), the crate's slab test ([`ray_hits_crate`]),
//! and the ground-plane intersection the M2 gizmo drags along
//! ([`ground_point`]).
//!
//! UNLIT, RESIDENT (§3.1, the stage-A doc's own "re-joining them
//! through a resident upload-once scene is the renderer-side
//! unlit-material contract another lane owns" — this lane): the
//! room's immutable vertices upload ONCE into a device-local buffer
//! retained through swapchain/pipeline replacement, drawn through
//! the SAME region pipeline, depth attachment, and camera
//! push-constant as the crate's dynamic world layer — the frame's
//! per-frame bytes carry the crate alone (864), never the room's
//! 3,456. Stage A had attached the room through the LIT route with
//! the unlit-light collapse (`light_color` zeroed, `ambient`
//! [1,1,1] — every face exactly its albedo) as the stopgap this
//! adoption replaces; the concrete is now the per-vertex facet
//! shading over the swatch's mid gray (the honest stand-in until
//! the lit-material integration loads the reference room's own
//! PNGs — a future milestone's owner decision which route that
//! integration composes on).
//!
//! THE SPLIT (unchanged in shape): the room is immutable authored
//! content — the attach-once half; the crate's translation is
//! authored EDIT state that changes between frames, so it takes the
//! model's per-frame half (the world layer — the R4 whole-object
//! authoring rule's own 36-vert-box shape). This stage never
//! re-attaches per edit.

use engine_renderer::overlay::OverlayVertex;
use engine_renderer::scene::{SceneVertex, push_box};
use engine_renderer::{DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, RegionStatics};

use crate::corner_demo::waypoint_orientation;
use crate::math::{Mat4, camera_view, mul, perspective};

/// Six vertices per quad — two complete triangles, the region
/// pipeline's triangle-list emission unit (the statics admission's
/// alignment contract and every box face's boundary).
const QUAD_VERTICES: u32 = 6;

/// The reference room's four static boxes, in LAYOUT ORDER (the
/// floor first, then the three walls around the open +Z side):
/// world min/max corners from
/// `assets/reference-room/layout.json`, all concrete.
const ROOM_BOXES: [([f32; 3], [f32; 3]); 4] = [
    // Floor: the slab under the room; its top face at y = 0 is the
    // walking surface.
    ([-4.2, -0.2, -4.2], [4.2, 0.0, 4.0]),
    // Left wall: the −X side.
    ([-4.2, 0.0, -4.0], [-4.0, 3.0, 4.0]),
    // Right wall: the +X side.
    ([4.0, 0.0, -4.0], [4.2, 3.0, 4.0]),
    // Back wall: the −Z side.
    ([-4.2, 0.0, -4.2], [4.2, 3.0, -4.0]),
];

/// The room's concrete stand-in — the procedural concrete swatch's
/// mid gray (`proc_texture`'s facade: `(0.42 + 0.14 · noise)` per
/// channel, blue +2%), carried per-vertex under the region route's
/// facet shading until the lit-material integration loads the
/// reference room's own PNGs.
const ROOM_CONCRETE: [f32; 3] = [0.49, 0.49, 0.50];

/// The layout's editor camera: the eye, the look-at target, and
/// the vertical field of view that frame both the starter crate
/// and the M2 restart check at [1.25, 0, -1.5].
const EDITOR_EYE: [f32; 3] = [5.0, 4.0, 7.0];
const EDITOR_TARGET: [f32; 3] = [0.0, 0.5, 0.0];
const EDITOR_VERTICAL_FOV_DEGREES: f32 = 50.0;
/// The projection's depth range: the room's world diagonal is
/// ~15 m, so a 100 m far plane leaves ample headroom without
/// spending depth precision.
const EDITOR_NEAR: f32 = 0.1;
const EDITOR_FAR: f32 = 100.0;

/// The crate's local bounds (bottom-centre pivot, from the layout
/// contract): the box the renderer draws and the picker tests,
/// before translation.
const CRATE_LOCAL_MIN: [f32; 3] = [-0.5, 0.0, -0.5];
const CRATE_LOCAL_MAX: [f32; 3] = [0.5, 1.0, 0.5];
/// The crate's world-layer color — a timber swatch standing in for
/// `crate-wood.png` until the lit-material integration.
const CRATE_COLOR: [f32; 3] = [0.58, 0.42, 0.26];

/// Emits one FULL box — all six faces, six vertices per face (the
/// layout contract's full-face boxes: 4 × 36 = 144 static
/// vertices) as per-vertex-colored region geometry. The face order,
/// corner winding, and per-face shading multipliers follow the
/// region route's own box convention
/// (`engine_renderer::scene::push_box` — top 1.0, bottom 0.45, the
/// ±Z sides 0.80, the ±X sides 0.65), mapped to the layout's
/// min/max-authored boxes; the room's boxes are rectangular in XZ
/// (the floor is 8.4 × 8.2), so the square-footprint `push_box`
/// itself cannot emit them — this is its min/max form over the SAME
/// winding, so the statics admission's triangle alignment and the
/// pipeline's culling see the proven convention.
fn push_box_faces(vertices: &mut Vec<SceneVertex>, min: [f32; 3], max: [f32; 3]) {
    let [x, y, z] = min;
    let [r, t, f] = max;
    let shade = |mult: f32| {
        [
            ROOM_CONCRETE[0] * mult,
            ROOM_CONCRETE[1] * mult,
            ROOM_CONCRETE[2] * mult,
        ]
    };
    let face = |vertices: &mut Vec<SceneVertex>, quad: [[f32; 3]; 4], color: [f32; 3]| {
        // The region convention flattened: (a, b, c) and (a, c, d).
        for pos in [quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]] {
            vertices.push(SceneVertex { pos, col: color });
        }
    };
    // Top (+Y) and bottom (−Y).
    face(
        vertices,
        [[x, t, f], [x, t, z], [r, t, z], [r, t, f]],
        shade(1.0),
    );
    face(
        vertices,
        [[x, y, z], [x, y, f], [r, y, f], [r, y, z]],
        shade(0.45),
    );
    // The ±Z sides.
    face(
        vertices,
        [[x, y, z], [x, t, z], [r, t, z], [r, y, z]],
        shade(0.80),
    );
    face(
        vertices,
        [[r, y, f], [r, t, f], [x, t, f], [x, y, f]],
        shade(0.80),
    );
    // The ±X sides.
    face(
        vertices,
        [[x, y, f], [x, t, f], [x, t, z], [x, y, z]],
        shade(0.65),
    );
    face(
        vertices,
        [[r, y, z], [r, t, z], [r, t, f], [r, y, f]],
        shade(0.65),
    );
}

/// Assembles the reference room's [`RegionStatics`] — the content
/// the hub attaches once per renderer through
/// [`engine_renderer::Renderer::attach_region_statics`] (§3.1: the
/// scene contract's unlit-material kind, upload-once device-local,
/// drawn through the region pipeline). Pure and deterministic: the
/// same bytes on every call (pinned by the battery below).
pub(super) fn room_statics() -> RegionStatics {
    let mut vertices = Vec::new();
    for (min, max) in ROOM_BOXES {
        push_box_faces(&mut vertices, min, max);
    }
    RegionStatics { vertices }
}

/// The crate's world-space box: local bounds plus the current
/// authored translation — the RENDERING and SELECTION contract
/// (the pick follows the object, not the layout's starting pose).
/// The M2 selection stage consumes it through [`ray_hits_crate`].
fn crate_world_bounds(translation: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    (
        std::array::from_fn(|axis| CRATE_LOCAL_MIN[axis] + translation[axis]),
        std::array::from_fn(|axis| CRATE_LOCAL_MAX[axis] + translation[axis]),
    )
}

/// The crate's 36-vertex world-layer box at its current authored
/// translation — `push_box`'s own full-face emission (the R4
/// whole-object authoring rule's 36-vert-box shape: an exact
/// multiple of the layer's quad unit, whole under the floor). The
/// local bounds drive the emission exactly as the contract reads
/// ("rendered via local bounds + current translation"): push_box
/// centers the footprint on the base and rises by the height, so
/// the bottom-centre pivot makes the base the translation itself
/// and the extents the local bounds' spans.
pub(super) fn crate_world_vertices(translation: [f32; 3]) -> Vec<SceneVertex> {
    let footprint = CRATE_LOCAL_MAX[0] - CRATE_LOCAL_MIN[0];
    let height = CRATE_LOCAL_MAX[1] - CRATE_LOCAL_MIN[1];
    let mut vertices = Vec::with_capacity(6 * QUAD_VERTICES as usize);
    push_box(&mut vertices, translation, footprint, height, CRATE_COLOR);
    vertices
}

/// Whether a finite pick ray from `origin` along `direction`
/// reaches the crate's world box — the slab test over local bounds
/// and translation (an origin inside the box is a hit: a drag
/// starts on the crate). The M2 edit machine feeds it the pointer
/// ray from [`pointer_ray`], so selection follows the authored
/// translation exactly as rendering does.
pub(super) fn ray_hits_crate(origin: [f32; 3], direction: [f32; 3], translation: [f32; 3]) -> bool {
    let (min, max) = crate_world_bounds(translation);
    // The ray's reachable span, clipped to t ≥ 0 (the forward
    // half-line a pointer ray casts).
    let mut span = [0.0f32, f32::INFINITY];
    for axis in 0..3 {
        let (o, d) = (origin[axis], direction[axis]);
        if d == 0.0 {
            if o < min[axis] || o > max[axis] {
                return false;
            }
        } else {
            let (near, far) = if d > 0.0 {
                ((min[axis] - o) / d, (max[axis] - o) / d)
            } else {
                ((max[axis] - o) / d, (min[axis] - o) / d)
            };
            span[0] = span[0].max(near);
            span[1] = span[1].min(far);
        }
    }
    span[0] <= span[1]
}

/// The world-space pick ray through a renderer PIXEL — the inverse
/// of the editor camera's projection, built from the SAME basis
/// and half-FOV the projection authors (never re-derived
/// differently in two places): the pixel lands in the authored
/// y-UP NDC (the space [`editor_view_projection`] writes before
/// the shader boundary's single Y flip), the view-space direction
/// factors come from the projection's own focal identity
/// (`x_view = ndc_x · aspect · tan(fov/2)`, `y_view =
/// ndc_y · tan(fov/2)` at unit depth), and the world direction is
/// that view vector through the camera's rotation basis —
/// [`crate::math::camera_right`], the rotation's up column, and
/// [`crate::math::camera_forward`]. `extent` must be nonzero (the
/// callers guard it); the ray is UNNORMALIZED (the pick's slab
/// test and the plane intersection are scale-invariant in the
/// direction's magnitude). Deterministic: the same pixel yields
/// the same ray bits.
pub(super) fn pointer_ray(pixel: [f32; 2], extent: (u32, u32)) -> ([f32; 3], [f32; 3]) {
    let offset = std::array::from_fn(|axis| EDITOR_TARGET[axis] - EDITOR_EYE[axis]);
    let (yaw, pitch) = waypoint_orientation(offset);
    let right = crate::math::camera_right(yaw, pitch, 0.0);
    let forward = crate::math::camera_forward(yaw, pitch, 0.0);
    let rotation = crate::math::camera_rotation(yaw, pitch, 0.0);
    let up = [rotation[1][0], rotation[1][1], rotation[1][2]];
    let half = (EDITOR_VERTICAL_FOV_DEGREES / 2.0).to_radians().tan();
    let aspect = extent.0 as f32 / extent.1 as f32;
    let ndc_x = pixel[0] / (extent.0 as f32 * 0.5) - 1.0;
    let ndc_y = 1.0 - pixel[1] / (extent.1 as f32 * 0.5);
    let mut direction = [0.0f32; 3];
    for axis in 0..3 {
        direction[axis] =
            ndc_x * aspect * half * right[axis] + ndc_y * half * up[axis] + forward[axis];
    }
    (EDITOR_EYE, direction)
}

/// Where a ray meets the floor's WALKING SURFACE — the y = 0 plane
/// the ground roles name (`receiver_plane_y`), the crate's base
/// plane (its bottom-centre pivot makes the base the translation):
/// the gizmo's ground-plane anchor. `None` when the ray never
/// reaches the plane AHEAD (level or up — above the horizon; the
/// drag then holds), matching the pick's forward half-line
/// discipline. The origin must sit above the plane (the camera
/// eye does); the result is exact on the plane (y = 0 authored).
pub(super) fn ground_point(origin: [f32; 3], direction: [f32; 3]) -> Option<[f32; 3]> {
    if direction[1] >= 0.0 {
        return None;
    }
    let t = -origin[1] / direction[1];
    if t <= 0.0 {
        return None;
    }
    Some([
        origin[0] + t * direction[0],
        0.0,
        origin[2] + t * direction[2],
    ])
}

/// The editor camera's view-projection for a window aspect — the
/// layout's pose through the shared Stage-2 numeric helpers, with
/// the aim orientation from `corner_demo::waypoint_orientation`
/// (the one tested place the offset-to-yaw/pitch derivation lives:
/// the two paths share the conversion, never re-derive it).
pub(super) fn editor_view_projection(aspect: f32) -> Mat4 {
    let offset = std::array::from_fn(|axis| EDITOR_TARGET[axis] - EDITOR_EYE[axis]);
    let (yaw, pitch) = waypoint_orientation(offset);
    mul(
        &perspective(
            EDITOR_VERTICAL_FOV_DEGREES.to_radians(),
            aspect,
            EDITOR_NEAR,
            EDITOR_FAR,
        ),
        &camera_view(EDITOR_EYE, yaw, pitch, 0.0),
    )
}

/// One project-screen frame — the M2 submission shape since §3.1:
/// the layout's editor camera, the crate on the world layer, the
/// hub's HUD, and NO scene half (the layers-only shape — the room
/// rides the RESIDENT static range attached once through
/// [`room_statics`], drawn by the same region pipeline; no light,
/// no lit pass, nothing dry to declare). The corner route's own
/// one-tested-place discipline (`corner_submission`): the hub's
/// project screen and the battery below share this builder, never
/// re-deriving the frame shape.
pub(super) fn project_submission<'a>(
    aspect: f32,
    extent: (u32, u32),
    world: &'a [SceneVertex],
    hud: &'a [OverlayVertex],
) -> FrameSubmission<'a> {
    FrameSubmission {
        camera: FrameCamera {
            view_proj: editor_view_projection(aspect),
            eye: EDITOR_EYE,
        },
        output: OutputTarget {
            window_size: extent,
        },
        layers: DynamicLayers {
            world,
            hud,
            ..Default::default()
        },
        scene: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_renderer::RegionStatics;

    /// The layout contract's four static boxes, in layout order —
    /// the oracle `assets/reference-room/layout.json` pins (the
    /// production table is authored independently; this equality is
    /// the drift gate, the corner scene's own discipline).
    const LAYOUT_BOXES: [([f32; 3], [f32; 3]); 4] = [
        ([-4.2, -0.2, -4.2], [4.2, 0.0, 4.0]), // Floor
        ([-4.2, 0.0, -4.0], [-4.0, 3.0, 4.0]), // Left wall
        ([4.0, 0.0, -4.0], [4.2, 3.0, 4.0]),   // Right wall
        ([-4.2, 0.0, -4.2], [4.2, 3.0, -4.0]), // Back wall
    ];
    /// One full box: six faces × six vertices (the layout
    /// contract's full-face emission — 4 × 36 = 144 static
    /// vertices).
    const BOX_VERTICES: usize = 36;
    /// The M2 restart check's crate translation (the layout's
    /// framed walkthrough edit).
    const RESTART_TRANSLATION: [f32; 3] = [1.25, 0.0, -1.5];

    /// The static mesh is the layout's four boxes as FULL boxes, in
    /// layout order: 144 static vertices, every vertex on its box's
    /// surface, all eight corners of every box present.
    #[test]
    fn the_static_mesh_is_four_full_boxes_in_layout_order() {
        let room = room_statics();
        assert_eq!(
            room.vertices().len(),
            LAYOUT_BOXES.len() * BOX_VERTICES,
            "four full-face boxes: 144 static vertices"
        );
        for (index, (min, max)) in LAYOUT_BOXES.iter().enumerate() {
            let slice = &room.vertices()[index * BOX_VERTICES..][..BOX_VERTICES];
            for vertex in slice {
                for axis in 0..3 {
                    assert!(
                        vertex.pos[axis] >= min[axis] && vertex.pos[axis] <= max[axis],
                        "box {index}: vertex {:?} escapes the layout box on axis {axis}",
                        vertex.pos
                    );
                }
                let on_surface = (0..3)
                    .any(|axis| vertex.pos[axis] == min[axis] || vertex.pos[axis] == max[axis]);
                assert!(
                    on_surface,
                    "box {index}: vertex {:?} is off the box surface",
                    vertex.pos
                );
            }
            for corner in 0..8usize {
                let expected = [
                    if corner & 1 == 0 { min[0] } else { max[0] },
                    if corner & 2 == 0 { min[1] } else { max[1] },
                    if corner & 4 == 0 { min[2] } else { max[2] },
                ];
                assert!(
                    slice.iter().any(|vertex| vertex.pos == expected),
                    "box {index}: full faces carry corner {corner}"
                );
            }
        }
    }

    /// The room renders its authored colors — the region route's
    /// per-face facet shading over the concrete stand-in (the unlit
    /// kind's colors ARE the render; the lit route's "unlit reflects
    /// nothing" invariant carried into the region form). Every face
    /// is one flat `ROOM_CONCRETE × multiplier` in the emission
    /// order (top 1.0, bottom 0.45, ±Z 0.80, ±X 0.65 — the region
    /// box convention), and the floor's TOP face sits at y = 0 (the
    /// walking surface the deleted ground-roles test named).
    #[test]
    fn the_room_renders_per_face_shaded_concrete() {
        let room = room_statics();
        let facets = [
            (1.0, "top"),
            (0.45, "bottom"),
            (0.80, "−Z"),
            (0.80, "+Z"),
            (0.65, "−X"),
            (0.65, "+X"),
        ];
        for (box_index, (_min, _max)) in LAYOUT_BOXES.iter().enumerate() {
            for (face, (multiplier, name)) in facets.iter().enumerate() {
                let start = box_index * BOX_VERTICES + face * 6;
                let face_vertices = &room.vertices()[start..][..6];
                let expected = [
                    ROOM_CONCRETE[0] * multiplier,
                    ROOM_CONCRETE[1] * multiplier,
                    ROOM_CONCRETE[2] * multiplier,
                ];
                for vertex in face_vertices {
                    assert_eq!(
                        vertex.col, expected,
                        "box {box_index}'s {name} face carries the facet-shaded concrete"
                    );
                }
            }
        }
        // The floor's top face (box 0, face 0) is the walking
        // surface at y = 0.
        for vertex in &room.vertices()[..6] {
            assert_eq!(vertex.pos[1], 0.0, "the floor's top face sits at y = 0");
        }
    }

    /// The crate is a SEPARATE 36-vertex box rendered from its local
    /// bounds plus its current authored translation: the M2 restart
    /// translation moves every vertex — and the world bounds the
    /// picker tests — by exactly the authored edit.
    #[test]
    fn the_crate_is_a_separate_box_at_its_authored_translation() {
        let bounds = |vertices: &[SceneVertex]| {
            let mut min = [f32::MAX; 3];
            let mut max = [f32::MIN; 3];
            for vertex in vertices {
                for axis in 0..3 {
                    min[axis] = min[axis].min(vertex.pos[axis]);
                    max[axis] = max[axis].max(vertex.pos[axis]);
                }
            }
            (min, max)
        };
        let starter = crate_world_vertices([0.0; 3]);
        assert_eq!(starter.len(), BOX_VERTICES, "one full box: 36 vertices");
        assert_eq!(bounds(&starter), (CRATE_LOCAL_MIN, CRATE_LOCAL_MAX));
        let moved = crate_world_vertices(RESTART_TRANSLATION);
        assert_eq!(moved.len(), BOX_VERTICES);
        for (moved, starter) in moved.iter().zip(starter.iter()) {
            assert_eq!(
                moved.pos,
                [
                    starter.pos[0] + RESTART_TRANSLATION[0],
                    starter.pos[1] + RESTART_TRANSLATION[1],
                    starter.pos[2] + RESTART_TRANSLATION[2],
                ],
                "every vertex follows the authored translation"
            );
        }
        let expected = (
            std::array::from_fn(|axis| CRATE_LOCAL_MIN[axis] + RESTART_TRANSLATION[axis]),
            std::array::from_fn(|axis| CRATE_LOCAL_MAX[axis] + RESTART_TRANSLATION[axis]),
        );
        assert_eq!(bounds(&moved), expected);
        assert_eq!(crate_world_bounds(RESTART_TRANSLATION), expected);
        assert_eq!(crate_world_vertices(RESTART_TRANSLATION), moved);
    }

    /// The camera is the layout's: the pose constants, the
    /// look-at target at the NDC center, the restart-check crate in
    /// frame, and the 50° vertical FOV's half-angle edge landing on
    /// the NDC top edge.
    #[test]
    fn the_camera_pose_is_the_layouts() {
        assert_eq!(EDITOR_EYE, [5.0, 4.0, 7.0]);
        assert_eq!(EDITOR_TARGET, [0.0, 0.5, 0.0]);
        assert_eq!(EDITOR_VERTICAL_FOV_DEGREES, 50.0);
        let normalize = |vector: [f32; 3]| {
            let length =
                (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt();
            [vector[0] / length, vector[1] / length, vector[2] / length]
        };
        let ndc = |view_proj: &Mat4, point: [f32; 3]| {
            // Column-major m[col][row]: (M·v)[row] = Σ_col m[col][row]·v[col].
            let mut clip = [0.0f32; 4];
            for row in 0..4 {
                clip[row] = view_proj[0][row] * point[0]
                    + view_proj[1][row] * point[1]
                    + view_proj[2][row] * point[2]
                    + view_proj[3][row];
            }
            [clip[0] / clip[3], clip[1] / clip[3], clip[2] / clip[3]]
        };
        let aspect = 780.0 / 460.0;
        let view_proj = editor_view_projection(aspect);
        let target = ndc(&view_proj, EDITOR_TARGET);
        assert!(
            target[0].abs() < 1e-5 && target[1].abs() < 1e-5,
            "the look-at target projects to the NDC center: {target:?}"
        );
        assert!(
            (0.0..=1.0).contains(&target[2]),
            "the target is inside the depth range: {target:?}"
        );
        let center = ndc(&view_proj, [1.25, 0.5, -1.5]);
        assert!(
            center[0].abs() < 0.9 && center[1].abs() < 0.9 && (0.0..=1.0).contains(&center[2]),
            "the restart-check crate stays framed: {center:?}"
        );
        let offset = std::array::from_fn(|axis| EDITOR_TARGET[axis] - EDITOR_EYE[axis]);
        let (yaw, pitch) = crate::corner_demo::waypoint_orientation(offset);
        let rotation = crate::math::camera_rotation(yaw, pitch, 0.0);
        let up = [rotation[1][0], rotation[1][1], rotation[1][2]];
        let forward = normalize(offset);
        let distance = 8.0;
        let half = (EDITOR_VERTICAL_FOV_DEGREES / 2.0).to_radians().tan();
        let edge = std::array::from_fn(|axis| {
            EDITOR_EYE[axis] + distance * forward[axis] + distance * half * up[axis]
        });
        let top = ndc(&view_proj, edge);
        assert!(
            (top[1] - 1.0).abs() < 1e-4,
            "the 50° half-angle edge lands on the NDC top edge: {top:?}"
        );
        assert_eq!(editor_view_projection(aspect), view_proj);
    }

    /// Selection follows local bounds + translation: the pick ray
    /// through the starter crate's center hits at the authored
    /// origin, the SAME ray misses once the crate carries the M2
    /// restart translation, the ray through the MOVED center hits
    /// again, and rays elsewhere miss.
    #[test]
    fn selection_hits_the_crate_through_local_bounds_plus_translation() {
        let toward = |point: [f32; 3]| std::array::from_fn(|axis| point[axis] - EDITOR_EYE[axis]);
        let starter_center = [0.0, 0.5, 0.0];
        assert!(ray_hits_crate(EDITOR_EYE, toward(starter_center), [0.0; 3]));
        assert!(
            !ray_hits_crate(EDITOR_EYE, toward(starter_center), RESTART_TRANSLATION),
            "the pick follows the authored move"
        );
        let moved_center = [
            RESTART_TRANSLATION[0] + (CRATE_LOCAL_MIN[0] + CRATE_LOCAL_MAX[0]) * 0.5,
            RESTART_TRANSLATION[1] + (CRATE_LOCAL_MIN[1] + CRATE_LOCAL_MAX[1]) * 0.5,
            RESTART_TRANSLATION[2] + (CRATE_LOCAL_MIN[2] + CRATE_LOCAL_MAX[2]) * 0.5,
        ];
        assert!(ray_hits_crate(
            EDITOR_EYE,
            toward(moved_center),
            RESTART_TRANSLATION
        ));
        assert!(!ray_hits_crate(
            EDITOR_EYE,
            toward([0.0, 2.8, -4.1]),
            [0.0; 3]
        ));
        assert!(!ray_hits_crate([2.0, 0.5, 0.0], [1.0, 0.0, 0.0], [0.0; 3]));
        assert!(
            ray_hits_crate([0.2, 0.5, 0.1], [1.0, 0.0, 0.0], [0.0; 3]),
            "an origin inside the box is a hit (a drag starts on the crate)"
        );
    }

    /// The project screen's frame shape since §3.1: the layout's
    /// editor camera and eye, the crate on the world layer, the
    /// passed HUD — and NO scene half (the layers-only shape: the
    /// room rides the resident static range, so there is no light
    /// and no corner-family pass to declare).
    #[test]
    fn the_project_submission_is_the_layers_only_editor_frame() {
        let extent = (780, 460);
        let aspect = 780.0 / 460.0;
        let world = crate_world_vertices(RESTART_TRANSLATION);
        let submission = project_submission(aspect, extent, &world, &[]);
        assert_eq!(submission.camera.eye, EDITOR_EYE);
        assert_eq!(submission.camera.view_proj, editor_view_projection(aspect));
        assert_eq!(submission.output.window_size, extent);
        assert_eq!(submission.layers.world, world.as_slice());
        assert!(submission.layers.hud.is_empty());
        assert!(
            submission.scene.is_none(),
            "layers-only: the room is the resident range, not a scene half"
        );
    }

    /// §3.1's CONTRACT WITNESS (the M2 half): the room's statics —
    /// per-vertex-colored `SceneVertex` geometry — ADMIT through the
    /// scene contract's typed unlit-material kind. At the base the
    /// kind did not exist (the contract admitted lit textured
    /// Blinn-Phong `LitVertex` meshes only), so the room rode the
    /// LIT attach with the unlit-light collapse as a stopgap — the
    /// stage-A doc's own "re-joining them through a resident
    /// upload-once scene is the renderer-side unlit-material
    /// contract another lane owns". This lane is that contract: the
    /// room's immutable vertices attach through the unlit kind, and
    /// the 144 static vertices (3,456 bytes) upload ONCE.
    #[test]
    fn the_room_statics_admit_through_the_scene_contract() {
        let statics = room_statics();
        let admitted = statics
            .admit()
            .expect("the reference room's statics are valid unlit content");
        assert_eq!(
            admitted.vertex_count(),
            LAYOUT_BOXES.len() as u32 * BOX_VERTICES as u32,
            "four full-face boxes: 144 static vertices"
        );
        assert_eq!(
            admitted.byte_len(),
            3_456,
            "the one-time upload size — the bytes that would ride every \
             frame's world-layer copy on the batch path"
        );
        assert_eq!(admitted.vertices(), statics.vertices());
        assert_eq!(statics, room_statics(), "two assemblies are byte-identical");
        // Own content: the room's statics are neither the crate's
        // box nor the empty range.
        assert_ne!(
            admitted.vertices(),
            crate_world_vertices([0.0; 3]).as_slice(),
            "the room is not the crate"
        );
    }

    /// §3.1's UPLOAD-COUNT WITNESS (the M2 half): the room LEAVES
    /// the per-frame world-layer copy ENTIRELY — the project screen's
    /// submission carries ONLY the crate (36 vertices, 864 bytes per
    /// frame) on the world layer, the room's 3,456 static bytes ride
    /// the resident range ONCE at attach, and the frame declares no
    /// scene half (the layers-only shape: no light, no lit pass —
    /// the unlit region route needs none).
    #[test]
    fn the_resident_room_leaves_the_crate_alone_in_the_per_frame_batch() {
        let extent = (780, 460);
        let aspect = 780.0 / 460.0;
        let world = crate_world_vertices(RESTART_TRANSLATION);
        let submission = project_submission(aspect, extent, &world, &[]);
        assert_eq!(
            submission.layers.world.len(),
            BOX_VERTICES,
            "the world layer carries ONLY the crate"
        );
        assert_eq!(
            std::mem::size_of_val(submission.layers.world),
            864,
            "the per-frame world-layer bytes: the crate alone"
        );
        assert!(
            submission.scene.is_none(),
            "the layers-only shape — the room rides the resident range, \
             not a per-frame scene half"
        );
        let statics = room_statics();
        assert_eq!(
            statics.admit().expect("the room admits").byte_len(),
            3_456,
            "the room's bytes appear ONCE at attach, never per frame"
        );
    }

    /// §3.1's REFUSAL TEETH (the M2 half): the admission validates
    /// the room's unlit content like every other kind — a ragged
    /// tail, a nonfinite component, and an empty range all refuse,
    /// building nothing.
    #[test]
    fn a_malformed_room_refuses_admission() {
        let mut ragged = room_statics();
        ragged.vertices.push(ragged.vertices[0]);
        let refusal = ragged.admit().expect_err("a ragged tail refuses admission");
        assert!(refusal.to_string().contains("triangle"), "{refusal}");
        let mut nonfinite = room_statics();
        nonfinite.vertices[0].pos[2] = f32::INFINITY;
        let refusal = nonfinite
            .admit()
            .expect_err("a nonfinite position refuses admission");
        assert!(refusal.to_string().contains("finite"), "{refusal}");
        let empty = RegionStatics {
            vertices: Vec::new(),
        };
        let refusal = empty.admit().expect_err("an empty range refuses admission");
        assert!(refusal.to_string().contains("empty"), "{refusal}");
    }

    /// The DRIFT GATE (the corner scene's own discipline, now
    /// explicit): the production box table IS the layout oracle —
    /// `assets/reference-room/layout.json`'s four boxes, in layout
    /// order. The emission tests slice against the oracle; this
    /// equality catches a table edit at the source, before any
    /// vertex is built.
    #[test]
    fn the_production_box_table_matches_the_layout_oracle() {
        assert_eq!(
            ROOM_BOXES, LAYOUT_BOXES,
            "the authored table is the layout contract, in layout order"
        );
    }

    /// The M2 stage-C pointer ray (the m2b pointer position → the
    /// pick): unprojecting a renderer PIXEL through the landed
    /// camera yields the world ray that pixel's light traveled —
    /// for every aimed world point, the point lies ON the ray
    /// ahead of the eye (the forward projection and the inverse
    /// ray agree; the two conversions share the camera's basis and
    /// half-FOV, never re-deriving either).
    #[test]
    fn the_pointer_ray_round_trips_the_camera_projection() {
        let extent = (780, 460);
        let aspect = extent.0 as f32 / extent.1 as f32;
        let view_proj = editor_view_projection(aspect);
        let pixel_of = |point: [f32; 3]| {
            let mut clip = [0.0f32; 4];
            for row in 0..4 {
                clip[row] = view_proj[0][row] * point[0]
                    + view_proj[1][row] * point[1]
                    + view_proj[2][row] * point[2]
                    + view_proj[3][row];
            }
            [
                (clip[0] / clip[3] + 1.0) * 0.5 * extent.0 as f32,
                (1.0 - clip[1] / clip[3]) * 0.5 * extent.1 as f32,
            ]
        };
        for point in [
            [0.0, 0.5, 0.0],
            [1.25, 0.5, -1.5],
            [1.25, 0.0, -1.5],
            [0.0, 2.8, -4.1],
            [-3.9, 0.2, 3.5],
        ] {
            let (origin, direction) = pointer_ray(pixel_of(point), extent);
            assert_eq!(origin, EDITOR_EYE, "the pick ray leaves the camera's eye");
            let to_point = [
                point[0] - origin[0],
                point[1] - origin[1],
                point[2] - origin[2],
            ];
            let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let t = dot(to_point, direction) / dot(direction, direction);
            assert!(t > 0.0, "the point is ahead of the eye on the ray");
            let closest = [
                origin[0] + t * direction[0],
                origin[1] + t * direction[1],
                origin[2] + t * direction[2],
            ];
            let miss = (closest[0] - point[0]).abs()
                + (closest[1] - point[1]).abs()
                + (closest[2] - point[2]).abs();
            assert!(
                miss < 0.05,
                "the pixel's ray passes through {point:?} (missed by {miss})"
            );
        }
        // Determinism: the same pixel yields the same ray bits.
        let (origin, direction) = pointer_ray(pixel_of([0.0, 0.5, 0.0]), extent);
        let (origin2, direction2) = pointer_ray(pixel_of([0.0, 0.5, 0.0]), extent);
        assert_eq!((origin, direction), (origin2, direction2));
    }

    /// The gizmo's ground mapping: the ray's intersection with the
    /// floor's WALKING SURFACE (y = 0 — the crate's base plane, the
    /// ground roles' own `receiver_plane_y`) is the drag's world
    /// anchor; a ray that never meets the plane ahead (level or
    /// up — above the horizon) maps to nothing and the drag holds;
    /// out-of-window pixels below the horizon still map, finite.
    #[test]
    fn the_ground_point_is_the_rays_intersection_with_the_walking_surface() {
        let extent = (780, 460);
        let aspect = extent.0 as f32 / extent.1 as f32;
        let view_proj = editor_view_projection(aspect);
        let pixel_of = |point: [f32; 3]| {
            let mut clip = [0.0f32; 4];
            for row in 0..4 {
                clip[row] = view_proj[0][row] * point[0]
                    + view_proj[1][row] * point[1]
                    + view_proj[2][row] * point[2]
                    + view_proj[3][row];
            }
            [
                (clip[0] / clip[3] + 1.0) * 0.5 * extent.0 as f32,
                (1.0 - clip[1] / clip[3]) * 0.5 * extent.1 as f32,
            ]
        };
        for point in [[1.25, 0.0, -1.5], [3.5, 0.0, 2.0], [0.0, 0.0, 0.0]] {
            let (origin, direction) = pointer_ray(pixel_of(point), extent);
            let ground = ground_point(origin, direction)
                .expect("a below-horizon ray meets the walking surface");
            assert_eq!(ground[1], 0.0, "the walking surface is the y = 0 plane");
            assert!(
                (ground[0] - point[0]).abs() < 0.05 && (ground[2] - point[2]).abs() < 0.05,
                "the intersection is the aimed ground point: {ground:?} vs {point:?}"
            );
        }
        // Above the horizon: this camera pitches down ~22° (eye
        // [5,4,7] → target [0,0.5,0]), so the top band of the
        // window — above ndc y ≈ 0.87, roughly the first 30 pixel
        // rows — looks level-or-up and its rays never meet the
        // walking surface ahead: the gizmo's hold case.
        let (origin, direction) = pointer_ray([390.0, 10.0], extent);
        assert!(
            direction[1] >= 0.0,
            "the window's top band looks above the horizon: {:?}",
            direction
        );
        assert!(
            ground_point(origin, direction).is_none(),
            "a level-or-up ray never meets the walking surface ahead"
        );
        // Out of the window, below the horizon: still maps, finite.
        let (origin, direction) = pointer_ray([-40.0, 1000.0], extent);
        let ground = ground_point(origin, direction)
            .expect("an out-of-window below-horizon pixel still maps");
        assert!(ground.iter().all(|value| value.is_finite()));
        assert_eq!(ground[1], 0.0);
    }
}
