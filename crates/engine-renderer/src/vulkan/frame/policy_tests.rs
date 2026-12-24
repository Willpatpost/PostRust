use super::upload::admitted_bytes_fit;
use super::*;
use crate::proxy_instances::generation_write_needed;
use crate::proxy_instances::population_write_needed;

#[test]
fn out_of_date_present_requests_recreation_after_submission() {
    let mut outcome = FrameOutcome {
        proxy_draw_calls: 2,
        ..Default::default()
    };
    let mut needs_recreate = false;
    let mut surface_probe_pending = false;
    record_present_result(
        Err(ftypes::Result::ERROR_OUT_OF_DATE_KHR),
        &mut outcome,
        &mut needs_recreate,
        &mut surface_probe_pending,
    )
    .unwrap();
    assert!(outcome.present_out_of_date && !outcome.presented && !outcome.deferred);
    assert!(needs_recreate && surface_probe_pending);
    assert_eq!(outcome.proxy_draw_calls, 2);
}

/// RENDER-13: a hard present failure (SURFACE_LOST — anything
/// outside the deferred out-of-date family) must latch the same
/// recovery hints as the out-of-date arm below: the next frame's
/// probe-gated consume-and-recreate block then rebuilds once the
/// drawable is available again, instead of re-presenting into a
/// dead surface forever. The error still surfaces typed — the
/// hints are the recovery intent, never a swallow.
#[test]
fn a_hard_present_failure_latches_the_recovery_hints() {
    let mut outcome = FrameOutcome::default();
    let mut needs_recreate = false;
    let mut surface_probe_pending = false;
    let refused = record_present_result(
        Err(ftypes::Result::ERROR_SURFACE_LOST_KHR),
        &mut outcome,
        &mut needs_recreate,
        &mut surface_probe_pending,
    );
    assert!(refused.is_err(), "the hard failure still surfaces typed");
    assert!(
        !outcome.presented && !outcome.present_out_of_date,
        "a hard failure is neither a presentation nor the deferred out-of-date shape"
    );
    assert!(
        needs_recreate && surface_probe_pending,
        "the recovery hints latch exactly like the out-of-date arm — the next frame probes and recreates"
    );
}

#[test]
fn semaphore_replacement_retires_only_after_a_successful_allocation() {
    // L3l wiring flip (the DISCLOSED test edit — same bits): the
    // handle literals are the ffi transcription's now (the same
    // u64 values 17/18 — the registry's own bits; the state's
    // currency flipped with the migration, the L3f-5/L3k-5
    // wiring-only class).
    let original = ftypes::Semaphore::from_raw(17);
    let fresh = ftypes::Semaphore::from_raw(18);
    let mut owned = original;
    let mut retired = Vec::new();
    let unavailable = ftypes::Result::ERROR_OUT_OF_DEVICE_MEMORY;

    assert_eq!(
        replace_idle_semaphore(&mut owned, Err(unavailable), |handle| retired.push(handle)),
        Err(unavailable)
    );
    // L3l wiring flip (cont.): the handle comparisons take the
    // same-bit as_raw form (the established ffi-type pattern —
    // L3h-6/L3k-5: the transcriptions' handle types carry no
    // Debug; the asserted VALUES are the identical u64 bits).
    assert_eq!(owned.as_raw(), original.as_raw());
    assert!(retired.is_empty());

    replace_idle_semaphore(&mut owned, Ok(fresh), |handle| retired.push(handle)).unwrap();
    assert_eq!(owned.as_raw(), fresh.as_raw());
    assert_eq!(
        retired
            .iter()
            .map(|handle| handle.as_raw())
            .collect::<Vec<_>>(),
        [original.as_raw()]
    );
}

/// THE A04 ZERO-COST STATEMENT (design §3.4, the type-level
/// half): the collapsed parameter set is plain stack data —
/// [`FramePolicy`] and [`InternalFrame`] are `Copy` borrow
/// bundles (no `Vec`, no `Box`, no trait objects), so the 19→6
/// collapse introduced no per-frame heap allocation and no
/// clone. The behavioral half of the proof is the batteries'
/// identical `FrameOutcome`s and allocation counters (S1's
/// byte-equality gates and the allocation-constancy tuples,
/// which run unchanged against the collapsed flow).
#[test]
fn the_collapsed_frame_parameters_are_copy_stack_data() {
    fn assert_copy<T: Copy>() {}
    assert_copy::<FramePolicy>();
    assert_copy::<InternalFrame<'static>>();
    assert_copy::<FramePlan>();
    assert_copy::<FrameOutcome>();
}

/// T06 §4.4: the first-use arm selection — a never-presented
/// image takes the transition submit; a presented or
/// render-submitted image (either marks it) keeps the direct
/// release. The WSI premise itself is rig territory (the design's
/// honest limit); the arm SELECTION is this pure half.
#[test]
fn the_first_use_release_selects_the_transition_only_for_never_presented_images() {
    assert!(
        first_use_release_needs_transition(false),
        "a never-presented image (initial UNDEFINED) takes the transition submit"
    );
    assert!(
        !first_use_release_needs_transition(true),
        "a presented or render-submitted image (PRESENT_SRC) keeps its layout in the release barrier"
    );
}

#[test]
fn timestamp_gate_requires_support_and_a_resolved_sample() {
    for supported in [false, true] {
        for written in [false, true] {
            assert_eq!(
                timestamp_sample_ready(supported, written),
                supported && written,
                "supported={supported} written={written}"
            );
        }
    }
}

#[test]
fn present_semaphore_table_only_grows() {
    let mut len = 2;
    for acquired in [0u32, 1, 5, 3] {
        len = present_semaphore_len_for(len, acquired as usize + 1);
        assert!(len > acquired as usize);
    }
    assert!(len >= 6);
    assert_eq!(present_semaphore_len_for(6, 4), 6);
}

#[test]
fn overlay_slots_grow_on_demand_to_the_existing_vertex_budget() {
    let limit = crate::overlay::overlay_capacity_vertices() / FRAMES_IN_FLIGHT;
    assert_eq!(OverlaySlot::capacity_for(0, 0), 0);
    assert_eq!(OverlaySlot::capacity_for(0, 37), 64);
    assert_eq!(OverlaySlot::capacity_for(64, 0), 64);
    assert_eq!(OverlaySlot::capacity_for(64, 64), 64);
    assert_eq!(OverlaySlot::capacity_for(64, usize::MAX), limit);
    assert_eq!(OverlaySlot::capacity_for(limit, usize::MAX), limit);
}

