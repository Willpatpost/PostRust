<!-- ASSEMBLED 2026-12-03 by the GLM PostRust session (ses_dc7f29f91ffegRRrnp70ISjA85) from a read-only copy of the local opencode session store. The live store was never written to; only copies were read. -->

# PostRust — Ergo session compilation

Every report from the ten Ergo subagents and the main chat's own record, recovered verbatim from the session store, plus a synthesis of what the delivered document kept and dropped.

## Part 0 — What this is, and how to read it

**Origin.** The "Ergo PostRust" chat (main session `ses_dcac11ec8ffen7yWc3pRBkBse6`) ran on 2026-12-02 from 00:34 to 20:47: 197 messages, 567 parts, 75,726 output tokens. It spawned ten subagents — five overnight crate deep-dives (00:38–03:42) and five afternoon work programs (13:56–20:14) — whose final reports total 3,666 lines and 247,482 output tokens. Its deliverable, `docs/dec2audit.md` (1,012 lines; created as `dec12audit.md`, renamed to `dec2audit.md` by the GLM session), is a compression of that material. This archive preserves the uncompressed source.

**Method.** Extracted 2026-12-03 13:52 from a point-in-time copy of the local session store. `raw/*.jsonl` carries full fidelity (every message, tool-call payload, and reasoning trace, ~20 MB); `reports/*.md` carries per-session digests (task prompt, every assistant text part in order, compact tool log); this file organizes the decision-relevant core. `tools/extract_ergo.py` re-snapshots if the Ergo chat ever resumes.

**Fidelity rules.**

- Sections 1.4, Part 2, and Part 3 are **verbatim** — extracted mechanically from the transcripts, no rewording. The provenance lines and this Part 0 / Part 4 scaffolding are the only authored additions.
- Each subagent section carries the exact task it was given and its **final report** (the last narrative block of its session). Superseded interim briefings remain in the per-session digests; reasoning traces remain in the raw files.
- Part 4 is the **compiler's synthesis**, written by the GLM session (not by any Ergo session), and is marked as such.

**Reading order.** What matters for decisions: Part 4 first, then the reports it points at. Full-fidelity study: Parts 2–3 in order. The main chat's own engineering judgment: section 1.4.

---

# Part 1 — The main chat's arc and its own contributions

## 1.1 The three steering prompts (full text: `reports/00a-main-user-prompts.md`)

| 12-02 | seq | Prompt (gist) | Effect |
|---|---|---|---|
| 00:34 | 5 | "Analyze this project repository… unlimited time and tokens… you are the technical lead" | Five crate explore agents spawned 00:38 |
| 13:46 | 1618 | "Record everything into dec12audit.md… clean up the repo… goal: the most optimized game engine possible, better than Godot, Unity, Creation Engine, Unreal… you are the technical lead, my go-to chat, spawn as many more chats as you need" | Wave-2 programs spawned; document drafted |
| 16:44 | 2161 | "What is taking so long?" | Main chat admitted over-investment in verification; moved to writing |

## 1.2 The arc

| 12-02 | Event |
|---|---|
| 00:34 | Mandate (seq 5); main chat begins its own spine reading in parallel with the children |
| 00:38 | Subagents 01–05 spawned: engine-core, engine-persist, engine-renderer, shell+animation, engine-slice |
| 01:53–03:42 | 01–05 finish (all `idle outcome: succeeded`) |
| 04:09 | Main chat's own 558-line "source-first engineering report" (seq 1587) — section 1.4 below |
| 13:46 | seq 1618: record-everything + cleanup-plan + engine-goal mandate |
| 13:56 | Subagents 06 (cleanup debt, explore) + 07 (optimization strategy, optimizer) spawned |
| 14:29–16:07 | Five status updates: verification themes confirmed; two independent workstreams commissioned "so the document does not turn historical comments or unmeasured optimization ideas into facts" (seq 1725) |
| 15:39 | 07 finishes |
| 16:28 | Subagents 08 (cleanup candidates, explore) + 09 (verify audit claims, researcher) + 10 (baseline program, optimizer) spawned |
| 16:44 | seq 2161 "What is taking so long?" — answered at seq 2162: "I over-invested in repository-wide verification and reading large evidence files before drafting" |
| 17:31 / 17:56 / 19:15 / 19:53 | 06 / 10 / 09 / 08 finish (08 last activity 20:14) |
| 20:47 | seq 2655: `dec12audit.md` delivered — 1,012 lines: findings register, cleanup phases C0–C5, editor stages D0–D3, workloads W1–W12, roadmap R0–R6, seven owner decisions (§12) |

## 1.3 What the main chat itself contributed (beyond orchestration)

- **Its own 558-line engineering report at 04:09** (verbatim in 1.4), written from its own spine reading plus the five overnight reports. It independently found the `consequence-batch/1` prose drift, the stale persistence crate header, and the front-door/no-mode documentation drift. Its P1/P2 register is the origin of the D0–D3 editor data-model stages in the delivered document.
- **The orchestration pattern**: five independent verification workstreams (06–10) commissioned specifically to keep the document from converting historical comments or unmeasured ideas into facts.
- **The final assembly**: `dec2audit.md`, structure as in the 20:47 row above.
- **Its acknowledged failure mode** (seq 2162, quoted in 1.2) — the reason the user felt information loss: ~4,300 lines of verbatim subagent and self-authored material were compressed into a 1,012-line document while also fighting for time.

Branch/file provenance: delivered as `docs/dec12audit.md` on branch `docs/dec12audit`; renamed by the GLM session to `docs/dec2audit.md` on branch `docs/dec2audit` (commit `5fe41ef`). No `dec12` string survives in the branch's tree or commit message; the GitHub activity feed and local reflog retain immutable historical traces.

<!-- MAIN CHAT NARRATIVE - verbatim from reports/00-ergo-postrust-main.md: every assistant text section, in session order -->

## 1.4 The main chat's full narrative (verbatim, in session order)

### [seq 9 - 2026-12-02 00:34]

I'll start by getting a comprehensive view of the repository structure, its documentation, and its current state.

### [seq 76 - 2026-12-02 00:36]

This is a large, heavily-documented codebase. I'll dispatch parallel deep-dives into each major subsystem while I read the core source myself.

### [seq 104 - 2026-12-02 00:38]

While those run, I'll read the core spine myself.

### [seq 1587 - 2026-12-02 04:09]

# PostRust: source-first engineering report

## Executive assessment

PostRust is best understood as a **determinism- and recovery-focused game/simulation engine with a Vulkan renderer and an early desktop editor**, rather than as a general-purpose engine comparable to Unity, Godot, or Unreal.

Its strongest properties are:

1. **A canonical deterministic simulation core.** `engine-core` owns the campaign clock, event scheduling, execution ledger, stable fingerprints, and versioned save wire format. Game policy is kept behind `World`/`SaveWorld` traits.
2. **Unusually deep persistence engineering.** The persistence layer goes well beyond saving a snapshot: it includes content-addressed revisions, journals, commit/confirmation states, recovery classification, rotation, checkpoints, bounded reads, and verified reclamation.
3. **A typed, measurement-conscious Vulkan renderer.** Scene admission, frame submission, pass planning, resource growth, sparse population updates, staging, retirement, capture, and device-loss handling are explicit contracts rather than an unstructured demo renderer.
4. **Strong verification discipline.** Cross-platform CI, exact test-cardinality gates, headless/feature-isolation builds, process-death tests, differential tests, byte-identity checks, allocation witnesses, and GPU-specific gates all protect different failure classes.
5. **A real but narrow editor frontier.** The M5 sample alpha supports project creation/opening, object selection and movement, durable save/reopen, journal-backed undo, isolated play mode, a strict glTF subset importer, and portable sample generation.

Its principal liabilities are:

- Very large integration modules, especially in `engine-slice`.
- Documentation drift: some crate-level comments still describe older architectures.
- A narrow editor data model: one authored scene object with asset references, not a general multi-entity scene graph.
- Tight coupling between the editor project and the campaign/session/journal machinery.
- A large legacy CLI, benchmark, and demo surface sharing a package with the product editor.
- Platform and durability qualifications that cannot be reduced to ordinary unit-test success: GPU behavior, real process death, and OS/power-loss durability remain distinct evidence classes.

No source-confirmed, currently failing P0 correctness defect emerged from this inspection. The risks below are engineering and product-maturity risks, not claims that the current tree is broken.

---

## 1. Evidence base and repository shape

**Inspected baseline**

- HEAD: `5c9d9d9b79888f781086312e381df0a2813d94ce`
- Worktree: clean
- Tracked Rust inventory: **348 files, 412,786 physical lines**
- Repository left unmodified.

The line counts include inline tests, integration tests, demos, and support code; they are not production-only LOC.

| Crate | Rust lines | Primary responsibility |
|---|---:|---|
| `engine-core` | 63,685 | Deterministic simulation, canonical wire state, fingerprints, gameplay primitives |
| `engine-persist` | 116,969 | Revision storage, journals, commit pipeline, recovery, rotation, reclamation |
| `engine-renderer` | 62,834 | Vulkan rendering, scene admission, frame planning, resources, capture |
| `engine-shell` | 5,749 | SDL3 window, input intents, pacing, audio cues |
| `engine-animation` | 4,778 | Deterministic skeletal animation and CPU skinning reference |
| `engine-slice` | 158,705 | Composition, gameplay scenarios, CLI, campaign crossing, editor |
| Other tracked Rust | 66 | Files outside those crate totals |

This is a **source and current-workflow inspection**, not a fresh execution of the full test matrix, GPU rig, or benchmark suite. Exact CI values below are the gates currently declared in `.github/workflows/engine-ci.yml`; older local logs should not be treated as current-HEAD runtime evidence.

---

## 2. Architecture and dependency discipline

### 2.1 Crate boundaries

The broad dependency direction is sound:

- `engine-core` is the base and has **no external dependencies**.
- `engine-persist` builds on `engine-core`’s wire primitives.
- `engine-animation` is a small independent deterministic core using only `bytemuck`.
- `engine-shell` owns SDL window/input/audio lifecycle.
- `engine-renderer` uses `engine-core`, `engine-animation`, SDL for surface integration, and Vulkan through `ash`.
- `engine-slice` is the composition layer where simulation, persistence, presentation, gameplay, CLI, and editor concerns meet.

The renderer does not depend on persistence, and the shell does not own campaign simulation. That separation is important: rendering and OS time cannot silently become canonical simulation inputs.

The normal external dependency surface remains small:

- `ash`
- `sdl3`
- optional `rusqlite`
- `sha2`
- `bytemuck`
- `font8x8`

`naga` is renderer build/dev-only, and `sdl3-sys` is target-scoped. SDL is built from vendored source through CMake; SQLite can be built as bundled C. Thus “dependency-light” does not mean “toolchain-light” for the full presentation build.

### 2.2 Feature topology is meaningful

`engine-slice` has two largely independent feature axes:

- `sqlite`: enables the SQLite-backed project/store surface.
- `presentation`: enables SDL and Vulkan dependencies and all interactive graphics routes.

Important configurations are:

- Default: `sqlite + presentation`
- Headless with SQLite: `--no-default-features --features sqlite`
- Local-only and headless: `--no-default-features`

A build without SQLite does **not** silently substitute the weaker local provider when a database is requested. It fails with a typed `SqliteNotBuilt`-style refusal. Similarly, a headless build recognizes presentation modes but refuses them explicitly rather than failing later inside SDL/Vulkan initialization.

Test-only crash and composite-publication facilities are also compile-time gated. CI checks that feature-disabled production artifacts do not contain the test activation symbols.

### 2.3 Toolchain and unsafe policy

Workspace-wide facts include:

- Rust edition 2024
- Resolver 3
- Measured MSRV 1.91
- CI toolchain 1.99.1
- `unsafe_code = "deny"` as the normal policy
- `undocumented_unsafe_blocks = "warn"`, which becomes a failure under the `-D warnings` gates

The renderer is the deliberate unsafe-containment exception. Vulkan FFI is concentrated in its private Vulkan modules with an invariants manifest and `SAFETY` documentation. This is a reasonable boundary, although it remains one of the highest-consequence areas of the codebase.

---

## 3. Deterministic simulation: the strongest architectural center

### 3.1 Canonical state and game-policy separation

The central abstraction is `Spine<W: World>` in `crates/engine-core/src/spine.rs`.

`World` supplies:

- Event execution through `execute`
- Canonical logical-state fingerprinting
- Game-specific behavior outside the reusable engine mechanism

`SaveWorld` extends that boundary with canonical world-section encoding and fail-closed restoration. The engine owns framing, integrity, scheduling state, and wire discipline; the application owns its world representation.

This is a good foundation for future scripting or data-driven gameplay: policy can change without making the scheduler or persistence layer game-specific.

### 3.2 Scheduling and execution

The event model provides:

- Deterministic `(due, seq)` priority within an event class
- Near/far execution lanes
- A guaranteed near-field reservation with unused budget redistributed near-first
- Explicit blocked, queued, held, and executed states
- Bounded `run_to_completion(max_ticks)` behavior for runaway follow-up graphs

The distinction between “no runnable work” and “no unfinished work” is important. Held obligations can remain while execution is suspended; they are not silently treated as completed.

The execution ledger supports both replay/audit reasoning and explicit compaction. Compaction summarizes old records into an authenticated SHA-256 prefix while retaining a verbatim tail. It is a history-representation operation, not a license to alter logical state.

### 3.3 Fingerprints and wire format

Two different integrity/identity tools are used appropriately:

- **FNV-1a 64-bit** for stable logical-state fingerprints
- **SHA-256** for stronger content/history integrity where required

The fingerprint implementation avoids `std` hashers because their output is not a stable cross-version contract. It also requires ordered input; unordered map traversal must not leak into a fingerprint.

The canonical wire format uses:

- Fixed-width little-endian integers
- Explicit lengths and domain tags
- Versioned save formats
- Checked arithmetic
- Canonical collection ordering
- Duplicate identity rejection
- Bounds checked before allocation
- Rejection of trailing or malformed data

This is a fail-closed decoder design. It does not attempt to “repair” malformed saves, which is the correct bias for deterministic state.

`engine-core` hand-rolls SHA-256 despite `sha2` being available in `engine-persist`. That duplication is a consequence of the zero-dependency core boundary, not accidental dependency sprawl.

### 3.4 Limits of the determinism claim

The deterministic claim is strongest for:

- Canonical simulation state
- Event ordering
- Save bytes and fingerprints
- Fixed-order gameplay and animation calculations
- Headless replay paths

It does **not** automatically imply deterministic:

- Wall-clock frame pacing
- OS/window behavior
- GPU execution across vendors
- Storage timing
- Audio callback timing
- Every editor interaction

The shell explicitly uses OS monotonic time for pacing only. The renderer has controlled capture contracts, but those are separate from simulation determinism.

---

## 4. Persistence: deep, capable, and proof-heavy

### 4.1 Storage and revision model

`engine-persist` implements several distinct layers:

1. **Content-addressed objects** with structural domain separation.
2. **Versioned, hash-chained revision records**.
3. **Canonical medium providers**:
   - `LocalFileMedium`
   - optional `SqliteMedium`
4. **T1 journals and transaction durability states**.
5. **A gameplay `CommitPipeline`** with pending/confirmed/reconciliation concepts.
6. **Recovery discovery, classification, reconstruction, and reconciliation**.
7. **Rotation, checkpoints, residency accounting, and verified reclamation**.

Append results distinguish `Accepted`, `RejectedStaleParent`, and `Unknown`. `Unknown` is reconciled under the lock rather than guessed. Accepted writes also carry an honest durability tier rather than treating every successful write as equivalent.

### 4.2 Recovery and reclamation

The recovery stack does not assume that the newest file or record is automatically authoritative. It examines journal generations, revision ancestry, checkpoints, completion evidence, and transaction state.

Reclamation is similarly evidence-driven:

- Reachability analysis
- Authenticated ancestry walks
- Witness manifests/shards
- Batch and range completion records
- Checkpoint/skip information
- Coordinated historical-identity eviction

This is much safer than blind garbage collection, but it creates a large proof surface. Changes in this area need differential, fault-injection, and real process-death tests; ordinary unit tests are insufficient.

### 4.3 Provider and durability boundaries

The local provider’s documented qualification is principally the **process-crash tier**. The crate explicitly does not claim acknowledged-revision survival across OS crash or sudden power loss from the standard-library file/fsync/rename sequence alone.

SQLite is the default transactional provider and the editor project’s store. Even there, callers should respect the reported durability and recovery contracts rather than treating “commit returned” as a universal hardware guarantee.

SHA-256 provides integrity and content identity, **not signer authentication**. A valid hash does not establish who authored data.

### 4.4 Concrete documentation drift

The persistence crate header is stale in an important way:

- `crates/engine-persist/src/lib.rs:27-31` says the commit pipeline, T1 journals, and compaction/retention do not live in the crate.
- The same file exports `journal`, `pipeline`, `rotation`, `reclaim`, `residency`, and related modules at lines 63–109.

There is also version-language drift:

- `crates/engine-persist/src/pipeline.rs:17` and nearby comments describe `consequence-batch/1`.
- The enforced constant at `pipeline.rs:204` is `consequence-batch/2`.

This is not a runtime failure, but it is consequential documentation debt: the header understates the crate’s responsibilities and can lead an integrator to reason from the wrong protocol version.

---

## 5. Renderer, animation, and shell

### 5.1 Renderer architecture

The renderer is a single-backend Vulkan implementation using `ash`, with SDL supplying surface/instance integration. `naga` compiles the shader sources at build time; no external shader compiler is required on the target machine.

Important architectural surfaces include:

- `SceneDescription` / `SceneProgram` for admitted scene content
- `FrameSubmission` for typed per-frame inputs
- `FramePlan` for pass/resource coordination
- Explicit output-target and capture contracts
- Typed scene replacement and generation tracking
- Indexed geometry and primitive-group culling
- Resident static-region upload
- Sparse instance/pose updates
- Demand-sized resource growth
- A bounded staging pool
- Fence-aware deferred retirement
- Swapchain recreation on resize, out-of-date, and suboptimal conditions
- A device-loss latch that poisons subsequent entry points with typed errors

This is substantially more structured than a conventional “draw the demo scene” renderer. In particular, resource lifetime and publication ordering are treated as correctness contracts.

The renderer is not a multi-API RHI or a general-purpose render graph. It is an engine-specific Vulkan pipeline with explicit, increasingly data-driven scene and frame contracts.

### 5.2 Renderer performance mechanisms

The source shows several mechanisms aimed at avoiding population- or art-volume-proportional per-frame work:

- Static geometry uploaded once and retained
- Sparse dirty-span writes for populations
- Indexed geometry rather than unconditional expansion
- Primitive-group culling
- Demand-sized growth instead of fixed maximum allocations
- Staging and retirement accounting
- Separation of static and dynamic scene content

These are good architectural choices. Historical benchmark records should not, however, be quoted as fresh performance results without rerunning the named workloads and comparing equivalent outputs.

### 5.3 Animation

`engine-animation` is a successful extraction of deterministic CPU animation from the renderer:

- Clip and keyframe model
- Joint hierarchy
- Libm-free turn/rotation machinery
- Pose sampling and matrix composition
- CPU skinning reference
- Canonical pose-byte packing
- Bounded skeletal asset admission and retained bind data

The renderer retains GPU packing, capacity, and generation concerns. Stable re-export paths preserve compatibility while allowing headless consumers to depend on animation without pulling in Vulkan.

### 5.4 Shell and audio

The shell owns:

- SDL window creation and event pumping
- CPU-side frame pacing
- Input intents and edge state
- Focus-loss handling and stale-input prevention
- Relative mouse capture
- Resize/quit lifecycle
- Text-entry ownership
- One-shot audio cues

Audio uses an SDL stream callback and preallocated mixing resources. It is intentionally a cue surface, not a general music, DSP, or audio-graph system. Audio cannot affect simulation outcomes.

The shell is not a complete cross-platform UI/input layer. IME composition, accessibility, gamepad abstraction, and richer text editing should not be assumed merely because basic text-entry ownership exists.

---

## 6. `engine-slice`: composition, gameplay, and the editor

### 6.1 The integration crate is both a strength and a liability

`engine-slice` is where the engine becomes a product:

- NPC and region simulation
- Campaign/session crossing
- Save/recovery orchestration
- Replay and deterministic scenario drivers
- Encounter/combat/player demos
- Benchmarks and soak workloads
- Typed CLI
- Desktop project hub and editor

Keeping composition here preserves lower-crate boundaries. However, at 158,705 Rust lines it also concentrates substantial product and diagnostic complexity in one package.

Examples of large integration files:

| File | Lines |
|---|---:|
| `crates/engine-core/src/spine.rs` | 16,015 |
| `crates/engine-slice/src/crossing.rs` | 7,176 |
| `crates/engine-persist/src/pipeline.rs` | 5,729 |
| `crates/engine-slice/src/app/hub.rs` | 4,693 |
| `crates/engine-slice/src/persist_demo.rs` | 3,964 |
| `crates/engine-slice/src/app/gltf.rs` | 3,676 |
| `crates/engine-slice/src/main.rs` | 2,609 |

These files contain significant inline test material, so their size does not directly equal production complexity. Nevertheless, they indicate high change coupling and review cost.

### 6.2 Typed CLI and front door

The CLI now parses argv into a typed `Command` before initializing stores, windows, or workloads. It rejects:

- Ambiguous mode combinations
- Unknown options
- Missing values
- Many malformed values that previously fell back silently to defaults

In presentation builds, zero arguments opens the project hub. `--stdin` is now the explicit workbench path.

The strictness is not absolute:

- Some historical numeric clamps remain intentional.
- Positional junk with no mode can still reach the hub.
- The binary retains dozens of demo, benchmark, soak, and diagnostic modes.

That is a reasonable compatibility posture, but the product editor and developer diagnostics would benefit from clearer packaging separation.

### 6.3 Editor project model

The M5 project model is real and durable, but narrow.

`Project` in `crates/engine-slice/src/app.rs:64-190` contains:

- A `Spine<NpcWorld>`
- A `RegionDirector`
- One `SceneObject`
- A `SessionCrossing`
- The canonical project root and campaign name

`SceneObject` in `app/scene.rs` contains:

- Stable ID and name
- One translation
- A canonical list of asset references

Asset bytes live in the project-root asset store, not inline in scene content. This keeps scene-save cost independent of art volume and reuses persistence content hashes.

The important limitation is that this is **one authored scene object with attached static assets**, not a general collection of independently editable entities. There is no general component model, prefab system, arbitrary scene hierarchy, or multi-object property editor yet.

The editor is also coupled to campaign infrastructure: opening a project recovers a campaign spine and journal, and saving a scene revision uses the campaign clock and crossing authority. That provides strong recovery and undo semantics, but it is a heavier foundation than a standalone document-oriented editor would need.

### 6.4 Editing, undo, and play isolation

The editing path includes:

- Viewport picking and ground-plane dragging
- Outliner/inspector selection synchronization
- Numeric transform entry
- Cancel/restore behavior
- Dirty state derived from working-vs-saved values
- Finite-coordinate validation
- Stable object identity

Undo has two cooperating layers:

1. A bounded in-session reversible-op stack.
2. Journal-recovered history reconstructed when the project opens.

Undo and redo are inverse/forward authored-scene transactions through the existing commit path. There is no second undo journal and no rebuild-by-replay requirement.

Play mode is structurally isolated. `PlaySession::start` derives its own collision world and player state and holds no reference to the project or edit machine. Pause, single-tick step, stop, scripted input, trace fingerprints, and presentation interpolation are supported. Stopping discards the runtime instance rather than merging runtime changes back into authored data.

### 6.5 Asset import and sample alpha

The glTF importer is deliberately strict:

- Hand-parsed subset
- Static mesh data and admitted material shape
- Typed refusals for unsupported features
- No general PNG/JPEG decoding path
- Unsupported texture/sampler forms refused rather than approximated

This is preferable to a permissive importer that silently changes assets, but it is not yet a broad content pipeline.

The portable sample-alpha model is also deliberate:

- Self-contained directory rather than installer
- Runtime pieces and first-run guidance included
- No shipped pregenerated sample project
- The sample generator remains available as tooling
- Generated projects are location-bound; relocation is refused with `journal-root/location-mismatch`

That binding protects journal/project identity, but it is a real portability and UX limitation. It should be addressed through an explicit export/relocation/migration design, not by weakening identity checks.

---

## 7. Verification and CI

### 7.1 Current exact count gates

The triples below are **passed / ignored / test-result-line counts**, not unique test-case totals. Tests may run in several configurations.

| CI shard | Current declared pin |
|---|---:|
| Core, non-Darwin: core + animation + shell | `713 / 2 / 25` |
| Core, Darwin: core + animation; shell runs separately | `647 / 1 / 18` |
| Persist, Linux | `922 / 0 / 14` |
| Persist, Darwin | `919 / 0 / 14` |
| Persist, other platforms | `868 / 0 / 14` |
| Isolated release renderer | `398 / 0 / 9` |
| Heavy g1 | `647 / 48 / 59` |
| Heavy g2 | `104 / 14 / 14` |
| Heavy g3 | `257 / 7 / 20` |

These gates detect silently lost tests, changed feature boundaries, and missing result streams. They are useful cardinality controls, but they are **not coverage proofs**. A test can be present and still assert the wrong property.

### 7.2 Verification breadth

The workflow and test organization cover several distinct evidence classes:

- Formatting and `clippy -D warnings`
- Workspace and per-crate test shards
- Windows, Linux, and macOS placement
- Isolated release renderer tests
- Local-only persistence builds
- Headless composition without graphics dependencies
- Feature-disabled production-path tests
- Activation-symbol isolation
- Real child-process death/recovery tests
- Differential provider and recovery tests
- Byte-identical save/fingerprint checks
- Allocation and bounded-residency witnesses
- Renderer resource/capture/culling witnesses
- GPU/rig-specific tests, including ignored or separately gated cases

The exact pins also create maintenance overhead: every intentional test addition requires a measured pin update. That is acceptable if treated as an audit trail, but the workflow’s large historical comment blocks are themselves becoming difficult to navigate.

---

## 8. Principal risks and technical debt

### P1 — Correct the load-bearing documentation drift

The persistence header and `consequence-batch/1` comments no longer describe the enforced implementation. `engine-slice/src/lib.rs` also still describes the old stdin-oriented no-mode fallback, while `main.rs` now opens the hub.

**Recommended action:** make module headers describe current contracts, move campaign history behind links, and add a small documentation/domain-consistency check for critical protocol literals.

### P1 — Treat the editor data model as the next architectural boundary

The current model is sufficient for the sample-alpha workflow but not for a general editor. Campaign coupling and a single `SceneObject` will become increasingly restrictive as soon as multi-object editing, components, prefabs, or richer assets arrive.

**Recommended action:** define an explicit authored-document model separate from runtime campaign state, while retaining the existing canonical encoding and journal/commit infrastructure. Do not rewrite persistence to achieve that separation.

### P1 — Keep durability and hardware claims within their evidence class

Process-crash tests do not prove power-loss durability. Software/headless renderer tests do not prove all swapchain, present-mode, multi-GPU, or device-loss behavior. Ignored GPU tests are not equivalent to broad hardware coverage.

**Recommended action:** maintain an explicit qualification matrix for provider durability, OS/filesystem, GPU/vendor, present mode, and capture mode. Keep unsupported claims out of product documentation.

### P2 — Reduce integration hotspots without arbitrary size targets

The largest files combine protocol, orchestration, compatibility, and tests. Splitting by line count alone would create fragmentation; splitting by change reason is more valuable.

Likely boundaries include:

- CLI parsing vs product dispatch vs diagnostic command implementations
- Campaign recovery orchestration vs codec definitions
- Hub window/event plumbing vs project/session state
- glTF container parsing vs subset validation vs renderer-scene construction
- Persistence public facade vs internal recovery/reclamation machinery

Characterization and byte-identity tests should precede structural movement.

