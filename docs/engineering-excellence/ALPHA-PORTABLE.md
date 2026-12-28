# ALPHA-PORTABLE — the self-contained portable directory (M4M5 §1e, LAW)

**Status:** the M5 chain's packaging record (lane m5d, base `a027061`,
2026-12-01; the sample-project generator and the recipe's former
project step completed by lane m5e at `77a2761` — see "The
sample-project generator" below, including the measured location
binding; the 2026-12-02 walkthrough rulings landed by lane wf1:
`vcruntime140.dll` joins the copy list as the fourth entry, and the
SHIPPED recipe carries no sample-project — the owner's ruling (a)
made the m5d interim THE rule, the generator stays as the
in-place-assembly tooling record). The 2026-12-02 platform-parity
engagement adds the Linux platform sections (lane pp1l, docs-only,
measured at `5c9d9d9` — the copy list, the runtime pieces, the
first-Linux-tester caveat, the walkthrough checklist; see "The
Linux platform section" below; the Windows alpha's definition stays
pinned at `5c9d9d9` and untouched per the engagement's §2
amendment). The 2026-12-03 P2-macOS ruling (RATIFIED —
[P2 macOS runtime](DECISIONS.md#p2-macos-runtime), option a1: bundle +
self-configure) adds the macOS platform section and the Linux SDL
build-requirements statement (lane pp1m, docs-only; the macOS
behavior itself is lane pp2c's implementation, live on this
branch — see "The macOS platform section" and "The Linux
build-requirements statement" below). §1e is
LAW (the repo-root AGENTS.md priority 10): the
alpha is a SELF-CONTAINED PORTABLE DIRECTORY — the exe, its runtime
pieces, and the first-run guide. No installer
tooling, no packaging dependencies, no CI packaging surface; the
installer question is owner-gated BY the dependency pillar and
becomes a filed owner decision when external testers arrive,
post-alpha. **Distributing the alpha is a §4 hard stop** — this
document PREPARES it; the owner executes the walkthrough and decides.

> **Current-status reconciliation — 2026-12-28 (main `5e58d811`, PR #359).** The packaging conditions and owner-distribution gate remain separate, but the implementation references below are historical: E-5 removed ash/libloading at #266/`57fc375`, E-4 replaced rusqlite with the pinned vendored SQLite amalgamation and hand-rolled FFI, and E-6 replaced naga with `engine-wgslc` at #291/`40c77918`. Current census is **4/4/0/12/18**. References to ash `Entry::load`, rusqlite's bundled feature, or naga compilation describe the pinned measurement trees, not current main. R4-1a's Rust-native behavior seam has also since landed. See [FUTURE-SCRIPTING-AND-DEPS](FUTURE-SCRIPTING-AND-DEPS.md#the-e-6-completion-record-2026-12-18--the-arc-closed-at-40c77918) for completion records.

## The layout (the alpha directory)

A plain directory the user copies (or unzips from a zip they were
handed — the directory IS the deliverable; the zip is a transport,
not an installer):

```text
PostRustAlpha/
  engine-slice.exe        the release editor (Linux: `engine-slice`)
  README.txt              the first-run guide (copied from sample/FIRST-RUN.txt)
  crate-mesh.glb          the walkthrough's import mesh (copied from sample/)
  vcruntime140.dll        the MSVC C-runtime piece (~90 KB, Windows only —
                          the one dynamic-CRT component that is not in-box;
                          see "The Windows CRT" below)
```

The copy list is EXACTLY those four entries — see "The verified
runtime pieces" for why nothing else is needed beside the exe (the
CRT entry included: it is the one deliberate shipped runtime piece,
the 2026-12-02 ruling), and
"The assembly recipe" for how each entry is produced. On Linux the
copy list is THREE entries — the same list minus the CRT piece
(glibc carries the C runtime; see "The Linux platform section"
below).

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
- **SQLite is bundled** (in the measured artifact above: `rusqlite`'s
  `bundled` feature — the C library compiles into the exe; no external
  SQLite). **Current tree, depelim E-4 (2026-12-07):** the provider is
  the pinned public-domain SQLite 3.54.1 amalgamation, compiled by
  `engine-persist`'s std-only build script — still no external SQLite
  and no registry dependency; the byte measurement above predates the
  provider swap.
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
- **The Windows CRT — RESOLVED: shipped beside the exe (the owner's
  2026-12-02 walkthrough ruling).** The pinned MSVC toolchain links
  the dynamic CRT. Its two halves are different: the Universal CRT
  api sets are IN-BOX on Windows 10/11, but `vcruntime140.dll`
  (~90 KB) is not — the walkthrough's import-table scan on the rig
  reduced the alpha's clean-machine question to exactly this one
  piece. The ruling: SHIP IT BESIDE THE EXE (the standard
  portable-app practice) — the copy list's fourth entry, the
  recipe's step 3. The Windows loader searches the application
  directory BEFORE `System32` (the documented standard search
  order), so the alpha becomes self-contained on any Windows 10/11
  + GPU-driver machine: no runtime install ever needed, no
  toolchain change, no static-CRT flag. SOURCE: the build machine's
  `System32` (the toolchain-installed copy, same or newer than
  link-time). Verification boundary, stated honestly: the
  loader-preference proof rests on the DOCUMENTED Windows search
  order — no System32-absent machine was tested (this pod has no
  Windows host; the rig's re-assembled four-entry alpha is the
  closing verification, named in the walkthrough checklist).
  LICENSING NOTE: `vcruntime140.dll` is a Microsoft redistributable
  file — redistribution is permitted under the Visual C++
  Redistributable terms; recorded here beside the MIT/Apache-
  licensed tree (`LICENSE-MIT` / `LICENSE-APACHE`), the one
  non-tree-origin file the directory ships.
- **Release-mode determinism parity** (measured on the pod, exit 0):

  ```text
  ./target/release/engine-slice --fingerprint-selftest
    engine=6504123a47cab66f
    state=937bd3b6f56f07e0
  ```

  the recorded main pins, byte-identical in the release profile.

**Conclusion (the enumeration the brief asked for): beside itself,
the release exe needs exactly ONE shipped file —
`vcruntime140.dll`, Windows only (the 2026-12-02 ruling above).**
Every other dependency is in-box or built in: the platform C
runtime on Linux, the Universal CRT api sets on Windows 10/11,
SQLite bundled, SDL statically linked, the shaders embedded; and —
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
3. Copy `vcruntime140.dll` from the build machine's `System32` into
   the alpha directory (Windows assemblies only — the
   toolchain-installed copy, same or newer than link-time; the
   loader-search-order reasoning and the licensing note live in
   "The Windows CRT" above).

NO sample-project step: the SHIPPED alpha carries no pre-generated
project — the owner's 2026-12-02 location-binding ruling (a) made
the m5d interim THE rule (FIRST-RUN.txt's import-from-scratch path
carries the first run; the first-run bootstrap that would author
the project at the installed path is QUEUED post-alpha on the
roadmap's later-work table). The in-crate generator (the section
below) stays as the IN-PLACE-ASSEMBLY TOOLING record: an alpha that
will rest at one fixed path MAY generate the project at that path
with the command the generator section records — opt-in tooling
for the fixed-path form, never the shipped default (its project is
location-bound; see the generator section).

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
2. **First run**: run `engine-slice.exe` (double-click — no
   arguments). The project hub opens — TRUE since the 2026-12-02
   front-door ruling (zero arguments opens the hub; the walkthrough's
   finding #1, the bare launch that used to fall into the workbench
   stdin prompt, is fixed and pod-witnessed at the parse level; the
   hub-WINDOW launch itself is this walkthrough's own closing
   re-verification on the rebuilt alpha). The shipped
   `vcruntime140.dll` beside the exe and the driver's Vulkan loader
   prove themselves here — a missing component fails at launch,
   visibly.
3. **The first project — the import-from-scratch path** (the
   shipped alpha carries NO sample-project: the owner's 2026-12-02
   ruling (a); FIRST-RUN.txt's import section walks the same path):
   New project → Import (`I`) → `crate-mesh.glb` → placed; then the
   authoring loop — select and move the crate (drag + numeric);
   Save; Play / Pause / Step one tick / Stop (the authored room
   returns); Save, Quit, reopen (identity + transform); Ctrl+Z
   after the reopen (the undo history survived the restart).
   **The opt-in fixed-path form** (the generator section below): an
   alpha assembled IN PLACE at one resting path MAY carry a
   generated `sample-project/` — that project is LOCATION-BOUND
   (the m5e measured finding): it opens only at the absolute path
   it was generated at, and a relocated alpha refuses at the typed
   `journal-root/location-mismatch`. The shipped default carries
   none, so the from-scratch path above is the walkthrough's route.
4. **The refusal legs**: delete the mesh file inside the project's
   `assets\` → reopen → the typed missing-asset error, the
   crate-mesh fallback, edits still save, restore heals; corrupt
   `crate-mesh.glb` → import → the typed refusal, the form stays
   live, the working asset untouched.
5. **Headless deterministic checks green** (the relay's standing
   gates on the tree the alpha was built from): the replay fixture,
   the sample-alpha battery, and the generator's own battery —
   `cargo test -p engine-slice --test replay_fixture --test
   sample_alpha` and `cargo test -p engine-slice --lib
   app::sample`.
6. **The semaphore-replacement validation, BOTH branches — owner rig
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
7. **The distribute gate (§4, verbatim)**: DISTRIBUTING the alpha is
   owner-gated. Everything above PREPARES it; nothing in this repo
   or its CI distributes anything.

## The Linux platform section (the platform-parity engagement, lane pp1l)

The 2026-12-02 platform-parity engagement (OWNER-DIRECTIVE-2026-12-02
§3) brings Linux to the same bounded point as Windows: a
self-contained portable directory, measured runtime pieces, a
platform-shaped first-run guide, headless determinism green, and —
after the walkthrough — a per-platform distribute ruling. This
section is that Linux half, landed by lane pp1l (docs-only) at tree
`5c9d9d9` — the SAME tree the Windows alpha is pinned to (the
engagement's §2 amendment): same content, same pins, the platform
difference set recorded below. The Windows sections above are
untouched and stay authoritative for the pinned alpha.

### The Linux copy list (three entries — no CRT piece)

```text
PostRustAlpha/
  engine-slice            the release editor (no .exe suffix)
  README.txt              the first-run guide (copied from sample/FIRST-RUN.txt)
  crate-mesh.glb          the walkthrough's import mesh (copied from sample/)
```

THREE entries, not four: Linux ships NO vcruntime-class piece. The
dynamic-CRT question that produced the Windows fourth entry does
not exist here — the C runtime is in glibc, present on every Linux
the exe can run on (the `ldd` enumeration below shows the libc
family as the ONLY dynamic dependencies). The assembly recipe's
steps 1–2 apply verbatim (the Linux exe lands at
`target/release/engine-slice`); step 3 is already marked
Windows-assemblies-only.

### The measured Linux runtime pieces (measured at `5c9d9d9`)

Measured on the dev pod (x86_64 Linux 6.8.0-90-generic, the pinned
toolchain `rustc 1.99.1`) at tree
`5c9d9d9b79888f781086312e381df0a2813d94ce`, default features, a
FRESH overlay target dir (never the main checkout's `target/`):

```text
CARGO_TARGET_DIR=/tmp/opencode/pp1l-build cargo build --release -p engine-slice
  → Finished `release` profile [optimized] target(s) in 1m 36s   (exit 0)
```

- **The exe: 12,189,216 bytes**
  (`stat -c %s /tmp/opencode/pp1l-build/release/engine-slice`;
  `wc -c` agrees; sha256
  `81b9ab7be583e44df7c7b5bfc1dfbcf000e416a84b966bf8bb25b9b416b9a5fd`).
  Provenance: the engagement directive's §6.3 cites 12,197,048 B —
  the m5d-era `a027061` tree's number; the wf1 front-door landing
  changed `main.rs` and with it the exe, so THIS tree's fresh
  measurement governs (the pp0l lane measures independently at the
  same tree; the seat reconciles at integration). CLASS NOTE (the
  build-requirements statement below): this measurement is the
  POD-CLASS build — offscreen/dummy video backends only; a
  desktop-class build produces different bytes, so the recorded
  sha is the evidence record, not the shippable exe.
- **`ldd` prints EXACTLY the libc family** (exit 0):

  ```text
  linux-vdso.so.1
  libm.so.6 => /lib/x86_64-linux-gnu/libm.so.6
  libgcc_s.so.1 => /lib/x86_64-linux-gnu/libgcc_s.so.1
  libc.so.6 => /lib/x86_64-linux-gnu/libc.so.6
  /lib64/ld-linux-x86-64.so.2
  ```

  No `libSDL3`, no SQLite library, no Vulkan loader — SDL3 is
  STATICALLY linked (the wrapper's `build-from-source-static`
  feature, the same as Windows; `nm -D` carries ZERO `sdl`/`vulkan`
  dynamic symbols while `dlopen`/`dlsym` ARE imported — the Vulkan
  loader opens at runtime, never at link). **The alpha ships no
  library beside the exe.**
- **The Vulkan loader is the SYSTEM `libvulkan.so.1`, loaded
  dynamically** — the same `Entry::load()` +
  `SDL_Vulkan_LoadLibrary` construction as Windows
  (`engine-renderer/src/vulkan/context.rs`). On Linux it is the
  component a GPU driver / Mesa install provides: a clean machine
  with a Vulkan-capable driver has it (the walkthrough checklist's
  step 2 below is the check and the honest resolution path); the
  alpha must not and does not carry it.
- **SQLite bundled, shaders embedded, the reference room
  file-free, preferences at `~/.config/postrust`** — the same
  facts as the Windows enumeration above; all four are in-exe or
  per-user at runtime.
- **Release-mode determinism parity at this tree** (exit 0):

  ```text
  /tmp/opencode/pp1l-build/release/engine-slice --fingerprint-selftest
    engine=6504123a47cab66f
    state=937bd3b6f56f07e0
  ```

  the recorded platform-uniform pins, byte-exact — beside CI run
  `46709773010` (the post-#140 main run at exactly `5c9d9d9`:
  20/20 green on both platforms, every pin green).

**Conclusion: beside itself, the Linux release exe needs ZERO
shipped files.** Every dependency is in-box (glibc) or built in
(SDL static, SQLite bundled, shaders embedded); and — only when a
window opens — the system Vulkan loader plus a driver.

### The Linux build-requirements statement (the SDL backend set — pp0l §3.4–3.5)

SDL is VENDORED-STATIC and compiles the video backends the BUILD
machine's development headers allow — the one build-requirements
fact a Linux alpha assembler must know (the owner's 2026-12-03
requirement on the pp1l docs: the SDL backend-set finding must be
carried IN the docs; this is that carrying).

- **The linkage (the Windows enumeration's fact, unchanged):** the
  engine links SDL through the wrapper's `build-from-source-static`
  feature — vendored SDL 3.4.18 (crate `sdl3-src` 3.4.18) built by
  CMake at `cargo build` time, linked statically into the exe; no
  system SDL anywhere (`crates/engine-shell/Cargo.toml` and
  `crates/engine-renderer/Cargo.toml`, both `sdl3 = "=0.20.0"`).
- **The console-build enabler (verified on this branch):** both
  crates carry `sdl-unix-console-build` on `sdl3-sys = "=0.7.2"`
  under `[target.'cfg(unix)'.dependencies]`
  (`grep sdl-unix-console-build crates/engine-renderer/Cargo.toml`
  → the crate's line 57, exit 0; engine-shell carries its copy
  beside its wrapper entry — the isolated release battery builds
  engine-renderer alone, so the enabler must live there too;
  inert on Windows). SDL's own semantics, read in the vendored
  source (`cmake/macros.cmake`, the pp0l §3.5 research): WITHOUT
  the feature, a Unix build that finds NEITHER X11 NOR Wayland
  development libraries is a configure FATAL_ERROR; WITH it, the
  check is skipped and whatever backends ARE found still compile
  in — console mode permits the headless build, it does not
  disable x11.
- **A desktop-capable Linux alpha therefore requires the X11 (or
  Wayland) development libraries present at BUILD time** — the
  dev-header set the pod's SDL CMake cache named NOTFOUND (X11
  headers; Xcursor/Xext/Xfixes/Xinput2/Xrandr/Xrender; pkg-config;
  wayland-scanner). This is a BUILD-ENVIRONMENT difference, never
  a Cargo.toml change, and the same tree keeps building headless
  on CI runners without the headers — the console-build feature
  guarantees exactly that (the cross-platform build-matrix
  question the pp0l §3.5 assessment recorded as an owner
  decision, never a lane's convenience).
- **A pod-class build is offscreen/dummy-only and refuses real X11
  typed — good behavior, and this doc keeps saying so:** measured
  at `5c9d9d9` (pp0l §3.4, with the Xvfb display PROVEN live at
  that moment, so the refusal is attributable precisely to the
  static SDL's backend set — not the display, not the engine),
  every entry point refuses immediately, fail-closed, with the
  corrective hint:

  ```text
  $ DISPLAY=:99 SDL_VIDEODRIVER=x11 engine-slice --window --frames 120
  error: x11 not available
  (no graphical session available? use `--window --dummy` for the headless smoke)
  EXIT 1 — immediate, typed
  ```

  With `SDL_VIDEODRIVER` unset on the same live display:
  `error: No available video device`, EXIT 1; with
  `SDL_VIDEODRIVER=offscreen`: the window leg runs green (the
  offscreen driver ignores DISPLAY entirely). No silent fallback,
  no crash — the fail-closed posture the walkthrough checklist's
  refusal legs rely on.
- **The measured-class distinction (doc-truth):** the recorded exe
  measurement above — 12,189,216 bytes, sha256 `81b9ab7b…` — is
  the POD-CLASS (offscreen/dummy-only) build: the pod has no
  X11/Wayland dev headers, so its vendored SDL compiled
  `SDL_VIDEO_DRIVER_DUMMY` + `SDL_VIDEO_DRIVER_OFFSCREEN` only
  (the build's `SDL_build_config.h`; the exe's `strings` carries
  `dummy`/`offscreen` and NO x11/wayland/kmsdrm driver
  descriptor). A DESKTOP-CLASS build — the build a shippable
  Linux alpha needs, assembled where the dev headers exist —
  compiles the real video backends in and PRODUCES DIFFERENT
  BYTES. The docs must not imply the recorded bytes are the
  shippable ones: they are the pod-class evidence record;
  RE-MEASURE the size and sha at Linux alpha assembly. The
  walkthrough checklist below presumes the desktop-class build (a
  pod-class exe cannot open a real window, by construction). The
  copy-list conclusion is UNCHANGED in both classes: SDL's x11
  backend builds `SDL_X11_SHARED` — it dlopens `libX11.so.6` at
  RUNTIME, and a machine with a desktop (every tester machine)
  already has the runtime libraries, so nothing links into the
  exe and the three-entry copy list ships no fourth library.

### The honest clean-machine caveat (the first-Linux-tester model)

The pod verified what a pod can: the build, the runtime pieces
above, and the headless determinism legs (the fingerprint pins;
CI run `46709773010` green at this exact tree on both platforms).
The VISIBLE-WINDOW walkthrough is NOT pod-witnessed and is not
claimed: per the owner's §4 division of labor, walkthrough-class
GUI device evidence is owner-side rig/tester work — the pod's
Xvfb + lavapipe `SDL_VIDEODRIVER=x11` research (lane pp0l, the
P0-linux leg) is feasibility research only, never walkthrough
evidence. The Linux walkthrough checklist below is therefore the
FIRST LINUX TESTER's execution sheet, exactly as the Windows
checklist above was the owner's; the Linux distribute ruling waits
on it (the engagement's P4 stage).

### The Linux walkthrough checklist (the exit demonstration, Linux)

The Windows checklist's shape — the full §1.1 checklist with the
M2 interactive legs folded in — shaped for Linux realities (the
window manager replaces the Windows shell; the loader package
replaces the in-box loader question; teardown = clean quit).
Prepared here; executed by the first Linux tester on a clean
machine from the assembled three-entry directory.

1. **The machine**: a clean mainstream x86_64 Linux distribution,
   a Vulkan-capable graphics driver, no dev tools. Copy the alpha
   directory to it (a zip transport is fine — the directory is the
   deliverable; if the transport loses the executable permission,
   `chmod +x engine-slice` once).
2. **The loader check, before first run** (the one honest
   dependency): `ldconfig -p | grep libvulkan.so.1` — present on
   any machine whose driver/Mesa provides Vulkan. If it prints
   nothing: install the distribution's Vulkan driver package
   (`mesa-vulkan-drivers` on Debian/Ubuntu; the equivalent name
   elsewhere) or the GPU vendor's driver, then re-check. No other
   install of any kind.
3. **First run**: from a terminal in the alpha directory,
   `./engine-slice` (zero arguments — the same 2026-12-02
   front-door ruling as Windows: the project hub opens). A missing
   loader fails at launch, visibly (the typed refusal).
4. **The first project — the import-from-scratch path**: exactly
   the Windows checklist's step 3 (New → Import (`I`) →
   `crate-mesh.glb` → placed; the authoring loop — select and move
   the crate, drag + numeric; Save; Play / Pause / Step one tick /
   Stop; Save, Quit, reopen: identity + transform; Ctrl+Z after
   the reopen). No sample-project ships (the same ruling (a)).
5. **The M2 interactive legs, window-manager shaped**: focus loss
   mid-drag (alt-tab or clicking another window while dragging —
   the drag must cancel cleanly); drag beyond the viewport edge;
   resize, minimize/restore per the window manager's model. Each
   leaves the edit state sane.
6. **The refusal legs**: exactly the Windows checklist's step 4
   (delete the mesh inside the project's `assets/` → reopen → the
   typed missing-asset error, the crate-mesh fallback, edits still
   save, restore heals; corrupt `crate-mesh.glb` → import → the
   typed refusal, the form stays live).
7. **Teardown = clean quit** (no console subsystem on Linux — the
   engine's own terminal output shows; quit with Q or window
   close; the journal makes even a crash quit safe).
8. **Headless deterministic checks green**: CI run `46709773010`
   at the exact `5c9d9d9` tree (20/20, both platforms, every pin
   green) — satisfied; the pp0l record carries the pod-side
   belt-and-braces legs.
9. **The distribute gate**: DISTRIBUTING remains owner-gated (§4,
   the same hard stop as Windows); this checklist PREPARES the
   Linux ruling; nothing in this repo or its CI distributes
   anything.

## The macOS platform section (the platform-parity engagement, lane pp1m — the ratified a1 bundle)

The 2026-12-03 P2-macOS ruling closes the one platform without an
in-box Vulkan loader: **the macOS alpha carries its own Vulkan
stack beside the executable and configures itself at renderer
start** — option (a1), bundle + self-configure, RATIFIED in
[P2 macOS runtime](DECISIONS.md#p2-macos-runtime) (the owner directive of
2026-12-03 ruled all six §10 points as drafted). The behavior is
LIVE on this branch (lane pp2c's implementation:
`crates/engine-renderer/src/vulkan/loader_stack.rs`, the context
seam now one call); this section is the docs half (lane pp1m,
docs-only) and resolves `sample/FIRST-RUN.txt`'s macOS PENDING
stub. The macOS facts below are the CONSOLIDATED P0-mac record's
(owner-MacBook, machine-witnessed at the exact `5c9d9d9` tree —
Apple M1, macOS 26); the pod cannot execute macOS code and claims
nothing platform-real — the logic layer is witnessed on Linux CI
(below), and the platform-real arms are the owner-MacBook
verification legs.

### The macOS copy list (six entries — the bundled Vulkan stack)

```text
PostRustAlpha/
  engine-slice            the release editor (no suffix)
  README.txt              the first-run guide (copied from sample/FIRST-RUN.txt)
  crate-mesh.glb          the walkthrough's import mesh (copied from sample/)
  libvulkan.1.dylib       the Vulkan loader (Vulkan-Loader project, Apache-2.0)
  libMoltenVK.dylib       the MoltenVK ICD runtime (Apache-2.0)
  MoltenVK_icd.json       the ICD manifest (WRITTEN by this recipe)
```

SIX entries: the Linux three plus the bundled Vulkan stack — the
measured macOS blocker (below) makes them necessary, and they are
what keeps the §1e self-contained-directory law true on the one
platform whose clean machines carry no loader at all. The two
dylibs are COPIED from the build machine's installed stack (the
owner's MacBook carries both measured — the `/usr/local/lib`
loader 1.4.363 + MoltenVK; the Vulkan SDK or `brew molten-vk`
provides the same files), never patched (option (c) rejected);
the manifest is WRITTEN by the recipe — the SDK's own manifest
uses installation-relative paths that do not survive copying, so
the recipe writes the same shape with a manifest-relative
`library_path`, keeping the directory relocatable:

```json
{
    "file_format_version" : "1.0.0",
    "ICD" : {
        "library_path" : "./libMoltenVK.dylib",
        "api_version" : "1.2.357"
    }
}
```

(the loader resolves a relative `library_path` against the
manifest's own directory — its documented behavior, which the
detection code's pre-flight mirrors, so a dangling `library_path`
refuses at construction, typed).

- **Pre-assembly verification (owner-side, the decision §7):**
  `otool -L` both dylibs — expect Apple in-box frameworks +
  libSystem only (no transitive bundling needed); check the
  dylibs' license notices at copy time.
- **LICENSING NOTE (the vcruntime-note pattern):**
  `libvulkan.1.dylib` (the Vulkan-Loader project) and
  `libMoltenVK.dylib` (MoltenVK) are Apache-2.0 — redistributable
  — the two non-tree-origin files the macOS directory ships (the
  manifest is recipe-authored content, not a redistributed file).
  The MIT OR Apache-2.0 tree (`LICENSE-MIT` / `LICENSE-APACHE`)
  is unaffected. THE REPO SHIPS CODE + RECIPE ONLY: never a
  committed dylib, never a Cargo dependency, never a build.rs
  fetch — bundling is PACKAGING per §1e, the dependency pillar
  untouched.
- **Quarantine note (the decision §7's record for this docs
  lane):** an unsigned dylib beside an unsigned exe inherits the
  same Gatekeeper quarantine handling as the exe itself
  (right-click open, or `xattr -d com.apple.quarantine` on the
  directory — one command covers every entry); a
  quarantine-blocked dlopen lands in the typed bundled-loader-open
  refusal (below), never a silent failure. Codesigning stays
  deferred to the installer stage per [Product direction](PROGRAM-REGISTER.md#product-direction).

### The measured macOS runtime pieces (the consolidated P0-mac record)

Measured on the owner's MacBook (Apple M1, macOS 26) at the exact
`5c9d9d9` tree, machine-witnessed:

- **The release exe is self-contained on macOS exactly as on
  Windows/Linux**: `otool -L` = Apple in-box frameworks +
  libSystem/libiconv/libobjc ONLY — SDL static, SQLite bundled,
  shaders embedded, the reference room file-free. The Vulkan
  loader plus an ICD is the ONE external runtime need, and macOS
  has NO in-box one.
- **THE BLOCKER (measured):** macOS 26 does NOT search
  `/usr/local/lib` — the loader there is found ONLY via
  `DYLD_FALLBACK_LIBRARY_PATH=/usr/local/lib`, which every GUI leg
  of the P0-mac battery needed. A double-clicked portable alpha
  cannot rely on an env var, and dyld reads the `DYLD_*` variables
  at process LAUNCH, so an in-process `set_var` cannot help
  either. The bundle answers exactly this: explicit-path loading.
- **The driver is MoltenVK** (the default, patch `357`), proven by
  differential run against the second Metal-backed ICD — the
  engine runs on BOTH, `--corner --validation on` 601 frames
  validation 0/0 on both; `VK_EXT_metal_surface` present (the
  engine's only surface-extension need).
- **GUI walkthrough-class parity with Windows ACHIEVED at
  `5c9d9d9`** modulo the loader env var (a packaging question,
  not an engine defect): B0 the hub, B1 the full authoring loop
  (import/drag/save, undo-redo 0-byte identities, numeric edit,
  play/pause/step/stop, quit-relaunch-reopen, undo-after-reopen),
  B2 window gymnastics, B3 the fail-closed refusal battery — zero
  crashes across ~46 states.
- **Determinism:** the fingerprint pins are platform-uniform and
  byte-exact on this hardware (`engine=6504123a47cab66f` /
  `state=937bd3b6f56f07e0`); the loader path cannot move them
  (the §6.7 determinism legs re-prove it through the bundled
  stack).
- **Preferences are per-user at `~/Library/Application
  Support/PostRust` on macOS** — the `cfg(target_os = "macos")`
  branch of the preferences directory
  (`crates/engine-slice/src/app/preferences.rs`), NOT the Linux
  `~/.config/postrust`; created at runtime, never shipped.

### The self-configuration + the recorded precedence (live on this branch)

At renderer construction — BEFORE either loader open (ash's
`Entry` and SDL's `SDL_Vulkan_LoadLibrary`; both entry points now
live in `loader_stack.rs`, the context seam one call) — the module
scans the executable's own directory for the three bundled names;
when the layout is complete and no user `VK_ICD_FILENAMES` is
set, it writes the bundled manifest's absolute path into
`VK_ICD_FILENAMES` (the loader's documented ICD override, read at
instance construction) and opens the bundled `libvulkan.1.dylib`
BY EXPLICIT PATH at both entry points (dlopen by name cannot find
a file beside the executable on any platform; the same absolute
path serves ash and SDL, so ONE loaded library serves both
handles). The manifest pre-flight is a BOUNDED member scan, not a
JSON parser (the dependency pillar): read at most 8 KiB, extract
the `library_path` string member, refuse if absent/empty/dangling.
**A clean Mac needs no user action: no SDK, no runtime install,
no env vars — the bundle is the whole answer.**

**The recorded precedence (RATIFIED):** an EXPLICIT user
`VK_ICD_FILENAMES` wins over the bundled manifest — the
environment is left untouched (the loader still opens from the
bundle; the search blocker is orthogonal to driver selection). A
set-but-EMPTY value is an explicit user choice and also wins.
This keeps the developer's differential-driver workflow (MoltenVK
against a second ICD — the owner's own MacBook practice) working
on a bundled build; a distributed alpha has no user env, so the
bundle applies precisely where it must.

**Fail-closed on a damaged bundle (RATIFIED):** a partial or
corrupt bundle REFUSES typed — never a silent fall-back to the
system loader, which would hide a packaging error behind a
confusing no-device refusal at instance time. All four ride the
EXISTING typed family `RendererError::NoLoader` (its `Display`
wraps the payload as `no Vulkan loader available — is a Vulkan
runtime installed? (…)`), quoted EXACTLY as they appear in
`loader_stack.rs` (the decision §6.4 drafts ride the composed PR
for the owner's wording review):

1. **No stack** (bundle absent + the by-name system load failed):
   `no system Vulkan loader ({failure}) and no bundled stack
   beside the executable — restore the alpha's bundled Vulkan
   files (libvulkan.1.dylib, libMoltenVK.dylib, MoltenVK_icd.json)
   or install a Vulkan runtime (MoltenVK or the Vulkan SDK)`
   ({failure} carries the raw loader-library error).
2. **Partial bundle**: `the bundled Vulkan stack beside the
   executable is incomplete — {missing names} missing; restore the
   alpha's original files` ({missing names} lists the absent
   entries in the layout's fixed order: loader, driver, manifest).
3. **Corrupt manifest**: `the bundled Vulkan ICD manifest {path}
   is corrupt ({problem}); restore the alpha's original files` —
   {problem} is one of: the file could not be read / the file is
   not UTF-8 text / the file exceeds the manifest read bound (not
   a manifest this recipe writes) / the file carries no
   library_path member / the file's library_path is empty / its
   library_path names no file beside it.
4. **Bundled loader open failure** (fail-closed: no silent system
   fallback once the bundle is chosen — a quarantine-blocked
   dlopen lands here): `the bundled Vulkan loader {path} could not
   be opened ({error}); restore the alpha's original files`.

(An SDL-side open failure of the bundled path refuses through the
neighboring `RendererError::Surface` family, naming the file:
`SDL could not open the Vulkan loader ({path})`.) Off macOS the
module is inert — the activation gate is one cfg'd constant, true
only on `target_os = "macos"`, and with it closed every observable
is byte-identical to the pre-P2 behavior (witnessed:
`the_system_refusal_off_macos_keeps_the_family_message_exact`).
The logic layer is platform-independent and Linux-testable: the
pp2c witness battery (the 10 platform-independent logic witnesses
+ the cfg-gate twin pair, one twin per platform) runs green on
Linux CI against a temp fake bundled layout — measured in the
count companion (renderer 398 → 409, both shards) — which is how
this behavior is tested without a Mac.

### The honest clean-Mac verification form (owner rules the when)

**The bar:** a Mac WITHOUT the Vulkan SDK opens the bundled alpha
and the hub appears. **RATIFIED — the when and the form:** a
FRESH TEST USER ACCOUNT on the MacBook (a genuinely separate
machine, if conveniently available, repeats the leg before the
final distribute ruling — not required for the ratification);
**never a wiped machine, never breaking the owner's own
environment to fake a clean one** (the owner's `/usr/local/lib`
stack stays untouched; a fresh user account has no `DYLD_*` env
and no SDK — the honest clean-Mac analog). The verification legs
(owner-MacBook, post-ratification; the pod cannot execute macOS
code — the platform-real dlopen arms are exactly these legs):

1. **The positive leg:** assemble the bundle per the recipe above;
   on the clean Mac/user, double-click (or `./engine-slice` from a
   terminal) → the hub window appears — through the bundled loader
   + MoltenVK, zero env vars.
2. **The negative legs:** remove the three bundled files → the
   typed no-stack refusal with the hint; corrupt the manifest →
   the typed packaging refusal; verify the app never silently
   degrades.
3. **The developer-override leg:** `VK_ICD_FILENAMES` set to a
   custom manifest → the custom driver wins (the precedence
   proof).
4. **The determinism legs:** `--fingerprint-selftest` = the
   platform-uniform pins through the bundled stack.

**Distribute remains owner-gated (§4, the same hard stop as
Windows and Linux):** this section PREPARES the macOS ruling; the
macOS alpha is assembled owner-side per the recipe above (the repo
ships code + recipe only), and nothing in this repo or its CI
distributes anything.

## The sample-project generator (landed — the m5d stop-and-record resolved)

**The boundary (the owner's 2026-12-02 ruling (a)):** the SHIPPED
alpha carries NO pre-generated project — this generator is
IN-PLACE-ASSEMBLY TOOLING, opt-in for an alpha that will rest at one
fixed path (its project is location-bound, below). It is no longer
a step of the shipped assembly recipe; the invocation, for the
fixed-path opt-in:

```text
POSTRUST_SAMPLE_PROJECT=<the alpha directory>/sample-project \
  cargo test --release -p engine-slice --lib -- \
  --ignored --nocapture generate_the_sample_project
```

(the command refuses a target inside the repo checkout by
construction; re-assembly removes the old `sample-project/` first —
`Project::create` refuses an existing directory, the fail-closed
re-assembly discipline).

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
invocation precedent); nothing beyond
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
  at** — hence the generator's "generate IN PLACE at the alpha
  directory's own path" rule (the fixed-path opt-in form; the
  shipped recipe carries no project at all). An alpha assembled in
  place (the alpha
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
  backup tool's isolated-provenance join. The interim IS the rule
  now (the wf1 lane landed it in the shipped recipe and
  FIRST-RUN.txt): the alpha assembles WITHOUT `sample-project/`
  (the guide's import
  section walks the from-scratch path), and the fixed-path opt-in
  stays the generator section's tooling record.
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

## Windows and GPU checklist

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/R3-RIG-LEG-PREP.md)

### 0. What this lane verified at `39a22c2` (the pod-side legs — DONE)

The M5 gate's headless replay/sample checks, run headless
(`--no-default-features --features sqlite`, the E10 composition) at the
settled head. Full evidence: the lane report
(`~/postrust-logs/review-campaign/reports/dec2-r3prep-39a22c2.md`) and the
raw logs (`/tmp/opencode/r3prep-*.log`, the campaign logs dir per the relay's
standing rule) — both dead paths from the previous pod; the tables below are
the surviving in-tree record. Every command exited 0; **no pin moved**.

| Check | Command (CI-verbatim where CI runs it) | Exit | Result |
|---|---|---:|---|
| E10 headless check | `cargo check -p engine-slice --no-default-features --features sqlite` | 0 | clean |
| E10 headless graph | `cargo tree -p engine-slice -e no-dev --no-default-features --features sqlite` + the CI grep | 0 | `HEADLESS_GRAPH=CLEAN` (no sdl3/ash/vulkan/naga/wayland/cmake-rs/engine-renderer/engine-shell) |
| E10 headless battery | `cargo test -p engine-slice --no-default-features --features sqlite --lib --bins --test presentation_feature --test headless_surface` | 0 | **lib 134/0** (the pin), main 12/0, headless_surface 5/0, presentation_feature 2/0 |
| E10 fingerprint parity | headless `--fingerprint-selftest` vs default | 0 | byte-identical, `engine=6504123a47cab66f` / `state=937bd3b6f56f07e0` |
| SHELL-15 headless clippy | `cargo clippy -p engine-slice --no-default-features --features sqlite --all-targets -- -D warnings` | 0 | clean |
| Replay fixture (headless) | `cargo test -p engine-slice --no-default-features --features sqlite --test replay_fixture` | 0 | 4/0 — the live checkpoint table prints and matches `PINNED_CHECKPOINTS` (`replay_fixture.rs:200`) through tick 210 |
| Sample identity (headless) | `cargo test -p engine-slice --no-default-features --features sqlite --test sample_alpha` | 0 | 1/0 — the headless-clean identity pin (`sample_alpha.rs:293`): file 2056 B, content hash `ddc12a3b…`, admitted-mesh identity `0f1fdfa6…` |
| Headless sibling demos | `--playable-headless`, `--combat-headless`, `--combat-failure-headless`, `--encounter-headless`, `--encounter-failure-headless`, `--encounter-wave-headless`, `--encounter-wave-failure-headless` | 0 | all exit 0, every double-run byte-IDENTICAL; outputs match the tree's pinned literals (`combat_world.rs:225` `e134e82fe6aea0b1`; `encounter_world.rs:693`/`:697` `5c2fb1529ab9b403` / `ba3d8b535353342c`) |
| corner in the headless build | `--corner` | 1 | the typed feature refusal (the E10 surface contract, pinned by `headless_surface.rs`'s refusal battery) — corner's authored content IS exercised headless through the lib battery's `corner_behavior`/`corner_routes` tests (inside the 134) |
| Bounded headless campaign | `--demo-persist <dir> --headless --ticks 3` | 0 | founded, closed clean (the journal-recovery replay path) |
| Graphical campaign form headless | `--demo-persist <dir>` (no `--headless`) | 1 | the typed `presentation` refusal directing to `--headless` |
| Fingerprint selftest (CI shape, double run) | `cargo run -q -p engine-slice -- --fingerprint-selftest` ×2 | 0 | both runs `engine=6504123a47cab66f` / `state=937bd3b6f56f07e0` — the standing pins hold EXACTLY |
| Save selftest (CI shape, double run) | `cargo run -q -p engine-slice -- --save-selftest` ×2 | 0 | both runs `save-len=1209` / `save-fnv=c6c1b46c7d21843b` — the standing pins hold EXACTLY |

FIRST-RUN.txt doc-truth spot checks (read-only, all verified at `39a22c2`):
the hub's button set New/Open/Recent/Settings/Guides/Quit
(`app/hub/view.rs:37`–`:79`); the project shortcuts S/C/P/I/Q
(`app/hub/view.rs:225`–`:262`); the play surface P pause / T "Step One Tick" /
Esc Stop / Q Quit (`app/hub/view.rs:282`–`:346`); movement WASD + Space jump +
Shift sprint + C camera toggle (`player_controls.rs:26`–`:33`,
`app/hub/run.rs:340`–`:341`); Ctrl+Z/Ctrl+Y undo/redo (`app/hub.rs:1154`–`:1155`);
the project files `store.db` / `journal.t1` (`app.rs:86`–`:87`); the per-user
preferences roots `%LOCALAPPDATA%\PostRust`, `~/.config/postrust`,
`~/Library/Application Support/PostRust` (`app/preferences.rs:145`–`:152`);
the relocated-copy refusal `journal-root/location-mismatch`
(`crossing.rs:3483`); the strict glTF subset — skins, animations, morph
targets, cameras, images, scene graphs all refuse typed (`app/gltf.rs:55`–`:60`).

**The replay surface the tree has TODAY** (the R3 gate language vs reality):
the M4 shareable deterministic bug-report fixture EXISTS and is headless-clean
(`tests/replay_fixture.rs` — `PlaySession::run_scripted` +
`PlaySession::fingerprint_hex`, the pinned checkpoint table, the two bite
controls, the sqlite-gated restart leg); the journal partial-replay machinery
(`engine-persist/src/envelope.rs`, `recovery.rs`) and the staging replay log
(`engine-renderer/src/vulkan/staging.rs`) are the persistence/renderer halves;
the R4 1a scripting-seam replay fixture was future work at this lane's
baseline and has since landed; this lane did not implement it. The gate's
"headless replay/sample checks" are therefore satisfied TODAY by the replay
fixture battery + the sample identity pin + the headless campaign replay —
all green above.

*(Restored 2026-12-12, verbatim from `4d0fd29` —
`git show 4d0fd29:docs/engineering-excellence/R3-RIG-LEG-PREP.md` §0 — dropped by the
2026-12-11 consolidation; heading level adapted. Section 1.1 step 4's "§0's
commands" and section 1.3's "which the tree pins headlessly — §0" resolve here.)*

---

### 1. Owner leg 1 — the clean-Windows walkthrough (the exit demonstration)

The M5 exit demonstration ([`EDITOR-ROADMAP.md`](../EDITOR-ROADMAP.md#m5--static-mesh-import-and-portable-alpha)), in its ratified current
shape (the portable directory, §1e LAW — "install" = copy the directory; the
installer question is owner-gated post-alpha). The authoritative checklist is
[`ALPHA-PORTABLE.md`](ALPHA-PORTABLE.md#the-owners-clean-machine-walkthrough-checklist-the-exit-demonstration) (items 1–7); this section is the R3-gate
cut of it — what to build, what to run, what evidence to capture.

#### 1.1 What to build (on the rig, before the clean machine)

1. **Freeze the release tree.** Record `git rev-parse HEAD` FIRST — the
   walkthrough report is meaningless without it (the replay fixture's own
   recipe discipline). The expected candidate is the pp chain's composed
   merge head; the Windows alpha's recorded definition pin is `5c9d9d9`
   (`ALPHA-PORTABLE.md`, status header) — if the gate runs at a later head, the
   report says so explicitly and the delta is named.
2. `cargo build --release -p engine-slice` (exit 0; default features —
   `sqlite` + `presentation`, `crash-test-seams` stays OFF;
   [`ALPHA-PORTABLE.md`](ALPHA-PORTABLE.md#the-build-command-the-exact-feature-set). No `--features` flag.
3. Assemble the alpha directory per [`ALPHA-PORTABLE.md`](ALPHA-PORTABLE.md#the-assembly-recipe): the exe,
   `sample/crate-mesh.glb`, `sample/FIRST-RUN.txt` as `README.txt`, and
   `vcruntime140.dll` from the build machine's `System32` (Windows
   assemblies). NO sample-project step (the shipped default carries none —
   the 2026-12-02 ruling (a); see §3's gated list).
4. **Pre-flight the tree's own headless checks at the same head** (minutes,
   no GPU): the E10 battery, the replay fixture, and the sample identity pin
   (§0's commands) — the walkthrough's confidence that the tree it ships is
   the tree the pins describe.

#### 1.2 What to run (on the clean Windows machine)

The machine: clean Windows 10/11, a Vulkan-capable GPU driver, no dev tools
([`ALPHA-PORTABLE.md`](ALPHA-PORTABLE.md#the-owners-clean-machine-walkthrough-checklist-the-exit-demonstration), item 1). Then exactly FIRST-RUN.txt's flow —
the guide shipped in the directory IS the walkthrough script:

1. **First run**: run `engine-slice.exe` (double-click, no arguments). The
   project hub opens (New, Open, Recent, Settings, Guides, Quit). A missing
   runtime piece fails here, visibly — this step proves the shipped
   `vcruntime140.dll` and the driver's Vulkan loader on a machine that has
   neither dev tools nor anything else installed.
2. **The first project** (FIRST-RUN.txt "First run" step 2 + "Importing the
   mesh yourself"): New project → Import (`I`) → `crate-mesh.glb` → placed
   where the built-in crate was; then the authoring loop — select and move
   the crate (drag + the inspector's numeric X field), Save (`S`), Play
   (`P`) / move with WASD / jump / sprint / `C` camera toggle / Pause (`P`)
   / Step One Tick (`T`) / Stop (`Esc` — the authored room returns), Save,
   Quit (`Q`), reopen from the hub (same identity and transform), `Ctrl+Z`
   after the reopen (the undo history survived the restart).
3. **The two refusal legs** (FIRST-RUN.txt "Expected refusals"): delete the
   mesh inside the project's `assets\` → reopen → the typed missing-asset
   error with the built-in-crate fallback, edits still save, restore heals;
   corrupt `crate-mesh.glb` → import → the typed refusal, the import form
   stays live, the working asset untouched.

#### 1.3 What evidence to capture (the E-8 discipline)

- The release-tree SHA (step 1.1.1) and the build exit/status line.
- Per walkthrough step: what was done, what appeared (the hub, the editor
  room with the crate, the typed refusal text verbatim), pass/fail.
- The reopen checks: the crate's identity/transform equality and the
  post-restart `Ctrl+Z` behavior (FIRST-RUN.txt's own claims, which the tree
  pins headlessly — §0).
- Archived logs at the campaign logs dir (the rig-session precedent —
  `RIG-SESSION-2026-11-30.md` / `RIG-SESSION-2026-12-01.md`, removed at the
  2026-12-11 consolidation: the [document-history](README.md#document-history)
  rows link the `4d0fd29` originals and map them to the
  [device follow-ups](PROGRAM-REGISTER.md#device-follow-ups)).
- **Honest-failure rule**: a refusal that differs from FIRST-RUN.txt's text,
  a fallback that does not render, or a crash is a FINDING recorded verbatim
  — never papered over; the gate stays open and the finding routes through
  the lead as a new lane.

### 2. Owner leg 2 — both semaphore-replacement branches on the physical GPU

The frame-slot recovery's two replacement arms
([`ALPHA-PORTABLE.md`](ALPHA-PORTABLE.md#the-owners-clean-machine-walkthrough-checklist-the-exit-demonstration), item 6), all anchors at `39a22c2`:

- **The ACQUIRE branch** — `crates/engine-renderer/src/vulkan/frame.rs:1805`–`:1810`:
  `!semaphore_trusted` (a FAILED direct release present,
  `frame.rs:1613`/`:1622`) may leave the acquire semaphore's signal
  unconsumed; the arm replaces `frames.image_available[slot]`
  ("release (acquire semaphore replacement)").
- **The PRESENT branch** — `crates/engine-renderer/src/vulkan/frame.rs:1811`–`:1817`:
  `replace_present_semaphore` (set when the first-use TRANSITION release's
  present is rejected — out-of-date at `frame.rs:1752`–`:1761`, the
  RENDER-13 hard-failure arm at `:1763`–`:1774`) replaces
  `frames.present_semaphores[image_index]` ("release (present semaphore
  replacement)") because the transition submit already consumed the acquire
  wait.
- **The shared mechanism** — both arms run only after the queue-idle drain
  proof (`frame.rs:1799`–`:1804`), allocate a fresh semaphore
  (`frame.rs:1828`–`:1831`), and swap through `replace_idle_semaphore`
  (`frame.rs:1851`–`:1862`): the slot is swapped FIRST, so a FAILED
  allocation leaves the old handle owned by frame teardown — never a
  dangling destroy.

**What is already proven (the automated halves, green at this tree):**

- The CPU-side regression `semaphore_replacement_retires_only_after_a_successful_allocation`
  (`frame.rs:3389`–`:3406`) pins the retire-only-after-success contract, and
  `out_of_date_present_requests_recreation_after_submission`
  (`frame.rs:3340`) pins the out-of-date latch — both in the engine-renderer
  lib, green in CI on every leg (the astra pair, first rig-validated in the
  2026-11-30 rig session).
- The CA-10 fault battery `post_acquire_failures_release_the_slot`
  (`engine-slice/tests/render_lifecycle_faults.rs:268`–`:347`) drives a
  failure at each post-acquire boundary — including the present-semaphore
  creation knob `LifecycleFaultSite::FramePresentSemaphore`
  (`frame.rs:501`, `config.rs:211`–`:212`) — asserting the slot never strands
  and the release stays validation-clean. `#[ignore]d`: rig/lavapipe only,
  the serial release form (`render_lifecycle_faults.rs:53`–`:56`).

**What the rig leg adds (the un-witnessed half):** the device-level behavior
of BOTH replacement arms under a real presentation failure on the physical
GPU — the arms' fresh `create_semaphore` succeeding or failing on a real
driver after a real rejected/failed release present, with the stale-handle
retire order and validation cleanliness witnessed on-device rather than
CPU-modeled. Until it is witnessed, the "renderer teardown handles failed
replacement cleanly" row of the roadmap's RELEASE DECISIONS table stays the
gate it is ([`ALPHA-PORTABLE.md`](ALPHA-PORTABLE.md#the-owners-clean-machine-walkthrough-checklist-the-exit-demonstration), item 6).

**The rig run form** (the E-8 discipline — release, serial, archived):

```text
cargo test -p engine-slice --test render_lifecycle_faults --release -- \
    --ignored --nocapture --test-threads=1
```

(the battery's own documented invocation; the rig's real-driver routing per
`RIG-SESSION-2026-12-01.md` — readable at `4d0fd29` via the
[document-history](README.md#document-history) row — `SDL_VIDEODRIVER=windows`,
the rig driver does
not implement `VK_EXT_headless_surface`). Evidence to capture: the per-site
CA-10 lines (failed, released, retried, elapsed), the validation counters,
and — for the two arms specifically — the route each branch was driven
through (an out-of-date at the direct release for the acquire arm; a
rejected transition-release present for the present arm), with the recovery's
typed error text if the fresh allocation itself fails. If neither arm can be
driven by any available route on the rig, that is itself the finding to
record (the gate language assumes both are reachable; the honest record
names what was reachable and how).

### 3. The GATED list — NOT in this prep, owner-gated

- **First-run sample authoring at the installed path** — CD-06: keep
  distribution closed until the M5 gates pass; the first-run authoring /
  bootstrap choice is made AFTER the gate. The in-crate sample-project
  generator (`app/sample.rs`, test-tier, presentation-gated) stays the
  in-place-assembly tooling record; the SHIPPED alpha carries no
  sample-project (the 2026-12-02 ruling (a)).
- **Installer/distribute** — the §4 hard stop (`ALPHA-PORTABLE.md` header):
  distributing the alpha is owner-gated; everything in this doc PREPARES it.
  No installer tooling, no packaging dependencies (the §1e dependency-pillar
  line).
- **The R4 1a scripting-seam replay fixture** — future work at this
  baseline and subsequently landed; this lane did not implement it and no
  gameplay item was in scope here.
- **New dependencies of any kind** — CD-09/CD-10: an owner decision, never a
  lane's convenience; this prep adds none (docs-only lane, zero source
  changes).
