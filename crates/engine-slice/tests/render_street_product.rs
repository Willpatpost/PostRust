//! The D6 STREET PRODUCT battery — the DEVICE legs (bigzip intake,
//! ANALYSIS.md §2 Lane C / DESKTOP-HANDOFF §C): the C2 lot-residency
//! ladder + the C4 check expansion, on the lavapipe CI pattern.
//!
//! (E10: this battery drives the presentation surface — the SDL
//! shell, the Vulkan renderer, the render census — and compiles only
//! under the default-on `presentation` feature. The headless
//! configuration builds it as an EMPTY test binary; the PURE legs of
//! the street play core live in the feature-independent
//! `street_product.rs`.) The project-backed sign and route tests also
//! require SQLite, like the shared sign-edit fixtures they use.
//!
//! The ladder cooks the product row to REAL PRCOOK02 files, departs
//! lots through the ONLY interface the renderer has today (whole-
//! program replacement — the measured gap the contract documents),
//! against an all-resident reference at identical visibility, with
//! the failed replacement, last-good retention and rapid reverse all
//! witnessed; the check expansion adds occluding props, door access
//! and adjacent visible lots with structured counters by pose and
//! quality, PPMs, and timings kept separate from validation.
//!
//! The file also carries the REPRESENTATIVE-USE release-route harness
//! (`mod representative_use`, WAVE-4 item 3): the warm/cold passes
//! over the stationary/walking/reversal/teleport/edit frame classes
//! with the four separated axes, driven by `scripts/use-route.sh`
//! with the pinned configuration in `scripts/use-route.env` —
//! measurement legs, `#[ignore]`d on the standing rule, never a CI
//! gate; the runner is measurement tooling like perf-baseline.sh.

#![cfg(feature = "presentation")]

use engine_core::StaticCollider;
use engine_slice::app::street_play::{
    DOOR_Z, ROAD_FAR_Z, SHOP_FRONT_HALF_WIDTH, SHOP_SIGN_BOTTOM, SHOP_SIGN_HEIGHT,
    STREET_LOT_PITCH, STREET_LOTS, StreetProp, street_props,
};

use engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers;
use engine_renderer::cook::{CookError, load_cooked_artifact};
use engine_renderer::lit_scene::Material;
use engine_renderer::textures::{TextureRole, generate_mip_chain, plan_texture_upload};
use engine_renderer::{
    CapturedFrame, DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, LitVertex,
    OutputTarget, RenderConfig, Renderer, SceneBounds, SceneFrame, SceneMesh, SceneProgram,
    TextureAsset, TextureExtent, ValidationPreference,
};
use engine_shell::{DriverPreference, ShellApp, ShellConfig};
use street::{
    AWNING_EXTENT, BRICK_EXTENT, CURB_EXTENT, DOOR_EXTENT, FRAME_SIZE, MARKING_EXTENT,
    PAVING_EXTENT, ROAD_EXTENT, SIGN_EXTENT, SwatchBand, aim_at, aim_view_proj, bilinear_texel,
    channel_distance, cook_program_textures, decode_rgb, door_uv_lot, door_world_lot, ffi_extent,
    lit_pixel, module_lot_geometry, quad, sdl_lock, sign_uv_lot, sign_world_lot, street_asset,
    street_light, street_swatch_base,
};

#[path = "common/street.rs"]
mod street;

// ===================================================================
// THE DEVICE LEGS (C2 the residency ladder + C4 the check expansion)
// ===================================================================

use street::SWATCH_PALETTE;

/// The product row's lot count (the street's own five).
const PRODUCT_LOTS: usize = STREET_LOTS;

/// The eight surface slots per lot, in the module's surface order:
/// brick, sign, awning, door, sidewalk, curb, road, marking. Slot 1
/// (the SIGN band) carries each lot's UNIQUE generated face; the
/// other seven are shared across the row (the shared-resource
/// substrate the charter's "one removable lot and shared resources"
/// rides).
const SLOT_COUNT: usize = 8;
const SIGN_SLOT: usize = 1;

/// Lot `lot`'s UNIQUE generated sign face: the street swatch's signage
/// base with a per-lot seeded glyph pass over its interior 2x2 blocks
/// (an LCG in the fixed-order, libm-free discipline). Every lot's
/// bytes differ from every other's — the ladder's unique identities —
/// and the tail row/column signature survives everywhere.
fn generated_sign_face(lot: usize) -> Vec<u8> {
    let (w, h) = SIGN_EXTENT;
    let mut bytes = street_swatch_base(w, h, SwatchBand::Signage);
    let mut state = 0x243F6A8885A308D3_u64 ^ (lot as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15);
    for block_y in 1..h / 2 {
        for block_x in 1..w / 2 - 1 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            if (state >> 60) >= 12 {
                continue;
            }
            let shade = SWATCH_PALETTE[8 + ((state >> 33) as usize % 8)];
            let px = 2 * block_x;
            let py = 2 * block_y;
            for dy in 0..2 {
                for dx in 0..2 {
                    let x = px + dx;
                    let y = py + dy;
                    if x >= w - 1 || y >= h - 1 {
                        continue;
                    }
                    let index = ((y * w + x) * 4) as usize;
                    bytes[index] = shade[0];
                    bytes[index + 1] = shade[1];
                    bytes[index + 2] = shade[2];
                    bytes[index + 3] = 255;
                }
            }
        }
    }
    bytes
}

fn product_texture(lot: usize, slot: usize) -> TextureAsset {
    match slot {
        0 => street_asset(BRICK_EXTENT, SwatchBand::Structure),
        SIGN_SLOT => TextureAsset {
            bytes: generated_sign_face(lot),
            extent: TextureExtent {
                width: SIGN_EXTENT.0,
                height: SIGN_EXTENT.1,
                bytes_per_texel: 4,
            },
            role: engine_renderer::textures::TextureRole::WorldMaterial,
            cooked: None,
        },
        2 => street_asset(AWNING_EXTENT, SwatchBand::Structure),
        3 => street_asset(DOOR_EXTENT, SwatchBand::Structure),
        4 => street_asset(PAVING_EXTENT, SwatchBand::Structure),
        5 => street_asset(CURB_EXTENT, SwatchBand::Structure),
        6 => street_asset(ROAD_EXTENT, SwatchBand::Structure),
        _ => street_asset(MARKING_EXTENT, SwatchBand::Signage),
    }
}

/// The prop kinds' swatch extents (all ODD — the chain law): the
/// lamp post, the planter, the sandwich board. GENERATED assets on
/// the street's own palette.
fn prop_asset(kind: &str) -> TextureAsset {
    match kind {
        "lamp" => street_asset((9, 33), SwatchBand::Structure),
        "planter" => street_asset((17, 17), SwatchBand::Structure),
        _ => street_asset((17, 9), SwatchBand::Structure),
    }
}

fn prop_kind(prop: &StreetProp) -> &'static str {
    if prop.name.starts_with("lamp") {
        "lamp"
    } else if prop.name.starts_with("planter") {
        "planter"
    } else {
        "board"
    }
}

/// Emits a prop's collision box as generated render geometry: five
/// quads (the four vertical faces plus the top — the bottom rests on
/// its support and is never drawn), the collider's own extents the
/// ONLY dimensions (the collision table is the source of truth).
fn push_prop_geometry(prop: &StreetProp, vertices: &mut Vec<LitVertex>) {
    let c = &prop.collider;
    let mut quad_face = |corners: [[f32; 3]; 4], normal: [f32; 3]| {
        quad(vertices, corners, normal, |pos| {
            [pos[2] * 2.0, pos[1] * 2.0]
        });
    };
    // +X
    quad_face(
        [
            [c.max[0], c.min[1], c.max[2]],
            [c.max[0], c.min[1], c.min[2]],
            [c.max[0], c.max[1], c.min[2]],
            [c.max[0], c.max[1], c.max[2]],
        ],
        [1.0, 0.0, 0.0],
    );
    // −X
    quad_face(
        [
            [c.min[0], c.min[1], c.min[2]],
            [c.min[0], c.min[1], c.max[2]],
            [c.min[0], c.max[1], c.max[2]],
            [c.min[0], c.max[1], c.min[2]],
        ],
        [-1.0, 0.0, 0.0],
    );
    // +Y (top)
    quad_face(
        [
            [c.min[0], c.max[1], c.max[2]],
            [c.max[0], c.max[1], c.max[2]],
            [c.max[0], c.max[1], c.min[2]],
            [c.min[0], c.max[1], c.min[2]],
        ],
        [0.0, 1.0, 0.0],
    );
    // +Z
    quad_face(
        [
            [c.min[0], c.min[1], c.max[2]],
            [c.max[0], c.min[1], c.max[2]],
            [c.max[0], c.max[1], c.max[2]],
            [c.min[0], c.max[1], c.max[2]],
        ],
        [0.0, 0.0, 1.0],
    );
    // −Z
    quad_face(
        [
            [c.max[0], c.min[1], c.min[2]],
            [c.min[0], c.min[1], c.min[2]],
            [c.min[0], c.max[1], c.min[2]],
            [c.max[0], c.max[1], c.min[2]],
        ],
        [0.0, 0.0, -1.0],
    );
}

/// The product scene: the five-lot row with PER-LOT UNIQUE sign faces
/// over the shared structure substrate; `excluded` names the lots the
/// program DOES NOT carry (the departure forms — the remaining lots
/// keep their ORIGINAL positions, a departure is unloading, never a
/// repack); `with_props` appends the street's props as generated
/// geometry drawn from the collision table's own extents.
///
/// Returns the program plus the SOURCE PLAN: for every texture entry,
/// the index it occupies in the FULL row's cooked file set (the
/// departure forms load their textures from the full set's retained
/// identities — the real-files story the demo's traversal pins).
fn product_scene_excluded(excluded: &[usize], with_props: bool) -> (SceneProgram, Vec<usize>) {
    let mut vertices = Vec::new();
    let mut draws = Vec::new();
    let mut materials = Vec::new();
    let mut source_plan = Vec::new();
    for lot in 0..PRODUCT_LOTS {
        if excluded.contains(&lot) {
            continue;
        }
        let (lot_vertices, lot_draws) = module_lot_geometry();
        let offset = vertices.len() as u32;
        for mut vertex in lot_vertices {
            vertex.pos[0] += STREET_LOT_PITCH * lot as f32;
            vertices.push(vertex);
        }
        for (slot, draw) in lot_draws.iter().enumerate() {
            draws.push(offset + draw.start..offset + draw.end);
            materials.push(Material {
                texture: source_plan.len() as u32,
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            });
            source_plan.push(lot * SLOT_COUNT + slot);
        }
    }
    let mut textures: Vec<TextureAsset> = source_plan
        .iter()
        .map(|&index| product_texture(index / SLOT_COUNT, index % SLOT_COUNT))
        .collect();
    if with_props {
        let mut kind_assets: Vec<(String, u32)> = Vec::new();
        for prop in street_props() {
            let kind = prop_kind(prop);
            let texture = match kind_assets.iter().find(|(name, _)| name == kind) {
                Some((_, index)) => *index,
                None => {
                    textures.push(prop_asset(kind));
                    let index = textures.len() as u32 - 1;
                    kind_assets.push((kind.to_string(), index));
                    index
                }
            };
            let start = vertices.len();
            push_prop_geometry(prop, &mut vertices);
            draws.push(start as u32..vertices.len() as u32);
            materials.push(Material {
                texture,
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            });
        }
    }
    let program = SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed: None,
        materials,
        textures,
        bounds: SceneBounds {
            min: [-SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
            max: [
                STREET_LOT_PITCH * (PRODUCT_LOTS as f32 - 1.0) + SHOP_FRONT_HALF_WIDTH,
                SHOP_SIGN_BOTTOM + SHOP_SIGN_HEIGHT,
                ROAD_FAR_Z,
            ],
        },
        ground: None,
    };
    (program, source_plan)
}

fn product_scene(with_props: bool) -> SceneProgram {
    product_scene_excluded(&[], with_props).0
}

/// Loads one entry of the full row's cooked set back as a texture
/// (the retained-digest load — the departure forms' texture source).
fn loaded_from_cooked(cooked: &street::CookedSet, index: usize) -> TextureAsset {
    load_cooked_artifact(
        &cooked.entries[index].artifact,
        Some(cooked.entries[index].digest),
    )
    .expect("the retained-digest load succeeds")
    .asset
}

// ---- the device reporting helpers (the demo's own pattern, local) ----

fn json_str(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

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

fn peak_resident_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        let value = line.strip_prefix("VmHWM:")?;
        value.trim().trim_end_matches("kB").trim().parse().ok()
    })
}

fn host_peak_label() -> String {
    peak_resident_kib().map_or_else(|| "unavailable".into(), |peak| peak.to_string())
}

fn device_note(gpu_name: &str, device_type: &str) -> &'static str {
    if gpu_name.contains("llvmpipe") || device_type == "cpu" {
        "software device"
    } else {
        "non-software device"
    }
}

fn evidence_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("STREET_EVIDENCE_DIR").map(std::path::PathBuf::from)
}

fn write_evidence(name: &str, content: &[u8]) -> Option<std::path::PathBuf> {
    let dir = evidence_dir()?;
    std::fs::create_dir_all(&dir).expect("the evidence dir creates");
    let path = dir.join(name);
    std::fs::write(&path, content).expect("the evidence file writes");
    Some(path)
}

/// Writes one capture as a PPM (P6 — the desktop-viewable form the
/// charter's C4 item asks for) from the raw tightly-packed BGRA8
/// rows; returns its SHA-256. The header declares the CAPTURE's OWN
/// dimensions (the review LOW fix, 2026-12-20: the header used to
/// self-declare the fixture's 256×256 FRAME_SIZE even over 1280×720
/// device payloads — a lying header and a digest of the lying file;
/// the header, the payload, and the digest now always agree).
fn write_evidence_ppm(name: &str, frame: &CapturedFrame) -> Option<String> {
    let dir = evidence_dir()?;
    std::fs::create_dir_all(&dir).expect("the evidence dir creates");
    let (w, h) = (frame.width, frame.height);
    assert_eq!(
        frame.bytes.len(),
        (w as usize) * (h as usize) * 4,
        "the PPM writer takes tightly-packed {w}×{h} BGRA8 rows ({})",
        frame.bytes.len()
    );
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    out.reserve(frame.bytes.len());
    for chunk in frame.bytes.chunks_exact((w * 4) as usize) {
        for pixel in chunk.as_chunks::<4>().0 {
            out.push(pixel[2]); // R from BGRA
            out.push(pixel[1]);
            out.push(pixel[0]);
        }
    }
    let path = dir.join(name);
    std::fs::write(&path, &out).expect("the PPM writes");
    Some(hex32(&engine_core::sha256::digest(&out)))
}

fn write_evidence_capture(name: &str, frame: &CapturedFrame) -> Option<String> {
    write_evidence(name, &frame.bytes).map(|_| hex32(&engine_core::sha256::digest(&frame.bytes)))
}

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

