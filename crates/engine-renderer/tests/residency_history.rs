//! THE BOUNDED-RESIDENCY ACCOUNTING BATTERY (the residency-batch B
//! witnesses, branch `ee/residency-bound`): the long-session shapes
//! the owner's REVIEW.md "Long-session risk" finding names — the
//! NOVEL replacement ladder (fixed live content, one novel identity
//! per replacement), the bounded SWAP, the failed attach, the
//! leave/return, and the row exceeding one staging batch — measured
//! at growing history lengths with FIXED live content.
//!
//! WHAT THE BATTERY PROVES (each cell names its invariant):
//! - `novel_replacement_ladder_bounds_live_and_accounts_history`:
//!   the ACTIVE set stays bounded by the live composition; every
//!   novel identity uploads EXACTLY ONCE; retained identities never
//!   recopy (the R4 law); the RETAINED HISTORY and its LOOKUP WORK
//!   grow with the novel count (exact census — the closed form is
//!   the unit witness in `residency.rs`); the descriptor rebuild
//!   rides every replacement at a CONSTANT per-replacement cost
//!   independent of the history length (the two growth vectors are
//!   SEPARATE); the O(1) lifetime totals equal the history-derived
//!   panel totals at every rung. The mode-`Off` control beside it:
//!   no state exists, the same ladder runs clean, and the live
//!   device-byte figure matches the `On` composition (the landed
//!   law's byte surface untouched).
//! - `bounded_sign_swap_bounds_history_and_lookup_work`: swapping
//!   two live signs re-binds both forever — history stays at the
//!   touched set, the lookup work is FLAT per replacement, NOTHING
//!   is re-uploaded — while the descriptor rebuild stays exactly as
//!   linear as the novel ladder's (the separation, measured).
//! - `failed_rebind_attach_leaves_identity_history_untouched`: the
//!   injected `ResidencyRebind` refusal aborts through the
//!   transaction's rollback with the records, the lifetime totals,
//!   the live table and the live device bytes EXACTLY as they were;
//!   the retry attaches and charges exactly one upload.
//! - `leave_and_return_reuploads_exactly_once_reusing_the_record`:
//!   a departed identity's record SURVIVES the eviction (forensic
//!   law), the return re-uploads it EXACTLY ONCE into the SAME
//!   record, and the following replacement re-binds it (no third
//!   upload).
//! - `row_exceeding_one_staging_batches_chunks_under_unchanged_caps`:
//!   a row whose JOINT texture demand exceeds the staging pool's
//!   64 MiB backpressure boundary uploads through BOUNDED 16 MiB
//!   chunks — more than one batch, NO cap constant moved. New images
//!   register only after every chunk succeeds; duplicate identities
//!   adopt after completion, and a failed middle chunk leaves the prior
//!   live table and lifetime totals intact. The cell measures exact
//!   uploads, duplicate adoptions, freed bytes, allocations, submissions,
//!   and the sorted-index versus exhaustive-linear-equivalent work.
//!
//! DEVICE DISCIPLINE (the washer law): these legs need a Vulkan
//! device, so they are `#[ignore]`d — on the pod they run under the
//! vendored lavapipe SOFTWARE ICD (correctness and CPU-side census
//! evidence ONLY; NO FPS/GPU claim is derived from them, and every
//! panel labels the device). `RESIDENCY_EVIDENCE_DIR` opts the run
//! into writing one panel file per cell next to the captured log;
//! unset (every CI/default run) writes nothing.
//!
//! ONE-WRITER NOTE: this file, `src/residency.rs` and its unit
//! tests, and the residency census surface are the residency
//! batch's cells; no street-product harness is touched (the fixture
//! here is DISPOSABLE generated swatches on the corner's public
//! authoring shape).

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Read as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use engine_renderer::lit_mesh::mesh_from_boxes;
use engine_renderer::lit_scene::materials;
use engine_renderer::proc_texture::ProcTextureSet;
use engine_renderer::residency::{ResidencyPreference, ResidencySnapshot, trace_snapshot};
use engine_renderer::{
    AllocationStats, DemoScenePreference, GroundRoles, IndexStream, IndexedGeometry,
    LifecycleFaultSite, PASS_FAMILY_MATERIAL_COUNT, RenderConfig, Renderer, RendererError,
    SceneBounds, SceneDescription, SceneMesh, SceneProgram, ValidationPreference,
};

// ---- the counting allocator (the allocation census of THIS
// process: every number the panels report is a delta between two
// samples taken serially) ----

struct Counting;

static ALLOCS: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

// SAFETY: a transparent counting wrapper over `System` — every
// allocation is counted (Relaxed atomics, no ordering contract) and
// forwarded to `System` with the caller's exact layout; deallocation
// and reallocation forward unchanged. No ownership rule differs from
// `System`'s own, so the GlobalAlloc contract holds exactly where
// `System`'s does.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        // SAFETY: forwards the caller's layout verbatim to `System`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr`/`layout` come from this allocator's `alloc`,
        // which delegated to `System` unchanged.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        // SAFETY: as `dealloc` — the pair originated from `System`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn alloc_sample() -> (u64, u64) {
    (
        ALLOCS.load(Ordering::Relaxed),
        ALLOC_BYTES.load(Ordering::Relaxed),
    )
}

// ---- the evidence panels ----

/// One `/proc/self/status` kilobyte field (the pod kernel's own
/// numbers, reported as read; the panels use deltas).
fn proc_kb_field(name: &str) -> u64 {
    let mut status = String::new();
    std::fs::File::open("/proc/self/status")
        .and_then(|mut file| file.read_to_string(&mut status))
        .map(|_| {
            status
                .lines()
                .find_map(|line| {
                    line.strip_prefix(name)
                        .and_then(|rest| rest.split_whitespace().next())
                        .and_then(|value| value.parse::<u64>().ok())
                })
                .unwrap_or_default()
        })
        .unwrap_or_default()
}

