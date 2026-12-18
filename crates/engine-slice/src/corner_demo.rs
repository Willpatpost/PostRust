//! One Corner of the City. One deterministic pose per presented frame
//! — or, with `--free-look` (Era 1), the interactive eyeball camera:
//! presentation only, never a measured claim.
use crate::corner_population::Block;
use crate::corner_timing::{DEMO_CLOCK_DT_F32, FixedTimestepAccumulator};
use crate::frame_timing::FrameTiming;
use crate::math::{Mat4, camera_forward, camera_right, camera_view, mul, percentile, perspective};
use crate::render_demo::free_flight_look_delta;
use engine_core::audio_triggers::{
    ActivityObservation, ClassMapping, SoundEmitter, SoundTrigger, project_triggers,
};
use engine_core::lod::LodLevel;
use engine_core::npc_behavior::NpcId;
use engine_core::timing::TimingSamples;
use engine_renderer::config::FRAMES_IN_FLIGHT;
use engine_renderer::lit_scene::{
    LightParams, RouteWaypoint, SCENE_EXTENT, camera_route, day_preset, night_preset,
};
use engine_renderer::{
    AllocationStats, CapturedFrame, DemoScenePreference, PresentModePreference, ProxyDrawMode,
    RenderConfig, Renderer, RendererError, ValidationPreference,
};
use engine_shell::{
    AudioDevice, AudioError, DriverPreference, Keycode, Listener, SOUND_CLASS_FOOTSTEP, ShellApp,
    ShellConfig, pace_until,
};
use std::time::{Duration, Instant};

const STEPS: usize = 120;
const WARMUP: usize = 60;

/// The demo's proxy materials (the caller policy `ProxyPopulation`
/// carries): NPCs with the concrete facade set (broad dim specular
/// — matte clothing), vehicles with the dark stone set (tighter,
/// slightly brighter — paint sheen). Documented choice, not engine
/// policy.
const NPC_MATERIAL: u32 = 1;
const VEHICLE_MATERIAL: u32 = 2;

/// The demo's walking activity class — POLICY vocabulary on the
/// demo's side of the trigger projection's engine/policy boundary:
/// one walking NPC's one footstep (the observation carries it; the
/// mapping below projects it onto the device layer's footstep sound
/// class).
const WALKING_ACTIVITY_CLASS: u32 = 1;

/// The demo's class mapping table (POLICY data above the engine's
/// projection): the walking activity class projects onto the SDL3
/// device layer's [`SOUND_CLASS_FOOTSTEP`].
const AUDIO_CLASS_MAPPINGS: [ClassMapping; 1] = [ClassMapping {
    activity_class: WALKING_ACTIVITY_CLASS,
    sound_class: SOUND_CLASS_FOOTSTEP,
}];

/// One presented frame's footstep observations from the COMMITTED
/// locomotion states — finding 10's corrective: the contacts derive
/// from CROSSINGS OF THE COMMITTED WALKING PHASE, never from a
/// reset-on-stand accumulator. A footstep fires when NPC i's
/// `stride_phase` crosses a HALF-STRIDE boundary (0.5, or the wrap
/// at 1.0) between the previous and current observation — two
/// contacts per stride cycle, the cadence the animation core's own
/// `WALK_STRIDE_SECONDS` (1.1 s over the 1.54 m stride at 1.4 m/s)
/// implies, individually scaled by each NPC's own `speed_scale`.
///
/// WHY THE COMMITTED PHASE (not a presentation-side accumulator):
/// the locomotion state already carries the phase, it is updated
/// only while actually walking (`npc_locomotion` step 9 — distance
/// over stride, frozen when blocked, the no-foot-slide rule), and it
/// is KEPT EXACTLY across a stand→resume (the behavior seam's own
/// known answer: no redraw, no reset). Cadence therefore follows
/// ACTUAL movement — distance walked, individual speed scale, and
/// each NPC's own seed-drawn phase (the same phase the visible walk
/// pose samples, so the audible contacts track the rendered feet) —
/// and two walkers that stop and restart on the same tick resume
/// from their OWN frozen phases: the pre-corrective accumulator
/// reset both to zero every standing frame, synchronizing them
/// forever; the committed phase cannot synchronize them.
///
/// PRESENTATION-SIDE and READ-ONLY (the audio map's constraint 1.1:
/// "the audible rendering is outside the contract"): this function
/// never mutates the spine's states; `last_phases` is the demo's own
/// previous-frame tracker, `f32::NAN` before an NPC's first
/// observation (the priming frame records without firing, so the
/// first audible frame can never invent a crossing that never
/// happened). Neither the tracker nor the observations enter the
/// spine, a fingerprint, or a measured claim.
fn project_footstep_observations(
    states: &[engine_core::npc_locomotion::NpcLocomotion],
    position_of: impl Fn(usize) -> [f32; 3],
    last_phases: &mut [f32],
    observations: &mut Vec<ActivityObservation>,
) {
    for (i, state) in states.iter().enumerate() {
        let previous = last_phases[i];
        last_phases[i] = state.stride_phase;
        // The priming frame: record without firing.
        if !previous.is_finite() {
            continue;
        }
        // Standing is silence — and the tracker keeps the frozen
        // committed phase, so a resume continues from it (the
        // anti-synchronization property; see the headless tests).
        if state.speed <= 0.0 {
            continue;
        }
        // The half-stride boundary crossing: the committed phase
        // lives in [0, 1), so `phase * 2` floors to 0 or 1 and a
        // change between observations is a crossing of 0.5 (0 → 1)
        // or the wrap (1 → 0). A blocked walker's phase is frozen,
        // so a walker pinned against a wall is audibly still too.
        let before = (previous * 2.0) as i32;
        let after = (state.stride_phase * 2.0) as i32;
        if before != after {
            observations.push(ActivityObservation {
                emitter: SoundEmitter::Npc(NpcId(i as u32)),
                activity_class: WALKING_ACTIVITY_CLASS,
                position: position_of(i),
                tier: LodLevel::Full,
            });
        }
    }
}

/// The rendering bridge's per-frame crowd state: the routes, states,
/// and mask from `corner_population_locomotion`, the RETAINED instance
/// buffer (mutated in place by `corner_instances_into`), the street
/// palette, the RETAINED pose buffer, and the (unchanged) vehicle
/// table. `step` advances one deterministic 1/60 tick and re-evaluates
/// both buffers — zero allocation after the first frame.
///
/// When behavior is on, the crowd holds the `Spine<CornerCrowdWorld>`
/// (constructed once: `corner_population_locomotion()` → the world
/// takes the states/present, the crowd keeps the routes; the 24 first
/// wakes armed at construction) and `step()` becomes the composed tick:
/// `spine.run_tick()` then `world.composed_tick(1/60)` then the
/// instance/pose re-packs (the states now live IN the world — borrow
/// them out: `spine.world().states`). Render-then-step, frame 0 =
/// part 4's construction (byte-identical — the composed mode's first
/// frame equals the plain populated mode's first frame; documented).
///
/// When rain is enabled, the crowd also owns the `RainLayer` that
/// drives the rain particles and builds the instance buffer per frame.
///
/// `pub(crate)` (P5 R0): the census harness (`crate::census`) drives
/// THIS crowd — not a near-copy — so the maximal-composition route
/// the §9.6 row measures is the demo's own machinery, byte for
/// byte. Crate-private: no public-API change.
pub(crate) struct LocomotionCrowd {
    routes: Vec<engine_core::npc_locomotion::Route>,
    states: Vec<engine_core::npc_locomotion::NpcLocomotion>,
    present: Vec<bool>,
    /// `pub(crate)` (P5 R0): the census composition route prints the
    /// population line from the live buffers, exactly like `run`.
    pub(crate) instances: Vec<engine_renderer::proxy_instances::ProxyInstance>,
    tints: [[f32; 3]; 24],
    poses: Vec<Block>,
    /// `pub(crate)` (P5 R0): same census line — the vehicle count.
    pub(crate) vehicles: Vec<engine_renderer::proxy_instances::ProxyInstance>,
    /// When behavior is on, the behavior spine and world.
    spine: Option<engine_core::spine::Spine<crate::corner_behavior::CornerCrowdWorld>>,
    /// When rain is enabled, the rain layer that owns the emitter
    /// and builds instances per frame. `pub(crate)` (P5 R0): the
    /// census composition route assigns the warm-started layer
    /// AFTER `with_behavior()` exactly the way `run`'s
    /// behavior+weather arm does.
    pub(crate) rain: Option<crate::corner_weather::RainLayer>,
    /// P5 §3.3 (A18/R2) — the crowd's dirty-generation counters (the
    /// caller-owned half of the dirty-generation protocol): bumped
    /// EXACTLY when the population inputs change — the instance
    /// generation on every instance re-pack (a crowd tick's
    /// `corner_instances_into`) AND every rain rebuild (the rain
    /// kind rides the same instance population), the pose
    /// generation on every pose re-evaluation (a tick's
    /// `evaluate_population_poses_locomotion`). Between ticks (the
    /// render-then-step shape at a presentation rate above the 60 Hz
    /// sim clock — free-look's accumulator) neither moves, so the
    /// submission declares byte-identical population halves and the
    /// renderer's repack and mapped-write gates make those frames
    /// free. Starts at 1: the constructor's own evaluation IS the
    /// first generation.
    pub(crate) instance_generation: u64,
    pub(crate) pose_generation: u64,
}

/// The corner composition's bounded execution-history policy (SIM-03,
/// the project-review simulation audit): the spine's budget is 64 and
/// its sustained rate is well under one execution per tick (40
/// recurring schedule entries at 240–840 tick periods), so the
/// verbatim tail window and the compaction chunk are both 256 —
/// comfortably above the budget and the sustained rate, at this
/// composition's scale — for a documented resident bound of 512
/// records (≈ 16 KiB at 32 B/record) against the unbounded linear
/// growth an hour at 60 Hz would otherwise retain (~30,000 records).
pub(crate) fn corner_history_policy() -> engine_core::spine::RetentionPolicy {
    let window = std::num::NonZeroU64::new(256).expect("256 is non-zero");
    engine_core::spine::RetentionPolicy::new(window, window)
}

impl LocomotionCrowd {
    /// The plain (non-behavior) constructor. `pub(crate)` (P5 R0):
    /// the census harness builds crowds through the same
    /// constructors `run` selects.
    pub(crate) fn new() -> Self {
        let (routes, states, present) = crate::corner_routes::corner_population_locomotion();
        let tints = crate::corner_population::corner_npc_tints();
        let mut instances = Vec::with_capacity(24);
        instances.resize(
            24,
            engine_renderer::proxy_instances::ProxyInstance {
                transform: engine_renderer::proxy_instances::InstanceTransform {
                    pos: [0.0, 0.0, 0.0],
                    turn: 0,
                    scale: 0.0,
                },
                tint: [0.0, 0.0, 0.0],
                alpha: 1.0,
                pose_index: 0,
            },
        );
        crate::corner_routes::corner_instances_into(&states, &tints, &mut instances);
        let mut poses = Vec::new();
        crate::corner_routes::evaluate_population_poses_locomotion(&states, &mut poses);
        let (_, vehicles) = crate::corner_population::corner_population();
        LocomotionCrowd {
            routes,
            states,
            present,
            instances,
            tints,
            poses,
            vehicles,
            spine: None,
            rain: None,
            instance_generation: 1,
            pose_generation: 1,
        }
    }

    /// The behavior spine constructor: the 24 schedules/routines/rngs,
    /// the locomotion states and present mask from part 4's constructor,
    /// and the routes (cloned once at construction). The 40 initial wake
    /// events are armed at construction. `pub(crate)` (P5 R0): the
    /// census composition route's maximal arm.
    pub(crate) fn with_behavior() -> Self {
        let (routes, states, present) = crate::corner_routes::corner_population_locomotion();
        let tints = crate::corner_population::corner_npc_tints();
        let mut instances = Vec::with_capacity(24);
        instances.resize(
            24,
            engine_renderer::proxy_instances::ProxyInstance {
                transform: engine_renderer::proxy_instances::InstanceTransform {
                    pos: [0.0, 0.0, 0.0],
                    turn: 0,
                    scale: 0.0,
                },
                tint: [0.0, 0.0, 0.0],
                alpha: 1.0,
                pose_index: 0,
            },
        );
        crate::corner_routes::corner_instances_into(&states, &tints, &mut instances);
        let mut poses = Vec::new();
        crate::corner_routes::evaluate_population_poses_locomotion(&states, &mut poses);
        let (_, vehicles) = crate::corner_population::corner_population();

        // Build the behavior world with the 64/near32 reservation.
        // THE ROLLING STREAM MODE (the audit's finding 5 correction):
        // the demo owns this world for the whole session, so the
        // behavior stream is folded into the rolling digest and
        // counters — no per-entry retention, no reservation to
        // outgrow (the exit summary carries the digest).
        let world =
            crate::corner_behavior::CornerCrowdWorld::new_rolling(states.clone(), present.clone());
        let mut spine = engine_core::spine::Spine::with_reservation(world, 64, 32);
        // SIM-03 (the project-review simulation audit): the corner
        // spine is ALSO a live world owned for the whole session, and
        // its consumer inventory is EMPTY — the rolling stream mode
        // folded the behavior evidence into the world's own digest
        // and counters, so nothing in this composition reads a
        // verbatim execution record. The composition chooses the
        // engine's existing bounded retention (the Class-1 arming)
        // instead of retaining every wake for the window's lifetime.
        spine.set_retention_policy(
            corner_history_policy(),
            engine_core::spine::ConsequenceFreedom::permanently_free(),
        );

        // Arm EVERY schedule entry at its own first occurrence.
        let world = spine.world();
        let mut specs: Vec<engine_core::event::EventSpec> = Vec::new();
        for npc in 0..24 {
            let schedule = &world.schedules[npc];
            for (entry_idx, entry) in schedule.entries.iter().enumerate() {
                let payload =
                    engine_core::npc_execution::wake_payload(npc as u32, entry_idx as u32)
                        .expect("the entry index packs");
                specs.push(engine_core::event::EventSpec {
                    class: crate::corner_behavior::WAKE_CLASS,
                    schedule: engine_core::event::Schedule::AtLogicalTime { due: entry.start },
                    payload,
                    field: entry.activity.field,
                    depends_on: Vec::new(),
                });
            }
        }
        let _ = world;
        for spec in specs {
            spine.schedule(spec).expect("arming is legal");
        }

        LocomotionCrowd {
            routes,
            states,
            present,
            instances,
            tints,
            poses,
            vehicles,
            spine: Some(spine),
            rain: None,
            instance_generation: 1,
            pose_generation: 1,
        }
    }

    /// Constructs the crowd with the rain layer warm-started (the
    /// first route waypoint's eye — the first presented frame is
    /// already wet). `ripple_decimation` is the walk-time density
    /// knob (the ripple-visibility diagnostic's own ladder: None =
    /// the shipped 320:1 policy and its exact pins; a value swaps
    /// ONLY the admission rate — the owner's future-walk decision
    /// tool, never a silent production change). `pub(crate)` (P5
    /// R0): the census composition route's weather arm.
    pub(crate) fn with_rain(ripple_decimation: Option<u32>) -> Self {
        let mut crowd = Self::new();
        crowd.rain = Some(match ripple_decimation {
            None => crate::corner_weather::RainLayer::new([-5.0, 1.7, 13.0]),
            Some(decimation) => crate::corner_weather::RainLayer::with_ripple_policy(
                [-5.0, 1.7, 13.0],
                engine_core::ripple::RipplePolicy {
                    decimation,
                    ..crate::corner_weather::RIPPLE_POLICY
                },
                crate::corner_timing::demo_clock_dt().as_secs_f32(),
            ),
        });
        crowd
    }

    /// The plain step: batch, instances, poses. Advances the crowd
    /// by the given dt (from the fixed-timestep accumulator).
    fn step_plain(&mut self, dt: f32) {
        engine_core::npc_locomotion::advance_batch(
            &self.routes,
            &mut self.states,
            &self.present,
            dt,
            None,
            0.3,
            1.75,
        );
        crate::corner_routes::corner_instances_into(&self.states, &self.tints, &mut self.instances);
        crate::corner_routes::evaluate_population_poses_locomotion(&self.states, &mut self.poses);
        // P5 §3.3: the tick re-packed both halves — bump both
        // generations (the between-tick submissions then declare
        // byte-identical population halves and the renderer's gates
        // make them free).
        self.instance_generation += 1;
        self.pose_generation += 1;
    }

    /// The composed step: spine.run_tick() then composed_tick() then
    /// instances/poses re-packs (borrow states from the world).
    /// Advances the world by the given dt (from the fixed-timestep
    /// accumulator).
    fn step_composed(&mut self, dt: f32) {
        let spine = self.spine.as_mut().expect("behavior spine exists");
        spine.run_tick();
        let world = spine.world_mut();
        world.composed_tick(dt);
        // Borrow states from the world and re-pack instances/poses.
        crate::corner_routes::corner_instances_into(
            &world.states,
            &self.tints,
            &mut self.instances,
        );
        crate::corner_routes::evaluate_population_poses_locomotion(&world.states, &mut self.poses);
        // P5 §3.3: the tick re-packed both halves — bump both.
        self.instance_generation += 1;
        self.pose_generation += 1;
    }

