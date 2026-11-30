//! R7 — the immutable-population / sparse-update submission path's
//! witness battery (the source-derived form): every test asserts a
//! DESIRED contract of the finding
//! (docs/engineering-excellence/audits/project-review-rendering.md
//! R7), red at the base e878bf6 exactly because the surfaces do not
//! exist yet (the campaign discipline — the SIM-04 form):
//!
//! - the COMPATIBILITY path's cheapened admission (the borrowed-input
//!   API keeps its semantics; the unused work leaves): excess counts
//!   refuse BEFORE any digest byte is hashed, generation-zero
//!   admissions omit the digest work entirely (the record such a
//!   frame would write is dead — it can never be consulted before
//!   the next repack overwrites it), and the repack fallback folds
//!   the content digest into the SAME emit pass (byte- and
//!   digest-identical to the separate forms).
//! - the SNAPSHOT path's contracts: renderer-owned immutable
//!   populations submit with ZERO per-frame population work (no
//!   validation, no digest, no repack — the work counters prove the
//!   operation-count bound); retention itself runs the borrowed
//!   path's own pose-index admission predicate before anything
//!   mints (nov29audit RENDER-01 — a population whose npc pose
//!   index falls outside the supplied pose blocks refuses at
//!   retain, with the borrowed path's typed refusal text); mutations through the bounded update
//!   API validate the changed elements and the affected pose
//!   references IMMEDIATELY (a pose removal refuses until every
//!   moved reference is re-declared in the same batch), mint a
//!   content revision, and record dirty spans; each in-flight slot
//!   tracks revisions independently with a bounded log and the
//!   full-copy fallback for old slots, layout/count changes, and
//!   dense edits; generational handles preserve identity across
//!   store-slot recycling (a dropped snapshot's handle refuses).
//! - the ORACLE battery (the acceptance's bar): through a long mixed
//!   sequence — static stretches, 1%-style sparse edits, a dense
//!   edit, pose advances, a pose removal with its reference fixes,
//!   range movement, resize, a carve replacement, a foreign
//!   (compatibility-path) region write, and a recycled store slot —
//!   EVERY slot's packed instance bytes, pose bytes, indirect
//!   command block, and draw ranges equal the ALWAYS-UPLOAD
//!   oracle's (a fresh full repack + full region copy every frame),
//!   and the protocol demonstrably skips (stable frames) AND writes
//!   (mutations) — the identity bar the merge gates hold the
//!   digest/capture pins to, extended to the sparse path.
//!
//! The rig below mirrors the production upload site's sparse branch
//! (`vulkan/frame.rs`'s `upload_frame_data`) through the SAME public
//! decision functions and record types the site consumes — only the
//! mapped regions are modeled (Vec sinks, the census's standing
//! convention; a Vulkan carve needs a device). The compatibility
//! half's cross-invalidation (a compat region write zeroes the
//! sparse records for that slot; a sparse write zeroes the compat
//! stamps for that slot) is asserted through the same
//! `SparseSlotRecords` methods the site calls.

use engine_renderer::ProxyPopulation;
use engine_renderer::animation::{MAX_POSE_BLOCKS, repack_poses, repack_poses_generation_combined};
use engine_renderer::population_snapshot::{
    ByteSpan, InstanceReplacement, MAX_DIRTY_SPANS, PopulationHandle, PopulationRangeEdit,
    PopulationStore, PopulationUpdate, PopulationWork, PoseReplacement, ProxyKind,
    REVISION_LOG_ENTRIES, SpanSet, SparseSlotRecords, SparseWritePlan, apply_spans,
    sparse_pose_write_plan, sparse_write_plan, write_instance_region_sparse,
    write_pose_region_sparse,
};
use engine_renderer::proxy_indirect::{INDIRECT_SLOT_BYTES, pack_indirect_block};
use engine_renderer::proxy_instances::{
    GenerationDecision, INSTANCE_STRIDE, InstanceTransform, MAX_INSTANCES, ProxyInstance,
    repack_populations, repack_populations_generation, repack_populations_generation_combined,
};
use engine_renderer::{
    PopulationAdmission, PopulationGenerations, PoseBlock, compose_joint_matrices,
    humanoid_skeleton, population_admission, rest_pose_block, sample_pose, skin_matrices,
    walk_clip,
};

/// One valid instance fixture (the population_identity fixtures'
/// shape): finite, unit scale, in-range tint/alpha.
fn instance(x: f32, turn: u16, pose_index: u32) -> ProxyInstance {
    ProxyInstance {
        transform: InstanceTransform {
            pos: [x, 0.02, -2.0],
            turn,
            scale: 1.0,
        },
        tint: [0.8, 0.7, 0.6],
        alpha: 1.0,
        pose_index,
    }
}

/// One walking pose block at clip time `t` (the engine-animation
/// public surface — the same composition the census drives).
fn walker_block(t: f32) -> PoseBlock {
    let skeleton = humanoid_skeleton();
    let pose = sample_pose(&walk_clip(), t);
    let joint_worlds = compose_joint_matrices(&skeleton, &pose);
    skin_matrices(&joint_worlds, &skeleton)
}

/// The borrowed population over fixture slices (the compatibility
/// path's input shape).
fn proxy_population<'a>(
    npc: &'a [ProxyInstance],
    vehicle: &'a [ProxyInstance],
    rain: &'a [ProxyInstance],
    poses: &'a [PoseBlock],
    instance_generation: u64,
    pose_generation: u64,
) -> ProxyPopulation<'a> {
    ProxyPopulation {
        npc,
        npc_poses: poses,
        npc_material: 0,
        vehicle,
        vehicle_material: 0,
        rain,
        rain_material: 0,
        instance_generation,
        pose_generation,
    }
}

// ---------------------------------------------------------------------------
// The COMPATIBILITY path's cheapened admission (R7's first three
// asks, through the public census-seam probe `population_admission`
// — the adapter's populated half, extracted as ONE construction).
// ---------------------------------------------------------------------------

/// R7 — the count rejection stays AHEAD of the digest work: an
/// over-capacity population refuses with the typed capacity error
/// while NOTHING was hashed (the admission's hashed-byte counters
/// are zero) and no buffer byte exists (the D2 atomic discipline,
/// now observable at the admission seam).
#[test]
fn excess_counts_refuse_before_any_digest_work() {
    let npc: Vec<_> = (0..MAX_INSTANCES + 1)
        .map(|i| instance(i as f32, 1000, 0))
        .collect();
    let poses = [rest_pose_block()];
    let mut instance_bytes = Vec::new();
    let mut pose_bytes = Vec::new();
    let mut generations = PopulationGenerations::default();
    let admission = population_admission(
        MAX_INSTANCES,
        MAX_POSE_BLOCKS,
        3,
        &proxy_population(&npc, &[], &[], &poses, 5, 5),
        &mut instance_bytes,
        &mut pose_bytes,
        &mut generations,
    )
    .expect_err("over-capacity counts refuse ahead of the digests");
    assert!(
        matches!(admission, engine_renderer::RendererError::ProxyPack(_)),
        "the instance count over the cap is the typed capacity refusal"
    );
    // The pose half's bound refuses ahead of its digest too.
    let npc: Vec<_> = (0..4).map(|i| instance(i as f32, 1000, 0)).collect();
    let poses: Vec<_> = (0..MAX_POSE_BLOCKS + 1)
        .map(|i| walker_block(i as f32 * 0.01))
        .collect();
    let mut instance_bytes = Vec::new();
    let mut pose_bytes = Vec::new();
    let mut generations = PopulationGenerations::default();
    let admission = population_admission(
        MAX_INSTANCES,
        MAX_POSE_BLOCKS,
        3,
        &proxy_population(&npc, &[], &[], &poses, 5, 5),
        &mut instance_bytes,
        &mut pose_bytes,
        &mut generations,
    )
    .expect_err("an over-capacity pose list refuses ahead of the digests");
    assert!(
        matches!(admission, engine_renderer::RendererError::PosePack(_)),
        "the pose count over the cap is the typed capacity refusal"
    );
}

