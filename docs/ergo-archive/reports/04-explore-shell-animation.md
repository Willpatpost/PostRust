# 04. Explore shell animation

- role: subagent (gen 1) | agent: explore | model: {"id":"Ergo","providerID":"odu","variant":"max"}
- session: `ses_dcabd5b23ffdRZVyabXA7LmdI0`
- parent: `ses_dcac11ec8ffen7yWc3pRBkBse6`
- created: 2026-12-02 00:38 | last activity: 2026-12-02 03:25 | idle outcome: succeeded
- messages: 32 | parts: 73
- tokens: in=1912599 out=15618 reasoning=5978
- full-fidelity raw (incl. every tool call + reasoning): `../raw/04-ses_dcabd5b23ffdRZVyabXA7LmdI0.jsonl`

## Task / prompt (first user message)

You are a subagent spawned by another session.
Thoroughly analyze crates/engine-shell and crates/engine-animation in ~\Code\GitHub\PostRust. Read actual source. For shell: app lifecycle, input intents/rebinding, audio device/mixing, platform abstraction, SDL3 usage, headless mode. For animation: skeleton/clip/pose model, sampling, skinning, byte packing, determinism. Report public APIs, tests, and notable risks/debt. Concrete file:line refs. Do not modify anything. Dense technical briefing ~1200-1800 words.

## Narrative (every text part, in order; reasoning traces live in the raw file)

### [seq 325 - 2026-12-02 01:53]

## Scope and architecture

Read-only source briefing; tests were inspected, not executed. The two crates sit at different layers. `engine-shell` owns the SDL3 host boundary and depends only on `engine-core` for `Diagnostics`, plus pinned `sdl3 = "=0.20.0"` built from vendored source (`build-from-source-static`, SDL 3.4.18) and target-scoped `sdl3-sys = "=0.7.2"` for X11-less Unix (`~\Code\GitHub\PostRust\crates\engine-shell\Cargo.toml`). `engine-animation` is the pure, Vulkan-free pose/skeleton/skinning core extracted from `engine-renderer` at E-S1; its sole dependency is `bytemuck`, carried by the byte-boundary `SkinnedVertex` (`~\Code\GitHub\PostRust\crates\engine-animation\src\lib.rs:1-18`). Both inherit workspace `unsafe_code = "deny"`; shell’s documented exception is the test-only counting allocator (`~\Code\GitHub\PostRust\crates\engine-shell\src\lib.rs:43-50`).

## engine-shell

**Public surface, platform, SDL3 coupling.** `lib.rs` re-exports the shell vocabulary: `ShellApp`/`ShellConfig`, `InputState`/`InputSnapshot`, focus/mouse/key types, both audio surfaces, and `sdl3` itself (`~\Code\GitHub\PostRust\crates\engine-shell\src\lib.rs:52-97`). Consumers therefore see SDL3 enum types such as `Keycode` and `MouseButton` directly; this is an intentional but version-coupled public surface, not an insulating key enum (`lib.rs:73-87`).

`Platform::init` selects `DriverPreference::Real` or `Dummy`. Dummy mode forces `SDL_VIDEO_DRIVER` and `SDL_AUDIO_DRIVER` through safe SDL hints, then performs a fail-closed SHELL-02 readback: if an environment variable or higher-priority hint owns the setting, initialization returns a typed error rather than silently using a real device (`~\Code\GitHub\PostRust\crates\engine-shell\src\platform.rs:57-80`). Hints are process-global, so concurrent shells must agree on one driver (`platform.rs:52-56`); tests use a rejection seam and an SDL serialization lock (`platform.rs:100-154`).

**Lifecycle and frame accounting.** `ShellConfig` carries title, dimensions, `target_fps`, and driver; zero FPS is refused typed (SHELL-07). `ShellApp::new` constructs a centered resizable window, event pump, mouse utility, self-owned `InputState`, and `Diagnostics(Level::Off)` (`~\Code\GitHub\PostRust\crates\engine-shell\src\app.rs:351-385`). `run()` is a CPU-paced loop using OS monotonic time **only for pacing**, never simulation: it sleeps until 2 ms before the deadline and spins for the remainder, resets cadence instead of catching up after an overrun, answers a pre-requested quit with zero frames, and does not pace the final frame after a quit decision (`app.rs:29-48`, `app.rs:544-605`). `QuitReason::Requested` wins when a callback also quits on a close event (`app.rs:569-576`).

`FrameStats` keeps exact lifetime count/average/max using a `u128` nanosecond sum, while percentiles use a retained interval window. Default `IntervalRetention::Bounded(4096)` evicts by half-drain with `dropped_total` accounting; `Exact` is the measurement escape hatch, and each percentile sample carries provenance (`app.rs:93`, `app.rs:211-242`). `frame_into`/`frame_into_with_events` reuse edge and text buffers (`~\Code\GitHub\PostRust\crates\engine-shell\src\input.rs:485-504`). Focus loss/regain is logged through `Diagnostics` (`app.rs:496-514`). `resident_set_kib` is Linux-only, so soak RSS evidence is vacuous on Windows/macOS (`app.rs:616-630`).

**Input intents and rebinding.** Input is event-driven and self-owned: the crate never queries SDL device state, which is what makes synthetic-event dispatch tests meaningful (`~\Code\GitHub\PostRust\crates\engine-shell\src\input.rs:8-13`). Identity is the layout-mapped `Keycode`; events without a keycode, including repeats, are dropped whole (`input.rs:353-383`). There is **no rebinding/action-map layer** in this crate: WASD axes are hardcoded and computed at poll (`input.rs:508-511`), so any rebinding belongs to consumers. Look deltas exist only during relative capture and clear on focus loss.

Later additions include carried, unclamped `pointer_position`; event-ordered `text_input` drained per poll and discarded on focus loss/minimize; and an opaque `FocusOwner(u32)` token with exclusive ownership, transfer, one pending interaction, and exactly-once `cancelled` edges (`input.rs:76-88`, `input.rs:288-322`). `window_minimized` is persistent state, while `minimized`/`restored` are per-poll edges—the E2 distinction. `quit_requested` is sticky. Known boundaries: no scancode-level input and no high-DPI pixel-size handling; SDL points are treated as pixels by design (`input.rs:115-125`).

