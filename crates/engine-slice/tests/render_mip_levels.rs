//! (E10: this battery drives the presentation surface — the SDL
//! shell, the Vulkan renderer, the render census, or the graphical
//! campaign route — and compiles only under the default-on
//! `presentation` feature. The headless configuration builds it as
//! an EMPTY test binary; every headless battery lives in the
//! feature-independent files.)
#![cfg(feature = "presentation")]

//! G01 — the rendered mip fixture + the one-shop experiment (the
//! cook-boundary charter, owner ruling 6 "choose B": the source →
//! offline cook → runtime boundary DESIGN, the rendered fixture
//! built OUTSIDE the #291 freeze window, nothing purchased).
//!
//! # What this battery proves, and how
//!
//! **The fixture scene** is three camera-facing walls, each mapped
//! with ONE generated swatch texture at ODD extents (65×65 and the
//! RECTANGULAR 45×27 world materials, plus the 33×33 pixel-art
//! single level), the UVs spanning EIGHT repeats of each texture
//! (the scene pass's own REPEAT address mode). Two texture orders
//! attach the SAME three assets — `[world, world, pixel art]` and
//! `[pixel art, world, world]` — because the corner pass's binding 0
//! is ONE shared IMMUTABLE sampler whose policy is the FIRST asset's
//! plan (the corner attach reads `upload_plans.first()` into
//! `SamplerPool::ensure_for`). The two orders are the #292 residual
//! rendered: with a world material first, every wall samples through
//! the trilinear sampler (the chains SERVED — the census's lazy
//! second sampler appears); with the pixel art first, every wall
//! samples through the grandfathered NEAREST sampler whose `[0, 0]`
//! LOD clamp strands every uploaded chain at level 0 — the exact
//! clamp shape the maxLod ruling documents — so at EVERY camera
//! distance the sampled texel stays a base-level texel.
//!
//! **The oracle** is CPU-side and exact where the GPU's own LOD
//! arithmetic is clamped (so no implementation approximation can
//! blur it): at the CLOSE pose the LOD is negative (clamped to
//! level 0) and the sampled pixel is the bilinear (trilinear-served
//! order) or nearest (pixel-art-first order) blend at the pixel's
//! analytically-derived UV — asserted against
//! [`engine_renderer::lit_scene::lit_surface_color`] over the same
//! decoded texels the GPU samples, on pixels selected a safe margin
//! from every texel boundary. At the DEEP pose the whole texture
//! chain is clamped to its 1×1 last level (the walls stay ~6 px on
//! screen — the REPEAT tiling is what makes the clamp regime
//! coverage-safe), so the trilinear-served order samples exactly the
//! chain's deepest texel. Between them, a MOVING camera (a
//! twelve-pose log-spaced sweep with lateral drift) reports the
//! sampled matrix and asserts the two laws that hold at every
//! distance: every trilinear-served sample stays inside the chain's
//! lit envelope, and every stranded sample stays a base-level texel.
//!
//! **The swatches** are generated (no acquired content — the
//! charter's rule): every level's appearance is distinct BY
//! CONSTRUCTION (a 2×2-checker block mosaic over a 16-color palette
//! whose level-1 texels approximate the palette colors, blending to
//! coarser mosaics per level and one deep blend at the 1×1 level),
//! with an ODD tail row and column carrying a color that exists ONLY
//! at level 0 — and the pure battery below pins that the deep blend
//! is far from every base texel under the fixture's light, which is
//! what makes the two orders' deep-pose samples distinguishable.
//!
//! **The one-shop experiment** (the same file's second device test)
//! attaches a shop assembled from the same generated swatch class —
//! five world-material surfaces (brick front, sign band, awning,
//! door, ground) — measures the cook's ARTIFACT shapes on it (the
//! disk bytes of a real packed base+chain blob, the peak upload, the
//! residency estimate, the frame tails and the synchronous stalls),
//! and reports them with `G01:` prefixes: the numbers the 40 m
//! street charter proposal scales from, HYPOTHESES until measured on
//! real hardware (the software rasterizer here is correctness
//! evidence, not performance evidence — the CI's own lavapipe
//! discipline).
//!
//! # What this battery deliberately does NOT do
//!
//! It changes no production path (a new test binary only — the
//! original corner scene, its builder and every legacy capture are
//! untouched, pinned by the corner battery beside this one), buys
//! nothing, and adds no decoder or dependency: the fixture rides the
//! PUBLIC attach (`Renderer::attach_program`) and the PUBLIC pure
//! generator (`engine_renderer::textures::generate_mip_chain`) — the
//! same functions the runtime uses, which is exactly the boundary
//! the cook design documents.
use engine_renderer::lit_scene::{LightParams, Material, lit_surface_color};
use engine_renderer::proxy_instances::{InstanceTransform, ProxyInstance};
use engine_renderer::shadows::ShadowBias;
use engine_renderer::textures::{
    AssetSamplerPolicy, ColorSemantics, Extent2D, MipLevel, TextureRole, generate_mip_chain,
    plan_texture_upload,
};
use engine_renderer::{
    CapturedFrame, DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, GroundPlan,
    GroundRole, LitVertex, OutputTarget, ProxyPopulation, RenderConfig, Renderer, SceneBounds,
    SceneFrame, SceneMesh, SceneProgram, ShadowFrame, TextureAsset, TextureExtent,
    ValidationPreference, WetFrame,
};
use engine_shell::{DriverPreference, ShellApp, ShellConfig};
use engine_slice::math::{Mat4, camera_rotation, camera_view, mul, percentile, perspective};

/// The fixture's authored palette: EIGHT dark entries and EIGHT
/// bright entries with a wide gap between the bands. The gap is the
/// discriminator: the checker mosaics average toward the band
/// centers, and the deep 1×1 blend of the whole swatch lands INSIDE
/// the gap while every base texel stays in a band — so a deep
/// (chain-served) sample and a stranded (base-texel) sample are
/// separable by more than the oracle's quantization tolerance. The
/// pure battery measures the actual margins on the actual generated
/// bytes and refuses a palette that lets them collapse.
const SWATCH_PALETTE: [[u8; 3]; 16] = [
    [24, 24, 24],
    [24, 24, 48],
    [24, 48, 24],
    [48, 24, 24],
    [24, 48, 48],
    [48, 24, 48],
    [48, 48, 24],
    [48, 48, 48],
    [152, 152, 152],
    [152, 152, 184],
    [152, 184, 152],
    [184, 152, 152],
    [152, 184, 184],
    [184, 152, 184],
    [184, 184, 152],
    [184, 184, 184],
];

/// The odd tail row/column's color — a level-0-only signature (the
/// floor-halving box filter never taps the odd tail, so no derived
/// level ever carries it except through blends). Cyan-shifted so it
/// sits far from BOTH palette bands and the deep blend.
const SWATCH_TAIL: [u8; 4] = [0, 96, 160, 255];

/// The checker subcolor offset: each 2×2 block is a checker of
/// `target ± OFFSET` so the block's level-1 average approximates the
/// palette target while level 0 itself carries the finer checker.
const SWATCH_OFFSET: i16 = 16;

/// The palette entry a swatch block at block position (bx, by)
/// targets (the deterministic spread — neighboring blocks differ).
fn swatch_target(bx: u32, by: u32) -> [u8; 3] {
    SWATCH_PALETTE[((bx * 5 + by * 11) % 16) as usize]
}

/// Generates the world-material swatch BASE level at an odd extent:
/// the interior as a 2×2-block checker mosaic (each block a checker
/// of `target ± OFFSET`, so every derived level blends toward the
/// palette bands), the odd tail row and column in the tail color.
/// Pure and deterministic.
fn world_swatch_base(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0_u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let texel: [u8; 4] = if x == width - 1 || y == height - 1 {
                SWATCH_TAIL
            } else {
                let target = swatch_target(x / 2, y / 2);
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

/// Generates the pixel-art swatch BASE level: large solid blocks
/// (three-texel squares) over the same palette — single-level by
/// role, so the close-pose oracle sees solid interiors where the
/// nearest and bilinear filters agree exactly.
fn pixel_art_base(extent: u32) -> Vec<u8> {
    let mut bytes = vec![0_u8; (extent * extent * 4) as usize];
    for y in 0..extent {
        for x in 0..extent {
            let entry = SWATCH_PALETTE[(((x / 3) + (y / 3) * 4) % 16) as usize];
            let index = ((y * extent + x) * 4) as usize;
            bytes[index..index + 4].copy_from_slice(&[entry[0], entry[1], entry[2], 255]);
        }
    }
    bytes
}

/// The fixture's three walls: half-size in meters, spacing between
/// wall centers, and the UV repeats each wall spans (the scene
/// pass's REPEAT address mode makes eight repeats of each texture
/// ride one wall — which is also what puts the chain's 1×1 clamp
/// regime at ~6 px of wall on screen instead of sub-pixel coverage).
const WALL_HALF: f32 = 1.5;
const WALL_SPACING: f32 = 3.2;
const UV_REPEATS: f32 = 8.0;

/// The fixture's texture extents — all ODD (the charter's
/// requirement: non-power-of-two chains under the planner's
/// `1 + ilog2(max axis)` full-chain law), one of them RECTANGULAR
/// (the admission's mixed-extent witness).
const WORLD_A_EXTENT: (u32, u32) = (65, 65);
const WORLD_B_EXTENT: (u32, u32) = (45, 27);
const PIXEL_C_EXTENT: (u32, u32) = (33, 33);

fn extent_of(asset: &TextureAsset) -> (u32, u32) {
    (asset.extent.width, asset.extent.height)
}

fn ffi_extent(extent: (u32, u32)) -> Extent2D {
    Extent2D {
        width: extent.0,
        height: extent.1,
    }
}

/// Builds one fixture texture asset (generated bytes at its own
/// typed extent under its role).
fn fixture_asset(role: TextureRole, extent: (u32, u32)) -> TextureAsset {
    let base = if role == TextureRole::PixelArt {
        pixel_art_base(extent.0)
    } else {
        world_swatch_base(extent.0, extent.1)
    };
    TextureAsset {
        bytes: base,
        extent: TextureExtent {
            width: extent.0,
            height: extent.1,
            bytes_per_texel: 4,
        },
        role,
        cooked: None,
    }
}

/// The fixture's asset set in one of the two attach orders. Order A
/// leads with a WORLD material (binding 0's immutable sampler is the
/// trilinear one); order B leads with the PIXEL ART (binding 0's
/// sampler is the grandfathered nearest one). The SET of assets is
/// identical — only the order differs, which is the comparison the
/// charter requires ("identical across comparisons").
fn fixture_assets(order_b: bool) -> Vec<TextureAsset> {
    let world_a = fixture_asset(TextureRole::WorldMaterial, WORLD_A_EXTENT);
    let world_b = fixture_asset(TextureRole::WorldMaterial, WORLD_B_EXTENT);
    let pixel_c = fixture_asset(TextureRole::PixelArt, PIXEL_C_EXTENT);
    if order_b {
        vec![pixel_c, world_a, world_b]
    } else {
        vec![world_a, world_b, pixel_c]
    }
}

/// One camera-facing wall quad (six vertices, the same corner order
/// `lit_mesh::mesh_from_boxes` emits for a +Z face), UVs spanning
/// [`UV_REPEATS`] repeats of the texture across the wall.
fn wall_vertices(center_x: f32) -> Vec<LitVertex> {
    let h = WALL_HALF;
    let x0 = center_x - h;
    let corners = [(x0, -h), (x0 + 2.0 * h, -h), (x0 + 2.0 * h, h), (x0, h)];
    let uv = |x: f32, y: f32| {
        [
            (x - x0) / (2.0 * h) * UV_REPEATS,
            (y + h) / (2.0 * h) * UV_REPEATS,
        ]
    };
    [0, 1, 2, 0, 2, 3]
        .iter()
        .map(|&i| {
            let (x, y) = corners[i];
            LitVertex {
                pos: [x, y, 0.0],
                normal: [0.0, 0.0, 1.0],
                uv: uv(x, y),
            }
        })
        .collect()
}

/// The fixture scene program: three walls, one material per wall
/// (material `i` textures asset `i`), a dry scene (no wet roles).
fn fixture_program(assets: &[TextureAsset]) -> SceneProgram {
    let mut vertices = Vec::new();
    let mut draws = Vec::new();
    for material in 0..3 {
        let start = vertices.len() as u32;
        vertices.extend(wall_vertices(wall_center(material)));
        draws.push(start..vertices.len() as u32);
    }
    SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed: None,
        materials: (0..3)
            .map(|texture| Material {
                texture,
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            })
            .collect(),
        textures: assets.to_vec(),
        bounds: SceneBounds {
            min: [-WALL_SPACING - WALL_HALF, -WALL_HALF, 0.0],
            max: [WALL_SPACING + WALL_HALF, WALL_HALF, 0.0],
        },
        ground: None,
    }
}

/// The fixture's light: straight onto the walls (diffuse 1 on every
/// wall, the specular a small uniform term), the diffuse+ambient
/// factors summing near one so the lit oracle stays sensitive to the
/// albedo and clear of saturation.
fn fixture_light() -> LightParams {
    LightParams {
        dir_toward_light: [0.0, 0.0, 1.0],
        light_color: [0.55, 0.55, 0.55],
        ambient: [0.45, 0.45, 0.45],
    }
}

fn fixture_material() -> Material {
    Material {
        texture: 0,
        specular: [0.05, 0.05, 0.05],
        shininess: 4,
    }
}

/// One camera pose: the eye plus the yaw/pitch that aim it (the
/// camera basis is `Ry(yaw)·Rx(pitch)`, zero angles looking down
/// −Z — the same convention [`engine_slice::math::camera_view`]
/// implements).
#[derive(Clone, Copy)]
struct Aim {
    eye: [f32; 3],
    yaw: f32,
    pitch: f32,
}

/// Aims the camera at a target from an eye position.
fn aim_at(eye: [f32; 3], target: [f32; 3]) -> Aim {
    let mut forward = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
    let length =
        (forward[0] * forward[0] + forward[1] * forward[1] + forward[2] * forward[2]).sqrt();
    for component in &mut forward {
        *component /= length;
    }
    // Ry(yaw)·Rx(pitch)·(0,0,−1) = (−cos p·sin y, sin p, −cos p·cos y).
    Aim {
        eye,
        pitch: forward[1].asin(),
        yaw: (-forward[0]).atan2(-forward[2]),
    }
}

/// The fixture's projection constants (a 65° vertical field of view
/// on the square 256×256 window, the corner route's own shape).
const FOV_Y: f32 = 65.0_f32.to_radians();
const ASPECT: f32 = 1.0;
const NEAR: f32 = 0.1;
const FAR: f32 = 4000.0;
const FRAME_SIZE: (u32, u32) = (256, 256);

fn focal() -> f32 {
    1.0 / (FOV_Y / 2.0).tan()
}

fn aim_view_proj(aim: Aim) -> Mat4 {
    mul(
        &perspective(FOV_Y, ASPECT, NEAR, FAR),
        &camera_view(aim.eye, aim.yaw, aim.pitch, 0.0),
    )
}

/// The wall a UV point belongs to: wall `index`'s center x.
fn wall_center(index: usize) -> f32 {
    WALL_SPACING * (index as f32 - 1.0)
}

/// The analytic UV of one pixel's center ray on a wall — the SAME
/// projection math the view-projection matrix encodes, evaluated on
/// the CPU so the oracle and the GPU rasterizer agree on where each
/// pixel samples. Returns `None` when the ray misses the wall.
fn pixel_uv(aim: Aim, pixel: (u32, u32), wall: usize) -> Option<[f32; 2]> {
    pixel_uv_on_plane(aim, pixel, wall_center(wall))
}

/// The shared ray/plane UV helper: maps a pixel's center ray onto
/// the z = 0 plane and expresses it against a quad centered at
/// `center_x` spanning `2·WALL_HALF` with [`UV_REPEATS`] repeats.
fn pixel_uv_on_plane(aim: Aim, pixel: (u32, u32), center_x: f32) -> Option<[f32; 2]> {
    let ndc_x = 2.0 * (pixel.0 as f32 + 0.5) / FRAME_SIZE.0 as f32 - 1.0;
    let ndc_y = 1.0 - 2.0 * (pixel.1 as f32 + 0.5) / FRAME_SIZE.1 as f32;
    let ray_camera = [ndc_x * ASPECT / focal(), ndc_y / focal(), -1.0];
    let rotation = camera_rotation(aim.yaw, aim.pitch, 0.0);
    let ray = [
        rotation[0][0] * ray_camera[0]
            + rotation[1][0] * ray_camera[1]
            + rotation[2][0] * ray_camera[2],
        rotation[0][1] * ray_camera[0]
            + rotation[1][1] * ray_camera[1]
            + rotation[2][1] * ray_camera[2],
        rotation[0][2] * ray_camera[0]
            + rotation[1][2] * ray_camera[1]
            + rotation[2][2] * ray_camera[2],
    ];
    if ray[2] >= 0.0 {
        return None;
    }
    let distance = -aim.eye[2] / ray[2];
    if distance <= 0.0 {
        return None;
    }
    let hit_x = aim.eye[0] + distance * ray[0];
    let hit_y = aim.eye[1] + distance * ray[1];
    let u = (hit_x - (center_x - WALL_HALF)) / (2.0 * WALL_HALF) * UV_REPEATS;
    let v = (hit_y + WALL_HALF) / (2.0 * WALL_HALF) * UV_REPEATS;
    ((0.0..=UV_REPEATS).contains(&u) && (0.0..=UV_REPEATS).contains(&v)).then_some([u, v])
}

/// The world position of a UV point on a wall (the oracle's view
/// vector source — the mirror of [`pixel_uv`]).
fn uv_world(uv: [f32; 2], wall: usize) -> [f32; 3] {
    [
        wall_center(wall) - WALL_HALF + uv[0] / UV_REPEATS * 2.0 * WALL_HALF,
        -WALL_HALF + uv[1] / UV_REPEATS * 2.0 * WALL_HALF,
        0.0,
    ]
}

/// Decodes one RGBA8 texel to linear RGB under the sRGB semantics
/// the world-material views carry (the GPU decodes each tap at
/// sample; the oracle decodes the same bytes through the same public
/// table and lights the RGB).
fn decode_rgb(texel: [u8; 4]) -> [f32; 3] {
    let decoded = ColorSemantics::Srgb.decode_texel(texel);
    [decoded[0], decoded[1], decoded[2]]
}

/// The lit-pixel oracle: the same CPU reference the corner battery
/// uses (`lit_surface_color`), over a LINEAR albedo the oracle
/// derived from the texels the GPU would sample. Alpha is opaque by
/// authoring everywhere.
fn lit_pixel(albedo: [f32; 3], pos: [f32; 3], eye: [f32; 3]) -> [u8; 4] {
    let view = [eye[0] - pos[0], eye[1] - pos[1], eye[2] - pos[2]];
    let lit = lit_surface_color(
        albedo,
        [0.0, 0.0, 1.0],
        view,
        fixture_material(),
        fixture_light(),
    );
    [
        (255.0 * lit[0].clamp(0.0, 1.0)).round() as u8,
        (255.0 * lit[1].clamp(0.0, 1.0)).round() as u8,
        (255.0 * lit[2].clamp(0.0, 1.0)).round() as u8,
        255,
    ]
}

/// Samples level 0 at a UV with the NEAREST filter (the stranded
/// order's hypothesis): the exact texel the GPU's nearest sampling
/// picks at a boundary-safe UV (REPEAT wraps the modulo).
fn nearest_texel(base: &[u8], extent: (u32, u32), uv: [f32; 2]) -> [u8; 4] {
    let x = (uv[0] * extent.0 as f32).floor() as i64;
    let y = (uv[1] * extent.1 as f32).floor() as i64;
    texel_at(
        base,
        extent,
        x.rem_euclid(extent.0 as i64) as u32,
        y.rem_euclid(extent.1 as i64) as u32,
    )
}

fn texel_at(base: &[u8], extent: (u32, u32), x: u32, y: u32) -> [u8; 4] {
    let index = (((y % extent.1) * extent.0 + (x % extent.0)) * 4) as usize;
    [
        base[index],
        base[index + 1],
        base[index + 2],
        base[index + 3],
    ]
}

/// Samples level 0 at a UV with the BILINEAR filter over sRGB-decoded
/// taps (the trilinear-served order's magnified hypothesis — Vulkan
/// decodes each tap then filters in linear light, which is what the
/// `_SRGB` view plus a LINEAR filter does; REPEAT wraps the taps).
/// E3: the tap indices wrap through `rem_euclid` — a uv below one
/// texel (or past the extent) wraps exactly as the sampler's REPEAT
/// address mode does, where the pre-E3 `as u32` cast relied on the
/// caller's uv keeping the index nonnegative (true for every
/// pre-existing caller; the E3 family selectors reach wrapped uvs —
/// the npc face spans the seam, the deep chain levels shrink the
/// texel grid below the uv).
fn bilinear_texel(base: &[u8], extent: (u32, u32), uv: [f32; 2]) -> [f32; 3] {
    let tx = uv[0] * extent.0 as f32 - 0.5;
    let ty = uv[1] * extent.1 as f32 - 0.5;
    let x0 = tx.floor() as i64;
    let y0 = ty.floor() as i64;
    let fx = tx - x0 as f32;
    let fy = ty - y0 as f32;
    let wrap_x = |index: i64| index.rem_euclid(extent.0 as i64) as u32;
    let wrap_y = |index: i64| index.rem_euclid(extent.1 as i64) as u32;
    let c00 = decode_rgb(texel_at(base, extent, wrap_x(x0), wrap_y(y0)));
    let c10 = decode_rgb(texel_at(base, extent, wrap_x(x0 + 1), wrap_y(y0)));
    let c01 = decode_rgb(texel_at(base, extent, wrap_x(x0), wrap_y(y0 + 1)));
    let c11 = decode_rgb(texel_at(base, extent, wrap_x(x0 + 1), wrap_y(y0 + 1)));
    let mix = |a: f32, b: f32, t: f32| a * (1.0 - t) + b * t;
    [
        mix(mix(c00[0], c10[0], fx), mix(c01[0], c11[0], fx), fy),
        mix(mix(c00[1], c10[1], fx), mix(c01[1], c11[1], fx), fy),
        mix(mix(c00[2], c10[2], fx), mix(c01[2], c11[2], fx), fy),
    ]
}

/// The maximum per-channel distance between two pixels (the corner
/// battery's own comparison metric).
fn channel_distance(a: [u8; 4], b: [u8; 4]) -> u8 {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

/// The fixture's moving-camera sweep: twelve log-spaced distances
/// from the close regime (0.8 m, LOD negative) to the deep regime
/// (100 m, every chain clamped at its 1×1 level) with lateral drift
/// so the camera genuinely MOVES through the LOD transitions.
fn sweep_poses() -> Vec<Aim> {
    (0..12)
        .map(|step| {
            let t = step as f32 / 11.0;
            let distance = 0.8 * (100.0_f32 / 0.8).powf(t);
            let eye = [
                0.35 * (step as f32 * 0.9 + 0.3).sin(),
                0.28 * (step as f32 * 1.7).cos(),
                distance,
            ];
            aim_at(eye, [0.0, 0.0, 0.0])
        })
        .collect()
}

/// The margin (in texels) between a UV and the nearest texel
/// boundary of an extent, on both axes (the smaller of the two).
fn texel_boundary_margin(uv: [f32; 2], extent: (u32, u32)) -> f32 {
    let axis = |value: f32, extent: u32| {
        let texel_space = value * extent as f32 - 0.5;
        0.5 - (texel_space - texel_space.round()).abs()
    };
    axis(uv[0], extent.0).min(axis(uv[1], extent.1))
}

/// Selects the boundary-safe sample pixel for a close pose aimed at
/// one wall: among the pixels whose rays hit the wall's interior,
/// the one whose UV keeps the largest margin from every texel
/// boundary of the wall's texture (both axes), so the nearest pick
/// and the bilinear taps are both stable against rasterizer ulps.
fn select_safe_pixel(aim: Aim, wall: usize, extent: (u32, u32)) -> Option<((u32, u32), [f32; 2])> {
    let mut best: Option<(f32, (u32, u32), [f32; 2])> = None;
    for y in 24..FRAME_SIZE.1 - 24 {
        for x in 24..FRAME_SIZE.0 - 24 {
            let Some(uv) = pixel_uv(aim, (x, y), wall) else {
                continue;
            };
            if uv[0] < 0.5 || uv[0] > UV_REPEATS - 0.5 || uv[1] < 0.5 || uv[1] > UV_REPEATS - 0.5 {
                continue;
            }
            let margin = texel_boundary_margin(uv, extent);
            if best.is_none_or(|(best_margin, _, _)| margin > best_margin) {
                best = Some((margin, (x, y), uv));
            }
        }
    }
    best.map(|(margin, pixel, uv)| {
        assert!(
            margin >= 0.25,
            "the safe-pixel selection must keep texel boundaries at a margin (got {margin})"
        );
        (pixel, uv)
    })
}

/// The deep-pose distance: every wall is ~6 px on screen, so each
/// chain's 1×1 level is the clamped sample (coverage-safe).
const DEEP_DISTANCE: f32 = 100.0;

/// The pixel whose ray hits a wall's center (the sweep's sample
/// point), or `None` when the wall is off-screen at this pose.
fn wall_center_pixel(aim: Aim, wall: usize) -> Option<(u32, u32)> {
    let target = [UV_REPEATS / 2.0, UV_REPEATS / 2.0];
    let mut best: Option<(f32, (u32, u32))> = None;
    for y in 0..FRAME_SIZE.1 {
        for x in 0..FRAME_SIZE.0 {
            let Some(uv) = pixel_uv(aim, (x, y), wall) else {
                continue;
            };
            let distance = (uv[0] - target[0]).hypot(uv[1] - target[1]);
            if best.is_none_or(|(best_distance, _)| distance < best_distance) {
                best = Some((distance, (x, y)));
            }
        }
    }
    best.filter(|(distance, _)| *distance < 1.0)
        .map(|(_, pixel)| pixel)
}

/// The smallest oracle distance from a sampled pixel to any BASE
/// texel through the lighting (the strand law's membership metric).
fn base_set_best_distance(base: &[u8], sampled: [u8; 4], pos: [f32; 3], eye: [f32; 3]) -> u8 {
    let mut best = u8::MAX;
    for texel in base.as_chunks::<4>().0 {
        let lit = lit_pixel(decode_rgb(texel_of(texel)), pos, eye);
        best = best.min(channel_distance(sampled, lit));
    }
    best
}

/// The per-channel lit envelope of a whole chain (every level's
/// texels through the same lighting — the served sample must stay
/// inside it at any blend).
fn chain_lit_envelope(chain: &[MipLevel], pos: [f32; 3], eye: [f32; 3]) -> [(u8, u8); 4] {
    let mut envelope = [(u8::MAX, u8::MIN); 4];
    for level in chain {
        for texel in level.texels.as_chunks::<4>().0 {
            let lit = lit_pixel(decode_rgb(texel_of(texel)), pos, eye);
            for channel in 0..4 {
                envelope[channel].0 = envelope[channel].0.min(lit[channel]);
                envelope[channel].1 = envelope[channel].1.max(lit[channel]);
            }
        }
    }
    envelope
}

fn texel_of(texel: &[u8; 4]) -> [u8; 4] {
    *texel
}

/// Counts pairwise-distinct colors (a cluster admits a new color
/// only when it is more than 8/255 from every retained cluster).
fn count_distinct(colors: &[[u8; 4]]) -> usize {
    let mut clusters: Vec<[u8; 4]> = Vec::new();
    for color in colors {
        if clusters
            .iter()
            .all(|other| channel_distance(*other, *color) > 8)
        {
            clusters.push(*color);
        }
    }
    clusters.len()
}

/// What one fixture order's run measured (the outer test compares
/// the two orders' censuses and prints the report).
struct OrderRun {
    samplers: u64,
    texture_bytes: u64,
    report: Vec<String>,
}

/// Runs one fixture order end to end: attach, the census law, the
/// close/deep exact oracles, the moving sweep with its two laws, and
/// the timing collection.
fn run_fixture_order(order_b: bool) -> OrderRun {
    let order_name = if order_b {
        "B (pixel art first)"
    } else {
        "A (world first)"
    };
    let mut app = ShellApp::new(ShellConfig {
        title: "G01 mip fixture".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .expect("the renderer constructs");
    assert!(
        renderer.stats().validation_active,
        "the validation layer must be active"
    );

    let assets = fixture_assets(order_b);
    let program = fixture_program(&assets);
    let admitted = program.admit().expect("the fixture program admits");
    // The chains the attach generates — the oracle's own source (the
    // SAME public generator the runtime attach calls).
    let chains: Vec<Vec<MipLevel>> = assets
        .iter()
        .map(|asset| {
            let plan = plan_texture_upload(asset.role, extent_of(asset));
            if plan.mip_levels > 1 {
                generate_mip_chain(plan.semantics, ffi_extent(extent_of(asset)), &asset.bytes)
                    .expect("the generated base is tightly packed")
            } else {
                Vec::new()
            }
        })
        .collect();
    renderer
        .attach_program(program)
        .expect("the fixture attaches");

    // THE SAMPLER CENSUS LAW (the lazy-creation law, rendered): the
    // renderer's base glyph-atlas sampler plus the scene pass's
    // pooled nearest sampler are ALWAYS live (the corner battery's
    // own census baseline); a world-material-first attach creates
    // the trilinear sampler LAZILY (three live), a pixel-art-first
    // attach never asks for it (two).
    let census = renderer.allocations();
    let expected_samplers: u64 = if order_b { 2 } else { 3 };
    assert_eq!(
        census.samplers, expected_samplers,
        "order {order_name}: the shared binding-0 sampler census"
    );

    let size = app.window().size_in_pixels();
    assert_eq!(size, FRAME_SIZE);
    let _ = app.frame();

    let mut report = Vec::new();
    // The wall→asset mapping under this order (material i textures
    // asset i; the ASSET order is the comparison variable).
    let walls: Vec<(TextureAsset, Vec<MipLevel>)> =
        assets.clone().into_iter().zip(chains).collect();

    let submit = |renderer: &mut Renderer, app: &mut ShellApp, aim: Aim| -> CapturedFrame {
        renderer.request_frame_capture().expect("capture requested");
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
                    light: fixture_light(),
                    shadows: None,
                    population_snapshot: None,
                    population: None,
                    sky: None,
                    post: false,
                    wet: None,
                }),
            })
            .expect("the frame presents")
            .presented;
        assert!(presented);
        let _ = app.frame();
        renderer
            .take_frame_capture()
            .expect("the capture is read back")
            .expect("one capture per request")
    };

    // CLOSE REGIME (LOD clamped at 0): aim straight at each wall from
    // 0.8 m, select the boundary-safe pixel, assert the exact oracle.
    for (wall, (asset, _)) in walls.iter().enumerate() {
        let aim = aim_at([wall_center(wall), 0.0, 0.8], [wall_center(wall), 0.0, 0.0]);
        let extent = extent_of(asset);
        let Some((pixel, uv)) = select_safe_pixel(aim, wall, extent) else {
            panic!("order {order_name}: wall {wall} has no boundary-safe pixel at the close pose");
        };
        let frame = submit(&mut renderer, &mut app, aim);
        let sampled = frame.pixel_rgba(pixel.0, pixel.1);
        let expected = if order_b {
            // The pixel-art-first order: binding 0 is the NEAREST
            // sampler — level 0, the exact texel.
            lit_pixel(
                decode_rgb(nearest_texel(&asset.bytes, extent, uv)),
                uv_world(uv, wall),
                aim.eye,
            )
        } else {
            // The world-first order: binding 0 is the TRILINEAR
            // sampler — at negative LOD, bilinear over level 0.
            lit_pixel(
                bilinear_texel(&asset.bytes, extent, uv),
                uv_world(uv, wall),
                aim.eye,
            )
        };
        assert!(
            channel_distance(sampled, expected) <= 2,
            "order {order_name} close wall {wall} pixel {pixel:?} uv {uv:?}: \
             sampled {sampled:?}, expected {expected:?}"
        );
        report.push(format!(
            "G01: order {order_name} close wall {wall} ({}×{} {}): sampled {sampled:?} == oracle",
            extent.0,
            extent.1,
            role_name(asset.role)
        ));
    }

    // DEEP REGIME (every chain clamped at its 1×1 level): the
    // world-served walls sample exactly the deepest texel (the
    // stranded order's deep behavior is covered by the sweep's
    // strand law below — its last pose is this same distance).
    let deep = aim_at([0.0, 0.0, DEEP_DISTANCE], [0.0, 0.0, 0.0]);
    let frame = submit(&mut renderer, &mut app, deep);
    for (wall, (asset, chain)) in walls.iter().enumerate() {
        if asset.role != TextureRole::WorldMaterial || order_b {
            continue;
        }
        let Some(pixel) = wall_center_pixel(deep, wall) else {
            continue;
        };
        let sampled = frame.pixel_rgba(pixel.0, pixel.1);
        let deep_texel = chain
            .last()
            .expect("a chain-bearing asset")
            .texels
            .as_chunks::<4>()
            .0[0];
        let expected = lit_pixel(
            decode_rgb(deep_texel),
            uv_world([UV_REPEATS / 2.0, UV_REPEATS / 2.0], wall),
            deep.eye,
        );
        assert!(
            channel_distance(sampled, expected) <= 2,
            "order {order_name} deep wall {wall}: the chain's 1×1 level must be the sample \
             (sampled {sampled:?}, expected {expected:?})"
        );
        report.push(format!(
            "G01: order {order_name} deep wall {wall}: sampled {sampled:?} == the 1×1 chain level"
        ));
    }

    // THE MOVING SWEEP: twelve poses, both laws at every pose, the
    // sampled matrix reported (the charter's sampled-results metric).
    let mut cpu_frame_ms: Vec<f64> = Vec::new();
    let mut served_colors: Vec<[u8; 4]> = Vec::new();
    for (step, aim) in sweep_poses().into_iter().enumerate() {
        let started = std::time::Instant::now();
        let frame = submit(&mut renderer, &mut app, aim);
        cpu_frame_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        for (wall, (asset, chain)) in walls.iter().enumerate() {
            let Some(pixel) = wall_center_pixel(aim, wall) else {
                continue;
            };
            let sampled = frame.pixel_rgba(pixel.0, pixel.1);
            let pos = uv_world([UV_REPEATS / 2.0, UV_REPEATS / 2.0], wall);
            if asset.role == TextureRole::WorldMaterial && order_b {
                // THE STRAND LAW: at every distance the sampled pixel
                // is (within quantization) a BASE texel through the
                // lighting — the chain never contributes under the
                // pixel-art-first shared sampler.
                let best = base_set_best_distance(&asset.bytes, sampled, pos, aim.eye);
                assert!(
                    best <= 2,
                    "order {order_name} sweep pose {step} wall {wall}: the stranded sample must \
                     be a base texel (best distance {best}, sampled {sampled:?})"
                );
                report.push(format!(
                    "G01: order {order_name} sweep pose {step:2} wall {wall} (stranded): \
                     sampled {sampled:?} — a base texel, best distance {best}"
                ));
            } else if asset.role == TextureRole::WorldMaterial {
                // The served law: the sample stays inside the chain's
                // lit envelope (every level's texel extremes through
                // the same lighting).
                let envelope = chain_lit_envelope(chain, pos, aim.eye);
                assert!(
                    sampled.iter().zip(envelope).all(|(value, (low, high))| {
                        *value >= low.saturating_sub(2) && *value <= high.saturating_add(2)
                    }),
                    "order {order_name} sweep pose {step} wall {wall}: the served sample must \
                     stay inside the chain's lit envelope (sampled {sampled:?}, envelope {envelope:?})"
                );
                report.push(format!(
                    "G01: order {order_name} sweep pose {step:2} wall {wall} (served): \
                     sampled {sampled:?}"
                ));
                served_colors.push(sampled);
            } else {
                report.push(format!(
                    "G01: order {order_name} sweep pose {step:2} wall {wall} (pixel art): \
                     sampled {sampled:?}"
                ));
            }
        }
    }

    // The LOD-transition law for the served order: the world walls'
    // sampled colors CHANGE across the sweep (real transitions).
    if !order_b {
        let distinct = count_distinct(&served_colors);
        assert!(
            distinct >= 4,
            "the served order must show real LOD transitions across the sweep \
             (only {distinct} distinct sampled colors)"
        );
        report.push(format!(
            "G01: order {order_name} sweep: {distinct} distinct served samples across the poses"
        ));
    }

    // Validation must be clean across the whole battery.
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "order {order_name}: {:?}",
        renderer.stats().recent_validation
    );

    // The metrics block (the charter's reported metrics).
    let stats = renderer.stats();
    report.push(format!(
        "G01: order {order_name} hardware: {} ({}, Vulkan {}), surface {}, {} frames presented",
        stats.gpu_name,
        stats.device_type,
        stats.api_version,
        stats.surface_format,
        stats.frames_presented
    ));
    report.push(format!(
        "G01: order {order_name} census: texture_bytes {}, samplers {}, upload_submits {}, \
         staging_pool_bytes {} ({} growth events), upload blocking wait {} ns",
        census.texture_bytes,
        census.samplers,
        census.upload_submits,
        census.staging_pool_bytes,
        census.staging_pool_growth_events,
        census.upload_blocking_wait_ns
    ));
    report.push(format!(
        "G01: order {order_name} residency (CPU admission estimate): {} device bytes",
        admitted.resident_device_bytes()
    ));
    report.push(format!(
        "G01: order {order_name} CPU frame ms p50/p99/max over the sweep: {:.2}/{:.2}/{:.2}",
        percentile(&cpu_frame_ms, 0.50),
        percentile(&cpu_frame_ms, 0.99),
        cpu_frame_ms.iter().copied().fold(0.0, f64::max)
    ));
    if stats.gpu_sample_count() > 0 {
        report.push(format!(
            "G01: order {order_name} GPU render ms p50/p95/p99/max over {} timestamped frames: \
             {:.2}/{:.2}/{:.2}/{:.2}",
            stats.gpu_sample_count(),
            stats.gpu_ms_p50(),
            stats.gpu_ms_p95(),
            stats.gpu_ms_p99(),
            stats.gpu_ms_max()
        ));
    } else {
        report.push(format!(
            "G01: order {order_name} GPU timestamps: not supported by this device \
             (reported, not gated)"
        ));
    }
    report.push(format!(
        "G01: order {order_name} stalls: {} staging growth events, {} arena growth events, \
         {} swapchain recreations, {} upload blocking-wait ns",
        census.staging_pool_growth_events,
        stats.arena_growth_events,
        stats.swapchain_recreations,
        census.upload_blocking_wait_ns
    ));
    OrderRun {
        samplers: census.samplers,
        texture_bytes: census.texture_bytes,
        report,
    }
}

