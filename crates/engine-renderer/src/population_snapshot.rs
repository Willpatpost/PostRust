//! R7 — the immutable-population / sparse-update submission path
//! (the project-review rendering finding R7): renderer-owned
//! population snapshots with generational handles, a bounded update
//! API that validates changed elements and affected pose references
//! immediately, content revisions with dirty-span logs, and
//! per-in-flight-slot revision tracking with a bounded log and
//! full-copy fallbacks.
//!
//! **The cost finding** (the audit's trace): every populated frame
//! through the borrowed-input compatibility path feeds the full
//! population's bytes to the content digests (96 B per instance, 704
//! B per pose block — 3.2 MiB per submission at the 4,096-instance
//! cap) and validates every instance, EVEN for identical inputs,
//! because a borrowed slice's identity is only as good as what the
//! renderer can re-prove about it each frame (the T05/R1 token +
//! digest contract — the correctness bearer for recycled allocator
//! addresses and missed bumps, kept intact on that path).
//!
//! **This module's answer:** move the population INTO the renderer
//! (an immutable snapshot retained once through
//! [`crate::Renderer::retain_population`] /
//! [`PopulationStore::retain`]), where identity needs no per-frame
//! re-proof: the store mints a globally-unique content revision at
//! every mutation and records exactly which packed-byte spans
//! changed. A stable snapshot then submits with ZERO per-frame
//! population work — no validation, no digest, no repack (the
//! operation-count bound the finding states); a sparse edit repacks
//! its own stride and writes only the dirty spans into the lagging
//! frame slots; a layout change (count, partition, resize) or a
//! dense edit falls back to the full copy.
//!
//! **Identity across address reuse, by construction:** the snapshot
//! owns its element lists and packed bytes (no borrowed caller
//! storage exists to recycle), the handle is generational (a
//! released snapshot's store slot is recycled at a NEW generation —
//! the stale handle refuses), and revisions are minted from one
//! monotone counter per store, so no two snapshots can present the
//! same revision number. Each in-flight slot tracks the
//! (identity, revision, carve epoch) it holds; a slot lagging within
//! the log's reach receives the MERGED union of the interim spans;
//! anything older, foreign, or dense takes the full copy — the safe
//! direction everywhere.
//!
//! **The write-path boundary (G4's F-2, recorded as owner-rig):**
//! the instance carve's write API gained a span form
//! (`vulkan/passes/proxy_draw.rs`'s `write_slot_spans`), but the
//! pose carve's lives in `skinned_draw.rs` — the compiled
//! `MATERIAL_COUNT` descriptor-family territory the G4 note fences
//! for the bonus lane — so the pose half ships REVISION-GATED
//! WHOLE-REGION writes ([`sparse_pose_write_plan`] never returns
//! spans): its per-frame win is the admission side (no digest, no
//! validation, no repack), and its span machinery is recorded and
//! measured for the pose carve's own future span-write step.
//!
//! **Device-free by construction** (the census's standing
//! convention): the store, the records, and the decision functions
//! are pure CPU state — the census and the witness battery drive
//! the SAME functions the frame flow's upload site consumes
//! ([`sparse_write_plan`], [`write_instance_region_sparse`],
//! [`SparseSlotRecords`]), with only the mapped regions modeled as
//! buffers.

use std::collections::VecDeque;

use crate::RendererError;
use crate::animation::{HUMANOID_JOINTS, POSE_STRIDE, ensure_pose_capacity, pack_pose_bytes};
use crate::config::FRAMES_IN_FLIGHT;
use crate::proxy_instances::{
    INSTANCE_STRIDE, InstancePackError, ProxyInstance, ensure_instance_capacity,
    repack_populations_bounded, write_instance_bytes_at,
};
use crate::renderer::ProxyPopulation;

/// One pose block — the npc kind's skin-matrix list in pose-index
/// order (the borrowed-input path's `npc_poses` element type, named
/// for this module's public surface).
pub type PoseBlock = [[[f32; 4]; 4]; HUMANOID_JOINTS];

/// The per-frame slot count the sparse records track (the frame
/// flow's own ping-pong width).
const SLOTS: usize = FRAMES_IN_FLIGHT as usize;

/// The bounded dirty-span list's capacity: an update whose merged
/// spans exceed this count records the DENSE marker instead —
/// lagging slots take the full copy, never a partial list that
/// cannot represent the change. 64 covers the acceptance's 1%-dirty
/// scenario at the 4,096-instance cap (41 disjoint edits) with the
/// whole list still a few hundred bytes.
pub const MAX_DIRTY_SPANS: usize = 64;

/// The revision log's capacity: the most recent revisions whose
/// spans are retained. A slot lagging beyond the log's reach (an
/// evicted entry sits inside its lag) takes the full copy — the
/// bounded log's honest fallback.
pub const REVISION_LOG_ENTRIES: usize = 8;

/// The store's live-snapshot bound (retain refuses above it —
/// release recycles a slot).
pub const MAX_LIVE_SNAPSHOTS: usize = 4;

/// One packed-byte span within a half's retained bytes (byte
/// offset, byte length).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteSpan {
    pub offset: u32,
    pub len: u32,
}

/// A bounded, coalesced span list — what one revision changed in
/// one half, and what a lagging slot must receive. `dense` is the
/// marker for changes the list cannot represent (too many spans, or
/// at least half the half's bytes): the full-copy fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpanSet {
    spans: [ByteSpan; MAX_DIRTY_SPANS],
    count: u8,
    dense: bool,
}

impl SpanSet {
    /// The empty set (nothing changed).
    pub const fn empty() -> Self {
        Self {
            spans: [ByteSpan { offset: 0, len: 0 }; MAX_DIRTY_SPANS],
            count: 0,
            dense: false,
        }
    }

    /// The dense marker (the full-copy fallback's trigger).
    pub const fn dense() -> Self {
        Self {
            spans: [ByteSpan { offset: 0, len: 0 }; MAX_DIRTY_SPANS],
            count: 0,
            dense: true,
        }
    }

