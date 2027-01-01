//! Cold-path packing for triangle lists built from independent panels.
//! Keep the original triangle order and use the flat positions as live indices.
use crate::textures::{AssetSamplerPolicy, plan_texture_upload};
use crate::{IndexStream, IndexedGeometry, LitVertex, RendererError, SceneProgram};
use engine_animation::pod::bytes_of;

// Sharing both ends of a diagonal changes filtered texels on Apple M1
// with MoltenVK, even for identical expanded triangles. Reuse A only
// for filtered panels, keeping the second triangle's C independent.
// Admission still owns invalid texture references.
fn pair_width(texture: Option<&crate::TextureAsset>) -> u32 {
    if texture.is_some_and(|t| {
        plan_texture_upload(t.role, (t.extent.width, t.extent.height)).filtering
            == AssetSamplerPolicy::Nearest
    }) {
        4
    } else {
        5
    }
}

fn paired(v: &[LitVertex]) -> bool {
    v.len() >= 6 && bytes_of(&v[0]) == bytes_of(&v[3]) && bytes_of(&v[2]) == bytes_of(&v[4])
}

impl SceneProgram {
    /// Compact adjacent ABC, ACD pairs within each flat draw to four
    /// vertices for nearest filtering or five for trilinear. Returns true
    /// only when vertex plus index upload bytes decrease. A repeated call
    /// or an already indexed import is a no-op. The vertex vector retains
    /// its allocation. No hash table or second vertex buffer is constructed.
    ///
    /// Only validates the flat draw partition. Call [Self::admit] as usual
    /// for complete scene validation. Ground roles keep their original
    /// offsets, now in the live index stream.
    pub fn pack_quad_runs(&mut self) -> Result<bool, RendererError> {
        if self.indexed.is_some() {
            return Ok(false);
        }
        self.mesh.admit_draws(self.materials.len())?;
        let mesh = &mut self.mesh;
        // Count before writing so we can choose a width once, and decline
        // expansion without allocating an index stream or editing the mesh.
        let mut packed = 0u32;
        let widths = self
            .materials
            .iter()
            .map(|m| pair_width(self.textures.get(m.texture as usize)));
        for (draw, width) in mesh.draws.iter().zip(widths.clone()) {
            let mut tail = &mesh.vertices[draw.start as usize..draw.end as usize];
            while !tail.is_empty() {
                let quad = paired(tail);
                packed += if quad { width } else { 3 };
                tail = &tail[if quad { 6 } else { 3 }..];
            }
        }
        let narrow = packed <= u32::from(u16::MAX) + 1;
        let flat = mesh.vertices.len() as u64;
        if (flat - u64::from(packed)) * size_of::<LitVertex>() as u64
            <= flat * if narrow { 2 } else { 4 }
        {
            return Ok(false);
        }
        let draws = mesh.draws.clone();
        let stream = if narrow {
            IndexStream::U16(write_pairs(mesh, widths))
        } else {
            IndexStream::U32(write_pairs(mesh, widths))
        };
        debug_assert_eq!(mesh.vertices.len(), packed as usize);
        self.indexed = Some(IndexedGeometry {
            stream,
            primitive_bounds: vec![None; draws.len()],
            draws,
            groups: Vec::new(),
        });
        Ok(true)
    }
}

fn write_pairs<I: TryFrom<u32>>(
    mesh: &mut crate::SceneMesh,
    widths: impl Iterator<Item = u32>,
) -> Vec<I> {
    let mut out = Vec::with_capacity(mesh.vertices.len());
    let mut next = 0u32;
    for (draw, width) in mesh.draws.iter_mut().zip(widths) {
        let mut read = draw.start as usize;
        let end = draw.end as usize;
        draw.start = next;
        while read < end {
            let quad = paired(&mesh.vertices[read..end]);
            // The write cursor never passes the unread input. A pair's
            // final one or two vertices are ahead of the first three.
            mesh.vertices.copy_within(read..read + 3, next as usize);
            let index =
                |n| I::try_from(n).unwrap_or_else(|_| unreachable!("precomputed index width"));
            out.extend([index(next), index(next + 1), index(next + 2)]);
            if quad {
                let end = next + width;
                mesh.vertices
                    .copy_within(read + 6 - (width as usize - 3)..read + 6, next as usize + 3);
                out.extend([index(next), index(end - 2), index(end - 1)]);
                next = end;
                read += 6;
            } else {
                next += 3;
                read += 3;
            }
        }
        draw.end = next;
    }
    mesh.vertices.truncate(next as usize);
    out
}
