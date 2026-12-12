//! Camera, input, fixed steps, rendering, and bounded drain at the end of the frame loop.

use super::super::{DemoOptions, PersistDemo, SoakCutoff, SoakMeasurement};
use crate::frame_timing::FrameTiming;
use crate::math;
use crate::npc::REGION_COUNT;
use crate::region_render::{build_region_scene_into, camera_presence, levels_compact};
use crate::soak_evidence::{EvidenceCollector, EvidenceRecord, FrameSample, MemorySample};
use crate::soak_scenario::{
    DEFAULT_STABILIZATION_DEADLINE_SECS, STAGE6_SCENARIO_SEED, SoakScenario,
};
use engine_core::LodLevel;
use engine_core::timing::TimingSamples;
use engine_renderer::Renderer;
use engine_shell::{InputSnapshot, Keycode, ShellApp, resident_set_kib};
use std::time::{Duration, Instant};

/// The demo's camera policy — the Stage 2/4 navigation verbatim (the
/// application owns camera policy, not the renderer). `Space` is the
/// deliberate action key; every historical binding (WASD, mouse look,
/// Q/E roll, R/F vertical, Shift sprint, O overlay, Esc quit) behaves
/// exactly as the render demo's does.
struct Camera {
    position: [f32; 3],
    yaw: f32,
    pitch: f32,
    roll: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            position: [0.0, 2.0, 9.0],
            yaw: 0.0,
            pitch: -0.12,
            roll: 0.0,
        }
    }
}

impl Camera {
    fn update(&mut self, snapshot: &InputSnapshot, app: &ShellApp, dt: f32) -> [f32; 3] {
        let look = 0.0025;
        // The shared free-flight look mapping (the post-orientation
        // hardening — identical to the render-demo camera, extracted
        // so the mouse-direction fix lives in one tested place).
        let (yaw_delta, pitch_delta) =
            crate::render_demo::free_flight_look_delta(snapshot.look_delta, look);
        self.yaw += yaw_delta;
        self.pitch = (self.pitch + pitch_delta).clamp(-1.54, 1.54);
        let roll_input = i8::from(app.is_held(Keycode::E)) - i8::from(app.is_held(Keycode::Q));
        self.roll += roll_input as f32 * 1.5 * dt;
        let speed = if app.is_held(Keycode::LShift) {
            12.0
        } else {
            4.0
        };
        let forward = math::camera_forward(self.yaw, self.pitch, self.roll);
        let right = math::camera_right(self.yaw, self.pitch, self.roll);
        let mut displacement = [0.0f32; 3];
        for axis in 0..3 {
            let delta = forward[axis] * f32::from(snapshot.move_forward) * speed * dt
                + right[axis] * f32::from(snapshot.move_strafe) * speed * dt;
            self.position[axis] += delta;
            displacement[axis] = delta;
        }
        let vertical = i8::from(app.is_held(Keycode::R)) - i8::from(app.is_held(Keycode::F));
        let vertical_delta = vertical as f32 * speed * dt;
        self.position[1] += vertical_delta;
        displacement[1] += vertical_delta;
        displacement
    }
}

/// S6-C1: one memory sample — the platform RSS where the sampler
/// exists (Linux; Windows physical runs use the external sampler —
/// S6-C4) plus the structural dormant occupancy (held obligations per
/// region) and the capture ledger's pending total. Attribution
/// metadata, never an allocation-exact per-NPC cost.
///
/// (E10: the RSS sampler is the SHELL's — the graphical loop's
/// evidence emission; the headless path's memory evidence is the
/// structural occupancy the scenario report already carries.)
fn emit_memory_evidence(demo: &PersistDemo, evidence: &EvidenceCollector) {
    let session = demo.session();
    let spine = session.spine();
    let mut held_by_region = vec![0u64; REGION_COUNT];
    for view in spine.held_view() {
        let region = usize::from(view.class.0);
        if region < REGION_COUNT {
            held_by_region[region] += 1;
        }
    }
    evidence.produce(EvidenceRecord::Memory(MemorySample {
        wall_offset_ms: evidence.wall_offset_ms(),
        rss_kib: resident_set_kib(),
        held_by_region,
        pending_total: session.director().ledger().pending_total(),
    }));
}

pub(super) struct FrameRun {
    pub(super) cpu_work: TimingSamples,
    pub(super) frame_intervals: TimingSamples,
    pub(super) frame_timing: FrameTiming,
    pub(super) presented: u64,
    pub(super) elapsed: Duration,
    pub(super) loop_failure: Option<String>,
    pub(super) soak_measurement: Option<SoakMeasurement>,
}

