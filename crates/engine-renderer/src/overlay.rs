//! Screen-space rectangles and bitmap text, batched in painter's order.

use crate::glyph_atlas::{GlyphAtlas, GlyphQuad, push_glyph_quads};
use engine_animation::pod::{Pod, Zeroable};
use std::mem::{align_of, offset_of, size_of};

/// Overlay pipeline ABI. Solid triangles sample the sampler's white border.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct OverlayVertex {
    pub pos: [f32; 2],
    pub col: [f32; 4],
    pub uv: [f32; 2],
}

// (depelim E-2) The former `bytemuck::{Pod, Zeroable}` derives are
// hand-written impls against engine-animation's in-tree pod module
// (ruling DE-1) — the per-type SAFETY comments carry the contract.
// SAFETY: OverlayVertex is inhabited; all-zero bits are a 0.0
// position, an RGBA 0.0 color, and 0.0 UVs — a valid vertex (every
// field f32).
#[allow(unsafe_code)]
unsafe impl Zeroable for OverlayVertex {}
const _: () = assert!(size_of::<OverlayVertex>() == 32 && align_of::<OverlayVertex>() == 4);
const _: () = assert!(offset_of!(OverlayVertex, pos) == 0);
const _: () = assert!(offset_of!(OverlayVertex, col) == 8);
const _: () = assert!(offset_of!(OverlayVertex, uv) == 24);
// SAFETY: OverlayVertex is #[repr(C)] (no invalid repr); all three
// fields are f32 arrays — Pod primitives in dense arrays
// (all-fields-Pod); the asserts above pin the layout dense (32
// bytes, every field at a 4-lane offset), so there is no padding in
// the middle or on the end, and every bit pattern is a valid
// instance (all-f32 lanes; NaN payloads included).
#[allow(unsafe_code)]
unsafe impl Pod for OverlayVertex {}

/// Original 24-byte vertex used by the CPU rasterization benchmark.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SolidVertex {
    pub pos: [f32; 2],
    pub col: [f32; 4],
}

impl From<SolidVertex> for OverlayVertex {
    fn from(v: SolidVertex) -> Self {
        Self {
            pos: v.pos,
            col: v.col,
            uv: [-1.0; 2],
        }
    }
}

/// Retained scratch for one text producer. The renderer uploads this same
/// font once and reuses the quad vector on every diagnostic frame.
#[derive(Default)]
pub struct AtlasText {
    atlas: GlyphAtlas,
    quads: Vec<GlyphQuad>,
}

impl AtlasText {
    pub(crate) fn atlas(&self) -> &GlyphAtlas {
        &self.atlas
    }

    pub fn build_overlay_vertices_into(
        &mut self,
        vertices: &mut Vec<OverlayVertex>,
        text: &str,
        extent: (u32, u32),
        color: [f32; 4],
    ) {
        // RENDER-19: the placement routes through the ONE shared
        // definition (the legacy form's own) — never re-stated.
        let (origin, scale) = full_line_placement();
        vertices.clear();
        self.push_text_px(vertices, extent, origin, scale, text, color);
    }

    pub fn push_text_px(
        &mut self,
        vertices: &mut Vec<OverlayVertex>,
        extent: (u32, u32),
        origin: [f32; 2],
        scale: f32,
        text: &str,
        color: [f32; 4],
    ) {
        self.quads.clear();
        push_glyph_quads(&mut self.quads, origin, scale, text, color, &self.atlas);
        vertices.reserve(self.quads.len() * 6);
        for quad in &self.quads {
            let Some([x0, y0, x1, y1]) = ndc_bounds(extent, quad.dst_px) else {
                continue;
            };
            let [u0, v0, u1, v1] = quad.uv;
            let corner = |pos, uv| OverlayVertex {
                pos,
                uv,
                col: quad.color,
            };
            let tl = corner([x0, y0], [u0, v0]);
            let tr = corner([x1, y0], [u1, v0]);
            let br = corner([x1, y1], [u1, v1]);
            let bl = corner([x0, y1], [u0, v1]);
            vertices.extend_from_slice(&[tl, tr, br, tl, br, bl]);
        }
    }
}

