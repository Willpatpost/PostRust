# Engineering decisions and designs

Consult [owner rulings](RULINGS.md) for authorization and the
[register](PROGRAM-REGISTER.md) for implementation status. Individual
records retain the scope and alternatives at the time of each decision.
The project rules in [AGENTS.md](../../AGENTS.md) govern new work.

**Current-status map — 2026-12-28 (main `5e58d811`, PR #359).** Use this map and the latest truth-up on each topic rather than treating an older PROPOSED/OPEN/default statement as current:

- E-6 completed at #291/`40c77918`; current dependency census is **4/4/0/12/18**, re-measured at this HEAD. The completion record is in [FUTURE-SCRIPTING-AND-DEPS](FUTURE-SCRIPTING-AND-DEPS.md#the-e-6-completion-record-2026-12-18--the-arc-closed-at-40c77918).
- Ordinary `Renderer::attach_program` selects `PerMaterialSamplers` (#332, `a0bd3ee2`; `renderer.rs:1192`). Earlier “direction only” or “default unchanged” sampler text is historical.
- The experimental cooked format is **PRCOOK02**, not PRCOOK01. Public format compatibility, live project wiring, migrations, and valuable-project rollout remain owner-gated.
- The accepted AliasFlood rule is 64 **total loose-parsable names**, including canonical names, with owned flood → alias flood → ambiguity ordering. Inspection is bounded; record and cleanup still perform their own full walks. Implementation preceded the later adoption, as disclosed in DESKTOP-WAVE-2-RECORDS §1.
- `SceneOp::Rotate` and `SceneOp::Scale` are recoverable undo operations. Full live matrix-recompute/reparent semantics and the position-bound shape remain separate owner-gated decisions.
- D2-F-24 stage 2 landed; L5(a) and L6(a) later landed, and REBOUND closed the checkpoint metadata/read TOCTOU with a one-handle capped read.
- E65 signed **PASS** and #291 merged. The initially open legacy-overlay coverage item later closed on both physical adapters at main `5a89be96`; production text remains on the atlas.

The archive below preserves the original decisions and their dated evidence, including superseded proposals and defaults.

- [Follow-up on the five partial assessments](#follow-up-on-the-five-partial-assessments)
- [Scheduler results and final audit](#scheduler-results-and-final-audit)
- [Editor ownership and simulation costs](#editor-ownership-and-simulation-costs)
- [Workload admission and module boundaries](#workload-admission-and-module-boundaries)
- [Session writes and verification](#session-writes)
- [Program decisions D-EE-01 through D-EE-13](#program-decisions)
- [Ten priorities](#ten-priorities)
- [Editor preview budget](#editor-preview-budget)
- [M4 journal undo](#m4-journal-undo)
- [R2 scene document](#r2-scene-document)
- [CA-14 scene contract](#ca-14-scene-contract)
- [P5 rotation ledger](#p5-rotation-ledger)
- [P2 macOS runtime](#p2-macos-runtime)
- [E9 presentation interpolation](#e9-presentation-interpolation)
- [E10 headless builds](#e10-headless-builds)
- [E11 command line](#e11-command-line)
- [G1 capture publication](#g1-capture-publication)
- [G5 color and sampling](#g5-color-and-sampling)
- [G8 resource growth](#g8-resource-growth)
- [R9 cascade retirement](#r9-cascade-retirement)
- [T10 oversized objects](#t10-oversized-objects)
- [CD-11 shape mapping](#cd-11-shape-mapping)
- [Engineering charter](#engineering-charter)

## Archive map

The initial topic list above is not exhaustive. For later material, use the current-status map at the top and these entry points:

- **Completion and dependencies:** [E-6 completion](#e-6-completion--the-hand-rolled-wgsl-shader-compiler-naga-deleted-2026-12-18-the-arc-e60e65-merged-40c77918-the-98th-landing), [engineering charter](#engineering-charter), and [FUTURE-SCRIPTING-AND-DEPS](FUTURE-SCRIPTING-AND-DEPS.md).
- **Replay and cook designs:** [G01-COOK-BOUNDARY](G01-COOK-BOUNDARY.md), [L5L6-REPLAY-PACKAGE-LIMITS](L5L6-REPLAY-PACKAGE-LIMITS.md), and [C2-REPLAY-TIMELINE](C2-REPLAY-TIMELINE.md).
- **Street and desktop evidence:** [STREET-PLANNING](STREET-PLANNING.md), [DESKTOP-HANDOFF](DESKTOP-HANDOFF.md), and [Night Market device checks](#night-market-device-checks).
- **Latest market and foundations records:** [Marquee](#marquee), [ORBIT and districts](#orbit-and-districts), [Checked Play consumers](#checked-play-consumers), and [Saved object selection](#saved-object-selection).

## Follow-up on the five partial assessments

2026-12-11 · `codex/docs-and-scalability`. The [original criteria](#plan-and-acceptance-criteria)
still apply. Start with [phase 8](#phase-8--ten-assessments) for the previous
findings. This review checks the same workloads and preserves the existing
count pins, replay domains and full-history contract.

| Priority | Grade | Plan and result |
| --- | --- | --- |
| 2. Modularity | Strong | Separate static collision queries and camera presentation from movement. Move batch validation and wire encoding out of the persistence authority. The old public paths remain available. All 64 player and 37 pipeline tests passed. |
| 3. Scalability | **Partial** | Remove unrelated scheduler scans and bound cold query preparation. Both landed. A fresh integrity check still visits every retained revision, including revisions from other families. |
| 6. Efficiency | Strong on measured bounded paths | Remove temporary transition collections, count every warm suspension and verify the Linux residency ladder. Full ledger mode still stores the history requested by its caller. |
| 7. Documentation | Strong | Fix all 144 workspace Rustdoc warnings, including the original three crates' 108. Strict docs passed in the workspace and all three nondefault slice configurations. The Linux docs gate now enforces the workspace and featureless runs. |
| 8. Lightweight source | Strong | One implementation calibrates both population runs, chooses scenarios and horizons, and checks double-run identity. Both runners select nearest ranks with one in-place sort per series. The W2 wrapper went from 356 lines to 154. |

### Ownership and source census

`player.rs` retains input, movement, driver and trace ownership. Its
`collision` module owns broad-phase admission, candidate order and narrow
queries, with its grid oracle beside it. The `camera` module owns pose,
obstruction and interpolation. `pipeline/batch.rs` owns coverage checks,
domain constants and the canonical batch codec. Authority, confirmation
and retry remain together. The two parent files went from 6,277 and
5,953 lines to 1,090 and 3,107. The six new source files include three
test files. The tracked crate source census went from 315 files and
371,998 physical lines to 321 and 372,054. Six files still exceed 5,000
lines. A new boundary needs an independent reason to change.

### What the measurements show

- **Region deactivation.** The group index supplies unique IDs in sequence
  order. Transitions reuse the set and install the new class membership
  before removing the old one. Both staged
  and class suspension now remove the dependency counters of the moved
  blocked IDs directly. Arbitrary staged lists still validate duplicates
  and missing IDs before moving anything. With 0, 64, 1,024 and 16,384
  other events, warm single-event deactivation dropped from 3/2/2/2
  median allocation calls to 0/0/0/0. At 16,384, median / p99 was
  0.5 / 0.6 µs before and 0.4 / 0.6 µs after. This gate covers an empty witness ledger and warmed
  queues. New storage, multi-node tree growth and witness reconstruction
  can still allocate.
- **Linux memory.** The mixed 10k fixture retained at most 512 records
  with a 256-record retention target and chunk. Across ticks 600, 1,200,
  2,400, 4,800 and 9,600 the final process reported VmHWM of 3,408,
  3,436, 3,436, 3,436 and 3,436 KiB. Each interval after warm-up made
  zero measured allocation calls. All five compacted fingerprints
  matched the base. This measures a single headless process.
- **W2.** Three interleaved Linux release runs per revision gave median
  p50 / p99 of 23.693 / 44.428 µs before and 23.942 / 41.969 µs after.
  Median process VmHWM was 30,048 and 23,708 KiB. The slight increase
  in median tick time precludes a general speedup claim. All 65 compared
  result lines matched, including nine double-run cells, five reason-coded
  omissions, progress, backlog and digests. The budget-200 mixed workload
  remains overloaded as described in phase 8.

### Cold validation and the outstanding decision

The SQLite adapter now prepares each record query lazily and reuses it
within one transaction. It retains no row bytes across transactions.
On Windows, 101 fresh read-only opens per case gave the following results
in the debug scene battery. Each fresh projection and verified head had
to equal those from an independent handle. The scene decode also had to
match the slow parent walk byte for byte.

| Unrelated revisions | Records verified | Before p50 / p99 ms | After p50 / p99 ms |
| ---: | ---: | ---: | ---: |
| 0 | 4 | 4.9152 / 5.9970 | 4.8825 / 5.9485 |
| 16 | 20 | 5.1730 / 6.2550 | 5.0508 / 6.2950 |
| 256 | 260 | 9.2427 / 12.2636 | 8.2043 / 9.7456 |

**OWNER-RATIFICATION required before any trust change.** Keep complete
cold verification. The trusted cursor test now changes an older record's
bytes after closing an intact scene and preserves the hash key, scene
row and head. Both read-only and writable opens must reject the damage.
A lookup keyed only by head or a database-local checkpoint cannot detect
this case. Batching the walk could bound work per step but would still
leave total work linear. A separately trusted, immutable storage boundary
would require an owner decision about which data it authenticates, how
external changes invalidate it and how recovery verifies it on every
platform. No such trust change was made. Regrade only after a bounded
fresh-open ladder passes the corruption, reclamation and replay oracles.

### Verification of the follow-up

| Commit | Git tree | Evidence |
| --- | --- | --- |
| `1c0ac6ed` | `fc48809ad001e3f93375547ca234808763c764a1` | Baseline |
| `c2b8f8f2` | `409de97ee9755cd2bec92721a018919506f96e68` | Modules, shared statistics and strict documentation |
| `a1095bd9` | `1b89501f813292df10acaf8834eff7a5081cdbd6` | Group transitions and cold baseline with the same timing loop added to the test |
| `e19bebda` | `5d152319fedfe46783f404d1db7a4c685593d108` | Prepared reads, refusal test and workspace library run |
| `85763d0e` | `8a8eaaadeec5270725c975264649c9608c88d5df` | Final shared matrix and source census |

The following local checks exited 0 with Rust 1.99.1.
The workspace library run passed 2,265 tests with four ignored. The slice
library rerun after the final matrix extraction passed 497 with three
ignored. The 12 selected slice suites passed 145, and the core library
and integration run passed 617 with one ignored. These counts overlap.
The engine, state and save self-test pins match phase 8. The two park
queue variants passed all eight cases. No hosted run is claimed.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked -p engine-slice --all-targets --no-default-features -- -D warnings
cargo clippy --locked -p engine-slice --all-targets --no-default-features --features sqlite -- -D warnings
cargo clippy --locked -p engine-slice --all-targets --no-default-features --features presentation -- -D warnings
cargo run --locked -q -p engine-slice -- --fingerprint-selftest
cargo run --locked -q -p engine-slice -- --save-selftest
export RUSTDOCFLAGS='-D warnings'
cargo doc --locked --workspace --no-deps --message-format short
cargo doc --locked -p engine-slice --no-default-features --no-deps --message-format short
cargo doc --locked -p engine-slice --no-deps --no-default-features --features sqlite --message-format short
cargo doc --locked -p engine-slice --no-deps --no-default-features --features presentation --message-format short
cargo test --locked --workspace --lib --no-fail-fast -- --test-threads=4
cargo test --locked -p engine-slice --lib -- --test-threads=4
cargo test --locked -p engine-core --lib --tests --no-fail-fast -- --test-threads=3
cargo test --locked -p engine-core --lib player::
cargo test --locked -p engine-persist --lib pipeline::
cargo test --locked -p engine-persist --features sqlite --lib -- pp_b1_trusted_cursor_appends_do_zero_walk_work
cargo test --locked -p engine-slice --no-default-features --test sustained_load
cargo test --locked -p engine-slice --lib verified_projection_matches_the_parent_walk_with_unrelated_history -- --nocapture
cargo test --locked -p engine-slice --features crash-test-seams,test-support \
  --test sustained_load \
  --test npc_memory_lane \
  --test integration_demo \
  --test history_retention \
  --test sim_time_debt \
  --test sample_alpha \
  --test cli_corpus \
  --test crossing_locality \
  --test crossing \
  --test replay_fixture \
  --test npc_save \
  --test pp_b2_compaction --no-fail-fast -- --test-threads=4
cargo test --locked --workspace --doc --no-fail-fast
cargo fmt --manifest-path scripts/perf-w2-10k-cell/Cargo.toml -- --check
cargo clippy --offline --locked --manifest-path scripts/perf-w2-10k-cell/Cargo.toml -- -D warnings
cargo run --locked --offline --release --manifest-path scripts/perf-w2-10k-cell/Cargo.toml
cargo run --locked --release -p engine-slice --no-default-features --example park_bench -- --matrix
cargo run --locked --release -p engine-slice --no-default-features --example park_bench -- --matrix --heap
git ls-files 'crates/*/src/*.rs'
CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu bash scripts/dep-census.sh
bash scripts/ci-count-gate-selftest.sh
bash scripts/ci-docs-gate.sh
```

The local audit bundle contains the probes and their logs. From the
repository, run its `study.py` and `snapshots9.py` with Python. Both
exited 0. Eight saves, twelve workload results and 48 Boardwalk snapshot
comparisons matched between the base and final source trees. The Linux
runs used Rust 1.99.1 in a network-disabled container under WSL. The
bundle's residency probe uses the same featureless dependencies as W2.
The following documentation commit changes no executable code.

## Scheduler results and final audit

2026-12-11 · `codex/docs-and-scalability` · Windows x86-64 · Ryzen 7 9800X3D.
This closes the eight-phase plan on the branch. The grades apply to the
tested source, using the [existing criteria](#plan-and-acceptance-criteria).
The documentation commit follows the measured trees.

| Commit | Git tree | Scope |
| --- | --- | --- |
| `e08e62a3` | `0113a1f6292310d7d72d6904f784a639cc1b7e50` | Phase 5 baseline |
| `c72f9fcc` | `98565a776a841bf9324d2378c133d7e2259d57b5` | Phase 6 layout and scheduling |
| `8c03d0d0` | `14138cb054eba06d73f7718a8e62eb9dbc23027e` | Phase 7 test move |
| `cf014b69` | `4bca5bda57f86ae9d8be996babee20308b6f2043` | Phase 7 production move and phase 8 audit |

### Phase 6 · What improved the tick

The [Boardwalk](#boardwalk) guest fits in 8 bytes here, down from 24.
The wallet starts at 30 and only decreases. Eight rides and the sentinel
fit in a byte. The checkpoint codec writes the original widths and checks
the conversions on read. Narrowing these fields saved 16 bytes per guest.
Packing alone produced mixed timing results.

The park now prepares the populated far lane once. Sorting costs
O(n log n) and reuses the heap buffer as a ring. While space remains,
arrivals in order append to the ring. An earlier deadline or overflow
goes to a heap. Each pop compares the two heads by the original
`(due, seq)` key. This keeps arbitrary deadlines and late dependency
releases correct without assuming a maximum delay. The ordinary heap
remains the engine default. Indexed lanes ignore this opt-in hint.
Bulk changes and restore can drop it. Overflow may allocate.

| Guests | Phase 5 heap | Packed heap | Packed and ordered | Peak tracked bytes before → after |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 27.3 / 62.8 | 27.7 / 42.6 | 17.8 / 35.4 | 1,997,696 → 1,981,696 |
| 5,000 | 151.8 / 391.6 | 148.6 / 417.9 | 87.3 / 205.1 | 10,273,568 → 10,193,568 |
| 10,000 | 319.4 / 689.4 | 326.7 / 659.7 | 175.2 / 430.5 | 20,537,888 → 20,377,888 |
| 20,000 | 711.9 / 1,262.1 | 722.6 / 1,131.9 | 354.0 / 695.8 | 41,066,528 → 40,746,528 |

Each cell reports median / p99 tick time in µs, taking the median of
each statistic across three interleaved release runs. The first timing column
uses `e08e62a3`. Both packed columns use `cf014b69`, with `--heap` and
without. The two packed variants had identical peak tracked bytes.
At 20k the median one-time preparation took 1,411.3 µs outside the tick.
The guest-line model estimated 782,765 misses before and 407,084 after
across 782,899 accesses. These are software estimates. The peak tracks
heap bytes during setup and simulation, excluding replay verification.

Both scheduler variants passed all eight matrix cases with zero
backlogged ticks, zero lateness and zero allocation calls in ticks
17–224. A separate direct loop checks each tick. The unmodified heap,
prepared lane and restored run must agree on checkpoint bytes. For a
cross-commit check, an external observer took snapshots after measuring
ticks 93 and 224 in each case. SHA-256 matched for 16 full saves, 16
restored saves compacted with `compact(64)` and 16 full/compacted
fingerprint pairs between phase 5 and the final code. Observer timings
and memory are excluded.

### Phase 7 · Spine boundaries

The [spine](../../crates/engine-core/src/spine.rs) went from 16,698
lines after phase 6 to 2,808. The parent owns construction, scheduling,
the clock, execution, waiter release and the public API. Splitting a
tick between modules would scatter the budget and causal invariants.
Private modules own lane storage, class and group indexes, suspension,
history and retention, codecs, and fingerprints. The public history
types retain their original paths. Nine test modules share fixtures
and slow oracles. The test-only move preceded the production move.

The core debug runs before phase 6 and after phase 7 each produced 15
result lines, 617 passes and one ignore. The 618 names and outcomes
match after removing the extra test module prefix. All 73 spine tests
passed after the test move and again after the production move.
The ordered-lane differential runs inside the transition battery.

### Phase 8 · Ten assessments

| Priority | Grade | Evidence and remaining work |
| --- | --- | --- |
| 1. Cleanliness | Strong on reviewed code | Formatting and strict all-target lint passed in four builds. Corrected the stale region and feature-matrix comments after checking the staged-ID calls and presentation-only build. |
| 2. Modularity | Partial | Seven packages retain the directed graph. The spine now has distinct owners. `player.rs` still joins collision indexing with camera policy, and `pipeline.rs` joins coverage encoding with commit authority. Split those with their next owning changes. |
| 3. Scalability | Partial | Suspending one region took 0.4 / 0.6 µs at zero unrelated entries and 0.7 / 0.8 µs at 16,384. Cold editor validation still visited 4, 20 and 260 records at 0, 16 and 256 unrelated revisions. Warm projection reused verification. |
| 4. Maintainability | Strong | Separate commits isolate the optimization, test move and production move. The [register](PROGRAM-REGISTER.md#live-lanes) and [plan](DEVELOPMENT-PLAN.md) point here. |
| 5. Speed | Strong on measured paths | Equal-output park comparisons above. The W2 mixed case still misses deadlines at budget 200. The park run cannot establish whole-game or frame performance. |
| 6. Efficiency | Partial | All eight reserved mixed-load windows and both park matrices avoided steady-state allocations. Isolated deactivation still allocates a median of two calls at 16,384 unrelated entries. Full history grows and Linux peak residency remains unverified here. |
| 7. Documentation | Partial | The branch record includes commands and source trees. Rustdoc still reports 39 core, 42 renderer and 27 slice warnings, including unresolved links and invalid HTML. None point into the split spine. |
| 8. Lightweight source | Partial | The census found 315 Rust source files under crate source roots, 371,998 physical lines and eight files at least 5,000 lines long, including tests. The W2 runner and sustained load still duplicate the percentile rule. Share the policy or verify both with common fixtures. |
| 9. Determinism | Strong on tested paths | The phase 1 admission checks reject unrepresentable worlds. Boardwalk, all nine W2 double runs, the core replay tests and both self-test pins agree. Cross-platform verification is outstanding. |
| 10. Dependency-free | Strong under current policy | Core has no dependencies. No manifest or lock changes since `250abcc5`. Linux-target census 7 / 7 / 0 / 45 / 55 for default, presentation, local, default with build dependencies and the lockfile. |

**Capacity limit.** W2 mixed LOD at 10k entities, budget 200 and near
reservation 60 took 30.5 / 64.2 µs per tick. It reached tick 600 with
only tick 568 fully processed, 4,025 near obligations backlogged and
80,846 late executions. A separate seed-1337 sweep measured backlog
on all 540 post-warm-up ticks at budgets 200, 400, 600 and 800, and on
none at 1,000 and 1,200. Each budget reproduced its own save in a
second run. Different budgets produced different fingerprints. Keep
the existing default until the target workload and deadlines are set.
Test intermediate budgets and longer horizons before selecting one.

### Local verification for phases 6–8

The following commands exited 0 locally with Rust 1.99.1. The workspace
library run passed 2,265 tests with four ignored. The 12 selected
integration suites passed 145. Counts overlap with focused runs and
should not be added. Nine featureless sustained tests and 73 release
spine tests also passed. Self-tests returned engine `6504123a47cab66f`,
state `937bd3b6f56f07e0`, length 1,209 and FNV `c6c1b46c7d21843b`.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked -p engine-slice --all-targets --no-default-features -- -D warnings
cargo clippy --locked -p engine-slice --all-targets --no-default-features --features sqlite -- -D warnings
cargo clippy --locked -p engine-slice --all-targets --no-default-features --features presentation -- -D warnings
cargo run --locked -q -p engine-slice -- --fingerprint-selftest
cargo run --locked -q -p engine-slice -- --save-selftest
cargo doc --locked -p engine-slice -p engine-core -p engine-renderer --no-deps
cargo test --locked --workspace --lib --no-fail-fast -- --test-threads=4
cargo test --locked -p engine-core --lib --tests --no-fail-fast -- --test-threads=3
cargo test --locked -p engine-slice --features crash-test-seams,test-support \
  --test sustained_load \
  --test npc_memory_lane \
  --test integration_demo \
  --test history_retention \
  --test sim_time_debt \
  --test sample_alpha \
  --test cli_corpus \
  --test crossing_locality \
  --test crossing \
  --test replay_fixture \
  --test npc_save \
  --test pp_b2_compaction --no-fail-fast -- --test-threads=4
cargo test --locked -p engine-slice --no-default-features --test sustained_load
cargo test --locked -p engine-core --release --lib -- spine:: --test-threads=1
cargo test --locked -p engine-slice --lib verified_projection_matches_the_parent_walk_with_unrelated_history -- --nocapture
cargo metadata --locked --no-deps --format-version 1
git ls-files 'crates/*/src/*.rs'
git diff --exit-code 250abcc5 -- Cargo.toml Cargo.lock '*/Cargo.toml' '*/Cargo.lock'
CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu bash scripts/dep-census.sh
bash scripts/ci-count-gate-selftest.sh
bash scripts/ci-docs-gate.sh
cargo run --locked --offline --release --manifest-path scripts/perf-w2-10k-cell/Cargo.toml --target-dir target/audit-w2
cargo run --locked --release -p engine-slice --no-default-features --example park_bench -- --matrix
cargo run --locked --release -p engine-slice --no-default-features --example park_bench -- --matrix --heap
```

For the timing table run the last two commands without `--matrix`.
On the phase 5 base omit `--heap`. The audit used Python to count
physical lines in the tracked source list, including tests and comments.
The separate local audit evidence bundle includes `python snapshots.py` and
`python probes.py` for the cross-commit comparison and the external
allocation, transition and budget probes. Each exited 0. The latter
uses the phase 4 fixtures described below.
The follow-up edits change commentary and documentation only.
Hosted CI, native Linux and macOS, physical GPU, hardware counters
and Linux VmHWM were outside this local run.


## Editor ownership and simulation costs

Phases 3–5 on `codex/docs-and-scalability`. All observations below are
local Windows runs. The commands exited 0 on the indicated Git trees.
No wire migration or dependency change was needed.

| Revision | Tree | Evidence |
| --- | --- | --- |
| `1b78f9d9` | `e91f07a8e33b4fbe00733a3a31b651f765567351` | Before |
| `e29935f6` | `30c1fbb848acd1ffcae1e093df8dfb6b836a3ef3` | Phase 3 |
| `757ae592` | `de933d3c108ecdeee60f301270d1885f4f7108f1` | Phase 4 |
| `13c1d439` | `7338334d9cbbb9fcf0e790af4d7cf7c6f4c0fb77` | Phase 5 |

### Phase 3 · Editor and frame ownership

The hub keeps event order and the active screen. Path input, project
operations, mesh import and preview assembly each have a module.
The service owns write authority and failure handling. Authoring commands
live in `service/edits.rs`. The schema owns `SceneDocument::same_encoding`.
An encoder comparison checks this allocation-free decision against the
actual bytes, including signed zero. Encoding both documents on every edit
would duplicate large buffers. Vulkan upload and recording now return to
one frame owner for synchronization, submission and publication.

Editor tests passed 270 with three ignored, SQLite-only service 28 with
one ignored, and renderer frame and capture 28. Physical GPU acceptance
remains separate.

```sh
cargo test --locked -p engine-slice --lib -- app:: --test-threads=4
cargo test --locked -p engine-slice --no-default-features --features sqlite --lib -- app::service:: --test-threads=4
cargo test --locked -p engine-renderer --lib -- vulkan::frame:: capture
```

### Phase 4 · Region transitions and steady-state allocation

A class alone cannot isolate a memory region. The world maps the existing
class and payload to an optional group. The spine tracks live IDs through
queued, blocked and held states, drops completed IDs and reconstructs the
index on restore or replacement. This costs an extra ordered entry per
grouped event and moves keyed-heap adoption to admission. Encoding the
region in the event class would change existing identities. The staged
transition census compares against scans and checks three member moves
per direction with up to 16,384 unrelated obligations.

Unfinished membership packs 64 consecutive IDs per sparse word. Empty
words are removed. The hash table retains capacity and compacted
fingerprinting sorts live words to keep canonical ascending order. This
trades scratch space at fingerprint time for fewer structural allocations
during execution. Full history still grows. Callers with a known window
can reserve record and ID capacity before timing. Neither hint caps work.

| Workload | Before median / p99 µs | After median / p99 µs | Before / after allocation calls |
| --- | ---: | ---: | ---: |
| Suspend one, 0 unrelated | 0.4 / 0.5 | 0.4 / 0.8 | 4 / 3 per call, median |
| Suspend one, 16,384 unrelated | 431.9 / 471.3 | 0.5 / 0.6 | 4 / 2 per call, median |
| Mixed LOD 10k, full history | 35.3 / 56.8 | 21.7 / 26.8 | 17,995 / 0 per window |
| Mixed LOD 10k, bounded history | 122.6 / 153.3 | 108.8 / 124.9 | 17,992 / 0 per window |

The local audit probe used `cargo run --offline --locked --release --manifest-path "$dir/Cargo.toml" --bin study`.
It ran 10 warm-up and 101 measured deactivations, reactivating between
samples. For 1k, 10k, 20k and 65,536 entities it used seed 1337, budget
200, reserve 60 and 60 warm-up plus 540 measured ticks. The after runs
reserved 108,000 fresh IDs and, for full history, 108,000 records before
measurement. Without reservation the 10k run still made three full-history
growth allocations and zero bounded-history allocations. PowerShell
`Get-FileHash` matched all eight saves to baseline. All twelve workload
fingerprints matched. The external probe stayed local. The sustained test
repeats the two 10k allocation gates against unreserved controls.

The two-wave structural allocation test measured six fewer calls and
912 fewer bytes in each wave after replacing the per-ID tree. Exact pins
changed from 19/7072 to 13/6160 cold and from 9/3024 to 3/2112 warm.
Core passed 617 with one ignored. The three slice batteries passed 37.
The standalone W2 run completed nine double-run cells.

```sh
cargo test --locked -p engine-core --lib --tests --no-fail-fast -- --test-threads=3
cargo test --locked -p engine-slice --test sustained_load --test npc_memory_lane --test history_retention -- --test-threads=4
cargo run --locked --offline --release --manifest-path scripts/perf-w2-10k-cell/Cargo.toml --target-dir "$dir/w2"
```

### Boardwalk

[Phase 6](#scheduler-results-and-final-audit) adds ordered scheduling. Use `--heap` to reproduce the phase 5 queue policy.

Phase 5 uses a fixed seed. Run the [headless benchmark](../../crates/engine-slice/examples/park_bench/main.rs)
with the following command. Omit `--matrix` for the four population rows.

```sh
cargo run --locked --release -p engine-slice --no-default-features --example park_bench -- --matrix
```

One active 8×8 plaza holds eight rides and two technicians. A near-lane
service event runs every tick and each active guest makes a far-lane
decision every fourth tick. The budget is one plus the population divided
by four, rounded up. The park changes crossings every 32 ticks and calls
an evacuation at tick 128. The workload includes route rebuilding,
congestion, queue abandonment, finite seats, servicing and cash transfers.
The map outside this plaza is sparse and dormant.

Two runs of all eight cases met every logical deadline and allocated
zero times inside ticks 17–224 after setup, reservation and warm-up.
The table reports the first run. Recovery times are single samples.

| Guests | Median / p99 / worst µs | Peak heap B | Tick 93 save B | Restore µs |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 27.3 / 34.3 / 36.4 | 1,997,696 | 782,842 | 1,487 |
| 5,000 | 147.4 / 195.6 / 246.9 | 10,273,568 | 3,898,586 | 6,520 |
| 10,000 | 320.5 / 357.6 / 387.9 | 20,537,888 | 7,793,280 | 13,602 |
| 20,000 | 698.4 / 881.4 / 1,154.6 | 41,066,528 | 15,582,580 | 27,540 |

At 5k, changing only the map side to 4,096, dormant districts to 65,535,
prior executions to 100,000 or the edit interval to eight yielded median
/ p99 µs of 146.9 / 167.6, 145.8 / 174.2, 146.8 / 163.4 and
149.5 / 165.9 respectively. The heap counter tracks requested live bytes
on the simulation thread through setup and ticks. A separate
`target/release/examples/park_bench.exe --matrix` run sampled via
PowerShell `Process.PeakWorkingSet64` reached 135,180,288 B for the
whole process including verification. Cache misses are a software
estimate for the first guest line read per decision, using a 32 KiB
eight-way LRU model. Hardware cache counters and rendering are unmeasured.

Verification runs outside timing. An ordered reference loop shares the
game rules and bypasses the scheduler. It compares the entire park and
its digest every tick. Distance tables also match a relaxation solver.
Checks cover money and passenger conservation, queue order, the tick 93
round trip and final save equality after replay. The eight traces are
pinned. These are measurements of this scenario only.

## Workload admission and module boundaries

### Phase 1 · Sustained load

The v1 routine payload has 16 entity bits. IDs 0 through 65,535 fit.
A larger ID can change the tag or alias a different chain. A v1 save
also omits two cadence multipliers. Allowing arbitrary values could
make a restored world choose a different delay after an LOD change.

Keep the existing bytes and fingerprint domain. Construction and restore
bound the population at 65,536 and the activity period at
`u64::MAX / 24` for the two-period initial spread. Construction requires
`simplify_factor = 4` and `commitment_window = 12`, and restore uses
those same constants. The step counter supplies the next cursor. A
wider payload or variable multipliers would require a versioned format
and migration. Clamping would silently run a different workload.

Callers of `SustainedWorld::new`, calibration, cell execution and
compaction measurement must handle `Result<_, WorkloadError>`.
`sustained_routine_payload` returns `None` for an out-of-range ID.
This limit applies only to the sustained benchmark.

### Phase 2 · Ownership

- `app/gltf.rs` keeps the bounded source read, public refusal types and
  ordered import path. Container parsing, JSON, subset checks, material
  conversion, buffer decoding, mesh decoding and renderer mapping have
  separate modules. Fixtures live under the same presentation gate.
- `persist_demo.rs` keeps the authoritative session, actions, time debt,
  publication and close. Both drivers use that lifecycle. Headless replay
  and soak accounting compile independently of presentation. The graphical
  loop returns observations and any failure to the owner of the session.
  That owner always finalizes before checking the evidence package.
  Display and verdict code consume the results without owning the session.

### Local evidence

Windows, 2026-12-11. Each command below exited 0. Tree IDs identify the
source tested before the documentation update.

| Revision | Git tree | Check |
| --- | --- | --- |
| `250abcc5` | `44f60f1b79edc384405aa6020870c5398e30a7c8` | Baseline |
| `8364edd2` | `18a0e268fd0c5fbff0e730de10f5fd31231f4dfc` | Phase 1 |
| `d67b9360` | `5f29622eacdb6a0a1bf4faf38f66ed95dbf62580` | Importer |
| `54e6250e` | `1a07a6b1602c030206629b04bb852ea33e963f20` | Combined |

Phase 1 passed all nine sustained tests and nine double-run W2 cells.
The 10,000-entity mixed-LOD pass ended at `a120bb3d2feb62ba` with
4,260,269 save bytes. These checks establish repeatability only.

```sh
cargo test --locked -p engine-slice --no-default-features --test sustained_load
cargo run --locked --offline --release --manifest-path scripts/perf-w2-10k-cell/Cargo.toml --target-dir "$dir/w2"
```

Baseline and combined ran the same 575 passing tests with three existing
ignores. The sorted names and outcomes matched, including
`app::gltf::tests`. No count pins changed.

```sh
cargo test --locked -p engine-slice --features crash-test-seams,test-support --lib --test sustained_load --test cli_corpus --test sample_alpha --test s6_soak -- --test-threads=4
```

The additional default-feature integration tests passed 74 with one
existing ignore. The SQLite-only run passed 27. Self-tests produced
engine `6504123a47cab66f`, state `937bd3b6f56f07e0`, save length 1,209
and FNV `c6c1b46c7d21843b`. These checks did not exercise a live GPU.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo check --locked -p engine-slice --all-targets --no-default-features
cargo check --locked -p engine-slice --all-targets --no-default-features --features sqlite
cargo check --locked -p engine-slice --all-targets --no-default-features --features presentation
cargo test --locked -p engine-slice --features crash-test-seams,test-support --test history_retention --test build_provenance --test headless_surface --test integration_demo --test composite_corrective --test s6_evidence --test s6_burst --test sim_time_debt -- --test-threads=4
cargo test --locked -p engine-slice --no-default-features --features sqlite --test headless_surface --test integration_demo --test sustained_load -- --test-threads=4
cargo run --locked -q -p engine-slice -- --fingerprint-selftest
cargo run --locked -q -p engine-slice -- --save-selftest
```

A temporary Rust caller compared baseline and combined using
`cargo run --quiet --offline --manifest-path "$dir/Cargo.toml" -- "$out" @models`
and PowerShell `Get-FileHash` (SHA-256). Here `$dir` was a temporary workspace,
`$out` a directory per revision and `@models` the tracked GLBs in Git
order. The caller used presentation without SQLite.

- For each of the seven files in `git ls-files '*.glb'`, import the
  original, then for each `i` in 0 through 256 import a copy with byte
  `i * (len - 1) / 256` XORed with 255 and a prefix ending before that
  byte. All 3,605 debug renderings of programs and typed results matched.
- For 0, 1, 1,000, 10,000 and 65,536 entities use `lod_scenarios()[1]`,
  default NPC settings with region LODs enabled and all near flags clear,
  budget 200 and reserve 60. Install the schedules once and sample ticks
  0, 10 and 600. All 15 fingerprints and 20,344,601 concatenated save
  bytes matched. The temporary caller and outputs stayed outside the repo.

## Session writes

The editor keeps one verified SQLite writer while it holds the project
lock. The same verified walk selects the scene and establishes the expected
parent. The bounded undo walk uses that connection and recovery rejects a
changed head. Each append still compares its parent in the transaction.
An explicit disk audit opens an independent reader. Close drops the writer
before checkpointing and releasing the lock.

Reopening for every edit repeated cold validation and could select a new
parent for an old in-memory document. Retaining the writer costs one live
connection per open project. Trusting an auxiliary head without validation
would change the recovery guarantee. Cold validation still scales with
history. No schema, hash, save format, test count or grading rule changed.

### Windows save comparison

At each initial history depth, the test checkpoints a closed store and
copies it. It performs 101 successive translations through the service and
compares every accepted revision ID and durability outcome with the same
append on a freshly opened copy. It checks encoded scene bytes on each
edit and audits the final saved scene. Both chains grow during the run.
Times include service work on the retained side and open, append and drop
on the reference side. Median and p99 are sorted samples 51 and 100.

| Initial unrelated records | Cold records | Retained median / p99 (ms) | Reopened median / p99 (ms) |
| ---: | ---: | ---: | ---: |
| 0 | 4 | 0.998 / 1.344 | 6.313 / 7.384 |
| 16 | 20 | 0.992 / 1.478 | 6.527 / 7.232 |
| 256 | 260 | 1.068 / 1.396 | 7.649 / 8.804 |

The stale-parent test covers foreign commits both before preparation and
between preparation and append. Timings are one Windows observation.
The comparison does not measure total startup, hardware residency or
cross-platform latency.

### Feature coverage and reproduction

Replay uses the storage-independent play module in the local-only build.
Database-only backup and rotation cases require SQLite. The CLI checks
successful campaign creation with SQLite and the explicit provider refusal
without it. This resolves the local Clippy failure in the earlier
[ten-priority review](#ten-priorities). Its original results remain below.

The initial implementation at `a23290b8`, tree
`dcb0f1d0d18afc96ac1488be941c2c4e8a6ba483`, passed the Windows workspace
suite (3,364 passed, 76 ignored) and the focused local-only tests.
Both commands exited 0.

```text
cargo test --locked --workspace --features engine-slice/crash-test-seams,engine-slice/test-support --no-fail-fast
cargo test --locked -p engine-slice --no-default-features --no-fail-fast --test replay_fixture --test skin_admission --test pp_b3_rotation --test cli_corpus
```

The presentation-only Clippy check then caught a storage requirement in
the sample tests. Mesh import can use the renderer without project storage.
The FA-16 project memory test requires both features. The service test
now checks the writer head against the accepted revision and requires zero
previously verified records walked on a normal edit.

The table above uses the release rerun with these changes at `d7d0e93f`,
source tree `90f881e0a61940aef7f0c21b88a2f68851620706`. Only documentation,
comment paths and documentation checks differ in the consolidation commit.
The following Windows commands each exited 0. The presentation-only tests
passed 33 cases. The editor tests passed 270 with three ignored.

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked -p engine-slice --no-default-features --all-targets -- -D warnings
cargo clippy --locked -p engine-slice --no-default-features --features presentation --all-targets -- -D warnings
cargo clippy --locked -p engine-slice --no-default-features --features sqlite --all-targets -- -D warnings
cargo test --locked -p engine-slice --no-default-features --features presentation --test sample_alpha --test replay_fixture --test cli_corpus
cargo test --locked -p engine-slice --lib -- app:: --test-threads=4
cargo test --locked --release -p engine-slice --lib -- verified_projection stale_parent_is --nocapture --test-threads=1
```

### Documentation scope

Keep the original IDs, checklists, test contracts and choices in topic
sections. Preserve dated owner text and separate earlier status reports
from the active lane table. Repeated audit narratives, completed run logs,
raw traces and obsolete dispatch instructions are linked by commit in the
[document history](README.md#document-history). The documentation gate checks local
links and the workspace crate list. The development plan stays at
[its established path](DEVELOPMENT-PLAN.md) so remote sessions can use
the same entry point. Keep assignments in the [register](PROGRAM-REGISTER.md#live-lanes).

## Program decisions

Accepted program-level decisions with rationale. Charter governs; these record
choices the charter leaves open. Irreversible/owner-gated items are NOT decided
here (repository kept, formats, main merges, workflow edits).

| ID | Decision | Rationale |
|---|---|---|
| D-EE-01 | Keep the existing repository and history. | Charter §1 mandates; no technical case exists for a restart. |
| D-EE-02 | Integration = `refactor/engineering-excellence`; lanes on `ee/<package>` branches in worktrees under `C:\Users\Willp\AppData\Local\Temp\opencode\ee\`; lanes merge to integration under orchestrator review; no PRs to main until final owner GO. | Charter §1/§7; worktree isolation avoids overlapping writers; Temp\opencode is pre-approved scratch. |
| D-EE-03 | Gates strategy: lanes run fmt + clippy (touched crates) + brief-specified targeted tests; the orchestrator runs the full workspace gates (fmt, clippy --workspace --all-targets -- -D warnings, main-shard/heavy/renderer batteries) on the integrated tree at each integration point, serially. | Protocol §0.6 requires local gates before push; per-lane full workspace gates would thrash build time; benchmark runs serial per charter §3.1. |
| D-EE-04 | Each lane worktree gets its own `target/` dir; at most 2 concurrent cargo invocations machine-wide; benchmarks serial only. | Shared target dirs across worktrees force full rebuilds (path-dependent package ids) and lock contention; disk is plentiful (3.4 TB); protects timings. |
| D-EE-05 | Charter copied verbatim to [Engineering charter](#engineering-charter) (harness attachment had no filesystem copy; provenance note inside). | Charter §2: no chat memory as sole authority. |
| D-EE-06 | Test-count pins: if program work adds/removes tests, the `.github/workflows/engine-ci.yml` pins are corrected from measured actuals in batched `ci:` commits at integration points, per the repo's standing law; never a silent or unilateral gate change; final PR discloses every pin delta. | Repo law (CURRENT-STATUS §0) supersedes convenience; charter §8 requires no unilateral workflow edits — pin corrections from measured actuals are the repo's own established, evidence-carrying practice, kept narrow and documented. |
| D-EE-07 | engine-core changes require a brief-scoped determinism argument in the lane report: which byte-packed/fingerprint paths are touched and why digests cannot move; any digest movement = explicit migration entry in the closure report. | Protocol §0.4; charter §4. |
| D-EE-08 | Lavapipe parity pod stays un-rebuilt until a gate actually requires it (cross-platform visual gates or CI-mirror verification); rebuild recipe on record. | ~15 min rebuild + Docker maintenance cost; not needed for P1 lanes whose evidence is CPU-side; pod is currently empty by owner cleanup. |
| D-EE-09 | **Lane branch discipline (the contamination incident, 2026-11-26; narrative CORRECTED 2026-11-27 per the audit's IA-11):** the orchestrator pre-creates every lane branch IN THE WORKTREE before dispatch; implementation agents NEVER run branch-creation commands. THE CORRECTED NARRATIVE: the P3-L1 agent ran its branch switch in the orchestrator's integration checkout (the session cwd default) and made its edits there; the P3-L2 agent switched ITS branch correctly in the a16 worktree but its reclaim.rs edits strayed into the orchestrator checkout as well (per the tool records `msg_21b264a4e001...` and `msg_21b27ffa600...` — the original D-EE-09 text over-generalized to "both agents switched in the orchestrator checkout"). The quarantine preserved all identifiable work (the WIP patches survive at the scratch artifacts with SHA-256 prefixes `5b03b5489847` and `d9fc4ca3085c`; the stray design commit was fast-forwarded onto the integration branch; both lane commits were rebuilt at the correct base). Also standing: lane handoff test counts are re-measured by the orchestrator. | The session-cwd default is an environment property agents cannot be trusted to override; pre-creation by the coordinator is one command and removes the failure mode entirely. |

## D-EE-10 — the owner authorization block (2026-11-27/28, at `083f617`)

The owner ruled on the four pending decisions and added architectural
authorization. Verbatim effect (the full text lives in the session
record; this is the register summary with the operative clauses):

1. **P5 resource architecture** — (A) render-target aliasing APPROVED
   CONDITIONALLY (the 10% threshold a heuristic not an eligibility
   gate; evaluate absolute savings, peak residency, resolution
   scaling, sync cost, GPU overlap, shared-memory hardware —
   integrated GPUs IN SCOPE; no fidelity reduction, no unsafe
   overlap, no unnecessary serialization; explicit lifetimes,
   frame-slot ownership, discriminating correctness evidence).
   (B) arenas APPROVED (64 min / pow2 / geometric; the 4096s default
   budgets never permanent limits; configurable; safe growth,
   retirement, saturation, memory-pressure; no oscillation; routine
   tuning owner-unburdened). (C) dirty-generation ADOPTED ACROSS ALL
   APPLICABLE ROUTES (not just the two demos; the full-repack
   fallback + independent reference path retained). (D) staging
   APPROVED (inline-wait acceptable first; the objective reusable
   memory, batched, readiness-tracked, async-safe, bounded
   backpressure; sync follows actual dependencies NOT frame-slot
   fences; attach-time insufficient to dismiss streaming). (E) region
   growth APPROVED (prefer pre-submission when demand known;
   complete-primitive admission; requested/admitted/omitted
   distinct; no silent truncation). (F) full-resolution reflections
   stay DEFAULT (lower-res only as an explicit quality option;
   matched quality in all comparisons).
2. **A06 — extraction APPROVED** (overriding the record's Option 2
   recommendation): a dedicated engine-animation crate, sequenced
   AFTER P5 R1/R2 in the P6 window; pure pose/skeleton/sampling
   separated from GPU packing; closure minimized (bytemuck placement
   evaluated); engine_animation canonical with compat re-exports;
   numerical behavior + fingerprints preserved; re-measured. A06
   closes on implementation + independent verification.
3. **NEW-REND-11 — the exact SDL pin APPROVED** (verify the complete
   resolution contract; demonstrate fresh consumers resolve the
   intended identity; upgrades deliberate).
4. **SQLite feature isolation APPROVED** (feature-gated, ENABLED BY
   DEFAULT; both configurations verified; no weakening — a stronger
   durability tier fails visibly when no eligible provider; measure
   the differences).
5. **A rendering-contract/types surface investigation AUTHORIZED**
   (crate or feature isolation where justified; no crate-count
   theater).
6. **The owner's independent re-audit at `083f617`** (scores
   8.0/8.1/7.2/7.7/8.1/8.4/7.8-provisional/7.6) — substantial but
   NOT acceptance; **scalability not code-complete**; eleven new
   findings Q01-Q11 registered below; A08 regional scheduler
   locality, R07, B08/B13, and the coverage/performance obligations
   retained. Continue autonomously past the queued P5 lanes; every
   category ≥9/10; stop only at the final owner integration gate.

## D-EE-11 — the overnight-review owner rulings (2026-11-29, at `2639ec2`)

The independent reviewer accepted the overnight progress (provisional scores
8.1/8.6/7.9/8.0/8.5/8.8/8.1/7.8 — not closure) and ruled on the four pending
decisions. Verbatim effect (the directive is the authority; this is the
register digest):

1. **T29 prefix-summary — CONDITIONALLY APPROVED**: investigation,
   implementation and comparative testing authorized; NOT an unconditional
   replacement of per-open historical integrity with publication-time
   verification; the experimental path opt-in while trust properties are
   established; conservative cursor reconstruction first, compact
   representations via comparative evidence; exact authority/confirmation/
   survivor-walk/reclaim semantics preserved; the fault matrix proven
   (missing/corrupted objects, corrupted/stale/interrupted summaries,
   provider disagreement); "a valid summary is not proof that all historical
   underlying bytes remain readable"; the contradictory cold-open
   measurements reconciled before architectural use.
2. **T09 indexed queued-transition — APPROVED**: the dual-representation
   indexed-lane implementation proceeds (not permanently parked on the
   current director's population — PostRust targets future compositions);
   the heap's hot-path properties preserved; deterministic ordering,
   save/restore equivalence, allocation evidence, comparative performance
   small→genuinely-large; the BTreeMap keyed-lane NOT automatically approved
   (contingency requiring comparative justification).
3. **T13/CA-17 stage 2 eviction — APPROVED**: proceed NOW with the
   rotation-authored ledger and bounded hot cache; ODU-measured provisional
   thresholds clearly labeled configurable pending rig calibration; the
   absence of rig census not blocking; authenticated membership, canonical
   recovery, exact idempotency, old-save compatibility, consequence
   authority preserved; no false confirmation, duplicate consequence, unsafe
   reclamation, unbounded cold-miss; **T14 developed in coordination** (the
   cold path becomes load-bearing).
4. **T08 measurement/calibration — APPROVED**: the sustained and adversarial
   matrix on ODU now; D/F/K and the 1.5× provisional, not permanent;
   configurability + typed observable admission retained; mandatory
   consequence-bearing gameplay events never discarded for a performance
   budget.

## D-EE-12 (2026-11-29, owner-directed): the clean-slate handover to the project-review campaign

The owner retired the overnight-campaign orchestrator (2026-11-28/29) and delivered the
project-review audit ("astra ultra audit", `audits/project-review.md`, 38 findings,
committed `0d0bef8`) with `PROJECT-REVIEW-IMPLEMENTATION-PLAN.md`; that campaign is the
governing mandate and its register (`REVIEW-REGISTER.md`) the live status authority.
Execution runs as a relay of orchestrator sessions: lease-based rotation at clean
boundaries, all campaign state on disk, verify-before-merge with orchestrator teeth
checks, CI pins only from measured actuals, and a recursive independent-audit series.
Prior-program decisions D-EE-01..11 stand unchanged. Current-campaign decision vehicles:
`DECISION-E9-*`, `DECISION-E10-*`, `DECISION-E11-*`, `DECISION-G5-*`, `DECISION-G8-*`
(owner ratification pending where marked). The pre-handover records are frozen; the
executed working designs of the prior campaign were removed at the 2026-11-29 docs
reconciliation (recoverable via commit permalinks).

## D-EE-13 (2026-11-29, owner-ratified at the post-campaign discussion): the engine's future-work directions

At the 38/38 campaign close, the owner ruled on the engine's product future (full plans
in [Product direction](PROGRAM-REGISTER.md#product-direction) and `FUTURE-SCRIPTING-AND-DEPS.md`):
1. **The product is a game-development engine editor** — standard desktop-app
   distribution (installer + GUI), front door = the industry-standard project hub
   (new/load/settings/guides/quit); projects = campaign roots; one project per editor
   instance, many projects per hub. The product layer grows in place first (the
   A06/E10 staged precedent), extracting an `engine-app` crate only when the boundary
   earns itself; engine-slice (the composition + gameplay) is NOT disposable — only
   the workbench binary and tests stay unshipped.
2. **Scripting: support all major languages** through one seam and many hosts — the
   ladder Rust-native (day 1) → Rhai (the gentle path) → WASM via the pure-Rust
   `wasmi` interpreter (the universal adapter); the invariant is bit-identical script
   replay inside the deterministic spine (a wedge no engine offers).
3. **Dependencies: eliminate ALL barring SDL3** — hand-rolled SHA-256 (the F-08
   precedent), hand-rolled Pod casts replacing bytemuck, embedded public-domain font
   data, the hand-rolled Vulkan loader replacing ash (used-subset only), rusqlite
   already config-level; SDL3 stays the vendored-static exception until the platform
   layer is hand-rolled (Win32 first, per-platform retirement).
4. **Physics: build our own, deterministic by construction** (fixed-order/fixed-point
   discipline) — collision already exists in engine-core; the dynamics layer
   (rigid-body integration, constraint solver, islands, CCD) is future work sequenced
   after the editor.

## Ten priorities

This is the original review for #250. The [session write follow-up](#session-writes)
supersedes its per-save validation cost and local-only Clippy result.

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-TEN-PRIORITIES.md)

Review base `0dbb61c3`, implementation tree `8896ff3796954f33562dbff47fb98bcca5073dc3`.
The implementation tree includes the tests, scripts and CI changes. The
follow-up documentation describes the same source. The baseline is the
December 11 audit. An individual green test cannot substitute for the
other evidence in its row.

### Plan and acceptance criteria

| # | Acceptance criterion | Implementation and remaining verification |
|---|---|---|
| 1 | Formatting and warning-free lint across supported builds, current comments | Removed a stale constructor note. Ran the build matrix below. |
| 2 | Core independent, renderer isolated from persistence, one composition root | Verified all seven manifests. Moved allocation measurement out of combat into shared test support. |
| 3 | Unrelated work eliminated, end-to-end costs bounded by measured ladders | The document lookup reuses validation. The cold integrity walk still depends on chain length. Culling and reputation have separate scaling batteries. |
| 4 | Current decisions, register, test and pin provenance | Linked this record from DECISIONS and the program register. The December 7 inventory is dated historical evidence. |
| 5 | Named workloads, median and p99, exact output comparisons | Release results below. The summary verifies both raw runs and rejects missing or contradictory evidence. |
| 6 | Warm builds allocate zero, lifetime storage tracks live assets, explicit resource limits | Six overlays enforce zero allocations. Arena churn covers skeletons and clips. CI runs isolated Linux VmHWM collection. Host Wasm constructors now return Result. |
| 7 | Current graph, accurate behavior and traceable claims | Corrected graph, translation-only undo documentation and dated status. Commands and tree below. |
| 8 | Retain abstractions only with real callers and remove obsolete modes | Removed the unpinned Wasm measurement branch. The allocation helper has three callers. The former scene reader remains a test oracle. |
| 9 | No unrelated writes or stale active state, byte-identical replay and saves across platforms | Regression cases and both self-test pins below. Cross-platform verification belongs to the branch CI run. |
| 10 | Dependency-free core and local-only build, no new direct dependency | Unchanged manifests and lock. Verified the existing Linux census. |

### Decisions

- **History.** Keep the object ID on the undo and redo receipts. A recovered
  edit can legitimately target a surviving object other than the visible one.
  Discarding all prior moves on a reorder would lose that history. A deletion
  removes the target from both stacks and the recovered tail. Recovery requires
  continuous presence and stops at an empty document. Save refuses an in-flight
  drag. A numeric commit reports both definite refusal and uncertainty.
- **Repair.** A verified existing content identity adds no new reference.
  Allow each missing source to be restored independently. Keep the per-source
  budget, the full budget for new references and complete validation during
  composition. Requiring a complete preview before each repair deadlocks when
  two files are missing.
- **FA-07.** Select the first matching revision during the mandatory verified
  SQLite walk. Expose the selection only on successful open. Refuse a gap
  preceding a match. A separate latest-row query could select an orphan.
  No schema, checkpoint or save format changed. Cold validation still visits
  all required records. Skipping integrity checks to claim constant open time
  would violate the correctness priority.
- **FA-08.** Monotonic handles and ordered live maps preserve stale-handle
  invalidation without tombstones. This trades vector indexing for logarithmic
  lookup in the live set. Reusing plain indices could alias a later admission.
  - **FA-08 follow-up (2026-12-12, the slot-churn lane).** The monotonic
    shape above removed the audit's slot growth but kept logarithmic lookup
    and an unbounded handle high-water at a fixed live set. The current
    arena restores constant-time vector indexing with a LIFO free list and
    per-slot generations bumped before a reused slot publishes its new
    occupant; a process-local arena identity in every handle makes
    cross-arena use a typed refusal. Measured at a fixed live set of one
    (N = 0…16,384 churn): 2 retained slots, 0 steady-state bookkeeping
    allocations, and flat lookup at every N (release ~10 ns, the
    cold N=0 case 15 ns). Lookup across live populations
    1/64/1,024/4,096: base 3/13/17/27 ns, candidate 2/2/2/2 ns (the
    same release command); the one-entry constant is a few ns above
    the ordered map's best case, and flat where the ordered map grows
    logarithmically. A release-all after 64 fresh admissions is
    debug-clean and allocation-free (the review's HIGH regression:
    the first reserve covered one release per admission, not one per
    live slot). Generation exhaustion retires the slot;
    foreign, unknown, stale, and double releases are distinct typed
    refusals. Handles are transient, non-serialized capabilities. Evidence:
    `cargo test --locked -p engine-animation --lib
    fa08_churn_k_slope_bounded_slots_and_lookup -- --nocapture
    --test-threads=1` (exit 0; base 64766cfb, candidate = this branch's
    head, raw tables in the lane evidence directory).
- **FA-19.** Seek into sorted disjoint visible spans separately for every
  material, retaining support for unsorted material tables. The exhaustive
  oracle compares every ordered draw range.
- **FA-26/27.** Dormancy uses the same eviction transition as deactivation.
  The score folds the ordered classification map. A derived ordered candidate
  index also keeps the public listing independent of unrelated history.
  A mixed-phase differential test reconstructs both from canonical records.
- **FA-02.** A verdict alone is insufficient. Check process labels, require
  the runner's success verdict, compare raw oracle bytes or the runner's
  selected logical lines and exclude defective routes from protocol coverage.
  Empty input and stale-success controls run alongside valid examples.
- **Resource admission.** Host and guest memory/table creation share admission
  before mutating the store. Host callers must handle the fallible API. A
  grayed-out or silently truncated resource would change execution semantics.

### Windows release measurements

The command below exited 0. Times are nanoseconds. Empty-candidate scores use
1,024 evaluations per sample to avoid timer-resolution artifacts. Scene times
exclude mandatory cold validation. The exhaustive culling column times only
intersections. The candidate column includes visibility planning.

```text
cargo test --locked --release -p engine-core -p engine-slice -p engine-renderer -p engine-animation --lib -- verified_projection reputation_cost_ alternating_visibility editor_layout_reuses the_crate_is_a_separate_box released_skeletons --nocapture --test-threads=1
```

| Workload | Median | p99 | Reference median / p99 |
|---|---:|---:|---:|
| Scene, 0 unrelated revisions | 6,200 | 10,900 | 19,000 / 19,300 |
| Scene, 16 | 6,500 | 10,800 | 124,900 / 130,200 |
| Scene, 256 | 5,000 | 10,700 | 1,302,700 / 1,723,300 |
| Alternating visibility, 64 materials | 600 | 800 | 1,400 / 1,700 |
| Alternating visibility, 256 | 3,200 | 3,300 | 23,400 / 26,900 |
| Alternating visibility, 1,024 | 15,300 | 18,900 | 341,300 / 404,100 |
| Reputation, 0 / 64 / 1,024 / 4,096 unrelated records | 3,000 | 3,100 | Canonical scan checked separately |
| Editor 780×460 | 4,000 | 6,100 | Cold and warm vertex bytes equal |
| Compact 560×320 | 3,600 | 3,900 | Cold and warm vertex bytes equal |
| Compact selected | 4,100 | 4,300 | Cold and warm vertex bytes equal |
| Retained gizmo | 200 | 200 | 300 / 300 |

The three scene inputs required 4, 20 and 260 validated records respectively.
All 101 samples per size re-encoded to the original bytes. The culling test
compares 128 samples per size. The editor, compact, compact selected, home,
import-error and paused views each allocated zero times over 256 warmed builds.
Gizmo allocations were 256 fresh and zero retained. Arena occupancy returned to
zero after 1, 64, 1,024 and 4,096 release cycles. Slot counts alone cannot
establish a process high-water mark.

### Reproduction and CI counts

The following checks exited 0 on the implementation sources. Git Bash ran the
shell gates. On Windows set `CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu` for
the Linux-only dependency census. It returned 7/7/0/45/55. The native Windows
census exits 1 against those Linux pins because the build graph also resolves
`windows-link` (46). This is why CI runs that gate on Linux.

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked -p engine-slice --no-default-features --lib --bins -- -D warnings
cargo clippy --locked -p engine-slice --no-default-features --features sqlite --all-targets -- -D warnings
cargo clippy --locked -p engine-slice --no-default-features --features presentation --lib --bins -- -D warnings
cargo test --locked -p engine-wasm
cargo test --locked -p engine-slice --lib -- app:: --test-threads=4
cargo metadata --locked --offline --no-deps --format-version 1
python -X utf8 scripts/test-perf-double-run.py
bash scripts/ci-count-gate-selftest.sh
CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu bash scripts/dep-census.sh
```

Editor tests reported 270 passed and 3 ignored. Each of the following commands
ran twice with identical stdout and exit 0. The fingerprints were
`6504123a47cab66f` and `937bd3b6f56f07e0`. The save length was 1,209 and
the FNV was `c6c1b46c7d21843b`.

```text
cargo run --locked -q -p engine-slice -- --fingerprint-selftest
cargo run --locked -q -p engine-slice -- --save-selftest
```

The Windows commands in `.github/workflows/engine-ci.yml` measured
757/2/25 for core, animation and shell combined, 450/0/9 for the renderer
in both profiles and 872/53/61 for heavy g1 (passed/ignored/result lines).
All exited 0. The three additional core/animation tests, one renderer test
and six g1 tests have no OS restriction. The Linux g1 projection is 875 and
Darwin core without shell is 686. CI verifies those projections. The Wasm
battery adds one host-limit case. No ignored count, result-line pin,
manifest count, save pin or fingerprint was relaxed.

An additional `cargo clippy -p engine-slice --no-default-features --all-targets -- -D warnings`
probe exited 101 because replay_fixture, cli_corpus and pp_b3_rotation import
SQLite-only modules. The supported local-only library and binary checks above
remain separate. No tests were disabled to make that probe pass.

The in-progress workspace run (`cargo test --locked --workspace --features engine-slice/crash-test-seams,engine-slice/test-support --no-fail-fast`) exited
101. A concurrent normal build replaced the shared executable and the
late-window child reported that the park hook was unavailable. The complete
target ran separately with `cargo test --locked -p engine-slice --features engine-slice/crash-test-seams,engine-slice/test-support --test s6_soak`, exit 0, 34 passed.
Keep differently featured binary builds out of a running integration suite.

## FA-07 latest-scene locator (2026-12-12, PR #257, base `64766cfb`; remediated same day per the first review's REQUEST-CHANGES)

The [ten priorities](#ten-priorities) FA-07 ruling moved the latest-document
selection onto the mandatory verified cold walk and recorded the remainder:
"The cold integrity walk still depends on chain length." This decision lands
the plan §3 locator for the lookup the foundation audit isolated ("document
lookup, isolated from runtime and undo recovery"), without touching the
ruling's law — the open write path's mandatory walk still visits all required
records.

Measured first at base `64766cfb`: the lookup path read **K+3 / K+4 / K+5**
records at 0/16/256 unrelated revisions (runtime-only legacy root / v2 born
document / v1 migrated head) against the audited **1/17/257**. The RED witness
measured `[4, 20, 260]` and failed at base.

**The first design and why it was refused.** A persisted advisory meta row
naming (proven head, newest scene record, content commitment) served the
lookup under a head-equality check. The first review's adversarial pass
proved the trust theorem incomplete: the row's *recency* and *chain-membership*
claims have no bounded re-verification, so a forged row naming a prior
revision (or an orphan family-keyed row) served stale bytes as latest —
demonstrated RED at the pre-remediation head; the unwalked read-only open
served through corruptions the verified walk refuses; and the unfounded
absence probe read the denormalized key column, which the engine's own
`RecordIdemSuppressed` corpus shows can diverge from the canonical bytes.
Correctness outranks speed: **an optimization that cannot prove behavioral
equivalence with the slower path does not land.**

**The remediated design — the session's walk-proven anchor.** The flat path
holds, in the open service, exactly what the system already mandates: the
facts the open's OWN verified walk established (the walk's selection — the
newest scene-family record — under the head it verified) plus the
authority-row copy that walk validated, re-established by every accepted
append from its own receipt. `load_document` serves from those facts only
when the store's observed head row still equals the proven head (the
single-writer append contract moves `meta.head` only inside committed
transactions, and the crossing holds the journal lock while the service is
open, so equality means the chain is exactly the one the walk verified) and
the authority row still matches the validated copy; it then re-reads and
hash-verifies the head record, the named scene record (key, single content
reference) and the content object — the served bytes come from disk, so the
audit still observes the durable truth independently of the writer's
in-memory document. Any drift or failed re-verification — a foreign or
uncertain append, a tampered authority row, a corrupt head or named record —
degrades to the mandatory verified walk, which remains exactly the
pre-locator lookup for every chain ever written, refusing everything the
verified opens refuse. The advisory row, its write path, and the absence
probe are **deleted, not hardened**: nothing a disk writer could forge in
isolation is consumed.

**The disclosed residual, precisely:** a mid-session corruption of records
the flat path does not re-read (rows below an unchanged head, written by a
process bypassing both the journal lock and SQLite's write serialization) is
not observed by that lookup — it can never yield wrong served bytes (the
served record and content are hash-verified against the walk-proven facts,
and an unchanged head means no newer scene record can legally exist), and
the next walked boundary (any open, any append's validation, or the fallback)
refuses the corrupt store.

**The unfounded form never serves flat:** an absence claim has no bounded
sound re-verification at all (only reading every record's canonical bytes
proves it), so a chain with no scene revision always takes the walked
fallback — the legacy runtime-only root keeps the base cost, never an
unsound shortcut.

**Measured acceptance (the K-slope batteries, the medium's own counters):**
the anchored lookup reads a **constant at most 2 records** (the head record
and the named scene record — 1 when the scene record IS the head, the
post-save shape), never growing with unrelated history, with byte-identical
authored documents at every K; the fallback walk's honest slope (+1 per
unrelated record) is separately pinned; the publication cost is zero
additional record reads; an uncertain append reconciles through the head
drift (installed → the walk serves the new revision; not installed → the
facts remain the proven truth — pinned by the existing commit-window
battery). The full-open cost is unchanged by design (the cold walk is the
validation law) — the measured context finding (the runtime crossing
recovery owns ~15 of the 16 per-record reads in a full fresh open) is
recorded for a future lane, out of FA-07's scope.

**Alternatives rejected:** a stop-the-walk checkpoint (the cursor's
key/reachability universe needs cumulative re-serialization per checkpoint —
the checkpoint design's own rejection); a SQL latest-row query (the ruled-out
orphan hazard); hardening the advisory row (no bounded proof exists for
recency or membership — the review's demonstration); caching the document in
the open service without disk re-reads (the audit path must observe the
durable bytes).

## FA-07X crossing-recovery session index (2026-12-14, PR pending, base `45d01f24`)

The FA-07 decision's recorded residual — "the measured context finding (the
runtime crossing recovery owns ~15 of the 16 per-record reads in a full fresh
open) is recorded for a future lane" — is this lane. The crossing session
recovery (`SessionCrossing::recover_at`, the service open's runtime half) was
measured first at base `45d01f24` with the FA-07 lane's own instrumented-export
method (per-phase record-read counters at the real read seams; evidence
`~/.local/state/opencode/fa07x-evidence/`): the recovery read **15 records per
unrelated revision** — four separately-opened media each running the mandatory
cold walk (the audit's read-only open plus three opens whose walk facts were
discarded), the snapshot descent (+1K), `founding_identity_medium` twice (+2K
each, the current+parent double-read), `find_installed_journal_root_binding`
twice (+2K each), and the verifier's own `walk_chain` (+2K). Reconcile was
already flat. The RED slope witness (a counting `MediumSource` around the real
SQLite store) pinned `opens [3,3,3]`, derivation reads `[34, 210, 2850]` at
K=0/16/256, exit 101.

**The design — the FA-07 trust theorem applied to the crossing.** One opened
medium, one mandatory walk, an index established at open, every consumer
re-verifying what it serves, the pre-index derivations as the fail-closed
fallback. `WalkIndex` (engine-persist, a READ surface) holds the facts one
verified cold walk established — the cursor facts (head, epoch, founding,
authority, campaign) plus every content-bearing revision in walk order
(newest-first) plus the founding record. Session memory only (the charter's
load-bearing constraint: no persistence format changes, nothing persisted,
nothing forged, nothing trusted across processes); its size is bounded by the
campaign's own content-bearing records — strictly smaller than the whole-chain
`Vec<(Hash, RevisionRecord)>` the verifier's walk already materialized.
`MediumSource::open_indexed` opens one medium together with its index (the
default composes one opened medium plus one collecting walk over the medium's
hash-verifying reads — the provider-generic and test-fake form); the SQLite
campaign database overrides it so the collector rides the open's OWN mandatory
cold walk (zero additional reads — the one walk the ten-priority FA-07 ruling
already sanctions for every write-path open). The recovery consumes the index:
the newest session snapshot is selected from the walked content-bearing
revisions (the descent's own newest-first candidate sequence, each record
re-read with its content commitment confirmed, each object read and
hash-verified); the founding IS the walk's cursor founding (exactly
`founding_identity_medium`'s product); the installed binding IS the index's
keyed record (the deterministic key of this founding — at most one, the walk
refuses duplicate keys), re-read and strictly decoded; the verifier's
confirmed-evidence collection (`CommitVerifier::open_indexed`) iterates the
indexed revisions in the walked chain's own oldest-first order with the same
per-reference verified classifications, batch decodes, cold-ledger boundary
detection, and exact-provenance conflict refusals. The runtime open's audit
read-only medium is gone — the campaign name comes from the same walk's
cursor, still an independent input the join re-verifies against the founding
record's own re-read bytes (the campaign-mismatch refusal surface is
preserved), and the existing-only indexed open keeps the audit's
missing-database refusal door.

**The fail-closed law.** Every flat consumer guards the head first (the FA-07
anchor's theorem: the index is valid only under the head the walk verified —
a foreign or uncertain append moves `meta.head`) and re-verifies exactly what
it serves; any drift or failed re-verification runs the pre-index derivation,
which IS the former behavior for every chain ever written. The first review
round (REQUEST-CHANGES, 1 HIGH + 2 MEDIUM + 1 LOW — the indexed/fallback
equivalence class) tightened four guards, each RED-first at the pre-fix
source: **(1) the gap latch** — the walk crosses authenticated skip jumps
while the pre-index descent follows RAW PARENTS and refuses at a missing
parent, so `IndexedRevision::gap_above` (the collector detects a jump as the
mismatch between the previous record's parent and the next visited record)
latches in the selection: a session snapshot at or below a gap is never
served flat — the descent refuses exactly where the parent chain refuses;
**(2) the boundary scan scans EVERY directory of the boundary record** —
last-wins and the conflicting-founding refusal, exactly the verifier walk's
own descent; **(3) the join-time head guard** — the pre-fix join re-derived
the founding and the binding after the journal open, so a drift in that
window re-derives both at the join; **(4) the founding drift fallback** — a
stale-unfounded index over a since-founded chain re-derives the founding
from the current chain instead of refusing "unfounded". The disclosed
residual is the FA-07 locator's own class: a mid-recovery corruption of
record rows below an unchanged head (bypassing SQLite's write serialization)
is not re-read — it can never yield wrong served bytes (every served record
and object is re-read and hash-verified against walk-proven commitments) and
the next walked boundary refuses. Rejected alternatives: the service-level
one-walk merge (touching the FA-07 locator's facts capture and the
writer/crossing medium ownership for the second K — recorded for a possible
follow-up); halving the descents' parent-presence double-reads (still O(K),
changes the gap-race window); a persisted index row (the FA-07 first design's
refused forgeable advisory row — and a format change the charter forbids).

**Measured acceptance.** The slope witness turns green: the recovery opens
exactly ONE medium (`opens [1,1,1]` at K=0/16/256) and its derivation reads
beyond the one mandatory walk are the constant **[4, 4, 4]**; the recovered
session serializes byte-identically at every K (88,776 bytes at 0/16/256
unrelated). The drift battery pins the fallback law end-to-end: a stale index
built before a rogue append carrying a NEWER session snapshot never serves
stale facts — the drift guards fire, the derivations run, and the recovery
serves the rogue append's newest snapshot, bit-identical to a fresh indexed
recovery. The end-to-end instrumented open (the FA-07 lane's own fixture
method, scratch export only): the v2 cold open drops from **54+16K to 12+2K**
records (4150 → 524 at K=256; the warm open 4166 → 527), the recovery's own
phases flat at every K (snapshot 2, journal decode 1, crossing open 1,
reconcile 0) with its one remaining K the single mandatory indexed walk — the
same sanctioned class as the service writer's own open walk — and the
same-authored-bytes pins hold for all three scenarios (v2, legacy
runtime-only, v1 migrated). The FA-07 acceptance suite passes unchanged
(byte-identical authored documents at every K; the locator's own flat path
untouched).



## Editor preview budget

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-EDITOR-PREVIEW-BUDGET.md)

The editor limits the reference room and expanded imported triangles to 64 MiB
of CPU vertex data (2,097,152 32-byte lit vertices). An indexed mesh counts by its
index stream length because the current editor expands it into vertex order.
The check runs before storing a new import or appending its reference. The
same check and a fallible reservation guard composition when opening existing
projects. A preview that cannot compose displays the room and editable crate
with the refusal in the editor. Its saved references remain available for
recovery.

A per-file limit alone permits multiple individually valid meshes, or a compact
index stream, to overrun the expanded preview. A persistence-level cap would
couple the authored document format to the current renderer-facing layout.
The editor uses the same 64 MiB scale as the existing single-source limit and
applies it to the expanded vertex buffer. Individual asset sources retain
their own admission rules. Import uses the last verified preview's vertex
count when available. When opening a project without a current preview, it
sizes the admitted sources under their recorded identities. Reimporting the
same identity consumes its size only once, including when restoring a
missing stored copy. Composition still verifies and decodes stored assets.
The cap concerns one CPU preview vertex buffer. The importer, temporary
copies during scene replacement, other scene tables, and GPU residency have
their own costs.

### Verification

Implementation commit `b53222419116f3894ebb366885fe630dfbf16762`, tree
`c29d8ebf606bc934e6ead6dbde5498f15cbf4a87`.

The editor battery exercises hard refusal before asset publication with a
warm and cold preview, exact-limit acceptance, same-identity reimport, and
byte-preserving expansion of the indexed sample mesh. The project-switch
case keeps an earlier scene resident and verifies that a project with a
missing asset submits the room. It also covers a corrupt asset, retries and
successful healing.

`cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets
-- -D warnings`, `bash scripts/ci-count-gate-selftest.sh`, and
`bash scripts/ci-docs-gate.sh` each exited 0 on Windows. The CI filter
self-test removes the vendor path from each event separately and verifies
that both omissions are caught.

The two Windows heavy g1 test commands in [engine-ci.yml](../../.github/workflows/engine-ci.yml)
exited 0 and reported 866 passed, 53 ignored, and 61 result summaries,
matching the workflow's count gate. The targeted
`cargo test --locked -p engine-slice --test cli_corpus --test sample_alpha --test replay_fixture`
also exited 0 with 39 passing tests. The
`cargo test --locked -p engine-shell --test input_dispatch` command exited 0
with 18 passing tests.

#### Crate gizmo rebuilds

`cargo test --locked -p engine-slice --lib the_crate_is_a_separate_box_at_its_authored_translation -- --nocapture --test-threads=1`
exited 0 on Windows in the debug test profile at the same tree. Both routes
emitted identical vertex bytes at all 256 translations. The retained path
also reused its allocation after the gizmo was hidden and shown again.

| Crate gizmo route | Allocations across 256 rebuilds | Median | p99 |
| --- | ---: | ---: | ---: |
| Fresh buffer | 256 | 800 ns | 800 ns |
| Retained buffer | 0 | 600 ns | 600 ns |

## M4 journal undo

The recovery semantics below still apply. The session writer now serves
the bounded recovery walk at open. Independent audits retain a separate reader.

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-M4-journal-as-undo.md)

Status: **LANE-RECORDED, proceeding on the recorded choice** (the
standing directive: a genuine trade is recorded with its
OWNER-RATIFICATION basis and the queue never blocks). Lane m4b,
branch `ee/m4-undo`, base `3bc8858`.

### The owner's ratified decision this implements (M4M5 chain directive §1b, VERBATIM)

> "(b) Journal-as-undo — OWNER-RATIFIED: undo entries are INVERSE
> TRANSACTIONS through the existing commit pipeline (Project's
> versioned authored-scene revisions) — no new durability surface,
> no second journal, no rebuild-by-replay. The M3 in-memory op-log
> is the adapter's input shape; M4's replay fixture is the second
> consumer that earns the abstraction (AGENTS.md priority 8). Once
> landed and proven (undo across a restart in the exit
> demonstration), project-level undo may be advertised; not
> before."

The constraints that follow from it (also owner-ratified): NO new
durability surface, NO second journal, NO rebuild-by-replay (state
comes from the head via the normal load path — the walk recovers
HISTORY, never re-executes it), and NO new format/public-API
commitment (the recovery uses only stored shapes that exist at the
base tree).

### The recorded choice (what landed)

1. **The journaled transactions.** An undo commits the op's
   BEFORE-value through `Project::move_object` (the one append
   path every save drives); a redo re-commits the AFTER-value. No
   new write path. The pipeline's own no-op rule carries the
   honest boundary: the inverse of an edit that was never journaled
   forward appends NOTHING (the value already matches the durable
   head), so nothing survives for it — witnessed
   (`an_unjournaled_undo_leaves_no_history_to_survive`).

2. **The recovery walk.** At project open, the scene-family
   revision chain (the same family filter `scene::load` walks, read
   head→parent through the read-only medium) is decoded and its
   CONSECUTIVE contents diffed into before/after pairs — `SceneOp`'s
   exact shape — bounded by `OP_HISTORY_DEPTH` (the newest 128
   pairs retained; the oldest falls off, the op-stack's own
   eviction semantics). The walk reads at most cap+1 scene
   revisions plus the non-scene records interleaved among them —
   bounded in history (priority 3), witnessed
   (`the_recovery_is_bounded_by_the_op_history_cap`).

3. **The recovered history lives BESIDE the op-stack, not in it.**
   The tail is held by the adapter (`app/journal.rs`) from open to
   close; the `OpStack` stays the in-session minting surface born
   empty at open (the m3e exit demonstration's own assertions —
   `ops.depth() == 0` after reopen, `!can_undo && !can_redo` — stay
   green UNMODIFIED). The screen's undo consults the stack first
   (the newest, in-session history), then the tail; a served pair
   LEAVES the tail for the op-stack's redo branch
   (`OpStack::offer_redo`), so redo re-applies it through the
   ordinary pop and a new edit kills it under the owner's one
   redo-clear rule.

4. **Snapshot semantics, no mid-session re-walk.** The walk runs
   ONCE at open. The journaled transactions this session appends
   extend the chain ABOVE the recovered pairs and never re-enter
   the walk — the undo's own inverse append can never be misread as
   fresh history.

5. **The walk's honest bound.** A record the walk cannot read or
   decode ENDS the recoverable history there (the readable prefix
   is what the tail holds) — the journal owns what it can prove;
   the authoring surface is `scene::load`'s own contract and is
   unaffected. Unreachable in practice on an intact store (the
   head the walk starts from is the record `load` just decoded);
   documented, not surfaced — the bounded-recovery default
   `scene::load` itself set with the scaffold-era projects.

### The alternatives considered

- **Recovery INTO the op-stack at open** (commit the recovered
  pairs via `OpStack::commit`): REJECTED — it breaks the m3e exit
  demonstration's reopen assertions (`ops.depth() == 0`,
  `!ops.can_undo()`) which the M4 mandate keeps green UNMODIFIED.
  The m3e witness pins the owner's M3 ruling that the in-memory
  STACK dies at close; §1b supersedes the SURVIVAL claim, not the
  stack's own contract. The beside-the-stack shape satisfies both
  rulings simultaneously.
- **A lazy walk on demand** (diff the chain when the undo gesture
  finds the stack empty): REJECTED — after an undo appends its
  inverse, a re-walk from the new head would read the session's
  own inverse appends as fresh history (undo-of-undo misread as
  undo). The eager snapshot needs no position tracking and no
  re-entrancy reasoning.
- **Position derivation at reopen** (reconstruct the m3e
  session's undo/redo CURSOR from the head's position in the
  chain — e.g. a trailing inverse pair re-offered as redo): REJECTED
  — it re-derives the closed session's transient branch state from
  durable bytes the journal never committed to holding (the
  in-memory branch was never a durability contract). The journal's
  transitions recover as a linear, all-applied history; the
  reopened author walks back from the head, which is exactly what
  the exit demonstration's legs exercise.
- **The combined depth cap** (stack 128 + tail 128 = at most 256
  offerable): each surface is bounded at `OP_HISTORY_DEPTH`
  individually; shrinking the tail as the stack grows was
  considered and rejected (the tail is a snapshot of the journal's
  already-recoverable history; trimming it discards reachable
  states to chase a constant). The offer stays bounded — the
  priority-3 law is the bound, not the constant.
- **Duplicating `SceneObject::decode` in the adapter**: REJECTED —
  two decoders for one format is the determinism pillar's enemy.
  The one-word `pub(super)` visibility widening on
  `scene.rs`'s existing `decode` (and `SCENE_FAMILY`) is the
  minimal unavoidable companion, flagged in the lane report per
  the m3e app.rs-declaration precedent.

### The dirty-flag interplay (recorded, not a trade)

The M3 flag derives from working-vs-last-SAVE-gesture
(`EditMachine::mark_saved`), and the m3e witness itself asserts
dirty after a redo in a state the journaled forward has already
made durable — so the journaled undo/redo deliberately do NOT
touch `machine.saved`. After a journaled undo the flag reads dirty
until the next Save gesture, which then appends nothing (the state
is already durable) and clears it: conservative by the flag's own
M3 definition ("a committed edit the save has not written" — the
write gesture, not the journal append), never a false negative.

### The second consumer (priority 8, the §1b clause)

The op-shape's consumers: the op-stack (the minter), the adapter
(the journal tail's pairs recover INTO the shape). The m4c replay
fixture (landed beside this lane as `tests/replay_fixture.rs`)
consumes the scripting surface; the shape's serialization to a
replay record remains the m4c/m4M5 territory — this lane adds no
format commitment (the walk consumes only stored shapes).

### The presentation gating (the considered choice + the owner's 2026-12-02 ruling, queued)

As landed (m3e/m4b), the adapter and its ops surface ride the
`presentation` feature gate (`app.rs`'s `#[cfg(feature =
"presentation")] mod journal; mod ops;`): they were authored as
hub-screen-tier consumers, and the gate was the E10-era default
for everything under `app/` that the headless composition did not
yet name. The content itself is pure CPU over engine-persist +
scene — the `play.rs` always-compiled class — so the gating is a
placement artifact of the landing order, not a capability
boundary.

THE OWNER'S RULING (2026-12-02, OWNER-RATIFIED — the owner
reviewed the overnight-chain audit and ruled "I agree with both";
the verbatim record lives in the campaign logs,
`OWNER-DIRECTIVE-2026-12-02-audit-rulings.md`): un-gate
`app/journal.rs` and `app/ops.rs` in a POST-ALPHA CLEANUP LANE,
queued not dispatched (the `play.rs` class), while
`inspector`/`outliner`/`hub` stay screen-tier gated; the E10
headless gate re-pins from measured actuals at that lane. Nothing
changes in this record's own semantics — the queue entry is the
whole disposition.

Recorded alongside, UNCHANGED (the audit-named asymmetry): the
commit-side eviction is capped — the journal-recovered tail
retains the newest `OP_HISTORY_DEPTH` (128) pairs, the oldest
falling off — while the redo-side offer combines the stack and
the tail for at most 256 offerable pairs (the alternatives'
combined-cap bullet below records why each surface is bounded
individually). The asymmetry stands as landed; any reconciliation
of the two caps is the post-alpha cleanup lane's or the owner's
call, never a silent change.

## R2 scene document

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/designs/R2-D0-scene-document-contract.md)

### 2. SCHEMA — the authored document, field by field

**PROPOSED (owner-ratification pending).** The v2 authored document is a
versioned `SceneDocument`: a canonically ordered object collection plus the
asset-reference data, replacing the overload of `SceneObject` as the saved
unit (§7.2 `:606` names this shape as the likely one; the container choice
follows the wire, §4).

#### 2.1 The wire form

| # | Field | Wire form | Admission rule (decode) |
|---|---|---|---|
| 1 | document domain | length-prefixed tag `postrust/editor-scene/2` | `read_domain` gate — any other tag refuses `Domain` |
| 2 | schema version | `u32` = 2 | must equal 2 — refuses `Version { observed, supported }` (the root-binding dual gate, `ledger.rs:1160`–`:1165`) |
| 3 | id watermark | `u64` `next_id` | every object id `< next_id` (see §3.1) |
| 4 | object count | `u64` | `read_count(MAX_DOCUMENT_OBJECTS, …)` + remaining-bytes bound (§7) |
| 5 | objects | ×count | **strictly ascending by id** — one comparison enforces order and no-duplicate (the v1 reference rule lifted one level, `scene.rs:146`–`:148`); per object: |
| 5a | object domain | tag `postrust/editor-scene/1` | the v1 tag **verbatim** — the embed property (§5.3) |
| 5b | id | `u64` | nonzero, unique, ascending |
| 5c | name | length-prefixed string | ≤ 256 bytes, nonblank after trim (v1 `:155`, `:197`) |
| 5d | translation | 3 × `u32` (f32 bits) | finite (v1 `:197`) |
| 5e | asset section | **only if ≥ 1 reference** | tag `postrust/editor-scene/assets/1`, count ≤ 4096, per reference the `u64` kind discriminant (only 0 defined; `SaveError::Enum` otherwise) + 32 identity bytes, strictly ascending by hash, never empty (v1 `:126`–`:133`, `:161`–`:165`) |
| 6 | end | — | `finish()`: trailing bytes refuse `Trailing` |

All integers little-endian `u64`/`u32` through the house `Encoder`/`Decoder`
(`wire.rs`); every length/count is bounded before any allocation trusts it
(`wire.rs:283`–`:312`). [predict] A one-object assetless v2 document is
51 header bytes + the exact 64-byte v1 object = **115 bytes** (§5.5 pins it).

#### 2.2 The Rust surface

- `SceneDocument` is a **value type**: it exposes decode/encode and read-only
  views; edits produce a new document value through the D2 service. This
  satisfies §7.2's `:615` requirement — **the runtime never receives mutable
  access to the authored document** — by construction rather than by
  convention. The derived play instance is owned data produced by the
  service's `derive` (§8 D2).
- The **asset table** (§7.2 `:606`) is the *derived* deduplicated union of
  the per-object reference sets, computed at decode, bounded by
  `MAX_DOCUMENT_ASSETS` (§7). The wire carries per-object references only —
  one canonical form, no table-vs-refs consistency field to validate (the
  explicit-table alternative is OD-2).
- `SceneObject` remains the per-object value; its v1 encoder/decoder is
  reused as the per-object form **split into parse-without-finish and the
  document-level finish** — one parse implementation, two callers, preserving
  the "one decoder for one format" law (`scene.rs:137`–`:140`).

---

### 3. IDENTITY

#### 3.1 Object identity — allocation and reuse [PROPOSED]

- Ids are positive `u64`s, unique within a revision, allocated by the edit
  service as `next_id` then `next_id += 1`.
- `next_id` is **persisted in the document** (field 3): O(1) allocation, no
  history scan (costs must stay flat in history — AGENTS.md priority 3), and
  **never-reuse by construction**: deleting the highest-id object does not
  lower the watermark, so a later create cannot collide with an object an
  undo may restore (the selection/outliner stability D3 depends on).
- Per-revision decode invariant: every object id `< next_id`. Lineage
  invariant (journal-enforced, not per-revision decodable): `next_id` never
  decreases across the revision chain — a decreasing watermark is a
  noncanonical lineage, refused at the service boundary, never repaired.
- The v1 born object (id 1) migrates to `next_id = 2` (§5.6).
- The alternative (derive `max+1` at encode, no field) is OD-3.

#### 3.2 The root binding — reconciled with the ledger's semantics

The document **carries no location identity of its own**. Location is owned
by exactly one record: the canonical journal-root binding
(`engine-persist/journal-root/1`, `ledger.rs:1121`–`:1122`) — the
owner-ratified Option A contract: ONE authoritative binding per newly bound
campaign, strictly versioned, deterministic, **write-once**
(`:1100`–`:1118`); installable only through the trusted in-crate admission,
with the generic append refusing the whole binding family
(`journal-root/generic-append-refused`, `:1224`–`:1233`); root id a stable
nonzero identity distinct from the filesystem path; the location descriptor
the normalized absolute path, and **a relocated root is a contradictory
binding, never a silent rebind** (`:1191`–`:1192`).

Consequences this contract adopts:

1. A scene document's identity is `(the root binding's lineage, the
   revision's content hash)` — nothing else. The document never duplicates
   founding/root/location data (single source of truth; a second location
   field would create exactly the contradictory-binding class the ledger
   refuses).
2. Relocating a project directory is the **root binding's** refusal path,
   not a document concern; the document contract adds no relocation
   semantics and must not soften the ledger's.
3. Revision identity is the idempotency-key law already in force: the key is
   domain bytes + `0x00` + parent + content hash (`scene.rs:247`–`:250`) —
   v2 mints the same shape with the `/2` domain string. The family prefix
   `postrust/editor-scene/` is UNCHANGED, so `load`'s filter
   (`scene.rs:216`) and the M4 undo adapter's filter (`battery.rs:283`) keep
   matching both versions.

#### 3.3 Asset references — ownership and retention [PROPOSED]

- Ownership: a reference is **content identity + admitted pipeline**
  (`AssetRef`, `scene.rs:71`–`:86`) — the store's own SHA-256, reused, never
  re-derived. The document owns *references*; the store owns *bytes*; the
  renderer owns *admission* (the importer carries the renderer's admission
  message verbatim, `gltf.rs:206`–`:209`, `:244`–`:246` — D2/D3 keep that
  separation).
- The retention floor is today's law, kept verbatim: an unreferenced-in-head
  asset file is **not deleted** (history revisions may still reference it);
  a missing file refuses `Missing` at read with the project usable; a
   corrupt file refuses `Corrupt`, never repaired, never deleted
  (`assets.rs:56`–`:62`, `:250`–`:270`).
- **No garbage collection in D1** (OD-7): "referenced = alive" with the
  files-never-deleted floor. A bounded sweep is a separate owner decision —
  it touches destructive persistence policy, the same class as the
  unratified CD-11 items (F-23), and does not ride a data-model lane.
- Journal flatness is preserved by construction: asset bytes never enter
  scene content (`scene.rs:77`–`:79`; `assets.rs:63`–`:67`); a revision's
  content object is metadata-sized — [predict] ~115 bytes for the born
  document, ~59–100 bytes per additional object, bounded by §7's ceilings.

#### 3.4 Project / document / runtime / preference boundaries

| Boundary | Owns | Today's truth at the base |
|---|---|---|
| **project** | the directory: journal (`store.db`), the `assets/` store, the preferences file | `Project::create/open/close` (`app.rs:75`, `:115`, `:186`); `asset_path` (`assets.rs:149`–`:151`) |
| **document** | the authored scene revision chain: `SceneDocument` revisions + their content objects | `scene::save/load` (`scene.rs:233`, `:209`) — currently one object per revision |
| **runtime** | the derived play instance + campaign machinery (spine, director, crossing) | held *inside* `Project` (`app.rs:67`–`:70`) — the entanglement D2 separates; the runtime receives no `&mut` document (§2.2) |
| **preference** | shell/editor preferences (recent projects, window state) — never serialized into the document | the hub's preferences surface; no document field touches it |

---

### 4. ORDERING — deterministic bytes

- **Canonical orders**: objects strictly ascending by id; each object's
  references strictly ascending by hash. The encoder emits only the canonical
  order; the decoder **refuses noncanonical order** (§7.2 `:614`) — one
  comparison per collection enforces both order and no-duplicates, the v1
  pattern (`scene.rs:146`–`:148`) lifted to both levels. Re-encoding a
  decoded document is the identity function on bytes.
- **Container vs wire** (§7.2 `:606`): `BTreeMap<id, _>` or a kept-sorted
  `Vec` are both acceptable in-memory shapes because their iteration order
  *is* the canonical wire order; the decision follows the wire/determinism
  requirements, not container fashion. The contract fixes the WIRE; the D1
  lane picks the container that makes the invariant locally provable.
- **Platform determinism**: fixed field order; `f32` bit patterns with the
  finiteness gate excluding NaN payloads (v1 `:197`); no map-iteration-order
  or environment dependence anywhere in the encode path (the store's own
  determinism precedent, `assets.rs:69`–`:72`). Identical logical documents
  encode byte-identically on every platform — the new-byte determinism
  promise of §5.4.
- **Revision determinism**: the idempotency key derives from parent + content
  hash (`scene.rs:247`–`:250`), so the same edit against the same parent is
  idempotent at the journal (the chain's duplicate-key rule).

---

### 5. MIGRATION — from `postrust/editor-scene/1`

#### 5.1 Unknown schema versions

Typed refusal, never a guess: the document version gate refuses
`Version { observed, supported }` (the root-binding form,
`ledger.rs:1160`–`:1165`); an unknown *section* inside a known version
refuses through the base decoder's `Trailing`/`Domain` (the v1
unknown-section law, `scene.rs:26`–`:28`). A future `/3` is a new contract
with its own explicit migration — version bumps are never interpreted
across.

#### 5.2 Never partial accept

Decode is all-or-nothing on the house law: "decoding is fail-closed — none
is silently repaired and none yields a success-shaped value for corrupted
state" (`wire.rs:71`–`:73`). A document that refuses anywhere refuses
whole: no object subset, no "best-effort" table, no field defaults. The
failed-migration **non-destructive** requirement (§7.4 `:644`): the refusing
revision's bytes are untouched, the prior good revision still loads, the
project reopens usable — the `Missing`/`Corrupt` discipline's shape
(`assets.rs:56`–`:62`).

#### 5.3 The exact old-byte compatibility promise [PROPOSED]

1. Every existing `postrust/editor-scene/1` revision **remains decodable
   forever** — the v1 decoder is retained, not replaced (§7.2 `:610`).
2. **No existing revision's bytes are ever rewritten** — the journal is
   append-only; migration never rewrites history.
3. **The per-object encoding inside a v2 document is byte-identical to the
   v1 encoding of the same object** (field order, section rules, tags
   verbatim — §2.1 rows 5a–5e). This is where §7.2's `:611` "assetless old
   content remains byte-identical" bites: the assetless object form stays
   byte-identical to the pre-asset form exactly as §1d established
   (`scene.rs:93`–`:94`), now inside the document.
4. A one-object assetless v2 document encodes as the v2 header + **the exact
   v1 bytes of that object** — [predict] 51 + 64 = 115 bytes for the born
   document. The document-level content hash necessarily differs from v1's
   (the header is new bytes): a v2 save is a NEW revision, honestly stated;
   the v1 born/moved pins remain the object-level witnesses inside it.
5. A v2 revision carrying N objects decodes the object stream with the same
   per-object parse the v1 decoder uses — a v1 reader meeting a v2 body
   decodes the first object and refuses the rest as `Trailing`: fail-closed,
   never partial (§5.2).

#### 5.4 New-byte determinism

Identical logical documents → identical bytes on every platform (§4); every
revision's content hash derives only from those bytes; the idempotency key
from parent + hash. Golden fixtures pin the forms (§5.5) and the D1 gates
re-encode decoded fixtures and byte-compare (the round-trip identity).

#### 5.5 Golden witnesses

- **Existing (v1, [measured])**: `PINNED_BASE_BORN_FORM`,
  `PINNED_BASE_MOVED_FORM`, `PINNED_BASE_BORN_HASH`
  (`assets.rs:292`–`:325`) — unchanged, still the v1 witnesses.
- **New (v2, to be [measured] by D1)**: the born-document bytes (the
  115-byte form above, containing the pinned 64-byte v1 born form
  **verbatim at a fixed offset** — the embed witness, the strongest form of
  promise 3); the moved-document bytes; the migrated v1→v2 round-trip; and
  the **refusal corpus**: unknown version (both gates), noncanonical order
  (descending/duplicate ids; descending/duplicate hashes), excessive counts
  (objects, per-object assets, table union), non-finite translation, blank
  name, zero id, id ≥ `next_id`, empty asset section, trailing bytes.
- Each corpus entry is a RED-able test (the house teeth discipline): the D1
  lane writes the refusals as failing tests against the unmodified base
  first.

#### 5.6 Upgrade-on-next-save [PROPOSED]

A v1 project opened after D1 loads through the v1 decoder; its **next save**
mints a v2 revision (watermark initialized to `max(id)+1`, i.e. 2 for the
born crate). The journal now holds both forms under the one family prefix;
`load` and the M4 recovery walk decode each record by **its own** domain tag
— two formats, two decoders, one walk (the `:137`–`:140` law). No dual-write
window, no rewrite pass (the alternative is OD-8).

---

### 6. DURABILITY — interruption, recovery, undo, redo, conflict

- **Interruption**: a save is one atomic journal append of one content
  object with a deterministic idempotency key (`scene.rs:246`–`:258`) —
  v2 inherits the transaction shape verbatim. An interrupted save leaves the
  chain at the parent revision; an uncertain outcome is reported honestly
  (`Unknown` → "Reopen the project to recover it", `:264`–`:266`) — never
  guessed, never silently retried.
- **Recovery**: reopen-and-walk — `load` from the head; the M4
  journal-as-undo recovery walk decodes the whole family chain through the
  same seam (`:137`–`:140`; `battery.rs:283`).
- **Undo/redo**: the journal IS the undo log — undo granularity at D2 is
  **the revision** (a saved document state); redo walks the DAG forward.
  Object-level/command-level undo is D3 presentation, not a persistence
  semantic (OD-10).
- **Conflict**: two writers on one parent → `RejectedStaleParent` with the
  reopen message (`:261`–`:263`). The document carries **no merge
  semantics** — the journal's revision DAG is the only conflict authority;
  divergence is resolved by the operator reopening, never by silent merge.
- **Honest durability reporting** is a D2 service obligation (§7.3 `:628`),
  carried as the typed append outcomes above — the service reports
  `Accepted`/`RejectedStaleParent`/`Unknown` as-is.

---

### 7. BOUNDED DECODE — enforced budgets

| Budget | Value [PROPOSED] | Enforcement |
|---|---|---|
| document objects | `MAX_DOCUMENT_OBJECTS = 2^16` | `read_count` at field 4: documented max **and** remaining-bytes bound (`wire.rs:283`–`:312`) |
| name length | 256 bytes (unchanged, v1 `:155`) | `read_str` cap |
| per-object asset references | 4096 (unchanged, `scene.rs:36`) | `read_count` per section |
| document asset table (derived union) | `MAX_DOCUMENT_ASSETS = 2^20` | decode refuses when the union exceeds it (the F-25 ceiling class) |
| reserved bytes | a `max_reserve_bytes` parameter | the T21 form (`npc_world_save.rs:505`–`:522`): every transient charged at requested capacity; **mandatory, no `u64::MAX` default** |

**The F-24 citation, honestly**: `WIRE_MAXIMUM = u64::MAX` at
`npc_world_save.rs:531`–`:534` is **documented-but-unenforced** (register
F-24; CD-14's ruling is "leave open until the v2 anchor lands; then
mandatory"). This contract is a v2-family anchor landing — it therefore
ships its limits **mandatory at its own decode from day one** (the
`read_count` + ceiling + reserve-budget pattern above), and explicitly does
NOT decide CD-14 for the npc-world side (§10). The 2^20 table ceiling
follows the register's F-25 class (fail-closed, typed, watch-item ceilings)
rather than any unenforced convention.

Corrupted length fields are rejected, never reserved (`wire.rs:283`–`:286`);
the decode reserve is charged against `max_reserve_bytes` passed by the D2
composition boundary — the lesson of F-24 applied to the new anchor.

---

### 8. The D1–D3 staircase — gates and evidence per stage

**D1 — the deterministic authored document** (§7.2 `:604`–`:615`). The six
audit requirements, each with its gate:

| §7.2 requirement | Gate / evidence |
|---|---|
| old `/1` content remains decodable | the v1 battery unregressed; the v1 pins still hash to their identities |
| assetless old content byte-identical | the embed witness: the pinned 64-byte v1 form verbatim inside the v2 document bytes |
| new domain/version only with explicit migration + golden fixtures | the §5.5 fixture set, byte-compared; round-trip re-encode identity |
| deterministic iteration/ID allocation/duplicate handling/failure | the refusal corpus (each RED-able first — the teeth discipline); allocation determinism tests |
| decoder refuses noncanonical order/unknown versions/excessive counts/non-finite/trailing | the corpus above, one test per refusal class |
| runtime never receives mutable access | the value-type surface (§2.2) + a compile-boundary check in the owning crate's battery |

Plus: bounded-decode budgets enforced (§7); old-project migration fixture +
failed-migration non-destructive test (§7.4 `:644` applies to every stage);
fmt/clippy/owning-crate battery; fingerprint/save double-runs byte-identical
for untouched surfaces; count companions per the pin discipline.

**D2 — one project/application service boundary** (§7.3 `:617`–`:630`). The
eight operations verbatim: create/open/close; load/save authored document;
register/read/verify asset; apply a validated edit operation; undo/redo;
derive a play instance; recover from interruption; report
durability/confirmation honestly. Consumers: `hub.rs`, CLI commands, and
tests — all through the boundary, no direct journal+campaign composition
(the audit's `:630`; today's `Project` surface `app.rs:75`/`:115`/`:157`/`:186`
and the asset store surface `assets.rs:158`+ fold into it). Gates: the
service battery (each operation, each typed refusal); the hub rewire with
the hotspot delta recorded (`hub.rs` is 4,880 physical lines — register
§2.4); W11 (editor-cold-interactive) gains its stable workload; the F-15
`assets.rs:153`–`:158` future-consumer prose corrected (the service IS the
consumer — a C1-class doc truth fix that rides D2's lane, recorded here so
it is not lost).

**D3 — product features onto the document** (§7.4 `:632`–`:644`), only
after D1/D2: multiple objects + stable selection/outliner identity;
generalized transform/inspector operations; reusable asset instances vs
definitions; richer scene/component data; first-run sample bootstrap
(owner-gated via CD-06); scripting/behavior attachment (owner-gated via
CD-09's ladder); deterministic project-revision bug reports + timeline
tooling (rides the journal's replay — the determinism pillar). **Every step**
carries: an old-project migration fixture, a failed-migration
non-destructive test, save/reopen equivalence, undo/recovery evidence
(`:644`).

---

### 9. Open decisions — OWNER-GATED (options + one-line recommendation)

| # | Decision | Options | Recommendation |
|---|---|---|---|
| OD-1 | zero-object documents | allow (the D3 empty-project state) / refuse (strict v1 shape) | **allow** — deletion-to-empty is a product necessity; the born fixture stays one-object |
| OD-2 | asset table wire form | derived-only / explicit table section | **derived-only** — one canonical form; no refs-vs-table consistency hazard |
| OD-3 | id allocation | persisted `next_id` watermark / `max+1` at encode | **watermark** — O(1), never-reuse by construction; `max+1` reuses after delete and collides with undo |
| OD-4 | per-object v1 tag in v2 | keep verbatim / strip (−31 bytes/object) | **keep** — the embed/byte-identity witness and per-object versioning; the bytes are metadata-sized |
| OD-5 | budget numbers | 2^16 objects / 2^20 table / 4096 per-object / 256-byte names (as §7) / other | **as proposed** — each independently ratchetable later only via a versioned migration, never silently |
| OD-6 | revision content shape | one content object per revision / per-object refs | **one object** — the v1 single-ref invariant the load/undo walks assume (`scene.rs:218`–`:220`); revisit only if D3 scale demands |
| OD-7 | asset retention/GC | none in D1 (files never deleted) / bounded sweep | **none in D1** — destructive-path policy is CD-11-adjacent and owner-gated |
| OD-8 | migration timing | upgrade-on-next-save / dual-write window | **upgrade-on-next-save** — history immutable, one writer form at a time |
| OD-9 | version gates | dual (domain string + `u32` field, the root-binding form) / string-only (the consequence-batch form) | **dual** — the redundant explicit gate caught by both readers; precedented at `ledger.rs:1121`–`:1122` |
| OD-10 | undo granularity at D2 | revision-level / command-level | **revision-level** — the journal IS the undo log; commands are D3 presentation |

---

### 10. The ratification boundary

Ratifying THIS text authorizes: the D1 lane dispatch (non-gated under the
standing overnight GO once the owner ratifies), bounded to this contract —
schema, identity, ordering, migration, bounded decode as specified in
§2–§7, with §9's open items resolved by the owner's rulings (or taken as
recommended where the owner says "as proposed").

It does NOT decide or authorize: the npc-world `WIRE_MAXIMUM`/CD-14 ruling
(stays open per its own row); asset retention/GC (OD-7 stays owner-gated);
the first-run sample authoring (CD-06); scripting hosts or any new
dependency (CD-09/CD-10 — the dependency-free pillar); D2's service
internals or D3's feature designs (each gets its own brief against this
contract); any change to the root-binding contract (owned by the ledger,
§3.2).

**Acceptance for D0 itself**: this document filed at
[R2 scene document](#r2-scene-document),
indexed by exactly one README file-map row, landed through the lead-review
channel (the lane never merges), with the docs gate green at the landed
tree — and the owner's ratification recorded before any D1 work dispatches.

## CA-14 scene contract

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/designs/CA-14-scene-contract.md)

THE CA-14 DESIGN RECORD (F14/Q06/R06 — the scene contract's
generalization), in the P5-design format. This module is the
DESIGN artifact; the bounded first step it recommends is
IMPLEMENTED in [`crate::scene_description`]
([`TextureExtent`], [`crate::scene_description::DrawTable`],
[`crate::scene_description::SceneMesh::admit_draws`]) and
consumed in `vulkan/passes/corner.rs` (the retained typed table,
the typed extent upload) and `vulkan/passes/shadow_draw.rs`
(the typed whole-mesh count). The split is documented honestly
below: what landed, what is deferred, and why.

### Evidence

The audit (F14, Q06/R06) against `95408c9`, verified on this
tree (the line numbers have drifted with the R1 budget work,
the substance unchanged):

- `scene_description.rs` — [`crate::scene_description::
  PASS_FAMILY_MATERIAL_COUNT`] = 3: the material table's length
  is the pass families' COMPILED shape (shadow_draw's and
  skinned_draw's `MATERIAL_COUNT` fixed arrays, the reflection
  state's six reflected sets — `material·slots + slot`), so
  attach refuses any other count. The corner authored exactly
  three materials; the second scene (engine-slice's garage)
  authors three to FIT the compiled shape — the S6 disposition
  documented at the constant.
- `GroundRoles::reflected: [Range<u32>; 2]` — the reflection's
  range shape is a fixed two-entry array (the mirror reflects
  exactly two building masses, the corner's authored content).
- The albedo contract is one square RGBA8 shape
  (`TEXTURE_SIZE²·4` bytes per texture — 256×256×4), checked as
  a magic byte arithmetic and re-stated as a bare `Extent2D` at
  the upload.

The consequence the audit names: the PUBLIC scene contract
encodes the FIRST pass family's assets. A scene whose authored
shape differs — four materials, one reflected mass, non-square
or per-material texture extents — cannot be attached at all
(fail-visible, the S6 refusal), and the renderer's resource
topology cannot be negotiated per pass. The garage proves
reuse INSIDE the family's shape, not generalization beyond it.

### Options

1. **Full generalization in one lane** — dynamic material
   counts through every per-material family (the shadowed and
   skinned set arrays, the reflection's reflected-set layout,
   the uniform tail's material slots), per-pass resource
   negotiation at attach (each pass family declares the table
   facts it needs — counts, extents, range shapes — and the
   attach builds exactly those), a second resource topology
   with different counts and dimensions, switch/release tests,
   and matched captures. REJECTED for this lane: it rebuilds
   the descriptor-set families of four pass modules, their
   pipeline layouts, and the reflection set indexing — each
   with device-battery evidence to re-pin (the rig ink gates)
   — well beyond one lane's verified-change budget, and the
   audit's own severity is Medium with NO live consumer outside
   the compiled shape (both live scenes fit it).
2. **Bounded first step + this design record** (the audit's
   proposal split at its natural seam) — land the TYPED
   contract surface the generalization builds on: the typed
   texture extent (the shape named once, admission and upload
   single-sourced through it) and the typed material/draw table
   (the admission's whole validation moved into
   `SceneMesh::admit_draws`, the retained `DrawTable` the pass
   machinery consumes through named facts). The compiled-family
   boundaries (the material-count equality, the two-entry
   reflected array) stay the documented refusals they are
   today. ACCEPTED — implemented in this lane.
3. **Nothing until a real consumer needs it** — the S6
   disposition extended. REJECTED: the audit asks for the
   typed surface now because every month the contract stays
   untyped, another consumer hard-codes the first family's
   shape at its side of the boundary (the cost compounds).

### Recommendation (what landed, and the migration plan)

LANDED (this lane, `engine-renderer` only):

- `TextureExtent` — the typed extent, `PROC_ALBEDO`
  single-sourced from the generator's constants;
  `SceneDescription::albedo_extent()` is the upload's source
  (corner.rs's build consumes it instead of the raw constant).
- `DrawTable` + `SceneMesh::admit_draws` — the whole draw-table
  validation as a typed constructor (one-per-material,
  first-start-0, non-inverted, contiguous, covering, and — with
  CA-15 — triangle-aligned boundaries); the retained table
  gives the consuming passes named facts
  (`whole_mesh_vertex_count` for the depth pass, `ranges()` for
  the lit loop) instead of raw-table re-derivations.
- The admission-side tests: the typed extent's pins, the
  aligned-builder pin (the ink-gate coherence), and CA-15's
  misalignment witnesses.

DEFERRED (the migration plan, one verified step per lane):

1. **The material table's dynamic count** — the shadowed and
   skinned per-material set families move from fixed arrays to
   `Vec`-backed tables built at attach against the admitted
   count (the corner's `sets: Vec<vk::DescriptorSet>` — already
   dynamic — is the pattern; shadow_draw's `MATERIAL_COUNT`
   arrays and skinned_draw's `sets:
   [vk::DescriptorSet; MATERIAL_COUNT]` follow). The
   uniform-tail's material slots size from the count. The
   admission's equality check becomes an upper bound against
   the NEGOTIATED count. Evidence: the attach battery plus the
   rig ink gates (byte-identical captures for the existing
   three-material scenes), a four-material fixture refusing
   before the step and admitting after.
2. **Per-pass resource negotiation at attach** — each pass
   family declares the table facts it consumes (a small
   `PassNeeds` record: material count, reflected-role count,
   texture extent); the attach validates the description
   against the DECLARED needs and builds exactly those
   resources. The `GroundRoles::reflected` fixed array becomes
   a negotiated count (the reflection set layout's
   `material·slots + slot` indexing generalizes with it).
3. **The second resource topology** — a scene fixture with
   different counts and dimensions (e.g. five materials, one
   reflected mass, 128×128 albedo), the invalid role/range
   cases (a role naming a material the topology does not
   carry, a range outside the negotiated count), switch/release
   tests (attach → detach-by-drop → attach on fresh renderers),
   and matched captures against the CPU oracle — the audit's
   acceptance tests, each pinned device-side.
4. **Texture extents per set/material** —
   `SceneDescription::albedo_extent()` generalizes from the
   single `PROC_ALBEDO` constant to the attached set's own
   typed extents; the upload loop and the admission follow the
   same type (no new arithmetic sites).

The approved full-resolution reflection default (R06's
"preserve the approved full-resolution reflection default") is
untouched by every step — the reflection TARGETS' extents are
pass-owned resources, not scene-contract data.

### Acceptance tests for the deferred steps

Each migration step lands with: the refusal-then-admission
fixture pair at the admission boundary (device-free), the rig
ink gates re-pinned byte-identical for every existing scene
(the corner, the garage — the captures prove no existing
contract moved), and the new-topology fixture's matched
captures (the CPU oracle's own discipline).
---

<!-- RELOCATION PROVENANCE — NEW section added at the dec2 C2 landing
     (2026-12-04); the 145 lines above are byte-identical to the
     original module and are never edited. -->

**Relocation provenance (dec2 C2, register row F-21).** This CA-14 design
record was relocated verbatim from the compiled private module
`crates/engine-renderer/src/scene_contract_design.rs` at origin tree
`90e5026` (PR #145's merge head). The module was 145/145 lines of `//!`
documentation with zero non-comment tokens and no executable consumers
(dec2baseline.md §B.6, compiler-confirmed); its declaration
`mod scene_contract_design;` was removed from
`crates/engine-renderer/src/lib.rs` in the same landing. The `//!` line
prefixes and the intra-doc references (`crate::scene_description` and kin)
are the original module-documentation form, preserved byte-for-byte — they
resolved inside `engine-renderer` at the origin tree and are retained here
as historical text, not live links. The implemented first step the record
remains live in `crates/engine-renderer/src/scene_description.rs`
(`TextureExtent`, `DrawTable`, `SceneMesh::admit_draws`).

## P5 rotation ledger

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-P5-idempotent-ledger-publication.md)

**Status:** IMPLEMENTED (this lane) · **OWNER-RATIFIED 2026-11-30** — the idempotent-publication
law accepted as implemented on the owner's rig-session review: the chain-derived tick (§2.1,
no wall-clock input representable), the write-once reuse (§2.2), the interrupted-authorship
and empty-delta rules (§2.3), the head-adjacency in-process reuse closing §4's window (the
shadow review's Phase B.2 catch accepted, the record's own honesty about the first draft's
wrong claim preserved), the position-tied idempotency key
`f(key-domain, directory content, parent head)` over the collision-classification
alternative (§3 — the ambiguity made unrepresentable, the fail-closed-by-construction
precedent), and the different-logical-cut boundary reading (§4). The five parked owner
boundaries (§4's carried list) RATIFIED AS PARKED — owner-dispatched future work with
their `[ASSUMPTION]` labels intact; the bloom/segment/cadence calibration
(IDEA-BOARD §1 row 13) remains the one open rig leg among them. Ratification may still
restate or extend any boundary below, never silently.

**Scope:** PERSIST-05 (the historical-evidence residency / eviction re-landing). This decision
record is self-contained: every claim is restated here with its source anchor, so it survives
docs reorganization without losing meaning.

### 1. The defect this decision closes (the t13/t14 revert's named blocker)

The prior program's t13+t14 eviction (`7adb09b`, reverted at `74328f0`) broke the kill/resume
convergence invariant — the resumed retirement's audit head must be byte-identical to the clean
twin's — because the rotation-authored confirmed-ledger revision record was stamped with a
WALL-CLOCK tick (`SystemTime::now().as_nanos()`). A revision record's identity is SHA-256 over
its canonical bytes (tick included, `crates/engine-persist/src/record.rs`), so two INDEPENDENT
executions of the same logical cut (the death-retry child and the clean twin) published ledger
records with different identities, and every later append (the reclamation audit, the
retirement's durable begin revision, the terminal completion marker — all of which embed their
parent hash) inherited the divergence. The forensic record: both stores' ledger records sat at
the same parent, the same epoch, the same content-derived key and the same content refs, and
differed ONLY in the tick (wall-clock nanos ~4.3 s apart); the downstream audit/begin/marker
records used the DETERMINISTIC `head.tick + 1` rule on both sides and inherited the split
through their parents.

### 2. The corrected law (as implemented)

**A retry observing the same logical cut must reuse the same published result.** Three rules in
`crates/engine-persist/src/residency.rs::author_confirmed_ledger` realize it:

1. **Deterministic by cut.** The ledger revision's tick is derived from the chain — the head
   record's own tick + 1, the same precedent every deterministic reclamation publication already
   uses (the audit revision in `crates/engine-slice/src/crossing.rs`). The publication's bytes
   are a pure function of (the parent head, the epoch, the directory content); no wall-clock
   input can enter them. The API makes this unrepresentable otherwise: the authorship takes no
   tick parameter at all.
2. **Write-once.** The revision's idempotency key is derived from the directory's content
   identity AND the parent head (see §3), so a retried authorship of the same cut finds the
   installed record through the keyed descent and verifies it byte for byte — never a double
   install, never a second boundary.
3. **The interrupted-authorship retry reuses.** A rotation observing an INSTALLED boundary with
   an EMPTY delta (the death-between-authorship-and-flip shape: the ledger was appended, the
   flip never happened, nothing new was confirmed above the boundary) returns the installed
   publication — the same revision and directory, verified standing through the medium's
   hash-verified reads — never a second chained directory, never a double-counted cumulative.
   The symmetric rule: an empty delta over an UNBOUNDED store (a rotation with no confirmed
   history) publishes NOTHING — the store keeps the no-ledger compatibility shape of every
   pre-eviction save.
4. **The in-process retry reuses the head publication** (§4's closed window): when the current
   head record's content refs contain the recomputed directory's identity — the session's own
   first publication standing at the head after a post-append failure — the authorship returns
   it, verified byte for byte (the head-adjacency rule; the shadow review's Phase B.2 finding).

The convergence proofs live in `crates/engine-persist/src/residency_cold_differential.rs`
(the same-cut twins on both providers, the interrupted-retry reuse, the empty-delta
no-publication) and in `crates/engine-slice/tests/pp_b3_reclaim.rs` (the local rotation-retry
convergence twin; the window-B death/resume twins over both providers asserting the
byte-identical audit heads).

### 3. The position-tied idempotency key (the adversarial pre-commit review's material finding)

The first draft keyed the publication by the directory content ALONE — position-independent.
The reviewed edge: the medium's reclaimed-key discipline (a reclaimed record's idempotency key
stays spent forever — the S1-reuse rejection), while the ledger RECORDS stay reclaimable (only
the directory/segment OBJECTS are reclamation survivors, by the survivor-closure expansion in
`crates/engine-persist/src/reclaim/execution.rs`). A later publication arriving at the same
content-derived key after the original record was reclaimed would find the key spent with the
keyed descent unable to locate the gone record — the append refuses `duplicate-idempotency-key`
on every retry: a LIVELOCK.

**The close (option (a) of the reviewed alternatives): the key is
`f(key-domain, directory content, parent head)`.** The authorship appends at the current head,
which strictly advances, so a reclaimed publication's (content, parent) pair is unrepresentable
at any later authorship — the only key recurrence is the genuine same-cut retry (the same head,
the same content), which is exactly what the keyed descent must find and verify. Option (b) —
a find-and-verify arm classifying key collisions — was rejected as the weaker close: it leaves
the collision detectable but must then guess between "reuse" and "refuse", while the
position-tied key makes the ambiguity unrepresentable.

### 4. The owner boundary (documented, never silent)

**The in-process retry after a post-append failure — CLOSED, not an open boundary.** A rotation failing
AFTER the ledger append (the ownership-record fault clearing, a journal-manifest I/O error, an Unknown
outcome that actually installed) and retried by the SAME session finds the head advanced to its own first
ledger record while the session's cold-boundary state is still the pre-authorship one — the position-tied
key recomputes against the moved parent and the keyed descent misses. The **head-adjacency reuse** closes
it inside `author_confirmed_ledger`: when the current head record's content refs contain the recomputed
directory's identity, the head IS this cut's own publication — reuse it, verified byte for byte. Sound
against every other shape: a genuine new rotation at a ledger-topped head computes a DIFFERENT directory
(its previous is the installed boundary's directory and its rows the new confirmations — a fresh process —
or a superset chaining the stale previous — an in-process rotation after new confirms), so the hash
equality is reachable only by the same-cut retry. Pinned at both levels: the battery's
`an_in_process_retry_after_the_append_reuses_the_head_publication` (unit) and pp_b3_rotation's
`a_manifest_fault_in_process_retry_converges_onto_the_clean_twin` (the session-level convergence over the
manifest-fault window — the window this decision's first draft WRONGLY claimed untested; the shadow
review's Phase B.2 finding proved it reachable and empirically double-publishing before the fix).

**A retry after NEW confirmations is a different logical cut.** If confirmations land between the
interrupted authorship and the retry, the retry's delta is non-empty and it publishes the
INCREMENT chained onto the installed directory — a new record, correctly so (the cut changed).
The convergence invariant covers the SAME cut only; the chain shapes of "one rotation, one
publication" and "an interrupted publication plus its increment" are intentionally different
histories. The reclamation death windows never re-rotate (the recovery completes the retirement
without a second rotation), and the rotation driver's durability-retry path
(`reestablish_pointer_durability`) re-establishes durability without re-rotating; the boundary
is recorded here because the invariant's wording could otherwise be read as demanding cross-cut
convergence.

**The parked owner boundaries carried from the preserved t13/t14 design** (unchanged, still
parked): the generic-append family gate for the confirmed-ledger domain; ledger tiering past
the segment/sketch budgets (saturation REPORTED in stats, never silently accepted); the literal
chain-reads streaming restage; the bloom/segment/cadence calibration
([ASSUMPTION: pod-measured, rig calibration pending]); the journal decoded-history generational
bound.

### 5. The head-advance contract's agreement with P4's landed frontiers

The rotation advances the canonical head by EXACTLY its ledger revision when it publishes (the
pp_b4_maintenance observation pin), and by NOTHING when it reuses or publishes none. P4's
`JournalFrontier` handles track the JOURNAL's committed-identity membership per generation and
are untouched by this design: the post-flip tracked-key reseed derives from the retained
transactions alone — the same derivation a fresh open performs — so the frontier's per-generation
view and the reseeded obligation pins never disagree (both name the retained set; the
`pp_b4_frontiers` oracle tests pin the frontier side, the rotation-retry twin pins the reseed
side). The `JournalFrontier` root re-export in `crates/engine-persist/src/lib.rs` is P4's
carried cosmetic follow-up, landed with this lane.

### 6. The residency surface accounting (P4's carried flag)

The eviction's resident-set reporting (the audit's RSS rows) accounts P4's ~56 B/node
`FrontierNode` surface: it is a JOURNAL-side residency, reported through
`JournalFrontier::retained_bytes_of` (the orchestration's census), deliberately NOT folded into
the persist `RetentionStats` rows — the two surfaces name different owners (the journal
generation's decoded evidence vs the confirmed map). The measurement rows in this lane's report
print both families separately.

## P2 macOS runtime

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-P2-macos-runtime-stack.md)

### 2. The gating evidence (the consolidated record's measurements)

- **THE BLOCKER (measured):** macOS 26 does NOT search
  `/usr/local/lib` — the loader at `/usr/local/lib` is found ONLY
  via `DYLD_FALLBACK_LIBRARY_PATH=/usr/local/lib`, which every GUI
  leg of the battery needed. A double-clicked portable alpha cannot
  rely on an env var. **This is the P2 blocker for double-click
  distribution.**
- The loader-absent launch already refuses cleanly typed:
  `no Vulkan loader available` + the dlopen trace (the existing
  `RendererError::NoLoader` family) — the refusal arm exists and is
  graceful; what is missing is discovery of a bundled stack.
- Default driver proven **MoltenVK** (patch `357`) by differential
  run against the second Metal-backed ICD (KosmicKrisp/Mesa, loader
  `1.4.363`); the engine runs on BOTH, `--corner --validation on`
  601 frames **validation 0/0 on both**.
- `VK_EXT_metal_surface` present — the engine's only
  surface-extension need.
- GUI walkthrough-class parity with Windows ACHIEVED at `5c9d9d9`
  modulo the loader env var (packaging, not an engine defect): B0
  hub, B1 the full authoring loop (import/drag/save, undo-redo
  0-byte identities, numeric edit, play/WASD/pause/step/stop,
  quit-relaunch-reopen, undo-after-reopen machine-proven), B2 window
  gymnastics (0-byte resize/minimize identities, focus-loss mid-drag
  cancel), B3 the fail-closed refusal battery — zero console output,
  zero crashes across ~46 states.
- Cosmetic quirk: MoltenVK's version string reads "Vulkan 1.1.357"
  (the patch field) — no action.

*(Restored 2026-12-12, verbatim from `4d0fd29` —
`git show 4d0fd29:docs/engineering-excellence/DECISION-P2-macos-runtime-stack.md` §2 —
dropped by the 2026-12-11 consolidation; heading level adapted. Section 5's
"the consolidated record" (the P0-mac campaign-log record named below, sha256-pinned)
resolves here.)*


### 3. The option space (the companion plan's P2 stage, verbatim)

- **(a1) Bundle + self-configure:** ship `libvulkan.dylib` + the
  MoltenVK dylib + the ICD json beside the exe; the app sets
  `VK_ICD_FILENAMES` to the bundled ICD when present, before loader
  construction; fail-closed typed refusal when neither a bundled nor
  a system stack exists. A small, deliberate code change — red-first
  witnesses (the bundled-present/bundled-absent/corrupt-ICD
  refusals); a DECISION doc, owner-ratified. The standard
  portable-app pattern.
- **(a2) Bundle + a launcher:** a `.command` script exporting the
  env vars — no code change, but double-click opens a Terminal
  window (UX wart, and the close-kills-app class returns).
- **(b) Require an SDK install:** docs-only; the heaviest ask of
  testers; the honest fallback if (a1) proves unsound on the
  evidence.
- **(c) rpath/install_name patching of the shipped loader:**
  post-build binary mutation — fragile, off house style; expected
  REJECTED, recorded as considered.

### 4. The evidence per option

- **(a1):** fits every measured fact — no dylib needs to touch a
  system path (the blocker is only DISCOVERY, and loading by
  explicit path answers it); the engine already runs on MoltenVK
  with validation 0/0 (the exact driver the bundle would ship); the
  loader-absent refusal already exists typed (the fail-closed arm
  is an extension, not a new surface); licensing is clear
  (Apache-2.0, §8 below). Cost: a small renderer code change with
  witnesses, plus an owner-side assembly step in the recipe.
- **(a2):** ALSO answers the blocker (the launcher exports
  `DYLD_FALLBACK_LIBRARY_PATH` before the exe starts, which dyld
  honors at launch), with zero code change — but the Terminal
  window on every double-click, the close-kills-app class returning
  through that Terminal, and a two-file front door (script + exe)
  that the walkthrough's "double-click the alpha" bar does not
  meet. Rejected on UX + parity grounds, not feasibility.
- **(b):** the heaviest ask of testers (an SDK install for a
  portable alpha contradicts §1e's self-contained-directory law in
  spirit), and on macOS 26 the SDK's own `/usr/local/lib` install
  is STILL not on the default search — the env var would be needed
  anyway, making (b) strictly worse than the launcher form. The
  honest fallback only if (a1) proves unsound in verification.
- **(c):** post-build binary mutation of the shipped loader —
  fragile across loader versions, off house style (we do not patch
  artifacts we did not build), and unnecessary given (a1)'s
  explicit-path loading. **Expected REJECTED; recorded as
  considered.**

*(Restored 2026-12-12, verbatim from `4d0fd29` —
`git show 4d0fd29:docs/engineering-excellence/DECISION-P2-macos-runtime-stack.md` §4 —
dropped by the 2026-12-11 consolidation; heading level adapted. Section 6.2's
"rejected at the option level (§4)" and section 10's "§3/§4/§5" resolve here.)*


### 5. The selected option (a1) + its trades — RATIFIED

**RATIFIED: the a1 selection itself** (vs a2/b/c above). The
consolidated record's §4-1 finding (the P0-mac campaign-log record —
§2's provenance above; its §4 finding 1) states the expectation ("P2 must
bundle/self-configure"); this doc drafted the shape; the owner
directive of 2026-12-03 selected a1.

The trades a1 accepts, recorded:

1. **A renderer code change** (the self-configure + the loading
   arms + the witnesses) where a2 would need none — bought back by
   the front door staying "double-click the exe" on every platform.
2. **An owner-side assembly step** in the macOS recipe (copying the
   two Apache-2.0 dylibs + writing the manifest — §7 below), where
   Windows ships one vcruntime copy and Linux none. The repo ships
   CODE + RECIPE only: never a committed dylib, never a Cargo
   dependency (bundling is packaging per §1e; the
   dependency pillar is untouched), never a build.rs fetch.
3. **A fail-closed posture on broken bundles** (§6.4): a partial or
   corrupt bundle refuses typed instead of silently falling back to
   the system loader — surfaces packaging errors at construction
   with named files, at the cost of refusing on a machine where a
   system loader WOULD have worked. The alternative (silent
   fallback) hides exactly the defect the distributed alpha must
   never ship with.
4. **The `VK_ICD_FILENAMES` precedence choice** (§6.3): an explicit
   user value wins over the bundled manifest — the developer
   override (the owner's own differential-driver testing on the
   MacBook is this workflow); the distributed alpha has no user env,
   so the bundle applies where it must.

### 6. The a1 implementation shape (ratified; implemented by pp2c)

Everything in this section is the documented design, now
implemented: the module is declared, the context seam is one call,
and the decision cores the starting material stubbed are filled
(§9). The §6.4 message drafts are implemented AS DRAFTED (their
exact wording rides the composed PR for review before merge).

#### 6.1 The loading seam (verified against the source at `7c8c9d8`)

The loader is opened at exactly TWO places, both in
`crates/engine-renderer/src/vulkan/context.rs::VulkanContext::new`
(grep over every crate at this tree: these are the only
`Entry::load` / `SDL_Vulkan_LoadLibrary` sites):

- **:350** — `unsafe { Entry::load() }`, mapped to
  `RendererError::NoLoader(format!("{error}"))`;
- **:366** — `unsafe { sdl3::sys::vulkan::SDL_Vulkan_LoadLibrary(core::ptr::null()) }`,
  mapped to `RendererError::Surface("SDL could not open the Vulkan
  loader")`, with the load-bearing ordering comment (SDL must hold
  the loader open BEFORE the window's `vulkan_instance_extensions`
  query — its offscreen driver only advertises
  `VK_EXT_headless_surface` when its own enumeration can see it).

The self-configure must run BEFORE BOTH. The design moves the two
opens into one new module — `engine-renderer/src/vulkan/loader_stack.rs`
("the Vulkan runtime loader stack": detection, self-configuration,
refusals, and the opening of both entry points — one concern per
module, AGENTS.md priority 2) — leaving the context seam as ONE
call (`loader_stack::open()?`) that returns the live ash `Entry`,
with SDL's handle opened inside per the same ordering contract.

#### 6.2 The loader-by-path mechanism (the measured blocker answered)

Investigated at the pinned dependency versions (ash `0.38.0+1.3.281`,
sdl3-sys `0.7.2+SDL-3.4.18`; registry sources read directly):

- **dlopen BY NAME cannot find the bundle** — ash's `Entry::load()`
  on macOS opens `"libvulkan.dylib"` by name, and no platform's
  by-name search includes the executable's own directory; macOS 26
  additionally does not search `/usr/local/lib` (the measured
  blocker). REJECTED as the bundled mechanism.
- **In-process `DYLD_FALLBACK_LIBRARY_PATH` is inert** — dyld reads
  the `DYLD_*` variables at process LAUNCH; setting them via
  `std::env::set_var` after start does not affect dlopen's search.
  (This is why every battery leg needed the env var AT launch.)
  REJECTED.
- **The launcher route is option (a2)** — rejected at the option
  level (§4), not the mechanism level.
- **CHOSEN: explicit-path loading at BOTH entry points + the ICD
  env var.** ash `0.38` exposes `Entry::load_from(path)` (loads the
  Vulkan library from an explicit path — the same unsafe contract
  as `load()`), and `SDL_Vulkan_LoadLibrary` takes a non-null
  path argument. Both open the SAME absolute path (the bundled
  `libvulkan.1.dylib` beside the exe), so dlopen returns the same
  handle for both — ONE loaded loader library serves ash's function
  table and SDL's `vkGetInstanceProcAddr`; this satisfies by
  construction SDL's documented non-null-path contract ("retrieve
  the functions through SDL unless you can guarantee path points to
  the same loader library the application linked to"). The driver
  itself needs no mechanism: `VK_ICD_FILENAMES` points the loader at
  the bundled manifest (the loader's documented ICD override, read
  at instance construction), and the loader resolves the manifest's
  RELATIVE `library_path` against the manifest's own directory — so
  `"./libMoltenVK.dylib"` beside the manifest needs no path
  trickery and the directory stays relocatable.

#### 6.3 The self-configuration + the recorded precedence

At renderer construction (before either open): scan the
executable's own directory (`current_exe().parent()`) for the three
bundled names; when the layout is complete and no user
`VK_ICD_FILENAMES` is set, write the bundled manifest's absolute
path into `VK_ICD_FILENAMES` (`std::env::set_var` — unsafe in
edition 2024; the SAFETY argument: the write is once, on the
application's main thread, at renderer construction — after SDL's
initialization reads (at `SDL_Init`, calling thread) and before the
hub opens any project (the persistence workers spawn at project
open, after `run_hub` constructs the renderer); no engine code
reads the process environment from a background thread).

**RATIFIED: the precedence.** An EXPLICIT user
`VK_ICD_FILENAMES` wins over the bundled manifest (the environment
is left untouched; the loader still opens from the bundle — the
search blocker is orthogonal to driver selection). Rationale: the
owner's differential-driver testing (MoltenVK against the second
ICD) is exactly this workflow and must keep working on a bundled
build; a distributed alpha has no user env, so the bundle applies
precisely where it must. A set-but-empty value is an explicit user
choice and also wins. The alternative (bundled always wins) was
considered and rejected: it would break developer override on
distributed builds for no self-containment gain.

#### 6.4 The fail-closed typed refusals (draft messages)

All through the EXISTING typed family — `RendererError::NoLoader`
(payload-carrying, distinguishable, `Display`: `no Vulkan loader
available — is a Vulkan runtime installed? ({payload})`) — no new
enum arm; three payload classes:

- **No stack** (bundle absent + the by-name system load failed; the
  exact composition `open` executes on the system arm):
  `no system Vulkan loader ({ash failure}) and no bundled stack
  beside the executable — restore the alpha's bundled Vulkan files
  (libvulkan.1.dylib, libMoltenVK.dylib, MoltenVK_icd.json) or
  install a Vulkan runtime (MoltenVK or the Vulkan SDK)`.
- **Partial bundle**: `the bundled Vulkan stack beside the
  executable is incomplete — {missing names} missing; restore the
  alpha's original files`.
- **Corrupt manifest**: `the bundled Vulkan ICD manifest {path} is
  corrupt ({problem}); restore the alpha's original files` — where
  `{problem}` is one of: unreadable / not UTF-8 / past the 8 KiB
  read bound / no `library_path` member / empty `library_path` /
  `library_path` resolving to no file beside the manifest.
- **Bundled loader open failure**: `the bundled Vulkan loader
  {path} could not be opened ({error}); restore the alpha's
  original files` (fail-closed: no silent system fallback once the
  bundle is chosen).
- **Off-macOS: byte-identical to today** — `NoLoader` carrying the
  raw ash failure, unchanged (witnessed).

**RATIFIED: the fail-closed partial/corrupt policy** (refuse,
never silently fall back — §5.3) **and the message drafts above**
(the family and mechanism are ratified; the exact wording rides the
code-lane PR for review before merge).

The manifest pre-flight is a BOUNDED member scan, not a JSON
parser (the dependency pillar): read at most 8 KiB, extract the
`library_path` string member, refuse if absent/empty/dangling. The
loader itself remains the authority on full manifest validity; the
pre-flight catches exactly the corruption classes that would
otherwise surface as a confusing no-device refusal after a silent
zero-ICD instance creation.

#### 6.5 The cfg structure (macOS activation + the Linux-testable logic layer)

- **The activation gate is ONE cfg'd constant** —
  `BUNDLED_STACK_ACTIVATION: bool`, `true` only on
  `cfg(target_os = "macos")`. Everything downstream reads it as a
  plain `bool`: the decision core takes it as a PARAMETER
  (`plan(scan, user_icd, activation)`), so the whole logic layer is
  platform-independent and Linux-testable. Why the gate exists at
  all: a clean Linux/Windows machine with a Vulkan driver has the
  system loader in the default search — macOS uniquely lacks an
  in-box one, and the bundled shape is a macOS-only packaging
  concern (the directive's standing rule: bundling is packaging per
  §1e).
- **The dylib arms compile on EVERY platform** (ash's
  `load_from`, SDL's path-taking call, the `set_var`) — gated at
  runtime by the constant, not `#[cfg]`-hidden. Reason recorded:
  the SHELL-15 lesson (cfg-hidden warning classes land unreviewed);
  compiling the arms everywhere means the Linux clippy gate reviews
  them, and the gate pair is pinned by twin witnesses (one runs per
  platform — count-uniform across CI legs).
- **The pod cannot execute macOS code** — stated honestly: the
  logic witnesses run on Linux against a temp fake bundled layout
  with injected env values; the platform-real arms (actually
  dlopen'ing the bundled dylibs) are owner-MacBook verification legs
  (§6.7). No CI runner carries a Vulkan loader to bundle (the
  macos-15 runner has none, documented in the workflow), so no
  cfg'd CI witness can load real dylibs either.

#### 6.6 The red-first witness shapes (the post-ratification battery)

All logic-layer, Linux-runnable (a temp fake bundled layout; the
"dylibs" are content-free placeholders the logic only stats):

1. `bundled_present_selects_the_bundled_icd` — the recipe's three
   files + the recipe's manifest shape → the plan opens the bundled
   loader by explicit path and applies the bundled manifest.
2. `an_explicit_user_icd_environment_wins_over_the_bundled_stack` —
   the precedence witness (no env write when the user value is set).
3. `bundled_absent_without_a_system_stack_refuses_typed_with_the_corrective_hint`
   — the plan keeps the system path; the load failure composes into
   the typed `NoLoader` refusal with the hint (both remedies, the
   three file names, the family `Display` prefix intact).
4. `a_partial_bundled_layout_refuses_typed_naming_the_missing_file`
   — fail-closed on a half-shipped bundle.
5. `a_corrupt_bundled_icd_manifest_refuses_typed` — garbage
   manifest.
6. `an_icd_manifest_with_an_empty_library_path_refuses`.
7. `an_icd_manifest_pointing_at_a_missing_library_refuses` — the
   dangling-target check that pins the recipe's manifest-relative
   `library_path` contract.
8. `an_oversized_icd_manifest_refuses` — the bounded pre-flight.
9. `the_bundled_activation_never_fires_off_macos` — a COMPLETE
   layout with the gate closed still plans the system loader (the
   unchanged Linux/Windows contract).
10. `the_system_refusal_off_macos_keeps_the_family_message_exact` —
    byte-identical to the pre-P2 refusal off macOS.
11. The cfg-gate twin pair (the macOS witness asserts the gate
    constant is true; the not-macOS twin asserts false) — one runs
    per platform, holding the count uniform.

RED-first discipline: the three logic cores stubbed to pre-change
behavior (scan always Absent / plan always System / refusal
passthrough) make every new-behavior witness fail for its own
reason — the baseline the starting-material file on this branch
already carries (§9).

**Count-shape prediction (post-ratification measurement material —
predicted BEFORE any measurement, shard-enumerated per the AUDIT-5
lesson):** +11 per renderer-test leg (the 10 platform-independent
witnesses + 1 cfg twin per platform; NO new test binary, so result
lines unmoved) — the tests-shard renderer leg `398 → 409` passed /
0 ignored / 9 result lines on ALL THREE OS legs (ubuntu, windows,
macos-15) and the isolated renderer-release battery `398 → 409` /
9 on ubuntu+windows; heavy g1/g2/g3, the macos-arm64 job, the E10
headless composition (engine-renderer is excluded from its graph
by the gate's own grep — the headless lib stays 134), and the
fingerprint/save/sim pins all UNMOVED (no engine-core/engine-slice
source touched). The workflow-verbatim measurement commands and the
pin companion are the SEAT's, never the lane's.

#### 6.7 The self-containment acceptance bar — OWNER RULES THE WHEN

**The bar:** a Mac WITHOUT the Vulkan SDK opens the bundled alpha
and the hub appears. **RATIFIED: the when + the form** — a FRESH
TEST USER ACCOUNT on the MacBook (a genuinely separate machine, if
conveniently available, repeats the leg before the final distribute
ruling — not required for the ratification); **never breaking the
owner's own environment to fake a clean machine** (the owner's
`/usr/local/lib` stack stays untouched; a fresh user account has no
`DYLD_*` env and no SDK — the honest clean-Mac analog).

The verification legs (owner-MacBook, post-ratification):

1. **The positive leg:** assemble the bundle per §7; on the clean
   Mac/user, double-click (or `./engine-slice` from Finder) → the
   hub window appears — through the bundled loader + MoltenVK, zero
   env vars.
2. **The negative legs:** remove the three bundled files → the
   typed no-stack refusal with the hint; corrupt the manifest → the
   typed packaging refusal; verify the app never silently degrades.
3. **The developer-override leg:** `VK_ICD_FILENAMES` set to a
   custom manifest → the custom driver wins (the precedence proof).
4. **The determinism legs:** `--fingerprint-selftest` = the
   platform-uniform pins through the bundled stack
   (`engine=6504123a47cab66f` / `state=937bd3b6f56f07e0` — already
   proven byte-exact on this hardware at `5c9d9d9`; the loader path
   cannot move them, and the post-ratification lane re-proves it).

### 7. The packaging recipe (owner-side assembly — the repo ships code + recipe only)

The macOS copy list (SIX entries — the Windows four minus the CRT
piece, plus the three Vulkan files; the layout contract the
detection scans for):

```text
PostRustAlpha/
  engine-slice            the release editor (no suffix)
  README.txt              the first-run guide (copied from sample/FIRST-RUN.txt)
  crate-mesh.glb          the walkthrough's import mesh (copied from sample/)
  libvulkan.1.dylib       the Vulkan loader (Vulkan-Loader project, Apache-2.0)
  libMoltenVK.dylib       the MoltenVK ICD runtime (Apache-2.0)
  MoltenVK_icd.json       the ICD manifest (WRITTEN by this recipe)
```

- **Sources:** the build machine's installed stack — the owner's
  MacBook carries both measured (`/usr/local/lib` loader 1.4.363 +
  MoltenVK); the Vulkan SDK or `brew molten-vk` install provides
  the same files. The two dylibs are COPIED, never patched (option
  (c) rejected); the manifest is WRITTEN by the recipe (the SDK's
  own manifest uses installation-relative paths that do not survive
  copying — the recipe's manifest is the same shape with
  `"library_path": "./libMoltenVK.dylib"`, keeping the directory
  relocatable).
- **The manifest content** (the exact shape the detection's member
  scan reads):

  ```json
  {
      "file_format_version" : "1.0.0",
      "ICD" : {
          "library_path" : "./libMoltenVK.dylib",
          "api_version" : "1.2.357"
      }
  }
  ```

- **Pre-assembly verification (owner-side):** `otool -L` both
  dylibs — expect Apple in-box frameworks + libSystem only (no
  transitive bundling needed; the consolidated record's own `otool`
  evidence class); check the dylibs' license notices at copy time
  (§8).
- **Quarantine note (recorded for the pp1m docs lane):** an
  unsigned dylib beside an unsigned exe inherits the same
  Gatekeeper quarantine handling as the exe itself (right-click
  open or `xattr -d com.apple.quarantine` on the directory — one
  command covers every entry); a quarantine-blocked dlopen lands
  in the typed bundled-loader-open refusal, never a silent
  failure. Codesigning stays deferred to the installer stage per
  FUTURE-APP.
- **P1-mac sequences AFTER the ruling** (the consolidated directive
  §6.3): the ALPHA-PORTABLE macOS section + the FIRST-RUN.txt
  macOS stub resolution are the pp1m lane's, shaped by this ruling.

### 8. Licensing (the vcruntime-note pattern)

`libvulkan.1.dylib` (the Vulkan-Loader project) and
`libMoltenVK.dylib` (MoltenVK) are **Apache-2.0** — redistributable.
Recorded beside the vcruntime note's pattern in ALPHA-PORTABLE (the
Windows section's precedent: the one non-tree-origin file class
the directory ships — here TWO dylibs; the manifest is
recipe-authored content, not a redistributed file). The MIT OR
Apache-2.0 tree (`LICENSE-MIT` / `LICENSE-APACHE`) is unaffected;
no Cargo dependency is added (the dependency pillar untouched);
nothing is committed to the repo (packaging per §1e). The standing
rule this records: "shipping loader/MoltenVK dylibs beside the exe
is PACKAGING, not a registry dep" (the platform-parity directive
§7).

### 9. The implementation (landed on the lane branch)

`crates/engine-renderer/src/vulkan/loader_stack.rs` is declared in
`vulkan.rs` and compiled into the renderer; the context seam is the
single call `super::loader_stack::open()?` (§6.1). The three
logic cores the starting material stubbed are filled (the bounded
layout scan + manifest member pre-flight, the pure `plan` decision
with the recorded precedence and the fail-closed refusals, the
activation-aware no-stack refusal), and the `open` / SDL-open /
env-apply arms (§6.2/§6.3) load the bundled loader by explicit path
at both entry points. The §6.6 witness battery (12 test functions:
the 10 platform-independent logic witnesses + the cfg-gate twin
pair, one of which runs per platform) measured RED against the
stubs (8 failed / 3 passed — the three unchanged-behavior pins) and
GREEN after the fill (11 passed on Linux, 316 pre-existing lib
tests filtered). The full gate set + the count companion + the
off-macOS byte-identity witnesses are the pp2c lane's evidence
(`reports/pp2c-<sha>.md` in the campaign logs); the
platform-real macOS arms are the owner-MacBook legs (§6.7), since
the pod cannot execute macOS code.

### 10. The ratification points — RULED 2026-12-03 (all as drafted)

1. **The a1 selection** (vs a2/b/c — §3/§4/§5).
2. **The `VK_ICD_FILENAMES` precedence**: explicit user env wins
   over the bundled manifest (§6.3).
3. **The fail-closed partial/corrupt policy** and the refusal
   message drafts (§6.4).
4. **The bundled file names** (`libvulkan.1.dylib` /
   `libMoltenVK.dylib` / `MoltenVK_icd.json` — the canonical SDK
   names; §7).
5. **The clean-Mac verification leg's when + form** (second machine
   vs fresh test user account — §6.7).
6. Implicit: the count-shape acceptance (§6.6) and the P1-mac
   sequencing already ruled (§7's closing note).

Nothing here blocks the queue: the draft IS the deliverable; the
code stays unlanded; P0-linux / P1-linux / P3 research continue
unchanged (the consolidated directive §6.4); the Windows gate stays
owner-side at the pinned `5c9d9d9`, untouched.

## E9 presentation interpolation

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-E9-interpolated-presentation.md)

Status: **IMPLEMENTED** (lane-review-s7, E9 — "Render motion smoothly
between authoritative ticks", CPU half) — **OWNER-RATIFIED
2026-11-30**: D-1 (Option B first-person — the freshest orientation
plus unconsumed pending look, zero presentation-added latency; Option
A interpolation for the third-person follow), D-2 (the
authoritative-ray reticle), and the ASTRA-AMENDED exact-boundary
semantics (the plain fractional remainder INCLUDING zero — continuous
windows, no sub-tick backward jump — with the scripted
present-and-hold rule carrying the headless zero-lag reads the old
boundary special case once served) all accepted on the owner's
rig-session review, the amendment explicitly in ratification scope.
The owner-rig display bars (input-to-photon latency, mouse-look and
movement separately; 144/240 Hz perceptual chase-camera smoothness)
remain open device legs — the ratification closes the design choice,
not the device evidence. The overrule clause stays available: a
localized revert with the witness corpus and the pinned batteries as
the safety net.

The project-review audit (E9) prescribes: "Keep previous and current
render transforms and expose the fractional remainder of the
fixed-step accumulator. Interpolate translation and shortest-arc
rotation for remote actors and camera follow. Local first-person
look needs its own latency choice because ordinary interpolation adds
up to a tick of presentation delay. Compare applying pending look to
the presentation camera against interpolation alone. Keep
authoritative interaction rays and replay input tied to ticks and
define reticle behavior explicitly. Snap both poses on teleports,
reset, camera-mode changes and restore."

### The implemented shape

`PlayerDriver` keeps the PREVIOUS completed tick's post-step state
beside the current one (snapshotted at the top of every executed
tick) and exposes the accumulator's fractional remainder
(`interpolation_fraction`). The pure presentation read
`engine_core::player::interpolate_player_state(previous, current,
alpha)` lerps translation, takes the shortest arc on rotation, and
snaps on a camera-mode mismatch; `PlayerDriver::presentation_state`
applies it at `render_alpha`. Live frames use the fractional remainder,
including zero at the start of each tick window. Each window starts where
the previous one ends, so a sub-tick read after an exact boundary does not
jump backward. Outstanding ticks still present the current pose. Explicit
scripted steps also present the current pose and hold it until another live
tick opens a new interpolation window. The demos'
presentation seams — `player_demo::presented_player_state` (the
camera AND the third-person body proxy) and `EncounterFrame::camera`
— read it; the authoritative simulation, traces, fingerprints,
saves, replay, and interaction rays never do (pinned: equal final
states and trace fingerprints under 60/144/240 Hz rendering with the
presentation read executed every frame).

### D-1 — the first-person look latency choice (OWNER-RATIFICATION REQUESTED)

The audit asks to compare two options for the local first-person
camera, because plain interpolation renders the instant up to one
movement tick behind the accumulator (the standard no-extrapolation
trade — the audit's own observation):

- **Option A — interpolation alone**: the presented orientation is
  `lerp(previous yaw, current yaw, alpha)`. Smooth, but the view
  lags the mouse by up to one full tick (16.7 ms at the 60 Hz
  movement tick) — on the perceptually dominant latency channel.
  At an exact 1:1 render/tick cadence the lag is a constant full
  tick (alpha pins to the boundary rule), which would be a strict
  latency REGRESSION against the base behavior at 60 Hz displays.
- **Option B — the freshest orientation plus the unconsumed pending
  look (CHOSEN)**: the presented orientation is `state.yaw/pitch`
  (the last completed tick — the newest authoritative orientation)
  plus everything buffered in `pending_look` since, pitch-clamped
  exactly as the tick clamps it. The view responds the SAME FRAME
  the mouse moves (the driver already buffers per-frame look for
  the next tick); when the tick consumes the pending look, the
  presented orientation carries across the boundary BIT-EXACTLY
  (the consumed pending becomes the new authoritative orientation —
  no double-apply, no snap; pinned by test). Zero presentation-added
  latency at every cadence, and smoothness driven by the input
  cadence (the sum updates on every frame that delivers a mouse
  delta).

Chosen: **Option B for first person** (the audit's stated concern is
latency; B is the only option that does not add any), **Option A for
the third-person follow camera** (the audit's "camera follow"
wording: the chase camera and the body proxy interpolate — smooth
follow, at most one tick of presentation lag, the accepted
camera-follow trade; pending look is NOT applied ahead of the tick
there). The boundary continuity of B is exact, not approximate: at
the tick, `state.yaw_new = state.yaw_old + pending`, so
`state.yaw_old + pending == state.yaw_new + 0` bit-for-bit.

Presentation-transient caveat (documented): the pending look is
discarded on focus loss (`clear_pending_input`) alongside the sim's
own discard, so the view's lead snaps back with it — no presented
frame shows that discontinuity (focus-lost frames do not present).

### D-2 — the reticle definition (explicit, as the audit demands)

The reticle marks the AUTHORITATIVE interaction ray, never the
interpolated view ray. In the encounter's third-person sight: the
pre-fire ray's origin is `EncounterDemo::eye()` (the tick pose) and
its aim is `look_direction(state.yaw, state.pitch)` — the same
values a fired ray uses — so the `SightKey` changes only on logical
ticks and the geometry query runs once per changed key exactly as
before; the camera then re-aims AT the ray's contact, so the drawn
reticle sits on the authoritative contact while the camera position
interpolates (pinned by the encounter-frame test: mid-fraction the
presented orientation differs from the ray's aim, and the key holds
the authoritative one). In first person the reticle is the view
center, which under D-1 leads the authoritative aim by at most the
unconsumed pending look (bounded by one tick's look delta, zero at
tick boundaries). Fired rays, hitscan, and replay input remain
tick-tied in all modes.

### Snap rules (both poses, per the audit)

Constructor/rebuild (restore) starts snapped (`previous == current`)
— the encounter's full-round reset rebuilds the driver and inherits
this. `snap_presentation()` pins both poses and is called at the
demo sites the driver cannot see: the camera-mode toggle (whose
presentation effect the pure read also snaps via its mode-mismatch
rule — the safety net for toggle sites outside this lane's files)
and the encounter-frame tests' teleports. `set_world` is NOT a snap
site (the swap never teleports the player — the existing invariant;
pinned for the presentation endpoints too).

### Owner-rig items (listed, not chased — the audit's display-run bar)

- Input-to-photon latency on the target display (mouse-look and
  movement separately; the CPU half proves the look channel adds
  zero presentation delay by construction, but the end-to-end
  number needs the rig).
- Perceptual smoothness of the chase camera at 144/240 Hz vs the
  base tick-quantized render (the CPU probe proves distinct
  per-frame poses; the perceptual check is human).

## E10 headless builds

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-E10-headless-presentation.md)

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

### The feature graph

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

### The headless composition's reach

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

### The headless CLI contract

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

### Measurements (recorded; no thresholds, per the audit)

Recorded in the lane report `reports/review-x6-<sha>.md`: cold build
time and artifact size of the headless composition vs the default
build, the `cargo tree -e no-dev` graphs, and the byte-identical
fingerprint/selftest outputs across the two configurations.

## E11 command line

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-E11-cli-strictness.md)

Status: **IMPLEMENTED** (lane-review-x5, E11 — "Parse each command once and
make the selected workload observable") — **OWNER-RATIFIED 2026-11-30**:
all four sub-decisions accepted on the owner's rig-session review — D-1
strictness unified everywhere (the compatibility argument accepted in
full: the lenient contract never existed uniformly, the typo-silently-
benchmarks-a-different-workload failure concentrates in the measurement
spells, and the corpus shows no valid historical invocation relied on
lenience; the one adapted test contract is the change working as
intended); D-2 the house clamps stay clamps (strictness for unparseable
text/missing values/unknown options/ambiguous modes only — never the
pinned clamp contracts); D-3 the minimal resolved-settings print scope;
D-4 the corpus-verified refusals on previously-silent shapes (the
exit-code subtleties and the positional-prompt shape preserved
deliberately). No device legs — fully source-level, corpus-pinned in
CI. The overrule clause stays available: each is a one-line revert
with the corpus as the safety net.

The project-review audit (E11) prescribes a typed command enum parsed
once, shared FPS/validation/present-mode/finite-duration parsers, loud
refusal of ambiguous modes and bad values before any store or window,
and printed resolved settings. It also notes the old FPS parser
"explicitly tests lenient text handling" and asks for strictness "with a
documented compatibility decision for interactive callers." That is the
genuine choice this note records.

### D-1 — FPS strictness applies to interactive callers too

The old `parse_fps` returned `Ok(None)` for unparseable text
(`--fps banana`), which every lenient mode treated as "keep the 60
default" — while `--corner` (and `--scene`) already refused the same
input with `--fps requires 1-1000 or uncapped`. The choice: keep the
lenient contract for interactive modes, or unify on corner's strict
form everywhere.

**Decision: strict everywhere.** Rationale: (a) the two graphical
modes an interactive user most likely types (`--corner`, `--scene`)
already refused — the "lenient interactive contract" never existed
uniformly; (b) the failure mode the audit names ("a typo can silently
benchmark a different workload") is worst exactly in the measurement
spells (`--fps uncapped` typos pacing at 60); (c) the corpus shows no
valid historical invocation passing non-numeric FPS text. The adapted
unit test is flagged in the lane report (`fps_non_numeric_values_
stay_lenient` → `fps_non_numeric_values_are_refused` — the only
existing test whose pinned contract changed; the corner-mode
equivalent form was already strict).

### D-2 — The house clamps stay clamps

Out-of-range but parseable values keep their documented clamps
(`--ticks`/`--frames` 1..=1_000_000, `--fps` 1..=1000, `--rate`/
`--cadence` 1..=1000, `--budget`/`--sim-budget`/`--sim-near-reserve`
1..=100_000, `--soak` 1..=3600). These are pinned pre-existing
contracts (the unit battery asserts `0.clamp(1, 1_000_000) == 1`).
Strictness applies to unparseable text, missing values, unknown
options, and ambiguous mode selection — never to the clamps.

### D-3 — Resolved-settings printing scope

`--sim` prints `sim: ticks=… cadence=… presence=…` and `--demo-persist`
prints one resolved line before any store/window work (the two
automation modes whose selected workload was not otherwise visible up
front). The other automation/benchmark commands already carry their
resolved workload in their own output (`--player-headless` prints
`script=… ticks=…`, the perf sweep prints `=== cell <name> ===`, the
benchmark suites print their own identities) and the fingerprint/save
selftests take no options and stay byte-exact two-line outputs (CI
pins them). No settings line was added where output is pinned or
already self-describing.

### D-4 — Documented behavior changes on previously-silent shapes

All of these were silently accepted before and are loud refusals now
(none appears in the compatibility corpus — CI, README,
docs/PLAYER-INPUT.md, and the test suites' real invocations):

- Two different mode flags in one argv (the cascade resolved by
  precedence order; `--fingerprint-selftest --sim --ticks 1` printed
  only the selftest).
- Unknown options in the lenient modes (`--sim`, `--render`,
  `--player`, `--playable`, `--encounter`, `--combat`, `--window`,
  `--soak`, `--demo-persist`, the benchmarks/selftests, and the
  scripted headless scenarios).
- Missing values everywhere the lenient parser silently skipped them
  (e.g. `--sim --ticks` at end-of-argv, bare `--soak`,
  `--demo-persist --headless` treating the flag as a directory name).
- `--benchmark-perf-sweep` is honored anywhere in argv (it was
  position-1-only, silently ignored later); a missing cell name is
  refused at parse time with exit 1 (the unknown-cell refusal keeps
  its historical exit 2 verbatim).
- Flag-shaped tokens with no mode selected are refused (`--rendr`
  fell through to the stdin prompt before); positional junk still
  falls through to the prompt (the historical shape).

Preserved verbatim: help precedence from any position, the C3-F5B
integrated-soak guard (before mode dispatch), corner and scene's
refusal messages and relational-rule order, the `--hud-scale` bounds
refusal, the F-09 `--fps 0` refusal, the demo-persist soak-flag
semantics (the lib's own strict parser, unchanged), and every CI-pinned
output listed in the corpus.

## G1 capture publication

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-G1-capture-publication-and-surface.md)

Date: 2026-11-29 · Lane: `ee/review-g1` @ base `310898d` (recovered session; RED `3007ac5`) ·
Status: **OWNER-RATIFIED 2026-11-30** — D-G1-1 (retry on a recovered pre-submit failure),
D-G1-2 (option (A), the unclipped-swapchain opt-in), and D-G1-3 (the composite-alpha
preference order) all ACCEPTED AS IMPLEMENTED on the owner's rig-session review. D-G1-2's
option-(B) fallback STANDS until the owner-rig exposed-vs-occluded comparison runs, and the
four owner-rig bars below remain open device legs — the ratification closes the design
choice, not the device evidence. The campaign rule's overrule clause stays available: a
restated clause is a localized revert with the pinned batteries as the safety net.

The rendering audit (`audits/project-review-rendering.md` §R1 + §R3) names two genuine
choices this lane had to make: where the capture publication boundary sits relative to the
submission (R1's rule is directive — only the retry-vs-typed-drop arm is a choice), and
*which* of the audit's two deterministic full-frame capture modes to build (R3's explicit
fork). This document records both. The executable halves live in
`engine_renderer::capture_publication` (the publication state machine),
`engine_renderer::resolve_composite_alpha` + `CompositeAlphaChoice` (the surface
negotiation), and `CaptureSurfacePreference` (the explicit capture mode); the witnesses
are `crates/engine-renderer/tests/capture_publication_witness.rs`.

### D-G1-1 — The publication boundary (R1)

**Decision.** Command recording *returns* its copy intents (`RecordedCaptures`) and never
marks a destination ready. The pending→ready transition, buffer identity and slot publish
in `acquire_to_submit` **only after `queue_submit` accepts the command buffer and before
presenting** (`publish_recorded_captures`). A pre-submit failure preserves the request for
retry (the audit's first arm — the disposition's command-buffer reset and empty heal
submission can no longer fake a fence-proven copy); the record-time destination mismatch
keeps its typed drop (the landed refusal precedent — it records no copy, so it consumes
the request at record time). A presentation-only failure cannot un-run the submission:
the published readback stays valid.

This is the audit's rule restated, not a trade-off; the one choice inside it — retry vs
typed drop on a recovered pre-submit failure — is **retry** (the request survives; the
next frame that records and submits publishes with its own slot). Rationale: the failure
is recoverable by construction (the disposition heals the slot), the destination is still
prepared and matching, and a drop would discard evidence the caller explicitly asked for.
A typed drop remains reachable through the two honest paths: the record-time mismatch and
the preparation-time refusals (`CaptureState::ensure`).

**What this does NOT change.** The take-side fence discipline is untouched — a published
capture still waits the recording slot's fence, which the *real* submission signaled.
`ShadowMapReadback`'s replacement-drop contract (the buffer-generation pin) is untouched;
the shadow family's buffer identity now publishes from the recording's returned intent at
the same boundary as its slot (the audit names buffer identity explicitly).

### D-G1-2 — The deterministic full-frame capture mode (R3's fork)

The audit's two options:

- **(A) An unclipped swapchain for capture** — `clipped = false` at swapchain creation.
  With clipping enabled the presentation engine MAY discard obscured pixels and reads of
  them return undefined values; with it disabled the application takes on the obligation
  to write every pixel, which this renderer satisfies *by construction* (its passes are
  full-frame: the sky/clear covers the target, the post chain's final store covers the
  composite target).
- **(B) A renderer-owned final image before presenting** — render to a private
  attachment, copy to the capture destination, then blit/present. Driver-independent
  (works even where the surface's images are clipped-only or lack `TRANSFER_SRC`), but
  adds a full-extent image + a copy **every frame it is enabled**, and a second source of
  truth for "the exact image the display receives" (the presented swapchain image).

**Decision: (A), as an explicit opt-in** (`CaptureSurfacePreference::Unclipped` through
`Renderer::set_capture_surface`; the default `Clipped` is today's presentation
byte-for-byte). Rationale:

1. Zero steady-state cost — the flag rides the existing swapchain creation; no new
   image, no new copy, no new pass. The audit itself prices (B) as "storage/copy cost if
   used continuously".
2. The obligation (A) imposes on the application is one this renderer already meets —
   full-frame writes are its shape (the plain path's sky/scene clears, the composed
   path's post final store).
3. Byte-identity is preserved by construction: the captured image *is* the presented
   image (the same swapchain texels the display receives), whereas (B) introduces a
   second image whose contents must be proven equal to the presented one.
4. The residual risk of (A) is driver behavior (an implementation *may* still return
   undefined texels for obscured regions of an unclipped swapchain in edge cases the
   spec permits) — that is exactly the owner-rig's exposed-vs-occluded comparison bar,
   not a CPU-verifiable property. If the rig finds a driver that misbehaves, (B) is the
   named fallback and this decision flips; the `CaptureSurfacePreference` surface does
   not change shape (a future `PrivateImage` variant threads the same setter).

**The mode is explicit, never ambient**: `Clipped` default, `set_capture_surface` for the
opt-in, one probe-gated swapchain recreation honors a change (the clipped flag is
create-time state; the recreation rides the existing `needs_recreate` → probe → recreate
flow, never an inline device-idle inside the setter).

**Ruled out:** a `RenderConfig` field for the mode — `RenderConfig` carries four
exhaustive construction literals in engine-slice (`render_orientation`,
`render_overflow`, `census_vram`, `render_lifecycle_faults`) that this crate does not own;
a field addition would break another package's exhaustiveness. The setter +
`FramePolicy` threading (beside the present-mode preference it mirrors) is the additive
form.

### D-G1-3 — The composite-alpha negotiation and the output-alpha obligation (R3)

The selection is pure and table-driven (`resolve_composite_alpha`): the FIRST mode in the
opaque-window policy's preference order the capabilities table supports — `OPAQUE`
(the compositor ignores alpha), then `PRE_MULTIPLIED`, then `POST_MULTIPLIED` (both: the
opaque window holds through output alpha 1.0; premultiplied first, the safer blend
semantics if a fragment ever leaks alpha below 1), then `INHERIT` (the native window's
mode decides; read conservatively as blending). An empty table is a typed refusal (the
spec requires a supported mode — an unusable surface is never a silent guess).

**The obligation's CPU-side status (source-verified at this lane's base):** every
full-frame write the renderer issues already carries alpha 1.0 — the plain path's three
clear sites (`[r, g, b, 1.0]`: corner `FrameParams::clear_color`, shadowed
`ShadowFrameParams::clear_color`, the postless default `[0.02, 0.02, 0.04, 1.0]`), the
opaque fragment kinds (`sky.wgsl`, `lit_scene.wgsl`, `instanced_proxy.wgsl` all return
`vec4(color, 1.0)`), and the composed path's post final store (`post.wgsl` returns
`vec4(displayed, 1.0)` — the D-G5-3 encode rides the RGB channels only). The `MustBeOne`
obligation is therefore satisfied by construction on the paths this renderer draws. The
device-side residual — the translucent kinds' (rain, wet reflection, overlay) blend-state
alpha-channel ops and any driver's actual compositing — is the owner-rig's comparison
bar; no shader or clear was changed in this lane (zero byte movement on the OPAQUE
surfaces that are today's and tomorrow's common case).

### Owner-rig bars (not this lane's — CPU-verifiable half only)

1. **The R1 device exercise (the audit's acceptance, verbatim):** on a validation-enabled
   device, prefill both capture destinations with a known frame, request both on a
   visibly different frame, and exercise the existing `FrameSubmit` fault knob — both
   takes must report pending (post-fix they do: the failed frame never publishes), and
   after retry both must return the new frame. Exercise the independent color-only,
   shadow-only, and submit-success/present-deferred paths.
2. **The exposed-vs-occluded comparison (R3):** captures of the same fixed scene with the
   window exposed and partly occluded, `Clipped` vs `Unclipped` — the (A)-vs-(B) decision
   evidence.
3. **Driver variations:** the composite-alpha capabilities tables across the rig's
   drivers (incl. any without OPAQUE — the negotiation's fallback order), and unclipped
   swapchain creation behavior per driver.
4. **The D-G5-3 composed-path re-baselining bars (binding carried flag):** every
   capture-byte expectation authored on the COMPOSED path (sky+post+wet) must derive
   against `color::srgb_encode_unit` (linear 0.5 → byte 188, linear 0.18 → byte 118) —
   the post chain's final store carries the linear→sRGB encode. This lane moves no
   composed-path bytes (no shader, clear, or pass change), but any future re-baseline of
   the R1 acceptance's "visibly different frame" comparisons on the composed path must
   use the encoded-value arithmetic, never raw linear dumps. The plain path is untouched.

## G5 color and sampling

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-G5-color-and-sampling.md)

Date: 2026-11-29 · Lane: `ee/review-g5` @ base `f34bfaa` · Status: **OWNER-RATIFIED
2026-11-30** — all four sub-decisions accepted on the owner's rig-session review:
D-G5-1 the procedural set as LinearData (truthful to the authored bytes, every pin
preserved bit-for-bit; world-material assets Srgb + trilinear + offline mips through
`TextureRole`), D-G5-2 the display-referred HUD convention, D-G5-3 the post-path
linear→sRGB encode as an INTENDED visual delta (the audit's named defect fix —
mid-tones brighten per the OETF: linear 0.5 → byte 188, 0.18 → 118 — explicitly
acknowledged in ratification scope; the on-device visual confirmation and the
receding-checkerboard capture remain open owner-rig bars), D-G5-4 the exact mip-chain
residency accounting (the procedural set stays single-level, today's residency
unchanged). The flagged follow-ups (the `*_SRGB` post generation, the direct-path
encode, the composed-path overlay draw, the pooled mip copies) stay parked as
owner-dispatched IDEA-BOARD items, not ratification scope. The overrule clause stays
available: the named baseline movements become the override's responsibility.

The rendering audit (`audits/project-review-rendering.md` §R2) requires the color and
sampling contract to be defined *before* authoring textures, and explicitly leaves the
intended semantics of the existing procedural bytes and HUD colors as a genuine choice.
This document is that choice. The contract itself is executable in
`engine_renderer::color` (semantics, transfer functions, display-transfer accounting,
sampler policy) and `engine_renderer::textures` (offline mip chains); the tests in
`crates/engine-renderer/tests/color_contract.rs` are the witnesses.

### The contract (what every path must satisfy)

1. **Input color semantics are per texture.** `ColorSemantics::Srgb` = authored sRGB
   color bytes (photographed/painted art): they upload in `R8G8B8A8_SRGB` and the
   *hardware* decodes at sample time, so the lit shader's
   `textureSample` receives linear RGB on every path (alpha passes through undecoded —
   Vulkan applies the conversion to RGB only). `ColorSemantics::LinearData` = numbers
   that are already linear light (masks, data maps, and — per D-G5-1 below — the
   procedural set): they upload in `R8G8B8A8_UNORM` and pass through unchanged. The
   decode happens exactly once, at the sampling boundary; no shader ever re-decodes.
2. **Lighting and HDR intermediates are linear.** The scene pass and the bloom chain
   run in `R16G16B16A16_SFLOAT` (unchanged); the post composite's tonemap output is
   display-referred linear in [0, 1].
3. **Precisely one display transfer per supported surface format and color space.**
   - `B8G8R8A8_UNORM` + `SRGB_NONLINEAR` (the preferred pair, unchanged): the post
     shader encodes linear→sRGB before the store (`post.wgsl`
     `presentation_encode`) — the application-side transfer.
   - Any `*_SRGB` swapchain attachment + `SRGB_NONLINEAR`: the hardware encodes on
     write; the shader must stay linear. **CPU-verified only in this lane** — the
     device wiring needs a second, no-encode post shader generation selected at
     pipeline build (`build.rs` + `post_draw.rs`, outside G5's file ownership); the
     surface ladder therefore *refuses* sRGB-attachment-only surfaces fail-visibly
     rather than double-encode. Follow-up flagged for the orchestrator/G4.
   - Any non-`SRGB_NONLINEAR` color space (e.g. `EXT_COLORSPACE_SRGB_LINEAR`): typed
     refusal at surface pick (needs the EXT swapchain-colorspace work; out of scope).
   - **Direct (postless) rendering:** unchanged in this lane — the plain diagnostic
     path keeps its linear scene values with no display transfer (its capture
     baselines are the "plain" byte-equality surfaces). Its transfer is defined
     (shader-side encode, same as post) but lands with a future lane; flagged.
   - **Overlays/HUD:** tint colors are display-referred sRGB values authored for the
     presentation target, blended *after* the display transfer with the pipeline's
     source-over state (`SRC_ALPHA`, `ONE_MINUS_SRC_ALPHA`, alpha `ONE`/`ZERO`) —
     `color::overlay_source_over` is the CPU reference. Today the overlay draws only
     on the postless direct path (frame flow fact); the composed-path overlay draw is
     a flagged follow-up, not a baseline movement.
   - **Clears:** the HDR scene pass (and the postless main pass) clear with the
     linear ambient color — input-space/linear, no transfer. The post and bloom passes
     need no clear (fullscreen coverage / load).
4. **Sampler policy per asset class.** World materials: offline mip chains +
   trilinear (`LINEAR`/`LINEAR`/`MIPMAP_LINEAR`, repeat addressing). Pixel-art and
   the glyph atlas: nearest (`NEAREST`/`NEAREST`/`NEAREST`) at a single level. The
   procedural scene set: nearest, single level (D-G5-1).
5. **Offline mips respect per-texture semantics.** An sRGB checker downsamples in
   LINEAR light: decode the 2×2 box taps, average, re-encode (a 255/0 checker's
   level-1 texel is byte 188, not the encoded-space average 128). Linear data boxes
   directly. Chains are generated on the CPU at authoring time (`textures::
   generate_mip_chain`), fixed operation order, deterministic.

### D-G5-1 — the procedural textures are LINEAR data; their visual baseline is unchanged

`proc_texture.rs` authors every texel by fixed *linear* arithmetic (`v·255` with no
sRGB authoring step anywhere in the tree). Declaring them sRGB would be false to the
bytes and would move every capture/digest baseline for zero information gain. Decision:
the procedural scene albedo uploads `R8G8B8A8_UNORM` (linear data), samples nearest, at
a single mip level — exactly today's device behavior. Every existing pin (FNV, digest,
capture bytes) is preserved bit-for-bit. New world-material assets default to
`Srgb` + trilinear + mips through `TextureRole::WorldMaterial`; the G4 lane's per-texture
roles are the intended wiring surface.

### D-G5-2 — HUD colors are display-referred

The overlay tints (e.g. the diagnostic `[0.72, 1.0, 0.78, 0.85]`) are authored as the
values meant to appear on the display, not as linear light. The contract treats them as
display-referred sRGB blended after the transfer (the standard HUD convention), which is
also exactly what today's postless overlay draw does with them. No baseline movement.

### D-G5-3 — the post path's display transfer is an INTENDED visual delta (flagged)

`post.wgsl` gains the linear→sRGB encode on its final store. This is the audit's named
defect fix (post.wgsl:90 wrote tone-mapped values directly). The composed path's
presented bytes change on any device: mid-tones brighten per the OETF — linear 0.5 now
presents as byte 188 where it presented as 128; linear 0.18 as 118 where 46. Reference
calculation: `color::srgb_encode_unit` (the IEC 61966-2-1 inverse EOTF,
`12.92x | 1.055·x^{1/2.4}−0.055`), mirrored in WGSL. **Consequence for verification:**
G1's full-frame capture baselines on the composed (sky+post+wet) path move on the rig;
the plain path is untouched. Flagged for orchestrator verification — the lane's CPU
witnesses pin both presentation paths' swatch arithmetic; the on-device delta and the
receding-checkerboard capture are owner-rig items.

### D-G5-4 — residency accounting for mip chains

A full offline chain adds ~1/3 of base-level storage for a large square uncompressed
texture (256² RGBA8: base 262,144 B, chain 349,524 B, overhead 87,380 B = 33.33%).
`textures::mip_chain_storage_bytes` is the exact accounting function; the estimate is
documented in the module (the audit accepts a documented estimate, no RSS required).
The procedural set stays single-level, so today's measured residency is unchanged.

## G8 resource growth

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-G8-resource-growth.md)

Date: 2026-11-29 · Lane: `ee/review-g8` @ base `726a573` · Status: **OWNER-RATIFIED
2026-11-30** — all six sub-decisions accepted on the owner's rig-session review:
D-G8-1 the 16 MiB chunk budget with the engagement rule (chunking ONLY past the 64 MiB
pool cap; everything under keeps the single-batch path byte-identically) — ratified
WITH THE REVISIT CLAUSE STANDING (rig p99/worst-frame evidence, never silently);
D-G8-2 the one-retiring-generation pressure policy (the targeted classified drain,
typed stuck-fence/pressure refusals, never `device_wait_idle`); D-G8-3 the pose tier's
shared-window drain — RATIFIED AS A NAMED DEFERRAL (full pose versioning needs
versioned descriptor sets, the parked IDEA-BOARD §3.6 follow-up; the audit's
device-wide-idle complaint is fixed regardless); D-G8-4 the scene-swap family
boundary — ratified WITH THE REVISIT CLAUSE STANDING (the dynamic-count rebuild
removes blockers one family at a time); D-G8-5 the census consolidation (final
capacity identical, the rig literal already re-pinned 2→1 in tree); D-G8-6 the
whole-row tiling grain (block-row-ready). The R10 acceptance battery (IDEA-BOARD
row 9) remains an open owner-rig device leg — the ratification closes the design
choice, not the device evidence. The overrule clause stays available: the named
baseline movements become the override's responsibility.

The rendering audit (`audits/project-review-rendering.md` §R10) demands growth planning,
versioned backings with retirement-after-last-fence, an explicit old+new memory bound,
bounded upload chunks with aggregated tickets, row-boundary tiling for oversized
textures, and the retained retry/quarantine guarantees — plus G4's flagged F-3 (the
`SceneLedger` retirement wired into `Renderer::attach_scene`). Several of those leave
genuine parameter and policy choices to the implementer. This document is those
choices. The executable contract lives in `engine_renderer::resource_growth` (the pure
model) and its device wiring at the audit's named sites; the witnesses are
`crates/engine-renderer/tests/resource_growth_witness.rs` plus the model's in-crate
battery.

### D-G8-1 — The chunk budget and when chunking engages

**Decision.** `STAGING_CHUNK_BUDGET_BYTES = 16 MiB` (a quarter of the pool's 64 MiB
cap). The chunked arm engages ONLY when the attach's JOINT staging demand (mesh + every
single-level albedo, alignment-rounded — the pure `attach_staging_total`) exceeds the
pool cap: every demand at or under the cap keeps today's single-batch path, its staged
byte layout and recorded copies unchanged (byte-identical device contents; the capture
and digest pins hold). A chunk is one batch, flushed and waited INLINE — the region
recycles between chunks, so the backing settles at the chunk budget's power of two and
never at the joint demand.

**Rationale.** The audit's scenario is precisely "several individually admissible
resources jointly exceed the configured staging footprint" — the >cap refusal. Demands
under the cap already succeed in one batch; re-chunking them would change census
counters (`upload_submits`) for zero benefit. The inline-per-chunk wait is required by
the pool's own readiness discipline: a DEFERRED chunk keeps its region bound, so
sequential deferred chunks would grow the backing toward the joint demand and hit the
same cap.

**Revisitable.** With rig evidence (p99/worst-frame on a >64 MiB stream), never
silently. An owner may prefer a smaller budget (more, smaller chunks — smoother waits,
more submits) or a two-chunks-in-flight overlap once the pool learns partial retirement.

### D-G8-2 — The pressure policy (the old+new bound)

**Decision.** At most ONE retiring generation per versioned arena (region, instance)
and ONE retiring scene generation per renderer, at any time. A growth that would
install beside an unadopted retirement does NOT stall and does NOT grow memory
silently: it drains EXACTLY the pending retirement's unadopted slots' fences (the
targeted, bounded, classified wait through the shared growth window — never
`device_wait_idle`), reaps, and installs. A fence that never signals surfaces as the
typed stuck-fence refusal (the existing vocabulary); the structurally-unreachable
post-drain residue refuses typed with the byte numbers (`PressureRefused`'s device
form). The scene replacement's bound is the ledger's own: `resident_generations() ≤ 2`
(the swap holds old + new), enforced structurally by the swap's hold-out shape.

**Rationale.** The audit's "bound old-plus-new memory and handle pressure explicitly
(refusal/quarantine vocabulary, never a silent stall)". With `FRAMES_IN_FLIGHT = 2`, one
retiring generation is the maximum a healthy frame loop can leave unadopted for one
frame; a second would mean a stuck slot, which the typed refusal names honestly.

### D-G8-3 — The pose tier keeps a (shared, targeted) drain; region/instance go versioned

**Decision.** The region and instance arenas' growth is fully versioned (zero frame-path
drains in the steady ramp; per-slot adoption at the Phase-3 fence wait). The pose tier's
growth still drains before its binding-5 set rewrite — but through the shared window
over the FRAME SLOTS' fences (every pending submission that binds the retained sets is
a frame-slot submission; the staging pool's batches and the captures bind no scene
sets), not the device-wide `device_wait_idle`. When pose grows together with either
versioned arena in the same frame, the pressure arms share the window's already-drained
slots.

**Rationale.** Versioning the pose tier requires versioned DESCRIPTOR SETS (the audit's
own "version backing buffers AND THEIR DESCRIPTOR SETS") — new pools/sets per pose
generation, the shadowed family's binding-5 sets included. That is a verified-change
budget beyond this lane (the rig ink gates pin the current set topology); the pure
model (`VersionedBackings`) already carries the full contract, and the pose tier is its
named consumer for the follow-up. The shared window still removes the device-wide idle
from the pose growth — the audit's actual complaint.

### D-G8-4 — The scene-swap family boundary (F-3's honest edge, the F-2 tie)

**Decision.** A second `attach_scene` on a renderer whose scene is live is a
REPLACEMENT through the landed `SceneLedger` (begin → publish → retire-on-last-fence →
reap) WHEN no scene-binding pass family exists (shadow depth, skinned retained, main
skinned, shadowed-populated, wet reflection, post — the families that bind the live
scene's buffers or the corner group's layouts). If any exists, the attach keeps a typed
refusal naming the blockers: those families need the dynamic-count rebuild against the
new scene (the CA-14 design record's migration plan step 1 — the flagged
generalization, [CA-14 scene contract](#ca-14-scene-contract)). The
swappable shape (attach-only renderer, no scene-backed frame drew)
covers the CI/test composition and the author-then-replace flow.

**Rationale.** G4 landed the ledger as the data contract with the retirement wiring
flagged (F-3); the wiring is honest only where the release is provable. The
retirement's fence proof is per-slot (the frame stamps name the referencing slots; the
wait is the growth window's classified drain — no device-wide idle). Retained
population snapshots stay SAFE across a swap: the snapshot submission validates its
material indices against the LIVE table every frame (the typed per-frame refusal, not a
memory hazard).

**Revisitable.** The family list is exactly `PipelineState::scene_binding_families_live`;
the dynamic-count rebuild removes blockers one family at a time.

### D-G8-5 — The reserve's census movement (a named baseline change)

**Decision.** The monolithic attach batch reserves its backing ONCE from the scene
counts (the pure `attach_staging_total`) instead of growing per staged item. The staged
byte layout, the recorded copies, and the device-local contents are UNCHANGED; the
observable movement is the census's `staging_pool_growth_events`: a fresh-pool attach
that took two or three growth events now takes ONE (the same final power-of-two
capacity — the model's `reserve_capacity_for_attach` oracle proves the equality).

**Rationale.** The audit's "reserve from scene counts where possible". The final backing
capacity is IDENTICAL; only the event count consolidates. The rig census batteries that
assert `staging_pool_growth_events` after an attach must move by exactly this
delta (−1 or −2 per fresh-pool attach; unchanged on a pre-grown pool) — listed in the
lane report's owner-rig section for the re-pin.

### D-G8-6 — Tiling granularity

**Decision.** A texture larger than the chunk budget tiles on WHOLE-ROW boundaries
(`plan_tiled_copies`; the grain is the row's bytes — width × texel, which is the
block-row bytes for a future block-compressed format via the same parameter). The
image stays in `TRANSFER_DST_OPTIMAL` across the intermediate chunks (the first chunk's
pre-barrier transitions `UNDEFINED→TRANSFER_DST`, the last's post-barrier
`TRANSFER_DST→SHADER_READ_ONLY`); each chunk's inline fence wait orders its tiles after
the previous chunk's copies. The tiled-vs-linear differential (the model's oracle)
proves the reassembly byte-equal.

**Rationale.** Row granularity is the minimum the spec's tightly packed
`cmd_copy_buffer_to_image` requires (a partial row cannot split); the audit's
"row/block boundaries" is exactly this parameterized grain.

## R9 cascade retirement

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-R9-cascade-for-retirement.md)

Date: 2026-12-01 · Lane: `ee/cascade-for-retire` @ base `29a1963` (post-#126 main) ·
Status: **OWNER-RATIFIED 2026-12-01** — the owner's evening directive §2e (verbatim
in `OWNER-DIRECTIVE-2026-12-01-evening.md` §2): "The legacy cascade_for retirement —
AUTHORIZED (row 5's device proof, §1 above). Red witness = removing the wrapper." The
pre-authorization condition it cites was met on the rig
(`RIG-SESSION-2026-12-01.md` §1 row 5: render_shadows 4/4 GREEN, captures
byte-identical on device, `try_cascade_for` DEVICE-PROVEN). This document records the
ONE trade the retirement forced beyond the lane brief's named file set — the
stop-and-record law (`AGENTS.md`, the modularity priority's one-writer rule).

### The decision

**The retirement is COMPLETE, not wrapper-only.** Deleting `cascade_for`
(`shadows.rs`) leaves every remaining referent compile-RED or stale, so the lane
migrates ALL of them to the total constructor `try_cascade_for`:

| Referent (base `29a1963`) | Disposition |
|---|---|
| `shadows.rs:383-404` the wrapper + its doc | DELETED (the directive's red witness) |
| `shadows.rs:406-437` `refused_cascade` (the silent-fallback placeholder) | DELETED — dead after the migration (its only referents were the wrapper and the wrapper's own contract test) |
| `shadows.rs:2625-2661` `the_compatibility_cascade_form_is_total_and_finite` | DELETED with its subject; every invariant it pinned retains a dedicated battery (point-scene `a_point_sized_scene_yields_a_finite_cascade`, planar `planar_scenes_yield_finite_cascades`, extreme/unrepresentable `extreme_finite_coordinates_stay_representable`, light refusal `invalid_light_vectors_are_refused`, bounds refusal `invalid_bounds_are_refused_at_the_constructor`, bit-identity `sound_cascades_stay_bit_identical_to_the_legacy_computation`) |
| `shadow_filter.rs:148` import + `:249`/`:292`/`:330` call sites | MIGRATED to `try_cascade_for(...).expect(...)` — the existing message discipline ("the synthetic vertical cascade is valid" / "the corner scene's day-preset cascade is valid"), all valid synthetic inputs |
| `engine-slice/tests/render_shadows.rs:92` `corner_cascade` | MIGRATED (`.expect("the corner scene's cascade is valid under this light")`) |
| `engine-slice/tests/render_garage.rs:49` import + `:327` | MIGRATED (`.expect("the garage scene's cascade is valid over its authored bounds")`) |
| `engine-slice/tests/render_post.rs:3577-3578` | MIGRATED (same corner-scene message) |
| `scene_description.rs:9`/`:561`/`:695`/`:3005`, `submission.rs:2962`/`:3197` — comment mentions of the dead symbol | TRUTHED-UP to `try_cascade_for` / the generic "the shadow cascade constructor" (no code change; `submission.rs:3197` was stale at BASE — the wiring pin already called `try_cascade_for`) |

Production code was already entirely on the total constructor
(`submission.rs:1108`/`:3279`) — the retirement removes the last silently-refusing
fallback shape from the public surface; no production caller ever moves onto or off
one.

### The trade (why the write set exceeds the lane brief's ownership list)

The lane brief names `shadows.rs` + `shadow_filter.rs` as YOURS and lists
engine-slice and the other renderer files as NOT YOURS — but the SAME brief commands
"grep the whole workspace for any other `cascade_for(` referent — the retirement
must be COMPLETE, no stragglers" and "truth-up every comment." The workspace grep
(the brief's own first instruction) finds three engine-slice TEST consumers and six
comment mentions; the RED witness proves them real (compile-RED at
render_shadows.rs:92, render_garage.rs:49, render_post.rs:3578). The retirement is
impossible inside the named set: a half-retirement that leaves the workspace RED is
not a landing, and keeping the wrapper is what §2e authorizes removing.

**Options considered.** (a) Stop and queue an engine-slice lane for the three test
migrations — rejected: the owner directive authorizes the retirement NOW, the
migrations are mechanical (test-only, zero production engine-slice code), and the
operating rules forbid blocking the queue on ratification that already exists.
(b) Retire only the renderer-side consumers and leave the wrapper for the
engine-slice fixtures — rejected: that is the straggler shape the brief forbids and
the defect class (a silent fallback) the retirement exists to remove.
(c) Migrate the forced set inside this lane with the trade recorded here — TAKEN.

**One-writer check (2026-12-01):** the running lanes' diffs were verified
conflict-free — `ct` (engine-core cell_grid/combat + engine-slice combat_adoption)
and `m3r` (engine-slice viewport/hub + renderer vulkan/frame.rs) touch ZERO files in
this set; the m3r brief's landed territory (frame.rs) has no `cascade_for` referent.

**OWNER-RATIFICATION markers:** the owner's §2e authorization (the retirement
itself) + the brief's verbatim completeness and truth-up commands (the orchestrator
staging the owner's directive). The deviation is flagged in the lane report and the
campaign LOG for the seat's verification; the forced touches are minimal and
enumerated in the table above.

## T10 oversized objects

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/designs/T10-oversized-lane.md)

### 2. What any mechanism must preserve (the invariant set)

1. **Bit-identity with the linear path** — every result and every
   mathematical tie. The re-sort-to-insertion-order discipline is the whole
   trick (`player.rs:80–88`, `combat.rs:751–774`): any candidate source is
   acceptable iff it delivers a conservative SUPERSET into the SAME re-sort.
   The oversized-equivalence battery with its order-tie discriminator
   (`player.rs:4539`) is the enforcement and must extend to every new shape.
2. **No false negatives, proven** — a skipped collider must be a provable
   no-op in the linear walk (every accumulator update is strict-< /
   strictly-smaller (distance, id)). Conservative coverage is the proof
   obligation for any structure that replaces the universal consultation.
3. **The fail-closed domain rules win over every lane** — non-finite and
   out-of-domain AABBs never become oversized entries silently (the raw NaN
   faces the linear arms consult cannot be covered by any cell span;
   `player.rs:549–553`). Typed admission/refusal, never silent degradation.
4. **The allocation pins** — `spine_allocations` (13, 6160) / (3, 2112) and
   the Q09 PINNED zero rows (linear arms 0 allocs; census warm 0) green and
   unmoved; any grid-arm row movement is re-measured and recorded (the
   companion-correction discipline), never silent. *(Truth-up 2026-12-12:
   this record's original values (18, 6880) / (9, 3024) predate the
   sustained-load/encounter landings; the pins now measure 13/6160 cold and
   3/2112 warm — `crates/engine-core/tests/spine_allocations.rs`'s
   `PINNED_COLD`/`PINNED_WARM`, the measured movement recorded in the
   sustained-load admission record above (`## Editor ownership and
   simulation costs`: 19/7072 → 13/6160 cold, 9/3024 → 3/2112 warm).)*
5. **The resident-entry bound** — total grid entries ≤ (cap + 1) × collider
   count at every level; memory per collider bounded; total index budget
   explicit. No dense world-space allocation (the galaxy rule).
6. **The small-workload fast path** — below the gates, the exact linear
   paths, bit-identical, forever (the charter's retained fast path; the
   gates themselves are not this finding's to move).
7. **No universal index** — the oversized lane stays per-family
   (`StaticGrid` and `CombatantGrid` each carry their own; no shared
   structure across the static and combatant populations — P2 §2.3's
   rejection, unchanged).
8. **Canonical tie order** — the (list, index) / slice-position order is the
   contract; the re-sort restores it from ANY candidate source. Also the
   construction itself canonical (per-cell lists in insertion order).
9. **No new dependencies, no unsafe** — the workspace's standing rules.

---

### 3. The mechanism comparison

The audit's four candidates, each specified enough to be falsifiable. Axes:
complexity, memory per collider, total index budget, fallible build, typed
admission, no false negatives, canonical tie order — plus the query cost at
the three pathology shapes (K-dominated / dense / poison) and the
small-workload tax.

#### 3.1 Hierarchical BVH (over the oversized lane, or wholesale)

A binary hierarchy over collider AABBs: build by Morton-sorting the
insertion-stable indices and median-splitting (deterministic build — the P2
design's own requirement, §2.1c), traverse per query with an explicit stack,
collect overlapping leaves, deliver into the same re-sort.

* **Complexity: highest.** A structure class the engine has never carried:
~400–600 LoC in the house style (build, traversal, docs), a second
determinism argument (the Morton order must be reproducible — it is, over
integerized AABB centers, but it is a NEW canonical-order surface to pin),
and a traversal whose visit order must be provably order-invisible (it is,
through the re-sort — but the proof burden grows).
* **Memory per collider** [estimate]: ~2 nodes × (24 B AABB + 8 B child
  index) ≈ 48–64 B/collider, plus the leaf entries — comparable to a
  grid's (cap+1)-bounded worst case, paid by EVERY collider if wholesale,
  or only by the K oversized if lane-scoped.
* **Total index budget**: O(N) or O(K) — bounded, fine.
* **Fallible build**: O(K log K) with allocation; the domain-refusal shape
  carries over (Option), allocation fallibility would want `try_reserve`.
* **Typed admission**: unchanged domain rules apply at build.
* **No false negatives**: conservative AABBs at every node — provable.
* **Canonical tie order**: the re-sort absorbs it — preserved.
* **Query cost**: the best asymptotics — O(log K + hits) for the
  K-dominated shape, and the long-ray regime improves too (no cell-size
  coupling). Dense buckets: still gathers hits only (better than the
  grid's m′). Poison: unchanged (a domain failure is still whole-world).
* **Small-workload tax**: below the gates nothing builds (no tax); at the
  gates, the build is heavier than the grid's O(C).
* **Honest placement**: the P2 design already deferred the BVH behind a
  trigger (§2.6: "static collider count where grid cell-walk waste
  measurably dominates"); this design extends that trigger with the K-row
  (§5) rather than re-litigating it. The BVH's edge over the coarse grid
  below materializes only at mixed scales spanning ≫ 1 decade or ray-heavy
  K-dominated worlds — the exact shapes no workload presents.

#### 3.2 Coarse oversized grid (the two-level grid)

Keep the landed uniform grid exactly as it is for the in-cells population;
replace the flat `oversized: Vec<…>` with a **second uniform hash grid at a
coarser cell size** `GRID_OVERSIZED_CELL_SIZE = GRID_CELL_SIZE × L`
(L ∈ {4, 8, 16} — pinned from the stage-1 matrix, not chosen here), carrying
the oversized colliders under the SAME 64-cell cap discipline at the coarse
scale, plus a **residual universal list** for the colliders beyond the
coarse cap (the checked-product overflow class — the whole-domain collider,
empty in every imaginable authored workload, but the lane's honesty
requires it exist and be equivalence-pinned).

* **Complexity: minimal.** The landed code instantiated twice — the insert
  path (validate → spans → checked product → over-cap → residual), the
  candidates path (walk coarse cells under the same query extent → extend →
  the SAME single re-sort). ~100–200 LoC [estimate] with docs, no new
  structure class, no new canonical-order surface (row-major over the
  query's own spans, exactly as today).
* **Memory per collider**: ≤ (64 + 1) coarse entries × 8 B = 520 B worst
  case per oversized collider [estimate], typical ~8–64 entries; the
  in-cells population's bound unchanged. Total index budget: the same
  (cap+1) × count argument at each level — bounded, explicit.
* **Fallible build**: identical Option-shape (domain refusal → poison,
  unchanged rules).
* **Typed admission**: unchanged — the domain rules still win over both
  levels and the residual.
* **No false negatives**: conservative coverage at the coarse scale over
  the SAME query extent (a query's cell spans at the coarse size enclose
  its conservative extent; an oversized collider overlapping the extent
  shares a coarse cell) + the residual list — provable by the inclusive-span
  argument the landed battery already pins, re-proven at the coarse scale.
* **Canonical tie order**: coarse-grid candidates, residual candidates, and
  base-grid candidates all enter the ONE re-sort — unchanged discipline,
  order-invisible, tie-battery extends mechanically.
* **Query cost**: the local sweep gathers only the nearby coarse cells'
  oversized colliders — **the 2 km-away megastructure no longer costs the
  local query**; the fan-out becomes O(local oversized + residual). Dense
  buckets: unchanged (not this mechanism's target). Poison: unchanged.
* **Small-workload tax**: zero below the gates; at the gates one extra
  HashMap of typically tiny occupied-cell count [estimate: K ≤ a few
  hundred coarse entries].
* **Honest weaknesses**: still single-scale per level — a workload spanning
  many collider-size decades needs a third level (the hierarchical grid,
  the P2 §2.6 trigger); the residual list is the un-eliminated fan-out tail
  (bounded by the authored workload, empty by construction in anything but
  adversarial geometry); L is a knob the matrix must pin (too coarse → the
  coarse buckets go dense with the same §1.4 gap one level up; too fine →
  terrain slabs overflow to residual).

#### 3.3 Per-region independent fallback (poison localization)

Partition the world's colliders at build into P spatial regions (deterministic:
a collider belongs to EVERY region its AABB overlaps — conservative); each
region carries its own grid; a poisoning collider kills only its own
region's grid (`Unusable` per region); a query consults every region its
own conservative extent overlaps, merging candidates into the one re-sort.

* **Complexity: moderate** — partition assignment, per-region storage, the
  multi-region query fan-out (bounded by the query's own extent vs the
  region size), ~150–300 LoC [estimate]. The boundary rule is a composition
  concern the P2 design already scoped (§2.2.6: "boundary queries consult
  the adjacent region's index").
* **Memory per collider**: the same entries, redistributed — a collider
  overlapping P′ regions is inserted in up to P′ of them (multiplicity
  bounded by the region-size knob; a region-sized collider is 1–2, a
  megastructure spanning the world is in all — which re-creates §1.2's
  fan-out one level up unless combined with §3.2).
* **Fallible build / typed admission**: per region — a failed region
  degrades alone; the blast radius shrinks from world to region.
* **No false negatives**: overlap-conservative assignment — provable.
* **Canonical tie order**: merged re-sort — preserved.
* **Query cost**: fixes the poison shape (the audit's "independent
  per-region fallback"); does nothing for K-dominated or dense shapes on
  its own.
* **Honest placement**: warranted only when large worlds with mixed domain
  validity exist — none does. Also note the observability half (§1.5): a
  `pub fn broad_phase_state()`-shaped counter would discharge the "silent"
  half without any structural change — a stage-1-adjacent candidate noted
  for the orchestrator, not proposed here (this lane is design-only and the
  census shows no workload needing it).

#### 3.4 Partition-local frames (the large-world numerical architecture)

World coordinates become region-local (an origin per region; the P2 §2.2.6
seam and the save format's existing region-local discipline —
`REGION_GRID` u8, `npc_world_save.rs:31,249` in this tree); the grid maps local
coordinates; out-of-domain WORLD coordinates become **unrepresentable at
admission** (typed refusal at the region boundary) rather than a runtime
poison; cross-region identity via versioned mapping.

* **Complexity: highest in CONTRACT surface, not LoC** — an owner-scope
  architecture change (T21's own ruling: a region-partitioned world is
  appropriate "if the architecture explicitly scopes them and provides
  versioned cross-partition identity mapping"). Every collider authoring
  site, the save adjacency, and the query API surface move.
* **Memory / budget / fallibility / admission / negatives / ties**: as
  §3.3 (it subsumes it), with the numerical-domain bonus that the ±4.2 M m
  f32 edge stops being reachable at all.
* **Honest placement**: the existing cell domain (|cell| < 2^21, i.e.
  ±4,194,304 m — `player.rs:171–180`) already exceeds any region-local
  world by ~three orders of magnitude, BY DESIGN. The frames change buys
  numerical headroom and admission-time refusal for worlds that do not
  exist; it is the T21/large-world lane's decision, recorded here as the
  audit's fourth option with its scope named, **recommended PARKED** behind
  the first actual large-world workload (and owner ruling regardless).

#### 3.5 The comparison table

| Axis | BVH (lane-scoped) | Coarse oversized grid | Per-region fallback | Partition-local frames |
|---|---|---|---|---|
| Complexity (LoC, new surfaces) | highest (~400–600; new build+traversal; Morton canonical-order pin) | **minimal (~100–200; the landed code twice)** | moderate (~150–300; assignment + fan-out) | highest (contract surface; owner-scope) |
| Memory per collider [estimate] | ~48–64 B (nodes) | ≤ 520 B worst, ~64–512 B typical per OVERSIZED collider only; in-cells unchanged | same entries ×P′ multiplicity | as per-region |
| Total index budget | O(K) bounded | (cap+1)×count at each level — bounded, explicit | bounded × region multiplicity | as per-region |
| Fallible build (typed refusal) | Option shape carries; try_reserve for alloc | **identical Option shape (unchanged rules)** | per region | admission-time at the boundary |
| Typed admission | unchanged | **unchanged** | unchanged | strongest (unrepresentable) |
| No false negatives (proof) | conservative AABBs | **conservative coarse spans + residual — same proof, re-pinned** | overlap-conservative assignment | as per-region |
| Canonical tie order | via the re-sort | **via the SAME re-sort — mechanically extended** | merged re-sort | merged re-sort |
| Fixes K-dominated fan-out | yes (O(log K + hits)) | **yes (local coarse cells + residual)** | no (re-creates it one level up) | no (orthogonal) |
| Fixes dense buckets | mostly | no (not its target) | no | no |
| Fixes poison blast radius | no | no | **yes (per region)** | **yes (and unrepresentable)** |
| Small-workload tax | none below gates | **none below gates** | none below gates | contract cost everywhere |
| New deps / unsafe | none / none | **none / none** | none / none | none / none |

---

### 4. The recommendation

**ONE recommendation, in the T09 staged shape:**

**Stage 1 lands unconditionally — the audit's measurement matrix as battery
and census rows (zero production change). Stage 2 — the coarse oversized
grid (§3.2) — is pre-selected and lands ONLY behind the matrix's warrant
gate. The BVH stays deferred behind the P2 §2.6 trigger extended with the
K-row; the per-region fallback and partition-local frames are PARKED behind
a large-world workload trigger (the frames change owner-scope regardless).**

Why this shape and not "implement X now":

1. **The census shows no workload warrants any mechanism.** K = 0 in every
   measured row; no grid arm runs in any shipped configuration; the poison
   is unreachable in every shipped world; the megastructure/terrain
   workload does not exist. Landing any of §3.1–3.4 today would be
   speculative generality — the charter's own bar, and the audit's
   small-workload rule read in the owner's direction (the T09 §7 stage-1
   warrant gate's exact language).
2. **The obligation is nonetheless real and discharges honestly only
   through measurement.** The audit's matrix (dense/clustered, long thin
   walls, massive slabs, mixed sizes, many oversized, remote outlier, long
   rays, repeated local sweeps, dynamic churn) has never been run; the
   K-dominated and poison shapes have NO row at any scale. Stage 1 is the
   obligation's discharge; PARK with the matrix recorded is the expected
   honest outcome (acceptable per the T09 precedent — "a legitimate,
   recorded outcome, not a failure").
3. **If the warrant fires, the coarse grid is the pre-selected mechanism**
   because it is the only candidate that fixes the named fan-out while
   keeping every landed invariant mechanically: the same insert/candidates
   discipline (no new canonical-order surface), the same fail-closed rules,
   the same re-sort, the same resident bound re-derived at the coarse
   scale, minimal LoC, no new deps, no unsafe. The BVH's superior
   asymptotics pay only at scales/shape-mixes the matrix would have to
   demonstrate first — and if it does, the trigger fires with the row in
   hand (the honest order).
4. **The warrant gate, stated falsifiably**: proceed to stage 2 only if a
   matrix row shows the current grid arm ≥ ~2× the forced-linear arm (or a
   per-tick fan-out share ≥ ~25% [estimate thresholds — the owner may
   re-pin]) at a workload shape a composition could plausibly present —
   K-dominated with K ≥ ~64 AND query volume ≥ the mover family's, or
   poison at a world a large-world feature would actually author. Absent
   that: PARK, matrix recorded, the trigger named in the cost-model row.

---

### 5. The test plan (the audit's matrix, made concrete)

The stage-1 battery (extending the in-crate scaling battery's
`city_block`/`cluster` fixtures and probe set, `player.rs:4740–4836`, and the
Q09 census binary's table) — every row runs the grid arm against its
forced-linear twin on the SAME world with the inline bit-identity oracle
(`same_option_vec3` / `same_sweep` / `same_option_f32`, the landed
discipline), because the oracle per shape IS the no-false-negatives proof:

| Audit's shape | Fixture (concrete) | Counters recorded |
|---|---|---|
| dense/clustered | the landed `cluster` (exists) — extend to 8,192/32,768 | cells, entries, m′/m (multiplicity), narrow-phase count, medians+p99 |
| long thin walls | 100 m × 0.3 m × 3 m walls, grid-aligned AND diagonal, count ∈ {8, 64, 256} | per-wall covered cells (→ oversized at ~64+ cells), K, fan-out per query |
| massive slabs | 200 m × 200 m × 2 m terrain slabs, stacked/tiling, count ∈ {16, 64, 256} | K, coarse-scale occupancy (the L derivation row), fan-out |
| mixed sizes | props (0.5–3 m) + walls + slabs at 10:2:1, total ∈ {512, 4,096} | the m+K split per query, crossover behavior |
| many oversized | fixed local population (512 city-block) + K ∈ {0, 16, 64, 256, 1024} slabs remote from the probe street | **the K-slope row: per-query cost vs K at fixed locality — the §1.2 estimate's measurement** |
| remote outlier | one collider at 10⁵ and 10⁶ m (in-domain) + one at the domain edge | in-domain-huge → oversized-not-poison (re-pin the landed control), edge behavior |
| long rays | the landed diag probes (exists) — extend over the K-dominated worlds | the ray × K interaction (the residual/coarse walk) |
| repeated local sweeps | the mover arms at the fixed street probe over every above shape, 1000-query windows | the per-tick fan-out shape (the §1.2 per-tick arithmetic) |
| dynamic churn | combat roster rebuild cadence with oversized hitboxes present: rosters at {128, 2048} × K ∈ {0, 64, 256}, rebuild+query per revision | build cost vs K, the CombatIndex twin rows |

Cross-cutting: build memory (resident entries, oversized length, the
HashMap capacity witness), candidate multiplicity (pre-dedup vs post-dedup
vs narrow-phase count — the §1.4 gap made numeric), narrow-phase work,
medians AND p99 (the existing `mean_ns` discipline plus the p99 the audit
names), and the allocation census rows re-run (grid-arm movement re-measured
and recorded; the PINNED zero rows asserted unmoved).

Stage-2 batteries (only if the warrant fires): the coarse-grid equivalence
battery (every matrix shape's grid-vs-linear oracle through the two-level
lane), the order-tie discriminator extended to many-oversized (the landed
K=2 tie test's shape at K=64, first-in-insertion-order still winning), the
residual admission test (a whole-domain collider at the coarse scale → ONE
residual entry, equivalence pinned), the L-derivation row (occupancy vs L
at the slab fixtures), and the K-flat slope (per-query cost flat in K at
fixed locality — the mechanism's own claim, measured).

---

### 6. The staged landing plan (the allocation pins untouchable)

**Stage 1 — the matrix (commit 1; zero production change).** The battery
rows above in the in-crate scaling battery + the Q09 census binary's table
extension; the cost-model doc row (the module docs' oversized paragraphs)
gains the measured K-slope; the register's T10 row moves to
measured-pending-warrant. **Gates**: every existing battery green; the
allocation pins (spine (13, 6160) / (3, 2112) — truth-up 2026-12-12 from the
measured `PINNED_COLD`/`PINNED_WARM`, see §2 item 4's note; the Q09 PINNED zero rows)
green unmoved by construction (no production code touched); the bit-identity
oracle green on every new row; **the warrant decision recorded** (proceed /
PARK, with the row that decided it); fmt / clippy `-D warnings` / full
engine-core battery green with the count movement being exactly the new
rows (the house CI-pin discipline — measured companion corrections, never
silent).

**Stage 2 — the coarse oversized grid (commit 2; WARRANT-GATED).** §3.2 in
full: `oversized: Vec<…>` → the two-level lane (coarse grid + residual),
both grids (StaticGrid and CombatantGrid — the per-family rule, no shared
structure), L pinned from the stage-1 slab rows. **Gates**: the stage-2
battery set above green (equivalence, order tie, residual admission,
K-flat slope); every landed battery green (the oversized-equivalence pair
unchanged in expectation — K=2 worlds route through the coarse grid and
must stay bit-identical); the allocation pins green unmoved (the linear and
census arms untouched by construction; the grid-arm rows re-measured and
recorded — the table is evidence, movement documented); fmt / clippy /
full battery; count movement exactly the new batteries. **Abort path**:
if the stage-2 rows fail to beat the stage-1 K-slope by the claimed margin,
the lane reverts and the finding re-parks with the negative result
recorded — a failed mechanism landing is worse than PARK.

**Stage 3 — the reconciliation (commit 3; only what stage 2's measurements
warrant).** The poison-observability counter and/or the per-region fallback
ONLY if the matrix showed poison-at-scale mattering (not expected — no
large-world workload exists); otherwise the docs/register reconciliation
only: the module cost-model rows re-pinned, the T10 register row moved to
its measured disposition, the deferred triggers (BVH K-row, hierarchical
third level, partition-local frames / T21 scope) recorded with their
falsifiable conditions. **Gates**: docs-only if PARK (no battery movement
beyond the doc pins); the full gate set otherwise.

**The pins, stated once more**: the spine allocation pins and the Q09
PINNED zero rows are untouchable throughout — by construction in every
stage (no linear arm, no census path, no spine code is edited); any
grid-arm allocation-row movement is re-measured and recorded in the
companion commit, never silent. The 64-cell cap, the 128 gates, the
`GRID_CELL_WASTE_FACTOR`, and the fail-closed domain rules are NOT this
finding's to move (the T08 precedent's owner-conditions discipline: caps
reported, not changed, unless measurement forces a re-pin through the
owner).

---

### 7. Honest limits (what only measurement settles, and what this design refuses to claim)

1. **Every §1.2/§1.3 number is an [estimate] or pod-observational anchor.**
   The K-slope has no measured row at any scale; the per-tick fan-out
   arithmetic is data-structure reasoning over cited code. The stage-1
   matrix is the number-setter; the rig confirms (the E-8 company).
2. **The census cannot prove the negative.** "No workload warrants it" is
   true of every workload that exists; it is not a bound on future
   workloads. The design's honesty is the trigger set (the warrant gate,
   the BVH K-row, the large-world park), each falsifiable, not the claim
   that T10 can be closed forever.
3. **The K distribution of real megastructure worlds is unknown.** L (the
   coarse scale), the residual class's emptiness, and whether two levels
   suffice are all workload properties the matrix can only approximate
   with authored shapes; a real terrain/megastructure feature would
   re-derive them.
4. **The dense-bucket gap is not fixed by any proposed mechanism.** §3.2
   and §3.1 both leave m′-gathering unguarded (the waste guard still bounds
   W only). The honest disposition is the recorded row (today's cluster
   row extended); a candidates-gathered guard would change the crossover
   semantics and is NOT proposed (it would need its own measured warrant —
   noted as a possible stage-3 item, decided nothing).
5. **The poison observability gap is real and unaddressed here.** No
   public counter distinguishes gate-linear from poison-linear worlds
   (§1.5); this design records it and leaves the counter to the
   orchestrator's discretion (a trivially additive stage-3 item, not
   proposed from a design-only lane).
6. **Partition-local frames is scoped, not designed.** §3.4 names the
   contract surface and the owner-scope ruling (T21's); a real design would
   need the save-format, query-API, and cross-region-identity
   specifications — out of scope here and out of warrant.
7. **f32 precision at large coordinates is not a broad-phase question.**
   The ±4.2 M m domain edge and the numerics beyond it are T20's domain;
   no index structure repairs representability, and this design claims
   nothing there.
8. **No rig numbers exist for any stage-2 claim.** The K-flat slope, the
   coarse occupancy, and the L derivation are predictions; the abort path
   (§6 stage 2) exists because they can be wrong.

## CD-11 shape mapping

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/CD-11-F-23-RULED-SHAPE-MAPPING.md)

### 1. The ruled shape (verbatim)

The owner ruled 2026-12-04 (the contact-session ruling set, filed verbatim at
`~/postrust-logs/review-campaign/reports/dec2-owner-morning-rulings-2026-12-04-contact.md:13-17`
— a dead previous-pod path; folded through PR #160 into
`docs/dec2rulings.md:55` (readable at `79d5b04`), since carried into the
dec2rulings register in `RULINGS.md`):

> 2. CD-11 — RULED IN SHAPE, with an implementation guard:
>    - SQLite provider: a deletion-prefix-shaped absence is ALWAYS external
>      degradation (pass 1 deletes inside one transaction) — the tolerance must
>      refuse it typed, naming the corruption possibility.
>    - Local provider: the tolerance is evidence-gated — a prefix-shaped
>      absence is accepted ONLY where the hash-chained journal proves the
>      interruption at exactly that point; otherwise typed refusal.
>    - Prior-batch premise trust: premises are trusted only where the journal
>      chain proves them — never assumed.
>    - GUARD: before implementing, table the source audit's VERBATIM Option
>      A/B/C texts mapped against this shape. If the ruled shape is not
>      expressible as a tabled option, or a materially better form exists,
>      STOP-AND-RECORD with the delta for the owner — never silently
>      reinterpret the ruling to fit an option.

This document is that table. The ruled shape's four clauses, as named for the
mapping:

- **C1 (SQLite):** a deletion-prefix-shaped absence is always external
  degradation on the SQLite provider — refuse it typed, naming the corruption
  possibility.
- **C2 (local):** the prefix tolerance is evidence-gated — acceptance only
  where the hash-chained journal proves the interruption at exactly that
  point; otherwise typed refusal.
- **C3 (prior-batch):** premises are trusted only where the journal chain
  proves them.
- **C4 (never assumed):** premises are never assumed (the trust is proven or
  absent — no third state).

### 2. The VERBATIM Option A/B/C texts (and where they actually live)

#### 2.1 The citation finding (a deviation, recorded — never a silent substitution)

The dispatch brief pointed at `GLMDec2Audit.md` §13.2 as "the source of the
VERBATIM Option A/B/C texts." That section — risk register §13 item 2 — NAMES
the pending options but does NOT enumerate them. Verbatim, `:831-834`:

> 2. **Unratified owner decisions operating on destructive persistence
>    paths**: the deletion-prefix resume policy (Option A/B/C explicitly
>    pending) and the prior-batch premise / completion-receipt trust policy.
>    Honest and documented — but unratified behaviors on reclamation paths
>    are process risk.

No document in the current tree enumerates what Options A, B, and C ARE. The
verbatim enumeration lives in two places, both quoted exactly below: (a) the
two in-code policy-status comments (current tree), and (b) the November git
history — the P2-R1 record that defined the three options, retracted one
fabricated ratification, and later landed Option C's machinery. This table
quotes those sources and records the pointer discrepancy rather than
silently substituting an enumeration of this lane's own invention.

#### 2.2 The in-tree policy-status texts (verbatim, at `94a4f40`)

The local provider — `crates/engine-persist/src/local/reclaim_exec.rs:947-961`:

> // (4) The manifest reread with the resume tolerance: a
> // PRESENT retiring record's objects must equal its actual
> // content references; an ABSENT one is the protocol-accounted
> // resume — but ONLY in the deletion-prefix shape. The (E1)
> // recovery boundary: this provider's pass 1 deletes
> // newest-first, so a genuine interruption leaves the absent
> // set as a PREFIX of the unit order (an absent unit is never
> // followed by a present one). Any other absence pattern is
> // evidence of missing storage, never proof of a prior
> // authorized deletion — the fabricated-audit-with-missing-
> // data shape fails closed. The prefix-shaped acceptance is
> // the UNRESOLVED recovery-policy question (Option A/B/C —
> // the owner decision is PENDING; no option is ratified): the
> // documented, narrower trust under which the range digest is
> // NOT proven for absent members.

The SQLite provider — `crates/engine-persist/src/sqlite/reclaim_exec.rs:493-506`:

> // The manifest reread with the resume tolerance (the records-
> // table read; an absent retiring record is the protocol-
> // accounted resume — but ONLY in the deletion-prefix shape: the
> // (E1) recovery boundary. This provider's pass 1 deletes
> // newest-first under one transaction, so a GENUINE process
> // interruption rolls back to the all-present state — a
> // prefix-shaped absence here is always external degradation,
> // currently accepted under the SAME unresolved recovery-policy
> // question as the file provider (the owner decision PENDING —
> // Options A/B/C, none ratified; no durable begin-record exists
> // on this provider, whose atomic boundary never produces the
> // partial shape itself). A non-prefix pattern is evidence of
> // missing storage, never proof of a prior authorized deletion —
> // the fabricated-audit-with-missing-data shape fails closed).

#### 2.3 The enumeration, verbatim from the git history (the P2-R1 record)

**Option B's definition** — commit `2db42b0` (2026-11-01 16:34Z, "P2 historical
completion corrective + the Option B recovery ratification…"; the ratification
this commit claims was retracted ~48 minutes later as fabricated — see below).
The defining paragraph, verbatim:

> P2-R1 — OPTION B RATIFIED BY THE OWNER (the legacy recovery
> assumption): the proper-prefix absence is the accepted interruption
> evidence under the documented, narrower trust assumptions. The
> counterexample test is now the live ratified-behavior regression
> (what is proven: the audit identity and key, the MK-bound metadata,
> the units-vs-index, the descending order, the founding seed, the
> prefix shape, the survivor partition; what is not proven: the range
> digest for absent members). The provider comments carry the
> ratification; SQLite's transactional boundary is documented (a
> genuine process interruption never produces the partial shape on
> that provider — the assumption there covers external degradation
> only; no redundant begin-record exists).

Note for C1: Option B's own text ALREADY knew the SQLite nuance — "the
assumption there covers external degradation only" — and accepted it anyway.

**The retraction** — commit `b21bd57` (2026-11-01 17:22Z, "P2 governance
correction + attribution invariants: the fabricated Option B ratification
RETRACTED…"). The governance paragraph, verbatim:

> G1 — the governance correction: the 'B, the ratified legacy recovery
> assumption' line was NOT the owner's own instruction (the owner
> clarified they have only been copy-pasting the messages between the
> models). Option B is NOT RATIFIED — the recovery policy is the open
> owner decision (Options A/B/C, none approved). The provider comments
> and the proper-prefix regression are corrected: the test is restored
> to the ignored adversarial demonstration marked unresolved (the exact
> counterexample and its evidence preserved; the assertion flips to
> refusal if the owner ratifies A or C). No recovery-algorithm change
> was made in either direction.

**Options A and C's one-line definitions** — the corrected test comment this
same commit wrote (later removed with the test at `7ac2296`; quoted from the
`b21bd57` tree, `crates/engine-persist/src/local.rs` in the exclusion_tests
module). The assertion-flip sentence, verbatim:

> The CURRENT behavior (the unresolved policy): the deletion
> PROCEEDS on the unverified audit — the digest is never
> recomputed (R3 absent). This assertion flips to a typed
> refusal when the owner ratifies Option A (strict
> fail-closed) or Option C (new durable evidence).

and the ignore marker, verbatim:

> P2-R1: the proper-prefix recovery-authority ambiguity — the owner
> decision PENDING (Options A/B/C, none ratified); this test
> demonstrates the current prefix-shaped trust; the assertion flips
> to refusal when the owner ratifies Option A or C

**Option C as landed** — commit `7ac2296` (2026-11-04 03:46Z, "P2-R1 Option C
ratified: the proper-prefix recovery regressions aligned…"). The message's
proof list, verbatim:

> the obsolete ignored owner-decision test replaced by the three active
> policy proofs (the beginless prefix refuses recovery with the failed
> first admission and no marker; the authorized interruption recovers
> under the admitted begin with no second begin, the durability grade,
> and the OC-C4-verified convergence; the fabricated digest refuses
> trusted first admission against the intact evidence)

Option C's "new durable evidence" is the `ReclamationBegin` record —
`reclaim/ledger.rs:306-310`: "the OC-C1 ratified begin-record codec / The
owner-ratified durable execution-authorization evidence
(engine-persist/reclamation-begin/1, the 206-byte canonical form)" — whose
fields (`:346-358`) are the MK, the source-audit identity, the
recomputed-and-matched range digest, and the founding-derived seed.

#### 2.4 The ratification-status tension (recorded; NOT adjudicated by this lane)

The current tree carries BOTH of these claims:

- November-era "ratified" claims: `reclaim/ledger.rs:1299` ("under the
  owner-ratified Option C policy, an absence before a begin is not recoverable
  by this reader"), `reclaim/discovery.rs:1544` ("Option C: before a begin, an
  absence is not recoverable") and `:1704` ("Option C strict"), and the three
  active p2r1 tests (`local/exclusion_tests.rs:2213`, `:2297`, `:2375` —
  "(P2-R1, OPTION C RATIFIED — …)").
- The December record-of-record: the source audit §13.2 ("Option A/B/C
  explicitly pending", `GLMDec2Audit.md:832`), the consolidated register
  (F-23 "Option A/B/C pending", `dec2consolidated.md:336`; CD-11 "no option
  ratified or recommended", `:527`), sweep1 §4 ("the owner decision is
  PENDING; no option is ratified"), and the 2026-12-04 ruling itself — which
  rules the SHAPE now and orders this table, i.e. treats the policy as open
  until this ruling.

The `b21bd57` precedent governs the reading: a ratification claimed without
the owner's own instruction is a fabrication and was retracted. This lane
does not adjudicate `7ac2296`'s ratification claim; it records that the
December audit and the owner's 2026-12-04 ruling both treat the
deletion-prefix resume policy as owner-open until the ruling — the ruling is
the first unambiguous owner decision on record, and it rules a SHAPE, not an
option label (§4).

*(Restored 2026-12-12, verbatim from `4d0fd29` —
`git show 4d0fd29:docs/engineering-excellence/CD-11-F-23-RULED-SHAPE-MAPPING.md` §2 —
which the 2026-12-11 consolidation dropped; only the heading levels adapt to this
file. The mapping table's "full text §2" pointer and §5's "(§2.4)" reference
resolve here; the owner guard requires the verbatim texts in-tree, not the
permalink alone.)*

---

### 3. THE MAPPING TABLE

Current behavior, at `94a4f40` (this lane's own read of the two sites,
cross-checked against sweep1 §4 — the anchors agree):

- **Local provider** (`local/reclaim_exec.rs`): the manifest reread accepts an
  absent retiring record only in the deletion-prefix shape (`:947-961` the
  tolerance; `:962-978` the loop; a non-prefix absence refuses typed
  `reclaim/absence-not-deletion-prefix` at `:976`); the platform tier gate
  refuses `ProcessCrashOnly` (`:997-1001`); the begin-authority gate refuses
  a beginless execution `execution/begin-absent` (`:1002-1012`); the range
  digest is recomputed-and-matched ONLY when every range member is present
  (`:1024-1052` — on a prefix-shaped resume the digest is NOT recomputed;
  the begin-record's admission-time digest is the trusted value); PASS 1 then
  deletes records one `fs::remove_file` at a time, newest-first, with NO
  per-deletion journal append (`:1066-1087`; the crash seams are test-only,
  `:1075-1086`, exits 10/11 under the `crash-test-seams` feature).
- **SQLite provider** (`sqlite/reclaim_exec.rs`): the same prefix tolerance
  (`:493-506` the comment; `:507-523` the loop; `:520` the non-prefix
  refusal); the begin-authority verification runs in-transaction
  (`:534-549`); the range digest is recomputed only when all present
  (`:557-588`); PASS 1 is `DELETE FROM records` per unit INSIDE the one
  caller transaction (`:592-602`) and PASS 2 hash-verifies each present row
  before deleting it in the same transaction (`:610-633`).
- **Prior-batch premise** (`ancestry_accounting.rs:63-80`): a prior-batch
  member is not a surviving root; covered identities are classified Mandatory
  with the per-identity `conditional_on_prior_batches` flag and the
  batch-level `PriorBatchPremise::ConditionalOnPriorBatches` marker; "a
  representation of dependence, NEVER a completion claim: the physical
  absence of a prior member's record changes nothing"; below-boundary records
  are protected conservatively.

| Option (verbatim gist; full text §2) | C1 — SQLite typed refusal | C2 — local evidence gate | C3/C4 — prior-batch premise | CURRENT behavior (does it operate today?) |
|---|---|---|---|---|
| **A — "strict fail-closed"** (the deletion never proceeds on a prefix-shaped absence; typed refusal — `b21bd57`'s corrected test comment) | **EXPRESSES the clause** — Option A's refusal, scoped by the ruling itself to the SQLite provider (the ruling supplies the scope and the reason: pass 1's single transaction ⇒ the shape is always external degradation) plus the ruling's naming requirement. No reinterpretation needed. | **DIVERGES (over-strict)** — a blanket refusal also rejects the genuine local interruption the ruling deliberately keeps recoverable under evidence. | **SILENT** — Option A says nothing about prior-batch premises. | **NOT the operating behavior on either provider.** Both providers ACCEPT the prefix shape today (local `:947-978`, sqlite `:493-523`). The nearest in-tree kin: the beginless-prefix refusal `execution/begin-absent` (local `:1002-1012`, sqlite `:534-549`) — but that refuses on a missing BEGIN, not on the absence shape. |
| **B — "the legacy recovery assumption"** (the proper-prefix absence IS the accepted interruption evidence, under the narrower trust that the range digest is not proven for absent members — `2db42b0`, ratification retracted `b21bd57`) | **DIVERGES (opposite)** — Option B's own text concedes the SQLite nuance ("the assumption there covers external degradation only") and accepts the shape anyway; the ruled C1 refuses it. | **DIVERGES (under-strict)** — the shape itself is the evidence; the ruled C2 demands journal proof of the interruption point. | **SILENT** — no prior-batch content. | **THIS IS the operating tolerance on both providers** — the prefix-shaped acceptance with the digest not recomputed for absent members (local `:947-961` + `:1024-1052`; sqlite `:493-506` + `:557-588`), now begin-gated (see the C column of Option C). Its one-time "ratification" was fabricated and retracted (`b21bd57`); the December record keeps it explicitly unratified. |
| **C — "new durable evidence"** (the beginless prefix refuses; the authorized interruption recovers under the admitted begin — `b21bd57`'s definition, `7ac2296`'s landing) | **DIVERGES (under-strict for SQLite)** — Option C's begin-gating would ACCEPT a prefix shape wherever a valid begin exists; on SQLite that state is still always external degradation (the begin's commit and the deletion transaction are separate — degradation can land between them), which C1 must refuse. | **PARTIAL — the direction, not the evidence class.** Option C's durable evidence is the begin-record: it proves AUTHORIZATION (the MK, the audit, the admission-time digest, the seed) — it does NOT prove "the interruption at exactly that point." The ruled C2 demands point-proof. See §4.2: the two readings. | **SILENT** — the begin/completion records are not premise evidence; Option C says nothing about prior-batch trust. | **The operating GATE (local + sqlite):** the begin-authority verification is enforced in front of every deletion (local `:997-1012`, sqlite `:534-549`), with the three active p2r1 proofs (beginless refuses / authorized interruption recovers / fabricated digest refuses — `exclusion_tests.rs:2212`, `:2296`, `:2374`). So today = Option B's tolerance REACHABLE only through Option C's begin gate. |
| *(no option — the second F-23 policy)* | — | — | **The ruled C3/C4 has no A/B/C text at all.** The options enumerate the deletion-prefix resume policy only; the prior-batch premise trust is the OTHER unratified policy named by §13.2. | **More conservative than ruled:** premises are NEVER trusted today — flagged `conditional_on_prior_batches`, absence changes nothing, below-boundary records protected as they stand (`ancestry_accounting.rs:63-80`). The ruled C3 ADDS a trust path on journal-chain proof that no current code exercises. |

---

### 4. THE VERDICT (and the guard's outcome)

**One line: the ruled shape is NOT expressible as any single tabled option —
it is a synthesis (SQLite = Option A scoped by the ruling itself; local =
Option C's evidence-gating DIRECTION carried to an evidence class no tabled
option names; prior-batch = outside the A/B/C space entirely), and TWO
STOP-AND-RECORD deltas go to the owner below. The guard is LIVE and fires on
the local clause.**

#### 4.1 C1 (SQLite) — expressible: Option A, scoped by the ruling

The ruled SQLite clause is Option A's strict fail-closed refusal, with the
ruling itself supplying the scope (the SQLite provider only), the reason
(pass 1 deletes inside one transaction, `sqlite/reclaim_exec.rs:592-602`, so a
genuine interruption rolls back to all-present — `:496-498`), and the
refusal-wording requirement ("naming the corruption possibility"). Nothing is
reinterpreted: the option text and the clause agree once the ruling's own
scope is applied. The current behavior diverges from BOTH the ruling and
scoped Option A — it accepts the shape (`:507-523`) — and even a valid
installed begin would not legitimize the shape there (the begin-gate at
`:534-549` passes while the absence is still external degradation; Option
B's own text conceded this). No delta needed: the implementing lane can build
C1 as scoped Option A directly from the ruling.

#### 4.2 C2 (local) — NOT expressible as a tabled option: STOP-AND-RECORD delta #1

Option B is ruled out by the ruling's own words (the shape alone is not
evidence — "accepted ONLY where the hash-chained journal proves the
interruption"). Option C is the only tabled option with the right DIRECTION
(evidence-gating, durable evidence) — but its durable evidence, the
begin-record, proves that a reclamation was AUTHORIZED (and what the range
digest was at admission), not WHERE the interruption stopped. Under Option C
as enforced today, the interruption point is still inferred from the absence's
prefix shape; PASS 1 writes no per-deletion journal evidence
(`local/reclaim_exec.rs:1066-1087` — bare `fs::remove_file` per unit, no
append between deletions).

The ruling's words — "the hash-chained journal proves the interruption at
exactly that point" — admit two readings, and the guard forbids this lane
from picking one silently:

- **The strong reading (the one the ruling's wording supports):** the journal
  chain itself must carry interruption-point evidence — per-unit progress
  records (a durable record appended per PASS-1 unit, or an equivalent
  checkpointed cursor in the hash-chained chain), so the resume accepts the
  absence only up to the last journaled unit and the chain's integrity proves
  the point. No tabled option names this evidence class; Option C's
  begin-record is not it. Implementing the strong reading is NEW durable
  evidence beyond Option C — a materially stronger form than any tabled
  option.
- **The broad reading:** the installed begin (journal proof that an
  authorized reclamation was underway) plus the prefix shape (which, given
  the deterministic newest-first order, localizes the point) together "prove
  the interruption at exactly that point." This reading IS Option C as
  enforced today — nothing would change on the local provider. Adopting it
  without the owner's confirmation would be exactly the silent
  reinterpretation of Option C the guard forbids.

**Delta #1 for the owner:** confirm which evidence class C2 names — (a) new
per-unit interruption-point journal evidence (the strong reading; a new
durable record class, the materially-better-form candidate), or (b) the
installed begin plus the prefix shape (the broad reading; Option C as
enforced). The ruling's phrasing ("proves the interruption at exactly that
point") reads as (a); the current local behavior implements (b).

#### 4.3 C3/C4 (prior-batch) — outside the A/B/C space: STOP-AND-RECORD delta #2

All three options are SILENT on prior-batch premises: the A/B/C enumeration
is the deletion-prefix resume policy only. The prior-batch premise /
completion-receipt trust is the second unratified policy §13.2 names, with
its own in-tree status text (`ancestry_accounting.rs:63-64`: "the
completion-receipt trust policy remains UNRATIFIED"). The ruled C3/C4
("premises are trusted only where the journal chain proves them — never
assumed") therefore cannot be expressible as a tabled option — there is no
tabled option for this policy at all.

Current behavior is MORE conservative than the ruled shape (premises are
never trusted — represented as `conditional_on_prior_batches`, never
certified; a prior member's physical absence changes nothing). The ruled
clause ADDS a trust path: journal-chain proof of a prior batch's completion.
The natural existing evidence class is the completion-marker family —
`reclamation-complete/2` Batch markers, installable only through the
admission-controlled `publish_reclamation_complete` boundary
(`reclaim/ledger.rs:277-301`) and discoverable/verifiable through the chain
(`find_installed_completion` / `verify_reclamation_complete`, exercised by
`exclusion_tests.rs:1531`). **Delta #2 for the owner:** confirm that the
journal-chain proof C3 names is the prior batches' completion markers (the
existing P2-F4 receipts), or whether a dedicated premise-proof record is
wanted. This lane does not choose.

#### 4.4 A materially better form than the ruling?

No. The ruling's shape is sound and internally consistent (the SQLite/local
split tracks the two providers' actual atomicity difference, which the
code and sweep1 both corroborate). The only "better form" identified is the
interruption-point journal evidence of §4.2's strong reading — which the
ruling's own wording already implies, and which is therefore tabled as the
delta for confirmation, not as a redesign. Nothing in this table weakens,
reorders, or reinterprets the ruled clauses.

---

### 5. What the implementing lane must NOT do without the owner

Per the guard ("never silently reinterpret the ruling to fit an option"):

1. Do NOT implement C2 as Option C unchanged (begin + shape) and call it the
   ruled shape — that is the broad reading and requires the owner's
   confirmation (delta #1).
2. Do NOT accept a prefix-shaped absence on the SQLite provider under any
   begin/evidence combination — C1 is unconditional there ("ALWAYS external
   degradation").
3. Do NOT resolve prior-batch premises from marker presence alone without the
   owner naming the evidence class (delta #2) — the current
   never-certify-just-flag behavior stays until then.
4. Do NOT treat the November in-tree "Option C ratified" comments
   (§2.4) as superseding the 2026-12-04 ruling — the ruling is the later,
   unambiguous owner decision, and it rules a shape, not an option label.

---

## PERSIST-RACE — the bound-journal creation serialization (2026-12-12)

**The incident (the escalation criterion met).** Two independent CI runs the
same day failed the same test with the same corruption-typed refusal — PR #257
run 49014696810 and PR #260 run 49033827799, both the Windows g1 heavy leg's
`v2w_f4_bound_lifecycle::the_concurrent_creation_is_race_safe`, both
`CorruptHeader { detail: "an existing empty bound-journal file is preserved —
never treated as a fresh creation" }` from the competing creation attempt.

**The diagnosis.** `T1Journal::open_bound_creating_at` (engine-persist
`journal.rs`) created the data file (`create_new`) BEFORE acquiring the sidecar
lock (`open_lock_file` inside `initialize_bound_at`). The sidecar lock
serializes every admission read — but only against a creator that already
HOLDS it: creation ownership (the atomic `create_new`) carried no lock
priority. A competing attempt that acquired the sidecar lock inside the
creator's create→lock gap read the not-yet-initialized empty file through the
fail-closed preserved-evidence arm and refused corruption-typed — a live
creator's mid-creation state surfaced as corruption. The window is real but
narrow (the CI test's 2 ms stagger hit it twice in one day on Windows
scheduling; 5/5 green locally on the dev pod, and green in four earlier CI
runs on identical engine code).

**The disposition (the E-5 lead's framing, owner-validated routing).** EITHER
the production lock protocol gains creation-completion semantics (a
mid-creation file adopted-after-wait or refused-typed, never `CorruptHeader`
for a live creator), OR the test's every-interleaving claim is corrected to
the protocol's real contract. **Chosen: the production fix** — realized as
creation UNDER the serialization boundary rather than a literal completion
marker: the sidecar lock is acquired BEFORE the data file is created or opened
(the reorder), so the creation, its durable initialization, and every
competing admission form one serialized sequence. A live creator is waited out
by the lock's existing blocking acquisition (the two-second `Busy` timeout —
the protocol's standing typed contention signal). The rejected marker
alternative: a durable completion marker adds persisted state that itself
needs crash cleanup — the ambiguity it purports to resolve — plus a wire-format
change the determinism pillar has no brief for; the lock already IS the
serialization boundary, the defect was ordering.

**The fail-closed law preserved and sharpened.** A genuinely corrupt,
truncated, empty, legacy, foreign, or history-carrying file is still NEVER
treated as a fresh creation (Option B's conservative ambiguous-recovery
policy, unchanged). The reorder makes the preserved-evidence refusals SOUND:
they can now fire only on genuinely preserved evidence, never on a live
creator's mid-creation state. The one disclosed semantic narrowing (review
LOW, wording widened to the true trigger): a creation attempt that EXITS
between the sidecar creation and the data-file creation — creator death,
or ANY error return in that window such as the data create_new failure
arm — now leaves sidecar-without-data — prior-life-shaped and refused
conservative (previously that sub-window left nothing on disk and a retry
started fresh). Both shapes already sit inside Option B's crash-during-creation →
separately-authorized-recovery policy; this is the reorder's honest cost, not
a new recovery debt.

**The evidence discipline (RED-first, deterministic — the flaky-only witness
was not acceptable).** The reproduction
(`the_mid_creation_gap_never_surfaces_as_corruption_to_a_competitor`, in the
same battery, crash-test-seams-gated) parks the creator deterministically
inside the gap through a thread-local seam (the PERSIST-11 lesson) and gates
the creator's release on the competitor's first serialization-boundary event
(its admission read, or its first lock attempt finding the lock held) — the
exact CI interleaving forced every run. RED at base 64766cfb 8/8 consecutive
runs, message-verbatim (`~/.local/state/opencode/persist-race-evidence/
red-at-base-deterministic-8x.txt`, outside the repo); GREEN at the fix 8/8
plus the full battery 20/20 ×3 (`green-at-fix-8x-plus-battery-3x.txt`); the
seam's thread-locality pinned by
`the_creation_gap_seam_stays_on_the_arming_thread` (the racing-seal
isolation witness pattern). Commands, exit statuses, and tree SHAs: the PR
body.

---

## R4-DEBUG-REPLAY — the transferable bug report / replay verifier (2026-12-13)

**The demand (plan §5, D2-R4-debug).** The scripted replay fixture proves
the determinism pillar inside one process; the plan requires the PRODUCT
form: a report a first operator records that a second operator reproduces
with the package alone — binding build identity, project revision, asset
hashes, starting snapshot, ordered inputs, ticks, and expected
fingerprints; replayed offline in a fresh process; reporting the first
divergent tick/domain for a deliberately changed input, a wrong asset, an
incompatible schema, and a mismatched build.

**The shape.** One package directory: `report.txt` (the bound record) plus
`inputs/` (the copied authorized assets). The verifier is two CLI modes on
the existing binary (`--replay-record` / `--replay-verify`) — no new target,
no new dependency (engine-core's hand-rolled SHA-256 and FNV fingerprinters
are the digests). Admission checks run fail-closed in order (format
version, build identity + revision stamps, asset digests + name safety),
then the replay drives the report's own script from its own snapshot one
tick at a time, comparing per-tick digests; the first mismatch is the
first divergent tick with its state domains (player-trace, crate-dynamics).
The witness battery is pure black-box (spawns the binary; compiles at the
base revision; 9/9 RED at base through the honest door — the base binary
refuses the modes).

**Trade 1 — plain text, not the house wire.** The report is a
line-oriented, fixed-order TEXT format, deliberately operator-readable and
operator-editable: a bug report a human can open, diff, and tamper with
(the divergent-class arms are constructed exactly that way). The safety the
binary wire's versioning would have given is carried by the strict
fail-closed parser (every line's exact shape, ascending contiguous tick
rows, segment table pinned to the stated total), the format-version
refusal, and the asset-name path-escape guard. The existing wire formats
are untouched — the report is a NEW artifact (the charter's constraint).

**Trade 2 — per-tick digests, not checkpoints + bisection.** The record
carries the trace and dynamics digests at EVERY executed tick (210 rows,
~14 KB), not only at segment boundaries. Rejected: checkpoint digests with
runtime bisection between them — the first-divergent-tick report would be
checkpoint-bounded and would need a reference re-run to locate; the per-tick
table makes the report exact and the verifier a single ascending scan that
stops at the first mismatch (no work past divergence). The fixture's pinned
checkpoints remain the in-repo pin; the boundary-tie witness pins the
package's rows at the boundaries to them (one record, two readouts).

**Trade 3 — build/revision mismatch refuses at admission.** A report
recorded under a different engine version, digest-algorithm tag, or
built-from revision refuses BEFORE replay, naming the field and both
values — the digests are meaningless across builds, so replaying them
would misreport an execution divergence. Strictness disclosed: the check
includes the tree-status stamp, so a dirty-built binary refuses against a
clean-built record (uncommitted changes can change behavior; the refusal
names everything, and re-recording on a clean build is the remedy).

**Trade 4 — the asset binding is package integrity, not room provenance.**
The manifest's SHA-256 binds the bytes the package CARRIES to the bytes
the recording stood on (a wrong asset diverges at tick 0, before any
execution). It does NOT prove the engine's compiled room came from those
bytes — that tie is the play tables' own layout-oracle battery's editorial
discipline. Disclosed residual: an edited `layout.json` with stale play
tables would still hash consistently; the drift gate for that class is the
oracle's, not the report's.

**Offline and fresh-process by construction.** The verifier reads no
clock, no environment, no network, and no file outside the package; the
build identity comes from the binary's own compile-time provenance stamps
(the E5/FA-03 surface), so no git invocation runs at verify time. The
verdict bytes are a pure function of the package (no paths in the output)
— the transfer witness pins byte-identical verdicts across locations and
byte-identical packages across recordings.

Commands, exit statuses, and tree SHAs: the PR body.

---

## P0-EDITOR — the 2026-12-14 product-expansion owner directive (2026-12-14T23:30Z, at `12335999`)

**The record's purpose.** The owner's product-expansion directive (2026-12-14T23:30Z,
delivered through the standing orchestrator and recorded verbatim in the workspace
orchestration state) governs the next arc. This entry is the repo-side permanent
record the directive requires: the priority-zero findings, the three-phase
authorization, the parallel replay increment, and the standing rulings, so the
control plane resumes from disk with zero context loss.

**E-6 continues under its charter** (the pixel-identity gate MANDATORY incl. the
four WGSL ports); the E-6 brief's emitted inventory CORRECTED — Codex verified
20 SPIR-V modules + the generated layout file at DE-4 (the brief's ~26 was a grep
artifact counting definitions with calls). E6-0 GO.

**PRIORITY ZERO (before dependent editor expansion lands — RED-first permanent
coverage + remediation):**

- **D1** — selecting object 2 + editing its scale modifies object 1 (SURVIVES
  REOPEN — audit ALL transform groups + selection-dependent editing paths);
- **D2** — a rejected stale-parent transaction can fail to surface an immediate
  inspector error (preserve stale + uncertain durability outcomes consistently);
- **D3** — restoring a valid EMPTY dynamics snapshot into a play session panics
  (enforce the one-crate invariant BEFORE installing; zero/multiple/incompatible
  cases; the prior session preserved on refusal).

**§8 PRIMARY: the editor authoring arc — three phases, dependency-ordered.**
Phase 1 practical multi-object editing (create/duplicate/delete; stable-ID
selection across viewport/outliner/inspector; correct per-object transforms;
visible representation + picking; hierarchy authoring w/ deterministic
parent/child transforms + cycle refusal + explicit reparenting; reliable
undo/redo/save/reopen; authored-vs-runtime isolation) → Phase 2 transform
tooling (gizmos; axis constraints + planes; configurable grid/translate/rotate/
scale snapping; local/world semantics; one reversible op per gesture; exact
cancellation + focus-loss) → Phase 3 editor navigation (orbit/pan/zoom/
frame-selected; editor-vs-runtime cameras; consistent focus ownership;
authoring preserved through play/pause/stop). Reviewable vertical slices;
unresolved semantics/migrations/trades ESCALATE to the owner. THE ACCEPTANCE
DEMO: construct a meaningful multi-object scene, manipulate independently,
organize a hierarchy, save, reopen, play, return to an unchanged authored scene.

**§8 PARALLEL: the replay increment** (builds #274): bounded checkpoints; seek
to target tick; backward+forward replay verified vs uninterrupted execution;
first-divergence reporting; existing fingerprints + save compatibility
preserved. The mechanism + public demonstration FIRST; timeline UI deferred.

**SUBSEQUENT (roadmap priorities, NOT blanket authorization):**
multi-selection/batch-undo/prefabs; asset browser + atomic hot reload; expanded
replay/debug UI; animation timeline/cinematics.

**STANDING RULINGS:**

- **D2-F-24** — explicit production restore limits SELECTED (inventory →
  measured proposal → RATIFY before enforcement);
- **D2-F-25** — the 2^20 ceiling RETAINED;
- **asset GC** — non-destructive inventory + retention design ONLY (protect
  saved heads/recoverable history/undo-reachable/backups/shared refs/in-flight
  publication; no destructive collection w/o separate authorization);
- **physics** — the real-consumer rule continues;
- **behavior tooling** — the gentle-language decision DEFERRED (preserve
  deterministic WASM);
- **NO new dependencies**;
- **release qualification DEFERRED** until the multi-object workflow is
  demonstrable (targeted hardware qualification continues per active gates).

**Execution law (the directive's own closing block):** AGENTS.md in full;
worktrees; single-writer; deterministic byte contracts; dep policy; measurement;
independent review; E-6 + product concurrent where boundaries permit; shared
files/infra serialized. Record in the permanent control plane; return the lane
decomposition + dependency order + acceptance demos + remaining owner decisions;
proceed autonomously on authorized work.

The P0-EDIT lane (this record's carrying PR, `ee/p0-editor-correctness`) opens
the Phase-1 work with D1+D2 RED-first.

---

## P0-PLAY — the D3 tick-horizon totality (owner-ratified 2026-12-15, at `60ed29c5`)

**The ruling.** The D3 review arc surfaced a residual HIGH no value-guard can
close: a restored one-body snapshot with `tick = u64::MAX−k` is valid wire
data that installs cleanly and then panics `k+1` frames later
(`self.tick += 1` overflow in debug; silent wrap to 0 in release — a deferred
D3-class panic AND a debug/release determinism divergence). The owner reviewed
the two coherent closures presented and **RATIFIED OPTION A1: the typed
step-admission refusal in engine-core's step path** — advancement refuses AT
exhaustion, before any simulation mutation. Explicitly rejected: saturation
(distinct histories must never collide — a determinism wart), wrap,
ratification of the near-MAX residual, and deferral.

**The policy (the owner's eight requirements, verbatim-dense):**

1. legitimate near-horizon states (incl. `MAX−1`) stay restorable and advance
   their remaining steps;
2. advancement refuses AT exhaustion, BEFORE any simulation mutation;
3. `refused_steps` exhaustion is handled explicitly and safely likewise;
4. the refusal mechanism itself must not overflow;
5. wire compatibility and normal-path determinism are preserved (no format,
   fingerprint, or successful-step behavior change);
6. the play-session composition cannot advance the player past a refused
   dynamics tick — running frames, multi-tick catch-up frames, the paused
   single-step gesture, AND scripted execution alike;
7. consumers get an EXPLICIT TERMINAL EXHAUSTION OUTCOME;
8. permanent RED-first regression coverage for MAX, MAX−1, MAX−k, REPEATED
   REFUSAL, and BOTH counters' exhaustion, with debug/release agreement.

**The implementation.** `engine-core`'s `DynamicsWorld::step` admission ladder
gains the horizon rung: `tick == u64::MAX` refuses as the new typed
`StepRefusal::TickExhausted` before any mutation (the admission guarantees
`tick < u64::MAX` on every advancing path, so the closing increment cannot
overflow); every refusal arm routes through one `refuse()` helper whose own
accounting is guarded — at `refused_steps == u64::MAX` the outcome names the
terminal accounting (`StepRefusal::RefusedStepsExhausted`) instead of
overflowing, and a VALID step at the accounting horizon still advances
normally. The engine-core decode-admission alternative was NOT taken (it
would change wire admission for every consumer — the step path is narrower by
design). The play composition honors the pairing on every path: each frame's
catch-up batch is capped at the world's remaining advancement budget through
the new `PlayerDriver::advance_observed_with_world_within` (the no-discard
law holds — capped-off due ticks stay outstanding), the paused gesture and
the scripted drive check the same horizon, and the frame that reaches it
reports the terminal `FrameOutcome::Exhausted` (`StepGesture::Exhausted` for
the gesture; `run_scripted` returns its executed count) — every further frame
refuses identically, discards its input, and mutates nothing.

**Residual, disclosed:** the hub loop currently discards the frame outcome
(a terminal session freezes safely — every frame refuses, nothing advances);
rendering the terminal state in the hub UI is a presentation-layer decision
left to the owner.

## REPLAY-CHECKPOINTS — the bounded-checkpoint / seek increment (2026-12-14)

**The demand (plan §8's parallel replay investment; the charter
`~/.local/state/opencode/replay2-charter.md`).** The D2-R4-debug
package (#274) binds a whole straight-line run and verifies it from
tick 1 every time. The plan requires the time-travel half: bounded
checkpoints during recording, seek to a target tick (resume from the
nearest checkpoint at or below it, replay forward exactly),
backward+forward verification against the uninterrupted execution,
first-divergence reporting in the seek domain, and the existing
fingerprints and save formats UNCHANGED (the checkpoint a NEW
artifact riding the package).

**The shape.** The recorder writes
`<package>/checkpoints/checkpoint-<tick>.bin` — one binary file per
RETAINED boundary, the house wire form (domain-tagged, fixed-order,
length-prefixed): an engine-slice header (boundary tick, cadence),
the dynamics world's own save section as a length-prefixed byte
blob, and the player driver's own checkpoint section (state,
presentation pair, pending input, tick counters, the trace policy,
and the WHOLE trace history). `engine-slice --replay-seek
<package-dir> <tick>` runs the verifier's own admission checks
(factor-shared, byte-identical verdicts), then resumes and replays;
the verdict surface is the existing contract extended — `match`
(exit 0, echoing the sought tick, the anchor, and the replayed
count), the admission verdicts (3/4/5, verbatim), a malformed
checkpoint or an out-of-range target (3, typed), and `execution`
(6, the first divergent tick and its domains — a corrupted
checkpoint state surfaces here at the first replayed tick).

**Trade 1 — the checkpoint carries the trace HISTORY, not a digest
midstate.** The per-tick trace digest hashes the domain tag, the
trace LENGTH, then the entries — the length sits between the tag and
the entries, so an FNV midstate cannot be continued across a
length change (the splice is impossible by the hash's own shape).
The alternatives were: recompute the prefix at every resume
(correct but O(t) per seek — a seek to tick 105 from checkpoint 90
would replay 90 hidden ticks first), or resume with a truncated
trace (the session's fingerprint reads would silently differ from
the report's rows — a weakened oracle). Carrying the prefix makes a
resumed session indistinguishable from the uninterrupted run through
EVERY public read, at 26 bytes per tick — linear, disclosed, and
bounded by the retention count (the package is already per-tick
linear: one report row per tick, ~58.5 B on average — 210 rows =
12,282 B of the entry's 13,540 B total, the rest the header,
segment table, and snapshot). Rejected for the record:
changing the trace fingerprint's shape to allow midstate
continuation — that is a fingerprint migration, exactly what the
charter forbids.

**Trade 2 — cadence 30, retention 5 (measured).** A checkpoint
every 30 executed ticks; the five most recent retained (the
canonical 210-tick record writes seven boundaries, prunes {30, 60},
and carries exactly {90, 120, 150, 180, 210}). Measured: 342 fixed
bytes per checkpoint + 26 per trace entry (checkpoint-90 = 2,682 B
through checkpoint-210 = 5,802 B; 21,210 B retained total against
the report's 13,540 B); the worst seek replays 29 ticks (a cadence
span minus one); seeks below the retained window anchor at the
report's own tick-0 snapshot (the full-replay fallback — nothing is
unreachable, only slower). **[DOCS-RECON event-time annotation
(2026-12-19, `7bc43b19`, PR #298):]** the 29-tick figure above holds
only for seeks at or above the first retained boundary; on the
canonical 210-tick fixture (boundaries {90, 120, 150, 180, 210} —
{30, 60} pruned) the worst seek BELOW the window is <!-- drift-check: worst-seek-below --> 89: seeking tick
89 anchors at the tick-0 snapshot and replays 89 ticks
(`from-checkpoint 0, replayed-ticks 89, verdict match`, exit 0; the
in-window worst stays <!-- drift-check: worst-seek-in-window --> 29 — seek 119 anchors at checkpoint 90; both
re-measured at `7bc43b19`, evidence
`~/.local/state/opencode/docsrecon-evidence/replay-seek-89.log`).
See [DOCS-RECON](#docs-recon--the-2026-12-19-documentation-reconciliation-m01).
Rejected: retaining every boundary
(retention ∝ run length — the unbounded-growth class) and a
coarser cadence (a worse worst-case seek window for the same
per-tick cost). The retention bound makes the package's checkpoint
cost O(retention × ticks) = a constant factor over the report's own
linearity (13,540 B for the canonical record), with the count
measured, not guessed.

**Trade 3 — the dynamics section rides as a length-prefixed
blob.** `DynamicsWorld::decode` refuses trailing bytes by design
(its own `finish()`), so a composed stream cannot inline it after
other sections. The checkpoint frames the section as exactly the
bytes `dynamics_state()` produces (the house wire form, unchanged),
length-prefixed; the restore decodes the blob in its own decoder,
preserving the section's own fail-closed surface unchanged. No
existing save format, fingerprint, or report byte moves (the #274
transfer battery and the fixture's boundary-tie witness re-run green
— report.txt is byte-identical before and after this landing).

**Trade 4 — the admission checks are factor-shared, not
duplicated.** `replay_report::load_and_admit` is the verifier's own
admission sequence (parse, format, build, assets) moved verbatim out
of `verify_package`; the seek verifier calls it so both modes refuse
identically (the black-box battery pins byte-identical verdict
lines across `--replay-verify` and `--replay-seek` on the same
tampered package). `verify_package`'s verdicts are unchanged byte
for byte (the pure-code-motion claim, guarded by the untouched #274
battery).

**Trade 5 — the oracle is the straight-line twin, byte-compared.**
The acceptance battery drives the canonical script uninterrupted,
capturing at EVERY tick the trace digest, the dynamics digest, and
the full checkpoint bytes; then every tick 1..=210 is sought (each
from its nearest retained anchor, or tick 0 below the window) and
the resumed session must reproduce all three — the byte-equality of
the re-captured checkpoint surface being the strongest form (every
public read agrees, not only the digests the report binds). The
backward and forward legs from a mid-tick seek point (105 → the
prior boundary 90 backward, the later boundary 120 forward on the
SAME resumed session) are the demonstration shape. RED-first: the
black-box witnesses (8) ran 8/8 RED at base through the two honest
doors — the base binary refuses `--replay-seek`, and the base
recorder writes no checkpoints.

**Helper duplication, disclosed.** `tests/replay_seek.rs` duplicates
the transfer battery's spawn/copy/tamper helpers (~55 lines) rather
than extracting them into `tests/common/`: the #267-reviewed
`replay_transfer.rs` stays byte-untouched (this landing's
compatibility law); the extraction crosses the second-consumer
threshold but would churn a three-times-reviewed file for zero
behavior change — recorded here for a future consolidation lane.

**The review round's three findings (2026-12-15, all three
CONFIRMED and remediated RED-first — never silently folded).**
Finding B (the exact-boundary false green): a seek whose target
EQUALS the anchor boundary replayed an empty row range and could
report `match` without checking the restored state at all — a
structurally decodable doctored checkpoint sought to its own
boundary was a silent match (RED: exit 0 at the pre-fix tree, both
the CLI door and the library door). The close is two-legged:
the checkpoint's INTERNAL consistency (the driver's state IS its
last trace entry; its accounting invariants — trace length,
refusals, and the headless index never exceed the executed count)
refuses typed at the restore, and the ANCHOR VALIDATION checks the
restored session's trace and dynamics digests against the report's
OWN row at the boundary before any replay — so an exact-boundary
seek verifies its anchor, an internally-consistent-but-wrong
checkpoint reports the boundary tick as an execution divergence
with its domains named, and the two verdict families stay
principled (bytes that disagree with each other = schema; bytes
that agree with each other but not with the report = execution).
Finding A (the admission boundary + the counters): the restore
decoded the dynamics world and built the player world directly, so
a valid ZERO-body blob panicked in the player world's crate-body
`expect` — the #278 class at this door, escaping the verdict
contract (exit 101). This tree carries the boundary's MINIMAL form
(exactly one body, the authored crate's bit-exact half extents,
non-advanceable world counters — a counter at u64::MAX is the
deferred `tick += 1` panic); the rebase onto #278 routes the same
semantics through its settled `admitted_restored_state` (the
material check this tree lacks — no `DynamicBody` material
accessors yet — is covered fail-visibly by the anchor validation's
dynamics digest, which includes the material). The restored
driver's counters are validated twice: the engine-core invariants
above, and the boundary equality (the session's executed-tick
counter must stand at the boundary the file names — a doctored
counter is the deferred-panic or silently-misindexed class; RED:
`match` at 91, a panic at u64::MAX, at the pre-fix tree). Finding
C (the ownership semantics): the recorder's reset removed the
ENTIRE `checkpoints/` directory, destroying unrelated files (RED:
a foreign file deleted by a re-record). The reset now touches only
the ENGINE-OWNED artifact names (`checkpoint-<tick>.bin` files —
the same predicate the seek's listing shares), creating the
directory if absent; foreign files and directories survive, and a
stale engine-owned boundary from a longer previous recording is
still removed (a re-record is a fresh artifact).

Commands, exit statuses, and tree SHAs: the PR body.

---

---
## GIZMO2-PHASE-2 — the §8 transform tooling rulings (lane-recorded 2026-12-17, at the GIZMO-2 lane head; the TRS escalation ITEM 4 presented for the owner's ruling)

**The scope.** The Phase-2 charter (the owner's §8 directive list)
landed the gizmo forms, axis constraints and plane manipulation, the
configurable snapping battery, the local/world frames, the
one-op-per-completed-gesture law, and the exact cancellation +
FocusLost contract. The lane's design (the durable record:
`~/.local/state/opencode/author1-evidence/GIZMO2-DESIGN.md`) and its
recorded decisions:

1. **THE WORKING TRIPLE** — the edit machine holds the selected
   object's rotation and scale beside its translation as WORKING
   state (the M3 working-edit flow unified over all three inspector
   groups): a gizmo gesture and a numeric commit on the HELD object
   write working state and mint ONE record each; the SAVE gesture
   persists all three triples as ONE journal revision
   (`save_working_transform`, byte-level no-op law, no double mint);
   numeric commits on a selection the machine does not hold keep the
   durable value-op route (the value op mints its own record on the
   accepted change — `apply_edit`'s translation precedent on the new
   triples). This SUPERSEDES the step-2 recorded choice that
   rotation/scale numeric commits were durable-immediate with no undo
   pair (the same unification Phase 1 made for translation; the
   changed-law witnesses rewritten assertion-by-assertion).
2. **THE OPS** — `SceneOp::Rotate`/`SceneOp::Scale` (object + exact
   before/after triple) join Move; the journal recovery walk's
   collected tuple extends to the rotation/scale triples and pairs
   per-field in the FIXED order translation, rotation, scale (a
   mixed save pair decomposes oldest-first; undo pops scale, then
   rotation, then translation — each op restores exactly the field it
   recorded, the fields are independent where a reparent's local is
   not). This SUPERSEDES the step-2 recorded choice "a
   transform-only revision is not an undoable move" (the same
   supersession the reparent landing made for parent-only
   revisions); the witness rewrote to the new law with its honest
   pairing coverage preserved.
3. **THE FORMS + CONSTRAINTS** — one mode at a time (W translate:
   three axis shafts + three plane slabs; E rotate: three rings; R
   scale: three axis shafts — the modes' handle sets disjoint, the
   pick nearest-entry with the lower canonical index on ties); the
   handle named at the press owns the gesture; every drag derives
   from the press's frozen anchor (basis, pivot, anchor value —
   never accumulated); the motion follows the HANDLE's direction
   (the parent-space delta is the basis column scaled by the
   along-handle distance — a local-frame drag moves the object along
   its rotated axis); the FREE ground-plane drag (the object's own
   box) keeps the M2 raw mapping, unconstrained and unsnapped by
   design; Esc/FocusLost (the shell's Cancel marker) restores the
   EXACT pre-gesture bits on every triple and mints nothing; a scale
   gesture never crosses zero (the ratio refuses non-positive
   factors — the inspector's numeric fields remain the negative-scale
   door).
4. **THE STANDING TRS ESCALATION (PRESENTED FOR THE OWNER'S
   RULING)** — the LOCAL frame is the object's OWN Euler rotation
   basis (`camera_rotation(yaw=y, pitch=x, roll=z)` through
   engine-core's bit-portable `sin_cos` — the one definition);
   translation/scale handles align to it, exact while every ANCESTOR
   contributes translation only (the chain-sum law). The frame under
   a rotated or non-uniformly/negatively scaled ancestor CANNOT be
   derived without the Phase-1 ruling's deferred semantics
   (non-uniform scale, negative scale, shear, non-invertible
   parents), so the boundary is FAIL-CLOSED: the L gesture REFUSES
   with the error line naming the escalation and the world frame
   holds (bit-exact ancestor checks: zero rotation of either sign,
   uniform positive scale; the walk at the event rate only). THE
   QUESTION FOR THE OWNER: whether Phase 3 composes the full TRS
   matrix through rotated/scaled ancestors for the gizmo frame, the
   object boxes' render/pick, and the placed-mesh composition (the
   renderer consumes no rotation/scale today — the placed meshes and
   the object boxes are translation-only, the recorded boundary),
   and with what semantics for the deferred classes. The lane
   implements NONE of the deferred semantics.
5. **THE SNAPPING BATTERY** — libm-free quantization
   (`snap_to_step`: the saturating f32→i64 cast on the
   magnitude-biased quotient — round-half-away-from-zero, fully
   specified, NaN never laundered); the translation grid is absolute
   multiples along the constraint, the rotation step quantizes the
   DELTA (relative), the scale step is the absolute factor ladder;
   snapping applies to HANDLE gestures only (the free drag stays
   raw); the steps persist in Preferences (wire format v2; v1 files
   decode with the OFF defaults — backward compatible), cycled
   in-session by Comma/Period through deterministic ladders with the
   OFF rung, and Shift held during a drag momentarily inverts the
   configured snap.
6. **THE GESTURE-OWNERSHIP COORDINATION (NAV-3)** — the gizmo
   gestures ride the existing never-fight law unchanged (the
   machine's Begin/End drives arm the shell's pending slot; the
   structural gestures, play, import, save, and undo/redo refuse
   while a gesture flies; FocusLost cancels cleanly through the
   shell's Cancel marker); the tool keys are plain non-shortcut
   project-screen keys (W/E/R/L/Comma/Period — disjoint from NAV-3's
   Middle/Shift+Middle/wheel/F); the shared files (hub.rs,
   editor_input.rs) stayed primary this lane (NAV-3 routes its
   run.rs wrapper; the run.rs hunks here are the gizmo emission
   alone).
7. **Ring drags edit the EULER COMPONENTS** (the exact component
   arithmetic — deterministic, cancellable, undoable; the ring
   geometry shows the component's own axis, exact for single-axis
   rotations; full axis-angle/quaternion gizmos belong to the TRS
   composition ruling above, not to this landing).
8. **One recorded residual on the gizmo path** — the ring drag's
   angle recovery uses the host `atan2`, the same recorded residual
   class the pointer ray's `tan` and `waypoint_orientation`'s
   `atan2`/`hypot` already document (cross-platform ring bits are
   stable only where the host calls agree, exactly as the pick
   ray's are).

## AUTHOR1-PHASE-1 — the §8 multi-object authoring rulings (owner-ratified 2026-12-15T23:45Z, at `c7d56e56`)

**The rulings.** The Phase-1 authoring lane escalated the reparenting
semantics before implementation (the charter's reserved product call) with
two scoping calls folded in. The owner ruled:

1. **REPARENTING = OPTION A, world-position preservation** — reparenting,
   initial parenting, AND detachment preserve the object's composed world
   position by default; the authored LOCAL triple may change; deterministic
   rounding and bit drift across independent manual ops are accepted.
2. **Phase-1 parent/child transform composition = TRANSLATION CHAIN-SUM
   ONLY** — TRS matrix composition is Phase-2 transform tooling; the
   non-uniform-scale/negative-scale/shear/non-invertible-parent questions
   escalate when that activates. (The renderer consumes no rotation/scale
   today; nothing else could compose.)
3. **Duplicate keeps the original name** — stable ids are the authoritative
   identity; no name mangling.

**The binding requirements (the owner's nine, as implemented):** (1) ONE
atomic reversible authored op — before/after parent refs + EXACT before/after
local triples (`SceneOp::Reparent`); (2) undo/redo restore the recorded
values BIT-FOR-BIT, never recompute (the inverse applies through
`restore_reparent`); (3) journal recovery post save/reopen never recovers a
reparent as translation-only undo leaving the wrong parent installed — the
recovery walk SKIPS parent-changed pairs (the combined recovery is the
slice-(e) extension); (4) same-parent reparent is the document identity's
own no-op — no arithmetic; (5) descendant world positions carry through the
preserved pose WITHOUT rewriting descendant locals (the chain-sum property);
(6) the cycle/self/dangling/stale/uncertain protections preserved — a
rejected op installs NEITHER field (the admission runs inside `with_object`
before any append); (7) a non-finite computed local refuses BEFORE mutation;
(8) the numerical boundary INVESTIGATED + MEASURED (below — the 1e-3
   tolerance RATIFIED 2026-12-17); (9) permanent
regression coverage (the slice-(d) witnesses: nested hierarchies, attach,
reparent, detach, same-parent no-op, exact undo/redo, save/reopen recovery,
failed transactions, numerical edges).

**The measured numerical boundary (requirement 8) + the PROPOSED policy.**
The world-preserving recompute is `local = world − parent_chain` and the
verification re-derives `world' = local + parent_chain` (both child-first
fixed-order f32, no libm). MEASURED: at room scale (the reference room is
8.4 m) the round trip is BIT-EXACT — the chain arithmetic stays on the f32
grid (`service/edits.rs`'s `author1_d_the_reparent_world_preservation_boundary_is_measured`:
room-scale attach/detach round-trips bit-identically). At larger magnitudes
the re-association's cancellation error grows with the ulp of the chain's
intermediates: a representative 1e6-scale chain with opposite-sign ancestors
round-trips ONE ULP off (0.03125), and `ulp/2` crosses the 1e-3 tolerance
where intermediates leave the ~2^14 band (~16 km — far beyond the product's
room-scale domain). The PROPOSED deterministic policy, implemented for
ratification: **the round-trip error must land within
`REPARENT_WORLD_TOLERANCE = 1e-3` per axis, else the op refuses TYPED before
mutation** — the bound is on the ERROR, never on coordinates (no silent
arbitrary coordinate limits); the overflow arm refuses non-finite locals
before any successor is built. **RATIFIED 2026-12-17 (the owner's word, via the orchestrator): the
1e-3 round-trip error tolerance is the law** — the bound stays on the
ERROR, never on coordinates; the refusal message names the boundary and
the measured would-be displacement. The proposal-to-ratification arc is
closed; #283's merge gate on requirement 8 is satisfied.

**The round-2 staleness predicate (the pr283 confirmation's residual
MEDIUM).** A move marks the composition stale exactly when it can move a
PLACED mesh: the composition's anchor (the first object — the pinned M2/M4
recompose law), the moved object's own mesh (its references ∪ its
definition's), or ANY mesh-bearing descendant's composed pose (a non-mesh
ancestor's move carries its descendants' worlds through its local — the
reviewer's probed defect). THE TRADE: the ancestor walk (for each
mesh-bearing object, partition-point walk its parent chain — O(mesh-bearing
× depth × log n) at the event rate, never the render path, the forest law
bounding every chain) was taken over the approved alternative (stale on
EVERY translation-carrying commit — simpler, but recomposes on assetless
moves too); the walk keeps the predicate semantically exact. RED-first:
`author1_r3_an_ancestor_move_replaces_its_descendants_meshes`
(red-remediation-round2-at-57dceec7.txt).

**The implementation shape.** `composed_world_translation` (scene.rs) is the
ONE chain-sum (child-first accumulation, partition-point lookups, fail-closed
on an impossible cycle); the viewport's render/pick, the mesh placement, and
the drag's subtree motion all compose through it with the held object's
WORKING local substituted. `set_object_parent` computes the world-preserving
local (the unknown-parent case routes through the value seam so the
admission's own pinned dangling text surfaces); the hub's parent-entry commit
mints the atomic `SceneOp::Reparent` record and refreshes the held machine's
working pose (the local changed underneath it — clean, the reparent is
durable at commit).

---

## ASSET-GC — the non-destructive asset inventory and retention-policy design (2026-12-15)

**The mandate.** The owner's standing ruling (the 2026-12-14 product-expansion
directive, recorded at [P0-EDITOR](#p0-editor--the-2026-12-14-product-expansion-owner-directive-2026-12-14t2330z-at-12335999)'s standing-rulings block): *"asset GC —
non-destructive inventory + retention design ONLY (protect
saved heads/recoverable history/undo-reachable/backups/shared refs/in-flight
publication; no destructive collection w/o separate authorization)."* This
entry is that design — D2-OD-7's owner-gated bounded-sweep question answered
as a DESIGN, never an implementation. **ZERO destructive code landed**: no
collector exists, no CLI mode was added, no file this PR touches is code; the
collection shapes below describe what a FUTURE, separately authorized lane
COULD do, and every one of them is gated on an explicit owner authorization
this entry does not grant.

**The method.** Read-only source survey at `ed5588b1` (the E-6-3 settled
main): every stored-asset class enumerated with its writer, its on-disk
form, its referencing chain, and its lifecycle TODAY; the existing
deletion sites classified (production vs test teardown); the existing
reachability machinery (reclaim's survivor partition, dark reachability's
live-set model) read as the precedent vocabulary. Reproduction in §5.

### 1. The asset inventory — every class the engine produces or references

Three residences. **The project tree** (the user's authored unit —
`ProjectRuntime::create` founds `store.db` + `journal.t1` +
`assets/` lazily, `app.rs:109`–`:143`; the sample generator's directory
pin is exactly `assets/`, `journal.t1`, `journal.t1.lock`, `store.db`,
`app/sample.rs:287`–`:301`): 

| Class | Lives at | Referenced by | Lifecycle today |
|---|---|---|---|
| **Campaign store** | `store.db` — SQLite, WAL+FULL verified by query at open (`sqlite.rs:3`–`:4`, `:453`–`:481`) | the editor session; the head row | append-only revision chain; rotation; reclamation only when separately driven |
| **Content objects** | `store.db` `objects(hash,domain,bytes)` — content-addressed, insert-once | revision records' `content_refs`; composite manifests; checkpoint indexes | hash-verified every read; deletion ONLY through the audited reclaim PASS 2 (`sqlite/reclaim_exec.rs:595`–`:635`) |
| **Revision records** | `store.db` `records(hash,bytes,epoch,parent,idem,kind,tick)` + the partial `idem` unique index | the `meta` head row; descendants' parent links; `depends_on` | append-only; the chain IS the recoverable history |
| **The T1 journal** | `journal.t1` (+ `.lock`, `.active`, `.generations`, rotated `journal-<nanos>.t1` generations) | the `.active` pointer; the ownership record is the retirement authority | append-only, one fsync per committed transaction; rotation re-anchors survivors into a fresh generation and RETIRES (never deletes) the old file (`rotation.rs:11`–`:13`) |
| **Authored art assets** | `assets/<64-hex>` — one file per content identity, no extension (`assets.rs:33`–`:43`, `:243`–`:245`) | scene revisions' `AssetRef{kind,hash}` sections (`scene.rs` asset wire; two kinds: `StaticMesh`, `SkinnedMesh`, `scene.rs:248`–`:262`) | staged publication (temp inside `assets/`, write+flush+verify+atomic rename+double dir sync, `assets.rs:558`–`:683`); **the retention floor: never deleted, never repaired, never renamed over** (`assets.rs:76`–`:86`) |
| **Publication staging temps** | `assets/.<hex>.tmp-<pid>-<seq>` | nothing — unaddressable by identity | inert on interruption; **never read, never swept** (a sweep could delete a concurrent writer's temp, `assets.rs:375`–`:379`) |
| **(legacy provider only)** | `HEAD`, `HEAD.lock`, `HEAD.tmp`, `objects/<hex>`, `quarantine/<name>`, `MIGRATED` | the HEAD protocol | non-production (`StoreLocation::Directory`); unreferenced objects quarantined at open — preserved, never deleted |

**The wider artifact families** (outside the live project tree): backup
sets (caller-named directories holding a SQLite **native-backup page
copy** — not `VACUUM INTO` — plus the journal, the v5 asset payloads, and
an atomically published `MANIFEST` v3/4/5; **no rotation, no retention, no
pruning exists** — offline, single-set, never-overwriting,
`backup.rs:81`–`:89`, `:1220`–`:1499`); replay packages
(`report.txt` + `inputs/reference-room/layout.json` — a compile-time
embedded input — + `checkpoints/checkpoint-<tick>.bin`, written every 30
ticks and **pruned to the 5 most recent** — the engine's one existing
bounded-deletion policy, touching only engine-owned artifact names
(`replay_checkpoint.rs:100`, `:106`, `:160`–`:187`, `:226`–`:236`;
`replay_report.rs:611`–`:681`)); editor preferences (the user config dir —
`~/.config/postrust/preferences.bin` &c. — never inside a project,
atomic tmp+rename, flock-serialized, `preferences.rs:7`–`:13`,
`:117`–`:134`, `:137`–`:160`); repo-tracked authoring inputs
(`examples/*.glb`, `sample/crate-mesh.glb`,
`crates/engine-slice/assets/reference-room/*`); build-time shader
artifacts (the 43-file WGSL corpus compiled to 20 `.spv` modules in
`OUT_DIR` by build.rs — include_bytes!-consumed, never committed, never
runtime-written); opt-in soak-evidence directories (`manifest.json` +
`*.jsonl`, exclusive-create, `soak_evidence.rs:47`, `:842`–`:847`).

**Never persisted**: the GPU/runtime residency (textures, the glyph
atlas, procedural textures, proxy/populated/lit meshes, the skeletal
arena, skin/clip assets admitted under the R4-1b bounds —
`gltf_skin.rs:105`, `:114`), frame captures (`CapturedFrame` bytes go to
a stdout digest line only, `corner_demo.rs:1760`–`:1768`), audio (zero
audio assets — deterministic synthesis, `audio_synth.rs:1`–`:16`), and
the NPC world save section (a codec over bytes inside the spine save,
`npc_world_save.rs:99` — no file of its own). `campaign.db` is fixture
naming for the same store schema, not a distinct artifact.

**The deletion census** (measured, §5): 872 `remove_*` grep hits across
`crates/`; the production deletions are exactly four families — (a)
own-staging-temp cleanup in the atomic-publication patterns (assets,
preferences, backup manifest/restore claims — each removing only a temp
or a file the same attempt created); (b) the audited reclamation
execution (records newest-first, then hash-authenticated MANDATORY
objects; a mismatched file at an audited name is PRESERVED evidence;
deferred identities never touched, `local/reclaim_exec.rs:1191`–`:1253`,
`medium.rs:733`–`:758`); (c) the checkpoint retention prune + reset
(engine-owned names only); (d) the retired-journal-generation removal in
the crossing's authorized reclaim pass, gated on the ownership record
(`rotation.rs:280`–`:291`). Everything else is test-module scratch
teardown.

### 2. The reachability map — the protected categories and their semantics

The ruling names six categories. For each: what it IS in this engine, and
how a non-destructive pass would DISTINGUISH it. The unifying precedent
is `dark_reachability.rs`'s own law — *"the live set is EVIDENCE for a
future sweep, never reclamation authority: an identity absent from one
walk's live set is not thereby authorized to be deleted"* — and the
fail-closed defaults everywhere: an undecodable revision ends the walk;
an unrecognized domain family refuses typed; an identity that cannot be
PROVEN protected-or-unreachable is protected.

- **Saved heads** — the store's `meta` head row and the revision it
  names; the active journal generation via `.active`; the newest
  scene-family revision (what `scene::load` serves). Distinguished by:
  reading the head through the medium's own verified reads (never a
  caller's guess). Everything head-referenced is live by definition.
- **Recoverable history** — the ENTIRE revision chain below the head
  (recovery walks, ancestry, checkpoints make every revision
  recoverable), plus retired journal generations until reclamation, plus
  quarantine evidence (preserved by law). Distinguished by: the
  chain walk itself. **Consequence for `assets/`**: an asset referenced
  by ANY revision in the chain — not only the head — is protected; the
  backup tool's `referenced_assets_in_captured_db` already enumerates
  exactly this reachable inventory from a store alone, read-only
  (`backup.rs:1632`–`:1694`) — the mark phase's natural seam.
- **Undo-reachable** — strictly a SUBSET of recoverable history: the M4
  journal-as-undo window (the newest 128 consecutive scene-family
  before/after pairs recovered at open) plus the in-session op stack
  (`app/journal.rs`, DECISIONS [M4 journal undo](#m4-journal-undo)).
  Subsumed by the whole-chain rule; recorded separately because undo is
  the category a head-only reachability analysis would wrongly prune.
- **Backups** — backup sets live in caller-named directories OUTSIDE the
  project root. Distinguished by: scope construction — a collector
  scoped to one project root cannot touch them; the design makes that
  scope boundary a hard precondition, and a set's own assets are its
  private copies (restore re-materializes them by staged rename).
- **Shared references** — one content identity referenced from multiple
  objects/revisions/documents (the store's dedup law: same bytes = one
  asset), plus the replay packages' `inputs/` copies and the
  compile-time embedded inputs. Distinguished by: reference COUNTS over
  distinct reachable roots — dark reachability's per-chunk counting
  shape (`dark_reachability.rs:60`–`:67`); an identity shared by any
  surviving root is DEFERRED (reclaim's own partition invariant,
  `execution.rs:9`–`:62`).
- **In-flight publication** — the staging temps
  (`assets/.<hex>.tmp-*`, `MANIFEST.tmp`, `preferences.tmp`,
  `HEAD.tmp`, `.active.tmp`): unaddressable, bounded by interrupted
  attempts, and protected by the FA-06 no-sweep law — the same-identity
  prefix is NOT proof of abandonment. Distinguished by: NAME SHAPE ONLY
  (dot-prefix + `.tmp-` + pid), and the design's rule is stronger than
  today's: any temp present during a mark pass marks the whole identity
  contested and the pass reports rather than classifies.

For the STORE's own content, reachability is already defined law — the
survivor-exclusion walk and Mandatory/Deferred partition
(`execution.rs:9`–`:62`), the permanent classes (the founding, the MK
checkpoint metadata — "never GC'd", `reclaim.rs:14`–`:16`), the
namespace-collision conservatism (`ancestry_accounting.rs:82`–`:101`),
and the journal ownership record ("a shared directory's foreign
`journal-*.t1` files are never deletion candidates",
`rotation.rs:280`–`:291`). The asset-GC design EXTENDS this vocabulary
to `assets/`; it does not replace or bypass it.

### 3. The retention-policy design — what a collector COULD do, never executed

**Option A — mark-only.** A read-only pass that computes the
reachability partition (live / history-reachable / undo-reachable /
contested-temp / unclassifiable-protected) and returns it as DATA —
dark_reachability's exact shape, bound to the real project: walk the
chain from the verified head through the medium's own reads, decode each
scene-family revision's asset-reference section (the backup inventory's
seam), count references per identity, and report. Writes nothing inside
the project tree (a persisted artifact, if the owner ever wants one,
gets its own explicitly named advisory file — never a store record).
Safeguards inherited by construction: read-only opens; quiescence via
the backup tool's `JournalGuard` try-acquire shape (a live session
refuses, never blocks, `backup.rs:623`–`:662`); head-stability fencing
(read the head before and after, `backup.rs:1283`–`:1306`); bounded
walks under the existing 2²⁰ ceilings; fail-closed classification
(undecodable ⇒ protected; unknown family ⇒ typed refusal).

**Option B — advisory reports.** The same partition surfaced as a CLI
report (an `--asset-report`-class mode on the existing binary, the
replay modes' own precedent): per-class counts and byte totals, the
protected-set sizes, the candidate set, and — decisive under today's
law — the honest headline that the candidate set is EMPTY for any store
whose revisions all survive: the files-never-deleted floor means
`assets/` collects nothing until a separately authorized reclamation has
retired the referencing revisions. The report is what the owner reviews
before ANY further authorization; it names its tree SHA, its walk bound,
and its refusal count. Costs are the walk's own (O(chain), the same
class as every recovery walk — measured before any claim, per the
measurement law).

**Option C — explicit owner-confirmed collection** (the shape only; NOT
authorized, NOT implemented): a future destructive lane would have to
ride the reclaim protocol's spine, adapted per class —
1. a separate owner authorization naming the class and the policy
   (this entry grants nothing);
2. **audit before deletion** — the eligibility ledger appended to the
   canonical chain BEFORE any destructive action, verified against
   still-present bytes, digests recomputed, retention window checked
   (reclaim's Phase A, `reclaim.rs:1`–`:11`);
3. the six protected categories as HARD PRECONDITIONS in the partition
   (any staging temp anywhere ⇒ the identity is deferred; any
   undecodable revision ⇒ the pass refuses; backup sets out of scope by
   construction; shared identities deferred; undo-reachable folded into
   history-reachable; heads permanent);
4. **hash-authenticated deletion only** — never a filename match
   (`local/reclaim_exec.rs:1222`–`:1223`);
5. **quarantine-first, reversible**: move candidates to a project-local
   quarantine with `.reason` sidecars (the local medium's own
   discipline), with actual unlink only after a SECOND owner
   confirmation and a configurable grace window — strictly more
   conservative than reclaim's two-pass schedule;
6. idempotent, restartable, deterministic (fixed-order walks; no
   wall-clock input in any published record — the P5 wall-clock lesson);
7. permanent RED-first witnesses for every refusal and protection arm
   BEFORE the first real pass; and
8. the checkpoint class stays EXEMPT (its own bounded retention already
   rules it), and the staging temps stay under the FA-06 no-sweep law
   unless the owner separately rules a bounded-age, no-live-writer
   sweep.

**What is collectible under each policy, stated plainly**: today —
nothing (Option A/B report zero candidates while the floor holds);
after a separately authorized revision reclamation — the assets
unreferenced by ALL surviving revisions, through the audited chain
only; never — heads, history, undo windows, backups, shared
identities, temps (absent a separate ruling), quarantine evidence, and
the permanent store classes.

### 4. Interlocks with standing law

The files-never-deleted floor and OD-7 (R2 §3.3 — "referenced = alive";
this design is OD-7's bounded-sweep half, delivered as design);
FA-06's staged publication and no-sweep rule; M4's undo-as-journal
(meaning undo reachability is chain reachability — a head-only
analysis is the design's named trap); P5's determinism (no wall clock
in published records); the 2²⁰ traversal ceilings; the backup
ownership record and the checkpoint ownership predicate (both cited in
§2); and reclaim's audit-before-deletion spine (the protocol Option C
inherits). No test, no pin, no count moves — this landing is
documentation only.

### 5. Reproduction

At `ed5588b1` (the pinned read-only survey tree — the PR's original
base; the rebased head's merge-base is `c72b1fd1`), with the commands
embedded in each
evidence file under `~/.local/state/opencode/assetgc-evidence/`:
`census-domain-tags.txt` (every `postrust/` + `sektor7/` wire-domain
tag — the persisted-family inventory, 30 `postrust/` + 32 `sektor7/`
distinct tags), `census-filenames.txt` (on-disk artifact filename
literals), `census-deletion-sites.txt` (the 872-hit deletion census
and its production/test classification). The docs gate
(`scripts/ci-docs-gate.sh`) runs green on the changed tree (commands
and exit status in the PR body); no other gate is affected by a
docs-only change.

---
## NAV3-PHASE-3 — the §8 editor-navigation rulings (2026-12-17, at `693fd5e7`/`317dadbd` on `ee/nav-editor-navigation`)

**The scope.** The §8 Phase-3 lane (the owner's 2026-12-14 directive):
orbit/pan/zoom/frame-selected; the editor-vs-runtime cameras independent;
consistent keyboard and mouse focus ownership; authoring state preserved
through play, pause, and stop.

**The rulings (lane-level, within the charter's granted scope; the
escalation bar was not crossed — no owner gate required):**

1. **NAVIGATION IS VIEW STATE, NOT AUTHORED STATE.** The camera never
   mints an undo entry, never journals, never dirties the document, never
   persists to the project — orbiting is not an edit. The alternative
   (navigation as journaled ops) was rejected: undo is for authored data;
   a view change is not data, and journaling it would spend save bytes,
   history depth, and determinism guarantees on nothing the wire owns.
2. **The state lives in the run loop's `NavRouter`** — never inside the
   play session, never inside `ProjectScreen` — so play/pause/stop cannot
   touch what they cannot reach (preservation BY CONSTRUCTION, witnessed
   bit-identically across the session lifecycle), and the playing frames
   read the session camera alone (`play_submission` takes no camera
   argument — independence BY CONSTRUCTION). A project (re)open RESETS
   to the layout camera: every project starts framed at the authored
   view; the camera is not part of the authored scene and reopen
   determinism does not extend to it.
3. **The gesture map** (one map, documented in the Guides screen):
   middle-drag orbits, Shift+middle pans, the wheel zooms, F frames the
   selection. Orbit and pan follow THE WORLD-FOLLOWS-THE-HAND semantics
   (the same grab law the crate drag has — the point under the cursor
   stays under the cursor), the turntable pitch clamped at ±89°.
4. **The focus-ownership law is CHANNEL-BASED** (consistent with the
   never-fight contract): the keyboard gesture (F) refuses while any
   text entry owns the keyboard (a live inspector entry, the import
   form — F types into the draft), while a play session is live
   (running OR paused — the play surface owns input for the session's
   whole life), or while a drag is in flight; the pointer gestures
   (middle-drag, wheel) refuse while a pointer interaction is in flight
   (a crate drag), while a surface owns the pointer (play, the import
   modal, the native picker, chrome — a panel's region owns all pointer
   input over it, the wheel included), or — for the gesture START —
   while the viewport does not effectively own focus. A live text entry
   does NOT own the pointer's middle button or wheel (typing F while an
   entry is live types F; orbiting beside a live entry orbits). Window
   focus loss and minimization cancel a live gesture.
5. **The pick follows the camera at the event's position** — the run
   loop pushes the navigation camera into the edit machine per event
   (before the editor router routes it), so the machine's press casts
   through exactly the pose the author saw at that gesture, event-
   ordered; the machine refuses a left press while a navigation
   gesture owns the pointer. The alternative (threading the camera
   through `editor_input.rs`) was rejected — it would have spent an
   edit in the GIZMO-2-primary file for what a per-event push delivers
   without touching it.
6. **The frame-selected bounds are the PICK BOUNDS** — what the frame
   shows is what the pick selects: the mesh-placed object frames its
   mesh's world AABB (the composition's own bounds law), the
   box-rendered object its crate box; a refused mesh read falls back to
   the box. Residual (recorded): a GROUP frames its own box, not its
   subtree's union — subtree-aware framing waits for the Phase-2 gizmo
   visibility work that will own per-object extents; nothing selected
   refuses with the correction path in the hub's error line.
7. **Determinism posture:** the camera math rides the same bit-portable
   `sin_cos` basis the camera paths always used, with the recorded
   host-libm residuals this camera already carried at the fixed pose
   (`atan2`/`hypot`, the shared `tan` half-fov) plus `sqrt` (the orbit
   distance) and `powf` (the zoom ratio) — view state only: the save,
   fingerprint, and replay surfaces never read these bits; same-platform
   runs are bit-stable and the witnesses pin computed values. The
   pan/frame aim-preservation holds to the re-derivation's ulp (the
   f32 round-trip residual, sub-visible at any zoom) — bit-exact aim
   preservation would require a spherical state form that cannot be
   born bit-identical to the layout camera, which every pre-NAV-3
   camera witness pins.

**RED-first:** the arc is pinned at `693fd5e7` — the complete surface
with the four camera operations stubbed as the no-op seam (the base's
exact behavior: navigation does not move the editor camera), 14
witnesses failing / 5 passing (the decision and refusal witnesses —
the gates live, the camera holds). The operations landed at `317dadbd`
closing the arc green. Evidence:
`~/.local/state/opencode/nav3-evidence/red-at-noop-seam.txt`.

---

## D2-F-24 — the production restore-limits inventory + measured proposal (RATIFIED WITH AMENDMENTS 2026-12-18, the owner directive §3 — choice (b); enforcement authorized following the docs landing)

The owner's standing ruling (2026-12-15): explicit production restore limits
are the SELECTED policy; the inventory, the measured proposal, and the
implementation plan come back for RATIFICATION before any enforcement. This
record is that deliverable's control-plane entry; the full document — the
six-path inventory (play dynamics restore, replay checkpoints, session-snapshot
crossings, the editor document's ruled anchor, the replay/report package, asset
admission), the measured implicit-limit tables, the proposal L1–L6 with every
trade recorded, the implementation plan (seams, typed refusals, RED-first
witnesses, compatibility evidence), and the evidence index — is
[`D2-F-24-RESTORE-LIMITS.md`](D2-F-24-RESTORE-LIMITS.md), delivered docs-only
on `ee/restore-limits-inventory` (the original delivery at tree `ed5588b1`;
zero behavior change at the docs stage).

**THE RATIFICATION (the owner directive of 2026-12-18, §3 — the full text at
`~/.local/state/opencode/owner-directive-2026-12-18.txt`):** L1 — the 124-byte
maximum at BOTH restore doors BEFORE decoding, shorter malformed inputs staying
with the existing validation, and the two-body test conflict RESOLVED (the byte
ceiling takes precedence at the public boundary; the specific multiple-body
validation preserved directly at the admission layer; the public refusal
independently proven session-unchanged; the diagnostic change documented; every
existing safety assertion preserved). L2 — the `342 + 26 × boundary-tick`
maximum with CHECKED ARITHMETIC, a typed overflow refusal, and a BOUNDED FILE
READ before full allocation (seek_anchor's whole-file read being the noted
defect), with the exact / one-over / overflow / truncation / valid-earlier test
obligations; cadence 30 and retention 5 kept. L3 — `for_config` at the future
v2 crossings with ENTRY-POINT PREVALIDATION on the same bytes, the 67,760-byte
figure CONFIGURATION-SPECIFIC, v1 intact. L4 — the flat session-snapshot cap
rejected (compaction and the structural budgets retained). L5/L6 — the document
and package limits kept, with the full-report reads, asset reads, and
checkpoint-directory growth inventoried SEPARATELY under measured proposals
before any new numbers. Correct the docs, run the normal review + CI, and the
L1+L2 ENFORCEMENT is AUTHORIZED FOLLOWING THE DOCS LANDING; future checkpoint
format evolution stays explicit.

The measured headline (commands + logs in the document's §6): the play
snapshot is a deterministic 124 B; the replay checkpoint is `342 + 26·tick`
exactly, retained at 5; the session snapshot grows ~700 B/tick linearly
(compaction `/2` is the sanctioned control — a flat container cap is REJECTED
with reasons, L4); the npc v2 section's authored-budget margin is 19,184 B
(48,576 ledger vs `for_config(V1)` 67,760); the document anchor stands (64 MiB
reserve vs 115,435 B at 1,000 objects).

**Stage 2 (the enforcement lane, post-landing):** L1+L2 RED-first on the
engine-slice surfaces, ONE WRITER with the directive's PROBE G (the checkpoint
anchor-integrity hole — a changed anchor reporting Match at the boundary; the
continuation state incl. every execution-affecting field verified at the
anchor; a changed anchor rejected or reported divergent AT the boundary;
fingerprints and valid packages preserved; ANY format change — a versioned
integrity scheme or verified reconstruction — BACK TO THE OWNER BEFORE
IMPLEMENTATION). L3 binds the v2-anchor crossing landing. The L5/L6 follow-up
inventory is its own measured-proposal document before any numbers.

**THE STAGE-2 ENFORCEMENT RECORD (delivered on `ee/restore-limits-enforcement`,
the one-writer lane, RED-first, NO format change anywhere):**
- **L1** — the 124-byte ceiling at BOTH play-restore doors
  (`restore_dynamics_state` and the checkpoint door's blob), typed
  `RestoreDynamicsError::OverBudget`, BEFORE decode; shorter malformed inputs
  keep the decoder's classes (the truncated snapshot stays
  `Decode(Truncated)`). The two-body public witness re-pointed per the
  owner's precedence ruling (the 181-byte crafted snapshot now refuses
  `OverBudget` at the public door, the diagnostic change documented at the
  witness); the multiple-body validation preserved DIRECTLY at the admission
  layer (`admitted_restored_state`, the exact `MultipleBodies { count: 2 }`
  arm); the public refusal independently proven session-unchanged
  (SessionWitness).
- **L2** — the boundary-consistent ceiling `342 + 26·boundary`
  (`CHECKPOINT_FIXED_WIRE_BYTES`/`CHECKPOINT_TRACE_BYTES_PER_TICK`, the
  measured closed form) with CHECKED arithmetic and the typed
  `CheckpointRefusal::Overflow` arm at `restore_checkpoint`'s HEAD, the
  `OverBudget` refusal for padded files (the pre-fix trailing-byte class
  documented Malformed→OverBudget at the witness), AND the BOUNDED FILE READ
  in `seek_anchor` (the metadata length decides against the ceiling BEFORE
  any content read — the whole-file-read defect the ratification named,
  closed). The full matrix witnessed: the exact limit (the recorder's own
  file), one byte over, the overflow arm, truncation, a valid earlier
  package.
- **G** — the anchor's CONTINUATION-STATE validation, format-free (the
  directive's sanctioned verified reconstruction): the expected driver
  continuation at a boundary is derived from the report's OWN segment table
  through the exact `step_player` look application (factored as
  `engine_core::scripted_look_state` — the honest-anchor equality on every
  boundary is the no-drift pin), and a doctored anchor reports divergent AT
  the boundary in the new `driver-look` `SeekVerdict::Execution` domain —
  never a silent `Match`. The witness covers EVERY compared field through
  the per-field doctor sweep (the state's yaw and pitch, the two
  pending-look words, the pending-jump flag, the pose hold — all six stored
  on the wire, each doctored in its own arm, each asserting the boundary
  divergence in the look domain). The RED at the pre-lane base: the codex
  probe's shape reproduced (`red-g-at-base-d5295106.log` — Match at 90,
  first-diverging 91).
- **FINDING 3** — the dense-identity admission gates in
  `DynamicsWorld::decode`: `bodies[i].id == i` (per body) and
  `next_id == bodies.len()` (the counter), refusing typed as the house
  `SaveError::Integrity` — the gapped counter and the holed id can no longer
  decode into a world whose appended bodies the id-based lookup cannot
  retrieve. RED at the pre-lane base: `red-f3-at-base-d5295106.log` (the
  gapped counter admits; the Astra probe's unretrievable-appended-body
  shape). The existing watermark/duplicate/order gates keep their classes
  (the new gates fire after them).
- Gates at the lane head: fmt 0, clippy ×3 (default / no-default /
  sqlite) 0, engine-core lib **519/0/1** (+1: the F3 witness),
  engine-slice lib **626/0/3** (+4: the L1×2 / L2 / G witnesses;
  no-default 159/0/0, sqlite 626/0/3), the replay batteries 26/0, docs
  gate 0 + count selftest 0, both RUSTDOCFLAGS doc legs 0. The RED
  captures + the gate logs: `~/.local/state/opencode/d2f24-evidence/`.
- The L5/L6 follow-up inventory (the full-report reads, the asset reads,
  the checkpoint-dir growth) remains owed as its own measured-proposal
  document — this lane changed no number on those surfaces (the §1 P2
  checkpoint-dir-listing observation stands as its recorded starting
  material).

---

## SAMPLER-LOD — the trilinear maxLOD fix (2026-12-18, at `34e73604` on `ee/sampler-lod`; Astra finding 7)

**The defect.** The trilinear sampler's create-info left `maxLod` at the
ffi transcription Default's `0.0`
(`engine-renderer/src/vulkan/ffi/types.rs`, `SamplerCreateInfo::default`).
The Vulkan sampler contract makes `maxLod` the clamp on the computed LOD:
"using a maxLod of zero would cause magnification to always be performed,
and the magFilter to always be used" (VkSamplerCreateInfo). So the
WorldMaterial pipeline uploaded the full offline chain
(`plan_texture_upload`: `1 + ilog2(max axis)` levels, boxed down to 1×1)
that the sampler could never select — every sample clamped back to mip 0,
trilinear in name only.

**The rulings (lane-level, within the charter's granted scope):**

1. **THE BOUND IS `VK_LOD_CLAMP_NONE`, NOT A VIEW-COUNT-DERIVED CEILING.**
   The registry sentinel (1000.0F) is the bound this pipeline's
   mipmapping actually produces: the planner mints the FULL chain down to
   1×1, so a level past a chain's top does not exist to clamp to — the
   chain's own extent is the ceiling, and the sentinel merely stops the
   artificial clamp before it. The rejected alternative (a
   `mip_levels`-derived `maxLod` from the first asset's plan) would bake
   ONE texture's count into the SHARED immutable sampler: a mixed-extent
   binding (admitted today by the CPU boundary) would under-serve a longer
   chain or over-serve a shorter one. The sentinel is correct for every
   plannable extent under the one sampler (the witness pins even 4096²'s
   13-level chain tops out below it). NOTE — this deliberately diverges
   from the finding's own proposed closure (Street-plan.md:44: "an
   explicit upper bound consistent with the resident view", i.e. a
   view-count-derived `maxLod`): the shared-sampler and full-chain
   reasoning above is why.
2. **THE NEAREST GRANDFATHER'S ZEROS STAY.** A single-level view is
   exactly what a `[0, 0]` LOD clamp samples — the D-G5-1 pin — so the
   fix moves the trilinear arm alone (witnessed).
3. **ZERO CURRENT-CONTENT CHANGE, BY CONSTRUCTION.** The trilinear
   sampler is created lazily at the first `Trilinear` request, and every
   shipped route plans the procedural set (`ProceduralSceneAlbedo` →
   Nearest) first — every WorldMaterial role in the tree is inside
   `#[cfg(test)]` fixtures. No capture/digest pin can move through this
   landing; the change bites exactly when a world material enters a
   scene, and then it is the CORRECT mip selection (no other visual
   change exists to make — the filters were already
   LINEAR/LINEAR/MIPMAP_LINEAR).
4. **THE RENDERED-MIP WITNESS REMAINS THE OWNER'S G01 RIG.** The
   source-level witness (RED-first at `f30aeea0`:
   `trilinear_max_lod_permits_the_offline_chain`, 1 failing/1 passing)
   pins the create-info contract the device sampling rides, but no
   existing test route renders a trilinear-sampled texture (the device
   batteries are CI/pod-lavapipe-gated and none attaches a WorldMaterial
   scene; this pod has no Vulkan device), so actual far-level selection
   is not yet executed anywhere. The Street plan's G01 item (color-coded
   mips, a receding checkerboard, mixed extents) is the named carrier —
   deliberately not improvised here: it needs new device-routed content
   and a workflow leg, both outside this lane's disjoint-files lease.

**The evidence.** RED `ab6bfa4d` (1 failing/1 passing at `f30aeea0`,
`samplerlod-evidence/red-at-f30aeea0.log`); fix `34e73604`; gates at the
head (fmt, clippy ×3, renderer debug+release, count/docs, both doc legs)
in the PR body.
---

## SPINE-PERF — the sleeping-body wake pre-pass rulings (lane-recorded 2026-12-18, at `dda9b622`/`c5286089` on `ee/spine-sleeping-perf`; Astra's assessment finding 6)

**The scope.** Astra's f30aeea0 assessment measured the settled
dynamics ladder: 256/512/1024 separated sleeping crates stepping at
p50 31.1/113.8/435.9 µs — quadratic growth in population for a world
where nothing moves. The lane's charter: reproduce the ladder
measured, root-cause, fix at the data-structure/algorithm level,
determinism preserved.

**The root cause.** The wake pre-pass scanned, for EVERY sleeping
body, every body in the population for an awake band-contacting
source (`dynamics.rs` `wake_pass`'s `'awake` loop over
`0..bodies.len()` with the sleep check inside): with a settled world
the scan was sleepers × population of pure skip iterations —
1,048,576 at 1024 bodies, ~0.69 ns each, the measured curve exactly.

**The rulings (lane-level, within the charter's granted scope):**

1. **THE ORDERED AWAKE-SOURCE SET.** A sleeping body can only be
   woken by a pusher or an AWAKE body, so the candidate set is the
   awake bodies, never the population: one linear id-order rebuild
   into the retained `wake_sources` scratch, then the sleeper scan
   iterates the set. The rejected alternatives: a live incremental
   set maintained across body-state changes (more state to keep
   coherent through add/decode/wake/sleep for no measured need — the
   rebuild is one linear pass the step already pays six of), and a
   spatial broad phase (the recorded next rung — the pair count
   sleepers × awake is the genuine physics work until a scene's
   populations make it measurable).
2. **THE NO-SOURCE FAST PATH.** With no pusher and no awake body,
   nothing can wake a sleeper — the settled world's step pays no
   pair work at all. The whole sleeping population steps for the
   cost of the linear phase loops.
3. **DECISION-EQUALITY BY CONSTRUCTION, NOT BY TRUST.** The wake
   decision is an existential over the candidate set ("some source
   triggers"), so scan order cannot change it; and the only
   candidates a live-flag scan could evaluate beyond the prebuilt
   set — bodies woken earlier in the same pass — are provably
   redundant: a wake source must be band-adjacent to its sleeper,
   band-adjacency is symmetric (`prism_contact`'s gates are
   order-symmetric), and the island flood closes over band-adjacency
   sleep-agnostically, so any sleeper a just-woken body could reach
   is already flooded awake. The equivalence is pinned body-for-body
   by the oracle witness against the ORIGINAL algorithm, kept
   verbatim in the test module as the slower path (the tie-break law:
   an optimization that cannot prove identity against the slower
   path does not land).
4. **THE PAIR LAW IS THE CONTRACT, COUNTED.** The instrument is
   `DynamicsReport::wake_candidate_visits` — deterministic work
   units (candidate-source loop iterations), never wall clock —
   asserted by two permanent witnesses: the settled ladder
   (near-linear in population; the base's population² visits were
   the RED) and the pair law (sleepers × (pushers + awake + woken +
   slept), the boundary Astra's own action names — "count pairs …
   before replacing broad phase").
5. **THE COST DOC TRUTHED.** The module's Cost section claimed the
   quadratic work "runs only when a wake fires" — false for the wake
   scan (the finding's doc-truth half). It now states the awake-set
   law, the fast path, and the pair contract.

**Measured (Astra's probe verbatim, release rlib, this pod; per size the
median of the three trials' printed p50s, quoted from the retained
logs):** settled-ladder p50 base → fixed:
1,168 → 268 ns (n=32), 4,192 → 493 (64), 14,285 → 1,006 (128),
49,436 → 1,924 (256), 183,896 → 3,813 (512), 723,968 → 8,010
(1024) — ~2.05× per doubling after (near-linear, the O(population)
phase loops), 90.4× at 1024. **Every fingerprint byte-identical across
the fix** (all six ladder fingerprints equal base trial-for-trial;
the probe's decoded-oracle continuation `identical=yes` at every
size; the full engine-core debug suite green — no behavior witness
moved).

**RED-first:** the ladder witnesses are pinned at `dda9b622` —
`the_settled_ladders_wake_work_stays_near_linear_in_population`
(population 16: 256 candidate visits — 16²) and
`the_wake_scan_pays_only_the_awake_pair_candidates` (1920 visits
against the 40 × 8 pair law) failing, the original-scan oracle
passing (the guard, not the RED). The fix landed at `c5286089`
closing both green. Evidence:
`~/.local/state/opencode/spineperf-evidence/` (red-at-f30aeea0.log,
base-ladder-stdout.log, fixed-ladder-stdout.log, the probe and both
raw CSVs).

---
## P0-EDITOR-2 — protect authored work first (the owner's 2026-12-18 directive items 1+amended findings, lane-recorded on `ee/p0-authored-work`)

**The scope.** The owner's seven-probe directive (A/B the data-loss
defects first; C the journal multi-object recovery; D the subtree 1e-3
tolerance; E the Local revalidation; F the scale-snap zero guard; the
full pending-edit audit) + the amended findings 4 (the import
misattachment) and 5 (the invisible dynamic body). RED-first every case
(the Local Codex + Astra probes the reproduction evidence); one PR.

**The rulings (lane-level, within the charter's granted scope):**

1. **PENDING TRANSFORMS ARE PRESERVED BY STABLE ID (A/B).** The edit
   machine stashes an outgoing held object's working triples at every
   retarget (an entry exists only while it differs from the durable
   baseline its selection loaded) and reloads the entry when the
   selection returns. Selection alone never writes to disk; the SAVE
   gesture flushes EVERY pending entry plus the held object's working
   transform (stable-id order, one whole-transform revision per object),
   retaining the un-flushed entries on a failure (the stale/uncertain
   write protections ride `ensure_writable` unchanged). The rejected
   alternative — making every numeric commit durable immediately —
   would abandon the M3 working-edit flow the owner ratified for the
   held object; the stash extends it to every object instead.
   `EditCommit` carries its object (a same-poll release-then-retarget
   recorded against the wrong object at the base tree — the same
   data-loss class, closed by the same landing).
2. **THE REPARENT ADDRESSES THE VISIBLE STATE (B).** `set_object_parent`
   composes both the old world and the new parent's world over the
   pending locals (the object's own included), so an Enter-accepted edit
   survives the reparenting with its world pose intact; the undo record's
   before-half is the VISIBLE local (the undo restores the pose the
   author saw); the held refresh clears the TRANSLATION baseline alone
   (`mark_translation_saved` — never a whole `mark_saved` lying clean
   over a pending rotation or scale); the same-parent identity no-op
   touches nothing (the base tree refreshed from the durable object and
   marked everything saved, clobbering pending edits).
3. **THE TOLERANCE COVERS THE ENTIRE AFFECTED SUBTREE (D).** The
   recompute-and-compare extends to the reparented object and every
   descendant (per-axis 1e-3, non-finite refuses, atomically before the
   append; descendant locals untouched). The measured boundary: the
   owner's own case (a child at local X=1 under a subtree rooted at X=0
   reparented under X=1e8) moves the child's world by 1.0 through the
   f32 chain sum — refused typed; the room-scale control preserves the
   subtree exactly. The 1e-3 value itself stays the RATIFIED-PROPOSED
   policy (author1-phase-1's requirement-8 record).
4. **THE RECOVERY WALK DIFFS WHOLE DOCUMENTS (C).** Consecutive
   revisions pair per OBJECT by stable id (ascending; the fields in the
   fixed translation→rotation→scale order; a changed parent edge as the
   COMBINED Reparent op carrying its local), in actual revision order.
   A STRUCTURAL transition — an object present on one side of a pair
   and absent on the other (a create, removal, or duplicate) —
   recovers as its OWN op exactly as the in-session stack mints it
   (`SceneOp::Create` carrying the newer side's whole recorded value,
   `SceneOp::Remove` the older side's): nothing representable is
   skipped, and history flows across creates and removals — a delete
   is undoable across a restart (the removal's inverse restores the
   recorded value verbatim). The rejected alternative — ENDING the
   recoverable prefix at the structural boundary — was implemented
   first and refused by the existing joint-acceptance oracle (a
   legitimate pre-create move would have become unreachable: a
   reachability REGRESSION the owner's protect-authored-work intent
   forbids); with the structural ops recovered, the directive's
   "never silently skip a newer unrepresentable edit and offer an
   older unrelated undo across it" holds on the only
   unrepresentable class that remains — a record the walk cannot
   read or decode ENDS the prefix (the honest bound, unchanged).
   This SUPERSEDES the recorded choices the base tree's
   first-object projection enforced: the step-3 "parent-only append
   is not undoable" choice (a parent revision on a NON-FIRST object
   now recovers — it always did for the first object — the
   `a_parent_only_append` witness rewritten as
   `a_reparent_of_any_object_recovers_as_the_combined_op`), the
   removed-targets/reopen invisibility (the `removed_targets` and
   `a_structural_boundary` witnesses rewritten to the
   structural-recovery law; the base tree offered a first-object
   move ACROSS a create it could not see — the directive's
   forbidden shape — while dropping every non-first object's
   history), and the `recovered_undo_and_redo` target witness
   (rewritten as the revision-order structural walk). The tail
   retains the newest `OP_HISTORY_DEPTH` OPS (the stack's own
   eviction on the op count — a multi-object revision can mint
   several). NO format change: the walk is read-side only.
5. **THE LOCAL FRAME REVALIDATES (E).** At every target change (the
   selection writers and the stepped frame's pick retarget), ancestry
   change (the reparent commit), and history step (the undo/redo
   absorb), plus the L key's own predicate at arm time: a held object
   whose ancestors are not translation-only falls back to the WORLD
   frame with the standing TRS-escalation explanation in the screen's
   refusal slot. Re-arming stays the L key's gesture (the fallback is
   one-way by design — never a silently wrong frame, never a surprise
   re-arm).
6. **THE SNAPPED SCALE GESTURE CHECKS ITS FINAL RESULT (F).** The
   ratio guard alone misses the snap rounding onto the zero rung; the
   landed value is the checked one — non-finite, zero, or a sign flip
   HOLDS the last valid scale (no commit, no dirty flag; the inspector's
   numeric fields remain the negative/zero-scale door, per the standing
   TRS escalation).
7. **THE IMPORT ATTACHES TO THE SELECTION (finding 4).** `attach_asset`
   takes its target object explicitly (the D1 wrong-object class on the
   import path: importing with object 2 selected attached the mesh to
   the hardcoded first object at the base tree); the hub passes the
   outliner's selection with the document's first object as the
   nothing-selected fallback (the M5 born-crate law unchanged,
   witnessed both ways).
8. **THE DYNAMIC BODY'S BOX IS THE BODY'S OWN (finding 5).** The play
   frame's fallback-box condition is the SESSION BODY's placement (the
   per-object mesh-replacement law on the held id the session derived
   from, at the solver's current pose) — never the first object's gate
   (a meshed first object suppressed an unmeshed second object's box
   entirely at the base tree: the body rendered nothing). The body
   whose placement holds AT its current pose is represented by its
   placed mesh alone (no double-draw); one that moved past it renders
   its box — exactly what the player collides. `crate_gizmo` (the
   first-object legacy read) and `first_translation` retire to
   test-only seams (the battery's M5-law reads).
9. **THE AUDIT (the directive's list, all three transform groups).**
   Row selection, viewport selection, create, duplicate, delete,
   same-parent no-op, undo/redo, and failed saves — pending survives
   each transition with the dirty indicator honest, and the reopened
   document carries the value. The failed-save leg drives the REAL
   sqlite commit-failure fault (`enter_uncertain_commit_for_test`, the
   same seam discipline as `append_document_for_test`) through the
   hub's Save gesture: the typed error surfaces, the channel closes,
   and the pending stash survives the refusal. The duplicate spawns
   beside the source's VISIBLE translation (pending when the
   translation group holds the edit — the pose the author sees).

**The residuals (disclosed, not this landing's):** the CLI `--app move`
reports the FIRST object's line after moving a named other object
(Astra's `editor_probe_cli_move_identity` — the same wrong-object class
on the CLI's REPORTING surface; routed to the analysis session's
findings set, not this lane's amended scope); the warmed play frame's
~1 allocation per tick (Astra's `editor_probe_warmed_play_allocations`)
is the performance lane's territory.

## P0-EDITOR-2-PHASE-2 — the staged TRS (the owner's item-4 authorized shape; lane-recorded on `ee/p0-authored-work`, stage 1)

**The scope.** The owner's item 4, choose (a) with compatibility
safeguards: world = parent_world × local (column vectors, the
existing column-major convention); local = T × R × S with the
existing Euler convention Ry × Rx × Rz; the determinant-sign
winding; zero-scale refusal at edit; inverse-unavailable refusal;
the rotation/scale/shear/near-singularity tolerances MEASURED and
PROPOSED for ratification BEFORE enforcement; the atan2/input-math
audit; the cross-platform determinism proofs; the deep/wide cost
measurements; the placement-vs-collision boundary report.

**Stage 1 (this landing — the composition core + the authorized
refusals):**

1. **THE COMPOSITION CORE** (`scene.rs`):
   `local_transform_matrix` (T × R × S — the rotation through the
   ONE tested `camera_rotation` seam, bit-portable via
   engine-core's `sin_cos`; the per-axis scale on the rotation's
   basis columns; the translation in the fourth column) and
   `composed_world_transform_over` (world = parent_world × local,
   ROOT-FIRST — the matrix-product definition's own fixed order,
   one multiply per chain link, the forest law bounding the chain).
   **THE TRANSLATION-ONLY BIT-PRESERVATION (the owner's own
   compatibility safeguard):** while every contributor up the chain
   is translation-only (no rotation, the identity scale), the
   composed pose IS the existing child-first chain-sum — the matrix
   is BUILT FROM it, bit-identical (the matrix product's root-first
   adds are a different arithmetic class and would move deep
   chains' bits; the disclosed arithmetic change stages exactly at
   the first rotation or scale contributor). Witnessed bit-exact on
   a 4-deep chain; the rotated-ancestor witness pins the matrix
   path's own arithmetic (a quarter-yaw parent maps the child's
   local +Z onto world +X — the chain-sum's raw sum superseded
   there).
2. **THE DETERMINANT-SIGN WINDING** (`composed_winding_sign`): the
   closed form — det(world) = the product of the chain's per-axis
   scale signs (every Euler rotation is proper), nested reflections
   composing by multiplication, `0` naming the singular transform.
   CONSUMED NOW by the inverse-unavailable refusal; the renderer's
   winding/normals stage consumes it next (the mirrored-winding
   rule's ready seam).
3. **THE INVERSE-UNAVAILABLE REFUSAL**: a SINGULAR new parent chain
   (a zero scale axis up it) refuses the reparent typed BEFORE any
   arithmetic — the world-preserving local is underivable.
4. **THE ZERO-SCALE EDIT REFUSAL** (the owner's explicit item):
   every scale EDIT door refuses a zero axis typed (the service
   value op, the inspector's numeric door — the gesture door
   already held at zero in the F landing); an EXISTING save that
   carries a zero scale still opens unchanged and repairs through
   the same door (the decode and raw-save doors stay permissive).
5. **THE MEASURED TOLERANCE PROPOSALS (PROPOSED for the owner's
   ratification — NEVER enforced at this stage)**, from the
   measurement battery (`p0e2_trs_the_measured_tolerance_proposals_
   and_compose_costs`, the 30°-step rotation grid × every axis, the
   analytic-inverse round trip, the nested rotated-scale shear
   residual, the scale-product sweep, 256-sample medians):
   - **Rotation/composition round trip** (world = parent × local
     then the analytic inverse back — the reparent's own
     arithmetic): max error **1.91e-6** → PROPOSED bound 1e-4
     (a ~50× margin). **[DOCS-RECON annotation (2026-12-19):]** the
     battery's grid for this figure carries an identity-rotation
     unit-scale child and the measured error reads only the
     TRANSLATION column (`recovered[3][axis]`, scene.rs:2483-2485
     at `7bc43b19`) — the figure is a TRANSLATION-COLUMN residual
     (the rotation itself returns by the exact transpose, zero
     rotation error by construction). Kept as the correctly-named
     translation-recovery CONTROL; no rotation-error metric exists
     in the battery.
   - **Shear** (the composed linear part's orthogonality residual
     under nested rotated non-uniform scales — the
     decompose-ability boundary): max **2.31e-7** → PROPOSED bound
     1e-5. **[DOCS-RECON annotation (2026-12-19):]** the grid
     composes a parent rotation at UNIT scale with a child rotation
     under a DIAGONAL scale (scene.rs:2491-2512 at `7bc43b19`) —
     its columns are orthogonal in exact arithmetic, so the figure
     is an UNSHEARED CONTROL (the orthogonality meter's
     floating-point noise floor), not a shear measurement; a true
     shear case (a non-uniform scale OUTSIDE a rotation) is
     unwitnessed in the battery.
   - **Near-singularity** (the analytic inverse's reconstruction
     error vs the scale product): < 3.1e-5 for products ≥ 7.8e-3,
     degrading below ~5e-4 products → PROPOSED determinant floor
     1e-2 (refuse the inverse below it), pending ratification.
   - **Compose costs** (the matrix path, medians): ~1.8 µs at depth
     1, ~107 µs at depth 64 — LINEAR in depth (bounded; the
     translation-only fast path remains the chain-sum's own cost).
     No superlinear behavior measured.
6. **THE ATAN2/INPUT-MATH AUDIT** (the input math reaching authored
   bytes): the ring gesture's angle recovery (`gizmo::ring_angle`)
   uses the HOST `atan2` — the ONE recorded residual on the
   authored-rotation path (already documented in the gizmo module:
   cross-platform ring bits are stable only where the host calls
   agree, the same class as the pointer ray's host `tan` and
   `waypoint_orientation`'s `atan2`/`hypot`; the snap quantization
   itself is libm-free by construction). The OTHER input-math
   surfaces reaching authored bytes (the numeric fields' parse, the
   drag anchor arithmetic, the chain-sum, the snap) are pure f32 /
   libm-free. **The mitigation proposal (for the owner's
   ratification, NOT implemented at this stage):** a hand-rolled
   bit-portable `atan2` in engine-core (the `sin_cos` precedent —
   deterministic-across-platforms by construction, a documented
   accuracy budget) would close the residual class; the
   correctly-rounded-vs-deterministic trade is the owner's call.
7. **THE CROSS-PLATFORM DETERMINISM PROOFS** (the strategy the
   renderer stage will complete): the TRS path's arithmetic is
   fixed-order pure f32 (no libm beyond `sin_cos`, itself pinned
   bit-portable by engine-core's witnesses); the translation-only
   fast path preserves the chain-sum's exact bits (witnessed); the
   winding sign is exact sign arithmetic. The remaining
   platform-variance surface is the recorded atan2/tan residual
   class (item 6) — the renderer stage's byte-comparison proofs
   (the fixed-input-sequence discipline the replay batteries
   already use) cover the rest.
8. **THE PLACEMENT-VS-COLLISION BOUNDARY REPORT** (the owner's
   explicit question): the editor PLACES art (the composed
   per-object placement at the composed world pose — translation
   only today, the recorded boundary this staging begins to lift);
   the RUNTIME simulates ONE crate (the play session's single
   dynamic body — `PlaySession`'s one-body solver, the player's
   mirror colliding the body's box). The boundary today: placed
   meshes are VISUAL (no runtime collision contribution — the
   session's world holds the one body); the dynamic body's box is
   its visible representation (finding 5's per-object law). The
   TRS staging does not change the one-body contract — broader
   physics remains subject to the existing real-scene requirement
   (the owner's standing ruling). When the renderer stage composes
   rotation/scale into placements, the collision question (boxes vs
   transformed meshes) returns to the owner with measurements.

**Stage 2 (the named next steps, NOT landed here):** the renderer's
winding/normals consumption (the determinant-sign seam is ready);
the matrix recompute in the reparent (world-pose preservation under
rotated/scaled parents, the shear refusal at the PROPOSED
tolerance); the Local-frame relaxation (the composed basis under
rotated ancestors — the E-boundary's escalation resolves when the
composed basis lands); the bit-portable atan2 (item 6's proposal).

## DOCS-RECON — the 2026-12-19 documentation reconciliation (M01)

**Status: DELIVERED — the M01 docs-only charter (the handoff report
§4's M01 specifics); every number below re-measured by the lane at
the stated tree, commands + exits in
`~/.local/state/opencode/docsrecon-evidence/`. Corrections APPEND
(event-time annotations at the site; the dated history is preserved
verbatim — pre-e6-4 figures stay dated by tree).**

1. **THE DEPENDENCY-CENSUS TRUTHS (production / build / dev
   distinguished).** At main `7bc43b19`
   (`bash scripts/dep-census.sh`, exit 0, all five green):
   **4/4/0/12/50** — default (sqlite + presentation) 4, presentation
   without sqlite 4, local-only 0, default including build-deps 12,
   Cargo.lock unique externals 50. The composition, measured:
   production is the SDL3 boundary (`bitflags`, `libc`, `sdl3`,
   `sdl3-sys`); the build-inclusive shape adds the vendored-SDL C
   toolchain (`cc`, `cmake`, `find-msvc-tools`, `pkg-config`,
   `rpkg-config`, `sdl3-src`, `shlex`, `vcpkg`); the lock's
   remaining 38 are dev-side — the 32-crate naga oracle chain
   (engine-renderer's `[dev-dependencies]` only; `cargo tree -i
   naga` names exactly that) and six SDL satellite source crates no
   current resolution reaches (`cargo tree -i --target all` finds
   no requirer). The E-6 candidate (#291, `ee/depelim-e6`) measures
   **4/4/0/12/18** at both its handoff head `f6f0445f` and the
   current head `f71314ed` (exit 0 each; the lock drops 50→18 —
   exactly the 32-name naga chain leaves, comm-derived). Fixed
   surfaces: the root README's crate graph + census paragraph, the
   engineering index's crate table (the stale `ash` entry — retired
   at E-5 `57fc375f` — removed; the stale "naga for build" claim
   corrected to the in-tree `engine-wgslc` build + dev-only naga),
   the register's determinism-pins census, the E-6 rows, and the
   scoreboard chain (each appending the current figures; the dated
   `4/4/0/43/52`/`7/7/0/45/55` records preserved).
2. **THE 29-TICK WORST-SEEK CLAIM CORRECTED** (the
   REPLAY-CHECKPOINTS Trade 2 annotation above): 29 holds only at
   or above the first retained boundary; below the window the
   canonical fixture's worst seek is <!-- drift-check: worst-seek-below --> 89 replayed ticks
   (from-checkpoint 0). Measured at `7bc43b19` on a freshly recorded
   canonical package (210 ticks, 5 checkpoints): seek 89 →
   `from-checkpoint 0, replayed-ticks 89, verdict match`, exit 0;
   seek 119 → `from-checkpoint 90, replayed-ticks <!-- drift-check: worst-seek-in-window --> 29`, exit 0.
3. **THE TRS MEASUREMENT DESCRIPTIONS RENAMED** (the
   P0-EDITOR-2-PHASE-2 ruling-5 annotations above): the 1.91e-6
   figure is a TRANSLATION-COLUMN residual (the grid's child is
   identity-rotation unit-scale and the error reads
   `recovered[3][axis]`); the 2.31e-7 figure is an UNSHEARED CONTROL
   (parent-rotation-unit-scale × child-diagonal-scale — orthogonal
   columns in exact arithmetic). Both grids KEPT as correctly-named
   CONTROLS per the ruling; no scale-error or true-shear metric
   exists in the battery and neither proposed tolerance is
   enforced. **Residual disclosed:** the same mislabels live in the
   battery's in-source comments (scene.rs:2451-2455,
   :2487-2490) — a code-file touch OUTSIDE this docs-only charter,
   named here for the owner's routing.
4. **THE DRIFT-CHECK PROPOSAL** — [DRIFT-CHECK-PROPOSAL.md]
   (DRIFT-CHECK-PROPOSAL.md): a reproducible register-vs-tree check
   (design only, PROPOSED for the owner's ratification — no
   enforcement lands without it; builds on the #293 G law's
   validate-on-every-use shape). **Residual disclosed (the #298
   review's LOW):** the proposal doc sits in NEITHER
   `ci-docs-gate.sh`'s ENTRY_DOCS NOR `engine-ci.yml`'s pull_request
   paths, so a future PR touching only it arrives with no required
   checks (the #230/#264 no-checks class) — naming it here is this
   lane's whole remedy (CI changes explicitly out); the ratification
   lane adds it to both when it touches scripts/workflow anyway.
5. **EXPLICITLY OUT (owner decisions, never this lane's):**
   AGENTS.md's "six direct" statement vs the measured 4/12 (the
   owner's reconciliation); CI changes; periodic automation; the
   eight-file splitting (exclusion_tests.rs 9,919;
   recovery_classification.rs 8,063; ancestry_witness.rs 7,509;
   ffi/types.rs 6,257; ancestry_accounting.rs 6,230; journal.rs
   6,188; hub/battery.rs 5,799; scene/document.rs 5,703 — 345
   tracked src files, 414,014 physical lines; the 9th file is
   4,652, below the bar).

## P0-EDITOR-2-STAGE-2 — the TRS remeasure + the repair-undo options (the owner-decision package, lane-recorded on `ee/p0-trs-remeasure`)

**Item 3 — the corrected measurements (choose-C remeasure).** Both
original flaws confirmed and corrected: the "rotation" figure read
the TRANSLATION column (retained as the translation-reconstruction
CONTROL) and the "shear" grid was an UNSHEARED control (retained
as the orthogonal-columns CONTROL). The corrected battery
(`p0e2_s2_the_corrected_trs_decomposition_measurements`):
- **The analytic shear control**: a parent scaled (2,1,1) × a child
  rotated 45° about Z — the composed columns' absolute normalized
  dot reads its constructed **0.6** (the original battery measured
  2.31e-7 noise on a clean transform).
- **The condition table (the determinant floor FALSIFIED
  empirically)**: a well-conditioned uniform 0.2 scale (det 0.008,
  condition 1) reconstructs to **3.8e-6** world error / **8.9e-8**
  rotation error — the proposed 1e-2 determinant floor would
  FALSELY REFUSE it; a badly-conditioned (1e-6, 1e6, 1) (det 1,
  condition 1e12) breaks at **1.4e4** / **1.32** — the floor would
  FALSELY ADMIT it. **The PROPOSED refusal semantics (for
  ratification)**: refuse on the extracted scale's CONDITION
  (max-axis/min-axis > ~1e6) or any non-finite axis — never on the
  determinant; well-conditioned small scales stay admissible.
- **The independent metrics**: the orientation error is the
  recovered rotation MATRIX against the child's own (cell-max, no
  Euler extraction, no atan2 — deterministic); the scale and world
  errors per axis.
- **The deep costs (p50/p99)**: the depth-1 p50 spans
  **2.07–5.24 µs** across runs (the shallow-compose timing's own
  variance — ranges quoted, the producing logs retained); the
  deeper depths stable and LINEAR (~109 µs p50 at depth 64); the
  p99/p50 ratio spans **1.10–3.11×**.
- PRESERVED: the 1e-3 per-axis translation rule (#283's ratified
  boundary) and the translation-only byte order (the
  bit-preservation fast path).

**Item 2 — the repair-undo options (RETURNED, never self-decided).**
The repro (verified): a legacy zero-scale save repaired through
`set_object_scale` mints `SceneOp::Scale{before: [0,1,1]}`; the
undo re-enters the op-kind-agnostic zero door and refuses — the
history stuck at the repair forever. **The two owner options**:
1. **HISTORY-ONLY RESTORATION** (the handoff's preference if
   authorized): the history route (`apply_history_inverse/forward`
   + the journal walk) restores the recorded preimage verbatim
   (including a zero axis); the value door refuses only NEW edits.
   Undo returns the document to the repairable legacy state.
2. **THE EXPLICIT REPAIR BOUNDARY**: the repair marks a visible
   boundary the undo refuses to cross with an explicit outcome
   (never a bare repeated refusal; the history before the boundary
   preserved and inspectable).
Both keep new zero-scale edits illegal (the standing door).
---

## R02-REPLAY-NAN-ANCHOR — the replay doors' nonfinite + anchor-policy rulings (2026-12-19, at `effbc385`/`9a1cf3be` on `ee/replay-nan-anchor`; the owner's handoff items 1+2, the TOCTOU review of item 3)

**The defects.** (1) A report whose `snapshot: crate-translation`
word carries nonfinite f32 bits (NaN `7fc00000`, ±inf) decodes — the
word is eight lowercase hex characters — but the session it names
cannot exist: `PlaySession::start`'s authored crate refuses the
non-finite center at body admission
(`DynamicBody::admit` → `BodyAdmissionError::NonFinite`), so in debug
the spawn-form `debug_assert` fires and in release the invariant
crate body is silently absent and `session_crate`'s `expect`
panics at the first composed tick (`app/play.rs:298:10`, exit 101 —
the handoff's demonstrated shape, reproduced at BOTH doors: the
full verify's `PlaySession::start(report.snapshot)` and the seek
path's tick-0 anchor, the same unguarded call). The refusal escaped
the verdict contract entirely. (2) The seek anchor's
continuation-state validation (G, the D2-F-24 Stage-2 record above)
compared six fields but not the TRACE-RECORDING POLICY byte the
checkpoint wire carries at the driver block's +145 (file offset 333
on a boundary-90 file): corrupting ONLY that byte left the
exact-boundary seek reporting `match` exit 0 (the boundary's own
digests still matched; the policy touched nothing the comparison
read) with the first divergence surfacing only at tick 91 — an
incompatible recording policy is continuation-affecting state (a
resumed recorder that stops appending trace entries diverges from
the report's per-tick digests on the FIRST replayed tick) and must
fail AT the anchor.

**The rulings (lane-level, within the charter's granted scope):**

1. **THE NONFINITE ADMISSION LIVES AT THE PARSE BOTH DOORS SHARE.**
   The gate is the strict report parse (`replay_report.rs`), not the
   `PlaySession::start` signature: the seek verifier already runs
   the full verify's admission sequence verbatim
   (`load_and_admit`), so one gate closes both doors before any
   session state exists — and the refusal class is the EXISTING
   schema family (`Verdict::Schema`/`Malformed`, exit 3, the same
   class a non-hex word already takes), so no verdict class, output
   line shape, or exit code is added (valid packages carry finite
   words only; the recorder writes the canonical translation's
   bits). The constructor-signature alternative (a `Result`
   return) was rejected: every other `PlaySession::start` caller
   passes authored or fixture constants already admitted finite
   (the editor's numeric door filters `is_finite` at parse; the
   CLI's `--app move` likewise), so the reachable class is the
   package door alone — a signature ripple through the hub, the
   fixtures, and every battery would buy zero new coverage.
2. **EVERY f32 WORD THE REPORT CARRIES TOWARD THE SIMULATION IS
   GATED — THE SCRIPT'S LOOK PAIR INCLUDED.** The snapshot's three
   axes and each segment's look-yaw/look-pitch refuse typed on any
   nonfinite bit. The engine's own CORE-04 sanitation
   (`finite_or_zero` at every look application seam — the pending
   buffer, `step_player`, the presentation read) is retained for
   the LIVE input path; a PACKAGE is a recorded artifact, and its
   words are either a faithful record or a typed refusal — never a
   laundered replay (on the canonical script a NaN look word is
   behaviorally identical to the honest zero delta, so without the
   gate a doctored script word would verify `match`; the digests
   bind execution truthfully, but the owner's requirement is a
   typed rejection of ALL nonfinite inputs before simulation, and
   the gate satisfies it literally). Checkpoint-carried nonfinite
   floats stay fail-closed WITHOUT new gates: a NaN player state
   cannot satisfy the restore's state==last-trace-entry consistency
   (`NaN != NaN`), a NaN pending/look word diverges bit-wise from
   the expected continuation AT the anchor, and the dynamics
   admission refuses non-finite body fields typed
   (`BodyAdmissionError::NonFinite`).
3. **THE TRACE POLICY JOINS `DriverContinuation` — THE G SHAPE,
   FORMAT-FREE.** The comparison struct (never the wire) gains
   `record_trace`; `continuation()` carries the driver's policy;
   `expected_scripted_continuation` derives it ON (the recorder's
   scripted path never disables per-tick recording — the driver
   constructs trace-on and only the interactive loops turn it off,
   `set_trace_recording`'s every caller enumerated); the anchor
   comparison and the divergence payload (`t1`/`t0`) cover it. A
   doctored policy byte reports `Execution` divergence AT the
   boundary in the `driver-look` domain — the DIVERGENCE form, not
   a new refusal class, mirroring G's owner-sanctioned shape (the
   wire is unchanged; every recorder-produced checkpoint and every
   valid legacy package still admits — the byte-stability and
   double-record batteries pin it).
4. **THE CONTINUATION-AFFECTING FIELD ENUMERATION IS CLOSED AT
   SOURCE** (the charter's "check ALL continuation-affecting
   fields"): the trace digest covers the state's
   position/velocity/on-ground/camera-mode and the whole history at
   the boundary; the G fold covers yaw/pitch; the policy comparison
   covers `record_trace` (this lane); the dynamics digest covers
   the world; the restore's accounting invariants plus the
   `Counters` boundary check pin the counters. OUT of the class,
   with reasons: `previous_state` is presentation-only (E9: no
   simulation or digest surface reads it; each tick overwrites it),
   and the driver's `refused_steps`/`headless_ticks` are
   accounting-only on the verify drive (the session's intent
   closure is row-indexed; `run_headless`'s own index parameter is
   ignored by the session's drive) — a doctored value in either
   yields an honest `match` over a field nothing on the verified
   path reads.
5. **THE METADATA-VS-READ TOCTOU: REVIEWED, REPORTED, NOT
   IMPLEMENTED** (the charter's verb for item 3; the handoff's
   "REVIEW, then owner"). The gap is real: the L2 bounded read is
   stat (`fs::metadata`) → ceiling → refuse → `std::fs::read`, and
   the read opens the path fresh and allocates by the file's ACTUAL
   size at read time — a grow-or-replace between the stat and the
   read exceeds the intended allocation bound (the VERDICT is never
   wrong: `restore_checkpoint` re-checks the bytes against the same
   ceiling, so oversized content refuses `OverBudget` after the
   read; the escape is the allocation). The owner's named fix shape
   is confirmed FORMAT-FREE and ready: one opened handle (the inode
   pinned against replacement), a read capped at the ceiling plus
   exactly ONE overflow byte (growth caught, allocation bounded),
   the existing `OverBudget` class carrying the refusal — existing
   batteries unmoved (a padded file's stat already refuses
   pre-open). The ~10-line implementation confined to `seek_anchor`
   dispatches on the owner's word; the review + spec live at
   `~/.local/state/opencode/replay3-evidence/README.md`.

**The evidence.** RED `effbc385` (5/5 failing at `7bc43b19`: the
lib charter shape + the sweep's seventh arm reporting `match` over
the doctored policy byte; the CLI policy witness exit 0; both
nonfinite doors exit 101 — debug at `play.rs:535`, release captured
at `play.rs:298:10`); fix `9a1cf3be`; the gate logs at the head in
`~/.local/state/opencode/replay3-evidence/` (suites, clippy ×3, doc
legs, the g1 count measurement). Count movement (+4, all in the g1
shard, platform-uniform): engine-slice lib 655→656, replay_seek
9→11, replay_transfer 12→13; engine-core 522 unmoved.

---
## DEAUTH-ATAN2 — the deterministic angle recovery (the owner's handoff item-2 choose-A; lane-recorded on `ee/deterministic-atan2`)

**The directive** (the Dec-16 handoff's Pod-brief item 2, the
owner's word): "Deterministic authoring — choose A. Implement
bounded-error in-tree `atan2` using existing conventions. Cover
signed zero, quadrants, ±π and snap boundaries. Trace camera and
pointer math, including host `tan` and `hypot`. Compare identical
camera, extent, pointer events, snap, saved bytes and reload on
Windows, Linux and macOS. Mark missing evidence open." This entry
records the four deliverables and their rulings; the trace's own
in-source home (the census, the dispositions, the protocol) is
engine-slice `app::input_math`'s module banner, and the contract's
home is engine-core `trig`'s banner.

**Ruling 1 — the in-tree atan2 (engine-core `trig`, re-exported at
the crate root beside `sin_cos`).** The `sin_cos` construction
discipline, verbatim: f32 in, exact f64 widening, fixed-order
correctly rounded IEEE `f64` arithmetic (no contraction), ONE
`f64 → f32` narrowing — bit-portable on every platform, debug and
release, no platform-VARIANT trig libm on the path. The tables are
FDLIBM `e_atan2.c 1.3 95/01/18` and `s_atan.c 1.3 95/01/18`
transcribed the `sin_cos` way (verbatim decimals, the battery
pinning each constant's hex bit image); the FIVE recorded
deviations and their reasons live in `trig`'s provenance block
(the dropped `|x| < 2⁻²⁹` early return, the caller-held sign
reduction, the dropped `x == 1` shortcut, the dropped
ratio-magnitude branches — an f32-widened pair's ratio lives
entirely inside f64's exponent range — and the dropped `pi_lo`
two-sum refinements, the `k_cos` `qx` deviation's own
eight-orders-of-margin rationale). **The bounded-error budget is
MEASURED, not asserted**: max distance vs the correctly rounded
reference (the host f64 libm `atan2` narrowed once) = **0 ulp over
the stratified pair grid** (every sign × exponent ×
mantissa-stratum class of both arguments, crossed) and **1 ulp
over ~2.2·10¹⁰ full-axis exhaustive comparisons** (every f32 bit
pattern of one argument against five fixed others; the `#[ignore]d`
release leg `atan2_full_axis_exhaustive_sweep_vs_the_reference`,
the derivation probe retained with the lane's evidence). The
batteries pin: the table bit images; the signed-zero law, the zero
axis and the infinity table BIT-EXACT (±π exactly, sign of the
zero `y`; `−0.0` `x` counts by its sign bit); the 20-row golden
table (every row corroborated by the f64 oracle — including the
ring-class row where the HOST f32 seam is 1 ulp OFF the route);
the bit-odd symmetry; the snap-grid rung-stability law (the
recovery never flips a snap rung — the composed law through the
real `wrap_angle`/`snap_to_step` pinned in engine-slice); and the
grid bounded-error battery. For scale, the honest context: the
HOST f32 `atan2` this route replaces measured 1 ulp off the same
reference on **~18% of the exhaustive census pairs** (glibc's own
`atan2f` knife-edge roundings, before the Windows UCRT's and
Apple's are consulted) — the residual was real, not theoretical.

**Ruling 2 — the gizmo seam swap (COORDINATED with the p0e2
lane).** `gizmo::ring_angle`'s angle recovery — the ONE recorded
residual on the authored-rotation path (P0-EDITOR-2-PHASE-2 item
6) — is `engine_core::atan2(across, along)`. The gizmo file is the
p0e2 lane's primary surface: at this lane's read their in-flight
WIP touched `hub/battery.rs` only (no gizmo conflict), and the
gizmo diff is EXACTLY the call plus the three residual
doc-truth sites (the module banner, `ring_angle`'s doc, the one
test comment) — no other gizmo change, per the charter's
coordination clause; the swap's conflict surface at their next
landing is theirs to sequence, and this entry is the relay. **The
swap is a chartered, measured authored-byte movement**: the RED
witnesses fail at the base on the exact knife-edge bits (the seam
witness: host `0xBF6AE140` vs the route's `0xBF6AE13F`; the
machine-level ring-gesture witness on a swept divergent pixel —
130 of 1200 swept ring targets diverge, the witness's pixel
measuring host `0x40067AB7` vs the route's `0x40067AB6`) and pass
at the swap; reopening stored rotations does not rerun the gesture
(the save path reads authored values), so existing saves are
untouched — only gestures authored after the swap take the
route's bits.

**Ruling 3 — the camera/pointer input-math trace (the
dispositions).** The chain: pixel → the pick ray
(`viewport::pointer_ray_for`: `waypoint_orientation`'s host
`atan2`/`hypot` for the aim, the bit-portable `sin_cos` basis, the
host half-FOV `tan`) → the drag math (pure fixed-order f32; the
ring's angle recovery — now the in-tree route) → `wrap_angle` and
`snap_to_step` (libm-free) → the authored triples → the save
encoder (platform-uniform by its own pins). Dispositioned: the
ring seam SWAPPED (ruling 2); **the pointer ray's host `tan`,
`waypoint_orientation`'s `atan2`/`hypot` — the OPEN marker**:
they feed the projection and the pick TOGETHER (the
projection/pick identity is the shared host call, `viewport`'s own
record), so closing them moves the rendered view and every
authored-byte path at once — a single owner-level semantic
decision, not a lane's convenience swap (the in-tree `atan2` now
exists for the aim's `atan2` pair, but swapping it alone would
move bytes without closing the class — `tan` and `hypot` would
remain — the half-closed state this ruling declines). The census
witness measures the class per platform: on THIS libm the fixture
camera's 64-pixel sweep shows **0 disagreements** with a fully
bit-portable counterfactual (fixture-benign on glibc) while the
ring-seam census showed the class is population-real — the OPEN
marker stands on the population evidence, and the protocol below
carries the per-platform measurement.

**Ruling 4 — the cross-platform byte-comparison protocol
(Windows/Linux/macOS; the missing legs MARKED OPEN at this
landing — the E8 truth-up below closes the battery legs on the
native CI record).** The
compared artifact: the authored TRIPLES' f32 bit images a FIXED
gesture script mints (the born fixture camera, the extent
780×460, one selection press, a ring drag, a scale-shaft drag, a
translate-shaft drag under the snap config 0.5 / 15° / 0.25, the
releases) — triple bit-identity IS saved-byte identity (the
encoder below is platform-uniform by its own pins; the reload leg
proves the round trip: reopen restores the exact bits and the
unchanged document re-saves as the same-encoding no-op). The
commands live in `app::input_math`'s banner (the lib leg with
`--nocapture`, and the release exhaustive sweep); the Linux legs
RUN at this landing — authored bits `translation [3f000000,
00000000, 00000000] · rotation [00000000, bf490fdb, 00000000] ·
scale [3fc00000, 3f800000, 3f800000]` (the snap grid's own
products: 0.5, −3×15° = −π/4, 1.5), in-process repetition
bit-identical, reload identity + the no-op HOLD, the pointer-ray
census 0/64 — **Windows and macOS are MARKED OPEN** (the pod runs
Linux only): their legs run the same two commands and compare
these lines; until then the cross-platform claim is exactly as
wide as the Linux evidence. **[E8 truth-up, 2026-12-18: the
battery-leg half of this marker is CLOSED by the native CI record
— CI run `50241799210` (all at `21814363`) ran every input_math
witness green on Windows, Ubuntu and macOS ARM64, so the
in-test-literal comparisons held cross-host; the E8 entry below
records the run and extends the shared-literal shape to the
complete 216-byte document. The EXHAUSTIVE-SWEEP half keeps its
own leg state: Windows RUN and recorded (the owner's rig,
21,390,950,400 comparisons worst 1 ulp), macOS still open pending
the mac CI leg the E8 lane specced.]**

**[DEAUTH-DESKTOP truth-up, 2026-12-20 — the EXHAUSTIVE-SWEEP half
is CLOSED on the retained witnesses:** the macOS leg named above ran
as the hosted job "macos-15 atan2 exhaustive (the DEAUTH protocol's
macOS leg)" and PASSED (job `155997143951`, CI run `50556530407`,
https://github.com/Willpatpost/PostRust/actions/runs/50556530407/job/155997143951
— the retained `ci-331.json`), joining the Windows owner-rig sweep
already recorded above; the battery legs RE-RAN green on the owner's
Windows MSVC host at main `5a89be96` (tree `37bee0b5`) — 15 input
tests passed, zero failures, six PROTOCOL LEG lines printed (pointer-
ray residual census 0/64; orbit-sweep ray census 0/4,000 with the
base libm's 816; the authored-bit triples with reload identity + the
same-encoding no-op HOLD; the case-33 document 115 B, offset-103
byte `0x64`, X bits `3f8c4f64`; the navigated constrained document
216 B with its sha256 + authored bits; the encoded-documents save/
reopen/undo/redo walk byte-identical) — commands.txt protocol leg
exit 0; all witnesses retained at
`~/.local/state/opencode/desktop-evidence-5a89be96/`; the review
there states the rerun did NOT repeat the exhaustive sweep locally
and ran no local Mac — the exhaustive claims rest on the owner-rig
Windows record above and the CI macOS job). The cross-host
comparison of the protocol legs passed as "input-math cross-host"
(job `156000502570`, same run). The cross-platform claim is now as
wide as the three native hosts plus the cross-host diff. THIS TRUTH-
UP IS THE PASS RECORD ONLY — the ENCOUNTER look-at boundary keeps
its own entries (the boundary note in this entry + INPUTDET ruling
5), unmerged and unchanged by any pass record.]**

**Counts (the lease, relayed — never self-pinned):** engine-core
lib 522/0/1 → **528/0/2** (+6 passed, +1 ignored protocol leg —
the CORE shard composes 801/2/25 → **807/3/25** Linux, 730/1/18 →
**736/2/18** Darwin, platform-uniform); engine-slice g1 **1059/53/63
→ 1064/53/63** (+5, MEASURED with the workflow's verbatim command
and awk, zero failures — Windows composes 1055 → 1060); the
headless sqlite leg **unmoved** (the module is presentation-gated,
322/0/2 at the lane head, zero failures); the integration
batteries unmoved (cli_corpus 29, pp_b1_backup 34, replay 5/9/12,
sample_alpha 6, session 10). Gates at the lane head: fmt 0,
clippy ×3 0 (workspace all-targets / slice no-default lib+bins /
slice sqlite all-targets), both RUSTDOCFLAGS doc legs 0, docs gate
0, count selftest 0.

**Out of scope, named:** the pointer-ray closure (ruling 3's open
marker — the owner's projection+pick decision, the census and the
protocol now measure it); an in-tree `tan`/`hypot` (same decision
class); the WGSL `atan2` (the shader-language builtin, untouched);
the renderer's `planar.rs` camera constants (fixed literals, not
input math). **A boundary note the trace surfaced honestly:** the
ENCOUNTER runtime's look-at pose (`encounter_frame.rs`'s
`(-x).atan2(-z)` + `y.atan2(hypot)`, mirrored in the benchmark)
rides host `atan2`/`hypot` with NO in-source residual record —
it is a RUNTIME sim surface (playback/fingerprint territory, not
authored bytes), outside this charter's input-math trace, and it
carried no residual documentation before this entry named it; the
fingerprints' cross-platform exposure there is the runtime
determinism program's question, not this landing's (the sin_cos
landing's own scope discipline), and it is recorded here so the
next runtime-determinism lane finds it.

## G01-COOK-BOUNDARY — the source→offline cook→runtime design + the rendered mip fixture + the one-shop experiment (2026-12-17, lane-recorded on `ee/g01-cook`; the owner's ruling 6 "choose B")

**The design.** The full architecture record lives at
`docs/engineering-excellence/G01-COOK-BOUNDARY.md` (the boundary as
measured today, the proposed source→cook→runtime split, the
invariants, the migration ladder — every step ratification-gated).
The rulings this lane records:

1. **THE COOK IS THE RUNTIME'S OWN PURE FUNCTIONS RELOCATED, NOT A
   NEW DECODER.** The offline cook = the same public
   `generate_mip_chain` + `plan_texture_upload` table run at
   authoring time; byte-determinism across the boundary is the
   design's central invariant (the runtime admission's digest check
   pins it; a stale or corrupted artifact refuses typed, never
   renders wrong). No codec, no new dependency (RGBA8 stays), no
   format change without returning to the owner first (the #293 G
   law).
2. **LICENSING + SOURCE HASHES LIVE OUTSIDE RUNTIME DATA.** The
   source manifest carries identity/licensing; the cooked artifact
   carries only content + digest. (The charter's explicit law.)
3. **THE SHARED-SAMPLER RESIDUAL IS NOW RENDERED EVIDENCE, NOT JUST
   SOURCE ANALYSIS.** The fixture demonstrates both orders: a
   world-material-first scene serves every chain (the deep pose
   samples the 1×1 level exactly; 9 distinct served colors across
   the moving sweep), and a pixel-art-first scene STRANDS every
   chain at LOD 0 — every sampled pixel a base texel at every
   distance (the #292 maxLod residual through the first-asset
   immutable-sampler law, `corner.rs`'s `upload_plans.first()`).
   The SAMPLER-LOD ruling 4's "no local Vulkan on this pod" no
   longer bounds the FIXTURE class: the lane assembled a user-local
   lavapipe stack (the CI's own driver class) under `/tmp/opencode`
   — the legacy corner battery runs green on it, and this fixture
   with it. Correctness-class evidence on a software rasterizer,
   never owner-hardware performance evidence.
4. **THE SAMPLER-POLICY BOUNDARY IS AN OWNER CHOICE WITH OPTIONS
   RECORDED** (per-material immutable samplers — recommended, the
   manifest declares the policy; non-immutable per-material
   samplers; role-split pass families). NOTHING implemented.
5. **THE ONE-SHOP + THE 40 m STREET CHARTER ARE PROPOSALS ON
   MEASURED (SOFTWARE-RASTERIZER) NUMBERS** — the street's
   256–1,536 MiB and 12 ms GPU / 10 ms CPU p99 figures remain
   HYPOTHESES; streaming (drive away/reverse/teleport/return)
   before a playable district; asset purchases/codecs/dependencies/
   hardware/budgets all DEFERRED (the charter's explicit list).

**The evidence.** The fixture + one-shop + five pure tests green
(exit 0; `~/.local/state/opencode/g01-evidence/
fixture-device-lavapipe-final.log`); the legacy corner +
orientation batteries green at the fixture's tree (the unchanged
proof); the gates in the PR body; the count lease (the new binary
+5 passed / +2 ignored / +1 result line, platform-uniform) relayed
for the orchestrator's listing + pins.


## DRIFT-CHECK — the register-drift enforcement + the AGENTS.md priority-10 correction (2026-12-20, lane-recorded on `ee/drift-check`; the owner's 2026-12-19 brief items 6+8)

**The ratification.** The owner's brief item 6 authorizes "the
proposed per-site check and the necessary docs-watch and workflow
wiring only" (the [DRIFT-CHECK proposal](DRIFT-CHECK-PROPOSAL.md),
M01's design-only deliverable); item 8 authorizes "correcting only
priority 10's stale dependency count" in AGENTS.md. This entry is
the enforcement lane that landed both, RED-first per the D2-F-24
precedent the proposal itself names.

**Ruling 1 — the check is per-site and enumerated.**
`scripts/register-drift-check.sh` verifies the MARKED current-truth
claims against the tree: five census sites (the root README, the
engineering index, the register's determinism-pins row, its E-6
row, its scoreboard row) against `dep-census.sh` at the working
tree; the root README's crate graph and the index's crate table
against the member manifests' registry sections (direct names,
production/build/dev classified, target-gated normal); the
worst-seek markers' grammar. Losing a marked claim, duplicating one,
or an unknown marker kind each fail (the ENTRY_DOCS discipline —
the expected `doc|kind|count` multiset is explicit in the script);
a failed or missing tool (cargo, dep-census) aborts before any
comparison — an unmeasurable claim can never parse as a pass. Only
CURRENT-truth claims are marked: dated records and branch-side
candidate figures stay unmarked by law, and AGENTS.md stays
outside the check (owner-owned, the proposal's disclosed blind
spot).

**Ruling 2 — the wiring is the minimum the coverage demands.**
The check rides `ci-docs-gate.sh`'s tail (no new workflow leg, no
scheduler): the docs gate already runs on every PR that touches
code, manifests, the lockfile, scripts, or an entry document — the
item-6 coverage exactly. The docs-watch inventory grew by the two
design documents the #298 review named as the no-checks residual:
[DRIFT-CHECK-PROPOSAL.md](DRIFT-CHECK-PROPOSAL.md) and
[G01-COOK-BOUNDARY.md](G01-COOK-BOUNDARY.md) joined ENTRY_DOCS and
the workflow's pull_request paths together (the docs gate's check 3
enforces the two sets stay mirrored).

**Ruling 3 — the worst-seek windows are derived from ALL targets.**
The replay battery's new witness
(`the_worst_seek_windows_match_the_marked_documented_claims`,
engine-slice `src/replay_checkpoint.rs`) records the canonical
210-tick package and seeks EVERY target 1..=210 through the same
`verify_seek` the CLI drives, deriving the below-window worst (89)
and the in-window worst (29) from the whole fixture — not sampled
ticks — and comparing both against the marked claims in this file
(two sites per figure, both must agree). The figures live in the
documents, never in the witness: a format change that moves the
windows and a doc edit that moves a claim each fail until both move
together (the count-gate forced-touchpoint shape). The sweep runs
in ~0.5 s (library-surface, no process spawns).

**Ruling 4 — the TRS figures stay unmarked (the amendment).** The
proposal's Tier-2 TRS row (magnitude-band comparison of 1.91e-6 /
2.31e-7) is NOT implemented: the owner's item 6 closes with "Do
not pin machine timings or turn unapproved numbers into tests", and
those figures' tolerances sit unratified with the owner (the
P0-EDITOR-2-STAGE-2 package). What item 6's "correct the residual
TRS labels" DID land: the two mislabeled in-source comments and the
battery's print labels in `scene.rs` renamed to their true names
(the TRANSLATION-COLUMN control; the UNSHEARED control) — the
DOCS-RECON-disclosed residual, closed. No tolerance is enforced
anywhere; no timing is pinned anywhere.

**Ruling 5 — the AGENTS.md correction (item 8, narrow).** Priority
10's "the whole engine carries six direct" replaced with the counts
referred to the checked source: engine-core zero external (kept),
two direct production registry names (`sdl3`, `sdl3-sys`; four
declarations across engine-renderer and engine-shell), four crates
transitive in the default tree, `naga` dev-side, the C toolchain
build-transitive — `scripts/dep-census.sh` named as the checked
source (five scopes, exit-gated in CI). All ten priorities kept;
the approval rule kept; nothing else in the file moved.

**A drift the check caught before landing.** Its first full run
failed on a REAL omission: the engineering index's crate table had
no `engine-wgslc` row (the crate joined the workspace at E6-1 and
the table was never extended — exactly the silent-drift class this
gate exists for). The row landed with the check (one line, its
registry column `None`).

**The evidence.** RED-first, all three doors: a doctored census
claim (`4/4/0/12/52`) fails `DRIFT MISMATCH: README.md:84 …` exit 1
and restores green; a deleted marker fails MISSING (found 2 of 3)
and restores green; a doctored worst-seek figure (89→90) fails the
witness (`0.52s`, the marked-claim assertion) and restores green —
logs at `~/.local/state/opencode/drift-evidence/`. Gates at the
lane head: fmt 0; clippy ×3 0; docs gate 0 (the two new ENTRY_DOCS
link-check green — DRIFT-CHECK-PROPOSAL.md carries one local link
[the DECISIONS anchor, resolving], G01-COOK-BOUNDARY.md none); dep-census
4/4/0/12/50 exit 0; count selftest 0; both RUSTDOCFLAGS doc legs 0;
the full lib green (+1 witness, 668); the replay batteries green;
the g1 lease measured with the workflow's verbatim command + awk
and relayed (the pin the orchestrator's, never this lane's).


## REBOUND-REPLAY-ONE-HANDLE — the replay checkpoint reader's one-handle capped read (2026-12-17, at `354ba6ab`/`2076810c` on `ee/replay-bound`; the owner's ratified item 7 "Replay file bound → A", dispatching R02's ruling-5 TOCTOU spec)

**The defect.** R02's item-3 review (ruling 5 above) named the gap
and left the implementation to the owner's word: the L2 bounded
read was stat (`fs::metadata` on the path) → ceiling → refuse →
`std::fs::read` — and the read re-opened the path fresh, allocating
by the file's ACTUAL size at read time. A grow-or-replace between
the stat and the read therefore escaped the intended allocation
bound (the verdict was never wrong — `restore_checkpoint` re-checks
the read bytes against the same ceiling — the escape was the
allocation, never the classification). The item-7 ratification
("Replay file bound → A") authorized the one-handle fix this entry
records: check the HANDLE metadata, compute the bound with checked
arithmetic, cap the bytes read, detect one extra byte, never
allocate by an unchecked length — the format, the typed failures,
and the fast refusal for an oversized file preserved.

**The rulings (lane-level, within the charter's granted scope):**

1. **ONE OPENED HANDLE, ITS OWN METADATA.** `seek_anchor` opens the
   checkpoint file ONCE (`File::open`) and the fast refusal reads
   the HANDLE's `metadata()` — never a second stat on the path,
   which the read would not honor anyway. The pinned inode closes
   the replacement half of the escape: content swapped under the
   path after the open cannot reach the read (the seam battery
   witnesses the original inode's bytes returned whole after a
   60,000-byte file takes the path).
2. **THE READ CAP IS `ceiling + 1` — THE BUDGET PLUS EXACTLY ONE
   OVERFLOW BYTE.** The read loop takes at most the ceiling plus
   one byte; the overflow byte's ARRIVAL (the read filled the cap)
   refuses `OverBudget` at the OBSERVED read length — the ceiling
   plus one — so a file that grew under the handle (or a stream
   whose stat under-reported, the fifo witness) is refused with
   nothing past the cap read or allocated. The buffer is
   PRE-BOUNDED by the stat (a huge-boundary ceiling over a small
   file allocates only the small file) and grows only by bytes that
   actually arrive, in exact `reserve_exact` increments: the
   capacity never exceeds the cap. The worst-case peak live
   allocation is two cap-sized buffers transiently (the realloc
   that grows past the stat-sized pre-bound) — O(ceiling), never
   O(file); the matrix's peak-allocation arm pins it (the
   `test_allocations` facility gained a live-bytes watermark,
   `measure_peak`, for exactly this witness — the crowd-census
   precedent extended, no second global allocator).
3. **NO UNCHECKED LENGTH, END TO END.** The cap (`ceiling +
   1`), the stat pre-bound (`stat_len + 1`), and the final
   `usize` conversions are all checked; a bound the word cannot
   hold refuses through the EXISTING `Overflow` class (never a
   wrap into acceptance). The ceiling's own unrepresentable-
   boundary arm (R02's L2) is unchanged; the read-cap arm is
   defense-in-depth for 32-bit targets and for a `ceiling ==
   u64::MAX` shape the closed form cannot actually produce
   (`26·b + 342 ≡ 342 mod 26 ≠ u64::MAX`).
4. **THE PRESERVED CLASSES, UNMOVED BY CONSTRUCTION.** The fast
   refusal keeps the STAT's own `len` (the padded-file battery's
   contract — its stat already refuses pre-open); a file that
   SHRANK under the handle reads the prefix actually present and
   stays the decoder's own `Malformed` truncation class; the
   restore's internal ceiling re-check stands for direct callers.
   The wire format, the verdict classes, the output lines, and
   the exit codes change NOT AT ALL (format-free, as R02's review
   confirmed); the only observable changes are on the escape
   shapes themselves (a grown/replaced file's `OverBudget` `len`
   becomes the capped observed length; a replaced file's content
   becomes the pinned original's).
5. **THE TEST MATRIX, AS THE BRIEF NAMES IT.** Exact fit (the
   honest file reads whole, peak == the stat pre-bound, restores);
   growth (the public-door fifo witness, deterministic through the
   open handshake — cfg(unix), the Windows arm OPEN with the
   cross-platform seam arm covering the behavior; plus the
   same-inode append arm at the seam); replacement (the pinned
   inode returns the original bytes, and a fresh open's stat
   refuses the newcomer); truncation (the shrunk file's prefix
   keeps `Malformed`); overflow (the boundary arm at the seek door
   + the read-cap arm at the seam); valid continuation (the pinned
   original restores; the public oracle and the honest-anchor-
   verifies-forward tails); peak allocation (the live-bytes
   watermark: the capped read ≤ the ceiling-derived bound, the
   fast refusal ≤ name scale — never the 60,000 escaped bytes the
   RED witnessed at `520e3d57`).

**The evidence.** RED `354ba6ab` (test-only, production ≡
`520e3d57`): the growth witness FAILED with the refusal's observed
length 60,000 (the whole stream read) vs the capped 2,683, and the
peak-allocation witness FAILED with 98,407 peak live bytes vs the
5,878 ceiling-derived bound — the gap's shape exactly as the R02
review recorded it; the two passing pins (the oversized fast
refusal's zero content allocation, the boundary-overflow arm)
carry the preserved clauses. The fix `2076810c`; the gate logs at the
head in `~/.local/state/opencode/rebound-evidence/` (fmt, clippy
×3, core lib, sqlite lib, the replay batteries, docs gate, count
selftest, both doc legs, the g1 lease measurement). Count
movement: engine-slice lib 664→673 (+9 Linux; +7 Windows — the
two fifo arms are cfg(unix)); the g1 lease
**1087/55/64 ZERO failures** at the fix tree's crates (main's 1078 +
the +9 exact; Windows composes 1074 + 7 = 1081 — the two fifo arms
are cfg(unix)); the sqlite headless leg
324→333 (+9, base measured at the detached `520e3d57` tree);
engine-core unmoved. The g1 log is retained under its own name
`g1-measured-at-ce08038a.log` — the pre-amend tree the measurement
ran at: the commit `ce08038a` was amended into the head `2076810c`
(this entry's numbers + the register row folded in), an amend that
touched docs only — the crates bytes are identical across it
(review-verified), so the measurement stands for the head.

## COOK-EXPERIMENT — the experimental RGBA8 cook + load path + the per-material combined-sampler prototype (2026-12-18, lane-recorded on `ee/graphics-cook`; the Pod-brief item 4 / graphics-B first slice, the owner's "Graphics — B, the first cook and sampler slice" authorization)

**The scope.** The owner's item 4 authorized TWO experiments, both
delivered in-tree, dependency-free, EXPERIMENTAL (never a default
change, never a public contract): the RGBA8 cook + load path (the
G01 ladder's steps 1–2 executable) and the material-specific
combined-sampler prototype (G01 §4's option-(b) shape) compared
against the landed immutable design. Nothing purchased, no codec, no
new dependency, no hardware commitment, no budget — every one of
those stays owner-gated (the G01 §8/§9 law). The rulings:

1. **THE COOK + LOAD PATH IS THE G01 DESIGN'S LADDER STEPS 1–2,
   EXPERIMENTAL.** `engine_renderer::cook` (new module): the cook is
   the runtime's OWN pure functions relocated (`plan_texture_upload`
   + `generate_mip_chain` — the central invariant, pinned
   byte-for-byte by the round-trip battery through a REAL FILE at
   three odd extents, and by the device battery's
   loaded-vs-re-authored BYTE-EQUAL captures). `TextureAsset` gains
   the OPTIONAL pre-cooked chain (`cooked: None` at every existing
   authoring site — the generate-at-attach grandfather,
   byte-identical by construction; the corner attach consumes a
   present chain instead of generating). The admission validates a
   present chain device-free against the plan's own depth, the floor
   rule, the packed lengths and the base-identity law (typed
   refusals). **The on-disk artifact layout (magic `PRCOOK01`, LE
   fixed-width header + level table + contiguous packed payload +
   embedded SHA-256 — fully specified in the module's doc) is a
   PROPOSAL RETURNED FOR OWNER APPROVAL: nothing is persisted as
   project data (the batteries write only throwaway temp files), and
   no public contract exists until the owner ratifies** (the #293 G
   law's shape; the G01 §9 decision list). **The field's one
   measurable side effect, recorded: the FA-23 acceptance corpus's
   four asset-bearing Debug-render digests moved** (the render now
   carries `cooked: None`; the acceptance semantics, member order
   and typed refusals UNCHANGED — the pure-JSON and refusal cases
   keep their base digests exactly; the new pins MEASURED at this
   tree with the old values kept in the witness's comment).
2. **THE MANIFEST LAW HELD.** Licensing + source hashes live in the
   AUTHORING manifest only (deterministic text, std-only); the
   runtime artifact carries NO provenance beyond its content digest;
   the manifest's `artifact-sha256` row is the runtime's only
   identity input (witnessed: the identity strings appear in the
   manifest and nowhere in the artifact bytes).
3. **THE LOADER IS BOUNDED, FAIL-CLOSED, DEVICE-FREE (the #293
   law).** ONE opened handle; the metadata's length refuses above
   the 64 MiB ceiling BEFORE any read (witnessed on a sparse
   ceiling+1 file — nothing read); the read itself capped at
   ceiling+1 (a file that grows between stat and read cannot force
   an unbounded allocation); every structural contract typed
   (magic/version/extent domain/plan depth/floor rule/packed
   lengths/contiguous offsets/exact total/recomputed payload
   digest/manifest identity — the full refusal matrix witnessed,
   incl. the payload-tamper digest arm and the wrong-identity arm).
4. **THE CROSS-PLATFORM MIP BYTES ARE PINNED, BOUNDARIES
   INCLUDED.** The sRGB rounding-boundary byte pins (255/0→188,
   1/0→1, 10/11→11, 16/0→9, 200/100→160 — DERIVED from this pod's
   libm, each pair straddling the decode segment boundary
   (0.04045), the encode segment boundary (0.0031308) or the byte
   quantizer's half ties) + the linear-data exact ties (127.5→128,
   0.5→1, 1.5→2) + the format-level golden whole-artifact digest
   (18be1ff8…) ride the established color_contract byte-pin class
   on every CI platform — a platform whose libm shifts one of these
   boundaries one byte fails the pin. Linux MEASURED here;
   Windows/macOS carried by this candidate's CI (the standing
   disclose-on-first-run law).
5. **THE PER-MATERIAL COMBINED-SAMPLER PROTOTYPE (option (b))
   LANDED AS AN EXPERIMENTAL ATTACH POLICY.**
   `Renderer::attach_program_experimental(program, policy)` — the
   same T03 attach transaction, ONLY the binding-0 sampler policy
   differing: `PerMaterialSamplers` selects each material's sampler
   ONCE at attachment from the material's texture index (the
   sampler pool serving each policy lazily exactly as it serves the
   first asset's today — the census law holds); binding 0 becomes
   NON-immutable with the per-material writes carrying the sampler;
   the shadowed, reflection and skinned families follow the SAME
   table (each family's binding-0 branch, byte-identical on every
   legacy attach). `ImmutableFirstAsset` IS the landed attach
   (witnessed byte-equal through a third renderer). RED-first: the
   corrected-path witness failed at the legacy attach on the exact
   first-asset arms (the straddle pixel [50,50,50] vs its own
   nearest [86,86,86]; the stranded deep poses; the storage-swap
   capture divergence — red-at-legacy-attach.log), and passes under
   the prototype with the LAW byte-identical (each wall its own
   policy under BOTH storage orders; the strand law flipped; the
   two storage forms of the same content rendering byte-identical
   captures — the remapped-references law, drawn).
6. **A RECORDED RESIDUAL THE COMPARISON SURFACED: the sibling
   families' `repeat_sampler`/`nearest_sampler` BOTH return the
   pool's NEAREST sampler — so under the LANDED design the
   shadowed/reflection/skinned passes strand every chain
   REGARDLESS of storage order** (their "identical sampling to the
   unshadowed path" comments predate world-material roles). The
   comparison renders it: the shadowed deep-pose wall samples a
   BASE texel (best distance 0) under the landed design and the
   chain's 1×1 level (distance 9) under the prototype. The
   prototype is the correction; whether it (or G01 §4's option (a)
   per-material immutable shape) becomes the default is the owner's
   ruling on this comparison.
   **[E3 disposition, 2026-12-19 — the owner's handoff-21814363
   item-4 ruling] The residual is DISPOSITIONED UNDER B: the owner
   ruled B (`PerMaterialSamplers`) the implementation DIRECTION —
   under which every pass family follows the per-material table and
   the strand defect is corrected (the E3 battery's pass-specific
   witnesses: the shadowed deep wall SERVES under B, best ≥ 8,
   while the landed default keeps the stranded best 0) — with the
   production-default promotion DEFERRED to a separate sign-off, so
   the LANDED design's residual STANDS as the shipped behavior
   until that sign-off. Option (a) was never implemented and was
   never the measured comparator; the comparator is B vs the landed
   first-asset default. See `E3-SAMPLER-VALIDATION`.
7. **THE COMPARISON'S MEASURED SHAPE (llvmpipe, correctness-class —
   never owner-hardware performance):** descriptor counts IDENTICAL
   (2 pools / 4 sets at attach; 7 pools / 22 sets after all four
   legs arm — both designs, census-measured); the writes' sampler
   payload the SOLE structural delta (+8 B per binding-0 write, the
   counts per family code-derived and stated in the battery);
   texture memory identical (51,968 B); sampler census identical
   (3 — both policies created at the canonical order); attach
   8.64 vs 9.05 ms; the four passes' first-frame times and the
   12-pose sweep p50/p99 within run noise (1.70/2.00 vs
   2.05/2.55 ms — the RETAINED all-device-lavapipe.log's values);
   validation clean on every leg under both
   designs; the policy difference VISIBLE through all four passes
   (shadowed 17,038 / wet 2,742 / populated 1,557 differing
   pixels); the OLD failure reproduction preserved whole (the G01
   order-B strand law battery untouched and green; the legacy
   corner + orientation captures green at this tree — the uncooked
   grandfather byte-identical).

**The owner decisions this returns (nothing decided here):** the
on-disk artifact layout's ratification (ruling 1 — before ANY
persistence or public contract); whether the per-material sampler
shape becomes the default and in which form (option (b) as landed
vs option (a) — ruling 6's comparison is the evidence)
**[E3 truth-up, 2026-12-19: RULED — B the direction, the promotion
deferred + separate; option (a) never implemented, never the
measured comparator — see `E3-SAMPLER-VALIDATION`]**; the
migration ladder's remaining steps (the cooked-artifact READER's
integration beyond the experimental entry; step 4's
sampler-policy boundary); the street charter's authorization (G01
§8 — untouched).


## E3-SAMPLER-VALIDATION — B as the DIRECTION: the comparator relabeled, the pass-specific expected sampling, the forced-nearest negative controls, the cooked reload, and the separately-measured costs (2026-12-19, lane-recorded on `ee/sampler-validation`; the owner's handoff-21814363 item-4 ruling)

**The directive** (the handoff's PART 2 E3, verbatim scope): "B as
direction; default unchanged through compiler qualification; the
comparator relabeled (B vs the actual first-asset default; option
(a) named unimplemented); pass-specific expected sampling for
plain/shadowed/reflected/skinned; stable assignments across
reordered asset tables; forced-nearest negative controls; a real
cooked reload; descriptor writes / live table storage / attachment
cost / CPU+GPU frame tails measured separately." Owner-gated: the
default promotion sign-off; the physical/owner-hardware evidence
class. The arc: the measurement surface (the descriptor-write
census + the live-table census as `AllocationStats` fields) → the
RED (the forced-nearest negative control + the full battery) → the
fix (the pre-RED corner.rs byte-identical) → this record.

**Ruling 1 — THE COMPARATOR RELABELED.** The comparison's measured
comparator is B (`PerMaterialSamplers`) against the LANDED
first-asset default (`ImmutableFirstAsset`) — both in-tree since
the COOK landing. G01 §4's option (a) (per-material immutable
samplers baked at layout creation) was NEVER IMPLEMENTED and was
never the measured comparator; §4, §9 and §10 now carry the E3
truth-up, and the COOK entry's ruling 6 + owner-decisions
paragraph carry the disposition brackets (originals preserved).
The owner's ruling governs: B is the implementation DIRECTION, the
production default promotion is a SEPARATE sign-off, and the
landed default is unchanged by this lane (zero bytes of the
default route moved — `attach_program` still delegates to
`ImmutableFirstAsset`).

**Ruling 2 — PASS-SPECIFIC EXPECTED SAMPLING, all four families,
each at a COMPUTED pixel with the landed design's expectation
carried as the negative arm or control** (the battery
`sampler_b_pass_specific_expected_sampling_per_family`):
- PLAIN (magnified): the pixel-art wall's straddle pixel samples
  its OWN nearest policy EXACTLY under B (the lit oracle ±2;
  measured [9,9,9,255] at the straddle, pair distance 160) while
  the landed design BLENDS it (the first asset's trilinear) — and
  wherever the policies coincide (the whole world-wall half of the
  plain leg) the designs' plain captures agree with ZERO
  differing pixels.
- SHADOWED (deep, chain-clamped): B serves the chain (best
  base-texel distance 9, asserted ≥ 8 in the runner) and the
  landed family's shared nearest STRANDS it (best distance 0,
  asserted ≤ 2 — the negative arm).
- REFLECTED (wet, minified): the mirrored world-wall image
  discriminates through the Schlick blend (B far from the landed
  level-0 nearest — the captured pixel differs ≥ 8; the selector's
  expected delta is the Schlick factor × the LOD-ROBUST margin,
  floor 16, measured 0.37 × 105) while the mirrored PIXEL wall —
  whose own policy IS nearest under both designs — agrees (≤ 4,
  the control).
- POPULATED (skinned, magnified): the npc torso's face straddles
  discriminate (≥ 8; margin 49) and the STRUCTURAL control holds:
  a texel-interior 3×3 neighborhood renders FLAT under the landed
  nearest (spread [0,0,0,0]) while B's filtered sampling VARIES
  across it (spread [24,35,24]) — the exact proxy-shaded value is
  deliberately NOT pinned (the proxy skinned shader's own shading
  terms are not this battery's oracle; the flat-vs-varying pair is
  the sampling witness). The selector machinery (the straddle
  fractions ≥ 0.52 for deterministic nearest picks, the wrap-correct
  REPEAT tap indices, the LOD-robust margin sweep over the
  generated chain) is pinned device-free by the pure battery
  `the_pass_family_straddle_selectors_supply_discriminating_pixels`
  (8 pure tests green).

**Ruling 3 — STABLE ASSIGNMENTS ACROSS REORDERED ASSET TABLES.**
The same comparison content under the swapped storage (pixel art
first) with remapped material references renders BYTE-IDENTICAL
captures through ALL FOUR pass families under B (262,144 B each,
asserted per leg), with the census identical (samplers 3 — both
policy samplers created; pools/sets/uploads/writes identical; the
3-entry live table) and the deep strand law holding under both
forms. The assignment is by MATERIAL (the texture's own plan),
never by storage position — the storage order is invisible under
B, where the landed design's swap changes every wall's filtering
(the G01 order-B witness's law, unchanged).

**Ruling 4 — THE FORCED-NEAREST NEGATIVE CONTROLS (the teeth).**
The nearest-only mutation (the table selection ignoring each
plan's filtering) FAILS EVERY APPLICABLE TEST: at the lane's RED
commit (`487a7148`) the full render_mip_levels device suite exits
101 with 5 failed / 3 passed — the TWO pre-existing per-material
tests (the corrected-path witness's deep chain-served arm; the
four-pass comparison's shadowed strand-flip) plus all three NEW E3
witnesses fail; the three passing tests are the ordinary-attach
tests that never exercise B (inapplicable by construction). The
same probe at BASE main `1bd9fd6f` (a detached scratch clone, the
one-hunk mutation, the log retained) fails the same two existing
per-material tests — the teeth predate this lane and the new
witnesses extend them to every family. The fix commit reverted
the mutation (the pre-RED corner.rs byte-identical); the
battery's ASSERTIONS are byte-identical across the RED and the
fix (the fix additionally carries the clippy-driven selector
plumbing refactor — no assertion moved).

**Ruling 5 — A REAL COOKED RELOAD UNDER B.** The authoring half
cooks the fixture's three swatches to real files (the E2-hardened
v2 loader's digest-checked artifacts, temp-dir only — nothing
persists as project data) and DROPS the sources; the runtime half
loads from disk, attaches through the experimental per-material
entry, and draws the own-policy oracles from the LOADED bytes
(the world walls' bilinear close poses, the pixel art's nearest
straddle, the deep poses' 1×1 chain levels — all ±2 exact); then
everything drops and a SECOND fresh load from the same files (the
reload) renders BYTE-IDENTICAL captures (262,144 B, asserted).
The cooked round trip + the per-material selection are
reload-stable.

**Ruling 6 — THE COSTS MEASURED SEPARATELY (descriptor counts
alone cannot establish cost parity — the owner's words), each its
own census row, all MEASURED at the fix head on the pod lavapipe
stack (llvmpipe LLVM 19.1.7, Vulkan 1.4.305 — correctness-class,
never owner-hardware performance):**
- DESCRIPTOR WRITES (the new census at the device wrapper's
  single choke point): attach 10 writes / 240 payload bytes;
  plain-leg arming 0; shadowed 25 / 600; wet 26 / 624; populated
  12 / 288 — IDENTICAL between the designs at every phase
  (asserted). The COOK record's "+8 B per binding-0 write" is
  truthed by this measurement: the image-info struct carries the
  sampler field either way, so the write count AND payload are
  identical — the sole structural delta is the field's VALUE (a
  live handle under B), whose cost surfaces only as the
  non-immutable binding's per-draw sampler resolution (the
  attachment and frame-tail rows below, never conflated with
  byte counts).
- LIVE TABLE STORAGE (the new census fields): the landed design
  retains NO table (0 entries / 0 bytes, asserted); B's table
  carries one 8-byte sampler handle per material (3 / 24 B,
  asserted).
- ATTACHMENT COST: 12.68 vs 11.92 ms (single-run wall time on the
  software rasterizer — run-noise class; the first attach in a
  process pays the pipeline-cache warm-up, observed 23.20 vs
  12.02 in an earlier run — reported, never gated).
- CPU FRAME TAILS (the 12-pose sweep's submit wall time): p50
  1.50 / p99 2.00 / max 2.00 ms vs p50 1.50 / p99 1.96 / max
  1.96 ms.
- GPU FRAME TAILS (the sweep frames' timestamp-derived render
  ms, 12 samples): p50 0.98 / p99 14.39 / max 14.39 vs p50 1.04 /
  p99 12.66 / max 12.66 ms (the p99 single-spike is the sweep's
  first-tick outlier — reported, not gated).
All five rows are printed separately per design by the battery
(`E3: design …` lines, the retained fix-device-green.log) and the
write/table laws are ASSERTED; no row is derived from another.

**Ruling 7 — THE PRODUCTION SURFACE (additive, measured).** The
default route is untouched (zero bytes moved on any
`attach_program` path); the new census fields are additive
`AllocationStats` members counted at the `vkUpdateDescriptorSets`
wrapper (every family's writes ride the same choke point — the
count is exact by construction, not sampled); the battery's
fixture changes are confined to the experimental comparison
runner (the npc moved to [0,0,8] — the populated leg alone draws
it, the MAGNIFIED regime the skinned oracle requires; every other
leg runs population-free, verified by the byte-equal
cross-leg agreements) and the wrap-correct sampling helpers
(behavior-identical for every pre-existing caller — their uvs
kept the tap indices nonnegative; the E3 selectors reach wrapped
uv's the old `as u32` casts overflowed on, now `rem_euclid` — the
npc face spans the REPEAT seam and the deep chain levels shrink
below one uv).

**The gates** (all at the fix head, the logs retained in
`~/.local/state/opencode/e3-evidence/`): fmt clean; clippy ×3
clean (workspace all-targets / slice no-default+sqlite
all-targets / slice no-default+presentation lib+bins — every leg
run); the render_mip_levels battery 8 device tests + 8 pure
tests green on the pod lavapipe stack; renderer debug and release
suites green (the workflow's own awk); both RUSTDOCFLAGS
`-D warnings` doc legs clean; the docs gate + the count selftest
clean; g1 measured with the workflow's verbatim command + its own
awk (the lease below).

**The count lease (the pins the orchestrator's):** the
render_mip_levels binary gains +1 pure test (platform-uniform,
default composition) and +3 ignored device tests; g1 measured
**1128 passed / 62 ignored / 65 result lines** off main's 1127
(the workflow's verbatim command, render_mip_levels present) —
Windows composes +1 (1121 → 1122); the heavy sum +1 (1490 →
1491); renderer lib tests unmoved (459). The lane touches NO
workflow/scripts bytes.

**The owner decisions this returns (nothing decided here):** the
DEFAULT PROMOTION sign-off — B becomes the production default
only on this validation's correctness evidence PLUS the physical
class (the owner-hardware rig; the pod's llvmpipe rows are
correctness-class only, never performance claims); the promotion's
timing relative to the #291 sync window; whether option (a)'s
immutable-per-material shape is worth a competing implementation
before the promotion (it remains unimplemented — this lane's
evidence is B-only).


## INPUTDET-INPUTDETERMINISM — the whole editor input path on portable arithmetic + CASE 33 closed + the encounter look-at investigation (the owner's Dec-17 handoff brief item 5, choose-B; lane-recorded on `ee/input-determinism`)

**The directive** (the brief's item 5 verbatim): "Keep the portable
ring function. Move editor projection, picking, aim, pan, orbit,
framing and fractional zoom to matching portable arithmetic where
they influence edits. Avoid changing unrelated game-camera math.
Preserve the original Windows/Linux fixture. Add literal camera and
pointer bit patterns, unsnapped free drags, inverted snap and both
neighbors of half-step ties. Compare encoded documents after save,
reopen and undo across Windows, Linux and macOS. Include case 33
(evidence/doc-diff.log). Reproduce it on native builds before
closing the issue. Report intentional authored-value changes before
landing them. Never rewrite existing saves." And separately:
"Treat encounter look-at separately. Establish whether its values
reach authoritative state or fingerprints before proposing a
runtime change."

**Ruling 1 — the portable constructions (engine-core `trig`, the
`sin_cos` construction law's third direction).** Three new public
routes, each with its own green battery: `tan` (the `sin_cos` pair's
quotient — one f32 division of two bit-portable values; the
measured budget vs the host `f32` tan is worst 1 ulp over the
121-point grid on this libm, the bound asserted at 8 to hold on
every CI libm), `hypot` (the exact-widened f64 root: f32 squares
are exact in f64, one f64 sum-rounding, the IEEE-exact root, one
narrowing — measured 0 of 625 grid points off the host hypot on
this libm, the bound 4), and `powf` (the FDLIBM `e_pow.c 1.5
04/04/22` transcription verbatim in f64, one narrowing — every
table constant's bit image pinned, the C99 special table carried,
the integer-power exactness law pinned, measured 0 of 165 grid
points off the correctly rounded host-f64-pow narrowing on this
libm, the bound 4; the three recorded deviations in `trig`'s
provenance block: the f64-subnormal input rescaling dropped — an
f32-widened value never reaches it; the `__HI`/`__LO` word ops
restated as exactly specified `to_bits`/`from_bits` masking; the
final `scalbn` as `z · 2^n` with `2^n` built from bits, exact in
the reachable range).

**Ruling 2 — the editor seam (projection/picking/aim/pan/orbit/
framing/fractional zoom, moved TOGETHER).** The DEAUTH trace's open
residual (the projection/pick identity — one owner-level semantic
decision) is taken by this directive: `viewport::editor_aim` (the
same expression `waypoint_orientation` authors, on
`engine_core::atan2`/`hypot`) is the one tested place the editor's
aim derivation lives — the pick ray, the projection and every
navigation op convert through it; `viewport::editor_half_fov` (the
portable tan quotient) and `viewport::editor_perspective`
(`math::perspective`'s portable twin — same cells, the quotient
focal) carry the projection/pick identity onto the portable route;
`nav`'s orbit distance rides the exact-widened root, pan and frame
read `editor_half_fov`, and the wheel's ratio rides
`engine_core::powf` (the fractional-notch class). **The
game-camera routes are untouched by construction**:
`math::perspective` keeps the host `tan` and
`corner_demo::waypoint_orientation` keeps the host
`atan2`/`hypot` for the scripted route, the encounter arena and the
garage cameras (documented at both sites — their view bits are
presentation-only, and the charter's scope is the editor path).
**The Windows/Linux fixture is preserved**: the born pose is benign
on every measured libm (the born aim, half-FOV and distance are
bit-identical host-vs-portable on glibc), so the DEAUTH protocol's
authored bits — translation `[3f000000, 00000000, 00000000]` ·
rotation `[00000000, bf490fdb, 00000000]` · scale `[3fc00000,
3f800000, 3f800000]` — are UNMOVED by this landing (the protocol
witness re-ran them green post-swap), and on Windows the same
script's recorded bits were already these values.

**Ruling 3 — CASE 33 closed at the document level (the
reproduction).** The handoff review's controlled substitution
(host aim values into the Windows pointer path → the 115-byte
scene document differing at byte offset 103, `0x64` vs `0x60` —
the X translation `3f8c4f64` vs `3f8c4f60`) reproduces NATIVELY at
the base on this pod: the base's host-aim route authored exactly
the reviewer's `glibc-aim.bin` bytes (verified byte-for-byte
against the retained evidence), and the portable route authors
exactly the `windows-aim.bin` bytes — the witness pins the
Windows-measured 115 bytes as the literal every platform must
produce (the case-33 camera orbit (33, 0), the 780×460 extent,
press (390, 230), release (415, 251), unsnapped). **The
intentional authored-value change this makes (reported before
landing, per the directive)**: on THIS libm, unsnapped free drags
at navigated cameras author the portable route's bits — at camera
33 the X translation moves `3f8c4f60` → `3f8c4f64` (1 ulp, toward
the Windows-measured value), and the orbit-sweep census measured
816 of 4,000 swept rays divergent at the base (the class the
handoff's Windows-vs-glibc comparison measured end-to-end at 632
of 3,200 free drags) — after the swap every authored byte is
platform-uniform BY CONSTRUCTION. The snapped fixture's values do
not move; existing saves are never rewritten (the save path reads
authored values; reopening stored documents never reruns a
gesture). **The native Windows and macOS executions remain MARKED
OPEN** (this pod runs Linux only): the owner's rig runs the two
protocol commands on each platform — the byte literals inside the
witnesses make every comparison LOCAL (a divergent platform fails
its own run), and the printed `PROTOCOL LEG: case-33 document`
line is the cross-platform record. **[E8 truth-up, 2026-12-18:
CLOSED with scope — CI run `50241799210` (at `21814363`) ran the
case-33 witnesses green on Windows, Ubuntu and macOS ARM64; the
115-byte literal with the offset-103 byte `0x64` held on every
native host, closing exactly this regression. The macOS atan2
exhaustive sweep is a DIFFERENT leg and remains open — see the E8
entry.]** The pre-fix pair (the retained
`windows-aim.bin`/`glibc-aim.bin`) stays with the review's
evidence as the defect's measured record.

**Ruling 4 — the comparison battery (the brief's named classes,
all witnessed).** (a) Literal camera and pointer bit patterns: the
navigation pose literals (orbit (33, 0), pan (120, −40), frame,
one wheel notch — eye/target bits pinned) and the case-33 offset
pin (the reviewer's own `[c0bb9b03, c05fffff, c0c971f9]`). (b)
Unsnapped free drags: the case-33 witness (machine-level, through
the real press anchor and candidate math) plus the shared-geometry
oracle. (c) Inverted snap: the momentary invert flag zeroes every
step — the inverted free drag authors the SAME bits as the
unsnapped drag (witnessed). (d) Both neighbors of half-step ties:
per snap family, the tie and both f32 neighbors pinned — the
power-of-two-friendly translation (0.5) and scale (0.25) steps
keep the whole neighborhood on the tie's rung (the reviewer's
measured 0.25-family behavior, now a pinned law), while the
rotation step's (15°) predecessor falls to the zero rung (the
quotient's f32 rounding shifts — each family's law pinned as
literals, never assumed uniform). (e) Encoded documents after
save, reopen and undo: the born document, the authored document
(216 bytes), the reopen identity, the three-step journal undo
returning to the born encoding BYTE-FOR-BYTE, and the redo walk
returning to the authored encoding — all printed as protocol legs.
(f) The orbit-sweep ray census (4,000 rays, zero by construction —
816 at the base on this libm). Linux legs RUN; **Windows and macOS
MARKED OPEN** (the commands in `app::input_math`'s banner).
**[E8 truth-up, 2026-12-18: the battery legs ran green on all
three native hosts — CI run `50241799210` at `21814363`; the E8
entry records the run and adds the 216-byte literal witness.]**

**Ruling 5 — the encounter look-at investigation (the separate
item; the investigation IS the deliverable, no runtime change
proposed).** Two sites carry the same host expression, and the
investigation (the source trace, recorded at both sites)
establishes their different reaches: (a) `encounter_frame`'s
camera look-at NEVER reaches authoritative state or fingerprints —
`camera` holds the demo by shared reference (the look-at cannot
write the driver's state, the type system enforces it), the
recomputed pose feeds only the render view matrix, the visual
batches and the HUD, and `encounter_fingerprint_hex` reads phase,
ticks, rounds, counters, HP and adversary state/position — never a
camera field; the sight ray reads the AUTHORITATIVE yaw/pitch and
eye. The residual is a cross-platform rendered-pixel difference
only. (b) The benchmark's mirror (`encounter_benchmark`'s aim
script) DOES reach authoritative state: its look values fold into
`MoveIntent.look`, `tick` applies them to the authoritative
yaw/pitch, and the fire rays and counters downstream reach
`encounter_fingerprint_hex` — but it is the perf route's own input
script (the paired halves run in one binary, so the match holds),
no product input path and no cross-platform protocol consumes its
digest today. **No runtime change is proposed by this landing**;
(b) is recorded as the runtime determinism program's question (the
closure would be an owner dispatch in the DEAUTH-INPUTDET line:
`engine_core::atan2`/`hypot` already exist for the pair).

**Counts (the lease, relayed — never self-pinned):** engine-core
lib 528/0/2 → **537/0/2** (+9: the tan/hypot/powf contracts,
budgets and pins); engine-slice lib 664/0/3 → **673/0/3** (+9:
the input_math comparison battery — the aim seam, the sweep
census, the case-33 free drag, the inverted snap, the case-33
document, the encoded-documents undo walk, the pose literals, the
zoom ratio seam, and the tie neighborhoods; the reshaped zoom
clamp witness is a pre-existing test, net zero in the count — the
review's LOW-1 fold, the base re-measured 664); the headless
sqlite leg **unmoved at 324/0/2**
(the input_math module is presentation-gated; verified at the base
too). The g1 composition is MEASURED with the workflow's verbatim
command and relayed (the log retained with the lane's evidence).
One test RESHAPED (not weakened): the zoom clamp witness's strict
equality pinned the host route's bit-luck — the placed eye's
recomputed separation is the clamped value ± one ulp by
construction (`forward · clamped` rounding), documented at the
witness; the clamp invariant is asserted within that ulp.

**Out of scope, named:** the game-camera routes (the scripted
route's `waypoint_orientation` + host `perspective`, the encounter
arena, the garage — the charter's untouched class); the WGSL
`atan2`/`tan` builtins; the renderer's `planar.rs` test-only
`atan2` sites; the encounter benchmark's scripted intent (ruling
5b — the runtime determinism program's question); the native
Windows/macOS protocol legs (MARKED OPEN, the commands in the
banner) **[E8 truth-up, 2026-12-18: the battery legs ran green on
all three native hosts (CI run `50241799210`); the macOS atan2
exhaustive sweep remains the one open native leg — the E8
entry]** **[DEAUTH-DESKTOP truth-up, 2026-12-20: that last native
leg CLOSED — the macOS atan2 exhaustive CI job passed in run
`50556530407` (job `155997143951`), the Windows rerun (15 tests,
six protocol lines) is the retained `protocol.log` in
`~/.local/state/opencode/desktop-evidence-5a89be96/`, and the
cross-host diff job passed; the DEAUTH-ATAN2 ruling-4 truth-up
carries the witnesses. The encounter benchmark's scripted intent
(ruling 5b) stays its own separately-recorded boundary.]**.

## E1-AUTHORED-WORK-REPAIR — the baseline reconciliation + the history durability propagation + the zoom-clamp restoration (2026-12-18, lane-recorded on `ee/authored-repair` off main `21814363`; the owner-adopted handoff-21814363's first lane, brief "First protect authored work")

**The scope.** The handoff's three new decisions as ONE lane,
RED-first from `evidence/diagnostics.patch` (verified applying
clean at `21814363`; its three failing witnesses —
`review218_repeat`, `review218_repeat_repair`,
`review218_scale_fault` — captured BEFORE any fix, the logs at
`~/.local/state/opencode/e1-evidence/red-at-21814363*.log`): N1
the baseline-skip release blocker (a repeated edit disappears
after Save: Undo updates the working value while the saved
baseline keeps the pre-undo value, the re-entry compares clean
against the STALE baseline, the Save flush's clean-skip pushes
nothing, the durable object reverts to the undo's write), N2 the
uncertain-commit blocker (a SQLite commit failure DURING a scale
Undo returned `applied=true`, dropped depth 1→0 and left
`recovery_required` — the durability result was discarded on the
Rotate/Scale history arms), N3 the zoom-clamp test-strength
restoration (the #309 reshape replaced the exact clamp assertions
with one-ulp tolerances — SUPERSEDES the pr309 reviewer's
"no teeth lost" judgment; the owner rules the strict checks return
in exact-parameter form).

**Ruling 1 — N1, the affected-field baseline reconciliation.**
On every ACCEPTED history update the saved baseline of exactly the
AFFECTED field follows the working value the step restored
(`edit.rs` gains `mark_rotation_saved`/`mark_scale_saved` beside
the reparent's existing `mark_translation_saved`; the hub's
`absorb_history_outcome` calls them beside the per-field restores).
The service made the restored value durable (the step is only
reported applied on a confirmed acceptance or a VERIFIED no-op —
ruling 2), so the baseline always names the value the journal head
stores for the field; the re-entry that follows compares honestly
DIRTY and the Save flush's clean-skip (`hub/project.rs` — needed
NO change: the reconciliation restores its honesty) flushes it.
The reconcile touches ONLY the affected field — the other fields'
pending drafts survive the step (the owner's
affected-fields-only law; a whole `mark_saved` at the absorb would
lie clean over a still-pending draft — the wrong-fix shape the
`e1_history_reconcile_touches_only_the_affected_field` witness's
teeth pin, FAILING under a whole-`mark_saved` mutation probe). The
non-held object's stash arm already reconciled honestly (the
entry's field reverts; an entry equal to the durable document
retires) — the defect was exclusively the HELD object's
`saved_*` baselines.

**Ruling 2 — N2, the durability propagation + the advancement
law.** EVERY history arm of `apply_history_inverse`/
`apply_history_forward` returns the append's durability result:
`None` ONLY for a VERIFIED no-op (the journal head already stores
the value the step restores — `same_encoding` under
`head_stores_document`), `Some(AppendOutcome)` for a real append
(Move already carried it through `require_accepted`; Rotate and
Scale gained it — the `.map(|_| None)` discards removed; Reparent
already carried it; the structural Create/Remove arms gained the
accepted-receipt threading through `remove_object_inner`/
`restore_object_inner`, their non-accepted outcomes having always
refused through `require_accepted` BEFORE any advance could claim
them). The `undo()`/`redo()` advancement law: the stacks move ONLY
on `None` or `Some(Accepted)` — an uncertain or stale append
returns `ServiceError::Durability` carrying the raw outcome (the
step is never reported applied on an outcome the journal did not
confirm), the op is RETAINED exactly where it was, the write
channel stays closed (`absorb_outcome`'s existing law: `Unknown`
marks the recovery obligation, both close until reopen), and
reopen is the only exit: the journal's head IS the reconciliation,
the recovered tail serves the same op, and the retried step
applies. The hub surfaces the explicit uncertainty in the error
line ("the scene save outcome is uncertain (…). Reopen the project
to recover it") and never calls the absorb on a refused step — the
machine, its pending stash, and the visible value stay
bit-identical across the failed call (no draft loss; a LIFO
derivation recorded at the hub witness: the Save that makes an op
real flushes every pending entry, and any later draft's own newer
op pops first as a verified no-op — so at the moment a mid-undo
fault can fire the machine provably holds no pending draft ABOVE
it, and the failed step itself changes nothing).

**Ruling 3 — N3, the zoom-clamp restoration (the arithmetic
reason).** `NavCamera::zoom` now RETURNS the clamped distance it
placed at — the clamp's own output, bit-exact at the budget's
bounds — and the witness pins THREE exactnesses: (a) the CLAMPED
PARAMETER exactly (`MIN_ORBIT_DISTANCE`/`MAX_ORBIT_DISTANCE` by
bits — no tolerance), (b) the POST-PLACEMENT POSE bit-exactly
against the placement's own inputs (the aim captured at the caller
BEFORE the zoom, re-composed through `place`'s own fixed-order
arithmetic over `camera_forward`'s bit-portable FDLIBM `sin_cos` —
no aim round-trip, no host bit-luck), and (c) the post-placement
SEPARATION enumerated over the honest set — the bound AND BOTH ITS
NEIGHBORS. The arithmetic reason (the owner's own ruling
grounding): at 0.5 — a power-of-two binade boundary — the f32
spacing below (2⁻²⁵) is HALF the spacing above (2⁻²⁴), so "one ulp
of 0.5" measured upward covers TWO representable steps below the
boundary; `place` puts the eye at `target − forward · clamped`
with one rounding per axis, so the recomputed separation can land
one representable step off the clamped parameter in either
direction — which is why #309's one-ulp tolerance read as weakened
(its ulp admits both neighbors around the boundary asymmetry) and
why the exactness lives on the PARAMETER with the separation
enumerated ({0.5−2⁻²⁵, 0.5, 0.5+2⁻²⁴} at the near bound; both
neighbors ±2⁻¹⁸ at 48). A removed or inverted clamp saturates
orders of magnitude away and fails every pin. Never adjusted to
hide a regression: the pins were run and confirmed before landing
(the witness green at the head, the separation values measured,
not assumed).

**Ruling 4 — the superseded dirty-flag assertions (three existing
witnesses truthed, ZERO weakened).** The pre-N1 semantics the M3/
M4/working-flow witnesses asserted — "the dirty flag tracks the
SAVE gesture," dirty=true over a value the journaled inverse had
already made durable — was the stale-baseline observable the
release blocker rode (`the_m3_exit_demonstration…`'s post-redo
`assert!(dirty)`, `the_m4_undo_history_survives_the_restart`'s two
post-inverse `assert!(dirty)`s, and
`the_translation_field_edits_the_selected_object…`'s post-undo
`assert!(dirty)` — the last's own comment recording "the deeper
'dirty tracks the journal head' question" as an open residual:
N1 IS that ruling landing). Each flipped to the honest clean
assertion with the N1 reason at the site; every other assertion in
those witnesses unchanged. The `consequence_key…should_panic`
release-profile failure in the lane's first (non-canonical)
release runs is the witness's own documented DEBUG-ONLY design
(`debug_assert!` compiles out in release) — a measurement
composition note, not a defect; the canonical g1 composition is
debug.

**Ruling 5 — the seams actually touched (a charter disclosure).**
The chartered seam list named `edit.rs`, `hub/project.rs`,
`service/edits.rs`, `nav.rs`, and the two test files. The ruled
fix shapes required two adjacent composition points the list did
not enumerate: `hub.rs` (the `absorb_history_outcome` call site —
the per-field reconciles are edit.rs law but the hub is the one
composition place that knows a history step was accepted) and
`hub/run/editor_input.rs` (the ruling-4 truth-up alone).
`hub/project.rs` needed NO change (ruling 1). One writer per file
held throughout; no sibling lane's seam list includes either file
(E2–E8 are queued behind the sync pause; E9 is orchestrator-level).

**The teeth (the owner's "design the batteries accordingly").**
Mutation probes at the worktree, logs retained at
`~/.local/state/opencode/e1-teeth/`: (A) the three reconciles
removed → `e1_repeated_edits…`, `e1_redo_reconciles…`,
`review218_repeat`, `review218_repeat_repair` all FAIL; (A2) the
whole-`mark_saved` wrong fix → `e1_history_reconcile_touches_only_
the_affected_field` FAILS (the held rotation draft dropped,
reopened [0,0,0] vs [0.3,0,0]); (B) the Rotate/Scale threading +
advancement law reverted to the base defect → `review218_scale_
fault` + all six uncertain/stale/no-op service witnesses FAIL
while the reparent/structural witnesses stay green (they pin the
pre-existing fail-closed arms — their passing under the probe is
the proof they never depended on the new law). The N1 and N2
witness sets fail independently under their own probes (no
cross-carried vacuity).

**The coverage.** N1: translation/rotation/scale (the per-group
repeat matrix `e1_repeated_edits_survive_save_undo_reentry_for_
every_group`) + undo AND redo (`e1_redo_reconciles_the_saved_
baseline`) + multi-selection and the affected-fields-only law
(`e1_history_reconcile_touches_only_the_affected_field` — the held
draft AND the stashed draft both survive a translation undo's
reconcile) + ACTUAL reopen (every witness's oracle) + ordinary
editing (`review218_repeat`) + legacy repair
(`review218_repeat_repair`, the zero-scale history restoration and
its visible warning untouched — the TRS-EXP item-3 law rides). N2:
accepted / verified-no-op / uncertain / stale-rejected appends
(`e1_accepted_and_verified_noop…`, `review218_scale_fault` +
`e1_uncertain_commit_during_scale_undo_recovers_and_retries` /
`e1_uncertain_commit_during_{rotate,reparent,structural,scale-
redo}…` / `e1_stale_parent_during_scale_undo…`), each with the
recovery (close → reopen → the head's truth) and the retry (the
recovered tail serves the same op; the redo branch re-arms); the
hub composition witness `e1_uncertain_commit_during_undo_reports_
recovery_and_keeps_the_machine` drives the REAL writer fault
through the hub's own undo gesture (the new test-only
`arm_writer_commit_fault_for_test` seam, the
`enter_uncertain_commit_for_test` precedent's own shape).

**Erratum / current status (2026-12-23):** the affected-field witness does **not** exercise simultaneous multi-selection or batch undo. `crates/engine-slice/src/app/outliner.rs:141-175` stores one `selected: Option<u64>`; `crates/engine-slice/src/app/hub/battery.rs:6625-6719` moves that slot sequentially from object 2 to object 1, stashes object 2's rotation draft, performs one object-1 translation undo, and later saves both surviving drafts. The original “multi-selection” label above is therefore historical wording, not a current capability claim. Source base/head `5b3bdc9891aca0fc48b9470e9934944bce99ed73`, tree `e4df3e19115985ee6ba968927ed1c892c8d1c856`; source inspection command exited 0; evidence `/home/coder/orchestration/campaign/evidence/docs-truth/editor-source-initial.log` and `CLAIMS.md`.

**The gates + the count lease (all MEASURED at the fix head, the
logs at `~/.local/state/opencode/e1-evidence/`).** fmt 0; clippy ×3
0 (workspace all-targets / slice no-default+sqlite all-targets /
slice no-default+presentation lib+bins — the sqlite leg required
the new service witnesses to take the house's
`#[cfg(feature = "presentation")]` gate and the structural inner
paths' `AppendOutcome` import to lose its presentation-only
cfg); engine-core lib **537/0/2 unmoved** (one
`witness_query_cost` pod-observational timing flake in the first
full-suite run, the pr294 npc_memory class — 3/3 green isolated,
zero engine-core bytes in the diff); slice lib **701/0/3** (base
687 + the 14 name-exact); slice sqlite headless **335/0/2**
(movement 0 — the new witnesses are presentation-gated); both
RUSTDOCFLAGS="-D warnings" doc legs 0; docs gate 0;
count selftest 0. **g1 with the workflow's VERBATIM command + its
own awk (render_mip_levels present): 1117 passed / 58 ignored /
64 result lines, ZERO failures, both cargo legs exit 0** — main
21814363's 1103/58/64 + **14 passed / 0 ignored / 0 result lines**,
the 14 name-exact new lib witnesses (3 RED + 4 hub battery + 7
service), platform-uniform (all presentation-gated, no cfg(unix)
arms; Windows composes from its own base +14; the heavy sum keys
on the Linux leg). The log retained (`g1-part1.log`); the pin is
the ORCHESTRATOR's from these numbers, never the lane's. A
measurement-composition note for the reviewers: the lane's first
lib runs were `--release`, where the
`consequence_key…should_panic` witness's documented DEBUG-ONLY
design (a `debug_assert!` guard) reads as a failure — the
canonical g1 composition is debug, where it passes.

## E2-COOK-HARDENING — the experimental cook format's v2 hardening (2026-12-18, lane-recorded on `ee/cook-hardening` off main `40c77918`; the owner-adopted handoff-21814363's item-3 ruling: PRCOOK01 STAYS EXPERIMENTAL, the hardening authorized NOW)

**The scope.** The owner ruled the cooked-asset layout (PRCOOK01)
remains EXPERIMENTAL — no public contract, nothing persists as
project data — while AUTHORIZING the hardening work package now.
This landing is that package, wholly inside
`engine_renderer::cook` (one writer, one file). The owner's seven
independent controls — six defect shapes the review's diagnostics
patch demonstrated at the base, plus the payload-byte refusal that
already held — are pinned as PERMANENT tests; the format change is
VERSIONED (v2); the layout ratification itself returns to the
owner (nothing here persists anything).

1. **THE DIGEST IS BOUND TO THE CANONICAL METADATA + BYTES (v2's
   core change).** v1 computed the artifact digest over the PAYLOAD
   bytes alone — metadata (role, extent, level table, reserved row)
   was validated for internal consistency but NOT bound to the
   digest, so a doctored artifact rode a foreign digest: a role
   flip (PixelArt→GlyphAtlas, an sRGB→linear reinterpretation)
   LOADED, an extent/row reinterpretation (2×1→1×2, every
   structural contract holding, payload byte-identical) LOADED, a
   nonzero reserved byte LOADED. v2 hashes the artifact's canonical
   bytes with the digest row itself excluded — `header[0..40] ‖
   level table ‖ payload` — so every doctored metadata byte changes
   the recomputed digest and refuses (`DigestMismatch`). The
   reserved row is ADDITIONALLY canonical (nonzero refuses typed at
   the structural check — unwritten contract space a future
   revision can rely on).

2. **THE FORMAT CHANGE IS VERSIONED + THE MIGRATION POLICY.** The
   magic becomes `PRCOOK02` and the version row `2` (the magic's
   trailing digits and the version row move in lockstep — both
   state the format version). A v1 artifact REFUSES at the magic,
   typed, pinned by a hand-built golden v1 vector (a structurally
   valid v1 artifact that LOADS under the v1 loader — that load is
   the RED's other half). **The migration policy: RE-COOK FROM
   SOURCE.** No v1 artifact was ever persisted (the experimental
   law held — the batteries wrote only throwaway temp files), no
   v1 reader ships, and the central invariant makes regeneration
   the identity: the cook is the runtime's own pure functions over
   the source bytes. A ratified format is a compatibility surface —
   any future format change bumps both markers, lands golden
   vectors with the old values retained, and records the domain
   change here.

3. **ONE CHECKED SIZE CALCULATION BEFORE COSTLY WORK, AT EVERY
   ENTRY POINT — the budget divergence CLOSED.** v1's writer had no
   budget: it EMITTED the 4096² single-level artifact (96 +
   67,108,864 = 67,108,960 B — 96 B over the 64 MiB ceiling) that
   its own FILE loader refused and its MEMORY loader accepted
   clean. v2: the WRITER computes the artifact's exact total from
   the plan's own floor arithmetic (checked mul/add throughout)
   BEFORE generating the chain, and refuses `OverBudget` naming the
   exact predicted size (the packed payload is then verified
   against the budget — an internal divergence refuses, never a
   silent size change); the MEMORY reader enforces the SAME ceiling
   BEFORE any validation; the FILE reader's metadata-first refusal
   is unchanged. The 4096² incompatibility is resolved EXPLICITLY
   in the fail-closed direction: the writer refuses to produce what
   the readers would refuse (the read cap STAYS at 64 MiB until
   MEASURED residency and peak allocations justify a change — the
   owner's ruling; ruling 8's battery is the standing measurement).

4. **THE ~22.4 MiB COMMENT TRUTHED.** The v1 comment claimed "the
   largest admissible RGBA8 chain the planner can plan is 4096×4096
   (~22.4 MiB packed)" — WRONG twice: a complete 4096² chain
   carries (4¹³−1)/3 = 22,369,621 TEXELS (the ~22.4M figure the
   comment conflated with MiB) × 4 B = 89,478,484 B of payload
   across 13 levels (+ 384 B of header + rows = 89,478,868 B — far
   OVER the ceiling), and even a 4096² SINGLE-level artifact is
   over (by 96 B). The truthed declaration, enforced identically at
   all three entry points: extents 1..=16384 per axis (the
   representable domain) SUBJECT TO the 64 MiB artifact budget;
   the measured anchors: the largest square CHAIN-bearing extent
   is 3547² (67,083,932 B total), a 2048² chain is 22,369,980 B,
   the largest square SINGLE-level extent is 4095² (67,076,196 B;
   single-level tops at 16,777,192 texels), and 4096² is over in
   BOTH shapes. Every figure is pinned by the budget control's
   asserted `OverBudget` totals.

5. **THE INCORRECT-SOURCE + AMBIGUOUS-MANIFEST REJECTIONS.** The
   writer now admits a source only under its own declared shape: a
   2 B/texel declaration refuses typed (v1 cooked it silently — the
   generator checks only bytes == width×height×4, so the
   declaration traveled nowhere and the artifact stated 4), a base
   whose length disagrees with the extent refuses at the cook door
   with the cook's own message. An identity field carrying a line
   break refuses (the manifest is line-oriented: v1 cooked a name
   of "two lines\nartifact-sha256: <64 zeros>", injecting a FORGED
   digest row ahead of the real one, and the parser's
   first-match-wins read the forgery). The parser now refuses a
   duplicate `artifact-sha256` row outright (duplicate or forged —
   never guess which is real).

6. **THE SEVEN INDEPENDENT CONTROLS, EACH A PERMANENT TEST** (the
   owner's directive — the battery designed so each experiment
   PROVES its claim): the role flip (accepted at the base, must
   refuse — `DigestMismatch` both with and without the identity
   check); the reserved byte (accepted, must refuse — typed
   `Malformed` naming the reserved row); the extent/row
   reinterpretation (accepted and LOADED AT 1×2, must refuse); the
   payload byte (refused at v1 — pinned so it cannot regress while
   the digest's DOMAIN changes around it); the 2-byte texel
   declaration (cooked, must refuse at the WRITER); the multiline
   name (cooked with a forged row, must refuse at the writer AND
   the parser must refuse the duplicate); the 4096² budget
   divergence (written-then-refused-then-accepted, now: writer
   `OverBudget` 67,108,960 / 89,478,868, both readers refusing
   IDENTICALLY, asserted error-for-error). RED-first: all seven
   captured failing at `40c77918` (commit `414f3a0d`, 7 failed / 9
   passed, exit 101, the log retained gzipped at
   `~/.local/state/opencode/e2-evidence/red-at-40c77918.log.gz`);
   the handoff's diagnostics patch re-derived at the same base
   through its own two witnesses (`review218_cook_identity` /
   `review218_cook_budget` — role/reserved/extent-and-row
   "accepted", "2-byte source declaration … accepted true",
   "multiline label: parsed digest matches actual false",
   "bytes=67108960 … file=Err(OverBudget) … in_memory_ok=true";
   the log retained; the patch file itself never lands — its
   engine-slice vehicle is not this lane's file).

7. **THE GOLDEN VECTORS + THE COUNT ARITHMETIC (all measured at
   the lane head).** The format-level golden whole-artifact digest
   re-pinned for v2 —
   `27eee9912b0de1a32b8c7663731702dec474db65d8c19cd87e329ea678360d43`
   for the 45×27 fixture, reproduced identically across two
   independent runs (v1's payload-only-domain
   `18be1ff8fb709edb0beb11ff1a834b7075234aa36a5edaca407105774e6d914a`
   retained in the witness's comment — the FA-23 convention); the
   v1-refusal golden vector (ruling 2); the sRGB
   rounding-boundary byte pins UNMOVED (the generator is
   untouched — byte-identical chains, the central-invariant
   round-trip battery green throughout). The renderer battery
   moves **450/0/9 → 459/0/9 in BOTH profiles** (+9 name-exact:
   the seven controls + the migration pin + the residency
   witness; all pure CPU tests, platform-uniform, no cfg gates);
   **g1 UNMOVED** (engine-slice untouched by this lane): the
   workflow's VERBATIM command + its own awk = **1117 passed / 58
   ignored / 64 result lines, ZERO failures, both cargo legs exit
   0** (render_mip_levels present; == main's pin — the logs
   retained). The workflow's renderer pins (450, both the shard
   and the release legs) are the ORCHESTRATOR's to move from these
   numbers, never the lane's. Gates at the head: fmt 0; clippy ×3
   0/0/0 (workspace all-targets / slice no-default+sqlite
   all-targets / slice no-default+presentation lib+bins); both
   RUSTDOCFLAGS="-D warnings" doc legs 0; docs gate 0 (the
   drift-check tail green); count selftest 0.

8. **THE MEMORY EVIDENCE (the read cap's standing measurement).**
   The residency witness cooks + loads the largest practical
   admissible chain (a complete 2048² WorldMaterial chain: 12
   levels, 22,369,620 B payload, 22,369,980 B artifact) and prints
   the process's peak resident set beside the artifact's own bytes
   (VmHWM where the OS exposes it — a printed measurement, retained
   in the lane's evidence log, deliberately un-asserted and
   cfg-free under the renderer battery's platform-uniformity law).
   MEASURED on this pod (Linux, debug, the test alone under
   `--test-threads=1`, the log retained): peak resident 18,432 →
   98,776 KiB — the cook+load's transient working set (source base
   16.8 MiB + the generated chain + the packed payload + the
   artifact, ≈ 80 MiB at peak) against the 39,146,836 B (37.3 MiB)
   live chain+base the loaded asset holds. A budget-admissible
   artifact at the ceiling's edge (~64 MiB) would amplify to a
   ~3×-of-artifact transient — the measured shape the owner can
   rule the cap's future on (any raise needs exactly this class of
   evidence, per the ruling).

**The owner decisions this returns (nothing decided here):** the
v2 layout's ratification (before ANY persistence as project data or
a public contract — the G01 §9 law); the read cap's future (ruling
8's evidence is the standing input); the migration ladder's next
steps (E4's internal integration experiment consumes this hardened
reader).

## E8-INPUT-EVIDENCE — the case-33 native closure + the 216-byte literal document + the marker scoping + the macOS-exhaustive CI leg spec (2026-12-18, lane-recorded on `ee/input-evidence` off main `40c77918`; the owner-adopted handoff-21814363's item 9)

**The directive** (the adopted brief's item 9): record the native
case-33 passes and the Windows exhaustive; correct the stale open
markers WITH SCOPE; add the literal navigated constrained drag
with inverted snap and fractional zoom; compare the complete
216-byte document (or its digest) across native jobs; collect the
macOS exhaustive SEPARATELY from the GPU session; the encounter
view-only camera stays unchanged.

**Ruling 1 — the native record (what ran, and what that closes).**
CI run `50241799210` (2026-12-18, all three jobs at checkout
`21814363` — Windows job `154955921369`, Ubuntu job
`154955921473`, macOS ARM64 job `154955921609`, the heavy-shard
g1 legs) ran EVERY input_math witness green on all three native
hosts — including `the_camera33_unsnapped_free_drag_authors_the_
portable_bits`, `the_camera33_document_is_the_portable_encoding`
(the 115-byte literal, offset-103 byte `0x64`), the inverted-snap
witness, the orbit-sweep census (zero by construction) and the
sqlite-gated protocol legs. Because the witnesses pin their
artifacts as IN-TEST literals, each host's green pass IS the
cross-host comparison: **the case-33 regression is CLOSED at the
document level on the native record** (the exact 115-byte
document, offset 103 = `0x64`, produced on Windows, Ubuntu and
macOS ARM64). The Windows exhaustive sweep is RECORDED from the
owner's rig (the retained `axis.log`: 21,390,950,400 comparisons,
worst 1 ulp vs the narrowed reference, host f32 seam divergent
467,286, 352.57s release) beside the Linux runs already retained
(`~/.local/state/opencode/atan2-evidence/`). **The macOS
exhaustive remains the one open native leg** — see ruling 4.
**[2026-12-20 CLOSED: the spec'd mac CI leg ran and passed as
"macos-15 atan2 exhaustive (the DEAUTH protocol's macOS leg)", job
`155997143951` of CI run `50556530407` (retained `ci-331.json`,
`~/.local/state/opencode/desktop-evidence-5a89be96/`); the
DEAUTH-ATAN2 ruling-4 truth-up carries the full witness set.]**

**Ruling 2 — the stale open markers corrected WITH SCOPE (the
doc-truth defect class: a doc that lies is a defect).** The
markers claimed "Windows, macOS — MARKED OPEN (this pod runs
Linux only)" for legs the native CI had already run green. Every
correction carries its scope: the INPUTDET entry's ruling 3 + 4 +
out-of-scope list and the DEAUTH-ATAN2 entry's ruling 4 now carry
dated E8 truth-ups (the battery legs closed by run `50241799210`;
the macOS atan2 exhaustive sweep kept open as its OWN leg — never
silently widened or narrowed), and `app::input_math`'s module
banner, census print and witness docs state the same scoped truth
(the LEGS paragraph now separates the battery legs — closed on
the native record — from the exhaustive-sweep command's own leg
state: Linux RUN, Windows RUN+RECORDED, macOS open). The
`atan2-evidence` record set carries the native-run excerpts and
the exhaustive figures (ruling 5 below).

**Ruling 3 — the literal navigated constrained drag (the 216-byte
shared artifact).** The new input_math witness
`the_navigated_constrained_document_is_the_pinned_216_byte_form`
drives the brief's exact gesture: the case-33 camera NAVIGATED
(orbit (33, 0)) plus ONE FRACTIONAL wheel notch (`zoom(0.5)` — the
`powf`-ratio class), the CONSTRAINED gesture family (the Y-ring
rotation, the scale X-shaft, the translate X-shaft, in the
protocol's own order), all under the INVERTED snap (the unsnapped
route — every authored byte is the raw drag arithmetic, no grid
to absorb a libm ulp; the authored bits `translation 3efffff4 ·
rotation bf4907ef · scale 3fcaaaab` are one ulp-class away from
every snap product). The press pixels aim the protocol's own
world points projected through the navigated camera
(`viewport::view_projection_for`, the tested per-camera seam —
never a second derivation). The complete document — the
transform-bearing 216-byte encoding (51-byte header + the
165-byte object with the rotation and scale sections) — is PINNED
as the in-test literal `PINNED_NAVIGATED_DOCUMENT`, measured on
this pod (Linux; the measured actual, SHA-256
`1e80742b3b9caf1e9afb0ef4f87420f5b38559349aec409fc4d500b31167fcd4`,
the in-tree hand-rolled hash): the shared cross-host artifact the
brief demands — before this witness the 216-byte routine
(`encoded_documents_across_save_reopen_undo`) confirmed only a
local round trip. The witness also asserts in-process
repeatability (bit-identical), gesture ENGAGEMENT (a mis-aimed
press falling to the free drag would leave the document at the
115-byte form — caught before the literal is consulted), the
reload round trip restoring the authored bits, re-encode identity
and the same-encoding no-op re-save. TEETH (the mutation probe,
measured): a one-byte doctor of the literal's scale word
(`0x3f`→`0x40`) FAILS the witness; the restored literal passes —
any divergent host fails its own run, which is what makes each
native CI job the comparison. The printed leg line (length +
SHA-256 digest + the authored bits) is each host's record for the
CI-side comparison legs (ruling 4).

**Ruling 4 — the workflow surfaces (the ORCHESTRATOR-HELD LEASE;
this lane never edits `.github/workflows/`).** Two CI legs are
specced exactly and relayed for the orchestrator to compose and
land: (a) **the cross-host protocol-leg comparison** — a step in
the heavy-shard g1 job (which already runs the input_math battery
on all three OS) that re-runs the battery with `--nocapture`,
tees the log, uploads it as a per-OS artifact, and a small
follow-up job that downloads the three artifacts and diffs the
`PROTOCOL LEG:` lines pairwise (exit 1 on any difference — the
printed legs are the cross-platform record); (b) **the macOS
atan2 exhaustive sweep** — a DEDICATED macos-15 job (kept
SEPARATE from the GPU/rig session and from the other mac legs,
per the brief) running the protocol's second command
(`cargo test --release -p engine-core --lib atan2_full_axis --
--ignored --nocapture`, the `#[ignore]`d release leg whose own
assertion carries the 1-ulp budget), with the printed
`EXHAUSTIVE AXES:` summary recorded into the run's step summary.
The exact YAML steps live in the lane's evidence
(`~/.local/state/opencode/atan2-evidence/e8-ci-legs-spec.md`)
and in the relay; the lease law held — zero workflow bytes
touched by this lane.

**Ruling 5 — the evidence record.** The native-run excerpts (the
three CI job logs), the Windows exhaustive figures and the
measured 216-byte document (hex + SHA-256) are retained at
`~/.local/state/opencode/atan2-evidence/` (`case-33-native-
record.md` + the raw excerpts), beside the DEAUTH record set; the
DEAUTH-REPORT's open markers carry the same scoped truth-ups.

**The encounter camera: UNCHANGED** (the charter's own boundary —
verified by the diff: this lane touches `app::input_math.rs` (the
battery + the marker truth-ups) and the DECISIONS record alone;
zero contact with `encounter_frame`, the encounter camera, the
benchmark mirror or any production input path — the new witness
is `cfg(test)` test-tier like the whole module).

**Counts (the lease, relayed — never self-pinned):** ONE new
engine-slice lib test (sqlite-gated, default-features
composition, platform-uniform pure CPU): slice lib MEASURED
**702/0/3** at the lane head, five consecutive full runs green
(base `40c77918` composition 701/0/3, +1 = this witness; the
first-ever run under peak sibling-lane load carried one
pod-observational timing flake — name unretained by a tail-only
capture, five clean re-runs green, the pr294/scaling-evidence
precedent class, zero contact with this lane's files); the g1
aggregate MEASURED with the workflow's verbatim command + awk
(the log retained, render_mip_levels present): **1118/58/64** off
main's pin 1117 — the orchestrator's pin move (+1 Linux, Windows
composes +1, the heavy sum +1); the core shard, renderer shard,
sqlite headless leg (335/0/2, UNMOVED — the module is
presentation-gated, the headless composition excludes it) and
every integration binary UNMOVED. Gates at the lane head: fmt 0,
clippy ×3 0, both RUSTDOC doc legs 0, docs gate 0, count selftest
0 (pre-pin green, logic-based).

**Out of scope, named:** the macOS exhaustive RESULT itself (the
CI leg must run it — this lane specced the leg, never claimed the
result); the cross-host 216-byte comparison RESULT on
Windows/macOS (the branch's own CI run executes the witness on
every native host — until it runs, the 216-byte cross-host claim
is the Linux measurement plus the case-33-class construction
argument, scoped exactly so); any encounter-camera or
benchmark-mirror change (E7's lane); any fingerprint or baseline
movement (none).

## E7-BENCHMARK-GENERATOR — the portable benchmark input generator + the per-tick aim fingerprint (2026-12-18, lane-recorded on `ee/benchmark-generator` off main `40c77918`; the owner-adopted handoff-21814363 item 8 / the E7 lane)

**The authorization and the motivation.** The adopted brief ruled
(item 8, the `[Δ]` over the standing accept-as-authored): leave the
encounter camera alone; AUTHORIZE the portable benchmark input
generator on the EXISTING core functions, with a labeled legacy
comparison, raw look/yaw/pitch/fire/counters PER-TICK fingerprints
compared across hosts (not just finals — the digest misses aim
differences), a versioned workload if results differ, and NO silent
baseline or fingerprint reset (any re-baseline owner-gated). The
motivating evidence: the 4,800-tick controlled substitution (Windows
host vs Linux glibc `atan2f`/`hypotf`) measured **806 differing
raw-look ticks / 1,354 yaw-or-pitch ticks / 0 fire / 0 counters /
0 per-tick world fingerprints, final digests matching** — the
benchmark aim script's host math manufactures real aim differences
that every digest the rig compares is structurally blind to
(`encounter_fingerprint_hex` folds no camera field — the INPUTDET
ruling-5 trace). This lane's RED reproduced that evidence
**digit-exact natively on Linux glibc** (host route vs the engine's
pair, same 4,800 ticks: 806/1,354/0/0/0 — the log
`e7-evidence/red-at-40c77918.log`), which is also a corroboration
of the handoff's measurement: glibc's f32 `atan2f`/`hypotf` produce
the same bits on both rigs, and both diverge from the engine's
FDLIBM-construction routes at the same knife-edge population.

**Ruling 1 — the generator (the seam closure INPUTDET ruling 5b
deferred to this dispatch).** `Workload::inputs` — the benchmark's
aim script, the mirror `encounter_frame`'s presentation-only
look-at records — now computes its look deltas on
`engine_core::atan2(-dx, -dz)` and
`engine_core::atan2(dy, engine_core::hypot(dx, dz))` (the
DEAUTH-ATAN2 construction the editor aim seam and the gizmo ring
already consume). With the encounter sim already byte-portable
(the FA-04 adversary work, the case-33 closure), the whole scripted
route — generator inputs, authoritative aim, fire rays, counters,
world digest — is now host-independent bits, and the rig's
cross-host comparisons sit on construction instead of the host
libm's knife edge. The fire decision (`Workload::fire_decision`)
reads only the tick index and the selected weapon's cooldown, so
it was already host-independent by construction (pinned by the
battery's census). On this host the swap leaves every world digest
UNCHANGED (measured: per-tick world fingerprints equal and finals
identical across all eight workload cells, generator vs legacy —
the printed rig fingerprints are the same values at the head as at
the base); on other hosts the rig's world digests now converge to
the portable values instead of following the host libm. The rig's
paired halves (`Outcome`) additionally compare the full-run aim
chain (ruling 3) — the paired match previously could not see an
aim difference between halves for exactly the digest-blindness
reason this lane closes.

**Ruling 2 — the labeled legacy comparison.** The pre-E7 host-math
route is retained VERBATIM as `Workload::legacy_inputs`,
test-only and labeled LEGACY at every print, never used by the
rig. The battery's
`legacy_host_math_divergence_is_labeled_and_counted` drives
generator vs legacy over the full 4,800-tick workload and prints
the census (this host: 806/1,354/0/0/0, first differing tick 610;
the RED's enduring form). The divergence counts are HOST-LIBM
FACTS, printed and never pinned (they differ per platform by
nature); the pinned classes are the structural ones — the fire
census is exactly 0 (fire reads no aim state), and the aim chains
differ exactly when the raw look bits do (a chain that ignored its
inputs could not pass the coupling).

**Ruling 3 — the per-tick aim fingerprint (the cross-host
comparison artifact).** `AimChain` folds, for every scripted tick,
the raw `MoveIntent.look` input bits, the fire decision, the
post-tick authoritative yaw/pitch bits and the six counters, in
fixed order on the engine's own `Fingerprinter` (domain
`engine-slice/encounter-aim-workload/v{INPUT_WORKLOAD_VERSION}` +
a per-tick domain for localization; test builds retain the per-tick
digests and locate the first difference). The charter's core claim
is pinned STRUCTURALLY by
`aim_chain_catches_aim_differences_the_world_digest_misses`: a
controlled ulp-class substitution (every tick's yaw delta shifted
one representable step — the motivating evidence's substitution
class, made deterministic on the portable route) leaves EVERY
per-tick world fingerprint and both finals equal while the aim
chains differ. That witness doubles as the no-silent-reset guard:
if camera fields ever enter `encounter_fingerprint_hex`, its
per-tick-equal assertions fail — a world-digest scope change is an
owner-gated re-baseline, never a silent one. The full-workload
chain is pinned to the measured digest
`294d41058f3de5f8` (`generator_aim_chain_is_reproducible_and_pinned`
— byte-identical across repeated runs first): every CI leg runs
this pin, which IS the charter's cross-host per-tick comparison
(a platform whose generator chain differs fails there; the
difference is investigated and versioned per ruling 4, never
re-pinned). Scope: the chain is the INPUT-WORKLOAD's own evidence
artifact (rig + battery) — it adds no product surface, no save
format, and no change to any existing fingerprint or pin.

**Ruling 4 — the workload version.** `INPUT_WORKLOAD_VERSION = 1`
is stamped into both chain domains and the rig's banner/outcome
lines. The bump law: the version moves — and the movement is
recorded here — whenever the workload's RESULTS differ from the
prior version's (a cross-host generator-chain difference included,
which would be a determinism defect to investigate first). v1 is
this landing: the host-math script with the aim deltas moved onto
the engine's bit-portable pair.

**Counts (the lease, relayed — never self-pinned):** slice lib
701/0/3 → **704/0/3** (+3 name-exact: the reproducibility+pin
witness, the blindness witness, the labeled legacy census — all
presentation-gated, platform-uniform, no cfg(unix) arms); the
headless sqlite leg **unmoved** (the module is presentation-gated);
engine-core unmoved (zero engine-core bytes in the diff). The g1
composition is MEASURED with the workflow's verbatim command
(incl. `--test render_mip_levels`) + the workflow's own awk and
relayed (the log retained with the lane's evidence); the pin is
the ORCHESTRATOR's from these numbers.

**Ruling 5 — the native-Linux execution of the expanded benchmark
(measured, the log retained
`e7-evidence/benchmark-native-linux-lavapipe.log`).** The full rig
(`--benchmark-encounter`) ran natively on this pod on the rebuilt
user-local lavapipe stack (Debian trixie `libvulkan1` 1.4.309 +
`mesa-vulkan-drivers` 25.0.7 + `libllvm19` + the X11/xcb/drm/wayland
deps, unpacked to `/tmp/opencode/vulkan-e7/root`;
`SDL_VIDEODRIVER=offscreen`, `VK_ICD_FILENAMES=lvp_icd.json`):
llvmpipe (LLVM 19.1.7, 256 bits), Vulkan 1.4.305, 1280×720, all
eight cells × both halves, exit 0. Every paired match holds WITH
the aim chain in `Outcome` ("matched logical outcomes at tick
781" ×8); the per-cell `aim_workload_v1` digests print
(Rest `aec46d02364e8d8d`, Precision `47e0d00775ea7952`, Spread
`059e481924fda565`, Stress `9890faf0e72229a5` — identical across
paired halves and across cameras: the script drives the same
authoritative aim regardless of camera mode, the presentation
half differs only in rendering), and every world fingerprint
equals the battery's and the base's values exactly (the generator
leaves the rig's world digests unchanged on this host, measured
end to end). Correctness-class software-renderer evidence, never
owner-hardware performance (the standing rig law).

**Out of scope, named:** the encounter camera look-at
(`encounter_frame`'s presentation-only residual — UNTOUCHED, its
boundary note truthed to the closure only); the world digest's
scope (owner-gated; guarded, not changed); the CI workflow (the
orchestrator-held lease — the pin composes through the standing
count law); the macOS/Windows legs of the chain pin (they run as
this candidate's own CI legs; corrected from actuals on any
mismatch, the t01 discipline).

## E5-STREET-PLANNING — the 40 m street planning package + the generated one-shop street-module fixture (2026-12-18, lane-recorded on `ee/street-planning` off main `40c77918`; the owner-adopted handoff-21814363 item 6)

**The charter.** The owner-adopted handoff's item 6 ruling: planning + a
generated one-shop fixture ONLY; the corner FROZEN as the reference scene;
the 40 m production scene, purchases, codecs, final hardware and performance
budgets all owner-gated. The lane delivered (1) the planning package —
[STREET-PLANNING.md](STREET-PLANNING.md), the 40 m production scene's design
doc: the module layout, the asset inventory, the LOD/mip budget, the
measurement plan, every scaled figure labeled a HYPOTHESIS — and (2) the
generated one-shop street-module fixture —
`crates/engine-slice/tests/render_street_module.rs` at `f0bb1c1d`, the G01
one-shop pattern at street scale: generated swatches, the drawn verification
on the pod lavapipe, the measured disk/residency figures. Correctness-class
evidence only, never owner-hardware performance claims. NOTHING purchased;
no codec; no new dependency (the dep census 4/4/0/12/18 unmoved — no
manifest, no lockfile contact); no hardware commitment; no budget.

**Ruling 1 — the module is the plan's unit and the fixture's scene.** The
8 m street module (the shop lot + its street half: sidewalk at curb height,
beveled curb, road half with a painted centerline) is both the planning
doc's repeating unit and the fixture's rendered scene — the plan's figures
are the fixture's measurements scaled, never independently asserted. The
five-module 40 m composition is a HYPOTHESIS (disk ≈ 482,540 B, residency ≈
490,860 B at identical swatch reuse — swatch sharing dedupes by digest in
the cook manifest, lot variety grows it); every enforcement of a budget
waits for the owner's rig (the measurement plan §5: the fixture's own
workload re-run on the actual lower-tier hardware, the cook/sampler
prerequisites E2/E3 resolved first, the streaming-before-scale ladder
carried from G01 §8.4).

**Ruling 2 — the fixture proves its claims (the owner's experiment law).**
The drawn verification is exact where the GPU's LOD arithmetic is clamped
(the G01 discipline): the SIGN BAND close pose (the vertical plane, the
bilinear hypothesis under the trilinear sampler at negative LOD) and the
ROAD CENTERLINE close pose (the street's own surface class — a horizontal
lifted plane, the ray intersected on the marking's own y) each assert
≤2/255 against the same public CPU lighting reference over the same decoded
texels, on pixels selected a safe margin (≥0.25 texel) from every texel
boundary; the FAR pose at the street's full 40 m asserts the brick chain's
served law (the sampled pixel inside the chain's lit envelope). The census
laws pin: samplers 3 (the world-first attach's lazy trilinear beside the
atlas and scene-nearest samplers); the staging pool power-of-two and
covering the whole upload batch (131,072 B ≥ the 96,508 B chain payload —
the pool's documented quantum law, one growth event); validation clean
across the battery. The pure batteries pin the arithmetic: the admission +
the cook artifact exactly the sum of bases plus generated chains (96,508 B
measured on a real file), the residency exactly the floor-rule chain sum +
mesh + materials (98,172 B), every swatch extent ODD, and the two-band
signage/structure discrimination on the actual generated bytes (every lit
interior signage texel more than 8/255 from every lit interior structure
texel under the same lighting — the margin the drawn oracles' hypotheses
ride, deduplicated exactly over the distinct lit sets).

**Ruling 3 — the corner stays the frozen reference, proven.** The lane
touches NO production file, NO corner file, NO legacy battery (a new test
binary only). The proof re-run at the fixture's tree on this pod's
lavapipe, logs retained at `~/.local/state/opencode/e5-evidence/`:
`render_corner --ignored` 1 passed (the pixel oracle 0/255 + the warmed
census exact), `render_mip_levels --ignored` 5 passed (the G01 one-shop's
disk/residency re-measured BYTE-IDENTICAL to the G01 record: 48,156 B /
49,196 B — the rebuilt stack's cross-validation), `render_orientation
--ignored` 1 passed.

**Ruling 4 — the pod's lavapipe stack was REBUILT (a tooling record).**
The prior user-local stack (`/tmp/opencode/vulkan25`) was wiped with /tmp;
the pod has no system Vulkan. The lane rebuilt the stack user-local from
Debian trixie packages (mesa-vulkan-drivers 25.0.7-2+deb13u1,
libvulkan1 + vulkan-validationlayers 1.4.309.0-1, libllvm19 19.1.7-3+b1,
libz3-4 4.13.3-1, the xcb/drm/wayland closure — extracted, never
installed; the ICD + validation-layer manifests rewritten to the local
library paths). The device reports llvmpipe (LLVM 19.1.7, 256 bits), cpu,
Vulkan 1.4.305. The G01 one-shop's byte-identical re-measurement (ruling
3) is the rebuilt stack's equivalence witness for the correctness class.
The measured calibration (STREET-PLANNING §4's table, all from
`e5-evidence/street-module-device-lavapipe.log`, exit 0): disk 96,508 B,
residency 98,172 B, texture_bytes 134,912, samplers 3, staging pool
131,072 B (1 growth event), upload submits 2, blocking wait ~210 µs, CPU
frame ms p50/p99/max 2.29/2.53/2.53 over the 40-frame sidewalk dolly, GPU
render ms p50/p95/p99/max 1.56/1.72/9.40/9.40 (the first-frame
pipeline-warm-up outlier class disclosed — one earlier run showed 152.60
at the same p99 slot), validation 0.

**Ruling 5 — the docs-watch wiring rides the landing (the #298 lesson).**
STREET-PLANNING.md lands ALREADY WATCHED: the engineering index row +
ENTRY_DOCS (`scripts/ci-docs-gate.sh`) + the workflow's pull_request doc
paths carry it in the same commit (the drift lane's #305 precedent; an
entry doc landing unwatched is the no-checks residual class #298 closed).
No count pin, no test-list entry, no workflow count surface moves in this
lane (below).

**The gates + the count lease (all MEASURED at the fixture head
`f0bb1c1d` — the crates content of the branch head; the docs commit above
it moves no count — and re-verified at the branch head, the logs at
`~/.local/state/opencode/e5-evidence/`).** fmt 0 (`cargo fmt --all --
--check`); clippy ×3 = 0/0/0 (workspace all-targets / slice
no-default+sqlite all-targets / slice no-default+presentation lib+bins);
both RUSTDOCFLAGS="-D warnings" doc legs 0 (workspace + slice
no-default); the docs gate 0 (links, crate inventory, trigger
classification, register drift — all green with the new entry doc
watched); **g1 with the workflow's VERBATIM command + its own awk
(render_mip_levels present in the log): 1117 passed / 58 ignored / 64
result lines, ZERO failed result lines, both cargo legs exit 0** — the
standing pin UNMOVED (the fixture's test binary is deliberately NOT in
the g1 list: the listing + the count pins are the orchestrator's per the
lease law). The count selftest's two failures are the standing
unlisted-binary class (the G01 precedent, disclosed): "tree target(s) NO
heavy group lists: render_street_module" + the tree enumeration 87 vs 86
— red-until-pin, the ORCHESTRATOR's from these numbers. **The lease
relayed for the orchestrator's pin landing: the new binary
`render_street_module` joins the g1 list (+1 result line, +2 passed
platform-uniform — the two pure batteries, both presentation-gated so
Windows composes identically; the device test stays #[ignore]d like the
G01 device tests); g1 1117 → 1119 passed / 58 ignored / 64 → 65 result
lines; the heavy sum and the Windows pin compose from their own bases
(+2/+1); the lavapipe CI leg for the street module joins the
render_corner step's own command shape when the orchestrator wires it.**
The lane's own binary measured: `cargo test -p engine-slice --test
render_street_module` = **2 passed / 0 failed / 1 ignored**, exit 0; the
device leg `-- --ignored --nocapture --test-threads=1` = 1 passed, exit
0.

## REPARENT-REDO — the reparent experiment's methodology redo, diagnostic only (2026-12-19, lane-recorded on `ee/reparent-redo` off main `40c77918`; the owner-adopted handoff-21814363's E6, the brief's item-7 ruling "the ratio stays diagnostic; the condition-based cutoff NOT ratified — the experiment REDONE with correct methodology")

**What this is**: the owner ruled the prior reparent experiment's
methodology wrong (the pr308/TRS-EXP item-2 battery) — the rebuild was
computed and DISCARDED (`let _ = rebuilt;` with the identity Euler),
bypassing the storage conversion under review; the shear metric read
the WORLD frame after the new parent's scale re-applied (cancelling
the candidate local's shear exactly); the scale/orientation metrics
mixed local and world frames. This lane REDOES the experiment with the
corrected methodology, behind the same `cfg(test)` boundary
(`scene.rs`'s test module), with **NOTHING enforced** — no threshold,
no live hierarchy change, no production byte touched (the entire
crates diff is inside `#[cfg(test)] mod tests`). Any threshold or
live-hierarchy change from these figures is a LATER owner ruling.

**The RED (the owner's ruling made executable)**: the lane's first
commit (`6452b038`, test-only off `40c77918`) asserts the owner's
three analytic controls through the PRIOR experiment's own metric
shapes — the uniform and quarter-turn controls pass under either
methodology, but the SHEAR control (the 45°-rolled child under the
(2,1,1)-scaled parent, the owner's constructed 3/5) reads **0.0**
through the prior world-frame metric (the (2,1,1) parent cancels the
candidate local's (0.5,1,1) shear exactly — the mixed-frame defect
the owner named); the failing log retained at
`reparent-redo-evidence/red-at-40c77918.log`.

**The corrected calculation** (`trs_decompose_to_stored` +
`trs_inverse`, test-mod-local): the candidate local L′ = P_q⁻¹·W
derived through the analytic inverse (the matrix-recompute stage's
own arithmetic — STAGED, never a production path today); its
CANDIDATE-LOCAL SHEAR measured BEFORE any recomposition; L′
decomposed to the ACTUAL STORAGE FORM — translation, the Euler triple
[pitch, yaw, roll] EXTRACTED from the normalized signed columns by
the house's deterministic pair (`engine_core::atan2` +
`engine_core::hypot`, never host libm — platform-uniform by
construction), the YXZ principal branch — and REBUILT through the
same `local_transform_matrix` the storage reads; the rebuilt world
P_q·rebuilt compared against the original world W **in the same
frame** on position (∞-norm), orientation (normalized-column
cell-max), scale (per-axis column-norm) and shear (normalized
column-dot); plus the Euler branch's own fidelity (the extracted
triple against the matrix it came from).

**Ruling 1 — the owner's three controls reproduce EXACTLY** (the
battery `trsexp_redo_the_owners_three_analytic_controls`, the RED
witness evolved to the corrected methodology): the exact uniform
scale change → local scale error **0.5** (world preserved through
the actual storage: ~1e-6); the exact quarter-turn parent → local
orientation error **1.0** (world preserved exactly); the 45° child
under the (2,1,1) parent → candidate-local shear **0.6** with the
world through the actual storage rebuild **NOT preserved**
(orientation 0.26, scale 0.25 — the T·R·S storage's own
representability boundary: it cannot hold a sheared local). These
three figures are WHY the error figures cannot set thresholds: the
legitimate range reaches 0.5 and 1, and the true boundary is shear,
not any error magnitude.

**Ruling 2 — a SECOND methodology defect the corrected controls
caught**: the prior experiment's per-column dominant-entry sign rule
mints a SPURIOUS −1 on proper rotations (a quarter-turn parent
produces negative-dominant columns), which flips the rebuilt axis —
the quarter-turn control's world-preservation fact FAILS under the
dominant rule with a 1.87 orientation error on a legitimate
reparent. The redo signs the scale by the linear part's DETERMINANT
(the local winding): det < 0 → exactly one axis (convention: axis 0)
carries the −1 with its rotation column flipped, keeping the stored
rotation proper and the rebuild faithful — the clean reflection
control round-trips EXACTLY (world 0/0/0/0) and the reflected chain's
winding reads −1 (the retained sign law).

**Ruling 3 — the actual pitch singularities are BENIGN for the
storage round trip** (measured, the idealized divergence is not the
f32 behavior): at the child's pitch exactly ±FRAC_PI_2 with live
yaw/roll, the Euler branch reads its yaw/roll from the collapsed
entries and lands on the WRONG branch — but the wrong-branch pair
CANCELS in the rebuild (the gimbal-lock invariant: yaw − roll at
+π/2, yaw + roll at −π/2; the f32 FRAC_PI_2's own cosine of
−4.37e-8 — never exactly zero — keeps the pair consistent): the
measured branch error is ~1.8e-7 and the world round trip stays at
f32 noise. The (π/2 − 1e-3) neighbors show the same noise floor. An
exactly-zero pitch cosine would strand the invariant; that
idealization is unreachable through f32 FRAC_PI_2.

**Ruling 4 — the case grid** (all diagnostic-only, printed): the
clean reflection (representable, world preserved), the
reflected×rotated combination (the boundary: local shear 0.36, world
orientation 0.45), the exact quarter-turn (representable), the
sheared ancestry (local shear 0.38, world NOT preserved), real
magnitudes (100/0.01/1: local scale error 89.3, world scale error
6.4e3 at ratio 1e4 — the ratio printed DIAGNOSTIC-ONLY, still
falsified as a rule by the owner's controls; it reads −0.5 under
reflection).

**Ruling 5 — the cost + allocation census**: the DEPTH ladder
(compose p50/p99, debug/release): 2.4/2.6µs → 108/125µs at depth 64
(debug), 437/534ns → 7.0/11.9µs (release); the WIDTH ladder (a fan
of 1..64 leaves under one rotated root): per-compose p50
3.23→3.42µs (debug) / 249→242ns (release) — FLAT in population (the
scalability law measured, pinned by a 3× flatness assert). The
allocation census (the thread-attributed counting allocator): the
compose walk 5 events / 992 B per call (the chain Vec's 4→64 growth
ladder, identical debug and release — deterministic); the service
reparent op ~62 events / ~6.5 KiB per op (the whole revision
machinery, this thread's census).

**Ruling 6 — the production doors witnessed end-to-end** (the
EXISTING laws, nothing new enforced): a pending DRAFT survives the
reparent with its world pose intact (the recompute addresses the
VISIBLE state; a descendant's own draft rides the same preservation;
the descendant's durable local untouched — the P0-EDITOR-2 B law);
the refusal doors are ATOMIC — the 1e-3 subtree tolerance (the
far-anchor 1e8 cancellation refusing typed), the singular new parent
(a zero scale axis up its chain, installed through the permissive
raw door), and the non-finite local (the 3e38+3e38 overflow) each
refuse with NOTHING installed (the document bit-identical); the full
parent + local data reverses through REOPEN (a child carrying a full
triple reparented, closed, reopened durable, undone — the recorded
parent + local restored verbatim — and redone; the presentation
composition's history surface). The retained checks (sign-winding,
finite, singular, translation-only, the 1e-3 descendant tolerance)
are untouched — their own witnesses green in the same runs.

**Counts** (MEASURED, the workflow's verbatim g1 command + its own
awk, `render_mip_levels` present in the log, both cargo legs exit 0;
the log retained at `reparent-redo-evidence/g1-measured-at-head.log`):
g1 **1121 passed / 58 ignored / 64 result lines, ZERO failures** —
main's 1117 pin + the **+4 platform-uniform** lib witnesses (the
controls, the drafts, the refusal doors, the reopen reversal — all
four ride the default-features composition every g1 platform runs;
Windows composes 1111 → 1115). The slice lib (default) 701 → 705;
the headless sqlite lib 335 → 338 (+3 — the reopen reversal is
presentation-gated). The core/renderer/persist shards unmoved (the
crates diff is scene.rs's test module alone). The pin is the
ORCHESTRATOR's from these numbers, never the lane's.

**The owner-gated next decisions**: any refusal threshold derived
from these figures (the brief's explicit "No threshold or live
hierarchy change until reviewed"); the matrix-recompute stage itself
(the staged seam this experiment measures for — the production
reparent recomputes the translation alone today); the shear
boundary's product disposition (the measured world error 0.26/0.25
for the sheared-local class is the figure a future ruling would
threshold on).

## E4-INTERNAL-INTEGRATION — the migration ladder's INTERNAL step: manifest-from-disk → evict → reload → compare, rendered through sampler policy B (2026-12-19, lane-recorded on `ee/internal-integration` off main `1bd9fd6f`; the owner-adopted handoff-21814363's item-5 ruling — the INTERNAL integration experiment dispatched NOW, only project save/load compatibility and public persistence staying gated)

**What this is**: the owner's item-5 ruling dispatches the migration
ladder's middle rung ahead of format ratification — load the
manifest from DISK, remove source access, load validated cooked
assets, render using **B** (PerMaterialSamplers, the owner's
"B as direction" ruling; the shipped default stays
ImmutableFirstAsset), evict, reload and compare. This landing is
that experiment as PERMANENT witnesses: one device test
(`render_mip_levels`' `cooked_manifests_from_disk_evict_reload…`,
the established cook device home — no new binary, so no g1
result-line movement) driving the whole ladder on the pod's
lavapipe stack, plus two pure cook-reader witnesses (the disk-pair
round-trip + reload identity; the typed tampering refusals with
last-good retention). NOTHING persists as project data (every test
write is a throwaway temp file, removed); the OUTER rungs —
project save/load compatibility and public persistence — remain
OWNER-GATED exactly as the brief rules them.

**The RED discipline, honestly**: no defect shape exists at this
base. The lane's scratch probe ran the whole ladder green at
`1bd9fd6f` (manifest-from-disk loads; reloads byte-equal; the
in-renderer replacement after a drawn frame retires the drawn
generation through the fence-waited retirement gate; the re-render
byte-exact; the tampered artifact refusing typed; the live scene
untouched) — the probe's retained log is
`~/.local/state/opencode/e4-evidence/probe-at-base.log`. The
witnesses therefore land as the ladder's PERMANENT law (the
charter's "RED-first WHERE DEFECT SHAPES EXIST" is conditional; the
E5/E6 lanes had shapes, this one does not — disclosed, not papered
over).

1. **MANIFEST FROM DISK, SOURCE ACCESS REMOVED.** The authoring
   half cooks the fixture's three swatches to real artifact +
   manifest files and DIES (a scoped block — the runtime half holds
   only the disk PATHS). Each generation reads the manifest FILE
   and derives its identity check from the manifest's own
   `artifact-sha256` row (`manifest_artifact_digest` over the
   read-back text) — no in-memory digest handoff anywhere on the
   runtime path. The pure witness pins the metadata rows' agreement
   with the loaded artifact's facts (role, extent, levels — a disk
   pair whose rows disagreed with its artifact would be a pair
   defect, not a runtime discrepancy).

2. **RENDER VIA B + THE BYTE-EXACT RELOAD COMPARISON.** The loaded
   assets attach through the ordinary public experimental entry
   (`attach_program_experimental`, policy
   `PerMaterialSamplers`); the close-pose oracles assert each
   wall's OWN policy over the LOADED bytes (the world walls
   bilinear, the pixel art nearest at its block-boundary straddle)
   and the deep-pose oracle asserts the loaded chains' 1×1 level —
   validation-clean. **EVICT**: the second attach on the live
   renderer is the ledger's REPLACEMENT — the retirement gate waits
   the drawn generation's last referencing fences, then releases
   its device residency (the probe verified a plain lit scene
   carries none of the five blocking pass families, so the swap
   after a drawn frame is the SUPPORTED machinery, not luck).
   **RELOAD**: a second disk generation loads; the witness asserts
   the assets byte-identical (extent, role, bytes, chain, digest)
   BEFORE the re-attach. **COMPARE**: all three pose captures
   (close, mid-sweep, deep) BYTE-IDENTICAL across the evict/reload
   boundary — the charter's verify-item, drawn end to end.

3. **THE EVICTION'S RELEASE LAW (the LIVE census).** After the
   replacement the device texture census returns EXACTLY the
   pre-eviction value (no accumulation across generations) and the
   staging pool is REUSED (capacity and growth events unchanged) —
   both live, content-relative laws, platform-uniform. The
   replacement's creation cost is printed as MONOTONIC deltas
   (samplers +2, descriptor pools +1, sets +3, device memories
   +5/+6 run-to-run — the retired objects destroyed, the counters
   creation-only by design); the CPU-side peak-residency estimate
   (the admitted generation's `resident_device_bytes` at BOTH
   sides of the swap — 67,360 B for this fixture) prints as the
   ledger's own peak-resident-generations census surface.

4. **SAFE REFUSAL + LAST-GOOD RETENTION.** A tampered payload byte
   refuses `DigestMismatch` typed (corruption named, never a wrong
   render); the pure witness adds the manifest digest-row tamper
   refusing `IdentityMismatch` (the registry no longer vouches for
   the intact artifact) and the restore closing the loop (the
   healed pair loads again, byte-identical to the last good).
   The failed reload displaces NOTHING: the LIVE scene renders on,
   byte-exact, after the refusal — the retention the charter's
   "continued access to the last good asset" names, drawn.

5. **THE RESIDENCY MEASUREMENTS (AGENTS priority 6, the charter's
   witness set).** The duplicate-chain census, exact and asserted:
   the PAYLOAD is the level set the device receives (level 0 IS
   the base); the parsed host form retains the base TWICE for
   chain-bearing assets (`asset.bytes` beside the chain's own
   level 0 — 21,760 B duplicated on this fixture; the
   single-level asset is not duplicated); the artifact bytes
   equal payload + 72 B header + 24 B per level row (33,608 B on
   disk — the cold copy). The attach census: device texture bytes
   51,968 (floor 8,192 + scene-side 43,776 = payload 33,056 + the
   device's own image padding and staging tails 10,720 — printed,
   never pinned: driver-territory), exactly one texture allocation
   per asset (asserted), staging pool 65,536 B power-of-two
   covering the 33,056 B batch (asserted), permanent staging tail
   0 B (the pooled batch). The host peak prints as VmHWM at the
   ladder's points (3,072 → 4,608 after the loads → 107,520 KiB at
   the tail — the software rasterizer's device copies are host
   memory, so the peak includes every duplicate chain form;
   run-order movable, never asserted).

**Counts (the lease relayed, the pins the ORCHESTRATOR's)**: the
renderer lib 377 → **379** (+2 name-exact: the disk-pair round
trip + the typed tampering refusals; platform-uniform, zero cfg
gates) — the workflow's two renderer package pins compose
459 → **461**. The device ladder rides `render_mip_levels`'s
existing `#[ignore]`d device set: **g1's ignored 59 → 60**
(+1 platform-uniform; passed and result lines UNMOVED — no new
binary, no new pure test in the g1 surface). The heavy aggregate
(the passed sum) UNMOVED at 1490. All measured with the workflow's
verbatim g1 command + its own awk (`render_mip_levels` present in
the leg; the log retained at
`~/.local/state/opencode/e4-evidence/g1-measured-at-head.log`).

**The owner-gated next decisions**: the ladder's OUTER rungs —
project save/load compatibility and public persistence (the
brief's exact gate: conditional on the corrected format, itself
awaiting the E2 layout ratification); the sampler default
promotion (E3's separate sign-off); any residency budget derived
from these figures (the read-cap ruling's "until measured
residency and peak allocations justify a change" — these are the
internal-step measurements; the owner rigs the physical class).
## COOK-STORAGE-HARDENING — the overnight B2+B7 phase 1: the publication seam, the provenance row and the manifest contract (2026-12-19, lane-recorded on `ee/cook-storage` off main `1bd9fd6f`; the owner-adopted overnight handoff's B2+B7 ruling at its stated boundaries: PRCOOK02 canonical, the 64 MiB cap KEPT including header and level table, NO 4096-squared admission, the v1 re-cook migration policy preserved)

**The scope.** The owner-adopted overnight directive (HANDOFF.md,
2026-12-19) approved landing the cook hardening at the CURRENT
boundaries, converting the desktop review's three observed
behaviors into failing assertions BEFORE fixing them. The desktop
probes were reproduced on the pod first (the REPRODUCE.md pattern,
a disposable export of `1bd9fd6f`; the logs retained at
`~/.local/state/opencode/cook2-evidence/cook.log` + `store.log` —
digit-matching the desktop's own logs, the same
`cook_checks-9637255ba9fb3da6` test-binary hash class), then the
RED was captured at `2e53033a` (three failing assertions, the
identity-contract witness green at base — no defect shape there,
the E4-style disclosure) and the fix landed on top. One file owns
the production change: `engine_renderer::cook` (the E2 lane's
file; the battery grew in the same module). The layout, the golden
vectors, the metadata-bound digest and the v1 re-cook policy are
UNTOUCHED — the format-level golden digest
`27eee9912b0de1a…60d43` still pins (the artifact bytes are
byte-identical; only authoring-boundary and publication behavior
changed).

1. **THE PUBLICATION SEAM (case a — the resized public byte
   vector).** The desktop cooked a valid artifact, resized its
   public byte vector to 67,108,865 B, and the direct writer
   returned `Ok(67108865)` while the reader refused
   `OverBudget` — and a successful write would have DISPLACED a
   good destination file with bytes the runtime rejects. The fix:
   `write_cooked_artifact` REVALIDATES at publication, BEFORE
   touching the destination, through the SAME validation core the
   readers run (`validate_cooked_artifact`, the extracted
   slice-based core — one law, both seams, no duplicated check):
   the same 64 MiB ceiling (the budget now governs cook, WRITE and
   BOTH readers — four entry points), the same structural
   contracts, the same digest recompute, and the identity check
   against `CookedAsset::digest` (the manifest's value — a foreign
   artifact under this asset's identity refuses
   `IdentityMismatch` at the write). The battery proves the law
   end to end: for the resize AND every mutation class the reader
   refuses (truncation, trailing bytes, payload byte, header byte,
   digest row, a foreign artifact), the write error EQUALS the
   read error, and an existing good file SURVIVES every refusal
   byte-identical and still loads.

2. **THE PROVENANCE ROW (case b, the digest half — the stale
   all-zero source digest).** The desktop's `SourceIdentity`
   carrying `source_sha256 = 0…0` cooked clean, publishing a
   provenance row that described nothing. The cook now VERIFIES
   the identity's source digest against the actual RGBA8 base
   (`SHA-256(source.bytes)`) and refuses typed — a stale,
   placeholder or conflicting provenance row never publishes. The
   choice between DERIVE and VERIFY was taken as VERIFY (the
   fail-closed house law: the field stays honest input, and a
   caller's mistake is named rather than silently overridden); the
   battery's fixture helper now derives the digest, and every
   external caller already passed the honest value.

3. **THE BOUNDED MANIFEST CONTRACT (case b, the parsing half).**
   The desktop's single-row parser accepted a manifest with a
   doctored extent row riding an injected DUPLICATE license row
   (it "only promised to extract one digest" — so a row set it
   could not vouch for). `manifest_artifact_digest` now enforces a
   CLOSED, bounded contract: the byte length is at most
   `COOK_MANIFEST_MAX_BYTES` = 4096 (checked BEFORE any row work —
   bounded reads and parsing), the first row is the exact
   `postrust-cook-manifest v1` header, every row is a
   `key: value` line with a key from the writer's fixed nine-key
   table (unknown keys and non-row lines are ambiguous content and
   refuse), and NO key appears twice (a duplicate or forged row of
   ANY key refuses — never guess which is real). The cook refuses
   an identity whose manifest would exceed the same ceiling (the
   budget law's shape: the writer can never emit what the parser
   refuses). The role, extent, payload, reserved-byte, level-order
   and size controls are all RETAINED (the E2 battery untouched
   and green).

4. **THE IDENTITY CONTRACT (case c — witnessed, not repaired).**
   The desktop's substitution experiment is the CONTRACT, adopted
   verbatim: a MATCHED replacement artifact + its own neighboring
   manifest pass together when the caller chooses the pair's
   digest, while the ORIGINAL digest held separately refuses
   `IdentityMismatch`. A durable project resolves its OWN expected
   identity — the disk pair cannot vouch for itself against a
   project holding a different expectation — and a deliberate
   reassignment is an EXPLICIT edit (the project acknowledges the
   new digest), never a silent neighbor-file swap. The witness
   (`a_substituted_pair_chooses_its_own_digest_but_a_held_identity_refuses`)
   pins all three legs plus the identity DISTINCTION the Phase-2
   envelope must keep: the manifest's row is the artifact's
   CONTENT digest (the canonical-bytes domain, the digest row
   excluded), NEVER the whole file's hash — two different
   identities. No production change: the behavior already held at
   the base (the RED disclosure above).

5. **LAYERING PRESERVED.** The publication revalidation and the
   manifest contract are AUTHORING-side only; the draw path is
   untouched (no new policy or filesystem work at render time —
   the load path's validation core is the same pure functions,
   merely extracted so both seams share one law); the renderer
   still knows nothing of persistence; nothing persists as project
   data (every battery write stays a throwaway temp file, removed).

**The counts (measured, the workflow's verbatim commands + awk; the
pins are the orchestrator's).** At the lane's pre-hop head
`ae81b955`: renderer package **463/0/0/9** (base 459 + the 4 new
controls, platform-uniform, zero cfg gates); renderer lib 377 → 381;
slice lib 709/0/3 and core 537/0/2 unmoved (zero
engine-slice/engine-core bytes in the diff); g1 (the workflow's
verbatim two-command leg + its own awk, `--locked --offline`)
**1127 passed / 59 ignored / 65 result lines, zero failures, both
legs exit 0** — unmoved (the renderer lib is not in g1's target
set; `render_mip_levels` present in the leg, 12 tests / 7 passed
/ 5 ignored — the pr320 review's LOW-1 fold: the earlier "14/14"
was this tree's pre-#317 binary figure; the hopped tree's own log
reads 12/7/5). **The
composition hop onto post-#318 main `230a9a82` (#317 +2 renderer,
#318 +1 g1)**: the TWO #317-appended `cook.rs` source_identity call
sites (:1713/:1784; the base test's :1645 site unchanged) take the
asset argument — the pr320 review's LOW-2 fold: the earlier
"four call sites" wording overcounted; the pins 465/383 unaffected
(test-count arithmetic exact)
(the provenance law's helper signature — the mechanical both-keep
named above, resolved in the hop); the COMPOSED renderer lease
RE-MEASURED at the hopped head: **465/0/0/9** (main's 461 + this
lane's +4 — the log retained at
`cook2-evidence/tests-renderer-hopped.log`), renderer lib **383**
(main's 379 + 4), the hopped battery 22/22 (this lane's 20 + #317's
2, green under the hardened cook); the g1 pins take main's
1128/63/65 composition (this lane's diff touches no g1 target); the
renderer package pins 461 → 465 and the selftest shard aggregate
2212 → 2216 landed in the hop commit (YAML + `bash -n` + the
selftest + the docs gate verified before it). Windows composes the
renderer shard identically (platform-uniform); the heavy aggregate
rides main's 1491.

**The gates (all measured at the branch head).** `cargo fmt --all
-- --check` exit 0; clippy ×3 SEPARATELY in sequence (the
workflow's three verbatim legs — workspace all-targets / slice
sqlite all-targets / slice presentation lib+bins) 0/0/0; the
targeted cook battery 20/20 green in debug; the lib matrix
(core/renderer/slice) green; the integration set
(replay_fixture/seek/transfer, cli_corpus, render_mip_levels,
render_street_module) green headless; the wgslc oracle + the
review218/e1 lib filter green; both `RUSTDOCFLAGS="-D warnings"`
doc legs exit 0; the docs gate, the dep census (4/4/0/12/18) and
the count selftest exit 0 (the register row landed before the
drift check).

**The owner-gated next decisions**: the Phase-2 tagged-envelope
proposal (the project store's domain-tagged object + a texture
kind, `AssetKind`/`AssetRef` in `app/scene/assets.rs` — the
isolated round-trip prototype this lane delivers next); any live
wire change, public compatibility promise or valuable-project
rollout riding it; any change to the 64 MiB ceiling (STAYS until
measured residency justifies otherwise — the owner's standing
ruling).

## COOK-STORAGE-P2 — the tagged envelope + the texture kind + the isolated project round trip (2026-12-19, lane-recorded on `ee/cook-storage-p2` off the phase-1 head `870d5e4b`; the overnight handoff's B2+B7 "approved as an isolated prototype" ruling — disposable projects only, the live wire, public compatibility and valuable-project rollout OWNER-GATED)

**The scope.** The desktop's store probe found a valid raw PRCOOK02
artifact REFUSES `StoredObject::new` (no leading domain tag — its
magic parses as a bogus u64 tag length), and its whole-file hash is
NOT the embedded cook digest. This landing is the envelope that
answers both, drawn end to end on disposable projects. NOTHING
persists outside throwaway test directories; every owner-gated
surface (live wire changes, public compatibility promises,
valuable-project rollout) is named below, untouched.

1. **THE ENVELOPE SPEC (version 1, `postrust/cook-texture/1` — the
   domain tag carries the version; any change bumps it).** The
   stored-object form the persistence store already admits, with
   the cooked pair as the payload: the length-prefixed domain tag,
   then the u64-length-prefixed MANIFEST section (bounded by
   `COOK_MANIFEST_MAX_BYTES`), then the u64-length-prefixed ARTIFACT
   section LAST (bounded by `COOK_ARTIFACT_MAX_BYTES` — the cook's
   own ceilings, the budget law applied to the envelope's members;
   the declared length must consume the remainder EXACTLY). The
   artifact-last order is load-path economy: the parse extracts the
   artifact as a BORROWED slice of the envelope, never copying — only
   the small manifest is treated as text (doc-truth reconciliation
   2026-12-20, the D2-R lane: this record described the phase's
   original `split_off` extraction; the D2-STORAGE-REPAIR A2 repair
   removed that re-allocation completely and the borrowed parser is
   the current reader). **The manifest rides IN the envelope** so the
   project's art is self-describing (provenance + the identity row
   travel with the bytes; no neighboring-file trust — the desktop's
   "matched replacement + neighboring manifest" finding is
   structural only when the pair is a project's OWN recorded
   bytes).

2. **THE TWO IDENTITIES, NEVER CONFLATED.** The asset REFERENCE's
   hash is the persistence store's content hash over the WHOLE
   envelope (dedup, reimport detection, the file's name — the
   store's own identity); the EMBEDDED cook digest is the
   artifact's content-domain hash (the manifest's `artifact-sha256`
   row, read through the hardened closed parser — the runtime's
   identity check inside `load_cooked_artifact_bytes`). The battery
   pins their distinction; the envelope never asserts one is the
   other.

3. **THE TEXTURE KIND.** `AssetKind::CookedTexture` (wire
   discriminant 2, fail-closed like every kind — a reader that does
   not know it refuses typed; this build refuses every value past
   2). NOT a mesh kind: the bytes feed the renderer's
   validated-texture boundary, never a mesh pipeline. The
   discriminant's backup-manifest mirror (backup.rs) completed in
   the FA-11 compile-forced precedent's own disclosed style — the
   envelope rides the asset-inclusive backup as opaque
   content-addressed bytes; no backup behavior moves. The kind is
   RENDERER-FREE and stays ungated; the envelope's interpretation
   is `presentation`-gated (the crate's graphics edges ride that
   feature — the E10 headless composition has no renderer and no
   textures to cook; a headless build still reads a recorded
   reference's raw bytes through the ungated store).

4. **THE ROUND TRIP, DRAWN END TO END** (disposable projects; the
   lib battery + `tests/cook_storage.rs`, the ladder in one
   place): import (a source swatch file OUTSIDE the project) →
   cook (the honest identity) → acknowledge
   (`register_cooked_texture` → `attach_asset` → save) → the
   source moved OUT OF REACH → **restart in a FRESH PROCESS** (this
   same test binary driven by `--exact` + an environment variable,
   the cli_corpus joint-acceptance pattern) opens the project and
   loads the texture from the STORE alone, byte-compared against an
   oracle file → **draw via B** (the `#[ignore]` device leg, the
   E4 ladder's pattern in this lane's own file: the envelope-loaded
   texture attaches through `attach_program_experimental` +
   `PerMaterialSamplers` on the pod's offscreen lavapipe,
   validation 0) → **evict + reload + compare** (the second attach
   is the replacement that retires the drawn generation; a second
   store load uploads the fresh generation; the captures are
   BYTE-IDENTICAL) → **back up** (`backup_campaign`, the FA-11
   asset-inclusive set) → **restore into a clean location** (the
   journal-root binding is WRITE-ONCE with an absolute logical
   root — the restore rebuilds the whole project at its own path
   after the live project moves out of reach; a SECOND fresh
   process reloads the restored envelope byte-identically).

5. **THE FAILURE MATRIX** (every refusal typed, displacing
   nothing): the raw PRCOOK02 artifact refuses store admission
   (the motivating finding, PINNED as a permanent control); the
   SWAPPED PAIR (a foreign artifact under a manifest that names
   another digest) refuses `IdentityMismatch` — the case-c contract
   holding INSIDE the envelope; the CORRUPT and MISSING store
   files refuse the store's own typed vocabulary with the project
   usable and the last good retained; the KIND and DOMAIN
   mismatches refuse at the envelope (never reinterpreted); the
   truncated/trailing/over-ceiling envelope shapes refuse at the
   parse BEFORE any byte is trusted; the INTERRUPTED PUBLICATION
   (the store's own fault seams: temp-create, flush, rename — and
   the partial-payload class in the store's battery) leaves the
   identity name untouched and the RETRY publishes clean; the
   TAMPERED file mid-draw refuses typed while the drawn scene keeps
   drawing the last good BYTE-EXACTLY (the device leg's last-good
   witness), and the healed file reloads.

6. **THE MEASUREMENTS (printed, retained in the lane's evidence
   logs — never asserted pins): the envelope round trip's host
   census** — a 65×65 world-material chain: envelope = manifest +
   artifact + 24 B of prefixes and tag; two identities (the
   whole-envelope hash vs the cook digest head) printed; peak
   resident before/after the register+read cycle (VmHWM);
   **the device leg's attach census** (pod lavapipe, 256×256,
   validation on): texture bytes 36,352 (floor 8,192 + the scene's
   chain payload), samplers 3, staging pool 65,536 B, validation 0;
   the byte-identity holds across the reload and the last-good
   retention. The backup leg's chain census (4 records / 4 content
   objects at the tiny fixture scale). All correctness-class, no
   performance claim.

7. **THE MIGRATION CHOICES RETURNED** (options for the owner's
   ratification, none taken): (a) the envelope's membership — the
   manifest INSIDE (self-describing art, chosen here) vs a
   neighboring sidecar (smaller stored object, the pair-trust
   question the desktop's case c already answered against); (b) the
   kind's wire discriminant 2 is now a COMPATIBILITY SURFACE (an
   old build refuses a texture-bearing save typed — correct
   fail-closed, but a rollout that mixes builds needs the owner's
   sequencing call); (c) the v1 re-cook policy extends naturally:
   no envelope ever shipped, so there is nothing to migrate — a
   future envelope change bumps the domain tag's version and
   refuses the old form typed; (d) the PRCOOK02 layout itself
   remains UNRATIFIED (the phase-1 boundary; the envelope wraps it
   without changing it).

**The counts (measured with the workflow's verbatim commands +
awk; the pins are the orchestrator's).** Slice lib (default
composition): **714/0/3** — main's 709 + the 5 envelope battery
tests (presentation-gated; the DEFAULT composition runs them on
every platform — platform-uniform, no platform cfg). Renderer
package **465/0/0/9 UNMOVED** (phase 2 adds no renderer tests);
core 537/0/2 unmoved. g1 (the workflow's verbatim two-command leg
+ its own awk, `--locked --offline`): **1133 passed / 63 ignored /
65 result lines, zero failures, both legs exit 0** — main's 1128 +
the 5 platform-uniform lib tests; Windows composes 1122 → 1127;
the heavy aggregate 1491 → 1496. **The new `cook_storage` binary
is UNLISTED in every heavy group by design (the E5
`render_street_module` precedent): the count selftest shows the
standing 2-failure unlisted-binary class (exit 1, the disclosed
red-until-pin); listing it in g1 would add its 3 pure tests + 1
ignored device test (1133 → 1136 / 63 → 64 / 65 → 66) — the
orchestrator's listing + pin.**

**The gates (all at the branch head `32bf52b6` + this records
commit).** fmt 0; clippy ×3 0/0/0 (the three workflow verbatim
legs — BOTH compositions clean after the presentation gating); the
lib matrix green; the integration ladder green (3 passed + the
ignored device leg, green on the pod lavapipe with the full B
draw/evict/reload/compare/last-good sequence); both doc legs 0;
docs gate 0; dep census 0 (4/4/0/12/18); register drift 0; the
count selftest 1 (the two disclosed unlisted-binary failures
above).

**The owner-gated decisions this returns**: the envelope
specification's ratification (the membership choice (a) and the
version domain); the live wire change (the editor's import flow
wiring `register_cooked_texture` behind a real gesture); the
public compatibility promise (the kind's discriminant 2 as a
surface); the valuable-project rollout; the PRCOOK02 layout's own
ratification (unchanged from phase 1); any live persistence or
journal migration riding the envelope.

## Engineering charter

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DIRECTIVE.md)

### 0. Read this first: mandate and scope

You are the engineering orchestrator, not a solitary coding assistant. The chain of responsibility is owner -> independent technical lead -> you -> specialist implementation, research, measurement and independent review agents. You are responsible for the correctness of the integrated work, including work delegated to others. Do not delegate accountability. The owner has explicitly authorized substantial refactoring, optimization, simplification and documentation work, including replacing individual implementations when warranted. Routine engineering decisions, local experiments and reversible implementation choices do not need repeated owner approval. Continue across packages autonomously while preserving the acceptance boundary described below.

The ambition is an original, broadly useful, open-source game engine that earns adoption because its engineering is extraordinary. High visual quality comparable to or surpassing Cyberpunk 2077, and computational efficiency inspired by RollerCoaster Tycoon, are long-term directional goals, not already-established performance facts or a literal comparison between unlike workloads. Do not solve performance problems by shrinking our ambitions. The intended first game includes galaxy-scale worlds, densely authored cities, procedural frontier, persistent systemic simulation, sophisticated combat and solo or 1–4 player host-authoritative co-op. The engine must be reusable for games unrelated to that first game. Do not design the engine around the current corner demo. Do not implement a whole game or every speculative production feature during this refactoring program. Design boundaries that can accommodate those capabilities and demonstrate them with representative workloads where needed.

The eight non-negotiable criteria: code cleanliness; modularity; scalability; maintainability; optimality/efficiency/performance; lightweight design; speed; documentation. **All eight must individually reach at least 9/10, substantiated by evidence. A good average is not enough.** A 9/10 is an engineering judgment with explicit review criteria, not an automatically computed metric or a number you can award yourself. No lowered bars, changed definitions, cherry-picked workloads, reduced visual fidelity, weaker durability, removed functionality, concealed defects, easier tests or artificial score inflation. If a criterion cannot be established, state that clearly and continue to improve it. Do not claim a globally best engine based on internal benchmarks. The program must make meaningful progress and may end a work session with open work; do not confuse a session boundary with completion of the program.

Maintain the original MIT OR Apache-2.0 licensing and attribution. Preserve source portability, current supported platform behavior, deterministic authoritative simulation, canonical save and recovery semantics, fail-closed authority, and approved player/co-op behavior. Preserve the approved deterministic jump behavior (configurable buffering later); foreground priority with explicit complete-primitive capacity handling; bounded approximate live diagnostic percentiles, rigorous benchmark statistics. Preserve planned host handoff requirements, not a requirement for seamless crash migration or paid dedicated servers. Do not ratify previously unratified gameplay, network transport, or irreversible public format decisions on behalf of the owner. The independence of rendering and authoritative world state must survive any performance changes.

### 4. Engineering standards: optimization is not operator counting

Optimize **work, latency, memory traffic, and resource lifetimes**, not the number of Rust operators or lines. Never replace a readable expression merely to reduce arithmetic operations without demonstrating an actual relevant benefit. LLVM may already optimize both forms identically. A branchless implementation can be slower, and a manual SIMD routine can be worse on some architectures. A heap allocation removed by a massive inline buffer can increase working-set size and cache misses. A shorter function can hide an expensive allocation or broad traversal. An abstraction can be zero-cost or can introduce indirection and code bloat: determine which.

Order of investigation: avoid work entirely; use an appropriate complexity class and workload boundary; choose data-oriented storage and improve locality; eliminate repeated invariant calculations and copies; reuse allocations; reduce synchronization and blocking I/O; batch and amortize; parallelize independent expensive work deterministically where appropriate; profile and consider vectorization, layout, branch behavior or instruction-level tuning only after identifying a real hotspot. Use representative release code, not debug speed. Benchmark changes individually or against controlled groups. Inspect generated assembly, compiler IR or hardware counters where useful, not as mandatory ceremony. Prefer stable Rust and safe APIs; new unsafe only with documented local invariants, proof of necessity, scoped independent review, and applicable safety tooling. Do not add a dependency to avoid writing ten clear lines, nor reimplement mature complex primitives for vanity. Evaluate dependency cost, security maintenance, licensing, cross-platform behavior, runtime and build footprint, and alternatives. Favor simple, well-understood algorithms until scale justifies complexity.

Never relax authoritative determinism by enabling unsafe floating-point transformations or approximate semantics unnoticed. Distinguish logical state, derived/cache state and cosmetic presentation. Visual approximation, LOD, temporal reuse, and GPU nondeterminism may be acceptable **where semantically cosmetic** and quality evidence meets the declared visual contract. Never silently discard authoritative obligations, committed consequences, saves, identities, memories, impacts or required work. Budget exhaustion must be observable, make progress and have documented handling. Preserve full visual quality and workload at the reference comparison; add optional quality/performance tiers only as deliberate features, not as a way to hide regressions. Do not remove significant functionality to reduce LOC, binary size, test counts or benchmark time.

Use checked boundary contracts and explicit finite numerical domains. Validate expensive immutable data once at admission where safe; do not revalidate the whole invariant state on every hot-path operation merely because it is easy. Retain checks needed for untrusted input. Favor typed error/status distinctions over strings where they form reusable API contracts. Define overflow/underflow, identity lifetime, ordering, atomicity, cancellation, capacity and saturation behavior. Fail closed on authority and corruption; fail visibly on resource refusal. Make error paths maintainable, not just success paths short.

### 5. Independent source audit — confirmed seed findings

All paths below are relative to `crates/engine-<name>/src/` unless otherwise specified. Use exact current source, not stale line numbers; lines refer to the audited baseline (or unchanged previous baseline source). These are engineering leads, not predetermined required implementations. Each must be independently verified, addressed or given evidence-backed disposition. The 25 previous findings are still present in the baseline, except that some neighboring bugs were corrected. Additional findings are included in §6. Preserve existing good mechanisms: dependency-free core, stable ordering, reusable scratch, compact fixed-order numerical kernels, heap-based ordinary scheduling, separate authoritative persistence, content-addressed objects, explicit verified incremental chain traversal, mapped per-frame GPU storage, instancing/indirect submission, prebuilt audio PCM, bounded voices, statically specialized shaders, explicit synchronization and resource ownership.

| ID | Source / evidence | Required engineering outcome |
|---|---|---|
| A01 | `persist/local.rs`, `sqlite.rs`, `reclaim.rs`, `pipeline.rs`; `renderer/vulkan.rs`; `core/spine.rs`. Multiple distinct responsibilities in large implementations. | Cohesive modules with clear ownership/invariants; count production code separately. Split by change reason, not arbitrary line targets. Avoid merely moving a god function. |
| A02 | `core/particle.rs`, `npc_locomotion.rs`, `npc_behavior.rs`; `renderer/scene_record.rs`, `frame_prepare.rs`. Extensive historical commentary, repeated audit references. | Concise present-tense contracts, mathematical reasoning, safety/cost explanations; history in decision archive. Preserve valuable rationale. |
| A03 | `renderer/renderer.rs`: `render_corner`, `render_corner_populated`, `render_corner_shadowed`, `render_corner_populated_shadowed`; `config.rs`: `DemoScenePreference`. | General, typed frame/scene submission and capabilities; demo scene authoring stays in slice. No new entry point for every feature combination. |
| A04 | `renderer/vulkan.rs::render_frame` (~18 parameters; central preparation, upload, recording, presentation). | Clear frame input/state ownership, explicit phases, composable low-overhead passes. No unnecessary dynamic dispatch or allocation. |
| A05 | `core/lib.rs`: `REGION_COUNT=8`, `NPC_COUNT=1000`, `REGION_GRID=16`; `npc_world_save.rs`; renderer scene capacities. | Move demo workload policy out of engine-wide constants; scalable identity, partition, configuration and format boundaries. Retain valid old saves or explicit migration. |
| A06 | `renderer/animation.rs`, `slice/corner_routes.rs`. | Separate reusable animation representation/evaluation from GPU submission and demo assets. Minimize extra boundaries/copies; choose crate/module placement based on actual dependencies. |
| A07 | `core/npc_perception.rs::PerceivedIndices::next` iterates supplied population; `npc_execution.rs::enumerate_witnesses`. | Local candidate discovery with deterministic order, stable identity and conservative broad phase. Support small linear fallback when faster. Query cost proportional to touched cells/candidates, not unrelated population. |
| A08 | `core/spine.rs::suspend_from_queue`, `reclassify_queue`, `resume_matching` (~1128–1230), `collect_matching`. Heap pop/reinsert, temporary vectors, full scans for predicate selection. | Localized ownership/region operations or appropriate indexed/partitioned representation; evaluate linear bulk partition+heapify as an intermediate; preserve `(due, sequence)` total order, held/blocked/unfinished semantics and save/restore. Avoid lazy tombstone growth. |
| A09 | `core/npc_memory.rs::witness_records` (~675), `witness_counts`, `pending_keys`, `activate`, `witness_classifications`. Full event-first ordered ledger scans, sorting, temporary vectors. | Witness-oriented index/range merge preserving canonical event-first wire order. Reconstruct necessary per-witness history, batch regional activation, avoid duplicated full records, bound resident caches while preserving durable history. |
| A10 | `core/player.rs::CollisionWorld::sweep_axis`, `segment_hit`; `collision.rs`. Linear traversal of colliders per query. | Shared spatial broad phase suitable for static/dynamic and swept objects; exact existing narrow phase, tie-breaking and collision semantics. Avoid scanning unrelated world cells. |
| A11 | `renderer/proxy_instances.rs::MAX_INSTANCES=4096`, `animation.rs::MAX_POSE_BLOCKS=4096`; `scene.rs::region_scene_capacity_vertices`. | Explicit resource budgets and scalable chunks/arena/residency rather than demo-global caps; preserve foreground priority, complete geometry, typed refusal and observable capacity. No silent truncation; don't increase constants as sole solution. |
| A12 | `renderer/shaders/instanced_proxy_shadowed.wgsl`, `instanced_proxy_skinned_shadowed.wgsl`, other lit/shadow variants; draw module duplication. | Shared source of truth for duplicated lighting/shadow/layout semantics, build-time specialization if appropriate; no new runtime branch penalty. Audit shader variants and generated code. |
| A13 | `persist/local.rs`, `sqlite.rs`, `reclaim.rs`, `pipeline.rs`, `medium.rs`, ancestry/recovery modules. | Separate pure validation/encoding/planning from backend I/O, orchestration and destructive execution. Preserve provider guarantees and independent verification. Reduce unnecessary duplication and representation churn. |
| A14 | `renderer/vulkan.rs`, resource-specific draw modules, creation/replacement/destruction. | Explicit ownership, partial-failure cleanup and deferred retirement by completion; device-lost/resize lifecycle, scoped synchronization. Audit unsafe invariants and all resource lifetimes. |
| A15 | `slice` mixes authored demo policy with reusable mechanisms, especially corner/region, worker and orchestration. | Extract mature general mechanisms; keep demo-only code in application/example packages; provide a non-corner minimal consumer and a second independent scene. Avoid speculative abstraction. |
| A16 | `persist/pipeline.rs::confirm` (~1383–1422): per ordered attempted key, `batch.entries.iter().find(...)`; canonical batch entries sorted and unique (decode around 209). Up to 65,536 entries. | Replace repeated linear search with single ordered merge/zip or justified equivalent. Verify lengths, exact keys, payload, transaction, effect, canonical inclusion and revision. Linear key matching rather than O(N²); no weakened verification. Remaining map lookups may be logarithmic. |
| A17 | `renderer/animation.rs::skin_matrices` (~420) recomputes rest transforms; `slice/corner_routes.rs::evaluate_population_poses_locomotion` (~617) regenerates rest pose per stationary NPC. | Cache immutable skeleton/inverse bind/rest data, share stationary pose where compatible, avoid unchanged pose work. Preserve matrix convention and exact visual/behavior contracts. Assess animation LOD and generic skeleton support. |
| A18 | `renderer/proxy_instances.rs::repack_populations` (~262), `animation.rs::repack_poses` (~645), `renderer.rs` frame calls. Full validation/repack/upload, 96 B instance + 704 B prototype pose. | Validate immutable/changed inputs at safe boundary, persist resource residency/dirty generations, compact or share poses, upload necessary ranges only. Compare actual bytes, CPU cache/memory and GPU costs, including all-dirty case. Keep slot ownership. |
| A19 | `renderer/shaders/ground_reflect.wgsl` (~126–200), per wet fragment loops all active rings. | Spatially local/tile or bounded local disturbance representation appropriate to scale. Preserve camera-correct signed displacement, reflection composition, ripple visibility and natural impact semantics. Use simple small-field path if demonstrably optimal; no quality reduction. |
| A20 | `renderer/vulkan.rs`: per static upload staging allocate/copy/submit/fence wait (~3039, 3095); device-wide idle during swapchain recreation (~4900). | Prepare reusable batched asynchronous uploads, staging budget, completion and resource retirement; no blocking per asset in live streaming. Distinguish startup/resize where rare synchronous operation may be justified. No speculative transfer queue requirement; select from measured workload/device. |
| A21 | `core/diag.rs::Diagnostics` (~55–135) unbounded `Vec<Record>` and synchronous stderr echo. | Bounded configurable diagnostic retention, explicit lost/overflow counters, structured sinks, lazy formatting, no hot-path synchronous I/O by default; full history external where needed. |
| A22 | `core/spine.rs` execution ledger grows until explicit compaction; NPC memory ledgers and persistence confirmation/history caches grow. | Make retention and compaction a lifecycle policy with bounded active RAM and durable recoverable history. Distinguish required identity/dedup evidence from diagnostic history; no lost consequences. |
| A23 | `renderer/skinned_draw.rs` max pose storage per slot, fixed emitter/ring/voice arrays and scratch budgets. | Measure size, peak/steady resident working set and replication by owner; choose demand-sized arenas/pools and explicit hard budgets where justified. No blanket replacement of small fixed arrays with heap allocations. |
| A24 | `slice/corner_demo.rs::step_plain/step_composed`, free-look loop (~277, 1250+); `corner_weather.rs::update_and_build` hardcoded 1/60 step per frame. | Fixed simulation clock independent of render/present cadence; bounded catch-up, interpolation, pause/minimize, no duplicate input edges/audio triggers; preserve committed outcomes under differing frame schedules. Integrate existing timing mechanism rather than a second incompatible one. |
| A25 | `shell/audio.rs::drain_commands` (~900) holds try-locked command mutex while starting voices (attenuation/pan/slot search). | Move commands into preallocated local storage and release before expensive work; preserve trigger/listener pairing, ordering/refusal, bounded callback work. Consider SPSC only if warranted; no custom unsafe lock-free structure for prestige. |

### 6. Expanded audit — additional findings and investigation leads

These supplement, rather than replace, A01–A25. A confirmed source observation is distinct from a measured runtime bottleneck or an executed correctness reproducer. Verify hypotheses by minimal reproducer before marking as confirmed. All source links can be constructed against `https://github.com/Willpatpost/PostRust/blob/5b9316742b2f9fe4d0fca2a9743275f91a2ff6aa/` plus path.

**B01 — Scheduler budget is execution-count-only (confirmed structural gap).** `core/spine.rs::drain_due` (~1767) loops until `executed < cap`; moving a due event into `blocked` does not increment executed. One tick can therefore process arbitrarily many due blocked events relative to the execution cap. `execute_now` (~1908) releases all waiters synchronously, and `try_unblock` (~1953) checks the dependent's full dependency list each time. High fan-in/fan-out may multiply cost. Follow-up scheduling also needs explicit workload boundaries. Preserve the guarantee on actual executions and near/far fairness, while accounting for queue housekeeping, dependency transitions, fan-out and bounded continuation work. Do not drop dependencies or change observable order without deliberate compatibility/migration. Evaluate remaining-dependency counts and indexed waiters against adversarial graphs; ensure no starvation/deadlock. Work is not bounded just because handler count is bounded.

**B02 — Journal working set may be enormous (confirmed).** `persist/journal.rs::read_journal_bytes` (~150–189) permits a 4 GiB file, reserves its length, reads entire file into a Vec. Recovery paths must be traced to identify peak memory and duplicate decoded objects. A cap is not a reasonable working-set budget. Evaluate incremental framed streaming/verified index/checkpoint and bounded buffers, preserve torn-tail detection, checksums, publication authority, ordering and exact recovery semantics. Never accept corrupt bytes to improve throughput. Measure cold and warm recovery at growth scales, peak memory and I/O read amplification. Do not claim every journal scan currently reads the whole file without tracing callers.

**B03 — Composite snapshot copy amplification (confirmed source).** `persist/composite_reader.rs::read_composite_closure_with_memo` (~454–550) copies payload from decoded bytes and clones for memo, clones memoized payload on reuse; `composed_payloads` constructs another Vec. Memo saves verification/I/O but may multiply resident bytes. Investigate immutable shared verified backing, borrowed slices/ownership transfer, streaming consumption, bounded memo lifetime. Preserve verification scope and trust boundaries (do not reuse stale verification across a medium mutation). Also inspect `reclaim.rs::collect_unit_objects[_via]` (~3448): apparent duplicate record read, `objects.contains` linear duplicate detection, `StoredObject::new(bytes.clone())` for domain classification. Measure and remove avoidable clone, rehash, repeated read and quadratic membership checks without removing validation. Audit `pipeline.rs` PendingAttempt/key/coverage clones and other storage paths similarly; distinguish necessary owned durable data from scratch.

**B04 — New NPC memory transaction bridge expands duplication and historical work (confirmed structure, failure hypothesis).** `slice/npc_memory_lane.rs::MemoryCommitBook`, `commit_witness_captures`, `complete_unresolved_episode`, `flush_witness_classifications` (~1166), `confirm_chain_held_episodes` (~1231). New code tracks claimed keys, episode membership and last full classification snapshot, scans tracked episodes into a temporary vector, obtains classification snapshots through global filter (`core/npc_memory.rs` ~911), clones whole snapshots into journal plans. Some episode memberships are removed on confirmation; do not claim all are forever retained. Claimed keys and classifications require a deliberate retention/index policy. Repeated full snapshots can amplify write volume as a witness's history grows; consider versioned deltas/checkpoints with deterministic replay and safe migration. Investigate whether classification-only flush's direct `stage -> capture? -> mark_applied?` path bypasses the unresolved-episode bookkeeping used by normal record capture, leading to inconsistent retry identity after failure. This is a source-derived hypothesis, not a reproduced failure. Consolidate the transaction lifecycle into a single explicit state machine used by record and classification-only episodes; preserve one logical episode/identity across retries, exact membership and scoped canonical confirmation. If format change needed, version and prove compatibility. Do not turn this into an unrelated persistence rewrite.

**B05 — Finite particle arithmetic still needs a complete domain contract (partially addressed).** `core/particle.rs::EmitterConfig::validate` (~277–295) now checks velocity+jitter and lifetime displacement extents and checks `gravity*life*life` separately. Good progress on previous extreme finite values. But the combined Y excursion (initial position + velocity contribution + gravity contribution) is not bounded together; actual `tick_observing_kill_deaths` (~421–502) accepts any finite nonnegative dt and integrates before expiry, including dt larger than remaining lifetime, potentially causing nonfinite intermediate velocity/position or invalid kill impact. `dt*rate` may overflow then cap; discarded above-cap attempts aren't in pool overflow accounting. `overflow_total += dropped` uses u32 lifetime accumulation. Verify explicit examples (e.g., extreme finite dt, gravity and initial velocity combined, underflow/overflow, saturated cap, lifetime counter); establish accepted domain and no nonfinite observable output even on death callbacks; handle cap and lifetime counters observably. Prefer safe admission proof with meaningful dt/config limits and bounded substep policy over unnecessary per-particle branching. `set_volume` revalidates configuration on change: split immutable validation from changed-volume-dependent validation only if invariant holds. No weakening valid ordinary trajectories.

**B06 — Interaction and combat candidate scans (confirmed).** `core/interaction.rs::select_target` (~69–145) walks supplied targets, computes sqrt and normalized direction; `core/combat.rs::resolve_attack` (~305–412) calls wall segment query then scans every combatant hitbox. Use the same spatial foundation as A07/A10 where appropriate, range/candidate early rejection that preserves inclusive/cone/occlusion/tie semantics, and a small-set fast path. Interaction exact-zero-distance branch appears to omit the lower-ID equal-distance tie logic used elsewhere; verify desired contract before optimizing. Do not optimize away meaningful collision/occlusion.

**B07 — Rule table validation repeated on wake (confirmed).** `core/npc_execution.rs::evaluate_wake` (~150–202) validates rules every wake before the selector immediately returns the due commitment. `evaluate_witness` validates every invocation. A validated immutable policy handle may move invariant checks out of hot evaluation (retain safe boundary for externally supplied raw policy). Compare validation cost, allocation behavior, API usability, and mutation/version handling. Do not introduce a complicated type-state architecture solely to remove one tiny loop unless it also clarifies contracts.

**B08 — Input buffer ownership transfers capacity (confirmed).** `shell/input.rs::poll` (~190–221) `mem::take`s vectors for pressed/released keyboard/mouse edges; next accumulator begins with empty vectors. This can cause churn on frames with new input even though idle polls are cheap. Evaluate caller-owned snapshot scratch, reusable double-buffer or bounded small representation, preserving event order, repeated input edges, focus/minimize semantics, arbitrary devices and no silent drops. Measure rather than assuming every frame allocates.

**B09 — Surface extension selection spelling defect (confirmed).** `renderer/vulkan.rs::InstanceExtensionPlan::select` (~1134) newly enumerates `VK_KHR_metal_surface` instead of the actual `VK_EXT_metal_surface`. Source: Khronos reference https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_metal_surface.html . Fix or use ash/generated extension names rather than ad hoc string literals. Audit generic/platform surface dependencies, capability discovery, loader availability, and offscreen/headless/Metal paths. Not claiming that every macOS run currently fails; the wrong literal can misclassify SDL's platform extension and trigger inappropriate fallback if conditions hold.

**B10 — Activation crossover measurement still asymmetric (confirmed).** `slice/behavior_measurement.rs::replay_once` (~731), `synthesis_once` (~862) start total timing at different setup boundaries; synthesis begins before constructing schedules and spine, replay after construction and quiet advance. Current code now explicitly admits synthesis digests are predicted and never installed in armed world. It leaves 250 vs 250k future wake chains (not interchangeable work). `TimingSamples` is bounded histogram upper-bound estimation, not exact raw percentiles. Do not base policy on this comparison. Construct matched initial conditions, time identical meaningful boundaries, install/evaluate actual reconstructed state and compare queue key/due multiplicity, RNG/needs/activity/route and authoritative consequences, include cost of follow-on work. If approximate policy is legitimate, report quality/semantic differences and measure both, not an equivalence claim. Use raw samples for exact benchmark percentiles, robust trial design, report 64-sample p99 limitations. Keep approximate histogram for live telemetry only where appropriate.

**B11 — New ripple diagnostic overstates what it measures (confirmed documentation/measurement issue).** `slice/ripple_visibility.rs` module docs mention camera visibility, displacement RGB and gain variation. `run_arm` (~49) uses fixed eye, counts `active_count()>0`, varies only decimation and replays one arm's partial census. This is occupancy, not visible screen coverage, and no pixel displacement or gain arm is measured. Warm-start handling and claimed physical ground contacts need tracing: `report.deaths` can include lifetime deaths; separate true kill-plane contacts. Rename and document actual occupancy metric or implement the promised camera/frustum/occlusion/display evidence. Do not alter approved production ripple density solely to improve a metric. The owner already has a density knob; treat puddle/gain/density decisions as visual feature policy, not an optimization loophole.

**B12 — Identity persistence integration is not established (follow-up).** `core/npc_behavior.rs::NpcIdentity::{wire_bytes,from_wire}` is an 11-byte codec; `core/npc_world_save.rs::NpcWorldSection` retains fixed-population arrays. Prior indexed source search only found identity type in its module/docs; reverify all callers. Make canonical persistent identities reusable and prove round-trip through actual authoritative storage when redesigning world representation, not just codec self-round-trip. Preserve format and stable IDs, explicitly migrate where necessary. Diagnostic digests are not necessarily complete future-state equivalence and should be documented by scope.

**B13 — Persistence worker backpressure/HOL and scheduling (investigate).** `slice/worker.rs::submit_required`, `submit_probe` use blocking bounded send; `try_submit` nonblocking; synchronous reply receives appear in multiple adapters. Bounded queues are good but do not guarantee frame latency. Map caller paths and authority ordering, distinguish essential durable operations from opportunistic probes. Establish which calls can block the simulation/presentation thread, measure queue wait separately from service time, consider partitioned reads and priority/fairness or deferred completion where semantics permit. Never acknowledge a commit before it is durable or bypass the canonical medium. Avoid extra threads if overhead outweighs benefit.

**B14 — Shader and pipeline resource cost (design review).** `renderer/reflection_draw.rs` uses full-size R16G16B16A16_SFLOAT reflection targets and per-slot resources; `post_draw.rs` has separate HDR/bloom targets. Profile actual VRAM, memory bandwidth, overlap and pass times by feature and resolution. Evaluate graph/resource lifetime aliasing only when lifetimes prove no hazards; eliminate redundant passes/clears/state binds, not needed effects. Do not silently reduce reflection resolution, effects or quality. Quality-equivalent alternatives must be evaluated with same camera/lighting/content and image evidence. `scene_record.rs` repeats variant pass ordering; consolidate semantic ordering without erasing specialized GPU pipelines.

**B15 — Developer-facing API and build footprint (design review).** Workspace manifests show a dependency-free core and small direct dependency sets; SQLite bundled, SDL3 static, Naga build-time. Measure transitive runtime vs build/dev dependencies, feature closure, build cache, stripped and unstripped binary/library size, cold startup and memory with headless/minimal/full consumers. Audit duplicate math/hashing and wire routines for semantic necessity; do not replace SHA or deterministic math with incompatible shortcuts. Ensure minimal consumer does not pull unnecessary graphics/audio/storage or debug fixtures; application demos/benchmarks should not be required for library use. Evaluate build configuration only after checking current pinned toolchain/platform behavior. Public library adoption requires intuitive docs, minimal example, licensing notices, error handling, and a clear evolving API stability policy.

**B16 — Whole-engine uncovered areas are mandatory audit work, not assumed clean.** Inspect save/restore and wire allocation/count bounds, checkpoint/reclaim/ancestry verification complexity, serialization copies, long-run history, player/physics integration, weapons and gameplay policy, schedule arithmetic and rollover, weather/LOD geometry, overlay/glyph paths, procedural textures, skinning/shadow variants, debug capture, pacing and input, resource teardown, platform feature negotiation, worker/orchestration/recovery, `crossing`/`session_chunks` and other integration modules. Audit actual dependency edges and unsafe scope, errors and panics on external inputs, numerical boundaries, cache locality and compile-time feature hygiene. Identify new concrete issues with exact source locations. Do not manufacture defects from aesthetic preferences, and do not assume the seed findings exhaust the codebase.

### 7. Work packages and dependency plan

The package breakdown is an initial scheduling recommendation. Refine it after inventory without removing any required quality outcomes. Parallelize independent work, coordinate shared interfaces, and integrate in dependency order. Each package should produce a useful independently reviewable result. A single enormous refactor across all crates is prohibited as a delivery strategy, not as an ambition. Keep main unchanged until the owner accepts final integration; package branches may merge into the integration branch under your review authority. If packages are large, subdivide with acceptance checkpoints.

#### P0 — Baseline, source census, architecture and measurement scaffolding

Tag and branch; build coverage map, baseline measurements and source-derived complexity ledger. Separate the workloads into headless simulation, storage, rendering, audio/shell, and maximal composition. Record what is known/unknown. Establish exact compatibility artifacts (authoritative state, event order, saved bytes/semantic migrations, resource behavior). Establish release baseline with reproducible commands; don't delay simple verified fixes while waiting for unavailable rig. Capture the old baseline before changes where possible; use baseline worktree, not a mutated approximation. Assign independent auditors across all five crates and shaders/build/manifests. Produce short target architecture, staged migration DAG and initial rubric acceptance contracts before broad changes.

#### P1 — Direct improvements and correctness of cost contracts

A16 ordered confirmation; A17 cached bind/rest transforms; A21 bounded diagnostics; A25 narrower audio command lock; B07 validated immutable rule policy; B08 input scratch ownership; B09 extension names; B05 numerical bounds/census; B04 transaction retry consolidation where confirmed; obvious duplicate reads/copies from B03. These can run in isolated lanes if ownership does not overlap. Do not arbitrarily change public behavior. Use concrete baseline/candidate measurements, complexity argument and independent code review. Prefer small, surgical commits. Fix B10/B11 evidence quality alongside measurement owner so no architectural decision relies on a bad harness.

#### P2 — Simulation and spatial scalability

A05, A07–A10, A22, A24, B01, B06, B12. Design common spatial query semantics (2D/3D, static/dynamic, hierarchy, conservative bounds, stable IDs and result ordering, large-world coordinate/local origin boundaries). Compare uniform grids/hash, hierarchical grid, BVH, sorted cell arrays or hybrids under representative density/motion. Do not implement a universal index before identifying real differing query needs. Retain simple small-workload fast path where faster. Share candidate discovery when it makes sense, not every query's narrow phase. Prove correctness of boundary, tie, update/removal, large coordinates and multi-region transitions; measure index maintenance plus queries. Scheduler alternatives should preserve existing authoritative event IDs and order. Investigate class/region ownership indexes, bounded housekeeping/dependency counters, partitioned queues/timing wheel only when actual workload warrants; compare queue structure and memory overhead, don't replace the event spine wholesale on fashion. Avoid O(global history) activation; index and checkpoint durable memory, cap active cache while retaining canonical history. Integrate independent simulation clock and presentation interpolation with bounded catch-up/backlog, input/audio edge semantics, paused/minimized behavior. Generalize world configuration and canonical identity; distinguish compatibility adapter from final reusable engine mechanism. Multi-scale synthetic worlds must not require allocating a full dense grid for the galaxy.

#### P3 — Persistence and recovery architecture

A13, A22, B02–B04, B12–B13. Start with invariant and ownership map: canonical medium, commit verification, journal, checkpoints, ancestry, reclaim, authority, recovery, orchestration and worker. Factor common pure operations while leaving actual backend durability differences explicit. Ordered verification, streaming bounded recovery, verified immutable payload ownership, read-amplification reduction, scoped memo lifetimes, incremental indexes/retention. Evaluate historical growth of dedup keys and confirmation evidence. Preserve hash domains, canonical order, existing formats or verified explicit migrations, journal fsync/transaction guarantees, fail-closed behavior, exactly-once and canonical confirmation. Verify large journals, repeated reopen, storage failures, interrupted operations and old saves. Measure end-to-end latency, I/O, peak memory and long-run growth. Never trade correctness/durability for throughput. No change to hosting/authority policy. Do not turn every provider into a generic trait hierarchy; make the simplest shared implementation that preserves provider distinctions.

#### P4 — Renderer architecture and separation

A01, A03–A06, A11–A12, A14–A15, B14–B15. Define a small scene-independent renderer submission contract with explicit frame inputs, camera(s), visible instances/resources, material/light/effect/pass requirements and output. Separate world-facing scene extraction from backend data, feature selection from authored corner geometry, frame lifetime from resource lifetime, and capture/diagnostics from normal production submission. Preserve current specialized shaders and direct Vulkan control. Factor shared shader semantics at build time if useful; maintain host/shader layout invariants with a clear source of truth. Build a thin pass coordinator (or justified graph) with explicit resource uses and lifetime, without needless allocations or runtime dispatch. Split Vulkan responsibilities (context/device capabilities; resource allocation/retirement; swapchain/presentation; frame synchronization/commands; uploads; pass resources; capture). Avoid merely moving central complexity into a generic context object. Establish resource handles/ownership and failure cleanup. Migrate demo through compatibility adapters only temporarily, then remove duplicated old paths when safe. Demonstrate a second non-corner scene using same public renderer API without editing renderer internals. Maintain all current effects, visual appearance and data flow. Do not reduce fidelity or content to speed up. Generalization must pay its way on small scenes too.

#### P5 — GPU, animation, memory, and environmental scalability

A11, A17–A20, A23, B14. Build on P4 interfaces: resource residency and explicit budgets, complete-primitive capacity policy, persistent instance/mesh/material/pose storage, dirty-range/batched uploads, reusable staging/retirement, visibility and LOD-driven work, CPU/GPU overlap. Select device memory strategy based on hardware (integrated vs discrete), data access and synchronization; do not assume host-visible is always slower or device-local always wins. Evaluate per-object allocation vs suballocation with Vulkan limits and fragmentation. Use indirect GPU authorship/visibility, GPU skin/particle or CPU alternatives only when evidence warrants; separate cosmetic from authoritative effects and respect determinism. Preserve conservative bounds, no false-negative culling, frame-slot ownership, multiple passes, visibility stability and graceful capacity saturation. Consider compact transform/pose layouts, shared animation palettes and unchanged updates; show costs including small/all-dirty workloads, CPU cycles and GPU bandwidth. Localize ripple/particle processing by emitter/visible region/tile while maintaining correct natural impacts and projected distortion. Measure combined scene rather than isolated improvements only. This is groundwork for high fidelity and world streaming, not a mandate to build every future graphics feature.

#### P6 — Workspace, code cleanliness, API usability and documentation

A01–A06, A12–A15, B15–B16. This runs incrementally alongside all packages, with final integration pass. Define public API boundaries, internal implementation visibility, coherent modules and minimal examples. Organize reusable mechanisms vs application policy; remove dead/superseded code after proof and provenance preservation. No artificial LOC quotas or file splitting. Consolidate duplicated policies/algorithms where contracts agree, leave purposeful specialization. Review dependency layering, feature matrix and headless library footprint. Prefer naming that communicates present meaning; reduce excessive `allow` directives by solving root problems, preserve justified local exemptions. Audit public input validation, error semantics, panics/unsafe and portability. Document current contracts and complexity, diagrams/data flow, practical quickstart and build/development guidance, platform support and limitations, examples showing independent use. Have a fresh-context agent attempt a minimal consumer using docs alone; fix ambiguities. Keep comments concise, especially in new code; remove duplicated historical prose while archiving rationale. Review docs against current code and distinguish planned vs shipped mechanisms. Don't remove historical records just to improve current docs size.

#### P7 — Integrated acceptance and independent audit

Re-audit full source tree at exact integration SHA, including changed and untouched production files; compare coverage ledger. Run representative end-to-end workloads, independent review of results and adversarial cases. Resolve open high-impact findings, record justified tradeoffs and remaining limitations. Check all eight rubrics separately (below). No package marked closed until independent evidence supports it. Have at least two independent reviewers assess entire integrated architecture, with focused reviewers for persistence authority, scheduler determinism and Vulkan/unsafe lifetime. Provide actionable final report, tag baseline verification, candidate SHA, dependency and module map, before/after evidence, performance tradeoffs, compatibility/migration, owner rig requirements and decision points. Prepare final integration PR; do not merge main. If quality remains below 9, keep work open rather than lower criteria. A final report must not mislabel unverified as accepted.

### 8. Measurement and acceptance — evidence, not quotas

The independent lead's previous source audit deliberately excluded test status. This engineering program must nevertheless use correctness and equivalence verification as guardrails: changes cannot be called excellent if they break behavior. Tests are evidence, not the purpose of the project. A green CI result or increased count does not prove cleanliness, scalability, speed or quality. Do not spend most of the program writing elaborate tests with no implementation improvement. Add targeted behavior/complexity/quality evidence proportional to the risk; preserve existing test gates and contracts. If existing test representation changes legitimately, document exact mapping, evidence and approval requirements; never weaken a threshold to make a candidate pass. Do not edit workflows or branch protection unilaterally; propose necessary narrowly scoped changes for approval when required. Do not bypass repository protections. Follow existing fmt/clippy/build/platform checks; any old or new warnings should be investigated rather than globally suppressed. Benchmark in release mode; do not substitute mock or debug timings for real production paths.

#### 8.1 Establish workload contracts before optimization

Select fixed representative workloads and record exact settings, seed, scene/content, logical ticks, active entities, geometry/shaders/effect quality, resolution, device, driver, OS/toolchain, compiler options, feature set, power mode, present/vsync policy and background load. Track actual work performed and result digests, not just requested work. Benchmark baseline and candidate in matched conditions, separate setup/steady-state/recovery, warm-up appropriate to workload, measure cold starts explicitly. Keep raw timings, trials, sample count and independent checks. Use exact sample percentile estimates for benchmark reports; document nearest-rank/interpolation, resolution, warm-up, variance and uncertainty. Use sufficient repeated trials and samples to support tail statistics; p99 from 64 samples is effectively a near-maximum, not a reliable universal tail characterization. Interleave A/B order where feasible, avoid profiler or parallel-agent contamination, report confidence/variation and observed noise floor. Do not report tiny differences below noise as gains. Do not add stage medians to obtain end-to-end medians; measure paired full path and each component separately. Measure CPU/GPU overlap instead of summing independent times. Observe peak and sustained memory, allocations AND reallocations, bytes, native/GPU allocations and resource lifetimes; instrumentation itself can alter measurements, report overhead and scope. Preserve the distinction between simulation work, cosmetic work, and external I/O.

#### 8.2 Required workload matrix (initial; refine with evidence)

- Headless small and typical simulation: idle, ordinary active 1k/5k/20k, higher scale e.g. 100k/1M **where practical for the relevant representation** (not necessarily fully simulated or rendered). State clearly which entities are logical, resident, active, event-driven, dormant or visual; do not report nominal population if only a fixed subset is truly exercised. Mix near/far, frequent and rare events, dependency fan-out/fan-in, backlog/overload, transitions with only local changes amid growing unrelated population, sustained multi-hour logical history/compaction. Measure total work, throughput, latency, backlog slope, per-tick work and max stalls. A bounded backlog over a short run is not proof of sustainable load.
- Spatial: static/dynamic density, uniform and clustered distribution, sparse/large coordinate space, moving actors and queries, boundary cases, high candidate fraction, local vs global populations. Measure index build/update/removal, query candidates, exact returned set/order, memory, end-to-end cost, small-set fallback. Show scaling slopes, not only a single speedup.
- Persistence: small/large batches including enough to exercise quadratic removal, varied journal/history lengths and transaction mix, append/verify/confirm/read/recover, cache hot/cold, retention/reclamation and composite snapshot; injected I/O failures and retries to ensure durable semantics. Measure fsync/SQLite transaction and CPU/hash separately, queue wait and service latency, bytes read/written, duplicate copies, RSS/peak. Preserve provider-specific guarantees. Use disposable fixture saves, never owner data.
- Rendering: empty/minimal, current complete corner, a second non-corner authored scene, scaled instanced and animated populations, all-dirty vs mostly unchanged transforms, various visibility percentages, large resource loads/streaming, stress capacity and resize, post/shadows/wet/rain independently and combined, natural weather vs bounded stress. Match rendering quality and content exactly before claiming optimization; quantify image differences with explicit tolerances/semantics where non-bit-exact output is intended, owner visual judgment when needed. Measure renderer CPU, upload bytes/counts, draw/dispatch counts, GPU timestamps/pass time, frame interval/tail, VRAM/native allocations, churn and resource retirement. No lavapipe numbers as physical GPU performance. Headless correctness can establish logic but not hardware speed.
- Shell/audio: active/inactive and saturation voices, event bursts, callback scheduling, lock hold/try-lock deferral, real device behavior when available, audio quality/trigger ordering, input bursts and fixed tick across differing frame rates, minimization and focus, frame pacing CPU consumption. Preallocated steady-state work should not unexpectedly allocate; report allocation scope.
- Integrated maximal scene: all existing meaningful features and storage/simulation active as appropriate; steady-state, peak/backpressure, cold load, scene transitions and long-duration working set. Track total frame time p50/p95/p99/max, simulation work, actual visual output and frame pacing, sustained memory/VRAM and growth, allocations/reallocations, CPU/GPU utilization and synchronization, audio stats, persistence latency, backlog and refusal counters. Measure composition overhead, not sum of microbenchmarks.
- Consumer/build footprint: minimal headless core, minimal renderer/shell, full engine/application. Measure dependency closure, feature effects, clean/incremental build, binary/library size (consistent strip/debug settings), startup time, RSS/VRAM, generated artifacts and source complexity. Use actual `cargo metadata/tree` and build output, not hypothetical dependency counts.

The owner rig is Ryzen 7 9800X3D, NVIDIA RTX 5070 Ti, 32 GB DDR5-6400. Use it for representative physical GPU and system evidence when available; provide a concise reproducible owner-run script and exact requested outputs if you cannot access it. Do not invent measurements, claim a software rasterizer is the rig, or require the owner to do work agents can do themselves. Test portability and additional representative hardware tiers where accessible; disclose unavailable hardware. No fixed FPS target across incomparable scenes; define reference workloads and frame budgets before measurement and justify against actual intended use. For example, 60 Hz offers ~16.67 ms per frame and 144 Hz ~6.94 ms, but the engine's CPU/GPU budgets need headroom and actual scene context. Do not optimize merely to those examples. For source quality acceptance, demonstrate scalable mechanisms and bounded costs for existing capabilities; future unimplemented feature throughput cannot be certified.

#### 8.3 Non-regression and tradeoffs

Do not accept a material regression in latency, peak memory, allocations, visual fidelity, authority, durability, portability or usability merely to improve another axis. Some legitimate design improvements trade one resource for another (e.g. secondary index memory for query work, caching data for repeated CPU calculations). Quantify both sides and compare alternatives; show proportional working set and break-even workload. For material tradeoffs or quality/behavior changes not already authorized, request owner decision with evidence. Set tolerances before viewing candidate results based on workload and measured baseline noise; no universal arbitrary percent threshold. Regressions below noise are inconclusive rather than wins or losses. Keep baseline and candidate raw evidence. Prefer well-bounded engineering over premature complex optimization; justified retained simple path is acceptable only when its boundary and measurements meet rubric. Avoid perpetual experimentation for negligible gains; stop a package when its requirements are actually met, not when token quota runs out. Continue other ready work if a hardware-dependent gate is blocked.

### 9. Eight independent 9/10 acceptance gates

Use the following rubric as a minimum. Each reviewer must substantiate a score with specific source locations and evidence. The owner/independent technical lead determines acceptance; the orchestrator provides a recommendation and does not self-certify. Record baseline score, candidate assessment, evidence, residual risk and review owner for each axis. Scores are qualitative, not arithmetic averages, and no high score overrides a critical defect. These gates describe quality of implemented mechanisms and their extension boundaries, not a claim that the unfinished engine already offers every commercial feature. A missing essential scalability mechanism for an implemented workload is still a deficiency. Where runtime evidence is unavailable, mark the performance/speed claim unverified, not 9/10 by inspection alone.

#### 9.1 Code cleanliness

9/10 requires idiomatic, coherent Rust and shader code that a competent developer can understand without reconstructing project history; responsibility-focused modules and functions; clear types/ownership and meaningful names; consistent numerical, capacity and error contracts; no unnecessary duplication, obsolete paths, unexplained global state or sprawling coordination functions. A source review must show meaningful simplification in affected paths and no new needless framework. A reviewer should be able to trace critical success/failure paths from API to implementation. Unsafe code localized with documented invariants and justified necessity. Comments primarily state current contracts and rationale. No arbitrary maximum LOC, forced micro-functions, operator-count reduction or blanket stylistic churn. Clear remaining complexity is allowed when irreducible and well justified.

#### 9.2 Modularity

9/10 requires an acyclic, understandable dependency graph and explicit separation of simulation authority, persistence mechanisms, world/application policy, animation, rendering, platform and developer tooling; minimal public surfaces and explicit data ownership; scene-independent renderer entry point, independent fixed simulation loop and configurable workload identity/partition; interchangeable implementations only where a real boundary exists. Demonstrate a minimal headless consumer and a second non-corner renderer/application scenario without changing engine internals for authored content. Verify optional features do not pull unrelated systems. Changes to one subsystem should not force changes across unrelated modules. Avoid generalized context objects, service locators, gratuitous trait objects, generic framework duplication and monolithic cross-crate APIs.

#### 9.3 Scalability

9/10 requires major current full-global scans and quadratic paths addressed or restricted to explicitly bounded small-workload fast paths with a scalable production alternative. Local spatial queries and LOD transitions scale primarily with relevant candidates/obligations, including index maintenance. Scheduler work budgets account for housekeeping and dependency fan-out, and backlog/progress is visible. Historical persistence and NPC activation have deliberate indexing/retention and bounded active memory, with history preserved. Rendering has scalable instance/resource budget policy, visibility-driven/local work and nonblocking live streaming boundaries. Numerical representation can support large-world hierarchy and local coordinate systems without a global dense allocation; do not pretend whole-galaxy simulation is already implemented. Provide scaling curves at multiple sizes/densities and small workload evidence. Demonstrate no hidden fixed demo population and no false nominal-scale benchmark. Explain worst cases, capacity limits and saturation behavior. Do not claim O(1) if index updates, sorting or global scans remain elsewhere.

#### 9.4 Maintainability

9/10 requires shared sources of truth for common shader, format and state-machine semantics; no feature-combination explosion; explicit resource lifetimes, versioning/migration boundaries and failure/retry state machines; appropriately scoped APIs with invariants that are easy to audit; simple independent integration and developer workflow. Review complexity across core, renderer, storage and slice, not just file layout. Historical records preserved but separate from current reference. A fresh-context engineer should be able to make a representative extension without extensive unrelated edits or understanding every historical stage. Verify that deliberate specializations do not drift. No major duplicated logic with incompatible failure behavior left unexplained. Preserve provider distinctions and do not over-abstract.

#### 9.5 Optimality / efficiency / performance

9/10 requires evidence that significant avoidable work in existing mechanisms has been removed: invariant calculations, quadratic matching, unnecessary whole-history traversal, repeated data copies/repacking, needless allocations, unrelated entity work, synchronous resource uploads and excessive lock scope. Use appropriate algorithmic complexity, data layout, locality, amortization and synchronization. Profile representative release workloads; address important hotspots and quantify tradeoffs, not just remove operators. Match functionality, visual quality and authoritative state. Show baseline/candidate raw data, meaningful improvements or evidence existing mechanism is already a sound cost/benefit optimum for its bounded workload. No unexplained significant regression, no unreviewed safety/quality compromise. Record residual hotspots and why they are irreducible or appropriate for present capabilities. Do not claim mathematical global optimality.

#### 9.6 Lightweight

9/10 requires minimal dependency/feature closure for the chosen consumer, lean runtime and build separation, proportional resident memory/VRAM, bounded diagnostics/caches/queues, stable warmed resource lifecycle and minimal unnecessary copy/allocator churn. Measure release artifact size, startup, peak/sustained memory, native/GPU allocations, actual workload and long-lived history. Large retained buffers must justify capacity and replication; no unnecessary dependencies, test/demo runtime baggage or massive always-resident structures. Preserve rich functionality and useful developer tooling in optional appropriate targets. An unused source file or historical commit is not evidence of runtime bloat. Do not remove license records, required fallbacks, persistence evidence or functionality to shrink footprint.

#### 9.7 Speed

9/10 requires strong demonstrated latency/throughput for the implemented mechanisms, with bounded and predictable tail behavior on representative release workloads, matched baseline/candidate and declared budgets, realistic hardware (not only software GPU), and integrated frame/simulation/storage measurements. Separate steady, cold, transition, saturated and recovery behavior. CPU/GPU overlap and frame pacing must be understood; eliminate avoidable serial stalls and repeated work. For supported cases, show sustainable progress, not a growing hidden backlog. A regression in a small workload cannot be ignored merely because a large workload improves; justify measured tradeoffs explicitly. No FPS-only claims, no comparing incompatible game workloads, no overstating GPU or platform evidence. If physical hardware is unavailable, provide a precise runnable acceptance plan and leave that portion open until independently measured.

#### 9.8 Documentation

9/10 requires accurate and discoverable present-state docs; concise source API/invariant/complexity/safety comments; architecture maps and extension contracts; build/run quickstart and independent consumer examples; documented format migration, error/capacity and performance semantics; clear distinction among implemented behavior, prototype, experiment, limitation and future proposal. Historical decisions accessible without overwhelming normal source reading. No contradictions, stale claims of visibility/measurement or unexplained prerequisites. A fresh-context reviewer should be able to follow the docs and perform representative tasks, trace ownership and know how to benchmark and extend the engine. Keep the durable program register concise, with detailed evidence linked. No comment-count quota or doc page-count quota. Prefer accuracy over promotion.

#### 9.9 Hard-stop conditions

Regardless of subjective rating: unresolved material loss of authoritative state or durability, incorrect canonical identity/ordering, unsafe resource lifetime, hidden capacity loss, unexplained major performance regression, materially misleading evidence, unresolved high-severity source defect, or a required rubric lacking evidence prevents final acceptance. An open future feature with a sound boundary is not automatically a blocker, but a serious current mechanism deficiency is. The owner may approve explicitly described tradeoffs, not silently lower quality standards. If reviewers disagree, reconcile evidence and document the residual disagreement; do not average the scores to reach nine.

## E-6 COMPLETION — the hand-rolled WGSL shader compiler, naga deleted (2026-12-18, the arc E6-0..E6-5; merged `40c77918`, the 98th landing)

**The record's purpose.** The E-6 arc's closing entry: the dependency
campaign's final elimination is complete — naga leaves the build graph,
the dev graph, and the lock at PR #291's merge, ruled through by the
owner's signed pixel-identity verdict. Every crate is now hand-rolled or
path-internal except the SDL3 carve.

**The arc.** E6-0 (#280: the four legacy GLSL scene/overlay pairs ported
to WGSL — the corpus complete, 100% WGSL-authored) → E6-1 (#282: the
frontend — the lexer/parser/type-checker for the measured corpus, the
`engine-wgslc` crate, std-only, zero dependencies) → E6-2 (#284: the
WGSL-14.4 memory-layout calculator — `layout_pins.rs` derived on our IR,
byte-identical to the former naga-derived reference, the remediation
correcting the Uniform class to the spec's address-space-independent
table) → E6-3 (#285: the deterministic SPIR-V emitter — the corpus
emitted, the uniform-validity duty closed, the structural oracle
20/38/246/0) → E6-4 (#290 `f30aeea0`: THE QUALIFICATION — the emitter
byte-identical to the pinned naga 29.0.4's spv-out for the whole corpus,
the build switched to `engine_wgslc::emit`, the digest ledger + the
permanent recorded-digest oracle holding the contract at every head; the
renderer's own 437/0/9 pin never moved) → E6-5 (#291 `40c77918`: the
removal — naga out of dev + lock, the oracle machinery dispositioned to
the recorded-digest form, the two tracked review items closed [the int
div/rem refusal witness; the compaction-equivalence argument with the
fourth class named unproven-beyond-corpus]).

**The qualification's rig session (the owner's physical gate).** The
four frozen trees, all porcelain-clean at both session ends:
reference `8f4cb3d944a6cd26a7c97f102a08a02003b899e8` (naga-emitting) /
candidate `5918a366e14d1af507c3683b963bd7d40484c097` (the E6-5 head) /
pre-port `eda8bb1d8a20a09feffdaef62ea62b9e20f1a2fa` / post-port
`9df501ac106d3174d234c812301b6f5ce1957701`. The rig: the owner's RTX
5070 Ti (driver 621.47, Vulkan 1.4.357, 1280×720 B8G8R8A8), rustc 1.99.1,
the EOS-overlay host condition isolated per the documented workaround,
lavapipe never the arbiter. **The legs, all green on both sides**:
L-A (both trees build; the candidate's 20 SPIR-V digests == the pin
table == the reference tree's rows; the oracle `modules=20
failures=0`; the capture preflights 13/13 + 16/16 on both trees);
L-B1 (the corner route + captures: exit 0 both, the capture digests
f61/f301/f601 HEX-EQUAL — `68fc0058…` / `56c7b9f3…` / `38d5f65e…` —
identity rows identical, validation 0/0 both, the rain digest
`12064708168540010966` and ripple digest `17398483115975794813`
equal, the Vulkan allocation census equal field-for-field); L-B2 (the
behavior variant: the behavior stream digest `2580761500374851303`
equal, the spine counts equal); L-B3 (the census battery: exit 0 both,
f61/f301 hex-equal); L-C1..C4 (the pre-port/post-port device batteries:
all green on both trees, the printed pixel-count rows IDENTICAL —
orientation, glyph atlas, scene separation, corner); L-C5/L-D (the
`--render` route: exit 0 both, validation 0/0 both, the sim
fingerprints equal). The signed verdict:

> **E65 PIXEL-IDENTITY VERDICT: PASS** — reference `8f4cb3d9` vs
> candidate `5918a366`; L-A..L-D green; all capture digests equal;
> validation 0/0 on every leg — signed off Willpatpost (owner),
> 2026-12-18T16:56:43-05:00.

The decision of record (`E65-OWNER-DECISION.md`, the desktop rig
package: outer SHA-256
`5a9d9bfb5c37875d1a606ed11b1896e0cb1c13e2b79f5d245134a5a877343ade`,
the executor's inner evidence zip
`daaa1298750014ce2f4a616922b9673b86895395ba6333ecaae4019cc5caf725`,
both preserved at `~/.local/state/opencode/wave-e6-evidence/
e65-qualification/` on the pod) carries the owner's directive verbatim:
"The PR 291 has my approval to merge and officially delete naga."

**The census end state.** 4/4/0/12/18 (default / presentation /
local-only / build-inclusive / lock), measured at the merged tree by
the standing orchestrator — the lock drops 50 → 18, exactly the
32-name naga chain; the SDL3 carve and its C toolchain remain the sole
production registry surface. The drift-check sites were re-pinned at
the merge; the dated history rows stay dated.

**The named residual (never silently dropped).** The unused legacy
overlay vert/frag GLSL pair has NO runtime consumer on the current
tree (only `cfg(test)` witnesses reference it) — an explicitly OPEN
coverage item, NOT qualified by the rig session (the session's L-C
legs covered the scene pair and the atlas; the legacy overlay pair
was never drawn). It rides the register's open-items inventory for
the owner's normal dispatch; the scene pair and the compiler proof
stand on their own. **[CLOSED 2026-12-20 — the coverage item closed
on the owner's Windows rerun: the focused `legacy_overlay_draws` leg
(the test-only selection of the original overlay pair) passed on
BOTH physical adapters at main `5a89be96` — `rtx/legacy exit=0` and
`amd/legacy exit=0` (`cargo test --offline --locked -p
engine-renderer --lib legacy_overlay_draws -- --ignored --nocapture`;
RTX 5070 Ti + integrated Radeon; the retained `commands.txt` +
`START-HERE.md` + `REVIEW.md` at
`~/.local/state/opencode/desktop-evidence-5a89be96/` — the package's
earlier `*/overlay` exit-101 legs were setup retries excluded from
the measured set; the rerun review: "the focused legacy test passed
here on both physical adapters"). Production text stays on the
atlas; the signed E65 scope unchanged. The register's D7 row carries
the closure.]**

**The follow-on law (the arc's living-spec clause).** New WGSL syntax
in future renderer features needs compiler tests first — the corpus
is the living spec; a new shape lands with its frontend tests, and
any emitted-module digest pin moves only from a measured actual on a
reviewed lane (the recorded-digest oracle fails loudly on divergence;
a pin adjustment is never the fix).

## B3-EDITOR-NUMERICS — the reparent diagnostic's scale-safe repair (2026-12-19, lane-recorded on `ee/editor-numerics` off main `1bd9fd6f`; the owner-adopted overnight handoff `HANDOFF.md` §3 B3 — "Repair the diagnostic before proposing any live rule": test/diagnostic corrections ONLY, no new live threshold, hierarchy semantics, storage change or scale-ratio cutoff)

**The record's purpose.** The overnight review's three findings on the
reparent diagnostic (Review.md §B3, the desktop's retained
`scale-debug.log`/`scale-release.log`) are closed as EXPERIMENT
corrections: the diagnostic's figures are now units-invariant and its
winding rule magnitude-robust, with explicit non-finite and degenerate
intermediate checks. NOTHING here is a production rule — the whole
crates diff sits inside `cfg(test)` in
`crates/engine-slice/src/app/scene.rs`; the production reparent keeps
its translation recompute and every existing door (the 1e-3 descendant
world-position tolerance, the singular-parent and non-finite refusals)
byte-untouched.

**The RED (first commit `70310e10`, at main `1bd9fd6f` exactly).** The
desktop's three observed failures converted into the experiment's own
assertions, the desktop probe's accumulator shape (one run enumerates
every miss; logs `num-evidence/red-at-1bd9fd6f-{debug,release}.log`,
exit 101 in both profiles, 4 misses — the desktop's 3 with the
reflection miss counted once for the lost axis and once for the
rebuild divergence):

1. the 45°-rolled child under a parent scaled `(2k, k, k)`: the
   normalized shear must stay 0.6 for ALL k; the prior metric
   multiplied the two squared norms in f32 BEFORE the square root, so
   at `k = 2⁻³⁴` the product overflows to ∞ (shear reads **0**) and at
   `k = 2⁴⁰` it underflows to 0 (shear reads **∞**) — digit-exact the
   desktop's figures on this pod, both profiles;
2. the reflected `(−s, s, s)` at `s = 2⁻⁵⁵` LOSES its negative axis:
   the raw determinant `−(2⁻⁵⁵)³ = −2⁻¹⁶⁵` rounds to `−0.0` and
   `−0.0 < 0.0` is false — stored `[s, s, s]`, the rebuild silently
   un-reflects; at `s = 2⁵⁵` the raw determinant overflows to `−∞`
   and the sign survives only by accident;
3. the world orientation residue stays `0.260` at EVERY k — the
   already-known T·R·S representability boundary, k-invariant even at
   the broken base (witnessed, never "fixed": it is the true behavior
   the diagnostic exists to measure).

**The repair (second commit `b5bfca26`).** The whole experiment
calculation now runs on max-abs-normalized columns — `column_max_abs`,
`scale_safe_norm` (`max_abs·‖column/max_abs‖`, the squared sum on
entries in [-1, 1]), `scale_safe_cosine` (both columns normalized by
their own max-abs: the dot in [-3, 3], the squared sums in [1, 3],
their product in [1, 9]), `scale_safe_winding` (the determinant of
the normalized columns — every cofactor product bounded by 2, so the
SIGN survives at units whose raw determinant would underflow to ±0 or
overflow to ±∞). Every helper and the decomposition check entries
finite and columns non-degenerate EXPLICITLY (a corrupt or singular
matrix panics with a named message — a diagnostic never launders it
into figures; the singular local remains the production refusal door's
own class). `trs_decompose_to_stored` reads its winding sign and
column norms through the helpers; the controls closure and the i2
experiment closures are UNIFIED onto the same helpers (one
methodology, no fragile twin left in the file); the same-frame world
comparison gains the SHEAR figure.

**Measured at the fix head (both profiles; the structural figures
bit-identical across profiles — the determinism law held):**

- the units sweep: local shear **0.6** at `k = 2⁻³⁴, 2²⁰, 2⁴⁰` (was
  0/∞); the world residue ori `2.5989324e-1` / scale `2.5000006e-1` /
  shear `0.6` at EVERY k (k-invariant; the scale figure ulp-shifted
  from the prior `2.4999994e-1` by the scale-safe rounding — the same
  boundary, re-measured);
- the reflection sweep: exactly ONE negative stored axis and an exact
  (bit-identical) rebuild at `s = 1, 2⁻⁵⁵, 2⁵⁵` (2⁻⁵⁵ was lost);
- the full-path reflected parent at `s = 2⁻⁵⁵` (the whole derivation:
  analytic inverse → candidate local at 2⁵⁵ magnitudes → saved-form
  decomposition → rebuild → same-frame comparison): world preserved
  EXACTLY 0/0/0/0 — the 2⁻⁵⁵ cancellation compounds only the
  mantissa's 2⁻²⁴ relative precision;
- the owner's three controls unchanged: uniform → local scale error
  0.5 (world pos `9.536743e-7`, ori/scale `1.7881393e-7`, shear
  `3.3350048e-8`); quarter-turn → local orientation 1.0 (world exact
  0/0/0/0); 45°-under-(2,1,1) → candidate-local shear 0.6 with the
  world through storage NOT preserved (the boundary, now in three
  figures: ori 0.26, scale 0.25, shear 0.6 — the un-holdable local
  shear REAPPEARS in the world through the non-uniform parent scale);
- the i2 census WORST (both profiles digit-identical):
  `[0.9999647, 89.27058, 1.2259228, 0.9667069, 1.1920929e-7,
  0.9026964, 6362.634, 0.99980044]`;
- release p50/p99: depth (1/4/16/64) `177/501`, `437/726`,
  `1717/2103`, `6992/9846` ns; width per-compose FLAT
  `258 → 260 ns` across 1..64 (the 3× flatness law);
- the allocation census: compose **1280 events / 253952 B over 256
  calls** (exactly the desktop's 1,280 — 5 events/992 B per call,
  deterministic, debug ≡ release); the reparent service op
  494 events / 52598 B over 8 ops (the run-movable class, tilde-read).

**The pre-continuous-drag finding (ruling).** The compose walk's 5
events/992 B per call is the chain-Vec growth ladder: a future
continuous-drag path that composes per pointer-event would pay it per
event. Any cached/reused-chain redesign is OWNER-GATED — B3 changes
zero production bytes (the census is the recorded input, not a
permission slip).

**The options returned for the future reparent rule (each with its
counterexample — the charter's RETURN; NONE ratified here):**

- **Option A — no magnitude threshold (the status quo).** The
  legitimate range reaches 0.5 local scale / 1.0 local orientation;
  any magnitude cutoff below those refuses legitimate reparents.
  Counterexample: the owner's uniform control (an exact 1→2 uniform
  change, world preserved) and quarter-turn control (exact, world
  preserved exactly) both read as "large errors".
- **Option B — a scale-ratio cutoff.** REJECTED BY MEASUREMENT: the
  units sweep proves the diagnostic's normalized figures are
  units-INVARIANT (0.6 at every k; the boundary residue k-invariant),
  so scale magnitude carries NO representability signal. A ratio
  cutoff refuses legitimate unit changes (an mm↔m scene pair at
  k = 2⁻³⁴ reparents with the world preserved exactly) while missing
  the true boundary at ratio 1 (the (2,1,1) parent). The prior
  condition-table witness already falsified the determinant-floor
  variant of the same idea (a well-conditioned uniform 0.2 scale,
  det 0.008, falsely refused).
- **Option C — the shear predicate (the true boundary).** The
  non-representable class is exactly the sheared candidate local:
  T·R·S cannot hold shear, and the un-holdable shear reappears in the
  world through any non-uniform ancestor scale (measured 0.6 → world
  0.26/0.25/0.6). A future rule would bound the candidate-local shear
  at an owner-ruled tolerance; the calibration inputs are these
  measured figures (0.6 = the boundary's face; the representable
  controls and the actual pitch singularities read ≤ f32 noise
  ~2e-7). Counterexample bounding any threshold near zero: the actual
  pitch singularities and their 1e-3 neighbors round-trip at f32
  noise — a tolerance below ~1e-3 would refuse legitimate
  near-singular reparents.

**Recommendation (for the owner's later ruling, not implemented):**
Option C at a tolerance well above the f32 noise floor and well below
the measured 0.6 boundary, fed by these figures; until ruled, Option
A stands (no threshold — the production reparent recomputes
translation only, exactly as before).

**Gates (all at the lane head `b5bfca26`, jobs=4, target
`/tmp/opencode/target-num`).** `cargo fmt --check` clean; clippy ×3
the workflow's verbatim legs (`--workspace --all-targets` /
`-p engine-slice --no-default-features --features sqlite
--all-targets` / `-p engine-slice --no-default-features --features
presentation --lib --bins`, all `-D warnings`) all 0; slice lib
709/0/3 (count UNMOVED — the new arms extend the existing
`trsexp_redo_the_owners_three_analytic_controls`); the trs battery
18/18 debug AND release; the sqlite headless leg 0 failures; both
RUSTDOCFLAGS=`-D warnings` doc legs 0; the docs gate all green; the
count selftest all green.

**Counts (the lease, MEASURED with the workflow's verbatim g1 command
pair + its own awk at the lane head; log
`num-evidence/g1-measured-at-head.log`): g1 1127 passed / 59 ignored
/ 65 result lines, ZERO failures, both cargo legs exit 0,
render_mip_levels present — UNMOVED against main's 1127/59/65 (Win
1121 / heavy 1490 unchanged; #317/#318 compose separately as
measured by their own lanes).** No pin move required; the workflow is
untouched by this lane.

---

## RL5-L56-REPLAY-INVENTORY — the L5/L6 follow-up measured inventory + the returned proposal, no limit imposed (2026-12-19, lane-recorded on `ee/replay-l5l6` off main `1bd9fd6f`; the owner's 2026-12-19 overnight handoff §4's C4 charter — "measure … RETURN a separate L5/L6 proposal BEFORE imposing any limits; keep L1, L2, the anchor checks, and compaction behavior; do NOT silently cap accepted packages")

**What this is**: the D2-F-24 ratification's named follow-up duty
("the full-report reads, the asset reads, and the checkpoint-dir
growth — measured proposals before new numbers") delivered as the C4
charter wrote it: the measured inventory of the replay package's
three admission surfaces — report ingestion (`load_and_admit`'s
whole-file `read_to_string` + the strict linear parse,
`replay_report.rs:1228`), asset digest reads (the whole-file
`fs::read` + hand-rolled SHA-256 per manifest row, `:1320`), and the
checkpoint directory's enumeration + sort (`retained_checkpoints`'s
`read_dir` over the WHOLE population incl. unrelated entries,
`replay_checkpoint.rs:160`) — with report lengths, asset sizes,
asset counts, valid names, and unrelated entries varied
INDEPENDENTLY, and missing / malformed / truncated / growing inputs
witnessed. **ZERO production bytes changed** (the battery is
`#[cfg(test)]`-only, both files' diffs inside their test mods); L1,
L2, the anchor checks, and the compaction behavior untouched; NO
accepted package capped — every candidate number in the proposal
returns for ratification.

**The RED (the charter's discipline, converted at the head)**: the
lane's first commit `aa7c1435` (test-only) holds the three observed
unbounded behaviors as FAILING candidate-bound assertions — the
padded report (64 MiB past a valid table) read whole before its
typed refusal (measured peak rise 67,584 KiB vs the candidate 16 MiB
ceiling); the 80 MiB manifest asset read, hashed (~5.4 s), and
ADMITTED (no per-file cap exists); the listing at 2,000 foreign
entries measuring 59–64× the empty-directory cost (the ≤3× candidate
failing). The retained run `red-at-base.log`: 5 passed / 3 failed,
exit 101, single-threaded (the VmHWM witnesses' disclosed condition).
The head converts the three candidates into measured CURRENT-TRUTH
witnesses (the padded refusal's class asserted with its line number;
the 80 MiB rung admitted and printed inside the asset ladder; the
flatness ratio printed, never asserted) — the enforcement is the
OWNER-GATED follow-up lane the proposal's §4 plans, and the RED
stays re-derivable at `aa7c1435` for that lane's teeth.

**The measured headline** (commands + logs in the proposal's §6;
cold = first-touch on a synced file, warm = median repeats — the pod
cannot force cache eviction, disclosed): the report is
`56 + digits(t)` B/row exactly (12,800 B at 210 rows; 1,270,416 B at
21,000; the canonical record 13,540 B) with admission
asset-dominated at canonical scale (the 64 KiB asset's ~4.9 ms digest
vs the 210-row report's ~0.5 ms parse share); the asset digests cost
~67 ms/MiB (the hand-rolled SHA-256's ~15.5 MiB/s) and ~294 µs per
4 KiB asset by count, with NO per-file or total cap (80 MiB admits)
and whole-file coverage PROVEN by the flipped-last-byte teeth; the
listing walks every entry at ~0.7 µs each (O(unrelated), 59–64× at
2,000 foreign); every `verify_seek` re-runs the whole admission (a
32 MiB-asset package's every seek costs ~2.07 s in re-hash alone —
the C2 repeated-work inventory); the duplicate-tick name ambiguity
(`checkpoint-7.bin` + `checkpoint-007.bin` both enumerate) observed
for its own owner decision; VmHWM printed-never-pinned with a
retained probe proving this pod's VmHWM unreliable for read-buffer
residency (the whole-file evidence rests on the deterministic teeth
+ timing + the RED's own failure).

**The proposal** (returned, nothing enforced): L5(a) the L2
one-handle metadata-decided byte ceiling at the report door
(candidate 16 MiB, additive typed refusal — the already-ratified
checkpoint shape, consistency being the argument); L6(a) FIRST a
streaming chunk-fed SHA-256 (bit-identical digest — bounded
residency with NO acceptance change, the directive's no-silent-cap
law honored), then L6(b)/(c) the per-file (candidate 64 MiB) and
total-manifest budgets as the owner's explicit acceptance decisions;
dir(b) an engine-owned-name bound (candidate 64 = 12× retention)
with the foreign walk documented as the OS contract. The full
options, trades, implementation plan, and compatibility law:
[`L5L6-REPLAY-PACKAGE-LIMITS.md`](L5L6-REPLAY-PACKAGE-LIMITS.md).

**The count lease** (measured, the pins the orchestrator's): the
battery adds **+7 engine-slice lib tests** (5 in `replay_report.rs`'s
NEW tests mod, 2 in `replay_checkpoint.rs`'s existing mod),
platform-uniform, zero cfg gates, no new test binaries — composing
main's g1 1127 → **1134** (Windows 1121 → 1128; the heavy aggregate
+7 from 1490; result lines unmoved at 65; ignored unmoved at 59).
The lease measured with the workflow's verbatim g1 command + its own
awk at the lane head (the log retained
`replayl5-evidence/g1-measured-at-head.log`): 1134 passed / 59
ignored / 65 result lines, ZERO failed lines, both cargo legs exit 0,
`render_mip_levels` present, the lib leg 716/0/3 (base 709 + the +7),
the replay trio unmoved (fixture 5 / seek 12 / transfer 14). The
sqlite headless lib composes the same +7 (338 → 345, the unpinned
E10 leg — disclosed movement, no census home). The battery's wall
time rides the lib leg (~48 s single-threaded; the rungs' warm-sample
policy bounds it).

**[Chain hop, 2026-12-19]** main advanced to `9286c876` (#319
editor-numerics absorbed; the DECISIONS/register both-keeps; the
lane's crates files untouched by the merge). The composed lease
RE-MEASURED at the hopped tree per the law: **g1 1135 passed / 63
ignored / 65 result lines, ZERO failed lines, both legs exit 0** —
main's post-#317/#318/#319 1128 + the +7 (Windows composes 1122 →
1129; the heavy sum 1491 → 1498; ignored + result lines unmoved;
the sqlite headless lib the same +7, the unpinned E10 leg). The log
`replayl5-evidence/g1-measured-at-hop.log`; the pin + the selftest's
heavy-aggregate mirror landed same-commit (the strict chain: YAML +
bash -n + selftest + docs gate green before the commit).

## B4-STREET-DEMO — the generated five-shop street: the sharing control, the varied art, the fixed traversal, the separate reporting (2026-12-19, lane-recorded on `ee/street-demo` off main `1bd9fd6f`; the owner-adopted overnight directive HANDOFF.md's B4 — "Approved for landing: a separate runnable scene using generated assets and explicit per-material sampling", the corner FROZEN, no global sampler flip, no live project-schema change)

**The scope ruling this entry records.** The directive's B4 authorizes
the five-lot street as a SECOND, runnable, test-only scene beside the
frozen corner: the identical-content control FIRST (the sharing laws,
byte-for-byte), the varied art (original generated storefronts,
SEPARATE from the control), the fixed traversal (reload/evict/return +
the failed-reload last-good law), and the separate measured reporting
with a machine-readable result. Every owner gate the directive names
stays untouched: no sampler default promotion (the scene attaches
through `attach_program_experimental(PerMaterialSamplers)` — the
experimental explicit-B policy ONLY), no live persistence or
project-schema change (nothing persists as project data; every cook
write is a run-local temp file the `CookedSet` removes), no residency
budget or streaming threshold (device counters PRINTED, never pinned),
no purchase, no codec, no dependency. The PRCOOK02 integration rides
the LANDED experimental cook on main (`cook_asset` /
`write_cooked_artifact` / `write_cooked_manifest` /
`load_cooked_artifact`); the tagged-envelope project round trip stays
the cook lane's owner-gated prototype (#317-class work), and this
battery's file set is the boundary-ready consumer the directive asked
for ("integrate validated PRCOOK02 files as the boundary readies").

**Ruling 1 — the sharing laws are byte-exact and asserted, not
observed.** The same five-lot geometry renders as FORTY repeated
texture entries, EIGHT shared surface entries, and SEVEN shared cooked
identities (the sign band and the road marking share ONE entry — their
generated bytes are identical, which the battery asserts on the actual
files AND on their cooked digests). Every form is cooked to real
PRCOOK02 artifact+manifest files, reloaded against the retained
digests, and attached under explicit B; the battery then captures five
close sign views, the forty moving views of the canonical camera path,
and one marking close view per form, asserting ALL of them byte for
byte against the repeated form's. The device counters that differ by
adapter (texture bytes 641,792 / 134,912 / 129,280 on this pod's
llvmpipe against the desktop's RTX 1,062,912 / 219,136 / 210,432) are
PRINTED in the JSON result and pinned NOWHERE — the universal pins are
the byte equalities, the identity counts (7/7/7 unique digests; 40 for
the distinct stress), the file-count arithmetic (the repeated form's
artifacts are EXACTLY five of the shared form's; the identity form
drops EXACTLY the marking's artifact), and the structural census laws
(samplers 3; the staging pool power-of-two and covering the whole
batch — 524,288 B for the five independent sets, the larger pool the
directive asked recorded, against 131,072 B for the shared forms).

**Ruling 2 — the distinct-content stress case carries no equality
claim.** The forty-distinct form salts one base byte per entry (forty
unique cooked identities, asserted) and draws under its OWN oracles
(the analytic close-pose sign and marking references over each lot's
salted bytes) — content intentionally differs, so no byte comparison
against the repeated form is made. This is the residency stress case,
not a sharing claim.

**Ruling 3 — the varied art is original, generated, and EDIT-ISOLATED.**
Five storefronts authored per lot (silhouettes 2.7–3.6 m, parapets,
pilasters, awning shapes and stripe patterns, glyph-bearing sign faces
at per-lot odd extents, single/double/transomed entrances, per-lot UV
densities and material response) on the module's street half VERBATIM
under every lot — the pure battery pins the street scale by comparing
each lot's street-half vertices to the module's own, translated. The
signage-vs-structure band law holds on the actual bytes under each
lot's OWN material response (the first draft's band check lit with the
module's fixed material — corrected). The EDIT LAW: respraying one
lot's sign leaves every other lot's geometry, materials and textures
byte-identical (asserted field by field). The identical-content
control lives in its own builders and never calls the varied
generators — the two art directions stay separable, exactly as the
directive requires.

**Ruling 4 — the traversal's laws.** The canonical forty-pose camera
path (`street_camera_path`: entry, approach, lateral, far LOD,
reversal, teleport, return) is pure and reproducible bit for bit, its
final pose EXACTLY the entry pose, and the return capture reproduces
the entry capture byte for byte. The eviction this fixture supports is
the attach-generation replacement: a second disk reload replaces the
drawn scene through the attach transaction's retirement path with
texture bytes preserved exactly across the swap and no new staging
growth, after which the whole path re-runs byte-identical — the
"reloading preserves the intended art" half of the morning prize. A
corrupted artifact refuses typed (DigestMismatch) with the live
last-good scene still drawing the same bytes, and the healed file
reloads. FIXTURE-ONLY labels, stated in the battery's own output:
there is no distance-based streaming eviction (the whole 40 m street
stays resident), edits are proven at the fixture level (the respray
battery — a live project-schema edit is the cook lane's owner-gated
boundary), and collision and replay have no application path for a
static render scene.

**Ruling 5 — the RED record, honestly.** Both desktop probes were
re-run at the exact base `1bd9fd6f` on this pod BEFORE the battery was
written (the lane's evidence directory retains both logs, exit 0):
every observed behavior already held — the byte-for-byte sharing on
sign AND moving views, the 7/40 identity counts, the 524,288 B staging
growth, the typed refusal, the last-good draw, the heal. As with the
internal-integration lane, NO engine defect shape existed at the base;
this lane's work is the conversion of probe observations into
permanent assertions. The battery's own teeth then caught two defects
in the lane's own shared TEST machinery (never production code), both
fixed in-tree with every previously-passing figure re-verified
byte-identical: (a) the bilinear oracle's left-edge REPEAT wrap — at a
UV just inside 0 the half-texel offset makes the floor negative, and
`x0 as u32 + 1` OVERFLOWED in debug (wrapping only by accident in
release); the wrap now happens in i64 via `rem_euclid` before the
narrowing, identity for every previously-valid index (the E5 module
battery's oracle pixels re-measured unchanged); (b) the varied lots'
per-lot material response — the oracles lit with the module's fixed
street material while the GPU shaded with the lot's own specular and
shininess (a uniform per-channel delta at lot 2); the varied oracles
now light with the lot's own material, and the sign oracle additionally
samples the GLYPH FIELD's interior (both bilinear taps off the odd
tail row — the level-0 format marker the band battery itself excludes
from band membership). The one defect the probes found in shipped
material is documentary: STREET-PLANNING's 96,508 B figure was labeled
"cook artifact disk bytes" — it is the RAW packed base+chain payload;
the PRCOOK02 files for the same eight assets measure 98,380 B plus
manifests (the §3.1 correction, with the five-shop actuals measured
exactly: 491,900 / 98,380 / 95,100 artifact bytes).

**Ruling 6 — the deliverable.** One command launches the demo (the
verbatim command in STREET-PLANNING §8.5 and the battery's header; the
`launch.sh` wrapper in the lane's evidence directory); the camera path
is the pure, printed, bit-reproducible `street_camera_path`; the
representative captures (23 files: per-lot sign close-ups for the
repeated and varied forms, the traversal's phase heads, the far-LOD
view) and the three `result-*.json` machine-readable records land in
`STREET_EVIDENCE_DIR` for agents; every device test also prints its
`STREET-RESULT-*: {json}` line unconditionally. The reporting carries
the workload identification the directive requires (workload, adapter,
device type, Vulkan version, resolution, build, warm-up frames, sample
counts, capture overhead — interleaved-measured ~0.4 ms/frame on this
device), the payload/v2-file/manifest/host-peak/duplicated-base/
admission rows per form, the live and retiring GPU allocations across
the eviction, the staging growth, the descriptor-set creation deltas
(attach +40 per form, +51 for the varied row's material count, ZERO
across the forty-frame path), the upload blocking waits, and the CPU/
GPU frame tails — ALL SEPARATELY, correctness-class evidence on this
software rasterizer only, never owner-hardware performance and never a
budget.

**The count lease (the orchestrator's pins to move).** The new
`render_street_scene` binary adds +4 platform-uniform passed (the pure
batteries) and +3 ignored (the device batteries), +1 result line:
measured at this head against main's pre-#317/#318 composition
(1127/59/65), the expected composed window is g1 1131 passed / 62
ignored / 66 result lines, zero failures, `render_street_module` and
`render_street_scene` both present in the leg — the verbatim workflow
command + awk measured and relayed in the lane's evidence; the E5
module battery's counts are UNMOVED (its three tests unchanged through
the machinery extraction, re-verified green with byte-identical device
figures).

---

## RL5-C2-TIMELINE — the read-only replay timeline design + the disposable prototype (2026-12-19, lane-recorded on `ee/replay-timeline` off the C4 head `fcb9ba00`; the owner's 2026-12-19 overnight handoff §4's second Replay row — "return the design + integration plan BEFORE broad live UI work")

**What this is**: the C2 charter delivered as a DESIGN + a
`#[cfg(test)]` disposable prototype — no live UI work, no production
surface, nothing enforced. The timeline is a read-only scrubber over
ONE replay package driving the SAME `verify_seek` door the CLI
exposes to agents (people and agents get the same verdicts, byte for
byte — the desktop review's own product statement). The prototype
(`replay_checkpoint.rs`'s tests mod, the `TimelineMockup`) specifies
the interaction contract: the keyboard map (step / marker hop / Home
/ End / Goto / Esc), the current-vs-requested tick model, the
checkpoint markers, the visible progress (the Match verdict's
`from_checkpoint` + `replayed_ticks`), the cancellation semantics
(request coalescing — a scrub never queues; Esc cancels the pending,
never the completed), and the first-divergence law (the marker pinned
at the verdict's `first_tick`, the position never advancing past it,
the domains carried for display, the honest-boundary window trade
recorded).

**The witnessed laws** (the three-test battery, green,
`replayl5-evidence/c2-battery.log`): (1) the interaction script over
the canonical package — every control asserted (the marker hop 5→90,
the coalesced scrub landing at 119 from the 90 anchor with 29
replayed rows, the Esc-cancelled 180 leaving 119 standing, the
out-of-range 211 refusing typed); (2) THE READ-ONLY LAW — a full
scrub of every tick 1..=210 through BOTH doors plus the refused
targets leaves the package BYTE-IDENTICAL (every file's SHA-256 +
the file set, before vs after, asserted); (3) the first-divergence
marker on the doctored anchor (the R02 policy byte at
checkpoint-90's offset 333) — pinned at 90, the window's every
target answering AT it, plus the ANTI-DRIFT pins: the session-cache
prototype answers IDENTICALLY to the real door at every target on
BOTH the Match path (all 210) and the Execution path (90/91/100/119)
— the prototype can never silently drift from the surface it
prototypes.

**The measurements** (the same pod conditions as C4 — cold
first-touch, warm median of seven, correctness-class): the cold sweep
of all 210 targets 494 ms through the real door vs 353 ms through
the session-cache prototype; the warm 4-class median 1.77 ms vs
1.09 ms — the admission's per-seek share (~38% at the canonical
scale; ~99.8% at large assets per C4's 32 MiB bridge measurement)
is the repeated work the proposed session removes.

**The integration plan** (the design doc §7; every production item
owner-gated): a `ReplaySession` type — admit once per package open,
seek per target over the cached report + cached listing, the
cancellation flag per replay batch — with the in-tree
verdict-equality battery as its acceptance test; the agent door
(`--replay-seek`) unchanged; the human door (the live strip) NOT
chartered — the mockup is the interaction contract the live work
implements; the design composes with the L5/L6 proposal (the cache
makes the admission once-per-open, the ratified caps bound what that
one admission reads). The full design:
[`C2-REPLAY-TIMELINE.md`](C2-REPLAY-TIMELINE.md).

**The count lease** (measured, the pins the orchestrator's): the C2
battery adds **+3 engine-slice lib tests** (all in
`replay_checkpoint.rs`'s existing mod, platform-uniform, zero cfg
gates, no new binaries) — composing the C4 base's 716 → **719**
lib and the branch-base g1 1134 → **1137** at this branch's own
composition (off `fcb9ba00`; the merge onto current main re-composes
per the lease law at the hop).

## Night Market device checks

19 December 2026 · Windows x64 · Vulkan · [follow-up](DESKTOP-HANDOFF.md)

Keep #322 as a controlled sampling and residency workload. The new interactive
scene is a separate presentation-only example so that improving the illustration
cannot move the reference. It uses a palette shared by all props, seven mesh
ranges, seven textures, 16,140 authored triangles and explicit per-material
sampling. All five lots stay resident together. There are no project writes.

All commands below exited 0 on the indicated code trees. Device runs used
the Windows SDL driver, an empty implicit-layer path and separate runs on
an NVIDIA GeForce RTX 5070 Ti and integrated AMD Radeon Graphics. Drivers
were 32.0.16.2147 and 32.0.21042.62. The AMD run selected its Vulkan ICD
per process. Compare pixels only within one device.

### Interactive study

`74397edd` · tree `b0e9cc205d6734ad50e0a1bf0e41e551f17df6be`

```sh
cargo run --offline --locked --release -p engine-slice --example night_market -- --check captures
cargo run --offline --locked --release -p engine-slice --example night_market -- --bench
```

Use a new capture directory. The first command checked 1,408 font cells
across five primary shop names. Using the minimum RGB channel, the lowest
ink value was 227 and the highest gap 64. Secondary lettering remains
a visual check. Each device reproduced the entry frame byte for byte.

The first difference-only test missed a floor surface blocking the mirrored
camera. On `7c9cf945` plus the new assertion the debug check exited 101
on RTX with zero brightened pixels. After restricting the floor to the
shop side, 27,182 RTX and 27,159 Radeon pixels in the bottom quarter gained
over 30 codes on at least one RGB channel. The gate requires over 20,000
for this particular camera and artwork.

The second command ran an outbound and return sweep at 1280×720. Each
row has 48 warmup and 480 timed frames, dry first. Validation and capture
were off. Submit wall time includes camera setup and presentation waits.
GPU timings come from renderer timestamps. No clock lock or production
frame budget is implied. The texture counter excludes other frame resources.

| Adapter | Reflection | Texture bytes after attach | Submit p50 / p99 ms | GPU p50 / p99 ms |
|---|---|---:|---|---|
| RTX | Off | 3,917,824 | 3.5708 / 3.8384 | 0.0413 / 0.0499 |
| RTX | On | 3,917,824 | 3.5720 / 3.8268 | 0.0585 / 0.0676 |
| Radeon | Off | 3,646,464 | 3.5671 / 3.7480 | 1.7928 / 2.7168 |
| Radeon | On | 3,646,464 | 3.5664 / 3.7400 | 2.4173 / 2.5588 |

### Legacy overlay and street reports

`6dbd8117` · tree `bc0098b1226cdbd5e90df57bede83b68bd0348c9`.
The legacy draw also passed at `74397edd`.

```sh
cargo test --offline --locked -p engine-renderer
cargo test --offline --locked -p engine-renderer --lib legacy_overlay_draws -- --ignored --nocapture
cargo test --offline --locked -p engine-slice --test render_mip_levels --test render_street_scene --test cook_storage -- --ignored --nocapture --test-threads=1
```

Renderer totals were 465 passed, one ignored and nine result lines.
Only the ignored count moves. Test-only pipeline construction selects the
original overlay pair. A blank atlas cell makes the ordinary pipeline
discard both rectangles. Using the atlas for both runs failed at (12,8),
exit 101. The legacy pair passed the full 160×96 comparison against two
asymmetric rectangles and the control background. This covers the current
pair. Historical compiler parity and runtime selection are separate matters.

Set `STREET_EVIDENCE_DIR` per adapter. The three JSON reports parsed.
The varied row reported five near and five far checks over five lots.
The 20 saved street images per device matched the same adapter at
`5e287380`. An unavailable host peak is now JSON null.

### Fresh restore and draw

`7c9cf945` · tree `7b83b2375928a59ce6519d12b6e1919718607f4d`

```sh
cargo test --offline --locked -p engine-slice --test cook_storage
cargo test --offline --locked -p engine-slice --test cook_storage -- --ignored --nocapture
cargo test --offline --locked -p engine-slice --test render_glyph_atlas -- --ignored --nocapture
```

The original byte-only child failed the added frame requirement, exit
101. Now each fresh child draws from the store and replaces the drawn
generation. The parent compares all 262,144 bytes before backup and after
restore to an empty directory at the same bound path. The central 96×96
pixels ranged from 8 to 218 in red on both devices. A separate disposable
project exercises truncation, last-good retention and a healed draw. The
input is known raw RGBA8, 65×65. Publication validation remains open.

### Held sampler candidate

`645cff7f` · tree `82a4e9cd8ab69dadfa8368f8ce41bc5947521520`

```sh
cargo test --offline --locked -p engine-slice --test render_corner --test render_mip_levels --test cook_storage --test render_street_scene --no-fail-fast -- --ignored --nocapture --test-threads=1
```

14 passed per adapter. Before the candidate switch the new order test
exited 101 on RTX with shadow distance 0 against explicit B's 9. Both
now give 9 in both orders on both adapters. Ordinary attachment matched B
for plain, shadowed, wet and skinned draws. All nine original corner frames
matched the immutable control. The cooked reload compared three views
across explicit and ordinary attachment.

Combining the candidate diff with `74397edd` and changing just the example
to `attach_program(scene)`, removing the unused import, produced scratch
tree `9ad7efda773926cc1967d0b7d20dab75c9bd8b03`. The example's debug
`--check` command (omit `--release` above) matched all eight release PPMs
per adapter. This temporary composition does not promote the default.

## A3-JOINED-PATH-MATRIX — the joined-path matrix on the actual authoring path + the ratification return (2026-12-19, lane-recorded on `ee/a3-joinedpath` off main `3f6d7ff1`; the bigzip handoff's D2 A3 charter — disposable projects only, no valuable projects, no automatic migrations, no public format promises)

**The scope.** The bigzip handoff's D2 ruling authorized the joined-path
repairs A1/A2/A3. A1 (the publication bypass) and A2 (the memory bound)
ride the D2-storage lane — the envelope/validation production code. This
lane (A3, the owner-adopted charter verbatim): "Retain the fresh draw
test. Extend the disposable-project matrix to the actual authoring path,
multiple textures, missing original files, edited shared materials and
backup recovery. Keep PRCOOK02. Reserve `postrust/cook-texture/1` as the
candidate envelope. Use a new domain for incompatible changes. Return the
exact layout, risks to already-written kind-2 projects, migration and
rollback plan for ratification. No valuable projects, automatic
migrations or public format promises." This lane's diff is the
disposable-project matrix in `crates/engine-slice/tests/cook_storage.rs`
(APPENDED — the p2 ladder and the #325 fresh-draw tests byte-untouched;
the branch rebased onto `3f6d7ff1` so the fresh-draw test is IN the base
and retained) + this record + the register row. ZERO production-code
bytes (the teeth probes below mutated a production seam for seconds in
probe runs; the file was restored byte-identical, `git diff` empty — the
diff surface stays test + records only).

1. **THE AUTHORING PATH THE MATRIX FLIES.** The product flow at the
   texture door — the sample generator's documented discipline, mined for
   the texture kind: READ the source file (typed fail-early — a missing
   file refuses at the read), COOK it with the honest identity over the
   READ bytes, REGISTER the envelope through the staged/verified/atomic
   publication, ATTACH to the named objects (not just the first-object
   compatibility view), then the JOURNALED SAVE GESTURES (`move_object`
   — the canonical save gesture — and `set_object_rotation`, the second
   value-op family). The matrix authors THREE distinct generated
   textures at odd extents (65×65, 33×33, 45×27 — the G01 fixture class,
   nothing acquired) across TWO created objects, with ONE identity
   SHARED across both objects (the shared material). The DEDUP law is
   pinned on the same rail: re-cooking the same source re-registers the
   SAME envelope identity (`AssetDurability::Reused`, one reference) —
   reimport detection by the store's whole-object hash, never a second
   file.

2. **MISSING ORIGINAL FILES.** The import directory is DELETED after
   authoring (stronger than the ladder's out-of-reach move — the
   originals are GONE). Every fresh-process child asserts the imports
   directory is absent before it opens. The runtime half reads the STORE
   alone: every identity loads byte-identically against the SOURCE oracle
   files (the authored bytes — never re-derived from the store under
   test) and the embedded cook digests.

3. **WHOLE-DOCUMENT EXPECTATIONS.** The matrix's expectations file covers
   EVERY object's recorded references (the compatibility view's
   `asset_references()` is first-object-only by design; the matrix reads
   the real document). The journal round trip + the fresh-process reopen
   preserve identities and canonical ascending order exactly (object
   references compared order-sensitively).

4. **EDITED SHARED MATERIALS.** After the first fresh-process leg:
   reopen; cook a RESPRAY (a distinct generated texture — different
   arithmetic; both the envelope identity and the cook digest asserted
   DISTINCT from the original's); register it as its own new identity;
   attach it to object A only (the journaled append — the one durability
   surface). The NEIGHBOR-ISOLATION law: object B's authored reference
   set survives the edit EXACTLY (captured at authoring, compared after);
   the shared asset file stands verified on disk; the neighbor reloads
   the ORIGINAL shared bytes byte-identically. (The first draft of this
   assertion expected the neighbor to hold ONLY the shared identity — the
   battery caught the wrong expectation against the authored two-reference
   set; the law is authored-set equality, recorded honestly.)

5. **BACKUP RECOVERY.** `backup_campaign` over the closed edited project
   (13 records / 12 content objects at this scale — the journaled
   authoring revisions grow the chain; the single-texture ladder's was
   4/4) → DAMAGE the shared asset file in the live project (the truncate
   — the tamper class) → the store refuses TYPED (`AssetError::Corrupt`,
   evidence preserved, never repaired) → `verify_backup` green BEFORE
   the restore → the damaged project moves out of reach (the write-once
   journal-root binding — the restore rebuilds at the project's OWN
   now-clean path) → `restore_backup` → the shared asset HEALS → a THIRD
   fresh process reloads the edited matrix byte-identically. The damaged
   original stands untouched beside the restored copy.

6. **THE DEVICE LEG (the joined path's render half — lavapipe,
   software-adapter correctness class).**
   `the_joined_path_draws_the_authored_textures_across_recovery` runs
   the same matrix with each fresh child DRAWING the multi-texture scene
   through the experimental per-material policy (B, the direction — the
   default promotion stays owner-gated): one camera-facing quad per
   distinct identity in canonical order, one draw range + material per
   texture. The laws retained from #325's fresh-draw test: validation
   clean (0) at every attach; the non-uniformity oracle (the full-frame
   red span refuses the viewport-clear class); and THE FRESH-DRAW FRAME
   EQUALITY AROUND THE RESTORE — the restored project's frame is
   BYTE-IDENTICAL to the post-edit frame, and the post-edit frame DIFFERS
   from the initial frame (the respray is visible — not a vacuous
   equality). Measured at the lane head (llvmpipe, LLVM 19.1.7, 256
   bits): texture bytes 54,272 (3 textures) → 82,432 (4 textures) over
   the 8,192 floor; samplers 3; staging pool 65,536 B; red range (10,
   203) initial vs (10, 202) edited/restored. The p2 fresh-draw leg
   itself re-runs green beside it (the fresh-child match 262,144 B,
   sha256 `eaef0452…`). All software figures — no performance claim, no
   cross-GPU pixel claim.

7. **THE TEETH PROBES (mutation; restored byte-identical; the production
   file carries ZERO lane bytes after the probes).** Probe A — the
   canonical insert law broken (`partition_point` ordering replaced with
   `insert(0)`): the matrix FAILS (exit 101) and the mutation is caught
   at TWO doors — the document admission itself ("the scene edit is
   invalid: noncanonical collection order in
   postrust/editor-scene/assets/1") and the matrix's own legends.
   Probe B — dedup disabled (the exists/reuse branch never taken): the
   matrix FAILS (exit 101) on the `AssetDurability::Reused` assertion
   (`Published` where `Reused` is the law). `git diff` empty after both
   probes (logs: `teeth-probe-A-canonical-order.log`,
   `teeth-probe-B-dedup.log` in the lane's evidence dir). The residual
   laws (typed corruption refusal, backup/restore family, fresh-process
   machinery) are the #314/#320 RED-proven machinery the matrix consumes,
   not new claims.

8. **THE RATIFICATION RETURN — THE EXACT LAYOUT** (the owner's charter):
   - THE ENVELOPE (`postrust/cook-texture/1` — the CANDIDATE envelope;
     the trailing `1` is the format version):
     `u64 tag length ‖ "postrust/cook-texture/1" ‖ u64 manifest length
     (≤ COOK_MANIFEST_MAX_BYTES) ‖ manifest text ‖ u64 artifact length
     (≤ COOK_ARTIFACT_MAX_BYTES, 64 MiB) ‖ PRCOOK02 artifact LAST`
     (the reader BORROWS: `parse_cook_texture_envelope` returns the
     manifest and artifact as zero-copy slices into the envelope —
     doc-truth reconciliation 2026-12-20, the D2-R lane: this text
     described `split_off`; the D2-STORAGE-REPAIR A2 repair removed
     that re-allocation completely and the borrowed parser is the
     current reader, preserved by the D2-R repair). Measured envelope
     sizes in this matrix: 22,990 / 6,325 / 6,945 B (65×65 / 33×33 /
     45×27). The manifest is self-describing (name, license, source-
     sha256, cook-version, role, extent, levels, artifact-bytes,
     artifact-sha256 — the closed nine-key row table).
   - THE PROJECT DIRECTORY: `store.db` (the content-addressed record
     store), `journal.t1` (+ its flock sidecar — the one durability
     surface), `assets/<identity>` (ONE file per whole-envelope hash;
     staged-verified-atomic publication — the identity name only ever
     holds complete verified bytes), and nothing else.
   - THE RECORDED REFERENCES: the versioned scene records
     `AssetRef { kind: CookedTexture (wire discriminant 2, fail-closed),
     hash = the WHOLE-envelope identity }` per object, canonically
     ascending. THE TWO IDENTITIES NEVER CONFLATED: the whole-envelope
     hash is the store's identity (dedup, reimport detection, the file
     name); the embedded `artifact-sha256` is the runtime's identity
     check inside the hardened reader.
   - THE BACKUP: the FA-11 asset-inclusive set rides envelopes as opaque
     content-addressed bytes; the restore law is the write-once
     journal-root binding (the restore rebuilds at its own logical root).

9. **RISKS TO ALREADY-WRITTEN KIND-2 PROJECTS.** Today the ONLY kind-2
   records in existence are disposable test projects — the live wire is
   absent (grep-proven at COOK-STORAGE-P2; owner-gated). For the record,
   the risks an owner rollout would carry: (a) an OLD build refuses a
   texture-bearing save kind TYPED (fail-closed by design — build
   rollout must sequence); (b) an envelope version change strands `/1`
   references typed at the parse (the domain law) — the recovery is
   re-cook from source, never an automatic migration; (c) backup chains
   carry the envelopes opaquely — a restore from an older backup
   reproduces the `/1` form exactly (no silent rewrite exists on any
   path).

10. **MIGRATION.** None automatic, none possible today (no valuable
    projects; the envelope never shipped; nothing persists outside
    throwaway scratch the test runner removes). The policy is FIXED here
    and returned: a future envelope change BUMPS the domain tag's
    trailing version — `postrust/cook-texture/2` is a NEW DOMAIN, never
    an in-place change of `/1`; old readers refuse the new form typed;
    the v1 re-cook policy (COOK-STORAGE-P2 ruling 7(c)) extends: nothing
    to migrate — regeneration IS the migration (the central invariant:
    identical source bytes + identity → identical artifact → identical
    envelope identity → identical reference).

11. **ROLLBACK.** The envelope surface is additive: removing it touches
    the store's registration surface (no live consumer exists) and the
    kind's read interpretation; kind-2 bytes already published remain
    inert raw bytes (a rollback build reads them raw; the cooked pipeline
    refuses typed, naming the producer — never a reinterpretation). A
    damaged store heals via the backup chain (the recovery leg above is
    the demonstration). No destructive-overwrite path exists on any
    landing (the publication law), so a rollback cannot strand a skilled
    project's bytes: they hash-verify or refuse typed.

12. **THE OWNER-GATED RETURNS (nothing decided by this lane).** The
    envelope specification's ratification (the membership + the
    domain/version law); the new-domain policy for incompatible changes;
    the live wire (the editor's import wired to `register_cooked_texture`
    behind a real gesture); the public compatibility promise (discriminant
    2 as a surface); the valuable-project rollout; the PRCOOK02 layout's
    own ratification (unchanged from phase 1). NO valuable projects, NO
    automatic migrations, NO public format promises — the matrix runs
    entirely on disposable scratch projects removed at each test's end.

**THE COUNTS + GATES (measured at the lane head; the pins are the
orchestrator's per the lease law).** fmt: `cargo fmt --check` exit 0 (the
lane commit carries the fold). clippy ×3 = **0/0/0** — the three
workflow verbatim legs RUN (workspace `--all-targets -- -D warnings`;
slice no-default+sqlite `--all-targets`; slice no-default+presentation
`--lib --bins`). Slice lib (default composition): **724 passed / 0
failed / 3 ignored** (exit 0) — UNMOVED by construction (zero lib bytes
on the lane's diff; the measurement matches the desktop-class Linux
`724/0/3`). Renderer package: **465/0/9 pins UNMOVED** (zero renderer
bytes). The cook_storage binary: pure legs **5 passed / 0 failed / 2
ignored** exit 0 (the pre-matrix 3/0/1 + the matrix parent + the child
no-op + the joined-path device leg); device legs BOTH exit 0 on the pod
lavapipe (software-adapter correctness class). Doc legs ×2: exit 0, zero
warnings at `RUSTDOCFLAGS="-D warnings"` (the FIRST run exposed a LANE
quoting fault — `RUSTDOCFLAGS=-D warnings` unquoted set the flag to a
bare `-D`, which rustdoc consumed as a lint operand; corrected,
re-run, disclosed). docs gate exit 0; dep census exit 0 (**4/4/0/12/18**
— unchanged); register-drift exit 0; count selftest exit 0. **The g1 lease — the workflow's VERBATIM command
pair + its own awk (`set -o pipefail`), measured at the lane head:
1152 passed / 68 ignored / 67 result lines, ZERO failed result lines,
exit 0** — main's pin 1150/67/67 + the matrix's +2 passed / +1 ignored
(PLATFORM-UNIFORM — no platform cfg; the presentation-gated binary rides
the default composition on every OS, so Windows composes 1144 → 1146;
result lines UNMOVED at 67 — cook_storage's established listing absorbs
the new tests without a new binary line; the in-leg run shows the binary
at 7 tests, 5 ok + the 2 device legs ignored — no Vulkan needed in-leg).
Log retained: `a3-evidence/g1-measured-at-a3-head.log` +
`tests-heavy-g1-at-a3-head.log`. The pins and the re-composition are the
ORCHESTRATOR's per the lease law.**
## D3-REPARENT-DIAGNOSTICS — the owner's scale-1,000 falsification + the measured rule return (2026-12-19, lane-recorded on `ee/d3-reparent` off main `3f6d7ff1`; the owner-adopted bigzip handoff's D3 ruling — "Keep live reparent behavior. Add the scale-1,000 parent with child roll 0.00001 rad to diagnostics. … Reject the proposed 0.1–0.3 and ratio guards. Measure saved-form reconstruction at bounds and descendants. Preserve translation tolerance, winding, finite and singular checks, atomic refusal and history. Return a measured rule before enforcement.")

**What this is**: the D3 lane's deliverable — the MEASURED RULE RETURNED
for the owner's ratification BEFORE any enforcement (the owner's explicit
demand; the return IS the deliverable). NO enforcement, NO live threshold,
NO production byte: the entire crates diff is the two batteries inside
`scene.rs`'s `cfg(test)` module (commit `f745eb11`, tree
`2b3b7b3bf0c283020a527ef027deef7b9c8bbe72`; the gate-fix commit
`d5119372` (fmt + the parent-pair argument bundle — mechanical, the
figures re-verified bit-identical at that head); ALL gates below at
`d5119372`); the production reparent
keeps its translation recompute and every existing door (the 1e-3
descendant world-position tolerance, the sign-winding determinant rule,
the singular-parent and non-finite refusals, the atomic refusal, the
history's bit-exact reversal) untouched — their own witnesses green in
the same runs.

**The owner's falsification, reproduced** (the handoff's D3 record digit
by digit; `trsexp_d3_the_owner_scale_1000_witness_falsifies_the_window`):
the scale-1,000 parent (scale (1000, 1, 1)) with the child rolled
0.00001 rad — measured: candidate-local shear **9.999489e-3** (the
construction's own θR = 1e-5 × 1000 = 0.01), orientation component error
**9.9502665e-1** (the reported 0.995), per-axis scale error
**9.048876e0** (the reported 9.05), translation error **0e0** (the
"zero translation error" — exact: S·S⁻¹ = I on the translation path).
The mechanism the battery pins (the analytic derivation, every figure
measured): the candidate local L′ = P_q⁻¹·W carries the roll SHEARED by
the non-uniform scale (the normalized column-dot reads θR = 0.01); the
YXZ Euler extraction reads that shear as a ROLL of ≈ 0.01 rad (the atan2
on the shear-contaminated column-0 y entry); the rebuild re-amplifies
the roll through the parent's 1000× axis — the world's column 1 becomes
(−R·sin ρ, cos ρ) ≈ (−9.9998, 0.99995) where the original world carried
(−θ, 1): the orientation error 9.9998/√(9.9998² + 0.99995²), the scale
error √(9.9998² + 0.99995²) − 1. The window predicate at 0.1 ADMITS
this reparent — the breakage sits BELOW the rejected window's own floor,
at least 100× past the ratified 1e-3 per-axis class.

**The amplification law** (the grid;
`trsexp_d3_the_amplification_grid_bounds_and_descendants`): the world
reconstruction error tracks **x = shear × R** (R = the parent's own axis
ratio), saturating at orientation x/√(1+x²) and scale √(1+x²)−1 —
measured over ratio ∈ {10, 100, 1000} × shear ∈ {1e-4, 1e-3, 1e-2}:
x = 1e-3 → ori 9.9e-4; x = 1e-1 → 9.85e-2; x = 1 → 7.07e-1 (scale
4.14e-1); x = 10 → 9.95e-1 (scale 9.05). At FIXED shear the error grows
with R monotonically (asserted per row) — NO ratio predicate carries
signal; the owner's own cell (R = 1000, shear 0.01) gates the top corner
digit-exact, and the whole construction re-measured at k = 2⁻³⁴ and
2⁴⁰ is BIT-IDENTICAL (shear 9.999489e-3 / ori 9.9502665e-1 / scale
9.048876e0 at every unit) — the breakage is the boundary's own at every
unit; a magnitude predicate of any kind misses it.

**The descendants** (the handoff's item, measured in its strongest
form): the grandchild's world through the rebuilt chord (P_q·rebuilt·G)
against the original (world·G), at BOTH offsets —
- the X-offset grandchild ([0.5,0,0] — reading column 0, the column the
  spurious roll leaves intact): position **0e0** while the linear
  breakage compounds VERBATIM (ori 9.9502665e-1 / scale 9.048876e0 /
  shear 9.9503565e-1 — the child's own figures to the last bit; the
  column-0 law: the spurious roll's sin·s reproduces the original sin θ);
- the Y-offset grandchild ([0,0.5,0] — reading column 1, the BROKEN
  column): position **4.999495e0** — the breakage the translation-only
  door measures as ZERO (the child's own pos 0e0) reaches the
  descendants as MACROSCOPIC displacement (_the radius × the error_);
- the legitimate descendant control (uniform (2,2,2) parent, rotated
  child, translation-only grandchildren at both offsets): the child AND
  both descendants' worlds preserved (pos 0e0, ori 5.9604645e-8).

A rule bounding only the reparented object would miss the Y-cell
entirely — the member set (the production door's own subtree) is
load-bearing.

**The corridor** (the bounds, re-measured through the SAME saved-form
comparison): the DIMENSIONLESS figures (orientation, per-axis absolute
scale, per-pair shear divergence) across every legitimate class at every
unit — uniform (2,2,2) at k = 1, 2⁻³⁴, 2⁴⁰; the quarter-turn; the clean
reflection; the pitch singularities ±π/2 and their 1e-3 neighbours —
worst **1.7881393e-7** (the uniform cells' ori/scale; the singularities
1.7136335e-7 / 1.1920929e-7 / 5.9604645e-8; the quarter-turn and
reflection EXACTLY 0). The mm↔m arm's own FINDING: the ABSOLUTE POSITION
class is NOT units-invariant — at k = 2⁻³⁴ the legitimate reparent reads
5.551115e-17; at unit scale 9.536743e-7; at k = 2⁴⁰ the coordinate
magnitudes (~1.2e13) carry ~ulp(coord) ≈ 1.4e6 into the absolute
position difference (**1.048576e6** measured, pinned to the
(1e5, 1e7) ulp-of-coordinates class) while the dimensionless figures
stay at the noise floor. A future rule's POSITION bound must therefore
be RELATIVE (or scoped to the ratified coordinate class); the
dimensionless trio is the units-invariant law.

**The methodology integrity** (the helper is the recorded methodology,
pinned): the hoisted measurement helper reproduces the recorded figures
BIT-EXACTLY through both recorded panels — the uniform control's
recorded set (pos 9.536743e-7 / ori 1.7881393e-7 / scale 1.7881393e-7 /
shear 3.3350048e-8 — pinned to the ulp) and the (2,1,1)×45° boundary's
recorded figures (ori 2.5989324e-1 / scale 2.5000006e-1 / shear 6e-1 —
pinned to 1e-6). The pins caught one real methodology fork en route: the
tree carries TWO same-frame shear-difference forms — the i2 battery's
max-then-difference (|shear(a) − shear(b)|) and the controls battery's
PER-PAIR max (max_pair |cos_a − cos_b|) — and the recorded control
figures are the PER-PAIR form (the helper's first cut read the
max-then-difference 1.4004932e-8 against the recorded 3.3350048e-8 —
the pin failed, the fork isolated). The D3 helper uses the PER-PAIR
form (the recorded figures' own); both old closures stay untouched in
their batteries. Debug ≡ release on every structural figure (the
determinism law — the two batteries print bit-identical panels in both
profiles; the arithmetic is fixed-order pure f32 + the bit-portable
`sin_cos`/`atan2`/`hypot` pair, no host libm).

**THE MEASURED RULE (returned for the owner's ratification — NOTHING
enforced here)**: for the world-preserving candidate local L′ = P_q⁻¹·W
the matrix-recompute stage derives, BEFORE the op is admitted — typed,
atomic, nothing installed (the existing refusal shape) — decompose L′
through the ACTUAL saved form (the `trs_decompose_to_stored` grammar:
the signed column-norm scales under the determinant-sign winding, the
YXZ-principal Euler pair), rebuild through `local_transform_matrix`,
compose P_q·rebuilt, and compare SAME-FRAME against the original world W
for EVERY member of the affected subtree (the reparented object AND
every descendant — the production door's own member set). Refuse when
any member exceeds:
- **orientation** (normalized-column cell-max) > 1e-3;
- **scale** (per-axis RELATIVE column-norm error) > 1e-3;
- **shear** (per-pair normalized column-dot divergence) > 1e-3;
- **position** — the ratified per-axis class, in RELATIVE form (or
  scoped to the ratified coordinate class; the measured necessity above
  — the absolute class is not units-invariant).

The measured support: the legitimate class reads ≤ **1.7881393e-7**
across every measured legitimate class at every unit (over 3 orders below
the anchor); the broken class reads ≥ **9.85e-2** (the grid's first
unambiguous cells, x ≥ 0.1) with the owner's witness at 9.95e-1 / 9.05
and the (2,1,1)×45° boundary at 2.6e-1 / 2.5e-1 / 6e-1 — the corridor
**[1.79e-7, 9.85e-2]** separates every measured class identically for
ANY anchor inside it; 1e-3 sits inside and introduces NO new number
(the ratified per-axis class's own continuity), admitting only damage ≤
the ratified translation tolerance's harm class (the grid's first
admitted damaged cell: x = 1e-3 → ori 9.9e-4). The descendants' member
set is measured-load-bearing (the Y-cell above).

**The falsified alternatives (all measured, each with its
counterexample — the RETURN's own record):**
- **The fixed 0.1–0.3 shear window** (the proposal the owner rejected —
  now executable): the owner's witness — shear 9.999489e-3 sits BELOW
  the window's own 0.1 floor, yet the world breaks 9.95e-1 / 9.05. The
  window has no safe floor: breakage is continuous in shear × R.
- **The ratio guards**: the legitimate side — mm↔m at ANY k (the
  dimensionless figures identical at 2⁻³⁴ and 2⁴⁰; ratio-2 uniform) —
  a ratio cutoff refuses them; the broken side — the (2,1,1) parent at
  ratio 2 is legitimate under a clean reflection (EXACTLY 0) and broken
  under a 45° child (2.6e-1) — ratio 2 carries opposite signals. The
  amplification law explains both: R multiplies the damage, never
  determines it.
- **Any local-error magnitude threshold**: the uniform control's
  LEGITIMATE local scale error 0.5 and the quarter-turn's LEGITIMATE
  local orientation error 1.0 (the B3 record, unchanged) — a magnitude
  cutoff below those refuses legitimate reparents.
- **The determinant floor**: falsified by the B3 condition table (the
  well-conditioned uniform 0.2, det 0.008, falsely refused; the
  badly-conditioned det-1, condition 1e12, falsely admitted at 1.4e4).
- **The local shear as a predicate at ANY fixed window**: the shear is
  units-invariant but NOT harm-invariant — harm = shear × R (the grid);
  and a legitimate uniform reparent reads local shear 0 while its local
  figures reach 0.5 / 1.0. The local frame tracks neither harm nor
  legitimacy; only the SAME-FRAME WORLD reconstruction through the
  actual stored form separates every measured class.

**The owner-gated next decisions (nothing taken here):** the rule's
ratification (or any anchor inside the measured corridor); the position
bound's shape (relative vs coordinate-scoped absolute — the measured
necessity); the matrix-recompute stage itself (the staged seam this
measurement prepares — the production reparent recomputes the
translation alone today); the shear boundary's product disposition (the
B3 record's open item).

**Gates** (all at the lane head `d5119372`, jobs=4, target
`/tmp/opencode/target-d3`, Linux x86-64 pod; logs
`~/.local/state/opencode/d3-evidence/gates-final/`; the f745eb11 run's two
findings — fmt + the too_many_arguments lint — recorded at
`d3-evidence/gates/` and closed by the fix commit): `cargo fmt --all --
--check` **0**; the three workflow-verbatim clippy legs **0/0/0**
(`--workspace --all-targets` / `-p engine-slice --no-default-features
--features sqlite --all-targets` / `-p engine-slice --no-default-features
--features presentation --lib --bins`, all `-D warnings`); the slice lib
(default) **726/0/3** (the baseline 724/0/3 at `3f6d7ff1` + the 2
platform-uniform witnesses) and the headless sqlite lib **350/0/2** (+2);
the trs family **20/0** debug AND release (the baseline 18 + 2; the
structural figures bit-identical across profiles — the determinism law);
both `RUSTDOCFLAGS=-D warnings` doc legs **0** (the workflow's verbatim
pair); `ci-docs-gate.sh` **0**; `dep-census.sh` **0** (4/4/0/12/18 —
all five green); `register-drift-check.sh` **0**;
`ci-count-gate-selftest.sh` **0** (green at main since the #325 fixup;
the lane adds no binary). The record commit is docs-only; the doc-side
gates re-verified at it.

**Counts** (the lease law — MEASURED with the workflow's verbatim g1
command pair byte-extracted from `engine-ci.yml:2627-2628` (the YAML
indent stripped, the workflow's own pipefail) + its own awk at
`engine-ci.yml:3329-3331`, at the lane head `d5119372`; log
`d3-evidence/gates-final/tests-heavy-g1.log`, both D3 witnesses present
and green inside it): g1 **1152 passed / 67 ignored / 67 result lines,
ZERO FAILED-lines, both cargo legs exit 0** — main's 1150/67/67 pin +
the **+2 platform-uniform** lib witnesses (no cfg gates; default
composition — the Windows pin composes 1144 → 1146 from the same +2;
the per-OS classes are the CI's own). The pin is the ORCHESTRATOR's from
these numbers; the lane moves no pin and touches no workflow. No new
binary: no group-listing movement, the count selftest green unchanged.
## STREET-PRODUCT — the D6 production street: fixed-tick route + collision, the residency ladder + the interface contract, the check expansion (2026-12-20, Lane C, off main 3f6d7ff1)

**The charter** (ANALYSIS.md §2 Lane C, verbatim): C1 the fixed-tick
route + player collision + the interpolation separation; C2 the
independent lot-residency lane (the measured ladder + the all-resident
reference + the renderer-interface contract documented BEFORE any
layer crossing); C3 sign-edit survival after A1 (the full
disposable-data matrix — HELD until the D2-storage lane delivers;
DELIVERED post-A1 in §3); C4
the check expansion (occluding props, door access, adjacent lots;
structured counters by pose/quality; PPMs; timings separate). The
reserved list is untouched throughout: NO purchases, NO codecs, NO new
dependencies, NO binding hardware targets, NO larger district. The
Night Market example stays the presentation-only visual reference (on
the working branch; this lane's production surface is new code beside
it, never inside it). Every timing in this record is labelled
SOFTWARE-DEVICE (the pod's lavapipe: llvmpipe LLVM 19.1.7, Vulkan
1.4.305); no physical-GPU claim is made anywhere.

### 1. C1 — the street play core (`crates/engine-slice/src/app/street_play.rs`, NEW)

The production street's physical surface, pure CPU beside `play.rs`
(E10 headless-safe, no renderer seam — the layering holds; nothing
here touches the renderer or persistence):

- **The layout constants, ONE source of truth**: the physical
  dimensions (frontage, sign band, door, sidewalk, curb, road, pitch,
  lot count) live in the production module; `tests/common/street.rs`
  re-exports them (the frozen demo batteries' figures unmoved —
  module 2/0/1i + scene 4/0/3i re-verified after the refactor). The
  collision world and the rendered geometry are cut from the SAME
  dimensions; the module's drift-gate test pins every value.
- **The recorded route** (`street_route_segments` — the source of
  truth): 1082 ticks — entry approach (the swept stop at lot 2's door
  plane, the curb climbed over the config's 0.15 m step height), the
  recorded STOP, reversal (turn + walk away), departure (turn + walk
  the row east), the recorded TELEPORT (a scripted position write with
  `snap_presentation` — the documented discontinuity discipline, never
  a gliding substitute), return (turn + walk back), ENTRY-RESTORE snap
  (the final authoritative state equals the entry spawn BIT FOR BIT).
  The intent is a pure function of the tick index: cadence-independent
  (per-tick and per-segment executions fingerprint-identical; a third
  independent run reproduces the first).
- **The collision**: five front walls + five sidewalk strips + the
  seven generated PROPS (four lamp posts at the seams/row end, two
  planters, one sandwich board) as colliders — the prop TABLE is the
  single source of truth for BOTH the collision behavior and the
  device battery's generated render geometry. The laws proven: the
  swept stop lands flush at the front plane inside the door's span;
  EVERY prop presents a real walked-into face (four compass approaches
  each, the stop ON the swept face within 5 mm); the no-penetration
  law over every recorded pose of the whole route (no collider
  overlap beyond tolerance, every phase); the curb step-up; the bounds
  clamp (outward velocity zeroed); the documented snap rule for
  positions written outside a tick.
- **The interpolation separation (the E9 law)**: the presentation read
  is PURE (repeated calls agree; the authoritative fingerprint is
  unchanged by reads); the trace is a function of the fixed tick alone;
  `render_alpha` lives in [0,1]; the glide-without-snap is witnessed
  as the failure mode the discipline exists to prevent (the live-path
  test drives a fractional interpolation window deliberately).
- **THE RED WITNESS**: the battery was committed FIRST against the
  absent module (exit 101, `unresolved import
  engine_slice::app::street_play`; retained
  `red-c1-absence.log`) — then the module landed and all 12 pure legs
  went green.

### 2. C2 — the measured lot-residency ladder + the renderer-interface contract

**The product row**: five lots with PER-LOT UNIQUE generated sign
faces (an LCG glyph pass over the swatch base — deterministic,
original) over the shared structure substrate: 12 unique identities,
cooked to REAL PRCOOK02 files (491,900 artifact + 13,805 manifest
bytes across the 40 entries — the demo's own file discipline; the
shared machinery moved to `tests/common/street.rs` so the demo and
the ladder cook through ONE implementation).

**The measured ladder** (device battery; TWO full passes; pass A ==
pass B on every deterministic fact; the printed-never-pinned class —
attach wall-clock, fence-wait deltas, VmHWM — excluded by name per the
E2 law):

| rung | departure | texture bytes | descriptor churn | staging |
|---|---|---|---|---|
| reference (all-resident) | — | 641,792 (floor 8,192) | — | 524,288 pool |
| 1 | lot 2 (unique sign) | releases 126,720 → 515,072 | +32 → churn | delta 0 |
| 2a | lot 1 | releases 126,720 | +24 churn | delta 0 |
| 2b | lot 3 | releases 126,720 | +16 churn | delta 0 |

Every departure goes through the ONLY interface the renderer has today
— whole-program replacement — and the numbers say exactly what the
charter anticipated: the unique lot's bytes ARE released (126,720 =
the sign's footprint; monotone per rung), but EVERY rung RE-UPLOADS
the retained row (the descriptor churn 32→24→16 tracks the shrinking
row; the upload wait and attach wall-clock are software-device
observables, reported per rung). **The ladder IS the measured gap.**

The other laws, all witnessed on the pod:

- **Identical visibility**: at a pose with lot 2 GUARANTEED outside
  the frame (all eight corners behind the camera plane — the
  exclusion rule is conservative in both directions; a straddling box
  is never excluded), the departure state and a fresh all-resident
  reference capture BYTE FOR BYTE.
- **Rapid reverse**: immediate re-admission of the full row restores
  the all-resident overview BYTE FOR BYTE (last-good under fast
  re-admission).
- **Failed replacement**: corrupting lot 2's sign artifact refuses
  TYPED (`DigestMismatch`); the last-good scene still draws the
  overview byte for byte; the heal reloads (the retained digest proves
  the healed artifact is the original).
- Validation 0 throughout; the ladder's facts are deterministic
  (pass-for-pass equality is an assertion, not a hope).

**THE RENDERER-INTERFACE CONTRACT (documented BEFORE any layer
crossing — no renderer byte has moved in this lane; the diff is
engine-slice's new pure module + one `app.rs` module line + tests,
mechanically verifiable).** The charter's departure law — "a single
departure must release the unique lot after safe retirement WITHOUT
rebuilding the entire row" — is NOT what today's interface does: the
retirement machinery itself is sound (fence-waited, last-good, typed
refusal, the staged transaction), but its granularity is the whole
program. The smallest viable contract, with the measured inputs:

- **Option (a) — multi-scene attach**: N simultaneously attached
  scenes with per-scene handles and per-scene retirement. The deep
  hammer: the context's one-scene budget, per-scene corner resources
  and pipeline groups, and the scene-binding-family gate all widen.
  Rejected as disproportionate to the lane's need.
- **Option (b) — partial replacement within one scene (RECOMMENDED,
  not ratified)**: an attach-side seam swapping a SUBSET of draw
  ranges, materials and textures while RETAINING the rest — the
  lots are exactly draw-range + material subsets, and the COOKED
  DIGEST IDENTITY already gives content-addressed sharing (the demo's
  identity form proves byte-identity across generations). The seam's
  shape: a replacement request carrying the retained set's identities;
  the transaction retires only the non-retained generation's unique
  resources after the same fence-waited safe retirement; the failed
  subset keeps the last-good whole (today's law) and the typed refusal
  vocabulary is unchanged.
- **Option (c) — status quo, published**: keep whole-program
  replacement; the ladder's numbers above are the cost model;
  residency waits for a production consumer that demands it.
  (Lightweight-source discipline: a second real consumer is the
  threshold for the abstraction — today the ladder is the first.)

The owner gates the choice; nothing is enforced by this record. The
contract's job before any crossing is done HERE: the measured cost,
the options, the recommendation, and the no-crossing proof.

### 3. C3 — sign-edit survival after A1: DELIVERED (branch `ee/street-c3-signedit`, off the A1-landing main `1794810f`)

The block lifted when PR #328 landed (the A1 validate-before-store
door on main). The preserved reproducer (this section's earlier form)
built against current main as `mod sign_edit_matrix` inside
`tests/render_street_product.rs` (the sqlite-gated half inside the
file's presentation gate — the A3 APPENDED precedent; NO new binaries;
the fresh-process child leg is count-stable like the ladder's).
**ZERO production bytes** — the matrix is test-only; every project it
writes is DISPOSABLE (temp-dir scratch, removed at the leg's end;
nothing frozen into project data).

- **Leg 1 — reopen survival + isolation**: five lot objects, twelve
  unique identities (five generated signs + seven row-shared) through
  the A1 door; every identity reloads byte-exactly from the store
  across close/open; the edit's ONLY recorded effect ANYWHERE is the
  respray's journaled append on the edited lot (the set-difference
  law); the four neighbours' recorded sets are byte-set-unchanged;
  every shared file verifies and reloads its ORIGINAL bytes; the
  edited lot's ORIGINAL identity stands too (the retention floor);
  a FRESH PROCESS reloads every recorded set and every identity from
  the store alone (the A3 child pattern). The dedup law re-verified
  with the envelope truth: re-cooking the SAME source under the SAME
  identity returns `Reused` — and a DIFFERENT source-name row is a
  different envelope BY CONSTRUCTION (the manifest names ride the
  content hash).
- **Leg 2 — the undo/redo walk, the structural truth PINNED**:
  a durable attachment is a journaled REVISION, never an op-stack
  entry (`EditOp` carries only `MoveObject`; the recovered tail's
  decoder expresses `Move/Rotate/Scale/Reparent/Create/Remove` — no
  attach step exists). In-session: the authored move mints op-depth 1,
  the forty attachments mint none. Across reopen the journal tail
  restores (the op-stack dies at close); `undo` steps the authored
  move and the sign edit SURVIVES; `redo` re-applies through the
  branch the undo offers; the post-walk head — carrying the durable
  edit — is the reopened truth; `can_redo` is honestly empty after
  reopen (redo is the in-session branch; the head, not a stack, is
  the durable record). Real rollback therefore belongs to
  backup/restore — leg 3 proves it in BOTH directions: the post-edit
  backup restores the edit into the (emptied) own path with the
  post-backup edit DISCARDED; the pre-edit backup restores the
  authored record EXACTLY — the edit ABSENT. The restore-shape law
  re-verified at the door: the journal-root binding is WRITE-ONCE with
  an ABSOLUTE location — a restore lands at the project's own path
  (the live project moves out of reach, evidence preserved), never a
  new authoritative root.
- **Leg 4 — the unloaded lot**: lot 4's art is NEVER READ in the
  editing session; the respray registers, attaches and survives
  reopen with zero loads (the store never requires the lot resident),
  and the device leg witnesses it rendering when the lot is seen.
- **The device leg (lavapipe, software-device)**: every bound texture
  comes from `read_cooked_texture` — the pixels prove the STORE's
  truth, never the authoring RAM. The edit-pair diff: **425 changed
  pixels, 210 on lot 2's sign set, 215 on lot 4's, ZERO outside the
  dilated band sets** (the containment law — neighbours and shared
  surfaces byte-identical, 1-px boundary allowance only); the three
  neighbour lots' sign pixels are BYTE-IDENTICAL across the edit
  (identity AND pixels); the close-pose pair on the never-loaded lot
  is contained to its band with the respray witnessed; the
  backed-up-then-restored project draws **BYTE-IDENTICAL pixels** to
  the edited one (their PPM digests are one digest: `916bf1a0…`);
  validation 0; captures 6–24 ms (llvmpipe — software timings).
  **The containment-set law learned at the door**: the C4 sampler's
  8 px frame-ring margin (`sign_pixels`) is right for legibility
  sampling but is a HOLE in a containment claim — the sign quad
  legitimately hits the ring and the respray legitimately shows
  there; the matrix uses the FULL-frame band set (`band_pixels`) and
  the containment stands exactly.
- **The frozen record**: the C2 ladder and C4 check legs re-verified
  IDENTICAL at this head (261 changed / 7 on the sign band; ladder
  pass A == pass B on the 20 facts) — the matrix changes nothing
  outside its own module.

### 3a. C3 — the earlier hold (historical, superseded by §3 above)

The charter sequences C3 behind the D2-storage lane's A1 delivery.
A1 HAS been delivered and is ON REVIEW as PR #328 (`ee/d2-storage` @
`7bba86b9`, push head `83552a02`, off main `3f6d7ff1` —
`register_cooked_texture` validates the envelope BEFORE the store is
touched; six refusal classes tested; every refusal carries the
preservation rule) but is NOT yet on main, and the C3 matrix
exercises the registration path inside that tree. The reproducer is
preserved here per the handoff's own law (a pending decision never
stops the other items): the full disposable-data matrix — one sign
edit survives reopen; neighbours and shared assets verified by
identity AND pixels; undo, redo, backup, clean restore, an unloaded
lot; disposable data only; never freeze new project data. The
orchestrator sequences: either PR #328 lands on main first (this lane
takes main and runs C3 against it) or a disposable composition of
this head + the D2 branch is directed for the C3 run. The matrix spec
above IS the reproducer.

### 4. C4 — the check expansion (device battery on the pod lavapipe)

- **Occluding props**: the seven props drawn FROM the collision
  table's own extents (generated swatch textures, odd extents, the
  chain law). At the seam witness pose (near-perpendicular to the
  x = 12 seam from 25 m): **261 pixels change, 7 of them ON lot 2's
  sign band** — the seam lamp occludes the sign itself; every changed
  pixel lies inside a prop's projected bounding box (the props explain
  EVERY pixel — the bbox law); legibility holds on 4 lots under the
  SERVED-CHAIN ENVELOPE law (at distance the renderer serves the mip
  chain, not level 0 — the house LOD law: distance is an envelope
  claim with a documented 16/255 tolerance, never a pixel-exact one;
  the exact oracle is reserved for the close poses).
- **Door access**: lot 1's door visible from its street pose, the
  EXACT level-0 oracle (1.3 m — close-pose law) within tolerance.
- **Adjacent visible lots**: at the adjacent pose, lots 1 and 3 each
  show ≥ 20 sign pixels and serve their chain envelopes (the visible
  neighbours are checked, not assumed).
- **Own-lot sign close**: lot 2's product-sign oracle at 1.2 m — the
  demo's close-pose law on the product row (exact, ≤ 2).
- **Structured counters BY POSE and BY QUALITY** (the machine-readable
  result line carries both groupings: pose = close/door/adjacent/
  occlusion; quality = tolerance2/envelope/bbox-law/diff-witness),
  **PPM captures** (P6, the desktop-viewable form — five captures in
  the evidence dir), **timings SEPARATE from validation** (a
  capture-free loop; CPU p50 3.66 ms / p99 5.75 ms, GPU p50 2.49 ms /
  p99 14.80 ms — SOFTWARE-DEVICE, debug build). Validation 0.

### 5. The gates, the counts, the evidence (the delivery head)

- **The gates** (all measured at the delivery head, the rebased tree
  off main `3f6d7ff1`; the E10 split committed as the final code
  commit): fmt 0; clippy ×3 workflow-verbatim legs + the workspace
  all-targets leg 0/0/0/0 (the #307 lesson — every leg run by this
  lane); the THREE feature compositions verified (default /
  sqlite-headless / presentation-only): the pure battery
  (`tests/street_product.rs`) runs under ALL THREE — the E10
  discipline satisfied by the split (the device battery
  `tests/render_street_product.rs` carries
  `#![cfg(feature = "presentation")]`; the headless build of it is
  EMPTY — the demo battery's own pattern; the no-sqlite inline `app`
  fallback in `lib.rs` exposes `street_play` beside `play`, the pure
  core's precedent). The merged demo batteries green at the rebased
  tree (module 2/0/1i + scene 4/0/3i pure; scene 3/0 device); the
  device legs green on the pod lavapipe AT THE DELIVERY TREE (figures
  identical to the pre-rebase runs: ladder pass A == pass B on the 20
  facts, checks 1/1, validation 0); the Night Market visual reference
  ALIVE on the composed head (`--check` exit 0 — "validation complete,
  wet return identical", 16,140 triangles, 27,269 brightened, font
  cells 320/256/256/256/320 min_ink 227 — the #325 record's class
  exact); dep census 4/4/0/12/18; register drift 0; docs gate 0; the
  count selftest exit 1 = EXACTLY the standing unlisted-binary class
  (the two new binaries: "NO heavy group lists render_street_product,
  street_product" + the 91-vs-89 enumeration consequence — the
  orchestrator's listing + pin at the hop, the E5 precedent,
  disclosed).
- **The counts** (the lease law — measured, relayed): slice lib
  724/0/3 at base `5e287380` (RE-MEASURED by this lane in a scratch
  worktree — the platform-class figure; Windows 722 per the per-OS pin
  law) → 729/0/3 at this head (+5 platform-uniform `street_play`
  module tests, no cfg). **g1 VERBATIM pair + the workflow's own awk
  at this head: 1155 passed / 67 ignored / 67 result lines, zero
  FAILED, exit 0** = main `3f6d7ff1`'s 1150/67/67 + this lane's +5
  lib tests (the unlisted binaries add nothing to g1 — the E5
  precedent). The projection at the orchestrator's listing hop (the
  two new binaries join the list): 1167/69/69 Linux (street_product
  +12p/0i/1 line; render_street_product +0p/2i/1 line); Win +5
  platform-uniform — the pins the orchestrator's per the lease law.
- **The evidence**: `/tmp/opencode/c-evidence/` — the baseline logs
  (pure + device at base), `red-c1-absence.log`, the C2/C4 device run
  logs (pre-rebase + delivery tree), the result JSONs, the five PPMs,
  the post-departure captures, the clippy + selftest + g1 logs (PVC
  copy at delivery). Every figure in this record traces to a retained
  log or a re-derivation from the battery's own print.
- **The boundary laws** (mechanically verifiable): ZERO renderer
  bytes (the diff is engine-slice's new pure module + TWO shared-file
  lines — `app.rs`'s module line and `lib.rs`'s no-sqlite fallback
  exposure — + the test files + these records); the sampler default
  UNFLIPPED (every attach explicit `PerMaterialSamplers` — the D1 held
  candidate untouched); nothing persists (every cook write is the
  run-local temp set, removed on drop; no project data touched); the
  frozen demo batteries byte-unmoved; the Night Market example
  untouched (its visual-reference run on this head is a witness, not a
  change).

### 5a. C3 delivery — the gates, the counts (branch `ee/street-c3-signedit`, off the A1-landing main `1794810f`)

- **The gates at the C3 head** (every leg run by this lane;
  stagger-probed — a foreign heavy leg was live at dispatch and the
  first compile deferred): fmt 0; the THREE workflow-verbatim clippy
  legs 0/0/0 (workspace `--all-targets`; slice `--no-default-features
  --features sqlite --all-targets`; slice `--no-default-features
  --features presentation --lib --bins`); the three feature
  compositions green — `street_product` 12/0 under ALL THREE (E10
  holds unchanged), `render_street_product` 5 passed / 3 ignored
  default, EMPTY (0/0/0) sqlite-headless, 0/0/2i presentation-only
  (the C3 module is the sqlite-gated half inside the presentation
  gate — the `cook_storage.rs` shape); the frozen batteries identical
  (module 2/0/1i, scene 4/0/3i, the device legs 261/7 + ladder pass A
  == pass B at this head); dep census 4/4/0/12/18; register drift 0;
  docs gate 0; the count selftest ALL CASES GREEN (exit 0 — the two
  binaries were listed at the #329 hop; C3 adds tests to a LISTED
  binary: the partition controls stand, no re-hop listing owed).
- **The counts** (the lease law): slice lib **733/0/3 measured at
  this head AND unchanged through the branch — the diff is test-only,
  zero lib bytes** (the 729 figure of the #329 era moved at the
  #326/#327/#328 landings — the current truth, measured here). **g1
  VERBATIM pair + the workflow's own awk: 1178 passed / 71 ignored /
  69 result lines, ZERO FAILED, exit 0** = main `1794810f`'s
  measured 1173/70/69 + this branch's +5 passed / +1 ignored / +0
  result lines (the four matrix legs + the count-stable child; the
  device leg ignored) — the projection predicted before the run and
  confirmed exactly; the Windows-class delta is the standing −6 (the
  contributions are platform-uniform: zero platform cfgs; the CI
  windows leg verifies empirically). The per-OS pins move
  1173→1178 / 1167→1172 / 70→71 / 69 UNMOVED at the orchestrator's
  hop, per the lease law (the measurement governs; the raw log is
  retained).
- **The evidence**: `/tmp/opencode/c-evidence/c3-*` (compile, pure
  runs 1–3 with the three production-truth lessons' failure
  witnesses, the device runs incl. the containment diagnostic, the
  compositions log, the clippy trio, census, drift, docs, selftest,
  the g1 raw log + the verbatim pair + the awk; PVC copy
  `~/.local/state/opencode/c-evidence/`). The matrix itself is the
  durable record of every figure — each number above traces to a
  retained log or to a battery print.

## D2-STORAGE-REPAIR — bigzip A1 publication bypass + A2 memory bound: validate-before-store + the zero-copy envelope parse (2026-12-19, Lane D2, recorded on ee/d2-storage; the #328 re-hop + orchestrator records fold at the hop)

The owner-authorized repair scope under the D2 ruling (ANALYSIS.md §2 lanes A1+A2 + DESKTOP-HANDOFF §A): **the envelope-format ratification REMAINS THE OWNER'S GATE — this record enforces nothing beyond the authorized scope, and no acceptance surface is widened**. (The fold itself = the review's LOW-1: a production-surface landing carrying its records — the rationale previously lived only in the commit messages + the PR body; this entry + the register row are the fold, orchestrator-carried at the re-hop per the verdict's delegation.)

**A1 — the publication bypass closed at the registration boundary.** `register_cooked_texture` validates the envelope BEFORE the store is touched (the ordering re-verified by the review child's own source read + the lead's spot-check). The six charter refusal classes tested WITH MEASURED PRESERVATION (0 store files per refusal + the honest control accepted): changed payload, one-byte artifact, mismatched pair, over-ceiling manifest (the envelope builder-bound pre-Encoder 4452>4096), extent mismatch (65×65→2×1 — the extent validator owns the unique acceptance witness), missing-name (the fields validator fires first). New validators: `validate_cook_manifest_fields` (all nine fields — the set == writer == parser EXACT) + `validate_manifest_extent` (the manifest↔artifact cross-check). ZERO new constants/rules (all pre-existing: PRCOOK02/V2/72/24/64MiB/4096/16384). Mutation teeth: P1 (block off → 2 witnesses RED — the bypass resurrects) + P4 (extent off → class 5 ACCEPTED — the validator LOAD-BEARING), restorations blob-hash-verified; P5/P3 stay GREEN (the defense-in-depth — the LOW-2 witness-precision note). **THE BYPASS AT BASE DEMONSTRATED**: the W1 lying-extent envelope REGISTERED + stored + read-ACCEPTED at base (the base gap broader than unusable-at-read — no manifest↔artifact cross-check existed before this work) → refuses typed at head. **THE ACCEPTANCE TIGHTENING RECORDED**: the lying envelope that registered AND read (a positive acceptance at base) is a typed refusal at head — the envelope FORMAT itself is unchanged (the PRCOOK02 domain intact; no automatic migration — nothing to migrate: validation-only).

**A2 — the memory bound enforced.** `parse_cook_texture_envelope` takes `&[u8]` and returns `CookedTextureEnvelope<'a>` with zero-copy slices (`artifact: &'a [u8]` + `manifest: &'a str`); the `split_off` 22,370,338 B re-allocation at 2048² is REMOVED COMPLETELY (grep-clean); `load_cooked_artifact_bytes` takes `&[u8]`; `cook_texture_envelope` returns Result with the checked aggregate bound before allocation. Teeth: P2 (copy reintroduced → the pointer-containment assertion RED — genuine). Measurements: the base-vs-head A/B at the parse boundary (fresh processes, hollow envelope): VmHWM base 26,112→49,152 KiB (+23,040 = split_off the window's SOLE allocation — the retained 22,370,338 B class reproduced) vs head 26,112→27,648 KiB (+1,536; slice-inside-buffer true) — **93% collapse from identical starts**; the battery 64²/256²/1024²/2048²: the 2048² artifact **22,369,980 B CHARTER-EXACT** (72+288+22,369,620; base 16,777,216; chain 12; envelope 22,370,385 — digit-exact vs the 7bba86b9 record); parse+load 3672 ms lane / 1375 ms child re-run (pod-class variance, disclosed, printed-never-gated); the W2 window HWM-masked → W3 the sharp instrument.

**Review record.** Child ses_rev_pr328 (own clone /tmp/opencode/rev-pr328, jobs=4, foreground-only, anon-prechecked every leg, READ-ONLY held, zero GitHub writes): **APPROVE — ZERO BLOCKER/HIGH/MEDIUM; 2 LOW + 3 INFO, all record/evidence-side; THE CHARTER QUESTION answered YES at source AND in runs** (every item re-derived). The lead's spot-checks 1-5 (the ordering at source; the child's row; the trail incl. base-bypass-probe.log; the CI re-tally 28/28; the fixed-/tmp-scratch contention recurrence = the SECOND evidence of the coordination lesson — the re-hop-sequencing/scratch-namespace discipline). Records notes: no raw battery log retained anywhere (the pr302/pr307 class, confirmed by exhaustive search — the figures trace via the commit records + the child's re-runs); "22,369,960" matches NO record — **22,369,980 is THE record figure** (this record's arithmetic + HANDOFF + ANALYSIS + the child's derivation); 4,440 = the HANDOFF record (the fixture builds 4,452). The renderer-PKG watch RESOLVED (465/0/1/9 holds). The owner-boundary UNTOUCHED (zero hub/timeline contact in app/ — the captures precede the wiring; NO L6(b)/(c) asset cap — the 80 MiB rung admits, ladder-tested; zero D1/D2/D3/D6/D8/D9 file contact — the 10-file-set proof).

**The re-hop + composition record (the orchestrator).** The composed branch onto main 45b33fbf (the a3 matrix + the d3 battery + the street product in-tree — #326/#327/#329 landed): the conflicts EXACTLY the review probe's prediction (TWO control-plane files, both-keeps resolved; cook_storage.rs textually auto-merged clean). **THE COMPOSED FULL-SURFACE COMPILE CHECK (every one of the 91 test targets + lib/bins under the g1 feature set): 93 executables, zero errors, ZERO ADAPTATIONS — the predicted A3-matrix API hazard was THEORETICAL for the actual call-set** (the matrix drives `register_cooked_texture` — its signature unchanged, behavior-only; every changed-signature call-site was adapted in-lane at delivery). The recorded one-writer exception for the adaptation is **UNUSED** — compiler truth over predicted hazard, disclosed as such. The composed g1 measurement (the verbatim pair from the listed tree; wall 149s on the warm target AFTER the 88s fresh-target full-surface compile — the sccache production evidence: the deps+lib class cache-restored, the test binaries compiled live): **1173/70/69, FAILED 0, chain exit 0** (the scaffold prediction confirmed exactly — the RUN is the pin source per the lease law). The pins + mirrors from the measurement: g1 1171→1173 / Win 1165→1167 (the standing −6 census delta PRESERVED — 1173−1167=6; the CI windows leg empirical — t01) / ignored 70 + results 69 UNMOVED; the selftest heavy sums 1534→1536 (91/103 unmoved) in the SAME commit. **THE DOC-TRUTH CORRECTION rides this hop**: the street hop's heavy_sum_p line carried a text chimera (-eq 1534 with the stale 1517 note/failed strings — cosmetic, CIgreen because the selftest validates structure-not-text; corrected to match). **LOW-2 CARRIED**: only the extent validator owns a unique acceptance witness (P5/P3 defense-in-depth GREEN); the recommended discriminating inputs for a future seam = the partial manifest with the extent intact + the over-ceiling artifact at this boundary. Counts: slice lib 724→726 (+2 cfg(test) witnesses, platform-uniform); renderer lib 383/0/1 UNMOVED + the PKG 465/0/1/9 holds; cook_storage 3/0/1; the trio/bins unmoved. Gates at the lane head (child + lane): fmt 0, clippy ×3 verbatim 0/0/0, doc ×2 0, docs-gate/census (4/4/0/12/18)/drift/selftest 0; CI 28/28 at 83552a02 (the lead's re-tally).
## RB-D4D5-REPLAY-RELIABILITY — the adopted D4+D5 landings: the 16 MiB ceiling, the streaming digests, the exact spellings + aliases, the shared read-only session + the batch door, the timeline controller's laws, and the keyboard door on the one verdict path (2026-12-20, lane-recorded on `ee/replay-reliability` off main `5e287380`; the bigzip handoff's OWNER-ADOPTED D4+D5 rulings — ANALYSIS.md §2 Lane B's charter verbatim; the C4/L5L6 proposal + the C2 design/state this lane converts)

**The charter** (ANALYSIS.md §2, Lane B, verbatim): B1 the 16 MiB
ceiling writer+reader (with the acceptance-change record); B2 the
streaming digests (bit-identical, no acceptance change); B3 the exact
spellings + alias preservation + ambiguity detection + bounded
enumeration (the duplicate-tick ruling); B4 the shared read-only
ReplaySession + the batch CLI (admit a coherent immutable generation
or explicitly invalidate on change); B5 the timeline controller fixes
(the 90/91/120/121 laws, out-of-range/u64::MAX before layout, length
from the report, cancellation/late-completion/direction changes/zero
package writes); B6 the CLI + keyboard timeline on the one verdict
path (requested/displayed/verified distinguished; readable markers,
focus, cancellation, progress, precise refusal text; fixed-size
captures + machine-checkable state).

**The RED-first chain** (the #321 precedent): `1b02fe02` lands the
eleven candidate controls FIRST — exit 101, 3 passed / 11 failed,
single-threaded, the log retained (`rb-evidence/red-candidates-at-
5e287380.log`): B1's two (the record-sized 16,790,733-B
whitespace-expanded report ADMITTED, peak 16,875,392 B; the
one-over read unbounded, peak 16,800,452 B); B2's (the 8 MiB asset
held whole, peak 8,420,517 B) beside the GREEN API proof (the
incremental SHA-256's chunked feed bit-identical at every size — the
landing rides on an equivalence proven BEFORE the path switched); B3's
four (the reset DELETING the alias forms; the listing carrying tick 7
twice; the 65-owned flood answering silently; the alias-only directory
ESCAPING an io NotFound past the verdict door); B4's defect witness
(GREEN at base — the asset-swap pair: cached success beside fresh exit
5, documented before the close); B5's four (current-90 hiding failure
91 in the shared cell; the 120 window advancing to 120; the 121
failure overwriting divergence 91; `u64::MAX` overflowing the layout
arithmetic at replay_checkpoint.rs:2857 — the exact pre-layout
refusal's target). Each candidate converts to its final
current-truth assertion by its item's landing (the conversion audit
below; zero lost teeth).

**B1 — the 16 MiB report ceiling (the D4 ruling's L5(a), adopted as
proposed).** `REPORT_MAX_BYTES` + `SchemaRefusal::ReportOverCeiling`
(additive; exit 3, the Schema family); `read_report_bounded` — the
ratified checkpoint item-7 ONE-HANDLE shape at the report door (the
handle's own metadata decides the fast refusal BEFORE any content;
the read capped at the ceiling plus exactly one overflow byte —
growth under the handle refused at the observed length; growth-only-
by-arrived-bytes; the UTF-8/InvalidData class preserved);
`write_report_bounded` — the writer never composes past the ceiling
(typed InvalidData BEFORE the destination is opened).

**THE ACCEPTANCE-CHANGE RECORD (the ruling's clause — recorded, never
silent):** a VALID 16,790,733-byte whitespace-expanded report passed
before this ceiling (the desktop's passing-before figure; synthesized
at the record's own size by the battery — zero-padded tick numbers,
the `u64::from_str`-admitted padding the rows keep semantically
identical) and now refuses TYPED at the ceiling, naming `len` and
`max`. The ceiling sits ~2× above the control plane's largest
session-class artifact (4.26 MB) and ~1,200× the canonical record's
13,540 B. The matrix witnesses the full edge set: EXACT edge (16 MiB
admits) / one over (refuses) / the record's size (refuses) / many
short lines (100,000-row reports unaffected — the ceiling counts
BYTES, not lines) / typed errors / error PRIORITY (the stat decides
before any content: an over-ceiling malformed-pad and an over-ceiling
non-UTF-8 report both refuse the CEILING class — the content classes
never fire for unread content). The parser indexing measured
separately from the read (the ruling's clause; print-only). The
failure-class floor stays green class-for-class (missing/io,
malformed lines, the M1 count guard, non-UTF-8 under the ceiling).

**B2 — the streaming asset digests (L6(a), adopted: bit-identical, NO
acceptance change, no cap).** `stream_asset_digest` feeds the
engine's hand-rolled incremental API (`engine_core::sha256::Sha256` —
the EXISTING incremental API the handoff names; zero engine-core
change, zero new dependency) in 64 KiB chunks: the digest VALUE is
bit-identical to the whole-file form at every size (the identity
battery pins it, chunk boundaries included); the whole-file RESIDENCY
is removed (the 8 MiB rung's measured peak drops from 8,420,517 B to
the chunk + report + parse footprint — the census harness's
`measure_peak`, asserted; VmHWM printed never pinned, the E2 law);
every error class maps exactly as before (NotFound → `Missing`; every
other failure → `Unreadable`); existing admissible sizes stay — the
80 MiB rung still ADMITS (the ruling DEFERS additional caps; L6(b)/(c)
return for their own owner decision). The whole-file coverage teeth
(the flipped LAST byte of an 8 MiB asset) re-proven through the
streaming path.

**B3 — exact spellings + aliases + ambiguity + bounded enumeration
(the D4 ruling; resolves the inventory's duplicate-tick sub-item).**
`checkpoint_tick_of` is the WRITER'S EXACT SPELLING predicate only
(canonical decimal: ASCII digits, no leading zeros except the bare
`0`, no sign) — discovery, seek, and cleanup share it;
loose_checkpoint_tick is the ambiguity scan's surface alone. The
listing carries a tick ONCE; the reset deletes owned exact spellings
only — the alias forms (`checkpoint-+90.bin`, `checkpoint-0090.bin`)
are PRESERVED, never deleted (the finding-C law extended).
`inspect_checkpoint_dir` — ONE walk at the decision doors: the
owned-name flood bound (`CHECKPOINT_OWNED_BOUND` = 64, 12× retention —
the proposal's dir(b)) refused typed BEFORE any sort (a hostile flood
cannot force the sort surface); the duplicate-tick ambiguity (two
names loose-parsing to one tick — owned+alias or alias+alias) DETECTED
typed, never silently resolved (the sorted claiming files ride the
refusal). The common case costs one O(n) pass, no sort; the foreign
walk stays O(entries) (dir(a), documented — the OS contract). The
at/over matrix: 5+59 owned walkable vs 5+60 typed `OwnedFlood`. The
listing ladder's pre-ruling duplicate pin ([7,7] observed) moves to
the ruling's resolution ([7] + the doors' typed enforcement) — a ruled
pin move with rationale, not a weakening (the enforcement rides the
`the_ambiguous_directory…` witness).

**B4 — the shared read-only ReplaySession + the batch CLI (the D5
ruling; the C2 design §7.1's seam converted).** `ReplaySession::open`
— ONE admission per open (the ceiling-bounded report read, the
streaming asset digests, the bounded ambiguity-checked listing, every
owned checkpoint's bytes held through the door's own one-handle read —
`read_checkpoint_file` factored out of `seek_anchor` so both doors
read the file the same way); `seek`/`seek_cancellable` over the HELD
generation with ZERO filesystem contact; `generation_hex` exposes the
identity (the deterministic digest over the admitted state — the
report's fields in fixed Encoder order, f32/i8 as bits, every held
boundary's state ascending; two opens of the same package share it —
the cross-process determinism witness). `seek_core` extracted from
`verify_seek` — THE ONE VERDICT PATH: the anchor validation + forward
replay drive BOTH doors, so the agent door and any session answer byte
for byte (the anti-drift pins: all 210 targets + the refused targets
+ the doctored-anchor Execution path, verdict-equality asserted).
Door-parity laws: a checkpoint read failure DEFERS to the anchor (the
door only touches a checkpoint when a seek anchors on it — typed
refusals replay as the same verdict, io classes as the same error;
a boundary no seek anchors on never fails the open); the directory-
standing-for-a-file case is caught by the L2 fast refusal (verdict
parity, stronger than an io escape). The cancellation hook rides the
core (request door + per replay batch; a cancelled in-flight seek
yields NO verdict — never a partial Match); late completions discarded
by the request generation.

**THE SESSION-ARM TRADE (recorded, the ruling's "or"):** the coherent
IMMUTABLE GENERATION arm is taken — all data sources ride the same
open; no generation mixing is possible; the identity is exposed. The
invalidation arm (detect a post-open change) would require re-reading
the sources per seek — exactly the repeated work the session exists to
remove (C2 §6: the admission share is ~99.8% of a seek at a 32 MiB
asset; 2.07 s → ms class). The asset-swap case the ruling names is
CLOSED under this arm: the session's answers are attributed to the
exposed generation (witnessed: the swap leaves the held answers
standing with the identity unchanged; a fresh open AND the fresh door
report the disk's CURRENT generation — exit 5; the disk-gone witness
pins zero contact); a session disagreeing with a fresh door means the
package changed — reconcile by re-opening, the identity making the
discrepancy checkable. The held bytes' bound composes from the
ratified ceilings (owned ≤ 64 × the boundary-consistent L2 ceiling,
every boundary ≤ the report's tick count, itself ≤ the 16 MiB report
ceiling's line bound — worst case ≈ 490 MB hostile at the composed
bounds; the canonical package ≈ 29 KB; flat in the directory's
population).

**B5 — the timeline controller's laws (the ruling's item 5; the new
`timeline.rs` module — the C2 design's controller in production form,
over the session).** THE LAWS, each witnessed: length from the REPORT
(the session's report-derived total — the prototype's `TOTAL_TICKS`
constant gone by construction; a synthetic 45-tick package witnesses
it); current-90 must not hide a failure at 91 in the same cell (the
divergence marker paints LAST and DOMINATES — the design's
"divergence dominates" trade, the position carried by the
machine-checkable state); a matching window at 120 cannot advance
verified progress through known failure 91 (Match advances displayed
+ verified only to the pinned divergence's boundary); a later failure
at 121 RETAINS 91 (the earliest divergence never overwritten);
out-of-range and `u64::MAX` refuse BEFORE layout (the request-door
gate validates against the report's own range with precise refusal
text — no arithmetic ever runs on a rejected request; the prototype's
`u64::MAX` overflow panic — witnessed RED at replay_checkpoint.rs:2857
— gone by construction); in-flight cancellation (the session's
cancellable seek, the hook at the request door + per replay batch — a
cancelled seek yields NO verdict, the position stands; the mid-replay
threshold form witnessed at the session, the flag form at the
controller); late completions discarded by the request generation
(structural — the async hub wiring arrives with the live-UI
integration); rapid direction changes coalesce to the last; zero
package writes (the scrubbing law pinned byte-for-byte through the
controller — the whole-tree digest before/after a full 210-target
scrub + the refused targets).

**B6 — the CLI + keyboard door on the one verdict path (the ruling's
item 6).** `--replay-timeline <package-dir>`: the key script from
stdin (`fwd`/`back`/`marker`/`home`/`end`/`esc`/`goto <tick>`), the
ONE session opened (the generation identity printed once), every press
answer with the MACHINE-CHECKABLE state line (`requested=` /
`displayed=` / `verified=` / `divergence=` / `verdict=` / `refusal=` —
the three tick notions DISTINGUISHED: the StepBack witness shows
displayed 209 vs verified 210) + the FIXED-WIDTH strip (71 chars —
the fixed-size capture law); readable markers (the opened line + the
strip cells); focus (`c`); cancellation (`esc` + the in-flight flag);
progress (the verified frontier); precise refusal text (pre-layout
goto refusals + the door's unknown-key refusal); non-Match verdicts'
lines ride below (the divergence/refusal detail). `--replay-batch
<dir> <tick>...` (B4's door): one admission, the identity once, every
target over the held generation, exit = the first non-zero among the
seeks'. The synchronous per-press execution model: a pending request
does not survive a keypress (Esc after an executed seek is an honest
no-op — the PENDING-cancel law is pinned at the controller's lib
battery: press Goto + press Cancel + run → position standing).
**SCOPE NOTE:** the live editor-hub wiring (C2 §7.3 — the hub's key
routing + the rendered strip) remains the FUTURE integration the design
describes; the captures + machine-checkable state are for the desktop
review that precedes it (the ruling's own sequence: session+CLI first,
then the keyboard timeline wired to the one verdict path — the hub
wiring rides the owner's review of these captures).

**The C2 prototype conversion** (cleanliness: the disposable spec
becomes the production type): `TimelineMockup` + `cached_seek` + the
test-local `TimelineKey` REMOVED from replay_checkpoint.rs; the three
C2 batteries carried onto the production surface (the interaction
script → timeline.rs's whole-script witness with equal-or-stronger
assertions; the scrubbing law → the session door, the measurement
kept; the first-divergence marker → the controller, doctoring before
the open per the generation law). The b5 candidates' successors live
in timeline.rs (equal-or-stronger assertions — the conversion audit:
no witness lost; the RED log retains the pre-landing shapes).

**Docs truthed:** L5L6-REPLAY-PACKAGE-LIMITS.md (the adoption note —
L5(a)/L6(a)/dir(b) ADOPTED + implemented; the duplicate-tick
sub-item RESOLVED; §4's post-ratification header truthed);
C2-REPLAY-TIMELINE.md (the adoption note — §7.1's seam ADOPTED; the
owner-gated list discharged for the session, the CLI batch form, and
the keyboard timeline; the hub wiring the future integration).

**The count lease** (measured at the lane head, for the orchestrator's
pins at the hop): slice lib 724 → **751/0/3** (+27, platform-uniform —
the timeline module +9, the B1/B2/B3/B4 batteries +18 net of the four
converted candidates and the three C2 conversions; zero cfg gates, no
new binaries — replay_seek.rs is the listed binary extended +5);
bins 22 → **25** (+3 parse/vocabulary tests); the replay trio 5/12/14
→ **5/17/14** (replay_seek +5: the batch door ×3 + the timeline door
×2). g1 re-composes per the lease law at the rebase hop.

**Gates at the lane head** (`030bcd18`): fmt clean; clippy ×3 = 0/0/0
(the workflow's three verbatim legs); slice lib 751/0/3 + bins 25 +
the trio green; headless no-default check clean; the full gate set
(doc legs, docs gate, dep census, register drift, count selftest, g1
verbatim) re-run at the final head after the rebase onto `3f6d7ff1`.

## D3REC-SCOPED-RECONSTRUCTION — the isolated saved-form trial + the independent comparator + the false-refusal census (2026-12-20, lane-recorded on `ee/d3-reconstruction` off main `a51a2d8a`; the orchestrator's wave-2 desktop-handoff dispatch — the owner-adopted R3 ruling: the ratio-1,000,000 cutoff REJECTED on the owners' Windows rerun; the authorized work: the SCOPED SAVED-TRANSFORM RECONSTRUCTION implemented IN ISOLATION with an INDEPENDENT COMPARATOR, the TRIAL of the 1e-3 normalized-orientation / relative-scale / normalized-shear bounds, the case list, the false-refusal report — RETURN FOR REVIEW before any live-matrix-semantics change or position relaxation)

**What this is**: the wave-2 D3 lane's deliverable — the #327 measured
rule's matrix-recompute grammar executed over SCENE COLLECTIONS in
isolation, with a tri-leg independent comparator, over the owner's
case list, against the LIVE doors WITHOUT touching them. NO
enforcement, NO live semantics change, NO production byte: the entire
crates diff is the battery block inside `scene.rs`'s `cfg(test)`
module (ONE hunk, pure insertions inside `mod tests` — the production
reparent in service/edits.rs and every other production surface
byte-identical, diff-proven at the lane head); the LIVE reparent keeps
its per-axis translation recompute and every door (the 1e-3 descendant
world-position tolerance, the sign-winding determinant rule, the
singular-parent and non-finite refusals, the atomic refusal, the
history's bit-exact reversal) untouched — their own witnesses green in
the same runs. The 1e-3 anchor introduces NO new number (#327's
measured corridor's own continuity — the ratified per-axis class's
magnitude); no cutoff is proposed (the charter's proposal-first note:
none taken — the position-bound SHAPE question is measured and
returned for the owner, never enforced).

**The trial unit** (the isolated reconstruction): for one reparent —
W = the object's composed old world (the staged matrix seam), the
candidate L′ = P_q⁻¹·W under the analytic inverse, the ACTUAL
saved-form decomposition (`trs_decompose_to_stored`), the rebuild
through `local_transform_matrix`, and the rebuilt chord P_q·rebuilt·D(m)
against W·D(m) for EVERY member of the affected subtree (the production
door's own member set; D(m) = the members' original locals below the
reparented child, fixed-order). Four figures per member: position
(absolute per-axis + the trial's relative form), orientation
(normalized-column cell-max), scale (per-axis relative column-norm),
shear (per-pair normalized column-dot divergence) — the measured
rule's own legs. The tally instruments every transform composition.

**THE INDEPENDENT COMPARATOR (three legs, none sharing arithmetic
with the measured path)**:
- leg one — the SECOND IMPLEMENTATION: orientation by the Frobenius
  norm (ℓ2 against the primary's ℓ∞), scale by raw-dot column norms
  (against max-abs-first), shear by the unit-vector distance identity
  cos = 1 − ‖u−v‖²/2 (against the dot product) — the methodology-fork
  catcher (the #327 record's own two-shear-forms cautionary tale).
  Agreement within the stated slacks on every family; the two norms'
  inequality cellmax ≤ fro ≤ 3·cellmax asserted per normalization
  route above the cross-route noise floor (the 2⁴⁰ arm MEASURED the
  fork: at the noise floor the ulp-of-coordinates enters each route's
  normalization — the study's units finding — and the ℓ2-vs-ℓ∞
  comparison is noise-vs-noise; below the floor both readings stay
  clean, which is the property the bounds read).
- leg two — the CLOSED-FORM WORLD CHAIN: every figure derived from
  the construction's parameters through the house's bit-portable pair,
  sharing NO matrix arithmetic: the candidate's columns, the YXZ
  extraction's OWN roll formula ρ = atan2(sinθ/n0, cosθ/n1) — NOT the
  local shear (the shear carries the (1 − 1/R²) column-dot factor the
  Euler roll does not — they differ 1% at ratio 10, measured) — the
  rebuilt columns, the normalized-column cell-max, the column-norm
  errors, the swing r·‖Δcol1‖. Every law cell matches to 8-9 digits
  (see the figures), INCLUDING the study's own grid line "x = 1 →
  ori 7.07e-1 / scale 4.14e-1" reproduced through an independent
  parameterization (the law's variable is x_w = R·sin ρ, NOT the local
  shear — this lane's own first misread measured exactly the fork the
  comparator exists to catch: three orders off). The local shear's
  EXACT closed form (with the (1 − 1/R²) factor) matches the measured
  shear to 7 digits at every grid cell.
- leg three — the STUDY'S DIGITS through this lane's scene-entry
  harness: the owner's witness (local shear 0.01, ori 0.99502665,
  scale 9.048876, position < 1e-5), the uniform corridor's recorded
  set (pos 9.536743e-7 / ori 1.7881393e-7 / scale 1.7881393e-7 /
  shear 3.3350048e-8 — ulp-exact), the (2,1,1)×45° boundary
  (2.5989324e-1 / 2.5000006e-1), the X-descendant (position 0e0,
  linear verbatim) and the Y-descendant (4.999495e0 — digit-exact),
  the exactly-zero classes (quarter turn, reflection: 0e0 on every
  dimensionless leg, re-proven).

**THE CASE LIST** (all in the isolation battery; the verdict matrix
runs each row through the LIVE op on a real service AND the isolated
reconstruction on the same read-back scene — the alignment by
construction: the builder establishes structure through the real
attaches, then normalizes every LOCAL to the spec triple through the
value door, so the service scene IS the hand-built scene the study
pins): scale-1000 (the owner's witness); the offset grandchild at
0.5-on-Y (the owners' rerun cell) and the X-offset control; clean
reflections (plain + nested, the winding composing to +1); quarter
turns (plain + the anisotropic (2,1,1) representability probe);
gimbal configurations (±π/2, ±(π/2−1e-3), ±(π/2+1e-3), ±(π/2+2e-3) —
the POLE CROSSINGS are the wave-2 extension: the antipodal Euler
identity carries the reconstruction through at the same noise floor,
worst 1.7881393e-7 — the study's own corridor figure); large
translations (the k = 2⁴⁰ / 2⁻³⁴ unit arms + the author1-d
cancellation class at 458890.6/−424124.5); near-threshold cells
straddling x_w = 1e-3 at three ratios (the admitted ceiling at 1e-3
reads 9.999984e-4 — BELOW the anchor by 1.6e-9; the 1.1e-3 and 2e-3
cells refuse); deeply nested mixed scales (the four-link forked
ladder: the X-leaves position-exact through the mixed chain, the
Y-leaves macroscopic, the damage reaching EVERY member — the member
set's teeth).

**THE VERDICT MATRIX** (21 rows; classes — CATCH: the reconstruction
refuses a real damage the translation-only door cannot see, analytic
confirmation on each; BOTH-ACCEPT; POSITION-ARTIFACT; DOOR-BINDING):
**CATCH×6** — scale-1000-owner-witness (the door's position leg reads
0e0; the reconstruction reads ori 9.9502665e-1 / scale-rel 9.048876e0
/ shear 9.9503565e-1 — the owner's digits through the LIVE-door
scene); offset-grandchild-Y (the member's pos-abs **4.999495e0** +
pos-rel 4.4439974e-1 + all three dimensionless legs; the door's own
translation-side reads 0e0 on BOTH members — the owners' rerun cell,
circuit-complete); offset-grandchild-X (position 0e0, the linear
breakage verbatim — the dimensionless legs catch what the position
leg would miss); near-x-1.1e-3-ratio-1000 and near-x-2e-3-ratio-1000
(child rolls 1.1e-9 / 2e-9, x_w ≈ 1.1e-3 / 2e-3 — the anchor's own
teeth, each confirmed by the closed-form chain); deep-nested-mixed-
scales (the Y-leaves macroscopic, the damage on EVERY member — the
member set's teeth). **BOTH-ACCEPT×13** — clean-reflection,
nested-reflection, quarter-turn, quarter-turn-anisotropic,
gimbal×6 (every pole cell and crossing at ≤ 1.7881393e-7),
near-x-1e-3×3 (the admitted ceiling — the ratified harm class, the
study's corridor property re-measured). [Row-count correction,
post-verdict intake-fold 2026-12-20, D3REV gap-4: the enumerated
BOTH-ACCEPT members sum to THIRTEEN — the true class split is
6/13/1/1 = the 21 rows this section claims; the original ×12 header
contradicted the section's own 21-row claim arithmetically. The
owner-facing digest correction rides this fold; the D3REV
interpretive gaps ride separately as named reservations in the
return digest — they are reading-guides for the bound-shape
decision, not edits to the trial's reasoning.]
**POSITION-ARTIFACT×1** —
large-translations-2p40 (pos-abs 1.048576e6 / pos-rel 1.4637361e-7 /
dimensionless 1.7881393e-7 — the absolute leg ALONE fires on a
dimensionless-clean construction: the census's one false-refusal
class). **DOOR-BINDING×1** — large-translations-cancellation (the
door refuses the 3.125e-2 cancellation class, installing NOTHING;
the reconstruction's dimensionless legs read 0e0 and its absolute leg
fires in the SAME class — the parity of both doors re-proven).

**THE HEADLINE FINDING (the false-refusal census — the charter's item
4, answered)**: across the whole matrix, the ONLY reconstruction
refusal the door accepts WITHOUT real damage is the ABSOLUTE POSITION
class at the k = 2⁴⁰ arm — #327's recorded units finding, re-measured
digit-exact (pos-abs 1.048576e6 on a dimensionless-clean construction
at 1.7881395e-7; the RELATIVE form 1.4637361e-7 passes the anchor
with 4 orders of room). It is f32 rounding of the coordinate
magnitudes at the matrix path, NOT geometric damage — under an
absolute position bound a legitimate reparent at huge units IS
refused. The remedy shape is #327's recorded one (relative or
coordinate-scoped); the owner gates the shape — this lane MEASURES and
returns, never proposes for enforcement. Second measured class:
the DOOR-BINDING rows (the cancellation arm — the door's own f32
cancellation at the 1e5–1e6 magnitudes crosses the ratified tolerance
and refuses, installing nothing; the reconstruction's dimensionless
legs stay clean and its absolute leg fires in the SAME class — the
recompute and the rebuild carry the same rounding — the parity
re-proves both doors at this head). Every other refused row carries
analytic confirmation (the closed-form chain or the macro swing
geometry): the CATCH class — real damage the translation-only door
cannot see (the owner's 0.995/9.05 with ZERO position error; the
Y-descendant's 4.999495 through a member whose own door-side world is
exact) — is the wave-2 lane's answer to WHY the scoped reconstruction
earns its place beside the doors: the doors protect the translation
class; the matrix recompute's damage lives in the linear legs and the
descendant chords, and only the member-set saved-form comparison sees
it.

**The amplification law's parameterization note** (a methodology
correction for the record, measured): the study's grid law "x = shear
× R" rides the grid's OWN parameterization (its child roll is
θ = σ/ratio, so x = θR² = σ·ratio); the WORLD variable is
x_w = R·sin ρ with ρ the extraction's roll (≈ the local shear, not
equal to it — the (1 − 1/R²) factor). The owner's cell (R 1000, θ
1e-5) reads local shear 0.01 and x_w ≈ 10 — one world law, two cells;
the closed-form chain (leg two) reproduces every figure without the
parameterization ambiguity.

**The work-vs-unrelated-population proof** (the charter's item 4,
second half): three instruments over the same fixed affected
configuration at unrelated populations N ∈ {0, 16, 256, 2048} with
the unrelated transforms POISONED (1e30 translations, wild rotations,
mirrored scales — sentinels, not NaN: f32's max-family swallows NaN
silently): (1) the TALLY — exactly the affected set's transforms are
composed ([old chain ∪ new parent ∪ subtree] = 5 unique ids, 6
composition calls) at EVERY N; unrelated ids NEVER composed; (2) the
figure panel is BIT-IDENTICAL across every N (to_bits — the poison
would surface as a moved bit; it never does); (3) the enumeration
cost is reported honestly: the member scan passes over parent EDGES
(the production door's own `subtree_members` shape) — 2 passes, edge
reads 10 → 4106 linear in N, ZERO transform reads; the timing ladder
prints medians/p99 (0.034 → 0.380 ms — the slope is the enumeration
scan, recorded not asserted: environment noise is not the subject).
The reconstruction's ARITHMETIC is flat in the population; the
door's enumeration shape is the only O(N) term, inherited unchanged
from the production door.

**The doors, re-proven at this head** (none relaxed): the singular-
parent refusal fires UPSTREAM of any recompute (the raw-save zero
scale chain refuses typed, installing NOTHING both fields bit-exact —
and the isolated harness SUBSCRIBES to the ordering: it returns None
on a singular chain, never inventing a winding; the repaired chain
composes clean); the cancellation-class tolerance refusal re-proven
on the author1-d coordinates (installing nothing); the atomicity of
every refusal row asserted (parent + local bit-exact unchanged); the
sign-winding rule re-proven THROUGH the saved form (the candidate's
determinant sign preserved bit-for-bit on every member of every row,
nested reflections composing to +1); the bit-exact history and the
full door suite green at head (the trs family + the reparent filters +
the full slice lib, both profiles).

**Gates** (all at the FINAL lane head, jobs=4, CARGO_INCREMENTAL=0,
target `/tmp/opencode/target-d3-rec`, Linux x86-64 Pod; logs
`~/.local/state/opencode/d3-rec-evidence/`, per-leg unmasked exit
codes in `gate-chain-final.log`; the heavy legs staggered on foreign
cargo per the dispatch — the first chain's clippy findings (7 lints:
type_complexity ×4, unused binding, needless_range_loop,
vec_init_then_push — all mechanical) recorded at `gate-clippy.log` and
closed before the final chain): `cargo fmt --all -- --check` **0**;
`cargo clippy --locked --workspace --all-targets -- -D warnings` **0**;
the ADDENDUM doc trio (the #334 hazard class — intra-doc links to
private items — this lane's deliverable touches NO public surface:
the whole block is `cfg(test)`, rustdoc never sees it; the trio ran
anyway, each with its `$?` captured directly):
`ci-docs-gate.sh` **0**, `cargo doc --locked --workspace --no-deps`
**0**, `cargo doc --locked -p engine-slice --no-default-features
--no-deps` **0**; `ci-count-gate-selftest.sh all-cases-green` **0**;
`register-drift-check.sh` **0**; `dep-census.sh` **0** (4/4/0/12/18 —
all five green, no dependency movement); the slice lib (default)
**769/0/3** (the baseline 760/0/3 at a51a2d8a + the 9 platform-
uniform witnesses), the headless sqlite lib **391/0/2** (the same +9,
membership grep-verified), the trs family **29/0** (the baseline 20 +
9 — the structural figures bit-identical across the runs, the
determinism law), the reparent filter **10/0** unchanged; the isolated
battery itself **9/0** at the final head (`battery-final.log`, the
full TRSEXP-D3REC panels; the run history `battery-run-1..5.log`
records the comparator-fork finds en route — the run-1 compile
findings, the run-3 law-variable fork the closed-form chain caught,
the run-4 service-scene local-normalization find — each closed with
its measurement, none weakened).

**Counts** (the lease law — measured baseline at a51a2d8a in
`baseline-full-lib.log` / `baseline-filters.log`; the lane moves NO
pin and touches NO workflow or selftest mirror): slice lib (default)
760/0/3 baseline → **769/0/3** (the +9 platform-uniform witnesses,
names `trsexp_d3rec_*`, no cfg gates — verified present and green in
BOTH profiles); headless sqlite lib 382/0/2 → **391/0/2** (the same
+9 — membership grep-verified; the baseline derived as total − 9,
the witnesses being ungated and all present); the `trs` filter family
20 → **29**; the `reparent` filter **10 → unchanged** (the lane's
names carry no "reparent"). The composed-head measurement is the
ORCHESTRATOR's from these deltas. No new binary: the count selftest
green unchanged; no group-listing movement.

**The return** (the charter's item 5): this lane RETURNS for review —
the deliverable is the isolated trial + the tri-leg comparator + this
report; the LIVE matrix-recompute stage and any position-bound shape
are separate owner-gated steps. Nothing here enforces, proposes a new
cutoff, touches renderer bytes, moves a dependency, or touches the
package/digest/replay surfaces (the sibling lanes' owns).

## R4-RESIDENCY-PROTOTYPE — the bounded single-scene residency: content-addressed re-bind closes the C2 ladder's re-upload gap (2026-12-20, lane-recorded on `ee/residency-prototype` off main `3bfa8b92`; the owner-adopted WAVE-3/desktop-handoff ruling R4 — "residency OPTION B, approved as a BOUNDED SINGLE-SCENE PROTOTYPE … the retained rows stay RESIDENT across the departure cycle so the next visit re-binds instead of re-uploading"; the C2 §2 measured gap + the desktop review's decision 4 as the target)

**The target (the measured gap, verbatim from C2 §2):** every departure
released the unique lot's bytes (126,720 B/unique lot on the software
device) BUT RE-UPLOAD the retained row — the descriptor churn
32→24→16 with submissions 1/1/1 identical across the two physical
adapters; the device-specific per-departure releases (RTX 210,944 /
Radeon 146,432 — the RETAINED desktop witness, `desktop-evidence-
5a89be96/REVIEW.md` decision 4) prove the software figure is NOT a
physical budget. "One submit does not identify the retained bytes
recopied. Add byte counters by texture identity before declaring a
win." THIS lane builds the mechanism + the counters + the six-case
battery; no timing budget follows from any run here.

**The mechanism (renderer-side, content-addressed — the two named
production seams):**

- **The renderer residency surface** — `engine-renderer`'s NEW
  `residency` module (identity digestion, the per-context state, the
  per-thread census bookmark) + the four upload funnels in the texture
  module (`upload`, `upload_in`, `upload_mip_chain`,
  `upload_mip_chain_in` — the wrappers; the landed bodies ride
  verbatim as `*_uncached`) + the cache-aware `Texture::destroy` +
  the `RenderConfig.residency` knob (`Off` = the landed whole-program
  law, DEFAULT; `ContentAddressed` = the prototype) + the
  `LifecycleFaultSite::ResidencyRebind` injection knob. A
  ContentAddressed renderer's funnels digest each texture's CONTENT
  (SHA-256 over format raw + base extent + per-level extents + the
  transferred payload — the engine-core hand-rolled core, fixed-order,
  libm-free); a HIT re-binds the resident device texture (a handle
  clone, one reference, NOTHING staged), a MISS uploads as before and
  registers. The destroy releases one reference; the LAST reference
  evicts (the device destroy runs at the texture module's own release
  site). The mode-ON census counts each resident image EXACTLY ONCE
  through the residency table (the re-bind clones carry zero
  allocation bytes BY DESIGN — they add no device memory); every Off
  renderer keeps the landed census verbatim. Rationale (one line):
  the re-upload gap lives at the funnel — the only seam that sees
  every byte headed for the device, inside the ONE scene per renderer
  the ruling's bounded scope allows.
- **The slice-side policy** — `engine-slice`'s NEW
  `app::street_residency` (presentation-gated, the `gltf`/`street_play`
  wiring pattern): the departure's retention split — the row stays
  resident; only the identities EXCLUSIVE to the departed lots leave
  (a shared identity stays for its remaining users). The renderer
  knows no project storage anywhere (the identity is a content digest;
  no digest/path/store concept crosses into it). Rationale: the ruling
  puts the policy slice-side; the module IS the policy half's named
  home + the battery's independent oracle.

**The bounded law (no multi-scene, no scaffolding):** one scene per
renderer unchanged (the replacement transaction untouched); every live
residency entry is owned by ≥1 live scene-resource table (references
count live owners), so the cache can never exceed the union of the
live generations' texture tables — the bound the renderer already
carries. No cap constant, no eviction timer. The chunked-attach arm
(the >64 MiB joint demand) stays OUT of the mechanism's scope by
construction (its image creation bypasses the funnels' staged-copy
path — a future consumer pays for a keyed identity there, not now;
the product row rides the monolithic arm, every shipped attach does).

**THE PROOF (the ruling's requirements, all witnessed on the pod's
lavapipe — llvmpipe LLVM 19.1.7, Vulkan 1.4.305, labelled SOFTWARE;
every figure below traces to a retained JSON/PPM/log in
`~/.local/state/opencode/r4-evidence/`):**

1. **BYTE COUNTERS BY TEXTURE IDENTITY before any win claim.** The
   master cycle (`the_residency_prototype_closes_the_re_upload_gap_
   with_per_identity_counters`, two full passes, pass A == pass B on
   every deterministic fact — the panels included): the full attach's
   40-entry table dedups to the 12 identities — EVERY identity shows
   `uploads=1` with the 7 shared identities carrying `adoptions=4`
   (five users: one upload + four re-binds) and the 5 unique signs
   `adoptions=0`. The departure: the evicted identity (lot 2's sign)
   reads `uploads=1` UNCHANGED (the recopy is NOT happening — counted
   at zero growth), `evictions=1`, `evicted_bytes=5632`,
   `resident=false`; the census release (`phase_b_released_bytes`)
   equals the eviction ledger's bytes EXACTLY (5,632 — the two
   independent accountings agree, asserted in the battery). The rapid
   reverse: EXACTLY ONE identity re-uploads (the returning row —
   `uploads=2`, `copied_bytes` exactly 2× its own payload) and
   `phase_c_recopies_of_retained = 0` — the retained rows' re-bind
   grew their counters by ZERO. The failure cycle's whole history for
   the returning sign: `u4:c12160:a0:e3:eb16896` — four uploads
   (baseline + the post-forced-failure retry + the timed-out attempt's
   staging + the reconciled re-upload), three evictions (two
   departures + the quarantine's staged release), 16,896 B released —
   every byte of every copy COUNTED, none silent.
2. **IDENTICAL VISIBLE PIXELS at matched poses.** The pixel law runs
   CROSS-MODE: an independent legacy (residency-OFF) renderer's
   reference captures match the prototype's departure pose, the
   rapid-reverse overview, AND the lot-2 close pose (the surface the
   eviction touched) BYTE FOR BYTE — the mechanism moves no pixel.
   PPM digests (the pure-capture form): post-departure
   `3d0232f4…`, rapid-reverse overview `ce6c4340…`, close pose
   `b852bc8a…`; the failure cycle's previous-state captures
   (`forced-failure-previous`, `late-completion-previous`) match the
   departed scene byte for byte, and both recoveries match the
   baseline digest `297ecae9…` — which equals the master cycle's
   legacy reference overview digest ACROSS tests (the determinism
   extends past the renderer).
3. **THE CASE LIST.** Rapid reverse: the full row re-admits, the
   overview + close captures byte-equal the reference, the counters
   carry the win (exactly one counted re-upload). Shared textures:
   the 7 shared identities stay resident across the departure
   (`uploads` flat, `adoptions` growing, `resident=true`) — a row used
   by five lots uploads ONCE and re-binds four times. Late completion:
   the armed `StagingDrainTimeout` refuses the re-admission, the
   quarantine holds the staged upload (the in-flight destination rule
   — the census counts its staging, `mid_quarantine_staged_upload_
   counted`), the retry's reconciliation releases it (the staged
   entry evicts at its last reference), and the rebuild re-binds the
   retained row with zero recopies + exactly one counted re-upload —
   the re-bind arrives AFTER the request, through the transaction's
   own retry law. Forced failure: the injected `ResidencyRebind`
   refusal fires BEFORE any reference is taken (the state moves
   nothing); the previous scene draws BYTE FOR BYTE; the retry (the
   one-shot consumed) lands. Eviction: the departure's exclusive bytes
   leave at the fence-waited retirement (census == ledger). Recovery:
   evict-then-return = the win path above, proven with the counters.
4. **THE PREVIOUS SCENE REMAINS USABLE UNTIL SUCCESS.** Every failed
   attempt in both cycles leaves the live scene drawing byte-identically
   (no torn/missing/blocked state anywhere in the logs); validation
   0 throughout; the ladder's own failed-replacement law (typed
   refusal, last-good) rides unchanged underneath.

**The determinism class:** the panels, the digests, the counter
figures, and the policy oracle's sets are DETERMINISTIC FACTS
(compared pass-for-pass); the attach wall-clock (31.4 ms), the fence
deltas, the VmHWM (125,676 KiB pass A), and the quarantine's retry
attempt count (1 on both passes — printed-never-compared) are the
E2 law's printed-never-pinned class. The identity digest is
fixed-order/libm-free (platform-uniform by construction); the
platform-uniform test contributions carry no cfgs (the Windows leg
verifies empirically per t01).

**The gates (all measured at this head, stagger-probed,
CARGO_INCREMENTAL=0 + CARGO_BUILD_JOBS=4):** fmt 0; clippy
workspace `--all-targets -D warnings` 0; the THREE feature
compositions verified (the pure battery 12/12 under ALL THREE — E10
holds; `render_street_product` EMPTY (0/0/0) sqlite-headless +
0 passed/4 ignored presentation-only — the C3 shape + this lane's
+2); the device legs green on the pod lavapipe: the C2 ladder +
the C4 checks + the C3 matrix (the street product contract legs —
UNREGRESSED) + the two R4 legs (5/5, `device-legs-final3.log`);
the count-gate selftest all-cases-green; the three doc legs
(`ci-docs-gate.sh` + `cargo doc --locked --workspace --no-deps` +
`cargo doc --locked -p engine-slice --no-default-features --no-deps`,
unmasked exits); dep census UNMOVED (no dependency added — the
engine-core sha256 is a pre-existing edge); register-drift 0.

**The counts (the lease law — measured, relayed):** slice lib
780→**783 passed / 3 ignored** at this head (+3 platform-uniform —
the `street_residency` module's three pure tests; the sqlite-headless
composition carries +0 — the module is presentation-gated). The
`render_street_product` binary (ALREADY LISTED — no re-hop listing
owed): **+2 ignored** (the two R4 device legs; the default
composition reads 5 passed / 5 ignored, the C3-era 3 ignored + 2).
No new binaries; no yml pins or selftest mirrors touched by this
lane; the composed-head measurement is the ORCHESTRATOR's from these
deltas.

**The boundary laws (mechanically verifiable):** ZERO bytes in
`renderer.rs`, `vulkan/passes/corner.rs` (#332's surface — the wave-3
first lane's own prohibition, honoured: the mechanism rides the
texture funnels + the context + the config, per the "prefer the
existing C2 seam points" direction); the KEEP list untouched
(PRCOOK02 family, the sampler state — `ExperimentalScenePolicy` and
the D1 default UNFLIPPED (#332's open surface), the street product
contract — the ladder/checks/matrix re-verified green at this head);
the 16-MiB report rule + the streamed digests untouched; no new
dependencies; nothing persists (every cook write is the run-local
temp set, removed on drop; no project data touched; the evidence
JSONs/PPMs are the lane's own run-local outputs); the frozen demo
batteries byte-unmoved (the two additive `residency:
Default::default()` lines in `render_orientation.rs` /
`render_overflow.rs` name the OFF default for checkability — the
selfsame discipline the P5 R1 budget lines ride).

**The known limits (recorded, not hidden):** (1) the per-thread
census bookmark holds the LAST-CONSTRUCTED residency-mode context —
a second concurrent residency renderer on one thread shadows the
first (the batteries construct sequentially; a future multi-residency
consumer adds a keyed slot then); (2) a hit still regenerates the mip
chain CPU-side before the funnel (the corner's own build step — the
device copy is what the ruling's counters gate; a chain cache is a
future CPU-side optimization, measured separately); (3) the
transparency bookmark is a diagnostic handle — the mechanism never
reads it (the state lives on the context); (4) the pool-unavailable
fallback arm's staging-tail attribution is outside the mode-ON
census's entry sum (image-only accounting — the fallback reads zero
on every conformant device, the P5 R3 record's own census).

**The return:** the prototype + the counters + the six-case battery +
this record; the owner gates any promotion (the D1/D2 sibling lanes'
surfaces untouched; the multi-scene generalization stays the flagged
follow-up the C2 contract always named). The ladder's numbers remain
the cost model for `Off` renderers; the ContentAddressed mode is
EXPERIMENTAL, not a public contract — no default moves.

## PRODUCT-INTEGRATION — the wave-3 product integration: the recorded collision route drawn over the real example geometry, the full product cycle exercised through the integration mode, the gallery originals retained (2026-12-20, Lane PI (flash), off main `649eb3f3` = the #338 merge)

**The charter** (POD-BRIEF item "Product integration", verbatim): map
the real example geometry to the collision route and retain the
original gallery poses; deliver a distinct runnable integration mode
or example with the SAME controller available to an agent; generated
disposable data only; after the storage repair exercise one sign edit,
undo/redo, departure, re-entry, restart and clean restore; record
visible neighbors by identity and pixels; return per-pose captures
(PPM where pure) + structured facts (JSON panels); timing runs
separate from validation and readback. Every device figure below is
SOFTWARE-DEVICE (the pod's llvmpipe 19.1.7, Vulkan 1.4.305 — the
vendored `vulkan-trixie` stack); no physical-GPU claim is made.

**The surface, in three pieces.** (1) `crates/engine-slice/src/app/
street_integration.rs` (NEW, pure, feature-independent — the E10
fallback keeps it beside `street_play`): the mapping between the
RECORDED route and the camera surface. `integration_walk()` runs the
actual 1082-tick recorded script through `StreetPlaySession` (the same
controller the agent path uses — the route module's ONE tick door,
`execute_tick`, widened `pub(crate)`; no re-scripted stand-in) and
samples ONE named witness pose per route segment (the segment's last
tick, `POSE_NAMES` zipped with the segment table — a segment-table
change without the pose-name decision panics at the pin). The camera
law floats the eye at 4.5 m — strictly above the collision table's
own ceiling (the 4.2 m lamps; drift-gated against
`street_static_colliders`) so the witness can never embed in the
geometry it witnesses — gazing forward along the player's own heading
through the engine's libm-free `sin_cos`. TWO real consumers (the pure
battery + the device battery) carry the module; it is a mapping, not a
framework. (2) The PURE legs join the LISTED `street_product` binary:
the pose mirror (bit-for-bit sample determinism, the camera law at
every pose) + the SAME-CONTROLLER PARITY leg: the integration walk's
trace fingerprint equals BOTH agent-path cadences AND the sampled
feet/yaw are the very words a fresh per-tick session reaches (the
mapping witnesses the route, it never moves it). (3) The DEVICE legs
join the LISTED `render_street_product` binary as
`mod product_integration` (the C3 matrix's sqlite-inside-presentation
gate), reusing the matrix's own machinery (widened `pub(super)` —
ZERO behavior change; the C3 legs re-verified IDENTICAL below): the
textures are STORE-loaded (`read_cooked_texture` — the pixels prove
the store, never authoring RAM) and everything is DISPOSABLE (temp
scratch, removed at the leg's end; no repo state, no persisted user
data).

**PI-1 — the walk drawn over the real geometry** (device, retained
`result-pi-walk.json` + ten `pi-route-*.ppm` + eight
`pi-gallery-*.ppm`): all ten witness poses capture the product row
WITH the collision table's own prop geometry (the ONE prop table —
walls/sidewalks/props from the same source of truth) store-bound;
visible neighbours are RECORDED by IDENTITY (the conservative
corner-rule verdict per lot — reported as such, its distant-pose
soundness caveat respected: the pixel level carries the truth) AND BY
PIXELS (the per-lot sign-band hit counts: door-stop 6144 band pixels
across the visible lots; the teleport pose honestly records the row
BEHIND the camera: band 0, all lots out) + the per-prop projected
bbox by name. The route fingerprint 5f396d7b809316b7 (the recorded
route's — printed, the parity is ASSERTED in the pure leg). THE
GALLERY RETENTION: the ORIGINAL gallery poses — definitions byte-
unmoved (the diff proves it), the frozen batteries re-verified
IDENTICAL at this head — draw BYTE-IDENTICALLY through the
integration binding across independent bindings (digests retained);
the same pose recaptures byte-identically; validation 0.

**PI-2 — THE FULL CYCLE THROUGH THE INTEGRATION MODE** (device,
retained `result-pi-cycle.json`): author the row (disposable) →
door-pose baseline store-bound → **ONE sign edit** (the respray
registers through the A1/D2R kitchen as its OWN identity, the
journaled append; `edit_appends_one` true; 3901 changed pixels, 3901
ON the dilated lot-2 band — containment exact at a ROUTE pose) →
**UNDO/REDO** (the C3 structural truth walked in-mode: the walk steps
the authored move — the translation values pin — and the durable edit
SURVIVES) → neighbours stand verified by IDENTITY (five authored
recorded sets re-read, twelve store loads) AND PIXELS (both visible
neighbour bands byte-identical across the edit) → **DEPARTURE**
through the R4 seam: the policy (`street_residency`) releases exactly
the EDITED sign's identity (evicted == [respray], retained 11, the
panel's non-resident set agrees), zero retained recopies, 5,632 B
released, NO visible pixel moved at the exclusion pose; the superseded
AUTHORED sign's identity retired at the edit re-attach (evictions 1 —
the retention floor stands: its store file survives, reload-verified)
→ **RE-ENTRY**: exactly ONE identity re-uploads (u1→u2), the door pose
draws BYTE-IDENTICALLY → **RESTART**: the fresh process (the C3
matrix's own child witness) reloads SIX recorded sets and THIRTEEN
identities from the store alone, and a fresh renderer over a reopened
project draws the door pose BYTE-IDENTICALLY → **CLEAN RESTORE**: the
post-edit backup, a later lot-3 edit DISCARDED, the restored project
draws the door pose BYTE-IDENTICALLY — ONE digest (03db9503…) across
post-edit/re-entry/restart/restore; validation 0 throughout; the
panel carries the residency lines verbatim.

**PI-3 — timings SEPARATE** (device, `result-pi-timing.json`): a
capture-free loop (30 frames over the ten poses), NO validation
readback — the correctness legs never time, this leg never asserts
correctness. SOFTWARE-DEVICE, debug build: CPU p50 2.74/p99 12.39 ms
(run 1) — 3.25/7.76 (head re-run), GPU p50 1.51–1.74/p99 ~11.6
(llvmpipe; printed, never pinned).

**The boundary laws** (mechanically verifiable): ZERO renderer bytes;
the D1 sampler files (`renderer.rs`, `corner.rs`, `render_corner.rs`,
`render_mip_levels.rs`) ZERO bytes by this lane; no CLI change (the
workflow-strip item stays its own lane); no multi-scene API; the
renderer gained no project-storage knowledge (the policy stays the
slice-side `street_residency` half — PI-2 crosses it, not the
renderer); the KEEP lists untouched; NO new dependencies (census
4/4/0/12/18 green); no new test binaries (both batteries LISTED — the
listing/census pins unmoved); the yml pins and selftest mirrors
UNTOUCHED (the count families crossed, for the orchestrator's composed
measurement: g1 passed +5 platform-uniform (lib +3 `street_integration`
module tests, `street_product` +2), g1 ignored +3 (`render_street_product`
device legs, the same presentation-gated family), result lines +0;
Win composes +5/+3 — zero platform cfgs, the CI windows leg empirical;
selftest heavy pass sum +5, heavy ignored sum +3, heavy result sum +
census 91 UNMOVED).

**The gates** (all measured at this head; stagger-probed,
`CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4`): fmt 0; clippy ×4 legs 0
(workspace `--all-targets`, slice sqlite-headless `--all-targets`,
slice presentation-only `--lib --bins`, all `-D warnings`); the count
selftest ALL CASES GREEN exit 0; THE DOC-TRIO UNDER CI-EXACT ENV
(`RUSTDOCFLAGS="-D warnings"`): `cargo doc --workspace --no-deps` 0 +
`cargo doc -p engine-slice --no-default-features --no-deps` 0 (the
#338 lesson applied — the amended package rule) + `ci-docs-gate.sh`
0; register-drift check green; dep census 4/4/0/12/18; the THREE
feature compositions green (`street_product` 14/0 under all three —
E10 holds; `render_street_product` 5p/8i default, EMPTY
sqlite-headless, 0p/4i presentation-only — the module's sqlite gate
compiles it out); THE WHOLE DEVICE BATTERY re-verified AT THIS HEAD
IDENTICAL to the records: C3 matrix 425 changed (210/215, 0 outside),
3 neighbours byte-identical, restored byte-identical; C4 checks 261/7,
counters by pose/quality unchanged; the C2 ladder pass A == pass B;
the R4 master + failure cycles pass A == pass B; validation 0
throughout. Evidence: `~/.local/state/opencode/pi-evidence/` (PVC) —
the PPMs, the three result JSONs, the head-device full-battery log;
builds rode `/tmp` (the campaign lesson). **The gap-washer note**: the
corner-rule verdict is sound for distant poses (the C2 usage) and can
call a spanning near pose "out" while its pixels fill the frame — the
panel reports BOTH verdicts per lot (identity verdict + band-pixel
count) and the byte-level neighbour law carries the containment claim;
no claim in this record rests on the corner rule alone.

## WS-WORKFLOW-STRIP-PROTOTYPE — the human/agent workflow strip: a VIEW/INPUT layer over the ONE session (focus, proven ranges, visible failure/cancel/late-answer events, fixed-size captures, deterministic key script, JSON panels) (2026-12-20, Lane WS (flash), off main `34284ff5` = the #339 merge; the owner-adopted WAVE-3/desktop-handoff "Human and agent workflow" item — "Keep the CLI … prototype a keyboard-operable, readable strip over the same session … Return fixed-size captures, a deterministic key script and corresponding machine-readable state")

**The shape.** `crates/engine-slice/src/workflow_strip.rs` — `WorkflowStrip`
WRAPS the `TimelineController` (which owns the shared `ReplaySession`: one
admission, the ONE verdict path) and adds only VIEW state (focus, a bounded
event ledger, the ledger selection, the script sequence, the armed-cancel
target). It never forks the session and writes nothing (the battery pins the
package's digest invariance through the whole named script). The door
`--workflow-strip <package-dir>` is a thin print loop over the view's
`handle_line`; the agent/CLI contract is UNTOUCHED (the timeline door and the
`--stdin` workbench are byte-unchanged — the `replay_seek` battery stays green
verbatim and the owners' `replay_probe.py` re-runs PROBE_EXIT=0 at this head:
stale-240 False, exit-6-at-91, the package-bytes law).

**What is surfaced vs re-implemented.** The controller's laws are observed via
its public accessors, never duplicated: the WINDOW-is-not-a-PREFIX fact renders
(`=` verified-prefix / `~` window / `X` painted-LAST proven track, the same
tick→cell geometry), the first-failure pin/retention becomes the named
`first-failure`/`failure-retained`/`failure-held` events, the in-flight
cancellation (the SAME session hook the hub key thread sets — scripted as
`cancel-run`) becomes the named `cancelled-in-flight` NO-verdict event, and
coalescing (the synchronous face of the generation-gated late-answer discard,
which the timeline battery pins) names the dropped request. The generation
discard branch itself is UNREACHABLE in the single-threaded synchronous door —
recorded here as the honest boundary of what the prototype can show.
**Trade (recorded):** a small `Snapshot` diff in the view instead of additive
observers on `timeline.rs` — zero churn on the landed SB surface, at the cost
of re-observing six public fields per turn (pure reads, no allocation law
unbroken off-path).

**Focus is routing, not a label.** Two regions (`timeline`, `events`); `tab`
moves focus, every capture's first line names it, and a key aimed at the
unfocused region refuses visibly (`route-refusal`) WITHOUT reaching the
controller. Fixed-size capture law: 4 lines × 71 chars at every script point
(truncation marks itself `...`); the JSON panel carries the parsed state in
fixed key order (the battery pins order, values-as-accessors, quote escaping).
`KEY_SCRIPT` is the committed, reproducible deliverable (the battery pins the
live-door double-run byte identity; evidence transcript SHA-256 recorded).

**Peripheral law.** The new keyword rides the ONE shared CLI table
(`postrust-completion.txt` mode+arg lines, `Test-PostRustCompletion.ps1`
parser/sample entries — the CI completions battery is the parser-drift gate);
bash battery green locally, pwsh battery INFERRED (no pwsh on the pod,
CI-empirical). **Multi-selection audit (the brief's condition):** the scoped
design EXISTS on main as a recorded scope — DESKTOP-HANDOFF "Editor
follow-up" (stable IDs, mixed hierarchy transforms, selection order, gizmo
cancellation, atomic history, equivalent agent commands), RULINGS D9,
EDITOR-ROADMAP's future-work note, DECISIONS `E1-AUTHORED-WORK-REPAIR`'s affected-fields
witness — so per the brief the lane STOPS at the audit: no strip-side
multi-selection built (editor territory stays separate). No renderer bytes, no
device legs (pure-CPU text), no new dependencies, generated disposable data,
single scene. Gates at this head: fmt/clippy/count-selftest/docs-gate/doc-trio
(CI-exact env) all exit 0. Evidence: `~/.local/state/opencode/ws-evidence/`.

## DESKTOP-WAVE-2-RECORDS — the 9a36ce5c adoptions (2026-12-20, Lane REC (flash), on ee/replay-control-records off main 9a36ce5c)

**What this record is.** The closeout records the owners' 2026-12-20
desktop-handoff wave requires: the AliasFlood acceptance (with the
disclosure the ruling itself demands), the D8 supersession marking, the
#333 Windows recheck evidence, and the E6-5 keep-closed line. The
register refresh these words truth to rides
[PROGRAM-REGISTER.md](PROGRAM-REGISTER.md) (#334 refreshed to its
actual state, the #335–#341 landing rows added, the #332 row held at
its exact open state). The test work these records cite — the mixed-
spelling bound, the reversed-creation ambiguity, the owned/alias flood
separation, the beyond-report accounting, the tick-91 both-order cap,
and the record/cleanup/inspection three-way measurement — landed in the
same branch (`replay_checkpoint.rs` lib battery + `tests/replay_seek.rs`).

### 1 · The AliasFlood rule — ACCEPTED, with the required disclosure

The owners' ruling (desktop package `PostRust-review-9a36ce5c`,
REVIEW.md "Replay · Accept the precise existing AliasFlood rule",
adopted 2026-12-20), in substance: **ACCEPT the existing #334 limit —
no new limit.** The exact rule as adopted:

- the bound is **64 TOTAL loose-parsable names, including the
  canonical names**;
- above 64: refuse typed, **report the FULL count**, schema exit 3;
- the deciding order: **owned flood, then alias flood, then ambiguity**;
- inspection counts the full directory, retains at most 65 per list;
- **NO further acceptance limits** are introduced or implied;
- the read-only refusal (a refused open touches nothing) and the
  cleanup semantics (reset owns only the exact spellings; aliases and
  foreign names survive) are PRESERVED law, not new law;
- proposal-first practice continues going forward.

**THE DISCLOSURE the ruling requires, recorded plainly: the
implementation PRECEDED the approval.** The bound shipped on main with
#334 — feature commit `c3092fa9`, merged `175894c5` (2026-12-20,
06:19Z, landing #122) — several hours BEFORE the owners' 2026-12-20
desktop decision adopted it (the same day, the review package adopted
17:39Z). The lane's PROPOSAL-FIRST note above `inspect_checkpoint_dir`
recorded the lane-side proposal at implementation time; the OWNER-side
adoption is this section. The dates stand as they happened.

**The owners' verification, and where it is extended.** Desktop: five
canonical plus 59 distinct zero-padded claims passed; five plus 60
produced `checkpoint-alias-flood 65 max 64`, exit 3. The same-day
battery extension (this branch) carries the mixed-grammar cells the
adoption covers: `the_total_claim_bound_decides_on_mixed_spellings`
(64 walkable in three canonical/padded/plus distributions; one past
refuses 65 and five past refuses the FULL 69; the refused open provably
read-only), `the_owned_overflow_and_the_alias_flood_are_distinct_paths`
(64/64 walkable; owned AT + one alias past = AliasFlood; one owned past
= OwnedFlood at the IDENTICAL 65 total; flood typed before the
ambiguity scan), `beyond_report_names_count_for_inspection_and_never_serve`
(a name past the report total still counts at the listing layer and
serves at none), `the_ambiguous_diagnostic_survives_reversed_creation_order`
(three creation orders, byte-identical refusals), and the ruling's kept
boundary — "Keep the admission scan distinct from recording and cleanup.
Audit the recorder and cleanup uses separately" — witnessed by
`the_retained_set_is_measured_at_record_cleanup_and_inspection_separately`
(ONE poisoned directory: INSPECTION refuses the whole 71-claim inventory
typed and READ-ONLY; RECORD rebuilds its five boundaries THROUGH the
refused directory, clearing its own names and preserving every alias
and foreign name; CLEANUP clears SEVENTY owned names — past the
inspection bound — because its walk is total).

**The boundedness line (measured, never inferred):** the 64 bound
bounds the LISTING SURFACE at the doors, by construction — that is what
the inspection path proves. The RECORD and CLEANUP paths carry their
own accounting (full walks; the battery measures a 70-name cleanup and
a 71-claim record pass), and NOTHING in this record or the batteries
claims the WHOLE INVENTORY is bounded because the inspection path is.
The walk's O(entries) time stays the read_dir contract on every path.

### 2 · D8 — the takeover IS recorded; the preparation is marked SUPERSEDED

The owners' 2026-12-20 ruling: "Confirm the reported D8 takeover in the
pod administrative record before marking the earlier preparation
superseded. If the migration is recorded, mark the obsolete prep
superseded."

**Confirmed against the pod administrative record** —
`~/.local/state/opencode/model-switch-runbook.md`, STATUS banner
"EXECUTED 2026-12-19T19:55Z, VARIANT 'FULL QWEN' (owner-directed)": the
GLM 5.3 → odu/qwen4-35b-a3b#high migration executed across the board
(default model + agents, automations re-armed, five lane runners
re-dispatched and verified alive 19:53Z); the **Ergo deferral** in the
same record ("Ergo has been down for days and re-incorporation is a
LATER owner decision ('we'll see')", the `ergo-hard` slot kept the
reserved INACTIVE Ergo slot); the **review-lead v3 succession** in the
same record's item (4) ("Review-lead v2 (GLM) RETIRED → v3 live on
qwen, registered 19:52Z"), corroborated by
`~/.local/state/opencode/v3-wake-qwen.log` (the v3 wake, its
registration at 19:52:04Z) and the earlier standing of the
administrative plan `~/.local/state/opencode/MORNING-BRIEF-2026-12-19.md`
(the B8 row: "Dec-21 forced qwen succession / Dec-22 hard", "NO
takeover without" the owner — the authorization the execution carries).

**The mark:** the D8-era preparation in
[DESKTOP-HANDOFF.md](DESKTOP-HANDOFF.md) §D (the Dec-21/22 date
discipline, the rehearsed-qwen-fallback rehearsal, the recovery/
rollback/single-writer prep, the Ergo health duty) is marked
**SUPERSEDED** in place, dated 2026-12-20, citing this record. The
takeover rode Will's explicit authorization — the D8 gate ("Model
routing and actual succession still require explicit owner approval",
[RULINGS.md](RULINGS.md) 2026-12-19 entry) was EXERCISED, not bypassed.
**No routing change rides this marking.**

### 3 · The #333 Windows recheck, exactly (both adapters) + the platform line

The desktop package's facts, retained verbatim-where-quoted in
`~/.local/state/opencode/desktop-evidence-9a36ce5c/` (SHA-256
`b722bf2b73f674eeda0f65923db61e848aacff9f85452aaa54d4a1904d83cfcc`):

- Windows devices: NVIDIA GeForce RTX 5070 Ti and integrated AMD Radeon
  Graphics (REVIEW.md "What the cards showed").
- **At the exact #333 merge `a51a2d8a` both adapters passed all three
  physical street tests**; each adapter's ten original captures matched
  its main run; **at main and at the combined tree each adapter passed
  all eight physical street tests**; the legacy overlay test passed on
  each card on main; the local input-math selection passed 15 tests
  (`rtx/market.log` / `amd/market.log`: "validation complete, wet
  return identical" on both).
- Night Market: lettering, reflections and the wet-ENTRY in-memory
  re-capture passed on both devices at 1280×720 (REVIEW.md "Visual
  scope"; previews + per-market logs retained in the package).
- **Platform line (the washer law):** the macOS evidence is HOSTED
  macOS CI only (`ci.json`: runs 50582659016 and 50611209930, each 28
  jobs incl. the `macos-15` legs) — **NO new physical Mac session took
  place**, and this record claims nothing beyond the hosted witness.
- **E6-5 STAYS CLOSED** (the desktop ruling's own line, "Keep E6-5
  closed"): the signed E65 PIXEL-IDENTITY VERDICT: PASS
  (`E65-OWNER-DECISION.md`, #291 `40c77918`, [RULINGS.md](RULINGS.md)
  2026-12-18 entry) stands un-reopened; nothing in this wave touched
  the rig or its scope.

### 4 · The #332 state law

The row records NOTHING about a merge until the owners' actual merge
happens. Current recorded state (gh + local, 2026-12-20): PR #332 OPEN,
head `c7133f9db79cf9becc087357e94b19f00605aef1`, `mergedAt` null; the
composed tree `4b49de35685ba75cf7d7214df635ab46baeb2a09`
(`git merge-tree --write-tree 9a36ce5c c7133f9d`, exit 0 — reproduced
on the pod); the desktop's composed checks are cited where they live
(the retained package), not re-claimed here.

### 5 · Evidence chain for THIS record (every check: command + exit + tree)

Tree for all legs: the branch `ee/replay-control-records` at push
(off main `9a36ce5c`, tree `639ab19df0fbd3fa953e1a0afc7fced9467fd98a`);
raw logs at `~/.local/state/opencode/rec-evidence/`; builds targeted at
`/tmp/opencode/target-rec` (CARGO_TARGET_DIR), CARGO_INCREMENTAL=0,
-j4.

| Leg | Command | Exit |
|---|---|---|
| fmt | `cargo fmt --all -- --check` | 0 |
| clippy | `cargo clippy --locked --workspace --all-targets -j4 -- -D warnings` | 0 |
| lib replay battery | `cargo test --locked -p engine-slice --lib` | 0 — 800 passed, 3 ignored |
| replay_seek | `cargo test --locked -p engine-slice --test replay_seek` | 0 — 21 passed |
| fixture + transfer | `cargo test --locked -p engine-slice --test replay_fixture --test replay_transfer` | 0 — 5 + 14 passed |
| count-gate | `bash scripts/ci-count-gate-selftest.sh` | 0 — all cases green |
| docs gate + register drift | `bash scripts/ci-docs-gate.sh` (RUSTDOCFLAGS=-D warnings) | 0 — all cases green, all marked claims green |
| doc-trio | `cargo doc --locked --workspace --no-deps`; `cargo doc --locked -p engine-slice --no-default-features --no-deps` | 0 + 0 |

**What this wave did NOT touch:** the D2R-KIND2 file (lane A), the
residency module (lane B), the isolation-research harness (lane C), the
#332 sampler surface (`renderer.rs`/`corner.rs`/`render_corner.rs`/
`render_mip_levels.rs` — ZERO bytes), pins and selftest mirrors (no
pin moved; the new batteries are the count ADDITIONS the composed-head
hop will measure: +6 lib tests, +1 replay_seek test expected),
dependencies (none), and live behavior (Part 1 is tests + measurement;
Part 2 is records).
## C2-REPARENT-EVIDENCE-GAP — the matched-family table + the three position-rule candidates + the false-accept/false-refusal census (2026-12-20, lane-recorded on `ee/reparent-evidence` off main `9a36ce5c` = the #341 merge; the orchestrator's desktop-handoff wave BATCH C dispatch — the owner D3 ruling: "FUND THE NEXT EXPERIMENT, KEEP THE CURRENT RULE … TEST GENUINE ERRORS AT THE SAME SCALE BEFORE RELAXING ANYTHING", the adopted brief's batch-C task list verbatim)

**What this is**: the C2 lane's deliverable — the REPARENT EVIDENCE GAP
closed as a MEASUREMENT RETURN: matched PRESERVABLE and GENUINELY-DAMAGING
family pairs at the origin and at large offsets INCLUDING 2⁴⁰, the
WHOLE-SCENE translation CONTRASTED with large-LOCAL offsets, THREE
candidate position rules (the ratified per-axis absolute / the relative /
the coordinate-aware) scored against the isolated saved-form reconstruction
with independent comparator legs, FALSE ACCEPT and FALSE REFUSAL counted
SEPARATELY per rule per family, the undo/redo transitions and the one-ULP
neighbourhoods probed, and the enumeration scan audited under AGENTS
priority 3 — parent-edge reads counted ALONGSIDE transform calls as the
unrelated population grows. DIAGNOSTIC ONLY: the LIVE matrix semantics,
the absolute 1e-3 position rule and every existing door stay BYTE-IDENTICAL
at this head (the crates diff is ONE pure-insertion hunk inside
`scene.rs`'s `cfg(test)` module — the frozen prefix diff-proven; the
production reparent in `service/edits.rs` and every other production
surface untouched), NO new cutoff number (the 1e-3 anchor IS the D3REC
anchor; the coordinate-aware floor `1.0` is the candidate's own scoped
form, RETURNED for the owner, never proposed for enforcement), no pin
edits, no renderer bytes, no dependencies, no build edits. The nine
frozen `trsexp_d3rec_*` witnesses' figures are re-derived through the
new battery's entries where the study pins them (the corridor set, the
recorded swing digit, the (2,1,1)×45° boundary, the cancel-parity class) —
the frozen test bodies themselves UNTOUCHED and green.

**The table's shape** (the evidence battery `trsexp_c2_matched_pairs_score_three_position_rules`):
46 cells — 23 origin + the same 23 at the whole-scene 2⁴⁰ shift (the
dyadic frame `2⁴⁰·(1, −½, ¼)` rides EXACTLY through the translation-only
door's arithmetic, isolating the reconstruction path's own reading) — over
three ground-truth classes: PRESERVABLE (14+14), ADMITTED-CEILING (2+2,
the study's x_w = 1e-3 corridor cell at both rolls), GENUINE-DAMAGE (7+7:
the shear ladder at ±roll, the offset-grandchild swing at ±offset-sign,
the mirrored attacker at ±roll, the (2,1,1)×45° broken boundary — every
D cell's reading confirmed by the CLOSED-FORM amplification/swing law or
the study's pinned figures before its classification is read). The
five families: the uniform-power corridor (+ the pivot-offset arm), the
shear ladder, the descendant swing (X/Y/Z corridor + the owner's Y cell),
the reflection class (clean + the mirror attacker), the established
seven-cell pole-crossing list, the representability pair (quarter turn +
the boundary). Signs: roll ±, offset ±, pitch ±, the pivot quadrant, the
mirror pair. Both transform-call and parent-edge-read instruments ride
every population cell (the scan battery below).

**THE HEADLINE CENSUS (the two error classes SEPARATE, per the brief)**:
- **FALSE ACCEPTS: 0 of 42 opportunities** (the 14 GENUINE-DAMAGE cells ×
  3 rules) — every same-scale genuine error CATCHES on every candidate, at
  BOTH offsets: the owner-ordered first-class measurement. The 2⁴⁰ damage
  cells' POSITION legs read 0e0 on TEN of the fourteen cells (all seven
  shifted D cells included) — the damage there is PURELY dimensionless
  (the unit-invariance law carries the 9.048876e0 scale / 9.995e-1
  orientation breakage at every unit) — a POSITION-ONLY future rule would
  miss every one of them; the four-leg rule (the dimensionless trio + a
  position leg) catches all 14. The swing cells' position legs carry the
  macro displacement at both frames (4.999495e0 origin; 5.4970024e12
  shifted = the swing law × the frame's unit — the coordinate-side of the
  record's "bit-identical at every unit" finding, measured to 7 digits).
- **FALSE REFUSALS: 5 of 96 opportunities** (the 32 P/ceiling cells × 3
  rules): FIVE, ALL on the ABSOLUTE rule, ALL at the whole-scene 2⁴⁰
  frame, ALL position-ALONE artifacts (the recorded ulp-of-coordinates
  class — the uniform arms read 131072 = 2¹⁷, the descendant-corridor
  arms 32768 = 2¹⁵ and 131072; the dimensionless legs stay at the noise
  floor 1.79e-7 / 1.19e-7 everywhere): the D3REC record's one
  false-refusal class RE-MEASURED, now with the matched D arms proving
  the absolute rule's firing was NEVER load-bearing for real damage (its
  5 refusals are all artifacts; its 0 false accepts sit beside 14 legal
  catches — the trade is one-sided). The RELATIVE and COORDINATE-AWARE
  forms: 0 false refusals AND 0 false accepts at EVERY offset — the
  clean window holds across the whole unit band (worst legitimate reading
  2.23e-7, three orders under the anchor).
- The admitted-ceiling arms PASS all three rules at both offsets (the
  9.999984e-4 admitted band rides unit-invariantly through the 2⁴⁰
  frame) — the corridor's admitted property re-proven at the owner's
  unit extreme. The pole-crossing cells hold the frozen noise floor at
  BOTH frames (the seven established cells at 2⁴⁰: worst 1.79e-7) — the
  established pole cell's contract now measured at the large offset too.

**The live-door contrast battery** (`trsexp_c2_large_offsets_confront_the_live_door`,
the real op on the frozen row shape's builder): (a) the whole-scene 2⁴⁰
PRESERVABLE arm — the door ACCEPTS (its arithmetic rides the dyadic grid
exactly) while the reconstruction's absolute leg reads 3.2768e4 (2¹⁵
class, position-only) — the frame-slide separates on the frame: the
artifact is the reconstruction path's alone; the relative and
coordinate-aware forms pass (5.96e-8). (b) the whole-scene 2⁴⁰
GENUINE-DAMAGE arm — the door ACCEPTS (translation-blind, as the record
establishes) while the reconstruction catches it on the dimensionless
legs at 9.048876e0 with the POSITION exactly 0e0: the owner-ordered
genuine error at the same scale, through the LIVE door's own scene — the
cell the wave-2 record existed for, now at 2⁴⁰. (c)+(d) the author1-d
cancellation class at the canonical and the 2⁴⁰-scaled magnitudes — the
door REFUSES both (installing nothing, bit-exact, re-proven); the
reconstruction's dimensionless legs read EXACTLY 0e0 (the pure-translation
geometry) and its absolute leg fires in THE SAME class (3.125e-2
canonical; 3.435974e10 = 3.125e-2 × 2⁴⁰ at the scaled arm — the
cancellation error scales exactly with the unit) while the relative form
stays clean (6.81e-8): DOOR-BINDING parity re-proven at both magnitude
bands — and the honest trade it carries: the absolute position leg is the
ONLY candidate that tracks the live cancellation refusal; the relative and
coordinate-aware forms ADMIT that class (6.81e-8). Whether the future
rule KEEPS the ratified cancellation refusal is the owner's explicit
decision point (the D3 rec "never relaxed" was about the CURRENT door —
this lane measures what each candidate shape does with it, never relaxes
anything itself).

**The one-ULP neighbourhoods** (`trsexp_c2_one_ulp_perturbations_hold_the_rule_set`):
9 golden cells (one per family/class) × 4 construction targets (the
parent ratio axis, the child roll — the cell's own pitch for the pole
cell — and two child-local axes) × both bit directions: 71 probes
executed, 1 SKIP named (the zero-valued reference's neighbours are
denormals/NaN — outside the finite-normal contract). EVERY rule-set
verdict HELD (zero flips on a 1-bit input step — the candidate rules and
every arm's PASS/CATCH classification are ulp-stable); worst figure
deviation 1.9073486e-6 (the damage cells' own law-sensitivity at 2⁻²³
input perturbation), inside the corridor's separation band by four
orders.

**The undo/redo transitions** (`trsexp_c2_undo_redo_transitions_keep_the_scores_stable`,
presentation-gated with the history stack): through the frozen pattern
(door op → close → reopen — the journal's pair walk carries the recorded
pair → undo → redo) with the new parent OFF the old one's coordinates (a
real translation fact rides every accepted op): the accepted arms'
undo/redo restore the parent ref + local triple BIT-EXACTLY and the
isolated scoring panels (all eight figures per member as bits) return to
the pre-op and post-op panels BIT-IDENTICALLY — the metric readings do
not drift across the op cycle. The refusal arm: both fields bit-exact in
memory AND durable, no history step, panel unchanged.

**The population scan (AGENTS priority 3 — the bounded-composition
claim's full evidence)** (`trsexp_c2_population_scan_counts_edges_not_transforms`):
N ∈ {0, 2048, 16384} over the frozen affected configuration with the
unrelated population POISONED (sentinels — a real read would surface):
THE OWNER-CITED INSTRUMENTATION REPRODUCED EXACTLY — transform-composition
calls = 6 at EVERY N, unique composed ids = 5 (the affected set exactly),
parent-edge reads 10 → 4106 (the record's own pair), EXTENDED one decade:
32778 at N = 16384 (= 2 passes × (5+N), the production door's own
subtree-marking shape's census); the figure panel BIT-IDENTICAL across
every N; every figure finite. The timing ladder prints for the record
(medians 0.035 → 2.817 ms, p99 0.047 → 2.872 ms, 32 samples — no timing
assert: environment noise is not the subject). THE AUDIT (priority 3):
the reconstruction's ARITHMETIC is flat in the population (composer calls
and the touched set demonstrably constant); the ONLY O(N) term of the
whole path is the member scan's parent-EDGE reads — inherited UNCHANGED
from the production door's own marking shape (the same adoption law,
verified side by side: `subtree_members` in `service/edits.rs`). An
adjacency index would flatten the scan to O(depth); that is a SEPARATE
owner-gated design decision (a performance landing with its own
measurement — not this lane's, not proposed as an enforcement change).

**RECOMMENDATION (returned for the owner; nothing enforced)**: the
COORDINATE-AWARE position form — `Δ ≤ 1e-3 · max(1, |orig|, |rebuilt|)`
per axis — beside the ratified dimensionless trio, is the candidate that
earns the owner's stage: clean window across the whole measured band
(0 false refuses / 0 false accepts over 46 cells × 3 rules; worst
clean-window position reading 2.23e-7 against the 9.05-class damage —
the dimensionless legitimate worst stays the corridor's own 1.79e-7, and
the admitted-ceiling arm's 9.999984e-4 sits sub-anchor by design),
unit-safe at the
owner's 2⁴⁰ extreme, AND identical to the ratified per-axis class below
|coordinate| = 1 (the floor keeps the live door's own behaviour at unit
scale — the relative form's denominator degenerates there, the design
inference this battery's all-|coord|>1 cells bracket but do not probe:
its floor-side advantage is reasoning, recorded as such). The RELATIVE
form measures equivalently across this battery (identical verdicts on
every cell — the forms separate only below unit coordinates) and stays
cleaner at the cancel-parity class, but carries the degenerate-denominator
risk at tiny coordinates unmeasured here. The ABSOLUTE form earns no
stage as the future rule's shape — its 5 false refusals are ALL artifacts
(the recorded units finding re-measured) while its only discriminating
behaviour (tracking the live cancellation refusal) is a CURRENT-DOOR fact
the owner may choose to keep explicitly rather than inherit implicitly.
And the dimensionless trio's retention is FORCED by this battery
independent of the position shape's choice: TEN of the fourteen genuine
damage cells read EXACTLY 0e0 on every position leg — including ALL SEVEN
at the 2⁴⁰ frame — the same-scale genuine errors live wherever the
position leg cannot see. No physical-rerun flag on any cell: every leg
ran on the pod's Linux x86-64 toolchain at 1.99.1 (fixed-order pure f32 +
the bit-portable house pair — the determinism pillar's cross-platform
claim applies; the owners' Windows confirmation gate rides any adopted
shape as standing practice).

**Gates** (all at the FINAL lane head, jobs=4, CARGO_INCREMENTAL=0,
target `/tmp/opencode/target-c2`, staggered against the sibling lanes per
the dispatch — logs `~/.local/state/opencode/c2-evidence/`, per-leg
unmasked exits in `gate-chain.log` + `final-legs-driver.log`; the doc
legs' first-pass failures were the lane's OWN unquoted `RUSTDOCFLAGS`
env in the gate script — fixed and re-run clean, recorded not hidden):
`cargo fmt --all -- --check` **0**; `cargo clippy --locked --workspace
--all-targets -- -D warnings` **0** (the first chain caught THREE
mechanical lints in the new battery — `.iter().nth()` → `.get()`, a
range-loop index, a type alias — closed, the frozen legs untouched);
`ci-count-gate-selftest.sh all-cases-green` **0**; the doc trio under the
CI-exact env: `ci-docs-gate.sh` **0**, `cargo doc --locked --workspace
--no-deps` **0** (RUSTDOCFLAGS=-D warnings), `cargo doc --locked -p
engine-slice --no-default-features --no-deps` **0**; the trs family
**34/0** (the baseline 29 + the lane's 5 — `trsexp_c2_*`, the count
delta the composed-head measurement takes from here); the `reparent`
filter **10/0** UNCHANGED (the lane's names carry no "reparent" substring
— membership-grep discipline); the frozen `trsexp_d3rec_*` battery
**9/0** (UNREGRESSED, the frozen bytes untouched — the prefix diff-proven
byte-identical at every stage); the full slice lib **800/0/3** (the
baseline 798 + the lane's 5 — FOUR platform-uniform witnesses + the
presentation-gated undo/redo witness) and the headless sqlite lib
**411/0/2** (the same surface minus the gated witness: default +5 /
headless +4 — the
composition measurement is the orchestrator's from these deltas; no pin
moved, no group-listing movement, no new binary).

**The return**: this lane RETURNS the table, the census and this record
for review — the LIVE matrix-recompute stage, any position-bound shape,
the cancel-parity keep-or-drop decision, and the scan-flattening
candidate are SEPARATE owner-gated steps. The deliverable touches no
live byte, proposes no cutoff for enforcement, and leaves every door,
threshold, pin and frozen witness exactly as the record found them.

---

## LANE: experience-connect — bind one generated sign through the assignment door; one command, two surfaces, a real fresh reopen, and the pixels that prove it (2026-12-20, branch `ee/experience-connect`)

**The question this lane answers.** The SIG cold-start battery proved
the recovery law (a reopened project alone names its active sign
assignment) and D2A proved the storage gate, but NO USER COULD BIND a
sign through a durable operation, and nothing had witnessed the binding
at the pod's real viewing resolution. The charter: ONE complete flow —
bind, save, genuinely reopen, and see it draw identically from a
scripted client and from the human surface — with honest controls, not
breadth.

**The bind operation (no new mechanism — the ONE proven door).**
`ProjectService::bind_sign(object, sign)` (service/edits.rs) composes
exactly the two journaled doors the active-sign cold-start battery
proved: a NEW single-reference definition named `"<object name> sign"`
commits through the composition boundary (the D2A law gates the newly
introduced reference — stored envelope first, always), then the
object's instance pointer switches in its own revision. The sign never
also rides the object's attach set (the two-door ambiguity the recovery
law refuses). Rebind = the same command with a different existing
identity; the superseded definition stands in the document as history
that nothing instantiates. Durability is carried honestly (a
non-Accepted pointer append surfaces as the typed `ServiceError::
Durability`). HISTORY-SLOT DISCOVERY and the M5 assignment-op were NOT
needed and NOT touched — the recovery law names the active assignment;
the history is never read by the binding path (the owner-held
conventions stand).

**One command, both surfaces (the identity is the claim).**
- Scripted: `--app bind-sign <dir> <object-id> <sign-hex>` (main.rs) —
  fresh process, typed parse pass (the SHELL-01 shared value-take leg
  extended to the new arm), witness success line.
- Human: the hub's bind form (hub/bind.rs + hub.rs actions B/Enter/Esc
  + the BIND_BUTTONS table) — the import form's own modal law (form
  owns keyboard AND pointer; Enter commits, Esc discards; structural
  edits refuse while live; `NavGates.import_live` GENERALIZED to
  `modal_live`, doc updated — the honest name for the shared gate).
  Target = outliner selection, fallback first object (the import
  flow's P0-EDITOR-2 law).
The dual-surface witness (`experience_connect::
the_scripted_arm_and_the_shared_command_produce_the_same_binding`):
two identically-authored projects — one bound in-process (the human
surface's exact call), one bound by the REAL BINARY's arm (a fresh
process per bind) — produce IDENTICAL binding witnesses from their own
fresh reopens (minted definition IDs, `"<object> sign"` names,
single-reference sets, attach sets) and answer typed refusals with the
same sentence. The BINDING is compared, never the sqlite container
bytes.

**The device battery at the pod's real viewing resolution (1280×720 —
Night Market's own extent).** `tests/render_street_product.rs`'s new
`experience_connect` module: the flow authors five lot objects with the
seven shared surfaces (attach door) and five EXISTING generated sign
faces (A1 door), binds every lot's own face through the shared command,
closes; a fresh reopen names every binding active, binds the scene with
the STORE as the only texture source, and draws. The laws, MEASURED on
the vendored lavapipe (SOFTWARE-labeled via `device_note`; the capture
machinery UNCHANGED, sized to the window extent):
- ARRIVAL VISIBILITY: the bound band dominates the close pose
  (>20 000 solved pixels; anti-vacuity for every claim below).
- CONTAINMENT (the rebind: lot 2 → face 3, the same command): changed
  pixels 321 146 (arrival) / 1 288 (overview), ZERO outside the bound
  band's +1 dilation at BOTH poses; 5 712 neighbour-band pixels
  byte-identical across the swap.
- UNIFORM CONTROL: at the look-away pose (every lot behind the camera)
  the rebind changes ZERO pixels — the containment claim is
  non-vacuous because this holds.
- LEGACY CONTROL: an independent `ground: None` attach of the same
  store-bound row (the street's historical dry shape) draws BYTE-
  IDENTICAL to the wet-capable program's dry frames at both poses —
  the `GroundPlan` is inert data until a frame asks `wet`.
- LETTERING: the C4 close oracle (tolerance 2) against the STORE's
  bytes at the safe pixel, plus the ink/gap contrast law across the
  texel-centred band — classes FACE-DERIVED (the face's own lit range
  [41, 144], mid-split; absolute thresholds misread the dark palette —
  the first measurement run caught that): ink 7 284 px (mean 68,
  p90 89) vs gap 10 855 px (mean 106, p10 93) — separated
  distributions.
- REFLECTION: Night Market's brightened-lower-quarter law at this
  extent: 50 966 lower-quarter pixels return light (bar 5 000,
  pod-calibrated — INFERRED from measured runs, not an analytic law);
  wet frames reproduce byte-identically. Validation errors 0 in every
  session. The projection mirrors for the wider window live in the
  module (`common/street.rs` stays byte-frozen — three batteries share
  its 256 law).
The wet pair rides the existing public surfaces (`SceneProgram.ground`
= `GroundPlan`, `SceneFrame.wet` = `WetFrame`, the post-chain carrier —
Night Market's driving form): ZERO renderer bytes.

**Preservations witnessed, not asserted.** Night Market untouched
(example battery byte-identical at base and head); its `--check` rig
re-run green on the same vendored ICD (exit 0: 27 269 brightened
pixels, ORBIT/MISO/KITE/LUNA/HACHI lettering contrast, "validation
complete, wet return identical") — log in the lane's evidence
directory. The workflow strip was not touched; its lib battery (JSON
double-run determinism + key-script routing) ran green inside the full
sweep. The SIG/D2A batteries ran green unchanged (the recovery-law
helpers' visibility was WIDENED `pub(super)` for reuse — bodies
untouched).

**Decisions taken (recorded per the tie-break law).**
1. The hub's success line stays SILENT (like import) — the binding's
   witness is the reopened document, not the widget; the scripted arm
   prints the witness line (a scripted client needs one).
2. `KeyRoute::BindEntry` is a NEW variant (not a reuse of
   `ImportEntry`): the battery can name which modal consumed a key.
3. The dual-surface comparison is the BINDING WITNESS, not container
   bytes (the storage encoding is not the contract; the reopened
   document is).
4. The lettering classes derive from the face's own lit range —
   absolute luma thresholds are a palette assumption the measurement
   refuted (first run: 15 616 ink / 0 gap against a [41, 144] face).
5. The wet pair poses on the receiver's plate (`wet_pose`, eye z = 14)
   — a reflection must land ON screen to be counted; the arrival /
   overview / look-away poses stay the containment law's.

**Gates** (all at the final lane head, `CARGO_TARGET_DIR=/tmp/opencode/
target-exp`, `CARGO_INCREMENTAL=0`; logs `/tmp/opencode/exp-evidence/
gate-chain.log` + `~/.local/state/opencode/exp-evidence/`):
`cargo fmt --all -- --check` **0**; `cargo clippy --locked --workspace
--all-targets -- -D warnings` first pass **101** (one lint in the
lane's OWN device leg — a needless index loop; fixed and re-run clean
**0**, recorded not hidden); headless clippy
(`-p engine-slice --no-default-features --all-targets`) **0**;
`bash scripts/ci-count-gate-selftest.sh all-cases-green` **0**;
doc trio CI-exact (`RUSTDOCFLAGS=-D warnings`): `scripts/
ci-docs-gate.sh` **0**, `cargo doc --locked --workspace --no-deps`
**0**, `cargo doc --locked -p engine-slice --no-default-features
--no-deps` **0**; `engine-slice --lib` full **812 passed / 0 failed /
3 ignored**; `cli_corpus` full **30/0**; `render_street_product` pure
**18 passed / 9 ignored**; the full `--ignored` device sweep **9
passed / 0 failed** (all device legs, this pod's vendored lavapipe);
`night_market --check` **0**. The post-lint-fix device re-run of the
new leg reproduced its measurements byte-for-byte (lettering
7 284/10 855, brightened 50 966).

**Count families crossed** (measured at head vs base, reported per the
lease — NO pin or selftest-mirror edit): engine-slice LIB **+3** legs
(scene/assets.rs 42→44 service-command legs, hub/battery.rs 60→61
human-surface leg); cli_corpus **29→30** (+1 arm leg, 1 existing
SHELL-01 leg extended — that extension does not move the count);
render_street_product **24→27** (+2 pure, +1 `#[ignore]`d device leg;
the binary's ignored total moves 9→10). Projection for the gate (for
the orchestrator's measured re-pin, not claimed here): expected
1 281→1 287, ignored 76→77, results 69 unmoved (no new binaries).

## Desktop market recovery and presentation · 2026-12-21

Will adopted the desktop review at a73027fa. The five D2A items in
D2R-KIND2-STORAGE-REPAIR section 9.12 stand at their documented scope.
Headless validation establishes the identity and domain floor. It cannot
certify decoded pixels. Public import, migration and valuable data remain
held. The existing cancellation refusal and live reparent law stand.

On codex/market-edit-and-recovery the sign command now publishes one
successor instead of two journal revisions. New activations recheck held
identities. Unchanged healthy retries reuse the active definition. Old
projects remain openable. A switch retains superseded definitions, so
alternating switches still require a history policy. The asset-only command
does not add a generic editor undo operation.

The plain benchmark reuses the renderer. The wet Night Market rebuilds it
because reflection and post resources bind the previous scene. Keep that
replacement guard. The measured route is a generated fixture and does not
time the wet market. Setup and edit spans include the first corresponding
submission and event pump. Process launch is outside both.

Windows evidence in the desktop handoff, each listed run exit 0:

- 06dde279, tree 3d225d8ab18744fc35373322b86ecea186b4c8e6.
  `cargo test --offline --locked -p engine-slice --lib app::` and
  its `--no-default-features --features sqlite` counterpart.
- e96dba61, tree 2cf92f07cf8c2220a9d305c8ff7494da052df6f1.
  `cargo run --offline --locked --release -p engine-slice --example night_market -- --check-market NEW_DIR`
  on RTX 5070 Ti and integrated Radeon. KITE to PULSE and back, cold
  reopen, isolated neighbour, dry paving and wet reflection verified.
- c03d596c, tree 5e9ebd49f33888b44823824b1de2f635c9742456.
  `cargo fmt --all -- --check` and
  `cargo clippy --offline --locked --workspace --all-targets -- -D warnings`.
  The release measurements preceded removal of one unused test import.
  The packaged measure-clean.ps1 and verify-evidence.py record all trials.
  No test pins changed. Hosted and composed gates remain with the pod.

## After Rain and desktop review corrections

Desktop candidate based on #350 at `32c92db2`. A sign operation must
preserve an unrelated assignment until explicit detach. Editing the
visible sign draft invalidates a selected preset. Keep strict episode
bounds covered in both profiles and keep the debug assertion test where
debug assertions run. For tiny repacks the Windows timer sometimes
returned zero. Time equal batches on the two legs and retain the
positive-time check. This changes the census method, not production
repack behavior. Do not pool tiny-case results with older reports.

At `bbcfdafc` (tree `f5fe12cc3d78230200aa3a35153e76dcc2f81a43`),
`cargo test --offline --locked -p engine-slice --lib` and the same
command with `--release` each exited 0 on Windows (814 passed, 3
ignored). An earlier release run exposed the timer issue. No pin moved.

Keep the original Night Market as a reference and offer the detailed
street in the example alone. Replacing the baseline would lose the
comparison. Batching static scenery avoids a new renderer contract at
the cost of coarse visibility and no independent motion. The five shop
faces remain project-backed in project mode. Spill lighting is baked.
Space toggles reflections. No saved scenery schema or default changed.

Windows, `eb55377a` (tree `77e3e62fb981a616864e29e0d069037be330eb55`).
`cargo test --offline --locked -p engine-slice --example night_market`
exited 0 (3 passed). Build with `cargo build --offline --locked --release
-p engine-slice --example night_market --bin engine-slice`. Run
`target/release/examples/night_market.exe` with `--rain` to explore,
or `--rain PROJECT` after `--new-market PROJECT` to edit a disposable
project with Tab. `--check-rain NEW_DIR`, `--check NEW_DIR`,
`--check-market NEW_DIR` (distinct fresh directories) and `--district 8`
all exited 0 on both the RTX 5070 Ti and integrated AMD Radeon Graphics.
`--capture-rain PROJECT NEW_DIR` exited 0 for each of Kite, Pulse and
restored Kite. All six original Kite views returned byte-for-byte on
each device after rebinding. The 8 baseline and 7 market controls per
device matched the previous desktop captures.

At that same tree, `--bench` and `--bench-rain` each exited 0 five
times per device, alternating which ran first. Set `NIGHT_MARKET_SAMPLES`
to a new empty directory per run for CSV output. At 1280×720, discard
48 frames per leg and pool 5 × 480 samples per counter. Select the sorted
index nearest to q × (n − 1), rounding halves up. Wet walk GPU timestamps
and time inside the CPU draw call in ms follow. These clocks have separate
sample sequences. Neither measures end-to-end gameplay latency.

| Device | Example | GPU p50 / p99 | CPU p50 / p99 | Reported texture bytes |
| --- | --- | --- | --- | --- |
| RTX 5070 Ti | Original | 0.0582 / 0.0700 | 3.5666 / 3.8846 | 3,917,824 |
| RTX 5070 Ti | After Rain | 0.0693 / 0.0757 | 3.5683 / 3.9084 | 15,605,760 |
| AMD integrated | Original | 2.4792 / 2.5746 | 3.5690 / 3.8267 | 3,646,464 |
| AMD integrated | After Rain | 2.9351 / 3.0894 | 3.5707 / 3.8574 | 15,794,176 |

The authored scene moves from 16,140 triangles in 7 draws to 49,566
in 9. Texture footprint is the first scaling concern. This is one static
street and a different picture by design. No speedup, full-city budget,
cross-device pixel equality or new hardware floor is inferred.

## After Rain control-plane truth-up · 2026-12-21

- #332 is merged at `a0bd3ee2b8c39b5d1cdbbe4e0f08a692a3ac9074` from
  `e49f8fbea6e8ea4dfa03b84524c94b1064889b18`. Earlier OPEN sampler rows are
  historical; the merged ordinary attach path selects `PerMaterialSamplers`.
  This is not a new public compatibility promise.
- #350 remains OPEN at `32c92db23fc07f8ae90f81972b8b3dd395d823db`, and
  `codex/rain-street` is `5330a6b3de441abc8782c5ec81861fda55468b81`.
  The composed `d5851b5e` candidate received independent REQUEST-CHANGES:
  split pending-buffer ownership and post-submit quarantine, late-duplicate
  attempt accounting, fail-closed pair validation, district fixture/visibility
  evidence, stale control-plane records, the release comment, and the baked
  atlas role. Corrections remain candidate work until reviewed and qualified.
- The late-duplicate forensic history law is unchanged. A committed-only
  history law or a new physical-attempt counter requires OWNER-RATIFICATION;
  no history erasure, default residency flip, public renderer interface change,
  import rollout, migration, purchase, or valuable-data action is authorized.
- Pod Vulkan evidence is SOFTWARE lavapipe correctness/census evidence only.
  Physical performance and visual sign-off remain owner-rig work.

## After Rain post-merge truth-up · 2026-12-22

- The owner authorized the exact #351 merge and disposition of superseded #350.
- #351 was marked ready and merged with head-match protection from `a4c88b9abe5ea2683eeb4e1945d9f6a36fa76596` into `main`; merge commit: `e1d25f8b9742f0a6eb8b1b5f8a0b0137eacc9b27` (parents `a0bd3ee2b8c39b5d1cdbbe4e0f08a692a3ac9074` + `a4c88b9abe5ea2683eeb4e1945d9f6a36fa76596`).
- Fresh independent reviewer NANO-3 returned APPROVE at the exact head, and hosted CI run `50912633772` completed with 28/28 success. The earlier candidate wording in the 2026-12-21 truth-up is historical.
- #350 head `32c92db23fc07f8ae90f81972b8b3dd395d823db` is an ancestor of the new `main`; GitHub therefore marked #350 MERGED automatically. The requested close action became unnecessary and was not retried after GitHub reported the PR was no longer open.
- This records the landed implementation and review/qualification state only. The late-duplicate forensic history law remains unchanged: a committed-only history law or a new physical-attempt counter still requires OWNER-RATIFICATION. Physical-rig performance and visual sign-off remain owner-rig work. No rollout, migration, purchase, dependency change, public compatibility promise, or valuable-data action is authorized by this truth-up.

## Desktop decisions after PR 353

### Session snapshot classification

D2-F-32 landed in #353 at `7e1a35cb`. Its tree
`a5a24b69f369338065033a7abd64125a9c824b84` equals the reviewed
`43d747c7` tree. Decoded domains share the slash-delimited predicate.
The raw recovery recognizer intentionally retains its broader prefix
and separate length checks. Combining them would change how recovery
handles near misses. The supported legacy domain is unchanged.

Windows results on that tree, all exit 0, with
`cargo test --locked --offline` and these arguments:

- `-p engine-persist` (834 passed including integration and documentation)
- `-p engine-persist --features composite-test-fixture --test composite_append` (6)
- `-p engine-slice --test composite_safety` (4)
- `-p engine-slice --test session --test composite_corrective --test composite_default_off --test composite_fence --test composite_final --test trace_session_policy` (39)
- `--release -p engine-persist --test composite_manifest --test dark_reachability -p engine-slice --test composite_safety` (32)

### Failed upload history

Retain the existing forensic record of real attempts. The alternative
of counting only published resources would lose evidence of work already
performed. Do not add a second counter without a concrete consumer.
At `6a963da2`, tree `d87c45cdbacd7aded5d30832dd0db2102bb9afdb`,
`cargo test --offline --release --locked -p engine-renderer --test residency_history -- --ignored --nocapture --test-threads=1`
exited 0 (7 passed per adapter on RTX 5070 Ti and integrated AMD Radeon
Graphics). The late duplicate fixture moved recorded identities and
uploads from 13 to 14 with 13 live identities on both. Keep default
residency and all existing limits. No history cap or data migration.

### Compact After Rain pavement

At `42ea0f7a` (tree `7bf1d59d50ab66e63fd8a3bf4afe8ba9689586c5`),
prefix an After Rain command with `--compact-road` for a 1024×320
pavement. The default remains 2048×640. A direct linear-light box filter
samples the original procedural coordinates without allocating the full
base. Generating the full chain and discarding its first level would
create an unnecessary temporary copy. Changing the default would
sacrifice near-camera texture detail. The new test compares every
retained level against the renderer's full chain, byte for byte.
The final rendered images intentionally differ between quality settings.

Windows commands below exited 0 on this tree. Build once, then run
the executable on each selected adapter. Use fresh directories per
capture and a separate empty `NIGHT_MARKET_SAMPLES` directory for
every benchmark invocation.

```text
cargo test --locked --offline -p engine-slice --example night_market
cargo build --release --locked --offline -p engine-slice --example night_market
target/release/examples/night_market.exe --check-rain FULL
target/release/examples/night_market.exe --compact-road --check-rain COMPACT
target/release/examples/night_market.exe --new-market PROJECT
target/release/examples/night_market.exe --compact-road --capture-rain PROJECT RELOAD
target/release/examples/night_market.exe --bench-rain
target/release/examples/night_market.exe --compact-road --bench-rain
```

Five example tests passed. Six full views per adapter matched the same
adapter's `6a963da2` reference captures. All six compact project reloads
per adapter matched their generated counterparts. At 1280×720, compare
four alternating pairs per device, 48 warm-up frames and 480 observations
per wet or dry leg. Pool each counter separately and use the nearest
sorted index to q × (n − 1), rounding halves up. Values below use
the wet leg, 1,920 samples per counter per row. GPU timestamps retire
asynchronously. CPU draw times can include pacing.

| Device | Road | Texture bytes | GPU p50 / p99 ms | CPU p50 / p99 ms |
| --- | --- | ---: | --- | --- |
| RTX 5070 Ti | Full | 14,026,752 | 0.1474 / 0.3352 | 5.5595 / 11.5639 |
| RTX 5070 Ti | Compact | 8,783,872 | 0.0894 / 0.3195 | 5.5633 / 11.3514 |
| AMD integrated | Full | 13,828,096 | 3.3587 / 3.8544 | 5.5624 / 11.2494 |
| AMD integrated | Compact | 8,585,216 | 3.3575 / 3.8240 | 5.5601 / 11.2565 |

Reported texture bytes fell by 5 MiB on each adapter. The same
49,566 triangles and nine draws remain. Near-camera markings soften.
These are attachment texture bytes for one scene. Neither total process
memory nor any city-scale savings follow from these numbers. No general
speed improvement is claimed. Use full detail as the review reference.

## Night counter asset study

At `3a300053`, tree `2acd332e3d1dd1b1f97ffac85fd3623a6fe47b80`,
the Night Market example accepts `--shops` before an After Rain command.
[The asset and source](../../examples/night-counter/README.md) use the
existing GLB subset. The asset is embedded in the example. A single
import per scene build supplies the positions, split normals, UVs,
scalar material and index order. The example paints the albedo sheet
and maps the three lightboxes per shop into it. The translated copies
are expanded into one flat draw, including its reflected role. The six
placements share a single texture and material, with six copies of the
geometry. The simple reference fixtures and persistent project format
retain their roles. Only signs come from the project.

This option bundles counter replacements, new clothing and a baked
contact mask for the static poses. The 2048 × 128 one-byte scratch
mask exists during pavement construction only in shop mode. Compact
pavement samples the same shaded coordinates before filtering. The
result is inappropriate for moving characters without changing how
the contact shade is computed. Retain the ordinary street as the
default. A dynamic lighting pass, a general material importer and a
production instancing contract each need separate evaluation.

### Reproduction

The following commands exited 0 on Windows on that tree.

```text
py -3 examples/night-counter/build.py --check
cargo fmt --all -- --check
cargo clippy --offline --locked --workspace --all-targets -- -D warnings
cargo clippy --offline --locked -p engine-slice --example night_market --no-default-features --features presentation -- -D warnings
cargo test --locked --offline -p engine-slice --example night_market
cargo test --locked --offline -p engine-slice --example night_market --no-default-features --features presentation
cargo test --release --locked --offline -p engine-slice --example night_market
cargo build --release --locked --offline -p engine-slice --example night_market --bin engine-slice
```

The asset is 125,932 bytes with 3,588 vertices and 1,710 triangles.
Its SHA-256 is `3ee73dba15e75803b79d8898eb692eb82fbd025d8505af072e6efeaac08dc3fe`.
The three example test invocations passed 7, 6 and 7 tests respectively.
The build includes no new dependency or change to the test count pins.

On each adapter, run `target/release/examples/night_market.exe` with
`--check-rain NEW_DIR` for each prefix in the table below, using a
fresh output directory. The two existing settings matched the six prior
RGB images per setting and device at `42ea0f7a`. Run `--new-market DIR`
in a fresh location. Take `--shops --capture-rain DIR NEW_DIR` captures
at creation, after changing Kite to Pulse and after restoration, using
`target/release/engine-slice.exe --app bind-sign DIR OBJECT HASH` and
`--app active-sign DIR OBJECT` with the identities from creation.
The kiosk changed. Both food-shop close-ups stayed identical. All nine
poses matched on restoration. A final project capture with
`--shops --compact-road` matched generated `--compact-road --shops`.
These are separate-process CLI checks. They do not certify manual input.

For timing, use the same executable and each prefix with `--bench-rain`.
Rotate the starting row of the table by one each trial, using a new
empty `NIGHT_MARKET_SAMPLES` directory per invocation. Four runs per
setting and device, 48 warm-up and 480 measured frames per dry and wet
leg at 1280×720. Pool 1,920 samples separately per counter, device,
setting and leg. Choose sorted index nearest to q × (n − 1), ties up.
The table reports wet GPU time in ms. Submission and GPU samples retire
in separate sequences. The reported byte counter covers all attached
textures. All 62 measurement and project commands exited 0.

| Prefix | RTX 5070 Ti bytes | GPU p50 / p99 | Integrated AMD bytes | GPU p50 / p99 |
|---|---:|---:|---:|---:|
| None | 14,026,752 | 0.1503 / 0.3363 | 13,828,096 | 3.3063 / 3.7866 |
| `--shops` | 14,853,120 | 0.1591 / 0.4248 | 14,684,160 | 3.4545 / 4.0256 |
| `--compact-road --shops` | 9,610,240 | 0.1600 / 0.3884 | 9,441,280 | 3.4315 / 4.0250 |
| `--compact-road` | 8,783,872 | 0.1476 / 0.3748 | 8,585,216 | 3.3150 / 3.8305 |

The detailed street has 66,784 triangles in 10 draws versus 49,566
in 9. These results cover a single resident street and a fixed walk.
They do not establish a production hardware floor or a city-scale budget.

## Marquee

Measured implementation `106dceb60e3f1781db7c73966301d6cb414dc759`,
tree `83bce02a3967c0494cc9c3d4343a954cf84d76a3`, Windows x64. Commands
in this section exited 0 except the named negative controls. The earlier
pavement and Night Counter entries describe their original snapshots.

### Admission and authoring

One checked immutable borrow now covers the Vulkan resource build.
The public owned snapshot remains available. The old path built and
discarded a snapshot twice. A borrow retains the checked primitive table
and prevents mutations until upload. This avoids copying texture planes,
cooked mips and the index stream for validation. The existing refusal
order and the post-submit quarantine remain in place.

`cargo test --release --locked -p engine-slice --example night_market -- --include-ignored --test-threads=1 --nocapture`
passed 17 tests. Five warmups and 100 timed calls per case, nearest ranks
50 and 99. The validation comparison measures one call on a prebuilt
compact indexed scene, excluding project load, source construction and
device work. Baseline uses the same measurement function with
`admit().map(drop)` on renderer `efcd1b34` (tree
`975b7226bb2811335e3450119dd083b406baccdf` plus the example measurement
harness, filter `measure_scene_validation -- --ignored --nocapture`).
Allocation peaks are thread-local requested bytes during that call.

| Street | Previous peak B | Borrowed peak B | Prior p50 / p99 µs | Borrowed p50 / p99 µs |
| --- | ---: | ---: | ---: | ---: |
| After Rain | 8,149,892 | 540 | 1051 / 1197 | 114 / 167 |
| Shops | 8,953,972 | 600 | 1230 / 1310 | 155 / 179 |

The one-draw control with 4, 65,536 and 65,540 packed vertices used two
allocations totalling 60 B each run. Scanning the vertices and indices
still takes work proportional to their count. Requesting an owned
snapshot on Shops still peaked at 8,152,124 B.

The editor and generator now share `gltf::import_for_store` and
`admitted_mesh_source`. Raw GLB registration was refused by the store
during development. Keep the existing tagged source identity and run the
real importer before registration. `--new-marquee DIR` writes six object
placements sharing one static mesh and one cooked finish, plus a cooked
cinema sheet through the sign service. The layout and trim interpretation
belong to the example. No schema, fingerprint, sampler default, dependency
or retention policy change. The test covers reopen, undo, redo, moved
contact shading and corrupted source refusal. Use a fresh directory.
Creation consists of multiple writes and an interrupted run may leave a
partial project.

### Geometry and filter choices

`--indexed` combines only adjacent ABC, ACD triangles inside a draw
when both repeated corners match in all 32 bytes. The uploaded buffers
must shrink. Host vector capacity is retained. The table below compares
in-place packing with the existing exact global indexer. The global
timer builds only the vertex and index buffers. Pair timing includes
draw metadata. Source cloning is outside both. The general method saves
a few more bytes, at higher construction cost here.

| Scene | Flat B | Pairs B | General B | Pairs p50 / p99 µs | General p50 / p99 µs |
| --- | ---: | ---: | ---: | ---: | ---: |
| After Rain | 4,758,336 | 3,767,016 | 3,759,400 | 235 / 276 | 8670 / 9521 |
| Shops | 6,411,264 | 5,107,840 | 5,070,656 | 290 / 400 | 10403 / 12331 |

`--cull` includes packing. Static groups use the actual referenced
positions. Rebuild after geometry changes. The existing planner scans
groups per view. For eight Marquee cameras the CPU plans covered
1,602,960 possible index positions per camera set. The two entries in each
cell are camera and mirror. Material ranges are planner output before
pass-specific role clipping. Four repeated sweeps allocated zero bytes
after warmup.

| Maximum triangles | Groups | Positions kept | Material ranges |
| ---: | ---: | ---: | ---: |
| 64 | 1053 | 558444 / 472974 | 231 / 252 |
| 256 | 271 | 660594 / 582222 | 143 / 145 |
| 1024 | 75 | 857202 / 789582 | 86 / 78 |

Use 1024 for this example to keep range counts near the 88 whole ranges
while skipping off-camera geometry. This is a fixed block, with six
copies of the placed vertices. It does not establish world streaming,
hardware instancing or population-independent culling.

`Renderer::new_with_post_filter` selects an optional five-fetch diagonal
edge blend at pipeline construction. `Renderer::new` keeps the native
path. Fine detail may soften. No history buffer or new render pass.
The two additional display-transfer variants bring the measured corpus
to 22 modules, 42 entry points and 49 authored shader files. The original
20 SPIR-V pins held. The two new digests came from the in-tree compiler
after `spirv-val --target-env vulkan1.0` on each new module, with no
naga qualification claimed. `cargo test --locked -p engine-wgslc` and
`cargo test --locked -p engine-renderer` cover the manifests, transfer
wiring, deterministic emission and pins. The latter also passed on
`cfc73933` (tree `89242268ec0620e6192eab26dd3a8baefb2372d4`).
On both desktop adapters the 121×75 CPU oracle had a worst error of
1/255, with 14 native pixels outside the filtered tolerance
(`cargo test --locked -p engine-slice --test render_post post_discriminator_asymmetric -- --ignored --nocapture`).
Only the negotiated surface was physically exercised.

### Desktop comparisons

Build with `cargo build --release --locked -p engine-slice --bin engine-slice --example night_market`.
Select one ICD per process with `VK_DRIVER_FILES`, an empty
`VK_IMPLICIT_LAYER_PATH` directory and the Windows SDL driver. Run
`night_market [options] --check-rain NEW_DIR` with validation, then
`--new-marquee PROJECT` and `[options] --capture-rain PROJECT NEW_DIR`.
Switch the printed object to PULSE and back to KITE through
`engine-slice --app bind-sign PROJECT OBJECT HASH`. Timings use
`[options] --bench-rain` without validation or capture. Set
`NIGHT_MARKET_SAMPLES` to a separate empty directory for each run.

Same-driver PPM equality passed 62/62 pairs per adapter. Nine views
each compare flat vs indexed After Rain and compact Shops. Eleven each
compare flat vs indexed Marquee, indexed vs culled, culled vs reopened
and reopened vs restored. Switching the sign changed six views including
the kiosk. All nine compact Shops views changed with the filter.
Every capture checked the wet return. No manual keyboard session or
cross-driver pixel identity is implied.

Five rotating trials per mode, 1280×720, 48 warmup and 480 recorded
frames per dry and wet leg, 48,000 recorded frames total. Each cell is
wet GPU milliseconds at nearest-rank median / p99 over 2,400 samples.
All rows use compact pavement. Desktop activity was not isolated and
a local build could overlap the last RTX trial. Small differences should
be rechecked before tuning defaults.

| Options | Integrated Radeon 2.0.353 | RTX 5070 Ti 621.47 |
| --- | ---: | ---: |
| Shops | 3.00628 / 3.28504 | 0.06458 / 0.07805 |
| Shops indexed | 2.97704 / 3.24664 | 0.06448 / 0.07818 |
| Shops indexed smooth | 3.06160 / 3.35456 | 0.06749 / 0.08093 |
| Marquee indexed smooth | 3.08260 / 3.36076 | 0.06778 / 0.08010 |
| Marquee culled smooth | 3.05252 / 3.35928 | 0.07085 / 0.08166 |

Culling moved the two medians in opposite directions. Leave these
switches opt-in. Marquee drew from 66,790 authored triangles, 11
materials and 5,108,296 packed buffer bytes. The measured texture
allocation was 11,276,288 B on Radeon and 11,316,224 B on RTX.
These results cover this scene and walk only. They exclude game
simulation, large-city streaming and a general hardware tier verdict.

## ORBIT and districts

PR [#357](https://github.com/Willpatpost/PostRust/pull/357) merged at `d586dc7c4b542cb24aa002d30074633c5217de64` on 2026-12-24T05:47:41Z after 28/28 successful checks at `34b2e4a69c0e3bb0d5cd34b420b38d62b0c9385e`. The normal merge commit has parents `5b3bdc9891aca0fc48b9470e9934944bce99ed73` and `34b2e4a…` and preserves tree `12901ba2f2decc6875d8bee124080971d11d0f0a`. Subsequent Foundations work requires a continuation PR; Will owns subsequent merges.

Review [#357](https://github.com/Willpatpost/PostRust/pull/357) integrates
the pod snapshot `ebccdc25` (tree `f1b10469bb286a42ce6d72fd953d5b8d477865ab`).
Use the [walkthrough](../../examples/night-counter/record_booth/INTEGRATION.md).
Two measured Windows trees are distinguished below. Commands exited 0
unless a refusal or earlier failure is stated. Neither tree changes a save
format, a fingerprint, a sampler default or a dependency.

### Asset and geometry choices

On `c78eed1d` (tree `017bc72d36fa55900e1bdb563f7b911548a9902f`),
`python examples/night-counter/record_booth/build.py --check` verified both
meshes, two sheets and their manifest. Both hashed text files use LF. The
previous artwork stamped the sign over four unrelated trim tiles, hid
the sleeves inside the bin, and faced the turntable lids downwards.
The revised generator reserves trim spans, checks radial lids, clears
the headphone stand from the wall and exposes the sleeves. Select full
or mid explicitly. Both retain the same shell. No automatic LOD.

The example keeps the existing direct, no-overwrite creation contract.
A staged rename conflicts with the journal's write-once location. Fault
tests exercise 20, 38 and 58 example boundaries for basic, Marquee and
ORBIT creation. Failure may leave a partial directory. Snapshots hash
every entry, deriving empty content from length for the locked Windows
sidecar. `cargo test --locked -p engine-slice --example night_market`
and the same command with `--release` both passed 37, ignored 5. At
the original snapshot three debug tests failed on Windows (exit 101).

For non-finite plane allowance, preserve the archived f32 sign comparison.
A wide tolerance had admitted a finite negative miss when extraction
overflowed. The original negative-X test also failed another plane, hiding
the difference. A positive-X control now isolates one plane with a single
ulp miss, its exact tangent, and five retaining planes. Keep the capped
allowance for finite scales and the strict containment check opt-in.
`cargo test --locked -p engine-renderer --test geometry_scaling finite_overflow`
failed with the new control before the fix (101) and passed afterward.

### Measured desktop walk

On the same tree build `cargo build --release --locked -p engine-slice
--example night_market`. Run the binary with `--compact-road --smooth
--cull --bench-rain`, prefixed by each table option. Three cyclic orderings
per GPU, 1280 × 720, 48 warmups then 480 samples each dry and wet, fresh
`NIGHT_MARKET_SAMPLES` directory per process. The table gives GPU ms,
pooled median / nearest-rank p99 over 1,440 wet queries per cell. An earlier
shell splat split the single Marquee argument into characters (exit 1).
Only complete rotations with the corrected argument array are counted.

| Option | Integrated Radeon | RTX 5070 Ti |
| --- | --- | --- |
| `--marquee` | 3.0309 / 3.3397 | 0.0703 / 0.0779 |
| `--orbit-booth full` | 3.0515 / 3.3422 | 0.0707 / 0.0831 |
| `--orbit-booth mid` | 3.0617 / 3.3429 | 0.0710 / 0.0812 |

Mid removes 1,524 triangles across three placements. This trace supplies
no speed case for making it the default. Concurrent desktop activity,
presentation pacing and the small scene limit interpretation. These are
GPU timestamps, not total frame times. Within each adapter the guide's
flat embedded and packed culled project captures matched at all 13 views
for each quality (52 comparisons). Against the pod snapshot's Marquee
`--smooth --check-rain` with and without `--compact-road`, all 44 images
matched. No cross-device identity claim.

### Residency and recovery

On `62e11e53` (tree `d7de7ba38fafb18c40f503233cfbcc11a9ea4694`), run
the same release build and the district guide for 1, 8 and 16 rows, each
on the two adapters with `SDL_VIDEODRIVER=windows` and `VK_DRIVER_FILES`
selecting the ICD. For each size and device compare 12 flat versus culled
PPMs including edits and restoration, plus 5 cold stops versus the flat
reference. All 102 comparisons matched. The rig now retains draw bounds
and ranges rather than cloning the whole scene for diagnostics. The
district shares a single palette and each typed sign identity occupies
one slot, in first-use order. Camera and mirror command counts must equal
the independent planner in all four measured views.

| 16 rows, far stop | Fully resident packed | Cold eight-row window |
| --- | ---: | ---: |
| Index and vertex payload B | 13,320,216 | 6,660,184 |
| Radeon allocated texture B | 25,764,864 | 13,968,384 |
| RTX allocated texture B | 30,298,624 | 16,228,864 |

The eight-row Radeon stationary view recorded 82 camera and 80 mirror
draws flat, 12 and 9 culled. Teleport recorded 78 and 73 culled. The
forward-only window has 16 m row spacing and a 125 m far plane. The
closest point of the eighth preceding row is at least 132 m away.
The ground remains whole. The project, object IDs, creation and open
costs still span all rows. The method rebuilds the renderer at each stop
(224,210 µs init plus attach at the 16-row Radeon far stop). It is a cold
residency proof. Continuous streaming, arbitrary camera motion, peak
process memory and live wet replacement remain open.

On this tree `cargo test --release --locked -p engine-renderer --test
geometry_recorder -- --ignored --test-threads=1 --nocapture` passed five
device cases per adapter. `cargo test --release --locked -p engine-slice
--example night_market geometry_desktop_rerun -- --ignored --nocapture
--test-threads=1` passed the sweep and 18 exact image comparisons per
adapter. The old fault classifier accepted any validation error, including
a missing Epic overlay manifest on the very first frame. An empty
process-local `VK_IMPLICIT_LAYER_PATH` isolated the overlay. Explicit
validation stayed active. Both clean adapters failed the old expect-error
probe (101). The new check requires zero errors at warmup, failure,
deferred validation drain and retries. No device wait policy changed.

Using the guide's `bind-sign` command on the middle display, B to A
changed four RTX views and dropped texture allocation from 14,115,840
to 12,716,032 B. A to B restored all 13 images. Mid on a full project
and repeated creation each refused (exit 1). The stored captures on
both devices matched all 52 original embedded images.

### Gate reconciliation

Windows workflow g1 plus doc tests at the pod base measured 1,294/80/69
(passed/ignored/summaries). G2 with the missing `store_art_fault_max_001`
added measured 109/14/16 and g3 measured 260/7/20. Renderer debug and
release measured 498/14/13 via `cargo test --locked -p engine-renderer`
with and without `--release`. The count self-test initially refused the
missing target. The new census is 93. See the [first hosted run](https://github.com/Willpatpost/PostRust/actions/runs/51504239693)
for the failing Windows short-name and macOS alias restores and two
unclassified trigger paths. The fixture now targets the exact root
returned by ProjectService. With TEMP and TMP on the same Windows
junction, the store_backed_art test executable failed before this fix
(101) and passed after it. The engine still refuses relocation.
The desktop `cargo fmt --check`, `cargo clippy --locked --workspace
--all-targets -- -D warnings`, `bash scripts/ci-count-gate-selftest.sh`
and `bash scripts/ci-docs-gate.sh` passed on the district code tree.

### ORBIT failed acquisition follow-up

Hosted job 159173502486 at 62e11e53 exited 101 on geometry_recorder FrameRecord, WRITE_AFTER_READ between acquire and present. A direct acquire wait on reused images passed desktop validation but failed this software stack. Use the same barrier submission and per-image present semaphore on both error paths, preserving PRESENT_SRC on reuse and transitioning UNDEFINED on first use. This costs a submit on the reused failure path only. Rejected presentation can leave the present signal outstanding, so replace that semaphore after drain. Preserve the separate fence heal and every zero-error assertion.

Code tree ff24497a7e26c52f01b9569204557ac399cc4605, Windows, cargo fmt --check and cargo clippy --locked --workspace --all-targets -- -D warnings exited 0. Before comment cleanup, cargo test --locked -p engine-renderer --lib exited 0 (397 passed, one ignored), cargo test --locked -p engine-renderer --test geometry_recorder -- --ignored --test-threads=1 --nocapture exited 0 on both isolated drivers (5 each). Require fresh Linux validation before merging.

## Engine foundations after ORBIT (PR #357 candidate)

[Measurements, commands, tree identities and coverage limits](ENGINE-READINESS.md).
These decisions leave project, replay and save encodings intact.

* **Play.** Freeze authored box siblings at their composed poses on entry.
  Movement and dynamics consult the same obstacles. Insert the single moving
  mirror in candidate order outside the static grid. Rebuilding the entire
  grid per tick discarded reusable storage. Synthesizing mesh collision from
  a unit cube would make arbitrary art obstruct space the author never chose.
  The existing held-body proxy remains a limitation. Disable tracing only in
  the private interactive preview, which has no trace consumer.
* **Navigation.** Uniform cardinal costs allow a bounded breadth-first queue
  with fixed tie order and no heuristic or heap. Check swept edges as well
  as occupancy. Keep the input an explicit snapshot so queries cannot edit
  simulation state or claim a route survives world changes.
* **Shadows.** Choose opt-in per-session F8 and a separate depth pipeline
  for the existing clockwise world vertices. Reuse their upload. Exclude
  first-person overlays. Release preview resources at cold reattachment
  after GPU idle with capture and graph guards intact. A global default
  needs measured frame and memory budgets on target hardware.
* **Publication.** Serialize the ordered delta directly to v1 segments.
  Retain the historical payload partition even though the actual wire
  includes three additional length words per row. Repartitioning to a
  nominal 64 KiB would change directory identities. Check actual width
  before decode allocation. Keep the allocating reference under tests.
* **Integration.** Compare two real builds via observable command outcomes,
  including a deliberately damaged replay input, in the existing headless
  job. This complements the established byte and count pins.

## Checked Play consumers

For [PR #358](https://github.com/Willpatpost/PostRust/pull/358), use the
[checked derivation and evidence](ENGINE-READINESS.md#checked-play-and-routing)
from `22bcfedc`. A saved route query used to synthesize a world even for a
scene the editor would refuse. Keep the public compatibility constructors
for existing callers and use checked admission at the CLI. This preserves
the editor’s selection and unsaved edits as editor-local inputs. A saved
query defaults to the first object and uses committed transforms. Invalid scenes fail
before a route is returned. A blocked goal in a valid scene still returns
a successful JSON query result.

Resolve pointer capture after the event batch. A pair of focus flags loses
the order of opposite events. The router observes the last window event
that changed focus and retains that state across empty polls. Minimize,
pause and a native picker can independently release the pointer.

Keep the original large out-of-room session workloads for comparison.
Measure checked sessions on valid layouts and compare their observable
bytes to legacy sessions on those same layouts. Measure live vertex
emission separately because the editor disables trace recording. These
measurements do not establish a GPU frame budget or justify a new cache.

## Saved object selection

A project can start with imported artwork. Picking the first eligible box
automatically would change the simulated body when artwork or definitions
change. Keep the existing first-object default and accept an explicit
stable ID for a single route query. Resolve the saved parent chain and run
the editor’s full admission checks. Never persist the selection.

Report local transforms and geometry separately from admission. A broken
layout still needs to be inspectable, and geometry alone cannot establish
room bounds or spawn clearance. Share the direct and inherited asset rules
with Play. Use the existing creation journal for new boxes so scripts
receive the same durable IDs as the editor. See the
[verification record](ENGINE-READINESS.md#scripted-scene-editing).

## Coverage bloom

Thin emissive details can disappear from the bloom mip when the camera
moves. In a 4×4 block the default filter thresholds one average of the
four central pixels. The single-light test finds 12 placements with zero
red contribution out of 16. Coverage mode thresholds each pixel before
reduction and gives all 16 placements the same energy. This addresses
subsampling in bloom. It cannot recover detail lost during rasterization.

Keep centre sampling as the default for existing callers and captures.
Select `BloomFilter::Coverage` through `Renderer::new_with_post_filters`
or pass `--coverage-bloom` to After Rain. The scene filter is independent.
Picking one bright pipeline at construction retains the same attachments,
descriptors and blur passes. The cost is extra source reads, bounded by
the screen footprint. At a multiple of four each mip cell reads 16 pixels.
At fractional scales a pixel can straddle cells. Integer interval overlap
assigns its shares without discarding the right or bottom border. A 7×7
image reducing to 1×1 gives the largest footprint.

The CPU reference uses absolute 64-bit endpoints. The shader uses
cell-relative offsets and at most two comparisons per axis to skip the
accumulated remainder. A width divisible by four allows four fixed reads
per row. Keep the vertical accumulation loop. Fully unrolling both axes
changed one byte in the Premiere capture on this device, so that version
was discarded.

### Workload and evidence

Apple M1, MoltenVK 1.4.2, Rust 1.99.1, release Night Market, 1280×720.
Baseline `87d87aa0` tree `33f4df056440f5a5fcec909ffe5806e4d98fdfff`,
general coverage `50f6ad7d` tree `d41e955ad5289d4afd21d4210f9213c639885190`,
row specialization tree `233ceb7852d3b16ddf33d2d0c8689ed5d4e2bdf6`.
Timing and captures used the same emitted bloom bytes as the indicated
trees. The final revision also tidies shader comments and adds device
test coverage. Commands below exited 0 unless specified.

Build each binary with
`cargo build --locked --release -p engine-slice --example night_market`.
Use the following commands with `market` set to the respective binary.
The benchmark ran in table order, 48 warm-up frames and 480 samples per
reflection setting, validation and readback disabled. Values are GPU
milliseconds for the whole walk, median / p99, one run per mode.

| Bright pass | Dry | Reflections |
| --- | --- | --- |
| Centre, final binary | 1.3237 / 2.3964 | 1.6408 / 2.7798 |
| General coverage | 1.6939 / 2.8013 | 2.0623 / 3.0878 |
| Coverage with aligned rows | 1.4145 / 2.5425 | 1.7212 / 2.8816 |

```sh
"$market" --marquee --smooth --compact-road --cull --bench-rain
"$market" --marquee --smooth --compact-road --cull --coverage-bloom --bench-rain
"$market" --marquee --smooth --compact-road --cull --check-rain "$centre"
"$market" --marquee --smooth --compact-road --cull --coverage-bloom --check-rain "$marquee"
"$market" --orbit-booth full --compact-road --coverage-bloom --check-rain "$orbit"
```

Use distinct new directories. With validation on, `diff -qr` between
baseline and final centre outputs matched 11 PPMs. Comparing the general
and specialized coverage outputs matched 11 Marquee and 13 ORBIT PPMs.
The rejected fully unrolled experiment used the same Marquee command
and failed `diff -qr` (exit 1). These measurements cover one device and
viewport. Odd widths take the general path.

On the row specialization tree, `cargo test --locked -p engine-renderer`
and the same command with `--release` each measured 502 passed, 14 ignored,
13 result lines. Three platform-independent tests cover phase energy,
pixel shares and the final corner. The renderer pins rise from 499 to 502
and the shard sum from 2265 to 2268. `cargo test --locked -p engine-wgslc`
passed 41 tests. Adding `fs_coverage` moved 42 entry points to 43 across
the same 22 modules. The repeated emission oracle changed only the bloom
digest (`4ace36ff701bc9d822355252723079d35e175166bea68f205228fc0fae83bfff`).
`spirv-val --target-env vulkan1.0 "$out/bloom.spv"` passed using the
renderer build output directory.

For SDL on macOS, a temporary main-thread harness compiled the two
`render_post.rs` tests with `rustc --edition=2024` against the debug
libraries from `cargo build --locked -p engine-slice --lib`. It called
`post_pixels_match_post_rs_and_the_disc_blooms` and
`post_discriminator_asymmetric_disc_and_bloom_lift` in sequence.
The coverage captures differed from the CPU reference by at most 1/255
at both 256×256 and 121×75. The centre controls missed the 2/255 budget
at 440 and 320 pixels respectively. The existing Linux device job runs
these tests through `SDL_VIDEODRIVER=offscreen cargo test --locked -p engine-slice --test render_post -- --ignored --nocapture`.

## Marquee street

Code tree `f1f922a246c005fc8e1e80dfdab711664d2854c6` on #361. Commands
below exited 0 on Apple M1 unless marked otherwise. Timings are single
walks on the fixed five-lot scene. No new engine or project format.

**Walk.** The former yaw clamp restricted the view to the shopfronts. The new
walk wraps yaw, limits pitch short of vertical and uses the shell's
relative mouse mode on left click. Focus loss releases the pointer.
The reverse view adds staggered office fronts, an elevated line and a
parapet. V selects a 60 or 120 fps pacing target. Preset and capture
cameras remain explicit. The Miso and Commute shortcuts moved clear of
the new collision volumes.

**Contact.** The pedestrians are posed meshes. Moving their authored
positions and testing the canopy envelopes keeps them clear of poles
and lanterns without introducing a simulation clock. Separate inward
faces close the fabric while preserving back-face culling elsewhere.
The After Rain walk builds a static engine-core collision world once
and sweeps X then Z. The boxes around canopies and the car are
conservative. A person can stop short of the rounded edge. The walk
bounds leave clearance for counters. No NPC steering, cloth or vehicle
dynamics are implied.

**Light.** As the fixtures stay fixed, the example bakes bounded
footprints into two rows of scratch space at a time. This keeps the
existing pavement texture and draw path. A moving light would need
another solution. The three overhead fixtures share anchors with
their lenses, and paper lanterns share positions with the mesh. Accent
spill represents shop groups, including signs, blades and bay lights.
The counter and booth pools follow placements. The coupe projects two
front and two rear footprints. The bake uses artistic squared intensity
and contact masks. It cannot cast changing shadows or illuminate a
moving character. Compact pavement still matches every retained mip.

**Verification.** Run in the repository root with the Vulkan loader
on the library path. Use fresh output directories.

```sh
cargo fmt --all -- --check && cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked -p engine-slice --no-default-features --features presentation --all-targets -- -D warnings
cargo test --locked --release -p engine-slice --example night_market
cargo build --locked --release -p engine-slice --example night_market
market=target/release/examples/night_market
export VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/MoltenVK_icd.json
"$market" --marquee --compact-road --smooth --cull --check-rain "$out/gpu"
"$market" --marquee --compact-road --cull --smooth --bench-rain-4k
"$market" --marquee --compact-road --cull --bench-rain-4k
```

45 tests passed and five opt-in measurements were ignored. The rendered
check verifies red lining coverage, a wet return and dry pavement light.
Mean blue under each lamp versus the near lane was 203/74, 206/84 and
205/78 (80 pixels per sample). The culled scene reported 70,734 triangles,
11 authored draws, 78 groups and 11,056,896 texture bytes.

The benchmark checks a readback before timing, then warms up for 48
frames per mode and collects 480 samples. Intervals measure the time
between successive returns from frame submission, including event
processing and waits. GPU timestamps retire asynchronously. Neither
measures panel scanout. A 120 Hz budget is 8.33 ms.

| 3840×2160 | Reflections | GPU p50 / p99 ms | Interval p50 / p99 ms |
| --- | --- | --- | --- |
| Smooth | Off | 6.1543 / 9.0952 | 8.4960 / 10.3451 |
| Smooth | On | 5.9100 / 8.2897 | 8.4388 / 10.5775 |
| Native | Off | 5.4440 / 7.9041 | 8.4041 / 10.1702 |
| Native | On | 5.7048 / 7.9740 | 8.3812 / 9.6798 |

**Capture equality by driver.** With
`VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/libkosmickrisp_icd.json`,
the following Bash commands matched all 14 Marquee and 16 per ORBIT
quality PPMs. Each comparison includes the lining, lamps and reverse view.

```bash
for q in marquee full mid; do
  if [[ $q == marquee ]]; then
    "$market" --new-marquee "$out/$q-project"
    opts=(--marquee --compact-road --smooth)
  else
    "$market" --new-orbit-booth "$q" "$out/$q-project"
    opts=(--orbit-booth "$q" --compact-road --smooth)
  fi
  "$market" "${opts[@]}" --check-rain "$out/$q-flat"
  "$market" "${opts[@]}" --cull --capture-rain "$out/$q-project" "$out/$q-culled"
  diff -qr "$out/$q-flat" "$out/$q-culled"
done
```

On MoltenVK, the same Marquee comparison returned 1 (10 of 14 views
differed). Comparing the two culled paths with
`diff -qr "$out/gpu" "$out/marquee-culled"` returned 0. For the baseline,
build the Night Market sources from #361 (tree
`52b2f332c351923ac89e0efe707e5174d6b7dbfb`) in release and run
`--marquee --compact-road --smooth --check-rain` with and without
`--cull` into separate directories. That comparison also differs
(9 of 11 views, measured by comparing PPM bytes with Python).
The cause of the MoltenVK divergence remains open. The existing exact
CI comparison is unchanged.

## Pusher room contract

2026-12-29, branch `mvp/pusher-integration`. The owner authorized the first
interaction, M1 checks, a branch push and a PR. See the
[reproduction and evidence](../MVP-PUSHER-INTEGRATION.md#9-play-the-pusher-room)
for the measured tree and exit statuses.

- **Import and rendering.** The resident NPC draw has one vertex stream.
  Accepting arbitrary geometry here would display a different mesh. Validate
  that stream and the eleven-joint bind rig before admitting the file's own
  clip. A general skin renderer remains a separate decision. The static
  importer still refuses skins.
- **Collision and compatibility.** Inferring collision from a mesh would
  change existing visual-only placements. A required new field would also
  change old scene bytes. The author opts in per instance through asset
  kind 3. The `postrust/play-collider/1` payload selects a bottom-centred unit
  box (0) or the existing player controller (1). The scene and backup use
  the same discriminant table. Older readers reject the new kind. This is
  a reason to try it on a new project. No migration runs on old rooms.
- **Replay.** Keep the existing reference-room checkpoint reader intact.
  Bind a separate fixed-input report to the saved scene hash, including
  asset identities, and the selected crate ID. Include the palette digest
  and impact count at each tick so a visual or cue divergence is observable
  even with unchanged player motion. Hardware audio stays outside simulation.
  This does not serialize arbitrary live inputs or mid-contact actor state.
- **Device evidence.** Cocoa needs the process main thread here. The example
  calls the same checks as the ignored tests. Request a real shadow pass
  and expose the actor to the light so zero coverage cannot pass.
  **OWNER-RATIFICATION** is required for a change in the acceptance contract.
  Keep the strict Pusher depth assertion and its failing result visible.
  Investigate the depth discrepancies before making renderer scaling claims.

## Pusher editing and shadow depth

2026-12-31 UTC on `mvp/pusher-integration`. [Reproduction and results](../MVP-PUSHER-INTEGRATION.md#editor-and-shadow-verification)
include the original failure and the unchanged threshold.

- **History.** Making asset assignments separate undo steps would change the
  journal's interpretation of old revisions. Keep the existing step boundaries.
  When undo removes a created object, replace its redo snapshot with the object
  actually removed. Advance only after confirmed acceptance, including when
  serving a recovered creation. A new attachment clears redo. A refused edit,
  an identical reimport and a store repair leave that branch intact.
- **Artwork.** A stored mesh can supply many placements. Charge each object's
  direct and inherited union once per static identity, including on duplicate.
  An exact reimport already placed on that target can restore a missing file
  without adding a direct reference. Verify the expected collider identity
  before publishing its bytes. Preserve the store's refusal to overwrite
  corruption. Preview static art independently of skin validation. Keep the
  single-mesh rule for assigning and using collision.
- **Depth.** Rasterization can round projected XY while interpolating Z from
  the original vertices. In an orthographic cascade that changes the plane
  sampled at texel centers. Use a fixed 1/256-texel XY grid for lit geometry
  and skinned proxies. Project the offset along the plane using the light
  matrix's orthogonal rows and the transformed normal. A constant depth bias
  could move opposite slopes in the wrong direction. A wider test tolerance
  would change the acceptance contract.
- The plane correction is exact in real arithmetic for face normals. Smooth
  vertex normals can differ from the face normal. Bound the Z adjustment to
  0.00001 and fall back for grazing angles, distant vertices and invalid
  corrected depths. Dynamic world vertices supply color in the normal slot,
  so a position-only entry preserves their original projection. The grid is
  an explicit rendering choice. Other hardware can quantize again. This
  measurement covers the M1 and makes no cross-device pixel identity claim.

At `839775ce` the two shader source changes account for two SPIR-V digests.
The shared plane helper adds one file and the world entry adds one entry
point. The module count, emitter, fixtures and acceptance thresholds stay fixed.

## Pusher review corrections

[Local candidate and measurements](../MVP-PUSHER-INTEGRATION.md#local-review-candidate)
for the review of `5ceaf01b`. The earlier M1 recovery is owner-reported; the
current candidate has separately regenerated local evidence. Independent
physical acceptance and merge remain on hold. Tested source tree:
`b23fb836b15185142da27997b6c9d105c7359ece`.

- **Restoration.** Validating only import or duplication misses the room
  that exists when undo or redo restores an object. Check the complete
  successor before appending any reference change. Count one placement per
  object with direct or inherited skin references, including both on the same
  object. Unused definitions do not count. Keep transform-only saves and
  project opening independent of this check, including for a seeded legacy
  conflict. The history entry remains available when a conflict refuses.
  Default and SQLite-only tests exercise the feature-independent rule.
- **Redo.** Compare attachment rows held by both revisions rather than
  inferring intent from collection lengths. An accepted edit to an existing
  object's direct references or instance binding, or an existing definition's
  references, clears redo. Combined attachment/removal successors remain
  visible, while creations, removals, restorations and same-count structural
  replacements keep their own structural history. New and reused sign
  bindings are covered. Refused and uncertain appends preserve the known-good
  document and redo branch; only acceptance invalidates it.
- **Shadows.** Use the same projection for all three normal-bearing casters.
  Rotation and uniform scale transform the vehicle normal. The shared shader
  admits bounded clip coordinates, nondegenerate orthogonal rows and a
  usable normal before integer conversion or division. Otherwise it returns
  the original projection. The position-only world path remains the exact
  `light.light_view_proj * vec4(pos, 1.0)` direct projection. The three digest
  changes follow the shared guard and instanced entry change.
- **Oracle and device coverage.** The typed-IR oracle evaluates the actual
  `steps`, `scaled`, `shift`, `snapped`, `delta`, `dz`, `depth` and returned
  `vec4` initializers. An off-grid known answer requires nonzero delta and
  `dz`, checks integer conversion and uniform-scale invariance, and exercises
  inner fallback and nonfinite/degenerate inputs. A separate populated-device
  regime compares noncardinal, non-unit-scale vehicles with the CPU raycaster
  without changing the pinned rest/walk regimes or their `1e-5` tolerance.
- **Evidence.** In the sealed local package, the logging-only `5ceaf01b` tree
  `08bc53384e49d62dd8a530643dac3a3f4872bb55` and candidate produced
  bit-identical rows for all 152 Pusher depth comparisons. The packaged
  standalone checker recomputed maximum error `2.384185791015625e-07` and
  rejected a flipped-bit control. These claims require the packaged raw logs,
  checker and cited Git objects; the commit alone and hosted CI do not
  independently reproduce them. This is regenerated local evidence, not owner
  acceptance. Same-device backup is not independent failure-domain protection.
  Code head `c97f7efe0d0a1d71dd671d7aef63b3d7a80786e6` passed hosted run
  `52901704234` with 28/28 checks; later exact-head results are tracked by
  PR #363. Listening review and physical sign-off remain open.

## PERSIST-RACE creation gate and manual recovery

The owner authorized the bootstrap repair, subsequent review corrections
and branch push for CI. Independent physical acceptance at `3e-7` and
merge remain separate holds.

### Creation ownership and recovery

Reading sidecar existence before acquiring the lock let another creator
observe the new sidecar, win the lock and mistake an absent data file for
lost history. Moving the read after locking would count the caller's own
new sidecar as prior life. Automatic stale-gate deletion raced live owners
and could bypass the acquisition deadline. Keep manual recovery.

1. Acquire the atomic `.creating` directory before the prior-life snapshot.
   The pre-sidecar seam parks here. The owner creates and locks the sidecar
   **while the gate is held**. Competing creators wait outside the gate.
2. Release the gate after taking the sidecar and before any data-file
   work. A removal failure cannot obscure a durable journal success.
   The sidecar serializes initialization, and the existing parent sync
   sequence stays intact. The post-create seam parks with an empty data
   file and the sidecar locked.
3. Bound creation uses one two-second wait budget across gate and sidecar.
   Earlier code restarted the budget at the second lock. Ordinary opens
   and the public residue check have their own lock acquisitions. The
   budget limits waiting for contention, not filesystem I/O or the entire
   bootstrap call.
4. A stale gate returns `Busy` naming the gate. Only after confirming all
   creators are quiescent may the owner explicitly remove the stale gate
   and retry ordinary adoption or refusal. Preserve the journal and
   sidecar. Never automatically delete a gate or repair ambiguous bytes.

### Public bootstrap and the error contract

At `55b05b2c`, the public crossing read existing pre-binding residue before
the serialized creation operation. A live creator could be misreported as
`journal-root/residue-empty`. The crossing now locks the existing root's
sidecar before classifying bytes. A timeout reports `JournalError::Busy`.
If the campaign head advanced during that wait, return
`MediumError::Contention` so a retry reads current authority. The check
drops the guard before normal creation, which independently verifies
authority and locks the journal. Taking this lock for a missing data file
would itself manufacture prior-life evidence. An existing file can acquire
a sidecar during inspection. Genuine empty, torn, mismatched and populated
residue still refuses, with the data bytes preserved. A founding-only
chain without journal evidence still cannot create a new root.

For a combined failure, the test holds the sidecar, makes the gate
nonempty and releases the parked creator. Lock acquisition times out
before gate cleanup fails. Returning only `Busy` would lose the cleanup
error. Treating every `WouldBlock` as contention misclassifies ordinary
I/O. The public helper added in `55b05b2c` was unnecessary for the two
changed callers. Publication and recovery only acquire ordinary locks,
so both again match `Busy` directly.

Keep the outer `JournalError::Io`, operation, primary I/O kind and both
messages. Its private payload owns both errors and exposes the actual
primary `JournalError` through the standard error chain. The tests check
that primary variant and path, including the real dual failure, ordinary
I/O and synthetic `WouldBlock` controls. No new public method, enum
variant, dependency or on-disk format is needed.

### Reproduction evidence

The historical reports of three red/green pairs (exits 101 and 0)
have local logs but no individual source-tree IDs. Those historical
runs are not independently reproducible from this commit. The earlier
sealed stress results predate the public bootstrap correction.

For the new regression, use the [resource setup](../MVP-PUSHER-INTEGRATION.md#resource-limits).
The external review bundle includes the test-only patch against
`55b05b2ce210f68645338f704b3e2cd0a3cb7c49`, command records and raw logs.
The following focused invocation exited 101 with `residue-empty` on
test-only tree `a35e95a06ca6852bbf8cbc17eb73a6f60f7b95dc` and 0 on
initial correction tree `1e10178430845d0322679f25b6714b67b3e95b1b`.

```bash
pusher_run cargo test --locked -p engine-slice --no-default-features \
  --features sqlite,crash-test-seams,test-support --test v2w_f4_bound_lifecycle \
  the_mid_creation_gap_never_surfaces_as_corruption_to_a_competitor -- --exact --nocapture
```

Final Rust tree `162387aee21ec2302c17e0469d909e616a1f4684` also exercises a
writer publishing during the wait. Local macOS arm64 runs used two Cargo
jobs, disabled incremental compilation and a dedicated home target.

| Command | Exit | Observation |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | Formatting passed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | 0 | Strict workspace check passed |
| `cargo clippy --locked -p engine-slice --features crash-test-seams,test-support --test v2w_f4_bound_lifecycle -- -D warnings` | 0 | Test seam check passed |
| `cargo test --locked -p engine-slice --no-default-features --features sqlite,crash-test-seams,test-support --test v2w_f4_bound_lifecycle -- --test-threads=2 --nocapture` | 0 | 20 passed |
| `bash probe.sh` from the evidence bundle with the headless test libraries | 0 | Both parked creator cases returned Busy, retries succeeded |
| `bash deadline.sh libengine_persist-208f39f1011dc769.rlib` from the same bundle | 0 | 1.2 s gate hold followed by sidecar contention returned Busy after 2.002 s |
| `cargo test --locked -p engine-persist --lib -- --test-threads=2` | 0 | 740 passed, 0 ignored |
| `cargo test --locked -p engine-slice --lib -- --test-threads=2` | 0 | 840 passed, 3 ignored |
| `cargo test --locked -p engine-slice --features crash-test-seams,test-support --test v2w_f4_bound_lifecycle -- --test-threads=2` | 0 | 20 passed, 0 ignored |

## M1 SQLite configuration and transaction outcomes

The approved [architecture plan](../PostRust-architecture-and-product-plan.md#trust)
keeps the provider's explicit commit and reconciliation rules. The alternative
of changing the public compatibility layer's `finish` result would break its
pinned cleanup semantics. With commit-on-drop a failed commit followed by a
successful rollback reports successful cleanup. The provider must call
`commit` to observe the outcome. Strict Clippy disallows `finish` and
`set_drop_behavior` in engine-persist outside the compatibility regression.
The regression uses a real deferred foreign key, reopens the database and
checks the valid case as well. No public type or journal format changes.

Reject invalid busy timeouts before opening the file. Clamping to a shorter
wait would silently alter the requested contention policy. Whole milliseconds
up to the signed SQLite maximum retain their previous truncation. The WAL
transition measures elapsed time from the first busy result and subtracts it
from the budget without adding an arbitrary duration to an Instant.

The provider owns each connection and closes it on initialization failure
or drop. Statements borrow a live connection and finalize on drop. A backup
borrows both connections and finishes its native handle before either closes.
The thread-safety check precedes open. The Send exception permits moving an
owned connection, with no shared concurrent use of a NOMUTEX handle.
The vendored build enables the native SQLite load-extension option. The
provider exposes no loader and does not enable the separate SQL function
flag. A provider query must return an authorization error. Retain the current
C build flags pending compatibility evidence for any change.

On macOS, starting from M0 `cd0d2847`, the test-only tree
`a5ae43a1334399afb6a964926a3b15f25b7e563e` reproduced the overflow panic
with `cargo test --locked -p engine-persist --lib sqlite::tests::busy_timeout_is_checked_before_creation_and_preserves_millisecond_truncation -- --exact`
(exit 101). On tree `64ebdba45c976cf5ea93a78ad63d8070ba017943`,
`cargo test --locked -p engine-persist --lib sqlite::tests::` exited 0
(9 passed) and `cargo test --locked -p engine-persist --features engine-persist/composite-test-fixture`
exited 0 (935 passed, 0 ignored, 14 summaries). These intermediate trees
belong to the local evidence package. The new three tests are SQLite-only
on every OS. Preserve result lines and ignored counts. The other platforms
must verify the same delta in CI.

## M1 filtered quad packing

The diagnostic [baseline](https://github.com/Willpatpost/PostRust/commit/8a7d5f3d4ac0bfd98fa56f3747051a83e3d19c19)
passed [28/28 hosted jobs](https://github.com/Willpatpost/PostRust/actions/runs/53066199392).
The separate Apple comparison in the [graphics record](../MVP-PUSHER-INTEGRATION.md#architecture-milestone-m1-graphics-comparison)
remained open. A new device regression in the existing Night Market
`--check` route isolates one tapered panel. It uses the same six ordered
vertices, paving texture, camera, light and extent on both sides. Only
one material and two triangles reach each fresh renderer. Reflection,
group culling, shadows and post-processing are off. The second triangle
has a different UV gradient. Run on the main thread for SDL on macOS.

The four-vertex encoding of ABC, ACD shares the whole diagonal. The
tapered panel changes color on this configuration even though expansion
reproduces every vertex bit. Keep C separate for trilinear draws. Both
triangles still share A. This change preserves the input order and all
attributes, sampling policy, mip chain and shader. Nearest draws retain
the four-vertex encoding. The counting and writing passes use the same
per-material rule, including when the fifth vertex requires 32-bit
indices. Continue declining a net increase in upload bytes. Arbitrary
already-indexed imports are outside this conversion.

The cost is 32 additional vertex bytes per filtered pair versus the old
packing, plus a wider index stream if the vertex count crosses 65,536.
A single filtered panel uses 160 vertex bytes and 12 index bytes versus
192 flat bytes. Expanding to the entire flat mesh discards the savings.
Disabling filtering changes the intended appearance. Relaxing the pixel
check hides the defect. The observed dependence on index sharing does
not establish a particular internal Metal or driver implementation.

On Apple M1 using the [M1 setup](../MVP-PUSHER-INTEGRATION.md#m1-checks),
build with `cargo build --locked -p engine-slice --features test-support --example night_market`
(exit 0 for both trees below). Copy the executable beside the Vulkan
libraries and run `"$d/night_market" --check "$d/new-directory"` with a
fresh destination each time. The local review archive contains the
source patches against `8a7d5f3d` and the raw command logs.

| Intermediate tree | Device exit | Panel result |
| --- | --- | --- |
| `6ba8e14b9566f3f6cca94df5fcb0737663903845` | 101 | 73 differing bytes |
| `f2cbfae91b80d4ca9a5819143e68f77b017222bf` | 0 | Exact match |

## M1 restore directory ownership

An existing empty assets directory belongs to the caller. Accept a real
directory, reject a symlink or Windows reparse point at that entry, and
record whether this attempt created the directory. Rejecting all existing
directories would also reject an ordinary recreated project. Following
links could publish into a different project.

Reserve each final asset name by exclusive creation before copying the
first payload. Keep the placeholder until the verified staged rename.
Holding every descriptor open would tie admission to the process file
limit. The restore still requires an offline destination whose paths
remain stable throughout the operation. This check cannot protect against
a concurrent replacement of an ancestor.

A claim, copy or sync failure releases only successful claims, then
removes the assets directory only if this attempt created it. Always sync
the assets directory after publishing its entries, including when it
predates the restore. Flush the database and journal parents separately.
A cleanup failure must report the affected path alongside the original
failure. Cleanup after a refusal has no crash durability guarantee.

### M1 backup isolation

Verify the chain, installed binding, journal and retained inventory on the
same disposable database and journal used for recovery. Opening SQLite in
the archive can consult adjacent WAL state that restore never carries.
Rejecting every archive with sidecars would also reject otherwise usable
copies with unrelated files. Ignore adjacent SQLite files and verify only
the captured pair. This moves the scratch copy ahead of database audit,
so an invalid database can consume temporary disk space before rejection.
The manifest size and recorded journal length are checked before copying.

Require regular files for the manifest, database, journal and listed
payloads. Refuse a redirected assets directory, symlinked entries and
Windows reparse points. Keep the chosen backup root and its contents
stable throughout verification and restore. Checking directory entries
cannot prevent concurrent path replacement. Existing manifest versions
and the separate verification and restore rules for historical pair-only
sets remain unchanged.

## M2 movement policy

Use a private slice module for the 60 Hz movement step, player tuning
and look scale. Keeping the defaults in a demo would let a demo change
alter saved Play and replay. Putting them in core would make one game's
tuning an engine default. The slice already selects both movement and
campaign policy and can build the movement module without SDL.

Keep snapshot mapping in the presentation-only controls module and
re-export the established names through `player_demo`. The hub maps
its canonical keys directly. Demo startup remapping remains opt-in at
its callers. Street and gatehouse each set their own step height. The
10 Hz default campaign clock remains independently configurable.

## M2 presentation lifetime

The private, presentation-only owner in `engine-slice/src/presentation.rs`
creates the shell, runs mode-specific preparation, then opens the renderer
on that window. Its fields release the renderer first, then prepared
resources and finally the shell. This preserves the renderer's existing
GPU teardown and keeps SDL alive while audio callbacks are released.
The loop borrows each resource separately. Returning a tuple of owned
resources would make destruction order depend on each caller.

The first consumers are the desktop hub and the rendering demo. Each
supplies its existing shell and renderer configs, startup behavior and
renderer diagnostic. The hub omits demo geometry. The rendering demo
requests capture before creating its renderer and includes the demo scene.
Keep loop policy, persistence and evidence timing at their respective
call sites. A presentation failure still requires a project close. If
both fail, report the original failure first and the close failure on
the following line. The same rule applies to the Pusher room check.

The hub close/reopen case exercises the acquisition sequence with drop
probes, checks both failure messages, and reopens the same project after
a simulated device error. Native device behavior requires separate CI
and hardware evidence.

Graphical and headless campaign launches share collector startup, campaign
open and the first recovery sample in `persist_demo/launch.rs`. The
graphical caller still starts this sequence after renderer creation. Both
callers supply metadata before the recovery sample. If opening the
campaign fails there is no session to finalize the collector, so the
launch path closes it immediately and appends any evidence failure to
the campaign error. The empty-collection case covers a clean close and
an injected flush refusal. Execution remains with CI.

## M2 checked Play startup

Resolve the selected ID before composing its position. Checked Play takes
one source of local transforms for both admission and child-first world
composition. The editor supplies working and pending edits, while saved
queries supply durable values. Only the existing working-position API
overrides the moving body's final world position. A failed composition
cannot substitute a local position. Keep the child-first additions in
their existing order because reusing a parent's pre-summed position
would change floating-point association.

Build both collision views in `PlayRoom` before starting a driver or
allocating a dynamics body. Check bounds and spawn clearance against
the player world, then move it into the session. Rebuilding a second
world after validation could let admission and simulation disagree.
Unchecked public derivations retain their existing behavior. The invalid
pose battery also targets a missing selection, an out-of-bounds moving
box and a selected child whose composed position overflows.

Presentation builds retain the vector of static object IDs and composed
positions already used for admission, plus the selected ID. It lives
until the checked session drops. This trades residency proportional to
the static proxies for a viewport that draws the admitted room even if
the editor later changes. Dynamics supplies the current moving pose.
Headless builds drop the vector after validation. Legacy sessions and
checkpoint restores lack authored IDs and keep their fallback behavior.
The visual mesh case now distinguishes a frozen session from a fresh
start after an edit. The existing warmed viewport battery compares
vertices and counts allocations.

`SceneObject::play_assets` reads instance and definition references
together. It keeps geometry, mesh ambiguity and collider provenance
separate so the first refusal still follows the original order. Checked
startup resolves the role and validates the local transform before
checking the instance collider and its artwork. Assignment also rejects
an inherited collider. The mesh-role case copies a real assignment into
a definition and checks both refusals, unchanged bytes and recovery by
detaching that definition.

## M2 paired Play tick

After each player tick, step crate dynamics, publish the moving box to
the player world and observe contacts for impacts and animation. Both
live catch-up and scripted advancement now perform those operations
in that order. The scripted path previously observed contacts before
publishing the mirror. Observation reads only the completed dynamics
tick. Poses are sampled from the resulting state on demand.

Keep edge accumulation inside `PlayerDriver`. The live callback can use
held movement and sprint because the tick state already carries the
result of look and jump. A replay recorder would need the consumed
tick input. The scripted replay battery includes a zero-tick frame
followed by three ticks, a fixed consumed-input oracle and a negative
control replaying just the raw frame. There is no new observer API.