    /// Builds the bounded set from raw spans (sorted, coalesced —
    /// overlapping and adjacent spans merge; an over-bound input
    /// records the dense marker).
    pub fn from_spans(raw: &[ByteSpan]) -> Self {
        let mut sorted: Vec<ByteSpan> = raw.to_vec();
        sorted.sort_unstable_by_key(|span| span.offset);
        let mut coalesced: Vec<ByteSpan> = Vec::with_capacity(sorted.len());
        for span in sorted {
            if span.len == 0 {
                continue;
            }
            match coalesced.last_mut() {
                Some(last) if span.offset as u64 <= last.offset as u64 + last.len as u64 => {
                    let end = (span.offset as u64 + span.len as u64)
                        .max(last.offset as u64 + last.len as u64);
                    last.len = (end - last.offset as u64) as u32;
                }
                _ => coalesced.push(span),
            }
        }
        if coalesced.len() > MAX_DIRTY_SPANS {
            return Self::dense();
        }
        let mut set = Self::empty();
        for (index, span) in coalesced.iter().enumerate() {
            set.spans[index] = *span;
        }
        set.count = coalesced.len() as u8;
        set
    }

    /// Whether nothing changed (no spans, not dense).
    pub fn is_empty(&self) -> bool {
        !self.dense && self.count == 0
    }

    /// Whether the change is unrepresentable as spans (the
    /// full-copy fallback).
    pub fn is_dense(&self) -> bool {
        self.dense
    }

    /// The spans (empty on the dense marker).
    pub fn spans(&self) -> &[ByteSpan] {
        if self.dense || self.count == 0 {
            &[]
        } else {
            &self.spans[..self.count as usize]
        }
    }

    /// The spans' total bytes (0 on the dense marker — the fallback
    /// writes the whole half instead).
    pub fn bytes(&self) -> u64 {
        self.spans().iter().map(|span| span.len as u64).sum()
    }

    /// Applies the density rule against the half's packed length:
    /// an edit covering at least half the half's bytes is cheaper to
    /// full-copy (the mint-time rule, where the length is known).
    pub fn enforce_density(self, half_len: usize) -> Self {
        if !self.dense && self.bytes() * 2 >= half_len as u64 {
            Self::dense()
        } else {
            self
        }
    }
}

impl Default for SpanSet {
    fn default() -> Self {
        Self::empty()
    }
}

/// One logged revision: what changed in each half at that revision.
/// A layout change (any count change — the per-kind instance split
/// or the pose-block count) marks its half DENSE: the packed offsets
/// shifted, and a lagging slot's region is repaired by the full
/// copy, never by spans against a stale layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RevisionEntry {
    pub revision: u64,
    pub instance: SpanSet,
    pub pose: SpanSet,
}

/// The bounded revision log: the most recent [`REVISION_LOG_ENTRIES`]
/// revisions' entries, with `base` — the oldest revision whose
/// changes are still fully described (a slot at `base` or later can
/// be span-repaired; anything older takes the full copy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionLog {
    base: u64,
    entries: VecDeque<RevisionEntry>,
}

impl RevisionLog {
    /// A fresh snapshot's log: empty (the retain's full pack IS the
    /// retain revision; nothing changed since), reaching back to
    /// the retain revision itself.
    fn at_retain(revision: u64) -> Self {
        Self {
            base: revision,
            entries: VecDeque::new(),
        }
    }

    /// Whether a slot holding `revision` can be span-repaired to the
    /// current revision (every change in between is still logged).
    fn reachable(&self, revision: u64) -> bool {
        revision >= self.base
    }

    /// Records one minted revision (evicting past the bound — the
    /// evicted entries' laggards take the full copy).
    fn push(&mut self, entry: RevisionEntry) {
        self.entries.push_back(entry);
        while self.entries.len() > REVISION_LOG_ENTRIES {
            self.entries.pop_front();
        }
        if let Some(front) = self.entries.front() {
            self.base = front.revision - 1;
        }
    }

    /// The entries newer than `revision` (the interim changes a
    /// lagging slot must receive), oldest first.
    fn entries_after(&self, revision: u64) -> impl Iterator<Item = &RevisionEntry> {
        self.entries
            .iter()
            .filter(move |entry| entry.revision > revision)
    }
}

/// What one slot's region needs to reach the current revision (the
/// pure decision the upload site, the census, and the oracle battery
/// all consume — ONE implementation).
///
/// The `Spans` variant carries the bounded span list inline (~0.5 KiB
/// at the 64-span bound): the plan is a short-lived stack value whose
/// `Copy` is the contract (the upload site returns it through, the
/// harnesses compare it) — boxing would cost a heap touch per
/// decision on the hot path, so the size difference is taken
/// deliberately.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SparseWritePlan {
    /// The region already holds the revision's bytes (or no byte
    /// changed in between): nothing to write; the record may
    /// advance.
    Skip,
    /// Copy exactly these spans from the current bytes (the merged
    /// union of the interim changes).
    Spans(SpanSet),
    /// Copy the whole half (an unknown record, a foreign source, a
    /// replaced carve, a beyond-the-log lag, or a dense change).
    FullCopy,
}

impl SparseWritePlan {
    /// The bytes this plan writes into the region.
    pub fn written_bytes(&self, full_len: usize) -> usize {
        match self {
            Self::Skip => 0,
            Self::Spans(spans) => spans.bytes() as usize,
            Self::FullCopy => full_len,
        }
    }
}

