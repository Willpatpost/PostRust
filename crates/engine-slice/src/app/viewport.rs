//! The M2 editor viewport: the reference room composed onto the
//! renderer's EXISTING scene submission model, unlit, in the dry
//! viewport (EDITOR-ROADMAP M2 stage A).
//!
//! WHAT THIS MODULE OWNS (the contract, from
//! `crates/engine-slice/assets/reference-room/layout.json` — the
//! content contract): the four static boxes in layout order (a
//! floor and three walls, concrete) built as FULL box faces — 144
//! static
//! vertices — attached once through
//! [`engine_renderer::Renderer::attach_scene`] as the room's
//! [`engine_renderer::SceneDescription`]; the crate as a SEPARATE
//! 36-vertex box (authored object ID 1, bottom-centre pivot, local
//! bounds [-0.5, 0, -0.5]..[0.5, 1, 0.5]) rendered per frame on
//! the submission's world layer from its local bounds plus its
//! CURRENT authored translation; the layout's editor camera (eye
//! [5, 4, 7], target [0, 0.5, 0], vertical FOV 50°); and the pick
//! math that selects the crate against those same local bounds +
//! translation — the PIXEL→ray unprojection through that camera
//! ([`pointer_ray`]), the crate's slab test ([`ray_hits_crate`]),
//! and the ground-plane intersection the M2 gizmo drags along
//! ([`ground_point`]).
//!
//! UNLIT, DRY: the room draws through the lit pipeline under an
//! ambient-only light — `light_color` zeroed, so the lit equation
//! collapses to `albedo · ambient` with `ambient` [1, 1, 1] (every
//! face renders exactly its albedo; the CPU oracle
//! `lit_surface_color` pins the collapse bit-exactly in the
//! battery below) — and the frame declares no shadows, no
//! population, no sky, no post, and no wet pass (the DRY viewport;
//! the layout's wet/rain comparisons are later milestones'
//! content). The crate rides the world layer's flat-colored
//! `SceneVertex` path, which carries no lighting inputs at all.
//!
//! THE SPLIT (why the room attaches while the crate rides the
//! frame): the room is immutable authored content — the attach-once
//! half of the existing submission model; the crate's translation
//! is authored EDIT state that changes between frames, so it takes
//! the model's per-frame half (the world layer — the R4
//! whole-object authoring rule's own 36-vert-box shape). Re-joining
//! them through a resident upload-once scene is the renderer-side
//! unlit-material contract another lane owns; this stage never
//! re-attaches per edit.
//!
//! Textures are NOT this stage's: the procedural albedo set is the
//! only legal `SceneDescription` fill today, so the room renders
//! the procedural concrete swatch until the lit-material
//! integration loads the reference room's own PNGs.

use engine_renderer::lit_scene::{LightParams, Material, SceneBox};
use engine_renderer::overlay::OverlayVertex;
use engine_renderer::proc_texture::{ProcTextureSet, TEXTURE_COUNT, procedural_texture};
use engine_renderer::scene::{SceneVertex, push_box};
use engine_renderer::{
    DynamicLayers, FrameCamera, FrameSubmission, GroundRoles, LitVertex, OutputTarget,
    PASS_FAMILY_MATERIAL_COUNT, SceneBounds, SceneDescription, SceneFrame, SceneMesh,
};

use crate::corner_demo::waypoint_orientation;
use crate::math::{Mat4, camera_view, mul, perspective};

/// Six vertices per quad — two complete triangles, the lit mesh's
/// triangle-list emission unit (every draw boundary the room's
/// table carries is a multiple of it, the CA-15 admission
/// contract).
const QUAD_VERTICES: u32 = 6;

/// The reference room's four static boxes, in LAYOUT ORDER (the
/// floor first, then the three walls around the open +Z side):
/// world min/max corners from
/// `assets/reference-room/layout.json`, all concrete (material 0).
const ROOM_BOXES: [SceneBox; 4] = [
    // Floor: the slab under the room; its top face at y = 0 is the
    // walking surface (and the wet receiver's plane).
    SceneBox {
        min: [-4.2, -0.2, -4.2],
        max: [4.2, 0.0, 4.0],
        material: 0,
    },
    // Left wall: the −X side.
    SceneBox {
        min: [-4.2, 0.0, -4.0],
        max: [-4.0, 3.0, 4.0],
        material: 0,
    },
    // Right wall: the +X side.
    SceneBox {
        min: [4.0, 0.0, -4.0],
        max: [4.2, 3.0, 4.0],
        material: 0,
    },
    // Back wall: the −Z side.
    SceneBox {
        min: [-4.2, 0.0, -4.2],
        max: [4.2, 3.0, -4.0],
        material: 0,
    },
];