**Audio: two coexisting surfaces.** The legacy `Audio` cue API has eight procedural cues, a pinned cue-order contract (SHELL-09), one SDL stream per cue, and all-or-nothing admission under a per-stream `CueBackpressure` budget of four largest-cue payloads; refusals increment `cues_refused` (`~\Code\GitHub\PostRust\crates\engine-shell\src\audio.rs:120-195`, `audio.rs:240-288`, `audio.rs:441-464`). Failure degrades to `AudioStatus::Silent`, and `Audio::disabled(reason)` touches no SDL (`audio.rs:200-213`, `audio.rs:340-398`). Cue synthesis is per-run deterministic only: splitmix noise is explicit, but libm `sin`/`exp` is not bit-portable and audio sits outside determinism pins (`audio.rs:470-476`, `audio.rs:554-557`).

The newer device layer is `AudioDevice` with an owned `MixerCore` running on SDL’s callback thread: 48 kHz stereo signed-16-bit, fixed voice pool sized by `TRIGGER_POOL_BOUND`, a pool×4 trigger ring, 2048-frame mix chunks, all preallocated (`audio.rs:732-735`, `audio.rs:1113-1432`). The callback performs no Rust-side allocation—measured under contention—and avoids blocking by `try_lock` draining, deferring one period on contention (`audio.rs:2331`). Relaxed counters surface as `AudioStats`; `write_rejections` explicitly does **not** mean device underruns, and `worst_callback_ns` is the callback-cost evidence (`audio.rs:888-918`). Trigger/listener pairs are published in one lock acquisition for emission-time spatialization; steal-victim search skips looping voices so the ambience bed survives pressure (`audio.rs:1261-1295`). `AudioError::{NoDevice, StreamOpen}` is the typed lazy-degradation path (`audio.rs:1476-1576`). One accepted SDL-boundary exception remains: the wrapper allocates an error string on a rejected stream write (`audio.rs:1413-1426`). The unresolved NEW-SHELL-3 question is consolidation of these two surfaces; `audio.rs` is also the crate’s largest file at 2,448 lines (`audio.rs:224-231`).

**Headless/tests.** Headless operation is `DriverPreference::Dummy` plus `Audio::disabled`; synthetic events go through `ShellApp::push_event` and the real pump. Wrapper limits matter: SDL3’s queue conversion refuses keycode-less key-down and text-input shapes, so those are covered only by direct `InputState::process` unit tests (`input.rs:650-660`, `input.rs:717-721`; `~\Code\GitHub\PostRust\crates\engine-shell\tests\input_dispatch.rs:154-170`). Integration suites serialize on a process-global SDL lock; the library battery allows one SDL-init test per process because of SDL’s macOS thread assertion (`app.rs:911-917`). Coverage includes lifecycle/version pinning and 100 create-close cycles, dispatch/allocation-census/snapshot-reuse pins (`input_dispatch.rs:467`, `input_dispatch.rs:516`), dummy-device audio smoke, window-state edges, and an ignored 60-second soak (`~\Code\GitHub\PostRust\crates\engine-shell\tests\lifecycle.rs:15-23`, `~\Code\GitHub\PostRust\crates\engine-shell\tests\soak.rs`).

## engine-animation

**Model and admission.** The compatibility model is `Joint { parent, pivot }`, `JointPose { delta_pos, delta_turns: [i16;3] }`, `Keyframe`, and `Clip`, whose keyframes are `&'static [Keyframe]`; the shipped humanoid is 11 joints (`~\Code\GitHub\PostRust\crates\engine-animation\src\lib.rs:155-330`). Turn units are 1/65536 of a rotation; signed turns avoid long-way interpolation across zero.

The owned runtime model lives in `asset.rs`: `SkeletonAsset` supports per-skeleton joint counts up to `MAX_PALETTE_JOINTS = 64`, computed or imported full inverse-bind matrices, and `import_sorted` topological remapping for parent-after-child input (`~\Code\GitHub\PostRust\crates\engine-animation\src\asset.rs:75-148`, `asset.rs:416-580`). `ClipAsset` owns `Vec<AssetKeyframe>` and admits only positive finite duration, nonempty equal-length poses, finite transforms, and strictly increasing times starting at zero and ending before duration (`asset.rs:150-313`). `SkeletalArena` provides caller-scoped ownership and handle release without `'static` borrows (`asset.rs:910-1000`).

**Sampling, composition, skinning, packing.** `sin_cos_turn` is a quadrant-reduced, fixed Horner Taylor implementation: no libm, documented absolute error ≤2e-6, optimized for bit-identity rather than libm accuracy (`lib.rs:120-152`). Composition is parent-world × local in an explicitly column-major convention (`lib.rs:479-531`). Compatibility composition panics on malformed topology; asset composition returns typed `PoseLengthMismatch` before mutating output (`asset.rs:648-815`).

`sample_pose` is total for arbitrary public `Clip` values: nonpositive/nonfinite duration or time returns rest, invalid brackets return rest or hold an endpoint, and alpha is clamped (`lib.rs:884-987`). `ClipAsset::sample_into` uses the same fixed interpolation core but a binary-search bracket and caller-owned buffers (`asset.rs:346-405`). Turn interpolation rounds to nearest, ties away from zero, then clamps to `i16` (`lib.rs:842-873`).

Skin matrices are `M_j = world_j · inv_bind_j`; computed rest binds make the rest pose bit-exact identity (`lib.rs:534-618`). `skin_vertex` and `skin_vertex_on_palette` share one slice-based core: four weighted terms, zero-weight indices skipped exactly, positions transformed by full matrices, normals by upper 3×3 then normalized (`lib.rs:620-740`; `asset.rs:850-870`). Weighted out-of-palette indices still fail by assertion, not a typed error. `pack_pose_bytes` emits 11 column-major matrices as little-endian f32 bits into `POSE_STRIDE = 704` bytes; variable asset blocks use the same field order at `joint_count × 64` bytes (`lib.rs:163-169`, `lib.rs:807-825`; `asset.rs:818-848`).

