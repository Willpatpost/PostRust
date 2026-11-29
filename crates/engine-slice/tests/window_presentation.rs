//! (E10: this battery drives the presentation surface — the SDL
//! shell, the Vulkan renderer, the render census, or the graphical
//! campaign route — and compiles only under the default-on
//! `presentation` feature. The headless configuration builds it as
//! an EMPTY test binary; every headless battery lives in the
//! feature-independent files.)
#![cfg(feature = "presentation")]

//! E2 (project review §E2) — the demo loops' PRESENTATION DECISION
//! driven by the real shell through the real timing policy.
//!
//! The four interactive loops (render, player, encounter, corner)
//! share one decision shape: they pass the window's minimized
//! reading to [`FrameTiming::begin_frame`] as `rendering` (the
//! camera-time gate) and branch on the same reading to suppress
//! presentation work (scene preparation, audio dispatch) while
//! suspended — while each mode keeps its own logical-time policy
//! (the campaign clock accrues the full interval; only presentation
//! stops). Before the E2 fix the loops read the per-poll `minimized`
//! EDGE as if it were the window's state, so one minimize followed
//! by empty polls re-requested rendering and camera time while still
//! minimized.
//!
//! These tests push synthetic window events through the shell's
//! public input API (the dummy video driver — no GPU, no window
//! content) and run the demos' exact decision sequence against a
//! controlled clock, pinning: no rendering or camera time on ANY
//! poll while minimized (the empty polls included), no scene
//! preparation or audio dispatch where suppressed, the exact elapsed
//! simulation time across the interval, and both orders of opposite
//! events in one batch.
//!
//! ONE test, three scenarios (the shape the harness platforms
//! impose — CI run 46289941811, the macOS job): SDL on Apple
//! platforms requires the video subsystem to be initialized by the
//! thread that first called into SDL — `SDL_InitSubSystem_REAL`
//! asserts `SDL_VideoThreadID == SDL_MainThreadID` on the
//! subsystem's 0→1 reference transition, and `SDL_MainThreadID` is
//! sticky for the process while the sdl3 wrapper's own declared-
//! thread flag resets on every full `SDL_Quit`. Three separate
//! `#[test]`s run on three harness threads: the first inits and
//! quits cleanly, and the second test's re-initialization from a
//! DIFFERENT thread trips SDL's assertion and aborts the process on
//! macOS (Linux does not compile the assertion; the engine-shell
//! suites dodge it only because the workflow runs each of those
//! tests in its own process). One test runs all three scenarios
//! sequentially on ONE thread — every scenario keeps its own fresh
//! shell and its own `FrameTiming`, and every assertion is
//! unchanged — so the 0→1 transition happens exactly once per
//! process, on the one thread that reads as main both by the
//! wrapper's flag and by SDL's. A per-platform `#[cfg]` skip or an
//! ignored-on-macOS marker would be the weakening this campaign
//! does not do; this file runs its full battery on every platform.

use std::time::{Duration, Instant};

use engine_shell::{DriverPreference, Event, ShellApp, ShellConfig, WindowEvent};
use engine_slice::frame_timing::{CAMERA_DT_CAP, FrameTiming};

fn dummy_app(title: &str) -> ShellApp {
    ShellApp::new(ShellConfig {
        title: title.to_string(),
        width: 640,
        height: 480,
        target_fps: 60,
        driver: DriverPreference::Dummy,
    })
    .expect("dummy-driver shell must initialize in headless environments")
}

fn push(app: &mut ShellApp, win_event: WindowEvent) {
    app.push_event(Event::Window {
        timestamp: 0,
        window_id: 0,
        win_event,
    })
    .expect("synthetic push");
}

/// One iteration of the shared demo-loop shape (render_demo's
/// presentation region, the form all four loops share): poll the
/// shell, make the presentation decision from the snapshot, split
/// the interval, and count the presentation work the decision
/// permits. `audio_cues` and `scene_preparations` stand in for the
/// encounter loop's `audio.play` dispatch and `frame.prepare` call —
/// the branches the demos gate on the same reading.
struct FrameDecision {
    rendering: bool,
    camera_dt: Option<Duration>,
    sim_advance: Duration,
    audio_cues: u32,
    scene_preparations: u32,
}

fn demo_frame(
    app: &mut ShellApp,
    timing: &mut FrameTiming,
    now: Instant,
    pending_cues: u32,
) -> FrameDecision {
    let snapshot = app.frame();
    // The demos' presentation decision (the E2 form): the window's
    // persistent minimized state, not the per-poll edge.
    let rendering = !snapshot.window_minimized;
    let split = timing.begin_frame(now, rendering);
    let (audio_cues, scene_preparations) = if rendering { (pending_cues, 1) } else { (0, 0) };
    FrameDecision {
        rendering,
        camera_dt: split.camera_dt,
        sim_advance: split.sim_advance,
        audio_cues,
        scene_preparations,
    }
}

