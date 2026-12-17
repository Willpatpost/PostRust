//! THE CAMERA/POINTER INPUT-MATH TRACE (the DEAUTH landing, the
//! owner's handoff item-2 choose-A): every input-math path from a
//! pointer pixel to AUTHORED BYTES, documented and dispositioned —
//! the census the DECISIONS entry records and the batteries below
//! witness. This module owns the TRACE and its witnesses; the math
//! itself lives where it always lived (the gizmo, the viewport, the
//! edit machine) — nothing here re-derives production behavior.
//!
//! ## The chain (pixel → authored bytes)
//!
//! A gesture's authored value is minted by the edit machine's drag
//! math, which consumes the PICK RAY the viewport casts:
//!
//! 1. **The pick ray** (`viewport::pointer_ray_for`): the camera's
//!    aim `(yaw, pitch)` from `waypoint_orientation(eye→target)`,
//!    the basis through `math::camera_rotation` (bit-portable,
//!    engine-core's `sin_cos`), and the half-FOV factor
//!    `tan(fov/2)` — then fixed-order f32 from the pixel's NDC.
//! 2. **The drag math** (`edit::drag_motion` → `gizmo`): the axis
//!    closest-approach, the plane intersection, the RING ANGLE, the
//!    scale ratio — all pure fixed-order f32 over the ray — then
//!    `wrap_angle` (pure) and `snap_to_step` (libm-free by
//!    construction) onto the authored triple.
//! 3. **The authored bytes**: the gesture's `EditCommit` triples,
//!    persisted by the service's value ops and the (platform-
//!    uniform, separately pinned) save encoder.
//!
//! ## The dispositions (each node on the chain)
//!
//! - **`gizmo::ring_angle`'s `atan2`** — SWAPPED to engine-core's
//!   bit-portable [`engine_core::atan2`] by this landing (the one
//!   recorded residual on the authored-rotation path; the seam
//!   witness and the machine-level witness below pin it). The swap
//!   is a chartered, measured authored-byte movement: the host f32
//!   `atan2` measured 1 ulp off the correctly rounded narrowing on
//!   ~18% of the exhaustive census pairs, so ring gestures that
//!   land in the knife-edge class author different (correct)
//!   bits than the host route did.
//! - **`waypoint_orientation`'s `atan2` + `hypot`** and **the
//!   half-FOV `tan`** — **OPEN (the recorded residual class,
//!   deliberately kept)**: they feed the pick ray and the
//!   projection TOGETHER (the projection/pick identity is the
//!   shared host call — see `viewport::pointer_ray_for`'s own
//!   record), so closing them is a single owner-level semantic
//!   decision that moves the rendered view and every authored
//!   byte path at once, not a lane's convenience swap. The
//!   cross-platform byte-comparison protocol below measures the
//!   class; the missing-platform legs are MARKED OPEN.
//! - **The drag arithmetic, `wrap_angle`, `snap_to_step`, the
//!   numeric-field parse, the save encoder** — pure fixed-order
//!   f32 / libm-free (no disposition needed; already pinned by
//!   their own batteries).
//!
//! ## THE CROSS-PLATFORM BYTE-COMPARISON PROTOCOL (item 4)
//!
//! The compared artifact: the authored TRIPLES' f32 bit images a
//! fixed gesture script mints (the encoder below them is
//! platform-uniform by its own pins, so triple bit-identity IS
//! saved-byte identity; the reload leg below proves the round
//! trip). The script — identical on every platform: the born
//! fixture camera (`NavCamera::default()`, bit-identical to the
//! fixed layout camera), the extent `(780, 460)`, one selection
//! press, one ring drag, one scale-shaft drag, one translate-shaft
//! drag (in that order — the ring and scale pixels aim at the born
//! pivot, so the translate drag that moves it comes last) with the
//! snap config `translation 0.5 / rotation 15° / scale 0.25`, and
//! the releases. Run on each platform:
//!
//! ```text
//! cargo test -p engine-slice --lib input_math -- --nocapture
//! cargo test -p engine-core --lib atan2_full_axis --release -- --ignored --nocapture
//! ```
//!
//! and compare the printed `PROTOCOL LEG:` lines (the authored bit
//! images, the reload identity, the residual census) and the
//! exhaustive-sweep summary. LEGS: **Linux — RUN** (the values are
//! retained with this lane's evidence); **Windows, macOS —
//! MARKED OPEN** (this pod runs Linux only; the owner's runbook
//! carries the commands). The in-platform assertions (repeatability,
//! the reload round trip, the basis identity) hold on every
//! platform; only the cross-platform COMPARISON is open.