fn role_name(role: TextureRole) -> &'static str {
    match role {
        TextureRole::WorldMaterial => "world",
        TextureRole::PixelArt => "pixel art",
        TextureRole::GlyphAtlas => "glyph atlas",
        TextureRole::ProceduralSceneAlbedo => "procedural",
    }
}

/// The SDL process-global setup lock — the render_weather /
/// render_shadows batteries' own CI-proven pattern, adopted
/// verbatim: the lavapipe CI steps run `--ignored` WITHOUT
/// `--test-threads=1`, so this binary's two device tests can race
/// SDL's process-global init on worker threads (SDL refuses
/// initialization from a thread other than the one that set it up);
/// the guard serializes the whole test scope. Poison-tolerant for
/// the same reason the weather battery is: a gate's assertion panic
/// must not cascade into every other gate's PoisonError — each gate
/// reports its own verdict.
fn sdl_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    match LOCK.get_or_init(|| std::sync::Mutex::new(())).lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// The rendered mip fixture: both orders of the same three assets on
/// the same three walls under the same moving camera — the
/// first-asset shared-sampler law (the corner attach's binding-0
/// immutable sampler) exercised BOTH ways, with the exact
/// clamped-regime oracles, the strand law at every sweep pose, and
/// the charter's metrics reported.
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn mip_levels_sample_per_the_first_asset_policy_in_both_orders() {
    let _guard = sdl_lock();
    let order_a = run_fixture_order(false);
    let order_b = run_fixture_order(true);
    // The cross-order census laws: the SAME asset set uploads the
    // SAME bytes (only the sampler policy differs — the first
    // asset's plan).
    assert_eq!(
        order_a.texture_bytes, order_b.texture_bytes,
        "both orders upload the same texture bytes"
    );
    assert_eq!(
        order_a.samplers, 3,
        "the world-first order's sampler census (atlas + scene nearest + trilinear)"
    );
    assert_eq!(
        order_b.samplers, 2,
        "the pixel-art-first order's sampler census (atlas + scene nearest, trilinear \
         never created)"
    );
    for line in order_a.report.iter().chain(order_b.report.iter()) {
        println!("{line}");
    }
    println!(
        "G01: fixture complete — {} + {} report lines",
        order_a.report.len(),
        order_b.report.len()
    );
}

// ---- the one-shop authoring ----

const SHOP_GROUND_HALF: f32 = 6.0;
const SHOP_FRONT_HALF_WIDTH: f32 = 4.0;
const SHOP_FRONT_HEIGHT: f32 = 3.0;
const SHOP_SIGN_BOTTOM: f32 = 3.2;
const SHOP_SIGN_HEIGHT: f32 = 0.8;
const AWNING_TOP_Y: f32 = 3.0;
const AWNING_OUT_Z: f32 = 1.2;
const AWNING_OUT_Y: f32 = 2.6;
const DOOR_HALF_WIDTH: f32 = 0.5;
const DOOR_HEIGHT: f32 = 2.2;
const DOOR_Z: f32 = 0.02;
const SIGN_EXTENT: (u32, u32) = (65, 9);

/// Emits one quad (six vertices) from corners and a UV mapper.
fn quad<F: Fn([f32; 3]) -> [f32; 2]>(
    vertices: &mut Vec<LitVertex>,
    corners: [[f32; 3]; 4],
    normal: [f32; 3],
    uv: F,
) {
    for index in [0, 1, 2, 0, 2, 3] {
        let pos = corners[index];
        vertices.push(LitVertex {
            pos,
            normal,
            uv: uv(pos),
        });
    }
}

/// The shop's scene program: five world-material surfaces (the
/// brick front + sign + awning + door + ground), one material each,
/// all swatches generated at odd extents.
fn shop_program() -> SceneProgram {
    let assets = vec![
        fixture_asset(TextureRole::WorldMaterial, (97, 33)), // brick front
        fixture_asset(TextureRole::WorldMaterial, SIGN_EXTENT), // sign band
        fixture_asset(TextureRole::WorldMaterial, (33, 17)), // awning stripes
        fixture_asset(TextureRole::WorldMaterial, (17, 33)), // door panels
        fixture_asset(TextureRole::WorldMaterial, (65, 65)), // ground
    ];
    let mut vertices = Vec::new();
    let mut draws = Vec::new();
    // Material 0: the brick front wall (z = 0, facing +Z).
    let mut start = vertices.len() as u32;
    quad(
        &mut vertices,
        [
            [-SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
            [SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
            [SHOP_FRONT_HALF_WIDTH, SHOP_FRONT_HEIGHT, 0.0],
            [-SHOP_FRONT_HALF_WIDTH, SHOP_FRONT_HEIGHT, 0.0],
        ],
        [0.0, 0.0, 1.0],
        |pos| [(pos[0] + SHOP_FRONT_HALF_WIDTH) * 0.5, pos[1] * 0.75],
    );
    draws.push(start..vertices.len() as u32);
    // Material 1: the sign band (two repeats of the sign swatch).
    start = vertices.len() as u32;
    quad(
        &mut vertices,
        [
            [-SHOP_FRONT_HALF_WIDTH, SHOP_SIGN_BOTTOM, 0.0],
            [SHOP_FRONT_HALF_WIDTH, SHOP_SIGN_BOTTOM, 0.0],
            [
                SHOP_FRONT_HALF_WIDTH,
                SHOP_SIGN_BOTTOM + SHOP_SIGN_HEIGHT,
                0.0,
            ],
            [
                -SHOP_FRONT_HALF_WIDTH,
                SHOP_SIGN_BOTTOM + SHOP_SIGN_HEIGHT,
                0.0,
            ],
        ],
        [0.0, 0.0, 1.0],
        |pos| {
            [
                (pos[0] + SHOP_FRONT_HALF_WIDTH) * 0.25,
                (pos[1] - SHOP_SIGN_BOTTOM) * 2.5,
            ]
        },
    );
    draws.push(start..vertices.len() as u32);
    // Material 2: the awning (slanted out and down).
    start = vertices.len() as u32;
    quad(
        &mut vertices,
        [
            [-3.0, AWNING_TOP_Y, 0.0],
            [3.0, AWNING_TOP_Y, 0.0],
            [3.0, AWNING_OUT_Y, AWNING_OUT_Z],
            [-3.0, AWNING_OUT_Y, AWNING_OUT_Z],
        ],
        [0.0, 0.6, 0.8],
        |pos| [pos[0] * 2.0, pos[2] * 2.0],
    );
    draws.push(start..vertices.len() as u32);
    // Material 3: the door (in front of the front wall).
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
        |pos| [(pos[0] + DOOR_HALF_WIDTH) * 2.0, pos[1] * 1.5],
    );
    draws.push(start..vertices.len() as u32);
    // Material 4: the ground plate.
    start = vertices.len() as u32;
    quad(
        &mut vertices,
        [
            [-SHOP_GROUND_HALF, 0.0, SHOP_GROUND_HALF],
            [SHOP_GROUND_HALF, 0.0, SHOP_GROUND_HALF],
            [SHOP_GROUND_HALF, 0.0, -SHOP_GROUND_HALF],
            [-SHOP_GROUND_HALF, 0.0, -SHOP_GROUND_HALF],
        ],
        [0.0, 1.0, 0.0],
        |pos| [pos[0] * 2.0, pos[2] * 2.0],
    );
    draws.push(start..vertices.len() as u32);

    SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed: None,
        materials: (0..5)
            .map(|texture| Material {
                texture,
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            })
            .collect(),
        textures: assets,
        bounds: SceneBounds {
            min: [-SHOP_GROUND_HALF, 0.0, -SHOP_GROUND_HALF],
            max: [
                SHOP_GROUND_HALF,
                SHOP_SIGN_BOTTOM + SHOP_SIGN_HEIGHT,
                AWNING_OUT_Z,
            ],
        },
        ground: None,
    }
}

/// The cook-artifact disk bytes: writes the packed base + generated
/// chain of every asset (the form the offline cook design emits) to
/// ONE real file and measures the file's size on disk.
fn cook_artifact_bytes(program: &SceneProgram) -> u64 {
    let mut blob: Vec<u8> = Vec::new();
    for asset in &program.textures {
        let plan = plan_texture_upload(asset.role, extent_of(asset));
        blob.extend_from_slice(&asset.bytes);
        if plan.mip_levels > 1 {
            let chain =
                generate_mip_chain(plan.semantics, ffi_extent(extent_of(asset)), &asset.bytes)
                    .expect("the shop's generated bases are tightly packed");
            for level in &chain[1..] {
                blob.extend_from_slice(&level.texels);
            }
        }
    }
    let path = std::env::temp_dir().join("g01-one-shop-cooked.bin");
    std::fs::write(&path, &blob).expect("the cook artifact writes");
    let bytes = std::fs::metadata(&path).expect("the artifact stats").len();
    let _ = std::fs::remove_file(&path);
    bytes
}

fn submit_shop_frame(renderer: &mut Renderer, app: &mut ShellApp, aim: Aim) -> CapturedFrame {
    renderer.request_frame_capture().expect("capture requested");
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
                light: fixture_light(),
                shadows: None,
                population_snapshot: None,
                population: None,
                sky: None,
                post: false,
                wet: None,
            }),
        })
        .expect("the shop frame presents")
        .presented;
    assert!(presented);
    let _ = app.frame();
    renderer
        .take_frame_capture()
        .expect("the capture is read back")
        .expect("one capture per request")
}

