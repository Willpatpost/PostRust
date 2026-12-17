//! The engine's hand-rolled, libm-free `sin`/`cos` and `atan2`
//! (`sin_cos` — FA-04, dec2 F-27's live residual, the Wave-2b
//! landing; `atan2` — the DEAUTH landing, the owner's handoff
//! item-2 choose-A: the ring gesture's angle recovery, the one
//! recorded residual on the authored-rotation path, moves off the
//! host `atan2` whose ulp-level roundings vary between libms).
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
//! for the exact mathematical sine.) The `atan2` direction lands
//! under the same ruling for the inverse problem: the host `f32`
//! `atan2` measured 1 ulp off the correctly rounded `f64 → f32`
//! narrowing on roughly a fifth of a multi-billion-pair sweep
//! (glibc's own `atan2f` knife-edge roundings, before the Windows
//! UCRT's and Apple's are even consulted), so the ring drag's
//! authored rotation was stable only where the host libms happened
//! to agree — the recorded residual class the DEAUTH landing closes
//! at its one authored-bytes site (the camera/pointer trace and the
//! remaining open residual class live with the consumers, in
//! engine-slice's `app::input_math` module).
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
//! ## The atan2 contract (the DEAUTH landing)
//!
//! [`atan2`] is the inverse direction: it recovers the angle a
//! pointer geometry implies from a `(y, x)` pair — the ring drag's
//! authored rotation, the site the recorded residual lived. The
//! construction discipline is `sin_cos`'s own: the pair widens to
//! `f64` exactly, every operation on the path is a single
//! correctly rounded IEEE `f64` operation in the exact order
//! written (no contraction), and the result rounds `f64 → f32`
//! once (nearest-even) — bit-portable on every platform, in debug
//! and release, with no platform-VARIANT trig libm anywhere on the
//! path.
//!
//! 1. **Signed zero (exact, every sign combination).**
//!    `atan2(±0, +anything)` = `±0` (the sign of the zero `y`),
//!    `atan2(±0, −anything)` = `±π` (the sign of `y`; `−0.0` counts
//!    by its sign bit) — the IEEE-mandated table. The exactness the
//!    `(−π, π]` wrap convention at the ring seam rides.
//! 2. **The zero axis.** `atan2(±y ≠ 0, ±0)` = `±π/2` exactly.
//! 3. **The infinity table.** The FDLIBM `e_atan2` quadrant table
//!    for infinite arguments (`±π/4`, `±3π/4`, `±π/2`, `±π`, `±0`)
//!    — fixed-order combinations of the constants, exact after the
//!    single narrowing.
//! 4. **The main path.** Both arguments finite and nonzero: ONE
//!    correctly rounded division delivers the reduced ratio
//!    `|y|/|x|` — an f32-widened pair's ratio lives entirely inside
//!    f64's exponent range (the widest ≈ 2²⁷⁷, the narrowest ≈
//!    2⁻²⁷⁷: neither overflow nor underflow is reachable, the
//!    property that retires FDLIBM's ratio-magnitude branches
//!    below) — and the FDLIBM `s_atan` ladder returns
//!    `z ∈ [0, π/2)`. The quadrant combination maps the four sign
//!    classes: `z`, `−z`, `π − z`, `z − π`.
//! 5. **The range.** Outputs lie in `[−π, π]`, both ends closed:
//!    `−π` is reachable only through the signed-zero law and the
//!    sub-ulp-ratio `(−,−)` tail, where it is the correctly rounded
//!    value; the ring seam's `wrap_angle` normalizes into
//!    `(−π, π]`.
//!
//! **The bounded-error budget (measured, not asserted from
//! theory).** The f64 pipeline's own error — the kernel's
//! polynomial error plus a handful of f64 roundings — sits eight
//! orders of magnitude below the f32 half-ulp, so the route is
//! bit-identical to the correctly rounded `f64 → f32` narrowing of
//! the exact angle except where that angle falls within ~2⁻⁵² of an
//! f32 rounding boundary (the knife-edge class). MEASURED against
//! the host f64 libm oracle narrowed once: max distance **0 ulp**
//! over the stratified pair grid (every sign × exponent ×
//! mantissa-stratum class of both arguments crossed, millions of
//! pairs) and **1 ulp** over the full-axis exhaustive sweeps
//! (every f32 bit pattern of one argument against five fixed
//! others — ~2.2·10¹⁰ comparisons; the derivation artifact is
//! retained with the lane's evidence). The battery pins `≤ 1 ulp`
//! as the contract. For scale: the HOST `f32` `atan2` this route
//! replaces measured 1 ulp off the same oracle on ~18% of those
//! pairs — which is exactly why the seam swap moves authored bytes
//! on-platform too, and why that movement is chartered, measured
//! and witnessed rather than assumed away.
//!
//! **Non-finite inputs** propagate deterministically (`y + x` for
//! the NaN class); the NaN payload is outside the bit-portability
//! contract (as it is for `sin_cos` and for host libm).
//!
//! ## The INPUTDET contracts (tan, hypot, powf)
//!
//! The owner's input-determinism-B directive (the Dec-17 handoff
//! brief's item 5) moves the editor's whole input path — projection,
//! picking, aim, pan, orbit, framing, fractional zoom — onto
//! bit-portable arithmetic. Three host calls remained on that path
//! after the DEAUTH landing closed `atan2`'s one authored-bytes
//! site: the half-FOV `tan` (the projection and the pick share it),
//! `waypoint_orientation`'s `atan2`/`hypot` aim pair, and the zoom
//! ratio's `powf` (the case-33 class: a one-`atan2`-ulp aim
//! difference moved a saved document byte — the handoff's measured
//! `3f8c4f64`-vs-`3f8c4f60`). These three functions are the
//! portable routes for those calls, under the same construction
//! law: fixed-order, exactly specified IEEE arithmetic, no
//! platform-VARIANT trig libm, one `f64 → f32` narrowing on the
//! `f64`-internal routes.
//!
//! 1. **`tan`** is the quotient of the bit-portable pair:
//!    `tan(x) = sin(x)/cos(x)` through [`sin_cos`] — one `f32`
//!    division of two bit-portable values, bit-portable itself.
//!    This is a QUOTIENT construction, not a correctly-rounded-tan
//!    claim: against the host `f32` `tan` the distance is bounded
//!    (the battery measures the grid; the half-FOV constant — the
//!    editor's only caller-held angle — measured bit-identical to
//!    libm on this platform, so the editor projection's bits do
//!    not move on glibc). `tan(±0) = ±0` exact (the pair's
//!    signed-zero law); the `f32` neighbors of π/2 return large
//!    finite values (the pair's cos is never exactly zero there);
//!    non-finite inputs propagate as the pair's NaN.
//! 2. **`hypot`** is the exact-widened `f64` route: both `f32`
//!    arguments widen exactly, the squares and their sum are
//!    single correctly rounded `f64` operations (an `f32`
//!    mantissa's square is exact in `f64`; the sum rounds once),
//!    the `f64` `sqrt` is the IEEE-exactly-specified root, and the
//!    result narrows once — the correctly rounded `f32` of the
//!    true hypotenuse except at knife-edge boundaries, bit-portable
//!    on every platform. `hypot(±0, ±0) = +0`, `hypot(±∞, y) = +∞`
//!    exactly. One recorded deviation from libm's corner: the
//!    `(+∞, NaN)` class returns `NaN` here (the `x² + y²` route)
//!    where libm's `hypot` lets infinity win — unreachable from
//!    the validated-finite callers, recorded for the auditor.
//! 3. **`powf`** is the FDLIBM `e_pow.c 1.5 04/04/22` transcription
//!    (`__ieee754_pow` verbatim in `f64`, the two-publication
//!    construction: exact widening, fixed-order `f64` arithmetic,
//!    one `f64 → f32` narrowing — the same law as `sin_cos` and
//!    `atan2`, whose kernels are also FDLIBM). The published
//!    accuracy claim is "nearly rounded" (`pow(integer, integer)`
//!    returns the correct integer when representable — the battery
//!    pins that law); the measured budget vs the host `f64` `pow`
//!    narrowed once is pinned by the battery over the editor's
//!    zoom domain and a stratified grid. Recorded deviations from
//!    the kernel source, each with its reason:
//!    - the `f64`-subnormal input rescaling (`ax *= two53`) is
//!      dropped — an `f32`-widened value is never `f64`-subnormal
//!      (the same unreachable-arm retirement as `atan2`'s
//!      ratio-magnitude branches);
//!    - the bit-level word extraction (`__HI`/`__LO`) is replaced
//!      by exactly specified `to_bits`/`from_bits` masking — the
//!      same classes, no reinterpretation ambiguity;
//!    - the final `scalbn` rescaling is `z · 2^n` with `2^n` built
//!      from bits (exact in the reachable range; below it the
//!      `f32` narrowing is `±0` regardless of the `f64`
//!      subnormal's rounding, so the classes agree).
//!    The editor's caller holds the base in the positive finite
//!    range and validates the exponent's finiteness; the special
//!    tables are carried whole for the contract's sake (the
//!    battery pins the `f32`-reachable rows).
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
//! The `atan2` tables are the FDLIBM `s_atan.c 1.3 95/01/18` and
//! `e_atan2.c 1.3 95/01/18` tables, transcribed the same way (the
//! verbatim decimals, the hex images pinned by the battery). The
//! recorded deviations, each with its reason:
//! - `s_atan`'s `|x| < 2⁻²⁹` early return is dropped (the
//!   polynomial returns `x` exactly there — `sin_cos`'s own
//!   recorded deviation, the same shape and the same reason), and
//!   the sign reduction lives in the caller's quadrant map (the
//!   kernel takes the nonnegative ratio).
//! - `e_atan2`'s `x == 1.0` shortcut is dropped (the division by
//!   1.0 is exact — no behavioral difference, only a skipped op).
//! - `e_atan2`'s ratio-magnitude branches (`k > 60` and the
//!   `k < −60` x-negative arm) are dropped: an f32-widened pair's
//!   ratio can neither overflow nor underflow f64, and at the
//!   magnitudes those branches serve, the boundary outputs are
//!   bit-identical after the single `f64 → f32` narrowing (the
//!   measured sweeps cover the tails).
//! - `e_atan2`'s `pi_lo` two-sum refinements in the `(−,+)` /
//!   `(−,−)` quadrants are not carried (they buy f64-ulp fidelity
//!   of π the f32 contract does not need — the `k_cos` `qx`
//!   deviation's own eight-orders-of-margin rationale).
//! - The bit-level word extraction is replaced by exactly
//!   specified sign/class predicates (`is_sign_negative` and
//!   friends) — the same classes, no reinterpretation.
//!
//! ## Consumers
//!
//! The five original host-trig sites — `player::look_direction`
//! (yaw and pitch), `player::step_player` (turned movement), and
//! `adversary::circuit_waypoint` (the seeded patrol circuit) — and
//! the residual-trig lane's consumers: `collision::RotatedCollider`
//! (the yaw frame), the engine-slice camera rotations
//! (`math::rotation_x/y/z`), the perf-sweep orbit fixture, and the
//! combat ring fixtures. The module stays private; the
//! `sin_cos` entry point is re-exported at the crate root
//! ([`crate::sin_cos`]) so the integration tier consumes this
//! exact route.
//!
//! `atan2`'s consumer is the editor's ring gesture — engine-slice
//! `app::gizmo::ring_angle`, swapped to this route by the DEAUTH
//! landing (the one authored-bytes site; the camera/pointer trace
//! that dispositioned every OTHER input-math path — including the
//! pointer ray's host `tan` and `hypot` residuals, deliberately
//! kept open — lives in engine-slice's `app::input_math` module,
//! with the cross-platform byte-comparison protocol and its open
//! legs). The entry point is re-exported beside `sin_cos`
//! ([`crate::atan2`]): one public function per direction, no new
//! dependency, no second implementation.