    /// One crowd tick: plain or composed depending on the behavior
    /// flag. `dt` is ONE extracted tick's duration — the CALLER's
    /// fixed-timestep accumulator decides how many ticks to advance
    /// (the scripted route one per presented frame; free-look's
    /// `sim_accumulator` the coherent shares — SLICE-06's
    /// corrective: no crowd field ever drove the cadence).
    /// `pub(crate)` (P5 R0): the census composition route's
    /// render-then-step tick, the same call `run` makes.
    pub(crate) fn step(&mut self, dt: f32) {
        if self.spine.is_some() {
            self.step_composed(dt);
        } else {
            self.step_plain(dt);
        }
    }

    /// `pub(crate)` (P5 R0): the census composition route submits
    /// the crowd through the same population view `run` does. Since
    /// P5 §3.3 the view carries the crowd's dirty generations (the
    /// render-then-step protocol: between ticks both stay put and
    /// the renderer's repack/write gates make the frame free).
    pub(crate) fn population(&self) -> engine_renderer::ProxyPopulation<'_> {
        engine_renderer::ProxyPopulation {
            npc: &self.instances,
            npc_poses: &self.poses,
            npc_material: NPC_MATERIAL,
            vehicle: &self.vehicles,
            vehicle_material: VEHICLE_MATERIAL,
            // The rain kind is populated when the layer exists.
            rain: self
                .rain
                .as_ref()
                .map(|r| r.population().rain)
                .unwrap_or(&[]),
            rain_material: self
                .rain
                .as_ref()
                .map(|_| crate::corner_weather::RAIN_MATERIAL)
                .unwrap_or(0),
            instance_generation: self.instance_generation,
            pose_generation: self.pose_generation,
        }
    }

    /// Updates the rain layer for one frame, building instances and
    /// ticking the emitter. `camera_position` and `camera_yaw` are
    /// from the current frame's view. `day_night` is the cycle position.
    /// `dt` is the fixed-timestep delta (typically DEMO_CLOCK_DT = 1/60).
    /// `pub(crate)` (P5 R0): the census composition route's
    /// pre-submission rain tick, the same call `run` makes.
    pub(crate) fn update_rain(
        &mut self,
        camera_position: [f32; 3],
        camera_yaw: f32,
        day_night: f32,
        dt: f32,
    ) {
        if let Some(rain) = &mut self.rain {
            let _report = rain.update_and_build(camera_position, camera_yaw, day_night, dt);
            // P5 §3.3: the rain kind's instances were rebuilt from
            // the CURRENT camera — the instance population changed,
            // so the instance generation bumps (conservative and
            // honest: a rebuild at an unchanged camera produces
            // byte-identical bytes, and one redundant generation is
            // never a stale one). The rain rides the crowd's ONE
            // instance generation (npc + vehicle + rain are one
            // packed population).
            self.instance_generation += 1;
        }
    }

    /// Returns the rain layer's exit summary.
    fn rain_exit_summary(&self) -> Option<String> {
        self.rain.as_ref().map(|r| r.exit_summary())
    }

    /// Returns the rain layer's ripple census line (the rain line's
    /// own shape — printed alongside it at exit).
    fn ripple_exit_summary(&self) -> Option<String> {
        self.rain.as_ref().map(|r| r.ripple_exit_summary())
    }

    /// Returns the rain layer's folded ripple state for the digest
    /// pin (None when the rain layer is off).
    fn ripple_fold_state(&self) -> Option<u64> {
        self.rain.as_ref().map(|r| r.fold_ripple_state())
    }

    /// Returns the rain layer's folded state for the digest pin.
    fn rain_fold_state(&self) -> Option<u64> {
        self.rain.as_ref().map(|r| r.fold_state())
    }

    /// The crowd's CURRENT locomotion states — the same states the
    /// rendering bridge re-packs into the instance buffer each step:
    /// the local table in the plain mode, the spine world's in the
    /// composed mode (the states live IN the world when behavior is
    /// on; borrow them out the same way `step_composed` does).
    /// `pub(crate)` (P5 R0): the census composition route prints the
    /// walking/standing line from the same states.
    pub(crate) fn states(&self) -> &[engine_core::npc_locomotion::NpcLocomotion] {
        match &self.spine {
            Some(spine) => &spine.world().states,
            None => &self.states,
        }
    }
}

/// The weather's PRE-SUBMISSION tick consumption (finding 18's
/// ordering discipline — the presented frame shows one completed
/// rain tick): the rain layer advances `ticks` times with the
/// frame's camera and cycle tint. R04's consumption law, weather
/// half — extracted from `run_free_look` so the discipline is
/// unit-testable against the real crowd + rain machinery (the inline
/// test drives it through the deferred frame's shape).
fn consume_weather_ticks(
    crowd: &mut LocomotionCrowd,
    camera_position: [f32; 3],
    camera_yaw: f32,
    rain_t: f32,
    ticks: u32,
) {
    for _ in 0..ticks {
        crowd.update_rain(camera_position, camera_yaw, rain_t, DEMO_CLOCK_DT_F32);
    }
}

/// The crowd's POST-ATTEMPT tick consumption (R04's corrective): the
/// SAME share the weather consumed above the submission
/// ([`CoherentTickShares::crowd`]), stepped after the render attempt
/// on EITHER outcome — presented or deferred — so presentation
/// failure never desyncs the crowd from the weather clock. The
/// pre-fix loop stepped the crowd only after a successful
/// presentation: a deferred frame (the drawable temporarily
/// unavailable, mid-transition) burned the ticks the accumulator had
/// already consumed — the rain and the day/night cycle advanced on
/// them, the crowd never stepped them, and the two clocks desynced
/// permanently (the R04 gap). Extracted so the discipline is
/// unit-testable.
fn consume_crowd_ticks(crowd: &mut LocomotionCrowd, ticks: u32) {
    for _ in 0..ticks {
        crowd.step(DEMO_CLOCK_DT_F32);
    }
}

/// Two seconds per segment at the reference 60 Hz. Uncapped runs present
/// the identical sequence. Shared waypoints appear once, including both ends.
pub fn route_poses() -> impl ExactSizeIterator<Item = RouteWaypoint> {
    let route = camera_route();
    (0..(route.len() - 1) * STEPS + 1).map(move |frame| {
        let start = route[frame / STEPS];
        let Some(end) = route.get(frame / STEPS + 1) else {
            return start;
        };
        let t = (frame % STEPS) as f32 / STEPS as f32;
        let lerp = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
        RouteWaypoint {
            position: lerp(start.position, end.position),
            look_at: lerp(start.look_at, end.look_at),
        }
    })
}

/// The orientation (yaw, pitch) that aims the camera from a
/// waypoint position at its look-at target — the EXACT expression
/// the scripted route's view matrix evaluates, extracted into one
/// tested place so the free-look camera can START on the route's
/// entry waypoint (the mode's first presented frame is
/// matrix-identical to the route's first frame; the two paths share
/// the conversion, never re-derive it).
///
/// Host trig (recorded, scoped since the INPUTDET landing): `atan2`
/// and `hypot` have no engine-core counterpart ON THIS ROUTE — the
/// SCRIPTED ROUTE's camera keeps them (the game-camera class the
/// input-determinism charter leaves untouched, its view bits
/// presentation-only). The EDITOR path no longer reads this
/// conversion: `app::viewport::editor_aim` is the same expression
/// on the bit-portable `engine_core::atan2`/`hypot` routes (the
/// editor's pick ray, projection and navigation convert there —
/// never a second derivation of the aim bits), so this function's
/// host calls no longer condition any authored byte.
pub fn waypoint_orientation(offset: [f32; 3]) -> (f32, f32) {
    let [x, y, z] = offset;
    ((-x).atan2(-z), y.atan2(x.hypot(z)))
}

pub fn view_projection(pose: RouteWaypoint, aspect: f32) -> Mat4 {
    let offset = std::array::from_fn(|i| pose.look_at[i] - pose.position[i]);
    let (yaw, pitch) = waypoint_orientation(offset);
    mul(
        &perspective(65_f32.to_radians(), aspect, 0.1, 150.),
        &camera_view(pose.position, yaw, pitch, 0.),
    )
}

/// One corner frame's submission — THE corner route's frame
/// declaration since P4 S6 (the four former `render_corner*`
/// entries' argument lists folded into the public contract's one
/// per-frame type: the shadows/population presence that used to
/// select the entry now selects the `SceneFrame`'s fields, and the
/// sky/post/wet state the deleted sticky setters fed rides the
/// same declaration). The corner batteries reuse this builder for
/// the same reason they reuse [`view_projection`] — one tested
/// place where the corner route's frame shape lives.
// The argument count is the four-way union's own axis set (the
// run() precedent: one parameter per demo-mode flag the callers
// already hold flat); grouping them would restructure every call
// site inside what is already a mechanical migration.
#[allow(clippy::too_many_arguments)]
pub fn corner_submission<'a>(
    matrix: &Mat4,
    eye: [f32; 3],
    light: LightParams,
    shadows: Option<engine_renderer::shadows::ShadowBias>,
    corner_bounds: engine_renderer::SceneBounds,
    population: Option<engine_renderer::ProxyPopulation<'a>>,
    sky: Option<engine_renderer::SkyFrame>,
    post: bool,
    wet: Option<engine_renderer::WetFrame<'a>>,
    size: (u32, u32),
) -> engine_renderer::FrameSubmission<'a> {
    engine_renderer::FrameSubmission {
        camera: engine_renderer::FrameCamera {
            view_proj: *matrix,
            eye,
        },
        output: engine_renderer::OutputTarget { window_size: size },
        layers: engine_renderer::DynamicLayers::default(),
        scene: Some(engine_renderer::SceneFrame {
            light,
            shadows: shadows.map(|bias| engine_renderer::ShadowFrame {
                bias,
                bounds: corner_bounds,
            }),
            population_snapshot: None,
            population,
            sky,
            post,
            wet,
        }),
    }
}

/// The free-look mode's options; `None` in [`run`] keeps the
/// scripted measurement route, `Some` replaces the route's pose
/// with the interactive camera (presentation only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreeLookOptions {
    /// Auto-quit after this many PRESENTED frames (the offscreen
    /// smoke's bounded exit); `None` runs until Esc or window close.
    pub frames: Option<u64>,
}

/// Mouse-look sensitivity (radians per pixel) — the Stage-2 render
/// demo's own constant, reused verbatim so both free cameras feel
/// identical (the shared `free_flight_look_delta` mapping over it).
const FREE_LOOK_SENSITIVITY: f32 = 0.0025;
/// Pitch clamp (radians) — the Stage-2 render demo's value: a hair
/// under ±90°, so straight up/down stays reachable and the gimbal
/// line is never crossed.
const FREE_LOOK_PITCH_LIMIT: f32 = 1.54;
/// Walk and sprint speeds (m/s) — the Stage-2 render demo's values.
const FREE_LOOK_WALK_SPEED: f32 = 4.0;
const FREE_LOOK_SPRINT_SPEED: f32 = 12.0;
/// The eye-height floor: the scripted route's own eye height (the
/// street-level viewing band — the eyeball camera never sinks into
/// the ground plane it exists to look at).
const FREE_LOOK_EYE_MIN_Y: f32 = 1.7;
/// The eye ceiling: above the tallest building mass (22 m) for the
/// bird's-eye view of the whole intersection.
const FREE_LOOK_EYE_MAX_Y: f32 = 30.0;

/// Clamps a free-look eye position to the corner scene's world AABB
/// — ±[`SCENE_EXTENT`] horizontally, the eye band vertically. Pure
/// demo-side policy (no collision: the camera may pass THROUGH the
/// building masses; the clamp bounds the world, it does not navigate
/// it — the brief's "clamp to the world AABB" exactly, nothing more).
pub fn clamp_eye(position: [f32; 3]) -> [f32; 3] {
    [
        position[0].clamp(-SCENE_EXTENT, SCENE_EXTENT),
        position[1].clamp(FREE_LOOK_EYE_MIN_Y, FREE_LOOK_EYE_MAX_Y),
        position[2].clamp(-SCENE_EXTENT, SCENE_EXTENT),
    ]
}

/// The corner demo's interactive camera (Era 1's `--free-look`): the
/// Stage-2 6-DoF machinery (the shared, orientation-hardened look
/// mapping over engine-slice's `camera_forward`/`camera_right`/
/// `camera_view`) wired to the shell's input intents — position from
/// WASD (+R/F vertical, Shift sprint), yaw/pitch from relative
/// mouse — and clamped to the world AABB. PRESENTATION-ONLY by
/// construction: the camera state never reaches the spine, a
/// fingerprint, or any measured claim, and the scripted route's
/// series print only when the mode is off. [`FreeLookCamera::step`]
/// is pure input→state (deterministic; unit-tested with no window
/// and no GPU).
pub struct FreeLookCamera {
    pub position: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
}

impl FreeLookCamera {
    /// Starts exactly on a route waypoint — the conversion the
    /// scripted path uses, so the mode's first presented frame is
    /// matrix-identical to the route's first (the eyeball session
    /// begins where the measurement route begins).
    pub fn at_waypoint(pose: RouteWaypoint) -> Self {
        let offset = std::array::from_fn(|i| pose.look_at[i] - pose.position[i]);
        let (yaw, pitch) = waypoint_orientation(offset);
        FreeLookCamera {
            position: pose.position,
            yaw,
            pitch,
        }
    }

    /// Applies one frame of input. `look_delta` is the shell's
    /// relative-mouse delta (pixels, collected only while captured);
    /// the movement axes are the WASD intents (+1/−1/0) plus the R/F
    /// vertical; `dt` is the frame's capped camera delta (see
    /// [`FrameTiming`] — post-stall frames never teleport the view).
    /// Roll is fixed at zero: the eyeball camera is the brief's
    /// position/yaw/pitch (the Stage-2 roll axis is a flight-camera
    /// feature a street-level scene has no use for).
    pub fn step(
        &mut self,
        look_delta: (f32, f32),
        forward: i8,
        strafe: i8,
        vertical: i8,
        sprint: bool,
        dt: f32,
    ) {
        let (yaw_delta, pitch_delta) = free_flight_look_delta(look_delta, FREE_LOOK_SENSITIVITY);
        self.yaw += yaw_delta;
        self.pitch =
            (self.pitch + pitch_delta).clamp(-FREE_LOOK_PITCH_LIMIT, FREE_LOOK_PITCH_LIMIT);
        let speed = if sprint {
            FREE_LOOK_SPRINT_SPEED
        } else {
            FREE_LOOK_WALK_SPEED
        };
        let forward_dir = camera_forward(self.yaw, self.pitch, 0.);
        let right_dir = camera_right(self.yaw, self.pitch, 0.);
        for axis in 0..3 {
            self.position[axis] += forward_dir[axis] * f32::from(forward) * speed * dt
                + right_dir[axis] * f32::from(strafe) * speed * dt;
        }
        self.position[1] += f32::from(vertical) * speed * dt;
        self.position = clamp_eye(self.position);
    }

    /// The view-projection for the CURRENT pose — the route's own
    /// projection (65° Vulkan perspective, near 0.1 / far 150) over
    /// the 6-DoF view matrix. Only the POSE differs from the
    /// scripted path; the projection never does.
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        mul(
            &perspective(65_f32.to_radians(), aspect, 0.1, 150.),
            &camera_view(self.position, self.yaw, self.pitch, 0.),
        )
    }
}

struct Distribution {
    live: TimingSamples,
    exact_ms: Vec<f64>,
}

impl Distribution {
    fn new(frames: usize) -> Self {
        Self {
            live: TimingSamples::default(),
            exact_ms: Vec::with_capacity(frames),
        }
    }

    fn record(&mut self, ms: f64) {
        self.exact_ms.push(ms);
        self.live.record(Duration::from_secs_f64(ms / 1000.));
    }

    fn report(&self, label: &str) {
        let n = self.exact_ms.len();
        if n == 0 {
            println!("{label}: unavailable (0 samples)");
            return;
        }
        let [p50, p95, p99] = [0.5, 0.95, 0.99].map(|q| self.live.percentile_ms(q));
        println!(
            "live {label} p50/p95/p99 ms (bucket upper bounds, n={n}): {p50:.6} / {p95:.6} / {p99:.6}"
        );
        let [p50, p95, p99] = [0.5, 0.95, 0.99].map(|q| percentile(&self.exact_ms, q));
        println!(
            "exact {label} p50/p95/p99 ms (nearest rank, n={n}): {p50:.6} / {p95:.6} / {p99:.6}"
        );
    }
}

/// The scripted route's measurement series (E3 — the project-review
/// frame-budget finding): FOUR distinct quantities the audit separates,
/// where the loop previously reported two.
///
/// - **poll-to-present** (`cpu` before): the frame's CPU work from the
///   poll through the present call's return, including Vulkan waits.
///   This series ENDS AT PRESENT — deliberately insensitive to
///   post-present work (the audit's demonstrated blind spot: a change
///   could make the populated route more expensive while this series
///   stayed flat).
/// - **post-present crowd work** (NEW): the crowd's locomotion tick
///   after the present call (plus the frame's tail bookkeeping) — the
///   work the poll-to-present series cannot see.
/// - **whole-iteration processing** (NEW): poll through the end of the
///   post-present crowd work, EXCLUDING the pacing sleep — the
///   iteration's true processing cost, distinct from the paced
///   interval, which can absorb post-present work inside its sleep.
/// - **paced interval** (`intervals` before): consecutive present
///   returns — includes the PREVIOUS frame's post-present work AND the
///   pacing sleep (their sum, not the parts).
///
/// GPU timestamp attribution is unchanged and separate: query results
/// belong to their submission slot (the `lag`-shifted window), never to
/// the frame that happens to drain them.
struct RouteSeries {
    poll_to_present: Distribution,
    post_present: Distribution,
    whole_iteration: Distribution,
    paced_interval: Distribution,
}

