//! Static geometry, broad phase and narrow-phase player queries.
use super::{PlayerConfig, SKIN};

use crate::cell_grid::{TwoLevelGrid, coarse_query_spans, query_spans};
use crate::collision::{RotatedCollider, segment_rotated_hit};
use std::cell::{RefCell, RefMut};
/// The static broad phase's collider-count gate (P2 L5): worlds whose
/// TOTAL collider count (the axis-aligned list plus the rotated list
/// — the population every linear query walks) is below this take the
/// exact existing linear paths, bit-identical, forever; at or above
/// it the persistent uniform grid serves every query arm its
/// candidates. 128 is the design's initial gate
/// (docs/engineering-excellence/designs/P2-simulation-spatial.md
/// §2.2, swept 2026-11-29, recoverable at `8760724`), a
/// measurement-pinned placeholder, not fashion: the E-8
/// locomotion isolate shows collision queries are already ~½ the
/// near lane's cost at 1000 movers against a tiny world, so the
/// one-time static build amortizes over the per-tick per-mover query
/// load at far smaller collider counts than a single-query world
/// would — while the E-8 census/tick numbers show the linear scan is
/// the cost/benefit optimum at every current demo world (tens of
/// colliders). The grid exists for the scaling slope the flat E-8
/// tick line hides.
pub const GRID_COLLIDER_GATE: usize = 128;

/// The uniform grid's cell edge (m) — the design's "cell size ~ query
/// extent" derivation over the static family's extent census: the
/// per-tick mover queries (the hot family: player and NPC boxes,
/// extents ~0.6–2.4 m including one tick's travel and the [`SKIN`]
/// margin) sit at the upper end, and every other family-S extent
/// (reach 2.5 m, camera pull-in ~4.5 m) is within the ~one decade
/// the design records. A power of two, so the
/// `coordinate / GRID_CELL_SIZE` division is EXACT in f32 (no
/// rounding in the cell mapping — the determinism discipline). The
/// value is a cost knob only: the grid is conservative for ANY cell
/// size, because insertion covers each collider's full world AABB
/// and every query walks the full conservative extent of its own
/// geometry.
pub const GRID_CELL_SIZE: f32 = 2.0;

/// The cell-index domain bound: |cell| < 2²¹ on every axis (the
/// design's §2.2.6 numerical-domain contract, mirroring `perceive`'s
/// fail-closed radius gate). With [`GRID_CELL_SIZE`] this admits
/// world coordinates out to ±4,194,304 m — far beyond any
/// region-local world. A collider whose AABB is non-finite or maps
/// outside this domain poisons the whole broad phase (fail-closed):
/// the world keeps the exact linear paths, so behavior is
/// bit-identical by fallback rather than silently degrading. A QUERY
/// extent outside the domain fails the same way, per query.
pub const GRID_CELL_LIMIT: i32 = 1 << 21;

/// The cell-walk crossover factor (the DDA stand-in): when a query's
/// conservative extent spans more than this many cells PER COLLIDER
/// in the world, the cell walk alone outcosts the linear path's
/// per-collider evaluations (the per-item constants are comparable —
/// one hash lookup vs one slab/SAT test), so the query takes the
/// exact linear path. This is the design's own §2.6 waste trigger
/// number ("> ~4× the ray's true cell crossings"), applied per query
/// against the measured population instead of per world — the
/// documented class it keeps linear is the LONG DIAGONAL RAY over a
/// small world (a 120 m diagonal spans ~3.7 k cells: linear below
/// ~1 k colliders, grid above, crossover decided by this guard, not
/// by a fixed threshold). Bit-identity holds either way (the guard's
/// fallback IS the linear path); the DDA refinement replaces it if
/// measurement ever shows the guard engaging on a workload that
/// matters.
pub const GRID_CELL_WASTE_FACTOR: u64 = 4;

/// The per-collider cell-occupancy cap (Q01 — the bounded-construction
/// contract): a collider whose world AABB covers more than this many
/// grid cells is OVERSIZED — it leaves the base grid and enters the
/// TWO-LEVEL lane (SIM-08): the COARSE grid first (at
/// [`GRID_OVERSIZED_CELL_SIZE`], under this same cap at the coarse
/// scale — the localized lane), and the capped RESIDUAL list for a
/// collider still beyond the coarse cap (ONE resident entry,
/// universally consulted). The cap applies per level, and a collider
/// is resident at exactly ONE level, so conservative correctness is
/// preserved exactly (an in-caps collider is always found by the
/// queries whose conservative extent overlaps it; a residual collider
/// is always a candidate), the same re-sort-to-insertion-order
/// discipline applies at every level, and results stay bit-identical
/// to the linear path; the oversized-equivalence and coarse-level
/// batteries pin this, order ties included.
///
/// THE BOUND this cap establishes: total resident grid entries ≤
/// ( [`GRID_OVERSIZED_CELL_LIMIT`] + 1 ) × total collider count —
/// each in-cells collider contributes at most the cap's worth of
/// entries, each coarse-resident collider at most the cap's worth of
/// coarse entries, each residual collider exactly one. Without it, a
/// single finite, IN-DOMAIN collider (e.g. one spanning ±4,000,000 m
/// on every axis — well inside the [`GRID_CELL_LIMIT`] coordinate
/// domain) covers ~6.4×10¹⁹ cells and the insertion loop amplifies
/// one collider into more cell entries than could ever be allocated:
/// the amplification Q01 names. The cap does NOT replace the
/// fail-closed domain rules: a collider that is non-finite or maps
/// outside the cell domain still poisons the broad phase (the linear
/// arms consult raw NaN faces, so no grid can conservatively cover
/// them); only a collider that is finite, in-domain, AND beyond the
/// cap becomes oversized.
///
/// THE VALUE (a cost knob, like [`GRID_CELL_SIZE`]): the shipped and
/// fixture geometry census tops out at 3×3×3 = 27 covered cells (a
/// 3 m footprint, 4 m tall block straddling cell boundaries at the
/// 2 m cell size); 64 admits more than double that margin, so no
/// real collider changes behavior. Beyond the cap a collider is
/// geographically structural — an arena wall, a terrain slab — the
/// class the coarse level exists to localize (and the residual list
/// exists to bound). The trade the knob sets: an in-caps collider
/// costs memory and build work proportional to its coverage, an
/// oversized collider costs the coarse level's smaller census, a
/// residual collider costs every query one extra candidate
/// evaluation (the residual list is universally consulted).
/// 64 puts that trade where a collider must span roughly 8× the hot
/// query extents (the 0.6–2.4 m mover family) before it becomes
/// coarse-resident instead of cell-localized.
pub const GRID_OVERSIZED_CELL_LIMIT: u64 = 64;

