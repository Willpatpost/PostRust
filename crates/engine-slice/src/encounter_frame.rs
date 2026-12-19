//! The shared live, capture and benchmark presentation path for the courtyard.
use engine_core::{
    AttackProfile, AttackRequest, CameraMode, CameraPose, Combatant, WeaponId, look_direction,
};
use engine_renderer::{FrameResult, Renderer, RendererError, SceneLayer, scene::SceneVertex};
use engine_shell::Cue;
use std::time::Duration;

use crate::combat_adoption::FireRoster;
use crate::encounter_demo::{
    EncounterDemo, EncounterOutcome, EncounterPhase, PLAYER_ID, StaticArchitecture, append_box,
    box_corners, encounter_targets, visit_encounter_dynamic_boxes,
};
use crate::encounter_events::{PresentationEvent, RayImpact};
use crate::encounter_hud::CombatHud;
use crate::encounter_visuals::EncounterVisuals;
use crate::math;
use crate::player_demo::DEMO_TICK_HZ;

#[derive(Default)]
pub struct EncounterFrame {
    pub visuals: EncounterVisuals,
    hud: CombatHud,
    world: Vec<SceneVertex>,
    foreground: Vec<SceneVertex>,
    projection: math::Mat4,
    world_matrix: math::Mat4,
    base_only: bool,
    loss_age: Option<Duration>,
    round: u32,
    sight: Option<(SightKey, [f32; 3])>,
    targets: Vec<Combatant>,
    /// SLICE-09: the center-ray tripwire — the count of Fired
    /// volleys whose fan carried NO ray exactly equal to the aim
    /// triple (the contract at the selection site in
    /// [`Self::observe`]). Presentation-only diagnostic: never
    /// fingerprinted, never rendered.
    missed_center_ray: u32,
    /// E8: the RETAINED static architecture — the courtyard boxes,
    /// rotated cover pieces, and floor markings expanded once per
    /// builder (first use) instead of on every presented frame. Since
    /// §3.1 the architecture rides the RESIDENT upload-once route
    /// ([`Self::draw`] attaches it through the scene contract's
    /// unlit kind); the per-frame batch is dynamic-only.
    statics: StaticArchitecture,
    /// §3.1: the count of `attach_region_statics` calls this builder
    /// performed — the upload-once route's observable (1 for a
    /// renderer's whole lifetime, swapchain recreations and pipeline
    /// replacements included; a second renderer attaches its own
    /// range and grows this again). The device-side witness the
    /// framebuffer battery reads.
    statics_uploads: u64,
}

#[derive(PartialEq)]
struct SightKey {
    tick: u64,
    round: u32,
    weapon: WeaponId,
    origin: [f32; 3],
    aim: [f32; 3],
}

impl EncounterFrame {
    pub(crate) fn set_hud_scale(&mut self, scale: f32) {
        self.hud.set_scale_multiplier(scale);
    }

    pub(crate) fn set_reset_label(&mut self, label: impl Into<String>) {
        self.hud.set_reset_label(label.into());
    }

    /// Consume each ordered fact once for all three consumers. Aging proceeds
    /// even on zero-tick, minimized, and terminal frames.
    pub fn observe(&mut self, demo: &mut EncounterDemo, dt: Duration, mut play: impl FnMut(Cue)) {
        if self.round != demo.encounter.rounds {
            self.visuals.clear();
            self.hud.advance(Duration::MAX);
            self.sight = None;
            self.round = demo.encounter.rounds;
        }
        self.visuals.advance(dt);
        self.hud.advance(dt);
        self.loss_age = match (demo.encounter.phase, self.loss_age) {
            (EncounterPhase::Lost { .. }, Some(age)) => Some(age.saturating_add(dt)),
            (EncounterPhase::Lost { .. }, None) => Some(Duration::ZERO),
            _ => None,
        };
        let now = demo.tick_index();
        let round = demo.encounter.rounds;
        demo.encounter.presentation.drain(now, |tick, event| {
            let age = Duration::from_secs_f64(
                (now.saturating_sub(tick)) as f64 / f64::from(DEMO_TICK_HZ),
            );
            if matches!(event, PresentationEvent::RoundStarted) {
                self.sight = None;
            }
            if let PresentationEvent::Fired(v) = event {
                // SLICE-09 — THE CENTER-RAY CONTRACT (exact-float `==`):
                // the sight line rides the volley's ray whose direction
                // IS the aim triple, bit-identically. This is pinned by
                // engine-core's fan construction (`try_fire`,
                // engine-core/src/weapons.rs): the precision weapon's
                // single shot is `vec![aim]` VERBATIM, and the spread
                // fan's odd-ray center (offset `0.0` — both this demo's
                // configs use 5 rays) and its vertical-collapse
                // `vec![aim; rays]` copies are exact `aim` triples with
                // no arithmetic between; the demo passes the SAME
                // `look_direction` triple as `FireContext::aim` and
                // `Volley::aim` (encounter_demo's fire step). A fan
                // layout with no exact-aim ray (an even-ray spread)
                // would silently miss — counted below, never silent.
                match v.rays.iter().find(|ray| ray.direction == v.aim) {
                    Some(center) => {
                        self.sight = Some((
                            SightKey {
                                tick,
                                round,
                                weapon: v.weapon,
                                origin: v.origin,
                                aim: v.aim,
                            },
                            center.endpoint,
                        ));
                    }
                    None => self.missed_center_ray += 1,
                }
            }
            self.visuals.observe(event, age);
            self.hud.observe(event, age);
            cues_for(event, &mut play);
        });
    }