**Determinism evidence and debt.** The cross-platform pin hashes 64 sampled walk-clip pose blocks with FNV-1a to `2_694_074_108_253_436_588`; the asset path must reproduce the same digest (`lib.rs:989-1017`, `lib.rs:2408-2429`; `asset.rs:1665`). Inline tests cover cardinal trig, gait/zero-crossing behavior, sampler totality, rest-identity bit-exactness, palette bounds, `_into` bit-equivalence, retained binds, and zero post-warm-up allocation (`lib.rs:1577-2672`; `asset.rs:1003-2106`). `bind_construction_count` and `skin_matrix_evaluation_count` are the audit seams (`lib.rs:96-103`). Principal debt: the shipped GPU path remains fixed at 11 joints while admitted assets allow 64, and GPU repacking/capacity/generation policy stays renderer-side (`asset.rs:75-86`; `lib.rs:7-13`).

### [seq 337 - 2026-12-02 03:02]

# Final briefing: `engine-shell` and `engine-animation`

Read-only investigation; source and tests were inspected, not executed.

## 1. Architectural position

`engine-shell` is the SDL3 host boundary. It depends on `engine-core` only for `Diagnostics`, plus pinned `sdl3 = "=0.20.0"` with `build-from-source-static`—vendored SDL 3.4.18, statically linked—and target-scoped `sdl3-sys = "=0.7.2"` with `sdl-unix-console-build` for X11-less Unix (`~\Code\GitHub\PostRust\crates\engine-shell\Cargo.toml`).

`engine-animation` is the pure, Vulkan-free skeletal pose/skinning core extracted from `engine-renderer` at E-S1. Its only dependency is `bytemuck`, required by the byte-boundary `SkinnedVertex`; the renderer retains GPU repacking, capacity refusal, and generation gating behind its compatibility re-export (`~\Code\GitHub\PostRust\crates\engine-animation\src\lib.rs:1-18`).

Both crates inherit workspace `unsafe_code = "deny"`. Shell’s documented exception is its test-only allocation-counting harness (`~\Code\GitHub\PostRust\crates\engine-shell\src\lib.rs:43-50`).

## 2. `engine-shell`

### Public API and SDL3 coupling

The public surface re-exports `ShellApp`, `ShellConfig`, `LoopControl`, `QuitReason`, `InputState`, `InputSnapshot`, focus/mouse/key types, both audio surfaces, and `sdl3` itself (`~\Code\GitHub\PostRust\crates\engine-shell\src\lib.rs:52-97`).

This means SDL3 types such as `Keycode` and `MouseButton` are part of the public API. That avoids duplicate enums but couples downstream source compatibility to the pinned SDL3 wrapper version (`lib.rs:73-87`).

### Platform abstraction and headless mode

`Platform::init` accepts `DriverPreference::Real` or `Dummy`. Dummy mode forces `SDL_VIDEO_DRIVER` and `SDL_AUDIO_DRIVER` using safe SDL hint calls, then performs the fail-closed SHELL-02 readback. If an environment variable or higher-priority hint owns the setting, initialization returns a typed failure rather than silently opening a real device (`~\Code\GitHub\PostRust\crates\engine-shell\src\platform.rs:57-80`).

Hints are process-global: concurrent shells must use the same driver choice (`platform.rs:52-56`). Test-only support includes a hint-rejection seam and an SDL serialization lock (`platform.rs:100-154`).

Headless operation is therefore `DriverPreference::Dummy` plus `Audio::disabled(reason)`. Tests still exercise the real event pump by injecting synthetic events through `ShellApp::push_event`.

### Application lifecycle and pacing

`ShellConfig` carries title, dimensions, target FPS, and driver. FPS must be in `1..=1000`; zero is refused typed under SHELL-07. `ShellApp::new` creates a centered resizable window, event pump, mouse utility, self-owned `InputState`, and `Diagnostics(Level::Off)` (`~\Code\GitHub\PostRust\crates\engine-shell\src\app.rs:351-385`).

`run()` is a CPU-paced loop:

- OS monotonic time is used **only for pacing**, never simulation.
- `pace_until` sleeps until 2 ms before the deadline, then spins (`app.rs:29-48`).
- After an overrun, cadence resets; there is no catch-up burst.
- A pre-requested quit returns `Requested` with zero frames (`app.rs:558-562`).
- The final frame is not paced after the quit decision (`app.rs:579-587`).
- `Requested` wins if the callback also quits while handling a close (`app.rs:569-576`).

`FrameStats` maintains exact lifetime count, average, and maximum using a `u128` nanosecond sum. Percentiles use nearest-rank over a retained interval window. Default `IntervalRetention::Bounded(4096)` evicts half the window when full, counts `dropped_total`, and gives amortized O(1) insertion; `Exact` is the measurement escape hatch (`app.rs:93`, `app.rs:211-242`). `frame_into` and `frame_into_with_events` reuse four edge buffers and the text buffer (`~\Code\GitHub\PostRust\crates\engine-shell\src\input.rs:485-504`).

Focus loss/regain is logged through `engine-core` diagnostics (`app.rs:496-514`). `resident_set_kib` is Linux-only, returning `None` elsewhere, so soak RSS evidence is not meaningful on Windows/macOS (`app.rs:616-630`).

### Input model and rebinding

Input is event-driven and self-owned: shell never queries SDL device state, which makes synthetic-event dispatch tests valid (`~\Code\GitHub\PostRust\crates\engine-shell\src\input.rs:8-13`).

Key identity is the layout-mapped `Keycode`; keycode-less events, including repeats, are dropped whole (`input.rs:353-383`). There is **no key-rebinding or action-map layer in this crate**. WASD axes are hardcoded and computed at poll (`input.rs:508-511`); any rebinding must live in consumers. Look deltas are produced only while relative mouse capture is active and clear on focus loss.

Additional input contracts:

- `pointer_position` is carried across polls, never clamped, and survives focus loss.
- `text_input` accumulates in event order, drains per poll, and is discarded on focus loss or minimize.
- `FocusOwner` is an opaque `u32` token with exclusive/transferable ownership, one pending interaction, and `set_focus_owner`, `begin_interaction`, and `end_interaction` (`input.rs:76-88`, `input.rs:288-322`).
- `cancelled` is an exactly-once edge triggered by Escape press, focus loss, minimize, or ownership transfer/release.
- `window_minimized` is persistent state; `minimized` and `restored` are per-poll notification edges—the E2 distinction.
- `quit_requested` is sticky.

Known limits: there is no scancode-level input and no high-DPI pixel-size handling. SDL points are treated as pixels; `PixelSizeChanged` is deliberately unhandled pending a later high-DPI decision (`input.rs:115-125`).

### Audio: legacy cue surface and callback mixer

There are two public audio surfaces.

The legacy `Audio` cue API provides eight procedural cues with a pinned cue-order contract (SHELL-09). Each cue has its own SDL stream. CA-22 admission uses a `CueBackpressure` budget of four largest-cue payloads per stream, all-or-nothing, with refusals counted in `cues_refused` (`~\Code\GitHub\PostRust\crates\engine-shell\src\audio.rs:120-195`, `audio.rs:240-288`, `audio.rs:441-464`). Failures degrade to `AudioStatus::Silent`; `Audio::disabled(reason)` performs no SDL work (`audio.rs:200-213`, `audio.rs:340-398`).

Cue synthesis is deterministic only within a run: noise uses the explicit splitmix `deterministic_noise`, but libm `sin`/`exp` is not bit-portable. Audio is outside the engine’s cross-platform determinism pins (`audio.rs:470-476`, `audio.rs:554-557`).

The newer `AudioDevice` uses SDL’s `AudioCallback` model at 48 kHz, stereo, signed 16-bit (`audio.rs:732-735`). An owned `MixerCore` runs on SDL’s audio thread with:

- fixed voice capacity `TRIGGER_POOL_BOUND`;
- a trigger ring of pool×4;
- 2048-frame mix chunks;
- preallocated storage and no Rust-side callback allocation, measured under contention (`audio.rs:1113-1432`, `audio.rs:2331`).

The callback avoids blocking: `try_lock` failure defers draining for one period. Relaxed atomics feed `AudioStats`, including callback count, write rejections, worst callback nanoseconds, active/stolen voices, and dropped triggers. `write_rejections` explicitly does **not** mean device underruns (`audio.rs:888-918`).

Trigger/listener pairs are queued under one lock for emission-time spatialization. Admission bounds lock-held work to the accepted prefix, and voice stealing skips looping voices so the ambience bed survives pressure (`audio.rs:1261-1295`). `AudioError::{NoDevice, StreamOpen}` provides typed lazy degradation (`audio.rs:1476-1576`).

One SDL-boundary exception remains: the wrapper allocates an error string when a stream write is rejected (`audio.rs:1413-1426`). The main architectural debt is the unresolved NEW-SHELL-3 consolidation of the two audio surfaces; `audio.rs` is also the largest shell source file at 2,448 lines (`audio.rs:224-231`).

### Test coverage and limits

Coverage includes lifecycle and SDL version pinning, 100 create/close cycles, synthetic dispatch, allocation census, snapshot reuse, dummy-driver audio smoke, and minimized/restored edge contracts (`~\Code\GitHub\PostRust\crates\engine-shell\tests\lifecycle.rs:15-23`, `~\Code\GitHub\PostRust\crates\engine-shell\tests\input_dispatch.rs:467-516`, `~\Code\GitHub\PostRust\crates\engine-shell\tests\window_state.rs`). The soak test is ignored by default and runs for 60 seconds (`~\Code\GitHub\PostRust\crates\engine-shell\tests\soak.rs`).

SDL3 wrapper conversion refuses keycode-less key-down and text-input queue shapes, so those cases are tested only through direct `InputState::process` calls (`input.rs:650-660`, `input.rs:717-721`). Integration binaries serialize SDL access, and the library battery permits one SDL-init test per process because of SDL’s macOS thread assertion (`app.rs:911-917`).

## 3. `engine-animation`

### Skeleton, clip, and pose model

The compatibility model consists of:

- `Joint { parent, pivot }`;
- `JointPose { delta_pos, delta_turns: [i16; 3] }`;
- `Keyframe { time, pose }`;
- `Clip { duration, keyframes: &'static [Keyframe] }`  
  (`~\Code\GitHub\PostRust\crates\engine-animation\src\lib.rs:171-330`).

The shipped humanoid has 11 joints (`lib.rs:155-251`). Turn units are 1/65536 of a rotation. Signed turns are essential: interpolation crosses zero the short way rather than sweeping half a turn through an unsigned wrap.

The owned runtime model is in `asset.rs`:

- `SkeletonAsset` supports 1–64 joints, retained computed inverse binds, imported full inverse-bind matrices for rotated/DCC bind poses, and topological `import_sorted` remapping (`~\Code\GitHub\PostRust\crates\engine-animation\src\asset.rs:75-148`, `asset.rs:416-580`).
- `ClipAsset` owns `Vec<AssetKeyframe>` and admits only positive finite duration, nonempty equal-length poses, finite transforms, strictly increasing times, first time exactly zero, and last time before duration (`asset.rs:150-313`).
- `SkeletalArena` owns skeletons and clips without `'static` borrows and supports handle-based release (`asset.rs:910-1000`).

### Sampling and composition

`sin_cos_turn` uses quadrant reduction and fixed Horner-form Taylor polynomials. It is libm-free, with documented absolute error ≤2e-6; the contract is cross-platform bit-identity, not libm-grade accuracy (`lib.rs:120-152`).

Composition uses parent-world × local in an explicitly column-major convention (`lib.rs:479-531`). Compatibility `compose_joint_matrices` panics on malformed topology. Asset-side composition instead returns typed `PoseLengthMismatch` before mutating the caller’s buffer (`asset.rs:648-815`).

