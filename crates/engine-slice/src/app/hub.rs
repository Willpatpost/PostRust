//! Hub screens and ordered input dispatch for a single bound campaign.
#[cfg(test)]
mod battery;
/// EXPERIENCE-CONNECT: the human half of the shared sign-bind command
/// (the bind form's open/confirm/cancel — the import form's own shape
/// driving `ProjectService::bind_sign`).
mod bind;
mod composition;
mod focus;
mod import;
mod path_field;
mod preview;
mod project;
#[cfg(feature = "test-support")]
mod pusher_device;
mod pusher_view;
#[cfg(feature = "test-support")]
pub use pusher_device::check_pusher_room;
mod run;
mod view;
pub use run::run_hub;

use super::gltf::admitted_mesh_source;
use super::scene::{AssetKind, AssetRef, SceneDocument, triples_bit_identical};
use composition::MAX_PREVIEW_VERTICES;
use engine_shell::{InputState, Keycode};
use focus::FocusTarget;
use path_field::{PathField, clipboard_path};
use preview::{play_submission, push_play_crate};
use std::io;

use super::ProjectService;
use super::edit::{self, EditCommit, EditMachine, EditOutcome};
use super::gizmo::{self, GizmoMode, SnapConfig};
use super::gltf;
use super::inspector::{self, AXIS_NAMES, Inspector, TransformGroup};
use super::outliner::{Outliner, row_id};
use super::play::{PlayPhase, PlaySession};
use super::preferences::{Preferences, PreferencesStore};
use super::viewport;

const RECENT_PAGE_SIZE: usize = 4;

/// The structural gestures' shared surface refusal (Phase 1, slice
/// a): the play session and the live import form own the screen
/// (the never-fight halves — the editor panels are inert while
/// either is live), and a drag in flight owns the working
/// translation. `None` when the structural gesture may run.
fn structural_edit_refusal(state: &ProjectScreen) -> Option<&'static str> {
    if state.play.is_some() {
        Some("Stop the play session before editing the scene.")
    } else if state.import.is_some() {
        Some("Finish or cancel the import before editing the scene.")
    } else if state.bind.is_some() {
        Some("Finish or cancel the bind before editing the scene.")
    } else if state.edit.drag_in_flight() {
        Some("Release or cancel the drag before editing the scene.")
    } else {
        None
    }
}

/// A fresh object's spawn translation — the deterministic compass
/// point its minted id names (Phase 1, slice a): `id % 4` picks one
/// of four exact axis-aligned offsets on the walking surface, so
/// consecutive creates land on DIFFERENT points (never an
/// unpickable coincidence with the born crate at the origin or
/// each other) and the arithmetic is exact f32 constants — no libm,
/// no trig, the determinism law on a spawn position.
fn spawn_translation(id: u64) -> [f32; 3] {
    match id % 4 {
        0 => [2.5, 0.0, 0.0],
        1 => [0.0, 0.0, 2.5],
        2 => [-2.5, 0.0, 0.0],
        _ => [0.0, 0.0, -2.5],
    }
}

/// A duplicate's spawn offset from its source: a fixed diagonal —
/// exact f32 addition (the copy renders beside its source, its own
/// pick target, never an unpickable coincidence).
const DUPLICATE_SPAWN_OFFSET: [f32; 3] = [0.75, 0.0, 0.75];

fn inspector_commit_result(save: super::SaveOutcome) -> super::ServiceResult<()> {
    match save.durability {
        None | Some(engine_persist::AppendOutcome::Accepted { .. }) => Ok(()),
        Some(refusal) => Err(super::ServiceError::Durability(refusal)),
    }
}

// ═══════════════ the M5 admitted-mesh envelope (the m5c lane) ═══════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Choose(ProjectChoice),
    ShowRecent,
    ShowSettings,
    ShowGuides,
    OpenRecent(usize),
    RemoveRecent(usize),
    PreviousRecentPage,
    NextRecentPage,
    ResetProjectDirectory,
    Browse,
    Confirm,
    Back,
    Close,
    Save,
    /// M4: start the play session (the runtime instance derived from
    /// the authored scene — the PLAYER scenario).
    Play,
    /// M4: toggle the play pause (the movement clock's freeze).
    Pause,
    /// M4: request the single-tick step (the paused debugging
    /// gesture; consumed by the next paused frame).
    Step,
    /// M4: stop the play session — the authored room returns with
    /// its original state.
    Stop,
    /// M5: open the import form — the glTF file's path entry (the
    /// import/place flow; the form is the project screen's modal
    /// sub-state).
    Import,
    ImportPusher,
    AssignCollider,
    /// M5: confirm the live import form (Enter, or the form's own
    /// Import button).
    ConfirmImport,
    /// M5: cancel the live import form (Esc, or the form's own
    /// Cancel button).
    CancelImport,
    /// EXPERIENCE-CONNECT: open the bind form — the one-field entry of
    /// a REGISTERED sign identity (the cooked-texture hex) bound to
    /// the outliner's selection, falling back to the first object
    /// (the import flow's own address-the-selection law). The human
    /// half of the SHARED sign command: the hub and `--app bind-sign`
    /// drive the same `ProjectService::bind_sign` through the
    /// assignment door.
    BindSign,
    /// EXPERIENCE-CONNECT: confirm the live bind form (Enter, or the
    /// form's own Bind button).
    ConfirmBind,
    /// EXPERIENCE-CONNECT: cancel the live bind form (Esc, or the
    /// form's Cancel button) — the draft discards, nothing edits.
    CancelBind,
    /// Phase 1 (a): create one object — the New Object gesture
    /// (the structural authoring opener; the object spawns at the
    /// deterministic compass point its minted id names).
    CreateObject,
    /// Phase 1 (a): duplicate the SELECTED object — the structural
    /// copy (the copy spawns beside its source, distinctly
    /// pickable).
    DuplicateObject,
    /// Phase 1 (a): delete the SELECTED object — the structural
    /// removal (an object another object parents to refuses, naming
    /// the detach-first correction path).
    DeleteObject,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProjectChoice {
    New,
    Open,
}

enum Screen {
    Home,
    Path {
        choice: ProjectChoice,
        field: PathField,
    },
    Recent {
        page: usize,
    },
    Settings(PathField),
    Guides,
    Project(Box<ProjectScreen>),
}

/// Tracks the preview displayed for the project's authored scene.
struct Composition {
    player: Option<(u64, engine_animation::gltf_skin::PoseBlock)>,
    /// Expanded vertex count of the last successful placed preview, including the room.
    /// Its absence enables the crate box for an empty or refused preview.
    placed_vertices: Option<usize>,
    /// The per-object PLACED poses (Phase 1, slice c): the pose each
    /// mesh-bearing object's references placed at, at the last
    /// successful compose — the box-suppression law's per-object
    /// form (an object's box hides while its placement holds AT its
    /// CURRENT pose; the bit-exact comparison, the #226 seam).
    placed: Vec<(u64, [f32; 3])>,
    /// Whether the authored state moved past the composition —
    /// set at open, by the import action, by the structural
    /// gestures (the references may change), and by every gesture
    /// that moves a mesh-bearing object's pose (a committed edit, an
    /// undo/redo restore); cleared by the compose attempt itself
    /// (success, refusal, or the un-placed form — one surface, so
    /// a refusal surfaces ONCE per staleness, never per frame).
    stale: bool,
}

/// One readable sign preset offered by the human bind form. The hash remains
/// the command's stable identity; the name is presentation only.
#[derive(Clone)]
struct BindPreset {
    name: String,
    reference: AssetRef,
}

/// Deterministic preset navigation state for the live bind modal. No
/// selection is made until Up or Down is pressed, preserving the existing
/// empty-hash refusal and hash-entry workflow.
struct BindPresetState {
    entries: Vec<BindPreset>,
    selected: Option<usize>,
}

impl BindPresetState {
    fn new(document: &SceneDocument) -> Self {
        let entries = document
            .definitions()
            .iter()
            .filter_map(|definition| {
                let [reference] = definition.assets.as_slice() else {
                    return None;
                };
                (reference.kind == AssetKind::CookedTexture).then(|| BindPreset {
                    name: format!("{}  #{}", definition.name, &reference.hash.hex()[..8]),
                    reference: *reference,
                })
            })
            .collect();
        Self {
            entries,
            selected: None,
        }
    }

    fn selected_reference(&self) -> Option<AssetRef> {
        self.selected
            .and_then(|index| self.entries.get(index))
            .map(|entry| entry.reference)
    }

    fn move_selection(&mut self, forward: bool) {
        if self.entries.is_empty() {
            return;
        }
        let last = self.entries.len() - 1;
        self.selected = Some(match (self.selected, forward) {
            (None, true) => 0,
            (None, false) => last,
            (Some(index), true) => (index + 1) % self.entries.len(),
            (Some(index), false) => {
                if index == 0 {
                    last
                } else {
                    index - 1
                }
            }
        });
    }
}

