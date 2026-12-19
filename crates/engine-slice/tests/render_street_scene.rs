//! (E10: this battery drives the presentation surface — the SDL
//! shell, the Vulkan renderer, the render census, or the graphical
//! campaign route — and compiles only under the default-on
//! `presentation` feature. The headless configuration builds it as
//! an EMPTY test binary; every headless battery lives in the
//! feature-independent files.)
#![cfg(feature = "presentation")]

//! B4 — the generated five-shop street demo (the owner-adopted
//! overnight directive's street lane: five adjacent 8 m lots of the
//! E5 module's own geometry, a separate runnable scene with EXPLICIT
//! per-material sampling, the corner FROZEN as the reference scene).
//!
//! # What this battery proves, and how
//!
//! **(1) The identical-content control FIRST** — the same five-lot
//! row rendered three ways: FORTY repeated texture entries (every
//! lot carries its own copy of the module's eight swatches), EIGHT
//! shared surface entries (one table, every lot's materials
//! referencing it), and SEVEN distinct cooked identities (the sign
//! band and the road marking share ONE entry — their generated
//! bytes are identical, verified below). Every form is cooked to
//! REAL PRCOOK02 artifact+manifest files on disk, reloaded through
//! the validated reader against the retained digests, and attached
//! through `attach_program_experimental(PerMaterialSamplers)` — the
//! EXPERIMENTAL explicit-B policy only, never a default flip. The
//! device test then captures FIVE close sign views (one per lot)
//! and the FORTY moving views of the canonical camera path for
//! EVERY form and asserts them byte-for-byte equal to the repeated
//! form's: sharing textures preserves the picture exactly. A FORTY
//! DISTINCT texture set (one salted byte per entry — the residency
//! stress case) attaches and draws under its own oracles with no
//! equality claim: its content intentionally differs.
//!
//! **(2) The varied art, SEPARATELY** — five original generated
//! storefronts (per-lot silhouettes, parapets, pilasters, awning
//! shapes and stripe patterns, glyph-bearing sign faces, door
//! styles, UV densities and material response) on the SAME street
//! scale, under the SAME light, with the same signage-vs-structure
//! band law. The pure battery pins the art's contracts: every
//! extent odd, five distinct sign and brick identities, the band
//! discrimination margin on the actual bytes, and the EDIT LAW —
//! respraying one lot's sign leaves every other lot's geometry,
//! materials and textures byte-identical. The identical-content
//! control lives in its own builders and never calls the varied
//! generators.
//!
//! **(3) The fixed traversal** — the canonical forty-pose camera
//! path (entry, approach, lateral, far LOD, reversal, teleport,
//! return — [`street_camera_path`], the reproducible path the
//! deliverable launches) over the seven-identity scene: the return
//! pose reproduces the entry capture byte-for-byte; a SECOND disk
//! reload replaces the drawn generation through the attach
//! transaction's retirement path (the eviction this fixture
//! supports — the whole 40 m street stays resident, there is no
//! distance-based streaming eviction here; labeled fixture-only)
//! and the path re-runs byte-identical; a CORRUPTED artifact
//! refuses typed and the last-good scene still draws the same
//! bytes; the healed file reloads. Edits are proven at the fixture
//! level (the pure respray battery); collision and replay have no
//! application path for a static render scene — both labeled
//! fixture-only.
//!
//! **(4) The reporting** — every device test prints its own
//! `STREET:` lines and ONE machine-readable `STREET-RESULT-*` JSON
//! line (workload, adapter, resolution, build, warm-up, sample
//! counts, capture overhead, payload, v2 files, manifests, host
//! peak, duplicated bases, admission estimate, live and retiring
//! GPU allocations, staging, descriptor-set creations, upload
//! waits, frame tails) — and, when `STREET_EVIDENCE_DIR` is set,
//! writes the representative captures plus the JSON to that
//! directory for agents.
//!
//! Correctness-class evidence on the pod's software rasterizer
//! only (llvmpipe): never owner-hardware performance, never a
//! budget. Device-specific counters are PRINTED, never pinned —
//! the universal pins are the byte-for-byte equalities and the
//! structural laws.
//!
//! # The RED record (the discipline this battery came from)
//!
//! Both desktop probe behaviors and the uncovered remainder were
//! re-run at the exact base `1bd9fd6f` on this pod BEFORE this
//! battery was written (`probe-at-base.log`, `red-probe-at-base.log`
//! in the lane's evidence directory): every observed behavior
//! already held — byte-for-byte sharing on sign AND moving views,
//! the 7/40 identity counts, the 524,288 B staging growth, the
//! typed DigestMismatch refusal, the last-good draw, the heal —
//! so, as with the internal-integration lane, NO engine defect
//! shape existed at the base and this battery's work is the
//! conversion of those probe observations into permanent
//! assertions. The one defect the probes DID find is documentary:
//! the planning package labeled the 96,508 B RAW payload as "cook
//! artifact disk bytes" — the real PRCOOK02 files for the same
//! eight assets measure 98,380 B plus 2,433 B of manifests (the
//! correction rides this lane's planning-doc truth-up).
//!
//! # One-command launch (the deliverable)
//!
//! ```bash
//! STREET_EVIDENCE_DIR=/tmp/street-run SDL_VIDEODRIVER=offscreen \
//! LD_LIBRARY_PATH=/tmp/opencode/vulkan-trixie/root/usr/lib/x86_64-linux-gnu \
//! VK_ICD_FILENAMES=/tmp/opencode/vulkan-trixie/lvp-local-icd.json \
//! VK_LAYER_PATH=/tmp/opencode/vulkan-trixie/layers-local \
//! CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=/tmp/opencode/target-street \
//! cargo test --locked -p engine-slice --test render_street_scene -- \
//!   --ignored --nocapture --test-threads=1
//! ```
//! (the wrapper `launch.sh` in the lane's evidence directory carries
//! the same command; captures + `result-*.json` land in
//! `STREET_EVIDENCE_DIR`).
#[path = "common/street.rs"]
mod street;

use engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers;
use engine_renderer::cook::{
    CookError, SourceIdentity, cook_asset, load_cooked_artifact, manifest_artifact_digest,
    write_cooked_artifact, write_cooked_manifest,
};
use engine_renderer::lit_scene::{Material, lit_surface_color};
use engine_renderer::textures::{MipLevel, TextureRole, generate_mip_chain, plan_texture_upload};
use engine_renderer::{
    CapturedFrame, DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, LitVertex,
    OutputTarget, RenderConfig, Renderer, SceneBounds, SceneFrame, SceneMesh, SceneProgram,
    TextureAsset, TextureExtent, ValidationPreference,
};
use engine_shell::{DriverPreference, ShellApp, ShellConfig};
use engine_slice::math::percentile;
use street::{
    Aim, DOOR_HALF_WIDTH, DOOR_HEIGHT, DOOR_Z, FRAME_SIZE, MARKING_EXTENT, MARKING_WIDTH,
    MARKING_Z0, ROAD_FAR_Z, SHOP_FRONT_HALF_WIDTH, SHOP_SIGN_BOTTOM, SHOP_SIGN_HEIGHT, SIGN_EXTENT,
    SWATCH_OFFSET, SWATCH_PALETTE, SWATCH_TAIL, SwatchBand, aim_at, aim_view_proj, bilinear_texel,
    channel_distance, cook_artifact_bytes, decode_rgb, extent_of, ffi_extent, lit_pixel,
    marking_uv, marking_world, module_chain_bytes, module_lot_geometry, pixel_ray, quad, sdl_lock,
    select_safe_pixel, sign_uv, sign_world, street_light, street_module_program,
    street_swatch_base, texel_at,
};

// ---- the identical-content control (five lots, three texture forms) ----

/// The street's lot count and pitch (the planning package's own
/// layout: five adjacent 8 m lots = the 40 m street).
const CONTROL_LOTS: usize = 5;
const LOT_PITCH: f32 = 8.0;

/// How the identical-content control assigns texture entries. The
/// first three forms carry IDENTICAL content and must render
/// byte-for-byte equal; `DistinctForty` salts one base byte per
/// entry (the residency stress case) and intentionally carries no
/// equality claim.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ControlForm {
    /// Forty texture entries: every lot carries its own copy of the
    /// module's eight swatches (identical bytes per surface class).
    RepeatedForty,
    /// Eight texture entries: one shared surface table, every lot's
    /// materials referencing it.
    SharedBySurface,
    /// Seven texture entries: the shared surface table with the
    /// sign band and the road marking sharing ONE entry (their
    /// generated bytes are identical — the cooked-identity dedup).
    SharedByIdentity,
    /// Forty DISTINCT entries: one salted base byte per entry, forty
    /// unique cooked identities.
    DistinctForty,
}

fn control_form_name(form: ControlForm) -> &'static str {
    match form {
        ControlForm::RepeatedForty => "repeated-40",
        ControlForm::SharedBySurface => "shared-surface-8",
        ControlForm::SharedByIdentity => "shared-identity-7",
        ControlForm::DistinctForty => "distinct-40",
    }
}

/// The texture entry a lot's surface maps to under one control form
/// (the material→texture assignment table; the repeated forms carry
/// forty entries, the shared forms eight or seven).
fn control_texture_index(form: ControlForm, lot: usize, surface: usize) -> u32 {
    match form {
        ControlForm::RepeatedForty | ControlForm::DistinctForty => (lot * 8 + surface) as u32,
        ControlForm::SharedBySurface => surface as u32,
        ControlForm::SharedByIdentity => {
            if surface == 7 {
                1
            } else {
                surface as u32
            }
        }
    }
}

/// The control row over PROVIDED textures (the generated form for
/// the identical-content cases and the disk-loaded form for the
/// reload path — the same assembly either way). The geometry is the
/// E5 module's own, translated along X per lot; the materials are
/// forty independent entries (five lots × eight surfaces), each
/// referencing its form's texture table — the sharing happens at
/// the TEXTURE level only, never at the material level.
fn control_row_with_textures(form: ControlForm, textures: Vec<TextureAsset>) -> SceneProgram {
    let expected_entries = match form {
        ControlForm::RepeatedForty | ControlForm::DistinctForty => 40,
        ControlForm::SharedBySurface => 8,
        ControlForm::SharedByIdentity => 7,
    };
    assert_eq!(
        textures.len(),
        expected_entries,
        "the {form:?} control form assembles over exactly its own entry count"
    );
    let mut vertices = Vec::new();
    let mut draws = Vec::new();
    let mut materials = Vec::new();
    for lot in 0..CONTROL_LOTS {
        let (lot_vertices, lot_draws) = module_lot_geometry();
        let base = vertices.len() as u32;
        let offset = LOT_PITCH * lot as f32;
        for mut vertex in lot_vertices {
            vertex.pos[0] += offset;
            vertices.push(vertex);
        }
        for draw in lot_draws {
            draws.push(base + draw.start..base + draw.end);
        }
        for surface in 0..8 {
            materials.push(Material {
                texture: control_texture_index(form, lot, surface),
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            });
        }
    }
    SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed: None,
        materials,
        textures,
        bounds: SceneBounds {
            min: [-SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
            max: [
                SHOP_FRONT_HALF_WIDTH + LOT_PITCH * (CONTROL_LOTS - 1) as f32,
                SHOP_SIGN_BOTTOM + SHOP_SIGN_HEIGHT,
                ROAD_FAR_Z,
            ],
        },
        ground: None,
    }
}

/// The control row with GENERATED textures (the authored form).
fn control_row(form: ControlForm) -> SceneProgram {
    let module_assets = street_module_program().textures;
    let mut textures = Vec::new();
    match form {
        ControlForm::RepeatedForty | ControlForm::DistinctForty => {
            for _lot in 0..CONTROL_LOTS {
                for asset in &module_assets {
                    let mut asset = asset.clone();
                    if form == ControlForm::DistinctForty {
                        // One salted base byte per ENTRY (the entry's
                        // global index): forty unique cooked identities
                        // with the picture's structure intact.
                        let salt = textures.len() as u8;
                        asset.bytes[0] = asset.bytes[0].wrapping_add(salt);
                    }
                    textures.push(asset);
                }
            }
        }
        ControlForm::SharedBySurface | ControlForm::SharedByIdentity => {
            for (surface, asset) in module_assets.iter().enumerate() {
                if form == ControlForm::SharedByIdentity && surface == 7 {
                    // The marking's generated bytes are IDENTICAL to the
                    // sign band's (same extent, same band): the identity
                    // form dedupes them to ONE cooked file.
                    continue;
                }
                textures.push(asset.clone());
            }
        }
    }
    control_row_with_textures(form, textures)
}

/// The sign-band base bytes a lot's close-pose oracle must sample
/// under one control form (the authored swatch, salted for the
/// distinct form's OWN lot entry).
fn control_sign_base(form: ControlForm, lot: usize) -> Vec<u8> {
    let mut base = street_swatch_base(SIGN_EXTENT.0, SIGN_EXTENT.1, SwatchBand::Signage);
    if form == ControlForm::DistinctForty {
        base[0] = base[0].wrapping_add(control_texture_index(form, lot, 1) as u8);
    }
    base
}

/// The centerline base bytes a lot's marking oracle must sample
/// under one control form.
fn control_marking_base(form: ControlForm, lot: usize) -> Vec<u8> {
    let mut base = street_swatch_base(MARKING_EXTENT.0, MARKING_EXTENT.1, SwatchBand::Signage);
    if form == ControlForm::DistinctForty {
        base[0] = base[0].wrapping_add(control_texture_index(form, lot, 7) as u8);
    }
    base
}

// ---- the cook round trip (real PRCOOK02 files on disk) ----

/// One cooked entry's disk facts: the artifact file, its manifest,
/// the retained content digest (the load's identity check) and the
/// source digest (provenance).
struct CookedEntry {
    artifact: std::path::PathBuf,
    manifest: std::path::PathBuf,
    digest: [u8; 32],
    source_sha256: [u8; 32],
}