fn evidence_dir() -> Option<PathBuf> {
    std::env::var_os("RESIDENCY_EVIDENCE_DIR").map(PathBuf::from)
}

fn write_panel(name: &str, body: &str) {
    println!("=== PANEL {name} (census — see the device_label row) ===\n{body}");
    if let Some(dir) = evidence_dir() {
        std::fs::create_dir_all(&dir).expect("the evidence dir exists");
        std::fs::write(dir.join(format!("{name}.panel")), body).expect("the evidence panel writes");
    }
}

// ---- the disposable fixture (the corner's public authoring shape,
// generated swatches — NO street-product harness, NO asset files) ----

/// The procedural-albedo contract's extent (256×256 RGBA8 —
/// `TextureExtent::PROC_ALBEDO`, the legacy admission's uniform
/// typed extent).
const TEX_BYTES: usize = 256 * 256 * 4;
/// The row's per-generation texture count (fixed live content — the
/// owner's 12-swatch shape in disposable bytes).
const SLOTS: usize = 12;
/// The staging pool's boundary and chunk budget (the caps this
/// battery crosses WITH the row and never moves — the constants
/// live in the staging module, unchanged).
const STAGING_POOL_MAX_BYTES: u64 = 64 * 1024 * 1024;
const STAGING_CHUNK_BUDGET_BYTES: u64 = 16 * 1024 * 1024;

