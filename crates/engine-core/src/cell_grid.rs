//! The shared two-level oversized-grid machinery (CORE-09,
//! nov29audit — the documented lane deferral, now closed): the
//! FNV cell-key hasher, the cell-domain helpers, and the generic
//! two-level grid that `player.rs`'s `StaticGrid` (the static
//! collider broad phase) and `combat.rs`'s `CombatantGrid` (the
//! combatant hitbox index) previously duplicated as private
//! twins. The cell-domain constants stay in their documented home
//! `player.rs` (the static family's public surface; both consumers
//! already imported them from there).
//!
//! BEHAVIOR CONTRACT (the dedup's bit-identity bar): the grid is a
//! LOOKUP STRUCTURE ONLY — never iterated. Every query walks the
//! cells under its own conservative extent in canonical row-major
//! order, collects the candidate entries, and re-sorts them to the
//! consumer's insertion order before the unchanged narrow phases
//! run. The re-sorted candidate sequence is then exactly the
//! linear walk's iteration order restricted to a conservative
//! SUPERSET of the entries that can affect the result — which is
//! why every result and every tie is bit-identical to the linear
//! path (the P2 design's determinism trick; the skipped entries
//! are provable no-ops because every accumulator update rule is
//! strict). The twins' bodies moved here VERBATIM (same checks,
//! same order, same insertion loops, same re-sort), so the
//! differential oracles and fingerprint pins in both consumers
//! hold unchanged.
//!
//! Private to the crate (the audit's "shared private module"): the
//! engine's collision core is hand-rolled by design (the
//! dependency-free pillar), and no third consumer exists to earn a
//! public surface.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};

use crate::player::{
    GRID_CELL_LIMIT, GRID_CELL_SIZE, GRID_OVERSIZED_CELL_LIMIT, GRID_OVERSIZED_CELL_SIZE,
};

/// A trivially-cheap deterministic hasher for cell keys (FNV-1a
/// over the key bytes). The grid is lookup-only — never iterated —
/// so the hash choice is behavior-invisible by construction; it
/// exists purely to keep per-cell lookups cheap (SipHash's DoS
/// resistance buys nothing over engine-authored integer cell
/// keys).
#[derive(Clone, Default)]
pub(crate) struct CellHasher(u64);

impl CellHasher {
    /// The FNV-1a offset basis.
    const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    /// The FNV-1a prime.
    const PRIME: u64 = 0x0000_0100_0000_01b3;
}

impl Hasher for CellHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            // FNV-1a is DEFINED over wrapping arithmetic (the prime
            // multiply intentionally exceeds u64).
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(Self::PRIME);
        }
    }
}

/// Builds [`CellHasher`]s (see its docs for why the default hasher
/// is replaced).
#[derive(Clone, Default)]
pub(crate) struct CellHasherBuilder;

impl BuildHasher for CellHasherBuilder {
    type Hasher = CellHasher;

    fn build_hasher(&self) -> CellHasher {
        CellHasher(CellHasher::BASIS)
    }
}

/// The cell index of one coordinate: floor(coord /
/// [`GRID_CELL_SIZE`]) — the same power-of-two divisor for both
/// consumers, so the division is exact in f32 for every finite
/// input (no rounding in the cell mapping — the determinism
/// discipline). `None` when the coordinate is non-finite or the
/// cell lies outside the [`GRID_CELL_LIMIT`] domain — the caller's
/// fail-closed signal (the design's §2.2.6 numerical-domain
/// contract; with the shared cell size this admits world
/// coordinates out to ±4,194,304 m).
pub(crate) fn cell_of(coordinate: f32) -> Option<i32> {
    if !coordinate.is_finite() {
        return None;
    }
    let cell = (coordinate / GRID_CELL_SIZE).floor();
    // The f32 compare is exact (integer-valued cells, |cell| < 2^24
    // in-range, and the limit is exactly representable), so the i32
    // conversion below never saturates.
    if cell.abs() >= GRID_CELL_LIMIT as f32 {
        return None;
    }
    Some(cell as i32)
}