/// Pixels per glyph axis (the embedded font is 8×8), scaled 2×.
const SCALE: f32 = 2.0;
/// Maximum glyphs buffered (guard for the persistently mapped vertex
/// buffer; ~6 KB of text). pub(crate): the atlas quad emitter in
/// glyph_atlas.rs enforces the SAME cap — the legacy and atlas forms
/// must refuse identically.
pub(crate) const MAX_GLYPHS: usize = 6_000;
/// Maximum total overlay capacity. Each frame slot grows independently
/// on demand up to its share of this budget.
pub fn overlay_capacity_vertices() -> u32 {
    600_000
}

/// The full-line overlay text placement (RENDER-19: ONE definition —
/// the atlas-backed builder above and the legacy builder below both
/// route their placement through here, so the two forms can never
/// place text differently): text begins at the top-left, one
/// 4-pixel padding row down, at the standard glyph scale.
fn full_line_placement() -> ([f32; 2], f32) {
    ([0.0, 4.0], SCALE)
}

/// Builds overlay vertices for `text` (newlines advance rows) in NDC for
/// the given swapchain extent. Glyph pixels come from the embedded
/// `BASIC_LEGACY` table (bit 0 of each row byte is the leftmost pixel).
pub fn build_overlay_vertices(
    text: &str,
    extent: (u32, u32),
    color: [f32; 4],
) -> Vec<OverlayVertex> {
    let mut vertices = Vec::new();
    build_overlay_vertices_into(&mut vertices, text, extent, color);
    vertices
}

/// The caller-held scratch form (the F-05 measured candidate): clears
/// and refills the caller's buffer — the capacity retained from the
/// first frames is reused every frame (no per-frame allocation or
/// growth); the vertex content is identical to the allocating form.
pub fn build_overlay_vertices_into(
    vertices: &mut Vec<OverlayVertex>,
    text: &str,
    extent: (u32, u32),
    color: [f32; 4],
) {
    // RENDER-19: the placement routes through the ONE shared
    // definition (the atlas form's own) — never re-stated.
    let (origin, scale) = full_line_placement();
    vertices.clear();
    push_text_px(vertices, extent, origin, scale, text, color);
}

/// Appends a solid RGBA rectangle, specified in pixels from the top left.
pub fn push_rect_px(
    vertices: &mut Vec<OverlayVertex>,
    extent: (u32, u32),
    rect: [f32; 4],
    color: [f32; 4],
) {
    let [x, y, width, height] = rect;
    if width > 0.0 && height > 0.0 && color.iter().all(|value| value.is_finite()) {
        append_quad(vertices, extent, [x, y, x + width, y + height], color);
    }
}

#[inline]
fn append_quad<V: From<SolidVertex>>(
    vertices: &mut Vec<V>,
    extent: (u32, u32),
    bounds: [f32; 4],
    color: [f32; 4],
) {
    let Some([x0, y0, x1, y1]) = ndc_bounds(extent, bounds) else {
        return;
    };
    for pos in [[x0, y0], [x1, y0], [x1, y1], [x0, y0], [x1, y1], [x0, y1]] {
        vertices.push(SolidVertex { pos, col: color }.into());
    }
}

#[inline]
fn ndc_bounds(extent: (u32, u32), bounds: [f32; 4]) -> Option<[f32; 4]> {
    let [left, top, right, bottom] = bounds;
    let (width, height) = (extent.0.max(1) as f32, extent.1.max(1) as f32);
    let x0 = left / width * 2.0 - 1.0;
    let x1 = right / width * 2.0 - 1.0;
    let y0 = 1.0 - top / height * 2.0;
    let y1 = 1.0 - bottom / height * 2.0;
    let ndc = [x0, y0, x1, y1];
    ndc.into_iter().all(f32::is_finite).then_some(ndc)
}

/// Builds the original per-set-pixel geometry with its original stride for
/// the section D comparison. Both variants retain their buffers between runs.
pub fn build_legacy_overlay_into(
    vertices: &mut Vec<SolidVertex>,
    text: &str,
    extent: (u32, u32),
    color: [f32; 4],
) {
    vertices.clear();
    push_legacy_text(vertices, extent, [0.0, 4.0], SCALE, text, color);
}