// The FDLIBM coefficient literals are VERBATIM transcriptions of the
// published tables (20 significant digits, more than f64
// represents) — the extra digits are provenance: an auditor diffs
// them against the Netlib source, and the battery pins each
// constant's exact bit image, which answers this lint's typo-hazard
// concern stronger than the lint itself does. The same law covers
// `approx_constant`: two of the `atanhi` entries ARE atan(1) = π/4
// and atan(∞) = π/2 to f64 precision — FDLIBM's own two-part
// spelling of them — and the battery's bit-image pins (not the
// lint's approximation match) are the guard. Scoped to this
// module, whose only float literals are those tables.
#![allow(clippy::excessive_precision, clippy::approx_constant)]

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

// The FDLIBM `s_atan.c 1.3 95/01/18` tables (the atan direction's
// provenance block above). `ATAN_HI`/`ATAN_LO` are the two-part
// representations of atan(1/2), atan(1), atan(3/2) and π/2; the
// `ATAN_POLY` terms are the 11-coefficient minimax kernel the
// reduced argument feeds. As with `sin_cos`'s tables: the literals
// are verbatim transcriptions (more significant digits than `f64`
// represents — provenance for an auditor), and the battery pins
// each constant's exact bit image.

/// FDLIBM `atanhi` — the high parts of the two-part
/// representations of atan(0.5), atan(1.0), atan(1.5) and
/// atan(∞) = π/2, in table order (`0x3FDDAC670561BB4F`,
/// `0x3FE921FB54442D18`, `0x3FEF730BD281F69B`,
/// `0x3FF921FB54442D18`).
const ATAN_HI: [f64; 4] = [
    4.63647609000806093515e-01,
    7.85398163397448278999e-01,
    9.82793723247329054082e-01,
    1.57079632679489655800e+00,
];
/// FDLIBM `atanlo` — the low parts of the same four constants
/// (`0x3C7A2B7F222F65E2`, `0x3C81A62633145C07`,
/// `0x3C7007887AF0CBBD`, `0x3C91A62633145C07`).
const ATAN_LO: [f64; 4] = [
    2.26987774529616870924e-17,
    3.06161699786838301793e-17,
    1.39033110312309984516e-17,
    6.12323399573676603587e-17,
];
/// FDLIBM `aT` — the minimax kernel's eleven coefficients, in
/// table order (`0x3FD555555555550D` … `0x3F90AD3AE322DA11`).
const ATAN_POLY: [f64; 11] = [
    3.33333333333329318027e-01,
    -1.99999999998764832476e-01,
    1.42857142725034663711e-01,
    -1.11111104054623557880e-01,
    9.09088713343650656196e-02,
    -7.69187620504482999495e-02,
    6.66107313738753120669e-02,
    -5.83357013379057348645e-02,
    4.97687799461593236017e-02,
    -3.65315727442169155270e-02,
    1.62858201153657823623e-02,
];

/// The `s_atan` argument-reduction ladder's thresholds — exact
/// binary fractions, so the comparisons are the kernel source's
/// own bit tests restated as values (`7/16`, `11/16`, `19/16`,
/// `39/16`, and `2^66`).
const ATAN_SEVEN_SIXTEENTHS: f64 = 0.4375;
const ATAN_ELEVEN_SIXTEENTHS: f64 = 0.6875;
const ATAN_NINETEEN_SIXTEENTHS: f64 = 1.1875;
const ATAN_THIRTY_NINE_SIXTEENTHS: f64 = 2.4375;
const ATAN_TWO_POW_66: f64 = 73786976294838206464.0;

/// The FDLIBM `s_atan` kernel: `atan(t)` for a NONNEGATIVE finite
/// `t` (the sign is the caller's quadrant map). The ladder reduces
/// `t` into the kernel's interval around one of the four `atanhi`
/// anchors, the 11-term polynomial evaluates the reduced argument
/// in the source's own odd/even split, and the anchor arm recombines
/// — verbatim, in the source's order. Private: the public face is
/// [`atan2`].
fn atan_positive(t: f64) -> f64 {
    // |t| >= 2^66: atan is π/2 to f64 precision (the source's own
    // early return).
    if t >= ATAN_TWO_POW_66 {
        return ATAN_HI[3] + ATAN_LO[3];
    }
    let mut x = t;
    // The ladder: FDLIBM's `id` selects the anchor; `None` is the
    // source's `id = -1` (the polynomial-only arm below 7/16).
    let anchor: Option<usize>;
    if x < ATAN_SEVEN_SIXTEENTHS {
        anchor = None;
    } else if x < ATAN_NINETEEN_SIXTEENTHS {
        if x < ATAN_ELEVEN_SIXTEENTHS {
            anchor = Some(0);
            x = (2.0 * x - 1.0) / (2.0 + x);
        } else {
            anchor = Some(1);
            x = (x - 1.0) / (x + 1.0);
        }
    } else if x < ATAN_THIRTY_NINE_SIXTEENTHS {
        anchor = Some(2);
        x = (x - 1.5) / (1.0 + 1.5 * x);
    } else {
        anchor = Some(3);
        x = -1.0 / x;
    }
    // The kernel: the 11 terms split into the odd powers (`s1`) and
    // the even powers (`s2`), each a fixed Horner order.
    let z = x * x;
    let w = z * z;
    let s1 = z
        * (ATAN_POLY[0]
            + w * (ATAN_POLY[2]
                + w * (ATAN_POLY[4]
                    + w * (ATAN_POLY[6] + w * (ATAN_POLY[8] + w * ATAN_POLY[10])))));
    let s2 = w
        * (ATAN_POLY[1]
            + w * (ATAN_POLY[3] + w * (ATAN_POLY[5] + w * (ATAN_POLY[7] + w * ATAN_POLY[9]))));
    match anchor {
        None => x - x * (s1 + s2),
        Some(id) => ATAN_HI[id] - ((x * (s1 + s2) - ATAN_LO[id]) - x),
    }
}