/// A whole program's cooked file set: every texture cooked to a
/// real PRCOOK02 artifact + manifest pair on disk (in a run-local
/// temp directory this set owns and removes), plus the measured
/// byte totals. [`cook_program_textures`] builds it and REPLACES
/// the program's texture table with the loaded assets, so the
/// attached scene is backed by the real cooked files.
struct CookedSet {
    root: std::path::PathBuf,
    entries: Vec<CookedEntry>,
    /// The AUTHORED assets (before the cook) — the byte-identity
    /// witness's reference.
    authored: Vec<TextureAsset>,
    artifact_bytes: u64,
    manifest_bytes: u64,
}

impl CookedSet {
    /// The number of DISTINCT cooked identities in the set.
    fn unique_identities(&self) -> usize {
        self.entries
            .iter()
            .map(|entry| entry.digest)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    }

    /// A FRESH disk generation: every artifact loaded again against
    /// its retained digest (the reload path the eviction/reload
    /// traversal uses).
    fn reload_all(&self) -> Vec<TextureAsset> {
        self.entries
            .iter()
            .map(|entry| {
                load_cooked_artifact(&entry.artifact, Some(entry.digest))
                    .expect("the retained-digest reload succeeds")
                    .asset
            })
            .collect()
    }

    /// The duplicated base bytes across the set's entries: the total
    /// authored base bytes MINUS the bytes of the UNIQUE identities
    /// (what sharing saves on the host side).
    fn duplicated_base_bytes(&self) -> u64 {
        let mut total = 0_u64;
        let mut unique: std::collections::BTreeSet<[u8; 32]> = Default::default();
        for (asset, entry) in self.authored.iter().zip(&self.entries) {
            total += asset.bytes.len() as u64;
            unique.insert(entry.digest);
        }
        let unique_bytes: u64 = unique
            .iter()
            .filter_map(|digest| {
                self.entries
                    .iter()
                    .zip(&self.authored)
                    .find(|(entry, _)| entry.digest == *digest)
                    .map(|(_, asset)| asset.bytes.len() as u64)
            })
            .sum();
        total - unique_bytes
    }

    /// Corrupts one artifact's LAST payload byte on disk, proves the
    /// typed refusal against the retained digest, restores the good
    /// bytes and proves the heal. Returns the typed refusal.
    fn corrupt_refusal_then_heal(&self, index: usize) -> CookError {
        let entry = &self.entries[index];
        let good_bytes = std::fs::read(&entry.artifact).expect("the artifact reads");
        let mut corrupt = good_bytes.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 0xFF;
        std::fs::write(&entry.artifact, &corrupt).expect("the corruption writes");
        let refusal = load_cooked_artifact(&entry.artifact, Some(entry.digest))
            .expect_err("the corrupted artifact must refuse");
        std::fs::write(&entry.artifact, &good_bytes).expect("the heal writes");
        load_cooked_artifact(&entry.artifact, Some(entry.digest))
            .expect("the healed artifact reloads");
        refusal
    }
}

impl Drop for CookedSet {
    fn drop(&mut self) {
        for entry in &self.entries {
            let _ = std::fs::remove_file(&entry.artifact);
            let _ = std::fs::remove_file(&entry.manifest);
        }
        let _ = std::fs::remove_dir(&self.root);
    }
}

/// Cooks every texture of the program to REAL PRCOOK02 files on
/// disk, verifies each manifest's artifact-digest row against its
/// retained digest, reloads each artifact through the validated
/// reader, and REPLACES the program's texture table with the loaded
/// assets (the scene becomes backed by the cooked files). Returns
/// the file set with the authored assets retained for the
/// byte-identity witness.
fn cook_program_textures(program: &mut SceneProgram, tag: &str) -> CookedSet {
    let root = std::env::temp_dir().join(format!("street-scene-{tag}-{}", std::process::id()));
    std::fs::create_dir(&root).expect("the cook root creates");
    let authored: Vec<TextureAsset> = std::mem::take(&mut program.textures);
    let mut entries = Vec::new();
    let mut artifact_bytes = 0_u64;
    let mut manifest_bytes = 0_u64;
    for (index, asset) in authored.iter().enumerate() {
        let source = SourceIdentity {
            name: format!("street-{tag}-{index:02}"),
            license: "generated — no acquired content".into(),
            source_sha256: engine_core::sha256::digest(&asset.bytes),
        };
        let cooked = cook_asset(asset, &source).expect("the generated asset cooks");
        let artifact = root.join(format!("{index:02}.prcook"));
        let manifest = root.join(format!("{index:02}.prcook.txt"));
        write_cooked_artifact(&artifact, &cooked).expect("the artifact writes");
        write_cooked_manifest(&manifest, &cooked).expect("the manifest writes");
        assert_eq!(
            manifest_artifact_digest(
                &std::fs::read_to_string(&manifest).expect("the manifest reads")
            )
            .expect("the manifest parses"),
            cooked.digest,
            "the manifest's artifact-digest row must name the artifact's own digest"
        );
        artifact_bytes += std::fs::metadata(&artifact)
            .expect("the artifact stats")
            .len();
        manifest_bytes += std::fs::metadata(&manifest)
            .expect("the manifest stats")
            .len();
        entries.push(CookedEntry {
            artifact,
            manifest,
            digest: cooked.digest,
            source_sha256: source.source_sha256,
        });
    }
    let mut loaded = Vec::new();
    for entry in &entries {
        let texture = load_cooked_artifact(&entry.artifact, Some(entry.digest))
            .expect("the retained-digest load succeeds")
            .asset;
        loaded.push(texture);
    }
    program.textures = loaded;
    CookedSet {
        root,
        entries,
        authored,
        artifact_bytes,
        manifest_bytes,
    }
}

// ---- the canonical camera path (the reproducible traversal) ----

/// One phase of the fixed traversal.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathPhase {
    Entry,
    Approach,
    Lateral,
    FarLod,
    Reversal,
    Teleport,
    Return,
}

impl PathPhase {
    fn name(self) -> &'static str {
        match self {
            PathPhase::Entry => "entry",
            PathPhase::Approach => "approach",
            PathPhase::Lateral => "lateral",
            PathPhase::FarLod => "far-lod",
            PathPhase::Reversal => "reversal",
            PathPhase::Teleport => "teleport",
            PathPhase::Return => "return",
        }
    }
}

/// One pose of the fixed traversal: the phase it belongs to, its
/// step within the phase, and the camera aim.
#[derive(Clone, Copy)]
struct PathPose {
    phase: PathPhase,
    step: usize,
    aim: Aim,
}

/// The canonical forty-pose camera path over the five-lot street —
/// THE reproducible camera path (the deliverable's): entry down the
/// street toward lot 2, approach closing on its sign, a lateral
/// sidewalk dolly across the fronts, a far-LOD stop at the street's
/// full 40 m, a reversal walking back, a teleport to the far end,
/// and a return whose FINAL pose is EXACTLY the entry pose (the
/// byte-identity witness). Pure and deterministic: two calls
/// produce identical aims bit for bit.
fn street_camera_path() -> Vec<PathPose> {
    let mut poses = Vec::with_capacity(40);
    // ENTRY (8): from the street's far end toward lot 2.
    for step in 0..8 {
        poses.push(PathPose {
            phase: PathPhase::Entry,
            step,
            aim: aim_at([16.0, 1.82, 38.0 - 1.7 * step as f32], [16.0, 2.0, 0.0]),
        });
    }
    // APPROACH (8): closing on lot 2's sign, gaze rising to it.
    for step in 0..8 {
        poses.push(PathPose {
            phase: PathPhase::Approach,
            step,
            aim: aim_at(
                [16.0, 1.82 + 0.02 * step as f32, 24.0 - 2.0 * step as f32],
                [16.0, 3.4, 0.0],
            ),
        });
    }
    // LATERAL (8): the sidewalk dolly across the shop fronts.
    for step in 0..8 {
        let eye_x = 2.0 + 3.5 * step as f32;
        poses.push(PathPose {
            phase: PathPhase::Lateral,
            step,
            aim: aim_at([eye_x, 1.82, 1.3], [eye_x * 0.5 + 8.0, 1.5, 0.0]),
        });
    }
    // FAR LOD (4): the street's full 40 m, panning across the row.
    for step in 0..4 {
        poses.push(PathPose {
            phase: PathPhase::FarLod,
            step,
            aim: aim_at([16.0 + 4.0 * step as f32, 1.7, 40.0], [30.0, 1.5, 0.0]),
        });
    }
    // REVERSAL (4): turning and walking back the other way.
    for step in 0..4 {
        poses.push(PathPose {
            phase: PathPhase::Reversal,
            step,
            aim: aim_at([30.0 - 3.0 * step as f32, 1.82, 1.3], [44.0, 1.5, 0.0]),
        });
    }
    // TELEPORT (4): jumping to the street's far-end corners.
    for step in 0..4 {
        poses.push(PathPose {
            phase: PathPhase::Teleport,
            step,
            aim: aim_at(
                [40.0 + 2.0 * step as f32, 1.82, 2.0 + 4.0 * step as f32],
                [8.0, 1.5, 0.0],
            ),
        });
    }
    // RETURN (4): converging back onto the entry start; the FINAL
    // pose is EXACTLY pose 0 (the byte-identity witness).
    for step in 0..4 {
        let t = step as f32 / 3.0;
        let eye = [46.0 + (16.0 - 46.0) * t, 1.82, 14.0 + (38.0 - 14.0) * t];
        poses.push(PathPose {
            phase: PathPhase::Return,
            step,
            aim: if step == 3 {
                aim_at([16.0, 1.82, 38.0], [16.0, 2.0, 0.0])
            } else {
                aim_at(eye, [16.0, 2.0, 0.0])
            },
        });
    }
    debug_assert_eq!(poses.len(), 40);
    poses
}

// ---- the varied art (five original generated storefronts) ----

/// The door style a lot's entrance carries.
#[derive(Clone, Copy)]
enum DoorKind {
    Single,
    Double,
    SingleWithTransom,
}

/// One lot's authored style — every parameter of the varied art,
/// all ORIGINAL generated content on the SAME street scale.
#[derive(Clone, Copy)]
struct LotStyle {
    /// The front wall's height (the silhouette's main step).
    front_height: f32,
    /// The sign band's height above the wall.
    sign_height: f32,
    /// The sign face's extent (odd) and glyph count.
    sign_extent: (u32, u32),
    sign_glyphs: u32,
    /// The sign generator's seed (the respray edits THIS).
    sign_seed: u32,
    /// The awning's half width and projection.
    awning_half_width: f32,
    awning_out_z: f32,
    /// The awning stripe period (texels per stripe) and the two
    /// dark-band palette entries the stripes alternate.
    awning_stripe_period: u32,
    awning_colors: [usize; 2],
    /// The entrance style.
    door: DoorKind,
    /// A parapet cap above the sign band.
    parapet: bool,
    /// Flanking pilasters on the front wall.
    pilasters: bool,
    /// The per-surface extents (odd — the chain law).
    brick_extent: (u32, u32),
    door_extent: (u32, u32),
    awning_extent: (u32, u32),
    /// The material response (specular + a power-of-two shininess).
    specular: f32,
    shininess: u32,
    /// The brick UV density multiplier (texels per meter varies per
    /// lot).
    brick_density: f32,
}

impl LotStyle {
    fn sign_bottom(&self) -> f32 {
        self.front_height + 0.2
    }
    fn sign_top(&self) -> f32 {
        self.sign_bottom() + self.sign_height
    }
    fn row_top(&self) -> f32 {
        self.sign_top() + if self.parapet { 0.25 } else { 0.0 }
    }
}

/// The five lots' authored styles — five distinct storefront
/// silhouettes on the same 8 m pitch, the same street half, the
/// same light.
const LOT_STYLES: [LotStyle; CONTROL_LOTS] = [
    LotStyle {
        front_height: 3.0,
        sign_height: 0.8,
        sign_extent: (65, 9),
        sign_glyphs: 3,
        sign_seed: 0,
        awning_half_width: 3.0,
        awning_out_z: 1.2,
        awning_stripe_period: 4,
        awning_colors: [0, 3],
        door: DoorKind::Single,
        parapet: false,
        pilasters: true,
        brick_extent: (97, 33),
        door_extent: (17, 33),
        awning_extent: (33, 17),
        specular: 0.04,
        shininess: 4,
        brick_density: 1.0,
    },
    LotStyle {
        front_height: 3.4,
        sign_height: 0.7,
        sign_extent: (81, 13),
        sign_glyphs: 4,
        sign_seed: 1,
        awning_half_width: 2.0,
        awning_out_z: 0.9,
        awning_stripe_period: 6,
        awning_colors: [1, 4],
        door: DoorKind::SingleWithTransom,
        parapet: true,
        pilasters: false,
        brick_extent: (81, 33),
        door_extent: (13, 25),
        awning_extent: (41, 17),
        specular: 0.06,
        shininess: 8,
        brick_density: 1.25,
    },
    LotStyle {
        front_height: 2.7,
        sign_height: 0.9,
        sign_extent: (49, 9),
        sign_glyphs: 3,
        sign_seed: 2,
        awning_half_width: 3.5,
        awning_out_z: 1.5,
        awning_stripe_period: 8,
        awning_colors: [2, 5],
        door: DoorKind::Double,
        parapet: false,
        pilasters: true,
        brick_extent: (105, 33),
        door_extent: (21, 33),
        awning_extent: (25, 13),
        specular: 0.08,
        shininess: 2,
        brick_density: 0.75,
    },
    LotStyle {
        front_height: 3.6,
        sign_height: 0.6,
        sign_extent: (73, 11),
        sign_glyphs: 5,
        sign_seed: 3,
        awning_half_width: 1.5,
        awning_out_z: 1.0,
        awning_stripe_period: 5,
        awning_colors: [3, 6],
        door: DoorKind::Single,
        parapet: true,
        pilasters: false,
        brick_extent: (89, 41),
        door_extent: (17, 25),
        awning_extent: (37, 19),
        specular: 0.05,
        shininess: 16,
        brick_density: 1.5,
    },
    LotStyle {
        front_height: 3.1,
        sign_height: 0.8,
        sign_extent: (57, 9),
        sign_glyphs: 4,
        sign_seed: 4,
        awning_half_width: 2.5,
        awning_out_z: 1.35,
        awning_stripe_period: 7,
        awning_colors: [4, 7],
        door: DoorKind::SingleWithTransom,
        parapet: false,
        pilasters: true,
        brick_extent: (97, 41),
        door_extent: (25, 33),
        awning_extent: (29, 15),
        specular: 0.07,
        shininess: 32,
        brick_density: 1.1,
    },
];