/// The project screen's whole state: the open campaign beside its
/// interactive edit machine, the M3 undo op-stack, the M4
/// journal-as-undo adapter's recovered history tail, the
/// outliner's shared selection, and the inspector's numeric entry
/// — created together at open (the machine's working translation
/// starts at the durable one; the op history starts EMPTY — the
/// in-session minting surface is born empty at open and dies at
/// close, the m3e contract — while the journal-recovered tail
/// beside it holds the restart-surviving history the M4M5 chain
/// directive §1b lands: the scene-family chain's transitions
/// diffed into before/after pairs at open) — plus the M4 play
/// session (`None` while editing): while a session is live the
/// EDITOR surfaces freeze (the edit machine stops stepping, the
/// panels and their shortcuts suspend — the never-fight
/// contract's play half) and hold their whole state verbatim, so
/// stopping returns the authored room exactly as it was — plus
/// the M5 import/place state: the modal import form's path entry
/// while live, and the placed-mesh composition (see
/// [`Composition`]).
struct ProjectScreen {
    /// Presentation-only, reset on project open. No document bytes.
    preview_shadows: bool,
    /// The one project/application boundary (R2-D2): the runtime,
    /// authored document, and undo history are the service's — the
    /// screen no longer composes journal/campaign details.
    service: ProjectService,
    edit: EditMachine,
    /// The journaled undo/redo's or the placed-scene compose's
    /// typed refusal, if the last gesture's transaction or
    /// composition refused (the append path's error, or the
    /// missing/corrupt/unparseable asset — the op retained, the
    /// history and the composition unchanged). The hub surfaces
    /// it in the error line; practically unreachable while the
    /// project holds the crossing lock (the store cannot move
    /// under the session), the asset refusals are the M5 exit
    /// demonstration's own legs.
    refusal: Option<String>,
    outliner: Outliner,
    inspector: Inspector,
    /// The M4 play session — the runtime instance derived at
    /// play-start from the authored scene. Structurally isolated:
    /// the session owns its derived world and player and holds no
    /// reference to any field above, so no runtime change can reach
    /// the authored data.
    play: Option<PlaySession>,
    /// M5: the import form's live path entry — the project
    /// screen's MODAL sub-state (the m4a play-surface pattern:
    /// while live the form owns the keyboard and consumes presses;
    /// Enter imports, Esc cancels, every other gesture waits).
    import: Option<PathField>,
    importing_pusher: bool,
    /// EXPERIENCE-CONNECT: the bind form's live sign-identity entry —
    /// the same modal sub-state shape as the import form (while live
    /// the form owns the keyboard; Enter binds through the shared
    /// command, Esc discards the draft).
    bind: Option<PathField>,
    /// Readable presets beside the hash draft. This is presentation state
    /// only; confirmation still calls ProjectService::bind_sign.
    bind_presets: Option<BindPresetState>,
    /// M5: the placed-mesh composition (the crate-mesh
    /// replacement) — see [`Composition`].
    composition: Composition,
}

impl ProjectScreen {
    /// One frame's edit step — the hub loop's drive and the
    /// battery's own: the m2c machine frame plus the M3 halves the
    /// loop adds around it. A drag that COMMITTED with movement
    /// mints its ONE undo entry here (the pre-drag translation the
    /// outcome reports; the op's after is the machine's translation
    /// after the frame — the same condition that set m2c's dirty
    /// flag, the owner's one-entry-per-completed-drag ruling), and
    /// the viewport's pick state mirrors into the outliner (the
    /// sync ruling: selecting in either place selects in both).
    #[cfg(test)]
    fn step_edit(
        &mut self,
        snapshot: &engine_shell::InputSnapshot,
        extent: (u32, u32),
        logical: (u32, u32),
    ) -> EditOutcome {
        let outcome = self
            .edit
            .frame(snapshot, extent, logical, self.service.objects());
        self.accept_edit_outcome(&outcome);
        outcome
    }

    fn accept_edit_outcome(&mut self, outcome: &EditOutcome) {
        if !outcome.commits.is_empty() {
            // One typed record per completed gesture (the Reparent
            // record's shape): the commit's KIND rides the gesture —
            // a translation gesture records through the Move seam,
            // a rotation gesture the Rotate seam, a scale gesture
            // the Scale seam — and the commit NAMES ITS OBJECT (the
            // held id the gesture began on: a same-poll
            // release-then-retarget records against the object that
            // gestured, never the newly selected one).
            let mut moved_placed_pose = false;
            for commit in &outcome.commits {
                let recorded = match commit {
                    EditCommit::Move {
                        object,
                        before,
                        after,
                    } => {
                        moved_placed_pose |= self.moves_a_placed_pose(*object);
                        self.service.record_completed_edit(*object, *before, *after)
                    }
                    EditCommit::Rotate {
                        object,
                        before,
                        after,
                    } => self
                        .service
                        .record_completed_rotation(*object, *before, *after),
                    EditCommit::Scale {
                        object,
                        before,
                        after,
                    } => self
                        .service
                        .record_completed_scale(*object, *before, *after),
                };
                if let Err(error) = recorded {
                    self.refusal = Some(error.to_string());
                }
            }
            // M5 + the pr283 review's MEDIUM-1: a committed
            // translation gesture of the composition's ANCHOR (the
            // first object — the pinned M2/M4 recompose law), of ANY
            // mesh-bearing object, or of a mesh-bearing object's
            // ANCESTOR moves a placed mesh's pose — the next hub
            // frame re-attaches the composition at the commit (the
            // per-object placement the arc promises, never the
            // single-object legacy alone). A rotation or scale
            // gesture sets no staleness: the placed composition
            // places meshes at TRANSLATION only today (the recorded
            // boundary — composing rotation/scale into the placement
            // is the TRS escalation's subject).
            if moved_placed_pose {
                self.composition.stale = true;
            }
        }
        let picked = self.edit.selected().then_some(self.edit.held());
        self.outliner.sync_from_viewport(picked);
        // P0-EDITOR-2 (E): the target may have changed inside the
        // stepped frame (the pick retargets the machine) — the
        // local frame revalidates at every target change.
        self.revalidate_local_frame();
    }

    /// Whether an object is MESH-BEARING (the per-object placement
    /// staleness gate, the pr283 review's MEDIUM-1): the object's
    /// own asset section or its instantiated definition can place a
    /// mesh, so a committed move of THIS object must re-compose —
    /// every selected/moved object's mesh, not the first alone
    /// (the single-object legacy the arc replaces).
    fn mesh_bearing(&self, id: u64) -> bool {
        self.service
            .object_with(id)
            .is_some_and(|object| !object.assets.is_empty() || object.definition.is_some())
    }

    /// Whether moving `id` can move a PLACED mesh (the pr283
    /// round-2 predicate): the composition's ANCHOR (the first
    /// object — the pinned M2/M4 recompose law), the object's OWN
    /// mesh (its references or its instantiated definition), or any
    /// MESH-BEARING DESCENDANT's composed pose (the chain-sum
    /// carries the descendant's world through `id`'s local — the
    /// reviewer's probe: a non-mesh ancestor's move froze its
    /// descendant's placed mesh at the old pose).
    fn moves_a_placed_pose(&self, id: u64) -> bool {
        id == self.first_object_id() || self.mesh_bearing(id) || self.ancestor_of_mesh_bearing(id)
    }

    /// Whether `id` is an ANCESTOR of a mesh-bearing object — the
    /// round-2 ancestor arm. For each mesh-bearing object, walk its
    /// parent chain (the same edges the chain-sum composes through,
    /// partition-point lookups, the forest law bounding each chain
    /// at the count ceiling — O(mesh-bearing × depth × log n) at
    /// the EVENT rate, never the render path). The rejected
    /// alternative — stale on EVERY translation-carrying commit —
    /// would recompose on assetless moves too (the anchor law's own
    /// first-object behavior generalized); the walk keeps the
    /// predicate semantically exact (stale exactly when a placed
    /// descendant's composed pose can change), recorded in DECISIONS
    /// #author1-phase-1.
    fn ancestor_of_mesh_bearing(&self, id: u64) -> bool {
        let objects = self.service.objects();
        let object_at = |id: u64| {
            let at = objects.partition_point(|object| object.id < id);
            objects.get(at).filter(|object| object.id == id)
        };
        for object in objects {
            if object.assets.is_empty() && object.definition.is_none() {
                continue;
            }
            let mut next = object.parent;
            for _ in 0..objects.len() {
                let Some(parent) = next.and_then(object_at) else {
                    break;
                };
                if parent.id == id {
                    return true;
                }
                next = parent.parent;
            }
        }
        false
    }

    /// Whether every ancestor of `id` contributes TRANSLATION ONLY
    /// — the gizmo LOCAL frame's validity boundary (GIZMO-2, the
    /// standing TRS escalation's fail-closed half): a rotated or
    /// non-uniformly/negatively scaled ancestor changes the local
    /// axes' world directions through the deferred composition
    /// (non-uniform scale, negative scale, shear, non-invertible
    /// parents — the Phase-1 ruling's explicit deferral), so the
    /// local frame refuses while any ancestor fails the check. The
    /// comparisons are the equality form BY DESIGN: a zero rotation
    /// of either sign IS no rotation (−0.0 radians), and a uniform
    /// positive scale (s0 == s1 == s2 > 0 — the point-reflecting
    /// negative uniform scale is the deferred negative-scale
    /// semantics' own subject) is the only scale that preserves
    /// every axis direction. The walk rides the same parent edges
    /// and partition-point lookups the chain-sum composes through,
    /// bounded by the count ceiling (the forest law), at the EVENT
    /// rate only (the L key).
    fn ancestors_translation_only(&self, id: u64) -> bool {
        let objects = self.service.objects();
        let object_at = |id: u64| {
            let at = objects.partition_point(|object| object.id < id);
            objects.get(at).filter(|object| object.id == id)
        };
        let mut next = object_at(id).and_then(|object| object.parent);
        for _ in 0..objects.len() {
            let Some(parent) = next.and_then(object_at) else {
                break;
            };
            if parent.rotation != [0.0; 3] {
                return false;
            }
            let scale = parent.scale;
            if !(scale[0] == scale[1] && scale[1] == scale[2] && scale[0] > 0.0) {
                return false;
            }
            next = parent.parent;
        }
        true
    }

    /// The document's first object's id — the M5 placed-mesh
    /// composition's anchor (the mesh placement's single-translation
    /// form addresses the first object today; the D2 compatibility
    /// view's own target). `u64::MAX` names no object (the emptied
    /// document — nothing anchors).
    fn first_object_id(&self) -> u64 {
        self.service
            .objects()
            .first()
            .map_or(u64::MAX, |object| object.id)
    }

    /// Revalidates the gizmo LOCAL frame against the HELD object's
    /// current ancestry (P0-EDITOR-2, the owner's E law): the
    /// frame's validity was checked only at the L press — a
    /// selection, ancestry, or history change since can have moved
    /// the target under a frame the deferred TRS semantics cannot
    /// derive. The revalidation runs at every target change (the
    /// selection writers, the stepped frame's pick retarget), every
    /// ancestry change (the reparent commit), and every history step
    /// (the undo/redo absorb); a target whose ancestors are not
    /// TRANSLATION-ONLY falls back to the WORLD frame with the TRS
    /// escalation's explanation in the screen's refusal slot (never
    /// a silently wrong frame; re-arming is the L key's own gesture
    /// under the same predicate). The walk is the L key's own — it
    /// runs only while a local frame is armed (the opt-in state).
    fn revalidate_local_frame(&mut self) {
        if self.edit.gizmo_frame() != gizmo::GizmoFrame::Local || self.edit.grounded() {
            return;
        }
        if !self.ancestors_translation_only(self.edit.held()) {
            self.edit.set_gizmo_frame(gizmo::GizmoFrame::World);
            self.refusal = Some(
                "The local frame under a rotated or scaled ancestor needs the deferred TRS \
                 semantics (escalated to the owner) — the world frame holds."
                    .to_owned(),
            );
        }
    }

