//! Resolve the single embedded buffer without reading external resources.
use super::json::{
    Json, expect_array, expect_index, expect_object, expect_str, member, refuse_unknown_members,
};
use super::{ImportRefusal, container::Container};

/// The parsed buffer, wherever it rode in (the GLB BIN chunk — a
/// slice of the input — or the JSON text form's decoded data URI).
pub(super) enum BufferSource<'a> {
    Chunk(&'a [u8]),
    Decoded(Vec<u8>),
}

impl BufferSource<'_> {
    /// The buffer's bytes.
    pub(super) fn bytes(&self) -> &[u8] {
        match self {
            BufferSource::Chunk(bytes) => bytes,
            BufferSource::Decoded(bytes) => bytes,
        }
    }
}

pub(super) fn read<'a>(
    root: &[(String, Json)],
    container: &Container<'a>,
) -> Result<BufferSource<'a>, ImportRefusal> {
    let buffers = member(root, "buffers").ok_or_else(|| {
        ImportRefusal::Subset(
            "the document has no 'buffers' member — the M5 subset \
             reads exactly one buffer"
                .into(),
        )
    })?;
    let buffers = expect_array(buffers, "buffers")?;
    if buffers.len() != 1 {
        return Err(ImportRefusal::Subset(format!(
            "the file declares {} buffers — the M5 subset reads exactly one",
            buffers.len()
        )));
    }
    let buffer = expect_object(&buffers[0], "buffers[0]")?;
    refuse_unknown_members(buffer, &["name", "byteLength", "uri"], "the buffer member")?;
    let byte_length = expect_index(
        member(buffer, "byteLength")
            .ok_or_else(|| ImportRefusal::Subset("the buffer has no 'byteLength' member".into()))?,
        "buffers[0].byteLength",
    )?;

    resolve_buffer(container, buffer, byte_length)
}

/// Resolves the one buffer's bytes from the container form — the
/// GLB BIN chunk (first `byte_length` bytes, zero padding beyond)
/// or the JSON text form's base64 data URI (the two MIME forms the
/// glTF 2.0 spec names for buffers). External URIs refuse: the
/// importer does no I/O beyond the input bytes.
fn resolve_buffer<'a>(
    container: &Container<'a>,
    buffer: &[(String, Json)],
    byte_length: usize,
) -> Result<BufferSource<'a>, ImportRefusal> {
    match container {
        Container::Glb { bin, .. } => {
            if member(buffer, "uri").is_some() {
                return Err(ImportRefusal::Subset(
                    "a GLB buffer must not declare a uri — the BIN chunk is the \
                     buffer"
                        .into(),
                ));
            }
            let chunk = bin.ok_or_else(|| {
                ImportRefusal::Subset(format!(
                    "the buffer needs {byte_length} bytes but the GLB container \
                     carries no BIN chunk"
                ))
            })?;
            if byte_length > chunk.len() {
                return Err(ImportRefusal::Subset(format!(
                    "the buffer declares {byte_length} bytes but the BIN chunk \
                     carries {}",
                    chunk.len()
                )));
            }
            if chunk[byte_length..].iter().any(|byte| *byte != 0) {
                return Err(ImportRefusal::Container(
                    "the GLB container's BIN chunk padding carries non-zero bytes \
                     (the spec's zero padding past the buffer's byteLength)"
                        .into(),
                ));
            }
            Ok(BufferSource::Chunk(&chunk[..byte_length]))
        }
        Container::Text(_) => {
            let uri = member(buffer, "uri").ok_or_else(|| {
                ImportRefusal::Subset(
                    "the JSON text form's buffer has no uri — the data must ride a \
                     base64 data URI"
                        .into(),
                )
            })?;
            let uri = expect_str(uri, "uri")?;
            let (mime, payload) = uri
                .strip_prefix("data:")
                .and_then(|rest| rest.split_once(";base64,"))
                .ok_or_else(|| {
                    ImportRefusal::Subset(format!(
                        "the buffer's uri '{uri}' is outside the M5 subset — only \
                         base64 data URIs carry the buffer in the JSON text form (no \
                         I/O beyond the input bytes)"
                    ))
                })?;
            if mime != "application/octet-stream" && mime != "application/gltf-buffer" {
                return Err(ImportRefusal::Subset(format!(
                    "the buffer's data URI declares the MIME '{mime}' — the M5 subset \
                     reads 'application/octet-stream' or 'application/gltf-buffer'"
                )));
            }
            let decoded = decode_base64(payload).map_err(|detail| {
                ImportRefusal::Subset(format!(
                    "the buffer's base64 payload is malformed ({detail})"
                ))
            })?;
            if decoded.len() != byte_length {
                return Err(ImportRefusal::Subset(format!(
                    "the decoded data URI carries {} bytes but the buffer declares \
                     {byte_length}",
                    decoded.len()
                )));
            }
            Ok(BufferSource::Decoded(decoded))
        }
    }
}

/// Decodes a standard base64 payload (the RFC 4648 alphabet, `=`
/// padding, no whitespace) — the JSON text form's embedded buffer.
/// Every malformed shape refuses with the detail named.
fn decode_base64(text: &str) -> Result<Vec<u8>, String> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err(format!("the length {} is not a multiple of 4", bytes.len()));
    }
    let groups = bytes.len() / 4;
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for group in 0..groups {
        let at = group * 4;
        let mut sextets = [0u32; 4];
        let mut pad = 0usize;
        for slot in 0..4 {
            let byte = bytes[at + slot];
            if byte == b'=' {
                // Padding: the FINAL group's tail only, never
                // followed by data, never emptying the group.
                if group != groups - 1 {
                    return Err(format!(
                        "the padding at position {} is not in the final group",
                        at + slot
                    ));
                }
                if slot < 2 {
                    return Err(format!(
                        "the padding at position {at_pos} is misplaced (base64 pads \
                         the group's tail)",
                        at_pos = at + slot
                    ));
                }
                pad += 1;
                continue;
            }
            if pad > 0 {
                return Err("payload continues after the padding".to_owned());
            }
            sextets[slot] = match byte {
                b'A'..=b'Z' => u32::from(byte - b'A'),
                b'a'..=b'z' => u32::from(byte - b'a') + 26,
                b'0'..=b'9' => u32::from(byte - b'0') + 52,
                b'+' => 62,
                b'/' => 63,
                _ => {
                    return Err(format!(
                        "the character '{}' at position {at_pos} is not in the base64 \
                         alphabet",
                        byte as char,
                        at_pos = at + slot
                    ));
                }
            };
        }
        if pad > 2 {
            return Err(format!(
                "the final group pads {pad} characters (two at most)"
            ));
        }
        let packed = (sextets[0] << 18) | (sextets[1] << 12) | (sextets[2] << 6) | sextets[3];
        out.push((packed >> 16) as u8);
        if pad < 2 {
            out.push((packed >> 8) as u8);
        }
        if pad < 1 {
            out.push(packed as u8);
        }
    }
    Ok(out)
}