/// The sign band's analytic UV for one pixel (the same ray math
/// against the sign's own quad mapping: two repeats across the
/// eight-meter band, 2.5 repeats of its height).
fn shop_sign_uv(aim: Aim, pixel: (u32, u32)) -> Option<[f32; 2]> {
    let ndc_x = 2.0 * (pixel.0 as f32 + 0.5) / FRAME_SIZE.0 as f32 - 1.0;
    let ndc_y = 1.0 - 2.0 * (pixel.1 as f32 + 0.5) / FRAME_SIZE.1 as f32;
    let ray_camera = [ndc_x * ASPECT / focal(), ndc_y / focal(), -1.0];
    let rotation = camera_rotation(aim.yaw, aim.pitch, 0.0);
    let ray = [
        rotation[0][0] * ray_camera[0]
            + rotation[1][0] * ray_camera[1]
            + rotation[2][0] * ray_camera[2],
        rotation[0][1] * ray_camera[0]
            + rotation[1][1] * ray_camera[1]
            + rotation[2][1] * ray_camera[2],
        rotation[0][2] * ray_camera[0]
            + rotation[1][2] * ray_camera[1]
            + rotation[2][2] * ray_camera[2],
    ];
    if ray[2] >= 0.0 {
        return None;
    }
    let distance = -aim.eye[2] / ray[2];
    if distance <= 0.0 {
        return None;
    }
    let hit_x = aim.eye[0] + distance * ray[0];
    let hit_y = aim.eye[1] + distance * ray[1];
    let u = (hit_x + SHOP_FRONT_HALF_WIDTH) * 0.25;
    let v = (hit_y - SHOP_SIGN_BOTTOM) * 2.5;
    ((0.0..=2.0).contains(&u) && (0.0..=2.0).contains(&v)).then_some([u, v])
}

fn select_shop_sign_pixel(aim: Aim, extent: (u32, u32)) -> Option<((u32, u32), [f32; 2])> {
    let mut best: Option<(f32, (u32, u32), [f32; 2])> = None;
    for y in 24..FRAME_SIZE.1 - 24 {
        for x in 24..FRAME_SIZE.0 - 24 {
            let Some(uv) = shop_sign_uv(aim, (x, y)) else {
                continue;
            };
            let margin = texel_boundary_margin(uv, extent);
            if best.is_none_or(|(best_margin, _, _)| margin > best_margin) {
                best = Some((margin, (x, y), uv));
            }
        }
    }
    best.map(|(margin, pixel, uv)| {
        assert!(margin >= 0.25, "the sign pixel margin (got {margin})");
        (pixel, uv)
    })
}

fn sign_world(uv: [f32; 2]) -> [f32; 3] {
    [
        uv[0] / 0.25 - SHOP_FRONT_HALF_WIDTH,
        SHOP_SIGN_BOTTOM + uv[1] / 2.5,
        0.0,
    ]
}