/// R7 — the INSTANCE half's write plan for one slot: the merged
/// union of the interim spans when the record's lineage reaches
/// back within the log; the full copy for anything unknown, foreign
/// (a revision this snapshot did not mint — revisions are globally
/// unique, so another source's record is not this one's lineage), a
/// replaced carve (spans cannot repair uninitialized memory), or
/// beyond the log's reach. Pure: the upload site, the census, and
/// the oracle harness call this one function.
pub fn sparse_write_plan(
    slot_revision: u64,
    slot_epoch: u64,
    carve_epoch: u64,
    log: &RevisionLog,
    revision: u64,
) -> SparseWritePlan {
    if slot_epoch != carve_epoch {
        // A REPLACED carve (a growth commit or a pipeline
        // replacement published a fresh epoch): the region's prior
        // content is gone — spans can only repair bytes that are
        // still there.
        return SparseWritePlan::FullCopy;
    }
    if slot_revision == revision {
        return SparseWritePlan::Skip;
    }
    if slot_revision == 0 || slot_revision > revision {
        return SparseWritePlan::FullCopy;
    }
    if !log.reachable(slot_revision) {
        // The bounded log evicted an entry inside this slot's lag.
        return SparseWritePlan::FullCopy;
    }
    let mut merged: Vec<ByteSpan> = Vec::new();
    for entry in log.entries_after(slot_revision) {
        if entry.instance.is_dense() {
            return SparseWritePlan::FullCopy;
        }
        merged.extend_from_slice(entry.instance.spans());
    }
    if merged.is_empty() {
        // No instance byte changed in between (the pose-only
        // revision — the garage split): the region already holds
        // the current bytes.
        return SparseWritePlan::Skip;
    }
    let spans = SpanSet::from_spans(&merged);
    if spans.is_dense() {
        SparseWritePlan::FullCopy
    } else {
        SparseWritePlan::Spans(spans)
    }
}

/// R7 — the POSE half's write plan: `Skip` when nothing changed in
/// between, the FULL COPY otherwise. Never spans — the pose carve's
/// write API is whole-region (the G4-F-2 boundary this module's
/// docs record); the pose spans are still logged and measured for
/// that future step.
pub fn sparse_pose_write_plan(
    slot_revision: u64,
    slot_epoch: u64,
    carve_epoch: u64,
    log: &RevisionLog,
    revision: u64,
) -> SparseWritePlan {
    if slot_epoch != carve_epoch {
        return SparseWritePlan::FullCopy;
    }
    if slot_revision == revision {
        return SparseWritePlan::Skip;
    }
    if slot_revision == 0 || slot_revision > revision || !log.reachable(slot_revision) {
        return SparseWritePlan::FullCopy;
    }
    for entry in log.entries_after(slot_revision) {
        if !entry.pose.is_empty() {
            return SparseWritePlan::FullCopy;
        }
    }
    SparseWritePlan::Skip
}

/// Copies exactly `spans`' byte ranges from `bytes` into `region`
/// (both indexed identically — the slot region and the current
/// packed bytes share the half's layout). The ONE span-application
/// implementation: the mapped carve's `write_slot_spans` and every
/// modeled region (the census's sinks, the oracle harness) run
/// through it.
pub fn apply_spans(region: &mut [u8], bytes: &[u8], spans: &SpanSet) {
    for span in spans.spans() {
        let offset = span.offset as usize;
        let len = span.len as usize;
        debug_assert!(
            offset + len <= bytes.len(),
            "a dirty span sits inside the packed half (the mint-time bound)"
        );
        debug_assert!(
            offset + len <= region.len(),
            "a dirty span sits inside the slot region (the carve bound)"
        );
        if offset + len <= bytes.len() && offset + len <= region.len() {
            region[offset..offset + len].copy_from_slice(&bytes[offset..offset + len]);
        }
    }
}

/// The per-slot sparse-population records the frame state carries
/// (the mirror of the compatibility path's `PopulationStamps` for
/// snapshot-sourced uploads): per half, the (identity, revision,
/// carve epoch) each slot's region last consumed, plus the indirect
/// block's own revision/count record (the T05 count-identity
/// discipline — the command block's bytes are a pure function of
/// the per-kind counts). The identity halves close the
/// cross-source hazard the raw revision cannot see alone: revisions
/// are globally unique, but a slot holding ANOTHER snapshot's
/// revision must full-copy, and only the recorded lineage says so.
///
/// The cross-path invalidation with the compatibility stamps (a
/// foreign borrowed-input write replaces a region's bytes) runs
/// through [`Self::note_foreign_instance`] /
/// [`Self::note_foreign_pose`] — the upload site calls them beside
/// every compatibility-path region write, and the sparse writes
/// zero the compatibility stamps per slot in the other direction
/// (at the site).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SparseSlotRecords {
    instance_identity: [u64; SLOTS],
    instance_revision: [u64; SLOTS],
    instance_epoch: [u64; SLOTS],
    pose_identity: [u64; SLOTS],
    pose_revision: [u64; SLOTS],
    pose_epoch: [u64; SLOTS],
    indirect_revision: [u64; SLOTS],
    indirect_counts: [[u32; 3]; SLOTS],
    indirect_epoch: [u64; SLOTS],
}

impl SparseSlotRecords {
    /// The all-unknown state (a fresh frame state, or the
    /// resource-replacement invalidation).
    pub const fn new() -> Self {
        Self {
            instance_identity: [0; SLOTS],
            instance_revision: [0; SLOTS],
            instance_epoch: [0; SLOTS],
            pose_identity: [0; SLOTS],
            pose_revision: [0; SLOTS],
            pose_epoch: [0; SLOTS],
            indirect_revision: [0; SLOTS],
            indirect_counts: [[0; 3]; SLOTS],
            indirect_epoch: [0; SLOTS],
        }
    }

    /// RESOURCE-REPLACEMENT INVALIDATION (the compatibility stamps'
    /// own rule): no record may keep vouching after the carves were
    /// replaced. Called at the same two sites the frame flow clears
    /// `population_stamps`.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// A FOREIGN (compatibility-path) instance-region write
    /// replaced this slot's bytes: the instance and indirect records
    /// vouch for nothing (the pose records are per-half — a foreign
    /// pose write clears them separately).
    pub fn note_foreign_instance(&mut self, slot: usize) {
        self.instance_identity[slot] = 0;
        self.instance_revision[slot] = 0;
        self.instance_epoch[slot] = 0;
        self.indirect_revision[slot] = 0;
        self.indirect_counts[slot] = [0; 3];
        self.indirect_epoch[slot] = 0;
    }

    /// A foreign pose-region write cleared this slot's pose records.
    pub fn note_foreign_pose(&mut self, slot: usize) {
        self.pose_identity[slot] = 0;
        self.pose_revision[slot] = 0;
        self.pose_epoch[slot] = 0;
    }

    /// The revision this slot's instance region holds (0 = unknown
    /// or foreign — the observable the census and oracles read).
    pub fn instance_revision(&self, slot: usize) -> u64 {
        self.instance_revision[slot]
    }

