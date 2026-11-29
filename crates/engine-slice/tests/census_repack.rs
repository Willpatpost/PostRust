//! (E10: this battery drives the presentation surface — the SDL
//! shell, the Vulkan renderer, the render census, or the graphical
//! campaign route — and compiles only under the default-on
//! `presentation` feature. The headless configuration builds it as
//! an EMPTY test binary; every headless battery lives in the
//! feature-independent files.)
#![cfg(feature = "presentation")]

//! THE P5 R0 §9.2 BATTERY (the repack matrix — A18/R2's
//! before/after row): populations {6, 24, 1k, 4k} × dirty fraction
//! {0%, the stander mix, 100%} × {instance repack, pose evaluation,
//! slot write} — CPU µs/frame through the REAL production functions
//! (`repack_populations`, `evaluate_population_poses`,
//! `repack_poses`, `pack_indirect_block`) over the REAL population
//! tables (the garage's and corner's own; deterministic synthetic
//! grids at 1k/4k). PURE CPU — no device, no window: the BEFORE-R2
//! numbers are valid pod evidence, and the SAME harness re-runs
//! after R2 for the after (matched populations, matched cells).
//!
//! Two legs:
//! - `repack_matrix_smoke` (NOT ignored — the gate leg): the whole
//!   matrix plumbing end-to-end at tiny sample counts, asserting
//!   the table's structure (cell count, byte counts, the authored
//!   stander mixes, the at-cap boundary) so the battery is proven
//!   runnable everywhere the lib tests run.
//! - `repack_matrix_full` (`#[ignore]`d — the MEASUREMENT leg):
//!   the full matrix at the E-8 battery's sample convention (200
//!   warmup + 200 measured per cell), RELEASE mode on the rig (the
//!   standing rule; debug numbers are shape evidence only). Run:
//!
//! ```sh
//! cargo test -p engine-slice --test census_repack --release -- \
//!     --ignored --nocapture --test-threads=1
//! ```

use engine_slice::census::repack::{self, DirtyFraction};

/// The gate leg: the full plumbing, tiny samples.
#[test]
fn repack_matrix_smoke() {
    let rows = repack::run_repack_matrix(&repack::census_populations(), 1, 4);
    assert_eq!(rows.len(), 12, "4 populations x 3 dirty fractions");
    // Every cell measured all three operations with real samples.
    for row in &rows {
        assert!(row.instance_repack.samples == 4);
        assert!(row.pose_evaluation.samples == 4);
        assert!(row.slot_write.samples == 4);
        assert!(row.instance_repack.median_us > 0.0);
        assert!(row.pose_evaluation.median_us >= 0.0);
        assert!(row.slot_write.median_us > 0.0);
    }
    // The authored mixes (the tables' own counts).
    assert_eq!((rows[1].standers, rows[1].walkers), (2, 4), "garage mix");
    assert_eq!((rows[4].standers, rows[4].walkers), (8, 16), "corner mix");
}

/// R7 — the census's adapter leg: the admission probe (the
/// submission adapter's populated half, at the public seam) measured
/// BESIDE the packing microbenchmark, so the two timings are
/// interpreted independently. The leg's structure is the gate; the
/// numbers are the rig's measurement leg below. The 0% cells' after
/// legs reuse both halves (nothing admitted anew), and the adapter
/// leg carries the identity work the packing leg alone never paid
/// (the digest bytes counted, not timed, in the gate).
#[test]
fn admission_probe_leg_measures_the_adapter_beside_the_packing() {
    let rows = repack::run_repack_matrix(&repack::census_populations(), 1, 4);
    assert_eq!(rows.len(), 12);
    for row in &rows {
        assert!(
            row.admission_after.samples == 4,
            "every cell measured the admission probe"
        );
        assert!(
            row.admission_after.median_us >= 0.0,
            "the adapter leg recorded real timings"
        );
    }
    // The identity work is counted, not timed, in the gate: the 0%
    // cells' stable frames still hash the population for the
    // would-reuse comparison (the compatibility path's correctness
    // bearer), while the 100% cells hash AND repack.
    let corner_zero = &rows[3];
    assert_eq!(
        corner_zero.hashed_instance_bytes,
        26 * engine_renderer::proxy_instances::INSTANCE_STRIDE as u64,
        "the stable frame's admission digests the population (the reuse gate's evidence)"
    );
    let corner_full = &rows[5];
    assert!(corner_full.hashed_instance_bytes > 0);
}