    /// An object's VISIBLE local translation — its WORKING local
    /// while the machine holds it, its STASHED pending local while
    /// an entry exists, its durable local otherwise (P0-EDITOR-2:
    /// the visible state every authored-pose read addresses — the
    /// duplicate's spawn offset and the reparent's substitution
    /// set — never the durable pose the selection cannot see).
    fn visible_local(&self, id: u64) -> Option<[f32; 3]> {
        if id == self.edit.held() {
            return Some(self.edit.translation());
        }
        self.edit.pending_translation_of(id).or_else(|| {
            self.service
                .object_with(id)
                .map(|object| object.translation)
        })
    }

    /// The VISIBLE-state substitution set for a reparent of `id`
    /// (the owner's B law — reparent against the VISIBLE state,
    /// pending ancestor transforms included): the object's own
    /// visible local plus every stashed pending local, stable-id
    /// order (deterministic; the composition's local-lookup answers
    /// from it first, the durable document below).
    fn visible_locals_for_reparent(&self, id: u64) -> Vec<(u64, [f32; 3])> {
        let mut locals: Vec<(u64, [f32; 3])> = self
            .edit
            .pending_entries()
            .into_iter()
            .map(|(held, translation, _, _)| (held, translation))
            .collect();
        if let Some(local) = self.visible_local(id)
            && !locals.iter().any(|(held, _)| *held == id)
        {
            locals.push((id, local));
        }
        locals.sort_by_key(|(held, _)| *held);
        locals
    }

    /// The first object's CURRENT COMPOSED world pose — its WORKING
    /// local while the machine holds it (the live gizmo), its
    /// durable local otherwise, summed up its parent chain (Phase
    /// 1, slice d): the translation the M5 composition places meshes
    /// at and the crate-gizmo law compares against. The battery's
    /// first-object-law read alone (P0-EDITOR-2 finding 5 retired
    /// its last production consumer with the play frame's per-object
    /// gate).
    #[cfg(test)]
    fn first_translation(&self) -> [f32; 3] {
        self.service
            .objects()
            .first()
            .and_then(|object| self.current_translation(object.id))
            .unwrap_or([0.0; 3])
    }

    /// The offerable undo depth — the op-stack's minted history
    /// plus the journal-recovered tail below it (the view's undo
    /// hint reads this; both surfaces are depth-capped, so the
    /// offer stays bounded).
    fn undo_depth(&self) -> usize {
        self.service.undo_depth()
    }

    /// One undo step — the JOURNALED INVERSE (M4, the M4M5 chain
    /// directive §1b): the op's before-value commits as a new
    /// authored-scene revision through [`ProjectService::apply_edit`],
    /// the same append path every save drives; the working
    /// translation restores through the machine's seam. The walk
    /// consults the in-session stack first (the newest history),
    /// then the journal-recovered tail; a served tail pair leaves
    /// for the op-stack's redo branch, so redo re-applies it under
    /// the ordinary pop. Refused — the op or pair retained — while
    /// a drag is in flight (the interaction in progress owns the
    /// working translation), when the history is empty, or when
    /// the journal refuses the transaction (the typed error waits
    /// in [`Self::take_refusal`]; the pipeline's own no-op rule
    /// makes the inverse of a never-journaled edit append nothing
    /// — the honest boundary, no second journal).
    fn undo(&mut self) -> bool {
        if self.edit.drag_in_flight() || !self.service.can_undo() {
            return false;
        }
        match self.service.undo() {
            Ok(outcome) if outcome.applied => self.absorb_history_outcome(&outcome),
            Ok(_) => false,
            Err(error) => {
                self.refusal = Some(error.to_string());
                false
            }
        }
    }

    /// Absorbs one applied history step (Phase 1, slice e): a
    /// translation-carrying step restores the machine's working pose
    /// when it names the held object; a STRUCTURAL step (no
    /// translation — a mint's removal or a removal's restore)
    /// refreshes the selection and the machine from the document's
    /// post-apply state (the restored object returns SELECTED; a
    /// removed mint displaces and the machine retargets to the
    /// first remaining object). The placed meshes re-attach when
    /// the first object moved or the references changed.
    fn absorb_history_outcome(&mut self, outcome: &super::HistoryOutcome) -> bool {
        if let Some(pose) = outcome.translation {
            if outcome.object == Some(self.edit.held()) {
                self.edit.restore(pose);
                // N1 (the baseline reconciliation, handoff-21814363):
                // the accepted step made this translation durable, so
                // the field's saved baseline follows it — ONLY this
                // field (the owner's affected-fields-only law: the
                // rotation and scale drafts keep their own
                // working-vs-saved state across a translation step).
                self.edit.mark_translation_saved();
            }
        } else if let Some(id) = outcome.object {
            match self.service.object_with(id) {
                Some(object) => {
                    // The undo-of-a-delete: the restored object
                    // returns, selected in both places.
                    let (translation, rotation, scale) =
                        (object.translation, object.rotation, object.scale);
                    self.outliner.select(id);
                    self.edit.select_object(id, translation, rotation, scale);
                }
                None => {
                    // The undo-of-a-mint: the minted object is gone —
                    // displace and retarget to the first remaining,
                    // GROUNDING the machine on the emptied document
                    // (the MEDIUM-2 honesty). The removed object's
                    // pending entry dies with it (P0-EDITOR-2: an
                    // entry for an object that is not there can
                    // never flush — the delete's own law).
                    self.edit.forget_object(id);
                    self.outliner.displace();
                    match self.service.objects().first() {
                        Some(first) => self.edit.retarget(
                            first.id,
                            first.translation,
                            first.rotation,
                            first.scale,
                        ),
                        None => self.edit.ground(),
                    }
                }
            }
            self.composition.stale = true;
        }
        if outcome
            .object
            .is_some_and(|id| self.moves_a_placed_pose(id))
        {
            self.composition.stale = true;
        }
        // GIZMO-2 + N1: the per-field machine restores — a Rotate step
        // restores the working rotation when it names the held
        // object, a Scale step the working scale (a step restores
        // exactly the field its op recorded). The service applied
        // the same value durably, so the restored field's saved
        // BASELINE reconciles to it (the field-wise N1 law — the
        // baseline always names the value the journal head stores
        // for the field; without the reconcile a repeated edit
        // compares clean against the STALE pre-step baseline and
        // the save gesture's clean-skip silently drops it, the
        // release blocker's own shape). The step is only reported
        // applied on a confirmed acceptance or a VERIFIED no-op
        // (the service's N2 advancement law), so the reconcile
        // never adopts an uncertain value.
        if let Some(rotation) = outcome.rotation
            && outcome.object == Some(self.edit.held())
        {
            self.edit.restore_rotation(rotation);
            self.edit.mark_rotation_saved();
        }
        if let Some(scale) = outcome.scale
            && outcome.object == Some(self.edit.held())
        {
            self.edit.restore_scale(scale);
            self.edit.mark_scale_saved();
        }
        // TRS-EXP item 3: the VISIBLE repair warning — a history
        // step that restored a recorded ZERO scale axis (a legacy
        // state the history route legitimately returns to; the
        // value door still refuses new zeroes) surfaces in the
        // error line, naming the repair path.
        if let Some(scale) = outcome.scale
            && scale.contains(&0.0)
        {
            self.refusal = Some(
                "the history step restored a recorded zero scale axis (a legacy \
                 state) — repair it with a nonzero value"
                    .to_owned(),
            );
        }
        // P0-EDITOR-2 (the owner's audit law — undo/redo keep the
        // pending stash honest): a step that names a NON-HELD
        // object reverts exactly the field its op recorded IN THE
        // STASH (the service applied the same value durably — the
        // inverse for an un-flushed edit appends nothing, the
        // forward re-applies through the journal), and an entry
        // that no longer differs from the durable document retires
        // (nothing pending about a saved value).
        if let Some(id) = outcome.object
            && id != self.edit.held()
            && let Some((mut translation, mut rotation, mut scale)) = self.edit.pending_entry(id)
        {
            if let Some(value) = outcome.translation {
                translation = value;
            }
            if let Some(value) = outcome.rotation {
                rotation = value;
            }
            if let Some(value) = outcome.scale {
                scale = value;
            }
            let retired = self.service.object_with(id).is_some_and(|object| {
                triples_bit_identical(&object.translation, &translation)
                    && triples_bit_identical(&object.rotation, &rotation)
                    && triples_bit_identical(&object.scale, &scale)
            });
            if retired {
                self.edit.forget_pending(id);
            } else {
                self.edit.upsert_pending(id, translation, rotation, scale);
            }
        }
        // P0-EDITOR-2 (E): a history step can change the held
        // object's ancestry (a reparent's undo/redo) — the local
        // frame revalidates at every history change.
        self.revalidate_local_frame();
        true
    }

    /// One redo step — the JOURNALED FORWARD transaction (M4): the
    /// op's after-value re-commits through the same append path;
    /// the working translation re-applies through the machine's
    /// seam. The branch is the op-stack's ONE redo branch (a
    /// journal-recovered pair served onto it by undo redoes through
    /// the same pop). Refused while a drag is in flight, when the
    /// branch is empty (a new edit cleared it), or when the journal
    /// refuses (the typed error waits in [`Self::take_refusal`]).
    fn redo(&mut self) -> bool {
        if self.edit.drag_in_flight() || !self.service.can_redo() {
            return false;
        }
        match self.service.redo() {
            Ok(outcome) if outcome.applied => self.absorb_history_outcome(&outcome),
            Ok(_) => false,
            Err(error) => {
                self.refusal = Some(error.to_string());
                false
            }
        }
    }

    /// Takes the journaled undo/redo's typed refusal, if the last
    /// gesture's transaction refused — the hub surfaces it in the
    /// error line (the op retained, the history unchanged).
    fn take_refusal(&mut self) -> Option<String> {
        self.refusal.take()
    }

