# PostRust — December 2026 consolidated audit register and program

**Status:** THE MAINTAINED CONTROL-PLANE ENTRY DOC (CD-07 RULED: ADOPT, 2026-12-04 —
the `docs/README.md` pointer + the §6 DECISIONS folds are the adoption's first
housekeeping step, this commit; the three source audits remain provenance, unchanged).
Compiled 2026-12-03 by the technical-lead (GLM) session. Nothing in this file was
executed; it is a consolidation of three independent read-only audits, all at tree
`5c9d9d9b79888f781086312e381df0a2813d94ce` (PR #140 merge).

## 0. Provenance, supersession, and reading rules

| Source | What it is | Where |
|---|---|---|
| `dec2audit.md` | The Ergo session's delivered audit, cleanup program, and roadmap (1,012 lines; a compression of its subagents' reports) | `docs/dec2audit.md` |
| `GLMDec2Audit.md` | The GLM six-agent deep-analysis record: five lead-verified defects, a 16-item risk register, full mechanism sections | `docs/GLMDec2Audit.md` |
| `GLMForwardPlanDec2.md` | The GLM cleanup campaign + forward plan, decision items D-1..D-10 | `docs/GLMForwardPlanDec2.md` |
| Ergo subagent reports | Full-fidelity source of the Ergo audit (10 subagents; the delivered doc is its compression) | `docs/ergo-archive/` |

**Supersession.** Once ratified, this file is the single working register for the
December 2026 audit: one findings register, one cleanup program, one workload portfolio,
one roadmap, one decision list. The three source documents remain unchanged as
provenance and full narrative; this consolidation modifies nothing in them. The
corroboration analysis behind the merge is `ergo-archive/COMPILATION.md` Part 4.

**Labels.** [V] verified against the audited tree by at least one audit (lineage cited
per item); [R] repository record, not re-derived; [P] proposal; [O] owner gate.
Corroboration tags name which independent audits established an item: (GLM), (ERGO),
(BOTH), (ALL3). The three audits produced **zero factual contradictions** — every
difference is emphasis, anchor sets, or ordering.

**Epistemic rules (inherited from the Ergo verification subagent, report 09):**

- "Source-verified with recorded test success" is not "execution-verified": no audit ran
  any build, test, clippy, or benchmark (all three were read-only).
- CI count pins quoted anywhere in this register are **declared workflow expectations**,
  not reproduced results (the declared set is `dec2audit.md` Appendix C).
- The 109/109 nov29audit closure and its register are repository records, locally
  unverifiable from this tree (the register branch is not present locally).
- M5 is a **prepared** portable alpha; distribution is gated on the clean-Windows
  walkthrough, both semaphore-replacement failure branches on the physical GPU, and the
  owner's distribution ruling.
- All line anchors refer to `5c9d9d9` and drift with any landing.

**Erratum against the compiler's own prior synthesis.** `ergo-archive/COMPILATION.md`
Part 4 originally credited the `consequence-batch/1` prose drift to the GLM audit with
anchors `pipeline.rs:2311,2377,2517,2863` — those are the pipeline `expect()` sites, a
conflation. The GLM audit did not find that drift; its own §8 summary repeated the
stale `/1` domain name. The drift was found twice inside the Ergo wave (the main chat's
04:09 report and subagent 09). The archive copies carry the corrected row; F-05 below
is the authoritative statement. [V]

---

## 1. Executive verdict (both audits' verdicts, merged)

PostRust is a six-crate deterministic simulation, persistence, rendering, shell,
animation, and editor stack (348 tracked Rust files / 412,786 physical lines at the
audited `5c9d9d9` snapshot; C5 later measured 349 / 413,654 at `90e5026` — both are
event-time whole-tree counts; the per-file census of record is §2.4) with an
unusually strong evidence culture: canonical save bytes, replay fingerprints, exact
test-count CI pins, allocation witnesses, crash seams, bounded-input contracts, and a
measurement-before-claims law. The central engineering claim survives adversarial
reading: the one-directional crate layering holds, the determinism disciplines are
enforced by construction, and zero correctness defects were established on any wire,
fingerprint, or save path by any of the three audits. [V]

- **No unremediated P0 was established** — and none was proven absent: no audit ran the
  test matrix, physical-GPU sessions, power-loss testing, or fuzzing.
- **The present limiting factor is integration truth and product shape**, not missing
  engine mechanisms: documentation truth (P1), verification-control truth (P1), and the
  editor's authored-data model.
- **The correct sequence** (both plans converge): bounded cleanup first, then a
  current-HEAD measurement denominator, then the editor data-model correction, then
  feature expansion and measured optimization. [P]
- **The strategic thesis** (GLM plan §1): win first on the four axes the incumbents
  structurally cannot copy — cross-platform determinism as a product, measured-
  optimization discipline, footprint/startup, crash-verified durability — then broaden
  into the honest gap list (scripting, skinned characters, physics, asset pipeline, UI,
  networking, platforms).

---

## 2. Consolidated findings register

Every finding from all three sources, deduplicated where independently corroborated.
Source IDs: `AUD-*` = `dec2audit.md` §5; `GLM §n` = `GLMDec2Audit.md`; `09`/`08` = the
Ergo verification/cleanup subagents (`ergo-archive/reports/`).

### 2.1 P1 — verification and safety controls

**F-01 — the count-gate selftest's heavy-sum negative control is vacuous.** (BOTH —
found independently by the GLM audit as its P1 and by Ergo 08 as CI-01; the highest-
confidence cleanup item.) `scripts/ci-count-gate-selftest.sh:511-513` correctly checks
the declared heavy aggregate 1,008; the negative control at `:549-565` doctors one group
pin and tests only `dsum == 931` — a literal two re-pins stale (931 → 947 → 1,008). A
normally-doctored sum is 1,009, so the `else` branch reports success; a **no-op
doctoring** that leaves 1,008 also reports success. GLM addition: the doctoring sed
relies on hardcoded indentation, so a failed match silently no-ops. The positive pin is
not wrong; the selftest's proof of rejection is. Fix (both audits converge): derive the
original sum and the accepted predicate from the live values, assert the mutation
changes the sum by exactly one and that the same predicate rejects it, add a
no-op-doctoring fixture that must fail, prefer variables over hardcoded diagnostics,
keep the partition negative control (a distinct property) and the docs gate separate.
Exit evidence: `bash scripts/ci-count-gate-selftest.sh` passes and both mutation and
no-op fixtures bite. [V]

