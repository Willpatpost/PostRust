//! Validate each referenced view and accessor before decoding its vertex or index bytes.
use super::json::{
    Json, expect_array, expect_bool, expect_f64, expect_index, expect_object, expect_str, member,
    refuse_unknown_members,
};
use super::{ImportRefusal, subset::Primitive};
use engine_renderer::{IndexStream, lit_mesh::LitVertex};

/// The glTF componentType markers the subset reads.
const COMPONENT_FLOAT: u32 = 5126;
const COMPONENT_UNSIGNED_SHORT: u32 = 5123;
const COMPONENT_UNSIGNED_INT: u32 = 5125;

/// The glTF bufferView targets, matched to the view's use.
const TARGET_ARRAY_BUFFER: u32 = 34962;
const TARGET_ELEMENT_ARRAY_BUFFER: u32 = 34963;

/// One bufferView as the subset reads it — the validated facts the
/// accessor reads consume (the messages name the table indices at
/// the error sites, from the walk's own locals).
pub(super) struct ViewSpec {
    byte_offset: usize,
    byte_length: usize,
    target: Option<u32>,
}

/// One accessor as the subset reads it, with the role that pinned
/// its expectations (POSITION, NORMAL, TEXCOORD_0, indices).
pub(super) struct AccessorSpec {
    component: u32,
    pub(super) count: usize,
    /// The accessor's element size in bytes — the validated shape's
    /// row width (the slice arithmetic's unit, carried so the decode
    /// never re-derives it).
    pub(super) element: usize,
    /// The accessor's data start inside the whole buffer — the
    /// decode's base offset (the slice bounds were validated at
    /// read).
    pub(super) data_at: usize,
}

pub(super) fn read_views(
    root: &[(String, Json)],
    data: &[u8],
) -> Result<Vec<ViewSpec>, ImportRefusal> {
    let views_table = member(root, "bufferViews").ok_or_else(|| {
        ImportRefusal::Subset(
            "the document has no 'bufferViews' member — the one primitive's accessors \
             read their bytes through views"
                .into(),
        )
    })?;
    let views_table = expect_array(views_table, "bufferViews")?;
    if views_table.is_empty() {
        return Err(ImportRefusal::Subset(
            "the bufferViews table is empty — the one primitive's accessors need \
             views"
                .into(),
        ));
    }
    let mut views: Vec<ViewSpec> = Vec::with_capacity(views_table.len());
    for (index, view) in views_table.iter().enumerate() {
        let view = expect_object(view, &format!("bufferViews[{index}]"))?;
        refuse_unknown_members(
            view,
            &[
                "name",
                "buffer",
                "byteOffset",
                "byteLength",
                "byteStride",
                "target",
            ],
            "the bufferView member",
        )?;
        let named = member(view, "buffer")
            .ok_or_else(|| ImportRefusal::Subset("a bufferView has no 'buffer' member".into()))?;
        let named = expect_index(named, "buffer")?;
        if named != 0 {
            return Err(ImportRefusal::Subset(format!(
                "bufferView {index} names buffer {named} — the M5 subset reads exactly \
                 one buffer (index 0)"
            )));
        }
        let byte_offset = match member(view, "byteOffset") {
            Some(value) => {
                let offset = expect_index(value, "byteOffset")?;
                if offset % 4 != 0 {
                    return Err(ImportRefusal::Subset(format!(
                        "bufferView {index} declares byteOffset {offset} — not a \
                         multiple of 4 (the glTF container contract)"
                    )));
                }
                offset
            }
            None => 0,
        };
        if let Some(stride) = member(view, "byteStride") {
            let stride = expect_index(stride, "byteStride")?;
            return Err(ImportRefusal::Subset(format!(
                "bufferView {index} declares byteStride {stride} — interleaved buffers \
                 are outside the M5 subset (tightly packed views only)"
            )));
        }
        let byte_length = expect_index(
            member(view, "byteLength").ok_or_else(|| {
                ImportRefusal::Subset("a bufferView has no 'byteLength' member".into())
            })?,
            "byteLength",
        )?;
        // The checked end is reused in the refusal's message — an
        // overflow refuses here rather than recomputing the sum
        // unchecked to print it.
        let view_end = byte_offset.checked_add(byte_length).ok_or_else(|| {
            ImportRefusal::Subset(format!(
                "bufferView {index}'s bytes (offset {byte_offset} + length \
                 {byte_length}) overflows the address domain"
            ))
        })?;
        if view_end > data.len() {
            return Err(ImportRefusal::Subset(format!(
                "bufferView {index}'s bytes ([{byte_offset}, {view_end}) run past the \
                 buffer's {} bytes",
                data.len()
            )));
        }
        let target = match member(view, "target") {
            Some(value) => Some(
                u32::try_from(expect_index(value, "target")?)
                    .map_err(|_| ImportRefusal::Subset("bufferView target out of range".into()))?,
            ),
            None => None,
        };
        views.push(ViewSpec {
            byte_offset,
            byte_length,
            target,
        });
    }

    Ok(views)
}

