# 10. Design baseline program

- role: subagent (gen 1) | agent: optimizer | model: {"id":"Ergo","providerID":"odu","variant":"default"}
- session: `ses_dc757a515ffebXEVnCRiXgfMJe`
- parent: `ses_dcac11ec8ffen7yWc3pRBkBse6`
- created: 2026-12-02 16:28 | last activity: 2026-12-02 17:56 | idle outcome: succeeded
- messages: 33 | parts: 88
- tokens: in=2552629 out=14315 reasoning=6385
- full-fidelity raw (incl. every tool call + reasoning): `../raw/10-ses_dc757a515ffebXEVnCRiXgfMJe.jsonl`

## Task / prompt (first user message)

You are a subagent spawned by another session.
Read-only analysis for PostRust at current HEAD. Do not modify files. Design a current-HEAD performance baseline and optimization qualification program appropriate to the repository's determinism/evidence laws. Inventory existing named benchmark/test routes for simulation, rendering, persistence, allocation, residency, audio, startup/editor latency. Identify exact commands/paths where available, what historical evidence exists and why it cannot be treated as current HEAD, and propose W1-W12 named workloads with measurement outputs, controlled variables, correctness/bit-identity gates, and sensible optimization order. Avoid inventing numbers. Return a structured report with file anchors.

## Narrative (every text part, in order; reasoning traces live in the raw file)

### [seq 6 - 2026-12-02 16:28]

I'll begin by exploring the repository structure and understanding the existing benchmark/test infrastructure.

### [seq 408 - 2026-12-02 17:11]

## Baseline and scope