fn submit_product_frame(
    renderer: &mut Renderer,
    app: &mut ShellApp,
    aim: street::Aim,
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
        .expect("the product frame presents")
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

fn hardware_of(renderer: &Renderer) -> (String, String, String) {
    let stats = renderer.stats();
    (
        stats.gpu_name.clone(),
        stats.device_type.clone(),
        stats.api_version.clone(),
    )
}

// ---- the projection machinery (the occlusion bbox law) ----

/// Projects one world point through the pose's view-projection to its
/// pixel (top-left origin, y-down framebuffer); `None` when the point
/// sits behind the camera plane (w ≤ 0 — such a point can never cover
/// a pixel).
fn project_point(aim: street::Aim, world: [f32; 3]) -> Option<(f32, f32)> {
    let view_proj = aim_view_proj(aim);
    let p = [world[0], world[1], world[2], 1.0];
    let mut clip = [0.0_f32; 4];
    for row in 0..4 {
        clip[row] = (0..4).map(|col| view_proj[col][row] * p[col]).sum();
    }
    if clip[3] <= 1e-6 {
        return None;
    }
    let ndc_x = clip[0] / clip[3];
    let ndc_y = clip[1] / clip[3];
    Some((
        (ndc_x + 1.0) / 2.0 * FRAME_SIZE.0 as f32,
        (1.0 - ndc_y) / 2.0 * FRAME_SIZE.1 as f32,
    ))
}

/// The axis-aligned pixel bounding box of a collider under the pose
/// (all eight corners projected). Returns `None` when ANY corner sits
/// behind the camera plane — the box straddles the camera and the
/// battery treats it as non-excludable (conservative).
fn collider_pixel_bounds(
    aim: street::Aim,
    collider: &StaticCollider,
) -> Option<(u32, u32, u32, u32)> {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for x in [collider.min[0], collider.max[0]] {
        for y in [collider.min[1], collider.max[1]] {
            for z in [collider.min[2], collider.max[2]] {
                let (px, py) = project_point(aim, [x, y, z])?;
                min_x = min_x.min(px);
                min_y = min_y.min(py);
                max_x = max_x.max(px);
                max_y = max_y.max(py);
            }
        }
    }
    Some((
        min_x.floor().max(0.0) as u32,
        min_y.floor().max(0.0) as u32,
        (max_x.ceil() as u32).min(FRAME_SIZE.0 - 1),
        (max_y.ceil() as u32).min(FRAME_SIZE.1 - 1),
    ))
}

/// Whether the lot's bounds are GUARANTEED outside the frame under the
/// pose. The rule, conservative in both directions: EVERY corner in
/// front of the camera and every projected pixel outside the frame
/// rect → excluded; EVERY corner behind the camera plane → excluded
/// (the box is wholly behind the viewer — it covers no pixel); a box
/// STRADDLING the camera plane (some corners in front, some behind) →
/// NOT excluded (it may still cover pixels, and the projection of the
/// hidden part is undefined).
fn lot_outside_frame(aim: street::Aim, lot: usize) -> bool {
    let centre = STREET_LOT_PITCH * lot as f32;
    let collider = StaticCollider {
        min: [centre - SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
        max: [
            centre + SHOP_FRONT_HALF_WIDTH,
            SHOP_SIGN_BOTTOM + SHOP_SIGN_HEIGHT,
            ROAD_FAR_Z,
        ],
    };
    let view_proj = aim_view_proj(aim);
    let mut any_front = false;
    let mut any_behind = false;
    for x in [collider.min[0], collider.max[0]] {
        for y in [collider.min[1], collider.max[1]] {
            for z in [collider.min[2], collider.max[2]] {
                let p = [x, y, z, 1.0];
                let mut clip = [0.0_f32; 4];
                for row in 0..4 {
                    clip[row] = (0..4).map(|col| view_proj[col][row] * p[col]).sum();
                }
                if clip[3] <= 1e-6 {
                    any_behind = true;
                    continue;
                }
                any_front = true;
                let ndc_x = clip[0] / clip[3];
                let ndc_y = clip[1] / clip[3];
                let px = (ndc_x + 1.0) / 2.0 * FRAME_SIZE.0 as f32;
                let py = (1.0 - ndc_y) / 2.0 * FRAME_SIZE.1 as f32;
                if px >= 0.0 && px < FRAME_SIZE.0 as f32 && py >= 0.0 && py < FRAME_SIZE.1 as f32 {
                    return false;
                }
            }
        }
    }
    // Excluded when nothing in front lands in the frame; a straddling
    // box is never excluded.
    !(any_front && any_behind)
}

// ---- the camera poses ----

fn product_overview_pose() -> street::Aim {
    aim_at([16.0, 1.82, 38.0], [16.0, 2.0, 0.0])
}

fn product_close_pose(lot: usize) -> street::Aim {
    let centre = STREET_LOT_PITCH * lot as f32;
    aim_at([centre, 3.6, 1.2], [centre, 3.6, 0.0])
}

fn product_lateral_pose() -> street::Aim {
    aim_at([10.0, 1.82, 1.3], [14.0, 1.5, 0.0])
}

fn product_far_pose() -> street::Aim {
    aim_at([16.0, 1.7, 40.0], [30.0, 1.5, 0.0])
}

/// The all-resident reference pose set: the overview plus every lot's
/// sign close plus the lateral dolly plus the far LOD (the demo's
/// shape on the product row).
fn reference_poses() -> Vec<(&'static str, street::Aim)> {
    let mut poses = vec![
        ("overview", product_overview_pose()),
        ("lateral", product_lateral_pose()),
        ("far", product_far_pose()),
    ];
    for lot in 0..PRODUCT_LOTS {
        poses.push((
            match lot {
                0 => "close-lot0",
                1 => "close-lot1",
                2 => "close-lot2",
                3 => "close-lot3",
                _ => "close-lot4",
            },
            product_close_pose(lot),
        ));
    }
    poses
}

// ---- C2 — the residency ladder ----

/// One deterministic fact pair of the ladder (census + identity facts;
/// NEVER wall-clock timings — the cross-pass comparison is over
/// deterministic figures only).
type LadderFact = (String, String);

/// The PRINTED-NEVER-PINNED class (the E2 law): wall-clock attach,
/// the fence-wait counter, and the host peak are run-dependent
/// observables — reported in the evidence JSON, never
/// compared pass-to-pass.
const PRINT_ONLY_FACT_KEYS: [&str; 3] = [
    "rung1_attach_wall_ms",
    "rung1_upload_wait_ns_delta",
    "host_peak_kib",
];

fn deterministic_facts(facts: &[LadderFact]) -> Vec<LadderFact> {
    facts
        .iter()
        .filter(|(key, _)| !PRINT_ONLY_FACT_KEYS.contains(&key.as_str()))
        .cloned()
        .collect()
}

/// Runs the whole ladder on a fresh renderer and returns the fact set
/// (the census + identity facts + the compared capture hashes). All
/// correctness assertions live inside; the caller compares two runs.
fn run_ladder(app: &mut ShellApp, tag: &str) -> Vec<LadderFact> {
    let mut facts: Vec<LadderFact> = Vec::new();
    let fact = |facts: &mut Vec<LadderFact>, key: &str, value: String| {
        facts.push((key.to_string(), value));
    };

    // The scene: the product row, cooked to REAL PRCOOK02 files.
    let mut scene = product_scene(false);
    let cooked = cook_program_textures(&mut scene, tag);
    fact(
        &mut facts,
        "unique_identities",
        cooked.unique_identities().to_string(),
    );
    assert_eq!(
        cooked.unique_identities(),
        12,
        "the product row carries 12 unique identities: the 5 unique lot \
         signs over the 7 shared structure assets"
    );
    fact(
        &mut facts,
        "cooked_bytes",
        format!(
            "{}artifact+{}manifest",
            cooked.artifact_bytes, cooked.manifest_bytes
        ),
    );

    // ---- identical visibility: a pose that CANNOT see lot 2 ----
    // (the selection is deterministic: the first candidate pose whose
    // lot-2 bounds are GUARANTEED outside the frame)
    let excl_candidates = [
        ("east-look", aim_at([22.0, 2.5, 3.0], [44.0, 2.0, 3.4])),
        ("down-row-west", aim_at([38.0, 1.8, 5.0], [4.0, 2.2, 1.0])),
    ];
    let excl = excl_candidates
        .iter()
        .find(|(_, aim)| lot_outside_frame(*aim, 2))
        .expect("a candidate pose must exclude lot 2 (the ladder's visibility law)");
    let excl_aim = excl.1;
    // Finish the independent reference before the ladder takes the window.
    // Windows swapchains cannot share this native window concurrently.
    // The all-resident reference at the SAME pose: a fresh renderer
    // over the full row, its textures loaded from the SAME retained
    // cooked identities (the real-files story, one source).
    let mut reference_renderer = fresh_renderer(app);
    let (mut reference_scene, reference_plan) = product_scene_excluded(&[], false);
    reference_scene.textures = reference_plan
        .iter()
        .map(|&i| loaded_from_cooked(&cooked, i))
        .collect();
    reference_renderer
        .attach_program_experimental(reference_scene, PerMaterialSamplers)
        .expect("the all-resident reference attaches");
    for _ in 0..2 {
        let _ = submit_product_frame(&mut reference_renderer, app, excl_aim, false);
    }
    let reference_excl =
        submit_product_frame(&mut reference_renderer, app, excl_aim, true).expect("draws");
    assert_eq!(
        reference_renderer.stats().validation_errors,
        0,
        "reference validation: {:?}",
        reference_renderer.stats().recent_validation
    );
    drop(reference_renderer);

    let mut renderer = fresh_renderer(app);
    let (gpu_name, device_type, api_version) = hardware_of(&renderer);
    // The device floor BEFORE any scene (the demo's own convention):
    // the departure ladder's resident census may fall toward it but
    // never below it.
    let floor = renderer.allocations().texture_bytes;
    renderer
        .attach_program_experimental(scene, PerMaterialSamplers)
        .expect("the product row attaches under explicit B");
    for _ in 0..2 {
        let _ = submit_product_frame(&mut renderer, app, product_overview_pose(), false);
    }
    assert!(
        renderer.stats().validation_errors == 0,
        "validation clean at attach: {:?}",
        renderer.stats().recent_validation
    );

    // ---- the all-resident reference ----
    let mut reference_hashes = Vec::new();
    for (name, aim) in reference_poses() {
        let frame = submit_product_frame(&mut renderer, app, aim, true).expect("the pose draws");
        reference_hashes.push(hex32(&engine_core::sha256::digest(&frame.bytes)));
        let _ = name;
    }
    let r_ref = renderer.allocations();
    fact(
        &mut facts,
        "reference_texture_bytes",
        r_ref.texture_bytes.to_string(),
    );
    assert!(r_ref.samplers >= 1);
    let reference_overview = &reference_hashes[0];

    // ---- RUNG 1: one removable lot (lot 2 — its unique sign) ----
    let (mut departed, plan) = product_scene_excluded(&[2], false);
    departed.textures = plan
        .iter()
        .map(|&i| loaded_from_cooked(&cooked, i))
        .collect();
    let before = renderer.allocations();
    let attach_started = std::time::Instant::now();
    renderer
        .attach_program_experimental(departed, PerMaterialSamplers)
        .expect("rung 1: the departure replacement attaches");
    let attach_ms = attach_started.elapsed().as_secs_f64() * 1000.0;
    let after = renderer.allocations();
    let texture_delta = before.texture_bytes.saturating_sub(after.texture_bytes);
    fact(
        &mut facts,
        "rung1_texture_before",
        before.texture_bytes.to_string(),
    );
    fact(
        &mut facts,
        "rung1_texture_after",
        after.texture_bytes.to_string(),
    );
    fact(&mut facts, "rung1_texture_delta", texture_delta.to_string());
    fact(
        &mut facts,
        "rung1_descriptor_delta",
        (after.descriptor_sets - before.descriptor_sets).to_string(),
    );
    fact(
        &mut facts,
        "rung1_descriptor_writes",
        (after.descriptor_writes - before.descriptor_writes).to_string(),
    );
    fact(
        &mut facts,
        "rung1_upload_submits",
        (after.upload_submits - before.upload_submits).to_string(),
    );
    fact(
        &mut facts,
        "rung1_staging_delta",
        (after.staging_pool_bytes - before.staging_pool_bytes).to_string(),
    );
    fact(
        &mut facts,
        "rung1_upload_wait_ns_delta",
        (after.upload_blocking_wait_ns - before.upload_blocking_wait_ns).to_string(),
    );
    fact(
        &mut facts,
        "rung1_attach_wall_ms",
        format!("{attach_ms:.3}"),
    );
    assert!(
        texture_delta > 0,
        "the departure must release resident bytes (got delta {texture_delta})"
    );
    assert!(
        after.texture_bytes >= floor,
        "the resident census never drops below the device floor"
    );

    let post_excl = submit_product_frame(&mut renderer, app, excl_aim, true).expect("draws");
    assert_eq!(
        post_excl.bytes, reference_excl.bytes,
        "the identical-visibility law: at the same pose with lot 2 \
         guaranteed outside the frame, the departure and the all-resident \
         reference capture BYTE FOR BYTE"
    );
    fact(&mut facts, "identical_visibility_byte_equal", "true".into());
    let _ = write_evidence_capture(&format!("{tag}-post-departure.rgba"), &post_excl);

    // ---- RUNG 2: the remaining lots are removable too (lots 1, 3) ----
    for (rung, extra_excluded) in [("rung2a", vec![2_usize, 1]), ("rung2b", vec![2, 1, 3])] {
        let (mut shrunk, plan) = product_scene_excluded(&extra_excluded, false);
        shrunk.textures = plan
            .iter()
            .map(|&i| loaded_from_cooked(&cooked, i))
            .collect();
        let before = renderer.allocations();
        renderer
            .attach_program_experimental(shrunk, PerMaterialSamplers)
            .expect("the rung-2 departure attaches");
        let after = renderer.allocations();
        let delta = before.texture_bytes.saturating_sub(after.texture_bytes);
        fact(
            &mut facts,
            &format!("{rung}_texture_delta"),
            delta.to_string(),
        );
        fact(
            &mut facts,
            &format!("{rung}_descriptor_delta"),
            (after.descriptor_sets - before.descriptor_sets).to_string(),
        );
        fact(
            &mut facts,
            &format!("{rung}_descriptor_writes"),
            (after.descriptor_writes - before.descriptor_writes).to_string(),
        );
        fact(
            &mut facts,
            &format!("{rung}_upload_submits"),
            (after.upload_submits - before.upload_submits).to_string(),
        );
        assert!(delta > 0, "every further departure releases bytes");
    }

    // ---- rapid reverse: re-admit the FULL row immediately ----
    let (mut restored, plan) = product_scene_excluded(&[], false);
    restored.textures = plan
        .iter()
        .map(|&i| loaded_from_cooked(&cooked, i))
        .collect();
    renderer
        .attach_program_experimental(restored, PerMaterialSamplers)
        .expect("the rapid reverse re-admits the full row");
    let restored_frame =
        submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
    assert_eq!(
        hex32(&engine_core::sha256::digest(&restored_frame.bytes)),
        *reference_overview,
        "the rapid reverse must restore the all-resident overview BYTE FOR \
         BYTE (the last-good law under fast re-admission)"
    );
    fact(&mut facts, "rapid_reverse_byte_equal", "true".into());

    // ---- failed replacement: corrupt lot 2's SIGN artifact ----
    let sign_index = 2 * SLOT_COUNT + SIGN_SLOT;
    let good_bytes =
        std::fs::read(&cooked.entries[sign_index].artifact).expect("the artifact reads");
    let mut corrupt = good_bytes.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0xFF;
    std::fs::write(&cooked.entries[sign_index].artifact, &corrupt).expect("the corruption writes");
    let refusal = load_cooked_artifact(
        &cooked.entries[sign_index].artifact,
        Some(cooked.entries[sign_index].digest),
    )
    .expect_err("the corrupted artifact must refuse");
    assert!(
        matches!(refusal, CookError::DigestMismatch { .. }),
        "the corrupted lot's artifact must refuse TYPED (got {refusal:?})"
    );
    // The last-good scene (the re-admitted full row) still draws.
    let last_good =
        submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
    assert_eq!(
        hex32(&engine_core::sha256::digest(&last_good.bytes)),
        *reference_overview,
        "the last-good scene must still draw the overview byte-for-byte \
         while the replacement's artifact is corrupt"
    );
    fact(&mut facts, "failed_reload_refusal", "DigestMismatch".into());
    fact(&mut facts, "last_good_byte_equal", "true".into());
    // The heal: restore the good bytes, reload (the retained digest
    // proves the healed artifact is the ORIGINAL one).
    std::fs::write(&cooked.entries[sign_index].artifact, &good_bytes).expect("the heal writes");
    let healed = load_cooked_artifact(
        &cooked.entries[sign_index].artifact,
        Some(cooked.entries[sign_index].digest),
    )
    .expect("the healed artifact reloads");
    let _ = healed;

    // ---- validation + reporting ----
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the ladder must leave validation clean: {:?}",
        renderer.stats().recent_validation
    );
    fact(&mut facts, "validation_errors", "0".into());
    fact(&mut facts, "host_peak_kib", host_peak_label());

    // The machine-readable result line + evidence (timings labeled
    // by the actual device class; the comparison facts never carry them).
    let adapter = format!("{gpu_name} — {device_type}, Vulkan {api_version}");
    println!("PRODUCT: ladder {tag}: adapter {adapter}");
    println!("PRODUCT: ladder {tag} host peak {} KiB", host_peak_label());
    let _ = write_evidence(
        &format!("result-product-ladder-{tag}.json"),
        format!(
            "{}\n",
            json_obj(&[
                ("workload", json_str(&format!("product-ladder-{tag}"))),
                ("adapter", json_str(&adapter)),
                (
                    "build",
                    json_str(if cfg!(debug_assertions) {
                        "debug"
                    } else {
                        "release"
                    }),
                ),
                (
                    "device_note",
                    json_str(device_note(&gpu_name, &device_type))
                ),
                (
                    "facts",
                    json_str(
                        &facts
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join(";")
                    ),
                ),
                ("reference_hashes", json_str(&reference_hashes.join(","))),
            ])
        )
        .as_bytes(),
    );
    facts
}

/// THE RESIDENCY LADDER (the C2 charter item): the measured departure
/// ladder against the all-resident reference — one removable lot then
/// more, the identical-visibility byte law, the rapid reverse, the
/// failed replacement with last-good retention and the heal. TWO full
/// passes must agree on every deterministic fact (the ladder is
/// measured, and its measurements are deterministic).
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn the_lot_residency_ladder_measures_departure_against_the_all_resident_reference() {
    let _guard = sdl_lock();
    let mut app = ShellApp::new(ShellConfig {
        title: "C2 lot residency ladder".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let pass_a = run_ladder(&mut app, "product-ladder-a");
    let pass_b = run_ladder(&mut app, "product-ladder-b");
    assert_eq!(
        deterministic_facts(&pass_a),
        deterministic_facts(&pass_b),
        "the ladder's deterministic facts must reproduce pass for pass \
         (the measurements are deterministic, not approximate; the \
         printed-never-pinned class is excluded by name)"
    );
    println!(
        "PRODUCT: ladder determinism: {} comparable facts, pass A == pass B",
        deterministic_facts(&pass_a).len()
    );
}

// ---- C4 — the check expansion ----

/// Collects the pixels whose center rays hit the lot's sign band,
/// with their UVs (the adjacent-lot visibility + occlusion checks'
/// candidate sets).
fn sign_pixels(lot_x: f32, aim: street::Aim) -> Vec<((u32, u32), [f32; 2])> {
    let mut pixels = Vec::new();
    for y in 8..FRAME_SIZE.1 - 8 {
        for x in 8..FRAME_SIZE.0 - 8 {
            if let Some(uv) = sign_uv_lot(lot_x, aim, (x, y)) {
                pixels.push(((x, y), uv));
            }
        }
    }
    pixels
}

/// The safe pixel among candidates: the largest texel-boundary margin
/// (the demo's own selection rule, over a caller-filtered set).
fn safe_sign_pixel(candidates: &[((u32, u32), [f32; 2])]) -> Option<((u32, u32), [f32; 2], f32)> {
    candidates
        .iter()
        .map(|(pixel, uv)| {
            let margin = {
                let axis = |value: f32, extent: u32| {
                    let texel_space = value * extent as f32 - 0.5;
                    0.5 - (texel_space - texel_space.round()).abs()
                };
                axis(uv[0], SIGN_EXTENT.0).min(axis(uv[1], SIGN_EXTENT.1))
            };
            (*pixel, *uv, margin)
        })
        .max_by(|a, b| a.2.total_cmp(&b.2))
}

/// The served-chain envelope's per-channel tolerance: the LOD blend
/// and the sRGB decode rounding live inside this band; the envelope
/// itself is the hard law.
const ENVELOPE_TOL: u8 = 16;

/// The lit envelope of the lot's WHOLE served chain: the per-channel
/// range of lit colours across EVERY texel of EVERY chain level at
/// the given surface point and eye (the demo's own far-pose law on
/// the product signs). At distance the renderer serves the chain
/// rather than level 0 — legibility at distance is an ENVELOPE claim,
/// never a pixel-exact one (the served level depends on the LOD; the
/// house law never requires pixels the device is not obliged to serve).
fn sign_chain_envelope(
    lot: usize,
    normal: [f32; 3],
    pos: [f32; 3],
    eye: [f32; 3],
) -> [(u8, u8); 4] {
    let face = generated_sign_face(lot);
    let plan = plan_texture_upload(TextureRole::WorldMaterial, SIGN_EXTENT);
    let chain = generate_mip_chain(plan.semantics, ffi_extent(SIGN_EXTENT), &face)
        .expect("the generated sign faces are tightly packed");
    let mut envelope = [(u8::MAX, u8::MIN); 4];
    for level in &chain {
        for texel in level.texels.as_chunks::<4>().0 {
            let lit = lit_pixel(decode_rgb(*texel), normal, pos, eye);
            for channel in 0..4 {
                envelope[channel].0 = envelope[channel].0.min(lit[channel]);
                envelope[channel].1 = envelope[channel].1.max(lit[channel]);
            }
        }
    }
    envelope
}

fn assert_pixel_in_envelope(
    pixel: (u32, u32),
    sampled: [u8; 4],
    envelope: [(u8, u8); 4],
    lot: usize,
) {
    for channel in 0..4 {
        let (lo, hi) = envelope[channel];
        assert!(
            sampled[channel] >= lo.saturating_sub(ENVELOPE_TOL)
                && sampled[channel] <= hi.saturating_add(ENVELOPE_TOL),
            "lot {lot}'s pixel {pixel:?} (sampled {sampled:?}, channel {channel} = {}) must \
             serve the chain envelope [{lo}, {hi}] within the {ENVELOPE_TOL} tolerance",
            sampled[channel]
        );
    }
}

/// THE CHECK EXPANSION (the C4 charter item): occluding props, door
/// access, adjacent visible lots — with structured counters grouped by
/// pose and quality, PPMs for the desktop, and timings kept SEPARATE
/// from validation and readback.
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn the_check_expansion_covers_occluding_props_door_access_and_adjacent_lots() {
    let _guard = sdl_lock();
    let mut app = ShellApp::new(ShellConfig {
        title: "C4 street check expansion".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");

    // The scenes: the row WITHOUT props (the occlusion reference) and
    // WITH props; both cooked to real files, both attached under
    // explicit B (never the default flip).
    let mut plain_scene = product_scene(false);
    let _plain_cooked = cook_program_textures(&mut plain_scene, "product-checks-plain");
    let mut props_scene = product_scene(true);
    let props_cooked = cook_program_textures(&mut props_scene, "product-checks-props");
    assert_eq!(
        props_cooked.unique_identities(),
        15,
        "the props scene adds the three prop kinds to the row's 12 identities"
    );

    // ---- the plain reference at the occlusion pose ----
    // The occlusion witness pose: near-perpendicular to the seam at
    // x = 12 (lamp-1's column), from 25 m out at eye height — the
    // rays to lot 2's sign edge pass THROUGH the lamp's box (the
    // geometry is verified: from this eye the sign point x ≈ 12
    // crosses z = 3.05 at x ≈ 12.04, inside the lamp's 0.18 m span).
    let occlusion_pose = aim_at([12.0, 2.0, 25.0], [12.2, 3.4, 0.0]);
    let mut renderer = fresh_renderer(&mut app);
    let (gpu_name, device_type, api_version) = hardware_of(&renderer);
    renderer
        .attach_program_experimental(plain_scene, PerMaterialSamplers)
        .expect("the plain row attaches");
    for _ in 0..2 {
        let _ = submit_product_frame(&mut renderer, &mut app, occlusion_pose, false);
    }
    let plain_frame =
        submit_product_frame(&mut renderer, &mut app, occlusion_pose, true).expect("draws");

    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "plain row validation: {:?}",
        renderer.stats().recent_validation
    );
    drop(renderer);

    // ---- the props scene at the same pose ----
    // (a fresh renderer: one live scene per renderer — the demo's
    // own per-form pattern)
    let mut props_renderer = fresh_renderer(&mut app);
    props_renderer
        .attach_program_experimental(props_scene, PerMaterialSamplers)
        .expect("the props row attaches under explicit B");
    for _ in 0..2 {
        let _ = submit_product_frame(&mut props_renderer, &mut app, occlusion_pose, false);
    }
    let props_frame =
        submit_product_frame(&mut props_renderer, &mut app, occlusion_pose, true).expect("draws");

    // ---- the occlusion law ----
    // (1) the changed pixels all lie inside the props' projected
    // bounding boxes (the props explain every difference);
    // (2) at least one changed pixel lies on lot 2's sign band (the
    // SEAM lamp occludes the sign itself — the occluding-prop witness);
    // (3) legibility: the sign pixels OUTSIDE every prop's projection
    // still match their oracles (the occlusion is partial, the street
    // stays legible).
    let mut changed = Vec::new();
    for y in 0..FRAME_SIZE.1 {
        for x in 0..FRAME_SIZE.0 {
            let a = plain_frame.pixel_rgba(x, y);
            let b = props_frame.pixel_rgba(x, y);
            if a != b {
                changed.push((x, y));
            }
        }
    }
    assert!(
        !changed.is_empty(),
        "the props must OCCLUDE something at the witness pose (a scene \
         without props must differ — an empty diff would make the check \
         vacuous)"
    );
    let bounds_only: Vec<(u32, u32, u32, u32)> = street_props()
        .iter()
        .filter_map(|prop| collider_pixel_bounds(occlusion_pose, &prop.collider))
        .collect();
    for &(x, y) in &changed {
        let inside = bounds_only
            .iter()
            .copied()
            .any(|(min_x, min_y, max_x, max_y)| {
                x >= min_x.saturating_sub(1)
                    && x <= max_x + 1
                    && y >= min_y.saturating_sub(1)
                    && y <= max_y + 1
            });
        assert!(
            inside,
            "changed pixel ({x},{y}) lies OUTSIDE every prop's projected \
             bounds — an unexplained difference (the props must explain \
             every pixel)"
        );
    }
    // The lamp-over-sign witness: at least one changed pixel whose ray
    // hits lot 2's sign band.
    let sign_pixels_lot2 = sign_pixels(STREET_LOT_PITCH * 2.0, occlusion_pose);
    let sign_pixel_set: std::collections::BTreeSet<(u32, u32)> =
        sign_pixels_lot2.iter().map(|(p, _)| *p).collect();
    let occluded_sign_pixels = changed
        .iter()
        .filter(|(x, y)| sign_pixel_set.contains(&(*x, *y)))
        .count();
    assert!(
        occluded_sign_pixels > 0,
        "the seam lamp must occlude at least one pixel of lot 2's SIGN band \
         (the occluding-prop witness at the seam)"
    );
    let _ = write_evidence_ppm("product-checks-occlusion-plain.ppm", &plain_frame);
    let _ = write_evidence_ppm("product-checks-occlusion-props.ppm", &props_frame);

    // (3) legibility: safe sign pixels outside EVERY prop's projection
    // keep matching their oracles on the PROPS capture.
    let outside_bounds = |x: u32, y: u32| {
        !bounds_only
            .iter()
            .copied()
            .any(|(min_x, min_y, max_x, max_y)| {
                x >= min_x.saturating_sub(1)
                    && x <= max_x + 1
                    && y >= min_y.saturating_sub(1)
                    && y <= max_y + 1
            })
    };
    let mut legibility_checked = 0_usize;
    for lot in 0..PRODUCT_LOTS {
        let centre = STREET_LOT_PITCH * lot as f32;
        let aim = occlusion_pose;
        let candidates: Vec<((u32, u32), [f32; 2])> = sign_pixels(centre, aim)
            .into_iter()
            .filter(|((x, y), _)| outside_bounds(*x, *y))
            .collect();
        let Some((pixel, uv, margin)) = safe_sign_pixel(&candidates) else {
            continue;
        };
        assert!(
            margin >= 0.25,
            "the legibility pixel must keep its texel margin (got {margin})"
        );
        // The distance law: the served-CHAIN envelope (the exact
        // level-0 oracle belongs to the close poses only — at this
        // distance the renderer may serve a derived level).
        let envelope =
            sign_chain_envelope(lot, [0.0, 0.0, 1.0], sign_world_lot(centre, uv), aim.eye);
        let sampled = props_frame.pixel_rgba(pixel.0, pixel.1);
        assert_pixel_in_envelope(pixel, sampled, envelope, lot);
        legibility_checked += 1;
    }
    assert!(
        legibility_checked >= 3,
        "the legibility check must cover at least three lots (got {legibility_checked})"
    );

    // ---- the door access (lot 1's door, from the street) ----
    let door_aim = aim_at([8.0, 1.82, 1.3], [8.0, 1.5, DOOR_Z]);
    let door_frame =
        submit_product_frame(&mut props_renderer, &mut app, door_aim, true).expect("draws");
    let door_candidates = {
        let mut pixels = Vec::new();
        for y in 8..FRAME_SIZE.1 - 8 {
            for x in 8..FRAME_SIZE.0 - 8 {
                if let Some(uv) = door_uv_lot(8.0, door_aim, (x, y)) {
                    pixels.push(((x, y), uv));
                }
            }
        }
        pixels
    };
    let door_safe = door_candidates
        .iter()
        .map(|(pixel, uv)| {
            let margin = {
                let axis = |value: f32, extent: u32| {
                    let texel_space = value * extent as f32 - 0.5;
                    0.5 - (texel_space - texel_space.round()).abs()
                };
                axis(uv[0], DOOR_EXTENT.0).min(axis(uv[1], DOOR_EXTENT.1))
            };
            (*pixel, *uv, margin)
        })
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .expect("the door must be visible from its street pose");
    assert!(door_safe.2 >= 0.25, "the door pixel keeps its texel margin");
    let door_bytes = street_asset(DOOR_EXTENT, SwatchBand::Structure).bytes;
    let door_expected = lit_pixel(
        bilinear_texel(&door_bytes, DOOR_EXTENT, door_safe.1),
        [0.0, 0.0, 1.0],
        door_world_lot(8.0, door_safe.1),
        door_aim.eye,
    );
    let door_sampled = door_frame.pixel_rgba(door_safe.0.0, door_safe.0.1);
    assert!(
        channel_distance(door_sampled, door_expected) <= 2,
        "lot 1's door must be REACHABLE AND LEGIBLE from the street pose \
         (sampled {door_sampled:?} vs expected {door_expected:?})"
    );
    let _ = write_evidence_ppm("product-checks-door-lot1.ppm", &door_frame);

    // ---- adjacent visible lots (lot 2's close-ish pose: lots 1 and 3) ----
    let adjacent_aim = aim_at([16.0, 2.2, 20.0], [16.0, 2.6, 0.0]);
    let adjacent_frame =
        submit_product_frame(&mut props_renderer, &mut app, adjacent_aim, true).expect("draws");
    let mut adjacent_checked = 0_usize;
    for neighbour_lot in [1_usize, 3] {
        let centre = STREET_LOT_PITCH * neighbour_lot as f32;
        let candidates = sign_pixels(centre, adjacent_aim);
        assert!(
            candidates.len() >= 20,
            "neighbour lot {neighbour_lot}'s sign must be VISIBLE at the \
             adjacent pose (got {} pixels)",
            candidates.len()
        );
        let (pixel, uv, margin) =
            safe_sign_pixel(&candidates).expect("the neighbour sign keeps a safe pixel");
        assert!(margin >= 0.25, "the neighbour pixel keeps its margin");
        // The adjacent poses are also distance views: the served-chain
        // envelope is the law (the exact oracle stays with the close
        // and door poses).
        let envelope = sign_chain_envelope(
            neighbour_lot,
            [0.0, 0.0, 1.0],
            sign_world_lot(centre, uv),
            adjacent_aim.eye,
        );
        let sampled = adjacent_frame.pixel_rgba(pixel.0, pixel.1);
        assert_pixel_in_envelope(pixel, sampled, envelope, neighbour_lot);
        adjacent_checked += 1;
    }
    let _ = write_evidence_ppm("product-checks-adjacent.ppm", &adjacent_frame);

    // ---- the own-lot sign close (the demo's close-pose law, product signs) ----
    let close_aim = product_close_pose(2);
    let close_frame =
        submit_product_frame(&mut props_renderer, &mut app, close_aim, true).expect("draws");
    let close_candidates = sign_pixels(STREET_LOT_PITCH * 2.0, close_aim);
    let (close_pixel, close_uv, close_margin) =
        safe_sign_pixel(&close_candidates).expect("lot 2's sign is visible at its close pose");
    assert!(close_margin >= 0.25);
    let close_expected = lit_pixel(
        bilinear_texel(&generated_sign_face(2), SIGN_EXTENT, close_uv),
        [0.0, 0.0, 1.0],
        sign_world_lot(STREET_LOT_PITCH * 2.0, close_uv),
        close_aim.eye,
    );
    let close_sampled = close_frame.pixel_rgba(close_pixel.0, close_pixel.1);
    assert!(
        channel_distance(close_sampled, close_expected) <= 2,
        "lot 2's own sign close oracle must hold on the product row \
         (sampled {close_sampled:?} vs expected {close_expected:?})"
    );
    let _ = write_evidence_ppm("product-checks-close-lot2.ppm", &close_frame);

    // ---- the structured counters: BY POSE and BY QUALITY ----
    let mut counter_rows: Vec<(&str, &str, &str)> = vec![
        ("close-lot2", "sign-oracle", "tolerance2"),
        ("door-lot1", "door-access", "tolerance2"),
        ("adjacent", "neighbour-lot1", "envelope"),
        ("adjacent", "neighbour-lot3", "envelope"),
        ("occlusion", "changed-pixels-inside-prop-bounds", "bbox-law"),
        ("occlusion", "lamp-over-lot2-sign", "diff-witness"),
    ];
    for _ in 0..legibility_checked {
        counter_rows.push(("occlusion", "legibility-pixel", "envelope"));
    }
    for _ in 0..occluded_sign_pixels {
        counter_rows.push(("occlusion", "occluded-sign-pixel", "diff-witness"));
    }
    let mut by_pose: std::collections::BTreeMap<&str, usize> = Default::default();
    let mut by_quality: std::collections::BTreeMap<&str, usize> = Default::default();
    for (pose, _, quality) in &counter_rows {
        *by_pose.entry(pose).or_default() += 1;
        *by_quality.entry(quality).or_default() += 1;
    }
    let pose_summary = by_pose
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",");
    let quality_summary = by_quality
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",");

    // ---- timings SEPARATE from validation: a capture-free loop ----
    let mut cpu_ms = Vec::new();
    for (name, aim) in reference_poses() {
        let started = std::time::Instant::now();
        let _ = submit_product_frame(&mut props_renderer, &mut app, aim, false);
        cpu_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        let _ = name;
    }
    let gpu_stats = props_renderer.stats();
    let gpu_tail = if gpu_stats.gpu_sample_count() > 0 {
        format!(
            "{{\"p50\":{:.2},\"p99\":{:.2},\"samples\":{}}}",
            gpu_stats.gpu_ms_p50(),
            gpu_stats.gpu_ms_p99(),
            gpu_stats.gpu_sample_count()
        )
    } else {
        "{\"samples\":0}".to_string()
    };
    let cpu_p50 = {
        let mut s = cpu_ms.clone();
        s.sort_by(|a, b| a.total_cmp(b));
        s[s.len() / 2]
    };
    let cpu_p99 = {
        let mut s = cpu_ms.clone();
        s.sort_by(|a, b| a.total_cmp(b));
        s[(s.len() as f64 * 0.99).ceil() as usize - 1]
    };

    assert_eq!(
        props_renderer.stats().validation_errors,
        0,
        "the check expansion must leave validation clean: {:?}",
        props_renderer.stats().recent_validation
    );

    let adapter = format!("{gpu_name} — {device_type}, Vulkan {api_version}");
    let result = json_obj(&[
        ("workload", json_str("product-check-expansion")),
        ("adapter", json_str(&adapter)),
        (
            "device_note",
            json_str(device_note(&gpu_name, &device_type)),
        ),
        (
            "build",
            json_str(if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            }),
        ),
        ("counters_by_pose", json_str(&pose_summary)),
        ("counters_by_quality", json_str(&quality_summary)),
        ("changed_pixels", changed.len().to_string()),
        ("occluded_sign_pixels", occluded_sign_pixels.to_string()),
        ("legibility_lots", legibility_checked.to_string()),
        ("adjacent_lots_checked", adjacent_checked.to_string()),
        ("validation_errors", "0".into()),
        (
            "timings",
            json_str(&format!(
                "cpu_ms {{\"p50\":{cpu_p50:.2},\"p99\":{cpu_p99:.2}}}, gpu {gpu_tail}"
            )),
        ),
    ]);
    println!("STREET-RESULT-PRODUCT-CHECKS: {result}");
    let _ = write_evidence("result-product-checks.json", result.as_bytes());
    println!(
        "PRODUCT: checks: occlusion {} changed pixels ({} on lot 2's sign), \
         legibility {legibility_checked} lots, adjacent 2 lots, door 1 lot, \
         close 1 lot; validation 0; host peak {} KiB",
        changed.len(),
        occluded_sign_pixels,
        host_peak_label()
    );
}

// ===================================================================
// C3 — the sign-edit survival matrix (post-A1, disposable data)
// ===================================================================

/// The C3 matrix (DESKTOP-HANDOFF §C.3, preserved as the reproducer in
/// DECISIONS STREET-PRODUCT §3): one sign edit, made through the
/// validate-before-store door that A1 landed, must survive reopen;
/// neighbours and the shared assets stand verified by identity AND
/// pixels; undo, redo, backup, clean restore and an unloaded lot are
/// exercised on the full recovery path. EVERY project this matrix
/// writes is DISPOSABLE — a fresh directory under the test runner's
/// temp dir, removed at the leg's end; nothing new is ever frozen
/// into project data.
///
/// The matrix's one structural truth, pinned rather than assumed:
/// a durable attachment is a journaled REVISION, never an op-stack
/// entry — the journal-recovered undo tail steps over authored
/// moves/creates but expresses no attach step, so the sign edit
/// SURVIVES the undo/redo walk (real rollback belongs to
/// backup/clean-restore, which the backup leg proves in BOTH
/// directions). The edit itself follows the A3 matrix's law: the
/// respray registers as its OWN identity and the object's recorded
/// set grows by the journaled append; the original identity's file
/// stands (the retention floor).
#[cfg(feature = "sqlite")]
mod sign_edit_matrix {
    use std::collections::HashSet;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    use engine_slice::app::{AssetDurability, AssetRef, ProjectService};
    use engine_slice::backup::{backup_campaign, restore_backup, verify_backup};

    /// The non-sign surface slots (the seven identities the whole row
    /// SHARES — the shared-asset substrate of the charter's law).
    pub(super) const SHARED_SLOTS: [usize; 7] = [0, 2, 3, 4, 5, 6, 7];

    /// The fresh-process child's driver variable (the A3 ladder's
    /// pattern: the parent spawns this SAME binary with `--exact` +
    /// this path; the child leg is otherwise a no-op, so the ordinary
    /// matrix run is count-stable).
    const C3_CHILD: &str = "STREET_C3_CHILD";

    /// The monotonic per-process scratch counter (the nonce discipline
    /// the ladder established: parallel threads can draw the same
    /// nanosecond on coarse clocks).
    static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

    /// A DISPOSABLE scratch root — removed at the leg's end (the
    /// "never freeze new project data" law: nothing here outlives the
    /// leg, and nothing here is ever repo state).
    pub(super) fn scratch_root(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock is past the epoch")
            .as_nanos();
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "street-c3-{tag}-{seq}-{nanos}-{}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("the disposable scratch root opens");
        // THE PLATFORM-INVARIANT FORM (the CI portability fold, run
        // 50552999630 — the macOS/Windows g1 class): the binding law's
        // recorded roots canonicalize on the CREATION side (macOS
        // proves it — /var vs /private; Windows proves it — the 8.3
        // runneradmin-vs-short-name class), while the restore
        // destination derives descriptors WITHOUT symlink resolution
        // (location_descriptor's documented stability). A fixture that
        // handed the SAME uncanonicalized root to both doors made them
        // land in different spellings — the law refused a rebind that
        // never happened. Canonicalizing the ONE scratch root at
        // construction keeps every later spelling identical on all
        // three OS — the law stated invariantly in the fixture: NO
        // cfg-gate, NO platform-conditional pass, identical counts
        // everywhere (Linux's canonicalize is an identity on a
        // resolved /tmp, so its assertions — and its pins — stand
        // verbatim; Windows' \\?\-prefixed canonical form rides the
        // FA-20 verbatim-strip policy, ordinary and verbatim spellings
        // of ONE root both restore).
        std::fs::canonicalize(&root).expect("the scratch root resolves to its canonical form")
    }

    /// One authored identity's byte truth + digest truth (the reloads
    /// compare against THESE, never against the store).
    #[derive(Clone)]
    pub(super) struct Identity {
        pub(super) reference: AssetRef,
        pub(super) bytes: Vec<u8>,
        pub(super) digest: String,
    }

    /// One lot's authored art: the held object, its UNIQUE sign, and
    /// the seven shared identities it also references.
    pub(super) struct LotArt {
        pub(super) object: u64,
        pub(super) sign: Identity,
        pub(super) shared: Vec<Identity>,
    }

    pub(super) fn sign_asset(lot: usize) -> TextureAsset {
        TextureAsset {
            bytes: generated_sign_face(lot),
            extent: TextureExtent {
                width: SIGN_EXTENT.0,
                height: SIGN_EXTENT.1,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: None,
        }
    }

    /// The respray: the sign band's signage base with a glyph pass
    /// DISTINCT from [`generated_sign_face`]'s — a different seed
    /// derivation, different multiplier, different threshold AND the
    /// other half of the palette, so the bytes differ by construction
    /// (the matrix ASSERTS the divergence, never assumes it).
    pub(super) fn resprayed_sign_asset(lot: usize) -> TextureAsset {
        let (w, h) = SIGN_EXTENT;
        let mut bytes = street_swatch_base(w, h, SwatchBand::Signage);
        let mut state = 0xD1B54A32D192ED03_u64 ^ (lot as u64 + 7).wrapping_mul(0xBF58476D1CE4E5B9);
        for block_y in 1..h / 2 {
            for block_x in 1..w / 2 - 1 {
                state = state
                    .wrapping_mul(2862933555777941757)
                    .wrapping_add(3037000493);
                if (state >> 59) >= 9 {
                    continue;
                }
                let shade = SWATCH_PALETTE[(state >> 37) as usize % 8];
                let px = 2 * block_x;
                let py = 2 * block_y;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let x = px + dx;
                        let y = py + dy;
                        if x >= w - 1 || y >= h - 1 {
                            continue;
                        }
                        let index = ((y * w + x) * 4) as usize;
                        bytes[index] = shade[0];
                        bytes[index + 1] = shade[1];
                        bytes[index + 2] = shade[2];
                        bytes[index + 3] = 255;
                    }
                }
            }
        }
        TextureAsset {
            bytes,
            extent: TextureExtent {
                width: SIGN_EXTENT.0,
                height: SIGN_EXTENT.1,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: None,
        }
    }

    /// The authoring door's cook (the A3 matrix's own sequence): an
    /// honest source identity over the GENERATED bytes.
    pub(super) fn cook_source(
        source: &TextureAsset,
        name: &str,
    ) -> engine_renderer::cook::CookedAsset {
        let identity = engine_renderer::cook::SourceIdentity {
            name: name.to_owned(),
            license: "generated — no acquired content".to_owned(),
            source_sha256: engine_core::sha256::digest(&source.bytes),
        };
        engine_renderer::cook::cook_asset(source, &identity).expect("the street art cooks")
    }

    /// AUTHOR THE ROW: five lot objects on the street's own lot
    /// offsets, twelve unique identities registered through the A1
    /// door (five unique signs + seven row-shared), each lot holding
    /// its sign and the shared set as journaled attachments.
    pub(super) fn author_row(project_dir: &Path) -> (ProjectService, Vec<LotArt>) {
        let mut project =
            ProjectService::create(project_dir).expect("the disposable project is created");
        let mut shared = Vec::new();
        for slot in SHARED_SLOTS {
            let asset = product_texture(0, slot);
            let cooked = cook_source(&asset, &format!("street-c3 shared slot {slot}"));
            let registered = project
                .register_cooked_texture(&cooked)
                .expect("the shared identity registers through the A1 door");
            assert!(
                matches!(registered.durability, AssetDurability::Published { .. }),
                "the first publication is the staged/verified/atomic door"
            );
            shared.push(Identity {
                reference: registered.reference,
                bytes: asset.bytes,
                digest: hex32(&cooked.digest),
            });
        }
        let mut lots = Vec::new();
        for lot in 0..STREET_LOTS {
            let object = project
                .create_object(
                    format!("Lot {lot}"),
                    [STREET_LOT_PITCH * lot as f32, 0.0, 0.0],
                )
                .expect("the lot object is authored");
            let sign = sign_asset(lot);
            let cooked = cook_source(&sign, &format!("street-c3 sign lot {lot}"));
            let registered = project
                .register_cooked_texture(&cooked)
                .expect("the sign identity registers through the A1 door");
            assert!(
                matches!(registered.durability, AssetDurability::Published { .. }),
                "the sign's first publication is the staged/verified/atomic door"
            );
            let sign = Identity {
                reference: registered.reference,
                bytes: sign.bytes,
                digest: hex32(&cooked.digest),
            };
            for identity in shared.iter().chain(std::iter::once(&sign)) {
                project
                    .attach_asset(object, identity.reference)
                    .expect("the scene acknowledges the reference");
            }
            lots.push(LotArt {
                object,
                sign,
                shared: shared.clone(),
            });
        }
        (project, lots)
    }

    /// The recorded reference set (canonical order, hex) of one held
    /// object — the document's own truth.
    pub(super) fn recorded_refs(project: &ProjectService, object: u64) -> Vec<String> {
        project
            .document()
            .objects()
            .iter()
            .find(|held| held.id == object)
            .expect("the held lot stands in the document")
            .assets
            .iter()
            .map(|recorded| recorded.hash.hex())
            .collect()
    }

    /// The identity law: reload one identity FROM THE STORE ALONE and
    /// byte-compare against the authored truth + digest truth.
    pub(super) fn load_identity(project: &ProjectService, identity: &Identity) {
        let loaded = project
            .read_cooked_texture(&identity.reference)
            .expect("the store reloads the identity");
        assert_eq!(
            loaded.asset.bytes, identity.bytes,
            "the identity's bytes survive the store round trip exactly"
        );
        assert_eq!(
            hex32(&loaded.digest),
            identity.digest,
            "the identity's cook digest survives the store round trip"
        );
    }

    /// THE SIGN EDIT: the respray registers as its OWN identity
    /// (divergence asserted, never assumed) and the object takes it as
    /// the journaled append. Returns the respray's oracle truth.
    pub(super) fn edit_sign(project: &mut ProjectService, lot: usize, lots: &[LotArt]) -> Identity {
        let source = resprayed_sign_asset(lot);
        assert_ne!(
            source.bytes, lots[lot].sign.bytes,
            "the respray's bytes differ from the authored face (anti-vacuity)"
        );
        let cooked = cook_source(&source, &format!("street-c3 respray lot {lot}"));
        let registered = project
            .register_cooked_texture(&cooked)
            .expect("the respray registers as its own identity");
        assert_ne!(
            registered.reference.hash, lots[lot].sign.reference.hash,
            "the respray's envelope identity differs from the original's"
        );
        assert_ne!(
            hex32(&cooked.digest),
            lots[lot].sign.digest,
            "the respray's cook digest differs from the original's"
        );
        project
            .attach_asset(lots[lot].object, registered.reference)
            .expect("the edited lot takes the respray (the journaled append)");
        Identity {
            reference: registered.reference,
            bytes: source.bytes,
            digest: hex32(&cooked.digest),
        }
    }

    /// The journaled-append law: `after` is `before` PLUS exactly the
    /// respray's hex (nothing else moved — the isolation law's set
    /// form).
    fn assert_grows_by(respray: &Identity, before: &[String], after: &[String]) {
        let hex = respray.reference.hash.hex();
        assert_eq!(
            after.len(),
            before.len() + 1,
            "the edit appends exactly one reference"
        );
        let mut rest: Vec<&String> = after.iter().filter(|h| **h != hex).collect();
        rest.sort();
        let mut sorted_before: Vec<&String> = before.iter().collect();
        sorted_before.sort();
        assert_eq!(
            rest, sorted_before,
            "the edit's ONLY effect on the recorded set is the respray's append"
        );
    }

    /// The fresh processes' truth files: every object's recorded set
    /// (canonical order) + one oracle payload per authored identity.
    pub(super) fn write_expectations(root: &Path, project: &ProjectService, oracles: &[Identity]) {
        let mut lines: Vec<String> = Vec::new();
        for object in project.document().objects() {
            let refs: Vec<String> = object
                .assets
                .iter()
                .map(|recorded| recorded.hash.hex())
                .collect();
            lines.push(format!(
                "object {} {}",
                object.id,
                if refs.is_empty() {
                    "-".to_owned()
                } else {
                    refs.join(",")
                }
            ));
        }
        for oracle in oracles {
            let hex = oracle.reference.hash.hex();
            fs::write(root.join(format!("c3-oracle-{hex}")), &oracle.bytes).unwrap();
            lines.push(format!("oracle {hex}"));
        }
        let mut text = lines.join("\n");
        text.push('\n');
        fs::write(root.join("c3-expectations"), text).unwrap();
    }

    /// Spawn ONE fresh process for the matrix (the A3 ladder's
    /// `--exact` + env pattern) — the cross-process reopen witness.
    pub(super) fn spawn_c3_child(root: &Path) {
        let child = Command::new(std::env::current_exe().expect("the test binary path"))
            .args([
                "--exact",
                "sign_edit_matrix::sign_edit_matrix_fresh_child",
                "--nocapture",
            ])
            .env(C3_CHILD, root)
            .output()
            .expect("the fresh-process C3 child spawns");
        println!("{}", String::from_utf8_lossy(&child.stdout));
        assert!(
            child.status.success(),
            "the C3 child failed:\n{}",
            String::from_utf8_lossy(&child.stderr)
        );
    }

    /// One project's backup + verification (the project must be
    /// CLOSED — a live session holding the journal ref refuses).
    pub(super) fn backup_project(project_dir: &Path, backup_dir: &Path) {
        let report = backup_campaign(
            &project_dir.join("store.db"),
            &project_dir.join("journal.t1"),
            backup_dir,
        )
        .expect("the closed project backs up");
        verify_backup(backup_dir).expect("the backup verifies before the restore");
        println!(
            "STREET-C3: a chain of {} records over {} content objects backed up and verified",
            report.summary.records, report.summary.content_objects
        );
    }

    /// CLEAN RESTORE (the write-once journal-root binding's own shape,
    /// the A3 ladder's): the live project moves out of reach and the
    /// rebuild lands at its OWN path — the binding is absolute-path,
    /// so a restore to any other path is a rebind the tool refuses.
    /// The moved original stands beside (evidence preserved, never
    /// repaired in place) until the leg's disposable cleanup.
    pub(super) fn restore_clean(backup_dir: &Path, project_dir: &Path, aside: &Path) {
        if project_dir.exists() {
            fs::rename(project_dir, aside).expect("the live project moves out of reach");
        }
        // The A3 ladder's shape: the rebuilt project lands in an
        // EMPTY (never pre-populated) directory at its own path.
        fs::create_dir(project_dir).expect("the empty target dir is created");
        restore_backup(
            backup_dir,
            &project_dir.join("store.db"),
            &project_dir.join("journal.t1"),
        )
        .expect("the backup restores into the clean root");
    }

    // ---- the legs ------------------------------------------------

    /// LEG 1 — ONE SIGN EDIT SURVIVES REOPEN, with neighbour + shared
    /// isolation on identity, the dedup law, the fresh-process child,
    /// and the pre/post control: the edit's ONLY effect anywhere is
    /// lot 2's journaled append.
    #[test]
    fn the_sign_edit_survives_reopen_with_neighbour_and_shared_isolation() {
        let root = scratch_root("reopen");
        let project_dir = root.join("project");
        let (project, lots) = author_row(&project_dir);

        // THE DEDUP LAW: re-cooking the same source under the SAME
        // identity re-registers the SAME envelope (reimport detection
        // — the store's, never a second file; a DIFFERENT source name
        // is by construction a different envelope, hence a different
        // identity).
        let reuse = project
            .register_cooked_texture(&cook_source(
                &product_texture(0, SHARED_SLOTS[0]),
                "street-c3 shared slot 0",
            ))
            .expect("the re-import registers");
        assert_eq!(reuse.durability, AssetDurability::Reused);
        assert_eq!(reuse.reference, lots[0].shared[0].reference);

        // Every authored identity survives the FIRST close/open.
        project.close().expect("the authored project closes");
        let project = ProjectService::open(&project_dir).expect("the reopen");
        for lot in &lots {
            load_identity(&project, &lot.sign);
        }
        for identity in &lots[0].shared {
            load_identity(&project, identity);
        }
        let before_refs = recorded_refs(&project, lots[2].object);
        let authored_refs: Vec<Vec<String>> = lots
            .iter()
            .map(|lot| recorded_refs(&project, lot.object))
            .collect();
        project.close().expect("the pre-edit project closes");

        // THE SIGN EDIT on lot 2, through the validate-before-store door.
        let mut project = ProjectService::open(&project_dir).expect("the edit reopen");
        let respray = edit_sign(&mut project, 2, &lots);
        assert_grows_by(
            &respray,
            &before_refs,
            &recorded_refs(&project, lots[2].object),
        );
        let mut oracles: Vec<Identity> = lots
            .iter()
            .map(|lot| Identity {
                reference: lot.sign.reference,
                bytes: lot.sign.bytes.clone(),
                digest: lot.sign.digest.clone(),
            })
            .collect();
        oracles.extend(lots[0].shared.iter().cloned());
        oracles.push(Identity {
            reference: respray.reference,
            bytes: respray.bytes.clone(),
            digest: respray.digest.clone(),
        });
        write_expectations(&root, &project, &oracles);
        project.close().expect("the edited project closes");

        // THE FRESH PROCESS: the edited matrix reloads from the store
        // alone (the cross-process survival witness).
        spawn_c3_child(&root);

        // REOPEN: survival + isolation.
        let project = ProjectService::open(&project_dir).expect("the post-edit reopen");
        load_identity(&project, &respray);
        for (lot, refs_before) in lots.iter().zip(&authored_refs) {
            if lot.object == lots[2].object {
                continue;
            }
            assert_eq!(
                recorded_refs(&project, lot.object),
                *refs_before,
                "the neighbours' recorded sets are EXACTLY their authored sets — \
                 the edit touched no other object"
            );
        }
        for identity in &lots[0].shared {
            project
                .verify_asset(&identity.reference)
                .expect("the shared file stands untouched on disk");
            load_identity(&project, identity);
        }
        // The ORIGINAL sign file of the edited lot stands too (the
        // retention floor: history revisions may still reference it).
        load_identity(&project, &lots[2].sign);
        project.close().expect("the post-edit project closes");
        println!(
            "STREET-C3 reopen: the respray survived reopen (identity + child), \
             4 neighbours byte-set-unchanged, 7 shared identities untouched, \
             the original sign retained"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// THE MATRIX'S CHILD HALF (a no-op unless the parent drives it):
    /// every object's recorded set against the expectations, every
    /// oracle identity loaded from the STORE ALONE.
    #[test]
    fn sign_edit_matrix_fresh_child() {
        let Some(root) = std::env::var_os(C3_CHILD).map(PathBuf::from) else {
            return; // the ordinary run: the child leg stays a no-op
        };
        let expectations =
            fs::read_to_string(root.join("c3-expectations")).expect("the expectations exist");
        let project = ProjectService::open(&root.join("project"))
            .expect("the fresh process opens the project");
        let mut references: Vec<AssetRef> = Vec::new();
        let mut sets_checked = 0;
        for line in expectations.lines() {
            if let Some(rest) = line.strip_prefix("object ") {
                let (id, refs) = rest.split_once(' ').expect("the object line");
                let id: u64 = id.parse().expect("the object id");
                let held = project
                    .document()
                    .objects()
                    .iter()
                    .find(|object| object.id == id)
                    .expect("the recorded object stands");
                let recorded: Vec<String> = held.assets.iter().map(|r| r.hash.hex()).collect();
                let expected: Vec<&str> = if refs == "-" {
                    Vec::new()
                } else {
                    refs.split(',').collect()
                };
                assert_eq!(
                    recorded, expected,
                    "object {id}'s canonical reference order survives the journal round trip"
                );
                for reference in held.assets.iter().copied() {
                    if !references.contains(&reference) {
                        references.push(reference);
                    }
                }
                sets_checked += 1;
            }
        }
        let mut loaded = 0;
        for line in expectations.lines() {
            if let Some(hex) = line.strip_prefix("oracle ") {
                let reference = *references
                    .iter()
                    .find(|reference| reference.hash.hex() == hex)
                    .expect("every oracle is referenced by a held object");
                let truth =
                    fs::read(root.join(format!("c3-oracle-{hex}"))).expect("the oracle payload");
                let loaded_texture = project
                    .read_cooked_texture(&reference)
                    .expect("the fresh process loads the identity from the store alone");
                assert_eq!(
                    loaded_texture.asset.bytes, truth,
                    "the identity's bytes reproduce exactly in the fresh process"
                );
                loaded += 1;
            }
        }
        project.close().expect("the child's handle closes");
        println!(
            "STREET-C3-CHILD: {sets_checked} recorded sets, {loaded} identities from the store alone"
        );
    }

    /// LEG 2 — THE UNDO/REDO WALK: the durable edit SURVIVES the
    /// journal-recovered history steps (the pinned structural truth:
    /// an attachment is a revision, never an op — the walk steps the
    /// authored move, never the attach), and the head the walk leaves
    /// stands through another reopen.
    #[test]
    fn the_sign_edit_survives_the_undo_redo_walk_across_reopen() {
        let root = scratch_root("undo-redo");
        let project_dir = root.join("project");
        let (mut project, lots) = author_row(&project_dir);
        let authored_position = [STREET_LOT_PITCH, 0.0, 0.0];
        let moved_position = [STREET_LOT_PITCH + 0.25, 0.0, 0.0];
        project
            .move_object(lots[1].object, moved_position)
            .expect("the authored move journals");
        let respray = edit_sign(&mut project, 2, &lots);
        let respray_hex = respray.reference.hash.hex();
        assert_eq!(
            project.in_session_undo_depth(),
            1,
            "the authored MOVE mints an op-stack entry — the eight-per-lot \
             attachments and the durable edit mint NONE (the structural truth: \
             a durable attachment is a revision, never an op)"
        );
        project.close().expect("the edited project closes");

        let mut project = ProjectService::open(&project_dir).expect("the reopen");
        assert!(
            project.can_undo() && project.in_session_undo_depth() == 0,
            "the journal tail reopens where the op-stack died at close"
        );
        assert!(
            recorded_refs(&project, lots[2].object).contains(&respray_hex),
            "the durable edit stands at the reopened head"
        );
        let step = project.undo().expect("the undo step appends");
        assert!(step.applied, "the walk steps the newest pair op");
        assert_eq!(
            step.translation,
            Some(authored_position),
            "the step restores the authored move's before-value \
             (the attach expresses no step — the edit is not walked back)"
        );
        assert!(
            recorded_refs(&project, lots[2].object).contains(&respray_hex),
            "the sign edit SURVIVES the undo step"
        );
        load_identity(&project, &respray);
        let step = project.redo().expect("the redo step appends");
        assert!(step.applied, "the undone op offers its redo branch");
        assert_eq!(step.translation, Some(moved_position));
        assert!(
            recorded_refs(&project, lots[2].object).contains(&respray_hex),
            "the sign edit SURVIVES the redo step"
        );
        project.close().expect("the walked project closes");

        let project = ProjectService::open(&project_dir).expect("the post-walk reopen");
        assert!(
            recorded_refs(&project, lots[2].object).contains(&respray_hex),
            "the head the walk left (with the durable edit) is the reopened truth"
        );
        assert!(
            !project.can_redo(),
            "redo is the IN-SESSION branch — the reopened head, not a stack, \
             is the durable truth (the honest boundary the walk ships)"
        );
        load_identity(&project, &respray);
        project.close().expect("the post-walk project closes");
        println!(
            "STREET-C3 undo/redo: the durable sign edit survived the recovered walk (undo, redo, reopen)"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// LEG 3 — BACKUP + CLEAN RESTORE in BOTH directions: the post-edit
    /// backup restores the edit into a clean root (survival), and the
    /// pre-edit backup restores the authored state WITHOUT it (the
    /// honest rollback the undo walk deliberately does not provide).
    #[test]
    fn the_sign_edit_survives_backup_and_clean_restore() {
        let root = scratch_root("backup");
        let project_dir = root.join("project");
        let (project, lots) = author_row(&project_dir);
        project.close().expect("the authored project closes");
        let authored_refs: Vec<Vec<String>> = {
            let project = ProjectService::open(&project_dir).expect("the read");
            let refs = lots
                .iter()
                .map(|lot| recorded_refs(&project, lot.object))
                .collect();
            project.close().expect("the read closes");
            refs
        };

        let backup_pre = root.join("backup-pre");
        backup_project(&project_dir, &backup_pre);

        let mut project = ProjectService::open(&project_dir).expect("the edit reopen");
        let respray = edit_sign(&mut project, 2, &lots);
        project.close().expect("the edited project closes");
        let backup_post = root.join("backup-post");
        backup_project(&project_dir, &backup_post);

        // An edit AFTER the post backup — the clean restore must
        // DISCARD it (the restore is a real rollback, never a no-op).
        let mut project = ProjectService::open(&project_dir).expect("the third session");
        let post_backup_edit = edit_sign(&mut project, 3, &lots);
        project.close().expect("the post-backup session closes");

        // CLEAN RESTORE A (survival): the backed-up edit rebuilds into
        // the clean (emptied) root, the post-backup edit is gone.
        restore_clean(
            &backup_post,
            &project_dir,
            &root.join("out-of-reach-edited"),
        );
        let project = ProjectService::open(&project_dir).expect("the restored project opens");
        let refs = recorded_refs(&project, lots[2].object);
        let respray_hex = respray.reference.hash.hex();
        assert!(
            refs.contains(&respray_hex),
            "the restored project carries the backed-up sign edit"
        );
        load_identity(&project, &respray);
        assert!(
            !recorded_refs(&project, lots[3].object)
                .contains(&post_backup_edit.reference.hash.hex()),
            "the clean restore DISCARDS the post-backup edit"
        );
        for identity in lots
            .iter()
            .map(|lot| &lot.sign)
            .chain(lots[0].shared.iter())
        {
            load_identity(&project, identity);
        }
        project.close().expect("the restored-edited project closes");

        // CLEAN RESTORE B (rollback): the pre-edit backup restores the
        // authored state exactly — the edit is ABSENT (this is the
        // rollback path the undo walk deliberately is not).
        restore_clean(
            &backup_pre,
            &project_dir,
            &root.join("out-of-reach-restored"),
        );
        let project = ProjectService::open(&project_dir).expect("the pre-restore opens");
        for (lot, refs) in lots.iter().zip(&authored_refs) {
            assert_eq!(
                recorded_refs(&project, lot.object),
                *refs,
                "the pre-edit restore reproduces the authored record EXACTLY \
                 (the rollback direction is real)"
            );
        }
        for lot in &lots {
            load_identity(&project, &lot.sign);
        }
        project.close().expect("the restored-pre project closes");
        println!(
            "STREET-C3 backup: the edit survived backup/clean-restore; the pre-edit \
             restore rolled it back exactly; the post-backup edit was discarded"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// LEG 4 — THE UNLOADED LOT: lot 4's art is NEVER READ in the
    /// editing session; the edit registers and attaches through the
    /// A1 door regardless (the store never requires the lot loaded),
    /// and the edit survives reopen with the first load on the other
    /// side.
    #[test]
    fn the_sign_edit_survives_reopen_for_a_lot_never_loaded_in_the_editing_session() {
        let root = scratch_root("unloaded");
        let project_dir = root.join("project");
        let (project, lots) = author_row(&project_dir);
        project.close().expect("the authored project closes");

        let mut project = ProjectService::open(&project_dir).expect("the edit reopen");
        let before = recorded_refs(&project, lots[4].object);
        // The session NEVER calls read_cooked_texture on any of lot
        // 4's identities — the edit path below is the first touch.
        let respray = edit_sign(&mut project, 4, &lots);
        assert_grows_by(&respray, &before, &recorded_refs(&project, lots[4].object));
        project.close().expect("the edit session closes");

        let project = ProjectService::open(&project_dir).expect("the reopen");
        let after = recorded_refs(&project, lots[4].object);
        assert!(
            after.contains(&respray.reference.hash.hex()),
            "the unloaded lot's edit survived reopen"
        );
        load_identity(&project, &respray);
        load_identity(&project, &lots[4].sign);
        project.close().expect("the reopened project closes");
        println!(
            "STREET-C3 unloaded lot: lot 4's edit registered, attached and survived without its art ever being loaded in the editing session"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    // ---- the device half ----------------------------------------

    /// Bind the row's program to STORE-LOADED textures: every sign and
    /// every shared surface comes from `read_cooked_texture`, never
    /// from the authoring RAM (the pixels prove the STORE's truth).
    pub(super) fn store_textures(
        project: &ProjectService,
        lots: &[LotArt],
        overrides: &[(usize, AssetRef)],
    ) -> (Vec<TextureAsset>, Vec<(usize, TextureAsset)>) {
        let signs = lots
            .iter()
            .enumerate()
            .map(|(lot, art)| {
                let reference = overrides
                    .iter()
                    .find(|(edited, _)| *edited == lot)
                    .map(|(_, reference)| *reference)
                    .unwrap_or(art.sign.reference);
                project
                    .read_cooked_texture(&reference)
                    .expect("the store reloads the sign")
                    .asset
            })
            .collect();
        let shared = SHARED_SLOTS
            .iter()
            .copied()
            .zip(lots[0].shared.iter())
            .map(|(slot, identity)| {
                (
                    slot,
                    project
                        .read_cooked_texture(&identity.reference)
                        .expect("the store reloads the shared art")
                        .asset,
                )
            })
            .collect();
        (signs, shared)
    }

    pub(super) fn bind_store_textures(
        program: &mut SceneProgram,
        source_plan: &[usize],
        signs: &[TextureAsset],
        shared: &[(usize, TextureAsset)],
    ) {
        for (index, &src) in source_plan.iter().enumerate() {
            let lot = src / SLOT_COUNT;
            let slot = src % SLOT_COUNT;
            program.textures[index] = if slot == SIGN_SLOT {
                signs[lot].clone()
            } else {
                shared
                    .iter()
                    .find(|(bound, _)| *bound == slot)
                    .expect("the shared slot is bound")
                    .1
                    .clone()
            };
        }
    }

    pub(super) fn capture_row(
        renderer: &mut Renderer,
        app: &mut ShellApp,
        aim: street::Aim,
    ) -> CapturedFrame {
        for _ in 0..2 {
            let _ = submit_product_frame(renderer, app, aim, false);
        }
        submit_product_frame(renderer, app, aim, true).expect("the pose draws")
    }

    pub(super) fn changed_pixels(a: &CapturedFrame, b: &CapturedFrame) -> Vec<(u32, u32)> {
        assert_eq!(a.bytes.len(), b.bytes.len(), "the captures share a size");
        let (w, h) = FRAME_SIZE;
        assert_eq!(a.bytes.len(), (w * h * 4) as usize, "the RGBA8 capture law");
        (0..(w * h) as usize)
            .filter(|&index| a.bytes[index * 4..index * 4 + 4] != b.bytes[index * 4..index * 4 + 4])
            .map(|index| ((index as u32) % w, (index as u32) / w))
            .collect()
    }

    /// The 4-neighbour dilation of a sign-band pixel set (the
    /// containment law's boundary allowance — a texel-boundary filter
    /// may bleed exactly one pixel; nothing farther is forgiven).
    pub(super) fn dilate(pixels: &[((u32, u32), [f32; 2])]) -> HashSet<(u32, u32)> {
        let (w, h) = FRAME_SIZE;
        let mut set = HashSet::new();
        for ((x, y), _) in pixels {
            for (dx, dy) in [(0_i64, 0_i64), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (*x as i64 + dx, *y as i64 + dy);
                if nx >= 0 && ny >= 0 && (nx as u32) < w && (ny as u32) < h {
                    set.insert((nx as u32, ny as u32));
                }
            }
        }
        set
    }

    /// The FULL sign-band set at a pose: every pixel whose center ray
    /// hits the band (the 8px ring margin of the C4 `sign_pixels`
    /// sampler is right for legibility sampling — the containment law
    /// is a CONTAINMENT claim and uses every hit, ring included; a
    /// pixel the solver hits at the frame edge may legitimately show
    /// the respray).
    pub(super) fn band_pixels(lot_x: f32, aim: street::Aim) -> Vec<((u32, u32), [f32; 2])> {
        let mut pixels = Vec::new();
        for y in 0..FRAME_SIZE.1 {
            for x in 0..FRAME_SIZE.0 {
                if let Some(uv) = sign_uv_lot(lot_x, aim, (x, y)) {
                    pixels.push(((x, y), uv));
                }
            }
        }
        pixels
    }

    /// THE DEVICE LEG — the pixel half of the matrix: the edit's
    /// changed pixels are CONTAINED to the edited lots' sign bands
    /// (the neighbours' and shared surfaces stand byte-identical);
    /// the neighbours' own sign pixels are byte-identical; the
    /// unloaded lot (4, never loaded in its edit session) renders its
    /// respray when seen; and the backed-up state RESTORES to
    /// byte-identical pixels.
    #[test]
    #[ignore = "requires a Vulkan drawable and validation layer"]
    fn the_sign_edit_matrix_isolates_pixels_to_the_edited_sign() {
        let _guard = sdl_lock();
        let root = scratch_root("pixels");
        let project_dir = root.join("project");
        let (project, lots) = author_row(&project_dir);
        project.close().expect("the authored project closes");

        // PRE: the store is the only texture source (an identity load
        // already proves the bytes; the bind below proves the draw).
        let project = ProjectService::open(&project_dir).expect("the pre reopen");
        let (signs, shared) = store_textures(&project, &lots, &[]);
        project.close().expect("the pre project closes");
        let (mut scene, plan) = product_scene_excluded(&[], false);
        bind_store_textures(&mut scene, &plan, &signs, &shared);

        let mut app = ShellApp::new(ShellConfig {
            title: "C3 sign-edit pixel matrix".into(),
            width: FRAME_SIZE.0,
            height: FRAME_SIZE.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the offscreen shell opens");

        let overview = product_overview_pose();
        let close4 = product_close_pose(4);
        let mut timings: Vec<u128> = Vec::new();

        let mut renderer = fresh_renderer(&mut app);
        let (gpu_name, device_type, _) = hardware_of(&renderer);
        renderer
            .attach_program_experimental(scene, PerMaterialSamplers)
            .expect("the store-bound row attaches under explicit B");
        let t = std::time::Instant::now();
        let pre = capture_row(&mut renderer, &mut app, overview);
        timings.push(t.elapsed().as_millis());
        let t = std::time::Instant::now();
        let pre4 = capture_row(&mut renderer, &mut app, close4);
        timings.push(t.elapsed().as_millis());
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "validation clean pre-edit"
        );
        drop(renderer);

        // THE EDITS (lot 2 and — never loaded here — lot 4) + the
        // backup at the edited state.
        let mut project = ProjectService::open(&project_dir).expect("the edit reopen");
        let respray2 = edit_sign(&mut project, 2, &lots);
        let respray4 = edit_sign(&mut project, 4, &lots);
        project.close().expect("the edited project closes");
        let backup = root.join("backup");
        backup_project(&project_dir, &backup);

        // POST + RESTORED captures, both store-bound.
        let overrides = [(2usize, respray2.reference), (4usize, respray4.reference)];
        let project = ProjectService::open(&project_dir).expect("the post reopen");
        let (signs, shared) = store_textures(&project, &lots, &overrides);
        project.close().expect("the post project closes");
        let (mut scene, plan) = product_scene_excluded(&[], false);
        bind_store_textures(&mut scene, &plan, &signs, &shared);
        let mut renderer = fresh_renderer(&mut app);
        renderer
            .attach_program_experimental(scene, PerMaterialSamplers)
            .expect("the edited row attaches under explicit B");
        let t = std::time::Instant::now();
        let post = capture_row(&mut renderer, &mut app, overview);
        timings.push(t.elapsed().as_millis());
        let t = std::time::Instant::now();
        let post4 = capture_row(&mut renderer, &mut app, close4);
        timings.push(t.elapsed().as_millis());
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "validation clean post-edit"
        );
        drop(renderer);

        // The CLEAN RESTORE beside the live project: the edited store
        // moves out of reach, the rebuild lands at its own path, and
        // the restored project must draw the SAME pixels.
        restore_clean(&backup, &project_dir, &root.join("out-of-reach-edited"));
        let project = ProjectService::open(&project_dir).expect("the restored project opens");
        let (signs, shared) = store_textures(&project, &lots, &overrides);
        project.close().expect("the restored project closes");
        let (mut scene, plan) = product_scene_excluded(&[], false);
        bind_store_textures(&mut scene, &plan, &signs, &shared);
        let mut renderer = fresh_renderer(&mut app);
        renderer
            .attach_program_experimental(scene, PerMaterialSamplers)
            .expect("the restored row attaches under explicit B");
        let restored_frame = capture_row(&mut renderer, &mut app, overview);
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "validation clean restored"
        );
        drop(renderer);

        // ---- the laws ----
        let sign2 = dilate(&band_pixels(STREET_LOT_PITCH * 2.0, overview));
        let sign4 = dilate(&band_pixels(STREET_LOT_PITCH * 4.0, overview));
        let changed = changed_pixels(&pre, &post);
        assert!(
            !changed.is_empty(),
            "the edits change pixels (anti-vacuity)"
        );
        let on_sign2 = changed.iter().filter(|p| sign2.contains(p)).count();
        let on_sign4 = changed.iter().filter(|p| sign4.contains(p)).count();
        assert!(on_sign2 > 0, "the resprayed lot-2 sign is visible (pixels)");
        assert!(on_sign4 > 0, "the unloaded lot's respray renders when seen");
        let outside: Vec<&(u32, u32)> = changed
            .iter()
            .filter(|p| !sign2.contains(p) && !sign4.contains(p))
            .collect();
        assert!(
            outside.is_empty(),
            "the containment law: every changed pixel lies in an edited lot's \
             sign band (+1 boundary allowance) — neighbours and shared surfaces \
             are byte-identical ({outside:?})"
        );
        for neighbour in [0usize, 1, 3] {
            let band = band_pixels(STREET_LOT_PITCH * neighbour as f32, overview);
            assert!(
                !band.is_empty(),
                "the neighbour's sign is visible in the pose"
            );
            for ((x, y), _) in &band {
                let index = ((y * FRAME_SIZE.0 + x) * 4) as usize;
                assert_eq!(
                    pre.bytes[index..index + 4],
                    post.bytes[index..index + 4],
                    "neighbour lot {neighbour}'s sign pixels are byte-identical \
                     across the edit (identity AND pixels)"
                );
            }
        }
        // The unloaded lot's close-pose pair: its band changes where
        // seen; everything else in the frame stands.
        let band4 = dilate(&band_pixels(STREET_LOT_PITCH * 4.0, close4));
        let changed4 = changed_pixels(&pre4, &post4);
        assert!(
            changed4.iter().any(|p| band4.contains(p)),
            "the close pose witnesses lot 4's respray"
        );
        let outside4: Vec<(u32, u32)> = changed4
            .iter()
            .copied()
            .filter(|p| !band4.contains(p))
            .collect();
        assert!(
            outside4.is_empty(),
            "the containment law at the close pose: only lot 4's sign band \
             changed (outside {} pixels {:?})",
            outside4.len(),
            &outside4[..outside4.len().min(8)],
        );
        // The restored state draws BYTE-IDENTICAL pixels (the backup
        // reproduces the drawable truth, not merely the records).
        assert_eq!(
            restored_frame.bytes, post.bytes,
            "the restored project's frame is byte-identical to the edited one"
        );

        let pre_path = write_evidence_ppm("signedit-pre-overview", &pre);
        let post_path = write_evidence_ppm("signedit-post-overview", &post);
        let restored_path = write_evidence_ppm("signedit-restored-overview", &restored_frame);
        let result = json_obj(&[
            ("workload", json_str("sign-edit-survival-matrix")),
            ("adapter", json_str(&format!("{gpu_name} — {device_type}"))),
            (
                "device_note",
                json_str(device_note(&gpu_name, &device_type)),
            ),
            ("changed_overview", changed.len().to_string()),
            ("changed_on_lot2_sign", on_sign2.to_string()),
            ("changed_on_lot4_sign", on_sign4.to_string()),
            ("unchanged_outside_bands", outside.is_empty().to_string()),
            ("changed_outside_bands", outside.len().to_string()),
            ("neighbour_sign_lots_verified", "3".into()),
            ("restored_frame", json_str("byte-identical")),
            ("validation_errors", "0".into()),
            (
                "timings",
                json_str(&format!("capture_ms {:?}", {
                    let mut t = timings.clone();
                    t.sort_unstable();
                    t
                })),
            ),
            (
                "ppms",
                json_str(
                    [pre_path, post_path, restored_path]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(",")
                        .as_str(),
                ),
            ),
        ]);
        println!("STREET-RESULT-SIGNEDIT: {result}");
        let _ = write_evidence("result-signedit.json", result.as_bytes());
        println!(
            "STREET-C3 pixels: {} changed ({} lot 2, {} lot 4, 0 outside), 3 neighbours \
             byte-identical, restored byte-identical, validation 0; host peak {} KiB",
            changed.len(),
            on_sign2,
            on_sign4,
            host_peak_label()
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }
}

// ===================================================================
// R4 — THE BOUNDED SINGLE-SCENE RESIDENCY PROTOTYPE (owner ruling R4,
// residency option B): the C2 ladder's measured gap was the RE-UPLOAD
// — every departure released the unique lot's bytes BUT re-uploaded
// the retained row (descriptor churn 32→24→16, submissions 1/1/1).
// This prototype closes that gap: a `ContentAddressed` renderer keeps
// the retained rows RESIDENT across the departure cycle (the upload
// funnels re-bind identical content instead of re-staging bytes), and
// the ruling's proof law runs in full:
//
//  1. PER-IDENTITY BYTE COUNTERS before any win claim — the panel
//     shows the retained rows' recopy NOT happening (uploads flat)
//     and counts the eviction + the returning row's single re-upload;
//  2. IDENTICAL VISIBLE PIXELS at matched poses — the departure,
//     rapid-reverse, and close poses match an INDEPENDENT legacy
//     (residency-OFF) reference BYTE FOR BYTE (the pixel law, cross-
//     mode), with the PPM digests written as evidence;
//  3. THE CASE LIST — rapid reverse, shared textures, late completion
//     (the re-bind arriving after the refused request, through the
//     transaction's own quarantine/retry), forced failure (the
//     injected re-bind refusal — the previous state stays usable),
//     eviction (the departure releases the exclusive bytes), recovery
//     (evict-then-return = the win path, witnessed with the counters);
//  4. THE PREVIOUS SCENE REMAINS USABLE UNTIL SUCCESS — every failed
//     attempt leaves the live scene drawing byte-identically.
//
// Single scene, bounded (every live residency entry is owned by a
// live generation); the renderer knows no project storage (the policy
// is `engine_slice::app::street_residency`; the mechanism is
// `engine_renderer::residency` + the texture funnels). The sensor
// legs run on the pod's lavapipe (labelled SOFTWARE); the legacy
// reference makes every pixel claim mode-independent.
// ===================================================================

mod residency_prototype {
    use super::*;

    use engine_renderer::residency::{
        ResidencyPreference, ResidencyRecord, ResidencySnapshot, TextureIdentity, trace_snapshot,
    };
    use engine_renderer::textures::texture_identity_for_asset;
    use engine_renderer::{LifecycleFaultSite, RendererError};
    use engine_slice::app::street_residency;

    /// The product row's surface count per lot (the file's own slot
    /// order — the policy's `slots_per_lot`).
    const SLOTS: usize = super::SLOT_COUNT;

    /// The seven SHARED structure identities (lot 0's non-sign slots —
    /// every lot's bytes are the same generated swatch, so lot 0's
    /// instances ARE the row's shared identities).
    const SHARED_SLOTS: [usize; 7] = [0, 2, 3, 4, 5, 6, 7];

    fn fresh_resident_renderer(app: &mut ShellApp) -> Renderer {
        let renderer = Renderer::new(
            app.window(),
            RenderConfig {
                demo_scene: DemoScenePreference::Omitted,
                validation: ValidationPreference::On,
                replace_pipelines: true,
                residency: ResidencyPreference::ContentAddressed,
                ..Default::default()
            },
        )
        .expect("the residency renderer constructs");
        assert!(renderer.stats().validation_active);
        renderer
    }

    /// The row's canonical identity order: the 12 unique identities
    /// (5 lot signs + the 7 shared swatches), first-occurrence order.
    fn product_identities() -> Vec<TextureIdentity> {
        let mut ids: Vec<TextureIdentity> = Vec::new();
        for lot in 0..PRODUCT_LOTS {
            for slot in 0..SLOTS {
                let id = texture_identity_for_asset(&product_texture(lot, slot));
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        assert_eq!(
            ids.len(),
            12,
            "the product row carries 12 unique identities"
        );
        ids
    }

    fn sign_identity(lot: usize) -> TextureIdentity {
        texture_identity_for_asset(&product_texture(lot, SIGN_SLOT))
    }

    fn snapshot() -> ResidencySnapshot {
        trace_snapshot().expect("a residency-mode renderer is live on this thread")
    }

    fn record_of<'a>(
        snapshot: &'a ResidencySnapshot,
        identity: &TextureIdentity,
    ) -> Option<&'a ResidencyRecord> {
        snapshot.records.iter().find(|r| &r.identity == identity)
    }

    /// The panel's product-identity lines in the CANONICAL order (the
    /// deterministic fact form — never the panel's own order).
    fn panel_lines(snapshot: &ResidencySnapshot, ids: &[TextureIdentity]) -> String {
        ids.iter()
            .map(|id| {
                let r =
                    record_of(snapshot, id).unwrap_or_else(|| panic!("the panel must carry {id}"));
                format!(
                    "{}:u{}:c{}:a{}:e{}:eb{}:res{}:rb{}",
                    r.identity.hex(),
                    r.uploads,
                    r.copied_bytes,
                    r.adoptions,
                    r.evictions,
                    r.evicted_bytes,
                    r.resident,
                    r.resident_bytes
                )
            })
            .collect::<Vec<_>>()
            .join(";")
    }

    /// One leg's full panel (every record — the atlas included; the
    /// evidence artifact's panel form).
    fn full_panel(snapshot: &ResidencySnapshot) -> String {
        snapshot
            .records
            .iter()
            .map(|r| {
                format!(
                    "{}:u{}:c{}:a{}:e{}:eb{}:res{}:rb{}",
                    r.identity.hex(),
                    r.uploads,
                    r.copied_bytes,
                    r.adoptions,
                    r.evictions,
                    r.evicted_bytes,
                    r.resident,
                    r.resident_bytes
                )
            })
            .collect::<Vec<_>>()
            .join(";")
    }

    fn number(v: u64) -> String {
        v.to_string()
    }

    /// Runs the master cycle: the cooked product row against an
    /// INDEPENDENT legacy (residency-OFF) reference — the full attach
    /// (dedup + panel), the departure (eviction + the identical-
    /// visibility law), the rapid reverse (the win path: exactly one
    /// re-upload, zero retained recopies) — and returns the
    /// deterministic fact set. The A==B comparison is the caller's.
    fn run_master_cycle(app: &mut ShellApp, tag: &str) -> Vec<(String, String)> {
        let mut facts: Vec<(String, String)> = Vec::new();
        let fact = |facts: &mut Vec<(String, String)>, key: &str, value: String| {
            facts.push((key.to_string(), value));
        };
        let ids = product_identities();
        let shared: Vec<TextureIdentity> = SHARED_SLOTS
            .iter()
            .map(|&slot| texture_identity_for_asset(&product_texture(0, slot)))
            .collect();
        let sign2 = sign_identity(2);

        // ---- the cooked row (the real-files story, one source) ----
        let mut cooked_scene = product_scene(false);
        let cooked = cook_program_textures(&mut cooked_scene, tag);
        fact(
            &mut facts,
            "unique_identities",
            cooked.unique_identities().to_string(),
        );
        assert_eq!(cooked.unique_identities(), 12);

        // The identical-visibility exclusion pose (the ladder's own
        // deterministic selection: lot 2 GUARANTEED outside the frame).
        let excl_candidates = [
            ("east-look", aim_at([22.0, 2.5, 3.0], [44.0, 2.0, 3.4])),
            ("down-row-west", aim_at([38.0, 1.8, 5.0], [4.0, 2.2, 1.0])),
        ];
        let excl_aim = excl_candidates
            .iter()
            .find(|(_, aim)| lot_outside_frame(*aim, 2))
            .expect("a candidate pose must exclude lot 2")
            .1;

        // ---- the INDEPENDENT legacy reference (residency OFF) ----
        // (the pixel law's oracle: the mechanism must not move a single
        // pixel — the legacy renderer draws the row the landed way.)
        let mut legacy = fresh_renderer(app);
        let (gpu_name, device_type, api_version) = hardware_of(&legacy);
        let (mut legacy_scene, legacy_plan) = product_scene_excluded(&[], false);
        legacy_scene.textures = legacy_plan
            .iter()
            .map(|&i| loaded_from_cooked(&cooked, i))
            .collect();
        legacy
            .attach_program_experimental(legacy_scene, PerMaterialSamplers)
            .expect("the legacy reference attaches");
        for _ in 0..2 {
            let _ = submit_product_frame(&mut legacy, app, product_overview_pose(), false);
        }
        let legacy_overview =
            submit_product_frame(&mut legacy, app, product_overview_pose(), true).expect("draws");
        let legacy_excl = submit_product_frame(&mut legacy, app, excl_aim, true).expect("draws");
        let legacy_close2 =
            submit_product_frame(&mut legacy, app, product_close_pose(2), true).expect("draws");
        let legacy_texture_bytes = legacy.allocations().texture_bytes;
        fact(
            &mut facts,
            "legacy_reference_texture_bytes",
            number(legacy_texture_bytes),
        );
        drop(legacy);

        // ---- the RESIDENT renderer (the prototype) ----
        let mut renderer = fresh_resident_renderer(app);
        let floor = renderer.allocations().texture_bytes;
        let (mut full_scene, full_plan) = product_scene_excluded(&[], false);
        let full_row_loaded: Vec<TextureAsset> = full_plan
            .iter()
            .map(|&i| loaded_from_cooked(&cooked, i))
            .collect();
        full_scene.textures = full_row_loaded.clone();
        renderer
            .attach_program_experimental(full_scene, PerMaterialSamplers)
            .expect("the full row attaches under residency");
        for _ in 0..2 {
            let _ = submit_product_frame(&mut renderer, app, product_overview_pose(), false);
        }

        // ---- PHASE A: the full attach — one upload per identity ----
        let snap_a = snapshot();
        for id in &ids {
            let r = record_of(&snap_a, id).expect("every identity registered at the full attach");
            assert_eq!(
                r.uploads, 1,
                "identity {} must upload EXACTLY ONCE at the full attach (the 40-entry \
                 table dedups to the 12 identities — the in-attach sharing law)",
                r.identity
            );
            assert!(r.copied_bytes > 0, "the upload stages bytes");
            assert!(r.resident, "the identity is resident after the attach");
            assert_eq!(r.evictions, 0);
        }
        for id in &shared {
            let r = record_of(&snap_a, id).unwrap();
            assert_eq!(
                r.adoptions, 4,
                "the shared identity {} re-binds for its four further users (five users: \
                 one upload + four re-binds)",
                r.identity
            );
        }
        for lot in 0..PRODUCT_LOTS {
            let r = record_of(&snap_a, &sign_identity(lot)).unwrap();
            assert_eq!(r.adoptions, 0, "each unique sign uploads once");
        }
        fact(&mut facts, "phase_a_uploads_all_one", "true".into());
        fact(&mut facts, "phase_a_shared_adoptions_four", "true".into());
        let phase_a_bytes = renderer.allocations().texture_bytes;
        fact(&mut facts, "phase_a_texture_bytes", number(phase_a_bytes));
        assert!(
            phase_a_bytes < legacy_texture_bytes,
            "the content-addressed attach's resident footprint ({} B) must stay UNDER the \
             legacy reference's ({} B) — the in-attach dedup is real",
            phase_a_bytes,
            legacy_texture_bytes
        );
        fact(&mut facts, "phase_a_dedup_under_legacy", "true".into());
        fact(&mut facts, "panel_a", panel_lines(&snap_a, &ids));

        // ---- PHASE B: the departure (lot 2 out — exclusive bytes leave) ----
        let split = street_residency::departure_retention(&full_row_loaded, SLOTS, &[2]);
        assert_eq!(
            split.retained.len(),
            11,
            "the row stays resident (11 identities)"
        );
        assert_eq!(
            split.evicted,
            vec![sign2],
            "only lot 2's exclusive sign leaves"
        );
        assert!(split.retained.contains(&sign_identity(0)));
        for id in &shared {
            assert!(
                split.retained.contains(id),
                "the shared identity stays resident"
            );
        }
        fact(
            &mut facts,
            "policy_retained_identities",
            split.retained.len().to_string(),
        );
        fact(
            &mut facts,
            "policy_evicted_identities",
            split
                .evicted
                .iter()
                .map(|id| id.hex())
                .collect::<Vec<_>>()
                .join(","),
        );

        let (mut departed_scene, departed_plan) = product_scene_excluded(&[2], false);
        departed_scene.textures = departed_plan
            .iter()
            .map(|&i| loaded_from_cooked(&cooked, i))
            .collect();
        let before_b = renderer.allocations();
        let attach_started = std::time::Instant::now();
        renderer
            .attach_program_experimental(departed_scene, PerMaterialSamplers)
            .expect("the departure attaches");
        let attach_ms = attach_started.elapsed().as_secs_f64() * 1000.0;
        let after_b = renderer.allocations();
        let released = before_b.texture_bytes.saturating_sub(after_b.texture_bytes);
        fact(&mut facts, "phase_b_released_bytes", number(released));
        assert!(released > 0, "the departure releases the exclusive bytes");
        assert!(
            after_b.texture_bytes >= floor,
            "never below the device floor"
        );

        let snap_b = snapshot();
        let r_sign = record_of(&snap_b, &sign2).expect("the sign identity is on the panel");
        assert_eq!(
            r_sign.evictions, 1,
            "the departure evicts the exclusive identity once"
        );
        assert!(r_sign.evicted_bytes > 0, "the eviction carries its bytes");
        assert!(!r_sign.resident, "the evicted identity is not resident");
        assert_eq!(
            released, r_sign.evicted_bytes,
            "the census release IS the eviction ledger's bytes (the mode-ON census \
             counts every resident image exactly once — the two independent \
             accountings agree)"
        );
        assert_eq!(
            r_sign.uploads, 1,
            "THE RULING'S LAW: the departed row's eviction recopies NOTHING (one upload \
             from the full attach, zero growth here)"
        );
        let copied_a = record_of(&snap_a, &sign2).unwrap().copied_bytes;
        assert_eq!(
            r_sign.copied_bytes, copied_a,
            "no new staging bytes for the evicted identity"
        );
        for id in &split.retained {
            let r = record_of(&snap_b, id).unwrap();
            assert!(
                r.resident,
                "the retained row stays RESIDENT across the departure"
            );
            assert_eq!(
                r.uploads, 1,
                "retained identity {}: ZERO recopy across the departure",
                r.identity
            );
            let a_adoptions = record_of(&snap_a, id).unwrap().adoptions;
            assert!(
                r.adoptions > a_adoptions,
                "retained identity {} re-binds at the departure",
                r.identity
            );
            assert_eq!(r.evictions, 0);
        }
        let nonresident: Vec<TextureIdentity> = ids
            .iter()
            .filter(|id| !record_of(&snap_b, id).unwrap().resident)
            .copied()
            .collect();
        assert_eq!(
            nonresident, split.evicted,
            "the panel's non-resident set IS the policy's eviction set"
        );
        fact(&mut facts, "panel_b", panel_lines(&snap_b, &ids));

        // ---- the identical-visibility law (cross-mode, byte for byte) ----
        let post_excl = submit_product_frame(&mut renderer, app, excl_aim, true).expect("draws");
        assert_eq!(
            post_excl.bytes, legacy_excl.bytes,
            "the pixel law: at the pose with lot 2 GUARANTEED outside the frame, the \
             departure state (residency ON) and the legacy reference (OFF) capture BYTE \
             FOR BYTE — the mechanism moves no pixel"
        );
        fact(&mut facts, "identical_visibility_byte_equal", "true".into());
        if let Some(digest) = write_evidence_ppm(&format!("{tag}-post-departure.ppm"), &post_excl) {
            fact(&mut facts, "ppm_post_departure_digest", digest);
        }
        let _ = write_evidence_capture(&format!("{tag}-post-departure.rgba"), &post_excl);

        // ---- PHASE C: the rapid reverse (the win path) ----
        let (mut restored_scene, restored_plan) = product_scene_excluded(&[], false);
        restored_scene.textures = restored_plan
            .iter()
            .map(|&i| loaded_from_cooked(&cooked, i))
            .collect();
        renderer
            .attach_program_experimental(restored_scene, PerMaterialSamplers)
            .expect("the rapid reverse re-admits the full row");
        let snap_c = snapshot();
        let r_sign_c = record_of(&snap_c, &sign2).unwrap();
        assert_eq!(
            r_sign_c.uploads, 2,
            "the returning row re-uploads EXACTLY ONCE (the recovery path — counted)"
        );
        assert_eq!(
            r_sign_c.copied_bytes,
            copied_a * 2,
            "the re-upload stages exactly the identity's own byte payload again"
        );
        assert!(r_sign_c.resident, "the returned row is resident again");
        assert_eq!(r_sign_c.evictions, 1, "the eviction count carries over");
        let mut reuploaded: Vec<TextureIdentity> = Vec::new();
        for id in &ids {
            let r = record_of(&snap_c, id).unwrap();
            let a = record_of(&snap_a, id).unwrap();
            if r.uploads > a.uploads {
                reuploaded.push(*id);
            }
        }
        assert_eq!(
            reuploaded,
            vec![sign2],
            "EXACTLY ONE identity re-uploads across the rapid reverse (the eviction's own) \
             — every retained row re-bound with ZERO recopies (the ruling's win, counted)"
        );
        for id in &split.retained {
            if *id == sign2 {
                continue;
            }
            let r = record_of(&snap_c, id).unwrap();
            assert_eq!(
                r.uploads, 1,
                "retained identity {}: still zero recopies",
                r.identity
            );
        }
        fact(&mut facts, "phase_c_recopies_of_retained", "0".into());
        fact(
            &mut facts,
            "phase_c_reuploaded_identities",
            reuploaded
                .iter()
                .map(|id| id.hex())
                .collect::<Vec<_>>()
                .join(","),
        );
        fact(&mut facts, "panel_c", panel_lines(&snap_c, &ids));

        let restored_overview =
            submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
        assert_eq!(
            hex32(&engine_core::sha256::digest(&restored_overview.bytes)),
            hex32(&engine_core::sha256::digest(&legacy_overview.bytes)),
            "the rapid reverse restores the all-resident overview BYTE FOR BYTE"
        );
        fact(&mut facts, "rapid_reverse_byte_equal", "true".into());
        if let Some(digest) = write_evidence_ppm(
            &format!("{tag}-rapid-reverse-overview.ppm"),
            &restored_overview,
        ) {
            fact(&mut facts, "ppm_rapid_reverse_digest", digest);
        }
        let restored_close2 =
            submit_product_frame(&mut renderer, app, product_close_pose(2), true).expect("draws");
        assert_eq!(
            restored_close2.bytes, legacy_close2.bytes,
            "the close-pose law: the re-uploaded sign's pixels match the legacy reference \
             byte for byte (the surface the eviction touched is pixel-exact)"
        );
        fact(&mut facts, "close_pose_byte_equal", "true".into());
        if let Some(digest) =
            write_evidence_ppm(&format!("{tag}-rapid-reverse-close2.ppm"), &restored_close2)
        {
            fact(&mut facts, "ppm_close_pose_digest", digest);
        }

        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "the prototype must leave validation clean: {:?}",
            renderer.stats().recent_validation
        );
        fact(&mut facts, "validation_errors", "0".into());

        // ---- the evidence (printed-never-compared extras ride along) ----
        let adapter = format!("{gpu_name} — {device_type}, Vulkan {api_version}");
        println!("PRODUCT: residency {tag}: adapter {adapter}");
        println!(
            "PRODUCT: residency {tag} host peak {} KiB",
            host_peak_label()
        );
        println!(
            "PRODUCT: residency {tag}: departure attach {attach_ms:.3} ms (software-device \
             observable)"
        );
        let _ = write_evidence(
            &format!("result-product-residency-{tag}.json"),
            format!(
                "{}\n",
                json_obj(&[
                    ("workload", json_str(&format!("product-residency-{tag}"))),
                    ("adapter", json_str(&adapter)),
                    (
                        "build",
                        json_str(if cfg!(debug_assertions) {
                            "debug"
                        } else {
                            "release"
                        }),
                    ),
                    (
                        "device_note",
                        json_str(device_note(&gpu_name, &device_type))
                    ),
                    ("attach_wall_ms", json_str(&format!("{attach_ms:.3}"))),
                    ("host_peak_kib", json_str(&host_peak_label())),
                    (
                        "facts",
                        json_str(
                            &facts
                                .iter()
                                .map(|(k, v)| format!("{k}={v}"))
                                .collect::<Vec<_>>()
                                .join(";")
                        ),
                    ),
                    ("panel_full", json_str(&full_panel(&snapshot())),),
                    (
                        "reference_hashes",
                        json_str(
                            &[
                                hex32(&engine_core::sha256::digest(&legacy_overview.bytes)),
                                hex32(&engine_core::sha256::digest(&legacy_excl.bytes)),
                                hex32(&engine_core::sha256::digest(&legacy_close2.bytes)),
                            ]
                            .join(",")
                        ),
                    ),
                ])
            )
            .as_bytes(),
        );
        facts
    }

    /// THE WIN PATH (the ruling's proof law, in full): the master
    /// cycle runs TWICE and every deterministic fact — the counter
    /// panels included — must reproduce pass for pass.
    #[test]
    #[ignore = "requires a Vulkan drawable and validation layer"]
    fn the_residency_prototype_closes_the_re_upload_gap_with_per_identity_counters() {
        let _guard = sdl_lock();
        let mut app = ShellApp::new(ShellConfig {
            title: "R4 residency prototype".into(),
            width: FRAME_SIZE.0,
            height: FRAME_SIZE.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the offscreen shell opens");
        let pass_a = run_master_cycle(&mut app, "residency-a");
        let pass_b = run_master_cycle(&mut app, "residency-b");
        assert_eq!(
            pass_a, pass_b,
            "the prototype's deterministic facts (the counter panels included) must \
             reproduce pass for pass"
        );
        println!(
            "PRODUCT: residency determinism: {} facts, pass A == pass B",
            pass_a.len()
        );
    }

    /// Runs the failure cycle: forced failure (the injected re-bind
    /// refusal), late completion (the drain timeout → quarantine →
    /// the retry's reconciliation), and the recovery behind both —
    /// every failed attempt leaves the live scene drawing
    /// byte-identically (the previous scene remains usable until
    /// success). Returns the deterministic fact set.
    fn run_failure_cycle(app: &mut ShellApp, tag: &str) -> Vec<(String, String)> {
        let mut facts: Vec<(String, String)> = Vec::new();
        let fact = |facts: &mut Vec<(String, String)>, key: &str, value: String| {
            facts.push((key.to_string(), value));
        };
        let ids = product_identities();
        let sign2 = sign_identity(2);

        let mut cooked_scene = product_scene(false);
        let cooked = cook_program_textures(&mut cooked_scene, tag);

        let mut renderer = fresh_resident_renderer(app);
        let attach = |renderer: &mut Renderer, excluded: &[usize]| {
            let (mut scene, plan) = product_scene_excluded(excluded, false);
            scene.textures = plan
                .iter()
                .map(|&i| loaded_from_cooked(&cooked, i))
                .collect();
            renderer.attach_program_experimental(scene, PerMaterialSamplers)
        };

        // ---- the baseline: full row resident ----
        attach(&mut renderer, &[]).expect("the baseline full row attaches");
        for _ in 0..2 {
            let _ = submit_product_frame(&mut renderer, app, product_overview_pose(), false);
        }
        let baseline =
            submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
        let baseline_digest = hex32(&engine_core::sha256::digest(&baseline.bytes));
        fact(
            &mut facts,
            "baseline_overview_digest",
            baseline_digest.clone(),
        );

        // ---- the departure (lot 2 out — its sign evicted) ----
        attach(&mut renderer, &[2]).expect("the departure attaches");
        let departed_a =
            submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
        let departed_b =
            submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
        assert_eq!(
            departed_a.bytes, departed_b.bytes,
            "the departed scene redraws deterministically"
        );
        let departed_digest = hex32(&engine_core::sha256::digest(&departed_a.bytes));
        fact(&mut facts, "departure_digest", departed_digest);
        let snap_dep = snapshot();
        let r = record_of(&snap_dep, &sign2).unwrap();
        assert_eq!(r.evictions, 1);
        assert_eq!(r.uploads, 1, "the departure recopies nothing");

        // ---- (a) FORCED FAILURE: the injected re-bind refusal ----
        renderer.inject_lifecycle_fault(LifecycleFaultSite::ResidencyRebind, 1);
        let refusal = attach(&mut renderer, &[]).expect_err("the injected re-bind refusal fires");
        let RendererError::InjectedFault(message) = &refusal else {
            panic!("the forced failure must surface the TYPED injection (got {refusal:?})");
        };
        assert!(
            message.contains("ResidencyRebind"),
            "the refusal names the residency re-bind site (got {message})"
        );
        fact(
            &mut facts,
            "forced_failure_refusal",
            json_str(&format!("{refusal:?}")),
        );
        let snap_fail = snapshot();
        let r = record_of(&snap_fail, &sign2).unwrap();
        assert_eq!(
            r.uploads, 1,
            "the failing re-bind stages NOTHING (the refusal fires before any copy)"
        );
        assert_eq!(
            r.evictions, 1,
            "the residency state is untouched by the failure"
        );
        fact(&mut facts, "forced_failure_zero_recopies", "true".into());
        let post_fail =
            submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
        assert_eq!(
            post_fail.bytes, departed_a.bytes,
            "THE PREVIOUS SCENE REMAINS USABLE: after the failed re-admission the \
             departed scene still draws BYTE FOR BYTE (no torn, missing, or blocked state)"
        );
        fact(
            &mut facts,
            "forced_failure_previous_state_byte_equal",
            "true".into(),
        );
        if let Some(digest) =
            write_evidence_ppm(&format!("{tag}-forced-failure-previous.ppm"), &post_fail)
        {
            fact(&mut facts, "ppm_forced_failure_digest", digest);
        }
        // The retry (the one-shot plan consumed): the re-admission lands.
        attach(&mut renderer, &[])
            .expect("the retried re-admission lands (the one-shot plan is consumed)");
        let snap_retry = snapshot();
        let r = record_of(&snap_retry, &sign2).unwrap();
        assert_eq!(
            r.uploads, 2,
            "the retried re-admission re-uploads the sign once"
        );
        assert_eq!(r.evictions, 1);
        let recovered =
            submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
        assert_eq!(
            hex32(&engine_core::sha256::digest(&recovered.bytes)),
            baseline_digest,
            "after the forced failure the restored row draws the baseline BYTE FOR BYTE"
        );
        fact(
            &mut facts,
            "forced_failure_recovery_byte_equal",
            "true".into(),
        );

        // ---- (b) LATE COMPLETION: the drain timeout → quarantine ----
        attach(&mut renderer, &[2]).expect("the second departure attaches");
        let snap_dep2 = snapshot();
        assert_eq!(record_of(&snap_dep2, &sign2).unwrap().evictions, 2);
        let departed2 =
            submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
        assert_eq!(
            departed2.bytes, departed_a.bytes,
            "the departed scene is deterministic across departures"
        );

        renderer.inject_lifecycle_fault(LifecycleFaultSite::StagingDrainTimeout, 1);
        let timeout = attach(&mut renderer, &[]).expect_err("the armed drain timeout fires");
        assert!(
            format!("{timeout:?}").contains("StagingDrainTimeout"),
            "the refusal carries the drain-timeout site (got {timeout:?})"
        );
        fact(
            &mut facts,
            "late_completion_refusal",
            json_str(&format!("{timeout:?}")),
        );
        // The mid-quarantine census: the staged re-upload IS counted
        // (its bytes were staged and copied — the honest ledger), and
        // its entry rides the ticket (the in-flight destination rule —
        // never destroyed before the fence signals).
        let snap_quarantine = snapshot();
        let r = record_of(&snap_quarantine, &sign2).unwrap();
        assert_eq!(
            r.uploads, 3,
            "the timed-out attempt's staged upload is COUNTED (its copies happened)"
        );
        assert!(
            r.resident,
            "the staged entry rides the ticket (the in-flight destination rule — \
             the residency state is not destroyed early)"
        );
        fact(
            &mut facts,
            "mid_quarantine_staged_upload_counted",
            "true".into(),
        );
        let post_timeout =
            submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
        assert_eq!(
            post_timeout.bytes, departed2.bytes,
            "THE PREVIOUS SCENE REMAINS USABLE through the quarantine: the departed \
             scene still draws BYTE FOR BYTE"
        );
        fact(
            &mut facts,
            "late_completion_previous_state_byte_equal",
            "true".into(),
        );
        if let Some(digest) = write_evidence_ppm(
            &format!("{tag}-late-completion-previous.ppm"),
            &post_timeout,
        ) {
            fact(&mut facts, "ppm_late_completion_digest", digest);
        }

        // The retry: the reconciliation releases the quarantine (the
        // real fence has signaled — the fault was a timeout, not a
        // stuck fence), the staged entry evicts at its last reference,
        // and the rebuild re-uploads the sign exactly once more.
        let mut attempts = 0usize;
        loop {
            attempts += 1;
            assert!(
                attempts <= 32,
                "the quarantine must reconcile (the retry refuses typed while in flight)"
            );
            let outcome = attach(&mut renderer, &[]);
            match outcome {
                Ok(_) => break,
                Err(error) => {
                    let text = format!("{error:?}");
                    assert!(
                        text.contains("still in flight"),
                        "unexpected retry refusal: {text}"
                    );
                }
            }
        }
        println!(
            "PRODUCT: residency {tag}: quarantine reconciled after {attempts} attempt(s) \
             (printed-never-compared)"
        );
        let snap_final = snapshot();
        let r = record_of(&snap_final, &sign2).unwrap();
        assert_eq!(
            r.uploads, 4,
            "the sign's whole cycle: baseline + forced-failure retry + timed-out staging + \
             reconciled re-upload — every copy COUNTED, none silent"
        );
        assert_eq!(
            r.evictions, 3,
            "three evictions (two departures + the quarantine's staged release)"
        );
        assert!(r.resident, "the recovered row is resident");
        let reconciled =
            submit_product_frame(&mut renderer, app, product_overview_pose(), true).expect("draws");
        assert_eq!(
            hex32(&engine_core::sha256::digest(&reconciled.bytes)),
            baseline_digest,
            "late completion: the re-bind arriving after the request restores the \
             baseline BYTE FOR BYTE"
        );
        fact(
            &mut facts,
            "late_completion_recovery_byte_equal",
            "true".into(),
        );
        fact(&mut facts, "panel_final", panel_lines(&snap_final, &ids));

        // Every retained identity: zero recopies across the whole cycle
        // (the uploads baseline + the two reconciled rebuild re-binds only).
        for id in &ids {
            if *id == sign2 {
                continue;
            }
            let r = record_of(&snap_final, id).unwrap();
            let dep = record_of(&snap_dep, id).unwrap();
            assert_eq!(
                r.uploads, dep.uploads,
                "retained identity {}: the failure/quarantine cycle recopies NOTHING",
                r.identity
            );
            assert!(r.resident, "the retained row survives the whole cycle");
        }

        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "the failure cycle must leave validation clean: {:?}",
            renderer.stats().recent_validation
        );
        fact(&mut facts, "validation_errors", "0".into());

        let (gpu_name, device_type, api_version) = hardware_of(&renderer);
        let adapter = format!("{gpu_name} — {device_type}, Vulkan {api_version}");
        println!("PRODUCT: residency-failure {tag}: adapter {adapter}");
        println!(
            "PRODUCT: residency-failure {tag} host peak {} KiB",
            host_peak_label()
        );
        let _ = write_evidence(
            &format!("result-product-residency-failure-{tag}.json"),
            format!(
                "{}\n",
                json_obj(&[
                    (
                        "workload",
                        json_str(&format!("product-residency-failure-{tag}"))
                    ),
                    ("adapter", json_str(&adapter)),
                    (
                        "device_note",
                        json_str(device_note(&gpu_name, &device_type))
                    ),
                    ("host_peak_kib", json_str(&host_peak_label())),
                    (
                        "facts",
                        json_str(
                            &facts
                                .iter()
                                .map(|(k, v)| format!("{k}={v}"))
                                .collect::<Vec<_>>()
                                .join(";")
                        ),
                    ),
                    ("panel_full", json_str(&full_panel(&snapshot()))),
                ])
            )
            .as_bytes(),
        );
        facts
    }

    /// THE CASE LIST'S FAILURE ARMS (the ruling's items 3–4): the
    /// forced failure leaves the previous state usable; the late
    /// completion rides the transaction's own quarantine/retry; the
    /// recovery behind both is byte-exact AND counted. TWO passes must
    /// agree on every deterministic fact.
    #[test]
    #[ignore = "requires a Vulkan drawable and validation layer"]
    fn the_residency_prototype_witnesses_forced_failure_late_completion_and_recovery() {
        let _guard = sdl_lock();
        let mut app = ShellApp::new(ShellConfig {
            title: "R4 residency failure cycle".into(),
            width: FRAME_SIZE.0,
            height: FRAME_SIZE.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the offscreen shell opens");
        let pass_a = run_failure_cycle(&mut app, "residency-failure-a");
        let pass_b = run_failure_cycle(&mut app, "residency-failure-b");
        assert_eq!(
            pass_a, pass_b,
            "the failure cycle's deterministic facts must reproduce pass for pass"
        );
        println!(
            "PRODUCT: residency-failure determinism: {} facts, pass A == pass B",
            pass_a.len()
        );
    }
}

// ===================================================================
// PRODUCT INTEGRATION (wave 3) — the DEVICE legs: the real example
// geometry's RECORDED COLLISION ROUTE drawn on the product row, with
// the original gallery poses retained (their definitions and the
// frozen batteries unmoved — this module ADDS the integration
// surface beside them) and the full product cycle — ONE sign edit,
// undo/redo, a residency departure, re-entry, a fresh-process
// restart and a clean restore — exercised END TO END through the
// integration mode on the SAME agent-facing controller
// (`ProjectService` + `StreetPlaySession` via `street_integration`:
// no mode-only API, no special casing). Everything is DISPOSABLE
// (temp scratch, removed at the leg's end); every texture the frames
// draw is STORE-loaded (the pixels prove the store, never authoring
// RAM). Timing runs in its own leg, never beside validation.
// ===================================================================

#[cfg(feature = "sqlite")]
mod product_integration {
    use std::fs;

    use super::sign_edit_matrix::{
        Identity, author_row, backup_project, band_pixels, bind_store_textures, capture_row,
        changed_pixels, dilate, edit_sign, load_identity, recorded_refs, restore_clean,
        scratch_root, spawn_c3_child, store_textures, write_expectations,
    };
    use super::*;

    use engine_renderer::residency::{ResidencyPreference, ResidencySnapshot, TextureIdentity};
    use engine_renderer::textures::texture_identity_for_asset;
    use engine_slice::app::street_integration::integration_walk;
    use engine_slice::app::street_residency;
    use engine_slice::app::{AssetRef, ProjectService};

    /// The route pose the cycle's edit-pair witnesses run at (the
    /// swept stop at lot 2's door — the integration walk's own name).
    const DOOR_POSE: &str = "door-stop";

    /// The seven row-shared slots (the module's own slot order).
    const PI_SHARED_SLOTS: [usize; 7] = [0, 2, 3, 4, 5, 6, 7];

    fn fx(v: f32) -> String {
        format!("{v:.4}")
    }

    fn pose_aim(name: &str) -> street::Aim {
        let sample = integration_walk()
            .samples
            .into_iter()
            .find(|sample| sample.name == name)
            .expect("the integration walk answers the named route pose");
        aim_at(sample.eye, sample.target)
    }

    /// The canonical 40-entry store-bound row (lot-major, the scene's
    /// own slot order): every asset read FROM THE STORE.
    fn store_row(
        project: &ProjectService,
        lots: &[sign_edit_matrix::LotArt],
        overrides: &[(usize, AssetRef)],
    ) -> Vec<TextureAsset> {
        let (signs, shared) = store_textures(project, lots, overrides);
        let mut row = vec![signs[0].clone(); STREET_LOTS * SLOT_COUNT];
        for lot in 0..STREET_LOTS {
            row[lot * SLOT_COUNT + SIGN_SLOT] = signs[lot].clone();
            for (slot, asset) in &shared {
                row[lot * SLOT_COUNT + *slot] = asset.clone();
            }
        }
        row
    }

    fn row_scene(row: &[TextureAsset], excluded: &[usize]) -> SceneProgram {
        let (mut scene, plan) = product_scene_excluded(excluded, false);
        scene.textures = plan.iter().map(|&index| row[index].clone()).collect();
        scene
    }

    fn resident_renderer(app: &mut ShellApp) -> Renderer {
        let renderer = Renderer::new(
            app.window(),
            RenderConfig {
                demo_scene: DemoScenePreference::Omitted,
                validation: ValidationPreference::On,
                replace_pipelines: true,
                residency: ResidencyPreference::ContentAddressed,
                ..Default::default()
            },
        )
        .expect("the residency renderer constructs");
        assert!(renderer.stats().validation_active);
        renderer
    }

    fn snapshot() -> ResidencySnapshot {
        engine_renderer::residency::trace_snapshot().expect("a residency-mode renderer is live")
    }

    fn record<'a>(
        snap: &'a ResidencySnapshot,
        identity: &TextureIdentity,
    ) -> &'a engine_renderer::residency::ResidencyRecord {
        snap.records
            .iter()
            .find(|r| &r.identity == identity)
            .expect("the identity is on the residency panel")
    }

    fn identity_line(r: &engine_renderer::residency::ResidencyRecord) -> String {
        format!(
            "{}:u{}:c{}:e{}:res{}",
            r.identity.hex(),
            r.uploads,
            r.copied_bytes,
            r.evictions,
            r.resident
        )
    }

    /// LEG PI-1 (device) — THE ROUTE DRAWN OVER THE REAL GEOMETRY: the
    /// integration walk's ten witness poses capture the product row
    /// (the full example geometry: the row WITH the collision table's
    /// own props) bound from the STORE; visible neighbours are
    /// recorded BY IDENTITY (the conservative corner verdict per lot,
    /// the projected bbox per prop) AND BY PIXELS (the sign-band hit
    /// counts); the ORIGINAL gallery poses draw BYTE-IDENTICALLY
    /// through a second renderer over the same assets (the integration
    /// binding moves no gallery pixel); recapture is stable.
    #[test]
    #[ignore = "requires a Vulkan drawable and validation layer"]
    fn the_integration_walk_draws_the_real_row_at_every_route_pose() {
        let _guard = sdl_lock();
        let root = scratch_root("pi-walk");
        let project_dir = root.join("project");
        let (project, lots) = author_row(&project_dir);
        project.close().expect("the authored project closes");
        let project = ProjectService::open(&project_dir).expect("the walk reopen");
        let row = store_row(&project, &lots, &[]);
        project.close().expect("the walk project closes");

        let mut app = ShellApp::new(ShellConfig {
            title: "PI route walk over the product row".into(),
            width: FRAME_SIZE.0,
            height: FRAME_SIZE.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the offscreen shell opens");

        let walk = integration_walk();
        let mut pose_lines: Vec<String> = Vec::new();

        let mut renderer = fresh_renderer(&mut app);
        let (gpu_name, device_type, _) = hardware_of(&renderer);
        let (mut scene, plan) = product_scene_excluded(&[], true);
        bind_store_textures(&mut scene, &plan, &row_to_signs(&row), &row_to_shared(&row));
        renderer
            .attach_program_experimental(scene, PerMaterialSamplers)
            .expect("the store-bound full geometry attaches");
        for sample in &walk.samples {
            let aim = aim_at(sample.eye, sample.target);
            let frame = capture_row(&mut renderer, &mut app, aim);
            let ppm = write_evidence_ppm(&format!("pi-route-{}", sample.name), &frame)
                .unwrap_or_else(|| "off".to_string());
            // Visible neighbours, identity level + pixels level.
            let phase = format!("{:?}", sample.phase);
            let mut lots_seen: Vec<String> = Vec::new();
            let mut band_total = 0_usize;
            for lot in 0..PRODUCT_LOTS {
                let excluded = lot_outside_frame(aim, lot);
                let band = band_pixels(STREET_LOT_PITCH * lot as f32, aim);
                band_total += band.len();
                lots_seen.push(format!(
                    "lot{lot}:{}",
                    if excluded {
                        if band.is_empty() {
                            "out"
                        } else {
                            "corner-rule-out/band-pixels-seen"
                        }
                    } else if band.is_empty() {
                        "in-frame/no-band"
                    } else {
                        "in-frame/band"
                    }
                ));
            }
            let props: Vec<String> = street_props()
                .iter()
                .map(|prop| {
                    let bbox = collider_pixel_bounds(aim, &prop.collider);
                    let extent = bbox.map_or_else(
                        || "projected-none".to_string(),
                        |(x0, y0, x1, y1)| format!("{x0},{y0},{x1},{y1}"),
                    );
                    format!("{}:{}", prop.name, extent)
                })
                .collect();
            pose_lines.push(format!(
                "{}@{}|{}|feet {} {} {}|eye {} {} {}|{}|props {}|band {band_total}|ppm {}",
                sample.name,
                sample.tick,
                phase,
                fx(sample.feet[0]),
                fx(sample.feet[1]),
                fx(sample.feet[2]),
                fx(sample.eye[0]),
                fx(sample.eye[1]),
                fx(sample.eye[2]),
                lots_seen.join(","),
                props.join(","),
                ppm,
            ));
        }
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "route walk validates 0"
        );
        // Recapture stability at the door pose (the capture law's own
        // determinism witness, same renderer, same pose).
        let door = pose_aim(DOOR_POSE);
        let again = capture_row(&mut renderer, &mut app, door);
        let first = capture_row(&mut renderer, &mut app, door);
        let recapture_stable = again.bytes == first.bytes;
        assert!(
            recapture_stable,
            "the same pose recaptures byte-identically"
        );
        drop(renderer);

        // THE GALLERY RETENTION (integration side): every ORIGINAL
        // gallery pose — definitions untouched by this module — draws
        // BYTE-IDENTICALLY on a second renderer over the SAME store
        // assets: the integration binding is not a special path.
        let mut gallery: Vec<(&'static str, CapturedFrame)> = Vec::new();
        let mut renderer = fresh_renderer(&mut app);
        let (mut scene, plan) = product_scene_excluded(&[], true);
        bind_store_textures(&mut scene, &plan, &row_to_signs(&row), &row_to_shared(&row));
        renderer
            .attach_program_experimental(scene, PerMaterialSamplers)
            .expect("the second binding attaches");
        for (name, aim) in reference_poses() {
            let frame = capture_row(&mut renderer, &mut app, aim);
            gallery.push((name, frame));
        }
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "gallery pass validates 0"
        );
        drop(renderer);

        let mut gallery_equal = true;
        let mut digests: Vec<String> = Vec::new();
        let mut renderer = fresh_renderer(&mut app);
        let (mut scene, plan) = product_scene_excluded(&[], true);
        bind_store_textures(&mut scene, &plan, &row_to_signs(&row), &row_to_shared(&row));
        renderer
            .attach_program_experimental(scene, PerMaterialSamplers)
            .expect("the third binding attaches");
        for (name, frame) in &gallery {
            let aim = reference_poses()
                .into_iter()
                .find(|(pose, _)| pose == name)
                .expect("the gallery pose stands")
                .1;
            let second = capture_row(&mut renderer, &mut app, aim);
            gallery_equal &= second.bytes == frame.bytes;
            let digest = write_evidence_ppm(&format!("pi-gallery-{name}"), frame)
                .unwrap_or_else(|| "evidence-off".into());
            digests.push(format!("{name}:{digest}"));
        }
        drop(renderer);
        assert!(
            gallery_equal,
            "the ORIGINAL gallery poses draw byte-identically through the integration binding"
        );

        let result = json_obj(&[
            ("workload", json_str("pi-route-walk")),
            ("adapter", json_str(&format!("{gpu_name} — {device_type}"))),
            (
                "device_note",
                json_str(device_note(&gpu_name, &device_type)),
            ),
            ("route_fingerprint", json_str(&walk.fingerprint)),
            ("poses", pose_lines.len().to_string()),
            ("pose_lines", json_str(&pose_lines.join(";"))),
            ("gallery_poses", json_str(&digests.join(";"))),
            (
                "gallery_byte_identical_across_bindings",
                gallery_equal.to_string(),
            ),
            ("recapture_stable", recapture_stable.to_string()),
            ("validation_errors", "0".into()),
        ]);
        println!("STREET-RESULT-PI-WALK: {result}");
        let _ = write_evidence("result-pi-walk.json", result.as_bytes());
        println!(
            "PI walk: {} route poses drawn over the row+props from the store, gallery byte-stable across bindings, validation 0; host peak {} KiB",
            walk.samples.len(),
            host_peak_label()
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    fn row_to_signs(row: &[TextureAsset]) -> Vec<TextureAsset> {
        (0..STREET_LOTS)
            .map(|lot| row[lot * SLOT_COUNT + SIGN_SLOT].clone())
            .collect()
    }

    fn row_to_shared(row: &[TextureAsset]) -> Vec<(usize, TextureAsset)> {
        PI_SHARED_SLOTS
            .iter()
            .map(|&slot| (slot, row[slot].clone()))
            .collect()
    }

    /// LEG PI-2 (device) — THE FULL PRODUCT CYCLE THROUGH THE
    /// INTEGRATION MODE: author the row (disposable), capture the
    /// door-route pose store-bound; ONE sign edit (the journaled
    /// revision) + an authored move; the UNDO/REDO walk steps the
    /// move and the edit SURVIVES; a RESIDENCY DEPARTURE releases the
    /// edited sign's identity with the row retained and moves no
    /// visible pixel; RE-ENTRY re-admits it with exactly one
    /// re-upload; a FRESH-PROCESS RESTART reloads every recorded set
    /// and every identity from the store alone; the CLEAN RESTORE of
    /// the post-edit backup discards a later edit — and the door-pose
    /// draw is BYTE-IDENTICAL through post-edit, re-entry, restart and
    /// restore (one digest, four states). Neighbours stand verified
    /// by IDENTITY (recorded sets + store bytes) AND PIXELS (band
    /// bytes). Validation 0 throughout; all data disposable.
    #[test]
    #[ignore = "requires a Vulkan drawable and validation layer"]
    fn the_integration_mode_runs_the_full_product_cycle_end_to_end() {
        let _guard = sdl_lock();
        let root = scratch_root("pi-cycle");
        let project_dir = root.join("project");
        let (project, lots) = author_row(&project_dir);
        project.close().expect("the authored project closes");

        let mut app = ShellApp::new(ShellConfig {
            title: "PI full product cycle".into(),
            width: FRAME_SIZE.0,
            height: FRAME_SIZE.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the offscreen shell opens");

        let door = pose_aim(DOOR_POSE);
        let mut facts: Vec<(&'static str, String)> = Vec::new();
        let mut fact = |key: &'static str, value: String| facts.push((key, value));

        // ---- the authored baseline, drawn at the route's door pose ----
        let project = ProjectService::open(&project_dir).expect("the baseline open");
        let row_authored = store_row(&project, &lots, &[]);
        project.close().expect("the baseline project closes");
        let authored2 = texture_identity_for_asset(&row_authored[2 * SLOT_COUNT + SIGN_SLOT]);
        let mut renderer = resident_renderer(&mut app);
        let (gpu_name, device_type, _) = hardware_of(&renderer);
        renderer
            .attach_program_experimental(row_scene(&row_authored, &[]), PerMaterialSamplers)
            .expect("the authored row attaches under residency");
        for _ in 0..2 {
            let _ = submit_product_frame(&mut renderer, &mut app, door, false);
        }
        let pre = capture_row(&mut renderer, &mut app, door);
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "baseline validates 0"
        );
        let snap_a = snapshot();
        fact("authored_sign2", identity_line(record(&snap_a, &authored2)));

        // ---- ONE SIGN EDIT + an authored move (the controller path) ----
        let authored_position = [STREET_LOT_PITCH, 0.0, 0.0];
        let moved_position = [STREET_LOT_PITCH + 0.25, 0.0, 0.0];
        let neighbour_refs: Vec<Vec<String>> = lots
            .iter()
            .map(|lot| recorded_refs_authored(&project_dir, lot.object))
            .collect();
        let mut project = ProjectService::open(&project_dir).expect("the edit open");
        project
            .move_object(lots[1].object, moved_position)
            .expect("the authored move journals");
        let respray = edit_sign(&mut project, 2, &lots);
        let respray_hex = respray.reference.hash.hex();
        let lot2_refs = recorded_refs(&project, lots[2].object);
        project.close().expect("the edited project closes");
        assert!(
            lot2_refs.contains(&respray_hex),
            "the edit stands at the head"
        );
        fact(
            "edit_appends_one",
            (lot2_refs.len() == neighbour_refs[2].len() + 1).to_string(),
        );

        // ---- UNDO/REDO: the walk steps the authored MOVE, never the
        // attach (the C3 structural truth, walked in-mode) ----
        let mut project = ProjectService::open(&project_dir).expect("the walk open");
        let step = project.undo().expect("the undo step appends");
        assert!(step.applied);
        assert_eq!(
            step.translation,
            Some(authored_position),
            "undo steps the authored move"
        );
        assert!(
            recorded_refs(&project, lots[2].object).contains(&respray_hex),
            "the sign edit SURVIVES the undo step"
        );
        let step = project.redo().expect("the redo step appends");
        assert!(step.applied);
        assert_eq!(step.translation, Some(moved_position));
        assert!(
            recorded_refs(&project, lots[2].object).contains(&respray_hex),
            "the sign edit SURVIVES the redo step"
        );
        project.close().expect("the walked project closes");
        fact("undo_redo_walk", "steps-the-move-edit-survives".into());

        // ---- the edited row drawn at the door pose: the containment
        // law + neighbours by IDENTITY and PIXELS ----
        let project = ProjectService::open(&project_dir).expect("the edited reopen");
        let row_edited = store_row(&project, &lots, &[(2usize, respray.reference)]);
        for lot in &lots {
            load_identity(&project, &lot.sign);
        }
        for identity in &lots[0].shared {
            load_identity(&project, identity);
        }
        project.close().expect("the edited project closes");
        let respray2 = texture_identity_for_asset(&row_edited[2 * SLOT_COUNT + SIGN_SLOT]);
        assert_ne!(respray2, authored2, "the respray is its OWN identity");
        renderer
            .attach_program_experimental(row_scene(&row_edited, &[]), PerMaterialSamplers)
            .expect("the edited row re-attaches");
        let post = capture_row(&mut renderer, &mut app, door);
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "the edited draw validates 0"
        );
        let snap_edit = snapshot();
        fact(
            "respray_attach",
            identity_line(record(&snap_edit, &respray2)),
        );
        let authored_after = record(&snap_edit, &authored2);
        fact(
            "authored_retired_at_edit",
            format!("evictions-{}", authored_after.evictions),
        );
        assert!(
            !authored_after.resident,
            "the superseded identity retires at the re-attach"
        );
        assert!(
            authored_after.evictions >= 1,
            "the superseded sign's bytes are released"
        );

        let band2 = dilate(&band_pixels(STREET_LOT_PITCH * 2.0, door));
        let changed = changed_pixels(&pre, &post);
        let on_band = changed.iter().filter(|p| band2.contains(p)).count();
        let outside: Vec<&(u32, u32)> = changed.iter().filter(|p| !band2.contains(p)).collect();
        assert!(
            !changed.is_empty() && on_band > 0,
            "the edit changes band pixels (anti-vacuity)"
        );
        assert!(
            outside.is_empty(),
            "containment at the route door pose: {} changed pixels leave the band {outside:?}",
            outside.len()
        );
        fact("edit_pair_changed_pixels", changed.len().to_string());
        fact("edit_pair_on_lot2_band", on_band.to_string());
        let mut neighbour_pixels_verified = 0;
        for neighbour in [0usize, 1, 3, 4] {
            let band = band_pixels(STREET_LOT_PITCH * neighbour as f32, door);
            if band.is_empty() {
                continue;
            }
            for ((x, y), _) in &band {
                let index = ((y * FRAME_SIZE.0 + x) * 4) as usize;
                assert_eq!(
                    pre.bytes[index..index + 4],
                    post.bytes[index..index + 4],
                    "neighbour lot {neighbour}'s sign pixels are byte-identical across the edit"
                );
            }
            neighbour_pixels_verified += 1;
        }
        fact(
            "neighbour_pixels_verified",
            neighbour_pixels_verified.to_string(),
        );
        fact(
            "neighbour_identity_verified",
            format!("authored-sets-{} store-loads-12", neighbour_refs.len()),
        );

        // ---- DEPARTURE: the R4 seam releases the EDITED sign's
        // identity; the row stays resident; no visible pixel moves ----
        let split = street_residency::departure_retention(&row_edited, SLOT_COUNT, &[2]);
        fact("policy_retained", split.retained.len().to_string());
        fact(
            "policy_evicted",
            split
                .evicted
                .iter()
                .map(|id| id.hex())
                .collect::<Vec<_>>()
                .join(","),
        );
        assert_eq!(
            split.evicted,
            vec![respray2],
            "the departure releases the EDITED sign's identity"
        );
        let excl_candidates = [
            ("east-look", aim_at([22.0, 2.5, 3.0], [44.0, 2.0, 3.4])),
            ("down-row-west", aim_at([38.0, 1.8, 5.0], [4.0, 2.2, 1.0])),
        ];
        let excl_aim = excl_candidates
            .iter()
            .find(|(_, aim)| lot_outside_frame(*aim, 2))
            .expect("a candidate pose must exclude lot 2")
            .1;
        let excl_before = capture_row(&mut renderer, &mut app, excl_aim);
        let before_bytes = renderer.allocations().texture_bytes;
        renderer
            .attach_program_experimental(row_scene(&row_edited, &[2]), PerMaterialSamplers)
            .expect("the departure attaches");
        let after_bytes = renderer.allocations().texture_bytes;
        let excl_after = capture_row(&mut renderer, &mut app, excl_aim);
        assert_eq!(
            excl_before.bytes, excl_after.bytes,
            "the departure moves NO visible pixel"
        );
        assert!(after_bytes < before_bytes, "the departure releases bytes");
        let snap_departed = snapshot();
        let r_departed = record(&snap_departed, &respray2);
        fact("departure_respray", identity_line(r_departed));
        assert!(!r_departed.resident && r_departed.evictions >= 1);
        assert_eq!(r_departed.uploads, 1, "the departed row recopies NOTHING");
        for id in &split.retained {
            let r = record(&snap_departed, id);
            assert!(r.resident, "the retained identity stays resident");
            assert_eq!(
                r.uploads, 1,
                "retained identity {}: zero recopy across the departure",
                r.identity
            );
        }
        fact("departure_retained_recopies", "0".into());
        fact(
            "departure_released_bytes",
            (before_bytes - after_bytes).to_string(),
        );
        let _ = write_evidence_ppm("pi-cycle-departure", &excl_after);
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "the departure validates 0"
        );

        // ---- RE-ENTRY: the edited identity returns with EXACTLY one
        // re-upload; the door pose draws byte-identically again ----
        renderer
            .attach_program_experimental(row_scene(&row_edited, &[]), PerMaterialSamplers)
            .expect("the re-entry re-admits the row");
        let snap_reentry = snapshot();
        let r_reentry = record(&snap_reentry, &respray2);
        fact("reentry_respray", identity_line(r_reentry));
        assert_eq!(
            r_reentry.uploads, 2,
            "the returning identity re-uploads EXACTLY ONCE"
        );
        assert!(r_reentry.resident);
        let reuploaded: Vec<String> = {
            let mut v = Vec::new();
            for id in split.retained.iter().chain(std::iter::once(&respray2)) {
                if record(&snap_reentry, id).uploads > record(&snap_departed, id).uploads {
                    v.push(id.hex());
                }
            }
            v
        };
        assert_eq!(
            reuploaded,
            vec![respray2.hex()],
            "exactly one identity re-uploads at re-entry"
        );
        let reentry = capture_row(&mut renderer, &mut app, door);
        assert_eq!(
            reentry.bytes, post.bytes,
            "re-entry restores the door-pose draw byte for byte"
        );
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "the re-entry validates 0"
        );
        drop(renderer);
        fact("reentry_door_byte_identical", "true".into());

        // ---- RESTART: the fresh process reads the STORE ALONE (the
        // C3 matrix's own child witness, driven at this state), then
        // a FRESH renderer over a reopened project draws the door
        // pose byte-identically ----
        let oracles: Vec<Identity> = lots
            .iter()
            .map(|lot| Identity {
                reference: lot.sign.reference,
                bytes: lot.sign.bytes.clone(),
                digest: lot.sign.digest.clone(),
            })
            .chain(std::iter::once(Identity {
                reference: respray.reference,
                bytes: respray.bytes.clone(),
                digest: respray.digest.clone(),
            }))
            .chain(lots[0].shared.iter().cloned())
            .collect();
        let project = ProjectService::open(&project_dir).expect("the expectations open");
        write_expectations(&root, &project, &oracles);
        project.close().expect("the expectations project closes");
        spawn_c3_child(&root);
        fact("restart_child_store_only", "passed".into());
        let project = ProjectService::open(&project_dir).expect("the restart open");
        let row_restarted = store_row(&project, &lots, &[(2usize, respray.reference)]);
        project.close().expect("the restart project closes");
        for (a, b) in row_restarted.iter().zip(&row_edited) {
            assert_eq!(
                a.bytes, b.bytes,
                "the restarted read reproduces the edited row"
            );
        }
        let mut renderer = resident_renderer(&mut app);
        renderer
            .attach_program_experimental(row_scene(&row_restarted, &[]), PerMaterialSamplers)
            .expect("the restarted row attaches");
        let restart = capture_row(&mut renderer, &mut app, door);
        assert_eq!(
            restart.bytes, post.bytes,
            "the restarted session draws the door pose BYTE-IDENTICALLY"
        );
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "the restart validates 0"
        );
        drop(renderer);
        fact("restart_draw_byte_identical", "true".into());

        // ---- CLEAN RESTORE: the post-edit backup; a LATER edit is
        // DISCARDED; the restored draw is byte-identical again ----
        let backup = root.join("backup");
        backup_project(&project_dir, &backup);
        let mut project = ProjectService::open(&project_dir).expect("the later-edit open");
        let later_edit = edit_sign(&mut project, 3, &lots);
        project.close().expect("the later-edit project closes");
        restore_clean(&backup, &project_dir, &root.join("out-of-reach"));
        let project = ProjectService::open(&project_dir).expect("the restored open");
        assert!(
            recorded_refs(&project, lots[2].object).contains(&respray_hex),
            "the clean restore carries the edited truth"
        );
        assert!(
            !recorded_refs(&project, lots[3].object).contains(&later_edit.reference.hash.hex()),
            "the clean restore DISCARDS the post-backup edit"
        );
        load_identity(&project, &respray);
        for lot in &lots {
            load_identity(&project, &lot.sign);
        }
        project.close().expect("the restored project closes");
        let project = ProjectService::open(&project_dir).expect("the restore draw open");
        let row_restored = store_row(&project, &lots, &[(2usize, respray.reference)]);
        project.close().expect("the restore draw project closes");
        let mut renderer = resident_renderer(&mut app);
        renderer
            .attach_program_experimental(row_scene(&row_restored, &[]), PerMaterialSamplers)
            .expect("the restored row attaches");
        let restored = capture_row(&mut renderer, &mut app, door);
        assert_eq!(
            restored.bytes, post.bytes,
            "the clean restore draws the door pose BYTE-IDENTICALLY"
        );
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "the restore validates 0"
        );
        drop(renderer);

        let post_digest = write_evidence_ppm("pi-cycle-post-door", &post)
            .unwrap_or_else(|| "evidence-off".into());
        let _ = write_evidence_ppm("pi-cycle-reentry-door", &reentry);
        let _ = write_evidence_ppm("pi-cycle-restart-door", &restart);
        let restored_digest = write_evidence_ppm("pi-cycle-restored-door", &restored)
            .unwrap_or_else(|| "evidence-off".into());
        fact(
            "door_digest_chain",
            format!("{post_digest}=={restored_digest}"),
        );
        assert_eq!(
            post_digest, restored_digest,
            "post-edit and restored captures share ONE digest"
        );

        let adapter = format!("{gpu_name} — {device_type}");
        let fields: Vec<(&str, String)> =
            std::iter::once(("workload", json_str("pi-product-cycle")))
                .chain(std::iter::once(("adapter", json_str(&adapter))))
                .chain(std::iter::once((
                    "device_note",
                    json_str(device_note(&gpu_name, &device_type)),
                )))
                .chain(facts.iter().map(|(k, v)| (*k, json_str(v))))
                .chain(std::iter::once(("validation_errors", "0".into())))
                .collect();
        let result = json_obj(&fields);
        println!("STREET-RESULT-PI-CYCLE: {result}");
        let _ = write_evidence("result-pi-cycle.json", result.as_bytes());
        println!(
            "PI cycle: edit → undo/redo → departure → re-entry → restart → clean restore, door-pose digest {} across four states, validation 0; host peak {} KiB",
            &post_digest[..8.min(post_digest.len())],
            host_peak_label()
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// The authored-time recorded reference sets, read through a
    /// transient open (the identity level of the neighbour law).
    fn recorded_refs_authored(project_dir: &std::path::Path, object: u64) -> Vec<String> {
        let project = ProjectService::open(project_dir).expect("the read open");
        let refs = recorded_refs(&project, object);
        project.close().expect("the read closes");
        refs
    }

    /// LEG PI-3 (device) — TIMINGS SEPARATE: a capture-free loop over
    /// the ten route poses (no readbacks, no correctness assertions —
    /// the correctness record above never times, this record never
    /// validates). SOFTWARE-device figures.
    #[test]
    #[ignore = "requires a Vulkan drawable and validation layer"]
    fn the_integration_mode_times_route_captures_apart_from_the_validation_legs() {
        let _guard = sdl_lock();
        let root = scratch_root("pi-timing");
        let project_dir = root.join("project");
        let (project, lots) = author_row(&project_dir);
        project.close().expect("the authored project closes");
        let project = ProjectService::open(&project_dir).expect("the timing reopen");
        let row = store_row(&project, &lots, &[]);
        project.close().expect("the timing project closes");

        let mut app = ShellApp::new(ShellConfig {
            title: "PI timing loop".into(),
            width: FRAME_SIZE.0,
            height: FRAME_SIZE.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the offscreen shell opens");
        let mut renderer = fresh_renderer(&mut app);
        let (gpu_name, device_type, _) = hardware_of(&renderer);
        renderer
            .attach_program_experimental(row_scene(&row, &[]), PerMaterialSamplers)
            .expect("the row attaches for timing");
        let walk = integration_walk();
        let aims: Vec<street::Aim> = walk
            .samples
            .iter()
            .map(|sample| aim_at(sample.eye, sample.target))
            .collect();
        // Warm passes, then the measured capture-free loop.
        for _ in 0..2 {
            for aim in &aims {
                let _ = submit_product_frame(&mut renderer, &mut app, *aim, false);
            }
        }
        let mut cpu_ms = Vec::new();
        for _ in 0..3 {
            for aim in &aims {
                let started = std::time::Instant::now();
                let _ = submit_product_frame(&mut renderer, &mut app, *aim, false);
                cpu_ms.push(started.elapsed().as_secs_f64() * 1000.0);
            }
        }
        let gpu = renderer.stats();
        let gpu_tail = if gpu.gpu_sample_count() > 0 {
            format!(
                "{{\"p50\":{:.2},\"p99\":{:.2},\"samples\":{}}}",
                gpu.gpu_ms_p50(),
                gpu.gpu_ms_p99(),
                gpu.gpu_sample_count()
            )
        } else {
            "{\"samples\":0}".to_string()
        };
        let percentile = |q: f64| {
            let mut s = cpu_ms.clone();
            s.sort_by(|a, b| a.total_cmp(b));
            s[((s.len() as f64 * q).ceil() as usize).saturating_sub(1)]
        };
        let result = json_obj(&[
            ("workload", json_str("pi-route-timing")),
            ("adapter", json_str(&format!("{gpu_name} — {device_type}"))),
            (
                "device_note",
                json_str(device_note(&gpu_name, &device_type)),
            ),
            ("frames", cpu_ms.len().to_string()),
            (
                "cpu_ms",
                json_str(&format!(
                    "{{\"p50\":{:.2},\"p99\":{:.2}}}",
                    percentile(0.5),
                    percentile(0.99)
                )),
            ),
            ("gpu_ms", json_str(&gpu_tail)),
        ]);
        println!("STREET-RESULT-PI-TIMING: {result}");
        let _ = write_evidence("result-pi-timing.json", result.as_bytes());
        println!(
            "PI timing: {} capture-free route frames (SOFTWARE), validation counters NOT consulted (the timing record stays separate); host peak {} KiB",
            cpu_ms.len(),
            host_peak_label()
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }
}

// ===================================================================
// THE ACTIVE-SIGN COLD-START BATTERY (the desktop review's persistence
// risk, answered): an edited sign must survive a GENUINE cold restart
// UNAMBIGUOUSLY — the reopened project plus stable IDs alone must name
// the EDITED assignment as the active one, with the original standing
// only as history. The reproduction leg first (the finding,
// disposable-exhibit form), then the assignment-door proofs, then the
// negative control that fails when the original is deliberately
// selected.
// ===================================================================

/// THE ASSIGNMENT DOOR AND THE COLD-START LAW. The street's attach
/// door records a SET of references (canonical hash order, append
/// only) — an edited sign appended beside its original there is a
/// set with no active/retired distinction, which is the review's
/// failure mode (the edited hash STANDS recorded, yet a no-override
/// rebinding selects the original). The schema's existing assignment
/// door — an asset DEFINITION (a named single-purpose reference set)
/// instantiated by an object's `definition` pointer — is the shape
/// that names one active assignment per lot: exactly one definition
/// is instantiated, and the object's pointer is the authored value
/// the journal revises. This battery authors the row with each lot's
/// SIGN on the assignment door (shared surfaces stay on the attach
/// door), and every recovery below reads ONLY the reopened project
/// and stable IDs — no supplied edit reference, no remembered lot
/// bindings, no file ordering, no captured session state.
///
/// THE HISTORY-SLOT LAW (this battery's recorded convention, not a
/// schema guarantee): a sign edit leaves the PRIOR sign definition
/// in the document un-instantiated — the name links the orphan to
/// its lot (`"<object name> sign"`), the ids carry the identity. The
/// undo target for a lot is the definition the document holds under
/// that lot's sign name which no object instantiates; EXACTLY ONE
/// such definition answers or the discovery REFUSES (fail closed —
/// a branched history never resolves by ordering). Undo and redo of
/// the sign edit are the pointer's inverse/forward revisions: real
/// journaled edits, durable through close, reopen, new process, and
/// backup/restore. The C3 structural truth stands unchanged:
/// assignments never ride the op stack — `undo()` still steps value
/// ops (moves), and the battery witnesses the two histories'
/// orthogonality in both directions.
#[cfg(feature = "sqlite")]
mod active_sign_coldstart {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use super::sign_edit_matrix::{
        Identity, LotArt, SHARED_SLOTS, author_row, backup_project, cook_source, edit_sign,
        recorded_refs, resprayed_sign_asset, restore_clean, scratch_root, sign_asset,
        store_textures,
    };
    use super::*;

    use engine_slice::app::{
        AssetDurability, AssetError, AssetKind, AssetRef, CookTextureError, ProjectService,
    };

    /// The parent→child driver variable (the C3 child pattern's own
    /// shape): the child receives the PROJECT PATH and the stable
    /// OBJECT ID — never a hash, never a definition id, never bytes.
    const SIG_CHILD: &str = "STREET_SIG_CHILD";
    const SIG_CHILD_OBJECT: &str = "STREET_SIG_CHILD_OBJECT";

    /// Spawn the fresh-process child (the cross-process recovery
    /// witness).
    fn spawn_sig_child(project_dir: &Path, object: u64) {
        let child = Command::new(std::env::current_exe().expect("the test binary path"))
            .args([
                "--exact",
                "active_sign_coldstart::active_sign_coldstart_fresh_child",
                "--nocapture",
            ])
            .env(SIG_CHILD, project_dir)
            .env(SIG_CHILD_OBJECT, object.to_string())
            .output()
            .expect("the fresh-process recovery child spawns");
        println!("{}", String::from_utf8_lossy(&child.stdout));
        assert!(
            child.status.success(),
            "the recovery child failed:\n{}",
            String::from_utf8_lossy(&child.stderr)
        );
    }

    /// THE ACTIVE ASSIGNMENT as the reopened project names it: the
    /// object's instantiated definition, holding EXACTLY one
    /// cooked-texture reference, which the object does not ALSO carry
    /// on its attach set (two doors naming one identity is ambiguity,
    /// and ambiguity refuses — fail closed).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) struct Assignment {
        pub(super) definition: u64,
        pub(super) reference: AssetRef,
    }

    /// THE RECOVERY LAW — the lane's whole claim, in five steps, all
    /// reads of the GIVEN reopened project: the object (stable ID) →
    /// its instantiated definition → its single kind-2 reference. No
    /// caller supplies a reference, a binding remembered from
    /// authoring, a file walk, or session state; `None` means the
    /// project does not name exactly one active sign for this object.
    pub(super) fn recover_active_sign(project: &ProjectService, object: u64) -> Option<Assignment> {
        let document = project.document();
        let held = document.objects().iter().find(|held| held.id == object)?;
        let definition = document.definition_with(held.definition?)?;
        let [reference] = definition.assets.as_slice() else {
            return None;
        };
        if reference.kind != AssetKind::CookedTexture {
            return None;
        }
        if held
            .assets
            .iter()
            .any(|recorded| recorded.hash == reference.hash)
        {
            return None;
        }
        assert_eq!(
            project.active_sign(object),
            Some((definition.id, *reference))
        );
        Some(Assignment {
            definition: definition.id,
            reference: *reference,
        })
    }

    /// THE HISTORY-SLOT DISCOVERY (see the module law): the
    /// definitions this lot's sign name links, holding one kind-2
    /// reference no object instantiates, differing from the active
    /// reference (a same-value orphan is not a history target).
    /// EXACTLY ONE answers or `None` — a forked history refuses.
    fn recover_sign_history_slot(
        project: &ProjectService,
        object: u64,
        active: &Assignment,
    ) -> Option<Assignment> {
        let document = project.document();
        let held = document.objects().iter().find(|held| held.id == object)?;
        let sign_name = format!("{} sign", held.name);
        let mut found: Vec<Assignment> = Vec::new();
        for definition in document.definitions() {
            if definition.name != sign_name || definition.id == active.definition {
                continue;
            }
            let [reference] = definition.assets.as_slice() else {
                continue;
            };
            if reference.kind != AssetKind::CookedTexture || reference.hash == active.reference.hash
            {
                continue;
            }
            if document
                .objects()
                .iter()
                .any(|candidate| candidate.definition == Some(definition.id))
            {
                continue;
            }
            found.push(Assignment {
                definition: definition.id,
                reference: *reference,
            });
        }
        let [slot] = found.as_slice() else {
            return None;
        };
        Some(*slot)
    }

    /// THE ROW, AUTHORED ON THE ASSIGNMENT DOOR: the seven shared
    /// surfaces ride the attach door (exactly as the C3 row), each
    /// lot's UNIQUE sign rides a single-reference definition the
    /// object instantiates. Returns the same `LotArt` truths the C3
    /// harness carries (byte + digest oracles — verification truths,
    /// never selection inputs).
    fn author_assigned_row(project_dir: &Path) -> (ProjectService, Vec<LotArt>) {
        let mut project =
            ProjectService::create(project_dir).expect("the disposable project is created");
        let mut shared = Vec::new();
        for slot in SHARED_SLOTS {
            let asset = product_texture(0, slot);
            let cooked = cook_source(&asset, &format!("street-sig shared slot {slot}"));
            let registered = project
                .register_cooked_texture(&cooked)
                .expect("the shared identity registers through the A1 door");
            assert!(
                matches!(registered.durability, AssetDurability::Published { .. }),
                "the first publication is the staged/verified/atomic door"
            );
            shared.push(Identity {
                reference: registered.reference,
                bytes: asset.bytes,
                digest: hex32(&cooked.digest),
            });
        }
        let mut lots = Vec::new();
        for lot in 0..STREET_LOTS {
            let object = project
                .create_object(
                    format!("Lot {lot}"),
                    [STREET_LOT_PITCH * lot as f32, 0.0, 0.0],
                )
                .expect("the lot object is authored");
            let sign = sign_asset(lot);
            let cooked = cook_source(&sign, &format!("street-sig sign lot {lot}"));
            let registered = project
                .register_cooked_texture(&cooked)
                .expect("the sign identity registers through the A1 door");
            for identity in &shared {
                project
                    .attach_asset(object, identity.reference)
                    .expect("the scene acknowledges the shared reference");
            }
            let definition = project
                .create_definition(format!("Lot {lot} sign"), vec![registered.reference])
                .expect("the sign definition commits through the composition boundary");
            project
                .set_object_definition(object, Some(definition))
                .expect("the object instantiates its sign definition");
            lots.push(LotArt {
                object,
                sign: Identity {
                    reference: registered.reference,
                    bytes: sign.bytes,
                    digest: hex32(&cooked.digest),
                },
                shared: shared.clone(),
            });
        }
        (project, lots)
    }

    /// THE SIGN EDIT ON THE ASSIGNMENT DOOR: the respray registers as
    /// its own identity (divergence asserted), a NEW single-reference
    /// sign definition commits through the composition boundary
    /// (D2A's law gates this append: stored envelope first, always),
    /// and the object's pointer switches. The prior definition stands
    /// in the document — the history slot the recovery laws read.
    /// Returns the respray's oracle truth (bytes/digest are the
    /// VERIFICATION truth kept beside the project; the selection
    /// path never sees them).
    fn respray_assigned(project: &mut ProjectService, lot: usize, lots: &[LotArt]) -> Identity {
        let source = resprayed_sign_asset(lot);
        assert_ne!(
            source.bytes, lots[lot].sign.bytes,
            "the respray's bytes differ from the authored face (anti-vacuity)"
        );
        let cooked = cook_source(&source, &format!("street-sig respray lot {lot}"));
        let registered = project
            .register_cooked_texture(&cooked)
            .expect("the respray registers as its own identity");
        assert_ne!(
            registered.reference.hash, lots[lot].sign.reference.hash,
            "the respray's envelope identity differs from the original's"
        );
        let definition = project
            .create_definition(format!("Lot {lot} sign"), vec![registered.reference])
            .expect("the edited sign definition commits through the composition boundary");
        project
            .set_object_definition(lots[lot].object, Some(definition))
            .expect("the assignment switch journals");
        Identity {
            reference: registered.reference,
            bytes: source.bytes,
            digest: hex32(&cooked.digest),
        }
    }

    /// A THIRD glyph variant (a distinct seed derivation, multiplier,
    /// threshold and palette half from BOTH the authored face and the
    /// respray) — the branch-after-undo cell's distinct-bytes edit.
    fn third_pass_sign_asset(lot: usize) -> TextureAsset {
        let (w, h) = SIGN_EXTENT;
        let mut bytes = street_swatch_base(w, h, SwatchBand::Signage);
        let mut state = 0x9E3779B97F4A7C15_u64 ^ (lot as u64 + 13).wrapping_mul(0x94D049BB133111EB);
        for block_y in 1..h / 2 {
            for block_x in 1..w / 2 - 1 {
                state = state
                    .wrapping_mul(4865541595714422341)
                    .wrapping_add(1234567891234567);
                if (state >> 61) >= 5 {
                    continue;
                }
                let shade = SWATCH_PALETTE[(state >> 41) as usize % 8];
                let px = 2 * block_x;
                let py = 2 * block_y;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let (x, y) = (px + dx, py + dy);
                        if x >= w - 1 || y >= h - 1 {
                            continue;
                        }
                        let index = ((y * w + x) * 4) as usize;
                        bytes[index] = shade[0];
                        bytes[index + 1] = shade[1];
                        bytes[index + 2] = shade[2];
                        bytes[index + 3] = 255;
                    }
                }
            }
        }
        TextureAsset {
            bytes,
            extent: TextureExtent {
                width: SIGN_EXTENT.0,
                height: SIGN_EXTENT.1,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: None,
        }
    }

    /// The branch cell's EDIT with its OWN bytes: same assignment
    /// door, third variant.
    fn respray_assigned_v3(
        project: &mut ProjectService,
        lot: usize,
        lots: &[LotArt],
        prior: &Identity,
    ) -> Identity {
        let source = third_pass_sign_asset(lot);
        assert_ne!(source.bytes, lots[lot].sign.bytes, "v3 differs from v1");
        assert_ne!(source.bytes, prior.bytes, "v3 differs from v2");
        let cooked = cook_source(&source, &format!("street-sig branch lot {lot}"));
        let registered = project
            .register_cooked_texture(&cooked)
            .expect("the branch respray registers");
        let definition = project
            .create_definition(format!("Lot {lot} sign"), vec![registered.reference])
            .expect("the branch sign definition commits");
        project
            .set_object_definition(lots[lot].object, Some(definition))
            .expect("the branch assignment journals");
        Identity {
            reference: registered.reference,
            bytes: source.bytes,
            digest: hex32(&cooked.digest),
        }
    }

    /// Read the recovered assignment's payload from the STORE (the
    /// observable the pixel surface consumes verbatim — the C3/C4
    /// captures draw exactly these bytes).
    fn load_assignment(project: &ProjectService, assignment: &Assignment) -> Vec<u8> {
        project
            .read_cooked_texture(&assignment.reference)
            .expect("the store serves the recovered assignment")
            .asset
            .bytes
    }

    /// THE VERDICT the negative control drives: does the reopened
    /// project's OWN recovery name the edited reference as active?
    fn active_is_edit_verdict(
        project: &ProjectService,
        object: u64,
        edited: &AssetRef,
    ) -> (&'static str, bool) {
        match recover_active_sign(project, object) {
            None => ("NO-ACTIVE", false),
            Some(active) if active.reference == *edited => ("SELECTED-EDITED", true),
            Some(_) => ("SELECTED-ORIGINAL", false),
        }
    }

    /// REPRODUCTION (the finding, disposable-exhibit form): the
    /// binding probe finds the edited hash STORED; a reopen with the
    /// original lot descriptors and NO override selects the ORIGINAL
    /// pixels; the harness must supply `respray.reference` again to
    /// bind the edit; and `undo()` exercises a TRANSLATION, touching
    /// nothing about the sign. This is the review's persistence risk,
    /// witnessed on the attach-door set with no selector.
    #[test]
    fn a_reopened_no_override_rebinding_selects_the_original_though_the_edit_stands() {
        let root = scratch_root("sig-repro");
        let project_dir = root.join("project");
        let (mut project, lots) = author_row(&project_dir);
        let authored_position = [STREET_LOT_PITCH, 0.0, 0.0];
        let moved_position = [STREET_LOT_PITCH + 0.25, 0.0, 0.0];
        project
            .move_object(lots[1].object, moved_position)
            .expect("the authored move journals");
        let respray = edit_sign(&mut project, 2, &lots);
        let respray_hex = respray.reference.hash.hex();
        project.close().expect("the edited project closes");

        let mut project = ProjectService::open(&project_dir).expect("the cold reopen");
        // THE BINDING PROBE: the edited hash STANDS recorded.
        let probe = recorded_refs(&project, lots[2].object);
        assert!(
            probe.contains(&respray_hex),
            "the probe finds the edited hash stored (the review's own probe result)"
        );
        // REOPEN WITH THE ORIGINAL LOT DESCRIPTORS, NO OVERRIDE: the
        // C3 harness's own selection path picks the ORIGINAL pixels.
        let (bare_signs, _shared) = store_textures(&project, &lots, &[]);
        assert_eq!(
            bare_signs[2].bytes, lots[2].sign.bytes,
            "the no-override rebinding selects the ORIGINAL bytes — the finding's \
             exact failure mode: stored ≠ selected, and the reopened project names \
             no selector between the two attached identities"
        );
        assert_ne!(
            bare_signs[2].bytes, respray.bytes,
            "anti-vacuity: the edited bytes differ from what the rebinding selected"
        );
        // THE HARNESS SUPPLIES respray.reference AGAIN (the supplied-
        // edit shape every C3 leg rides — the selection never comes
        // from the project).
        let (supplied_signs, _shared) = store_textures(&project, &lots, &[(2, respray.reference)]);
        assert_eq!(supplied_signs[2].bytes, respray.bytes);
        // UNDO EXERCISES A TRANSLATION: the recovered walk steps the
        // authored MOVE; the sign's recorded set does not move.
        let step = project.undo().expect("the recovered tail answers");
        assert!(step.applied);
        assert_eq!(
            step.translation,
            Some(authored_position),
            "undo exercises a translation (the review's diagnosis, verbatim)"
        );
        assert_eq!(
            recorded_refs(&project, lots[2].object),
            probe,
            "the undo/redo walk cannot reach the sign at all — no undo of the \
             edit itself exists on this surface"
        );
        project.close().expect("the repro project closes");
        println!(
            "STREET-SIG-REPRO verdict=CONFIRMED edited_hash_stored=true no_override_selects=original \
             supplied_edit_recovers=true undo_steps=translation sign_walked_by_undo=false"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// THE CORE PROOF: reopen the edited project in a fresh session
    /// and the ACTIVE assignment the PROJECT ALONE names is the
    /// EDITED one (stable ID in, assignment out — no supplied edit
    /// reference, no remembered lot bindings, no file ordering, no
    /// captured session state). The original stands only as the
    /// history slot, and the recovered binding binds BYTE-IDENTICALLY
    /// to the supplied-edit binding while the no-override binding
    /// binds the original.
    #[test]
    fn the_reopened_project_alone_names_the_active_assignment_as_the_edited_one() {
        let root = scratch_root("sig-recover");
        let project_dir = root.join("project");
        let (mut project, lots) = author_assigned_row(&project_dir);
        let authored = lots[2].sign.clone();
        let authored_definition = project
            .document()
            .objects()
            .iter()
            .find(|held| held.id == lots[2].object)
            .expect("the lot stands")
            .definition
            .expect("the lot instantiates its sign definition");
        let respray = respray_assigned(&mut project, 2, &lots);
        project.close().expect("the edited project closes");

        // THE FRESH SESSION: the project directory is the only input
        // (plus the lot's stable ID — the lane's observable target).
        let project = ProjectService::open(&project_dir).expect("the cold reopen");
        let active = recover_active_sign(&project, lots[2].object)
            .expect("the reopened project names exactly one active sign assignment");
        assert_eq!(
            active.reference, respray.reference,
            "the ACTIVE assignment IS the edited one"
        );
        assert_ne!(
            active.definition, authored_definition,
            "the instantiated definition is the edit's, not the authored one"
        );
        let loaded = load_assignment(&project, &active);
        assert_eq!(
            loaded, respray.bytes,
            "the active assignment serves the respray"
        );
        // THE ORIGINAL IS RECOVERABLE ONLY AS HISTORY.
        let slot = recover_sign_history_slot(&project, lots[2].object, &active)
            .expect("exactly one orphan sign definition stands as the history slot");
        assert_eq!(slot.reference, authored.reference);
        assert_eq!(
            load_assignment(&project, &slot),
            authored.bytes,
            "the history slot serves the ORIGINAL — present, recoverable, and never selected"
        );
        // THE BINDING WITNESS (the pixel surface's input, byte-for-
        // byte): the recovered assignment binds identically to the
        // supplied-edit binding; the no-override binding binds the
        // original (the reproduction's selection, isolated to the
        // edited lot). The C3/C4 captures draw these bound bytes
        // verbatim — the device-level step is that machinery's,
        // unchanged.
        let (recovered_signs, _) = store_textures(&project, &lots, &[(2, active.reference)]);
        let (bare_signs, _) = store_textures(&project, &lots, &[]);
        assert_eq!(recovered_signs[2].bytes, respray.bytes);
        assert_eq!(bare_signs[2].bytes, authored.bytes);
        for (lot, art) in lots.iter().enumerate() {
            let lot_active = recover_active_sign(&project, art.object)
                .expect("every lot names exactly one active sign");
            if lot == 2 {
                continue;
            }
            assert_eq!(
                lot_active.reference, art.sign.reference,
                "the neighbours' assignments are their authored signs — the edit \
                 reached no other object"
            );
            assert!(
                recover_sign_history_slot(&project, art.object, &lot_active).is_none(),
                "an unedited lot has no history slot"
            );
        }
        project.close().expect("the recovered project closes");
        println!(
            "STREET-SIG-RECOVER active=edited active_def={} history_slot=original \
             recovery_inputs=project+object_id neighbours_exact=true",
            active.definition
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// THE UNDO AND REDO OF THE SIGN EDIT ITSELF: the walk acts on
    /// the RECOVERED assignment (the project names both ends; the
    /// test supplies no remembered reference), each step is a real
    /// journaled revision that survives close/reopen, and the op
    /// stack is provably untouched by the walk (the two histories
    /// orthogonal — the C3 structural truth, witnessed from the
    /// assignment side).
    #[test]
    fn the_sign_edit_undoes_and_redoes_from_the_recovered_assignment_across_restart() {
        let root = scratch_root("sig-undo");
        let project_dir = root.join("project");
        let (mut project, lots) = author_assigned_row(&project_dir);
        let authored = lots[2].sign.clone();
        let respray = respray_assigned(&mut project, 2, &lots);
        project.close().expect("the edited project closes");

        let depth_before;
        {
            let mut project = ProjectService::open(&project_dir).expect("the undo reopen");
            depth_before = project.in_session_undo_depth();
            let active = recover_active_sign(&project, lots[2].object)
                .expect("the reopened project names the edited assignment");
            assert_eq!(active.reference, respray.reference);
            let slot = recover_sign_history_slot(&project, lots[2].object, &active)
                .expect("the original stands discovered as the history slot");
            assert_eq!(slot.reference, authored.reference);
            // UNDO THE SIGN EDIT ITSELF: the recovered assignment
            // steps back to the discovered slot — the inputs are the
            // RECOVERED ends, never a remembered reference.
            project
                .set_object_definition(lots[2].object, Some(slot.definition))
                .expect("the undo revision journals");
            let undone = recover_active_sign(&project, lots[2].object)
                .expect("the undone project names its active sign");
            assert_eq!(undone.reference, authored.reference);
            assert_eq!(
                load_assignment(&project, &undone),
                authored.bytes,
                "the undone sign serves the original's bytes"
            );
            assert_eq!(
                project.in_session_undo_depth(),
                depth_before,
                "the sign walk minted NO op-stack entry (assignments never ride the op stack)"
            );
            project.close().expect("the undone project closes");
        }
        // THE REDO AFTER A COLD RESTART: the reopened project names
        // the original active and discovers the respray's orphan as
        // the forward slot.
        let mut project = ProjectService::open(&project_dir).expect("the redo reopen");
        let active = recover_active_sign(&project, lots[2].object).expect("active after restart");
        assert_eq!(active.reference, authored.reference);
        let forward = recover_sign_history_slot(&project, lots[2].object, &active)
            .expect("the undone respray stands discovered as the forward slot");
        assert_eq!(forward.reference, respray.reference);
        project
            .set_object_definition(lots[2].object, Some(forward.definition))
            .expect("the redo revision journals");
        let redone = recover_active_sign(&project, lots[2].object).expect("active after redo");
        assert_eq!(redone.reference, respray.reference);
        assert_eq!(load_assignment(&project, &redone), respray.bytes);
        assert_eq!(project.in_session_undo_depth(), depth_before);
        project.close().expect("the redone project closes");
        let project = ProjectService::open(&project_dir).expect("the post-walk reopen");
        let active =
            recover_active_sign(&project, lots[2].object).expect("the walked head reopens");
        assert_eq!(
            active.reference, respray.reference,
            "the head the walk left (the edited assignment) is the reopened truth"
        );
        load_identity_truth(&project, &respray);
        project.close().expect("the post-walk project closes");
        println!(
            "STREET-SIG-UNDO undo=original redo=edited restart=survived \
             op_stack_minted=0 walk_inputs=recovered-assignment"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// One identity's byte truth re-read from the store (the C3
    /// identity law, local to this battery's Identity truths).
    fn load_identity_truth(project: &ProjectService, identity: &Identity) {
        let loaded = project
            .read_cooked_texture(&identity.reference)
            .expect("the store reloads the identity");
        assert_eq!(loaded.asset.bytes, identity.bytes);
        assert_eq!(hex32(&loaded.digest), identity.digest);
    }

    /// BRANCH-AFTER-UNDO: after the undo, a NEW sign edit forks the
    /// history. The ACTIVE recovery stays EXACT across the fork (the
    /// lane's invariant); the history-slot discovery FINDS TWO and
    /// REFUSES (fail closed — never resolved by id order, never a
    /// silent pick); and the op stack's own branch law stays
    /// orthogonal: a move still walks and never touches the
    /// assignment.
    #[test]
    fn the_branch_after_undo_keeps_the_active_exact_and_forks_the_slot_to_refusal() {
        let root = scratch_root("sig-branch");
        let project_dir = root.join("project");
        let (mut project, lots) = author_assigned_row(&project_dir);
        let authored = lots[2].sign.clone();
        let v2 = respray_assigned(&mut project, 2, &lots);
        project.close().expect("the edited project closes");

        let mut project = ProjectService::open(&project_dir).expect("the branch reopen");
        let active = recover_active_sign(&project, lots[2].object).expect("active = v2");
        assert_eq!(active.reference, v2.reference);
        let slot = recover_sign_history_slot(&project, lots[2].object, &active).expect("slot = v1");
        project
            .set_object_definition(lots[2].object, Some(slot.definition))
            .expect("the undo journals");
        let undone = recover_active_sign(&project, lots[2].object).expect("active = v1");
        assert_eq!(undone.reference, authored.reference);
        // THE BRANCH: a NEW sign edit after the undo.
        let v3 = respray_assigned_v3(&mut project, 2, &lots, &v2);
        let branched = recover_active_sign(&project, lots[2].object).expect("active = v3");
        assert_eq!(
            branched.reference, v3.reference,
            "the ACTIVE assignment stays exact across the fork"
        );
        assert_eq!(load_assignment(&project, &branched), v3.bytes);
        assert!(
            recover_sign_history_slot(&project, lots[2].object, &branched).is_none(),
            "a forked history (v1 and v2 both orphan) REFUSES slot discovery — \
             never resolved by ordering, never a silent pick"
        );
        // THE ORTHOGONAL OP WALK: the move still steps, the sign
        // stays put (the C3 truth from this side).
        let moved = [STREET_LOT_PITCH * 2.0 + 0.5, 0.0, 0.0];
        project
            .move_object(lots[2].object, moved)
            .expect("the move mints its op");
        assert_eq!(project.in_session_undo_depth(), 1);
        let step = project.undo().expect("the move steps back");
        assert!(step.applied && step.translation == Some([STREET_LOT_PITCH * 2.0, 0.0, 0.0]));
        let still = recover_active_sign(&project, lots[2].object).expect("the op walk left it");
        assert_eq!(
            still.reference, v3.reference,
            "the op walk cannot reach the sign"
        );
        project.close().expect("the branched project closes");
        println!(
            "STREET-SIG-BRANCH active_after_fork=exact(v3) slot_discovery=forked->refuse \
             op_walk_orthogonal=true"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// NEW PROCESS: a FRESH process opens the project and recovers
    /// the active assignment from the PROJECT ALONE (its only inputs:
    /// the project path and the stable object ID — the environment
    /// carries no hash, no definition id, no bytes). The parent
    /// verifies the witness against the truths it held.
    #[test]
    fn a_fresh_process_recovers_the_active_assignment_from_the_project_alone() {
        let root = scratch_root("sig-child");
        let project_dir = root.join("project");
        let (mut project, lots) = author_assigned_row(&project_dir);
        let respray = respray_assigned(&mut project, 2, &lots);
        project.close().expect("the edited project closes");
        spawn_sig_child(&project_dir, lots[2].object);
        let witness =
            fs::read_to_string(root.join("sig-child-witness")).expect("the child left its witness");
        let reported: Vec<&str> = witness.split_whitespace().collect();
        assert_eq!(
            reported[1],
            respray.reference.hash.hex(),
            "the fresh process's recovered active reference IS the edited one — \
             it was given neither the hash nor any binding"
        );
        let served = fs::read(root.join("sig-child-bytes")).expect("the child served the payload");
        assert_eq!(
            served, respray.bytes,
            "the recovered assignment's bytes reproduce exactly in the fresh process"
        );
        println!("STREET-SIG-CHILD recovered=edited bytes=exact process=fresh");
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// THE CHILD HALF (a no-op unless the parent drives it): open the
    /// project, recover by the stable ID, serve the bytes.
    #[test]
    fn active_sign_coldstart_fresh_child() {
        let Some(project_dir) = std::env::var_os(SIG_CHILD).map(PathBuf::from) else {
            return; // the ordinary run: the child leg stays a no-op
        };
        let object: u64 = std::env::var(SIG_CHILD_OBJECT)
            .expect("the child is driven with the stable object id")
            .parse()
            .expect("the object id parses");
        let project = ProjectService::open(&project_dir).expect("the fresh process opens");
        let active = recover_active_sign(&project, object)
            .expect("the reopened project names its active sign in a fresh process");
        let bytes = load_assignment(&project, &active);
        let root = project_dir.parent().expect("the scratch root");
        fs::write(
            root.join("sig-child-witness"),
            format!(
                "hash {} def {}\n",
                active.reference.hash.hex(),
                active.definition
            ),
        )
        .expect("the witness writes");
        fs::write(root.join("sig-child-bytes"), &bytes).expect("the payload writes");
        project.close().expect("the child's handle closes");
    }

    /// BACKUP/RESTORE: the edited head (assignment + history slot)
    /// travels through backup and clean restore; the post-backup
    /// edit is discarded with the chain — its definition and its
    /// assignment revision are GONE, and the restored lot honestly
    /// names no history slot.
    #[test]
    fn the_active_assignment_survives_backup_and_clean_restore() {
        let root = scratch_root("sig-restore");
        let project_dir = root.join("project");
        let (mut project, lots) = author_assigned_row(&project_dir);
        let authored2 = lots[2].sign.clone();
        let respray2 = respray_assigned(&mut project, 2, &lots);
        project.close().expect("the edited project closes");
        let backup = root.join("backup");
        backup_project(&project_dir, &backup);
        let mut project = ProjectService::open(&project_dir).expect("the later-edit open");
        let later3 = respray_assigned(&mut project, 3, &lots);
        project.close().expect("the later-edit project closes");
        restore_clean(&backup, &project_dir, &root.join("out-of-reach"));

        let project = ProjectService::open(&project_dir).expect("the restored open");
        let active2 =
            recover_active_sign(&project, lots[2].object).expect("the restored head names lot 2");
        assert_eq!(
            active2.reference, respray2.reference,
            "the clean restore carries the edited assignment"
        );
        assert_eq!(load_assignment(&project, &active2), respray2.bytes);
        let slot2 = recover_sign_history_slot(&project, lots[2].object, &active2)
            .expect("the history slot travels with the restore");
        assert_eq!(slot2.reference, authored2.reference);
        let active3 = recover_active_sign(&project, lots[3].object)
            .expect("the restored lot 3 names its assignment");
        assert_eq!(
            active3.reference, lots[3].sign.reference,
            "the post-backup edit is DISCARDED — the restored head names the authored sign"
        );
        assert_ne!(active3.reference, later3.reference);
        assert!(
            recover_sign_history_slot(&project, lots[3].object, &active3).is_none(),
            "the discarded edit's definition is gone with the chain — lot 3 names \
             no history slot (the honest absence)"
        );
        project.close().expect("the restored project closes");
        println!(
            "STREET-SIG-RESTORE edited_head=restored history_slot=restored \
             post_backup_edit=discarded-with-chain"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// SOURCE REMOVED: the cook consumed a SOURCE file that lived
    /// OUTSIDE the project (the project never references source
    /// paths — only content identities); the source is deleted from
    /// disk; the reopened project STILL serves the recovered
    /// assignment from the store alone, with the D2A source-claim law
    /// re-derived against the stored level zero at the read seam.
    #[test]
    fn the_active_assignment_reads_from_the_store_alone_with_the_source_removed() {
        let root = scratch_root("sig-source");
        let project_dir = root.join("project");
        let source_dir = root.join("sources");
        fs::create_dir_all(&source_dir).expect("the source dir opens");
        // The on-disk source the cook consumes (an import stand-in —
        // the bytes the manifest's source-sha256 row CLAIMS).
        let source = resprayed_sign_asset(2);
        let source_path = source_dir.join("lot2-sign.rgba");
        fs::write(&source_path, &source.bytes).expect("the source stands on disk");
        let (mut project, lots) = author_assigned_row(&project_dir);
        let respray = respray_assigned(&mut project, 2, &lots);
        assert_eq!(
            source.bytes, respray.bytes,
            "the edit cooked the on-disk source"
        );
        project.close().expect("the edited project closes");
        fs::remove_dir_all(&source_dir).expect("the source is REMOVED from disk");
        assert!(!source_path.exists());

        let project = ProjectService::open(&project_dir).expect("the source-less reopen");
        assert!(
            !project_dir.join("sources").exists(),
            "the project never held the source — content identities travel, paths do not"
        );
        let active = recover_active_sign(&project, lots[2].object)
            .expect("the source-less project still names its active assignment");
        assert_eq!(active.reference, respray.reference);
        let loaded = project.read_cooked_texture(&active.reference).expect(
            "the store serves the assignment with the source gone (the read \
                     seam re-derives the source claim against the stored level zero)",
        );
        assert_eq!(loaded.asset.bytes, respray.bytes);
        assert_eq!(hex32(&loaded.digest), respray.digest);
        project.close().expect("the source-less project closes");
        println!(
            "STREET-SIG-SOURCE removed=true reads=store-alone source_claim=re-derived-at-read"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// LEAVE/RETURN: the edited lot LEAVES a session entirely (its
    /// art is NEVER read there — only the neighbours' and the
    /// shared set's); the session returns as a fresh one, and the
    /// recovered assignment serves the edited bytes and the history
    /// slot the original — exact through the absence.
    #[test]
    fn the_active_assignment_survives_leaving_the_lot_and_returning() {
        let root = scratch_root("sig-return");
        let project_dir = root.join("project");
        let (mut project, lots) = author_assigned_row(&project_dir);
        let authored = lots[2].sign.clone();
        let respray = respray_assigned(&mut project, 2, &lots);
        project.close().expect("the edited project closes");

        // THE DEPARTURE: a session that reads no lot-2 art at all —
        // and the recovery still answers (metadata only, art never
        // resident).
        let project = ProjectService::open(&project_dir).expect("the departed-lot reopen");
        load_identity_truth(&project, &lots[0].sign);
        load_identity_truth(&project, &lots[1].sign);
        for identity in &lots[0].shared {
            load_identity_truth(&project, identity);
        }
        let active = recover_active_sign(&project, lots[2].object)
            .expect("the recovery answers while the lot is absent from the session");
        assert_eq!(active.reference, respray.reference);
        project.close().expect("the departure closes");

        // THE RETURN: a fresh session reads the recovered ends.
        let project = ProjectService::open(&project_dir).expect("the return reopen");
        let active = recover_active_sign(&project, lots[2].object).expect("the returned active");
        assert_eq!(active.reference, respray.reference);
        load_identity_truth(&project, &respray);
        let slot = recover_sign_history_slot(&project, lots[2].object, &active).expect("the slot");
        load_identity_truth(&project, &authored);
        assert_eq!(slot.reference, authored.reference);
        project.close().expect("the return closes");
        println!("STREET-SIG-RETURN departure=art-never-read recovery=answered return=exact");
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// MISSING-CONTENT REFUSAL: with the recovered assignment's
    /// stored content deleted (the disposable project, tampered —
    /// the recoverable missing-asset class D2A names), the reopened
    /// project OPENS (reopen is never gated), the recovery still
    /// names the recorded identity, the read REFUSES TYPED at the
    /// missing class, and NOTHING falls back to the original: the
    /// recovery still names the respray, the history slot still
    /// serves, the neighbours stand.
    #[test]
    fn a_missing_assignment_content_refuses_typed_and_never_falls_back_to_the_original() {
        let root = scratch_root("sig-missing");
        let project_dir = root.join("project");
        let (mut project, lots) = author_assigned_row(&project_dir);
        let authored = lots[2].sign.clone();
        let respray = respray_assigned(&mut project, 2, &lots);
        project.close().expect("the edited project closes");
        let stored = project_dir
            .join("assets")
            .join(respray.reference.hash.hex());
        assert!(stored.exists(), "the store held the respray's envelope");
        fs::remove_file(&stored).expect("the disposable store is tampered (content removed)");

        let project = ProjectService::open(&project_dir).expect("the tampered project OPENS");
        let active = recover_active_sign(&project, lots[2].object)
            .expect("the recovery STILL names the recorded assignment (names ≠ serves)");
        assert_eq!(
            active.reference, respray.reference,
            "the recovery NEVER falls back to the original on missing content"
        );
        let error = project
            .read_cooked_texture(&active.reference)
            .expect_err("the missing content refuses");
        match &error {
            CookTextureError::Store(AssetError::Missing { hash }) => assert_eq!(
                *hash, active.reference.hash,
                "the refusal names the missing identity"
            ),
            other => panic!("expected the recoverable missing-asset class, got {other:?}"),
        }
        // The history slot still serves (the original stands); the
        // refusal is localized to the missing identity.
        let slot = recover_sign_history_slot(&project, lots[2].object, &active).expect("the slot");
        load_identity_truth(&project, &authored);
        assert_eq!(slot.reference, authored.reference);
        let neighbour = recover_active_sign(&project, lots[0].object).expect("neighbour active");
        load_identity_truth(&project, &lots[0].sign);
        assert_eq!(neighbour.reference, lots[0].sign.reference);
        project.close().expect("the tampered project closes");
        println!(
            "STREET-SIG-MISSING opens=true recovery=named read=typed-missing fallback=none \
             history_slot=serveable"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// THE NEGATIVE CONTROL (the guard the finding's failure mode
    /// inverted into): the verdict function MUST FAIL — report
    /// SELECTED-ORIGINAL — whenever the original is deliberately the
    /// selected assignment: on the PRE-EDIT project, on the project
    /// whose original was DELIBERATELY RE-INSTATED, and at the
    /// harness binding level (the reproduction's no-override
    /// selection). And it PASSES on the live edited project — the
    /// control fails in both directions, never vacuous.
    #[test]
    fn the_negative_control_fails_when_the_original_is_deliberately_selected() {
        let root = scratch_root("sig-control");
        let project_dir = root.join("project");
        let (mut project, lots) = author_assigned_row(&project_dir);
        let respray = respray_assigned(&mut project, 2, &lots);

        // (A) DELIBERATE RE-INSTATION of the authored assignment —
        // the proof's check MUST fail on it.
        let active = recover_active_sign(&project, lots[2].object).expect("active = edited");
        assert_eq!(
            active_is_edit_verdict(&project, lots[2].object, &respray.reference),
            ("SELECTED-EDITED", true),
            "the live edited project PASSES the check (anti-vacuity upward)"
        );
        let slot = recover_sign_history_slot(&project, lots[2].object, &active).expect("slot = v1");
        project
            .set_object_definition(lots[2].object, Some(slot.definition))
            .expect("the ORIGINAL is deliberately selected");
        assert_eq!(
            active_is_edit_verdict(&project, lots[2].object, &respray.reference),
            ("SELECTED-ORIGINAL", false),
            "the control CATCHES the deliberate original-selection (the finding's \
             exact failure mode, inverted into a guard)"
        );
        project.close().expect("the control-A project closes");

        // (B) The PRE-EDIT project: same recovery, same verdict —
        // SELECTED-ORIGINAL, caught before any edit exists.
        let root_b = scratch_root("sig-control-b");
        let dir_b = root_b.join("project");
        let (project_b, lots_b) = author_assigned_row(&dir_b);
        project_b.close().expect("the pre-edit project closes");
        let project_b = ProjectService::open(&dir_b).expect("the pre-edit reopen");
        assert_eq!(
            active_is_edit_verdict(&project_b, lots_b[2].object, &respray.reference),
            ("SELECTED-ORIGINAL", false),
            "a project that never received the edit reads as SELECTED-ORIGINAL — \
             the guard cannot be satisfied by an untouched project"
        );
        project_b.close().expect("the control-B project closes");
        fs::remove_dir_all(&root_b).expect("the disposable scratch is removed");

        // (C) The HARNESS binding level (the reproduction's shape):
        // the C3 attach-door row, rebound with no override — the
        // bound bytes ARE the original; the guard `bound bytes differ
        // from the respray` fires (proves the guard catches the
        // pixel-level selection too, not only the metadata level).
        let root_c = scratch_root("sig-control-c");
        let dir_c = root_c.join("project");
        let (mut project_c, lots_c) = author_row(&dir_c);
        let respray_c = edit_sign(&mut project_c, 2, &lots_c);
        project_c.close().expect("the control-C project closes");
        let project_c = ProjectService::open(&dir_c).expect("the control-C reopen");
        let (bare_signs, _) = store_textures(&project_c, &lots_c, &[]);
        let guard_caught = bare_signs[2].bytes != respray_c.bytes;
        assert!(
            guard_caught,
            "the binding-level guard would MISS the original-selection — it must not"
        );
        // ...and the same project WITH the supplied edit passes the
        // guard upward (both directions, again).
        let (supplied_signs, _) = store_textures(&project_c, &lots_c, &[(2, respray_c.reference)]);
        assert_eq!(supplied_signs[2].bytes, respray_c.bytes);
        project_c.close().expect("the control-C project closes");
        fs::remove_dir_all(&root_c).expect("the disposable scratch is removed");

        println!(
            "STREET-SIG-CONTROL re-instation=caught pre-edit=caught binding-level=caught \
             upward-pass=confirmed"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }
}

// ===================================================================
// EXPERIENCE-CONNECT — one complete experience flow through the
// assignment door, driven identically from the scripted surface and
// the human surface, saved and reopened in a fresh session, and
// drawn at the pod's real viewing resolution.
//
// THE FLOW. A generated sign face (the row's own art) binds to an
// object through the ONE shared command `ProjectService::bind_sign`
// — the composition the active-sign cold-start battery proved, now
// owned by the service: mint the single-reference definition named
// "<object name> sign" through the composition boundary (the D2A law
// gates the newly introduced reference), then switch the object's
// instance pointer in its own journaled revision. The scripted
// client (`--app bind-sign`) and the human (the hub's bind form,
// witnessed by the lib battery) drive THAT command; this module
// proves (1) the flow's service-level truth across a genuine fresh
// reopen, (2) the scripted arm and the shared command produce the
// SAME binding witness, and (3) at 1280×720 — Night Market's own
// viewing resolution — the reopened project's ACTIVE assignment is
// what draws: visible at the arrival pose with its lettering
// resolving, the rebind's pixels CONTAINED to the bound lot's band,
// zero pixels changed at a look-away pose, a wet ground reflecting
// the row, and the wet-capable program drawing the legacy (dry)
// truth BYTE-IDENTICALLY until a frame asks for wet.
//
// THE CONTROLS. The look-away frame (every lot behind the camera):
// the rebind changes ZERO pixels there — the changed-pixel claim is
// non-vacuous only because the uniform control holds. The legacy
// reference: an independent attach of the same store-bound row with
// `ground: None` (the street's historical shape) captures
// byte-identical to the wet-capable program's dry frames — the
// GroundPlan is inert data until `SceneFrame.wet` asks for it.
//
// The pixel claims are DEVICE MEASUREMENTS on the driven adapter
// (software-labeled via `device_note` when the adapter is lavapipe),
// captured with the battery's UNCHANGED capture machinery at the
// window's real extent; the reflection and lettering bars are
// calibrated from this pod's measured runs (inferred-from-measurement
// thresholds, not analytic laws). The store is the ONLY texture
// source: every bound byte below is read back through the reopened
// project's own recovery law — never a remembered binding.
// ===================================================================

#[cfg(feature = "sqlite")]
mod experience_connect {
    use std::collections::HashSet;
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    use super::active_sign_coldstart::recover_active_sign;
    use super::sign_edit_matrix::{
        Identity, LotArt, SHARED_SLOTS, bind_store_textures, cook_source, recorded_refs,
        scratch_root, sign_asset, store_textures,
    };
    use super::*;

    use engine_renderer::{GroundPlan, GroundRole, WetFrame};
    use engine_slice::app::{AssetDurability, ProjectService};
    use engine_slice::math::{camera_rotation, camera_view, mul, perspective};

    /// The pod's real viewing resolution — Night Market's own SIZE
    /// (the street batteries' 256×256 analysis frames stay what they
    /// are; this flow is witnessed at the resolution a human sees).
    const VIEW_SIZE: (u32, u32) = (1280, 720);

    /// The flow's rebind: lot 2's sign switches onto lot 3's OWN
    /// generated face — a different EXISTING identity, no new art.
    const REBIND_LOT: usize = 2;
    const FACE_TAKE: usize = 3;

    // ---- the projection machinery AT AN ARBITRARY EXTENT ----
    // `common/street.rs` stays byte-frozen (three batteries share its
    // 256 law); these are its shape generalized to the window extent,
    // the same house math (`FOV_Y`, `NEAR`, `FAR`, true aspect) at
    // the viewing resolution.

    fn view_proj_at(aim: street::Aim, size: (u32, u32)) -> engine_slice::math::Mat4 {
        mul(
            &perspective(
                street::FOV_Y,
                size.0 as f32 / size.1 as f32,
                street::NEAR,
                street::FAR,
            ),
            &camera_view(aim.eye, aim.yaw, aim.pitch, 0.0),
        )
    }

    /// The pixel's center ray at the given extent (the mirror of
    /// `street::pixel_ray` with the window's true aspect).
    fn pixel_ray_at(aim: street::Aim, size: (u32, u32), pixel: (u32, u32)) -> [f32; 3] {
        let ndc_x = 2.0 * (pixel.0 as f32 + 0.5) / size.0 as f32 - 1.0;
        let ndc_y = 1.0 - 2.0 * (pixel.1 as f32 + 0.5) / size.1 as f32;
        let aspect = size.0 as f32 / size.1 as f32;
        let ray_camera = [
            ndc_x * aspect / street::focal(),
            ndc_y / street::focal(),
            -1.0,
        ];
        let rotation = camera_rotation(aim.yaw, aim.pitch, 0.0);
        [
            rotation[0][0] * ray_camera[0]
                + rotation[1][0] * ray_camera[1]
                + rotation[2][0] * ray_camera[2],
            rotation[0][1] * ray_camera[0]
                + rotation[1][1] * ray_camera[1]
                + rotation[2][1] * ray_camera[2],
            rotation[0][2] * ray_camera[0]
                + rotation[1][2] * ray_camera[1]
                + rotation[2][2] * ray_camera[2],
        ]
    }

    /// The analytic sign-band UV of one pixel at the given extent
    /// (the mirror of `street::sign_uv_lot`).
    fn sign_uv_at(
        lot_x: f32,
        aim: street::Aim,
        size: (u32, u32),
        pixel: (u32, u32),
    ) -> Option<[f32; 2]> {
        let ray = pixel_ray_at(aim, size, pixel);
        if ray[2] >= 0.0 {
            return None;
        }
        let distance = -aim.eye[2] / ray[2];
        if distance <= 0.0 {
            return None;
        }
        let hit_x = aim.eye[0] + distance * ray[0];
        let hit_y = aim.eye[1] + distance * ray[1];
        let u = (hit_x - (lot_x - SHOP_FRONT_HALF_WIDTH)) * 0.25;
        let v = (hit_y - SHOP_SIGN_BOTTOM) * 2.5;
        ((0.0..=2.0).contains(&u) && (0.0..=2.0).contains(&v)).then_some([u, v])
    }

    /// Every pixel whose center ray hits the band (the containment
    /// set — the full hit set, ring included, the C3 law's shape).
    fn band_pixels_at(lot_x: f32, aim: street::Aim) -> Vec<((u32, u32), [f32; 2])> {
        let mut pixels = Vec::new();
        for y in 0..VIEW_SIZE.1 {
            for x in 0..VIEW_SIZE.0 {
                if let Some(uv) = sign_uv_at(lot_x, aim, VIEW_SIZE, (x, y)) {
                    pixels.push(((x, y), uv));
                }
            }
        }
        pixels
    }

    /// The 4-neighbour dilation at the viewing extent (the
    /// containment law's +1 boundary allowance).
    fn dilate_view(pixels: &[((u32, u32), [f32; 2])]) -> HashSet<(u32, u32)> {
        let mut set = HashSet::new();
        for ((x, y), _) in pixels {
            for (dx, dy) in [(0_i64, 0_i64), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (*x as i64 + dx, *y as i64 + dy);
                if nx >= 0 && ny >= 0 && (nx as u32) < VIEW_SIZE.0 && (ny as u32) < VIEW_SIZE.1 {
                    set.insert((nx as u32, ny as u32));
                }
            }
        }
        set
    }

    fn changed_view(a: &CapturedFrame, b: &CapturedFrame) -> Vec<(u32, u32)> {
        assert_eq!(a.bytes.len(), b.bytes.len(), "the captures share a size");
        let (w, h) = VIEW_SIZE;
        assert_eq!(a.bytes.len(), (w * h * 4) as usize, "the RGBA8 capture law");
        assert_eq!(
            (a.width, a.height),
            VIEW_SIZE,
            "the capture took the window extent"
        );
        (0..(w * h) as usize)
            .filter(|&index| a.bytes[index * 4..index * 4 + 4] != b.bytes[index * 4..index * 4 + 4])
            .map(|index| ((index as u32) % w, (index as u32) / w))
            .collect()
    }

    /// The texel-boundary margin of one sign-band UV (the safe-pixel
    /// sampler's own axis law, at the sign extent).
    fn texel_margin(uv: [f32; 2]) -> f32 {
        let axis = |value: f32, extent: u32| {
            let texel_space = value * extent as f32 - 0.5;
            0.5 - (texel_space - texel_space.round()).abs()
        };
        axis(uv[0], SIGN_EXTENT.0).min(axis(uv[1], SIGN_EXTENT.1))
    }

    /// The pixels brightened by the wet pass, Night Market's law:
    /// the LOWER QUARTER of the (top-first) capture, any channel up
    /// by more than 30 — merely darkening the road passes a plain
    /// difference test; this one requires RETURNED LIGHT.
    fn brightened_lower_quarter(wet: &CapturedFrame, dry: &CapturedFrame) -> usize {
        let offset = wet.bytes.len() * 3 / 4;
        wet.bytes[offset..]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dry.bytes[offset..].as_chunks::<4>().0)
            .filter(|(a, b)| (0..3).any(|i| a[i].saturating_sub(b[i]) > 30))
            .count()
    }

    // ---- the capture machinery at the viewing extent ----

    fn submit_view_frame(
        renderer: &mut Renderer,
        app: &mut ShellApp,
        aim: street::Aim,
        post: bool,
        wet: bool,
    ) -> CapturedFrame {
        // The reflection pass lives inside the post chain's scene
        // pass (Night Market's own driving form: post is the wet
        // frame's carrier).
        assert!(!wet || post, "a wet frame rides the post chain");
        renderer.request_frame_capture().expect("capture requested");
        let presented = renderer
            .submit_frame(FrameSubmission {
                camera: FrameCamera {
                    view_proj: view_proj_at(aim, VIEW_SIZE),
                    eye: aim.eye,
                },
                output: OutputTarget {
                    window_size: VIEW_SIZE,
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light: street_light(),
                    shadows: None,
                    population_snapshot: None,
                    population: None,
                    sky: None,
                    post,
                    wet: wet.then_some(WetFrame { ripple: None }),
                }),
            })
            .expect("the view frame presents")
            .presented;
        assert!(presented);
        let _ = app.frame();
        renderer
            .take_frame_capture()
            .expect("the capture is read back")
            .expect("one capture per request")
    }

    /// Two warm-up frames then the captured one (the C3 capture row's
    /// stability discipline at the window's real extent).
    fn capture_view(
        renderer: &mut Renderer,
        app: &mut ShellApp,
        aim: street::Aim,
        post: bool,
        wet: bool,
    ) -> CapturedFrame {
        for _ in 0..2 {
            let _ = submit_view_frame(renderer, app, aim, post, wet);
        }
        submit_view_frame(renderer, app, aim, post, wet)
    }

    // ---- the poses (world geometry; the extent belongs to the
    // projection, not the camera) ----

    /// The arrival pose: close on the bound lot, the sign band
    /// centred (the C3/C4 close pose's own shape).
    fn arrival_pose(lot: usize) -> street::Aim {
        product_close_pose(lot)
    }

    /// A pose with the road plate filling the frame's lower half —
    /// the wet pair's seat (the receiver must be ON screen for a
    /// reflection to land on).
    fn wet_pose() -> street::Aim {
        aim_at([16.0, 2.6, 14.0], [16.0, 2.2, 0.0])
    }

    /// The look-away pose: eye on the street line, turned AWAY (all
    /// lots behind the camera plane) — the uniform control frame.
    fn look_away_pose() -> street::Aim {
        aim_at([16.0, 2.0, 30.0], [16.0, 2.0, 40.0])
    }

    // ---- the wet-capable program (existing public surfaces only) ----

    /// The row's WET PLAN in the Night Market's own role shape (one
    /// primitive per draw): the receiver is the bound lot's road
    /// plate (slot 6, the y = 0 quad), and the reflected roles are
    /// every lot's brick, sign, awning, and door surfaces. Pure
    /// DATA until a frame asks `wet`.
    fn ground_plan(draws: &[std::ops::Range<u32>]) -> GroundPlan {
        let role = |lot: usize, slot: usize| GroundRole {
            primitive: (lot * SLOT_COUNT + slot) as u32,
            range: draws[lot * SLOT_COUNT + slot].clone(),
        };
        GroundPlan {
            receiver: role(REBIND_LOT, 6),
            receiver_plane_y: 0.0,
            reflected: (0..STREET_LOTS)
                .flat_map(|lot| [0usize, 1, 2, 3].map(move |slot| role(lot, slot)))
                .collect(),
        }
    }

    // ---- the flow's authoring on the SHARED command ----

    /// Author the row WITHOUT the bind: the five lot objects, the
    /// seven shared surfaces on the attach door, and the five
    /// EXISTING generated sign faces registered through the A1 door.
    /// The signs are deliberately NOT attached (two doors naming one
    /// identity is the ambiguity the recovery law refuses) and NO
    /// definition is minted — the bind itself is the flow.
    fn author_row_unsigned(project_dir: &Path) -> (ProjectService, Vec<LotArt>) {
        let mut project =
            ProjectService::create(project_dir).expect("the disposable project is created");
        let mut shared = Vec::new();
        for slot in SHARED_SLOTS {
            let asset = product_texture(0, slot);
            let cooked = cook_source(&asset, &format!("experience shared slot {slot}"));
            let registered = project
                .register_cooked_texture(&cooked)
                .expect("the shared identity registers through the A1 door");
            assert!(
                matches!(registered.durability, AssetDurability::Published { .. }),
                "the first publication is the staged/verified/atomic door"
            );
            shared.push(Identity {
                reference: registered.reference,
                bytes: asset.bytes,
                digest: hex32(&cooked.digest),
            });
        }
        let mut lots = Vec::new();
        for lot in 0..STREET_LOTS {
            let object = project
                .create_object(
                    format!("Lot {lot}"),
                    [STREET_LOT_PITCH * lot as f32, 0.0, 0.0],
                )
                .expect("the lot object is authored");
            let sign = sign_asset(lot);
            let cooked = cook_source(&sign, &format!("experience sign lot {lot}"));
            let registered = project
                .register_cooked_texture(&cooked)
                .expect("the sign identity registers through the A1 door");
            for identity in &shared {
                project
                    .attach_asset(object, identity.reference)
                    .expect("the scene acknowledges the shared reference");
            }
            lots.push(LotArt {
                object,
                sign: Identity {
                    reference: registered.reference,
                    bytes: sign.bytes,
                    digest: hex32(&cooked.digest),
                },
                shared: shared.clone(),
            });
        }
        (project, lots)
    }

    /// THE FLOW'S AUTHORING: the unsigned row, then EVERY lot's own
    /// generated face bound through the one shared command (the
    /// exact call the hub's bind form and `--app bind-sign` drive).
    fn author_bound_row(project_dir: &Path, label: &str) -> (ProjectService, Vec<LotArt>) {
        let (mut project, lots) = author_row_unsigned(project_dir);
        for art in &lots {
            project
                .bind_sign(art.object, art.sign.reference)
                .unwrap_or_else(|error| panic!("{label}: the flow's bind commits: {error}"));
        }
        (project, lots)
    }

    /// The flow's service-level truth: a bound row SAVED and reopened
    /// in a fresh session names every lot's own generated face active
    /// (the recovery law, read from the reopened project alone), the
    /// store serves the GENERATED face bytes for the active
    /// assignment, the bound sign never rides the attach set, and the
    /// flow's rebind — lot 2 onto face 3, the SAME command — switches
    /// what the reopened project names, leaving the superseded
    /// definition standing as history that nothing instantiates.
    #[test]
    fn the_flow_binds_survives_a_fresh_reopen_and_switches_through_the_same_door() {
        let root = scratch_root("flow");
        let project_dir = root.join("project");
        let (project, lots) = author_bound_row(&project_dir, "the authored flow");
        project.close().expect("the authored project closes");

        // THE FRESH REOPEN: the project alone names each lot's OWN
        // generated face, and the store serves exactly the generated
        // bytes for it (the only texture source, the only selector).
        let project = ProjectService::open(&project_dir).expect("the cold reopen");
        for (lot, art) in lots.iter().enumerate() {
            let active = recover_active_sign(&project, art.object)
                .expect("the reopened project names exactly one active sign");
            assert_eq!(
                active.reference, art.sign.reference,
                "lot {lot}'s active IS its bind"
            );
            assert_eq!(
                project
                    .read_cooked_texture(&active.reference)
                    .expect("the store serves the active face")
                    .asset
                    .bytes,
                generated_sign_face(lot),
                "the active assignment serves the GENERATED face bytes"
            );
            assert!(
                !recorded_refs(&project, art.object).contains(&art.sign.reference.hash.hex()),
                "lot {lot}'s bound sign rides the definition alone, never the attach set"
            );
        }
        project.close().expect("the reopened project closes");

        // THE SWITCH: the SAME shared command binds lot 2 onto face
        // 3 — a different EXISTING identity, no new art.
        let mut project = ProjectService::open(&project_dir).expect("the switch reopen");
        let superseded = project
            .document()
            .objects()
            .iter()
            .find(|held| held.id == lots[REBIND_LOT].object)
            .expect("the lot stands")
            .definition
            .expect("the lot instantiates its bind");
        project
            .bind_sign(lots[REBIND_LOT].object, lots[FACE_TAKE].sign.reference)
            .expect("the rebind commits through the same door");
        project.close().expect("the switched project closes");

        let project = ProjectService::open(&project_dir).expect("the post-switch reopen");
        let active = recover_active_sign(&project, lots[REBIND_LOT].object)
            .expect("the reopened project names the switch");
        assert_eq!(
            active.reference, lots[FACE_TAKE].sign.reference,
            "the active assignment IS the rebind"
        );
        assert_ne!(active.definition, superseded, "the instance pointer moved");
        let prior = project
            .definition_with(superseded)
            .expect("the superseded definition stands in the document");
        assert_eq!(prior.assets.as_slice(), [lots[REBIND_LOT].sign.reference]);
        assert!(
            project
                .document()
                .objects()
                .iter()
                .all(|held| held.definition != Some(superseded)),
            "nothing instantiates the superseded definition (history, never active)"
        );
        // Lot 3 is untouched by lot 2's switch — its own bind stands.
        let lot_three = recover_active_sign(&project, lots[FACE_TAKE].object)
            .expect("lot 3 still names its own active sign");
        assert_eq!(lot_three.reference, lots[FACE_TAKE].sign.reference);
        project.close().expect("the witness project closes");
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// THE DUAL-SURFACE IDENTITY: two identically-authored projects —
    /// one bound IN-PROCESS through the shared command (what the
    /// hub's human bind form calls), one bound by the REAL BINARY's
    /// scripted arm (`--app bind-sign`, a fresh process per bind) —
    /// produce the SAME binding witness from their own fresh reopens:
    /// the same minted definition IDs, the same `"<object> sign"`
    /// names, the same single-reference sets, the same recorded
    /// (attach) sets. The typed refusals answer identically from both
    /// surfaces too. What is compared is the BINDING, never the
    /// sqlite container's bytes.
    #[test]
    fn the_scripted_arm_and_the_shared_command_produce_the_same_binding() {
        let root = scratch_root("dual");
        let in_process = root.join("in-process");
        let scripted = root.join("scripted");

        // SURFACE ONE: the shared command, in-process (the human
        // surface's own implementation — the hub form calls exactly
        // this).
        let (project, lots) = author_bound_row(&in_process, "the in-process surface");
        project.close().expect("the in-process project closes");

        // SURFACE TWO: the same authoring, then the REAL BINARY binds
        // every lot from a fresh process per bind.
        let (project, lots_two) = author_row_unsigned(&scripted);
        let pairs: Vec<(u64, String)> = lots_two
            .iter()
            .map(|art| (art.object, art.sign.reference.hash.hex()))
            .collect();
        project.close().expect("the scripted project closes");
        let scripted_path = scripted.to_str().unwrap();
        for (object, hex) in &pairs {
            let output = Command::new(env!("CARGO_BIN_EXE_engine-slice"))
                .args([
                    "--app",
                    "bind-sign",
                    scripted_path,
                    &object.to_string(),
                    hex,
                ])
                .output()
                .expect("the real binary spawns");
            assert!(
                output.status.success(),
                "the scripted bind committed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                stdout.contains(&format!("object {object} \"Lot"))
                    && stdout.contains(&format!("bound sign {hex}")),
                "the success line names the bind: {stdout}"
            );
        }

        // THE WITNESSES: the two reopened projects answer IDENTICALLY
        // (definition IDs, names, single-reference sets, attach sets
        // — the object IDs match by construction).
        let witness =
            |dir: &Path, lots: &[LotArt]| -> Vec<(u64, String, Vec<String>, Vec<String>)> {
                let project = ProjectService::open(dir).expect("the witness reopen");
                let rows: Vec<(u64, String, Vec<String>, Vec<String>)> = lots
                    .iter()
                    .map(|art| {
                        let active = recover_active_sign(&project, art.object)
                            .expect("the witness project names an active sign");
                        let definition = project
                            .definition_with(active.definition)
                            .expect("the active definition stands");
                        (
                            active.definition,
                            definition.name.clone(),
                            definition
                                .assets
                                .iter()
                                .map(|reference| reference.hash.hex())
                                .collect(),
                            recorded_refs(&project, art.object),
                        )
                    })
                    .collect();
                project.close().expect("the witness project closes");
                rows
            };
        let one = witness(&in_process, &lots);
        let two = witness(&scripted, &lots_two);
        assert_eq!(
            one.len(),
            STREET_LOTS,
            "anti-vacuity: every lot carries a witness"
        );
        for (row, (definition, name, references, recorded)) in one.iter().enumerate() {
            assert_eq!(
                *definition, two[row].0,
                "lot {row}'s minted definition ID matches"
            );
            assert_eq!(
                name,
                &format!("Lot {row} sign"),
                "the definition is named the object's sign"
            );
            assert_eq!(name, &two[row].1);
            assert_eq!(references, &vec![lots[row].sign.reference.hash.hex()]);
            assert_eq!(
                *references, two[row].2,
                "lot {row}'s single reference matches"
            );
            assert_eq!(*recorded, two[row].3, "lot {row}'s attach set matches");
        }

        // THE TYPED REFUSALS ANSWER IDENTICALLY: an unknown object
        // refuses from the in-process door with the same sentence the
        // scripted arm prints (the shared command's own refusal,
        // never a surface-specific rewrite).
        let mut project = ProjectService::open(&in_process).unwrap();
        let refusal = project
            .bind_sign(999, lots[0].sign.reference)
            .expect_err("the unknown object refuses in-process too");
        let in_process_text = refusal.to_string();
        project.close().unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_engine-slice"))
            .args(["--app", "bind-sign", scripted_path, "999", &pairs[0].1])
            .output()
            .expect("the real binary spawns");
        assert!(!output.status.success());
        let scripted_text = String::from_utf8_lossy(&output.stderr).to_string();
        let core = in_process_text
            .lines()
            .find(|line| line.contains("no object with ID 999"))
            .expect("the in-process refusal names the id");
        assert!(
            scripted_text.contains(core.trim()),
            "the scripted refusal carries the same sentence:\n{scripted_text}"
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// THE DEVICE LEG at the pod's real viewing resolution (1280×720
    /// — Night Market's own extent; `#[ignore]`d, driven on the
    /// vendored lavapipe by the evidence run and SOFTWARE-labeled
    /// through `device_note`). The flow end to end through the
    /// pixels: author the row on the shared command, close, reopen
    /// (the project alone names every active assignment and the
    /// store is the ONLY texture source), draw; the LEGACY control
    /// (an independent `ground: None` attach of the same store-bound
    /// row) draws the dry truth BYTE-IDENTICALLY — the GroundPlan is
    /// inert data until a frame asks `wet`; the flow's rebind (lot 2
    /// onto face 3, the same command) then changes pixels ONLY
    /// inside the bound lot's sign band (+1 dilation) at the arrival
    /// and overview poses, changes ZERO pixels at the look-away pose
    /// (the uniform control), leaves every neighbour band
    /// byte-identical, and the reopened project's ACTIVE assignment
    /// is exactly what draws: the arrival pose resolves the new
    /// face's lettering (the C4 close oracle against the STORE's
    /// bytes, plus the ink/gap contrast law), and the wet ground
    /// RETURNS LIGHT (Night Market's brightened-lower-quarter law,
    /// pod-calibrated) reproducibly.
    #[test]
    #[ignore = "requires a Vulkan drawable and validation layer"]
    fn the_bound_sign_draws_from_the_reopened_project_at_the_viewing_resolution() {
        let _guard = sdl_lock();
        let root = scratch_root("experience-view");
        let project_dir = root.join("project");

        // PHASE 1 — author the flow (every lot bound to its own
        // generated face through the shared command), then close:
        // what follows are all FRESH sessions.
        let (project, lots) = author_bound_row(&project_dir, "the device flow");
        project.close().expect("the authored project closes");

        let lot_x = STREET_LOT_PITCH * REBIND_LOT as f32;
        let arrival = arrival_pose(REBIND_LOT);
        let overview = product_overview_pose();
        let look = look_away_pose();
        let wet_view = wet_pose();

        // PHASE 2 — the PRE captures: reopen, read the active
        // assignments the PROJECT names, bind the store bytes, draw.
        let project = ProjectService::open(&project_dir).expect("the pre reopen");
        let mut pre_overrides = Vec::new();
        for (lot, art) in lots.iter().enumerate() {
            let active = recover_active_sign(&project, art.object)
                .expect("the reopened project names every active sign");
            assert_eq!(
                active.reference, art.sign.reference,
                "lot {lot}'s active IS its bind"
            );
            pre_overrides.push((lot, active.reference));
        }
        let (pre_signs, pre_shared) = store_textures(&project, &lots, &pre_overrides);
        project.close().expect("the pre project closes");
        for (lot, face) in pre_signs.iter().enumerate() {
            assert_eq!(
                face.bytes,
                generated_sign_face(lot),
                "the pre row serves the generated faces from the store"
            );
        }

        let mut app = ShellApp::new(ShellConfig {
            title: "experience-connect viewing resolution".into(),
            width: VIEW_SIZE.0,
            height: VIEW_SIZE.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the viewing-resolution shell opens");

        let (mut scene, plan) = product_scene_excluded(&[], false);
        scene.ground = Some(ground_plan(&scene.mesh.draws));
        bind_store_textures(&mut scene, &plan, &pre_signs, &pre_shared);
        let mut renderer = fresh_renderer(&mut app);
        let (gpu_name, device_type, _) = hardware_of(&renderer);
        renderer
            .attach_program_experimental(scene, PerMaterialSamplers)
            .expect("the wet-capable store-bound row attaches under explicit B");
        let pre_arrival = capture_view(&mut renderer, &mut app, arrival, false, false);
        let pre_overview = capture_view(&mut renderer, &mut app, overview, false, false);
        let pre_look = capture_view(&mut renderer, &mut app, look, false, false);
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "validation clean pre-edit"
        );
        drop(renderer);

        // THE LEGACY CONTROL: an independent attach of the SAME
        // store-bound row WITHOUT a ground plan — the street's
        // historical shape — draws the same dry truth byte-for-byte.
        let (mut legacy, legacy_plan) = product_scene_excluded(&[], false);
        assert!(
            legacy.ground.is_none(),
            "the legacy shape is the street's own dry program"
        );
        bind_store_textures(&mut legacy, &legacy_plan, &pre_signs, &pre_shared);
        let mut renderer = fresh_renderer(&mut app);
        renderer
            .attach_program_experimental(legacy, PerMaterialSamplers)
            .expect("the legacy store-bound row attaches");
        let legacy_arrival = capture_view(&mut renderer, &mut app, arrival, false, false);
        let legacy_overview = capture_view(&mut renderer, &mut app, overview, false, false);
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "validation clean on the legacy attach"
        );
        drop(renderer);
        assert_eq!(
            legacy_arrival.bytes, pre_arrival.bytes,
            "the wet-capable program draws the legacy dry truth BYTE-IDENTICALLY at the \
             arrival pose (the GroundPlan is inert data until a frame asks wet)"
        );
        assert_eq!(
            legacy_overview.bytes, pre_overview.bytes,
            "the wet-capable program draws the legacy dry truth BYTE-IDENTICALLY at the \
             overview pose"
        );

        // PHASE 3 — the flow's operation, a fresh session: the SAME
        // shared command binds lot 2 onto lot 3's own existing face.
        let mut project = ProjectService::open(&project_dir).expect("the rebind reopen");
        project
            .bind_sign(lots[REBIND_LOT].object, lots[FACE_TAKE].sign.reference)
            .expect("the rebind commits through the shared command");
        project.close().expect("the rebound project closes");

        // PHASE 4 — the POST captures: a fresh reopen NAMES the swap
        // (before any renderer exists), the store serves the new
        // bytes, and the row draws.
        let project = ProjectService::open(&project_dir).expect("the post reopen");
        let mut post_overrides = Vec::new();
        for (lot, art) in lots.iter().enumerate() {
            let active = recover_active_sign(&project, art.object)
                .expect("the reopened project names every active sign");
            post_overrides.push((lot, active.reference));
        }
        assert_eq!(
            post_overrides[REBIND_LOT].1, lots[FACE_TAKE].sign.reference,
            "the reopened project alone names the swap"
        );
        let (post_signs, post_shared) = store_textures(&project, &lots, &post_overrides);
        project.close().expect("the post project closes");
        assert_eq!(
            post_signs[REBIND_LOT].bytes,
            generated_sign_face(FACE_TAKE),
            "the swapped slot serves lot 3's GENERATED face, read from the store"
        );

        let (mut scene, plan) = product_scene_excluded(&[], false);
        scene.ground = Some(ground_plan(&scene.mesh.draws));
        bind_store_textures(&mut scene, &plan, &post_signs, &post_shared);
        let mut renderer = fresh_renderer(&mut app);
        renderer
            .attach_program_experimental(scene, PerMaterialSamplers)
            .expect("the rebound wet-capable row attaches");
        let post_arrival = capture_view(&mut renderer, &mut app, arrival, false, false);
        let post_overview = capture_view(&mut renderer, &mut app, overview, false, false);
        let post_look = capture_view(&mut renderer, &mut app, look, false, false);
        let post_wet = capture_view(&mut renderer, &mut app, wet_view, true, true);
        let post_wet_again = capture_view(&mut renderer, &mut app, wet_view, true, true);
        let post_wet_dry = capture_view(&mut renderer, &mut app, wet_view, true, false);
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "validation clean post-edit"
        );
        drop(renderer);

        // ---- THE LAWS ----

        // 1. The bound band DOMINATES the arrival pose (anti-vacuity
        //    for every arrival-pose claim below).
        let band_arrival = band_pixels_at(lot_x, arrival);
        let band_overview = band_pixels_at(lot_x, overview);
        assert!(
            band_arrival.len() > 20_000,
            "the bound sign band is visible at the arrival pose (band pixels: {})",
            band_arrival.len()
        );
        assert!(
            band_overview.len() > 300,
            "the bound sign band is visible at the overview pose (band pixels: {})",
            band_overview.len()
        );

        // 2. THE CONTAINMENT LAW at both poses: the rebind's changed
        //    pixels all sit inside the bound lot's band (+1).
        let band_set_arrival = dilate_view(&band_arrival);
        let changed_arrival = changed_view(&pre_arrival, &post_arrival);
        let outside_arrival: Vec<(u32, u32)> = changed_arrival
            .iter()
            .copied()
            .filter(|p| !band_set_arrival.contains(p))
            .collect();
        assert!(
            !changed_arrival.is_empty() && outside_arrival.is_empty(),
            "the containment law at the arrival pose: the rebind changes {} pixels, ALL \
             inside the bound band (+1); outside: {} {:#?}",
            changed_arrival.len(),
            outside_arrival.len(),
            &outside_arrival[..outside_arrival.len().min(8)],
        );
        let band_set_overview = dilate_view(&band_overview);
        let changed_overview = changed_view(&pre_overview, &post_overview);
        let outside_overview: Vec<(u32, u32)> = changed_overview
            .iter()
            .copied()
            .filter(|p| !band_set_overview.contains(p))
            .collect();
        assert!(
            !changed_overview.is_empty() && outside_overview.is_empty(),
            "the containment law at the overview pose: the rebind changes {} pixels, ALL \
             inside the bound band (+1); outside: {} {:#?}",
            changed_overview.len(),
            outside_overview.len(),
            &outside_overview[..outside_overview.len().min(8)],
        );

        // 3. Every NEIGHBOUR band is byte-identical across the rebind
        //    (identity AND pixels — the neighbours were never touched).
        let mut neighbour_pixels_checked = 0_usize;
        for neighbour in (0..STREET_LOTS).filter(|lot| *lot != REBIND_LOT) {
            for ((x, y), _) in band_pixels_at(STREET_LOT_PITCH * neighbour as f32, overview) {
                let index = ((y * VIEW_SIZE.0 + x) * 4) as usize;
                assert_eq!(
                    pre_overview.bytes[index..index + 4],
                    post_overview.bytes[index..index + 4],
                    "neighbour lot {neighbour}'s sign pixels are byte-identical across \
                     the rebind"
                );
                neighbour_pixels_checked += 1;
            }
        }
        assert!(
            neighbour_pixels_checked > 1_000,
            "anti-vacuity: neighbour bands were seen"
        );

        // 4. THE UNIFORM CONTROL: at the look-away pose (every lot
        //    behind the camera) the rebind changes ZERO pixels — the
        //    containment claim is non-vacuous because this holds.
        let changed_look = changed_view(&pre_look, &post_look);
        assert!(
            changed_look.is_empty(),
            "the look-away frame is UNIFORM across the rebind (changed: {changed_look:?})"
        );

        // 5. LETTERING resolves at the arrival pose against the
        //    STORE's bytes: the C4 close oracle at the safe pixel
        //    (tolerance 2 — level-0 service at this distance), and
        //    the ink/gap contrast law across the texel-centred band
        //    pixels. The face is the ACTIVE assignment read from the
        //    REOPENED project — the flow's own bytes.
        let face = &post_signs[REBIND_LOT].bytes;
        let (safe_pixel, safe_uv, safe_margin) = safe_sign_pixel(&band_arrival)
            .expect("the band carries texel-safe pixels at the arrival pose");
        assert!(
            safe_margin >= 0.25,
            "the safe pixel is texel-centred (margin {safe_margin})"
        );
        let safe_expected = lit_pixel(
            bilinear_texel(face, SIGN_EXTENT, safe_uv),
            [0.0, 0.0, 1.0],
            sign_world_lot(lot_x, safe_uv),
            arrival.eye,
        );
        let safe_sampled = post_arrival.pixel_rgba(safe_pixel.0, safe_pixel.1);
        assert!(
            channel_distance(safe_sampled, safe_expected) <= 2,
            "the bound face's lettering resolves at the arrival pose \
             (sampled {safe_sampled:?} vs expected {safe_expected:?})"
        );
        let mut sampled_pairs: Vec<(u64, u64)> = Vec::new();
        for (pixel, uv) in &band_arrival {
            if texel_margin(*uv) < 0.4 {
                continue;
            }
            let expected = lit_pixel(
                bilinear_texel(face, SIGN_EXTENT, *uv),
                [0.0, 0.0, 1.0],
                sign_world_lot(lot_x, *uv),
                arrival.eye,
            );
            let expected_luma =
                (u64::from(expected[0]) + u64::from(expected[1]) + u64::from(expected[2])) / 3;
            let sampled = post_arrival.pixel_rgba(pixel.0, pixel.1);
            let luma = (u64::from(sampled[0]) + u64::from(sampled[1]) + u64::from(sampled[2])) / 3;
            sampled_pairs.push((expected_luma, luma));
        }
        // The face's OWN lit luminance range defines the classes (the
        // generated face is a dark ground with brighter glyph blocks;
        // absolute thresholds would silently misread the palette).
        let split = |pairs: &[(u64, u64)]| -> (Vec<u64>, Vec<u64>, u64, u64) {
            let expected: Vec<u64> = pairs.iter().map(|(e, _)| *e).collect();
            let mut sorted = expected.clone();
            sorted.sort_unstable();
            let (min, max) = (sorted[0], sorted[sorted.len() - 1]);
            let mid = (min + max) / 2;
            let mut ink: Vec<u64> = Vec::new();
            let mut gap: Vec<u64> = Vec::new();
            for (expected_luma, luma) in pairs {
                if *expected_luma < mid {
                    ink.push(*luma);
                } else if *expected_luma > mid {
                    gap.push(*luma);
                }
            }
            ink.sort_unstable();
            gap.sort_unstable();
            (ink, gap, min, max)
        };
        let (ink, gap, face_min, face_max) = split(&sampled_pairs);
        let mean = |v: &[u64]| v.iter().sum::<u64>() / v.len() as u64;
        println!(
            "STREET-EXP lettering: face luminance [{face_min}, {face_max}] sampled={} ink={} gap={} \
             ink_mean={} p90={} gap_mean={} p10={}",
            sampled_pairs.len(),
            ink.len(),
            gap.len(),
            if ink.is_empty() { 0 } else { mean(&ink) },
            if ink.is_empty() {
                0
            } else {
                ink[ink.len() * 9 / 10]
            },
            if gap.is_empty() { 0 } else { mean(&gap) },
            if gap.is_empty() {
                0
            } else {
                gap[gap.len() / 10]
            },
        );
        assert!(
            face_max > face_min + 40,
            "the bound face carries a real dark/bright split (lit luminance \
             [{face_min}, {face_max}])"
        );
        assert!(
            ink.len() > 300 && gap.len() > 300,
            "the bound face carries real ink and gap cells at the pose ({} ink, {} gap)",
            ink.len(),
            gap.len(),
        );
        assert!(
            mean(&gap) > mean(&ink) + 30 && ink[ink.len() * 9 / 10] < gap[gap.len() / 10],
            "the lettering resolves: the gap cells draw brighter than the ink cells with \
             SEPARATED distributions (ink mean {}, gap mean {})",
            mean(&ink),
            mean(&gap),
        );

        // 6. THE WET GROUND RETURNS LIGHT (Night Market's law at the
        //    pod's own extent, pod-calibrated bar): the wet frame
        //    brightens the receiver's screen region — merely dark
        //    road would pass a plain difference test, this one
        //    requires returned light — and the wet frames reproduce
        //    byte-identically.
        assert_ne!(
            post_wet.bytes, post_wet_dry.bytes,
            "the wet pass changes the frame (anti-vacuity)"
        );
        assert_eq!(
            post_wet.bytes, post_wet_again.bytes,
            "wet frames reproduce byte-identically"
        );
        let brightened = brightened_lower_quarter(&post_wet, &post_wet_dry);
        println!("STREET-EXP reflection: lower-quarter brightened pixels = {brightened}");
        assert!(
            brightened > 5_000,
            "the wet ground reflects the row back as LIGHT ({brightened} lower-quarter \
             pixels brightened — shopfront law, pod-calibrated)"
        );

        // ---- the evidence (device-measured on this adapter; the
        // software-device label rides device_note; the reflection and
        // lettering bars are INFERRED from this pod's measured runs)
        let ppms: Vec<String> = [
            ("experience-post-close", &post_arrival),
            ("experience-post-overview", &post_overview),
            ("experience-post-wet", &post_wet),
            ("experience-look-away", &post_look),
        ]
        .into_iter()
        .filter_map(|(name, frame)| write_evidence_ppm(name, frame))
        .collect();
        let result = json_obj(&[
            (
                "workload",
                json_str("experience-connect-viewing-resolution"),
            ),
            ("adapter", json_str(&format!("{gpu_name} — {device_type}"))),
            (
                "device_note",
                json_str(device_note(&gpu_name, &device_type)),
            ),
            ("view", json_str("1280x720")),
            (
                "pixel_law",
                json_str(
                    "device-measured on this adapter; reflection and lettering bars pod-calibrated (inferred from measured runs)",
                ),
            ),
            ("legacy_dry_identity", json_str("byte-identical")),
            ("changed_arrival", changed_arrival.len().to_string()),
            (
                "changed_arrival_outside_band",
                outside_arrival.len().to_string(),
            ),
            ("changed_overview", changed_overview.len().to_string()),
            (
                "changed_overview_outside_band",
                outside_overview.len().to_string(),
            ),
            ("changed_look_away", changed_look.len().to_string()),
            (
                "neighbour_pixels_verified",
                neighbour_pixels_checked.to_string(),
            ),
            ("lettering_ink", ink.len().to_string()),
            ("lettering_gap", gap.len().to_string()),
            ("lettering_ink_mean", mean(&ink).to_string()),
            ("lettering_gap_mean", mean(&gap).to_string()),
            ("wet_brightened_lower_quarter", brightened.to_string()),
            ("wet_reproducible", json_str("byte-identical")),
            ("validation_errors", "0".into()),
            ("ppms", json_str(&ppms.join(","))),
        ]);
        println!("STREET-RESULT-EXPERIENCE: {result}");
        let _ = write_evidence("result-experience.json", result.as_bytes());
        println!(
            "STREET-EXP experience: containment arrival={} overview={} look-away=0 neighbours={} \
             bytes-verified, lettering ink/gap {}/{} ({}/{} mean), wet brightened {brightened}, \
             legacy byte-identical, validation 0; host peak {}",
            changed_arrival.len(),
            changed_overview.len(),
            neighbour_pixels_checked,
            ink.len(),
            gap.len(),
            mean(&ink),
            mean(&gap),
            host_peak_label(),
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }
}

// ===================================================================
// REPRESENTATIVE USE — the release-route measurement harness
// (WAVE-4 SECOND BATCH ITEM 3, 2026-12-20)
// ===================================================================

/// THE REPRESENTATIVE-USE ROUTE (the wave-4 charter's item 3): a
/// repeatable release route through the named frame classes —
/// STATIONARY, WALKING, REVERSAL, TELEPORT, EDIT — at FIXED
/// resolution and presentation settings, with WARM (steady-state) and
/// COLD (fresh-process) passes, reported on FOUR SEPARATE AXES that
/// are never merged: (1) CPU frame-work p50/p99, (2) GPU render-pass
/// p50/p99 (software-ICd-labeled on this pod; the owner rig carries
/// the real-GPU numbers), (3) frame-deadline misses against the
/// documented budget, (4) transfer bytes (per-frame dynamic uploads
/// plus the scene-attach texture transfer), and (5) bounded residency
/// (device-memory/texture accounting + the process high-water mark)
/// — axes (4) and (5) are counters and marks, never averaged into
/// any timing number.
///
/// The cold pass starts sampling at the first submission. Project,
/// device and pipeline setup are in setup_to_present_ms, never in
/// per-frame percentiles. Edit latency ends after the first changed
/// frame (including warmup). Both spans end after the event pump.
///
/// TIMING HYGIENE (the established gate pattern): captures and
/// validation are OUT of the timing legs entirely — both timing legs
/// run with validation OFF (the leg asserts `validation_active ==
/// false` before sampling) and never request a capture; the
/// dedicated CORRECTNESS leg below runs validation ON, captures
/// PPMs, and verifies the edit survives a reopen — it measures
/// nothing and is never read as timing evidence.
///
/// THE FRAME BUDGET (documented, the `frame_grouping` law's number):
/// 16 666 667 ns = 1/60 s (the `--fps 60` product default). A
/// sample's CPU number missing the budget and a GPU sample missing
/// the budget are counted SEPARATELY, per class, and reported as
/// two miss counts per class, never combined.
///
/// SAME CONTENT, SAME CAMERA: the pose table below is fixed pure
/// float math (no RNG, no wall-clock input), the content is the
/// generated street fixture authored through the SHARED bind command (every
/// lot bound at authoring, the EDIT segment rebinds through the same
/// command — the #135 surface inside representative use), and the
/// knobs (resolution, sample counts, budget) are pinned once in
/// `scripts/use-route.env`, exported identically for every pass by
/// `scripts/use-route.sh`. The A/B protocol compares two builds of
/// the SAME tree with the SAME table; the paired-comparison
/// arithmetic lives in `scripts/use-route-summary.py`.
#[cfg(feature = "sqlite")]
mod representative_use {
    use std::fs;
    use std::path::Path;
    use std::time::Instant;

    use super::*;

    use super::active_sign_coldstart::recover_active_sign;
    use super::sign_edit_matrix::{
        Identity, LotArt, SHARED_SLOTS, bind_store_textures, cook_source, scratch_root, sign_asset,
        store_textures,
    };

    use engine_slice::app::{AssetDurability, ProjectService};
    use engine_slice::math::{camera_view, mul, perspective};

    fn source_identity_fields() -> Vec<(&'static str, String)> {
        let mut fields = Vec::new();
        if let Ok(revision) = std::env::var("POSTRUST_SOURCE_REVISION") {
            fields.push(("source_revision", json_str(&revision)));
        }
        if let Ok(tree) = std::env::var("POSTRUST_SOURCE_TREE") {
            fields.push(("source_tree", json_str(&tree)));
        }
        fields
    }

    /// The documented frame budget: 1/60 s in nanoseconds (the
    /// `frame_grouping` law's number, the product's `--fps 60`
    /// default). Override knob `USE_BUDGET_NS`.
    fn budget_ns() -> u64 {
        knob("USE_BUDGET_NS", 16_666_667)
    }

    /// One pinned knob: the baked default IS the value recorded in
    /// `scripts/use-route.env`; the kit script exports the file for
    /// every pass, so every pass runs the identical configuration.
    /// A non-integer value panics loudly (never a silent fallback).
    fn knob(name: &str, default: u64) -> u64 {
        match std::env::var(name) {
            Ok(value) => value
                .parse()
                .unwrap_or_else(|_| panic!("{name} requires an integer (got {value:?})")),
            Err(_) => default,
        }
    }

    /// The route's fixed presentation geometry.
    fn view_size() -> (u32, u32) {
        (
            knob("USE_WIDTH", 1280) as u32,
            knob("USE_HEIGHT", 720) as u32,
        )
    }

    /// The five named classes, in the fixed schedule order.
    const CLASSES: [&str; 5] = ["stationary", "walking", "reversal", "teleport", "edit"];

    struct ClassPlan {
        warmup: u64,
        samples: u64,
    }

    /// The fixed per-class plan (warm pass): warmup frames discarded,
    /// then samples measured. Cold pass: NO warmup, samples capped at
    /// `USE_COLD_SAMPLES`. Defaults are the pinned release-route
    /// shape mirrored in `scripts/use-route.env`.
    fn warm_plan() -> [ClassPlan; 5] {
        [
            ClassPlan {
                warmup: knob("USE_STILL_WARMUP", 60),
                samples: knob("USE_STILL_SAMPLES", 120),
            },
            ClassPlan {
                warmup: knob("USE_WALK_WARMUP", 30),
                samples: knob("USE_WALK_SAMPLES", 120),
            },
            ClassPlan {
                warmup: knob("USE_REVERSAL_WARMUP", 30),
                samples: knob("USE_REVERSAL_SAMPLES", 120),
            },
            ClassPlan {
                warmup: knob("USE_TELEPORT_WARMUP", 20),
                samples: knob("USE_TELEPORT_SAMPLES", 60),
            },
            ClassPlan {
                warmup: knob("USE_EDIT_WARMUP", 30),
                samples: knob("USE_EDIT_SAMPLES", 60),
            },
        ]
    }

    fn cold_samples() -> u64 {
        knob("USE_COLD_SAMPLES", 40)
    }

    /// The route's two anchor poses (the row's overview and the lot 2
    /// close-up — the file's own product poses, fixed by
    /// construction). The WALK interpolates between them; the
    /// REVERSAL replays the same table backwards (same camera,
    /// reversed); the TELEPORT discontinuously jumps between the two
    /// anchors; STATIONARY and EDIT hold the overview.
    fn anchors() -> (street::Aim, street::Aim) {
        (product_overview_pose(), product_close_pose(2))
    }

    /// The WALK table: `n` poses from the overview to the close-up.
    /// Pure deterministic float math — identical values every run on
    /// every platform (presentation-only camera bits, never an
    /// authored byte). The look-at tracks the anchors' own targets
    /// (the `product_overview_pose`/`product_close_pose(2)` aim
    /// points, lerped), the eye travels the street axis.
    fn walk_table(n: u64) -> Vec<street::Aim> {
        let (overview, close) = anchors();
        (0..n)
            .map(|k| {
                let t = if n <= 1 {
                    0.0
                } else {
                    k as f32 / (n - 1) as f32
                };
                let lerp =
                    |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
                let eye = lerp(overview.eye, close.eye);
                // The anchors' look-at points, restated from the same
                // constants the pose helpers use (overview aims
                // [16, 2, 0]; the lot 2 close aims [16, 3.6, 0]).
                let target = lerp([16.0, 2.0, 0.0], [2.0 * STREET_LOT_PITCH, 3.6, 0.0]);
                aim_at(eye, target)
            })
            .collect()
    }

    /// The pose a class presents at its sampled frame `k` of `n`.
    fn class_pose(class: usize, k: u64, n: u64, table: &[street::Aim]) -> street::Aim {
        let (overview, close) = anchors();
        match class {
            0 => overview,
            1 => table[k as usize],
            2 => table[(n - 1 - k) as usize],
            3 => {
                // The discontinuity at the class's midpoint: hold the
                // close pose, then ONE jump to the overview, hold.
                if k < n / 2 { close } else { overview }
            }
            _ => overview,
        }
    }

    /// One sampled frame's raw record (the separated per-frame
    /// quantities: CPU work, GPU pass time, dynamic upload bytes;
    /// residency is a boundary counter, never per-frame).
    struct Sample {
        class: &'static str,
        seq: u64,
        cpu_ns: u64,
        gpu_ms: Option<f64>,
        uploaded_bytes: u64,
    }

    /// The view projection at the route's fixed extent (the street
    /// fixture's own constants, the true aspect — the mirror of the
    /// experience module's `view_proj_at`).
    fn view_proj(aim: street::Aim, size: (u32, u32)) -> engine_slice::math::Mat4 {
        mul(
            &perspective(
                street::FOV_Y,
                size.0 as f32 / size.1 as f32,
                street::NEAR,
                street::FAR,
            ),
            &camera_view(aim.eye, aim.yaw, aim.pitch, 0.0),
        )
    }

    /// The timing leg's renderer: the product's presentation shape
    /// with validation OFF (the hygiene law: validation stays out of
    /// every timing sample; the correctness leg runs it ON).
    fn timing_renderer(app: &mut ShellApp) -> Renderer {
        Renderer::new(
            app.window(),
            RenderConfig {
                demo_scene: DemoScenePreference::Omitted,
                validation: ValidationPreference::Off,
                ..Default::default()
            },
        )
        .expect("the timing renderer constructs")
    }

    /// Author the representative content: the generated street fixture — the
    /// seven row-shared identities plus each lot's UNIQUE sign, with
    /// the sign deliberately OUT of the attach set (the #135 flow's
    /// shape: a bound sign rides the definition alone) and EVERY lot
    /// bound to its own generated face through the SHARED bind
    /// command (#135 — representative use includes the authoring
    /// binds), then close and reopen: from here the STORE is the only
    /// texture source, the same fresh-session truth the device legs
    /// witness.
    fn author_use_row(project_dir: &Path) -> (ProjectService, Vec<LotArt>) {
        let mut project =
            ProjectService::create(project_dir).expect("the route project is created");
        let mut shared = Vec::new();
        for slot in SHARED_SLOTS {
            let asset = product_texture(0, slot);
            let cooked = cook_source(&asset, &format!("representative-use shared slot {slot}"));
            let registered = project
                .register_cooked_texture(&cooked)
                .expect("the shared identity registers through the A1 door");
            assert!(
                matches!(registered.durability, AssetDurability::Published { .. }),
                "the first publication is the staged/verified/atomic door"
            );
            shared.push(Identity {
                reference: registered.reference,
                bytes: asset.bytes,
                digest: hex32(&cooked.digest),
            });
        }
        let mut lots = Vec::new();
        for lot in 0..STREET_LOTS {
            let object = project
                .create_object(
                    format!("Lot {lot}"),
                    [STREET_LOT_PITCH * lot as f32, 0.0, 0.0],
                )
                .expect("the lot object is authored");
            let sign = sign_asset(lot);
            let cooked = cook_source(&sign, &format!("representative-use sign lot {lot}"));
            let registered = project
                .register_cooked_texture(&cooked)
                .expect("the sign identity registers through the A1 door");
            for identity in &shared {
                project
                    .attach_asset(object, identity.reference)
                    .expect("the scene acknowledges the shared reference");
            }
            let sign = Identity {
                reference: registered.reference,
                bytes: sign.bytes,
                digest: hex32(&cooked.digest),
            };
            project
                .bind_sign(object, sign.reference)
                .expect("the route authors every lot through the shared bind command");
            lots.push(LotArt {
                object,
                sign,
                shared: shared.clone(),
            });
        }
        project.close().expect("the authored route project closes");
        let project = ProjectService::open(project_dir).expect("the route project reopens");
        for (lot, art) in lots.iter().enumerate() {
            let active = recover_active_sign(&project, art.object)
                .unwrap_or_else(|| panic!("lot {lot}'s bind stands after reopen"));
            assert_eq!(
                active.reference, art.sign.reference,
                "lot {lot}'s active IS its bind"
            );
        }
        (project, lots)
    }

    /// The stored assignments, including untouched lots, are authoritative.
    /// The original ordered lot list supplies stable IDs and shared surfaces.
    fn bound_program(project: &ProjectService, lots: &[LotArt]) -> (SceneProgram, u64) {
        let assignments: Vec<_> = lots
            .iter()
            .enumerate()
            .map(|(i, lot)| {
                let (_, sign) = project
                    .active_sign(lot.object)
                    .expect("unambiguous active sign");
                (i, sign)
            })
            .collect();
        let (signs, shared) = store_textures(project, lots, &assignments);
        let (mut program, source_plan) = product_scene_excluded(&[], false);
        bind_store_textures(&mut program, &source_plan, &signs, &shared);
        let transfer_bytes = program.textures.iter().map(|t| t.bytes.len() as u64).sum();
        (program, transfer_bytes)
    }

    /// One route frame: poll → submit (present inside) → the CPU span
    /// ends at the submit call's return (the corner route's
    /// poll-to-present quantity, including Vulkan waits); the shell's
    /// post-present event pump sits OUTSIDE the span. Returns
    /// (cpu_ns, dynamic upload bytes, presented, lagged GPU ms).
    fn submit_route_frame(
        renderer: &mut Renderer,
        app: &mut ShellApp,
        input: &mut engine_shell::InputSnapshot,
        pose: street::Aim,
        size: (u32, u32),
    ) -> (u64, u64, bool, Option<f64>) {
        let start = Instant::now();
        app.frame_into(input);
        assert!(!input.quit_requested, "the route is not interrupted");
        let frame = renderer
            .submit_frame(FrameSubmission {
                camera: FrameCamera {
                    view_proj: view_proj(pose, size),
                    eye: pose.eye,
                },
                output: OutputTarget { window_size: size },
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
            .expect("the route frame submits");
        let cpu_ns = start.elapsed().as_nanos() as u64;
        let _ = app.frame();
        (
            cpu_ns,
            frame.geometry.uploaded_bytes,
            frame.presented,
            frame.gpu_render_ms,
        )
    }

    /// THE ROUTE. `pass` is "warm" or "cold"; the cold pass runs NO
    /// warmup and caps per-class samples (the cold boundary stated in
    /// the module doc). Raw per-frame records go to
    /// `use-samples-<pass>.jsonl`; the record (with the per-class
    /// percentiles, misses, transfers, and residency, and the hygiene
    /// statement) goes to `result-use-<pass>.json` as STRICT JSON.
    fn run_route(pass: &'static str) {
        let _guard = sdl_lock();
        let setup_start = Instant::now();
        let root = scratch_root(&format!("use-{pass}"));
        let project_dir = root.join("project");
        let budget = budget_ns();
        let size = view_size();
        let plans = warm_plan();
        let cold_cap = cold_samples();

        // The authored, store-truth content (outside timing: the
        // route's per-frame samples measure presentation, the
        // authoring is setup — the record states its wall cost).
        let author_start = Instant::now();
        let (project, lots) = author_use_row(&project_dir);
        let (program, scene_attach_bytes) = bound_program(&project, &lots);
        project.close().expect("the store-read project closes");
        let author_ms = author_start.elapsed().as_secs_f64() * 1000.0;

        // The CAMERA FINGERPRINT: every sampled pose's bit patterns,
        // in sample order (the A/B pairing check: two builds compare
        // only when the camera digest agrees — "same camera" is a
        // measured equality, never an assertion).
        let mut camera_bits: Vec<u8> = Vec::new();

        let mut app = ShellApp::new(ShellConfig {
            title: format!("representative use — {pass} pass"),
            width: size.0,
            height: size.1,
            target_fps: knob("USE_FPS_TARGET", 60) as u32,
            driver: DriverPreference::Real,
        })
        .expect("the route shell opens");

        let mut renderer = timing_renderer(&mut app);
        assert!(
            !renderer.stats().validation_active,
            "the timing pass runs with validation OFF (the hygiene law)"
        );
        let attach_start = Instant::now();
        renderer
            .attach_program_experimental(program, PerMaterialSamplers)
            .expect("the store-bound row attaches");
        let attach_ms = attach_start.elapsed().as_secs_f64() * 1000.0;
        let (gpu_name, device_type, _) = hardware_of(&renderer);

        let lag = engine_renderer::config::FRAMES_IN_FLIGHT as u64;
        let mut samples: Vec<Sample> = Vec::new();
        // Submission-slot attribution (the corner route's discipline):
        // a timestamp result belongs to the PREVIOUS submission in the
        // slot — the map runs submission index → sampled-frame index
        // (`None` for warmup/drain submissions, which no GPU result
        // may attach to).
        let mut submission_sample: Vec<Option<usize>> = Vec::new();
        let mut submission = 0_u64;
        let mut input = engine_shell::InputSnapshot::default();
        let residency_start = renderer.allocations();

        // Per-class boundary marks (residency + transfer: separate
        // axes, never averaged into timings).
        let mut per_class: Vec<json::ClassRecord> = Vec::new();
        let edit_lot = 2_usize;
        let mut edit_commit_ms = f64::NAN;
        let mut edit_swap_ms = f64::NAN;
        let mut edit_swap_bytes = 0_u64;
        let mut setup_to_present_ms = f64::NAN;
        let mut edit_to_present_ms = f64::NAN;

        for (class, class_name) in CLASSES.iter().enumerate() {
            let plan = &plans[class];
            let n = (if pass == "cold" {
                plan.samples.min(cold_cap)
            } else {
                plan.samples
            })
            .max(1);
            let warmup = if pass == "cold" { 0 } else { plan.warmup };

            let mut edit_start = None;
            if class == 4 {
                // THE EDIT: the shared bind command switches lot 2
                // onto another EXISTING identity, then the renderer
                // takes the row through its ONLY whole-program
                // interface (the ladder's documented replacement
                // path). The commit and the swap are recorded as
                // SEPARATE named samples, never inside the frame
                // distributions.
                let commit_start = Instant::now();
                edit_start = Some(commit_start);
                let mut project = ProjectService::open(&project_dir).expect("the edit reopen");
                let target = lots[3].sign.reference;
                project
                    .bind_sign(lots[edit_lot].object, target)
                    .expect("the edit's rebind commits through the shared command");
                project.close().expect("the edited project closes");
                edit_commit_ms = commit_start.elapsed().as_secs_f64() * 1000.0;

                let swap_start = Instant::now();
                let project = ProjectService::open(&project_dir).expect("the post-edit reopen");
                let active = recover_active_sign(&project, lots[edit_lot].object)
                    .expect("the reopened project names the switch");
                assert_eq!(
                    active.reference, lots[3].sign.reference,
                    "the rebind IS active"
                );
                let (program, transfer) = bound_program(&project, &lots);
                project.close().expect("the post-edit project closes");
                // This plain scene has no scene-bound post or reflection
                // family. The same renderer can replace its program.
                renderer
                    .attach_program_experimental(program, PerMaterialSamplers)
                    .expect("the edited row replaces the whole program");
                edit_swap_bytes = transfer;
                edit_swap_ms = swap_start.elapsed().as_secs_f64() * 1000.0;
            }

            let table = walk_table(n.max(2));
            let class_start = samples.len();
            for k in 0..(warmup + n) {
                let pose = if k < warmup {
                    class_pose(class, k.min(n - 1), n.max(2), &table)
                } else {
                    class_pose(class, (k - warmup).min(n - 1), n.max(2), &table)
                };
                let (cpu_ns, uploaded, presented, gpu_ms) =
                    submit_route_frame(&mut renderer, &mut app, &mut input, pose, size);
                assert!(presented, "the route frame presents");
                if k == 0 {
                    if class == 0 {
                        setup_to_present_ms = setup_start.elapsed().as_secs_f64() * 1000.;
                    }
                    if let Some(start) = edit_start {
                        edit_to_present_ms = start.elapsed().as_secs_f64() * 1000.;
                    }
                }
                if k >= warmup {
                    let seq = samples.len() - class_start;
                    for word in pose
                        .eye
                        .into_iter()
                        .map(f32::to_bits)
                        .chain([pose.yaw.to_bits(), pose.pitch.to_bits()])
                    {
                        camera_bits.extend(word.to_le_bytes());
                    }
                    samples.push(Sample {
                        class: class_name,
                        seq: seq as u64,
                        cpu_ns,
                        gpu_ms: None,
                        uploaded_bytes: uploaded,
                    });
                    submission_sample.push(Some(samples.len() - 1));
                } else {
                    submission_sample.push(None);
                }
                if let Some(ms) = gpu_ms
                    && submission >= lag
                {
                    // The result is the PREVIOUS submission in this slot.
                    if let Some(Some(index)) = submission_sample.get((submission - lag) as usize) {
                        samples[*index].gpu_ms = Some(ms);
                    }
                }
                submission += 1;
            }
            // Drain the lag so the class's last timestamp results land
            // (the corner route's drain submissions are OUTSIDE the
            // measured window and are never sampled).
            for _ in 0..lag {
                let (_, _, _, gpu_ms) =
                    submit_route_frame(&mut renderer, &mut app, &mut input, anchors().0, size);
                submission_sample.push(None);
                if let Some(ms) = gpu_ms
                    && submission >= lag
                    && let Some(Some(index)) = submission_sample.get((submission - lag) as usize)
                {
                    samples[*index].gpu_ms = Some(ms);
                }
                submission += 1;
            }
            per_class.push(json::class_record(
                class_name,
                &samples[class_start..],
                budget,
                &renderer.allocations(),
            ));
        }

        let residency_end = renderer.allocations();
        // The bounded residency accounting door (R4): present when the
        // thread holds the trace context; recorded AS-IS when absent.
        let residency_trace = engine_renderer::residency::trace_snapshot().map(|snapshot| {
            format!(
                "{{\"live_identities\":{},\"total_uploads\":{},\"total_copied_bytes\":{},\"total_adoptions\":{},\"total_evictions\":{},\"total_evicted_bytes\":{}}}",
                snapshot.live_identities,
                snapshot.total_uploads,
                snapshot.total_copied_bytes,
                snapshot.total_adoptions,
                snapshot.total_evictions,
                snapshot.total_evicted_bytes
            )
        });
        let validation_errors = renderer.stats().validation_errors;
        assert_eq!(
            validation_errors, 0,
            "the timing pass leaves validation clean"
        );
        drop(renderer);
        drop(app);

        // THE RECORD — strict JSON, the four axes stated separately.
        let gpu_samples = samples.iter().filter(|s| s.gpu_ms.is_some()).count();
        let raw = samples
            .iter()
            .map(|s| {
                format!(
                    "{{\"class\":{},\"seq\":{},\"cpu_ns\":{},\"gpu_ms\":{},\"uploaded_bytes\":{}}}",
                    json_str(s.class),
                    s.seq,
                    s.cpu_ns,
                    s.gpu_ms.map_or("null".to_owned(), |ms| format!("{ms:.6}")),
                    s.uploaded_bytes
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let samples_path = format!("use-samples-{pass}.jsonl");
        let _ = write_evidence(&samples_path, raw.as_bytes());
        let mut fields = vec![
            ("workload", json_str("representative-use")),
            ("pass", json_str(pass)),
            (
                "build",
                json_str(if cfg!(debug_assertions) {
                    "debug"
                } else {
                    "release"
                }),
            ),
            ("adapter", json_str(&format!("{gpu_name} — {device_type}"))),
            (
                "device_note",
                json_str(device_note(&gpu_name, &device_type)),
            ),
            (
                "gpu_timestamps_supported",
                json_str(&(gpu_samples > 0).to_string()),
            ),
            (
                "gpu_axis",
                json_str(if gpu_samples > 0 {
                    "GPU timestamps measured on this adapter (software-ICd label per device_note; the owner rig carries the real-GPU axis)"
                } else {
                    "GPU timestamps UNSUPPORTED on this adapter — the GPU axis stands empty here; the owner rig carries it"
                }),
            ),
            ("view", json_str(&format!("{}x{}", size.0, size.1))),
            ("budget_ns", budget.to_string()),
            (
                "budget_source",
                json_str("frame_grouping law: 1/60 s = 16666667 ns"),
            ),
            (
                "hygiene",
                json_str(
                    "validation OFF + zero captures in timing legs; the correctness leg carries them",
                ),
            ),
            (
                "cold_boundary",
                json_str(if pass == "cold" {
                    "First frame sampled without warmup. Setup through first present is recorded separately, excluding process launch."
                } else {
                    "not the cold pass: per-class warmup frames precede every sample"
                }),
            ),
            (
                "axes",
                json_str(
                    "cpu_p50_p99|gpu_p50_p99|deadline_misses|transfer_bytes|residency — reported separately, never merged",
                ),
            ),
            (
                "classes",
                json_str(
                    &per_class
                        .iter()
                        .map(|c| c.summary())
                        .collect::<Vec<_>>()
                        .join(";"),
                ),
            ),
            (
                "class_records",
                format!(
                    "[{}]",
                    per_class
                        .iter()
                        .map(|c| c.json())
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            ),
            ("scene_attach_bytes", scene_attach_bytes.to_string()),
            ("edit_swap_bytes", edit_swap_bytes.to_string()),
            (
                "setup_to_present_ms",
                json::finite_or_null(setup_to_present_ms),
            ),
            (
                "edit_to_present_ms",
                json::finite_or_null(edit_to_present_ms),
            ),
            ("edit_commit_ms", json::finite_or_null(edit_commit_ms)),
            ("edit_swap_ms", json::finite_or_null(edit_swap_ms)),
            ("author_ms", format!("{author_ms:.3}")),
            ("attach_ms", format!("{attach_ms:.3}")),
            (
                "residency_start",
                json_str(&json::allocations_json(&residency_start)),
            ),
            (
                "residency_end",
                json_str(&json::allocations_json(&residency_end)),
            ),
            (
                "residency_trace",
                residency_trace.map_or_else(|| "null".to_owned(), |value| json_str(&value)),
            ),
            (
                "peak_resident_kib",
                peak_resident_kib().map_or_else(|| "null".to_owned(), |v| v.to_string()),
            ),
            (
                "camera_digest",
                json_str(&hex32(&engine_core::sha256::digest(&camera_bits))),
            ),
            ("samples", samples.len().to_string()),
            ("samples_file", json_str(&samples_path)),
        ];
        fields.extend(source_identity_fields());
        let result = json_obj(&fields);
        let _ = write_evidence(&format!("result-use-{pass}.json"), result.as_bytes());
        println!("USE-RESULT-{pass}: {result}");
        println!(
            "USE-{pass}: {} samples over {} classes; peak {} (software-device label per device_note)",
            samples.len(),
            CLASSES.len(),
            host_peak_label()
        );
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }

    /// The strict-JSON helpers for the route record (the file's own
    /// emitter shape; non-finite numbers become null — CI's strict
    /// parse refuses bare NaN/Infinity).
    mod json {
        use super::{Sample, json_str};
        use engine_renderer::AllocationStats;

        pub(super) fn finite_or_null(value: f64) -> String {
            if value.is_finite() {
                format!("{value:.3}")
            } else {
                "null".to_owned()
            }
        }

        /// The house estimator (sort + nearest rank, the shape
        /// `benchmark::report` uses): p50 is the median, p99 the
        /// 99th percentile index. NEVER an average.
        pub(super) fn percentile(sorted: &[u64], q: f64) -> u64 {
            if sorted.is_empty() {
                return 0;
            }
            let index = ((sorted.len() as f64 - 1.0) * q).round() as usize;
            sorted[index]
        }

        pub(super) struct ClassRecord {
            pub(super) name: &'static str,
            pub(super) n: u64,
            pub(super) cpu_p50_ns: u64,
            pub(super) cpu_p99_ns: u64,
            pub(super) cpu_misses: u64,
            pub(super) gpu_samples: u64,
            pub(super) gpu_p50_ms: f64,
            pub(super) gpu_p99_ms: f64,
            pub(super) gpu_misses: u64,
            pub(super) transfer_bytes: u64,
            pub(super) frame_bytes_max: u64,
            pub(super) residency_device_memory: u64,
            pub(super) residency_texture_bytes: u64,
        }

        pub(super) fn class_record(
            name: &'static str,
            samples: &[Sample],
            budget: u64,
            allocations: &AllocationStats,
        ) -> ClassRecord {
            let mut cpu: Vec<u64> = samples.iter().map(|s| s.cpu_ns).collect();
            cpu.sort_unstable();
            let gpu: Vec<f64> = samples.iter().filter_map(|s| s.gpu_ms).collect();
            let mut gpu_sorted = gpu.clone();
            gpu_sorted.sort_by(|a, b| a.total_cmp(b));
            let gpu_misses = gpu.iter().filter(|ms| **ms * 1.0e6 > budget as f64).count() as u64;
            let pct_gpu = |q: f64| -> f64 {
                if gpu_sorted.is_empty() {
                    0.0
                } else {
                    gpu_sorted[((gpu_sorted.len() as f64 - 1.0) * q).round() as usize]
                }
            };
            ClassRecord {
                name,
                n: samples.len() as u64,
                cpu_p50_ns: percentile(&cpu, 0.50),
                cpu_p99_ns: percentile(&cpu, 0.99),
                cpu_misses: cpu.iter().filter(|ns| **ns > budget).count() as u64,
                gpu_samples: gpu.len() as u64,
                gpu_p50_ms: pct_gpu(0.50),
                gpu_p99_ms: pct_gpu(0.99),
                gpu_misses,
                transfer_bytes: samples.iter().map(|s| s.uploaded_bytes).sum(),
                frame_bytes_max: samples.iter().map(|s| s.uploaded_bytes).max().unwrap_or(0),
                residency_device_memory: allocations.device_memory,
                residency_texture_bytes: allocations.texture_bytes,
            }
        }

        impl ClassRecord {
            pub(super) fn summary(&self) -> String {
                format!(
                    "{}:n={} cpu_p50={}ns cpu_p99={}ns cpu_miss={} gpu_n={} gpu_p50={:.3}ms gpu_p99={:.3}ms gpu_miss={} xfer={}B",
                    self.name,
                    self.n,
                    self.cpu_p50_ns,
                    self.cpu_p99_ns,
                    self.cpu_misses,
                    self.gpu_samples,
                    self.gpu_p50_ms,
                    self.gpu_p99_ms,
                    self.gpu_misses,
                    self.transfer_bytes
                )
            }

            pub(super) fn json(&self) -> String {
                format!(
                    "{{\"class\":{},\"n\":{},\"cpu_p50_ns\":{},\"cpu_p99_ns\":{},\"cpu_misses\":{},\"gpu_samples\":{},\"gpu_p50_ms\":{:.6},\"gpu_p99_ms\":{:.6},\"gpu_misses\":{},\"transfer_bytes\":{},\"frame_bytes_max\":{},\"residency_device_memory\":{},\"residency_texture_bytes\":{}}}",
                    json_str(self.name),
                    self.n,
                    self.cpu_p50_ns,
                    self.cpu_p99_ns,
                    self.cpu_misses,
                    self.gpu_samples,
                    self.gpu_p50_ms,
                    self.gpu_p99_ms,
                    self.gpu_misses,
                    self.transfer_bytes,
                    self.frame_bytes_max,
                    self.residency_device_memory,
                    self.residency_texture_bytes
                )
            }
        }

        pub(super) fn allocations_json(stats: &AllocationStats) -> String {
            format!(
                "{{\"device_memory\":{},\"texture_bytes\":{},\"texture_memory\":{},\"descriptor_pools\":{},\"descriptor_sets\":{},\"samplers\":{}}}",
                stats.device_memory,
                stats.texture_bytes,
                stats.texture_memory,
                stats.descriptor_pools,
                stats.descriptor_sets,
                stats.samplers
            )
        }
    }

    /// WARM PASS — the steady-state representative route (house
    /// warmup per class, then measured frames), four separate axes,
    /// strict JSON record. Software-ICd-labeled on this pod.
    #[test]
    #[ignore = "requires a Vulkan drawable (the representative-use route; pod legs run on the vendored software ICD, labeled)"]
    fn representative_use_warm_pass() {
        run_route("warm");
    }

    /// COLD PASS — fresh process, NO warmup: the first sampled frame
    /// is the session's first present (the cold boundary in the
    /// module doc). Same content, same camera, same fixed settings.
    #[test]
    #[ignore = "requires a Vulkan drawable (the representative-use cold pass)"]
    fn representative_use_cold_pass() {
        run_route("cold");
    }

    /// THE CORRECTNESS LEG — captures and validation live HERE and
    /// only here (the hygiene law's other half): validation ON, the
    /// edit's reopen survival through the store, three PPM captures
    /// (pre-edit, post-edit, look-away) written through the file's
    /// PPM writer, digests recorded. It measures NOTHING; its JSON
    /// is never timing evidence.
    #[test]
    #[ignore = "requires a Vulkan drawable and validation layer (the representative-use correctness leg)"]
    fn representative_use_correctness_leg() {
        let _guard = sdl_lock();
        let root = scratch_root("use-correct");
        let project_dir = root.join("project");
        let size = view_size();
        let (project, lots) = author_use_row(&project_dir);
        let (program, _) = bound_program(&project, &lots);
        project.close().expect("the store-read project closes");

        let mut app = ShellApp::new(ShellConfig {
            title: "representative use — correctness".into(),
            width: size.0,
            height: size.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the correctness shell opens");
        let mut renderer = fresh_renderer(&mut app);
        renderer
            .attach_program_experimental(program, PerMaterialSamplers)
            .expect("the store-bound row attaches (validation on)");

        let capture =
            |renderer: &mut Renderer, app: &mut ShellApp, aim: street::Aim| -> CapturedFrame {
                renderer.request_frame_capture().expect("capture requested");
                let presented = renderer
                    .submit_frame(FrameSubmission {
                        camera: FrameCamera {
                            view_proj: view_proj(aim, size),
                            eye: aim.eye,
                        },
                        output: OutputTarget { window_size: size },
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
                    .expect("the correctness frame submits")
                    .presented;
                assert!(presented);
                let _ = app.frame();
                renderer
                    .take_frame_capture()
                    .expect("the capture is read back")
                    .expect("one capture per request")
            };

        let (overview, close) = anchors();
        let pre = capture(&mut renderer, &mut app, overview);
        let pre_digest = write_evidence_ppm("use-correct-pre-overview.ppm", &pre)
            .expect("the pre-edit PPM writes");

        // The edit through the shared command, then the reopen truth.
        let mut project = ProjectService::open(&project_dir).expect("the edit reopen");
        project
            .bind_sign(lots[2].object, lots[3].sign.reference)
            .expect("the rebind commits through the shared command");
        project.close().expect("the edited project closes");
        let project = ProjectService::open(&project_dir).expect("the post-edit reopen");
        let active = recover_active_sign(&project, lots[2].object).expect("the switch stands");
        assert_eq!(
            active.reference, lots[3].sign.reference,
            "the rebind IS active"
        );
        let (program, _) = bound_program(&project, &lots);
        project.close().expect("the post-edit project closes");
        assert!(renderer.stats().validation_active);
        assert_eq!(renderer.stats().validation_errors, 0);
        renderer
            .attach_program_experimental(program, PerMaterialSamplers)
            .expect("the edited row attaches (validation on)");
        let post = capture(&mut renderer, &mut app, close);
        let post_digest = write_evidence_ppm("use-correct-post-close.ppm", &post)
            .expect("the post-edit PPM writes");
        let away = capture(
            &mut renderer,
            &mut app,
            street::aim_at([16.0, 2.0, 30.0], [16.0, 2.0, 40.0]),
        );
        let away_digest = write_evidence_ppm("use-correct-look-away.ppm", &away)
            .expect("the look-away PPM writes");

        let stats = renderer.stats();
        assert_eq!(
            stats.validation_errors, 0,
            "validation clean on the correctness leg"
        );
        assert!(
            stats.validation_active,
            "the correctness leg runs validation ON"
        );
        let (gpu_name, device_type, _) = hardware_of(&renderer);
        drop(renderer);
        drop(app);

        let mut fields = vec![
            ("workload", json_str("representative-use-correctness")),
            ("pass", json_str("correctness")),
            ("adapter", json_str(&format!("{gpu_name} — {device_type}"))),
            (
                "device_note",
                json_str(device_note(&gpu_name, &device_type)),
            ),
            ("view", json_str(&format!("{}x{}", size.0, size.1))),
            (
                "timing_evidence",
                json_str("NO — captures and validation live here, out of the timing legs"),
            ),
            ("edit_survives_reopen", json_str("true")),
            ("pre_edit_digest", json_str(&pre_digest)),
            ("post_edit_digest", json_str(&post_digest)),
            ("look_away_digest", json_str(&away_digest)),
            ("validation_errors", "0".into()),
        ];
        fields.extend(source_identity_fields());
        let result = json_obj(&fields);
        let _ = write_evidence("result-use-correctness.json", result.as_bytes());
        println!("USE-RESULT-correctness: {result}");
        fs::remove_dir_all(&root).expect("the disposable scratch is removed");
    }
}