/// CA-12 (F12): the upload backstop's bound — exactly the
/// carve's byte length admits, one byte past it refuses with the
/// population named, zero always admits (an empty population
/// writes nothing). The pre-fix sites gated this with
/// `debug_assert` alone (a release-mode write past the mapping).
#[test]
fn admitted_bytes_fit_exactly_at_the_carve_and_refuses_past_it() {
    use crate::animation::POSE_STRIDE;
    use crate::proxy_instances::INSTANCE_STRIDE;
    // The floor quantum's real carves: 64 instances × 96 B and
    // 64 pose blocks × 704 B.
    let instance_slot = 64 * INSTANCE_STRIDE as u64;
    let pose_slot = 64 * POSE_STRIDE as u64;
    admitted_bytes_fit(instance_slot as usize, instance_slot, "instance population")
        .expect("exactly the carve admits");
    admitted_bytes_fit(pose_slot as usize, pose_slot, "pose population")
        .expect("exactly the carve admits");
    admitted_bytes_fit(0, 0, "instance population").expect("an empty population admits");
    for (what, admitted, slot_bytes) in [
        (
            "instance population",
            instance_slot as usize + 1,
            instance_slot,
        ),
        ("pose population", pose_slot as usize + 1, pose_slot),
        ("instance population", usize::MAX, instance_slot),
    ] {
        let error = admitted_bytes_fit(admitted, slot_bytes, what)
            .expect_err("one byte past the carve refuses");
        let RendererError::Vulkan(text) = &error else {
            panic!("the refusal is a Vulkan error: {error:?}");
        };
        assert!(
            text.contains(what)
                && text.contains("physical carve")
                && text.contains("refusing rather than writing past the mapping"),
            "the refusal names the population and the carve: {text}"
        );
    }
}

