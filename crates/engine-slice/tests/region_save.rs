//! Stage 5 Batch 4: the RegionDirector authoritative-state codec
//! (`engine-slice/region-director-save/1`) — the session snapshot's
//! director section. Byte-identical round-trips through real
//! transition scenarios (dormancy checkpoints, captured consequences,
//! applied credits, reconstruction labels), the restored pair's
//! continuation invisibility (director + spine + world restored
//! together, reactivations continuing identically), and the
//! fail-closed corruption corpus for the section's own gates. SIM-05
//! (project review simulation audit): the behavioral-configuration
//! digest battery — the versioned `stage4-config` domain that
//! discriminates configuration the state domains intentionally
//! exclude.

use engine_core::{
    Decoder, Diagnostics, Encoder, Fingerprinter, Level, LodConfig, LodConfigError, PresenceSample,
    SaveError, Spine,
};
use engine_slice::npc::{NpcConfig, NpcWorld, REGION_COUNT};
use engine_slice::region::{
    CenterAxis, ReconstructionMethod, RegionConfig, RegionConfigError, RegionDirector,
    stage4_config_fingerprint, stage4_state_fingerprint,
};
use engine_slice::sim::{SimConfig, SimDriver};

fn near() -> PresenceSample {
    PresenceSample {
        position: (100.0, 0.0),
        velocity: (0.0, 0.0),
    }
}

fn far() -> PresenceSample {
    PresenceSample {
        position: (2000.0, 2000.0),
        velocity: (0.0, 0.0),
    }
}

/// The scenario: active accrual (milestone crossings → pending
/// scratch), a full far-presence deactivation (checkpoints + ledger
/// captures), a near-presence reactivation (exactly-once application
/// → credits, reconstruction labels), a second accrual, and a second
/// deactivation — every director state populated, with BOTH applied
/// and pending captures live in the ledger at the end.
fn scenario_driver() -> SimDriver {
    let mut driver = SimDriver::with_regions(
        NpcConfig::default(),
        SimConfig::default(),
        RegionConfig::default(),
        &[near()],
    )
    .expect("the driver constructs");
    driver.run_headless(150);
    driver.set_presence(vec![far()]);
    driver.run_headless(5);
    driver.set_presence(vec![near()]);
    driver.run_headless(150);
    driver.set_presence(vec![far()]);
    driver.run_headless(5);
    driver
}

#[test]
fn round_trip_preserves_transitions_and_ledger() {
    let driver = scenario_driver();
    let director = driver.director().expect("director");
    // The scenario populated both ledger lanes and the checkpoints.
    assert!(
        director.ledger().applied_count() > 0,
        "the reactivation applied captured consequences"
    );
    assert!(
        director.ledger().pending_count() > 0,
        "the second deactivation captured fresh consequences"
    );
    let mut enc = Encoder::new();
    director.save(&mut enc);
    let bytes = enc.into_bytes();
    let mut dec = Decoder::new(&bytes);
    let restored = RegionDirector::restore(&mut dec).expect("the director restores");
    let mut re_enc = Encoder::new();
    restored.save(&mut re_enc);
    assert_eq!(re_enc.into_bytes(), bytes);
    // The region-state fingerprint — every level, episode,
    // checkpoint, reconstruction label, and ledger entry.
    let mut a = Fingerprinter::new();
    director.region_fingerprint(&mut a);
    let mut b = Fingerprinter::new();
    restored.region_fingerprint(&mut b);
    assert_eq!(a.finish(), b.finish());
    assert_eq!(
        restored.ledger().pending_count(),
        director.ledger().pending_count()
    );
    assert_eq!(
        restored.ledger().applied_count(),
        director.ledger().applied_count()
    );
    assert_eq!(
        restored.ledger().pending_total(),
        director.ledger().pending_total()
    );
}