    /// Commits one numeric field value — the inspector's Enter
    /// gesture's decision half. The TARGET is the SELECTED object
    /// (the outliner's stable id — the same target the parent field
    /// commits on; the D2 single-object view `service.object()` is
    /// the MACHINE's object alone). For the machine's own object the
    /// translation group keeps the M3 working-edit flow (the owner's
    /// ruling: the SAME operation a completed drag commits — one
    /// axis changes, the other two hold the working translation's
    /// values, and a value equal to the axis's current one is a
    /// no-op — no op, like a click). Every OTHER selection — and the
    /// ladder's step-2 groups on any selection — commits through the
    /// service's value ops directly (the journaled seam: there is no
    /// drag for that object/group, so there is no working state to
    /// hold: the value is durable the moment it commits, and the
    /// service's own bit-exact no-op law makes an equal-value commit
    /// append nothing). A typed refusal surfaces in the panel's
    /// error line through the screen's refusal slot.
    fn commit_numeric(&mut self, group: TransformGroup, axis: usize, value: f32) {
        // The inspector edits the SELECTED object; nothing selected
        // names the correction path exactly as the press does (the
        // entry cannot begin without a selection — the defensive
        // arm mirrors the parent field's own).
        let Some(id) = self.outliner.selected() else {
            self.refusal = Some("Select an object to edit its transform.".to_owned());
            return;
        };
        match group {
            TransformGroup::Translation if id == self.edit.held() => {
                let before = self.edit.translation();
                let mut after = before;
                after[axis] = value;
                // (The bit-exact move law, the #226 seam) A typed −0.0 over
                // a +0.0 axis is a REAL edit — the wire bits differ — so it
                // commits and records like any edit; an `f32 ==` that
                // equated the zeros would swallow it whole (no restore, no
                // history entry, no stale flag).
                if triples_bit_identical(&before, &after) {
                    return;
                }
                self.edit.restore(after);
                if let Err(error) = self.service.record_completed_edit(id, before, after) {
                    self.refusal = Some(error.to_string());
                }
                // M5 + the pr283 review's MEDIUM-1: the committed
                // numeric edit moves the working translation past
                // the placed composition whenever the edited object
                // is the composition's anchor or mesh-bearing (the
                // same staleness a committed drag sets).
                if self.moves_a_placed_pose(id) {
                    self.composition.stale = true;
                }
            }
            TransformGroup::Translation => {
                // A selected object the MACHINE does not hold (its
                // crate-ray picks the first object alone): no drag
                // exists for this object, so there is no working
                // state to hold — the numeric commit routes through
                // the service's value op, durable the moment it
                // commits (the step-2 groups' own law; the service's
                // no-op law owns the equal-value commit, and the
                // composition needs no staleness: it embeds only the
                // machine object's translation).
                let Some(object) = self.service.object_with(id).cloned() else {
                    self.refusal = Some(format!("the scene has no object with ID {id}"));
                    return;
                };
                let mut after = object.translation;
                after[axis] = value;
                if let Err(error) = self.service.move_object(id, after) {
                    self.refusal = Some(error.to_string());
                }
            }
            TransformGroup::Rotation | TransformGroup::Scale => {
                // GIZMO-2 (the working-triple unification): the HELD
                // object's numeric rotation/scale commits ride the
                // M3 working-edit flow — the restore seam writes the
                // working triple, ONE record mints, nothing is
                // durable until the save gesture (exactly the flow
                // the translation group always had; the stable-ID
                // unification's own shape — whichever object the
                // selection names is the working surface for EVERY
                // group). Every OTHER selection keeps the durable
                // value-op route (the service's own no-op law owns
                // the equal-value commit, and the accepted change
                // mints its own record — the non-held translation
                // commit's own law on the new triples). No
                // composition staleness either way: the placed
                // composition places meshes at TRANSLATION only
                // today (the recorded boundary — composing
                // rotation/scale into the placement is the TRS
                // escalation's subject).
                if id == self.edit.held() {
                    let before = if group == TransformGroup::Rotation {
                        self.edit.rotation()
                    } else {
                        self.edit.scale()
                    };
                    let mut after = before;
                    after[axis] = value;
                    // (The bit-exact move law, the #226 seam) A typed
                    // −0.0 over a +0.0 axis is a REAL edit — the wire
                    // bits differ — so it commits and records like
                    // any edit.
                    if triples_bit_identical(&before, &after) {
                        return;
                    }
                    if group == TransformGroup::Rotation {
                        self.edit.restore_rotation(after);
                        if let Err(error) =
                            self.service.record_completed_rotation(id, before, after)
                        {
                            self.refusal = Some(error.to_string());
                        }
                    } else {
                        // P0-EDITOR-2 PHASE 2 (the owner's item-4
                        // authorized shape — reject newly authored
                        // zero scale through all editing paths): a
                        // zero scale axis is the SINGULAR transform
                        // (the inverse-unavailable case every
                        // composed operation refuses on); the
                        // numeric door refuses it typed, the working
                        // state untouched (the last valid value
                        // holds — the repair is a nonzero value).
                        if value == 0.0 {
                            self.refusal = Some(
                                "a scale axis cannot be zero (the transform would be \
                                 singular) — set a nonzero value"
                                    .to_owned(),
                            );
                            return;
                        }
                        self.edit.restore_scale(after);
                        if let Err(error) = self.service.record_completed_scale(id, before, after) {
                            self.refusal = Some(error.to_string());
                        }
                    }
                    return;
                }
                let Some(mut object) = self.service.object_with(id).cloned() else {
                    self.refusal = Some(format!("the scene has no object with ID {id}"));
                    return;
                };
                let outcome = if group == TransformGroup::Rotation {
                    object.rotation[axis] = value;
                    self.service.set_object_rotation(id, object.rotation)
                } else {
                    object.scale[axis] = value;
                    self.service.set_object_scale(id, object.scale)
                };
                if let Err(error) = outcome.and_then(inspector_commit_result) {
                    self.refusal = Some(error.to_string());
                }
            }
        }
    }

    /// The selected transform group's current triple — the value the
    /// inspector's fields display and seed an entry from: the
    /// MACHINE's HELD object keeps the M3 WORKING translation while
    /// selected (live through a drag — the stable-ID unification:
    /// whichever object the selection names is the working surface);
    /// every other selection — and every rotation/scale read, which
    /// holds no working state — addresses the SELECTED object's
    /// DURABLE triple (the value a commit writes is the value the
    /// field shows; the machine's held object is the fallback when
    /// nothing is selected, the panel's hidden dead value).
    fn transform_values(&self, group: TransformGroup) -> [f32; 3] {
        let id = self.outliner.selected().unwrap_or(self.edit.held());
        let object = self.service.object_with(id);
        match group {
            TransformGroup::Translation if id == self.edit.held() => self.edit.translation(),
            TransformGroup::Translation => {
                object.map(|object| object.translation).unwrap_or([0.0; 3])
            }
            // GIZMO-2: the held object's rotation and scale read the
            // WORKING triples while selected (live through a ring or
            // scale gesture — the value a commit writes is the value
            // the field shows); every other selection reads the
            // durable triple.
            TransformGroup::Rotation if id == self.edit.held() => self.edit.rotation(),
            TransformGroup::Rotation => object.map(|object| object.rotation).unwrap_or([0.0; 3]),
            TransformGroup::Scale if id == self.edit.held() => self.edit.scale(),
            TransformGroup::Scale => object.map(|object| object.scale).unwrap_or([1.0; 3]),
        }
    }
}

impl Screen {
    fn text_field(&mut self) -> Option<&mut PathField> {
        match self {
            Self::Path { field, .. } | Self::Settings(field) => Some(field),
            _ => None,
        }
    }
}

struct Hub {
    screen: Screen,
    error: Option<String>,
    store: Result<PreferencesStore, String>,
    preferences: Preferences,
    preferences_error: Option<String>,
    pressed: Option<Action>,
    keyboard_focus: Option<FocusTarget>,
    hovered: Option<FocusTarget>,
    browse_requested: bool,
    /// GIZMO-2: the momentary Shift state (the snap toggle's
    /// modifier — the router tracks the Shift keys' edges and the
    /// hub re-syncs the machine's effective configuration on a
    /// change).
    shift_held: bool,
    quit: bool,
}

impl Hub {
    fn new(store: io::Result<PreferencesStore>) -> Self {
        let mut hub = Self {
            screen: Screen::Home,
            error: None,
            store: store.map_err(|error| error.to_string()),
            preferences: Preferences::default(),
            preferences_error: None,
            pressed: None,
            keyboard_focus: None,
            hovered: None,
            browse_requested: false,
            shift_held: false,
            quit: false,
        };
        hub.update_preferences(PreferencesStore::load);
        hub
    }

    fn apply(&mut self, action: Action) {
        let focus_scope = self.focus_scope();
        self.pressed = None;
        match (&self.screen, action) {
            (Screen::Home, Action::Choose(choice)) => {
                self.error = None;
                if choice == ProjectChoice::New {
                    self.update_preferences(PreferencesStore::load);
                }
                self.screen = Screen::Path {
                    choice,
                    field: PathField::default(),
                };
            }
            (Screen::Home, Action::ShowRecent) => {
                self.error = None;
                self.update_preferences(PreferencesStore::load);
                self.screen = Screen::Recent { page: 0 };
            }
            (Screen::Home, Action::ShowSettings) => {
                self.error = None;
                self.update_preferences(PreferencesStore::load);
                self.screen = Screen::Settings(PathField::default());
            }
            (Screen::Home, Action::ShowGuides) => {
                self.error = None;
                self.screen = Screen::Guides;
            }
            (_, Action::Browse) => self.browse_requested = true,
            (Screen::Path { .. }, Action::Confirm) => self.confirm_path(),
            (Screen::Recent { .. }, Action::OpenRecent(slot)) => {
                if let Some(path) = self.visible_recents().get(slot) {
                    let result = ProjectService::open(path);
                    self.opened_project(result);
                }
            }
            (Screen::Recent { .. }, Action::RemoveRecent(slot)) => self.remove_recent(slot),
            (Screen::Recent { .. }, Action::PreviousRecentPage) => self.recent_page(false),
            (Screen::Recent { .. }, Action::NextRecentPage) => self.recent_page(true),
            (Screen::Settings(_), Action::Confirm) => self.save_project_directory(),
            (Screen::Settings(_), Action::ResetProjectDirectory) => {
                self.set_project_directory(None)
            }
            (
                Screen::Path { .. } | Screen::Recent { .. } | Screen::Settings(_) | Screen::Guides,
                Action::Back,
            ) => {
                self.error = None;
                self.screen = Screen::Home;
            }
            (Screen::Project(_), Action::Close) => self.error = self.close_project().err(),
            (Screen::Project(_), Action::Save) => self.save_project(),
            (Screen::Project(_), Action::Play) => self.start_play(),
            (Screen::Project(_), Action::Pause) => self.toggle_play_pause(),
            (Screen::Project(_), Action::Step) => self.request_play_step(),
            (Screen::Project(_), Action::Stop) => self.stop_play(),
            (Screen::Project(_), Action::Import) => self.open_import_form(false),
            (Screen::Project(_), Action::ImportPusher) => self.open_import_form(true),
            (Screen::Project(_), Action::AssignCollider) => self.assign_collider(),
            (Screen::Project(_), Action::ConfirmImport) => {
                self.confirm_import(MAX_PREVIEW_VERTICES)
            }
            (Screen::Project(_), Action::CancelImport) => self.cancel_import(),
            (Screen::Project(_), Action::BindSign) => self.open_bind_form(),
            (Screen::Project(_), Action::ConfirmBind) => self.confirm_bind(),
            (Screen::Project(_), Action::CancelBind) => self.cancel_bind(),
            (Screen::Project(_), Action::CreateObject) => self.create_object(),
            (Screen::Project(_), Action::DuplicateObject) => self.duplicate_object(),
            (Screen::Project(_), Action::DeleteObject) => self.delete_object(),
            (Screen::Home | Screen::Project(_), Action::Quit) => self.quit = true,
            _ => {}
        }
        if self.focus_scope() != focus_scope {
            self.keyboard_focus = None;
            self.hovered = None;
        }
    }