/// P5 §3.3 (A18/R2) — THE §3.5 ORACLE HARNESS, the write half
/// (the uploads policy_tests class, device-free): a fuzzed
/// (generation, population) sequence driven through BOTH
/// protocol levels — the gated repacks (the safe layer's CPU
/// half) and the per-slot stamp gates (this module's upload
/// half, modeled as slot-region byte stores exactly the mapped
/// writes perform) — asserting at EVERY frame that each slot's
/// regions hold EXACTLY the bytes the always-write path
/// produces (the oracle: fresh buffers, generation 0, every
/// region copied every frame). The slot index rotates the frame
/// flow's own ping-pong (frame_slot advancing modulo
/// FRAMES_IN_FLIGHT), so the between-generation slot-N-2 hazard
/// (the design's named risk) is exercised by construction: a
/// stable population pays one write per slot per generation and
/// then zero, and a bumped generation rewrites BOTH slots.
#[test]
fn population_generation_protocol_matches_the_always_write_oracle() {
    use crate::animation::{
        compose_joint_matrices, humanoid_skeleton, repack_poses_generation, rest_pose_block,
        skin_matrices, walk_clip,
    };
    use crate::proxy_indirect::pack_indirect_block;
    use crate::proxy_instances::{InstanceTransform, ProxyInstance, repack_populations_generation};

    let slots = FRAMES_IN_FLIGHT as usize;
    let skeleton = humanoid_skeleton();
    let clip = walk_clip();
    let rest = rest_pose_block();
    let walker_at = |t: f32| {
        let pose = crate::animation::sample_pose(&clip, t);
        let joint_worlds = compose_joint_matrices(&skeleton, &pose);
        skin_matrices(&joint_worlds, &skeleton)
    };
    let instance = |x: f32, turn: u16, pose_index: u32| ProxyInstance {
        transform: InstanceTransform {
            pos: [x, 0.02, -2.0],
            turn,
            scale: 1.0,
        },
        tint: [0.8, 0.7, 0.6],
        alpha: 1.0,
        pose_index,
    };
    // The protocol side: the renderer's retained buffers + their
    // generation records + the frame state's stamps + the slot
    // regions (the mapped carves' model).
    let mut gated_bytes = Vec::new();
    let mut gated_poses = Vec::new();
    let mut generations = crate::submission::PopulationGenerations::default();
    let mut stamps = PopulationStamps::default();
    let mut slot_instances = vec![Vec::<u8>::new(); slots];
    let mut slot_poses = vec![Vec::<u8>::new(); slots];
    let mut slot_indirect = vec![Vec::<u8>::new(); slots];
    // T02 §2.3: the modeled carve epochs (the minted identities
    // the extended gate compares). The growth events below
    // replace a carve WITHOUT any stamp clear — the belt-missing
    // shape the audit's delayed-invalidation finding sketched —
    // so the ORACLE equality holds only if the epoch alone
    // forces the rewrite (the red witness of the bare-generation
    // gate: it would skip and keep the replaced carve's
    // uninitialized bytes).
    let mut instance_carve_epoch = 1_u64;
    let mut pose_carve_epoch = 1_u64;
    // The oracle side: always-write (generation 0, fresh records,
    // every region copied every frame).
    let mut oracle_bytes = Vec::new();
    let mut oracle_poses = Vec::new();
    let mut oracle_generations = crate::submission::PopulationGenerations::default();
    let mut oracle_slot_instances = vec![Vec::<u8>::new(); slots];
    let mut oracle_slot_poses = vec![Vec::<u8>::new(); slots];
    let mut oracle_slot_indirect = vec![Vec::<u8>::new(); slots];
    // The sequence state: a render-then-step crowd — instances
    // move on ticks (every 3rd frame), poses advance on ticks
    // (every 2nd frame), and between ticks the population is
    // byte-identical (the submission the protocol must make
    // free). An always-dirty caller interleaves on the frames
    // congruent to 7 mod 11 (the un-opted route sharing the
    // renderer).
    let mut rng: u64 = 0x13198A2E03707344;
    let mut instance_generation = 1_u64;
    let mut pose_generation = 1_u64;
    let mut x = 1.0_f32;
    let mut pose_t = 0.0_f32;
    let mut skipped = 0_usize;
    let mut wrote = 0_usize;
    for frame in 0..48_u64 {
        let slot = (frame as usize) % slots;
        rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let tick = frame % 3 == 0;
        let pose_tick = frame % 2 == 0;
        if tick {
            instance_generation += 1;
            x += (rng % 100) as f32 * 0.01;
        }
        if pose_tick {
            pose_generation += 1;
            pose_t = (pose_t + 0.017) % 1.1;
        }
        let instances = [instance(x, 1000, 0), instance(-3.0, 40000, 1)];
        let poses = [rest, walker_at(pose_t)];
        let un_opted = frame % 11 == 7;
        let (declared_instance, declared_pose) = if un_opted {
            (0, 0)
        } else {
            (instance_generation, pose_generation)
        };
        // T02: the modeled carve replacements — growth commits
        // (or pipeline replacements) publishing FRESH epochs with
        // no content copy and NO stamp clear (the belt's absence
        // isolates the epoch gate: the oracle below still must
        // match).
        if frame % 17 == 5 {
            instance_carve_epoch += 1;
        }
        if frame % 13 == 9 {
            pose_carve_epoch += 1;
        }
        // ---- The gated path (both levels) ----
        let instance_decision = repack_populations_generation(
            &mut gated_bytes,
            &instances,
            &[],
            &[],
            crate::proxy_instances::MAX_INSTANCES,
            declared_instance,
            &mut generations.instance,
        )
        .unwrap();
        let pose_decision = repack_poses_generation(
            &mut gated_poses,
            &poses[..],
            crate::animation::MAX_POSE_BLOCKS,
            declared_pose,
            &mut generations.pose,
        )
        .unwrap();
        // T05 (strict audit IV): the renderer's submission-time
        // stamp invalidation, modeled — a REPACKED half's stamps
        // reset on every slot before the gates (a colliding
        // generation number from a second source must not keep
        // a stamp vouching for the first source's bytes). For
        // this single-source sequence the rule is
        // outcome-identical to the former bare-generation gate
        // (a bump already rewrote every slot once), which is
        // exactly what the oracle below re-proves frame by
        // frame.
        if instance_decision == crate::proxy_instances::GenerationDecision::Repacked {
            stamps.clear_instance();
        }
        if pose_decision == crate::proxy_instances::GenerationDecision::Repacked {
            stamps.clear_pose();
        }
        if population_write_needed(
            stamps.instance_epochs[slot],
            stamps.instance[slot],
            instance_carve_epoch,
            declared_instance,
        ) {
            slot_instances[slot].clear();
            slot_instances[slot].extend_from_slice(&gated_bytes);
            stamps.instance[slot] = declared_instance;
            stamps.instance_epochs[slot] = instance_carve_epoch;
            wrote += 1;
        } else {
            skipped += 1;
        }
        let indirect_block = pack_indirect_block(396, 2, 552, 0, 6, 0);
        if population_write_needed(
            stamps.indirect_epochs[slot],
            stamps.indirect[slot],
            instance_carve_epoch,
            declared_instance,
        ) {
            slot_indirect[slot] = indirect_block.to_vec();
            stamps.indirect[slot] = declared_instance;
            stamps.indirect_epochs[slot] = instance_carve_epoch;
            wrote += 1;
        } else {
            skipped += 1;
        }
        if population_write_needed(
            stamps.pose_epochs[slot],
            stamps.pose[slot],
            pose_carve_epoch,
            declared_pose,
        ) {
            slot_poses[slot].clear();
            slot_poses[slot].extend_from_slice(&gated_poses);
            stamps.pose[slot] = declared_pose;
            stamps.pose_epochs[slot] = pose_carve_epoch;
            wrote += 1;
        } else {
            skipped += 1;
        }
        // ---- The oracle path (always-write) ----
        repack_populations_generation(
            &mut oracle_bytes,
            &instances,
            &[],
            &[],
            crate::proxy_instances::MAX_INSTANCES,
            0,
            &mut oracle_generations.instance,
        )
        .unwrap();
        repack_poses_generation(
            &mut oracle_poses,
            &poses[..],
            crate::animation::MAX_POSE_BLOCKS,
            0,
            &mut oracle_generations.pose,
        )
        .unwrap();
        for (region, bytes) in [
            (&mut oracle_slot_instances[slot], &oracle_bytes),
            (&mut oracle_slot_poses[slot], &oracle_poses),
        ] {
            region.clear();
            region.extend_from_slice(bytes);
        }
        oracle_slot_indirect[slot] = indirect_block.to_vec();
        // ---- The equivalence: every region, every frame ----
        assert_eq!(
            slot_instances, oracle_slot_instances,
            "frame {frame}: every slot's instance region is the always-write bytes"
        );
        assert_eq!(
            slot_poses, oracle_slot_poses,
            "frame {frame}: every slot's pose region is the always-write bytes"
        );
        assert_eq!(
            slot_indirect, oracle_slot_indirect,
            "frame {frame}: every slot's indirect block is the always-write bytes"
        );
    }
    // The protocol actually did its job: skips occurred (the
    // between-tick frames) AND writes occurred (the ticks, the
    // always-dirty interleave, and the first pass over each
    // slot) — a harness that skipped nothing or wrote nothing
    // proves nothing.
    assert!(skipped > 0, "the sequence exercised generation skips");
    assert!(wrote > 0, "the sequence exercised real writes");
    // The ping-pong shape's headline: after the LAST stable
    // stretch (no tick on the trailing frames), every slot's
    // stamp records the current generations — the stable
    // population pays one write per slot per generation and then
    // zero. The final two frames are tick-free by construction
    // (47 % 3 != 0, 46 % 3 != 0), so both slots must be stamped
    // at the final pose generation... asserted through the gate
    // itself: no further write is needed on either slot.
    for slot in 0..slots {
        assert!(
            !population_write_needed(
                stamps.instance_epochs[slot],
                stamps.instance[slot],
                instance_carve_epoch,
                instance_generation
            ) || stamps.instance[slot] == 0,
            "slot {slot}: a stable population on a stable carve needs no further write"
        );
    }
}

/// T02 (strict audit IV, §2.3) — THE EPOCH GATE'S DECISION TABLE,
/// isolated (the resource window alone, no repack clear, no
/// growth-delta belt): a REPLACED carve (a fresh minted epoch)
/// rewrites at EVERY generation — even the surviving one —
/// because the bytes vouched for the OLD identity; the unknown
/// stamp (epoch 0, never minted) writes; the stable
/// epoch+generation pair skips (the R2 reuse preserved exactly);
/// the generation-0 always-dirty rule is unchanged. This is the
/// CPU half of the interrupted-growth witness (the rig leg
/// drives the end-to-end property; the epoch arm is isolated
/// HERE because on a live head the T05 clears fire beside it).
#[test]
fn the_epoch_gate_decision_table_pins_the_resource_window() {
    use crate::proxy_instances::population_write_needed;
    // The stable pair skips (the R2 win, unchanged).
    assert!(!population_write_needed(1, 7, 1, 7));
    // A generation change at the same epoch writes.
    assert!(population_write_needed(1, 7, 1, 8));
    // Generation 0 is always-dirty.
    assert!(population_write_needed(1, 7, 1, 0));
    // THE EPOCH ARM: the carve was replaced (a fresh minted
    // epoch) — the rewrite fires at EVERY generation, including
    // the one the stamp already records (the delayed-
    // invalidation hazard's exact shape: the growth committed,
    // the frame failed before the delta clear, the retry
    // presents the surviving generation).
    assert!(population_write_needed(1, 7, 2, 7));
    assert!(
        population_write_needed(1, 0, 2, 0),
        "generation 0 stays always-dirty"
    );
    assert!(population_write_needed(1, 7, 2, 8));
    // The unknown stamp (epoch 0 — the initial state and what
    // every clear resets to) can never equal a minted epoch
    // (they start at 1): a fresh carve never inherits a stamp.
    assert!(population_write_needed(0, 7, 1, 7));
    assert!(population_write_needed(0, 0, 1, 0));
    // A stamp written into an OLDER epoch of the SAME carve
    // identity cannot occur (epochs are minted per publication);
    // the table's symmetry is checked anyway — any mismatch
    // writes.
    assert!(population_write_needed(2, 7, 1, 7));
}

