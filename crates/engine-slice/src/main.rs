//! Interactive slice binary: the Stage 0 stdin CLI for `engine-core`, the
//! Stage 1 SDL3 shell modes (`--window`, `--window --dummy`,
//! `--soak <secs>`), the Stage 2 Vulkan render demo (`--render`, with
//! `--present auto|fifo|mailbox|immediate`, `--fps <1-1000>|uncapped`
//! (numeric `0` is refused with an error — it previously clamped to a
//! silent 1 FPS, the F-09 correction),
//! `--frames <n>`, `--no-overlay`, `--validation auto|on|off`,
//! `--simulate-resize`, `--sim-budget <n>`, `--sim-near-reserve <n>`,
//! and the Stage 4 region visualization `--regions` with the
//! pipeline-replacement verification scenario `--replace-pipelines`),
//! and the Stage 3 headless simulation (`--sim`, with `--seed`,
//! `--ticks`, `--budget`, `--near-reserve`, `--rate`, `--cadence
//! <hz>|irregular`, and the Stage 4 region scenarios `--presence
//! stationary|walk|tour`), and the Stage 5 Batch 1 canonical-save
//! self-test (`--save-selftest`: the fixed demo scenario's save length
//! and FNV-1a digest over the canonical bytes), and the Slice 0
//! integration demonstration (`--demo-persist <dir>`: ONE
//! authoritative, persistently-orchestrated campaign behind the
//! render loop — founded-and-anchored or recovered from the durable
//! state, the Space action on the nearest citizen, the truthful
//! pending-vs-confirmed persistence overlay, and the graceful durable
//! close on exit; `--headless --ticks <n> [--action-at <tick>]` runs
//! the same lifecycle deterministically without a GPU).
//!
//! Dispatch shape (E11, the project-review CLI audit): argv is
//! collected ONCE and parsed ONCE into a typed [`Command`] with
//! per-mode options — mode selection, value validation, and the
//! relational rules all complete inside [`parse_command`], BEFORE any
//! store, window, or workload initialization in `main`'s dispatch.
//! Exactly one mode flag is accepted (two different mode flags are
//! the ambiguous selection the old cascade silently resolved by
//! order — `--fingerprint-selftest --sim --ticks 1` used to print
//! only the selftest); malformed and missing values are refused with
//! a nonzero exit instead of silently retaining the mode's default
//! (`--sim --ticks invalid` used to exit 0 after the 600-tick
//! default); unknown options are refused instead of ignored (the
//! `--corner`/`--scene` precedent, now shared by every mode); and the
//! automation modes with resolvable options print their resolved
//! settings before the run (see DECISIONS.md#e11-command-line for
//! the compatibility decisions, including the FPS strictness choice
//! and the kept house clamps). The FPS, present-mode, validation,
//! and finite-duration parsers are shared across modes. New modes
//! extend the [`Command`] enum and its parser; guard clauses that
//! must precede mode dispatch (like the integrated-soak flag check
//! at the top of [`parse_command`]) stay ahead of it.

use std::io::{self, Write};
use std::path::PathBuf;

use engine_slice::region::PresenceScenario;
use engine_slice::session::{Outcome, Session, run_selftest};
#[cfg(feature = "presentation")]
use engine_slice::window_demo;

/// The FPS parser shared by every graphical mode (`--render`,
/// `--demo-persist`, `--corner`, `--scene`, `--player`, `--playable`,
/// `--encounter`, `--combat`). `uncapped` selects zero pacing (real
/// rendering every iteration — the measurement form); a numeric
/// target is 1..=1000 (values above 1000 clamp — the pre-existing
/// house-clamp behavior the unit battery pins). Numeric `0` is
/// REFUSED with the direction to `uncapped` — the F-09 correction:
/// `0` previously clamped to 1, silently pacing a supposedly
/// uncapped measurement run at 1 FPS. Any other text is REFUSED
/// (E11): the old lenient contract returned `Ok(None)` — silently
/// keep the 60 default — which let a typo pace a supposedly uncapped
/// measurement. The strict refusal is corner's pre-E11 message,
/// now shared by every mode; interactive and automation callers get
/// the same strictness (the documented compatibility decision — see
/// DECISIONS.md#e11-command-line).
fn parse_fps(value: &str) -> Result<u32, &'static str> {
    if value == "uncapped" {
        return Ok(0);
    }
    match value.parse::<u32>() {
        Ok(0) => Err(
            "--fps 0 is not a frame-rate target: numeric values are 1..=1000 \
             (0 used to silently clamp to 1 FPS); use `--fps uncapped` for \
             unpaced measurement runs",
        ),
        Ok(fps) => Ok(fps.clamp(1, 1000)),
        Err(_) => Err("--fps requires 1-1000 or uncapped"),
    }
}

/// The present-mode parser shared by every graphical mode (E10: the
/// preference lives in the always-compiled
/// `engine_slice::presentation_options` mirror — the acceptance map
/// and the Debug formatting are the renderer's own, so the refusal
/// messages and the resolved-settings prints are byte-identical in
/// every configuration; the renderer's enum is only ever touched at
/// renderer construction, behind the presentation feature).
fn parse_present(
    value: &str,
) -> Result<engine_slice::presentation_options::PresentModePreference, &'static str> {
    engine_slice::presentation_options::PresentModePreference::parse(value)
        .ok_or("--present requires auto, fifo, mailbox or immediate")
}

/// The validation parser shared by every graphical mode (the same
/// E10 mirror as [`parse_present`]).
fn parse_validation(
    value: &str,
) -> Result<engine_slice::presentation_options::ValidationPreference, &'static str> {
    engine_slice::presentation_options::ValidationPreference::parse(value)
        .ok_or("--validation requires auto, on or off")
}

/// The finite-duration parser (corner's `--day-night` contract) —
/// (E10: corner is presentation-only, so its parser travels with it):
/// a positive finite number of seconds, refused loudly — never a
/// silent clamp, never a NaN/`inf` acceptance.
#[cfg(feature = "presentation")]
fn parse_positive_seconds(flag: &str, value: &str) -> Result<f32, String> {
    let period = value
        .parse::<f32>()
        .map_err(|_| format!("{flag} requires a numeric period"))?;
    if !period.is_finite() || period <= 0.0 {
        return Err(format!(
            "{flag} requires a positive finite period in seconds"
        ));
    }
    Ok(period)
}

/// A whole-number value with no clamp (seeds, deliberate tick
/// positions): malformed text is refused with the flag and the
/// offending value.
fn parse_u64(flag: &str, value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("{flag} requires a whole number (got \"{value}\")"))
}

/// A `u32` value with no clamp (`--sim --near-reserve`, whose raw
/// value is the historical contract).
fn parse_u32(flag: &str, value: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .map_err(|_| format!("{flag} requires a whole number (got \"{value}\")"))
}

/// The house tick/frame count (the pinned clamp window): malformed
/// text is refused loudly; a parseable count clamps into
/// 1..=1_000_000 — the documented pre-existing contract the unit
/// battery pins (0 clamps to 1, never a refusal).
fn parse_tick_count(flag: &str, value: &str) -> Result<u64, String> {
    let count = value
        .parse::<u64>()
        .map_err(|_| format!("{flag} requires an integer count (got \"{value}\")"))?;
    Ok(count.clamp(1, 1_000_000))
}

/// The region-budget count (`--budget`, `--sim-budget`,
/// `--sim-near-reserve`): malformed text refused; parseable values
/// clamp into 1..=100_000 (the pre-existing window).
fn parse_budget_count(flag: &str, value: &str) -> Result<u32, String> {
    let count = value
        .parse::<u32>()
        .map_err(|_| format!("{flag} requires an integer count (got \"{value}\")"))?;
    Ok(count.clamp(1, 100_000))
}

/// A hertz target (`--rate`, `--cadence`): malformed text refused;
/// parseable values clamp into 1..=1000 (the pre-existing window).
fn parse_hertz(flag: &str, value: &str) -> Result<u32, String> {
    let hz = value
        .parse::<u32>()
        .map_err(|_| format!("{flag} requires a hertz count (got \"{value}\")"))?;
    Ok(hz.clamp(1, 1000))
}

/// The Stage 4 scripted presence scenarios (`--sim --presence`):
/// the three authored scripts with their pinned parameters.
fn parse_presence(value: &str) -> Result<PresenceScenario, String> {
    match value {
        "stationary" => Ok(PresenceScenario::Stationary {
            position: (100.0, 0.0),
        }),
        "walk" => Ok(PresenceScenario::Walk {
            from: (100.0, 0.0),
            to: (-100.0, 0.0),
            ticks: 300,
        }),
        "tour" => Ok(PresenceScenario::Tour {
            ticks_per_region: 75,
        }),
        _ => Err(format!(
            "--presence requires stationary, walk or tour (got \"{value}\")"
        )),
    }
}

/// The argument cursor: one forward pass over the tokens after
/// argv[0] (options may appear before or after their mode keyword —
/// the historical shape). Reading a value through [`Tokens::value`]
/// refuses the missing-value shape every lenient mode used to
/// silently skip.
struct Tokens<'a> {
    args: &'a [String],
    index: usize,
}

impl<'a> Tokens<'a> {
    fn new(args: &'a [String]) -> Self {
        Tokens { args, index: 0 }
    }

    fn starting_at(args: &'a [String], index: usize) -> Self {
        Tokens { args, index }
    }

    fn next_token(&mut self) -> Option<&'a str> {
        let token = self.args.get(self.index).map(String::as_str);
        if token.is_some() {
            self.index += 1;
        }
        token
    }

    fn value(&mut self, flag: &str) -> Result<&'a str, String> {
        self.next_token()
            .ok_or_else(|| format!("{flag} requires a value"))
    }
}

/// Every mode selector token. Exactly one may be present (a repeated
/// keyword is the historical no-op; two DIFFERENT keywords are the
/// ambiguous selection the cascade used to resolve silently by
/// order — E11 refuses it instead). Returns the token itself (every
/// accepted spelling is one of the literals below).
fn mode_keyword(token: &str) -> Option<&str> {
    match token {
        "--fingerprint-selftest"
        | "--save-selftest"
        | "--replay-record"
        | "--replay-verify"
        | "--replay-seek"
        | "--replay-batch"
        | "--replay-timeline"
        | "--workflow-strip"
        | "--stdin"
        | "--sim"
        | "--demo-persist"
        | "--app"
        | "--scene"
        | "--corner"
        | "--render"
        | "--player"
        | "--player-headless"
        | "--playable"
        | "--playable-headless"
        | "--encounter"
        | "--encounter-headless"
        | "--encounter-failure-headless"
        | "--encounter-wave-headless"
        | "--encounter-wave-failure-headless"
        | "--combat"
        | "--combat-headless"
        | "--combat-failure-headless"
        | "--window"
        | "--soak"
        | "--benchmark-perf-sweep"
        | "--benchmark-persistence"
        | "--benchmark-instrumentation"
        | "--benchmark-entity-scale"
        | "--benchmark-locomotion"
        | "--benchmark-behavior"
        | "--benchmark-ripple-visibility"
        | "--benchmark-sustained-load"
        | "--benchmark-render"
        | "--benchmark-encounter"
        | "--sustained-load-full-matrix"
        | "--sustained-load-capacity-envelope" => Some(token),
        _ => None,
    }
}

/// The benchmark suite commands: no per-mode options (the workload
/// IS the mode; each suite prints its own resolved identity and
/// settings in its output).
enum Benchmark {
    Persistence,
    Instrumentation,
    EntityScale,
    Locomotion,
    Behavior,
    // E10: the ripple-visibility diagnostic reads the rain layer's
    // renderer-facing state (the corner weather module) — gated with
    // the presentation surface it measures.
    #[cfg(feature = "presentation")]
    RippleVisibility,
    SustainedLoad,
    FullMatrix,
    CapacityEnvelope,
    // E10: the two render-path benchmark suites (the per-frame
    // derived-render CPU benchmark and the graphical encounter
    // benchmark) measure renderer-side work — they live behind the
    // presentation feature with the routes they drive.
    #[cfg(feature = "presentation")]
    Render,
    #[cfg(feature = "presentation")]
    Encounter,
}

/// `--sim` — the Stage 3 headless simulation's typed options.
struct SimArgs {
    npc_config: engine_slice::npc::NpcConfig,
    sim_config: engine_slice::sim::SimConfig,
    ticks: u64,
    cadence_hz: u32,
    presence: Option<PresenceScenario>,
}

/// `--demo-persist` — the fully resolved campaign options: the soak
/// flags parsed and validated, the evidence config built, and the
/// headless horizon default applied, all before dispatch touches a
/// store or window.
struct DemoPersistArgs {
    options: engine_slice::persist_demo::DemoOptions,
}

/// `--scene` — the garage route's typed options (E10: the route is
/// presentation-only; the headless build refuses the mode at parse
/// time with the feature message).
#[cfg(feature = "presentation")]
struct SceneArgs {
    wet: bool,
    frames: Option<u64>,
    present: engine_slice::presentation_options::PresentModePreference,
    validation: engine_slice::presentation_options::ValidationPreference,
}

/// `--corner` — the full lit city route's typed options (the
/// `corner_demo::run` parameter set). (E10: presentation-only.)
#[cfg(feature = "presentation")]
struct CornerArgs {
    night: bool,
    fps: u32,
    present: engine_slice::presentation_options::PresentModePreference,
    validation: engine_slice::presentation_options::ValidationPreference,
    populated: bool,
    proxy_reference: bool,
    proxy_instanced: bool,
    shadows: bool,
    free_look: bool,
    free_look_frames: Option<u64>,
    sky: bool,
    day_night: Option<f32>,
    post: bool,
    wet: bool,
    behavior: bool,
    weather: Option<String>,
    ripple_decimation: Option<u32>,
    audio: bool,
    /// The DE-4 capture harness leg (rig-plan §2): the fixed route
    /// frames at which the scripted route requests a frame capture
    /// and digests the published texel bytes.
    capture_frames: Option<Vec<u64>>,
}

/// `--encounter` — the courtyard demo's typed options (E10: the
/// INTERACTIVE courtyard is presentation-only; the deterministic
/// headless scenarios stay always-compiled).
#[cfg(feature = "presentation")]
struct EncounterArgs {
    options: engine_slice::encounter_demo::EncounterOptions,
    hud_scale: f32,
}

#[cfg(feature = "sqlite")]
enum ProjectAction {
    New,
    Open,
    Move {
        id: u64,
        translation: [f32; 3],
    },
    /// THE SCRIPTED BIND SURFACE: bind one EXISTING registered sign
    /// identity to one object through the shared command
    /// (`ProjectService::bind_sign` — the same implementation the
    /// hub's human bind form drives; the assignment door the
    /// active-sign cold-start battery proved).
    BindSign {
        id: u64,
        sign: engine_slice::app::AssetRef,
    },
    Route(engine_slice::app::play::RoomGoal),
    /// Read the durable active assignment without changing the project.
    ActiveSign {
        id: u64,
    },
}

/// The one parsed command (E11): typed per-mode options, validated
/// in full before any store, window, or workload initialization.
enum Command {
    Help,
    Stdin,
    FingerprintSelftest,
    SaveSelftest,
    /// D2-R4-debug: record the canonical transferable bug-report
    /// package into the named directory (the report plus the copied
    /// authorized asset).
    ReplayRecord {
        root: PathBuf,
    },
    /// D2-R4-debug: verify a package offline in this fresh process —
    /// the verdict (match, or the first divergent tick/domain) goes
    /// to stdout with its exit code.
    ReplayVerify {
        root: PathBuf,
    },
    /// REPLAY-2: seek a package to a target tick — resume from the
    /// nearest retained checkpoint at or below the target, replay
    /// forward to it exactly, and report the verdict (match, or the
    /// first divergent tick/domain in the seek domain).
    ReplaySeek {
        root: PathBuf,
        tick: u64,
    },
    /// The D5 ruling's batch door: ONE package open (the shared
    /// read-only session — the generation identity prints once), then
    /// every target's verdict over the held generation; the exit code
    /// is the first non-zero among the seeks' (0 when every target
    /// matched).
    ReplayBatch {
        root: PathBuf,
        ticks: Vec<u64>,
    },
    /// The D5 ruling's keyboard timeline door: a key script from
    /// stdin drives the timeline controller over the shared session —
    /// the ONE verdict path (the same answers the agent CLI gets);
    /// every press answers with the machine-checkable state + the
    /// fixed-width strip (the fixed-size capture form).
    ReplayTimeline {
        root: PathBuf,
    },
    /// WS (the wave-3 workflow strip): the keyboard-operable human
    /// strip over the SAME session as the timeline door — the view
    /// layer adds explicit focus, the proven-range rendering, the
    /// visible first-failure/cancellation/late-answer ledger, the
    /// fixed-size capture block, and the machine-readable JSON panel.
    /// Additive: no existing door's behavior changes.
    WorkflowStrip {
        root: PathBuf,
    },
    Benchmark(Benchmark),
    PerfSweep {
        cell: String,
    },
    Sim(SimArgs),
    DemoPersist(Box<DemoPersistArgs>),
    #[cfg(all(feature = "sqlite", feature = "presentation"))]
    AppHub,
    #[cfg(feature = "sqlite")]
    AppProject {
        action: ProjectAction,
        root: PathBuf,
    },
    // E10: the interactive/window modes — the payloads are
    // presentation-typed options, so the variants exist only under
    // the default-on `presentation` feature; a headless build
    // recognizes every mode keyword below and refuses it at parse
    // time with the feature message instead.
    #[cfg(feature = "presentation")]
    Scene(SceneArgs),
    #[cfg(feature = "presentation")]
    Corner(Box<CornerArgs>),
    #[cfg(feature = "presentation")]
    Render(engine_slice::render_demo::RenderOptions),
    #[cfg(feature = "presentation")]
    Player(engine_slice::player_demo::PlayerOptions),
    PlayerHeadless {
        ticks: u64,
        script: engine_slice::player_demo::HeadlessScript,
    },
    #[cfg(feature = "presentation")]
    Playable(engine_slice::playable_demo::PlayableOptions),
    PlayableHeadless,
    #[cfg(feature = "presentation")]
    Encounter(EncounterArgs),
    EncounterHeadless,
    EncounterFailureHeadless,
    EncounterWaveHeadless,
    EncounterWaveFailureHeadless,
    #[cfg(feature = "presentation")]
    Combat(engine_slice::combat_demo::CombatOptions),
    CombatHeadless,
    CombatFailureHeadless,
    #[cfg(feature = "presentation")]
    Window {
        dummy: bool,
        /// The real-driver run's own frame bound (`--frames`; None
        /// runs until quit — SHELL-27).
        frames: Option<u64>,
    },
    #[cfg(feature = "presentation")]
    Soak {
        seconds: u64,
        real: bool,
    },
}

