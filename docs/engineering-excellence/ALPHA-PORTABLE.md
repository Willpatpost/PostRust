# ALPHA-PORTABLE — the self-contained portable directory (M4M5 §1e, LAW)

**Status:** the M5 chain's packaging record (lane m5d, base `a027061`,
2026-12-01; the sample-project generator and the recipe's step 3
completed by lane m5e at `77a2761` — see "The sample-project
generator" below, including the measured location binding). §1e is
LAW (the repo-root AGENTS.md priority 10): the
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
  sample-project/         the sample project — GENERATED IN PLACE at this
                          path by the recipe's step 3 (store.db, journal.t1,
                          journal.t1.lock, assets/<hash>); location-bound,
                          see the generator section below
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
3. **Generate `sample-project/` IN PLACE at the alpha directory's
   own path** (the project is location-bound — see the generator
   section below; the command refuses a target inside the repo
   checkout by construction):

   ```text
   POSTRUST_SAMPLE_PROJECT=<the alpha directory>/sample-project \
     cargo test --release -p engine-slice --lib -- \
     --ignored --nocapture generate_the_sample_project
   ```

   The generator (landed, in-crate — see the section below) drives
   the product flow itself and is its own witness: the scene must
   record exactly the pinned admitted-mesh identity `0f1fdfa6…`,
   and the directory must be the exact generated shape. The
   reproducibility bar is the battery's two-run byte-identity
   witness (the m5b bar composed through the sample: the scene
   revision's content + identity + tick and the asset file are
   byte-identical across runs; the whole-file store bytes carry
   per-instance snapshot order — the m2c finding — and the
   journal's bound header carries the location-derived root ID, so
   only the honest surfaces are compared). Re-assembly: remove the
   old `sample-project/` first (`Project::create` refuses an
   existing directory — the fail-closed re-assembly discipline).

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
  and its admitted-mesh identity; the generator's own two-run
  comparison (the m5b byte-identity bar composed through the
  sample — the scene revision's content + identity + tick and the
  asset file) landed with it, and its scene-content identity is a
  frozen pin. The m5e measurement adds the binding consequence:
  a generated project is LOCATION-BOUND (see the generator
  section) — generate it in place, never elsewhere-then-copy.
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
3. **The sample legs** (the first-run guide's walkthrough, in
    order): open `sample-project`; select and move the crate (drag +
    numeric); Save; Play / Pause / Step one tick / Stop (the
    authored room returns); Save, Quit, reopen (identity +
    transform); Ctrl+Z after the reopen (the undo history survived
    the restart). **The location-binding caveat (the m5e measured
    finding — see the generator section):** this step requires the
    alpha directory to sit at the SAME absolute path the sample
    project was generated at; an alpha relocated after assembly
    refuses here with the typed `journal-root/location-mismatch`.
    If the walkthrough machine's path differs, either regenerate
    in place (needs cargo — not the clean machine) or start at
    step 4 (the import leg creates its own project on the machine
    — the exit demonstration's own legs, unaffected); the shipped-
    project question is the owner's flag recorded in the generator
    section.
4. **The import leg**: New project → Import (`I`) → `crate-mesh.glb`
   → placed; move, save, reopen.
5. **The refusal legs**: delete `sample-project\assets\<hash>` →
   reopen → the typed missing-asset error, the crate-mesh fallback,
   edits still save, restore heals; corrupt `crate-mesh.glb` →
   import → the typed refusal, the form stays live, the working
   asset untouched.
6. **Headless deterministic checks green** (the relay's standing
   gates on the tree the alpha was built from): the replay fixture,
   the sample-alpha battery, and the generator's own battery —
   `cargo test -p engine-slice --test replay_fixture --test
   sample_alpha` and `cargo test -p engine-slice --lib
   app::sample`.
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

## The sample-project generator (landed — the m5d stop-and-record resolved)

The m5d lane could not author the sample project because the
import/place flow's seams are crate-internal
(`register_asset`/`attach_asset`/`asset_references`/`read_asset`
are `pub(in crate::app)`; the hub's import-form state machine,
envelope mint, and composition are private to `app/hub.rs`). The
m5e lane took **Route A** (ratified in its brief): the generator as
a TEST-TIER module inside the crate —
`crates/engine-slice/src/app/sample.rs` behind one
`#[cfg(all(test, feature = "presentation"))] mod sample;`
declaration in `app.rs` — adding NO public API (Route B,
publishing the seam, stays the owner's call, never taken; the m5a
`pub mod gltf` declaration precedent). The owner invokes it as an
`#[ignore]`d test reading `POSTRUST_SAMPLE_PROJECT` (the lavapipe
invocation precedent — the recipe's step 3 above); nothing beyond
cargo, and nothing compiles into the release exe.

The generator drives the hub's own DURABLE decision sequence
through the identical landed functions, never a hand-assembled
store: read the file (typed), `gltf::import` FIRST (fail-early —
the store never receives bytes whose source cannot parse), the
admitted-mesh envelope (re-derived through the public `Encoder`
per its documented wire form — the identity pin makes any drift
loud), `register_asset`, `attach_asset`, the Save gesture at the
born translation, and the graceful close. The screen-tier
decisions around them (the never-fight gates, the form routing,
the composition's staleness and production) write no durable bytes
and are the m5c battery's own witnesses. Two assembly-only gates
ride beside the flow, both fail-closed: the IDENTITY gate (the
mesh must be the committed sample, so the scene records exactly
`0f1fdfa6…`) and the repo-target guard (never a target inside the
checkout — the mesh is COMMITTED, the project is GENERATED AT
ASSEMBLY). Its battery (in the engine-slice lib, gated with the
importer) witnesses the two-run byte-identity, the reopen
round-trip, the missing-asset refusal through the generated
project, and the location binding below.

### The location binding (measured — the shipped-project question, the owner's ruling 2026-12-02)

A project directory is BOUND to the absolute path it was created
at: `Project::create` publishes the campaign's write-once
journal-root binding naming the journal's location, and the
ordinary recovery refuses a foreign or relocated root (the typed
`journal-root/location-mismatch`). Measured through the landed CLI
(`--app new` → `cp -r` → `--app open` at the copy: refused) and
witnessed in the battery over the generated project. Consequences:

- **The generated project opens ONLY at the path it was generated
  at** — hence the recipe's "generate IN PLACE at the alpha
  directory's own path". An alpha assembled in place (the alpha
  directory at its final resting path, generation run inside it)
  works as designed.
- **A pre-generated project shipped inside a MOVED directory does
  NOT open** — a portable alpha unzipped at a different path than
  the assembly machine's refuses at the sample-project step. The
  M5 exit demonstration itself is unaffected (its legs create a
  project on the clean machine); the exposure is the first-run
  guide's "open the sample project" step. THE OWNER'S RULING
  (2026-12-02, OWNER-RATIFIED — the owner reviewed the
  overnight-chain audit and ruled "I agree with both"; the verbatim
  record lives in the campaign logs,
  `OWNER-DIRECTIVE-2026-12-02-audit-rulings.md`): (a) SHIP NO
  PRE-GENERATED PROJECT — in force for the alpha (the m5d interim
  already is this; zero action; FIRST-RUN.txt's
  import-from-scratch path carries the first run); (b) THE
  FIRST-RUN BOOTSTRAP — ruled a POST-ALPHA product feature (the
  editor authors the sample project at the installed path on
  first run), queued on the roadmap's later-work table
  (EDITOR-ROADMAP.md), dispatching when the alpha's distribute
  gate is behind us; (c) REBIND — REFUSED until project exchange
  between machines becomes a real product requirement (it belongs
  with the already-owner-gated project-exchange row); the
  write-once binding's trusted-admission guarantees are not traded
  for alpha convenience, and the legitimate copy case stays the
  backup tool's isolated-provenance join. The m5d interim stays in
  force until the bootstrap dispatches: an alpha that will be
  moved assembles WITHOUT `sample-project/` (the guide's import
  section walks the from-scratch path).
- `sample/FIRST-RUN.txt`'s original "Copy the folder to back it
  up; the editor works on any copy you open" was FALSE at the
  ordinary open for bound campaigns (measured at m5e; every
  campaign created through the product flow is bound). The m5e
  seat's riding fix (PR #138) DID edit the file: the false
  sentence is gone, replaced by the measured truth — the "Where
  data lives" section's location-binding statement (a copy of the
  folder made anywhere else refuses to open, with a typed error
  naming the mismatch). Backup copies verify through the pp_b1
  backup tool's isolated-provenance join, which recovers and
  never rebinds.

The in-tree boundary the m5d stop-and-record named remains as
recorded: a NEW `tests/` binary still cannot reach the
`pub(in crate::app)` seam, so the project-level legs landed in the
in-crate module's battery
(`cargo test -p engine-slice --lib app::sample`), not in
`tests/sample_alpha.rs` — which keeps the mesh-side legs and
points here.