#[test]
fn restored_pair_continues_invisibly() {
    // The session-composition preview: the spine (with the world
    // section) AND the director restored together continue exactly
    // like the never-saved driver — the full reactivation path
    // (validation, exactly-once application, reconstruction, resume)
    // included.
    let mut driver = SimDriver::with_regions(
        NpcConfig::default(),
        SimConfig::default(),
        RegionConfig::default(),
        &[near()],
    )
    .expect("the driver constructs");
    driver.run_headless(150);
    driver.set_presence(vec![far()]);
    driver.run_headless(5);
    let spine_bytes = driver.spine().save_bytes();
    let mut enc = Encoder::new();
    driver.director().expect("director").save(&mut enc);
    let director_bytes = enc.into_bytes();
    let mut spine = Spine::<NpcWorld>::restore(&spine_bytes, Diagnostics::new(Level::Off))
        .expect("the spine restores");
    let mut dec = Decoder::new(&director_bytes);
    let mut director = RegionDirector::restore(&mut dec).expect("the director restores");
    // Continue both identically: the restored pair through the
    // driver's own per-tick sequence (presence → director apply →
    // spine tick), the driver through its loop.
    let sample = near();
    for _ in 0..20 {
        director.apply(&mut spine, &[sample]);
        spine.run_tick();
    }
    driver.set_presence(vec![sample]);
    driver.run_headless(20);
    assert_eq!(
        stage4_state_fingerprint(&spine, &director),
        stage4_state_fingerprint(driver.spine(), driver.director().expect("director")),
        "the restored pair continues exactly like the never-saved driver"
    );
    // The reactivation really happened on both sides.
    assert!(
        spine.world().credits().iter().sum::<u64>() > 0,
        "the restored pair applied the captured consequences"
    );
}

#[test]
fn corruption_fails_closed() {
    // The section's own gates, on real bytes: the fixed region counts,
    // the finite configuration floats, the LOD discriminants — plus
    // strided truncation (a short input never yields a director).
    let driver = scenario_driver();
    let mut enc = Encoder::new();
    driver.director().expect("director").save(&mut enc);
    let section = enc.into_bytes();
    // The fixed-width prefix layout: the center count, 16 center
    // floats, 7 threshold floats, the adaptive threshold, the state
    // count, then the per-region states.
    const CENTERS_AT: usize = 8;
    const LOD_AT: usize = CENTERS_AT + REGION_COUNT * 2 * 8;
    const ADAPTIVE_AT: usize = LOD_AT + 7 * 8;
    const STATES_COUNT_AT: usize = ADAPTIVE_AT + 8;
    const FIRST_LEVEL_AT: usize = STATES_COUNT_AT + 8;
    assert!(section.len() > FIRST_LEVEL_AT);

    let accepts = |bytes: &[u8]| RegionDirector::restore(&mut Decoder::new(bytes)).is_ok();
    // The center-count gate: 9 regions is not this workload.
    let mut doctored = section.clone();
    doctored[0..8].copy_from_slice(&9u64.to_le_bytes());
    assert!(!accepts(&doctored), "center count 9 rejected");
    // The finite-float gate: a NaN center is corruption, never a
    // configuration.
    let mut doctored = section.clone();
    doctored[CENTERS_AT..CENTERS_AT + 8].copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
    assert!(!accepts(&doctored), "NaN center rejected");
    // The state-count gate.
    let mut doctored = section.clone();
    doctored[STATES_COUNT_AT..STATES_COUNT_AT + 8].copy_from_slice(&9u64.to_le_bytes());
    assert!(!accepts(&doctored), "state count 9 rejected");
    // The LOD discriminant gate: the first state's level.
    let mut doctored = section.clone();
    doctored[FIRST_LEVEL_AT] = 9;
    assert!(!accepts(&doctored), "unknown LOD level rejected");
    // Truncation: strided cuts across the section and the final
    // sixteen bytes.
    let mut cut = 0;
    while cut < section.len() {
        assert!(!accepts(&section[..cut]), "cut at {cut} rejected");
        cut += 97;
    }
    for cut in section.len() - 16..section.len() {
        assert!(!accepts(&section[..cut]), "cut at {cut} rejected");
    }
}