pub(super) fn drive_frames(
    app: &mut ShellApp,
    renderer: &mut Renderer,
    demo: &mut PersistDemo,
    options: &DemoOptions,
) -> FrameRun {
    let mut camera = Camera {
        position: [100.0, 2.0, 9.0],
        ..Camera::default()
    };
    let mut cpu_work = TimingSamples::default();
    let mut frame_intervals = TimingSamples::default();
    // The overlay's LOD-levels line cache: the compact form is rebuilt
    // only when the levels actually change (LOD transitions are rare —
    // a handful per campaign minute), never per frame.
    let mut levels_line_cache: Option<([LodLevel; REGION_COUNT], String)> = None;
    let mut presented: u64 = 0;
    // S6-C1: the evidence bookkeeping — the loop-iteration sample
    // index and the memory cadence anchor (1 s wall).
    let mut evidence_sample_index: u64 = 0;
    let mut last_memory_sample: Option<Instant> = None;
    // Each accepted action's completion is reported exactly once,
    // keyed by its start tick (a subsequent action reports
    // independently).
    let mut action_completion_printed_at: Option<u64> = None;
    // S6-C3: the tick-indexed scenario driver (opt-in; the camera
    // remains the VISUAL source while the scripted presence is the
    // AUTHORITATIVE input — the CLI requires the wall window for a
    // graphical scenario run).
    if let Some(id) = options.scenario {
        demo.attach_scenario(SoakScenario::new(
            id,
            options.scenario_seed.unwrap_or(STAGE6_SCENARIO_SEED),
            demo.session().director().config().centers,
        ));
    }
    // S6-C3 §6: the measured window begins at READINESS — after the
    // renderer, the campaign open, the evidence attach, and the
    // founding transitions — with an explicit monotonic timestamp
    // (the scenario's phase wall stamps are offsets from it).
    let mut soak_measurement: Option<SoakMeasurement> = None;
    if let Some(wall_seconds) = options.soak_wall_seconds {
        let measurement_start = Instant::now();
        if let Some(scenario) = demo.scenario_mut() {
            scenario.set_measurement_origin(measurement_start);
        }
        println!(
            "--- S6-C3 integrated soak: the measured window opens — {wall_seconds}s · \
             scenario {} (seed {}) ---",
            options.scenario.map(|id| id.as_str()).unwrap_or("?"),
            options.scenario_seed.unwrap_or(STAGE6_SCENARIO_SEED),
        );
        soak_measurement = Some(SoakMeasurement {
            wall_seconds,
            start: measurement_start,
            cutoff_reached: false,
            cutoff: None,
            drain: None,
        });
    }
    // The application-level failure captured from the loop (HOLD-1):
    // a refused tick or a render error breaks OUT of the loop into
    // the single finalization site instead of bypassing the close.
    let mut loop_failure: Option<String> = None;
    let start = Instant::now();
    let frame_interval = if options.fps == 0 {
        None
    } else {
        Some(Duration::from_secs_f64(
            1.0 / f64::from(options.fps.clamp(1, 1000)),
        ))
    };
    let mut frame_timing = FrameTiming::new();
    // The F-02 caller-held region-scene scratch buffer (the retained
    // capacity is reused every frame — no per-frame allocation).
    let mut region_scratch: Vec<engine_renderer::scene::SceneVertex> = Vec::new();

    let mut snapshot = InputSnapshot::default();
    'run: loop {
        let frame_start = Instant::now();
        let input_start = frame_start;
        app.frame_into(&mut snapshot);
        if snapshot.quit_requested || snapshot.keys_pressed.contains(&Keycode::Escape) {
            break;
        }
        if snapshot.keys_pressed.contains(&Keycode::O) {
            renderer.set_overlay_enabled(!renderer.overlay_enabled());
        }
        // THE deliberate action: one keypress → the region's full
        // durable consequence cycle (behavior *C*). A refusal (the
        // worker down, or an action still active/unsettled) is
        // reported and the run continues — the next tick fails closed
        // if the gate is genuinely down.
        if snapshot.keys_pressed.contains(&Keycode::Space) {
            match demo.excursion() {
                Ok(record) => println!("action started: {}", record.describe()),
                Err(message) => println!("action refused: {message}"),
            }
        }
        // S6-C1: the input phase — the event pump plus the key
        // handling above, the first of the separately labeled frame
        // phases.
        let input_ms = input_start.elapsed().as_secs_f64() * 1000.0;

        // S6-C3 §6: the measured wall boundary — at the cutoff, NO
        // further wall time accrues and no further scripted inputs
        // apply: the loop breaks BEFORE this frame's interval reaches
        // the accumulator, and the distinct post-soak phase below
        // settles the already-accrued debt with zero new wall time.
        if let Some(measurement) = soak_measurement.as_mut()
            && Instant::now() >= measurement.start + Duration::from_secs(measurement.wall_seconds)
        {
            measurement.cutoff_reached = true;
            break;
        }

        // `rendering` follows the window's PERSISTENT minimized state
        // (E2, the X3 carry): the state, not the per-poll edge — one
        // minimize then empty polls stays suspended until a restore;
        // the campaign clock keeps accruing either way.
        let split = frame_timing.begin_frame(frame_start, !snapshot.window_minimized);
        frame_intervals.record(split.sim_advance);
        evidence_sample_index += 1;

        if snapshot.window_minimized {
            // The campaign clock keeps advancing while the application
            // runs — no silent pause policy (the accepted discipline).
            let sim_start = Instant::now();
            if let Err(error) = demo.advance(split.sim_advance) {
                loop_failure = Some(format!("the authoritative tick refused: {error:?}"));
                break 'run;
            }
            let sim_ms = sim_start.elapsed().as_secs_f64() * 1000.0;
            if let Some(evidence) = demo.evidence() {
                evidence.produce(EvidenceRecord::Frame(FrameSample {
                    sample: evidence_sample_index,
                    wall_offset_ms: evidence.wall_offset_ms(),
                    interval_ms: split.sim_advance.as_secs_f64() * 1000.0,
                    presented: false,
                    recreated: false,
                    deferred: false,
                    cpu_work_ms: None,
                    input_ms: Some(input_ms),
                    sim_ms: Some(sim_ms),
                    render_ms: None,
                    poll_ms: None,
                    gpu_ms: None,
                }));
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }

        let camera_dt = split.camera_dt.unwrap_or_default().as_secs_f32();
        let camera_displacement = camera.update(&snapshot, app, camera_dt);
        demo.set_presence_sample(camera_presence(
            camera.position,
            camera_displacement,
            camera_dt,
        ));

        // Fixed-step advance of the ONE authoritative session (the
        // camera is the live, frame-sampled presence source — the same
        // genuinely cadence-dependent external input as `--regions`;
        // the deliberate action's excursion overrides it while
        // active).
        let sim_start = Instant::now();
        if let Err(error) = demo.advance(split.sim_advance) {
            loop_failure = Some(format!("the authoritative tick refused: {error:?}"));
            break 'run;
        }
        let sim_ms = sim_start.elapsed().as_secs_f64() * 1000.0;
        // S6-C1: the persistence poll phase — the tracked
        // publication's nonblocking check.
        let poll_start = Instant::now();
        demo.poll();
        let poll_ms = poll_start.elapsed().as_secs_f64() * 1000.0;

        if let Some(action) = demo.action()
            && action.phase.is_terminal()
            && action_completion_printed_at != Some(action.started_at)
        {
            action_completion_printed_at = Some(action.started_at);
            println!("action completed: {}", action.describe());
        }

        // S6-C1: the render phase — the derived scene, the overlay
        // text, and the frame submission (CPU-side; the GPU duration
        // arrives separately through the timestamp result).
        let render_start = Instant::now();
        // The derived scene: read-only over the authoritative world
        // (rendering stays strictly downstream of authoritative
        // state — the excursion's LOD cycle is visible as the plates
        // and proxies change). The F-02 scratch form: the buffer is
        // held across frames (the retained capacity is reused — no
        // per-frame allocation; the geometry is identical).
        {
            let session = demo.session();
            build_region_scene_into(
                &mut region_scratch,
                &session.director().levels(),
                session.spine().world(),
                session.director().config(),
            );
        }
        let region_scene = &region_scratch;

        let (width, height) = renderer.stats().extent;
        let aspect = if height == 0 {
            16.0 / 9.0
        } else {
            width as f32 / height as f32
        };
        let view = math::camera_view(camera.position, camera.yaw, camera.pitch, camera.roll);
        let projection = math::perspective(std::f32::consts::FRAC_PI_3, aspect, 0.1, 400.0);
        let view_proj = math::mul(&projection, &view);

        let overlay_text = renderer.overlay_enabled().then(|| {
            let elapsed = start.elapsed().as_secs_f64().max(0.001);
            let stats = renderer.stats();
            let session = demo.session();
            let spine = session.spine();
            let sim_stats = spine.stats();
            let mut text = format!(
                "Sektor7 Slice 0 - integration demo\nFPS {:.0} (cpu work p95 {:.2} ms / gpu p95 {:.2} ms)\npresent {} / {}x{} / {} images / recreations {}\n{} {} / Vulkan {}\nvalidation {} (err {} / warn {})\nsim tick {} @ {} Hz · out {} · ev/s {:.0}\nnear/far {}/{} · pend {} · blk {} · late {} · bud-exh {}\nwm {} / {}\ncam ({:.1}, {:.1}, {:.1}) yaw {:.2} pitch {:.2}",
                presented as f64 / elapsed,
                cpu_work.percentile_ms(0.95),
                stats.gpu_ms_p95(),
                stats.present_mode,
                width,
                height,
                stats.swapchain_images,
                stats.swapchain_recreations,
                stats.device_type,
                stats.gpu_name,
                stats.api_version,
                stats.validation_active,
                stats.validation_errors,
                stats.validation_warnings,
                spine.clock(),
                demo.config().tick_rate_hz,
                demo.outstanding_ticks(),
                sim_stats.executed as f64 / elapsed,
                spine.near_pending_count(),
                spine.far_pending_count(),
                spine.pending_count(),
                spine.blocked_count(),
                sim_stats.late_executions,
                sim_stats.budget_exhausted_ticks,
                spine
                    .processed_through()
                    .map(|tick| tick.as_u64().to_string())
                    .unwrap_or_else(|| "none".into()),
                spine
                    .max_executed_due()
                    .map(|tick| tick.as_u64().to_string())
                    .unwrap_or_else(|| "none".into()),
                camera.position[0],
                camera.position[1],
                camera.position[2],
                camera.yaw,
                camera.pitch,
            );
            let director = session.director();
            let diagnostics = director.diagnostics();
            let levels = director.levels();
            if levels_line_cache
                .as_ref()
                .is_none_or(|(prev, _)| *prev != levels)
            {
                levels_line_cache = Some((levels, levels_compact(&levels)));
            }
            let levels_line = levels_line_cache
                .as_ref()
                .map(|(_, text)| text.as_str())
                .unwrap_or("");
            text.push_str(&format!(
                "\nregions {levels_line}\nact {} · deact {} · invalid {} · recon {}\ncaptured {} · reapplied {} · act-lat p50 {:.2} / p95 {:.2} ms",
                diagnostics.activations,
                diagnostics.deactivations,
                diagnostics.invalid_transitions,
                diagnostics.reconstructed_activities,
                diagnostics.captured_deltas,
                diagnostics.reapplied_deltas,
                director.activation_latency_percentile(0.50),
                director.activation_latency_percentile(0.95),
            ));
            // The truthful campaign block (behavior *D*): every line
            // derives from the actual lifecycle surfaces — read
            // through the borrowed view (zero per-frame clones).
            let status = demo.status_view();
            text.push_str(&format!(
                "\n--- campaign ---\n{} · worker {} · tier {:?}\ntick {} · phase {} · captures pending {} · applied {}\npub pending {} @ {} · last {}\nrefusal {:?} · capture-err {}\ncommit {}\nconfirmed {}\naction {}",
                if status.founded { "founded" } else { "recovered" },
                if status.worker_healthy { "healthy" } else { "DOWN" },
                status.tier,
                status.tick.as_u64(),
                if status.phase_active { "active" } else { "SUSPENDED" },
                status.captures_pending,
                status.captures_applied,
                status.pending_publications,
                status
                    .publication_capture_tick
                    .map(|tick| tick.to_string())
                    .unwrap_or_else(|| "-".into()),
                status
                    .publication
                    .map(|state| state.label())
                    .unwrap_or_else(|| "none".into()),
                status.last_refusal,
                status.last_capture_error.unwrap_or("none"),
                status.last_commit.unwrap_or("none yet"),
                status
                    .confirmed_revision
                    .map(|revision| revision.to_string())
                    .unwrap_or_else(|| "none yet".into()),
                status
                    .action
                    .map(|record| record.describe())
                    .unwrap_or_else(|| "idle — Space starts the region's consequence cycle".into()),
            ));
            text
        });

        let frame_result = match renderer.render_frame(
            &view_proj,
            region_scene,
            overlay_text.as_deref(),
            app.window().size_in_pixels(),
        ) {
            Ok(result) => result,
            Err(error) => {
                loop_failure = Some(format!("{error}"));
                break 'run;
            }
        };
        let render_ms = render_start.elapsed().as_secs_f64() * 1000.0;

        // S6-C1: the per-iteration frame sample — raw (unclamped)
        // values, the presented/recreated/deferred flags, the four
        // CPU phases, and the GPU timestamp result verbatim (`null`
        // when unsupported — never a substituted zero). The memory
        // cadence rides the same guard (1 s wall).
        if let Some(evidence) = demo.evidence() {
            evidence.produce(EvidenceRecord::Frame(FrameSample {
                sample: evidence_sample_index,
                wall_offset_ms: evidence.wall_offset_ms(),
                interval_ms: split.sim_advance.as_secs_f64() * 1000.0,
                presented: frame_result.presented,
                recreated: frame_result.recreated,
                deferred: frame_result.deferred,
                cpu_work_ms: frame_result
                    .presented
                    .then(|| frame_start.elapsed().as_secs_f64() * 1000.0),
                input_ms: Some(input_ms),
                sim_ms: Some(sim_ms),
                render_ms: Some(render_ms),
                poll_ms: Some(poll_ms),
                gpu_ms: frame_result.gpu_render_ms,
            }));
            let sample_memory = match last_memory_sample {
                None => true,
                Some(last) => last.elapsed() >= Duration::from_secs(1),
            };
            if sample_memory {
                emit_memory_evidence(demo, evidence);
                last_memory_sample = Some(Instant::now());
            }
        }

        if frame_result.deferred {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }

        if frame_result.presented {
            presented += 1;
            cpu_work.record(frame_start.elapsed());
        }
        if let Some(limit) = options.frames
            && presented >= limit
        {
            break;
        }
        if let Some(interval) = frame_interval {
            // Hybrid pacing (perf batch 3): the shared sleep+spin form.
            engine_shell::pace_until(frame_start + interval);
        }
    }

    // S6-C3 §6: the corrected time-debt termination protocol. The
    // cutoff state is recorded FIRST (the in-window truth — the
    // coverage observed INSIDE the measured window, never the
    // post-soak catch-up), then the distinct post-soak stabilization
    // phase drains the ALREADY-ACCRUED fixed-step debt through the
    // accepted tick path with NO additional wall-time accrual
    // (`advance(Duration::ZERO)` — the pinned no-new-time drain
    // primitive), under the separately configured bounded deadline.
    // Unexecuted fixed-step debt is NOT a canonical recovered
    // obligation (the recovery initializes the accumulator anew), so
    // draining it here is the only honest completion; a debt that
    // cannot drain by the deadline marks the workload gate
    // FAILED/INCOMPLETE with the remainder reported — never silently
    // discarded, never a manufactured success.
    if let Some(measurement) = soak_measurement.as_mut() {
        measurement.cutoff = Some(SoakCutoff {
            wall_duration_ms: measurement.start.elapsed().as_secs_f64() * 1000.0,
            campaign_tick: demo.session().clock().as_u64(),
            // X2 coordination note (SIM-01): the soak report schema's
            // u32 debt field saturates at the boundary — the driver's
            // own accounting stays wide; in-domain values are
            // byte-identical.
            outstanding_debt: demo.outstanding_ticks().min(u64::from(u32::MAX)) as u32,
            // C3-F5A: the IN-WINDOW scripted count — the scenario's
            // own counter at the cutoff, before any drain tick runs.
            scenario_tick_at_cutoff: demo
                .scenario()
                .map(|scenario| scenario.scenario_tick())
                .unwrap_or(0),
            coverage: demo.scenario().map(|scenario| scenario.coverage()),
        });
        let deadline_secs = options
            .stabilization_deadline_secs
            .unwrap_or(DEFAULT_STABILIZATION_DEADLINE_SECS);
        let drain = demo.drain_bounded(deadline_secs);
        // A drain tick refusal is an application failure routed
        // through the single finalization site (the workload gate
        // itself reads the drain outcome through `soak_drain_gate`).
        if let Some(refusal) = &drain.refused
            && loop_failure.is_none()
        {
            loop_failure = Some(refusal.clone());
        }
        measurement.drain = Some(drain);
    }

    let elapsed = start.elapsed();

    FrameRun {
        cpu_work,
        frame_intervals,
        frame_timing,
        presented,
        elapsed,
        loop_failure,
        soak_measurement,
    }
}