/// The inclusive cell span covering the (already sorted) interval
/// [lo, hi]: floor(lo/s)..=floor(hi/s). Inclusive on both ends, so
/// an entry whose face sits exactly ON a cell boundary is found by
/// a query that merely touches it (the closed-interval overlap the
/// slab entry point guarantees; the boundary-tight class the
/// static linear arms' `<=`/`>=` face conditions admit). `None`
/// when non-finite or out of domain.
pub(crate) fn cell_span(lo: f32, hi: f32) -> Option<(i32, i32)> {
    let lo_cell = cell_of(lo)?;
    let hi_cell = cell_of(hi)?;
    Some((lo_cell, hi_cell))
}

/// The per-axis cell spans covering one query extent's two corners
/// — a static query's (min, max) box or a combat trace's (from,
/// to) endpoints, either way the per-axis UNSORTED pair — together
/// with the total walked-cell count (checked multiply — an absurd
/// span fails closed onto the linear path). Finiteness is
/// validated on the RAW values BEFORE the per-axis sort —
/// `f32::min`/`f32::max` swallow NaN, which would silently shrink
/// a non-finite query onto the finite corner's cells while the
/// linear arms still consult the raw NaN coordinates.
pub(crate) fn query_spans(a: [f32; 3], b: [f32; 3]) -> Option<([(i32, i32); 3], u64)> {
    let mut spans = [(0i32, 0i32); 3];
    let mut walked: u64 = 1;
    for axis in 0..3 {
        if !a[axis].is_finite() || !b[axis].is_finite() {
            return None;
        }
        let lo = a[axis].min(b[axis]);
        let hi = b[axis].max(a[axis]);
        let (lo_cell, hi_cell) = cell_span(lo, hi)?;
        spans[axis] = (lo_cell, hi_cell);
        let count = (hi_cell as i64 - lo_cell as i64 + 1).max(0) as u64;
        walked = walked.checked_mul(count)?;
    }
    Some((spans, walked))
}

/// The coarse-level cell index of one coordinate: floor(coord /
/// [`GRID_OVERSIZED_CELL_SIZE`]). The division is exact
/// (power-of-two divisor) and the mapping is MONOTONE
/// non-decreasing, so the inclusive-span coverage argument holds
/// exactly as the base grid's: a query extent and a coarse-resident
/// entry that overlap share a point, and that point's coarse cell
/// lies in both inclusive coarse spans — the entry IS a candidate
/// (no false negatives; the coarse-level batteries pin the
/// bit-identity). `None` when non-finite or outside the
/// [`GRID_CELL_LIMIT`] domain — UNREACHABLE after the base span
/// succeeded (a coarse cell index never exceeds the base cell
/// index's magnitude), so the callers treat it as a fail-safe
/// routing to the residual list / the linear path, never a skip.
pub(crate) fn coarse_cell_of(coordinate: f32) -> Option<i32> {
    if !coordinate.is_finite() {
        return None;
    }
    let cell = (coordinate / GRID_OVERSIZED_CELL_SIZE).floor();
    if cell.abs() >= GRID_CELL_LIMIT as f32 {
        return None;
    }
    Some(cell as i32)
}

/// The inclusive COARSE cell span covering the (already sorted)
/// interval [lo, hi] — the coarse twin of [`cell_span`].
pub(crate) fn coarse_span(lo: f32, hi: f32) -> Option<(i32, i32)> {
    let lo_cell = coarse_cell_of(lo)?;
    let hi_cell = coarse_cell_of(hi)?;
    Some((lo_cell, hi_cell))
}