`sample_pose` is total for arbitrary public `Clip` values:

- nonpositive/nonfinite duration or nonfinite sample time returns rest;
- empty clips return rest;
- malformed brackets return rest or hold an endpoint;
- alpha is clamped to `[0,1]` (`lib.rs:884-987`).

`ClipAsset::sample_into` uses a binary-search bracket and the same fixed interpolation core, while retaining caller buffer capacity (`asset.rs:346-405`). Position channels use component-wise lerp; turn channels use signed f32 lerp, round to nearest with ties away from zero, and clamp to `i16` (`lib.rs:842-873`).

### Skinning and byte packing

Skin matrices are `M_j = world_j · inv_bind_j`. Computed rest binds are translation-only inverse rest transforms and make the rest pose bit-exact identity (`lib.rs:534-618`). Imported full matrices support bind poses that differ from evaluation rest.

`skin_vertex` and `skin_vertex_on_palette` share one slice-based core: up to four weighted influences, exact skipping of zero-weight entries, full-matrix position transforms, upper-3×3 normal transforms, then normalization (`lib.rs:620-740`; `asset.rs:850-870`). Weighted out-of-palette indices still fail by assertion rather than typed refusal.

`pack_pose_bytes` emits 11 column-major matrices as little-endian f32 bits into `POSE_STRIDE = 704` bytes (`lib.rs:163-169`, `lib.rs:807-825`). Variable-size asset blocks use identical field order at `joint_count × 64` bytes, with caller-buffer `_into` forms (`asset.rs:818-848`).

### Determinism evidence and remaining debt

The cross-platform pin samples the walk clip 64 times and FNV-1a hashes the packed pose blocks to `2_694_074_108_253_436_588`; the admitted-asset path must reproduce the same digest (`lib.rs:989-1017`, `lib.rs:2408-2429`; `asset.rs:1665`). Inline tests cover cardinal trigonometry, gait/zero crossings, sampler totality, rest-identity bit-exactness, palette bounds, `_into` bit-equivalence, bind retention, and zero post-warm-up allocation (`lib.rs:1577-2672`; `asset.rs:1003-2106`). `bind_construction_count` and `skin_matrix_evaluation_count` expose the audit seams (`lib.rs:96-103`).

The principal boundary/debt is that admitted assets permit 64 joints while the shipped GPU path remains fixed at 11 joints; GPU repacking, capacity policy, and generation gating remain renderer-side (`asset.rs:75-86`; `lib.rs:7-13`).

### [seq 347 - 2026-12-02 03:14]

# Final briefing: `engine-shell` + `engine-animation`

Read-only source investigation; no files were modified and tests were inspected rather than executed.

## Architecture and dependencies

`engine-shell` is the SDL3 host boundary. It depends on `engine-core` for `Diagnostics`, pinned `sdl3 = "=0.20.0"` with `build-from-source-static`—vendored SDL 3.4.18—and target-scoped `sdl3-sys = "=0.7.2"` with `sdl-unix-console-build` for X11-less Unix (`~\Code\GitHub\PostRust\crates\engine-shell\Cargo.toml`).

`engine-animation` is the pure, Vulkan-free skeletal core extracted from `engine-renderer` at E-S1. Its only dependency is `bytemuck`, required by `SkinnedVertex`; GPU repacking, capacity refusal, and generation gating remain renderer-side (`~\Code\GitHub\PostRust\crates\engine-animation\src\lib.rs:1-18`).

Both inherit workspace `unsafe_code = "deny"`. Shell’s documented exception is its test-only allocation-counting harness (`~\Code\GitHub\PostRust\crates\engine-shell\src\lib.rs:43-50`).

## `engine-shell`

### Public surface and SDL3 coupling

The crate re-exports `ShellApp`, `ShellConfig`, `LoopControl`, `QuitReason`, `InputState`, `InputSnapshot`, focus/mouse/key types, both audio surfaces, and `sdl3` itself (`~\Code\GitHub\PostRust\crates\engine-shell\src\lib.rs:52-97`). SDL3 enums such as `Keycode` and `MouseButton` therefore cross the public boundary, coupling downstream source compatibility to the pinned wrapper (`lib.rs:73-87`).

### Platform and headless operation

`Platform::init` accepts `DriverPreference::Real` or `Dummy`. Dummy mode sets `SDL_VIDEO_DRIVER` and `SDL_AUDIO_DRIVER` through safe SDL hints, then performs the fail-closed SHELL-02 readback: a rejected hint returns a typed initialization error instead of silently opening a real device (`~\Code\GitHub\PostRust\crates\engine-shell\src\platform.rs:57-80`).

These hints are process-global, so concurrent shells must agree on one driver (`platform.rs:52-56`). Test-only support includes a rejection seam and SDL serialization lock (`platform.rs:100-154`).

Headless operation is `DriverPreference::Dummy` plus `Audio::disabled(reason)`. Tests still exercise the real event pump by injecting synthetic events through `ShellApp::push_event`.

### Lifecycle, pacing, and frame statistics

`ShellConfig` carries title, dimensions, target FPS, and driver. FPS must be `1..=1000`; zero is refused typed under SHELL-07. `ShellApp::new` creates a centered resizable window, event pump, mouse utility, self-owned `InputState`, and `Diagnostics(Level::Off)` (`~\Code\GitHub\PostRust\crates\engine-shell\src\app.rs:351-385`).

`run()` establishes these invariants:

- OS monotonic time is used **only for pacing**, never simulation.
- `pace_until` sleeps until 2 ms before the deadline and spins for the remainder (`app.rs:29-48`).
- Overruns reset cadence; there is no catch-up burst.
- A pre-requested quit returns `Requested` with zero frames (`app.rs:558-562`).
- The final frame is not paced after a quit decision (`app.rs:579-587`).
- `Requested` wins if the callback also quits while handling close (`app.rs:569-576`).