/// R7 — the generation-zero digest omission: a generation-zero
/// admission (the always-dirty shape) computes NO content digest
/// (both hashed-byte counters and returned digests are zero/unknown
/// — the record such a frame would write is dead: the would-reuse
/// comparison requires `generations.instance == declared != 0`, but
/// a generation-zero repack leaves the record at 0), while a
/// nonzero-generation admission computes and records the true
/// digest, and the following stable frame reuses against it. The
/// compatibility path's SEMANTICS are unchanged — only the unused
/// work leaves.
#[test]
fn generation_zero_admission_omits_the_dead_digest_work() {
    let npc: Vec<_> = (0..6)
        .map(|i| instance(i as f32, 1000 + i as u16 * 7, (i as u32 / 3) % 2))
        .collect();
    let poses = [walker_block(0.0), walker_block(0.5)];
    let mut instance_bytes = Vec::new();
    let mut pose_bytes = Vec::new();
    let mut generations = PopulationGenerations::default();
    // Generation zero: repacked, and NO digest work performed.
    let admission = population_admission(
        MAX_INSTANCES,
        MAX_POSE_BLOCKS,
        3,
        &proxy_population(&npc, &[], &[], &poses, 0, 0),
        &mut instance_bytes,
        &mut pose_bytes,
        &mut generations,
    )
    .expect("the generation-zero admission validates");
    let PopulationAdmission {
        instance_decision,
        pose_decision,
        instance_digest,
        pose_digest,
        hashed_instance_bytes,
        hashed_pose_bytes,
        ..
    } = admission;
    assert_eq!(instance_decision, GenerationDecision::Repacked);
    assert_eq!(pose_decision, GenerationDecision::Repacked);
    assert_eq!(
        instance_digest, 0,
        "generation zero omits the instance digest"
    );
    assert_eq!(pose_digest, 0, "generation zero omits the pose digest");
    assert_eq!(hashed_instance_bytes, 0);
    assert_eq!(hashed_pose_bytes, 0);
    let packed = instance_bytes.clone();
    assert_eq!(packed.len(), 6 * INSTANCE_STRIDE);
    // The same population at generation 3: the digest IS needed (the
    // record the reuse gate will compare against) — computed, and
    // byte-identical to the separate `population_digest`.
    let admission = population_admission(
        MAX_INSTANCES,
        MAX_POSE_BLOCKS,
        3,
        &proxy_population(&npc, &[], &[], &poses, 3, 3),
        &mut instance_bytes,
        &mut pose_bytes,
        &mut generations,
    )
    .expect("the generation-3 admission validates");
    assert_eq!(admission.instance_decision, GenerationDecision::Repacked);
    assert_eq!(admission.hashed_instance_bytes, 6 * INSTANCE_STRIDE as u64);
    assert_eq!(admission.hashed_pose_bytes, 2 * 704_u64);
    assert_eq!(
        admission.instance_digest,
        engine_renderer::proxy_instances::population_digest(&npc, &[], &[]),
        "the recorded digest is the population's content digest"
    );
    assert_ne!(admission.instance_digest, 0);
    // The stable between-tick frame: full reuse, and the digest work
    // the comparison needs still happens (the correctness bearer —
    // R7 removes only the UNUSED work).
    let admission = population_admission(
        MAX_INSTANCES,
        MAX_POSE_BLOCKS,
        3,
        &proxy_population(&npc, &[], &[], &poses, 3, 3),
        &mut instance_bytes,
        &mut pose_bytes,
        &mut generations,
    )
    .expect("the stable resubmission validates");
    assert_eq!(admission.instance_decision, GenerationDecision::Reused);
    assert_eq!(admission.pose_decision, GenerationDecision::Reused);
    assert_eq!(admission.hashed_instance_bytes, 6 * INSTANCE_STRIDE as u64);
    assert_eq!(instance_bytes, packed, "the reuse regenerated nothing");
}