    /// The revision this slot's pose region holds.
    pub fn pose_revision(&self, slot: usize) -> u64 {
        self.pose_revision[slot]
    }

    /// The indirect block's write decision (the T05 mirror): the
    /// block rewrites when the slot's instance lineage, carve epoch,
    /// or per-kind counts moved — the count identity is separate
    /// from the payload identity (a partition change moves the
    /// command block's bytes while every byte-length stays equal).
    /// R7: the revision is RECORDED but not gated on — the block's
    /// bytes are a pure function of the counts, so a revision that
    /// moved no count rewrites nothing.
    pub fn indirect_needed(
        &self,
        slot: usize,
        identity: u64,
        counts: [u32; 3],
        carve_epoch: u64,
        _revision: u64,
    ) -> bool {
        self.instance_identity[slot] != identity
            || self.indirect_counts[slot] != counts
            || self.indirect_epoch[slot] != carve_epoch
    }

    /// Records the indirect block's write.
    pub fn record_indirect(
        &mut self,
        slot: usize,
        counts: [u32; 3],
        carve_epoch: u64,
        revision: u64,
    ) {
        self.indirect_revision[slot] = revision;
        self.indirect_counts[slot] = counts;
        self.indirect_epoch[slot] = carve_epoch;
    }

    /// The instance half's decision for one slot, over the recorded
    /// lineage (the identity-mapped pure plan — the frame flow's
    /// upload site and the write helper below consume the same
    /// construction).
    pub fn instance_plan(
        &self,
        slot: usize,
        identity: u64,
        carve_epoch: u64,
        log: &RevisionLog,
        revision: u64,
    ) -> SparseWritePlan {
        let slot_revision = if self.instance_identity[slot] == identity {
            self.instance_revision[slot]
        } else {
            0
        };
        sparse_write_plan(
            slot_revision,
            self.instance_epoch[slot],
            carve_epoch,
            log,
            revision,
        )
    }

    /// Records the instance region's state after a write (or a
    /// skip's advance — the region provably holds the revision's
    /// bytes either way).
    pub fn record_instance(&mut self, slot: usize, identity: u64, carve_epoch: u64, revision: u64) {
        self.instance_identity[slot] = identity;
        self.instance_revision[slot] = revision;
        self.instance_epoch[slot] = carve_epoch;
    }

    /// The pose half's decision for one slot (the same lineage-mapped
    /// construction; never spans — the whole-region write API).
    pub fn pose_plan(
        &self,
        slot: usize,
        identity: u64,
        carve_epoch: u64,
        log: &RevisionLog,
        revision: u64,
    ) -> SparseWritePlan {
        let slot_revision = if self.pose_identity[slot] == identity {
            self.pose_revision[slot]
        } else {
            0
        };
        sparse_pose_write_plan(
            slot_revision,
            self.pose_epoch[slot],
            carve_epoch,
            log,
            revision,
        )
    }

    /// Records the pose region's state after a write (or a skip's
    /// advance).
    pub fn record_pose(&mut self, slot: usize, identity: u64, carve_epoch: u64, revision: u64) {
        self.pose_identity[slot] = identity;
        self.pose_revision[slot] = revision;
        self.pose_epoch[slot] = carve_epoch;
    }
}

impl Default for SparseSlotRecords {
    fn default() -> Self {
        Self::new()
    }
}

/// Applies the instance half's plan to one slot's region — the ONE
/// implementation the frame flow's upload site runs against the
/// mapped carve and the census/oracle harnesses run against modeled
/// buffers: decide ([`SparseSlotRecords::instance_plan`] over the
/// recorded lineage), write (spans or the full copy), and record
/// ([`SparseSlotRecords::record_instance`]). Returns the plan
/// applied (the bytes written derive via
/// [`SparseWritePlan::written_bytes`]).
#[allow(clippy::too_many_arguments)]
pub fn write_instance_region_sparse(
    records: &mut SparseSlotRecords,
    region: &mut [u8],
    bytes: &[u8],
    slot: usize,
    identity: u64,
    carve_epoch: u64,
    revision: u64,
    log: &RevisionLog,
) -> SparseWritePlan {
    let plan = records.instance_plan(slot, identity, carve_epoch, log, revision);
    match plan {
        SparseWritePlan::Skip => {}
        SparseWritePlan::Spans(spans) => apply_spans(region, bytes, &spans),
        SparseWritePlan::FullCopy => {
            let len = bytes.len().min(region.len());
            region[..len].copy_from_slice(&bytes[..len]);
        }
    }
    records.record_instance(slot, identity, carve_epoch, revision);
    plan
}

/// The pose half's mirror (whole-region writes — see
/// [`sparse_pose_write_plan`]).
#[allow(clippy::too_many_arguments)]
pub fn write_pose_region_sparse(
    records: &mut SparseSlotRecords,
    region: &mut [u8],
    bytes: &[u8],
    slot: usize,
    identity: u64,
    carve_epoch: u64,
    revision: u64,
    log: &RevisionLog,
) -> SparseWritePlan {
    let plan = records.pose_plan(slot, identity, carve_epoch, log, revision);
    if plan == SparseWritePlan::FullCopy {
        let len = bytes.len().min(region.len());
        region[..len].copy_from_slice(&bytes[..len]);
    }
    records.record_pose(slot, identity, carve_epoch, revision);
    plan
}

/// The population kind an edit addresses (the borrowed-input path's
/// per-kind split, named for this module's public surface).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyKind {
    Npc,
    Vehicle,
    Rain,
}

impl ProxyKind {
    fn list_mut<'a>(
        self,
        npc: &'a mut Vec<ProxyInstance>,
        vehicle: &'a mut Vec<ProxyInstance>,
        rain: &'a mut Vec<ProxyInstance>,
    ) -> &'a mut Vec<ProxyInstance> {
        match self {
            Self::Npc => npc,
            Self::Vehicle => vehicle,
            Self::Rain => rain,
        }
    }

    fn list<'a>(
        self,
        npc: &'a [ProxyInstance],
        vehicle: &'a [ProxyInstance],
        rain: &'a [ProxyInstance],
    ) -> &'a [ProxyInstance] {
        match self {
            Self::Npc => npc,
            Self::Vehicle => vehicle,
            Self::Rain => rain,
        }
    }
}