**Scope:** read-only design for HEAD  
`5c9d9d9b79888f781086312e381df0a2813d94ce` (PR #140 merge).

No benchmark measurements were taken for this report; everything below is an inventory or a proposed qualification plan, not new performance data. The governing workload requirements are in `docs/engineering-excellence/DIRECTIVE.md:219-241`, and the requirement for named rerunnable baselines is in `GLMForwardPlanDec12.md:221-228,280-302`.

The central rule is:

> A number becomes a current-HEAD baseline only when its raw output, exact command, exit status, tree SHA, configuration, and correctness/equivalence evidence are captured together.

## 1. Existing measurement routes at HEAD

There are **no `benches/` directories, Criterion harnesses, or `#[bench]` targets**. Existing measurement is distributed across:

1. `engine-slice` CLI benchmark routes.
2. Named ignored test batteries.
3. Allocation-census tests using a counting allocator.
4. Correctness/determinism tests that can serve as equivalence oracles.
5. Residency witnesses.

### 1.1 Primary CLI routes

The command parser and benchmark enum live in `crates/engine-slice/src/main.rs`; help text is around `main.rs:1483-1573`, and benchmark dispatch begins around `main.rs:1720`.

| Area | Exact route | Implementation anchor | Evidence status |
|---|---|---|---|
| Persistence | `cargo run --release -p engine-slice -- --benchmark-persistence` | `src/benchmark.rs`, persistence sections and `report()` | Prints distributions; not a current-HEAD baseline until rerun |
| Instrumentation overhead | `cargo run --release -p engine-slice -- --benchmark-instrumentation` | `benchmark.rs`, S6-C1 | Includes disabled/enabled comparison and `closed_fingerprint` equality |
| Entity scale | `cargo run --release -p engine-slice -- --benchmark-entity-scale` | `benchmark.rs`, entity-scale sections | **Read its actual-work counters; historical 5k/20k rows are withdrawn** |
| Locomotion | `cargo run --release -p engine-slice -- --benchmark-locomotion` | `benchmark.rs`, locomotion scale sections | Four configurations, double-run |
| Behavior | `cargo run --release -p engine-slice -- --benchmark-behavior` | `src/behavior_measurement.rs` | Sustained matrix, witness cost, activation crossover, skip curves, stall worst case, per-tier memory |
| Ripple visibility | `cargo run --release -p engine-slice -- --benchmark-ripple-visibility` | `src/ripple_visibility.rs` | Field/admission diagnostics, not proof that displayed pixels changed |
| Sustained load | `cargo run --release -p engine-slice -- --benchmark-sustained-load` | `src/sustained_load.rs` | Logical-work/backlog classification; no CI wall-clock threshold |
| Sustained-load full matrix | `cargo run --release -p engine-slice -- --sustained-load-full-matrix` | `src/sustained_load.rs`, `main.rs` dispatch | Extended matrix; logical counters, not a GPU test |
| Perf sweep cell | `cargo run --release -p engine-slice -- --benchmark-perf-sweep <cell>` | `src/perf_sweep.rs` | Named cell workload, latency/RSS report where supported |
| CPU render path | `cargo run --release -p engine-slice -- --benchmark-render` | `src/render_benchmark.rs` | CPU-side render-path A/B, not physical GPU timing |
| Encounter | `cargo run --release -p engine-slice -- --benchmark-encounter` | `src/encounter_benchmark.rs` | Presentation-gated by E10 |
| Soak | `cargo run --release -p engine-slice -- --soak <seconds>` and `--soak <seconds> --real` | `src/soak_scenario.rs`, `src/soak_evidence.rs`, `src/main.rs` | Logical/synthetic route versus real integrated route must remain distinct |
| Durable demo | `cargo run --release -p engine-slice -- --demo-persist` | `main.rs` dispatch and persistence modules | Functional/durable route, not by itself a latency benchmark |
| Fingerprint determinism | `cargo run --release -p engine-slice -- --fingerprint-selftest` | `src/main.rs`, `run_selftest` | CI double-run byte comparison |
| Save determinism | `cargo run --release -p engine-slice -- --save-selftest` | `src/save_demo.rs` | CI double-run `save-len` and `save-fnv` comparison |

`presentation_refusal` and the E10 feature boundary make presentation/render/encounter/soak surfaces conditional: `--benchmark-render`, `--benchmark-encounter`, and real presentation soaks must be run with the normal presentation-enabled build. A headless build must not be treated as a substitute for those routes.

### 1.2 Perf-sweep cells

`crates/engine-slice/src/perf_sweep.rs` defines fixed named cells, including:

- `floor-P`, `one-P`
- `full-P-patrol`, `full-P-combat`
- `mix-P-k-k4th`, `mix-P-half`
- `mixfront-P-k`
- `baseline-1`
- `collide-1`, `collide-8`, `collide-64`, `collide-512`, `collide-4096`
- `queued-0`, `queued-100`, `queued-1k`, `queued-10k`, `queued-100k`

The fixed budget/reserve in the harness must be recorded with every output. Its RSS path reads `/proc/self/status`, so RSS is Linux-only; zero/unsupported sampling must be recorded as unavailable, never as zero memory.

### 1.3 Simulation and behavior batteries

Important test-side routes include:

- `crates/engine-slice/tests/sustained_load.rs`  
  Command: `cargo test --release -p engine-slice --test sustained_load`  
  Protects classifier behavior, demand/budget arithmetic, drain behavior, and deterministic cell execution. These are logical sustainability gates, not wall-clock throughput claims.

- `crates/engine-slice/tests/sim_determinism.rs`  
  Command: `cargo test --release -p engine-slice --test sim_determinism`  
  Required equivalence oracle for changes to the spine, LOD, cadence, or driver paths.

- `crates/engine-slice/tests/s6_soak.rs`  
  Command: `cargo test --release -p engine-slice --test s6_soak`  
  Presentation-gated integrated soak logic: tick-indexed scenarios, checkpoint identity, recovery, strict CLI behavior.

- `crates/engine-slice/tests/s6_burst.rs`  
  Command: `cargo test --release -p engine-slice --test s6_burst`  
  Burst behavior and identity coverage.

- `crates/engine-slice/tests/regions.rs`  
  Command: `cargo test --release -p engine-slice --test regions`  
  Includes a real region-activation timing assertion and deterministic behavior; report its platform/load sensitivity separately from observational benchmark output.

- `crates/engine-slice/tests/history_retention.rs`  
  Command: `cargo test --release -p engine-slice --test history_retention`  
  Retention/residency and logical bounds over live history.

- `crates/engine-slice/tests/encounter_static_range.rs`  
  Command: `cargo test --release -p engine-slice --test encounter_static_range`  
  Guards static-geometry reuse and generation counts; it is an equivalence and work-count oracle, not a frame-time benchmark.

### 1.4 Rendering, census, and residency batteries

| Route | Exact command | Purpose/qualification role |
|---|---|---|
| Renderer release suite | `cargo test -p engine-renderer --release` | Renderer correctness; CI/lavapipe results are not physical-GPU performance evidence |
| CPU render benchmark | `cargo run --release -p engine-slice -- --benchmark-render` | Baseline-vs-scratch render geometry, legacy/active percentile paths, atlas-text versus per-pixel geometry |
| VRAM census | `cargo test --release -p engine-slice --test census_vram -- --ignored --test-threads=1` | Real-device/Windows census rows; rig-only for hardware claims |
| Attach census | `cargo test --release -p engine-slice --test census_attach -- --ignored --test-threads=1` | Attachment/allocation behavior |
| Repack census | `cargo test --release -p engine-slice --test census_repack` | Normal smoke plus ignored measurement legs |
| Composition census | `cargo test --release -p engine-slice --test census_composition` | Composition allocation/equivalence behavior |
| Ripple census | `cargo test --release -p engine-slice --test census_ripple -- --ignored --test-threads=1` | Real-device ripple census |
| Weather | `cargo test --release -p engine-slice --test render_weather -- --ignored --test-threads=1` | Capture/ink equivalence and allocation stability on rig |
| Post | `cargo test --release -p engine-slice --test render_post -- --ignored --test-threads=1` | Post-path capture and correctness |
| Reflection | `cargo test --release -p engine-slice --test render_reflection -- --ignored --test-threads=1` | Reflection path equivalence |
| Instanced rendering | `cargo test --release -p engine-slice --test render_instanced -- --ignored --test-threads=1` | Instance path/capture checks |
| Resource growth | `cargo test --release -p engine-renderer --test resource_growth_witness` | Retirement/growth behavior; useful as a residency gate |
| Capture publication | `cargo test --release -p engine-renderer --test capture_publication_witness` | Publication ordering and capture correctness |

Known flake: the non-ignored `census_repack` smoke contains a `median_us > 0.0` assertion that has flaked in release timing granularity. Do not convert such a timing-smoke failure into evidence about an optimization without rerunning under the controlled protocol and recording the raw result.

### 1.5 Persistence, allocation, audio, and residency routes

- `crates/engine-persist/tests/p2_migration_residency.rs`  
  `cargo test --release -p engine-persist --test p2_migration_residency`  
  Uses child-process `VmHWM`; effectively Linux/pod-only. Missing `/proc` support is a failure, not a zero-memory result.

- `crates/engine-core/tests/spine_allocations.rs`  
  `cargo test --release -p engine-core --test spine_allocations`  
  Counting-allocator gate for the deterministic spine path, including diagnostics-off and scratch-reuse discipline.

- `crates/engine-core/tests/spatial_query_allocations.rs`  
  `cargo test --release -p engine-core --test spatial_query_allocations`  
  Allocation census for static broad phase, combat broad phase, and perception census families at multiple scales.

- `crates/engine-core/tests/spine_queued_transition_allocations.rs`  
  `cargo test --release -p engine-core --test spine_queued_transition_allocations`  
  Queued-transition allocation coverage.

- `crates/engine-shell/tests/common/host_alloc.rs`  
  Shared host-allocation instrumentation for shell tests, not a standalone benchmark.

- `crates/engine-shell/tests/audio.rs` and `src/audio.rs`  
  `cargo test --release -p engine-shell --test audio`  
  Audio correctness plus `resident_bytes` and callback/voice statistics where exercised. No standalone audio timing benchmark route has been established here.

- `crates/engine-shell/tests/soak.rs`  
  `cargo test --release -p engine-shell --test soak`  
  Includes ignored soak-style coverage, including longer legs; inspect the exact ignored test name before constructing the final runner.

- `crates/engine-shell/src/app.rs:617,628` and `crates/engine-slice/src/corner_demo.rs:866`  
  `resident_set_kib` / `peak_resident_kib` sampling surfaces.

### 1.6 Missing surfaces

No established route was found for:

- **Editor cold start**, from process launch to first usable/presented editor frame.
- **Editor interactive latency**, input-to-present or an equivalent deterministic proxy.
- **A standalone audio callback timing benchmark**, separate from functional tests and integrated soak summaries.
- **A unified current-HEAD baseline runner/manifest** that records tree SHA, environment, raw outputs, and equivalence gates together.

These should be new harnesses, not inferred from adjacent functionality.

## 2. Why historical evidence is not current-HEAD evidence

### 2.1 Tree mismatch

`docs/engineering-excellence/EVIDENCE.md:161-200` records E-8 on tree `263532f`, dated 2026-11-26. Other cited rig evidence includes `df508da`, `85a83b2`, and later campaign-specific trees. None is `5c9d9d9…`.

`docs/engineering-excellence/README.md:164-167` explicitly says the last full rig verification predates the campaign at `df508da`, while later renderer landings await rig validation. E-8 cannot qualify those later changes.

### 2.2 Raw artifacts are incomplete or absent

E-8 names `Temp\opencode\ee\artifacts\baseline-battery.log`, but `EVIDENCE.md:283-286` records that the raw baseline log is no longer present. A summarized number without its raw distribution, command log, configuration, and correctness outputs cannot serve as a reproducible denominator.

### 2.3 Some historical rows describe different work

IA-12, recorded at `EVIDENCE.md:175-189`, withdraws the 5k/20k entity-scale rows as continuously active 5k/20k workloads:

- `routine_payload_parts` rejects identities at or above `NPC_COUNT` (1000).
- Only the first 1,000 identities ran recurring chains.
- The remaining population participated in initial dispatch/fingerprinting, not the implied recurring workload.

Those rows therefore cannot be reused as a 5k/20k active-NPC baseline. The sustained-load harness has its own codec, but it is a different workload and must be reported as such.

### 2.4 Historical values are not interchangeable

E-8’s persistence, composition, entity-scale, behavior, and rendering rows are separate scenarios. They cannot be combined into a synthetic “engine performance” number or compared against a differently configured route.

Also:

- PP-B3’s retention section panics on Windows at the recorded tree because of tier-gated reclamation; it is pod/Linux-only.
- Perf-sweep RSS and migration `VmHWM` depend on Linux `/proc`.
- Software rasterization, pod, and CI output can establish correctness, not physical GPU performance.
- Subsequent changes to code, features, shaders, assets, dependencies, tests, and workload semantics can change both cost and result digests.

Historical evidence remains useful for **methodology and candidate hotspot selection**, not as current-HEAD performance truth.

## 3. Common qualification protocol

Every W1–W12 baseline or optimization candidate should emit a manifest containing:

- Full tree SHA, dirty/clean status, executable hash where practical.
- Exact command and working directory.
- Exit status and raw stdout/stderr.
- OS/build, CPU, GPU, driver, RAM, power mode.
- Rust toolchain and compiler flags.
- Cargo profile/features.
- Scene/content/seed, resolution, present/VSync policy, quality settings.
- Logical ticks, actual work performed, active/resident/visual population.
- Warm-up and measured sample counts, raw samples, min/median/p95/p99/max.
- Percentile estimator and timer resolution.
- Allocations/reallocations, bytes, peak/sustained RSS/VRAM where supported.
- Before/after result fingerprints, save digests, or capture comparisons.

Run baseline and candidate under matched conditions, serial execution, with warm-up separated from cold-start measurement. Interleave A/B order where practical and record the noise floor. Do not add component medians to synthesize an end-to-end median.

### Universal acceptance gates

1. Correctness suite passes unchanged.
2. Requested work matches actual counters.
3. Determinism/equivalence gate passes.
4. Cold, steady-state, saturation, and recovery are reported separately where applicable.
5. No unexplained regression in latency, memory, allocations, or fidelity.
6. Differences below measured noise are inconclusive, not wins.
7. Every performance claim carries command + exit status + tree SHA.

## 4. W1–W12 named workload program

### W1 — `spine-small-typical`

**Purpose:** headless idle, small, and ordinary active simulation; foundation for scheduler/local-transition optimizations.

- **Routes:** `--benchmark-entity-scale`, `spine_allocations`, `spatial_query_allocations`, `sim_determinism`.
- **Cells:** idle; 1k/5k/20k where the codec genuinely exercises the named population; local transition amid growing unrelated population.
- **Outputs:** per-tick min/median/p95/p99/max, throughput, pending/backlog, actual executions, allocation tuples, fingerprints, scaling slope.
- **Controlled:** seed, logical ticks, event mix, LOD mix, budgets/reserve, diagnostic level, features, release flags.
- **Bit-identity:** every cell double-run fingerprint-identical; candidate versus baseline fingerprints identical; allocation gates unchanged unless the change explicitly targets allocations and proves equivalent state.
- **Qualification focus:** O(unrelated population) work, queue maintenance, diagnostics, scratch reuse.

### W2 — `spine-10k-active`

**Purpose:** the 10k-active-NPC denominator called for by Phase 1e, without the withdrawn entity-scale codec limitation.

- **Routes:** `sustained_load`’s scale-capable codec; `--benchmark-sustained-load`; selected `--benchmark-perf-sweep` cells; add a thin named wrapper only if existing entry points cannot emit the required 10k active cell cleanly.
- **Cells:** near/far mix, frequent/rare events, fan-in/fan-out, local-only transitions, 10k active population.
- **Outputs:** actual active chains, executions/tick, p99 tick, max tick, backlog slope, budget-exhausted ticks, memory/allocations, double-run digests.
- **Controlled:** codec version, identity admission, event schedules, tick count, near/far cadence, budget/reserve.
- **Bit-identity:** final fingerprint and event/execution census identical across double runs and baseline/candidate.
- **Qualification focus:** measured scaling slope and sustainable progress, not nominal population.

### W3 — `overload-stall-recovery`

**Purpose:** separate sustainable bounded load from short-run backlog concealment.

- **Routes:** `--benchmark-sustained-load`, `--sustained-load-full-matrix`, behavior stall section, `queued-*` perf cells, irregular SimDriver route.
- **Cells:** below budget, near budget, over budget, burst, deep stall, drain/recovery.
- **Outputs:** offered demand, completed work, backlog at each checkpoint, slope, late/discarded counters, recovery ticks, worst pending/retained obligations, per-tick distribution.
- **Controlled:** budget/reserve, catch-up bound, stall schedule, logical duration, population, queue depth.
- **Bit-identity:** no-discard/conservation invariants hold; final recovered fingerprint and checkpoint stream match.
- **Qualification focus:** queue representations, bounded housekeeping, catch-up policy. A short bounded backlog alone is not a pass.

### W4 — `spatial-scaling`

**Purpose:** index construction, maintenance, and query scaling at uniform/clustered densities.

- **Routes:** `spatial_query_allocations`; engine-core spatial/combat/perception batteries; relevant `collide-*` cells.
- **Cells:** 64/127 small-set fallback, 128, 2,048, 32,768; clustered adversarial; moving/update/removal; boundary and large-coordinate cases.
- **Outputs:** build/update/removal/query time separately, candidate counts, exact result set/order, allocations/bytes, end-to-end cost, slope across sizes.
- **Controlled:** density, distribution, query shape, gate threshold, result ordering, world coordinates.
- **Bit-identity:** ordered query results exactly equal to the linear/reference oracle; differential boundary and tie cases pass.
- **Qualification focus:** grid/BVH/sorted-cell alternatives only where a real query family benefits; preserve small-set fast paths.

### W5 — `persistence-roundtrip-60hz`

**Purpose:** save/load and publication latency while a 60 Hz frame workload is active.

- **Routes:** `--benchmark-persistence` for component distributions; `--demo-persist`; PP-B2/PP-B3/PP-B4 coverage; add a paired integrated runner for save/load under 60 Hz presentation.
- **Cells:** small/large batches, short/long histories, LocalFile and SQLite separately, hot/cold cache, compaction/retention, recovery, injected I/O failures/retries.
- **Outputs:** serialize, append, fsync/transaction, confirm, read, recover separately; end-to-end paired latency; p50/p95/p99/max; bytes read/written/copied; queue wait/service; RSS/peak.
- **Controlled:** provider, fixture bytes, history length, batch/transaction mix, storage device, durability policy, background frame load.
- **Bit-identity:** save bytes and FNV digest unchanged; recovery/frontier/confirmation outcomes match; failure-injection semantics preserved.
- **Qualification focus:** no durable/authority regression for latency; PP-B3 remains pod/Linux-only.

### W6 — `populated-corner-frame`

**Purpose:** physical-rig frame latency and pacing for the maximal current composition.

- **Routes:** populated/maximal `--corner` composition; `corner_demo.rs` `RouteSeries`; ignored rig census/render batteries; `--soak <seconds> --real`.
- **Cells:** empty/minimal, current complete corner, maximal populated/behavior/shadow/weather/wet/day-night/post/audio composition, resize/transition.
- **Outputs:** poll-to-present, post-present, whole-iteration, paced-interval distributions; p50/p95/p99/max; CPU/GPU timings where supported; draw/upload/instance counts; VRAM/RSS; audio stats; backlog/refusals.
- **Controlled:** exact scene flags/content, resolution, quality, present mode, frame cap, camera script, weather seed, driver, power mode.
- **Bit-identity:** capture/digest equivalence and ink/pixel checks; zero validation errors; resource/allocation tuple within declared bounds.
- **Qualification focus:** end-to-end composition overhead, not sums of subsystem medians. RTX 5070 Ti numbers are owner-rig evidence only.

### W7 — `render-scaling-residency`

**Purpose:** isolate rendering scaling and resource lifetime costs.

- **Routes:** `census_vram`, `census_attach`, `census_repack`, `census_composition`, `resource_growth_witness`, `population_sparse`, `render_instanced`, post/reflection/weather batteries.
- **Cells:** mostly unchanged versus all-dirty transforms, visibility percentages, scaled static/skinned populations, resource load/streaming, resize, effect combinations.
- **Outputs:** renderer CPU, upload bytes/counts, draw/dispatch counts, GPU timestamps/pass time, allocations/retirements, steady and peak VRAM/native memory, frame tail.
- **Controlled:** exact geometry/shaders/material topology/resolution/quality/device/driver.
- **Bit-identity:** captures bit-equal to the slower/reference path where the contract requires it; SPIR-V/capture pins unchanged; retirement and use-after-free witnesses pass.
- **Qualification focus:** descriptor/bindless, culling, span writes, static reuse, resource retirement, upload reduction.

### W8 — `allocation-census`

**Purpose:** hot-path allocation and reallocation regression gate.

- **Routes:** the three engine-core allocation tests, `host_alloc.rs`, composition/repack census, animation’s post-first-frame allocation witness, audio/spine allocation gates.
- **Cells:** warm steady state, cold first use, growth/transition, diagnostics enabled versus suppressed, saturation.
- **Outputs:** allocation count, reallocations, bytes, native/GPU allocations, peak/steady residency, scope and instrumentation overhead.
- **Controlled:** allocator instrumentation, warm-up, workload, capacity/reserve, feature set.
- **Bit-identity:** all result digests and capture/save pins unchanged; previously pinned hot-path allocation counts cannot increase without an explicit tradeoff decision.
- **Qualification focus:** eliminate structural churn, not merely reduce bytes while increasing allocation count.

### W9 — `history-retention-boundedness`

**Purpose:** prove memory remains bounded while canonical history/durability is preserved.

- **Routes:** `history_retention`, `sustained_load`, ledger/retention batteries, persistence compaction/reclamation, `p2_migration_residency`.
- **Cells:** short/long logical history, repeated compaction, dormant/active transitions, local changes amid large unrelated history, recovery after retention.
- **Outputs:** logical records versus resident records, bytes/RSS/VmHWM, compaction cadence/cost, recovery latency, replay/save equivalence.
- **Controlled:** retention watermark/policy, history length, checkpoint cadence, provider/platform.
- **Bit-identity:** canonical history and recovery outputs preserved; save/replay/fingerprint equivalence; no eviction of live authority.
- **Qualification focus:** indexing and bounded caches, never deletion of required history to improve a memory number.

### W10 — `audio-callback-input`

**Purpose:** establish a real shell/audio timing baseline rather than relying only on functional coverage.

- **Routes:** start from `engine-shell/tests/audio.rs`, `host_alloc.rs`, `input_dispatch`, and the integrated maximal soak’s audio counters; a dedicated ignored/release harness is required for distributions.
- **Cells:** idle, active voices, saturation, event bursts, device available/unavailable, focus/minimization, input bursts at differing frame rates.
- **Outputs:** callback interval and duration p50/p95/p99/max, lock hold/try-lock deferral, dropped/rejected triggers, voice counts, allocations, input-to-simulation/presentation latency where observable.
- **Controlled:** device/sample rate/buffer size, voice/event script, frame rate, CPU load, presentation state.
- **Bit-identity:** trigger ordering, fixed-tick outcomes, audio state transitions, and replay/save fingerprints unchanged.
- **Qualification focus:** lock scope/copy-out, preallocation, bounded deferral. Real-device and synthetic/no-device results must remain separate.

### W11 — `editor-cold-interactive`

**Purpose:** create the missing startup/editor latency baseline required by Phase 1e.

- **Routes:** new reproducible launcher around the actual `engine-shell` app/hub/build/sample route; use existing CLI/front-door tests for correctness and the corner/editor presentation route for a presented first frame.
- **Cells:** cold process start, warm process start separately, empty/new project, representative sample project, first usable frame, scripted edit/save interaction.
- **Outputs:** executable size, process-start→first window/presented usable frame, cold load decomposition, RSS/VRAM, input→present distribution, save latency, hitch/max.
- **Controlled:** binary/strip/debug settings, storage/cache state, project fixture, resolution, present mode, environment, feature set.
- **Bit-identity:** project/save bytes and command outcomes unchanged; scripted edit replay/digest matches; no startup work moved into unmeasured background execution.
- **Qualification focus:** synchronous startup work and interactive latency. The existing 12.2 MB portable-alpha figure is historical until remeasured at HEAD.

### W12 — `integrated-soak-determinism`

**Purpose:** verify that local optimizations compose without hidden backlog, resource growth, or long-run divergence.

- **Routes:** `--soak <seconds> --real`, `s6_soak`, `s6_burst`, `engine-shell/tests/soak.rs`, fingerprint/save double runs, E10 headless/presentation parity.
- **Cells:** steady state, burst/backpressure, scene transition, recovery, long-duration logical history; headless logical and real presentation variants reported separately.
- **Outputs:** frame/tick distributions, throughput, backlog/refusal counters, checkpoint fingerprints, recovery equivalence, RSS/VRAM/resource growth, allocation stability, audio/persistence counters.
- **Controlled:** duration, scenario script, checkpoint cadence, real versus synthetic route, present policy, scene composition.
- **Bit-identity:** checkpoint streams, fresh-process recovery, save bytes, replay results, capture/ink pins all match; real and synthetic routes are never conflated.
- **Qualification focus:** compositional regressions and unbounded residency.

## 5. Optimization order

The order below minimizes determinism risk and measurement ambiguity.

1. **Build the baseline/oracle layer first**
   - Implement the W1–W12 runner/manifest, exact workload identities, raw sample capture, and paired equivalence gates.
   - Add only the missing W10/W11 harnesses and thin wrappers needed to reach genuinely active 10k simulation.
   - Measure HEAD before modifying production paths.

2. **Correctness-preserving measurement fixes**
   - Fix workload codecs, actual-work counters, unsupported-platform reporting, and cold/steady separation.
   - Do not count those corrections as speedups; they establish the denominator.

3. **Low-risk allocation and redundant-work elimination**
   - Scratch reuse, avoided copies/decodes/repacks, diagnostic fast paths, bounded lock scope, static geometry reuse, cached invariant transforms.
   - Require W8/W1/W7 bit-identity and allocation evidence.

4. **Algorithmic/index improvements behind equivalence oracles**
   - Scheduler/local transition indexing, spatial structures, persistence matching/restage/read reduction, retention indexing, render culling/submission.
   - Land one mechanism at a time with scaling slopes and full W12 composition.

5. **Renderer/resource-topology changes**
   - Bindless/descriptor strategy, GPU-driven culling, resource topology migration, retirement/upload scheduling.
   - These follow W6/W7 because correctness, lifetime, and fidelity risk are higher.

6. **Startup/editor and integrated tuning**
   - Optimize measured cold-start and input-latency hotspots only after W11 exists.
   - Re-run W5/W6/W10/W12 to ensure startup or save improvements do not shift work into frame time or background residency.

7. **Tail/noise qualification and regression enforcement**
   - Re-run finalists serially with larger sample counts, repeated sessions, A/B order reversal, and raw artifacts.
   - Add stable invariants and work-count/allocation gates to CI; keep physical timing thresholds on the rig unless a platform-specific, noise-qualified gate is justified.

## 6. Recommended first execution slice

A practical first landing is **measurement-only**:

1. Add a baseline runner/manifest covering existing W1–W9 and W12 commands.
2. Add W10 and W11 as explicit missing harnesses.
3. Produce a current-HEAD inventory run, marking unavailable/platform-gated routes rather than manufacturing values.
4. Run W1/W2/W4/W8 on this host for CPU correctness and preliminary distributions.
5. Reserve W6/W7 physical-GPU and W11 presented-latency claims for the owner rig.
6. Select the first optimization only after the raw current-HEAD denominator exists.

No production optimization should be claimed from this phase. Its deliverable is a reproducible denominator and a trustworthy equivalence gate.

## Tool activity (compact; full payloads in the raw file)

- [seq 6] tool call=chatcmpl-tool-812447518bebf78d: {"type":"tool","id":"chatcmpl-tool-812447518bebf78d","name":"shell","executed":false,"state":{"status":"comple
- [seq 6] tool call=chatcmpl-tool-b91424911a88bbc0: {"type":"tool","id":"chatcmpl-tool-b91424911a88bbc0","name":"shell","executed":false,"state":{"status":"comple
- [seq 22] tool call=chatcmpl-tool-8b0a69e11ea385bc: {"type":"tool","id":"chatcmpl-tool-8b0a69e11ea385bc","name":"shell","executed":false,"state":{"status":"comple
- [seq 22] tool call=chatcmpl-tool-8202fba12ebf7d9e: {"type":"tool","id":"chatcmpl-tool-8202fba12ebf7d9e","name":"shell","executed":false,"state":{"status":"comple
- [seq 37] tool call=chatcmpl-tool-ae08aa6acd4288a6: {"type":"tool","id":"chatcmpl-tool-ae08aa6acd4288a6","name":"shell","executed":false,"state":{"status":"comple
- [seq 37] tool call=chatcmpl-tool-87e808f528b90a5b: {"type":"tool","id":"chatcmpl-tool-87e808f528b90a5b","name":"shell","executed":false,"state":{"status":"comple
- [seq 52] tool call=chatcmpl-tool-bab3263244f4659d: {"type":"tool","id":"chatcmpl-tool-bab3263244f4659d","name":"shell","executed":false,"state":{"status":"comple
- [seq 52] tool call=chatcmpl-tool-84ed1daaad847e6e: {"type":"tool","id":"chatcmpl-tool-84ed1daaad847e6e","name":"shell","executed":false,"state":{"status":"comple
- [seq 66] tool call=chatcmpl-tool-b285f771dae37b1a: {"type":"tool","id":"chatcmpl-tool-b285f771dae37b1a","name":"shell","executed":false,"state":{"status":"comple
- [seq 66] tool call=chatcmpl-tool-bc93226b80c4695d: {"type":"tool","id":"chatcmpl-tool-bc93226b80c4695d","name":"shell","executed":false,"state":{"status":"comple
- [seq 66] tool call=chatcmpl-tool-b1b6f530b5dd2037: {"type":"tool","id":"chatcmpl-tool-b1b6f530b5dd2037","name":"shell","executed":false,"state":{"status":"comple
- [seq 84] tool call=chatcmpl-tool-b06a972cfa2e03f2: {"type":"tool","id":"chatcmpl-tool-b06a972cfa2e03f2","name":"grep","executed":false,"state":{"status":"complet
- [seq 84] tool call=chatcmpl-tool-b4803a9bab144533: {"type":"tool","id":"chatcmpl-tool-b4803a9bab144533","name":"grep","executed":false,"state":{"status":"complet
- [seq 84] tool call=chatcmpl-tool-b96e9146f0260434: {"type":"tool","id":"chatcmpl-tool-b96e9146f0260434","name":"grep","executed":false,"state":{"status":"complet
- [seq 102] tool call=chatcmpl-tool-b395382933aa8f88: {"type":"tool","id":"chatcmpl-tool-b395382933aa8f88","name":"shell","executed":false,"state":{"status":"comple
- [seq 102] tool call=chatcmpl-tool-8b922a9bd56895e2: {"type":"tool","id":"chatcmpl-tool-8b922a9bd56895e2","name":"shell","executed":false,"state":{"status":"comple
- [seq 116] tool call=chatcmpl-tool-9ff9932becfe5a66: {"type":"tool","id":"chatcmpl-tool-9ff9932becfe5a66","name":"shell","executed":false,"state":{"status":"comple
- [seq 116] tool call=chatcmpl-tool-bd2a44231053429a: {"type":"tool","id":"chatcmpl-tool-bd2a44231053429a","name":"shell","executed":false,"state":{"status":"comple
- [seq 130] tool call=chatcmpl-tool-8320b69146c2e4a6: {"type":"tool","id":"chatcmpl-tool-8320b69146c2e4a6","name":"grep","executed":false,"state":{"status":"complet
- [seq 130] tool call=chatcmpl-tool-bb7b81db417c7bf0: {"type":"tool","id":"chatcmpl-tool-bb7b81db417c7bf0","name":"shell","executed":false,"state":{"status":"comple
- [seq 144] tool call=chatcmpl-tool-9c7e310cdc29ad31: {"type":"tool","id":"chatcmpl-tool-9c7e310cdc29ad31","name":"grep","executed":false,"state":{"status":"complet
- [seq 144] tool call=chatcmpl-tool-bdfaed23bbeed56f: {"type":"tool","id":"chatcmpl-tool-bdfaed23bbeed56f","name":"grep","executed":false,"state":{"status":"complet
- [seq 158] tool call=chatcmpl-tool-80efc9790d48dc16: {"type":"tool","id":"chatcmpl-tool-80efc9790d48dc16","name":"shell","executed":false,"state":{"status":"comple
- [seq 158] tool call=chatcmpl-tool-bc7d4d79c312ba7f: {"type":"tool","id":"chatcmpl-tool-bc7d4d79c312ba7f","name":"shell","executed":false,"state":{"status":"comple
- [seq 172] tool call=chatcmpl-tool-a00d70e110550bec: {"type":"tool","id":"chatcmpl-tool-a00d70e110550bec","name":"shell","executed":false,"state":{"status":"comple
- [seq 172] tool call=chatcmpl-tool-9654f603c66774a2: {"type":"tool","id":"chatcmpl-tool-9654f603c66774a2","name":"shell","executed":false,"state":{"status":"comple
- [seq 186] tool call=chatcmpl-tool-b68a57f5a3663bb0: {"type":"tool","id":"chatcmpl-tool-b68a57f5a3663bb0","name":"shell","executed":false,"state":{"status":"comple
- [seq 186] tool call=chatcmpl-tool-87683c97e179b147: {"type":"tool","id":"chatcmpl-tool-87683c97e179b147","name":"grep","executed":false,"state":{"status":"complet
- [seq 200] tool call=chatcmpl-tool-8faaf94b163f9718: {"type":"tool","id":"chatcmpl-tool-8faaf94b163f9718","name":"grep","executed":false,"state":{"status":"complet
- [seq 200] tool call=chatcmpl-tool-93d1155ffa6f12b1: {"type":"tool","id":"chatcmpl-tool-93d1155ffa6f12b1","name":"shell","executed":false,"state":{"status":"comple
- [seq 215] tool call=chatcmpl-tool-9f1ba7cafb13032b: {"type":"tool","id":"chatcmpl-tool-9f1ba7cafb13032b","name":"shell","executed":false,"state":{"status":"comple
- [seq 215] tool call=chatcmpl-tool-9124a54095633d0d: {"type":"tool","id":"chatcmpl-tool-9124a54095633d0d","name":"shell","executed":false,"state":{"status":"comple
- [seq 229] tool call=chatcmpl-tool-87dfe8477372d7eb: {"type":"tool","id":"chatcmpl-tool-87dfe8477372d7eb","name":"shell","executed":false,"state":{"status":"comple
- [seq 229] tool call=chatcmpl-tool-b3eea47e0a666f49: {"type":"tool","id":"chatcmpl-tool-b3eea47e0a666f49","name":"grep","executed":false,"state":{"status":"complet
- [seq 243] tool call=chatcmpl-tool-b2011cf2cb263780: {"type":"tool","id":"chatcmpl-tool-b2011cf2cb263780","name":"shell","executed":false,"state":{"status":"comple
- [seq 243] tool call=chatcmpl-tool-96db5b16890583ac: {"type":"tool","id":"chatcmpl-tool-96db5b16890583ac","name":"shell","executed":false,"state":{"status":"comple
- [seq 257] tool call=chatcmpl-tool-bbc2d7bea0167bb6: {"type":"tool","id":"chatcmpl-tool-bbc2d7bea0167bb6","name":"shell","executed":false,"state":{"status":"comple
- [seq 257] tool call=chatcmpl-tool-a63762b447e4ab33: {"type":"tool","id":"chatcmpl-tool-a63762b447e4ab33","name":"shell","executed":false,"state":{"status":"comple
- [seq 271] tool call=chatcmpl-tool-a280a74abd7aec33: {"type":"tool","id":"chatcmpl-tool-a280a74abd7aec33","name":"grep","executed":false,"state":{"status":"complet
- [seq 281] tool call=chatcmpl-tool-a72b3f66a1791dee: {"type":"tool","id":"chatcmpl-tool-a72b3f66a1791dee","name":"shell","executed":false,"state":{"status":"comple
- [seq 281] tool call=chatcmpl-tool-b676def2478f22ed: {"type":"tool","id":"chatcmpl-tool-b676def2478f22ed","name":"shell","executed":false,"state":{"status":"comple
- [seq 295] tool call=chatcmpl-tool-91e40731fca607c5: {"type":"tool","id":"chatcmpl-tool-91e40731fca607c5","name":"shell","executed":false,"state":{"status":"comple
- [seq 295] tool call=chatcmpl-tool-93e2314056a1d8ba: {"type":"tool","id":"chatcmpl-tool-93e2314056a1d8ba","name":"shell","executed":false,"state":{"status":"comple
- [seq 309] tool call=chatcmpl-tool-91a2b05752c4bfc1: {"type":"tool","id":"chatcmpl-tool-91a2b05752c4bfc1","name":"grep","executed":false,"state":{"status":"complet
- [seq 309] tool call=chatcmpl-tool-830bc4844f14d817: {"type":"tool","id":"chatcmpl-tool-830bc4844f14d817","name":"grep","executed":false,"state":{"status":"complet
- [seq 323] tool call=chatcmpl-tool-bff432d78e4b0623: {"type":"tool","id":"chatcmpl-tool-bff432d78e4b0623","name":"shell","executed":false,"state":{"status":"comple
- [seq 323] tool call=chatcmpl-tool-964a408ae13da184: {"type":"tool","id":"chatcmpl-tool-964a408ae13da184","name":"grep","executed":false,"state":{"status":"complet
- [seq 337] tool call=chatcmpl-tool-a3c7256efaa3541a: {"type":"tool","id":"chatcmpl-tool-a3c7256efaa3541a","name":"grep","executed":false,"state":{"status":"complet
- [seq 337] tool call=chatcmpl-tool-a9fa6dd1ed72b35a: {"type":"tool","id":"chatcmpl-tool-a9fa6dd1ed72b35a","name":"grep","executed":false,"state":{"status":"complet
- [seq 351] tool call=chatcmpl-tool-ab04df8b63fafc9b: {"type":"tool","id":"chatcmpl-tool-ab04df8b63fafc9b","name":"grep","executed":false,"state":{"status":"complet
- [seq 351] tool call=chatcmpl-tool-9f1cc9dfc28c5bea: {"type":"tool","id":"chatcmpl-tool-9f1cc9dfc28c5bea","name":"grep","executed":false,"state":{"status":"complet
- [seq 351] tool call=chatcmpl-tool-9647757cb709a464: {"type":"tool","id":"chatcmpl-tool-9647757cb709a464","name":"grep","executed":false,"state":{"status":"complet
- [seq 369] tool call=chatcmpl-tool-8a5306091846f2ac: {"type":"tool","id":"chatcmpl-tool-8a5306091846f2ac","name":"shell","executed":false,"state":{"status":"comple
- [seq 369] tool call=chatcmpl-tool-b29bc84569be2b35: {"type":"tool","id":"chatcmpl-tool-b29bc84569be2b35","name":"grep","executed":false,"state":{"status":"complet
- [seq 385] tool call=chatcmpl-tool-a1202b7fcaf28744: {"type":"tool","id":"chatcmpl-tool-a1202b7fcaf28744","name":"read","executed":false,"state":{"status":"complet
- [seq 385] tool call=chatcmpl-tool-8a7e5dd4c07b85c8: {"type":"tool","id":"chatcmpl-tool-8a7e5dd4c07b85c8","name":"read","executed":false,"state":{"status":"complet
- [seq 385] tool call=chatcmpl-tool-b55272bd888cfccf: {"type":"tool","id":"chatcmpl-tool-b55272bd888cfccf","name":"read","executed":false,"state":{"status":"complet
- [seq 385] tool call=chatcmpl-tool-9e2aadf80eeacf39: {"type":"tool","id":"chatcmpl-tool-9e2aadf80eeacf39","name":"read","executed":false,"state":{"status":"complet
