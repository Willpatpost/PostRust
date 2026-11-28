# T10 — The Oversized-Object Lane: Design

**Author:** T10 design lane (glm-5.3-w4a8 subagent, subordinate to the ODU
orchestrator session)
**Status:** COMPLETE — source-cited design for orchestrator review; no source
edits made (read-only lane).
**Read base:** worktree `/home/coder/PostRust-worktrees/t10`, branch
`ee/overnight-t10-oversized-design`, base `f82666f`. **All player.rs / combat.rs
line numbers below cite this tree** (the audit's `554–635` / `622–705` were
taken at `096f8d9`; the tree moved through the Q01/Q02/Q09 landing `bce11d3`,
the CA-05/CA-06 landing `838a304`, and the T08/T09 waves — every cited region
was re-resolved individually for every claim).
**Scope:** strict-audit-IV finding T10 (S1; Q01/A10/B06) — the oversized lane
is bounded per object, not localized over many large objects.
**Constraints honored:** DESIGN ONLY — no file under `crates/` was touched; no
cargo commands run (read-only analysis; cost claims are data-structure
reasoning over the cited code, labeled [estimate] where they are estimates and
[measured] where a recorded battery row exists — the R07/CA-17 convention); no
new dependencies; no universal index (the charter's bar, §2.3 of the P2
design); no change to the 64-cell cap, the gates, the fail-closed domain
rules, or the re-sort discipline proposed here — the mechanism work is staged
behind a measured warrant gate (the T09 precedent), and the one landing this
design unconditionally proposes (stage 1) is measurement only.

---

## 0. Thesis