/// The one-shop experiment: a shop assembled from the same generated
/// swatch class (five world-material surfaces), the cook's artifact
/// shapes measured on it — the disk bytes of a real packed
/// base+chain blob, the peak upload and residency, the frame tails
/// and the synchronous stalls — and one close-pose exact oracle on
/// the sign band. The numbers the 40 m street charter proposal
/// scales from; correctness evidence on this software rasterizer,
/// never owner-hardware performance evidence.
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn one_shop_scene_from_generated_swatches_measures_the_cook_artifacts() {
    let _guard = sdl_lock();
    let mut app = ShellApp::new(ShellConfig {
        title: "G01 one shop".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let mut renderer = Renderer::new(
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

    // THE SHOP (all generated swatches, odd extents, world materials):
    // a brick front wall, a sign band above it, an awning, a door in
    // the front wall, and a ground plate.
    let shop = shop_program();
    let admitted = shop.admit().expect("the shop program admits");
    let cooked_bytes = cook_artifact_bytes(&shop);
    renderer.attach_program(shop).expect("the shop attaches");
    let census = renderer.allocations();
    assert_eq!(
        census.samplers, 3,
        "a world-material-first shop creates the trilinear sampler beside the atlas and          scene-nearest ones"
    );

    let size = app.window().size_in_pixels();
    assert_eq!(size, FRAME_SIZE);
    let _ = app.frame();

    // One close-pose exact oracle on the sign band (the boundary-safe
    // pixel, the bilinear hypothesis under the trilinear sampler).
    let sign_aim = aim_at([0.0, 3.6, 1.2], [0.0, 3.6, 0.0]);
    let sign_base = world_swatch_base(SIGN_EXTENT.0, SIGN_EXTENT.1);
    let frame = submit_shop_frame(&mut renderer, &mut app, sign_aim);
    if let Some((pixel, uv)) = select_shop_sign_pixel(sign_aim, SIGN_EXTENT) {
        let sampled = frame.pixel_rgba(pixel.0, pixel.1);
        let expected = lit_pixel(
            bilinear_texel(&sign_base, SIGN_EXTENT, uv),
            sign_world(uv),
            sign_aim.eye,
        );
        assert!(
            channel_distance(sampled, expected) <= 2,
            "one-shop sign close pose pixel {pixel:?} uv {uv:?}: sampled {sampled:?}, \
             expected {expected:?}"
        );
        println!("G01: one-shop sign close pose: sampled {sampled:?} == oracle");
    } else {
        panic!("the sign band must be visible at its close pose");
    }

    // The dolly: forty moving-camera frames past the shop front.
    let mut cpu_frame_ms: Vec<f64> = Vec::new();
    for step in 0..40 {
        let t = step as f32 / 39.0;
        let eye = [-6.0 + 12.0 * t, 1.7, 9.0 - 4.0 * t];
        let aim = aim_at(eye, [0.0, 1.5, 0.0]);
        let started = std::time::Instant::now();
        let _ = submit_shop_frame(&mut renderer, &mut app, aim);
        cpu_frame_ms.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    assert_eq!(renderer.stats().validation_errors, 0);
    println!(
        "G01: one-shop disk bytes (the packed base+chain cook artifact, measured on a real file): \
         {cooked_bytes} B across 5 assets"
    );
    println!(
        "G01: one-shop residency (CPU admission estimate): {} device bytes",
        admitted.resident_device_bytes()
    );
    println!(
        "G01: one-shop census: texture_bytes {}, peak staging pool {} B, upload submits {}, \
         upload blocking wait {} ns",
        census.texture_bytes,
        census.staging_pool_bytes,
        census.upload_submits,
        census.upload_blocking_wait_ns
    );
    println!(
        "G01: one-shop CPU frame ms p50/p99/max over the 40-frame dolly: {:.2}/{:.2}/{:.2}",
        percentile(&cpu_frame_ms, 0.50),
        percentile(&cpu_frame_ms, 0.99),
        cpu_frame_ms.iter().copied().fold(0.0, f64::max)
    );
    let stats = renderer.stats();
    if stats.gpu_sample_count() > 0 {
        println!(
            "G01: one-shop GPU render ms p50/p95/p99/max over {} timestamped frames: \
             {:.2}/{:.2}/{:.2}/{:.2}",
            stats.gpu_sample_count(),
            stats.gpu_ms_p50(),
            stats.gpu_ms_p95(),
            stats.gpu_ms_p99(),
            stats.gpu_ms_max()
        );
    } else {
        println!("G01: one-shop GPU timestamps: not supported by this device");
    }
    println!(
        "G01: one-shop hardware: {} ({}, Vulkan {})",
        stats.gpu_name, stats.device_type, stats.api_version
    );
    println!(
        "G01: one-shop stalls: {} staging growth events, {} arena growth events, \
         {} swapchain recreations, {} upload blocking-wait ns",
        census.staging_pool_growth_events,
        stats.arena_growth_events,
        stats.swapchain_recreations,
        census.upload_blocking_wait_ns
    );
}

// ---- the material-specific combined-sampler prototype (COOK, item 4) ----

/// The fixture's REMAPPED storage swap: the SAME three assets with
/// the pixel art stored FIRST (the G01 fixture's order B storage),
/// and every material's texture index remapped so EACH WALL KEEPS
/// ITS MATERIAL — wall 0 keeps world A, wall 1 keeps world B, wall 2
/// keeps the pixel art (the brief's "swap asset storage order while
/// remapping references" form). Under a per-material sampler policy
/// this program renders IDENTICALLY to the canonical storage order;
/// under the landed first-asset design the swap changes every wall's
/// filtering (the residual this witness pins).
const SWAPPED_MATERIAL_TEXTURES: [u32; 3] = [1, 2, 0];

/// The fixture program with EXPLICIT material→texture references
/// (the remapped-references form; the canonical fixture's
/// `material i textures asset i` is the identity remap).
fn fixture_program_remapped(assets: &[TextureAsset], remap: &[u32; 3]) -> SceneProgram {
    let mut vertices = Vec::new();
    let mut draws = Vec::new();
    for material in 0..3 {
        let start = vertices.len() as u32;
        vertices.extend(wall_vertices(wall_center(material)));
        draws.push(start..vertices.len() as u32);
    }
    SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed: None,
        materials: (0..3)
            .map(|material| Material {
                texture: remap[material],
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            })
            .collect(),
        textures: assets.to_vec(),
        bounds: SceneBounds {
            min: [-WALL_SPACING - WALL_HALF, -WALL_HALF, 0.0],
            max: [WALL_SPACING + WALL_HALF, WALL_HALF, 0.0],
        },
        ground: None,
    }
}

/// The attach seam the corrected-path witness exercises (COOK item
/// 4's prototype): `per_material = true` selects the EXPERIMENTAL
/// material-specific combined-sampler attach — each material's set
/// carrying the sampler its OWN texture's plan asks for, selected
/// once at attachment from the material's texture index; `false` is
/// the landed immutable first-asset design.
///
/// RED NOTE (this charter's RED commit — the no-op seam, now
/// CLOSED): at the RED commit both arms routed through the landed
/// `attach_program` and the witness below failed on exactly the
/// first-asset law's arms (the stranded deep poses under the
/// pixel-art-first storage, the bilinear-straddled pixel art under
/// the world-first storage, and the storage-swap capture divergence
/// — red-at-legacy-attach.log). THIS commit routes the `true` arm
/// through `Renderer::attach_program_experimental`; the witness's
/// LAW (every assertion) is byte-identical across the two commits.
fn attach_mixed(
    renderer: &mut Renderer,
    program: SceneProgram,
    per_material: bool,
) -> Result<(), engine_renderer::RendererError> {
    let policy = if per_material {
        engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers
    } else {
        engine_renderer::ExperimentalScenePolicy::ImmutableFirstAsset
    };
    renderer
        .attach_program_experimental(program, policy)
        .map(|_| ())
}

/// Selects the pixel-art wall's POLICY-STRADDLING close-pose pixel:
/// a pixel whose bilinear taps straddle a block-COLOR boundary of
/// the three-texel block mosaic with near-half weights (the left tap
/// in one block, the right tap in the next, both rows inside one
/// block ROW so exactly TWO colors mix), so the NEAREST policy picks
/// the right block's texel exactly while a LINEAR filter blends the
/// pair — the discriminant that separates the pixel art's OWN
/// nearest policy from a first-asset trilinear policy at level 0.
/// The pure battery pins the pair's actual lit margin on the actual
/// generated bytes.
fn select_policy_straddle_pixel(
    aim: Aim,
    wall: usize,
    extent: (u32, u32),
    base: &[u8],
) -> Option<((u32, u32), [f32; 2])> {
    let mut best: Option<(f64, (u32, u32), [f32; 2])> = None;
    for y in 24..FRAME_SIZE.1 - 24 {
        for x in 24..FRAME_SIZE.0 - 24 {
            let Some(uv) = pixel_uv(aim, (x, y), wall) else {
                continue;
            };
            if uv[0] < 0.5 || uv[0] > UV_REPEATS - 0.5 || uv[1] < 0.5 || uv[1] > UV_REPEATS - 0.5 {
                continue;
            }
            let tx = uv[0] as f64 * extent.0 as f64 - 0.5;
            let ty = uv[1] as f64 * extent.1 as f64 - 0.5;
            let x0 = tx.floor() as i64;
            let y0 = ty.floor() as i64;
            let fx = tx - x0 as f64;
            // The right tap must start a block (a color boundary),
            // the weights near half, and the rows inside one block
            // row (both y taps the same block row).
            if (x0 + 1) % 3 != 0 || !(0.4..=0.6).contains(&fx) || y0.rem_euclid(3) == 2 {
                continue;
            }
            let left = texel_at(base, extent, x0 as u32, y0 as u32);
            let right = texel_at(base, extent, x0 as u32 + 1, y0 as u32);
            if channel_distance(left, right) < 40 {
                continue;
            }
            let score = (fx - 0.5).abs();
            if best.is_none_or(|(best_score, _, _)| score < best_score) {
                best = Some((score, (x, y), uv));
            }
        }
    }
    best.map(|(_, pixel, uv)| (pixel, uv))
}

/// COOK item 4 — the corrected-path witness: with a material-specific
/// combined sampler selected once at attachment from the material's
/// texture index, EACH WALL KEEPS ITS OWN POLICY under BOTH storage
/// orders — the world walls' chains SERVED at the deep pose under the
/// pixel-art-first storage too (the #292 strand law flipped), the
/// pixel-art wall NEAREST at its own block-boundary straddle under
/// the world-first storage (its own policy, never the first asset's
/// trilinear), and the two storage forms of the SAME scene content
/// rendering BYTE-IDENTICAL captures (the storage order is not
/// visible through per-material selection). The OLD failure
/// reproduction stays whole in this binary's first device test (the
/// order-B strand law under the landed immutable design).
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn per_material_sampler_policies_serve_each_wall_under_both_storage_orders() {
    let _guard = sdl_lock();
    // The walls' materials are FIXED across both storage forms (the
    // remap law): wall 0 world A, wall 1 world B, wall 2 pixel art.
    let wall_assets = [
        fixture_asset(TextureRole::WorldMaterial, WORLD_A_EXTENT),
        fixture_asset(TextureRole::WorldMaterial, WORLD_B_EXTENT),
        fixture_asset(TextureRole::PixelArt, PIXEL_C_EXTENT),
    ];
    let wall_chains: Vec<Vec<MipLevel>> = wall_assets
        .iter()
        .map(|asset| {
            let plan = plan_texture_upload(asset.role, extent_of(asset));
            if plan.mip_levels > 1 {
                generate_mip_chain(plan.semantics, ffi_extent(extent_of(asset)), &asset.bytes)
                    .expect("the generated base is tightly packed")
            } else {
                Vec::new()
            }
        })
        .collect();
    let mut form_captures: Vec<Vec<u8>> = Vec::new();
    for (form, (assets, remap)) in [
        ("canonical", (fixture_assets(false), [0u32, 1, 2])),
        (
            "swapped+remapped",
            (fixture_assets(true), SWAPPED_MATERIAL_TEXTURES),
        ),
    ] {
        let mut app = ShellApp::new(ShellConfig {
            title: "COOK sampler witness".into(),
            width: FRAME_SIZE.0,
            height: FRAME_SIZE.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the offscreen shell opens");
        let mut renderer = Renderer::new(
            app.window(),
            RenderConfig {
                demo_scene: DemoScenePreference::Omitted,
                validation: ValidationPreference::On,
                replace_pipelines: true,
                ..Default::default()
            },
        )
        .expect("the renderer constructs");
        let program = fixture_program_remapped(&assets, &remap);
        attach_mixed(&mut renderer, program, true).expect("the mixed scene attaches");
        let census = renderer.allocations();
        assert_eq!(
            census.samplers, 3,
            "form {form}: a mixed per-material scene creates both policy samplers \
             beside the atlas one"
        );
        let _ = app.frame();

        // CLOSE POSE, every wall under its OWN policy: the world
        // walls bilinear (trilinear at negative LOD), the pixel art
        // NEAREST at its block-boundary straddle.
        for (wall, (asset, _)) in wall_assets.iter().zip(&wall_chains).enumerate() {
            let aim = aim_at([wall_center(wall), 0.0, 0.8], [wall_center(wall), 0.0, 0.0]);
            let extent = extent_of(asset);
            let frame = submit_frame_at(&mut renderer, &mut app, aim);
            let (pixel, uv, expected) = if asset.role == TextureRole::PixelArt {
                let (pixel, uv) = select_policy_straddle_pixel(aim, wall, extent, &asset.bytes)
                    .unwrap_or_else(|| {
                        panic!("form {form}: wall {wall} has no policy-straddle pixel")
                    });
                let nearest = nearest_texel(&asset.bytes, extent, uv);
                (
                    pixel,
                    uv,
                    lit_pixel(decode_rgb(nearest), uv_world(uv, wall), aim.eye),
                )
            } else {
                let (pixel, uv) = select_safe_pixel(aim, wall, extent)
                    .unwrap_or_else(|| panic!("form {form}: wall {wall} has no safe pixel"));
                (
                    pixel,
                    uv,
                    lit_pixel(
                        bilinear_texel(&asset.bytes, extent, uv),
                        uv_world(uv, wall),
                        aim.eye,
                    ),
                )
            };
            let sampled = frame.pixel_rgba(pixel.0, pixel.1);
            assert!(
                channel_distance(sampled, expected) <= 2,
                "form {form} close wall {wall} pixel {pixel:?} uv {uv:?}: the wall's \
                 OWN policy must sample it (sampled {sampled:?}, expected {expected:?})"
            );
            println!(
                "COOK: form {form} close wall {wall}: sampled {sampled:?} == the wall's \
                 own-policy oracle"
            );
        }

        // DEEP POSE: every WORLD wall's chain SERVED (the 1×1 level)
        // — under the pixel-art-first storage too (the strand law
        // flipped by per-material selection).
        let deep = aim_at([0.0, 0.0, DEEP_DISTANCE], [0.0, 0.0, 0.0]);
        let frame = submit_frame_at(&mut renderer, &mut app, deep);
        for (wall, (asset, chain)) in wall_assets.iter().zip(&wall_chains).enumerate() {
            if asset.role != TextureRole::WorldMaterial {
                continue;
            }
            let Some(pixel) = wall_center_pixel(deep, wall) else {
                continue;
            };
            let sampled = frame.pixel_rgba(pixel.0, pixel.1);
            let deep_texel = chain
                .last()
                .expect("a chain-bearing asset")
                .texels
                .as_chunks::<4>()
                .0[0];
            let expected = lit_pixel(
                decode_rgb(deep_texel),
                uv_world([UV_REPEATS / 2.0, UV_REPEATS / 2.0], wall),
                deep.eye,
            );
            assert!(
                channel_distance(sampled, expected) <= 2,
                "form {form} deep wall {wall}: per-material selection must SERVE the \
                 chain's 1×1 level (sampled {sampled:?}, expected {expected:?})"
            );
            println!(
                "COOK: form {form} deep wall {wall}: sampled {sampled:?} == the 1×1 \
                 chain level (the strand law flipped)"
            );
        }
        // The deep-pose capture joins the cross-form byte-identity
        // comparison (plus one mid-sweep pose below).
        form_captures.push(frame.bytes.clone());
        let mid = sweep_poses()[4];
        let frame = submit_frame_at(&mut renderer, &mut app, mid);
        form_captures.push(frame.bytes.clone());
        assert_eq!(renderer.stats().validation_errors, 0, "form {form}");
    }
    // THE STORAGE-SWAP LAW: the SAME scene content under the swapped
    // storage renders BYTE-IDENTICAL captures (each wall kept its
    // material; per-material selection makes the storage order
    // invisible).
    assert_eq!(
        form_captures[0], form_captures[2],
        "the deep-pose capture must be byte-identical across the storage forms"
    );
    assert_eq!(
        form_captures[1], form_captures[3],
        "the mid-sweep capture must be byte-identical across the storage forms"
    );
    println!(
        "COOK: corrected-path witness complete — both storage forms byte-identical \
         ({} B captures)",
        form_captures[0].len()
    );
}

/// The witness's frame submission (the fixture's own shape, named for
/// this section's reuse). E3: the RESULT-returning form below is the
/// timing half's source (the GPU render milliseconds ride the
/// FrameResult); this captured-frame-only form is the battery's
/// original shape, unchanged.
fn submit_frame_at(renderer: &mut Renderer, app: &mut ShellApp, aim: Aim) -> CapturedFrame {
    submit_frame_result_at(renderer, app, aim).0
}

fn submit_frame_result_at(
    renderer: &mut Renderer,
    app: &mut ShellApp,
    aim: Aim,
) -> (CapturedFrame, engine_renderer::FrameResult) {
    renderer.request_frame_capture().expect("capture requested");
    let result = renderer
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
                light: fixture_light(),
                shadows: None,
                population_snapshot: None,
                population: None,
                sky: None,
                post: false,
                wet: None,
            }),
        })
        .expect("the frame presents");
    assert!(result.presented);
    let _ = app.frame();
    let frame = renderer
        .take_frame_capture()
        .expect("the capture is read back")
        .expect("one capture per request");
    (frame, result)
}

// ---- the cook device test (COOK item 1 — the runtime half) ----

/// COOK item 1 — the runtime half with SOURCE ACCESS REMOVED: the
/// authoring half cooks the fixture's three swatches to REAL files
/// (artifact + manifest, under the test runner's temp dir — never
/// project data) and DROPS the sources; the runtime half builds its
/// scene ONLY from the loaded artifacts (each manifest's digest row
/// the only identity input — the runtime never sees a manifest, a
/// license or a source hash), attaches through the ordinary public
/// entry, and DRAWS the loaded chains: the close-pose exact oracles
/// (bilinear under the world walls' trilinear, nearest under the
/// pixel art) and the deep-pose 1×1-level oracle, all sourced from
/// the LOADED chain's own bytes, plus the byte-identity witness (the
/// loaded chain == what the runtime's generator produces from the
/// loaded base — the central invariant, drawn).
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn cooked_artifacts_load_without_source_access_and_draw_their_chains() {
    let _guard = sdl_lock();
    // ---- THE AUTHORING HALF (scoped: the sources die at the block's
    // end — the runtime half below has NO access to them) ----
    let cooked_files: Vec<(std::path::PathBuf, [u8; 32])> = {
        let sources = [
            fixture_asset(TextureRole::WorldMaterial, WORLD_A_EXTENT),
            fixture_asset(TextureRole::WorldMaterial, WORLD_B_EXTENT),
            fixture_asset(TextureRole::PixelArt, PIXEL_C_EXTENT),
        ];
        let dir = std::env::temp_dir();
        sources
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let identity = engine_renderer::cook::SourceIdentity {
                    name: format!("fixture swatch {index}"),
                    license: "generated — no acquired content (the fixture's \
                              own swatch class)"
                        .into(),
                    source_sha256: engine_core::sha256::digest(&source.bytes),
                };
                let cooked =
                    engine_renderer::cook::cook_asset(source, &identity).expect("the source cooks");
                let artifact_path = dir.join(format!("cook-device-{index}.bin"));
                let manifest_path = dir.join(format!("cook-device-{index}.manifest"));
                let disk = engine_renderer::cook::write_cooked_artifact(&artifact_path, &cooked)
                    .expect("the artifact writes");
                engine_renderer::cook::write_cooked_manifest(&manifest_path, &cooked)
                    .expect("the manifest writes");
                assert_eq!(disk, cooked.artifact.len() as u64);
                println!(
                    "COOK: authored asset {index} ({}×{} {}): artifact {} B on disk, \
                     manifest {} B",
                    source.extent.width,
                    source.extent.height,
                    role_name(source.role),
                    cooked.artifact.len(),
                    cooked.manifest.len()
                );
                // The authoring side hands the runtime ONLY the
                // manifest's digest row — the identity contract's
                // whole surface.
                let digest = engine_renderer::cook::manifest_artifact_digest(&cooked.manifest)
                    .expect("the manifest's digest row parses");
                (artifact_path, digest)
            })
            .collect()
        // `sources` and every `cooked` value die HERE — the runtime
        // half holds only the artifact PATHS and the expected
        // DIGESTS.
    };

    // ---- THE RUNTIME HALF (no source bytes anywhere in scope) ----
    let mut loaded_assets = Vec::new();
    let mut loaded_chains: Vec<Vec<MipLevel>> = Vec::new();
    let mut disk_total = 0_u64;
    for (path, expected) in &cooked_files {
        let loaded = engine_renderer::cook::load_cooked_artifact(path, Some(*expected))
            .expect("the cooked artifact loads through the bounded validation");
        // THE BYTE-IDENTITY WITNESS, drawn-side: the loaded chain is
        // exactly what the runtime's own generator produces from the
        // LOADED base (the cook's central invariant — the runtime
        // never needs the source to check it).
        if let Some(chain) = &loaded.asset.cooked {
            let runtime_chain = generate_mip_chain(
                loaded.plan.semantics,
                ffi_extent((loaded.asset.extent.width, loaded.asset.extent.height)),
                &loaded.asset.bytes,
            )
            .expect("the loaded base generates");
            for (level, (cooked_level, runtime_level)) in
                chain.iter().zip(&runtime_chain).enumerate()
            {
                assert_eq!(
                    cooked_level.texels, runtime_level.texels,
                    "the loaded chain's level {level} == the runtime generator's own \
                     bytes (the central invariant, drawn)"
                );
            }
            loaded_chains.push(chain.clone());
        } else {
            loaded_chains.push(Vec::new());
        }
        println!(
            "COOK: loaded asset {}×{} {} ({} levels, artifact {} B, digest {})",
            loaded.asset.extent.width,
            loaded.asset.extent.height,
            role_name(loaded.asset.role),
            loaded.plan.mip_levels,
            loaded.artifact_bytes,
            loaded
                .digest
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .take(8)
                .collect::<String>()
        );
        disk_total += loaded.artifact_bytes;
        loaded_assets.push(loaded.asset);
    }
    assert_eq!(
        loaded_assets.len(),
        3,
        "the three cooked artifacts load (the pixel art through the grandfathered \
         single-level shape)"
    );
    assert!(
        loaded_assets[2].cooked.is_none(),
        "the pixel-art artifact loads to the grandfathered single-level shape"
    );

    // THE DRAW: the ordinary public attach over the loaded assets
    // (the corner attach consumes the pre-cooked chains instead of
    // generating), the same fixture walls and oracles as the
    // generated-source battery — every oracle sourced from the
    // LOADED bytes.
    let mut app = ShellApp::new(ShellConfig {
        title: "COOK load+draw".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .expect("the renderer constructs");
    let attach_started = std::time::Instant::now();
    renderer
        .attach_program(fixture_program_remapped(&loaded_assets, &[0, 1, 2]))
        .expect("the loaded scene attaches");
    let attach_ms = attach_started.elapsed().as_secs_f64() * 1000.0;
    let census = renderer.allocations();
    assert_eq!(
        census.samplers, 3,
        "the world-first loaded scene creates both policy samplers beside the atlas one"
    );
    let _ = app.frame();

    // The close-pose exact oracles — the SAME oracles the G01
    // fixture's world-first order asserts on the GENERATED sources:
    // under the landed immutable design the loaded scene's first
    // asset (a world material) governs binding 0, so every wall
    // samples bilinear at the close pose (the per-material
    // corrected-path witness lives in this binary's prototype test;
    // THIS test's law is loaded == generated, drawn).
    for (wall, asset) in loaded_assets.iter().enumerate() {
        let aim = aim_at([wall_center(wall), 0.0, 0.8], [wall_center(wall), 0.0, 0.0]);
        let extent = extent_of(asset);
        let frame = submit_frame_at(&mut renderer, &mut app, aim);
        let (pixel, uv) = select_safe_pixel(aim, wall, extent)
            .unwrap_or_else(|| panic!("cook wall {wall} has no safe pixel"));
        let expected = lit_pixel(
            bilinear_texel(&asset.bytes, extent, uv),
            uv_world(uv, wall),
            aim.eye,
        );
        let sampled = frame.pixel_rgba(pixel.0, pixel.1);
        assert!(
            channel_distance(sampled, expected) <= 2,
            "cook close wall {wall} pixel {pixel:?} uv {uv:?}: the loaded wall must \
             sample exactly as the generated-source fixture does (sampled {sampled:?}, \
             expected {expected:?})"
        );
        println!(
            "COOK: loaded close wall {wall}: sampled {sampled:?} == the generated-source \
             fixture's own oracle"
        );
    }

    // THE CONTROL, part 1: the loaded scene's deep + mid captures.
    let mut loaded_captures: Vec<Vec<u8>> = Vec::new();
    let deep = aim_at([0.0, 0.0, DEEP_DISTANCE], [0.0, 0.0, 0.0]);
    let deep_frame = submit_frame_at(&mut renderer, &mut app, deep);
    loaded_captures.push(deep_frame.bytes.clone());
    let mid = sweep_poses()[4];
    loaded_captures.push(submit_frame_at(&mut renderer, &mut app, mid).bytes);

    // The deep-pose oracle: the world walls' LOADED chains served at
    // their 1×1 level (the chain the artifact carried — drawn).
    let frame = &deep_frame;
    for (wall, (asset, chain)) in loaded_assets.iter().zip(&loaded_chains).enumerate() {
        if asset.role != TextureRole::WorldMaterial {
            continue;
        }
        let Some(pixel) = wall_center_pixel(deep, wall) else {
            continue;
        };
        let sampled = frame.pixel_rgba(pixel.0, pixel.1);
        let deep_texel = chain
            .last()
            .expect("a chain-bearing loaded asset")
            .texels
            .as_chunks::<4>()
            .0[0];
        let expected = lit_pixel(
            decode_rgb(deep_texel),
            uv_world([UV_REPEATS / 2.0, UV_REPEATS / 2.0], wall),
            deep.eye,
        );
        assert!(
            channel_distance(sampled, expected) <= 2,
            "cook deep wall {wall}: the LOADED chain's 1×1 level must be the sample \
             (sampled {sampled:?}, expected {expected:?})"
        );
        println!(
            "COOK: loaded deep wall {wall}: sampled {sampled:?} == the loaded \
             chain's 1×1 level (the artifact's chain, drawn)"
        );
    }
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the loaded-scene draw is validation-clean"
    );
    let stats = renderer.stats();
    println!(
        "COOK: load+draw census: texture_bytes {}, samplers {}, upload_submits {}, \
         staging pool {} B, upload blocking wait {} ns",
        census.texture_bytes,
        census.samplers,
        census.upload_submits,
        census.staging_pool_bytes,
        census.upload_blocking_wait_ns
    );
    println!(
        "COOK: load+draw attach {} ms; disk total {} B across 3 artifacts; \
         hardware {} ({}, Vulkan {})",
        attach_ms, disk_total, stats.gpu_name, stats.device_type, stats.api_version
    );
    // THE CONTROL, part 2: a SECOND renderer over the freshly
    // RE-AUTHORED fixture (the deterministic generator's same three
    // swatches — the runtime half above never touched these bytes;
    // this is the experiment's control arm, not a runtime input)
    // must render BYTE-IDENTICAL captures at the same poses —
    // loaded == generated, drawn end to end.
    drop(renderer);
    drop(app);
    let mut control_app = ShellApp::new(ShellConfig {
        title: "COOK control".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let mut control_renderer = Renderer::new(
        control_app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .expect("the control renderer constructs");
    control_renderer
        .attach_program(fixture_program(&fixture_assets(false)))
        .expect("the generated-source control attaches");
    let _ = control_app.frame();
    let control_deep = submit_frame_at(&mut control_renderer, &mut control_app, deep);
    let control_mid = submit_frame_at(&mut control_renderer, &mut control_app, mid);
    assert_eq!(
        control_deep.bytes, loaded_captures[0],
        "the deep-pose capture: the LOADED scene == the generated-source control, \
         byte for byte"
    );
    assert_eq!(
        control_mid.bytes, loaded_captures[1],
        "the mid-sweep capture: the LOADED scene == the generated-source control, \
         byte for byte"
    );
    assert_eq!(control_renderer.stats().validation_errors, 0);
    println!(
        "COOK: loaded == generated, drawn: the deep + mid-sweep captures are \
         byte-identical ({} B each) against the re-authored control",
        loaded_captures[0].len()
    );
    for (path, _) in &cooked_files {
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(path.with_extension("manifest"));
    }
}

// ---- the migration ladder's INTERNAL step (E4, handoff-21814363 item 5) ----

/// E4 — the INTERNAL integration experiment the owner dispatched
/// ahead of ratification (the migration ladder's middle rung; the
/// OUTER rungs — project save/load compatibility and public
/// persistence — stay OWNER-GATED and nothing here persists as
/// project data): the manifest comes from DISK, the sources are
/// gone, the cooked artifacts load through the E2-hardened reader
/// (the manifest's digest row the only identity input), the scene
/// renders through the EXPERIMENTAL per-material sampler policy B
/// ([`ExperimentalScenePolicy::PerMaterialSamplers`] — the owner's
/// "B as direction" ruling; the shipped default stays the immutable
/// first-asset design), then the drawn generation is EVICTED (the
/// attach replacement's retirement — the ledger's fence-waited
/// release of the live generation's device residency), the assets
/// RELOAD from the same disk pair, and the re-rendered frames must
/// be BYTE-IDENTICAL. A tampered artifact must refuse TYPED while
/// the last-good scene keeps rendering byte-exact (safe refusal +
/// last-good retention), and the ladder's residency is MEASURED:
/// the host peak (VmHWM, printed never pinned — pod-observational),
/// the staging pool, the device texture census, and the DUPLICATE
/// CHAIN COPIES enumerated (the parsed host chain, the staging
/// batch, and the device copy — three simultaneous forms of the
/// same chain bytes during the upload window).
///
/// RED DISCIPLINE: no defect shape exists at this base — the lane's
/// scratch probe ran the whole ladder green at `1bd9fd6f` (the
/// retained log `e4-evidence/probe-at-base.log`), so this witness
/// lands as the ladder's PERMANENT law, not as a repair.
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn cooked_manifests_from_disk_evict_reload_and_compare_byte_exact_via_policy_b() {
    let _guard = sdl_lock();
    let peak_at_start = peak_resident_kib();

    // ---- THE AUTHORING HALF (scoped: the sources die at the
    // block's end — the runtime half below has NO access to them) —
    // the same three swatches the fixture's other cook tests use ----
    let cooked_paths: Vec<(std::path::PathBuf, std::path::PathBuf)> = {
        let sources = [
            fixture_asset(TextureRole::WorldMaterial, WORLD_A_EXTENT),
            fixture_asset(TextureRole::WorldMaterial, WORLD_B_EXTENT),
            fixture_asset(TextureRole::PixelArt, PIXEL_C_EXTENT),
        ];
        let dir = std::env::temp_dir();
        sources
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let identity = engine_renderer::cook::SourceIdentity {
                    name: format!("E4 internal-step swatch {index}"),
                    license: "generated — no acquired content (the fixture's \
                              own swatch class)"
                        .into(),
                    source_sha256: engine_core::sha256::digest(&source.bytes),
                };
                let cooked =
                    engine_renderer::cook::cook_asset(source, &identity).expect("the source cooks");
                let artifact_path = dir.join(format!("e4-internal-{index}.bin"));
                let manifest_path = dir.join(format!("e4-internal-{index}.manifest"));
                engine_renderer::cook::write_cooked_artifact(&artifact_path, &cooked)
                    .expect("the artifact writes");
                engine_renderer::cook::write_cooked_manifest(&manifest_path, &cooked)
                    .expect("the manifest writes");
                (artifact_path, manifest_path)
            })
            .collect()
        // `sources` and every `cooked` value die HERE — the runtime
        // half holds only the artifact and manifest PATHS on disk.
    };

    // ---- THE RUNTIME HALF: MANIFEST FROM DISK, SOURCE ACCESS
    // REMOVED. Each generation reads the manifest FILE and derives
    // its expected digest from the manifest's own `artifact-sha256`
    // row — the disk pair is the whole runtime input ----
    let load_generation = |label: &str| -> Vec<engine_renderer::cook::LoadedCookedTexture> {
        cooked_paths
            .iter()
            .map(|(artifact_path, manifest_path)| {
                let manifest = std::fs::read_to_string(manifest_path)
                    .expect("the manifest file reads from disk");
                let expected = engine_renderer::cook::manifest_artifact_digest(&manifest)
                    .expect("the manifest's digest row parses");
                engine_renderer::cook::load_cooked_artifact(artifact_path, Some(expected))
                    .unwrap_or_else(|error| panic!("generation {label}: {error}"))
            })
            .collect()
    };
    let first = load_generation("first");
    assert_eq!(first.len(), 3, "the three cooked disk pairs load");
    // THE BYTE-IDENTITY WITNESS (the central invariant, runtime-side
    // — the runtime never needs the source to check it): every
    // loaded chain is exactly what the runtime's own generator
    // produces from the LOADED base.
    for loaded in &first {
        if let Some(chain) = &loaded.asset.cooked {
            let runtime_chain = generate_mip_chain(
                loaded.plan.semantics,
                ffi_extent((loaded.asset.extent.width, loaded.asset.extent.height)),
                &loaded.asset.bytes,
            )
            .expect("the loaded base generates");
            for (level, (cooked_level, runtime_level)) in
                chain.iter().zip(&runtime_chain).enumerate()
            {
                assert_eq!(
                    cooked_level.texels, runtime_level.texels,
                    "the loaded chain's level {level} == the runtime generator's own \
                     bytes (the central invariant)"
                );
            }
        } else {
            assert_eq!(
                loaded.plan.mip_levels, 1,
                "a chainless load is the grandfathered single-level shape"
            );
        }
    }
    assert!(
        first[2].asset.cooked.is_none(),
        "the pixel-art pair loads to the grandfathered single-level shape"
    );
    // THE DUPLICATE-CHAIN HOST CENSUS: what each loaded asset holds
    // and what the artifact packed. The PAYLOAD is the level set the
    // device receives (the chain's own levels — level 0 IS the base
    // — or the single-level base); the PARSED host form retains the
    // base TWICE for chain-bearing assets (`asset.bytes` beside the
    // chain's own level 0) — the duplicate copy this census counts,
    // with the cold disk copy beside them both.
    let mut artifact_total = 0_u64;
    let mut payload_total = 0_u64;
    let mut parsed_total = 0_u64;
    let mut level_count = 0_u32;
    for loaded in &first {
        artifact_total += loaded.artifact_bytes;
        parsed_total += loaded.asset.bytes.len() as u64;
        if let Some(chain) = &loaded.asset.cooked {
            for level in chain {
                payload_total += level.texels.len() as u64;
                parsed_total += level.texels.len() as u64;
                level_count += 1;
            }
        } else {
            payload_total += loaded.asset.bytes.len() as u64;
            level_count += 1;
        }
    }
    assert_eq!(
        artifact_total,
        payload_total + 72 * 3 + 24 * u64::from(level_count),
        "the artifact bytes == the payload + the header and level-table overhead \
         (the exact accounting: 72 B header + 24 B per level row)"
    );
    let duplicated_base = parsed_total - payload_total;
    assert_eq!(
        duplicated_base,
        first[0].asset.bytes.len() as u64 + first[1].asset.bytes.len() as u64,
        "the duplicate copy is exactly the chain-bearing assets' base level (held \
         both as `asset.bytes` and as the chain's level 0; the single-level asset \
         is not duplicated)"
    );
    let peak_after_load = peak_resident_kib();
    println!(
        "E4: host residency after the disk loads — payload {payload_total} B across \
         {level_count} levels, parsed host form {parsed_total} B (the duplicated base \
         {duplicated_base} B), packed artifacts {artifact_total} B on disk (the cold \
         copy), peak resident {} → {} KiB (VmHWM where the OS exposes it)",
        peak_at_start
            .map(|kib| kib.to_string())
            .unwrap_or_else(|| "unavailable".into()),
        peak_after_load
            .map(|kib| kib.to_string())
            .unwrap_or_else(|| "unavailable".into()),
    );

    // ---- RENDER VIA POLICY B (the experimental per-material
    // sampler direction; the default promotion stays owner-gated) —
    // the ordinary public experimental attach over the loaded assets ----
    let mut app = ShellApp::new(ShellConfig {
        title: "E4 internal step".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .expect("the renderer constructs");
    let floor = renderer.allocations();
    let first_assets: Vec<TextureAsset> = first.iter().map(|loaded| loaded.asset.clone()).collect();
    attach_mixed(
        &mut renderer,
        fixture_program_remapped(&first_assets, &[0, 1, 2]),
        true,
    )
    .expect("the loaded scene attaches through policy B");
    let census_attach = renderer.allocations();
    assert_eq!(
        census_attach.samplers, 3,
        "the per-material scene creates both policy samplers beside the atlas one"
    );
    assert!(
        census_attach.texture_bytes - floor.texture_bytes >= payload_total,
        "the device holds at least the scene's whole payload (delta {}, payload \
         {payload_total})",
        census_attach.texture_bytes - floor.texture_bytes
    );
    assert_eq!(
        census_attach.texture_memory,
        floor.texture_memory + 3,
        "the attach makes exactly one texture allocation per asset (the pooled-image \
         census law)"
    );
    assert!(
        census_attach.staging_pool_bytes.is_power_of_two(),
        "the staging pool's backing must be a power of two (got {})",
        census_attach.staging_pool_bytes
    );
    assert!(
        census_attach.staging_pool_bytes >= payload_total,
        "the staging pool must cover the whole upload batch (pool {}, batch \
         {payload_total})",
        census_attach.staging_pool_bytes
    );
    println!(
        "E4: attach census (policy B) — device texture bytes {} (floor {} + scene-side \
         {} = the payload {} + the device's own image padding and staging tails {}), \
         texture allocations {} (+{}), staging pool {} B in {} growth events, upload \
         submits {}, permanent staging tail {} B — the duplicate chain forms at the \
         upload window: parsed host copy + staging batch + device image",
        census_attach.texture_bytes,
        floor.texture_bytes,
        census_attach.texture_bytes - floor.texture_bytes,
        payload_total,
        census_attach.texture_bytes - floor.texture_bytes - payload_total,
        census_attach.texture_memory,
        census_attach.texture_memory - floor.texture_memory,
        census_attach.staging_pool_bytes,
        census_attach.staging_pool_growth_events,
        census_attach.upload_submits,
        census_attach.texture_staging_tail_bytes
    );
    let _ = app.frame();

    // THE CLOSE-POSE ORACLES under each wall's OWN policy (B's law —
    // the world walls bilinear, the pixel art nearest at its
    // block-boundary straddle), every oracle sourced from the
    // LOADED bytes.
    for (wall, loaded) in first.iter().enumerate() {
        let asset = &loaded.asset;
        let aim = aim_at([wall_center(wall), 0.0, 0.8], [wall_center(wall), 0.0, 0.0]);
        let extent = extent_of(asset);
        let frame = submit_frame_at(&mut renderer, &mut app, aim);
        let (pixel, uv, expected) = if asset.role == TextureRole::PixelArt {
            let (pixel, uv) = select_policy_straddle_pixel(aim, wall, extent, &asset.bytes)
                .unwrap_or_else(|| panic!("E4 wall {wall} has no policy-straddle pixel"));
            (
                pixel,
                uv,
                lit_pixel(
                    decode_rgb(nearest_texel(&asset.bytes, extent, uv)),
                    uv_world(uv, wall),
                    aim.eye,
                ),
            )
        } else {
            let (pixel, uv) = select_safe_pixel(aim, wall, extent)
                .unwrap_or_else(|| panic!("E4 wall {wall} has no safe pixel"));
            (
                pixel,
                uv,
                lit_pixel(
                    bilinear_texel(&asset.bytes, extent, uv),
                    uv_world(uv, wall),
                    aim.eye,
                ),
            )
        };
        let sampled = frame.pixel_rgba(pixel.0, pixel.1);
        assert!(
            channel_distance(sampled, expected) <= 2,
            "E4 close wall {wall} pixel {pixel:?} uv {uv:?}: the wall's OWN policy must \
             sample it through the loaded chain (sampled {sampled:?}, expected {expected:?})"
        );
        println!(
            "E4: close wall {wall}: sampled {sampled:?} == the wall's own-policy oracle \
             over the loaded bytes"
        );
    }

    // THE CAPTURE SET at three poses (close wall 0, the mid-sweep
    // pose, the deep pose) — the pre-eviction reference the reload
    // must reproduce byte for byte.
    let poses = [
        aim_at([wall_center(0), 0.0, 0.8], [wall_center(0), 0.0, 0.0]),
        sweep_poses()[4],
        aim_at([0.0, 0.0, DEEP_DISTANCE], [0.0, 0.0, 0.0]),
    ];
    let close_frame = submit_frame_at(&mut renderer, &mut app, poses[0]);
    let mid_frame = submit_frame_at(&mut renderer, &mut app, poses[1]);
    let deep_frame = submit_frame_at(&mut renderer, &mut app, poses[2]);
    let before: Vec<Vec<u8>> = vec![
        close_frame.bytes.clone(),
        mid_frame.bytes.clone(),
        deep_frame.bytes.clone(),
    ];
    // THE DEEP-PULSE ORACLE: the world walls' LOADED chains served
    // at their 1×1 level (policy B serves every chain at depth).
    let deep = poses[2];
    for (wall, loaded) in first.iter().enumerate() {
        if loaded.asset.role != TextureRole::WorldMaterial {
            continue;
        }
        let Some(pixel) = wall_center_pixel(deep, wall) else {
            continue;
        };
        let deep_texel = loaded
            .asset
            .cooked
            .as_ref()
            .and_then(|chain| chain.last())
            .expect("a chain-bearing loaded asset")
            .texels
            .as_chunks::<4>()
            .0[0];
        let sampled = deep_frame.pixel_rgba(pixel.0, pixel.1);
        let expected = lit_pixel(
            decode_rgb(deep_texel),
            uv_world([UV_REPEATS / 2.0, UV_REPEATS / 2.0], wall),
            deep.eye,
        );
        assert!(
            channel_distance(sampled, expected) <= 2,
            "E4 deep wall {wall}: the LOADED chain's 1×1 level must be the sample \
             (sampled {sampled:?}, expected {expected:?})"
        );
        println!(
            "E4: deep wall {wall}: sampled {sampled:?} == the loaded chain's 1×1 level \
             (the artifact's chain, served through policy B)"
        );
    }
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the loaded-scene draw through policy B is validation-clean"
    );

    // ---- EVICT + RELOAD: the second attach on the live renderer is
    // a REPLACEMENT — the ledger retires the DRAWN generation (the
    // retirement gate waits its last referencing fences, then
    // releases its device residency); the fresh generation uploads
    // from a SECOND disk load of the same manifest+artifact pairs ----
    let second = load_generation("reload");
    for (before_load, after_load) in first.iter().zip(&second) {
        assert_eq!(
            before_load.asset, after_load.asset,
            "the reload's asset is byte-identical to the first load (extent, role, \
             bytes, chain)"
        );
        assert_eq!(
            before_load.digest, after_load.digest,
            "the reload's digest is identical"
        );
    }
    let second_assets: Vec<TextureAsset> =
        second.iter().map(|loaded| loaded.asset.clone()).collect();
    attach_mixed(
        &mut renderer,
        fixture_program_remapped(&second_assets, &[0, 1, 2]),
        true,
    )
    .expect("the reloaded scene attaches (the replacement retires the drawn generation)");
    let census_reload = renderer.allocations();
    // THE EVICTION'S RELEASE LAW (the LIVE census — driver-relative,
    // content-equal, so platform-uniform): after the replacement the
    // retired generation's device texture residency is GONE — the
    // census returns to exactly the pre-eviction value, no
    // accumulation across generations.
    assert_eq!(
        census_reload.texture_bytes, census_attach.texture_bytes,
        "the eviction released the retired generation's device residency (the LIVE \
         texture census returns to the pre-eviction value)"
    );
    assert_eq!(
        census_reload.staging_pool_bytes, census_attach.staging_pool_bytes,
        "the reload reuses the grown staging pool (no second growth)"
    );
    assert_eq!(
        census_reload.staging_pool_growth_events,
        census_attach.staging_pool_growth_events
    );
    println!(
        "E4: evict+reload census — LIVE texture bytes {} (== the pre-eviction value; \
         the release law), staging pool {} B unchanged; the replacement's creation \
         cost (MONOTONIC counts, the retired objects destroyed): samplers +{}, \
         descriptor pools +{}, sets +{}, device memories +{}",
        census_reload.texture_bytes,
        census_reload.staging_pool_bytes,
        census_reload.samplers - census_attach.samplers,
        census_reload.descriptor_pools - census_attach.descriptor_pools,
        census_reload.descriptor_sets - census_attach.descriptor_sets,
        census_reload.device_memory - census_attach.device_memory
    );
    // THE PEAK-STAGING WITNESS (the documented estimate the ledger's
    // peak-resident-generations census surfaces): during the swap
    // the retiring and the publishing generation are BOTH resident —
    // two full copies of the scene's device bytes.
    let admitted = fixture_program_remapped(&second_assets, &[0, 1, 2])
        .admit()
        .expect("the reloaded program admits (device-free)");
    println!(
        "E4: the replacement's peak-residency estimate (the ledger's \
         peak-resident-generations census surface, CPU-side): {} device bytes — \
         the admitted generation's {} B counted at BOTH sides of the swap",
        admitted.resident_device_bytes() * 2,
        admitted.resident_device_bytes()
    );

    // ---- THE RELOAD COMPARISON, byte-exact at every pose ----
    for (pose_index, (&aim, before_bytes)) in poses.iter().zip(&before).enumerate() {
        let after = submit_frame_at(&mut renderer, &mut app, aim);
        assert_eq!(
            after.bytes, *before_bytes,
            "pose {pose_index}: the reloaded generation's capture must be byte-identical \
             to the pre-eviction capture (the reload comparison)"
        );
    }
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the reloaded-scene draw through policy B is validation-clean"
    );
    println!(
        "E4: evict → reload → compare: all {} captures byte-identical ({} B each)",
        poses.len(),
        before[0].len()
    );

    // ---- SAFE REFUSAL + LAST-GOOD RETENTION: a tampered payload
    // byte must refuse TYPED at the digest check, and the LIVE
    // scene (the last good) must keep rendering byte-exact — the
    // failed reload displaces nothing ----
    let (tamper_artifact, _) = &cooked_paths[0];
    let original_artifact =
        std::fs::read(tamper_artifact).expect("the artifact reads for the tamper");
    let mut tampered = original_artifact.clone();
    let tamper_offset = tampered.len() - 1;
    tampered[tamper_offset] ^= 0xff;
    std::fs::write(tamper_artifact, &tampered).expect("the tampered artifact writes");
    let refusal = {
        let manifest = std::fs::read_to_string(&cooked_paths[0].1).expect("the manifest reads");
        let expected = engine_renderer::cook::manifest_artifact_digest(&manifest)
            .expect("the manifest's digest row parses");
        engine_renderer::cook::load_cooked_artifact(tamper_artifact, Some(expected))
    };
    match refusal {
        Err(engine_renderer::cook::CookError::DigestMismatch { embedded, computed }) => {
            assert_ne!(
                embedded, computed,
                "the tampered payload's recomputed digest differs from the embedded one"
            );
            println!(
                "E4: the tampered artifact refuses typed (DigestMismatch — corruption \
                 named, never a wrong render)"
            );
        }
        other => panic!("the tampered artifact must refuse DigestMismatch (got {other:?})"),
    }
    // LAST-GOOD: the live scene renders on, byte-exact, untouched.
    let last_good = submit_frame_at(&mut renderer, &mut app, poses[2]);
    assert_eq!(
        last_good.bytes, before[2],
        "the last-good scene renders byte-exact after the failed reload"
    );
    // The restore closes the loop: the healed disk pair loads again.
    std::fs::write(tamper_artifact, &original_artifact).expect("the artifact restores");
    let healed = {
        let manifest = std::fs::read_to_string(&cooked_paths[0].1).expect("the manifest reads");
        let expected = engine_renderer::cook::manifest_artifact_digest(&manifest)
            .expect("the manifest's digest row parses");
        engine_renderer::cook::load_cooked_artifact(tamper_artifact, Some(expected))
    };
    assert!(
        healed.is_ok(),
        "the restored artifact loads again (the refusal was \
         the corruption, never a permanent lockout)"
    );

    // ---- THE LADDER'S TAIL MEASUREMENTS ----
    let peak_at_end = peak_resident_kib();
    let stats = renderer.stats();
    println!(
        "E4: ladder tail — peak resident {} → {} → {} KiB (VmHWM where the OS exposes \
         it; the software rasterizer's device copies are host memory — the peak \
         includes every duplicate chain form), validation errors {}",
        peak_at_start
            .map(|kib| kib.to_string())
            .unwrap_or_else(|| "unavailable".into()),
        peak_after_load
            .map(|kib| kib.to_string())
            .unwrap_or_else(|| "unavailable".into()),
        peak_at_end
            .map(|kib| kib.to_string())
            .unwrap_or_else(|| "unavailable".into()),
        stats.validation_errors
    );
    println!(
        "E4: hardware {} ({}, Vulkan {})",
        stats.gpu_name, stats.device_type, stats.api_version
    );
    for (artifact_path, manifest_path) in &cooked_paths {
        let _ = std::fs::remove_file(artifact_path);
        let _ = std::fs::remove_file(manifest_path);
    }
}

/// The process's current peak resident set (KiB), where the OS
/// exposes it (Linux /proc/self/status; `None` elsewhere). A
/// PRINTED measurement for the ladder's host-peak witness — never
/// an asserted pin, and deliberately UNGATED (no cfg attribute: the
/// renderer battery's platform-uniformity law, the E2 residency
/// witness's own shape).
fn peak_resident_kib() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

// ---- the four-pass comparison fixture (COOK item 2) ----

/// The comparison scene's constants: a ground plate (world A) + a
/// world-material wall + a pixel-art wall (THREE materials — the
/// shadowed/reflection/skinned families' compiled boundary), the wet
/// plan mirroring the wall in the ground, and a rest-pose npc placed
/// in front of the wall (the populated leg's skinned draw).
const CMP_GROUND_HALF: f32 = 6.0;
const CMP_WALL_X0: f32 = -3.4;
const CMP_WALL_X1: f32 = -0.4;
const CMP_WALL_TOP: f32 = 3.0;
const CMP_WALL_Z: f32 = 0.5;
const CMP_PIXEL_X0: f32 = 0.4;
const CMP_PIXEL_X1: f32 = 3.4;
const CMP_WALL_REPEATS: f32 = 6.0;

fn quad_into(
    vertices: &mut Vec<LitVertex>,
    corners: [[f32; 3]; 4],
    normal: [f32; 3],
    uv: impl Fn([f32; 3]) -> [f32; 2],
) {
    for index in [0, 1, 2, 0, 2, 3] {
        let pos = corners[index];
        vertices.push(LitVertex {
            pos,
            normal,
            uv: uv(pos),
        });
    }
}

/// The comparison program: ground (material 0, world A), the wall
/// (material 1, world B), the pixel-art wall (material 2) — the wet
/// plan's receiver the ground, the reflected role the world wall.
fn comparison_program() -> SceneProgram {
    let assets = vec![
        fixture_asset(TextureRole::WorldMaterial, WORLD_A_EXTENT),
        fixture_asset(TextureRole::WorldMaterial, WORLD_B_EXTENT),
        fixture_asset(TextureRole::PixelArt, PIXEL_C_EXTENT),
    ];
    let mut vertices = Vec::new();
    let mut draws = Vec::new();
    let mut start = vertices.len() as u32;
    quad_into(
        &mut vertices,
        [
            [-CMP_GROUND_HALF, 0.0, CMP_GROUND_HALF],
            [CMP_GROUND_HALF, 0.0, CMP_GROUND_HALF],
            [CMP_GROUND_HALF, 0.0, -CMP_GROUND_HALF],
            [-CMP_GROUND_HALF, 0.0, -CMP_GROUND_HALF],
        ],
        [0.0, 1.0, 0.0],
        |pos| [pos[0] * 2.0, pos[2] * 2.0],
    );
    draws.push(start..vertices.len() as u32);
    start = vertices.len() as u32;
    quad_into(
        &mut vertices,
        [
            [CMP_WALL_X0, 0.0, CMP_WALL_Z],
            [CMP_WALL_X1, 0.0, CMP_WALL_Z],
            [CMP_WALL_X1, CMP_WALL_TOP, CMP_WALL_Z],
            [CMP_WALL_X0, CMP_WALL_TOP, CMP_WALL_Z],
        ],
        [0.0, 0.0, 1.0],
        |pos| {
            [
                (pos[0] - CMP_WALL_X0) / (CMP_WALL_X1 - CMP_WALL_X0) * CMP_WALL_REPEATS,
                pos[1] / CMP_WALL_TOP * CMP_WALL_REPEATS,
            ]
        },
    );
    draws.push(start..vertices.len() as u32);
    start = vertices.len() as u32;
    quad_into(
        &mut vertices,
        [
            [CMP_PIXEL_X0, 0.0, CMP_WALL_Z],
            [CMP_PIXEL_X1, 0.0, CMP_WALL_Z],
            [CMP_PIXEL_X1, CMP_WALL_TOP, CMP_WALL_Z],
            [CMP_PIXEL_X0, CMP_WALL_TOP, CMP_WALL_Z],
        ],
        [0.0, 0.0, 1.0],
        |pos| {
            [
                (pos[0] - CMP_PIXEL_X0) / (CMP_PIXEL_X1 - CMP_PIXEL_X0) * CMP_WALL_REPEATS,
                pos[1] / CMP_WALL_TOP * CMP_WALL_REPEATS,
            ]
        },
    );
    draws.push(start..vertices.len() as u32);
    let wall_range = draws[1].clone();
    SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed: None,
        materials: (0..3)
            .map(|texture| Material {
                texture,
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            })
            .collect(),
        textures: assets,
        bounds: SceneBounds {
            min: [-CMP_GROUND_HALF, 0.0, -CMP_GROUND_HALF],
            max: [CMP_GROUND_HALF, CMP_WALL_TOP, CMP_WALL_Z + 0.1],
        },
        ground: Some(GroundPlan {
            receiver: GroundRole {
                primitive: 0,
                range: 0..6,
            },
            receiver_plane_y: 0.0,
            reflected: vec![GroundRole {
                primitive: 1,
                range: wall_range,
            }],
        }),
    }
}