pub(super) fn read(
    root: &[(String, Json)],
    primitive: Primitive<'_>,
    data: &[u8],
) -> Result<(Vec<LitVertex>, Option<IndexStream>), ImportRefusal> {
    let views = read_views(root, data)?;
    let Primitive {
        position_index,
        normal_index,
        uv_index,
        indices_member,
        ..
    } = primitive;
    // ---- the accessors (the three attributes, plus the optional
    // index stream), each validated against its role ----
    let accessors_table = member(root, "accessors").ok_or_else(|| {
        ImportRefusal::Subset(
            "the document has no 'accessors' member — the one primitive's attributes \
             name accessors"
                .into(),
        )
    })?;
    let accessors_table = expect_array(accessors_table, "accessors")?;
    if accessors_table.is_empty() {
        return Err(ImportRefusal::Subset(
            "the accessors table is empty — the one primitive's attributes name \
             accessors"
                .into(),
        ));
    }
    let mut used_accessors = vec![false; accessors_table.len()];
    let mut used_views = vec![false; views.len()];
    let position = read_accessor(
        accessors_table,
        &views,
        &mut used_accessors,
        &mut used_views,
        "POSITION",
        position_index,
        data,
    )?;
    let normal = read_accessor(
        accessors_table,
        &views,
        &mut used_accessors,
        &mut used_views,
        "NORMAL",
        normal_index,
        data,
    )?;
    let uv = read_accessor(
        accessors_table,
        &views,
        &mut used_accessors,
        &mut used_views,
        "TEXCOORD_0",
        uv_index,
        data,
    )?;
    if normal.count != position.count {
        return Err(ImportRefusal::Subset(format!(
            "the primitive's NORMAL accessor carries {} elements but POSITION carries \
             {} — one vertex table (the counts must agree)",
            normal.count, position.count
        )));
    }
    if uv.count != position.count {
        return Err(ImportRefusal::Subset(format!(
            "the primitive's TEXCOORD_0 accessor carries {} elements but POSITION \
             carries {} — one vertex table (the counts must agree)",
            uv.count, position.count
        )));
    }
    let indices = match indices_member {
        Some(value) => {
            let index = expect_index(value, "indices")?;
            Some(read_accessor(
                accessors_table,
                &views,
                &mut used_accessors,
                &mut used_views,
                "indices",
                index,
                data,
            )?)
        }
        None => None,
    };
    // Every accessor and every view in the file must be one the
    // primitive reads — unreferenced entries are content the subset
    // cannot vouch for.
    for (index, used) in used_accessors.iter().enumerate() {
        if !used {
            return Err(ImportRefusal::Subset(format!(
                "accessor {index} is referenced by no attribute of the one primitive — \
                 the M5 subset admits only the accessors the primitive reads"
            )));
        }
    }
    for (index, used) in used_views.iter().enumerate() {
        if !used {
            return Err(ImportRefusal::Subset(format!(
                "bufferView {index} is referenced by no accessor of the one primitive — \
                 the M5 subset admits only the views the primitive reads"
            )));
        }
    }

    decode(data, position, normal, uv, indices)
}

fn decode(
    data: &[u8],
    position: AccessorSpec,
    normal: AccessorSpec,
    uv: AccessorSpec,
    indices: Option<AccessorSpec>,
) -> Result<(Vec<LitVertex>, Option<IndexStream>), ImportRefusal> {
    // ---- the decode: the vertex table as LitVertex tuples, the
    // index stream in its own width ----
    let count = position.count;
    let mut vertices: Vec<LitVertex> = Vec::with_capacity(count);
    for step in 0..count {
        let at = position.data_at + step * position.element;
        let pos = [
            read_f32(data, at),
            read_f32(data, at + 4),
            read_f32(data, at + 8),
        ];
        let at = normal.data_at + step * normal.element;
        let normal = [
            read_f32(data, at),
            read_f32(data, at + 4),
            read_f32(data, at + 8),
        ];
        let at = uv.data_at + step * uv.element;
        let uv = [read_f32(data, at), read_f32(data, at + 4)];
        vertices.push(LitVertex { pos, normal, uv });
    }
    let stream = match &indices {
        None => {
            // The nonindexed form: TRIANGLES mode over a flat vertex
            // list — the count must assemble whole triangles.
            if !count.is_multiple_of(3) {
                return Err(ImportRefusal::Subset(format!(
                    "the primitive's vertex count {count} is not a multiple of 3 — \
                     TRIANGLES mode assembles whole triangles (the nonindexed form is \
                     a flat triangle list)"
                )));
            }
            None
        }
        Some(indices) => {
            if !indices.count.is_multiple_of(3) {
                return Err(ImportRefusal::Subset(format!(
                    "the primitive's index count {} is not a multiple of 3 — TRIANGLES \
                     mode assembles whole triangles",
                    indices.count
                )));
            }
            let width = indices.element;
            let mut wide: Vec<u32> = Vec::with_capacity(indices.count);
            for step in 0..indices.count {
                let at = indices.data_at + step * width;
                let index = match indices.component {
                    COMPONENT_UNSIGNED_SHORT => {
                        u32::from(u16::from_le_bytes([data[at], data[at + 1]]))
                    }
                    _ => u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]),
                };
                if index as usize >= count {
                    return Err(ImportRefusal::Subset(format!(
                        "the index stream references vertex {index} at position {step} \
                         but the mesh carries {count} vertices"
                    )));
                }
                wide.push(index);
            }
            Some(if indices.component == COMPONENT_UNSIGNED_SHORT {
                IndexStream::U16(wide.into_iter().map(|index| index as u16).collect())
            } else {
                IndexStream::U32(wide)
            })
        }
    };

    Ok((vertices, stream))
}