/// THE TRACE'S OWN SHAPE: this module's production surface is the
/// documentation above (the census, the dispositions, the
/// protocol) — the code below is the trace's TEST TIER, the
/// witnesses that give the dispositions teeth. Nothing here runs
/// in the shipped library: the production math lives where it
/// always lived, and the batteries are `cfg(test)`.
#[cfg(test)]
mod tests {
    use super::super::SceneObject;
    use super::super::edit::{EditMachine, VIEWPORT};
    use super::super::gizmo::{self, SnapConfig};
    use super::super::nav::NavCamera;
    use super::super::viewport;
    use engine_shell::{InputSnapshot, MouseButton};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// The protocol's fixed extent (the edit battery's own).
    const EXTENT: (u32, u32) = (780, 460);

    /// The one-object crate scene (the machine's pick surface).
    fn crate_scene() -> [SceneObject; 1] {
        [SceneObject {
            id: 1,
            ..SceneObject::default()
        }]
    }

    /// An idle motion frame at a pointer position.
    fn motion(position: [f32; 2]) -> InputSnapshot {
        InputSnapshot {
            pointer_position: Some((position[0], position[1])),
            focus_owner: Some(VIEWPORT),
            ..Default::default()
        }
    }

    /// A left-button press at a pointer position.
    fn press(position: [f32; 2]) -> InputSnapshot {
        InputSnapshot {
            pointer_position: Some((position[0], position[1])),
            focus_owner: Some(VIEWPORT),
            mouse_pressed: vec![MouseButton::Left],
            ..Default::default()
        }
    }

    /// A left-button release at a pointer position.
    fn release(position: [f32; 2]) -> InputSnapshot {
        InputSnapshot {
            pointer_position: Some((position[0], position[1])),
            focus_owner: Some(VIEWPORT),
            mouse_released: vec![MouseButton::Left],
            ..Default::default()
        }
    }

    /// The renderer-pixel position a world point projects to
    /// through the landed editor camera — the edit battery's own
    /// aim helper, restated here (the module never shares test
    /// scaffolding across files; the projection is the tested
    /// `editor_view_projection` seam, not a re-derivation).
    fn pixel_of(point: [f32; 3]) -> [f32; 2] {
        let aspect = EXTENT.0 as f32 / EXTENT.1 as f32;
        let view_proj = viewport::editor_view_projection(aspect);
        let mut clip = [0.0f32; 4];
        for row in 0..4 {
            clip[row] = view_proj[0][row] * point[0]
                + view_proj[1][row] * point[1]
                + view_proj[2][row] * point[2]
                + view_proj[3][row];
        }
        [
            (clip[0] / clip[3] + 1.0) * 0.5 * EXTENT.0 as f32,
            (1.0 - clip[1] / clip[3]) * 0.5 * EXTENT.1 as f32,
        ]
    }

    /// The ring plane's `(along, across)` pair for a ray — the
    /// shared-geometry oracle: the SAME pure-f32 steps
    /// `gizmo::ring_angle` runs (the cross product, the real
    /// `plane_point`, the offsets' dots), with the angle recovery
    /// left to the caller so the witness can hold the ROUTE under
    /// test and the geometry in common (the `expected_translation`
    /// precedent: the oracle and the machine share one tested
    /// conversion, never two derivations).
    fn ring_pair(
        origin: [f32; 3],
        direction: [f32; 3],
        pivot: [f32; 3],
        e1: [f32; 3],
        e2: [f32; 3],
    ) -> Option<(f32, f32)> {
        let normal = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let point = gizmo::plane_point(origin, direction, pivot, normal)?;
        let offset = [
            point[0] - pivot[0],
            point[1] - pivot[1],
            point[2] - pivot[2],
        ];
        let along = offset[0] * e1[0] + offset[1] * e1[1] + offset[2] * e1[2];
        let across = offset[0] * e2[0] + offset[1] * e2[1] + offset[2] * e2[2];
        if along * along + across * across < 1e-8 {
            return None;
        }
        Some((along, across))
    }

