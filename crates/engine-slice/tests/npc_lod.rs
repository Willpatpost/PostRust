//! Stage 4 sub-batch 2b: the region-LOD workload extensions — Legacy
//! behavior preserved exactly (pinned to the accepted baseline),
//! Lod-mode cadence scaling and cursor semantics, milestones as
//! real-execution-only consequences, position bounds, and the two
//! reconstruction primitives (replay exact, synthesis bounded and
//! labeled by the caller).

use engine_core::{Fingerprinter, LodLevel, Spine, Tick};
use engine_slice::npc::{
    MILESTONE_PERIOD, NPC_COUNT, NpcConfig, NpcWorld, REGION_GRID, install_initial_schedules,
    payload, routine_payload, routine_payload_parts,
};
use engine_slice::sim::{SimConfig, SimDriver};

fn lod_config() -> NpcConfig {
    NpcConfig {
        region_lods_enabled: true,
        ..NpcConfig::default()
    }
}

#[test]
fn legacy_mode_reproduces_the_accepted_stage3_baseline() {
    // The Legacy handler path must reproduce the accepted Stage 3
    // default run exactly: 45,717 executed activities over 300 ticks,
    // lane fingerprint 5591d3eb05643e78, state fingerprint
    // 9d90cb3bbd45b032 — the frozen-domain guarantee, pinned. New
    // Stage 4 state (cursor, milestones) stays untouched in Legacy
    // mode.
    let mut driver = SimDriver::new(NpcConfig::default(), SimConfig::default());
    driver.run_headless(300);
    let spine = driver.spine();
    assert_eq!(spine.world().total_steps(), 45_717);
    assert_eq!(spine.lane_fingerprint_hex(), "5591d3eb05643e78");
    assert_eq!(spine.lane_state_fingerprint_hex(), "9d90cb3bbd45b032");
    assert!(
        spine
            .world()
            .routine_cursor()
            .iter()
            .all(|cursor| *cursor == 0),
        "Legacy mode never touches the routine cursor"
    );
    assert!(
        spine
            .world()
            .milestones()
            .iter()
            .all(|milestone| *milestone == 0),
        "Legacy mode never records milestones"
    );
    assert!(
        spine
            .world()
            .pending_signals()
            .iter()
            .all(|signal| *signal == 0),
        "Legacy mode never accrues signal scratch"
    );
    assert!(
        spine.world().credits().iter().all(|credit| *credit == 0),
        "Legacy mode never commits credits"
    );
    assert!(
        spine
            .world()
            .represented_through()
            .iter()
            .all(|boundary| *boundary == Tick(0)),
        "Legacy mode never advances a represented-through boundary"
    );
}

#[test]
fn lod_mode_cadence_scales_execution_rates() {
    // The LOD ladder is measurable in work: Full executes at the natural
    // period, Simplified at period × simplify factor, EventDriven at
    // period × commitment window — the lower levels do meaningfully
    // less per tick. Absent reconstruction, the routine cursor equals
    // the actual-execution count.
    let config = lod_config();
    let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
    spine.world_mut().set_region_lod(0, LodLevel::Full);
    spine.world_mut().set_region_lod(3, LodLevel::Simplified);
    spine.world_mut().set_region_lod(5, LodLevel::EventDriven);
    install_initial_schedules(&mut spine, &config);
    spine.run_ticks(300);
    let executed_in = |class: u16| {
        spine
            .ledger()
            .iter()
            .filter(|record| record.class.0 == class)
            .count()
    };
    let full = executed_in(0);
    let simplified = executed_in(3);
    let event = executed_in(5);
    assert!(
        full > 4_000,
        "Full executes at the natural cadence ({full})"
    );
    assert!(
        simplified * 3 < full,
        "Simplified executes meaningfully less ({simplified} vs {full})"
    );
    assert!(
        event * 2 < simplified,
        "EventDriven executes meaningfully less ({event} vs {simplified})"
    );
    assert_eq!(
        spine.world().routine_cursor(),
        spine.world().steps(),
        "cursor == steps absent reconstruction"
    );
}