    fn camera(&mut self, demo: &EncounterDemo) -> CameraPose {
        // E9: the VIEW interpolates — the presented camera derives from
        // the driver's (previous, current, fraction) read, so the
        // chase camera moves smoothly between authoritative ticks at
        // any display rate. The authoritative state stays the ray and
        // mode source (see the sight block below).
        let state = demo.driver.state();
        let config = demo.driver.config();
        let presented = demo.driver.presentation_state();
        let mut pose = engine_core::camera_pose(&presented, config);
        if demo.driver.state().camera_mode == CameraMode::ThirdPerson {
            // The lifted chase camera has parallax, especially near cover. Point
            // it at the eye ray's actual contact so the center reticle stays true.
            // A trigger already supplies this contact. Pre-fire sighting uses the
            // same pure geometry query once per changed aim/weapon/logical tick.
            // View from the firing shoulder. Apply the cinematic descent to the
            // desired position before constraining it against walls.
            let right = math::camera_right(pose.yaw, 0., 0.);
            pose.position[0] += 1.05 * right[0];
            pose.position[2] += 1.05 * right[2];
            let loss = self
                .loss_age
                .map_or(0., |age| (age.as_secs_f32() / 2.).min(1.));
            pose.position[1] = (pose.position[1] - 1.2 * loss)
                .max(demo.driver.world().ground_y() + engine_core::player::CAMERA_MARGIN);
            pose = engine_core::player::constrain_camera_pose(
                pose,
                state,
                config,
                demo.driver.world(),
            );
            // E9's determinism bar — the reticle definition: the sight
            // ray (the pre-fire interaction ray whose contact the
            // reticle marks) stays TIED TO TICKS. Its origin is the
            // authoritative eye and its aim the AUTHORITATIVE
            // orientation (`state.yaw`/`state.pitch` — exactly the
            // values the fired rays use), never the interpolated
            // presentation pose; the SightKey therefore changes only
            // on logical ticks and the query runs once per changed
            // key, exactly as before. The interpolated view may lead
            // or lag the ray by a sub-tick fraction of one tick's
            // look; the camera re-aim below keeps the reticle drawn
            // ON the ray's contact either way.
            let origin = demo.eye();
            let aim = look_direction(state.yaw, state.pitch);
            let weapon = demo.arsenal.selected();
            let key = SightKey {
                tick: demo.tick_index(),
                round: demo.encounter.rounds,
                weapon,
                origin,
                aim,
            };
            if self.sight.as_ref().is_none_or(|(prev, _)| *prev != key) {
                encounter_targets(&mut self.targets, demo.spine.world());
                // F09 (Q04) — the indexed-query ADOPTION BOUNDARY at
                // the sight composition: the roster is THIS key's
                // (rebuilt per changed SightKey — the bodies move),
                // carrying ONE trace. Both gate halves decline
                // (roster 1–4 far below the composition's roster
                // gate; queries 1 below its query gate), so the seam
                // keeps the exact linear resolver — bit-identical by
                // the same-call identity; a scaled composition
                // adopts the CombatIndex through this same call (see
                // `combat_adoption`).
                let roster = FireRoster::for_revision(&self.targets, 1);
                let range = match weapon {
                    WeaponId::Precision => demo.config().weapon_range,
                    WeaponId::Spread => demo.config().spread_range,
                };
                let request = AttackRequest {
                    attacker: PLAYER_ID,
                    origin,
                    direction: aim,
                    profile: AttackProfile {
                        range,
                        occlusion_margin: 0.,
                    },
                };
                let hit = roster.resolve(demo.driver.world(), &request);
                self.sight = hit.endpoint(origin, aim, range).map(|point| (key, point));
            }
            if let Some((_, p)) = &self.sight {
                // The look-at re-aim: presentation-only by construction
                // (the INPUTDET investigation, the Dec-17 charter's
                // separate item — the record the DEAUTH boundary note
                // deferred). The values below reach NO authoritative
                // state and NO fingerprint: `camera` holds the demo by
                // shared reference (the look-at cannot write the
                // driver's state), the recomputed pose feeds only the
                // render view matrix, the visual batches and the HUD,
                // and `encounter_fingerprint_hex` reads phase, ticks,
                // rounds, counters, HP and adversary state/position —
                // never a camera field; the sight ray above reads the
                // AUTHORITATIVE yaw/pitch and eye, not this pose. The
                // host `atan2`/`hypot` here are therefore a
                // cross-platform RENDERED-PIXEL residual only. The
                // MIRROR of this expression in `encounter_benchmark`'s
                // aim script closed at E7 (the portable input
                // generator): that script now computes its look
                // deltas on the engine's bit-portable
                // `engine_core::atan2`/`hypot`, with the host route
                // retained as its labeled legacy comparison — the
                // authoritative-state exposure recorded by INPUTDET
                // ruling 5b no longer exists there.
                let [x, y, z] = std::array::from_fn(|i| p[i] - pose.position[i]);
                let horizontal = x.hypot(z);
                if horizontal > 1.0e-5 {
                    pose.yaw = (-x).atan2(-z);
                }
                if horizontal > 1.0e-5 || y.abs() > 1.0e-5 {
                    pose.pitch = y.atan2(horizontal);
                }
            }
            pose.pitch += 0.35 * loss;
        }
        pose
    }

