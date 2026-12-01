# ALPHA-PORTABLE — the self-contained portable directory (M4M5 §1e, LAW)

**Status:** the M5 chain's packaging record (lane m5d, base `a027061`,
2026-12-01). §1e is LAW (the repo-root AGENTS.md priority 10): the
alpha is a SELF-CONTAINED PORTABLE DIRECTORY — the exe, its runtime
pieces, and the sample project as the first-run guide. No installer
tooling, no packaging dependencies, no CI packaging surface; the
installer question is owner-gated BY the dependency pillar and
becomes a filed owner decision when external testers arrive,
post-alpha. **Distributing the alpha is a §4 hard stop** — this
document PREPARES it; the owner executes the walkthrough and decides.

## The layout (the alpha directory)

A plain directory the user copies (or unzips from a zip they were
handed — the directory IS the deliverable; the zip is a transport,
not an installer):

```text
PostRustAlpha/
  engine-slice.exe        the release editor (Linux: `engine-slice`)
  README.txt              the first-run guide (copied from sample/FIRST-RUN.txt)
  crate-mesh.glb          the walkthrough's import mesh (copied from sample/)
  sample-project/         the sample project: store.db, journal.t1, assets/<hash>
```

The copy list is EXACTLY those four entries — see "The verified
runtime pieces" for why nothing else is needed beside the exe, and
"The assembly recipe" for how each entry is produced.

## The verified runtime pieces (bar 0 — verify, never assume)

Measured on the dev pod at the base tree `a027061` (the lane's diff
touches no production source, so the exe is base-identical), pinned
toolchain, default features:

```text
CARGO_TARGET_DIR=/tmp/opencode/m5d-dev cargo build --release -p engine-slice
  → Finished `release` profile [optimized] target(s) in 1m 25s   (exit 0)
```