/// The coarse level's stratum factor (SIM-08): the second grid over
/// the oversized population uses cells
/// [`GRID_CELL_SIZE`] × this factor wide. A power of two, so the
/// `coordinate / GRID_OVERSIZED_CELL_SIZE` division is EXACT in f32
/// (the same determinism discipline as [`GRID_CELL_SIZE`]).
///
/// THE MECHANISM (the audit's design): colliders beyond
/// [`GRID_OVERSIZED_CELL_LIMIT`] base cells are NOT stored on one
/// flat universally-consulted list (the audit's measured pathology:
/// a local segment query's median went 65 ns at K=0 → 2,941 ns at
/// K=1,024 remote 400 m slabs, ~45×, because every query appended
/// and pretested every remote slab). They go to a SECOND, coarser
/// uniform hash grid under the SAME 64-cell cap discipline at the
/// coarse scale; a collider still spanning more than the coarse cap
/// (the whole-domain class — coverage that overflows the checked
/// product or exceeds 64 coarse cells) goes to the capped RESIDUAL
/// list, ONE resident entry, universally consulted. Every query
/// walks BOTH levels' cells under its own conservative extent and
/// the residual list, then performs the SAME single re-sort to
/// (list, index) insertion order — the canonical order the narrow
/// phases have always seen, restored before the narrow phase runs
/// (the determinism bar; the coarse-level batteries pin
/// bit-identity and the order tie at K=64).
///
/// THE VALUE (a cost knob, pinned from the lane's measurement
/// matrix): 8 puts the coarse cell at 16 m — the audit's own 400 m
/// slabs cover 26 coarse cells (coarse-localized, zero residual in
/// the measured row), a 2 m street probe walks one to two coarse
/// cells per axis (a handful of hash lookups, empty near a remote
/// slab row), and the residual threshold lands at ~1 km spans
/// (2⁶ coarse cells × 16 m) — beyond every authored world's largest
/// collider (the encounter courtyard's 26 m wall covers ~28 BASE
/// cells, under the base cap: the coarse level is empty in every
/// shipped world, and no authored result changes). Larger strata
/// push more genuinely-huge geometry into the coarse grid but
/// enlarge the dense-bucket radius one level up (colliders within
/// ~cell-size distance of a query share its coarse cells); smaller
/// strata shrink that radius but overflow terrain-scale slabs into
/// the residual tail sooner. The measured matrix (the lane report)
/// shows 8 flat in K at the audit's shape.
pub const GRID_OVERSIZED_CELL_STRATA: u32 = 8;

/// The coarse level's cell edge (m):
/// [`GRID_CELL_SIZE`] × [`GRID_OVERSIZED_CELL_STRATA`] — 16 m, a
/// power of two (exact f32 division), reusing
/// [`GRID_CELL_LIMIT`]'s cell-index domain (a coarse cell index is
/// at most the base cell index's magnitude, so every base-in-domain
/// coordinate is coarse-in-domain too — no new poison surface).
pub const GRID_OVERSIZED_CELL_SIZE: f32 = GRID_CELL_SIZE * GRID_OVERSIZED_CELL_STRATA as f32;
/// One axis-aligned static collider. `min`/`max` are the box corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaticCollider {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl StaticCollider {
    /// A box from a center-bottom base, a full footprint width, and a
    /// height — the same parameters `scene.rs`'s cube builders use, so
    /// the collidable world can mirror the visible one box for box.
    pub fn from_base(base: [f32; 3], footprint: f32, height: f32) -> StaticCollider {
        let half = footprint / 2.0;
        StaticCollider {
            min: [base[0] - half, base[1], base[2] - half],
            max: [base[0] + half, base[1] + height, base[2] + half],
        }
    }
}

/// The static collision world: axis-aligned boxes, yaw-rotated boxes
/// (Cycle 4 C — see [`crate::collision`]), a ground plane, optional
/// bounds. This is the reusable query contract — a future physics
/// backend implements the same queries.
///
/// The static broad phase (P2 L5): `grid` holds the persistent
/// uniform grid over both collider lists, activated when the total
/// collider count reaches [`GRID_COLLIDER_GATE`]. It is maintained
/// incrementally by the static builders. One optional moving AABB
/// lives in list order but outside the static index. Every grid
/// query includes that slot, even across cell or domain boundaries.
#[derive(Debug, Clone, Default)]
pub struct CollisionWorld {
    colliders: Vec<StaticCollider>,
    moving: Option<usize>,
    rotated: Vec<RotatedCollider>,
    bounds: Option<StaticCollider>,
    /// Whether a [`CollisionWorld::with_bounds`] call was refused by
    /// the admission validation (non-finite or inverted bounds —
    /// never installed). Queryable through
    /// [`CollisionWorld::bounds_refused`]; every [`super::step_player`]
    /// against a refused-bounds world is refused fail-closed
    /// ([`super::StepOutcome::bounds_invalid`]).
    bounds_refused: bool,
    ground_y: f32,
    /// The static broad phase. `Off` below the gate (and for the
    /// empty default), `Grid` once activated, `Unusable` when a
    /// collider's AABB is non-finite or outside the
    /// [`GRID_CELL_LIMIT`] domain (permanently — the poisoning
    /// collider never leaves).
    grid: BroadPhase,
}