// ---- SIM-06 (project review, simulation audit): the RegionConfig ----
// ---- center-finiteness boundary.                                 ----
//
// Construction previously validated the LOD thresholds but retained
// region centers unchanged, while save wrote each center's raw bit
// pattern and restore required finite coordinates — a NaN-center
// director constructed and saved successfully, then failed its own
// restore with `Integrity("region-director-save/finite-f64")`. The
// battery below pins the closed boundary: construction refuses every
// non-finite center naming the region and coordinate, the pre-existing
// LOD gate rides the same error type, every ACCEPTED configuration
// round-trips, and restore's own refusal names the offender.

#[test]
fn construction_refuses_non_finite_centers_naming_region_and_axis() {
    // NaN and both infinities, on both axes, on the first region and a
    // later one — each refused with the bad region and coordinate
    // identified.
    for region in [0usize, 5] {
        for (axis, expected_axis) in [
            (CenterAxis::X, CenterAxis::X),
            (CenterAxis::Y, CenterAxis::Y),
        ] {
            for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                let mut config = RegionConfig::default();
                if axis == CenterAxis::X {
                    config.centers[region].0 = value;
                } else {
                    config.centers[region].1 = value;
                }
                match RegionDirector::new(config) {
                    Ok(_) => {
                        panic!("region {region} axis {axis:?} value {value:?} must not construct")
                    }
                    Err(RegionConfigError::Center { region: r, axis: a }) => {
                        assert_eq!((r, a), (region, expected_axis));
                    }
                    Err(other) => panic!("unexpected error for {value:?}: {other:?}"),
                }
            }
        }
    }
}

#[test]
fn construction_still_refuses_invalid_lod_through_the_same_boundary() {
    // The pre-existing LOD gate rides the new error type unchanged —
    // an invalid LOD sub-configuration is `Lod(..)`, never mislabeled
    // a center failure.
    let mut config = RegionConfig::default();
    config.lod.full_enter = config.lod.full_exit;
    assert_eq!(
        RegionDirector::new(config).err(),
        Some(RegionConfigError::Lod(LodConfigError::ThresholdOrder))
    );
    let mut config = RegionConfig::default();
    config.lod.lookahead = -1.0;
    assert_eq!(
        RegionDirector::new(config).err(),
        Some(RegionConfigError::Lod(LodConfigError::InvalidValues))
    );
}

#[test]
fn every_accepted_configuration_round_trips() {
    // The SIM-06 acceptance check: every configuration the boundary
    // ACCEPTS constructs, saves, restores, and re-saves
    // byte-identically — the divergence is closed from both sides
    // (nothing constructs that cannot restore; nothing that restores
    // was unconstructable).
    let mut corpus = vec![RegionConfig::default()];
    // A relocated ring: negative, zero, and large finite coordinates.
    let mut shifted = RegionConfig::default();
    for (index, center) in shifted.centers.iter_mut().enumerate() {
        *center = (-500.0 + 100.0 * index as f64, 250.0 - 50.0 * index as f64);
    }
    corpus.push(shifted);
    // A different valid threshold ladder and a zero lookahead.
    let reladder = RegionConfig {
        lod: LodConfig {
            full_enter: 10.0,
            full_exit: 20.0,
            simplified_enter: 50.0,
            simplified_exit: 60.0,
            event_enter: 100.0,
            event_exit: 110.0,
            lookahead: 0.0,
        },
        ..RegionConfig::default()
    };
    corpus.push(reladder);
    // Both adaptive-threshold extremes.
    corpus.push(RegionConfig {
        adaptive_threshold: u64::MAX,
        ..RegionConfig::default()
    });
    corpus.push(RegionConfig {
        adaptive_threshold: 0,
        ..RegionConfig::default()
    });
    for config in corpus {
        let director = RegionDirector::new(config.clone())
            .unwrap_or_else(|error| panic!("the corpus configuration is valid: {error:?}"));
        let mut enc = Encoder::new();
        director.save(&mut enc);
        let bytes = enc.into_bytes();
        let restored = RegionDirector::restore(&mut Decoder::new(&bytes))
            .unwrap_or_else(|error| panic!("an accepted configuration restores: {error:?}"));
        let mut re_enc = Encoder::new();
        restored.save(&mut re_enc);
        assert_eq!(
            re_enc.into_bytes(),
            bytes,
            "the round trip is byte-identical"
        );
        assert_eq!(restored.config(), &config);
    }
}