    fn arena(
        &mut self,
        demo: &EncounterDemo,
        extent: (u32, u32),
        box_proxy: bool,
    ) -> (CameraPose, f32) {
        let pose = self.camera(demo);
        let aspect = extent.0.max(1) as f32 / extent.1.max(1) as f32;
        self.projection = math::perspective(std::f32::consts::FRAC_PI_3, aspect, 0.1, 200.);
        self.world_matrix = math::mul(
            &self.projection,
            &math::camera_view(pose.position, pose.yaw, pose.pitch, pose.roll),
        );
        // E8 + §3.1: the static architecture is RETAINED — expanded
        // once per builder on first use (the audit's finding) — and
        // since §3.1 it rides the RESIDENT upload-once range
        // (`draw` attaches it through the scene contract's unlit
        // kind), so the per-frame world batch is DYNAMIC-ONLY: the
        // adversary/proxy bodies, never the static segments (the
        // statics' 13,104 bytes leave the per-frame mapped-buffer
        // copy entirely). The legacy interleaved assembly stays
        // available as the differential oracle
        // ([`assemble_world_batch`]).
        self.statics.ensure_built();
        assemble_dynamic_batch(demo, box_proxy, &mut self.world);
        self.foreground.clear();
        (pose, aspect)
    }

    /// Arena-only reference workload for paired measurements.
    pub fn prepare_base(&mut self, demo: &EncounterDemo, extent: (u32, u32)) {
        self.arena(demo, extent, true);
        self.base_only = true;
    }