/// One sparse whole-element replacement (the "one edited instance"
/// case): the element at `index` becomes `instance` — validated
/// immediately at update time, its stride's bytes repacked, its
/// dirty span recorded.
#[derive(Debug, Clone, Copy)]
pub struct InstanceReplacement<'a> {
    pub index: u32,
    pub instance: &'a ProxyInstance,
}

/// One sparse pose-block replacement (the advancing walk cycle's
/// shape).
#[derive(Debug, Clone, Copy)]
pub struct PoseReplacement<'a> {
    pub index: u32,
    pub block: &'a PoseBlock,
}

/// One layout-changing edit (the full-copy fallback arm for lagging
/// slots): removals and insertions shift the packed offsets (range
/// movement), and every count change moves the draw ranges, the
/// indirect block, and the half's logical length (resize).
#[derive(Debug, Clone, Copy)]
pub enum PopulationRangeEdit<'a> {
    /// Removes `count` elements starting at `start` from the kind.
    RemoveInstances {
        kind: ProxyKind,
        start: u32,
        count: u32,
    },
    /// Inserts the elements at `start` (the tail shifts right).
    InsertInstances {
        kind: ProxyKind,
        start: u32,
        elements: &'a [ProxyInstance],
    },
    /// Removes `count` pose blocks at `start` — every npc whose pose
    /// index lands at or after `start` is AFFECTED (its block moved)
    /// and must be re-declared in the same batch's replacements.
    RemovePoses { start: u32, count: u32 },
    /// Inserts pose blocks at `start` — the same affected-reference
    /// rule (indices at or after `start` shift up).
    InsertPoses { start: u32, blocks: &'a [PoseBlock] },
}

/// The bounded update API's input: sparse replacements per kind and
/// per half, plus the layout-changing range edits. The batch
/// validates WHOLE before anything mints (the CA-10 discipline — an
/// unsuccessful update establishes nothing), mints ONE content
/// revision, and records the dirty spans.
#[derive(Debug, Clone, Copy, Default)]
pub struct PopulationUpdate<'a> {
    pub npc: &'a [InstanceReplacement<'a>],
    pub vehicle: &'a [InstanceReplacement<'a>],
    pub rain: &'a [InstanceReplacement<'a>],
    pub poses: &'a [PoseReplacement<'a>],
    pub ranges: &'a [PopulationRangeEdit<'a>],
}

/// The update's work report (the operation-count surface the
/// witnesses and the census count — never a timing): what the
/// mutation validated, packed, and recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopulationWork {
    /// The revision this update minted (the CURRENT revision on a
    /// no-op update — nothing changed, nothing minted).
    pub revision: u64,
    /// The elements field-validated (replacements and inserts).
    pub validated_elements: usize,
    /// The CPU packed bytes regenerated (the spans' bytes, or the
    /// rebuilt half on a layout change).
    pub packed_bytes: usize,
    /// What lagging slots write for the instance half.
    pub instance_spans: SpanSet,
    /// What lagging slots write for the pose half.
    pub pose_spans: SpanSet,
}

impl PopulationWork {
    /// The no-op report (an empty update mints nothing).
    fn noop(revision: u64) -> Self {
        Self {
            revision,
            validated_elements: 0,
            packed_bytes: 0,
            instance_spans: SpanSet::empty(),
            pose_spans: SpanSet::empty(),
        }
    }
}

/// A generational handle to a retained snapshot: the store slot
/// index plus the slot's generation (bumped at every release), so a
/// recycled slot's stale handle refuses — identity across the
/// store's own address reuse. Not constructible outside the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PopulationHandle {
    slot: u32,
    generation: u64,
}

/// The renderer-owned immutable population (the snapshot): the
/// element lists, the pre-PACKED halves (built once at retain,
/// updated by spans at mutation), the current content revision, and
/// the bounded dirty-span log. There is NO content digest on this
/// path — the revision the store minted IS the identity (no borrowed
/// caller storage exists to re-prove).
#[derive(Debug, Clone, PartialEq)]
pub struct PopulationSnapshot {
    identity: u64,
    revision: u64,
    npc: Vec<ProxyInstance>,
    vehicle: Vec<ProxyInstance>,
    rain: Vec<ProxyInstance>,
    poses: Vec<PoseBlock>,
    materials: [u32; 3],
    instance_bytes: Vec<u8>,
    pose_bytes: Vec<u8>,
    log: RevisionLog,
    capacity: (usize, usize),
}

impl PopulationSnapshot {
    /// The store-minted identity (unique per retained snapshot,
    /// never reused — the slot records' lineage check).
    pub fn identity(&self) -> u64 {
        self.identity
    }

    /// The current content revision.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The packed instance half (npc ‖ vehicle ‖ rain — the borrowed
    /// path's exact emission).
    pub fn instance_bytes(&self) -> &[u8] {
        &self.instance_bytes
    }

    /// The packed pose half.
    pub fn pose_bytes(&self) -> &[u8] {
        &self.pose_bytes
    }

    /// The npc kind's count (the draw range).
    pub fn npc_count(&self) -> u32 {
        self.npc.len() as u32
    }

    /// The vehicle kind's count.
    pub fn vehicle_count(&self) -> u32 {
        self.vehicle.len() as u32
    }

    /// The rain kind's count.
    pub fn rain_count(&self) -> u32 {
        self.rain.len() as u32
    }

    /// The pose-block count (the pose half's logical length).
    pub fn pose_count(&self) -> usize {
        self.poses.len()
    }

    /// The per-kind material indices (validated against the
    /// attached scene's table at submission, exactly like the
    /// borrowed path — the attached table can change).
    pub fn materials(&self) -> [u32; 3] {
        self.materials
    }

    /// The bounded dirty-span log (the lagging slots' repair
    /// evidence).
    pub fn log(&self) -> &RevisionLog {
        &self.log
    }
}

/// One store slot: the live snapshot plus the generation that
/// discriminates recycled slots.
#[derive(Debug, Clone, PartialEq)]
struct StoreSlot {
    generation: u64,
    snapshot: Option<PopulationSnapshot>,
}