/// The static broad phase state. The grid is a LOOKUP STRUCTURE ONLY
/// — it is never iterated: every query walks the cells under its own
/// conservative extent in canonical row-major order, collects the
/// candidate entries, and re-sorts them to (list, index) collider
/// insertion order before the unchanged narrow phases run. The
/// re-sorted candidate sequence is then exactly the linear walk's
/// iteration order restricted to a conservative SUPERSET of the
/// colliders that can affect the result — which is why every result
/// and every tie is bit-identical to the linear path (the P2
/// design's determinism trick; the skipped colliders are provable
/// no-ops because every accumulator update rule is strict-<). The
/// two-level cell machinery itself is the shared private
/// [`crate::cell_grid`] module (CORE-09, nov29audit — the combat
/// index's twin and this grid's machinery deduplicated); this
/// family adds the per-axis sort-and-validate preamble and the
/// REUSABLE candidate scratch around it.
#[derive(Debug, Clone, Default)]
enum BroadPhase {
    /// Below [`GRID_COLLIDER_GATE`] (or the empty default): every
    /// query takes the exact existing linear path.
    #[default]
    Off,
    /// The persistent uniform grid over both collider lists.
    Grid(StaticGrid),
    /// Activation was attempted but a collider's AABB is non-finite
    /// or outside the [`GRID_CELL_LIMIT`] domain — permanently linear
    /// (fail-closed; colliders never leave, so the poisoning AABB
    /// never leaves either).
    Unusable,
}

/// The static grid: the shared two-level oversized-grid machinery
/// (CORE-09, nov29audit — the combat index's twin and this grid's
/// machinery deduplicated into the private [`crate::cell_grid`]
/// module) over this family's `(is_rotated, collider index)`
/// entries, plus the REUSABLE candidate scratch. The uniform grid
/// is OCCUPIED cells only (a hash grid — no dense world-space
/// allocation, the galaxy rule), each carrying the collider
/// entries inserted into it, in insertion order (push, never
/// sorted — the candidate re-sort relies only on the indices, but
/// keeping the per-cell lists in insertion order makes the
/// construction itself canonical), plus the TWO-LEVEL oversized
/// lane (Q01's bounded construction, localized by SIM-08):
/// colliders covering more than [`GRID_OVERSIZED_CELL_LIMIT`] cells
/// go to the COARSE grid — a second occupied-only hash grid at
/// [`GRID_OVERSIZED_CELL_SIZE`] under the same cap — and colliders
/// still beyond the coarse cap go to the capped RESIDUAL list, one
/// resident entry each, universally consulted (the shared
/// machinery's own contract is documented on
/// [`crate::cell_grid::TwoLevelGrid`]).
#[derive(Debug, Clone, Default)]
struct StaticGrid {
    /// The shared two-level machinery (cells + coarse + residual).
    grid: TwoLevelGrid<(bool, u32)>,
    /// The REUSABLE candidate scratch (F-1, the bc5 optimality
    /// finding — the engine's own CensusIndexScratch /
    /// `scratch_follow_ups` caller-owned-reusable-buffer discipline,
    /// applied to its hottest funnel): every query's candidate
    /// gather CLEARS AND REFILLS this one buffer in place, capacity
    /// retained across queries — once warm, a query allocates
    /// NOTHING (the GrowthWindow per-query-`Vec` class eliminated
    /// from the movement tick's broad phase). Interior mutability
    /// (`RefCell`) because every funnel is `&self` (the public query
    /// contract is frozen; the allocation census measures exactly
    /// these signatures): the guard is borrowed for exactly the
    /// candidate walk of one query, and no narrow phase ever
    /// re-enters a world query, so the borrow is exclusive by
    /// construction. No `CollisionWorld` crosses a thread anywhere
    /// in the workspace (grep-verified; the persist worker and
    /// soak-writer threads carry engine-persist payloads only), so
    /// single-threaded access is the only access — the `RefCell` is
    /// a compile-time `!Sync` declaration of exactly that contract.
    scratch: RefCell<Vec<(bool, u32)>>,
}

/// The full-grid build over both lists (the gate-crossing path and
/// the test forcing path share it). `None` when any collider's AABB
/// is non-finite or outside the cell domain (fail-closed — the world
/// keeps the exact linear paths).
fn build_static_grid(
    colliders: &[StaticCollider],
    rotated: &[RotatedCollider],
    moving: Option<usize>,
) -> Option<StaticGrid> {
    let mut grid = StaticGrid::default();
    for (index, col) in colliders.iter().enumerate() {
        if moving == Some(index) {
            continue;
        }
        if !grid.insert(false, index as u32, col.min, col.max) {
            return None;
        }
    }
    for (index, col) in rotated.iter().enumerate() {
        let aabb = col.world_aabb();
        if !grid.insert(true, index as u32, aabb.min, aabb.max) {
            return None;
        }
    }
    Some(grid)
}

impl StaticGrid {
    /// Inserts one collider's entry into every cell its world AABB
    /// covers — the static family's OWN preamble around the shared
    /// two-level residency decision
    /// ([`crate::cell_grid::TwoLevelGrid::insert`], CORE-09: the
    /// oversized lane, the checked coverage products, and the cell
    /// insertion loops live there). The AABB is sorted PER AXIS
    /// first: the linear narrow phases consult INVERTED
    /// `StaticCollider` literals too (an inverted interval can still
    /// overlap a straddling query box), so the grid must cover the
    /// sorted span — the conservative enclosure of every face value
    /// any linear arm can read. Finiteness is validated on the RAW
    /// corners BEFORE the sort — `f32::min`/`f32::max` swallow NaN,
    /// which would silently map a non-finite collider onto the other
    /// corner's cells while the linear arms still consult its raw NaN
    /// faces. Returns `false` when the AABB is non-finite or outside
    /// the cell domain (the caller poisons the broad phase,
    /// fail-closed) — the domain rules win over the oversized list,
    /// because no cell span can conservatively cover a raw NaN face
    /// or an out-of-domain coordinate the linear arms still read.
    fn insert(&mut self, rotated: bool, index: u32, min: [f32; 3], max: [f32; 3]) -> bool {
        // The per-axis sort-and-validate preamble: raw finiteness
        // first (the NaN-swallow guard above), then the sorted
        // interval the shared machinery covers.
        let mut lo = [0.0f32; 3];
        let mut hi = [0.0f32; 3];
        for axis in 0..3 {
            if !min[axis].is_finite() || !max[axis].is_finite() {
                return false;
            }
            lo[axis] = min[axis].min(max[axis]);
            hi[axis] = max[axis].max(min[axis]);
        }
        self.grid.insert((rotated, index), lo, hi)
    }

