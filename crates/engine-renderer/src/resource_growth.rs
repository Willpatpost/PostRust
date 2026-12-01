//! R10 (the project-review rendering audit,
//! `docs/engineering-excellence/audits/project-review-rendering.md`):
//! the pure, CPU-verifiable model for keeping resource growth and
//! upload batch size off the critical frame path — the
//! [`SceneLedger`](crate::scene_description::SceneLedger) /
//! [`PopulationStore`](crate::population_snapshot::PopulationStore)
//! precedent applied to the arenas, the staging chunks and the
//! versioned backings. Device-free by construction: every function
//! here is plain arithmetic over counts and bytes, unit-pinned in
//! this module's tests, and the device paths run THESE functions at
//! their decision points (the mock-free seam discipline).
//!
//! **What the audit named** (the R10 source trace): region, instance
//! and pose growth each called the device-wide idle helper
//! independently; scene attachment enqueued mesh plus every albedo
//! into ONE staging batch against a 64 MiB pool cap, so several
//! individually admissible resources could jointly exceed the
//! configured staging footprint. **What this model carries:**
//!
//! - [`plan_frame_arenas`] — growth planned ONCE for all three
//!   affected arenas (the reservation equals the per-arena sums —
//!   the differential oracle; only the COORDINATION changes, never
//!   any arena's own target);
//! - [`VersionedBackings`] / [`RetirementGate`] — the versioned
//!   backing contract: a replacement installs without any
//!   device-wide idle, each frame slot ADOPTS the retiring
//!   generation only after its own fence wait, the old backing
//!   RETIRES after its last referencing fence, and the transient
//!   old+new residency is BOUNDED with the typed
//!   [`PressureRefused`] refusal (never a silent stall, never
//!   unbounded growth);
//! - [`plan_upload_chunks`] / [`ChunkTickets`] — asset uploads split
//!   into bounded chunks with an aggregated ticket identity that
//!   publishes ONLY after every chunk succeeds;
//! - [`plan_tiled_copies`] — a single texture larger than a staging
//!   chunk tiles its copies on row/block boundaries (pure
//!   arithmetic, differentially testable against the linear copy);
//! - [`attach_staging_total`] — the scene counts' whole staging
//!   demand (the reserve's input: the backing grows ONCE for the
//!   attach instead of per staged item).
//!
//! The device wiring that consumes this model lives at the audit's
//! named sites: the frame path's ensure ladder
//! (`vulkan/pipelines.rs` through `GrowthWindow`), the region and
//! instance carves' versioned retirement (`vulkan/pipelines.rs`,
//! `vulkan/passes/proxy_draw.rs`, the Phase-3 adoption hook in
//! `vulkan/frame.rs`), the pose tier's shared drain
//! (`vulkan/passes/skinned_draw.rs`), the attach build's chunking
//! and reserve (`vulkan/passes/corner.rs`), and the scene
//! replacement itself (`renderer.rs` through the landed
//! [`SceneLedger`](crate::scene_description::SceneLedger) — G4's
//! F-3 follow-up).

use std::ops::Range;

use crate::config::arena_capacity_for;
use crate::vulkan::staging::{STAGING_POOL_MAX_BYTES, STAGING_REGION_ALIGN, staging_capacity_for};

// ═══════════════ the frame arenas' growth plan ═══════════════

/// The three mapped arenas' current per-slot carves (the counts the
/// lazy-ensure ladder tracks: region vertices, proxy instances, pose
/// blocks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameArenaCarves {
    pub region_vertices: u32,
    pub instances: u32,
    pub pose_blocks: u32,
}

/// One frame's demand counts (the [`crate::frame_plan::FramePlan`]'s
/// demand half — the plan's own fields, named per arena).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameArenaDemands {
    pub region_vertices: u32,
    pub instances: u32,
    pub pose_blocks: u32,
}

/// The configured per-arena caps (the policy's
/// `region_capacity`/`instance_capacity`/`pose_capacity`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameArenaCaps {
    pub region_vertices: u32,
    pub instances: u32,
    pub pose_blocks: u32,
}

/// One arena's planned step: `Keep` (the demand fits the carve — the
/// steady state) or `Carve(target)` (the first carve, or a growth to
/// `target`; the device distinguishes the two by the prior state's
/// existence — a first carve creates, a growth versions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaStep {
    Keep,
    Carve(u32),
}

impl ArenaStep {
    /// Whether this step allocates or replaces a backing.
    pub fn changes_backing(&self) -> bool {
        matches!(self, Self::Carve(_))
    }

    /// The planned target, or `None` on `Keep`.
    pub fn target(self) -> Option<u32> {
        match self {
            Self::Keep => None,
            Self::Carve(target) => Some(target),
        }
    }
}

/// The ONE plan for every affected arena (the audit's first change
/// item: "plan growth once for all affected arenas"). The per-arena
/// targets are EXACTLY what each arena's independent ensure computed
/// (the reservation-equals-the-sums oracle below) — planning together
/// changes only the COORDINATION: the growing arenas share one
/// [`GrowthWindow`]-driven fence drain instead of each stalling the
/// device on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArenaGrowthPlan {
    pub region: ArenaStep,
    pub instances: ArenaStep,
    pub pose_blocks: ArenaStep,
}

