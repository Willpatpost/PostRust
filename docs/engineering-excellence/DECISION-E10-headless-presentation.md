# DECISION-E10 — The headless presentation feature

Status: **IMPLEMENTED** (lane-review-x6, E10 — "Make headless application
consumers able to omit the graphics toolchain") — **OWNER-RATIFIED
2026-11-30**: all seven sub-decisions accepted on the owner's rig-session
review — D-1 both graphics edges behind the one `presentation` feature
(the audio-only-consumer split named as its two-line exit if such a
consumer ever appears); D-2 the always-compiled `*-headless` twins; D-3
the crowd-spine split (plain `CrowdAppearance` data, values verbatim,
byte-identical by construction — the layering inversion fixed, not
gated); D-4 the renderer-measuring diagnostics as presentation; D-5 the
parse-time typed refusal (presentation keywords recognized, never
falling through to the stdin prompt); D-6 the drift-pinned preference
mirror; D-7 the headless-replay soak definition. No device legs — the
feature is entirely source-level and the E10 composition gate runs in
CI's config-batteries job. The overrule clause stays available: each is
a localized revert with the witness corpus and the pinned batteries as
the safety net.

The project-review audit (E10) prescribes: "identify the smallest runnable
headless composition (simulation, persistence, replay) and put the
window/renderer routes behind a default-on PRESENTATION feature in the
existing crate. Start at module imports and CLI dispatch. Where a demo
mixes simulation and drawing, move only the presentation adapter; PRESERVE
the shared gameplay transition for interactive and headless callers." The
audit names the SQLite feature as the precedent ("the store provider can
be selected independently") and leaves open where the window/GPU route
lives and how far the headless composition reaches. Those are the choices
recorded here.

## The feature graph

`engine-slice` gains a default-on `presentation` feature that owns BOTH
graphics dependency edges:

```toml
default = ["sqlite", "presentation"]
presentation = ["dep:engine-renderer", "dep:engine-shell"]
engine-renderer = { path = "../engine-renderer", optional = true }
engine-shell   = { path = "../engine-shell",   optional = true }
```

- **The default build is unchanged** (the full interactive surface,
  byte-identical CLI contracts — verified by the unchanged pinned
  batteries: heavy-shard counts, cli_corpus 21/21, the FNV/digest
  selftest pins, the sim/presence fingerprints).
- **The headless composition is `--no-default-features --features
  sqlite`**: simulation, persistence, replay — `cargo tree -e no-dev`
  shows NO sdl3/sdl3-sys/ash/vulkan/naga/cmake-rs/wayland node (measured;
  the graph is engine-core + engine-persist + engine-animation + rusqlite
  + sha2 only).
- **A `--no-default-features` build is now BOTH local-only AND headless**
  (the pre-existing pinned CI gate `cargo check -p engine-slice
  --no-default-features` + the store_selection refusal test stay green in
  exactly that configuration; the two refusals are separate typed errors,
  each naming its own missing feature).

**D-1 — both edges behind one feature (OWNER-RATIFICATION REQUESTED).**
The audit asks "decide where the window/GPU route lives". Engine-shell
carries the SDL window/input loop AND the audio device layer AND the
RSS sampler; engine-renderer carries Vulkan/ash plus the naga
build-time shader compile. A consumer that omits the renderer but keeps
the shell still builds SDL from source (the shell's own dependency),
which defeats the finding's toolchain-omission bar ("no SDL/CMake/
Vulkan tooling"). One feature owning both edges is the smallest graph
that meets the acceptance; the cost is that audio-only consumers
(a hypothetical future headless-audio build) cannot select the shell
alone. No such consumer exists today; if one appears, the split is a
two-line feature addition (`shell = ["dep:engine-shell"]`).

## The headless composition's reach

**D-2 — the four `*-headless` demo twins stay always-compiled
(OWNER-RATIFICATION REQUESTED).** The audit's minimal list is
"simulation, persistence, replay". `--player-headless`,
`--playable-headless`, `--combat-headless`, and the four
`--encounter-*-headless` scenarios are pure simulation/replay (scripted
intents, printed evidence, trace fingerprints — no GPU, no window), and
the audit's own motivating sentence names "a consumer that only runs the
NPC driver". Their modules needed the interactive/renderer halves gated
anyway (the audit's "move only the presentation adapter" instruction),
so keeping the headless twins costs nothing and keeps `--benchmark-
perf-sweep` (which drives the combat spine) headless too.

**D-3 — the crowd spine is split, not gated (byte-identical data).**
`corner_population`'s placement table was authored as
`[ProxyInstance; 24]` — simulation-side world content stored in the
renderer's instance type. It is now `[CrowdAppearance; 24]` (plain data:
pos/turn/scale/tint/pose_index/alpha, values verbatim) with a
field-for-field `proxy()` conversion behind the feature. This keeps
`corner_routes` (the routes), `corner_behavior` (the behavior spine),
and `npc_memory_lane` (the journaled replay/recovery pipeline) in the
headless composition — the crowd's walk routes, schedules, and
placement data are the NPC driver's own content. The conversion is
byte-identical by construction (the default configuration's packed-bytes
FNV pins and population tests are unchanged).

**D-4 — the renderer-measuring diagnostics are presentation.**
`--benchmark-render` (per-frame derived-render CPU costs),
`--benchmark-encounter` (drives the real shell), and
`--benchmark-ripple-visibility` (reads the rain layer's renderer-facing
state through `corner_weather`) measure renderer-side work and stay
behind the feature with the routes they drive. The pure-CPU simulation
benchmarks (`--benchmark-persistence`, `-instrumentation`,
`-entity-scale`, `-locomotion`, `-behavior`, `-sustained-load`, the
full matrix, the capacity envelope, `--benchmark-perf-sweep`) remain
headless.

## The headless CLI contract

**D-5 — parse-time refusal with one typed message.** In a headless
build every presentation mode keyword is still RECOGNIZED (`--render`
is never "an unrecognized argument falling through to the stdin
prompt") but refused during the single up-front parse pass:

```
error: the --render mode requires the `presentation` feature (this
engine-slice build is headless: simulation, persistence, replay, and
selftest modes remain available; rebuild with the presentation feature
for the window/renderer modes)
```

`--demo-persist <dir>` WITHOUT `--headless` parses its full option set
(the campaign options are feature-independent — see D-6) and refuses at
dispatch, after the resolved-settings print, directing to
`--demo-persist <dir> --headless`. The default configuration's CLI
surface is byte-identical (cli_corpus and the bin unit tests are
unchanged).

**D-6 — the preference mirror.** `DemoOptions`'s `present`/`validation`
fields — and the demo option structs' equivalents — carry
`engine_slice::presentation_options::{PresentModePreference,
ValidationPreference}`: an always-compiled EXACT mirror of the
renderer's enums (same variants, same parse acceptance map, same
`as_str` resolution, same `Debug` formatting). The one conversion to
the renderer's own enums happens at `RenderConfig` construction behind
the feature. This keeps `--demo-persist … --headless --present mailbox`
parsing identically in every configuration (the headless path ignores
the preference exactly as it always did) and keeps the
resolved-settings prints byte-identical. `tests/headless_surface.rs`
pins the mirror against the renderer's enums (parse parity, `as_str`,
`Debug`, `to_renderer`) whenever both are present, so the families
cannot drift.

**D-7 — "soak" means the integrated soak's headless replay.** The
constraint list's "soak" headless mode is the scenario-driven
accelerated replay (`--demo-persist <dir> --headless --scenario
stage6-v1 … [--evidence-dir …]`) — the deterministic evidence path —
which runs green in the headless build. The Stage-1 `--soak <secs>` SDL
loop soak is a window mode and is refused with the feature message
(D-5).

## Measurements (recorded; no thresholds, per the audit)

Recorded in the lane report `reports/review-x6-<sha>.md`: cold build
time and artifact size of the headless composition vs the default
build, the `cargo tree -e no-dev` graphs, and the byte-identical
fingerprint/selftest outputs across the two configurations.