/// The E2 acceptance battery: three scenarios, each on its own fresh
/// shell and clock, run sequentially on this one thread (the module
/// doc's SDL contract).
#[test]
fn minimized_state_presentation_decision_scenarios() {
    // SCENARIO 1 — the acceptance's core case: one minimize, then
    // EMPTY polls — no rendering, no camera time, no scene
    // preparation, no audio dispatch on ANY of them (the edge-only
    // shape re-requested all four on the first empty poll), while
    // the campaign clock keeps accruing exactly.
    {
        let mut app = dummy_app("e2-empty-polls");
        let origin = Instant::now();
        let mut timing = FrameTiming::new_at(CAMERA_DT_CAP, origin);
        let mut offset = Duration::ZERO;

        push(&mut app, WindowEvent::Minimized);
        let intervals = [16, 50, 50, 50];
        let mut decisions = Vec::new();
        for interval_ms in intervals {
            offset += Duration::from_millis(interval_ms);
            decisions.push(demo_frame(&mut app, &mut timing, origin + offset, 3));
        }
        assert_eq!(
            decisions.iter().filter(|d| d.rendering).count(),
            0,
            "the minimize poll AND the empty polls all suspend presentation"
        );
        assert!(
            decisions.iter().all(|d| d.camera_dt.is_none()),
            "no camera step without presentation, on every poll while minimized"
        );
        assert_eq!(
            decisions.iter().map(|d| d.scene_preparations).sum::<u32>(),
            0,
            "no scene preparation while suppressed (the branch frame.prepare lives behind)"
        );
        assert_eq!(
            decisions.iter().map(|d| d.audio_cues).sum::<u32>(),
            0,
            "no audio dispatch while suppressed (the cue callback's gate)"
        );
        assert_eq!(
            timing.total_sim_advanced(),
            Duration::from_millis(16 + 50 + 50 + 50),
            "the campaign clock accrues the full interval — no silent pause policy"
        );
        assert!(
            decisions
                .iter()
                .all(|d| d.sim_advance == Duration::from_millis(50)
                    || d.sim_advance == Duration::from_millis(16)),
            "each poll's simulation advance is its full raw interval"
        );
    }

    // SCENARIO 2 — the acceptance's full sequence: presented frames,
    // then minimize → empty polls → restore, then presented frames
    // again. Camera time returns on the restore's own poll, and the
    // elapsed simulation time across the WHOLE interval is exact —
    // the modes' logical-time policy is unchanged by the suspension.
    {
        let mut app = dummy_app("e2-full-sequence");
        let origin = Instant::now();
        let mut timing = FrameTiming::new_at(CAMERA_DT_CAP, origin);
        let mut offset = Duration::ZERO;

        let run = |app: &mut ShellApp,
                   timing: &mut FrameTiming,
                   offset: &mut Duration,
                   interval_ms: u64,
                   cues: u32|
         -> FrameDecision {
            *offset += Duration::from_millis(interval_ms);
            demo_frame(app, timing, origin + *offset, cues)
        };

        // Presented frames before the suspension.
        let first = run(&mut app, &mut timing, &mut offset, 16, 3);
        assert!(first.rendering && first.camera_dt == Some(Duration::from_millis(16)));
        assert_eq!(first.audio_cues, 3, "cues dispatch while presented");

        // The suspended interval: the minimize edge poll, two empty
        // polls, then the restore's poll.
        push(&mut app, WindowEvent::Minimized);
        for interval_ms in [50, 50, 50] {
            let suspended = run(&mut app, &mut timing, &mut offset, interval_ms, 3);
            assert!(
                !suspended.rendering && suspended.camera_dt.is_none(),
                "interval {interval_ms}: suspended"
            );
            assert_eq!(
                (suspended.audio_cues, suspended.scene_preparations),
                (0, 0),
                "no dispatch, no preparation, on the edge poll and the empty polls alike"
            );
        }
        push(&mut app, WindowEvent::Restored);
        let resumed = run(&mut app, &mut timing, &mut offset, 16, 3);
        assert!(
            resumed.rendering && resumed.camera_dt == Some(Duration::from_millis(16)),
            "camera time returns on the restore's own poll"
        );
        assert_eq!(
            resumed.audio_cues, 3,
            "audio dispatch resumes with presentation"
        );

        // The exactness acceptance: every elapsed nanosecond of the
        // interval reached the simulation, suspension included.
        assert_eq!(
            timing.total_sim_advanced(),
            Duration::from_millis(16 + 50 + 50 + 50 + 16),
            "exact elapsed simulation time across the suspended interval"
        );
    }

    // SCENARIO 3 — both ORDERS of opposite events in one batch (the
    // acceptance's ordering case, at the presentation decision):
    // minimize then restore presents (the restore is the window's
    // final word); restore then minimize suspends. The edge-only
    // shape reported the same pair either way and lost the order.
    {
        let mut app = dummy_app("e2-batch-orders");
        let origin = Instant::now();
        let mut timing = FrameTiming::new_at(CAMERA_DT_CAP, origin);

        push(&mut app, WindowEvent::Minimized);
        push(&mut app, WindowEvent::Restored);
        let decision = demo_frame(&mut app, &mut timing, origin + Duration::from_millis(16), 1);
        assert!(
            decision.rendering && decision.camera_dt.is_some(),
            "minimize then restore in one batch: the frame presents"
        );
        assert_eq!(
            (decision.audio_cues, decision.scene_preparations),
            (1, 1),
            "presentation work is not suppressed by the batch's earlier minimize"
        );

        push(&mut app, WindowEvent::Restored);
        push(&mut app, WindowEvent::Minimized);
        let decision = demo_frame(&mut app, &mut timing, origin + Duration::from_millis(33), 1);
        assert!(
            !decision.rendering && decision.camera_dt.is_none(),
            "restore then minimize in one batch: the frame suspends"
        );
        assert_eq!(
            (decision.audio_cues, decision.scene_preparations),
            (0, 0),
            "presentation work is suppressed by the batch's final minimize"
        );
    }
}