impl RouteSeries {
    fn new(frames: usize) -> Self {
        Self {
            poll_to_present: Distribution::new(frames),
            post_present: Distribution::new(frames),
            whole_iteration: Distribution::new(frames),
            paced_interval: Distribution::new(frames),
        }
    }

    /// Records one presented frame from the loop's own timestamps:
    /// `frame_start` (the poll begins), `present_end` (the present call
    /// returned — where the poll-to-present series stops), and
    /// `processing_end` (after the post-present crowd work — where the
    /// whole-iteration series stops), plus `previous_present` (the
    /// previous frame's `present_end`, the paced interval's origin).
    /// The pacing sleep is never inside the first three segments.
    fn record_frame(
        &mut self,
        frame_start: Instant,
        present_end: Instant,
        processing_end: Instant,
        previous_present: Instant,
    ) {
        let ms = |from: Instant, to: Instant| (to - from).as_secs_f64() * 1000.0;
        self.poll_to_present.record(ms(frame_start, present_end));
        self.post_present.record(ms(present_end, processing_end));
        self.whole_iteration.record(ms(frame_start, processing_end));
        self.paced_interval
            .record(ms(previous_present, present_end));
    }

    /// Prints the series report. The post-present line prints only in
    /// the populated route (the crowd exists only there); every line
    /// carries its exact sample count.
    fn report(&self, populated: bool) {
        self.poll_to_present
            .report("CPU frame work (poll through present, includes Vulkan waits)");
        if populated {
            self.post_present.report(
                "post-present crowd work (the locomotion tick after present — excluded from the poll-to-present line above)",
            );
        }
        self.whole_iteration.report(
            "whole-iteration processing (poll through the post-present crowd work, excludes pacing)",
        );
        self.paced_interval
            .report("frame interval (consecutive present returns, includes pacing)");
    }
}

// Read the OS process high-water mark once, after the final submission.
#[cfg(target_os = "linux")]
fn peak_resident_kib() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

#[cfg(windows)]
fn peak_resident_kib() -> Option<u64> {
    let query = format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id());
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &query])
        .output()
        .ok()?;
    let bytes: u64 = std::str::from_utf8(&out.stdout).ok()?.trim().parse().ok()?;
    Some(bytes / 1024)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn peak_resident_kib() -> Option<u64> {
    None
}

/// The demo's shadow-bias policy (documented per the API contract):
/// roughly two texel quanta of constant floor plus a slope term —
/// the corner scene's axis-aligned faces under the day/night lights
/// stay acne-free at the 1024² cascade while the peter-panning stays
/// under one texel on the ground (the equivalence gate's margins
/// measure both).
pub fn demo_bias() -> engine_renderer::shadows::ShadowBias {
    engine_renderer::shadows::ShadowBias {
        constant: 0.0015,
        slope_scale: 0.002,
    }
}

// The four-way union's arg arithmetic: each branch's run() stayed at
// or under clippy's 7 (the 6-E stack's 7 with the 6-E2 proxy-instanced
// flag; 6-F's 5); the UNION carries both feature axes and crosses to
// 8. The flat flag list is the CLI's own shape (one bool per demo
// mode, main.rs passes them straight through); grouping them into a
// config struct would restructure both packages' code inside a merge
// resolution — the render_frame precedent (vulkan.rs) is the allow.
// Era 1's free-look grows the list by ONE parameter (its options
// struct — the mode's two CLI fields grouped — not two flat flags),
// the sky layer by one bool, the day/night cycle by one Option, and
// the post chain by one bool (its own setting is data-free — the
// sticky renderer flag is the whole mode).
// The behavior spine adds one more flag; the union stays at 8 args.
// The rain layer adds one more parameter (weather mode) and Era 2
// package B part 3's audio flag one more bool.
// The DE-4 capture harness leg (rig-plan §2) adds one more Option
// (the fixed-frame capture list — the leg's own typed options).
#[allow(clippy::too_many_arguments)]
pub fn run(
    night: bool,
    fps: u32,
    present: PresentModePreference,
    validation: ValidationPreference,
    populated: bool,
    proxy_reference: bool,
    proxy_instanced: bool,
    shadows: bool,
    free_look: Option<FreeLookOptions>,
    sky: bool,
    day_night: Option<f32>,
    post: bool,
    wet: bool,
    behavior: bool,
    weather: Option<String>,
    ripple_decimation: Option<u32>,
    audio: bool,
    capture_frames: Option<Vec<u64>>,
) -> Result<(), String> {
    // THE ROUTE-MODE CONFLICT GUARD (the Ergo review's silent-skip
    // finding — the parse-time rule's programmatic twin): the capture
    // leg drives the SCRIPTED route's fixed frames, and the free-look
    // branch below RETURNS before the leg is ever constructed — so a
    // programmatic caller pairing the two would exit 0 with no digest
    // (a silent skip; only parse_corner guarded the argv shape). The
    // same typed refusal, same vocabulary, BEFORE any window or
    // workload exists — the pattern FrameCaptureLeg::new already
    // follows for the frame list itself.
    if capture_frames.is_some() && free_look.is_some() {
        return Err(
            "--capture-frames requires the scripted route (the capture leg drives the \
             scripted route's fixed frames; --free-look is the interactive camera and \
             has no fixed frames)"
                .into(),
        );
    }
    let mut app = ShellApp::new(ShellConfig {
        title: "One Corner of the City".into(),
        width: 1280,
        height: 720,
        target_fps: fps.max(1),
        driver: DriverPreference::Real,
    })?;
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            present_mode: present,
            validation,
            // P4 S6: the corner content is ATTACHED, not constructed
            // (the Corner preference is deleted) — the demo authors
            // its own description through the same public
            // attach_scene every consumer uses.
            demo_scene: DemoScenePreference::Omitted,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    let scene =
        crate::corner_scene::attach_corner_scene(&mut renderer).map_err(|e| e.to_string())?;
    let corner_bounds = crate::corner_scene::corner_bounds();
    debug_assert_eq!(
        scene.material_count, 3,
        "the corner table's three materials"
    );
    // THE RENDERING BRIDGE (Era 2 package A part 4): the populated
    // route's crowd is BEHAVIOR STATE — the locomotion population
    // (routes, states, mask) stepped per presented frame at the
    // deterministic clock, the instances and pose blocks re-evaluated
    // into RETAINED buffers (zero allocation after the first frame).
    // Presentation never enters the spine: presented frame k shows the
    // crowd after k batch ticks at DEMO_CLOCK_HZ (render-then-step —
    // frame 0 is the construction; the day/night cycle's own
    // deterministic-clock precedent).
    //
    // When behavior is on, the crowd holds the `Spine<CornerCrowdWorld>`
    // (constructed once: `corner_population_locomotion()` → the world
    // takes the states/present, the crowd keeps the routes; the 40
    // initial wake events armed at construction) and `step()` becomes
    // the composed tick: `spine.run_tick()` then `world.composed_tick(1/60)`
    // then the instance/pose re-packs (the states now live IN the world).
    // When weather is "rain", the crowd includes the warm-started rain layer.
    let mut crowd = populated.then(|| {
        if weather.as_ref().is_some_and(|w| w == "rain") {
            if let Some(decimation) = ripple_decimation {
                println!(
                    "rain layer: enabled (the emitter seed 0xDEADBEEF, policy rate=480/s) \
                     — WALK-TIME DENSITY: ripple decimation {decimation}:1 (the shipped \
                     policy is 320:1; this route's campaign and pins are the DIAGNOSTIC \
                     arm, not the shipped configuration)"
                );
            } else {
                println!("rain layer: enabled (the emitter seed 0xDEADBEEF, policy rate=480/s)");
            }
            if behavior {
                println!(
                    "behavior spine composed: 24 schedules, the commitment wakes drive the crowd"
                );
                let mut crowd = LocomotionCrowd::with_behavior();
                crowd.rain = Some(match ripple_decimation {
                    None => crate::corner_weather::RainLayer::new([-5.0, 1.7, 13.0]),
                    Some(decimation) => crate::corner_weather::RainLayer::with_ripple_policy(
                        [-5.0, 1.7, 13.0],
                        engine_core::ripple::RipplePolicy {
                            decimation,
                            ..crate::corner_weather::RIPPLE_POLICY
                        },
                        crate::corner_timing::demo_clock_dt().as_secs_f32(),
                    ),
                });
                crowd
            } else {
                LocomotionCrowd::with_rain(ripple_decimation)
            }
        } else if behavior {
            println!("behavior spine composed: 24 schedules, the commitment wakes drive the crowd");
            LocomotionCrowd::with_behavior()
        } else {
            LocomotionCrowd::new()
        }
    });

    // The submission mode, in evidence order: the per-object
    // reference (one draw per instance — the pre-6-E shape, the
    // before/after measurement mode), the direct 6-E instanced
    // submission (--proxy-instanced, the indirect path's A/B
    // partner), and — the populated route's DEFAULT since 6-E2 —
    // the indirect submission (one vkCmdDrawIndirect per kind, the
    // instance counts read from GPU memory; the mechanism the
    // deferred GPU-culling package builds on). The default exercises
    // the shipped mechanism at route scale; the renderer API's own
    // default remains the direct instanced mode (the 6-E contract).
    let proxy_mode = if proxy_reference {
        ProxyDrawMode::PerInstance
    } else if proxy_instanced {
        ProxyDrawMode::Instanced
    } else {
        ProxyDrawMode::Indirect
    };
    renderer.set_proxy_draw_mode(proxy_mode);
    // Era 1 packages 6/7/3 — THE PER-FRAME SUBMISSION STATE (P4 S6:
    // the sticky setters are deleted; the submission's scene half
    // carries the post/wet/sky declaration on every frame, the S1g
    // gate's byte-equality proof applied to the demo route). The
    // flags below are the demo's own mode state, read at each
    // submission exactly where the stickies used to sit.
    // Era 1 package 6: the post chain (the HDR render-target chain
    // + the bloom mips + the ACES composite, post.rs's equations
    // through the real render path). Composes with EVERY corner
    // flag (the sky's disc is the bloom feeder the gate pins).
    if wet {
        println!(
            "wet ground: the planar reflection (the mirrored scene about y={}, the ground \
             re-drawn Schlick-blended, r0 {})",
            engine_renderer::lit_scene::GROUND_Y,
            engine_renderer::planar::REFLECTION_R0
        );
    }
    if post {
        println!(
            "post: the HDR chain (R16G16B16A16_SFLOAT scene target -> 1/{} bloom mips -> the \
             ACES composite, bloom strength {})",
            engine_renderer::post::BLOOM_DOWNSAMPLE,
            engine_renderer::post::BLOOM_STRENGTH
        );
    }
    // Era 1 package 3: the sky layer, driven from atmosphere_at's
    // palettes (the endpoints are BIT-EQUAL to the day/night
    // presets — the pinned special case; the day/night cycle
    // package advances t continuously). The disc rides the SAME
    // direction as the light (the sun by day, the moon by night).
    // `sky_frame` is the per-frame declaration the submissions
    // carry (None keeps the skyless byte-identical path).
    let mut sky_frame: Option<engine_renderer::SkyFrame> = None;
    if sky {
        let atmosphere = engine_renderer::sky::atmosphere_at(if night { 1.0 } else { 0.0 });
        sky_frame = Some(engine_renderer::SkyFrame {
            palette: atmosphere.sky,
            disc_dir: atmosphere.disc_dir,
        });
        println!(
            "sky: the atmosphere_at {} palette behind the scene (horizon {:?}, zenith {:?}, the disc at {:?})",
            if night { "night" } else { "day" },
            atmosphere.sky.horizon,
            atmosphere.sky.zenith,
            atmosphere.disc_dir
        );
    }
    // Era 1 package 4: the day/night cycle drives the atmosphere
    // (the light AND the sky) from the day endpoint — a static
    // --night start alongside it is contradictory, refused upfront.
    if night && day_night.is_some() {
        return Err(
            "--night and --day-night together is contradictory (the cycle drives the preset from day)"
                .into(),
        );
    }
    let stats = renderer.stats();
    let size = stats.extent;
    let preset = if night { "night" } else { "day" };
    println!(
        "One Corner of the City | {preset} | {} | Vulkan {} | {}x{} native | {} | present={} | fps={} (0=uncapped) | validation={} | debug_assertions={}",
        stats.gpu_name,
        stats.api_version,
        size.0,
        size.1,
        stats.surface_format,
        stats.present_mode,
        fps,
        stats.validation_active,
        cfg!(debug_assertions)
    );
    if let Some(crowd) = &crowd {
        let mode_label = match proxy_mode {
            ProxyDrawMode::PerInstance => "per-object reference mode",
            ProxyDrawMode::Instanced => "instanced mode",
            ProxyDrawMode::Indirect => "indirect mode",
        };
        let walking = crowd.states.iter().filter(|s| s.speed > 0.0).count();
        println!(
            "animated population: {walking} walking, {} standing (the {} s walk cycle, per-NPC \
             speed and phase draws on the corner's walking lanes; presented frame k shows the \
             crowd after k ticks at the {} Hz reference)",
            crowd.states.len() - walking,
            crate::corner_population::WALK_STRIDE_SECONDS,
            crate::corner_population::DEMO_CLOCK_HZ
        );
        if crowd.spine.is_some() {
            println!(
                "behavior spine composed: 24 schedules, the commitment wakes drive the crowd \
                 (the exit summary carries the counts)"
            );
        }
        println!(
            "proxy population: {} instances ({} npc + {} vehicle), {} draw calls per frame ({})",
            crowd.instances.len() + crowd.vehicles.len(),
            crowd.instances.len(),
            crowd.vehicles.len(),
            if proxy_reference {
                (crowd.instances.len() + crowd.vehicles.len()) as u32
            } else {
                u32::from(!crowd.instances.is_empty()) + u32::from(!crowd.vehicles.is_empty())
            },
            mode_label
        );
    }
    if validation == ValidationPreference::On && !stats.validation_active {
        return Err("requested validation layer is unavailable".into());
    }
    if shadows {
        let bias = demo_bias();
        println!(
            "directional shadows: one cascade ({} texels), bias constant {:.4} / slope {:.4}",
            engine_renderer::shadows::SHADOW_MAP_EXTENT,
            bias.constant,
            bias.slope_scale
        );
    }
    let aspect = size.0 as f32 / size.1 as f32;
    let mut light = if night { night_preset() } else { day_preset() };
    let bias = demo_bias();
    let pace = (fps > 0).then(|| Duration::from_secs_f64(1. / f64::from(fps)));
    // Era 1 package 4: the day/night cycle's banner (the wiring
    // below advances the atmosphere — the light AND the sky layer,
    // which the cycle implies — with each loop's own demo clock).
    if let Some(period) = day_night {
        println!(
            "day/night cycle: {period}s period (the atmosphere advances with the demo clock; \
             the sky and the lit scene ride the same atmosphere_at frame)"
        );
    }
    // Era 1's free-look: the interactive eyeball camera returns its
    // own presentation-only summary; the scripted measurement route
    // below is untouched (its series print only when the mode is off).
    if let Some(options) = free_look {
        return run_free_look(
            &mut app,
            &mut renderer,
            crowd.as_mut(),
            shadows,
            light,
            bias,
            corner_bounds,
            day_night,
            night,
            sky_frame,
            post,
            wet,
            options,
            pace,
            audio,
        );
    }
    // The DE-4 capture harness leg (rig-plan §2): the fixed-frame
    // capture request/publication/digest leg over the SCRIPTED route.
    // The --free-look combination is refused at parse time (the leg
    // drives the scripted route's fixed frames; the interactive camera
    // has none) — the scripted route's own frame numbering (the loop
    // index, the route's diagnostics' own numbering) is the leg's
    // frame numbering.
    let mut capture_leg = match capture_frames {
        Some(frames) => {
            let leg = FrameCaptureLeg::new(frames)?;
            println!(
                "capture leg: frames {} (the request arms the frame AFTER each listed \
                 frame's submission; the digest covers the captured texel bytes; a \
                 refusal or an unfulfilled slot fails the run)",
                leg.frames_label()
            );
            Some(leg)
        }
        None => None,
    };
    let mut poses = route_poses().peekable();
    let count = poses.len();
    let mut pose = *poses.peek().unwrap();
    let measured = WARMUP..WARMUP + count;
    let lag = FRAMES_IN_FLIGHT as usize;
    // E3: the route's measurement series — poll-to-present, the
    // post-present crowd work, whole-iteration processing, and the
    // paced present-to-present interval (see [`RouteSeries`]: four
    // distinct quantities, exact sample counts).
    let mut series = RouteSeries::new(count);
    let mut gpu = Distribution::new(count);
    let mut previous = Instant::now();

    let mut input = engine_shell::InputSnapshot::default();
    for i in 0..measured.end + lag {
        let frame_start = Instant::now();
        app.frame_into(&mut input);
        if input.quit_requested || input.minimized || app.window().size_in_pixels() != size {
            return Err("route interrupted by close, minimize or resize".into());
        }
        if measured.contains(&i) {
            pose = poses.next().unwrap();
        }
        // Era 1 package 4: the atmosphere advances with the demo
        // clock — the presented-frame count at the route's own
        // reference 60 Hz cadence (deterministic: frame k always
        // shows cycle position t_k; the measurement series are
        // untouched — the same submission work per frame).
        if let Some(period) = day_night {
            let atmosphere = engine_renderer::sky::atmosphere_at(
                engine_renderer::sky::cycle_position(i as f32 / 60.0, period),
            );
            light = atmosphere.light;
            sky_frame = Some(engine_renderer::SkyFrame {
                palette: atmosphere.sky,
                disc_dir: atmosphere.disc_dir,
            });
        }
        // THE RAIN UPDATE PRECEDES THE SUBMISSION (the audit's
        // finding 18 corrective — rain and rings present from ONE
        // completed tick): the layer advances its emitter and
        // ripple field one tick with THIS frame's camera (the pose
        // below is the same pose the view matrix renders), then
        // packs the post-tick instances with this frame's yaw and
        // atmosphere. The crowd's own locomotion tick stays
        // render-then-step below (the two disciplines are
        // deliberately different: the crowd's k-ticks-per-frame
        // contract predates the rain; the rain's contract is the
        // single completed tick). For the scripted route the camera
        // yaw is derived from the route's waypoint (the SAME
        // expression the view matrix uses — never re-derived
        // differently); the tint rides the day/night CYCLE position
        // when the cycle is active (the same t the atmosphere above
        // consumed — the rain darkens with the sky), else the
        // static preset (night included — the route distinguishes
        // it the same way the light preset does).
        if let Some(crowd) = crowd.as_mut() {
            let offset = std::array::from_fn(|j| pose.look_at[j] - pose.position[j]);
            let (yaw, _pitch) = crate::corner_demo::waypoint_orientation(offset);
            let rain_t = day_night
                .map(|period| engine_renderer::sky::cycle_position(i as f32 / 60.0, period))
                .unwrap_or(if night { 1.0 } else { 0.0 });
            crowd.update_rain(pose.position, yaw, rain_t, DEMO_CLOCK_DT_F32);
        }
        // The rain-ripple field (Era-2 package C recursive item 1):
        // the JUST-COMPLETED tick's field rides THIS frame's wet
        // declaration — frame i renders the ripple field and the
        // rain instances of the SAME tick (the finding-18
        // corrective; a dry session declares wet with no ripple —
        // the empty uniform, the wet path's Era-1 byte-identity).
        // The field state itself is deterministic sim state (the
        // campaign digest pins it) — the submission only packs it
        // into the frame's uniform (P4 S6: the deleted
        // set_ripple_field sticky's per-frame call site, now the
        // WetFrame's field exactly where the frame is declared).
        let wet_frame = wet.then(|| engine_renderer::WetFrame {
            ripple: crowd
                .as_ref()
                .and_then(|c| c.rain.as_ref().map(|r| r.ripple_field())),
        });
        // The per-frame population: the crowd's CURRENT state (frame i
        // shows the crowd after i ticks — the render-then-step
        // discipline for the NPCs; the rain instances inside are the
        // just-completed tick's pack from the update above).
        let frame_population = crowd.as_ref().map(|crowd| crowd.population());
        let matrix = view_projection(pose, aspect);
        // Submission selection: the four-way union
        // (--populated --shadows together is the Era-2 stage 4b path)
        // — ONE entry point since P4 S6 (the four former
        // render_corner* routes are this submission's
        // shadows/population fields; the S1g gate proved the
        // mapping byte-identical before the routes were deleted).
        let frame = renderer
            .submit_frame(corner_submission(
                &matrix,
                pose.position,
                light,
                shadows.then_some(bias),
                corner_bounds,
                frame_population,
                sky_frame,
                post,
                wet_frame,
                size,
            ))
            .map_err(|e| e.to_string())?;
        let end = Instant::now();
        if !frame.presented || frame.recreated || frame.suboptimal {
            return Err(format!(
                "route presentation interrupted at submission {i}: {frame:?}"
            ));
        }
        if populated && frame.geometry.proxy_draw_calls == 0 {
            return Err("populated route drew no proxy calls".into());
        }
        // THE CAPTURE LEG (rig-plan §2 — after the submission, the
        // spec's handshake shape): poll the outstanding slot, then
        // request the listed slot whose frame is this frame. The
        // digest/refusal rows print from the leg itself (the one
        // source of the output format, shared with the census side).
        // SURFACE CONDITION (the Ergo review's ruling — do NOT opt
        // into Unclipped): the swapchain surface stays the DEFAULT
        // Clipped (D-G1-2), so the L-B digest is CONDITIONAL on an
        // EXPOSED, UNOCCLUDED WINDOW — the capture copies the image
        // the display receives, and a clipped or occluded surface is
        // not the presented content. Unclipped is rejected: it needs
        // the route to tolerate a one-time swapchain recreation (a
        // behavior dependency this proof avoids); the rig protocol
        // already controls window state and MUST record it in the
        // environment manifest (rig-plan §3's manifest-first
        // discipline).
        if let Some(leg) = capture_leg.as_mut() {
            leg.drive_frame(&mut renderer, i as u64)?;
        }
        // THE CROWD'S TICK (render-then-step): the submission above
        // presented frame i; the crowd advances ONE tick per
        // presented frame at the reference 60 Hz cadence (the
        // k-th presented frame shows the crowd after k ticks — no
        // accumulator on this route; the free-look loop's bounded
        // catch-up is its own presentation mode). The rain layer's
        // own tick moved ABOVE the submission (finding 18); only
        // the locomotion batch steps here.
        if let Some(crowd) = crowd.as_mut() {
            crowd.step(DEMO_CLOCK_DT_F32);
        }
        // E3: the post-present boundary — everything above the present
        // call (the crowd's locomotion tick) lands in its own series
        // and inside whole-iteration processing, never inside the
        // poll-to-present CPU number.
        let processing_end = Instant::now();
        if measured.contains(&i) {
            series.record_frame(frame_start, end, processing_end, previous);
        }
        // Query results belong to the previous submission in this slot.
        // Hold the exit pose for two drain submissions outside the CPU capture.
        if (measured.start + lag..measured.end + lag).contains(&i)
            && let Some(ms) = frame.gpu_render_ms
        {
            gpu.record(ms);
        }
        previous = end;
        if let Some(period) = pace {
            pace_until(frame_start + period);
        }
    }
    // THE CAPTURE LEG's route-end completeness gate (the spec: an
    // unfulfilled request at route end is a NON-ZERO exit) — before
    // the route's own summary lines, so a failed leg never rides a
    // successful-looking exit.
    if let Some(leg) = capture_leg.as_ref() {
        leg.finish()?;
    }
    if renderer.stats().gpu_timestamps_supported && gpu.exact_ms.len() != count {
        return Err(format!(
            "incomplete GPU timestamp capture: {} of {count}",
            gpu.exact_ms.len()
        ));
    }
    let stats = renderer.stats();
    if stats.validation_errors > 0 {
        return Err(format!(
            "{} validation errors: {:?}",
            stats.validation_errors, stats.recent_validation
        ));
    }
    println!(
        "{WARMUP} warmup + {count} route frames + {lag} timestamp drain; validation warnings/errors {}/{}",
        stats.validation_warnings, stats.validation_errors
    );
    if let Some(crowd) = &crowd
        && let Some(spine) = &crowd.spine
    {
        let world = spine.world();
        println!(
            "behavior spine composed: {} wake executions, {} arrivals over the route (exit); \
             behavior stream: {} entries folded to digest {} (rolling — the running demo \
             retains no per-entry history, the bounded record finding 5 asked for); \
             crossing-guard settles {}, phase clamps {} (zero on the authored table — \
             nonzero is an authoring defect)",
            world.wake_executions,
            world.arrivals,
            world.stream_entries,
            world.stream_digest,
            world.guard_settles,
            world.phase_clamps
        );
    }
    // Rain layer exit summary (if enabled).
    if let Some(crowd) = &crowd {
        if let Some(summary) = crowd.rain_exit_summary() {
            println!("{}", summary);
        }
        if let Some(summary) = crowd.ripple_exit_summary() {
            println!("{}", summary);
        }
        if let Some(digest) = crowd.rain_fold_state() {
            println!("rain digest: {}", digest);
        }
        if let Some(digest) = crowd.ripple_fold_state() {
            println!("ripple digest: {}", digest);
        }
    }
    let peak = peak_resident_kib().map_or_else(|| "unavailable".into(), |v| format!("{v} KiB"));
    // E3: the four separated series (the post-present line prints only
    // in the populated route); the GPU series keeps its submission-slot
    // attribution below.
    series.report(populated);
    gpu.report("GPU render pass");
    println!(
        "peak process resident memory: {peak}; Vulkan allocations: {:?}",
        renderer.allocations()
    );
    Ok(())
}

