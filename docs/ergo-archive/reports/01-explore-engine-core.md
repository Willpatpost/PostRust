# 01. Explore engine-core

- role: subagent (gen 1) | agent: explore | model: {"id":"Ergo","providerID":"odu","variant":"max"}
- session: `ses_dcabd5b28ffewLiwL2AKyoB1x7`
- parent: `ses_dcac11ec8ffen7yWc3pRBkBse6`
- created: 2026-12-02 00:38 | last activity: 2026-12-02 03:34 | idle outcome: succeeded
- messages: 23 | parts: 105
- tokens: in=1496835 out=17110 reasoning=8688
- full-fidelity raw (incl. every tool call + reasoning): `../raw/01-ses_dcabd5b28ffewLiwL2AKyoB1x7.jsonl`

## Task / prompt (first user message)

You are a subagent spawned by another session.
Thoroughly analyze crates/engine-core in ~\Code\GitHub\PostRust. Read the actual source (not just docs). Report: (1) module-by-module architecture and responsibilities, (2) the deterministic simulation spine design (event queue, clock, fingerprints, fixed-point/libm-free math, tick pipeline), (3) key data structures and invariants, (4) public API surface, (5) how zero-allocation/determinism is enforced, (6) tests and what they pin, (7) any notable risks/complexity/debt. Be concrete with file:line references and function names. Do not modify anything. Aim for a dense technical briefing ~1500-2500 words.

## Narrative (every text part, in order; reasoning traces live in the raw file)

### [seq 448 - 2026-12-02 02:47]

# `engine-core` technical briefing

## 1. Scope and architecture

`engine-core` is a dependency-free, `std`-only deterministic simulation crate. Its manifest has no direct crate dependencies, while the public module tree spans the event spine, persistence codecs, movement/collision, combat, NPC execution and saves, weapons, interaction, LOD, audio, weather, particles, and related mechanisms. The composition boundary is explicit: game policy implements `World::execute` and `World::fingerprint`; handlers receive an `ExecCtx` and cannot reach back into the spine (`~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:171-184`).

`lib.rs` is the public facade and re-export surface (`~\Code\GitHub\PostRust\crates\engine-core\src\lib.rs:50-148`). The constants `REGION_COUNT = 8`, `NPC_COUNT = 1000`, and `REGION_GRID = 16` are v1 wire-format data, not universal world policy; v2 world saves carry their own validated `WorldConfig`. The dominant implementation is `spine.rs`, roughly sixteen thousand lines including extensive inline test batteries. It should be treated as several tightly coupled mechanisms—scheduler, dependency graph, suspension, retention, fingerprinting, and persistence—rather than as a small clock wrapper.

The core types are deliberately plain data:

- `Tick`, event classes, schedules, event specifications, and execution records (`~\Code\GitHub\PostRust\crates\engine-core\src\event.rs:18-188`).
- `Spine<W>`, which owns canonical queues, blocked/held obligations, the execution ledger, derived indexes, configuration, and the world (`~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:2060-2330`).
- `Fingerprinter`, `Encoder`/`Decoder`, and `SaveError`, which provide stable, explicitly versioned observation and persistence formats.

## 2. Event-spine mechanics

### Identity, admission, and ordering

Scheduling is dense and cancellation-free: a successful admission receives `seq == next_seq`, then increments the frontier. Dependency IDs must already exist, so unknown dependencies and cycles are structurally rejected. Admission checks run before mutation; a refused specification consumes no identity, queue slot, or statistic (`spine.rs:3091-3138`, `3158-3235`).

Two configurable admission dimensions bound dependency-related work:

- **D**: raw dependencies per event.
- **F**: declared unfinished dependents per prerequisite.
- A third bound, **K**, limits follow-up emissions per execution.

Defaults are D=64, F=4096, K=1024 (`spine.rs:1186-1204`). Tightening these bounds affects future admissions; it does not rewrite already-admitted graphs, whose release work remains bounded by their admission-time shape (`spine.rs:3304-3340`).

Near and far queues use canonical `(due, seq)` priority. This is **queue priority**, not a global execution-order theorem: a blocked event can execute after a later sibling, and a late arrival can execute after work with a greater intended due. Tests deliberately pin both counterexamples (`~\Code\GitHub\PostRust\crates\engine-core\tests\spine_contracts.rs:342-388`). Cross-class ordering exists only through explicit dependencies.

`AtLogicalTime` fixes intended due time. `ExecutionRelative` anchors a follow-up to the producer’s **actual execution tick**, so an overdue cause shifts its consequences rather than manufacturing already-missed deadlines (`spine.rs:340-381`). Lateness is recorded explicitly in both statistics and `ExecutionRecord`.

### Tick execution and causal release

`run_tick` advances the clock first, then performs four drains:

1. Near work up to `near_reserve`.
2. Far work up to `budget - near_reserve`.
3. Near work with remaining budget.
4. Far work with whatever remains.

Thus near reservation is a guarantee, not a ceiling (`spine.rs:4817-4841`). Execution-budget exhaustion leaves due work queued and observable; it is never silently discarded.

`drain_due` examines the canonical queue head. Runnable events execute; due events with unmet dependencies enter the blocked map. Parking costs housekeeping budget but not execution budget (`spine.rs:6118-6221`).

`execute_now` establishes an important ordering:

- Append the execution record.
- Mark the event executed by removing it from `unfinished`.
- Run the world handler.
- Schedule admitted follow-ups.
- Synchronously release registered dependents (`spine.rs:6237-6410`).

Recording execution before the handler allows a follow-up to depend on its currently executing producer. Follow-up admission is transactional: the handler can inspect remaining K slots or use typed `try_*` methods. Over-K emissions are cropped and reported, not deferred; mandatory gameplay consequences must therefore be retained by game policy and re-emitted later if necessary (`spine.rs:186-338`).

Waiter release is atomic with execution. `remaining_deps` provides O(1) completion checks, while `waiting_on` preserves deterministic registration order. A released event returns to its original lane with its original `(due, seq)` identity. Atomic release may overshoot the housekeeping allowance; the allowance gates the next drain iteration, never a half-completed release (`spine.rs:6355-6410`, `6456-6511`).

### Live watermark and conservation

