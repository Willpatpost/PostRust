//! Minimal column-major 4×4 matrix math for the Stage 2 camera.
//!
//! Camera/navigation **policy** lives in the application (Stage 2
//! authorization, item 2) — these are pure numeric helpers, not reusable
//! engine mechanisms.

/// Column-major 4×4 matrix (matches GLSL `mat4` memory layout and the
/// renderer's push-constant bytes).
pub type Mat4 = [[f32; 4]; 4];

pub fn identity() -> Mat4 {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Matrix product `a · b`.
pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [[0.0; 4]; 4];
    for (column, out_column) in out.iter_mut().enumerate() {
        for row in 0..4 {
            out_column[row] = a[0][row] * b[column][0]
                + a[1][row] * b[column][1]
                + a[2][row] * b[column][2]
                + a[3][row] * b[column][3];
        }
    }
    out
}

/// Right-handed perspective projection authoring a y-UP NDC (the
/// GLSL/WebGPU convention the shaders are written in), with depth
/// mapped to [0, 1] for `LESS` depth comparison. Vulkan's y-DOWN NDC
/// conversion happens exactly ONCE, at the shader boundary: the
/// build-time shader compilation (engine-wgslc since E6-4, byte-
/// identical to the former pinned naga's) emits the ADJUST_COORDINATE_SPACE
/// epilogue (an OpFNegate on `gl_Position.y` — pinned by
/// engine-renderer's
/// `emitted_vertex_shaders_carry_the_position_y_adjustment`). This
/// matrix must NOT negate Y itself: composing the two flips rendered
/// the world upside down (the owner-reported 2026-11-17 defect — a
/// world point above the camera landed at the BOTTOM of the screen).
pub fn perspective(fov_y_radians: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    // Host `tan`, deliberately: engine-core's bit-portable route
    // exposes `sin`/`cos` only, and an `s/c` quotient is not
    // bit-identical to libm `tan` — swapping it would move the
    // projection (and the pick ray's shared half-fov) by a
    // documented-but-unrequired amount. `pointer_ray` computes the
    // same half-angle: `(deg/2).to_radians()` and
    // `deg.to_radians()/2` are bit-identical for f32, so both sites
    // call the same host `tan` on the same bits and the
    // projection/pick identity is the shared host call; the residual
    // is recorded for a future bit-portable-tan decision.
    let focal = 1.0 / (fov_y_radians / 2.0).tan();
    let mut matrix = [[0.0; 4]; 4];
    matrix[0][0] = focal / aspect;
    matrix[1][1] = focal;
    matrix[2][2] = far / (near - far);
    matrix[2][3] = -1.0;
    matrix[3][2] = near * far / (near - far);
    matrix
}