/// The angle whose tangent is `y/x`, for `f32` arguments — the
/// bit-portable replacement for the host-trig angle-recovery sites
/// (re-exported at the crate root as [`crate::atan2`]). The full
/// behavioral specification — the signed-zero law, the infinity
/// table, the quadrant combination, and the measured bounded-error
/// budget — lives in the module banner; the battery below pins it.
pub fn atan2(y: f32, x: f32) -> f32 {
    // The NaN class propagates deterministically (the payload is
    // outside the bit-portability contract, as for host libm).
    if y.is_nan() || x.is_nan() {
        return y + x;
    }
    // Exact widening: every f32 is an exact f64.
    let y64 = y as f64;
    let x64 = x as f64;
    // Signed zero, exact (the class the (−π, π] wrap at the ring
    // seam rides): the sign of a zero `y` survives; a negative `x`
    // (−0.0 included, by its sign bit) selects the π branch.
    if y == 0.0 {
        if x.is_sign_negative() {
            return if y.is_sign_negative() {
                -(std::f64::consts::PI as f32)
            } else {
                std::f64::consts::PI as f32
            };
        }
        return y;
    }
    // The zero axis: any nonzero `y` over a zero `x` is ±π/2.
    if x == 0.0 {
        return if y.is_sign_negative() {
            -(std::f64::consts::FRAC_PI_2 as f32)
        } else {
            std::f64::consts::FRAC_PI_2 as f32
        };
    }
    // The infinity table (FDLIBM e_atan2's, sign for sign).
    if y.is_infinite() && x.is_infinite() {
        let base = if x.is_sign_negative() {
            3.0 * std::f64::consts::FRAC_PI_4
        } else {
            std::f64::consts::FRAC_PI_4
        };
        return if y.is_sign_negative() {
            -(base as f32)
        } else {
            base as f32
        };
    }
    if x.is_infinite() {
        if x.is_sign_negative() {
            return if y.is_sign_negative() {
                -(std::f64::consts::PI as f32)
            } else {
                std::f64::consts::PI as f32
            };
        }
        return if y.is_sign_negative() { -0.0 } else { 0.0 };
    }
    if y.is_infinite() {
        return if y.is_sign_negative() {
            -(std::f64::consts::FRAC_PI_2 as f32)
        } else {
            std::f64::consts::FRAC_PI_2 as f32
        };
    }
    // Both finite and nonzero: the kernel on the positive ratio
    // (one correctly rounded division — the ratio of f32-widened
    // values lives entirely inside f64's exponent range), then the
    // quadrant combination. Each arm rounds once, f64 → f32.
    let z = atan_positive(y64.abs() / x64.abs());
    let angle = if x.is_sign_negative() {
        if y.is_sign_negative() {
            z - std::f64::consts::PI
        } else {
            std::f64::consts::PI - z
        }
    } else if y.is_sign_negative() {
        -z
    } else {
        z
    };
    angle as f32
}

/// `tan(x)` for a finite `f32` angle in radians — the bit-portable
/// QUOTIENT of the [`sin_cos`] pair (the INPUTDET landing's
/// half-FOV route: the editor projection and the pick share one
/// bit-portable focal factor where they shared one host `tan`).
/// Re-exported at the crate root as [`crate::tan`]; the full
/// behavioral specification lives in the module banner.
pub fn tan(x: f32) -> f32 {
    let (sin, cos) = sin_cos(x);
    sin / cos
}

/// `hypot(x, y)` for `f32` arguments — the exact-widened `f64`
/// route (the INPUTDET landing's aim-derivation route: the
/// editor's `y.atan2(x.hypot(z))` pitch factor). Re-exported at
/// the crate root as [`crate::hypot`]; the full behavioral
/// specification lives in the module banner.
pub fn hypot(x: f32, y: f32) -> f32 {
    let x64 = x as f64;
    let y64 = y as f64;
    ((x64 * x64 + y64 * y64).sqrt()) as f32
}

// The FDLIBM `e_pow.c 1.5 04/04/22` tables (the powf direction's
// provenance block in the module banner). The literals are verbatim
// transcriptions — more significant digits than `f64` represents,
// provenance for an auditor — and the battery pins each constant's
// exact bit image. `BP`/`DP_H`/`DP_L` are the (1, 1.5)-anchor
// reduction tables; `L1..L6` the log kernel; `P1..P5` the exp2
// kernel; `LG2*`/`CP*`/`IVLN2*` the log2 conversion constants;
// `OVT` the overflow-boundary slack.
/// FDLIBM `bp` — the interval anchors (`0x3FF0000000000000`,
/// `0x3FF8000000000000`).
const POW_BP: [f64; 2] = [1.0, 1.5];
/// FDLIBM `dp_h` — the high parts of log2(1) and log2(1.5)
/// (`0x0000000000000000`, `0x3FE2B80340000000`).
const POW_DP_H: [f64; 2] = [0.0, 5.84962487220764160156e-01];
/// FDLIBM `dp_l` — the low parts of the same pair
/// (`0x0000000000000000`, `0x3E4CFDEB43CFD006`).
const POW_DP_L: [f64; 2] = [0.0, 1.35003920212974897128e-08];
/// FDLIBM `L1` (log kernel 1; `0x3FE3333333333303`).
const POW_L1: f64 = 5.99999999999994648725e-01;
/// FDLIBM `L2` (log kernel 2; `0x3FDB6DB6DB6FABFF`).
const POW_L2: f64 = 4.28571428578550184252e-01;
/// FDLIBM `L3` (log kernel 3; `0x3FD55555518F264D`).
const POW_L3: f64 = 3.33333329818377432918e-01;
/// FDLIBM `L4` (log kernel 4; `0x3FD17460A91D4101`).
const POW_L4: f64 = 2.72728123808534006489e-01;
/// FDLIBM `L5` (log kernel 5; `0x3FCD864A93C9DB65`).
const POW_L5: f64 = 2.30660745775561754067e-01;
/// FDLIBM `L6` (log kernel 6; `0x3FCA7E284A454EEF`).
const POW_L6: f64 = 2.06975017800338417784e-01;
/// FDLIBM `P1` (exp2 kernel 1; `0x3FC555555555553E`).
const POW_P1: f64 = 1.66666666666666019037e-01;
/// FDLIBM `P2` (exp2 kernel 2; `0xBF66C16C16BEBD93`).
const POW_P2: f64 = -2.77777777770155933842e-03;
/// FDLIBM `P3` (exp2 kernel 3; `0x3F11566AAF25DE2C`).
const POW_P3: f64 = 6.61375632143793436117e-05;
/// FDLIBM `P4` (exp2 kernel 4; `0xBEBBBD41C5D26BF1`).
const POW_P4: f64 = -1.65339022054652515390e-06;
/// FDLIBM `P5` (exp2 kernel 5; `0x3E66376972BEA4D0`).
const POW_P5: f64 = 4.13813679705723846039e-08;
/// FDLIBM `lg2` — ln(2) (`0x3FE62E42FEFA39EF`).
const POW_LG2: f64 = 6.93147180559945286227e-01;
/// FDLIBM `lg2_h` — ln(2)'s high part (`0x3FE62E4300000000`).
const POW_LG2_H: f64 = 6.93147182464599609375e-01;
/// FDLIBM `lg2_l` — ln(2)'s low part (`0xBE205C610CA86C39`).
const POW_LG2_L: f64 = -1.90465429995776804525e-09;
/// FDLIBM `ovt` — the overflow-boundary slack
/// (`-(1024-log2(ovfl+.5ulp))`).
const POW_OVT: f64 = 8.0085662595372944372e-0017;
/// FDLIBM `cp` — 2/(3·ln2) (`0x3FEEC709DC3A03FD`).
const POW_CP: f64 = 9.61796693925975554329e-01;
/// FDLIBM `cp_h` — 2/(3·ln2)'s high part (`0x3FEEC709E0000000`).
const POW_CP_H: f64 = 9.61796700954437255859e-01;
/// FDLIBM `cp_l` — 2/(3·ln2)'s low part (`0xBE3E2FE0145B01F5`).
const POW_CP_L: f64 = -7.02846165095275826516e-09;
/// FDLIBM `ivln2` — 1/ln(2) (`0x3FF71547652B82FE`).
const POW_IVLN2: f64 = 1.44269504088896338700e+00;
/// FDLIBM `ivln2_h` — 1/ln(2)'s high part (`0x3FF7154760000000`).
const POW_IVLN2_H: f64 = 1.44269502162933349609e+00;
/// FDLIBM `ivln2_l` — 1/ln(2)'s low part (`0x3E54AE0BF85DDF44`).
const POW_IVLN2_L: f64 = 1.92596299112661746887e-08;
/// FDLIBM's `tiny`/`huge` overflow/underflow sentinels (the
/// overflow/underflow returns are `±0`/`±∞` through them).
const POW_TINY: f64 = 1.0e-300;
const POW_HUGE: f64 = 1.0e300;