impl ArenaGrowthPlan {
    /// Whether any arena changes a backing this frame.
    pub fn changes_any_backing(&self) -> bool {
        self.region.changes_backing()
            || self.instances.changes_backing()
            || self.pose_blocks.changes_backing()
    }

    /// The number of independent stalls the BASE's shape paid for
    /// this plan (one device-wide idle per growing arena — the
    /// audit's source trace). The differential's "before": the
    /// coalesced wiring pays at most ONE shared drain, and ZERO for
    /// the versioned (region, instance) tiers.
    pub fn base_independent_idles(&self) -> usize {
        [
            self.region.changes_backing(),
            self.instances.changes_backing(),
            self.pose_blocks.changes_backing(),
        ]
        .into_iter()
        .filter(|&changes| changes)
        .count()
    }
}

/// Plans the frame's arena growth ONCE: each arena's target is the
/// shared [`arena_capacity_for`] quantum over (current carve, this
/// frame's demand, the configured cap) — the SAME number the
/// per-arena independent ensures computed at the base (the oracle
/// pins the equality), so the plan moves nothing per arena; only the
/// idle coordination consolidates.
pub fn plan_frame_arenas(
    carves: FrameArenaCarves,
    demands: FrameArenaDemands,
    caps: FrameArenaCaps,
) -> ArenaGrowthPlan {
    let step = |current: u32, required: u32, cap: u32| {
        let target = arena_capacity_for(current, required, cap);
        if target <= current {
            ArenaStep::Keep
        } else {
            ArenaStep::Carve(target)
        }
    };
    ArenaGrowthPlan {
        region: step(
            carves.region_vertices,
            demands.region_vertices,
            caps.region_vertices,
        ),
        instances: step(carves.instances, demands.instances, caps.instances),
        pose_blocks: step(carves.pose_blocks, demands.pose_blocks, caps.pose_blocks),
    }
}

// ═══════════════ the versioned backings and their retirement ═══════════════

/// The typed pressure refusal (the audit's "bound old-plus-new
/// memory and handle pressure explicitly"): a replacement that would
/// push the registry's transient old+new residency past the bound
/// refuses with the NUMBERS — never a silent stall, never unbounded
/// growth. The device wiring maps this onto `RendererError::Vulkan`
/// with the same fields in the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PressureRefused {
    pub old_bytes: u64,
    pub new_bytes: u64,
    pub bound: u64,
}

/// The ordering refusal (the retirement's proof rule): a slot adopts
/// a retiring generation ONLY after its own fence wait — an adoption
/// reported BEFORE the fence signaled is the hazard the ordering
/// oracle models (the pre-adoption destroy would free bytes a
/// pending submission still reads).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdoptionBeforeFence {
    pub slot: usize,
}

/// ONE retiring generation's per-slot adoption gate: slot `s` adopts
/// after the fence wait that proves `s`'s prior submission complete.
/// The generation is REAPABLE exactly when every slot adopted —
/// "retire the old backing after its last referencing fence", where
/// the referencing fences are the frame slots' own. Pure; the device
/// arenas embed one gate per retiring carve and run THESE methods.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetirementGate {
    adopted: Vec<bool>,
}

impl RetirementGate {
    /// A fresh gate (nothing adopted).
    pub fn new(slots: usize) -> Self {
        Self {
            adopted: vec![false; slots],
        }
    }

    /// Slot `s` adopts — legal only with the caller's proof that
    /// `s`'s fence SIGNALLED (the Phase-3 wait's result). The
    /// bad ordering (an adoption asserted without the signal)
    /// refuses typed: the caller must actually wait.
    pub fn adopt(&mut self, slot: usize, fence_signaled: bool) -> Result<(), AdoptionBeforeFence> {
        if !fence_signaled {
            return Err(AdoptionBeforeFence { slot });
        }
        if slot < self.adopted.len() {
            self.adopted[slot] = true;
        }
        Ok(())
    }

    /// Whether every slot adopted — the reaping condition.
    pub fn ready(&self) -> bool {
        self.adopted.iter().all(|&adopted| adopted)
    }

    /// The slots that have NOT adopted (the pressure drain's exact
    /// wait list — the targeted fences, never the device-wide idle).
    pub fn unadopted_slots(&self) -> Vec<usize> {
        self.adopted
            .iter()
            .enumerate()
            .filter_map(|(slot, &adopted)| (!adopted).then_some(slot))
            .collect()
    }

    /// D-G8-2's pressure adoption, per carve (RENDER-15's precision
    /// half): after the shared growth window drained the UNION of
    /// the retiring generations' unadopted slots, ONE generation
    /// adopts exactly ITS OWN unadopted slots — never a blanket
    /// re-adoption of a sibling's already-adopted slot (the union is
    /// the window's WAIT list, not the adoption list). The drain's
    /// proof is carried as data: every slot this gate still needs
    /// must appear in `drained` (the window's Ok covered it), and a
    /// slot outside that proof refuses typed — the same fail-closed
    /// rule as [`RetirementGate::adopt`], so a wiring bug that waits
    /// the wrong list can never adopt on an unproven say-so. Returns
    /// the adopted slots (the per-carve precision's observable: the
    /// already-adopted never reappear).
    pub fn adopt_drained(&mut self, drained: &[usize]) -> Result<Vec<usize>, AdoptionBeforeFence> {
        let pending = self.unadopted_slots();
        for &slot in &pending {
            if !drained.contains(&slot) {
                return Err(AdoptionBeforeFence { slot });
            }
        }
        for &slot in &pending {
            self.adopted[slot] = true;
        }
        Ok(pending)
    }
}