#[test]
fn milestones_count_real_executions_only() {
    // Reviewer priority A: milestones — irreversible consequences —
    // arise only from actual executions. Reconstruction (either method)
    // never increments them, and never touches `steps`.
    let config = lod_config();
    let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
    install_initial_schedules(&mut spine, &config);
    spine.run_ticks(300);
    {
        let world = spine.world();
        for npc in (0..NPC_COUNT).step_by(37) {
            assert_eq!(
                world.milestones()[npc],
                world.steps()[npc] / MILESTONE_PERIOD,
                "milestones == floor(steps / period) for npc {npc}"
            );
        }
    }
    let (before_steps, before_milestones, before_pending, before_credits) = {
        let world = spine.world();
        (
            world.steps().to_vec(),
            world.milestones().to_vec(),
            world.pending_signals().to_vec(),
            world.credits().to_vec(),
        )
    };
    let replayed = spine
        .world_mut()
        .replay_routine_span(0, Tick(10), Tick(500), 1);
    let synthesized = spine
        .world_mut()
        .synthesize_routine_span(1, Tick(10), Tick(500), 1);
    assert!(replayed > 0, "the replay span reconstructs activities");
    assert!(
        synthesized > 0,
        "the synthesis span reconstructs activities"
    );
    let world = spine.world();
    assert_eq!(
        world.steps(),
        before_steps.as_slice(),
        "steps untouched by reconstruction"
    );
    assert_eq!(
        world.milestones(),
        before_milestones.as_slice(),
        "milestones untouched by reconstruction"
    );
    assert_eq!(
        world.pending_signals(),
        before_pending.as_slice(),
        "signal scratch untouched by reconstruction"
    );
    assert_eq!(
        world.credits(),
        before_credits.as_slice(),
        "credits untouched by reconstruction — neither replay nor synthesis can fabricate a consequence"
    );
    assert!(
        world.routine_cursor()[0] > world.steps()[0],
        "the routine cursor advanced by labeled reconstruction"
    );
}

#[test]
fn positions_stay_within_region_bounds() {
    // The region-local grid is a bounds invariant: live execution and
    // both reconstruction methods keep every NPC inside it, with
    // per-activity travel of at most one cell (reachability by
    // construction).
    let config = lod_config();
    let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
    install_initial_schedules(&mut spine, &config);
    spine.run_ticks(300);
    spine
        .world_mut()
        .replay_routine_span(7, Tick(1), Tick(1000), 1);
    spine
        .world_mut()
        .synthesize_routine_span(9, Tick(1), Tick(1000), 1);
    for (npc, &(x, y)) in spine.world().positions().iter().enumerate() {
        assert!(
            x < REGION_GRID && y < REGION_GRID,
            "npc {npc} stays in bounds ({x},{y})"
        );
    }
}

#[test]
fn replay_is_exact_and_synthesis_is_bounded_drift() {
    // E-09 semantics for the demo workload: replay recomputes the exact
    // seeded jitter chain (cost proportional to activities); synthesis
    // is the closed-form count (O(1)). The two agree within the
    // jitter's bounded drift — synthesis is labeled by the caller and
    // never claims exactness.
    let build = |replay: bool| {
        let mut world = NpcWorld::new(lod_config());
        let count = if replay {
            world.replay_routine_span(3, Tick(10), Tick(1000), 4)
        } else {
            world.synthesize_routine_span(3, Tick(10), Tick(1000), 4)
        };
        (count, world.routine_cursor()[3], world.positions()[3])
    };
    let (replay_count, replay_cursor, replay_pos) = build(true);
    let (synth_count, synth_cursor, synth_pos) = build(false);
    // The span: 990 ticks at period 6 × cadence 4 = 24 per activity —
    // synthesis counts 990 / 24 = 41; replay's jittered delays (24 or
    // 25 per activity) land within a small drift of that.
    assert_eq!(synth_count, 41);
    assert!(
        (41i64 - replay_count as i64).abs() <= 2,
        "replay within jitter drift of the closed form ({replay_count})"
    );
    assert_eq!(
        replay_cursor, replay_count,
        "the cursor advances by exactly the replayed count"
    );
    assert_eq!(synth_cursor, synth_count);
    assert!(replay_pos.0 < REGION_GRID && replay_pos.1 < REGION_GRID);
    assert!(synth_pos.0 < REGION_GRID && synth_pos.1 < REGION_GRID);
}

#[test]
fn spatial_fingerprint_is_deterministic_and_sensitive() {
    // The new Stage 4 workload domain ("engine-slice/npc-spatial/1")
    // hashes the routine cursor, positions, milestones, and the LOD
    // view — deterministic across double runs, sensitive to different
    // progression. The frozen Stage 3 domain never sees any of it
    // (pinned by the Legacy baseline test).
    let hash_of = |ticks: u64| {
        let config = lod_config();
        let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
        install_initial_schedules(&mut spine, &config);
        spine.run_ticks(ticks);
        let mut fp = Fingerprinter::new();
        spine.world().spatial_fingerprint(&mut fp);
        fp.finish()
    };
    assert_eq!(hash_of(100), hash_of(100), "double-run determinism");
    assert_ne!(
        hash_of(100),
        hash_of(200),
        "different progression hashes differently"
    );
}

