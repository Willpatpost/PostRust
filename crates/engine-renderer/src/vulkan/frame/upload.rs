//! Validate mapped capacity and prepare per-slot uploads before recording.
use super::{FrameOutcome, FrameState, InternalFrame, PipelineState, RendererError, VulkanContext};
use crate::proxy_instances::population_write_needed;
use crate::vulkan::uploads::{LayerPriority, upload_layers};
/// CA-12 (F12): the admitted-counts-vs-physical-carve check before
/// upload — PURE so the bound is unit-testable without a device.
/// Unreachable on the validated domain (the CPU repack and the
/// device carve share one construction-validated cap, and the carve
/// never sits below the frame's demand), but the pre-fix write sites
/// carried only a `debug_assert` — in release a mismatch wrote past
/// the mapped slot. The backstop converts that to a typed refusal;
/// the region buffer needs no twin (its F-03 `DynamicClamp`
/// truncates fail-visibly by design).
pub(crate) fn admitted_bytes_fit(
    admitted: usize,
    slot_bytes: u64,
    what: &str,
) -> Result<(), RendererError> {
    if admitted as u64 > slot_bytes {
        return Err(RendererError::Vulkan(format!(
            "the admitted {what} needs {admitted} B but the frame slot's physical \
             carve is {slot_bytes} B (the repack/carve domains disagree — \
             refusing rather than writing past the mapping)"
        )));
    }
    Ok(())
}