/// The headless build's presentation-mode refusal (E10): the mode
/// keyword is still RECOGNIZED (a typo'd flag stays a loud unknown-
/// option refusal, never a fall-through to the stdin prompt), but
/// the route itself is compile-time absent — the message names the
/// feature and the modes that REMAIN available, instead of the
/// SDL/Vulkan environment error a linked-but-headless machine would
/// otherwise produce.
#[cfg(not(feature = "presentation"))]
fn presentation_refusal(mode: &str) -> String {
    format!(
        "the {mode} mode requires the `presentation` feature (this engine-slice build is \
         headless: simulation, persistence, replay, and selftest modes remain available; \
         rebuild with the presentation feature for the window/renderer modes)"
    )
}

/// The headless build's no-mode refusal (the 2026-12-02 front-door
/// ruling): zero arguments selects the project hub — a presentation
/// surface this build compiles out — so the parse refuses typed in
/// the E10 `presentation_refusal` vocabulary (name what this build
/// is, name the modes that REMAIN available) instead of silently
/// falling back to the stdin prompt the historical default was.
/// `--stdin` stays named: the prompt is pure CPU and remains
/// headless-reachable through its explicit flag.
#[cfg(not(feature = "presentation"))]
fn no_mode_headless_refusal() -> String {
    "no mode selected: the project hub requires the `presentation` \
     feature (this engine-slice build is headless: simulation, \
     persistence, replay, and selftest modes remain available, and \
     --stdin opens the interactive workbench prompt; rebuild with \
     the presentation feature for the project hub)"
        .to_owned()
}

/// The option-less commands (selftests, benchmark suites, scripted
/// headless scenarios): any extra token is a typo'd option and is
/// refused loudly (the cascade silently ignored them — a typo could
/// silently benchmark a different workload).
fn no_option_mode(mode: &str, args: &[String], command: Command) -> Result<Command, String> {
    for token in args.iter().map(String::as_str) {
        if token != mode {
            return Err(format!(
                "unrecognized option {token} for {mode} (the command takes no options)"
            ));
        }
    }
    Ok(command)
}

/// Parses argv (including argv[0]) into exactly one command. This is
/// the SINGLE parse pass (E11): help precedence, the integrated-soak
/// guard, mode selection, option validation, and the relational
/// rules all complete here — before any store, window, or workload
/// initialization in `main`'s dispatch.
/// The create/open arms' success line: the project's FIRST object
/// (a fresh project's born object — the two lifecycle modes' own
/// contract; the MOVE arm reports the changed object instead, the
/// E03 law). Gated to the app-project arms' own composition
/// (`ProjectService` exists only there — an ungated reference
/// broke the sqlite-off binary builds, the #301 CI's slice leg).
#[cfg(feature = "sqlite")]
fn first_object_line(project: &engine_slice::app::ProjectService, status: &str) -> String {
    let object = project.object();
    // TRS-EXP item 3: the condition exposed to the CLI — a
    // document carrying a zero scale axis (a legacy state the
    // history route can legitimately return to) appends the
    // warning line naming the repair path.
    let zero_scaled = project
        .document()
        .objects()
        .iter()
        .filter(|object| object.scale.contains(&0.0))
        .count();
    let warning = if zero_scaled == 0 {
        String::new()
    } else {
        format!(
            "\nwarning: {zero_scaled} object(s) carry a zero scale axis (a legacy \
             state) — repair with a nonzero scale"
        )
    };
    format!(
        "{status} project {:?} at {} (tick {})\nobject {} {:?} at {:?}{warning}",
        project.name(),
        project.root().display(),
        project.clock_tick(),
        object.id,
        object.name,
        object.translation,
    )
}

fn parse_command(argv: &[String]) -> Result<Command, String> {
    let args: &[String] = argv.get(1..).unwrap_or(&[]);
    // Help wins from any position (the historical precedence: the
    // help check preceded the whole cascade, guards included).
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(Command::Help);
    }
    // C3-F5B: the namespaced integrated-soak flags are valid ONLY
    // within `--demo-persist` — outside it they reject every
    // top-level mode with a visible nonzero error instead of
    // falling through to another command path (the Stage 1 `--soak`
    // legacy command and all other accepted modes are unchanged;
    // this guard precedes mode dispatch).
    const INTEGRATED_SOAK_FLAGS: [&str; 5] = [
        "--soak-wall-seconds",
        "--scenario",
        "--scenario-seed",
        "--evidence-dir",
        "--stabilization-deadline-secs",
    ];
    let uses_soak_flags = INTEGRATED_SOAK_FLAGS
        .iter()
        .any(|flag| args.iter().any(|arg| arg == flag));
    if uses_soak_flags && !args.iter().any(|arg| arg == "--demo-persist") {
        return Err(format!(
            "the integrated-soak flags ({}) require --demo-persist \
             (the integrated persistence demo)",
            INTEGRATED_SOAK_FLAGS.join(" ")
        ));
    }
    // Mode selection: exactly one mode keyword. A repeated keyword is
    // the historical no-op; two different keywords are the ambiguous
    // selection the cascade silently resolved by precedence order.
    let mut mode: Option<&str> = None;
    for token in args.iter().map(String::as_str) {
        let Some(keyword) = mode_keyword(token) else {
            continue;
        };
        match mode {
            None => mode = Some(keyword),
            Some(previous) if previous == keyword => {}
            Some(previous) => {
                return Err(format!(
                    "ambiguous mode selection: {previous} with {keyword} — exactly one \
                     mode flag per invocation (see --help)"
                ));
            }
        }
    }
    let Some(mode) = mode else {
        // No mode selected: the owner-ruled front door (the
        // 2026-12-02 walkthrough directive) — ZERO ARGUMENTS OPENS
        // THE HUB, the editor product's surface; the workbench
        // stdin prompt moved behind its explicit --stdin flag.
        // Positional junk keeps falling through to the same
        // destination (the considered minimal change: the
        // flag-shaped refusal above is unchanged and an ignored
        // junk token stays ignored — never a new error class). A
        // HEADLESS build has no hub, so it refuses typed instead of
        // silently falling back to the prompt (the E10 discipline);
        // a presentation build without SQLite names the feature the
        // hub needs, exactly as the explicit --app flag does there.
        if let Some(token) = args.iter().map(String::as_str).find(|t| t.starts_with('-')) {
            return Err(format!(
                "unrecognized argument {token} (no mode selected; see --help)"
            ));
        }
        #[cfg(all(feature = "sqlite", feature = "presentation"))]
        return Ok(Command::AppHub);
        #[cfg(all(not(feature = "sqlite"), feature = "presentation"))]
        return Err(
            "--app requires the sqlite feature (the no-mode default is the project hub)".to_owned(),
        );
        #[cfg(not(feature = "presentation"))]
        return Err(no_mode_headless_refusal());
    };
    match mode {
        #[cfg(feature = "sqlite")]
        "--app" => parse_app(args),
        #[cfg(not(feature = "sqlite"))]
        "--app" => Err("--app requires the sqlite feature".to_owned()),
        // The 2026-12-02 front-door ruling: the workbench prompt is
        // reachable ONLY through this explicit flag (the no-mode
        // default is the project hub). Option-less like the
        // selftests — a typo'd option is refused loudly, never a
        // silent ignore.
        "--stdin" => no_option_mode(mode, args, Command::Stdin),
        "--fingerprint-selftest" => no_option_mode(mode, args, Command::FingerprintSelftest),
        "--save-selftest" => no_option_mode(mode, args, Command::SaveSelftest),
        "--replay-record" => parse_package_mode(mode, args, true),
        "--replay-verify" => parse_package_mode(mode, args, false),
        "--replay-seek" => parse_seek_mode(mode, args),
        "--replay-batch" => parse_batch_mode(mode, args),
        "--replay-timeline" => parse_timeline_mode(mode, args),
        "--workflow-strip" => parse_strip_mode(mode, args),
        "--benchmark-persistence" => {
            no_option_mode(mode, args, Command::Benchmark(Benchmark::Persistence))
        }
        "--benchmark-instrumentation" => {
            no_option_mode(mode, args, Command::Benchmark(Benchmark::Instrumentation))
        }
        "--benchmark-entity-scale" => {
            no_option_mode(mode, args, Command::Benchmark(Benchmark::EntityScale))
        }
        "--benchmark-locomotion" => {
            no_option_mode(mode, args, Command::Benchmark(Benchmark::Locomotion))
        }
        "--benchmark-behavior" => {
            no_option_mode(mode, args, Command::Benchmark(Benchmark::Behavior))
        }
        #[cfg(feature = "presentation")]
        "--benchmark-ripple-visibility" => {
            no_option_mode(mode, args, Command::Benchmark(Benchmark::RippleVisibility))
        }
        #[cfg(not(feature = "presentation"))]
        "--benchmark-ripple-visibility" => Err(presentation_refusal(mode)),
        "--benchmark-sustained-load" => {
            no_option_mode(mode, args, Command::Benchmark(Benchmark::SustainedLoad))
        }
        #[cfg(feature = "presentation")]
        "--benchmark-render" => no_option_mode(mode, args, Command::Benchmark(Benchmark::Render)),
        #[cfg(not(feature = "presentation"))]
        "--benchmark-render" => Err(presentation_refusal(mode)),
        #[cfg(feature = "presentation")]
        "--benchmark-encounter" => {
            no_option_mode(mode, args, Command::Benchmark(Benchmark::Encounter))
        }
        #[cfg(not(feature = "presentation"))]
        "--benchmark-encounter" => Err(presentation_refusal(mode)),
        "--sustained-load-full-matrix" => {
            no_option_mode(mode, args, Command::Benchmark(Benchmark::FullMatrix))
        }
        "--sustained-load-capacity-envelope" => {
            no_option_mode(mode, args, Command::Benchmark(Benchmark::CapacityEnvelope))
        }
        // E10: the presentation-only modes parse their full typed
        // options under the default-on feature (the byte-identical
        // X5 contract); a headless build refuses the mode at parse
        // time — before any option, store, or window is touched.
        // The *-headless siblings below stay unconditional: they are
        // the deterministic, GPU-free twins.
        "--playable-headless" => no_option_mode(mode, args, Command::PlayableHeadless),
        "--encounter-headless" => no_option_mode(mode, args, Command::EncounterHeadless),
        "--encounter-failure-headless" => {
            no_option_mode(mode, args, Command::EncounterFailureHeadless)
        }
        "--encounter-wave-headless" => no_option_mode(mode, args, Command::EncounterWaveHeadless),
        "--encounter-wave-failure-headless" => {
            no_option_mode(mode, args, Command::EncounterWaveFailureHeadless)
        }
        "--combat-headless" => no_option_mode(mode, args, Command::CombatHeadless),
        "--combat-failure-headless" => no_option_mode(mode, args, Command::CombatFailureHeadless),
        "--benchmark-perf-sweep" => parse_perf_sweep(args),
        "--sim" => parse_sim(args).map(Command::Sim),
        "--demo-persist" => {
            parse_demo_persist(argv, args).map(|demo| Command::DemoPersist(Box::new(demo)))
        }
        #[cfg(feature = "presentation")]
        "--scene" => parse_scene(args).map(Command::Scene),
        #[cfg(not(feature = "presentation"))]
        "--scene" => Err(presentation_refusal(mode)),
        #[cfg(feature = "presentation")]
        "--corner" => parse_corner(args).map(|corner| Command::Corner(Box::new(corner))),
        #[cfg(not(feature = "presentation"))]
        "--corner" => Err(presentation_refusal(mode)),
        #[cfg(feature = "presentation")]
        "--render" => parse_render(args).map(Command::Render),
        #[cfg(not(feature = "presentation"))]
        "--render" => Err(presentation_refusal(mode)),
        #[cfg(feature = "presentation")]
        "--player" => parse_player(args).map(Command::Player),
        #[cfg(not(feature = "presentation"))]
        "--player" => Err(presentation_refusal(mode)),
        "--player-headless" => parse_player_headless(args),
        #[cfg(feature = "presentation")]
        "--playable" => parse_playable(args).map(Command::Playable),
        #[cfg(not(feature = "presentation"))]
        "--playable" => Err(presentation_refusal(mode)),
        #[cfg(feature = "presentation")]
        "--encounter" => parse_encounter(args).map(Command::Encounter),
        #[cfg(not(feature = "presentation"))]
        "--encounter" => Err(presentation_refusal(mode)),
        #[cfg(feature = "presentation")]
        "--combat" => parse_combat(args).map(Command::Combat),
        #[cfg(not(feature = "presentation"))]
        "--combat" => Err(presentation_refusal(mode)),
        #[cfg(feature = "presentation")]
        "--window" => parse_window(args),
        #[cfg(not(feature = "presentation"))]
        "--window" => Err(presentation_refusal(mode)),
        #[cfg(feature = "presentation")]
        "--soak" => parse_soak(args),
        #[cfg(not(feature = "presentation"))]
        "--soak" => Err(presentation_refusal(mode)),
        _ => unreachable!("mode_keyword returned a keyword without a parser arm"),
    }
}

/// The D2-R4-debug package modes: `--replay-record <package-dir>`
/// and `--replay-verify <package-dir>` — the transferable
/// bug-report surface. One value (the package directory) through
/// the ONE shared value-take (a flag-shaped token can never become
/// a directory), and NOTHING else: a typo'd extra option refuses
/// loudly, never a silent ignore (the no_option_mode discipline,
/// one value edition).
fn parse_package_mode(mode: &str, args: &[String], record: bool) -> Result<Command, String> {
    let position = args
        .iter()
        .position(|arg| arg == mode)
        .expect("the package mode was selected");
    let dir = engine_slice::soak_scenario::value_after(mode, args, position)?;
    let leftovers: Vec<&str> = args
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != position && *index != position + 1)
        .map(|(_, token)| token.as_str())
        .collect();
    if !leftovers.is_empty() {
        return Err(format!(
            "{mode} takes exactly one package directory (got {})",
            leftovers.join(" ")
        ));
    }
    let root = PathBuf::from(dir);
    Ok(if record {
        Command::ReplayRecord { root }
    } else {
        Command::ReplayVerify { root }
    })
}

/// `--replay-seek <package-dir> <tick>` — the REPLAY-2 seek mode:
/// a package directory then a target tick, both through the shared
/// value-take (a flag-shaped token can never become a value), and
/// NOTHING else — a typo'd extra option refuses loudly, never a
/// silent ignore (the package modes' own discipline, two-value
/// edition). The target must be a tick NUMBER; the report's own
/// range is the verifier's to check (it needs the package first).
fn parse_seek_mode(mode: &str, args: &[String]) -> Result<Command, String> {
    let position = args
        .iter()
        .position(|arg| arg == mode)
        .expect("the seek mode was selected");
    let dir = engine_slice::soak_scenario::value_after(mode, args, position)?;
    let tick_text = engine_slice::soak_scenario::value_after(mode, args, position + 1)?;
    let tick = tick_text
        .parse::<u64>()
        .map_err(|_| format!("{mode} requires a tick number (got {tick_text})"))?;
    let leftovers: Vec<&str> = args
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != position && *index != position + 1 && *index != position + 2)
        .map(|(_, token)| token.as_str())
        .collect();
    if !leftovers.is_empty() {
        return Err(format!(
            "{mode} takes exactly one package directory and one tick (got {})",
            leftovers.join(" ")
        ));
    }
    Ok(Command::ReplaySeek {
        root: PathBuf::from(dir),
        tick,
    })
}

/// `--replay-batch <package-dir> <tick> [<tick>...]` — the D5 ruling's
/// batch door: a package directory through the shared value-take, then
/// ONE OR MORE tick NUMBERs (every token after the directory is a
/// target — a flag-shaped or non-numeric token refuses loudly, never a
/// silent ignore; the package modes' own discipline, N-value edition).
/// At least one target is required. The directory and the targets all
/// go through the shared value rules; nothing else is accepted.
fn parse_batch_mode(mode: &str, args: &[String]) -> Result<Command, String> {
    let position = args
        .iter()
        .position(|arg| arg == mode)
        .expect("the batch mode was selected");
    let dir = engine_slice::soak_scenario::value_after(mode, args, position)?;
    let mut ticks = Vec::new();
    for token in &args[position + 2..] {
        if token.starts_with("--") {
            return Err(format!("{mode} requires tick numbers (got flag {token})"));
        }
        ticks.push(
            token
                .parse::<u64>()
                .map_err(|_| format!("{mode} requires tick numbers (got {token})"))?,
        );
    }
    if ticks.is_empty() {
        return Err(format!("{mode} requires at least one tick"));
    }
    Ok(Command::ReplayBatch {
        root: PathBuf::from(dir),
        ticks,
    })
}