/// The room's material table — THREE entries, the pass families'
/// compiled shape (the assert pins it). Only material 0 draws (the
/// room's concrete — the procedural set's own concrete swatch);
/// materials 1 and 2 fill the compiled shape with EMPTY draw
/// ranges. Unlit geometry: every specular color is zeroed (nothing
/// reflects; the frame's light zeroes the term regardless) and
/// every shininess a power of two (the admission's domain — 1 =
/// 2⁰).
const ROOM_MATERIALS: [Material; 3] = [
    Material {
        texture: 1,
        specular: [0.0; 3],
        shininess: 1,
    },
    Material {
        texture: 0,
        specular: [0.0; 3],
        shininess: 1,
    },
    Material {
        texture: 2,
        specular: [0.0; 3],
        shininess: 1,
    },
];

// The authoring's table carries the pass families' compiled shape.
const _: () = assert!(ROOM_MATERIALS.len() == PASS_FAMILY_MATERIAL_COUNT);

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
/// vertices). The face order and winding follow
/// `engine_renderer::lit_mesh::mesh_from_boxes`'s shared quad
/// convention (front +Z, back −Z, right +X, left −X, top +Y), with
/// the underside (−Y) authored last in the same outward
/// convention — the reference room's floor slab and walls are full
/// boxes rather than the corner route's ground-quad-and-walls
/// shape, so the room emits its own geometry over the same
/// `LitVertex` vocabulary (position, outward normal, planar UV at
/// one tile per 4 m).
fn push_box_faces(vertices: &mut Vec<LitVertex>, min: [f32; 3], max: [f32; 3]) {
    let [x, y, z] = min;
    let [r, t, f] = max;
    let quad = |vertices: &mut Vec<LitVertex>,
                corners: [[f32; 3]; 4],
                normal: [f32; 3],
                axes: [usize; 2]| {
        for index in [0, 1, 2, 0, 2, 3] {
            let pos = corners[index];
            vertices.push(LitVertex {
                pos,
                normal,
                uv: axes.map(|axis| pos[axis] / 4.0),
            });
        }
    };
    quad(
        vertices,
        [[x, y, f], [r, y, f], [r, t, f], [x, t, f]],
        [0.0, 0.0, 1.0],
        [0, 1],
    );
    quad(
        vertices,
        [[r, y, z], [x, y, z], [x, t, z], [r, t, z]],
        [0.0, 0.0, -1.0],
        [0, 1],
    );
    quad(
        vertices,
        [[r, y, f], [r, y, z], [r, t, z], [r, t, f]],
        [1.0, 0.0, 0.0],
        [2, 1],
    );
    quad(
        vertices,
        [[x, y, z], [x, y, f], [x, t, f], [x, t, z]],
        [-1.0, 0.0, 0.0],
        [2, 1],
    );
    quad(
        vertices,
        [[x, t, f], [r, t, f], [r, t, z], [x, t, z]],
        [0.0, 1.0, 0.0],
        [0, 2],
    );
    quad(
        vertices,
        [[x, y, z], [r, y, z], [r, y, f], [x, y, f]],
        [0.0, -1.0, 0.0],
        [0, 2],
    );
}

/// The room's world AABB over the four static boxes — the shadow
/// cascade's projection domain in the submission contract. The dry
/// viewport runs no shadow pass, but the bounds are authored with
/// the scene (the description's validated field).
fn room_bounds() -> SceneBounds {
    let (min, max) = engine_renderer::shadows::scene_bounds(&ROOM_BOXES);
    SceneBounds { min, max }
}

