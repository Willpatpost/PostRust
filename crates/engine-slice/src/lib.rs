//! Interactive-slice application library (Stage 0).
//!
//! The binary is a typed CLI dispatcher (E11, DECISION-E11-cli-strictness):
//! argv is parsed once into per-mode commands — the SDL shell, Vulkan
//! render, headless sim, persistence demo, soak and selftest modes. The
//! zero-argument front door has four branches: presentation+SQLite
//! builds open the project hub; a presentation build without SQLite
//! refuses typed, naming the missing persistence backend the hub needs
//! (the same refusal the explicit `--app` flag gets there); a headless
//! build refuses typed; and the interactive stdin prompt is reachable
//! only through explicit `--stdin` (the owner-ruled 2026-12-02 front
//! door; `--app` remains the explicit hub route). All logic lives here
//! so tests drive the same code paths without spawning a process.

// Only the crash-test build can stop without running destructors. The
// subprocess oracle uses a distinct exit code to detect a missed boundary.
#[cfg(all(feature = "sqlite", feature = "crash-test-seams"))]
fn interrupt_publication(phase: &str) {
    if std::env::var_os("POSTRUST_TEST_PROJECT_EXIT").is_some_and(|value| value == phase) {
        std::process::exit(86);
    }
}

pub mod admitted_skin;
// Replay and mesh import can operate without a project store.
#[cfg(not(feature = "sqlite"))]
pub mod app {
    #[cfg(feature = "presentation")]
    pub mod gltf;
    pub mod play;
    // The D6 street play core (bigzip Lane C): pure CPU like `play`
    // (engine-core surfaces only, no renderer, no persistence) — the
    // no-sqlite composition keeps it, exactly as it keeps `play`.
    pub mod street_play;
    // The wave-3 product integration mapping (the recorded route's
    // witness-pose surface): pure CPU over `street_play` alone, so the
    // no-sqlite composition keeps it exactly as it keeps the route.
    pub mod street_integration;
    // R4 (owner ruling): the slice-side residency policy — like the
    // other presentation-gated app modules (the envelope wraps
    // renderer-cooked artifacts), the no-sqlite composition keeps it
    // only where the renderer exists.
    #[cfg(feature = "presentation")]
    pub mod street_residency;
}
#[cfg(feature = "sqlite")]
pub mod app;

// (D-EE-10 item 4) The PP-B1 backup tool captures and verifies the
// SQLITE campaign database — the module exists only under
// engine-slice's `sqlite` feature (DEFAULT ON; a
// --no-default-features build is local-only and carries no backup
// surface — a database campaign cannot exist in such a build).
#[cfg(feature = "sqlite")]
pub mod backup;
pub mod behavior_measurement;
pub mod behavior_replay;
pub mod benchmark;
// E10 (the project-review headless-consumer finding): the
// whole-module presentation surface — every SDL shell mode, the
// Vulkan render demos, the lit-city/garage scene routes, the render
// census harness, the encounter presentation adapters, and the
// renderer-dependent benchmarks — compiles ONLY under the
// default-on `presentation` feature (the crate's engine-renderer
// and engine-shell edges resolve through it; a headless consumer
// builds none of it). The mixed demo modules (persist, player,
// playable, encounter, combat) and the crowd spine
// (corner_population/corner_routes/corner_behavior) carry their own
// finer-grained cfg split instead: their headless halves and
// simulation spines stay always-compiled.
#[cfg(feature = "presentation")]
pub mod census;
pub mod combat_adoption;
pub mod combat_demo;
pub mod corner_behavior;
#[cfg(feature = "presentation")]
pub mod corner_demo;
pub mod corner_population;
pub mod corner_routes;
#[cfg(feature = "presentation")]
pub mod corner_scene;
pub mod corner_timing;
#[cfg(feature = "presentation")]
pub mod corner_weather;
pub mod crossing;
#[cfg(feature = "presentation")]
pub mod encounter_benchmark;
pub mod encounter_demo;
pub mod encounter_events;
#[cfg(feature = "presentation")]
pub mod encounter_frame;
#[cfg(feature = "presentation")]
mod encounter_hud;
#[cfg(feature = "presentation")]
pub mod encounter_visuals;
pub mod frame_timing;
#[cfg(feature = "presentation")]
pub mod garage_demo;
#[cfg(feature = "presentation")]
pub mod garage_scene;
pub mod json_string;
#[cfg(feature = "presentation")]
mod lighting;
pub mod math;
mod movement;
pub mod npc;
pub mod npc_memory_lane;
pub mod orchestration;
pub mod perf_sweep;
pub mod persist_demo;
// R4-1c: the physics behavior-seam consumer drives the play session
// (`app` is the sqlite-gated persistence surface), so the module
// carries the same gate — the headless-without-sqlite composition
// has no play surface to consume.
#[cfg(feature = "sqlite")]
pub mod physics_replay;
pub mod playable_demo;
#[cfg(feature = "presentation")]
mod player_controls;
pub mod player_demo;
#[cfg(feature = "presentation")]
mod presentation;
pub mod presentation_options;
pub mod region;
#[cfg(feature = "presentation")]
pub mod region_render;
#[cfg(feature = "presentation")]
pub mod render_benchmark;
#[cfg(feature = "presentation")]
pub mod render_demo;
// D2-R4-debug: the transferable bug report / replay verifier —
// composes the play core and engine-core's digests; presentation-
// and sqlite-free (the headless composition carries it whole).
pub mod replay_checkpoint;
pub mod replay_report;
#[cfg(feature = "presentation")]
pub mod ripple_visibility;
pub mod save_demo;
pub mod session;
pub mod session_chunks;
pub mod sim;
pub mod sim_demo;
pub mod soak_evidence;
pub mod soak_scenario;
pub mod store;
pub mod sustained_load;
#[cfg(test)]
mod test_allocations;
pub mod timeline;
#[cfg(feature = "presentation")]
pub mod window_demo;
// WS (the wave-3 human/agent workflow strip): a pure-CPU view/input
// layer over the timeline controller's ONE session — no renderer, no
// persistence, no feature gate (the headless composition keeps it).
pub mod worker;
pub mod workflow_strip;
pub mod world;

// (dec2 flake corrective, 2026-12-04) The shared per-test-binary temp-root
// sequence for this crate's lib tests (the engine-persist test_roots twin;
// run 47370583031's same-nanosecond collision class retired the
// SystemTime-nanos lottery). One counter per binary: it cannot return
// twice, so concurrent same-label roots cannot collide; cross-process
// uniqueness stays the pid's job, already carried by every migrated
// format string.
#[cfg(test)]
pub(crate) mod test_roots {
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    /// The next unique component for a test temp root (monotonic within
    /// this test binary).
    pub(crate) fn next_seq() -> u64 {
        SEQ.fetch_add(1, Ordering::SeqCst)
    }
}