#[test]
fn routine_payloads_are_explicitly_typed() {
    // Batch 2 corrective finding A / reviewer addition: Lod-mode
    // routine chains carry an explicit type tag — a payload is a
    // routine chain only when the tag says so. Foreign payloads,
    // including ones that would decode as an NPC under the Legacy
    // layout, stay foreign.
    let (npc, cursor) = routine_payload_parts(routine_payload(123, 456)).unwrap();
    assert_eq!((npc, cursor), (123, 456));
    assert_eq!(
        routine_payload_parts(routine_payload(7, 0xFFFF_FFFF)).unwrap(),
        (7, 0xFFFF_FFFF),
        "the full 32-bit cursor round-trips"
    );
    assert!(
        routine_payload_parts(routine_payload(NPC_COUNT, 0)).is_none(),
        "out-of-range identities are not routine chains"
    );
    assert!(
        routine_payload_parts(4).is_none(),
        "a Legacy-layout payload (would decode as npc 0) is foreign in Lod mode"
    );
    assert!(
        routine_payload_parts(0x8000_0000_0000_0001).is_none(),
        "an untagged high payload is foreign"
    );
    assert!(
        routine_payload_parts(payload(123, 456)).is_none(),
        "Legacy payloads are not Lod routine payloads"
    );
}

// ---- SIM-02 (project review, simulation audit): the dormant-span ----
// ---- synthesis displacement must survive the u64→i16 boundary.    ----
//
// `synthesize_routine_span` converted `missed / 2` from u64 to i16
// before any clamp: at 65,536 missed activities the conversion yields
// −32,768 (a checked build panics on the negation in a
// negative-direction arm; an unchecked build reverses the
// displacement), and at 131,072 it yields zero (eliminating the
// displacement). The battery below asserts the audited reference
// semantics — travel clamped in the WIDE unsigned type to the largest
// distance that can affect an on-grid coordinate, converted to the
// signed type once, the seeded direction applied once — at the
// boundary misses 65,534 (the last value that already behaved), 65,536
// (the reversal) and 131,072 (the elimination), for every seeded
// direction, plus the save/dormant-restore/reactivation path.

