//! Project lifecycle shared by the desktop hub and terminal commands.

use std::fs;
use std::path::{Path, PathBuf};

use engine_core::Spine;
use engine_persist::{JournalError, PipelineError, SqliteMedium};

use crate::crossing::{SessionCrossing, TransitionError};
use crate::npc::{NpcConfig, NpcWorld, install_initial_schedules};
use crate::region::{RegionConfig, RegionDirector};
use crate::store::StoreLocation;

#[cfg(feature = "presentation")]
mod preferences;
// The M4 play mode core: pure CPU (engine-core surfaces only), so it
// stays in the E10 headless composition — the hub's window/renderer
// wiring behind `presentation` is its only interactive consumer, and
// the m4c replay fixture reaches the scripted input surface
// headlessly.
pub mod play;
mod scene;
pub use scene::SceneObject;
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
pub mod gltf;
#[cfg(feature = "presentation")]
mod hub;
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
#[cfg(all(test, feature = "presentation"))]
mod sample;
#[cfg(feature = "presentation")]
mod viewport;
#[cfg(feature = "presentation")]
pub use hub::run_hub;

/// One open project. The crossing holds the campaign's journal lock.
pub struct Project {
    pub root: PathBuf,
    pub name: String,
    pub spine: Spine<NpcWorld>,
    pub director: RegionDirector,
    object: SceneObject,
    crossing: SessionCrossing,
}

impl Project {
    /// Creates an initial snapshot in a new project directory.
    pub fn create(root: &Path) -> Result<Self, String> {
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
        let project = Self {
            root,
            name,
            spine,
            director,
            object: SceneObject::default(),
            crossing,
        };
        project.save_object(&project.object)?;
        Ok(project)
    }

    /// Recovers a project at its original root and holds it open for editing.
    pub fn open(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|error| format!("open project directory {}: {error}", root.display()))?;
        let database = root.join("store.db");
        let mut audit = SqliteMedium::open_read_only(&database)
            .map_err(|error| format!("read project {}: {error}", root.display()))?;
        let (_, _, name) = audit
            .campaign()
            .ok_or("the project campaign is unfounded")?;
        let name = name.to_owned();
        let store = StoreLocation::Database(database);
        let (spine, director, crossing) = SessionCrossing::recover_at(
            &store,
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
        let object = scene::load(&mut audit)?;
        Ok(Self {
            root,
            name,
            spine,
            director,
            object,
            crossing,
        })
    }

    pub fn object(&self) -> &SceneObject {
        &self.object
    }

    /// Saves the new authored translation while the project holds the journal lock.
    pub fn move_object(&mut self, id: u64, translation: [f32; 3]) -> Result<(), String> {
        if id != self.object.id {
            return Err(format!("the scene has no object with ID {id}"));
        }
        if !translation.iter().all(|coordinate| coordinate.is_finite()) {
            return Err("translation coordinates must be finite".to_owned());
        }
        if translation == self.object.translation {
            return Ok(());
        }
        let edited = SceneObject {
            translation,
            ..self.object.clone()
        };
        self.save_object(&edited)?;
        self.object = edited;
        Ok(())
    }

    fn save_object(&self, object: &SceneObject) -> Result<(), String> {
        self.crossing
            .assert_authoritative()
            .map_err(|error| format!("save authored scene: {error:?}"))?;
        let mut medium = SqliteMedium::open_existing(self.root.join("store.db"))
            .map_err(|error| format!("open project database: {error}"))?;
        scene::save(&mut medium, object, self.spine.clock().as_u64())
    }

    /// Runs the campaign's graceful close checkpoint before releasing its lock.
    pub fn close(mut self) -> Result<(), String> {
        self.crossing
            .checkpoint()
            .map_err(|error| error.to_string())
    }
}