#[test]
fn restore_names_the_non_finite_center_and_coordinate() {
    // The restore-side mirror: doctored center bit patterns are
    // refused with the integrity name identifying the region and
    // coordinate — the audit's requirement — for the first region and
    // a later one, on both axes.
    let driver = scenario_driver();
    let mut enc = Encoder::new();
    driver.director().expect("director").save(&mut enc);
    let section = enc.into_bytes();
    const CENTERS_AT: usize = 8;
    for (region, axis, tag) in [
        (0usize, 0usize, "region-director-save/center-finite/0/x"),
        (0, 1, "region-director-save/center-finite/0/y"),
        (5, 0, "region-director-save/center-finite/5/x"),
        (7, 1, "region-director-save/center-finite/7/y"),
    ] {
        let mut doctored = section.clone();
        let at = CENTERS_AT + (region * 2 + axis) * 8;
        doctored[at..at + 8].copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
        match RegionDirector::restore(&mut Decoder::new(&doctored)) {
            Ok(_) => panic!("region {region} axis {axis} restored a NaN center"),
            Err(error) => assert_eq!(
                error,
                SaveError::Integrity(tag),
                "region {region} axis {axis}"
            ),
        }
    }
}

// ---- SIM-05 (project review simulation audit): the versioned ----
// ---- behavioral-configuration digest.                         ----
//
// `stage4_state_fingerprint` hashes current levels and checkpoints
// but omits the behavioral configuration the save codecs write — the
// director's centers, hysteresis, and adaptive reconstruction
// threshold, the world's cadence factors and region-LOD switch. Two
// fresh directors over the same spine with different
// `adaptive_threshold` produced EQUAL Stage 4 digests (reproduced
// pre-fix: `a6c24c073977cf08` for both the default and `u64::MAX`),
// while those thresholds select different reconstruction methods on
// the same future activation. The `stage4-config/1` domain below is
// the additive answer: state PLUS behavior is the authoritative
// comparison, with the state domain's values and CI pins untouched.

