//! Split the borrowed input and validate GLB framing before JSON parsing.
use super::ImportRefusal;

/// The input's container form: a bare JSON text document, or a GLB
/// binary container split into its JSON chunk (a `&str` slice of the
/// input) and its optional BIN chunk (a byte slice of the input).
pub(super) enum Container<'a> {
    /// A `.gltf` JSON text document (the buffer rides a data URI).
    Text(&'a str),
    /// A `.glb` binary container.
    Glb {
        /// The JSON chunk's text.
        json: &'a str,
        /// The BIN chunk's bytes (`None` when the container carries
        /// no BIN chunk — then a buffer needing bytes refuses).
        bin: Option<&'a [u8]>,
    },
}

/// The GLB JSON chunk's type marker — the bytes `"JSON"` read as the
/// little-endian u32 the header carries.
pub(super) const GLB_JSON_TYPE: u32 = 0x4E4F_534A;
/// The GLB BIN chunk's type marker — the bytes `"BIN\0"` read as the
/// little-endian u32 the header carries.
pub(super) const GLB_BIN_TYPE: u32 = 0x004E_4942;

/// Splits the input into its container form, refusing every
/// malformed wrapper (magic, version, declared length, chunk
/// headers, chunk alignment, truncation, a third chunk). The JSON
/// text is UTF-8-validated here (a [`ImportRefusal::Json`] refusal
/// — the text's own malformation, wherever it rides).
pub(super) fn split_container(bytes: &[u8]) -> Result<Container<'_>, ImportRefusal> {
    if bytes.starts_with(b"glTF") {
        if bytes.len() < 12 {
            return Err(ImportRefusal::Container(format!(
                "the GLB container ends inside its 12-byte header ({} bytes present)",
                bytes.len()
            )));
        }
        let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if version != 2 {
            return Err(ImportRefusal::Container(format!(
                "the GLB container declares version {version} — the M5 subset reads \
                 version 2 (glTF 2.0)"
            )));
        }
        let declared = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        if declared as usize != bytes.len() {
            return Err(ImportRefusal::Container(format!(
                "the GLB container declares {declared} bytes but the input carries {} \
                 (truncated or overlong)",
                bytes.len()
            )));
        }
        // The JSON chunk — always first.
        let mut at = 12usize;
        let (json_len, json_type) = read_chunk_header(bytes, at, "JSON")?;
        if json_type != GLB_JSON_TYPE {
            return Err(ImportRefusal::Container(format!(
                "the GLB container's first chunk has type {json_type:#010x} — the JSON \
                 chunk ({GLB_JSON_TYPE:#010x}) must come first"
            )));
        }
        if json_len % 4 != 0 {
            return Err(ImportRefusal::Container(format!(
                "the GLB container's JSON chunk is {json_len} bytes long — chunk lengths \
                 must be multiples of 4"
            )));
        }
        at += 8;
        let json_bytes = chunk_data(bytes, at, json_len, "JSON")?;
        at += json_len as usize;
        let json = std::str::from_utf8(json_bytes).map_err(|error| {
            ImportRefusal::Json(format!("the GLB JSON chunk is not valid UTF-8 ({error})"))
        })?;
        // The optional BIN chunk — always second, always last.
        let bin = if at < bytes.len() {
            let (bin_len, bin_type) = read_chunk_header(bytes, at, "BIN")?;
            if bin_type != GLB_BIN_TYPE {
                return Err(ImportRefusal::Container(format!(
                    "the GLB container's second chunk has type {bin_type:#010x} — only \
                     the BIN chunk ({GLB_BIN_TYPE:#010x}) may follow the JSON chunk"
                )));
            }
            if bin_len % 4 != 0 {
                return Err(ImportRefusal::Container(format!(
                    "the GLB container's BIN chunk is {bin_len} bytes long — chunk \
                     lengths must be multiples of 4"
                )));
            }
            at += 8;
            let chunk = chunk_data(bytes, at, bin_len, "BIN")?;
            at += bin_len as usize;
            if at != bytes.len() {
                return Err(ImportRefusal::Container(
                    "the GLB container carries more than the JSON and BIN chunks — the \
                     M5 subset admits at most the two"
                        .into(),
                ));
            }
            Some(chunk)
        } else {
            None
        };
        Ok(Container::Glb { json, bin })
    } else if bytes.first() == Some(&b'{') {
        let text = std::str::from_utf8(bytes).map_err(|error| {
            ImportRefusal::Json(format!("the JSON text is not valid UTF-8 ({error})"))
        })?;
        Ok(Container::Text(text))
    } else {
        Err(ImportRefusal::Container(
            "neither a GLB container nor a JSON text document — the M5 subset reads the \
             GLB binary form (magic 'glTF') or a bare JSON object"
                .into(),
        ))
    }
}

/// Reads one chunk header (length + type) at `at`, refusing a
/// truncated header. `which` names the chunk in the refusal. The
/// caller's `at` is always ≤ the input's length (the 12-byte header
/// check below, then each chunk's `chunk_data` bounds check before
/// the cursor advances past it), so the remaining-byte count cannot
/// underflow.
fn read_chunk_header(bytes: &[u8], at: usize, which: &str) -> Result<(u32, u32), ImportRefusal> {
    if bytes.len() - at < 8 {
        return Err(ImportRefusal::Container(format!(
            "the GLB container ends inside the {which} chunk's header ({} of the 8 \
             header bytes present)",
            bytes.len() - at
        )));
    }
    let length = u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let kind = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
    Ok((length, kind))
}

/// Returns the `length`-byte chunk data at `at`, refusing an
/// overrunning (truncated) declaration.
fn chunk_data<'a>(
    bytes: &'a [u8],
    at: usize,
    length: u32,
    which: &str,
) -> Result<&'a [u8], ImportRefusal> {
    let available = bytes.len() - at;
    if available < length as usize {
        return Err(ImportRefusal::Container(format!(
            "the GLB container's {which} chunk declares {length} bytes but only \
             {available} remain (truncated)"
        )));
    }
    Ok(&bytes[at..at + length as usize])
}