/// `--replay-timeline <package-dir>` — the D5 ruling's keyboard
/// timeline door: one value (the package directory) through the
/// shared value-take, and NOTHING else (the package modes' own
/// discipline, one-value edition — a typo'd extra option refuses
/// loudly, never a silent ignore).
fn parse_timeline_mode(mode: &str, args: &[String]) -> Result<Command, String> {
    let position = args
        .iter()
        .position(|arg| arg == mode)
        .expect("the timeline mode was selected");
    let dir = engine_slice::soak_scenario::value_after(mode, args, position)?;
    let leftovers: Vec<&str> = args
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != position && *index != position + 1)
        .map(|(_, token)| token.as_str())
        .collect();
    if !leftovers.is_empty() {
        return Err(format!(
            "{mode} takes exactly one package directory (got {})",
            leftovers.join(" ")
        ));
    }
    Ok(Command::ReplayTimeline {
        root: PathBuf::from(dir),
    })
}

/// `--workflow-strip <package-dir>` — the WS workflow strip door: one
/// value (the package directory) through the shared value-take, and
/// NOTHING else (the package modes' discipline, one-value edition — a
/// typo'd extra option refuses loudly, never a silent ignore). The
/// door opens the SAME session the timeline door opens and hands the
/// controller to the view layer; the agent/CLI contract is untouched.
fn parse_strip_mode(mode: &str, args: &[String]) -> Result<Command, String> {
    let position = args
        .iter()
        .position(|arg| arg == mode)
        .expect("the strip mode was selected");
    let dir = engine_slice::soak_scenario::value_after(mode, args, position)?;
    let leftovers: Vec<&str> = args
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != position && *index != position + 1)
        .map(|(_, token)| token.as_str())
        .collect();
    if !leftovers.is_empty() {
        return Err(format!(
            "{mode} takes exactly one package directory (got {})",
            leftovers.join(" ")
        ));
    }
    Ok(Command::WorkflowStrip {
        root: PathBuf::from(dir),
    })
}

/// The timeline key script's vocabulary (the D5 ruling's B6): each
/// stdin line is one keypress — `fwd`, `back`, `marker`, `home`,
/// `end`, `esc`, `goto <tick>`. Unknown lines refuse precisely (the
/// door's own refusal line; the script continues — a typo is visible,
/// never silently swallowed).
fn parse_timeline_key(line: &str) -> Result<engine_slice::timeline::TimelineKey, String> {
    match line {
        "fwd" => Ok(engine_slice::timeline::TimelineKey::StepForward),
        "back" => Ok(engine_slice::timeline::TimelineKey::StepBack),
        "marker" => Ok(engine_slice::timeline::TimelineKey::NextMarker),
        "home" => Ok(engine_slice::timeline::TimelineKey::Home),
        "end" => Ok(engine_slice::timeline::TimelineKey::End),
        "esc" => Ok(engine_slice::timeline::TimelineKey::Cancel),
        _ => {
            let Some(rest) = line.strip_prefix("goto ") else {
                return Err(format!("unknown key {line:?}"));
            };
            let tick = rest
                .parse::<u64>()
                .map_err(|_| format!("goto requires a tick number (got {rest})"))?;
            Ok(engine_slice::timeline::TimelineKey::Goto(tick))
        }
    }
}

/// `--app` — the SQLite editor-project commands. Every arm's root
/// directory goes through the ONE shared value-take
/// ([`soak_scenario::value_after`], the same refusal the five soak
/// flags and the demo-persist skip use), so a flag-shaped token can
/// never become a project name: at the pre-fix tree `--app new
/// --no-overlay` created a project literally named `--no-overlay`
/// (the na4-recorded SHELL-01 residual, closed by the 2026-12-01
/// §2d dispatch). The take sits at the action's position, so the
/// refusal names the command and the eaten token — and precedes all
/// filesystem work.
#[cfg(feature = "sqlite")]
fn parse_app(args: &[String]) -> Result<Command, String> {
    let (root, action) = match args {
        #[cfg(feature = "presentation")]
        [flag] if flag == "--app" => return Ok(Command::AppHub),
        #[cfg(not(feature = "presentation"))]
        [flag] if flag == "--app" => return Err(presentation_refusal(flag)),
        [flag, action, _] if flag == "--app" && action == "new" => (
            engine_slice::soak_scenario::value_after("--app new", args, 1)?,
            ProjectAction::New,
        ),
        [flag, action, _] if flag == "--app" && action == "open" => (
            engine_slice::soak_scenario::value_after("--app open", args, 1)?,
            ProjectAction::Open,
        ),
        [flag, action, _, id, x, y, z] if flag == "--app" && action == "move" => {
            let root = engine_slice::soak_scenario::value_after("--app move", args, 1)?;
            let coordinate = |text: &str| {
                text.parse::<f32>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .ok_or_else(|| {
                        format!("expected a finite translation coordinate, got {text:?}")
                    })
            };
            let id = parse_u64("object ID", id)?;
            let translation = [coordinate(x)?, coordinate(y)?, coordinate(z)?];
            (root, ProjectAction::Move { id, translation })
        }
        [flag, action, _, x, z] if flag == "--app" && action == "route" => {
            let root = engine_slice::soak_scenario::value_after("--app route", args, 1)?;
            let coord = |text: &str| {
                text.parse::<f32>()
                    .map_err(|_| "expected a quarter-metre coordinate".to_owned())
            };
            let goal = engine_slice::app::play::RoomGoal::at(coord(x)?, coord(z)?)?;
            (root, ProjectAction::Route(goal))
        }
        [flag, action, _, id, hex] if flag == "--app" && action == "bind-sign" => {
            let root = engine_slice::soak_scenario::value_after("--app bind-sign", args, 1)?;
            let id = parse_u64("object ID", id)?;
            let hash = engine_persist::hash::Hash::from_hex(hex)
                .ok_or_else(|| format!("expected a 64-hex-digit sign identity, got {hex:?}"))?;
            let sign = engine_slice::app::AssetRef {
                kind: engine_slice::app::AssetKind::CookedTexture,
                hash,
            };
            (root, ProjectAction::BindSign { id, sign })
        }
        [flag, action, _, id] if flag == "--app" && action == "active-sign" => {
            let root = engine_slice::soak_scenario::value_after("--app active-sign", args, 1)?;
            let id = parse_u64("object ID", id)?;
            (root, ProjectAction::ActiveSign { id })
        }
        _ => {
            return Err(
                "usage: --app or --app <new|open> <directory> or --app move <directory> <id> <x> <y> <z> or --app bind-sign <directory> <id> <sign-hex> or --app active-sign <directory> <id> or --app route <directory> <x> <z>"
                    .to_owned(),
            );
        }
    };
    Ok(Command::AppProject {
        action,
        root: root.into(),
    })
}

/// `--sim` — the Stage 3 headless simulation options. The old
/// cascade silently retained the defaults on malformed values
/// (`--ticks invalid` ran the 600-tick default and exited 0); every
/// value is now validated, with the documented house clamps kept.
fn parse_sim(args: &[String]) -> Result<SimArgs, String> {
    let mut npc_config = engine_slice::npc::NpcConfig::default();
    let mut sim_config = engine_slice::sim::SimConfig::default();
    let mut ticks: u64 = 600;
    let mut cadence_hz: u32 = 60;
    let mut presence: Option<PresenceScenario> = None;
    let mut tokens = Tokens::new(args);
    while let Some(token) = tokens.next_token() {
        match token {
            "--sim" => {}
            "--seed" => {
                npc_config.seed = parse_u64("--seed", tokens.value("--seed")?)?;
            }
            "--ticks" => {
                ticks = parse_tick_count("--ticks", tokens.value("--ticks")?)?;
            }
            "--budget" => {
                sim_config.budget = parse_budget_count("--budget", tokens.value("--budget")?)?;
            }
            "--near-reserve" => {
                sim_config.near_reserve = Some(parse_u32(
                    "--near-reserve",
                    tokens.value("--near-reserve")?,
                )?);
            }
            "--rate" => {
                sim_config.tick_rate_hz = parse_hertz("--rate", tokens.value("--rate")?)?;
            }
            "--cadence" => {
                let value = tokens.value("--cadence")?;
                cadence_hz = if value == "irregular" {
                    0
                } else {
                    parse_hertz("--cadence", value)?
                };
            }
            "--presence" => {
                presence = Some(parse_presence(tokens.value("--presence")?)?);
            }
            _ => return Err(format!("unrecognized sim option {token}")),
        }
    }
    Ok(SimArgs {
        npc_config,
        sim_config,
        ticks,
        cadence_hz,
        presence,
    })
}

/// `--demo-persist` — the Slice 0 integration demonstration's
/// campaign options. The directory comes from the token after the
/// FIRST `--demo-persist` (the historical position semantics, now
/// refused when missing or flag-shaped instead of silently creating
/// a directory named like a flag); the options parse from the tokens
/// after it; the namespaced integrated-soak flags are skipped here —
/// each skip a value-take through the shared
/// [`soak_scenario::value_after`] refusal, never a blind consume —
/// and parsed exactly once by the soak scenario's own strict parser
/// over the full argv (it owns their semantics), then the relational
/// rules run against the mode context — all before any campaign,
/// store, or window is initialized.
fn parse_demo_persist(argv: &[String], args: &[String]) -> Result<DemoPersistArgs, String> {
    let position = args
        .iter()
        .position(|arg| arg == "--demo-persist")
        .expect("the demo-persist mode was selected");
    let usage = "--demo-persist requires a campaign directory \
                 (usage: --demo-persist <campaign-dir> [--headless --ticks <n> \
                 [--action-at <tick>]] [--fps <1-1000>|uncapped] [--frames <n>] \
                 [--validation auto|on|off] [--present auto|fifo|mailbox|immediate] \
                 [--no-overlay])";
    let Some(dir) = args.get(position + 1) else {
        return Err(usage.to_string());
    };
    if dir.starts_with("--") {
        return Err(format!("{usage} (got flag {dir})"));
    }
    let mut options = engine_slice::persist_demo::DemoOptions {
        campaign_dir: PathBuf::from(dir),
        fps: 60,
        // E10: the always-compiled preference mirror — the campaign
        // options parse identically in every configuration; only the
        // GRAPHICAL dispatch below requires the presentation feature.
        present: engine_slice::presentation_options::PresentModePreference::Auto,
        frames: None,
        overlay: true,
        validation: engine_slice::presentation_options::ValidationPreference::Auto,
        headless: false,
        headless_ticks: 600,
        action_at: None,
        poison_at_tick: None,
        abort_at_tick: None,
        park_publication_at_tick: None,
        evidence: None,
        evidence_fail_writes: false,
        scenario: None,
        scenario_seed: None,
        soak_wall_seconds: None,
        stabilization_deadline_secs: None,
    };
    let mut ticks_given = false;
    let mut tokens = Tokens::starting_at(args, position + 2);
    while let Some(token) = tokens.next_token() {
        match token {
            "--demo-persist" => {}
            "--headless" => options.headless = true,
            "--ticks" => {
                options.headless_ticks = parse_tick_count("--ticks", tokens.value("--ticks")?)?;
                ticks_given = true;
            }
            "--action-at" => {
                options.action_at = Some(parse_u64("--action-at", tokens.value("--action-at")?)?);
            }
            // Test-only (the S6-C4 deterministic interruption seam —
            // see DemoOptions::abort_at_tick): the controlled hard
            // exit at a completed tick boundary, reserved code 9.
            "--abort-after-tick" => {
                options.abort_at_tick = Some(parse_u64(
                    "--abort-after-tick",
                    tokens.value("--abort-after-tick")?,
                )?);
            }
            "--park-publication-at-tick" => {
                options.park_publication_at_tick = Some(parse_u64(
                    "--park-publication-at-tick",
                    tokens.value("--park-publication-at-tick")?,
                )?);
            }
            "--fps" => {
                options.fps = parse_fps(tokens.value("--fps")?)?;
            }
            "--frames" => {
                options.frames = Some(parse_tick_count("--frames", tokens.value("--frames")?)?);
            }
            "--no-overlay" => options.overlay = false,
            "--validation" => {
                options.validation = parse_validation(tokens.value("--validation")?)?;
            }
            "--present" => {
                options.present = parse_present(tokens.value("--present")?)?;
            }
            // The namespaced integrated-soak flags: skipped here and
            // parsed exactly once by the soak scenario's own strict
            // parser below (it owns their semantics). SHELL-01: the
            // skip is a value-take too — the token after the flag
            // goes through the ONE shared refusal
            // (soak_scenario::value_after, the same take the soak
            // parser's five arms use), so the skip can never
            // silently eat a requested option (the pre-fix blind
            // consume turned `--evidence-dir --no-overlay` into a
            // directory named `--no-overlay` and dropped the
            // overlay-off request).
            "--soak-wall-seconds"
            | "--stabilization-deadline-secs"
            | "--scenario"
            | "--scenario-seed"
            | "--evidence-dir" => {
                // The cursor sits just past the flag; the shared
                // value-take peeks the token after it, then the
                // skip consumes it.
                let _ = engine_slice::soak_scenario::value_after(token, args, tokens.index - 1)?;
                let _ = tokens.next_token();
            }
            _ => return Err(format!("unrecognized demo-persist option {token}")),
        }
    }
    // S6-C3: the namespaced integrated-soak flags — STRICT parsing
    // (visible errors with a nonzero exit; never silent defaults,
    // never silent clamps), then the relational rules against the
    // mode context. All existing non-soak behavior is unchanged.
    let soak = engine_slice::soak_scenario::SoakOptions::parse(argv)?;
    soak.validate(
        options.headless,
        options.frames,
        options.action_at,
        ticks_given,
    )?;
    options.scenario = soak.scenario;
    options.scenario_seed = soak.scenario_seed;
    options.soak_wall_seconds = soak.wall_seconds;
    options.stabilization_deadline_secs = soak.stabilization_deadline_secs;
    if let Some(evidence_dir) = &soak.evidence_dir {
        // The collector's exclusive-create destination rule
        // enforces the fresh evidence directory (a prior package
        // is never overwritten — the typed refusal names it).
        let label = options.scenario.map(|id| id.as_str()).unwrap_or("demo");
        options.evidence = Some(engine_slice::soak_evidence::EvidenceConfig::new(
            evidence_dir.clone(),
            label,
        ));
    }
    // The headless replay's tick budget defaults to the scenario
    // horizon when --scenario is given without --ticks (an explicit
    // --ticks caps the replay — the interrupted-run fixtures use
    // exactly that).
    if options.headless
        && let Some(id) = options.scenario
        && !ticks_given
    {
        options.headless_ticks = id.horizon();
    }
    Ok(DemoPersistArgs { options })
}

/// `--scene` — the P4 second scene's garage route (the design's §7):
/// its own small flag set and the shared graphics parsers, with the
/// corner-precedent strictness it already carried.
#[cfg(feature = "presentation")]
fn parse_scene(args: &[String]) -> Result<SceneArgs, String> {
    let mut wet = false;
    let mut frames: Option<u64> = None;
    let mut present = engine_slice::presentation_options::PresentModePreference::Auto;
    let mut validation = engine_slice::presentation_options::ValidationPreference::Auto;
    let mut tokens = Tokens::new(args);
    while let Some(token) = tokens.next_token() {
        match token {
            "--scene" => {
                let scene = tokens.value("--scene").map_err(|_| {
                    "--scene requires a value (the one authored scene is 'garage')".to_string()
                })?;
                if scene != "garage" {
                    return Err(format!(
                        "--scene {scene} is not supported (the one authored scene is \
                         'garage')"
                    ));
                }
            }
            // The oiled floor's reflection (the scene's own ground
            // roles — the receiver is the floor quad, the walls and
            // crates reflect).
            "--wet" => wet = true,
            // The smoke's bounded exit (the free-look precedent:
            // never a silent truncation of a measurement — this
            // route is presentation-only, and the full sweep is 240
            // frames).
            "--frames" => {
                frames = Some(parse_tick_count("--frames", tokens.value("--frames")?)?);
            }
            "--present" => {
                present = parse_present(tokens.value("--present")?)?;
            }
            "--validation" => {
                validation = parse_validation(tokens.value("--validation")?)?;
            }
            _ => return Err(format!("unrecognized scene option {token}")),
        }
    }
    Ok(SceneArgs {
        wet,
        frames,
        present,
        validation,
    })
}