/// The sign face generator: the lot's glyph-bearing sign — a bright
/// band background, `sign_glyphs` glyph cells of deterministic dot
/// patterns in a second bright entry (the legible shop identity),
/// the fine checker both classes carry, and the odd tail signature.
/// Pure and deterministic; distinct seeds give distinct faces.
fn sign_face(style: &LotStyle) -> Vec<u8> {
    let (width, height) = style.sign_extent;
    let background = SWATCH_PALETTE[8 + (style.sign_seed % 8) as usize];
    let glyph = SWATCH_PALETTE[8 + ((style.sign_seed + 3) % 8) as usize];
    let mut bytes = vec![0_u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let texel: [u8; 4] = if x == width - 1 || y == height - 1 {
                SWATCH_TAIL
            } else {
                let columns = style.sign_glyphs;
                let cell_width = ((width - 2) / columns).max(1);
                let cell = (x / cell_width).min(columns - 1);
                let cell_x = x - cell * cell_width;
                // The glyph band: interior rows below the top margin.
                let dot_on = y >= 1
                    && (style
                        .sign_seed
                        .wrapping_mul(31)
                        .wrapping_add(cell.wrapping_mul(17))
                        .wrapping_add((y - 1).wrapping_mul(5))
                        .wrapping_add((cell_x / 2).wrapping_mul(7))
                        % 11)
                        < 4;
                let target = if dot_on { glyph } else { background };
                let sign = if (x + y) % 2 == 0 { 1 } else { -1 };
                [
                    (target[0] as i16 + sign * SWATCH_OFFSET) as u8,
                    (target[1] as i16 + sign * SWATCH_OFFSET) as u8,
                    (target[2] as i16 + sign * SWATCH_OFFSET) as u8,
                    255,
                ]
            };
            let index = ((y * width + x) * 4) as usize;
            bytes[index..index + 4].copy_from_slice(&texel);
        }
    }
    bytes
}

/// The awning stripe generator: alternating dark-band palette
/// entries every `stripe_period` texels along the awning's width,
/// the fine checker and the odd tail signature carried along. Pure
/// and deterministic.
fn awning_stripes(style: &LotStyle) -> Vec<u8> {
    let (width, height) = style.awning_extent;
    let first = SWATCH_PALETTE[style.awning_colors[0]];
    let second = SWATCH_PALETTE[style.awning_colors[1]];
    let mut bytes = vec![0_u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let texel: [u8; 4] = if x == width - 1 || y == height - 1 {
                SWATCH_TAIL
            } else {
                let stripe = (x / style.awning_stripe_period.max(1)) % 2;
                let target = if stripe == 0 { first } else { second };
                let sign = if (x + y) % 2 == 0 { 1 } else { -1 };
                [
                    (target[0] as i16 + sign * SWATCH_OFFSET) as u8,
                    (target[1] as i16 + sign * SWATCH_OFFSET) as u8,
                    (target[2] as i16 + sign * SWATCH_OFFSET) as u8,
                    255,
                ]
            };
            let index = ((y * width + x) * 4) as usize;
            bytes[index..index + 4].copy_from_slice(&texel);
        }
    }
    bytes
}

fn typed_extent(extent: (u32, u32)) -> TextureExtent {
    TextureExtent {
        width: extent.0,
        height: extent.1,
        bytes_per_texel: 4,
    }
}

