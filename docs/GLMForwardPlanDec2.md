# GLMForwardPlanDec2 — the cleanup campaign + the path to the most optimized engine

**Status:** PROPOSED FORWARD PLAN, pending owner ratification. Authored 2026-12-02 by
the analysis lead appointed technical lead of the project; base tree `5c9d9d9` (PR
#140), clean. It consumes `GLMDec2Audit.md` (the Dec 2026 deep-analysis record) as
its factual base — every cleanup item below cites the audit.

**Position in the control plane.** This plan inherits the repo-root `AGENTS.md`
engineering law (the ten priorities and the tie-break law) unchanged. It extends —
does not replace — the ratified direction already in the tree: `EDITOR-ROADMAP.md`
(M1–M5, landed through PR #140), `FUTURE-APP.md` / D-EE-13 (the editor-as-product),
`FUTURE-SCRIPTING-AND-DEPS.md` (the scripting ladder, the dependency-elimination
ladder, own deterministic physics), `ALPHA-PORTABLE.md` (§1e LAW, the §4 distribution
hard stop). Where the new goal creates a genuine trade against a pillar, the plan does
not choose silently — it records the trade as a decision item (§11) for
OWNER-RATIFICATION, exactly as the standing directive requires. **On ratification, the
control plane (`docs/engineering-excellence/README.md`) gains a pointer to this
document as the forward plan of record, and the plan's decision items get their
rulings recorded in `DECISIONS.md`** (a future landing — this session was read-only
except for the two GLMDec2 documents).

**The goal, restated precisely.** The project's objective is to be the most optimized
game engine possible — measured, not claimed — better than Godot, Unity, Creation
Engine, and Unreal. "Better" is defined operationally in §7 (what "most optimized"
means in this repo's evidence culture). We are early; the plan's job is to make the
next twelve months of landings compound instead of sprawl.

---

## 1. Strategic thesis — how a young engine beats four incumbents

The incumbents' moats are decades of tooling breadth, ecosystems, platform ports, and
marketplaces. Head-on feature parity is a losing race this early. **PostRust's path is
to win first on the axes the incumbents are structurally unable to copy, then broaden.**

The four winnable axes (audit §17, all demonstrated in-tree today):

1. **Determinism as a product feature.** Byte-identical cross-platform simulation,
   replay fixtures as shareable deterministic bug reports, time-travel debugging.
   None of the four offers this structurally — their float paths, iteration orders,
   and physics orderings differ per platform/build. Determinism is also the
   *enabler* of the strongest future differentiators: lockstep/rollback networking
   with minimal bandwidth, server-side replay verification, and determinism-guaranteed
   bug reproduction (cheaper development = faster velocity).
2. **Measured optimization discipline.** Exact-count CI gates, allocation censuses,
   K-slope batteries, "a performance landing without its measurement did not happen."
   Incumbents cannot retrofit this culture into mature codebases; we already have it.
3. **Footprint and startup.** A 12.2 MB self-contained portable exe with a zero-dep
   simulation core, vs. multi-hundred-megabyte editors and heavy runtimes.
4. **Crash-verified project durability.** Hash-chained journal, exactly-once commits,
   reclamation proven by real kill matrices — editors that don't corrupt projects.

The honest gap list (audit §17): scripting, skinned characters, physics, asset
pipeline breadth, UI toolkit, networking, platform breadth, external docs/UX. The
phasing below is ordered so each phase makes the next cheaper: hygiene first (the
codebase stays comprehensible to agents and humans), then the "can make a real game"
triad (scripting, skinning, physics), then engine completeness, then the
differentiators that cash in the determinism moat, then platform breadth.

**The rule that keeps this honest:** we do not chase incumbent checkboxes for their
own sake. Every capability lands because a named workload, battery, or product
milestone requires it — the same evidence discipline the repo already enforces.

---

## 2. Phase 0 — the cleanup campaign (pre-development hygiene)

**Purpose:** make the tree tell today's truth and hold each file in a head, before the
codebase grows further. Cleanup is cheaper now than after a year of new landings.
Everything here is evidence-based from `GLMDec2Audit.md` §12–§13.

**Protocol for every Phase 0 landing (house gates, unchanged):** `cargo fmt --check`
and `clippy -D warnings` as separate chained commands; the relevant count pins
unchanged (module splits within a crate do not change test-binary groupings — the pins
must hold exactly); pure-move splits proven by the file-line multiset method (the
`vulkan.rs` lane-p4-s4 precedent: 6,463 lines → root + 7 modules + 8 pass files,
`#[path]` mounting preserving crate paths); one lane per landing, PR to main, register
row + control-plane pointer per landing.

### P0.1 — Doc-truth landings (the five audit defects)

| Item | Fix | Gate |
|---|---|---|
| `audio_synth.rs:94` "4 ms" vs actual 10 ms | Update the fn doc to the corrected 10 ms attack | The constant's own comment (:74-78) already tells the truth; doc-only diff |
| `audio_mix.rs:132-134` "never a NaN" vs NaN passthrough in `pan_gains`/`pan_from_listener`/`attenuation` | **Recommended:** scope the doc to finite inputs AND add `is_finite` gates + a counted refusal (`pans_refused`) on the three entry points — matching the crate's own fail-visible pattern | A red→green test: NaN/inf inputs produce the guarded center answer + the counter increments; digest-sensitive paths untouched (audio is presentation-only, never fingerprinted) |
| `scene_description.rs:2260-2270` stale SceneLedger wiring note | Rewrite the paragraph to current truth (the R10 retirement gate landed: `renderer.rs:1202-1226`) | Doc-only diff |
| `proc_texture.rs:118` dangling `corner_content.rs` reference | Reword the pointer (the shim is deleted; say where the corner's set lives now: engine-slice `corner_scene`) | Doc-only diff |
| `ancestry_accounting.rs:809-829` scratch-key entropy overclaim | Correct the doc to the true guarantee (one thread-local OS-seeded key + counter; a transport guard, not cryptographic) | Doc-only diff; hardening is decision item D-5 |

### P0.2 — Comment/code agreement sweep

Adversarial doc-vs-code read of the highest-risk surfaces (the method that found all
five defects), in priority order: engine-persist destructive paths (reclaim, rotation,
journal), engine-renderer vulkan subtree, engine-core spine contracts, engine-slice
crossing. Target: zero remaining stale claims; every sweep lane lands either a fix or
an "explicitly checked and found sound" negative-results row (the nov29audit pattern).

### P0.3 — Dangling-reference and dead-code sweep

Repo-wide reference audit: mentions of deleted files/branches/sweeps; the possibly
vestigial `overlay::SolidVertex` (verify consumer, then delete or document); the
`PoisonReason::ReleaseFailed` RESERVED arm (keep, already documented); confirm the
single documented `#[allow(dead_code)]` (assets.rs m5c pre-wiring) still has its named
future consumer on the roadmap — if P1b lands skinning, it becomes consumed.

### P0.4 — Registry and control-plane reconciliation

The audit's four record-vs-tree discrepancies (audit §15): m2c "three passthroughs"
vs four; the shader 23/11/91 counts; the spine line-count measurement artifact; the
pipeline expect count. Update register wording where the tree is the truth; keep the
audit as the evidence link.

### P0.5 — Monolith splits (ordered by risk-adjusted value)

Each split is a pure move with the multiset proof, count pins unchanged, tests
co-located per house convention. **Order:**

1. **`engine-shell/src/audio.rs` (2,448) → `cue.rs` | `device.rs`** — the strongest
   candidate: two surfaces with independent consumers (the project's own
   second-consumer rule). Consider folding the CUES hand-sync hazard into a generated
   table (decision item D-6).
2. **`engine-slice/src/crossing.rs` (7,336) → plan-codec | session | root-policy |
   journal-authority | covering-track | recovery | readers** — the worst offender
   (≥6 concerns in the production half). The six co-located test modules move with
   their subjects.
3. **`engine-core/src/player.rs` (5,945) → grid/broadphase | sweep-kernel |
   step-pipeline | presentation-E9 | driver-trace** — **warning (audit §4.3): the
   grid constants must move with the grid family or the `cell_grid` dependency
   inverts.**
4. **`engine-core/src/npc_memory.rs` (2,993) → wire-codec | witness-memory |
   lane-orchestration** — **warning: the ONE retention-order invariant must stay in
   exactly one place through the split.**
5. **`engine-renderer/src/vulkan/frame.rs` (4,557)** — lowest urgency (already
   internally phased with extracted seams); split only if Phase 1d work touches it
   anyway.
6. Second tier (defer unless touched by Phase 1 work): `hub.rs`, `gltf.rs` (JSON DOM
   | number-reader | glTF-subset), `persist_demo.rs`, `scene_description.rs`,
   `submission.rs`, `main.rs`.

**Split discipline:** a split lands only when a Phase 1 lane would otherwise touch a
file above ~3k lines, or when the file blocks comprehension (crossing.rs qualifies
now; the rest can ride along with feature work). This keeps Phase 0 short and avoids
gratuitous churn — the lightweight-source pillar cuts both ways.

### P0.6 — Small hardenings surfaced by the audit (each tiny, each gated)

- Adopt clippy `undocumented_unsafe_blocks = "warn"` crate-locally in engine-renderer
  (audit §13.6) and close the below-parity files.
- Add the cheap seen-set to `residency::probe_confirmed` and `pipeline::walk_chain`
  descents (audit §13.11) — makes cycle-freedom local rather than emergent.
- Move `WorkerFaultControl`/`ParkLatch` behind a `test-support` feature (audit §13.13),
  matching the RMD-03 pattern; CI keeps an artifact-absence check.
- Add carve-out wording (or table-ize) the two libm sin/cos sites
  (`collision.rs:126`, `adversary.rs:876`) — audit §13.7.
- v1 near-mask gate ordering (mask check before the 1,000-element column walks) —
  fail-closed already; this is wasted-work-on-corrupt-input only.

### Phase 0 exit criteria

Zero known stale docs (P0.1–P0.4 complete or explicitly waived by owner); crossing.rs
and audio.rs split with multiset proofs and unchanged pins; the P0.6 hardenings landed
with red→green tests; all five jobs green at the campaign-close HEAD; the campaign
record frozen in the register with the audit as its evidence base.

---

## 3. Phase 1 — foundations: the "can make a real game" triad

**Purpose:** the three capabilities without which no outside user can build a real
game on the engine. Each has a ratified in-tree direction; each lands as a campaign
with named batteries.

### 1a. Scripting — ladder step 1 (Rust-native), per FUTURE-SCRIPTING-AND-DEPS

The ratified ladder: Rust-native → Rhai → wasmi. **Recommendation:** land step 1 as
the game-logic component model — the M4 replay fixture is the first consumer (its
scripted-input hooks already exist); the M5 sample project becomes the second. The
API shape must keep scripted game logic **inside the determinism perimeter** (script
execution feeds the spine and the fingerprint; script *authoring* never does).
Batteries: scripted-vs-native double-run fingerprint identity; replay of scripted
sessions byte-identical; the scripting-hooks doc updated from "recorded, not
implemented" to measured. The Rhai/wasmi decision gate opens only when an external
users' need is measured (decision item D-2).

### 1b. Skinning — consume the R8 admission tier via glTF skinning import

The staged surface (`SkeletonAsset::new/import_sorted`, `ClipAsset`,
`compose_joint_worlds`, `skin_matrices_admitted`, `pack_pose_block_into`) has zero
in-tree consumers; the m5a importer handles static meshes only. Landing glTF skinning
(a) gives the engine animated characters, (b) closes the abstraction's
second-real-consumer requirement (AGENTS.md priority 8), (c) consumes the one
documented `#[allow(dead_code)]`. Batteries: admitted-rig pose digests pinned
cross-crate; the zero-weight-not-consulted contract's other half extended to the
imported path; the m5 sample grows an animated character.

### 1c. Deterministic physics v0 — own it, per the ratified direction

Seed from what exists: `collision.rs` (exact 2D SAT prisms, margin-projected
segment tests) and the player controller (the character-controller pattern). Scope
v0 to what games actually need first: rigid prisms with impulses, sleeping islands
(cadence-as-activity — the adversary pattern), character controllers, fixed-tick
stepping **inside the spine's fingerprint perimeter**. Determinism law unchanged:
fixed-order solving, integer-first where possible, libm-free packing, sqrt-only with
written rationale. Batteries: double-run fingerprints across solver scenarios; a
K-slope battery in body count; sleeping-island cost flat in total population.

### 1d. Renderer performance arc A

The in-tree recorded plan is the roadmap (audit §9): the four-step
`scene_contract_design.rs` migration (dynamic material count → per-pass `PassNeeds`
negotiation → second resource topology → per-set texture extents) unlocking the
swappable-shape replacement limit and the parked R7 span writes and R4 whole-object
clamp. Then the optimization landings, each with its battery **and its baseline
measured first**: bindless/descriptor indexing (collapse per-material descriptor
sets), multithreaded command recording (the phased frame pipeline is already
seam-separated), GPU-driven culling extension of `scene_culling.rs` (the counting
oracles exist — `draw_call_count`, `vertex_invocation_count` become the regression
pins). Every landing bit-compares captures against the slower path (the tie-break
law: no optimization without bit-identity proof).

### 1e. The benchmark baseline suite (before any "faster" claim)

Codify the engine's standing workloads as named, rerunnable batteries with medians
and p99 on the owner rig (the IDEA-BOARD §1 principle — the rig is the authority):
populated-corner frame p99; 10k-NPC spine tick; save/load roundtrip under a 60 Hz
frame; editor cold start; capture-digest equivalence; allocation censuses. These
become the denominators for every Phase 1d+ optimization claim, and the regression
tripwires thereafter.

**Phase 1 exit criteria:** a real game-shaped vertical slice (scripted, skinned
characters, physics interactions) built entirely through public APIs, replaying
byte-identically, with its own replay fixture; the benchmark baseline suite green and
recorded on the rig.

---

## 4. Phase 2 — engine completeness (breadth the vertical slice exposes)

Ordered by what the slice and early users actually hit:

- **Asset pipeline**: texture compression authoring (BCn first — the rig is NVIDIA;
  ASTC later), audio asset import (the mixer's S16 48 kHz device contract is the
  target format), real font loading beyond font8x8 (owner-gated: this is where the
  hand-roll-vs-dependency ladder bites — decision item D-3).
- **UI toolkit** for game-facing UI (the editor's immediate-mode patterns are the
  seed; determinism-perimeter rules apply: layout input fingerprinted only where game
  logic consumes it).
- **Renderer arc B**: clustered/tiled forward lighting, larger shadow cascades,
  the scene-graph scale-out the material-count migration enables.
- **2D support** as a first-class pass family (the glyph atlas, overlay, and
  planar-reflection machinery are reusable seeds).
- **Editor hardening**: the alpha walkthrough executed; external-tester onboarding
  docs; the location-binding UX cliff surfaced honestly in user-facing messaging
  (behavior stays owner-ruled).

## 5. Phase 3 — the differentiators (cashing the determinism moat)

- **Deterministic lockstep + rollback networking.** The moat: none of the four
  incumbents can offer cross-platform lockstep-safe simulation; our spine already
  guarantees it. Design from the replay fixture's primitives (tick fingerprints as
  sync verification; scripted-input replay as rollback). Batteries: two-process
  lockstep agreement on fingerprint streams; rollback re-simulation byte-identity;
  bandwidth per tick measured.
- **Replay-driven development UX**: time-travel debugging in the editor (scrub the
  journal, inspect world state at any tick — the crossing's snapshot/covering-track
  machinery is the backend), deterministic bug-report sharing as a first-class
  workflow.
- **Server-side replay verification / anti-cheat** as the multiplayer follow-on.

## 6. Phase 4 — platform breadth and distribution

macOS (the `macos-molvk-research.yml` findings → MoltenVK port decision), Linux
distribution polish, then mobile/console/web strictly owner-gated (each is a
dependency-and-CI commitment; consoles need partners). Alpha → beta → external
testers per ALPHA-PORTABLE's owner gates (distribution remains a §4 hard stop until
ratified). The installer question stays owner-gated post-alpha per §1e LAW.

---

## 7. What "most optimized" means here (the operational definition)

Under the tie-break law, **determinism and correctness outrank speed** — and that is
not a concession; it is the strategy (§1). "Most optimized" is therefore defined as
measured superiority on named workloads, with bit-identity preserved:

1. **Simulation**: flat per-tick cost in population, history, and world size (already
   law) — targets set per battery (e.g. p99 spine tick at 10k active NPCs on the rig;
   the exact number is a Phase 1e baseline output, not a promise made now).
2. **Rendering**: frame p99 under budget at the named scene classes on the rig;
   draw-call and instance scaling via the GPU-driven path; bounded residency (already
   law); every optimization bit-compared against the slower path.
3. **Memory**: zero allocation on all hot paths (already law, measured); VmHWM
   ceilings per workload.
4. **Footprint/startup**: exe size, cold start, editor interactive latency
   (input→present), synchronous save under a 60 Hz frame — all baseline-measured,
   then gated.
5. **Development velocity as an optimization**: deterministic replay, time-travel
   debugging, and the agent-campaign protocol are force multipliers; protecting them
   is protecting throughput.

No "faster/smaller/flatter" without the battery that proves it (unchanged law); no
optimization that sacrifices the replay product.

---

## 8. Execution protocol (how the plan runs)

- **The technical lead (this seat) owns the plan, the sequencing, and cross-lane
  arbitration; the owner ratifies decision items and gates external-facing steps.**
- **Campaigns, not heroics**: each phase item runs as a campaign of lanes
  (`ee/<lane>` branches, one writer per file per lane), exactly like the Nov 23–Dec 1
  era. The technical lead spawns dedicated orchestrator chats (per the owner's grant)
  that drive lanes through the existing relay protocol — lease/queue/resume state at
  `~/postrust-logs/review-campaign/STATE.md` — and land via PRs to main.
- **Concurrency discipline**: the checkout-sharing rules that governed this analysis
  (read-only guests, one owning session per lane) extend to orchestrators; campaign
  state lives outside the repo as today.
- **Every landing**: fmt + clippy as separate chained gates; count pins updated only
  from measured actuals with a rationale; a register row; the control-plane pointer;
  batteries named for the invariants they protect.
- **Decision discipline**: genuine trades become decision docs with
  OWNER-RATIFICATION markers; the queue never blocks on them (the standing directive).

---

## 9. Plan risks

1. **Cleanup churn vs. velocity** — mitigated by the P0.5 split discipline (splits
   ride along with feature work unless blocking comprehension).
2. **Agent-campaign drift** — the era produced 1,288 commits in nine days and closed
   two campaigns cleanly, but register/doc debt accumulated at the edges (the audit's
   five defects are exactly that class). Mitigation: P0.2 sweeps become a standing
   lane type after every campaign close.
3. **Determinism vs. optimization collisions** — resolved by the tie-break law
   (bit-identity proof or the optimization does not land); the renderer's one
   documented tolerance exception (shader reassociation) stays quarantined to
   presentation-only comparisons.
4. **Dependency creep under feature pressure** (fonts, physics, networking, consoles)
   — every addition is an owner decision against the elimination ladder
   (FUTURE-SCRIPTING-AND-DEPS); hand-roll precedents (SHA-256, collision core) are the
   default posture.
5. **The 2²⁰ traversal ceilings and `WIRE_MAXIMUM` footgun** — watch items with typed
   failures; revisit at the first long-campaign symptom (decision items D-8/D-9).

---

## 10. Immediate next actions (first landings, in order)

1. **Owner ratifies this plan + rules on decision items D-1..D-10 (§11).**
2. Campaign **cleanup-1**: P0.1 (the five doc-truth fixes) + P0.3 + P0.4 as one lane —
   small, safe, lands the audit's visible value immediately.
3. Campaign **cleanup-2**: P0.5 items 1–2 (audio.rs split, crossing.rs split) with
   multiset proofs; P0.6 hardenings as a parallel lane (different files, no overlap).
4. Campaign **foundations-1a/1b kickoff**: scripting step 1 and glTF skinning scoping
   briefs (they share no files with cleanup lanes).
5. **Phase 1e baseline suite** scheduled on the owner rig (the rig is the authority;
   IDEA-BOARD §1 pattern) before any optimization landing.
6. The standing offer from the analysis session remains available on request:
   headless execution verification (the cargo-free `ci-count-gate-selftest.sh` first,
   then a read-only spot-check subset) once the checkout is free.

---

## 11. Decision items requiring OWNER-RATIFICATION

| # | Decision | Recommendation |
|---|---|---|
| D-1 | **Goal posture**: confirm "most optimized" is pursued *within* the tie-break law (determinism/correctness outrank speed; determinism kept as the strategic moat per §1) rather than as a speed-first override | Recommended: keep the law — it is the moat, not the brake |
| D-2 | Scripting ladder timing: proceed with Rust-native step 1 now; open the Rhai/wasmi gate only on measured external need | Recommended: as stated |
| D-3 | Dependency additions the breadth phases pressure (fonts, physics sub-features, netcode transport): each case against the elimination ladder | Recommended: hand-roll-first posture, case-by-case rulings |
| D-4 | The two **unratified policies already operating on destructive persistence paths** (deletion-prefix resume Option A/B/C; prior-batch premise trust) — ratify a choice | Recommended: ratify before Phase 1 grows the write surface |
| D-5 | Scratch-key hardening (audit §12.5): accept the corrected doc (transport guard only) or strengthen the entropy source within the zero-dep pillar | Recommended: corrected doc now; revisit only if scratch transport crosses a trust boundary |
| D-6 | `CUES` hand-synced table: keep pinned, or generate the table (removing the hazard class) during the audio.rs split | Recommended: generate during the split |
| D-7 | Audio NaN gates (audit §12.2): doc-scope only, or the counted-refusal hardening | Recommended: the hardening (matches the crate's fail-visible pattern) |
| D-8 | `WIRE_MAXIMUM`/v2-anchor affordability: leave the documented default and enforce `restore_with_limits` at composition boundaries by convention, or make limits mandatory at the crossing | Recommended: leave open until the v2 anchor lands; then mandatory |
| D-9 | 2²⁰ traversal ceilings: keep as watch item or raise/configure with measured rationale | Recommended: watch item; revisit at first long-campaign symptom |
| D-10 | Phase ordering confirmation: cleanup → triad → breadth → differentiators → platforms (vs. pulling networking earlier) | Recommended: as ordered; networking may pull forward one phase if a co-development partner appears |

---

*Consumes `GLMDec2Audit.md` (the factual record). Inherited law: repo-root
`AGENTS.md`. On ratification: control-plane pointer + decision rulings land as the
first housekeeping commit of the cleanup campaign.*
