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
//! translation.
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
}