    /// THE SEAM WITNESS (RED at the base, green at the swap): the
    /// ring drag's angle recovery is engine-core's bit-portable
    /// `atan2`, not the host libm. The geometry is constructed so
    /// the plane meeting point, the offset and both dots carry the
    /// chosen pair EXACTLY (every component of the ray and the
    /// pivot is exact in f32 — no rounding anywhere before the
    /// angle recovery), and the chosen pair is the one where the
    /// host f32 seam measured 1 ulp OFF the correctly rounded
    /// narrowing this route takes (host `0xBF6AE140`, route
    /// `0xBF6AE13F` — the golden table's own row): at the base
    /// this witness fails on exactly those bits, which is the
    /// recorded residual made visible; after the swap it pins the
    /// seam.
    #[test]
    fn ring_angle_rides_the_bit_portable_atan2() {
        let pivot = [0.0, 0.5, 0.0];
        let e1 = [1.0, 0.0, 0.0];
        let e2 = [0.0, 0.0, 1.0];
        // The ray meets the pivot's plane one unit along the
        // plane's normal before the pivot, at the exact offset
        // (along, across) = (0.6056, −0.79120004).
        let origin = [0.6056, -0.5, -0.79120004];
        let direction = [0.0, 1.0, 0.0];
        let angle = gizmo::ring_angle(origin, direction, pivot, e1, e2)
            .expect("the ray meets the ring plane away from the pivot");
        assert_eq!(
            angle.to_bits(),
            engine_core::atan2(-0.79120004, 0.6056).to_bits(),
            "the ring seam must be engine-core's bit-portable atan2"
        );
        // The expected end state, frozen: the route's own golden
        // bit image for this pair (the host seam's divergent bit
        // is 0xBF6AE140, one ulp above).
        assert_eq!(angle.to_bits(), 0xBF6A_E13F);
    }

    /// THE MACHINE-LEVEL WITNESS (RED at the base, green at the
    /// swap): a completed ring gesture's AUTHORED rotation is the
    /// bit-portable route's value — the whole chain (pick ray →
    /// plane geometry → angle recovery → wrap → the authored
    /// triple) recomputed through the same tested seams with ONLY
    /// the angle recovery held to the in-tree route (the
    /// shared-geometry oracle above). The press pixel is the edit
    /// battery's own Y-ring press; the motion target was SWEPT at
    /// the landing for a pixel whose authored bits the two routes
    /// disagree on (130 of 1200 swept targets diverge — the
    /// knife-edge class; this one measured host `0x40067AB7` vs
    /// the in-tree route's `0x40067AB6`) — the authored-byte
    /// movement this landing is chartered to make, pinned at the
    /// machine level.
    #[test]
    fn the_ring_gesture_authors_the_bit_portable_rotation() {
        let mut machine = EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let center = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(center), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(center), EXTENT, EXTENT, &crate_scene());
        machine.set_gizmo_mode(gizmo::GizmoMode::Rotate);
        let ring_press = pixel_of([0.8828, 0.5, 1.1504]);
        // The swept divergent motion target (see the doc above).
        let ring_target = [213.086_03f32, 193.908_23f32];
        machine.frame(&press(ring_press), EXTENT, EXTENT, &crate_scene());
        machine.frame(&motion(ring_target), EXTENT, EXTENT, &crate_scene());
        let authored = machine.rotation();

        // The oracle: the same press/motion rays through the same
        // viewport seam, the same plane geometry, the in-tree angle
        // recovery, and the REAL wrap the machine applies (the
        // machine's born snap is off — the value passes through).
        let (origin_p, direction_p) =
            viewport::pointer_ray_for(&NavCamera::default(), ring_press, EXTENT);
        let (origin_t, direction_t) =
            viewport::pointer_ray_for(&NavCamera::default(), ring_target, EXTENT);
        let pivot = gizmo::gizmo_pivot([0.0; 3]);
        let (e1, e2) = gizmo::other_axes(1);
        let basis = [[1.0f32, 0.0, 0.0], [0.0f32, 1.0, 0.0], [0.0f32, 0.0, 1.0]];
        let (along_p, across_p) = ring_pair(origin_p, direction_p, pivot, basis[e1], basis[e2])
            .expect("the press meets the ring plane");
        let (along_t, across_t) = ring_pair(origin_t, direction_t, pivot, basis[e1], basis[e2])
            .expect("the motion meets the ring plane");
        let anchor = engine_core::atan2(across_p, along_p);
        let now = engine_core::atan2(across_t, along_t);
        let delta = gizmo::wrap_angle(now - anchor);

