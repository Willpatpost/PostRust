//! The engine's hand-rolled, libm-free `sin`/`cos` (FA-04, dec2
//! F-27's live residual — the Wave-2b landing).
//!
//! ## Why this module exists
//!
//! The house determinism pillar (AGENTS.md priority 9) demands that
//! identical inputs produce identical execution on EVERY platform.
//! Host `f32::sin`/`f32::cos` are libm calls, and libm results are
//! only same-binary-same-platform reproducible: glibc, the Windows
//! UCRT and Apple's arm64 libm each carry their own (equally valid)
//! ulp-level roundings, so the five former host-trig sites — the
//! player's look direction (yaw and pitch), the player's turned
//! movement, and the adversary patrol's seeded circuit — could
//! produce fingerprints and checkpoint bytes that differ across
//! platforms at any nonzero angle. The player module therefore
//! claimed bit-stability only for the libm-free zero-angle scripted
//! class, and the adversary/collision modules carried the F-27
//! carve-out. This module closes that: [`sin_cos`] is fixed-order
//! IEEE `f64` arithmetic — correctly rounded `+`/`−`/`×`/`÷`, the
//! exact-remainder `%` (`fmod`), and exactly-specified integral
//! rounding — every operation on the path is bit-defined by IEEE
//! 754 with a single mandated result, so the output bits are
//! identical on every platform, in debug and release. No
//! platform-VARIANT trig libm remains on the path: the two
//! libm-lowered operations some hosts carry (`fmod` and `round`
//! where no SSE4.1/ARM rounding instruction is guaranteed) are
//! exactly-specified integral functions whose results do not vary
//! between libms — the property `sin`/`cos` lack, and the reason
//! they had to go. (The alternatives were rejected on the record:
//! the `libm` crate pins one implementation everywhere but is a
//! new engine-core dependency — an owner decision under priority
//! 10, not a lane's convenience; an `f32`-precision polynomial
//! accumulates several ulps of error and would move more pins; the
//! chosen `f64` pipeline ends in a single correctly rounded
//! `f64 → f32` narrowing of the computed `f64` value — which
//! itself carries the kernels' ≤ 2⁻⁵⁸ polynomial error, so this is
//! a correctly-rounded narrowing, not a correct-rounding guarantee
//! for the exact mathematical sine.)
//!
//! ## The specified behavior (the contract the battery pins)
//!
//! Evaluation order is FIXED — exactly the order written below;
//! every arithmetic step is a single correctly rounded IEEE `f64`
//! operation (Rust guarantees no contraction: `a*b + c` never
//! fuses), and the final result rounds `f64 → f32` once
//! (nearest-even).
//!
//! 1. **Signed zero.** `sin_cos(±0.0) = (±0.0, 1.0)` exactly — the
//!    sign of the sine follows the sign of the input. This is the
//!    exactness the zero-angle scripted class (the replay fixture,
//!    the pinned libm-free traces) rides: at yaw = pitch = 0 the
//!    old host route also returned exact zeros and ones, so those
//!    pins do not move.
//! 2. **Reduction.** The input widens to `f64` exactly. Angles with
//!    `|x| ≥ 2π` are reduced by IEEE `fmod` against the `f64`
//!    constant `2π` — an EXACT operation (the true remainder is
//!    delivered with no rounding) — so the reduced angle is a pure
//!    function of the input bits and the constant's bits. Angles
//!    below the constant skip the call (the IEEE identity
//!    `fmod(x, y) = x` for `|x| < |y|`, signed zeros included).
//! 3. **Quadrant.** `q = round(xr · 2/π)` — nearest integer, ties
//!    away from zero, an exactly specified bit operation — lands in
//!    `−4..=4`, and the fine remainder is `r = xr − q · (π/2)`. At
//!    the half-quadrant ties both neighboring `q` values evaluate
//!    to the same sine/cosine (the boundary angle is exactly where
//!    the two branches agree), so the tie direction is value-neutral.
//! 4. **Kernels.** `r` (magnitude ≤ π/4 + rounding slack) feeds the
//!    FDLIBM minimax kernels — the published, battle-tested
//!    coefficients (provenance below) evaluated in fixed Horner
//!    order, published error bound |error| ≤ 2⁻⁵⁸ on the interval
//!    for both kernels.
//! 5. **Combination.** The quadrant class `q mod 4` selects
//!    sign/axis; the pair rounds once to `f32`.
//!
//! **Large permitted angles.** The reduction is exact against the
//! `f64` *constant* 2π, not the mathematical 2π (which no finite
//! precision carries). The fidelity of the reduced angle to the
//! mathematical periodicity therefore degrades as `|x| · 2⁻⁵⁸`:
//! negligible below `|x| ≈ 2²⁰` (error < 3·10⁻¹¹ rad), about one
//! `f32` ulp of output at `|x| ≈ 2³⁰`, and progressively arbitrary
//! — while remaining finite, in `[−1, 1]`, and bit-deterministic —
//! beyond. The callers' accumulating yaw reaches those magnitudes
//! only after ~10¹¹ ticks at the demo look rate, and every caller
//! validates finiteness before this function runs.
//!
//! **Non-finite inputs** (refused by every caller's validation
//! contracts before reaching here) propagate deterministically as
//! non-finite outputs; their NaN payload is outside the
//! bit-portability contract (as it is for host libm).
//!
//! **Near-vertical pitch.** The player config refuses
//! `pitch_limit ≥ π/2`, so pitch stays strictly inside (−π/2, π/2)
//! where the horizontal factor `cos(pitch)` is strictly positive —
//! this function preserves that property by construction (the
//! kernels are sign-correct through the quadrant map).
//!
//! ## Provenance
//!
//! The kernel coefficients are the FDLIBM `k_sin`/`k_cos` minimax
//! (Remez) tables — `k_sin.c 1.3 95/01/18` and `k_cos.c 1.3
//! 95/01/18`, Sun Microsystems 1993, fetched and verified against
//! the canonical Netlib distribution (`netlib.org/fdlibm`), whose
//! license freely grants use and modification with the notice
//! preserved. The published error bound is |error| ≤ 2⁻⁵⁸ on
//! [−π/4, π/4] for both kernels; the values below are the verbatim
//! coefficient decimals with their documented `f64` hex images
//! pinned by the battery — the evaluation order and all surrounding
//! code are this engine's own. Two recorded deviations from the
//! kernel source: the `|x| < 2⁻²⁷` early returns are dropped (the
//! zero case above already delivers exactness, and the polynomials
//! return `x`/`1` exactly there anyway), and `k_cos`'s `qx`
//! refinement for `|x| > 0.3` is not carried (it buys f64-ulp
//! accuracy the f32 contract does not need — the budget is 2⁻⁵⁸
//! plus a few f64 roundings against a 2⁻²⁴ half-ulp target, eight
//! orders of margin — so the specified evaluation order stays
//! branch-free). The house precedents: the hand-rolled SHA-256 and
//! the collision core (priority 10 — a dependency never buys what
//! hand-rolling can deliver).
//!
//! ## Consumers
//!
//! The five original host-trig sites — `player::look_direction`
//! (yaw and pitch), `player::step_player` (turned movement), and
//! `adversary::circuit_waypoint` (the seeded patrol circuit) — and
//! the residual-trig lane's consumers: `collision::RotatedCollider`
//! (the yaw frame), the engine-slice camera rotations
//! (`math::rotation_x/y/z`), the perf-sweep orbit fixture, and the
//! combat ring fixtures. The module stays private; the single
//! entry point is re-exported at the crate root ([`crate::sin_cos`])
//! so the integration tier consumes this exact route — one public
//! function, no new dependency, and no second implementation.