/// Reads one accessor against its role, marking the accessor and
/// its view used and returning the spec with its data offset
/// resolved into the buffer. Every shape the role cannot read
/// refuses with the boundary named (componentType, type, count,
/// normalized, sparse, alignment, the slice bounds).
pub(super) fn read_accessor(
    table: &[Json],
    views: &[ViewSpec],
    used_accessors: &mut [bool],
    used_views: &mut [bool],
    role: &'static str,
    index: usize,
    data: &[u8],
) -> Result<AccessorSpec, ImportRefusal> {
    let entry = table.get(index).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "the primitive's {role} names accessor {index} but the table carries {}",
            table.len()
        ))
    })?;
    let entry = expect_object(entry, &format!("accessors[{index}]"))?;
    refuse_unknown_members(
        entry,
        &[
            "name",
            "bufferView",
            "byteOffset",
            "componentType",
            "count",
            "type",
            "min",
            "max",
            "normalized",
            "sparse",
        ],
        "the accessor member",
    )?;
    if let Some(normalized) = member(entry, "normalized")
        && expect_bool(normalized, "normalized")?
    {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) declares normalized integer \
             data — the M5 subset reads FLOAT attributes only"
        )));
    }
    if member(entry, "sparse").is_some() {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) declares sparse storage — the \
             M5 subset reads dense accessors only"
        )));
    }
    // min/max: admitted POSITION metadata, validated as well-formed
    // and IGNORED — the bounds come from the importer's own walk.
    for name in ["min", "max"] {
        if let Some(bounds) = member(entry, name) {
            let bounds = expect_array(bounds, name)?;
            let expected = match role {
                "TEXCOORD_0" => 2,
                "time" => 1,
                "JOINTS_0" | "WEIGHTS_0" | "rotation" => 4,
                "inverseBindMatrices" => 16,
                _ => 3,
            };
            if bounds.len() != expected {
                return Err(ImportRefusal::Subset(format!(
                    "accessor {index}'s {name} carries {} components — the {role} \
                     form carries {expected}",
                    bounds.len()
                )));
            }
            for value in bounds {
                expect_f64(value, name)?;
            }
        }
    }
    let view_index = expect_index(
        member(entry, "bufferView").ok_or_else(|| {
            ImportRefusal::Subset(format!(
                "accessor {index} (the primitive's {role}) has no bufferView — the M5 \
                 subset reads accessors backed by a view"
            ))
        })?,
        "bufferView",
    )?;
    let view = views.get(view_index).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) names bufferView {view_index} \
             but the table carries {}",
            views.len()
        ))
    })?;
    let component = u32::try_from(expect_index(
        member(entry, "componentType").ok_or_else(|| {
            ImportRefusal::Subset(format!(
                "accessor {index} (the primitive's {role}) has no componentType"
            ))
        })?,
        "componentType",
    )?)
    .map_err(|_| ImportRefusal::Subset("componentType out of range".into()))?;
    let (admitted, expected_type, element) = match role {
        "time" => (component == COMPONENT_FLOAT, "SCALAR", 4),
        "translation" | "POSITION" | "NORMAL" => (component == COMPONENT_FLOAT, "VEC3", 12),
        "TEXCOORD_0" => (component == COMPONENT_FLOAT, "VEC2", 8),
        "inverseBindMatrices" => (component == COMPONENT_FLOAT, "MAT4", 64),
        "JOINTS_0" => (component == 5121, "VEC4", 4),
        "rotation" | "WEIGHTS_0" => (component == COMPONENT_FLOAT, "VEC4", 16),
        _ => (
            component == COMPONENT_UNSIGNED_SHORT || component == COMPONENT_UNSIGNED_INT,
            "SCALAR",
            if component == COMPONENT_UNSIGNED_SHORT {
                2
            } else {
                4
            },
        ),
    };
    if !admitted {
        let readable = if role == "JOINTS_0" {
            "UNSIGNED_BYTE (5121)"
        } else if role == "indices" {
            "UNSIGNED_SHORT (5123) or UNSIGNED_INT (5125)"
        } else {
            "FLOAT (5126)"
        };
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) declares componentType \
             {component} — the M5 subset reads {readable}"
        )));
    }
    let declared_type = expect_str(
        member(entry, "type").ok_or_else(|| {
            ImportRefusal::Subset(format!(
                "accessor {index} (the primitive's {role}) has no type"
            ))
        })?,
        "type",
    )?;
    if declared_type != expected_type {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) declares type '{declared_type}' \
             — the M5 subset reads '{expected_type}'"
        )));
    }
    let count = expect_index(
        member(entry, "count").ok_or_else(|| {
            ImportRefusal::Subset(format!(
                "accessor {index} (the primitive's {role}) has no count"
            ))
        })?,
        "count",
    )?;
    if count == 0 {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} (the primitive's {role}) declares count 0 — an empty \
             accessor is outside the M5 subset (the mesh would be empty)"
        )));
    }
    let byte_offset = match member(entry, "byteOffset") {
        Some(value) => {
            let offset = expect_index(value, "byteOffset")?;
            if offset % element != 0 {
                return Err(ImportRefusal::Subset(format!(
                    "accessor {index} (the primitive's {role}) declares byteOffset \
                     {offset} — not a multiple of its {element}-byte element"
                )));
            }
            offset
        }
        None => 0,
    };
    // The view's target, when declared, must match its use.
    if let Some(target) = view.target {
        if matches!(
            role,
            "translation" | "rotation" | "time" | "inverseBindMatrices"
        ) {
            return Err(ImportRefusal::Subset(format!(
                "{role} must not use a GPU buffer target"
            )));
        }
        let expected = if role == "indices" {
            TARGET_ELEMENT_ARRAY_BUFFER
        } else {
            TARGET_ARRAY_BUFFER
        };
        if target != expected {
            return Err(ImportRefusal::Subset(format!(
                "bufferView {view_index} declares target {target} but the {role} \
                 accessor reads it — the M5 subset matches the glTF target to the \
                 use ({expected})"
            )));
        }
    }
    // The slice: the accessor's rows must sit inside the buffer.
    // Every magnitude feeding a bound here is user-declared, so every
    // combination is checked before a bound consumes it: an
    // unchecked count × element wraps in release (at 2^62 × 12 it
    // wraps to 0, slipping past both bounds checks into the decode's
    // capacity overflow) and panics in debug.
    let data_at = view.byte_offset.checked_add(byte_offset).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "accessor {index}'s data offset (bufferView offset {} + byteOffset \
             {byte_offset}) overflows the address domain",
            view.byte_offset
        ))
    })?;
    let span = count.checked_mul(element).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "accessor {index}'s data ({count} × {element} bytes) overflows the \
             address domain"
        ))
    })?;
    let end = data_at.checked_add(span).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "accessor {index}'s data ({count} × {element} bytes at offset {data_at}) \
             overflows the address domain"
        ))
    })?;
    if end > data.len() {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index}'s data ({count} × {element} bytes at offset {data_at}) \
             runs past the buffer's {} bytes",
            data.len()
        )));
    }
    // The view must carry the accessor's rows (a view shorter than
    // its accessor's read is a malformed pairing). The read's own
    // extent is checked too — the plain sum is provably bounded on
    // this target (byteOffset is i64-domain, span is buffer-bounded
    // by the end check above), but the never-panic contract is
    // enforced locally, not coupled to that proof.
    let read_end = byte_offset.checked_add(span).ok_or_else(|| {
        ImportRefusal::Subset(format!(
            "accessor {index}'s read (byteOffset {byte_offset} + {span} bytes) \
             overflows the address domain"
        ))
    })?;
    if read_end > view.byte_length {
        return Err(ImportRefusal::Subset(format!(
            "accessor {index} reads {span} bytes past its byteOffset {byte_offset} but \
             bufferView {view_index} carries only {}",
            view.byte_length
        )));
    }
    used_accessors[index] = true;
    used_views[view_index] = true;
    Ok(AccessorSpec {
        component,
        count,
        element,
        data_at,
    })
}

/// Reads one little-endian f32 out of the buffer (a pure byte
/// unpacking — no arithmetic, the bits pass through untouched).
fn read_f32(data: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}