#[test]
fn region_config_digest_discriminates_every_parameter() {
    // One-field mutations for every included parameter of the
    // director's behavioral configuration — one region-center
    // coordinate per axis, each LOD scalar, the adaptive threshold —
    // each produce a different digest.
    let baseline_director =
        RegionDirector::new(RegionConfig::default()).expect("the default config is valid");
    let mut fp = Fingerprinter::new();
    baseline_director.config_fingerprint(&mut fp);
    let baseline = fp.finish();
    let digest_of = |config: RegionConfig| {
        let director = RegionDirector::new(config).expect("the mutated config stays valid");
        let mut fp = Fingerprinter::new();
        director.config_fingerprint(&mut fp);
        fp.finish()
    };
    let default_centers = RegionConfig::default().centers;
    let default_lod = RegionConfig::default().lod;
    let mutations: Vec<(&str, RegionConfig)> = vec![
        (
            "center x",
            RegionConfig {
                centers: [
                    default_centers[0],
                    default_centers[1],
                    default_centers[2],
                    (default_centers[3].0 + 1.0, default_centers[3].1),
                    default_centers[4],
                    default_centers[5],
                    default_centers[6],
                    default_centers[7],
                ],
                ..RegionConfig::default()
            },
        ),
        (
            "center y",
            RegionConfig {
                centers: [
                    default_centers[0],
                    default_centers[1],
                    default_centers[2],
                    (default_centers[3].0, default_centers[3].1 + 1.0),
                    default_centers[4],
                    default_centers[5],
                    default_centers[6],
                    default_centers[7],
                ],
                ..RegionConfig::default()
            },
        ),
        (
            "full_enter",
            RegionConfig {
                lod: LodConfig {
                    full_enter: default_lod.full_enter + 1.0,
                    ..default_lod
                },
                ..RegionConfig::default()
            },
        ),
        (
            "full_exit",
            RegionConfig {
                lod: LodConfig {
                    full_exit: default_lod.full_exit + 1.0,
                    ..default_lod
                },
                ..RegionConfig::default()
            },
        ),
        (
            "simplified_enter",
            RegionConfig {
                lod: LodConfig {
                    simplified_enter: default_lod.simplified_enter + 1.0,
                    ..default_lod
                },
                ..RegionConfig::default()
            },
        ),
        (
            "simplified_exit",
            RegionConfig {
                lod: LodConfig {
                    simplified_exit: default_lod.simplified_exit + 1.0,
                    ..default_lod
                },
                ..RegionConfig::default()
            },
        ),
        (
            "event_enter",
            RegionConfig {
                lod: LodConfig {
                    event_enter: default_lod.event_enter + 1.0,
                    ..default_lod
                },
                ..RegionConfig::default()
            },
        ),
        (
            "event_exit",
            RegionConfig {
                lod: LodConfig {
                    event_exit: default_lod.event_exit + 1.0,
                    ..default_lod
                },
                ..RegionConfig::default()
            },
        ),
        (
            "lookahead",
            RegionConfig {
                lod: LodConfig {
                    lookahead: default_lod.lookahead + 1.0,
                    ..default_lod
                },
                ..RegionConfig::default()
            },
        ),
        (
            "adaptive_threshold",
            RegionConfig {
                adaptive_threshold: RegionConfig::default().adaptive_threshold + 1,
                ..RegionConfig::default()
            },
        ),
    ];
    assert_eq!(mutations.len(), 10, "every included parameter is covered");
    for (name, config) in mutations {
        assert_ne!(digest_of(config), baseline, "{name} changes the digest");
    }
}

#[test]
fn npc_config_digest_discriminates_every_parameter() {
    // One-field mutations for every included parameter of the world's
    // behavioral configuration — seed, near/far classification, base
    // cadence, both LOD cadence factors, and the region-LOD switch
    // (the fields the npc save codec writes that both state domains
    // omit).
    let digest_of = |config: NpcConfig| {
        let world = NpcWorld::new(config);
        let mut fp = Fingerprinter::new();
        world.config_fingerprint(&mut fp);
        fp.finish()
    };
    let baseline = digest_of(NpcConfig::default());
    let default_config = NpcConfig::default();
    let mut near_flipped = NpcConfig::default();
    near_flipped.near_regions[2] = true;
    let mutations: Vec<(&str, NpcConfig)> = vec![
        (
            "seed",
            NpcConfig {
                seed: default_config.seed + 1,
                ..NpcConfig::default()
            },
        ),
        ("near_regions", near_flipped),
        (
            "activity_period",
            NpcConfig {
                activity_period: default_config.activity_period + 1,
                ..NpcConfig::default()
            },
        ),
        (
            "simplify_factor",
            NpcConfig {
                simplify_factor: default_config.simplify_factor + 1,
                ..NpcConfig::default()
            },
        ),
        (
            "commitment_window",
            NpcConfig {
                commitment_window: default_config.commitment_window + 1,
                ..NpcConfig::default()
            },
        ),
        (
            "region_lods_enabled",
            NpcConfig {
                region_lods_enabled: true,
                ..NpcConfig::default()
            },
        ),
    ];
    assert_eq!(mutations.len(), 6, "every included parameter is covered");
    for (name, config) in mutations {
        assert_ne!(digest_of(config), baseline, "{name} changes the digest");
    }
}