/// One backing generation in a [`VersionedBackings`] registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackingGeneration<T> {
    /// The monotonic generation id.
    pub id: u64,
    /// The backing's own payload (the device handles; a plain
    /// marker in the tests).
    pub payload: T,
    /// The backing's resident bytes (the pressure bound's
    /// currency).
    pub resident_bytes: u64,
    gate: RetirementGate,
    retiring: bool,
}

/// The versioned-backing registry (the audit's second change item):
/// `install` publishes a NEW generation without any device-wide
/// idle — the previous generation turns RETIRING behind a fresh
/// [`RetirementGate`] — every slot adopts after its own fence wait,
/// and `reap` releases the retirements whose last referencing fence
/// signaled. The transient old+new residency is bounded: an install
/// that would exceed `old_plus_new_bound` refuses
/// [`PressureRefused`] (the wiring drains the unadopted slots'
/// fences and retries — the explicit pressure handling).
///
/// The frame arenas' device states embed the gate half directly
/// (their carves keep their own fields; the surgical wiring), and
/// this registry is the whole contract those gates implement —
/// unit-pinned here with BOTH retirement orderings, and the shape a
/// future full-registry migration (the pose tier's versioned
/// descriptor sets) adopts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionedBackings<T> {
    slots: usize,
    bound: u64,
    generations: Vec<BackingGeneration<T>>,
    next_id: u64,
}

impl<T> VersionedBackings<T> {
    /// A fresh registry over `slots` frame slots with the
    /// old+new residency `bound` (bytes).
    pub fn new(slots: usize, old_plus_new_bound: u64) -> Self {
        Self {
            slots,
            bound: old_plus_new_bound,
            generations: Vec::new(),
            next_id: 1,
        }
    }

    /// Installs a NEW generation (the current one turns retiring
    /// behind a fresh gate). The pressure rule: the resulting
    /// old+new residency must stay within the bound — the ordinary
    /// one-transition shape (current + new) admits; a SECOND
    /// concurrent retirement refuses typed. NO fence waits here:
    /// the install never stalls (a slow outstanding slot delays the
    /// RETIREMENT, never the install).
    pub fn install(&mut self, payload: T, new_bytes: u64) -> Result<u64, PressureRefused> {
        let old_bytes = self.resident_bytes();
        if old_bytes + new_bytes > self.bound {
            return Err(PressureRefused {
                old_bytes,
                new_bytes,
                bound: self.bound,
            });
        }
        for generation in &mut self.generations {
            generation.retiring = true;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.generations.push(BackingGeneration {
            id,
            payload,
            resident_bytes: new_bytes,
            gate: RetirementGate::new(self.slots),
            retiring: false,
        });
        Ok(id)
    }

    /// Slot `s` adopts every RETIRING generation (the Phase-3
    /// hook's call — legal only with `s`'s fence signaled).
    pub fn adopt(&mut self, slot: usize, fence_signaled: bool) -> Result<(), AdoptionBeforeFence> {
        for generation in &mut self.generations {
            if generation.retiring {
                generation.gate.adopt(slot, fence_signaled)?;
            }
        }
        Ok(())
    }

    /// REAPS the ready retirements (every slot adopted — the last
    /// referencing fence signaled): they leave the registry, their
    /// payloads returned to the caller for release. The retirement's
    /// end.
    pub fn reap(&mut self) -> Vec<BackingGeneration<T>> {
        let mut index = 0;
        let mut reaped = Vec::new();
        while index < self.generations.len() {
            if self.generations[index].retiring && self.generations[index].gate.ready() {
                reaped.push(self.generations.remove(index));
            } else {
                index += 1;
            }
        }
        reaped
    }

    /// The CURRENT (non-retiring) generation.
    pub fn current(&self) -> Option<&BackingGeneration<T>> {
        self.generations.iter().find(|g| !g.retiring)
    }

    /// The registry's resident bytes — current PLUS retiring (the
    /// old+new shape the bound watches).
    pub fn resident_bytes(&self) -> u64 {
        self.generations
            .iter()
            .map(|g| g.resident_bytes)
            .sum::<u64>()
    }

    /// The retiring generation count (the registry's transient
    /// over-residency).
    pub fn retiring_len(&self) -> usize {
        self.generations.iter().filter(|g| g.retiring).count()
    }
}

// ═══════════════ the bounded upload chunks ═══════════════

/// One upload item: its whole byte length and its SPLIT GRAIN — the
/// boundary quantum the copies respect. A tightly packed texture's
/// grain is one row (width × texel bytes; a block-compressed format
/// would carry its block-row bytes — the same parameter); a buffer's
/// grain is 1 (any byte boundary). An item smaller than or equal to
/// the chunk budget is never split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadItem {
    pub bytes: u64,
    pub grain: u64,
}