`processed_through()` is a live progress query, not finality. It returns no value if nothing has executed or if pending work sits at tick zero; otherwise it is bounded by both maximum executed intended-due and the earliest queued, blocked, or held obligation. Late scheduling can make it retreat (`spine.rs:2998-3060`). `max_executed_due()` is only a raw progress measure.

The central invariants are:

- Executed membership: `seq < next_seq && seq ∉ unfinished`.
- Dense allocation: `scheduled == next_seq`.
- Conservation: `scheduled == executed + queued + blocked + held`.
- Structural conservation: `executed == next_seq - |unfinished|`.

The implementation maintains these through `unfinished`, `remaining_deps`, `blocked_index`, `held_index`, `declared_fan_in`, and `max_executed_index` (`spine.rs:2097-2147`, `2285-2322`, `2972-2985`). Most of these indexes are derived, wire-invisible, and rebuilt after restore. `ledger()` is authoritative execution history; heap layout and hash-map representations are not observable logical state.

## 3. Fingerprints and determinism

Fingerprints use explicitly specified FNV-1a rather than `std` hashers. Writes are fixed-width little-endian, and strings are length-prefixed (`~\Code\GitHub\PostRust\crates\engine-core\src\fingerprint.rs:1-84`). Queue contents are canonically sorted before hashing; blocked and held structures use ordered maps; ledger records use execution order. Hash maps are lookup-only and never supply fingerprint iteration order.

Separate domains preserve historical meaning:

- `engine-core/spine/2` and `engine-core/state/2`.
- Lane-aware `spine-lanes/1` and `state-lanes/1`.
- Held-state `spine-held/1`.
- Compacted `spine-compacted/1` and `state-compacted/1`.

The base engine domain intentionally excludes lane and held extensions, while callers needing those semantics compose the corresponding domains (`spine.rs:5720-5916`). Compacted fingerprints additionally bind the prefix summary, summarized/retained counts, retained tail, and an unfinished-ID digest; two different compaction cuts therefore do not compare equal (`spine.rs:5968-6074`).

These 64-bit fingerprints are deterministic comparison and regression tools, not collision-resistant authentication. SHA-256 is used where a stronger derivation witness is required: compaction’s chained prefix summary.

## 4. Persistence and history compaction

The canonical wire layer uses little-endian primitives, bounded lengths/counts, domain tags, and typed errors (`~\Code\GitHub\PostRust\crates\engine-core\src\wire.rs:30-118`, `175-344`). Full saves use outer domain `sektor7/save/1` and spine domain `engine-core/spine-save/1`; compacted saves use `sektor7/save/2` and `engine-core/spine-history/2`. Restore dispatches on those tags and rejects cross-form reinterpretation (`spine.rs:6613-6705`).

Authoritative full-save state includes clock, frontier, budget/reserve, core statistics, both canonical lane queues, blocked and held sets, and the full ledger. Derived indexes are rebuilt. Admission bounds, retention policy/eligibility, diagnostics, lane reports/totals, suspension statistics, and housekeeping statistics are configuration or observation and resume at defaults (`spine.rs:6571-6598`).

Restore is fail-closed. It checks, among other things:

- Domain/version and normalized budget/reserve.
- Identity uniqueness and frontier bounds.
- Dependency resolvability.
- Dense allocation, structural conservation, and section conservation.
- Ledger counts, record/frontier/disjointness, chronological order, and late flags.
- Coherent blocked state and clock relationships.
- For v2: nonempty summary, `summarized + retained == executed`, summary length, retained-tail rules, and carried `max_executed_index` coherence (`spine.rs:6769-6883`).

Compaction retains a verbatim suffix and replaces the discarded prefix with a chained SHA-256 summary. A logical `head` avoids moving bytes during the cut; physical reclamation is amortized while retaining capacity (`spine.rs:4975-5054`). Full-history APIs such as `ledger()` and `engine_fingerprint()` panic on compacted spines, while `ledger_retained()`, `try_ledger_full()`, and `try_*` fingerprints provide explicit safe paths (`spine.rs:2870-2929`, `5922-5964`). Consumer-frontier checks distinguish ordinary safe compaction from an explicitly typed administrative override.

## 5. Allocation discipline and test evidence

The design targets allocation-free steady-state mechanisms, not a blanket “the engine never allocates” claim:

- Reused follow-up scratch avoids per-handler vector growth (`spine.rs:2251-2258`, `6295-6339`).
- Lookup-only hash maps are pre-reserved; diagnostic formatting is guarded by `would_log`.
- Structural B-tree nodes and ledger growth are measured and pinned.
- The main-path allocation test pins **19 events / 7,072 bytes cold** and **9 events / 3,024 bytes warm** for its named scenario, including allocation sequence determinism (`~\Code\GitHub\PostRust\crates\engine-core\tests\spine_allocations.rs:182-206`, `368-391`). The remaining warm allocations are documented structural costs, so these numbers should not be misreported as zero.

The integration suite supplies behavioral evidence beyond line coverage:

- Double-run fingerprint equality and perturbation sensitivity (`~\Code\GitHub\PostRust\crates\engine-core\tests\determinism.rs:122-180`).
- Queue priority, blocking, watermark retreat, lateness, execution-relative follow-ups, and bounded watermark queries (`~\Code\GitHub\PostRust\crates\engine-core\tests\spine_contracts.rs`).
- Golden save bytes, independent reference-codec agreement, byte-identical round trips, continuation invisibility, and repeated save/load cycles (`~\Code\GitHub\PostRust\crates\engine-core\tests\save_roundtrip.rs:45-180`).
- Exhaustive truncation and targeted corruption of versions, domains, enums, counts, identities, statistics, ordering, frontiers, and world sections (`~\Code\GitHub\PostRust\crates\engine-core\tests\save_corruption.rs:31-429`).
- Compaction chaining, independent-compaction agreement, accessor panics, corruption gates, and full-versus-compacted twin continuation (`~\Code\GitHub\PostRust\crates\engine-core\tests\spine_history.rs:256-333`, `539-665`).

## 6. Gameplay subsystems and determinism boundary