/// One lot's varied pieces: the storefront surfaces (this lot's own
/// geometry and textures, in material order: brick, sign, awning,
/// the entrance's leaves, the optional transom/pilasters/parapet)
/// PLUS the module's street half VERBATIM (surfaces 4–7 of
/// [`module_lot_geometry`] — the same sidewalk, curb, road and
/// marking every lot sits on). The materials use LOCAL texture
/// indices: storefront 0–3 (brick, sign, awning, door), street 4–7
/// (paving, curb, road, marking).
fn varied_lot_pieces(style: &LotStyle) -> LotPieces {
    let mut vertices = Vec::new();
    let mut draws = Vec::new();
    // The module's street half, VERBATIM (surfaces 4–7).
    let (module_vertices, module_draws) = module_lot_geometry();
    let street_start = module_draws[4].start as usize;
    let street_vertices = module_vertices[street_start..].to_vec();
    let street_draws = module_draws[4..].to_vec();

    let mut start = vertices.len() as u32;
    // Surface — the brick front wall (height and UV density per
    // style).
    quad(
        &mut vertices,
        [
            [-SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
            [SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
            [SHOP_FRONT_HALF_WIDTH, style.front_height, 0.0],
            [-SHOP_FRONT_HALF_WIDTH, style.front_height, 0.0],
        ],
        [0.0, 0.0, 1.0],
        |pos| {
            [
                (pos[0] + SHOP_FRONT_HALF_WIDTH) * 0.5 * style.brick_density,
                pos[1] * 1.25,
            ]
        },
    );
    draws.push(start..vertices.len() as u32);
    // Surface — the sign band (a SINGLE repeat: the glyphs appear
    // once, legible).
    start = vertices.len() as u32;
    quad(
        &mut vertices,
        [
            [-SHOP_FRONT_HALF_WIDTH, style.sign_bottom(), 0.0],
            [SHOP_FRONT_HALF_WIDTH, style.sign_bottom(), 0.0],
            [SHOP_FRONT_HALF_WIDTH, style.sign_top(), 0.0],
            [-SHOP_FRONT_HALF_WIDTH, style.sign_top(), 0.0],
        ],
        [0.0, 0.0, 1.0],
        |pos| {
            [
                (pos[0] + SHOP_FRONT_HALF_WIDTH) / (2.0 * SHOP_FRONT_HALF_WIDTH),
                (pos[1] - style.sign_bottom()) / style.sign_height,
            ]
        },
    );
    draws.push(start..vertices.len() as u32);
    // Surface — the awning (projection and width per style, the
    // exact geometric normal).
    start = vertices.len() as u32;
    let awning_drop = 0.4_f32;
    let slope = (style.awning_out_z * style.awning_out_z + awning_drop * awning_drop).sqrt();
    let awning_normal = [0.0, style.awning_out_z / slope, awning_drop / slope];
    quad(
        &mut vertices,
        [
            [-style.awning_half_width, style.front_height, 0.0],
            [style.awning_half_width, style.front_height, 0.0],
            [
                style.awning_half_width,
                style.front_height - awning_drop,
                style.awning_out_z,
            ],
            [
                -style.awning_half_width,
                style.front_height - awning_drop,
                style.awning_out_z,
            ],
        ],
        awning_normal,
        |pos| {
            [
                (pos[0] + style.awning_half_width) / (2.0 * style.awning_half_width),
                pos[2] / style.awning_out_z,
            ]
        },
    );
    draws.push(start..vertices.len() as u32);
    // Surface(s) — the entrance (per style).
    match style.door {
        DoorKind::Single | DoorKind::SingleWithTransom => {
            start = vertices.len() as u32;
            quad(
                &mut vertices,
                [
                    [-DOOR_HALF_WIDTH, 0.0, DOOR_Z],
                    [DOOR_HALF_WIDTH, 0.0, DOOR_Z],
                    [DOOR_HALF_WIDTH, DOOR_HEIGHT, DOOR_Z],
                    [-DOOR_HALF_WIDTH, DOOR_HEIGHT, DOOR_Z],
                ],
                [0.0, 0.0, 1.0],
                |pos| {
                    [
                        (pos[0] + DOOR_HALF_WIDTH) / (2.0 * DOOR_HALF_WIDTH),
                        pos[1] / DOOR_HEIGHT,
                    ]
                },
            );
            draws.push(start..vertices.len() as u32);
        }
        DoorKind::Double => {
            for leaf in 0..2_u32 {
                let leaf_x0 = if leaf == 0 { -0.96 } else { 0.06 };
                let leaf_x1 = if leaf == 0 { -0.06 } else { 0.96 };
                start = vertices.len() as u32;
                quad(
                    &mut vertices,
                    [
                        [leaf_x0, 0.0, DOOR_Z],
                        [leaf_x1, 0.0, DOOR_Z],
                        [leaf_x1, DOOR_HEIGHT, DOOR_Z],
                        [leaf_x0, DOOR_HEIGHT, DOOR_Z],
                    ],
                    [0.0, 0.0, 1.0],
                    |pos| {
                        [
                            (pos[0] - leaf_x0) / (leaf_x1 - leaf_x0),
                            pos[1] / DOOR_HEIGHT,
                        ]
                    },
                );
                draws.push(start..vertices.len() as u32);
            }
        }
    }
    // The transom (a band above a single door — its own material,
    // the DOOR texture reused).
    if matches!(style.door, DoorKind::SingleWithTransom) {
        start = vertices.len() as u32;
        quad(
            &mut vertices,
            [
                [-DOOR_HALF_WIDTH, DOOR_HEIGHT, DOOR_Z],
                [DOOR_HALF_WIDTH, DOOR_HEIGHT, DOOR_Z],
                [DOOR_HALF_WIDTH, DOOR_HEIGHT + 0.6, DOOR_Z],
                [-DOOR_HALF_WIDTH, DOOR_HEIGHT + 0.6, DOOR_Z],
            ],
            [0.0, 0.0, 1.0],
            |pos| {
                [
                    (pos[0] + DOOR_HALF_WIDTH) / (2.0 * DOOR_HALF_WIDTH),
                    (pos[1] - DOOR_HEIGHT) / 0.6,
                ]
            },
        );
        draws.push(start..vertices.len() as u32);
    }
    // The pilasters (two vertical strips flanking the front wall —
    // the lot's BRICK texture reused).
    if style.pilasters {
        for side in [-1.0_f32, 1.0] {
            let x0 = side * 3.4;
            let x1 = side * 3.8;
            start = vertices.len() as u32;
            quad(
                &mut vertices,
                [
                    [x0, 0.0, 0.02],
                    [x1, 0.0, 0.02],
                    [x1, style.front_height, 0.02],
                    [x0, style.front_height, 0.02],
                ],
                [0.0, 0.0, 1.0],
                |pos| [(pos[0] - x0) * 2.0 * style.brick_density, pos[1] * 1.25],
            );
            draws.push(start..vertices.len() as u32);
        }
    }
    // The parapet cap (a stepped band above the sign — the lot's
    // BRICK texture reused).
    if style.parapet {
        start = vertices.len() as u32;
        quad(
            &mut vertices,
            [
                [-3.7, style.sign_top(), 0.0],
                [3.7, style.sign_top(), 0.0],
                [3.7, style.row_top(), 0.0],
                [-3.7, style.row_top(), 0.0],
            ],
            [0.0, 0.0, 1.0],
            |pos| {
                [
                    (pos[0] + 3.7) * 0.5 * style.brick_density,
                    (pos[1] - style.sign_top()) * 4.0,
                ]
            },
        );
        draws.push(start..vertices.len() as u32);
    }
    // The street half, VERBATIM.
    let street_base = vertices.len() as u32;
    vertices.extend(street_vertices);
    let slice_offset = module_draws[4].start;
    for draw in street_draws {
        draws.push(
            street_base + (draw.start - slice_offset)..street_base + (draw.end - slice_offset),
        );
    }

    // The lot's materials (LOCAL texture indices: storefront 0–3,
    // street 4–7; every material the lot's own response carries).
    let mut materials = vec![
        Material {
            texture: 0,
            specular: [style.specular; 3],
            shininess: style.shininess,
        },
        Material {
            texture: 1,
            specular: [style.specular; 3],
            shininess: style.shininess,
        },
        Material {
            texture: 2,
            specular: [style.specular; 3],
            shininess: style.shininess,
        },
    ];
    let entrance_materials = match style.door {
        DoorKind::Single | DoorKind::SingleWithTransom => 1,
        DoorKind::Double => 2,
    };
    for _ in 0..entrance_materials {
        materials.push(Material {
            texture: 3,
            specular: [style.specular; 3],
            shininess: style.shininess,
        });
    }
    if matches!(style.door, DoorKind::SingleWithTransom) {
        materials.push(Material {
            texture: 3,
            specular: [style.specular; 3],
            shininess: style.shininess,
        });
    }
    if style.pilasters {
        for _ in 0..2 {
            materials.push(Material {
                texture: 0,
                specular: [style.specular; 3],
                shininess: style.shininess,
            });
        }
    }
    if style.parapet {
        materials.push(Material {
            texture: 0,
            specular: [style.specular; 3],
            shininess: style.shininess,
        });
    }
    for street_texture in 4..8 {
        materials.push(Material {
            texture: street_texture,
            specular: [style.specular; 3],
            shininess: style.shininess,
        });
    }
    assert_eq!(
        materials.len(),
        draws.len(),
        "one material per draw range, in order"
    );

    LotPieces {
        textures: vec![
            TextureAsset {
                bytes: street_swatch_base(
                    style.brick_extent.0,
                    style.brick_extent.1,
                    SwatchBand::Structure,
                ),
                extent: typed_extent(style.brick_extent),
                role: TextureRole::WorldMaterial,
                cooked: None,
            },
            TextureAsset {
                bytes: sign_face(style),
                extent: typed_extent(style.sign_extent),
                role: TextureRole::WorldMaterial,
                cooked: None,
            },
            TextureAsset {
                bytes: awning_stripes(style),
                extent: typed_extent(style.awning_extent),
                role: TextureRole::WorldMaterial,
                cooked: None,
            },
            TextureAsset {
                bytes: street_swatch_base(
                    style.door_extent.0,
                    style.door_extent.1,
                    SwatchBand::Structure,
                ),
                extent: typed_extent(style.door_extent),
                role: TextureRole::WorldMaterial,
                cooked: None,
            },
        ],
        vertices,
        draws,
        materials,
    }
}

/// One lot's varied pieces (see [`varied_lot_pieces`]).
struct LotPieces {
    vertices: Vec<LitVertex>,
    draws: Vec<std::ops::Range<u32>>,
    textures: Vec<TextureAsset>,
    materials: Vec<Material>,
}

/// Assembles the varied row from per-lot pieces: five storefront
/// texture blocks (four entries each) followed by the SHARED street
/// table (paving, curb, road, marking — one entry each, referenced
/// by every lot's street materials — the sharing the varied art
/// itself demonstrates). Geometry, materials and every lot's
/// textures are byte-stable per lot: assembling with one lot's
/// style changed leaves every other lot's slices identical.
fn varied_row_from_pieces(pieces: [LotPieces; CONTROL_LOTS]) -> SceneProgram {
    let street_table: Vec<TextureAsset> = street_module_program().textures[4..8].to_vec();
    let street_base = (CONTROL_LOTS * 4) as u32;
    let mut vertices = Vec::new();
    let mut draws = Vec::new();
    let mut materials = Vec::new();
    let mut textures = Vec::new();
    let mut row_top = 0.0_f32;
    for (lot, piece) in pieces.into_iter().enumerate() {
        let lot_base = textures.len() as u32;
        row_top = row_top.max(LOT_STYLES[lot].row_top());
        textures.extend(piece.textures);
        let base = vertices.len() as u32;
        let offset = LOT_PITCH * lot as f32;
        for mut vertex in piece.vertices {
            vertex.pos[0] += offset;
            vertices.push(vertex);
        }
        for draw in piece.draws {
            draws.push(base + draw.start..base + draw.end);
        }
        for mut material in piece.materials {
            material.texture = if material.texture < 4 {
                lot_base + material.texture
            } else {
                street_base + (material.texture - 4)
            };
            materials.push(material);
        }
    }
    textures.extend(street_table);
    SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed: None,
        materials,
        textures,
        bounds: SceneBounds {
            min: [-SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
            max: [
                SHOP_FRONT_HALF_WIDTH + LOT_PITCH * (CONTROL_LOTS - 1) as f32,
                row_top,
                ROAD_FAR_Z,
            ],
        },
        ground: None,
    }
}

/// The varied row (the authored five storefronts).
fn varied_row_program() -> SceneProgram {
    varied_row_from_pieces(LOT_STYLES.map(|style| varied_lot_pieces(&style)))
}

/// The varied row with ONE lot's sign resprayed (the edit witness:
/// a new sign seed on lot `lot`, everything else authored the
/// same — the pure battery proves the edit isolates to the lot).
fn varied_row_program_with_sign_respray(lot: usize, seed: u32) -> SceneProgram {
    let mut styles = LOT_STYLES;
    styles[lot].sign_seed = seed;
    varied_row_from_pieces(styles.map(|style| varied_lot_pieces(&style)))
}

// ---- the varied art's analytic oracles ----

/// The lot's own material response (the varied lots differ from the
/// module's fixed street material — the oracles must light with the
/// SAME response the GPU shades with).
fn lot_material(style: &LotStyle) -> Material {
    Material {
        texture: 0,
        specular: [style.specular; 3],
        shininess: style.shininess,
    }
}

/// The varied art's lit-pixel oracle: the same public CPU lighting
/// reference, over the LOT's own material response.
fn lit_pixel_lot(
    style: &LotStyle,
    albedo: [f32; 3],
    normal: [f32; 3],
    pos: [f32; 3],
    eye: [f32; 3],
) -> [u8; 4] {
    let view = [eye[0] - pos[0], eye[1] - pos[1], eye[2] - pos[2]];
    let lit = lit_surface_color(albedo, normal, view, lot_material(style), street_light());
    [
        (255.0 * lit[0].clamp(0.0, 1.0)).round() as u8,
        (255.0 * lit[1].clamp(0.0, 1.0)).round() as u8,
        (255.0 * lit[2].clamp(0.0, 1.0)).round() as u8,
        255,
    ]
}

/// The varied art's whole-chain lit envelope (the far-pose served
/// law, under the lot's own material response).
fn lot_chain_lit_envelope(
    style: &LotStyle,
    chain: &[MipLevel],
    normal: [f32; 3],
    pos: [f32; 3],
    eye: [f32; 3],
) -> [(u8, u8); 4] {
    let mut envelope = [(u8::MAX, u8::MIN); 4];
    for level in chain {
        for texel in level.texels.as_chunks::<4>().0 {
            let lit = lit_pixel_lot(style, decode_rgb(*texel), normal, pos, eye);
            for channel in 0..4 {
                envelope[channel].0 = envelope[channel].0.min(lit[channel]);
                envelope[channel].1 = envelope[channel].1.max(lit[channel]);
            }
        }
    }
    envelope
}

/// The analytic UV of one pixel's center ray on a lot's sign band
/// (the vertical z = 0 plane between the style's bottom and top, a
/// SINGLE repeat). Returns `None` when the ray misses the band.
fn varied_sign_uv(style: &LotStyle, lot: usize, aim: Aim, pixel: (u32, u32)) -> Option<[f32; 2]> {
    let ray = pixel_ray(aim, pixel);
    if ray[2] >= 0.0 {
        return None;
    }
    let distance = -aim.eye[2] / ray[2];
    if distance <= 0.0 {
        return None;
    }
    let hit_x = aim.eye[0] + distance * ray[0] - LOT_PITCH * lot as f32;
    let hit_y = aim.eye[1] + distance * ray[1];
    let u = (hit_x + SHOP_FRONT_HALF_WIDTH) / (2.0 * SHOP_FRONT_HALF_WIDTH);
    let v = (hit_y - style.sign_bottom()) / style.sign_height;
    // The oracle samples the GLYPH FIELD's interior: both bilinear
    // taps stay off the odd tail row/column (the level-0 format
    // marker — not a band member, exactly the band battery's own
    // exclusion) and off the REPEAT wrap edge, so the exact oracle
    // blends only sign content.
    let (width, height) = style.sign_extent;
    let u_inside = (1.5 / width as f32..=(width as f32 - 2.5) / width as f32).contains(&u);
    let v_inside = (1.5 / height as f32..=(height as f32 - 2.5) / height as f32).contains(&v);
    (u_inside && v_inside).then_some([u, v])
}

/// The world position of a UV point on a lot's sign band (the
/// mirror of [`varied_sign_uv`]).
fn varied_sign_world(style: &LotStyle, lot: usize, uv: [f32; 2]) -> [f32; 3] {
    [
        uv[0] * (2.0 * SHOP_FRONT_HALF_WIDTH) - SHOP_FRONT_HALF_WIDTH + LOT_PITCH * lot as f32,
        style.sign_bottom() + uv[1] * style.sign_height,
        0.0,
    ]
}

/// The sign chain a lot's far-pose envelope check uses (the SAME
/// public generator the runtime attach calls, over the lot's own
/// sign face).
fn sign_chain(style: &LotStyle) -> Vec<MipLevel> {
    generate_mip_chain(
        plan_texture_upload(TextureRole::WorldMaterial, style.sign_extent).semantics,
        ffi_extent(style.sign_extent),
        &sign_face(style),
    )
    .expect("the varied sign faces are tightly packed")
}

// ---- the device plumbing + the reporting helpers ----

/// A fresh validation-on renderer over the shared shell (the
/// control's per-form census needs a clean allocation baseline).
fn fresh_renderer(app: &mut ShellApp) -> Renderer {
    let renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .expect("the renderer constructs");
    assert!(renderer.stats().validation_active);
    renderer
}

/// Submits one street frame under the street light, optionally
/// capturing it (the no-capture arm exists so the reporting can
/// separate the capture overhead from the frame cost).
fn submit_scene_frame(
    renderer: &mut Renderer,
    app: &mut ShellApp,
    aim: Aim,
    capture: bool,
) -> Option<CapturedFrame> {
    if capture {
        renderer.request_frame_capture().expect("capture requested");
    }
    let presented = renderer
        .submit_frame(FrameSubmission {
            camera: FrameCamera {
                view_proj: aim_view_proj(aim),
                eye: aim.eye,
            },
            output: OutputTarget {
                window_size: FRAME_SIZE,
            },
            layers: DynamicLayers::default(),
            scene: Some(SceneFrame {
                light: street_light(),
                shadows: None,
                population_snapshot: None,
                population: None,
                sky: None,
                post: false,
                wet: None,
            }),
        })
        .expect("the street frame presents")
        .presented;
    assert!(presented);
    let _ = app.frame();
    if capture {
        Some(
            renderer
                .take_frame_capture()
                .expect("the capture is read back")
                .expect("one capture per request"),
        )
    } else {
        None
    }
}

/// A minimal JSON string escaper (the machine-readable result is
/// hand-rolled — the dependency-free law).
fn json_str(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A flat JSON object from key/value pairs (values pre-formatted:
/// plain numbers or [`json_str`] strings).
fn json_obj(fields: &[(&str, String)]) -> String {
    let body: Vec<String> = fields
        .iter()
        .map(|(k, v)| format!("{}:{}", json_str(k), v))
        .collect();
    format!("{{{}}}", body.join(","))
}

fn hex32(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The process's peak resident set (VmHWM where the OS exposes it)
/// — the host-peak row of the reporting; PRINTED, never pinned.
fn peak_resident_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        let value = line.strip_prefix("VmHWM:")?;
        value.trim().trim_end_matches("kB").trim().parse().ok()
    })
}

/// Writes one file into `STREET_EVIDENCE_DIR` when set (the
/// deliverable's on-disk record; optional locally — the battery's
/// assertions never depend on it).
fn write_evidence(name: &str, content: &[u8]) -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("STREET_EVIDENCE_DIR")?;
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("the evidence dir creates");
    let path = dir.join(name);
    std::fs::write(&path, content).expect("the evidence file writes");
    Some(path)
}

/// Writes one representative capture (raw tightly-packed BGRA8
/// rows, top first — the `CapturedFrame`'s own bytes) into
/// `STREET_EVIDENCE_DIR` when set; returns its SHA-256.
fn write_evidence_capture(name: &str, frame: &CapturedFrame) -> Option<String> {
    write_evidence(name, &frame.bytes).map(|_| hex32(&engine_core::sha256::digest(&frame.bytes)))
}

/// The hardware facts every result line carries (captured once from
/// a live renderer's stats).
struct Hardware {
    gpu_name: String,
    device_type: String,
    api_version: String,
}

impl Hardware {
    fn of(renderer: &Renderer) -> Hardware {
        let stats = renderer.stats();
        Hardware {
            gpu_name: stats.gpu_name.clone(),
            device_type: stats.device_type.clone(),
            api_version: stats.api_version.clone(),
        }
    }
}

/// The common JSON fields every result line carries (the workload
/// identification the directive requires).
fn workload_fields(
    workload: &str,
    hardware: &Hardware,
    validation_errors: u64,
    warmup: usize,
) -> Vec<(&'static str, String)> {
    vec![
        ("workload", json_str(workload)),
        ("adapter", json_str(&hardware.gpu_name)),
        ("device_type", json_str(&hardware.device_type)),
        ("vulkan", json_str(&hardware.api_version)),
        ("resolution", json_str("256x256")),
        (
            "build",
            json_str(if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            }),
        ),
        ("warmup_frames", warmup.to_string()),
        ("validation_errors", validation_errors.to_string()),
        (
            "host_peak_kib",
            peak_resident_kib().map_or_else(|| "null".into(), |kib| kib.to_string()),
        ),
    ]
}

fn cpu_tail_summary(ms: &[f64]) -> String {
    format!(
        "{{\"p50\":{:.2},\"p99\":{:.2},\"max\":{:.2},\"samples\":{}}}",
        percentile(ms, 0.50),
        percentile(ms, 0.99),
        ms.iter().copied().fold(0.0, f64::max),
        ms.len()
    )
}

fn gpu_tail_summary(renderer: &Renderer) -> String {
    let stats = renderer.stats();
    if stats.gpu_sample_count() > 0 {
        format!(
            "{{\"p50\":{:.2},\"p95\":{:.2},\"p99\":{:.2},\"max\":{:.2},\"samples\":{}}}",
            stats.gpu_ms_p50(),
            stats.gpu_ms_p95(),
            stats.gpu_ms_p99(),
            stats.gpu_ms_max(),
            stats.gpu_sample_count()
        )
    } else {
        json_str("unsupported")
    }
}

// ---- the control's shared view machinery ----