/// The renderer-owned population store: bounded live snapshots with
/// generational recycling, and the ONE monotone counter the
/// identities and content revisions mint from (globally unique
/// within the renderer — no two snapshots can present the same
/// revision). Device-free by construction (the census drives it
/// directly; the Renderer owns one and forwards).
#[derive(Debug, Clone, PartialEq)]
pub struct PopulationStore {
    slots: Vec<StoreSlot>,
    next_identity: u64,
    next_revision: u64,
}

/// RENDER-01 (nov29audit): THE POSE-INDEX ADMISSION PREDICATE —
/// the one shared implementation behind every site that admits npc
/// instances against pose blocks: the borrowed path's pre-admission
/// scan (`submission.rs`), [`PopulationStore::retain`], and
/// [`PopulationStore::update`]'s post-state re-run. Pure — one
/// pass, no allocation, no mutation. Returns the npc holding the
/// HIGHEST pose index as `(npc index, pose index)` when any pose
/// index falls outside the `blocks` supplied blocks (the borrowed
/// path's refusal reports that highest index); `None` when every
/// npc selects a supplied block (an empty population trivially
/// validates).
pub(crate) fn pose_index_beyond_blocks(
    npc: &[ProxyInstance],
    blocks: usize,
) -> Option<(usize, u32)> {
    let (index, highest) = npc
        .iter()
        .enumerate()
        .max_by_key(|&(_, instance)| instance.pose_index)
        .map(|(index, instance)| (index, instance.pose_index))?;
    (highest as usize >= blocks).then_some((index, highest))
}