// ------------------------------------------------------- the DE-4 capture harness leg
// THE HARNESS GAP (rig-plan §2, wave-e5-evidence/depelim-e5-de4-rig-plan-draft.md):
// the frame-capture API (request_frame_capture / take_frame_capture /
// CapturedFrame) had NO rig consumer — no route ever requested a frame
// capture, so the DE-4 ruling's "capture-publication byte-equality
// proofs" had nothing to hash. This leg is that consumer: the scripted
// corner route's fixed-frame capture request/publication/digest leg,
// composed identically into the census maximal route (the "composed"
// half of the proof). The E-5 lead committed (2026-12-08) to the
// capture API's public shape staying byte-stable through the whole
// migration arc, so the leg builds directly against it.
//
// THE HANDSHAKE (the spec's exact shape): at each listed frame, AFTER
// the frame's submission, request_frame_capture() arms the NEXT
// recorded frame; the copy publishes when the queue accepts the
// recording command buffer; take_frame_capture() is polled on later
// frames until the published capture arrives (the take waits the
// recording slot's fence — bounded by the renderer's WAIT_TIMEOUT_NS).
// The digest covers the captured texel bytes in their FIXED readback
// order — tightly packed rows, top row first, one pixel per 4 bytes in
// the swapchain's channel order (CapturedFrame's own contract): the
// bytes are hashed exactly as returned, nothing else. Identical inputs
// produce identical bytes, hence identical digests (the determinism
// pillar's proof surface).
//
// THE REFUSAL DISCIPLINE: every refusal/drop prints
// `capture refusal f<N>: <typed error>` — never a silent skip — and an
// unfulfilled request at route end is a NON-ZERO exit (finish()). A
// refused slot produces no digest, so it fails the run exactly like an
// unfulfilled one: the DE-4 proof needs a digest per listed frame.

/// The capture leg's three-call surface on a capture source — the
/// renderer's public capture API (request / take / last-refusal),
/// shaped so the headless witness battery scripts every outcome
/// (refusal, record-time drop, late publication) without a device.
/// The production impl delegates straight to [`Renderer`]; the trait
/// exists for the witnesses' device substitute, never as a defensive
/// layer over the API (the E-5 lead's byte-stability commitment
/// makes the direct surface safe to build on).
pub(crate) trait CaptureSource {
    /// One request attempt: the single-flight policy refuses while an
    /// earlier capture is pending or ready (`CaptureOutstanding`).
    fn capture_request(&mut self) -> Result<(), RendererError>;
    /// One poll of the publication handshake: `Ok(None)` while the
    /// recorded copy has not published yet.
    fn capture_take(&mut self) -> Result<Option<CapturedFrame>, RendererError>;
    /// The most recent capture refusal or drop — the record-time drop
    /// channel (the typed reason a pending request never published).
    fn capture_last_refusal(&mut self) -> Option<RendererError>;
}

impl CaptureSource for Renderer {
    fn capture_request(&mut self) -> Result<(), RendererError> {
        self.request_frame_capture()
    }
    fn capture_take(&mut self) -> Result<Option<CapturedFrame>, RendererError> {
        self.take_frame_capture()
    }
    fn capture_last_refusal(&mut self) -> Option<RendererError> {
        self.last_capture_refusal().cloned()
    }
}

/// One slot's outcome in the frame list (the single-flight slot
/// table's state, in argv order).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlotState {
    /// Not yet requested — the listed frame has not arrived in the
    /// route (the frame number is beyond the route's driven frames).
    Pending,
    /// Requested; awaiting the publication handshake.
    Requested,
    /// Published and taken; the digest and frame rows printed.
    Fulfilled,
    /// Refused at request time, dropped at record time, or otherwise
    /// failed without a digest — the refusal row printed at the
    /// failure site; [`FrameCaptureLeg::finish`] fails the run.
    Refused,
}

/// The frame-list contract check (the slot table's keys): non-empty,
/// strictly ascending — the slots are consumed AS THE ROUTE PROGRESSES,
/// so a repeated or descending frame is a contract violation (the
/// single-flight policy forbids re-requesting a missed slot's frame
/// later). ONE authoritative implementation — the argv parser refuses
/// early with it (before any window or workload exists), and every
/// programmatic construction path passes through it too.
fn checked_capture_frames(frames: &[u64]) -> Result<(), String> {
    if frames.is_empty() {
        return Err("--capture-frames requires at least one frame number".into());
    }
    for window in frames.windows(2) {
        if window[0] >= window[1] {
            return Err(format!(
                "--capture-frames requires the frame numbers in strictly ascending \
                 order (the capture slots are consumed as the route progresses; got {} \
                 then {})",
                window[0], window[1]
            ));
        }
    }
    Ok(())
}

/// The `--capture-frames` argv value parser: the comma-separated
/// fixed-frame list (the rig-plan §2 shape, e.g. `61,301,601`). The
/// frame numbers are the ROUTE LOOP's own frame indices — the same
/// numbering the route's own diagnostics use ("route presentation
/// interrupted at submission {i}") — 0-based, warmup included. Every
/// malformed spelling is refused loudly (the E11 discipline): empty
/// list, empty segment, non-numeric segment, repeated or descending
/// frame.
pub fn parse_capture_frames(value: &str) -> Result<Vec<u64>, String> {
    let mut frames = Vec::new();
    for (index, segment) in value.split(',').enumerate() {
        let frame = segment.parse::<u64>().map_err(|_| {
            format!(
                "--capture-frames requires a comma-separated list of frame numbers \
                 (segment {} \"{}\" is not one)",
                index + 1,
                segment
            )
        })?;
        frames.push(frame);
    }
    checked_capture_frames(&frames)?;
    Ok(frames)
}

/// The DE-4 capture harness leg: the fixed-frame capture
/// request/publication/digest state machine, driven by the route's
/// frame loop AFTER each frame's submission (the spec's handshake
/// shape) and gated at route end ([`FrameCaptureLeg::finish`]).
pub(crate) struct FrameCaptureLeg {
    /// The listed fixed route frames, argv order preserved (the
    /// construction contract: non-empty, strictly ascending —
    /// [`checked_capture_frames`]).
    frames: Vec<u64>,
    /// The next slot index to request.
    next: usize,
    /// The outstanding slot's index (None when idle — the leg requests
    /// only while idle, so the renderer's single-flight policy never
    /// fires from this leg's own sequencing).
    outstanding: Option<usize>,
    /// The per-slot outcomes, parallel to `frames`.
    states: Vec<SlotState>,
}

impl FrameCaptureLeg {
    /// Constructs the leg from a parsed frame list (the contract:
    /// non-empty, strictly ascending — re-checked here so every
    /// construction path, argv or programmatic, carries the typed
    /// refusal).
    pub(crate) fn new(frames: Vec<u64>) -> Result<Self, String> {
        checked_capture_frames(&frames)?;
        let states = vec![SlotState::Pending; frames.len()];
        Ok(Self {
            frames,
            next: 0,
            outstanding: None,
            states,
        })
    }

