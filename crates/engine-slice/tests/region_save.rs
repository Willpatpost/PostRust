//! Stage 5 Batch 4: the RegionDirector authoritative-state codec
//! (`engine-slice/region-director-save/1`) — the session snapshot's
//! director section. Byte-identical round-trips through real
//! transition scenarios (dormancy checkpoints, captured consequences,
//! applied credits, reconstruction labels), the restored pair's
//! continuation invisibility (director + spine + world restored
//! together, reactivations continuing identically), and the
//! fail-closed corruption corpus for the section's own gates.

use engine_core::{
    Decoder, Diagnostics, Encoder, Fingerprinter, Level, LodConfig, LodConfigError, PresenceSample,
    SaveError, Spine,
};
use engine_slice::npc::{NpcConfig, NpcWorld, REGION_COUNT};
use engine_slice::region::{
    CenterAxis, RegionConfig, RegionConfigError, RegionDirector, stage4_state_fingerprint,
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
