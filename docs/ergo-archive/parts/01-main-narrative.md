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