### P2 — Separate the product from the diagnostic harness

The same `engine-slice` package is simultaneously the editor product, demo suite, benchmark harness, soak driver, and compatibility surface. Feature flags remove graphics or SQLite, but not the conceptual coupling.

**Recommended action:** consider a thin product binary and a separate diagnostics/developer binary over shared libraries. This would reduce CLI growth and make the supported user surface clearer.

### P2 — Narrow the persistence public surface

`engine-persist` publicly exposes a large amount of specialized recovery and reclamation machinery. That aids testing and composition but turns internal proof structures into de facto API.

**Recommended action:** distinguish the supported application facade from expert/diagnostic APIs, and document compatibility expectations for each.

### P2 — Preserve the strict importer while expanding it deliberately

The glTF subset is correctly fail-closed, but its limitations constrain real projects. Texture decoding, material variants, multiple meshes/primitives, and scene hierarchy should arrive as versioned admissions with explicit refusals—not permissive best-effort behavior.

### P2 — Treat sample relocation as a product workflow

Location binding is defensible as an identity rule but surprising for a “portable sample.” A future export/import or rebind operation should preserve authenticated history and make any identity change explicit.

### P2 — Keep performance claims tied to named workloads

The source contains substantial performance machinery, but performance remains hardware-, scene-, provider-, and workload-dependent. Allocation counts, medians, p99, and output-equivalence checks are more meaningful than isolated speedup claims.

---

## 9. Recommended engineering sequence

1. **Repair current-truth documentation.** Prioritize persistence protocol/version text and the front-door/CLI description.
2. **Characterize and modularize integration hotspots.** Preserve public behavior, save bytes, fingerprints, and CLI contracts while splitting by responsibility.
3. **Define the next editor document model.** Support multiple authored objects and explicit asset ownership without making runtime campaign state the document itself.
4. **Harden project lifecycle UX.** Reopen/recovery, interrupted save, backup/restore, close-with-unsaved-work, and sample relocation should remain first-class acceptance scenarios.
5. **Expand verification where risk is highest.** Real process death, provider durability, renderer device/swapchain behavior, and importer malformed-input coverage deserve more weight than additional demo modes.
6. **Only then broaden scripting, physics, and gameplay frameworks.** The `World` boundary and isolated play session are good foundations, but adding those systems before stabilizing the authored-document model would multiply migration cost.

---

## Bottom line

PostRust’s **simulation and persistence cores are substantially more rigorous than its editor’s current product surface**. The renderer is a serious typed Vulkan implementation, and the verification culture is a major asset. The M5 editor is a credible sample alpha, not yet a general authoring environment.

The next phase should not be “add more demos.” It should be **clarify current contracts, separate the authored document from campaign runtime state, modularize the integration layer, and preserve the determinism/recovery evidence while broadening the editor model**.

The repository remains unchanged.

### [seq 1619 - 2026-12-02 13:51]

I’ll turn the audit into a repository-level technical plan, then validate the cleanup inventory and forward roadmap against the current tree before writing `dec12audit.md`. I’ll make routine decisions myself and leave only genuinely owner-level choices as explicit decision points.

### [seq 1713 - 2026-12-02 14:29]

The current tree is clean, and I’ve confirmed two additional cleanup themes to include: the root/contributor documentation still undersells the editor and points readers at a control plane with older status language, while the CI and source trees retain substantial historical narrative that should be separated from current contracts rather than indiscriminately deleted. I’m drafting the audit with explicit cleanup packages, performance workloads, architectural gates, and ownership rules.

### [seq 1725 - 2026-12-02 14:50]

The current tree is clean at `5c9d9d9`. I’ve confirmed three concrete documentation-truth failures and several cleanup candidates. I’m also having two independent read-only workstreams check the cleanup inventory and the performance program so the document does not turn historical comments or unmeasured optimization ideas into facts.

### [seq 1737 - 2026-12-02 15:15]

The current tree confirms the main cleanup themes: stale “current” indexes and crate headers, historical CI commentary mixed with live gates, a few dead-code suppression sites requiring individual disposition, and several large integration files. I’m also treating the performance goal as a measurable engineering program—not a blanket claim that PostRust already exceeds mature engines.

### [seq 1750 - 2026-12-02 15:40]

The current tree confirms the main cleanup themes: stale crate/front-door documentation, campaign-history comments mixed into active source and CI, a few explicit dead-code allowances that need classification, and product/editor code still sharing the integration-test crate. I’m making the document distinguish verified findings from deletion candidates so cleanup does not destroy historical evidence or public surface accidentally.

### [seq 1766 - 2026-12-02 16:07]

I have the performance program and current-HEAD evidence boundaries. I’m now consolidating the audit into `docs/dec12audit.md`, with a cleanup sequence that preserves historical evidence and a development sequence that puts the authored project/document model ahead of further feature expansion.

### [seq 2162 - 2026-12-02 16:44]

It has taken longer than it should because I over-invested in repository-wide verification and reading large evidence files before drafting. The audit is now sufficiently scoped; I’m moving directly to writing `docs/dec12audit.md`, with one final factual cross-check rather than more broad exploration.

No source files have been changed, and the two untracked GLM documents remain untouched.

### [seq 2655 - 2026-12-02 20:47]

Created **`docs/dec12audit.md`** — a 1,012-line audit and forward plan at HEAD `5c9d9d9b79888f781086312e381df0a2813d94ce`.

It includes:

- Current six-crate architecture, feature boundaries, determinism model, and M5 editor/alpha status.
- Prioritized findings covering documentation drift, the broken CI count-gate negative control, renderer SAFETY-lint gap, non-finite audio behavior, dead code, and integration hotspots.
- Cleanup phases **C0–C5** with verification gates and historical-preservation rules.
- Editor/persistence separation through **D0–D3**, including a versioned deterministic scene-document migration.
- A current-HEAD performance program with twelve named workloads, **W1–W12**, equivalence requirements, and a competitive measurement scorecard.
- Development stages **R0–R6**, risk register, immediate checklist, semantic-anchor repairs, and declared CI pins.
- Seven explicit owner decisions in §12.

No source, tests, CI, or existing documentation were changed. The two concurrent untracked GLM documents remain untouched. No builds, tests, or benchmarks were run; the document clearly distinguishes source verification from unexecuted evidence.

The recommended next step is owner ratification of the bounded cleanup and baseline program before implementation begins.

