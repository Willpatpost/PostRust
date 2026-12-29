//! Project lifecycle shared by the desktop hub and terminal commands.
//!
//! The R2-D2 boundary (audit §7.3): [`ProjectService`] is the one
//! project/application service. It owns the project runtime (the
//! campaign/session machinery), the authored [`SceneDocument`], and
//! — under `presentation` — the undo history; every editor-facing
//! operation (create/open/close, document load/save, assets,
//! validated edits, undo/redo, play derivation, recovery, durability
//! reporting) crosses it. `app.rs` stays the composition point: the
//! private `ProjectRuntime` below is the campaign half the service
//! holds, never a second public editor surface.

use std::fs;
use std::path::{Path, PathBuf};

use engine_core::Spine;
use engine_persist::{JournalError, PipelineError};

use crate::crossing::{SessionCrossing, TransitionError};
use crate::npc::{NpcConfig, NpcWorld, install_initial_schedules};
use crate::region::{RegionConfig, RegionDirector};
use crate::store::{MediumSource, StoreLocation};

#[cfg(feature = "presentation")]
mod preferences;
// The M4 play mode core: pure CPU (engine-core surfaces only), so it
// stays in the E10 headless composition — the hub's window/renderer
// wiring behind `presentation` is its only interactive consumer, and
// the m4c replay fixture reaches the scripted input surface
// headlessly.
pub mod play;
mod pusher;
mod pusher_replay;
// The D6 street play core (bigzip Lane C): the street's physical
// layout, its recorded fixed-tick route, its player collision world
// and its presentation separation. Pure CPU like `play` — always
// compiled, headless-safe, no renderer seam (the lot-residency
// interface contract is documented before any crossing).
mod scene;
pub mod street_integration;
pub mod street_play;
// R4 (owner ruling, bounded single-scene prototype): the SLICE-SIDE
// residency policy — which identities a departure retains versus
// releases. The mechanism (content-addressed re-bind) lives in
// engine-renderer's `residency` surface; the renderer stays a
// mechanism (it knows no project storage — the policy names the
// identities, the device holds the bytes).
#[cfg(feature = "presentation")]
pub mod street_residency;
pub use scene::assets::AssetDurability;
pub use scene::assets::{AssetError, RegisteredAsset};
// (cook-storage B2+B7 phase 2, 2026-12-19) The cook-texture
// envelope's authoring surface — the same one-writer discipline as
// the lists above (the scene module stays private; these are the
// isolated round-trip prototype's pub seams: the domain constant,
// the build/parse pair, and the typed envelope refusal). Gated on
// `presentation`: the envelope wraps renderer-cooked artifacts, and
// the crate's two graphics dependency edges ride that feature (the
// E10 headless composition has no renderer — and no textures to
// cook; the reference KIND is renderer-free and stays ungated, so a
// headless build still reads the recorded references' raw bytes).
#[cfg(feature = "presentation")]
pub use scene::assets::{
    COOK_TEXTURE_DOMAIN, CookTextureError, CookedTextureEnvelope, cook_texture_envelope,
    parse_cook_texture_envelope,
};
// The scene/backup contract (RATIFIED): the referenced-asset
// inventory the backup lane consumes — published here so
// `engine_slice::app` names it for consumers outside the app tree
// (the scene module stays private; this list is app.rs's one
// writer surface).
pub use scene::{
    AssetInventoryScope, ReferencedAssetInventory, referenced_assets_in_captured_db,
    referenced_assets_root,
};
pub use scene::{
    AssetKind, AssetRef, DocumentDecodeLimits, PlayGeometry, SceneDefinition, SceneDocument,
    SceneObject,
};
#[cfg(feature = "presentation")]
mod edit;
// The M5 glTF subset importer (the M4M5 chain §1c): pure CPU over
// the input bytes, but its OUTPUT is the renderer's authoring shape
// (SceneProgram — the R4 tier with R11's indexed extension), and
// engine-renderer resolves only through `presentation` — so the
// module rides the same gate as the viewport (the E10 headless
// composition compiles without it). PUBLIC like `play`: the seam is
// the m5c contract (a pure, headless-callable public function), and
// the import flow is the module's consumer — the hub wiring lands
// with m5c, so the surface publishes here.
#[cfg(feature = "presentation")]
mod gizmo;
#[cfg(feature = "presentation")]
pub mod gltf;
#[cfg(feature = "presentation")]
mod hub;
// THE CAMERA/POINTER INPUT-MATH TRACE (the DEAUTH landing): the
// documented census of every input-math path reaching authored
// bytes, its dispositions (the ring seam's in-tree atan2 swap; the
// pointer-ray host residuals marked open), and the cross-platform
// byte-comparison protocol with its witnesses. Presentation-gated
// with the edit machine and the viewport it traces; test-tier in
// effect (the module's production surface is the trace itself —
// the batteries are its teeth).
#[cfg(feature = "presentation")]
mod input_math;
#[cfg(feature = "presentation")]
mod inspector;
#[cfg(feature = "presentation")]
mod journal;
#[cfg(feature = "presentation")]
mod ops;
#[cfg(feature = "presentation")]
mod outliner;
// The M5 sample-project generator (the m5e lane — Route A of the
// m5d stop-and-record, resolved per the ratified route: in-crate,
// NO public API change). TEST-TIER ONLY: the alpha's assembly step
// (ALPHA-PORTABLE.md's recipe step 3), not a product surface — the
// generator runs through the module's `#[ignore]`d entry test, so
// nothing here compiles into the release exe. Presentation-gated
// with the flow it drives (the glTF importer is the flow's
// admission gate), so the E10 headless composition carries none of
// it.
// NAV-3 (§8 Phase 3): the editor viewport's navigation state —
// the orbit/pan/zoom/frame-selected camera and its focus-ownership
// routing. Presentation-gated with the viewport it navigates and
// the edit machine whose pick follows the camera.
#[cfg(feature = "presentation")]
mod nav;
#[cfg(all(test, feature = "presentation"))]
mod sample;
#[cfg(feature = "presentation")]
mod viewport;
#[cfg(all(feature = "test-support", feature = "presentation"))]
pub use hub::check_pusher_room;
#[cfg(feature = "presentation")]
pub use hub::run_hub;