**F-02 — the selftest's maintenance diagnostics are stale.** (ERGO — 08 CI-02.)
Darwin diagnostics at `:352-361` mention old pins 887/860 while checking 919/868;
Windows message 860 vs check 868; aggregate commentary at `:261-274` mixes the
historical 1,937 with the current 2,033/2/48 variables. Fix: interpolate from the same
variables the checks use. Same landing as F-01. [V]

**F-03 — the renderer's SAFETY-comment lint is not enabled.** (BOTH — GLM §13.6,
AUD-SAFE-01; 09 supplied the mechanism.) The workspace enables
`clippy::undocumented_unsafe_blocks` (root `Cargo.toml:44-45`), but
`crates/engine-renderer/Cargo.toml` has no `[lints]` table, so the lint is never
inherited — and `-D warnings` cannot enable an allow-by-default lint that was never
enabled for that crate. The crate holding ~401 unsafe blocks (all in the `vulkan`
subtree; containment itself is real and source-visible) therefore has SAFETY-comment
parity maintained by convention only (≈393 comments; several files below parity — not
proven defects, but unproven coverage). Fix: enable that specific lint crate-locally,
inspect actual diagnostics before remediation, do not blindly inherit every workspace
lint. [V]

### 2.2 P1 — documentation and contract truth

