# PostRust — December 2026 technical audit, cleanup program, and forward roadmap

**Prepared:** 2026-12-02  
**Audited revision:** `5c9d9d9b79888f781086312e381df0a2813d94ce` (PR #140 merge)  
**Scope:** read-only source, architecture, evidence, cleanup, performance-program, and product-roadmap audit  
**Status:** proposed program; no source, test, CI, or historical-evidence change is authorized by this document

## 0. Reading rules

This document uses four labels deliberately:

- **[V] Verified at the audited revision.** Established by direct source inspection or a recorded repository query. Line anchors refer to this revision.
- **[R] Repository record.** A claim made by a maintained document, commit message, or campaign record. It is evidence about its recorded tree and environment, not automatically evidence about this revision.
- **[P] Proposal.** A recommended next step, budget, boundary, or acceptance gate. It is not implemented behavior.
- **[O] Owner gate.** A scope, product, dependency, distribution, hardware, or risk decision that a lane must not silently make.

Severity describes present engineering risk, not the size of the eventual remedy:

- **P0:** active data loss, security, or broad correctness emergency requiring work to stop.
- **P1:** truth, safety, or decision-quality defect that should be corrected before major expansion.
- **P2:** structural, contained behavioral, scalability, or verification debt that should be scheduled.
- **P3:** hygiene and clarity work that can follow the higher-value corrections.

The historical campaign names P1/P2/P3 are package labels, not automatically severity labels. Cleanup phase names in this document are likewise not defect severities.

---

## 1. Executive verdict

PostRust is no longer a small rendering experiment. At the audited revision it is a six-crate deterministic simulation, persistence, rendering, shell, animation, and editor stack with an unusually strong evidence culture: canonical save bytes, replay fingerprints, exact test-count gates, allocation witnesses, crash seams, bounded-input contracts, feature-isolated test facilities, and a growing editor product. [V]

The strongest asset is not any single subsystem. It is the combination of:

1. a deterministic, zero-external-dependency simulation core;
2. persistence that treats confirmation, recovery, durability, and uncertainty as distinct facts;
3. a renderer that has repeatedly used CPU oracles and byte-identical captures rather than visual assertion alone;
4. explicit feature boundaries between headless, local-only, and presentation builds;
5. a development law that requires measurement before performance claims. [V]

The present limiting factor is **integration truth and product shape**, not a demonstrated absence of engine features.

### Principal conclusions

1. **No unremediated P0 was established by this read-only audit.** This is not a proof that none exists. The full test matrix, physical-GPU sessions, power-loss testing, and fuzzing were not run for this document. [V]
2. **Documentation truth is P1.** Several current module headers describe superseded behavior. Two important examples are the persistence crate boundary and the `consequence-batch/1` description of a `/2` wire domain. The editor roadmap also retains a valuable-data gate whose cited defect has a current source fix and regression witness. [V]
3. **There is one confirmed contained audio robustness defect.** Public non-finite inputs can violate the “never a NaN” contracts in `pan_gains`, `attenuation`, and `pan_from_listener`. This is presentation-side robustness debt, not evidence of a deterministic wire or save defect. [V]
4. **The renderer’s `unsafe` containment is real, but its SAFETY-comment lint coverage is not.** `engine-renderer` does not inherit the workspace clippy lint table. Ordinary `-D warnings` does not enable a lint that was never enabled for that crate. [V]
5. **The count-gate selftest’s negative control is broken.** The positive heavy-group aggregate is 1,008, but the negative control tests a doctored sum against the obsolete value 931. It therefore no longer proves that a one-pin mutation is rejected; a failed/no-op doctoring operation can also pass. This is a P1 verification-control defect, not evidence that the current positive pin is wrong. [V]
6. **The editor is at the M5 portable-alpha preparation stage, not a validated general-purpose editor release.** The zero-argument hub, explicit `--stdin`, SQLite projects, one authored object with asset references, journal-backed undo, isolated play mode, and strict static-mesh glTF import are present. Clean-machine and physical-GPU distribution gates remain open. [V]
7. **The largest integration modules are P2 structural debt, not automatic split targets.** `spine.rs` is 16,539 physical lines, `crossing.rs` 7,336, `player.rs` 6,221, `app/hub.rs` 4,880, `persist_demo.rs` 4,085, and `app/gltf.rs` 3,790. Their size warrants ownership and change-reason maps; it does not justify a behavior-changing “cleanup” sweep. [V]
8. **There is no authoritative current-HEAD numerical performance baseline.** Historical measurements remain useful for methodology and hotspot selection, but they belong to older trees and environments. No current claim of superiority over Godot, Unity, Creation Engine, or Unreal is supportable yet. [V]
9. **The correct sequence is bounded cleanup, then a current-HEAD measurement denominator, then editor data-model correction, then feature expansion and measured optimization.** Reversing that order would amplify stale abstractions and make performance claims ambiguous. [P]

### Recommended owner decision

Authorize a **behavior-preserving cleanup and baseline program** with the following hard boundaries:

- no wire, domain-separator, fingerprint, save-byte, journal, migration, or public compatibility changes without a separately ratified migration;
- no test removal or weakening and no test-count repin to accommodate cleanup;
- no deletion of frozen historical evidence merely because it is old;
- no production optimization before its current-HEAD workload and equivalence oracle exist;
- no bundling of module moves, behavior fixes, branding, and feature work in one landing. [P][O]

---

## 2. Audit method and limitations

### 2.1 What was inspected

The audit covered:

- all six workspace manifests and the crate dependency/feature direction;
- the deterministic simulation, save, collision, player, audio, animation, persistence, recovery, renderer, shell, CLI, editor, and sample-alpha surfaces;
- the maintained editor roadmap, alpha packaging record, control plane, future scripting/dependency/physics direction, and relevant decision records;
- CI’s format, clippy, build, test-shard, heavy-shard, determinism, Vulkan, activation-isolation, and count-gate structure;
- current source against historical P1 backup/restore findings;
- the two concurrent untracked GLM documents as secondary leads, followed by direct source checks for the findings used here. [V]

Exact repository inventory queries at the audited revision produced:

| Surface | Tracked Rust files | Lines, including blanks |
|---|---:|---:|
| `engine-core` | 46 | 63,685 |
| `engine-persist` | 75 | 116,969 |
| `engine-renderer` | 54 | 62,834 |
| `engine-shell` | 12 | 5,749 |
| `engine-animation` | 2 | 4,778 |
| `engine-slice` | 157 | 158,705 |
| Two historical witness files under `docs/engineering-excellence/audits/full-95408c9/` | 2 | 66 |
| **Total tracked Rust** | **348** | **412,786** |

There were 476 tracked files in total. The only untracked files were `GLMDec2Audit.md` and `GLMForwardPlanDec2.md`; both are concurrent-session artifacts, are not committed authority, and must be preserved rather than overwritten. [V]

### 2.2 What was not established

This audit did **not**:

- rerun the full workspace, shard, ignored, crash, or platform test matrix;
- run formatting or clippy as a new verification result;
- execute a physical-GPU benchmark or editor walkthrough;
- test OS-crash or power-loss durability;
- certify the external `docs/nov29audit` register or its final 109/109 closure state from local evidence alone;
- produce a current-HEAD numerical performance baseline;
- authorize any implementation. [V]

Accordingly, “source-verified” below means the implementation and regression evidence are present in the tree. It does not mean the relevant test was independently executed for this audit.

---

## 3. Current architecture

### 3.1 Crate responsibilities and dependency direction

The workspace contains six crates. The intended direction remains acyclic: core below persistence/renderer/shell, animation as a pure evaluation core with renderer/application consumers, and `engine-slice` as the composition and product layer. [V]

| Crate | Current responsibility | Important boundary |
|---|---|---|
| `engine-core` | Clock, event spine, identities, dependencies, deterministic save primitives, collision, gameplay/simulation state, diagnostics, audio synthesis/mixing | No external normal dependencies; must not learn about persistence, rendering, SDL, or editor policy |
| `engine-animation` | Skeleton, clip, deterministic pose sampling, skinning oracle, pose serialization | Pure CPU evaluation; GPU packing stays renderer-side; currently depends on `bytemuck` at its byte boundary |
| `engine-persist` | Content-addressed objects, canonical mediums, local and SQLite providers, journals, commit pipeline, recovery, migration, checkpoints, reclamation, retention, residency ledgers | Uses core, never the reverse; SQLite is default-on but feature-removable; authoritative confirmation is distinct from a local append receipt |
| `engine-renderer` | Vulkan context/swapchain/submission, scene admission, materials, lighting, shadows, post, weather, wet surfaces, instancing/culling, resource lifetime, capture and GPU timing | Direct Vulkan backend; presentation only; contains the sole explicitly documented `unsafe` implementation island |
| `engine-shell` | SDL window/input/audio/lifecycle integration | Platform boundary around core; not a second simulation authority |
| `engine-slice` | Typed CLI, demos, integration, editor/hub/project/assets/play/import, backup/restore, benchmarks and replay composition | Composition happens here; this is also where product and workbench coupling currently concentrates |

This layering is worth preserving. The cleanup program must not “simplify” it by moving persistence into core, renderer types into authored data, or platform behavior into deterministic simulation. [P]

### 3.2 Feature configurations are architectural contracts

Three build shapes matter:

1. **Default/product:** `sqlite + presentation` for `engine-slice`; full editor, SDL, Vulkan, bundled SQLite.
2. **Headless with SQLite:** `--no-default-features --features sqlite`; simulation, persistence, replay, and editor data/model logic without SDL, Vulkan, or the shader build.
3. **Local-only and headless:** `--no-default-features`; no SQLite provider and no presentation provider, with typed refusals rather than silent downgrade. [V]

Test-only facilities are separately gated. `composite-test-fixture` and `crash-test-seams` must not leak into shipping artifacts. CI checks activation and crash-seam symbol isolation. These are correctness controls, not dead-code candidates. [V]

### 3.3 Determinism and evidence model

The engine’s determinism strategy is structural:

- dense, ordered identities and explicit event ordering;
- fixed-order arithmetic on byte-packed paths;
- canonical encodings and versioned domains;
- fingerprints and save goldens exercised twice in CI;
- differential oracles for optimized versus straightforward paths;
- allocation and work-count witnesses in addition to timing;
- crash/fault seams compiled only for their test configurations;
- physical GPU correctness checks separated from performance evidence. [V]

This is the correct foundation for the owner’s performance ambition. An optimization that changes authoritative bytes, replay results, query order, or failure semantics is not a faster version of the same engine; it is a different behavioral contract. [P]

### 3.4 Unsafe-code boundary

The workspace denies `unsafe_code`. `engine-renderer` repeats the deny at crate root and grants the sole module-level exception to `vulkan`, where Vulkan FFI requires it. The containment is explicit and should remain. [V]

There is a separate lint-configuration gap:

- `Cargo.toml:44-45` enables `clippy::undocumented_unsafe_blocks` at warn level, which becomes an error under CI’s `-D warnings`;
- the workspace comment correctly notes that the renderer is outside this table;
- `crates/engine-renderer/Cargo.toml` has no `[lints]` table or equivalent crate-local enablement;
- therefore ordinary workspace clippy does **not** prove that every renderer `unsafe` block has a correctly placed `SAFETY` comment. [V]

The remediation should enable that specific clippy lint for the renderer, inspect actual diagnostics, and preserve the existing Rust `unsafe_code` containment. It should not blindly inherit every workspace lint without reviewing the interaction. [P]

---

## 4. Current product state: M5 sample alpha

### 4.1 What exists

The current editor/product path includes:

- zero-argument launch into the project hub in SQLite + presentation builds;
- explicit `--stdin` for the historical workbench prompt;
- typed refusal for zero-argument headless builds, rather than a silent prompt fallback;
- `--app`, `--app new`, `--app open`, and `--app move` with flag-safe project-path handling and finite coordinates;
- a project directory backed by a SQLite campaign, a journal, and an `assets/` directory;
- one stable authored `SceneObject` with ID, name, translation, and canonically ordered asset references;
- content-addressed asset files; asset bytes do not inflate journal records;
- journal-backed undo/redo adaptation and project reopen;
- play/pause/single-tick/stop with a runtime instance derived from authored state and structurally isolated from it;
- a hand-rolled, fail-closed glTF/GLB/JSON/base64 static-mesh subset importer;
- a generated sample mesh/project path and a portable-directory assembly record. [V]

The importer is deliberately a subset, not a general glTF implementation: one static mesh/primitive/material path, TRIANGLES, supported float attributes and index widths, tightly packed views, base64 data URI or BIN storage, typed refusals, and admission into the renderer’s indexed scene tier. Unsupported input must remain a typed refusal rather than a best-effort scene guess. [V]

### 4.2 What does not yet exist

The current `SceneObject` is not a general authored scene document. It is one object plus asset references. The following should not be implied by the M5 label:

- a multi-object scene graph or general component model;
- arbitrary glTF scenes, animation/skin import, or broad material support;
- a scripting host;
- general rigid-body physics;
- a distributed, clean-machine-validated installer/release;
- project relocation/rebinding for a generated location-bound sample;
- current-HEAD competitive performance evidence. [V]

The animation crate and renderer already contain substantial skeletal/skinning machinery. The missing product step is an authored import/workflow path that consumes it, not “animation from scratch.” [V]

### 4.3 Distribution remains gated

`ALPHA-PORTABLE.md` prepares a self-contained portable directory, not an installer. The shipped recipe has no pre-generated sample project. The generator remains opt-in fixed-path tooling because its write-once journal-root binding records the absolute creation location; relocation refuses with `journal-root/location-mismatch`. [V]

Distribution remains closed pending:

1. the owner’s clean-Windows-machine walkthrough;
2. headless deterministic checks on the alpha tree;
3. physical-GPU validation of both semaphore-replacement failure branches;
4. the owner’s distribution ruling. [V]

### 4.4 The important architectural seam

The editor currently composes authored data through the campaign/journal machinery. That was an effective way to reach the first durable edit, but it should not become the permanent domain model by accident.

The target separation is:

| Concern | Owns | Must not own |
|---|---|---|
| Authored project/document | Stable object IDs, names, transforms, asset references, schema version, deterministic ordering | Runtime tick state, GPU handles, local window preferences |
| Project store | Durable revisions, recovery, locking, asset identity, migrations | Widget state or simulation policy |
| Runtime play instance | Derived collision/player/world state, tick, transient gameplay state | Authority to mutate authored data |
| Editor session | Selection, active tool, dirty state, undo cursor, modal workflow | Canonical persistence semantics |
| Preferences | Per-user/per-machine settings | Project identity or authored content |
| Renderer scene | Admitted render representation and GPU residency | Authored-document authority |

This separation is the prerequisite for multiple objects, reusable assets, scripting, deterministic debugging, and sane editor performance measurement. [P]

---

## 5. Findings register

## 5.1 P1 — documentation and contract truth

### AUD-DOC-01 — `engine-persist` understates its actual boundary

`crates/engine-persist/src/lib.rs:27-31` says the five-state gameplay `CommitPipeline`, T1 encounter journals, NPC/region codecs, compaction/retention, and related surfaces do not live in the crate. The same file exports `pipeline`, `encounter`, `rotation`, `residency`, reclamation, and many related modules at `:63-109`, with public re-exports beginning at `:132`. [V]

**Risk:** new contributors and agents are taught an incorrect architecture by the crate’s front door. This is more consequential here than ordinary stale prose because the repository explicitly treats agents and documentation as part of the control plane. [V]

**Remedy:** rewrite the header around the current crate boundary: canonical storage and provider selection; journal and confirmation; recovery/migration; retention/reclamation; explicit non-goals such as gameplay policy, networking, renderer, and editor UI. Preserve the historical provenance link rather than deleting it. [P]

### AUD-DOC-02 — `consequence-batch/1` prose describes a `/2` implementation

`crates/engine-persist/src/pipeline.rs:204` defines `CONSEQUENCE_BATCH_DOMAIN` as `sektor7/engine-persist/consequence-batch/2`, and the adjacent schema value is 2. The module header still describes `/1` at `:17` and `:30`; additional stale references occur at `:1613`, `:2614`, and `:2885`. `engine-slice/src/crossing.rs:3321` correctly names `/2`. [V]

**Risk:** confirmation and recovery are high-consequence logic. A maintainer must be able to trust the domain/version description when diagnosing compatibility or migration behavior. [V]

**Remedy:** correct the prose to `/2` while retaining any genuinely historical explanation of the `/1` migration. Do not change the constant or encoded bytes as part of a comment landing. Add a lightweight source-contract check only if it can distinguish live identifiers from historical notes without brittle line matching. [P]

### AUD-DOC-03 — CLI front-door documentation is stale

`crates/engine-slice/src/lib.rs:3-7` still calls the interactive stdin prompt the no-mode fallback. The actual parser at `main.rs:534-570` selects the hub with no mode in presentation + SQLite builds and makes `--stdin` explicit. The root `README.md:114-120` lists headless entry points but also omits the zero-argument hub/typed-refusal contract. [V]

**Remedy:** update the library, binary-facing, and root contributor descriptions together. State all three branches: no arguments → hub in presentation + SQLite builds; no arguments → typed refusal in headless builds; `--stdin` → the explicit workbench prompt. Preserve `--app` as the explicit hub route and `--help` as the complete mode inventory. [P]

### AUD-DOC-04 — additional confirmed stale/overbroad source contracts

| Anchor | Current truth | Required correction |
|---|---|---|
| `engine-core/src/audio_synth.rs:94` versus `:74-78` | Function prose says a 4 ms attack; the constant implements divisor 100, approximately 10 ms at 48 kHz | State the implemented attack law; retain the rig-walk rationale |
| `engine-renderer/src/scene_description.rs:2260-2270` | Says generation retirement awaits a follow-up; `renderer.rs:1131-1226` and `:1321-1406` implement admission, publication, and fence-gated retirement | Describe the landed lifetime protocol and its remaining family-specific replacement refusals |
| `engine-renderer/src/proc_texture.rs:116-119`, `scene_description.rs:11-22`, and `engine-slice/src/corner_scene.rs:11` | Present the deleted `corner_content.rs` migration shim as a current navigational path | Preserve the useful migration history but point each statement at its surviving current module |
| `engine-persist/src/ancestry_accounting.rs:809-829` | Calls two `RandomState` finishes “two independent OS-seeded hasher states”; current std uses thread-local cached key material plus per-state counter variation | Describe the actual construction without claiming independent OS entropy draws; do not imply a demonstrated practical forgery |
| `engine-renderer/src/glyph_atlas.rs:14-23` and `:124-134` | Calls Vulkan upload “stubbed for the implementer” and describes atlas integration as future work; real upload/sampler/descriptor setup and atlas consumption are live | Replace scaffold/future-tense language with the current CPU-atlas/Vulkan-ownership and equivalence invariants |
| `engine-animation/src/lib.rs:6-12,378-387`, `engine-renderer/src/animation.rs:271-275`, and `engine-renderer/Cargo.toml:21-25` | Still describe renderer `animation` as the compatibility shim re-exporting the pure core | State the post-E-S3/E-S4 truth: `engine-animation` is canonical, renderer owns GPU packing and internal aliases, and selected stable paths are root re-exports |

These are confirmed source-truth findings, not a claim that the list is exhaustive. [V]

### AUD-DOC-05 — editor roadmap retains a closed safety gate and a drifted anchor

`docs/EDITOR-ROADMAP.md:91` keeps the valuable-data gate open based on the missing-source/journal-lock alias. Current `backup.rs:857-874` validates a read-only source and chain before acquiring the journal lock, and `pp_b1_backup.rs:423-480` carries the regression. `WORKLOG-SOL.md:286-306` records 17/17 and closure of that roadmap witness. [V]

The roadmap’s restore link to `backup.rs#L1355` is also stale: `restore_backup` now begins near `backup.rs:1407`, with bound-root authorization at `:1420-1434`. [V]

**Remedy:** update the gate to distinguish “source/test closure present” from “independently rerun on this revision.” Do not convert source-verified closure into a new claim of power-loss durability or valuable-data approval without the owner’s required evidence. [P]

### AUD-DOC-06 — additional stale integration prose

The cleanup inventory also confirmed:

- `engine-slice/tests/composite_final.rs:10-13` says the file runs without `composite-test-fixture` and contains no activation calls, while it calls `test_enable_composite_publication()` repeatedly;
- `engine-renderer/src/populated_meshes.rs:202-210` describes a compatibility export that no longer exists at that path;
- `engine-slice/src/encounter_demo.rs:5-41` describes implemented arsenal, wave, and rotated-cover mechanisms as future integration;
- `engine-slice/src/app/scene/assets.rs:153-158` calls the import flow a future consumer although production consumers now exist;
- `engine-slice/src/combat_demo.rs:1980-1998` blurs the single-adversary presentation path and the separate wave-capable encounter path. [V]

**Remedy:** correct current-state prose in place; preserve historical provenance separately. Do not use comment edits as cover for behavior edits. [P]

### AUD-DOC-07 — maintained control-plane and registry status contradict landed history

`docs/engineering-excellence/README.md:36-44` still presents the campaign “at the na15 landing,” with 31 of 33 P3 findings complete, SHELL-03/na17 in flight, and DOCS-09 pending. The repository contains the later na17 merge `3f76940` (PR #112) and DOCS-09 merge `0bb0780` (PR #121); the same README also carries newer front-door information, making the old snapshot internally ambiguous rather than merely historical. [V]

`docs/engineering-excellence/AGENTS.md:74` says E-S3 and E-S4 remain future work and that the renderer still carries the public compatibility shim. Current ancestry and source contradict that: `fcecedd` integrated E-S3/shim deletion, `915e09c` integrated E-S4 and declared A06 complete, `NEXT-STEPS.md:100-104` records both, and `engine-renderer/src/animation.rs` is now the GPU-packing layer with internal aliases rather than the deleted public shim. The registry also retains multiple historical `RUNNING` rows and names the deleted `refactor/engineering-excellence` checkout as current. [V]

**Remedy:** give the control plane one dated current-status snapshot and move the na15 state into explicitly historical context. Correct the A06 row by erratum with the two landing SHAs; do not rewrite every event-time row indiscriminately. Mark the registry as historical/event-time state with closure annotations and a pointer to the current control plane. The separate `109/109` nov29audit closure remains a repository record until its register branch and final run evidence are available locally; it should not be silently converted into a new locally certified count. [P]

### AUD-DOC-08 — deep links can pass the docs gate while pointing at the wrong symbol

`scripts/ci-docs-gate.sh` proves local-link existence and line-anchor bounds, not semantic identity. Confirmed examples include `docs/ENGINE-REVIEW-2026-11-29.md:13` linking `backup.rs#L390` while `copy_file_synced` is now at `:397`, `docs/ENGINE-REVIEW-2026-11-29.md:39` linking `player.rs#L2369` while `presentation_state` is at `:2286`, and `docs/ENGINE-REVIEW-2026-11-29.md:51` linking `frame.rs#L2939` while the present-out-of-date path is at `:3229-3240`. The roadmap’s restore anchor has the same problem. [V]

**Remedy:** place the symbol name beside each repaired deep link, label the links as current-tree navigation in the historical review, and preserve the original commit-pinned permalinks for provenance. Add a sampled or manifest-based semantic anchor check if it can be kept deterministic; do not pretend the existing line-count gate proves semantic correctness. The confirmed repair set is listed in Appendix B. [P]

## 5.2 P1/P2 — verification and safety controls

### AUD-SAFE-01 — renderer SAFETY-comment lint is not enabled

See §3.4. This is P1 control-plane truthfulness: CI must not be cited as proving a lint it does not enable. The actual unsafe containment remains valuable and source-visible. [V]

### AUD-CI-01 — the heavy-sum negative control cannot prove its own teeth

`scripts/ci-count-gate-selftest.sh:511-513` correctly checks the current declared heavy aggregate of 1,008 passed / 69 ignored / 93 result lines. The negative control at `:549-565` doctors one group pin, sums the groups again, and checks only whether the result equals 931. With the current aggregate at 1,008, a normally doctored sum is 1,009, so the `else` branch reports success; a no-op doctoring operation leaving 1,008 would also report success. The control therefore does not demonstrate that the accepted-aggregate predicate rejects a one-pin mutation. [V]

The same script also has stale maintenance text: Darwin diagnostics at `:352-361` mention old pins 887/860 while checking 919/868, and the aggregate commentary at `:261-274` mixes the historical 1,937 value with current 2,033/2/48 variables. [V]

**Remedy:** in a dedicated selftest-repair landing, derive the original sum and accepted predicate, apply a known one-pin mutation, assert the mutated sum differs by exactly one, and assert the same predicate rejects it. Add a no-op-doctoring fixture that must fail the control. Prefer variables/interpolation over hardcoded diagnostic values. Keep the partition negative control, which protects a distinct property, and keep the docs gate separate from the count-gate selftest. [P]

**Exit evidence:** `bash scripts/ci-count-gate-selftest.sh` passes, and deliberate mutation/no-op fixtures prove both the positive and negative controls can bite. This does not establish that the current positive pin is wrong; it establishes that the selftest’s proof of rejection is defective. [P]

### AUD-SAFE-02 — backup/restore historical P1s are source/test-closed

Direct inspection found the current implementations for the historical backup/restore defects:

- read-only source validation precedes journal-lock acquisition;
- restore refuses existing destinations and claims both outputs with `create_new`, preserving payloads on alias/second-claim failure;
- bare filenames resolve the empty parent to `.`;
- publication syncs the output directory and, on Unix, its parent. [V]

The 17-test backup battery includes alias, missing-source, unrelated-database, payload-preservation, and recovery cases. These tests were not rerun for this audit, and physical power-loss durability remains a separate evidence class. The roadmap should therefore say **source/test-closed; exact-HEAD execution and owner valuable-data decision still required**, not “unfixed,” and not “unconditionally safe.” [V][P]

## 5.3 P2 — contained behavioral defect

### AUD-AUD-01 — public non-finite audio inputs can produce NaN

The contracts in `engine-core/src/audio_mix.rs` promise guarded answers that never produce NaN. The implementation does not establish that for non-finite inputs:

- `pan_gains(NaN)` propagates NaN through `clamp`, the float-to-index conversion, both interpolation guards, and the lerp (`:140-157`);
- `attenuation` with NaN distance reaches a NaN denominator/result (`:172-184`);
- `pan_from_listener` can form `inf - inf`, infinite projections, or `inf/inf`, yielding NaN (`:201-222`). [V]

This is contained to presentation/audio behavior; no fingerprint or persistence failure was established. It nevertheless contradicts public contracts and can poison a mix or expose invalid PCM conversion behavior downstream. [V]

**Remedy:** define an explicit deterministic non-finite policy for each public function, add direct NaN/±infinity tests and listener-path tests, then verify all finite known-answer and digest pins remain unchanged. A comment-only narrowing to “finite inputs” is acceptable only if every production caller validates finiteness and that boundary is itself tested. [P]

## 5.4 P2 — dead and superseded implementation surface

### AUD-DEAD-01 — a large unused copy of audit-authentication logic

`engine-persist/src/sqlite/reclaim_exec.rs:659-765` contains `authenticate_audit_tx_unused` under `#[allow(dead_code)]`. The active path is the small `authenticate_audit_tx` wrapper at `:645-657`, delegating to `authenticate_audit_on`. [V]

This is the strongest deletion candidate: it is private, explicitly named unused, and duplicates security-sensitive authentication logic that can drift away from the active implementation. Delete only the unused function and its suppression after confirming no references; do not touch the live authentication path in the same landing. [P]

### AUD-DEAD-02 — retained-but-unread archive path state

`engine-persist/src/migrate.rs:706-710` stores `ArchiveSeal.path` with a diagnostics rationale, populates it at `:746-753`, and never reads it; only the sealed `head` participates in the completed-migration report. [V]

This is low-risk dead state, but the comment claims an intended diagnostic role. Either remove the field and initializer or add a real diagnostic consumer with a test. Do not weaken archive seal validation, which correctly uses bounded `MIGRATED` decoding rather than name matching alone. [P]

### AUD-DEAD-03 — suppression/configuration cleanup candidates

- `reclaim/discovery.rs:1294-1305` uses `cfg_attr(not(test), allow(dead_code))` for `discover_keyed_set`; production uses `discover_keyed_set_via`. A `#[cfg(test)]` wrapper is a candidate after all targets/features are checked.
- `app/scene/assets.rs:158` blankets the now-consumed `Project` asset impl in `#[allow(dead_code)]`. Remove or narrow it using compiler output across default, headless + SQLite, and local-only configurations; do not delete the used methods. [V][P]

### AUD-DEAD-04 — a design record is compiled as a private production module

`engine-renderer/src/scene_contract_design.rs` is a 145-line design record rather than executable implementation, but `engine-renderer/src/lib.rs:67` includes it as `mod scene_contract_design`. Live comments in `scene_description.rs`, `renderer.rs`, and `vulkan/pipelines.rs` still navigate through that module name. [V]

**C2 event-time annotation (`4572362`, PR #147).** The relocation is complete on that lane: `docs/engineering-excellence/designs/CA-14-scene-contract.md` carries the original 8,014 bytes byte-identically plus a marked provenance section; `mod scene_contract_design` is removed; `cargo check -p engine-renderer` passes. The old path above is retained as the audited-event citation.

**Remedy:** relocate the record verbatim to the maintained design/archive area with its original path, source SHA, and links to the implemented scene-contract types; remove the private module declaration; repair source and documentation navigation. Compiler checking establishes that the module had no executable consumers. This is a provenance-preserving relocation, not deletion of design history. [P]

### Explicit non-candidates for deletion

The following must be retained unless a separate ratified design says otherwise:

- wire/domain strings and legacy compatibility readers;
- crash-test seams and composite test activation barriers;
- test-common blanket allowances and platform-gated allowances;
- loader-lifetime fields such as Vulkan `entry` and audio `stream` whose ownership matters even when never read;
- explicitly reserved lifecycle/resource variants with design meaning;
- frozen audits, recovery notes, measured count provenance, and supersession records. [V]

## 5.5 P2 — integration hotspots and ownership

The following sizes are physical lines **including blank lines**, measured at the audited revision. Nonblank-only counts are smaller (`spine.rs` 16,015; `crossing.rs` 7,176, for example) and must not be mixed into the same census.

**Census-of-record annotation (dec2 C1, event-time).** This table preserves the audited revision's physical-count source census. `dec2consolidated.md` §2.4 is the convention-named re-measure and census of record; its S-01 correction now carries the complete 19-row union. The GLM §15 variance records (`docs/GLMDec2Audit.md:60`, `:217-218`, `:822-823`; `docs/GLMForwardPlanDec2.md:126`, `:133`) remain historical evidence of the mixed-convention discrepancy, not competing current censuses. C5's later whole-tree snapshot at `90e5026` is 349 tracked Rust files / 413,654 physical lines; the earlier 348 / 412,786 snapshot remains event-time history.

| File | Physical lines | Assessment |
|---|---:|---|
| `engine-core/src/spine.rs` | 16,539 | Deterministic scheduler/admission/dependency core plus substantial tests; split last, behind pure-move and byte-identity proof |
| `engine-slice/src/crossing.rs` | 7,336 | Session/save/recovery/reclamation orchestration; high-value boundary candidate after ownership mapping |
| `engine-core/src/player.rs` | 6,221 | Character/controller/input/collision integration; split by stable query, movement, and presentation-facing contracts |
| `engine-slice/src/app/hub.rs` | 4,880 | Hub, project screens, import flow, play controls, and view coordination; best early editor decomposition candidate |
| `engine-slice/src/persist_demo.rs` | 4,085 | Durable demo composition; separate product-independent lifecycle from demo presentation |
| `engine-slice/src/app/gltf.rs` | 3,790 | Container parsing, JSON/base64, schema validation, admission, renderer mapping, tests; natural change-reason seams |
| `engine-slice/src/encounter_demo.rs` | 2,880 | Scenario and presentation integration; clarify scope before splitting |
| `engine-slice/src/main.rs` | 2,690 | Typed CLI and dispatch; keep one parse authority even if parsers move |
| `engine-persist/src/pipeline.rs` | 5,942 | High-consequence confirmation/retention logic; split only with differential and recovery evidence |
| `engine-persist/src/ancestry_accounting.rs` | 5,848 | Reclamation accounting with explicit trust limitations; preserve its evidence vocabulary |

Size is not itself a defect. The defect risk is **unclear ownership and multiple reasons to change one file**. A split is justified when it isolates a stable contract, reduces the writer set, and preserves public paths and behavior. [V][P]

## 5.6 P2 — evidence and product risks

### AUD-EVID-01 — no current-HEAD performance denominator

Existing benchmark routes are extensive but dispersed, and several important historical rows describe older trees or different work from their labels. The 5k/20k entity-scale rows were explicitly withdrawn as continuously active-population evidence. Perf-sweep RSS is Linux-only, migration residency uses Linux `VmHWM`, and lavapipe/CI rendering is correctness evidence rather than physical-GPU performance evidence. [V][R]

### AUD-PROD-01 — alpha portability is prepared, not released

The location binding is a known product constraint, not a reason to rewrite persistence. The shipped no-sample-project recipe avoids the common relocation failure. First-run authoring at the installed path is the appropriate post-alpha direction unless the owner explicitly authorizes a rebinding protocol. [V][P]

### AUD-CTRL-01 — control-plane status can drift behind main

Beyond the campaign/A06 contradictions in AUD-DOC-07, the control plane records the 2026-12-01 M5 importer pin snapshot at `docs/engineering-excellence/README.md:47-83`, while current main includes later sample, importer-bounds, and front-door/VCRuntime landings. CI literals are the executable truth at this revision; historical README prose must be updated by a measured reconciliation, not by copying old values forward. Appendix C records the declared pin literals without representing them as tests run for this audit. [V]

The separate `docs/engineering-excellence/AGENTS.md` session registry still presents historical `RUNNING` rows and a deleted integration branch. It should be marked as a frozen/event-time registry and pointed at the current control plane, not rewritten as though those sessions were current. Its line census at `README.md:120-121` is also explicitly pre-campaign at `1d4ecc9`; it must remain a labeled historical baseline or be replaced with a documented current production/test/comment census. [V]

## 5.7 P3 — hygiene

- CI contains valuable executable gates mixed with very long historical measurement narratives. Preserve commands, expectations, decomposition controls, and provenance; externalize only historical prose into a dated archive with resolving links.
- Live Vulkan/window/HUD/core branding still contains `Sektor7`. Product-facing PostRust branding can be cleaned without changing any `sektor7/...` wire domain or the CLI negative regression.
- Do not spend early cleanup effort on cosmetic test-window titles, line-count reduction for its own sake, or historical file deletion. [V][P]

---

## 6. Repository cleanup program

## 6.1 Non-negotiable cleanup law

Every cleanup landing inherits the repository’s engineering priorities. In particular:

1. **One concern per landing.** Documentation, dead-code removal, pure module moves, lint configuration, and behavior fixes are separate changes.
2. **One writer per file per lane.** Shared files are integrated by the owner/seat, not concurrently rewritten.
3. **No test weakening.** A count change is a stop condition requiring explanation and measured actuals, never a convenience repin.
4. **No wire changes by cleanup.** Domain strings, canonical ordering, fingerprints, save bytes, journal identity, migration behavior, and public compatibility paths remain fixed.
5. **Pure moves are proved.** Use token/structural comparison, focused diff review, stable re-exports, and the relevant equivalence batteries.
6. **History is preserved.** Archive or banner stale material; do not erase evidence.
7. **Formatting and clippy are separate gates.** Both must pass on the touched configurations.
8. **Every landing records command, exit status, tree SHA, and count/pin effects.** [P]

## 6.2 Phase C0 — establish the cleanup baseline

**Purpose:** make every subsequent cleanup measurable and reversible. [P]

Deliverables:

- record the exact base SHA, toolchain, features, OS, and clean/dirty state;
- repair AUD-CI-01 before relying on the count-gate selftest as a negative-control witness;
- run and archive the standard format/clippy/build/test gates appropriate to the lane;
- capture per-binary test counts, not only aggregate counts;
- record fingerprint/save double-run outputs;
- save the Rust file/line census and module ownership map, stating whether blank lines are included;
- identify compiler-confirmed dead code and suppression coverage instead of relying on textual search alone;
- register unrelated defects rather than drive-by fixing them. [P]

**Exit:** a reproducible baseline manifest exists; no baseline number is borrowed from an older tree; mutation and no-op-doctoring fixtures prove the selftest’s controls can bite. [P]

## 6.3 Phase C1 — correct current-truth documentation

Scope:

- AUD-DOC-01 through AUD-DOC-08, including every source contract in AUD-DOC-04;
- control-plane “current versus historical” banners and A06 errata;
- the root contributor front-door contract;
- broken/drifted semantic anchors in maintained entry documents. [P]

Order:

1. persistence boundary and batch-domain prose;
2. CLI front-door prose in source and root README;
3. safety/backup roadmap status;
4. renderer lifetime/shim/atlas/animation prose;
5. audio and asset/encounter/composite headers;
6. control-plane/A06 status and deep-anchor repair;
7. pin/census reconciliation after all measured landings. [P]

**Exit:** maintained docs distinguish current truth, historical records, and open gates; local documentation links resolve; semantic spot-checks reach the named symbols; no production behavior or test count moves. The docs gate and count-gate selftest remain separate controls. [P]

## 6.4 Phase C2 — remove confirmed dead surface

Scope:

- delete `authenticate_audit_tx_unused` only;
- resolve `ArchiveSeal.path` by removal or a tested diagnostic use;
- relocate `scene_contract_design.rs` verbatim to the design/archive area, remove its private module declaration, and repair all links in a separate documentation/move landing;
  - **C2 event-time annotation (`4572362`, PR #147):** completed on that lane as recorded at AUD-DEAD-04 above; this old-path scope line is preserved as the plan of record.
- address narrowly compiler-confirmed dead private functions/fields found during C0;
- do not combine this with reclamation, migration, or retention behavior changes. [P]

**Exit:** clippy/tests pass, public API and serialized forms are unchanged, fingerprints/save bytes are unchanged, no count moves, and the relocated design record remains byte-identical with explicit source-SHA provenance. [P]

## 6.5 Phase C3 — narrow feature and lint suppressions

Scope:

- enable `clippy::undocumented_unsafe_blocks` specifically for `engine-renderer`, then remediate actual diagnostics;
- test `discover_keyed_set` as `#[cfg(test)]` if all targets permit;
- remove or narrow the asset-store blanket `allow(dead_code)` based on all three feature configurations;
- preserve intentional test-common and platform allowances. [P]

Required configurations for `engine-slice`:

```text
cargo check -p engine-slice
cargo check -p engine-slice --no-default-features --features sqlite
cargo check -p engine-slice --no-default-features
cargo clippy -p engine-slice --all-targets -- -D warnings
cargo clippy -p engine-slice --all-targets --no-default-features --features sqlite -- -D warnings
cargo clippy -p engine-slice --all-targets --no-default-features -- -D warnings
```

**Exit:** the narrowest warning-free suppression remains in every configuration; renderer SAFETY coverage is real and CI-enforced; test-only symbols remain absent from production artifacts. [P]

## 6.6 Phase C4 — split integration modules by change reason

This phase is deliberately after C1–C3. Documentation and dead-surface removal first makes the real boundaries visible. [P]

### First candidate: `app/hub.rs`

Proposed ownership seams, subject to a source-level dependency map:

- hub/application state and screen transitions;
- project open/create/recent/preferences coordination;
- import modal state and import orchestration;
- play-session controls;
- viewport/outliner/inspector composition;
- view-model construction. [P]

`app.rs` should remain the single composition point for project lifecycle; splitting must not create competing writers for `Project` or the journal. Stable public/internal re-exports should keep call sites and tests intact during the pure-move landing. [P]

### Second candidate: `crossing.rs`

Map and separate:

- session opening/binding;
- recovery/frontier derivation;
- journal/pipeline orchestration;
- checkpoint/rotation/reclamation coordination;
- editor-facing lifecycle facade. [P]

Do not merge this with changes to reclamation policy, prior-batch trust, deletion-prefix behavior, or recovery semantics. Those are high-consequence protocol decisions, not cleanup. [P]

### Third candidate: `app/gltf.rs`

Natural pure-Rust seams are:

- GLB/container framing;
- JSON and base64 readers;
- schema/bounds validation;
- admitted-mesh construction;
- `SceneProgram` mapping;
- test fixtures/oracles. [P]

Keep one public import entry and one typed error vocabulary. The parser’s fail-closed ordering and allocation bounds are part of its security/robustness contract. [P]

### Later candidates

`player.rs`, `persist_demo.rs`, `pipeline.rs`, `ancestry_accounting.rs`, and `spine.rs` require more evidence and narrower ownership maps. `spine.rs` should be last: its deterministic scheduler is core product value, not merely a large file. [P]

**Exit for every split:** token/structural pure-move evidence; stable exports; all feature configurations compile; per-binary test counts unchanged; fingerprint/save pins unchanged; relevant render captures or recovery differentials unchanged. [P]

## 6.7 Phase C5 — control-plane and presentation hygiene

- Add a prominent “frozen historical/event-time registry” banner to `engineering-excellence/AGENTS.md`, direct current readers to the control plane, and add the A06 E-S3/E-S4 erratum with `fcecedd`/`915e09c`.
- Replace the control plane’s na15 current-state snapshot with a dated current snapshot, preserving the old state as history.
- Move long CI count narratives to a dated archive only after commands/assertions are mechanically shown unchanged. The primary comment-extraction envelopes are workflow lines 1306–2235, 3070–4194, and 4202–4533; these are **not deletion ranges** and contain live steps/shell logic.
- Preserve archived comment text verbatim with source SHA, original line ranges, run/commit IDs, and a mapping to current steps. Prove the executable/non-comment projection and every current pin unchanged.
- Reconcile the control-plane pin snapshot from the actual workflow and exact-head runs.
- Clean product-facing `Sektor7` labels to PostRust while preserving all protocol domains and negative CLI assertions.
- Keep `docs/dec2audit.md` outside the maintained entry-document gate until the owner decides to adopt it; then add it deliberately with link/CI coverage. [P]

## 6.8 Cleanup acceptance matrix

| Class | Minimum gates | Must remain unchanged |
|---|---|---|
| Comments/docs | Docs link gate; affected contract tests where useful | All behavior, counts, pins, bytes |
| Private dead code | fmt, clippy, owning crate tests, affected integration batteries | Public API, serialized forms, fingerprints, save bytes, counts |
| Feature/lint suppression | Every supported feature shape; production symbol-isolation checks | Test activation isolation and runtime behavior |
| Pure module split | fmt, clippy, full shard tests, pure-move proof, stable exports | Per-binary counts, public behavior, determinism/render/recovery evidence |
| CI control-script repair | Count-gate selftest, mutation and no-op-doctoring fixtures, docs gate | Current positive pins and partition controls |
| CI prose externalization | Count-gate selftest, docs gate, full matrix, executable-projection diff | Executable YAML/shell commands and assertions |
| Branding | CLI corpus, affected window/render tests, selftests | Wire domains, protocol strings, fingerprints |

No cleanup landing may claim a performance improvement merely because code became smaller. [P]

---

## 7. Editor/persistence data-model correction

Cleanup alone will not create a general editor. The next architectural increment should separate authored state from the campaign/session machinery while preserving the current project format and recovery guarantees. [P]

## 7.1 Stage D0 — write the contract before the migration

Specify:

- the authored document schema and canonical ordering;
- stable object identity allocation and reuse rules;
- asset-reference ownership and garbage/retention policy;
- project-versus-document-versus-runtime-versus-preference boundaries;
- migration and refusal behavior for unknown schema versions;
- the exact old-byte compatibility and new-byte determinism requirements;
- save interruption, recovery, undo, redo, and conflict semantics;
- maximum object/name/asset counts and bounded decode behavior. [P]

This is an owner-ratified architecture decision because it defines the future project file contract. [O]

## 7.2 Stage D1 — introduce a deterministic authored document

A likely shape is a versioned `SceneDocument` containing a canonically ordered object collection and asset table, rather than overloading `SceneObject`. `BTreeMap` or an equivalently explicit fixed-order structure is a candidate; the decision must follow the wire/determinism requirements, not container fashion. [P]

Requirements:

- old `postrust/editor-scene/1` content remains decodable;
- assetless old content remains byte-identical where the compatibility promise requires it;
- a new domain/version is introduced only with an explicit migration and golden fixtures;
- object iteration, ID allocation, duplicate handling, and failure behavior are deterministic;
- the decoder refuses noncanonical order, unknown versions, excessive counts, non-finite transforms, and trailing bytes;
- the runtime never receives mutable access to the authored document. [P]

## 7.3 Stage D2 — put project operations behind one application service

The editor should call one project/application boundary for:

- create/open/close;
- load/save authored document;
- register/read/verify asset;
- apply a validated edit operation;
- undo/redo;
- derive a play instance;
- recover from interruption;
- report durability/confirmation honestly. [P]

`hub.rs`, CLI commands, and tests should all consume that boundary rather than each composing journal and campaign details. This reduces the integration hotspot and gives W11 a stable editor-latency workload. [P]

## 7.4 Stage D3 — migrate product features onto the document

Only after D1/D2:

- multiple objects and stable selection/outliner identity;
- generalized transform/inspector operations;
- reusable asset instances versus asset definitions;
- richer scene/component data;
- first-run sample-project bootstrap at the installed path;
- scripting/behavior attachment;
- deterministic project-revision bug reports and timeline tooling. [P]

Each step needs an old-project migration fixture, a failed-migration non-destructive test, save/reopen equivalence, and undo/recovery evidence. [P]

---

## 8. Current-HEAD performance program

## 8.1 Objective and claim discipline

“Most optimized” must mean **measured superiority on named workloads under matched conditions**, not a general impression and not a single average FPS number. [P]

The claim hierarchy is:

1. correctness and determinism preserved;
2. requested work verifiably performed;
3. current-HEAD raw baseline captured;
4. controlled candidate comparison with a measured noise floor;
5. tail, memory, allocation, and recovery behavior reported;
6. regression gate established;
7. only then a scoped performance claim. [P]

A result is inconclusive when it is within noise, when actual work differs, when a platform route is unavailable, or when raw evidence is missing. [P]

## 8.2 Existing measurement assets and gaps

There are no Criterion or `benches/` harnesses. Measurement is distributed across CLI benchmark modes, ignored test batteries, allocation-census tests, residency witnesses, and determinism oracles. Useful existing routes include:

- `--benchmark-persistence`, `--benchmark-instrumentation`, `--benchmark-entity-scale`, `--benchmark-locomotion`, `--benchmark-behavior`;
- `--benchmark-ripple-visibility`, `--benchmark-sustained-load`, `--benchmark-perf-sweep <cell>`;
- `--benchmark-render`, `--benchmark-encounter`, `--sustained-load-full-matrix`, `--sustained-load-capacity-envelope`;
- `sim_determinism`, `sustained_load`, `s6_soak`, `s6_burst`, `history_retention`;
- `spine_allocations`, `spatial_query_allocations`, `spine_queued_transition_allocations`;
- renderer release, `census_*`, `render_*`, resource-growth, and capture-publication batteries;
- `p2_migration_residency`, shell audio/host-allocation/soak tests;
- fingerprint and save selftests. [V]

Missing surfaces are a unified baseline manifest/runner, cold editor startup, editor input-to-present latency, and a standalone audio callback timing benchmark. Those require new harnesses rather than inference from adjacent tests. [V]

## 8.3 Historical evidence boundary

Historical E-8 and campaign records are valuable, but:

- they name older trees, including `263532f` and `df508da`, not this HEAD;
- some raw artifacts are no longer present;
- the 5k/20k entity-scale labels were withdrawn as active-work descriptions;
- Linux `/proc` residency and physical-rig GPU results are platform-specific;
- CI/lavapipe establishes correctness, not physical GPU speed;
- subsequent source, shader, feature, and workload changes can alter both cost and digests. [V][R]

No historical number should be used as the denominator for a current optimization claim. Reuse the methodology, not the number. [P]

## 8.4 Required baseline manifest

Every baseline or candidate run must capture:

- full tree SHA and dirty state, executable hash where practical;
- exact command, working directory, environment, exit status, raw stdout/stderr;
- OS/build, CPU, GPU, driver, RAM, power mode;
- toolchain, compiler flags, Cargo profile and features;
- scene/content/seed, resolution, present/VSync policy, quality settings;
- requested and actual logical work, active/resident/visual population;
- warm-up and measured sample counts, raw samples, min/median/p95/p99/max;
- percentile estimator and timer resolution;
- allocation/reallocation counts and bytes, RSS/VRAM/VmHWM where supported;
- before/after fingerprints, save digests, capture comparisons, and failure/recovery results. [P]

Cold and steady-state runs are separate. Baseline and candidate run under matched conditions, preferably interleaved with order reversal. Averages alone are insufficient; p99 and max matter for frame and save hitches. Component medians must not be added to fabricate an end-to-end median. [P]

## 8.5 Named workloads W1–W12

| ID | Named workload | Primary question | Existing route family | Required equivalence/output |
|---|---|---|---|---|
| W1 | `spine-small-typical` | Cost of idle, small, ordinary active, and local-transition simulation as unrelated population grows | Entity scale, spine/spatial allocation tests, `sim_determinism` | Double-run and baseline/candidate fingerprints, executions, per-tick distributions, allocation tuples, scaling slope |
| W2 | `spine-10k-active` | Sustainable cost with 10,000 genuinely active NPCs, not merely admitted identities | Scale-capable sustained-load codec, perf-sweep cells, a thin wrapper only if needed | Actual active chains/executions, tick p50/p95/p99/max, backlog, budget exhaustion, memory, final digest |
| W3 | `overload-stall-recovery` | Behavior below, at, and beyond budget through burst, stall, and drain | Sustained-load matrix, behavior stall section, `queued-*` cells, irregular driver | Offered/completed demand, backlog slope, conservation, recovery ticks, worst pending/retained obligations |
| W4 | `spatial-scaling` | Build/update/query scaling and small-set versus indexed crossover | Spatial allocation tests, spatial/combat/perception batteries, `collide-*` cells | Exact ordered results versus linear/reference oracle, candidate counts, allocations, per-size slopes |
| W5 | `persistence-roundtrip-60hz` | Save/load/publication latency while a 60 Hz workload is active | Persistence benchmark, durable demo, PP-B2/B3/B4, a paired integrated runner | Save bytes/digest, recovery/frontier/confirmation equivalence, phase latencies, p99/max, bytes copied/read/written |
| W6 | `populated-corner-frame` | Physical-rig end-to-end frame latency and pacing for the maximal current composition | Populated/maximal corner route, `RouteSeries`, ignored rig batteries, real soak | Captures/ink, validation, CPU/GPU timings, frame tails, draw/upload counts, VRAM/RSS/audio/backlog |
| W7 | `render-scaling-residency` | Scaling and lifetime costs for static/skinned/dirty/visible populations and effects | VRAM/attach/repack/composition census, resource growth, sparse/instanced/render batteries | Captures versus reference path, retirement safety, upload/draw counts, pass times, steady/peak residency |
| W8 | `allocation-census` | Hot-path allocation/reallocation and structural churn | Core allocation tests, host allocator, composition/repack/animation/audio gates | Allocation count/bytes/native-GPU allocations, cold versus warm, digests/captures/save pins |
| W9 | `history-retention-boundedness` | Bounded resident memory without deleting canonical authority/history | History retention, sustained load, compaction/reclamation, migration residency | Logical versus resident records, VmHWM/RSS, recovery latency, save/replay/checkpoint equivalence |
| W10 | `audio-callback-input` | Real callback/input timing, lock hold, bursts, saturation, and unavailable-device behavior | Shell audio/input/host-allocation tests plus a new release timing harness | Trigger ordering/fixed-tick outcomes, callback distributions, drops/deferrals, voice counts, allocations |
| W11 | `editor-cold-interactive` | Cold startup, first usable frame, project open, edit/save, input-to-present | New launcher around the real app/hub/sample route and existing CLI tests | Executable size, startup phases, RSS/VRAM, input-present distributions, save latency, project/save equivalence |
| W12 | `integrated-soak-determinism` | Composition of optimizations over time, transitions, recovery, and backpressure | Real/synthetic soak, `s6_soak`, `s6_burst`, shell soak, fingerprint/save double runs, E10 parity | Checkpoint streams, fresh-process recovery, resource growth, frame/tick tails, allocation stability, replay/save/capture equivalence |

W10 and W11 need new measurement harnesses. W2 needs a workload that proves actual active work. W6/W7 physical-GPU claims belong on the owner rig. W5’s local and SQLite providers must be reported separately. W3 must distinguish sustainable progress from a short bounded backlog that merely delays failure. [P]

## 8.6 Optimization order

1. **Baseline/oracle layer.** Implement the manifest and W1–W12 runners around existing routes; add only missing W10/W11 and required active-work wrappers.
2. **Measurement corrections.** Fix codecs, actual-work counters, unsupported-platform reporting, and cold/steady separation. These are not speedups.
3. **Low-risk redundant-work elimination.** Scratch reuse, avoided copies/decodes/repacks, diagnostic fast paths, bounded lock scope, static reuse, invariant caching.
4. **Algorithmic/index improvements.** Scheduler/local-transition indexing, spatial structures, persistence read/restage reduction, retention indexes, render culling/submission. Land one mechanism at a time behind a differential oracle.
5. **Renderer/resource topology.** Bindless/descriptor strategy, GPU-driven culling, resource topology, retirement/upload scheduling, after W6/W7 exist.
6. **Startup/editor tuning.** Optimize only measured W11 hotspots, then re-run W5/W6/W10/W12 to catch shifted work.
7. **Tail qualification and enforcement.** Serial A/B/A runs, order reversal, repeated sessions, larger samples, raw artifacts, and stable CI gates for work counts/allocations; timing thresholds only where noise-qualified. [P]

## 8.7 Competitive scorecard

PostRust should publish comparisons only on equivalent content and settings, with the competitor version/build/hardware recorded. The initial scorecard is:

| Dimension | Evidence |
|---|---|
| Simulation tick latency and scaling | W1–W4 p50/p95/p99/max, actual work, slope versus population/history |
| Frame latency and pacing | W6/W7 CPU/GPU/frame distributions, dropped/late work, present policy |
| Save and recovery | W5 phase and end-to-end p99/max, recovery time, durability tier, failure semantics |
| Memory and residency | W7–W9 allocation counts, bytes, RSS/VRAM/VmHWM, boundedness over history |
| Startup and editor responsiveness | W11 executable size, cold/warm startup, first usable frame, input-to-present, save latency |
| Determinism/reproducibility | Fingerprint/save/replay/capture identity across runs, processes, and supported platforms |
| Footprint/dependency surface | Binary size, direct/transitive dependencies, build time, runtime/system requirements |
| Reliability | Crash/fault recovery, validation errors, long-soak stability, resource-lifetime witnesses |

A win is scoped: “PostRust wins W6 p99 frame time on this named scene/rig at this revision.” It is not “PostRust is faster than Unity.” Broad claims require a suite of scoped wins and equivalent workload semantics. [P]

---

## 9. Forward development roadmap

## 9.1 Stage R0 — ratify scope and preserve the baseline

Owner decisions:

- approve the cleanup boundaries and module-split order;
- approve the baseline/rig cadence and which workloads are mandatory before optimization;
- approve the authored-document migration as the next editor architecture step;
- keep alpha distribution closed until its stated gates pass;
- preserve the untracked GLM documents as concurrent analysis, not committed authority. [O]

**Exit:** an execution brief names files, owners, gates, and explicit non-goals. [P]

## 9.2 Stage R1 — bounded cleanup and evidence repair

Execute C0–C5 in small landings:

1. current-truth documentation;
2. dead private surface;
3. renderer SAFETY lint and feature-suppression cleanup;
4. hub/crossing/glTF pure-move splits after ownership maps;
5. historical registry/CI prose and branding hygiene. [P]

In parallel, build the baseline manifest and run current-HEAD CPU baselines. No production optimization is required in this stage. [P]

**Exit:** no known false current-state header in the audited set; dead duplicate authentication code removed; renderer SAFETY lint enforced; baseline artifacts exist for all locally supported W1–W12 routes; unavailable routes are explicitly marked rather than assigned zero/fabricated values. [P]

## 9.3 Stage R2 — complete the editor data-model foundation

Execute D0–D3 through the first multi-object milestone:

- ratified versioned scene-document contract;
- old-project decode/migration fixtures;
- one project/application service;
- multiple objects, stable identity, deterministic ordering;
- selection/outliner/inspector operations over the same edit path;
- asset definitions/instances separated sufficiently for reuse;
- isolated play and journal undo preserved;
- project-revision replay/bug-report fixture. [P]

**Exit:** create two projects, author multiple objects/assets, save/quit/reopen, undo across restart, play without authored mutation, and recover the last acknowledged state after injected save interruption. Run the same scenario headlessly and through the real CLI. [P]

## 9.4 Stage R3 — close the M5 distribution gate

- complete the clean-Windows walkthrough on the exact release tree;
- run the headless replay/sample/generator checks;
- witness both semaphore-replacement branches on the physical GPU;
- record the four-entry portable directory and clean-machine behavior;
- keep the shipped recipe free of a location-bound pre-generated project;
- implement first-run sample authoring only after the distribution gate, unless the owner changes the sequence. [P]

**Exit:** the owner can make an evidence-backed distribution decision. Until then, describe M5 as prepared, not released. [O]

## 9.5 Stage R4 — gameplay foundation, driven by one real interaction

Use the reference project to derive the behavior contract rather than designing a speculative universal API.

1. **Rust-native behavior seam:** express one real interaction in Rust and replay it headlessly.
2. **Skinning/content path:** consume the existing R8/skeletal tier through a bounded glTF skin/animation import subset with CPU-oracle equivalence.
3. **Owned deterministic physics v0:** start with the existing collision/character controller and one concrete rigid-body/gameplay requirement; fixed-order, cross-platform fixtures are mandatory.
4. **Deterministic debugging:** capture project revision, scripted input, tick fingerprints, and failure/repro metadata. [P]

Scripting hosts follow the ratified ladder. Rhai or WASM should not be added before the Rust-native behavior contract is stable and replay coverage can police the host boundary. A new scripting or physics dependency remains an owner decision. [O]

**Exit:** the reference game interaction is authored, played, replayed, saved, recovered, and reproduced on another supported host without relying on editor-only state. [P]

## 9.6 Stage R5 — measured renderer and simulation scale

Select optimizations from W1–W12, not from fashion:

- eliminate measured allocation and redundant-work hotspots;
- improve local-transition/scheduler scaling if W1/W2 show a real slope;
- extend spatial/index structures only where W4 proves benefit;
- reduce persistence reads/copies/restaging with W5 recovery equivalence;
- advance GPU-driven culling, descriptor/resource topology, upload scheduling, and static reuse with W6/W7 capture/lifetime evidence;
- optimize editor startup and input latency from W11, then repeat the integrated soak. [P]

**Exit:** each landed optimization has a raw current-HEAD denominator, a scoped improvement beyond noise, unchanged authoritative results, and a regression gate. [P]

## 9.7 Stage R6 — product breadth and platform expansion

After the reference game and editor loop are stable:

- broader asset/material/animation support;
- reusable prefabs/components and project templates;
- richer deterministic debugging/timeline scrubbing;
- additional scripting hosts justified by real authors and replay coverage;
- platform-specific distribution investigations;
- dependency elimination only through isolated, measured landings;
- collaboration/multi-process features only after the single-writer project model is explicit. [P]

This stage should be pulled by demonstrated project requirements, not by a checklist of incumbent-engine features. [P]

---

## 10. Risk register

| Risk | Consequence | Control |
|---|---|---|
| Cleanup changes wire or recovery behavior | Broken saves, fingerprints, migrations, or trust boundaries | Separate behavior-preserving landings; byte/differential gates; explicit migration only by owner decision |
| Splitting `spine.rs` or persistence first | High review cost and subtle ordering regressions | Start with editor/product seams; pure moves only; core last |
| Performance claims reuse historical numbers | False denominator and misdirected optimization | Current-HEAD manifest and raw artifacts for every claim |
| Nominal population differs from actual work | Misleading scale claims | W1/W2 actual-work counters and codec review |
| GPU correctness evidence is treated as GPU speed | Invalid platform/competitive claims | Rig-only performance labels; CI/lavapipe correctness only |
| Editor remains coupled to campaign/journal internals | Multi-object/scripting/debugging become brittle | D0–D3 document/application boundary before feature breadth |
| Documentation drift continues during rapid landings | Agents and maintainers implement against false contracts | C1 plus per-landing doc-truth review and control-plane reconciliation |
| Renderer unsafe exception expands without lint coverage | Review burden and undocumented invariants | Enable specific clippy lint; preserve one-module unsafe containment |
| Test-count gates become ceremony | Counts move without understanding | Per-binary decomposition, stop on unexplained movement, pins only from measured actuals |
| Selftest negative controls go stale | CI claims rejection teeth it no longer proves | Mutation plus no-op-doctoring fixtures; derive diagnostics and accepted predicates from current pins |
| Alpha is treated as released | Users encounter location/GPU/setup failures | Keep distribution owner-gated until walkthrough and semaphore evidence |
| Dependency growth undermines portability | Larger build/runtime surface and determinism risk | Owner approval, isolated measurements, hand-roll only where reasonable and safe |
| Historical records are deleted as “stale” | Loss of rationale and reproducibility | Banners/archives/permalinks, never erasure |
| Audio non-finite path is ignored because it is presentation-only | Mixer NaN and platform-dependent downstream behavior | Explicit finite policy and direct non-finite tests before broader audio work |

---

## 11. Immediate execution checklist

The first implementation wave should be small enough to review and strong enough to change the project’s trajectory. [P]

### Wave 1 — truth and controls

- [ ] Repair the heavy-sum negative control and stale diagnostics in `ci-count-gate-selftest.sh`; prove mutation and no-op fixtures.
- [ ] Correct `engine-persist` crate-boundary prose.
- [ ] Correct all live `consequence-batch/1` descriptions to the actual `/2` contract while preserving history.
- [ ] Correct the CLI no-mode description in source and the root README.
- [ ] Correct every stale source contract in AUD-DOC-04.
- [ ] Reconcile the editor roadmap’s backup/restore gate and drifted anchor.
- [ ] Reconcile the na15 control-plane snapshot and the A06/E-S3/E-S4 registry row with landed history.
- [ ] Repair the confirmed semantic deep-anchor set without altering commit-pinned historical links.
- [ ] Enable renderer `undocumented_unsafe_blocks`; capture actual diagnostics before remediation.
- [ ] Add non-finite audio regressions and choose the deterministic policy; keep this behavior fix separate from comment landings.

### Wave 2 — dead surface and suppressions

- [ ] Delete `authenticate_audit_tx_unused` with persistence and rotation/maintenance gates.
- [ ] Resolve `ArchiveSeal.path`.
- [ ] Relocate `scene_contract_design.rs` verbatim and remove its private module declaration with link/compiler proof.
  - **C2 event-time annotation (`4572362`, PR #147):** completed on that lane (byte-identity + provenance + compiler proof at AUD-DEAD-04 above). The checkbox remains in its audit-time state; the annotation records the later event.
- [ ] Narrow `discover_keyed_set` and asset-store dead-code suppressions across all feature shapes.
- [ ] Preserve every test seam, compatibility reader, domain string, and lifetime-ownership field.

### Wave 3 — baseline denominator

- [ ] Add the baseline manifest/runner and raw-artifact convention.
- [ ] Run locally supported W1–W12 routes at the exact tree; mark unsupported routes honestly.
- [ ] Add the genuinely active W2 cell and missing W10/W11 harnesses.
- [ ] Capture fingerprint/save/replay/capture equivalence alongside every run.
- [ ] Schedule owner-rig W6/W7 and physical-GPU alpha gates.

### Wave 4 — structure and product

- [ ] Produce ownership/change-reason maps for hub, crossing, glTF, player, and persistence hotspots.
- [ ] Pure-move split `app/hub.rs` first, then the justified crossing/glTF seams.
- [ ] Ratify the versioned scene-document contract.
- [ ] Implement the project/application service and migrate the editor onto it.
- [ ] Demonstrate the multi-object deterministic authoring/recovery scenario before adding scripting or broad asset support.

---

## 12. Owner decisions requested

1. **Cleanup authorization:** approve C0–C5 as behavior-preserving, separately reviewed landings. [O]
2. **First split:** approve `app/hub.rs` as the first structural split, with `crossing.rs`/`gltf.rs` following only after ownership maps; keep `spine.rs` last. [O]
3. **Audio non-finite policy:** approve explicit deterministic fallback behavior for `pan_gains`, `attenuation`, and `pan_from_listener`, or require caller-side validation with a tested public-boundary policy. [O]
4. **Scene-document migration:** authorize the D0 design and the compatibility/migration contract before implementation. [O]
5. **Performance evidence cadence:** approve current-HEAD baseline capture and owner-rig sessions for W6/W7/W11 before optimization claims. [O]
6. **Alpha sequence:** keep distribution closed until the existing M5 gates pass; choose first-run sample authoring versus fixed-path tooling for the post-alpha sample experience. [O]
7. **Control-plane adoption:** decide whether this audit becomes a maintained entry document with docs-gate/CI coverage or remains a dated audit snapshot. [O]

---

## Appendix A — authoritative starting points

| Topic | Path |
|---|---|
| Engineering law | `AGENTS.md` |
| Current editor sequence | `docs/EDITOR-ROADMAP.md` |
| Control plane | `docs/engineering-excellence/README.md` |
| Portable alpha and distribution gates | `docs/engineering-excellence/ALPHA-PORTABLE.md` |
| Product direction | `docs/engineering-excellence/FUTURE-APP.md` |
| Scripting/dependencies/physics | `docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md` |
| CI executable gates and count pins | `.github/workflows/engine-ci.yml` |
| Typed CLI/front door | `crates/engine-slice/src/main.rs` |
| Project lifecycle | `crates/engine-slice/src/app.rs` |
| Authored scene/asset references | `crates/engine-slice/src/app/scene.rs` |
| Asset files | `crates/engine-slice/src/app/scene/assets.rs` |
| Play isolation | `crates/engine-slice/src/app/play.rs` |
| Editor hub | `crates/engine-slice/src/app/hub.rs` |
| Static-mesh import | `crates/engine-slice/src/app/gltf.rs` |
| Session/recovery crossing | `crates/engine-slice/src/crossing.rs` |
| Persistence boundary | `crates/engine-persist/src/lib.rs` |
| Commit/confirmation pipeline | `crates/engine-persist/src/pipeline.rs` |
| Renderer unsafe boundary | `crates/engine-renderer/src/lib.rs`, `crates/engine-renderer/src/vulkan.rs` |
| Backup/restore | `crates/engine-slice/src/backup.rs`, `crates/engine-slice/tests/pp_b1_backup.rs` |

## Appendix B — confirmed semantic-anchor repair set

These are current-tree navigation repairs identified by symbol inspection. In the dated review, the repaired links should be labeled as current-tree navigation; original commit permalinks remain the historical evidence. [V]

| Maintained document | Drifted target | Current symbol/region |
|---|---|---|
| `ENGINE-REVIEW-2026-11-29.md:13` | `backup.rs#L390`, `#L1384` | `copy_file_synced` at `backup.rs:397`; restore contract at `:1370-1407`, `restore_backup` at `:1407` |
| `ENGINE-REVIEW-2026-11-29.md:19` | `backup.rs#L850`, `sqlite.rs#L300` | Source-open region at `backup.rs:870-875`; `open_with` at `sqlite.rs:298` |
| `ENGINE-REVIEW-2026-11-29.md:25` | `backup.rs#L847`, `#L1521` | Directory-creation/sync region near `backup.rs:870`; `write_manifest` at `:1541`, `sync_manifest_directories` at `:1568` |
| `ENGINE-REVIEW-2026-11-29.md:31` | `backup.rs#L1488` | Destination sync at `:1499-1504`, using `containing_directory` at `:407` |
| `ENGINE-REVIEW-2026-11-29.md:39` | `player.rs#L2369` | `presentation_state` at `player.rs:2286` |
| `ENGINE-REVIEW-2026-11-29.md:45` | `player.rs#L2407` | Pitch guard at `player.rs:1628-1648` |
| `ENGINE-REVIEW-2026-11-29.md:51` | `frame.rs#L2939`, `garage_demo.rs#L196`, `corner_demo.rs#L1655` | Present-out-of-date handling at `vulkan/frame.rs:3229-3240`; retry callers at `garage_demo.rs:192` and `corner_demo.rs:1633` |
| `ENGINE-REVIEW-2026-11-29.md:57` | `frame.rs#L1689`, `#L1723`, `#L494` | Semaphore replacement at `vulkan/frame.rs:1805-1838`; teardown `destroy` at `:520-550` |
| `EDITOR-ROADMAP.md:94` | `backup.rs#L1355` | Restore contract at `backup.rs:1370-1407`, operation at `:1407` |

Do not churn the verified-correct anchors: `EDITOR-ROADMAP.md:50` reaches `recover_at` at `crossing.rs:3333`; `:65` reaches `input.rs:37`; and `scene_description.rs:544` is `pub struct SceneDescription`. Commit-pinned links in `INDEPENDENT-AUDIT-be910bf.md` are intentionally historical and are not part of this repair. [V]

## Appendix C — declared CI pins at the audited revision

These are workflow/script **declared expectations**, not test results reproduced by this read-only audit. They are preserved here so cleanup can prove they did not move accidentally. [V]

| Gate | Declared literal(s) |
|---|---|
| Renderer release | 398 passed / 9 result lines in the step; the control-plane summary records 398 / 0 / 9, while the step does not separately assert the ignored count |
| Tests-shard renderer | 398 / 0 / 9 |
| Tests-shard core | 713 / 2 / 25; Darwin 647 / 1 / 18 |
| Tests-shard persist | Linux 922 / 0 / 14; Darwin passed pin 919; other-platform passed pin 868 |
| Shard aggregate | 2,033 / 2 / 48 |
| Heavy g1 | 647 / 48 / 59 |
| Heavy g2 | 104 / 14 / 14 |
| Heavy g3 | 257 / 7 / 20 |
| Heavy aggregate | 1,008 / 69 / 93 |
| Heavy test-target census | 81 explicitly partitioned `--test` targets |
| Persist local-only exclusions | 154 Linux / 153 non-Linux over 12 result lines |

The authoritative literals are in `.github/workflows/engine-ci.yml` and `scripts/ci-count-gate-selftest.sh`. The broken negative control does not make the 1,008 positive literal wrong; it means the selftest’s claimed proof of mutation rejection must be repaired. [V]

## Appendix D — definition of done for the program

The cleanup/baseline/data-model program is complete only when:

- current-state documentation matches implementation and open gates are honestly named;
- the count-gate selftest’s positive and negative controls are both demonstrated to bite, with current diagnostics;
- renderer unsafe blocks have enforced, reviewed SAFETY documentation;
- the confirmed dead duplicate and dead state are removed without collateral behavior change;
- the scene-contract design record is preserved verbatim outside the compiled production module tree with source-SHA provenance;
- feature-specific suppressions are minimal and all supported configurations compile warning-free;
- integration modules have explicit ownership and justified change-reason boundaries;
- current-HEAD W1–W12 manifests and raw artifacts exist, with unavailable routes named;
- W2 proves actual active work and W10/W11 close the missing audio/editor measurement surfaces;
- every optimization has a scoped, reproducible before/after result and an equivalence oracle;
- the authored project document is versioned, deterministic, migratable, and independent of runtime/editor/GPU state;
- the multi-object editor scenario survives save, restart, undo, play isolation, and interruption recovery;
- alpha distribution is decided only after its clean-machine and physical-GPU gates;
- no test, fingerprint, save-byte, journal, domain, or historical-evidence guarantee has been weakened to make the program appear complete. [P]

**Bottom line:** PostRust already has the beginnings of a differentiated deterministic engine. The next advantage will come from making its truth surfaces and project model as disciplined as its best persistence and rendering work, then proving performance on named current-HEAD workloads. Cleanup is not a pause in development; done within these boundaries, it is the step that makes subsequent development faster, safer, and measurable.