mod service;
pub use service::{
    EditOp, EditOutcome, HistoryOutcome, ProjectService, SaveOutcome, ServiceError, ServiceResult,
};

/// The campaign/session half of one open project — the runtime
/// (R2-D0 §3.4). Private to the composition: the public boundary is
/// [`ProjectService`], which holds one of these together with the
/// authored document and the history. The crossing holds the
/// campaign's journal lock while the service is open.
pub(crate) struct ProjectRuntime {
    pub(crate) root: PathBuf,
    pub(crate) name: String,
    pub(crate) spine: Spine<NpcWorld>,
    pub(crate) director: RegionDirector,
    crossing: SessionCrossing,
}

impl ProjectRuntime {
    /// Creates the project directory and its initial runtime
    /// snapshot. The authored document is the service's concern:
    /// [`ProjectService::create`] mints and saves the v2 born
    /// document after this returns.
    pub(crate) fn create(root: &Path) -> Result<Self, String> {
        let root = std::path::absolute(root).map_err(|error| error.to_string())?;
        let name = root
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.trim().is_empty())
            .ok_or("the new project directory needs a non-empty Unicode name")?
            .to_owned();
        fs::create_dir(&root)
            .map_err(|error| format!("create project directory {}: {error}", root.display()))?;
        let root = root.canonicalize().map_err(|error| error.to_string())?;
        let store = StoreLocation::Database(root.join("store.db"));
        let journal = root.join("journal.t1");
        let mut crossing = SessionCrossing::open_bound_bootstrap(&store, &journal, &name)
            .map_err(|error| format!("initialize project: {error:?}"))?;

        let config = NpcConfig {
            region_lods_enabled: true,
            ..NpcConfig::default()
        };
        let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
        install_initial_schedules(&mut spine, &config);
        let director = RegionDirector::new(RegionConfig::default())
            .map_err(|error| format!("initialize project regions: {error:?}"))?;
        crossing
            .publish_snapshot(&spine, &director)
            .map_err(|error| format!("save the initial project: {error:?}"))?;
        Ok(Self {
            root,
            name,
            spine,
            director,
            crossing,
        })
    }

    /// Recovers a project at its original root and holds it open for
    /// editing. This is the recovery half of the service's
    /// create/open/close boundary: an interrupted save reconciles
    /// here through the session's normal recovery walk.
    pub(crate) fn open(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|error| format!("open project directory {}: {error}", root.display()))?;
        let database = root.join("store.db");
        let store = StoreLocation::Database(database);
        // (FA-07X) THE ONE INDEXED OPEN: the former audit read-only
        // open and the recovery's medium opens collapse into ONE —
        // the medium's mandatory cold walk (existing-only: the
        // missing-database refusal door the read-only audit held —
        // a missing database refuses, never silently re-created)
        // establishes the trusted cursor — the campaign name, the
        // same fact the audit's walk derived, still an independent
        // input the recovery's join re-verifies against the founding
        // record's own bytes — AND the walk index the recovery's
        // flat serves consume.
        let (medium, index) = store
            .open_indexed()
            .map_err(|error| format!("read project {}: {error}", root.display()))?;
        let name = index
            .campaign_id
            .clone()
            .ok_or("the project campaign is unfounded")?;
        let (spine, director, crossing) = SessionCrossing::recover_at_over(
            &store,
            medium,
            &index,
            &root.join("journal.t1"),
            &name,
        )
        .map_err(|error| match error {
            TransitionError::JournalFailed(PipelineError::Journal(JournalError::Busy {
                ..
            })) => {
                "recover project: already open for writing. Close the other session and try again."
                    .to_owned()
            }
            error => format!("recover project: {error:?}"),
        })?;
        Ok(Self {
            root,
            name,
            spine,
            director,
            crossing,
        })
    }

    pub(crate) fn assert_authoritative(&self) -> Result<(), String> {
        self.crossing
            .assert_authoritative()
            .map_err(|error| format!("save authored scene: {error:?}"))
    }

    /// Runs the campaign's graceful close checkpoint before
    /// releasing its lock.
    pub(crate) fn close(mut self) -> Result<(), String> {
        self.crossing
            .checkpoint()
            .map_err(|error| error.to_string())
    }
}

/// Back-compat alias: the old public name now denotes the one
/// service boundary, not a separately composable runtime. Existing
/// embedders keep compiling; new consumers should name
/// [`ProjectService`] so the boundary is explicit.
pub type Project = ProjectService;