    pub fn prepare(&mut self, demo: &EncounterDemo, extent: (u32, u32)) {
        let (pose, aspect) = self.arena(demo, extent, false);
        // §3.1: the markings are part of the RETAINED architecture's
        // resident range — attached once with the boxes and cover
        // through the unlit kind, never copied into the per-frame
        // batch (the base copied the same bytes from the markings
        // table every frame).
        self.base_only = false;
        self.visuals
            .append(&mut self.world, &mut self.foreground, demo, pose, aspect);
        self.hud.build(demo, extent);
    }

    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        debug: Option<&str>,
        size: (u32, u32),
    ) -> Result<FrameResult, RendererError> {
        // §3.1: the static architecture's RESIDENT attach — ONCE per
        // renderer (the single-range admission's idempotence check),
        // counted so the upload-once route stays observable: the
        // counter reads 1 for a renderer's whole lifetime (swapchain
        // recreations and pipeline replacements included — the range
        // is context-held and never re-uploaded).
        if renderer.region_statics().is_none() {
            renderer.attach_region_statics(self.statics.region_statics())?;
            self.statics_uploads += 1;
        }
        let foreground = (!self.foreground.is_empty()).then_some(SceneLayer {
            vertices: &self.foreground,
            view_proj: &self.projection,
        });
        renderer.render_layers(
            &self.world_matrix,
            &self.world,
            foreground,
            if self.base_only {
                &[]
            } else {
                &self.hud.vertices
            },
            debug,
            size,
        )
    }

    /// Retained capacity of the CPU vertex scratch buffers. Excludes event and GPU storage.
    pub fn scratch_bytes(&self) -> usize {
        (self.world.capacity() + self.foreground.capacity()) * std::mem::size_of::<SceneVertex>()
            + self.hud.vertices.capacity()
                * std::mem::size_of::<engine_renderer::overlay::OverlayVertex>()
    }

    /// E8: the retained static architecture — the frame builder's own
    /// public data for the static-reuse witnesses and the measurement
    /// harness (the three segments, the byte size, and the
    /// regeneration counter that makes the audit's per-frame
    /// re-expansion countable).
    pub fn static_architecture(&self) -> &StaticArchitecture {
        &self.statics
    }

    /// E8: the assembled world batch, read-only — the differential
    /// surface the static-reuse battery byte-compares against the
    /// unchanged legacy recompute path (`draw` submits this same
    /// slice to the renderer). Since §3.1 the batch is DYNAMIC-ONLY
    /// (the statics ride the resident range).
    pub fn world_vertices(&self) -> &[SceneVertex] {
        &self.world
    }

    /// §3.1: the frame's world view-projection, read-only — the
    /// camera the resident statics and the dynamic layers both drew
    /// through (the framebuffer battery's A/B route drives the
    /// legacy batch path through the SAME matrix the resident route
    /// used, so the pixel-identity comparison isolates the route).
    pub fn world_matrix(&self) -> &math::Mat4 {
        &self.world_matrix
    }

    /// §3.1: the count of resident-range uploads this builder
    /// performed — the upload-once route's observable (1 across a
    /// renderer's whole lifetime, replacements included).
    pub fn statics_upload_count(&self) -> u64 {
        self.statics_uploads
    }

    /// E8 + §3.1: one prepared frame's CPU-side submission accounting
    /// — [`Self::draw`]'s own inputs, counted from the frame builder's
    /// data. The measurement harness's recorded bytes-submitted and
    /// draw-call columns come from here.
    pub fn submission_accounting(&self) -> FrameSubmissionAccounting {
        // The resident static range: the whole retained architecture
        // (markings included — the range is attached once, whole, so
        // the base-only reference workload draws it too: the
        // reference shape's recorded change).
        let static_vertices = self.statics.vertices();
        let hud_vertices = if self.base_only {
            0
        } else {
            self.hud.vertices.len()
        };
        FrameSubmissionAccounting {
            world_vertices: self.world.len(),
            foreground_vertices: self.foreground.len(),
            hud_vertices,
            static_vertices,
            dynamic_vertices: self.world.len() + self.foreground.len(),
            resident_static_bytes: self.statics.bytes() as u64,
            bytes: (self.world.len() + self.foreground.len()) * std::mem::size_of::<SceneVertex>()
                + hud_vertices * std::mem::size_of::<engine_renderer::overlay::OverlayVertex>(),
            // The structural draw-call count: the RESIDENT statics
            // draw (one, through the same region pipeline) + the
            // dynamic world draw + the foreground draw + the overlay
            // draw — the recorder's exact non-empty conditions.
            draw_calls: 1
                + u32::from(!self.world.is_empty())
                + u32::from(!self.foreground.is_empty())
                + u32::from(!self.base_only && hud_vertices > 0),
        }
    }
}

