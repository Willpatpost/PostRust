//! Shared static mesh storage boundary for editor and generated projects.
use super::{ImportRefusal, MAX_SOURCE_BYTES, SceneProgram, import};
use engine_core::{Decoder, Encoder};

// The store hashes the whole tagged source. This is the existing M5
// identity, independent of importer or renderer revisions.
const ADMITTED_MESH_DOMAIN: &str = "postrust/admitted-mesh/1";

/// Admit a static mesh and prepare the exact source for registration.
/// Returns the preview and store envelope together so the caller need
/// only parse once. Invalid or oversized input produces neither.
pub fn import_for_store(source: &[u8]) -> Result<(SceneProgram, Vec<u8>), ImportRefusal> {
    if source.len() as u64 > MAX_SOURCE_BYTES {
        return Err(ImportRefusal::Subset(
            "mesh exceeds the M5 source ceiling".into(),
        ));
    }
    let program = import(source)?;
    Ok((program, admitted_mesh_envelope(source)))
}

/// Mints the admitted-mesh envelope: the domain tag + the glTF
/// source bytes. Deterministic — the fixed tag over the same
/// source yields the same envelope on every platform, so the
/// store's content hash (the asset's identity) is stable across
/// projects and runs.
pub(crate) fn admitted_mesh_envelope(source: &[u8]) -> Vec<u8> {
    let mut encoder = Encoder::new();
    encoder.write_str(ADMITTED_MESH_DOMAIN);
    encoder.write_bytes(source);
    encoder.into_bytes()
}

/// Strips the admitted-mesh envelope back to the glTF source
/// bytes. Typed refusals, never repaired: a foreign domain tag
/// (the scene's reference names a static mesh but the stored bytes
/// are not the admitted-mesh form), a truncated or trailing form,
/// or an oversized payload.
pub fn admitted_mesh_source(envelope: &[u8]) -> Result<&[u8], engine_core::SaveError> {
    let mut decoder = Decoder::new(envelope);
    decoder.read_domain(ADMITTED_MESH_DOMAIN)?;
    let source = decoder.read_bytes(MAX_SOURCE_BYTES, ADMITTED_MESH_DOMAIN)?;
    decoder.finish()?;
    Ok(source)
}