    /// The conservative candidate set for precomputed query cell
    /// spans at BOTH levels (SIM-08) — the static family's
    /// REUSABLE-scratch wrapper around the shared canonical walk
    /// ([`crate::cell_grid::TwoLevelGrid::candidates_into`],
    /// CORE-09: the row-major base and coarse walks, the residual
    /// extension, the single re-sort, and the dedup live there; the
    /// walk's own contract — the coarse spans from the same raw
    /// extent, the monotone no-false-negatives argument, the
    /// bit-identity superset argument — is documented on it). The
    /// gather runs into the grid's REUSABLE scratch (F-1, the
    /// `CensusIndexScratch` discipline): cleared and refilled in
    /// place, capacity retained — once warm, a query allocates
    /// nothing — and returned as a borrow guard the caller walks
    /// while it holds (one query at a time; no narrow phase
    /// re-enters). The buffer CONTENT is byte-for-byte the sequence
    /// the per-query `Vec` produced: the same walks, the same
    /// single re-sort, the same dedup — the determinism pin is the
    /// ORDER, and the order is untouched.
    fn candidates(
        &self,
        spans: [(i32, i32); 3],
        coarse_spans: [(i32, i32); 3],
    ) -> RefMut<'_, Vec<(bool, u32)>> {
        let mut entries = self.scratch.borrow_mut();
        entries.clear();
        self.grid.candidates_into(spans, coarse_spans, &mut entries);
        entries
    }
}

impl CollisionWorld {
    /// A world whose floor sits at `ground_y`.
    pub fn new(ground_y: f32) -> CollisionWorld {
        CollisionWorld {
            colliders: Vec::new(),
            moving: None,
            rotated: Vec::new(),
            bounds: None,
            bounds_refused: false,
            ground_y,
            grid: BroadPhase::Off,
        }
    }

    /// Adds one box (see [`StaticCollider::from_base`]).
    pub fn with_box(mut self, base: [f32; 3], footprint: f32, height: f32) -> CollisionWorld {
        self.colliders
            .push(StaticCollider::from_base(base, footprint, height));
        self.grid_after_push(false);
        self
    }

    /// Adds movement bounds: the player box stays inside this region,
    /// clamped at the faces with outward velocity zeroed. The bounds
    /// are validated at admission — [`RotatedCollider::new`]'s
    /// refusal shape, never a panic: every component finite, and
    /// `min <= max` on every axis (an inverted axis is a
    /// negative-extent degenerate region, the bounds analog of the
    /// collider's non-positive half-extent refusal). Invalid bounds
    /// are REFUSED, never installed: the world keeps its prior
    /// bounds, records the refusal ([`Self::bounds_refused`]), and
    /// every [`super::step_player`] against a refused-bounds world is
    /// itself refused BEFORE any state mutation, reporting
    /// [`super::StepOutcome::bounds_invalid`] — fail closed (CORE-07,
    /// nov29audit: NaN bounds previously failed OPEN, clamping
    /// silently disabled and the player walked out of the world;
    /// inverted bounds double-clamped into a phantom wall).
    pub fn with_bounds(mut self, min: [f32; 3], max: [f32; 3]) -> CollisionWorld {
        let valid = min.iter().all(|v| v.is_finite())
            && max.iter().all(|v| v.is_finite())
            && (0..3).all(|axis| min[axis] <= max[axis]);
        if valid {
            self.bounds = Some(StaticCollider { min, max });
        } else {
            self.bounds_refused = true;
        }
        self
    }

    /// Adds a collider in general (rectangular) form — walls and other
    /// non-square geometry the square-footprint builder cannot express.
    pub fn with_collider(mut self, collider: StaticCollider) -> CollisionWorld {
        self.colliders.push(collider);
        self.grid_after_push(false);
        self
    }

    /// Adds one yaw-rotated box collider (Cycle 4 C — the
    /// [`crate::collision`] representation). Every geometry query is
    /// rotated-aware: the axis-aligned list is consulted first (its
    /// behavior byte-identical to the pre-rotation engine), then the
    /// rotated list through the exact narrow phase. A `None` (a
    /// collider refused as degenerate/non-finite by
    /// [`RotatedCollider::new`]'s validation) is skipped: world
    /// literals should assert construction at their own site so a
    /// refused cover piece is never silently missing.
    pub fn with_rotated_collider(mut self, collider: Option<RotatedCollider>) -> CollisionWorld {
        if let Some(collider) = collider {
            self.rotated.push(collider);
            self.grid_after_push(true);
        }
        self
    }

    /// Install or update the player world's single moving obstacle.
    /// It keeps its original collision priority. Static builders may
    /// still append geometry after installation.
    pub fn set_moving_box(&mut self, collider: StaticCollider) {
        if let Some(index) = self.moving {
            self.colliders[index] = collider;
        } else {
            self.moving = Some(self.colliders.len());
            self.colliders.push(collider);
            self.grid_after_push(false);
        }
    }

