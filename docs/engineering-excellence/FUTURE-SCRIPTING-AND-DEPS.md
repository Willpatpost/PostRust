# FUTURE-WORK: scripting, dependencies, physics

**Status:** owner-ratified directions from the 2026-11-29 discussion (D-EE-13 in
`DECISIONS.md`). Ladder step 1 (the Rust-native behavior seam) is implemented:
`engine_core::behavior` defines the deterministic step/replay contract and
`engine_slice::behavior_replay` is its first consumer, the gatehouse replay
fixture. Rhai, wasmi, the later rungs, the dependency-elimination items, and the
dynamics layer remain future work. Companion: `FUTURE-APP.md`.
**Amended 2026-12-07** (the owner's dependency end-state rulings): rung 2 (Rhai)
REMOVED, rung 3's mechanism is a hand-rolled interpreter, rung 4 folded into
rung 3, and the build/dev graph joins the end state (naga eliminated by the
hand-rolled WGSL shader compiler). The ruling of record:
[FUTURE-DEPS-AT-SCALE.md](FUTURE-DEPS-AT-SCALE.md).

## Scripting: support all major languages — via ONE seam, MANY hosts

The architecture answer: define **one contract** — the behavior boundary in the spine
(a trait scripted gameplay implements) — and let any number of hosts sit behind it.
Hosts are incremental and non-exclusive; nothing about adding one forbids another.

The ladder (owner-ratified: support all major languages):

1. **Rust-native, day 1** — gameplay code is Rust (the worlds already are); the editor
   and extension API are Rust. The Bevy-model audience. No language boundary, no GC,
   the whole codebase is the API. Iteration via watch-rebuild, not true hot reload.
2. **REMOVED 2026-12-07 (the owner's ruling - `rhai` is not adopted).** The
   gentle-language rung is a deferred product decision whose every form is
   zero-dep: a house dialect (GDScript-class, own spec - easier than
   implementing another's), a visual/block language in the editor, or nothing.
   No registry dependency in any world. Ruling of record:
   `FUTURE-DEPS-AT-SCALE.md` (rulings 1-3).
3. **WASM as the universal adapter** - every serious AOT language compiles to it;
   guest code is sandboxed and hot-swappable. **Mechanism (ruled 2026-12-07): a
   hand-rolled house interpreter** - pure safe Rust under the workspace
   `unsafe_code = "deny"` law, WASM MVP dialect (the validator refuses everything
   outside it), verified by the official spec test suite in CI plus differential
   fuzzing against `wasmi` as a **temporary dev-only oracle** (sanctioned for the
   arc, deleted before landing; `wasmi` is never a permanent dependency).
   `wasmtime` (the JIT) was ruled out at ratification - the advisory record's
   catastrophic escapes are JIT-class. Determinism argument unchanged: WASM float
   semantics are specified by the standard (unlike native), and the one edge -
   NaN payload propagation - is avoided by the engine's own standing
   finite-validation rules at every admission boundary - now under house
   arithmetic rather than a registry version. Honest asterisks: Rust/C/C++/Zig/
   TinyGo compile cleanly; C#/JS need the GC extensions or runtime-in-WASM
   (heavier); Python means an interpreter inside WASM (very heavy).
4. **FOLDED INTO RUNG 3 (2026-12-07)** - the hand-built deterministic scripting
   VM is no longer a long-game option; it is rung 3's chosen mechanism, sequenced
   as a Wave-2 arc (the behavior-seam integration remains the post-alpha
   scripting milestone).

The invariant across all rungs: **scripted gameplay replays bit-identically inside the
deterministic spine**, so time-travel debugging and rollback cover user scripts — the
feature no engine offers.

## Dependencies: eliminate ALL barring SDL3 (owner-ratified)

Current direct external dependencies (six, verified at the manifests):

| Crate | Where | Why | Elimination |
|---|---|---|---|
| `ash` | renderer | Vulkan FFI | **Hand-roll the loader for the used subset** — function pointers via `vkGetInstanceProcAddr`, only the touched structs/entry points. The G8 work already writes raw unsafe Vulkan with SAFETY comments; ash is a typed shell over exactly that. Weeks–months. |
| `sdl3` | shell, renderer | window/input/audio (vendored static C, exact-pinned 3.4.18) | **DEFERRED (the one owner-carved exception)** — see below |
| `rusqlite` | persist | optional SQLite provider | **Already config-level**: the local provider is pure Rust; local-only product builds carry zero of it today (D-EE-10 §4 keeps it default-on as an owner choice) |
| `sha2` | persist | journal chain hashing | **Hand-roll SHA-256** pinned by test vectors — the F-08 hand-rolled-sha256 precedent already exists in this codebase. Days. |
| `bytemuck` | renderer, animation | safe zero-copy GPU layouts | **Hand-rolled Pod-style cast traits** with SAFETY comments — the A06 decision already identified bytemuck as THE dep that breaks core's zero-dep anchor. Days. |
| `font8x8` | renderer | procedural bitmap font | **Embed the public-domain data directly.** Trivial. |

**SDL3 (the honest record):** eliminating it means hand-writing the platform layer —
Win32 (message pump, raw input, WASAPI), X11 AND Wayland, Cocoa/CoreAudio
(Objective-C), plus the forever-treadmill (monitor enum, DPI, IME, gamepad hotplug,
controller firmware quirks). Largest commitment on the roadmap, beyond the physics
engine. The staged path when it is taken: **hand-roll Win32 first** (single-platform
first ship is a serious-engine precedent), keep vendored SDL for Linux/macOS until
each earns its own backend, retire SDL one platform at a time. Until then the vendored
static pin is not a registry dependency at runtime (pinned C snapshot, reviewed once).

**End state:** engine-core, engine-persist, engine-animation, engine-renderer,
engine-slice literally free of registry dependencies; the platform layer the one
asterisk until its hand-rolled backlands land. "PostRust has no dependencies" becomes
a true front-page sentence. **Extended 2026-12-07:** the build/dev graph joins the
end state - `naga` eliminated by the hand-rolled WGSL shader compiler (DE-6
reopened; strictly after E-5 + the DE-4 rig gate; WGSL-only with the four legacy
GLSL shaders migrated first), `rhai` and `wasmi` never enter. The SDL3 carve is
the sole remaining registry surface. Ruling of record:
`FUTURE-DEPS-AT-SCALE.md`.

## Physics: BUILD OUR OWN (owner-ratified) — deterministic by construction

Ruling: no physics dependency. The strategic reason beyond culture: **cross-platform
bit-identical physics** (fixed-order arithmetic discipline; the fixed-point option
fits the house "libm-free fixed-order" standing rule). Unity's PhysX is notoriously
nondeterministic across platforms; every rollback-multiplayer game hand-rolls physics
for exactly this reason. Own physics = wedge #4: replay-verified physics and rollback
multiplayer out of the box.

**Already in engine-core (the collision layer, zero deps):** two-level broad-phase
grids (SIM-08: flat-in-K, occupied-only, fail-closed), narrow-phase
sweeps/segments/overlap, depenetration, the combat raycast index, the fixed-step
character controller.

**What remains (the dynamics layer — the largest single engineering commitment after
the editor):** rigid-body integration; a contact + joint constraint solver; island
sleeping; CCD; eventually ragdolls. Sequence: character controller (exists) →
rigid-body core → joints → CCD. The editor ships before full dynamics. Everything
hand-rolled under engine-core's zero-dep rule — the work this codebase's audit culture
is unusually good at surviving.
