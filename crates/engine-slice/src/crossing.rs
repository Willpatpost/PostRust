//! Stage 5 Batch 4: the six-phase transactional crossing — the
//! accepted v1.8 §5.5.1/§5.5.2 protocol binding the real Stage 4
//! simulation (NpcWorld, RegionDirector, the Spine) to the Batch 1–3
//! persistence machinery. This module carries the protocol's
//! preparatory half: the [`DeactivationPlan`] object — built from
//! READ-ONLY sources only (the `Spine::collect_class` preparation
//! query — the class-keyed form of `Spine::collect_matching`'s
//! output, served from the warmed class membership since SIM-04 —
//! plus the shared checkpoint gathering), carried whole inside
//! the journal transaction's plan blob (KB-class), and installed
//! id-exactly at phase 5 via `Spine::suspend_ids_staged` (the staged
//! exact-ID form — every id and its membership validated BEFORE any
//! move, the move itself through keyed lookups; the generic
//! `Spine::suspend_ids` remains available and output-identical).
//! The pipeline-free Stage 4 path never constructs plans, so its
//! behavior and every frozen fingerprint are mechanically untouched.
//!
//! The dec2 C4 split (the register §2.4 census row, CD-02's order —
//! the #151 audio.rs precedent): the protocol's former single-file
//! implementation moved with its code into four PRIVATE submodules,
//! every historical `engine_slice::crossing::*` path re-exported
//! below so the split is invisible to every consumer:
//!
//! - `plan` — the preparatory half's codec: [`PlanObligation`] and
//!   the [`DeactivationPlan`] with its encoder/decoder;
//! - `surface` — the typed transition failure surface (§5.5.1 case
//!   7) and the three operation reports;
//! - `session` — the six-phase [`SessionCrossing`] core: the
//!   protocol machinery, the journal rotation and repair seams, and
//!   the shared snapshot locator; its private `readers` child holds
//!   the SK/MK checkpoint publication and reclamation with the
//!   range walk, its private `recovery` child the root-policy-aware
//!   recovery with the recovery anchor;
//! - `snapshot` — the session snapshot's save/restore codec and its
//!   object recognition.

mod plan;
mod session;
mod snapshot;
mod surface;

pub use plan::{DeactivationPlan, PlanObligation};
pub use session::SessionCrossing;
pub use snapshot::{SESSION_SNAPSHOT_DOMAIN, restore_session, save_session};
pub use surface::{CheckpointReport, ReclamationReport, SessionCompaction, TransitionError};

pub(crate) use snapshot::is_session_object;

#[cfg(feature = "crash-test-seams")]
#[doc(hidden)]
pub use session::{
    ARM_AFTER_COVERING_EXIT, ARM_AFTER_SK_EXIT, ARM_MID_INSTALL_EXIT, ARM_RECLAIM_AFTER_AUDIT,
    ARM_RECLAIM_AFTER_MEDIUM, ARM_RECLAIM_BEFORE_COMPLETION,
};

#[doc(hidden)]
pub use session::{ROTATION_REBIND_PROBE_FAULT, ROTATION_SWAP_FAULT};