/// The per-axis COARSE cell spans covering one query extent's two
/// corners (the coarse twin of [`query_spans`]). The coarse walk a
/// query performs is bounded by its base walk (coarse cells are
/// strata× wider, so the same interval covers at most as many of
/// them), which the consumer's [`crate::player::GRID_CELL_WASTE_FACTOR`]
/// crossover guard already bounds — no separate coarse guard. Raw
/// finiteness is re-checked for the helper's self-containment
/// (the base spans already demanded it).
pub(crate) fn coarse_query_spans(a: [f32; 3], b: [f32; 3]) -> Option<[(i32, i32); 3]> {
    let mut spans = [(0i32, 0i32); 3];
    for axis in 0..3 {
        if !a[axis].is_finite() || !b[axis].is_finite() {
            return None;
        }
        let lo = a[axis].min(b[axis]);
        let hi = b[axis].max(a[axis]);
        spans[axis] = coarse_span(lo, hi)?;
    }
    Some(spans)
}

/// The uniform grid over one consumer's entries: OCCUPIED cells
/// only (a hash grid — no dense world-space allocation, the galaxy
/// rule), each carrying the entries inserted into it, in insertion
/// order (push, never sorted — the candidate re-sort relies only
/// on the entries' own order, but keeping the per-cell lists in
/// insertion order makes the construction itself canonical), plus
/// the TWO-LEVEL oversized lane (Q01's bounded construction,
/// localized by SIM-08): entries covering more than
/// [`GRID_OVERSIZED_CELL_LIMIT`] cells go to the COARSE grid — a
/// second occupied-only hash grid at [`GRID_OVERSIZED_CELL_SIZE`]
/// under the same cap — and entries still beyond the coarse cap go
/// to the capped RESIDUAL list, one resident entry each,
/// universally consulted. Lookup-only — never iterated.
///
/// The entry type is the consumer's own identity pair: the static
/// grid's `(is_rotated, collider index)`, the combat index's slice
/// position. Both are `Ord + Copy`, which is everything the walk's
/// single re-sort and dedup need.
#[derive(Debug, Clone, Default)]
pub(crate) struct TwoLevelGrid<T> {
    /// Cell key = (floor(x/s), floor(y/s), floor(z/s)) with
    /// s = [`GRID_CELL_SIZE`].
    pub(crate) cells: HashMap<[i32; 3], Vec<T>, CellHasherBuilder>,
    /// The COARSE second level (SIM-08): cell key =
    /// (floor(x/s'), floor(y/s'), floor(z/s')) with s' =
    /// [`GRID_OVERSIZED_CELL_SIZE`]. Carries ONLY the entries
    /// beyond the base cap but within the coarse cap — the audit's
    /// remote megastructures no longer cost every local query
    /// their candidacy, because a query walks only the coarse
    /// cells under its own conservative extent. Occupied cells
    /// only, per-cell lists in insertion order (the same
    /// construction discipline; the candidate re-sort makes any
    /// walk order behavior-invisible anyway).
    pub(crate) coarse: HashMap<[i32; 3], Vec<T>, CellHasherBuilder>,
    /// The capped RESIDUAL list (the former flat oversized list,
    /// re-scoped by SIM-08): entries whose coarse coverage exceeds
    /// [`GRID_OVERSIZED_CELL_LIMIT`] coarse cells (or overflows the
    /// checked product — the whole-domain class): ONE entry each,
    /// in insertion order, universally consulted by every query.
    /// Never deduplicated against the cells (a residual entry is
    /// in NO cell at either level), so the candidate dedup sees
    /// each residual entry exactly once. The residual is the
    /// designed honest tail: bounded at one entry per resident, empty
    /// for every entry within the coarse cap (the audit's 400 m
    /// slabs cover 26 coarse cells — coarse-resident, not residual).
    pub(crate) oversized: Vec<T>,
}