<!-- VERBATIM CORE - assembled mechanically from reports/*.md; do not hand-edit inside the markers -->

# Part 2 - The five crate deep-dives (subagents 01-05, overnight run 00:38-03:42)

Each subagent received a read-only crate-analysis task and returned a dense technical briefing. Below: the exact task, then the final report verbatim (the last narrative block of its session). Superseded interim briefings from the same sessions remain in the per-session digests.

---

## 2.1 Subagent 01 - Explore engine-core

> subagent session `ses_dcabd5b28ffewLiwL2AKyoB1x7` (agent: explore, model: {"id":"Ergo","providerID":"odu","variant":"max"}) | ran 2026-12-02 00:38 to 2026-12-02 03:34 | 23 messages, 105 parts, 17110 output tokens | interim narrative sections in this session: 1 | full transcript: `raw/01-ses_dcabd5b28ffewLiwL2AKyoB1x7.jsonl` | per-session digest: `reports/01-explore-engine-core.md`

**Task given to this subagent:**

> You are a subagent spawned by another session.
> Thoroughly analyze crates/engine-core in ~\Code\GitHub\PostRust. Read the actual source (not just docs). Report: (1) module-by-module architecture and responsibilities, (2) the deterministic simulation spine design (event queue, clock, fingerprints, fixed-point/libm-free math, tick pipeline), (3) key data structures and invariants, (4) public API surface, (5) how zero-allocation/determinism is enforced, (6) tests and what they pin, (7) any notable risks/complexity/debt. Be concrete with file:line references and function names. Do not modify anything. Aim for a dense technical briefing ~1500-2500 words.
>
> ## Narrative (every text part, in order; reasoning traces live in the raw file)

**Final report, verbatim:**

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

---

## 2.2 Subagent 02 - Explore engine-persist

> subagent session `ses_dcabd5b27ffehtk7k6TT3J2I0q` (agent: explore, model: {"id":"Ergo","providerID":"odu","variant":"max"}) | ran 2026-12-02 00:38 to 2026-12-02 03:39 | 44 messages, 143 parts, 17807 output tokens | interim narrative sections in this session: 2 | full transcript: `raw/02-ses_dcabd5b27ffehtk7k6TT3J2I0q.jsonl` | per-session digest: `reports/02-explore-engine-persist.md`

**Task given to this subagent:**

> You are a subagent spawned by another session.
> Thoroughly analyze crates/engine-persist in ~\Code\GitHub\PostRust. Read actual source. Report: (1) architecture and module layering (journal, revision store, commit pipeline, recovery, sqlite vs local providers, reclaim, rotation, residency, migration), (2) the on-disk formats/protocols (head protocol, envelopes, hash chain, content addressing), (3) crash-safety and recovery model, (4) public API surface, (5) feature gates and test strategy, (6) notable risks/complexity/debt. Concrete file:line refs and function names. Do not modify anything. Dense technical briefing ~1500-2500 words.
>
> ## Narrative (every text part, in order; reasoning traces live in the raw file)

**Final report, verbatim:**

# engine-persist technical briefing

## 1. Scope and architectural shape

`engine-persist` is a synchronous persistence kernel with three distinct layers: **content-addressed canonical state**, a **T1 transaction journal**, and the **T3 commit/recovery pipeline**. Its dependency direction is `engine-core → engine-persist → application`; it uses engine-core’s bounded wire primitives, adds `sha2`, and optionally `rusqlite` ([lib.rs:8-21](~\Code\GitHub\PostRust\crates\engine-persist\src\lib.rs#L8-L21), [Cargo.toml:9-21](~\Code\GitHub\PostRust\crates\engine-persist\Cargo.toml#L9-L21)).

The principal module boundaries are:

- **Identity and codecs:** `hash.rs`, `record.rs`, `consequence.rs`, and `envelope.rs` define content identity, revision chaining, occurrence coverage, and atomic consequential deltas. Checkpoint metadata, confirmed-ledger segments, composite manifests, and reclamation records build on the same domain-tagged canonical-encoding discipline.
- **Canonical storage:** `CanonicalMedium` abstracts conditional append, verified reads, chain validation, reconciliation, durability tier, and provider-authenticated reclamation ([medium.rs:532-750](~\Code\GitHub\PostRust\crates\engine-persist\src\medium.rs#L532-L750)). Implementations are `LocalFileMedium` and, under the default feature, `SqliteMedium`.
- **Shared validation:** private `chain_walk.rs` owns the common cold founding→HEAD walk, suffix walk, trusted cursor, skip-aware descent, and frozen refusal rules. Providers retain their materially different parts: file versus SQL loaders, `HEAD.lock` versus a SQL transaction, and provider-specific statistics ([chain_walk.rs:1-76](~\Code\GitHub\PostRust\crates\engine-persist\src\chain_walk.rs#L1-L76)). The `ChainReads` seam exposes only the required hash-verifying load operations rather than a broad provider abstraction.
- **Durability workflow:** `journal.rs` implements T1; `pipeline.rs` implements per-key phases and canonical T3 confirmation; `recovery.rs` is a pure recovery function over anchor, journal, and verified canonical evidence.
- **Maintenance:** `rotation.rs`, `reclaim.rs` plus `reclaim/`, `residency.rs`, `checkpoint.rs`, and feature-gated `migrate.rs` handle journal generations, verify-before-delete retention, cold confirmed-identity residency, checkpoint skip metadata, and offline local→SQLite migration.

The local provider is split by change reason into `layout`, `head_protocol`, `walks`, `orphan`, `reclaim_exec`, and `timings`; SQLite similarly separates `meta`, `rows`, `walks`, `backup`, and `reclaim_exec`.

## 2. Core types and on-disk protocols

### Identity and revision records

`Hash` is SHA-256 over complete domain-tagged object bytes; domain separation comes from the canonical encoding itself ([hash.rs:21-71](~\Code\GitHub\PostRust\crates\engine-persist\src\hash.rs#L21-L71)).

`RevisionRecord` carries:

- `RecordKind` and `AuthorityMode`;
- epoch and parent;
- an optional chain-unique idempotency key;
- informational tick;
- sorted-unique `content_refs`;
- sorted-unique `depends_on` ([record.rs:58-81](~\Code\GitHub\PostRust\crates\engine-persist\src\record.rs#L58-L81)).

`canonical_bytes()` writes `sektor7/engine-persist/revision-record/1`, version, and fields; `id()` hashes those bytes. Strict decoding rejects noncanonical ordering, trailing data, invalid kind/parent combinations, and unsupported versions ([record.rs:163-225](~\Code\GitHub\PostRust\crates\engine-persist\src\record.rs#L163-L225)). `try_regular()` refuses an unrepresentable child of a `u64::MAX` parent epoch.

### Local file store

The layout is `objects/<hex hash>`, `HEAD`, `HEAD.lock`, and `quarantine/`. `HEAD` contains `sektor7/engine-persist/head/1`, a version, and the 32-byte head identity. Truncation, trailing bytes, or a wrong version produce `MediumError::CorruptHead` ([local.rs:97-113](~\Code\GitHub\PostRust\crates\engine-persist\src\local.rs#L97-L113), [local.rs:491-518](~\Code\GitHub\PostRust\crates\engine-persist\src\local.rs#L491-L518)).

`LocalFileMedium::append_locked()` implements the publication protocol ([head_protocol.rs:45-202](~\Code\GitHub\PostRust\crates\engine-persist\src\local\head_protocol.rs#L45-L202)):

1. Hold the OS-managed `HEAD.lock`.
2. Read and validate the observed head through the trusted cursor.
3. Compare it with `expected_parent`; mismatch returns `RejectedStaleParent`.
4. Check epoch/parent linkage, idempotency-key uniqueness, dependency ancestry, and composite publication fences.
5. Write missing objects insert-once, sync every object—including reused ones—and sync the objects directory on Unix.
6. Write and fsync `HEAD.tmp`, then atomically rename it over `HEAD`; the rename is the linearization point.
7. Sync the root directory where supported and advance the cursor.

An existing object is accepted only if its bytes hash to the expected identity. A mismatching **unreferenced** object is quarantined and rewritten; a mismatching **referenced** object is fail-closed corruption. Quarantine preserves bytes and a reason file—it never deletes ([head_protocol.rs:280-326](~\Code\GitHub\PostRust\crates\engine-persist\src\local\head_protocol.rs#L280-L326), [orphan.rs:19-83](~\Code\GitHub\PostRust\crates\engine-persist\src\local\orphan.rs#L19-L83)). Session open cold-walks the chain and sweeps unreferenced entries into quarantine ([layout.rs:75-90](~\Code\GitHub\PostRust\crates\engine-persist\src\local\layout.rs#L75-L90)).

### SQLite store

The schema contains `meta`, `objects`, and `records`; records also carry epoch, parent, idempotency key, kind, and tick. A partial unique index enforces chain-wide idempotency-key uniqueness ([sqlite/meta.rs:35-63](~\Code\GitHub\PostRust\crates\engine-persist\src\sqlite\meta.rs#L35-L63)).

`SqliteMedium` requires WAL plus `synchronous=FULL` and verifies actual configuration rather than assuming requests succeeded. One `BEGIN IMMEDIATE` transaction contains object inserts, record insertion, and `meta.head` update; successful `COMMIT` is the acceptance boundary ([sqlite.rs:1-23](~\Code\GitHub\PostRust\crates\engine-persist\src\sqlite.rs#L1-L23), [sqlite.rs:620-653](~\Code\GitHub\PostRust\crates\engine-persist\src\sqlite.rs#L620-L653)). SQLite has no orphan-file protocol: rollback removes uncommitted work, while unreferenced committed objects remain content-addressed evidence.

### T1 journal

The journal has a versioned header followed by `[u64 little-endian length][record]` frames. Every record hashes the previous record’s bytes, anchored at the header hash. A transaction consists of capture records followed by a commit record carrying transaction identity, sequence, count, capture-set digest, identities, source position, classification, dependencies, frontier, and plan ([journal.rs:5-21](~\Code\GitHub\PostRust\crates\engine-persist\src\journal.rs#L5-L21)).

`TransactionId` hashes stable identity material—consequential identities, classification, and plan—while excluding retry-variable position, tick, spans, and deltas. Matching payloads retry idempotently; the same identity with a different payload fails as `ConflictingPayload` ([journal.rs:101-108](~\Code\GitHub\PostRust\crates\engine-persist\src\journal.rs#L101-L108), [journal.rs:3256-3275](~\Code\GitHub\PostRust\crates\engine-persist\src\journal.rs#L3256-L3275)). Scans stream one bounded frame at a time; the 4 GiB file ceiling is a refusal limit, not a working-set allocation ([journal.rs:123-137](~\Code\GitHub\PostRust\crates\engine-persist\src\journal.rs#L123-L137)).

Other important formats are the `.active` journal pointer, `MIGRATED` tombstone, checkpoint metadata with its non-circular self-skip marker, and rotation-authored confirmed-ledger directory/segments plus a fixed-size membership sketch.

## 3. Crash safety and recovery invariants

The central abstraction is that uncertainty is an **outcome**, not an inferred error. `AppendOutcome` is `Accepted`, `RejectedStaleParent`, or `Unknown`; reconciliation returns `Installed`, `NotInstalled`, or `Unverifiable` ([medium.rs:81-114](~\Code\GitHub\PostRust\crates\engine-persist\src\medium.rs#L81-L114)).

Key invariants are:

- **No guessed commit result.** Local failures from object writing through post-publication directory sync produce `Unknown` with a typed reason. `reconcile_locked()` performs a full verified walk before declaring a candidate installed ([head_protocol.rs:378-429](~\Code\GitHub\PostRust\crates\engine-persist\src\local\head_protocol.rs#L378-L429)).
- **SQLite failure classification.** `BEGIN` contention, clean rollback, `RollbackUncertain`, and `CommitUncertain` remain distinct; only the latter two are ambiguous dispositions.
- **Honest durability tiers.** `SyncTier` distinguishes Unix `FullPosixSequence`, Windows `ProcessCrashOnly`, and verified SQLite `TransactionalWalFull` ([medium.rs:15-47](~\Code\GitHub\PostRust\crates\engine-persist\src\medium.rs#L15-L47)).
- **Acknowledgment is session-local.** The journal distinguishes readable captures, valid committed frames, caller-observed T1 acknowledgment, and canonical T3 confirmation. Acknowledgment is never persisted or fabricated after reload ([journal.rs:23-50](~\Code\GitHub\PostRust\crates\engine-persist\src\journal.rs#L23-L50)).
- **Torn tail versus committed corruption.** A torn trailing region is inert and truncated by the next writer; semantically invalid committed history, or damage beneath a later valid commit, fails closed.
- **T3 requires verified inclusion.** `Accepted` alone never confirms a consequence. The pipeline reads the batch back by content identity, verifies chain inclusion, and validates every consequence’s producing transaction, coverage, and effect commitment ([pipeline.rs:15-38](~\Code\GitHub\PostRust\crates\engine-persist\src\pipeline.rs#L15-L38)).

`append_transaction()` places the live path’s single fsync at the commit record. `reconcile_write()` resolves ambiguous commit writes by rereading and verifying.

`recovery::reconcile()` is pure and idempotent ([recovery.rs:1-22](~\Code\GitHub\PostRust\crates\engine-persist\src\recovery.rs#L1-L22), [recovery.rs:495-520](~\Code\GitHub\PostRust\crates\engine-persist\src\recovery.rs#L495-L520)):

- **Contract A** restores each actionable envelope’s missing occurrence spans exactly once by identity, atomically updating counters and durable/provisional lanes.
- T1 presence alone never suppresses recovery. Suppression requires verified canonical inclusion or materialized snapshot coverage.
- **Contract B** uses the anchor/source temporal relationship and milestone/coverage coherence to classify transition recovery; contradictions fail closed rather than inventing simulation history.
- Recovered state becomes durable only through the caller’s next atomic snapshot/revision publication; canonical re-drive is a separate pipeline action.

Rotation writes and scan-verifies a re-anchored survivor journal before atomically flipping `.active`; the old journal remains evidence. Pointer-directory sync failure yields `PointerDurability::Unresolved`, blocking further authoritative writes until repaired ([rotation.rs:1-29](~\Code\GitHub\PostRust\crates\engine-persist\src\rotation.rs#L1-L29), [rotation.rs:51-73](~\Code\GitHub\PostRust\crates\engine-persist\src\rotation.rs#L51-L73)).

Reclamation is two-phase: a deterministic audit is installed and verified on-chain **before** destructive action; deletion is then restartable and idempotent. The provider independently authenticates the directive under its coordination boundary—a caller manifest is only a candidate ([reclaim.rs:1-18](~\Code\GitHub\PostRust\crates\engine-persist\src\reclaim.rs#L1-L18), [medium.rs:725-750](~\Code\GitHub\PostRust\crates\engine-persist\src\medium.rs#L725-L750)).

Migration is offline and restartable: copy/verify, seal the source, activate the target with write-once provenance, then archive. Normal local opens refuse a `MIGRATED` store, and normal SQLite opens refuse a `migration-pending` target ([migrate.rs:849-905](~\Code\GitHub\PostRust\crates\engine-persist\src\migrate.rs#L849-L905), [sqlite/meta.rs:93-167](~\Code\GitHub\PostRust\crates\engine-persist\src\sqlite\meta.rs#L93-L167)).

## 4. Public API surface

The main consumer-facing types are:

- `LocalFileMedium::{open, open_with}` and `SqliteMedium::{open, open_with, open_existing, open_read_only}`.
- `CanonicalMedium` for `head`, `append`, `append_composite`, `read_record`, `read_object`, `validate`, `reconcile_unknown`, `durability_tier`, and reclamation operations.
- `T1Journal::{append_transaction, append_cancellation, reconcile_write, transaction_status, is_actionable}`.
- `CommitPipeline<M>` with `stage`, `capture`, `mark_applied`, `commit_canonical`, `reconcile_pending`, `retry_pending`, `status`, `retention_stats`, and cold-confirmed queries; `CommitVerifier<M>` and `CommitAuthority` expose the underlying confirmation machinery.
- `recovery::{reconcile, reconcile_from_parts}`, `rotate_session_journal`, `migrate_local_to_sqlite`, and the reclamation publication/directive types.
- Typed failures through `MediumError`, `JournalError`, `PipelineError`, `RecoveryError`, `SessionRotationError`, and `MigrationError`.

A notable safety property is `AdmittedAppend`: generic `append()` applies domain gates, while providers receive an unforgeable in-crate admission receipt through `append_admitted()`. External callers can transport that receipt but cannot construct one ([medium.rs:543-642](~\Code\GitHub\PostRust\crates\engine-persist\src\medium.rs#L543-L642)).

The API is synchronous and `&mut`-serialized; applications must supply writer coordination or transport. It does not silently turn uncertain operations into retryable successes.

## 5. Feature gates and verification evidence

Features are:

- `sqlite` — default; disabling all default features produces a local-only build. SQLite-requiring operations fail with `SqliteNotBuilt`, never a silent local downgrade ([lib.rs:41-61](~\Code\GitHub\PostRust\crates\engine-persist\src\lib.rs#L41-L61)).
- `composite-test-fixture` — compiles the otherwise absent test-only composite-publication activation.
- `crash-test-seams` — compiles reclamation process-exit seams only for the relevant test harness ([Cargo.toml:23-53](~\Code\GitHub\PostRust\crates\engine-persist\Cargo.toml#L23-L53)).

Evidence present in the tree includes:

- **Real-process crash tests:** `tests/process.rs` spawns children that hard-exit at storage boundaries, covering multi-writer CAS, lock release on death, old-or-new crash states, cross-process reconciliation, corrupt-history refusal, and bounded waits ([process.rs:1-29](~\Code\GitHub\PostRust\crates\engine-persist\tests\process.rs#L1-L29)).
- **Full-stack crash tests:** `b3_process.rs` drives journal + local medium + pipeline through W2/W4 windows, proving no fabricated acknowledgment and exactly-once recovery. `journal_process.rs` isolates journal crash behavior.
- **Differential oracles:** `walk_differential.rs` compares local and SQLite summaries, cursors, and refusal strings over adversarial chains; `journal_streaming_differential.rs` pins streaming scans against the retained whole-file reference; `residency_cold_differential.rs` checks resident, cold, and reference confirmed-identity paths.
- **Protocol models:** `admission_model.rs` and `retirement_model.rs` explore composite admission and retirement state machines. These are design/model checks, not evidence that composite reclamation is production-enabled.
- **Feature-isolated tests:** composite integration targets require their explicit features, and the local reclamation crash seams are compile-time excluded from ordinary builds.
- **Fault injection:** local, journal, SQLite, rotation, and reclamation fault points exercise ambiguous windows rather than only clean error paths.

This briefing is based on source inspection; I did not execute the test suite during this read-only investigation.

## 6. Risks, complexity, and debt

1. **Windows durability remains the central operational risk.** The local provider explicitly permits the N−1-valid/N-lost power-loss scenario; acknowledged local revisions are process-crash durable only ([medium.rs:28-34](~\Code\GitHub\PostRust\crates\engine-persist\src\medium.rs#L28-L34)). SQLite’s stronger tier rests on documented WAL/`FULL` semantics, not power-cut tests on development hardware.

2. **Composite publication is not a finished production capability.** Admission is activation-gated because the reused-dependency/reclamation survivor protocol remains unresolved; the publication fence exists, but the activation barrier is the enforceable boundary ([composite_append.rs:269-310](~\Code\GitHub\PostRust\crates\engine-persist\src\composite_append.rs#L269-L310)). Several dark/model modules are publicly exported, so API visibility must not be read as production readiness.

3. **The state space is substantial.** Trusted cursors, skip tables, journal generations, cold residency ledgers, reclamation generations, witnesses, and recovery classification interact heavily. Bounded decodes, centralized walk refusals, and differential oracles mitigate this, but maintenance requires protocol-level expertise.

4. **Evidence preservation has an operational cost.** Quarantine never deletes, and every session-open unreferenced sweep can move more material there. That is sound forensic behavior, but long-lived stores need an external evidence-retention policy.

5. **Documentation drift is present.** The crate header still says the T1 journal and five-state pipeline “do not live here,” despite both being implemented and exported ([lib.rs:27-31](~\Code\GitHub\PostRust\crates\engine-persist\src\lib.rs#L27-L31)). The pipeline overview also refers to `consequence-batch/1`, while the enforced domain is `/2` ([pipeline.rs:17-30](~\Code\GitHub\PostRust\crates\engine-persist\src\pipeline.rs#L17-L30), [pipeline.rs:190-204](~\Code\GitHub\PostRust\crates\engine-persist\src\pipeline.rs#L190-L204)). These are documentation defects in a repository whose standards treat comments as current truth.

6. **Migration retains explicit residual assumptions.** Old binaries cannot be forced to honor the tombstone, and Windows has a documented unlock-to-archive-rename window ([medium.rs:187-196](~\Code\GitHub\PostRust\crates\engine-persist\src\medium.rs#L187-L196), [migrate.rs:906-919](~\Code\GitHub\PostRust\crates\engine-persist\src\migrate.rs#L906-L919)).

Overall, the implementation’s strongest property is its refusal to convert ambiguity into success: uncertain writes, damaged history, stale evidence, and unsupported durability requirements remain typed, visible states. Its principal costs are protocol complexity, Windows’ weaker local tier, and a broad public surface that includes deliberately dark or test-only machinery.

---

## 2.3 Subagent 03 - Explore engine-renderer

> subagent session `ses_dcabd5b23ffeHJ8rR9TF38Po72` (agent: explore, model: {"id":"Ergo","providerID":"odu","variant":"max"}) | ran 2026-12-02 00:38 to 2026-12-02 03:42 | 27 messages, 93 parts, 20688 output tokens | interim narrative sections in this session: 1 | full transcript: `raw/03-ses_dcabd5b23ffeHJ8rR9TF38Po72.jsonl` | per-session digest: `reports/03-explore-engine-renderer.md`

**Task given to this subagent:**

> You are a subagent spawned by another session.
> Thoroughly analyze crates/engine-renderer in ~\Code\GitHub\PostRust. Read actual source and shaders. Report: (1) architecture/layering (scene description, frame plan, submission, vulkan context/frame/passes, pipelines, resources), (2) rendering features (lit meshes, shadows, sky, post, bloom, reflections, particles, skinned meshes, instancing, overlays), (3) shader build/composition pipeline, (4) resource residency/growth/retirement design, (5) determinism-relevant choices and readback/capture, (6) public API and feature gates, (7) risks/complexity/debt. Concrete file:line refs. Do not modify anything. Dense technical briefing ~1500-2500 words.
>
> ## Narrative (every text part, in order; reasoning traces live in the raw file)

**Final report, verbatim:**

# `engine-renderer` technical briefing

## Executive assessment

`engine-renderer` is a specialized, direct-Vulkan renderer, not a backend-neutral rendering framework. Its principal strengths are a narrow safe/unsafe boundary, typed frame submission, data-driven pass selection, explicit resource-lifetime management, and defensive population/readback identity protocols. Its principal costs are Vulkan-specific complexity, bounded-capacity refusal paths, restricted scene replacement, and a single-queue execution model that favors control and diagnosability over asynchronous GPU overlap.

This briefing is based on source inspection. It does **not** claim that tests, GPU workloads, benchmarks, or validation-layer runs were executed during this investigation.

## 1. Architecture and frame execution

The crate commits to one `ash` backend with SDL3 surface integration. The crate-level documentation covers instance/device/swapchain ownership, graphics/presentation queues, build-time shader compilation, timestamps, diagnostics, and debug overlay support ([lib.rs:5-14](~/Code/GitHub/PostRust/crates/engine-renderer/src/lib.rs#L5-L14)). There is no second backend or general renderer abstraction.

Dependencies are deliberately narrow: `ash`, pinned SDL3, `engine-core`, `engine-animation`, `font8x8`, and `bytemuck`; build-time Naga is pinned exactly ([Cargo.toml:9-22](~/Code/GitHub/PostRust/crates/engine-renderer/Cargo.toml#L9-L22), [Cargo.toml:49-57](~/Code/GitHub/PostRust/crates/engine-renderer/Cargo.toml#L49-L57)). No crate-specific Cargo feature matrix was found.

### Safe/unsafe boundary

The safe public layer owns Vulkan state, while unsafe operations are confined to the private `vulkan` module. `Renderer` is the central owner of context, swapchain, pipeline, and frame state ([renderer.rs:1-3](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1-L3), [renderer.rs:461](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L461)). Construction and teardown are explicit, including a custom `Drop` implementation ([renderer.rs:739](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L739), [renderer.rs:2099-2366](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L2099-L2366)).

### Typed submission and pass planning

The central frame contract is `FrameSubmission<'a>`, carrying camera, output size, dynamic world/foreground/HUD/debug layers, and optional scene state ([submission.rs:67](~/Code/GitHub/PostRust/crates/engine-renderer/src/submission.rs#L67)). `SceneFrame<'a>` declares population, lighting/shadow, sky, post, and wet-scene requirements ([submission.rs:137-184](~/Code/GitHub/PostRust/crates/engine-renderer/src/submission.rs#L137-L184)). Thus a pass runs because its data is present, not because a caller selected one of many feature-combination methods.

`frame_plan.rs` derives pass usage, ground-redraw placement, and frame arena demand once ([frame_plan.rs:1-330](~/Code/GitHub/PostRust/crates/engine-renderer/src/frame_plan.rs#L1-L330)). This removes the earlier pattern of independently re-deriving wet/post/pass conditions in preparation and recording.

`Renderer::submit_frame` is the transaction boundary ([renderer.rs:1535-1669](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1535-L1669)). It validates the submission, builds retained overlay/debug content, adapts the public submission into internal frame state, invalidates stale population stamps, invokes Vulkan rendering, and classifies lifecycle outcomes. The governing invariant is that a refused submission renders nothing and does not disturb synchronization state, sticky settings, or capture requests ([submission.rs:13-23](~/Code/GitHub/PostRust/crates/engine-renderer/src/submission.rs#L13-L23)).

### Vulkan phase ladder

The frame path is explicitly ordered as preparation, slot-fence wait, retiring-generation adoption, acquire retry, upload, recording, fence commit, submit, capture publication, and present ([frame.rs:24-32](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/frame.rs#L24-L32)). Major functions include:

- `render_frame` ([frame.rs:796](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/frame.rs#L796))
- `acquire_to_submit` ([frame.rs:994](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/frame.rs#L994))
- `wait_slot_fence` ([frame.rs:1114](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/frame.rs#L1114))
- `commit_slot_fence` ([frame.rs:1403](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/frame.rs#L1403))
- `upload_frame_data` ([frame.rs:1892](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/frame.rs#L1892))
- `record_command_buffer` ([frame.rs:2373](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/frame.rs#L2373))
- `present_image` ([frame.rs:3182](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/frame.rs#L3182))

Two frames are in flight ([config.rs:369-371](~/Code/GitHub/PostRust/crates/engine-renderer/src/config.rs#L369-L371)). There is one graphics/present submission path, not an asynchronous-compute or dedicated-transfer design. Present-mode preference supports FIFO, mailbox, and immediate with FIFO fallback ([config.rs:7-25](~/Code/GitHub/PostRust/crates/engine-renderer/src/config.rs#L7-L25)); frame pacing remains application policy.

## 2. Rendering features and configuration

The implemented feature set includes:

- A single 1024² directional-shadow cascade, light-space orthographic projection, depth-only rendering, and a CPU/shader-shared shadow-factor contract ([shadows.rs:48-70](~/Code/GitHub/PostRust/crates/engine-renderer/src/shadows.rs#L48-L70)).
- HDR scene rendering, bright downsampling, quarter-resolution bloom ping-pong targets, separable blur, and final swapchain composition ([post_draw.rs:3-54](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/passes/post_draw.rs#L3-L54)).
- Linear and sRGB post variants, sky, planar wet reflection, particle rain, rigid and skinned instanced proxies, shadow-depth variants, and atlas overlay text. The build output list is a compact feature inventory ([build.rs:76-173](~/Code/GitHub/PostRust/crates/engine-renderer/build.rs#L76-L173)).
- Overlay/debug drawing in the main pass, optional shadow readback, GPU timestamps, and post-present color capture.

Feature selection is mostly runtime data: `SceneFrame` and `RenderConfig` determine active pass families. Compile-time gates instead concern debug validation, test verification, and platform-specific behavior.

`RenderConfig` exposes validation, demo-scene policy, depth-format preference, and arena budgets ([config.rs:327-364](~/Code/GitHub/PostRust/crates/engine-renderer/src/config.rs#L327-L364)). The demonstration scene is opt-in, so a game does not implicitly receive static demo geometry ([config.rs:342-346](~/Code/GitHub/PostRust/crates/engine-renderer/src/config.rs#L342-L346)).

Capture surface policy distinguishes default clipped presentation from unclipped complete-frame capture ([config.rs:572-593](~/Code/GitHub/PostRust/crates/engine-renderer/src/config.rs#L572-L593)). This distinction matters because clipped swapchain contents cannot otherwise be treated as a complete deterministic pixel array.

## 3. Shader composition and layout invariants

`build.rs` invokes Naga directly; external shader tools are not required ([build.rs:1-4](~/Code/GitHub/PostRust/crates/engine-renderer/build.rs#L1-L4)). GLSL and WGSL each have parse/validate/emit paths ([build.rs:41-70](~/Code/GitHub/PostRust/crates/engine-renderer/build.rs#L41-L70), [build.rs:182-221](~/Code/GitHub/PostRust/crates/engine-renderer/build.rs#L182-L221)).

WGSL variants use byte-level composition rather than a template language. Shared `shaders/core/*.wgsl` fragments replace `// @core:<name>` anchor lines in `shaders/variants/*` shells ([build.rs:6-21](~/Code/GitHub/PostRust/crates/engine-renderer/build.rs#L6-L21), [build.rs:241-293](~/Code/GitHub/PostRust/crates/engine-renderer/build.rs#L241-L293)). The important invariants are:

1. Lighting, shadow, skinning, and layout semantics have one shared source.
2. Output module names remain stable, so pipeline assembly does not need to understand composition.
3. Composed sources are dumped under `OUT_DIR/composed` for inspection and diffing.
4. Composition tracks source dependencies for rebuilds.

The build also records cross-variant layout information and emits `OUT_DIR/layout_pins.rs`, consumed by Rust-side assertions ([build.rs:24-32](~/Code/GitHub/PostRust/crates/engine-renderer/build.rs#L24-L32), [build.rs:177](~/Code/GitHub/PostRust/crates/engine-renderer/build.rs#L177)). This protects the Rust/WGSL contract for structures such as frame, material, light-matrix, and post parameters. The tradeoff is a custom anchor-based build mechanism whose correctness depends on exact source discipline and pinned tooling.

## 4. Resource residency, growth, and attachment

### Staging pool

The staging pool is a device-lifetime, persistently mapped upload allocator, not a collection of throwaway per-object buffers. It grows power-of-two from a 64 KiB floor to a 64 MiB ceiling, uses 16-byte region alignment, and defines a 16 MiB chunk budget ([staging.rs:80-109](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/staging.rs#L80-L109)). `StagingPool` owns the mapped backing, bump state, command resources, tickets, and quarantine ([staging.rs:524-614](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/staging.rs#L524-L614)).

Ordinary byte regions and complete mip chains share the batch abstraction ([staging.rs:975](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/staging.rs#L975), [staging.rs:1064](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/staging.rs#L1064)). Retirement is prefix-ordered: `retire_leading_signaled` prevents later regions from being recycled while earlier work remains unresolved ([staging.rs:145](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/staging.rs#L145)).

Failed or unwaited submissions transfer destination ownership into quarantine rather than risking premature destruction ([staging.rs:506-552](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/staging.rs#L506-L552), [staging.rs:1393-1411](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/staging.rs#L1393-L1411)).

### Growth model

`resource_growth.rs` is a device-free arithmetic model used by Vulkan decision paths:

- `FrameArenaDemands`, `FrameArenaCaps`, and `plan_frame_arenas` coordinate region, instance, and pose growth ([resource_growth.rs:65-159](~/Code/GitHub/PostRust/crates/engine-renderer/src/resource_growth.rs#L65-L159)).
- `RetirementGate` requires per-slot, fence-proven adoption before old storage is released ([resource_growth.rs:215-269](~/Code/GitHub/PostRust/crates/engine-renderer/src/resource_growth.rs#L215-L269)).
- `VersionedBackings<T>` bounds old-plus-new residency and refuses pressure-inducing installation ([resource_growth.rs:315-409](~/Code/GitHub/PostRust/crates/engine-renderer/src/resource_growth.rs#L315-L409)).
- `plan_upload_chunks` splits ordered upload items without splitting slices across chunks ([resource_growth.rs:465-509](~/Code/GitHub/PostRust/crates/engine-renderer/src/resource_growth.rs#L465-L509)).
- `ChunkTickets` publishes only after every chunk succeeds ([resource_growth.rs:512-538](~/Code/GitHub/PostRust/crates/engine-renderer/src/resource_growth.rs#L512-L538)).
- `plan_tiled_copies`, `attach_staging_total`, and `attach_needs_chunks` handle oversized textures and aggregate attach demand ([resource_growth.rs:555-610](~/Code/GitHub/PostRust/crates/engine-renderer/src/resource_growth.rs#L555-L610)).

Region and instance growth use versioned retirement with per-slot adoption. Pose growth shares bounded fence drains but retains descriptor-set re-ensure behavior, so its latency and failure profile differs. `GrowthWindow` centralizes classified growth drains ([pipelines.rs:58-122](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/pipelines.rs#L58-L122)).

### Attach transaction

`attach_scene` is the compatibility entry: it lifts a legacy `SceneDescription` into `SceneProgram` and invokes the generalized `attach_program` transaction ([renderer.rs:1070-1093](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1070-L1093)). The transaction covers program admission, staged resource installation, ledger generation, old-scene holdout, drain-before-publish, pipeline-group staging/rollback, quarantine, and terminal-loss handling.

Scene replacement is intentionally restricted: live scene-binding pass families require a fresh renderer for affected content rather than an unsafe dynamic-count rebind ([renderer.rs:1060-1077](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1060-L1077)).

## 5. Determinism, population identity, and readback

### Population reuse invariant

Population reuse combines caller generations, source tokens, full content digests, cohort digests, and deterministic cadence ([submission.rs:287-354](~/Code/GitHub/PostRust/crates/engine-renderer/src/submission.rs#L287-L354)).

The optimized protocol is:

- Cheap token/generation/footprint checks on every would-reuse frame.
- A fixed packing-order prefix-cohort digest every reuse frame.
- A full-population digest at repack and every 64th reuse frame.
- Fail-safe re-admission whenever observed content diverges.

The cohort bounds are documented around the instance and pose digest logic ([submission.rs:388-428](~/Code/GitHub/PostRust/crates/engine-renderer/src/submission.rs#L388-L428)). An out-of-cohort missed bump may therefore survive briefly, but not indefinitely. Debug/test verification can perform full-repack comparison rather than trusting only the cheap path.

This is deterministic **content-identity accounting**, not a claim of bit-identical GPU rendering across all vendors and drivers.

### Frame capture

Capture uses a single-flight request/take handshake ([capture.rs:222-268](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/capture.rs#L222-L268)). Public operations are `request_frame_capture` and `take_frame_capture` ([renderer.rs:2039-2066](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L2039-L2066)).

Key invariants:

- Only four-byte RGBA8/BGRA8-family formats are supported.
- Extent and byte-length calculations are checked.
- Format, extent, and transfer-source usage must match.
- Readiness publishes only after queue-submit acceptance.
- Pre-submit failure preserves the request.
- Presentation failure does not invalidate an already-published capture.
- A refused/dropped capture is diagnostic state, not a frame-rendering failure ([renderer.rs:2069-2074](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L2069-L2074)).

### Shadow readback

Shadow-map capture has separate request/take APIs and a typed `ShadowMapReadback` result ([renderer.rs:35](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L35), [renderer.rs:1780-1823](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1780-L1823)). It pins recording-buffer identity, requires fence-proven host visibility, and drops the result when the producing state has been replaced rather than exposing stale or unrelated data.

## 6. Public API and observability

The public surface is organized around:

- **Construction:** `Renderer::new` ([renderer.rs:739](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L739)).
- **Scene attachment:** `attach_scene`, `attach_program`, and `attach_region_statics` ([renderer.rs:1077](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1077), [renderer.rs:1093](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1093), [renderer.rs:1463](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1463)).
- **Frame submission:** `submit_frame` ([renderer.rs:1535](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1535)).
- **Retained populations:** retain, update, and release operations ([renderer.rs:1686-1717](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1686-L1717)).
- **Capture:** surface preference, request, take, and refusal inspection ([renderer.rs:1760-1768](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L1760-L1768), [renderer.rs:2039-2074](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L2039-L2074)).

Statistics and diagnostics cover GPU timing, allocations, staging-pool state, lifecycle leak census, truncation counters, validation, population-write skips, and arena growth. Residual rollback risk is exposed through `last_release_idle_failure` ([renderer.rs:2077-2086](~/Code/GitHub/PostRust/crates/engine-renderer/src/renderer.rs#L2077-L2086)), making an unprovable rollback visible rather than silently claiming complete cleanup.

## 7. Verification evidence and remaining risks

### Evidence present in the tree

The repository contains integration witnesses for resource growth, scene replacement, sparse/indexed population behavior, population identity, indexed culling, color contracts, and capture publication. Examples include:

- [resource_growth_witness.rs](~/Code/GitHub/PostRust/crates/engine-renderer/tests/resource_growth_witness.rs)
- [scene_replacement.rs](~/Code/GitHub/PostRust/crates/engine-renderer/tests/scene_replacement.rs)
- [population_sparse.rs](~/Code/GitHub/PostRust/crates/engine-renderer/tests/population_sparse.rs)
- [population_identity.rs](~/Code/GitHub/PostRust/crates/engine-renderer/tests/population_identity.rs)
- [capture_publication_witness.rs](~/Code/GitHub/PostRust/crates/engine-renderer/tests/capture_publication_witness.rs)

There are also direct unit-level contracts. `resource_growth.rs` tests pressure-adoption precision, fail-closed adoption, old-plus-new pressure, and the chunked-equals-monolithic oracle ([resource_growth.rs:798-918](~/Code/GitHub/PostRust/crates/engine-renderer/src/resource_growth.rs#L798-L918)). `staging.rs` tests prefix retirement and capacity behavior ([staging.rs:1898-1974](~/Code/GitHub/PostRust/crates/engine-renderer/src/vulkan/staging.rs#L1898-L1974)).

However, `resource_growth_witness.rs` explicitly mixes runtime witnesses with source-contract assertions ([resource_growth_witness.rs:6-18](~/Code/GitHub/PostRust/crates/engine-renderer/tests/resource_growth_witness.rs#L6-L18)). Source-contract tests establish wiring intent; they are not equivalent to exhaustive runtime GPU proof. No test-pass, performance, or validation-layer result is claimed here.

### Remaining risks

1. **Bounded waits can surface visible failures.** Two-slot fencing and bounded growth drains avoid indefinite waits, but slow drivers or adversarial workloads can produce timeout/lifecycle errors.
2. **Capacity is finite by contract.** The 64 MiB staging ceiling and old-plus-new pressure bound can reject work. Chunking reduces aggregate batch pressure; it does not guarantee that an arbitrarily large individual resource fits.
3. **Scene replacement remains restrictive.** Applications with live scene-binding families must reconstruct a renderer for major content changes.
4. **Single-queue simplicity limits overlap.** The design avoids async scheduling complexity but does not exploit independent compute/transfer queues.
5. **Readback has backpressure and format limits.** Single-flight capture, RGBA8/BGRA8-only support, and clipped-by-default presentation semantics must be part of the caller’s contract.
6. **Verification remains environment-dependent.** Real confidence still requires runtime stress, driver-matrix runs, allocation/residency measurements, deterministic replay comparisons, fault-injection execution, and validation/synchronization-validation evidence.

Overall, the architecture is coherent: safe orchestration above quarantined Vulkan unsafe code, pure planning models at high-risk decision points, generational resource ownership, and fail-safe identity/readback protocols. Its complexity is concentrated where lifetime and determinism hazards are genuine; the remaining burden is demonstrating those source contracts under sustained runtime pressure.

---

## 2.4 Subagent 04 - Explore shell animation

> subagent session `ses_dcabd5b23ffdRZVyabXA7LmdI0` (agent: explore, model: {"id":"Ergo","providerID":"odu","variant":"max"}) | ran 2026-12-02 00:38 to 2026-12-02 03:25 | 32 messages, 73 parts, 15618 output tokens | interim narrative sections in this session: 2 | full transcript: `raw/04-ses_dcabd5b23ffdRZVyabXA7LmdI0.jsonl` | per-session digest: `reports/04-explore-shell-animation.md`

**Task given to this subagent:**

> You are a subagent spawned by another session.
> Thoroughly analyze crates/engine-shell and crates/engine-animation in ~\Code\GitHub\PostRust. Read actual source. For shell: app lifecycle, input intents/rebinding, audio device/mixing, platform abstraction, SDL3 usage, headless mode. For animation: skeleton/clip/pose model, sampling, skinning, byte packing, determinism. Report public APIs, tests, and notable risks/debt. Concrete file:line refs. Do not modify anything. Dense technical briefing ~1200-1800 words.
>
> ## Narrative (every text part, in order; reasoning traces live in the raw file)

**Final report, verbatim:**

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

---

## 2.5 Subagent 05 - Explore engine-slice

> subagent session `ses_dcabd5b22ffeYLRTMKlIqIO3Zc` (agent: explore, model: {"id":"Ergo","providerID":"odu","variant":"max"}) | ran 2026-12-02 00:38 to 2026-12-02 03:41 | 45 messages, 140 parts, 20271 output tokens | interim narrative sections in this session: 1 | full transcript: `raw/05-ses_dcabd5b22ffeYLRTMKlIqIO3Zc.jsonl` | per-session digest: `reports/05-explore-engine-slice.md`

**Task given to this subagent:**

> You are a subagent spawned by another session.
> Thoroughly analyze crates/engine-slice in ~\Code\GitHub\PostRust, focusing on src/app (the editor/hub), src/main.rs CLI, src/sim.rs/session/store integration, and the overall integration architecture. Read actual source. Report: (1) CLI modes and feature gates, (2) the editor/hub architecture (project screen, outliner, inspector, viewport, edit, journal undo, glTF importer, sample generator), (3) how engine-core/persist/renderer/shell are composed, (4) how persistence and replay are wired, (5) test battery organization, (6) risks/complexity/debt. Concrete file:line refs. Do not modify anything. Dense technical briefing ~1800-2500 words.
>
> ## Narrative (every text part, in order; reasoning traces live in the raw file)

**Final report, verbatim:**

# `engine-slice`: comprehensive technical briefing

## Scope and evidence status

This briefing is based on read-only inspection of `~\Code\GitHub\PostRust\crates\engine-slice`. No files were changed, and no build or test suite was executed during this investigation. Verification evidence below therefore means **tests and assertions present in the tree**, not freshly observed passing runs.

## 1. Purpose and crate composition

`engine-slice` is the repository’s integration and composition crate. It contains the desktop editor, typed CLI, simulation and persistence demonstrations, benchmark entry points, soak infrastructure, and the wiring among `engine-core`, `engine-persist`, `engine-renderer`, and `engine-shell`.

The authoritative feature and dependency contract is:

`~\Code\GitHub\PostRust\crates\engine-slice\Cargo.toml`

Key properties:

- Default features are `sqlite` and `presentation`.
- `sqlite` forwards to `engine-persist/sqlite`.
- `presentation` optionally resolves `engine-renderer` and `engine-shell`.
- `crash-test-seams` is test-only and forwards to persistence.
- The supported headless composition is `--no-default-features --features sqlite`.

Module gates are implemented in:

`~\Code\GitHub\PostRust\crates\engine-slice\src\lib.rs:1-95`

The editor `app` module is `sqlite`-gated at `lib.rs:9`; renderer/shell-facing modules are `presentation`-gated, while several demonstration modules use finer internal gates. This is a compile-time architectural boundary: a headless consumer must not acquire SDL native builds, renderer shader builds, or presentation type dependencies.

## 2. CLI architecture and runtime surfaces

The CLI is a typed, single-pass parser rather than a collection of order-dependent flag checks.

Concrete anchors in `~\Code\GitHub\PostRust\crates\engine-slice\src\main.rs`:

- Mode-selector recognition: `main.rs:231-224`.
- Typed `Command` representation: `main.rs:369`.
- `parse_command`: `main.rs:485-479`.
- Scalar parsers for FPS, presentation mode, validation, integers, tick counts, budgets, and hertz: `main.rs:70-165`.
- Centralized help: `main.rs:1483-1577`.
- Dispatch: `main.rs:1579-2138`.
- Inline CLI tests begin at `main.rs:2140`.

Important parser invariants:

1. Help wins from any argument position.
2. Exactly one effective mode may be selected; ambiguous mode combinations are rejected.
3. Namespaced integrated-soak options are valid only under `--demo-persist`.
4. Malformed values are rejected instead of silently retaining defaults.
5. Parsing and relational validation finish before opening a store, creating a window, or starting a workload.

The command surface includes:

- Project commands: `--app`, `--app new`, `--app open`, and `--app move`.
- The legacy `--stdin` workbench.
- Interactive rendering, encounter, combat, player, corner, garage, and persistence demonstrations.
- Headless simulation, replay, self-test, and campaign paths.
- Benchmark and sustained-load modes.
- Integrated-soak execution and evidence options.

A zero-argument launch opens the project hub in presentation builds (`main.rs:534`). A headless build refuses that launch with a typed feature error and identifies modes that remain available (`main.rs:438`), rather than silently falling back to stdin.

The console subsystem is intentional. `main.rs:1580-1589` records the owner’s rationale: stdout is load-bearing for help, self-tests, CI, and rig verification. The console remaining behind the graphical hub is accepted cosmetic debt; switching to the GUI subsystem is deferred.

## 3. Editor architecture

### 3.1 Durable project lifecycle

The central type is `Project`, implemented around:

`~\Code\GitHub\PostRust\crates\engine-slice\src\app.rs:75-190`

An editor project uses `store.db` plus `journal.t1`.

- `Project::create` (`app.rs:75-112`) creates the store and journal, publishes an initial session snapshot, and saves the authored scene object.
- `Project::open` (`app.rs:115-149`) audits campaign identity and recovers through `SessionCrossing::recover_at`.
- Save (`app.rs:176-183`) checks journal authority before writing scene content through the canonical commit path.
- Close (`app.rs:186-190`) checkpoints SQLite.

Thus the editor uses the same persistence and recovery spine as other session surfaces rather than maintaining an unrelated save format or direct database-write path.

### 3.2 Hub and presentation separation

The editor integration point is:

`~\Code\GitHub\PostRust\crates\engine-slice\src\app\hub.rs`

Key regions:

- Action model: `hub.rs:99-135`.
- Screen model: `hub.rs:143-155`.
- `ProjectScreen` state: `hub.rs:211-245`.
- Edit, undo/redo, and numeric commits: `hub.rs:257-463`.
- Placed-scene composition: `hub.rs:497-578`.
- Action routing: `hub.rs:614-674`.
- Fail-early import: `hub.rs:882-935`.
- Keyboard arbitration: `hub.rs:1067-1170`.
- `run_hub`: `hub.rs:1534`.
- Event/render loop: `hub.rs:1556-1946`.

The loop attaches the reference room once, deduplicates render-program construction, freezes the edit machine during play, submits the play presentation pose, and paces the interactive surface.

Logical UI geometry is isolated in:

`~\Code\GitHub\PostRust\crates\engine-slice\src\app\hub\view.rs`

That module owns button rectangles, outliner and inspector hit areas, HUD reconstruction, and presentation formatting. Decision modules do not learn window coordinates.

### 3.3 Pure decision modules and invariants

The editor’s behavior is divided into small, pure-CPU modules:

- `~\Code\GitHub\PostRust\crates\engine-slice\src\app\edit.rs:1-240`  
  Owns one-object ground-plane dragging. Cancellation is anchor-derived and bit-exact; dirty state is derived by comparing saved and working translations. Undo, redo, and numeric writes are refused while a drag is active.

- `~\Code\GitHub\PostRust\crates\engine-slice\src\app\inspector.rs:1-180`  
  Owns numeric-entry state. An active entry owns the keyboard, and commit, cancel, focus-loss, and Escape behavior are explicit.

- `~\Code\GitHub\PostRust\crates\engine-slice\src\app\outliner.rs:1-97`  
  Owns the stable-ID selection slot shared by outliner and viewport. `Outliner::sync_from_viewport` mirrors picking into the list; `Outliner::select` handles row selection.

- `~\Code\GitHub\PostRust\crates\engine-slice\src\app\viewport.rs:1-180`  
  Defines the 144-vertex lit reference room, the 36-vertex per-frame crate layer, camera constants, and ray/ground/pick mathematics.

- `~\Code\GitHub\PostRust\crates\engine-slice\src\app\play.rs:1-230`  
  Defines isolated `PlaySession`: authored data is copied by value, collision geometry is derived, movement uses fixed ticks, and pause/step behavior is explicit. It also exposes scripted replay, fingerprints, and the E9 presentation pose.

Keyboard routing follows the “never fight” hierarchy: inspector entry, import modal, buttons, project undo/redo, then ordinary text fields. Consequently, typing `S` into a numeric field cannot trigger Save.

The authored scope is deliberately narrow: one `SceneObject` and translation edits. This is a deterministic MVP editor, not yet a general scene graph or multi-object transform system.

### 3.4 Journal-as-undo

Undo is implemented as forward transactions through the existing scene history:

`~\Code\GitHub\PostRust\crates\engine-slice\src\app\journal.rs:1-300`

`JournalUndo` converts reversible operations into scene revisions:

- Undo commits the before-value.
- Redo commits the after-value.
- Both use `Project::move_object`.
- There is no second journal and no rebuild-by-replay.
- Recovery walks scene-family records and reconstructs translation-only pairs.
- Recovered history is bounded at 128 entries.

The in-memory operation and redo machinery is in:

`~\Code\GitHub\PostRust\crates\engine-slice\src\app\ops.rs:1-250`

The redo stack also holds 128 entries, peeks before journaling, and evicts the oldest entry at capacity. In-session stacks are born empty at project open; restart-surviving history comes from the journal. Undo is therefore audited forward revision creation, not destructive rollback.

### 3.5 glTF import and asset storage

The importer is:

`~\Code\GitHub\PostRust\crates\engine-slice\src\app\gltf.rs`

Its contract is documented at `gltf.rs:1-130`; `ImportRefusal` is at `gltf.rs:211`, and `import` at `gltf.rs:242`.

It is a hand-rolled JSON/GLB/base64 implementation supporting one static mesh, primitive, and material with triangles. It refuses external URIs, images, skins, animations, morph targets, cameras, and extensions. Admission occurs before a successful return.

The hub wraps source bytes in the `postrust/admitted-mesh/1` envelope, preserving source-hash deduplication and reimport detection, with a 64 MiB ceiling (`hub.rs:40-96`).

Asset storage is implemented in:

`~\Code\GitHub\PostRust\crates\engine-slice\src\app\scene\assets.rs:87-256`

Key types include `AssetError` and `AssetRef`. Assets live under the project’s `assets` directory and are named by content hash. Registration deduplicates, failed reimports preserve the last working asset, and missing or corrupt files produce typed errors. Large source binaries stay out of the journal; scene records carry references.

The sample generator is test-tier only:

`~\Code\GitHub\PostRust\crates\engine-slice\src\app\sample.rs:15-23`

Its pinned identity is at `sample.rs:113`, with generation and identity enforcement at `sample.rs:206-221`.

## 4. Persistence, recovery, and replay wiring

### Provider selection and canonical storage

`~\Code\GitHub\PostRust\crates\engine-slice\src\store.rs:29-138` defines `StoreLocation::Directory` and `StoreLocation::Database`. Provider selection is explicit: there is no silent directory fallback when SQLite was not built, and `SqliteNotBuilt` is a typed refusal.

`SessionStore` delegates `CanonicalMedium` and lifecycle checkpoint operations at `store.rs:94-230`.

### `SessionCrossing`

The canonical session spine is:

`~\Code\GitHub\PostRust\crates\engine-slice\src\crossing.rs`

Key invariants and locations:

- `SessionCrossing` owns the commit pipeline, medium source, journal root, journal authority, flip generation, and covering track: `crossing.rs:584-642`.
- `open_bound_bootstrap` implements journal-first, write-once binding, crash-state re-entry, campaign identity agreement, and typed legacy refusal: `crossing.rs:960-1064`.
- Authority assertion and checkpointing: `crossing.rs:1538-1548`.
- `publish_snapshot` serializes and validates the session, then appends one verified, idempotent chain revision: `crossing.rs:2048-2105`.
- Recovery entry points: `crossing.rs:729-773`.
- Snapshot-plus-journal replay and coherence verification: `crossing.rs:3333-3409`.
- `recover_at_isolated` provides provenance-gated isolated-copy resolution without rebinding the live session: `crossing.rs:3346-3390`.

### Orchestration

`~\Code\GitHub\PostRust\crates\engine-slice\src\orchestration.rs:1-280` defines `OrchestratedSession`, which encapsulates the spine, director, worker-backed crossing, I/O worker, nonblocking publications, coverage/frontier tracking, completion ledger, maintenance lease, and close. Important operations occur at `orchestration.rs:638`, `670`, `717`, `897`, `1279`, and `1551`.

### Campaign lifecycle and distinct replay surfaces

`~\Code\GitHub\PostRust\crates\engine-slice\src\persist_demo.rs` integrates graphical and headless campaign lifecycles through `PersistDemo::open_or_recover` and a concentrated finalization path; key sites include `persist_demo.rs:1099`, `2187`, `2749`, and `3922`.

The headless runner drives fixed presence/scenario actions, supports deterministic worker parking, and uses reserved exit code 9 for a hard abort at a completed tick (`persist_demo.rs:183-273`, `3970-4085`). Normal termination finalizes close, evidence, and scenario reporting.

Three replay surfaces must remain conceptually distinct:

1. **Editor play replay:** scripted input against isolated in-memory `PlaySession`, compared through fingerprints.
2. **Campaign recovery replay:** durable snapshot plus journal reconstruction through `SessionCrossing`.
3. **Headless campaign/scenario replay:** fixed external actions, interruption handling, evidence, and post-run reporting.

They share determinism discipline but differ in ownership, inputs, and durability semantics.

## 5. Verification evidence in the tree

There are 81 top-level integration-test `.rs` files under:

`~\Code\GitHub\PostRust\crates\engine-slice\tests`

The principal lanes are:

- **CLI and feature contracts:** `cli_corpus.rs`, `cli_fps_rejection.rs`, `headless_surface.rs`, `presentation_feature.rs`, and `build_provenance.rs`.  
  `cli_corpus.rs:1-18` spawns the real binary and verifies parse refusals before GPU or store initialization. `headless_surface.rs:1-200` covers both feature configurations. `presentation_feature.rs:1-28` pins the optional renderer/shell boundary.

- **Lifecycle and providers:** `b5_lifecycle.rs`, `pp_b1_sqlite_lifecycle.rs`, migration/backup, compaction, checkpoint, reclaim, rotation, retention, session, chunk, reader, region-save, and NPC-save suites.  
  `pp_b1_sqlite_lifecycle.rs:1-100` exercises complete lifecycle, crash/restart, and repeated-recovery arcs over SQLite while retaining T1 as the separate journal medium.

- **Crossing and orchestration:** `crossing.rs`, `crossing_locality.rs`, `v2w_f4_*`, `b4_process.rs`, `occ3_cp1_begin_routing.rs`, and `pp_b4_*`.  
  `pp_b4_orchestrated.rs:1-164` covers authoritative ticking, publication discipline, stale work, cancellation, worker death, completion accounting, and both providers.

- **Determinism and replay:** `replay_fixture.rs`, `sim_determinism.rs`, `sim_time_debt.rs`, and the region, player, combat, encounter, NPC, and skeletal-asset suites.  
  `replay_fixture.rs:1-220` defines the canonical deterministic bug-report recipe: project revision, supported scripted inputs, and tick fingerprints.

- **Soak, performance, and evidence:** `s6_soak.rs`, `s6_burst.rs`, `s6_evidence.rs`, `sustained_load.rs`, frame timing/grouping, and `audit_f07_persistence.rs`. The latter measures the production I/O-worker/SQLite topology, including WAL, `synchronous=FULL`, bounded queueing, latency decomposition, and recovery.

- **Rendering, census, and composition:** `render_*`, `region_render.rs`, `window_presentation.rs`, `census_*`, and `composite_*`.

- **Editor inline tests:** `hub.rs:1999` onward covers reopen behavior, save/reopen byte identity, undo/redo, numeric correction, keyboard arbitration, dirty state, play/edit transitions, and presentation. `gltf.rs:2260` onward covers importer behavior.

`~\Code\GitHub\PostRust\crates\engine-slice\tests\common\mod.rs:1-169` is a specialized host-allocation counter for renderer gates, not a universal harness. It wraps `System` with thread-local allocation scopes. Individual batteries own their process, temporary-directory, and evidence helpers.

Feature gating is material: `s6_soak.rs:7` compiles only with `presentation`, becoming an empty test binary headlessly. Both default and headless configurations are therefore necessary. On Windows, tests must close projects before removing temporary directories because SQLite and journal files retain locks.

## 6. Risks and structural debt

1. **Large integration modules.** Inspected sizes include `crossing.rs` at 7,336 lines, `hub.rs` at 4,880, `persist_demo.rs` at 4,085, `gltf.rs` at 3,790, and `main.rs` at 2,690. Inline tests explain part of this, but review ownership and change isolation remain difficult.

2. **Editor scope cliff.** One object and translation-only edits keep the MVP deterministic, but multi-object operations, additional transform fields, richer asset lifetimes, and broader undo semantics will stress current assumptions.

3. **Undo cost and recognizability.** Journal-as-undo avoids another durability surface, but every undo/redo creates a new revision, and recovery depends on recognizable scene-family records. The 128-entry bound limits in-session behavior, not journal growth.

4. **Two project vocabularies.** Editor projects use `store.db`; persist-demo campaigns use `campaign.db`. Both use `journal.t1`, but they are not automatically one interchangeable project format.

5. **Verification matrix cost.** Presentation/headless feature splits, GPU/lavapipe dependencies, SQLite locking, test-only crash seams, and reserved abort code 9 require disciplined CI and evidence handling.

6. **Known rough edges.** The console window, broad legacy demo/benchmark CLI, pinned sample identity, and monolithic integration files are recorded costs rather than accidental omissions.

**Overall:** `engine-slice` has a strong typed front door, a genuine headless feature boundary, and explicit persistence/recovery contracts. Its editor is narrow but coherent and deterministic. The principal risk is the concentration of substantial lifecycle, rendering, CLI, and test logic in a few large integration modules, together with the cost of preserving evidence across the full provider, replay, feature, and presentation matrix.

# Part 3 - The five work programs (subagents 06-10, afternoon run 13:56-20:14)

The second wave targeted cleanup, optimization, verification, and measurement programs. Same fidelity rules as Part 2.

---

## 3.1 Subagent 06 - Inventory cleanup debt

> subagent session `ses_dc7e2160cffekyV1D49GOQxuZD` (agent: explore, model: {"id":"Ergo","providerID":"odu","variant":"default"}) | ran 2026-12-02 13:56 to 2026-12-02 17:31 | 78 messages, 425 parts, 42409 output tokens | interim narrative sections in this session: 0 | full transcript: `raw/06-ses_dc7e2160cffekyV1D49GOQxuZD.jsonl` | per-session digest: `reports/06-inventory-cleanup-debt.md`

**Task given to this subagent:**

> You are a subagent spawned by another session.
> Read-only task in ~\Code\GitHub\PostRust at current HEAD. Do not modify files. Produce a precise, prioritized cleanup inventory for dec12audit.md: (1) stale/contradictory module headers and docs, (2) dead or superseded source/compatibility surfaces that are candidates for deletion only after verification, (3) oversized integration modules with safe split boundaries, (4) CI/workflow/documentation maintainability issues, (5) generated or historical artifacts that should be retained rather than deleted. Focus on current source truth, cite exact paths/lines, distinguish confirmed findings from candidates, and propose verification gates for each cleanup class. Do not repeat broad architecture summary; return actionable cleanup findings only. Thoroughness: very thorough.
>
> ## Narrative (every text part, in order; reasoning traces live in the raw file)

**Final report, verbatim:**

# `dec12audit.md` — prioritized read-only cleanup inventory

**Audited HEAD:** `5c9d9d9b79888f781086312e381df0a2813d94ce`  
**Workspace:** `~\Code\GitHub\PostRust`

No files were changed. The only untracked files are the pre-existing `GLMDec12Audit.md` and `GLMForwardPlanDec12.md`.

**Status meanings:**

- **Confirmed:** direct source/reference evidence establishes dead code, a stale statement, or a false contract description.
- **Candidate:** cleanup is plausible, but feature configuration, ownership intent, or change-reason boundaries must be checked first.
- **Retain:** the material is a compatibility, determinism, lifetime, diagnostic, or provenance contract—not cleanup debt.

Priority **P1** means safe, high-signal cleanup; **P2** means valuable after the P1 items; **P3** means defer unless separately authorized.

---

## 1. Confirmed findings

| ID / priority | Finding and exact evidence | Safe cleanup | Gate |
|---|---|---|---|
| **C01 — P1** | **Dead private function:** `authenticate_audit_tx_unused`, including its `#[allow(dead_code)]`, has no references at `~\Code\GitHub\PostRust\crates\engine-persist\src\sqlite\reclaim_exec.rs:659-765`. The live function is the much smaller `authenticate_audit_tx` at `~\Code\GitHub\PostRust\crates\engine-persist\src\sqlite\reclaim_exec.rs:645-657`. | Delete only lines 659-765. Do not alter the active authentication path. This is the strongest deletion candidate and removes a stale duplicate of security-sensitive logic. | **G1** |
| **C02 — P1** | **Constructed but never-read field:** `ArchiveSeal.path` at `~\Code\GitHub\PostRust\crates\engine-persist\src\migrate.rs:706-710` is populated at `~\Code\GitHub\PostRust\crates\engine-persist\src\migrate.rs:746-753`, but only the archive’s sealed `head` participates in `completed_migration_report` beginning at `~\Code\GitHub\PostRust\crates\engine-persist\src\migrate.rs:767-778`. | Remove the `path` field and its initializer. Retain the local `entry.path()`/`MIGRATED` reads that perform seal validation; do not simplify the archive checks to name matching. | **G1**, including migration tests |
| **C03 — P1** | **False test-isolation header:** `~\Code\GitHub\PostRust\crates\engine-slice\tests\composite_final.rs:10-13` claims the file runs without `composite-test-fixture` and contains no activation calls. It calls `test_enable_composite_publication()` at lines 262, 297, 325, 387, 426, 467, 496, 529, 567, 726, 792, and 829. The feature is enabled for engine-slice test builds by `~\Code\GitHub\PostRust\crates\engine-slice\Cargo.toml:83-87`. | Rewrite the header to describe the closure/suffix matrix’s deliberate test activation. Point to the genuine default-off proof in `~\Code\GitHub\PostRust\crates\engine-slice\tests\composite_default_off.rs:1-5` and `:16-29`. Do not move or weaken the tests as part of this documentation cleanup. | **G2** |
| **C04 — P1** | **False animation-compatibility statement:** `~\Code\GitHub\PostRust\crates\engine-renderer\src\populated_meshes.rs:202-210` says the animation compatibility shim re-exports `skinned_humanoid_mesh` and keeps `engine_renderer::animation::skinned_humanoid_mesh` stable. The current module contract says the public shim was deleted at `~\Code\GitHub\PostRust\crates\engine-renderer\src\animation.rs:1-11`, and the actual exports are at `~\Code\GitHub\PostRust\crates\engine-renderer\src\lib.rs:72-92`. | State that the mesh derivation lives in `populated_meshes`, the stable public path is the crate-root re-export, and the `animation` module now contains the GPU packing layer plus internal aliases. | **G2** |
| **C05 — P1** | **Stale Vulkan-atlas boundary:** `~\Code\GitHub\PostRust\crates\engine-renderer\src\glyph_atlas.rs:14-23` calls Vulkan upload “stubbed for the implementer.” Real R8 upload, sampler creation, and descriptor setup exist at `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\context.rs:1197-1211`. | Replace the scaffold language with the current pure-atlas/Vulkan-ownership boundary. Preserve the historical `ba46501` provenance note at `~\Code\GitHub\PostRust\crates\engine-renderer\src\glyph_atlas.rs:1-5`. | **G2**, graphics lane |
| **C06 — P1** | **Stale encounter integration header:** `~\Code\GitHub\PostRust\crates\engine-slice\src\encounter_demo.rs:5-19` presents Arsenal/`try_fire`, multi-adversary waves, and rotated cover as future work; lines 33-41 also retain pending-integration wording. Those mechanisms are implemented at `~\Code\GitHub\PostRust\crates\engine-slice\src\encounter_demo.rs:196-247`, `:714-753`, and `:1823-1934`. | Rewrite the header as current implemented state, retaining the timestamp contract and engine/game boundary. Preserve scenario and fingerprint pins. | **G2** |
| **C07 — P1** | **Obsolete asset-suppression rationale:** `~\Code\GitHub\PostRust\crates\engine-slice\src\app\scene\assets.rs:153-158` says the import flow is still a future production consumer and blankets the whole `Project` impl in `#[allow(dead_code)]`. Production consumers now exist at `~\Code\GitHub\PostRust\crates\engine-slice\src\app\hub.rs:499-505` and `:908-923`, with another read at `~\Code\GitHub\PostRust\crates\engine-slice\src\app\hub\view.rs:777`. | The stale rationale is confirmed; the exact replacement suppression is **candidate K02**, because default, headless, and local-only builds must be checked before deleting or narrowing the attribute. | **G3** |
| **C08 — P1** | **Historical registry presented as current state:** `~\Code\GitHub\PostRust\docs\engineering-excellence\AGENTS.md:3-6` names the deleted `refactor/engineering-excellence` checkout as current, and rows at `:16`, `:98`, `:115`, and `:120` still say `RUNNING`. The authoritative control plane says the campaign is closed and the branch deleted at `~\Code\GitHub\PostRust\docs\engineering-excellence\README.md:7-17`. | Add a prominent “frozen historical registry, not current status” banner and point to the control plane. Archive placement is acceptable after link repair; do not delete the historical rows or their evidence. | **G4** |
| **C09 — P2** | **CI mixes executable controls with long historical narratives:** examples include `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:1030-1044`, `:2180-2202`, `:2416-2496`, and `:2726-2786`. Similar count provenance is embedded in `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh:24-67`. | Keep the workflow’s commands, expected-value variables, assertions, and decomposition controls intact. Historical measurement narratives may be moved verbatim into a dated archive with links from the affected steps. | **G4** |
| **C10 — P2** | **Current product branding remains in live surfaces:** Vulkan application/engine identity at `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\context.rs:462-464`; combat evidence, window title, and HUD at `~\Code\GitHub\PostRust\crates\engine-slice\src\combat_demo.rs:1494`, `:1724`, and `:2003`; crate-level documentation at `~\Code\GitHub\PostRust\crates\engine-core\src\lib.rs:1`. The existing CLI contract explicitly rejects `Sektor7` in a user-facing banner at `~\Code\GitHub\PostRust\crates\engine-slice\tests\cli_corpus.rs:404-424`. | Treat these as branding-cleanup candidates, not wire-format cleanup. See **K03**. | **G5** |

---

## 2. Cleanup candidates requiring a scoped decision

### K01 — P2: make the test-only keyed-set wrapper compile-time test-only

`discover_keyed_set` is documented as a test convenience at `~\Code\GitHub\PostRust\crates\engine-persist\src\reclaim\discovery.rs:1294-1305` and currently uses `#[cfg_attr(not(test), allow(dead_code))]`.

Production callers use `discover_keyed_set_via`, including `~\Code\GitHub\PostRust\crates\engine-persist\src\ancestry_accounting.rs:1893` and `~\Code\GitHub\PostRust\crates\engine-persist\src\reclaim\discovery.rs:1497`. The convenience wrapper’s observed callers are unit tests in `~\Code\GitHub\PostRust\crates\engine-persist\src\local\exclusion_tests.rs:4932`, `:4970`, and `:4982`.

**Candidate:** replace the non-test suppression with `#[cfg(test)]`, after confirming no benchmark or alternate test target needs it. Do not delete the wrapper merely because production does not use it.

**Gate:** **G3**.

### K02 — P2: narrow the asset-store dead-code suppression by feature configuration

For C07, remove the blanket attribute experimentally and use compiler output to determine whether any individual method needs feature-specific treatment. The four methods at `~\Code\GitHub\PostRust\crates\engine-slice\src\app\scene\assets.rs:158-275` now have real consumers; they are not dead-code deletion candidates.

**Gate:** **G3**, covering all three engine-slice feature shapes.

### K03 — P2: rename only presentation/documentation branding

The live labels in C10 can move to PostRust without changing behavior, subject to the existing CLI product contract. Test-window titles such as those in `render_orientation`, `render_overflow`, and `render_scene_separation` are optional cosmetic follow-ups, not production cleanup.

Do **not** rename any `sektor7/...` domain separator. Do not remove the negative regression assertion at `~\Code\GitHub\PostRust\crates\engine-slice\tests\cli_corpus.rs:422-424`; it protects the product-facing contract.

**Gate:** **G5**.

### K04 — P2: archive historical CI/registry prose, not executable gates

For C08/C09, use `docs/engineering-excellence/archive/` or an equivalent dated location. Preserve command text, measured SHAs, count provenance, and explicit supersession notes verbatim.

The following are **not externalizable cleanup targets**:

- fingerprint/save checks at `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:576-604`;
- crash-seam symbol isolation at `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:260-275`;
- feature-enabled persistence tests at `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:2410-2415`;
- centralized count expectations and assertions such as `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:2497`;
- the explicit heavy-test inventory at `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:4200`;
- selftest enforcement logic in `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh`.

**Gate:** **G4**.

### K05 — P3: document-only treatment for intentional non-read state

These are **not confirmed deletion findings**:

- `region_allocation_epoch`, explicitly reserved for future region-content stamps: `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\pipelines.rs:279-292`.
- `QuarantinedUpload.ticket`, documenting retained upload identity for a future per-ticket sweep: `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\staging.rs:506-515`.
- `PoisonReason::ReleaseFailed`, explicitly reserved by the lifecycle design: `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan.rs:516-525`.
- `VulkanContext.entry`, a loader-lifetime ownership field even though never read: `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\context.rs:57-64`.
- `AudioDevice.stream`, whose destruction is the meaningful operation: `~\Code\GitHub\PostRust\crates\engine-shell\src\audio.rs:1435-1452`.

At most, clarify the comments. Removal would require a separate design decision and behavior-specific proof.

### K06 — P3: clarify the remaining combat-demo integration prose

`~\Code\GitHub\PostRust\crates\engine-slice\src\combat_demo.rs:1980-1998` still describes multi-adversary/weapon HUD integration as future work, while this particular rendering path still reads adversary zero at `:1999-2006`. The newer wave implementation exists in `encounter_demo.rs`.

Rewrite this as an explicit scope statement—single-adversary presentation versus the separate wave-capable encounter—rather than implying the repository-wide interfaces never landed. Do not infer missing implementations from the prose alone.

**Gate:** **G2**.

### K07 — P3: oversized modules are a watchlist, not automatic cleanup

Current line counts include:

- `~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs:1-16539`
- `~\Code\GitHub\PostRust\crates\engine-slice\src\crossing.rs:1-7336`
- `~\Code\GitHub\PostRust\crates\engine-slice\src\app\hub.rs:1-4880`
- `~\Code\GitHub\PostRust\crates\engine-slice\src\persist_demo.rs:1-4085`
- `~\Code\GitHub\PostRust\crates\engine-slice\src\app\gltf.rs:1-3790`
- `~\Code\GitHub\PostRust\crates\engine-slice\src\encounter_demo.rs:1-2880`
- `~\Code\GitHub\PostRust\crates\engine-slice\src\main.rs:1-2690`

Size alone is not a finding. Any split needs a change-reason/ownership map, stable public re-exports, one writer per resulting module, and pure-move proof. In particular, do not begin with `spine.rs` merely because it is largest.

**Gate:** **G6**.

---

## 3. Explicit retain list

1. **All wire/hash/persistence domain strings.** Examples include:
   - `~\Code\GitHub\PostRust\crates\engine-core\src\wire.rs:34` and `:45`
   - `~\Code\GitHub\PostRust\crates\engine-persist\src\journal.rs:156-160`
   - `~\Code\GitHub\PostRust\crates\engine-persist\src\local.rs:97`
   - `~\Code\GitHub\PostRust\crates\engine-persist\src\migrate.rs:63`
   - `~\Code\GitHub\PostRust\crates\engine-slice\src\backup.rs:149`
   - `~\Code\GitHub\PostRust\crates\engine-slice\src\npc_memory_lane.rs:772`

   Changing these strings can change hashes, save bytes, journal identity, migration evidence, and fingerprints.

2. **Legacy compatibility contracts:**
   - session `/1` support at `~\Code\GitHub\PostRust\crates\engine-persist\src\composite_manifest.rs:71`;
   - backup v3/v4 dual-shape behavior at `~\Code\GitHub\PostRust\crates\engine-slice\src\backup.rs:148-160`, `:557-609`, and `:1079-1084`, with tests including `~\Code\GitHub\PostRust\crates\engine-slice\tests\pp_b1_backup.rs:1158-1246`.

3. **Composite test infrastructure and production disablement:**
   - feature definitions at `~\Code\GitHub\PostRust\crates\engine-persist\Cargo.toml:40-61`;
   - activation barrier at `~\Code\GitHub\PostRust\crates\engine-persist\src\composite_append.rs:268-303`;
   - default-off proof in `~\Code\GitHub\PostRust\crates\engine-slice\tests\composite_default_off.rs:1-29`.

   The production absence of `test_enable_composite_publication` is a correctness/security property, not dead code.

4. **`crash-test-seams`:** the feature declaration at `~\Code\GitHub\PostRust\crates\engine-persist\Cargo.toml:47-53` and forwarding at `~\Code\GitHub\PostRust\crates\engine-slice\Cargo.toml:41-50` are deliberate compile-time test isolation.

5. **Test-common blanket allowances:** for example `~\Code\GitHub\PostRust\crates\engine-slice\tests\common\mod.rs:33`. Different test binaries consume different subsets, so per-binary unused warnings are expected.

6. **Platform-gated allowances:** the `cfg_attr(not(unix), allow(dead_code))` families in persistence code are platform support, not stale suppression.

7. **Historical records:** the `ba46501` recovery notes, audit/register/design material, and explicit “earlier status was stale” supersession notes remain provenance. Add current-status banners rather than deleting history.

---

## 4. Verification gates by cleanup class

All commands run from `~\Code\GitHub\PostRust`. Formatting and clippy are separate gates. Any unexpected test-count movement is a stop condition: restore or investigate, never repin to accommodate cleanup.

### G1 — Private dead-code removal

For C01:

```text
cargo fmt --all -- --check
cargo clippy -p engine-persist --all-targets -- -D warnings
cargo test -p engine-persist
cargo test -p engine-slice --test pp_b3_rotation --test pp_b4_maintenance
```

For C02, additionally:

```text
cargo test -p engine-persist migrate
cargo test -p engine-slice --test pp_b1_migration
```

No public API, serialized representation, test count, fingerprint, or save-byte pin may move.

### G2 — Source-contract/header corrections

Run the tests that exercise the corrected statements:

```text
cargo test -p engine-renderer
cargo test -p engine-slice --test composite_final --test composite_default_off
cargo test -p engine-slice --test encounter_world
cargo test -p engine-slice --test render_glyph_atlas
```

The graphics test belongs on the existing Vulkan-capable CI/rig lane. Composite activation isolation and production-symbol checks must remain intact. Since these are comment-only edits, all test counts and pins must remain identical.

### G3 — Dead-code suppression/feature-boundary cleanup

For K01:

```text
cargo check -p engine-persist
cargo clippy -p engine-persist --all-targets -- -D warnings
cargo test -p engine-persist
```

For K02, check every supported engine-slice configuration:

```text
cargo check -p engine-slice
cargo check -p engine-slice --no-default-features --features sqlite
cargo check -p engine-slice --no-default-features
cargo clippy -p engine-slice --all-targets -- -D warnings
cargo clippy -p engine-slice --all-targets --no-default-features --features sqlite -- -D warnings
cargo clippy -p engine-slice --all-targets --no-default-features -- -D warnings
cargo test -p engine-slice --lib app::scene::assets
cargo test -p engine-slice --test sample_alpha
```

The desired result is the narrowest suppression that is warning-free in every configuration—not wholesale removal of used methods.

### G4 — Documentation/CI provenance cleanup

```text
bash scripts/ci-docs-gate.sh
bash scripts/ci-count-gate-selftest.sh
```

Then require the complete CI matrix, including all shard count assertions, decomposition controls, fingerprint/save checks, and activation-symbol isolation. Archive links must resolve. Executable YAML and shell logic should remain byte-identical when only historical prose is being externalized.

### G5 — User-facing branding cleanup

```text
cargo test -p engine-slice --test cli_corpus
cargo test -p engine-slice --test render_orientation --test render_overflow --test render_scene_separation
cargo test -p engine-core --test save_roundtrip --test determinism
cargo run -q -p engine-slice -- --fingerprint-selftest
cargo run -q -p engine-slice -- --fingerprint-selftest
cargo run -q -p engine-slice -- --save-selftest
cargo run -q -p engine-slice -- --save-selftest
```

Repeated outputs must match each other and the existing CI literals. Review all remaining `Sektor7` occurrences manually; wire-domain strings and the CLI negative regression are explicitly out of scope.

### G6 — Any future module split

Require:

1. `cargo fmt --all -- --check` and workspace clippy as separate commands.
2. Full workspace and shard tests with unchanged per-binary counts.
3. Pure-move evidence, preferably token-multiset or equivalent structural comparison plus a focused diff review.
4. Stable public re-exports and compile checks for all feature shapes.
5. Double-run fingerprint/save selftests with unchanged pinned values.
6. Byte-identical rendering/determinism batteries where the moved code participates in those paths.

No module split should be bundled with behavior changes, test rewrites, count repins, or branding edits.

---

## 3.2 Subagent 07 - Define optimization strategy

> subagent session `ses_dc7e2160cffducbRNMsu7HXOJU` (agent: optimizer, model: {"id":"Ergo","providerID":"odu","variant":"default"}) | ran 2026-12-02 13:56 to 2026-12-02 15:39 | 29 messages, 120 parts, 23100 output tokens | interim narrative sections in this session: 2 | full transcript: `raw/07-ses_dc7e2160cffducbRNMsu7HXOJU.jsonl` | per-session digest: `reports/07-define-optimization-strategy.md`

**Task given to this subagent:**

> You are a subagent spawned by another session.
> Read-only task in ~\Code\GitHub\PostRust at current HEAD. Do not modify files. The owner's goal is the most optimized game engine possible, eventually exceeding Godot/Unity/Creation/Unreal on chosen measurable workloads while preserving determinism and correctness. Inspect existing benchmark/performance/census infrastructure and source. Return a concrete performance program: named workload suite, metrics, baselines, budgets, profiling/measurement rules, near-term optimization order, hardware qualification, and anti-goals. Identify which existing executables/tests/modules can be reused (exact paths). Distinguish measured current facts from proposed targets. Do not make blanket competitive claims. Thoroughness: very thorough.
>
> ## Narrative (every text part, in order; reasoning traces live in the raw file)

**Final report, verbatim:**

# PostRust performance program

## 1. Scope and executive finding

**Inspected revision:** `5c9d9d9b79888f781086312e381df0a2813d94ce` on `main`, clean tree.  
**Mode:** read-only source and evidence inspection. No files were modified, and no build, test, or benchmark was run.

The main finding is:

> PostRust already has extensive benchmark and correctness infrastructure. The missing product is a consolidated, current-HEAD baseline and a disciplined performance-budget program—not another collection of unrelated microbenchmarks.

The existing infrastructure covers:

- Population, activity, LOD, behavior, locomotion, persistence, instrumentation, and sustained-overload workloads.
- CPU render-path microbenchmarks and paired real-GPU encounter workloads.
- Exact percentiles, bounded histograms, fixed-capacity rolling windows, allocation census, renderer residency counters, and process-memory sampling.
- Deterministic fingerprints, trace digests, canonical save bytes, pixel comparisons, and always-upload/reference oracles.
- Historical owner-rig evidence on the RTX 5070 Ti machine.

However:

1. **There is no authoritative current-HEAD numerical baseline at `5c9d9d9`.**
2. `target/release/engine-slice.exe` predates current HEAD and must not be used for current measurements.
3. Historical numbers are valid evidence only for their recorded trees and environments.
4. GPU tail qualification remains incomplete for several important routes.
5. Several large historical optimizations have already landed; repeating those optimizations without fresh profiles would be wasted work.

The recommended order is therefore:

1. Establish the current-HEAD baseline.
2. Close GPU tail and memory-measurement gaps.
3. Attack measured persistence and frame-time tails.
4. Investigate remaining structural scaling costs.
5. Perform allocation or micro-optimization only when current counters or profiles justify it.

---

## 2. Evidence classes

Every performance record should explicitly distinguish the following.

| Class | Meaning | Permitted use |
|---|---|---|
| **Current source fact** | Behavior and workload definitions inspected at `5c9d9d9` | Selecting workloads, metrics, and correctness gates |
| **Historical measurement** | A result recorded at an older tree with a command, environment, and exit status | Prioritizing hypotheses and selecting regression workloads |
| **Current measurement** | A new release-mode result at the exact tested SHA, with raw output and environment | Establishing baselines and accepting optimizations |
| **Proposed budget** | A recommended acceptance rule not yet ratified or measured at current HEAD | Planning; must not be presented as an existing guarantee |
| **Hypothesis** | A suspected cost not established by a current profile | Investigation only; never a performance claim |

### Authoritative evidence locations

- Current control plane: `docs/engineering-excellence/README.md`
- Measurement discipline: `docs/engineering-excellence/DIRECTIVE.md`
- Frozen historical measurements: `docs/engineering-excellence/EVIDENCE.md`
- Latest concrete rig session: `docs/engineering-excellence/RIG-SESSION-2026-12-01.md`
- Prior maximal-composition rig session: `docs/engineering-excellence/RIG-SESSION-2026-11-30.md`
- Historical landing and A/B record: `docs/engineering-excellence/AGENTS.md`
- Open acceptance work: `docs/engineering-excellence/audits/project-review*.md`

Raw campaign logs support these records, but committed records should remain the primary citations.

---

## 3. Non-negotiable invariants

Performance work is acceptable only when the behavioral contract remains intact.

### 3.1 Determinism and correctness

For deterministic simulation, persistence, and packing paths:

- World fingerprints must remain identical before and after optimization.
- Trace/execution digests must remain identical.
- Canonical save bytes must remain byte-identical unless an explicit migration is authorized.
- Save/restore and replay results must remain equivalent.
- Event ordering, budget accounting, lane accounting, and tie-breaking must not change.
- Double-run equality is necessary but not sufficient: the optimized path must also match the retained reference path.
- No test or assertion may be weakened to obtain a performance landing.

### 3.2 Renderer correctness

For renderer and upload optimizations:

- Compare packed instance, pose, indirect, and geometry bytes against the always-upload or full-repack oracle.
- Compare fixed-camera captures byte-for-byte where the route promises identical output.
- Require zero validation warnings/errors on qualification runs unless a specific pre-existing exception is documented.
- Require zero omitted vertices in the encounter benchmark.
- Preserve draw ordering, visual output, resource lifetime, and in-flight-slot safety.
- An intentional visual change requires a separately approved visual baseline; it must not be hidden inside a performance change.

### 3.3 Persistence correctness

For each provider:

- Preserve canonical state, confirmations, recovery results, and subsequent replay.
- Compare save/canonical bytes on the same provider and workload.
- Do not assume LocalFile and SQLite physical files should be byte-identical; compare their logical contracts and provider-specific bytes separately.
- Preserve failure, interruption, rotation, compaction, and retention semantics.
- Report synchronous durability boundaries honestly. An asynchronous publication enqueue must not be described as making T1 durability or protected maintenance asynchronous.

### 3.4 Fidelity and scope

- Do not reduce resolution, population, draw distance, update cadence, visual quality, durability, or correctness to manufacture a speedup.
- Do not present internal historical speedups as evidence that PostRust outperforms another engine.
- No such cross-engine comparison is established by the inspected evidence.

---

## 4. Reusable performance infrastructure

### 4.1 Executable and command routes

The reusable executable is the `engine-slice` binary. Its authoritative routing is in:

- `crates/engine-slice/src/main.rs`
  - Benchmark recognition: lines 256–267
  - Parsing: lines 574–612 and 1435–1450
  - Dispatch: lines 1717–1801

Available routes:

```text
--benchmark-perf-sweep <cell>
--benchmark-persistence
--benchmark-instrumentation
--benchmark-entity-scale
--benchmark-locomotion
--benchmark-behavior
--benchmark-ripple-visibility
--benchmark-sustained-load
--benchmark-render
--benchmark-encounter
--sustained-load-full-matrix
--sustained-load-capacity-envelope
```

These should be run from a **fresh release build at the exact revision being measured**, not from the existing stale binary.

### 4.2 Workload implementations

| Module | Responsibility |
|---|---|
| `crates/engine-slice/src/benchmark.rs` | Persistence, entity-scale, locomotion, instrumentation, compaction, retention, and orchestration measurements |
| `crates/engine-slice/src/perf_sweep.rs` | Population/activity cells, per-tick timing, deterministic counters, RSS start/end |
| `crates/engine-slice/src/sustained_load.rs` | Low-demand, near-saturation, overload, recovery, mixed-LOD, changing-presence, capacity-envelope workloads |
| `crates/engine-slice/src/behavior_measurement.rs` | Sustained behavior, witness cost, activation crossover, skip-cost, stall, and memory-per-NPC |
| `crates/engine-slice/src/render_benchmark.rs` | CPU-only render-scene construction, overlay formatting, legacy and active percentile paths |
| `crates/engine-slice/src/encounter_benchmark.rs` | Paired real-GPU arena-control versus playable-presentation workload |
| `crates/engine-slice/src/census/mod.rs` | Shared census harness and timing support |
| `crates/engine-slice/src/ripple_visibility.rs` | Ripple diagnostic and visual/field census; diagnostic rather than a general performance gate |

### 4.3 Statistics primitives

| Primitive | Exact behavior and appropriate use |
|---|---|
| `benchmark::report` in `crates/engine-slice/src/benchmark.rs:56-73` | Sorts durations and reports min, upper-middle median, nearest-rank p95/p99, max, and `n` |
| `engine_slice::math::percentile` in `crates/engine-slice/src/math.rs` | Exact nearest-rank percentile over a supplied slice |
| `ExactWindowStats` in `crates/engine-slice/src/math.rs` | Fixed-capacity ring, O(1) steady-state pushes, one cached sort per observed sample; differential-tested against the legacy nearest-rank definition |
| `engine_core::timing::TimingSamples` in `crates/engine-core/src/timing.rs` | Bounded whole-run histogram with six bits of relative precision; suitable for low-overhead telemetry, but its bucketed percentiles are not identical to exact sample percentiles |
| `engine_shell` frame statistics in `crates/engine-shell/src/app.rs` | Frame-interval summaries and run-level RSS start/end where supported |

Do not silently compare a bucket-upper-bound percentile from `TimingSamples` with an exact nearest-rank result and treat the difference as a performance change.

### 4.4 Renderer and allocation counters

`AllocationStats` in `crates/engine-renderer/src/renderer.rs:214-429` exposes, among other fields:

- Device-memory, texture-memory, and texture-byte totals.
- Target image/view/framebuffer/memory allocation and free counts.
- Upload submissions and blocking upload-wait nanoseconds.
- Staged buffer uploads and texture staging-tail bytes.
- Staging-pool bytes, growth events, and bound-region bytes.
- Arena replacements and frees.
- Presented frames and swapchain recreations.
- Validation warnings/errors.
- Truncated/omitted geometry.
- Arena growth and skipped population writes.

`GeometryStats` and encounter-local counters additionally provide uploaded bytes, draw counts, scene/overlay vertices, retained CPU vertex capacity, and peak effect populations.

These counters measure **allocator/device/resource behavior**, not process RSS.

### 4.5 Existing regression batteries

The following are reusable correctness gates, not wall-clock CI thresholds.

**Determinism, simulation, and allocation**

```text
crates/engine-core/tests/determinism.rs
crates/engine-core/tests/save_roundtrip.rs
crates/engine-core/tests/save_corruption.rs
crates/engine-core/tests/spine_allocations.rs
crates/engine-core/tests/spine_queued_transition_allocations.rs
crates/engine-core/tests/spatial_query_allocations.rs
crates/engine-slice/tests/sim_determinism.rs
crates/engine-slice/tests/sustained_load.rs
crates/engine-slice/tests/history_retention.rs
crates/engine-slice/tests/replay_fixture.rs
crates/engine-slice/tests/playable_world.rs
crates/engine-slice/tests/regions.rs
crates/engine-slice/tests/npc_lod.rs
crates/engine-slice/tests/npc_memory_lane.rs
```

**Persistence and recovery**

```text
crates/engine-slice/tests/crossing.rs
crates/engine-slice/tests/crossing_locality.rs
crates/engine-slice/tests/session.rs
crates/engine-slice/tests/region_save.rs
crates/engine-slice/tests/npc_save.rs
crates/engine-slice/tests/b5_lifecycle.rs
crates/engine-slice/tests/pp_b4_frontiers.rs
crates/engine-slice/tests/pp_b4_orchestrated.rs
crates/engine-slice/tests/pp_b2_compaction.rs
crates/engine-slice/tests/pp_b3_rotation.rs
crates/engine-slice/tests/pp_b3_reclaim.rs
crates/engine-slice/tests/pp_b3_checkpoint.rs
crates/engine-persist/tests/b3_matrix.rs
crates/engine-persist/tests/process.rs
crates/engine-persist/tests/p2_migration_residency.rs
```

**Renderer and residency**

```text
crates/engine-slice/tests/encounter_world.rs
crates/engine-slice/tests/encounter_static_range.rs
crates/engine-slice/tests/render_encounter.rs
crates/engine-slice/tests/render_scene_separation.rs
crates/engine-slice/tests/render_instanced.rs
crates/engine-slice/tests/render_shadows.rs
crates/engine-slice/tests/frame_timing.rs
crates/engine-slice/tests/census_attach.rs
crates/engine-slice/tests/census_composition.rs
crates/engine-slice/tests/census_repack.rs
crates/engine-slice/tests/census_ripple.rs
crates/engine-slice/tests/census_vram.rs
crates/engine-renderer/tests/population_sparse.rs
crates/engine-renderer/tests/population_identity.rs
crates/engine-renderer/tests/resource_growth_witness.rs
crates/engine-renderer/tests/indexed_culling_witness.rs
crates/engine-renderer/tests/scene_replacement.rs
crates/engine-renderer/tests/capture_publication_witness.rs
```

**Audio and shell**

```text
crates/engine-shell/tests/audio.rs
crates/engine-shell/tests/soak.rs
crates/engine-shell/tests/lifecycle.rs
crates/engine-shell/tests/input_dispatch.rs
crates/engine-shell/tests/window_state.rs
```

---

## 5. Named workload portfolio

The following names should be used consistently in baseline reports.

### W1 — `spine-population-activity`

**Route**

```text
--benchmark-perf-sweep <cell>
```

**Defined cells**

- `floor-{1,4,32,128,256,512}`: 600 ticks, all dormant.
- `one-{1,4,32,128,256,512}`: 1,800 ticks, one activation at tick 30.
- `full-{1,4,32,128,256,512}-patrol`
- `full-{1,4,32,128,256,512}-combat`
- `mix-{4,32,128,256,512}-k<N>-4th`
- `mix-{4,32,128,256,512}-k<N>-half`
- `mixfront-{32,128,256,512}-k<N>`

The fixed seed is `0xE_CEEE`; the fixed budget is 200 with reserve 60. One cell per process keeps RSS attribution clean.

**Metrics**

- Per-tick `run_tick` min/p50/p90/p99/max/mean.
- Separate post-warm-up series from tick 61.
- Executed, near, and far work per tick.
- Scheduled/executed/late/blocked/invalid/pending counters.
- Budget-exhausted and per-lane backlogged ticks.
- Maximum lateness.
- RSS start/end/delta where supported.
- World fingerprint.

**Correctness comparator**

Fingerprint, deterministic counters, and a fresh-process or fresh-world double run.

**Primary question**

How do dormant floor, active-set size, activation pattern, and regime affect cost and backlog?

---

### W2 — `entity-lod-scale`

**Route**

```text
--benchmark-entity-scale
```

**Current workload**

- 1,000, 5,000, and 20,000 entities.
- Full, mixed, and event-driven region LOD scenarios.
- 600 ticks per cell, budget 200/reserve 60.
- Fresh double-run fingerprint comparison.

**Metrics**

- Tick-time distribution and `n`.
- Fingerprint-feed time.
- Executed near/far counts.
- Late executions, pending work, and budget exhaustion.
- Fingerprint.

**Important evidence warning**

The historical E-8 5k/20k rows were explicitly withdrawn as evidence of continuously active workloads because of a read-through defect. New reports must prove the intended activity from executed/near/far counters. A large configured population is not, by itself, evidence of a large active workload.

**Correctness comparator**

Double-run fingerprint plus logical work counters.

---

### W3 — `sustained-demand-recovery`

**Routes**

```text
--benchmark-sustained-load
--sustained-load-full-matrix
--sustained-load-capacity-envelope
```

**Workload classes**

- Low demand: nominal demand at half budget.
- Near saturation: demand at budget.
- Overload: demand at twice budget.
- Recovery: overload arc followed by drain.
- Mixed LOD.
- Changing presence.

The full matrix varies population, scenario, class, and synchrony. Recovery horizons are measured/derived rather than assumed.

**Metrics**

- Execution/admission/accounting time per window.
- Authored versus delivered demand.
- Scheduled, executed, deferred, late, pending, blocked, and held work.
- Near and far backlog separately, including slope and maximum overdue age.
- Budget-exhausted ticks.
- Recovery drain tick or an explicit “no complete recovery observed” result.
- Trace digest and world fingerprint.
- RSS where supported.

**Correctness comparator**

Double-run trace digest and fingerprint, conservation identities, and lane-specific backlog classification.

**Interpretation rule**

Budget-limited delivery is not efficiency. Overload must be reported as overload, not converted into a favorable throughput claim.

---

### W4 — `behavior-witness-activation`

**Route**

```text
--benchmark-behavior
```

**Coverage**

- Sustained behavior matrix at populations 125 and 1,000, with aligned and staggered schedules.
- Witness census and full significant-event path at 24, 125, and 1,000.
- Activation replay versus synthesis crossover.
- Calendar-only skip-cost curves.
- Irregular-cadence/stall worst case.
- Per-tier memory-per-NPC accounting.

**Metrics**

- Milliseconds per 60-tick window for behavior cells.
- Microseconds per census/event for witness paths.
- Activation replay and synthesis distributions with their timed regions explicitly distinguished.
- Skip cost versus re-arm period.
- Stall per-frame p50/p99/max, outstanding ticks, queue pending, lateness, and budget-exhaustion attribution.
- Structural footprint by LOD tier.

**Correctness comparator**

Execution-stream digest, world fingerprint, conservation assertions, full per-frame double-run census for the stall case, and existing pinned logical outcomes.

**Caution**

The sustained behavior cells have only 30 window samples. Their p99 is useful as a diagnostic but is not a stable tail characterization.

---

### W5 — `locomotion-batch`

**Route**

```text
--benchmark-locomotion
```

**Workload**

- 24 walkers, blocked corner route.
- 1,000 all-present walkers with queries missing.
- 1,000 all-present walkers pinned against a blocker.
- 1,000 walkers with no collision query.
- 256 warm ticks and 2,048 measured ticks per configuration.

**Metrics**

- `TimingSamples` p50/p99/max.
- p99 per NPC.
- Terminal locomotion-state equality.

**Correctness comparator**

Terminal-state equality across fresh double runs for every configuration.

---

### W6 — `persistence-lifecycle`

**Route**

```text
--benchmark-persistence
```

**Base workload**

1,000 NPCs, eight regions, Lod scenario at 150 ticks, budget 200/reserve 60.

**Measured operations**

- Snapshot serialization without I/O.
- Snapshot publication including append/fsync.
- T1 journal transaction.
- Canonical confirmation.
- Session recovery.
- Cold-open chain validation.
- Storage growth across 150/600/1,200/2,400/4,800-tick histories.
- Compaction and retention sweeps.
- Orchestrated worker queue/service behavior.
- LocalFile and, where enabled, SQLite provider paths.

**Metrics**

- Full latency distributions with sample count.
- Journal/store/snapshot bytes.
- Bytes per execution and per publication.
- Compacted versus full size and compaction time.
- Reclaimed objects/bytes.
- Recovery/open behavior as history grows.
- Logical confirmation and recovery equality.

**Correctness comparator**

Canonical state, confirmations, recovery results, replay, provider-specific bytes, and the persistence batteries listed above.

---

### W7 — `instrumentation-overhead`

**Route**

```text
--benchmark-instrumentation
```

**Workload**

- Produce-path construction and bounded nonblocking enqueue over 10,000 samples.
- The same 600-tick deterministic headless workload with evidence collection disabled and enabled.

**Metrics**

- Produce-path latency distribution.
- Plain versus instrumented wall time.
- Enqueue/refusal behavior.
- Fingerprint equality.

**Correctness comparator**

Logical fingerprint equality and identical deterministic behavior.

This workload should be used before adding more always-on instrumentation.

---

### W8 — `render-cpu-derived-path`

**Route**

```text
--benchmark-render
```

**Coverage**

- Region scene build, including the preserved legacy implementation as an A/B reference.
- Caller-held-scratch production scene construction.
- Overlay text formatting.
- Legacy clone-and-sort overlay percentiles.
- Active `TimingSamples` overlay timing path.
- Overlay vertex rebuild.
- Legacy and `ExactWindowStats` activation-percentile paths.

**Metrics**

- Distribution per operation.
- Cost share relative to 16.667/6.944/4.167 ms reference periods.
- Output-equivalence checks where applicable.

**Correctness comparator**

Generated scene/overlay data equality and the exact-window differential oracle.

**Scope limit**

This is CPU-side evidence only. It is not real-GPU or physical-rig frame-time evidence.

---

### W9 — `gpu-encounter-paired`

**Route**

```text
--benchmark-encounter
```

**Qualification configuration**

- Real GPU, 1280×720.
- Immediate present, no pacing sleep, validation off for timing.
- Overlay, audio, and debug text disabled.
- 120 warm-up and 480 measured frames per half.
- Rest, Precision, Spread, and Stress workloads.
- First-person and third-person cameras.
- Arena control versus integrated playable presentation in the same binary.
- Counterbalanced order.

**Metrics**

- Frame CPU, tick CPU, preparation CPU, and GPU timestamp p50/p95/p99.
- GPU sample count.
- Scene/overlay vertices, draws, uploaded bytes.
- Peak scene/overlay vertices and omitted count.
- Retained vertex bytes, growth frames, volleys, rays, and effect counters.
- Encounter fingerprint and gameplay counters.

**Correctness comparator**

Matched tick, fingerprint, counters, fires/hits/cover, and zero omitted vertices.

**Qualification rule**

For an authoritative GPU run, require `gpu_samples == 480`. The implementation tolerates an empty GPU timestamp series; such a run is CPU-only evidence and must not be presented as GPU timing.

---

### W10 — `allocation-residency-census`

**Reusable tests**

```text
crates/engine-slice/tests/census_attach.rs
crates/engine-slice/tests/census_composition.rs
crates/engine-slice/tests/census_repack.rs
crates/engine-slice/tests/census_ripple.rs
crates/engine-slice/tests/census_vram.rs
crates/engine-renderer/tests/population_sparse.rs
crates/engine-renderer/tests/resource_growth_witness.rs
crates/engine-core/tests/spine_allocations.rs
crates/engine-core/tests/spine_queued_transition_allocations.rs
crates/engine-core/tests/spatial_query_allocations.rs
```

**Metrics**

- Allocation count and bytes on pinned hot paths.
- Hashed, packed, written, and uploaded bytes.
- Stable/dirty/full population behavior.
- Device/staging bytes and growth events.
- Target/arena/staging frees after warm-up.
- Reference-oracle byte equality.

**Correctness comparator**

Always-upload, full-repack, and reference byte streams; exact allocation pins where an existing zero-allocation contract applies.

---

### W11 — `maximal-composition-soak`

The owner-rig route recorded on 2026-11-30 was:

```text
--corner --free-look --populated --shadows --sky --post --wet --weather rain
--day-night 240 --audio --fps uncapped
```

**Metrics**

- Presented frames.
- Validation warnings/errors.
- Swapchain recreations.
- Audio callbacks, write rejections, dropped triggers, and worst callback latency.
- Renderer allocation/residency settling.
- CPU/GPU frame distributions and frame intervals where captured.
- Peak process memory.

This is a qualification/soak workload, not a per-commit timing gate.

---

## 6. Current-HEAD baseline procedure

The following is the recommended procedure; it was **not executed during this read-only inspection**.

### 6.1 Provenance and build

1. Confirm `git rev-parse HEAD` and a clean tree.
2. Build release artifacts from that exact tree.
3. Record the executable SHA-256, toolchain, feature set, and build command.
4. Reject a binary whose provenance cannot be tied to the tested tree.
5. Record command, exit status, raw output, and artifact paths.

A minimal Windows command shape is:

```powershell
git rev-parse HEAD
git status --porcelain
cargo build --release -p engine-slice
Get-FileHash .\target\release\engine-slice.exe -Algorithm SHA256
```

### 6.2 Environment header

Every result set should record:

- Tree SHA and binary hash.
- OS build, CPU, GPU, VRAM, RAM, driver, Vulkan version.
- Rust/Cargo versions and build profile/features.
- Power mode and relevant background load.
- Resolution, present mode, refresh rate, validation state, and window/headless route.
- Warm-up and measured sample counts.
- Whether the run is pod/CI, lavapipe, or owner-rig evidence.

The historical E-8 environment recorded a Ryzen 7 9800X3D, RTX 5070 Ti with 16,303 MiB, 31.2 GB RAM, Windows 11, and Rust 1.99.1. Those details must be refreshed rather than assumed for a new run.

### 6.3 Trial discipline

- Run benchmarks serially; do not run concurrent Cargo builds or GPU workloads.
- Preserve each harness’s internal warm-up.
- Use one process per population cell where RSS attribution matters.
- Proposed starting point: **10 independent measured CPU processes per workload and 5 independent GPU runs**, with every run retained.
- Report per-run statistics and across-run dispersion, not just a pooled average.
- Increase repetitions when run-to-run variation is material or when the result changes a budget decision.
- Do not discard slow runs without a recorded environmental cause.

### 6.4 Statistical reporting

For each primary metric report:

- Sample count and unit.
- Min, median/p50, p95, p99, and max.
- Per-run values and the median/range across independent runs.
- Warm-up exclusion rule.
- Exact-versus-bucketed percentile definition.
- Logical work completed alongside the timing.

Additional rules:

- At `n = 480`, p99 represents only a handful of tail observations; do not make p99.9 claims from it.
- At `n = 30`, p99 is effectively an extreme-order diagnostic.
- Max is useful for investigation but should not be the sole optimization target.
- Report throughput and latency together. Lower time with less delivered work is not automatically an improvement.
- A performance change must include an A/B comparison under equivalent conditions.

### 6.5 Artifact layout

A proposed, not yet implemented, layout is:

```text
perf-artifacts/<tree-sha>/<host-and-date>/<workload>/
  manifest.txt
  environment.txt
  command.txt
  exit-status.txt
  binary.sha256
  run-01.raw.txt
  run-02.raw.txt
  ...
  correctness.txt
  summary.txt
```

`summary.txt` must link every claim to its raw run and distinguish measured results from proposed budgets.

---

## 7. Budgets

### 7.1 Existing reference limits versus new budgets

The following already exist:

- 60/144/240 FPS reference periods: **16.667/6.944/4.167 ms**. These are comparison references, not guaranteed maxima.
- Perf-sweep budget 200/reserve 60, fixed unless separately changed through an owner-visible decision.
- Sustained-load class semantics and per-lane backlog accounting.
- Staging-pool 64 MiB cap and the ratified 16 MiB chunking rule above that cap, with rig-tail revisit conditions.
- Exact allocation and logical pins in the existing batteries.
- No wall-clock performance thresholds in ordinary CI.

The following are **proposed initial budgets**, not inherited guarantees.

### 7.2 Correctness gate

Every performance landing:

- Zero unexplained fingerprint, trace, canonical-save, packed-byte, or approved pixel differences.
- Zero new validation errors.
- Zero omitted vertices in W9.
- Exact conservation and deterministic accounting in simulation workloads.
- All relevant correctness batteries pass with no weakening.

### 7.3 Interactive frame budget

For the named W9 route:

- Initial 60 Hz target: `frame_cpu p99 <= 16.667 ms` and `gpu p99 <= 16.667 ms`.
- Require complete GPU timestamps for GPU qualification.
- Report presented-frame interval, present mode, refresh cadence, and missed-refresh behavior separately from CPU/GPU service time.
- Treat 144 Hz and 240 Hz as additional qualification tiers until the owner explicitly ratifies them as product requirements.
- Do not add CPU and GPU times as though they were necessarily serial; use presented cadence to understand pipelined behavior.

These thresholds should become hard gates only after the first current-HEAD baseline confirms that the workload and measurement route are stable.

### 7.4 Regression materiality

For subsystem microbenchmarks:

- An optimization must improve its primary metric by more than observed run-to-run noise.
- A 5% effect is a useful **screening threshold**, not proof by itself.
- No guardrail metric may regress materially.
- Report effect size, raw distributions, and correctness evidence together.
- Prefer paired or counterbalanced A/B runs where the harness supports them.

### 7.5 Simulation and backlog budget

- **Low demand:** zero backlog growth, zero budget exhaustion, and no unexplained lateness.
- **Near saturation:** bounded/oscillating backlog with no monotonic growth over the measured horizon.
- **Overload:** explicit overload classification; delivered work, deferred work, and lateness must all be reported.
- **Recovery:** measured drain within the derived horizon, or an explicit bounded-observation result with no recovery claim.
- **Stall:** no cross-cycle accumulation for the existing named stall workload; pending work must return to its expected steady state.
- **Scaling:** no unexplained superlinear growth across the population/activity ladder.

### 7.6 Allocation and residency budget

- Paths with an existing zero-allocation contract remain at exactly zero allocations/bytes.
- After warm-up, stable workloads must show no unexplained target, staging, arena, or retained-capacity growth.
- Every growth event must be attributable to workload demand, capacity policy, or a defect.
- Report peak and end-state residency, not only averages.
- Keep process RSS, GPU/device bytes, allocator counts, and logical footprint as separate metrics.
- Set per-tier memory budgets from the current baseline; do not invent a universal bytes-per-NPC limit before measuring the actual tiers.

### 7.7 Persistence budget

- Frontier capture remains O(1) in publication count, with zero journal-byte classification per capture in the named P4 workload.
- Frontier bytes may grow linearly with the published frontier content; capture latency must not acquire an unexplained publication-count slope.
- Separate authority-thread enqueue latency from worker/service/fsync latency.
- Any synchronous operation whose p99 approaches or exceeds the frame reference must be explicitly identified as a frame-boundary risk.
- Compaction/retention must preserve logical state while reducing or bounding retained bytes according to its policy.
- Long-history tests must vary campaign age and save frequency independently while live work remains fixed.

### 7.8 Audio and instrumentation budget

For the named maximal-composition route:

- Zero audio write rejections.
- Zero dropped triggers.
- No unexplained callback-latency regression.
- Report worst callback latency, but establish the current distribution before assigning an absolute threshold.

For instrumentation:

- Exact logical fingerprint equality.
- Produce-path and whole-workload overhead reported separately.
- No claim that instrumentation is “free” without the A/B result.

---

## 8. What the historical evidence actually establishes

These are **not current-HEAD baselines**.

### 8.1 Persistence at historical tree `263532f`

Recorded in `EVIDENCE.md`:

| Operation | Historical result |
|---|---|
| Snapshot serialization | Median 0.129 ms, p99 0.240 ms |
| Snapshot publication | Median 14.46 ms, p99 19.80 ms |
| SQLite publication | Median 12.53 ms, p99 19.69 ms |
| T1 journal transaction | Median 7.78 ms |
| Canonical confirmation | Median 5.97 ms; SQLite 1.78 ms |
| Recovery | Median 6.16 ms; SQLite 6.24 ms |
| Store growth | About 230,747 B per snapshot |
| Compaction at 150 ticks | 1.16 ms |
| Compacted snapshot | 124,968 B versus 220,438 B full |

The publication p99 exceeding the 16.667 ms 60 Hz reference is a reason to re-measure the current publication/enqueue/service split. It is not proof that current HEAD has the same latency.

### 8.2 Owner-rig results at `ae6c6bf`

Recorded in `RIG-SESSION-2026-12-01.md`:

- P4 frontier capture median 2.738–2.877 ms and p90 2.808–3.367 ms, flat across 8/32/128 publications.
- Frontier bytes 608/1,888/7,008, linear in frontier content.
- Zero journal bytes classified per capture.
- E8 preparation at 128 adversaries plus 240 boxes:
  - p50 0.0745 → 0.0257 ms.
  - p95 0.0831 → 0.0295 ms.
  - Submitted bytes unchanged.
- Resident-static A/B on device: zero differing bytes out of 1,920,000.
- Real authored encounter frame: 91,008 bytes across three draw calls.
- Real-driver instanced rendering: zero validation errors and byte-equal frames.

The remaining E8 GPU frame-time percentile comparison was explicitly still a follow-up.

### 8.3 Maximal composition at `318b7a9`→`d4c9806`

Recorded in `RIG-SESSION-2026-11-30.md`:

- 16,157 presented frames.
- Zero validation warnings/errors.
- Zero swapchain recreations.
- 5,774 audio callbacks.
- Zero write rejections and dropped triggers.
- Worst audio callback 184.9 µs.
- Allocation census settled, no target frees, one staging-pool growth event.

This is evidence of stability for that route and tree, not a current frame-time percentile baseline.

### 8.4 Previously measured internal optimizations

| Optimization | Historical evidence |
|---|---|
| Movement-tick scratch reuse | −10.9%, zero warm-path allocations |
| Ring-walk allocation reduction | Two allocations to one per materialization |
| Resident static geometry | 13,104 B/frame to zero per-frame static upload after attach |
| Spine bulk partition | Approximately 4×/12×/34× in the recorded cases, save/restore byte-identical |
| Witness index | Approximately 97× at 100k records |
| Combat broad phase | Approximately 600× at 32k short-ray cases, bit-compared |
| Revision-grouped restaging | K=160/R=4: 160+161 reads reduced to 4+5 |
| `ExactWindowStats` | Zero steady-state push shifting and one cached sort per observed sample; no unsupported frame-rate claim |

These are internal A/B results, not comparisons against other engines. They also mean the same ground should not be “optimized” again without a fresh profile showing residual cost.

---

## 9. Optimization order

### Priority 0 — Consolidate measurement, not runtime code

Deliver:

- One authoritative current-HEAD baseline.
- A common manifest/environment schema.
- Named workload identifiers and raw artifacts.
- Clear separation of exact/bucketed percentiles and pod/rig evidence.
- Automated correctness-comparator invocation beside each performance run.

This is the highest priority because every later optimization depends on it.

### Priority 1 — Close user-visible GPU tail gaps

Before further renderer restructuring, obtain:

- E8 retained-versus-regenerated GPU frame-time percentiles.
- Populated real-run X4 series.
- Exposed-versus-occluded capture-surface measurements.
- Current maximal-composition frame distributions.
- P5 bloom/cadence calibration and full G8 R10 acceptance where still open.
- G7 pose-half span-write measurements.

Formal input-to-photon latency also remains uninstrumented. The owner’s perceptual confirmation is valuable, but it is not a numerical latency measurement.

**Reason:** these are missing evidence on user-visible tails. They are not proof of a current bottleneck.

### Priority 2 — Persistence frame-boundary and history tails

Re-measure:

- Publication enqueue versus service/fsync.
- T1 and canonical confirmation.
- Recovery and cold-open as history grows.
- Capture p95/p99, cold lookup, retained bytes, and worst maintenance tick.
- Fixed live work with independently increasing campaign age and save frequency.

Focus first on the historically measured publication tail and any current long-history slope. Do not claim all persistence can be made nonblocking.

### Priority 3 — Remaining dynamic renderer/upload costs

Use W8–W10 to separate:

- Static, stable, 1%-dirty, and fully moving populations.
- 24/1k/4k population scales.
- Hashed, repacked, written, and uploaded bytes.
- Sparse-span versus full-copy fallback.
- Combined arena growth and >64 MiB staging streams.
- CPU submission p50/p95/p99, GPU idle/blocking waits, peak staging/device bytes, and time-to-display.

The static-resident and stable-population paths already have substantial wins. New work should target demonstrated dynamic or growth costs.

### Priority 4 — Scheduler and behavior under saturation/recovery

Use W1–W5 to investigate:

- Near-saturation boundedness.
- Overload backpressure and per-lane overdue age.
- Recovery drain behavior.
- Activation/replay/synthesis crossover.
- Witness and skip costs at current populations.
- Memory per NPC by actual tier.

Preserve the already-landed witness/combat indexes. Optimize only residual measured costs, not the historical versions of those problems.

### Priority 5 — Allocation and micro-optimization

Only after current counters identify a worthwhile target:

- Remove allocations on proven warm paths.
- Reuse scratch where ownership and determinism remain clear.
- Improve cache locality or reduce copying when byte-equivalence is testable.
- Avoid fragile specialization that complicates the deterministic spine for an unmeasured gain.

---

## 10. Hardware and platform qualification

### 10.1 Authoritative GPU route

The owner’s RTX 5070 Ti Windows rig is authoritative for real-GPU timing.

- The NVIDIA Windows driver does not implement `VK_EXT_headless_surface`.
- Rig rendering uses real Windows surfaces, with `SDL_VIDEODRIVER=windows`.
- Lavapipe/CI offscreen results are functional or software-rasterization evidence, not representative of NVIDIA frame times.
- GPU qualification runs should be serial and have complete timestamp coverage.

### 10.2 Required separation of evidence

Never combine into one unqualified number:

- Pod CPU and owner-rig CPU.
- Lavapipe and NVIDIA GPU timings.
- Validation-on correctness runs and validation-off timing runs.
- Immediate/uncapped throughput and FIFO/paced presentation.
- CPU service time, GPU timestamp time, presented cadence, and input-to-photon latency.

### 10.3 Memory measurement

There are two different situations in the current source:

- General shell/sustained-load RSS support is Linux-only:
  - `crates/engine-shell/src/app.rs:614-630` reads `VmRSS` on Linux and returns `None` elsewhere.
  - `crates/engine-slice/src/sustained_load.rs:754-768` reads `/proc/self/statm` on Linux and returns `None` elsewhere.
- `crates/engine-slice/src/corner_demo.rs:864-890` has:
  - Linux `VmHWM`.
  - A Windows end-of-run `PeakWorkingSet64` query through PowerShell.
  - `None` on other platforms.

Therefore, Windows peak working set is available for the corner route, but **general per-cell Windows RSS time series remain unmeasured**. `PeakWorkingSet64`, `VmHWM`, `VmRSS`, allocator counters, and Vulkan device bytes are related but non-interchangeable metrics.

---

## 11. Anti-goals

The performance program should explicitly reject:

1. Benchmarking the stale `target/release/engine-slice.exe`.
2. Reporting historical numbers as current-HEAD results.
3. Adding wall-clock timing thresholds to shared CI.
4. Using a single average or one isolated run as proof.
5. Treating p99 from 30 samples, or p99.9 from 480 samples, as a stable tail characterization.
6. Treating budget-limited delivery as efficiency.
7. Summing near and far backlog into a misleading single queue metric.
8. Claiming GPU performance from CPU-only or lavapipe runs.
9. Comparing unequal populations, activity levels, resolutions, present modes, or validation configurations.
10. Weakening determinism, save compatibility, visual fidelity, durability, or tests for speed.
11. Repeating already-landed static-upload, witness-index, combat-index, or scratch optimizations without a fresh profile.
12. Introducing a dependency or invasive profiler solely for convenience; dependency additions remain owner decisions.
13. Using process RSS as a substitute for allocation or device-residency counters, or vice versa.
14. Claiming superiority over competing engines without a defined, equivalent, measured comparison.

---

## 12. Recommended first three deliverables

1. **Current-HEAD baseline pack**  
   Rebuild at `5c9d9d9` or its successor, run W1–W10 serially, preserve raw outputs and environment, and publish only evidence-qualified summaries.

2. **Rig tail-qualification pack**  
   Complete W9 and W11, the E8 GPU percentile comparison, exposed/occluded capture comparison, and a Windows memory-measurement plan. Require complete GPU timestamps and correctness comparators.

3. **First evidence-selected optimization**  
   Choose between persistence frame-boundary latency and dynamic renderer/upload work based on those new baselines. Land it with a paired A/B, byte/fingerprint/pixel equivalence, allocation/residency counters, and a reusable regression workload.

Until those deliverables exist, the defensible position is that PostRust has **strong measurement infrastructure and several well-documented historical optimization wins**, but no consolidated current-HEAD performance baseline and no basis for broad claims about present-day speed or superiority.

---

## 3.3 Subagent 08 - Inventory cleanup candidates

> subagent session `ses_dc757a518ffeMevGSaigSgskfo` (agent: explore, model: {"id":"Ergo","providerID":"odu","variant":"default"}) | ran 2026-12-02 16:28 to 2026-12-02 20:14 | 52 messages, 205 parts, 49390 output tokens | interim narrative sections in this session: 5 | full transcript: `raw/08-ses_dc757a518ffeMevGSaigSgskfo.jsonl` | per-session digest: `reports/08-inventory-cleanup-candidates.md`

**Task given to this subagent:**

> You are a subagent spawned by another session.
> You are doing a READ-ONLY cleanup inventory for the December 2026 PostRust audit at HEAD 5c9d9d9b79888f781086312e381df0a2813d94ce. Do not modify any files, including untracked GLMDec12Audit.md and GLMForwardPlanDec12.md. Thoroughness: very thorough. Identify concrete stale documentation/comments, dead or unreferenced source/files, duplicated or superseded surfaces, oversized integration modules, and CI/control-plane cleanup candidates. For every candidate give exact path, line anchors, evidence (commands or references), severity, safe verification method, and whether deletion/splitting risks determinism or historical evidence. Distinguish confirmed defects from hypotheses requiring compiler/reachability/test proof. Do not propose wholesale deletion of historical docs. Focus on actionable, high-confidence cleanup phases. Return a structured report, not code changes.
>
> ## Narrative (every text part, in order; reasoning traces live in the raw file)

**Final report, verbatim:**

# Cleanup inventory at `5c9d9d9b79888f781086312e381df0a2813d94ce`

## Scope and evidence standard

- Audited HEAD: `5c9d9d9b79888f781086312e381df0a2813d94ce`.
- Tracked inventory: 476 files. The tracked tree was clean.
- Untracked owner files, excluded from all recommendations and left untouched:
  - `~\Code\GitHub\PostRust\GLMDec12Audit.md`
  - `~\Code\GitHub\PostRust\GLMForwardPlanDec12.md`
- No files were created, modified, moved, or deleted.
- No `cargo build`, `cargo test`, or `cargo clippy` was run because they write `target/`.
- “Confirmed” below means a direct current-tree/static contradiction. It does **not** mean compiler-proven dead code.
- All compiler/reachability verification listed below is future work for a writable validation lane, not verification already performed.

## Executive assessment

The repository does **not** show evidence of large amounts of safely deletable source. The strongest cleanup opportunities are:

1. **Repair the maintained control plane**, which still reports completed campaigns as active and incorrectly says the animation extraction has unfinished stages.
2. **Fix the count-gate selftest’s negative control**, which checks against the obsolete heavy aggregate `931` instead of the current `1008`.
3. **Correct semantically drifted deep code anchors** in maintained review/roadmap documents.
4. **Extract historical CI narratives verbatim** into a provenance-preserving archive while leaving every executable workflow line and current gate rationale intact.
5. **Remove one strong dead-duplicate candidate** in persistence and one stale production `#[allow(dead_code)]`, after compiler validation.
6. **Move the 145-line scene-contract design record out of the production module tree**, preserving it verbatim with provenance.
7. Treat legacy overlay, scene-attachment, and animation aliases as **compatibility/oracle surfaces requiring migration proof**, not as immediate dead-code deletions.

No arbitrary line-count limit should be imposed. Large-module cleanup should follow change reasons and production/test/comment census data, not line count alone.

---

# 1. Confirmed control-plane and documentation defects

## CP-01 — Maintained campaign status is stale

**Severity:** P1 — the maintained entry point misstates current work.

**Location and evidence:**

- `~\Code\GitHub\PostRust\docs\engineering-excellence\README.md:35-44`
  - Describes the state “at the na15 landing.”
  - Says **31 of 33 P3 findings** are complete.
  - Says SHELL-03/na17 is still “in flight.”
  - Says DOCS-09 remains owner-confirm-first future work.
- Current evidence elsewhere in the repository records:
  - na17/SHELL-03 at `3f76940`.
  - PR #121/DOCS-09 at `0bb0780`.
  - nov29audit closure at 109/109, with closure record `600641b` and final audited tree `ae6c6bf`.
- The same README already contains newer front-door information at `~\Code\GitHub\PostRust\docs\engineering-excellence\README.md:63`, making the older snapshot internally inconsistent rather than merely historical.

**Recommended action:**

- Replace lines 35-44 with a current status snapshot linking the closure records and current roadmap.
- Preserve the na15 snapshot only as a dated historical excerpt if it still has explanatory value.
- Make the update date and authoritative status source explicit so the next landing does not create the same ambiguity.

**Verification and risk:**

- Run the existing docs gate and manually follow every newly added closure link.
- No runtime or determinism risk.
- Historical-evidence risk is low if the old snapshot is labeled or archived rather than silently rewritten.

---

## CP-02 — The A06 registry row falsely says E-S3/E-S4 remain

**Severity:** P1 — direct contradiction of landed history and current source.

**Location:**

- `~\Code\GitHub\PostRust\docs\engineering-excellence\AGENTS.md:74`

The row says:

- E-S3 remains future work.
- `engine-renderer` still carries the compatibility `animation.rs`.
- E-S4 remains an outstanding B15 re-measure.

**Current truth:**

- E-S3 landed at `fcecedd`.
- E-S4 and A06 completion are recorded at `915e09c`.
- `~\Code\GitHub\PostRust\crates\engine-renderer\src\animation.rs:1-35` now explicitly describes the module as the **GPU packing layer**, with the public compatibility block removed.
- `~\Code\GitHub\PostRust\docs\engineering-excellence\NEXT-STEPS.md:99-103` already records both completions.
- `~\Code\GitHub\PostRust\docs\engineering-excellence\OVERNIGHT-LOG.md:362-385` records E-S3 and E-S4 landing.

**Recommended action:**

- Correct the remainder of the registry row to “E-S1 through E-S4 complete.”
- Cite `fcecedd` for E-S3 and `915e09c` for E-S4/A06 completion.
- Standardize on `915e09c`; do not carry forward the invalid/superseded `915e0e4` spelling.
- Distinguish the surviving internal renderer aliases from the deleted public compatibility surface.

**Verification and risk:**

- Check the cited commits and the current `animation.rs` module documentation.
- No runtime or determinism risk.
- Historical-evidence risk is low if the correction is an explicit registry erratum with the original SHAs retained.

---

## CP-03 — Historical RUNNING rows are presented as live registry state

**Severity:** P2.

**Locations:**

- `~\Code\GitHub\PostRust\docs\engineering-excellence\AGENTS.md:16`
- `~\Code\GitHub\PostRust\docs\engineering-excellence\AGENTS.md:98`
- `~\Code\GitHub\PostRust\docs\engineering-excellence\AGENTS.md:115`
- `~\Code\GitHub\PostRust\docs\engineering-excellence\AGENTS.md:120`

These rows still say RUNNING for work belonging to completed campaign epochs.

**Recommended action:**

- Add a prominent registry-wide note that statuses are **event-time records**, not current process state.
- Add closure annotations where the closure is known instead of rewriting every historical row.
- For the specifically stale rows, point to the later merged PR, closure register, or successor row.
- Avoid a broad “change all RUNNING to COMPLETED” sweep; some rows may lack sufficient closure evidence.

**Verification and risk:**

- Each changed row needs a concrete closure citation.
- No determinism risk.
- Historical-evidence risk is moderate if event-time state is rewritten without provenance; annotation is safer.

---

## CP-04 — The line census is explicitly pre-campaign

**Severity:** P2.

**Location:**

- `~\Code\GitHub\PostRust\docs\engineering-excellence\README.md:115-120`

The census is labeled `1d4ecc9`, “pre-campaign,” and says a later cleanup wave will re-measure it. It is therefore not a current census, despite appearing in the maintained structural overview.

**Recommended action:**

- Either:
  - label it clearly as a historical baseline and link the current measurement, or
  - replace it with a current production/test/comment census using a documented counting convention.
- Do not compare the current largest-file measurements directly against the old total without ensuring the same counting method.

**Verification and risk:**

- Reproduce the census command and record its exit status and tree SHA.
- No runtime or determinism risk.
- Historical-evidence risk is low if the old baseline remains labeled.

---

## CP-05 — A06 completion and “queued” language coexist without an erratum

**Severity:** P2.

**Locations:**

- `~\Code\GitHub\PostRust\docs\engineering-excellence\NEXT-STEPS.md:91-103`
  - Lines 91-97 say only E-S3/E-S4 remain as future work.
  - Lines 99-103 immediately record that both were subsequently found landed.
- `~\Code\GitHub\PostRust\docs\engineering-excellence\FINDINGS.md:32`
  - The row header says the migration is complete.
  - The trailing clause still says E-S2/E-S3/E-S4 are queued.
- `~\Code\GitHub\PostRust\docs\engineering-excellence\FINDINGS.md:140`
  - Correctly says E-S1 through E-S4 are complete.
- `~\Code\GitHub\PostRust\docs\engineering-excellence\OVERNIGHT-LOG.md:25`, `:171`, and later entries are chronological statements at different points in the campaign.

**Recommended action:**

- In `NEXT-STEPS.md`, explicitly label lines 91-97 as the superseded earlier assessment and lines 99-103 as the resolution.
- In `FINDINGS.md`, append a narrow erratum to the stale trailing clause rather than rewriting the historical finding.
- Leave the chronological `OVERNIGHT-LOG.md` verbatim. At most, add a top-level pointer to the final E-S3/E-S4 entries.
- Do not “clean up” old chronological statements merely because later entries supersede them.

**Verification and risk:**

- Follow the A06 chain through all four stages and ensure every maintained summary agrees.
- No runtime risk.
- Historical-evidence risk is moderate for frozen records; append-only annotation is safest.

---

## CP-06 — The root contributor entry omits the zero-argument project hub

**Severity:** P2 — contributors following the root README get an incomplete front-door contract.

**Location:**

- `~\Code\GitHub\PostRust\README.md:113-119`

The headless section lists explicit modes but does not explain the current no-mode behavior.

**Implemented behavior:**

- `~\Code\GitHub\PostRust\crates\engine-slice\src\main.rs:447-461`
  - Documents zero-argument project-hub selection and the typed headless refusal.
- `~\Code\GitHub\PostRust\crates\engine-slice\src\main.rs:535-553`
  - Zero-argument graphical parsing selects `Command::AppHub`.
- `~\Code\GitHub\PostRust\crates\engine-slice\src\main.rs:566-571`
  - `--stdin` selects the workbench prompt.
- `~\Code\GitHub\PostRust\crates\engine-slice\src\main.rs:1487-1497`
  - Help text already states the no-mode hub and `--stdin` prompt.
- Witness coverage exists at `~\Code\GitHub\PostRust\crates\engine-slice\src\main.rs:2257-2314`.

**Recommended action:**

Add a concise front-door section stating:

- No arguments opens the project hub in a presentation-capable build.
- A headless build refuses no-mode graphical launch with the typed message.
- `--stdin` is the explicit workbench-prompt route.
- `--app` remains an explicit hub route.
- `--help` remains the complete mode inventory.

**Verification and risk:**

- Compare README text against `parse` and help text at the cited lines.
- Do not infer behavior solely from the README.
- No determinism risk; documentation must preserve the tested front-door contract.

---

# 2. Confirmed stale source comments and high-confidence code cleanup

## SC-01 — Post-E-S3 animation comments still describe a live compatibility shim

**Severity:** P2 — architectural comments contradict the post-extraction design.

| Location | Stale statement | Current truth / recommended correction |
|---|---|---|
| `~\Code\GitHub\PostRust\crates\engine-renderer\src\animation.rs:271-275` | Test reaches symbols through “this shim’s re-exports.” | The test uses crate-visible test aliases in the GPU-packing module. Say “internal/test aliases”; E-S3 removed the public shim. |
| `~\Code\GitHub\PostRust\crates\engine-animation\src\lib.rs:6-12` | Renderer `animation` is the compatibility shim re-exporting the pure core. | `engine-animation` is canonical; renderer retains GPU packing and internal aliases. Root public re-exports preserve selected root paths. |
| `~\Code\GitHub\PostRust\crates\engine-animation\src\lib.rs:378-387` | `mat3_multiply` is re-exported by the renderer’s “animation shim.” | It is re-exported crate-visibly for renderer-internal oracle/wiring use. |
| `~\Code\GitHub\PostRust\crates\engine-renderer\src\populated_meshes.rs:201-209` | “animation compatibility shim” re-exports the mesh and both crate/public paths remain stable. | Only the crate-visible alias exists at `animation.rs:39`; the public moved-symbol path was removed at E-S3. |
| `~\Code\GitHub\PostRust\crates\engine-renderer\Cargo.toml:21-25` | Pure machinery is re-exported through the compatibility shim so every import path remains stable. | Explain the actual split: canonical pure core, renderer GPU packing, root re-exports, and crate-internal aliases. |

The authoritative description already exists at `~\Code\GitHub\PostRust\crates\engine-renderer\src\animation.rs:1-35` and should be the model for these corrections.

**Verification and risk:**

- Comment/manifest-comment-only changes need no behavioral verification beyond formatting/checks.
- Do not delete the aliases as part of this comment cleanup.
- No determinism risk.
- Low historical risk; E-S1 history can remain, but E-S3 must be described as landed.

---

## SC-02 — Comments still name the absent `corner_content.rs`

**Severity:** P2/P3 depending on whether the reference is navigational or historical.

**Locations:**

- `~\Code\GitHub\PostRust\crates\engine-renderer\src\scene_description.rs:11-22`
- `~\Code\GitHub\PostRust\crates\engine-renderer\src\proc_texture.rs:118`
- `~\Code\GitHub\PostRust\crates\engine-slice\src\corner_scene.rs:11`

All refer to a `corner_content.rs` migration shim. No such tracked source file exists at HEAD.

**Recommended action:**

- Preserve the useful historical explanation of why scene content was separated.
- Replace dead filename navigation with current module names, or explicitly say “the former `corner_content.rs`, now represented by …” after confirming the intended successor for each reference.
- Do not treat this as evidence that the old file itself should be restored.

**Verification and risk:**

- Search for every `corner_content.rs` mention after the edit.
- Comments only; no determinism risk.
- Low historical risk if the former filename is retained as provenance rather than presented as a live path.

---

## SC-03 — Glyph-atlas comment still reads as pre-integration instructions

**Severity:** P3.

**Location:**

- `~\Code\GitHub\PostRust\crates\engine-renderer\src\glyph_atlas.rs:124-134`

It says “The implementer wires this into the overlay path,” although the atlas path is live:

- `~\Code\GitHub\PostRust\crates\engine-renderer\src\overlay.rs:34-56`
- `~\Code\GitHub\PostRust\crates\engine-renderer\src\renderer.rs:962`
- `~\Code\GitHub\PostRust\crates\engine-renderer\src\renderer.rs:1570`

**Recommended action:**

- Change the future instruction into a current invariant: the atlas emitter is wired through `AtlasText`, and its geometry must remain equivalent to the legacy oracle.
- Preserve the pixel-equivalence rationale and capture-test references.

**Verification and risk:**

- Comment only.
- No runtime or determinism risk.

---

## SC-04 — Stale production `#[allow(dead_code)]` and m5c comment

**Severity:** P2 — suppresses a useful compiler signal on a live production implementation.

**Location:**

- `~\Code\GitHub\PostRust\crates\engine-slice\src\app\scene\assets.rs:152-158`

The comment says:

- The m5c import flow is “dispatched after this one lands.”
- The methods are “not-yet-wired.”
- The whole `impl Project` needs `#[allow(dead_code)]`.

**Current evidence:**

- `register_asset` has production callers:
  - `~\Code\GitHub\PostRust\crates\engine-slice\src\app\hub.rs:915`
  - `~\Code\GitHub\PostRust\crates\engine-slice\src\app\journal.rs:416`
  - `~\Code\GitHub\PostRust\crates\engine-slice\src\app\journal.rs:446`
  - `~\Code\GitHub\PostRust\crates\engine-slice\src\app\sample.rs:226`
- `attach_asset` and `read_asset` also have production consumers in `hub.rs`, `journal.rs`, and `sample.rs`.
- `asset_references` is part of the same live surface.

**Recommended action:**

- Remove the obsolete m5c scheduling comment.
- Remove the blanket allowance in a compiler-validated change.
- Replace it with a current explanation of the asset-admission/write/read invariants.

**Verification and risk:**

- Run warnings-as-errors checking for `engine-slice`, including all relevant feature configurations.
- If any helper remains configuration-dependent, narrow the allowance to that item rather than restoring a blanket impl-level allowance.
- No intended behavior change; compiler proof is still required before claiming the allowance is wholly unnecessary.

---

## SC-05 — Strong dead-duplicate candidate: `authenticate_audit_tx_unused`

**Severity:** P1 code-cleanup candidate, but not compiler-proven in this read-only audit.

**Location:**

- `~\Code\GitHub\PostRust\crates\engine-persist\src\sqlite\reclaim_exec.rs:658-765`

**Evidence:**

- The function is explicitly named `authenticate_audit_tx_unused`.
- It carries `#[allow(dead_code)]`.
- No references to that name exist elsewhere in the tree.
- The active transaction wrapper at `~\Code\GitHub\PostRust\crates\engine-persist\src\sqlite\reclaim_exec.rs:644-656` simply delegates to `authenticate_audit_on`.
- The shared implementation is `authenticate_audit_on` at `~\Code\GitHub\PostRust\crates\engine-persist\src\sqlite\reclaim_exec.rs:818`.
- Static normalization of the unused body and shared body found them identical except for the transaction/connection handle type and function name.

**Recommended action:**

- Delete the unused duplicate and its allowance in a code-change lane.
- Retain the active `authenticate_audit_tx` wrapper and shared `authenticate_audit_on`.
- Do not “deduplicate” the active wrappers further without examining their API and transaction-safety purpose.

**Verification and risk:**

- Run `engine-persist` checking/clippy with warnings denied and the SQLite/reclaim/recovery batteries.
- Confirm no test-count movement.
- Re-run save/fingerprint equivalence checks.
- Determinism risk should be none if the function is truly unreachable, but that is exactly what compiler/reachability validation must establish.
- Historical provenance remains in Git history; no documentation deletion is needed.

---

## SC-06 — Pure design prose is compiled as a private production module

**Severity:** P2 structural cleanup.

**Location:**

- `~\Code\GitHub\PostRust\crates\engine-renderer\src\scene_contract_design.rs:1-145`
- Declared at `~\Code\GitHub\PostRust\crates\engine-renderer\src\lib.rs:66`.

The file is a design record, not executable implementation. The strict audit already recommends moving it to documentation:

- `~\Code\GitHub\PostRust\docs\engineering-excellence\audits\strict-audit-IV-096f8d9.md:152`
- `~\Code\GitHub\PostRust\docs\engineering-excellence\audits\strict-audit-IV-096f8d9.md:252`

**Recommended action:**

- Move the 145-line record verbatim into the maintained engineering-excellence design/archive area, with:
  - original path,
  - source SHA,
  - relationship to CA-14/R06/R06-style scene-contract work,
  - links to the implemented types that superseded individual design steps.
- Remove `mod scene_contract_design;`.
- Update live source references:
  - `~\Code\GitHub\PostRust\crates\engine-renderer\src\renderer.rs:1139`
  - `~\Code\GitHub\PostRust\crates\engine-renderer\src\resource_growth.rs:49`
- Update documentation references such as `~\Code\GitHub\PostRust\docs\engineering-excellence\DECISION-G8-resource-growth.md:100`.

**Verification and risk:**

- Compiler check proves the private module had no executable consumers.
- Preserve the document byte-for-byte in its new home and add provenance rather than rewriting the design history.
- No intended runtime/determinism change.
- Historical-evidence risk is moderate if moved without links; low with a verbatim, SHA-anchored relocation.

---

# 3. Maintained-document deep-anchor drift

## AN-01 — Correct semantic anchors, not merely line-number bounds

`~\Code\GitHub\PostRust\scripts\ci-docs-gate.sh:6-19` verifies local-link existence and that a `#Lnnn` anchor does not exceed the target file’s line count. It does **not** verify that the line still contains the intended symbol. Thus these drifts can pass CI.

### Confirmed anchor corrections

| Maintained document | Current stale link | Correct current target |
|---|---|---|
| `~\Code\GitHub\PostRust\docs\ENGINE-REVIEW-2026-11-29.md:13` | `backup.rs#L390` | `copy_file_synced` at `~\Code\GitHub\PostRust\crates\engine-slice\src\backup.rs:397` |
| Same line | `backup.rs#L1384` for restore operation | Restore contract at `~\Code\GitHub\PostRust\crates\engine-slice\src\backup.rs:1370-1407`; `restore_backup` at `:1407` |
| `~\Code\GitHub\PostRust\docs\ENGINE-REVIEW-2026-11-29.md:19` | `backup.rs#L850` | Current source-open region at `~\Code\GitHub\PostRust\crates\engine-slice\src\backup.rs:870-875` |
| Same line | `sqlite.rs#L300` | `open_with` at `~\Code\GitHub\PostRust\crates\engine-persist\src\sqlite.rs:298` |
| `~\Code\GitHub\PostRust\docs\ENGINE-REVIEW-2026-11-29.md:25` | `backup.rs#L847` | Directory-creation/sync region around `~\Code\GitHub\PostRust\crates\engine-slice\src\backup.rs:870` |
| Same line | `backup.rs#L1521` | `write_manifest` at `~\Code\GitHub\PostRust\crates\engine-slice\src\backup.rs:1541`; `sync_manifest_directories` at `:1568` |
| `~\Code\GitHub\PostRust\docs\ENGINE-REVIEW-2026-11-29.md:31` | `backup.rs#L1488` | Destination sync at `~\Code\GitHub\PostRust\crates\engine-slice\src\backup.rs:1499-1504`, using `containing_directory` at `:407` |
| `~\Code\GitHub\PostRust\docs\ENGINE-REVIEW-2026-11-29.md:39` | `player.rs#L2369` | `presentation_state` at `~\Code\GitHub\PostRust\crates\engine-core\src\player.rs:2286`; the old line lands in tests |
| `~\Code\GitHub\PostRust\docs\ENGINE-REVIEW-2026-11-29.md:45` | `player.rs#L2407` | Pitch guard at `~\Code\GitHub\PostRust\crates\engine-core\src\player.rs:1628-1648` |
| `~\Code\GitHub\PostRust\docs\ENGINE-REVIEW-2026-11-29.md:51` | `frame.rs#L2939` | Present-out-of-date handling at `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\frame.rs:3229-3240` |
| Same line | `garage_demo.rs#L196` | Retry caller at `~\Code\GitHub\PostRust\crates\engine-slice\src\garage_demo.rs:192` |
| Same line | `corner_demo.rs#L1655` | Retry caller at `~\Code\GitHub\PostRust\crates\engine-slice\src\corner_demo.rs:1633` |
| `~\Code\GitHub\PostRust\docs\ENGINE-REVIEW-2026-11-29.md:57` | `frame.rs#L1689` and `#L1723` | Semaphore replacement region at `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\frame.rs:1805-1838` |
| Same line | `frame.rs#L494` | Teardown `destroy` at `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\frame.rs:520-550` |
| `~\Code\GitHub\PostRust\docs\EDITOR-ROADMAP.md:94` | `backup.rs#L1355` | Restore contract at `~\Code\GitHub\PostRust\crates\engine-slice\src\backup.rs:1370-1407`; operation at `:1407` |

### Confirmed correct anchors that should not be churned

- `~\Code\GitHub\PostRust\docs\EDITOR-ROADMAP.md:50`
  - `crossing.rs#L3333` correctly reaches `recover_at`.
- `~\Code\GitHub\PostRust\docs\EDITOR-ROADMAP.md:65`
  - `input.rs#L37` is valid.
  - `scene_description.rs#L544` is `pub struct SceneDescription`.

### Safe correction method

- Put the symbol name beside each deep link so future semantic drift is visible.
- In the historical review, label repaired links as **current-tree navigation** and preserve original commit permalinks/provenance.
- Do not alter commit-pinned links in `~\Code\GitHub\PostRust\docs\engineering-excellence\INDEPENDENT-AUDIT-be910bf.md:70`; those are intentionally historical.
- Add a lightweight semantic spot-check to the docs workflow if desired, but do not pretend the current line-count gate proves semantic correctness.
- No runtime determinism risk. Historical-evidence risk is moderate for the dated review, hence the current-tree label.

---

# 4. CI/control-plane cleanup

## CI-01 — The heavy-sum negative control is ineffective

**Severity:** P1 for the selftest’s ability to prove its own teeth.

**Location:**

- `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh:548-564`

The positive aggregate check correctly uses `1008` at lines 510-512. But the negative control doctors one group pin and then tests:

- `if [ "$dsum" -eq 931 ]` at line 560.

With the current aggregate at `1008`, a doctored sum will normally be `1009`; the `else` branch reports success without proving the intended predicate. A failed doctoring operation that leaves the sum at `1008` would also report success.

**Recommended action:**

- Capture the original group sum.
- Assert that doctoring changes it by exactly one and that it no longer equals the accepted aggregate.
- Prefer invoking or reproducing the same predicate as the positive gate, rather than maintaining a second hardcoded obsolete number.
- Keep the partition negative control at lines 565-573; it tests a distinct property and should not be consolidated away.

**Verification and risk:**

- Run `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh`.
- Deliberately test both successful doctoring and a failed/no-op doctoring fixture; the control must fail when the sum does not change.
- No production runtime effect.
- This is a test-control defect, not evidence that the current positive pin `1008` is wrong.

---

## CI-02 — Stale selftest diagnostics and aggregate comments

**Severity:** P2/P3.

| Location | Defect | Correction |
|---|---|---|
| `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh:352-356` | Checks Darwin `919`, but failure says pin `887` missing | Make the message derive from the expected literal or say `919` |
| `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh:357-361` | Checks Windows `868`, but failure says pin `860` lost | Make the message derive from the expected literal or say `868` |
| `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh:261-274` | Comment says aggregate `1937/2/48`; variables are `2033/2/48` | Label `1937` as historical context or replace the current-value sentence and retain history separately |
| `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh:510-512` | Passed count is called “current,” while ignored/result messages call `69/93` “superseded” | Use consistent current-versus-historical wording |

Prefer variables/interpolation for diagnostics so future measured pin moves do not leave stale failure text.

---

## CI-03 — Keep the docs gate and count-gate selftest separate

These are not duplicated gates:

- `~\Code\GitHub\PostRust\scripts\ci-docs-gate.sh`
  - Maintained-entry local links.
  - Line-anchor bounds.
  - README crate inventory against workspace membership.
- `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh`
  - Workflow count-gate structure.
  - Shard and heavy aggregate sums.
  - Test-target partitioning.
  - macOS/fmt/concurrency/local-only battery shape.
  - Negative controls.

**Recommendation:** retain both. Cleanup may improve their diagnostics and organization, but merging them would reduce failure locality and obscure distinct responsibilities.

---

## CI-04 — Archive historical workflow narratives verbatim, not executable YAML

`~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml` is 4,682 lines. Much of its bulk is valuable campaign evidence: measured count transitions, run IDs, owner decisions, and explanations of why gates exist.

### Primary provenance-extraction envelopes

The largest historical-comment concentrations are within:

- `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:1306-2235`
- `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:3070-4194`
- `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:4202-4533`

These are **comment-extraction boundaries, not deletion ranges**. They contain live steps and shell commands. In particular, comments at `4202-4533` sit inside a shell `run` block alongside real commands and count-gate logic.

### Recommended archive shape

Create, in a future writable cleanup:

- `~\Code\GitHub\PostRust\docs\engineering-excellence\archive\engine-ci-history-through-5c9d9d9.md`

Preserve:

- Original line ranges.
- Source SHA.
- Comment text verbatim.
- Embedded run IDs and commit SHAs.
- A mapping from each archived section to the current workflow step.
- A short explanation of which current gate superseded each historical aggregate.

Leave near each live gate:

- Its current purpose.
- Its current accepted pin source.
- The invariant it protects.
- A link to the archived chronology.

Secondary comment runs worth semantic review, but not automatic archiving, include:

- `299-552`
- `701-738`
- `744-769`
- `787-833`
- `1030-1055`
- `1096-1128`
- `1139-1163`
- `1224-1257`
- `1263-1282`
- `2250-2331`
- `2347-2409`
- `2416-2496`
- `2514-2542`
- `2549-2625`
- `2692-2786`
- `2969-3023`
- `4573-4587`
- `4594-4657`

Some of these contain current rationale and should remain even if older paragraphs move.

### Archive verification

- Record all non-comment/executable lines before and after; they must be byte-identical.
- Run the count-gate selftest and docs gate.
- Check deep links into the workflow for line drift.
- Confirm current pins are unchanged.
- Do not use comment extraction as an excuse to alter job matrices or consolidate gates.

Historical-evidence risk is high for deletion and low for verbatim SHA-anchored extraction. Runtime determinism risk should be zero if only comments move.

---

## CI-05 — Current pin snapshot to preserve during cleanup

These are the **literals currently in the workflow**, not counts re-measured by this read-only audit:

| Gate | Current literals |
|---|---|
| Renderer release | `expected=398` at `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:553` |
| Core shard | `713` at `:2332`; Darwin `647` at `:2336` |
| Persist shard | Linux `922` at `:2497`; Darwin `919` around `:2502`; Windows `868` around `:2503` |
| Renderer shard | `398` at `:2626` |
| Heavy groups | g1/g2/g3 passed `647/104/257` at `:4534`, `:4563`, `:4658` |
| Heavy aggregate | `1008 passed / 69 ignored / 93 result lines`, checked in `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh:510-512` |
| Shard aggregate | `2033/2/48`, checked in `~\Code\GitHub\PostRust\scripts\ci-count-gate-selftest.sh:272-302` |
| Persist local-only exclusion literals | `154/153` around `~\Code\GitHub\PostRust\.github\workflows\engine-ci.yml:1164-1167`; preserve their existing semantics |

Any archive or comment-only change should leave all of these untouched.

---

# 5. Tracked-file and orphan analysis

## FILE-01 — No supported orphan Rust-module deletion was found

The static module scan did not find a Rust source file lacking a `mod` declaration or equivalent inclusion. That does **not** prove every function is reachable, but it does not support deleting source files as “unreferenced modules.”

Do not confuse zero filename matches with dead files:

- WGSL files under `~\Code\GitHub\PostRust\crates\engine-renderer\shaders\core\` are consumed through build-time shader composition. Filename grep alone is not a valid liveness test.
- `~\Code\GitHub\PostRust\build\msvc-sdl3-crt.cmake` is live: `~\Code\GitHub\PostRust\.cargo\config.toml:17` sets it as `CMAKE_TOOLCHAIN_FILE_x86_64_pc_windows_msvc`.
- `~\Code\GitHub\PostRust\sample\crate-mesh.glb` is referenced by sample authoring and `~\Code\GitHub\PostRust\crates\engine-slice\tests\sample_alpha.rs`.
- `~\Code\GitHub\PostRust\assets\reference-room\layout.json` is consumed by viewport/play code.

**Disposition:** no deletion candidates among these.

---

## FILE-02 — Audit artifact without inbound links is still evidence

**Location:**

- `~\Code\GitHub\PostRust\docs\engineering-excellence\audits\full-95408c9\coverage.jsonl`

No maintained document needs to link every artifact in an audit bundle. Lack of references is not evidence that the file is disposable.

**Recommended action:** preserve it with the audit bundle. If repository size or discoverability becomes a concern, archive the entire bundle with a manifest and SHA provenance, not this file alone.

---

## FILE-03 — Documentation discoverability, not deletion

### Actual zero-reference candidate

- `~\Code\GitHub\PostRust\docs\engineering-excellence\DECISION-R9-cascade-for-retirement.md`

No inbound filename/title reference was found outside the document itself.

**Recommended action:**

- Preserve it.
- Add it to the appropriate decision index with its current status, or move it into a provenance-preserving historical archive if superseded.
- Do not delete it merely because it is unlinked.

### Cleared false positives

- `~\Code\GitHub\PostRust\docs\engineering-excellence\ALPHA-PORTABLE.md`
  - Linked from `~\Code\GitHub\PostRust\docs\EDITOR-ROADMAP.md:111`.
  - Linked repeatedly from `~\Code\GitHub\PostRust\sample\README.md`.
  - Referenced by sample/app source comments.
- `~\Code\GitHub\PostRust\docs\engineering-excellence\DECISION-M4-journal-as-undo.md`
  - Referenced by `~\Code\GitHub\PostRust\crates\engine-slice\src\app\journal.rs:47`.

For `DECISION-M4`, a proper maintained Markdown index link would improve discoverability, but it is not an orphan in the dead-file sense.

---

# 6. Duplicated compatibility surfaces: preserve pending proof

## DUP-01 — Legacy overlay builders are benchmark/oracle surfaces

**Live renderer path:**

- `AtlasText` at `~\Code\GitHub\PostRust\crates\engine-renderer\src\overlay.rs:34-56`
- Renderer use at:
  - `~\Code\GitHub\PostRust\crates\engine-renderer\src\renderer.rs:498`
  - `~\Code\GitHub\PostRust\crates\engine-renderer\src\renderer.rs:962`
  - `~\Code\GitHub\PostRust\crates\engine-renderer\src\renderer.rs:1570`

**Legacy/oracle surfaces:**

- Free `build_overlay_vertices` / `build_overlay_vertices_into` at `~\Code\GitHub\PostRust\crates\engine-renderer\src\overlay.rs:115-140`
- `build_legacy_overlay_into` at `~\Code\GitHub\PostRust\crates\engine-renderer\src\overlay.rs:184`
- Benchmark consumer:
  - `~\Code\GitHub\PostRust\crates\engine-slice\src\render_benchmark.rs:341`
  - `~\Code\GitHub\PostRust\crates\engine-slice\src\render_benchmark.rs:357`
  - `~\Code\GitHub\PostRust\crates\engine-slice\src\render_benchmark.rs:363`
- Equivalence/overflow consumers:
  - `~\Code\GitHub\PostRust\crates\engine-slice\tests\render_glyph_atlas.rs:131-138`
  - `~\Code\GitHub\PostRust\crates\engine-slice\tests\render_overflow.rs:226-228`
- `SolidVertex` remains part of the CPU-rasterization benchmark ABI; its 24-byte size is pinned at `~\Code\GitHub\PostRust\crates\engine-renderer\src\config.rs:1387`.

**Important non-candidate:** `push_text_px` and `push_rect_px` are not merely legacy. They have live consumers in:

- `~\Code\GitHub\PostRust\crates\engine-slice\src\app\hub\view.rs:967-976`
- `~\Code\GitHub\PostRust\crates\engine-slice\src\encounter_hud.rs:259-291`

**Recommendation:**

- Keep the legacy builders while the benchmark and equivalence oracle need them.
- Rename/document them explicitly as oracle/reference surfaces if that improves clarity.
- Consider visibility reduction only after workspace and public-API review.
- Removal requires benchmark migration, equivalence-test migration, and reachability proof.

---

## DUP-02 — `SceneDescription` attachment is documented compatibility

**Locations:**

- `~\Code\GitHub\PostRust\crates\engine-renderer\src\renderer.rs:1070-1079`
- Validation/lifting path around `~\Code\GitHub\PostRust\crates\engine-renderer\src\renderer.rs:652-704`
- `SceneDescription` is publicly re-exported at `~\Code\GitHub\PostRust\crates\engine-renderer\src\lib.rs:108`.

`attach_scene` is explicitly the compatibility entry that lifts legacy `SceneDescription` into `SceneProgram`. It has active consumers and tests.

**Recommendation:**

- Do not classify it as a dead duplicate.
- If a future API reduction is desired, first inventory external/public compatibility expectations and migrate every workspace caller with equivalent scene-admission and replacement tests.
- Preserve scene fingerprints and capture equivalence.

---

## DUP-03 — Animation aliases are internal wiring, not the deleted shim

**Locations:**

- `~\Code\GitHub\PostRust\crates\engine-renderer\src\animation.rs:39-60`
- `#[cfg(test)]` aliases at `:49-54`
- Root re-export policy at `~\Code\GitHub\PostRust\crates\engine-renderer\src\lib.rs:71`

The crate-visible aliases keep renderer-internal `crate::animation::…` paths resolving to the single `engine-animation` implementation. The test-only aliases deliberately avoid unused non-test imports.

**Recommendation:**

- Correct comments, but retain the aliases.
- Do not reintroduce the public `engine_renderer::animation::<moved symbol>` surface.
- Any consolidation of internal imports should be a separate mechanical change with compiler proof, not part of dead-shim cleanup.

---

# 7. `dead_code` allowances: do not mass-remove

Only `authenticate_audit_tx_unused` and the asset impl allowance emerged as strong stale candidates. The following allowances/fields have documented reasons and should not be swept into a generic cleanup:

| Category | Location | Disposition |
|---|---|---|
| Shared integration-test fixtures | `~\Code\GitHub\PostRust\crates\engine-core\tests\common\mod.rs:14` | Intentional; each test binary uses a subset |
| Shared integration-test fixtures | `~\Code\GitHub\PostRust\crates\engine-slice\tests\common\mod.rs:33` | Intentional |
| Test-only discovery convenience | `~\Code\GitHub\PostRust\crates\engine-persist\src\reclaim\discovery.rs:1294-1306` | Retain unless tests are redesigned |
| Diagnostic migration path | `~\Code\GitHub\PostRust\crates\engine-persist\src\migrate.rs:706-710` | Retain as diagnostic surface |
| Reserved renderer enum arm | `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan.rs:524-525` | Reserved protocol/config surface, not automatically dead |
| Lifetime/ownership fields | `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\context.rs:57-64` | Fields may own resources whose lifetime is the purpose |
| Audio ownership fields | `~\Code\GitHub\PostRust\crates\engine-shell\src\audio.rs:1447-1452` | Same lifetime rationale |
| Test lifetime anchor | `~\Code\GitHub\PostRust\crates\engine-slice\tests\s6_burst.rs:174-177` | Test ownership/lifetime fixture |
| Future streaming stamps | `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\pipelines.rs:291-292` | Documented reserved state |
| Diagnostic ticket retention | `~\Code\GitHub\PostRust\crates\engine-renderer\src\vulkan\staging.rs:509-515` | Retained for diagnostics |

Platform/test-dormant persistence modules in the ancestry/witness/recovery families also require configuration-aware analysis; a default-feature warning says nothing about their feature-gated or test consumers.

**Policy improvement:** for genuinely not-yet-wired code, prefer a narrowly scoped `#[expect(dead_code)]` where configuration semantics permit. An unfulfilled expectation then warns when the code becomes live, preventing another stale allowance. Do not apply this mechanically to cross-platform or shared-fixture modules.

---

# 8. Oversized modules: prioritized structural candidates, not automatic splits

Current line counts at HEAD:

| File | Lines | Cleanup interpretation |
|---|---:|---|
| `~\Code\GitHub\PostRust\crates\engine-core\src\spine.rs` | 16,015 | Highest inspection priority; separate scheduler/data/queue policy, codec/validation, retention, and diagnostics only by demonstrated change reason |
| `~\Code\GitHub\PostRust\crates\engine-persist\src\local\exclusion_tests.rs` | 9,161 | Large test module, not production bloat; good candidate for focused test submodules while preserving test names and count gates |
| `~\Code\GitHub\PostRust\crates\engine-persist\src\recovery_classification.rs` | 7,847 | Census production/test/comment first; likely separate wire/canonical validation from recovery classification execution where boundaries are real |
| `~\Code\GitHub\PostRust\crates\engine-persist\src\ancestry_witness.rs` | 7,340 | Separate witness wire format, coverage verification, and fixtures only with stable interfaces |
| `~\Code\GitHub\PostRust\crates\engine-slice\src\crossing.rs` | 7,176 | Inspect recovery orchestration versus codec/session state versus tests |
| `~\Code\GitHub\PostRust\crates\engine-core\src\player.rs` | 5,945 | Candidate for movement/collision/grid/presentation seams, not an arbitrary file split |
| `~\Code\GitHub\PostRust\crates\engine-persist\src\pipeline.rs` | 5,729 | Separate pipeline policy, execution, and test support where change reasons differ |
| `~\Code\GitHub\PostRust\crates\engine-persist\src\ancestry_accounting.rs` | 5,696 | Same census-first rule; avoid a broad persistence reshuffle |
| `~\Code\GitHub\PostRust\crates\engine-persist\src\journal.rs` | 5,477 | Preserve wire/canonical invariants; split by codec versus journal execution only with clear ownership |
| `~\Code\GitHub\PostRust\crates\engine-slice\src\app\hub.rs` | 4,693 | Strong application-orchestration candidate: project lifecycle, actions, view coordination, and tests should have explicit seams |

Additional structural candidate independent of raw size:

- `~\Code\GitHub\PostRust\crates\engine-slice\src\main.rs` remains a large CLI parsing/dispatch cascade. Splitting argument parsing, help text, and dispatch can be justified by change reason even if it is not in the top-ten line-count list.

### Required discipline

- No arbitrary LOC maximum.
- Do not split a module merely because it is large.
- Keep tests near private invariants where that is why they live in the module.
- Avoid replacing one large module with a `common` module full of indiscriminate `pub(crate)` items and `use super::*`.
- Preserve public paths unless a migration is explicitly intended.
- Use one module per change/PR so regressions and count movements are attributable.

### Verification and risk

For every structural split:

- Use pure moves first; no cleanup or behavior change in the same commit.
- Run formatting, warnings-as-errors checking, the owning crate battery, and the relevant CI shard.
- Confirm expected test counts and result-line counts remain unchanged.
- Compare fingerprints and save bytes where the module touches deterministic state.
- Review `git diff --find-renames` and ensure no test disappeared into a new target without count-gate reconciliation.

Determinism risk is low for a genuinely mechanical move and moderate for a “cleanup while moving” change. Historical-evidence risk is low if commit permalinks and design records continue to explain the former layout.

---

# 9. Recommended execution order

## Phase 0 — Preserve provenance

- Work from `5c9d9d9b79888f781086312e381df0a2813d94ce`.
- Leave the two untracked owner files untouched.
- Record current workflow pins and count-selftest behavior before any edits.
- Use separate commits/PRs for:
  1. selftest repair,
  2. control-plane/doc corrections,
  3. CI comment archiving,
  4. source comment corrections,
  5. dead-code candidates,
  6. structural module splits.

## Phase 1 — Repair the control plane and controls

1. Fix `scripts/ci-count-gate-selftest.sh` negative control and stale diagnostics.
2. Correct `docs/engineering-excellence/README.md` current campaign state.
3. Correct the A06/E-S3/E-S4 registry row using `fcecedd` and `915e09c`.
4. Add historical-status semantics to old RUNNING rows instead of rewriting history indiscriminately.
5. Resolve the `NEXT-STEPS.md` internal contradiction with an explicit supersession note.
6. Update the root README front-door section.

**Exit evidence:** docs gate, count-selftest, semantic link review, and closure-SHA verification.

## Phase 2 — Correct comments and anchors

1. Update post-E-S3 animation comments.
2. Update retired `corner_content.rs` navigation.
3. Correct all confirmed deep anchors.
4. Add symbol names beside line links.
5. Preserve commit-pinned historical audit links unchanged.

**Exit evidence:** docs gate plus a semantic symbol-anchor checklist. The current docs gate alone is insufficient.

## Phase 3 — Archive CI history without changing behavior

1. Extract comments from the three primary envelopes.
2. Preserve them verbatim with source SHA and original ranges.
3. Leave current gate rationale and archive links in the workflow.
4. Prove executable lines and current pins unchanged.

**Exit evidence:** non-comment projection diff, selftest, YAML/workflow validation available in the repository, and count-pin comparison.

## Phase 4 — Small code cleanup with compiler proof

1. Remove `authenticate_audit_tx_unused`.
2. Remove the stale asset-impl allowance and m5c comment.
3. Move `scene_contract_design.rs` verbatim to documentation and remove its private module declaration.

**Exit evidence:**

- Warnings-as-errors checking for affected crates/configurations.
- Relevant persistence/reclaim/recovery and slice asset tests.
- Renderer checks for module removal.
- No test-count movement.
- Save/fingerprint equivalence.

## Phase 5 — Structural and compatibility work

1. Split large modules one at a time by change reason.
2. Treat overlay/scene compatibility surfaces as separate migration projects.
3. Require consumer inventory, public-API review, compiler/reachability proof, and oracle/equivalence tests before removing any duplicate surface.

---

# 10. Explicit non-recommendations

The following would be unsafe or contrary to the repository’s evidence discipline:

- Wholesale deletion of audit, findings, overnight, or decision records.
- Treating old chronological statements as worthless merely because later entries supersede them.
- Deleting `build/msvc-sdl3-crt.cmake`, shaders, sample assets, or reference assets based on filename grep.
- Removing animation aliases as though the E-S3 public shim still existed.
- Removing legacy overlay builders while `render_benchmark.rs` and capture/equivalence tests still consume them.
- Removing `attach_scene` without a public compatibility and caller-migration plan.
- Mass-removing `#[allow(dead_code)]`.
- Splitting large files solely to satisfy an arbitrary line-count target.
- Claiming any dead-code or duplicate-path deletion is compiler-proven from this audit alone.

The highest-value immediate cleanup is therefore **truth restoration in the control plane, a real negative control for CI, semantic anchor repair, and provenance-preserving CI history extraction**—not broad source deletion.

---

## 3.4 Subagent 09 - Verify audit claims

> subagent session `ses_dc757a518ffdVijA3Qggrm32Ww` (agent: researcher, model: {"id":"Ergo","providerID":"odu","variant":"default"}) | ran 2026-12-02 16:28 to 2026-12-02 19:15 | 83 messages, 313 parts, 26774 output tokens | interim narrative sections in this session: 1 | full transcript: `raw/09-ses_dc757a518ffdVijA3Qggrm32Ww.jsonl` | per-session digest: `reports/09-verify-audit-claims.md`

**Task given to this subagent:**

> You are a subagent spawned by another session.
> Independently verify the highest-consequence claims for a read-only December 2026 audit of PostRust at current HEAD. Do not modify any files. Check: exact current product/editor M5 state and CLI behavior; exact CI matrix/count gates; persistence boundary/doc drift including consequence-batch domain /1 vs /2; any confirmed P0/P1 correctness defects; unsafe-code policy versus renderer exception; restore/backup current safety status. Also assess the two untracked GLM*.md files only as secondary leads, not authority; verify at least the five alleged defects in GLMDec12Audit.md section 12 against source. Return concise evidence with exact paths/lines and distinguish confirmed defects from non-defects or limitations.
>
> ## Narrative (every text part, in order; reasoning traces live in the raw file)

**Final report, verbatim:**

## Verification result

Read-only inspection is complete; no repository files were changed. The local `main` ref resolves to `5c9d9d9b79888f781086312e381df0a2813d94ce`, matching the GLM audit’s stated base. Working-tree cleanliness and remote synchronization could not be checked because no shell/Git execution tool was available.

**Bottom line:**

- The five GLM §12 findings are substantiated, although the NaN finding is a real contained behavior/documentation mismatch, not merely stale prose.
- The historical backup/restore P1s, including the PR-2 missing-source/sidecar-alias defect, are fixed in current source with regression tests present.
- The renderer SAFETY-comment lint gap is confirmed.
- The CI values reported by the GLM audit match the workflow’s declared pins, but are not test results reproduced by this audit.
- The `109/109` nov29audit closure and final campaign status remain record claims locally because the register branch/content is unavailable.
- M5 is a prepared portable alpha, not a distributed or clean-machine-validated release.

## 1. Backup and restore: historical P1s are source/test-closed

| Historical issue | Current source evidence | Assessment |
|---|---|---|
| Restore could overwrite its own database through aliases | `crates/engine-slice/src/backup.rs:1436-1495` refuses existing destinations, claims both outputs with `File::create_new`, copies through the claimed handles, and releases the first claim if the second fails. | **Fixed in source.** The filesystem, rather than lexical path comparison, arbitrates aliases and concurrent creation. |
| Rejected backup modified or manufactured source files | `backup.rs:857-874` performs `SqliteMedium::open_read_only(db_path)` and chain validation **before** `JournalGuard::try_acquire`. Only then does it open the existing database and create output. | **Fixed in source.** This directly addresses the lock-sidecar alias ordering defect. |
| Backup publication omitted the parent-directory flush | `backup.rs:1568-1587` syncs the output directory and, on Unix, its parent, propagating a classified durability failure. | **Fixed in source.** No physical power-loss test was performed. |
| Bare-filename restore failed on an empty parent | `backup.rs:407-411` resolves an empty parent to `.`; restore uses that helper at `:1499-1503`. | **Fixed in source.** |

Regression evidence is present in `crates/engine-slice/tests/pp_b1_backup.rs`:

- `:219-317` covers failed second claims, cleanup, equivalent/case aliases, preserved existing payloads, payload equality, and ordinary recovery.
- `:319-409` proves missing and unrelated populated WAL databases retain their state and produce no lock/output side effects.
- `:423-480` reproduces the missing-source/journal-lock alias shape and requires the directory to remain completely untouched.
- The file contains **17 `#[test]` functions**. `docs/engineering-excellence/WORKLOG-SOL.md:286-306` records the PR-2 fix and a seat run of `pp_b1_backup 17/17`.

Those tests were **not executed during this audit**. Thus the accurate status is **source-verified with recorded test success**, not independently execution-verified.

### Roadmap contradiction

`docs/EDITOR-ROADMAP.md:35` and especially `:91` still say the valuable-data gate remains open because of the source-path alias witness. That is stale against:

- the current ordering at `backup.rs:857-874`;
- the regression at `pp_b1_backup.rs:423-480`;
- `WORKLOG-SOL.md:305-306`, which explicitly says this closed the roadmap row’s last open witness.

A second roadmap drift is the restore-contract link at `EDITOR-ROADMAP.md:94` to `backup.rs#L1355`; `restore_backup` now starts at `backup.rs:1407`, with bound-root authorization at `:1420-1434`. This is anchor drift, not a behavioral defect.

## 2. The five §12 findings

All five are valid:

1. **Footstep attack documentation — confirmed stale.**  
   `crates/engine-core/src/audio_synth.rs:94` says 4 ms, while `:74-78` defines divisor 100, approximately 10 ms at 48 kHz. The implementation uses the latter.

2. **Audio NaN guarantee — confirmed code/documentation mismatch.**  
   `crates/engine-core/src/audio_mix.rs:132-134` says the guarded answer is “never a NaN.” In `pan_gains` at `:140-157`, NaN survives `clamp`, comparisons against NaN are false, and interpolation returns NaN. `attenuation` at `:172-184` similarly propagates NaN distance, and `pan_from_listener` at `:217-220` can produce NaN for infinite projections.  
   This is a **contained presentation-path behavior plus an overbroad contract**, not solely a comment defect. It does not establish a fingerprint or wire-format defect. The GLM recommendation to either scope the contract to finite inputs or add explicit finite gates is reasonable.

3. **Scene-retirement wiring documentation — confirmed stale.**  
   `crates/engine-renderer/src/scene_description.rs:2260-2270` says retirement awaits a G8 follow-up. In contrast, `renderer.rs:1131-1226` implements replacement admission and fence-gated retirement, `:1321-1350` publishes/retires generations, and `:1406` contains the reference-fence wait.

   **Important boundary:** retirement landing does not mean arbitrary scene replacement now succeeds. `renderer.rs:1131-1153` still refuses replacement when shadow, skinned, shadowed-populated, reflection, or post families bind the live scene’s resources.

4. **Deleted `corner_content.rs` reference — confirmed.**  
   `crates/engine-renderer/src/proc_texture.rs:116-119` still presents the deleted migration shim as a current pointer. No such source file exists in the checkout.

5. **Scratch-key entropy description — confirmed overclaim.**  
   `crates/engine-persist/src/ancestry_accounting.rs:809-829` calls two `RandomState` finishes “two independent OS-seeded hasher states.” Current Rust std source describes thread-local cached keys with a counter increment per `RandomState`, not two independent OS draws: <https://doc.rust-lang.org/src/std/hash/random.rs.html>.  
   This establishes a documentation/provenance mismatch, **not a demonstrated practical forgery**. The audit does not show a determinism impact.

### The list is not exhaustive of documentation drift

The five findings are valid, but “complete defect list” should not be read literally. A further confirmed example is `crates/engine-persist/src/pipeline.rs`:

- Current truth: `CONSEQUENCE_BATCH_DOMAIN` is `consequence-batch/2` and `CONSEQUENCE_BATCH_SCHEMA` is 2 at `:204-205`.
- Stale `/1` descriptions remain at `:17`, `:30`, `:1613`, `:2614`, and `:2885`.
- `crates/engine-slice/src/crossing.rs:3321` correctly says `/2`.

Combined with the stale roadmap gate, this means the five §12 items should be treated as confirmed findings, not a proof that no other documentation defects exist.

## 3. Unsafe containment and the renderer clippy gap

The source-level containment is real:

- Workspace `unsafe_code = "deny"`: `Cargo.toml:26-27`.
- Renderer crate root `#![deny(unsafe_code)]`: `crates/engine-renderer/src/lib.rs:36-42`.
- Sole module override `#![allow(unsafe_code)]`: `crates/engine-renderer/src/vulkan.rs:112-115`.

The clippy gap is also real:

- Workspace `undocumented_unsafe_blocks = "warn"`: `Cargo.toml:44-45`.
- The workspace comment at `Cargo.toml:39-41` explicitly says the renderer is outside this table.
- `crates/engine-renderer/Cargo.toml` has **no `[lints]` table** and therefore does not inherit the workspace lint configuration.
- No renderer source attribute enables `clippy::undocumented_unsafe_blocks`.
- CI runs `cargo clippy --workspace --all-targets -- -D warnings` at `.github/workflows/engine-ci.yml:147-148` and `:2688-2689`. Although that command includes the renderer, `-D warnings` does not enable an allow-by-default restriction lint that was never activated for that crate.

Thus CI’s normal renderer clippy coverage must not be represented as SAFETY-comment enforcement.

The remedy should preserve the Rust `unsafe_code` containment design while enabling the clippy lint crate-locally, then use actual compiler output as the baseline. Blindly adding full workspace lint inheritance deserves separate review because it also carries the Rust `unsafe_code` setting.

The commonly quoted exact unsafe/comment census should also be treated cautiously. Line-oriented scans produce different totals depending on whether they count `unsafe {`, unsafe declarations, or prose. They are not syntax-aware executable-block counts. In particular, SAFETY-comment totals are not evidence that every executable block has an accepted, correctly placed justification.

## 4. CI pins: YAML agrees, execution remains unverified

The following are the workflow’s **declared expectations**, not results reproduced here:

| Gate | Declared pin |
|---|---|
| Renderer release | 398 passed, 9 result lines; ignored count is not separately asserted in this step — `engine-ci.yml:553-575` |
| tests-shard renderer | 398 / 0 / 9 — `:2626-2628` |
| tests-shard core | 713 / 2 / 25; Darwin 647 / 1 / 18 — `:2332-2346` |
| tests-shard persist | Linux 922 / 0 / 14, Darwin 919, other 868 — `:2497-2513` |
| Persist local-only exclusions | 154 Linux / 153 non-Linux, over 12 result lines — `:1164-1165` and associated gate |
| Heavy g1 | 647 / 48 / 59 — `:4534-4536` |
| Heavy g2 | 104 / 14 / 14 — `:4563-4565` |
| Heavy g3 | 257 / 7 / 20 — `:4658-4660` |

The GLM audit explicitly states at `GLMDec12Audit.md:954-960` that it ran no builds, tests, formatting, clippy, benchmarks, or GPU work. Its test outcomes and measurements are record citations, not independent reproduction.

## 5. Editor, CLI, and M5 status

Current source supports the claimed front-door and alpha surface:

- Zero arguments select `AppHub` only with SQLite and presentation enabled: `crates/engine-slice/src/main.rs:534-559`.
- Flag-shaped unknown no-mode arguments are refused at `:547-550`.
- Headless builds give a typed no-hub refusal at `:447-463`.
- Workbench stdin is explicit through `--stdin`: `:566-571`.
- `--app new|open|move` uses the shared flag-safe value taker and finite coordinate parsing: `:677-727`.
- The glTF importer is presentation-gated at `crates/engine-slice/src/app.rs:24-38`.

But `docs/engineering-excellence/ALPHA-PORTABLE.md:206-267` explicitly keeps distribution closed pending:

1. the owner’s clean-Windows-machine walkthrough;
2. headless deterministic checks on the alpha tree;
3. physical-GPU validation of both semaphore-replacement failure branches; and
4. the owner’s distribution ruling.

Therefore “M5 implementation/portable-alpha preparation landed” is supportable; “M5 distributed release validated” is not.

## 6. Current P0/P1 and campaign-status assessment

- The three historical severity-P1 findings in `docs/ENGINE-REVIEW-2026-11-29.md:9-25` are the backup/restore issues whose fixes are now visible in current source.
- I found **no evidence of an unremediated severity-P1 in the examined backup/renderer/CLI areas**, but this is not a project-wide proof that no P0/P1 exists.
- `GLMForwardPlanDec12.md` labels `P0.1`–`P0.6` are **proposed cleanup priorities**, not severity-P0 defects.
- Older “P1/P2/P3” campaign package labels must not automatically be interpreted as severity levels.

The nov29audit closure requires a separate qualification:

- `docs/engineering-excellence/README.md:7-44` describes 109 findings and an intermediate state of 31/33 P3s.
- `WORKLOG-SOL.md:1144-1146` later records 12/12 P2s, 32/33 P3s with DOCS-09 owner-gated, and 64/64 P4s.
- `WORKLOG-SOL.md:1222-1225` records DOCS-09 as approved/dispatched, not proof of its final landing.
- The GLM audit records 109/109 closed, based in part on the `origin/docs/nov29audit` branch.

That register and final per-finding evidence are absent from this checkout. Consequently, **109/109 is an unverified historical record locally—not a disproven claim**. Certifying it requires the register branch, final landing revision, and corresponding CI/audit evidence.

## Recommended next evidence actions

1. Correct the five §12 items, the `consequence-batch/1` drift, and the roadmap’s stale valuable-data gate/link.
2. Enable `undocumented_unsafe_blocks` specifically for `engine-renderer`, then run clippy and use its actual diagnostics as the remediation census.
3. Re-run `pp_b1_backup` and the exact-head CI matrix before converting source-verified fixes into execution-verified status.
4. Obtain the nov29audit register and final branch/run evidence before independently certifying 109/109.
5. Keep alpha distribution gated until the clean-machine walkthrough and both physical-GPU semaphore-replacement branches are witnessed.

---

## 3.5 Subagent 10 - Design baseline program

> subagent session `ses_dc757a515ffebXEVnCRiXgfMJe` (agent: optimizer, model: {"id":"Ergo","providerID":"odu","variant":"default"}) | ran 2026-12-02 16:28 to 2026-12-02 17:56 | 33 messages, 88 parts, 14315 output tokens | interim narrative sections in this session: 1 | full transcript: `raw/10-ses_dc757a515ffebXEVnCRiXgfMJe.jsonl` | per-session digest: `reports/10-design-baseline-program.md`

**Task given to this subagent:**

> You are a subagent spawned by another session.
> Read-only analysis for PostRust at current HEAD. Do not modify files. Design a current-HEAD performance baseline and optimization qualification program appropriate to the repository's determinism/evidence laws. Inventory existing named benchmark/test routes for simulation, rendering, persistence, allocation, residency, audio, startup/editor latency. Identify exact commands/paths where available, what historical evidence exists and why it cannot be treated as current HEAD, and propose W1-W12 named workloads with measurement outputs, controlled variables, correctness/bit-identity gates, and sensible optimization order. Avoid inventing numbers. Return a structured report with file anchors.
>
> ## Narrative (every text part, in order; reasoning traces live in the raw file)

**Final report, verbatim:**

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


---

# Part 4 — Synthesis (compiler's analysis; not verbatim Ergo material)

Written by the GLM session that built this archive. Claims below were verified against the transcripts in Parts 1–3 and against `docs/dec2audit.md` in the repository (grep-anchored where cited).

## 4.1 What `dec2audit.md` kept, and what it dropped

**Kept (grep-verified in the delivered document):** the count-gate negative-control defect (§5 finding 5 + AUD-CI-01); the stale selftest diagnostics (compressed to one line citing old pins 887/860); the `consequence-batch/1` drift (AUD-DOC-02); the `scene_contract_design.rs` relocation (with checklist items); the scratch-key entropy overclaim; the backup/roadmap stale-gate drift; the 109/109 closure qualification caveat; the W1–W12 portfolio (§8.5); cleanup phases C0–C5; editor stages D0–D3; roadmap R0–R6; seven owner decisions (§12).

**Dropped or compressed below recoverable resolution — recover each from the section cited:**

1. **07's entire W1–W11 workload portfolio** (spine-population-activity, entity-lod-scale, sustained-demand-recovery, behavior-witness-activation, locomotion-batch, persistence-lifecycle, instrumentation-overhead, render-cpu-derived-path, gpu-encounter-paired, allocation-residency-census, maximal-composition-soak). The delivered document adopted 10's W1–W12 silently; nothing records that two independent designs collided (see 4.3). → Part 3, subagent 07, §5.
2. **07's historical evidence tables**: the `263532f` persistence distributions (snapshot publication median 14.46 ms / p99 19.80 ms — exceeding the 16.667 ms 60 Hz reference; compaction 1.16 ms at 150 ticks; ~230,747 B per snapshot growth), the `ae6c6bf` rig-session numbers (frontier capture flat at 2.7–2.9 ms median; E8 preparation 0.0745→0.0257 ms; 1,920,000 bytes identical in the resident-static A/B), and the `318b7a9`→`d4c9806` maximal-composition run (16,157 presented frames, zero validation errors, worst audio callback 184.9 µs). Only the boundary statement ("older trees, including `263532f` and `df508da`, not this HEAD") survived. → Part 3, subagent 07, §8.
3. **07's proposed budgets** (§7.2–7.8: correctness gate, 60 Hz interactive frame budget, 5% screening threshold, simulation/backlog budget, allocation/residency budget, persistence budget, audio/instrumentation budget) — reduced to `[P]` proposal markers without the numbers. → Part 3, subagent 07, §7.
4. **06's G1–G6 per-class verification gates** — the exact cargo command sets per cleanup class (G1 dead-code removal through G6 module splits), replaced by the coarser §6.8 acceptance matrix. → Part 3, subagent 06, §4.
5. **09's qualification nuances**: `pp_b1_backup`'s 17 tests are "source-verified with recorded test success, not independently execution-verified"; the audio-NaN finding is "a real contained behavior/documentation mismatch, not merely stale prose"; M5 distribution remains gated on four named conditions; `undocumented_unsafe_blocks` totals from line-oriented scans "are not syntax-aware executable-block counts". → Part 3, subagent 09, §1–§6.
6. **10's missing-surfaces list and manifest protocol**: editor cold start, editor interactive latency, standalone audio timing benchmark, unified baseline runner/manifest — plus the full manifest schema and the "10 independent measured CPU processes per workload and 5 independent GPU runs" trial discipline. → Part 3, subagent 10, §1.6 and §3.
7. **The crate-dive depth of 01–05** (947 lines of final reports) — compressed into the delivered document's §3 architecture summary. → Part 2 in full.

Also note a **counting-method variance** the delivered document inherits silently: the main chat's own 04:09 report and subagent 08 used nonblank-line counts (spine.rs 16,015; crossing.rs 7,176), while subagents 05/06 and the delivered document use physical lines including blanks (spine.rs 16,539; crossing.rs 7,336). Same HEAD (`5c9d9d9`), different census. Neither is wrong; comparisons must pick one and say which.

## 4.2 Corroboration matrix — three independent audits, one tree

| Finding | GLM audit (`docs/GLMDec2Audit.md`) | Ergo wave | Verdict |
|---|---|---|---|
| Five doc-precision defects: audio_synth 4 ms→~10 ms; audio NaN contract; scene-retirement prose; deleted `corner_content.rs` pointer; scratch-key entropy overclaim | found, lead-verified | 09 independently verified all five; sharpened the NaN item to a contained behavior mismatch with propagation paths (`pan_gains`, `attenuation`, `pan_from_listener`); added the boundary note that scene replacement is still refused while resource families bind the live scene | confirmed twice, independently |
| `consequence-batch/1` prose drift | **not found by the GLM audit** — the anchors cited here originally (`pipeline.rs:2311,2377,2517,2863`) were the pipeline `expect()` sites, a conflation; the GLM audit's own §8 summary repeated the stale `/1` name *(row corrected 2026-12-03)* | main chat's own 04:09 report §4.4 (`pipeline.rs:17`) and 09 §2 (anchors `:17, :30, :1613, :2614, :2885`) | found twice within the Ergo wave — 09's anchor set subsumes the main chat's; the cleanup lane sweeps 09's five anchors, with `pipeline.rs:204` (the `/2` constant) as the reference point |
| Count-gate selftest negative control vacuous (checks doctored sum against frozen `931` while the live aggregate is `1008`) | found (P1), plus the sed-indentation failure mode (doctoring can silently no-op) and the 931→947→1008 re-pin history | 08 CI-01 found it independently, plus CI-02's stale diagnostics (Darwin 919 vs message 887; Windows 868 vs 860; comment 1937 vs variables 2033) | **doubly confirmed — the highest-confidence cleanup item**; both converge on the same durable fix: derive the control from the live aggregate |
| Renderer SAFETY-lint gap | found | 09 confirmed with the precise mechanism: `engine-renderer/Cargo.toml` has no `[lints]` table, so the workspace `undocumented_unsafe_blocks` config is never inherited, and `-D warnings` cannot enable an allow-by-default lint | confirmed, mechanism sharpened |
| No current-HEAD performance baseline; historical evidence not transferable to HEAD | found (risk register) | 07 (executive finding 1) and 10 (§2: tree mismatch, raw artifacts absent, IA-12's withdrawal of the 5k/20k entity-scale rows) | all three audits agree |
| Editor data model is the next architectural boundary | found (forward plan) | main chat 04:09 P1 → D0–D3 stages in the delivered document | agreed; two stage-numberings exist (D0–D3 vs the GLM plan's phases) |
| Large-module splits needed, by change reason not line count | found (cleanup-2: `audio.rs` 2,448 ln and `crossing.rs` 7,336 ln first) | 06 K07 and 08 §8 (`hub.rs` named the "strong application-orchestration candidate"; spine.rs explicitly highest-inspection-priority but not-first) | agreed on principle; first-split order differs (see 4.4) |

No verified finding is contradicted by any of the three audits. The differences are emphasis, anchors, and ordering — not fact.

## 4.3 The W-portfolio collision (silent supersession)

07 (optimizer, finished 15:39) designed W1–W11 around existing routes and GPU-tail closure. 10 (optimizer, finished 17:56) designed W1–W12 around missing harnesses and the Phase-1e 10k-active denominator. They never saw each other's output. The delivered document adopted 10's numbering without recording that 07's existed — the clearest single example of the information loss this archive repairs.

Union needed before any W-lane work:

- **Only in 07's portfolio:** entity-lod-scale, behavior-witness-activation, locomotion-batch, instrumentation-overhead (disabled/enabled A/B with fingerprint equality), gpu-encounter-paired (paired real-GPU A/B), render-cpu-derived-path.
- **Only in 10's portfolio:** spatial-scaling, history-retention-boundedness, audio-callback-input, editor-cold-interactive, and the 10k-active framing of the spine denominator (W2).
- **Roughly overlapping:** spine population/activity (07-W1 ≈ 10-W1/W2), sustained demand/recovery (07-W3 ≈ 10-W3), persistence lifecycle (07-W6 ≈ 10-W5), allocation census (07-W10 ≈ 10-W8), maximal composition (07-W11 ≈ 10-W6/W12).

Both agree on the ordering law: measurement first; no optimization claim without a current-HEAD denominator and equivalence gates; already-landed optimizations (spine bulk partition, witness index, combat broad phase, resident static geometry, scratch reuse) must not be re-attempted without a fresh profile.

## 4.4 What still needs an owner ruling (reconciliation pointers)

1. **Merge the decision registers.** The delivered document's §12 (seven decisions) and `GLMForwardPlanDec2.md` §11 (D-1..D-10) overlap but do not coincide. The durable fix is one ratified register.
2. **First-split order.** GLM plan: `audio.rs` (2,448 ln; interacts with the unresolved NEW-SHELL-3 two-audio-surface consolidation) and `crossing.rs` (7,336 ln) first. Ergo C4/08 §8: `hub.rs` (4,693 ln physical) named the strong candidate. The evidence supports either; the owner picks the sequence.
3. **The W-union** (4.3), and whether W2's 10k-active denominator lands before or after the editor D-stages.
4. **07's budget numbers** (dropped per 4.1 item 3) deserve explicit ratify-or-reject, since they would become acceptance gates.

## 4.5 Recommended next actions (compiler's view)

1. **cleanup-1 item #1 remains the selftest negative-control fix** — now doubly confirmed (GLM P1 = 08 CI-01) and extended with 08's CI-02 diagnostics repair in the same lane.
2. Ratify the merged decision register and the W-union; then 10's first execution slice (§6) is the correct first landing: measurement-only, optimization-free, marking unavailable routes rather than manufacturing values.
3. Keep `docs/dec2audit.md` as the repo-facing compression and this archive as its full-fidelity source of record. When cleanup lanes cite a finding, cite the subagent report here or the repo doc — not memory.

## 4.6 Fidelity limits of this archive

- Point-in-time snapshot (2026-12-03 13:52). The main chat has been idle since 20:47 on 12-02; if it resumes, re-run `tools/extract_ergo.py` to capture newer output.
- Reasoning traces and tool payloads are in `raw/`, not re-embedded here.
- The two afternoon optimizers (07, 10) designed their portfolios independently; neither is a reviewed consensus.
- Nothing in this archive was executed: every report is read-only source inspection at `5c9d9d9`. Test pins quoted are declared workflow expectations, not reproduced results (09 §4).