`FrameStats` keeps exact lifetime count, average, and maximum using a `u128` nanosecond sum. Percentiles use nearest-rank over a retained interval window. Default `IntervalRetention::Bounded(4096)` evicts by half-drain, counts `dropped_total`, and provides amortized O(1) insertion; `Exact` is the measurement escape hatch (`app.rs:93`, `app.rs:211-242`).

`frame_into` and `frame_into_with_events` reuse four edge buffers and the text buffer (`~\Code\GitHub\PostRust\crates\engine-shell\src\input.rs:485-504`). Focus loss/regain is logged through `Diagnostics` (`app.rs:496-514`). `resident_set_kib` is Linux-only, so soak RSS evidence is vacuous on Windows/macOS (`app.rs:616-630`).

### Input intents and rebinding

Input is event-driven and self-owned: shell never queries SDL device state, making synthetic dispatch tests meaningful (`~\Code\GitHub\PostRust\crates\engine-shell\src\input.rs:8-13`).

Key identity is the layout-mapped `Keycode`; keycode-less events, including repeats, are dropped whole (`input.rs:353-383`). There is **no rebinding/action-map layer** in this crate. WASD axes are hardcoded and computed at poll (`input.rs:508-511`); consumers own any rebinding. Look deltas exist only during relative capture and clear on focus loss.

Other contracts:

- `pointer_position` is carried across polls, never clamped, and survives focus loss.
- `text_input` accumulates in event order, drains per poll, and is discarded on focus loss or minimize.
- `FocusOwner` is an opaque `u32` token with exclusive/transferable ownership and one pending interaction (`input.rs:76-88`, `input.rs:288-322`).
- `cancelled` fires exactly once for Escape press, focus loss, minimize, or ownership transfer/release.
- `window_minimized` is persistent state; `minimized` and `restored` are per-poll edges—the E2 distinction.
- `quit_requested` is sticky.

Known limits are no scancode-level input and no high-DPI pixel-size handling; SDL points are treated as pixels and `PixelSizeChanged` is deliberately unhandled (`input.rs:115-125`).

### Audio: two public surfaces

The legacy `Audio` cue API has eight procedural cues, a pinned cue-order contract (SHELL-09), one SDL stream per cue, and all-or-nothing CA-22 admission under a `CueBackpressure` budget of four largest-cue payloads per stream. Refusals increment `cues_refused` (`~\Code\GitHub\PostRust\crates\engine-shell\src\audio.rs:120-195`, `audio.rs:240-288`, `audio.rs:441-464`). Failures degrade to `AudioStatus::Silent`; `Audio::disabled(reason)` performs no SDL work (`audio.rs:200-213`, `audio.rs:340-398`).

Cue synthesis is deterministic only within a run: splitmix noise is explicit, but libm `sin`/`exp` is not bit-portable, and audio is outside the determinism pins (`audio.rs:470-476`, `audio.rs:554-557`).

The newer `AudioDevice` uses SDL’s callback model at 48 kHz, stereo, signed 16-bit (`audio.rs:732-735`). Its owned `MixerCore` runs on SDL’s audio thread with a fixed `TRIGGER_POOL_BOUND` voice pool, pool×4 trigger ring, 2048-frame chunks, and preallocated storage (`audio.rs:1113-1432`). The callback performs no Rust-side allocation, measured under contention (`audio.rs:2331`), and avoids blocking by `try_lock` draining, deferring one period on contention.

Relaxed counters feed `AudioStats`; `write_rejections` explicitly does **not** mean device underruns (`audio.rs:888-918`). Trigger/listener pairs are published under one lock for emission-time spatialization, and voice stealing skips looping voices so the ambience bed survives pressure (`audio.rs:1261-1295`). `AudioError::{NoDevice, StreamOpen}` provides typed lazy degradation (`audio.rs:1476-1576`).

The accepted SDL-boundary exception is an error-string allocation when a stream write is rejected (`audio.rs:1413-1426`). Principal debt is the unresolved NEW-SHELL-3 consolidation of the two audio surfaces; `audio.rs` is 2,448 lines (`audio.rs:224-231`).

### Shell verification evidence

Inspected tests cover SDL version pinning and 100 create/close cycles (`~\Code\GitHub\PostRust\crates\engine-shell\tests\lifecycle.rs:15-23`), dispatch/allocation census/snapshot reuse (`~\Code\GitHub\PostRust\crates\engine-shell\tests\input_dispatch.rs:467-516`), dummy-driver audio smoke (`~\Code\GitHub\PostRust\crates\engine-shell\tests\audio.rs`), minimized-state edges (`~\Code\GitHub\PostRust\crates\engine-shell\tests\window_state.rs`), and an ignored 60-second soak (`~\Code\GitHub\PostRust\crates\engine-shell\tests\soak.rs`).

SDL3 wrapper conversion refuses keycode-less key-down and text-input queue shapes, so those are covered only by direct `InputState::process` unit tests (`input.rs:650-660`, `input.rs:717-721`). Integration binaries serialize SDL access; the library battery permits one SDL-init test per process because of SDL’s macOS thread assertion (`app.rs:911-917`).

## `engine-animation`

### Skeleton, clip, and pose model

The compatibility model is `Joint { parent, pivot }`, `JointPose { delta_pos, delta_turns: [i16;3] }`, `Keyframe`, and `Clip { duration, keyframes: &'static [Keyframe] }` (`~\Code\GitHub\PostRust\crates\engine-animation\src\lib.rs:171-330`). The shipped humanoid has 11 joints (`lib.rs:155-251`). Turn units are 1/65536 of a rotation; signed turns ensure interpolation crosses zero the short way.

The owned runtime model is in `asset.rs`:

- `SkeletonAsset` supports 1–64 joints, retained computed inverse binds, imported full inverse-bind matrices for rotated/DCC bind poses, and topological `import_sorted` remapping (`~\Code\GitHub\PostRust\crates\engine-animation\src\asset.rs:75-148`, `asset.rs:416-580`).
- `ClipAsset` owns `Vec<AssetKeyframe>` and admits only positive finite duration, nonempty equal-length poses, finite transforms, strictly increasing times, first time zero, and last time before duration (`asset.rs:150-313`).
- `SkeletalArena` owns assets without `'static` borrows and supports handle-based release (`asset.rs:910-1000`).