The player module uses IEEE `f32` trigonometry and square roots in movement and camera logic (`~\Code\GitHub\PostRust\crates\engine-core\src\player.rs:1362-1452`, `1729-1778`). Its two-level collision broad phase is lookup-only; candidates are restored to canonical slice order before exact resolution, and warm scratch paths avoid allocation. Combat similarly normalizes directions with `sqrt`, uses exact slab/segment tests, and shares one resolution path between linear and indexed broad phases so candidate discovery cannot change results (`~\Code\GitHub\PostRust\crates\engine-core\src\combat.rs:246-423`, `524-863`). Health transitions are bitwise-repeatable state transitions.

Therefore “libm-free” must not be generalized across the whole crate. The fixed-order, explicitly encoded spine/codec paths are distinct from gameplay code using `sin`, `cos`, and `sqrt`. Repeatability and broad-phase equivalence tests are strong evidence, but cross-platform bit identity for those floating-point paths still depends on the actual arithmetic and compiler/platform contract.

NPC execution provides bounded payload codecs, wake evaluation at actual execution time, caller-owned witness census buffers, indexed/linear census equivalence, and a deterministic execution-stream digest (`~\Code\GitHub\PostRust\crates\engine-core\src\npc_execution.rs:52-97`, `147-388`, `400-460`). NPC world persistence has a fixed v1 form and a configurable v2 form. V2 decoding validates configuration and identity/count relationships and supports caller-specific identity and reservation budgets before allocation; less-trusted callers should use `restore_with_limits` rather than the wire-maximum default (`~\Code\GitHub\PostRust\crates\engine-core\src\npc_world_save.rs:794-995`, `1262-1323`).

## 7. Principal risks

1. **Concentration of complexity:** `spine.rs` combines scheduling, dependency accounting, suspension, retention, fingerprints, and recovery. The invariant tests are substantial, but changes have a large interaction surface.
2. **Deliberate panic boundaries:** full-history and compacted-only APIs panic on misuse. Safe alternatives exist, but callers must respect `history_kind()`.
3. **History growth:** full ledgers grow indefinitely unless an explicit/configured retention policy is used.
4. **Measured, not universal, bounds:** D/F/K defaults and housekeeping constants are workload-informed assumptions. Already-admitted graphs can exceed later tightened caps, and atomic release can overshoot a per-tick allowance.
5. **Configuration restoration:** restored spines intentionally forget admission/retention configuration and observational counters; drivers must reapply policy.
6. **Fingerprint scope:** a 64-bit FNV match is not cryptographic proof, and compacted comparison includes the compaction cut rather than proving full-versus-compacted equivalence by itself.
7. **Decode affordability:** wire-valid v2 NPC input is not automatically affordable input; untrusted decoding requires explicit resource limits.

Overall, the crate’s strongest property is the explicit separation between canonical logical state, derived indexes, observational telemetry, and driver configuration. Its determinism and persistence claims are credible because canonical ordering, fail-closed restoration, and continuation/corruption tests are treated as executable contracts rather than documentation-only assurances.

### [seq 458 - 2026-12-02 03:22]

# `engine-core` technical briefing

## Executive summary

`engine-core` is a dependency-free, `std`-only simulation crate whose central abstraction is a deterministic event spine. The spine combines dense event identities, near/far scheduling lanes, causal dependencies, explicit lateness, live completeness watermarks, suspension, history compaction, fingerprints, and fail-closed persistence. Gameplay-facing modules add movement/collision, combat, NPC execution, weapons, interaction, LOD, and related mechanisms without moving game policy into the scheduler.

The strongest architectural property is the separation between:

- **Canonical logical state:** clock, event frontier, queues, blocked/held obligations, ledger, core statistics, and world state.
- **Derived state:** executed-membership support, dependency indexes, watermarks inputs, class indexes, and lane representations.
- **Configuration:** budgets, admission bounds, retention policy, and decode limits.
- **Observational state:** diagnostics, lane totals, suspension/housekeeping counters, and reports.

Only the first category is authoritative for save bytes and fingerprints. That boundary is implemented consistently and is heavily tested.

## 1. Public architecture and composition boundary

`lib.rs` is the public facade and re-export surface:

`~\Code\GitHub\PostRust\crates\engine-core\src\lib.rs:50-148`

The crate has no direct external dependencies. Its modules include the spine, clock, event/fingerprint/wire primitives, collision and player movement, combat and weapons, NPC behavior/execution/persistence, interaction, LOD, audio, particles, weather, timing, and diagnostics. `cell_grid` and `sha256` are private implementation modules.

The constants `REGION_COUNT`, `NPC_COUNT`, and `REGION_GRID` in `lib.rs:101-131` are explicitly **v1 wire-format values**, not general world-policy constants. V2 NPC world saves carry their own validated `WorldConfig`.

The principal game/engine boundary is:

- `World::execute(&mut self, event, ctx)` — executes game policy without direct access to the spine.
- `World::fingerprint(&self, fp)` — contributes order-stable logical world state.

See `~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:171-184`.

### Key public types

- `Tick`, `EventClass`, `EventId`, `EventSpec`, `Event`, `Schedule`, `ScheduleKind`, `ExecutionRecord`  
  `~\Code\GitHub\PostRust\crates\engine-core\src\event.rs:18-188`
- `Spine<W>`, `ExecCtx`, `World`, `FollowUpAdmission`, `HousekeepingAdmission`, `HistoryKind`, `CompactionError`, `Stats`, `LaneReport`
- `Fingerprinter`  
  `~\Code\GitHub\PostRust\crates\engine-core\src\fingerprint.rs:11-84`
- `Encoder`, `Decoder`, `SaveError`, `SaveWorld`  
  `~\Code\GitHub\PostRust\crates\engine-core\src\wire.rs:30-344`
- Gameplay-facing examples include `CollisionWorld`, `PlayerState`, `CombatIndex`, `AttackRequest`, `Health`, and the NPC save/execution types.

## 2. Canonical spine state

`Spine<W>` is declared at:

`~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:2060-2330`

Its important fields include:

- `clock` and dense allocation frontier `next_seq`.
- `near_queue` and `far_queue`.
- `blocked: BTreeMap<u64, Event>`.
- `waiting_on` and derived `remaining_deps`.
- `unfinished: BTreeSet<u64>`.
- `ledger` and logical `head`.
- Optional `compacted` history state.
- `held: BTreeMap<u64, Pending>` and derived `held_index`.
- `max_executed_index`.
- Core `Stats`, lane reports/totals, and diagnostic state.
- Reusable `scratch_follow_ups`.
- Optional, lazily materialized `class_index`.
- Derived `declared_fan_in`.
- Configuration such as `budget`, `near_reserve`, `admission`, and optional retention policy.

Several fields are deliberately derived and never serialized or fingerprinted as independent state: `blocked_index`, `remaining_deps`, `held_index`, `max_executed_index`, `class_index`, `declared_fan_in`, scratch buffers, and physical heap/lane-index layouts. Restore reconstructs them from canonical state.

## 3. Core scheduling invariants

### Dense identity and membership

Successful scheduling receives `seq == next_seq` and increments the frontier. Dependencies must reference already-allocated IDs, making unknown dependencies and cycles structurally impossible.

Executed membership is:

```text
seq < next_seq && seq ∉ unfinished
```

The associated conservation identities are:

```text
scheduled == next_seq
scheduled == executed + queued + blocked + held
executed == next_seq - |unfinished|
```

The implementation and restore gates are at `spine.rs:2135-2147`, `2370-2381`, `2972-2985`, and `6795-6835`.

### Admission

`validate_admission` performs frontier, D, and F checks before mutation:

`~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:3091-3138`

- **D:** raw dependency declarations per event.
- **F:** declared unfinished dependents per prerequisite.
- **K:** follow-up admissions per execution.

Defaults are D=64, F=4096, K=1024 (`spine.rs:1186-1204`). A refused specification consumes no event identity, queue slot, or statistic. Tightening bounds affects future work only; already-admitted graphs retain their admission-time shape (`spine.rs:3304-3340`).

### Queue priority is not global execution order

Near and far queues prioritize the minimum `(due, seq)` among currently due entries. That is a queue-priority contract, not a globally monotonic execution guarantee. Causal blocking and late arrivals can reorder execution:

`~\Code\GitHub\PostRust\crates\engine-core\tests\spine_contracts.rs:342-388`

Cross-class ordering exists only through explicit `depends_on` links.

`Schedule::AtLogicalTime` fixes intended due time. `Schedule::ExecutionRelative` anchors a follow-up to the producer’s actual execution tick (`spine.rs:340-381`). Execution after intended due time is first-class ledger data.

## 4. Tick execution and causal release

`run_tick` performs four phases:

1. Near work up to `near_reserve`.
2. Far work up to `budget - near_reserve`.
3. Near work with remaining budget.
4. Far work with remaining budget.

See `~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:4817-4841`.

Near reservation is therefore a guarantee, not a ceiling. Due work left by execution-budget or housekeeping exhaustion remains queued and observable.

`drain_due` executes runnable queue heads and parks causality-blocked events without consuming execution budget (`spine.rs:6118-6221`). Parking and waiter-release attempts consume housekeeping allowance.

`execute_now` establishes the critical ordering (`spine.rs:6237-6410`):

1. Append the execution record.
2. Remove the event from `unfinished`.
3. Invoke the world handler.
4. Schedule admitted follow-ups.
5. Synchronously release dependents.

Recording execution before the handler allows a follow-up to depend on its currently executing producer. Follow-up admission uses a reusable scratch vector. K-slot availability can be queried transactionally, and typed `try_*` methods return `Admitted` or `BeyondAdmissionCap`. Over-K emissions are cropped and reported, not deferred; mandatory gameplay consequences must be retained by world policy and re-emitted later if necessary (`spine.rs:186-338`).

Waiter release is atomic with execution. `remaining_deps` gives O(1) completion checks, while registration order remains deterministic. A released event returns to its original lane and retains its original `(due, seq)` identity. An atomic release may overshoot the housekeeping allowance; the allowance gates the next iteration rather than permitting a partial release (`spine.rs:6355-6511`).

## 5. Watermarks and progress

`processed_through()` is a live completeness measure, not irreversible finality:

`~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:2998-3060`

It returns `None` when nothing has executed or when pending work sits at tick zero. Otherwise it is bounded by:

- Maximum intended due among executed events.
- Earliest intended due among queued, blocked, or held work.

A late arrival can make the watermark retreat. `max_executed_due()` is only raw progress and must not be interpreted as completeness. Blocked and held indexes make the query logarithmic rather than a full history or blocked-map scan.

`run_to_completion` stops when no progressible queue work remains, even if held or permanently blocked obligations remain unfinished. Callers must use `has_unfinished_work`, `pending_count`, `blocked_count`, and `held_count` rather than treating termination as completion (`spine.rs:4947-4970`).

## 6. Fingerprints and determinism

Fingerprints use explicitly specified FNV-1a, not `std` hashers. Integers are little-endian and strings length-prefixed:

`~\Code\GitHub\PostRust\crates\engine-core\src\fingerprint.rs:1-84`

Queue contents are canonically sorted before hashing. Blocked and held maps use ordered iteration, and ledger records use execution order. Lookup-only hash maps never determine fingerprint order.

Separate domains preserve historical semantics:

- `engine-core/spine/2`, `engine-core/state/2`.
- `engine-core/spine-lanes/1`, `engine-core/state-lanes/1`.
- `engine-core/spine-held/1`.
- `engine-core/spine-compacted/1`, `engine-core/state-compacted/1`.

See `~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:5720-6074`.

The base domain deliberately excludes lane and held extensions; callers compose those domains when needed. Compacted fingerprints include the prefix summary, summarized/retained counts, retained tail, and an unfinished-ID digest. Different compaction cuts therefore do not compare equal.

These 64-bit fingerprints are deterministic regression and comparison tools, not collision-resistant authentication. SHA-256 is used for compaction’s chained prefix witness.

## 7. Save, restore, and compaction

The wire layer uses bounded counts/lengths, explicit domains, little-endian primitives, and typed errors:

`~\Code\GitHub\PostRust\crates\engine-core\src\wire.rs:30-118`

Formats are:

- Full: `sektor7/save/1` + `engine-core/spine-save/1`.
- Compacted: `sektor7/save/2` + `engine-core/spine-history/2`.