/// The comparison pose: sees the wall face-on and the wet ground
/// before it (the reflection leg's mirror image of the wall).
fn comparison_aim() -> Aim {
    aim_at([0.0, 1.7, 10.0], [0.0, 1.5, CMP_WALL_Z])
}

/// The uv of a pixel's center ray on the comparison WALL (the same
/// projection math, against the wall's own quad mapping).
fn comparison_wall_uv(aim: Aim, pixel: (u32, u32)) -> Option<[f32; 2]> {
    let ndc_x = 2.0 * (pixel.0 as f32 + 0.5) / FRAME_SIZE.0 as f32 - 1.0;
    let ndc_y = 1.0 - 2.0 * (pixel.1 as f32 + 0.5) / FRAME_SIZE.1 as f32;
    let ray_camera = [ndc_x * ASPECT / focal(), ndc_y / focal(), -1.0];
    let rotation = camera_rotation(aim.yaw, aim.pitch, 0.0);
    let ray = [
        rotation[0][0] * ray_camera[0]
            + rotation[1][0] * ray_camera[1]
            + rotation[2][0] * ray_camera[2],
        rotation[0][1] * ray_camera[0]
            + rotation[1][1] * ray_camera[1]
            + rotation[2][1] * ray_camera[2],
        rotation[0][2] * ray_camera[0]
            + rotation[1][2] * ray_camera[1]
            + rotation[2][2] * ray_camera[2],
    ];
    if ray[2] >= 0.0 {
        return None;
    }
    let distance = (CMP_WALL_Z - aim.eye[2]) / ray[2];
    if distance <= 0.0 {
        return None;
    }
    let hit_x = aim.eye[0] + distance * ray[0];
    let hit_y = aim.eye[1] + distance * ray[1];
    let u = (hit_x - CMP_WALL_X0) / (CMP_WALL_X1 - CMP_WALL_X0) * CMP_WALL_REPEATS;
    let v = hit_y / CMP_WALL_TOP * CMP_WALL_REPEATS;
    ((0.0..=CMP_WALL_REPEATS).contains(&u) && (0.0..=CMP_WALL_TOP).contains(&v)).then_some([u, v])
}

/// The pixel whose ray hits the comparison wall's center (the
/// shadowed strand-flip witness's sample point).
fn comparison_wall_center_pixel(aim: Aim) -> Option<(u32, u32)> {
    let target = [CMP_WALL_REPEATS / 2.0, CMP_WALL_TOP / 2.0];
    let mut best: Option<(f32, (u32, u32))> = None;
    for y in 0..FRAME_SIZE.1 {
        for x in 0..FRAME_SIZE.0 {
            let Some(uv) = comparison_wall_uv(aim, (x, y)) else {
                continue;
            };
            let distance = (uv[0] - target[0]).hypot(uv[1] - target[1]);
            if best.is_none_or(|(best_distance, _)| distance < best_distance) {
                best = Some((distance, (x, y)));
            }
        }
    }
    best.filter(|(distance, _)| *distance < 1.0)
        .map(|(_, pixel)| pixel)
}

fn comparison_world(uv: [f32; 2]) -> [f32; 3] {
    [
        CMP_WALL_X0 + uv[0] / CMP_WALL_REPEATS * (CMP_WALL_X1 - CMP_WALL_X0),
        uv[1] / CMP_WALL_TOP * CMP_WALL_TOP,
        CMP_WALL_Z,
    ]
}