impl PopulationStore {
    /// The empty store (the Renderer's construction-time state).
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            next_identity: 1,
            next_revision: 1,
        }
    }

    /// Retains a fully validated immutable copy of `population`:
    /// the counts reject against the capacities AHEAD of any packing
    /// (the typed refusals the borrowed path's preflights raise),
    /// every npc's pose index selects a supplied block (RENDER-01:
    /// the shared pose-index admission predicate — the borrowed
    /// path's own scan, one implementation), both halves pack once,
    /// and the first content revision mints. The material indices
    /// stay per-submit facts (validated against the attached scene's
    /// table at submission, like the borrowed path — the attached
    /// table can change).
    pub fn retain(
        &mut self,
        population: &ProxyPopulation<'_>,
        instance_capacity: usize,
        pose_capacity: usize,
    ) -> Result<PopulationHandle, RendererError> {
        let total = population.npc.len() + population.vehicle.len() + population.rain.len();
        ensure_instance_capacity(instance_capacity, total).map_err(RendererError::ProxyPack)?;
        ensure_pose_capacity(pose_capacity, population.npc_poses.len())
            .map_err(RendererError::PosePack)?;
        // RENDER-01: the pose-index admission predicate — the SAME
        // shared scan the borrowed path's pre-admission and
        // update's post-state re-run carry (one implementation). An
        // out-of-range pose index refuses HERE, before anything
        // mints: the snapshot frame itself validates nothing per
        // frame (R7's design), so a retained violation would submit
        // every frame and the skinned shader would read past the
        // slot's pose region (`poses[base + joint]`,
        // `base = pose_index · HUMANOID_JOINTS`).
        if let Some((_, highest)) =
            pose_index_beyond_blocks(population.npc, population.npc_poses.len())
        {
            return Err(RendererError::Vulkan(format!(
                "a npc pose index falls outside the supplied pose blocks \
                 ({} blocks, highest index {})",
                population.npc_poses.len(),
                highest
            )));
        }
        let slot = self.vacant_slot()?;
        let mut instance_bytes = Vec::new();
        repack_populations_bounded(
            &mut instance_bytes,
            population.npc,
            population.vehicle,
            population.rain,
            instance_capacity,
        )
        .map_err(RendererError::ProxyPack)?;
        let mut pose_bytes = Vec::new();
        crate::animation::repack_poses_bounded(
            &mut pose_bytes,
            population.npc_poses,
            pose_capacity,
        )
        .map_err(RendererError::PosePack)?;
        let identity = self.next_identity;
        self.next_identity += 1;
        let revision = self.next_revision;
        self.next_revision += 1;
        let generation = self.slots[slot].generation;
        self.slots[slot] = StoreSlot {
            generation,
            snapshot: Some(PopulationSnapshot {
                identity,
                revision,
                npc: population.npc.to_vec(),
                vehicle: population.vehicle.to_vec(),
                rain: population.rain.to_vec(),
                poses: population.npc_poses.to_vec(),
                materials: [
                    population.npc_material,
                    population.vehicle_material,
                    population.rain_material,
                ],
                instance_bytes,
                pose_bytes,
                log: RevisionLog::at_retain(revision),
                capacity: (instance_capacity, pose_capacity),
            }),
        };
        Ok(PopulationHandle {
            slot: slot as u32,
            generation,
        })
    }

    /// The bounded update API: validates the changed elements and
    /// the affected pose references IMMEDIATELY (the whole batch
    /// before anything mints — an unsuccessful update establishes
    /// nothing), then applies, mints ONE content revision, and
    /// records the dirty spans (the full-copy DENSE marker for
    /// layout changes and dense edits).
    pub fn update(
        &mut self,
        handle: PopulationHandle,
        update: PopulationUpdate<'_>,
    ) -> Result<PopulationWork, RendererError> {
        // The revision this update will mint (read ahead of the
        // mutable slot borrow; the counter advances at the tail).
        let minted = self.next_revision;
        let snapshot = self.resolve_slot_mut(handle)?;
        if update.npc.is_empty()
            && update.vehicle.is_empty()
            && update.rain.is_empty()
            && update.poses.is_empty()
            && update.ranges.is_empty()
        {
            return Ok(PopulationWork::noop(snapshot.revision));
        }
        // ---- VALIDATE THE WHOLE BATCH, APPLYING TO THE SCRATCH ----
        // (the scratch lists are local: nothing commits — no
        // element, no packed byte, no revision — until the tail; the
        // rare mutation path's O(n) copy is the price of the
        // whole-batch admission the per-frame path never pays).
        let mut npc = snapshot.npc.clone();
        let mut vehicle = snapshot.vehicle.clone();
        let mut rain = snapshot.rain.clone();
        let mut poses = snapshot.poses.clone();
        let mut validated = 0_usize;
        let mut instance_layout = false;
        let mut pose_layout = false;
        // The re-declared npc indices (the affected-reference rule's
        // exemptions — a re-declared npc owns its new index).
        let edited: Vec<u32> = update.npc.iter().map(|edit| edit.index).collect();
        // The per-kind replacement sites (the spans build at commit,
        // against the final lists' offsets).
        let mut instance_edits: Vec<(ProxyKind, u32)> = Vec::new();
        let mut pose_edits: Vec<u32> = Vec::new();
        for (kind, replacements) in [
            (ProxyKind::Npc, update.npc),
            (ProxyKind::Vehicle, update.vehicle),
            (ProxyKind::Rain, update.rain),
        ] {
            for replacement in replacements {
                let index = replacement.index as usize;
                let list = kind.list_mut(&mut npc, &mut vehicle, &mut rain);
                if index >= list.len() {
                    return Err(RendererError::Vulkan(format!(
                        "the {kind:?} replacement at index {index} falls outside \
                         the kind's {}-element list",
                        list.len()
                    )));
                }
                if let Some(field) = replacement.instance.validate() {
                    return Err(RendererError::ProxyPack(InstancePackError::Invalid {
                        index,
                        field,
                    }));
                }
                list[index] = *replacement.instance;
                validated += 1;
                instance_edits.push((kind, replacement.index));
            }
        }
        for replacement in update.poses {
            let index = replacement.index as usize;
            if index >= poses.len() {
                return Err(RendererError::Vulkan(format!(
                    "the pose replacement at index {index} falls outside the \
                     {}-block list",
                    poses.len()
                )));
            }
            poses[index] = *replacement.block;
            validated += 1;
            pose_edits.push(replacement.index);
        }
        for edit in update.ranges {
            match *edit {
                PopulationRangeEdit::RemoveInstances { kind, start, count } => {
                    let (start, count) = (start as usize, count as usize);
                    let list = kind.list_mut(&mut npc, &mut vehicle, &mut rain);
                    if start + count > list.len() {
                        return Err(RendererError::Vulkan(format!(
                            "the {kind:?} removal at {start}+{count} falls outside \
                             the {}-element list",
                            list.len()
                        )));
                    }
                    list.drain(start..start + count);
                    instance_layout = true;
                }
                PopulationRangeEdit::InsertInstances {
                    kind,
                    start,
                    elements,
                } => {
                    for element in elements {
                        if let Some(field) = element.validate() {
                            return Err(RendererError::ProxyPack(InstancePackError::Invalid {
                                index: start as usize,
                                field,
                            }));
                        }
                        validated += 1;
                    }
                    let start = start as usize;
                    let list = kind.list_mut(&mut npc, &mut vehicle, &mut rain);
                    if start > list.len() {
                        return Err(RendererError::Vulkan(format!(
                            "the {kind:?} insertion at {start} falls outside the \
                             {}-element list",
                            list.len()
                        )));
                    }
                    list.splice(start..start, elements.iter().cloned());
                    instance_layout = true;
                }
                PopulationRangeEdit::RemovePoses { start, count } => {
                    let (start, count) = (start as usize, count as usize);
                    if start + count > poses.len() {
                        return Err(RendererError::Vulkan(format!(
                            "the pose removal at {start}+{count} falls outside the \
                             {}-block list",
                            poses.len()
                        )));
                    }
                    // THE AFFECTED-REFERENCE RULE: every npc whose
                    // current index lands at or after the removal
                    // start has its block MOVED — an npc not
                    // re-declared in this batch must be fixed first.
                    for (index, instance) in npc.iter().enumerate() {
                        if instance.pose_index as usize >= start
                            && !edited.contains(&(index as u32))
                        {
                            return Err(RendererError::Vulkan(format!(
                                "the pose removal at {start} moves the blocks the \
                                 npc at index {index} (pose index {}) still \
                                 references — re-declare the affected npc's pose \
                                 index in the same batch",
                                instance.pose_index
                            )));
                        }
                    }
                    poses.drain(start..start + count);
                    pose_layout = true;
                }
                PopulationRangeEdit::InsertPoses { start, blocks } => {
                    let start = start as usize;
                    if start > poses.len() {
                        return Err(RendererError::Vulkan(format!(
                            "the pose insertion at {start} falls outside the \
                             {}-block list",
                            poses.len()
                        )));
                    }
                    for (index, instance) in npc.iter().enumerate() {
                        if instance.pose_index as usize >= start
                            && !edited.contains(&(index as u32))
                        {
                            return Err(RendererError::Vulkan(format!(
                                "the pose insertion at {start} moves the blocks the \
                                 npc at index {index} (pose index {}) still \
                                 references — re-declare the affected npc's pose \
                                 index in the same batch",
                                instance.pose_index
                            )));
                        }
                    }
                    poses.splice(start..start, blocks.iter().copied());
                    pose_layout = true;
                }
            }
        }
        // The post-state admission predicate: every npc's pose index
        // selects a supplied block (the re-declared and the
        // untouched alike) — the SAME shared scan the borrowed
        // path's pre-admission and retain carry (RENDER-01: one
        // implementation).
        if let Some((index, pose_index)) = pose_index_beyond_blocks(&npc, poses.len()) {
            return Err(RendererError::Vulkan(format!(
                "the npc at index {index} references pose block {pose_index} but the \
                 updated population supplies {} blocks",
                poses.len()
            )));
        }
        // The post-state capacity bounds, ahead of any packing.
        let total = npc.len() + vehicle.len() + rain.len();
        ensure_instance_capacity(snapshot.capacity.0, total).map_err(RendererError::ProxyPack)?;
        ensure_pose_capacity(snapshot.capacity.1, poses.len()).map_err(RendererError::PosePack)?;
        // ---- COMMIT: apply, pack, mint, record ----
        snapshot.npc = npc;
        snapshot.vehicle = vehicle;
        snapshot.rain = rain;
        snapshot.poses = poses;
        let mut packed_bytes = 0_usize;
        let instance_set = if instance_layout {
            // The layout changed: rebuild the half whole (the
            // borrowed path's own repack — one implementation), and
            // the dense marker for lagging slots.
            repack_populations_bounded(
                &mut snapshot.instance_bytes,
                &snapshot.npc,
                &snapshot.vehicle,
                &snapshot.rain,
                snapshot.capacity.0,
            )
            .map_err(RendererError::ProxyPack)?;
            packed_bytes += snapshot.instance_bytes.len();
            SpanSet::dense()
        } else {
            // The sparse path: write each replaced element's stride
            // at its concatenated offset (npc ‖ vehicle ‖ rain).
            let mut spans = Vec::with_capacity(instance_edits.len());
            for (kind, index) in instance_edits {
                let element_offset = match kind {
                    ProxyKind::Npc => index as usize,
                    ProxyKind::Vehicle => snapshot.npc.len() + index as usize,
                    ProxyKind::Rain => snapshot.npc.len() + snapshot.vehicle.len() + index as usize,
                };
                let offset = element_offset * INSTANCE_STRIDE;
                let element =
                    &kind.list(&snapshot.npc, &snapshot.vehicle, &snapshot.rain)[index as usize];
                write_instance_bytes_at(&mut snapshot.instance_bytes, offset, element);
                spans.push(ByteSpan {
                    offset: offset as u32,
                    len: INSTANCE_STRIDE as u32,
                });
            }
            // The work report counts the RAW written bytes (the
            // strides this update emitted), never the dense-collapsed
            // set — a dense marker describes what lagging slots
            // write, not what the CPU regenerated.
            packed_bytes += spans.iter().map(|span| span.len as usize).sum::<usize>();
            SpanSet::from_spans(&spans).enforce_density(snapshot.instance_bytes.len())
        };
        let pose_set = if pose_layout {
            crate::animation::repack_poses_bounded(
                &mut snapshot.pose_bytes,
                &snapshot.poses,
                snapshot.capacity.1,
            )
            .map_err(RendererError::PosePack)?;
            packed_bytes += snapshot.pose_bytes.len();
            SpanSet::dense()
        } else {
            let mut spans = Vec::with_capacity(pose_edits.len());
            for index in pose_edits {
                let offset = index as usize * POSE_STRIDE;
                let bytes = pack_pose_bytes(&snapshot.poses[index as usize]);
                snapshot.pose_bytes[offset..offset + POSE_STRIDE]
                    .copy_from_slice(&bytes[..POSE_STRIDE]);
                spans.push(ByteSpan {
                    offset: offset as u32,
                    len: POSE_STRIDE as u32,
                });
            }
            // The raw written bytes (see the instance half's note —
            // the dense marker describes the slot write, not the CPU
            // regeneration).
            packed_bytes += spans.iter().map(|span| span.len as usize).sum::<usize>();
            SpanSet::from_spans(&spans).enforce_density(snapshot.pose_bytes.len())
        };
        let revision = minted;
        snapshot.revision = revision;
        snapshot.log.push(RevisionEntry {
            revision,
            instance: instance_set,
            pose: pose_set,
        });
        let work = PopulationWork {
            revision,
            validated_elements: validated,
            packed_bytes,
            instance_spans: instance_set,
            pose_spans: pose_set,
        };
        self.next_revision = minted + 1;
        Ok(work)
    }

    /// Drops a retained snapshot (the store slot recycles at a NEW
    /// generation — the stale handle refuses on every later use).
    /// In-flight slots holding this snapshot's bytes are repaired by
    /// the next source's full copy (its revisions are fresh numbers
    /// the records cannot match).
    pub fn release(&mut self, handle: PopulationHandle) -> Result<(), RendererError> {
        let Some(slot) = self.slots.get_mut(handle.slot as usize) else {
            return Err(stale_handle(handle));
        };
        if slot.generation != handle.generation || slot.snapshot.is_none() {
            return Err(stale_handle(handle));
        }
        slot.snapshot = None;
        slot.generation += 1;
        Ok(())
    }

    /// Resolves a handle to its live snapshot (the submission path's
    /// read — the packed halves, counts, materials, revision, and
    /// log the upload borrows).
    pub fn resolve(&self, handle: PopulationHandle) -> Result<&PopulationSnapshot, RendererError> {
        let Some(slot) = self.slots.get(handle.slot as usize) else {
            return Err(stale_handle(handle));
        };
        if slot.generation != handle.generation {
            return Err(stale_handle(handle));
        }
        slot.snapshot.as_ref().ok_or_else(|| stale_handle(handle))
    }

    /// The live-snapshot count (the store's bounded occupancy).
    pub fn live_snapshots(&self) -> usize {
        self.slots
            .iter()
            .filter(|slot| slot.snapshot.is_some())
            .count()
    }

    fn resolve_slot_mut(
        &mut self,
        handle: PopulationHandle,
    ) -> Result<&mut PopulationSnapshot, RendererError> {
        let Some(slot) = self.slots.get_mut(handle.slot as usize) else {
            return Err(stale_handle(handle));
        };
        if slot.generation != handle.generation {
            return Err(stale_handle(handle));
        }
        slot.snapshot.as_mut().ok_or_else(|| stale_handle(handle))
    }

    fn vacant_slot(&mut self) -> Result<usize, RendererError> {
        if let Some(index) = self.slots.iter().position(|slot| slot.snapshot.is_none()) {
            return Ok(index);
        }
        if self.slots.len() < MAX_LIVE_SNAPSHOTS {
            self.slots.push(StoreSlot {
                generation: 1,
                snapshot: None,
            });
            return Ok(self.slots.len() - 1);
        }
        Err(RendererError::Vulkan(format!(
            "the population store is full ({MAX_LIVE_SNAPSHOTS} live snapshots) — \
             release one before retaining another"
        )))
    }
}

impl Default for PopulationStore {
    fn default() -> Self {
        Self::new()
    }
}

/// The stale-handle refusal (the recycled-slot contract's message).
fn stale_handle(handle: PopulationHandle) -> RendererError {
    RendererError::Vulkan(format!(
        "the stale population handle (slot {}, generation {}) no longer \
         resolves — the snapshot was released and the store slot recycled",
        handle.slot, handle.generation
    ))
}
