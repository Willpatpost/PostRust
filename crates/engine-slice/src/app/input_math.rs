//! THE CAMERA/POINTER INPUT-MATH TRACE (the DEAUTH landing's
//! owner's handoff item-2 choose-A, CLOSED by the INPUTDET landing
//! — the owner's input-determinism-B directive, the Dec-17 handoff
//! brief's item 5): every input-math path from a pointer pixel to
//! AUTHORED BYTES, documented and dispositioned — the census the
//! DECISIONS entry records and the batteries below witness. This
//! module owns the TRACE and its witnesses; the math itself lives
//! where it always lived (the gizmo, the viewport, the edit
//! machine) — nothing here re-derives production behavior.
//!
//! ## The chain (pixel → authored bytes)
//!
//! A gesture's authored value is minted by the edit machine's drag
//! math, which consumes the PICK RAY the viewport casts:
//!
//! 1. **The pick ray** (`viewport::pointer_ray_for`): the camera's
//!    aim `(yaw, pitch)` from `viewport::editor_aim` (the
//!    bit-portable `engine_core::atan2`/`hypot` pair — INPUTDET),
//!    the basis through `math::camera_rotation` (bit-portable,
//!    engine-core's `sin_cos`), and the half-FOV factor through
//!    `viewport::editor_half_fov` (the bit-portable
//!    `engine_core::tan` quotient — INPUTDET) — then fixed-order
//!    f32 from the pixel's NDC.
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
//!   bit-portable route by the DEAUTH landing (the seam witness and
//!   the machine-level witness below pin it).
//! - **`waypoint_orientation`'s `atan2` + `hypot` and the half-FOV
//!   `tan`** — SWAPPED to the EDITOR aim seam
//!   (`viewport::editor_aim` + `viewport::editor_half_fov`) by the
//!   INPUTDET landing, TOGETHER with the projection
//!   (`viewport::editor_perspective`, the portable twin of
//!   `math::perspective`): the projection/pick identity the DEAUTH
//!   trace held open as one owner-level semantic decision — the
//!   owner's item-5 directive took it, and the whole editor path
//!   (aim, projection, picking, pan, orbit, framing, fractional
//!   zoom) now rides matching portable arithmetic. The scripted
//!   route's own camera keeps the host `waypoint_orientation` and
//!   host `perspective` (the game-camera class the directive
//!   leaves untouched — `corner_demo`'s record there).
//! - **The zoom ratio's `powf`** — SWAPPED to engine-core's FDLIBM
//!   `powf` (the fractional-notch class; the zoom witness below).
//! - **The drag arithmetic, `wrap_angle`, `snap_to_step`, the
//!   numeric-field parse, the save encoder** — pure fixed-order
//!   f32 / libm-free (no disposition needed; already pinned by
//!   their own batteries).
//! - **The encounter runtime's look-at** — OUTSIDE this trace, and
//!   now INVESTIGATED (the charter's separate item): see the
//!   INPUTDET entry in DECISIONS and `encounter_frame`'s boundary
//!   record — the camera look-at values never reach authoritative
//!   state or fingerprints (presentation-only), while the
//!   benchmark's scripted-intent mirror DOES feed `MoveIntent`
//!   into simulation state through the same host calls — the
//!   runtime determinism program's recorded question, no runtime
//!   change proposed by this landing.
//!
//! ## THE CROSS-PLATFORM BYTE-COMPARISON PROTOCOL (the brief's
//! comparison battery)
//!
//! The compared artifacts, in widening order: (1) the authored
//! TRIPLES' f32 bit images the fixed gesture script mints (the
//! encoder below them is platform-uniform by its own pins, so
//! triple bit-identity IS saved-byte identity); (2) the ENCODED
//! DOCUMENTS across save, reopen and undo (the undo leg: the fully
//! undone document re-encodes as the born document byte-for-byte,
//! the redone walk returns to the authored encoding); (3) CASE
//! 33's own document — the camera-33 unsnapped free drag's 115
//! saved bytes, pinned to the Windows native rig's measured
//! literal (the one-byte offset-103 difference the handoff review
//! demonstrated — closed by construction on the portable route);
//! (4) the literal camera and pointer bit patterns (the navigation
//! pose literals, the case-33 offset pin); (5) the snap families'
//! half-step tie neighborhoods (both f32 neighbors of every tie,
//! pinned per family); (6) the inverted-snap unsnapped route; and
//! (7) the orbit-sweep ray census (4,000 swept navigated rays
//! against the portable construction — zero by construction).
//!
//! The script — identical on every platform: the born fixture
//! camera (`NavCamera::default()`, bit-identical to the fixed
//! layout camera), the extent `(780, 460)`, one selection press,
//! one ring drag, one scale-shaft drag, one translate-shaft drag
//! (in that order — the ring and scale pixels aim at the born
//! pivot, so the translate drag that moves it comes last) with the
//! snap config `translation 0.5 / rotation 15° / scale 0.25`, and
//! the releases; CASE 33's own leg drives the reviewer's exact
//! camera (orbit (33, 0), press (390, 230), release (415, 251),
//! unsnapped). Run on each platform:
//!
//! ```text
//! cargo test -p engine-slice --lib input_math -- --nocapture
//! cargo test -p engine-core --lib atan2_full_axis --release -- --ignored --nocapture
//! ```
//!
//! and compare the printed `PROTOCOL LEG:` lines (the authored bit
//! images, the document lengths and case-33 bytes, the reload
//! identity, the census lines) and the exhaustive-sweep summary —
//! the byte literals inside the witnesses make every comparison
//! LOCAL (a platform that diverges fails its own run; the printed
//! legs are the cross-platform record). LEGS: **Linux — RUN** (the
//! values are retained with this lane's evidence: the fixture
//! authored bits `translation [3f000000, 00000000, 00000000] ·
//! rotation [00000000, bf490fdb, 00000000] · scale [3fc00000,
//! 3f800000, 3f800000]` — the DEAUTH-recorded legs, UNMOVED by
//! this landing: the born pose is benign on every measured libm,
//! so the Windows/Linux fixture is preserved — and the case-33
//! document equal to the Windows-measured `windows-aim.bin`
//! bytes). **Windows, Ubuntu, macOS — RUN** (CI run `50241799210`,
//! the heavy-shard g1 legs at `21814363`: every input_math
//! witness GREEN on all three native hosts — Windows, Ubuntu and
//! macOS ARM64 — so the local-literal comparisons the witnesses
//! carry HELD cross-host, the case-33 regression CLOSED at the
//! document level on the native record; the run's excerpts are
//! retained with the E8 evidence). **The atan2 exhaustive-sweep
//! command** — the protocol's second command — is a SEPARATE
//! lease with its own leg state: Linux RUN (the retained release
//! logs), Windows RUN and RECORDED (the owner's rig: 21,390,950,400
//! comparisons, worst 1 ulp vs the narrowed reference, host f32
//! seam divergent 467,286), **macOS the outstanding leg** (the mac
//! CI leg the E8 lane specced for the orchestrator — collected
//! separately from the GPU session; until it runs, the macOS
//! exhaustive claim is exactly as wide as nothing). The
//! in-platform assertions (repeatability, the reload round trip,
//! the basis identity, the undo walk) hold on every platform.
//!
//! ## CASE 33's native reproduction (CLOSED by the native CI record)
//!
//! The defect the handoff review demonstrated by controlled
//! substitution (host aim values into the Windows pointer path →
//! the saved document's offset-103 byte `0x64`→`0x60`) is
//! reproduced HERE natively at the base: on this Linux pod the
//! base's host-aim route produced the `glibc-aim` document
//! byte-for-byte (the retained evidence pair), and the portable
//! route produces the Windows-measured bytes — so running this
//! witness at the base and at the fix on ANY two platforms
//! reproduces the difference and its closure without any
//! substitution seam. The NATIVE Windows, Ubuntu and macOS
//! executions of the fix-head witness RAN green (CI run
//! `50241799210` at `21814363`, all three hosts): the 115-byte
//! literal — the offset-103 byte `0x64` — held on every native
//! host, closing that specific regression WITH SCOPE (the exact
//! case-33 document class; the macOS exhaustive sweep below is a
//! different, still-open leg). The E8 witness extends the same
//! shared-literal shape to the complete 216-byte navigated
//! constrained document (invert + fractional zoom).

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

    /// THE AIM/HALF-FOV SEAM CENSUS (holds at the base's fixture
    /// camera and after the swap — the disposition record, now the
    /// CLOSED state's own measurement): the pick ray's aim is the
    /// bit-portable `editor_aim` seam and its half-FOV the
    /// `editor_half_fov` value, while this witness counts, over a
    /// pixel sweep, how many rays the production route and the
    /// bit-portable counterfactual DISAGREE about on this platform
    /// — ZERO by construction since the INPUTDET swap (the base's
    /// fixture camera was already benign on this libm; the
    /// population-real class lived at navigated poses, where the
    /// orbit-sweep census measured 816 of 4,000 at the base). The
    /// count is platform evidence, never an assertion: it may
    /// legitimately differ between libms at the BASE; at the fix
    /// every platform must print zero.
    #[test]
    fn pointer_ray_basis_is_portable_and_the_residual_census_is_printed() {
        let camera = NavCamera::default();
        let (eye, target) = (camera.eye(), camera.target());
        let offset = std::array::from_fn(|axis| target[axis] - eye[axis]);
        let (yaw, pitch) = viewport::editor_aim(offset);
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

        // The census: the production route's ray vs the bit-portable
        // counterfactual (the same construction through the public
        // engine-core routes — the ORACLE the seam witnesses ride).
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
            "PROTOCOL LEG: pointer-ray residual census — the production route and \
             the bit-portable counterfactual disagree on {disagreements} of {total} \
             swept pixels on THIS platform (zero by construction since the INPUTDET \
             swap; ran green on all three native hosts in CI run 50241799210)"
        );
    }

    /// The bit-portable counterfactual for the census and seam
    /// witnesses: the pick ray rebuilt with every host call replaced
    /// by a bit-portable route (the in-tree `atan2`, an exact-widened
    /// f64 `sqrt` for the hypot, a `sin/cos` quotient for the
    /// half-FOV tan). TEST-ONLY — it is the ORACLE the seam
    /// witnesses ride: since the INPUTDET swap the production ray IS
    /// this construction (through `viewport::editor_aim` and
    /// `viewport::editor_half_fov`), so the twin re-derives the same
    /// bits through the public engine-core routes and the witnesses
    /// pin the identity (the shared-construction oracle precedent).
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
    /// each platform contributes to the comparison; the witness ran
    /// green on all three native hosts (CI run 50241799210 — the
    /// repeatability, reload and no-op assertions held on every
    /// one, and the E8 literal witness below now pins the complete
    /// encoded document as the shared cross-host artifact).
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
             witness ran green on all three native hosts in CI run 50241799210 — the \
             E8 literal witness carries the complete document as the shared artifact)",
            first.0.map(f32::to_bits),
            first.1.map(f32::to_bits),
            first.2.map(f32::to_bits),
        );
    }

    /// INPUTDET: THE EDITOR AIM SEAM (RED at the base). The pick
    /// ray's aim and half-FOV are the bit-portable route — the
    /// `atan2`/`hypot` aim pair and the `sin`/`cos`-quotient tan
    /// the DEAUTH trace left OPEN (the projection/pick identity
    /// decision this landing takes). The camera is CASE 33's own
    /// (orbit (33, 0) from the born pose — the handoff review's
    /// measured `3f3ff586`-vs-`3f3ff587` aim divergence), and the
    /// witness pins the ray through the twin's construction: the
    /// press and release pixels of the case-33 free drag must cast
    /// exactly the portable route's direction bits.
    #[test]
    fn pointer_ray_rides_the_portable_aim_and_half_fov() {
        let mut camera = NavCamera::default();
        camera.orbit(33.0, 0.0);
        for pixel in [[390.0f32, 230.0], [415.0, 251.0]] {
            let (_, host) = viewport::pointer_ray_for(&camera, pixel, EXTENT);
            let portable = portable_pointer_ray(&camera, pixel);
            assert_eq!(
                host, portable,
                "the pick ray must ride the bit-portable aim and half-FOV (pixel \
                 {pixel:?}, the case-33 camera)"
            );
        }
    }

    /// INPUTDET: THE ORBIT-SWEEP CENSUS (RED at the base) — the
    /// population shape behind the seam witness: over the
    /// reviewer's 1,600 horizontal orbits and a vertical-mixed
    /// sweep, the production ray and the portable route must agree
    /// on EVERY pixel (at the base this libm's host `atan2`
    /// disagrees on 500 of 3,200 horizontal and 316 of 800
    /// vertical-mixed rays — the class the handoff's Windows-vs-
    /// glibc camera comparison measured end-to-end at 632 of 3,200
    /// free drags).
    #[test]
    fn the_orbit_sweep_rays_ride_the_portable_route() {
        let mut disagree = 0u32;
        for i in 0..1600u32 {
            let mut camera = NavCamera::default();
            camera.orbit(i as f32, 0.0);
            for pixel in [[390.0f32, 230.0], [415.0, 251.0]] {
                let (_, host) = viewport::pointer_ray_for(&camera, pixel, EXTENT);
                if host != portable_pointer_ray(&camera, pixel) {
                    disagree += 1;
                }
            }
        }
        for i in 0..400u32 {
            let mut camera = NavCamera::default();
            camera.orbit((i % 40) as f32, (i / 40) as f32 * 7.0 - 35.0);
            for pixel in [[390.0f32, 230.0], [415.0, 251.0]] {
                let (_, host) = viewport::pointer_ray_for(&camera, pixel, EXTENT);
                if host != portable_pointer_ray(&camera, pixel) {
                    disagree += 1;
                }
            }
        }
        println!(
            "PROTOCOL LEG: orbit-sweep ray census — {disagree} disagreements against \
             the bit-portable route over 4,000 swept rays (must be zero; the base \
             libm measured 816)"
        );
        assert_eq!(
            disagree, 0,
            "every navigated pose's pick ray must be the portable route's bits"
        );
    }

    /// CASE 33's camera — the handoff review's own fixture: orbit
    /// (33, 0) from the born pose at the 780×460 extent, the free
    /// drag's press (390, 230) and release (415, 251). The offset
    /// bits are the reviewer's pinned pair (the born-pose orbit is
    /// benign on every measured libm — the aim divergence lives in
    /// the RAY's recomputation at the moved pose, which is why the
    /// free drag is the sensitive class).
    fn case_33_camera() -> NavCamera {
        let mut camera = NavCamera::default();
        camera.orbit(33.0, 0.0);
        let offset: [f32; 3] =
            std::array::from_fn(|axis| camera.target()[axis] - camera.eye()[axis]);
        assert_eq!(
            offset.map(f32::to_bits),
            [0xC0BB_9B03, 0xC05F_FFFF, 0xC0C9_71F9],
            "the case-33 camera is the reviewer's pinned pose"
        );
        camera
    }

    /// Drives the case-33 unsnapped free drag through the REAL
    /// machine (the reviewer's save_pair shape: real events, the
    /// machine's own press anchor and candidate math) and returns
    /// the authored translation.
    fn case_33_free_drag(invert: bool) -> [f32; 3] {
        let camera = case_33_camera();
        let mut machine = EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        machine.set_view_camera(camera, false);
        machine.set_snap(SnapConfig {
            translation: 0.5,
            rotation_degrees: 15.0,
            scale: 0.25,
            invert,
        });
        let press_pixel = [390.0f32, 230.0];
        let release_pixel = [415.0f32, 251.0];
        machine.frame(&press(press_pixel), EXTENT, EXTENT, &crate_scene());
        machine.frame(&motion(release_pixel), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(release_pixel), EXTENT, EXTENT, &crate_scene());
        machine.translation()
    }

    /// The portable route's case-33 free-drag answer, through the
    /// same tested seams the machine rides (the shared-geometry
    /// oracle: the twin ray, the real `ground_point`, the machine's
    /// own candidate arithmetic) — the bits the Windows native rig
    /// measured (`3f8c4f64`) and this route now reproduces on
    /// every platform.
    fn case_33_portable_translation() -> [f32; 3] {
        let camera = case_33_camera();
        let ground = |pixel: [f32; 2]| {
            let direction = portable_pointer_ray(&camera, pixel);
            viewport::ground_point(camera.eye(), direction)
                .expect("the case-33 rays meet the ground ahead")
        };
        let anchor = ground([390.0, 230.0]);
        let point = ground([415.0, 251.0]);
        [point[0] - anchor[0], 0.0, point[2] - anchor[2]]
    }

    /// INPUTDET: THE CASE-33 FREE DRAG (RED at the base). The
    /// unsnapped free drag — the drag class that applies ground-
    /// point differences directly, with no snap grid to absorb a
    /// libm ulp — authors the bit-portable route's translation:
    /// `[3f8c4f64, 00000000, 3eecc690]`, the Windows-measured bits
    /// (the handoff review's controlled substitution showed the
    /// host-aim class moving exactly this triple's X to `3f8c4f60`
    /// under glibc aim values; the base's host route on this libm
    /// authors that same divergent bit).
    #[test]
    fn the_camera33_unsnapped_free_drag_authors_the_portable_bits() {
        let authored = case_33_free_drag(false);
        let portable = case_33_portable_translation();
        assert_eq!(
            authored.map(f32::to_bits),
            portable.map(f32::to_bits),
            "the case-33 free drag must author the bit-portable route's translation"
        );
        assert_eq!(
            authored.map(f32::to_bits),
            [0x3F8C_4F64, 0x0000_0000, 0x3EEC_C690],
            "the case-33 authored translation is the Windows-measured literal"
        );
    }

    /// INPUTDET: THE INVERTED SNAP (RED at the base through the
    /// same aim class). The momentary invert flag zeroes every step
    /// — the unsnapped route under the snap config's own law — so
    /// the inverted free drag authors the SAME bits the unsnapped
    /// drag does (never a second arithmetic).
    #[test]
    fn the_inverted_snap_free_drag_matches_the_unsnapped_route() {
        assert_eq!(
            case_33_free_drag(true).map(f32::to_bits),
            case_33_free_drag(false).map(f32::to_bits),
            "invert is the unsnapped route: the same authored bits"
        );
        assert_eq!(
            case_33_free_drag(true).map(f32::to_bits),
            [0x3F8C_4F64, 0x0000_0000, 0x3EEC_C690],
        );
    }

    /// The case-33 encoded scene document the Windows native rig
    /// measured (the handoff review's retained `windows-aim.bin`,
    /// 115 bytes: the v2 document header, the born crate object,
    /// and the authored translation). This is the byte-level
    /// artifact CASE 33 named — the one-byte difference at offset
    /// 103 (`0x64` here, `0x60` under the glibc host-aim route at
    /// the base) — pinned as the literal every platform must
    /// produce once the pick path is portable.
    const CASE_33_WINDOWS_DOCUMENT: [u8; 115] = [
        0x17, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x70, 0x6F, 0x73, 0x74, 0x72, 0x75, 0x73,
        0x74, 0x2F, 0x65, 0x64, 0x69, 0x74, 0x6F, 0x72, 0x2D, 0x73, 0x63, 0x65, 0x6E, 0x65, 0x2F,
        0x32, 0x02, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x17, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x70,
        0x6F, 0x73, 0x74, 0x72, 0x75, 0x73, 0x74, 0x2F, 0x65, 0x64, 0x69, 0x74, 0x6F, 0x72, 0x2D,
        0x73, 0x63, 0x65, 0x6E, 0x65, 0x2F, 0x31, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x05, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x43, 0x72, 0x61, 0x74, 0x65, 0x64, 0x4F,
        0x8C, 0x3F, 0x00, 0x00, 0x00, 0x00, 0x90, 0xC6, 0xEC, 0x3E,
    ];

    /// INPUTDET: THE CASE-33 DOCUMENT (RED at the base). The full
    /// reviewer's path — the real events, the machine's authored
    /// triple, the service's value op, the close/reopen, the
    /// encoded document — must land on the Windows-measured 115
    /// bytes (CASE 33's own reproduction harness: at the base this
    /// platform's host-aim route produces the `glibc-aim` document,
    /// the one-byte difference at offset 103; on the portable route
    /// every platform produces THESE bytes). The native legs RAN:
    /// CI run `50241799210` executed this witness green on Windows,
    /// Ubuntu and macOS ARM64 (all at `21814363`) — the 115-byte
    /// literal held on every native host, the regression CLOSED
    /// with exactly this scope.
    #[test]
    #[cfg(feature = "sqlite")]
    fn the_camera33_document_is_the_portable_encoding() {
        let authored = case_33_free_drag(false);
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-inputdet-case33-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut service = crate::app::ProjectService::create(&root).unwrap();
        service.move_object(1, authored).unwrap();
        service.close().unwrap();
        let reopened = crate::app::ProjectService::open(&root).unwrap();
        assert_eq!(
            reopened.object().translation.map(f32::to_bits),
            authored.map(f32::to_bits),
            "the reload must restore the case-33 authored bits"
        );
        let document = reopened.document().encode();
        reopened.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(
            document.len(),
            CASE_33_WINDOWS_DOCUMENT.len(),
            "the case-33 document is the 115-byte scene payload"
        );
        assert_eq!(
            document, CASE_33_WINDOWS_DOCUMENT,
            "the case-33 document is the Windows-measured encoding (CASE 33 closed: \
             the offset-103 byte is 0x64 on every platform)"
        );
        println!(
            "PROTOCOL LEG: case-33 document — {} bytes, offset-103 byte {:#04x}, X \
             bits {:08x} (the Windows-measured literal; held on every native host — \
             CI run 50241799210, Windows/Ubuntu/macOS green)",
            document.len(),
            document[103],
            u32::from_le_bytes([document[103], document[104], document[105], document[106]]),
        );
    }

    /// INPUTDET: THE ENCODED-DOCUMENT PROTOCOL LEG (the brief's
    /// save/reopen/undo comparison). The fixed gesture script's
    /// authored triples go through the service's value ops, save,
    /// and reopen (the DEAUTH protocol's own round trip); then the
    /// journal UNDO restores the born values one op at a time and
    /// the re-saved document is byte-identical to the BORN
    /// encoding, and the REDO walk returns to the authored
    /// encoding byte-identically — the encoded-document comparison
    /// the cross-platform protocol carries (each platform prints
    /// its leg line; the byte literals make the comparison local).
    #[test]
    #[cfg(feature = "sqlite")]
    fn encoded_documents_across_save_reopen_undo() {
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-inputdet-docs-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut service = crate::app::ProjectService::create(&root).unwrap();
        let born = service.document().encode();
        // The protocol script's authored triples (the DEAUTH
        // witness's own drive, restated: the snap grid's products).
        service.move_object(1, [0.5, 0.0, 0.0]).unwrap();
        service
            .set_object_rotation(1, [0.0, -std::f32::consts::FRAC_PI_4, 0.0])
            .unwrap();
        service.set_object_scale(1, [1.5, 1.0, 1.0]).unwrap();
        let authored = service.document().encode();
        assert_ne!(born, authored, "the value ops changed the encoded document");
        service.close().unwrap();
        let mut reopened = crate::app::ProjectService::open(&root).unwrap();
        assert_eq!(
            reopened.document().encode(),
            authored,
            "the reopen restores the authored encoding byte-for-byte"
        );
        // UNDO the three ops (the journal's own order: the newest
        // first — scale, then rotation, then translation).
        for _ in 0..3 {
            let outcome = reopened.undo().unwrap();
            assert!(outcome.applied, "each op has an undo step");
        }
        assert_eq!(
            reopened.document().encode(),
            born,
            "the fully undone document re-encodes as the born document"
        );
        // REDO the walk: the authored encoding returns.
        for _ in 0..3 {
            let outcome = reopened.redo().unwrap();
            assert!(outcome.applied, "each undo step has a redo");
        }
        assert_eq!(
            reopened.document().encode(),
            authored,
            "the redone document re-encodes as the authored document"
        );
        reopened.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
        println!(
            "PROTOCOL LEG: encoded documents — born {} bytes, authored {} bytes; \
             save/reopen/undo/redo all byte-identical on this platform (the witness \
             ran green on all three native hosts in CI run 50241799210; the E8 \
             literal witness pins the complete 216-byte authored document as the \
             shared cross-host artifact)",
            born.len(),
            authored.len(),
        );
    }

    /// E8: THE NAVIGATED CAMERA — case 33's own orbit plus ONE
    /// FRACTIONAL wheel notch. Every seam the trace swapped rides in
    /// this pose at once (the aim, the half-FOV, the orbit distance
    /// root, the wheel's `powf` ratio), and the zoomed distance
    /// re-scales every ray the gestures cast — the sensitive class
    /// the born-camera protocol never reaches.
    fn navigated_zoomed_camera() -> NavCamera {
        let mut camera = NavCamera::default();
        camera.orbit(33.0, 0.0);
        camera.zoom(0.5);
        camera
    }

    /// `pixel_of`'s own arithmetic over a NAVIGATED camera — the
    /// per-camera projection seam (`viewport::view_projection_for`,
    /// the tested derivation the renderer itself rides; the pick and
    /// the projection share the conversion), never a second
    /// derivation.
    fn pixel_of_camera(camera: &NavCamera, point: [f32; 3]) -> [f32; 2] {
        let aspect = EXTENT.0 as f32 / EXTENT.1 as f32;
        let view_proj = viewport::view_projection_for(camera, aspect);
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

    /// E8: THE NAVIGATED CONSTRAINED SCRIPT — the brief item-9
    /// gesture. The camera is navigated (case 33's orbit + the
    /// fractional notch); the gesture set is the CONSTRAINED family
    /// (the Y-ring rotation, the scale X-shaft, the translate
    /// X-shaft — the protocol's own order, the translate last
    /// because it moves the pivot every later gesture would aim
    /// at); and the snap config carries INVERT (the unsnapped
    /// route: every authored byte is the raw drag arithmetic with
    /// no grid to absorb a libm ulp). The press pixels aim the
    /// SAME world points the born-camera protocol aims, projected
    /// through the navigated camera.
    fn navigated_constrained_script() -> ([f32; 3], [f32; 3], [f32; 3]) {
        let camera = navigated_zoomed_camera();
        let mut machine = EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        machine.set_view_camera(camera, false);
        machine.set_snap(SnapConfig {
            translation: 0.5,
            rotation_degrees: 15.0,
            scale: 0.25,
            invert: true,
        });
        let center = pixel_of_camera(&camera, [0.0, 0.5, 0.0]);
        machine.frame(&press(center), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(center), EXTENT, EXTENT, &crate_scene());
        // The rotate Y-ring drag.
        machine.set_gizmo_mode(gizmo::GizmoMode::Rotate);
        let ring_press = pixel_of_camera(&camera, [0.8828, 0.5, 1.1504]);
        let ring_target = pixel_of_camera(&camera, [1.4377, 0.5, 0.1894]);
        machine.frame(&press(ring_press), EXTENT, EXTENT, &crate_scene());
        machine.frame(&motion(ring_target), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(ring_target), EXTENT, EXTENT, &crate_scene());
        // The scale X-shaft drag (the world-frame gizmo's handles
        // stay on the world axes through the rotation).
        machine.set_gizmo_mode(gizmo::GizmoMode::Scale);
        let scale_shaft = pixel_of_camera(&camera, [1.2, 0.5, 0.0]);
        let scale_target = pixel_of_camera(&camera, [1.9, 0.5, 0.0]);
        machine.frame(&press(scale_shaft), EXTENT, EXTENT, &crate_scene());
        machine.frame(&motion(scale_target), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(scale_target), EXTENT, EXTENT, &crate_scene());
        // The translate X-shaft drag, LAST (it moves the pivot).
        machine.set_gizmo_mode(gizmo::GizmoMode::Translate);
        let shaft = pixel_of_camera(&camera, [1.2, 0.5, 0.0]);
        let shaft_target = pixel_of_camera(&camera, [1.7, 0.5, 0.0]);
        machine.frame(&press(shaft), EXTENT, EXTENT, &crate_scene());
        machine.frame(&motion(shaft_target), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(shaft_target), EXTENT, EXTENT, &crate_scene());
        (machine.translation(), machine.rotation(), machine.scale())
    }

    /// E8: the navigated constrained document's measured literal
    /// (this pod, Linux, the tree at the lane head): the complete
    /// 216-byte transform-bearing encoding the script mints — the
    /// shared cross-host artifact (the case-33 115-byte literal's
    /// own shape, extended to the longer document). The authored
    /// bits it carries: translation `3efffff4` (the raw unsnapped X
    /// delta), rotation `bf4907ef` (the raw ring angle), scale
    /// `3fcaaaab` (the raw shaft ratio) — the invert-zeroed route's
    /// own values, one ulp-class away from every snap grid product.
    const PINNED_NAVIGATED_DOCUMENT: [u8; 216] = [
        0x17, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x70, 0x6f, 0x73, 0x74, 0x72, 0x75, 0x73,
        0x74, 0x2f, 0x65, 0x64, 0x69, 0x74, 0x6f, 0x72, 0x2d, 0x73, 0x63, 0x65, 0x6e, 0x65, 0x2f,
        0x32, 0x02, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x17, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x70,
        0x6f, 0x73, 0x74, 0x72, 0x75, 0x73, 0x74, 0x2f, 0x65, 0x64, 0x69, 0x74, 0x6f, 0x72, 0x2d,
        0x73, 0x63, 0x65, 0x6e, 0x65, 0x2f, 0x31, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x05, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x43, 0x72, 0x61, 0x74, 0x65, 0xf4, 0xff,
        0xff, 0x3e, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x70, 0x6f, 0x73, 0x74, 0x72, 0x75, 0x73, 0x74, 0x2f, 0x65, 0x64, 0x69,
        0x74, 0x6f, 0x72, 0x2d, 0x73, 0x63, 0x65, 0x6e, 0x65, 0x2f, 0x72, 0x6f, 0x74, 0x61, 0x74,
        0x69, 0x6f, 0x6e, 0x2f, 0x31, 0x00, 0x00, 0x00, 0x00, 0xef, 0x07, 0x49, 0xbf, 0x00, 0x00,
        0x00, 0x00, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x70, 0x6f, 0x73, 0x74, 0x72,
        0x75, 0x73, 0x74, 0x2f, 0x65, 0x64, 0x69, 0x74, 0x6f, 0x72, 0x2d, 0x73, 0x63, 0x65, 0x6e,
        0x65, 0x2f, 0x73, 0x63, 0x61, 0x6c, 0x65, 0x2f, 0x31, 0xab, 0xaa, 0xca, 0x3f, 0x00, 0x00,
        0x80, 0x3f, 0x00, 0x00, 0x80, 0x3f,
    ];

    /// E8: THE LITERAL NAVIGATED CONSTRAINED DOCUMENT. The brief's
    /// item-9 ADD: the navigated constrained drag with inverted snap
    /// and fractional zoom, carried all the way to the COMPLETE
    /// 216-byte encoded document (the transform-bearing form — the
    /// longer document the encoded-documents leg only round-tripped
    /// locally before this witness). The 216 bytes are pinned as the
    /// literal EVERY native host must produce (the shared
    /// cross-host artifact the brief demands: the in-test literal
    /// makes the comparison local, so each host's own run is the
    /// comparison — the case-33 document's own shape, extended from
    /// the 115-byte to the 216-byte form). Measured on this pod
    /// (Linux); the CI matrix executes the witness on every native
    /// host, and the printed leg line (length + SHA-256 digest, the
    /// in-tree hand-rolled hash) is each host's record.
    #[test]
    #[cfg(feature = "sqlite")]
    fn the_navigated_constrained_document_is_the_pinned_216_byte_form() {
        let first = navigated_constrained_script();
        let second = navigated_constrained_script();
        assert_eq!(
            first.0.map(f32::to_bits),
            second.0.map(f32::to_bits),
            "the navigated script must repeat bit-identically (translation)"
        );
        assert_eq!(
            first.1.map(f32::to_bits),
            second.1.map(f32::to_bits),
            "the navigated script must repeat bit-identically (rotation)"
        );
        assert_eq!(
            first.2.map(f32::to_bits),
            second.2.map(f32::to_bits),
            "the navigated script must repeat bit-identically (scale)"
        );
        // The constrained gestures ENGAGED (a mis-aimed press that
        // fell to the free drag would leave the rotation and scale
        // at their born values and the document at the 115-byte
        // form — caught here before the literal is consulted).
        assert_ne!(
            first.1.map(f32::to_bits),
            [0.0f32; 3].map(f32::to_bits),
            "the ring drag must author a rotation"
        );
        assert_ne!(
            first.2.map(f32::to_bits),
            [1.0f32, 1.0, 1.0].map(f32::to_bits),
            "the scale shaft must author a scale"
        );
        assert_ne!(
            first.0.map(f32::to_bits),
            [0.0f32; 3].map(f32::to_bits),
            "the translate shaft must author a translation"
        );

        // The service leg: the authored triples through the value
        // ops, close, reopen — then the COMPLETE encoded document.
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-e8-navigated-{}-{}",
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
        service.close().unwrap();
        let mut reopened = crate::app::ProjectService::open(&root).unwrap();
        let object = reopened.object();
        assert_eq!(
            object.translation.map(f32::to_bits),
            first.0.map(f32::to_bits),
            "the reload must restore the navigated authored translation bits"
        );
        assert_eq!(
            object.rotation.map(f32::to_bits),
            first.1.map(f32::to_bits),
            "the reload must restore the navigated authored rotation bits"
        );
        assert_eq!(
            object.scale.map(f32::to_bits),
            first.2.map(f32::to_bits),
            "the reload must restore the navigated authored scale bits"
        );
        let document = reopened.document().encode();
        let decoded = reopened.document();
        assert_eq!(
            decoded.encode(),
            document,
            "re-encoding is the identity on bytes"
        );
        // The same-encoding no-op: the unchanged reopened document
        // re-saves as the honest no-op.
        let snapshot = reopened.document().clone();
        let outcome = reopened.save_document(&snapshot).unwrap();
        assert!(
            !outcome.changed,
            "the unchanged reopened document must re-save as the same-encoding no-op"
        );
        reopened.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(
            document.len(),
            216,
            "the navigated constrained document is the transform-bearing 216-byte form"
        );
        assert_eq!(
            document, PINNED_NAVIGATED_DOCUMENT,
            "the navigated constrained document is the pinned 216-byte encoding (the \
             shared cross-host literal: every native host must produce these bytes)"
        );
        println!(
            "PROTOCOL LEG: navigated constrained document (inverted snap + fractional \
             zoom) — {} bytes, sha256 {:02x?}, authored bits translation {:08x?} rotation \
             {:08x?} scale {:08x?}",
            document.len(),
            engine_core::sha256::digest(&document),
            first.0.map(f32::to_bits),
            first.1.map(f32::to_bits),
            first.2.map(f32::to_bits),
        );
    }

    /// INPUTDET: THE NAVIGATION POSE LITERALS (the brief's literal
    /// camera bit patterns). The born-pose navigation results are
    /// pinned bit-for-bit — orbit (33, 0) (the case-33 camera's
    /// own), pan (120, −40), frame ([2, 0, 2] × [4, 2, 4]) and one
    /// wheel notch — the camera bit patterns every platform must
    /// agree on once the aim, half-FOV, distance and ratio all ride
    /// the portable routes (at the base these held on this libm —
    /// the born pose is benign here; the DIVERGENT class lives at
    /// the navigated poses the sweep census covers).
    #[test]
    fn navigation_pose_bits_after_the_gestures() {
        let mut orbit_camera = NavCamera::default();
        orbit_camera.orbit(33.0, 0.0);
        assert_eq!(
            orbit_camera.eye().map(f32::to_bits),
            [0x40BB_9B03, 0x407F_FFFF, 0x40C9_71F9],
            "orbit (33, 0) eye bits"
        );
        assert_eq!(
            orbit_camera.target().map(f32::to_bits),
            [0x0000_0000, 0x3F00_0000, 0x0000_0000],
            "orbit holds the born target"
        );
        let mut pan_camera = NavCamera::default();
        pan_camera.pan(120.0, -40.0, EXTENT);
        assert_eq!(
            pan_camera.eye().map(f32::to_bits),
            [0x4054_E35A, 0x4053_5A26, 0x4108_B547],
            "pan (120, −40) eye bits"
        );
        let mut frame_camera = NavCamera::default();
        frame_camera.frame([2.0, 0.0, 2.0], [4.0, 2.0, 4.0]);
        assert_eq!(
            frame_camera.eye().map(f32::to_bits),
            [0x408E_2EBC, 0x4000_A7D3, 0x40A0_A7D3],
            "frame eye bits"
        );
        let mut zoom_camera = NavCamera::default();
        zoom_camera.zoom(1.0);
        assert_eq!(
            zoom_camera.eye().map(f32::to_bits),
            [0x4090_0000, 0x4069_9998, 0x40C9_9998],
            "one wheel notch's zoomed eye bits"
        );
    }

    /// INPUTDET: THE ZOOM RATIO SEAM — the wheel's multiplicative
    /// step rides the bit-portable `powf` (the fractional-notch
    /// class: trackpads send fractional wheel values, and the
    /// handoff's Windows-vs-glibc libm comparison measured the
    /// host `powf` among the differing calls). The witness drives
    /// a FRACTIONAL notch through the real camera and pins the
    /// portable route's eye bits (the twin: the same aim, the same
    /// widened distance, the `engine_core::powf` ratio, the same
    /// `place` arithmetic the camera runs).
    #[test]
    fn zoom_rides_the_portable_ratio() {
        let notches = 0.5f32;
        let mut camera = NavCamera::default();
        camera.zoom(notches);
        // The twin: born aim (portable — the born pose agrees with
        // every measured libm), the widened distance, the portable
        // ratio, the clamp, and place's own arithmetic.
        let eye = viewport::EDITOR_EYE;
        let target = viewport::EDITOR_TARGET;
        let offset: [f32; 3] = std::array::from_fn(|axis| target[axis] - eye[axis]);
        let [x, y, z] = offset;
        let yaw = engine_core::atan2(-x, -z);
        let horizontal = (((x as f64) * (x as f64) + (z as f64) * (z as f64)).sqrt()) as f32;
        let pitch = engine_core::atan2(y, horizontal);
        let distance = ((offset[0] as f64 * offset[0] as f64
            + offset[1] as f64 * offset[1] as f64
            + offset[2] as f64 * offset[2] as f64)
            .sqrt()) as f32;
        let ratio = engine_core::powf(0.9, notches);
        // The camera's own distance budget (nav's private clamp
        // constants, restated: 0.5 m near, 48 m far).
        let stepped = (distance * ratio).clamp(0.5, 48.0);
        let forward = crate::math::camera_forward(yaw, pitch, 0.0);
        let expected = std::array::from_fn(|axis| target[axis] - forward[axis] * stepped);
        assert_eq!(
            camera.eye().map(f32::to_bits),
            expected.map(f32::to_bits),
            "the fractional-notch zoom must ride the portable ratio"
        );
    }

    /// INPUTDET: THE HALF-STEP TIE NEIGHBORS (the brief's both
    /// neighbors of half-step ties). The snap's round is
    /// round-half-away on the step quotient, and the quotient's
    /// f32 addition of the 0.5 bias rounds half-even — so the
    /// exact tie AND BOTH of its f32 neighbors land on the SAME
    /// rung (the handoff review measured the predecessor of 0.25
    /// snapping to 0.5 for step 0.5, the same result as the exact
    /// tie; this pins the law for all three snap families — the
    /// tie never flips its rung, and neither neighbor does).
    #[test]
    fn snap_half_step_ties_and_both_neighbors() {
        // Translation step 0.5: the tie 0.25 (0x3e800000) and both
        // neighbors (the review's own triple).
        for bits in [0x3E7F_FFFFu32, 0x3E80_0000, 0x3E80_0001] {
            let value = f32::from_bits(bits);
            assert_eq!(
                gizmo::snap_to_step(value, 0.5),
                0.5,
                "step 0.5: the tie neighborhood {bits:08x} snaps onto the rung"
            );
        }
        // The scale family (step 0.25: the tie 0.125).
        let tie = 0.125f32;
        for value in [
            f32::from_bits(tie.to_bits() - 1),
            tie,
            f32::from_bits(tie.to_bits() + 1),
        ] {
            assert_eq!(
                gizmo::snap_to_step(value, 0.25),
                0.25,
                "step 0.25: the tie neighborhood snaps onto the rung"
            );
        }
        // The rotation family (15° in radians: the tie at half a
        // step, both neighbors, through the REAL pipeline order the
        // ring drag rides — wrap first, then the snap). The
        // non-power-of-two step shifts the quotient's rounding: the
        // predecessor's biased quotient rounds BELOW one (the
        // zero rung), while the exact tie and the successor take
        // the half-step rung — each neighborhood value pinned as
        // the literal (the measured law per family: the
        // power-of-two-friendly translation/scale steps keep the
        // whole neighborhood on the tie's rung; the rotation step's
        // predecessor falls to the lower rung).
        let step = 15.0f32.to_radians();
        let tie = 0.5 * step;
        let snapped = |value: f32| gizmo::snap_to_step(gizmo::wrap_angle(value), step);
        assert_eq!(snapped(f32::from_bits(tie.to_bits() - 1)), 0.0);
        assert_eq!(snapped(tie), step);
        assert_eq!(snapped(f32::from_bits(tie.to_bits() + 1)), step);
    }
}
