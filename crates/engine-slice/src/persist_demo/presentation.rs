//! Graphical startup and shutdown. Every frame-loop exit returns here for durable close.

use super::DemoOptions;
use super::soak::{confirmed_publications, publication_terminal};
use crate::soak_scenario::DEFAULT_STABILIZATION_DEADLINE_SECS;
use engine_renderer::{DemoScenePreference, DepthFormatPreference, RenderConfig};
use engine_shell::{DriverPreference, ShellConfig};

mod frames;
mod report;

/// Runs the integrated graphical demonstration (behavior *B–E* over
/// the one authoritative persisted session). The loop mirrors the
/// Stage 4 `--render --regions` skeleton exactly — the differences
/// are the orchestrated driver behind it, the `Space` action, the
/// campaign overlay block, and the single finalization site: every
/// exit path after the campaign opened (user quit, `--frames` limit,
/// OR an application-level failure — a refused tick, a render error)
/// runs the graceful durable close, with the original error preserved
/// and the close outcome reported independently.
/// The GRAPHICAL campaign demo (`--demo-persist <dir>` without
/// `--headless`) — presentation-only (E10): the SDL shell, the
/// Vulkan renderer, the region scene adapter, and the integrated
/// wall-clock soak all live here, behind the default-on
/// `presentation` feature. The headless twin shares every
/// gameplay, persistence, and replay transition with this path.
pub fn run_persist_demo(options: DemoOptions) -> Result<(), String> {
    // C3-F2A: the integrated soak REQUIRES its scenario and its
    // evidence package (the workload definition and the audit trail
    // are part of the hardware gate) — a missing configuration fails
    // visibly BEFORE anything opens (the CLI enforces the same rule;
    // this is the library's own fail-closed check).
    if options.soak_wall_seconds.is_some()
        && (options.evidence.is_none() || options.scenario.is_none())
    {
        return Err(
            "the integrated soak requires --scenario and --evidence-dir (the workload \
             definition and the evidence package are part of the hardware-gate audit)"
                .into(),
        );
    }
    let shell_config = ShellConfig {
        title: "Sektor7 original engine — Slice 0 integration demo".to_string(),
        width: 1280,
        height: 720,
        target_fps: 60,
        driver: DriverPreference::Real,
    };

    // The explicit opt-in (P3): the campaign visualization presents
    // over the Stage-2 demonstration scene, as it always has.
    let render_config = RenderConfig {
        present_mode: options.present.to_renderer(),
        validation: options.validation.to_renderer(),
        replace_pipelines: false,
        demo_scene: DemoScenePreference::Included,
        depth_format: DepthFormatPreference::Auto,
        // P5 R1 (A11): the arena budgets stay at their DEFAULTS here —
        // ..Default::default() fills today's constants (the demos'
        // populations never approach the caps).
        ..Default::default()
    };
    let mut presentation =
        crate::presentation::Presentation::captured(shell_config, render_config)?;
    let (app, renderer, _) = presentation.parts();
    renderer.set_overlay_enabled(options.overlay);

    // Device creation precedes evidence timing. Keep the graphical
    // metadata and soak settings at this call site.
    let (mut demo, launch) = super::launch::open(&options, |evidence| {
        let stats = renderer.stats();
        evidence.note_metadata("mode", "graphical");
        evidence.note_metadata("platform", std::env::consts::OS);
        evidence.note_metadata("gpu", &stats.gpu_name);
        evidence.note_metadata("device_type", &stats.device_type);
        evidence.note_metadata("vulkan_api", &stats.api_version);
        evidence.note_metadata("present_mode", &stats.present_mode);
        evidence.note_metadata("extent", &format!("{}x{}", stats.extent.0, stats.extent.1));
        evidence.note_metadata("swapchain_images", &stats.swapchain_images.to_string());
        evidence.note_metadata("validation_active", &stats.validation_active.to_string());
        evidence.note_metadata("fps_target", &options.fps.to_string());
        super::launch::record_build_and_scenario(evidence, &options);
        if let Some(seconds) = options.soak_wall_seconds {
            evidence.note_metadata("soak_wall_seconds", &seconds.to_string());
            evidence.note_metadata(
                "stabilization_deadline_secs",
                &options
                    .stabilization_deadline_secs
                    .unwrap_or(DEFAULT_STABILIZATION_DEADLINE_SECS)
                    .to_string(),
            );
        }
    })?;

    {
        let stats = renderer.stats();
        println!("Sektor7 Slice 0 — integrated interactive persistence demonstration");
        println!(
            "  campaign: {} · db {} · journal {}",
            if launch.founded {
                "founded"
            } else {
                "recovered"
            },
            launch.database.display(),
            launch.journal.display()
        );
        if let Some(anchor) = launch.anchor_revision {
            println!("  recovery anchor verified: {anchor}");
        }
        if let (Some(tick), fingerprint, config) = (
            launch.recovered_at_tick,
            launch.recovered_fingerprint.as_deref(),
            launch.recovered_config_fingerprint.as_deref(),
        ) {
            println!(
                "  recovered at tick {} · restored fingerprint {} · restored cfg {}",
                tick.as_u64(),
                fingerprint.unwrap_or("?"),
                config.unwrap_or("?")
            );
        }
        println!(
            "  device: {} {} (Vulkan {})",
            stats.device_type, stats.gpu_name, stats.api_version
        );
        println!(
            "  present: {} (supported: {}) · {} swapchain images · {}x{} · validation: {}",
            stats.present_mode,
            stats.supported_present_modes.join("/"),
            stats.swapchain_images,
            stats.extent.0,
            stats.extent.1,
            stats.validation_active
        );
        println!(
            "  controls: WASD move · mouse look · Q/E roll · R/F up/down · \
             Shift fast · Space action (the region's durable consequence \
             cycle — one at a time) · O overlay · Esc/close quit (runs the \
             graceful durable close)"
        );
    }

    let run = frames::drive_frames(app, renderer, &mut demo, &options);
    let stats = renderer.stats();
    report::print_run(&demo, stats, &run);
    let frames::FrameRun {
        loop_failure,
        soak_measurement,
        ..
    } = run;

    // THE SINGLE FINALIZATION SITE (HOLD-1): every exit path — the
    // user quit, the `--frames` limit, or the captured application
    // failure above — runs the accepted graceful close exactly once,
    // with the original error preserved and the close outcome
    // reported independently. A rendering failure never leaves the
    // campaign unclosed, and a failed close is never represented as
    // successful.
    // The timing echo and the scenario's end-of-run report, read
    // before the finalization consumes the session (the terminal
    // accounting needs the live spine).
    let timing_config = demo.config();
    let mut scenario_report = demo.scenario().map(|scenario| {
        let terminal = scenario.terminal_accounting(demo.session());
        let publications = publication_terminal(&demo);
        scenario.run_report(terminal, publications)
    });
    println!("--- campaign close ---");
    let finalization = demo.finalize(loop_failure);
    // C3-F3D: the publication workload's durable-completion proof —
    // the close's harvest, counting only the CONFIRMED dispositions
    // (an attempted or unpolled submission is never a completed
    // durable publication).
    if let Some(report) = &mut scenario_report {
        report.publication_completions = Some(confirmed_publications(&finalization.close));
    }

    report::print_close(&finalization);
    let soak_gate_failure = soak_measurement.as_ref().and_then(|measurement| {
        report::check_soak(
            &options,
            stats,
            timing_config,
            measurement,
            scenario_report.as_ref(),
            &finalization,
        )
    });
    // The combined outcome (HOLD-1): the original application error
    // first, the close outcome independent, never a success claim
    // over a failed close — then the validation findings merged in.
    let mut outcome = finalization.combined();
    for message in &stats.recent_validation {
        println!("  validation: {message}");
    }
    if stats.validation_active && stats.validation_errors > 0 {
        let validation_error = format!(
            "validation layer reported {} error(s) while active — see the messages above",
            stats.validation_errors
        );
        outcome = Err(match outcome {
            Err(existing) => format!("{existing}; AND {validation_error}"),
            Ok(()) => validation_error,
        });
    }
    // S6-C3: the workload gate composes into the same outcome — the
    // soak's verdicts are run failures, visible in the exit code.
    if let Some(failure) = soak_gate_failure {
        outcome = Err(match outcome {
            Err(existing) => format!("{existing}; AND {failure}"),
            Ok(()) => failure,
        });
    }
    if outcome.is_err() {
        println!(
            "note: instrument readings of this demonstration scene — not \
             first-game performance claims; software-ICD runs are correctness \
             smoke only, and physical graphical acceptance belongs to the \
             owner's rig."
        );
    }
    outcome
}