    /// The frame list as printed (the resolved-settings banner).
    pub(crate) fn frames_label(&self) -> String {
        self.frames
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Drives ONE route frame AFTER its submission: poll the
    /// outstanding slot first (the publication may have landed this
    /// very frame — the poll-before-request order is what keeps
    /// adjacent listed frames collision-free), then request the
    /// listed slot whose frame number equals this frame's. A take
    /// error is a route failure (the fence wait or the device
    /// refused — the route's own error discipline), never a silent
    /// skip.
    pub(crate) fn drive_frame(
        &mut self,
        source: &mut impl CaptureSource,
        frame: u64,
    ) -> Result<(), String> {
        // The publication handshake's poll arm.
        if let Some(slot) = self.outstanding {
            let slot_frame = self.frames[slot];
            match source.capture_take() {
                Ok(Some(captured)) => {
                    println!("{}", digest_line(slot_frame, &captured));
                    println!("{}", frame_line(slot_frame, &captured));
                    self.states[slot] = SlotState::Fulfilled;
                    self.outstanding = None;
                }
                Ok(None) => {
                    // The record-time drop channel: the swapchain
                    // changed between the capture preparation and the
                    // recording, and the renderer consumed the request
                    // with a typed refusal recorded. The leg is this
                    // route's sole capture consumer and its request
                    // cleared the refusal channel on acceptance, so a
                    // refusal visible here is THIS slot's drop —
                    // surface it and stop polling a dead request.
                    if let Some(refusal) = source.capture_last_refusal() {
                        println!("{}", refusal_line(slot_frame, &refusal.to_string()));
                        self.states[slot] = SlotState::Refused;
                        self.outstanding = None;
                    }
                }
                Err(error) => {
                    return Err(format!("capture take for f{slot_frame} failed: {error}"));
                }
            }
        }
        // The request arm: the listed slot whose frame is this frame.
        if self.next < self.frames.len() && self.frames[self.next] == frame {
            let slot = self.next;
            self.next += 1;
            match source.capture_request() {
                Ok(()) => {
                    self.states[slot] = SlotState::Requested;
                    self.outstanding = Some(slot);
                }
                Err(error) => {
                    println!("{}", refusal_line(frame, &error.to_string()));
                    self.states[slot] = SlotState::Refused;
                }
            }
        }
        Ok(())
    }

    /// The route-end completeness gate (the spec: an unfulfilled
    /// request at route end is a NON-ZERO exit). Every slot must have
    /// published and been taken; a refused slot (the typed refusal
    /// row already printed at its failure site) and an unfulfilled one
    /// BOTH fail the run — the DE-4 proof needs a digest per listed
    /// frame, and a missing digest is never a silent skip.
    pub(crate) fn finish(&self) -> Result<(), String> {
        let mut failures = Vec::new();
        for (slot, state) in self.states.iter().enumerate() {
            let frame = self.frames[slot];
            match state {
                SlotState::Fulfilled => {}
                SlotState::Refused => failures.push(format!("f{frame}: refused (no digest)")),
                SlotState::Requested => {
                    let reason = "the request never published (the route ended before the \
                                    handshake completed)";
                    println!("{}", refusal_line(frame, reason));
                    failures.push(format!("f{frame}: unfulfilled"));
                }
                SlotState::Pending => {
                    let reason = "the listed frame never arrived in the route (the frame \
                                    number is beyond the route's driven frames)";
                    println!("{}", refusal_line(frame, reason));
                    failures.push(format!("f{frame}: unfulfilled"));
                }
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "capture leg incomplete ({} of {} slots produced no digest): {}",
                failures.len(),
                self.frames.len(),
                failures.join("; ")
            ))
        }
    }
}

/// The digest row: the SHA-256 (engine-core's hand-rolled primitive —
/// the dependency-free pillar; no new dependency) over the captured
/// texel bytes EXACTLY as returned — the fixed readback order, nothing
/// else. Known-answer pinned in the witness battery (the "abc"
/// vector), so the harness's own usage is witnessed, not just the
/// primitive.
fn digest_line(frame: u64, captured: &CapturedFrame) -> String {
    let digest = engine_core::sha256::digest(&captured.bytes);
    let mut hex = String::with_capacity(64);
    for byte in &digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    format!("capture digest f{frame}: {hex}")
}

/// The capture's identity row: the extent and channel order the digest
/// covers (the CapturedFrame's width/height/format).
fn frame_line(frame: u64, captured: &CapturedFrame) -> String {
    format!(
        "capture frame f{frame}: {}x{} {:?} {} bytes",
        captured.width,
        captured.height,
        captured.format,
        captured.bytes.len()
    )
}

/// The refusal/drop row — never a silent skip.
fn refusal_line(frame: u64, reason: &str) -> String {
    format!("capture refusal f{frame}: {reason}")
}