/// Appends bitmap text at a pixel-space origin, with each font texel
/// covering `scale` pixels on each axis. Newlines return to that origin.
pub fn push_text_px(
    vertices: &mut Vec<OverlayVertex>,
    extent: (u32, u32),
    origin: [f32; 2],
    scale: f32,
    text: &str,
    color: [f32; 4],
) {
    push_legacy_text(vertices, extent, origin, scale, text, color);
}

fn push_legacy_text<V: From<SolidVertex>>(
    vertices: &mut Vec<V>,
    extent: (u32, u32),
    origin: [f32; 2],
    scale: f32,
    text: &str,
    color: [f32; 4],
) {
    if !(scale > 0.0 && scale.is_finite() && origin.iter().chain(&color).all(|v| v.is_finite())) {
        return;
    }
    let [mut glyph_x, mut glyph_y] = origin;
    let mut glyph_count = 0usize;
    for ch in text.chars() {
        if ch == '\n' {
            glyph_x = origin[0];
            glyph_y += 10.0 * scale;
            continue;
        }
        let ascii = if ch.is_ascii() { ch as u8 } else { b'?' };
        let glyph = crate::font_basic_legacy::BASIC_LEGACY[ascii as usize];
        for (row, row_bits) in glyph.iter().enumerate() {
            for bit in 0..8 {
                if row_bits & (1 << bit) != 0 {
                    let x = glyph_x + bit as f32 * scale;
                    let y = glyph_y + row as f32 * scale;
                    append_quad(vertices, extent, [x, y, x + scale, y + scale], color);
                }
            }
        }
        glyph_x += 9.0 * scale;
        glyph_count += 1;
        if glyph_count >= MAX_GLYPHS {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positioned_rectangles_and_text_share_resized_pixel_coordinates() {
        let color = [0.25, 0.5, 0.75, 1.0];
        let mut overflow = Vec::new();
        push_rect_px(&mut overflow, (1, 1), [f32::MAX, 0.0, f32::MAX, 1.0], color);
        push_text_px(
            &mut overflow,
            (1, 1),
            [f32::MAX, f32::MAX],
            f32::MAX,
            "X",
            color,
        );
        assert!(overflow.is_empty());
        for (width, height) in [(1280, 720), (641, 479)] {
            let extent = (width, height);
            let (x, y) = (width as f32 / 2.0, height as f32 / 2.0);
            let mut vertices = Vec::new();
            push_rect_px(&mut vertices, extent, [x, y, 8.0, 4.0], color);
            assert_eq!(vertices.len(), 6);
            assert_eq!(vertices[0].pos, [0.0, 0.0]);
            let [right, bottom] = vertices[2].pos;
            assert!((right * x - 8.0).abs() < 0.0001);
            assert!((bottom * y + 4.0).abs() < 0.0001);
            push_text_px(&mut vertices, extent, [x, y], 1.0, "A\nA", color);
            assert_eq!(vertices.len(), 6 + 2 * 28 * 6);
            let [x0, y0] = vertices[6].pos;
            let [x1, y1] = vertices[6 + 28 * 6].pos;
            assert_eq!(x0, x1);
            assert!(((y0 - y1) * y - 10.0).abs() < 0.0001);
            assert!(vertices.iter().all(|v| v.col == color));
        }
    }

    #[test]
    fn known_glyph_produces_expected_quads() {
        // 'A' in the embedded BASIC_LEGACY table (captured from
        // font8x8 0.3.1): rows
        // 0x0C, 0x1E, 0x33, 0x33, 0x3F, 0x33, 0x33, 0x00 → bit counts
        // 2+4+4+4+6+4+4 = 28 set pixels.
        assert_eq!(
            crate::font_basic_legacy::BASIC_LEGACY[b'A' as usize],
            [0x0C, 0x1E, 0x33, 0x33, 0x3F, 0x33, 0x33, 0x00],
            "the 'A' glyph rows must match the font8x8 0.3.1 capture bytes"
        );
        let verts = build_overlay_vertices("A", (800, 600), [1.0; 4]);
        assert_eq!(verts.len(), 28 * 6, "six vertices per set pixel");
        // All positions inside NDC.
        for v in &verts {
            assert!(v.pos[0] >= -1.0 && v.pos[0] <= 1.0);
            assert!(v.pos[1] >= -1.0 && v.pos[1] <= 1.0);
        }
    }

    #[test]
    fn newline_advances_rows_and_cap_holds() {
        let two_lines = build_overlay_vertices("A\nA", (800, 600), [1.0; 4]);
        assert_eq!(two_lines.len(), 2 * 28 * 6);
        let capped = build_overlay_vertices(&"A".repeat(10_000), (800, 600), [1.0; 4]);
        assert_eq!(capped.len(), MAX_GLYPHS * 28 * 6, "glyph cap enforced");
    }

    /// RENDER-19: the two full-line builders — the atlas-backed form
    /// the renderer's overlay path uses and the legacy reference
    /// form — place text through ONE shared placement, so identical
    /// input must derive identical placement facts from both forms'
    /// vertices: the first line's top edge, the newline row advance
    /// (the shared scale), and each form's own origin-column pin
    /// (the atlas emits glyph boxes from the origin; the legacy
    /// emits the font's set pixels — 'A' in the embedded table (the
    /// font8x8 0.3.1 capture) has its leftmost set pixel at bit 0
    /// of row 2). The geometry itself differs by design (one quad
    /// per glyph vs one quad per set pixel); the PLACEMENT must not.
    #[test]
    fn the_full_line_builders_share_one_placement() {
        let extent = (1280, 720);
        let color = [1.0; 4];
        let mut atlas = AtlasText::default();
        let mut atlas_vertices = Vec::new();
        atlas.build_overlay_vertices_into(&mut atlas_vertices, "A\nA", extent, color);
        let mut legacy_vertices = Vec::new();
        build_overlay_vertices_into(&mut legacy_vertices, "A\nA", extent, color);
        assert!(!atlas_vertices.is_empty() && !legacy_vertices.is_empty());

        let px = |x: f32| (x + 1.0) * extent.0 as f32 / 2.0;
        let py = |y: f32| (1.0 - y) * extent.1 as f32 / 2.0;
        let line_top = |verts: &[OverlayVertex], above: f32| {
            verts
                .iter()
                .map(|v| py(v.pos[1]))
                .filter(|&p| p > above)
                .fold(f32::INFINITY, f32::min)
        };
        let min_x = |verts: &[OverlayVertex]| {
            verts
                .iter()
                .map(|v| px(v.pos[0]))
                .fold(f32::INFINITY, f32::min)
        };

        // The first line's top edge: identical through both forms, at
        // the placement origin (one 4-px padding row down).
        let first_atlas = line_top(&atlas_vertices, f32::NEG_INFINITY);
        let first_legacy = line_top(&legacy_vertices, f32::NEG_INFINITY);
        assert!(
            (first_atlas - first_legacy).abs() < 1e-3,
            "the first line's top edge must place identically through both forms"
        );
        assert!((first_atlas - 4.0).abs() < 1e-3);
        // The newline row advance: identical through both forms — the
        // 10-px line height at the shared scale. The second line's
        // top edge sits past one glyph's height (16 px) but under the
        // row advance (20 px), so the 18.5 threshold selects it in
        // both forms.
        let second_atlas = line_top(&atlas_vertices, first_atlas + 18.5);
        let second_legacy = line_top(&legacy_vertices, first_legacy + 18.5);
        assert!(
            (second_atlas - second_legacy).abs() < 1e-3,
            "the newline row advance must match through both forms"
        );
        assert!((second_atlas - first_atlas - 10.0 * SCALE).abs() < 1e-3);
        // Each form's origin column: the atlas's first glyph box
        // starts AT the origin; the legacy's leftmost set pixel of
        // 'A' sits at bit 0 of row 2 (the font's own fact, measured
        // against the font8x8 0.3.1 capture — see the known-glyph
        // test above) — both min-x values pin the ORIGIN column, so
        // a placement drift in either form moves its own pin.
        assert!((min_x(&atlas_vertices) - 0.0).abs() < 1e-3);
        assert!(
            (min_x(&legacy_vertices) - 0.0).abs() < 1e-3,
            "the legacy leftmost set pixel: {}",
            min_x(&legacy_vertices)
        );
    }
}