// The FDLIBM coefficient literals are VERBATIM transcriptions of the
// published tables (20 significant digits, more than f64
// represents) — the extra digits are provenance: an auditor diffs
// them against the Netlib source, and the battery pins each
// constant's exact bit image, which answers this lint's typo-hazard
// concern stronger than the lint itself does. Scoped to this
// module, whose only float literals are those tables.
#![allow(clippy::excessive_precision)]

/// FDLIBM `k_sin` coefficient 1 (minimax; `0xBFC5555555555549`).
const S1: f64 = -1.66666666666666324348e-01;
/// FDLIBM `k_sin` coefficient 2 (minimax; `0x3F8111111110F8A6`).
const S2: f64 = 8.33333333332248946124e-03;
/// FDLIBM `k_sin` coefficient 3 (minimax; `0xBF2A01A019C161D5`).
const S3: f64 = -1.98412698298579493134e-04;
/// FDLIBM `k_sin` coefficient 4 (minimax; `0x3EC71DE357B1FE7D`).
const S4: f64 = 2.75573137070700676789e-06;
/// FDLIBM `k_sin` coefficient 5 (minimax; `0xBE5AE5E68A2B9CEB`).
const S5: f64 = -2.50507602534068634195e-08;
/// FDLIBM `k_sin` coefficient 6 (minimax; `0x3DE5D93A5ACFD57C`).
const S6: f64 = 1.58969099521155010221e-10;