/// One planned slice of one item (a byte range inside the item).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkSlice {
    /// The item's index in the planned order.
    pub item: usize,
    /// The slice's byte range inside the item (start grain-aligned).
    pub byte_range: Range<u64>,
}

/// One chunk: the slices it stages, and their byte sum (≤ the budget
/// unless a single unsplittable slice exceeds it — see
/// [`plan_upload_chunks`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkLayout {
    pub slices: Vec<ChunkSlice>,
    pub bytes: u64,
}

/// The bounded-chunk plan for one attach's whole upload demand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkPlan {
    pub chunks: Vec<ChunkLayout>,
}

impl ChunkPlan {
    /// The whole plan's byte total (every item's every slice) — the
    /// monolithic demand the chunks reproduce.
    pub fn total_bytes(&self) -> u64 {
        self.chunks.iter().map(|chunk| chunk.bytes).sum()
    }

    /// The chunk count the caller must drive to completion.
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }
}

/// Splits the items into bounded chunks (the audit's fourth change
/// item: "split asset uploads into bounded chunks"): items in order,
/// each item sliced at GRAIN boundaries into pieces no larger than
/// `chunk_budget`, the slices greedy-packed into chunks whose byte
/// sum stays under the budget. A single slice larger than the budget
/// (an item whose grain exceeds the budget — an unsplittable shape)
/// rides a chunk of its own: the budget bounds the BATCHABLE bytes,
/// and the pool's cap remains the typed refusal for a region the
/// backing cannot serve. Every slice starts at a grain multiple;
/// slices never span chunks; the concatenation of an item's slices
/// is exactly the item (the chunked-equals-monolithic oracle).
pub fn plan_upload_chunks(items: &[UploadItem], chunk_budget: u64) -> ChunkPlan {
    let budget = chunk_budget.max(1);
    let mut slices = Vec::new();
    for (item, upload) in items.iter().enumerate() {
        let grain = upload.grain.max(1);
        let grain = grain.min(budget.max(grain)); // a grain above the budget is unsplittable
        let per_slice = (budget / grain).max(1) * grain;
        let mut start = 0;
        while start < upload.bytes {
            let len = per_slice.min(upload.bytes - start);
            slices.push(ChunkSlice {
                item,
                byte_range: start..start + len,
            });
            start += len;
        }
    }
    let mut chunks: Vec<ChunkLayout> = Vec::new();
    for slice in slices {
        let len = slice.byte_range.end - slice.byte_range.start;
        let fits = chunks
            .last()
            .is_some_and(|chunk| chunk.bytes + len <= budget);
        if !fits {
            chunks.push(ChunkLayout {
                slices: Vec::new(),
                bytes: 0,
            });
        }
        let chunk = chunks.last_mut().expect("the push above seeded the chunk");
        chunk.bytes += len;
        chunk.slices.push(slice);
    }
    ChunkPlan { chunks }
}

/// The aggregated ticket identity (the audit's "aggregate their
/// tickets and publish only after all chunks succeed"): one entry
/// per UNRESOLVED chunk — a chunk whose inline wait PROVED
/// completion contributes none (nothing pending); a stuck chunk's
/// ticket stays until its fence signals. The publish gate is
/// [`Self::publishes`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChunkTickets {
    pub pending: Vec<u64>,
    pub total_chunks: usize,
}

impl ChunkTickets {
    /// Whether the aggregate may publish: every chunk succeeded
    /// (no pending ticket remains).
    pub fn publishes(&self) -> bool {
        self.pending.is_empty()
    }

    /// Records a chunk's unresolved ticket.
    pub fn push_pending(&mut self, ticket: u64) {
        self.pending.push(ticket);
    }

    /// Records a chunk's proven completion.
    pub fn note_completed(&mut self) {
        self.total_chunks = self.total_chunks.saturating_add(1);
    }
}

/// One tiled copy: a contiguous run of WHOLE rows (the row/block
/// boundary discipline — never a partial row), staged as one slice
/// and copied into the image at `row_start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileCopy {
    /// The tile's first row (the copy's imageOffset.y).
    pub row_start: u32,
    /// The tile's row count (the copy's imageExtent.height).
    pub rows: u32,
    /// The tile's tightly packed byte length (rows × row bytes).
    pub byte_len: u64,
}

/// Tiles a single texture larger than a staging chunk on ROW
/// boundaries (the audit's fifth change item): `rows_per_tile` is
/// the budget's whole row count (`budget / row_bytes`, at least
/// one), the tiles partition `[0, height)` in order, and every
/// tile's bytes stay within the budget. Pure arithmetic — the
/// differential oracle reassembles the tiles into the linear layout
/// byte-for-byte. A `width` or `height` of zero plans no tiles.
pub fn plan_tiled_copies(width: u32, height: u32, texel_bytes: u64, budget: u64) -> Vec<TileCopy> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let row_bytes = u64::from(width) * texel_bytes;
    let rows_per_tile = (budget.max(1) / row_bytes.max(1)).max(1) as u32;
    let mut tiles = Vec::new();
    let mut row_start = 0_u32;
    while row_start < height {
        let rows = rows_per_tile.min(height - row_start);
        tiles.push(TileCopy {
            row_start,
            rows,
            byte_len: u64::from(rows) * row_bytes,
        });
        row_start += rows;
    }
    tiles
}