Restore dispatches on the outer domain and rejects cross-form reinterpretation:

`~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:6613-6705`

Authoritative full-save state includes clock, frontier, budget/reserve, core statistics, canonical queues, blocked/held sets, and full ledger. Derived indexes are rebuilt. Admission bounds, retention configuration/eligibility, diagnostics, lane totals, and suspension/housekeeping statistics resume at defaults (`spine.rs:6571-6598`).

Restore is fail-closed. Gates include:

- Domain/version and normalized budget/reserve.
- Identity uniqueness and frontier bounds.
- Dependency resolvability.
- Dense allocation and both conservation forms.
- Ledger count, record identity, order, clock coherence, and late flags.
- Coherent blocked state.
- V2 summary length/nonemptiness, `summarized + retained == executed`, retained-tail validity, and carried maximum-executed coherence.

See `~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:6769-6883`.

Compaction retains a verbatim suffix and authenticates discarded history through a chained SHA-256 prefix summary. A logical `head` makes the cut allocation-free and avoids immediate record movement; physical reclamation is amortized (`spine.rs:4975-5054`).

Full-history APIs such as `ledger()` and `engine_fingerprint()` panic on compacted spines. Safe alternatives are `ledger_retained()`, `try_ledger_full()`, and the `try_*` fingerprint variants (`spine.rs:2870-2929`, `5922-5964`).

## 8. Allocation discipline and verification evidence

The crate targets allocation-free steady-state mechanisms, not a blanket claim that execution never allocates:

- Follow-up scratch is reused with capacity retained.
- Lookup-only hash maps are pre-reserved.
- Suppressed diagnostics avoid formatting allocations through `would_log`.
- Structural B-tree nodes and ledger growth are explicitly measured.

The named spine scenario pins **19 allocation events / 7,072 bytes cold** and **9 events / 3,024 bytes warm**:

`~\Code\GitHub\PostRust\crates\engine-core\tests\spine_allocations.rs:182-206`

The warm figure includes documented structural costs; it should not be misreported as zero total allocation.

Other important verification evidence:

- **Determinism:** double-run fingerprint equality and scenario-perturbation sensitivity  
  `~\Code\GitHub\PostRust\crates\engine-core\tests\determinism.rs:122-180`
- **Spine contracts:** priority, blocking, watermark retreat, lateness, execution-relative follow-ups, and bounded watermark queries  
  `~\Code\GitHub\PostRust\crates\engine-core\tests\spine_contracts.rs`
- **Persistence:** golden bytes, independent reference-codec agreement, byte-identical round trips, continuation invisibility, repeated save/load cycles  
  `~\Code\GitHub\PostRust\crates\engine-core\tests\save_roundtrip.rs:45-180`
- **Corruption:** exhaustive truncation plus targeted mutation of domains, versions, enums, counts, identities, statistics, frontiers, ordering, and world sections  
  `~\Code\GitHub\PostRust\crates\engine-core\tests\save_corruption.rs:31-429`
- **History:** independent-compaction agreement, prefix chaining, accessor contracts, corruption gates, and full-versus-compacted twin continuation  
  `~\Code\GitHub\PostRust\crates\engine-core\tests\spine_history.rs:256-333` and `:539-665`

## 9. Gameplay subsystems and arithmetic boundary

Player movement and camera logic use IEEE `f32` `sin`, `cos`, and `sqrt`:

`~\Code\GitHub\PostRust\crates\engine-core\src\player.rs:1362-1452` and `:1729-1778`

Collision broad phases are lookup-only, restore candidates to canonical slice order, and reuse scratch storage. Combat uses square-root normalization and exact slab/segment tests; linear and indexed broad phases share the same resolution path:

`~\Code\GitHub\PostRust\crates\engine-core\src\combat.rs:246-423` and `:524-863`

Thus “libm-free” must not be generalized across the crate. The fixed-order spine and wire paths are distinct from gameplay floating-point arithmetic. Repeatability and equivalence tests are strong evidence, but cross-platform bit identity for those paths depends on the actual compiler/platform arithmetic contract.

NPC execution provides bounded payload codecs, actual-execution-time wake evaluation, caller-owned witness census buffers, indexed/linear equivalence, and deterministic stream digests:

`~\Code\GitHub\PostRust\crates\engine-core\src\npc_execution.rs:52-388` and `:400-460`

NPC world persistence supports fixed v1 and configurable v2 sections. V2 decode admission can bound identities and reservation bytes before allocation; less-trusted callers should use `restore_with_limits`:

`~\Code\GitHub\PostRust\crates\engine-core\src\npc_world_save.rs:794-995` and `:1262-1323`

## 10. Principal risks

1. **Complexity concentration:** `spine.rs` combines scheduling, dependencies, suspension, retention, fingerprints, and recovery. The tests are extensive, but the interaction surface is large.
2. **Deliberate panic boundaries:** full-history and compacted-only APIs panic on misuse. Safe variants exist, but callers must consult `history_kind()`.
3. **Unbounded default history:** ledgers grow until explicit or policy-driven compaction occurs.
4. **Measured caps are not universal proofs:** D/F/K defaults and housekeeping constants are workload-informed. Already-admitted graphs can exceed later tightened caps, and atomic release can overshoot a tick allowance.
5. **Configuration is not restored:** drivers must reapply admission, retention, and observational configuration after load.
6. **Fingerprint limitations:** FNV-1a is not cryptographic authentication, and compacted comparison includes the compaction cut.
7. **Decode affordability:** wire-valid v2 NPC data is not necessarily affordable; untrusted input needs explicit resource limits.
8. **Floating-point portability:** deterministic ordering does not by itself prove cross-platform bit identity for trigonometric or square-root gameplay paths.

Overall, the crate’s correctness argument rests on canonical ordering, explicit state classification, dense/conservation invariants, fail-closed restoration, and tests that compare continuation behavior rather than relying solely on documentation.

## Tool activity (compact; full payloads in the raw file)

