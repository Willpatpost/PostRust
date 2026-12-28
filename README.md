# PostRust

> **Current baseline — 2026-12-28:** main is PR **#359** at `5e58d811dcb99f08fedda78cf0ad98317afde77c` (tree `494295b886722edbb14b32c16cde8f58e76d308d`). E-6 completed at #291/`40c77918`; `bash scripts/dep-census.sh` re-measured **4/4/0/12/18** at this HEAD on 2026-12-28. See [engine readiness](docs/engineering-excellence/ENGINE-READINESS.md#current-status--pr-359-2026-12-28) for the scoped verification record.

[Engine readiness and measured limits](docs/engineering-excellence/ENGINE-READINESS.md) covers project physics, F8 shadows and the headless route query.

A deterministic game engine in Rust, built around one idea:
**RollerCoaster-Tycoon-class CPU efficiency as a first-class
architectural property** — a fixed-tick simulation core whose per-tick
cost is zero-allocation, cache-disciplined, and proportionate to live
work, with Vulkan presentation on top.

- **Deterministic simulation spine** — a logical campaign clock, a
  `(due, seq)` event queue with cross-class causal dependencies, FNV-1a
  fingerprints, and byte-identical replay: every scenario trace,
  fingerprint, and save round-trip is pinned in CI and compared
  exactly on Linux, Windows, and macOS ARM64.
- **Zero *avoidable* hot-path allocations** — the simulation main path
  performs no allocation beyond the pinned structural storage its
  canonical containers require (index nodes, ledger growth); gated by a
  counting-allocator test (events *and* bytes, cold and warm windows),
  not just code review.
- **Production persistence** — a SHA-256 content-addressed revision
  store, a durable hash-chained journal, a commit pipeline with
  canonical confirmation, and crash-recovery proven by real
  process-kill test matrices.
- **Vulkan renderer (the hand-rolled 1.3.281 registry transcription; ash
  retired 2026-12-14)** and an SDL3 shell (vendored SDL 3.4.18,
  statically linked) — build-time shader compilation through the in-tree
  WGSL compiler, GPU timestamps,
  p50/p95/p99 frame statistics as first-class output.
- **Exact-count CI gates** — Linux, Windows and macOS ARM64 jobs
  with pinned test counts; a count move is an investigation, never a
  silent repin.

## Status — read this first