### Sampling, composition, skinning, packing

`sin_cos_turn` uses quadrant reduction and fixed Horner-form Taylor polynomials. It is libm-free, documented at ≤2e-6 absolute error, prioritizing bit-identity over libm accuracy (`lib.rs:120-152`).

Composition uses parent-world × local in an explicitly column-major convention (`lib.rs:479-531`). Compatibility composition panics on malformed topology; asset composition returns typed `PoseLengthMismatch` before mutating output (`asset.rs:648-815`).

`sample_pose` is total for arbitrary public `Clip` values: invalid duration/time returns rest, empty clips return rest, malformed brackets return rest or hold an endpoint, and alpha is clamped (`lib.rs:884-987`). `ClipAsset::sample_into` uses a binary-search bracket and the same fixed interpolation core while retaining caller capacity (`asset.rs:346-405`). Turn interpolation rounds to nearest, ties away from zero, and clamps to `i16` (`lib.rs:842-873`).

Skin matrices are `M_j = world_j · inv_bind_j`; computed rest binds make rest pose bit-exact identity (`lib.rs:534-618`). `skin_vertex` and `skin_vertex_on_palette` share one core: four weighted influences, exact zero-weight skipping, full-matrix position transforms, upper-3×3 normal transforms, then normalization (`lib.rs:620-740`; `asset.rs:850-870`). Weighted out-of-palette indices still fail by assertion, not typed refusal.

`pack_pose_bytes` emits 11 column-major matrices as little-endian f32 bits into `POSE_STRIDE = 704` bytes (`lib.rs:163-169`, `lib.rs:807-825`). Variable asset blocks use identical ordering at `joint_count × 64` bytes (`asset.rs:818-848`).

### Animation verification evidence and risks

The cross-platform pin samples the walk clip 64 times and FNV-1a hashes packed pose blocks to `2_694_074_108_253_436_588` (`lib.rs:989-1017`, `lib.rs:2408-2429`). The asset path reproduces that digest (`asset.rs:1665`). Inline tests cover trig known answers, gait/zero crossings, sampler totality, rest-identity bit-exactness, palette bounds, `_into` bit-equivalence, bind retention, and zero post-warm-up allocation (`lib.rs:1577-2672`; `asset.rs:1003-2106`). `bind_construction_count` and `skin_matrix_evaluation_count` are the audit seams (`lib.rs:96-103`).

The main boundary/debt is that admitted assets permit 64 joints while the shipped GPU path remains fixed at 11 joints; GPU repacking, capacity policy, and generation gating remain renderer-side (`asset.rs:75-86`; `lib.rs:7-13`).

## Tool activity (compact; full payloads in the raw file)