    /// At the gate build once. Beyond it insert only new static entries.
    fn grid_after_push(&mut self, pushed_rotated: bool) {
        let total = self.colliders.len() + self.rotated.len();
        // The pushed collider's entry data, read before any grid
        // borrow (the push already happened).
        let pushed = if pushed_rotated {
            let index = self.rotated.len() - 1;
            let aabb = self.rotated[index].world_aabb();
            (true, index as u32, aabb.min, aabb.max)
        } else {
            let index = self.colliders.len() - 1;
            let col = self.colliders[index];
            (false, index as u32, col.min, col.max)
        };
        // mem::take moves the state out (Off/Unusable are free to
        // move; the grid is one HashMap move) so the arms can assign
        // the successor state without fighting the match borrow.
        match std::mem::take(&mut self.grid) {
            BroadPhase::Grid(grid) if !pushed.0 && self.moving == Some(pushed.1 as usize) => {
                self.grid = BroadPhase::Grid(grid);
            }
            BroadPhase::Grid(mut grid) => {
                let consistent = grid.insert(pushed.0, pushed.1, pushed.2, pushed.3);
                self.grid = if consistent {
                    BroadPhase::Grid(grid)
                } else {
                    // Poisoned by the pushed collider: permanently
                    // linear (fail-closed).
                    BroadPhase::Unusable
                };
            }
            BroadPhase::Off if total >= GRID_COLLIDER_GATE => {
                // The gate crossing: one full build over both lists.
                self.grid = match build_static_grid(&self.colliders, &self.rotated, self.moving) {
                    Some(grid) => BroadPhase::Grid(grid),
                    None => BroadPhase::Unusable,
                };
            }
            state => self.grid = state,
        }
    }