The [engineering index](docs/engineering-excellence/README.md) links the
[program register](docs/engineering-excellence/PROGRAM-REGISTER.md),
[audit inventory](docs/engineering-excellence/PROGRAM-REGISTER.md#audit-inventory)
and [design decisions](docs/engineering-excellence/DECISIONS.md).

The earlier-era documents — the old status page, the stage narrative,
the architecture blueprint and the pre-program decision ledger — were
deliberately removed in the 2026-11-28 docs sweep
([`docs/README.md`](docs/README.md)). They stay readable at their final
revision (the recoverable-by-SHA rule), pinned at `ba46501`, the last
commit before the sweep:

- [`docs/CURRENT-STATUS.md` @ `ba46501`](https://github.com/Willpatpost/PostRust/blob/ba46501147b8b35314a7c74bd9c9f431f68b0ad0/docs/CURRENT-STATUS.md) — the pre-sweep status index
- [`docs/ENGINE-WORKSPACE-NARRATIVE.md` @ `ba46501`](https://github.com/Willpatpost/PostRust/blob/ba46501147b8b35314a7c74bd9c9f431f68b0ad0/docs/ENGINE-WORKSPACE-NARRATIVE.md) — the stage-by-stage workspace narrative
- [`docs/TECH-ARCHITECTURE.md` @ `ba46501`](https://github.com/Willpatpost/PostRust/blob/ba46501147b8b35314a7c74bd9c9f431f68b0ad0/docs/TECH-ARCHITECTURE.md) — the architecture blueprint
- [`docs/DECISIONS.md` @ `ba46501`](https://github.com/Willpatpost/PostRust/blob/ba46501147b8b35314a7c74bd9c9f431f68b0ad0/docs/DECISIONS.md) — the pre-program decision ledger

## Layout

Eight workspace crates:

| Path | Contents |
|---|---|
| `crates/engine-core` | The deterministic simulation spine (events, clock, fingerprints, player/combat/collision/adversary modules) |
| `crates/engine-animation` | The deterministic skeletal pose-evaluation core (pure pose math; no dependencies — the byte-boundary pod module is in-tree) |
| `crates/engine-persist` | The persistence stack (revision store, journal, commit pipeline, recovery) |
| `crates/engine-renderer` | The Vulkan backend (the hand-rolled registry transcription; ash retired at E-5) |
| `crates/engine-shell` | The SDL3 application shell (windowing, input intents, audio device) |
| `crates/engine-slice` | The integration/demo driver and test batteries |
| `crates/engine-wasm` | The hand-rolled WebAssembly 1.0 (MVP) interpreter — the scripting rung's ruled mechanism (safe Rust, zero dependencies; dialect contract in the crate's DIALECT.md) |
| `crates/engine-wgslc` | The deterministic WGSL frontend (lexer, parser, type checker) for the renderer's measured shader corpus — std-only, typed IR, fail-closed refusals |
| `docs/` | The engineering-excellence control plane (status, the program register, rulings, decisions, designs) |
| `scripts/` | The CI gate scripts (count-gate self-test, docs gate) |

The measured crate graph — workspace members and their direct
dependencies, production / build / dev distinguished:

<!-- drift-check: crate-graph -->
```text
engine-core            no dependencies (the zero-registry-dep spine)
├─ engine-animation    no dependencies (the SkinnedVertex byte boundary's pod module is in-tree)
├─ engine-persist      core + vendored SQLite 3.54.1 (C, zero registry deps)
├─ engine-renderer     core + animation + sdl3, sdl3-sys (production); engine-wgslc (build and dev — the shader compiler)
├─ engine-shell        core + sdl3, sdl3-sys (production)
└─ engine-slice        all five engine crates (the integration driver)
engine-wasm            no dependencies (the WebAssembly 1.0 interpreter, standalone until the post-alpha host)
engine-wgslc           no dependencies (the WGSL frontend; engine-renderer build-dependency)
```

The measured dependency census (five scopes, `scripts/dep-census.sh`,
re-run 2026-12-18 at main `40c77918` — #291's merge, the official naga deletion): <!-- drift-check: census --> **4/4/0/12/18** —
default (sqlite + presentation) **4** external
crates, presentation without sqlite **4**, local-only **0**, default
including build-deps **12**, Cargo.lock unique externals **18** (the E6-5 naga removal
at #291's merge — the owner's signed pixel-identity verdict the gate;
the dated pre-merge figures stay in the register's history rows).
Production is the SDL3 boundary (`bitflags`, `libc`, `sdl3`, `sdl3-sys`);
the build-inclusive shape adds the vendored-SDL C toolchain (`cc`,
`cmake`, `find-msvc-tools`, `pkg-config`, `rpkg-config`, `sdl3-src`,
`shlex`, `vcpkg`); the E-6 elimination (PR #291, merged `40c77918`)
removed the 32-crate naga oracle chain — the lock now carries **18**
externals: the six SDL satellite source crates no current resolution
reaches beside the production surface. Historical census figures stay
dated by tree in the [program register](docs/engineering-excellence/PROGRAM-REGISTER.md).

Every crate is consumable through its public API; the measured
minimal-consumer builds are recorded in the program's frozen footprint
measurement (B15/E-11, preserved in git history at `72d636b` —
`docs/engineering-excellence/FOOTPRINT.md` at that revision).

Historical records reference the `engine/` prefix from the
Sektor7-era layout; PostRust was extracted from
[Sektor7](https://github.com/Willpatpost/Sektor7) with full history,
and the workspace now lives at the repository root.

## Running

The pinned toolchain installs automatically via `rust-toolchain.toml`;
the vendored SDL builds through the normal `cargo build` flow.

Run these checks from the repository root. SDL needs CMake and a C
toolchain for the default build. The SQLite-only command below builds
the headless application without SDL or Vulkan.

```bash
cargo build --locked -p engine-slice --no-default-features --features sqlite
python3 -X utf8 scripts/verify-foundations.py target/debug/engine-slice
cargo fmt --all -- --check && cargo clippy --locked --workspace --all-targets -- -D warnings
bash scripts/ci-count-gate-selftest.sh
bash scripts/ci-docs-gate.sh
bash scripts/dep-census.sh
```

The main test groups can be run independently. Cargo requires a separate
invocation for documentation tests.

```bash
cargo test --locked -p engine-core -p engine-animation
cargo test --locked -p engine-persist --features engine-persist/composite-test-fixture
cargo test --locked -p engine-renderer
cargo test --locked -p engine-wasm -p engine-wgslc
cargo test --locked -p engine-slice --features crash-test-seams,test-support --lib --bins
cargo test --locked -p engine-slice --features crash-test-seams,test-support --doc
```

For the shell, run `cargo test --locked -p engine-shell` on Linux or Windows.
On macOS SDL requires video initialization to stay on the same thread.
Even serial Rust tests can switch threads. Run the following in Bash to
give each integration test its own process, as the macOS CI job does.

```bash
(
  set -e
  cargo test --locked -p engine-shell --lib
  for file in crates/engine-shell/tests/*.rs; do
    suite=$(basename "$file" .rs)
    list=$(cargo test --locked -q -p engine-shell --test "$suite" -- --list --format terse)
    count=0
    while IFS= read -r line; do
      case "$line" in
        *": test") name=${line%": test"} ;;
        *) continue ;;
      esac
      cargo test --locked -q -p engine-shell --test "$suite" -- --exact "$name"
      count=$((count + 1))
    done <<< "$list"
    test "$count" -gt 0
  done
)
```

CI additionally splits engine-slice's integration battery into three explicit
`--test` group lists (g1/g2/g3, `engine-ci.yml` — every platform, macOS included,
runs the groups); the count-gate selftest's tree-side enumeration keeps the groups
covering every `tests/<name>.rs` binary.

Headless entry points need no GPU:

```bash
cargo run --release -p engine-slice -- --help               # every mode and flag
cargo run --release -p engine-slice -- --sim --ticks 300    # the deterministic 300-tick smoke (CI-pinned)
cargo run --release -p engine-slice -- --fingerprint-selftest  # the pinned engine/state fingerprints
```

With zero arguments the binary follows the owner-ruled front-door contract:
presentation + SQLite builds open the project hub; a presentation build
without SQLite refuses typed, naming the missing persistence backend the
hub needs; headless builds refuse typed (no silent prompt); and the
workbench stdin prompt is available only through explicit `--stdin`;
`--app` remains the explicit hub route.

[Player controls](docs/PLAYER-INPUT.md) covers rebinding, mouse sensitivity, and encounter HUD scale.

The built `engine-slice` executable has opt-in Tab completion. [Bash setup](docs/README.md#bash-completion) · [PowerShell setup](docs/README.md#powershell-completion)

### Build and check a room from the command line

Build with `cargo build --locked -p engine-slice`. Use a new directory for
this example. The default build and the headless SQLite build both support it.

```sh
target/debug/engine-slice --app new Room
target/debug/engine-slice --app add-box Room "East stand" 2 0 0
target/debug/engine-slice --app objects Room
target/debug/engine-slice --app route Room 0 -2.5 2
target/debug/engine-slice --app move Room 1 -2 0 0
target/debug/engine-slice --app route Room 0 -2.5 2
```

The first route goes around the starter crate. Moving it left opens a
straight path. The last argument selects the moving box for this query.
Omit it to use the first saved object. In an existing project, use the ID
from `objects` or the record returned by `add-box`. See the
[JSON fields and tested cases](docs/engineering-excellence/ENGINE-READINESS.md#scripted-scene-editing).

### Night Market

Walk the five storefronts with WASD. Left-click to capture the mouse for
360° look and click again to release it. The arrow keys also work. Space
toggles wet reflections, Home resets the view and Esc exits. V switches
the pacing target between 60 and 120 fps. Actual cadence depends on the
device and presentation. The After Rain walk slides along solid street
props. The people hold fixed poses.
Use 1 for the noodle bar, 2 for the café, 3 for the street and 4 for the
commuter. Add `--shops` before an After Rain command for the
[imported counter kit](examples/night-counter/README.md) and detailed
rainwear. Combine with `--compact-road` in either order.
This standalone Vulkan example bounds walking to the block and keeps all five lots resident.

Try **ORBIT Records** for the furnished block, three listening booths
and two original album sheets. Press **7** for the storefront or **8** for
a close-up. Choose `full` or `mid` explicitly. The same choice must match
a saved project's booths. The first command works without project files.

```sh
cargo run --locked --release -p engine-slice --example night_market -- --orbit-booth full --compact-road --cull --smooth --rain
cargo run --locked --release -p engine-slice --example night_market -- --new-orbit-booth full records
cargo run --locked --release -p engine-slice --example night_market -- --orbit-booth full --compact-road --cull --smooth --rain records
```

Use a fresh directory. Creation writes directly at the final path and
can leave a partial project after failure. Keep that directory intact
and choose a different name for another attempt. See the [project and
district guide](examples/night-counter/record_booth/INTEGRATION.md)
and [desktop results](docs/engineering-excellence/DECISIONS.md#orbit-and-districts).

Try **Marquee** for a furnished block with three original Luna Cinema prints.
Press **5** for the double bill and **6** for the mountain poster. The first
command below needs no project. The next two create and reopen one with
six shared counters, a mesh, cooked finishes and the poster sheet. Use
an unused directory. Tab switches and saves the KITE / PULSE sign.

```sh
cargo run --locked --release -p engine-slice --example night_market -- --marquee --compact-road --cull --smooth --rain
cargo run --locked --release -p engine-slice --example night_market -- --new-marquee luna
cargo run --locked --release -p engine-slice --example night_market -- --marquee --compact-road --cull --smooth --rain luna
```

Walk past the umbrellas and look up under the brim. Turn around to see the
elevated line. Switch reflections off to isolate the light pools under each
streetlamp. These lights are baked into the paving when the scene loads.
Use `--bench-rain-4k` in place of `--rain` in the first command for a
verified 3840×2160 benchmark. It can open a window larger than the display.
See [street lighting, capture checks and M1 timings](docs/engineering-excellence/DECISIONS.md#marquee-street).

All switches precede the After Rain command. `--marquee` includes `--shops`.
`--indexed` packs exact triangle pairs. `--cull` includes indexing and
plans the camera and mirror separately. `--smooth` filters diagonal steps
before HDR composition and can soften small features. Leave it off for
native pixels. See [measurements and limits](docs/engineering-excellence/DECISIONS.md#marquee).

For thin neon and lettering, try `--coverage-bloom`. It includes every
bright pixel when reducing the HDR image for glow. This costs extra
texture reads and works with or without `--smooth`. Press **5** to see the
cinema signs. [Device comparison](docs/engineering-excellence/DECISIONS.md#coverage-bloom)

```sh
cargo run --locked --release -p engine-slice --example night_market -- --marquee --compact-road --cull --smooth --coverage-bloom --rain
```

```sh
cargo run --locked --release -p engine-slice --example night_market
cargo run --locked --release -p engine-slice --example night_market -- --check market-captures
cargo run --locked --release -p engine-slice --example night_market -- --bench
cargo run --locked --release -p engine-slice --example night_market -- --shops --rain
cargo run --locked --release -p engine-slice --example night_market -- --shops --compact-road --check-rain shop-captures
```

`--check` needs the Vulkan validation layer and a new output directory.
It exports PPM captures and tests lettering, reflected light and a repeat
visit. `--bench` times the same camera path with reflections off and on.
See the [desktop measurements](docs/engineering-excellence/DECISIONS.md#night-market-device-checks).

### One Corner of the City

Run the fixed camera route over the lit intersection. Add `--night` for moonlight.

```sh
cargo run --release -p engine-slice -- --corner
cargo run --release -p engine-slice -- --corner --night
```

For the RTX 5070 Ti measurement, add `--fps uncapped --present immediate --validation off`
to each command. The summary identifies the selected GPU and actual present mode.
Each run measures the same 601 poses after 60 warmup frames. The CPU series includes
Vulkan waits, the frame interval includes pacing between present returns, and GPU
timestamps cover the render pass. Use the **exact** nearest-rank p50/p95/p99 from
repeated runs for comparisons. The live histogram reports bucket upper bounds.
Peak resident memory covers the process lifetime on Windows and Linux.

## License

Dual-licensed under [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE), at your option (`MIT OR Apache-2.0`).
SDL 3.4.18 is vendored and statically linked through the
zlib-licensed `sdl3-src` crate dependency.