/// `--corner` — the full lit city route: the strictest pre-E11
/// parser (unknown options refused, values validated, relational
/// rules enforced), preserved message-for-message and now sharing
/// the typed parsers with every other mode.
#[cfg(feature = "presentation")]
fn parse_corner(args: &[String]) -> Result<CornerArgs, String> {
    let mut corner = CornerArgs {
        night: false,
        fps: 60,
        present: engine_slice::presentation_options::PresentModePreference::Auto,
        validation: engine_slice::presentation_options::ValidationPreference::Auto,
        populated: false,
        proxy_reference: false,
        proxy_instanced: false,
        shadows: false,
        free_look: false,
        free_look_frames: None,
        sky: false,
        day_night: None,
        post: false,
        wet: false,
        behavior: false,
        weather: None,
        ripple_decimation: None,
        audio: false,
        capture_frames: None,
    };
    let mut tokens = Tokens::new(args);
    while let Some(token) = tokens.next_token() {
        match token {
            "--corner" => {}
            "--night" => corner.night = true,
            "--populated" => corner.populated = true,
            // The 6-E equivalence reference: submit the same
            // population one draw per instance (the pre-6-E shape)
            // — the before/after measurement mode.
            "--proxy-reference" => corner.proxy_reference = true,
            // The direct-instanced route (the 6-E production shape)
            // — the indirect submission's A/B partner; the populated
            // route defaults to the 6-E2 indirect submission.
            "--proxy-instanced" => corner.proxy_instanced = true,
            "--shadows" => corner.shadows = true,
            // Era 1 package 3: the sky layer behind the scene (the
            // atmosphere_at palette + the sun or moon disc; composes
            // with every other corner flag — the eyeball form is
            // `--corner --free-look --sky`).
            "--sky" => corner.sky = true,
            // Era 1 package 4: the day/night cycle — the period in
            // seconds (the atmosphere advances with the demo clock;
            // implies the sky layer).
            "--day-night" => {
                let value = tokens.value("--day-night")?;
                corner.day_night = Some(parse_positive_seconds("--day-night", value)?);
            }
            // Era 1 package 1: the interactive eyeball camera
            // (presentation only; the scripted measurement route is
            // the default without it).
            "--free-look" => corner.free_look = true,
            // Era 1 package 6: the post chain (the HDR render-target
            // chain + the bloom mips + the ACES tonemap; composes
            // with every other corner flag).
            "--post" => corner.post = true,
            // Era 1 package 7: the wet-ground reflection (the
            // mirrored scene + the Schlick-blended ground re-draw;
            // composes with every other corner flag).
            "--wet" => corner.wet = true,
            // The rain layer (Era 2 package C — particles +
            // weather): the only accepted value is 'rain'. Refuses
            // without --populated.
            "--weather" => {
                corner.weather = Some(tokens.value("--weather")?.to_string());
            }
            // THE WALK-TIME DENSITY KNOB (the ripple-visibility
            // diagnostic's ladder, live on the corner route): swaps
            // ONLY the ripple admission rate (the decimation) — the
            // shipped 320:1 policy and its exact pins stay the
            // default; a value makes this route the DIAGNOSTIC arm
            // (the exit summary's census shows the difference). The
            // owner's future-walk decision tool for the density
            // re-pin-vs-puddles question.
            "--ripple-decimation" => {
                let value = tokens.value("--ripple-decimation")?;
                let decimation: u32 = value
                    .parse()
                    .map_err(|_| "--ripple-decimation requires a positive integer".to_string())?;
                if decimation == 0 {
                    return Err(
                        "--ripple-decimation requires a positive integer (the policy's own \
                         zero-decimation refusal)"
                            .into(),
                    );
                }
                corner.ripple_decimation = Some(decimation);
            }
            // The behavior spine (Era 2 package A part 5 — the
            // composed gates): the commitment wakes drive the
            // populated crowd. Refuses without --populated.
            "--behavior" => corner.behavior = true,
            // Era 2 package B part 3: the procedural audio — the
            // walking crowd's footsteps through the trigger
            // projection and the SDL3 device layer (the free-look
            // near-field session). Refuses without --free-look and
            // --populated.
            "--audio" => corner.audio = true,
            // The DE-4 capture harness leg (rig-plan §2): the
            // comma-separated fixed route frames at which the
            // scripted route requests a frame capture and digests
            // the published texel bytes (the L-B rig shape).
            "--capture-frames" => {
                let value = tokens.value("--capture-frames")?;
                corner.capture_frames =
                    Some(engine_slice::corner_demo::parse_capture_frames(value)?);
            }
            // The free-look smoke's bounded exit — auto-quit after N
            // presented frames. Free-look ONLY: the scripted route
            // has its own fixed 601-frame length, and truncating it
            // would silently weaken the measurement greps (the
            // upfront refusal, never a silent mode drop).
            "--frames" => {
                corner.free_look_frames =
                    Some(parse_tick_count("--frames", tokens.value("--frames")?)?);
            }
            "--fps" => {
                corner.fps = parse_fps(tokens.value("--fps")?)?;
            }
            "--present" => {
                corner.present = parse_present(tokens.value("--present")?)?;
            }
            "--validation" => {
                corner.validation = parse_validation(tokens.value("--validation")?)?;
            }
            _ => return Err(format!("unrecognized corner option {token}")),
        }
    }
    if corner.free_look_frames.is_some() && !corner.free_look {
        return Err(
            "--frames requires --free-look (the scripted route has its own fixed \
             601-frame length; truncating it would silently weaken the measurement)"
                .into(),
        );
    }
    // --capture-frames is the scripted route's leg (the DE-4 capture
    // harness): the free-look camera is interactive and has no fixed
    // route frames — a loud typed refusal, never a silent mode drop
    // (the --frames precedent).
    if corner.capture_frames.is_some() && corner.free_look {
        return Err(
            "--capture-frames requires the scripted route (the capture leg drives the \
             scripted route's fixed frames; --free-look is the interactive camera and \
             has no fixed frames)"
                .into(),
        );
    }
    if corner.behavior && !corner.populated {
        return Err(
            "--behavior requires --populated (the composed crowd drives the populated route's NPCs)"
                .into(),
        );
    }
    // --weather rain requires --populated.
    if corner.weather.is_some() && !corner.populated {
        return Err(
            "--weather rain requires --populated (the rain kind rides the populated routes)".into(),
        );
    }
    // --ripple-decimation rides the rain layer (the loud typed
    // refusal — never a silently ignored flag).
    if corner.ripple_decimation.is_some() && corner.weather.as_deref() != Some("rain") {
        return Err(
            "--ripple-decimation requires --weather rain (the knob varies the rain \
             layer's ripple admission)"
                .into(),
        );
    }
    // --weather only accepts 'rain' (the loud typed refusal).
    if let Some(weather_type) = &corner.weather
        && weather_type != "rain"
    {
        return Err(format!(
            "--weather {} is not supported (only 'rain' is accepted)",
            weather_type
        ));
    }
    // The audio mode's own gate (the --frames precedent: never a
    // silent mode drop) — the footsteps ride the free-look session's
    // listener and come from the walking crowd, so both flags are
    // prerequisites.
    if corner.audio && (!corner.free_look || !corner.populated) {
        return Err(
            "--audio requires --free-look and --populated (the walking crowd's \
             footsteps drive the interactive near-field session; the scripted route \
             keeps its fixed measurement shape)"
                .into(),
        );
    }
    Ok(corner)
}

/// `--render` — the Stage 2 Vulkan render demo's options (the old
/// cascade silently skipped malformed or missing values, retaining
/// the defaults; every flag is now validated, unknown options
/// refused).
#[cfg(feature = "presentation")]
fn parse_render(args: &[String]) -> Result<engine_slice::render_demo::RenderOptions, String> {
    let mut options = engine_slice::render_demo::RenderOptions::default();
    let mut tokens = Tokens::new(args);
    while let Some(token) = tokens.next_token() {
        match token {
            "--render" => {}
            "--present" => {
                options.present = parse_present(tokens.value("--present")?)?;
            }
            "--fps" => {
                options.fps = parse_fps(tokens.value("--fps")?)?;
            }
            "--frames" => {
                options.frames = Some(parse_tick_count("--frames", tokens.value("--frames")?)?);
            }
            "--no-overlay" => options.overlay = false,
            "--simulate-resize" => options.resize_test = true,
            "--regions" => options.regions = true,
            "--replace-pipelines" => options.replace_pipelines = true,
            "--sim-budget" => {
                options.sim_budget = Some(parse_budget_count(
                    "--sim-budget",
                    tokens.value("--sim-budget")?,
                )?);
            }
            "--sim-near-reserve" => {
                options.sim_near_reserve = Some(parse_budget_count(
                    "--sim-near-reserve",
                    tokens.value("--sim-near-reserve")?,
                )?);
            }
            "--validation" => {
                options.validation = parse_validation(tokens.value("--validation")?)?;
            }
            _ => return Err(format!("unrecognized render option {token}")),
        }
    }
    Ok(options)
}

/// The shared graphics-option set (`--player`, `--playable`,
/// `--combat`, `--encounter`): one parser over the same validated
/// flags, so a typo is refused identically in every graphical mode.
/// (E10: the shared graphical-option set belongs to the interactive
/// modes — presentation-only.)
#[cfg(feature = "presentation")]
struct GraphicsOptions {
    fps: u32,
    frames: Option<u64>,
    overlay: bool,
    present: engine_slice::presentation_options::PresentModePreference,
    validation: engine_slice::presentation_options::ValidationPreference,
}

#[cfg(feature = "presentation")]
fn parse_graphics_options(mode: &str, args: &[String]) -> Result<GraphicsOptions, String> {
    let mut graphics = GraphicsOptions {
        fps: 60,
        frames: None,
        overlay: true,
        present: engine_slice::presentation_options::PresentModePreference::Auto,
        validation: engine_slice::presentation_options::ValidationPreference::Auto,
    };
    let mut tokens = Tokens::new(args);
    while let Some(token) = tokens.next_token() {
        if token == mode {
            // The mode keyword itself is the historical no-op
            // wherever it appears.
            continue;
        }
        match token {
            "--present" => {
                graphics.present = parse_present(tokens.value("--present")?)?;
            }
            "--fps" => {
                graphics.fps = parse_fps(tokens.value("--fps")?)?;
            }
            "--frames" => {
                graphics.frames = Some(parse_tick_count("--frames", tokens.value("--frames")?)?);
            }
            "--no-overlay" => graphics.overlay = false,
            "--validation" => {
                graphics.validation = parse_validation(tokens.value("--validation")?)?;
            }
            _ => return Err(format!("unrecognized {mode} option {token}")),
        }
    }
    Ok(graphics)
}

/// `--player` — [cycle1-P3] the player movement/collision prototype
/// demo (the render loop with the free-flight camera replaced by the
/// fixed-step player).
#[cfg(feature = "presentation")]
fn parse_player(args: &[String]) -> Result<engine_slice::player_demo::PlayerOptions, String> {
    let graphics = parse_graphics_options("--player", args)?;
    Ok(engine_slice::player_demo::PlayerOptions {
        fps: graphics.fps,
        present: graphics.present,
        frames: graphics.frames,
        overlay: graphics.overlay,
        validation: graphics.validation,
    })
}

/// `--playable` — [cycle2-P1] the playable-world interaction loop
/// (the gatehouse): movement + camera + interactions + visible
/// feedback, demonstrated together.
#[cfg(feature = "presentation")]
fn parse_playable(args: &[String]) -> Result<engine_slice::playable_demo::PlayableOptions, String> {
    let graphics = parse_graphics_options("--playable", args)?;
    Ok(engine_slice::playable_demo::PlayableOptions {
        fps: graphics.fps,
        present: graphics.present,
        frames: graphics.frames,
        overlay: graphics.overlay,
        validation: graphics.validation,
    })
}

/// `--combat` — [cycle3-P6] the integrated playable combat encounter
/// (the arena): movement + camera + fire + the adversary + visible
/// feedback, demonstrated together.
#[cfg(feature = "presentation")]
fn parse_combat(args: &[String]) -> Result<engine_slice::combat_demo::CombatOptions, String> {
    let graphics = parse_graphics_options("--combat", args)?;
    Ok(engine_slice::combat_demo::CombatOptions {
        fps: graphics.fps,
        present: graphics.present,
        frames: graphics.frames,
        overlay: graphics.overlay,
        validation: graphics.validation,
    })
}

/// `--encounter` — [cycle4-D] the integrated encounter (the
/// crossfire courtyard): the lifecycle-gated multi-mechanism
/// scenario, with the HUD scale multiplier (already strict pre-E11:
/// NaN and out-of-bounds values are refused before a window opens).
#[cfg(feature = "presentation")]
fn parse_encounter(args: &[String]) -> Result<EncounterArgs, String> {
    let mut options = engine_slice::encounter_demo::EncounterOptions::default();
    let mut hud_scale = 1.0;
    let mut tokens = Tokens::new(args);
    while let Some(token) = tokens.next_token() {
        match token {
            "--encounter" => {}
            "--present" => {
                options.present = parse_present(tokens.value("--present")?)?;
            }
            "--fps" => {
                options.fps = parse_fps(tokens.value("--fps")?)?;
            }
            "--frames" => {
                options.frames = Some(parse_tick_count("--frames", tokens.value("--frames")?)?);
            }
            "--hud-scale" => {
                let value = tokens.value("--hud-scale")?;
                let scale = value
                    .parse::<f32>()
                    .ok()
                    .filter(|scale| (0.75..=4.0).contains(scale));
                let Some(scale) = scale else {
                    return Err("--hud-scale requires a number from 0.75 to 4".into());
                };
                hud_scale = scale;
            }
            "--no-overlay" => options.overlay = false,
            "--validation" => {
                options.validation = parse_validation(tokens.value("--validation")?)?;
            }
            _ => return Err(format!("unrecognized encounter option {token}")),
        }
    }
    Ok(EncounterArgs { options, hud_scale })
}

/// `--player-headless` — [cycle1-P3] the deterministic headless
/// player path (no GPU, no window — the `--sim` pattern). The old
/// parser silently kept the default script on an unknown name
/// (`--script spin` ran script=jump).
fn parse_player_headless(args: &[String]) -> Result<Command, String> {
    let mut ticks: u64 = 240;
    let mut script = engine_slice::player_demo::HeadlessScript::WalkJump;
    let mut tokens = Tokens::new(args);
    while let Some(token) = tokens.next_token() {
        match token {
            "--player-headless" => {}
            "--ticks" => {
                ticks = parse_tick_count("--ticks", tokens.value("--ticks")?)?;
            }
            "--script" => {
                let value = tokens.value("--script")?;
                let Some(parsed) = engine_slice::player_demo::HeadlessScript::parse(value) else {
                    return Err(format!(
                        "--script requires settle, walk, jump or tour (got \"{value}\")"
                    ));
                };
                script = parsed;
            }
            _ => return Err(format!("unrecognized player-headless option {token}")),
        }
    }
    Ok(Command::PlayerHeadless { ticks, script })
}

/// `--window` — the Stage 1 SDL3 shell mode (`--dummy` selects the
/// headless smoke: 180 frames, ~3 s at the 60 fps target). SHELL-27
/// (nov29audit): a real-driver run accepts `--frames <n>` as its own
/// bound (the interactive demo's auto-quit — the smoke's fixed bound
/// does not extend to it); `--frames` together with `--dummy` is
/// refused as the contradiction it is (two bounds on one run),
/// order-independent.
#[cfg(feature = "presentation")]
fn parse_window(args: &[String]) -> Result<Command, String> {
    let mut dummy = false;
    let mut frames: Option<u64> = None;
    let mut tokens = Tokens::new(args);
    while let Some(token) = tokens.next_token() {
        match token {
            "--window" => {}
            "--dummy" => dummy = true,
            "--frames" => {
                frames = Some(parse_tick_count("--frames", tokens.value("--frames")?)?);
            }
            _ => return Err(format!("unrecognized window option {token}")),
        }
    }
    if dummy && frames.is_some() {
        return Err(
            "--frames requires a real-driver run (the --dummy smoke's 180-frame \
             bound is fixed)"
                .to_owned(),
        );
    }
    Ok(Command::Window { dummy, frames })
}

/// `--soak` — the Stage 1 SDL loop soak. The old parser silently
/// unwrapped a malformed duration to the 60-second default (and a
/// missing one); the duration is now validated, with the documented
/// 1..=3600 clamp kept.
#[cfg(feature = "presentation")]
fn parse_soak(args: &[String]) -> Result<Command, String> {
    let mut seconds: Option<u64> = None;
    let mut real = false;
    let mut tokens = Tokens::new(args);
    while let Some(token) = tokens.next_token() {
        match token {
            "--soak" => {
                let value = tokens.value("--soak")?;
                let duration = value.parse::<u64>().map_err(|_| {
                    format!("--soak requires a duration in seconds (got \"{value}\")")
                })?;
                seconds = Some(duration);
            }
            "--real" => real = true,
            _ => return Err(format!("unrecognized soak option {token}")),
        }
    }
    let seconds = seconds.unwrap_or(60).clamp(1, 3600);
    Ok(Command::Soak { seconds, real })
}

/// `--benchmark-perf-sweep` — [cycle4-E] the capability-E
/// performance sweep: one named cell per process (the cell list and
/// the reproducibility rules live in
/// cycle4/deliverables/E-workload-design.md; the sweep's own output
/// prints the resolved cell). No longer position-1-only: the mode
/// keyword is honored anywhere, and a missing cell name is refused
/// during parsing instead of running the empty-cell lookup.
fn parse_perf_sweep(args: &[String]) -> Result<Command, String> {
    let mut cell: Option<String> = None;
    let mut tokens = Tokens::new(args);
    while let Some(token) = tokens.next_token() {
        match token {
            "--benchmark-perf-sweep" => {
                cell = Some(tokens.value("--benchmark-perf-sweep")?.to_string());
            }
            _ => return Err(format!("unrecognized benchmark-perf-sweep option {token}")),
        }
    }
    // SHELL-11 (nov29audit): the mode keyword is necessarily present
    // (mode_keyword matched it to dispatch here), so the loop always
    // assigns the cell — the former `unwrap_or_default` was a dead
    // default contradicting the parser's own refusal (a missing cell
    // name is refused at parse, E11).
    let Some(cell) = cell else {
        unreachable!("parse_perf_sweep dispatched without its mode keyword")
    };
    Ok(Command::PerfSweep { cell })
}

/// The cadence label for the `--sim` resolved-settings line.
fn cadence_label(hz: u32) -> String {
    if hz == 0 {
        "irregular".into()
    } else {
        format!("{hz} Hz")
    }
}

/// The presence label for the `--sim` resolved-settings line.
fn presence_label(presence: &Option<PresenceScenario>) -> &str {
    match presence {
        None => "none",
        Some(PresenceScenario::Stationary { .. }) => "stationary",
        Some(PresenceScenario::Walk { .. }) => "walk",
        Some(PresenceScenario::Tour { .. }) => "tour",
    }
}