    /// The broad-phase candidates for a raw box query extent (no
    /// expansion — the box-query arms' participation conditions all
    /// imply strict overlap of the sorted intervals, which implies
    /// shared cells). `None` for below-gate/poisoned worlds, for
    /// out-of-domain extents, and when the [`GRID_CELL_WASTE_FACTOR`]
    /// crossover guard fires (the cell walk would outcost the linear
    /// narrow phases) — the exact linear path in every `None` case.
    /// The `Some` arm is the grid's REUSABLE candidate scratch
    /// (F-1): cleared, refilled, re-sorted, deduped in place and
    /// returned as a borrow guard — byte-for-byte the sequence the
    /// per-query `Vec` produced (the same walks, the same re-sort,
    /// the same dedup), allocated at most while warming.
    fn grid_candidates(
        &self,
        extent_min: [f32; 3],
        extent_max: [f32; 3],
    ) -> Option<RefMut<'_, Vec<(bool, u32)>>> {
        let BroadPhase::Grid(grid) = &self.grid else {
            return None;
        };
        let (spans, walked) = query_spans(extent_min, extent_max)?;
        // The crossover guard (the DDA stand-in, documented on
        // GRID_CELL_WASTE_FACTOR): more cells walked than 4 per
        // collider means the walk alone outcosts the linear
        // per-collider evaluations — take the exact linear path.
        let population = (self.colliders.len() + self.rotated.len()) as u64;
        if walked > GRID_CELL_WASTE_FACTOR * population {
            return None;
        }
        // The coarse spans from the SAME extent (SIM-08): a
        // coarse-resident collider overlapping the extent shares the
        // overlap point's coarse cell with these spans. None is
        // unreachable after the base spans succeeded (coarse cell
        // indices never exceed the base indices' magnitude) — the
        // linear path as the fail-safe, never a skip.
        let coarse_spans = coarse_query_spans(extent_min, extent_max)?;
        let mut candidates = grid.candidates(spans, coarse_spans);
        if let Some(index) = self.moving {
            let key = (false, index as u32);
            let at = candidates.partition_point(|entry| *entry < key);
            candidates.insert(at, key);
        }
        Some(candidates)
    }

    /// Visit a conservative superset of axis-aligned contacts in
    /// insertion order. The callback must not re-enter grid queries.
    pub(crate) fn visit_static_boxes(
        &self,
        min: [f32; 3],
        max: [f32; 3],
        mut visit: impl FnMut(usize, &StaticCollider),
    ) {
        if let Some(entries) = self.grid_candidates(min, max) {
            for &(rotated, index) in entries.iter() {
                if rotated {
                    break;
                }
                visit(index as usize, &self.colliders[index as usize]);
            }
        } else {
            for (index, collider) in self.colliders.iter().enumerate() {
                visit(index, collider);
            }
        }
    }

    /// The broad-phase candidates for one axis sweep: the SWEPT box
    /// (the union of the box and its displaced self, per-axis sorted)
    /// expanded by [`SKIN`] on the moving axis. The SKIN expansion is
    /// required and sufficient: the axis-aligned arm's clamp faces
    /// can sit up to SKIN past the swept extent (`face < allowed`
    /// with `allowed ≤ delta` bounds the face within
    /// SKIN of the sweep's leading edge — the tiny back-push class),
    /// and the rotated arm's own pretest (the raw swept box,
    /// touch-inclusive) is covered by the larger extent.
    /// Over-expansion is harmless — conservativeness only ever adds
    /// candidates the narrow phases then reject exactly. Non-finite
    /// deltas take the exact linear path (their own NaN handling), as
    /// does ANY non-finite player coordinate: a NaN on the moving
    /// axis makes the rotated arm's SAT arithmetic emit the ±SKIN
    /// resting-contact face from every pretest-passing collider (NaN
    /// comparisons never gate) — a clamp pattern no finite cell span
    /// can cover, so the raw check runs BEFORE the per-axis min/max
    /// (which swallow NaN).
    fn grid_candidates_for_sweep(
        &self,
        player_min: [f32; 3],
        player_max: [f32; 3],
        axis: usize,
        delta: f32,
    ) -> Option<RefMut<'_, Vec<(bool, u32)>>> {
        if !delta.is_finite() {
            return None;
        }
        if (0..3).any(|a| !player_min[a].is_finite() || !player_max[a].is_finite()) {
            return None;
        }
        let mut extent_min = player_min;
        let mut extent_max = player_max;
        let lo = player_min[axis].min(player_max[axis]);
        let hi = player_max[axis].max(player_min[axis]);
        extent_min[axis] = lo.min(lo + delta) - SKIN;
        extent_max[axis] = hi.max(hi + delta) + SKIN;
        self.grid_candidates(extent_min, extent_max)
    }

    /// The broad-phase candidates for a segment query: the segment's
    /// raw AABB expanded by 2·`margin` on every axis. The expansion
    /// must cover the narrow phases' own collider expansion — the
    /// axis-aligned arm expands each box by exactly `margin` per
    /// world axis, and the rotated arm's LOCAL expansion projects to
    /// a horizontal world reach of `margin·(|cos yaw| + |sin yaw|)`
    /// ≤ `margin·√2` (the C4-R1 enclosure discipline); 2·margin (an
    /// exact power-of-two scale) bounds both. Negative or non-finite
    /// margins take the exact linear path — the validated broad-phase
    /// domain — as does any extent that lands outside the cell
    /// domain (e.g. a far endpoint).
    fn grid_candidates_for_segment(
        &self,
        from: [f32; 3],
        to: [f32; 3],
        margin: f32,
    ) -> Option<RefMut<'_, Vec<(bool, u32)>>> {
        if !(margin.is_finite() && margin >= 0.0) {
            return None;
        }
        // Raw-endpoint finiteness BEFORE the per-axis min/max (which
        // swallow NaN — query_spans's own raw check would then
        // never see it): a NaN endpoint makes the linear slab IGNORE
        // that axis (an infinite-slab hit pattern), which no finite
        // cell span can cover — the exact linear path serves it (a
        // ±inf endpoint now meets that path's out-of-slab refusal,
        // CORE-01's twin — fail-closed, never an invented hit).
        if (0..3).any(|a| !from[a].is_finite() || !to[a].is_finite()) {
            return None;
        }
        let expand = 2.0 * margin;
        let mut extent_min = [0.0f32; 3];
        let mut extent_max = [0.0f32; 3];
        for axis in 0..3 {
            extent_min[axis] = from[axis].min(to[axis]) - expand;
            extent_max[axis] = from[axis].max(to[axis]) + expand;
        }
        self.grid_candidates(extent_min, extent_max)
    }

    /// The rotated colliders (empty in every pre-Cycle-4 world — the
    /// byte-identity guarantee: the empty list takes the exact
    /// existing query paths).
    pub fn rotated(&self) -> &[RotatedCollider] {
        &self.rotated
    }

    pub fn colliders(&self) -> &[StaticCollider] {
        &self.colliders
    }

    pub fn bounds(&self) -> Option<&StaticCollider> {
        self.bounds.as_ref()
    }

    /// Whether a [`Self::with_bounds`] call was refused by the
    /// admission validation (non-finite or inverted bounds — never
    /// installed). World literals should assert this at their own
    /// site so a refused region is never silently missing — the
    /// [`Self::with_rotated_collider`] guidance.
    pub fn bounds_refused(&self) -> bool {
        self.bounds_refused
    }

    pub fn ground_y(&self) -> f32 {
        self.ground_y
    }

    /// Whether the given box strictly overlaps any collider (the
    /// nonpenetration check; contact at the [`SKIN`] margin is clear).
    /// The axis-aligned colliders are tested first, then the rotated
    /// colliders through the exact 2D separating-axis narrow phase.
    /// At or above [`GRID_COLLIDER_GATE`] the broad phase supplies the
    /// candidates (a conservative superset re-sorted to insertion
    /// order — bit-identical results; see the module docs).
    pub fn box_overlaps(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        if let Some(candidates) = self.grid_candidates(min, max) {
            for &(rotated, index) in &*candidates {
                let overlaps = if rotated {
                    self.rotated[index as usize].overlaps_box(min, max)
                } else {
                    let col = &self.colliders[index as usize];
                    (0..3).all(|a| min[a] < col.max[a] && max[a] > col.min[a])
                };
                if overlaps {
                    return true;
                }
            }
            false
        } else {
            self.colliders
                .iter()
                .any(|col| (0..3).all(|a| min[a] < col.max[a] && max[a] > col.min[a]))
                || self.rotated.iter().any(|col| col.overlaps_box(min, max))
        }
    }

    /// Exact segment-vs-world intersection (C2-P1, challenge F2's
    /// slab form): the smallest `t` in `[0, 1]` at which the segment
    /// `from → to` enters any collider, each expanded by `margin`.
    /// Pure arithmetic per collider (the ray–AABB slab method) — no
    /// sampling, so no aliasing: a wall thinner than any sample step
    /// still registers exactly. `Some(0.0)` when the segment starts
    /// inside a collider; `None` when the segment misses every
    /// collider. The ground plane and bounds are NOT consulted (this
    /// is a line-of-sight/pull-in query over the box world). At or
    /// above [`GRID_COLLIDER_GATE`] the broad phase supplies the
    /// candidates (bit-identical results; see the module docs) — for
    /// segments the conservative extent is the segment's AABB
    /// expanded by 2·margin (the C4-R1 enclosure bound), so a LONG
    /// DIAGONAL ray spans many cells; the [`GRID_CELL_WASTE_FACTOR`]
    /// crossover guard keeps such rays on the exact linear path until
    /// the population makes the walk pay (the DDA stand-in — see the
    /// const's docs).
    pub fn segment_hit(&self, from: [f32; 3], to: [f32; 3], margin: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        if let Some(candidates) = self.grid_candidates_for_segment(from, to, margin) {
            for &(rotated, index) in &*candidates {
                let hit = if rotated {
                    segment_rotated_hit(from, to, &self.rotated[index as usize], margin)
                        .map(|(t, _)| t)
                } else {
                    segment_aabb_t(from, to, margin, &self.colliders[index as usize])
                };
                if let Some(t) = hit
                    && best.is_none_or(|best_t| t < best_t)
                {
                    best = Some(t);
                }
            }
        } else {
            for col in &self.colliders {
                if let Some(t) = segment_aabb_t(from, to, margin, col)
                    && best.is_none_or(|best_t| t < best_t)
                {
                    best = Some(t);
                }
            }
            for col in &self.rotated {
                let Some((t, _)) = segment_rotated_hit(from, to, col, margin) else {
                    continue;
                };
                if best.is_none_or(|best_t| t < best_t) {
                    best = Some(t);
                }
            }
        }
        best
    }

    /// Swept movement along one axis: the largest displacement not
    /// exceeding `delta` that keeps the player box out of every
    /// collider (and above the ground plane for downward moves), plus
    /// whether anything clamped it. Perpendicular axes use a [`SKIN`]
    /// overlap margin, so resting contact never blocks movement along
    /// the moving axis. The clamp targets sit [`SKIN`] short of each
    /// face, which is what makes tunneling impossible at any speed:
    /// the box stops before crossing, it never passes through. At or
    /// above [`GRID_COLLIDER_GATE`] the broad phase supplies the
    /// candidates (bit-identical results; see the module docs).
    pub fn sweep_axis(
        &self,
        player_min: [f32; 3],
        player_max: [f32; 3],
        axis: usize,
        delta: f32,
    ) -> (f32, bool) {
        if delta == 0.0 {
            return (0.0, false);
        }
        let mut allowed = delta;
        let mut hit = false;
        if axis == 1 && delta < 0.0 {
            let floor = self.ground_y - player_min[1];
            if floor > allowed {
                allowed = floor;
                hit = true;
            }
        }
        if let Some(candidates) =
            self.grid_candidates_for_sweep(player_min, player_max, axis, delta)
        {
            for &(rotated, index) in &*candidates {
                let face = if rotated {
                    self.rotated[index as usize].sweep_axis_box(player_min, player_max, axis, delta)
                } else {
                    sweep_aabb_face(
                        player_min,
                        player_max,
                        axis,
                        delta,
                        &self.colliders[index as usize],
                    )
                };
                if let Some(face) = face {
                    apply_sweep_face(&mut allowed, &mut hit, face, delta);
                }
            }
        } else {
            for col in &self.colliders {
                if let Some(face) = sweep_aabb_face(player_min, player_max, axis, delta, col) {
                    apply_sweep_face(&mut allowed, &mut hit, face, delta);
                }
            }
            for col in &self.rotated {
                if let Some(face) = col.sweep_axis_box(player_min, player_max, axis, delta) {
                    apply_sweep_face(&mut allowed, &mut hit, face, delta);
                }
            }
        }
        (allowed, hit)
    }

    /// Minimal-axis depenetration: if the box overlaps a collider, the
    /// smallest push that clears it — to the NEAR face (never through
    /// to the far side), [`SKIN`] short of it. Deterministic: candidate
    /// magnitudes compare with pure +/− arithmetic (cross-platform
    /// stable) and the first strictly-smaller candidate wins, so
    /// mathematically equal pushes resolve by iteration order —
    /// identically on every run and platform. Rotated colliders add
    /// their face-normal candidates after the axis-aligned ones (a
    /// mathematical tie keeps the axis-aligned push — the stable
    /// first-wins order). At or above [`GRID_COLLIDER_GATE`] the
    /// broad phase supplies the candidates, re-sorted to this exact
    /// iteration order (bit-identical results, ties included; see the
    /// module docs).
    pub fn depenetration(&self, player_min: [f32; 3], player_max: [f32; 3]) -> Option<[f32; 3]> {
        let mut best: Option<([f32; 3], f32)> = None;
        if let Some(candidates) = self.grid_candidates(player_min, player_max) {
            for &(rotated, index) in &*candidates {
                let candidate = if rotated {
                    self.rotated[index as usize].push_out_box(player_min, player_max, self.ground_y)
                } else {
                    depenetration_aabb_candidate(
                        player_min,
                        player_max,
                        self.ground_y,
                        &self.colliders[index as usize],
                    )
                };
                if let Some(candidate) = candidate {
                    keep_depenetration(&mut best, candidate);
                }
            }
        } else {
            for col in &self.colliders {
                if let Some(candidate) =
                    depenetration_aabb_candidate(player_min, player_max, self.ground_y, col)
                {
                    keep_depenetration(&mut best, candidate);
                }
            }
            for col in &self.rotated {
                if let Some(candidate) = col.push_out_box(player_min, player_max, self.ground_y) {
                    keep_depenetration(&mut best, candidate);
                }
            }
        }
        best.map(|(vector, _)| vector)
    }

    /// Clamps the feet-center position so the player box stays inside
    /// the bounds; returns which axes clamped (outward velocity is the
    /// caller's to zero — the boundary behavior).
    pub fn clamp_to_bounds(&self, position: &mut [f32; 3], config: &PlayerConfig) -> [bool; 3] {
        let Some(bounds) = &self.bounds else {
            return [false; 3];
        };
        let mut clamped = [false; 3];
        for axis in [0, 2] {
            let lo = bounds.min[axis] + config.radius;
            let hi = bounds.max[axis] - config.radius;
            if position[axis] < lo {
                position[axis] = lo;
                clamped[axis] = true;
            }
            if position[axis] > hi {
                position[axis] = hi;
                clamped[axis] = true;
            }
        }
        if position[1] < bounds.min[1] {
            position[1] = bounds.min[1];
            clamped[1] = true;
        }
        if position[1] > bounds.max[1] - config.height {
            position[1] = bounds.max[1] - config.height;
            clamped[1] = true;
        }
        clamped
    }
}