/// The `f64` high word (the sign, exponent and mantissa's top 20
/// bits) — FDLIBM's `__HI`, as an exactly specified bit read.
fn hi(word: f64) -> i32 {
    (word.to_bits() >> 32) as i32
}

/// The `f64` low word (the mantissa's low 32 bits) — FDLIBM's
/// `__LO`.
fn lo(word: f64) -> u32 {
    word.to_bits() as u32
}

/// Zeroes the `f64` low word — FDLIBM's `__LO(x) = 0` (the
/// split-precision carriers).
fn zero_lo(word: f64) -> f64 {
    f64::from_bits(word.to_bits() & 0xFFFF_FFFF_0000_0000)
}

/// Overwrites the `f64` high word — FDLIBM's `__HI(x) = w`.
fn set_hi(word: f64, high: i32) -> f64 {
    f64::from_bits((word.to_bits() & 0xFFFF_FFFF) | ((high as u32 as u64) << 32))
}

/// `2^n` built from bits — exact for the normal range, `0.0` below
/// it and saturation above (the reachable `n` of the final scaling
/// keeps the product's class exact; see the module banner's third
/// recorded deviation).
fn two_pow(n: i64) -> f64 {
    if n > 1023 {
        f64::INFINITY
    } else if n < -1022 {
        0.0
    } else {
        f64::from_bits(((n + 1023) as u64) << 52)
    }
}

/// The FDLIBM `e_pow.c` kernel: `x**y` for `f64` arguments,
/// verbatim in the source's own order (the bit-extraction replaced
/// by the exactly specified helpers above; the subnormal-input
/// rescaling dropped — an `f32`-widened value never reaches it).
/// Private: the public face is [`powf`].
#[allow(clippy::too_many_lines)]
fn pow_kernel(x: f64, y: f64) -> f64 {
    let hx = hi(x);
    let lx = lo(x);
    let hy = hi(y);
    let ly = lo(y);
    let ix = hx & 0x7fff_ffff;
    let iy = hy & 0x7fff_ffff;

    // y == ±0: x**0 = 1.
    if ((iy as u32) | ly) == 0 {
        return 1.0;
    }
    // The NaN class (after the y == 0 law, per C99: x**0 wins).
    if ix > 0x7ff0_0000
        || (ix == 0x7ff0_0000 && lx != 0)
        || iy > 0x7ff0_0000
        || (iy == 0x7ff0_0000 && ly != 0)
    {
        return x + y;
    }
    // Is y an odd integer (when x < 0)? yisint: 0 not an integer,
    // 1 odd, 2 even.
    let mut yisint = 0i32;
    if hx < 0 {
        if iy >= 0x4340_0000 {
            yisint = 2;
        } else if iy >= 0x3ff0_0000 {
            let k = (iy >> 20) - 0x3ff;
            if k > 20 {
                let j = ly >> (52 - k);
                if (j << (52 - k)) == ly {
                    yisint = 2 - (j as i32 & 1);
                }
            } else if ly == 0 {
                let j = iy >> (20 - k);
                if (j << (20 - k)) == iy {
                    yisint = 2 - (j as i32 & 1);
                }
            }
        }
    }
    // Special values of y.
    if ly == 0 {
        if iy == 0x7ff0_0000 {
            // y = ±∞.
            if ((ix - 0x3ff0_0000) | (lx as i32)) == 0 {
                return y - y; // (±1)**±∞ is NaN.
            }
            if ix >= 0x3ff0_0000 {
                return if hy >= 0 { y } else { 0.0 };
            }
            return if hy < 0 { -y } else { 0.0 };
        }
        if iy == 0x3ff0_0000 {
            // y = ±1.
            return if hy < 0 { 1.0 / x } else { x };
        }
        if hy == 0x4000_0000 {
            // y = 2.
            return x * x;
        }
        if hy == 0x3fe0_0000 && hx >= 0 {
            // y = 0.5.
            return x.sqrt();
        }
    }
    let mut ax = x.abs();
    // Special values of x.
    if lx == 0
        && (ix == 0x7ff0_0000 || ix == 0 || ix == 0x3ff0_0000)
    {
        // x = ±0, ±∞, ±1.
        let mut z = ax;
        if hy < 0 {
            z = 1.0 / z;
        }
        if hx < 0 {
            if ((ix - 0x3ff0_0000) | yisint) == 0 {
                return (z - z) / (z - z); // (−1)**non-integer is NaN.
            }
            if yisint == 1 {
                z = -z; // (x < 0)**odd = −(|x|**odd).
            }
        }
        return z;
    }
    let mut n = (hx >> 31) + 1;
    // (x < 0)**(non-integer) is NaN.
    if (n | yisint) == 0 {
        return (x - x) / (x - x);
    }
    // The sign of a (negative base)**odd-integer result.
    let s = if (n | (yisint - 1)) == 0 { -1.0 } else { 1.0 };
    // |y| huge.
    let t1;
    let t2;
    if iy > 0x41e0_0000 {
        // |y| > 2**31.
        if iy > 0x43f0_0000 {
            // |y| > 2**64: must over/underflow.
            if ix <= 0x3fef_ffff {
                return if hy < 0 {
                    POW_HUGE * POW_HUGE
                } else {
                    POW_TINY * POW_TINY
                };
            }
            if ix >= 0x3ff0_0000 {
                return if hy > 0 {
                    POW_HUGE * POW_HUGE
                } else {
                    POW_TINY * POW_TINY
                };
            }
        }
        // Over/underflow unless x is close to one.
        if ix < 0x3fef_ffff {
            return if hy < 0 {
                s * POW_HUGE * POW_HUGE
            } else {
                s * POW_TINY * POW_TINY
            };
        }
        if ix > 0x3ff0_0000 {
            return if hy > 0 {
                s * POW_HUGE * POW_HUGE
            } else {
                s * POW_TINY * POW_TINY
            };
        }
        // |1 − x| tiny: the series log.
        let t = ax - 1.0;
        let w = (t * t) * (0.5 - t * (0.3333333333333333333333 - t * 0.25));
        let u = POW_IVLN2_H * t;
        let v = t * POW_IVLN2_L - w * POW_IVLN2;
        let sum = u + v;
        t1 = zero_lo(sum);
        t2 = v - (t1 - u);
    } else {
        n = 0;
        // (The subnormal rescaling is dropped — see the banner.)
        n += (ix >> 20) - 0x3ff;
        let j = ix & 0x000f_ffff;
        let mut ix = j | 0x3ff0_0000;
        let k: i32;
        if j <= 0x3988E {
            k = 0;
        } else if j < 0xBB67A {
            k = 1;
        } else {
            k = 0;
            n += 1;
            ix -= 0x0010_0000;
        }
        ax = set_hi(ax, ix);
        // ss = s_h + s_l = (x − 1)/(x + 1) or (x − 1.5)/(x + 1.5).
        let u = ax - POW_BP[k as usize];
        let v = 1.0 / (ax + POW_BP[k as usize]);
        let ss = u * v;
        let s_h = zero_lo(ss);
        // t_h = ax + bp[k], high.
        let t_h = set_hi(0.0, ((ix >> 1) | 0x2000_0000) + 0x0008_0000 + (k << 18));
        let t_l = ax - (t_h - POW_BP[k as usize]);
        let s_l = v * ((u - s_h * t_h) - s_h * t_l);
        // log(ax).
        let s2 = ss * ss;
        let mut r = s2 * s2
            * (POW_L1
                + s2 * (POW_L2 + s2 * (POW_L3 + s2 * (POW_L4 + s2 * (POW_L5 + s2 * POW_L6)))));
        r += s_l * (s_h + ss);
        let s2 = s_h * s_h;
        let t_h_sum = 3.0 + s2 + r;
        let t_h = zero_lo(t_h_sum);
        let t_l = r - ((t_h - 3.0) - s2);
        // u + v = ss·(1 + …).
        let u = s_h * t_h;
        let v = s_l * t_h + t_l * ss;
        // 2/(3·log2)·(ss + …).
        let p_h_sum = u + v;
        let p_h = zero_lo(p_h_sum);
        let p_l = v - (p_h - u);
        let z_h = POW_CP_H * p_h;
        let z_l = POW_CP_L * p_h + p_l * POW_CP + POW_DP_L[k as usize];
        // log2(ax) = n + dp_h + z_h + z_l.
        let t = n as f64;
        let t1_sum = ((z_h + z_l) + POW_DP_H[k as usize]) + t;
        t1 = zero_lo(t1_sum);
        t2 = z_l - (((t1 - t) - POW_DP_H[k as usize]) - z_h);
    }
    // Split y into y1 + y2 and compute (y1 + y2)·(t1 + t2).
    let y1 = zero_lo(y);
    let p_l = (y - y1) * t1 + y * t2;
    let mut p_h = y1 * t1;
    let mut z = p_l + p_h;
    let mut j = hi(z);
    let i = lo(z);
    if j >= 0x4090_0000 {
        // z >= 1024.
        if ((j - 0x4090_0000) | (i as i32)) != 0 {
            return s * POW_HUGE * POW_HUGE;
        }
        if p_l + POW_OVT > z - p_h {
            return s * POW_HUGE * POW_HUGE;
        }
    } else if (j & 0x7fff_ffff) >= 0x4090_cc00 {
        // z <= −1075.
        if ((j - (-0x3F6F_3400i32)) | (i as i32)) != 0 {
            return s * POW_TINY * POW_TINY;
        }
        if p_l <= z - p_h {
            return s * POW_TINY * POW_TINY;
        }
    }
    // 2**(p_h + p_l).
    let i = j & 0x7fff_ffff;
    let mut k = ((i >> 20) - 0x3ff) as i32;
    let mut n = 0i32;
    if i > 0x3fe0_0000 {
        // |z| > 0.5: n = [z + 0.5].
        let nj = j + (0x0010_0000 >> (k + 1));
        k = ((nj & 0x7fff_ffff) >> 20) - 0x3ff;
        let t = set_hi(0.0, nj & !(0x000f_ffff >> k));
        n = (((nj & 0x000f_ffff) | 0x0010_0000) >> (20 - k)) as i32;
        if j < 0 {
            n = -n;
        }
        p_h -= t;
    }
    let t = zero_lo(p_l + p_h);
    let u = t * POW_LG2_H;
    let v = (p_l - (t - p_h)) * POW_LG2 + t * POW_LG2_L;
    z = u + v;
    let w = v - (z - u);
    let t = z * z;
    let t1 = z - t * (POW_P1 + t * (POW_P2 + t * (POW_P3 + t * (POW_P4 + t * POW_P5))));
    let r = (z * t1) / (t1 - 2.0) - (w + z * w);
    z = 1.0 - (r - z);
    j = hi(z);
    j += n << 20;
    if (j >> 20) <= 0 {
        // The subnormal output rescale (see the banner's third
        // recorded deviation).
        s * (z * two_pow(n as i64))
    } else {
        s * set_hi(z, j)
    }
}

