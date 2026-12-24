//! The M2/M3 editor viewport: the reference room composed on the
//! renderer's ADMITTED LIT-TEXTURED [`LitVertex`] pipeline (the
//! lit-material integration — the owner's §3.1 decided ruling,
//! restated by the 2026-12-01 evening directive §2a as the FIRST
//! RENDERER TASK of the M3 kickoff).
//!
//! WHAT THIS MODULE OWNS (the contract, from
//! `crates/engine-slice/assets/reference-room/layout.json` — the
//! content contract): the four static boxes in layout order (a
//! floor and three walls, concrete) built as FULL box faces — 144
//! lit vertices — attached once through
//! [`engine_renderer::Renderer::attach_scene`] as the room's
//! [`engine_renderer::SceneDescription`] (world-space
//! position/outward-normal/UV [`LitVertex`] geometry, the lit
//! concrete `Material`, the procedural concrete albedo, the world
//! bounds, the wet roles); the crate as a SEPARATE 36-vertex box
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
//! LIT, RESIDENT (the owner's DECIDED ruling, verbatim essence):
//! "the room's lit material composes on the ADMITTED LIT-TEXTURED
//! LitVertex pipeline — RegionStatics stays the unlit/static
//! specialist (no second lighting contract); the lit pipeline is
//! the teeth-proven route with shadow/skinning composition and is
//! where M5's imported glTF meshes ride anyway, so the room
//! integrated through it survives asset import unchanged." The
//! room's immutable mesh uploads ONCE at attach (144 × 32-byte
//! vertices) and renders Blinn-Phong textured under the pipeline's
//! day preset ([`editor_light`]); the frame's per-frame bytes
//! carry the crate alone (864) on the world layer plus the lit
//! pass's FrameParams uniform — never the room's mesh. The
//! STOPGAP HISTORY this replaces: at the pre-§3.1 base the
//! contract admitted lit meshes only, so the room rode the lit
//! attach with the unlit-light collapse (`light_color` zeroed,
//! `ambient` [1,1,1] — every face exactly its albedo); §3.1 then
//! admitted the unlit kind and the room moved to RegionStatics as
//! the facet-shaded concrete stand-in "UNTIL the lit-material
//! integration" — THIS MODULE IS THAT INTEGRATION, and the
//! per-vertex facet shading dies with the stand-in (Blinn-Phong
//! replaces the multipliers).
//!
//! THE SPLIT (unchanged in shape): the room is immutable authored
//! content — the attach-once half; the crate's translation is
//! authored EDIT state that changes between frames, so it takes
//! the model's per-frame half (the world layer — the R4
//! whole-object authoring rule's own 36-vert-box shape). This
//! stage never re-attaches per edit. BOTH halves draw on the one
//! frame: the crate's world layer draws on the scene-backed frame
//! through the frame recorder's dynamic-region draw (the stage-A
//! latent defect — the world layer drew only on layers-only
//! frames — closed by this integration in
//! `engine_renderer`'s `vulkan::frame`; the composition is a
//! command-level no-op for every scene-backed consumer that
//! submits empty layers, which is all of them but this one).

use engine_renderer::lit_scene::{LightParams, Material, SceneBox};
use engine_renderer::overlay::OverlayVertex;
use engine_renderer::proc_texture::{ProcTextureSet, procedural_texture};
use engine_renderer::scene::{SceneVertex, push_box};
use engine_renderer::{
    DynamicLayers, FrameCamera, FrameSubmission, GroundRoles, LitVertex, OutputTarget,
    PASS_FAMILY_MATERIAL_COUNT, SceneBounds, SceneDescription, SceneFrame, SceneMesh,
};

use crate::app::scene::SceneObject;
use crate::math::{Mat4, camera_view, mul};

/// Six vertices per quad — two complete triangles, the lit mesh's
/// triangle-list emission unit (every draw boundary the room's
/// table carries is a multiple of it, the CA-15 admission
/// contract).
const QUAD_VERTICES: u32 = 6;
pub(super) const ROOM_VERTICES: usize = ROOM_BOXES.len() * 6 * QUAD_VERTICES as usize;

/// The reference room's four static boxes, in LAYOUT ORDER (the
/// floor first, then the three walls around the open +Z side):
/// world min/max corners from
/// `assets/reference-room/layout.json`, all concrete (the room's
/// one material — material 0).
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

/// The room's material table — the lit concrete (the procedural
/// set's concrete swatch under Blinn-Phong: the facade material's
/// own broad dim specular and 2³ shininess, the admitted
/// power-of-two domain). THREE entries because the pass families'
/// descriptor sets are COMPILED for
/// [`PASS_FAMILY_MATERIAL_COUNT`] (the documented S6 boundary —
/// the assert pins it): the room authors ONE material, so every
/// entry is that concrete and materials 1 and 2 fill the compiled
/// shape with EMPTY draw ranges (the legal draws-nothing no-op —
/// the corner authoring's own filler discipline).
const ROOM_MATERIALS: [Material; 3] = [
    Material {
        texture: 0,
        specular: [0.2, 0.2, 0.22],
        shininess: 8,
    },
    Material {
        texture: 0,
        specular: [0.2, 0.2, 0.22],
        shininess: 8,
    },
    Material {
        texture: 0,
        specular: [0.2, 0.2, 0.22],
        shininess: 8,
    },
];

// The authoring's table carries the pass families' compiled shape.
const _: () = assert!(ROOM_MATERIALS.len() == PASS_FAMILY_MATERIAL_COUNT);

/// The layout's editor camera: the eye, the look-at target, and
/// the vertical field of view that frame both the starter crate
/// and the M2 restart check at [1.25, 0, -1.5]. NAV-3: the eye and
/// target are the [`crate::app::nav::NavCamera`]'s DEFAULT pose
/// (an un-navigated frame renders and picks through exactly these
/// bits), and the vertical FOV feeds the pan and frame ops' shared
/// half-fov — hence the module-tree visibility.
pub(in crate::app) const EDITOR_EYE: [f32; 3] = [5.0, 4.0, 7.0];
pub(in crate::app) const EDITOR_TARGET: [f32; 3] = [0.0, 0.5, 0.0];
pub(in crate::app) const EDITOR_VERTICAL_FOV_DEGREES: f32 = 50.0;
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
/// `crate-wood.png` until the crate's own lit-material milestone
/// (the crate rides the UNLIT region pipeline by the owner's
/// ruling — RegionStatics's route — so its color stays per-vertex).
pub(super) const CRATE_COLOR: [f32; 3] = [0.58, 0.42, 0.26];
/// The crate box's dimensions (the play composer's static boxes —
/// the same footprint/height the editing frame's emitter rides).
pub(super) const CRATE_FOOTPRINT: f32 = CRATE_LOCAL_MAX[0] - CRATE_LOCAL_MIN[0];
pub(super) const CRATE_HEIGHT: f32 = CRATE_LOCAL_MAX[1] - CRATE_LOCAL_MIN[1];
/// The SELECTED object's box color (Phase 1, slice c — the visible
/// representation of the pick): the editor chrome's own accent, so
/// the highlighted box and the outliner's selected row read as ONE
/// selection state.
const SELECTED_BOX_COLOR: [f32; 3] = [0.46, 0.90, 0.81];