**F-04 — `engine-persist` understates its actual boundary.** (ERGO — AUD-DOC-01; also
found by the main chat's own 04:09 report.) `crates/engine-persist/src/lib.rs:27-31`
denies housing the commit pipeline, encounter journals, compaction/retention; the same
file exports them (`:63-109`, re-exports from `:132`). Fix: rewrite the header around
the current boundary with explicit non-goals; preserve the historical provenance link. [V]

**F-05 — `consequence-batch/1` prose describes a `/2` implementation.** (ERGO — found
twice: main chat 04:09 report, 09 §2; consolidated as AUD-DOC-02. See the §0 erratum:
the GLM audit did not find this and its §8 repeated the stale name.)
`pipeline.rs:204` defines `CONSEQUENCE_BATCH_DOMAIN` as
`sektor7/engine-persist/consequence-batch/2` (schema value 2); stale `/1` prose at
`:17`, `:30`, `:1613`, `:2614`, `:2885`. `crossing.rs:3321` already names `/2`
correctly. Fix: correct the prose to `/2`, retain genuinely historical `/1` migration
explanation; never change the constant in a comment landing. [V]

**F-06 — CLI front-door documentation is stale.** (ERGO — AUD-DOC-03; also in the main
chat's 04:09 report.) `engine-slice/src/lib.rs:3-7` still calls the stdin prompt the
no-mode fallback; the parser (`main.rs:534-570`) selects the hub for zero arguments in
presentation+SQLite builds and makes `--stdin` explicit; `README.md:114-120` omits the
contract. Fix: state all three branches (hub / typed headless refusal / explicit
`--stdin`) in source and root README together. [V]

**F-07 — footstep-attack doc says 4 ms; the constant implements ~10 ms.** (BOTH — GLM
defect 1, AUD-DOC-04 row 1, 09-verified.) `engine-core/src/audio_synth.rs:94` vs the
divisor 100 at `:74-78` (≈10 ms at 48 kHz; the constant's own comment records the
rig-walk corrective 250→100 the fn doc never caught). Doc-only fix. [V]

**F-08 — public non-finite audio inputs can produce NaN against "never a NaN"
contracts.** (BOTH — GLM defect 2, AUD-AUD-01; 09 sharpened it to a real contained
behavior/documentation mismatch with the propagation paths.) `pan_gains(NaN)`
propagates through `clamp`, the float→index conversion (NaN as usize = 0), both
interpolation guards (compare false on NaN), and the lerp (`audio_mix.rs:140-157`);
`attenuation` with NaN distance reaches a NaN result (`:172-184`);
`pan_from_listener` can form `inf − inf` / `inf/inf` (`:201-222`). Contained:
presentation-only, never fingerprinted; `to_i16` saturates NaN to 0 at the device
boundary — but the mix can transiently poison. Severity: P1 contract truth, P2
behavioral remedy. Fix: an explicit deterministic non-finite policy per public function
plus direct NaN/±inf and listener-path tests, or a tested caller-side finiteness
boundary — decision CD-03. [V]

**F-09 — the SceneLedger "wiring boundary" paragraph predates the landed retirement
gate.** (BOTH — GLM defect 3, AUD-DOC-04 row 2, 09.) `scene_description.rs:2260-2270`
describes retirement as awaiting a follow-up; it landed (`renderer.rs:1131-1226`,
`:1321-1406`; `resource_growth.rs:49-52` says so). 09's boundary note: scene
**replacement** is still refused while resource families bind the live scene — the
corrected prose should state both the landed lifetime protocol and the remaining
family-specific replacement refusals. [V]

**F-10 — dangling `corner_content.rs` pointers.** (BOTH — GLM defect 4, AUD-DOC-04
row 3, 09.) `proc_texture.rs:116-119` (GLM anchor `:118`), `scene_description.rs:11-22`,
and `engine-slice/src/corner_scene.rs:11` present the deleted migration shim as a
current path. GLM refinement: the `scene_description.rs:22` mention is past-tense
historical narration and defensible. Fix: point each statement at its surviving module;
preserve the migration history. [V]

**F-11 — scratch-key entropy overclaim.** (BOTH — GLM defect 5, AUD-DOC-04 row 4, 09.)
`ancestry_accounting.rs:809-829` claims "two independent OS-seeded hasher states";
current std derives both `RandomState` finishes from one thread-local OS-seeded key
plus per-state counter variation. Contained: a transport MAC over spill/merge scratch
bytes; never a classification input, never serialized. Fix: correct the doc (a
transport guard, not cryptographic); any strengthening is CD-12 under the zero-dep
pillar. [V]

**F-12 — glyph-atlas scaffold language describes live machinery as future work.**
(ERGO — AUD-DOC-04 row 5.) `glyph_atlas.rs:14-23`, `:124-134`. Fix: replace
scaffold/future-tense language with the current CPU-atlas/Vulkan-ownership and
equivalence invariants. [V]

**F-13 — post-extraction animation prose still describes the deleted compatibility
shim.** (ERGO — AUD-DOC-04 row 6, 08 SC-01.) `engine-animation/src/lib.rs:6-12`,
`:378-387`; `engine-renderer/src/animation.rs:271-275`; `engine-renderer/Cargo.toml:21-25`.
Truth: `engine-animation` is canonical; the renderer owns GPU packing and internal
aliases; selected stable paths are root re-exports. [V]
**dec2-s2repairs event-time annotation (2026-12-04, this PR):** the
`engine-renderer/Cargo.toml` dependency comment is repaired to the E-S3 truth —
`engine-animation` canonical, the renderer's `animation` module the GPU packing
layer with crate-internal aliases, the stable public paths the
`engine_renderer::` root re-exports. The other F-13 sites were already healed on
the settled head `39a22c2` (sweep2 W8, file:line: `engine-animation/src/lib.rs:1-20`;
`engine-renderer/src/animation.rs:1-11`, `:271-277`).

**F-14 — the editor roadmap keeps a closed safety gate and a drifted anchor; the
backup/restore status needs three-state wording.** (ERGO — AUD-DOC-05 + AUD-SAFE-02;
09.) `docs/EDITOR-ROADMAP.md:91` keeps the valuable-data gate open on the
missing-source/journal-lock alias, but `backup.rs:857-874` validates the read-only
source before the lock and `pp_b1_backup.rs:423-480` carries the regression
(WORKLOG-SOL 17/17); the restore link targets `backup.rs#L1355` while `restore_backup`
is at `:1407` (bound-root authorization `:1420-1434`). Fix: "source/test-closed; exact-
HEAD execution and the owner's valuable-data decision still required" — not "unfixed",
not "unconditionally safe"; power-loss durability remains a separate evidence class. [V]

**F-15 — additional confirmed stale integration prose.** (ERGO — AUD-DOC-06.)
`composite_final.rs:10-13` (claims no fixture activation; calls it repeatedly);
`populated_meshes.rs:202-210` (nonexistent compatibility export);
`encounter_demo.rs:5-41` (implemented mechanisms as future integration);
`app/scene/assets.rs:153-158` (import flow as future consumer);
`combat_demo.rs:1980-1998` (blurs single-adversary vs wave-capable paths). [V]

**F-16 — the control plane contradicts landed history.** (ERGO — AUD-DOC-07 +
AUD-CTRL-01.) `engineering-excellence/README.md:36-44` still shows the campaign "at the
na15 landing" while `3f76940` (PR #112) and `0bb0780` (PR #121) merged;
`engineering-excellence/AGENTS.md:74` says E-S3/E-S4 are future work while `fcecedd`/
`915e09c` landed them; the README's M5 pin snapshot (`:47-83`) predates later landings;
the session registry retains historical `RUNNING` rows and a deleted checkout name; the
census at `:120-121` is explicitly pre-campaign (`1d4ecc9`). Fix: one dated
current-status snapshot; historical rows marked event-time with closure annotations;
A06 corrected by erratum with the two landing SHAs; pin reconciliation only from
measured actuals. [V]

**F-17 — deep links can pass the docs gate while pointing at the wrong symbol.**
(ERGO — AUD-DOC-08 + Appendix B.) `ci-docs-gate.sh` proves link existence and
line-anchor bounds, not semantic identity. Confirmed repair set: `dec2audit.md`
Appendix B (nine drifted targets in `ENGINE-REVIEW-2026-11-29.md` and one in
`EDITOR-ROADMAP.md`, with the verified-correct anchors listed). Fix: symbol name beside
each repaired link; commit-pinned permalinks preserved for provenance. [V]

### 2.3 P2 — dead, superseded, and suppressed surface

**F-18 — `authenticate_audit_tx_unused`** (ERGO — AUD-DEAD-01): a ~107-line private
`#[allow(dead_code)]` duplicate of security-sensitive authentication logic
(`engine-persist/src/sqlite/reclaim_exec.rs:659-765`); the active path is the wrapper at
`:645-657`. The strongest deletion candidate: private, named unused, drift-prone.
Delete only it and its suppression, after reference confirmation. [V]
**C2 event-time annotation (`4572362`, PR #147):** deleted exactly; the forced
`dead_code` diagnostic is gone while the active wrapper and `authenticate_audit_on`
remain.

**F-19 — `ArchiveSeal.path` is written but never read** (ERGO — AUD-DEAD-02):
`migrate.rs:706-710` (rationale), `:746-753` (populate); only `head` participates in
the report. Remove the field or add a tested diagnostic consumer; do not touch seal
validation. [V]
**C2 event-time annotation (`4572362`, PR #147):** the private in-memory field was
confirmed unserialized and removed with its initializer/suppression; the seal's
`entry.path()` validation reads and bounded `MIGRATED` decoding remain.

**F-20 — suppression candidates** (ERGO — AUD-DEAD-03): `reclaim/discovery.rs:1294-1305`
`discover_keyed_set` under `cfg_attr(not(test), allow(dead_code))` (production uses
`_via`); `app/scene/assets.rs:158` blankets the now-consumed asset impl. Narrow across
all three feature configurations; compiler output, not textual search. [V]
**C2 event-time annotation (`4572362`, PR #147):** after F-18/F-19 removal,
`discover_keyed_set` is the sole remaining engine-persist default-row forced
diagnostic. It remains F-20/C3's live narrowing lane, not C2-deleted surface.

**F-21 — a design record is compiled as a private production module** (ERGO —
AUD-DEAD-04, 08): `engine-renderer/src/scene_contract_design.rs` (145 lines) is
included via `lib.rs:67` though it is a design record, and live comments navigate
through it. Relocate verbatim to the design/archive area with source-SHA provenance;
remove the module declaration; repair links (compiler check proves no executable
consumers). [V]
**C2 event-time annotation (`4572362`, PR #147):** relocation COMPLETE on that lane
to `docs/engineering-excellence/designs/CA-14-scene-contract.md` — the original
8,014 bytes are byte-identical, followed by a marked provenance section; the private
module declaration is removed and the renderer compiles. Historical old-path
mentions in this register are preserved as event-time citations, not live navigation.

**Retain list (explicit non-candidates — both audits):** wire/domain strings and legacy
compatibility readers; crash-test seams and composite activation barriers; test-common
and platform-gated allowances; loader-lifetime fields whose ownership matters when
unread (Vulkan `entry`, audio `stream`); reserved lifecycle/resource variants; frozen
audits, recovery notes, measured-count provenance, supersession records. [V]

### 2.4 P2 — integration hotspots (merged census)

**Re-measured at `5c9d9d9` by this consolidation (2026-12-03; pwsh line enumeration of
the clean working tree — physical and nonblank per file, nonblank = at least one
non-whitespace character).** This is the census of record and resolves the variance
between the source censuses: the delivered doc's §5.5 numbers are physical **except
`vulkan/frame.rs`** (its 4,557 is the nonblank count); the GLM audit mixed conventions
(`crossing.rs` 7,336 physical quoted beside `player.rs` 5,945 and `vulkan/frame.rs`
4,557 nonblank); the main chat's 04:09 report and subagent 08 used nonblank counts
(spine 16,015, crossing 7,176). Comparisons must still name their convention.

| File | Physical | Nonblank | Assessment (merged) |
|---|---:|---:|---|
| `engine-core/src/spine.rs` | 16,539 | 16,015 | Scheduler/admission/dependency core + ~90 batteries; split last, behind pure-move and byte-identity proof (BOTH) |
| `engine-slice/src/crossing.rs` | 7,336 | 7,176 | Six concerns in the production half (zero unwraps, lines 1–4677 [V GLM]); high-value boundary candidate (BOTH) |
| `engine-core/src/player.rs` | 6,221 | 5,945 | Five change reasons; **warning: the `cell_grid` grid constants must move with the grid family or the `cell_grid`→`player` import inverts** (GLM §4.3) |
| `engine-slice/src/app/hub.rs` | 4,880 | 4,693 | Editor decomposition candidate (ERGO names it first; GLM lists it second-tier) — CD-02 |
| `engine-persist/src/pipeline.rs` | 5,942 | 5,729 | High-consequence confirmation/retention; split only with differential + recovery evidence (ERGO) |
| `engine-persist/src/ancestry_accounting.rs` | 5,848 | 5,696 | Reclamation accounting; preserve its evidence vocabulary (ERGO) |
| `engine-slice/src/persist_demo.rs` | 4,085 | 3,964 | Separate product-independent lifecycle from demo presentation (ERGO) |
| `engine-slice/src/app/gltf.rs` | 3,790 | 3,676 | Natural seams: container / JSON+base64 / validation / mesh / mapping / fixtures (BOTH) |
| `engine-slice/src/encounter_demo.rs` | 2,880 | 2,760 | Clarify scope before splitting (ERGO) |
| `engine-slice/src/main.rs` | 2,690 | 2,609 | Keep one parse authority (ERGO) |
| `engine-renderer/src/vulkan/frame.rs` | 4,666 | 4,557 | Internally phased; split only if feature work touches it (GLM) |
| `engine-shell/src/audio.rs` | 2,448 | 2,338 | Two surfaces, independent consumers — consumer-justified split under the second-consumer rule (GLM) — CD-02/CD-13 |
| `engine-renderer/src/scene_description.rs` | 4,603 | 4,467 | S-01 union row: source-listed second-tier candidate; census alone assigns no C4 home and implies no split (GLM §15) |
| `engine-renderer/src/submission.rs` | 4,031 | 3,984 | S-01 union row: source-listed second-tier candidate; census alone assigns no C4 home and implies no split (GLM §15) |
| `engine-core/src/npc_memory.rs` | 3,240 | 2,993 | S-01 union row: C4 seam via GLM P0.5; the ONE retention order must stay in exactly one place |
| `engine-persist/src/journal.rs` | 5,759 | 5,477 | S-01 union row: census carried; no structural home assigned and no split implied |
| `engine-persist/src/recovery_classification.rs` | 8,072 | 7,847 | S-01 union row: census carried; no structural home assigned and no split implied |
| `engine-persist/src/ancestry_witness.rs` | 7,533 | 7,340 | S-01 union row: census carried; no structural home assigned and no split implied |
| `engine-persist/src/local/exclusion_tests.rs` | 9,251 | 9,161 | S-01 union row: census carried; no structural home assigned and no split implied |

**D2 hotspot delta (2026-12-05, the R2-D0 §8 D2 gate, recorded without
re-basing the event-time census above).** The hub split (#178) had already
re-shaped the original `app/hub.rs` row into `hub.rs` 1,522 / 1,454 +
`hub/battery.rs` 2,895 / 2,776 + `hub/run.rs` 508 / 499 (physical / nonblank at
`origin/main` `ee93a1b`). D2's service rewire measured **1,503 / 1,435**,
**2,923 / 2,804**, and **508 / 499** respectively at this tree: the composition
root's journal/campaign surface moved behind `ProjectService` (−19 physical /
−19 nonblank in `hub.rs`), the consumer battery followed (+28 / +28), and
`run.rs` stayed byte-identical — **net +9 physical / +9 nonblank across the
hub surface**. The old 4,880-line hotspot remains an event-time row, not a
live count.

**S-01 completeness correction (C5 packet, adjudicated C1).** The original 12
rows above were the AUD §5.5 list plus `vulkan/frame.rs` and `audio.rs` — not
the union of the three source censuses. The final seven rows are the
source-listed omissions, measured at the C0 tree and already recorded in
`dec2baseline.md` B.5; this register now carries the same complete 19-row union.
Only `npc_memory` gains a structural-home pointer (the existing GLM P0.5 seam);
the other rows are census carriage, not new split commitments.

Invariant warnings that travel with any split (GLM §13.1): the ONE retention order in
`npc_memory` must stay in exactly one place; each wire-invisible rebuild rule stays
single; the `cell_grid` constants above.

### 2.5 P2/R — policy, evidence, and contained-risk register (GLM §13 unless noted)

| ID | Risk | Source / disposition |
|---|---|---|
| F-22 | No current-HEAD performance denominator; historical numbers name older trees (`263532f`, `df508da`), some raw artifacts absent, 5k/20k entity-scale rows withdrawn, lavapipe is correctness-not-speed | ALL3 (GLM, 07, 10; AUD-EVID-01) → §4 baseline program |
| F-23 | Two unratified policy behaviors already operating on destructive persistence paths: deletion-prefix resume (Option A/B/C pending) and prior-batch premise trust | GLM §13.2 → CD-11 |
| F-24 | `WIRE_MAXIMUM = u64::MAX` (`npc_world_save.rs:531-534`): documented-but-unenforced; composition boundaries must remember `restore_with_limits` | GLM §13.3 → CD-14 |
| F-25 | 2²⁰ traversal ceilings on walks/discovery/descents: fail-closed and typed; long-campaign watch item | GLM §13.4 → CD-15 |
| F-26 | Panic surfaces on public paths: four pipeline `expect`s (`pipeline.rs:2311, 2377, 2517, 2863` [V]); spine's deliberate loud panics (with `try_*` mirrors); animation pub-path asserts (by design, unreachable in-tree) | GLM §13.5 |
| F-27 | Two libm sin/cos sites without the player's documented carve-out (`collision.rs:126-127`, `adversary.rs:872-879`): construction-time, reset-reconstructs; a 1-ulp cross-platform difference would move fingerprints | GLM §13.7 → wording fix in C3 |
| F-28 | Hand-synced `CUES` table held shut by one test (SHELL-09); dual audio surface in one file | GLM §13.9 → CD-13, CD-02 |
| F-29 | R8 admission tier with zero in-tree consumers (staged for glTF skinning; the m5a importer is static-only) | GLM §13.10 → R4/skinning consumes it |
| F-30 | Cycle-check asymmetry: `probe_confirmed`/`pipeline::walk_chain` descents have no seen-set (termination emergent; destructive path protected by the cycle-checked survivor walk) | GLM §13.11 → cheap seen-set in C3 |
| F-31 | `WorkerFaultControl`/`ParkLatch` ship `#[doc(hidden)]` but un-gated in production binaries | GLM §13.13 → `test-support` feature in C3 |
| F-32 | Family-prefix triplication in persist (`composite_manifest.rs:66`, `session_anchor.rs:60`, `dark_reachability.rs:88`): pinned, fail-closed, drift test-caught only | GLM §13.14 |
| F-33 | Windows directory-sync no-op (ratified limitation; mitigated by `ProcessCrashOnly` tier honesty and the OC-P2 reclamation refusal) | GLM §13.15 |
| F-34 | Dark modules `pub` in production builds (documented inert; dangerous halves feature-gated) | GLM §13.16 |
| F-35 | Location-bound projects as a UX cliff (owner-ruled design consequence; recovery-path wording not surveyed end-to-end) + alpha prepared-not-released | BOTH (GLM §13.12, AUD-PROD-01) → CD-06 |
| F-36 | Record-vs-tree minor discrepancies (m2c "three passthroughs" vs four; shader 21/9 note vs 23/11/91; pipeline expects 3→4). Census variance resolved by the §2.4 re-measure: spine 16,015 and player.rs 5,945 were nonblank counts against physical 16,539/6,221; `vulkan/frame.rs` recorded as 4,557 in both source docs is the nonblank count — physical is 4,666 | GLM §15 + §2.4 re-measure → C5 reconciliation (PR #146); C1 integration: the seven S-01 rows are now carried above, GLM's variance records remain historical evidence, and C5's whole-tree snapshot at `90e5026` is 349 tracked Rust files / 413,654 physical lines (earlier 348 / 412,786 retained as event-time) |

### 2.6 P3 — hygiene

- F-37: CI carries valuable executable gates mixed with very long historical
  measurement narratives; externalize prose to a dated archive only after proving the
  executable projection unchanged (comment envelopes workflow lines 1306–2235,
  3070–4194, 4202–4533 are **not deletion ranges**). (ERGO §5.7/C5.)
- F-38: product-facing `Sektor7` branding cleanable without touching any `sektor7/...`
  wire domain or the CLI negative regression. (ERGO §5.7.)
- F-39: do not spend early effort on cosmetic test-window titles, line-count reduction
  for its own sake, or historical file deletion. (ERGO §5.7; GLM plan §P0.5 discipline.)

---

## 3. Consolidated cleanup program

The phase skeleton is `dec2audit.md` §6 C0–C5 (the more detailed of the two plans; the
GLM plan's P0.1–P0.6 items slot inside it). Program risk table of record: `dec2audit.md`
§10. Cleanup law (both plans, unchanged): one concern per landing; one writer per file
per lane; no test weakening — count movement is a stop condition; no wire/domain/
fingerprint/save-byte/journal/migration changes by cleanup; pure moves proved
(token/structural multiset evidence, stable re-exports); history preserved, never
erased; `cargo fmt --check` and `clippy -D warnings` as separate chained gates; every
landing records command + exit status + tree SHA + count/pin effects.

- **C0 — baseline.** Record base SHA/toolchain/features/OS; **repair F-01/F-02 first**
  (both audits independently made the selftest repair item #1 — the negative control
  must bite before it is cited as a witness); run and archive the standard gates;
  per-binary counts; fingerprint/save double-runs; file/line census with convention
  named; compiler-confirmed dead code (not textual search); register unrelated defects
  rather than drive-by fixing. Exit: a reproducible baseline manifest; mutation and
  no-op fixtures prove both controls bite.
- **C1 — current-truth documentation.** F-04 through F-17, in `dec2audit.md` §6.3's
  order (persist boundary and batch-domain prose first, then front door, roadmap,
  renderer prose, audio/asset headers, control plane, anchors). The GLM plan's P0.2
  adversarial doc-vs-code sweep of destructive paths continues after C1 as a standing
  lane type (each sweep lands a fix or an "explicitly checked and found sound" row).
- **C2 — confirmed dead surface.** F-18, F-19, F-21, plus compiler-confirmed items from
  C0. Never combined with behavior changes.
- **C3 — lint and suppression narrowing.** F-03 (renderer SAFETY lint: enable, capture
  diagnostics, then remediate); F-20; plus the GLM P0.6 small hardenings: seen-sets for
  F-30, `test-support` feature for F-31, libm carve-out wording for F-27, v1 near-mask
  gate ordering (mask check before the 1,000-element column walks — wasted-work-on-
  corrupt-input only).
- **C4 — structural splits by change reason, after ownership maps.** First split is
  **CD-02** (the one genuine ordering conflict: Ergo names `app/hub.rs` — editor
  decomposition value, `app.rs` stays the composition point; GLM names
  `engine-shell/src/audio.rs` — consumer-justified dual surface — then `crossing.rs`).
  Both plans agree: `crossing.rs` qualifies now; `spine.rs` last; splits otherwise ride
  along with feature work (GLM P0.5 discipline). Carry §2.4's invariant warnings.
  Candidate seams per file: `dec2audit.md` §6.6 (hub, crossing, gltf) and GLM plan
  P0.5 (audio cue/device; crossing seven-way; player five-way; npc_memory three-way).
- **C5 — control-plane and presentation hygiene.** F-16 reconciliation; F-36 register
  corrections; F-37 CI prose externalization; F-38 branding; pin/census reconciliation
  only from measured actuals.

Acceptance matrix per class: `dec2audit.md` §6.8. Per-class verification gate commands
(the G1–G6 sets with exact cargo invocations): `ergo-archive/reports/
06-inventory-cleanup-debt.md` §4 — restored by this register after the delivered doc
compressed them. No cleanup landing may claim a performance improvement because code
became smaller.

---

## 4. Workload portfolio (the W-union)

`dec2audit.md` §8.5's W1–W12 is the canonical numbering (the delivered doc adopted
subagent 10's portfolio). Subagent 07 independently designed W1–W11 around existing
routes and GPU-tail closure; the two never saw each other. This section restores 07's
material as required modes/variants rather than renumbering — **ratify the folds as
CD-17** (RULED 2026-12-04, the night set: CONFIRMED as tabled — no new rows; the
table above is the settled portfolio shape).

| ID | Named workload (primary question) | 07-origin fold |
|---|---|---|
| W1 | `spine-small-typical` — idle/small/active/local-transition cost as unrelated population grows | 07-W1 population/activity folds here (typical mix) |
| W2 | `spine-10k-active` — 10,000 genuinely active NPCs, not admitted identities | 07-W2 entity-lod-scale and 07-W5 locomotion-batch fold here as variants |
| W3 | `overload-stall-recovery` — below/at/beyond budget through burst, stall, drain | 07-W3 = this; 07-W4 behavior-witness-activation folds as a variant |
| W4 | `spatial-scaling` — build/update/query scaling, small-set vs indexed crossover | — |
| W5 | `persistence-roundtrip-60hz` — save/load/publication latency under a 60 Hz workload | 07-W6 persistence-lifecycle = this |
| W6 | `populated-corner-frame` — physical-rig end-to-end frame latency, maximal composition | 07-W11 maximal-composition folds here and into W12 |
| W7 | `render-scaling-residency` — scaling and lifetime costs across population/effects kinds | 07-W8 render-cpu-derived-path folds as the CPU-side sub-case |
| W8 | `allocation-census` — hot-path allocation/reallocation and structural churn | 07-W10 = this |
| W9 | `history-retention-boundedness` — bounded resident memory without deleting authority | — |
| W10 | `audio-callback-input` — real callback timing, locks, bursts, saturation | new harness required |
| W11 | `editor-cold-interactive` — cold start, first usable frame, input-to-present | new harness required |
| W12 | `integrated-soak-determinism` — composed optimizations over time/recovery/backpressure | shares 07-W11 |

**Cross-cutting modes restored from 07 (required on the runs they apply to):**

- **Instrumentation A/B** (07-W7): every W1–W5 run reports disabled/enabled pairs with
  fingerprint equality — the cost of measurement itself is a workload.
- **Paired real-GPU protocol** (07-W9): W6/W7 rig sessions run paired A/B on the
  physical GPU; CI/lavapipe stays correctness-only.
- **Active-work proof** (both): W2 must prove actual active chains/executions, not
  admitted identities; W3 must distinguish sustainable progress from a bounded backlog
  that merely delays failure; W5's local and SQLite providers reported separately.

**Missing harnesses (subagent 10; the delivered doc's §8.2):** a unified baseline
manifest/runner, cold editor startup, editor input-to-present latency, a standalone
audio callback timing benchmark. **Manifest discipline** (what every run records) and the universal acceptance gates:
`dec2audit.md` §8.4 and `ergo-archive/reports/10-design-baseline-program.md` §3; the
trial-count protocol (10 independent measured CPU processes per workload, 5 independent
GPU runs, every run retained): `ergo-archive/reports/07-define-optimization-strategy.md`
§6. **07's proposed budgets** (correctness gate, 60 Hz frame budget, 5% screening
threshold, simulation/backlog, allocation/residency, persistence, audio budgets) were
dropped by the delivered doc's `[P]` markers — **ratify or reject as CD-18** at
`ergo-archive/reports/07-define-optimization-strategy.md` §7 (**RULED 2026-12-04,
the night set: RATIFIED as acceptance gates** — §6 CD-18 carries the full ruled
content; the budgets bind every R5 optimization landing).

**Claim law (both plans, identical):** a result is inconclusive within noise, under
differing actual work, on an unavailable platform route, or with raw evidence missing.
No historical number is a denominator; reuse methodology, not the number. Optimization
order: baseline/oracle layer → measurement corrections → redundant-work elimination →
algorithmic/index improvements → renderer/resource topology → startup/editor tuning →
tail qualification — one mechanism at a time behind a differential oracle, every
landing bit-compared against the slower path.

---

## 5. Consolidated roadmap (R0–R6 spine; GLM phases slotted)

- **R0 — ratify.** This register's §6 is the instrument; the boundaries in
  `dec2audit.md` §1 (no wire changes without ratified migration, no test weakening, no
  optimization without a current-HEAD denominator, no bundled landings) are inherited.
- **R1 — bounded cleanup + baseline.** §3's C0–C5 in small landings, in parallel with
  the §4 manifest and current-HEAD CPU baselines. No production optimization in this
  stage; unavailable routes marked, never fabricated.
- **R2 — editor data-model correction (D0–D3).** The authored-document contract
  (`dec2audit.md` §7.1–7.4): D0 contract-first (owner-ratified schema, identity,
  ordering, migration, bounded decode); D1 versioned deterministic `SceneDocument`
  with old-`postrust/editor-scene/1` decode and golden migrations; D2 one project/
  application service boundary; D3 multi-object/selection/asset-instance features onto
  it. *Reconciliation note:* the GLM plan ordered cleanup → triad directly; the
  consolidated order places R2 before the triad because 1b's glTF skinning authors
  into the document. 1a scripting step 1 may start in parallel (no file overlap).
- **R3 — close the M5 distribution gate.** Clean-Windows walkthrough on the exact
  release tree; headless replay/sample checks; both semaphore-replacement branches on
  the physical GPU; first-run sample authoring only after the gate (CD-06).
- **R4 — gameplay foundation ("can make a real game" triad), driven by one real
  interaction.** 1a Rust-native behavior seam (scripting ladder step 1; replay fixture
  is the first consumer, the sample project the second; scripted logic inside the
  determinism perimeter); 1b glTF skinning subset consuming the R8 admission tier
  (closes its second-consumer requirement and F-29); 1c deterministic physics v0
  seeded from `collision.rs` + the character controller (fixed-order, integer-first,
  sqrt-only with rationale); deterministic debugging fixtures. Scripting hosts and new
  dependencies stay owner-gated (CD-09/CD-10).
- **R5 — measured optimization.** Selection from W1–W12 only; renderer arc A (the
  four-step material-count migration recorded in `scene_contract_design.rs` at the
  audited tree — C2 event-time `4572362`/PR #147 relocated the CA-14 record to
  `docs/engineering-excellence/designs/CA-14-scene-contract.md` — then bindless,
  multithreaded recording, GPU-driven culling) with W6/W7 evidence first.
- **R6 — breadth and differentiators.** Asset pipeline (BCn first — the rig is
  NVIDIA), UI toolkit, renderer arc B, 2D pass family, editor hardening; then the
  determinism cash-ins (lockstep/rollback networking, time-travel debugging UX,
  server-side replay verification) and platform breadth, each owner-gated. Pulled by
  demonstrated project requirements, not incumbent checklists.

Exit criteria per stage: `dec2audit.md` §9.2–9.7 and Appendix D (definition of done).

---

## 6. Owner decision register (merged; rulings fold in as event-time row annotations)

Their = `dec2audit.md` §12 (1–7); GLM = `GLMForwardPlanDec2.md` §11 (D-1..D-10);
NEW = created by this consolidation. Ruled outcomes fold onto their rows as
event-time **RULED** annotations quoting `dec2rulings.md`, the lead-maintained owner
ruling log (the 2026-12-04 morning set + its contact-session supplement + the
CD-11 §4.2/§4.3 delta resolutions + the out-of-channel forensic record + the
night set, relay-delivered 22:05:22Z and folded at the queue flush); unruled
rows keep their tabled recommendations at their natural gates.

| # | Decision | Recommendation | Source |
|---|---|---|---|
| CD-01 | Cleanup authorization: C0–C5 as behavior-preserving, separately reviewed landings | Approve | Their 1 + GLM P0 |
| CD-02 | **First structural split** — the one ordering conflict: `app/hub.rs` (editor decomposition; `app.rs` stays composition point) vs `engine-shell/src/audio.rs` (consumer-justified dual surface) then `crossing.rs` | Either is evidence-supported; audio.rs is the smaller/risk-lighter first landing, hub.rs the higher-product-value one; `crossing.rs` qualifies now under both; `spine.rs` last | Their 2 vs GLM P0.5 (NEW framing) |
| CD-03 | Audio non-finite policy (F-08): deterministic guarded fallback + counted refusal on the three entry points, or tested caller-side finiteness boundary | The hardening (matches the crate's fail-visible pattern). **RULED 2026-12-04 — the hardening:** deterministic guarded fallback + counted refusal at the three entry points (`pan_from_listener`'s `inf/inf`, `attenuation`'s NaN distance, the mixer guards), the crate's fail-visible pattern; the dispatch lane is running | Their 3 = GLM D-7 + dec2rulings 2026-12-04 |
| CD-04 | Scene-document migration: authorize the D0 design + compatibility/migration contract before implementation | Approve D0 as specified. **RULED 2026-12-04 — RATIFIED AS LANDED:** D0 (PR #150, `docs/engineering-excellence/designs/R2-D0-scene-document-contract.md`) with OD-1..OD-10 as recommended; D1 authorized — and LANDED 2026-12-04 as #168 → main `d9ce2be` (the versioned deterministic `SceneDocument`, its 36-witness battery, the g1 684/heavy_sum 1045 re-pins); D2/D3 at their natural staircase gates, **the staircase CONFIRMED 2026-12-04 (the night set):** D2 dispatches now that #168 has landed, sequenced AFTER the hub split (one writer per file on `app/hub.rs`; D2 builds on the decomposed shape), D3 follows D2 at its gate; the ruling stands on its own today — the overnight row's content stands through this ratification alone (corrected 2026-12-04: never "doubly" ratified; its 02:23:52Z provenance was fabricated — no owner ruling existed there, the record-truth finding) | Their 4 + dec2rulings 2026-12-04 (+ the night set) |
| CD-05 | Performance evidence cadence: current-HEAD baseline capture + owner-rig W6/W7/W11 sessions before any optimization claim | Approve; schedule the first rig session after C0. **RULED 2026-12-04 (the morning supplement) — GO, EXECUTED same day:** the CD-05 owner-rig session ran W6 (the populated maximal corner, 11/11 serial legs green) + W7 + the K-slope release curve, every leg green — record `docs/engineering-excellence/RIG-SESSION-2026-12-04-CD05.md` (PR #172; raw artifacts in the ergo archive, 57 files); with the `d81f120` pod session these form the standing denominator set CD-18 names; W11's maximal free-look run stays owner-gated (offered) | Their 5 + GLM 1e + dec2rulings 2026-12-04 |
| CD-06 | Alpha sequence: keep distribution closed until the M5 gates pass; choose first-run sample authoring vs fixed-path tooling post-alpha | Keep closed; first-run authoring at the installed path. **RULED 2026-12-04 (the morning set's contact-session supplement): stays closed until the M5 gates pass — no action**; the post-alpha first-run authoring choice stays at its gate | Their 6 + GLM Phase 2 + dec2rulings 2026-12-04 |
| CD-07 | Control-plane adoption: make this register the maintained entry document (docs-gate/CI coverage) with the three sources as provenance, or keep everything as dated snapshots | Adopt on ratification; then the control-plane pointer + DECISIONS rows land as the first housekeeping commit. **RULED 2026-12-04 — ADOPT:** this register becomes the maintained control-plane entry doc; the `docs/README.md` pointer + these §6 folds are the adoption's first housekeeping step (this commit); the three source audits remain provenance, unchanged | Their 7 (generalized) + NEW + dec2rulings 2026-12-04 |
| CD-08 | Goal posture: "most optimized" pursued within the tie-break law (determinism/correctness outrank speed) — the law is the moat, not the brake | Keep the law | GLM D-1 |
| CD-09 | Scripting ladder timing: Rust-native step 1 now; Rhai/wasmi gate only on measured external need | As stated | GLM D-2 |
| CD-10 | Dependency additions under breadth pressure (fonts, physics sub-features, netcode transport): each against the elimination ladder | Hand-roll-first, case-by-case | GLM D-3 |
| CD-11 | The two unratified policies on destructive persistence paths (F-23): deletion-prefix resume Option A/B/C; prior-batch premise trust. **Evidence note (dec2-sweep1 at `90e5026`, behavior only):** the SQLite provider's pass 1 deletes inside ONE transaction (`sqlite/reclaim_exec.rs:496-498`), so a genuine interruption rolls back to all-present; a deletion-prefix-shaped absence on SQLite is therefore always external degradation, yet the provider accepts it under the same pending Option A/B/C tolerance (`:499-504`). The local provider's genuine-interruption rationale does not transfer to SQLite. This records the accepted current shape and does not ratify or recommend an option | Ratify before Phase R4 grows the write surface; the owner decision must account for the SQLite atomic-rollback nuance. **RULED 2026-12-04 — IN SHAPE, implementation guarded:** the SQLite provider refuses a deletion-prefix-shaped absence, typed as external degradation; the local provider's tolerance is evidence-gated — accepted only where the hash-chained journal proves the interruption at exactly that point; prior-batch premises are trusted only where the journal chain proves them; the implementing lane tables the source audit's verbatim Option A/B/C mapped to this shape BEFORE implementing; any divergence is stop-and-record, never silent reinterpretation | GLM D-4 + dec2-sweep1 §4 + dec2rulings 2026-12-04 |
| CD-12 | Scratch-key (F-11): corrected doc now, or strengthen the entropy source within the zero-dep pillar | Corrected doc; revisit only if scratch transport crosses a trust boundary | GLM D-5 |
| CD-13 | `CUES` table (F-28): keep pinned or generate during the audio.rs split (removing the hazard class) | Generate during the split — if CD-02 picks audio.rs first; otherwise a standalone landing | GLM D-6 (conditioned by CD-02) |
| CD-14 | `WIRE_MAXIMUM` (F-24): leave documented default + convention-enforced `restore_with_limits`, or make limits mandatory at the crossing | Leave open until the v2 anchor lands; then mandatory | GLM D-8 |
| CD-15 | 2²⁰ traversal ceilings (F-25): watch item or raise/configure with measured rationale | Watch item; revisit at first long-campaign symptom | GLM D-9 |
| CD-16 | Phase ordering: cleanup → data model → triad → breadth → differentiators → platforms; networking may pull forward one phase if a co-development partner appears | As ordered (R2 before the triad per §5's reconciliation note) | GLM D-10 + Their R0 |
| CD-17 | The W-union folds (§4): confirm 07's six workload questions enter as modes/variants of W1–W12 rather than separate rows | Confirm the folds as tabled. **RULED 2026-12-04 (the night set) — CONFIRMED as tabled:** 07's six workload questions enter as modes/variants of W1–W12; no new rows (§4's table is the settled portfolio shape) | NEW (Part 4 §4.3) + dec2rulings 2026-12-04 |
| CD-18 | 07's proposed budget numbers (§4 pointer): ratify as acceptance gates or reject | Ratify-or-reject after the first baseline session (they become gates only with measured denominators). **RULED 2026-12-04 (the night set) — RATIFIED as acceptance gates:** subagent 07's budgets (`docs/ergo-archive/reports/07-define-optimization-strategy.md` §7.2–7.8) bind every R5 optimization landing — the correctness gate on every performance landing (zero unexplained fingerprint/trace/canonical-save/packed-byte/approved-pixel differences, zero new validation errors, zero omitted vertices in W9, exact conservation, no test weakening); the 60 Hz interactive frame budget (CPU p99 ≤ 16.667 ms AND GPU p99 ≤ 16.667 ms on the named W9 route; complete GPU timestamps and presented cadence reported separately); 5% a screening threshold never proof, every optimization beating observed run-to-run noise with no guardrail metric regressing materially; the simulation/backlog budget (low demand = zero backlog growth; near-saturation = bounded/oscillating; overload reported as overload, never converted into a favorable throughput claim); the allocation/residency budget (zero-alloc contracts stay exactly zero; no unexplained post-warmup growth; peak AND end-state reported); the persistence budget (frontier capture O(1) in publication count; any sync op whose p99 approaches the frame reference flagged as frame-boundary risk); the audio budget (zero write rejections, zero dropped triggers on the maximal route; the absolute callback threshold only after the distribution is established); 144/240 Hz remain qualification tiers until separately ratified as product requirements. Denominator set: the `d81f120` pod session + the 2026-12-04 CD-05 rig session; no historical number is a denominator | NEW (Part 4 §4.4) + dec2rulings 2026-12-04 |

---

## 7. Source cross-map and corroboration summary

| Consolidated | Source IDs |
|---|---|
| F-01 | GLM P1 (session finding) + AUD-CI-01 + 08 CI-01 |
| F-02 | 08 CI-02 (folded into AUD-CI-01's second paragraph) |
| F-03 | GLM §13.6 + AUD-SAFE-01 + 09 (mechanism) |
| F-04 | AUD-DOC-01 + main-chat 04:09 report |
| F-05 | AUD-DOC-02 + 09 §2 (see §0 erratum) |
| F-06 | AUD-DOC-03 + main-chat 04:09 report |
| F-07 | GLM §12.1 + AUD-DOC-04 r1 + 09 |
| F-08 | GLM §12.2 + AUD-AUD-01 + 09 |
| F-09 | GLM §12.3 + AUD-DOC-04 r2 + 09 |
| F-10 | GLM §12.4 + AUD-DOC-04 r3 + 09 |
| F-11 | GLM §12.5 + AUD-DOC-04 r4 + 09 |
| F-12, F-13 | AUD-DOC-04 r5–r6 (+ 08 SC-01 for F-13) |
| F-14 | AUD-DOC-05 + AUD-SAFE-02 + 09 |
| F-15 | AUD-DOC-06 |
| F-16 | AUD-DOC-07 + AUD-CTRL-01 |
| F-17 | AUD-DOC-08 + Appendix B |
| F-18–F-21 | AUD-DEAD-01..04 (+ 08 for F-21) |
| §2.4 (hotspot census) | GLM §13.1/§4.2 + AUD §5.5, re-measured by this register |
| F-22–F-36 | GLM §13.2–13.16, §15 (F-36 extended by the §2.4 re-measure); AUD-EVID-01, AUD-PROD-01 |
| F-37–F-39 | AUD §5.7 + §6.5 + GLM P0.5 discipline |
| §3 | AUD §6 (C0–C5) + GLM plan P0.1–P0.6 + 06 §4 (G1–G6, via archive) |
| §4 | AUD §8 + 10 (canonical W1–W12) + 07 (folds, budgets, via archive) |
| §5 | AUD §7/§9 (D0–D3, R0–R6) + GLM plan Phases 1–4 |
| §6 | AUD §12 (1–7) + GLM plan §11 (D-1..D-10) + NEW CD-17/18 |

**Corroboration summary** (full matrix: `ergo-archive/COMPILATION.md` Part 4 §4.2, as
corrected): no verified finding is contradicted by any audit. Doubly confirmed: F-01
(the cleanup campaign's item #1), F-03, F-07–F-11, F-22 (all three), the split
principle. The counting-convention variance (§2.4, resolved by re-measurement at the audited
tree) and the W-portfolio collision (§4, resolved by the folds) are the two silent
divergences this register resolves. What the delivered `dec2audit.md`
compressed below recoverable resolution — 07's portfolio, evidence tables, and budgets;
06's G1–G6 gate commands; 09's epistemic qualifiers (restated in §0); 10's
missing-harness list and manifest protocol (restored as §4 pointers) — is recoverable
from `docs/ergo-archive/` and re-pointed here.

**Bottom line.** The three audits agree on the engine's verdict, on every finding, and
on the sequence. The open questions are seventeen owner decisions and one ordering
choice — not facts. Ratify §6 and the campaign in §3/§4 can start: C0's selftest repair
first, unconditionally, under either ordering answer.