/// The free-look loop (Era 1 package 1): the SAME renderer
/// submission selection as the scripted route (plain / populated /
/// shadowed), driven by the interactive camera instead of the route
/// iterator. PRESENTATION-ONLY by construction: no timing
/// distribution is recorded and no percentile series prints — the
/// camera state (position/yaw/pitch, dt-scaled input) never touches
/// a fingerprint or a measured claim. The exit summary carries the
/// correctness lines only (presented count, validation, the
/// warmed-allocation constancy when the session never recreated).
#[allow(clippy::too_many_arguments)]
fn run_free_look(
    app: &mut ShellApp,
    renderer: &mut Renderer,
    mut crowd: Option<&mut LocomotionCrowd>,
    shadows: bool,
    mut light: LightParams,
    bias: engine_renderer::shadows::ShadowBias,
    corner_bounds: engine_renderer::SceneBounds,
    day_night: Option<f32>,
    night: bool,
    mut sky_frame: Option<engine_renderer::SkyFrame>,
    post: bool,
    wet: bool,
    options: FreeLookOptions,
    pace: Option<Duration>,
    audio: bool,
) -> Result<(), String> {
    // Relative mouse capture is the mouse-look contract: the shell
    // collects deltas only while captured (and clears them on focus
    // loss — its own anti-stuck discipline covers this camera too).
    app.set_relative_mouse(true);
    println!(
        "free-look: presentation only — WASD move · mouse look · R/F up/down · Shift sprint · Esc quit; \
         starts on the route's entry waypoint, clamped to the scene's world AABB; \
         no measurement series (the scripted route's print without --free-look)"
    );
    // Era 2 package B part 3: the SDL3 audio device layer behind the
    // walking crowd. LAZY (constructed here, on first audio use —
    // never at startup) and DEGRADING: the typed [`AudioError`]
    // refusals are printed silence, never an error — the frame path
    // continues without sound (audio is never a prerequisite; the
    // shell's dummy-driver precedent).
    let mut audio_device: Option<AudioDevice> = if audio {
        match AudioDevice::try_new(app.platform()) {
            Ok(device) => {
                println!(
                    "audio: device opened ({} / {})",
                    device.driver(),
                    device.device_name()
                );
                Some(device)
            }
            Err(AudioError::NoDevice) => {
                println!("audio: no device (typed silence — the frame path continues)");
                None
            }
            Err(AudioError::StreamOpen(reason)) => {
                println!(
                    "audio: the stream refused to open ({reason}) — typed silence, \
                     the frame path continues"
                );
                None
            }
        }
    } else {
        None
    };
    // The per-NPC committed-phase tracker (finding 10's corrective —
    // see `project_footstep_observations`): `last_phases[i]` carries
    // NPC i's committed `stride_phase` as of the previous observed
    // frame, `f32::NAN` before the first observation (the priming
    // frame). It is NEVER reset on a standing frame — the committed
    // phase itself freezes when the NPC stands (`npc_locomotion`
    // step 9 runs only at speed > 0, and the behavior seam's
    // stand→resume keeps the phase exactly), so two walkers that
    // stop and restart on the same tick resume from their OWN
    // frozen phases and can never re-synchronize. The rig-walk
    // corrective's anti-lockstep property survives the same way:
    // `start_route` draws each walker's initial phase from its own
    // seed, so the 24 walkers' contacts spread across the cadence
    // without any presentation-side offset. PRESENTATION-SIDE TIMING
    // outside the contract (the audio map's constraint 1.1: "the
    // audible rendering is outside the contract") — this array never
    // enters the spine, a fingerprint, or a measured claim.
    let mut last_phases: [f32; 24] = [f32::NAN; 24];
    // The observation/trigger buffers, retained across frames (zero
    // allocation after the first audio frame — the crowd's own
    // retained-buffer discipline).
    let mut observations: Vec<ActivityObservation> = Vec::new();
    let mut triggers: Vec<SoundTrigger> = Vec::new();
    let mut camera = FreeLookCamera::at_waypoint(camera_route()[0]);
    let mut timing = FrameTiming::new();
    // The crowd's fixed-timestep accumulator (SLICE-06's doc-truth
    // move: THIS local — never a crowd field — drives the
    // simulation steps): accumulates presented-frame sim time and
    // drives the world (crowd, rain, day/night) at exactly 1/60 per
    // tick, with bounded catch-up and visible drop accounting beyond
    // the cap (the coherent shares extracted per frame below).
    let mut sim_accumulator = FixedTimestepAccumulator::new();
    let mut presented: u64 = 0;
    // The standing warmed-allocations gate: snapshot after the
    // route's own warmup count, assert at exit when no swapchain
    // recreation intervened (a resize legitimately reallocates; the
    // no-recreation regime — the offscreen smoke's own — is the
    // gated one, and a resized session prints instead of asserting).
    let mut warm: Option<AllocationStats> = None;
    let mut snapshot = engine_shell::InputSnapshot::default();
    loop {
        let frame_start = Instant::now();
        app.frame_into(&mut snapshot);
        if snapshot.quit_requested || snapshot.keys_pressed.contains(&Keycode::Escape) {
            break;
        }
        // Frame-boundary timing: the camera step uses the capped
        // frame delta (FrameTiming's 100 ms cap — a post-stall frame
        // never teleports the view). The accumulator collects sim
        // time and drives the crowd/rain/day/night clocks per tick
        // at exactly 1/60 per tick.
        let split = timing.begin_frame(frame_start, !snapshot.window_minimized);
        if snapshot.window_minimized {
            // The campaign clock never silently pauses (the
            // no-silent-discard rule): minimized time ACCRUES in the
            // accumulator — the world catches up, bounded by the cap,
            // on the next presented frame.
            sim_accumulator.accrue(split.sim_advance);
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        // ONE accumulator feed per frame: the world (crowd, rain,
        // day/night) advances in coherent 1/60 ticks off the SAME
        // accumulated wall time, with bounded catch-up (the cap) and
        // visible drop accounting beyond it. R04's COHERENT SHARES:
        // the crowd and the weather consume the SAME extracted ticks
        // on every frame that attempts presentation — the weather
        // pre-submission (finding 18's order), the crowd after the
        // attempt, presented or deferred alike (see
        // `CoherentTickShares` and the deferred branch below).
        let shares = sim_accumulator.advance_coherent(split.sim_advance);
        // Era 1 package 4: the free-look clock drives the cycle from
        // the CUMULATIVE tick count (the session's total advanced
        // ticks × the fixed dt — a monotone cycle position, never a
        // per-frame reset). The cycle advances the atmosphere — the
        // light AND the sky layer.
        let cycle_t = day_night.map(|period| {
            engine_renderer::sky::cycle_position(
                sim_accumulator.ticks_advanced() as f32 * DEMO_CLOCK_DT_F32,
                period,
            )
        });
        if let Some(t) = cycle_t {
            let atmosphere = engine_renderer::sky::atmosphere_at(t);
            light = atmosphere.light;
            sky_frame = Some(engine_renderer::SkyFrame {
                palette: atmosphere.sky,
                disc_dir: atmosphere.disc_dir,
            });
        }
        // THE RAIN UPDATE PRECEDES THE SUBMISSION (the audit's
        // finding 18 corrective — rain and rings present from ONE
        // completed tick): per-tick with the camera's CURRENT yaw and
        // the cycle's current tint, the same `shares.weather` ticks
        // the crowd steps on below (one clock, all three subsystems).
        if let Some(crowd) = crowd.as_mut() {
            let rain_t = cycle_t.unwrap_or(if night { 1.0 } else { 0.0 });
            consume_weather_ticks(crowd, camera.position, camera.yaw, rain_t, shares.weather);
        }
        let vertical = i8::from(app.is_held(Keycode::R)) - i8::from(app.is_held(Keycode::F));
        let sprint = app.is_held(Keycode::LShift);
        camera.step(
            snapshot.look_delta,
            snapshot.move_forward,
            snapshot.move_strafe,
            vertical,
            sprint,
            split
                .camera_dt
                .map(|delta| delta.as_secs_f32())
                .unwrap_or_default(),
        );
        // The live window size: free-look TOLERATES resize (the
        // renderer's recreation path is exercised by it, never an
        // error — the scripted route refuses resize because it
        // invalidates the fixed-cadence measurement, and this mode
        // claims nothing).
        let size = app.window().size_in_pixels();
        let aspect = if size.1 == 0 {
            16. / 9.
        } else {
            size.0 as f32 / size.1 as f32
        };
        // The rain update ran ABOVE (per-tick, before the submission)
        // — the frame renders the ripple field and the rain instances
        // of the SAME tick. free-look does not carry the `wet` flag
        // through the loop — the demo's own mode flag IS the state
        // (passed in from run(), where the CLI set it; reading it is
        // exact). The field state itself is deterministic sim state
        // (the campaign digest pins it) — the submission only packs
        // it into the frame's uniform (P4 S6: the deleted
        // set_ripple_field sticky's per-frame call site).
        let wet_frame = wet.then(|| engine_renderer::WetFrame {
            ripple: crowd
                .as_ref()
                .and_then(|c| c.rain.as_ref().map(|r| r.ripple_field())),
        });
        // The crowd's CURRENT state (presentation-only determinism:
        // presented frame k shows the crowd after k ticks — the
        // render-then-step discipline for the NPCs; the rain
        // instances inside are the just-completed tick's pack from
        // the update above).
        let frame_population = crowd.as_ref().map(|crowd| crowd.population());
        let matrix = camera.view_projection(aspect);
        // The scripted route's own submission selection (the four-way
        // union through ONE entry point since P4 S6).
        let frame = renderer
            .submit_frame(corner_submission(
                &matrix,
                camera.position,
                light,
                shadows.then_some(bias),
                corner_bounds,
                frame_population,
                sky_frame,
                post,
                wet_frame,
                size,
            ))
            .map_err(|e| e.to_string())?;
        if frame.deferred || frame.present_out_of_date {
            // Poll and retry when the drawable is unavailable or the
            // present was rejected for an out-of-date swapchain.
            // R04's coherence: this frame's ticks are NOT lost for the
            // crowd. The weather consumed `shares.weather` above the
            // submission (finding 18's order, pinned by the
            // render_weather gates), so the crowd consumes the SAME
            // `shares.crowd` here, before the retry — the pre-fix loop
            // `continue`d past the crowd's step and permanently
            // dropped the ticks the accumulator had already consumed
            // (the crowd fell behind the rain and the day/night cycle:
            // the R04 gap). The audible projection below stays
            // presentation-side: a deferred frame observes nothing, and
            // the walkers' committed phases carry to the next presented
            // frame's observation — the same multi-step-then-observe
            // shape the minimized-accrue catch-up already uses.
            if let Some(crowd) = crowd.as_mut() {
                consume_crowd_ticks(crowd, shares.crowd);
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if !frame.presented {
            return Err(format!("free-look presentation failed: {frame:?}"));
        }
        if crowd.is_some() && frame.geometry.proxy_draw_calls == 0 {
            return Err("free-look populated session drew no proxy calls".into());
        }
        // The crowd's tick (render-then-step — the SAME `shares.crowd`
        // ticks the rain and the cycle advanced on above: one
        // accumulator, one clock, one consumption plan; the deferred
        // branch above stepped the identical count, so a deferred
        // presentation never desyncs the crowd from the weather —
        // R04's corrective, closing the loop's old documented
        // divergence). Only the locomotion batch steps here; the
        // rain layer's own tick moved ABOVE the submission
        // (finding 18).
        if let Some(crowd) = crowd.as_mut() {
            consume_crowd_ticks(crowd, shares.crowd);
        }
        // Era 2 package B part 3 — THE AUDIBLE CROWD (after the
        // composed tick, presentation-side): the walking NPCs'
        // footsteps through the trigger projection into the SDL3
        // device layer, and the listener from the camera's own pose.
        // Presentation-side by contract (the audio map's constraint
        // 1.1): presented frames only — a deferred frame's crowd
        // ticks (the R04 branch above) are observed at the NEXT
        // presented frame's projection, the committed phases carrying
        // across (the same multi-step-then-observe shape the
        // minimized-accrue catch-up uses).
        if let (Some(audio), Some(crowd)) = (audio_device.as_mut(), crowd.as_ref()) {
            let crowd: &LocomotionCrowd = crowd;
            observations.clear();
            // Finding 10's corrective: the footstep contacts derive
            // from crossings of the COMMITTED walking phase (see
            // `project_footstep_observations`) — read-only over the
            // crowd's states, cadence following actual movement, and
            // stop→restart can never synchronize walkers. The
            // observation position is the instance position — the
            // same [x, 0.02, z] the rendering bridge packs (the
            // instances were re-packed by the step above, so the
            // audible contact is at the visible walker).
            project_footstep_observations(
                crowd.states(),
                |i| crowd.instances[i].transform.pos,
                &mut last_phases,
                &mut observations,
            );
            // The projection (the pure trigger core) then the device
            // submission. The typed overflow refusal is observed
            // fail-visibly — unreachable at the crowd's 24-NPC scale
            // against the 64-trigger pool bound, but never swallowed.
            if let Err(overflow) =
                project_triggers(&observations, &AUDIO_CLASS_MAPPINGS, &mut triggers)
            {
                println!(
                    "audio: trigger pool overflow ({} dropped — fail-visible)",
                    overflow.dropped
                );
            }
            // Finding 9's corrective: THE ATOMIC PUBLICATION — the
            // trigger batch and the listener snapshot go to the
            // device TOGETHER, in ONE command-cell acquisition (the
            // old wiring published the triggers, unlocked, then
            // published the listener in a SECOND acquisition, so a
            // callback draining in between spatialized the new
            // triggers against the OLD camera, and batched frames
            // collapsed onto the latest listener). Each drained
            // batch is now panned against the listener it was
            // published with. The listener itself: the camera's own
            // basis — camera_forward/camera_right are the rotation
            // matrix's columns, so they arrive pre-normalized and
            // orthogonal (the Listener contract); the falloff is the
            // slice's spatial policy (reference distance 4, rolloff
            // 1).
            audio.submit_triggers(
                &triggers,
                Listener {
                    position: camera.position,
                    forward: camera_forward(camera.yaw, camera.pitch, 0.),
                    right: camera_right(camera.yaw, camera.pitch, 0.),
                    ref_distance: 4.0,
                    rolloff: 1.0,
                },
            );
        }
        presented += 1;
        if presented == WARMUP as u64 {
            warm = Some(renderer.allocations());
        }
        if let Some(limit) = options.frames
            && presented >= limit
        {
            break;
        }
        if let Some(period) = pace {
            pace_until(frame_start + period);
        }
    }
    let stats = renderer.stats();
    if stats.validation_errors > 0 {
        return Err(format!(
            "{} validation errors: {:?}",
            stats.validation_errors, stats.recent_validation
        ));
    }
    println!(
        "free-look: {presented} presented frames; validation warnings/errors {}/{}; swapchain recreations {}",
        stats.validation_warnings, stats.validation_errors, stats.swapchain_recreations
    );
    match warm {
        Some(warm) if stats.swapchain_recreations == 0 => {
            if renderer.allocations() != warm {
                return Err(format!(
                    "free-look presentation changed the warmed allocation set: \
                     {warm:?} -> {:?}",
                    renderer.allocations()
                ));
            }
            println!("warmed Vulkan allocations held across the session: {warm:?}");
        }
        _ => println!(
            "Vulkan allocations: {:?} (no warmed-constancy claim: the session resized or never warmed)",
            renderer.allocations()
        ),
    }
    // Era 2 package B part 3: the audio exit summary — the
    // fail-visible counters (§4's gates) plus the counted residency,
    // only when the device opened (the silent degradations printed
    // their reason at construction and carry nothing further).
    if let Some(audio) = &audio_device {
        let stats = audio.stats();
        println!(
            "audio: callbacks {}, write rejections {}, worst callback {} ns, \
             voices active {}, voices stolen {}, triggers dropped {}; residency {} bytes",
            stats.callbacks,
            stats.write_rejections,
            stats.worst_callback_ns,
            stats.voices_active,
            stats.voices_stolen,
            stats.triggers_dropped,
            audio.residency_bytes()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_visits_each_waypoint_and_keeps_its_target_in_frame() {
        let poses: Vec<_> = route_poses().collect();
        assert_eq!(poses.len(), 601);
        assert_eq!(
            poses.iter().step_by(STEPS).copied().collect::<Vec<_>>(),
            camera_route()
        );
        for pose in poses {
            let matrix = view_projection(pose, 16. / 9.);
            let [x, y, z] = pose.look_at;
            let clip: [f32; 4] = std::array::from_fn(|i| {
                matrix[0][i] * x + matrix[1][i] * y + matrix[2][i] * z + matrix[3][i]
            });
            assert!(clip[3] > 0. && clip[2] > 0. && clip[2] < clip[3]);
            assert!(clip[0].abs() < 1e-4 && clip[1].abs() < 1e-4, "{clip:?}");
        }
    }

    /// The shared-paths property: the free-look camera STARTS on the
    /// route's entry waypoint with the SAME orientation conversion,
    /// so its first frame's matrix is identical to the scripted
    /// route's first frame — exact equality, not a tolerance (the
    /// two paths evaluate the same expressions).
    #[test]
    fn free_look_starts_matrix_identical_to_the_route_entry() {
        let pose = camera_route()[0];
        let camera = FreeLookCamera::at_waypoint(pose);
        assert_eq!(camera.position, pose.position);
        assert_eq!(
            camera.view_projection(16. / 9.),
            view_projection(pose, 16. / 9.)
        );
    }

    /// R04's end-to-end half: the REAL crowd + rain machinery driven
    /// through the free-look loop's own consumption path
    /// (`advance_coherent` + `consume_weather_ticks` +
    /// `consume_crowd_ticks`) across the finding's frame shape —
    /// presented, DEFERRED, presented. A genuine deferred submission
    /// needs a drawable mid-transition (a renderer/window condition
    /// the headless harness cannot construct), so the frame OUTCOME
    /// is the modeled part; the extraction and both consumption sites
    /// are the loop's own code. The coherent discipline leaves the
    /// crowd on the 3-tick reference (locomotion states, packed
    /// instances, and pose blocks tick-for-tick identical to a
    /// reference crowd stepped 3 times), while the rain lands on the
    /// same digest in every arm — the rain was never
    /// presentation-gated; that asymmetry WAS the finding. The
    /// PRE-FIX discipline (the crowd skipping the deferred frame's
    /// ticks) lands the crowd on the 2-tick reference: asserted
    /// DIFFERENT from the coherent outcome — the discriminating
    /// proof that this test sees the gap it exists to close.
    #[test]
    fn deferred_frame_consumption_keeps_the_real_crowd_and_rain_in_lockstep() {
        let dt = crate::corner_timing::demo_clock_dt();
        // The free-look start: the route's entry waypoint — the same
        // eye the rain layer's warm start used (`with_rain`'s own
        // construction), the same orientation conversion the first
        // presented frame's matrix evaluates.
        let waypoint = camera_route()[0];
        let offset = std::array::from_fn(|i| waypoint.look_at[i] - waypoint.position[i]);
        let (yaw, _) = waypoint_orientation(offset);
        // The loop's frame sequence: presented, DEFERRED (presents
        // nothing, retries), presented — three extracted frames, the
        // middle one presenting nothing.
        let run = |coherent: bool| -> LocomotionCrowd {
            let mut crowd = LocomotionCrowd::with_rain(None);
            let mut accumulator = FixedTimestepAccumulator::new();
            for deferred in [false, true, false] {
                let shares = accumulator.advance_coherent(dt);
                // The weather consumes pre-submission (finding 18) on
                // EVERY arm — the loop's own helper (the rain was
                // never presentation-gated; that was the asymmetry).
                consume_weather_ticks(&mut crowd, waypoint.position, yaw, 0.0, shares.weather);
                // [The submission would be here; `deferred` is its
                // outcome.] The crowd consumes post-attempt — the
                // loop's own helper — presented or deferred alike
                // (R04); the pre-fix discipline skips the deferred
                // frame's step.
                if coherent || !deferred {
                    consume_crowd_ticks(&mut crowd, shares.crowd);
                }
            }
            crowd
        };
        let coherent = run(true);
        let pre_fix = run(false);
        // The straight references: fresh crowds driven whole ticks
        // (weather + crowd together, the scripted route's own shape).
        let reference = |ticks: u32| -> LocomotionCrowd {
            let mut crowd = LocomotionCrowd::with_rain(None);
            for _ in 0..ticks {
                consume_weather_ticks(&mut crowd, waypoint.position, yaw, 0.0, 1);
                consume_crowd_ticks(&mut crowd, 1);
            }
            crowd
        };
        let three = reference(3);
        let two = reference(2);
        // THE LOCKSTEP: the coherent run's crowd is EXACTLY the
        // 3-tick reference — the deferred frame's tick was consumed,
        // not dropped (states, instances, poses: the full packed
        // surface the renderer would show).
        assert_eq!(coherent.states(), three.states());
        assert_eq!(coherent.instances, three.instances);
        assert_eq!(coherent.poses, three.poses);
        // THE GAP, demonstrated: the pre-fix run's crowd is EXACTLY
        // the 2-tick reference (the deferred frame's tick dropped),
        // and therefore different from the coherent outcome.
        assert_eq!(pre_fix.states(), two.states());
        assert_ne!(pre_fix.states(), coherent.states());
        // THE ASYMMETRY the finding named: the rain consumed the SAME
        // ticks in every arm — same emitter digest, same ripple
        // digest, in the coherent run, the pre-fix run, AND the
        // 3-tick reference. Under the pre-fix discipline the weather
        // stood at 3 ticks while the crowd stood at 2; the coherent
        // shares close exactly that gap.
        assert_eq!(coherent.rain_fold_state(), three.rain_fold_state());
        assert_eq!(coherent.ripple_fold_state(), three.ripple_fold_state());
        assert_eq!(pre_fix.rain_fold_state(), coherent.rain_fold_state());
        assert_eq!(pre_fix.ripple_fold_state(), coherent.ripple_fold_state());
    }

    /// The world-AABB clamp: an inside point is returned UNCHANGED
    /// (exactly — no epsilon drift), each horizontal face pulls to
    /// the ±SCENE_EXTENT boundary, and the vertical band is the eye
    /// policy (the route's eye height at the floor, the bird's-eye
    /// ceiling above the tallest mass).
    #[test]
    fn clamp_eye_holds_the_world_aabb_and_the_eye_band() {
        let inside = [3.0, 5.0, -7.0];
        assert_eq!(clamp_eye(inside), inside);
        assert_eq!(clamp_eye([41.5, 5.0, 0.0])[0], SCENE_EXTENT);
        assert_eq!(clamp_eye([-55.0, 5.0, 0.0])[0], -SCENE_EXTENT);
        assert_eq!(clamp_eye([0.0, 5.0, 48.0])[2], SCENE_EXTENT);
        assert_eq!(clamp_eye([0.0, 5.0, -44.0])[2], -SCENE_EXTENT);
        assert_eq!(clamp_eye([0.0, -3.0, 0.0])[1], FREE_LOOK_EYE_MIN_Y);
        assert_eq!(clamp_eye([0.0, 99.0, 0.0])[1], FREE_LOOK_EYE_MAX_Y);
    }

    /// The movement math at the Stage-2 machinery's exact speeds:
    /// zero orientation looks down −Z with +X right, so forward
    /// walks −Z, strafe walks +X, R climbs, and Shift sprints at
    /// 12 m/s — all exact binary-arithmetic results (4.0 / 12.0 and
    /// the dt values are exact in f32; the basis vectors at zero
    /// angles are exact).
    #[test]
    fn free_look_step_moves_along_the_camera_basis_at_the_stage2_speeds() {
        let mut camera = FreeLookCamera {
            position: [0.0, 1.7, 0.0],
            yaw: 0.0,
            pitch: 0.0,
        };
        camera.step((0.0, 0.0), 1, 0, 0, false, 0.5);
        assert_eq!(camera.position, [0.0, 1.7, -2.0]);
        camera.step((0.0, 0.0), 0, 1, 0, false, 0.5);
        assert_eq!(camera.position, [2.0, 1.7, -2.0]);
        camera.step((0.0, 0.0), 0, 0, 1, false, 0.25);
        assert_eq!(camera.position, [2.0, 2.7, -2.0]);
        camera.step((0.0, 0.0), 1, 0, 0, true, 0.5);
        assert_eq!(camera.position, [2.0, 2.7, -8.0]);
    }

    /// Runaway input stops at the world bounds: a long sprint frame
    /// cannot carry the eye past the AABB, on either axis pair.
    #[test]
    fn free_look_step_clamps_runaway_input_to_the_aabb() {
        let mut camera = FreeLookCamera {
            position: [-38.0, 1.7, 0.0],
            yaw: 0.0,
            pitch: 0.0,
        };
        camera.step((0.0, 0.0), 0, -1, 0, true, 10.0);
        assert_eq!(camera.position, [-SCENE_EXTENT, 1.7, 0.0]);
        camera.step((0.0, 0.0), 0, 0, 1, true, 10.0);
        assert_eq!(camera.position[1], FREE_LOOK_EYE_MAX_Y);
    }

    /// The look mapping composed with the step: mouse-right turns
    /// the view toward world +X and mouse-up pitches it up — the
    /// shared, orientation-hardened convention (free-flight and
    /// player mappings agree; this pins the free-look composition).
    #[test]
    fn free_look_step_follows_the_shared_look_mapping() {
        let mut camera = FreeLookCamera {
            position: [0.0, 1.7, 0.0],
            yaw: 0.0,
            pitch: 0.0,
        };
        camera.step((100.0, 0.0), 0, 0, 0, false, 0.0);
        assert_eq!(camera.position, [0.0, 1.7, 0.0], "no move input, no drift");
        let look = camera_forward(camera.yaw, camera.pitch, 0.0);
        assert!(look[0] > 0.2, "mouse-right turns toward +X: {look:?}");
        assert!(look[2] < 0.8, "off the −Z axis: {look:?}");

        let mut camera = FreeLookCamera {
            position: [0.0, 1.7, 0.0],
            yaw: 0.0,
            pitch: 0.0,
        };
        camera.step((0.0, -100.0), 0, 0, 0, false, 0.0);
        let look = camera_forward(camera.yaw, camera.pitch, 0.0);
        assert!(look[1] > 0.2, "mouse-up pitches the view up: {look:?}");
    }

    /// The pitch pin: sustained upward mouse input parks the pitch
    /// at the Stage-2 limit (a hair under straight-up) and holds it
    /// there exactly — never past, never oscillating.
    #[test]
    fn free_look_pitch_pins_at_the_stage2_limit() {
        let mut camera = FreeLookCamera {
            position: [0.0, 1.7, 0.0],
            yaw: 0.0,
            pitch: 0.0,
        };
        for _ in 0..1000 {
            camera.step((0.0, -1000.0), 0, 0, 0, false, 0.0);
        }
        assert_eq!(camera.pitch, FREE_LOOK_PITCH_LIMIT);
        assert!(camera.pitch < std::f32::consts::FRAC_PI_2);
    }

    // ------------------------------------------------- finding 10
    // The footstep projection's headless deciding tests: trigger
    // ticks and positions compared directly against hand-built
    // committed locomotion states (the projection is read-only, so
    // no spine is needed — the states are the same Copy type the
    // crowd owns).

    /// A walking state fixture at an authored phase (the committed
    /// fields the projection reads: speed and stride_phase; the rest
    /// are inert shape).
    fn walking_state(phase: f32, speed: f32) -> engine_core::npc_locomotion::NpcLocomotion {
        engine_core::npc_locomotion::NpcLocomotion {
            position: [0.0, 0.0],
            facing: 0,
            route: 0,
            leg: 0,
            leg_distance: 0.0,
            destination: 1,
            speed,
            speed_scale: 1.0,
            lateral: 0.0,
            stride_phase: phase,
        }
    }

    /// Advances one committed tick the way `npc_locomotion` step 9
    /// does (phase += distance / stride, wrapped into [0, 1), frozen
    /// at speed 0) — the tests' own model of the committed walk, so
    /// the projection is exercised against the state's real
    /// arithmetic at the crowd's own constants (1.4 m/s, 1.54 m
    /// stride, 1/60 tick).
    fn advance_phase(state: &mut engine_core::npc_locomotion::NpcLocomotion) {
        const STRIDE_LENGTH: f32 = 1.54;
        if state.speed > 0.0 {
            state.stride_phase += state.speed / 60.0 / STRIDE_LENGTH;
            if state.stride_phase >= 1.0 {
                state.stride_phase -= state.stride_phase.floor();
            }
        }
    }

    /// The half-stride boundary known answers: the priming frame
    /// records without firing; ordinary in-half movement does not
    /// fire; the 0.5 crossing fires; the wrap fires; a standing NPC
    /// (frozen phase) never fires. The observation carries the
    /// walker's identity, the instance position, the walking class,
    /// and the Full tier.
    #[test]
    fn footstep_contacts_fire_on_half_stride_crossings() {
        let mut states = [walking_state(0.9, 1.4)];
        let mut last_phases = [f32::NAN; 1];
        let mut observations = Vec::new();
        let position_of = |i: usize| [10.0 + i as f32, 0.02, -3.0];
        // Priming: the first observation records, never fires.
        project_footstep_observations(&states, position_of, &mut last_phases, &mut observations);
        assert!(observations.is_empty(), "the priming frame does not fire");
        // Ordinary movement inside a half-stride: no contact.
        advance_phase(&mut states[0]);
        project_footstep_observations(&states, position_of, &mut last_phases, &mut observations);
        assert!(observations.is_empty(), "no boundary, no contact");
        // The 0.5 crossing: one contact, carrying identity and
        // position.
        states[0].stride_phase = 0.49;
        last_phases[0] = 0.49;
        advance_phase(&mut states[0]);
        assert!(states[0].stride_phase > 0.5, "the fixture crossed 0.5");
        project_footstep_observations(&states, position_of, &mut last_phases, &mut observations);
        assert_eq!(observations.len(), 1, "the 0.5 crossing fires");
        assert_eq!(
            observations[0].emitter,
            SoundEmitter::Npc(NpcId(0)),
            "the walker's identity"
        );
        assert_eq!(
            observations[0].position,
            [10.0, 0.02, -3.0],
            "the instance position the rendering bridge packs"
        );
        assert_eq!(observations[0].activity_class, WALKING_ACTIVITY_CLASS);
        assert_eq!(observations[0].tier, LodLevel::Full);
        observations.clear();
        // The wrap: 0.99 → 0.01 is the 1.0 boundary — one contact.
        states[0].stride_phase = 0.99;
        last_phases[0] = 0.99;
        advance_phase(&mut states[0]);
        assert!(states[0].stride_phase < 0.5, "the fixture wrapped");
        project_footstep_observations(&states, position_of, &mut last_phases, &mut observations);
        assert_eq!(observations.len(), 1, "the wrap crossing fires");
        observations.clear();
        // Standing: the committed phase freezes, so nothing crosses.
        states[0].speed = 0.0;
        for _ in 0..10 {
            advance_phase(&mut states[0]);
            project_footstep_observations(
                &states,
                position_of,
                &mut last_phases,
                &mut observations,
            );
            assert!(observations.is_empty(), "standing is silence");
        }
    }

    /// FINDING 10's DECIDING TEST — stop → simultaneous restart must
    /// NOT synchronize. Two walkers with different committed phases
    /// (the seed draws), walking the same speed, both STOP on the
    /// same tick, stand, then both RESUME on the same tick. The
    /// pre-corrective accumulator reset to zero on every standing
    /// frame, so the two struck together on every interval after the
    /// restart; the committed-phase derivation keeps each walker's
    /// OWN frozen phase across the stand, so the two fire sequences
    /// stay offset — never the same trigger tick — while both keep
    /// walking (cadence preserved) and the stand itself is silent.
    #[test]
    fn stop_and_simultaneous_restart_never_synchronizes_walkers() {
        let mut states = [walking_state(0.2, 1.4), walking_state(0.75, 1.4)];
        let mut last_phases = [f32::NAN; 2];
        let mut observations = Vec::new();
        let position_of = |i: usize| [i as f32, 0.02, 0.0];
        let npc_of = |observation: &ActivityObservation| match observation.emitter {
            SoundEmitter::Npc(NpcId(id)) => id as usize,
            SoundEmitter::World(_) => usize::MAX,
        };
        let mut fires: [Vec<u64>; 2] = [Vec::new(), Vec::new()];
        let mut tick: u64 = 0;
        // Prime, then walk 30 ticks (both fire, never together —
        // phases 0.2 and 0.75 are 0.55 of a cycle apart, which at
        // 0.0151515 cycles/tick is never an integer number of ticks
        // from a shared half-stride boundary).
        project_footstep_observations(&states, position_of, &mut last_phases, &mut observations);
        for _ in 0..30 {
            tick += 1;
            for state in &mut states {
                advance_phase(state);
            }
            observations.clear();
            project_footstep_observations(
                &states,
                position_of,
                &mut last_phases,
                &mut observations,
            );
            for observation in &observations {
                fires[npc_of(observation)].push(tick);
            }
        }
        assert!(
            !fires[0].is_empty() && !fires[1].is_empty(),
            "both walk audibly"
        );
        assert!(
            fires[0].iter().all(|tick| !fires[1].contains(tick)),
            "different phases never share a trigger tick while walking"
        );
        // Both STOP on the same tick; the stand is silent.
        for state in &mut states {
            state.speed = 0.0;
        }
        for _ in 0..20 {
            tick += 1;
            for state in &mut states {
                advance_phase(state);
            }
            observations.clear();
            project_footstep_observations(
                &states,
                position_of,
                &mut last_phases,
                &mut observations,
            );
            assert!(observations.is_empty(), "the simultaneous stand is silence");
        }
        // Both RESUME on the same tick, the same speed: each
        // continues from its OWN frozen phase — the fire sequences
        // stay offset (this is the assertion the reset-on-stand
        // accumulator could never hold).
        for state in &mut states {
            state.speed = 1.4;
        }
        for _ in 0..100 {
            tick += 1;
            for state in &mut states {
                advance_phase(state);
            }
            observations.clear();
            project_footstep_observations(
                &states,
                position_of,
                &mut last_phases,
                &mut observations,
            );
            for observation in &observations {
                fires[npc_of(observation)].push(tick);
            }
        }
        let walker_a_after_resume = fires[0].iter().filter(|&&t| t > 50).count();
        let walker_b_after_resume = fires[1].iter().filter(|&&t| t > 50).count();
        assert!(
            walker_a_after_resume >= 2 && walker_b_after_resume >= 2,
            "both keep their cadence after the simultaneous restart"
        );
        assert!(
            fires[0].iter().all(|tick| !fires[1].contains(tick)),
            "the simultaneous restart never synchronizes the walkers"
        );
    }

    /// Cadence follows ACTUAL movement: two walkers at the same
    /// phase but different effective speeds (the crowd's own
    /// speed_scale spread, 1.0 vs 1.1 × the 1.4 m/s base over the
    /// 1.54 m stride) produce different contact counts over the
    /// same window — 250 ticks gives 3.79 cycles (7 half-stride
    /// contacts) against 4.17 cycles (8 contacts), the exact
    /// arithmetic of the committed phase advance.
    #[test]
    fn different_stride_speeds_produce_different_cadences() {
        let mut states = [walking_state(0.0, 1.4), walking_state(0.0, 1.4 * 1.1)];
        let mut last_phases = [f32::NAN; 2];
        let mut observations = Vec::new();
        let position_of = |_: usize| [0.0, 0.02, 0.0];
        let mut slower_fires = 0;
        let mut faster_fires = 0;
        project_footstep_observations(&states, position_of, &mut last_phases, &mut observations);
        for _ in 0..250 {
            for state in &mut states {
                advance_phase(state);
            }
            observations.clear();
            project_footstep_observations(
                &states,
                position_of,
                &mut last_phases,
                &mut observations,
            );
            for observation in &observations {
                match observation.emitter {
                    SoundEmitter::Npc(NpcId(0)) => slower_fires += 1,
                    SoundEmitter::Npc(NpcId(1)) => faster_fires += 1,
                    SoundEmitter::Npc(_) | SoundEmitter::World(_) => unreachable!(),
                }
            }
        }
        assert_eq!(slower_fires, 7, "3.79 cycles → 7 half-stride contacts");
        assert_eq!(faster_fires, 8, "4.17 cycles → 8 half-stride contacts");
    }

    /// SIM-03 (the project-review simulation audit): the corner
    /// crowd's spine — a live world owned for the whole session —
    /// arms the bounded history policy at construction, and its
    /// gameplay is IDENTICAL to a full-history control: the rolling
    /// stream mode folded the behavior evidence into the world's own
    /// digest and counters, so nothing in this composition reads a
    /// verbatim execution record. The control is the same
    /// construction with the policy cleared (`clear_retention_policy`
    /// — the full-history capture that stays available); both are
    /// stepped through the crowd's own composed step.
    #[test]
    fn the_corner_crowds_history_is_bounded_with_identical_gameplay() {
        // Enough composed ticks to cross the policy's threshold
        // several times: ~0.14 wake executions/tick against the
        // 512-record bound → 12,000 ticks ≈ 1,700 executions, ~4-5
        // policy firings (100 simulated minutes at 60 Hz).
        const TICKS: usize = 12_000;
        let mut bounded = LocomotionCrowd::with_behavior();
        let mut control = LocomotionCrowd::with_behavior();
        control
            .spine
            .as_mut()
            .expect("the behavior spine exists")
            .clear_retention_policy();

        let policy = corner_history_policy();
        let bound = policy.resident_bound_records();
        let mut peak_retained = 0u64;
        for _ in 0..TICKS {
            bounded.step(DEMO_CLOCK_DT_F32);
            control.step(DEMO_CLOCK_DT_F32);
            let spine = bounded.spine.as_ref().expect("the behavior spine exists");
            peak_retained = peak_retained.max(spine.ledger_retained().len() as u64);
        }

        let (b, c) = (
            bounded.spine.as_ref().expect("the behavior spine exists"),
            control.spine.as_ref().expect("the behavior spine exists"),
        );
        // IDENTICAL gameplay: the locomotion states, the world's own
        // fingerprint (routines + counters), the spine's stats, and
        // the packed population halves the renderer consumes.
        assert_eq!(b.world().states, c.world().states, "the same states");
        let world_fp =
            |spine: &engine_core::spine::Spine<crate::corner_behavior::CornerCrowdWorld>| {
                let mut fp = engine_core::fingerprint::Fingerprinter::new();
                engine_core::World::fingerprint(spine.world(), &mut fp);
                fp.finish()
            };
        assert_eq!(world_fp(b), world_fp(c), "the same world fingerprint");
        assert_eq!(
            b.world().stream_digest,
            c.world().stream_digest,
            "the same rolling behavior digest"
        );
        assert_eq!(b.world().stream_entries, c.world().stream_entries);
        assert_eq!(b.stats(), c.stats(), "the same total executions");
        assert_eq!(b.clock(), c.clock());
        // The packed halves the renderer consumes are identical.
        assert_eq!(bounded.instances, control.instances);
        assert_eq!(bounded.poses, control.poses);

        // The bounded spine compacted within its resident bound, with
        // the count identity; the control retained everything.
        assert!(
            peak_retained <= bound,
            "the corner bound holds at every step (peak {peak_retained} ≤ {bound})"
        );
        assert!(
            b.retention_stats().compactions >= 3,
            "the cadence fired repeatedly ({} firings)",
            b.retention_stats().compactions
        );
        println!(
            "  corner crowd: executed {} · peak retained {} records ({} B) of bound {} · \
             firings {} (summarized {}, max chunk {})",
            b.stats().executed,
            peak_retained,
            peak_retained * std::mem::size_of::<engine_core::event::ExecutionRecord>() as u64,
            bound,
            b.retention_stats().compactions,
            b.retention_stats().summarized_total,
            b.retention_stats().max_chunk,
        );
        match b.history_kind() {
            engine_core::HistoryKind::Compacted {
                summarized_records,
                retained_records,
                ..
            } => assert_eq!(
                summarized_records + retained_records,
                b.stats().executed,
                "the count identity"
            ),
            engine_core::HistoryKind::Full => panic!("the corner crowd must compact"),
        }
        assert_eq!(
            c.ledger_retained().len() as u64,
            c.stats().executed,
            "the full-history control retains every execution"
        );
    }

    /// E3's test harness — the scripted route's OWN recording wiring
    /// ([`RouteSeries::record_frame`], the production code the loop
    /// calls) driven over ONE synthetic recorded workload: a fixed
    /// poll→present segment (2.0 ms), a fixed post-present crowd-work
    /// segment (1.0 ms), an optional controlled DELAY injected into
    /// the crowd update, population on/off, and either uncapped
    /// iteration or pacing to a period. The instants are synthetic
    /// (`Instant` + exact `Duration`s), so every recorded value is
    /// exact — the series semantics are pinned deterministically, with
    /// no wall-clock noise. The frame OUTCOME is presented on every
    /// frame (the route's own contract — a deferred frame fails the
    /// route), so the modeled part is only the work BETWEEN the loop's
    /// three timestamps; the recording sites are the loop's own code.
    fn synthetic_route(
        frames: usize,
        populated: bool,
        crowd_delay: Duration,
        pacing: Option<Duration>,
    ) -> RouteSeries {
        let poll_to_present = Duration::from_micros(2_000);
        let crowd_work = Duration::from_micros(1_000);
        let mut series = RouteSeries::new(frames);
        let origin = Instant::now();
        let mut frame_start = origin;
        let mut previous_present = origin;
        for _ in 0..frames {
            let present_end = frame_start + poll_to_present;
            let post_present = if populated {
                crowd_work + crowd_delay
            } else {
                Duration::ZERO
            };
            let processing_end = present_end + post_present;
            series.record_frame(frame_start, present_end, processing_end, previous_present);
            previous_present = present_end;
            frame_start = match pacing {
                // Paced: the sleep holds the frame boundary at the
                // period (headroom — the whole iteration fits inside).
                Some(period) => frame_start + period,
                // Uncapped: the next frame starts when processing ends.
                None => processing_end,
            };
        }
        series
    }

    /// E3's core witness (the audit's exact defect): a controlled delay
    /// injected into the CROWD UPDATE (the post-present work) moves the
    /// series that include it — post-present crowd work, whole-iteration
    /// processing, and the uncapped present-to-present interval — while
    /// the reported poll-to-present CPU series stays exactly INSENSITIVE
    /// to the added work. That insensitivity is the audit's demonstrated
    /// blind spot; the new series measure what used to hide behind the
    /// CPU number. Exact sample counts are recorded on every series.
    #[test]
    fn a_post_present_crowd_delay_moves_exactly_the_series_that_include_it() {
        let frames = 8;
        let delay = Duration::from_micros(3_000);
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let plain = synthetic_route(frames, true, Duration::ZERO, None);
        let delayed = synthetic_route(frames, true, delay, None);
        // E3: exact sample counts on every series, both runs.
        for series in [&plain, &delayed] {
            assert_eq!(series.poll_to_present.exact_ms.len(), frames);
            assert_eq!(series.post_present.exact_ms.len(), frames);
            assert_eq!(series.whole_iteration.exact_ms.len(), frames);
            assert_eq!(series.paced_interval.exact_ms.len(), frames);
        }
        // poll→present: IDENTICAL between the runs — insensitive to
        // post-present crowd work (the audit's defect, demonstrated).
        assert_eq!(
            plain.poll_to_present.exact_ms, delayed.poll_to_present.exact_ms,
            "the poll-to-present CPU series cannot see post-present crowd work"
        );
        assert!(
            plain
                .poll_to_present
                .exact_ms
                .iter()
                .all(|v| *v == ms(Duration::from_micros(2_000)))
        );
        // post-present crowd work: moves by exactly the delay.
        assert!(
            plain
                .post_present
                .exact_ms
                .iter()
                .all(|v| *v == ms(Duration::from_micros(1_000)))
        );
        assert!(
            delayed
                .post_present
                .exact_ms
                .iter()
                .all(|v| *v == ms(Duration::from_micros(4_000)))
        );
        // whole-iteration processing: moves by exactly the delay.
        assert!(
            plain
                .whole_iteration
                .exact_ms
                .iter()
                .all(|v| *v == ms(Duration::from_micros(3_000)))
        );
        assert!(
            delayed
                .whole_iteration
                .exact_ms
                .iter()
                .all(|v| *v == ms(Duration::from_micros(6_000)))
        );
        // The uncapped present-to-present interval includes the
        // PREVIOUS frame's post-present work: frame 0's interval
        // starts at the origin (the loop's own `previous`
        // initialization — before any crowd work exists), every later
        // interval moves by exactly the delay.
        assert_eq!(
            delayed.paced_interval.exact_ms[0],
            ms(Duration::from_micros(2_000))
        );
        assert!(
            delayed.paced_interval.exact_ms[1..]
                .iter()
                .all(|v| *v == ms(Duration::from_micros(6_000)))
        );
        assert!(
            plain.paced_interval.exact_ms[1..]
                .iter()
                .all(|v| *v == ms(Duration::from_micros(3_000)))
        );

        // The REAL-crowd arm: the post-present segment is the loop's
        // own `crowd.step` — a real LocomotionCrowd stepped between
        // the present boundary and the processing boundary records
        // genuinely positive crowd work that poll-to-present excludes.
        let mut crowd = LocomotionCrowd::with_rain(None);
        let mut series = RouteSeries::new(4);
        let mut previous_present = Instant::now();
        for _ in 0..4 {
            let frame_start = Instant::now();
            let present_end = Instant::now();
            crowd.step(DEMO_CLOCK_DT_F32);
            let processing_end = Instant::now();
            series.record_frame(frame_start, present_end, processing_end, previous_present);
            previous_present = present_end;
        }
        assert!(
            series.post_present.exact_ms.iter().all(|v| *v > 0.0),
            "the real crowd's locomotion tick is measured after present (nonzero on every frame)"
        );
        assert!(series.whole_iteration.exact_ms.iter().all(|v| *v > 0.0));
    }

    /// E3's pacing characterization: with pacing headroom, the
    /// present-to-present interval ABSORBS post-present crowd work
    /// inside the pacing sleep (the interval stays exactly the period —
    /// the delay is hidden), while whole-iteration processing still
    /// exposes it. The two quantities are distinct — the audit's exact
    /// point — and only the separated series can see added work through
    /// pacing.
    #[test]
    fn paced_intervals_absorb_post_present_work_while_whole_iteration_exposes_it() {
        let frames = 8;
        let period = Duration::from_micros(16_743); // ~59.9 Hz pacing
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let plain = synthetic_route(frames, true, Duration::ZERO, Some(period));
        let delayed = synthetic_route(frames, true, Duration::from_micros(3_000), Some(period));
        // The interval holds exactly the pacing period in BOTH runs
        // (frame 0's starts at the origin, before any crowd work):
        // the 3 ms delay hid inside the sleep — the work 3 ms/6 ms
        // fits the period with headroom.
        for series in [&plain, &delayed] {
            assert_eq!(
                series.paced_interval.exact_ms[0],
                ms(Duration::from_micros(2_000))
            );
            assert!(
                series.paced_interval.exact_ms[1..]
                    .iter()
                    .all(|v| *v == ms(period))
            );
        }
        // ... while whole-iteration processing and the post-present
        // series still move by exactly the delay.
        assert!(
            plain
                .whole_iteration
                .exact_ms
                .iter()
                .all(|v| *v == ms(Duration::from_micros(3_000)))
        );
        assert!(
            delayed
                .whole_iteration
                .exact_ms
                .iter()
                .all(|v| *v == ms(Duration::from_micros(6_000)))
        );
        assert!(
            delayed
                .post_present
                .exact_ms
                .iter()
                .all(|v| *v == ms(Duration::from_micros(4_000)))
        );
        assert_eq!(
            plain.poll_to_present.exact_ms, delayed.poll_to_present.exact_ms,
            "and the CPU series remains insensitive, as designed"
        );
    }

    /// E3's disabled/enabled population pair over ONE recorded
    /// workload: both modes record the SAME exact sample counts on
    /// every series. Disabled (no crowd), the post-present segment is
    /// empty and whole-iteration processing EQUALS poll-to-present
    /// exactly; enabled, the same poll-to-present series is recorded
    /// plus the crowd work in its own series. (In the real route,
    /// enabling population also grows the submission itself — that
    /// cost lands in poll-to-present; the crowd-update cost lands in
    /// the new series. The two are now visible separately.)
    #[test]
    fn population_disabled_and_enabled_record_the_same_counts_on_one_workload() {
        let frames = 8;
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let disabled = synthetic_route(frames, false, Duration::ZERO, None);
        let enabled = synthetic_route(frames, true, Duration::ZERO, None);
        for series in [&disabled, &enabled] {
            assert_eq!(series.poll_to_present.exact_ms.len(), frames);
            assert_eq!(series.post_present.exact_ms.len(), frames);
            assert_eq!(series.whole_iteration.exact_ms.len(), frames);
            assert_eq!(series.paced_interval.exact_ms.len(), frames);
        }
        // Disabled: no crowd — nothing after the present call.
        assert!(disabled.post_present.exact_ms.iter().all(|v| *v == 0.0));
        assert_eq!(
            disabled.whole_iteration.exact_ms, disabled.poll_to_present.exact_ms,
            "unpopulated, whole-iteration processing IS poll-to-present (no post-present work)"
        );
        // Enabled: the same recorded poll→present segment, plus the
        // crowd work in its own series.
        assert_eq!(
            disabled.poll_to_present.exact_ms, enabled.poll_to_present.exact_ms,
            "the synthetic workload holds the poll→present segment fixed across the pair"
        );
        assert!(
            enabled
                .post_present
                .exact_ms
                .iter()
                .all(|v| *v == ms(Duration::from_micros(1_000)))
        );
        assert!(
            enabled
                .whole_iteration
                .exact_ms
                .iter()
                .all(|v| *v == ms(Duration::from_micros(3_000)))
        );
    }

    // ------------------------------------------------ the DE-4 capture-leg witnesses

    /// The scripted capture source — the headless witness's device
    /// substitute: every outcome the renderer's capture API can
    /// produce, scripted per call, with the call log pinning the
    /// handshake's ORDER and the single-flight policy mirrored (the
    /// adjacent-frames witness's bite: a request-before-poll ordering
    /// defect trips the fake's own CaptureOutstanding refusal).
    struct ScriptedCaptureSource {
        request_outcomes: std::collections::VecDeque<Result<(), RendererError>>,
        take_outcomes: std::collections::VecDeque<Result<Option<CapturedFrame>, RendererError>>,
        last_refusal: Option<RendererError>,
        outstanding: bool,
        calls: Vec<String>,
    }

    impl ScriptedCaptureSource {
        fn new() -> Self {
            Self {
                request_outcomes: std::collections::VecDeque::new(),
                take_outcomes: std::collections::VecDeque::new(),
                last_refusal: None,
                outstanding: false,
                calls: Vec::new(),
            }
        }

        fn frame(bytes: Vec<u8>) -> CapturedFrame {
            CapturedFrame {
                width: 2,
                height: 1,
                bytes,
                format: engine_renderer::CaptureFormat::Bgra8,
            }
        }
    }

    impl CaptureSource for ScriptedCaptureSource {
        fn capture_request(&mut self) -> Result<(), RendererError> {
            self.calls.push(String::from("request"));
            if self.outstanding {
                return Err(RendererError::CaptureOutstanding);
            }
            self.outstanding = true;
            self.request_outcomes
                .pop_front()
                .expect("the request script overran")
        }
        fn capture_take(&mut self) -> Result<Option<CapturedFrame>, RendererError> {
            self.calls.push(String::from("take"));
            let outcome = self
                .take_outcomes
                .pop_front()
                .expect("the take script overran");
            if matches!(outcome, Ok(Some(_))) {
                self.outstanding = false;
            }
            outcome
        }
        fn capture_last_refusal(&mut self) -> Option<RendererError> {
            self.calls.push(String::from("last_refusal"));
            self.last_refusal.clone()
        }
    }

    /// THE HANDSHAKE (the spec's exact shape): request AFTER the
    /// listed frame's submission, take polled on later frames until
    /// the published capture arrives. The known-answer "abc" vector
    /// pins the digest row end to end — the bytes hashed EXACTLY as
    /// returned (no header, no length prefix).
    #[test]
    fn capture_leg_fulfills_the_handshake_and_digests_the_texel_bytes() {
        let mut leg = FrameCaptureLeg::new(vec![61]).expect("the frame list is valid");
        let mut source = ScriptedCaptureSource::new();
        source.request_outcomes.push_back(Ok(()));
        source
            .take_outcomes
            .push_back(Ok(Some(ScriptedCaptureSource::frame(b"abc".to_vec()))));
        // Frame 60: nothing listed, nothing outstanding — no calls.
        leg.drive_frame(&mut source, 60).expect("the drive");
        assert!(source.calls.is_empty());
        // Frame 61: the request arms the NEXT recorded frame.
        leg.drive_frame(&mut source, 61).expect("the drive");
        assert_eq!(source.calls, vec![String::from("request")]);
        assert_eq!(leg.states, vec![SlotState::Requested]);
        // Frame 62: the poll takes the published capture.
        leg.drive_frame(&mut source, 62).expect("the drive");
        assert_eq!(
            source.calls,
            vec![String::from("request"), String::from("take")]
        );
        assert_eq!(leg.states, vec![SlotState::Fulfilled]);
        assert!(leg.finish().is_ok(), "every slot produced a digest");
        // FIPS 180-4's "abc" test vector — the harness's own usage
        // witnessed, not just the primitive's.
        assert_eq!(
            digest_line(61, &ScriptedCaptureSource::frame(b"abc".to_vec())),
            "capture digest f61: ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            frame_line(61, &ScriptedCaptureSource::frame(b"abc".to_vec())),
            "capture frame f61: 2x1 Bgra8 3 bytes"
        );
    }

    /// THE DETERMINISM PILLAR (the brief's discipline): the digest is
    /// over the captured texel bytes in the fixed readback order —
    /// identical bytes produce identical digests, different bytes
    /// different ones (the witness is not a constant), and the empty
    /// capture carries its own known-answer vector.
    #[test]
    fn capture_digest_is_deterministic_over_the_texel_bytes() {
        let frame_a = ScriptedCaptureSource::frame(vec![1, 2, 3, 4]);
        let frame_b = ScriptedCaptureSource::frame(vec![1, 2, 3, 4]);
        assert_eq!(digest_line(61, &frame_a), digest_line(61, &frame_b));
        let frame_c = ScriptedCaptureSource::frame(vec![4, 3, 2, 1]);
        assert_ne!(digest_line(61, &frame_a), digest_line(61, &frame_c));
        let empty = CapturedFrame {
            width: 0,
            height: 0,
            bytes: Vec::new(),
            format: engine_renderer::CaptureFormat::Bgra8,
        };
        assert_eq!(
            digest_line(61, &empty),
            "capture digest f61: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    /// THE REFUSAL PATH: a refused request prints the typed refusal
    /// (the refusal row's shape pinned here) and fails the run at the
    /// end — never a silent skip, never a zero exit with a missing
    /// digest.
    #[test]
    fn capture_leg_request_refusal_fails_the_run() {
        let mut leg = FrameCaptureLeg::new(vec![61]).expect("the frame list is valid");
        let mut source = ScriptedCaptureSource::new();
        source
            .request_outcomes
            .push_back(Err(RendererError::CaptureOutstanding));
        leg.drive_frame(&mut source, 61).expect("the drive");
        assert_eq!(source.calls, vec![String::from("request")]);
        assert_eq!(leg.states, vec![SlotState::Refused]);
        assert_eq!(
            refusal_line(61, &RendererError::CaptureOutstanding.to_string()),
            "capture refusal f61: frame capture refused: another capture is outstanding \
             (take it before requesting again)"
        );
        let failure = leg.finish().expect_err("a refused slot fails the run");
        assert!(failure.contains("f61"), "{failure}");
    }

    /// THE DROP PATH: the record-time drop (the swapchain changed
    /// between preparation and recording) surfaces the renderer's
    /// typed refusal through the last-refusal channel — the poll
    /// stops on a dead request, the slot is Refused, the run fails.
    #[test]
    fn capture_leg_record_time_drop_surfaces_the_typed_refusal() {
        let mut leg = FrameCaptureLeg::new(vec![61]).expect("the frame list is valid");
        let mut source = ScriptedCaptureSource::new();
        source.request_outcomes.push_back(Ok(()));
        source.take_outcomes.push_back(Ok(None));
        source.last_refusal = Some(RendererError::CaptureDropped(
            "the swapchain changed between the capture preparation and the recording".into(),
        ));
        leg.drive_frame(&mut source, 61).expect("the drive");
        leg.drive_frame(&mut source, 62).expect("the drive");
        assert_eq!(
            source.calls,
            vec![
                String::from("request"),
                String::from("take"),
                String::from("last_refusal"),
            ]
        );
        assert_eq!(leg.states, vec![SlotState::Refused]);
        assert!(leg.finish().is_err());
    }

    /// THE UNFULFILLED PATH: the request never published (the route
    /// ended before the handshake completed) — NON-ZERO at route end.
    #[test]
    fn capture_leg_unfulfilled_at_route_end_fails() {
        let mut leg = FrameCaptureLeg::new(vec![61]).expect("the frame list is valid");
        let mut source = ScriptedCaptureSource::new();
        source.request_outcomes.push_back(Ok(()));
        // The take polls stay empty — no publication, no refusal.
        source.take_outcomes.push_back(Ok(None));
        source.take_outcomes.push_back(Ok(None));
        leg.drive_frame(&mut source, 61).expect("the drive");
        leg.drive_frame(&mut source, 62).expect("the drive");
        leg.drive_frame(&mut source, 63).expect("the drive");
        assert_eq!(leg.states, vec![SlotState::Requested]);
        let failure = leg
            .finish()
            .expect_err("an unfulfilled slot is a non-zero exit");
        assert!(failure.contains("f61"), "{failure}");
        assert!(failure.contains("unfulfilled"), "{failure}");
    }

    /// THE NEVER-ARRIVED PATH: a listed frame beyond the route's
    /// driven frames never requests — the slot is unfulfilled at the
    /// end (the frame number is a contract violation the run names).
    #[test]
    fn capture_leg_frame_beyond_the_route_fails_at_the_end() {
        let mut leg = FrameCaptureLeg::new(vec![99999]).expect("the frame list is valid");
        let mut source = ScriptedCaptureSource::new();
        for frame in 0..5 {
            leg.drive_frame(&mut source, frame).expect("the drive");
        }
        assert!(source.calls.is_empty(), "nothing was ever requested");
        assert_eq!(leg.states, vec![SlotState::Pending]);
        assert!(leg.finish().is_err());
    }

    /// THE COLLISION-FREE ADJACENT SHAPE (the poll-before-request
    /// order): two back-to-back listed frames — the first slot's take
    /// lands BEFORE the second's request, so the single-flight policy
    /// (mirrored in the fake) never fires from the leg's sequencing.
    /// The intermediate state is pinned too: after frame 62's drive,
    /// slot 61 is FULFILLED and slot 62 merely REQUESTED (its poll
    /// comes with frame 63) — a request-before-poll ordering defect
    /// fulfils slot 62 a frame early and moves this state.
    #[test]
    fn capture_leg_adjacent_frames_poll_before_request() {
        let mut leg = FrameCaptureLeg::new(vec![61, 62]).expect("the frame list is valid");
        let mut source = ScriptedCaptureSource::new();
        source.request_outcomes.push_back(Ok(()));
        source.request_outcomes.push_back(Ok(()));
        source
            .take_outcomes
            .push_back(Ok(Some(ScriptedCaptureSource::frame(b"one".to_vec()))));
        source
            .take_outcomes
            .push_back(Ok(Some(ScriptedCaptureSource::frame(b"two".to_vec()))));
        leg.drive_frame(&mut source, 61).expect("the drive");
        leg.drive_frame(&mut source, 62).expect("the drive");
        assert_eq!(
            source.calls,
            vec![
                String::from("request"), // f61's slot
                String::from("take"),    // f61's poll — lands first
                String::from("request"), // f62's slot
            ]
        );
        assert_eq!(
            leg.states,
            vec![SlotState::Fulfilled, SlotState::Requested],
            "slot 62's copy records with frame 63 — its poll cannot precede it"
        );
        leg.drive_frame(&mut source, 63).expect("the drive");
        assert_eq!(source.calls.len(), 4);
        assert_eq!(leg.states, vec![SlotState::Fulfilled, SlotState::Fulfilled]);
        assert!(leg.finish().is_ok());
    }

    /// THE TAKE-ERROR PATH: the fence wait or the device refused — a
    /// ROUTE failure (the route's own error discipline), never a
    /// silent skip.
    #[test]
    fn capture_leg_take_error_is_a_route_failure() {
        let mut leg = FrameCaptureLeg::new(vec![61]).expect("the frame list is valid");
        let mut source = ScriptedCaptureSource::new();
        source.request_outcomes.push_back(Ok(()));
        source.take_outcomes.push_back(Err(RendererError::Vulkan(
            "wait_for_fences (capture)".into(),
        )));
        leg.drive_frame(&mut source, 61).expect("the drive");
        let error = leg
            .drive_frame(&mut source, 62)
            .expect_err("a take error fails the route");
        assert!(error.contains("f61"), "{error}");
    }

    /// THE ARGV VALUE CONTRACT (the parse side of the leg's
    /// construction contract): the rig-plan §2 shape parses; every
    /// malformed spelling is refused loudly (the E11 discipline).
    #[test]
    fn parse_capture_frames_value_contract() {
        assert_eq!(
            parse_capture_frames("61,301,601").expect("the L-B shape"),
            vec![61, 301, 601]
        );
        assert_eq!(parse_capture_frames("7").expect("a single frame"), vec![7]);
        assert_eq!(
            parse_capture_frames("0").expect("frame 0 is a valid listed frame"),
            vec![0]
        );
        for bad in [
            "", "61,", ",61", "61,,301", "x", "61,x", "61,61", "301,61", "-1", "61, 301", "61;301",
        ] {
            assert!(
                parse_capture_frames(bad).is_err(),
                "{bad:?} must be refused"
            );
        }
    }

    /// THE CONSTRUCTION CONTRACT: the empty list, the repeated frame
    /// and the descending pair are typed refusals on EVERY
    /// construction path (argv or programmatic — the census side
    /// builds programmatically).
    #[test]
    fn capture_leg_construction_refuses_empty_repeated_and_descending_frames() {
        assert!(FrameCaptureLeg::new(vec![]).is_err());
        assert!(FrameCaptureLeg::new(vec![61, 61]).is_err());
        assert!(FrameCaptureLeg::new(vec![301, 61]).is_err());
        assert!(FrameCaptureLeg::new(vec![61, 301, 601]).is_ok());
    }

    /// THE POLL-UNTIL-READY SHAPE (the Ergo review's test gap): the
    /// first two polls after the request return None (the copy has
    /// not published yet — the deferred-publication shape) and LATER
    /// frames keep polling until the capture publishes. A
    /// "poll once then give up" regression fails here, and so does a
    /// drop-detector that fires on a mere None (the slot must stay
    /// Requested across the empty polls, never Refused).
    #[test]
    fn capture_leg_polls_later_frames_until_the_capture_publishes() {
        let mut leg = FrameCaptureLeg::new(vec![61]).expect("the frame list is valid");
        let mut source = ScriptedCaptureSource::new();
        source.request_outcomes.push_back(Ok(()));
        // Two empty polls (no publication, no refusal), then the take.
        source.take_outcomes.push_back(Ok(None));
        source.take_outcomes.push_back(Ok(None));
        source
            .take_outcomes
            .push_back(Ok(Some(ScriptedCaptureSource::frame(b"late".to_vec()))));
        leg.drive_frame(&mut source, 61).expect("the drive");
        // Frame 62: the first poll — nothing yet.
        leg.drive_frame(&mut source, 62).expect("the drive");
        assert_eq!(leg.states, vec![SlotState::Requested]);
        // Frame 63: the second poll — still nothing.
        leg.drive_frame(&mut source, 63).expect("the drive");
        assert_eq!(leg.states, vec![SlotState::Requested]);
        // Frame 64: the poll takes the late publication.
        leg.drive_frame(&mut source, 64).expect("the drive");
        assert_eq!(leg.states, vec![SlotState::Fulfilled]);
        assert_eq!(
            source.calls,
            vec![
                String::from("request"),
                String::from("take"),
                String::from("last_refusal"),
                String::from("take"),
                String::from("last_refusal"),
                String::from("take"),
            ]
        );
        assert!(leg.finish().is_ok());
    }

    /// THE ROUTE-MODE CONFLICT GUARD (the Ergo review's silent-skip
    /// finding): a PROGRAMMATIC free-look + capture-frames pairing
    /// must refuse typed at run()'s entry — the free-look branch
    /// returns before the leg is ever constructed, so without the
    /// guard the route would exit 0 with no digest. The guard runs
    /// BEFORE any window or workload exists (the test needs no
    /// device: the refusal is the route's first act).
    #[test]
    fn capture_leg_route_mode_conflict_is_refused_before_any_workload() {
        let error = run(
            false,
            60,
            PresentModePreference::Auto,
            ValidationPreference::Auto,
            false,
            false,
            false,
            false,
            Some(FreeLookOptions { frames: None }),
            false,
            None,
            false,
            false,
            false,
            None,
            None,
            false,
            Some(vec![61]),
        )
        .expect_err("the free-look pairing must refuse typed");
        assert!(
            error.contains("--capture-frames requires the scripted route"),
            "the refusal carries the parse-time rule's vocabulary: {error}"
        );
        // The positive shape (free_look=None + capture_frames=Some —
        // the L-B pairing) is pinned at the argv level in main.rs's
        // corner_capture_frames_refusals/lb_shape witnesses and by
        // the leg witnesses driving FrameCaptureLeg directly;
        // invoking the full route here would open a window (no
        // device in the witness battery).
    }
}