/// The scene counts' whole staging demand (the audit's "reserve
/// from scene counts where possible"): the mesh bytes plus every
/// albedo's bytes, each region rounded to the staging alignment —
/// the total the attach's ONE batch (or first chunk) reserves the
/// backing for, so the pool grows ONCE per attach instead of per
/// staged item.
pub fn attach_staging_total(mesh_bytes: u64, texture_bytes: &[u64]) -> u64 {
    let mut total = mesh_bytes.next_multiple_of(STAGING_REGION_ALIGN);
    for bytes in texture_bytes {
        total = total.saturating_add((*bytes).next_multiple_of(STAGING_REGION_ALIGN));
    }
    total
}

/// Whether a whole attach demand needs the bounded-chunk arm: the
/// joint demand exceeds the pool's configured cap (the base's typed
/// `StagingCapacity` refusal — several individually admissible
/// resources jointly over the footprint, the audit's exact
/// scenario).
pub fn attach_needs_chunks(total_bytes: u64) -> bool {
    total_bytes > STAGING_POOL_MAX_BYTES
}

/// The reserve's capacity proof (the one-growth-event property): the
/// backing the reserve lands at for the attach's whole demand equals
/// the final capacity the per-item sequential growth reaches — the
/// same quantum, reached in ONE event instead of one per item.
pub fn reserve_capacity_for_attach(total_bytes: u64) -> u64 {
    staging_capacity_for(0, total_bytes, STAGING_POOL_MAX_BYTES)
}

// ═══════════════ the model's own battery ═══════════════

#[cfg(test)]
mod tests {
    use super::*;

    /// The reservation-equals-the-per-arena-sums oracle (the audit's
    /// "plan growth once for all affected arenas"): every arena's
    /// planned target is EXACTLY the number its own independent
    /// ensure computed — the shared quantum, unchanged per arena.
    #[test]
    fn the_plan_reserves_exactly_the_per_arena_sums() {
        let carves = FrameArenaCarves {
            region_vertices: 64,
            instances: 128,
            pose_blocks: 64,
        };
        let demands = FrameArenaDemands {
            region_vertices: 3_000,
            instances: 130,
            pose_blocks: 10,
        };
        let caps = FrameArenaCaps {
            region_vertices: 36_800,
            instances: 4_096,
            pose_blocks: 512,
        };
        let plan = plan_frame_arenas(carves, demands, caps);
        assert_eq!(
            plan.region,
            ArenaStep::Carve(arena_capacity_for(64, 3_000, 36_800)),
            "the region target is the arena's own quantum"
        );
        assert_eq!(
            plan.instances,
            ArenaStep::Carve(arena_capacity_for(128, 130, 4_096)),
            "the instance target is the arena's own quantum"
        );
        assert_eq!(
            plan.pose_blocks,
            ArenaStep::Keep,
            "a demand at or below the carve keeps it (the steady state)"
        );
        // The exhaustive differential: for a grid of carves/demands,
        // the plan's every target equals the per-arena sum.
        for region_carve in [0_u32, 64, 1_024] {
            for region_demand in [0_u32, 1, 64, 65, 3_000, 36_800, 40_000] {
                let plan = plan_frame_arenas(
                    FrameArenaCarves {
                        region_vertices: region_carve,
                        instances: 64,
                        pose_blocks: 64,
                    },
                    FrameArenaDemands {
                        region_vertices: region_demand,
                        instances: 1,
                        pose_blocks: 1,
                    },
                    FrameArenaCaps {
                        region_vertices: 36_800,
                        instances: 4_096,
                        pose_blocks: 512,
                    },
                );
                let independent = arena_capacity_for(region_carve, region_demand, 36_800);
                assert!(
                    independent >= region_carve,
                    "the quantum never shrinks a carve"
                );
                assert_eq!(
                    plan.region.target().unwrap_or(region_carve),
                    independent,
                    "the plan's effective target is the arena's own quantum"
                );
            }
        }
    }

    /// The coordination differential (the audit's source trace: the
    /// three arenas each idled independently): the plan reports the
    /// base's per-arena stall count, while the coalesced wiring pays
    /// at most ONE shared drain — and the versioned tiers (region,
    /// instance) pay ZERO.
    #[test]
    fn coalesced_growth_shares_one_drain_window() {
        let caps = FrameArenaCaps {
            region_vertices: 36_800,
            instances: 4_096,
            pose_blocks: 512,
        };
        let carves = FrameArenaCarves {
            region_vertices: 64,
            instances: 64,
            pose_blocks: 64,
        };
        // All three grow: the base paid THREE device-wide idles; the
        // wiring pays at most one shared fence drain.
        let all_three = plan_frame_arenas(
            carves,
            FrameArenaDemands {
                region_vertices: 3_000,
                instances: 3_000,
                pose_blocks: 300,
            },
            caps,
        );
        assert_eq!(all_three.base_independent_idles(), 3);
        assert!(all_three.changes_any_backing());
        // Nothing grows: zero stalls either way (the steady state).
        let steady = plan_frame_arenas(
            FrameArenaCarves {
                region_vertices: 4_096,
                instances: 4_096,
                pose_blocks: 512,
            },
            FrameArenaDemands {
                region_vertices: 10,
                instances: 10,
                pose_blocks: 10,
            },
            caps,
        );
        assert_eq!(steady.base_independent_idles(), 0);
        assert!(!steady.changes_any_backing());
    }