const HELP: &str = "PostRust engine demos and benchmarks

Usage: engine-slice [MODE] [OPTIONS]
       engine-slice --help
       engine-slice (no mode: the project hub; --stdin: the workbench prompt)

Project commands
  --app                              Open the desktop project hub (SQLite, presentation)
  --app new <directory>              Create an editor project (SQLite)
  --app open <directory>             Recover an editor project (SQLite)
  --app move <directory> <id> <x> <y> <z>
                                    Save an authored object translation (SQLite)
  --app bind-sign <directory> <id> <sign-hex>
                                    Bind a registered cooked-texture sign identity to an
                                    object through the assignment door (SQLite)
  --app route <directory> <x> <z>
                                    Check a quarter-metre ground route from spawn (JSON)
                                    Saved Play must admit the first object as the moving box
  --app active-sign <directory> <id>
                                    Print the durable active assignment as JSON (SQLite)

Interactive modes
  --stdin                            The interactive workbench prompt (stdin CLI)
  --window [--dummy] [--frames <n>]  SDL window and input (the frame bound is
                                    the real-driver run's own auto-quit; the
                                    --dummy smoke's 180-frame bound is fixed)
  --render [--regions]               Vulkan scene and optional region LOD
  --corner [--night]                 Full lit city route (day by default)
  --corner --populated               Route with the deterministic 24-NPC + 2-vehicle population
                                    (default: the 6-E2 indirect submission, one vkCmdDrawIndirect
                                    per kind with GPU-side counts; --proxy-instanced: the direct
                                    6-E submission; --proxy-reference: one draw per instance, the
                                    pre-6-E shape for before/after runs)
  --corner --shadows                 The route with directional shadows (one
                                    cascade, the deterministic core's oracle)
  --corner --sky                     The sky layer behind the scene (Era 1: the
                                    atmosphere_at day/night palette + the sun or
                                    moon disc; composes with every corner flag)
  --corner --day-night <seconds>     The day/night cycle (Era 1: the period in
                                    seconds; the atmosphere advances with the
                                    demo clock — the light and the sky ride the
                                    same atmosphere_at frame; implies the sky
                                    layer)
  --corner --audio                   The corner scene with procedural audio (Era 2 package B: the walking crowd's footsteps through the trigger projection and the SDL3 device layer)
  --corner --post                    The post chain (Era 1: the HDR render-target
                                     chain, the 1/4-res bloom mips, and the ACES
                                     tonemap composite; composes with every
                                     corner flag)
  --corner --wet                     The wet-ground reflection (Era 1: the mirrored
                                     scene about the ground plane, the ground
                                     re-drawn Schlick-blended by view angle;
                                     composes with every corner flag)
  --corner --weather <rain>        The rain layer (Era 2 package C — particles +
                                     weather; requires --populated; the emitter
                                     seed 0xDEADBEEF, policy rate=480/s)
  --corner --ripple-decimation <n> The walk-time ripple density knob (requires
                                     --weather rain): swaps ONLY the admission
                                     rate — the shipped 320:1 policy and its
                                     pins stay the default; the exit summary
                                     prints the diagnostic arm's census
  --corner --capture-frames <n[,n…]> The DE-4 capture harness leg (the scripted
                                     route only): at each listed fixed route
                                     frame the route requests a frame capture
                                     and prints the published texel bytes'
                                     SHA-256 (the capture-publication
                                     byte-equality proof's rig consumer); a
                                     refusal or an unfulfilled slot fails the
                                     run
  --corner --free-look               Interactive WASD + mouse camera (Era 1's
                                    eyeball mode — presentation only, the camera
                                    never enters a measured claim; starts on the
                                    route's entry waypoint, clamped to the
                                    scene's world AABB; R/F vertical, Shift
                                    sprint, Esc quit; --frames <count> is the
                                    smoke's bounded auto-quit)
  --scene garage [--wet]             The Garage (P4's second scene): an authored
                                     workshop interior — 3 own materials, own
                                     bounds and wet roles, 6 mechanics + a van —
                                     rendered ENTIRELY through the public
                                     attach_scene + submit_frame contract (the
                                     renderer-internals-free proof); shadows,
                                     sky and post always on; --wet adds the
                                     oiled floor's reflection; --frames <count>
                                     bounds the sweep for smokes
  --player | --playable              Movement and gatehouse demos
  --combat | --encounter             Combat and courtyard demos
  --demo-persist <campaign-dir>      Persistent campaign
  --soak <seconds> [--real]           SDL loop soak

Graphics options
  --fps <1-1000|uncapped> --present <auto|fifo|mailbox|immediate>
  --frames <count> --validation <on|off|auto> --no-overlay
  --hud-scale <0.75-4>                Encounter HUD size multiplier
  POSTRUST_BINDINGS and POSTRUST_LOOK_SENSITIVITY configure player controls.
  See docs/PLAYER-INPUT.md for examples.

Headless modes
  --sim [--ticks <count>] [--presence <stationary|walk|tour>]
  --demo-persist <campaign-dir> --headless [--ticks <count>]
  --player-headless | --playable-headless | --combat-headless | --encounter-headless
  --fingerprint-selftest | --save-selftest
  --replay-record <package-dir>   Record the canonical transferable bug-report package
                                  (the bound report, the copied authorized asset, and the
                                  retained bounded checkpoints the seek surface resumes from)
  --replay-verify <package-dir>   Verify a package offline in this fresh process: match,
                                  or the first divergent tick and its domain
                                  (exit 0 match; 3 schema; 4 build; 5 asset; 6 execution)
  --replay-seek <package-dir> <tick>
                                  Seek a package to a tick: resume from the nearest retained
                                  checkpoint at or below it, replay forward exactly, and report
                                  (exit 0 match; 3 schema/target/checkpoint; 4 build; 5 asset;
                                  6 execution — the first divergent tick and its domain)
  --replay-batch <package-dir> <tick> [<tick>...]
                                  Verify several targets on ONE package open: the shared read-only
                                  session admits once (the generation identity prints once) and
                                  every target rides the held generation (exit 0 when every target
                                  matched; otherwise the first non-zero verdict code)
  --replay-timeline <package-dir>
                                  The keyboard timeline on the one verdict path: reads a key script
                                  from stdin (fwd / back / marker / home / end / esc / goto <tick>)
                                  and answers each press with the machine-checkable state and the
                                  fixed-width strip (the fixed-size capture form; `quit` or EOF
                                  ends the script)
  --workflow-strip <package-dir>
                                  The human workflow strip over the SAME session (additive view —
                                  the CLI contract is untouched): reads a key script from stdin
                                  (tab / fwd / back / marker / home / end / esc / goto <tick> /
                                  scrub <tick> / run / cancel-run <tick> / up / down) and answers
                                  each key with the fixed-size capture block (focus, the
                                  requested/displayed state, the proven ranges, the visible event
                                  ledger for first-failure / cancellation / late answers) and the
                                  machine-readable JSON state panel; `quit` or EOF ends the script

Benchmarks
  --benchmark-render | --benchmark-encounter | --benchmark-persistence
  --benchmark-instrumentation | --benchmark-entity-scale | --benchmark-sustained-load
  --benchmark-locomotion | --benchmark-behavior | --benchmark-ripple-visibility
  --benchmark-perf-sweep <cell> | --sustained-load-full-matrix
  --sustained-load-capacity-envelope

Run without a mode to open the project hub (presentation builds; a
headless build refuses, naming the modes that remain).";

fn main() {
    // The console subsystem — a CONSIDERED CHOICE, recorded not
    // changed (the owner's 2026-12-02 walkthrough directive): the
    // alpha keeps the console subsystem. Terminal output for --help
    // and the selftests is workbench load-bearing (a GUI-subsystem
    // build detaches stdout from the launching console, silencing
    // exactly the surfaces CI and the rig verify through), and the
    // console window that stays open behind the hub is a known
    // cosmetic. A GUI-subsystem switch is a POST-ALPHA owner
    // decision on file (the lane report's queued list) — no
    // build-config change here.
    //
    // E11: argv is collected ONCE and parsed ONCE into the typed
    // command; every mode's values and relational rules are
    // validated before any store, window, or workload below.
    let argv: Vec<String> = std::env::args().collect();
    let command = match parse_command(&argv) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("error: {message}");
            std::process::exit(1);
        }
    };
    match command {
        #[cfg(all(feature = "sqlite", feature = "presentation"))]
        Command::AppHub => {
            if let Err(error) = engine_slice::app::run_hub() {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
        }
        #[cfg(feature = "sqlite")]
        Command::AppProject { action, root } => {
            use engine_slice::app::ProjectService;
            let result = (|| -> Result<(), String> {
                // P0-EDITOR-2 stage 2 (E03): the MOVE success line
                // reports the CHANGED object — the moved id's stable
                // identity and committed pose, never the document's
                // first object (the base tree printed `object 1
                // "Crate"` after moving a named other object, a
                // false postcondition output). The create/open arms
                // keep the first-object line (their existing
                // contract — a fresh project's born object).
                let message = match action {
                    ProjectAction::New => {
                        let project = ProjectService::create(&root)?;
                        let line = first_object_line(&project, "created");
                        project.close()?;
                        line
                    }
                    ProjectAction::Open => {
                        let project = ProjectService::open(&root)?;
                        let line = first_object_line(&project, "opened");
                        project.close()?;
                        line
                    }
                    ProjectAction::Move { id, translation } => {
                        let mut project = ProjectService::open(&root)?;
                        project.move_object(id, translation)?;
                        let object = project
                            .object_with(id)
                            .cloned()
                            .ok_or_else(|| format!("the scene has no object with ID {id}"))?;
                        let line = format!(
                            "saved project {:?} at {} (tick {})\nobject {} {:?} at {:?}",
                            project.name(),
                            project.root().display(),
                            project.clock_tick(),
                            object.id,
                            object.name,
                            object.translation,
                        );
                        project.close()?;
                        line
                    }
                    ProjectAction::BindSign { id, sign } => {
                        // The scripted half of the SHARED bind command:
                        // the same `ProjectService::bind_sign` the hub's
                        // human form drives. The success line names the
                        // bound object, the sign identity, and the minted
                        // definition — the witness a scripted client reads
                        // back (never a hash-free "ok").
                        let mut project = ProjectService::open(&root)?;
                        let definition = project.bind_sign(id, sign)?;
                        let object = project
                            .object_with(id)
                            .cloned()
                            .ok_or_else(|| format!("the scene has no object with ID {id}"))?;
                        let line = format!(
                            "saved project {:?} at {} (tick {})\nobject {} {:?} bound sign {} through definition {}",
                            project.name(),
                            project.root().display(),
                            project.clock_tick(),
                            object.id,
                            object.name,
                            sign.hash.hex(),
                            definition,
                        );
                        project.close()?;
                        line
                    }
                    ProjectAction::Route(goal) => {
                        use engine_core::navigation::RouteError;
                        let project = ProjectService::open(&root)?;
                        // Validate the saved scene under the editor's Play rules.
                        // Release the writer even when admission refuses the scene.
                        let session = project.derive_saved_play_instance_checked();
                        project.close()?;
                        match session?.route_from_spawn(goal) {
                            Ok(path) => {
                                use std::fmt::Write;
                                let mut json = String::from(r#"{"reachable":true,"path":["#);
                                for (index, [x, z]) in path.into_iter().enumerate() {
                                    if index != 0 {
                                        json.push(',');
                                    }
                                    write!(json, "[{x},{z}]").unwrap();
                                }
                                json.push_str("]}");
                                json
                            }
                            Err(error) => {
                                let reason = match error {
                                    RouteError::StartBlocked => "start_blocked",
                                    RouteError::GoalBlocked => "goal_blocked",
                                    RouteError::Disconnected => "disconnected",
                                    other => return Err(format!("invalid route query {other:?}")),
                                };
                                format!(r#"{{"reachable":false,"reason":"{reason}"}}"#)
                            }
                        }
                    }
                    ProjectAction::ActiveSign { id } => {
                        let project = ProjectService::open(&root)?;
                        project
                            .object_with(id)
                            .ok_or_else(|| format!("the scene has no object with ID {id}"))?;
                        let line = match project.active_sign(id) {
                            Some((definition, sign)) => format!(
                                "{{\"object\":{id},\"active\":true,\"definition\":{definition},\"sign\":\"{}\"}}",
                                sign.hash.hex()
                            ),
                            None => format!("{{\"object\":{id},\"active\":false}}"),
                        };
                        project.close()?;
                        line
                    }
                };
                println!("{message}");
                Ok(())
            })();
            if let Err(error) = result {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
        }
        Command::ReplayRecord { root } => {
            match engine_slice::replay_report::record_canonical_package(&root) {
                Ok(summary) => {
                    for line in summary.output_lines() {
                        println!("replay-verify: {line}");
                    }
                }
                Err(error) => {
                    eprintln!("error: recording the package failed: {error}");
                    std::process::exit(1);
                }
            }
        }
        Command::ReplayVerify { root } => {
            match engine_slice::replay_report::verify_package(&root) {
                Ok(verdict) => {
                    for line in verdict.output_lines() {
                        println!("replay-verify: {line}");
                    }
                    std::process::exit(verdict.exit_code());
                }
                Err(error) => {
                    eprintln!("error: reading the package failed: {error}");
                    std::process::exit(1);
                }
            }
        }
        Command::ReplaySeek { root, tick } => {
            match engine_slice::replay_checkpoint::verify_seek(&root, tick) {
                Ok(verdict) => {
                    for line in verdict.output_lines() {
                        println!("replay-verify: {line}");
                    }
                    std::process::exit(verdict.exit_code());
                }
                Err(error) => {
                    eprintln!("error: reading the package failed: {error}");
                    std::process::exit(1);
                }
            }
        }
        Command::ReplayBatch { root, ticks } => {
            // ONE admission per open (the D5 ruling's batch door): the
            // generation identity prints once; every target's verdict
            // rides the held generation; the exit code is the FIRST
            // non-zero among the seeks' (0 when every target matched).
            match engine_slice::replay_checkpoint::ReplaySession::open(&root) {
                Ok(Ok(session)) => {
                    println!("replay-batch: generation {}", session.generation_hex());
                    println!("replay-batch: targets {}", ticks.len());
                    let mut exit = 0i32;
                    for target in &ticks {
                        println!("replay-batch: target {target}");
                        match session.seek(*target) {
                            Ok(verdict) => {
                                for line in verdict.output_lines() {
                                    println!("replay-verify: {line}");
                                }
                                let code = verdict.exit_code();
                                if exit == 0 && code != 0 {
                                    exit = code;
                                }
                            }
                            Err(error) => {
                                eprintln!(
                                    "error: reading the package failed for target {target}: {error}"
                                );
                                if exit == 0 {
                                    exit = 1;
                                }
                            }
                        }
                    }
                    std::process::exit(exit);
                }
                Ok(Err(verdict)) => {
                    // The open itself refused (admission or the
                    // directory inspection) — the target list never
                    // runs; the verdict's own exit code stands.
                    for line in verdict.output_lines() {
                        println!("replay-verify: {line}");
                    }
                    std::process::exit(verdict.exit_code());
                }
                Err(error) => {
                    eprintln!("error: reading the package failed: {error}");
                    std::process::exit(1);
                }
            }
        }
        Command::ReplayTimeline { root } => {
            // The keyboard timeline door (the D5 ruling's B6): the
            // timeline rides the ONE verdict path (the shared session
            // — the same answers the agent CLI gets). The key script
            // comes from stdin; every press answers with the
            // machine-checkable state + the fixed-width strip (the
            // fixed-size capture form). A non-Match verdict's lines
            // ride below the state (the divergence/refusal detail is
            // what an operator reads; a Match is summarized by the
            // state). `quit` or EOF ends the script; the exit is 0.
            let session = match engine_slice::replay_checkpoint::ReplaySession::open(&root) {
                Ok(Ok(session)) => session,
                Ok(Err(verdict)) => {
                    for line in verdict.output_lines() {
                        println!("replay-verify: {line}");
                    }
                    std::process::exit(verdict.exit_code());
                }
                Err(error) => {
                    eprintln!("error: reading the package failed: {error}");
                    std::process::exit(1);
                }
            };
            let mut controller = engine_slice::timeline::TimelineController::open(session);
            println!(
                "replay-timeline: opened generation {} total {} markers {}",
                controller.generation_hex(),
                controller.total(),
                controller
                    .markers()
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            );
            use std::io::BufRead as _;
            for line in std::io::stdin().lock().lines() {
                let line = match line {
                    Ok(line) => line,
                    Err(error) => {
                        eprintln!("error: reading the key script failed: {error}");
                        std::process::exit(1);
                    }
                };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed == "quit" {
                    break;
                }
                println!("replay-timeline: key {trimmed}");
                match parse_timeline_key(trimmed) {
                    Ok(key) => {
                        controller.press(key);
                        controller.run_pending();
                    }
                    Err(refusal) => {
                        // The door's own refusal (an unknown key):
                        // precise, visible, and the script continues.
                        println!("replay-timeline: refusal: {refusal}");
                        continue;
                    }
                }
                let verdict_field = match controller.last_verdict() {
                    Some(verdict) => verdict.exit_code().to_string(),
                    None => "-".to_owned(),
                };
                let divergence_field = match controller.divergence() {
                    Some((tick, _)) => tick.to_string(),
                    None => "-".to_owned(),
                };
                let requested_field = match controller.requested() {
                    Some(target) => target.to_string(),
                    None => "-".to_owned(),
                };
                let refusal_field = controller.refusal().unwrap_or("-").to_owned();
                let window_field = match controller.window() {
                    Some((start, end)) => format!("{start}-{end}"),
                    None => "-".to_owned(),
                };
                println!(
                    "replay-timeline: requested={requested_field} displayed={} verified={} window={window_field} divergence={divergence_field} verdict={verdict_field} refusal={refusal_field}",
                    controller.displayed(),
                    controller.verified()
                );
                println!("replay-timeline: strip |{}|", controller.render());
                // A non-Match verdict's lines ride below the state
                // (the divergence/refusal detail is what an operator
                // reads; a Match is summarized by the state).
                if let Some(verdict) = controller.last_verdict().filter(|verdict| {
                    !matches!(
                        verdict,
                        engine_slice::replay_checkpoint::SeekVerdict::Match { .. }
                    )
                }) {
                    for line in verdict.output_lines() {
                        println!("replay-verify: {line}");
                    }
                }
            }
        }
        Command::WorkflowStrip { root } => {
            // WS (the wave-3 workflow strip): the human strip over
            // the SAME session the timeline door opens — the strip is
            // a view/input layer, never a second state-holder. One
            // admission, the ONE verdict path (the same answers the
            // agent CLI gets); every key answers with the fixed-size
            // capture block and the machine-readable JSON panel (the
            // door itself is a thin print loop — the whole body lives
            // in the view, witnessed by its battery). `quit` or EOF
            // ends the script; the exit is 0.
            let session = match engine_slice::replay_checkpoint::ReplaySession::open(&root) {
                Ok(Ok(session)) => session,
                Ok(Err(verdict)) => {
                    for line in verdict.output_lines() {
                        println!("replay-verify: {line}");
                    }
                    std::process::exit(verdict.exit_code());
                }
                Err(error) => {
                    eprintln!("error: reading the package failed: {error}");
                    std::process::exit(1);
                }
            };
            let controller = engine_slice::timeline::TimelineController::open(session);
            let mut strip = engine_slice::workflow_strip::WorkflowStrip::open(controller);
            println!(
                "workflow-strip: opened generation {} total {} markers {}",
                strip.controller().generation_hex(),
                strip.controller().total(),
                strip
                    .controller()
                    .markers()
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            );
            use std::io::BufRead as _;
            for line in std::io::stdin().lock().lines() {
                let line = match line {
                    Ok(line) => line,
                    Err(error) => {
                        eprintln!("error: reading the key script failed: {error}");
                        std::process::exit(1);
                    }
                };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed == "quit" {
                    break;
                }
                for out in strip.handle_line(trimmed) {
                    println!("{out}");
                }
            }
        }
        Command::Help => {
            println!("{HELP}");
            // E10: the headless build's own note — appended after the
            // shared text, so the default configuration's help output
            // stays byte-identical.
            #[cfg(not(feature = "presentation"))]
            println!(
                "This build is HEADLESS (built without the presentation feature): the \
                 window, render, corner, scene, player, playable, combat, encounter, \
                 soak, and render-benchmark modes are compile-time absent; the \
                 simulation, persistence, replay, and selftest modes above remain \
                 available. Running with no mode refuses (the project hub is a \
                 presentation surface); --stdin opens the interactive workbench \
                 prompt."
            );
        }
        Command::Stdin => {
            // The 2026-12-02 front-door ruling: this prompt is the
            // WORKBENCH surface, reached only through the explicit
            // --stdin flag (the no-mode default is the project hub).
            // The banner is a user-facing product surface — it names
            // the product (PostRust) and the current mode surfaces,
            // never the historical workbench identity (Sektor7).
            println!(
                "PostRust — interactive workbench prompt (the stdin CLI, reached with \
                 --stdin; --app opens the project hub; --render for the Vulkan demo; \
                 --demo-persist <dir> for the integrated campaign demonstration; \
                 --window for the shell; --soak <secs> for the loop soak; \
                 --fingerprint-selftest for the determinism check)"
            );
            println!("Type 'help' for commands; 'quit' or Ctrl-D exits cleanly.");

            let mut session = Session::new();
            let stdin = io::stdin();
            let mut stdout = io::stdout();
            let mut line = String::new();
            loop {
                print!("> ");
                let _ = stdout.flush();
                line.clear();
                match stdin.read_line(&mut line) {
                    Ok(0) => break, // EOF: clean shutdown
                    Ok(_) => match session.execute_line(&line) {
                        Ok(Outcome::Running(text)) => {
                            if !text.is_empty() {
                                let _ = writeln!(stdout, "{text}");
                            }
                        }
                        Ok(Outcome::Quit) => break,
                        Err(message) => {
                            let _ = writeln!(stdout, "error: {message}");
                        }
                    },
                    Err(error) => {
                        let _ = writeln!(stdout, "input error: {error}");
                        break;
                    }
                }
            }
            let _ = writeln!(stdout, "clean shutdown");
        }
        Command::FingerprintSelftest => {
            let (engine, state) = run_selftest();
            println!("engine={engine}");
            println!("state={state}");
        }
        Command::SaveSelftest => {
            // Stage 5 Batch 1: canonical save bytes of a fixed
            // scenario — length + FNV-1a digest, deterministic
            // across processes and platforms (CI double-runs this
            // and pins both values).
            let (len, digest) = engine_slice::save_demo::run_save_selftest();
            println!("save-len={len}");
            println!("save-fnv={digest}");
        }
        Command::Benchmark(Benchmark::Persistence) => {
            // Stage 5 Batch 5: the persistence performance benchmark
            // (the GO's fourth item) — pod results, NOT
            // physical-rig evidence.
            engine_slice::benchmark::run();
        }
        Command::Benchmark(Benchmark::Instrumentation) => {
            // S6-C1: the instrumentation-overhead benchmark — the
            // same deterministic headless workload with evidence
            // collection disabled and enabled, plus the
            // produce-path cost (pod results, observational; never
            // CI thresholds).
            engine_slice::benchmark::run_instrumentation_overhead();
        }
        Command::Benchmark(Benchmark::EntityScale) => {
            // The quality audit's F-06/F-08 runway: the CPU/LOD
            // stress benchmark — the real spine over a parameterized
            // entity count (1k → 5k → 20k) under three region-LOD
            // views, with the double-run determinism proof (pod
            // results, observational; never CI thresholds).
            engine_slice::benchmark::run_entity_scale_benchmark();
        }
        Command::Benchmark(Benchmark::Locomotion) => {
            // Era 2 package A part 3: the §8.5 locomotion
            // measurement — the near-lane batch step's p99 per-tick
            // cost at the corner's 24-walker scale and the
            // 1,000-walker pathological all-present case (hit, miss,
            // and no-query collision variants), with the double-run
            // determinism proof (pod results, observational; never
            // CI thresholds).
            engine_slice::benchmark::run_locomotion_scale();
        }
        Command::Benchmark(Benchmark::Behavior) => {
            // Era 2 package A part 6: the §8.5 measurement surface —
            // the behavior-workload sustained matrix (§8.4 item 7),
            // witness enumeration cost, activation latency with
            // schedule catch-up (E-09), skip-cost curves (E-08), and
            // memory-per-NPC by tier (pod results, observational;
            // never CI thresholds).
            engine_slice::behavior_measurement::run_behavior_measurements();
        }
        #[cfg(feature = "presentation")]
        Command::Benchmark(Benchmark::RippleVisibility) => {
            // The sign-off review's pre-puddle diagnostic: the
            // matched density A/B (the shipped 320:1 admission vs
            // 160:1 vs 80:1, the same camera/seed/warm start) — the
            // opportunity census that decides between a policy
            // re-pin and the authored puddle package
            // (pod-observational; never a CI threshold).
            engine_slice::ripple_visibility::run_ripple_visibility_diagnostic();
        }
        Command::Benchmark(Benchmark::SustainedLoad) => {
            // [cycle1-P2] The F-08/F-12 sustained-load harness: the
            // measured composition table first, then the run matrix
            // over the six workload classes (pod reference evidence,
            // observational; never CI thresholds; the deterministic
            // CI regressions live in tests/sustained_load.rs).
            engine_slice::sustained_load::run_sustained_load_benchmark();
        }
        Command::Benchmark(Benchmark::FullMatrix) => {
            // [cycle1-P2] The full reference matrix (pod evidence,
            // double-run per cell, mechanical N/A skip rules) plus
            // the reduced-budget and compacted-representation
            // variants.
            engine_slice::sustained_load::run_reference_matrix();
        }
        Command::Benchmark(Benchmark::CapacityEnvelope) => {
            // [cycle2-P2] The Phase-1 capacity-envelope sweep: spine
            // isolation plus the budget sweep over the real chains
            // (reserve = 30% of budget; pod evidence, double-run per
            // cell; never CI thresholds; release is the binding CPU
            // profile).
            engine_slice::sustained_load::run_capacity_envelope();
        }
        #[cfg(feature = "presentation")]
        Command::Benchmark(Benchmark::Render) => {
            // The 2026-11-12 quality audit's F-02/F-05 render-path
            // CPU benchmark — the per-frame derived-render costs in
            // isolation (pod CPU evidence only, never real-GPU or
            // CI-threshold claims; the owner's rig is the
            // authoritative GPU benchmark).
            engine_slice::render_benchmark::run();
        }
        #[cfg(feature = "presentation")]
        Command::Benchmark(Benchmark::Encounter) => {
            if let Err(error) = engine_slice::encounter_benchmark::run() {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
        }
        Command::PerfSweep { cell } => {
            // [cycle4-E] The capability-E performance sweep: one
            // named cell per process. Wall-clock cells are
            // meaningful in --release; the logical counters are
            // profile-independent (pod evidence, observational; the
            // deterministic CI regressions live in the module's
            // tests). The unknown-cell refusal keeps its historical
            // exit code 2.
            if !engine_slice::perf_sweep::run_named(&cell) {
                eprintln!("unknown perf-sweep cell '{cell}'");
                std::process::exit(2);
            }
        }
        Command::Sim(sim) => {
            // Stage 3 headless simulation (deterministic; no GPU, no
            // window). E11: the resolved workload prints before the
            // report — the target ticks, cadence, and presence the
            // parser selected (the report's own config line carries
            // the driver-resolved rate/budget/reserve/seed).
            println!(
                "sim: ticks={} cadence={} presence={}",
                sim.ticks,
                cadence_label(sim.cadence_hz),
                presence_label(&sim.presence)
            );
            if let Err(message) = engine_slice::sim_demo::run_sim_demo(
                sim.npc_config,
                sim.sim_config,
                sim.ticks,
                sim.cadence_hz,
                sim.presence,
            ) {
                eprintln!("error: {message}");
                std::process::exit(1);
            }
        }
        Command::DemoPersist(demo) => {
            // Slice 0 integration demonstration: ONE authoritative,
            // persistently-orchestrated campaign behind the render
            // loop (founded-and-anchored or recovered; the Space
            // action; the truthful persistence overlay; the graceful
            // durable close). E11: the resolved campaign settings
            // print before any store or window work.
            let options = demo.options;
            println!(
                "demo-persist: dir={} headless={} ticks={} action-at={} fps={} frames={} \
                 present={} validation={:?} overlay={} scenario={} \
                 soak-wall-seconds={}",
                options.campaign_dir.display(),
                options.headless,
                options.headless_ticks,
                match options.action_at {
                    Some(tick) => tick.to_string(),
                    None => "none".into(),
                },
                if options.fps == 0 {
                    "uncapped".into()
                } else {
                    options.fps.to_string()
                },
                match options.frames {
                    Some(frames) => frames.to_string(),
                    None => "none".into(),
                },
                // SHELL-10 (nov29audit): the RESOLVED mode word, not
                // the coerced variant's Debug — an explicit
                // `--present fifo` prints "fifo" (as_str: Auto and
                // Fifo both present FIFO, the renderer's own
                // resolution), the same resolved word the run
                // banners print; the Debug form printed "Auto" for
                // the explicit choice.
                options.present.as_str(),
                options.validation,
                options.overlay,
                options.scenario.map(|id| id.as_str()).unwrap_or("none"),
                match options.soak_wall_seconds {
                    Some(seconds) => seconds.to_string(),
                    None => "none".into(),
                },
            );
            if options.headless {
                match engine_slice::persist_demo::run_persist_demo_headless(options) {
                    Ok(report) => {
                        report.print();
                        if report.application_failure.is_some()
                            || report.close.failure.is_some()
                            || report.evidence_failed()
                            || report.scenario_failed()
                        {
                            std::process::exit(1);
                        }
                    }
                    Err(message) => {
                        eprintln!("error: {message}");
                        std::process::exit(1);
                    }
                }
            } else {
                // E10: the GRAPHICAL campaign (the render loop, the
                // wall-clock integrated soak) is presentation-only;
                // the headless build refuses it here — after the
                // resolved-settings print, before any store or
                // window is touched.
                #[cfg(feature = "presentation")]
                {
                    if let Err(message) = engine_slice::persist_demo::run_persist_demo(options) {
                        eprintln!("error: {message}");
                        std::process::exit(1);
                    }
                }
                #[cfg(not(feature = "presentation"))]
                {
                    eprintln!(
                        "error: the graphical campaign requires the `presentation` feature \
                         (this engine-slice build is headless; run \
                         --demo-persist <dir> --headless for the headless campaign lifecycle)"
                    );
                    std::process::exit(1);
                }
            }
        }
        #[cfg(feature = "presentation")]
        Command::Scene(scene) => {
            // THE P4 SECOND SCENE'S CLI ROUTE (the design's §7, open
            // question 1's shape): the garage route with its own
            // small flag set (--wet, --frames) and the shared
            // graphics options.
            if let Err(e) = engine_slice::garage_demo::run(
                scene.frames,
                scene.wet,
                scene.present.to_renderer(),
                scene.validation.to_renderer(),
            ) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
        #[cfg(feature = "presentation")]
        Command::Corner(corner) => {
            if let Err(e) = engine_slice::corner_demo::run(
                corner.night,
                corner.fps,
                corner.present.to_renderer(),
                corner.validation.to_renderer(),
                corner.populated,
                corner.proxy_reference,
                corner.proxy_instanced,
                corner.shadows,
                corner
                    .free_look
                    .then_some(engine_slice::corner_demo::FreeLookOptions {
                        frames: corner.free_look_frames,
                    }),
                corner.sky,
                corner.day_night,
                corner.post,
                corner.wet,
                corner.behavior,
                corner.weather,
                corner.ripple_decimation,
                corner.audio,
                corner.capture_frames,
            ) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
        #[cfg(feature = "presentation")]
        Command::Render(options) => {
            if let Err(message) = engine_slice::render_demo::run_render_demo(options) {
                eprintln!("error: {message}");
                if message.contains("Vulkan loader") {
                    eprintln!(
                        "(no Vulkan runtime installed? headless smoke uses \
                         SDL_VIDEODRIVER=offscreen plus a software ICD)"
                    );
                }
                std::process::exit(1);
            }
        }
        #[cfg(feature = "presentation")]
        Command::Player(options) => {
            if let Err(message) = engine_slice::player_demo::run_player_demo(options) {
                eprintln!("error: {message}");
                if message.contains("Vulkan loader") {
                    eprintln!(
                        "(no Vulkan runtime installed? headless smoke uses \
                         SDL_VIDEODRIVER=offscreen plus a software ICD)"
                    );
                }
                std::process::exit(1);
            }
        }
        Command::PlayerHeadless { ticks, script } => {
            // [cycle1-P3] the deterministic headless player path (no
            // GPU, no window — the --sim pattern). The run's own
            // summary line prints the resolved script and ticks.
            println!(
                "{}",
                engine_slice::player_demo::run_player_headless(ticks, script)
            );
        }
        #[cfg(feature = "presentation")]
        Command::Playable(options) => {
            if let Err(message) = engine_slice::playable_demo::run_playable_demo(options) {
                eprintln!("error: {message}");
                if message.contains("Vulkan loader") {
                    eprintln!(
                        "(no Vulkan runtime installed? headless smoke uses \
                         SDL_VIDEODRIVER=offscreen plus a software ICD)"
                    );
                }
                std::process::exit(1);
            }
        }
        Command::PlayableHeadless => {
            // [cycle2-P1] The deterministic headless scenario: the
            // full gatehouse loop with the event log, camera
            // samples, and the trace fingerprint (no GPU, no
            // window).
            println!("{}", engine_slice::playable_demo::run_playable_headless());
        }
        #[cfg(feature = "presentation")]
        Command::Encounter(encounter) => {
            // [cycle4-D] The integrated encounter (the crossfire
            // courtyard): the Cycle-4 capability-D demonstration —
            // the lifecycle-gated multi-mechanism scenario.
            if let Err(message) = engine_slice::encounter_demo::run_encounter_demo_with_hud_scale(
                encounter.options,
                encounter.hud_scale,
            ) {
                eprintln!("error: {message}");
                if message.contains("Vulkan loader") {
                    eprintln!(
                        "(no Vulkan runtime installed? headless smoke uses \
                         SDL_VIDEODRIVER=offscreen plus a software ICD)"
                    );
                }
                std::process::exit(1);
            }
        }
        Command::EncounterHeadless => {
            // [cycle4-D] The deterministic WINNABLE encounter
            // scenario: the event log, the healths, the terminal
            // record, and the trace fingerprints (no GPU, no window)
            // — labels per the ratified EVENT-TIMESTAMPS contract.
            println!(
                "{}",
                engine_slice::encounter_demo::run_encounter_winnable_headless()
            );
        }
        Command::EncounterFailureHeadless => {
            // [cycle4-D] The reproducible FAILURE scenario (the
            // player who does not fight back loses).
            println!(
                "{}",
                engine_slice::encounter_demo::run_encounter_failure_headless()
            );
        }
        Command::EncounterWaveHeadless => {
            // [cycle4-D] The deterministic WAVE winnable scenario:
            // the 4-adversary 2-wave composition, both weapons (NEW
            // pins — the single-adversary traces are guards).
            println!(
                "{}",
                engine_slice::encounter_demo::run_encounter_wave_winnable_headless()
            );
        }
        Command::EncounterWaveFailureHeadless => {
            // [cycle4-D] The WAVE failure scenario (the
            // multi-adversary pressure defeats the standing player).
            println!(
                "{}",
                engine_slice::encounter_demo::run_encounter_wave_failure_headless()
            );
        }
        #[cfg(feature = "presentation")]
        Command::Combat(options) => {
            // [cycle3-P6] The integrated playable combat encounter
            // (the arena): movement + camera + fire + the adversary
            // + visible feedback, demonstrated together.
            if let Err(message) = engine_slice::combat_demo::run_combat_demo(options) {
                eprintln!("error: {message}");
                if message.contains("Vulkan loader") {
                    eprintln!(
                        "(no Vulkan runtime installed? headless smoke uses \
                         SDL_VIDEODRIVER=offscreen plus a software ICD)"
                    );
                }
                std::process::exit(1);
            }
        }
        Command::CombatHeadless => {
            // [cycle3-P6] The deterministic WINNABLE encounter
            // scenario: the event log, both healths, the outcome,
            // and the trace fingerprint (no GPU, no window).
            println!("{}", engine_slice::combat_demo::run_combat_headless());
        }
        Command::CombatFailureHeadless => {
            // [cycle3-P6] The reproducible FAILURE scenario (the
            // player who does not fight back loses).
            println!(
                "{}",
                engine_slice::combat_demo::run_combat_failure_headless()
            );
        }
        #[cfg(feature = "presentation")]
        Command::Window { dummy, frames } => {
            // Headless smoke: 180 frames (~3 s at the 60 fps target).
            // SHELL-27: a real-driver run's explicit --frames bound
            // is its own auto-quit (parse refuses the bound together
            // with --dummy, so the two never meet here).
            let frame_limit = frames.or(if dummy { Some(180) } else { None });
            if let Err(message) = window_demo::run_window_demo(dummy, frame_limit) {
                eprintln!("error: {message}");
                if !dummy {
                    eprintln!(
                        "(no graphical session available? \
                         use `--window --dummy` for the headless smoke)"
                    );
                }
                std::process::exit(1);
            }
        }
        #[cfg(feature = "presentation")]
        Command::Soak { seconds, real } => {
            if let Err(message) = window_demo::run_soak(seconds, real) {
                eprintln!("error: {message}");
                std::process::exit(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, parse_command, parse_fps, parse_timeline_key};

    fn argv(list: &[&str]) -> Vec<String> {
        let mut full = vec![String::from("engine-slice")];
        full.extend(list.iter().map(|token| token.to_string()));
        full
    }

    fn parse(list: &[&str]) -> Result<Command, String> {
        parse_command(&argv(list))
    }

    /// The refusal message for a list that must not parse.
    fn refusal(list: &[&str]) -> String {
        match parse(list) {
            Ok(_) => panic!("{list:?} must be refused"),
            Err(message) => message,
        }
    }

    #[test]
    fn fps_uncapped_selects_zero_pacing() {
        assert_eq!(parse_fps("uncapped"), Ok(0));
    }

    #[test]
    fn fps_numeric_zero_is_refused_with_uncapped_direction() {
        // F-09: every numeric spelling of zero is refused — the old
        // behavior clamped them all to a silent 1 FPS pacing.
        for zero in ["0", "00", "+0"] {
            let refusal = parse_fps(zero).expect_err("numeric zero must be refused");
            assert!(
                refusal.contains("--fps uncapped"),
                "the refusal must direct to uncapped: {refusal}"
            );
            assert!(
                refusal.contains("1 FPS"),
                "the refusal must state the old silent 1 FPS clamp: {refusal}"
            );
        }
    }

    #[test]
    fn fps_numeric_targets_clamp_from_above_only() {
        assert_eq!(parse_fps("1"), Ok(1));
        assert_eq!(parse_fps("60"), Ok(60));
        assert_eq!(parse_fps("1000"), Ok(1000));
        assert_eq!(parse_fps("2400"), Ok(1000));
    }

    #[test]
    fn fps_non_numeric_values_are_refused() {
        // E11 (ADAPTED from fps_non_numeric_values_stay_lenient —
        // flagged for orchestrator verification): the pre-E11
        // lenient contract returned Ok(None) — the caller silently
        // kept the 60 default — which let a typo pace a supposedly
        // uncapped measurement. The typed CLI refuses non-numeric
        // values in every mode with corner's pre-E11 message.
        for text in ["banana", "-1", "sixty"] {
            let refusal = parse_fps(text).expect_err("non-numeric values must be refused");
            assert_eq!(refusal, "--fps requires 1-1000 or uncapped");
        }
    }

    #[test]
    fn player_headless_script_parsing_and_tick_bounds() {
        use engine_slice::player_demo::HeadlessScript;
        assert_eq!(
            HeadlessScript::parse("settle"),
            Some(HeadlessScript::Settle)
        );
        assert_eq!(HeadlessScript::parse("walk"), Some(HeadlessScript::Walk));
        assert_eq!(
            HeadlessScript::parse("jump"),
            Some(HeadlessScript::WalkJump)
        );
        assert_eq!(HeadlessScript::parse("tour"), Some(HeadlessScript::Tour));
        assert_eq!(
            HeadlessScript::parse("spin"),
            None,
            "unknown scripts are not silently reinterpreted"
        );
        // The CLI tick bound (the house clamp pattern).
        assert_eq!(0u64.clamp(1, 1_000_000), 1);
        assert_eq!(2_000_000u64.clamp(1, 1_000_000), 1_000_000);
    }

    #[test]
    #[cfg(feature = "presentation")]
    fn player_options_defaults_match_the_demo_contract() {
        let options = engine_slice::player_demo::PlayerOptions::default();
        assert_eq!(options.fps, 60);
        assert_eq!(options.frames, None);
        assert!(options.overlay);
        assert_eq!(
            options.present,
            engine_slice::presentation_options::PresentModePreference::Auto
        );
        assert_eq!(
            options.validation,
            engine_slice::presentation_options::ValidationPreference::Auto
        );
    }

    #[test]
    fn mode_selection_help_guards_and_the_flag_shaped_no_mode_refusal() {
        // Help wins from any position, over every guard and mode
        // (the historical precedence).
        assert!(matches!(parse(&["--sim", "--help"]), Ok(Command::Help)));
        assert!(matches!(parse(&["-h"]), Ok(Command::Help)));
        assert!(matches!(
            parse(&["--scenario", "stage6-v1", "--help"]),
            Ok(Command::Help)
        ));
        // No mode selected: the per-configuration default is the
        // front-door witnesses' own invariant (zero args → the
        // project hub under sqlite+presentation; the typed headless
        // refusal otherwise — the 2026-12-02 ruling, pinned above);
        // here the SHARED guard — a flag-shaped token (a probable
        // mode typo) is refused loudly in every build, ahead of the
        // dispatch.
        let refusal = refusal(&["--rendr"]);
        assert!(
            refusal.contains("unrecognized argument --rendr"),
            "{refusal}"
        );
    }

    /// The owner's 2026-12-02 walkthrough ruling (finding #1): ZERO
    /// ARGUMENTS OPENS THE HUB — the no-mode default becomes the
    /// editor product's project hub; the workbench stdin prompt is
    /// reachable only through its explicit --stdin flag (the witness
    /// below). Positional junk falls through to the same destination
    /// (the considered minimal change — the flag-shaped refusal
    /// ahead of it is unchanged, an ignored junk token stays
    /// ignored).
    #[test]
    #[cfg(all(feature = "sqlite", feature = "presentation"))]
    fn zero_arguments_open_the_project_hub() {
        assert!(matches!(parse(&[]), Ok(Command::AppHub)));
        assert!(matches!(parse(&["extra"]), Ok(Command::AppHub)));
    }

    /// --stdin carries the interactive workbench prompt the no-mode
    /// default used to be (the same ruling): an option-less mode, so
    /// a typo'd option is refused loudly — never a silent ignore
    /// (the selftest precedent).
    #[test]
    fn stdin_flag_selects_the_interactive_workbench_prompt() {
        assert!(matches!(parse(&["--stdin"]), Ok(Command::Stdin)));
        let refusal = refusal(&["--stdin", "--bogus"]);
        assert!(
            refusal.contains("unrecognized option --bogus for --stdin"),
            "{refusal}"
        );
    }

    /// The headless composition's front door (the same ruling): zero
    /// arguments refuses TYPED — the E10 presentation_refusal
    /// discipline, never a silent fall-back to the prompt — naming
    /// the build, the modes that REMAIN available, and --stdin (the
    /// prompt is pure CPU and stays headless-reachable). The exact
    /// message is pinned: the refusal is a product surface.
    #[test]
    #[cfg(not(feature = "presentation"))]
    fn headless_zero_arguments_refuse_typed_naming_the_headless_modes() {
        assert_eq!(
            refusal(&[]),
            "no mode selected: the project hub requires the `presentation` \
             feature (this engine-slice build is headless: simulation, \
             persistence, replay, and selftest modes remain available, and \
             --stdin opens the interactive workbench prompt; rebuild with \
             the presentation feature for the project hub)"
        );
    }

    /// The front door's FOURTH branch (the F-06 residual the dec2
    /// C1 review closeout registered 2026-12-04): a presentation
    /// build WITHOUT SQLite has no persistence backend for the hub,
    /// so the zero-argument default refuses typed — naming the
    /// missing feature exactly as the explicit `--app` flag does
    /// there (the wf1 shape, `parse_command`'s no-mode comment) —
    /// never a silent fall-back to the stdin prompt. `--stdin` stays
    /// the explicit prompt route in this composition too (the
    /// unconditional witness above). The exact message is pinned:
    /// the refusal is a product surface.
    #[test]
    #[cfg(all(not(feature = "sqlite"), feature = "presentation"))]
    fn presentation_without_sqlite_zero_arguments_refuse_typed_naming_the_missing_backend() {
        assert_eq!(
            refusal(&[]),
            "--app requires the sqlite feature (the no-mode default is the project hub)"
        );
        // Positional junk falls through to the same refusal (the
        // no-mode guard's considered minimal-change shape — an
        // ignored junk token stays ignored, never a new error class).
        assert_eq!(
            refusal(&["extra"]),
            "--app requires the sqlite feature (the no-mode default is the project hub)"
        );
    }

    #[test]
    fn ambiguous_mode_selection_is_refused() {
        // The cascade silently resolved these by precedence order
        // (--sim outranked --render; the selftest outranked --sim);
        // the typed CLI refuses the ambiguity instead.
        for list in [
            &["--sim", "--render"][..],
            &["--fingerprint-selftest", "--save-selftest"][..],
            &["--sim", "--benchmark-perf-sweep", "floor-4"][..],
        ] {
            let refusal = refusal(list);
            assert!(refusal.contains("ambiguous mode selection"), "{refusal}");
        }
        // A repeated keyword is the historical no-op, not ambiguity.
        assert!(matches!(
            parse(&["--sim", "--sim", "--ticks", "5"]),
            Ok(Command::Sim(_))
        ));
    }

    #[test]
    fn integrated_soak_flags_still_require_demo_persist() {
        // The C3-F5B guard fires before mode dispatch — a soak flag
        // without --demo-persist is refused even when a mode like
        // --sim is present.
        let refusal = refusal(&["--sim", "--scenario", "stage6-v1"]);
        assert!(refusal.contains("require --demo-persist"), "{refusal}");
    }

    #[test]
    fn sim_options_defaults_clamps_and_refusals() {
        // The documented defaults (600 ticks, 60 Hz cadence, no
        // presence, the lib configs untouched).
        match parse(&["--sim"]) {
            Ok(Command::Sim(sim)) => {
                assert_eq!(sim.ticks, 600);
                assert_eq!(sim.cadence_hz, 60);
                assert!(sim.presence.is_none());
                assert_eq!(
                    sim.npc_config.seed,
                    engine_slice::npc::NpcConfig::default().seed
                );
                assert_eq!(
                    sim.sim_config.budget,
                    engine_slice::sim::SimConfig::default().budget
                );
            }
            _ => panic!("--sim must parse"),
        }
        // The pinned house clamps stay clamps (never refusals).
        match parse(&["--sim", "--ticks", "0"]) {
            Ok(Command::Sim(sim)) => assert_eq!(sim.ticks, 1),
            _ => panic!("--sim --ticks 0 must parse"),
        }
        match parse(&["--sim", "--ticks", "2000000", "--rate", "2000"]) {
            Ok(Command::Sim(sim)) => {
                assert_eq!(sim.ticks, 1_000_000);
                assert_eq!(sim.sim_config.tick_rate_hz, 1000);
            }
            _ => panic!("the clamped values must parse"),
        }
        match parse(&["--sim", "--cadence", "irregular", "--presence", "tour"]) {
            Ok(Command::Sim(sim)) => {
                assert_eq!(sim.cadence_hz, 0);
                assert!(sim.presence.is_some());
            }
            _ => panic!("irregular cadence and tour presence must parse"),
        }
        // Malformed values are refused, never silently defaulted
        // (the audit's defect: --ticks invalid ran 600 ticks, exit 0).
        for list in [
            &["--sim", "--ticks", "invalid"][..],
            &["--sim", "--seed", "not-a-number"][..],
            &["--sim", "--cadence", "sometimes"][..],
            &["--sim", "--presence", "wander"][..],
            &["--sim", "--tick", "5"][..],
            &["--sim", "--ticks"][..],
        ] {
            assert!(parse(list).is_err(), "{list:?} must be refused");
        }
    }

    #[test]
    fn demo_persist_directory_and_soak_contract() {
        // The campaign directory is required and must not be a flag.
        let missing = refusal(&["--demo-persist"]);
        assert!(missing.contains("--demo-persist requires a campaign directory"));
        assert!(parse(&["--demo-persist", "--headless"]).is_err());
        // The scenario horizon defaults the headless replay budget
        // when --ticks is absent; an explicit --ticks caps it.
        match parse(&[
            "--demo-persist",
            "d",
            "--headless",
            "--scenario",
            "stage6-v1-short",
        ]) {
            Ok(Command::DemoPersist(demo)) => {
                let horizon = demo
                    .options
                    .scenario
                    .expect("the scenario parses")
                    .horizon();
                assert_eq!(demo.options.headless_ticks, horizon);
            }
            _ => panic!("the scenario headless form must parse"),
        }
        match parse(&[
            "--demo-persist",
            "d",
            "--headless",
            "--scenario",
            "stage6-v1-short",
            "--ticks",
            "7",
        ]) {
            Ok(Command::DemoPersist(demo)) => assert_eq!(demo.options.headless_ticks, 7),
            _ => panic!("the explicit tick cap must parse"),
        }
        // Malformed values are refused before any store exists.
        for list in [
            &["--demo-persist", "d", "--headless", "--ticks", "abc"][..],
            &["--demo-persist", "d", "--headless", "--action-at", "soon"][..],
            &["--demo-persist", "d", "--fps", "banana"][..],
            &["--demo-persist", "d", "--bogus"][..],
        ] {
            assert!(parse(list).is_err(), "{list:?} must be refused");
        }
        // SHELL-01 (nov29audit, the E11 D-1 residual): the five soak
        // flags are value-takes exactly like the campaign directory
        // above — the token after the flag must be a VALUE, never a
        // flag-shaped option silently eaten. At the pre-fix tree the
        // demo-persist skip arm consumed one token blind and the
        // soak parser's own takes matched: `--evidence-dir
        // --no-overlay` created a directory literally named
        // `--no-overlay` while silently dropping the overlay-off
        // request (the resolved line reported `overlay=true`), and
        // `--evidence-dir --headless` in the soak shape parsed with
        // headless=false — a requested headless run silently
        // converted into the graphical soak.
        for flag in [
            "--soak-wall-seconds",
            "--stabilization-deadline-secs",
            "--scenario",
            "--scenario-seed",
            "--evidence-dir",
        ] {
            let shaped = refusal(&["--demo-persist", "d", flag, "--no-overlay"]);
            assert!(
                shaped.contains(&format!("{flag} requires a value")),
                "{flag} must refuse a flag-shaped value: {shaped}"
            );
            let missing = refusal(&["--demo-persist", "d", flag]);
            assert!(
                missing.contains(&format!("{flag} requires a value")),
                "{flag} must refuse a missing value: {missing}"
            );
        }
        // The audit's two witness argvs in their exact defect
        // shapes: the dropped overlay request (the headless replay)
        // and the eaten headless request (the soak shape).
        let dropped_overlay = refusal(&[
            "--demo-persist",
            "d",
            "--headless",
            "--scenario",
            "stage6-v1-short",
            "--evidence-dir",
            "--no-overlay",
        ]);
        assert!(
            dropped_overlay.contains("--evidence-dir requires a value (got flag --no-overlay)"),
            "the refusal names the flag and the eaten option: {dropped_overlay}"
        );
        let converted_headless = refusal(&[
            "--demo-persist",
            "d",
            "--soak-wall-seconds",
            "40",
            "--scenario",
            "stage6-v1-short",
            "--evidence-dir",
            "--headless",
        ]);
        assert!(
            converted_headless.contains("--evidence-dir requires a value (got flag --headless)"),
            "the refusal names the flag and the eaten option: {converted_headless}"
        );
        // The integrated graphical soak (the CI smoke shape) parses:
        // the soak flags are skipped here and resolved by the soak
        // scenario's own strict parser, with the evidence config
        // built and the relational rules green.
        match parse(&[
            "--demo-persist",
            "d",
            "--soak-wall-seconds",
            "40",
            "--scenario",
            "stage6-v1-short",
            "--evidence-dir",
            "evidence",
            "--validation",
            "on",
        ]) {
            Ok(Command::DemoPersist(demo)) => {
                assert_eq!(demo.options.soak_wall_seconds, Some(40));
                assert!(!demo.options.headless);
                assert!(demo.options.evidence.is_some());
                assert_eq!(
                    demo.options.validation,
                    engine_slice::presentation_options::ValidationPreference::On
                );
            }
            _ => panic!("the graphical soak form must parse"),
        }
    }

    #[test]
    #[cfg(feature = "presentation")]
    fn corner_relational_and_unknown_option_rules_preserved() {
        // Corner's pre-E11 strictness, message for message (the
        // relational rules fire before the weather value check).
        let lists: [&[&str]; 6] = [
            &["--corner", "--frames", "70"],
            &["--corner", "--behavior"],
            &["--corner", "--weather", "rain"],
            &["--corner", "--populated", "--ripple-decimation", "8"],
            &["--corner", "--populated", "--weather", "sunshine"],
            &["--corner", "--bogus"],
        ];
        for list in lists {
            let refusal = refusal(list);
            assert!(!refusal.is_empty(), "{list:?}");
        }
        // The valid composed route parses.
        assert!(matches!(
            parse(&[
                "--corner",
                "--populated",
                "--weather",
                "rain",
                "--ripple-decimation",
                "160",
                "--fps",
                "uncapped",
                "--validation",
                "on"
            ]),
            Ok(Command::Corner(_))
        ));
    }

    /// The DE-4 capture harness's argv contract (rig-plan §2's gap):
    /// the L-B rig shape — the maximal scripted corner route with the
    /// fixed-frame capture list — parses into the typed command with
    /// the frame list typed through. RED at base: the flag did not
    /// exist (the scripted route had no capture leg), so the strict
    /// parser refused it as an unknown corner option.
    #[test]
    #[cfg(feature = "presentation")]
    fn corner_capture_frames_lb_shape_parses() {
        match parse(&[
            "--corner",
            "--populated",
            "--shadows",
            "--sky",
            "--post",
            "--wet",
            "--weather",
            "rain",
            "--day-night",
            "240",
            "--capture-frames",
            "61,301,601",
        ]) {
            Ok(Command::Corner(corner)) => {
                assert_eq!(
                    corner.capture_frames.as_deref(),
                    Some(&[61u64, 301, 601][..]),
                    "the frame list reaches the command typed through"
                );
            }
            Ok(_) => panic!("the L-B capture shape must resolve to the corner mode"),
            Err(message) => panic!("the L-B capture shape must parse: {message}"),
        }
    }

    /// The capture-frames argv refusals (the E11 discipline — every
    /// malformed spelling a loud typed refusal, never a silent
    /// default): the missing value, the malformed list, the repeated
    /// or descending frame, and the scripted-route-only relational
    /// rule.
    #[test]
    #[cfg(feature = "presentation")]
    fn corner_capture_frames_refusals() {
        // The malformed list shapes (the parser's own contract,
        // witnessed here at the argv level too).
        for list in [
            vec!["--corner", "--capture-frames"],
            vec!["--corner", "--capture-frames", ""],
            vec!["--corner", "--capture-frames", "61,"],
            vec!["--corner", "--capture-frames", ",61"],
            vec!["--corner", "--capture-frames", "61,,301"],
            vec!["--corner", "--capture-frames", "x"],
            vec!["--corner", "--capture-frames", "61,x"],
            vec!["--corner", "--capture-frames", "-1"],
            vec!["--corner", "--capture-frames", "61,61"],
            vec!["--corner", "--capture-frames", "301,61"],
        ] {
            let message = refusal(&list);
            assert!(
                message.contains("--capture-frames"),
                "{list:?} must refuse naming the flag: {message}"
            );
        }
        // The relational rule: the leg drives the SCRIPTED route's
        // fixed frames — the interactive camera has none.
        let message = refusal(&["--corner", "--free-look", "--capture-frames", "61"]);
        assert!(
            message.contains("--capture-frames requires the scripted route"),
            "the free-look combination must refuse typed: {message}"
        );
    }

    #[test]
    #[cfg(feature = "presentation")]
    fn shared_graphics_parsers_validate_every_mode() {
        // One parser, the same refusals in every graphical mode (the
        // old cascade silently kept the defaults here).
        for mode in [
            "--render",
            "--player",
            "--playable",
            "--encounter",
            "--combat",
        ] {
            for list in [
                &[mode, "--present", "bogus"][..],
                &[mode, "--validation", "sometimes"][..],
                &[mode, "--fps", "banana"][..],
                &[mode, "--fps"][..],
                &[mode, "--bogus"][..],
            ] {
                assert!(parse(list).is_err(), "{list:?} must be refused");
            }
        }
        // The encounter HUD scale keeps its pre-E11 bounds refusal.
        assert!(parse(&["--encounter", "--hud-scale", "0.5"]).is_err());
        assert!(matches!(
            parse(&["--encounter", "--hud-scale", "1.5"]),
            Ok(Command::Encounter(_))
        ));
        // The scene route shares the parsers too.
        assert!(parse(&["--scene", "garage", "--present", "bogus"]).is_err());
        assert!(matches!(
            parse(&["--scene", "garage", "--wet", "--frames", "20"]),
            Ok(Command::Scene(_))
        ));
    }

    #[test]
    #[cfg(feature = "presentation")]
    fn soak_and_perf_sweep_value_contracts() {
        // The soak duration: malformed text refused (the old parser
        // silently unwrapped to 60), the 1..=3600 clamp kept.
        assert!(parse(&["--soak", "abc"]).is_err());
        assert!(parse(&["--soak"]).is_err());
        match parse(&["--soak", "999999", "--real"]) {
            Ok(Command::Soak { seconds, real }) => {
                assert_eq!(seconds, 3600);
                assert!(real);
            }
            _ => panic!("the soak must parse"),
        }
        // The perf-sweep cell comes from the token after the flag
        // (no longer position-1-only), and a missing cell name is
        // refused during parsing.
        match parse(&["--benchmark-perf-sweep", "floor-4"]) {
            Ok(Command::PerfSweep { cell }) => assert_eq!(cell, "floor-4"),
            _ => panic!("the perf sweep must parse"),
        }
        assert!(parse(&["--benchmark-perf-sweep"]).is_err());
        // The option-less commands refuse stray tokens (the old
        // cascade silently ignored them).
        assert!(parse(&["--fingerprint-selftest", "--verbose"]).is_err());
        assert!(parse(&["--benchmark-render", "--ticks", "5"]).is_err());
        assert!(matches!(
            parse(&["--fingerprint-selftest"]),
            Ok(Command::FingerprintSelftest)
        ));
    }

    /// The D2-R4-debug package modes' parse contract: one package
    /// directory per mode, through the shared value-take (a
    /// flag-shaped token can never become a directory), and NOTHING
    /// else — a stray option refuses loudly, never a silent ignore.
    #[test]
    fn replay_modes_take_exactly_one_package_directory() {
        match parse(&["--replay-record", "some-package"]) {
            Ok(Command::ReplayRecord { root }) => {
                assert_eq!(root, std::path::PathBuf::from("some-package"));
            }
            Ok(_) => panic!("the record mode must resolve to its command"),
            Err(message) => panic!("the record mode must parse: {message}"),
        }
        match parse(&["--replay-verify", "other/pkg"]) {
            Ok(Command::ReplayVerify { root }) => {
                assert_eq!(root, std::path::PathBuf::from("other/pkg"));
            }
            Ok(_) => panic!("the verify mode must resolve to its command"),
            Err(message) => panic!("the verify mode must parse: {message}"),
        }
        // Missing value, flag-shaped value, and stray tokens: each
        // refuses, naming the mode.
        assert!(refusal(&["--replay-record"]).contains("--replay-record requires a value"));
        assert!(
            refusal(&["--replay-verify", "--ticks"]).contains("--replay-verify requires a value")
        );
        assert!(
            refusal(&["--replay-record", "pkg", "--extra"])
                .contains("--replay-record takes exactly one package directory")
        );
        // Two different mode keywords remain the ambiguous
        // selection E11 refuses.
        assert!(
            refusal(&["--replay-record", "pkg", "--replay-verify", "pkg"])
                .contains("ambiguous mode selection")
        );
    }

    /// The REPLAY-2 seek mode's parse contract: one package
    /// directory then one tick NUMBER, both through the shared
    /// value-take, and NOTHING else — a typo'd extra option or a
    /// non-numeric target refuses loudly, never a silent ignore.
    #[test]
    fn replay_seek_takes_exactly_one_package_directory_and_one_tick() {
        match parse(&["--replay-seek", "some-package", "105"]) {
            Ok(Command::ReplaySeek { root, tick }) => {
                assert_eq!(root, std::path::PathBuf::from("some-package"));
                assert_eq!(tick, 105);
            }
            Ok(_) => panic!("the seek mode must resolve to its command"),
            Err(message) => panic!("the seek mode must parse: {message}"),
        }
        // Missing values (directory or tick), flag-shaped values,
        // a non-numeric tick, and stray tokens: each refuses,
        // naming the mode.
        assert!(refusal(&["--replay-seek"]).contains("--replay-seek requires a value"));
        assert!(refusal(&["--replay-seek", "pkg"]).contains("--replay-seek requires a value"));
        assert!(
            refusal(&["--replay-seek", "pkg", "--ticks"])
                .contains("--replay-seek requires a value (got flag --ticks)")
        );
        assert!(
            refusal(&["--replay-seek", "pkg", "later"])
                .contains("--replay-seek requires a tick number (got later)")
        );
        assert!(
            refusal(&["--replay-seek", "pkg", "105", "--extra"])
                .contains("--replay-seek takes exactly one package directory and one tick")
        );
    }

    /// The batch door (the D5 ruling): one directory, one or more tick
    /// NUMBERs, nothing else — every token after the directory is a
    /// target (a flag-shaped or non-numeric token refuses, naming the
    /// mode), and at least one target is required.
    #[test]
    fn replay_batch_takes_one_directory_and_one_or_more_ticks() {
        match parse(&["--replay-batch", "some-package", "90", "119", "210"]) {
            Ok(Command::ReplayBatch { root, ticks }) => {
                assert_eq!(root, std::path::PathBuf::from("some-package"));
                assert_eq!(ticks, vec![90, 119, 210]);
            }
            Ok(_) => panic!("the batch mode must resolve to its command"),
            Err(message) => panic!("the batch mode must parse: {message}"),
        }
        // Missing directory, zero targets, a flag-shaped or
        // non-numeric target: each refuses, naming the mode.
        assert!(refusal(&["--replay-batch"]).contains("--replay-batch requires a value"));
        assert!(
            refusal(&["--replay-batch", "pkg"])
                .contains("--replay-batch requires at least one tick")
        );
        assert!(
            refusal(&["--replay-batch", "pkg", "--extra"])
                .contains("--replay-batch requires tick numbers (got flag --extra)")
        );
        assert!(
            refusal(&["--replay-batch", "pkg", "later"])
                .contains("--replay-batch requires tick numbers (got later)")
        );
    }

    /// The timeline door's parse discipline (the D5 ruling's B6): one
    /// value (the package directory), and NOTHING else — a typo'd
    /// extra option refuses loudly, never a silent ignore.
    #[test]
    fn replay_timeline_takes_exactly_one_package_directory() {
        match parse(&["--replay-timeline", "some-package"]) {
            Ok(Command::ReplayTimeline { root }) => {
                assert_eq!(root, std::path::PathBuf::from("some-package"));
            }
            Ok(_) => panic!("the timeline mode must resolve to its command"),
            Err(message) => panic!("the timeline mode must parse: {message}"),
        }
        assert!(refusal(&["--replay-timeline"]).contains("--replay-timeline requires a value"));
        assert!(
            refusal(&["--replay-timeline", "pkg", "--extra"])
                .contains("--replay-timeline takes exactly one package directory")
        );
    }

    /// The key script's vocabulary: the design's keys parse to the
    /// controller's key enum; `goto <tick>` carries its number;
    /// anything else refuses precisely (the door's law — a typo is
    /// visible, never silently swallowed).
    #[test]
    fn the_timeline_key_vocabulary_parses_precisely() {
        use engine_slice::timeline::TimelineKey;
        assert_eq!(parse_timeline_key("fwd").unwrap(), TimelineKey::StepForward);
        assert_eq!(parse_timeline_key("back").unwrap(), TimelineKey::StepBack);
        assert_eq!(
            parse_timeline_key("marker").unwrap(),
            TimelineKey::NextMarker
        );
        assert_eq!(parse_timeline_key("home").unwrap(), TimelineKey::Home);
        assert_eq!(parse_timeline_key("end").unwrap(), TimelineKey::End);
        assert_eq!(parse_timeline_key("esc").unwrap(), TimelineKey::Cancel);
        assert_eq!(
            parse_timeline_key("goto 119").unwrap(),
            TimelineKey::Goto(119)
        );
        assert!(parse_timeline_key("sideways").is_err());
        assert!(parse_timeline_key("goto later").is_err());
        assert!(parse_timeline_key("goto").is_err());
    }

    /// The workflow-strip door's parse discipline (WS, the wave-3
    /// strip): the door is its own mode over the same package shape
    /// — one value, and NOTHING else (the package modes' discipline,
    /// one-value edition); the timeline door's contract is untouched.
    #[test]
    fn workflow_strip_takes_exactly_one_package_directory() {
        match parse(&["--workflow-strip", "some-package"]) {
            Ok(Command::WorkflowStrip { root }) => {
                assert_eq!(root, std::path::PathBuf::from("some-package"));
            }
            Ok(_) => panic!("the strip mode must resolve to its command"),
            Err(message) => panic!("the strip mode must parse: {message}"),
        }
        assert!(refusal(&["--workflow-strip"]).contains("--workflow-strip requires a value"));
        assert!(
            refusal(&["--workflow-strip", "pkg", "--extra"])
                .contains("--workflow-strip takes exactly one package directory")
        );
        // The ambiguity law holds over the new keyword: two different
        // modes never share an invocation (the strip does not ride
        // the timeline door, it stands beside it).
        assert!(
            refusal(&["--workflow-strip", "pkg", "--replay-timeline", "other"])
                .contains("ambiguous mode selection")
        );
    }

    /// The strip's key vocabulary (the view's input surface): the
    /// controller's keys, the strip's own routing (`tab`/`up`/
    /// `down`), the deferred `scrub`, the `run`, and the scripted
    /// in-flight `cancel-run`; anything else refuses precisely.
    #[test]
    fn the_strip_key_vocabulary_parses_precisely() {
        use engine_slice::timeline::TimelineKey;
        use engine_slice::workflow_strip::{StripKey, parse_strip_key};
        assert_eq!(parse_strip_key("tab").unwrap(), StripKey::Tab);
        assert_eq!(parse_strip_key("up").unwrap(), StripKey::Up);
        assert_eq!(parse_strip_key("down").unwrap(), StripKey::Down);
        assert_eq!(parse_strip_key("run").unwrap(), StripKey::Run);
        assert_eq!(
            parse_strip_key("fwd").unwrap(),
            StripKey::Timeline(TimelineKey::StepForward)
        );
        assert_eq!(
            parse_strip_key("goto 119").unwrap(),
            StripKey::Timeline(TimelineKey::Goto(119))
        );
        assert_eq!(parse_strip_key("scrub 100").unwrap(), StripKey::Defer(100));
        assert_eq!(
            parse_strip_key("cancel-run 200").unwrap(),
            StripKey::CancelRun(200)
        );
        assert!(parse_strip_key("shuffle").is_err());
        assert!(parse_strip_key("scrub soon").is_err());
        assert!(parse_strip_key("cancel-run").is_err());
    }

    /// SHELL-27 (nov29audit): `--window` accepts `--frames <n>` so a
    /// real-driver run can bound itself (the interactive demo's own
    /// auto-quit), while the `--dummy` smoke keeps its fixed
    /// 180-frame bound and REFUSES an explicit count — two bounds on
    /// one run is a contradiction to name, not an override to pick
    /// silently.
    #[test]
    #[cfg(feature = "presentation")]
    fn window_accepts_a_frame_bound_for_real_driver_runs() {
        match parse(&["--window", "--frames", "500"]) {
            Ok(Command::Window {
                dummy: false,
                frames: Some(500),
            }) => {}
            Ok(Command::Window { .. }) => panic!("the frame bound must reach the command"),
            Err(message) => panic!("the real-driver frame bound must parse: {message}"),
            _ => panic!("the window mode must not resolve to another command"),
        }
        // Without --frames the real-driver run stays unbounded (quit
        // is the only exit) and the smoke keeps its fixed bound.
        assert!(matches!(
            parse(&["--window"]),
            Ok(Command::Window {
                dummy: false,
                frames: None,
            })
        ));
        assert!(matches!(
            parse(&["--window", "--dummy"]),
            Ok(Command::Window {
                dummy: true,
                frames: None,
            })
        ));
    }

    #[test]
    #[cfg(feature = "presentation")]
    fn window_dummy_refuses_an_explicit_frame_bound() {
        let message = refusal(&["--window", "--dummy", "--frames", "50"]);
        assert!(
            message.contains("--frames requires a real-driver run"),
            "the dummy smoke must name the contradiction: {message}"
        );
        // The refusal is order-independent: the bound is rejected
        // wherever it appears relative to --dummy.
        let message = refusal(&["--window", "--frames", "50", "--dummy"]);
        assert!(
            message.contains("--frames requires a real-driver run"),
            "the dummy smoke must name the contradiction: {message}"
        );
    }
}