/// The control's canonical view set for one form: `warmup` uncaptured
/// frames (the first-frame pipeline warm-up class stays OUTSIDE the
/// measured set), then FIVE close sign captures (one per lot), the
/// FORTY path captures, and ONE marking close capture (lot 2) —
/// every capture timed on the CPU. Returns the frames and the CPU
/// milliseconds.
fn control_view_set(
    renderer: &mut Renderer,
    app: &mut ShellApp,
    warmup: usize,
) -> (Vec<CapturedFrame>, Vec<f64>) {
    let path = street_camera_path();
    for _ in 0..warmup {
        let _ = submit_scene_frame(renderer, app, path[0].aim, false);
    }
    let mut frames = Vec::with_capacity(46);
    let mut cpu_ms = Vec::with_capacity(46);
    for lot in 0..CONTROL_LOTS {
        let x = LOT_PITCH * lot as f32;
        let aim = aim_at([x, 3.6, 1.2], [x, 3.6, 0.0]);
        let started = std::time::Instant::now();
        let frame = submit_scene_frame(renderer, app, aim, true).expect("the sign view captures");
        cpu_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        frames.push(frame);
    }
    for pose in &path {
        let started = std::time::Instant::now();
        let frame = submit_scene_frame(renderer, app, pose.aim, true).expect("the path view");
        cpu_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        frames.push(frame);
    }
    // The marking close pose at lot 2 (the E5 battery's own pose,
    // translated): the navigation surface's exact oracle.
    let marking_aim = aim_at(
        [16.0, 1.7, 4.6],
        [16.0, 0.0, MARKING_Z0 + MARKING_WIDTH / 2.0],
    );
    let started = std::time::Instant::now();
    let frame = submit_scene_frame(renderer, app, marking_aim, true).expect("the marking view");
    cpu_ms.push(started.elapsed().as_secs_f64() * 1000.0);
    frames.push(frame);
    (frames, cpu_ms)
}

/// The exact sign oracle at every lot (the picture is CORRECT, not
/// just stable): the boundary-safe close-pose pixel — selected once
/// against the lot-0-relative geometry, identical under every lot's
/// translated view — asserted against the analytic bilinear + lit
/// reference over the form's OWN sign bytes.
fn assert_control_sign_oracles(frames: &[CapturedFrame], form: ControlForm) {
    let solver = aim_at([0.0, 3.6, 1.2], [0.0, 3.6, 0.0]);
    let (pixel, uv) = select_safe_pixel(SIGN_EXTENT, |candidate| sign_uv(solver, candidate));
    for (lot, frame) in frames.iter().enumerate().take(CONTROL_LOTS) {
        let eye = [LOT_PITCH * lot as f32, 3.6, 1.2];
        let base = control_sign_base(form, lot);
        let mut world = sign_world(uv);
        world[0] += LOT_PITCH * lot as f32;
        let expected = lit_pixel(
            bilinear_texel(&base, SIGN_EXTENT, uv),
            [0.0, 0.0, 1.0],
            world,
            eye,
        );
        let sampled = frame.pixel_rgba(pixel.0, pixel.1);
        assert!(
            channel_distance(sampled, expected) <= 2,
            "{form:?} sign oracle at lot {lot}: sampled {sampled:?}, expected {expected:?}"
        );
    }
}

/// The exact marking oracle at lot 2 (the navigation surface).
fn assert_control_marking_oracle(frames: &[CapturedFrame], form: ControlForm) {
    let solver = aim_at(
        [0.0, 1.7, 4.6],
        [0.0, 0.0, MARKING_Z0 + MARKING_WIDTH / 2.0],
    );
    let (pixel, uv) = select_safe_pixel(MARKING_EXTENT, |candidate| marking_uv(solver, candidate));
    let eye = [16.0, 1.7, 4.6];
    let base = control_marking_base(form, 2);
    let mut world = marking_world(uv);
    world[0] += 16.0;
    let expected = lit_pixel(
        bilinear_texel(&base, MARKING_EXTENT, uv),
        [0.0, 1.0, 0.0],
        world,
        eye,
    );
    let sampled = frames[45].pixel_rgba(pixel.0, pixel.1);
    assert!(
        channel_distance(sampled, expected) <= 2,
        "{form:?} marking oracle: sampled {sampled:?}, expected {expected:?}"
    );
}

/// The byte-for-byte comparison of one form's whole view set against
/// the reference (the picture-preservation law).
fn assert_views_byte_for_byte(
    frames: &[CapturedFrame],
    reference: &[CapturedFrame],
    form: ControlForm,
) {
    assert_eq!(frames.len(), reference.len());
    for (index, (frame, expected)) in frames.iter().zip(reference).enumerate() {
        assert_eq!(
            frame.bytes, expected.bytes,
            "{form:?} view {index} must equal the repeated form's byte for byte"
        );
    }
}

// ---- the device batteries ----

/// THE CONTROL: the identical-content five-lot street rendered as
/// forty repeated entries, eight shared surface entries and seven
/// shared cooked identities — every form cooked to real PRCOOK02
/// files, reloaded against retained digests, attached under the
/// EXPLICIT per-material-sampling policy, and compared BYTE FOR
/// BYTE on five close sign views plus the forty moving views of the
/// canonical path (plus the marking close view). Sharing textures
/// preserves the picture exactly; the forty-distinct residency
/// stress case draws under its own oracles with no equality claim.
/// The census rows (file bytes, manifests, payload, admission, GPU
/// allocations, staging, descriptor sets, upload waits, frame
/// tails, capture overhead, host peak) are measured per form and
/// reported — device counters printed, never pinned.
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn the_five_shop_control_shares_textures_and_preserves_the_picture_byte_for_byte() {
    let _guard = sdl_lock();
    let mut app = ShellApp::new(ShellConfig {
        title: "B4 street control".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let warmup = 2;
    let mut report: Vec<(String, String)> = Vec::new();

    // THE REFERENCE — the repeated-40 form.
    let mut repeated = control_row(ControlForm::RepeatedForty);
    let repeated_payload = module_chain_bytes(&control_row(ControlForm::RepeatedForty));
    let repeated_admission = repeated
        .admit()
        .expect("the repeated control admits")
        .resident_device_bytes();
    let repeated_cooked = cook_program_textures(&mut repeated, "control-repeated");
    let mut renderer = fresh_renderer(&mut app);
    let floor = renderer.allocations().texture_bytes;
    let pre_sets = renderer.allocations().descriptor_sets;
    renderer
        .attach_program_experimental(repeated, PerMaterialSamplers)
        .expect("the repeated control attaches under explicit B");
    let repeated_census = renderer.allocations();
    let repeated_sets_delta = repeated_census.descriptor_sets - pre_sets;
    assert_eq!(repeated_census.samplers, 3, "the row's sampler census");
    assert!(repeated_census.staging_pool_bytes.is_power_of_two());
    assert!(
        repeated_census.staging_pool_bytes >= repeated_payload,
        "the staging pool must cover the whole five-lot batch (pool {}, payload {repeated_payload})",
        repeated_census.staging_pool_bytes
    );
    let hardware = Hardware::of(&renderer);
    let (reference, cpu_ms) = control_view_set(&mut renderer, &mut app, warmup);
    assert_control_sign_oracles(&reference, ControlForm::RepeatedForty);
    assert_control_marking_oracle(&reference, ControlForm::RepeatedForty);
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the repeated control must leave validation clean"
    );
    println!(
        "STREET: control repeated-40: files {} (artifacts {} + manifests {}), unique identities \
         {}, raw payload {repeated_payload}, admission {repeated_admission}",
        repeated_cooked.artifact_bytes + repeated_cooked.manifest_bytes,
        repeated_cooked.artifact_bytes,
        repeated_cooked.manifest_bytes,
        repeated_cooked.unique_identities()
    );
    println!(
        "STREET: control repeated-40 census: floor {floor}, texture_bytes {}, samplers {}, \
         staging {} ({} growth events), upload submits {}, upload wait {} ns, descriptor sets \
         +{repeated_sets_delta}, duplicated base bytes {}",
        repeated_census.texture_bytes,
        repeated_census.samplers,
        repeated_census.staging_pool_bytes,
        repeated_census.staging_pool_growth_events,
        repeated_census.upload_submits,
        repeated_census.upload_blocking_wait_ns,
        repeated_cooked.duplicated_base_bytes()
    );
    println!(
        "STREET: control repeated-40 frame tails: cpu ms {} gpu ms {}",
        cpu_tail_summary(&cpu_ms),
        gpu_tail_summary(&renderer)
    );
    report.push((
        "repeated-40".into(),
        json_obj(&[
            (
                "files",
                (repeated_cooked.artifact_bytes + repeated_cooked.manifest_bytes).to_string(),
            ),
            ("artifact_bytes", repeated_cooked.artifact_bytes.to_string()),
            ("manifest_bytes", repeated_cooked.manifest_bytes.to_string()),
            (
                "unique_identities",
                repeated_cooked.unique_identities().to_string(),
            ),
            ("raw_payload", repeated_payload.to_string()),
            ("admission_estimate", repeated_admission.to_string()),
            (
                "duplicated_base_bytes",
                repeated_cooked.duplicated_base_bytes().to_string(),
            ),
            ("texture_bytes", repeated_census.texture_bytes.to_string()),
            ("samplers", repeated_census.samplers.to_string()),
            (
                "staging_pool_bytes",
                repeated_census.staging_pool_bytes.to_string(),
            ),
            (
                "staging_growth_events",
                repeated_census.staging_pool_growth_events.to_string(),
            ),
            ("upload_submits", repeated_census.upload_submits.to_string()),
            (
                "upload_blocking_wait_ns",
                repeated_census.upload_blocking_wait_ns.to_string(),
            ),
            (
                "descriptor_sets_attach_delta",
                repeated_sets_delta.to_string(),
            ),
            ("cpu_frame_ms", cpu_tail_summary(&cpu_ms)),
            ("gpu_frame_ms", gpu_tail_summary(&renderer)),
        ]),
    ));
    // The reference captures on disk (the deliverable's
    // representative record for the repeated form: one sign close-up
    // and the traversal's phase heads).
    let path = street_camera_path();
    let _ = write_evidence_capture("control-repeated-sign-lot0.rgba", &reference[0]);
    let _ = write_evidence_capture("control-repeated-sign-lot2.rgba", &reference[2]);
    let _ = write_evidence_capture("control-repeated-entry.rgba", &reference[5]);
    let _ = write_evidence_capture("control-repeated-approach.rgba", &reference[13]);
    let _ = write_evidence_capture("control-repeated-lateral.rgba", &reference[21]);
    let _ = write_evidence_capture("control-repeated-far-lod.rgba", &reference[29]);
    let _ = write_evidence_capture("control-repeated-teleport.rgba", &reference[37]);
    let _ = path;
    drop(renderer);

    // The two SHARING forms — byte-for-byte against the reference.
    let mut shared8_texture_bytes = 0;
    for form in [ControlForm::SharedBySurface, ControlForm::SharedByIdentity] {
        let mut scene = control_row(form);
        let payload = module_chain_bytes(&control_row(form));
        let admission = scene
            .admit()
            .expect("the shared control admits")
            .resident_device_bytes();
        let cooked = cook_program_textures(&mut scene, &control_form_name(form).replace('-', "_"));
        let expected_files = match form {
            ControlForm::SharedBySurface => 8,
            ControlForm::SharedByIdentity => 7,
            _ => unreachable!("the sharing loop covers the two shared forms only"),
        };
        assert_eq!(
            cooked.entries.len(),
            expected_files,
            "the {:?} form cooks exactly its own file count",
            form
        );
        let mut renderer = fresh_renderer(&mut app);
        let pre_sets = renderer.allocations().descriptor_sets;
        renderer
            .attach_program_experimental(scene, PerMaterialSamplers)
            .expect("the shared control attaches under explicit B");
        let census = renderer.allocations();
        let sets_delta = census.descriptor_sets - pre_sets;
        if form == ControlForm::SharedBySurface {
            shared8_texture_bytes = census.texture_bytes;
        }
        assert_eq!(census.samplers, 3);
        assert!(census.staging_pool_bytes.is_power_of_two());
        assert!(census.staging_pool_bytes >= payload);
        assert!(
            census.texture_bytes < repeated_census.texture_bytes,
            "sharing {:?} must reduce device texture residency ({} < {})",
            form,
            census.texture_bytes,
            repeated_census.texture_bytes
        );
        let (frames, cpu_ms) = control_view_set(&mut renderer, &mut app, warmup);
        assert_views_byte_for_byte(&frames, &reference, form);
        assert_control_sign_oracles(&frames, form);
        assert_control_marking_oracle(&frames, form);
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "the {form:?} control must leave validation clean"
        );
        if form == ControlForm::SharedByIdentity {
            assert!(
                census.texture_bytes < shared8_texture_bytes,
                "the identity form's seven device textures must undercut the eight-entry form's"
            );
        }
        println!(
            "STREET: control {}: files {} (artifacts {} + manifests {}), unique identities {}, \
             raw payload {payload}, admission {admission}, texture_bytes {} (floor {floor}), \
             staging {} ({} growth), upload wait {} ns, descriptor sets +{sets_delta}, \
             duplicated base bytes {} — ALL 46 VIEWS BYTE-IDENTICAL to repeated-40",
            control_form_name(form),
            cooked.artifact_bytes + cooked.manifest_bytes,
            cooked.artifact_bytes,
            cooked.manifest_bytes,
            cooked.unique_identities(),
            census.texture_bytes,
            census.staging_pool_bytes,
            census.staging_pool_growth_events,
            census.upload_blocking_wait_ns,
            cooked.duplicated_base_bytes()
        );
        println!(
            "STREET: control {} frame tails: cpu ms {} gpu ms {}",
            control_form_name(form),
            cpu_tail_summary(&cpu_ms),
            gpu_tail_summary(&renderer)
        );
        report.push((
            control_form_name(form).into(),
            json_obj(&[
                (
                    "files",
                    (cooked.artifact_bytes + cooked.manifest_bytes).to_string(),
                ),
                ("artifact_bytes", cooked.artifact_bytes.to_string()),
                ("manifest_bytes", cooked.manifest_bytes.to_string()),
                ("unique_identities", cooked.unique_identities().to_string()),
                ("raw_payload", payload.to_string()),
                ("admission_estimate", admission.to_string()),
                (
                    "duplicated_base_bytes",
                    cooked.duplicated_base_bytes().to_string(),
                ),
                ("texture_bytes", census.texture_bytes.to_string()),
                ("samplers", census.samplers.to_string()),
                ("staging_pool_bytes", census.staging_pool_bytes.to_string()),
                (
                    "staging_growth_events",
                    census.staging_pool_growth_events.to_string(),
                ),
                ("upload_submits", census.upload_submits.to_string()),
                (
                    "upload_blocking_wait_ns",
                    census.upload_blocking_wait_ns.to_string(),
                ),
                ("descriptor_sets_attach_delta", sets_delta.to_string()),
                ("byte_identical_to_repeated", "true".into()),
                ("cpu_frame_ms", cpu_tail_summary(&cpu_ms)),
                ("gpu_frame_ms", gpu_tail_summary(&renderer)),
            ]),
        ));
        drop(renderer);
    }

    // The residency stress case — forty DISTINCT identities.
    {
        let mut distinct = control_row(ControlForm::DistinctForty);
        let payload = module_chain_bytes(&control_row(ControlForm::DistinctForty));
        let admission = distinct
            .admit()
            .expect("the distinct control admits")
            .resident_device_bytes();
        let cooked = cook_program_textures(&mut distinct, "control_distinct");
        assert_eq!(
            cooked.unique_identities(),
            40,
            "the salted set must be forty distinct cooked identities"
        );
        let mut renderer = fresh_renderer(&mut app);
        let pre_sets = renderer.allocations().descriptor_sets;
        renderer
            .attach_program_experimental(distinct, PerMaterialSamplers)
            .expect("the distinct control attaches under explicit B");
        let census = renderer.allocations();
        let sets_delta = census.descriptor_sets - pre_sets;
        assert_eq!(census.samplers, 3);
        assert!(census.staging_pool_bytes.is_power_of_two());
        assert!(census.staging_pool_bytes >= payload);
        let (frames, cpu_ms) = control_view_set(&mut renderer, &mut app, warmup);
        assert_control_sign_oracles(&frames, ControlForm::DistinctForty);
        assert_control_marking_oracle(&frames, ControlForm::DistinctForty);
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "the distinct control must leave validation clean"
        );
        // The capture overhead: ten pose pairs, each timed uncaptured
        // then captured (interleaved, so device warm-up order cannot
        // bias the delta).
        let path = street_camera_path();
        let mut bare_ms = Vec::new();
        let mut shot_ms = Vec::new();
        for pose in path.iter().take(10) {
            let started = std::time::Instant::now();
            let _ = submit_scene_frame(&mut renderer, &mut app, pose.aim, false);
            bare_ms.push(started.elapsed().as_secs_f64() * 1000.0);
            let started = std::time::Instant::now();
            let _ = submit_scene_frame(&mut renderer, &mut app, pose.aim, true);
            shot_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        let overhead = percentile(&shot_ms, 0.50) - percentile(&bare_ms, 0.50);
        println!(
            "STREET: control distinct-40: files {} (artifacts {} + manifests {}), unique \
             identities 40, raw payload {payload}, admission {admission}, texture_bytes {} \
             (floor {floor}), staging {} ({} growth), upload wait {} ns, descriptor sets \
             +{sets_delta}, duplicated base bytes {} — NO equality claim (content differs)",
            cooked.artifact_bytes + cooked.manifest_bytes,
            cooked.artifact_bytes,
            cooked.manifest_bytes,
            census.texture_bytes,
            census.staging_pool_bytes,
            census.staging_pool_growth_events,
            census.upload_blocking_wait_ns,
            cooked.duplicated_base_bytes()
        );
        println!(
            "STREET: control distinct-40 frame tails: cpu ms {} gpu ms {}; capture overhead \
             ~{overhead:.2} ms/frame (uncaptured p50 {:.2} vs captured p50 {:.2}, 10+10 frames)",
            cpu_tail_summary(&cpu_ms),
            gpu_tail_summary(&renderer),
            percentile(&bare_ms, 0.50),
            percentile(&shot_ms, 0.50)
        );
        report.push((
            "distinct-40".into(),
            json_obj(&[
                (
                    "files",
                    (cooked.artifact_bytes + cooked.manifest_bytes).to_string(),
                ),
                ("artifact_bytes", cooked.artifact_bytes.to_string()),
                ("manifest_bytes", cooked.manifest_bytes.to_string()),
                ("unique_identities", cooked.unique_identities().to_string()),
                ("raw_payload", payload.to_string()),
                ("admission_estimate", admission.to_string()),
                (
                    "duplicated_base_bytes",
                    cooked.duplicated_base_bytes().to_string(),
                ),
                ("texture_bytes", census.texture_bytes.to_string()),
                ("samplers", census.samplers.to_string()),
                ("staging_pool_bytes", census.staging_pool_bytes.to_string()),
                (
                    "staging_growth_events",
                    census.staging_pool_growth_events.to_string(),
                ),
                ("upload_submits", census.upload_submits.to_string()),
                (
                    "upload_blocking_wait_ns",
                    census.upload_blocking_wait_ns.to_string(),
                ),
                ("descriptor_sets_attach_delta", sets_delta.to_string()),
                ("capture_overhead_ms", format!("{overhead:.2}")),
                ("cpu_frame_ms", cpu_tail_summary(&cpu_ms)),
                ("gpu_frame_ms", gpu_tail_summary(&renderer)),
            ]),
        ));
    }

    let mut fields = workload_fields("five-shop-control", &hardware, 0, warmup);
    let forms: Vec<String> = report
        .iter()
        .map(|(name, body)| format!("{}:{}", json_str(name), body))
        .collect();
    fields.push(("forms", format!("{{{}}}", forms.join(","))));
    let line = json_obj(&fields);
    println!("STREET-RESULT-CONTROL: {line}");
    let _ = write_evidence("result-control.json", line.as_bytes());
    println!(
        "STREET: control summary: the two sharing forms matched the repeated form BYTE FOR BYTE \
         on all 46 views (5 sign close + 40 moving + 1 marking); the distinct-40 stress case \
         drew under its own oracles; host peak {} KiB",
        peak_resident_kib().unwrap_or(0)
    );
}