        assert_eq!(
            authored[1].to_bits(),
            (0.0f32 + delta).to_bits(),
            "the ring gesture's authored rotation must be the bit-portable route's value"
        );
        assert_eq!(
            authored[0].to_bits(),
            0.0f32.to_bits(),
            "the ring gesture never touches the X component"
        );
        assert_eq!(
            authored[2].to_bits(),
            0.0f32.to_bits(),
            "the ring gesture never touches the Z component"
        );
    }

    /// THE OPEN-CLASS MARKER (holds at the base and after the
    /// swap — the disposition, not a defect): the pick ray's
    /// rotation basis is bit-portable (`sin_cos` through
    /// `camera_rotation`), while the ray's remaining inputs —
    /// `waypoint_orientation`'s host `atan2`/`hypot` and the
    /// half-FOV host `tan` — are the RECORDED OPEN RESIDUAL the
    /// trace dispositions above (the projection/pick identity
    /// moves together or not at all; the owner's call). This
    /// witness pins the portable half at the fixture camera and
    /// counts, over a pixel sweep, how many rays the host route
    /// and a fully bit-portable counterfactual DISAGREE about on
    /// this platform — the census line the protocol compares
    /// across platforms (the count is platform evidence, never an
    /// assertion: it may legitimately differ between libms).
    #[test]
    fn pointer_ray_basis_is_portable_and_the_residual_census_is_printed() {
        let camera = NavCamera::default();
        let (eye, target) = (camera.eye(), camera.target());
        let offset = std::array::from_fn(|axis| target[axis] - eye[axis]);
        let (yaw, pitch) = crate::corner_demo::waypoint_orientation(offset);
        let (sin_yaw, cos_yaw) = engine_core::sin_cos(yaw);
        let (sin_pitch, cos_pitch) = engine_core::sin_cos(pitch);
        // The basis the ray builds (the viewport battery's own
        // identity — pinned here as the portable half of the trace).
        let rotation = crate::math::camera_rotation(yaw, pitch, 0.0);
        let expected = [
            [cos_yaw, 0.0, -sin_yaw, 0.0],
            [sin_pitch * sin_yaw, cos_pitch, sin_pitch * cos_yaw, 0.0],
            [cos_pitch * sin_yaw, -sin_pitch, cos_pitch * cos_yaw, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        assert_eq!(rotation, expected);

        // The census: the host route's ray vs the bit-portable
        // counterfactual (the in-tree atan2 for the aim, an f64
        // sqrt for the hypot, a sin/cos quotient for the tan — the
        // counterfactual routes an owner closure would take).
        let mut disagreements = 0u32;
        let mut total = 0u32;
        for step in 0..64u32 {
            let pixel = [8.0 + step as f32 * 12.0, 8.0 + (step % 17) as f32 * 9.0];
            let (_, host_direction) = viewport::pointer_ray_for(&camera, pixel, EXTENT);
            let counterfactual = portable_pointer_ray(&camera, pixel);
            total += 1;
            if host_direction != counterfactual {
                disagreements += 1;
            }
        }
        println!(
            "PROTOCOL LEG: pointer-ray residual census — the host route and the \
             bit-portable counterfactual disagree on {disagreements} of {total} swept \
             pixels on THIS platform (the open class: waypoint atan2/hypot + half-FOV \
             tan; Windows/macOS legs MARKED OPEN)"
        );
    }

    /// The bit-portable counterfactual for the census witness: the
    /// pick ray rebuilt with every host call replaced by a
    /// bit-portable route (the in-tree `atan2`, an exact-widened
    /// f64 `sqrt` for the hypot, a `sin/cos` quotient for the
    /// half-FOV tan). TEST-ONLY — it exists to MEASURE the open
    /// residual class, never to ship: the production ray keeps the
    /// host calls (the projection/pick identity, the recorded
    /// disposition).
    fn portable_pointer_ray(camera: &NavCamera, pixel: [f32; 2]) -> [f32; 3] {
        let (eye, target) = (camera.eye(), camera.target());
        let offset = std::array::from_fn(|axis| target[axis] - eye[axis]);
        let [x, y, z] = offset;
        // waypoint_orientation, portably: atan2(−x, −z) and
        // y.atan2(sqrt(x² + z²)) in exact-widened f64.
        let yaw = engine_core::atan2(-x, -z);
        let horizontal = (((x as f64) * (x as f64) + (z as f64) * (z as f64)).sqrt()) as f32;
        let pitch = engine_core::atan2(y, horizontal);
        let right = crate::math::camera_right(yaw, pitch, 0.0);
        let forward = crate::math::camera_forward(yaw, pitch, 0.0);
        let rotation = crate::math::camera_rotation(yaw, pitch, 0.0);
        let up = [rotation[1][0], rotation[1][1], rotation[1][2]];
        // The half-FOV factor, portably: sin(θ)/cos(θ) through the
        // bit-portable pair (NOT bit-identical to host tan — the
        // counterfactual's point).
        let half_angle = (viewport::EDITOR_VERTICAL_FOV_DEGREES / 2.0).to_radians();
        let (sin_half, cos_half) = engine_core::sin_cos(half_angle);
        let half = sin_half / cos_half;
        let aspect = EXTENT.0 as f32 / EXTENT.1 as f32;
        let ndc_x = pixel[0] / (EXTENT.0 as f32 * 0.5) - 1.0;
        let ndc_y = 1.0 - pixel[1] / (EXTENT.1 as f32 * 0.5);
        let mut direction = [0.0f32; 3];
        for axis in 0..3 {
            direction[axis] =
                ndc_x * aspect * half * right[axis] + ndc_y * half * up[axis] + forward[axis];
        }
        direction
    }

    /// THE SNAP-BOUNDARY COMPOSITION LAW (the charter's snap
    /// boundary class, at the composed level): through the REAL
    /// `ring_angle` inputs' pipeline order — angle recovery,
    /// `wrap_angle`, `snap_to_step` — every rotation-ladder rung
    /// the bit-portable `(sin, cos)` pair describes snaps back onto
    /// that rung's own grid multiple (within one ulp of the rung
    /// product; the branch-cut rung accepts either spelling of π,
    /// which name the same grid point). This is the law the ring
    /// drag's authored rotation rides: a pointer sitting exactly on
    /// a snap boundary never lands on the neighboring rung.
    #[test]
    fn snap_boundaries_compose_onto_the_rung_through_the_real_pipeline() {
        let steps_degrees = [5.0f32, 10.0, 15.0, 22.5, 30.0, 45.0];
        for &step_degrees in &steps_degrees {
            let step = step_degrees.to_radians();
            let rungs = (360.0 / step_degrees).round() as i32;
            for k in 0..rungs {
                let theta = k as f32 * step;
                let (s, c) = engine_core::sin_cos(theta);
                let angle = engine_core::atan2(s, c);
                let snapped = gizmo::snap_to_step(gizmo::wrap_angle(angle), step);
                // The rung product this grid point names (either
                // spelling at the branch cut).
                let above = (k as f32) * step;
                let below = ((k - rungs) as f32) * step;
                let near = |value: f32| (snapped - value).abs() <= ulp_of(value);
                assert!(
                    near(above) || near(below),
                    "step {step_degrees}° rung {k}: snapped {snapped:e} left the rung \
                     ({above:e} / {below:e})"
                );
            }
        }
    }

    /// One f32 ulp at a magnitude (the battery's tolerance unit).
    fn ulp_of(value: f32) -> f32 {
        let bits = value.abs().to_bits();
        let ulp = f32::from_bits(bits + 1) - value.abs();
        if ulp > 0.0 { ulp } else { f32::MIN_POSITIVE }
    }

    /// THE PROTOCOL WITNESS (holds on every platform; the
    /// cross-platform COMPARISON is the open part): the fixed
    /// gesture script — the born fixture camera, the extent, the
    /// selection press, a ring drag, a scale-shaft drag and a
    /// translate-shaft drag under the snap config, the releases —
    /// mints THE SAME authored bit images on every in-process
    /// repetition (repeatability), and the authored triples
    /// round-trip through the service's value ops and a
    /// reopen unchanged, with the reopened document re-saving as
    /// the same-encoding no-op (the reload leg: triple
    /// bit-identity together with the no-op IS saved-byte
    /// stability, the encoder being platform-uniform by its own
    /// pins). The printed `PROTOCOL LEG:` lines are the artifact
    /// each platform contributes to the comparison; Windows and
    /// macOS are MARKED OPEN.
    #[test]
    #[cfg(feature = "sqlite")]
    fn cross_platform_protocol_leg_is_repeatable_and_reloads() {
        let drive = || -> ([f32; 3], [f32; 3], [f32; 3]) {
            let mut machine = EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
            machine.set_snap(SnapConfig {
                translation: 0.5,
                rotation_degrees: 15.0,
                scale: 0.25,
                invert: false,
            });
            let center = pixel_of([0.0, 0.5, 0.0]);
            machine.frame(&press(center), EXTENT, EXTENT, &crate_scene());
            machine.frame(&release(center), EXTENT, EXTENT, &crate_scene());
            // The rotate Y-ring drag (the born pose — the ring's
            // pixels are aimed at the born pivot).
            machine.set_gizmo_mode(gizmo::GizmoMode::Rotate);
            let ring_press = pixel_of([0.8828, 0.5, 1.1504]);
            let ring_target = pixel_of([1.4377, 0.5, 0.1894]);
            machine.frame(&press(ring_press), EXTENT, EXTENT, &crate_scene());
            machine.frame(&motion(ring_target), EXTENT, EXTENT, &crate_scene());
            machine.frame(&release(ring_target), EXTENT, EXTENT, &crate_scene());
            // The scale X-shaft drag (the world-frame gizmo's
            // handles stay on the world axes through the rotation).
            machine.set_gizmo_mode(gizmo::GizmoMode::Scale);
            let scale_shaft = pixel_of([1.2, 0.5, 0.0]);
            let scale_target = pixel_of([1.9, 0.5, 0.0]);
            machine.frame(&press(scale_shaft), EXTENT, EXTENT, &crate_scene());
            machine.frame(&motion(scale_target), EXTENT, EXTENT, &crate_scene());
            machine.frame(&release(scale_target), EXTENT, EXTENT, &crate_scene());
            // The translate X-shaft drag, LAST (it moves the pivot
            // every later gesture would aim at).
            machine.set_gizmo_mode(gizmo::GizmoMode::Translate);
            let shaft = pixel_of([1.2, 0.5, 0.0]);
            let shaft_target = pixel_of([1.7, 0.5, 0.0]);
            machine.frame(&press(shaft), EXTENT, EXTENT, &crate_scene());
            machine.frame(&motion(shaft_target), EXTENT, EXTENT, &crate_scene());
            machine.frame(&release(shaft_target), EXTENT, EXTENT, &crate_scene());
            (machine.translation(), machine.rotation(), machine.scale())
        };
        let first = drive();
        let second = drive();
        assert_eq!(
            first.0.map(f32::to_bits),
            second.0.map(f32::to_bits),
            "the protocol script must repeat bit-identically (translation)"
        );
        assert_eq!(
            first.1.map(f32::to_bits),
            second.1.map(f32::to_bits),
            "the protocol script must repeat bit-identically (rotation)"
        );
        assert_eq!(
            first.2.map(f32::to_bits),
            second.2.map(f32::to_bits),
            "the protocol script must repeat bit-identically (scale)"
        );

        // The service leg: the authored triples through the value
        // ops, save, reopen — the reload round trip.
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-input-math-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut service = crate::app::ProjectService::create(&root).unwrap();
        service.move_object(1, first.0).unwrap();
        service.set_object_rotation(1, first.1).unwrap();
        service.set_object_scale(1, first.2).unwrap();
        // Close before reopening: one writer owns the project at a
        // time (the create/open/close boundary's own law).
        service.close().unwrap();
        let mut reopened = crate::app::ProjectService::open(&root).unwrap();
        let object = reopened.object();
        assert_eq!(
            object.translation.map(f32::to_bits),
            first.0.map(f32::to_bits),
            "the reload must restore the authored translation bits"
        );
        assert_eq!(
            object.rotation.map(f32::to_bits),
            first.1.map(f32::to_bits),
            "the reload must restore the authored rotation bits"
        );
        assert_eq!(
            object.scale.map(f32::to_bits),
            first.2.map(f32::to_bits),
            "the reload must restore the authored scale bits"
        );
        // The same-encoding no-op: the reopened, unchanged document
        // re-saves as the honest no-op (saved-byte stability).
        let document = reopened.document().clone();
        let outcome = reopened.save_document(&document).unwrap();
        assert!(
            !outcome.changed,
            "the unchanged reopened document must re-save as the same-encoding no-op"
        );

        println!(
            "PROTOCOL LEG: authored bits — translation {:08x?} rotation {:08x?} scale \
             {:08x?}; reload identity + same-encoding no-op HOLD (this platform; the \
             cross-platform comparison of these lines is the open protocol — Windows, \
             macOS MARKED OPEN)",
            first.0.map(f32::to_bits),
            first.1.map(f32::to_bits),
            first.2.map(f32::to_bits),
        );
    }
}