- **The exe:** 12,197,048 bytes (Linux release; the FUTURE-APP wedge
  3's "~15 MB binary" class).
- **SDL3 is STATICALLY linked — verified, not assumed.** The engine
  links SDL through the wrapper's `build-from-source-static` feature
  (vendored SDL 3.4.18 built by CMake, `crates/engine-shell/Cargo.toml`).
  `ldd target/release/engine-slice` prints EXACTLY:

  ```text
  linux-vdso.so.1
  libm.so.6, libgcc_s.so.1, libc.so.6, /lib64/ld-linux-x86-64.so.2
  ```

  No `libSDL3` — and `nm -D` carries ZERO `sdl`/`vulkan` dynamic
  symbols while `dlopen`/`dlsym` ARE imported (the Vulkan loader is
  opened at runtime, not linked). **The alpha ships no SDL library.**
- **The Vulkan loader is a SYSTEM component, loaded dynamically.**
  The renderer constructs through ash's `Entry::load()` and SDL's
  `SDL_Vulkan_LoadLibrary` (`engine-renderer/src/vulkan/context.rs`,
  the process-global loader opens at renderer construction). On
  Windows that is `vulkan-1.dll`, installed by the GPU driver — a
  clean Windows 10/11 machine with a Vulkan-capable driver has it;
  the alpha must not and does not carry it.
- **SQLite is bundled** (`rusqlite` `bundled` feature — the C library
  compiles into the exe; no external SQLite).
- **Shaders are embedded**: every SPIR-V is `include_bytes!` from the
  build's `OUT_DIR` (naga compiles at build time); no shader files
  ship.
- **The reference room needs no files**: the room's four boxes are
  hard-coded layout constants (`app/viewport.rs`'s `ROOM_BOXES`, the
  layout.json contract inlined) and the concrete/crate albedo is the
  procedural generator's (`proc_texture`) — the PNGs in
  `crates/engine-slice/assets/reference-room/` are the AUTHORING
  source for that content, not runtime inputs.
- **Preferences** are per-user at `%LOCALAPPDATA%\PostRust` (Windows)
  / `~/.config/postrust` (Unix) — created at runtime, never shipped.
- **The Windows CRT:** the pinned MSVC toolchain links the dynamic
  CRT (`vcruntime140.dll` and the Universal CRT), system components
  on Windows 10/11. This is the one runtime piece the pod cannot
  witness (no Windows host) — the clean-machine walkthrough's own
  first check (below) covers it; if a target machine ever lacks it,
  the fix is an owner decision (a static-CRT build flag changes the
  toolchain configuration, not this document's copy list).
- **Release-mode determinism parity** (measured on the pod, exit 0):

  ```text
  ./target/release/engine-slice --fingerprint-selftest
    engine=6504123a47cab66f
    state=937bd3b6f56f07e0
  ```

  the recorded main pins, byte-identical in the release profile.

**Conclusion (the enumeration the brief asked for): beside itself,
the release exe needs ZERO shipped files.** Its system dependencies
are the platform C runtime (present on every supported OS) and —
only when a window opens — the system Vulkan loader plus a driver.

## The build command (the exact feature set)

```text
cargo build --release -p engine-slice
```

Default features — `sqlite` + `presentation` (the full interactive
surface; `crash-test-seams` stays OFF, it is test-only and
compile-time excluded from every default build). No `--features`
flag, no workspace-wide build needed. The exe lands at
`target/release/engine-slice(.exe)`.

## The assembly recipe

1. `cargo build --release -p engine-slice` (exit 0) — copy
   `target/release/engine-slice.exe` into the alpha directory.
2. Copy `sample/crate-mesh.glb` and `sample/FIRST-RUN.txt` (as
   `README.txt`) from the repo.
3. **Generate `sample-project/`** — the hermetic, deterministic
   generator running the public product flow (`Project::create` →
   the hub's import form over `crate-mesh.glb` → place → save), two
   runs byte-compared on the save family. **PENDING the stop-and-record
   below** — the generator is the one assembly step this lane could
   not land; until it lands, the alpha is assembled without
   `sample-project/` and the first-run guide's "Open the sample
   project" step starts at "Choose New" instead (the guide's import
   section already walks that path).

No script is required or provided: the recipe is a documented copy
list (the §1e default; a tiny assembly script would be packaging
tooling — the owner's line, not a lane's convenience).

## The recorded choices

- **The sample area lives at the repo root (`sample/`)**: it is
  product content the alpha copies, not campaign evidence (the
  `docs/engineering-excellence/` census discipline) and not engine
  content (`crates/engine-slice/assets/` is the reference room's
  authoring source, a different concern). Recorded per the brief's
  "location per your survey".
- **The mesh is COMMITTED; the project is generated at assembly.**
  The GLB is the flow's INPUT (a real file the hub reads by path —
  the m5a battery's fixtures are the construction precedent, the
  reference-room PNGs the committed-binary precedent with a
  `--check` generator). The project directory is a DERIVED form: a
  committed copy would freeze the m5b scene format at commit time
  (a stale sample after any future format bump — a maintenance
  obligation with no teeth), while generate-at-assembly always mints
  the current format and costs nothing extra (assembly already
  requires cargo for the release build). Byte-reproducibility is
  witnessed at both levels: the battery pins the mesh's file hash
  and its admitted-mesh identity now; the generator's own two-run
  comparison (the m5b byte-identity bar composed through the sample)
  lands with the generator.
- **The mesh is a dimension-honest crate**: the 1×1×1 box at the
  reference room's crate local bounds, so the placed mesh occupies
  exactly the volume the built-in crate box rendered — the pick
  target (which stays the crate box) and the rendered mesh agree.
  The material is fully dielectric (metallic 0) so the mapped
  specular is exactly `[0.04; 3]` — hand-provable, like the m5a
  battery's own dielectric case — with the default roughness rung
  and a quantized timber albedo.

## The owner's clean-machine walkthrough checklist (the exit demonstration)

The M5 exit demonstration (roadmap M5 + directive §3), prepared here,
executed by the owner on a clean Windows machine from the assembled
alpha directory. **Distributing the alpha remains closed until this
passes and the owner rules.**

1. **The machine**: clean Windows 10/11, a Vulkan-capable GPU driver,
   no dev tools. Copy the alpha directory to it (a zip transport is
   fine — the directory is the deliverable).
2. **First run**: run `engine-slice.exe`. The hub opens (this also
   proves the CRT/loader baseline above — a missing component fails
   here, visibly).
3. **The sample legs** (the first-run guide's walkthrough, in order):
   open `sample-project`; select and move the crate (drag + numeric);
   Save; Play / Pause / Step one tick / Stop (the authored room
   returns); Save, Quit, reopen (identity + transform); Ctrl+Z after
   the reopen (the undo history survived the restart).
4. **The import leg**: New project → Import (`I`) → `crate-mesh.glb`
   → placed; move, save, reopen.
5. **The refusal legs**: delete `sample-project\assets\<hash>` →
   reopen → the typed missing-asset error, the crate-mesh fallback,
   edits still save, restore heals; corrupt `crate-mesh.glb` →
   import → the typed refusal, the form stays live, the working
   asset untouched.
6. **Headless deterministic checks green** (the relay's standing
   gates on the tree the alpha was built from): the replay fixture
   and the sample-alpha battery —
   `cargo test -p engine-slice --test replay_fixture --test sample_alpha`.
7. **The semaphore-replacement validation, BOTH branches — owner rig
   (GPU work is the owner's per the standing rule; the pod has no
   Vulkan loader)**: the frame-slot recovery's two replacement arms —
   the ACQUIRE semaphore replacement (`frames.image_available[slot]`,
   the untrusted-release arm) and the PRESENT semaphore replacement
   (`frames.present_semaphores[…]`, the consumed-acquire arm) — both
   retire the stale handle only after the fresh allocation succeeds
   (`replace_idle_semaphore`; the CPU-side regression
   `semaphore_replacement_retires_only_after_a_successful_allocation`
   is green in CI). The device-level validation under a real
   allocation failure is the rig item; until it is witnessed, the
   "renderer teardown handles failed replacement cleanly" row of the
   roadmap's RELEASE DECISIONS table stays the gate it is.
8. **The distribute gate (§4, verbatim)**: DISTRIBUTING the alpha is
   owner-gated. Everything above PREPARES it; nothing in this repo
   or its CI distributes anything.

## The pending generator (the m5d stop-and-record)

The sample PROJECT directory could not be authored by this lane, and
the cause is a visibility boundary, not a missing feature: the
import/place flow landed (m5c, green, battery-witnessed), but its
seams are crate-internal —

- `Project::register_asset` / `attach_asset` / `asset_references` /
  `read_asset` are `pub(in crate::app)`
  (`crates/engine-slice/src/app/scene/assets.rs` — m5b's recorded
  choice, made so m5c's hub reached the store "without app.rs
  gaining a second writer");
- the hub's import-form state machine (`Hub`, `Action::Import` →
  `ConfirmImport`), the envelope mint (`admitted_mesh_envelope`), and
  the composition (`composed_scene`) are private to
  `app/hub.rs` (m5c's file).

A NEW `tests/` binary — the only test surface this lane owns —
compiles outside the crate and cannot reach any of them, so a
hermetic generator driving "Project::create → the hub's import form
→ place → save" needs a declaration in files this brief fences
read-only. Two completion routes, both small, both the seat's
single-writer hands (the m5a `pub mod gltf` declaration precedent):

- **Route A (in-crate, no public API change — recommended):** the
  generator as a test module inside the crate. Either a new
  `app/sample.rs` behind one `mod sample;` declaration in `app.rs`
  (~4 authored lines of declaration + the module's own doc-gated
  `#[cfg(test)]` generator, driving the same `Hub` decisions the m5c
  battery drives and writing the project into `sample/`), or the
  same test appended to `app/hub.rs`'s existing battery. Adds no
  public API; the m5b/m5c batteries already drive these seams
  in-crate.
- **Route B (publish the seam):** widen the four store methods to
  `pub` and re-export `AssetRef`/`AssetKind` from `app.rs` (~6
  one-word edits), making the generator a `tests/` binary. This
  creates new public crate API — §4 fences "public API commitments
  beyond the versioned subset-scoped ratified shapes", so it is the
  owner's call, not a lane's.

Either route completes the recipe's step 3, and with it the
battery's pending project-level legs (the headless open/replay over
the sample, the missing-asset refusal through the store). The
landed legs (the mesh's import contract, the identity pin, the
failed-reimport refusals) are green now in
`crates/engine-slice/tests/sample_alpha.rs`.