/// R7 — the combined fallback: the repack that folds the content
/// digest into the SAME emit pass produces byte-identical buffers
/// and the identical digest value (the FNV of the packed bytes —
/// the population_identity drift pin's bar), the plain
/// generation-gated form stays byte- and cost-identical when no
/// digest sink is supplied, and a supplied known digest passes
/// through. Both halves (instance and pose).
#[test]
fn combined_repack_is_byte_and_digest_identical() {
    let npc: Vec<_> = (0..5)
        .map(|i| instance(i as f32 * -1.5, 2000 + i * 13, i as u32))
        .collect();
    let vehicle = [instance(9.0, 400, 0)];
    let poses = [walker_block(0.1), rest_pose_block()];
    // The instance half: folded digest == population_digest == the
    // hand-FNV of the packed bytes; bytes == the plain repack's.
    let mut folded_buffer = Vec::new();
    let mut folded_generation = 0_u64;
    let mut folded_digest = 0_u64;
    let decision = repack_populations_generation_combined(
        &mut folded_buffer,
        &npc,
        &vehicle,
        &[],
        MAX_INSTANCES,
        7,
        &mut folded_generation,
        Some(&mut folded_digest),
    )
    .expect("the combined repack validates");
    assert_eq!(decision, GenerationDecision::Repacked);
    let mut plain_buffer = Vec::new();
    let mut plain_generation = 0_u64;
    repack_populations_generation(
        &mut plain_buffer,
        &npc,
        &vehicle,
        &[],
        MAX_INSTANCES,
        7,
        &mut plain_generation,
    )
    .unwrap();
    assert_eq!(folded_buffer, plain_buffer, "byte-identical packing");
    let digest = engine_renderer::proxy_instances::population_digest(&npc, &vehicle, &[]);
    assert_eq!(
        folded_digest, digest,
        "the folded digest is the content digest"
    );
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in &plain_buffer {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    assert_eq!(
        folded_digest, hash,
        "the digest equals the FNV of the packed bytes"
    );
    // A supplied known digest passes through untouched (the
    // comparison arm already computed it this frame).
    let mut known_buffer = Vec::new();
    let mut known_generation = 0_u64;
    let mut known_digest = digest;
    repack_populations_generation_combined(
        &mut known_buffer,
        &npc,
        &vehicle,
        &[],
        MAX_INSTANCES,
        8,
        &mut known_generation,
        Some(&mut known_digest),
    )
    .unwrap();
    assert_eq!(known_digest, digest);
    assert_eq!(known_buffer, plain_buffer);
    // No digest sink: the plain form's exact behavior (no folding —
    // the census's packing leg stays the packing alone).
    let mut bare_buffer = Vec::new();
    let mut bare_generation = 0_u64;
    repack_populations_generation_combined(
        &mut bare_buffer,
        &npc,
        &vehicle,
        &[],
        MAX_INSTANCES,
        9,
        &mut bare_generation,
        None,
    )
    .unwrap();
    assert_eq!(bare_buffer, plain_buffer);
    // The pose half's mirror: folded pose digest == the packed pose
    // bytes' FNV; reuse leaves the buffer untouched.
    let mut pose_buffer = Vec::new();
    let mut pose_generation = 0_u64;
    let mut pose_digest = 0_u64;
    let decision = repack_poses_generation_combined(
        &mut pose_buffer,
        &poses,
        MAX_POSE_BLOCKS,
        4,
        &mut pose_generation,
        Some(&mut pose_digest),
    )
    .expect("the combined pose repack validates");
    assert_eq!(decision, GenerationDecision::Repacked);
    let mut pose_reference = Vec::new();
    repack_poses(&mut pose_reference, &poses).unwrap();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in &pose_reference {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    assert_eq!(
        pose_digest, hash,
        "the folded pose digest is the packed bytes' FNV"
    );
    let decision = repack_poses_generation_combined(
        &mut pose_buffer,
        &poses,
        MAX_POSE_BLOCKS,
        4,
        &mut pose_generation,
        Some(&mut pose_digest),
    )
    .unwrap();
    assert_eq!(decision, GenerationDecision::Reused);
    assert_eq!(pose_buffer, pose_reference, "the reuse regenerated nothing");
}

// ---------------------------------------------------------------------------
// The SNAPSHOT path (R7's renderer-owned immutable populations and
// sparse updates), through the device-free rig below.
// ---------------------------------------------------------------------------

/// One modeled frame slot's regions (the census's sink convention:
/// the byte counts the mapped regions receive; the tails beyond the
/// logical length stay stale-unread exactly like a real carve).
struct SlotRegions {
    instance: Vec<u8>,
    pose: Vec<u8>,
    indirect: [u8; INDIRECT_SLOT_BYTES],
}

/// The sparse-path rig: a PopulationStore (the production type the
/// Renderer owns), the per-slot SparseSlotRecords (the production
/// record type the frame state carries), modeled carve epochs, the
/// modeled compatibility stamps (for the cross-invalidation
/// contracts), and the INDEPENDENT mirror population the
/// always-upload oracle repacks from every frame.
struct Rig {
    store: PopulationStore,
    records: SparseSlotRecords,
    regions: [SlotRegions; 2],
    instance_carve_epoch: u64,
    pose_carve_epoch: u64,
    /// the modeled compatibility-path stamps (population_stamps'
    /// per-slot generations — zeroed by sparse writes, set by
    /// foreign writes; the site's exact cross-invalidation).
    compat_instance_stamps: [u64; 2],
    compat_pose_stamps: [u64; 2],
    /// the independent mirror (the oracle's source of truth).
    npc: Vec<ProxyInstance>,
    vehicle: Vec<ProxyInstance>,
    rain: Vec<ProxyInstance>,
    poses: Vec<PoseBlock>,
    /// whether each slot has EVER been submitted (an unsubmitted
    /// slot's region is UNREAD — the fence-before-write discipline:
    /// the draw reads only slots the frame flow wrote; the oracle
    /// compares exactly those).
    submitted: [bool; 2],
    /// THE ALWAYS-UPLOAD ORACLE's per-slot regions: at every submit
    /// the oracle side fully repacks the mirror and fully copies
    /// into THIS slot's shadow (the frame.rs oracle's own shape — a
    /// lagging slot is compared against the bytes IT would hold had
    /// every submission been a full write, i.e. as of ITS last
    /// submit).
    oracle_instance: [Vec<u8>; 2],
    oracle_pose: [Vec<u8>; 2],
    oracle_indirect: [[u8; INDIRECT_SLOT_BYTES]; 2],
    instance_skips: usize,
    pose_skips: usize,
    instance_writes: usize,
    pose_writes: usize,
}

/// The mesh vertex counts the indirect block packs (arbitrary but
/// fixed — the block's equality is the contract, not the values).
const NPC_VERTICES: u32 = 396;
const VEHICLE_VERTICES: u32 = 552;
const RAIN_VERTICES: u32 = 6;

impl Rig {
    /// One rig at the given capacities, with regions sized to the
    /// carve (the mapped regions' full width, garbage-filled so a
    /// missing span write fails the oracle compare).
    fn new(instance_capacity: usize, pose_capacity: usize) -> Self {
        Self {
            store: PopulationStore::new(),
            records: SparseSlotRecords::new(),
            regions: [
                SlotRegions {
                    instance: vec![0xA5; instance_capacity * INSTANCE_STRIDE],
                    pose: vec![0xA5; pose_capacity * 704],
                    indirect: [0; INDIRECT_SLOT_BYTES],
                },
                SlotRegions {
                    instance: vec![0xA5; instance_capacity * INSTANCE_STRIDE],
                    pose: vec![0xA5; pose_capacity * 704],
                    indirect: [0; INDIRECT_SLOT_BYTES],
                },
            ],
            instance_carve_epoch: 1,
            pose_carve_epoch: 1,
            compat_instance_stamps: [0; 2],
            compat_pose_stamps: [0; 2],
            npc: Vec::new(),
            vehicle: Vec::new(),
            rain: Vec::new(),
            poses: Vec::new(),
            submitted: [false; 2],
            oracle_instance: [Vec::new(), Vec::new()],
            oracle_pose: [Vec::new(), Vec::new()],
            oracle_indirect: [[0; INDIRECT_SLOT_BYTES]; 2],
            instance_skips: 0,
            pose_skips: 0,
            instance_writes: 0,
            pose_writes: 0,
        }
    }

    /// Retains the mirror population (the same inputs the store
    /// validates and packs — the oracle side keeps its own copies).
    fn retain(
        &mut self,
        population: &ProxyPopulation<'_>,
        capacities: (usize, usize),
    ) -> PopulationHandle {
        self.npc = population.npc.to_vec();
        self.vehicle = population.vehicle.to_vec();
        self.rain = population.rain.to_vec();
        self.poses = population.npc_poses.to_vec();
        self.store
            .retain(population, capacities.0, capacities.1)
            .expect("the fixture population retains")
    }

    /// Applies an update through BOTH the store and the mirror (the
    /// harness's own bookkeeping — the oracle must re-pack from
    /// independently maintained data, never the store's bytes).
    fn apply(&mut self, handle: PopulationHandle, update: PopulationUpdate<'_>) -> PopulationWork {
        for replacement in update.npc {
            self.npc[replacement.index as usize] = *replacement.instance;
        }
        for replacement in update.vehicle {
            self.vehicle[replacement.index as usize] = *replacement.instance;
        }
        for replacement in update.rain {
            self.rain[replacement.index as usize] = *replacement.instance;
        }
        for replacement in update.poses {
            self.poses[replacement.index as usize] = *replacement.block;
        }
        for edit in update.ranges {
            match *edit {
                PopulationRangeEdit::RemoveInstances { kind, start, count } => {
                    let list = match kind {
                        ProxyKind::Npc => &mut self.npc,
                        ProxyKind::Vehicle => &mut self.vehicle,
                        ProxyKind::Rain => &mut self.rain,
                    };
                    let start = start as usize;
                    let count = count as usize;
                    list.drain(start..start + count);
                }
                PopulationRangeEdit::InsertInstances {
                    kind,
                    start,
                    elements,
                } => {
                    let list = match kind {
                        ProxyKind::Npc => &mut self.npc,
                        ProxyKind::Vehicle => &mut self.vehicle,
                        ProxyKind::Rain => &mut self.rain,
                    };
                    let start = start as usize;
                    list.splice(start..start, elements.iter().cloned());
                }
                PopulationRangeEdit::RemovePoses { start, count } => {
                    let start = start as usize;
                    let count = count as usize;
                    self.poses.drain(start..start + count);
                }
                PopulationRangeEdit::InsertPoses { start, blocks } => {
                    let start = start as usize;
                    self.poses.splice(start..start, blocks.iter().copied());
                }
            }
        }
        self.store
            .update(handle, update)
            .expect("the fixture update validates")
    }

    /// One sparse submission to `slot` — the production upload
    /// site's sparse branch, mirror form (the same public decision
    /// functions, record types, and write helpers the site at
    /// `vulkan/frame.rs`'s `upload_frame_data` consumes; the regions
    /// are Vecs instead of Vulkan mappings). Returns the bytes
    /// written per half.
    fn submit(&mut self, handle: PopulationHandle, slot: usize) -> (usize, usize) {
        self.submitted[slot] = true;
        let snapshot = self.store.resolve(handle).expect("the handle resolves");
        let revision = snapshot.revision();
        let identity = snapshot.identity();
        let counts = [
            snapshot.npc_count(),
            snapshot.vehicle_count(),
            snapshot.rain_count(),
        ];
        // The instance half (the site's order: instance region, then
        // the indirect block, then the pose region).
        let instance_bytes = snapshot.instance_bytes().to_vec();
        let pose_bytes = snapshot.pose_bytes().to_vec();
        let log = snapshot.log().clone();
        let plan = write_instance_region_sparse(
            &mut self.records,
            &mut self.regions[slot].instance,
            &instance_bytes,
            slot,
            identity,
            self.instance_carve_epoch,
            revision,
            &log,
        );
        let instance_written = plan.written_bytes(instance_bytes.len());
        match plan {
            SparseWritePlan::Skip => self.instance_skips += 1,
            _ => {
                self.instance_writes += 1;
                // the site's cross-invalidation: no compatibility
                // stamp may keep vouching for bytes this write
                // replaced (the safe direction, per slot).
                self.compat_instance_stamps[slot] = 0;
            }
        }
        // The indirect command block (count identity beside the
        // revision — the T05 mirror).
        if self
            .records
            .indirect_needed(slot, identity, counts, self.instance_carve_epoch, revision)
        {
            self.regions[slot].indirect = pack_indirect_block(
                NPC_VERTICES,
                counts[0],
                VEHICLE_VERTICES,
                counts[1],
                RAIN_VERTICES,
                counts[2],
            );
            self.records
                .record_indirect(slot, counts, self.instance_carve_epoch, revision);
        }
        // The pose half (the G4-F-2 boundary: the pose carve's write
        // API is whole-region — revision-gated full writes).
        let plan = write_pose_region_sparse(
            &mut self.records,
            &mut self.regions[slot].pose,
            &pose_bytes,
            slot,
            identity,
            self.pose_carve_epoch,
            revision,
            &log,
        );
        let pose_written = plan.written_bytes(pose_bytes.len());
        match plan {
            SparseWritePlan::Skip => self.pose_skips += 1,
            _ => {
                self.pose_writes += 1;
                self.compat_pose_stamps[slot] = 0;
            }
        }
        // ---- the ALWAYS-UPLOAD oracle side for this slot (a fresh
        // full repack from the independent mirror + a full region
        // copy — exactly what a no-protocol renderer would write) ----
        let mut oracle_instance = Vec::new();
        repack_populations(&mut oracle_instance, &self.npc, &self.vehicle, &self.rain)
            .expect("the mirror population is valid by construction");
        let mut oracle_pose = Vec::new();
        repack_poses(&mut oracle_pose, &self.poses)
            .expect("the mirror pose list is valid by construction");
        self.oracle_instance[slot] = oracle_instance;
        self.oracle_pose[slot] = oracle_pose;
        self.oracle_indirect[slot] = pack_indirect_block(
            NPC_VERTICES,
            self.npc.len() as u32,
            VEHICLE_VERTICES,
            self.vehicle.len() as u32,
            RAIN_VERTICES,
            self.rain.len() as u32,
        );
        (instance_written, pose_written)
    }

    /// A modeled COMPATIBILITY-path populated frame's region write
    /// (the full-copy the borrowed-input path performs): the region
    /// receives the frame's whole bytes and — the site's other
    /// cross-invalidation hook — this slot's sparse records zero
    /// (they vouch for bytes the foreign write just replaced).
    fn foreign_compat_write(&mut self, slot: usize, instance_bytes: &[u8], pose_bytes: &[u8]) {
        self.regions[slot].instance[..instance_bytes.len()].copy_from_slice(instance_bytes);
        self.regions[slot].pose[..pose_bytes.len()].copy_from_slice(pose_bytes);
        self.compat_instance_stamps[slot] = 42;
        self.compat_pose_stamps[slot] = 42;
        self.records.note_foreign_instance(slot);
        self.records.note_foreign_pose(slot);
    }

    /// THE ORACLE (the acceptance's bar): every READABLE slot's
    /// regions, indirect blocks, and draw ranges equal the
    /// ALWAYS-UPLOAD oracle's — the full repack + full region copy
    /// that slot received at ITS last submit (the frame.rs oracle's
    /// own shape: a lagging slot holds its last-submit bytes on both
    /// sides), within the logical lengths the draw's counts read
    /// (the tails beyond are stale-unread by construction; the draw
    /// reads counts × stride bytes).
    fn assert_matches_always_upload(&self, label: &str) {
        for slot in 0..2 {
            if !self.submitted[slot] {
                // An unsubmitted slot's regions were never written —
                // the draw reads only slots the frame flow wrote (the
                // fence-before-write discipline); the oracle compares
                // exactly the readable regions.
                continue;
            }
            let oracle_instance = &self.oracle_instance[slot];
            let oracle_pose = &self.oracle_pose[slot];
            assert_eq!(
                &self.regions[slot].instance[..oracle_instance.len()],
                &oracle_instance[..],
                "{label}: slot {slot}'s instance region is the always-upload bytes"
            );
            assert_eq!(
                &self.regions[slot].pose[..oracle_pose.len()],
                &oracle_pose[..],
                "{label}: slot {slot}'s pose region is the always-upload bytes"
            );
            assert_eq!(
                self.regions[slot].indirect, self.oracle_indirect[slot],
                "{label}: slot {slot}'s indirect block is the always-upload block"
            );
        }
    }
}

/// R7 — the headline: a stable snapshot submits with ZERO per-frame
/// population work. After both slots hold the current revision,
/// every frame skips every region write, and the admission performs
/// no validation, no digest, and no repack (there is nothing to
/// count — the operation-count bound the finding states).
#[test]
fn stable_snapshots_do_no_per_frame_population_work() {
    let npc: Vec<_> = (0..24)
        .map(|i| instance(i as f32 * 0.5, 1000 + i * 11, i as u32 / 8))
        .collect();
    let poses = [rest_pose_block(), walker_block(0.3), walker_block(0.7)];
    let population = proxy_population(&npc, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(64, 8);
    let handle = rig.retain(&population, (64, 8));
    // The first frame per slot writes (the unknown records); every
    // later stable frame skips everything.
    for frame in 0..10 {
        let slot = frame % 2;
        rig.submit(handle, slot);
        rig.assert_matches_always_upload("static");
    }
    assert_eq!(rig.instance_writes, 2, "one instance write per slot");
    assert_eq!(rig.pose_writes, 2, "one pose write per slot");
    assert_eq!(rig.instance_skips, 8);
    assert_eq!(rig.pose_skips, 8);
    // The snapshot's own report: the retained population packed
    // exactly its bytes at retain, and nothing since.
    let snapshot = rig.store.resolve(handle).unwrap();
    assert_eq!(snapshot.instance_bytes().len(), 24 * INSTANCE_STRIDE);
    assert_eq!(snapshot.pose_bytes().len(), 3 * 704);
    assert_eq!(snapshot.revision(), 1, "no mutation minted nothing new");
}

/// RENDER-01 (nov29audit): retention runs the pose-index admission
/// predicate — the SAME shared scan the borrowed path's
/// pre-admission carries (one implementation). A population whose
/// npc pose index falls outside the supplied pose blocks refuses
/// at retain, BEFORE anything mints, with the borrowed path's own
/// typed refusal text. Red at the pre-fix tree: retain checked only
/// the count capacities, this population retained, and — the
/// snapshot frame validating NOTHING per frame (R7's own design) —
/// the skinned shader indexed `poses[base + joint]` with
/// `base = pose_index · 11`, reading past the slot's pose region
/// every submitted frame (garbage skinning, no error anywhere).
#[test]
fn retain_refuses_a_pose_index_outside_the_pose_blocks() {
    let npc = vec![instance(0.0, 1000, 9)];
    let poses = [rest_pose_block(), walker_block(0.3)];
    let population = proxy_population(&npc, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(64, 8);
    let error = rig
        .store
        .retain(&population, 64, 8)
        .expect_err("an out-of-range npc pose index refuses at retain");
    let engine_renderer::RendererError::Vulkan(text) = &error else {
        panic!("the refusal is a Vulkan error: {error:?}");
    };
    assert_eq!(
        text,
        "a npc pose index falls outside the supplied pose blocks \
          (2 blocks, highest index 9)",
        "the SAME typed refusal the borrowed path carries"
    );
    // The whole-batch discipline (CA-10's shape): the refused
    // retain established NOTHING — the next valid population mints
    // the FIRST content revision, not the second.
    let in_range = [instance(0.0, 1000, 1)];
    let valid = proxy_population(&in_range, &[], &[], &poses, 0, 0);
    let handle = rig
        .store
        .retain(&valid, 64, 8)
        .expect("the in-range population retains");
    let snapshot = rig.store.resolve(handle).unwrap();
    assert_eq!(snapshot.revision(), 1, "the refusal minted no revision");
}

/// R7 — the sparse edit: ONE replaced instance repacks exactly its
/// 96 bytes (the dirty span), the lagging slot writes exactly those
/// bytes, the pose half skips (the garage split — an instance-only
/// revision leaves the pose records current), and every region
/// stays byte-identical to the always-upload oracle.
#[test]
fn one_edited_instance_writes_only_its_dirty_span() {
    let npc: Vec<_> = (0..32)
        .map(|i| instance(i as f32 * 0.25, 1000 + i * 3, i as u32 / 16))
        .collect();
    let poses = [rest_pose_block(), walker_block(0.4)];
    let population = proxy_population(&npc, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(64, 8);
    let handle = rig.retain(&population, (64, 8));
    rig.submit(handle, 0);
    rig.submit(handle, 1);
    // One edited instance at index 5.
    let edited = instance(77.0, 4242, 0);
    let update = PopulationUpdate {
        npc: &[InstanceReplacement {
            index: 5,
            instance: &edited,
        }],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[],
    };
    let work = rig.apply(handle, update);
    assert_eq!(
        work.validated_elements, 1,
        "only the changed element validated"
    );
    assert_eq!(
        work.packed_bytes, INSTANCE_STRIDE,
        "only the changed stride repacked"
    );
    assert_eq!(work.instance_spans.spans().len(), 1);
    assert_eq!(
        work.instance_spans.spans()[0],
        ByteSpan {
            offset: (5 * INSTANCE_STRIDE) as u32,
            len: INSTANCE_STRIDE as u32
        },
        "the dirty span is exactly the edited element's stride"
    );
    assert!(work.pose_spans.is_empty(), "the pose half is untouched");
    // The lagging slot 0 writes exactly the span; slot 1 (also
    // lagging — both submitted the prior revision) writes it too;
    // the pose half skips on both.
    let (instance_written, pose_written) = rig.submit(handle, 0);
    assert_eq!(
        instance_written, INSTANCE_STRIDE,
        "slot 0 wrote only the span"
    );
    assert_eq!(pose_written, 0, "the pose half skipped");
    let (instance_written, _) = rig.submit(handle, 1);
    assert_eq!(instance_written, INSTANCE_STRIDE);
    assert_eq!(
        rig.pose_skips, 2,
        "the garage split: pose records stayed current"
    );
    rig.assert_matches_always_upload("one edit");
    // A second frame on the current revision: everything skips.
    let (instance_written, pose_written) = rig.submit(handle, 0);
    assert_eq!(instance_written, 0);
    assert_eq!(pose_written, 0);
}

/// R7 — the pose half's sparse edit (the advancing walk cycle's
/// shape): replaced pose blocks repack their 704-byte strides, the
/// instance half skips (the static placement), and the regions stay
/// oracle-identical.
#[test]
fn pose_edits_repack_only_the_dirty_pose_spans() {
    let npc: Vec<_> = (0..16)
        .map(|i| instance(i as f32 * 0.5, 1000 + i * 5, i as u32 % 6))
        .collect();
    let poses: Vec<_> = (0..6).map(|i| walker_block(i as f32 * 0.15)).collect();
    let population = proxy_population(&npc, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(64, 8);
    let handle = rig.retain(&population, (64, 8));
    rig.submit(handle, 0);
    rig.submit(handle, 1);
    let advanced = walker_block(0.6);
    let update = PopulationUpdate {
        npc: &[],
        vehicle: &[],
        rain: &[],
        poses: &[PoseReplacement {
            index: 1,
            block: &advanced,
        }],
        ranges: &[],
    };
    let work = rig.apply(handle, update);
    assert_eq!(work.packed_bytes, 704, "one pose stride repacked");
    assert_eq!(work.pose_spans.spans().len(), 1);
    assert_eq!(work.pose_spans.spans()[0].offset, 704);
    assert!(
        work.instance_spans.is_empty(),
        "the static instance half is untouched"
    );
    let (instance_written, pose_written) = rig.submit(handle, 0);
    assert_eq!(instance_written, 0, "the instance half skipped");
    // The pose carve's write API is whole-region (the G4-F-2
    // boundary — skinned_draw.rs is the bonus lane's territory), so
    // the pose half's lagging slot takes the full copy, never a
    // partial span: the plan's pose variant never returns Spans.
    assert_eq!(
        pose_written,
        6 * 704,
        "the pose half's slot write is whole-region"
    );
    let (_, pose_written) = rig.submit(handle, 1);
    assert_eq!(pose_written, 6 * 704);
    rig.assert_matches_always_upload("pose edit");
}

/// R7 — the dense edit fallback: an update touching more than the
/// bounded span list (or more than half the half's bytes) records
/// the DENSE marker — lagging slots take the full copy (never a
/// partial span list that cannot represent the change), and the
/// regions stay oracle-identical.
#[test]
fn dense_edits_take_the_full_copy_fallback() {
    let npc: Vec<_> = (0..200)
        .map(|i| instance(i as f32 * 0.05, 1000 + i * 9, i as u32 / 100))
        .collect();
    let poses = [rest_pose_block(), walker_block(0.2)];
    let population = proxy_population(&npc, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(256, 8);
    let handle = rig.retain(&population, (256, 8));
    rig.submit(handle, 0);
    rig.submit(handle, 1);
    // More than MAX_DIRTY_SPANS DISJOINT edits (spread every third
    // element so the spans cannot coalesce): the bounded list cannot
    // represent the change — the dense marker.
    let edited: Vec<_> = (0..MAX_DIRTY_SPANS + 1)
        .map(|i| instance(50.0 + i as f32, 700 + i as u16 * 3, 0))
        .collect();
    let replacements: Vec<_> = (0..edited.len())
        .map(|i| InstanceReplacement {
            index: (i * 3) as u32,
            instance: &edited[i],
        })
        .collect();
    let update = PopulationUpdate {
        npc: &replacements,
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[],
    };
    let work = rig.apply(handle, update);
    assert!(
        work.instance_spans.is_dense(),
        "the over-bound edit is dense"
    );
    let (instance_written, _) = rig.submit(handle, 0);
    assert_eq!(
        instance_written,
        npc.len() * INSTANCE_STRIDE,
        "the lagging slot took the full copy"
    );
    rig.assert_matches_always_upload("dense edit");
}

/// R7 — the pose-removal reference validation: a removal that moves
/// blocks an UNEDITED npc still references REFUSES (the whole batch
/// validates before anything mints — the CA-10 discipline), while
/// the same removal with the affected references re-declared in the
/// batch applies. Post-state, every npc's pose index selects a
/// supplied block (the admission predicate at mutation time).
#[test]
fn pose_removal_validates_affected_references_immediately() {
    let npc: Vec<_> = (0..12)
        .map(|i| instance(i as f32 * 0.3, 1000 + i * 7, i as u32 % 3))
        .collect();
    let poses: Vec<_> = (0..3).map(|i| walker_block(i as f32 * 0.25)).collect();
    let population = proxy_population(&npc, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(64, 8);
    let handle = rig.retain(&population, (64, 8));
    rig.submit(handle, 0);
    rig.submit(handle, 1);
    // Removing block 0 shifts blocks 1 and 2 down — every npc's
    // index must be re-declared in the same batch.
    let update = PopulationUpdate {
        npc: &[],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[PopulationRangeEdit::RemovePoses { start: 0, count: 1 }],
    };
    let refusal = rig
        .store
        .update(handle, update)
        .expect_err("an un-fixed reference refuses the removal");
    let message = format!("{refusal}");
    assert!(
        message.contains("pose"),
        "the refusal names the pose reference (got: {message})"
    );
    // The refusal committed NOTHING: no revision, the bytes and the
    // records survive whole.
    let snapshot = rig.store.resolve(handle).unwrap();
    assert_eq!(snapshot.revision(), 1, "the refused batch minted nothing");
    assert_eq!(snapshot.pose_bytes().len(), 3 * 704);
    let (instance_written, pose_written) = rig.submit(handle, 0);
    assert_eq!(instance_written, 0, "the records survived the refusal");
    assert_eq!(pose_written, 0);
    // The same removal WITH the affected references re-declared.
    let fixed: Vec<_> = npc
        .iter()
        .map(|instance| ProxyInstance {
            pose_index: instance.pose_index.saturating_sub(1),
            ..*instance
        })
        .collect();
    let replacements: Vec<_> = (0..fixed.len())
        .map(|i| InstanceReplacement {
            index: i as u32,
            instance: &fixed[i],
        })
        .collect();
    let update = PopulationUpdate {
        npc: &replacements,
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[PopulationRangeEdit::RemovePoses { start: 0, count: 1 }],
    };
    let work = rig.apply(handle, update);
    assert_eq!(work.revision, 2, "the clean batch minted the next revision");
    // A pose-count change is a layout change: the dense fallback for
    // lagging slots (both halves moved — the npc edits are spannable
    // but the pose list shrank).
    assert!(
        work.pose_spans.is_dense(),
        "a pose-list size change is dense"
    );
    rig.submit(handle, 0);
    rig.submit(handle, 1);
    rig.assert_matches_always_upload("pose removal");
    // Post-state admission predicate: every npc's index selects a
    // supplied block.
    for instance in &rig.npc {
        assert!(
            (instance.pose_index as usize) < rig.poses.len(),
            "post-state every npc's pose index is in range"
        );
    }
    // An out-of-range replacement index refuses too (the changed
    // element validated immediately).
    let bad = instance(1.0, 1, 9);
    let update = PopulationUpdate {
        npc: &[InstanceReplacement {
            index: 0,
            instance: &bad,
        }],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[],
    };
    assert!(
        rig.store.update(handle, update).is_err(),
        "an out-of-range pose index on a changed element refuses"
    );
}

/// R7 — range movement and resize take the full-copy fallback (the
/// finding's own list): a mid-list removal shifts every later byte
/// (a lagging slot's region cannot be span-repaired), and a resize
/// (append/truncate) changes the counts the draw ranges and the
/// indirect block read. Both stay oracle-identical, and the
/// post-state counts re-check against the caps ahead of any packing.
#[test]
fn range_movement_and_resize_take_the_full_copy_fallback() {
    let npc: Vec<_> = (0..24)
        .map(|i| instance(i as f32 * 0.4, 1000 + i * 17, i as u32 / 12))
        .collect();
    let poses = [rest_pose_block(), walker_block(0.5)];
    let population = proxy_population(&npc, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(64, 8);
    let handle = rig.retain(&population, (64, 8));
    rig.submit(handle, 0);
    rig.submit(handle, 1);
    // Range movement: remove two mid-list instances (indices 5-6).
    let update = PopulationUpdate {
        npc: &[],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[PopulationRangeEdit::RemoveInstances {
            kind: ProxyKind::Npc,
            start: 5,
            count: 2,
        }],
    };
    let work = rig.apply(handle, update);
    assert!(
        work.instance_spans.is_dense(),
        "a mid-list removal is a layout change (dense)"
    );
    let (instance_written, _) = rig.submit(handle, 0);
    assert_eq!(instance_written, 22 * INSTANCE_STRIDE, "the full copy");
    rig.assert_matches_always_upload("range movement");
    // Resize: append three instances (grow) and truncate two (the
    // tail removal).
    let appended: Vec<_> = (0..3)
        .map(|i| instance(-10.0 - i as f32, 500 + i * 9, 0))
        .collect();
    let update = PopulationUpdate {
        npc: &[],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[PopulationRangeEdit::InsertInstances {
            kind: ProxyKind::Npc,
            start: 22,
            elements: &appended,
        }],
    };
    let work = rig.apply(handle, update);
    assert!(
        work.instance_spans.is_dense(),
        "a resize is a layout change"
    );
    rig.submit(handle, 1);
    rig.assert_matches_always_upload("resize grow");
    let update = PopulationUpdate {
        npc: &[],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[PopulationRangeEdit::RemoveInstances {
            kind: ProxyKind::Npc,
            start: 23,
            count: 2,
        }],
    };
    rig.apply(handle, update);
    rig.submit(handle, 0);
    rig.submit(handle, 1);
    rig.assert_matches_always_upload("resize truncate");
    // The capacity bound re-checks ahead of packing: an insertion
    // past the cap refuses with the typed error.
    let bulk: Vec<_> = (0..60)
        .map(|i| instance(i as f32, 100 + i as u16, 0))
        .collect();
    let update = PopulationUpdate {
        npc: &[],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[PopulationRangeEdit::InsertInstances {
            kind: ProxyKind::Npc,
            start: 23,
            elements: &bulk,
        }],
    };
    let refusal = rig
        .store
        .update(handle, update)
        .expect_err("an insertion past the capacity refuses");
    assert!(
        matches!(refusal, engine_renderer::RendererError::ProxyPack(_)),
        "the typed capacity refusal (got {refusal})"
    );
}

/// R7 — the two-slot lag discipline: a slot several revisions
/// behind receives the MERGED union of the interim spans (coalesced
/// — two edits to the same element write it once), and a slot
/// lagging beyond the bounded log's reach takes the full copy (the
/// log evicted the entries that would repair it). Both
/// oracle-identical.
#[test]
fn two_slot_lags_merge_spans_and_old_lags_full_copy() {
    let npc: Vec<_> = (0..20)
        .map(|i| instance(i as f32 * 0.6, 1000 + i * 21, i as u32 / 10))
        .collect();
    let poses = [rest_pose_block(), walker_block(0.1)];
    let population = proxy_population(&npc, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(64, 8);
    let handle = rig.retain(&population, (64, 8));
    rig.submit(handle, 0);
    rig.submit(handle, 1);
    // Slot 1 stays cold while slot 0 advances several revisions.
    let mut edited = npc.clone();
    for round in 0..3_u32 {
        edited[2] = instance(11.0 + round as f32, (300 + round * 17) as u16, 0);
        edited[7] = instance(-4.0 - round as f32, (900 + round * 13) as u16, 1);
        let update = PopulationUpdate {
            npc: &[
                InstanceReplacement {
                    index: 2,
                    instance: &edited[2],
                },
                InstanceReplacement {
                    index: 7,
                    instance: &edited[7],
                },
            ],
            vehicle: &[],
            rain: &[],
            poses: &[],
            ranges: &[],
        };
        rig.apply(handle, update);
        rig.submit(handle, 0);
        rig.assert_matches_always_upload("lagging merge");
    }
    // Slot 1 lags 3 revisions: the merged union covers both elements
    // (two spans — coalesced per element, not per revision).
    let (instance_written, _) = rig.submit(handle, 1);
    assert_eq!(
        instance_written,
        2 * INSTANCE_STRIDE,
        "the merged span union wrote both changed strides once"
    );
    // A slot lagging BEYOND the log's bound: advance more revisions
    // than the log retains while slot 1 stays put, then submit — the
    // full copy (the bounded log's honest fallback).
    for round in 0..(REVISION_LOG_ENTRIES + 1) as u32 {
        edited[3] = instance(3.0 + round as f32, (100 + round * 7) as u16, 0);
        let update = PopulationUpdate {
            npc: &[InstanceReplacement {
                index: 3,
                instance: &edited[3],
            }],
            vehicle: &[],
            rain: &[],
            poses: &[],
            ranges: &[],
        };
        rig.apply(handle, update);
        rig.submit(handle, 0);
    }
    let (instance_written, _) = rig.submit(handle, 1);
    assert_eq!(
        instance_written,
        npc.len() * INSTANCE_STRIDE,
        "a slot beyond the log's reach takes the full copy"
    );
    rig.assert_matches_always_upload("beyond the log");
}

/// R7 — identity across store-slot recycling: a RELEASED snapshot's
/// handle refuses (the stale generation never aliases the recycled
/// store slot), the new snapshot retained at the same slot submits
/// with fresh revisions (the lagging records take the full copy —
/// the new revision numbers never collide with the old source's),
/// and the regions never render the dropped population's bytes.
#[test]
fn recycled_store_slots_cannot_alias_a_dropped_snapshot() {
    let npc_a: Vec<_> = (0..8)
        .map(|i| instance(i as f32, 1000 + i * 31, 0))
        .collect();
    let poses = [rest_pose_block()];
    let population_a = proxy_population(&npc_a, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(64, 8);
    let handle_a = rig.retain(&population_a, (64, 8));
    rig.submit(handle_a, 0);
    rig.submit(handle_a, 1);
    let stale = handle_a;
    rig.store
        .release(handle_a)
        .expect("the live handle releases");
    // The stale handle refuses on every later use.
    let refusal = rig
        .store
        .resolve(stale)
        .expect_err("the released handle refuses");
    assert!(
        format!("{refusal}").contains("handle"),
        "the refusal names the stale handle (got {refusal})"
    );
    let edited = instance(1.0, 1, 0);
    let update = PopulationUpdate {
        npc: &[InstanceReplacement {
            index: 0,
            instance: &edited,
        }],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[],
    };
    assert!(
        rig.store.update(stale, update).is_err(),
        "the stale handle refuses the update API"
    );
    // A new population retained at the recycled store slot.
    let npc_b: Vec<_> = (0..6)
        .map(|i| instance(-20.0 - i as f32, 400 + i * 13, 0))
        .collect();
    let population_b = proxy_population(&npc_b, &[], &[], &poses, 0, 0);
    let handle_b = rig.retain(&population_b, (64, 8));
    if let Ok(snapshot) = rig.store.resolve(stale) {
        panic!(
            "the recycled slot must not resolve the stale handle (got revision {})",
            snapshot.revision()
        );
    }
    // The new snapshot submits; the lagging records (holding the OLD
    // source's revisions) take the full copy — the regions hold B's
    // bytes, never A's.
    let (instance_written, _) = rig.submit(handle_b, 0);
    assert_eq!(
        instance_written,
        6 * INSTANCE_STRIDE,
        "the fresh source's full copy"
    );
    rig.submit(handle_b, 1);
    rig.assert_matches_always_upload("recycled slot");
    // And B's stable frames skip from here.
    let (instance_written, _) = rig.submit(handle_b, 0);
    assert_eq!(instance_written, 0);
}

/// R7 — the resource-window and cross-path invalidations: a
/// REPLACED carve (a fresh epoch) forces the full copy on every slot
/// (spans never repair uninitialized memory), and a foreign
/// (compatibility-path) region write zeroes exactly that slot's
/// sparse records — the next sparse frame rewrites that slot while
/// the OTHER slot keeps its skip.
#[test]
fn carve_replacement_and_foreign_writes_invalidate_per_slot() {
    let npc: Vec<_> = (0..10)
        .map(|i| instance(i as f32 * 1.25, 1000 + i * 41, i as u32 / 5))
        .collect();
    let poses = [rest_pose_block(), walker_block(0.8)];
    let population = proxy_population(&npc, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(64, 8);
    let handle = rig.retain(&population, (64, 8));
    rig.submit(handle, 0);
    rig.submit(handle, 1);
    // A carve replacement (the growth/pipeline shape): fresh epochs,
    // no content copy — both slots must fully rewrite (spans cannot
    // repair a replaced region).
    rig.instance_carve_epoch += 1;
    rig.pose_carve_epoch += 1;
    let (instance_written, pose_written) = rig.submit(handle, 0);
    assert_eq!(instance_written, 10 * INSTANCE_STRIDE);
    assert_eq!(pose_written, 2 * 704);
    let (instance_written, _) = rig.submit(handle, 1);
    assert_eq!(instance_written, 10 * INSTANCE_STRIDE);
    rig.assert_matches_always_upload("carve replacement");
    // A sparse edit, then a foreign compat write to slot 1 only.
    let edited = instance(9.5, 1234, 0);
    let update = PopulationUpdate {
        npc: &[InstanceReplacement {
            index: 4,
            instance: &edited,
        }],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[],
    };
    rig.apply(handle, update);
    // Slot 0 takes the dirty span (its records are current-epoch).
    let (instance_written, _) = rig.submit(handle, 0);
    assert_eq!(
        instance_written, INSTANCE_STRIDE,
        "slot 0 took the dirty span"
    );
    // A foreign (compatibility-path) populated frame writes slot 1's
    // regions whole — zeroing exactly slot 1's sparse records.
    let foreign_instance: Vec<u8>;
    let foreign_pose: Vec<u8>;
    {
        let mut bytes = Vec::new();
        repack_populations(&mut bytes, &rig.npc, &[], &[]).unwrap();
        foreign_instance = bytes;
        let mut bytes = Vec::new();
        repack_poses(&mut bytes, &rig.poses).unwrap();
        foreign_pose = bytes;
    }
    rig.foreign_compat_write(1, &foreign_instance, &foreign_pose);
    // The next sparse frame: slot 0 keeps its skip (the foreign write
    // did not touch it); slot 1 rewrites (its records were zeroed by
    // the foreign write — the full copy).
    let (instance_written, _) = rig.submit(handle, 0);
    assert_eq!(
        instance_written, 0,
        "slot 0's records survived the foreign write"
    );
    let (instance_written, _) = rig.submit(handle, 1);
    assert_eq!(
        instance_written,
        10 * INSTANCE_STRIDE,
        "the foreign write invalidated slot 1's records (the full copy)"
    );
    rig.assert_matches_always_upload("foreign interleave");
    // The compat-stamp mirror: the sparse writes zeroed them (the
    // site's other hook — a compat frame after a sparse write can
    // never skip against a stamp vouching for replaced bytes).
    assert_eq!(rig.compat_instance_stamps, [0; 2]);
    assert_eq!(rig.compat_pose_stamps, [0; 2]);
}

/// R7 — THE ORACLE BATTERY (the acceptance's bar): a long mixed
/// sequence — static stretch, sparse edits, a dense edit, pose
/// advances, a pose removal with its reference fixes, range
/// movement, resize, a carve replacement, a foreign compat
/// interleave, and a recycled store slot — over TWO frame slots,
/// where EVERY frame's every region equals the ALWAYS-UPLOAD
/// oracle's (fresh full repack + full copy), the draw ranges and
/// indirect blocks match, and the protocol demonstrably skips AND
/// writes (a harness that did only one proves nothing).
#[test]
fn sparse_oracle_every_slot_matches_the_always_upload_path() {
    let npc: Vec<_> = (0..30)
        .map(|i| instance(i as f32 * 0.3, 1000 + i * 19, i as u32 / 15))
        .collect();
    let poses: Vec<_> = (0..2).map(|i| walker_block(i as f32 * 0.3)).collect();
    let population = proxy_population(&npc, &[], &[], &poses, 0, 0);
    let mut rig = Rig::new(64, 8);
    let handle = rig.retain(&population, (64, 8));
    let mut frame = 0_u64;
    let submit_both = |rig: &mut Rig, handle: PopulationHandle, frame: &mut u64| {
        for slot in 0..2 {
            rig.submit(handle, slot);
            *frame += 1;
        }
        rig.assert_matches_always_upload("oracle sequence");
    };
    // The static stretch.
    for _ in 0..3 {
        submit_both(&mut rig, handle, &mut frame);
    }
    // Sparse instance edits (the 1%-dirty shape: one element of 30).
    for round in 0..4_u32 {
        let edited = instance(4.0 + round as f32, (300 + round * 11) as u16, 0);
        let update = PopulationUpdate {
            npc: &[InstanceReplacement {
                index: round % 30,
                instance: &edited,
            }],
            vehicle: &[],
            rain: &[],
            poses: &[],
            ranges: &[],
        };
        rig.apply(handle, update);
        submit_both(&mut rig, handle, &mut frame);
    }
    // A dense edit (over the half-dense byte rule: 17 spread edits
    // cover more than half the 30-element population's bytes — the
    // full-copy fallback is cheaper than the spans).
    let edited: Vec<_> = (0..MAX_DIRTY_SPANS + 1)
        .map(|i| instance(60.0 + i as f32, 800 + i as u16, 1))
        .collect();
    let replacements: Vec<_> = (0..edited.len())
        .map(|i| InstanceReplacement {
            index: (i * 30 / (MAX_DIRTY_SPANS + 1)) as u32,
            instance: &edited[i],
        })
        .collect();
    let update = PopulationUpdate {
        npc: &replacements,
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[],
    };
    rig.apply(handle, update);
    submit_both(&mut rig, handle, &mut frame);
    // Pose advances (the animated shape) interleaved with instance
    // stability.
    for round in 0..3_u32 {
        let advanced = walker_block(0.15 * (round + 1) as f32);
        let update = PopulationUpdate {
            npc: &[],
            vehicle: &[],
            rain: &[],
            poses: &[PoseReplacement {
                index: 1,
                block: &advanced,
            }],
            ranges: &[],
        };
        rig.apply(handle, update);
        submit_both(&mut rig, handle, &mut frame);
    }
    // A pose removal with its reference fixes (block 1 removed —
    // every npc at index 1 moves to 0; the npcs at 0 stay).
    let fixed: Vec<_> = rig
        .npc
        .iter()
        .map(|instance| ProxyInstance {
            pose_index: instance.pose_index.saturating_sub(1),
            ..*instance
        })
        .collect();
    let replacements: Vec<_> = (0..fixed.len())
        .map(|i| InstanceReplacement {
            index: i as u32,
            instance: &fixed[i],
        })
        .collect();
    let update = PopulationUpdate {
        npc: &replacements,
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[PopulationRangeEdit::RemovePoses { start: 1, count: 1 }],
    };
    rig.apply(handle, update);
    submit_both(&mut rig, handle, &mut frame);
    // Range movement: insert two instances mid-list, then remove one.
    let inserted = [instance(-30.0, 250, 0), instance(-31.0, 251, 0)];
    let update = PopulationUpdate {
        npc: &[],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[PopulationRangeEdit::InsertInstances {
            kind: ProxyKind::Npc,
            start: 10,
            elements: &inserted,
        }],
    };
    rig.apply(handle, update);
    submit_both(&mut rig, handle, &mut frame);
    let update = PopulationUpdate {
        npc: &[],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[PopulationRangeEdit::RemoveInstances {
            kind: ProxyKind::Npc,
            start: 4,
            count: 1,
        }],
    };
    rig.apply(handle, update);
    submit_both(&mut rig, handle, &mut frame);
    // A carve replacement (fresh epochs, no clear — the epoch gate
    // is the correctness bearer).
    rig.instance_carve_epoch += 1;
    rig.pose_carve_epoch += 1;
    submit_both(&mut rig, handle, &mut frame);
    // A foreign compatibility interleave on slot 0.
    let foreign_instance: Vec<u8>;
    let foreign_pose: Vec<u8>;
    {
        let mut bytes = Vec::new();
        repack_populations(&mut bytes, &rig.npc, &[], &[]).unwrap();
        foreign_instance = bytes;
        let mut bytes = Vec::new();
        repack_poses(&mut bytes, &rig.poses).unwrap();
        foreign_pose = bytes;
    }
    rig.foreign_compat_write(0, &foreign_instance, &foreign_pose);
    submit_both(&mut rig, handle, &mut frame);
    // A sparse edit after the interleave (slot 0 recovers through
    // its zeroed records).
    let edited = instance(2.5, 777, 0);
    let update = PopulationUpdate {
        npc: &[InstanceReplacement {
            index: 9,
            instance: &edited,
        }],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[],
    };
    rig.apply(handle, update);
    submit_both(&mut rig, handle, &mut frame);
    // A recycled store slot: release + retain a new population.
    rig.store.release(handle).expect("the handle releases");
    let npc_b: Vec<_> = (0..12)
        .map(|i| instance(-50.0 - i as f32, 600 + i * 5, 0))
        .collect();
    let poses_b = [rest_pose_block()];
    let population_b = proxy_population(&npc_b, &[], &[], &poses_b, 0, 0);
    let handle_b = rig.retain(&population_b, (64, 8));
    submit_both(&mut rig, handle_b, &mut frame);
    // And B's own sparse edit.
    let edited = instance(-49.5, 601, 0);
    let update = PopulationUpdate {
        npc: &[InstanceReplacement {
            index: 0,
            instance: &edited,
        }],
        vehicle: &[],
        rain: &[],
        poses: &[],
        ranges: &[],
    };
    rig.apply(handle_b, update);
    submit_both(&mut rig, handle_b, &mut frame);
    // The protocol did its job: skips AND writes both occurred.
    assert!(rig.instance_skips > 0, "the sequence exercised skips");
    assert!(rig.instance_writes > 0, "the sequence exercised writes");
    assert!(rig.pose_skips > 0);
    assert!(rig.pose_writes > 0);
}

/// R7 — the pure decision functions' unit contracts (the census and
/// the upload site consume the same): `sparse_write_plan` never
/// returns spans for an unknown record, a replaced carve, or a
/// beyond-the-log lag; `apply_spans` writes exactly the spans'
/// bytes and nothing else.
#[test]
fn span_application_writes_exactly_the_spans() {
    let mut source = vec![0_u8; 512];
    for (i, byte) in source.iter_mut().enumerate() {
        *byte = (i % 251) as u8;
    }
    let mut region = vec![0xA5_u8; 512];
    let spans = SpanSet::from_spans(&[
        ByteSpan {
            offset: 96,
            len: 96,
        },
        ByteSpan {
            offset: 384,
            len: 48,
        },
    ]);
    apply_spans(&mut region, &source, &spans);
    assert_eq!(
        &region[..96],
        &vec![0xA5_u8; 96][..],
        "below the first span untouched"
    );
    assert_eq!(&region[96..192], &source[96..192]);
    assert_eq!(
        &region[192..384],
        &vec![0xA5_u8; 192][..],
        "between the spans untouched"
    );
    assert_eq!(&region[384..432], &source[384..432]);
    assert_eq!(
        &region[432..],
        &vec![0xA5_u8; 80][..],
        "above the last span untouched"
    );
    // The plan's refusal table (a fresh store's empty log over a
    // nonzero revision: nothing to merge — the record-unknown and
    // epoch arms).
    let mut store = PopulationStore::new();
    let npc = vec![instance(0.0, 0, 0)];
    let poses = [rest_pose_block()];
    let handle = store
        .retain(&proxy_population(&npc, &[], &[], &poses, 0, 0), 8, 8)
        .unwrap();
    let snapshot = store.resolve(handle).unwrap();
    let log = snapshot.log().clone();
    // Unknown record → FullCopy (never spans onto unvouched bytes).
    assert_eq!(
        sparse_write_plan(0, 1, 1, &log, snapshot.revision()),
        SparseWritePlan::FullCopy
    );
    // Carve epoch mismatch → FullCopy.
    assert_eq!(
        sparse_write_plan(1, 1, 2, &log, snapshot.revision()),
        SparseWritePlan::FullCopy
    );
    // The current revision on the current epoch → Skip.
    assert_eq!(
        sparse_write_plan(snapshot.revision(), 1, 1, &log, snapshot.revision()),
        SparseWritePlan::Skip
    );
    // The pose variant never returns Spans (the whole-region write
    // API boundary).
    assert_eq!(
        sparse_pose_write_plan(0, 1, 1, &log, snapshot.revision()),
        SparseWritePlan::FullCopy
    );
    assert_eq!(
        sparse_pose_write_plan(snapshot.revision(), 1, 1, &log, snapshot.revision()),
        SparseWritePlan::Skip
    );
}
