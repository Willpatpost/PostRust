# dec2 C0 — completeness sweep and baseline manifest

**Status:** C0 EVIDENCE, staged on `ee/dec2-c0-baseline`; first landing sequenced
behind PR #142 (the dec2 docs set + CI paths entries) per the dispatch frame.
**Base:** `1aef8bbf54bd0e325ac53b24ed90b58ed23fec14` (= `origin/main` at C0 start;
PR #141 cleanup1 merged; PR CI 47198430165 + post-merge main CI 47200887551 both
20/20). The audited tree `5c9d9d9` and this base have byte-identical Rust trees
(PR #141 touched only `scripts/ci-count-gate-selftest.sh`), so source anchors and
the line census below are comparable.
**Register read:** `origin/docs/dec2audit` @ `85e7f243c8b07472098036d24d3e126294980956`
(`docs/dec2consolidated.md`, `docs/dec2rulings.md`, and the provenance set).
**Session:** dec2 execution session (ergo-hard @ odu/Ergo#high), campaign epoch 53.
**Worktree:** `/home/coder/PostRust-worktrees/dec2-c0` (LF worktree;
`git -c core.autocrlf=false -c core.eol=lf worktree add`). The integration checkout
`/home/coder/PostRust` is read-only for this campaign; every gate and measurement
runs in a lane worktree.

---

## Part A — register §7 completeness sweep (C0 act 1)

### A.1 Method

The register's completeness guarantee is that §7 cross-maps every item from all
three audits and all ten Ergo subagent reports. The sweep re-derived the source
item universe independently, then checked each item for a register home:

1. `docs/dec2audit.md` — every `AUD-*` heading (§5), the §5.5 hotspot census, §5.7
   hygiene, §6 C0–C5 + §6.8 acceptance matrix, §7 D0–D3, §8 W1–W12 + §8.6/§8.7,
   §9 R0–R6, §10 risk table, §11 waves, §12 decisions, Appendices B–D.
2. `docs/GLMDec2Audit.md` — the P1 session finding, §12 defects 1–5, §13 risk
   register 1–16, §15 record-vs-tree discrepancies, §17 capability inventory.
3. `docs/GLMForwardPlanDec2.md` — P0.1–P0.6, D-1..D-10, Phases 1–4, §7
   optimization definition, §9 plan risks, §10 immediate actions.
4. `docs/ergo-archive/reports/00`–`10` — every named item: 00 main-chat P1/P2
   recommendations; 01–05 crate-dive risk sections; 06 C01–C10, K01–K07, retain
   list, G1–G6; 07 W1–W11, §6 trial protocol, §7 budgets, §8 evidence, §9 order;
   08 CP-01..06, SC-01..06, AN-01, CI-01..05, FILE-01..03, DUP-01..03, §7
   allowances, §8 oversized modules; 09 verification findings + recommended
   actions; 10 W1–W12, missing surfaces, manifest protocol, first slice.
5. Mechanical checks: grep the register for every source item name; recompute the
   physical/nonblank line census at this worktree for the union of all three
   source censuses (the Rust tree is byte-identical to the audited `5c9d9d9`).

### A.2 Coverage confirmed

The following source-to-register mappings were each verified present and accurate
(no contradictions found; the register's own §7 rows are correct as far as they
go):

| Source universe | Register home | Result |
|---|---|---|
| AUD-DOC-01..08 (incl. AUD-DOC-04 rows 1–6) | F-04..F-17 | all mapped |
| AUD-SAFE-01, AUD-CI-01, AUD-SAFE-02, AUD-AUD-01 | F-03, F-01/F-02, F-14, F-08 | all mapped |
| AUD-DEAD-01..04 | F-18..F-21 | all mapped |
| AUD-EVID-01, AUD-PROD-01, AUD-CTRL-01 | F-22, F-35, F-16 | all mapped |
| AUD §5.5 (10 files), §5.7, §6 C0–C5/§6.8, §7, §8 W1–W12/§8.6, §9, §10 (14 risks), §11, §12 (7), App. B–D | §2.4, F-37..39, §3, R2, §4, §5, program/F rows, CD-01..07, F-17/C0/§5 | all mapped |
| GLM P1; §12 defects 1–5; §13 risks 2–16; §15 discrepancies; §17 | F-01; F-07..F-11; F-23..F-35 (risk 6 → F-03, 8 → F-08, 12 → F-35); F-36; R6 | all mapped |
| GLM plan P0.1–P0.6; D-1..D-10; Phases 1–4; §7/§9/§10 | C1–C5; CD-08/09/10/11/12/13/03/14/15/16; R3–R6; R5/claim law | all mapped |
| 00 main chat: doc drift, editor data model, durability/hardware claims, hotspots, strict importer, sample relocation, perf claims | F-04/05/06, R2, F-14/F-35/R3, §2.4, R4/R6, F-35/CD-06, F-22 | all mapped |
| 01 core risks (complexity, panic boundaries, history growth, caps, decode affordability, FP portability) | §2.4, F-26, W9, F-25/CD-15, F-24/CD-14, F-27 | all mapped |
| 02 persist risks 1,2,3,5,6 | F-33/R3, F-34, F-23/F-30/F-32, F-04/F-05, F-33 | all mapped |
| 03 renderer risks 1–6 | R5/R6/W6/W7, F-09 (replacement-refusal boundary), F-22/CD-05 | all mapped |
| 04 shell/animation (dual audio surface; 64-vs-11 joints) | F-28/C4, F-29/R4-1b | all mapped |
| 05 slice risks 1–6 | §2.4, R2, W9/R2, R2-D2, C0/CI, F-35/F-38/R6 | all mapped |
| 06 C01–C10, K01–K07, retain list, G1–G6 | F-18/19/15/12/16/37/38, F-20, F-38, F-37/F-16, F-19, F-15, §2.4, §2.3, §3 | all mapped |
| 07 W1–W11, §6 protocol, §7 budgets, §8 evidence, §9 order | §4 folds, §4, CD-18, F-22, §4/R5 | all mapped |
| 08 CP-01..06, SC-01..06, AN-01, CI-01..05, FILE-01/02, DUP-01..03 (preservation), §7 allowances | F-16/F-06, F-13/10/12/20/18/21, F-17, F-01/F-02, F-01 wording, F-37, C0/C5, §2.3 retain | all mapped |
| 09 five defects, backup/restore, unsafe gap, CI pins, editor/CLI/M5, actions 1–5 | F-07..F-11, F-14, F-03, C0, F-06/F-35/R3, C1/F-03/C0/R3 (§0 caveat for 109/109) | all mapped |
| 10 W1–W12, missing surfaces, manifest protocol, first slice | §4, §4 harnesses, §4, C0/§4 | all mapped |

The register's F-36 discrepancy rows (m2c passthroughs 3→4, shader 21/9→23/11/91,
pipeline `expect` 3→4) were re-verified against GLM §15 and are complete.
The §2.4 census values for its 12 rows were recomputed at this worktree and match
the register exactly under the physical/nonblank convention (e.g. `spine.rs`
16,539/16,015; `vulkan/frame.rs` 4,666/4,557).

### A.3 Findings — items without a register home

These are **register-completeness findings**, not code defects and not factual
contradictions. They are routed to C5/F-36 (register corrections) or folded into
the named lane; none is a drive-by fix.

| ID | Source item | Finding | Disposition / recommendation |
|---|---|---|---|
| S-01 | GLM §13.1 + 08 §8 vs register §2.4 | The "merged census"/"census of record" is the AUD §5.5 list plus `vulkan/frame.rs` and `audio.rs`, **not the union** of the three source censuses. Seven source-listed files have no §2.4 row: `scene_description.rs` 4,603/4,467, `submission.rs` 4,031/3,984, `npc_memory.rs` 3,240/2,993, `journal.rs` 5,759/5,477, `recovery_classification.rs` 8,072/7,847, `ancestry_witness.rs` 7,533/7,340, `local/exclusion_tests.rs` 9,251/9,161 (physical/nonblank, measured at this tree). `npc_memory` is already a C4 seam via GLM P0.5; the other six have no structural home. | C5/F-36 register correction: add the rows with convention-named counts, or record explicit "considered, not carried" dispositions. C4 stays change-reason-driven; no split is implied. |
| S-02 | 08 FILE-03 | `docs/engineering-excellence/DECISION-R9-cascade-for-retirement.md` has zero inbound references in maintained docs at this tree (re-verified by grep); DECISION-M4 also lacks a maintained index link. No register row. | Fold into C5/F-16: add decision-index links or a provenance-preserving archive; never delete. |
| S-03 | 00 main chat, P2 "Separate the product from the diagnostic harness" | Thin product binary + separate diagnostics/developer binary over shared libraries has no register row (R2-D2 is a service boundary, not binary separation). | Add to R2/R6 as an owner-visible roadmap candidate; not cleanup, no action before R2. |
| S-04 | 00 main chat, P2 "Narrow the persistence public surface" | Supported-facade vs expert/diagnostic API tiers + per-tier compatibility expectations has no explicit row; F-04 (boundary prose) and F-34 (dark modules) are adjacent, not identical. | Fold into C1/F-04 acceptance: the rewritten boundary must state API-tier compatibility expectations; escalate to a register row if more is intended. |
| S-05 | 00 main chat, P1 doc-drift recommendation | A small documentation/domain-consistency check for critical protocol literals (prose vs constants) has no register row; C1 fixes prose and F-37 externalizes CI prose, but neither adds the check. | C1/C5 candidate: a separate tested lane if adopted; not bundled with comment fixes. |
| S-06 | 08 DUP-01 | Legacy overlay builders are preserved by the retain list, but the recommended "document/rename as oracle/reference surfaces" clarity action has no row. | Optional C1 doc-truth row: verify current comments at C1; land a fix or an "explicitly checked and found sound" row. |
| S-07 | 02 persist risk 4 | Quarantine/evidence growth needs an external evidence-retention policy; W9 (boundedness) and R3 (ops docs) are adjacent, no row names the policy. | Note for W9/R3 operational docs; not cleanup. |

**Sweep verdict.** Every AUD-* item, every GLM defect/risk/decision/phase, and
every named subagent finding has a register home **except** S-01..S-07, all of
which are documentation/register/roadmap-level dispositions. No source-verified
code defect is left unmapped. "No items left" therefore holds for the executable
campaign once S-01..S-07 are recorded as register corrections (C5/F-36) or folded
into their named lanes; this sweep is the evidence for that claim, not the
consolidation's say-so.

---

## Part B — baseline manifest

### B.1 Environment and tree

| Field | Value |
|---|---|
| Base SHA | `1aef8bbf54bd0e325ac53b24ed90b58ed23fec14` (clean worktree, branch `ee/dec2-c0-baseline`; measurement base for every gate below) |
| Landing-branch sync | Lane branch merges `origin/main` before every landing per the standing rule: at C0 close, `0a807390af02b5e67836f042277ecf05eeb088ef` = merge of `164f9dd848bc48759d0ecadb75a5a06a22ca1418` (PR #143, workflow glob fix) on top of `dacde49` (PR #142, dec2 docs set + CI paths entries). Both advances are docs/one-workflow-line only, file-disjoint from every measured source file; measured results at 1aef8bb are therefore current for this tree. |
| rustc | `1.99.1 (58cf8f9c3 2026-10-13)`, host `x86_64-unknown-linux-gnu`, LLVM 23.1.1 |
| cargo | `1.99.1 (5f94df478 2026-08-27)` |
| OS | Ubuntu 24.04.2 LTS, kernel `6.8.0-90-generic` x86_64 |
| CPU / RAM | Intel Xeon Gold 5220 @ 2.20 GHz, 144 logical CPUs; 754 GiB RAM, swap 0 used |
| Toolchain pin | `rust-toolchain.toml` → 1.99.1 (components cargo/clippy/rustfmt) |
| Features | workspace default features unless a command says otherwise; CI shard feature forms reproduced exactly |
| Worktree state | clean at every gate below; no `target/` existed at C0 start (cold build) |

Raw environment capture: `/tmp/opencode/dec2-c0/env.txt`.

### B.2 Standard gates

| Gate | Exact command | Exit | Evidence |
|---|---|---:|---|
| format | `cargo fmt --all -- --check` | 0 | `/tmp/opencode/dec2-c0/fmt.log` (empty) |
| clippy | `cargo clippy --workspace --all-targets -- -D warnings` | 0 | `/tmp/opencode/dec2-c0/clippy-workspace.log` (cold build, 52.98 s) |
| count-gate selftest | `bash scripts/ci-count-gate-selftest.sh` | 0 | `/tmp/opencode/dec2-c0/selftest.log` (all cases green; mutation + no-op controls bite) |
| docs gate (G4) | `bash scripts/ci-docs-gate.sh` | 0 | `/tmp/opencode/dec2-c0/final-docsgate.log` |

The three required landing gates were re-run on the synced landing tree (branch
tip carrying `dacde49` + `164f9dd`): `cargo fmt --all -- --check` 0,
`cargo clippy --workspace --all-targets -- -D warnings` 0 (separate commands),
`bash scripts/ci-count-gate-selftest.sh` 0, plus `bash scripts/ci-docs-gate.sh`
0 (`/tmp/opencode/dec2-c0/final-*.log`). They are separate chained gates, not one
combined command.

### B.3 Test shards (Linux CI forms; per-binary counts)

_Filled from the shard runs; declared CI pins are quoted only for comparison and
are not treated as reproduced results until the local run completes._

| Shard command | Exit | Measured aggregate (passed/ignored/result lines) | Declared pin (Linux) | Match |
|---|---:|---|---|---|
| `cargo test -p engine-core -p engine-animation -p engine-shell` | 0 | 713 / 2 / 25 | 713 / 2 / 25 | exact |
| `cargo test -p engine-persist --features engine-persist/composite-test-fixture` | 0 | 922 / 0 / 14 | 922 / 0 / 14 | exact |
| `cargo test -p engine-renderer` | 0 | 398 / 0 / 9 | 398 / 0 / 9 | exact |
| **shard sum** | — | **2,033 / 2 / 48** | 2,033 / 2 / 48 | exact |
| `cargo test -p engine-slice --test pp_b1_backup` | 0 | 17 / 0 / 1 | 17/0/1 (execution-verifies F-14) | exact |

Per-binary result lines (all `failed=0`):

- **core shard** — engine-animation lib 48/0; engine-core lib 467/1; determinism 2/0;
  lanes 10/0; lod 12/0; player_interpolation 12/0; save_corruption 21/0;
  save_roundtrip 13/0; spatial_query_allocations 1/0; spine_allocations 1/0;
  spine_bookkeeping 3/0; spine_contracts 15/0; spine_history 12/0;
  spine_queued_transition_allocations 1/0; spine_staged_class_operations 9/0;
  suspension 20/0; engine-shell lib 40/0; audio 1/0; input_dispatch 18/0;
  lifecycle 2/0; soak 0/1; window_state 5/0; doc-tests 0/0/0.
- **persist shard** — lib 801/0; admission_model 19/0; b3_matrix 13/0;
  b3_process 4/0; composite_append 6/0; composite_manifest 17/0;
  composite_reader 17/0; dark_reachability 11/0; journal_process 5/0;
  p2_migration_residency 2/0; pp_b3_membership 4/0; process 12/0;
  retirement_model 10/0; doc-tests 1/0.
- **renderer shard** — lib 316/0; capture_publication_witness 13/0;
  color_contract 17/0; indexed_culling_witness 11/0; population_identity 4/0;
  population_sparse 15/0; resource_growth_witness 11/0; scene_replacement 11/0;
  doc-tests 0/0.

Raw logs: `/tmp/opencode/dec2-c0/tests-shard-core.log`,
`tests-shard-persist.log`, `tests-shard-renderer.log`, `pp_b1_backup.log`.

**Heavy groups** (engine-slice `crash-test-seams` battery, run serially after the
shard triple; CI's own awk/occurrence counters applied to the raw logs):

| Group | Exit | Measured passed/ignored/result-lines | Declared pin | Match |
|---|---:|---|---|---|
| g1 (lib/bins/doc-tests + 49 integration binaries) | 0 | 647 / 48 / 59 | 647 / 48 / 59 | exact |
| g2 (14 integration binaries) | 0 | 104 / 14 / 14 | 104 / 14 / 14 | exact |
| g3 (18 integration binaries) | 0 | 257 / 7 / 20 | 257 / 7 / 20 | exact |
| **heavy sum** | — | **1,008 / 69 / 93** | 1,008 / 69 / 93 | exact |

Per-binary counts (`passed/ignored`; child-twin batteries show the final parent
summary, child process summaries remain in the raw logs):

```text
g1  lib 307/1  main 18/0  b5_lifecycle 3/0  build_provenance 10/0
    census_attach 0/2  census_composition 0/1  census_ripple 1/1  census_vram 1/3
    cli_fps_rejection 4/0  combat_world 22/0  composite_default_off 1/0
    composite_fence 7/0  composite_final 14/0  crossing 32/0
    frame_grouping 4/0  frame_timing 4/0  headless_surface 3/0  npc_lod 10/0
    npc_memory_lane 19/0  occ3_cp1_begin_routing 3/0  player_movement 6/0
    player_presentation 8/0  pp_b1_backup 17/0  pp_b1_migration 2/0
    pp_b3_rotation 15/0  pp_b4_frontiers 10/0  pp_b4_maintenance 35/0
    pp_b4_seam 1/0  pp_b4_worker 20/0  presentation_feature 2/0
    render_corner 0/1  render_encounter 0/1  render_garage 0/1
    render_glyph_atlas 0/1  render_instanced 2/8  render_lifecycle_faults 0/10
    render_orientation 0/1  render_overflow 0/1  render_post 1/7
    render_reflection 0/7  render_scene_separation 0/1  render_sky 0/1
    replay_fixture 4/0  sample_alpha 4/0  session 10/0  sim_determinism 8/0
    sustained_load 9/0  trace_session_policy 2/0
    v2w_f4_authority_boundary 2/0  v2w_f4_bound_lifecycle 18/0
    window_presentation 1/0  doc-tests 0/0
g2  audit_f07_persistence 7/0  census_repack 4/2  composite_safety 4/0
    history_retention 9/0  npc_save 6/0  pp_b2_compaction 7/0
    pp_b3_checkpoint 4/0  pp_b4_orchestrated 26/0  regions 18/0
    render_weather 1/11  s6_evidence 6/1  sim_time_debt 6/0
    skeletal_assets 3/0  world_config_boundary 3/0
g3  b4_process 3/0  cli_corpus 27/0  composite_corrective 5/0
    crossing_locality 5/0  encounter_static_range 7/1  encounter_world 33/0
    integration_demo 13/0  k1_chunks 19/1  k2b_reader 13/1
    playable_world 10/0  pp_b1_sqlite_lifecycle 3/0  pp_b3_reclaim 34/0
    pp_b4_pending 13/0  region_render 5/0  region_save 11/0
    render_shadows 5/4  s6_burst 15/0  s6_soak 34/0
```

Additional standard CI compositions:

| Composition | Commands | Exit | Result |
|---|---|---:|---|
| Renderer release | `cargo test -p engine-renderer --release` | 0 | 398/0/9, same per-binary shape as debug (lib 316/0; 8 witness binaries; doc-tests 0) |
| Headless E10 compile | `cargo check -p engine-slice --no-default-features --features sqlite` | 0 | clean |
| Headless E10 graph | `cargo tree -p engine-slice -e no-dev --no-default-features --features sqlite` grep | — | `HEADLESS_GRAPH=CLEAN` (no sdl3/ash/vulkan/naga/wayland/engine-renderer/engine-shell) |
| Headless E10 tests | `cargo test -p engine-slice --no-default-features --features sqlite --lib --bins --test presentation_feature --test headless_surface` | 0 | lib 134/0, main 12/0, headless_surface 5/0, presentation_feature 2/0 |
| Headless fingerprint parity | headless `cargo run -q -p engine-slice --no-default-features --features sqlite -- --fingerprint-selftest` vs default | 0 | `HEADLESS_FP_PARITY=IDENTICAL` at `engine=6504123a47cab66f` / `state=937bd3b6f56f07e0` |

Raw logs: `/tmp/opencode/dec2-c0/tests-heavy-g{1,2,3}.log`,
`tests-renderer-release.log`, `headless-check.log`, `tests-headless.log`,
`headless-fp.err`, `default-fp.err`.

### B.4 Fingerprint / save double-runs

| Run | Command | Exit | Raw output |
|---|---|---:|---|
| fingerprint #1 | `cargo run -q -p engine-slice -- --fingerprint-selftest` | 0 | `engine=6504123a47cab66f` / `state=937bd3b6f56f07e0` |
| fingerprint #2 | same | 0 | identical to #1 (byte-compared) |
| save #1 | `cargo run -q -p engine-slice -- --save-selftest` | 0 | `save-len=1209` / `save-fnv=c6c1b46c7d21843b` |
| save #2 | same | 0 | identical to #1 (byte-compared) |

Both double-runs are byte-identical and match the declared CI literals
(`/tmp/opencode/dec2-c0/fingerprint-{1,2}.log`, `save-{1,2}.log`). The
count-gate selftest's repaired negative controls bite at this tree: a real pin
move is rejected ("sum 1008 -> 1009") and a no-op doctoring is caught.

### B.5 Rust file/line census

Convention: **physical lines** (`wc -l`) and **nonblank lines** (`grep -c
'[^[:space:]]'`), stated separately, never mixed. Measured at this tree
(2026-12-03). The register's 12 rows reproduce exactly; the full union including
the S-01 omissions is recorded here so C4/C5 work from one census. This is the
C0 event-time per-file snapshot; `dec2consolidated.md` §2.4 is the register's
census of record. C5's later whole-tree snapshot at `90e5026` (349 tracked Rust
files / 413,654 physical lines) is a different date/scope and does not rewrite
these rows.

| File | Physical | Nonblank |
|---|---:|---:|
| `crates/engine-core/src/spine.rs` | 16,539 | 16,015 |
| `crates/engine-core/src/player.rs` | 6,221 | 5,945 |
| `crates/engine-core/src/npc_memory.rs` | 3,240 | 2,993 |
| `crates/engine-slice/src/crossing.rs` | 7,336 | 7,176 |
| `crates/engine-slice/src/app/hub.rs` | 4,880 | 4,693 |
| `crates/engine-slice/src/persist_demo.rs` | 4,085 | 3,964 |
| `crates/engine-slice/src/app/gltf.rs` | 3,790 | 3,676 |
| `crates/engine-slice/src/encounter_demo.rs` | 2,880 | 2,760 |
| `crates/engine-slice/src/main.rs` | 2,690 | 2,609 |
| `crates/engine-persist/src/pipeline.rs` | 5,942 | 5,729 |
| `crates/engine-persist/src/ancestry_accounting.rs` | 5,848 | 5,696 |
| `crates/engine-persist/src/journal.rs` | 5,759 | 5,477 |
| `crates/engine-persist/src/recovery_classification.rs` | 8,072 | 7,847 |
| `crates/engine-persist/src/ancestry_witness.rs` | 7,533 | 7,340 |
| `crates/engine-persist/src/local/exclusion_tests.rs` | 9,251 | 9,161 |
| `crates/engine-renderer/src/vulkan/frame.rs` | 4,666 | 4,557 |
| `crates/engine-renderer/src/scene_description.rs` | 4,603 | 4,467 |
| `crates/engine-renderer/src/submission.rs` | 4,031 | 3,984 |
| `crates/engine-shell/src/audio.rs` | 2,448 | 2,338 |

### B.6 Compiler-confirmed dead code / suppression coverage

**Method (compiler-driven, not textual search).** Each command below is a
non-mutating `cargo rustc ... -- --force-warn dead_code`; `--force-warn` promotes
`dead_code` to a warning even through `#[allow(dead_code)]` /
`cfg_attr(..., allow(dead_code))`, so every suppressed candidate is exercised
while the normal `clippy -D warnings` gate remains the unsuppressed-cleanliness
witness. All five exited 0. Raw logs:
`/tmp/opencode/dec2-c0/deadcode-*.log`.

| Crate / configuration | Forced diagnostics | Adjudication |
|---|---|---|
| engine-persist (default) | `authenticate_audit_tx_unused` `sqlite/reclaim_exec.rs:660`; `ArchiveSeal.path` `migrate.rs:708`; `discover_keyed_set` `reclaim/discovery.rs:1298` | F-18, F-19, F-20 confirmed at C0; C2/C3 scope. **C2 event-time (`4572362`, PR #147):** F-18/F-19 forced diagnostics gone; only `discover_keyed_set` remains, live in F-20/C3 |
| engine-renderer (default) | `ReleaseFailed` `vulkan.rs:525`; `VulkanContext.entry` `vulkan/context.rs:64`; `QuarantinedUpload.ticket` `vulkan/staging.rs:514` | all three documented retain/reserved cases: escalation arm named by design; loader-lifetime `entry` (explicit retain list); diagnostic reservation for a future per-ticket sweep. No C2 candidate |
| engine-slice (default) | none | the asset surface is consumed in this configuration |
| engine-slice (`--no-default-features --features sqlite`) | `register_asset`, `attach_asset`, `asset_references`, `read_asset` (`app/scene/assets.rs:87-170`), `asset_path`, `ASSET_DIR` | F-20 blanket `allow(dead_code)` confirmed in this configuration; C3 narrowing must cover all three feature shapes |
| engine-slice (`--no-default-features`) | none | the asset surface is not compiled in this configuration |

F-21 (`engine-renderer/src/scene_contract_design.rs`) is a compiler-visible
private module with 145/145 lines of `//!` documentation and zero non-comment
tokens; its only inbound references are comments
(`scene_description.rs:141,876`, `renderer.rs:1139`,
`vulkan/pipelines.rs:2092`). It has no executable consumers, so C2's verbatim
relocation is a documentation move, not a behavior change.

**C2 event-time annotation (`4572362`, PR #147):** relocation COMPLETE on that
lane to `docs/engineering-excellence/designs/CA-14-scene-contract.md`. The first
8,014 bytes are byte-identical to the 145-line module at `90e5026`; a marked
provenance section is the only addition; git detects an 87% rename; the module
declaration is removed and `cargo check -p engine-renderer` exits 0. This C0
paragraph's old path remains the event-time citation. The remaining
`vulkan/pipelines.rs:2092` old-path comment is C3-owned, not silently claimed
repaired here.

The renderer SAFETY-comment lint baseline (F-03) is deliberately not captured
here: pp2c is actively editing engine-renderer, and the diagnostic census must
be taken on the coordinated post-pp2c tree in C3.

### B.7 Found, not in register (unrelated defects)

None at C0. (S-01..S-07 are register-completeness findings, tracked in Part A,
not unrelated code defects.)