#[test]
fn config_digests_survive_save_restore_round_trips() {
    // The SIM-05 acceptance check: equal digests after round trips —
    // the director through its own section bytes, the world's
    // configuration through the spine's world section.
    let driver = scenario_driver();
    let director = driver.director().expect("director");
    let mut enc = Encoder::new();
    director.save(&mut enc);
    let bytes = enc.into_bytes();
    let restored =
        RegionDirector::restore(&mut Decoder::new(&bytes)).expect("the director restores");
    let mut a = Fingerprinter::new();
    director.config_fingerprint(&mut a);
    let mut b = Fingerprinter::new();
    restored.config_fingerprint(&mut b);
    assert_eq!(
        a.finish(),
        b.finish(),
        "the director config digest round-trips"
    );
    let spine_bytes = driver.spine().save_bytes();
    let spine = Spine::<NpcWorld>::restore(&spine_bytes, Diagnostics::new(Level::Off))
        .expect("the spine restores");
    let mut c = Fingerprinter::new();
    driver.spine().world().config_fingerprint(&mut c);
    let mut d = Fingerprinter::new();
    spine.world().config_fingerprint(&mut d);
    assert_eq!(
        c.finish(),
        d.finish(),
        "the world config digest round-trips"
    );
}

#[test]
fn altered_adaptive_threshold_changes_a_later_activation() {
    // The audit's executable witness and its discriminant. Two fresh
    // directors over the same spine schedule, `adaptive_threshold`
    // default (10) vs `u64::MAX`: while dormant, their STATE digests
    // are EQUAL — the state domain excludes the configuration, which
    // is exactly the SIM-05 gap (reproduced pre-fix as the whole
    // comparison) and is preserved here with its CI pins — while
    // their CONFIG digests differ. Then the same later activation:
    // the default threshold's work estimate selects Synthesis,
    // `u64::MAX` selects Replay — different reconstruction methods on
    // the same future activation — and only then do the state digests
    // diverge.
    let build = |adaptive_threshold: u64| {
        let mut driver = SimDriver::with_regions(
            NpcConfig::default(),
            SimConfig::default(),
            RegionConfig {
                adaptive_threshold,
                ..RegionConfig::default()
            },
            &[near()],
        )
        .expect("the driver constructs");
        // Accrue real activity near region 0, then go fully dormant
        // for a span whose per-NPC work estimate (~17 activities at
        // the Full cadence) crosses the default threshold (10).
        driver.run_headless(150);
        driver.set_presence(vec![far()]);
        driver.run_headless(100);
        driver
    };
    let mut default_threshold = build(10);
    let mut max_threshold = build(u64::MAX);
    // The witness, on the dormant pair: equal state digests (the
    // documented, pin-preserving residual), unequal config digests
    // (the fix).
    assert_eq!(
        stage4_state_fingerprint(
            default_threshold.spine(),
            default_threshold.director().expect("director")
        ),
        stage4_state_fingerprint(
            max_threshold.spine(),
            max_threshold.director().expect("director")
        ),
        "the state domain excludes the configuration (pins preserved)"
    );
    assert_ne!(
        stage4_config_fingerprint(
            default_threshold.spine(),
            default_threshold.director().expect("director")
        ),
        stage4_config_fingerprint(
            max_threshold.spine(),
            max_threshold.director().expect("director")
        ),
        "the behavioral-config digest discriminates the thresholds"
    );
    // The discriminant: the same reactivation, different methods.
    let reactivate = |driver: &mut SimDriver| {
        driver.set_presence(vec![near()]);
        driver.run_headless(1);
    };
    reactivate(&mut default_threshold);
    reactivate(&mut max_threshold);
    assert_eq!(
        default_threshold.director().expect("director").states()[0].last_method,
        Some(ReconstructionMethod::Synthesis),
        "the default threshold selects synthesis on the later activation"
    );
    assert_eq!(
        max_threshold.director().expect("director").states()[0].last_method,
        Some(ReconstructionMethod::Replay),
        "the u64::MAX threshold selects replay on the same activation"
    );
    assert_ne!(
        stage4_state_fingerprint(
            default_threshold.spine(),
            default_threshold.director().expect("director")
        ),
        stage4_state_fingerprint(
            max_threshold.spine(),
            max_threshold.director().expect("director")
        ),
        "the altered threshold leads to a different outcome"
    );
}