    /// The retirement ordering, BOTH ways (the audit's "retire the
    /// old backing after its last referencing fence"): a retiring
    /// generation releases only when EVERY slot adopted after its
    /// own fence wait — reaping before the last adoption returns
    /// nothing, after it returns the generation.
    #[test]
    fn retirement_waits_for_every_slots_fence() {
        let mut backings: VersionedBackings<u64> = VersionedBackings::new(2, 1_024);
        let first = backings.install(11, 400).expect("the first install");
        let second = backings.install(22, 500).expect("the second install");
        assert_eq!(backings.retiring_len(), 1, "the old generation retired");
        assert_eq!(backings.current().map(|g| g.id), Some(second));
        // Slot 0 adopts (its fence waited): the retirement is NOT
        // ready — slot 1's submission may still read the old backing.
        backings.adopt(0, true).expect("a waited slot adopts");
        assert!(
            backings.reap().is_empty(),
            "one unadopted slot keeps the retirement"
        );
        // Slot 1 adopts: the LAST referencing fence signaled.
        backings.adopt(1, true).expect("the second slot adopts");
        let reaped = backings.reap();
        assert_eq!(reaped.len(), 1, "the ready retirement releases");
        assert_eq!(reaped[0].id, first);
        assert_eq!(reaped[0].payload, 11);
        assert_eq!(backings.retiring_len(), 0);
    }

    /// The bad ordering refused (the retirement's proof rule): an
    /// adoption asserted BEFORE the slot's fence signaled is the
    /// hazard — the model refuses it typed, so the wiring can never
    /// reap on an unwaited slot's say-so.
    #[test]
    fn adoption_before_the_fence_signals_is_refused() {
        let mut backings: VersionedBackings<u64> = VersionedBackings::new(2, 1_024);
        backings.install(1, 100).expect("install");
        backings.install(2, 200).expect("install");
        let refusal = backings
            .adopt(1, false)
            .expect_err("an unwaited slot never adopts");
        assert_eq!(refusal, AdoptionBeforeFence { slot: 1 });
        assert!(
            backings.reap().is_empty(),
            "nothing reaped on an unproven adoption"
        );
        // The gate form carries the same rule (the device arenas'
        // embedded half).
        let mut gate = RetirementGate::new(3);
        assert!(gate.unadopted_slots().len() == 3);
        assert_eq!(
            gate.adopt(2, false),
            Err(AdoptionBeforeFence { slot: 2 }),
            "the gate refuses the unwaited adoption"
        );
        gate.adopt(2, true).expect("the waited adoption");
        assert_eq!(gate.unadopted_slots(), vec![0, 1]);
        assert!(!gate.ready());
    }

    /// RENDER-15's per-carve precision (D-G8-2's pressure adoption,
    /// the gate half): the shared window drains the UNION of the
    /// retiring generations' unadopted slots — one generation's
    /// pressure adoption takes EXACTLY its own unadopted slots from
    /// that union, never a blanket re-adoption of a slot it already
    /// adopted. The returned adoption list is the observable: the
    /// already-adopted slot must not reappear (the pre-fix wiring
    /// force-adopted the whole union against every carve).
    #[test]
    fn the_pressure_adoption_takes_exactly_the_carves_own_unadopted_slots() {
        let mut gate = RetirementGate::new(3);
        gate.adopt(0, true)
            .expect("slot 0 adopted at its Phase-3 hook");
        // The window's union covers every carve's unadopted — slot 0
        // appears only because a SIBLING carve still needs it.
        let adopted = gate
            .adopt_drained(&[0, 1, 2])
            .expect("the union covers this gate's own unadopted");
        assert_eq!(
            adopted,
            vec![1, 2],
            "the already-adopted slot 0 never re-adopts"
        );
        assert!(gate.ready(), "every own slot adopted");
        // A fully-adopted carve adopts nothing more.
        assert_eq!(
            gate.adopt_drained(&[0, 1, 2]).expect("nothing pending"),
            Vec::<usize>::new()
        );
    }

    /// RENDER-15's fail-closed proof rule: a pressure adoption asked
    /// to take a slot the window's drain list did NOT prove refuses
    /// typed and adopts NOTHING — the wiring bug that waits the wrong
    /// list can never adopt on an unproven say-so (the same rule as
    /// `adopt`'s fence proof, carried as data).
    #[test]
    fn the_pressure_adoption_refuses_an_unproven_slot_without_adopting_anything() {
        let mut gate = RetirementGate::new(3);
        gate.adopt(0, true)
            .expect("slot 0 adopted at its Phase-3 hook");
        assert_eq!(
            gate.adopt_drained(&[1]),
            Err(AdoptionBeforeFence { slot: 2 }),
            "slot 2 needs the drain's proof — the list does not carry it"
        );
        assert_eq!(
            gate.unadopted_slots(),
            vec![1, 2],
            "the refusal adopted nothing"
        );
        assert!(!gate.ready());
    }