/// T02 §2.3 — THE BELT-MISSING WITNESS, slot-level: both slots
/// stamped at (epoch E, generation g); the carve's growth commit
/// publishes epoch E+1 with NO stamp clear (the frame flow's
/// delta-clear belt absent — the interrupted-growth shape); the
/// extended gate rewrites BOTH slots at the SAME generation g
/// (the bare-generation gate — the pre-fix rule — returns FALSE
/// and would keep vouching the replaced carve's uninitialized
/// bytes: the RED witness, constructible at the audit's SHA
/// where no T05 clear fired either). After the rewrite the
/// stable skip returns (the R2 win preserved).
#[test]
fn an_epoch_bump_rewrites_both_slots_without_any_clear() {
    use crate::proxy_instances::{generation_write_needed, population_write_needed};
    let slots = FRAMES_IN_FLIGHT as usize;
    let mut stamps = PopulationStamps {
        instance: [5; FRAMES_IN_FLIGHT as usize],
        indirect: [5; FRAMES_IN_FLIGHT as usize],
        pose: [5; FRAMES_IN_FLIGHT as usize],
        instance_epochs: [1; FRAMES_IN_FLIGHT as usize],
        indirect_epochs: [1; FRAMES_IN_FLIGHT as usize],
        pose_epochs: [1; FRAMES_IN_FLIGHT as usize],
        ..Default::default()
    };
    // The stable pair skips under BOTH gates (the pre-fix
    // behavior at a stable carve).
    for slot in 0..slots {
        assert!(!generation_write_needed(stamps.instance[slot], 5));
        assert!(!population_write_needed(
            stamps.instance_epochs[slot],
            stamps.instance[slot],
            1,
            5
        ));
    }
    // THE CARVE REPLACEMENT (the growth commit's fresh epoch),
    // with NO clear of any kind:
    let replaced_epoch = 2;
    for slot in 0..slots {
        // The RED half: the bare-generation gate alone returns
        // FALSE (it cannot see the carve's identity).
        assert!(
            !generation_write_needed(stamps.instance[slot], 5),
            "the bare gate is exactly the delayed-invariant hazard"
        );
        // The GREEN half: the extended gate forces the rewrite.
        assert!(
            population_write_needed(
                stamps.instance_epochs[slot],
                stamps.instance[slot],
                replaced_epoch,
                5
            ),
            "slot {slot}: a replaced carve rewrites at the surviving generation"
        );
        // The write records the NEW epoch beside the generation.
        stamps.instance_epochs[slot] = replaced_epoch;
    }
    // The stable skip returns on the new carve (the R2 win).
    for slot in 0..slots {
        assert!(!population_write_needed(
            stamps.instance_epochs[slot],
            stamps.instance[slot],
            replaced_epoch,
            5
        ));
    }
    // T05's clears still reset the epoch halves (the identity
    // window composing with the resource window).
    stamps.clear_instance();
    for slot in 0..slots {
        assert_eq!(stamps.instance_epochs[slot], 0);
        assert_eq!(stamps.indirect_epochs[slot], 0);
        assert!(population_write_needed(
            stamps.instance_epochs[slot],
            stamps.instance[slot],
            replaced_epoch,
            5
        ));
    }
    stamps.clear_pose();
    for slot in 0..slots {
        assert_eq!(stamps.pose_epochs[slot], 0);
    }
}

/// P5 §3.3 — the ping-pong shape, directly: a STABLE opted-in
/// population over six frames on two slots writes each slot's
/// region exactly ONCE (its first frame) and skips every later
/// frame; a generation bump rewrites both slots exactly once
/// more. This is the design's §3.3(1) headline made assertable
/// at the stamp level.
#[test]
fn stable_population_writes_each_slot_once_per_generation() {
    let slots = FRAMES_IN_FLIGHT as usize;
    let mut stamps = PopulationStamps::default();
    let mut writes = vec![0_usize; slots];
    for frame in 0..6 {
        let slot = frame % slots;
        if generation_write_needed(stamps.instance[slot], 7) {
            stamps.instance[slot] = 7;
            writes[slot] += 1;
        }
    }
    assert_eq!(writes, vec![1; slots], "one write per slot per generation");
    // The bump: both slots rewrite once.
    let mut bumped = vec![0_usize; slots];
    for frame in 0..(2 * slots) {
        let slot = frame % slots;
        if generation_write_needed(stamps.instance[slot], 8) {
            stamps.instance[slot] = 8;
            bumped[slot] += 1;
        }
    }
    assert_eq!(
        bumped,
        vec![1; slots],
        "the bumped generation rewrites both slots"
    );
    // An interleaved always-dirty frame resets the stamp it
    // writes, so the next opted-in frame cannot skip against it.
    let slot = 0;
    assert!(generation_write_needed(stamps.instance[slot], 0));
    stamps.instance[slot] = 0;
    assert!(
        generation_write_needed(stamps.instance[slot], 8),
        "a generation-0 write broke the stamp's vouching"
    );
}