/// `x**y` for `f32` arguments — the bit-portable power (the
/// INPUTDET landing's fractional-zoom route: the editor's wheel
/// ratio `step**notches`, whose host `powf` ulps moved the
/// navigated camera and through it every authored byte cast from
/// that pose). The construction is `sin_cos`'s own law: exact
/// widening, the FDLIBM `e_pow.c` kernel verbatim in `f64`, one
/// `f64 → f32` narrowing. Re-exported at the crate root as
/// [`crate::powf`]; the full behavioral specification lives in the
/// module banner.
pub fn powf(x: f32, y: f32) -> f32 {
    pow_kernel(x as f64, y as f64) as f32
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

    // ===================================================================
    // The atan2 batteries (the DEAUTH landing).
    // ===================================================================

    /// The exact bit images of the FDLIBM atan tables — the
    /// transcription's own guard (the `sin_cos` coefficient pins'
    /// own law: a mistyped decimal literal fails here against its
    /// documented hex image).
    #[test]
    fn atan_tables_pin_their_fdlibm_bit_images() {
        let hi = [
            0x3FDD_AC67_0561_BB4Fu64,
            0x3FE9_21FB_5444_2D18,
            0x3FEF_730B_D281_F69B,
            0x3FF9_21FB_5444_2D18,
        ];
        let lo = [
            0x3C7A_2B7F_222F_65E2u64,
            0x3C81_A626_3314_5C07,
            0x3C70_0788_7AF0_CBBD,
            0x3C91_A626_3314_5C07,
        ];
        let poly = [
            0x3FD5_5555_5555_550Du64,
            0xBFC9_9999_9998_EBC4,
            0x3FC2_4924_9200_83FF,
            0xBFBC_71C6_FE23_1671,
            0x3FB7_45CD_C54C_206E,
            0xBFB3_B0F2_AF74_9A6D,
            0x3FB1_0D66_A0D0_3D51,
            0xBFAD_DE2D_52DE_FD9A,
            0x3FA9_7B4B_2476_0DEB,
            0xBFA2_B444_2C6A_6C2F,
            0x3F90_AD3A_E322_DA11,
        ];
        for (index, bits) in hi.iter().enumerate() {
            assert_eq!(ATAN_HI[index].to_bits(), *bits, "atanhi[{index}]");
        }
        for (index, bits) in lo.iter().enumerate() {
            assert_eq!(ATAN_LO[index].to_bits(), *bits, "atanlo[{index}]");
        }
        for (index, bits) in poly.iter().enumerate() {
            assert_eq!(ATAN_POLY[index].to_bits(), *bits, "aT[{index}]");
        }
    }

    /// The signed-zero law, the zero axis and the infinity table —
    /// bit-exact, the IEEE-mandated classes (the exactness the
    /// `(−π, π]` wrap convention at the ring seam rides: a zero
    /// `y` over a negative `x` is exactly ±π, sign of the zero).
    #[test]
    fn atan2_signed_zero_axes_and_infinities_are_bit_exact() {
        // (y, x, expected output bits).
        let cases: &[(f32, f32, u32)] = &[
            // atan2(±0, +anything) = ±0 — the sign of the zero y.
            (0.0, 1.0, 0x0000_0000),
            (-0.0, 1.0, 0x8000_0000),
            (0.0, 0.0, 0x0000_0000),
            (-0.0, 0.0, 0x8000_0000),
            (0.0, f32::INFINITY, 0x0000_0000),
            (-0.0, f32::INFINITY, 0x8000_0000),
            // atan2(±0, −anything) = ±π — including the −0.0 x.
            (0.0, -1.0, 0x4049_0FDB),
            (-0.0, -1.0, 0xC049_0FDB),
            (0.0, -0.0, 0x4049_0FDB),
            (-0.0, -0.0, 0xC049_0FDB),
            (0.0, f32::NEG_INFINITY, 0x4049_0FDB),
            (-0.0, f32::NEG_INFINITY, 0xC049_0FDB),
            // The zero axis: ±π/2, sign of y.
            (1.0, 0.0, 0x3FC9_0FDB),
            (-1.0, 0.0, 0xBFC9_0FDB),
            (1.0, -0.0, 0x3FC9_0FDB),
            (-1.0, -0.0, 0xBFC9_0FDB),
            (f32::INFINITY, 1.0, 0x3FC9_0FDB),
            (f32::NEG_INFINITY, 1.0, 0xBFC9_0FDB),
            // The infinity pairs: ±π/4 and ±3π/4.
            (f32::INFINITY, f32::INFINITY, 0x3F49_0FDB),
            (f32::NEG_INFINITY, f32::INFINITY, 0xBF49_0FDB),
            (f32::INFINITY, f32::NEG_INFINITY, 0x4016_CBE4),
            (f32::NEG_INFINITY, f32::NEG_INFINITY, 0xC016_CBE4),
            // A finite y against an infinite x: ±0 or ±π.
            (1.0, f32::INFINITY, 0x0000_0000),
            (-1.0, f32::INFINITY, 0x8000_0000),
            (1.0, f32::NEG_INFINITY, 0x4049_0FDB),
            (-1.0, f32::NEG_INFINITY, 0xC049_0FDB),
        ];
        for &(y, x, expected) in cases {
            assert_eq!(
                atan2(y, x).to_bits(),
                expected,
                "atan2({y:e}, {x:e}) left the mandated class"
            );
        }
    }

    /// The golden known-answer table: the exact f32 bit images at
    /// the specified boundary and consumer inputs, MEASURED once at
    /// the landing and frozen (any divergence is an investigation,
    /// never a silent re-pin). DERIVATION (the review's
    /// corroboration discipline): every row below is bit-identical
    /// to the independent oracle — the host libm's f64 `atan2`
    /// (correctly rounded to f64) narrowed once to f32 — including
    /// the ring-class row, where the HOST f32 `atan2` seam this
    /// route replaced measures 1 ulp OFF this value (the swap's
    /// byte-movement witness class, retained with the lane's
    /// evidence). These pins ARE the cross-platform comparison's
    /// anchor: the same constants hold on every platform, debug and
    /// release, because nothing platform-variant is on the path.
    #[test]
    fn atan2_golden_bit_table_pins_the_specified_route() {
        // (y bits, x bits, expected output bits).
        let cases: &[(u32, u32, u32)] = &[
            // The ring-drag geometry class — the pair where the
            // host f32 seam is 1 ulp off this route (the swap moves
            // authored bytes here; the mirrored row pins the
            // oddness the quadrant map carries).
            (0xBF4A_8C16, 0x3F1B_089A, 0xBF6A_E13F),
            (0x3F4A_8C16, 0x3F1B_089A, 0x3F6A_E13F),
            // The four quadrant diagonals (±π/4, ±3π/4).
            (0x3F80_0000, 0x3F80_0000, 0x3F49_0FDB),
            (0x3F80_0000, 0xBF80_0000, 0x4016_CBE4),
            (0xBF80_0000, 0xBF80_0000, 0xC016_CBE4),
            (0xBF80_0000, 0x3F80_0000, 0xBF49_0FDB),
            // The kernel ladder's seams — |y/x| at 7/16, 11/16,
            // 19/16, 39/16 and past the last anchor.
            (0x3EE0_0000, 0x3F80_0000, 0x3ED3_2776),
            (0x3F30_0000, 0x3F80_0000, 0x3F1A_2F81),
            (0x3F98_0000, 0x3F80_0000, 0x3F5E_F387),
            (0x401C_0000, 0x3F80_0000, 0x3F97_3AB9),
            (0x4020_0000, 0x3F80_0000, 0x3F98_5B6C),
            // The snap-grid angle classes (15°, 30°, 45° — the
            // rotation ladder's rung geometry).
            (0x3E84_83EE, 0x3F77_46EA, 0x3E86_0A92),
            (0x3F00_0000, 0x3F5D_B3D7, 0x3F06_0A92),
            (0x3F35_04F3, 0x3F35_04F3, 0x3F49_0FDB),
            // The editor aim classes (the fixed camera's offset
            // shape and its pitch side).
            (0x40A0_0000, 0x40E0_0000, 0x3F1E_C8AC),
            (0x4060_0000, 0x4109_999A, 0x3EC5_E427),
            // The extreme-ratio tails: the 2^66 kernel arm and the
            // sub-ulp tail (a tiny ratio narrows to +0.0 — the
            // correctly rounded value; a subnormal y over 1.0
            // returns the ratio, i.e. y itself, exactly).
            (0x7E96_7699, 0x006C_E3EE, 0x3FC9_0FDB),
            (0x006C_E3EE, 0x7E96_7699, 0x0000_0000),
            (0x0000_02CA, 0x3F80_0000, 0x0000_02CA),
            (0x3F80_0000, 0x0000_02CA, 0x3FC9_0FDB),
        ];
        for &(y_bits, x_bits, expected) in cases {
            let y = f32::from_bits(y_bits);
            let x = f32::from_bits(x_bits);
            assert_eq!(
                atan2(y, x).to_bits(),
                expected,
                "atan2({y:e}, {x:e}) bit image moved — the golden route pin"
            );
        }
    }

    /// The exact oddness: atan2(−y, x) = −atan2(y, x) BIT-EXACTLY
    /// — the ratio feeds the same kernel bits and the quadrant map
    /// mirrors the sign, a structural invariant of the specified
    /// pipeline (the golden table's mirrored pair at the scale of a
    /// sweep), not a tolerance.
    #[test]
    fn atan2_is_bit_odd_in_the_first_argument() {
        for &(y, x) in atan2_anchor_pairs().iter() {
            let positive = atan2(y, x);
            let negative = atan2(-y, x);
            assert_eq!(
                negative.to_bits(),
                (-positive).to_bits(),
                "atan2(−{y:e}, {x:e}) must be the exact negation"
            );
        }
    }

    /// The snap-grid stability law (the charter's snap-boundary
    /// class): for every rotation-ladder step and every rung of the
    /// full turn, the angle recovered from the bit-portable
    /// `(sin, cos)` pair of the rung angle lands on the rung it
    /// aims at — the snap quotient NEVER flips a rung. The
    /// recovered-vs-principal deviation is the COMPOSITION of
    /// `sin_cos`'s f64-wrapped reduction with this route's own
    /// knife-edge (a few f32 ulp; MEASURED max 6 ulp at the landing
    /// — two wrapping arithmetic paths agree to that and no
    /// tighter, which is precisely why the assertion below binds
    /// the RUNG INDEX, the invariant the ring seam's
    /// wrap-and-snap composition actually needs: the quotient's
    /// deviation is ~10⁻⁶ against the 0.5 round threshold, five
    /// orders of headroom). The composed landing law itself —
    /// through the real `wrap_angle`/`snap_to_step` — is pinned in
    /// engine-slice.
    #[test]
    fn atan2_snap_grid_recovery_never_flips_a_rung() {
        let steps_degrees = [5.0f32, 10.0, 15.0, 22.5, 30.0, 45.0];
        for &step_degrees in &steps_degrees {
            let step = step_degrees.to_radians();
            let rungs = (360.0 / step_degrees).round() as i32;
            for k in 0..rungs {
                let theta = k as f32 * step;
                // The pair describes theta mod 2π; the principal
                // spelling (the past-π rungs wrap negative — the
                // branch cut both spellings of π name the same grid
                // point).
                let principal = if theta < std::f32::consts::PI {
                    theta
                } else {
                    theta - std::f32::consts::TAU
                };
                let (s, c) = sin_cos(theta);
                let recovered = atan2(s, c);
                // The sanity envelope: the recovered angle sits
                // within 1e-4 of the principal (five orders inside
                // the smallest step's half-rung 0.0436).
                assert!(
                    (recovered - principal).abs() < 1.0e-4,
                    "step {step_degrees}° rung {k}: recovered {recovered:e} \
                     left the rung's neighborhood ({principal:e})"
                );
                // The stability law with teeth: the snap quotient
                // (round-half-away, `snap_to_step`'s own
                // quantization shape — the composed law through the
                // real function is engine-slice's) must select the
                // rung the pointer aimed at.
                let quotient = recovered / step;
                let selected = if quotient >= 0.0 {
                    (quotient + 0.5) as i64
                } else {
                    (quotient - 0.5) as i64
                };
                let expected = if theta < std::f32::consts::PI {
                    k as i64
                } else {
                    k as i64 - rungs as i64
                };
                assert_eq!(
                    selected, expected,
                    "step {step_degrees}° rung {k}: the recovery flipped the snap rung"
                );
            }
        }
    }

    /// THE bounded-error battery: the stratified pair grid — every
    /// sign × exponent class × mantissa stratum of BOTH arguments,
    /// crossed — stays within 1 ulp of the reference oracle (the
    /// host f64 libm `atan2`, correctly rounded to f64, narrowed
    /// once to f32). MEASURED at the landing: 0 ulp over the whole
    /// grid (the knife-edge class where a bounded-error route may
    /// round one ulp off the correctly rounded narrowing is rare by
    /// construction — the f64 pipeline's error sits eight orders
    /// below the f32 half-ulp); the full-axis exhaustive sweeps
    /// (every f32 bit pattern of one argument against five fixed
    /// others) measured max 1 ulp over ~2.2·10¹⁰ comparisons and
    /// run as the protocol leg below. Finite inputs never produce
    /// non-finite outputs, and the range stays inside [−π, π].
    #[test]
    fn atan2_stays_within_one_ulp_of_the_narrowed_reference() {
        let anchors = atan2_anchor_values();
        let mut worst = 0u32;
        for &y in &anchors {
            for &x in &anchors {
                let mine = atan2(y, x);
                let reference = ((y as f64).atan2(x as f64)) as f32;
                assert!(
                    mine.is_finite(),
                    "atan2({y:e}, {x:e}) left the finite range"
                );
                assert!(
                    (-std::f32::consts::PI..=std::f32::consts::PI).contains(&mine),
                    "atan2({y:e}, {x:e}) left [−π, π]: {mine:e}"
                );
                let distance = ordered_ulp_distance(mine, reference);
                worst = worst.max(distance);
                assert!(
                    distance <= 1,
                    "atan2({y:e}, {x:e}) = {mine:e} is {distance} ulp off the \
                     narrowed reference {reference:e}"
                );
            }
        }
    }

    /// The protocol leg (IGNORED in the default suite — minutes,
    /// not milliseconds; run in release): every f32 bit pattern of
    /// one argument against five fixed others, both signs — the
    /// full-axis exhaustive comparison vs the reference oracle, and
    /// the host f32 seam's divergence census (the swap's
    /// byte-movement evidence). The cross-platform byte-comparison
    /// protocol (engine-slice `app::input_math`) runs this leg on
    /// each platform and compares the printed summaries; the
    /// missing-platform legs are MARKED OPEN there.
    #[test]
    #[ignore = "the exhaustive axes take minutes; the protocol runs them in release"]
    fn atan2_full_axis_exhaustive_sweep_vs_the_reference() {
        let fixed = [-1.0f32, 1.0, -0.5, 3.0, 1.0e-20];
        let mut worst = 0u32;
        let mut divergent_from_host = 0u64;
        let mut total = 0u64;
        for &x in &fixed {
            for bits in 0..=u32::MAX {
                let y = f32::from_bits(bits);
                if !y.is_finite() {
                    continue;
                }
                let mine = atan2(y, x);
                let reference = ((y as f64).atan2(x as f64)) as f32;
                let distance = ordered_ulp_distance(mine, reference);
                worst = worst.max(distance);
                if mine.to_bits() != y.atan2(x).to_bits() {
                    divergent_from_host += 1;
                }
                total += 1;
            }
        }
        println!(
            "EXHAUSTIVE AXES: {total} comparisons, max ulp vs the narrowed \
             reference = {worst}, host f32 seam divergent = {divergent_from_host}"
        );
        assert!(worst <= 1, "the exhaustive sweep exceeded the 1 ulp budget");
    }

    /// The comparison grid's anchor values: every sign × exponent
    /// class × mantissa stratum, plus the zeros, the extreme
    /// subnormals and the infinities. Shared by the oddness sweep
    /// (pairs against a fixed x set) and the bounded-error grid.
    fn atan2_anchor_values() -> Vec<f32> {
        let mut anchors = Vec::new();
        for &sign in &[1.0f32, -1.0] {
            for exponent in 0..=255u32 {
                for &mantissa in &[1u32, 0x20_0000, 0x7F_FFFF] {
                    let bits = (exponent << 23) | mantissa;
                    let value = f32::from_bits(bits) * sign;
                    if value.is_finite() && value != 0.0 {
                        anchors.push(value);
                    }
                }
            }
            // The signed zeros, the smallest subnormal, and the
            // infinities.
            anchors.push(0.0 * sign);
            anchors.push(f32::from_bits(1) * sign);
            anchors.push(f32::INFINITY * sign);
        }
        anchors
    }

    /// The oddness sweep's pairs: the anchors crossed with a fixed
    /// x set that spans the quadrants and the ladder's arms.
    fn atan2_anchor_pairs() -> Vec<(f32, f32)> {
        let fixed = [-3.0f32, -1.0, -0.4375, 0.4375, 1.0, 2.4375, 1.0e20];
        atan2_anchor_values()
            .into_iter()
            .flat_map(|y| fixed.into_iter().map(move |x| (y, x)))
            .collect()
    }

    /// The ordered ulp distance between two finite f32s of the same
    /// sign (the total-order mapping's difference; cross-sign
    /// distances are meaningless for this metric and never asserted).
    fn ordered_ulp_distance(a: f32, b: f32) -> u32 {
        if a == b {
            return 0;
        }
        let key = |v: f32| -> u64 {
            let bits = v.to_bits();
            if bits & 0x8000_0000 != 0 {
                (!(bits as u64)) & 0xFFFF_FFFF
            } else {
                (bits as u64) | 0x1_0000_0000
            }
        };
        let (ka, kb) = (key(a), key(b));
        (ka.max(kb) - ka.min(kb)) as u32
    }

    /// The exact bit images of the FDLIBM `e_pow.c` tables — the
    /// transcription's own guard (the `atan2` tables' own law).
    #[test]
    fn pow_tables_pin_their_fdlibm_bit_images() {
        assert_eq!(POW_BP[1].to_bits(), 0x3FF8_0000_0000_0000);
        assert_eq!(POW_DP_H[1].to_bits(), 0x3FE2_B803_4000_0000);
        assert_eq!(POW_DP_L[1].to_bits(), 0x3E4C_FDEB_43CF_D006);
        assert_eq!(POW_L1.to_bits(), 0x3FE3_3333_3333_3303);
        assert_eq!(POW_L2.to_bits(), 0x3FDB_6DB6_DB6F_ABFF);
        assert_eq!(POW_L3.to_bits(), 0x3FD5_5555_518F_264D);
        assert_eq!(POW_L4.to_bits(), 0x3FD1_7460_A91D_4101);
        assert_eq!(POW_L5.to_bits(), 0x3FCD_864A_93C9_DB65);
        assert_eq!(POW_L6.to_bits(), 0x3FCA_7E28_4A45_4EEF);
        assert_eq!(POW_P1.to_bits(), 0x3FC5_5555_5555_553E);
        assert_eq!(POW_P2.to_bits(), 0xBF66_C16C_16BE_BD93);
        assert_eq!(POW_P3.to_bits(), 0x3F11_566A_AF25_DE2C);
        assert_eq!(POW_P4.to_bits(), 0xBEBB_BD41_C5D2_6BF1);
        assert_eq!(POW_P5.to_bits(), 0x3E66_3769_72BE_A4D0);
        assert_eq!(POW_LG2.to_bits(), 0x3FE6_2E42_FEFA_39EF);
        assert_eq!(POW_LG2_H.to_bits(), 0x3FE6_2E43_0000_0000);
        assert_eq!(POW_LG2_L.to_bits(), 0xBE20_5C61_0CA8_6C39);
        assert_eq!(POW_CP.to_bits(), 0x3FEE_C709_DC3A_03FD);
        assert_eq!(POW_CP_H.to_bits(), 0x3FEE_C709_E000_0000);
        assert_eq!(POW_CP_L.to_bits(), 0xBE3E_2FE0_145B_01F5);
        assert_eq!(POW_IVLN2.to_bits(), 0x3FF7_1547_652B_82FE);
        assert_eq!(POW_IVLN2_H.to_bits(), 0x3FF7_1547_6000_0000);
        assert_eq!(POW_IVLN2_L.to_bits(), 0x3E54_AE0B_F85D_DF44);
    }

    /// The `tan` contract's exact classes: signed zero is exact
    /// (the pair's own law), and the `f32` neighbors of π/2 stay
    /// finite (the pair's cos is never exactly zero there — the
    /// quotient is a large finite value, never an infinity).
    #[test]
    fn tan_signed_zero_is_exact_and_the_poles_stay_finite() {
        assert_eq!(tan(0.0).to_bits(), 0x0);
        assert_eq!(tan(-0.0).to_bits(), 0x8000_0000);
        let below = std::f32::consts::FRAC_PI_2;
        assert!(tan(below).is_finite());
        let above = f32::from_bits(std::f32::consts::FRAC_PI_2.to_bits() + 1);
        assert!(tan(above).is_finite());
        // The bit-portable route's own value at the editor's
        // half-FOV constant (the projection's focal factor — the
        // literal every platform must agree on).
        let half = (50.0f32 / 2.0).to_radians();
        assert_eq!(tan(half).to_bits(), 0x3EEE_BFE1);
    }

    /// The `tan` route's bounded distance to the host `f32` tan
    /// over a representative grid: the quotient construction is
    /// NOT a correctly-rounded-tan claim — the measured budget is
    /// pinned (the count itself is platform evidence, printed, never
    /// asserted to a single value; only the BOUND is the contract).
    #[test]
    fn tan_stays_within_the_budget_of_the_host_route() {
        let mut worst = 0u32;
        let mut differing = 0u32;
        let mut total = 0u32;
        for step in -60i32..=60 {
            let angle = step as f32 * 0.037;
            let route = tan(angle);
            let host = angle.tan();
            total += 1;
            if route.to_bits() != host.to_bits() {
                differing += 1;
            }
            if route.is_finite() && host.is_finite() {
                worst = worst.max(ordered_ulp_distance(route, host));
            }
        }
        println!(
            "tan census: {differing}/{total} grid points differ from host tan, worst \
             {worst} ulp (this platform's libm; the bound is the contract)"
        );
        assert!(
            worst <= 8,
            "the quotient route must stay within 8 ulp of the host tan (measured \
             {worst})"
        );
    }

    /// The `hypot` contract's exact classes: the 3-4-5 triangle is
    /// exact (the widened squares and the root are exact in f64),
    /// signed zeros collapse to +0, infinity wins over any finite,
    /// and the widened route's own bit images are pinned for the
    /// aim-derivation family.
    #[test]
    fn hypot_exact_classes_and_bit_pins() {
        assert_eq!(hypot(3.0, 4.0), 5.0);
        assert_eq!(hypot(0.0, 0.0).to_bits(), 0x0);
        assert_eq!(hypot(-0.0, -0.0).to_bits(), 0x0);
        assert_eq!(hypot(f32::INFINITY, -3.0), f32::INFINITY);
        assert_eq!(hypot(-3.0, f32::NEG_INFINITY), f32::INFINITY);
        assert!(hypot(f32::NAN, 1.0).is_nan());
        // The aim-derivation family's own bit images (the horizontal
        // factor the editor's pitch consumes — literals every
        // platform must agree on).
        assert_eq!(hypot(-5.0, 7.0).to_bits(), 0x4109_A320);
        assert_eq!(hypot(1.5, -2.5).to_bits(), 0x403A_9728);
    }

    /// The `hypot` route's bounded distance to the host `f32`
    /// hypot over a representative grid (the count is platform
    /// evidence, printed; the BOUND is the contract).
    #[test]
    fn hypot_stays_within_the_budget_of_the_host_route() {
        let mut worst = 0u32;
        let mut differing = 0u32;
        let mut total = 0u32;
        for a_step in -12i32..=12 {
            for b_step in -12i32..=12 {
                let (a, b) = (a_step as f32 * 0.61, b_step as f32 * 1.13);
                let route = hypot(a, b);
                let host = a.hypot(b);
                total += 1;
                if route.to_bits() != host.to_bits() {
                    differing += 1;
                }
                worst = worst.max(ordered_ulp_distance(route, host));
            }
        }
        println!(
            "hypot census: {differing}/{total} grid points differ from host hypot, \
             worst {worst} ulp (this platform's libm; the bound is the contract)"
        );
        assert!(
            worst <= 4,
            "the widened route must stay within 4 ulp of the host hypot (measured \
             {worst})"
        );
    }

    /// The `powf` special-value table (the C99 rows the f32
    /// callers can reach): x**0 is 1 for every x including NaN and
    /// infinity, NaN propagates outside that law, ±1**±∞ is NaN,
    /// +0**negative is +∞, +0**positive is +0, and the negative
    /// base follows the odd/even-integer sign law.
    #[test]
    fn powf_special_value_table() {
        assert_eq!(powf(0.9, 0.0), 1.0);
        assert_eq!(powf(-2.5, 0.0), 1.0);
        assert_eq!(powf(f32::NAN, 0.0), 1.0);
        assert_eq!(powf(f32::INFINITY, 0.0), 1.0);
        assert!(powf(f32::NAN, 2.0).is_nan());
        assert!(powf(1.0, f32::INFINITY).is_nan());
        assert!(powf(-1.0, f32::INFINITY).is_nan());
        assert_eq!(powf(0.0, -1.0), f32::INFINITY);
        assert_eq!(powf(0.0, 1.0), 0.0);
        assert_eq!(powf(f32::INFINITY, 1.0), f32::INFINITY);
        assert_eq!(powf(f32::INFINITY, -1.0), 0.0);
        assert_eq!(powf(2.0, -1.0), 0.5);
        // (negative)**odd is negative, (negative)**even positive,
        // (negative)**non-integer is NaN.
        assert_eq!(powf(-2.0, 3.0), -8.0);
        assert_eq!(powf(-2.0, 2.0), 4.0);
        assert!(powf(-2.0, 0.5).is_nan());
    }

    /// The published accuracy law: `pow(integer, integer)` returns
    /// the correct integer when representable — the exactness the
    /// zoom's integer-notch family rides.
    #[test]
    fn powf_integer_powers_are_exact() {
        assert_eq!(powf(2.0, 10.0), 1024.0);
        assert_eq!(powf(0.5, 3.0), 0.125);
        assert_eq!(powf(10.0, 9.0), 1.0e9);
        assert_eq!(powf(-2.0, 7.0), -128.0);
        assert_eq!(powf(3.0, 0.0), 1.0);
        assert_eq!(powf(0.9, 1.0), 0.9);
    }

    /// The `powf` route's bounded distance to the host `f64` pow
    /// narrowed once (the correctly rounded reference the DEAUTH
    /// batteries used) over the editor's zoom family and a
    /// stratified grid: the published claim is "nearly rounded";
    /// the measured budget is pinned (the count is platform
    /// evidence, printed; the BOUND is the contract).
    #[test]
    fn powf_stays_within_the_budget_of_the_narrowed_reference() {
        let reference = |base: f32, exponent: f32| -> f32 {
            ((base as f64).powf(exponent as f64)) as f32
        };
        let mut worst = 0u32;
        let mut differing = 0u32;
        let mut total = 0u32;
        for base in [0.9f32, 0.5, 1.1, 2.0, 3.7] {
            for notch in -16i32..=16 {
                let exponent = notch as f32 * 0.25;
                let route = powf(base, exponent);
                let host = reference(base, exponent);
                total += 1;
                if route.to_bits() != host.to_bits() {
                    differing += 1;
                }
                worst = worst.max(ordered_ulp_distance(route, host));
            }
        }
        println!(
            "powf census: {differing}/{total} grid points differ from the narrowed \
             reference, worst {worst} ulp (this platform's libm; the bound is the \
             contract)"
        );
        assert!(
            worst <= 4,
            "the FDLIBM route must stay within 4 ulp of the narrowed reference \
             (measured {worst})"
        );
    }

    /// The editor's zoom family's own bit images — `0.9**notches`
    /// over the wheel's notch ladder, the literals every platform
    /// must agree on once the ratio rides this route (the literal
    /// the engine-slice zoom witness consumes).
    #[test]
    fn powf_pins_the_editor_zoom_family() {
        let expected: &[(f32, u32)] = &[
            (-2.5, 0x3FA6_929A),
            (-1.0, 0x3F8E_38E4),
            (-0.5, 0x3F86_EC81),
            (0.25, 0x3F79_584F),
            (0.5, 0x3F72_DCE8),
            (1.0, 0x3F66_6666),
            (1.5, 0x3F5A_939E),
            (2.0, 0x3F4F_5C28),
            (3.75, 0x3F2C_71CA),
        ];
        for &(notches, bits) in expected {
            assert_eq!(
                powf(0.9, notches).to_bits(),
                bits,
                "the zoom ratio 0.9**{notches} must be the pinned literal"
            );
        }
    }
}