/// Phase 6 — `upload_frame_data` (§5.1's uploads row, §5.4's phase):
/// the mapped per-slot writes this slot's fence wait now owns — the
/// region/foreground layers, the overlay vertices, and the proxy
/// instance/pose/indirect blocks. Returns the world batch's drawn
/// count (the record phase's foreground first-instance offset).
pub(super) fn upload_frame_data(
    ctx: &VulkanContext,
    pipes: &PipelineState,
    frames: &mut FrameState,
    frame: &InternalFrame<'_>,
    outcome: &mut FrameOutcome,
    slot: usize,
) -> Result<u32, RendererError> {
    // CA-10 fault knob: the UPLOAD boundary (Phase 6, post-acquire).
    // The mapped writes below are infallible today — the Result this
    // function returns is the boundary contract, and the knob keeps
    // the boundary's disposition testable (a plan armed here fires
    // after the acquire, before any write, with the slot fence still
    // signaled — the release must leave the slot reusable).
    ctx.check_lifecycle_fault(crate::LifecycleFaultSite::FrameUpload)?;
    let inputs = &frame.inputs;
    let region_vertices = inputs.region_vertices;
    let foreground = inputs.foreground;
    let foreground_vertices = foreground.map_or(&[][..], |layer| layer.vertices);
    let hud = inputs.hud;
    let debug_overlay = inputs.debug_overlay;
    let proxy = inputs.proxy.as_ref();
    // Both scene layers fit in the existing mapped slot. Copy directly from
    // their retained application buffers without concatenating CPU geometry.
    let mut world_drawn = 0;
    if !region_vertices.is_empty() || !foreground_vertices.is_empty() {
        // SAFETY: the unsafe fn's documented contract — the mapping
        // is the live host-coherent region carve with one disjoint
        // slot per frame slot, this slot's fence wait passed (Phase
        // 3 — the frame flow's ownership discipline), and the
        // admitted counts the plan returns are clamped to the
        // carve's capacity (the DynamicClamp the outcome records).
        (outcome.region, world_drawn) = unsafe {
            upload_layers(
                pipes.region_mapped,
                slot,
                pipes.region_capacity,
                region_vertices,
                foreground_vertices,
                LayerPriority::Second,
            )
        };
        outcome.foreground_drawn = outcome.region.drawn - world_drawn;
    }
    let overlay = &frames.overlay_slots[slot];
    outcome.overlay.capacity = overlay.capacity;
    // The overlay upload's gate is the plan's overlay bit (the
    // frame's explicit declaration — the same emptiness check the
    // plan derived once at the top).
    if frame.plan.uses.overlay {
        // SAFETY: the unsafe fn's documented contract — the mapping
        // is this overlay slot's own, reserved this frame after the
        // slot's fence wait (the manifest's overlay growth rule);
        // the plan's clamp bounds the writes to the reserved
        // capacity (the outcome's DynamicClamp).
        (outcome.overlay, _) = unsafe {
            upload_layers(
                overlay.mapped,
                0,
                overlay.capacity,
                hud,
                debug_overlay,
                LayerPriority::First,
            )
        };
    }

    // The 6-E instance upload: this slot's region of the mapped
    // instance buffer, written after the slot's fence wait (the
    // region/overlay discipline — the previous submission through
    // this slot, which read this region, has completed). The bytes
    // are the safe layer's repacked population (≤ the region's
    // bound by the repack's validated capacity). The 6-E2 indirect
    // command block follows the identical discipline in the same
    // place: this slot's 32 command bytes (the pure proxy_indirect
    // packing of the pinned mesh vertex counts and this frame's
    // per-kind counts), written only in the indirect mode (the
    // state exists — the frame flow's ensure ran before the fence
    // wait, outside command recording).
    if let (Some(proxy_state), Some(upload)) = (&pipes.proxy, proxy) {
        // P5 §1.3's observability half: the frame's arena facts,
        // recorded at the write site (the capacities are the carve's
        // AFTER this frame's ensure — the growth, if any, already
        // landed in prepare; the region discipline of reading them
        // per frame, never guessing).
        outcome.instance_supplied = upload
            .npc_count
            .saturating_add(upload.vehicle_count)
            .saturating_add(upload.rain_count);
        outcome.instance_capacity = proxy_state.capacity();
        // P5 §3.3 (A18/R2) — the per-frame-slot generation gate: the
        // stamp records what THIS slot's region last consumed, so a
        // matching nonzero generation proves the region already
        // holds byte-identical bytes and the write is skipped (the
        // safe layer's buffer records guarantee the retained bytes
        // ARE the declared generation's — the two levels are
        // independent by construction). Generation 0 (always-dirty)
        // always writes and resets the stamp, so an opted-in
        // generation can never skip against a slot holding some
        // other caller's bytes.
        // T02 §2.3: the EXTENDED gate — the carve's allocation epoch
        // beside the generation. A REPLACED carve (a growth commit
        // or a pipeline replacement published a fresh epoch) can
        // never inherit a surviving stamp, so the interrupted-growth
        // hazard the audit sketched (growth commits, then a
        // downstream failure swallows the delta clear, then a retry
        // at the surviving generation) rewrites through the epoch
        // mismatch — the correctness bearer; the frame flow's
        // growth-delta clear below is the belt.
        let instance_carve_epoch = proxy_state.allocation_epoch();
        if let Some(sparse) = upload.sparse.as_ref() {
            // R7 — THE SNAPSHOT PATH's instance half: the per-slot
            // revision plan (skip / the dirty spans / the full copy)
            // over the sparse records, through the ONE construction
            // the census and the oracle harnesses consume
            // (`write_instance_region_sparse`). Any write stops the
            // COMPATIBILITY stamps for THIS slot from vouching (the
            // cross-path invalidation, per slot — the safe
            // direction); the other slot's stamps survive untouched.
            // CA-12 (F12): the same admitted-vs-carve backstop ahead
            // of any span or full write (the snapshot's counts were
            // capacity-checked at retain/update — the belt stays).
            admitted_bytes_fit(
                upload.bytes.len(),
                proxy_state.slot_bytes(),
                "instance population",
            )?;
            // SAFETY: this slot's fence wait passed (the frame flow's
            // ownership discipline — the same contract write_slot
            // carries); the region's extent is the carve's own slot
            // width, and the spans sit inside it by the store's
            // mint-time bound.
            let (region_base, region_len) = unsafe { proxy_state.slot_region_raw(slot) };
            // SAFETY: the raw parts come from the carve's live
            // mapping at this slot's disjoint region (the resource
            // invariants manifest); this slot's fence wait passed.
            let region = unsafe { std::slice::from_raw_parts_mut(region_base, region_len) };
            let plan = crate::population_snapshot::write_instance_region_sparse(
                &mut frames.sparse_records,
                region,
                upload.bytes,
                slot,
                sparse.identity,
                instance_carve_epoch,
                sparse.revision,
                sparse.log,
            );
            if plan == crate::population_snapshot::SparseWritePlan::Skip {
                outcome.population_writes_skipped += 1;
            } else {
                frames.population_stamps.note_sparse_instance(slot);
            }
        } else if population_write_needed(
            frames.population_stamps.instance_epochs[slot],
            frames.population_stamps.instance[slot],
            instance_carve_epoch,
            upload.instance_generation,
        ) {
            // CA-12 (F12): the admitted-counts-vs-physical-carve check
            // BEFORE the upload — the audit's backstop at the one place
            // the repacked bytes meet the carve. Unreachable on the
            // validated domain (the CPU repack and the carve share one
            // cap, and the carve never sits below the frame's demand),
            // but the pre-fix write carried only a `debug_assert` — in
            // release a mismatch wrote past the mapped slot. Typed
            // refusal instead.
            admitted_bytes_fit(
                upload.bytes.len(),
                proxy_state.slot_bytes(),
                "instance population",
            )?;
            // SAFETY: the callee's documented contract — this
            // slot's fence wait passed (Phase 3, the frame flow's
            // ownership discipline: the previous submission through
            // this slot that read this region has completed) and
            // the bytes fit the carve (the CA-12 backstop above).
            unsafe { proxy_state.write_slot(slot, upload.bytes) };
            frames.population_stamps.instance[slot] = upload.instance_generation;
            frames.population_stamps.instance_epochs[slot] = instance_carve_epoch;
            // R7: the foreign write's mirror — this slot's SPARSE
            // records stop vouching (the regions hold the borrowed
            // path's bytes now).
            frames.sparse_records.note_foreign_instance(slot);
        } else {
            outcome.population_writes_skipped += 1;
        }
        // The indirect command block rides the INSTANCE generation
        // (NEW-REND-08's cached-indirect observation): its bytes are
        // the pure proxy_indirect packing of the per-kind counts —
        // an instance-side fact — so the same stamp decision gates
        // it, tracked on its own stamp (the block is its own buffer,
        // lazily created only in the indirect mode). T05: the
        // indirect-count identity is SEPARATE from the payload
        // identity — the gate ALSO writes when the per-kind counts
        // differ from the slot's record, because a partition change
        // (byte-identical payload, different npc/vehicle/rain split)
        // moves the command block's bytes while every byte-length
        // oracle stays green.
        if let Some(indirect) = proxy_state.indirect.as_ref()
            && matches!(upload.mode, crate::ProxyDrawMode::Indirect)
        {
            let submitted_counts = [upload.npc_count, upload.vehicle_count, upload.rain_count];
            // T02: the indirect block rides the INSTANCE carve's
            // epoch (its buffer is published only beside that carve).
            // R7: the snapshot path gates on the lineage, the epoch,
            // and the COUNT identity alone (the block's bytes are a
            // pure function of the per-kind counts — a revision that
            // moved no count rewrites nothing).
            let needed = match upload.sparse.as_ref() {
                Some(sparse) => frames.sparse_records.indirect_needed(
                    slot,
                    sparse.identity,
                    submitted_counts,
                    instance_carve_epoch,
                    sparse.revision,
                ),
                None => {
                    population_write_needed(
                        frames.population_stamps.indirect_epochs[slot],
                        frames.population_stamps.indirect[slot],
                        instance_carve_epoch,
                        upload.instance_generation,
                    ) || frames.population_stamps.indirect_counts[slot] != submitted_counts
                }
            };
            if needed {
                // SAFETY: the callee's documented contract — the
                // same slot ownership (Phase 3's fence wait) and
                // the 48-byte block's fixed shape (the pure
                // proxy_indirect packing of the pinned mesh vertex
                // counts and these admitted per-kind counts).
                unsafe {
                    indirect.write_slot(
                        slot,
                        upload.npc_count,
                        upload.vehicle_count,
                        upload.rain_count,
                    )
                };
                match upload.sparse.as_ref() {
                    Some(sparse) => frames.sparse_records.record_indirect(
                        slot,
                        submitted_counts,
                        instance_carve_epoch,
                        sparse.revision,
                    ),
                    None => {
                        frames.population_stamps.indirect[slot] = upload.instance_generation;
                        frames.population_stamps.indirect_epochs[slot] = instance_carve_epoch;
                        frames.population_stamps.indirect_counts[slot] = submitted_counts;
                    }
                }
            } else {
                outcome.population_writes_skipped += 1;
            }
        }
        // The Era-2 pose bytes: this slot's region of the mapped pose
        // buffer, written under the SAME fence discipline as the
        // instance bytes above (the context's RETAINED skinned state
        // exists whenever a populated frame runs — the ensure is
        // unconditional on proxy presence; the debug_assert co-pins
        // the structural invariant the way the indirect path does).
        // The generation gate is the POSE generation — the garage's
        // split: static instances skip their half while the advancing
        // walk cycle keeps writing its own.
        if let Some(retained) = ctx.skinned_retained.as_ref() {
            outcome.pose_supplied = (upload.pose_bytes.len() / crate::animation::POSE_STRIDE)
                .min(u32::MAX as usize) as u32;
            outcome.pose_capacity = retained.blocks_capacity();
            // T02 §2.3: the pose carve's epoch beside the pose
            // generation — the same extended gate (the pose carve's
            // growth commits mint fresh epochs; the retained state
            // survives pipeline replacements, which do NOT re-mint).
            let pose_carve_epoch = retained.allocation_epoch();
            if let Some(sparse) = upload.sparse.as_ref() {
                // R7 — the snapshot path's pose half: REVISION-GATED
                // WHOLE-REGION writes (the G4-F-2 boundary: the pose
                // carve's write API lives in skinned_draw.rs — the
                // compiled MATERIAL_COUNT descriptor-family territory
                // the bonus lane fences — so no span form here; the
                // decision and the records run through the same
                // constructions the census and the oracle harnesses
                // consume).
                let plan = frames.sparse_records.pose_plan(
                    slot,
                    sparse.identity,
                    pose_carve_epoch,
                    sparse.log,
                    sparse.revision,
                );
                if plan == crate::population_snapshot::SparseWritePlan::Skip {
                    outcome.population_writes_skipped += 1;
                } else {
                    admitted_bytes_fit(
                        upload.pose_bytes.len(),
                        retained.slot_stride(),
                        "pose population",
                    )?;
                    // SAFETY: the callee's documented contract —
                    // this slot's fence wait passed (the retained
                    // state's own region discipline) and the pose
                    // bytes fit the slot stride (the CA-12 backstop
                    // above).
                    unsafe { retained.write_slot(slot, upload.pose_bytes) };
                    frames.sparse_records.record_pose(
                        slot,
                        sparse.identity,
                        pose_carve_epoch,
                        sparse.revision,
                    );
                    frames.population_stamps.note_sparse_pose(slot);
                }
            } else if population_write_needed(
                frames.population_stamps.pose_epochs[slot],
                frames.population_stamps.pose[slot],
                pose_carve_epoch,
                upload.pose_generation,
            ) {
                // CA-12 (F12): the same admitted-vs-carve backstop on the
                // pose path (the instance check's own discipline — the
                // pre-fix `debug_assert` alone gated this write in
                // release).
                admitted_bytes_fit(
                    upload.pose_bytes.len(),
                    retained.slot_stride(),
                    "pose population",
                )?;
                // SAFETY: the callee's documented contract — this
                // slot's fence wait passed (Phase 3, the frame
                // flow's ownership discipline) and the pose bytes
                // fit the slot stride (the CA-12 backstop above).
                unsafe { retained.write_slot(slot, upload.pose_bytes) };
                frames.population_stamps.pose[slot] = upload.pose_generation;
                frames.population_stamps.pose_epochs[slot] = pose_carve_epoch;
                // R7: the foreign write's mirror — this slot's sparse
                // pose records stop vouching.
                frames.sparse_records.note_foreign_pose(slot);
            } else {
                outcome.population_writes_skipped += 1;
            }
        } else {
            debug_assert!(
                false,
                "the skinned ensure discipline makes a missing pose buffer \
                 unreachable on a populated frame"
            );
        }
    }
    Ok(world_drawn)
}