fn rotation_x(radians: f32) -> Mat4 {
    // The engine's bit-portable pair (residual-trig): the same
    // (sin, cos) bits on every platform, so the camera basis — and
    // the editor pick ray built from it — no longer inherits libm
    // ulps. Zero angles stay exact (sin_cos's signed-zero contract).
    let (sin, cos) = engine_core::sin_cos(radians);
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, cos, sin, 0.0],
        [0.0, -sin, cos, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn rotation_y(radians: f32) -> Mat4 {
    let (sin, cos) = engine_core::sin_cos(radians);
    [
        [cos, 0.0, -sin, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [sin, 0.0, cos, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn rotation_z(radians: f32) -> Mat4 {
    let (sin, cos) = engine_core::sin_cos(radians);
    [
        [cos, sin, 0.0, 0.0],
        [-sin, cos, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Camera rotation R = Ry(yaw) · Rx(pitch) · Rz(roll), column-major.
/// Zero angles look down −Z with +Y up.
pub fn camera_rotation(yaw: f32, pitch: f32, roll: f32) -> Mat4 {
    mul(
        &mul(&rotation_y(yaw), &rotation_x(pitch)),
        &rotation_z(roll),
    )
}

/// Camera forward vector = R · (0, 0, −1).
pub fn camera_forward(yaw: f32, pitch: f32, roll: f32) -> [f32; 3] {
    let rotation = camera_rotation(yaw, pitch, roll);
    [-rotation[2][0], -rotation[2][1], -rotation[2][2]]
}

/// Camera right vector = R · (1, 0, 0).
pub fn camera_right(yaw: f32, pitch: f32, roll: f32) -> [f32; 3] {
    let rotation = camera_rotation(yaw, pitch, roll);
    [rotation[0][0], rotation[0][1], rotation[0][2]]
}

/// Camera view matrix = (T(position) · R)⁻¹ = Rᵀ · T(−position): the
/// inverse of the camera's world transform (rotate, then translate).
pub fn camera_view(position: [f32; 3], yaw: f32, pitch: f32, roll: f32) -> Mat4 {
    let rotation = camera_rotation(yaw, pitch, roll);
    let mut view = [[0.0; 4]; 4];
    // Upper-left 3×3 transpose.
    for column in 0..3 {
        for row in 0..3 {
            view[column][row] = rotation[row][column];
        }
    }
    // Translation: Rᵀ · (−position) — transposed indices relative to the
    // rotation read above (this is the term the round-trip test guards).
    for row in 0..3 {
        view[3][row] = -(rotation[row][0] * position[0]
            + rotation[row][1] * position[1]
            + rotation[row][2] * position[2]);
    }
    view[3][3] = 1.0;
    view
}

/// Percentile over unsorted samples (mirrors the renderer's stats helper).
pub fn percentile(samples: &[f64], quantile: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let index = ((quantile * sorted.len() as f64).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[index]
}

/// A fixed-capacity ring of `f64` samples with exact nearest-rank
/// percentiles computed from ONE sorted scratch copy per observation,
/// cached until the next sample arrives (E12 — the project-review
/// exact-window finding). The SHARED helper for the equivalent
/// recent-window statistics — the sim driver's two 600-sample per-tick
/// histories and the region director's two 128-entry latency windows —
/// with the capacity chosen per statistic.
///
/// **What it replaces**: those windows were `Vec<f64>`s that pushed at
/// the back and drained the front past the bound — at steady state
/// every push shifted the whole retained tail ((capacity − 1) `f64`
/// moves ≈ 9,600 B per tick across the sim's two 600-sample windows) —
/// and every percentile call cloned and sorted the whole window
/// (the regions overlay read p50 and p95 separately on EVERY displayed
/// frame: two clone+sorts of an unchanged window per frame).
///
/// **Determinism (the house bar)**: the ring produces IDENTICAL
/// statistics to the existing nearest-rank definition ([`percentile`])
/// over the same retained window — the same multiset, the same
/// `total_cmp` comparator, the same rank arithmetic — pinned by the
/// differential tests below on empty, partial and wrapped windows
/// including ties. No recorded fingerprint or save byte moves (the
/// windows are observational, never fingerprinted, never saved).
///
/// **The cache**: the sorted copy materializes ONCE per new sample
/// (only when a rank is actually observed) and serves every subsequent
/// rank read until the next push — [`Self::sorts_performed`] counts
/// the materializations so tests can pin "one sort per activation,
/// zero per displayed frame". The cache lives behind interior
/// mutability so the percentile read stays `&self` — it is an
/// observation, not a mutation, and the public API of every consumer
/// (`SimDriver::tick_ms_percentile`, `RegionDirector::
/// activation_latency_percentile`, …) is `&self`; the borrow is
/// uncontended and scoped to one read.
#[derive(Debug)]
pub struct ExactWindowStats {
    /// The ring storage — capacity-fixed, allocated once at
    /// construction, never grown (steady-state pushes allocate
    /// nothing).
    window: Vec<f64>,
    /// The fixed capacity (the window's bound).
    capacity: usize,
    /// The next write position (mod capacity).
    write: usize,
    /// Samples currently held (≤ capacity).
    filled: usize,
    /// Lifetime push count (the observational total, distinct from
    /// the retained window's length).
    total_pushed: u64,
    /// The sorted scratch copy — the ONE materialization per observed
    /// sample, in oldest→newest arrival order before sorting.
    sorted: std::cell::RefCell<Vec<f64>>,
    /// Whether `sorted` currently mirrors the live window (a push
    /// clears it).
    cache_valid: std::cell::Cell<bool>,
    /// Observational: sorted-copy materializations since construction
    /// (the E12 "sorts per activation" count).
    sorts: std::cell::Cell<u64>,
}

impl ExactWindowStats {
    /// Constructs the ring with the given fixed capacity. The window
    /// and the scratch copy are each allocated exactly once, here.
    pub fn with_capacity(capacity: usize) -> Self {
        ExactWindowStats {
            window: vec![0.0; capacity],
            capacity,
            write: 0,
            filled: 0,
            total_pushed: 0,
            sorted: std::cell::RefCell::new(Vec::with_capacity(capacity)),
            cache_valid: std::cell::Cell::new(false),
            sorts: std::cell::Cell::new(0),
        }
    }

    /// The fixed capacity (the window's bound).
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Samples currently retained (≤ [`Self::capacity`]).
    pub fn len(&self) -> usize {
        self.filled
    }

    /// True when no sample is retained.
    pub fn is_empty(&self) -> bool {
        self.filled == 0
    }

    /// The lifetime push count — every sample ever written, distinct
    /// from the retained window's length (the "exact sample counts"
    /// observational total).
    pub fn total_pushed(&self) -> u64 {
        self.total_pushed
    }

    /// Writes one sample. O(1): the oldest entry is overwritten in
    /// place once the window is full — no shift, no allocation (the
    /// legacy form moved the whole retained tail on every push).
    /// Invalidates the cached sorted copy.
    pub fn push(&mut self, sample: f64) {
        if self.capacity == 0 {
            // A zero-capacity window retains nothing (the legacy
            // drain-to-zero shape); the push still counts.
            self.total_pushed += 1;
            return;
        }
        self.window[self.write] = sample;
        self.write = (self.write + 1) % self.capacity;
        if self.filled < self.capacity {
            self.filled += 1;
        }
        self.total_pushed += 1;
        self.cache_valid.set(false);
    }

    /// The retained window in arrival order, oldest first — the exact
    /// shape the legacy `Vec` + front-drain held (the differential
    /// oracle's data source; allocates, so it is for tests and
    /// diagnostics, never the hot path).
    pub fn samples_in_arrival_order(&self) -> Vec<f64> {
        let mut samples = Vec::with_capacity(self.filled);
        let start = (self.write + self.capacity - self.filled) % self.capacity;
        for offset in 0..self.filled {
            samples.push(self.window[(start + offset) % self.capacity]);
        }
        samples
    }

    /// Sorted-copy materializations since construction — the E12
    /// count: ONE per observed new sample, ZERO per rank read between
    /// arrivals (the legacy form sorted on every percentile call).
    pub fn sorts_performed(&self) -> u64 {
        self.sorts.get()
    }

    /// Exact nearest-rank percentile over the retained window — the
    /// IDENTICAL definition as [`percentile`] (the same comparator,
    /// the same rank arithmetic, 0.0 on the empty window), computed
    /// from the ONE cached sorted copy.
    pub fn percentile(&self, quantile: f64) -> f64 {
        if self.filled == 0 {
            return 0.0;
        }
        self.ensure_sorted();
        let sorted = self.sorted.borrow();
        let index = ((quantile * sorted.len() as f64).ceil() as usize)
            .saturating_sub(1)
            .min(sorted.len() - 1);
        sorted[index]
    }

    /// Materializes the sorted scratch copy if the cache is stale —
    /// the single sort per observed new sample. The copy is written
    /// oldest→newest (the legacy Vec's order) by DIRECT ring-index
    /// walk into the retained-capacity scratch — no intermediate
    /// allocation ([`Self::samples_in_arrival_order`] materializes a
    /// fresh `Vec<f64>` and is reserved for tests and diagnostics;
    /// routing this copy through it cost one heap allocation per
    /// materialization, the growth-window class the engine's
    /// zero-allocation discipline forbids on its own instrument).
    fn ensure_sorted(&self) {
        if self.cache_valid.get() {
            return;
        }
        let mut sorted = self.sorted.borrow_mut();
        sorted.clear();
        // The identical modulo arithmetic the arrival view uses,
        // walked straight into the retained scratch: `write` is the
        // NEXT write position, so the oldest sample sits at
        // `(write + capacity − filled) mod capacity`.
        let start = (self.write + self.capacity - self.filled) % self.capacity;
        for offset in 0..self.filled {
            sorted.push(self.window[(start + offset) % self.capacity]);
        }
        sorted.sort_by(|a, b| a.total_cmp(b));
        self.sorts.set(self.sorts.get() + 1);
        self.cache_valid.set(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_multiplication_is_identity() {
        let matrix = identity();
        assert_eq!(mul(&matrix, &matrix), matrix);
    }

    #[test]
    fn vulkan_perspective_maps_mid_depth_into_unit_range() {
        // Camera at origin looking down −Z; a point 5 units away with
        // near 0.1 / far 100 must land inside (0, 1) after w-divide.
        let projection = perspective(std::f32::consts::FRAC_PI_3, 16.0 / 9.0, 0.1, 100.0);
        let point = [0.0, 0.0, -5.0, 1.0];
        let mut clip = [0.0f32; 4];
        for row in 0..4 {
            clip[row] = projection[0][row] * point[0]
                + projection[1][row] * point[1]
                + projection[2][row] * point[2]
                + projection[3][row] * point[3];
        }
        assert!(clip[3] > 0.0);
        let depth = clip[2] / clip[3];
        assert!(
            (0.0..=1.0).contains(&depth),
            "Vulkan depth must map to [0,1]: {depth}"
        );
    }

    #[test]
    fn camera_view_inverts_camera_transform() {
        // Camera world transform: p_world = R · p_local + position
        // (i.e. T(position) · R). The view matrix must be its inverse:
        // view · p_world = p_local for any local point.
        let position = [1.0, 2.0, 3.0];
        let view = camera_view(position, 0.2, -0.1, 0.05);
        let rotation = camera_rotation(0.2, -0.1, 0.05);
        // Local point: 0.5 right, 1.0 up, 2.0 forward (−Z is forward).
        let local = [0.5, 1.0, -2.0, 1.0];
        let mut world = [0.0f32; 4];
        for row in 0..4 {
            world[row] = rotation[0][row] * local[0]
                + rotation[1][row] * local[1]
                + rotation[2][row] * local[2];
        }
        world[0] += position[0];
        world[1] += position[1];
        world[2] += position[2];
        world[3] = 1.0;
        let mut transformed = [0.0f32; 4];
        for row in 0..4 {
            transformed[row] = view[0][row] * world[0]
                + view[1][row] * world[1]
                + view[2][row] * world[2]
                + view[3][row] * world[3];
        }
        assert!((transformed[0] - local[0]).abs() < 1e-5);
        assert!((transformed[1] - local[1]).abs() < 1e-5);
        assert!((transformed[2] - local[2]).abs() < 1e-5);
        assert!((transformed[3] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn zero_orientation_looks_down_negative_z() {
        assert_eq!(camera_forward(0.0, 0.0, 0.0), [0.0, 0.0, -1.0]);
        assert_eq!(camera_right(0.0, 0.0, 0.0), [1.0, 0.0, 0.0]);
    }

    /// Mat4 · vec4 (column-major convention, matching `mul`).
    fn transform(matrix: &Mat4, point: [f32; 4]) -> [f32; 4] {
        let mut out = [0.0f32; 4];
        for row in 0..4 {
            out[row] = matrix[0][row] * point[0]
                + matrix[1][row] * point[1]
                + matrix[2][row] * point[2]
                + matrix[3][row] * point[3];
        }
        out
    }

    /// The orientation corrective's A3 regression: a world point ABOVE
    /// a level camera projects toward the TOP of the screen through
    /// the REAL render chain, and a point below projects downward.
    /// The chain modeled here is the one the GPU executes:
    /// `view_proj = perspective · view` (the mvp push constant), the
    /// w-divide, and the compiler-generated shader-boundary Y flip —
    /// the coordinate epilogue (engine-wgslc's emitter, byte-identical
    /// to the former naga's since E6-4), an OpFNegate on
    /// `gl_Position.y` whose presence in the build-emitted SPIR-V is
    /// pinned by engine-renderer's
    /// `emitted_vertex_shaders_carry_the_position_y_adjustment`. The
    /// projection therefore authors a y-UP NDC (the GLSL/WebGPU
    /// convention the shaders are written in) and the flip converts
    /// it to Vulkan's y-DOWN NDC, where +1 is the BOTTOM of the
    /// screen and a positive-height viewport maps NDC −1 to pixel row
    /// 0 (the top). The defect this test was written fail-first
    /// against: `perspective()` used to negate Y itself (a SECOND
    /// flip), so world-up landed at the bottom of the screen — the
    /// owner-observed upside-down world.
    #[test]
    fn world_up_projects_to_screen_top_through_the_shader_flip_chain() {
        let eye = [0.0, 1.6, 0.0];
        let view = camera_view(eye, 0.0, 0.0, 0.0); // level, looking −z, +y up
        let projection = perspective(std::f32::consts::FRAC_PI_3, 16.0 / 9.0, 0.1, 200.0);
        let view_proj = mul(&projection, &view);
        let (width, height) = (1280.0f32, 720.0f32);

        // The full chain: clip → w-divide → the shader's Y flip →
        // Vulkan NDC → the positive-height viewport (row 0 = top).
        let screen = |world: [f32; 3]| -> (f32, f32) {
            let clip = transform(&view_proj, [world[0], world[1], world[2], 1.0]);
            let ndc_y_authored = clip[1] / clip[3];
            let vulkan_ndc_y = -ndc_y_authored; // the shader-boundary flip
            let pixel_x = (clip[0] / clip[3] + 1.0) / 2.0 * width;
            let pixel_y = (vulkan_ndc_y + 1.0) / 2.0 * height;
            (pixel_x, pixel_y)
        };

        // A point 1.6 m ABOVE the eye, 6 m ahead — top of the screen.
        let (x, y) = screen([0.0, 3.2, -6.0]);
        assert!(
            y < height / 2.0,
            "a world point above the camera projects to the TOP half: y={y}"
        );
        assert!((0.0..width).contains(&x), "on-screen horizontally: x={x}");

        // A point 1.6 m BELOW the eye — bottom of the screen.
        let (x, y) = screen([0.0, 0.0, -6.0]);
        assert!(
            y > height / 2.0,
            "a world point below the camera projects to the BOTTOM half: y={y}"
        );
        assert!((0.0..width).contains(&x), "on-screen horizontally: x={x}");

        // Symmetric distances land symmetrically: the same magnitude
        // above and below mirrors around the screen center.
        let above = screen([0.0, 3.2, -6.0]).1;
        let below = screen([0.0, 0.0, -6.0]).1;
        assert!(
            (above + below - height).abs() < 1.0,
            "equal up/down offsets mirror around the screen center: {above} + {below} vs {height}"
        );
    }

    /// E12 (the project-review exact-window finding) — the differential
    /// oracle: the fixed-capacity ring's percentiles are IDENTICAL to
    /// the EXISTING nearest-rank definition ([`percentile`] above —
    /// the clone-and-sort form the Vec windows used) over EMPTY,
    /// PARTIAL and WRAPPED windows, TIES included, across DIFFERING
    /// capacities and the whole quantile range. This is the audit's
    /// own acceptance: the rings must produce identical statistics to
    /// the current definitions — no recorded value may move.
    #[test]
    fn exact_window_ring_matches_the_nearest_rank_definition() {
        let quantiles = [0.0f64, 0.001, 0.25, 0.5, 0.75, 0.95, 0.99, 1.0, 1.5];
        // (capacity, samples): empty, one-sample, partial with ties,
        // partial with repeated extremes, full with ties, WRAPPED
        // (more pushes than the capacity — the ring overwrites the
        // oldest), the sim-shaped 600 window wrapped, and a
        // NaN-carrying window (total_cmp's total order must agree on
        // both paths).
        let windows: Vec<(usize, Vec<f64>)> = vec![
            (7, vec![]),
            (7, vec![3.5]),
            (7, vec![1.0, 1.0, 1.0, 1.0]),
            (7, vec![5.0, -1.0, 5.0, 0.0, 5.0]),
            (128, (0..128).map(|i| f64::from(i % 17)).collect()),
            (128, (0..200).map(|i| f64::from(i % 31)).collect()),
            (
                600,
                (0..937).map(|i| 1.0 + f64::from(i % 97) * 0.01).collect(),
            ),
            (8, vec![f64::NAN, 1.0, f64::NAN, 2.0, 0.0, f64::NAN, 7.0]),
        ];
        for (capacity, samples) in windows {
            let mut ring = ExactWindowStats::with_capacity(capacity);
            // The VERBATIM legacy bound: push, then drain the front
            // down to the capacity — the exact Vec+drain shape the
            // sim/region windows ran before E12.
            let mut legacy: Vec<f64> = Vec::new();
            for sample in samples {
                ring.push(sample);
                legacy.push(sample);
                let len = legacy.len();
                if len > capacity {
                    legacy.drain(0..len - capacity);
                }
            }
            assert_eq!(
                ring.len(),
                legacy.len(),
                "capacity {capacity}: the ring holds the same window length"
            );
            assert_eq!(
                ring.capacity(),
                capacity,
                "capacity {capacity}: the ring's capacity is fixed"
            );
            assert!(
                ring.samples_in_arrival_order()
                    .iter()
                    .zip(&legacy)
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "capacity {capacity}: the ring materializes oldest→newest, the legacy Vec's order"
            );
            for quantile in quantiles {
                assert_eq!(
                    ring.percentile(quantile).to_bits(),
                    percentile(&legacy, quantile).to_bits(),
                    "capacity {capacity}, {} samples, q={quantile}: the statistic is identical",
                    legacy.len()
                );
            }
        }
        // The empty window at every quantile: the legacy 0.0 form.
        let empty = ExactWindowStats::with_capacity(600);
        for quantile in quantiles {
            assert_eq!(empty.percentile(quantile).to_bits(), 0.0f64.to_bits());
        }
        assert!(empty.is_empty());
        assert_eq!(empty.total_pushed(), 0);
    }

    /// E12 counting — the cache contract: ONE sorted scratch copy per
    /// observation, cached until the next sample arrives. The overlay
    /// read pattern (p50 + p95 + p99 + worst on EVERY displayed frame,
    /// between arrivals) costs ZERO further sorts: the sort count is
    /// per NEW SAMPLE, not per read — the pre-E12 form sorted (and
    /// cloned the whole window) on every percentile CALL.
    #[test]
    fn the_sorted_copy_is_cached_until_the_next_sample_arrives() {
        let mut ring = ExactWindowStats::with_capacity(128);
        ring.push(1.0);
        assert_eq!(
            ring.sorts_performed(),
            0,
            "no observation yet — nothing has been sorted"
        );
        // 240 displayed frames' reads (the regions-overlay p50/p95
        // pair shape, four ranks wide) between two arrivals.
        for _ in 0..240 {
            let _ = (
                ring.percentile(0.50),
                ring.percentile(0.95),
                ring.percentile(0.99),
                ring.percentile(1.0),
            );
        }
        assert_eq!(
            ring.sorts_performed(),
            1,
            "960 rank reads between arrivals, ONE sorted copy (0 sorts per displayed frame)"
        );
        ring.push(2.0);
        let _ = ring.percentile(0.50);
        assert_eq!(
            ring.sorts_performed(),
            2,
            "the next sample invalidates the cache exactly once more"
        );
        assert_eq!(ring.total_pushed(), 2);
    }

    /// E12 counting — steady-state pushes allocate NOTHING and shift
    /// NO bytes. The byte accounting is DERIVED from the source
    /// (window length × 8 B per f64) and establishes NO frame-rate
    /// claim: the legacy form shifted the retained tail on every push
    /// ((capacity − 1) f64 moves per window per tick — about 9,600 B
    /// per tick across the sim's two 600-sample windows) and cloned
    /// the whole window on every percentile read; the ring moves 0 B
    /// per push and copies the window ONCE per observed new sample.
    #[test]
    fn steady_state_pushes_never_allocate_or_shift_the_window() {
        let capacity = 600;
        let mut ring = ExactWindowStats::with_capacity(capacity);
        for i in 0..capacity {
            ring.push(i as f64);
        }
        let backing = ring.window.capacity();
        assert_eq!(backing, capacity, "the ring's storage is capacity-fixed");
        // The steady state: pushes past the bound overwrite in place.
        for i in 0..10_000 {
            ring.push(i as f64);
            assert_eq!(
                ring.window.capacity(),
                backing,
                "no reallocation at steady state (0 allocations per push)"
            );
        }
        assert_eq!(ring.len(), capacity, "the window keeps exactly the bound");
        assert_eq!(ring.total_pushed(), 10_600);
        // The DERIVED byte counts (source-derived, no rate claim):
        let legacy_shift_bytes_per_push_per_window = (capacity - 1) * size_of::<f64>();
        let legacy_clone_bytes_per_percentile_call = capacity * size_of::<f64>();
        let ring_copy_bytes_per_observed_sample = capacity * size_of::<f64>();
        assert_eq!(legacy_shift_bytes_per_push_per_window, 599 * 8);
        assert_eq!(legacy_clone_bytes_per_percentile_call, 4_800);
        assert_eq!(ring_copy_bytes_per_observed_sample, 4_800);
        // The audit's headline derivation: the sim's two 600-sample
        // windows moved ~9,600 B per tick at steady state (2 × 599
        // f64 shifts); the ring moves 0 B per push and pays the
        // 4,800 B copy only when a rank is actually observed.
        assert_eq!(2 * legacy_shift_bytes_per_push_per_window, 9_584);
        let _ = ring.percentile(0.95);
        assert_eq!(
            ring.sorts_performed(),
            1,
            "one observation over the full window"
        );
    }

    /// The camera rotations' golden bit table: the exact `cos`/`sin`
    /// images the bit-portable route produces at the consumer angle
    /// classes, and the matrix entries built from them. The values
    /// are the `engine_core::sin_cos` route's, measured once at the
    /// residual-trig landing and frozen — the same constants on every
    /// platform because nothing platform-variant is on the path. The
    /// pre-landing host-libm route agreed at every one of these angles
    /// (the retained before/after probe), so this is a route pin, not
    /// a value migration. `perspective` is deliberately absent: its
    /// `tan` stays host libm (see the function's note).
    #[test]
    fn camera_rotations_pin_the_bit_portable_pair() {
        let cases: &[(u32, u32, u32)] = &[
            (0x0000_0000, 0x3F80_0000, 0x0000_0000), // 0
            (0x3F06_0A92, 0x3F5D_B3D7, 0x3F00_0000), // FRAC_PI_6
            (0x3F49_0FDB, 0x3F35_04F3, 0x3F35_04F3), // FRAC_PI_4
            (0x3F86_0A92, 0x3EFF_FFFF, 0x3F5D_B3D8), // FRAC_PI_3
            (0x3FC9_0FDB, 0xB33B_BD2E, 0x3F80_0000), // FRAC_PI_2
            (0x3F19_999A, 0x3F53_4932, 0x3F10_8C69), // 0.6
            (0x3F33_3333, 0x3F43_CCB3, 0x3F24_EB73), // 0.7
            (0x3F48_F5C3, 0x3F35_1765, 0x3F34_F27F), // 0.785
            (0x3F80_0000, 0x3F0A_5140, 0x3F57_6AA4), // 1.0
            (0xBF4C_CCCD, 0x3F32_5B5F, 0xBF37_A4A6), // -0.8
            (0x400C_CCCD, 0xBF16_A803, 0x3F4E_F99E), // 2.2
        ];
        for &(angle_bits, cos_bits, sin_bits) in cases {
            let angle = f32::from_bits(angle_bits);
            let (sin, cos) = engine_core::sin_cos(angle);
            assert_eq!(cos.to_bits(), cos_bits, "cos({angle}) moved");
            assert_eq!(sin.to_bits(), sin_bits, "sin({angle}) moved");
            let neg_sin_bits = (-f32::from_bits(sin_bits)).to_bits();

            let x = rotation_x(angle);
            assert_eq!(
                (
                    x[1][1].to_bits(),
                    x[1][2].to_bits(),
                    x[2][1].to_bits(),
                    x[2][2].to_bits()
                ),
                (cos_bits, sin_bits, neg_sin_bits, cos_bits),
                "rotation_x({angle}) moved"
            );
            let y = rotation_y(angle);
            assert_eq!(
                (
                    y[0][0].to_bits(),
                    y[0][2].to_bits(),
                    y[2][0].to_bits(),
                    y[2][2].to_bits()
                ),
                (cos_bits, neg_sin_bits, sin_bits, cos_bits),
                "rotation_y({angle}) moved"
            );
            let z = rotation_z(angle);
            assert_eq!(
                (
                    z[0][0].to_bits(),
                    z[0][1].to_bits(),
                    z[1][0].to_bits(),
                    z[1][1].to_bits()
                ),
                (cos_bits, sin_bits, neg_sin_bits, cos_bits),
                "rotation_z({angle}) moved"
            );
            // The composed camera path at zero pitch/roll is exactly
            // the yaw rotation (the identity factors are exact).
            assert_eq!(camera_rotation(angle, 0.0, 0.0), y);
        }
    }
}