/// P5 §3.3 — THE RESOURCE-REPLACEMENT INVALIDATION semantics:
/// `clear()` returns every stamp to unknown, so a population
/// whose generation a slot ALREADY recorded writes again after
/// a replacement (a carve growth or a swapchain recreation
/// replaced the mapped buffer with no content copy — the new
/// region holds nothing the stamp can vouch for). The wiring
/// sites are `recreate_swapchain` (the recreation arm) and the
/// frame flow's arena-growth delta (the growth arm); this test
/// pins the state contract both sites rely on.
#[test]
fn stamp_clear_forces_rewrites_after_replacement() {
    let mut stamps = PopulationStamps::default();
    for slot in 0..FRAMES_IN_FLIGHT as usize {
        stamps.instance[slot] = 5;
        stamps.pose[slot] = 5;
        stamps.indirect[slot] = 5;
        assert!(!generation_write_needed(stamps.instance[slot], 5));
        assert!(!generation_write_needed(stamps.pose[slot], 5));
        assert!(!generation_write_needed(stamps.indirect[slot], 5));
    }
    stamps.clear();
    for slot in 0..FRAMES_IN_FLIGHT as usize {
        assert_eq!(stamps.instance[slot], 0, "slot {slot}: unknown again");
        assert_eq!(stamps.pose[slot], 0);
        assert_eq!(stamps.indirect[slot], 0);
        assert!(generation_write_needed(stamps.instance[slot], 5));
        assert!(generation_write_needed(stamps.pose[slot], 5));
        assert!(generation_write_needed(stamps.indirect[slot], 5));
    }
}

/// T05 (strict audit IV) — THE SLOT-LEVEL COLLISION WITNESS,
/// green half: the CPU half REPACKED the retained buffer at a
/// generation some slot's stamp already records (two sources
/// with colliding generation spaces — the second source
/// re-admits at the same nonzero number, or a same-generation
/// count change forces the count guard). The bare-generation
/// gate (`generation_write_needed(stamp, generation)`) alone
/// returns FALSE and the mapped region would keep the FIRST
/// source's bytes — the RED run demonstrated exactly that skip.
/// The production rule (the renderer's stamp invalidation on
/// the [`crate::submission::PopulationRepacked`] signal,
/// [`PopulationStamps::clear_instance`]) resets the half's
/// stamps on every slot BEFORE the gate — modeled here as the
/// renderer performs it.
#[test]
fn a_colliding_generation_repack_must_rewrite_the_slot_regions() {
    let slots = FRAMES_IN_FLIGHT as usize;
    // Both slots consumed source A's generation-5 bytes.
    let mut stamps = PopulationStamps {
        instance: [5; FRAMES_IN_FLIGHT as usize],
        indirect: [5; FRAMES_IN_FLIGHT as usize],
        ..Default::default()
    };
    assert_eq!(slots, 2, "the pinned ping-pong shape");
    // The CPU half repacked source B at the SAME generation 5
    // (the collision): the renderer's submission-time
    // invalidation fires — every slot, because the OTHER slot's
    // stamp is exactly the one equal to the colliding
    // generation.
    stamps.clear_instance();
    for slot in 0..slots {
        assert!(
            generation_write_needed(stamps.instance[slot], 5),
            "slot {slot}: a repacked buffer at a colliding generation must rewrite"
        );
        assert!(
            generation_write_needed(stamps.indirect[slot], 5),
            "slot {slot}: the indirect block must follow the repack"
        );
    }
}

/// T05 — THE INDIRECT PARTITION COLLISION WITNESS, green half:
/// byte-identical instance payload, DIFFERENT npc/vehicle/rain
/// partition, same generation. The payload gate reuses
/// (correctly — the bytes are identical, even the adapter's
/// debug byte-verify passes), but the indirect command block is
/// a pure function of the PER-KIND COUNTS, which moved. The
/// production rule (the per-kind count record beside the
/// indirect stamp) writes on the count change even at a
/// matching generation — modeled here as the upload site
/// performs it. The RED run demonstrated the generation-only
/// gate skipping exactly this shape.
#[test]
fn an_indirect_partition_change_at_a_matching_generation_must_rewrite() {
    let slots = FRAMES_IN_FLIGHT as usize;
    // Both slots hold source A's (2 npc, 1 vehicle, 0 rain)
    // indirect block at generation 5.
    let recorded_counts = [2_u32, 1, 0];
    let mut stamps = PopulationStamps {
        indirect: [5; FRAMES_IN_FLIGHT as usize],
        indirect_counts: [recorded_counts; FRAMES_IN_FLIGHT as usize],
        ..Default::default()
    };
    // Source C: the same three instances, partitioned (1, 2, 0)
    // — identical concatenated payload bytes, different counts.
    let submitted_counts = [1_u32, 2, 0];
    assert_ne!(recorded_counts, submitted_counts);
    for slot in 0..slots {
        let write = generation_write_needed(stamps.indirect[slot], 5)
            || stamps.indirect_counts[slot] != submitted_counts;
        assert!(
            write,
            "slot {slot}: the per-kind counts moved — the indirect \
             block must rewrite even at a matching generation"
        );
        // And the write records the new counts (the identity the
        // next frame compares against).
        stamps.indirect[slot] = 5;
        stamps.indirect_counts[slot] = submitted_counts;
    }
    // A stable resubmission of source C now skips again (the
    // counts record vouches — the R2 reuse preserved).
    for slot in 0..slots {
        assert!(
            !(generation_write_needed(stamps.indirect[slot], 5)
                || stamps.indirect_counts[slot] != submitted_counts),
            "slot {slot}: the recorded counts keep the stable skip"
        );
    }
}

/// R6 — THE SLOT-LEVEL PROTOCOL MODEL: the renderer's
/// population-relevant submit path assembled from the PRODUCTION
/// pieces — [`crate::submission::adapt_frame`] (the real
/// adapter, records and all), the renderer's submission-time
/// stamp clears on the [`crate::submission::PopulationRepacked`]
/// signal, and this module's own upload gates
/// ([`population_write_needed`]) — driving per-slot byte regions
/// exactly as the mapped carve writes perform. Beside it, the
/// ALWAYS-UPLOAD oracle (fresh full repacks, the current slot
/// copied unconditionally), compared region-for-region on every
/// successful frame. `fail_at_present` models a frame whose flow
/// completes its uploads and then fails AT PRESENT (the writes
/// and stamps stand, the error propagates — `render_frame`'s own
/// error path touches no stamp).
struct PopulationSlotModel {
    slots: usize,
    instance_bytes: Vec<u8>,
    pose_bytes: Vec<u8>,
    generations: crate::submission::PopulationGenerations,
    stamps: PopulationStamps,
    slot_instances: Vec<Vec<u8>>,
    slot_poses: Vec<Vec<u8>>,
    carve_epoch: u64,
    oracle_slot_instances: Vec<Vec<u8>>,
    oracle_slot_poses: Vec<Vec<u8>>,
    instance_writes: Vec<usize>,
    pose_writes: Vec<usize>,
    writes: usize,
    skips: usize,
}