/// R7 — the sparse-path census (the acceptance's scenarios):
/// static, 1%-dirty, and fully animated populations at 24/1k/4k
/// through the renderer-owned snapshot store. The gate asserts the
/// OPERATION-COUNT contracts (hashed/repacked/uploaded bytes — no
/// timing thresholds): a static snapshot submits with ZERO per-frame
/// population work after both slots are current; a 1%-dirty
/// population uploads exactly the dirty spans' bytes per lagging
/// slot; a fully animated population pays the pose half's full-copy
/// writes (the G4-F-2 whole-region boundary) with the instance half
/// still skipping; and NO cell hashes anything (the snapshot path
/// has no digest — the revision IS the identity).
#[test]
fn sparse_matrix_counts_bytes_not_times() {
    let rows = repack::run_sparse_matrix(2, 4);
    assert_eq!(rows.len(), 9, "3 populations x 3 scenarios");
    for row in &rows {
        assert!(row.admission.samples == 4);
        assert!(row.mutation.samples == 4);
        assert!(row.slot_write.samples == 4);
        assert_eq!(row.hashed_bytes, 0, "the snapshot path never digests");
    }
    // The static rows: after both slots hold the current revision,
    // nothing validates, packs, or uploads.
    let static_24 = &rows[0];
    assert_eq!(
        static_24.packed_bytes, 0,
        "a stable snapshot repacks nothing"
    );
    assert_eq!(
        static_24.uploaded_bytes, 0,
        "a stable snapshot uploads nothing"
    );
    assert_eq!(static_24.uploaded_full_copies, 0);
    // The 1%-dirty rows: each frame's lagging slot uploads exactly
    // the edited instances' spans (ceil(count/100) strides).
    let one_percent_1k = &rows[4];
    let expected_spans = 10 * engine_renderer::proxy_instances::INSTANCE_STRIDE as u64;
    assert_eq!(
        one_percent_1k.uploaded_span_bytes % expected_spans,
        0,
        "the span uploads are whole instance strides"
    );
    assert!(one_percent_1k.uploaded_span_bytes > 0);
    assert_eq!(
        one_percent_1k.uploaded_full_copies, 0,
        "a 1%-dirty population never takes the full-copy fallback"
    );
    // The fully animated rows: the pose half rewrites whole (the
    // whole-region write API), the instance half still skips.
    let animated_24 = &rows[2];
    assert!(animated_24.uploaded_bytes > 0);
    assert!(
        animated_24.uploaded_span_bytes < animated_24.uploaded_bytes,
        "the animated scenario's pose half pays full copies beyond its spans"
    );
}

/// The dirty-fraction labels are the design's three cells (the
/// printed table's legend leg — device-free).
#[test]
fn dirty_axis_labels() {
    assert_eq!(DirtyFraction::Zero.label(), "0% (all stand)");
    assert_eq!(DirtyFraction::StanderMix.label(), "stander mix (authored)");
    assert_eq!(DirtyFraction::Full.label(), "100% (all walk)");
}

/// The MEASUREMENT leg (see the module docs): the full matrix at
/// the E-8 sample convention, printing the §9.2 table.
#[test]
#[ignore = "the measurement leg: full-matrix CPU timings — run in release on the rig (the standing rule); the numbers are the archived row"]
fn repack_matrix_full() {
    let rows = repack::run_default_matrix();
    assert!(!rows.is_empty());
    assert_eq!(rows.len(), 12);
}

/// R7 — the sparse matrix's own measurement leg (the acceptance's
/// p50/p95/p99 recording): static, 1%-dirty, and fully animated at
/// 24/1k/4k through the snapshot store, release mode on the rig.
#[test]
#[ignore = "the measurement leg: the sparse matrix's CPU timings — run in release on the rig (the standing rule); the numbers are the acceptance's recorded row"]
fn sparse_matrix_full() {
    let rows = repack::run_sparse_matrix(200, 200);
    assert_eq!(rows.len(), 9);
}