    /// The pressure bound (the audit's "bound old-plus-new memory"):
    /// the ordinary one-transition shape admits (current + new ≤
    /// bound); a SECOND concurrent retirement refuses TYPED with the
    /// numbers — never a silent stall, never unbounded growth.
    #[test]
    fn old_plus_new_is_bounded_with_a_typed_refusal() {
        let mut backings: VersionedBackings<u64> = VersionedBackings::new(2, 1_000);
        backings.install(1, 600).expect("the first carve");
        // The one-transition shape: 600 (old) + 400 (new) = the bound.
        backings.install(2, 400).expect("the transition admits");
        assert_eq!(backings.resident_bytes(), 1_000);
        // A further install without any adoption: old+new over the
        // bound — the typed refusal.
        let refusal = backings
            .install(3, 10)
            .expect_err("the unbounded transition refuses");
        assert_eq!(
            refusal,
            PressureRefused {
                old_bytes: 1_000,
                new_bytes: 10,
                bound: 1_000
            }
        );
        // The pressure handling is EXPLICIT, not a stall: adopt both
        // slots (the targeted fence waits), reap, and the install
        // proceeds.
        backings.adopt(0, true).expect("adopt");
        backings.adopt(1, true).expect("adopt");
        assert_eq!(backings.reap().len(), 1);
        backings
            .install(3, 10)
            .expect("the drained registry admits");
    }

    /// A slow outstanding slot delays the RETIREMENT, never the
    /// install (the audit's "repeat with one slow outstanding slot"
    /// acceptance, modelled): the install publishes immediately with
    /// the old generation retained — the memory cost is the bounded
    /// old+new, the frame cost is zero.
    #[test]
    fn a_slow_slot_delays_retirement_never_the_install() {
        let mut backings: VersionedBackings<u64> = VersionedBackings::new(2, u64::MAX);
        backings.install(1, 100).expect("install");
        let started = std::time::Instant::now();
        let second = backings.install(2, 100).expect("the install never waits");
        assert!(
            started.elapsed().as_millis() < 50,
            "no stall in the install"
        );
        assert_eq!(backings.current().map(|g| g.id), Some(second));
        assert_eq!(
            backings.retiring_len(),
            1,
            "the slow slot's retirement pends"
        );
        assert_eq!(backings.resident_bytes(), 200, "the bounded old+new");
    }

    /// The chunked-equals-monolithic oracle (the audit's "several
    /// individually admissible resources"): for demands that fit one
    /// chunk the plan IS the monolithic batch (one chunk, whole
    /// items); beyond it, every chunk stays under the budget, the
    /// slices partition each item exactly (the concatenation is the
    /// item), and the order is preserved.
    #[test]
    fn chunked_uploads_match_the_monolithic_plan() {
        let items = [
            UploadItem {
                bytes: 8_192,
                grain: 1,
            }, // a mesh
            UploadItem {
                bytes: 262_144,
                grain: 1_024,
            }, // a 256×256 RGBA8 texture (row grain)
            UploadItem {
                bytes: 262_144,
                grain: 1_024,
            },
        ];
        // A budget over the whole demand: ONE chunk, whole items —
        // the monolithic shape (today's single-batch attach).
        let monolithic = plan_upload_chunks(&items, 1024 * 1024);
        assert_eq!(monolithic.chunk_count(), 1);
        assert_eq!(
            monolithic.chunks[0].slices,
            vec![
                ChunkSlice {
                    item: 0,
                    byte_range: 0..8_192
                },
                ChunkSlice {
                    item: 1,
                    byte_range: 0..262_144
                },
                ChunkSlice {
                    item: 2,
                    byte_range: 0..262_144
                },
            ],
            "an admissible demand keeps the monolithic plan"
        );
        // A budget under the joint demand: bounded chunks.
        let budget = 300_000_u64;
        let chunked = plan_upload_chunks(&items, budget);
        assert!(chunked.chunk_count() >= 2);
        assert_eq!(
            chunked.total_bytes(),
            items.iter().map(|item| item.bytes).sum::<u64>(),
            "the chunks reproduce the whole demand"
        );
        for chunk in &chunked.chunks {
            let oversize_slice = chunk
                .slices
                .iter()
                .any(|slice| (slice.byte_range.end - slice.byte_range.start) > budget);
            assert!(
                chunk.bytes <= budget || oversize_slice,
                "a chunk stays under the budget unless a single unsplittable slice exceeds it"
            );
        }
        // The per-item reassembly: each item's slices, concatenated,
        // are exactly the item — disjoint, ordered, grain-aligned.
        for (index, item) in items.iter().enumerate() {
            let mut cursor = 0_u64;
            for slice in chunked
                .chunks
                .iter()
                .flat_map(|chunk| &chunk.slices)
                .filter(|slice| slice.item == index)
            {
                assert_eq!(slice.byte_range.start, cursor, "disjoint and ordered");
                assert_eq!(
                    slice.byte_range.start % item.grain.max(1),
                    0,
                    "the slice starts on a grain (row/block) boundary"
                );
                cursor = slice.byte_range.end;
            }
            assert_eq!(
                cursor, item.bytes,
                "item {index}: the slices cover it exactly"
            );
        }
    }