- [seq 6] tool call=chatcmpl-tool-aaa1866005a47e3d: {"type":"tool","id":"chatcmpl-tool-aaa1866005a47e3d","name":"shell","executed":false,"state":{"status":"comple
- [seq 6] tool call=chatcmpl-tool-80c7c3ee2bb18370: {"type":"tool","id":"chatcmpl-tool-80c7c3ee2bb18370","name":"shell","executed":false,"state":{"status":"comple
- [seq 20] tool call=chatcmpl-tool-8917a2132dc25307: {"type":"tool","id":"chatcmpl-tool-8917a2132dc25307","name":"glob","executed":false,"state":{"status":"complet
- [seq 20] tool call=chatcmpl-tool-b3ff550df5c663cd: {"type":"tool","id":"chatcmpl-tool-b3ff550df5c663cd","name":"glob","executed":false,"state":{"status":"complet
- [seq 34] tool call=chatcmpl-tool-aae1f013d4010a07: {"type":"tool","id":"chatcmpl-tool-aae1f013d4010a07","name":"read","executed":false,"state":{"status":"complet
- [seq 34] tool call=chatcmpl-tool-ac35dbdf761a679f: {"type":"tool","id":"chatcmpl-tool-ac35dbdf761a679f","name":"read","executed":false,"state":{"status":"complet
- [seq 48] tool call=chatcmpl-tool-b78041dfebc1238d: {"type":"tool","id":"chatcmpl-tool-b78041dfebc1238d","name":"read","executed":false,"state":{"status":"complet
- [seq 58] tool call=chatcmpl-tool-bcf8922c6cd41475: {"type":"tool","id":"chatcmpl-tool-bcf8922c6cd41475","name":"read","executed":false,"state":{"status":"complet
- [seq 68] tool call=chatcmpl-tool-b104747ee6e2f127: {"type":"tool","id":"chatcmpl-tool-b104747ee6e2f127","name":"read","executed":false,"state":{"status":"complet
- [seq 78] tool call=chatcmpl-tool-8324ffd2b44bd45c: {"type":"tool","id":"chatcmpl-tool-8324ffd2b44bd45c","name":"read","executed":false,"state":{"status":"complet
- [seq 88] tool call=chatcmpl-tool-87142e18192eb4ce: {"type":"tool","id":"chatcmpl-tool-87142e18192eb4ce","name":"read","executed":false,"state":{"status":"complet
- [seq 98] tool call=chatcmpl-tool-b27979f6f9ad59ab: {"type":"tool","id":"chatcmpl-tool-b27979f6f9ad59ab","name":"read","executed":false,"state":{"status":"complet
- [seq 108] tool call=chatcmpl-tool-a59d833c10ff3326: {"type":"tool","id":"chatcmpl-tool-a59d833c10ff3326","name":"read","executed":false,"state":{"status":"complet
- [seq 118] tool call=chatcmpl-tool-a00d7afbd9d9a7a0: {"type":"tool","id":"chatcmpl-tool-a00d7afbd9d9a7a0","name":"read","executed":false,"state":{"status":"complet
- [seq 128] tool call=chatcmpl-tool-b10c897e17bf7d5e: {"type":"tool","id":"chatcmpl-tool-b10c897e17bf7d5e","name":"read","executed":false,"state":{"status":"complet
- [seq 128] tool call=chatcmpl-tool-86cf28364fb575a8: {"type":"tool","id":"chatcmpl-tool-86cf28364fb575a8","name":"read","executed":false,"state":{"status":"complet
- [seq 142] tool call=chatcmpl-tool-9f26108a3f62d38d: {"type":"tool","id":"chatcmpl-tool-9f26108a3f62d38d","name":"read","executed":false,"state":{"status":"complet
- [seq 142] tool call=chatcmpl-tool-b7a4fe1654525565: {"type":"tool","id":"chatcmpl-tool-b7a4fe1654525565","name":"read","executed":false,"state":{"status":"complet
- [seq 156] tool call=chatcmpl-tool-855d691e381cf12c: {"type":"tool","id":"chatcmpl-tool-855d691e381cf12c","name":"read","executed":false,"state":{"status":"complet
- [seq 156] tool call=chatcmpl-tool-9f7d656dbc95c2a3: {"type":"tool","id":"chatcmpl-tool-9f7d656dbc95c2a3","name":"read","executed":false,"state":{"status":"complet
- [seq 170] tool call=chatcmpl-tool-a37da98369a53502: {"type":"tool","id":"chatcmpl-tool-a37da98369a53502","name":"read","executed":false,"state":{"status":"complet
- [seq 170] tool call=chatcmpl-tool-ac7966ff98baee65: {"type":"tool","id":"chatcmpl-tool-ac7966ff98baee65","name":"read","executed":false,"state":{"status":"complet
- [seq 185] tool call=chatcmpl-tool-97c1fb21f96e72b6: {"type":"tool","id":"chatcmpl-tool-97c1fb21f96e72b6","name":"read","executed":false,"state":{"status":"complet
- [seq 195] tool call=chatcmpl-tool-9926a821cce32158: {"type":"tool","id":"chatcmpl-tool-9926a821cce32158","name":"shell","executed":false,"state":{"status":"comple
- [seq 195] tool call=chatcmpl-tool-9c46d594871bd5b3: {"type":"tool","id":"chatcmpl-tool-9c46d594871bd5b3","name":"grep","executed":false,"state":{"status":"complet
- [seq 209] tool call=chatcmpl-tool-b7927964aa1e0ba3: {"type":"tool","id":"chatcmpl-tool-b7927964aa1e0ba3","name":"read","executed":false,"state":{"status":"complet
- [seq 209] tool call=chatcmpl-tool-a61f197e03c7fea6: {"type":"tool","id":"chatcmpl-tool-a61f197e03c7fea6","name":"read","executed":false,"state":{"status":"complet
- [seq 223] tool call=chatcmpl-tool-a0b2d7a3d6d4b207: {"type":"tool","id":"chatcmpl-tool-a0b2d7a3d6d4b207","name":"read","executed":false,"state":{"status":"complet
- [seq 233] tool call=chatcmpl-tool-ba89e8440fa8618a: {"type":"tool","id":"chatcmpl-tool-ba89e8440fa8618a","name":"read","executed":false,"state":{"status":"complet
- [seq 243] tool call=chatcmpl-tool-b38124005500eb96: {"type":"tool","id":"chatcmpl-tool-b38124005500eb96","name":"grep","executed":false,"state":{"status":"complet
- [seq 243] tool call=chatcmpl-tool-a4e2cc82ff1f8122: {"type":"tool","id":"chatcmpl-tool-a4e2cc82ff1f8122","name":"grep","executed":false,"state":{"status":"complet
- [seq 259] tool call=chatcmpl-tool-8f0eb4c297c502ed: {"type":"tool","id":"chatcmpl-tool-8f0eb4c297c502ed","name":"grep","executed":false,"state":{"status":"complet
- [seq 259] tool call=chatcmpl-tool-a479aba587ded28b: {"type":"tool","id":"chatcmpl-tool-a479aba587ded28b","name":"grep","executed":false,"state":{"status":"complet
- [seq 259] tool call=chatcmpl-tool-97cdd6cebd979bfa: {"type":"tool","id":"chatcmpl-tool-97cdd6cebd979bfa","name":"grep","executed":false,"state":{"status":"complet
- [seq 259] tool call=chatcmpl-tool-83dca300b9c47589: {"type":"tool","id":"chatcmpl-tool-83dca300b9c47589","name":"grep","executed":false,"state":{"status":"complet
- [seq 281] tool call=chatcmpl-tool-a6fb928ad67c90e0: {"type":"tool","id":"chatcmpl-tool-a6fb928ad67c90e0","name":"read","executed":false,"state":{"status":"complet
- [seq 281] tool call=chatcmpl-tool-a3447bfca6fe2ecd: {"type":"tool","id":"chatcmpl-tool-a3447bfca6fe2ecd","name":"read","executed":false,"state":{"status":"complet
- [seq 281] tool call=chatcmpl-tool-b48947590e218525: {"type":"tool","id":"chatcmpl-tool-b48947590e218525","name":"read","executed":false,"state":{"status":"complet
- [seq 281] tool call=chatcmpl-tool-9f8c126d953867c5: {"type":"tool","id":"chatcmpl-tool-9f8c126d953867c5","name":"read","executed":false,"state":{"status":"complet
- [seq 303] tool call=chatcmpl-tool-b6d2adf7ee4c1b65: {"type":"tool","id":"chatcmpl-tool-b6d2adf7ee4c1b65","name":"read","executed":false,"state":{"status":"complet
- [seq 303] tool call=chatcmpl-tool-9ed8e07665fdaaef: {"type":"tool","id":"chatcmpl-tool-9ed8e07665fdaaef","name":"read","executed":false,"state":{"status":"complet
- [seq 303] tool call=chatcmpl-tool-b389ee0836011072: {"type":"tool","id":"chatcmpl-tool-b389ee0836011072","name":"read","executed":false,"state":{"status":"complet
- [seq 303] tool call=chatcmpl-tool-acc88a74dd7e5afd: {"type":"tool","id":"chatcmpl-tool-acc88a74dd7e5afd","name":"read","executed":false,"state":{"status":"complet