- [seq 6] tool call=chatcmpl-tool-8a1d03cd5d16cae3: {"type":"tool","id":"chatcmpl-tool-8a1d03cd5d16cae3","name":"glob","executed":false,"state":{"status":"complet
- [seq 6] tool call=chatcmpl-tool-a5c9539ed2596c5f: {"type":"tool","id":"chatcmpl-tool-a5c9539ed2596c5f","name":"glob","executed":false,"state":{"status":"complet
- [seq 6] tool call=chatcmpl-tool-a79abbe363ed1663: {"type":"tool","id":"chatcmpl-tool-a79abbe363ed1663","name":"read","executed":false,"state":{"status":"complet
- [seq 6] tool call=chatcmpl-tool-96aa595da1232cee: {"type":"tool","id":"chatcmpl-tool-96aa595da1232cee","name":"glob","executed":false,"state":{"status":"complet
- [seq 30] tool call=chatcmpl-tool-ad4ea7949c78587d: {"type":"tool","id":"chatcmpl-tool-ad4ea7949c78587d","name":"shell","executed":false,"state":{"status":"comple
- [seq 30] tool call=chatcmpl-tool-82fb79cba3e59310: {"type":"tool","id":"chatcmpl-tool-82fb79cba3e59310","name":"read","executed":false,"state":{"status":"complet
- [seq 30] tool call=chatcmpl-tool-899a11587f24e069: {"type":"tool","id":"chatcmpl-tool-899a11587f24e069","name":"read","executed":false,"state":{"status":"complet
- [seq 30] tool call=chatcmpl-tool-b45ffd3d6b7144ef: {"type":"tool","id":"chatcmpl-tool-b45ffd3d6b7144ef","name":"read","executed":false,"state":{"status":"complet
- [seq 30] tool call=chatcmpl-tool-9515551705e96232: {"type":"tool","id":"chatcmpl-tool-9515551705e96232","name":"read","executed":false,"state":{"status":"complet
- [seq 30] tool call=chatcmpl-tool-884d69aeba5a6893: {"type":"tool","id":"chatcmpl-tool-884d69aeba5a6893","name":"read","executed":false,"state":{"status":"complet
- [seq 30] tool call=chatcmpl-tool-a17444f709cfdf99: {"type":"tool","id":"chatcmpl-tool-a17444f709cfdf99","name":"read","executed":false,"state":{"status":"complet
- [seq 64] tool call=chatcmpl-tool-963de85720dbc2d8: {"type":"tool","id":"chatcmpl-tool-963de85720dbc2d8","name":"grep","executed":false,"state":{"status":"complet
- [seq 64] tool call=chatcmpl-tool-aa8a4eab2fc5618e: {"type":"tool","id":"chatcmpl-tool-aa8a4eab2fc5618e","name":"grep","executed":false,"state":{"status":"complet
- [seq 64] tool call=chatcmpl-tool-a9530a1e38b00da5: {"type":"tool","id":"chatcmpl-tool-a9530a1e38b00da5","name":"grep","executed":false,"state":{"status":"complet
- [seq 64] tool call=chatcmpl-tool-8feb4ab8f523b438: {"type":"tool","id":"chatcmpl-tool-8feb4ab8f523b438","name":"grep","executed":false,"state":{"status":"complet
- [seq 86] tool call=chatcmpl-tool-a134dbb3fb430e59: {"type":"tool","id":"chatcmpl-tool-a134dbb3fb430e59","name":"grep","executed":false,"state":{"status":"complet
- [seq 86] tool call=chatcmpl-tool-a0ae7f58cb0a931a: {"type":"tool","id":"chatcmpl-tool-a0ae7f58cb0a931a","name":"read","executed":false,"state":{"status":"complet
- [seq 86] tool call=chatcmpl-tool-80ddb94deaf227f2: {"type":"tool","id":"chatcmpl-tool-80ddb94deaf227f2","name":"read","executed":false,"state":{"status":"complet
- [seq 86] tool call=chatcmpl-tool-9f5df3e617d85aac: {"type":"tool","id":"chatcmpl-tool-9f5df3e617d85aac","name":"read","executed":false,"state":{"status":"complet
- [seq 86] tool call=chatcmpl-tool-8cff4e4559f5e424: {"type":"tool","id":"chatcmpl-tool-8cff4e4559f5e424","name":"read","executed":false,"state":{"status":"complet
- [seq 112] tool call=chatcmpl-tool-b3aadded58670205: {"type":"tool","id":"chatcmpl-tool-b3aadded58670205","name":"read","executed":false,"state":{"status":"complet
- [seq 112] tool call=chatcmpl-tool-a1c17c65bd1efb67: {"type":"tool","id":"chatcmpl-tool-a1c17c65bd1efb67","name":"read","executed":false,"state":{"status":"complet
- [seq 112] tool call=chatcmpl-tool-95fe5e6b339a8046: {"type":"tool","id":"chatcmpl-tool-95fe5e6b339a8046","name":"read","executed":false,"state":{"status":"complet
- [seq 112] tool call=chatcmpl-tool-a73d1469f62c5c64: {"type":"tool","id":"chatcmpl-tool-a73d1469f62c5c64","name":"read","executed":false,"state":{"status":"complet
- [seq 112] tool call=chatcmpl-tool-afb879309308b74a: {"type":"tool","id":"chatcmpl-tool-afb879309308b74a","name":"read","executed":false,"state":{"status":"complet
- [seq 112] tool call=chatcmpl-tool-a0eb331fb68dadde: {"type":"tool","id":"chatcmpl-tool-a0eb331fb68dadde","name":"read","executed":false,"state":{"status":"complet
- [seq 112] tool call=chatcmpl-tool-aa983960d63ecd51: {"type":"tool","id":"chatcmpl-tool-aa983960d63ecd51","name":"read","executed":false,"state":{"status":"complet
- [seq 149] tool call=chatcmpl-tool-a484b1ee6ea7216a: {"type":"tool","id":"chatcmpl-tool-a484b1ee6ea7216a","name":"read","executed":false,"state":{"status":"complet
- [seq 149] tool call=chatcmpl-tool-94587ad538754791: {"type":"tool","id":"chatcmpl-tool-94587ad538754791","name":"read","executed":false,"state":{"status":"complet
- [seq 149] tool call=chatcmpl-tool-92907c7b726faf6c: {"type":"tool","id":"chatcmpl-tool-92907c7b726faf6c","name":"read","executed":false,"state":{"status":"complet
- [seq 149] tool call=chatcmpl-tool-97bd53022e58551a: {"type":"tool","id":"chatcmpl-tool-97bd53022e58551a","name":"read","executed":false,"state":{"status":"complet
- [seq 149] tool call=chatcmpl-tool-84c779d72facfbef: {"type":"tool","id":"chatcmpl-tool-84c779d72facfbef","name":"read","executed":false,"state":{"status":"complet
- [seq 149] tool call=chatcmpl-tool-93f4d62fc9ede458: {"type":"tool","id":"chatcmpl-tool-93f4d62fc9ede458","name":"read","executed":false,"state":{"status":"complet
- [seq 149] tool call=chatcmpl-tool-864f331dcdbea802: {"type":"tool","id":"chatcmpl-tool-864f331dcdbea802","name":"read","executed":false,"state":{"status":"complet
- [seq 149] tool call=chatcmpl-tool-b90b4e5fa3dba841: {"type":"tool","id":"chatcmpl-tool-b90b4e5fa3dba841","name":"read","executed":false,"state":{"status":"complet
- [seq 149] tool call=chatcmpl-tool-a66e0818be9d43fb: {"type":"tool","id":"chatcmpl-tool-a66e0818be9d43fb","name":"read","executed":false,"state":{"status":"complet
- [seq 149] tool call=chatcmpl-tool-98f50259f88370a5: {"type":"tool","id":"chatcmpl-tool-98f50259f88370a5","name":"read","executed":false,"state":{"status":"complet
- [seq 195] tool call=chatcmpl-tool-b570698665ad975e: {"type":"tool","id":"chatcmpl-tool-b570698665ad975e","name":"shell","executed":false,"state":{"status":"comple
- [seq 195] tool call=chatcmpl-tool-8a79bd27593df828: {"type":"tool","id":"chatcmpl-tool-8a79bd27593df828","name":"shell","executed":false,"state":{"status":"comple
- [seq 195] tool call=chatcmpl-tool-a7ad3f5b92442369: {"type":"tool","id":"chatcmpl-tool-a7ad3f5b92442369","name":"grep","executed":false,"state":{"status":"complet
- [seq 195] tool call=chatcmpl-tool-8186c282c5bf1e5d: {"type":"tool","id":"chatcmpl-tool-8186c282c5bf1e5d","name":"read","executed":false,"state":{"status":"complet
- [seq 195] tool call=chatcmpl-tool-a9c40555b259308c: {"type":"tool","id":"chatcmpl-tool-a9c40555b259308c","name":"read","executed":false,"state":{"status":"complet
- [seq 195] tool call=chatcmpl-tool-8347533ec4ff66c0: {"type":"tool","id":"chatcmpl-tool-8347533ec4ff66c0","name":"read","executed":false,"state":{"status":"complet
- [seq 195] tool call=chatcmpl-tool-bad114cea0670eab: {"type":"tool","id":"chatcmpl-tool-bad114cea0670eab","name":"read","executed":false,"state":{"status":"complet
- [seq 195] tool call=chatcmpl-tool-b87bb5bb70f31951: {"type":"tool","id":"chatcmpl-tool-b87bb5bb70f31951","name":"read","executed":false,"state":{"status":"complet
- [seq 233] tool call=chatcmpl-tool-ba8ba89f6dbfbf4a: {"type":"tool","id":"chatcmpl-tool-ba8ba89f6dbfbf4a","name":"read","executed":false,"state":{"status":"complet
- [seq 233] tool call=chatcmpl-tool-939370acd0231cf6: {"type":"tool","id":"chatcmpl-tool-939370acd0231cf6","name":"read","executed":false,"state":{"status":"complet
- [seq 233] tool call=chatcmpl-tool-95b38ba3ca438476: {"type":"tool","id":"chatcmpl-tool-95b38ba3ca438476","name":"read","executed":false,"state":{"status":"complet
- [seq 233] tool call=chatcmpl-tool-bedeadac5cab83ba: {"type":"tool","id":"chatcmpl-tool-bedeadac5cab83ba","name":"read","executed":false,"state":{"status":"complet
- [seq 233] tool call=chatcmpl-tool-9dc4e79993b5bda5: {"type":"tool","id":"chatcmpl-tool-9dc4e79993b5bda5","name":"read","executed":false,"state":{"status":"complet
- [seq 233] tool call=chatcmpl-tool-890d653c7389434d: {"type":"tool","id":"chatcmpl-tool-890d653c7389434d","name":"read","executed":false,"state":{"status":"complet
- [seq 233] tool call=chatcmpl-tool-82c3b9b2fc1db001: {"type":"tool","id":"chatcmpl-tool-82c3b9b2fc1db001","name":"read","executed":false,"state":{"status":"complet
- [seq 233] tool call=chatcmpl-tool-b114a376754fc361: {"type":"tool","id":"chatcmpl-tool-b114a376754fc361","name":"read","executed":false,"state":{"status":"complet
- [seq 271] tool call=chatcmpl-tool-9ae5845fc916003a: {"type":"tool","id":"chatcmpl-tool-9ae5845fc916003a","name":"grep","executed":false,"state":{"status":"complet
- [seq 271] tool call=chatcmpl-tool-abae8201643c1a34: {"type":"tool","id":"chatcmpl-tool-abae8201643c1a34","name":"grep","executed":false,"state":{"status":"complet
- [seq 271] tool call=chatcmpl-tool-bb9bdd10dd608a0c: {"type":"tool","id":"chatcmpl-tool-bb9bdd10dd608a0c","name":"grep","executed":false,"state":{"status":"complet
- [seq 271] tool call=chatcmpl-tool-9ca653cd5acb5432: {"type":"tool","id":"chatcmpl-tool-9ca653cd5acb5432","name":"read","executed":false,"state":{"status":"complet
- [seq 271] tool call=chatcmpl-tool-8a4b88770a0a1b26: {"type":"tool","id":"chatcmpl-tool-8a4b88770a0a1b26","name":"grep","executed":false,"state":{"status":"complet
- [seq 271] tool call=chatcmpl-tool-b3fa8b854bbfc7e5: {"type":"tool","id":"chatcmpl-tool-b3fa8b854bbfc7e5","name":"grep","executed":false,"state":{"status":"complet
- [seq 271] tool call=chatcmpl-tool-b937711523284f83: {"type":"tool","id":"chatcmpl-tool-b937711523284f83","name":"grep","executed":false,"state":{"status":"complet
- [seq 271] tool call=chatcmpl-tool-962d916e54c817e3: {"type":"tool","id":"chatcmpl-tool-962d916e54c817e3","name":"grep","executed":false,"state":{"status":"complet
- [seq 271] tool call=chatcmpl-tool-a49c72a919e21c5c: {"type":"tool","id":"chatcmpl-tool-a49c72a919e21c5c","name":"shell","executed":false,"state":{"status":"comple
- [seq 316] tool call=chatcmpl-tool-8c88cc51aeb3ae7b: {"type":"tool","id":"chatcmpl-tool-8c88cc51aeb3ae7b","name":"read","executed":false,"state":{"status":"complet
- [seq 316] tool call=chatcmpl-tool-8b41c790c0baeecb: {"type":"tool","id":"chatcmpl-tool-8b41c790c0baeecb","name":"grep","executed":false,"state":{"status":"complet
- [seq 316] tool call=chatcmpl-tool-8a1d3f6299c0b0ee: {"type":"tool","id":"chatcmpl-tool-8a1d3f6299c0b0ee","name":"grep","executed":false,"state":{"status":"complet
- [seq 316] tool call=chatcmpl-tool-b53d17b375808a81: {"type":"tool","id":"chatcmpl-tool-b53d17b375808a81","name":"grep","executed":false,"state":{"status":"complet
- [seq 316] tool call=chatcmpl-tool-8836790eec769fec: {"type":"tool","id":"chatcmpl-tool-8836790eec769fec","name":"grep","executed":false,"state":{"status":"complet
- [seq 342] tool call=chatcmpl-tool-90b4f436059d516a: {"type":"tool","id":"chatcmpl-tool-90b4f436059d516a","name":"read","executed":false,"state":{"status":"complet
- [seq 342] tool call=chatcmpl-tool-afd8f30f5c2165aa: {"type":"tool","id":"chatcmpl-tool-afd8f30f5c2165aa","name":"read","executed":false,"state":{"status":"complet
- [seq 342] tool call=chatcmpl-tool-bb9808995b870ffd: {"type":"tool","id":"chatcmpl-tool-bb9808995b870ffd","name":"read","executed":false,"state":{"status":"complet
- [seq 342] tool call=chatcmpl-tool-ab4287ff00c80e22: {"type":"tool","id":"chatcmpl-tool-ab4287ff00c80e22","name":"read","executed":false,"state":{"status":"complet
- [seq 342] tool call=chatcmpl-tool-bd328b154c02b5d6: {"type":"tool","id":"chatcmpl-tool-bd328b154c02b5d6","name":"read","executed":false,"state":{"status":"complet
- [seq 368] tool call=chatcmpl-tool-a40c4c9aa46427ff: {"type":"tool","id":"chatcmpl-tool-a40c4c9aa46427ff","name":"read","executed":false,"state":{"status":"complet
- [seq 368] tool call=chatcmpl-tool-94f85a047a956329: {"type":"tool","id":"chatcmpl-tool-94f85a047a956329","name":"read","executed":false,"state":{"status":"complet
- [seq 368] tool call=chatcmpl-tool-bffb1584b965d6d6: {"type":"tool","id":"chatcmpl-tool-bffb1584b965d6d6","name":"grep","executed":false,"state":{"status":"complet
- [seq 368] tool call=chatcmpl-tool-878eed031f368d0d: {"type":"tool","id":"chatcmpl-tool-878eed031f368d0d","name":"read","executed":false,"state":{"status":"complet
- [seq 368] tool call=chatcmpl-tool-a801b541f530ab17: {"type":"tool","id":"chatcmpl-tool-a801b541f530ab17","name":"read","executed":false,"state":{"status":"complet
- [seq 394] tool call=chatcmpl-tool-956a518eef417071: {"type":"tool","id":"chatcmpl-tool-956a518eef417071","name":"grep","executed":false,"state":{"status":"complet
- [seq 394] tool call=chatcmpl-tool-9cdbfecdf28e76a9: {"type":"tool","id":"chatcmpl-tool-9cdbfecdf28e76a9","name":"grep","executed":false,"state":{"status":"complet
- [seq 394] tool call=chatcmpl-tool-b2b33c52078b9fca: {"type":"tool","id":"chatcmpl-tool-b2b33c52078b9fca","name":"grep","executed":false,"state":{"status":"complet
- [seq 394] tool call=chatcmpl-tool-b2050653a485e8b5: {"type":"tool","id":"chatcmpl-tool-b2050653a485e8b5","name":"grep","executed":false,"state":{"status":"complet
- [seq 394] tool call=chatcmpl-tool-bdf670934bd75562: {"type":"tool","id":"chatcmpl-tool-bdf670934bd75562","name":"grep","executed":false,"state":{"status":"complet
- [seq 420] tool call=chatcmpl-tool-9a330f031b6015b1: {"type":"tool","id":"chatcmpl-tool-9a330f031b6015b1","name":"grep","executed":false,"state":{"status":"complet
- [seq 420] tool call=chatcmpl-tool-b766d1c8b0afc1d8: {"type":"tool","id":"chatcmpl-tool-b766d1c8b0afc1d8","name":"grep","executed":false,"state":{"status":"complet
- [seq 420] tool call=chatcmpl-tool-8d1121e6e9f80eb4: {"type":"tool","id":"chatcmpl-tool-8d1121e6e9f80eb4","name":"grep","executed":false,"state":{"status":"complet
- [seq 420] tool call=chatcmpl-tool-a6a3659b11201a92: {"type":"tool","id":"chatcmpl-tool-a6a3659b11201a92","name":"grep","executed":false,"state":{"status":"complet
- [seq 420] tool call=chatcmpl-tool-a36ae81ec3c233a3: {"type":"tool","id":"chatcmpl-tool-a36ae81ec3c233a3","name":"glob","executed":false,"state":{"status":"complet