impl<T: Ord + Copy> TwoLevelGrid<T> {
    /// Inserts one entry into every cell its per-axis sorted
    /// interval [lo, hi] covers — unless the coverage exceeds
    /// [`GRID_OVERSIZED_CELL_LIMIT`], in which case the entry
    /// enters the TWO-LEVEL oversized lane (SIM-08): the COARSE
    /// grid at [`GRID_OVERSIZED_CELL_SIZE`] first — locality over
    /// the oversized population — and the capped RESIDUAL list for
    /// an entry still beyond the coarse cap (Q01's bounded
    /// construction, kept at every level: no finite in-domain entry
    /// can amplify the grid, because its resident contribution is
    /// capped at either its coverage, its coarse coverage, or
    /// exactly one entry).
    ///
    /// THE CALLER OWNS THE SORTED INTERVAL. The static grid sorts
    /// per axis first and validates raw finiteness BEFORE the sort
    /// (its linear arms consult INVERTED collider literals too — an
    /// inverted interval can still overlap a straddling query box —
    /// so the grid must cover the sorted span, the conservative
    /// enclosure of every face value any linear arm can read, and
    /// `f32::min`/`f32::max` swallow NaN, which would silently map
    /// a non-finite collider onto the other corner's cells while
    /// the linear arms still consult its raw NaN faces). The combat
    /// index passes its already-validated box directly (the combat
    /// contract's own skip rule refuses inverted boxes outright, so
    /// no sort is needed there — the same values, a cheaper
    /// preamble). Returns `false` when the interval lies outside
    /// the [`GRID_CELL_LIMIT`] domain — the caller poisons its
    /// index (fail-closed), because an out-of-domain VALID entry is
    /// hit-able by the linear path and therefore cannot simply be
    /// skipped; the domain rule wins over both levels and the
    /// residual list.
    pub(crate) fn insert(&mut self, entry: T, lo: [f32; 3], hi: [f32; 3]) -> bool {
        let mut spans = [(0i32, 0i32); 3];
        for axis in 0..3 {
            let Some(span) = cell_span(lo[axis], hi[axis]) else {
                return false;
            };
            spans[axis] = span;
        }
        // The covered-cell count, checked (a whole-domain entry's
        // product exceeds u64 — itself proof it is over the cap).
        // Over-limit or overflow: the TWO-LEVEL oversized lane
        // (SIM-08) — the coarse grid first (locality over the
        // oversized population), the capped residual list for what
        // still spans too many cells.
        let mut covered: u64 = 1;
        for span in &spans {
            let per_axis = (span.1 - span.0 + 1) as u64;
            match covered.checked_mul(per_axis) {
                Some(product) => covered = product,
                None => {
                    self.oversized.push(entry);
                    return true;
                }
            }
        }
        if covered > GRID_OVERSIZED_CELL_LIMIT {
            // The coarse spans from the SAME per-axis sorted
            // interval the base spans came from (the conservative
            // enclosure of every face value any linear arm can
            // read). None is unreachable here (a coarse cell index
            // never exceeds the base cell index's magnitude, and
            // the base span already validated the domain) — routed
            // to the residual list as the fail-safe, never a skip.
            let mut coarse_spans = [(0i32, 0i32); 3];
            for axis in 0..3 {
                let Some(span) = coarse_span(lo[axis], hi[axis]) else {
                    self.oversized.push(entry);
                    return true;
                };
                coarse_spans[axis] = span;
            }
            // The coarse coverage, checked under the SAME cap
            // discipline at the coarse scale: within the cap →
            // per-coarse-cell entries (the audit's remote slabs,
            // localized); over the cap or overflow → ONE residual
            // entry (the whole-domain class, universally
            // consulted).
            let mut coarse_covered: u64 = 1;
            for span in &coarse_spans {
                let per_axis = (span.1 - span.0 + 1) as u64;
                match coarse_covered.checked_mul(per_axis) {
                    Some(product) => coarse_covered = product,
                    None => {
                        self.oversized.push(entry);
                        return true;
                    }
                }
            }
            if coarse_covered > GRID_OVERSIZED_CELL_LIMIT {
                self.oversized.push(entry);
                return true;
            }
            for cx in coarse_spans[0].0..=coarse_spans[0].1 {
                for cy in coarse_spans[1].0..=coarse_spans[1].1 {
                    for cz in coarse_spans[2].0..=coarse_spans[2].1 {
                        self.coarse.entry([cx, cy, cz]).or_default().push(entry);
                    }
                }
            }
            return true;
        }
        for cx in spans[0].0..=spans[0].1 {
            for cy in spans[1].0..=spans[1].1 {
                for cz in spans[2].0..=spans[2].1 {
                    self.cells.entry([cx, cy, cz]).or_default().push(entry);
                }
            }
        }
        true
    }

