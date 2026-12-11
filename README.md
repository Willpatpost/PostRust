# PostRust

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
- **Vulkan renderer (ash)** and an SDL3 shell (vendored SDL 3.4.18,
  statically linked) — build-time shader compilation, GPU timestamps,
  p50/p95/p99 frame statistics as first-class output.
- **Exact-count CI gates** — five jobs (Linux, Windows, macOS ARM64)
  with pinned test counts; a count move is an investigation, never a
  silent repin.

## Status — read this first

The maintained, always-current index is the engineering-excellence
control plane:
[`docs/engineering-excellence/README.md`](docs/engineering-excellence/README.md)
- integrated capabilities with landing SHAs, what is in flight, measured
coverage, and the next-actions queue. The detail records live alongside
it: [`REMAINING-AUDIT-ITEMS-2026-12-07.md`](docs/engineering-excellence/REMAINING-AUDIT-ITEMS-2026-12-07.md)
(the consolidated findings tracker - the single home for every open
audit item),
[`DECISIONS.md`](docs/engineering-excellence/DECISIONS.md)
(the program decision ledger) and
[`designs/`](docs/engineering-excellence/designs/) (the architecture
decision records for the simulation, persistence, renderer and
resource-residency work).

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

Seven workspace crates:

| Path | Contents |
|---|---|
| `crates/engine-core` | The deterministic simulation spine (events, clock, fingerprints, player/combat/collision/adversary modules) |
| `crates/engine-animation` | The deterministic skeletal pose-evaluation core (pure pose math; no dependencies — the byte-boundary pod module is in-tree) |
| `crates/engine-persist` | The persistence stack (revision store, journal, commit pipeline, recovery) |
| `crates/engine-renderer` | The Vulkan backend (ash) |
| `crates/engine-shell` | The SDL3 application shell (windowing, input intents, audio device) |
| `crates/engine-slice` | The integration/demo driver and test batteries |
| `crates/engine-wasm` | The hand-rolled WebAssembly 1.0 (MVP) interpreter — the scripting rung's ruled mechanism (safe Rust, zero dependencies; dialect contract in the crate's DIALECT.md) |
| `docs/` | The engineering-excellence control plane (status, the program register, rulings, decisions, designs) |
| `scripts/` | The CI gate scripts (count-gate self-test, docs gate) |

The measured crate graph — workspace members and their direct
dependencies:

```text
engine-core            no dependencies (the zero-registry-dep spine)
├─ engine-animation    no dependencies (the SkinnedVertex byte boundary's pod module is in-tree)
├─ engine-persist      core + vendored SQLite 3.54.1 (C, zero registry deps)
├─ engine-renderer     core + animation + ash, sdl3, naga (shader build)
├─ engine-shell        core + sdl3, sdl3-sys
└─ engine-slice        all five engine crates (the integration driver)
engine-wasm         no dependencies (the WebAssembly 1.0 interpreter, standalone until the post-alpha host)
```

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

The test workspace is sharded exactly as CI runs it — three per-crate
main shards plus engine-slice's three heavy groups:

```bash
cargo test -p engine-core -p engine-animation -p engine-shell                    # the core shard
cargo test -p engine-persist --features engine-persist/composite-test-fixture   # the persist shard
cargo test -p engine-renderer                                                   # the renderer shard
cargo test -p engine-slice --features engine-slice/crash-test-seams --lib --bins --doc   # heavy g1's lib/bins/doc leg + its --test list
```

CI additionally splits engine-slice's integration battery into three explicit
`--test` group lists (g1/g2/g3, `engine-ci.yml` — the macOS leg runs the whole
battery); the count-gate selftest's tree-side enumeration keeps the groups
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

The built `engine-slice` executable has opt-in Tab completion. [Bash setup](docs/WORKBENCH-BASH.md) · [PowerShell setup](docs/WORKBENCH-POWERSHELL.md)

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