    /// The publish gate (the audit's "publish only after all chunks
    /// succeed"): one unresolved chunk holds the publication; every
    /// chunk resolved publishes.
    #[test]
    fn publish_waits_for_every_chunk() {
        let mut tickets = ChunkTickets::default();
        assert!(tickets.publishes(), "an empty aggregate publishes");
        tickets.note_completed();
        tickets.note_completed();
        assert!(tickets.publishes(), "proven completions publish");
        tickets.push_pending(7);
        assert!(!tickets.publishes(), "one pending chunk holds the publish");
        tickets.push_pending(8);
        assert!(!tickets.publishes());
        // The retry shape (the audit's "inject an error between
        // chunks, then retry"): the failed aggregate NEVER publishes;
        // the retry's fresh aggregate does.
        let mut retry = ChunkTickets::default();
        retry.note_completed();
        retry.note_completed();
        retry.note_completed();
        assert!(retry.publishes());
    }

    /// The tiled-vs-linear differential (the audit's "tiling copies
    /// on row/block boundaries", pure arithmetic): the tiles partition
    /// the rows in order, every tile's bytes stay within the budget,
    /// each tile starts on a row boundary, and reassembling the
    /// tiles' row slices reproduces the linear layout byte-for-byte.
    #[test]
    fn tiled_copies_reassemble_the_linear_layout() {
        let (width, height, texel) = (256_u32, 1_024_u32, 4_u64);
        let budget = 262_144_u64; // one quarter of the 1 MiB image
        let linear: Vec<u8> = (0..width as u64 * height as u64 * texel)
            .map(|i| (i % 251) as u8)
            .collect();
        let row_bytes = width as u64 * texel;
        let tiles = plan_tiled_copies(width, height, texel, budget);
        assert!(tiles.len() >= 2, "an oversized texture tiles");
        let mut reassembled = Vec::with_capacity(linear.len());
        let mut next_row = 0_u32;
        for tile in &tiles {
            assert_eq!(
                tile.row_start, next_row,
                "the tiles partition the rows in order"
            );
            assert!(
                tile.byte_len <= budget,
                "every tile stays within the chunk budget"
            );
            assert_eq!(
                tile.byte_len,
                u64::from(tile.rows) * row_bytes,
                "whole tightly packed rows"
            );
            let start = tile.row_start as u64 * row_bytes;
            reassembled
                .extend_from_slice(&linear[start as usize..(start + tile.byte_len) as usize]);
            next_row += tile.rows;
        }
        assert_eq!(next_row, height, "the tiles cover every row");
        assert_eq!(reassembled, linear, "tiled == linear, byte for byte");
        // The equivalence with the chunk planner's texture face: an
        // item carrying the texture's row grain slices into EXACTLY
        // the tiles (one arithmetic, two faces).
        let item = [UploadItem {
            bytes: linear.len() as u64,
            grain: row_bytes,
        }];
        let via_chunks = plan_upload_chunks(&item, budget);
        let chunk_tiles: Vec<(u32, u64)> = via_chunks
            .chunks
            .iter()
            .flat_map(|chunk| &chunk.slices)
            .map(|slice| {
                (
                    (slice.byte_range.start / row_bytes) as u32,
                    (slice.byte_range.end - slice.byte_range.start),
                )
            })
            .collect();
        let tiled: Vec<(u32, u64)> = tiles
            .iter()
            .map(|tile| (tile.row_start, tile.byte_len))
            .collect();
        assert_eq!(
            chunk_tiles, tiled,
            "the chunk planner and the tiling planner are the same arithmetic"
        );
    }

    /// The reserve oracle (the audit's "reserve from scene counts
    /// where possible"): the scene counts' whole demand reserves the
    /// backing ONCE — the capacity the reserve lands at equals the
    /// final capacity the per-item sequential growth reaches.
    #[test]
    fn the_scene_counts_reserve_the_backing_once() {
        let mesh = 8_192_u64;
        let textures = [262_144_u64; 3];
        let total = attach_staging_total(mesh, &textures);
        assert_eq!(total, 8_192 + 3 * 262_144, "the aligned whole demand");
        assert!(
            !attach_needs_chunks(total),
            "today's attach set fits one batch"
        );
        assert!(attach_needs_chunks(total + STAGING_POOL_MAX_BYTES));
        // The one-event property: the reserve's capacity is the
        // demand's power-of-two quantum — the SAME final capacity a
        // per-item sequential growth reaches (the staging seam's own
        // quantum, single-sourced; the committed cursor accumulates
        // exactly as the bump allocator's regions do).
        let reserved = reserve_capacity_for_attach(total);
        let mut committed = 0_u64;
        let mut capacity = 0_u64;
        for demand in std::iter::once(mesh).chain(textures.iter().copied()) {
            committed += demand.next_multiple_of(STAGING_REGION_ALIGN);
            capacity = staging_capacity_for(capacity, committed, STAGING_POOL_MAX_BYTES);
        }
        assert_eq!(
            reserved, capacity,
            "the reserve reaches the sequential growth's final capacity in ONE event"
        );
    }
}