/// The exact ray–AABB slab entry time of ONE axis-aligned collider —
/// the per-collider half of [`CollisionWorld::segment_hit`]'s linear
/// walk, shared verbatim by the grid path (single source of truth:
/// both paths run this exact arithmetic, so the only possible
/// difference between them is WHICH colliders run it, in what order —
/// and the broad phase's candidate order is the linear order over a
/// conservative superset). Returns the smallest `t` in `[0, 1]` at
/// which the segment enters the collider expanded by `margin`, or
/// `None` on a miss; `Some(0.0)` for a segment starting inside. A
/// ±inf direction component on an axis takes the `d == 0.0`
/// branch's out-of-slab refusal — the origin must lie inside that
/// axis's slab (CORE-01's twin: a segment stepping to ±inf never
/// visits the rest of the slab).
fn segment_aabb_t(from: [f32; 3], to: [f32; 3], margin: f32, col: &StaticCollider) -> Option<f32> {
    let direction = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let mut t_enter = 0.0f32;
    let mut t_exit = 1.0f32;
    let mut missed = false;
    for axis in 0..3 {
        let lo = col.min[axis] - margin;
        let hi = col.max[axis] + margin;
        let d = direction[axis];
        let origin = from[axis];
        if d == 0.0 {
            if origin < lo || origin > hi {
                missed = true;
                break;
            }
        } else if d.is_infinite() && (origin < lo || origin > hi) {
            // CORE-01's player twin: a ±inf direction component (an
            // overflowed `to`, or a finite pair whose subtraction
            // overflowed) visits only the origin's coordinate on
            // this axis — any t > 0 steps straight to ±inf — so an
            // out-of-slab origin refuses exactly like the parallel
            // branch above; at base the ±0 collapse passed the final
            // gate and reported the collider BEHIND the origin as
            // `Some(0.0)` (an occluder at distance 0). An IN-slab
            // origin keeps the exact arithmetic below (its crossings
            // collapse to ±0 — the f32-exact t = 0-only visit, the
            // starts-inside contract). NaN d is neither branch: it
            // falls through and the arithmetic ignores the axis (the
            // documented NaN-endpoint class).
            missed = true;
            break;
        } else {
            let mut t1 = (lo - origin) / d;
            let mut t2 = (hi - origin) / d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_enter = t_enter.max(t1);
            t_exit = t_exit.min(t2);
            if t_enter > t_exit {
                missed = true;
                break;
            }
        }
    }
    if !missed && t_exit >= 0.0 && t_enter <= 1.0 {
        Some(t_enter.max(0.0))
    } else {
        None
    }
}