Q01 gave both uniform grids a **bounded construction**: a collider covering
more than `GRID_OVERSIZED_CELL_LIMIT` = 64 cells (`player.rs:238`) is stored
on a dedicated oversized list as ONE resident entry (`StaticGrid::oversized`,
`player.rs:452`; `CombatantGrid::oversized`, `combat.rs:612`), so no finite
in-domain collider can amplify the grid's memory or build time — the resident
bound (cap + 1) × collider count, proven by the cell-map-identical control
(`player.rs:4466`). That closed Q01's named amplification. What it did NOT
close — the audit's T10 row, correctly — is **locality over the oversized
population itself**: `candidates()` appends the ENTIRE oversized list to every
query's candidate set before the re-sort (`player.rs:626`, `combat.rs:693`),
so a world with K oversized colliders pays O(K) candidate appends, O(K)
narrow-phase pretests, and an O((m+K) log(m+K)) sort **per query, regardless
of where the query is** — a megastructure 2 km away costs the local player
sweep exactly as much as one overhead. The lane is bounded **per object**, not
localized **over many large objects**. Three adjacent shapes complete the
finding: (a) the fail-closed poison is **whole-world** — one VALID
out-of-domain collider (`|cell| ≥ 2^21`, i.e. `|coord| ≥ 4,194,304 m`) puts
`BroadPhase::Unusable` (`player.rs:386`) / `CombatPhase::Unusable`
(`combat.rs:734`) on the entire world/roster, permanently, with no telemetry
distinguishing a 9-collider linear world from a 100k-collider poisoned one;
(b) the `GRID_CELL_WASTE_FACTOR` = 4 crossover guard bounds cells **walked**,
not candidates **gathered** — a dense bucket hands the query the whole
population from a handful of cells (the Q09 cluster row: dep_hit 2 allocs,
30,552 B at 2,048 colliders — `tests/spatial_query_allocations.rs:70`); (c)
the whole apparatus exists for megastructure / terrain / large-world
workloads **that do not exist anywhere in the tree** — every shipped world
sits below the 128-collider gate (the Q09 disposition's own statement), so
the grid arms never run in production at all, K = 0 in every measured row,
and the largest shipped collider (the encounter courtyard's 26 m perimeter
wall, `encounter_demo.rs:110–152`) covers ~28 cells — under the cap even if
the grid were active.

This design's obligation is therefore honest in both directions: the scaling
slope is real (the fan-out is structurally O(K) per query; the poison is
structurally whole-world; the dense bucket is structurally unguarded), and
**no current workload exercises any of the three shapes at a scale where they
cost anything**. The recommendation follows the T09 precedent's shape:
**stage 1 lands the audit's measurement matrix unconditionally** (zero
production change), and the mechanism — pre-selected below as the **coarse
oversized grid** (a second-level uniform grid over the oversized population,
the landed code instantiated twice) — lands **only if the matrix shows a
workload shape a composition could plausibly present where the current arm is
materially worse than linear**. PARK with the matrix recorded is a legitimate
outcome, not a failure (T09 §7/§8's own words). The hierarchical BVH stays
deferred behind the P2 design's §2.6 trigger, extended with the K-row this
design adds; the poison-localization and partition-local-frame halves are
parked behind a large-world workload trigger, and the frames change is
owner-scope regardless (T21's own ruling shape).

---

## 1. The current-cost census (labeled estimates)

### 1.1 The mechanism as it stands (cited)

The oversized lane today, both grids identically:

* **Admission** (`StaticGrid::insert`, `player.rs:554–595`;
  `CombatantGrid::insert`, `combat.rs:632–665`): validate finiteness on the
  RAW corners, sort per axis, map to inclusive cell spans; compute the
  covered-cell product with checked multiply; **over the 64 cap or overflow →
  ONE oversized entry** (push `(is_rotated, index)` / `position`); at or under
  the cap → per-cell entries. Returns `false` (→ poison) only for non-finite
  or out-of-domain AABBs — the domain rules win over the oversized list.
* **Residency**: `oversized: Vec<(bool, u32)>` (`player.rs:452`) /
  `Vec<u32>` (`combat.rs:612`), insertion order, never deduplicated against
  the cells (an oversized collider is in NO cell, so each oversized entry
  appears in the candidate set exactly once).
* **Consultation** (`candidates()`, `player.rs:615–632`; `combat.rs:682–697`):
  walk the query's cell spans row-major, extend from every occupied cell,
  **`entries.extend_from_slice(&self.oversized)`** — the whole list, every
  query — then `sort_unstable()` to (list, index) / slice order, `dedup()`.

The Q01 landing's own value derivation (`player.rs:225–237`) states the trade
exactly: "an oversized collider costs every query one extra candidate
evaluation (the list is universally consulted)". T10 is the observation that
this trade is per-collider linear in K with no locality term — correct at
K ∈ {0, 1, 2}, structurally degenerate at K → O(N).

### 1.2 The oversized fan-out per query [estimate — unmeasured at K > 2]

Per query through a grid arm, with W = walked cells, m′ = pre-dedup gathered
cell entries, m = post-dedup local candidates, K = oversized list length,
N = total colliders:

| component | cost | vs the linear path (N evaluations, 0 allocs) |
|---|---|---|
| cell walk | W hash lookups (W ≤ 4·N by the waste guard) | absent |
| gathering | m′ entry copies (m′ ≤ Σ per-cell lengths) | absent |
| **oversized append** | **K entry copies — every query** | absent |
| sort | (m′ + K)·log₂(m′ + K) tuple comparisons | absent |
| dedup | (m′ + K) comparisons | absent |
| narrow phase | (m + K) pretests/evaluations | N evaluations |
| allocation | 1+ `Vec` grows (Q09: 1–14 allocs, 16–262 kB at the battery shapes) | 0 |

[estimate, from the battery medians' per-collider deltas] a narrow-phase
candidate evaluation costs ~15–70 ns pod-observational; a sort comparison of
an 8-byte `(bool, u32)` tuple ~2–5 ns. The grid arm therefore stays a win
while (m + K) remains a small fraction of N **and** the sort stays below the
saved evaluations — and degenerates past the linear path when K + m → N: the
arm then performs the linear path's own evaluation count **plus** the sort,
plus the per-query allocations, plus the hash walk, with **no guard firing**
(the waste guard compares walked cells to population, never gathered
candidates — §1.4).

Concrete per-tick shape [estimate]: at 1,000 movers × 1 sweep/tick (the E-8
full-lane shape) against a megastructure world with K = 1,024 oversized
slabs and a local population of ~500, every sweep appends and pretests all
1,024: ~1000 × (1024 × ~60 ns + ~10k sort comparisons × ~3 ns) ≈ **~65–90
ms/tick of pure fan-out** — versus a localized lane's ~0 (the slabs are 2 km
away). At K = 64 the same arithmetic is ~4–6 ms/tick; at K = 8, ~0.5 ms/tick.
The crossover where the fan-out alone exceeds a tick's whole locomotion
budget (E-8: the near lane at 1,000 movers is ~0.4 ms/tick mixed) sits
somewhere in K ≈ 32–128 at that query volume [estimate — exactly the number
the stage-1 matrix measures, not asserts].

### 1.3 The sort/dedup cost [estimate, anchored measured]

The re-sort is the discipline that makes any candidate source bit-identical
to the linear walk — it is not negotiable (§2). Its cost is
O((m′ + K) log(m′ + K)) per query. Measured anchors: the city-block diag_ray
at 2,048+ colliders gathers ~2,044 candidates → 9 allocs, 16,352 B, and the
combat diagonal at 32,768 → 14 allocs, 262,128 B, 13.3 ms vs linear 2.86 ms
(the B06-recorded honest waste row — the waste guard's crossover served that
band through the grid arm). [measured, Q09 table,
`tests/spatial_query_allocations.rs:66–81`] Those rows are the **m-dominated**
arm; the K-dominated arm (large m′ replaced by large K) has **no measured
row at all** — the only code paths that exercise K > 0 are the two
oversized-equivalence batteries at K = 2 (`player.rs:4418`, `player.rs:4539`).

### 1.4 The dense-bucket shape [measured row; structural gap]

The cluster fixture (every collider inside a few cells,
`spatial_query_allocations.rs:295–307`) demonstrates the gap: dep_hit gathers
~N candidates from a handful of walked cells (2 allocs, 30,552 B at N =
2,048) — the waste guard (`walked > 4 × population → linear`,
`player.rs:755`, `combat.rs:910`) bounds W, never m′. A collider occupying ≤
64 cells can still sit in ONE cell shared with the whole population. This is
the audit's "query cell-walk waste factor limits visited cells, not
duplicate candidate entries in dense buckets" — a recorded observation
today (the row exists, no shipped workload resembles it), and a stage-1
matrix row formally.

### 1.5 The poison-fallback shape [cited]

One VALID collider with `|cell| ≥ 2^21` on any axis (or any non-finite face)
fails `grid_cell_span` → `insert` returns `false` → the build returns `None`
→ `BroadPhase::Unusable` (`player.rs:725–727`) — **permanently** (colliders
never leave the world; the write-once analysis, `player.rs:343–347`), and
**every** query on that world takes the exact linear path forever. The
combat twin is per-roster (`CombatPhase::Unusable`, `combat.rs:873`).
Correctness is intact — fail-closed onto the bit-identical linear path is
the design's own discipline — but:

* the blast radius is the whole world: 100k well-formed colliders lose their
  localization because ONE is out-of-domain;
* it is silent: `Unusable` is a private enum arm with no public telemetry
  (`player.rs:386` — only the crate's own tests observe it,
  `player.rs:4294–4310`); a composition cannot distinguish "small world,
  linear by gate" from "huge world, linear by poison";
* it is unreachable in every shipped world (all far below the gate — they
  are linear by gate anyway) and reachable only in large-coordinate worlds
  that do not exist.

Note the adjacent fact for honesty: `with_bounds` (`player.rs:657`) is NOT a
grid collider (movement bounds only) — bounds cannot poison; only pushed
colliders can.

### 1.6 The workload census (who runs any of this today)

* **Static grid**: gate `GRID_COLLIDER_GATE` = 128 total colliders
  (`player.rs:154`). Shipped worlds: the encounter courtyard is 7 boxes + 2
  rotated prisms + bounds (`encounter_demo.rs:219–231`); the combat demo's
  courtyard is 10 solid boxes; the corner/garage/player demos are the same
  tens. The Q09 disposition states it: "every shipped world sits below the
  128-collider gate" — **the grid never activates in any shipped
  configuration**. It activates only in tests/batteries at ≥ 128.
* **Combat index**: engine gate `COMBAT_INDEX_GATE` = 128
  (`combat.rs:484`); the composition's own adoption gate is roster ≥ 2,048
  AND ≥ 32 queries per stable revision (`combat_adoption.rs:152,180`), and
  the real query counts are 1 (press), 1 (sight probe), 5 (spread volley) —
  **the index never builds in production** [cited,
  `combat_adoption.rs`'s own table].
* **Census index** (the D-family sibling): `MEMORY_POPULATION` = 24
  (`npc_memory_lane.rs:73`) — `census_index_advisable` is false at every
  shipped call (T11's own observation).
* **K, the oversized population**: 0 in every shipped world (nothing
  activated), 0 in every battery fixture (city-block, cluster, battle
  rosters — all small boxes), 2 in the equivalence batteries. **The largest
  shipped collider — the courtyard's 26 m × 3 m × 0.3 m perimeter wall —
  covers ~28 cells at the 2 m cell: under the cap.** No megastructure,
  terrain, or large-world workload exists anywhere in the tree.
* **The poison**: no shipped world can reach it (linear by gate); no battery
  world reaches it at scale (the poison tests are correctness witnesses at
  tiny sizes, `player.rs:4294–4310`, `combat.rs:2430`).

### 1.7 The census verdict

The three shapes T10 names are all structurally real (§1.2, §1.4, §1.5) and
all **unexercised**: K = 0 everywhere the grids run, the grids run nowhere
production-shaped, the poison is unreachable in every shipped world, and the
dense cluster is a recorded adversarial row, not a workload. Per the audit's
own scaling framing ("This is not an objection to the correct current
fallback; it is a scaling obligation for megastructures, terrain and large
worlds") and the T09 precedent (stage 1 measures; PARK is legitimate), the
obligation discharges as: **the measurement matrix first, the mechanism
behind a warrant gate.**

---

## 2. What any mechanism must preserve (the invariant set)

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
4. **The allocation pins** — `spine_allocations` (18, 6880) / (9, 3024) and
   the Q09 PINNED zero rows (linear arms 0 allocs; census warm 0) green and
   unmoved; any grid-arm row movement is re-measured and recorded (the
   companion-correction discipline), never silent.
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

## 3. The mechanism comparison

The audit's four candidates, each specified enough to be falsifiable. Axes:
complexity, memory per collider, total index budget, fallible build, typed
admission, no false negatives, canonical tie order — plus the query cost at
the three pathology shapes (K-dominated / dense / poison) and the
small-workload tax.

### 3.1 Hierarchical BVH (over the oversized lane, or wholesale)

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

### 3.2 Coarse oversized grid (the two-level grid)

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

### 3.3 Per-region independent fallback (poison localization)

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

### 3.4 Partition-local frames (the large-world numerical architecture)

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

### 3.5 The comparison table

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

## 4. The recommendation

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

## 5. The test plan (the audit's matrix, made concrete)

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

## 6. The staged landing plan (the allocation pins untouchable)

**Stage 1 — the matrix (commit 1; zero production change).** The battery
rows above in the in-crate scaling battery + the Q09 census binary's table
extension; the cost-model doc row (the module docs' oversized paragraphs)
gains the measured K-slope; the register's T10 row moves to
measured-pending-warrant. **Gates**: every existing battery green; the
allocation pins (spine (18, 6880) / (9, 3024); the Q09 PINNED zero rows)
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

## 7. Honest limits (what only measurement settles, and what this design refuses to claim)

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