/// E8 + §3.1: one prepared frame's CPU-side submission accounting —
/// the layer batches the frame submits (`draw`'s own inputs), counted
/// from the frame builder's own data. Since §3.1 the world batch is
/// DYNAMIC-ONLY (the static architecture rides the resident
/// upload-once range): `bytes` is the PER-FRAME submitted bytes (the
/// dynamic world/foreground layers plus the overlay's — the statics'
/// bytes appear in `resident_static_bytes`, ONCE at attach, never as
/// a per-frame term); the draw calls are the STRUCTURAL count — the
/// RESIDENT statics draw (one, through the same region pipeline),
/// then the dynamic world batch and the foreground layer as one draw
/// each and the overlay pass one (the recorder's exact non-empty
/// conditions), constant in the geometry's size. The static/dynamic
/// split is the audit's measurement axis: `static_vertices` is the
/// RESIDENT range's count (OUTSIDE the world batch since §3.1),
/// `dynamic_vertices` the per-frame world batch plus the foreground
/// layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameSubmissionAccounting {
    /// The world batch's vertex count (DYNAMIC-ONLY since §3.1 — the
    /// adversary/proxy bodies and the visuals' world geometry).
    pub world_vertices: usize,
    /// The foreground layer's vertex count.
    pub foreground_vertices: usize,
    /// The HUD overlay's vertex count (0 on base-only frames).
    pub hud_vertices: usize,
    /// The RESIDENT static architecture's vertex count — the range
    /// attached once through the scene contract's unlit kind, drawn
    /// from the device-local buffer, never inside the per-frame
    /// world batch.
    pub static_vertices: usize,
    /// The dynamic vertices: the world batch (dynamic-only) plus the
    /// foreground layer.
    pub dynamic_vertices: usize,
    /// The ONE-TIME resident upload's bytes (the admitted range's
    /// byte length — 13,104 at the authored scale): the statics'
    /// whole contribution to device traffic, paid once at attach.
    pub resident_static_bytes: u64,
    /// The PER-FRAME vertex bytes the submission carries (the
    /// dynamic world + foreground layers plus the HUD overlay — the
    /// statics contribute NOTHING since §3.1).
    pub bytes: usize,
    /// The structural draw-call count (see the type's doc).
    pub draw_calls: u32,
}

/// E8 + §3.1: assembles one presented frame's DYNAMIC-ONLY world
/// batch — the per-frame DYNAMIC expansion (the adversary bodies,
/// plus the third-person player proxy at the box-proxy shape) with
/// NO static segments (the static architecture rides the resident
/// upload-once range since §3.1). PURE (no renderer, no camera), so
/// the measurement harness can drive it at any dynamic scale.
pub fn assemble_dynamic_batch(demo: &EncounterDemo, box_proxy: bool, out: &mut Vec<SceneVertex>) {
    out.clear();
    visit_encounter_dynamic_boxes(demo, box_proxy, |min, max, color| {
        append_box(out, box_corners(min, max), color);
    });
}

/// E8's LEGACY interleaved assembly — the DIFFERENTIAL ORACLE for the
/// resident route (since §3.1 no production path calls it; the
/// battery compares its triangle multiset against the resident
/// route's [statics ‖ dynamic] split to prove the same geometry, and
/// the measurement leg drives it as the audit's before shape). The
/// batch order is the legacy order exactly: the courtyard boxes LEAD,
/// the dynamic adversary/proxy bodies follow, the rotated cover
/// pieces trail — the markings segment is the caller's (the legacy
/// `prepare` appended it after this assembly).
pub fn assemble_world_batch(
    statics: &StaticArchitecture,
    demo: &EncounterDemo,
    box_proxy: bool,
    out: &mut Vec<SceneVertex>,
) {
    out.clear();
    out.extend_from_slice(statics.boxes());
    visit_encounter_dynamic_boxes(demo, box_proxy, |min, max, color| {
        append_box(out, box_corners(min, max), color);
    });
    out.extend_from_slice(statics.cover());
}