    fn focus_scope(&self) -> (std::mem::Discriminant<Screen>, Option<PlayPhase>, bool) {
        let (phase, modal) = match &self.screen {
            Screen::Project(state) => (
                state.play.as_ref().map(PlaySession::phase),
                state.import.is_some() || state.bind.is_some(),
            ),
            _ => (None, false),
        };
        (std::mem::discriminant(&self.screen), phase, modal)
    }

    /// Whether a play session is live on the project screen.
    fn playing(&self) -> bool {
        matches!(&self.screen, Screen::Project(state) if state.play.is_some())
    }

    /// M4: starts the play session — the runtime instance derived at
    /// play-start from the authored scene (the PLAYER scenario, the
    /// reference room's player spawn). The never-fight contract
    /// gates the start exactly as undo/redo are gated: an in-flight
    /// drag owns the working translation and a live inspector entry
    /// owns the keyboard, so play REFUSES until the interaction ends
    /// (the refusal names the correction path in the error line).
    /// The session derives from the WORKING translation — the room
    /// the author sees is the room that plays.
    fn start_play(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if state.edit.drag_in_flight() {
            self.error = Some("Release the drag before playing.".to_owned());
            return;
        }
        if state.inspector.is_active() {
            self.error = Some("Commit or cancel the entry before playing.".to_owned());
            return;
        }
        // The pr283 review's MEDIUM-2: the emptied document names
        // the empty scene itself (never a phantom crate rendered
        // from a removed id).
        if state.edit.grounded() {
            self.error =
                Some("the empty scene holds no object to play — create an object first".to_owned());
            return;
        }
        // The runtime derives from the HELD object's COMPOSED world
        // pose (Phase 1, slice f — the room the author sees is the
        // room that plays, hierarchy included). A checked refusal names
        // the correction and leaves the authoring state and any prior
        // session untouched.
        let pose = state
            .current_translation(state.edit.held())
            .unwrap_or_else(|| state.edit.translation());
        match state.service.derive_scene_play_checked(
            state.edit.held(),
            pose,
            |id| state.current_translation(id),
            |id| state.current_transform(id),
        ) {
            Ok(play) => {
                state.play = Some(play.into_live_preview());
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    /// M4: toggles the play pause (the movement clock's freeze —
    /// paused frames advance nothing and discard their input; the
    /// freeze edge clears the driver's pending buffer).
    fn toggle_play_pause(&mut self) {
        if let Screen::Project(state) = &mut self.screen
            && let Some(play) = state.play.as_mut()
        {
            play.pause();
        }
    }

    /// M4: records the single-tick step request (the T key's
    /// decision half — the paused frame consumes it with the frame's
    /// intent; a running frame drops it, the live clock owns
    /// advancement).
    fn request_play_step(&mut self) {
        if let Screen::Project(state) = &mut self.screen
            && let Some(play) = state.play.as_mut()
        {
            play.request_step();
        }
    }

    /// M4: stops the play session. Dropping the instance IS the
    /// stop: the session held no authored state (the isolation is
    /// structural), so the authored room returns with its original
    /// state — the frozen editor surfaces resume exactly where they
    /// suspended.
    fn stop_play(&mut self) {
        if let Screen::Project(state) = &mut self.screen {
            state.play = None;
            self.error = None;
        }
    }

    /// GIZMO-2: sets the gizmo mode (the W/E/R keys' decision
    /// half). Refused while a gesture is in flight — the
    /// interaction in progress owns the working transform (the
    /// never-fight law's key half; the error line names the
    /// correction path, exactly the structural gestures' own
    /// refusal shape).
    fn set_gizmo_mode(&mut self, mode: GizmoMode) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if state.edit.drag_in_flight() {
            self.error = Some("Release or cancel the gesture before switching tools.".to_owned());
            return;
        }
        state.edit.set_gizmo_mode(mode);
        self.error = None;
    }

    /// GIZMO-2: toggles the gizmo frame between the world axes (the
    /// current behavior) and the selected object's LOCAL axes (the
    /// L key's decision half). THE STANDING TRS ESCALATION'S
    /// FAIL-CLOSED BOUNDARY: the local frame under an ancestor that
    /// rotates or scales cannot be derived without the deferred
    /// semantics (non-uniform scale, negative scale, shear,
    /// non-invertible parents — the Phase-1 ruling's explicit
    /// deferral, escalated with this landing), so the LOCAL frame
    /// REFUSES while any ancestor contributes anything but
    /// translation: the error line names the escalation and the
    /// world frame holds (never a silently wrong frame). A
    /// mid-gesture toggle refuses on the never-fight law (the
    /// gesture owns the working transform — and its frozen frame).
    fn toggle_gizmo_frame(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if state.edit.drag_in_flight() {
            self.error = Some("Release or cancel the gesture before switching frames.".to_owned());
            return;
        }
        if state.edit.gizmo_frame() == gizmo::GizmoFrame::Local {
            state.edit.set_gizmo_frame(gizmo::GizmoFrame::World);
            self.error = None;
            return;
        }
        let held = state.edit.held();
        if !state.edit.grounded() && !state.ancestors_translation_only(held) {
            self.error = Some(
                "The local frame under a rotated or scaled ancestor needs the deferred TRS \
                 semantics (escalated to the owner) — the world frame holds."
                    .to_owned(),
            );
            return;
        }
        state.edit.set_gizmo_frame(gizmo::GizmoFrame::Local);
        self.error = None;
    }

    /// GIZMO-2: cycles the current gizmo mode's snap step (the
    /// Comma/Period keys' decision half) through the mode's
    /// deterministic ladder — the OFF rung included — persisting
    /// the choice through the preferences store (the per-user
    /// configuration surface) and syncing the machine's effective
    /// configuration. A mid-gesture cycle refuses on the
    /// never-fight law (the snap the gesture started with is the
    /// snap it ends with).
    fn cycle_gizmo_snap(&mut self, up: bool) {
        let Screen::Project(state) = &self.screen else {
            return;
        };
        if state.edit.drag_in_flight() {
            self.error = Some("Release or cancel the gesture before changing snapping.".to_owned());
            return;
        }
        let mode = state.edit.gizmo_mode();
        let current = match mode {
            GizmoMode::Translate => self.preferences.snap_translation(),
            GizmoMode::Rotate => self.preferences.snap_rotation(),
            GizmoMode::Scale => self.preferences.snap_scale(),
        };
        let next = super::preferences::next_snap_step(mode, current, up);
        if self.update_preferences(|store| store.set_snap_step(mode, next)) {
            self.error = None;
        }
        self.sync_gizmo_snap();
    }

    /// GIZMO-2: syncs the machine's effective snap configuration
    /// from the persisted preferences and the momentary Shift
    /// toggle (called at project open, preference changes, and
    /// Shift edges — the machine never reads the store itself).
    fn sync_gizmo_snap(&mut self) {
        let snap = SnapConfig {
            translation: self.preferences.snap_translation(),
            rotation_degrees: self.preferences.snap_rotation(),
            scale: self.preferences.snap_scale(),
            invert: self.shift_held,
        };
        if let Screen::Project(state) = &mut self.screen {
            state.edit.set_snap(snap);
        }
    }

    /// GIZMO-2: records the momentary Shift state (the snap
    /// toggle's modifier — Shift held during a drag inverts the
    /// configured snap for that drag, live) and re-syncs the
    /// machine's configuration when it changes.
    fn set_shift_held(&mut self, held: bool) {
        if self.shift_held != held {
            self.shift_held = held;
            self.sync_gizmo_snap();
        }
    }

    /// Phase 1 (a): creates one object through the editor — the New
    /// Object gesture. The object names itself by the id the mint
    /// will carry (the outliner's label and the save format's
    /// identity agree from birth) and spawns at the deterministic
    /// compass point that id names (exact f32 arithmetic, no libm —
    /// the determinism law on a spawn position). The create SELECTS
    /// the new object in both places (the outliner slot and the
    /// machine retarget — the stable-ID unification), so the author
    /// lands ready to transform it. Refused while a drag is in
    /// flight (the gesture owns the working translation) or while
    /// the play/import surfaces own the screen (the never-fight
    /// halves); a typed refusal (the count ceiling) surfaces in the
    /// error line having appended nothing.
    fn create_object(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if let Some(error) = structural_edit_refusal(state) {
            self.error = Some(error.to_owned());
            return;
        }
        let id = state.service.next_object_id();
        let translation = spawn_translation(id);
        match state
            .service
            .create_object(format!("Object {id}"), translation)
        {
            Ok(minted) => {
                state.outliner.select(minted);
                if let Some(object) = state.service.object_with(minted) {
                    state.edit.select_object(
                        minted,
                        object.translation,
                        object.rotation,
                        object.scale,
                    );
                    if let Err(error) = state.service.record_created(object.clone()) {
                        state.refusal = Some(error.to_string());
                    }
                }
                // P0-EDITOR-2 (E): the create's selection change
                // revalidates the local frame against the mint's
                // (root) ancestry.
                state.revalidate_local_frame();
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    /// Phase 1 (a): duplicates the SELECTED object — the structural
    /// copy gesture. The copy carries the source's whole value (the
    /// owner's 2026-12-15 ruling: the name stays verbatim, stable
    /// ids are the authoritative identity) and spawns beside its
    /// source (a fixed diagonal offset — exact f32 addition, so the
    /// copy is VISIBLY distinct and pickable beside the original,
    /// never an unpickable coincidence). The duplicate SELECTS the
    /// copy (both places), and the placed-mesh composition goes
    /// stale (the copy's references widen the union the composition
    /// places).
    fn duplicate_object(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if let Some(error) = structural_edit_refusal(state) {
            self.error = Some(error.to_owned());
            return;
        }
        let Some(id) = state.outliner.selected() else {
            self.error = Some("Select an object to duplicate.".to_owned());
            return;
        };
        if let Err(why) = state.check_duplicate_preview(id, MAX_PREVIEW_VERTICES) {
            self.error = Some(why);
            return;
        }
        // The copy spawns beside its source (a fixed diagonal offset
        // — exact f32 addition, so the copy is VISIBLY distinct and
        // pickable beside the original, never an unpickable
        // coincidence), riding the structural op as ONE journaled
        // revision (the same shape create's spawn translation
        // carries). P0-EDITOR-2: the offset addresses the source's
        // VISIBLE local (its working or stashed pending translation
        // — the pose the author sees), never the durable pose the
        // selection cannot see.
        let translation = state.visible_local(id).unwrap_or([0.0; 3]);
        let translation = [
            translation[0] + DUPLICATE_SPAWN_OFFSET[0],
            translation[1] + DUPLICATE_SPAWN_OFFSET[1],
            translation[2] + DUPLICATE_SPAWN_OFFSET[2],
        ];
        match state.service.duplicate_object(id, translation) {
            Ok(minted) => {
                state.outliner.select(minted);
                if let Some(object) = state.service.object_with(minted) {
                    state.edit.select_object(
                        minted,
                        object.translation,
                        object.rotation,
                        object.scale,
                    );
                    if let Err(error) = state.service.record_created(object.clone()) {
                        state.refusal = Some(error.to_string());
                    }
                }
                // P0-EDITOR-2 (E): the duplicate's selection change
                // revalidates the local frame (the copy inherits the
                // source's parent edge).
                state.revalidate_local_frame();
                state.composition.stale = true;
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    /// Phase 1 (a): deletes the SELECTED object — the structural
    /// removal gesture. An object another object PARENTS TO refuses
    /// (the wire's own in-use law — the error line names the
    /// detach-first correction path); a successful removal clears
    /// the selection and retargets the machine to the first
    /// remaining object (clean, unselected — the next pick or row
    /// press selects it), and the emptied document leaves the
    /// machine inert: no object renders or picks, so delete-to-empty
    /// is honest. The placed-mesh composition goes stale (the
    /// removed object's references leave the union).
    fn delete_object(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if let Some(error) = structural_edit_refusal(state) {
            self.error = Some(error.to_owned());
            return;
        }
        let Some(id) = state.outliner.selected() else {
            self.error = Some("Select an object to delete.".to_owned());
            return;
        };
        match state.service.remove_object(id) {
            Ok(removed) => {
                // P0-EDITOR-2: the removed object's pending entry
                // dies with it (BEFORE the displacement retarget —
                // the retarget stashes only a live object's working
                // state), and a held machine on the removed id
                // resets to its saved baseline for the same reason.
                state.edit.forget_object(id);
                state.outliner.displace();
                match state.service.objects().first() {
                    Some(first) => {
                        state.edit.retarget(
                            first.id,
                            first.translation,
                            first.rotation,
                            first.scale,
                        );
                    }
                    // The pr283 review's MEDIUM-2: delete-to-empty
                    // GROUNDS the machine (never the removed id —
                    // the save/play gestures take the
                    // empty-scene-explicit refusals, no phantom
                    // crate).
                    None => state.edit.ground(),
                }
                if let Err(error) = state.service.record_removed(removed) {
                    state.refusal = Some(error.to_string());
                }
                // P0-EDITOR-2 (E): the delete's displacement retarget
                // revalidates the local frame.
                state.revalidate_local_frame();
                state.composition.stale = true;
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn text(&mut self, text: &str) {
        // M3: an active inspector entry takes the project screen's
        // text (the raw-event path the hub's fields already use —
        // exact key/text interleaving; the refusal surfaces in the
        // error line).
        if let Screen::Project(state) = &mut self.screen
            && state.inspector.is_active()
        {
            self.error = state.inspector.type_text(text).err().map(str::to_owned);
            return;
        }
        if !self.path_focused() {
            return;
        }
        // M5: the live import form takes it next (the same
        // raw-event path).
        if let Screen::Project(state) = &mut self.screen
            && let Some(field) = state.import.as_mut()
        {
            self.error = field.insert(text).err().map(str::to_owned);
            return;
        }
        // EXPERIENCE-CONNECT: the live bind form takes it next (the
        // same modal raw-event path).
        if let Screen::Project(state) = &mut self.screen
            && let Some(field) = state.bind.as_mut()
        {
            self.error = field.insert(text).err().map(str::to_owned);
            if self.error.is_none()
                && let Some(presets) = &mut state.bind_presets
            {
                presets.selected = None;
            }
            return;
        }
        if let Some(field) = self.screen.text_field() {
            self.error = field.insert(text).err().map(str::to_owned);
        }
    }

    /// One raw key's ROUTE (M3 makes the whole key path a pure
    /// decision the batteries drive directly; [`Self::key`] performs
    /// only the shell drives it names). The order is the
    /// never-fight contract: an ACTIVE INSPECTOR ENTRY owns the
    /// keyboard — button shortcuts (an S typed into a field must
    /// not Save), undo/redo, and the path fields all suspend until
    /// it commits or cancels — then the button lookup, then the
    /// project screen's undo/redo shortcuts, then the path fields'
    /// own editing keys.
    fn key_route(&mut self, key: Keycode, shortcut: bool, repeat: bool) -> KeyRoute {
        if let Screen::Project(state) = &mut self.screen
            && state.inspector.is_active()
        {
            return match (key, shortcut) {
                (Keycode::Return | Keycode::KpEnter, _) if !repeat => KeyRoute::CommitEntry,
                (Keycode::Escape, _) => KeyRoute::CancelEntry,
                (Keycode::A, true) => {
                    state.inspector.select_whole_draft();
                    KeyRoute::Entry
                }
                (Keycode::V, true) if !repeat => KeyRoute::PasteEntry,
                (Keycode::Backspace | Keycode::Delete, _) => {
                    state.inspector.delete(key == Keycode::Backspace);
                    self.error = None;
                    KeyRoute::Entry
                }
                (Keycode::Left | Keycode::Right | Keycode::Home | Keycode::End, _) => {
                    state.inspector.move_caret(key);
                    KeyRoute::Entry
                }
                _ => KeyRoute::Entry,
            };
        }
        // M5: the live import form owns the keyboard — the modal
        // sub-state (the same never-fight shape a live inspector
        // entry takes): Enter confirms and Esc cancels through the
        // form's own button table, Ctrl+V pastes a path, the
        // editing keys work, and every other key routes into the
        // draft (button shortcuts, undo/redo, and play all
        // suspend — the form is the screen).
        if let Screen::Project(state) = &mut self.screen
            && let Some(field) = state.import.as_mut()
        {
            return match (key, shortcut) {
                (Keycode::Return | Keycode::KpEnter, _) if !repeat => {
                    KeyRoute::Action(Action::ConfirmImport)
                }
                (Keycode::F3, _) if !repeat => KeyRoute::Action(Action::Browse),
                (Keycode::Escape, _) => KeyRoute::Action(Action::CancelImport),
                (Keycode::A, true) => {
                    field.select_all = true;
                    KeyRoute::ImportEntry
                }
                (Keycode::V, true) if !repeat => KeyRoute::PastePath,
                (Keycode::Backspace | Keycode::Delete, _) => {
                    field.delete(key == Keycode::Backspace);
                    self.error = None;
                    KeyRoute::ImportEntry
                }
                (Keycode::Left | Keycode::Right | Keycode::Home | Keycode::End, _) => {
                    field.move_caret(key);
                    KeyRoute::ImportEntry
                }
                _ => KeyRoute::ImportEntry,
            };
        }
        // EXPERIENCE-CONNECT: the live bind form owns the keyboard —
        // the same modal shape (Enter binds through the shared
        // command, Esc cancels, Ctrl+V pastes an identity, the
        // editing keys work; button shortcuts, undo/redo, and the
        // transform keys all suspend — a B typed into the field is a
        // draft character, never a re-open). No Browse: the identity
        // is typed or pasted, never a file.
        if let Screen::Project(state) = &mut self.screen
            && state.bind.is_some()
        {
            if matches!(key, Keycode::Up | Keycode::Down) && !repeat {
                state.navigate_bind_presets(key == Keycode::Down);
                self.error = None;
                return KeyRoute::BindEntry;
            }
            if let Some(field) = state.bind.as_mut() {
                return match (key, shortcut) {
                    (Keycode::Return | Keycode::KpEnter, _) if !repeat => {
                        KeyRoute::Action(Action::ConfirmBind)
                    }
                    (Keycode::Escape, _) => KeyRoute::Action(Action::CancelBind),
                    (Keycode::A, true) => {
                        field.select_all = true;
                        KeyRoute::BindEntry
                    }
                    (Keycode::V, true) if !repeat => KeyRoute::PastePath,
                    (Keycode::Backspace | Keycode::Delete, _) => {
                        field.delete(key == Keycode::Backspace);
                        if let Some(presets) = &mut state.bind_presets {
                            presets.selected = None;
                        }
                        self.error = None;
                        KeyRoute::BindEntry
                    }
                    (Keycode::Left | Keycode::Right | Keycode::Home | Keycode::End, _) => {
                        field.move_caret(key);
                        KeyRoute::BindEntry
                    }
                    _ => KeyRoute::BindEntry,
                };
            }
        }
        if !shortcut && !repeat && key == Keycode::F8 && matches!(self.screen, Screen::Project(_)) {
            return KeyRoute::ToggleShadows;
        }
        let action = if repeat {
            None
        } else {
            self.buttons()
                .find(|button| {
                    button.key == key || button.key == Keycode::Return && key == Keycode::KpEnter
                })
                .map(|button| button.action)
        };
        if let Some(action) = action {
            return KeyRoute::Action(action);
        }
        // GIZMO-2: the project screen's transform-tool keys — W/E/R
        // (the gizmo modes), L (the world/local frame), and
        // Comma/Period (the current mode's snap-step ladder, down
        // and up). PLAIN keys, never shortcuts (Ctrl+W and friends
        // stay the platform's), no repeats, and never while a play
        // session owns the screen (the never-fight contract's play
        // half — the play surface owns the keyboard); an active
        // inspector entry or the live import form already returned
        // above (their own key halves — a W typed into a field is a
        // draft character, never a mode change).
        if !shortcut
            && !repeat
            && let Screen::Project(state) = &self.screen
            && state.play.is_none()
        {
            match key {
                Keycode::K => return KeyRoute::Action(Action::ImportPusher),
                Keycode::G => return KeyRoute::Action(Action::AssignCollider),
                Keycode::W => return KeyRoute::GizmoTranslate,
                Keycode::E => return KeyRoute::GizmoRotate,
                Keycode::R => return KeyRoute::GizmoScale,
                Keycode::L => return KeyRoute::GizmoFrame,
                Keycode::Comma => return KeyRoute::GizmoSnapStep(false),
                Keycode::Period => return KeyRoute::GizmoSnapStep(true),
                _ => {}
            }
        }
        // M3: the project screen's undo/redo — Ctrl+Z / Ctrl+Y, the
        // authoring convention. The screen's own methods refuse
        // while a drag is in flight (the interaction in progress
        // owns the working translation); an empty history or a
        // cleared branch is a silent no-op, like every other
        // keyless gesture. M4: each gesture is a JOURNALED
        // transaction (the inverse/forward re-commit through
        // `ProjectService::apply_edit` — see `ProjectScreen::undo`), and
        // the history is FROZEN while a play session is live (the
        // play surface owns the keyboard — undo through a frozen
        // edit machine would be a never-fight violation), so the
        // arm gates on the session too.
        if shortcut && matches!(self.screen, Screen::Project(_)) && !self.playing() {
            match key {
                Keycode::Z if !repeat => return KeyRoute::Undo,
                Keycode::Y if !repeat => return KeyRoute::Redo,
                _ => {}
            }
        }
        let Some(field) = self.screen.text_field() else {
            return KeyRoute::None;
        };
        match (key, shortcut) {
            (Keycode::A, true) => {
                field.select_all = true;
                KeyRoute::None
            }
            (Keycode::V, true) if !repeat => KeyRoute::PastePath,
            (Keycode::Backspace | Keycode::Delete, _) => {
                field.delete(key == Keycode::Backspace);
                self.error = None;
                KeyRoute::None
            }
            (Keycode::Left | Keycode::Right | Keycode::Home | Keycode::End, _) => {
                field.move_caret(key);
                KeyRoute::None
            }
            _ => KeyRoute::None,
        }
    }

    /// Complete a routed key while its position in the shell's event stream is known.
    fn drive_key(
        &mut self,
        route: KeyRoute,
        input: &mut InputState,
        clipboard_text: &impl Fn() -> Result<String, String>,
    ) {
        match route {
            KeyRoute::Action(action) => self.apply(action),
            KeyRoute::ToggleShadows => {
                if let Screen::Project(state) = &mut self.screen {
                    state.preview_shadows = !state.preview_shadows;
                }
            }
            KeyRoute::ActivateOutliner(index) => {
                self.drive_project_press(None, Some(index), None, false, input);
            }
            KeyRoute::ActivateGroup(group) => {
                self.drive_project_press(None, None, Some(group), false, input);
            }
            KeyRoute::ActivateAxis(axis) => {
                self.drive_project_press(Some(axis), None, None, false, input);
            }
            KeyRoute::ActivateParent => {
                self.drive_project_press(None, None, None, true, input);
            }
            KeyRoute::CommitEntry => {
                self.commit_inspector_entry();
                if !self.inspector_active() {
                    input.end_interaction(inspector::INSPECTOR);
                    input.set_focus_owner(Some(edit::VIEWPORT));
                }
            }
            KeyRoute::CancelEntry => {
                self.cancel_inspector_entry();
                input.set_focus_owner(Some(edit::VIEWPORT));
            }
            KeyRoute::PastePath => match clipboard_text() {
                Ok(text) => self.text(clipboard_path(&text)),
                Err(error) => self.error = Some(format!("Clipboard unavailable. {error}")),
            },
            KeyRoute::PasteEntry => match clipboard_text() {
                Ok(text) => self.text(&text),
                Err(error) => self.error = Some(format!("Clipboard unavailable. {error}")),
            },
            KeyRoute::Undo => {
                // The screen's journaled-inverse decision; the
                // (practically unreachable — the crossing lock
                // holds the store for the project's whole life)
                // typed refusal surfaces in the error line with the
                // op retained.
                if let Screen::Project(state) = &mut self.screen
                    && !state.undo()
                    && let Some(error) = state.take_refusal()
                {
                    self.error = Some(error);
                }
            }
            KeyRoute::Redo => {
                if let Screen::Project(state) = &mut self.screen
                    && !state.redo()
                    && let Some(error) = state.take_refusal()
                {
                    self.error = Some(error);
                }
            }
            KeyRoute::GizmoTranslate => self.set_gizmo_mode(gizmo::GizmoMode::Translate),
            KeyRoute::GizmoRotate => self.set_gizmo_mode(gizmo::GizmoMode::Rotate),
            KeyRoute::GizmoScale => self.set_gizmo_mode(gizmo::GizmoMode::Scale),
            KeyRoute::GizmoFrame => self.toggle_gizmo_frame(),
            KeyRoute::GizmoSnapStep(up) => self.cycle_gizmo_snap(up),
            KeyRoute::Entry | KeyRoute::ImportEntry | KeyRoute::BindEntry | KeyRoute::None => {}
        }
    }

    fn drive_project_press(
        &mut self,
        field: Option<usize>,
        row: Option<usize>,
        group: Option<TransformGroup>,
        parent: bool,
        input: &mut InputState,
    ) {
        let had_entry = self.inspector_active();
        match self.project_press(field, row, group, parent) {
            ProjectPress::BeginEntry => {
                input.set_focus_owner(Some(inspector::INSPECTOR));
                input.begin_interaction(inspector::INSPECTOR);
            }
            ProjectPress::EndEntry => input.set_focus_owner(Some(edit::VIEWPORT)),
            ProjectPress::Hud if had_entry && !self.inspector_active() => {
                input.set_focus_owner(Some(edit::VIEWPORT));
            }
            ProjectPress::Hud | ProjectPress::Viewport => {}
        }
    }

    /// Commits the active inspector entry — the Enter gesture's
    /// decision half (drive_key performs the shell drives around it;
    /// the batteries drive this directly). An invalid draft refuses
    /// — the correction path: the entry stays live and the last
    /// valid value holds — with the error line naming the field.
    /// The commit routes by the entry's kind: the parent id-entry
    /// (the ladder's step 3) commits through the service's parent
    /// value op on the SELECTED object — the service's own no-op
    /// law owns the equal-value decision (never a local
    /// pre-suppression: a v1-head equal-value set is a REAL
    /// revision), and a typed refusal — dangling, self, cycle —
    /// surfaces in the error line exactly as a transform refusal
    /// does; the numeric entries route by the panel's selected
    /// transform group (the ladder's step 2): the translation group
    /// keeps the M3 working-edit flow, the rotation and scale
    /// groups commit through the service's value ops.
    fn commit_inspector_entry(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if state.inspector.parent_active() {
            let Some(parent) = state.inspector.commit_parent() else {
                self.error =
                    Some("Enter the parent's ID digits, or leave it empty for a root.".to_owned());
                return;
            };
            let Some(id) = state.outliner.selected() else {
                state.inspector.end();
                self.error = Some("Select an object to edit its transform.".to_owned());
                return;
            };
            state.inspector.end();
            // The op record's BEFORE half (the ruling's requirements
            // 1+2, + P0-EDITOR-2 B): the parent ref and the VISIBLE
            // local triple as they stand — the pose the author sees
            // (working or stashed pending), captured BEFORE the op
            // applies, so the undo restores exactly it.
            let durable_before = state.service.object_with(id).cloned();
            let visible_before = state.visible_local(id);
            let visible_locals = state.visible_locals_for_reparent(id);
            // The refused-append mapping (P0 D2): the value op carries
            // a refused or uncertain append as `Ok(SaveOutcome)` with
            // NON-ACCEPTED durability — checking only the `Err`
            // channel left the FIRST stale-parent rejection silent
            // (the field looked accepted while the transaction
            // refused). The shared inspector mapping refuses both
            // outcomes with their own messages, exactly as the
            // numeric fields' commits do.
            let outcome = state
                .service
                .set_object_parent_over(id, parent, &visible_locals);
            match outcome {
                Err(error) => state.refusal = Some(error.to_string()),
                Ok(save) if !save.changed => {
                    // The same-parent identity no-op (the FA-24 law):
                    // nothing appended, nothing installed — the
                    // working state (held or stashed) is untouched
                    // (P0-EDITOR-2: a refresh from the durable object
                    // would clobber a pending edit and a whole
                    // mark_saved would lie clean over one).
                }
                Ok(save) => {
                    if let Err(error) = inspector_commit_result(save) {
                        state.refusal = Some(error.to_string());
                    } else if let Some(before) = durable_before
                        && before.parent != parent
                    {
                        // The accepted op: mint the ONE atomic reversible
                        // record (before/after parent refs + EXACT
                        // before/after local triples — the 2026-12-15
                        // ruling's requirements 1+2; the before-half is
                        // the VISIBLE local, so the undo restores the
                        // pose the author saw) and refresh the working
                        // state when the edited object is observable.
                        let after = state.service.object_with(id).cloned();
                        if let Some(after) = after {
                            if let Err(error) = state.service.record_reparent(
                                id,
                                before.parent,
                                parent,
                                visible_before.unwrap_or(before.translation),
                                after.translation,
                            ) {
                                state.refusal = Some(error.to_string());
                            }
                            if id == state.edit.held() {
                                // The machine follows the recomputed
                                // local; the TRANSLATION baseline alone
                                // clears (the op made it durable) — a
                                // pending rotation or scale keeps its
                                // own honest dirty state.
                                state.edit.restore(after.translation);
                                state.edit.mark_translation_saved();
                            } else if let Some((_, rotation, scale)) = state.edit.pending_entry(id)
                            {
                                // A stashed object's entry follows the
                                // recomputed local; an entry that no
                                // longer differs from the durable
                                // document retires.
                                let translation = after.translation;
                                let retired = state.service.object_with(id).is_some_and(|object| {
                                    triples_bit_identical(&object.translation, &translation)
                                        && triples_bit_identical(&object.rotation, &rotation)
                                        && triples_bit_identical(&object.scale, &scale)
                                });
                                if retired {
                                    state.edit.forget_pending(id);
                                } else {
                                    state.edit.upsert_pending(id, translation, rotation, scale);
                                }
                            }
                        }
                        // The reparent moved the object's composed WORLD
                        // pose's chain (and every descendant's) — the placed
                        // meshes re-place on the next compose.
                        state.composition.stale = true;
                        // P0-EDITOR-2 (E): the ancestry changed — the
                        // local frame revalidates against it.
                        state.revalidate_local_frame();
                    }
                }
            }
            self.error = state.take_refusal();
            return;
        }
        let Some(value) = state.inspector.commit_value() else {
            self.error = Some(format!(
                "Enter one finite number for {}.",
                AXIS_NAMES[state.inspector.axis()]
            ));
            return;
        };
        let axis = state.inspector.axis();
        let group = state.inspector.group();
        state.inspector.end();
        state.commit_numeric(group, axis, value);
        self.error = state.take_refusal();
    }

    /// Cancels the active inspector entry — the Esc and click-away
    /// gesture's decision half: the draft discards (never a
    /// surprise commit) and the last valid value holds.
    fn cancel_inspector_entry(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        state.inspector.end();
        self.error = None;
    }

    /// One project-screen pointer PRESS decision (M3): which panel
    /// state the press changes and which shell drive the loop must
    /// perform around it. `field`/`row`/`group`/`parent` are the
    /// layout's hit-test results at the press (the view owns the
    /// geometry; this is the decision). The press cases, in order:
    /// a press inside the ACTIVE field keeps the entry (consumed);
    /// a press anywhere else ends it first (the draft discards,
    /// then the press routes on — a GROUP-SELECTOR slot does
    /// exactly this and then switches the triple the fields
    /// address, the ladder's step 2); a field press begins an
    /// entry when an object is selected (nothing selected names
    /// the correction path instead), seeded from the selected
    /// group's current triple; a PARENT-field press begins the
    /// parent id-entry (the ladder's step 3), seeded from the
    /// selected object's durable parent; a row press selects the
    /// row's object (the sync ruling's panel half — the row's
    /// stable id through the derived forest order); anything else
    /// belongs to the viewport.
    fn project_press(
        &mut self,
        field: Option<usize>,
        row: Option<usize>,
        group: Option<TransformGroup>,
        parent: bool,
    ) -> ProjectPress {
        let Screen::Project(state) = &mut self.screen else {
            unreachable!("project_press runs only on the project screen");
        };
        // M4: the play surface owns the pointer while a session is
        // live — the editor panels are inert (no entry begins, no
        // row selects; the press is consumed exactly as a HUD press
        // is). The never-fight contract's play half.
        if state.play.is_some() {
            return ProjectPress::Hud;
        }
        // M5: the live import form owns the pointer too — the modal
        // sub-state (the play surface's own shape): no entry begins,
        // no row selects, the press is consumed. The form ends
        // through its keys (Enter imports, Esc cancels), never a
        // surprise.
        if state.import.is_some() {
            return ProjectPress::Hud;
        }
        // EXPERIENCE-CONNECT: the live bind form owns the pointer
        // too — same modal shape (the form ends through its keys,
        // never a surprise).
        if state.bind.is_some() {
            return ProjectPress::Hud;
        }
        // The active entry first: a press inside its own field keeps
        // it (consumed); a press anywhere else ends it (the draft
        // discards — never a surprise commit) and the press routes
        // on to whatever it landed on.
        let mut ended = false;
        if state.inspector.is_active() {
            let kept = if state.inspector.parent_active() {
                parent
            } else {
                field == Some(state.inspector.axis()) && !parent
            };
            if kept {
                return ProjectPress::Hud;
            }
            state.inspector.end();
            ended = true;
        }
        // A group-selector press switches the triple the fields
        // address (the ladder's step 2) — the inspector's own
        // click-away law already ended any live entry above.
        if let Some(group) = group {
            state.inspector.select_group(group);
            self.error = None;
            return ProjectPress::Hud;
        }
        // A field press begins an entry — the inspector edits the
        // SELECTED object; nothing selected names the correction
        // path instead of a dead field.
        if let Some(axis) = field {
            if state.outliner.selected().is_none() {
                self.error = Some("Select an object to edit its transform.".to_owned());
                return ProjectPress::Hud;
            }
            state
                .inspector
                .begin(axis, state.transform_values(state.inspector.group()));
            self.error = None;
            return ProjectPress::BeginEntry;
        }
        // The parent id-entry's press (the ladder's step 3): the
        // panel's first non-f32 field — begins the parent entry on
        // the SELECTED object, seeded from its durable parent (the
        // empty form for a root). Nothing selected names the
        // correction path exactly as a numeric field does.
        if parent {
            let Some(id) = state.outliner.selected() else {
                self.error = Some("Select an object to edit its transform.".to_owned());
                return ProjectPress::Hud;
            };
            let durable = state
                .service
                .object_with(id)
                .and_then(|object| object.parent);
            state.inspector.begin_parent(durable);
            self.error = None;
            return ProjectPress::BeginEntry;
        }
        // A row press selects the row's object in BOTH places (the
        // sync ruling's panel half — the stable-ID unification, the
        // Phase-1 lift): the row's STABLE ID through the derived
        // forest order retargets the machine to that object (the
        // working-translation surface loads from its durable value,
        // clean — the drag, the numeric fields, and the save gesture
        // all address the selected object from here). The selection
        // identity is the save format's own, so it survives any
        // reorder. A drag in flight owns the working translation:
        // the slot selects alone and the retarget waits for the next
        // edge (the machine's own never-fight law).
        if let Some(index) = row {
            let Some(id) = row_id(state.service.objects(), index) else {
                return ProjectPress::Hud;
            };
            state.outliner.select(id);
            if let Some(object) = state.service.object_with(id) {
                state
                    .edit
                    .select_object(id, object.translation, object.rotation, object.scale);
            }
            // P0-EDITOR-2 (E): the row's selection change
            // revalidates the local frame against the row's object
            // ancestry.
            state.revalidate_local_frame();
            self.error = None;
            return ProjectPress::Hud;
        }
        if ended {
            ProjectPress::EndEntry
        } else {
            ProjectPress::Viewport
        }
    }
}

/// One project-screen pointer press's shell drive (M3): what the
/// loop must drive through `ShellApp` around the decision
/// [`Hub::project_press`] already made. The STATE changes are done;
/// these are the m2b focus-arbitration drives only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectPress {
    /// A field press began a numeric entry: the inspector takes
    /// focus ownership and the ONE pending interaction (a drag and
    /// a text field never fight).
    BeginEntry,
    /// A press outside the active field ended it: the ownership
    /// transfer back to the viewport displaces the pending entry —
    /// exactly one m2b cancel edge (the machine has no drag in
    /// flight to restore; the edge is a no-op there).
    EndEntry,
    /// The press belongs to a HUD surface (the active field's own
    /// rect, a row, an unselected-object field press): consumed, no
    /// drive.
    Hud,
    /// The press belongs to the viewport: the machine picks.
    Viewport,
}

/// One raw key's route (M3): the pure decision [`Hub::key_route`]
/// returns and [`Hub::drive_key`] drives. The variants the batteries
/// assert directly; the shell drives live only in the wrapper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyRoute {
    ToggleShadows,
    /// Apply a button action (the button lookup's result).
    Action(Action),
    ActivateOutliner(usize),
    ActivateGroup(TransformGroup),
    ActivateAxis(usize),
    /// Enter/Space on the parent id-entry's focus (the ladder's
    /// step 3): begin the parent entry.
    ActivateParent,
    /// Enter: commit the active inspector entry.
    CommitEntry,
    /// Esc: cancel the active inspector entry.
    CancelEntry,
    /// Ctrl+V into the path field (Explorer's quoted paths strip).
    PastePath,
    /// Ctrl+V into the active inspector entry (raw — the commit
    /// parse validates).
    PasteEntry,
    /// Ctrl+Z: one undo step on the project screen.
    Undo,
    /// Ctrl+Y: one redo step on the project screen.
    Redo,
    /// GIZMO-2 — W: the translate gizmo mode.
    GizmoTranslate,
    /// GIZMO-2 — E: the rotate gizmo mode.
    GizmoRotate,
    /// GIZMO-2 — R: the scale gizmo mode.
    GizmoScale,
    /// GIZMO-2 — L: the world/local frame toggle.
    GizmoFrame,
    /// GIZMO-2 — Comma/Period: cycle the current gizmo mode's snap
    /// step (down/up the mode's ladder, the OFF rung included).
    GizmoSnapStep(bool),
    /// The active inspector entry consumed the key (a draft edit):
    /// button shortcuts and undo/redo are SUSPENDED — the
    /// never-fight contract's key half.
    Entry,
    /// M5: the live import form consumed the key (a draft edit):
    /// button shortcuts, undo/redo, and play all SUSPEND — the
    /// never-fight contract's import half (the form owns the
    /// keyboard exactly as a live inspector entry does).
    ImportEntry,
    /// EXPERIENCE-CONNECT: the live bind form consumed the key (a
    /// draft edit) — the same modal key half as the import form.
    BindEntry,
    /// Nothing to do.
    None,
}