/// FDLIBM `k_cos` coefficient 1 (Remez; `0x3FA555555555554C`).
const C1: f64 = 4.16666666666666019037e-02;
/// FDLIBM `k_cos` coefficient 2 (Remez; `0xBF56C16C16C15177`).
const C2: f64 = -1.38888888888741095749e-03;
/// FDLIBM `k_cos` coefficient 3 (Remez; `0x3EFA01A019CB1590`).
const C3: f64 = 2.48015872894767294178e-05;
/// FDLIBM `k_cos` coefficient 4 (Remez; `0xBE927E4F809C52AD`).
const C4: f64 = -2.75573143513906633035e-07;
/// FDLIBM `k_cos` coefficient 5 (Remez; `0x3E21EE9EBDB4B1C4`).
const C5: f64 = 2.08757232129817482790e-09;
/// FDLIBM `k_cos` coefficient 6 (Remez; `0xBDA8FAE9BE8838D4`).
const C6: f64 = -1.13596475577881948265e-11;

/// `(sin(x), cos(x))` for a finite `f32` angle in radians — the
/// bit-portable replacement for the host-trig sites (re-exported at
/// the crate root as [`crate::sin_cos`] for the integration tier).
/// The full behavioral specification lives in the module banner;
/// the battery below pins it bit-exactly.
pub fn sin_cos(x: f32) -> (f32, f32) {
    // Signed zero is exact and explicit: sin(±0) = ±0, cos(±0) = 1.
    // (This is also the fast path the zero-angle scripted class
    // rides — no reduction arithmetic at all.)
    if x == 0.0 {
        return (x, 1.0);
    }
    // Exact widening: every f32 is an exact f64.
    let x = x as f64;
    // Coarse reduction, only when needed: IEEE fmod is exact, and
    // fmod(x, τ) = x (signed zeros included) whenever |x| < τ, so
    // the branch is the identity, never a second rule.
    let xr = if x.abs() >= std::f64::consts::TAU {
        x % std::f64::consts::TAU
    } else {
        x
    };
    // Quadrant: nearest multiple of π/2, ties away from zero.
    let q = (xr * std::f64::consts::FRAC_2_PI).round();
    // Fine remainder. q ∈ {−4..=4} keeps this at most one rounding
    // away from the exact difference (|q·π/2| ≤ 2π).
    let r = xr - q * std::f64::consts::FRAC_PI_2;
    // The kernels (fixed Horner order, FDLIBM coefficients).
    let z = r * r;
    let sin_r = {
        let v = z * r;
        let p = S2 + z * (S3 + z * (S4 + z * (S5 + z * S6)));
        r + v * (S1 + z * p)
    };
    let cos_r = {
        let p = z * (C1 + z * (C2 + z * (C3 + z * (C4 + z * (C5 + z * C6)))));
        1.0 - (0.5 * z - z * p)
    };
    // Quadrant combination: x ≡ q·(π/2) + r, so the pair rotates
    // through the class q mod 4 (two's-complement & 3 gives the
    // positive class for negative q — verified by the symmetry
    // battery). Each arm rounds once, f64 → f32.
    match (q as i64) & 3 {
        0 => (sin_r as f32, cos_r as f32),
        1 => (cos_r as f32, -sin_r as f32),
        2 => (-sin_r as f32, -cos_r as f32),
        3 => (-cos_r as f32, sin_r as f32),
        _ => unreachable!("q & 3 is a two-bit class"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The exact bit images of the FDLIBM coefficient tables — the
    /// transcription's own guard (a mistyped decimal literal fails
    /// here against its documented hex image).
    #[test]
    fn kernel_coefficients_pin_their_fdlimb_bit_images() {
        assert_eq!(S1.to_bits(), 0xBFC5_5555_5555_5549);
        assert_eq!(S2.to_bits(), 0x3F81_1111_1110_F8A6);
        assert_eq!(S3.to_bits(), 0xBF2A_01A0_19C1_61D5);
        assert_eq!(S4.to_bits(), 0x3EC7_1DE3_57B1_FE7D);
        assert_eq!(S5.to_bits(), 0xBE5A_E5E6_8A2B_9CEB);
        assert_eq!(S6.to_bits(), 0x3DE5_D93A_5ACF_D57C);
        assert_eq!(C1.to_bits(), 0x3FA5_5555_5555_554C);
        assert_eq!(C2.to_bits(), 0xBF56_C16C_16C1_5177);
        assert_eq!(C3.to_bits(), 0x3EFA_01A0_19CB_1590);
        assert_eq!(C4.to_bits(), 0xBE92_7E4F_809C_52AD);
        assert_eq!(C5.to_bits(), 0x3E21_EE9E_BDB4_B1C4);
        assert_eq!(C6.to_bits(), 0xBDA8_FAE9_BE88_38D4);
    }

    /// The zero-angle contract, bit-exact — the exactness the
    /// libm-free scripted class (the replay fixture's pinned
    /// checkpoints, the frozen zero-look traces) depends on: zero
    /// angles must produce the exact zeros and ones every libm
    /// also returns, so those platform-uniform pins survive the
    /// route change unmoved.
    #[test]
    fn zero_angles_are_bit_exact() {
        assert_eq!(sin_cos(0.0).0.to_bits(), 0x0);
        assert_eq!(sin_cos(0.0).1.to_bits(), 0x3F80_0000);
        // sin(−0.0) = −0.0 (the sign follows the input), cos = 1.
        assert_eq!(sin_cos(-0.0).0.to_bits(), 0x8000_0000);
        assert_eq!(sin_cos(-0.0).1.to_bits(), 0x3F80_0000);
    }

    /// The exact odd/even symmetry: sin(−x) = −sin(x) and
    /// cos(−x) = cos(x) BIT-EXACTLY for every input in the sweep —
    /// fmod, round, the fine remainder, and the kernels all negate
    /// exactly, and the quadrant class of −q is the mirrored arm.
    /// This is a structural invariant of the specified pipeline,
    /// not a tolerance.
    #[test]
    fn sine_is_bit_odd_and_cosine_is_bit_even() {
        let mut angles = Vec::new();
        for k in -33..=33i32 {
            angles.push(k as f32 * (std::f32::consts::PI / 8.0));
        }
        for deg in (-360..=360i32).step_by(13) {
            angles.push(deg as f32 * std::f32::consts::PI / 180.0);
        }
        angles.extend([
            100.0,
            1.0e4,
            1.0e6,
            1.0e9,
            1.0e12,
            1.0e18,
            1.0e30,
            f32::MAX,
            0.2,
            0.037,
            1.54,
        ]);
        for x in angles {
            let (s_pos, c_pos) = sin_cos(x);
            let (s_neg, c_neg) = sin_cos(-x);
            assert_eq!(
                s_neg.to_bits(),
                (-s_pos).to_bits(),
                "sin(−{x}) must be the exact negation of sin({x})"
            );
            assert_eq!(
                c_neg.to_bits(),
                c_pos.to_bits(),
                "cos(−{x}) must be bit-identical to cos({x})"
            );
        }
    }

    /// The golden known-answer table: the exact f32 bit images at
    /// the specified boundary and consumer inputs, measured once at
    /// the landing and frozen (any divergence is an investigation,
    /// never a silent re-pin). DERIVATION (the review's corroboration
    /// discipline): 12 of the 13 rows are bit-identical to an
    /// independent oracle — the host libm's f64 `sin`/`cos`
    /// (correctly rounded to f64) narrowed once to f32 — while the
    /// `f32::MAX` row is route-intrinsic BY DESIGN: the oracle's
    /// Payne–Hanek-true reduction and this route's exact-`fmod`
    /// reduction against the f64 2π constant differ at that
    /// magnitude (the banner's large-permitted-angles clause), so no
    /// external libm can corroborate it — the pin IS the spec there.
    /// The derivation artifact (runtime-libm, both build flavors,
    /// plus the two old-route divergence angles where the host
    /// runtime `cosf` is 1 ulp off the oracle and this route took
    /// the oracle side) is retained with the lane's evidence.
    /// These pins ARE the cross-platform checkpoint comparison: the
    /// same constants hold on Linux, Windows and macOS ARM64, debug
    /// and release, because nothing platform-variant is on the path.
    #[test]
    fn golden_bit_table_pins_the_specified_route() {
        // (input bits, expected sin bits, expected cos bits) — the
        // quadrant boundaries, the consumers' angle classes, the
        // degree-derived patrol angles' representatives, and the
        // large-angle tail. MEASURED once at the landing (Linux
        // debug, this binary; 12 of 13 rows corroborated by the f64
        // runtime-libm oracle — see the derivation note above) and
        // frozen: the same constants hold on every platform because
        // nothing platform-variant is on the path — any divergence
        // is an investigation, never a silent re-pin.
        let cases: &[(u32, u32, u32)] = &[
            // 0.2 (the encounter-frame look delta class).
            (0x3E4C_CCCD, 0x3E4B_6FF9, 0x3F7A_E5A5),
            // 0.037 and 0.045 (the encounter aim angles).
            (0x3D17_8D50, 0x3D17_8476, 0x3F7F_D325),
            (0x3D38_51EC, 0x3D38_4200, 0x3F7F_BDA8),
            // π/4 and −π/4 (the half-quadrant tie: sin = cos there,
            // and the odd/even symmetry shows in the mirrored bits).
            (0x3F49_0FDB, 0x3F35_04F3, 0x3F35_04F3),
            (0xBF49_0FDB, 0xBF35_04F3, 0x3F35_04F3),
            // π/2, π and 2π (f32) — the quadrant boundaries: sin and
            // cos land exactly on ±1.0 where the boundary is exact,
            // and on the correctly rounded residuals where the f32
            // constant itself misses the mathematical boundary.
            (0x3FC9_0FDB, 0x3F80_0000, 0xB33B_BD2E),
            (0x4049_0FDB, 0xB3BB_BD2E, 0xBF80_0000),
            (0x40C9_0FDB, 0x343B_BD2E, 0x3F80_0000),
            // 1.54 and 1.5399 (the near-vertical pitch class — the
            // horizontal factor stays strictly positive below the
            // refused vertical limit).
            (0x3FC5_1EB8, 0x3F7F_E0ED, 0x3CFC_3E73),
            (0x3FC5_1B71, 0x3F7F_E0B9, 0x3CFD_101A),
            // 100.0 — beyond one turn, the exact-fmod reduction.
            (0x42C8_0000, 0xBF01_A12E, 0x3F5C_C0EE),
            // 1e6 — a long-accumulated yaw, still the exact class.
            (0x4974_2400, 0xBEB3_3259, 0x3F6F_CEFD),
            // f32::MAX — the far tail: in range, deterministic,
            // reduction fidelity documented as bounded in the banner.
            (0x7F7F_FFFF, 0x3F7F_FF82, 0xBB7D_A041),
        ];
        for &(input, sin_bits, cos_bits) in cases {
            let x = f32::from_bits(input);
            let (s, c) = sin_cos(x);
            assert_eq!(
                s.to_bits(),
                sin_bits,
                "sin({x}) bit image moved — the golden route pin"
            );
            assert_eq!(
                c.to_bits(),
                cos_bits,
                "cos({x}) bit image moved — the golden route pin"
            );
        }
    }

    /// The range and identity contracts at f32 tolerance (the
    /// sanity envelope around the bit pins): the pair stays in
    /// [−1, 1] and on the unit circle to f32 precision across the
    /// whole sweep, including the large-angle tail where the
    /// reduction's mathematical fidelity is documented as bounded,
    /// never silent.
    #[test]
    fn pair_stays_on_the_unit_circle_across_the_domain() {
        let mut angles = Vec::new();
        for k in -32..=32i32 {
            angles.push(k as f32 * (std::f32::consts::PI / 8.0));
        }
        for deg in (-360..=360i32).step_by(7) {
            angles.push(deg as f32 * std::f32::consts::PI / 180.0);
        }
        angles.extend([
            100.0,
            -100.0,
            1.0e4,
            -1.0e4,
            1.0e6,
            -1.0e6,
            1.0e9,
            -1.0e9,
            1.0e30,
            -1.0e30,
            f32::MAX,
            -f32::MAX,
        ]);
        for x in angles {
            let (s, c) = sin_cos(x);
            assert!(s.abs() <= 1.0, "sin({x}) left [−1, 1]: {s}");
            assert!(c.abs() <= 1.0, "cos({x}) left [−1, 1]: {c}");
            assert!(
                (s * s + c * c - 1.0).abs() < 1.0e-6,
                "sin²+cos² drifted at x = {x}: {}",
                s * s + c * c
            );
        }
    }
}