    /// The conservative candidate set for precomputed query cell
    /// spans at BOTH levels (SIM-08): walk the covered BASE cells
    /// row-major (the canonical order — the design's rule; any
    /// fixed order would do, since the re-sort restores the
    /// contract order), collect the entries; walk the covered
    /// COARSE cells row-major the same way, collecting the
    /// coarse-resident oversized entries whose coarse cells the
    /// query's own conservative extent overlaps (a remote
    /// megastructure no longer enters every candidate set — only
    /// the coarse cells near the query do); extend the RESIDUAL
    /// list (the capped universally-consulted tail); then ONE
    /// re-sort to entry order and dedup. The coarse spans come
    /// from the SAME raw extent the base spans did — both sides of
    /// every residency decision (insert and query) use the same
    /// monotone floor(coord / [`GRID_OVERSIZED_CELL_SIZE`]) map, so
    /// a coarse-resident entry whose extent overlaps the query
    /// shares the overlap point's coarse cell with the query's
    /// coarse span (no false negatives; the coarse-level batteries
    /// pin the bit-identity and the order tie at K=64). Duplicates
    /// (an entry covering several walked cells at either level)
    /// collapse in the dedup; they are provable no-ops anyway
    /// (every consumer's accumulator update is strict), but
    /// removing them keeps the candidate walk honest. The coarse,
    /// base, and residual entries all enter the SAME re-sort, so
    /// the candidate sequence stays exactly the linear walk's
    /// iteration order over a conservative superset: bit-identity
    /// holds with oversized entries present, ties included (the
    /// oversized-equivalence battery pins the order tie explicitly,
    /// and the coarse-level battery extends it to the audit's
    /// scale).
    ///
    /// Writes into the CALLER'S buffer — the static grid's
    /// reusable scratch (cleared and refilled in place, capacity
    /// retained, the F-1 discipline) or the combat index's fresh
    /// per-query Vec; the buffer CONTENT is byte-for-byte the
    /// sequence either consumer produced before the dedup (the
    /// same walks, the same single re-sort, the same dedup — the
    /// determinism pin is the ORDER, and the order is untouched).
    pub(crate) fn candidates_into(
        &self,
        spans: [(i32, i32); 3],
        coarse_spans: [(i32, i32); 3],
        out: &mut Vec<T>,
    ) {
        for cx in spans[0].0..=spans[0].1 {
            for cy in spans[1].0..=spans[1].1 {
                for cz in spans[2].0..=spans[2].1 {
                    if let Some(cell) = self.cells.get(&[cx, cy, cz]) {
                        out.extend_from_slice(cell);
                    }
                }
            }
        }
        for cx in coarse_spans[0].0..=coarse_spans[0].1 {
            for cy in coarse_spans[1].0..=coarse_spans[1].1 {
                for cz in coarse_spans[2].0..=coarse_spans[2].1 {
                    if let Some(cell) = self.coarse.get(&[cx, cy, cz]) {
                        out.extend_from_slice(cell);
                    }
                }
            }
        }
        out.extend_from_slice(&self.oversized);
        // The single re-sort to entry order: for the static grid
        // bool orders false (the axis-aligned list) before true
        // (the rotated list), so (list, index) == the linear walk's
        // order; for the combat index the u32 slice position IS
        // the linear scan's order.
        out.sort_unstable();
        out.dedup();
    }

    /// The allocating form of [`Self::candidates_into`] — one
    /// fresh buffer per query (the combat index's per-trace shape;
    /// the static grid uses its own reusable-scratch wrapper
    /// instead, the F-1 discipline on its hottest funnel).
    pub(crate) fn candidates(
        &self,
        spans: [(i32, i32); 3],
        coarse_spans: [(i32, i32); 3],
    ) -> Vec<T> {
        let mut out = Vec::new();
        self.candidates_into(spans, coarse_spans, &mut out);
        out
    }
}