/// Emits one FULL box — all six faces, six vertices per face (the
/// layout contract's full-face boxes: 4 × 36 = 144 lit vertices).
/// The face order, corner winding, and per-face normals/UV axes
/// follow `engine_renderer::lit_mesh::mesh_from_boxes`'s shared
/// quad convention (front +Z, back −Z, right +X, left −X, top +Y),
/// with the underside (−Y) authored last in the same outward
/// convention — the reference room's floor slab and walls are full
/// boxes rather than the corner route's ground-quad-and-walls
/// shape, so the room emits its own geometry over the same
/// `LitVertex` vocabulary (position, outward unit normal, planar
/// UV at one tile per 4 m); the room's boxes are rectangular in XZ
/// (the floor is 8.4 × 8.2), so the square-ground-quad builder
/// itself cannot emit them.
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
/// base submission is dry. F8 uses the attached bounds, authored
/// with the scene (the description's validated field).
fn room_bounds() -> SceneBounds {
    let (min, max) = engine_renderer::shadows::scene_bounds(&ROOM_BOXES);
    SceneBounds { min, max }
}

/// Assembles the deterministic lit room shared by the editor previews.
pub(super) fn room_description() -> SceneDescription {
    let mut vertices = Vec::with_capacity(ROOM_VERTICES);
    for box_ in ROOM_BOXES {
        push_box_faces(&mut vertices, box_.min, box_.max);
    }
    let count = vertices.len() as u32;
    SceneDescription {
        mesh: SceneMesh {
            vertices,
            draws: vec![0..count, count..count, count..count],
        },
        materials: ROOM_MATERIALS.to_vec(),
        textures: ProcTextureSet {
            // The room's ONE albedo — the generator's own concrete
            // facade swatch (deterministic, byte-stable, admitted
            // through the existing texture surface under the
            // D-G5-1 linear-data role; the reference room's PNGs
            // are the asset-import milestone's content).
            textures: vec![procedural_texture(1)],
        },
        bounds: room_bounds(),
        ground: GroundRoles {
            // The floor box's TOP face — box 0's fifth face in the
            // emission order above: the walking surface a wet pass
            // would re-rasterize (the dry viewport never declares
            // one; the role still names the honest surface, and
            // the admission requires a non-empty receiver).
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

/// The ray's reachable span through one world box, clipped to
/// t ≥ 0 (the forward half-line a pointer ray casts): the slab
/// test's span form, `None` when the ray misses the box. An
/// origin inside the box is a hit (the span starts at 0). The
/// shared body behind [`ray_hits_crate`] and [`pick_object`] —
/// one slab test, never re-derived in two places.
fn slab_span(
    origin: [f32; 3],
    direction: [f32; 3],
    min: [f32; 3],
    max: [f32; 3],
) -> Option<[f32; 2]> {
    let mut span = [0.0f32, f32::INFINITY];
    for axis in 0..3 {
        let (o, d) = (origin[axis], direction[axis]);
        if d == 0.0 {
            if o < min[axis] || o > max[axis] {
                return None;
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
    (span[0] <= span[1]).then_some(span)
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
pub(super) fn rebuild_crate_world_vertices(vertices: &mut Vec<SceneVertex>, translation: [f32; 3]) {
    let footprint = CRATE_LOCAL_MAX[0] - CRATE_LOCAL_MIN[0];
    let height = CRATE_LOCAL_MAX[1] - CRATE_LOCAL_MIN[1];
    vertices.clear();
    vertices.reserve(6 * QUAD_VERTICES as usize);
    push_box(vertices, translation, footprint, height, CRATE_COLOR);
}

/// One authored object's world box translation for RENDERING and
/// PICKING: the COMPOSED world pose (Phase 1, slice d — the
/// translation chain-sum up the parent chain), with the HELD
/// object's WORKING local substituted for its durable one (the live
/// gizmo pose — the box the eye sees, the whole subtree following).
/// `None` for an id the document does not hold (a stale machine
/// target after a structural edit renders and picks nowhere — the
/// delete-to-empty safety).
fn object_world_translation(
    objects: &[SceneObject],
    held: u64,
    working: [f32; 3],
    pending: &[crate::app::edit::PendingEntry],
    id: u64,
) -> Option<[f32; 3]> {
    crate::app::scene::composed_world_pose(objects, id, held, working, pending)
}

/// One authored object's world BOX — the crate-local bounds at the
/// object's composed world translation (the box rendering and
/// picking already use): the frame-selected target's PICK BOUNDS
/// (NAV-3 — what the frame shows is what the pick selects; a
/// mesh-placed object's visible extent is its mesh's world AABB
/// instead, which the router derives beside this). `None` for an
/// id the document does not hold.
pub(in crate::app) fn object_world_box(
    objects: &[SceneObject],
    held: u64,
    working: [f32; 3],
    pending: &[crate::app::edit::PendingEntry],
    id: u64,
) -> Option<([f32; 3], [f32; 3])> {
    object_world_translation(objects, held, working, pending, id).map(crate_world_bounds)
}

/// Every authored object's world-layer box — the multi-object
/// editing frame's visible representation (Phase 1, slices a/c):
/// one 36-vertex crate box per object, in the document's canonical
/// id order, at each object's current translation (the held
/// object's at its WORKING pose — the drag's visible target), the
/// SELECTED object's box in the chrome accent (the pick's visible
/// representation — the highlighted box and the outliner's selected
/// row read as one selection state). `suppress` names the objects
/// whose boxes hide this frame (the M5 mesh-replacement law's
/// per-object form: a placed composition renders the object's
/// imported mesh INSTEAD of its box while the placement holds at
/// the object's current pose — see `ProjectScreen::crate_gizmo`).
/// Into the caller's WARMED buffer (cleared and refilled; capacity
/// grows once for the largest collection a build has served — the
/// crate emitter's own zero-allocation law, per object at
/// authoring scales).
pub(super) fn rebuild_objects_world_vertices(
    vertices: &mut Vec<SceneVertex>,
    objects: &[SceneObject],
    held: u64,
    working: [f32; 3],
    pending: &[crate::app::edit::PendingEntry],
    selected: Option<u64>,
    suppress: &dyn Fn(u64) -> bool,
) {
    vertices.clear();
    vertices.reserve(objects.len() * 6 * QUAD_VERTICES as usize);
    let footprint = CRATE_LOCAL_MAX[0] - CRATE_LOCAL_MIN[0];
    let height = CRATE_LOCAL_MAX[1] - CRATE_LOCAL_MIN[1];
    for object in objects {
        if suppress(object.id) {
            continue;
        }
        let translation = object_world_translation(objects, held, working, pending, object.id)
            .expect("the iterated object is held");
        let color = if selected == Some(object.id) {
            SELECTED_BOX_COLOR
        } else {
            CRATE_COLOR
        };
        push_box(vertices, translation, footprint, height, color);
    }
}

#[cfg(test)]
pub(super) fn crate_world_vertices(translation: [f32; 3]) -> Vec<SceneVertex> {
    let mut vertices = Vec::new();
    rebuild_crate_world_vertices(&mut vertices, translation);
    vertices
}

#[cfg(test)]
/// The objects emitter's test view: one fresh Vec per call.
pub(super) fn objects_world_vertices(
    objects: &[SceneObject],
    held: u64,
    working: [f32; 3],
    pending: &[crate::app::edit::PendingEntry],
    selected: Option<u64>,
    suppress: &dyn Fn(u64) -> bool,
) -> Vec<SceneVertex> {
    let mut vertices = Vec::new();
    rebuild_objects_world_vertices(
        &mut vertices,
        objects,
        held,
        working,
        pending,
        selected,
        suppress,
    );
    vertices
}

/// Whether a finite pick ray from `origin` along `direction`
/// reaches the crate's world box — the slab test over local bounds
/// and translation (an origin inside the box is a hit: a drag
/// starts on the crate). The single-object pick's own battery form
/// (the production pick is [`pick_object`]); the viewport battery
/// drives it directly.
#[cfg(test)]
pub(super) fn ray_hits_crate(origin: [f32; 3], direction: [f32; 3], translation: [f32; 3]) -> bool {
    let (min, max) = crate_world_bounds(translation);
    slab_span(origin, direction, min, max).is_some()
}

/// The NEAREST authored object a finite pick ray reaches — the
/// multi-object viewport pick (Phase 1, slice a): every object's
/// world box (the HELD object's at its WORKING translation, the
/// pose the viewport renders) slab-tested, the smallest ray-entry
/// t winning (the object in front; an exact tie keeps the lower id
/// — the canonical order, deterministic). `None` when the ray meets
/// no box (a press elsewhere displaces) or the document is empty
/// (the delete-to-empty state picks nothing).
pub(super) fn pick_object(
    objects: &[SceneObject],
    held: u64,
    working: [f32; 3],
    pending: &[crate::app::edit::PendingEntry],
    origin: [f32; 3],
    direction: [f32; 3],
) -> Option<u64> {
    let mut best: Option<(f32, u64)> = None;
    for object in objects {
        let Some(translation) =
            object_world_translation(objects, held, working, pending, object.id)
        else {
            continue;
        };
        let (min, max) = crate_world_bounds(translation);
        let Some(span) = slab_span(origin, direction, min, max) else {
            continue;
        };
        if best.is_none_or(|(entry, _)| span[0] < entry) {
            best = Some((span[0], object.id));
        }
    }
    best.map(|(_, id)| id)
}

/// The EDITOR AIM — the one tested place the editor's
/// offset-to-(yaw, pitch) derivation lives (the INPUTDET landing):
/// the SAME expression `waypoint_orientation` authors, on the
/// bit-portable routes — [`engine_core::atan2`] for both angles and
/// [`engine_core::hypot`] for the horizontal factor. The editor's
/// pick ray, projection and navigation all convert through THIS
/// seam (never re-deriving it), so the aim bits are identical on
/// every platform; the scripted route's own camera keeps the host
/// `waypoint_orientation` (the game-camera class the charter
/// leaves untouched — see `corner_demo`'s record there).
pub(in crate::app) fn editor_aim(offset: [f32; 3]) -> (f32, f32) {
    let [x, y, z] = offset;
    (
        engine_core::atan2(-x, -z),
        engine_core::atan2(y, engine_core::hypot(x, z)),
    )
}

/// The editor's half-FOV factor — `tan(fov/2)` on the bit-portable
/// [`engine_core::tan`] (the `sin_cos` pair's quotient). The pick
/// ray, the editor projection, the pan scale and the frame distance
/// all read THIS one value (the projection/pick identity the host
/// `tan` used to carry, now portable: one tested place, one set of
/// bits on every platform).
pub(in crate::app) fn editor_half_fov() -> f32 {
    engine_core::tan((EDITOR_VERTICAL_FOV_DEGREES / 2.0).to_radians())
}

/// The editor's perspective — the portable twin of
/// [`crate::math::perspective`] for the EDITOR path alone: the same
/// y-UP NDC, [0, 1] depth and cell layout, with the focal factor
/// from [`editor_half_fov`] (the projection/pick identity: the
/// projection's focal and the pick ray's half-FOV are the SAME
/// bits, exactly as they were when both rode one host `tan` call).
/// `math::perspective` itself stays on the host `tan` for the
/// scripted route, encounter and garage cameras — the game-camera
/// class the input-determinism charter leaves untouched.
pub(in crate::app) fn editor_perspective(aspect: f32, near: f32, far: f32) -> Mat4 {
    let focal = 1.0 / editor_half_fov();
    let mut matrix = [[0.0f32; 4]; 4];
    matrix[0][0] = focal / aspect;
    matrix[1][1] = focal;
    matrix[2][2] = far / (near - far);
    matrix[2][3] = -1.0;
    matrix[3][2] = near * far / (near - far);
    matrix
}

/// The world-space pick ray through a renderer PIXEL under a
/// NAVIGATED editor camera — the inverse of that camera's
/// projection, built from the SAME basis and half-FOV the
/// projection authors (never re-derived differently in two places):
/// the pixel lands in the authored y-UP NDC (the space
/// [`view_projection_for`] writes before the shader boundary's
/// single Y flip), the view-space direction factors come from the
/// projection's own focal identity (`x_view = ndc_x · aspect ·
/// tan(fov/2)`, `y_view = ndc_y · tan(fov/2)` at unit depth), and
/// the world direction is that view vector through the camera's
/// rotation basis — [`crate::math::camera_right`], the rotation's
/// up column, and [`crate::math::camera_forward`]. `extent` must be
/// nonzero (the callers guard it); the ray is UNNORMALIZED (the
/// pick's slab test and the plane intersection are scale-invariant
/// in the direction's magnitude). Deterministic: the same pixel
/// yields the same ray bits on EVERY platform — the aim and the
/// half-FOV both ride the bit-portable routes ([`editor_aim`],
/// [`editor_half_fov`]; the INPUTDET landing closing the DEAUTH
/// trace's open residual class), and the rotation basis was already
/// bit-portable (engine-core's `sin_cos` through
/// `math::camera_rotation`).
///
/// NAV-3: the edit machine casts through the camera the router
/// pushes per event, so the pick follows the navigated pose exactly
/// as rendering does; the default camera's ray is bit-identical to
/// the fixed camera this module always authored (the fixture form
/// [`pointer_ray`] below pins that identity by delegation, not by
/// re-derivation).
pub(in crate::app) fn pointer_ray_for(
    camera: &crate::app::nav::NavCamera,
    pixel: [f32; 2],
    extent: (u32, u32),
) -> ([f32; 3], [f32; 3]) {
    let eye = camera.eye();
    let target = camera.target();
    let offset = std::array::from_fn(|axis| target[axis] - eye[axis]);
    let (yaw, pitch) = editor_aim(offset);
    let right = crate::math::camera_right(yaw, pitch, 0.0);
    let forward = crate::math::camera_forward(yaw, pitch, 0.0);
    let rotation = crate::math::camera_rotation(yaw, pitch, 0.0);
    let up = [rotation[1][0], rotation[1][1], rotation[1][2]];
    // The projection's own focal factor (the identity the portable
    // half-FOV carries: the pick and the projection read ONE value,
    // exactly as they did when both rode the same host `tan`).
    let half = editor_half_fov();
    let aspect = extent.0 as f32 / extent.1 as f32;
    let ndc_x = pixel[0] / (extent.0 as f32 * 0.5) - 1.0;
    let ndc_y = 1.0 - pixel[1] / (extent.1 as f32 * 0.5);
    let mut direction = [0.0f32; 3];
    for axis in 0..3 {
        direction[axis] =
            ndc_x * aspect * half * right[axis] + ndc_y * half * up[axis] + forward[axis];
    }
    (eye, direction)
}

/// The fixed-camera fixture form: the layout camera's pick ray —
/// the batteries' and the machine's born pose, delegated to
/// [`pointer_ray_for`] so the default is the SAME derivation, never
/// a second one.
#[cfg(test)]
pub(super) fn pointer_ray(pixel: [f32; 2], extent: (u32, u32)) -> ([f32; 3], [f32; 3]) {
    pointer_ray_for(&crate::app::nav::NavCamera::default(), pixel, extent)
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

/// The editor camera's view-projection for a window aspect under a
/// NAVIGATED pose — the aim orientation from [`editor_aim`] (the
/// one tested place the editor's offset-to-yaw/pitch derivation
/// lives: the pick and the projection share the conversion, never
/// re-derive it) and the projection from [`editor_perspective`]
/// (the portable twin: the pick's half-FOV and the projection's
/// focal are the same bits).
pub(in crate::app) fn view_projection_for(
    camera: &crate::app::nav::NavCamera,
    aspect: f32,
) -> Mat4 {
    let eye = camera.eye();
    let target = camera.target();
    let offset = std::array::from_fn(|axis| target[axis] - eye[axis]);
    let (yaw, pitch) = editor_aim(offset);
    mul(
        &editor_perspective(aspect, EDITOR_NEAR, EDITOR_FAR),
        &camera_view(eye, yaw, pitch, 0.0),
    )
}

/// The layout camera's view-projection — the fixture form the
/// camera batteries pin, delegated to [`view_projection_for`] so
/// the default is the SAME derivation, never a second one.
#[cfg(test)]
pub(super) fn editor_view_projection(aspect: f32) -> Mat4 {
    view_projection_for(&crate::app::nav::NavCamera::default(), aspect)
}

/// The editor viewport's light: the lit pipeline's own DAY PRESET
/// — the reference lighting the corner route and every lit gate
/// prove (mid-afternoon sun from the southwest at ~45° elevation,
/// warm light over a cool ambient floor). Blinn-Phong replaces the
/// old route's per-vertex facet shading: the faces' NdotL against
/// this one direction is the shading, the concrete swatch the
/// albedo, [`ROOM_MATERIALS`]' specular the sheen.
pub(super) fn editor_light() -> LightParams {
    engine_renderer::lit_scene::day_preset()
}

/// One project-screen frame — the M3 submission shape: the
/// NAVIGATED editor camera (NAV-3 — the run loop's `NavRouter`
/// pose; the default is the layout camera, bit-identical), the
/// objects on the world layer, the hub's HUD, and the room's DRY
/// lit scene half (the day-preset light ONLY — no shadows, no
/// population, no sky, no post, no wet; the layout's wet/rain
/// comparisons are later milestones' content). The corner route's
/// own one-tested-place discipline (`corner_submission`): the
/// hub's project screen and the battery below share this builder,
/// never re-deriving the frame shape.
pub(super) fn project_submission<'a>(
    camera: crate::app::nav::NavCamera,
    aspect: f32,
    extent: (u32, u32),
    world: &'a [SceneVertex],
    hud: &'a [OverlayVertex],
) -> FrameSubmission<'a> {
    FrameSubmission {
        camera: FrameCamera {
            view_proj: view_projection_for(&camera, aspect),
            eye: camera.eye(),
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
            light: editor_light(),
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
    use engine_renderer::TextureExtent;
    use engine_renderer::lit_scene::{day_preset, lit_surface_color};
    use engine_renderer::textures::ColorSemantics;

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
    /// contract's full-face emission — 4 × 36 = 144 lit vertices).
    const BOX_VERTICES: usize = 36;
    /// The M2 restart check's crate translation (the layout's
    /// framed walkthrough edit).
    const RESTART_TRANSLATION: [f32; 3] = [1.25, 0.0, -1.5];
    /// The emission order's per-face normals and UV axes —
    /// `mesh_from_boxes`'s own convention, the facts the normals
    /// witness slices against: front +Z, back −Z, right +X, left
    /// −X, top +Y, underside −Y (authored last).
    const FACES: [([f32; 3], [usize; 2]); 6] = [
        ([0.0, 0.0, 1.0], [0, 1]),
        ([0.0, 0.0, -1.0], [0, 1]),
        ([1.0, 0.0, 0.0], [2, 1]),
        ([-1.0, 0.0, 0.0], [2, 1]),
        ([0.0, 1.0, 0.0], [0, 2]),
        ([0.0, -1.0, 0.0], [0, 2]),
    ];

    /// The static mesh is the layout's four boxes as FULL boxes, in
    /// layout order: 144 lit vertices, every vertex on its box's
    /// surface, all eight corners of every box present.
    #[test]
    fn the_static_mesh_is_four_full_boxes_in_layout_order() {
        let room = room_description();
        assert_eq!(
            room.mesh.vertices.len(),
            LAYOUT_BOXES.len() * BOX_VERTICES,
            "four full-face boxes: 144 lit vertices"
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

    /// The room's lit inputs: every face's six vertices carry that
    /// face's OUTWARD UNIT NORMAL and the planar one-tile-per-4 m
    /// UV over the face's own axes — the Blinn-Phong equation's
    /// geometry (a wrong or non-unit normal silently mis-shades
    /// every face), in the emission order's convention. The
    /// floor's TOP face (box 0, face 4) is the walking surface at
    /// y = 0 with the +Y normal — the surface the wet roles name
    /// and the gizmo drags along.
    #[test]
    fn the_room_carries_outward_face_normals_and_planar_uvs() {
        let room = room_description();
        for (box_index, (_min, _max)) in LAYOUT_BOXES.iter().enumerate() {
            for (face, (normal, axes)) in FACES.iter().enumerate() {
                let start = box_index * BOX_VERTICES + face * 6;
                for vertex in &room.mesh.vertices[start..][..6] {
                    assert_eq!(
                        vertex.normal, *normal,
                        "box {box_index} face {face}: the outward unit normal"
                    );
                    assert_eq!(
                        vertex.uv,
                        axes.map(|axis| vertex.pos[axis] / 4.0),
                        "box {box_index} face {face}: the planar UV at one tile per 4 m"
                    );
                }
            }
        }
        for vertex in &room.mesh.vertices[4 * 6..][..6] {
            assert_eq!(vertex.pos[1], 0.0, "the floor's top face sits at y = 0");
            assert_eq!(vertex.normal, [0.0, 1.0, 0.0]);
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

        const SAMPLES: usize = 256;
        let translations: [[f32; 3]; SAMPLES] =
            std::array::from_fn(|index| [index as f32 / 32.0, -0.0, -2.0]);
        let mut retained = Vec::new();
        rebuild_crate_world_vertices(&mut retained, [0.0; 3]);
        for translation in translations {
            retained.clear(); // The gizmo was hidden before the next translation.
            rebuild_crate_world_vertices(&mut retained, translation);
            let reference = crate_world_vertices(translation);
            assert_eq!(
                engine_animation::pod::cast_slice::<SceneVertex, u8>(&retained),
                engine_animation::pod::cast_slice::<SceneVertex, u8>(&reference)
            );
        }

        use std::hint::black_box;
        use std::time::Instant;

        let mut baseline_ns = [0; SAMPLES];
        let (baseline_allocs, _, _) = crate::test_allocations::measure(1, || {
            for (elapsed, translation) in baseline_ns.iter_mut().zip(translations) {
                let started = Instant::now();
                drop(black_box(crate_world_vertices(black_box(translation))));
                *elapsed = started.elapsed().as_nanos();
            }
        });
        let mut retained_ns = [0; SAMPLES];
        let (retained_allocs, _, _) = crate::test_allocations::measure(1, || {
            for (elapsed, translation) in retained_ns.iter_mut().zip(translations) {
                let started = Instant::now();
                rebuild_crate_world_vertices(&mut retained, black_box(translation));
                black_box(retained.as_slice());
                *elapsed = started.elapsed().as_nanos();
            }
        });
        assert_eq!(baseline_allocs, SAMPLES as u64);
        assert_eq!(retained_allocs, 0);
        for (route, mut ns, allocations) in [
            ("fresh", baseline_ns, baseline_allocs),
            ("retained", retained_ns, retained_allocs),
        ] {
            ns.sort_unstable();
            println!(
                "crate gizmo {route} samples={SAMPLES} median_ns={} p99_ns={} allocations={allocations}",
                ns[SAMPLES / 2],
                ns[(SAMPLES * 99).div_ceil(100) - 1]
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
        let (yaw, pitch) = editor_aim(offset);
        let rotation = crate::math::camera_rotation(yaw, pitch, 0.0);
        let up = [rotation[1][0], rotation[1][1], rotation[1][2]];
        let forward = normalize(offset);
        let distance = 8.0;
        let half = editor_half_fov();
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

    /// The project screen's frame shape: the layout's editor
    /// camera and eye, the crate on the world layer, the passed
    /// HUD — and the room's DRY lit scene half (the day-preset
    /// light; no shadows, no population, no snapshot, no sky, no
    /// post, no wet — the same dry pass set the pre-§3.1 stopgap
    /// declared, now under the REAL light the ruling composes).
    #[test]
    fn the_project_submission_declares_the_dry_lit_scene_half() {
        let extent = (780, 460);
        let aspect = 780.0 / 460.0;
        let world = crate_world_vertices(RESTART_TRANSLATION);
        let submission = project_submission(
            crate::app::nav::NavCamera::default(),
            aspect,
            extent,
            &world,
            &[],
        );
        assert_eq!(submission.camera.eye, EDITOR_EYE);
        assert_eq!(submission.camera.view_proj, editor_view_projection(aspect));
        assert_eq!(submission.output.window_size, extent);
        assert_eq!(submission.layers.world, world.as_slice());
        assert!(submission.layers.hud.is_empty());
        let scene = submission
            .scene
            .as_ref()
            .expect("the project screen declares the room's lit scene half");
        assert_eq!(scene.light, day_preset());
        assert!(scene.shadows.is_none(), "the dry viewport: no shadow pass");
        assert!(scene.population.is_none(), "no population");
        assert!(
            scene.population_snapshot.is_none(),
            "no retained population snapshot"
        );
        assert!(scene.sky.is_none(), "no sky pass");
        assert!(!scene.post, "no HDR post chain");
        assert!(scene.wet.is_none(), "no wet reflection");
    }

    /// The lit route's CONTRACT WITNESS: the room's description —
    /// the LitVertex mesh, the material table, the albedo set, the
    /// bounds, the wet roles — ADMITS through the lit tier's typed
    /// whole-description validation
    /// ([`SceneDescription::validate`], the check
    /// [`Renderer::attach_scene`] runs device-free before anything
    /// is built). The draw table is ONE concrete range plus the
    /// compiled shape's two empty fillers; the material table is
    /// the room's one lit concrete in the compiled three-entry
    /// shape; the albedo set is the ONE concrete swatch at the
    /// typed procedural extent. Two assemblies are byte-identical
    /// (the attach path's determinism), and the mesh is the room's
    /// own content — not the crate's world-layer box.
    #[test]
    fn the_room_description_admits_through_the_lit_scene_contract() {
        let room = room_description();
        room.validate()
            .expect("the reference room's description is valid lit content");
        let count = (LAYOUT_BOXES.len() * BOX_VERTICES) as u32;
        assert_eq!(
            room.mesh.draws,
            vec![0..count, count..count, count..count],
            "one concrete draw range plus the compiled shape's empty fillers"
        );
        assert_eq!(room.materials, ROOM_MATERIALS.to_vec());
        assert_eq!(
            room.materials.len(),
            PASS_FAMILY_MATERIAL_COUNT,
            "the pass families' compiled shape"
        );
        assert_eq!(
            room.textures.textures,
            vec![procedural_texture(1)],
            "the ONE concrete swatch, byte-stable"
        );
        assert_eq!(
            room.textures.textures[0].len() as u64,
            TextureExtent::PROC_ALBEDO.byte_len(),
            "the typed procedural extent's byte contract"
        );
        assert_eq!(
            room.mesh.vertices.len(),
            BOX_VERTICES * LAYOUT_BOXES.len(),
            "the room's own mesh — not the crate's 36-vertex box"
        );
        assert_ne!(
            room.mesh.vertices[0].pos,
            crate_world_vertices([0.0; 3])[0].pos,
            "the room is not the crate"
        );
        assert_eq!(
            room_description(),
            room,
            "two assemblies are byte-identical"
        );
    }

    /// The UPLOAD-COUNT WITNESS (the §3.1 comparison, lit form):
    /// the room's bytes ride the ATTACH ONCE and the frame's
    /// per-frame batch carries ONLY the crate — the §3.1 measured
    /// prize (the room out of the per-frame world-layer copy)
    /// HOLDS on the lit route, because `attach_scene` is the same
    /// upload-once shape `attach_region_statics` is:
    ///
    /// | row | §3.1 unlit route | this lane's lit route |
    /// |---|---|---|
    /// | room mesh, one-time | 3,456 B (144 × 24-B `SceneVertex`) | 4,608 B (144 × 32-B `LitVertex`) |
    /// | room albedo, one-time | — | 262,144 B (the one 256² RGBA8 swatch) |
    /// | room mesh, per frame | 0 | 0 |
    /// | crate, per frame | 864 B | 864 B |
    /// | scene-half uniform, per frame | — (layers-only) | 112 B (`FrameParams`, the WGSL-pinned layout) |
    ///
    /// The +1,152 one-time bytes buy the normal + UV the
    /// Blinn-Phong equation consumes; the 112-B uniform is the
    /// light the frame declares (the only per-frame scene-half
    /// write on the dry editor frame — no shadow, population, sky,
    /// post, or wet state exists to write).
    #[test]
    fn the_resident_room_leaves_the_crate_alone_in_the_per_frame_batch() {
        let extent = (780, 460);
        let aspect = 780.0 / 460.0;
        let world = crate_world_vertices(RESTART_TRANSLATION);
        let submission = project_submission(
            crate::app::nav::NavCamera::default(),
            aspect,
            extent,
            &world,
            &[],
        );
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
        let scene = submission.scene.as_ref().expect("the lit scene half");
        assert!(
            scene.population.is_none() && scene.population_snapshot.is_none(),
            "no per-frame population bytes on any route"
        );
        let room = room_description();
        assert_eq!(
            std::mem::size_of_val(room.mesh.vertices.as_slice()),
            4_608,
            "the room's one-time mesh upload: 144 lit vertices × 32 B"
        );
        assert_eq!(
            room.textures.textures.iter().map(Vec::len).sum::<usize>(),
            262_144,
            "the room's one-time albedo upload: the single swatch's bytes"
        );
    }

    /// The lit tier's REFUSAL TEETH: the whole-description
    /// validation refuses the room's malformed forms exactly as it
    /// refuses every other scene's — a non-power-of-two shininess
    /// (the shader's repeated-squaring exponent is exact only for
    /// powers of two), a nonfinite vertex component (malformed
    /// geometry reaches the shaders silently otherwise), an
    /// off-extent albedo, and an inverted draw range all refuse,
    /// building nothing.
    #[test]
    fn a_malformed_room_refuses_admission() {
        let mut authored = room_description();
        authored.materials[0].shininess = 12;
        let refusal = authored
            .validate()
            .expect_err("a non-power-of-two shininess refuses admission");
        assert!(refusal.to_string().contains("power of two"), "{refusal}");
        let mut nonfinite = room_description();
        nonfinite.mesh.vertices[0].pos[2] = f32::INFINITY;
        let refusal = nonfinite
            .validate()
            .expect_err("a nonfinite position refuses admission");
        assert!(refusal.to_string().contains("nonfinite"), "{refusal}");
        let mut off_extent = room_description();
        off_extent.textures.textures[0] = vec![0; 4];
        let refusal = off_extent
            .validate()
            .expect_err("an off-extent albedo refuses admission");
        assert!(refusal.to_string().contains("bytes"), "{refusal}");
        let mut inverted = room_description();
        let count = inverted.mesh.vertices.len() as u32;
        inverted.mesh.draws[1] = count..count - 6;
        let refusal = inverted
            .validate()
            .expect_err("an inverted draw range refuses admission");
        assert!(refusal.to_string().contains("inverted"), "{refusal}");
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
            ROOM_BOXES.map(|box_| (box_.min, box_.max)),
            LAYOUT_BOXES,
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

    /// The LOOK WITNESS (the lit-material integration's own bar):
    /// the room renders LIT Blinn-Phong under the day preset —
    /// NOT the pre-§3.1 unlit-light collapse (every face exactly
    /// its albedo) and not the §3.1 facet-shaded stand-in. Through
    /// the CPU oracle (`lit_surface_color`, the equation the
    /// shader reproduces) over the room's own authored inputs: the
    /// albedo is the concrete swatch's OWN texel as the D-G5-1
    /// linear-data role decodes it (the exact value the sampler
    /// returns for those bytes), and the day sun from the
    /// southwest at 45° elevation lights the walking surface
    /// (NdotL > 0 — the diffuse term present, every channel above
    /// ambient-only) while the back wall's inner face (normal +Z)
    /// faces away (NdotL clamped to 0 — the step gate) and renders
    /// EXACTLY albedo · ambient, bit-for-bit the collapsed term
    /// the away face is owed.
    #[test]
    fn the_room_renders_lit_blinn_phong_under_the_day_preset() {
        let room = room_description();
        // The swatch's first texel, decoded exactly as the
        // linear-data role's sampling boundary decodes it.
        let texel: [u8; 4] = room.textures.textures[0][..4].try_into().unwrap();
        let decoded = ColorSemantics::LinearData.decode_texel(texel);
        let albedo = [decoded[0], decoded[1], decoded[2]];
        let light = editor_light();
        assert_eq!(
            light,
            day_preset(),
            "the editor light is the reference day preset"
        );
        let material = room.materials[0];
        let view_from =
            |point: [f32; 3]| std::array::from_fn(|axis| EDITOR_EYE[axis] - point[axis]);
        // The walking surface (the floor's top face, normal +Y)
        // faces the 45° sun: the lit equation, diffuse present.
        let lit = lit_surface_color(
            albedo,
            [0.0, 1.0, 0.0],
            view_from([0.0, 0.0, 0.0]),
            material,
            light,
        );
        for channel in 0..3 {
            assert!(
                lit[channel] > albedo[channel] * light.ambient[channel],
                "channel {channel}: the walking surface is LIT ({:?} vs ambient-only {:?})",
                lit,
                albedo.map(|value| value * light.ambient[channel])
            );
        }
        // The back wall's inner face (normal +Z) faces away from
        // the southwest sun: NdotL = 0 kills diffuse AND specular
        // — exactly albedo · ambient, bit-for-bit.
        let away = lit_surface_color(
            albedo,
            [0.0, 0.0, 1.0],
            view_from([0.0, 1.5, -3.9]),
            material,
            light,
        );
        for channel in 0..3 {
            assert_eq!(
                away[channel],
                albedo[channel] * light.ambient[channel],
                "channel {channel}: the away face is exactly ambient-dominated"
            );
        }
    }

    /// The pick ray rides the bit-portable routes end to end: the
    /// yaw/pitch frame `pointer_ray` builds is exactly engine-core's
    /// `sin_cos` pair, the aim is [`editor_aim`]'s `atan2`/`hypot`
    /// pair, and the half-FOV is [`editor_half_fov`]'s `tan` — no
    /// host trig remains on the editor pick path (the INPUTDET
    /// landing; the seam witnesses in `app::input_math` pin the
    /// whole route against the portable construction).
    #[test]
    fn pointer_ray_basis_pins_the_bit_portable_pair() {
        let offset = std::array::from_fn(|axis| EDITOR_TARGET[axis] - EDITOR_EYE[axis]);
        let (yaw, pitch) = editor_aim(offset);
        let (sin_yaw, cos_yaw) = engine_core::sin_cos(yaw);
        let (sin_pitch, cos_pitch) = engine_core::sin_cos(pitch);
        // R = Ry(yaw)·Rx(pitch)·Rz(0), column-major (Rz(0) is the
        // exact identity): the columns are the rotated basis axes.
        let expected = [
            [cos_yaw, 0.0, -sin_yaw, 0.0],
            [sin_pitch * sin_yaw, cos_pitch, sin_pitch * cos_yaw, 0.0],
            [cos_pitch * sin_yaw, -sin_pitch, cos_pitch * cos_yaw, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        assert_eq!(crate::math::camera_rotation(yaw, pitch, 0.0), expected);
        // The half-FOV is the projection's focal identity, computed
        // through the SAME portable route the projection reads (the
        // identity is the shared value, never a second derivation).
        let projection = editor_perspective(16.0 / 9.0, EDITOR_NEAR, EDITOR_FAR);
        assert_eq!(projection[1][1], 1.0 / editor_half_fov());
    }

    /// WITNESS (Phase 1, slice a — the multi-object visible
    /// representation and pick): every authored object renders its
    /// OWN 36-vertex box at its current translation (the held
    /// object's at its WORKING pose — the live gizmo), the
    /// suppressed object's box hides (the M5 mesh-replacement law),
    /// and the pick is the NEAREST hit — the box in front wins, an
    /// exact tie keeps the lower id (the canonical order), a miss
    /// and the emptied document pick nothing.
    #[test]
    fn every_object_renders_its_own_box_and_the_pick_takes_the_nearest() {
        let object = |id: u64, translation: [f32; 3]| SceneObject {
            id,
            translation,
            ..SceneObject::default()
        };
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
        let crate_bounds = |translation: [f32; 3]| {
            (
                std::array::from_fn(|axis| CRATE_LOCAL_MIN[axis] + translation[axis]),
                std::array::from_fn(|axis| CRATE_LOCAL_MAX[axis] + translation[axis]),
            )
        };
        let objects = [
            object(1, [0.0; 3]),
            object(2, [2.0, 0.0, 1.0]),
            object(3, [-2.5, 0.0, 0.0]),
        ];
        // The emitter: three boxes in the document's canonical id
        // order — the held object (1) at its WORKING pose, the
        // others at their durable ones.
        let working = [0.5, 0.0, 0.25];
        let none = |_: u64| false;
        let world = objects_world_vertices(&objects, 1, working, &[], None, &none);
        assert_eq!(world.len(), 3 * BOX_VERTICES, "one box per object");
        for (index, translation) in [working, [2.0, 0.0, 1.0], [-2.5, 0.0, 0.0]]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                bounds(&world[index * BOX_VERTICES..][..BOX_VERTICES]),
                crate_bounds(translation),
                "object slot {index} renders its own box at its current translation"
            );
        }
        // The warm-retained rebuild is byte-identical to the fresh
        // emission (the crate emitter's own law, per object).
        let mut retained = Vec::new();
        rebuild_objects_world_vertices(&mut retained, &objects, 1, working, &[], None, &none);
        assert_eq!(
            engine_animation::pod::cast_slice::<SceneVertex, u8>(&retained),
            engine_animation::pod::cast_slice::<SceneVertex, u8>(&world)
        );
        // Suppression hides exactly the named object's box (the M5
        // mesh-replacement law's per-object form).
        let suppress_second = |id: u64| id == 2;
        let suppressed = objects_world_vertices(&objects, 1, working, &[], None, &suppress_second);
        assert_eq!(suppressed.len(), 2 * BOX_VERTICES, "one box hides");
        assert_eq!(
            bounds(&suppressed[..BOX_VERTICES]),
            crate_bounds(working),
            "the held object's box stays"
        );
        assert_eq!(
            bounds(&suppressed[BOX_VERTICES..]),
            crate_bounds([-2.5, 0.0, 0.0]),
            "the later object's box stays"
        );
        // The pick: a ray through an object's box picks it; the held
        // object picks at its WORKING pose (the ray through the
        // working center hits, through the durable center misses); a
        // miss and the emptied document pick nothing.
        let toward = |point: [f32; 3]| std::array::from_fn(|axis| point[axis] - EDITOR_EYE[axis]);
        assert_eq!(
            pick_object(
                &objects,
                1,
                [0.0; 3],
                &[],
                EDITOR_EYE,
                toward([2.0, 0.5, 1.0])
            ),
            Some(2),
            "a ray through object 2's box picks object 2"
        );
        assert_eq!(
            pick_object(
                &objects,
                1,
                [0.0; 3],
                &[],
                EDITOR_EYE,
                toward([0.0, 0.5, 0.0])
            ),
            Some(1),
            "a ray through the held object's durable center picks it"
        );
        // The held object picks at its WORKING pose: with the held
        // box carried to a distant working translation, the ray
        // through the durable center now misses (the pick follows
        // the RENDERED pose — the live gizmo).
        let distant = [3.0, 0.0, 3.0];
        assert_eq!(
            pick_object(
                &objects,
                1,
                distant,
                &[],
                EDITOR_EYE,
                toward([0.0, 0.5, 0.0])
            ),
            None,
            "the held object picks at its WORKING pose — the durable center now misses"
        );
        assert_eq!(
            pick_object(
                &objects,
                1,
                distant,
                &[],
                EDITOR_EYE,
                toward([3.0, 0.5, 3.0])
            ),
            Some(1),
            "the ray through the working center hits"
        );
        assert_eq!(
            pick_object(
                &objects,
                1,
                [0.0; 3],
                &[],
                EDITOR_EYE,
                toward([0.0, 2.8, -4.1])
            ),
            None,
            "a ray through no box picks nothing"
        );
        assert_eq!(
            pick_object(&[], 1, [0.0; 3], &[], EDITOR_EYE, toward([0.0, 0.5, 0.0])),
            None,
            "the emptied document picks nothing"
        );
        // The NEAREST hit wins: a ray that passes through TWO boxes
        // picks the one in front. The ray from the editor eye toward
        // object 1's center also passes through a box placed on the
        // ray closer to the eye — the nearer box (object 2 at
        // [2.5, 1.75, 3.5], its center exactly on the ray's halfway
        // point) wins.
        let stacked = [object(1, [0.0; 3]), object(2, [2.5, 1.75, 3.5])];
        assert_eq!(
            pick_object(
                &stacked,
                1,
                [0.0; 3],
                &[],
                EDITOR_EYE,
                toward([0.0, 0.5, 0.0])
            ),
            Some(2),
            "the nearer box on the ray wins the pick"
        );
        // An exact tie keeps the lower id — the canonical order,
        // deterministic.
        let tied = [object(1, [0.0; 3]), object(2, [0.0; 3])];
        assert_eq!(
            pick_object(&tied, 1, [0.0; 3], &[], EDITOR_EYE, toward([0.0, 0.5, 0.0])),
            Some(1),
            "an exact tie keeps the lower id"
        );
    }

    /// WITNESS (Phase 1, slice d — the composed hierarchy in the
    /// viewport): a child's box renders and picks at its COMPOSED
    /// world pose (the translation chain-sum), and the held
    /// ancestor's WORKING local carries the whole subtree — the
    /// child's composed box follows the drag live.
    #[test]
    fn hierarchy_children_render_and_pick_at_their_composed_pose() {
        let object = |id: u64, translation: [f32; 3], parent: Option<u64>| SceneObject {
            id,
            translation,
            parent,
            ..SceneObject::default()
        };
        // The design's chain: 1 at [2, 0, 1] (root), 2 local
        // [1, 0, 1] under 1 — 2's COMPOSED world is [3, 0, 2].
        let chain = [
            object(1, [2.0, 0.0, 1.0], None),
            object(2, [1.0, 0.0, 1.0], Some(1)),
        ];
        let none = |_: u64| false;
        let world = objects_world_vertices(&chain, 1, [2.0, 0.0, 1.0], &[], None, &none);
        assert_eq!(world.len(), 2 * BOX_VERTICES, "both boxes render");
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
        let crate_bounds = |translation: [f32; 3]| {
            (
                std::array::from_fn(|axis| CRATE_LOCAL_MIN[axis] + translation[axis]),
                std::array::from_fn(|axis| CRATE_LOCAL_MAX[axis] + translation[axis]),
            )
        };
        assert_eq!(
            bounds(&world[..BOX_VERTICES]),
            crate_bounds([2.0, 0.0, 1.0]),
            "the parent's box renders at its own pose"
        );
        assert_eq!(
            bounds(&world[BOX_VERTICES..]),
            crate_bounds([3.0, 0.0, 2.0]),
            "the child's box renders at its COMPOSED pose (the chain-sum)"
        );
        // The pick through the child's composed box picks the child.
        let toward = |point: [f32; 3]| std::array::from_fn(|axis| point[axis] - EDITOR_EYE[axis]);
        assert_eq!(
            pick_object(
                &chain,
                1,
                [2.0, 0.0, 1.0],
                &[],
                EDITOR_EYE,
                toward([3.0, 0.5, 2.0]),
            ),
            Some(2),
            "a ray through the child's composed box picks the child"
        );
        // The held ancestor's WORKING local carries the subtree: the
        // parent's working pose moves to [2.5, 0, 1] and the child's
        // composed box follows to [3.5, 0, 2] — the drag's live
        // subtree motion.
        let dragging = objects_world_vertices(&chain, 1, [2.5, 0.0, 1.0], &[], None, &none);
        assert_eq!(
            bounds(&dragging[..BOX_VERTICES]),
            crate_bounds([2.5, 0.0, 1.0]),
            "the held parent's box renders at its working pose"
        );
        assert_eq!(
            bounds(&dragging[BOX_VERTICES..]),
            crate_bounds([3.5, 0.0, 2.0]),
            "the child's composed box follows the held ancestor's working pose"
        );
        assert_eq!(
            pick_object(
                &chain,
                1,
                [2.5, 0.0, 1.0],
                &[],
                EDITOR_EYE,
                toward([3.5, 0.5, 2.0]),
            ),
            Some(2),
            "the pick follows the composed working pose"
        );
    }
}