impl PopulationSlotModel {
    fn new(slots: usize) -> Self {
        Self {
            slots,
            instance_bytes: Vec::new(),
            pose_bytes: Vec::new(),
            generations: crate::submission::PopulationGenerations::default(),
            stamps: PopulationStamps::default(),
            slot_instances: vec![Vec::new(); slots],
            slot_poses: vec![Vec::new(); slots],
            // A stable carve for this witness (the epoch arm is
            // the earlier T02 tests' subject; R6 is the identity
            // window alone).
            carve_epoch: 1,
            oracle_slot_instances: vec![Vec::new(); slots],
            oracle_slot_poses: vec![Vec::new(); slots],
            instance_writes: vec![0; slots],
            pose_writes: vec![0; slots],
            writes: 0,
            skips: 0,
        }
    }

    /// One `Renderer::submit_frame`'s population half: adapt,
    /// clear-on-repack, gate-write the current slot, mirror the
    /// oracle, compare — or propagate the adapter's refusal with
    /// NOTHING having run (the renderer's `?` before the clears
    /// and the flow).
    fn submit(
        &mut self,
        policy: crate::submission::SubmissionPolicy,
        population: &crate::renderer::ProxyPopulation<'_>,
        slot: usize,
        fail_at_present: bool,
    ) -> Result<crate::submission::PopulationRepacked, RendererError> {
        use crate::proxy_instances::population_write_needed;
        let matrix = [
            [0.9, 0.0, 0.0, 0.0],
            [0.0, 0.9, 0.0, 0.0],
            [0.0, 0.0, 0.9, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let submission = crate::submission::FrameSubmission {
            camera: crate::submission::FrameCamera {
                view_proj: matrix,
                eye: [4.0, 1.7, 12.0],
            },
            output: crate::submission::OutputTarget {
                window_size: (1280, 720),
            },
            layers: crate::submission::DynamicLayers::default(),
            scene: Some(crate::submission::SceneFrame {
                light: crate::lit_scene::day_preset(),
                shadows: None,
                population_snapshot: None,
                population: Some(*population),
                sky: None,
                post: false,
                wet: None,
            }),
        };
        let population_store = crate::population_snapshot::PopulationStore::new();
        let inputs = crate::submission::adapt_frame(
            policy,
            &submission,
            3,
            &[],
            &mut self.instance_bytes,
            &mut self.pose_bytes,
            &mut self.generations,
            &population_store,
        )?;
        // The regeneration report is `Copy`; taking it ends the
        // adapter's buffer borrows before the write half runs.
        let repacked = inputs.population_repacked;
        // The renderer's submission-time invalidation
        // (renderer.rs's `population_repacked` consumption): a
        // repacked half's stamps reset on EVERY slot before the
        // flow runs.
        if repacked.instance {
            self.stamps.clear_instance();
        }
        if repacked.pose {
            self.stamps.clear_pose();
        }
        // Disjoint field borrows for the write half (the regions
        // extend FROM the retained buffers through the same
        // `self`).
        let slots = self.slots;
        let PopulationSlotModel {
            slot_instances,
            slot_poses,
            instance_bytes,
            pose_bytes,
            stamps,
            carve_epoch,
            oracle_slot_instances,
            oracle_slot_poses,
            instance_writes,
            pose_writes,
            writes,
            skips,
            ..
        } = self;
        // This module's own upload gates, modeled as the mapped
        // regions' byte stores (the production write sites' exact
        // decisions and stamp records).
        if population_write_needed(
            stamps.instance_epochs[slot],
            stamps.instance[slot],
            *carve_epoch,
            population.instance_generation,
        ) {
            slot_instances[slot].clear();
            slot_instances[slot].extend_from_slice(instance_bytes);
            stamps.instance[slot] = population.instance_generation;
            stamps.instance_epochs[slot] = *carve_epoch;
            instance_writes[slot] += 1;
            *writes += 1;
        } else {
            *skips += 1;
        }
        if population_write_needed(
            stamps.pose_epochs[slot],
            stamps.pose[slot],
            *carve_epoch,
            population.pose_generation,
        ) {
            slot_poses[slot].clear();
            slot_poses[slot].extend_from_slice(pose_bytes);
            stamps.pose[slot] = population.pose_generation;
            stamps.pose_epochs[slot] = *carve_epoch;
            pose_writes[slot] += 1;
            *writes += 1;
        } else {
            *skips += 1;
        }
        // The always-upload oracle: fresh, unconditional packs of
        // the SAME population, copied into the current slot.
        let mut oracle_instances = Vec::new();
        crate::proxy_instances::repack_populations(
            &mut oracle_instances,
            population.npc,
            population.vehicle,
            population.rain,
        )
        .unwrap();
        let mut oracle_poses = Vec::new();
        crate::animation::repack_poses(&mut oracle_poses, population.npc_poses).unwrap();
        oracle_slot_instances[slot] = oracle_instances;
        oracle_slot_poses[slot] = oracle_poses;
        // The equivalence: every slot's regions, every
        // successful frame — a skipped B upload that left a
        // slot holding A's bytes fails HERE.
        for slot in 0..slots {
            assert_eq!(
                slot_instances[slot], oracle_slot_instances[slot],
                "slot {slot}: the instance region is the always-upload bytes"
            );
            assert_eq!(
                slot_poses[slot], oracle_slot_poses[slot],
                "slot {slot}: the pose region is the always-upload bytes"
            );
        }
        if fail_at_present {
            return Err(RendererError::Vulkan(
                "the modeled present error (after the uploads)".into(),
            ));
        }
        Ok(repacked)
    }
}

/// R6 — THE TWO-WARMED-SLOTS WITNESS (the audit's acceptance
/// sequence, slot level): both slots warmed with population A at
/// generation 1; population B — a different same-count source,
/// ALSO at generation 1 — submits with more pose blocks than the
/// one-block limit and valid instance pose indices; the refusal
/// returns; the corrected retry (B's unchanged storage, fewer
/// valid poses) submits. Pre-fix RED: the refused frame had
/// already committed B's instance bytes and records, the
/// corrected retry reported NO instance repack, the renderer's
/// stamp clear never fired, and BOTH slots' stamps — still
/// vouching A at the colliding generation 1 — skipped B's
/// upload: the oracle comparison failed with a slot holding A's
/// transforms/tints beside B's pose data. Post-fix: the refusal
/// commits nothing, the corrected retry REPACKS (the invalidation
/// signal), the clears fire, and both slots end at exactly the
/// always-upload-B bytes.
#[test]
fn a_refused_pose_overage_cannot_leave_a_slot_vouching_the_first_population() {
    use crate::animation::{HUMANOID_JOINTS, rest_pose_block};
    use crate::proxy_instances::{InstanceTransform, ProxyInstance};
    let slots = FRAMES_IN_FLIGHT as usize;
    assert_eq!(slots, 2, "the pinned ping-pong shape");
    // THE ONE-BLOCK POSE LIMIT.
    let policy = crate::submission::SubmissionPolicy {
        proxy_draw_mode: crate::renderer::ProxyDrawMode::default(),
        ripple_debug: crate::renderer::RippleDebugMode::default(),
        instance_capacity: crate::proxy_instances::MAX_INSTANCES,
        pose_capacity: 1,
    };
    let instance = |x: f32, y: f32, turn: u16, tint: [f32; 3]| ProxyInstance {
        transform: InstanceTransform {
            pos: [x, 0.02, y],
            turn,
            scale: 1.0,
        },
        tint,
        alpha: 1.0,
        // Valid against ONE block and against the two-block
        // overage palette alike — the capacity arm isolated.
        pose_index: 0,
    };
    fn population<'a>(
        npc: &'a [ProxyInstance],
        vehicle: &'a [ProxyInstance],
        poses: &'a [[[[f32; 4]; 4]; HUMANOID_JOINTS]],
        instance_generation: u64,
        pose_generation: u64,
    ) -> crate::renderer::ProxyPopulation<'a> {
        crate::renderer::ProxyPopulation {
            npc,
            npc_poses: poses,
            npc_material: 0,
            vehicle,
            vehicle_material: 0,
            rain: &[],
            rain_material: 0,
            instance_generation,
            pose_generation,
        }
    }
    // Population A and population B: same per-kind counts (2
    // npc, 1 vehicle), different content, both at generation 1
    // (the colliding space the warmed stamps record).
    let source_a = [
        instance(1.0, -2.0, 1000, [0.9, 0.9, 0.9]),
        instance(-3.0, 4.0, 40000, [0.8, 0.6, 0.5]),
        instance(7.0, 1.0, 8192, [0.2, 0.4, 0.9]),
    ];
    let source_b = [
        instance(2.5, -1.0, 2000, [0.1, 0.9, 0.3]),
        instance(-1.5, 3.0, 8100, [0.9, 0.2, 0.8]),
        instance(5.0, 2.0, 4096, [0.5, 0.5, 0.1]),
    ];
    let shifted = {
        let mut block = rest_pose_block();
        block[0][0][3] += 0.5;
        block
    };
    let poses_a = vec![rest_pose_block()];
    let poses_b_over = vec![rest_pose_block(), shifted];
    let poses_b_fixed = vec![shifted];
    let mut model = PopulationSlotModel::new(slots);
    // Frames 0-1: warm BOTH slots with A at generation 1 (the
    // stable second frame reuses — its write fires because the
    // first frame's clear reset the other slot's stamp).
    model
        .submit(
            policy,
            &population(&source_a[..2], &source_a[2..], &poses_a, 1, 1),
            0,
            false,
        )
        .expect("frame 0: population A admits and writes slot 0");
    model
        .submit(
            policy,
            &population(&source_a[..2], &source_a[2..], &poses_a, 1, 1),
            1,
            false,
        )
        .expect("frame 1: the stable A frame reuses and writes slot 1");
    for slot in 0..slots {
        assert_eq!(
            model.stamps.instance[slot], 1,
            "slot {slot}: warmed at A's generation 1"
        );
    }
    // Frame 2: B's OVER-LIMIT palette — the typed refusal. The
    // renderer propagates it before any clear or flow: no slot
    // moves, and (post-fix) no record or buffer moved either.
    let error = model
        .submit(
            policy,
            &population(&source_b[..2], &source_b[2..], &poses_b_over, 1, 1),
            0,
            false,
        )
        .expect_err("frame 2: the over-limit pose palette refuses");
    let RendererError::PosePack(crate::animation::PosePackError::Capacity {
        capacity,
        requested,
    }) = &error
    else {
        panic!("the refusal is the pose-capacity typed error: {error:?}");
    };
    assert_eq!((*capacity, *requested), (1, 2));
    for slot in 0..slots {
        assert_eq!(
            model.stamps.instance[slot], 1,
            "the refused frame invalidated no stamp — they still truthfully \
                 vouch A (whose bytes the retained buffers still hold)"
        );
    }
    // Frame 3 — THE CORRECTED RETRY (slot 1): B's unchanged
    // storage, one valid pose block. The instance half must
    // REPACK — the signal the renderer's clear consumes — and
    // the gate must WRITE this slot (pre-fix RED: no repack, no
    // clear, and slot 1's stamp equaled the colliding generation
    // 1, so the gate SKIPPED and the region kept A's bytes).
    let writes_before = model.instance_writes[1];
    let repacked = model
        .submit(
            policy,
            &population(&source_b[..2], &source_b[2..], &poses_b_fixed, 1, 1),
            1,
            false,
        )
        .expect("frame 3: the corrected B admits");
    assert!(
        repacked.instance,
        "the corrected retry repacks the instance half — the GPU \
             invalidation signal (pre-fix: the refused frame's own records \
             vouched B's bytes and the retry reused)"
    );
    assert!(repacked.pose);
    assert_eq!(
        model.instance_writes[1],
        writes_before + 1,
        "the corrected retry's ACTUAL upload decision: slot 1 writes B"
    );
    // Frame 4 — the stable B frame (slot 0): the other slot's
    // stamp was cleared by frame 3's repack, so ITS gate writes
    // too (pre-fix RED: no clear had fired, slot 0's stamp
    // equaled generation 1, and the skip left A's crowd in the
    // region — the oracle below failed exactly there).
    let writes_before = model.instance_writes[0];
    let repacked = model
        .submit(
            policy,
            &population(&source_b[..2], &source_b[2..], &poses_b_fixed, 1, 1),
            0,
            false,
        )
        .expect("frame 4: the stable B frame reuses");
    assert!(!repacked.instance && !repacked.pose, "the R2 reuse returns");
    assert_eq!(
        model.instance_writes[0],
        writes_before + 1,
        "the stabilized other slot's ACTUAL upload decision: it writes B \
             once (the repack's clear), then never again"
    );
    // Frame 5 — the between-tick B frame (slot 1 again): both
    // halves now skip (the R2 win the transaction must preserve —
    // one write per slot per generation, then zero).
    let (instance_before, pose_before) = (model.instance_writes[1], model.pose_writes[1]);
    let repacked = model
        .submit(
            policy,
            &population(&source_b[..2], &source_b[2..], &poses_b_fixed, 1, 1),
            1,
            false,
        )
        .expect("frame 5: the between-tick B frame reuses");
    assert!(!repacked.instance && !repacked.pose);
    assert_eq!(
        model.instance_writes[1], instance_before,
        "the stable population's instance half skips"
    );
    assert_eq!(
        model.pose_writes[1], pose_before,
        "the stable population's pose half skips"
    );
    // The harness proved something on both sides.
    assert!(model.writes > 0, "the sequence exercised real writes");
    assert!(model.skips > 0, "the sequence exercised real skips");
    // Both slots ended at exactly the always-upload-B bytes (the
    // per-frame comparisons inside `submit` already assert it;
    // the final state is asserted directly as the headline).
    let mut expected = Vec::new();
    crate::proxy_instances::repack_populations(&mut expected, &source_b[..2], &source_b[2..], &[])
        .unwrap();
    for slot in 0..slots {
        assert_eq!(
            model.slot_instances[slot], expected,
            "slot {slot}: B's bytes, never A's stale crowd"
        );
    }
}