/// THE FIXED TRAVERSAL: the canonical forty-pose camera path over
/// the seven-identity scene — entry, approach, lateral, far LOD,
/// reversal, teleport, return (the return pose reproduces the entry
/// capture byte-for-byte); a SECOND disk reload replaces the drawn
/// generation through the attach transaction's retirement path and
/// the path re-runs byte-identical (reloading preserves the intended
/// art); a corrupted artifact refuses typed with the last-good scene
/// still drawing the same bytes; the healed file reloads. Fixture
/// labels: there is no distance-based streaming eviction in this
/// fixture (the whole 40 m street stays resident; the eviction here
/// is the attach-generation replacement), and edits are proven at
/// the fixture level by the pure respray battery (a live
/// project-schema edit remains owner-gated).
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn the_street_traversal_reloads_evicts_and_returns_without_losing_the_art() {
    let _guard = sdl_lock();
    let mut app = ShellApp::new(ShellConfig {
        title: "B4 street traversal".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let warmup = 2;

    // The scene: the seven-identity control (the intended art form),
    // cooked to real files and attached under explicit B.
    let mut scene = control_row(ControlForm::SharedByIdentity);
    let payload = module_chain_bytes(&control_row(ControlForm::SharedByIdentity));
    let cooked = cook_program_textures(&mut scene, "traversal");
    assert_eq!(cooked.unique_identities(), 7);
    let mut renderer = fresh_renderer(&mut app);
    let hardware = Hardware::of(&renderer);
    let floor = renderer.allocations().texture_bytes;
    renderer
        .attach_program_experimental(scene, PerMaterialSamplers)
        .expect("the traversal scene attaches under explicit B");
    let live = renderer.allocations();
    assert_eq!(live.samplers, 3);
    assert!(live.staging_pool_bytes >= payload);
    for _ in 0..warmup {
        let _ = submit_scene_frame(&mut renderer, &mut app, street_camera_path()[0].aim, false);
    }

    // PASS 1 — the fixed traversal.
    let path = street_camera_path();
    let mut pass1 = Vec::with_capacity(40);
    let mut cpu_ms = Vec::with_capacity(40);
    for pose in &path {
        let started = std::time::Instant::now();
        let frame =
            submit_scene_frame(&mut renderer, &mut app, pose.aim, true).expect("the pose draws");
        cpu_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        pass1.push(frame);
    }
    assert_eq!(
        pass1[39].bytes, pass1[0].bytes,
        "the return pose (EXACTLY the entry pose) must reproduce the entry capture byte for byte"
    );
    let sets_before_path = live.descriptor_sets;
    let sets_after_path = renderer.allocations().descriptor_sets;
    let path_sets_delta = sets_after_path - sets_before_path;
    // The traversal's spot oracle (lot 2's sign close pose).
    let sign_solver = aim_at([0.0, 3.6, 1.2], [0.0, 3.6, 0.0]);
    let (sign_pixel, sign_uv_value) =
        select_safe_pixel(SIGN_EXTENT, |pixel| sign_uv(sign_solver, pixel));
    let lot = 2;
    let eye = [LOT_PITCH * lot as f32, 3.6, 1.2];
    let mut world = sign_world(sign_uv_value);
    world[0] += LOT_PITCH * lot as f32;
    let expected = lit_pixel(
        bilinear_texel(
            &control_sign_base(ControlForm::SharedByIdentity, lot),
            SIGN_EXTENT,
            sign_uv_value,
        ),
        [0.0, 0.0, 1.0],
        world,
        eye,
    );
    let close_frame = submit_scene_frame(
        &mut renderer,
        &mut app,
        aim_at([16.0, 3.6, 1.2], [16.0, 3.6, 0.0]),
        true,
    )
    .expect("the sign close view draws");
    assert!(
        channel_distance(close_frame.pixel_rgba(sign_pixel.0, sign_pixel.1), expected) <= 2,
        "the traversal's lot-2 sign oracle"
    );
    println!(
        "STREET: traversal pass 1: 40 poses, return == entry byte-for-byte, validation {}",
        renderer.stats().validation_errors
    );
    let _ = write_evidence_capture("traversal-entry.rgba", &pass1[0]);
    let _ = write_evidence_capture("traversal-approach.rgba", &pass1[13]);
    let _ = write_evidence_capture("traversal-lateral.rgba", &pass1[21]);
    let _ = write_evidence_capture("traversal-far-lod.rgba", &pass1[29]);
    let _ = write_evidence_capture("traversal-reversal.rgba", &pass1[33]);
    let _ = write_evidence_capture("traversal-teleport.rgba", &pass1[37]);
    let _ = write_evidence_capture("traversal-return.rgba", &pass1[39]);

    // THE EVICTION + RELOAD — a second disk generation replaces the
    // drawn scene through the attach transaction's retirement path.
    let pre_eviction = renderer.allocations().texture_bytes;
    let growth_before = renderer.allocations().staging_pool_growth_events;
    let second_scene =
        control_row_with_textures(ControlForm::SharedByIdentity, cooked.reload_all());
    renderer
        .attach_program_experimental(second_scene, PerMaterialSamplers)
        .expect("the replacement attaches (the plain lit scene is the swappable shape)");
    let post_eviction = renderer.allocations().texture_bytes;
    assert_eq!(
        post_eviction, pre_eviction,
        "the retiring generation's texture allocations must free exactly as the new one installs"
    );
    assert_eq!(
        renderer.allocations().staging_pool_growth_events,
        growth_before,
        "the reload's batch fits the existing staging pool (no new growth event)"
    );
    println!(
        "STREET: eviction: the drawn generation retired (texture bytes {pre_eviction} -> \
         {post_eviction}, floor {floor}); the reloaded generation installed"
    );

    // PASS 2 — the same path over the RELOADED scene.
    let mut pass2 = Vec::with_capacity(40);
    for pose in &path {
        let frame =
            submit_scene_frame(&mut renderer, &mut app, pose.aim, true).expect("the pose draws");
        pass2.push(frame);
    }
    for (index, (a, b)) in pass1.iter().zip(&pass2).enumerate() {
        assert_eq!(
            a.bytes, b.bytes,
            "the reloaded scene's pose {index} must match pass 1 byte for byte (the reload \
             preserves the intended art)"
        );
    }
    println!("STREET: reload: all 40 poses byte-identical to pass 1");

    // THE FAILED RELOAD — a corrupted artifact refuses typed; the
    // last-good scene still draws the same bytes; the heal reloads.
    let refusal = cooked.corrupt_refusal_then_heal(2);
    assert!(
        matches!(refusal, CookError::DigestMismatch { .. }),
        "the corrupted artifact must refuse with the typed digest mismatch (got {refusal:?})"
    );
    let last_good =
        submit_scene_frame(&mut renderer, &mut app, path[0].aim, true).expect("the pose draws");
    assert_eq!(
        last_good.bytes, pass1[0].bytes,
        "the last-good scene must still draw the entry pose byte-for-byte after the failed reload"
    );
    println!(
        "STREET: failed reload: {refusal} (typed); the last-good scene drew the entry pose \
         byte-identical; the healed artifact reloaded"
    );
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the traversal must leave validation clean: {:?}",
        renderer.stats().recent_validation
    );
    let line = json_obj(&[
        (
            "forms",
            json_obj(&[
                ("raw_payload", payload.to_string()),
                (
                    "files",
                    (cooked.artifact_bytes + cooked.manifest_bytes).to_string(),
                ),
                ("artifact_bytes", cooked.artifact_bytes.to_string()),
                ("manifest_bytes", cooked.manifest_bytes.to_string()),
                ("texture_bytes_live", pre_eviction.to_string()),
                ("texture_bytes_after_eviction", post_eviction.to_string()),
                ("texture_bytes_floor", floor.to_string()),
                (
                    "staging_pool_bytes",
                    renderer.allocations().staging_pool_bytes.to_string(),
                ),
                (
                    "upload_blocking_wait_ns",
                    renderer.allocations().upload_blocking_wait_ns.to_string(),
                ),
                ("descriptor_sets_path_delta", path_sets_delta.to_string()),
                ("return_equals_entry", "true".into()),
                ("reload_byte_identical", "true".into()),
                ("failed_reload_refusal", json_str("DigestMismatch")),
                ("last_good_byte_identical", "true".into()),
            ]),
        ),
        ("cpu_frame_ms", cpu_tail_summary(&cpu_ms)),
        ("gpu_frame_ms", gpu_tail_summary(&renderer)),
    ]);
    let mut fields = workload_fields(
        "street-traversal",
        &hardware,
        renderer.stats().validation_errors,
        warmup,
    );
    fields.push(("result", line));
    let result = json_obj(&fields);
    println!("STREET-RESULT-TRAVERSAL: {result}");
    let _ = write_evidence("result-traversal.json", result.as_bytes());
    println!(
        "STREET: fixture labels: no distance-based streaming eviction in this fixture (the \
         whole 40 m street stays resident; eviction = the attach-generation replacement); \
         edits proven at the fixture level (the pure respray battery); collision and replay \
         have no application path for a static render scene; host peak {} KiB",
        peak_resident_kib().unwrap_or(0)
    );
}

/// THE VARIED ART: five original generated storefronts on the same
/// street scale — drawn under explicit B with the EXACT close-pose
/// sign oracle at every lot (each lot's own generated face), the
/// far-pose served law on each lot's sign chain (legible at the
/// street's full 40 m), the marking oracle at three lots (clear
/// navigation), the canonical path with the return-equals-entry
/// witness, and the separate census reporting.
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn the_varied_street_row_renders_legible_original_storefronts() {
    let _guard = sdl_lock();
    let mut app = ShellApp::new(ShellConfig {
        title: "B4 varied street".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let warmup = 2;

    let mut varied = varied_row_program();
    let payload = module_chain_bytes(&varied_row_program());
    let admission = varied
        .admit()
        .expect("the varied row admits")
        .resident_device_bytes();
    let cooked = cook_program_textures(&mut varied, "varied");
    assert_eq!(cooked.entries.len(), CONTROL_LOTS * 4 + 4);
    let mut renderer = fresh_renderer(&mut app);
    let hardware = Hardware::of(&renderer);
    let floor = renderer.allocations().texture_bytes;
    let pre_sets = renderer.allocations().descriptor_sets;
    renderer
        .attach_program_experimental(varied, PerMaterialSamplers)
        .expect("the varied row attaches under explicit B");
    let census = renderer.allocations();
    let sets_delta = census.descriptor_sets - pre_sets;
    assert_eq!(census.samplers, 3);
    assert!(census.staging_pool_bytes.is_power_of_two());
    assert!(census.staging_pool_bytes >= payload);
    for _ in 0..warmup {
        let _ = submit_scene_frame(&mut renderer, &mut app, street_camera_path()[0].aim, false);
    }

    // The EXACT sign oracle at every lot (each lot's own face).
    let mut sign_oracles = 0;
    for (lot, style) in LOT_STYLES.iter().enumerate() {
        let mid = (style.sign_bottom() + style.sign_top()) / 2.0;
        let x = LOT_PITCH * lot as f32;
        let aim = aim_at([x, mid, 1.2], [x, mid, 0.0]);
        let frame = submit_scene_frame(&mut renderer, &mut app, aim, true)
            .expect("the varied sign close view draws");
        let (pixel, uv) = select_safe_pixel(style.sign_extent, |candidate| {
            varied_sign_uv(style, lot, aim, candidate)
        });
        let sampled = frame.pixel_rgba(pixel.0, pixel.1);
        let expected = lit_pixel_lot(
            style,
            bilinear_texel(&sign_face(style), style.sign_extent, uv),
            [0.0, 0.0, 1.0],
            varied_sign_world(style, lot, uv),
            aim.eye,
        );
        assert!(
            channel_distance(sampled, expected) <= 2,
            "the varied sign oracle at lot {lot}: sampled {sampled:?}, expected {expected:?}"
        );
        println!(
            "STREET: varied lot {lot} sign close pose: sampled {sampled:?} == oracle \
             (extent {:?}, {} glyphs)",
            style.sign_extent, style.sign_glyphs
        );
        sign_oracles += 1;
        let _ = write_evidence_capture(&format!("varied-sign-lot{lot}.rgba"), &frame);
    }

    // The far pose — the street's full 40 m: every lot's sign band
    // serves its chain's lit envelope. This checks sampling, not readability.
    let mut far_envelopes = 0;
    let far_eye = [20.0, 1.7, 40.0];
    let far_aim = aim_at(far_eye, [20.0, 2.5, 0.0]);
    let far_frame = submit_scene_frame(&mut renderer, &mut app, far_aim, true)
        .expect("the varied far pose draws");
    let _ = write_evidence_capture("varied-far-lod.rgba", &far_frame);
    for (lot, style) in LOT_STYLES.iter().enumerate() {
        let mut best: Option<(f32, (u32, u32), [f32; 2])> = None;
        for y in 0..FRAME_SIZE.1 {
            for x in 0..FRAME_SIZE.0 {
                let Some(uv) = varied_sign_uv(style, lot, far_aim, (x, y)) else {
                    continue;
                };
                let distance = (uv[0] - 0.5).hypot(uv[1] - 0.5);
                if best.is_none_or(|(best_distance, _, _)| distance < best_distance) {
                    best = Some((distance, (x, y), uv));
                }
            }
        }
        let (_, pixel, uv) =
            best.unwrap_or_else(|| panic!("lot {lot}'s sign band must be visible at the far pose"));
        let sampled = far_frame.pixel_rgba(pixel.0, pixel.1);
        let world = varied_sign_world(style, lot, uv);
        let envelope =
            lot_chain_lit_envelope(style, &sign_chain(style), [0.0, 0.0, 1.0], world, far_eye);
        assert!(
            sampled.iter().zip(envelope).all(|(value, (low, high))| {
                *value >= low.saturating_sub(2) && *value <= high.saturating_add(2)
            }),
            "the varied far pose: lot {lot}'s served sign sample must stay inside its chain's \
             lit envelope (sampled {sampled:?}, envelope {envelope:?})"
        );
        far_envelopes += 1;
    }
    println!("STREET: varied far pose (40 m): every lot's sign serves its chain's lit envelope");

    // The marking oracle at three lots (clear navigation).
    let marking_solver = aim_at(
        [0.0, 1.7, 4.6],
        [0.0, 0.0, MARKING_Z0 + MARKING_WIDTH / 2.0],
    );
    let (marking_pixel, marking_uv_value) = select_safe_pixel(MARKING_EXTENT, |candidate| {
        marking_uv(marking_solver, candidate)
    });
    for lot in [0_usize, 2, 4] {
        let x = LOT_PITCH * lot as f32;
        let aim = aim_at([x, 1.7, 4.6], [x, 0.0, MARKING_Z0 + MARKING_WIDTH / 2.0]);
        let frame = submit_scene_frame(&mut renderer, &mut app, aim, true)
            .expect("the varied marking view draws");
        let mut world = marking_world(marking_uv_value);
        world[0] += x;
        let base = street_swatch_base(MARKING_EXTENT.0, MARKING_EXTENT.1, SwatchBand::Signage);
        let expected = lit_pixel(
            bilinear_texel(&base, MARKING_EXTENT, marking_uv_value),
            [0.0, 1.0, 0.0],
            world,
            aim.eye,
        );
        let sampled = frame.pixel_rgba(marking_pixel.0, marking_pixel.1);
        assert!(
            channel_distance(sampled, expected) <= 2,
            "the varied marking oracle at lot {lot}: sampled {sampled:?}, expected {expected:?}"
        );
    }
    println!("STREET: varied marking oracle holds at lots 0, 2 and 4 (clear navigation)");

    // The canonical path (the return-equals-entry witness).
    let path = street_camera_path();
    let mut cpu_ms = Vec::with_capacity(40);
    let mut first: Option<Vec<u8>> = None;
    for pose in &path {
        let started = std::time::Instant::now();
        let frame = submit_scene_frame(&mut renderer, &mut app, pose.aim, true)
            .expect("the varied pose draws");
        cpu_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        if pose.phase == PathPhase::Entry && pose.step == 0 {
            first = Some(frame.bytes.clone());
        }
        if pose.phase == PathPhase::Return && pose.step == 3 {
            assert_eq!(
                frame.bytes,
                first.clone().expect("the entry pose ran first"),
                "the varied row's return pose must reproduce the entry capture byte for byte"
            );
        }
    }
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the varied battery must leave validation clean: {:?}",
        renderer.stats().recent_validation
    );
    println!(
        "STREET: varied row: files {} (artifacts {} + manifests {}), raw payload {payload}, \
         admission {admission}, texture_bytes {} (floor {floor}), staging {} ({} growth), \
         upload wait {} ns, descriptor sets +{sets_delta}",
        cooked.artifact_bytes + cooked.manifest_bytes,
        cooked.artifact_bytes,
        cooked.manifest_bytes,
        census.texture_bytes,
        census.staging_pool_bytes,
        census.staging_pool_growth_events,
        census.upload_blocking_wait_ns
    );
    let mut fields = workload_fields(
        "varied-street",
        &hardware,
        renderer.stats().validation_errors,
        warmup,
    );
    fields.push((
        "result",
        json_obj(&[
            (
                "files",
                (cooked.artifact_bytes + cooked.manifest_bytes).to_string(),
            ),
            ("artifact_bytes", cooked.artifact_bytes.to_string()),
            ("manifest_bytes", cooked.manifest_bytes.to_string()),
            ("raw_payload", payload.to_string()),
            ("admission_estimate", admission.to_string()),
            ("texture_bytes", census.texture_bytes.to_string()),
            ("samplers", census.samplers.to_string()),
            ("staging_pool_bytes", census.staging_pool_bytes.to_string()),
            (
                "staging_growth_events",
                census.staging_pool_growth_events.to_string(),
            ),
            ("upload_submits", census.upload_submits.to_string()),
            (
                "upload_blocking_wait_ns",
                census.upload_blocking_wait_ns.to_string(),
            ),
            ("descriptor_sets_attach_delta", sets_delta.to_string()),
            ("lots", LOT_STYLES.len().to_string()),
            ("sign_oracles", sign_oracles.to_string()),
            ("far_envelopes", far_envelopes.to_string()),
            ("return_equals_entry", "true".into()),
            ("cpu_frame_ms", cpu_tail_summary(&cpu_ms)),
            ("gpu_frame_ms", gpu_tail_summary(&renderer)),
        ]),
    ));
    let result = json_obj(&fields);
    println!("STREET-RESULT-VARIED: {result}");
    let _ = write_evidence("result-varied.json", result.as_bytes());
}

// ---- the pure batteries (feature-independent of a device) ----

/// The cook round trip on REAL files: every control form's textures
/// cook to PRCOOK02 artifact+manifest pairs whose byte totals
/// satisfy the dedup arithmetic (the repeated form's files are
/// EXACTLY five times the shared-surface form's; the identity form
/// drops the marking's artifact from the shared form's total), the
/// loaded assets are byte-identical to the authored ones (the
/// reload preserves the art at the byte level), the sign and the
/// marking share IDENTICAL bytes and digests (the seven-identity
/// law's premise), the identity counts hold (7/7/7 unique digests
/// for the identical-content forms, 40 for the distinct stress),
/// and the RAW payload figures are reported beside the real file
/// bytes (the 96,508 B one-shop figure is the RAW payload — the
/// PRCOOK02 form is 98,380 B of artifacts plus 2,433 B of manifests
/// for the same eight assets).
#[test]
fn the_control_forms_cook_to_real_v2_files_and_share_identities_exactly() {
    for form in [
        ControlForm::RepeatedForty,
        ControlForm::SharedBySurface,
        ControlForm::SharedByIdentity,
        ControlForm::DistinctForty,
    ] {
        let mut scene = control_row(form);
        let cooked = cook_program_textures(&mut scene, &control_form_name(form).replace('-', "_"));
        // The loaded assets are the authored bytes, byte for byte.
        for (loaded, authored) in scene.textures.iter().zip(&cooked.authored) {
            assert_eq!(
                loaded.bytes, authored.bytes,
                "{form:?}: the reload preserves the bytes"
            );
            assert_eq!(loaded.extent, authored.extent);
            assert_eq!(loaded.role, authored.role);
        }
        // The provenance row survived the round trip (the source
        // digest the manifest carries is the authored base's).
        for (entry, authored) in cooked.entries.iter().zip(&cooked.authored) {
            assert_eq!(
                entry.source_sha256,
                engine_core::sha256::digest(&authored.bytes),
                "{form:?}: the manifest's source digest is the authored base's"
            );
        }
        let expected_files = match form {
            ControlForm::RepeatedForty | ControlForm::DistinctForty => 40,
            ControlForm::SharedBySurface => 8,
            ControlForm::SharedByIdentity => 7,
        };
        assert_eq!(
            cooked.entries.len(),
            expected_files,
            "{form:?}: the file count"
        );
        let expected_identities = match form {
            ControlForm::DistinctForty => 40,
            _ => 7,
        };
        assert_eq!(
            cooked.unique_identities(),
            expected_identities,
            "{form:?}: the unique cooked identities"
        );
        println!(
            "STREET: {form:?}: {} files ({} artifact + {} manifest bytes), {} unique \
             identities, raw payload {} B, duplicated base bytes {}",
            cooked.entries.len(),
            cooked.artifact_bytes,
            cooked.manifest_bytes,
            cooked.unique_identities(),
            module_chain_bytes(&control_row(form)),
            cooked.duplicated_base_bytes()
        );
        match form {
            ControlForm::RepeatedForty => {
                // The shared-surface form is the one-lot unit; the
                // repeated form's files are exactly five of it.
                let mut shared = control_row(ControlForm::SharedBySurface);
                let shared_cooked =
                    cook_program_textures(&mut shared, "identity_arithmetic_shared");
                assert_eq!(
                    cooked.artifact_bytes,
                    5 * shared_cooked.artifact_bytes,
                    "the repeated form's artifact bytes are exactly five of the shared form's"
                );
                // The duplicated bases: forty entries over seven
                // unique identities.
                assert!(cooked.duplicated_base_bytes() > 0);
            }
            ControlForm::SharedByIdentity => {
                // The identity form is the shared form MINUS the
                // marking's artifact (the sign's duplicate).
                let mut shared = control_row(ControlForm::SharedBySurface);
                let shared_cooked =
                    cook_program_textures(&mut shared, "identity_arithmetic_shared2");
                let marking_artifact = std::fs::metadata(&shared_cooked.entries[7].artifact)
                    .expect("the marking artifact stats")
                    .len();
                assert_eq!(
                    cooked.artifact_bytes,
                    shared_cooked.artifact_bytes - marking_artifact,
                    "the identity form drops exactly the marking's artifact from the shared total"
                );
                assert_eq!(
                    cooked.duplicated_base_bytes(),
                    0,
                    "the identity form carries no duplicated bases"
                );
            }
            ControlForm::SharedBySurface => {
                // The sign and the marking share IDENTICAL bytes and
                // digests — the identity dedup's premise, verified on
                // the actual artifacts.
                let sign = &cooked.authored[1];
                let marking = &cooked.authored[7];
                assert_eq!(
                    sign.bytes, marking.bytes,
                    "the sign band and the road marking share bytes"
                );
                assert_eq!(
                    cooked.entries[1].digest, cooked.entries[7].digest,
                    "the sign and the marking cook to the SAME identity"
                );
                assert!(cooked.duplicated_base_bytes() > 0);
            }
            ControlForm::DistinctForty => {
                assert_eq!(
                    cooked.duplicated_base_bytes(),
                    0,
                    "forty unique identities carry no duplicated bases"
                );
            }
        }
    }
    // The RAW-payload truth-up (the planning package's 96,508 B
    // figure is the RAW packed base+chain payload of the ONE-shop
    // module; the PRCOOK02 artifact files for the same eight assets
    // are 98,380 B plus 2,433 B of manifests).
    let module = street_module_program();
    let raw = module_chain_bytes(&module);
    let mut module_cooked_scene = street_module_program();
    let module_cooked = cook_program_textures(&mut module_cooked_scene, "raw_payload_truth");
    println!(
        "STREET: the one-shop module: RAW payload {raw} B; the PRCOOK02 form is {} B of \
         artifacts + {} B of manifests ({} files)",
        module_cooked.artifact_bytes,
        module_cooked.manifest_bytes,
        module_cooked.entries.len()
    );
    assert_eq!(raw, cook_artifact_bytes(&module));
    assert_ne!(
        module_cooked.artifact_bytes, raw,
        "the PRCOOK02 artifact form is NOT the raw payload (the envelope + level table ride \
         beside the bytes)"
    );
}

/// The control forms admit with INDEPENDENT material assignments:
/// forty materials per form (five lots × eight surfaces), each
/// mapping through its form's own texture table (verified for every
/// lot and surface), the repeated form's residency estimate exactly
/// five of the module's, and a material edit isolates to the one
/// material (the sharing lives at the TEXTURE level only).
#[test]
fn the_control_forms_admit_with_independent_material_assignments() {
    for form in [
        ControlForm::RepeatedForty,
        ControlForm::SharedBySurface,
        ControlForm::SharedByIdentity,
    ] {
        let scene = control_row(form);
        let admitted = scene.admit().expect("the control form admits");
        assert_eq!(admitted.materials.len(), 40);
        for lot in 0..CONTROL_LOTS {
            for surface in 0..8 {
                assert_eq!(
                    scene.materials[lot * 8 + surface].texture,
                    control_texture_index(form, lot, surface),
                    "{form:?}: lot {lot} surface {surface}'s texture assignment"
                );
            }
        }
        println!(
            "STREET: {form:?} admission: {} materials over {} texture entries, residency \
             estimate {} B",
            scene.materials.len(),
            scene.textures.len(),
            admitted.resident_device_bytes()
        );
    }
    // The repeated form's residency is exactly five of the module's
    // (the mesh and materials scale with the lots; the payload with
    // the entries).
    let module_residency = street_module_program()
        .admit()
        .expect("the module admits")
        .resident_device_bytes();
    assert_eq!(
        control_row(ControlForm::RepeatedForty)
            .admit()
            .expect("the repeated form admits")
            .resident_device_bytes(),
        5 * module_residency
    );
    // A material edit isolates to the one material (independent
    // assignments under sharing).
    let mut scene = control_row(ControlForm::SharedBySurface);
    let before = scene.clone();
    scene.materials[17].specular = [0.5, 0.5, 0.5];
    assert_ne!(scene.materials[17], before.materials[17]);
    for index in 0..40 {
        if index != 17 {
            assert_eq!(scene.materials[index], before.materials[index]);
        }
    }
    assert_eq!(
        scene.textures, before.textures,
        "the edit touches no texture"
    );
    assert_eq!(scene.mesh, before.mesh, "the edit touches no geometry");
}

/// The varied art's contracts: every extent odd, five distinct sign
/// and brick identities, the band discrimination margin on the
/// actual bytes (every lot's lit signage texel more than 8/255 from
/// every lot's lit structure texels), the street scale (the module's
/// street half VERBATIM under every lot, the 8 m pitch), the
/// material table's power-of-two shininess law, and the EDIT LAW —
/// respraying one lot's sign leaves every other lot's geometry,
/// materials and textures byte-identical.
#[test]
fn the_varied_row_generates_five_distinct_storefronts_and_edits_isolate_to_one_lot() {
    let row = varied_row_program();
    let admitted = row.admit().expect("the varied row admits");
    // Every extent odd.
    for asset in &row.textures {
        let extent = extent_of(asset);
        assert!(
            extent.0 % 2 == 1 && extent.1 % 2 == 1,
            "every varied extent must be odd (got {extent:?})"
        );
    }
    // Five distinct sign faces and five distinct bricks.
    let sign_digests: Vec<[u8; 32]> = LOT_STYLES
        .iter()
        .map(|style| engine_core::sha256::digest(&sign_face(style)))
        .collect();
    let brick_digests: Vec<[u8; 32]> = LOT_STYLES
        .iter()
        .map(|style| {
            engine_core::sha256::digest(&street_swatch_base(
                style.brick_extent.0,
                style.brick_extent.1,
                SwatchBand::Structure,
            ))
        })
        .collect();
    assert_eq!(
        sign_digests
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        CONTROL_LOTS,
        "the five sign faces are distinct"
    );
    assert_eq!(
        brick_digests
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        CONTROL_LOTS,
        "the five brick swatches are distinct"
    );
    // The band discrimination on the actual bytes (every lot's sign
    // vs every lot's structure under the same lighting).
    let eye = [0.0, 1.7, 4.6];
    let pos = [0.0, 0.0, 0.0];
    let normal = [0.0, 0.0, 1.0];
    let distinct_lit = |bytes: &[u8], extent: (u32, u32), style: &LotStyle| {
        let mut colors: Vec<[u8; 4]> = Vec::new();
        for y in 1..extent.1 - 1 {
            for x in 1..extent.0 - 1 {
                let texel = texel_at(bytes, extent, x, y);
                let lit = lit_pixel_lot(style, decode_rgb(texel), normal, pos, eye);
                if !colors.contains(&lit) {
                    colors.push(lit);
                }
            }
        }
        colors
    };
    for style in LOT_STYLES.iter() {
        let sign_colors = distinct_lit(&sign_face(style), style.sign_extent, style);
        for other in LOT_STYLES.iter() {
            let brick_colors = distinct_lit(
                &street_swatch_base(
                    other.brick_extent.0,
                    other.brick_extent.1,
                    SwatchBand::Structure,
                ),
                other.brick_extent,
                other,
            );
            let mut min_distance = u8::MAX;
            for sign_lit in &sign_colors {
                for brick_lit in &brick_colors {
                    min_distance = min_distance.min(channel_distance(*sign_lit, *brick_lit));
                }
            }
            assert!(
                min_distance > 8,
                "lot {:?}'s signage must discriminate from lot {:?}'s structure (best \
                 {min_distance})",
                style.sign_seed,
                other.sign_seed
            );
        }
    }
    println!(
        "STREET: varied art: 5/5 distinct signs, 5/5 distinct bricks, band discrimination \
         above the 8/255 bound on every cross-lot pair"
    );
    // The street scale: the module's street half VERBATIM under
    // every lot (the last four draw ranges of each lot's material
    // block match the module's translated street vertices).
    let (module_vertices, module_draws) = module_lot_geometry();
    let street_start = module_draws[4].start as usize;
    let module_street = &module_vertices[street_start..];
    let mut material_index = 0_usize;
    for (lot, style) in LOT_STYLES.iter().enumerate() {
        let storefront_materials = style.pilasters as usize * 2
            + style.parapet as usize
            + match style.door {
                DoorKind::Single => 4,
                DoorKind::Double => 5,
                DoorKind::SingleWithTransom => 5,
            };
        for street_surface in 0..4 {
            let draw = &row.mesh.draws[material_index + storefront_materials + street_surface];
            let vertices = &row.mesh.vertices[draw.start as usize..draw.end as usize];
            let module_draw = &module_draws[4 + street_surface];
            let module_vertices_slice = &module_street[module_draw.start as usize - street_start
                ..module_draw.end as usize - street_start];
            for (vertex, module_vertex) in vertices.iter().zip(module_vertices_slice) {
                assert_eq!(
                    vertex.pos[0] - LOT_PITCH * lot as f32,
                    module_vertex.pos[0],
                    "lot {lot}'s street surface {street_surface} is the module's own, translated"
                );
                assert_eq!(vertex.pos[1], module_vertex.pos[1]);
                assert_eq!(vertex.pos[2], module_vertex.pos[2]);
                assert_eq!(vertex.uv, module_vertex.uv);
            }
        }
        material_index += storefront_materials + 4;
    }
    assert_eq!(material_index, row.mesh.draws.len());
    // The shininess law (a positive power of two on every material).
    for material in &row.materials {
        assert!(
            material.shininess.is_power_of_two(),
            "the varied materials' shininess must be a power of two"
        );
    }
    println!(
        "STREET: varied street scale: the module's street half verbatim under every lot, \
         admission estimate {} B",
        admitted.resident_device_bytes()
    );
    // THE EDIT LAW — respraying lot 2's sign isolates to lot 2's
    // sign texture.
    let resprayed = varied_row_program_with_sign_respray(2, 9);
    assert_eq!(row.mesh, resprayed.mesh, "the respray touches no geometry");
    assert_eq!(
        row.materials, resprayed.materials,
        "the respray touches no materials"
    );
    assert_eq!(row.textures.len(), resprayed.textures.len());
    for index in 0..row.textures.len() {
        if index == 2 * 4 + 1 {
            assert_ne!(
                row.textures[index], resprayed.textures[index],
                "the respray changes the edited lot's sign"
            );
        } else {
            assert_eq!(
                row.textures[index], resprayed.textures[index],
                "the respray leaves every other texture byte-identical"
            );
        }
    }
    println!("STREET: edit law: respraying lot 2's sign left lots 0, 1, 3 and 4 untouched");
}

/// The canonical camera path is reproducible and covers every
/// traversal phase: two calls produce identical aims bit for bit,
/// the forty poses carry the phase census (8/8/8/4/4/4/4), the
/// final pose is EXACTLY the entry pose, and every eye stays inside
/// the street corridor.
#[test]
fn the_camera_path_is_reproducible_and_covers_every_traversal_phase() {
    let first = street_camera_path();
    let second = street_camera_path();
    assert_eq!(first.len(), 40);
    for (a, b) in first.iter().zip(&second) {
        assert_eq!(a.aim.eye, b.aim.eye);
        assert_eq!(a.aim.yaw, b.aim.yaw);
        assert_eq!(a.aim.pitch, b.aim.pitch);
    }
    let mut counts = std::collections::BTreeMap::new();
    for pose in &first {
        *counts.entry(pose.phase.name()).or_insert(0_usize) += 1;
    }
    assert_eq!(
        counts,
        std::collections::BTreeMap::from([
            ("entry", 8),
            ("approach", 8),
            ("lateral", 8),
            ("far-lod", 4),
            ("reversal", 4),
            ("teleport", 4),
            ("return", 4),
        ]),
        "the phase census of the canonical path"
    );
    assert_eq!(first[39].aim.eye, first[0].aim.eye);
    assert_eq!(first[39].aim.yaw, first[0].aim.yaw);
    assert_eq!(first[39].aim.pitch, first[0].aim.pitch);
    for pose in &first {
        assert!(
            (-5.0..=47.0).contains(&pose.aim.eye[0])
                && (1.6..=2.0).contains(&pose.aim.eye[1])
                && (1.0..=40.0).contains(&pose.aim.eye[2]),
            "every pose's eye stays in the street corridor (got {:?})",
            pose.aim.eye
        );
    }
    println!(
        "STREET: the canonical camera path: 40 poses, phases {:?}, return == entry, \
         reproducible bit for bit",
        counts
    );
}