/// The test's integer reference mixer — SplitMix64's finalizer,
/// character-for-character the workload's crate-private `mix64`
/// (src/npc.rs): the reference must derive the same seeded direction
/// the synthesis path derives.
fn mix64_ref(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// The seeded synthesis direction for (npc, cursor) — the same logical
/// derivation `synthesize_routine_span` performs (0 = +x, 1 = −x,
/// 2 = +y, 3 = −y).
fn synthesis_direction(seed: u64, npc: usize, cursor: u64) -> u64 {
    mix64_ref(seed ^ ((npc as u64) << 32) ^ cursor ^ 0x5151) % 4
}

/// One NPC identity per seeded direction, chosen so the NPC's initial
/// grid position is NOT already at that direction's far edge (an
/// at-edge start cannot distinguish displacement from elimination).
fn direction_representatives(seed: u64) -> [usize; 4] {
    let mut representatives = [usize::MAX; 4];
    let world = NpcWorld::new(NpcConfig {
        seed,
        ..NpcConfig::default()
    });
    for npc in 0..NPC_COUNT {
        let direction = synthesis_direction(seed, npc, 0) as usize;
        if representatives[direction] != usize::MAX {
            continue;
        }
        let (x, y) = world.positions()[npc];
        let at_edge = match direction {
            0 => x == REGION_GRID - 1,
            1 => x == 0,
            2 => y == REGION_GRID - 1,
            _ => y == 0,
        };
        if !at_edge {
            representatives[direction] = npc;
        }
    }
    for (direction, npc) in representatives.iter().enumerate() {
        assert_ne!(
            *npc,
            usize::MAX,
            "no representative for direction {direction}"
        );
    }
    representatives
}

/// The audited integer reference with WIDE intermediates: travel is
/// `missed / 2` clamped in u64 to the largest distance that can affect
/// an on-grid coordinate (`REGION_GRID − 1` — beyond it the final
/// coordinate clamp saturates identically), converted to the signed
/// type once, the direction applied once, the final coordinate clamped
/// to the grid.
fn reference_synthesis_position(
    seed: u64,
    npc: usize,
    cursor: u64,
    start: (u8, u8),
    missed: u64,
) -> (u8, u8) {
    let direction = synthesis_direction(seed, npc, cursor);
    let travel = (missed / 2).min(u64::from(REGION_GRID) - 1) as i64;
    let (x, y) = (i64::from(start.0), i64::from(start.1));
    let (dx, dy) = match direction {
        0 => (travel, 0),
        1 => (-travel, 0),
        2 => (0, travel),
        _ => (0, -travel),
    };
    let limit = i64::from(REGION_GRID) - 1;
    (
        ((x + dx).clamp(0, limit)) as u8,
        ((y + dy).clamp(0, limit)) as u8,
    )
}

#[test]
fn synthesis_displacement_survives_the_u16_boundary() {
    // The boundary battery: every seeded direction at misses 65,534
    // (the last already-correct value), 65,536 (the u64→i16 conversion
    // yields −32,768 — reversal, or a checked-build panic on the
    // negation) and 131,072 (the conversion yields zero — eliminated
    // displacement). Position, routine cursor, and the
    // represented-through boundary are each checked against the
    // integer reference; the period is the default activity period
    // (6) at Full cadence (1).
    const SEED: u64 = 1337;
    const PERIOD: u64 = 6;
    let representatives = direction_representatives(SEED);
    for missed in [65_534u64, 65_536, 131_072] {
        for (direction, &npc) in representatives.iter().enumerate() {
            let mut world = NpcWorld::new(NpcConfig {
                seed: SEED,
                ..NpcConfig::default()
            });
            let start = world.positions()[npc];
            let now = missed * PERIOD;
            let count = world.synthesize_routine_span(npc, Tick(0), Tick(now), 1);
            assert_eq!(
                count, missed,
                "missed {missed} direction {direction}: the count"
            );
            assert_eq!(
                world.positions()[npc],
                reference_synthesis_position(SEED, npc, 0, start, missed),
                "missed {missed} direction {direction}: the position"
            );
            assert_eq!(
                world.routine_cursor()[npc],
                missed,
                "missed {missed} direction {direction}: the cursor advances by the count"
            );
            assert_eq!(
                world.represented_through()[npc],
                Tick(missed * PERIOD),
                "missed {missed} direction {direction}: the represented-through boundary"
            );
        }
    }
}

#[test]
fn synthesis_travel_clamp_preserves_short_span_behavior() {
    // The clamp is invisible on-grid: clamping travel to
    // REGION_GRID − 1 in the wide type and then clamping the final
    // coordinate equals clamping only the final coordinate, for every
    // span length. Verified against the unclamped integer reference
    // across short spans (where the displacement is exact) for every
    // direction — the audited short-span-preservation guarantee.
    const SEED: u64 = 1337;
    let representatives = direction_representatives(SEED);
    for missed in [0u64, 1, 2, 3, 7, 15, 16, 29, 30, 31, 32, 60, 64] {
        for &npc in &representatives {
            let mut world = NpcWorld::new(NpcConfig {
                seed: SEED,
                ..NpcConfig::default()
            });
            let start = world.positions()[npc];
            let count = world.synthesize_routine_span(npc, Tick(0), Tick(missed * 6), 1);
            assert_eq!(count, missed);
            // The unclamped reference: displacement `missed / 2` in the
            // wide type, direction applied once, only the FINAL
            // coordinate clamped.
            let direction = synthesis_direction(SEED, npc, 0);
            let raw = (missed / 2) as i64;
            let (x, y) = (i64::from(start.0), i64::from(start.1));
            let (dx, dy) = match direction {
                0 => (raw, 0),
                1 => (-raw, 0),
                2 => (0, raw),
                _ => (0, -raw),
            };
            let limit = i64::from(REGION_GRID) - 1;
            let expected = (
                ((x + dx).clamp(0, limit)) as u8,
                ((y + dy).clamp(0, limit)) as u8,
            );
            assert_eq!(
                world.positions()[npc],
                expected,
                "missed {missed}: the clamp changes no on-grid result"
            );
        }
    }
}

#[test]
fn long_dormant_reactivation_through_save_and_restore() {
    // The save/dormant-restore/reactivation path (the audit's
    // acceptance item): a campaign whose every region goes dormant at
    // the founding tick stays fully dormant for a span whose missed
    // count sits at the 131,072 elimination boundary, is SAVED while
    // dormant, restored, and reactivated — the reactivation's
    // synthesized positions and represented-through boundaries match
    // the integer reference computed from the captured checkpoint,
    // and the restored pair continues exactly like the never-saved
    // driver.
    use engine_core::{Decoder, Diagnostics, Encoder, Level, LodLevel, PresenceSample, Spine};
    use engine_slice::npc::NpcWorld;
    use engine_slice::region::{RegionConfig, RegionDirector, stage4_state_fingerprint_hex};

    const SEED: u64 = 1337;
    const PERIOD: u64 = 6;
    // The dormant span: every region deactivates at the founding tick
    // (far presence), so the checkpoint anchors are the initial
    // obligations' dues (1..=12) and a reactivation at `now` sees
    // missed = (now − due) / 6. At now = 6 × 131,072 + 12 every
    // anchor's missed count is 131,072 or 131,073 — the elimination
    // boundary (travel would truncate to zero).
    const NOW: u64 = 6 * 131_072 + 12;
    let far = PresenceSample {
        position: (2000.0, 2000.0),
        velocity: (0.0, 0.0),
    };
    let near = PresenceSample {
        position: (100.0, 0.0),
        velocity: (0.0, 0.0),
    };
    let mut driver = SimDriver::with_regions(
        NpcConfig::default(),
        SimConfig::default(),
        RegionConfig::default(),
        &[far],
    )
    .expect("the far-presence driver constructs");
    driver.run_headless(NOW);
    assert_eq!(driver.spine().clock().as_u64(), NOW);
    // Every region dormant, zero ordinary work for the whole span.
    assert!(
        driver
            .director()
            .expect("director")
            .levels()
            .iter()
            .all(|level| *level == LodLevel::Dormant),
        "far presence keeps every region dormant"
    );
    assert_eq!(driver.spine().stats().executed, 0, "nothing executed");
    // The reference, computed from the captured checkpoints BEFORE
    // reactivation: per entry, the seeded direction over the captured
    // cursor, the clamped travel over the wide missed count, the
    // boundary advanced by exactly the missed count.
    let director = driver.director().expect("director");
    let mut expected = std::collections::HashMap::new();
    for state in director.states() {
        let checkpoint = state.checkpoint.as_ref().expect("a dormant checkpoint");
        for entry in &checkpoint.entries {
            let missed = NOW.saturating_sub(entry.represented_through.as_u64()) / PERIOD;
            assert!(
                missed >= 131_072,
                "the span reaches the elimination boundary (missed {missed})"
            );
            expected.insert(
                entry.npc,
                (
                    reference_synthesis_position(
                        SEED,
                        entry.npc,
                        entry.cursor,
                        entry.position,
                        missed,
                    ),
                    entry.cursor + missed,
                    Tick(entry.represented_through.as_u64() + missed * PERIOD),
                ),
            );
        }
    }
    assert_eq!(expected.len(), NPC_COUNT, "every identity was captured");
    // Save while dormant, restore, reactivate.
    let spine_bytes = driver.spine().save_bytes();
    let mut enc = Encoder::new();
    driver.director().expect("director").save(&mut enc);
    let director_bytes = enc.into_bytes();
    let mut spine =
        Spine::<NpcWorld>::restore(&spine_bytes, Diagnostics::new(Level::Off)).expect("restore");
    let mut restored =
        RegionDirector::restore(&mut Decoder::new(&director_bytes)).expect("the director restores");
    restored.apply(&mut spine, &[near]);
    // The pure post-activation state (before any resumed obligation
    // executes): synthesized positions and boundaries against the
    // reference, for the region the near presence occupies.
    let world = spine.world();
    for npc in (0..NPC_COUNT).filter(|npc| npc % 8 == 0) {
        let (position, cursor, boundary) = expected[&npc];
        assert_eq!(world.positions()[npc], position, "npc {npc} position");
        assert_eq!(world.routine_cursor()[npc], cursor, "npc {npc} cursor");
        assert_eq!(
            world.represented_through()[npc],
            boundary,
            "npc {npc} represented-through"
        );
    }
    // Continuation invisibility: the restored pair ticks on exactly
    // like the never-saved driver reactivated the same way.
    spine.run_tick();
    driver.set_presence(vec![near]);
    driver.run_headless(1);
    assert_eq!(
        stage4_state_fingerprint_hex(&spine, &restored),
        stage4_state_fingerprint_hex(driver.spine(), driver.director().expect("director")),
        "the restored pair continues exactly like the never-saved driver"
    );
}