fn cues_for(event: &PresentationEvent, mut play: impl FnMut(Cue)) {
    match event {
        PresentationEvent::Fired(v) => {
            play(Cue::Fire);
            if v.rays
                .iter()
                .any(|r| matches!(r.impact, RayImpact::Adversary { damaged: true, .. }))
            {
                play(Cue::Impact);
            }
            if v.rays
                .iter()
                .any(|r| matches!(r.impact, RayImpact::Adversary { defeated: true, .. }))
            {
                play(Cue::AdversaryDefeated);
            }
        }
        PresentationEvent::Switched(_) => play(Cue::WeaponSwitch),
        PresentationEvent::PlayerDamaged => play(Cue::Damage),
        PresentationEvent::RoundStarted | PresentationEvent::Activated => play(Cue::Interact),
        PresentationEvent::Terminal(EncounterOutcome::Won) => play(Cue::EncounterComplete),
        PresentationEvent::Terminal(EncounterOutcome::Lost) => play(Cue::Defeat),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encounter_events::{RayFact, Volley};
    use engine_core::MoveIntent;

    /// SLICE-09's tripwire witness: a real spread volley (the 5-ray
    /// fan's exact-aim center ray) counts ZERO misses and sets the
    /// sight; a synthetic volley whose fan carries no exact-aim ray
    /// (the even-ray-spread shape the contract guards against) is
    /// counted — never silently dropped.
    #[test]
    fn fired_volleys_without_an_exact_center_ray_are_counted() {
        // The positive half: a genuine trigger pull through the demo's
        // own fire path (aim from the driver's authoritative pose).
        let mut demo = EncounterDemo::new();
        let mut frame = EncounterFrame::default();
        demo.driver.state_mut().position = [-5.5, 0., 1.5];
        demo.tick(MoveIntent::default(), false);
        demo.apply_selection(WeaponId::Spread);
        demo.tick(MoveIntent::default(), true);
        frame.observe(&mut demo, Duration::ZERO, |_| {});
        assert_eq!(
            frame.missed_center_ray, 0,
            "the real fan's center ray is the aim"
        );
        assert!(frame.sight.is_some(), "the real volley sets the sight line");

        // The negative half: a hand-crafted fan of two rotated rays,
        // neither the aim triple.
        let aim = [0.0, 0.0, -1.0];
        demo.encounter.presentation.push(
            demo.tick_index(),
            PresentationEvent::Fired(Volley {
                id: 1,
                weapon: WeaponId::Spread,
                origin: [0.0, 1.5, 0.0],
                aim,
                rays: vec![
                    RayFact {
                        direction: [0.2, 0.0, -1.0],
                        endpoint: [1.0, 1.5, -5.0],
                        impact: RayImpact::Miss,
                    },
                    RayFact {
                        direction: [-0.2, 0.0, -1.0],
                        endpoint: [-1.0, 1.5, -5.0],
                        impact: RayImpact::Miss,
                    },
                ],
            }),
        );
        frame.observe(&mut demo, Duration::ZERO, |_| {});
        assert_eq!(frame.missed_center_ray, 1, "the aim-less fan is counted");
        assert!(
            frame.sight.is_some(),
            "the earlier sight is retained, not fabricated"
        );
    }

    #[test]
    fn one_spread_trigger_plays_one_fire_and_reset_clears_without_a_tick() {
        let mut demo = EncounterDemo::new();
        let mut frame = EncounterFrame::default();
        demo.driver.state_mut().position = [-5.5, 0., 1.5];
        demo.tick(MoveIntent::default(), false);
        demo.apply_selection(WeaponId::Spread);
        demo.tick(MoveIntent::default(), true);
        let mut cues = Vec::new();
        frame.observe(&mut demo, Duration::ZERO, |cue| cues.push(cue));
        assert_eq!(cues.iter().filter(|&&cue| cue == Cue::Fire).count(), 1);
        assert!(cues.contains(&Cue::WeaponSwitch));
        assert!(!cues.contains(&Cue::Impact));
        assert_eq!(frame.visuals.stats().live_rays, 5);
        assert_eq!(demo.encounter.counters.blocked, 5);
        demo.reset();
        frame.observe(&mut demo, Duration::ZERO, |_| panic!("no fresh tick"));
        assert_eq!(frame.visuals.stats().live_rays, 0);
        assert_eq!(demo.tick_index(), 0);
    }

    #[test]
    fn shoulder_view_centers_real_contact_and_respects_rotated_cover() {
        let mut demo = EncounterDemo::new();
        let mut frame = EncounterFrame::default();
        demo.driver.state_mut().position = [-5.5, 0., 1.5];
        demo.driver.state_mut().toggle_camera_mode();
        // E9's snap rules: the teleport and the camera-mode change are
        // presentation discontinuities — pin both poses (the tick that
        // follows would re-snapshot anyway; this keeps the discipline
        // explicit at the site).
        demo.driver.snap_presentation();
        demo.tick(MoveIntent::default(), true);
        frame.observe(&mut demo, Duration::ZERO, |_| {});
        let pose = frame.camera(&demo);
        let eye = demo.eye();
        let max = [eye[0], eye[1], eye[2] - 30.];
        let t = demo.driver.world().segment_hit(eye, max, 0.).unwrap();
        let contact = [eye[0], eye[1], eye[2] - 30. * t];
        let ray = look_direction(pose.yaw, pose.pitch);
        let delta: [f32; 3] = std::array::from_fn(|i| contact[i] - pose.position[i]);
        let length = delta.iter().map(|a| a * a).sum::<f32>().sqrt();
        assert!(pose.position[0] > eye[0] + 0.9);
        for i in 0..3 {
            assert!((delta[i] / length - ray[i]).abs() < 1e-5);
        }
        // Put the slab behind the player's shoulder, inside the desired camera boom.
        demo.driver.state_mut().position = [-5.5, 0., -7.];
        // E9: the teleport snaps BOTH poses — the very next camera read
        // presents the new position verbatim, never a glide across it.
        demo.driver.snap_presentation();
        let constrained = frame.camera(&demo);
        assert!(constrained.position[2] < demo.eye()[2] + demo.driver.config().tp_distance - 0.2);
        assert!(
            demo.driver
                .world()
                .segment_hit(demo.eye(), constrained.position, 0.)
                .is_none()
        );
    }

    /// E9 at the encounter seam: mid-fraction (three quarters into a
    /// tick, no tick due) the VIEW interpolates — the presented pose
    /// walks between the previous and current tick poses — while the
    /// SIGHT RAY stays TIED TO TICKS: its origin is the authoritative
    /// eye and its aim the authoritative orientation, so the SightKey
    /// changes only on logical ticks exactly as before (the
    /// determinism bar: authoritative interaction rays are never
    /// interpolated).
    #[test]
    fn camera_interpolates_sub_tick_while_the_sight_ray_stays_tick_tied() {
        let mut demo = EncounterDemo::new();
        let mut frame = EncounterFrame::default();
        // Grounded in the courtyard's firing lane, third person (the
        // sight branch), one MOVING tick — forward travel plus a look
        // delta — so the interpolation window is non-degenerate on
        // both translation and rotation.
        demo.driver.state_mut().position = [-5.5, 0., 1.5];
        demo.driver.state_mut().toggle_camera_mode();
        demo.driver.snap_presentation();
        demo.advance_frame(
            Duration::from_nanos(16_666_666),
            MoveIntent {
                forward: 1,
                look: (0.2, 0.),
                ..MoveIntent::default()
            },
            false,
        );
        let authoritative = *demo.driver.state();
        let previous = *demo.driver.previous_state();
        assert!(authoritative.position[2] < previous.position[2]);
        assert!((authoritative.yaw - 0.2).abs() < 1e-6);

        // Three quarters of a tick later, no tick due: the presented
        // pose sits strictly between the two tick poses (translation
        // and rotation both at the ~0.75 fraction).
        demo.advance_frame(
            Duration::from_nanos(12_499_998),
            MoveIntent::default(),
            false,
        );
        assert_eq!(
            demo.driver.executed_ticks_total(),
            1,
            "the fractional advance fired no tick"
        );
        let presented = demo.driver.presentation_state();
        assert!(presented.position[2] < previous.position[2]);
        assert!(presented.position[2] > authoritative.position[2]);
        assert!((presented.yaw - 0.15).abs() < 1e-6);

        // The chase camera consumes the presented pose (the same read
        // the interactive loop presents), and the sight it computes is
        // the AUTHORITATIVE pre-fire ray: tick, origin, and aim all
        // from the tick state — never the interpolated view.
        let _pose = frame.camera(&demo);
        let (key, _contact) = frame
            .sight
            .as_ref()
            .expect("the third-person pre-fire sight is computed");
        assert_eq!(key.tick, demo.tick_index());
        assert_eq!(key.origin, demo.eye());
        assert_eq!(
            key.aim,
            look_direction(authoritative.yaw, authoritative.pitch),
            "the sight ray's aim is the authoritative tick orientation"
        );
        assert_ne!(
            key.aim,
            look_direction(presented.yaw, presented.pitch),
            "the differential: mid-fraction the presented orientation is \
             NOT the ray's aim — an interpolated-aim implementation would \
             break this"
        );
    }
}