fn sign(slot: usize, version: u32) -> Vec<u8> {
    let mut state = (slot as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((version as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add(0x2545_F491_4F6C_DD1D);
    let mut bytes = vec![0u8; TEX_BYTES];
    for texel in bytes.as_chunks_mut::<4>().0 {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let value = (state >> 33) as u8;
        texel[0] = value;
        texel[1] = value.rotate_left(3);
        texel[2] = value.rotate_left(6);
        texel[3] = 255;
    }
    bytes
}

fn row_scene(signs: &[Vec<u8>]) -> SceneDescription {
    let boxes = [
        engine_renderer::lit_scene::SceneBox {
            min: [6.0, 0.0, 6.0],
            max: [24.0, 18.0, 24.0],
            material: 1,
        },
        engine_renderer::lit_scene::SceneBox {
            min: [-24.0, 0.0, -24.0],
            max: [-6.0, 9.0, -6.0],
            material: 2,
        },
    ];
    let (vertices, draws) = mesh_from_boxes(&boxes, 24.0, 0.0, PASS_FAMILY_MATERIAL_COUNT);
    let (min, max) = engine_renderer::shadows::scene_bounds(&boxes);
    SceneDescription {
        mesh: SceneMesh {
            vertices,
            draws: draws.clone(),
        },
        materials: materials().to_vec(),
        textures: ProcTextureSet {
            textures: signs.to_vec(),
        },
        bounds: SceneBounds { min, max },
        ground: GroundRoles {
            receiver: draws[0].clone(),
            receiver_plane_y: 0.0,
            reflected: [draws[1].clone(), draws[2].clone()],
        },
    }
}

fn indexed_row_scene(signs: &[Vec<u8>]) -> SceneProgram {
    let mut program = row_scene(signs).into_program();
    let indices = (0..program.mesh.vertices.len() as u16).collect();
    let draws = program.mesh.draws.clone();
    program.indexed = Some(IndexedGeometry {
        stream: IndexStream::U16(indices),
        draws,
        primitive_bounds: vec![None; program.materials.len()],
        groups: Vec::new(),
    });
    program
}

/// The residency-mode (or Off-control) renderer with its window —
/// the window is RETURNED and held by the caller for the
/// renderer's whole life (the renderer only borrows it at
/// construction, and the drop order keeps the surface alive).
fn renderer_with(
    video: &sdl3::VideoSubsystem,
    residency: ResidencyPreference,
) -> (Renderer, sdl3::video::Window) {
    let window = video
        .window("PostRust residency accounting", 160, 96)
        .vulkan()
        .build()
        .expect("the window builds");
    let renderer = Renderer::new(
        &window,
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: ValidationPreference::On,
            replace_pipelines: true,
            residency,
            ..Default::default()
        },
    )
    .expect("the renderer constructs");
    assert!(renderer.stats().validation_active, "validation is live");
    (renderer, window)
}

struct Panel {
    lines: String,
}

impl Panel {
    fn new(title: &str, renderer: &Renderer) -> Self {
        let stats = renderer.stats();
        // The washer law, encoded: the pod has no physical GPU, so
        // anything the pod reports is SOFTWARE correctness/census
        // evidence; the label travels with every panel.
        let software = stats.gpu_name.to_lowercase().contains("llvmpipe")
            || stats.gpu_name.to_lowercase().contains("lavapipe")
            || stats.device_type.eq_ignore_ascii_case("cpu");
        let label = if software {
            "SOFTWARE (software rasterizer — correctness and census only, NEVER FPS/GPU evidence)"
        } else {
            "PHYSICAL (owner desktop evidence leg — the pod must only run the SOFTWARE legs)"
        };
        Self {
            lines: format!(
                "title,{title}\ndevice,{} / {}\ndevice_label,{label}\n",
                stats.gpu_name, stats.device_type
            ),
        }
    }

    fn row(&mut self, key: &str, value: impl std::fmt::Display) {
        self.lines.push_str(&format!("{key},{value}\n"));
    }

    fn finish(self, name: &str) {
        write_panel(name, &self.lines);
    }
}

fn census_lines(panel: &mut Panel, prefix: &str, renderer: &Renderer) {
    let stats = renderer.allocations();
    panel.row(&format!("{prefix}.texture_bytes"), stats.texture_bytes);
    panel.row(&format!("{prefix}.descriptor_sets"), stats.descriptor_sets);
    panel.row(
        &format!("{prefix}.descriptor_writes"),
        stats.descriptor_writes,
    );
    panel.row(&format!("{prefix}.upload_submits"), stats.upload_submits);
    panel.row(
        &format!("{prefix}.staging_pool_bytes"),
        stats.staging_pool_bytes,
    );
    panel.row(
        &format!("{prefix}.staging_bound_region_bytes"),
        stats.staging_bound_region_bytes,
    );
    panel.row(&format!("{prefix}.vmhwm_kb"), proc_kb_field("VmHWM:"));
    panel.row(&format!("{prefix}.vmdata_kb"), proc_kb_field("VmData:"));
    panel.row(
        &format!("{prefix}.validation_errors"),
        renderer.stats().validation_errors,
    );
}

fn snapshot_lines(panel: &mut Panel, rung: &str, snapshot: &ResidencySnapshot) {
    panel.row(&format!("{rung}.live_identities"), snapshot.live_identities);
    panel.row(&format!("{rung}.history_records"), snapshot.records.len());
    panel.row(
        &format!("{rung}.departed_records"),
        snapshot
            .records
            .iter()
            .filter(|record| !record.resident)
            .count(),
    );
    panel.row(&format!("{rung}.total_uploads"), snapshot.total_uploads);
    panel.row(
        &format!("{rung}.total_copied_bytes"),
        snapshot.total_copied_bytes,
    );
    panel.row(&format!("{rung}.total_adoptions"), snapshot.total_adoptions);
    panel.row(&format!("{rung}.total_evictions"), snapshot.total_evictions);
    panel.row(
        &format!("{rung}.total_evicted_bytes"),
        snapshot.total_evicted_bytes,
    );
    panel.row(
        &format!("{rung}.lifetime_totals"),
        format!("{:?}", snapshot.lifetime_totals),
    );
    panel.row(
        &format!("{rung}.lookup_work"),
        format!("{:?}", snapshot.lookup_work),
    );
    panel.row(
        &format!("{rung}.index_work"),
        format!("{:?}", snapshot.index_work),
    );
    let resident_bytes: u64 = snapshot
        .records
        .iter()
        .filter(|record| record.resident)
        .map(|record| record.resident_bytes)
        .sum();
    panel.row(&format!("{rung}.resident_bytes"), resident_bytes);
    panel.row(&format!("{rung}.allocs"), alloc_sample().0);
    panel.row(&format!("{rung}.alloc_bytes"), alloc_sample().1);
}

// ===================================================================
// CELLS B-i/B-ii/B-iii/B-v: the novel ladder at growing history,
// with the mode-Off control beside it.
// ===================================================================

#[test]
#[ignore = "requires a Vulkan device (pod: vendored lavapipe SOFTWARE; owner desktop: PHYSICAL evidence)"]
fn novel_replacement_ladder_bounds_live_and_accounts_history() {
    let sdl = sdl3::init().expect("SDL initializes");
    let video = sdl.video().expect("the video subsystem");

    // ---- the ON ladder ----
    let (mut renderer, _window) = renderer_with(&video, ResidencyPreference::ContentAddressed);
    let mut panel = Panel::new("novel-ladder ON", &renderer);

    let mut signs: Vec<Vec<u8>> = (0..SLOTS).map(|slot| sign(slot, 0)).collect();
    let constructed = trace_snapshot().expect("the residency census is live");
    // B-i: the renderer-permanent baseline (the construction-time
    // texture) is the FIRST touch — resident, uploaded once, and it
    // never leaves the live table for the rest of the run.
    assert_eq!(
        (constructed.records.len(), constructed.live_identities),
        (1, 1),
        "the baseline identity is resident before any attach"
    );
    assert_eq!(constructed.total_uploads, 1);
    snapshot_lines(&mut panel, "constructed", &constructed);

    renderer
        .attach_scene(row_scene(&signs))
        .expect("generation 0 attaches");
    let warm = trace_snapshot().expect("the census is live");
    let records_at_warm = warm.records.len();
    let live_at_warm = warm.live_identities;
    snapshot_lines(&mut panel, "warm", &warm);
    census_lines(&mut panel, "warm", &renderer);

    // The rungs: (replacement-count, snapshot, census), rung 0 the
    // warm generation.
    let mut rungs: Vec<(usize, ResidencySnapshot, AllocationStats)> =
        vec![(0, warm.clone(), renderer.allocations())];
    let marks = [16usize, 32, 64, 128];
    for replacement in 1..=128usize {
        let slot = replacement % SLOTS;
        signs[slot] = sign(slot, replacement as u32 + 100);
        renderer
            .attach_scene(row_scene(&signs))
            .unwrap_or_else(|error| panic!("replacement {replacement} attaches: {error}"));
        if !marks.contains(&replacement) {
            continue;
        }
        let snapshot = trace_snapshot().expect("the census is live");
        let census = renderer.allocations();
        let rung = format!("rung{replacement}");
        snapshot_lines(&mut panel, &rung, &snapshot);
        census_lines(&mut panel, &rung, &renderer);

        // The bounded ACTIVE law: live stays EXACTLY the warm
        // figure (the composition is fixed; the old generation
        // reaped inside the replacement).
        assert_eq!(
            snapshot.live_identities, live_at_warm,
            "the live set stays bounded by the composition at rung {replacement}"
        );
        // The forensic history grows by exactly one record per
        // novel identity — nothing else.
        assert_eq!(
            snapshot.records.len(),
            records_at_warm + replacement,
            "records grow one per novel identity at rung {replacement}"
        );
        rungs.push((replacement, snapshot, census));
    }
    // The window accounting (the exact law the owner's finding
    // measures, now bounded and separated):
    for pair in rungs.windows(2) {
        let (previous, before, before_census) = &pair[0];
        let (current, after, after_census) = &pair[1];
        let width = (current - previous) as u64;
        let rung = format!("window{previous}-{current}");
        // The R4 law: exactly one novel upload per replacement and
        // never a retained recopy.
        assert_eq!(
            after.total_uploads - before.total_uploads,
            width,
            "{rung}: one upload per replacement"
        );
        assert_eq!(
            after.total_copied_bytes - before.total_copied_bytes,
            width * TEX_BYTES as u64,
            "{rung}: exactly one texture's bytes staged per replacement"
        );
        assert_eq!(
            after.total_adoptions - before.total_adoptions,
            width * (SLOTS as u64 - 1),
            "{rung}: the retained identities re-bind every replacement (no recopy)"
        );
        assert_eq!(
            after.total_evictions - before.total_evictions,
            width,
            "{rung}: one eviction per replacement"
        );
        assert_eq!(
            after.total_evicted_bytes - before.total_evicted_bytes,
            width * TEX_BYTES as u64
        );
        // B-iii: the O(1) lifetime totals equal the derived sums.
        let derived = engine_renderer::residency::LifetimeTotals {
            uploads: after.total_uploads,
            copied_bytes: after.total_copied_bytes,
            adoptions: after.total_adoptions,
            evictions: after.total_evictions,
            evicted_bytes: after.total_evicted_bytes,
        };
        assert_eq!(
            after.lifetime_totals, derived,
            "{rung}: the totals separation"
        );
        // The lookup-work slope (history-coupled): steps and scans
        // per replacement must STRICTLY grow across windows.
        let step_delta = after.lookup_work.identity_steps - before.lookup_work.identity_steps;
        let scan_delta = after.lookup_work.identity_scans - before.lookup_work.identity_scans;
        let live_delta = after.lookup_work.live_steps - before.lookup_work.live_steps;
        panel.row(&format!("{rung}.identity_step_delta"), step_delta);
        panel.row(&format!("{rung}.identity_scan_delta"), scan_delta);
        panel.row(&format!("{rung}.live_step_delta"), live_delta);
        let sets_delta = after_census.descriptor_sets - before_census.descriptor_sets;
        let writes_delta = after_census.descriptor_writes - before_census.descriptor_writes;
        panel.row(&format!("{rung}.descriptor_sets_delta"), sets_delta);
        panel.row(&format!("{rung}.descriptor_writes_delta"), writes_delta);
    }
    // The slope, asserted: per-replacement history walk strictly
    // increases with the rung (the exact-count shape the unit
    // witness's closed form predicts).
    let steps_per_replacement: Vec<u64> = {
        // Recompute against the rung-0 base for each window.
        let mut per = Vec::new();
        for pair in rungs.windows(2) {
            let (previous, before, _) = &pair[0];
            let (current, after, _) = &pair[1];
            let width = (current - previous) as u64;
            per.push(
                (after.lookup_work.identity_steps - before.lookup_work.identity_steps) / width,
            );
        }
        per
    };
    for pair in steps_per_replacement.windows(2) {
        assert!(
            pair[1] > pair[0],
            "the per-replacement history walk grows with the history length: {steps_per_replacement:?}"
        );
    }
    panel.row(
        "steps_per_replacement",
        format!("{steps_per_replacement:?}"),
    );
    // B-v: the descriptor rebuild is constant PER REPLACEMENT
    // across every window (linear lifetime total, mode- and
    // history-independent) — the second growth vector, separate
    // from the history walk.
    let sets_per_replacement: Vec<u64> = {
        let mut per = Vec::new();
        for pair in rungs.windows(2) {
            let (previous, _, before_census) = &pair[0];
            let (current, _, after_census) = &pair[1];
            let width = (current - previous) as u64;
            per.push((after_census.descriptor_sets - before_census.descriptor_sets) / width);
        }
        per
    };
    for pair in sets_per_replacement.windows(2) {
        assert_eq!(
            pair[0], pair[1],
            "the descriptor rebuild per replacement is constant: {sets_per_replacement:?}"
        );
    }
    panel.row(
        "descriptor_sets_per_replacement",
        format!("{sets_per_replacement:?}"),
    );

    // B-i: the departed set reads exactly one upload and one
    // eviction each (no identity is uploaded twice in this shape);
    // the baseline never departs.
    let final_snapshot = rungs.last().expect("rungs exist").1.clone();
    for record in final_snapshot
        .records
        .iter()
        .filter(|record| !record.resident)
    {
        assert_eq!((record.uploads, record.evictions), (1, 1));
    }
    assert_eq!(
        final_snapshot.records[0].uploads, 1,
        "the baseline uploaded once"
    );
    assert!(
        final_snapshot.records[0].resident,
        "the baseline never departs"
    );
    assert_eq!(
        final_snapshot
            .records
            .iter()
            .filter(|record| record.resident)
            .count(),
        live_at_warm
    );
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "zero validation errors"
    );
    let final_census = renderer.allocations();
    panel.row("final.texture_bytes", final_census.texture_bytes);
    let on_texture_bytes = final_census.texture_bytes;
    panel.finish("residency-history.novel-ladder-on");
    drop(renderer);

    // ---- the OFF control (the landed law's byte-path) ----
    let (mut control, _control_window) = renderer_with(&video, ResidencyPreference::Off);
    let mut panel = Panel::new("novel-ladder OFF control", &control);
    let mut signs_control: Vec<Vec<u8>> = (0..SLOTS).map(|slot| sign(slot, 0)).collect();
    control
        .attach_scene(row_scene(&signs_control))
        .expect("the control attaches");
    assert!(trace_snapshot().is_none(), "mode Off holds no state");
    let census_before = control.allocations();
    for replacement in 1..=32usize {
        let slot = replacement % SLOTS;
        signs_control[slot] = sign(slot, replacement as u32 + 900);
        control
            .attach_scene(row_scene(&signs_control))
            .unwrap_or_else(|error| panic!("control replacement {replacement}: {error}"));
    }
    let census_after = control.allocations();
    panel.row(
        "control.descriptor_sets_delta",
        census_after.descriptor_sets - census_before.descriptor_sets,
    );
    panel.row(
        "control.descriptor_writes_delta",
        census_after.descriptor_writes - census_before.descriptor_writes,
    );
    panel.row(
        "control.upload_submits_delta",
        census_after.upload_submits - census_before.upload_submits,
    );
    panel.row("control.texture_bytes", census_after.texture_bytes);
    panel.row(
        "control.validation_errors",
        control.stats().validation_errors,
    );
    assert!(trace_snapshot().is_none(), "mode Off holds no state");
    // The law's byte surface: the same composition reads the same
    // live device-texture figure as the ON ladder, the descriptor
    // rebuild rides every control replacement too (mode-independent,
    // linear), and nothing about Off grew any residency state.
    assert_eq!(census_after.texture_bytes, on_texture_bytes);
    assert_eq!(
        (census_after.descriptor_sets - census_before.descriptor_sets) % 32,
        0,
        "the control's descriptor cost is constant per replacement"
    );
    assert_eq!(control.stats().validation_errors, 0);
    panel.finish("residency-history.novel-ladder-off");
}

// ===================================================================
// CELL B-ii (the bounded contrast): the two-sign swap.
// ===================================================================

#[test]
#[ignore = "requires a Vulkan device (pod: vendored lavapipe SOFTWARE; owner desktop: PHYSICAL evidence)"]
fn bounded_sign_swap_bounds_history_and_lookup_work() {
    let sdl = sdl3::init().expect("SDL initializes");
    let video = sdl.video().expect("the video subsystem");
    let (mut renderer, _window) = renderer_with(&video, ResidencyPreference::ContentAddressed);
    let mut panel = Panel::new("two-sign swap", &renderer);

    let mut signs: Vec<Vec<u8>> = (0..SLOTS).map(|slot| sign(slot, 0)).collect();
    renderer
        .attach_scene(row_scene(&signs))
        .expect("generation 0 attaches");
    let warm = trace_snapshot().expect("the census is live");
    snapshot_lines(&mut panel, "warm", &warm);
    let records0 = warm.records.len();
    let census0 = renderer.allocations();

    // The swap: slots 0 and 1 exchange their signs every attach.
    // BOTH contents are always resident (each live generation holds
    // both, one per slot), so every attach RE-BINDS all twelve —
    // never a novel identity, never an eviction, forever.
    let mut mark: Option<(usize, ResidencySnapshot)> = None;
    for swap in 1..=96usize {
        signs.swap(0, 1);
        renderer
            .attach_scene(row_scene(&signs))
            .unwrap_or_else(|error| panic!("swap {swap} attaches: {error}"));
        if swap == 24 {
            mark = Some((swap, trace_snapshot().expect("the census is live")));
        }
    }
    let snapshot = trace_snapshot().expect("the census is live");
    let census = renderer.allocations();
    snapshot_lines(&mut panel, "swap96", &snapshot);
    census_lines(&mut panel, "swap96", &renderer);
    let (mark_at, mark_snapshot) = mark.expect("the 24-swap mark");
    // History stays at the touched set — the swap never creates an
    // identity.
    assert_eq!(
        snapshot.records.len(),
        records0,
        "the swap never grows the history"
    );
    // The lookup work is EXACTLY flat: the 72-swap window costs
    // proportionally the same walk as the first 24-swap window.
    let first = mark_snapshot.lookup_work.identity_steps - warm.lookup_work.identity_steps;
    let second = snapshot.lookup_work.identity_steps - mark_snapshot.lookup_work.identity_steps;
    panel.row("window1.identity_steps", first);
    panel.row("window2.identity_steps", second);
    assert_eq!(
        second * mark_at as u64,
        first * (96 - mark_at) as u64,
        "the swap's per-replacement history walk is flat: {first}/24 vs {second}/72"
    );
    // The R4 law sustained: the swap uploads NOTHING new and
    // evicts nothing after the warm generation.
    assert_eq!(
        snapshot.total_uploads, warm.total_uploads,
        "the swap re-binds, never re-uploads"
    );
    assert_eq!(snapshot.total_evictions, warm.total_evictions);
    assert_eq!(snapshot.live_identities, warm.live_identities);
    // B-v, the separation: the descriptor rebuild keeps its linear
    // constant-per-replacement cost on the bounded-history shape
    // (identical per-replacement figure to the novel ladder's —
    // the descriptor vector does not care about history AT ALL).
    let sets_delta = census.descriptor_sets - census0.descriptor_sets;
    let writes_delta = census.descriptor_writes - census0.descriptor_writes;
    panel.row("swap.descriptor_sets_delta", sets_delta);
    panel.row("swap.descriptor_writes_delta", writes_delta);
    assert_eq!(sets_delta % 96, 0, "constant descriptor sets per swap");
    assert_eq!(writes_delta % 96, 0, "constant descriptor writes per swap");
    assert_eq!(renderer.stats().validation_errors, 0);
    panel.finish("residency-history.two-sign-swap");
}

// ===================================================================
// CELL B-ii (the failed attach): the injected re-bind refusal.
// ===================================================================

#[test]
#[ignore = "requires a Vulkan device (pod: vendored lavapipe SOFTWARE; owner desktop: PHYSICAL evidence)"]
fn failed_rebind_attach_leaves_identity_history_untouched() {
    let sdl = sdl3::init().expect("SDL initializes");
    let video = sdl.video().expect("the video subsystem");
    let (mut renderer, _window) = renderer_with(&video, ResidencyPreference::ContentAddressed);
    let mut panel = Panel::new("failed-rebind", &renderer);

    let mut signs: Vec<Vec<u8>> = (0..SLOTS).map(|slot| sign(slot, 0)).collect();
    renderer
        .attach_scene(row_scene(&signs))
        .expect("generation 0 attaches");
    signs[3] = sign(3, 11);
    renderer
        .attach_scene(row_scene(&signs))
        .expect("the first replacement attaches");
    let before = trace_snapshot().expect("the census is live");
    let census_before = renderer.allocations();

    // Arm the refusal: the NEXT re-bind probe on a HIT fails
    // (before any reference is taken — the documented arm).
    let mut signs_failed = signs.clone();
    signs_failed[5] = sign(5, 21);
    renderer.inject_lifecycle_fault(LifecycleFaultSite::ResidencyRebind, 1);
    let error = renderer
        .attach_scene(row_scene(&signs_failed))
        .expect_err("the armed re-bind refusal aborts the replacement");
    assert!(
        matches!(error, RendererError::InjectedFault(_)),
        "the refusal is the injected fault: {error:?}"
    );

    let after = trace_snapshot().expect("the census is live");
    let census_after = renderer.allocations();
    snapshot_lines(&mut panel, "before", &before);
    snapshot_lines(&mut panel, "after_failure", &after);
    census_lines(&mut panel, "after_failure", &renderer);
    assert_eq!(
        after.records.len(),
        before.records.len(),
        "no record was created"
    );
    assert_eq!(
        after.lifetime_totals, before.lifetime_totals,
        "the fault fires BEFORE any charge — the totals stand exactly as they were"
    );
    assert_eq!(after.live_identities, before.live_identities);
    assert_eq!(
        census_after.texture_bytes, census_before.texture_bytes,
        "the previous scene remains the live byte figure (rollback, not leak)"
    );

    // The retry: the same replacement attaches cleanly (one-shot
    // fault consumed) and charges exactly the replacement's one
    // novel upload.
    renderer
        .attach_scene(row_scene(&signs_failed))
        .expect("the retry attaches");
    let retried = trace_snapshot().expect("the census is live");
    snapshot_lines(&mut panel, "after_retry", &retried);
    assert_eq!(retried.records.len(), before.records.len() + 1);
    assert_eq!(retried.total_uploads, before.total_uploads + 1);
    assert_eq!(renderer.stats().validation_errors, 0);
    panel.finish("residency-history.failed-rebind");
}

// ===================================================================
// CELL B-ii (leave/return): the record survives, the return
// re-uploads EXACTLY ONCE into the same record.
// ===================================================================

#[test]
#[ignore = "requires a Vulkan device (pod: vendored lavapipe SOFTWARE; owner desktop: PHYSICAL evidence)"]
fn leave_and_return_reuploads_exactly_once_reusing_the_record() {
    let sdl = sdl3::init().expect("SDL initializes");
    let video = sdl.video().expect("the video subsystem");
    let (mut renderer, _window) = renderer_with(&video, ResidencyPreference::ContentAddressed);
    let mut panel = Panel::new("leave-return", &renderer);

    let signs: Vec<Vec<u8>> = (0..SLOTS).map(|slot| sign(slot, 0)).collect();
    renderer
        .attach_scene(row_scene(&signs))
        .expect("generation 0 attaches");
    let warm = trace_snapshot().expect("the census is live");
    snapshot_lines(&mut panel, "warm", &warm);

    // LEAVE: the row re-attaches WITHOUT slot 7 — its texture's
    // last reference releases at the retirement (the eviction).
    let without: Vec<Vec<u8>> = signs
        .iter()
        .enumerate()
        .filter(|(slot, _)| *slot != 7)
        .map(|(_, bytes)| bytes.clone())
        .collect();
    renderer
        .attach_scene(row_scene(&without))
        .expect("the departure attaches");
    let departed = trace_snapshot().expect("the census is live");
    snapshot_lines(&mut panel, "after_leave", &departed);
    assert_eq!(
        departed.records.len(),
        warm.records.len(),
        "the forensic record survives the eviction"
    );
    assert_eq!(departed.live_identities, warm.live_identities - 1);
    let departed_ones: Vec<usize> = departed
        .records
        .iter()
        .enumerate()
        .filter(|(_, record)| !record.resident)
        .map(|(position, _)| position)
        .collect();
    assert_eq!(departed_ones.len(), 1, "exactly the left identity departed");
    let departed_record = &departed.records[departed_ones[0]];
    assert_eq!((departed_record.uploads, departed_record.evictions), (1, 1));

    // RETURN: the same bytes re-attach — the identity re-enters the
    // SAME record (first-touch order keeps its row), re-uploading
    // exactly once (the ruling's law).
    renderer
        .attach_scene(row_scene(&signs))
        .expect("the return attaches");
    let returned = trace_snapshot().expect("the census is live");
    snapshot_lines(&mut panel, "after_return", &returned);
    let record = returned
        .records
        .iter()
        .find(|record| record.identity == departed_record.identity)
        .expect("the record keeps its identity");
    assert!(record.resident);
    assert_eq!(
        (record.uploads, record.evictions),
        (2, 1),
        "the return re-uploads exactly once"
    );
    assert_eq!(returned.live_identities, warm.live_identities);

    // The following replacement RE-BINDS the returned identity
    // (no third upload) and evicts exactly slot 0's old sign.
    let mut signs_next = signs.clone();
    signs_next[0] = sign(0, 55);
    renderer
        .attach_scene(row_scene(&signs_next))
        .expect("the next replacement attaches");
    let next = trace_snapshot().expect("the census is live");
    snapshot_lines(&mut panel, "after_next", &next);
    let record = next
        .records
        .iter()
        .find(|candidate| candidate.identity == departed_record.identity)
        .expect("the record still lives");
    assert_eq!(record.uploads, 2, "the return stayed one re-upload");
    assert_eq!(
        next.total_evictions,
        returned.total_evictions + 1,
        "only the replaced identity left"
    );
    assert_eq!(renderer.stats().validation_errors, 0);
    panel.finish("residency-history.leave-return");
}

// ===================================================================
// CELL B-vi: a row exceeding ONE staging batch — multiple valid
// artifacts, NO cap moved.
// ===================================================================

#[test]
#[ignore = "requires a Vulkan device (pod: vendored lavapipe SOFTWARE; owner desktop: PHYSICAL evidence)"]
fn row_exceeding_one_staging_batches_chunks_under_unchanged_caps() {
    let sdl = sdl3::init().expect("SDL initializes");
    let video = sdl.video().expect("the video subsystem");
    let (mut renderer, _window) = renderer_with(&video, ResidencyPreference::ContentAddressed);
    let mut panel = Panel::new("multi-batch-row", &renderer);

    // 260 individually valid 256 KiB artifacts: JOINT demand 65 MiB
    // — above the pool's 64 MiB backpressure boundary, so the
    // attach rides BOUNDED 16 MiB chunks (at least five batches).
    // The caps are crossed BY THE ROW, never moved by this test.
    const CHUNKED_SLOTS: usize = 260;
    let joint = CHUNKED_SLOTS as u64 * TEX_BYTES as u64;
    assert!(joint > STAGING_POOL_MAX_BYTES);
    assert!(joint > STAGING_CHUNK_BUDGET_BYTES);
    panel.row("joint_demand_bytes", joint);
    panel.row(
        "expected_minimum_chunks",
        joint.div_ceil(STAGING_CHUNK_BUDGET_BYTES),
    );

    let constructed = trace_snapshot().expect("the census is live");
    let mut signs: Vec<Vec<u8>> = (0..CHUNKED_SLOTS).map(|slot| sign(slot, 0)).collect();
    // The same new identity crosses three chunk boundaries. Only its first
    // index enters the chunk plan; the other two adopt after completion.
    signs[70] = signs[0].clone();
    signs[140] = signs[0].clone();
    let unique_count = signs
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    assert_eq!(unique_count, CHUNKED_SLOTS - 2);
    let census_before = renderer.allocations();

    // Fail in the middle of the first row's chunk sequence. No new identity
    // may be registered before every chunk succeeds, and the previous live
    // bytes and lifetime totals must stand.
    renderer.inject_lifecycle_fault(LifecycleFaultSite::SceneTexture, 100);
    let failure = renderer
        .attach_scene(row_scene(&signs))
        .expect_err("the middle-chunk fault aborts the first attach");
    assert!(matches!(failure, RendererError::InjectedFault(_)));
    let failed = trace_snapshot().expect("the census survives the failed attach");
    assert_eq!(failed.records.len(), constructed.records.len());
    assert_eq!(failed.lifetime_totals, constructed.lifetime_totals);
    assert_eq!(failed.live_identities, constructed.live_identities);
    assert_eq!(
        renderer.allocations().texture_bytes,
        census_before.texture_bytes
    );
    let census_failed = renderer.allocations();
    assert_eq!(
        census_failed.texture_memory - census_before.texture_memory,
        100,
        "the injected middle-chunk fault stops after exactly 100 raw allocations"
    );
    panel.row("failed.lookup_work", format!("{:?}", failed.lookup_work));
    panel.row(
        "failed.texture_memory_delta",
        census_failed.texture_memory - census_before.texture_memory,
    );

    renderer
        .attach_scene(row_scene(&signs))
        .expect("the retry attaches after the one-shot fault is consumed");
    let census = renderer.allocations();
    panel.row(
        "attach.upload_submit_delta",
        census.upload_submits - census_before.upload_submits,
    );
    panel.row("attach.staging_pool_bytes", census.staging_pool_bytes);
    panel.row("attach.texture_bytes", census.texture_bytes);
    panel.row("attach.texture_memory", census.texture_memory);
    panel.row("attach.device_memory", census.device_memory);
    assert!(
        census.upload_submits - census_before.upload_submits >= 5,
        "the row stages through MULTIPLE batches (at least five chunks): {}",
        census.upload_submits - census_before.upload_submits
    );
    assert!(
        census.staging_pool_bytes <= STAGING_POOL_MAX_BYTES,
        "the backing respects the UNMOVED 64 MiB ceiling: {}",
        census.staging_pool_bytes
    );
    let warm = trace_snapshot().expect("the census is live");
    snapshot_lines(&mut panel, "warm", &warm);
    // The completed chunk arm registers every unique identity once and
    // adopts only the duplicate owners. The failed attempt above added
    // no record or lifetime charge.
    let unique_bytes = unique_count as u64 * TEX_BYTES as u64;
    assert_eq!(
        warm.records.len(),
        constructed.records.len() + unique_count,
        "every unique chunked identity enters the table once"
    );
    assert_eq!(
        warm.live_identities,
        constructed.live_identities + unique_count
    );
    assert_eq!(
        warm.total_uploads,
        constructed.total_uploads + unique_count as u64
    );
    assert_eq!(
        warm.total_copied_bytes - constructed.total_copied_bytes,
        unique_bytes,
        "duplicates do not stage their bytes again"
    );
    assert_eq!(
        warm.total_adoptions - constructed.total_adoptions,
        (CHUNKED_SLOTS - unique_count) as u64,
        "only the two duplicate owners adopt"
    );
    assert_eq!(warm.total_evictions, constructed.total_evictions);
    assert_eq!(
        census.texture_memory - census_failed.texture_memory,
        unique_count as u64,
        "one allocation per unique identity, not per slot"
    );

    // One changed identity uploads; every other slot adopts, including
    // all three owners of the cross-chunk duplicate identity.
    signs[13] = sign(13, 7);
    let census_mid = renderer.allocations();
    renderer
        .attach_scene(row_scene(&signs))
        .expect("the novel chunked replacement attaches");
    let census_next = renderer.allocations();
    panel.row(
        "replacement.upload_submit_delta",
        census_next.upload_submits - census_mid.upload_submits,
    );
    panel.row("replacement.texture_bytes", census_next.texture_bytes);
    panel.row("replacement.texture_memory", census_next.texture_memory);
    panel.row("replacement.device_memory", census_next.device_memory);
    assert!(census_next.upload_submits > census_mid.upload_submits);
    assert_eq!(
        census_next.texture_memory - census_mid.texture_memory,
        1,
        "only the changed identity allocates a new image"
    );
    let next = trace_snapshot().expect("the census is live");
    snapshot_lines(&mut panel, "replacement", &next);
    census_lines(&mut panel, "replacement", &renderer);
    assert_eq!(next.records.len(), warm.records.len() + 1);
    assert_eq!(next.total_uploads, warm.total_uploads + 1);
    assert_eq!(
        next.total_copied_bytes,
        warm.total_copied_bytes + TEX_BYTES as u64
    );
    assert_eq!(
        next.total_adoptions,
        warm.total_adoptions + (CHUNKED_SLOTS - 1) as u64
    );
    assert_eq!(next.total_evictions, warm.total_evictions + 1);
    assert_eq!(
        next.total_evicted_bytes,
        warm.total_evicted_bytes + TEX_BYTES as u64
    );
    assert_eq!(next.live_identities, warm.live_identities);
    assert_eq!(renderer.stats().validation_errors, 0);
    panel.finish("residency-history.multi-batch-row");
}

#[test]
#[ignore = "physical or software Vulkan comparison, serial only"]
fn split_chunk_pending_destinations_preserve_scene_and_ticket() {
    let sdl = sdl3::init().unwrap();
    let video = sdl.video().unwrap();
    let (mut renderer, _window) = renderer_with(&video, ResidencyPreference::ContentAddressed);
    let existing: Vec<_> = (0..SLOTS).map(|slot| sign(slot, 1)).collect();
    renderer
        .attach_program(row_scene(&existing).into_program())
        .expect("the previous scene attaches");
    let before = trace_snapshot().unwrap();
    let before_texture_bytes = renderer.allocations().texture_bytes;

    let signs: Vec<_> = (0..260).map(|slot| sign(slot, 0)).collect();
    // The first chunk completes; the second carries a real unsignaled
    // fence. This exercises a later slice sharing the mesh/index and
    // earlier raw images without deliberately hanging the device.
    renderer.inject_lifecycle_fault(LifecycleFaultSite::StagingFenceNeverSignals, 2);
    let failure = renderer
        .attach_program(indexed_row_scene(&signs))
        .expect_err("the later pending chunk refuses publication");
    assert!(matches!(failure, RendererError::Vulkan(_)));
    let after = trace_snapshot().unwrap();
    assert_eq!(after.live_identities, before.live_identities);
    let resident_bytes = |snapshot: &ResidencySnapshot| {
        snapshot
            .records
            .iter()
            .map(|record| record.resident_bytes)
            .sum::<u64>()
    };
    assert_eq!(resident_bytes(&after), resident_bytes(&before));
    assert_eq!(renderer.allocations().texture_bytes, before_texture_bytes);

    let retry = renderer
        .attach_program(indexed_row_scene(&signs))
        .expect_err("the pending ticket must refuse a new attach");
    assert!(
        format!("{retry:?}").contains("in flight"),
        "the retained ticket drives reconciliation: {retry:?}"
    );
    assert_eq!(renderer.stats().validation_errors, 0);
}

#[test]
#[ignore = "physical or software Vulkan comparison, serial only"]
fn late_duplicate_rebind_characterizes_attempt_accounting() {
    let sdl = sdl3::init().unwrap();
    let video = sdl.video().unwrap();
    let (mut renderer, _window) = renderer_with(&video, ResidencyPreference::ContentAddressed);
    let existing: Vec<_> = (0..SLOTS).map(|slot| sign(slot, 1)).collect();
    renderer
        .attach_scene(row_scene(&existing))
        .expect("the previous scene attaches");
    let before = trace_snapshot().unwrap();
    let prior = renderer.allocations();

    let mut signs: Vec<_> = (0..260).map(|slot| sign(slot, 0)).collect();
    signs[70] = signs[0].clone();
    signs[140] = signs[0].clone();
    renderer.inject_lifecycle_fault(LifecycleFaultSite::ResidencyRebind, 1);
    let error = renderer
        .attach_scene(row_scene(&signs))
        .expect_err("the late duplicate adoption refuses");
    assert!(matches!(error, RendererError::InjectedFault(_)));
    let after = trace_snapshot().unwrap();
    let current = renderer.allocations();
    assert_eq!(before.live_identities, after.live_identities);
    assert_eq!(prior.texture_bytes, current.texture_bytes);
    assert_eq!(renderer.stats().validation_errors, 0);
    // Physical attempts and forensic history are deliberately not
    // rewritten to mimic a committed-generation rollback. A committed-only
    // history law would be a new visible contract requiring OWNER-RATIFICATION.
    eprintln!(
        "late duplicate characterization: records {} -> {}, uploads {} -> {}, live identities {} -> {}",
        before.records.len(),
        after.records.len(),
        before.total_uploads,
        after.total_uploads,
        before.live_identities,
        after.live_identities
    );
    renderer
        .attach_scene(row_scene(&signs))
        .expect("the retry reconciles and attaches");
    assert_eq!(renderer.stats().validation_errors, 0);
}