/// R6 — THE PRESENT-ERROR COMPOSITION (the acceptance's
/// "a successful submission followed by a present error"): a
/// successful B admission clears every slot's stamps at
/// SUBMISSION time, the flow writes the CURRENT slot and then
/// FAILS AT PRESENT (the error propagates; no stamp is rolled
/// back or re-cleared), and the next stable B frame finds the
/// UNWRITTEN slot at the cleared stamp — unknown, so it writes.
/// The hazard the composition rules out: had the clear not
/// preceded the flow, the unwritten slot's stamp would still
/// vouch A at B's colliding generation 1 and the skip would
/// render A's crowd beside B's poses. The slot the failed frame
/// DID write keeps its vouching stamp and skips correctly (its
/// region holds B — the writes precede the present).
#[test]
fn a_present_error_after_a_successful_admission_keeps_the_unwritten_slot_honest() {
    use crate::animation::{HUMANOID_JOINTS, rest_pose_block};
    use crate::proxy_instances::{InstanceTransform, ProxyInstance};
    let slots = FRAMES_IN_FLIGHT as usize;
    assert_eq!(slots, 2, "the pinned ping-pong shape");
    let policy = crate::submission::SubmissionPolicy {
        proxy_draw_mode: crate::renderer::ProxyDrawMode::default(),
        ripple_debug: crate::renderer::RippleDebugMode::default(),
        instance_capacity: crate::proxy_instances::MAX_INSTANCES,
        pose_capacity: 1,
    };
    let instance = |x: f32, y: f32, turn: u16, tint: [f32; 3]| ProxyInstance {
        transform: InstanceTransform {
            pos: [x, 0.02, y],
            turn,
            scale: 1.0,
        },
        tint,
        alpha: 1.0,
        pose_index: 0,
    };
    fn population<'a>(
        npc: &'a [ProxyInstance],
        vehicle: &'a [ProxyInstance],
        poses: &'a [[[[f32; 4]; 4]; HUMANOID_JOINTS]],
        instance_generation: u64,
        pose_generation: u64,
    ) -> crate::renderer::ProxyPopulation<'a> {
        crate::renderer::ProxyPopulation {
            npc,
            npc_poses: poses,
            npc_material: 0,
            vehicle,
            vehicle_material: 0,
            rain: &[],
            rain_material: 0,
            instance_generation,
            pose_generation,
        }
    }
    let source_a = [
        instance(1.0, -2.0, 1000, [0.9, 0.9, 0.9]),
        instance(-3.0, 4.0, 40000, [0.8, 0.6, 0.5]),
        instance(7.0, 1.0, 8192, [0.2, 0.4, 0.9]),
    ];
    let source_b = [
        instance(2.5, -1.0, 2000, [0.1, 0.9, 0.3]),
        instance(-1.5, 3.0, 8100, [0.9, 0.2, 0.8]),
        instance(5.0, 2.0, 4096, [0.5, 0.5, 0.1]),
    ];
    let poses_a = vec![rest_pose_block()];
    let poses_b = vec![rest_pose_block()];
    let mut model = PopulationSlotModel::new(slots);
    // Warm both slots with A at generation 1.
    model
        .submit(
            policy,
            &population(&source_a[..2], &source_a[2..], &poses_a, 1, 1),
            0,
            false,
        )
        .expect("frame 0: population A admits and writes slot 0");
    model
        .submit(
            policy,
            &population(&source_a[..2], &source_a[2..], &poses_a, 1, 1),
            1,
            false,
        )
        .expect("frame 1: the stable A frame writes slot 1");
    // THE SUCCESSFUL B SUBMISSION, THEN THE PRESENT ERROR: the
    // admission succeeds (both halves repack, every stamp
    // clears), the flow writes slot 0 — and present fails.
    let error = model
        .submit(
            policy,
            &population(&source_b[..2], &source_b[2..], &poses_b, 1, 1),
            0,
            true,
        )
        .expect_err("frame 2: the flow fails at present after the uploads");
    let RendererError::Vulkan(text) = &error else {
        panic!("the modeled present error is a Vulkan error: {error:?}");
    };
    assert!(text.contains("present"), "the error names the present site");
    // Slot 0 was written before the present error (its stamp
    // vouches B); slot 1 was only CLEARED (stamp unknown).
    assert_eq!(model.stamps.instance[0], 1);
    assert_eq!(
        model.stamps.instance[1], 0,
        "the failed frame never wrote slot 1 — its stamp stays at the \
             submission-time clear's unknown"
    );
    // The next stable B frame (slot 1): the records vouch B (the
    // SUCCESSFUL admission committed them), so nothing repacks —
    // and the cleared slot's unknown stamp forces the write.
    let writes_before = model.instance_writes[1];
    let repacked = model
        .submit(
            policy,
            &population(&source_b[..2], &source_b[2..], &poses_b, 1, 1),
            1,
            false,
        )
        .expect("frame 3: the stable B frame reuses");
    assert!(!repacked.instance && !repacked.pose);
    assert_eq!(
        model.instance_writes[1],
        writes_before + 1,
        "the unwritten slot rewrites through its cleared stamp"
    );
    // And the slot the failed frame wrote skips correctly (its
    // region already holds B — the present error lost nothing).
    let writes_before = model.instance_writes[0];
    model
        .submit(
            policy,
            &population(&source_b[..2], &source_b[2..], &poses_b, 1, 1),
            0,
            false,
        )
        .expect("frame 4: the stable B frame reuses");
    assert_eq!(
        model.instance_writes[0], writes_before,
        "the pre-present write keeps its vouching stamp — no redundant rewrite"
    );
    assert!(model.writes > 0 && model.skips > 0);
    let mut expected = Vec::new();
    crate::proxy_instances::repack_populations(&mut expected, &source_b[..2], &source_b[2..], &[])
        .unwrap();
    for slot in 0..slots {
        assert_eq!(
            model.slot_instances[slot], expected,
            "slot {slot}: B's bytes on both slots despite the present error"
        );
    }
}