/// Assembles the reference room's [`SceneDescription`] — the
/// content the hub attaches once per renderer through
/// [`engine_renderer::Renderer::attach_scene`]. Pure and
/// deterministic: the same bytes on every call (pinned by the
/// battery below).
pub(super) fn room_description() -> SceneDescription {
    let mut vertices = Vec::new();
    for b in ROOM_BOXES {
        push_box_faces(&mut vertices, b.min, b.max);
    }
    let count = vertices.len() as u32;
    SceneDescription {
        mesh: SceneMesh {
            vertices,
            draws: vec![0..count, count..count, count..count],
        },
        materials: ROOM_MATERIALS.to_vec(),
        textures: ProcTextureSet {
            textures: (0..TEXTURE_COUNT).map(procedural_texture).collect(),
        },
        bounds: room_bounds(),
        ground: GroundRoles {
            // The floor box's TOP face — box 0's fifth face in the
            // emission order above: the walking surface a wet pass
            // would re-rasterize (the dry viewport never runs it;
            // the role still names the honest surface).
            receiver: 4 * QUAD_VERTICES..5 * QUAD_VERTICES,
            receiver_plane_y: 0.0,
            reflected: [count..count, count..count],
        },
    }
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

/// The viewport's UNLIT light: `light_color` zeroed — the lit
/// equation collapses to `albedo · ambient` (the specular term
/// carries the same zero factor) — with `ambient` [1, 1, 1], so
/// every face renders exactly its albedo whichever way it faces.
/// The direction is finite-but-arbitrary (nothing consumes it once
/// the color is zeroed); up is the honest default.
pub(super) fn unlit_light() -> LightParams {
    LightParams {
        dir_toward_light: [0.0, 1.0, 0.0],
        light_color: [0.0; 3],
        ambient: [1.0; 3],
    }
}

/// One project-screen frame — the M2 stage-A submission shape: the
/// layout's editor camera, the crate on the world layer, the hub's
/// HUD, and the room's DRY unlit scene half (light only — no
/// shadows, no population, no sky, no post, no wet). The corner
/// route's own one-tested-place discipline (`corner_submission`):
/// the hub's project screen and the battery below share this
/// builder, never re-deriving the frame shape.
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
        scene: Some(SceneFrame {
            light: unlit_light(),
            shadows: None,
            population: None,
            population_snapshot: None,
            sky: None,
            post: false,
            wet: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corner_scene::corner_scene_description;
    use crate::garage_scene::garage_scene_description;
    use engine_renderer::lit_scene::lit_surface_color;
    use engine_renderer::scene::SceneVertex;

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

    /// The attachment contract: an authored room a renderer has
    /// never seen, coherent on the first attach.
    #[test]
    fn the_reference_room_description_validates() {
        room_description()
            .validate()
            .expect("the reference room content is valid");
    }

    /// The static mesh is the layout's four boxes as FULL boxes, in
    /// layout order: 144 static vertices, every vertex on its box's
    /// surface, all eight corners of every box present.
    #[test]
    fn the_static_mesh_is_four_full_boxes_in_layout_order() {
        let room = room_description();
        assert_eq!(
            room.mesh.vertices.len(),
            LAYOUT_BOXES.len() * BOX_VERTICES,
            "four full-face boxes: 144 static vertices"
        );
        for (index, (min, max)) in LAYOUT_BOXES.iter().enumerate() {
            let slice = &room.mesh.vertices[index * BOX_VERTICES..][..BOX_VERTICES];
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

    /// The draw table: one concrete range covering the whole room,
    /// the compiled three-material shape's remaining entries empty.
    /// Unlit geometry reflects nothing — every specular color is
    /// zeroed (and the frame's light zeroes the term regardless).
    #[test]
    fn the_draw_table_is_one_concrete_range_plus_the_compiled_fillers() {
        let room = room_description();
        let count = room.mesh.vertices.len() as u32;
        assert_eq!(room.mesh.draws, vec![0..count, count..count, count..count]);
        assert_eq!(
            room.materials.len(),
            engine_renderer::PASS_FAMILY_MATERIAL_COUNT
        );
        assert_eq!(
            room.materials[0].texture, 1,
            "the room's concrete is the procedural concrete swatch"
        );
        for material in &room.materials {
            assert_eq!(
                material.specular, [0.0; 3],
                "unlit geometry reflects nothing"
            );
        }
    }

    /// The ground roles name the floor's walking surface as the wet
    /// receiver and reflect nothing (the DRY viewport never runs the
    /// pass; the roles still author the honest surface).
    #[test]
    fn the_ground_roles_name_the_floor_surface_and_reflect_nothing() {
        let room = room_description();
        let count = room.mesh.vertices.len() as u32;
        let receiver = &room.mesh.vertices
            [room.ground.receiver.start as usize..room.ground.receiver.end as usize];
        assert!(!receiver.is_empty(), "the receiver is non-empty");
        for vertex in receiver {
            assert_eq!(vertex.pos[1], 0.0, "the floor's top face sits at y = 0");
            assert_eq!(
                vertex.normal,
                [0.0, 1.0, 0.0],
                "the walking surface faces up"
            );
            assert!(
                vertex.pos[0] >= LAYOUT_BOXES[0].0[0]
                    && vertex.pos[0] <= LAYOUT_BOXES[0].1[0]
                    && vertex.pos[2] >= LAYOUT_BOXES[0].0[2]
                    && vertex.pos[2] <= LAYOUT_BOXES[0].1[2],
                "the receiver is inside the floor slab: {:?}",
                vertex.pos
            );
        }
        assert_eq!(room.ground.receiver_plane_y, 0.0);
        assert_eq!(
            room.ground.reflected,
            [count..count, count..count],
            "the dry viewport reflects nothing"
        );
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

    /// UNLIT, bit-exactly: under the viewport's light the CPU oracle
    /// of the lit equation returns the albedo itself for every
    /// normal and view direction — no shading survives.
    #[test]
    fn the_unlit_light_renders_exact_albedo() {
        let light = unlit_light();
        assert_eq!(light.light_color, [0.0; 3]);
        assert_eq!(light.ambient, [1.0; 3]);
        let material = room_description().materials[0];
        let albedo = [0.31, 0.62, 0.83];
        for (normal, view) in [
            ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.0, -1.0, 0.0], [0.0, 0.5, -0.5]),
            ([0.6, 0.8, 0.0], [-0.3, 0.4, 0.5]),
            ([-0.7, 0.0, 0.7], [0.1, 0.9, 0.2]),
        ] {
            assert_eq!(
                lit_surface_color(albedo, normal, view, material, light),
                albedo,
                "unlit: the lit equation collapses to the albedo for normal {normal:?}"
            );
        }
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

    /// The project screen's frame shape: the layout's editor camera
    /// and eye, the crate on the world layer, the passed HUD, and
    /// the room's DRY UNLIT scene half — light only, every other
    /// pass off.
    #[test]
    fn the_project_submission_is_the_dry_unlit_editor_frame() {
        let extent = (780, 460);
        let aspect = 780.0 / 460.0;
        let world = crate_world_vertices(RESTART_TRANSLATION);
        let submission = project_submission(aspect, extent, &world, &[]);
        assert_eq!(submission.camera.eye, EDITOR_EYE);
        assert_eq!(submission.camera.view_proj, editor_view_projection(aspect));
        assert_eq!(submission.output.window_size, extent);
        assert_eq!(submission.layers.world, world.as_slice());
        assert!(submission.layers.hud.is_empty());
        let scene = submission
            .scene
            .expect("the project screen renders the room");
        assert_eq!(scene.light, unlit_light());
        assert!(scene.shadows.is_none(), "dry: no shadow pass");
        assert!(scene.population.is_none() && scene.population_snapshot.is_none());
        assert!(scene.sky.is_none(), "dry: no sky");
        assert!(!scene.post, "dry: no HDR post chain");
        assert!(scene.wet.is_none(), "dry: no wet reflection");
    }

    /// The composition is pure (two assemblies byte-identical) and
    /// genuinely its own content — neither the corner's nor the
    /// garage's mesh.
    #[test]
    fn the_room_is_own_content_and_composes_deterministically() {
        let room = room_description();
        assert_eq!(
            room,
            room_description(),
            "two assemblies are byte-identical"
        );
        let corner = corner_scene_description();
        let garage = garage_scene_description();
        assert_ne!(room.mesh.vertices, corner.mesh.vertices);
        assert_ne!(room.mesh.draws, corner.mesh.draws);
        assert_ne!(room.mesh.vertices, garage.mesh.vertices);
        assert_ne!(room.mesh.draws, garage.mesh.draws);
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