/// One design's four-pass run: attach, the census, the four legs
/// (plain, shadowed, wet, populated — each a captured frame at the
/// comparison pose with the family armed), the shadowed deep-pose
/// strand-flip witness, and the plain 12-pose sweep's timings.
struct DesignRun {
    name: &'static str,
    attach_ms: f64,
    census_samplers: u64,
    census_pools: u64,
    census_sets: u64,
    census_texture_bytes: u64,
    /// E3 (the separate-measurement duty): the attach-time
    /// descriptor-WRITE census — the count and payload bytes MEASURED
    /// at the device wrapper's single choke point, reported as its
    /// own row (descriptor COUNTS above cannot establish write-cost
    /// parity on their own).
    attach_writes: u64,
    attach_write_payload_bytes: u64,
    /// E3: the live per-material sampler table's entries and RETAINED
    /// bytes (the B-only live table storage; 0/0 under the landed
    /// design, where no table exists).
    table_entries: u64,
    table_bytes: u64,
    /// E3: the shadowed deep-pose strand metric — the best
    /// base-texel distance at the wall-center pixel (`None` when the
    /// pose yields no wall-center pixel; the fixture guarantees one).
    /// `Some(0)` is the LANDED design's stranded nearest (the sampled
    /// value IS a base texel); ≥ 8 is a served chain under B.
    deep_best: Option<u8>,
    leg_ms: Vec<(&'static str, f64)>,
    leg_pools: Vec<(&'static str, u64)>,
    leg_sets: Vec<(&'static str, u64)>,
    /// E3: the per-leg descriptor-write DELTAS — the writes each
    /// family's lazy arming emitted (leg, count, payload bytes),
    /// measured.
    leg_writes: Vec<(&'static str, u64, u64)>,
    captures: Vec<(&'static str, Vec<u8>)>,
    sweep_cpu_ms: Vec<f64>,
    /// E3: the GPU frame tails — the sweep frames' timestamp-derived
    /// render milliseconds (empty when the device reports no
    /// timestamps; the count is printed, never gated).
    sweep_gpu_ms: Vec<f64>,
}

fn run_comparison_design(policy: engine_renderer::ExperimentalScenePolicy) -> DesignRun {
    run_comparison_program(policy, comparison_program())
}

/// The four-pass runner over a GIVEN program (E3: the reordered
/// asset-table stability witness runs the same legs over the
/// swapped+remapped storage form — the runner is the shared
/// instrument, the program the variable).
fn run_comparison_program(
    policy: engine_renderer::ExperimentalScenePolicy,
    program: SceneProgram,
) -> DesignRun {
    let name = match policy {
        engine_renderer::ExperimentalScenePolicy::ImmutableFirstAsset => "immutable",
        engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers => "per-material",
    };
    let mut app = ShellApp::new(ShellConfig {
        title: "COOK comparison".into(),
        width: FRAME_SIZE.0,
        height: FRAME_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .expect("the renderer constructs");
    let attach_started = std::time::Instant::now();
    renderer
        .attach_program_experimental(program, policy)
        .expect("the comparison scene attaches");
    let attach_ms = attach_started.elapsed().as_secs_f64() * 1000.0;
    let census = renderer.allocations();
    let attach_writes = census.descriptor_writes;
    let attach_write_payload_bytes = census.descriptor_write_payload_bytes;
    let table_entries = census.per_material_sampler_entries;
    let table_bytes = census.per_material_sampler_table_bytes;
    let mut writes_so_far = attach_writes;
    let mut write_bytes_so_far = attach_write_payload_bytes;
    let _ = app.frame();

    // The four legs, each at the comparison pose: plain (the main
    // pass alone), shadowed (the shadow map + the shadowed lit
    // pipeline), wet (the planar reflection families), populated
    // (the skinned npc draw). Each leg's FIRST frame arms its family
    // (measured); the captured frame joins the cross-design diff.
    let bias = ShadowBias {
        constant: 0.0015,
        slope_scale: 0.002,
    };
    let npc = ProxyInstance {
        // E3: the npc sits CLOSE to the camera (the populated leg
        // alone draws it — every other leg runs population-free, so
        // nothing else sees it). At ~1.9 m the torso's face covers
        // ~50 px, putting the world swatch's texel grid at ~10 px per
        // texel — the MAGNIFIED regime, where the skinned family's
        // own-policy bilinear is discriminable from the landed
        // family's shared nearest at exact pixel resolution (the
        // pass-specific skinned oracle's requirement).
        transform: InstanceTransform {
            pos: [0.0, 0.0, 8.0],
            turn: 0,
            scale: 1.0,
        },
        tint: [0.9, 0.9, 0.9],
        alpha: 1.0,
        pose_index: 0,
    };
    let rest_blocks = [engine_animation::rest_pose_block()];
    let npcs = [npc];
    let mut run = DesignRun {
        name,
        attach_ms,
        census_samplers: census.samplers,
        census_pools: census.descriptor_pools,
        census_sets: census.descriptor_sets,
        census_texture_bytes: census.texture_bytes,
        attach_writes,
        attach_write_payload_bytes,
        table_entries,
        table_bytes,
        deep_best: None,
        leg_ms: Vec::new(),
        leg_pools: Vec::new(),
        leg_sets: Vec::new(),
        leg_writes: Vec::new(),
        captures: Vec::new(),
        sweep_cpu_ms: Vec::new(),
        sweep_gpu_ms: Vec::new(),
    };
    let mut submit_leg = |renderer: &mut Renderer,
                          app: &mut ShellApp,
                          leg: &'static str,
                          shadows: bool,
                          wet: bool,
                          population: bool,
                          run: &mut DesignRun| {
        let population = population.then_some(ProxyPopulation {
            npc: &npcs,
            npc_poses: &rest_blocks,
            npc_material: 1,
            vehicle: &[],
            vehicle_material: 1,
            rain: &[],
            rain_material: 2,
            instance_generation: 0,
            pose_generation: 0,
        });
        renderer.request_frame_capture().expect("capture requested");
        let started = std::time::Instant::now();
        let presented = renderer
            .submit_frame(FrameSubmission {
                camera: FrameCamera {
                    view_proj: aim_view_proj(comparison_aim()),
                    eye: comparison_aim().eye,
                },
                output: OutputTarget {
                    window_size: FRAME_SIZE,
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light: fixture_light(),
                    shadows: shadows.then_some(ShadowFrame {
                        bias,
                        bounds: SceneBounds {
                            min: [-CMP_GROUND_HALF, 0.0, -CMP_GROUND_HALF],
                            max: [CMP_GROUND_HALF, CMP_WALL_TOP, CMP_WALL_Z + 0.1],
                        },
                    }),
                    population_snapshot: None,
                    population,
                    sky: None,
                    post: false,
                    wet: wet.then_some(WetFrame { ripple: None }),
                }),
            })
            .expect("the leg frame presents")
            .presented;
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        assert!(presented);
        let _ = app.frame();
        let frame = renderer
            .take_frame_capture()
            .expect("the capture is read back")
            .expect("one capture per request");
        let census = renderer.allocations();
        run.leg_ms.push((leg, elapsed));
        run.leg_pools.push((leg, census.descriptor_pools));
        run.leg_sets.push((leg, census.descriptor_sets));
        run.leg_writes.push((
            leg,
            census.descriptor_writes - writes_so_far,
            census.descriptor_write_payload_bytes - write_bytes_so_far,
        ));
        writes_so_far = census.descriptor_writes;
        write_bytes_so_far = census.descriptor_write_payload_bytes;
        run.captures.push((leg, frame.bytes));
    };
    submit_leg(
        &mut renderer,
        &mut app,
        "plain",
        false,
        false,
        false,
        &mut run,
    );
    submit_leg(
        &mut renderer,
        &mut app,
        "shadowed",
        true,
        false,
        false,
        &mut run,
    );
    submit_leg(&mut renderer, &mut app, "wet", false, true, false, &mut run);
    submit_leg(
        &mut renderer,
        &mut app,
        "populated",
        false,
        false,
        true,
        &mut run,
    );

    // The shadowed deep-pose STRAND-FLIP witness: the shadowed lit
    // pipeline samples binding 0 through the per-material table under
    // the prototype — the world wall's deep sample must be FAR from
    // every base texel (the chain served), where the landed design's
    // families share the pool's NEAREST sampler (the G01 fixture's
    // law). The legacy arm's value is REPORTED (the same metric), not
    // asserted — its strand is the old failure this comparison
    // documents.
    let deep = aim_at([0.0, 1.7, DEEP_DISTANCE], [0.0, 1.5, CMP_WALL_Z]);
    renderer.request_frame_capture().expect("capture requested");
    renderer
        .submit_frame(FrameSubmission {
            camera: FrameCamera {
                view_proj: aim_view_proj(deep),
                eye: deep.eye,
            },
            output: OutputTarget {
                window_size: FRAME_SIZE,
            },
            layers: DynamicLayers::default(),
            scene: Some(SceneFrame {
                light: fixture_light(),
                shadows: Some(ShadowFrame {
                    bias,
                    bounds: SceneBounds {
                        min: [-CMP_GROUND_HALF, 0.0, -CMP_GROUND_HALF],
                        max: [CMP_GROUND_HALF, CMP_WALL_TOP, CMP_WALL_Z + 0.1],
                    },
                }),
                population_snapshot: None,
                population: None,
                sky: None,
                post: false,
                wet: None,
            }),
        })
        .expect("the deep shadowed frame presents");
    let _ = app.frame();
    let deep_frame = renderer
        .take_frame_capture()
        .expect("the deep capture is read back")
        .expect("one capture per request");
    let wall_base = world_swatch_base(WORLD_B_EXTENT.0, WORLD_B_EXTENT.1);
    if let Some(pixel) = comparison_wall_center_pixel(deep) {
        let sampled = deep_frame.pixel_rgba(pixel.0, pixel.1);
        let best = base_set_best_distance(
            &wall_base,
            sampled,
            comparison_world([CMP_WALL_REPEATS / 2.0, CMP_WALL_TOP / 2.0]),
            deep.eye,
        );
        run.deep_best = Some(best);
        if policy == engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers {
            assert!(
                best >= 8,
                "the SHADOWED pass must serve the chain under per-material selection \
                 (best base-texel distance {best}, sampled {sampled:?})"
            );
        }
        println!(
            "COOK: comparison {name} shadowed deep wall: sampled {sampled:?}, best \
             base-texel distance {best} (served ≥ 8 under the prototype)"
        );
    }

    // The plain 12-pose sweep (the timing series). E3: the sweep
    // collects the CPU submit wall time AND the GPU render
    // milliseconds per frame — the CPU+GPU frame tails measured
    // SEPARATELY (the GPU samples ride the FrameResult's
    // timestamp-derived field; a device without timestamps leaves
    // the series empty and the count reports zero, never gated).
    for aim in sweep_poses() {
        let started = std::time::Instant::now();
        let (_, result) = submit_frame_result_at(&mut renderer, &mut app, aim);
        run.sweep_cpu_ms
            .push(started.elapsed().as_secs_f64() * 1000.0);
        run.sweep_gpu_ms.extend(result.gpu_render_ms);
    }
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the {name} design's four-pass run is validation-clean"
    );
    run
}

/// The count of pixels differing (any channel ≥ 8) between two
/// captures, within a rectangular region.
fn region_diff_count(
    a: &[u8],
    b: &[u8],
    region: (std::ops::Range<u32>, std::ops::Range<u32>),
) -> usize {
    let mut count = 0;
    for y in region.1.clone() {
        for x in region.0.clone() {
            let index = ((y * FRAME_SIZE.0 + x) * 4) as usize;
            let differs =
                (0..4).any(|channel| a[index + channel].abs_diff(b[index + channel]) >= 8);
            count += usize::from(differs);
        }
    }
    count
}

/// COOK item 2 — the prototype vs the immutable design, compared on
/// DESCRIPTOR COUNTS, WRITES, MEMORY and TIMING across the main,
/// shadowed, reflection and skinned passes (each leg's first frame
/// arming its family), with the corrected-path sampling witnessed on
/// the shadowed pass (the strand flip) and the policy difference
/// made VISIBLE through the reflection and skinned passes (the
/// cross-design region diffs — the reflected wall's image in the wet
/// ground and the npc's textured body, both stranded under the
/// landed families' shared nearest sampler). The equivalence law:
/// the experimental entry under `ImmutableFirstAsset` IS the landed
/// `attach_program` (byte-equal plain captures).
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn per_material_sampler_prototype_vs_immutable_design() {
    let _guard = sdl_lock();
    let immutable =
        run_comparison_design(engine_renderer::ExperimentalScenePolicy::ImmutableFirstAsset);
    let per_material =
        run_comparison_design(engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers);

    // THE EQUIVALENCE LAW: the experimental entry's legacy arm IS
    // the landed attach — a third renderer attached through the plain
    // `attach_program` renders the plain leg BYTE-EQUAL to the
    // immutable run (the same T03 transaction, the same layout; the
    // per-material run's plain frame DIFFERS on the pixel-art wall —
    // its own nearest policy, the corrected-path witness's law).
    fn plain_capture_of(run: &DesignRun) -> &[u8] {
        run.captures
            .iter()
            .find(|(leg, _)| *leg == "plain")
            .map(|(_, bytes)| bytes.as_slice())
            .expect("the plain leg captured")
    }
    {
        let mut app = ShellApp::new(ShellConfig {
            title: "COOK equivalence".into(),
            width: FRAME_SIZE.0,
            height: FRAME_SIZE.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the offscreen shell opens");
        let mut renderer = Renderer::new(
            app.window(),
            RenderConfig {
                demo_scene: DemoScenePreference::Omitted,
                validation: ValidationPreference::On,
                replace_pipelines: true,
                ..Default::default()
            },
        )
        .expect("the renderer constructs");
        renderer
            .attach_program(comparison_program())
            .expect("the landed attach runs");
        let _ = app.frame();
        renderer.request_frame_capture().expect("capture requested");
        let presented = renderer
            .submit_frame(FrameSubmission {
                camera: FrameCamera {
                    view_proj: aim_view_proj(comparison_aim()),
                    eye: comparison_aim().eye,
                },
                output: OutputTarget {
                    window_size: FRAME_SIZE,
                },
                layers: DynamicLayers::default(),
                scene: Some(SceneFrame {
                    light: fixture_light(),
                    shadows: None,
                    population_snapshot: None,
                    population: None,
                    sky: None,
                    post: false,
                    wet: None,
                }),
            })
            .expect("the frame presents")
            .presented;
        assert!(presented);
        let _ = app.frame();
        let landed = renderer
            .take_frame_capture()
            .expect("the capture is read back")
            .expect("one capture per request");
        assert_eq!(
            landed.bytes,
            plain_capture_of(&immutable),
            "the experimental entry under ImmutableFirstAsset == the landed \
             attach_program (the plain leg byte-equal)"
        );
        assert_ne!(
            landed.bytes,
            plain_capture_of(&per_material),
            "the per-material plain frame DIFFERS on the pixel-art wall (its own \
             nearest policy — the corrected-path law)"
        );
        assert_eq!(renderer.stats().validation_errors, 0);
        println!(
            "COOK: equivalence — the experimental legacy arm renders byte-equal to \
             the landed attach; the per-material plain frame differs (the \
             pixel-art wall's own policy)"
        );
    }

    // THE FOUR-PASS COVERAGE WITNESSES: the policy difference is
    // VISIBLE through the shadowed, reflection and skinned passes
    // (each family's binding-0 sets follow the corner's table under
    // the prototype — the stranded-vs-served sampling differs in the
    // drawn output), while the main pass's plain captures are
    // byte-equal (the canonical world-first order's first asset IS a
    // world material — the landed design serves the same policy for
    // the wall... and the pixel-art wall's own policy differs, which
    // the close-pose straddle oracle in the corrected-path witness
    // pins exactly).
    for leg in ["shadowed", "wet", "populated"] {
        let legacy = immutable
            .captures
            .iter()
            .find(|(name, _)| *name == leg)
            .map(|(_, bytes)| bytes)
            .expect("the legacy leg captured");
        let prototype = per_material
            .captures
            .iter()
            .find(|(name, _)| *name == leg)
            .map(|(_, bytes)| bytes)
            .expect("the prototype leg captured");
        // The wall + the pixel-art wall occupy the middle band of the
        // frame at the comparison pose; the wet leg's difference lives
        // in the ground (the lower band — the reflected wall's image);
        // the populated leg's in the npc's region (a wide band around
        // the wall — the npc stands before it).
        let region = match leg {
            "wet" => (0..FRAME_SIZE.0, FRAME_SIZE.1 / 2..FRAME_SIZE.1),
            _ => (0..FRAME_SIZE.0, 0..FRAME_SIZE.1),
        };
        let diffs = region_diff_count(legacy, prototype, region);
        assert!(
            diffs > 20,
            "the {leg} pass must make the policy difference visible ({diffs} differing \
             pixels in its region — the prototype's per-material selection reaches \
             this family)"
        );
        println!(
            "COOK: comparison leg {leg}: {diffs} pixels differ between the designs \
             (the policy reaches this pass)"
        );
    }

    // THE COMPARISON TABLE (the charter's metrics, reported
    // SEPARATELY per design).
    for run in [&immutable, &per_material] {
        println!(
            "COOK: design {}: attach {:.2} ms; census samplers {}, descriptor pools \
             {}, sets {}, texture_bytes {}",
            run.name,
            run.attach_ms,
            run.census_samplers,
            run.census_pools,
            run.census_sets,
            run.census_texture_bytes
        );
        for ((leg, ms), (_, pools), (_, sets)) in run
            .leg_ms
            .iter()
            .zip(&run.leg_pools)
            .zip(&run.leg_sets)
            .map(|((a, b), c)| (a, b, c))
        {
            println!(
                "COOK: design {} leg {}: first frame {:.2} ms; pools {}, sets {}",
                run.name, leg, ms, pools, sets
            );
        }
        println!(
            "COOK: design {} plain sweep CPU ms p50/p99: {:.2}/{:.2}",
            run.name,
            percentile(&run.sweep_cpu_ms, 0.50),
            percentile(&run.sweep_cpu_ms, 0.99)
        );
    }
    // The descriptor-count law: both designs allocate the SAME
    // descriptor pools and sets at attach and per leg (the binding's
    // type/count/stages identical; only the immutable bake and the
    // writes' sampler payload differ — the structural write counts
    // are code-derived: the corner attach writes 3 descriptors per
    // material set either way, the prototype's binding-0 writes
    // carrying a sampler handle (8 B) each; the shadowed family 4
    // per material×slot; the reflection family 3; the skinned
    // families 4-6 — IDENTICAL counts, +8 B per binding-0 write
    // under the prototype).
    assert_eq!(
        immutable.census_pools, per_material.census_pools,
        "the attach-time descriptor POOL count is identical"
    );
    assert_eq!(
        immutable.census_sets, per_material.census_sets,
        "the attach-time descriptor SET count is identical"
    );
    for ((leg, legacy_pools), (_, prototype_pools)) in
        immutable.leg_pools.iter().zip(&per_material.leg_pools)
    {
        assert_eq!(
            legacy_pools, prototype_pools,
            "the {leg} leg's descriptor pool count is identical"
        );
    }
    assert_eq!(
        immutable.census_texture_bytes, per_material.census_texture_bytes,
        "the texture memory is identical (the same uploads)"
    );
    // The sampler-count law at the canonical order: both designs
    // create both policy samplers (world-first: the landed
    // first-asset policy IS trilinear; the prototype's per-material
    // table asks for both).
    assert_eq!(immutable.census_samplers, per_material.census_samplers);
    println!(
        "COOK: comparison complete — descriptor counts identical ({} pools / {} sets \
         at attach), the writes' sampler payload the sole structural delta",
        per_material.census_pools, per_material.census_sets
    );
}

// ---- the sampler-B validation battery (E3 — handoff-21814363 item 4) ----
//
// The owner's ruling this battery serves: B (PerMaterialSamplers) is
// the implementation DIRECTION, the production default stays
// ImmutableFirstAsset until a separate promotion sign-off, and the
// comparison's claims must be PROVEN per pass family — pass-specific
// expected sampling for the plain, shadowed, reflected and skinned
// passes, stable assignments across reordered asset tables, a real
// cooked reload, and the costs (descriptor writes, live table
// storage, attachment, CPU+GPU frame tails) measured SEPARATELY.
// The negative controls: the landed design's sibling families ARE
// the forced-nearest reference (their shared pool sampler strands
// every chain), and the nearest-only mutation probe (the RED commit)
// must fail every applicable test in this battery.

/// The E3 comparison fixture's npc: the torso box's local bounds
/// (npc_proxy_mesh's middle box — the face the populated leg's
/// camera sees) plus the instance position the runner places it at.
const NPC_INSTANCE_POS: [f32; 3] = [0.0, 0.0, 8.0];
const NPC_TORSO_HALF_X: f32 = 0.24;
const NPC_TORSO_Y0: f32 = 0.85;
const NPC_TORSO_Y1: f32 = 1.45;
const NPC_TORSO_HALF_Z: f32 = 0.14;

/// The camera ray through a pixel's center (the projection math
/// `comparison_wall_uv` carries, factored for the family selectors —
/// the same ndc/rotation construction every comparison uv uses).
fn comparison_camera_ray(aim: Aim, pixel: (u32, u32)) -> [f32; 3] {
    let ndc_x = 2.0 * (pixel.0 as f32 + 0.5) / FRAME_SIZE.0 as f32 - 1.0;
    let ndc_y = 1.0 - 2.0 * (pixel.1 as f32 + 0.5) / FRAME_SIZE.1 as f32;
    let ray_camera = [ndc_x * ASPECT / focal(), ndc_y / focal(), -1.0];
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

/// The uv of a pixel's center ray on the comparison PIXEL-ART wall
/// (the same wall-plane math as `comparison_wall_uv`, the pixel
/// wall's own span).
fn comparison_pixel_wall_uv(aim: Aim, pixel: (u32, u32)) -> Option<[f32; 2]> {
    let ray = comparison_camera_ray(aim, pixel);
    if ray[2] >= 0.0 {
        return None;
    }
    let distance = (CMP_WALL_Z - aim.eye[2]) / ray[2];
    if distance <= 0.0 {
        return None;
    }
    let hit_x = aim.eye[0] + distance * ray[0];
    let hit_y = aim.eye[1] + distance * ray[1];
    let u = (hit_x - CMP_PIXEL_X0) / (CMP_PIXEL_X1 - CMP_PIXEL_X0) * CMP_WALL_REPEATS;
    let v = hit_y / CMP_WALL_TOP * CMP_WALL_REPEATS;
    ((0.0..=CMP_WALL_REPEATS).contains(&u) && (0.0..=CMP_WALL_TOP).contains(&v)).then_some([u, v])
}

/// The world position a pixel-wall uv names (the lit oracle's
/// `pos` argument).
fn comparison_pixel_world(uv: [f32; 2]) -> [f32; 3] {
    [
        CMP_PIXEL_X0 + uv[0] / CMP_WALL_REPEATS * (CMP_PIXEL_X1 - CMP_PIXEL_X0),
        uv[1] / CMP_WALL_TOP * CMP_WALL_TOP,
        CMP_WALL_Z,
    ]
}

/// One captured frame's pixel (the raw-bytes form of
/// `CapturedFrame::pixel_rgba` — the DesignRun captures are raw).
fn frame_pixel(bytes: &[u8], pixel: (u32, u32)) -> [u8; 4] {
    let index = ((pixel.1 * FRAME_SIZE.0 + pixel.0) * 4) as usize;
    [
        bytes[index],
        bytes[index + 1],
        bytes[index + 2],
        bytes[index + 3],
    ]
}

/// Wraps a uv into [0, 1)² (the REPEAT address mode's domain — the
/// npc face's u spans the wrap seam, and the fixture's sampling
/// helpers modulo POSITIVE texel indices only).
fn wrap_uv(uv: [f32; 2]) -> [f32; 2] {
    [uv[0] - uv[0].floor(), uv[1] - uv[1].floor()]
}

/// The comparison pose's pixel-art-wall straddle pixel: a pixel whose
/// uv places its bilinear taps across a three-texel block boundary
/// with near-half weights and the nearest pick comfortably on the
/// right tap (fx ≥ 0.52 — the pick is deterministic against f32
/// rounding), the pair far apart on the actual bytes. The PLAIN
/// family's exact own-policy oracle samples this pixel.
fn select_pixel_wall_straddle_pixel(aim: Aim, base: &[u8]) -> Option<((u32, u32), [f32; 2], u8)> {
    struct Best {
        score: f64,
        pixel: (u32, u32),
        uv: [f32; 2],
        pair: u8,
    }
    let mut best: Option<Best> = None;
    for y in 12..FRAME_SIZE.1 - 12 {
        for x in 12..FRAME_SIZE.0 - 12 {
            let Some(uv) = comparison_pixel_wall_uv(aim, (x, y)) else {
                continue;
            };
            if uv[0] < 0.5
                || uv[0] > CMP_WALL_REPEATS - 0.5
                || uv[1] < 0.5
                || uv[1] > CMP_WALL_TOP - 0.5
            {
                continue;
            }
            let tx = uv[0] as f64 * PIXEL_C_EXTENT.0 as f64 - 0.5;
            let ty = uv[1] as f64 * PIXEL_C_EXTENT.1 as f64 - 0.5;
            let x0 = tx.floor() as i64;
            let fx = tx - x0 as f64;
            // The right tap starts a block (a color boundary); the
            // weights near half; both y taps inside one block row.
            if (x0 + 1) % 3 != 0
                || !(0.52..=0.68).contains(&fx)
                || ty.floor().rem_euclid(3.0) == 2.0
            {
                continue;
            }
            let left = texel_at(base, PIXEL_C_EXTENT, x0 as u32, ty.floor() as u32);
            let right = texel_at(base, PIXEL_C_EXTENT, x0 as u32 + 1, ty.floor() as u32);
            let pair = channel_distance(left, right);
            if pair < 40 {
                continue;
            }
            let score = (fx - 0.52).abs();
            if best.as_ref().is_none_or(|best| score < best.score) {
                best = Some(Best {
                    score,
                    pixel: (x, y),
                    uv,
                    pair,
                });
            }
        }
    }
    best.map(|best| (best.pixel, best.uv, best.pair))
}

/// The Schlick reflection blend the wet ground applies at a ground
/// point (ground_reflect.wgsl mirrored term-for-term:
/// b = 0.02 + 0.98·(1 − n·v)⁵, the ground's +Y normal, the eye from
/// the aim) — pure selection math, f64.
fn wet_schlick_blend(eye: [f32; 3], ground: [f32; 3]) -> f64 {
    let view = [
        eye[0] as f64 - ground[0] as f64,
        eye[1] as f64 - ground[1] as f64,
        eye[2] as f64 - ground[2] as f64,
    ];
    let length = (view[0] * view[0] + view[1] * view[1] + view[2] * view[2]).sqrt();
    let n_dot_v = if length > 0.0 {
        (view[1] / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let one_minus = 1.0 - n_dot_v;
    0.02 + 0.98 * one_minus * one_minus * one_minus * one_minus * one_minus
}

/// One wet-ground candidate: the screen pixel, the Schlick blend at
/// its ground point, and the reflected WALL uv its mirrored ray hits.
struct ReflectedPixel {
    pixel: (u32, u32),
    blend: f64,
    uv: [f32; 2],
    wall: [f32; 3],
}

/// The reflected wall hit behind a ground pixel: the camera ray to
/// the VISIBLE ground (in front of the wall), then the MIRRORED ray
/// (the eye mirrored across y = 0 — planar.rs's own mirror math)
/// extended to the wall plane, tested against the given wall's
/// x-span (the world wall's or the pixel wall's — both quads share
/// the plane, the top and the repeat count). `None` when the pixel
/// misses the ground, the ground is behind the wall, or the mirrored
/// ray misses that wall's quad.
fn reflected_wall_quad_hit(
    aim: Aim,
    pixel: (u32, u32),
    wall_x0: f32,
    wall_x1: f32,
) -> Option<ReflectedPixel> {
    let ray = comparison_camera_ray(aim, pixel);
    if ray[1] >= 0.0 {
        return None;
    }
    let ground_t = -aim.eye[1] / ray[1];
    if ground_t <= 0.0 {
        return None;
    }
    let ground = [
        aim.eye[0] + ground_t * ray[0],
        0.0,
        aim.eye[2] + ground_t * ray[2],
    ];
    if ground[0].abs() > CMP_GROUND_HALF || ground[2].abs() > CMP_GROUND_HALF {
        return None;
    }
    if ground[2] <= CMP_WALL_Z + 0.05 {
        return None;
    }
    let mirrored_eye = [aim.eye[0], -aim.eye[1], aim.eye[2]];
    let direction = [
        ground[0] - mirrored_eye[0],
        ground[1] - mirrored_eye[1],
        ground[2] - mirrored_eye[2],
    ];
    let wall_s = (CMP_WALL_Z - mirrored_eye[2]) / direction[2];
    if wall_s <= 1.0 {
        return None;
    }
    let wall = [
        mirrored_eye[0] + wall_s * direction[0],
        mirrored_eye[1] + wall_s * direction[1],
        CMP_WALL_Z,
    ];
    if wall[0] < wall_x0 || wall[0] > wall_x1 || wall[1] < 0.0 || wall[1] > CMP_WALL_TOP {
        return None;
    }
    let uv = [
        (wall[0] - wall_x0) / (wall_x1 - wall_x0) * CMP_WALL_REPEATS,
        wall[1] / CMP_WALL_TOP * CMP_WALL_REPEATS,
    ];
    Some(ReflectedPixel {
        pixel,
        blend: wet_schlick_blend(aim.eye, ground),
        uv,
        wall,
    })
}

/// The reflected hit on the WORLD wall (the straddle selector's
/// form).
fn reflected_wall_hit(aim: Aim, pixel: (u32, u32)) -> Option<ReflectedPixel> {
    reflected_wall_quad_hit(aim, pixel, CMP_WALL_X0, CMP_WALL_X1)
}

/// The reflected hit on the PIXEL wall instead (the wet family's
/// CONTROL: the pixel art's own policy IS nearest — the landed
/// family's shared nearest serves the identical sampling, so the
/// mirrored pixel wall must agree between the designs).
fn reflected_pixel_wall_hit(aim: Aim, pixel: (u32, u32)) -> Option<ReflectedPixel> {
    reflected_wall_quad_hit(aim, pixel, CMP_PIXEL_X0, CMP_PIXEL_X1)
}

/// The trilinear reference at an explicit LOD over a generated chain
/// (the margin machinery's model of what the B sampler serves at a
/// given minification: the two adjacent levels' bilinear values,
/// blended by the LOD fraction; magnification below 0 is level 0's
/// bilinear).
fn trilinear_at_lod(chain: &[MipLevel], uv: [f32; 2], lod: f64) -> [f32; 3] {
    let level_extent = |level: &MipLevel| (level.extent.width, level.extent.height);
    let level_bilinear = |level: &MipLevel| bilinear_texel(&level.texels, level_extent(level), uv);
    let lod = lod.max(0.0);
    let lower = lod.floor() as usize;
    let fraction = lod - lower as f64;
    let Some(low) = chain.get(lower) else {
        return level_bilinear(chain.last().expect("a non-empty chain"));
    };
    match chain.get(lower + 1) {
        Some(high) => {
            let low_value = level_bilinear(low);
            let high_value = level_bilinear(high);
            [
                low_value[0] + fraction as f32 * (high_value[0] - low_value[0]),
                low_value[1] + fraction as f32 * (high_value[1] - low_value[1]),
                low_value[2] + fraction as f32 * (high_value[2] - low_value[2]),
            ]
        }
        None => level_bilinear(low),
    }
}

/// The WET family's straddle pixel: a ground pixel whose reflected
/// world-wall uv discriminates the policies ROBUSTLY OVER THE LOD
/// SWEEP (the reflected image is minified — whatever level the GPU
/// blends under B, its value stays far from the landed family's
/// level-0 nearest pick, which the [0,0] LOD clamp of the nearest
/// policy pins to the base texel), weighted by the Schlick blend that
/// carries the reflection into the captured pixel. The expected wet
/// delta is `blend × margin`; the selection requires ≥ 16 (twice the
/// 8 gate the device witness asserts).
fn select_reflected_straddle_pixel(
    aim: Aim,
    base: &[u8],
    chain: &[MipLevel],
) -> Option<((u32, u32), f64, u8)> {
    let extent = (chain[0].extent.width, chain[0].extent.height);
    let mirrored_eye = [aim.eye[0], -aim.eye[1], aim.eye[2]];
    let mut best: Option<(f64, (u32, u32), f64, u8)> = None;
    for y in 8..FRAME_SIZE.1 - 8 {
        for x in 8..FRAME_SIZE.0 - 8 {
            let Some(found) = reflected_wall_hit(aim, (x, y)) else {
                continue;
            };
            if found.blend < 0.2 {
                continue;
            }
            let nearest = nearest_texel(base, extent, found.uv);
            let nearest_lit = lit_pixel(decode_rgb(nearest), found.wall, mirrored_eye);
            let mut worst = u8::MAX;
            for lod in [1.0, 1.5, 2.0, 2.5, 3.0] {
                let served = trilinear_at_lod(chain, found.uv, lod);
                let served_lit = lit_pixel(served, found.wall, mirrored_eye);
                worst = worst.min(channel_distance(served_lit, nearest_lit));
                if worst == 0 {
                    break;
                }
            }
            if worst < 16 {
                continue;
            }
            let expected = found.blend * worst as f64;
            if best
                .as_ref()
                .is_none_or(|(best_expected, _, _, _)| expected > *best_expected)
            {
                best = Some((expected, found.pixel, found.blend, worst));
            }
        }
    }
    best.map(|(_expected, pixel, blend, worst)| (pixel, blend, worst))
}

/// The npc torso's +Z face hit behind a pixel (the face the camera
/// sees — the box's front plane; the legs and head boxes sit behind
/// it, so an unobstructed hit is the face). The face's uv is the
/// mesh's own planar mapping (local position / 4 — npc_proxy_mesh's
/// `face` convention), WRAPPED into [0,1)² because the negative-u
/// half spans the REPEAT seam.
/// One npc torso-face hit: the screen pixel, its face uv (wrapped),
/// and the world position the lighting reference reads.
struct NpcFace {
    pixel: (u32, u32),
    uv: [f32; 2],
    world: [f32; 3],
}

fn npc_face_hit(aim: Aim, pixel: (u32, u32)) -> Option<NpcFace> {
    let ray = comparison_camera_ray(aim, pixel);
    if ray[2] >= 0.0 {
        return None;
    }
    let face_z = NPC_INSTANCE_POS[2] + NPC_TORSO_HALF_Z;
    let t = (face_z - aim.eye[2]) / ray[2];
    if t <= 0.0 {
        return None;
    }
    let hit_x = aim.eye[0] + t * ray[0];
    let hit_y = aim.eye[1] + t * ray[1];
    if !(NPC_INSTANCE_POS[0] - NPC_TORSO_HALF_X..=NPC_INSTANCE_POS[0] + NPC_TORSO_HALF_X)
        .contains(&hit_x)
    {
        return None;
    }
    if !(NPC_TORSO_Y0..=NPC_TORSO_Y1).contains(&hit_y) {
        return None;
    }
    let local_x = hit_x - NPC_INSTANCE_POS[0];
    Some(NpcFace {
        pixel,
        uv: wrap_uv([local_x / 4.0, hit_y / 4.0]),
        world: [hit_x, hit_y, face_z],
    })
}

/// The POPULATED family's straddle pixel: a torso-face pixel whose
/// uv straddles a swatch boundary with the nearest pick comfortably
/// deterministic (the fraction ≥ 0.52 on the straddled axis) and the
/// MAGNIFIED bilinear-vs-nearest margin ≥ 12 on the actual bytes (the
/// face at ~1.9 m is magnified — level 0's bilinear is B's served
/// value; the landed family's shared nearest clamps to the base
/// texel). Either axis may straddle (the checker mosaic boundaries
/// run both ways).
fn select_npc_face_straddle_pixel(aim: Aim, base: &[u8]) -> Option<((u32, u32), [f32; 2], u8)> {
    struct Best {
        score: f64,
        pixel: (u32, u32),
        uv: [f32; 2],
        margin: u8,
    }
    let mut best: Option<Best> = None;
    for y in 8..FRAME_SIZE.1 - 8 {
        for x in 8..FRAME_SIZE.0 - 8 {
            let Some(face) = npc_face_hit(aim, (x, y)) else {
                continue;
            };
            let NpcFace { pixel, uv, world } = face;
            if uv[0] < 0.05 || uv[0] > 0.95 || uv[1] < 0.05 || uv[1] > 0.95 {
                continue; // clear of the wrap seam the helpers modulo on
            }
            let blended = lit_pixel(bilinear_texel(base, WORLD_B_EXTENT, uv), world, aim.eye);
            let nearest = lit_pixel(
                decode_rgb(nearest_texel(base, WORLD_B_EXTENT, uv)),
                world,
                aim.eye,
            );
            let margin = channel_distance(blended, nearest);
            if margin < 12 {
                continue;
            }
            let tx = uv[0] as f64 * WORLD_B_EXTENT.0 as f64 - 0.5;
            let ty = uv[1] as f64 * WORLD_B_EXTENT.1 as f64 - 0.5;
            let straddled =
                ((0.52..=0.68).contains(&tx.fract())) || ((0.52..=0.68).contains(&ty.fract()));
            if !straddled {
                continue;
            }
            let score = -(margin as f64); // prefer the largest margin
            if best.as_ref().is_none_or(|best| score < best.score) {
                best = Some(Best {
                    score,
                    pixel,
                    uv,
                    margin,
                });
            }
        }
    }
    best.map(|best| (best.pixel, best.uv, best.margin))
}

/// The POPULATED family's CONTROL pixel: a torso-face pixel whose uv
/// sits within 0.05 texel of a texel center on BOTH axes — the
/// magnified bilinear equals the nearest pick there (the designs'
/// captures must agree).
fn select_npc_face_safe_pixel(aim: Aim) -> Option<((u32, u32), [f32; 2])> {
    struct Best {
        score: f64,
        pixel: (u32, u32),
        uv: [f32; 2],
    }
    let mut best: Option<Best> = None;
    for y in 8..FRAME_SIZE.1 - 8 {
        for x in 8..FRAME_SIZE.0 - 8 {
            let Some(face) = npc_face_hit(aim, (x, y)) else {
                continue;
            };
            let NpcFace { pixel, uv, .. } = face;
            if uv[0] < 0.05 || uv[0] > 0.95 || uv[1] < 0.05 || uv[1] > 0.95 {
                continue;
            }
            let tx = uv[0] as f64 * WORLD_B_EXTENT.0 as f64;
            let ty = uv[1] as f64 * WORLD_B_EXTENT.1 as f64;
            let fx = (tx - 0.5).fract().abs(); // distance from the texel center
            let fy = (ty - 0.5).fract().abs();
            if fx > 0.05 || fy > 0.05 {
                continue;
            }
            let score = fx + fy;
            if best.as_ref().is_none_or(|best| score < best.score) {
                best = Some(Best { score, pixel, uv });
            }
        }
    }
    best.map(|best| (best.pixel, best.uv))
}

/// E3 — the four pass families' pass-specific expected sampling under
/// B, each family witnessed at a COMPUTED pixel with the landed
/// design's own expectation carried as the negative arm or control:
///
/// - PLAIN (magnified): the pixel-art wall's straddle pixel samples
///   its OWN nearest policy EXACTLY under B (the lit oracle, ±2),
///   while the landed design blends it (the first asset's trilinear)
///   — and wherever the policies COINCIDE (the whole world-wall half
///   of the plain leg) the two designs agree byte-for-byte.
/// - SHADOWED (deep, chain-clamped): B serves the chain (the best
///   base-texel distance ≥ 8 — the runner's own assert), and the
///   landed family's shared nearest STRANDS it (the sampled value IS
///   a base texel — the negative arm asserted here).
/// - REFLECTED (wet, minified): the mirrored world-wall image
///   discriminates (B's trilinear far from the landed level-0
///   nearest, carried through the Schlick blend — ≥ 8 at the
///   captured pixel), while the mirrored PIXEL wall — whose own
///   policy IS nearest under both designs — agrees (the control).
/// - POPULATED (skinned, magnified): the npc torso's face straddles
///   discriminate (B's filtered sampling vs the landed family's
///   shared nearest — ≥ 8), and the structural control: a
///   texel-interior neighborhood renders FLAT under the landed
///   nearest while B's blend VARIES across it (the exact proxy
///   shading is deliberately not pinned — the flat-vs-varying pair
///   is the sampling witness).
///
/// The costs are measured SEPARATELY (attachment wall time, the
/// descriptor-write census at attach and per leg, the live sampler
/// table's entries and bytes, the CPU and GPU frame-tail
/// percentiles) — each its own row, never conflated, with the
/// write-count laws asserted identical between the designs (the
/// binding's type, count and stages are identical; the delta is the
/// sampler field's VALUE, which no byte counter can see).
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn sampler_b_pass_specific_expected_sampling_per_family() {
    let _guard = sdl_lock();
    let immutable =
        run_comparison_design(engine_renderer::ExperimentalScenePolicy::ImmutableFirstAsset);
    let per_material =
        run_comparison_design(engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers);

    fn leg_bytes<'a>(run: &'a DesignRun, name: &str) -> &'a [u8] {
        run.captures
            .iter()
            .find(|(leg_name, _)| *leg_name == name)
            .map(|(_, bytes)| bytes.as_slice())
            .unwrap_or_else(|| panic!("the {name} leg captured"))
    }
    let aim = comparison_aim();
    let world_b = fixture_asset(TextureRole::WorldMaterial, WORLD_B_EXTENT);
    let world_b_chain = generate_mip_chain(
        ColorSemantics::Srgb,
        ffi_extent(WORLD_B_EXTENT),
        &world_b.bytes,
    )
    .expect("the world-B swatch generates");
    let pixel_c = fixture_asset(TextureRole::PixelArt, PIXEL_C_EXTENT);

    // ---- PLAIN: the pixel-art wall's own-policy exact oracle ----
    {
        let (pixel, uv, pair) = select_pixel_wall_straddle_pixel(aim, &pixel_c.bytes)
            .expect("the comparison pose supplies a pixel-wall straddle pixel");
        let sampled = frame_pixel(leg_bytes(&per_material, "plain"), pixel);
        let expected = lit_pixel(
            decode_rgb(nearest_texel(&pixel_c.bytes, PIXEL_C_EXTENT, uv)),
            comparison_pixel_world(uv),
            aim.eye,
        );
        assert!(
            channel_distance(sampled, expected) <= 2,
            "PLAIN under B: the pixel-art wall must sample its OWN nearest policy exactly \
             (pixel {pixel:?} uv {uv:?}: sampled {sampled:?}, expected {expected:?})"
        );
        let landed = frame_pixel(leg_bytes(&immutable, "plain"), pixel);
        assert!(
            channel_distance(sampled, landed) >= 8,
            "PLAIN under the landed design: the first asset's trilinear policy BLENDS the \
             pixel art (straddle pair distance {pair}: sampled-B {sampled:?} vs \
             landed {landed:?})"
        );
        // The coincide control: the plain leg's world-wall half —
        // where B's own policy and the landed first-asset policy are
        // the SAME trilinear — renders identically.
        let left_diffs = region_diff_count(
            leg_bytes(&immutable, "plain"),
            leg_bytes(&per_material, "plain"),
            (0..FRAME_SIZE.0 / 2, 0..FRAME_SIZE.1),
        );
        assert_eq!(
            left_diffs, 0,
            "PLAIN: wherever the policies coincide (the world wall + the ground) the \
             designs must agree exactly"
        );
        println!(
            "E3: PLAIN — the pixel-art straddle {pixel:?} serves its own nearest under B \
             ({sampled:?}, pair {pair}); the landed design blends it; the world-wall \
             half agrees byte-for-byte"
        );
    }

    // ---- SHADOWED: the deep chain-served / stranded pair ----
    {
        let served = per_material
            .deep_best
            .expect("the deep wall-center pixel exists");
        let stranded = immutable
            .deep_best
            .expect("the deep wall-center pixel exists");
        assert!(
            served >= 8,
            "SHADOWED under B: the family follows the per-material table — the chain \
             serves (best base-texel distance {served})"
        );
        assert!(
            stranded <= 2,
            "SHADOWED under the landed design: the sibling family's shared NEAREST strands \
             the chain (the sampled value IS a base texel — best distance {stranded})"
        );
        println!(
            "E3: SHADOWED — the deep wall serves the chain under B (best {served}) and \
             strands under the landed design (best {stranded})"
        );
    }

    // ---- REFLECTED: the wet ground's mirrored wall ----
    {
        let (pixel, blend, worst) =
            select_reflected_straddle_pixel(aim, &world_b.bytes, &world_b_chain)
                .expect("the wet ground supplies a reflected world-wall straddle pixel");
        let reflected_b = frame_pixel(leg_bytes(&per_material, "wet"), pixel);
        let reflected_landed = frame_pixel(leg_bytes(&immutable, "wet"), pixel);
        assert!(
            channel_distance(reflected_b, reflected_landed) >= 8,
            "REFLECTED under B: the mirrored world wall samples its own trilinear (the \
             landed family's shared nearest strands the base texel — pixel {pixel:?}, \
             Schlick {blend:.2}, robust margin {worst}: B {reflected_b:?} vs landed \
             {reflected_landed:?})"
        );
        // The control: the mirrored PIXEL wall — nearest under both
        // designs (the pixel art's own policy IS the landed family's
        // shared nearest).
        let mut control = None;
        'control_scan: for y in 8..FRAME_SIZE.1 - 8 {
            for x in 8..FRAME_SIZE.0 - 8 {
                if let Some(found) =
                    reflected_pixel_wall_hit(aim, (x, y)).filter(|found| found.blend >= 0.2)
                {
                    control = Some(found.pixel);
                    break 'control_scan;
                }
            }
        }
        let control = control.expect("the wet ground supplies a reflected pixel-wall pixel");
        let control_b = frame_pixel(leg_bytes(&per_material, "wet"), control);
        let control_landed = frame_pixel(leg_bytes(&immutable, "wet"), control);
        assert!(
            channel_distance(control_b, control_landed) <= 4,
            "REFLECTED control: the mirrored pixel wall's own policy is nearest under BOTH \
             designs (pixel {control:?}: B {control_b:?} vs landed {control_landed:?})"
        );
        println!(
            "E3: REFLECTED — the mirrored world wall discriminates at {pixel:?} (Schlick \
             {blend:.2} × robust margin {worst}); the mirrored pixel wall agrees at \
             {control:?}"
        );
    }

    // ---- POPULATED: the skinned npc's textured face ----
    {
        let (pixel, uv, margin) = select_npc_face_straddle_pixel(aim, &world_b.bytes)
            .expect("the npc torso's face supplies a straddle pixel");
        let face_b = frame_pixel(leg_bytes(&per_material, "populated"), pixel);
        let face_landed = frame_pixel(leg_bytes(&immutable, "populated"), pixel);
        assert!(
            channel_distance(face_b, face_landed) >= 8,
            "POPULATED under B: the skinned family follows the per-material table (the \
             npc's world-B face samples bilinear; the landed family's shared nearest \
             strands — pixel {pixel:?} uv {uv:?} margin {margin}: B {face_b:?} vs \
             landed {face_landed:?})"
        );
        let (control, control_uv) = select_npc_face_safe_pixel(aim)
            .expect("the npc torso's face supplies a texel-center control pixel");
        // THE STRUCTURAL CONTROL (the sampling law, shading-model-free):
        // a 3×3 neighborhood around a texel-interior face pixel stays
        // inside ONE nearest cell — the LANDED family's shared nearest
        // renders it FLAT (the same texel nine times), while B's
        // filtered sampling VARIES across it (the blend follows the
        // uv). The exact per-pixel value is deliberately NOT pinned
        // here: the proxy skinned shader's own shading terms are not
        // this battery's oracle to model — the FLAT-vs-VARYING pair
        // is the pass-specific sampling witness.
        let mut landed_values = Vec::new();
        let mut b_values = Vec::new();
        for dy in -2_i32..=2 {
            for dx in -2_i32..=2 {
                let pixel = (
                    (control.0 as i32 + dx) as u32,
                    (control.1 as i32 + dy) as u32,
                );
                if npc_face_hit(aim, pixel).is_none() {
                    continue;
                }
                landed_values.push(frame_pixel(leg_bytes(&immutable, "populated"), pixel));
                b_values.push(frame_pixel(leg_bytes(&per_material, "populated"), pixel));
            }
        }
        assert!(
            landed_values.len() >= 5,
            "the control neighborhood stays on the npc's face ({} of 9 pixels)",
            landed_values.len()
        );
        let spread = |values: &[[u8; 4]]| {
            let mut spread = [0_u8; 4];
            for channel in 0..4 {
                let min = values.iter().map(|value| value[channel]).min().unwrap();
                let max = values.iter().map(|value| value[channel]).max().unwrap();
                spread[channel] = max.abs_diff(min);
            }
            spread
        };
        let landed_spread = spread(&landed_values);
        let b_spread = spread(&b_values);
        assert!(
            landed_spread.iter().all(|&delta| delta <= 2),
            "POPULATED control: the landed family's shared NEAREST renders the \
             texel-interior neighborhood FLAT (spread {landed_spread:?} over {} pixels)",
            landed_values.len()
        );
        assert!(
            b_spread.iter().any(|&delta| delta >= 4),
            "POPULATED control: B's filtered sampling VARIES across the same \
             neighborhood (spread {b_spread:?}) while the landed design is flat"
        );
        println!(
            "E3: POPULATED — the npc's face discriminates at {pixel:?} (margin {margin}); \
             the landed design renders the texel-interior neighborhood at {control:?} \
             (uv {control_uv:?}) FLAT {landed_spread:?} while B varies {b_spread:?}"
        );
    }

    // ---- THE SEPARATE MEASUREMENTS (each its own row) ----
    for run in [&immutable, &per_material] {
        println!(
            "E3: design {} — ATTACHMENT COST: {:.2} ms",
            run.name, run.attach_ms
        );
        println!(
            "E3: design {} — DESCRIPTOR WRITES at attach: {} writes, {} payload bytes",
            run.name, run.attach_writes, run.attach_write_payload_bytes
        );
        for (leg_name, writes, payload) in &run.leg_writes {
            println!(
                "E3: design {} — DESCRIPTOR WRITES at the {leg_name} leg's arming: \
                 {writes} writes, {payload} payload bytes",
                run.name
            );
        }
        println!(
            "E3: design {} — LIVE TABLE STORAGE: {} entries, {} bytes",
            run.name, run.table_entries, run.table_bytes
        );
        println!(
            "E3: design {} — CPU FRAME TAILS: p50 {:.2} ms / p99 {:.2} ms / max {:.2} ms",
            run.name,
            percentile(&run.sweep_cpu_ms, 0.50),
            percentile(&run.sweep_cpu_ms, 0.99),
            run.sweep_cpu_ms.iter().copied().fold(0.0, f64::max)
        );
        if run.sweep_gpu_ms.is_empty() {
            println!(
                "E3: design {} — GPU FRAME TAILS: no timestamp samples on this device \
                 (reported, never gated)",
                run.name
            );
        } else {
            println!(
                "E3: design {} — GPU FRAME TAILS: p50 {:.2} ms / p99 {:.2} ms / max \
                 {:.2} ms over {} samples",
                run.name,
                percentile(&run.sweep_gpu_ms, 0.50),
                percentile(&run.sweep_gpu_ms, 0.99),
                run.sweep_gpu_ms.iter().copied().fold(0.0, f64::max),
                run.sweep_gpu_ms.len()
            );
        }
    }
    // The measured write laws: the binding's type, count and stages
    // are IDENTICAL between the designs — the writes and their
    // payload bytes are too (the image-info struct carries the
    // sampler field either way; the delta is the field's VALUE, a
    // per-draw resolution cost that only the attachment and frame
    // rows above can speak to).
    assert_eq!(
        immutable.attach_writes, per_material.attach_writes,
        "the attach-time descriptor-write COUNT is identical between the designs"
    );
    assert_eq!(
        immutable.attach_write_payload_bytes, per_material.attach_write_payload_bytes,
        "the attach-time descriptor-write PAYLOAD is identical between the designs"
    );
    for ((leg_a, writes_a, payload_a), (leg_b, writes_b, payload_b)) in
        immutable.leg_writes.iter().zip(&per_material.leg_writes)
    {
        assert_eq!(leg_a, leg_b, "the legs pair by name");
        assert_eq!(
            writes_a, writes_b,
            "the {leg_a} leg's arming writes the same descriptor-write count"
        );
        assert_eq!(
            payload_a, payload_b,
            "the {leg_a} leg's arming writes the same descriptor-write payload"
        );
    }
    // The live-table law: the landed design retains NO table; B's
    // table carries one sampler handle per material.
    assert_eq!(
        (immutable.table_entries, immutable.table_bytes),
        (0, 0),
        "the landed design retains no per-material sampler table"
    );
    assert_eq!(
        (per_material.table_entries, per_material.table_bytes),
        (3, 24),
        "B's live table carries one 8-byte sampler handle per material (3 materials)"
    );
    println!(
        "E3: the separate measurements complete — writes identical ({} at attach), \
         the table B-only ({} entries / {} bytes), attachment {:.2} vs {:.2} ms",
        per_material.attach_writes,
        per_material.table_entries,
        per_material.table_bytes,
        immutable.attach_ms,
        per_material.attach_ms
    );
}

/// E3 — the per-material assignments are STABLE across reordered
/// asset tables: the SAME comparison content with the asset table
/// swapped (pixel art stored first) and every material's texture
/// reference remapped so each material KEEPS ITS TEXTURE renders
/// BYTE-IDENTICAL captures through ALL FOUR pass families under B
/// (the assignment is by MATERIAL — the texture's own plan — never
/// by storage position), with the census laws (both policy samplers,
/// the 3-entry live table, the same pools/sets/uploads/writes)
/// identical across the forms and the deep strand law holding under
/// both. Under the landed design this swap changes every wall's
/// filtering (the first-asset law — the G01 fixture's order-B
/// witness); under B the storage order is invisible.
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn per_material_assignments_are_stable_across_reordered_asset_tables() {
    let _guard = sdl_lock();
    // The swapped+remapped comparison program: the SAME three assets,
    // the pixel art stored FIRST, every material's texture index
    // remapped (the ground keeps world A, the wall world B, the
    // pixel wall the pixel art — the SWAPPED_MATERIAL_TEXTURES law).
    fn swapped_comparison_program() -> SceneProgram {
        let mut program = comparison_program();
        program.textures = fixture_assets(true);
        for (material, texture) in program.materials.iter_mut().zip(SWAPPED_MATERIAL_TEXTURES) {
            material.texture = texture;
        }
        program
    }
    let canonical = run_comparison_program(
        engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers,
        comparison_program(),
    );
    let swapped = run_comparison_program(
        engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers,
        swapped_comparison_program(),
    );

    // THE STABILITY LAW: every pass family's capture is byte-identical
    // across the storage forms.
    for (leg_name, canonical_bytes) in &canonical.captures {
        let swapped_bytes = swapped
            .captures
            .iter()
            .find(|(name, _)| name == leg_name)
            .map(|(_, bytes)| bytes.as_slice())
            .unwrap_or_else(|| panic!("the swapped form's {leg_name} leg captured"));
        assert_eq!(
            canonical_bytes, swapped_bytes,
            "the {leg_name} pass must render byte-identically across the reordered \
             asset table (the per-material assignment is storage-order-invisible)"
        );
        println!(
            "E3: stability — the {leg_name} leg's capture is byte-identical across the \
             storage forms ({} B)",
            canonical_bytes.len()
        );
    }

    // The census laws: the same uploads, the same pools and sets, the
    // same writes, both policy samplers, the same 3-entry live table.
    assert_eq!(
        canonical.census_texture_bytes, swapped.census_texture_bytes,
        "the same asset set uploads the same bytes under both storage orders"
    );
    assert_eq!(
        canonical.census_pools, swapped.census_pools,
        "the descriptor pool count is storage-order-invariant"
    );
    assert_eq!(
        canonical.census_sets, swapped.census_sets,
        "the descriptor set count is storage-order-invariant"
    );
    assert_eq!(
        canonical.attach_writes, swapped.attach_writes,
        "the attach-time descriptor writes are storage-order-invariant"
    );
    for ((leg_a, writes_a, payload_a), (leg_b, writes_b, payload_b)) in
        canonical.leg_writes.iter().zip(&swapped.leg_writes)
    {
        assert_eq!(leg_a, leg_b, "the legs pair by name");
        assert_eq!(
            (writes_a, payload_a),
            (writes_b, payload_b),
            "the {leg_a} leg's arming writes are storage-order-invariant"
        );
    }
    assert_eq!(
        canonical.census_samplers, swapped.census_samplers,
        "both storage orders create the same sampler census under B"
    );
    assert_eq!(
        canonical.census_samplers, 3,
        "the mixed scene creates both policy samplers beside the atlas one (the \
         assignment serves each material's OWN plan)"
    );
    assert_eq!(
        (canonical.table_entries, canonical.table_bytes),
        (swapped.table_entries, swapped.table_bytes),
        "the live sampler table is storage-order-invariant"
    );
    assert_eq!(
        (canonical.table_entries, canonical.table_bytes),
        (3, 24),
        "B's live table carries one 8-byte sampler handle per material"
    );
    // The deep strand law holds under BOTH forms (the world wall's
    // chain serves through the per-material table either way).
    assert!(
        canonical.deep_best.unwrap_or(0) >= 8 && swapped.deep_best.unwrap_or(0) >= 8,
        "the deep shadowed strand law holds under both storage forms (canonical \
         {:?}, swapped {:?})",
        canonical.deep_best,
        swapped.deep_best
    );
    println!(
        "E3: stability complete — all four pass families byte-identical across the \
         reordered asset table; census identical; the deep strand law holds under \
         both forms"
    );
}

/// E3 — a REAL COOKED RELOAD under B: the authoring half cooks the
/// fixture's three swatches to real files (artifact + manifest under
/// the runner's temp dir — never project data) and DROPS the sources;
/// the runtime half loads the artifacts from disk, attaches through
/// the EXPERIMENTAL per-material entry, and draws the own-policy
/// oracles from the LOADED bytes (the world walls' bilinear close
/// poses, the pixel art's nearest straddle, the deep poses' 1×1 chain
/// levels); then EVERYTHING drops and a SECOND, FRESH load from the
/// same disk files (the reload) renders BYTE-IDENTICAL captures —
/// the per-material selection survives the cook round trip and the
/// reload identically.
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn cooked_artifacts_reload_under_per_material_samplers() {
    let _guard = sdl_lock();
    // ---- THE AUTHORING HALF (the sources die at the block's end) ----
    let cooked_files: Vec<(std::path::PathBuf, [u8; 32])> = {
        let sources = [
            fixture_asset(TextureRole::WorldMaterial, WORLD_A_EXTENT),
            fixture_asset(TextureRole::WorldMaterial, WORLD_B_EXTENT),
            fixture_asset(TextureRole::PixelArt, PIXEL_C_EXTENT),
        ];
        let dir = std::env::temp_dir();
        sources
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let identity = engine_renderer::cook::SourceIdentity {
                    name: format!("E3 reload swatch {index}"),
                    license: "generated — no acquired content (the fixture's \
                              own swatch class)"
                        .into(),
                    source_sha256: engine_core::sha256::digest(&source.bytes),
                };
                let cooked = engine_renderer::cook::cook_asset(source, &identity).expect("cooks");
                let artifact_path = dir.join(format!("e3-reload-{index}.bin"));
                let manifest_path = dir.join(format!("e3-reload-{index}.manifest"));
                engine_renderer::cook::write_cooked_artifact(&artifact_path, &cooked)
                    .expect("the artifact writes");
                engine_renderer::cook::write_cooked_manifest(&manifest_path, &cooked)
                    .expect("the manifest writes");
                let digest = engine_renderer::cook::manifest_artifact_digest(&cooked.manifest)
                    .expect("the manifest's digest row parses");
                println!(
                    "E3: authored swatch {index} ({}×{}): {} B artifact on disk",
                    source.extent.width,
                    source.extent.height,
                    cooked.artifact.len()
                );
                (artifact_path, digest)
            })
            .collect()
    };

    // ---- TWO RUNS, each from a FRESH disk load (the second is the
    // RELOAD); the sources are gone — only the files remain ----
    let mut run_captures: Vec<Vec<Vec<u8>>> = Vec::new();
    for run_index in 0..2 {
        let mut loaded_assets = Vec::new();
        let mut loaded_chains: Vec<Vec<MipLevel>> = Vec::new();
        for (path, expected) in &cooked_files {
            let loaded = engine_renderer::cook::load_cooked_artifact(path, Some(*expected))
                .expect("the cooked artifact loads through the bounded validation");
            loaded_chains.push(loaded.asset.cooked.clone().unwrap_or_default());
            loaded_assets.push(loaded.asset);
        }
        let mut app = ShellApp::new(ShellConfig {
            title: "E3 cooked reload".into(),
            width: FRAME_SIZE.0,
            height: FRAME_SIZE.1,
            target_fps: 60,
            driver: DriverPreference::Real,
        })
        .expect("the offscreen shell opens");
        let mut renderer = Renderer::new(
            app.window(),
            RenderConfig {
                demo_scene: DemoScenePreference::Omitted,
                validation: ValidationPreference::On,
                replace_pipelines: true,
                ..Default::default()
            },
        )
        .expect("the renderer constructs");
        attach_mixed(
            &mut renderer,
            fixture_program_remapped(&loaded_assets, &[0, 1, 2]),
            true,
        )
        .expect("the cooked scene attaches under B");
        let census = renderer.allocations();
        assert_eq!(
            census.samplers, 3,
            "run {run_index}: the cooked mixed scene creates both policy samplers \
             beside the atlas one"
        );
        assert_eq!(
            (
                census.per_material_sampler_entries,
                census.per_material_sampler_table_bytes
            ),
            (3, 24),
            "run {run_index}: B's live table carries one sampler handle per material"
        );
        let _ = app.frame();

        // The own-policy oracles, sourced from the LOADED bytes.
        for (wall, asset) in loaded_assets.iter().enumerate() {
            let extent = (asset.extent.width, asset.extent.height);
            let aim = aim_at([wall_center(wall), 0.0, 0.8], [wall_center(wall), 0.0, 0.0]);
            let frame = submit_frame_at(&mut renderer, &mut app, aim);
            let (pixel, expected) = if asset.role == TextureRole::PixelArt {
                let (pixel, uv) = select_policy_straddle_pixel(aim, wall, extent, &asset.bytes)
                    .unwrap_or_else(|| panic!("run {run_index}: wall {wall} has no straddle"));
                (
                    pixel,
                    lit_pixel(
                        decode_rgb(nearest_texel(&asset.bytes, extent, uv)),
                        uv_world(uv, wall),
                        aim.eye,
                    ),
                )
            } else {
                let (pixel, uv) = select_safe_pixel(aim, wall, extent)
                    .unwrap_or_else(|| panic!("run {run_index}: wall {wall} has no safe pixel"));
                (
                    pixel,
                    lit_pixel(
                        bilinear_texel(&asset.bytes, extent, uv),
                        uv_world(uv, wall),
                        aim.eye,
                    ),
                )
            };
            let sampled = frame.pixel_rgba(pixel.0, pixel.1);
            assert!(
                channel_distance(sampled, expected) <= 2,
                "run {run_index} close wall {wall}: the LOADED wall's own-policy \
                 oracle (sampled {sampled:?}, expected {expected:?})"
            );
        }
        // The deep poses: every world wall's LOADED chain serves.
        let deep = aim_at([0.0, 0.0, DEEP_DISTANCE], [0.0, 0.0, 0.0]);
        let frame = submit_frame_at(&mut renderer, &mut app, deep);
        for (wall, asset) in loaded_assets.iter().enumerate() {
            if asset.role != TextureRole::WorldMaterial {
                continue;
            }
            let Some(pixel) = wall_center_pixel(deep, wall) else {
                continue;
            };
            let sampled = frame.pixel_rgba(pixel.0, pixel.1);
            let deep_texel = loaded_chains[wall]
                .last()
                .expect("a chain-bearing loaded asset")
                .texels
                .as_chunks::<4>()
                .0[0];
            let expected = lit_pixel(
                decode_rgb(deep_texel),
                uv_world([UV_REPEATS / 2.0, UV_REPEATS / 2.0], wall),
                deep.eye,
            );
            assert!(
                channel_distance(sampled, expected) <= 2,
                "run {run_index} deep wall {wall}: the LOADED chain's 1×1 level \
                 serves under B (sampled {sampled:?}, expected {expected:?})"
            );
        }
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "run {run_index} is validation-clean"
        );
        // The deep + mid-sweep captures join the cross-run comparison.
        let mut captures = vec![frame.bytes.clone()];
        let mid = sweep_poses()[4];
        captures.push(submit_frame_at(&mut renderer, &mut app, mid).bytes.clone());
        run_captures.push(captures);
        println!(
            "E3: run {run_index} — the cooked scene attaches under B, the own-policy \
             oracles green, {} B captures",
            run_captures[run_index][0].len()
        );
        // The renderer, the loaded assets and the chains all DROP here;
        // the next iteration re-loads from the disk files alone.
    }

    // THE RELOAD LAW: the second run's captures are byte-identical.
    assert_eq!(
        run_captures[0], run_captures[1],
        "the reload's captures must be byte-identical to the first load's (the \
         cooked round trip + the per-material selection are reload-stable)"
    );
    println!(
        "E3: the cooked reload complete — two fresh loads from the same disk \
         files render byte-identical captures under B"
    );
}

// ---- the pure battery (device-free, runs on every platform) ----

/// The odd-extent floor-rule chains: the levels the planner promises
/// (`1 + ilog2(max axis)`), the extents following Vulkan's
/// `max(1, base >> k)` — the odd tail dropped, never replicated.
#[test]
fn the_swatch_chains_carry_odd_extent_floor_rule_levels() {
    let world_a = fixture_asset(TextureRole::WorldMaterial, WORLD_A_EXTENT);
    let chain = generate_mip_chain(
        ColorSemantics::Srgb,
        ffi_extent(WORLD_A_EXTENT),
        &world_a.bytes,
    )
    .expect("65×65 generates");
    let extents: Vec<(u32, u32)> = chain
        .iter()
        .map(|level| (level.extent.width, level.extent.height))
        .collect();
    assert_eq!(
        extents,
        vec![(65, 65), (32, 32), (16, 16), (8, 8), (4, 4), (2, 2), (1, 1)]
    );
    assert_eq!(
        plan_texture_upload(TextureRole::WorldMaterial, WORLD_A_EXTENT).mip_levels,
        chain.len() as u32
    );
    let world_b = fixture_asset(TextureRole::WorldMaterial, WORLD_B_EXTENT);
    let chain_b = generate_mip_chain(
        ColorSemantics::Srgb,
        ffi_extent(WORLD_B_EXTENT),
        &world_b.bytes,
    )
    .expect("45×27 generates");
    let extents_b: Vec<(u32, u32)> = chain_b
        .iter()
        .map(|level| (level.extent.width, level.extent.height))
        .collect();
    assert_eq!(
        extents_b,
        vec![(45, 27), (22, 13), (11, 6), (5, 3), (2, 1), (1, 1)]
    );
    let pixel_c = fixture_asset(TextureRole::PixelArt, PIXEL_C_EXTENT);
    assert_eq!(
        plan_texture_upload(TextureRole::PixelArt, PIXEL_C_EXTENT).mip_levels,
        1,
        "the pixel-art role plans a single level"
    );
    assert_eq!(pixel_c.bytes.len(), 33 * 33 * 4);
}

/// The discriminator the rendered fixture relies on: under the
/// fixture's light, the chain's deepest 1×1 texel is FAR from every
/// base-level texel — which is what makes a chain-served deep sample
/// distinguishable from a stranded one at the same pose.
#[test]
fn the_deep_level_is_distinguishable_from_every_base_texel() {
    for extent in [WORLD_A_EXTENT, WORLD_B_EXTENT] {
        let asset = fixture_asset(TextureRole::WorldMaterial, extent);
        let chain = generate_mip_chain(ColorSemantics::Srgb, ffi_extent(extent), &asset.bytes)
            .expect("the swatch generates");
        let deep = chain
            .last()
            .expect("the 1×1 level")
            .texels
            .as_chunks::<4>()
            .0[0];
        let deep_lit = lit_pixel(
            decode_rgb(deep),
            uv_world([UV_REPEATS / 2.0, UV_REPEATS / 2.0], 1),
            [0.0, 0.0, DEEP_DISTANCE],
        );
        let mut best = u8::MAX;
        for texel in asset.bytes.as_chunks::<4>().0 {
            let lit = lit_pixel(
                decode_rgb(texel_of(texel)),
                uv_world([UV_REPEATS / 2.0, UV_REPEATS / 2.0], 1),
                [0.0, 0.0, DEEP_DISTANCE],
            );
            best = best.min(channel_distance(deep_lit, lit));
        }
        assert!(
            best >= 8,
            "the deep blend must stay far from every {extent:?} base texel (best {best})"
        );
    }
}

/// The base levels carry rich distinct color sets (the mosaic is not
/// degenerate — sampling errors are visible per level).
#[test]
fn the_base_levels_carry_rich_distinct_color_sets() {
    for (role, extent) in [
        (TextureRole::WorldMaterial, WORLD_A_EXTENT),
        (TextureRole::WorldMaterial, WORLD_B_EXTENT),
        (TextureRole::PixelArt, PIXEL_C_EXTENT),
    ] {
        let asset = fixture_asset(role, extent);
        let distinct = count_distinct(
            &asset
                .bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(texel_of)
                .collect::<Vec<_>>(),
        );
        assert!(
            distinct >= 16,
            "the {extent:?} base must carry rich distinct colors (got {distinct})"
        );
    }
}

/// Both orders admit the same fixture content: the same asset set
/// (only the ORDER differs), the same admission, the same residency
/// — and their FIRST-ASSET plans differ exactly in the policy the
/// corner attach derives the shared sampler from (the residual the
/// two orders exercise).
#[test]
fn both_orders_admit_the_same_fixture_content() {
    let order_a = fixture_assets(false);
    let order_b = fixture_assets(true);
    let mut set_a = order_a.clone();
    let mut set_b = order_b.clone();
    set_a.sort_by_key(|asset| asset.bytes.clone());
    set_b.sort_by_key(|asset| asset.bytes.clone());
    assert_eq!(set_a, set_b, "the two orders carry the same assets");
    let admitted_a = fixture_program(&order_a).admit().expect("order A admits");
    let admitted_b = fixture_program(&order_b).admit().expect("order B admits");
    assert_eq!(
        admitted_a.resident_device_bytes(),
        admitted_b.resident_device_bytes()
    );
    let first_plan =
        |order: &[TextureAsset]| plan_texture_upload(order[0].role, extent_of(&order[0])).filtering;
    assert_eq!(
        first_plan(&order_a),
        AssetSamplerPolicy::Trilinear,
        "order A's first asset asks for the trilinear sampler"
    );
    assert_eq!(
        first_plan(&order_b),
        AssetSamplerPolicy::Nearest,
        "order B's first asset asks for the nearest sampler"
    );
}

/// The remapped storage forms admit the SAME wall materials: both
/// programs admit, carry the same residency, and every wall's
/// material resolves to the SAME texture bytes under the identity
/// and the swapped+remapped references (the remap law the
/// corrected-path witness renders).
#[test]
fn the_swapped_storage_programs_admit_identical_wall_materials() {
    let canonical = fixture_program_remapped(&fixture_assets(false), &[0, 1, 2]);
    let swapped = fixture_program_remapped(&fixture_assets(true), &SWAPPED_MATERIAL_TEXTURES);
    let admitted_a = canonical.admit().expect("the canonical form admits");
    let admitted_b = swapped.admit().expect("the swapped+remapped form admits");
    assert_eq!(
        admitted_a.resident_device_bytes(),
        admitted_b.resident_device_bytes(),
        "the same asset set carries the same residency under both storage forms"
    );
    for wall in 0..3 {
        let bytes_a = &canonical.textures[canonical.materials[wall].texture as usize].bytes;
        let bytes_b = &swapped.textures[swapped.materials[wall].texture as usize].bytes;
        assert_eq!(
            bytes_a, bytes_b,
            "wall {wall} keeps its material under the swapped+remapped storage"
        );
        assert_eq!(
            canonical.textures[canonical.materials[wall].texture as usize].role,
            swapped.textures[swapped.materials[wall].texture as usize].role,
            "wall {wall} keeps its material's ROLE under the swap"
        );
    }
}

/// The pixel-art straddle pairs DISCRIMINATE the policies: every
/// block-boundary pair the straddle selector can pick (channel
/// distance ≥ 40, near-half weights) has its LIT bilinear blend far
/// (≥ 8/255) from the nearest policy's texel — the close-pose
/// oracle's teeth on the actual generated bytes.
#[test]
fn the_pixel_art_straddle_pairs_discriminate_the_policies() {
    let base = pixel_art_base(PIXEL_C_EXTENT.0);
    let eye = [wall_center(2), 0.0, 0.8];
    let mut pairs = 0;
    for y in 0..PIXEL_C_EXTENT.1 {
        // Both y taps inside one block row (the selector's own rule).
        if y % 3 == 2 {
            continue;
        }
        for x in 0..PIXEL_C_EXTENT.0 - 1 {
            if (x + 1) % 3 != 0 {
                continue;
            }
            let left = texel_at(&base, PIXEL_C_EXTENT, x, y);
            let right = texel_at(&base, PIXEL_C_EXTENT, x + 1, y);
            if channel_distance(left, right) < 40 {
                continue;
            }
            pairs += 1;
            // The 0.45/0.55 horizontal blend the straddle pixel's
            // bilinear taps produce (both rows the same block row —
            // two colors only), against the NEAREST policy's pick.
            let l = decode_rgb(left);
            let r = decode_rgb(right);
            let blend = [
                0.45 * l[0] + 0.55 * r[0],
                0.45 * l[1] + 0.55 * r[1],
                0.45 * l[2] + 0.55 * r[2],
            ];
            let pos = uv_world([0.5, 0.5], 2);
            let blended = lit_pixel(blend, pos, eye);
            let nearest = lit_pixel(r, pos, eye);
            assert!(
                channel_distance(blended, nearest) >= 8,
                "the straddle pair at ({x},{y}) must discriminate the policies \
                 (blend {blended:?} vs nearest {nearest:?})"
            );
        }
    }
    assert!(
        pairs >= 8,
        "the swatch must supply straddle pairs (got {pairs})"
    );
}

/// The one-shop program admits device-free (five materials — the
/// generalized admission's any-count contract) and its cook artifact
/// is exactly the sum of the bases plus the generated chains, and
/// the residency estimate matches the floor-rule arithmetic.
#[test]
fn the_one_shop_program_admits_and_its_cook_artifact_is_exact() {
    let shop = shop_program();
    let admitted = shop.admit().expect("the shop admits");
    assert_eq!(admitted.materials.len(), 5);
    let mut expected: u64 = 0;
    for asset in &shop.textures {
        let plan = plan_texture_upload(asset.role, extent_of(asset));
        expected += asset.bytes.len() as u64;
        if plan.mip_levels > 1 {
            let chain =
                generate_mip_chain(plan.semantics, ffi_extent(extent_of(asset)), &asset.bytes)
                    .expect("the shop swatch generates");
            expected += chain[1..]
                .iter()
                .map(|level| level.texels.len() as u64)
                .sum::<u64>();
        }
    }
    assert_eq!(cook_artifact_bytes(&shop), expected);
    let mut resident = 0_u64;
    for asset in &shop.textures {
        let plan = plan_texture_upload(asset.role, extent_of(asset));
        for level in 0..plan.mip_levels {
            let width = (asset.extent.width >> level).max(1);
            let height = (asset.extent.height >> level).max(1);
            resident += u64::from(width) * u64::from(height) * 4;
        }
    }
    resident += shop.mesh.vertices.len() as u64 * 32;
    resident += shop.materials.len() as u64 * 16;
    assert_eq!(admitted.resident_device_bytes(), resident);
}

/// E3 — the pass-family straddle selectors supply DISCRIMINATING
/// pixels on the actual generated bytes (the device witnesses'
/// teeth, verified device-free): the comparison pose's pixel-wall
/// straddle discriminates the policies through the lit reference
/// (≥ 8); the wet ground's reflected world-wall straddle exists with
/// the Schlick-weighted robust margin ≥ 16 (twice the device gate),
/// with the reflected pixel-wall control available; the npc torso's
/// magnified face supplies both a straddle (≥ 12) and a texel-center
/// control. The selectors are PURE — the same functions the device
/// witnesses call — so this battery pins that their scans FIND
/// candidates on this fixture deterministically.
#[test]
fn the_pass_family_straddle_selectors_supply_discriminating_pixels() {
    let aim = comparison_aim();
    let pixel_c = fixture_asset(TextureRole::PixelArt, PIXEL_C_EXTENT);
    let world_b = fixture_asset(TextureRole::WorldMaterial, WORLD_B_EXTENT);
    let world_b_chain = generate_mip_chain(
        ColorSemantics::Srgb,
        ffi_extent(WORLD_B_EXTENT),
        &world_b.bytes,
    )
    .expect("the world-B swatch generates");

    // (a) The PLAIN family's pixel-wall straddle: the blend the
    // landed first-asset trilinear would serve is far from the
    // nearest pick B serves (the lit margin at the straddle uv).
    let (pixel, uv, _pair) = select_pixel_wall_straddle_pixel(aim, &pixel_c.bytes)
        .expect("the comparison pose supplies a pixel-wall straddle pixel");
    let blended = lit_pixel(
        bilinear_texel(&pixel_c.bytes, PIXEL_C_EXTENT, uv),
        comparison_pixel_world(uv),
        aim.eye,
    );
    let nearest = lit_pixel(
        decode_rgb(nearest_texel(&pixel_c.bytes, PIXEL_C_EXTENT, uv)),
        comparison_pixel_world(uv),
        aim.eye,
    );
    assert!(
        channel_distance(blended, nearest) >= 8,
        "the pixel-wall straddle at {pixel:?} uv {uv:?} must discriminate the \
         policies (blend {blended:?} vs nearest {nearest:?})"
    );

    // (b) The WET family's reflected straddle: the Schlick-weighted
    // robust margin (already floored at 16 inside the selector) plus
    // the control's existence.
    let (_pixel, blend, worst) =
        select_reflected_straddle_pixel(aim, &world_b.bytes, &world_b_chain)
            .expect("the wet ground supplies a reflected world-wall straddle pixel");
    assert!(
        blend * worst as f64 >= 16.0,
        "the reflected straddle's expected wet delta must clear twice the device \
         gate (Schlick {blend:.2} × robust margin {worst})"
    );
    let mut control = None;
    'control_scan: for y in 8..FRAME_SIZE.1 - 8 {
        for x in 8..FRAME_SIZE.0 - 8 {
            if let Some(found) =
                reflected_pixel_wall_hit(aim, (x, y)).filter(|found| found.blend >= 0.2)
            {
                control = Some(found);
                break 'control_scan;
            }
        }
    }
    assert!(
        control.is_some(),
        "the wet ground supplies a reflected pixel-wall control pixel"
    );

    // (c) The POPULATED family's npc face: the straddle (floored at
    // 12 inside the selector) and the texel-interior control anchor
    // both exist, and the control's 5×5 neighborhood stays inside
    // ONE nearest cell (the landed family's flatness premise) while
    // spanning enough uv for B's blend to vary.
    let (straddle_pixel, straddle_uv, margin) = select_npc_face_straddle_pixel(aim, &world_b.bytes)
        .expect("the npc torso's face supplies a straddle pixel");
    assert!(
        margin >= 12,
        "the npc face straddle at {straddle_pixel:?} uv {straddle_uv:?} must clear \
         1.5× the device gate (margin {margin})"
    );
    let (control_pixel, control_uv) = select_npc_face_safe_pixel(aim)
        .expect("the npc torso's face supplies a texel-center control pixel");
    let mut cell = None;
    let mut uv_span = 0.0_f64;
    for dy in -2_i32..=2 {
        for dx in -2_i32..=2 {
            let pixel = (
                (control_pixel.0 as i32 + dx) as u32,
                (control_pixel.1 as i32 + dy) as u32,
            );
            let Some(face) = npc_face_hit(aim, pixel) else {
                continue;
            };
            let uv = face.uv;
            let texel_x = (uv[0] * WORLD_B_EXTENT.0 as f32).floor();
            let texel_y = (uv[1] * WORLD_B_EXTENT.1 as f32).floor();
            match cell {
                None => cell = Some((texel_x, texel_y)),
                Some((cx, cy)) => assert!(
                    (cx, cy) == (texel_x, texel_y),
                    "the control neighborhood at {control_pixel:?} must stay inside ONE \
                     nearest cell (hit {pixel:?} at texel ({texel_x}, {texel_y}) vs \
                     ({cx}, {cy}))"
                ),
            }
            uv_span = uv_span
                .max((uv[0] - control_uv[0]).abs() as f64)
                .max((uv[1] - control_uv[1]).abs() as f64);
        }
    }
    assert!(
        uv_span * WORLD_B_EXTENT.0 as f64 >= 0.2,
        "the control neighborhood spans enough texel distance for B's blend to vary \
         (span {uv_span:.4} uv)"
    );
    println!(
        "E3: the family selectors verified device-free — plain pair, reflected \
         Schlick {blend:.2} × margin {worst}, npc straddle margin {margin} + the \
         one-cell control neighborhood"
    );
}