/// The per-collider half of [`CollisionWorld::sweep_axis`]'s
/// axis-aligned walk (shared verbatim by the grid path): the contact
/// face this collider would clamp the move to, or `None` when it
/// cannot clamp (the perpendicular [`SKIN`] gate, or a face on the
/// wrong side / beyond the move — the caller's sign comparison then
/// never sees it, exactly like the linear walk's arm conditions).
fn sweep_aabb_face(
    player_min: [f32; 3],
    player_max: [f32; 3],
    axis: usize,
    delta: f32,
    col: &StaticCollider,
) -> Option<f32> {
    for o in 0..3 {
        if o == axis {
            continue;
        }
        if player_min[o] >= col.max[o] - SKIN || player_max[o] <= col.min[o] + SKIN {
            return None;
        }
    }
    if delta > 0.0 && player_max[axis] <= col.min[axis] {
        Some(col.min[axis] - SKIN - player_max[axis])
    } else if delta < 0.0 && player_min[axis] >= col.max[axis] {
        Some(col.max[axis] + SKIN - player_min[axis])
    } else {
        None
    }
}

/// The sweep accumulator update — the linear walk's own rule, shared
/// by the grid path: strictly-better faces only, so mathematical ties
/// keep the earlier collider's clamp (the determinism rule; the
/// strict-< is also what makes duplicate candidates provable no-ops).
fn apply_sweep_face(allowed: &mut f32, hit: &mut bool, face: f32, delta: f32) {
    if delta > 0.0 {
        if face < *allowed {
            *allowed = face;
            *hit = true;
        }
    } else if face > *allowed {
        *allowed = face;
        *hit = true;
    }
}

/// The per-collider half of [`CollisionWorld::depenetration`]'s
/// axis-aligned walk (shared verbatim by the grid path): this
/// collider's own minimal push over its three axes, under the
/// strictly-smaller rule. Reducing per collider FIRST is
/// order-isomorphic to the flat (collider, axis) candidate sequence —
/// the strict-< rule composes associatively along a fixed order, so
/// every tie resolves to the same push on both paths (pinned by the
/// equivalence battery's tie fixtures).
fn depenetration_aabb_candidate(
    player_min: [f32; 3],
    player_max: [f32; 3],
    ground_y: f32,
    col: &StaticCollider,
) -> Option<([f32; 3], f32)> {
    let overlapping = (0..3).all(|a| player_min[a] < col.max[a] && player_max[a] > col.min[a]);
    if !overlapping {
        return None;
    }
    let mut best: Option<([f32; 3], f32)> = None;
    for axis in 0..3 {
        // Exiting through the min face moves the player's MAX face to
        // it; through the max face, the player's MIN — the pushed-out
        // box ends fully clear of the collider, never merely
        // re-aligned with the near face.
        let push_neg = col.min[axis] - SKIN - player_max[axis];
        let push_pos = col.max[axis] + SKIN - player_min[axis];
        // The ground plane is solid: a downward push that would cross
        // it is not an escape (the ground clamp would push the player
        // straight back into the box), so the negative candidate is
        // invalid on the vertical axis.
        let neg_valid = !(axis == 1 && player_min[1] + push_neg < ground_y);
        let (push, magnitude) = if neg_valid && push_neg.abs() <= push_pos {
            (push_neg, push_neg.abs())
        } else {
            (push_pos, push_pos.abs())
        };
        let mut vector = [0.0f32; 3];
        vector[axis] = push;
        keep_depenetration(&mut best, (vector, magnitude));
    }
    best
}

/// The depenetration accumulator update — the linear walk's own rule,
/// shared by the grid path: strictly-smaller magnitudes win, so
/// mathematical ties keep the earlier candidate (deterministic on
/// every run and platform).
fn keep_depenetration(best: &mut Option<([f32; 3], f32)>, candidate: ([f32; 3], f32)) {
    if best.is_none_or(|(_, best_magnitude)| candidate.1 < best_magnitude) {
        *best = Some(candidate);
    }
}

#[cfg(test)]
mod tests;
