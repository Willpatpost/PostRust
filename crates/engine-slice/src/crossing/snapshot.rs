use engine_core::{Decoder, Diagnostics, Encoder, Level, SaveError, Spine};

use crate::npc::NpcWorld;
use crate::region::RegionDirector;

// --------------------------------------------------- the session snapshot

/// The session snapshot's versioned domain: ONE content object
/// carrying the complete authoritative session — the spine save (with
/// the world section) plus the director state (the region states, the
/// checkpoints, and the structured-keyed capture ledger — the
/// materialization evidence) — published atomically through the B2
/// medium's nine-step append (the verified snapshot boundary) —
/// authoritative in engine-persist's shared session-anchor module
/// (the ONE wire-format interpretation).
pub const SESSION_SNAPSHOT_DOMAIN: &str = engine_persist::session_anchor::SESSION_SNAPSHOT_DOMAIN;

/// Encodes the complete session snapshot.
pub fn save_session(
    spine: &Spine<NpcWorld>,
    director: &RegionDirector,
) -> Result<Vec<u8>, SaveError> {
    let mut enc = Encoder::new();
    enc.write_str(SESSION_SNAPSHOT_DOMAIN);
    enc.write_bytes(&spine.save_bytes());
    let mut director_enc = Encoder::new();
    director.save(&mut director_enc);
    enc.write_bytes(&director_enc.into_bytes());
    Ok(enc.into_bytes())
}

/// Restores the complete session snapshot (fail-closed through both
/// codecs' gates; the blob consumed exactly). The container framing
/// is THE SHARED interpretation (engine-persist's session-anchor
/// module — the same decode the authenticated rotation boundary
/// derives from; never a second container reading).
pub fn restore_session(bytes: &[u8]) -> Result<(Spine<NpcWorld>, RegionDirector), SaveError> {
    let (spine_bytes, director_bytes) =
        engine_persist::session_anchor::read_snapshot_container(bytes)?;
    let spine = Spine::<NpcWorld>::restore(&spine_bytes, Diagnostics::new(Level::Off))?;
    let mut director_dec = Decoder::new(&director_bytes);
    let director = RegionDirector::restore(&mut director_dec)?;
    Ok((spine, director))
}

/// Whether a content object is recognizable as a session snapshot:
/// the object's first wire field (the u64-length-prefixed domain
/// string) carries the session-snapshot domain FAMILY — any version.
/// Recognition peeks the tag only, never committing to the body: a
/// future version's snapshot is still recognizable, so this build
/// fails closed on its restore rather than silently using older
/// state. The close's idempotence walk shares this recognizer
/// (C4-R4): its supersession classification must match the recovery
/// selection class exactly — a recognizable future-version snapshot
/// intervenes exactly like a different supported one, never silently
/// passed as a non-snapshot.
pub(crate) fn is_session_object(bytes: &[u8]) -> bool {
    engine_persist::session_anchor::is_session_object(bytes)
}
