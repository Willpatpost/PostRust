//! Authoring commands and reversible edits. The service owns every durable append.
#[cfg(feature = "presentation")]
use super::HistoryOutcome;
use super::{EditOp, EditOutcome, ProjectService, SaveOutcome, ServiceError, ServiceResult};
#[cfg(feature = "presentation")]
use crate::app::ops::SceneOp;
use crate::app::scene::{
    AssetKind, AssetRef, SceneDefinition, SceneObject, composed_winding_sign,
    composed_world_translation_over, triples_bit_identical,
};
// N2 (handoff-21814363): the append receipt is no longer a
// presentation-only concern — the structural inner paths carry it
// in every composition the service compiles in.
use engine_persist::AppendOutcome;

/// The reparent's world-preservation tolerance (the owner's
/// 2026-12-15 ruling, requirement 8 — the deterministic policy
/// PROPOSED for ratification): the recomputed local's round trip
/// through the new chain must land within this per-axis distance of
/// the old composed world, else the op refuses TYPED before
/// mutation. The bound is on the ERROR, never on coordinates; the
/// measured boundary and the proposal live in DECISIONS
/// (#author1-phase-1).
pub(super) const REPARENT_WORLD_TOLERANCE: f32 = 1e-3;

/// The members of the subtree rooted at `id` — the object and every
/// descendant (P0-EDITOR-2 D, the reparent tolerance's scope): the
/// objects whose composed worlds the parent edge moves. The walk is
/// the admission's own marking shape over the id-sorted collection
/// — each pass adopts the children of the members already adopted
/// (bounded by the object-count ceiling and the forest depth, at
/// the EVENT rate of the one reparent gesture; the members list is
/// canonical by construction, adoption order = id-sorted document
/// order, deterministic on every platform).
fn subtree_members(objects: &[SceneObject], root: u64) -> Vec<u64> {
    let mut members = vec![root];
    // Each pass adopts the children of every adopted member; the
    // loop runs at most the forest's depth times (the admission's
    // acyclicity guarantee).
    loop {
        let mut adopted = false;
        for object in objects {
            if let Some(parent) = object.parent
                && members.contains(&parent)
                && !members.contains(&object.id)
            {
                members.push(object.id);
                adopted = true;
            }
        }
        if !adopted {
            return members;
        }
    }
}

impl ProjectService {
    /// Applies one validated edit to the authored document and
    /// journals it as one revision, recording the undo step only
    /// after the append is accepted. `Unknown` leaves the in-memory
    /// document at its last known-good value and marks recovery
    /// required; it is never guessed.
    pub fn apply_edit(&mut self, edit: EditOp) -> ServiceResult<EditOutcome> {
        self.apply_edit_inner(edit, true)
    }

    fn apply_edit_inner(
        &mut self,
        edit: EditOp,
        record_history: bool,
    ) -> ServiceResult<EditOutcome> {
        // The write gate precedes even the no-op return: after a
        // non-accepted outcome, a no-op must not report success (a
        // caller could otherwise clear a dirty/recovery state on a
        // project that still owes a reopen).
        self.ensure_writable()?;
        // The history stack is a presentation concern; the headless
        // edit path still takes the same internal shape.
        #[cfg(not(feature = "presentation"))]
        let _ = record_history;
        let id = edit.id();
        let translation = edit.translation();
        if !translation.iter().all(|coordinate| coordinate.is_finite()) {
            return Err("translation coordinates must be finite".into());
        }
        let Some(current) = self
            .document
            .objects()
            .iter()
            .find(|object| object.id == id)
            .cloned()
        else {
            return Err(format!("the scene has no object with ID {id}").into());
        };
        // The honest no-op (FA-24's law, the review's blocker 1):
        // an equal translation may append NOTHING only when the
        // journal head already stores the document — on a v1 head
        // the in-memory value is the migration and the head content
        // is the v1 form, so the equal-value edit is the REQUIRED
        // first v1→v2 upgrade: a real revision, never suppressed.
        // Only already-stored VALUES may no-op.
        if triples_bit_identical(&current.translation, &translation) && self.head_stores_document {
            return Ok(EditOutcome {
                object: id,
                translation,
                changed: false,
                durability: None,
            });
        }
        let edited_object = SceneObject {
            translation,
            ..current
        };
        let edited = self
            .document
            .with_object(edited_object)
            .map_err(|error| format!("the scene edit is invalid: {error}"))?;
        let outcome = self.append_document(&edited)?;
        let outcome = Self::require_accepted(outcome)?;
        #[cfg(feature = "presentation")]
        // The history pair is minted only for a translation CHANGE
        // (the re-review's phantom-step blocker): the equal-value
        // edit that appends a v1/unfounded head's required upgrade
        // is a real document revision, but it changed no
        // translation — an undo pair with before == after would be
        // a phantom step (in-session depth disagreeing with the
        // reopen's walk, an undo that "restores" nothing).
        if record_history && !triples_bit_identical(&current.translation, &translation) {
            self.ops.commit(SceneOp::Move {
                object: id,
                before: current.translation,
                after: translation,
            });
        }
        Ok(EditOutcome {
            object: id,
            translation,
            changed: true,
            durability: Some(outcome),
        })
    }

    /// The historical move convenience: one validated edit through
    /// the service. The typed outcome is preserved here too; CLI
    /// and hub convert it to their historical strings at the
    /// presentation edge.
    pub fn move_object(&mut self, id: u64, translation: [f32; 3]) -> ServiceResult<()> {
        self.apply_edit(EditOp::MoveObject { id, translation })
            .map(|_| ())
    }

    /// D3: creates one object — the validated structural operation.
    /// The id is minted from the document's persisted watermark, so
    /// ids are strictly ordered and stable across reorder, delete,
    /// and reopen. The admission is FA-05's one rule set (a blank or
    /// over-256-byte name, a non-finite translation, or a document
    /// at the object-count ceiling refuses typed, having appended
    /// nothing); the append is the one journal path (a stale or
    /// uncertain outcome closes the write channel until reopen,
    /// exactly as every edit's does).
    pub fn create_object(&mut self, name: String, translation: [f32; 3]) -> ServiceResult<u64> {
        self.ensure_writable()?;
        let mut successor = self.document.clone();
        let id = successor.create(name, translation).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        Self::require_accepted(self.append_structural_document(&successor)?)?;
        Ok(id)
    }

    /// D3: removes one object, returning its recorded value — the
    /// value a later [`Self::restore_object`] needs (the structural
    /// undo-of-removal primitive's input). The watermark is never
    /// lowered (a later create cannot collide with an object a
    /// restore may bring back); an unknown id refuses typed, and so
    /// does an object another object PARENTS TO (the ladder's step
    /// 3, the `remove_definition` in-use precedent): the successor
    /// would strand the children's parent edges — a document whose
    /// decode refuses — so the caller detaches the children first
    /// (`set_object_parent` to `None`).
    pub fn remove_object(&mut self, id: u64) -> ServiceResult<SceneObject> {
        let (object, _outcome) = self.remove_object_inner(id)?;
        // (Phase 1, slice e) The forgetting retires the history a
        // RECORD-LESS removal orphans (an undo step for an object
        // that is not there can only refuse); the editor's delete
        // gesture mints its own Remove record AFTER this returns,
        // so the delete's own undo chain (restore, then redo)
        // survives the forgetting — the deeper history for the
        // removed object is the journal's (the recovery's
        // `present` flag already skips it), the pre-existing
        // recorded law.
        #[cfg(feature = "presentation")]
        {
            self.ops.forget_object(id);
            self.history.forget_object(id);
        }
        Ok(object)
    }

    /// The removal's inner path (Phase 1, slice e): the structural
    /// append with NO history side effects — the undo machinery's
    /// application (the op itself moves between the stacks). N2
    /// (handoff-21814363): the accepted append's receipt returns
    /// with the removed value, so the history application carries
    /// the durability result like every other arm (a non-accepted
    /// outcome already refuses through `require_accepted` before
    /// any stack advance could claim it).
    fn remove_object_inner(&mut self, id: u64) -> ServiceResult<(SceneObject, AppendOutcome)> {
        self.ensure_writable()?;
        let Some(object) = self
            .document
            .objects()
            .iter()
            .find(|object| object.id == id)
            .cloned()
        else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {id}"
            )));
        };
        if self
            .document
            .objects()
            .iter()
            .any(|held| held.parent == Some(id))
        {
            return Err(ServiceError::Refusal(format!(
                "the object {id} is parented to by another object (detach the children first)"
            )));
        }
        let mut successor = self.document.clone();
        successor.remove(id).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        let outcome = Self::require_accepted(self.append_structural_document(&successor)?)?;
        Ok((object, outcome))
    }

    /// D3: restores a previously-removed object at its ORIGINAL id —
    /// the structural inverse of [`Self::remove_object`], driven by
    /// the undo orchestration with the value `remove_object`
    /// returned. The id must be below the document's watermark (one
    /// this history minted — a fresh id is [`Self::create_object`]'s)
    /// and not currently held; the value passes the same admission
    /// every object passes. The never-reuse watermark guarantees the
    /// restored id cannot collide with any id minted in between
    /// (the undo-of-a-removal-after-a-later-allocation guarantee).
    pub fn restore_object(&mut self, object: SceneObject) -> ServiceResult<()> {
        self.restore_object_inner(object).map(|_| ())
    }

    /// The restoration's inner path (N2, handoff-21814363): the
    /// accepted append's receipt returns for the history
    /// application's durability propagation (a non-accepted outcome
    /// refuses through `require_accepted` before any advance).
    fn restore_object_inner(&mut self, object: SceneObject) -> ServiceResult<AppendOutcome> {
        self.ensure_writable()?;
        let successor = self
            .document
            .with_restored_object(object)
            .map_err(|error| {
                ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
            })?;
        Self::require_accepted(self.append_structural_document(&successor)?)
    }

    /// D3: selects one object by its stable ID — the outliner's row
    /// identity, stable across reorder, delete, and reopen.
    pub fn object_with(&self, id: u64) -> Option<&SceneObject> {
        let objects = self.document.objects();
        objects
            .binary_search_by_key(&id, |row| row.id)
            .ok()
            .map(|i| &objects[i])
    }

    /// Phase 1 (a): duplicates one held object — the structural
    /// copy. The one player cannot be duplicated. Other copies
    /// carry the source's WHOLE value (name kept
    /// verbatim per the owner's 2026-12-15 ruling, transforms,
    /// parent edge, references) on a fresh watermark-minted id,
    /// placed at the CALLER's spawn translation (the editor's
    /// beside-the-source policy — the same shape `create`'s
    /// translation parameter carries); the append is the one
    /// structural journal path, exactly as every structural edit's
    /// (a stale or uncertain outcome closes the write channel until
    /// reopen).
    pub fn duplicate_object(&mut self, id: u64, translation: [f32; 3]) -> ServiceResult<u64> {
        self.ensure_writable()?;
        if self.object_with(id).is_some_and(|object| {
            object.play_geometry(self.document()) == crate::app::PlayGeometry::SkinnedMesh
        }) {
            return Err(crate::app::pusher::SINGLE_PLAYER.into());
        }
        let mut successor = self.document.clone();
        let minted = successor.duplicate(id, translation).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        Self::require_accepted(self.append_structural_document(&successor)?)?;
        Ok(minted)
    }

    /// Phase 1 (a): the next id a create would mint — the hub's
    /// default-naming read (a fresh object names itself by the id
    /// the mint will carry, so the outliner's label and the save
    /// format's identity agree from birth).
    pub fn next_object_id(&self) -> u64 {
        self.document.next_id()
    }

    /// The schema ladder, step 1: creates one asset definition — a
    /// named, shared reference set instances reference. The id is
    /// minted from the document's definition watermark (strictly
    /// ordered, stable across reorder, delete, and reopen; never
    /// reused after a removal). The admission is FA-05's one rule
    /// set (a blank or over-256-byte name, an empty or noncanonical
    /// reference set, or a document at the definition-count ceiling
    /// refuses typed, having appended nothing); the append is the
    /// one structural journal path (a stale or uncertain outcome
    /// closes the write channel until reopen, exactly as every
    /// structural edit's does).
    pub fn create_definition(&mut self, name: String, assets: Vec<AssetRef>) -> ServiceResult<u64> {
        self.ensure_writable()?;
        let mut successor = self.document.clone();
        let id = successor.create_definition(name, assets).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        Self::require_accepted(self.append_structural_document(&successor)?)?;
        Ok(id)
    }

    /// The schema ladder, step 1: removes one asset definition,
    /// returning its recorded value — the value a later
    /// [`Self::restore_definition`] needs (the
    /// undo-of-definition-removal primitive's input). The
    /// definition watermark is never lowered (a later create cannot
    /// collide with a definition a restore may bring back); an
    /// unknown id refuses typed, and so does a definition an
    /// object still instantiates (the successor would carry a
    /// dangling instance reference — detach the instances first).
    pub fn remove_definition(&mut self, id: u64) -> ServiceResult<SceneDefinition> {
        self.ensure_writable()?;
        let Some(definition) = self.document.definition_with(id).cloned() else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no definition with ID {id}"
            )));
        };
        if self
            .document
            .objects()
            .iter()
            .any(|object| object.definition == Some(id))
        {
            return Err(ServiceError::Refusal(format!(
                "the definition {id} is referenced by an object (detach the instances first)"
            )));
        }
        let mut successor = self.document.clone();
        successor.remove_definition(id).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        Self::require_accepted(self.append_structural_document(&successor)?)?;
        Ok(definition)
    }

    /// The schema ladder, step 1: restores a previously-removed
    /// definition at its ORIGINAL id — the structural inverse of
    /// [`Self::remove_definition`], driven by the undo
    /// orchestration with the value `remove_definition` returned.
    /// The id must be below the document's definition watermark
    /// (one this history minted — a fresh id is
    /// [`Self::create_definition`]'s) and not currently held; the
    /// value passes the same admission every definition passes.
    /// The never-reuse watermark guarantees the restored id cannot
    /// collide with any id minted in between (the
    /// undo-of-a-removal-after-a-later-allocation guarantee,
    /// mirrored).
    pub fn restore_definition(&mut self, definition: SceneDefinition) -> ServiceResult<()> {
        self.ensure_writable()?;
        let successor = self
            .document
            .with_restored_definition(definition)
            .map_err(|error| {
                ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
            })?;
        Self::require_accepted(self.append_structural_document(&successor)?)?;
        Ok(())
    }

    /// The schema ladder, step 1: selects one held definition by
    /// its stable ID — the outliner/asset-browser row identity,
    /// stable across reorder, delete, and reopen.
    pub fn definition_with(&self, id: u64) -> Option<&SceneDefinition> {
        self.document.definition_with(id)
    }

    /// The schema ladder, step 1: sets one object's instance
    /// reference — `Some(id)` instantiates the held definition,
    /// `None` detaches. The edit rides the D2 value seam
    /// ([`SceneDocument::with_object`](crate::app::scene::SceneDocument::with_object)): the instance-reference
    /// admission is the decoder's own one rule (a definition this
    /// document does not hold refuses typed), and the FA-24 no-op
    /// law carries unchanged — setting the reference to the value
    /// the journal head already stores appends nothing
    /// (`changed: false`), while the same edit on a v1 head is the
    /// required first v1→v2 upgrade (a real revision, never
    /// suppressed). An instance-reference change is not a
    /// translation move and records no undo pair (the M5
    /// asset-only transition's own recorded choice).
    pub fn set_object_definition(
        &mut self,
        id: u64,
        definition: Option<u64>,
    ) -> ServiceResult<SaveOutcome> {
        self.ensure_writable()?;
        let Some(mut object) = self.settable_object(id) else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {id}"
            )));
        };
        object.definition = definition;
        let edited = self.document.with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        self.save_document(&edited)
    }

    /// Resolve a sign from the document alone. Read the referenced
    /// texture through the typed loader before displaying it.
    pub fn active_sign(&self, object: u64) -> Option<(u64, AssetRef)> {
        let held = self.object_with(object)?;
        let id = held.definition?;
        let sign = self.document.sign_texture(id)?;
        (!held.assets.iter().any(|r| r.hash == sign.hash)).then_some((id, sign))
    }

    /// Publish one sign switch in one revision. Prior definitions remain
    /// available to other instances and history. A healthy retry is read-only.
    pub fn bind_sign(&mut self, object: u64, sign: AssetRef) -> ServiceResult<u64> {
        self.ensure_writable()?;
        if sign.kind != AssetKind::CookedTexture {
            return Err(ServiceError::Refusal(format!(
                "a sign binding references a cooked-texture identity, not {sign:?}"
            )));
        }
        let held = self.object_with(object).ok_or_else(|| {
            ServiceError::Refusal(format!("the scene has no object with ID {object}"))
        })?;
        if held
            .assets
            .iter()
            .any(|reference| reference.hash == sign.hash)
        {
            return Err(ServiceError::Refusal(format!(
                "Object {} cannot attach texture {} both directly and as a sign.",
                held.id, sign.hash
            )));
        }
        if let Some(definition) = held.definition {
            let current = self.document.sign_texture(definition).ok_or_else(|| {
                ServiceError::Refusal(
                    "Detach the current non-sign definition before binding a sign.".into(),
                )
            })?;
            if current == sign {
                self.validate_kind_two_commit(&sign)?;
                return Ok(definition);
            }
        }

        let object_id = held.id;
        let mut object = held.clone();
        let mut successor = self.document.clone();
        let definition = if let Some(definition) = successor.definition_for_sign(sign) {
            object.definition = Some(definition);
            successor = successor.with_object(object).map_err(|error| {
                ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
            })?;
            definition
        } else {
            successor
                .assign_new_sign(object_id, sign)
                .map_err(|error| {
                    ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
                })?
        };
        Self::require_accepted(self.append_structural_document(&successor)?)?;
        Ok(definition)
    }

    /// The schema ladder, step 2: sets one object's rotation — its
    /// Euler-angle triple (radians). The edit rides the D2 value
    /// seam ([`SceneDocument::with_object`](crate::app::scene::SceneDocument::with_object)): the field-integrity
    /// gate is the decoder's own one rule (a non-finite rotation
    /// refuses typed, exactly as a non-finite translation does),
    /// and the FA-24 no-op law carries through the bit-exact
    /// document identity — setting the rotation to the value the
    /// journal head already stores appends nothing
    /// (`changed: false`), while the same edit on a v1 head is the
    /// required first v1→v2 upgrade (a real revision, never
    /// suppressed; the set_object_definition precedent). A value
    /// equal to the no-rotation default BY BITS drops the section
    /// from the successor's bytes — a real revision, exactly as a
    /// sign-only flip is (the #226 law on the new triples).
    /// GIZMO-2 (the Phase-2 charter's one-op law, the Move op's
    /// precedent on the new triple): an ACCEPTED, changed rotation
    /// revision mints the ONE reversible Rotate record — the
    /// numeric rotation commit on a selection the edit machine does
    /// not hold routes through here (the durable value-op half of
    /// the hub's documented split); the HELD object's numeric
    /// commits and the ring gestures mint through
    /// `record_completed_rotation` as working state instead,
    /// exactly as translation always has. The undo/redo application
    /// drives the non-recording inner path (never a double mint).
    pub fn set_object_rotation(
        &mut self,
        id: u64,
        rotation: [f32; 3],
    ) -> ServiceResult<SaveOutcome> {
        self.set_object_rotation_inner(id, rotation, true)
    }

    /// The rotation value op's inner path: `record` mints the
    /// reversible record on an accepted, changed revision (the
    /// presentation composition alone); the undo/redo application
    /// passes `false`.
    fn set_object_rotation_inner(
        &mut self,
        id: u64,
        rotation: [f32; 3],
        record: bool,
    ) -> ServiceResult<SaveOutcome> {
        #[cfg(not(feature = "presentation"))]
        let _ = record;
        self.ensure_writable()?;
        let Some(mut object) = self.settable_object(id) else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {id}"
            )));
        };
        #[cfg(feature = "presentation")]
        let before = object.rotation;
        object.rotation = rotation;
        let edited = self.document.with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        let outcome = self.save_document(&edited)?;
        #[cfg(feature = "presentation")]
        if record && outcome.changed {
            self.ops.commit(SceneOp::Rotate {
                object: id,
                before,
                after: rotation,
            });
        }
        Ok(outcome)
    }

    /// The schema ladder, step 2: sets one object's scale — its
    /// per-axis triple. The same law [`Self::set_object_rotation`]
    /// rides (the D2 value seam, the one field-integrity gate, the
    /// bit-exact no-op law, the v1-upgrade law, the GIZMO-2 one-op
    /// minting on an accepted change); a value equal to the
    /// identity default BY BITS drops the scale section from the
    /// successor's bytes.
    pub fn set_object_scale(&mut self, id: u64, scale: [f32; 3]) -> ServiceResult<SaveOutcome> {
        self.set_object_scale_inner(id, scale, true)
    }

    /// The scale value op's inner path: `record` mints the
    /// reversible record on an accepted, changed revision (the
    /// presentation composition alone); the undo/redo application
    /// passes `false`.
    ///
    /// P0-EDITOR-2 PHASE 2 (the owner's item-4 authorized shape —
    /// reject newly authored zero scale through all editing
    /// paths): a zero scale axis is the SINGULAR transform (the
    /// inverse-unavailable case every composed operation refuses
    /// on) — the EDIT doors refuse it typed. Existing saves that
    /// carry a zero scale still OPEN unchanged (the decode and the
    /// raw-save doors stay permissive — repair is setting a
    /// nonzero value, which this door accepts).
    fn set_object_scale_inner(
        &mut self,
        id: u64,
        scale: [f32; 3],
        record: bool,
    ) -> ServiceResult<SaveOutcome> {
        #[cfg(not(feature = "presentation"))]
        let _ = record;
        if scale.contains(&0.0) {
            return Err(ServiceError::Refusal(
                "a scale axis cannot be zero (the transform would be singular) — set a \
                 nonzero value"
                    .to_owned(),
            ));
        }
        self.ensure_writable()?;
        let Some(mut object) = self.settable_object(id) else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {id}"
            )));
        };
        #[cfg(feature = "presentation")]
        let before = object.scale;
        object.scale = scale;
        let edited = self.document.with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        let outcome = self.save_document(&edited)?;
        #[cfg(feature = "presentation")]
        if record && outcome.changed {
            self.ops.commit(SceneOp::Scale {
                object: id,
                before,
                after: scale,
            });
        }
        Ok(outcome)
    }

    /// The schema ladder, step 3 + the owner's 2026-12-15 REPARENTING
    /// RULING (Option A, world-position preservation) + P0-EDITOR-2
    /// (the owner's B and D laws): sets one object's parent —
    /// `Some(id)` parents it to the held object, `None` detaches it
    /// to a root — PRESERVING the object's composed WORLD position
    /// by construction: the local translation is recomputed as
    /// `world_old − world_new_parent` (component-wise fixed-order
    /// f32 subtraction, deterministic on every platform; a detach's
    /// new parent chain is empty, so the local becomes the world
    /// itself). The op is ONE atomic revision (both fields together
    /// through the D2 value seam — a rejected op installs NEITHER
    /// field: the cycle/self/dangling admission runs inside
    /// `with_object` BEFORE any append, and the local arithmetic
    /// refuses non-finite results BEFORE the successor is built). A
    /// SAME-PARENT set is the document identity's own no-op (no
    /// arithmetic, nothing appended — the FA-24 law); a detach to
    /// `None` DROPS the section from the successor's bytes — a real
    /// revision, exactly as a re-parent is. Descendants keep their
    /// locals untouched (the chain-sum composition carries their
    /// world poses through the preserved pose — the ruling's
    /// requirement 5).
    ///
    /// P0-EDITOR-2 (B): the recompute addresses the VISIBLE state —
    /// `visible_locals` names every object whose pending working
    /// local the author sees (the reparented object's own included),
    /// and both the old world and the new parent's world compose
    /// over them, so an Enter-accepted edit survives the reparenting
    /// with its world pose intact. The empty set is the durable-only
    /// form ([`Self::set_object_parent`]).
    ///
    /// THE WORLD-PRESERVATION TOLERANCE (the ruling's requirement 8
    /// extended at P0-EDITOR-2 D to the ENTIRE affected subtree):
    /// after the recompute, the new chain's composed world is
    /// re-derived for the reparented object AND EVERY DESCENDANT —
    /// the whole subtree the parent edge moves — and compared
    /// against the old VISIBLE world: a cancellation error beyond
    /// `REPARENT_WORLD_TOLERANCE` on any axis of any member, or a
    /// member whose world cannot compose, refuses the op TYPED
    /// before mutation (extreme finite coordinates can produce
    /// MATERIAL displacement through f32 cancellation — a child at
    /// local X = 1 under a subtree rooted at X = 0 reparented under
    /// X = 1e8 snapped to 0 at the base tree, a 1.0 world error the
    /// object-only check never saw; the refusal names the boundary,
    /// never a silent visual jump; the tolerance is on the ERROR,
    /// not on coordinates). The measured boundary lives in the
    /// slice-(d) witness and DECISIONS.
    pub fn set_object_parent(
        &mut self,
        id: u64,
        parent: Option<u64>,
    ) -> ServiceResult<SaveOutcome> {
        self.set_object_parent_over(id, parent, &[])
    }

    /// The parent value op over the VISIBLE state — see
    /// [`Self::set_object_parent`]'s doc for the whole law (the
    /// P0-EDITOR-2 B/D paragraphs included).
    pub fn set_object_parent_over(
        &mut self,
        id: u64,
        parent: Option<u64>,
        visible_locals: &[(u64, [f32; 3])],
    ) -> ServiceResult<SaveOutcome> {
        self.ensure_writable()?;
        let Some(mut object) = self.settable_object(id) else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {id}"
            )));
        };
        // The same-parent no-op: the document identity's own law, no
        // arithmetic (the ruling's requirement 4).
        if object.parent == parent {
            let edited = self.document.with_object(object).map_err(|error| {
                ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
            })?;
            return self.save_document(&edited);
        }
        let objects = self.document.objects();
        // P0-EDITOR-2 PHASE 2 (the inverse-unavailable refusal, the
        // owner's item-4 authorized shape): a SINGULAR new parent
        // chain — a zero scale axis somewhere up it — makes the
        // world-preserving local underivable (the parent world's
        // inverse does not exist); the op refuses typed BEFORE any
        // arithmetic. The translation-only chains never trip it
        // (their winding sign is +1 by construction).
        if let Some(new_parent) = parent
            && composed_winding_sign(objects, new_parent, &|object| {
                (object.translation, object.rotation, object.scale)
            }) == Some(0)
        {
            return Err(ServiceError::Refusal(
                "the parent's transform is singular (a zero scale axis up its \
                 chain) — the world-preserving local cannot derive"
                    .to_owned(),
            ));
        }
        // The visible-state local lookup (P0-EDITOR-2 B): a pending
        // local answers first, the durable document below — the
        // recompute addresses the pose the author sees.
        let local_of = |queried: u64| -> Option<[f32; 3]> {
            visible_locals
                .iter()
                .find(|(held, _)| *held == queried)
                .map(|(_, local)| *local)
                .or_else(|| {
                    objects
                        .iter()
                        .find(|object| object.id == queried)
                        .map(|object| object.translation)
                })
        };
        // The OLD chain's composed world (None only for an id the
        // document does not hold — the lookup above proved it held).
        let world_old = composed_world_translation_over(objects, id, &local_of)
            .expect("the settable object's chain composes");
        // The NEW chain's parent world: the new parent's composed
        // pose (a root's new chain is empty). An UNKNOWN parent
        // names the admission's own dangling rule — the plain value
        // seam refuses it with the pinned typed text, nothing
        // installed either way.
        let parent_world = match parent {
            None => None,
            Some(new_parent) => {
                match composed_world_translation_over(objects, new_parent, &local_of) {
                    Some(world) => Some(world),
                    None => {
                        object.parent = parent;
                        let edited = self.document.with_object(object).map_err(|error| {
                            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
                        })?;
                        return self.save_document(&edited);
                    }
                }
            }
        };
        // The world-preserving local: world_old − parent_world
        // (component-wise, fixed order; the detach keeps the world).
        let mut local_new = world_old;
        if let Some(parent_world) = parent_world {
            for axis in 0..3 {
                local_new[axis] = world_old[axis] - parent_world[axis];
            }
        }
        // The finiteness gate BEFORE any successor is built (the
        // ruling's requirement 7): never author state a store could
        // not hold.
        if !local_new.iter().all(|value| value.is_finite()) {
            return Err(ServiceError::Refusal(
                "the reparent would compute a non-finite local translation".to_owned(),
            ));
        }
        object.parent = parent;
        object.translation = local_new;
        // The admission FIRST (the ruling's requirement 6): the
        // cycle/self/dangling rules run inside `with_object` BEFORE
        // any append — a rejected op installs NEITHER field, and the
        // pinned typed refusal texts surface exactly as the value
        // seam's always have.
        let edited = self.document.with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        // The world-preservation tolerance over the ENTIRE affected
        // subtree (P0-EDITOR-2 D): the reparented object and every
        // descendant — the members the parent edge moves — each
        // compare the ADMITTED successor's composed world (the
        // object's new local durable in it; the other pending
        // locals still substituting, the visible state) against the
        // old VISIBLE world. A member that cannot compose, or an
        // axis beyond the tolerance, refuses ATOMICALLY before the
        // append (nothing installed, descendant locals untouched).
        let subtree = subtree_members(edited.objects(), id);
        let successor_local_of = |queried: u64| -> Option<[f32; 3]> {
            if queried == id {
                // The successor holds the recomputed local; a
                // substitution entry for the object itself is the
                // pre-op pose it replaces.
                return edited
                    .objects()
                    .iter()
                    .find(|object| object.id == queried)
                    .map(|object| object.translation);
            }
            local_of(queried)
        };
        for member in subtree {
            let old_world = composed_world_translation_over(objects, member, &local_of)
                .ok_or_else(|| {
                    ServiceError::Refusal(format!(
                        "the reparent cannot compose the world of the object {member}"
                    ))
                })?;
            let new_world =
                composed_world_translation_over(edited.objects(), member, &successor_local_of)
                    .ok_or_else(|| {
                        ServiceError::Refusal(format!(
                            "the reparent cannot compose the world of the object {member}"
                        ))
                    })?;
            if !new_world.iter().all(|value| value.is_finite()) {
                return Err(ServiceError::Refusal(
                    "the reparent would compute a non-finite world position".to_owned(),
                ));
            }
            for axis in 0..3 {
                if (new_world[axis] - old_world[axis]).abs() > REPARENT_WORLD_TOLERANCE {
                    return Err(ServiceError::Refusal(format!(
                        "the reparent cannot preserve the world position within the \
                         {REPARENT_WORLD_TOLERANCE} tolerance (the subtree member {member} \
                         would move by {} on axis {axis})",
                        (new_world[axis] - old_world[axis]).abs()
                    )));
                }
            }
        }
        self.save_document(&edited)
    }

    /// The reparent op's EXACT inverse (the ruling's requirement 2):
    /// restores the RECORDED parent ref and local triple verbatim —
    /// never recomputed — as ONE atomic revision (the undo/redo
    /// application; the admission re-runs inside `with_object`, so a
    /// recorded value the current document cannot hold refuses
    /// typed with nothing installed).
    #[cfg(feature = "presentation")]
    fn restore_reparent_outcome(
        &mut self,
        id: u64,
        parent: Option<u64>,
        local: [f32; 3],
    ) -> ServiceResult<AppendOutcome> {
        self.ensure_writable()?;
        let Some(mut object) = self.settable_object(id) else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {id}"
            )));
        };
        object.parent = parent;
        object.translation = local;
        let edited = self.document.with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        let outcome = self.append_document(&edited)?;
        Self::require_accepted(outcome)
    }

    /// The HISTORY-ONLY restoration (TRS-EXP item 3, the ratified
    /// brief's repair-i): applies an EXISTING validated history
    /// entry for the SAME object verbatim — the recorded
    /// before/after scale, including a zero axis — with NO general
    /// bypass: this path is reachable ONLY from the history
    /// application (an undo/redo of a `SceneOp::Scale` op the
    /// history itself recorded for this object), never a public
    /// setter. The value door (`set_object_scale_inner`'s zero
    /// refusal) stands for every NEW edit; the zero-scale and
    /// inverse-dependent refusals are preserved everywhere else.
    /// Finiteness still gates (a recorded value a store could not
    /// hold refuses typed).
    #[cfg(feature = "presentation")]
    fn apply_history_scale(&mut self, id: u64, scale: [f32; 3]) -> ServiceResult<SaveOutcome> {
        self.ensure_writable()?;
        if !scale.iter().all(|axis| axis.is_finite()) {
            return Err(ServiceError::Refusal(
                "a scale axis cannot be non-finite".to_owned(),
            ));
        }
        let Some(mut object) = self.settable_object(id) else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {id}"
            )));
        };
        object.scale = scale;
        let edited = self.document.with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        self.save_document(&edited)
    }

    /// Records one completed reparent in the undo history (the
    /// hub's parent-entry commit gesture — the M3
    /// `record_completed_edit` pattern): the ONE atomic reversible
    /// record of the owner's 2026-12-15 ruling (requirements 1+2) —
    /// before/after parent refs + EXACT before/after local triples,
    /// restored bit-for-bit on undo/redo, never recomputed. A
    /// same-parent identity no-op mints nothing (the FA-24 law's
    /// own decision).
    #[cfg(feature = "presentation")]
    pub fn record_reparent(
        &mut self,
        object: u64,
        parent_before: Option<u64>,
        parent_after: Option<u64>,
        local_before: [f32; 3],
        local_after: [f32; 3],
    ) -> ServiceResult<()> {
        self.ensure_writable()?;
        if parent_before != parent_after {
            self.ops.commit(SceneOp::Reparent {
                object,
                parent_before,
                parent_after,
                local_before,
                local_after,
            });
        }
        Ok(())
    }

    /// Records one structural mint (Phase 1, slice e — the create
    /// and the duplicate gestures): the minted object's WHOLE
    /// recorded value, so undo removes it and redo restores it
    /// verbatim at its original id.
    #[cfg(feature = "presentation")]
    pub fn record_created(&mut self, object: SceneObject) -> ServiceResult<()> {
        self.ensure_writable()?;
        self.ops.commit(SceneOp::Create { object });
        Ok(())
    }

    /// Records one structural removal (Phase 1, slice e — the delete
    /// gesture): the removed object's WHOLE recorded value, so undo
    /// restores it verbatim and redo removes it again.
    #[cfg(feature = "presentation")]
    pub fn record_removed(&mut self, object: SceneObject) -> ServiceResult<()> {
        self.ensure_writable()?;
        self.ops.commit(SceneOp::Remove { object });
        Ok(())
    }

    /// The step-2/step-3 value ops' shared object lookup: the held
    /// object with this id, cloned for the field write — one lookup
    /// shape for every single-object value seam (the
    /// instance-reference door, the two transform doors, and the
    /// parent door address the same object through it).
    fn settable_object(&self, id: u64) -> Option<SceneObject> {
        self.object_with(id).cloned()
    }

    /// Records a completed working edit in the undo history without
    /// touching the durable document (the hub's drag/inspector
    /// gesture). The save gesture later persists it; undo journals
    /// the inverse immediately, exactly as the pre-D2 hub did.
    #[cfg(feature = "presentation")]
    pub(crate) fn record_completed_edit(
        &mut self,
        object: u64,
        before: [f32; 3],
        after: [f32; 3],
    ) -> ServiceResult<()> {
        self.ensure_writable()?;
        if !triples_bit_identical(&before, &after) {
            self.ops.commit(SceneOp::Move {
                object,
                before,
                after,
            });
        }
        Ok(())
    }

    /// Records a completed working ROTATION in the undo history
    /// without touching the durable document (GIZMO-2 — the ring
    /// gesture's and the held object's numeric rotation commit's
    /// record seam; [`Self::record_completed_edit`]'s own law on the
    /// Euler triple: one op per completed gesture, exact bits,
    /// nothing durable until the save gesture).
    #[cfg(feature = "presentation")]
    pub(crate) fn record_completed_rotation(
        &mut self,
        object: u64,
        before: [f32; 3],
        after: [f32; 3],
    ) -> ServiceResult<()> {
        self.ensure_writable()?;
        if !triples_bit_identical(&before, &after) {
            self.ops.commit(SceneOp::Rotate {
                object,
                before,
                after,
            });
        }
        Ok(())
    }

    /// Records a completed working SCALE in the undo history without
    /// touching the durable document (GIZMO-2 — the scale shaft
    /// gesture's and the held object's numeric scale commit's record
    /// seam; [`Self::record_completed_edit`]'s own law on the scale
    /// triple).
    #[cfg(feature = "presentation")]
    pub(crate) fn record_completed_scale(
        &mut self,
        object: u64,
        before: [f32; 3],
        after: [f32; 3],
    ) -> ServiceResult<()> {
        self.ensure_writable()?;
        if !triples_bit_identical(&before, &after) {
            self.ops.commit(SceneOp::Scale {
                object,
                before,
                after,
            });
        }
        Ok(())
    }

    /// Saves the held object's whole WORKING transform — the
    /// translation, rotation, and scale triples together as ONE
    /// journal revision (GIZMO-2: the working-triple unification's
    /// save half; the translation-only form it replaces persisted
    /// one field while the other two had no working state). The
    /// history entries were minted by the record seams when the
    /// gestures completed — this path NEVER mints (no double entry:
    /// the `apply_edit_inner` translation precedent's own law,
    /// extended to the triple). The FA-24 no-op law rides the
    /// BYTE-LEVEL document identity (`same_encoding` — the
    /// section-drop law included: a candidate whose encoding
    /// already matches the head-stored value appends nothing),
    /// preceded by the write gate and the whole-triple finiteness
    /// admission.
    #[cfg(feature = "presentation")]
    pub(crate) fn save_working_transform(
        &mut self,
        id: u64,
        translation: [f32; 3],
        rotation: [f32; 3],
        scale: [f32; 3],
    ) -> ServiceResult<Option<AppendOutcome>> {
        self.ensure_writable()?;
        if !translation
            .iter()
            .chain(rotation.iter())
            .chain(scale.iter())
            .all(|value| value.is_finite())
        {
            return Err("transform values must be finite".into());
        }
        let Some(mut object) = self.settable_object(id) else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {id}"
            )));
        };
        object.translation = translation;
        object.rotation = rotation;
        object.scale = scale;
        let edited = self.document.with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        if self.head_stores_document && edited.same_encoding(&self.document) {
            return Ok(None);
        }
        let outcome = self.append_document(&edited)?;
        Self::require_accepted(outcome).map(Some)
    }

    /// TEST-ONLY (the P0-EDITOR-2 audit's failed-save leg): arms the
    /// REAL sqlite commit-failure fault on one append attempt
    /// through a second medium handle — the same fault-seam
    /// discipline `append_document_for_test` records (the service
    /// battery) — and absorbs the resulting `Unknown` exactly as
    /// the production append path absorbs it: the write channel
    /// closes until reopen and the recovery obligation sets. The
    /// hub's next Save gesture then refuses typed through the same
    /// door every production append takes (the uncertain write
    /// protection, driven end-to-end). The presentation composition
    /// alone (the hub battery is its consumer).
    #[cfg(all(test, feature = "presentation"))]
    pub(crate) fn enter_uncertain_commit_for_test(&mut self) -> ServiceResult<()> {
        use engine_persist::{
            AppendOutcome, SqliteFaultAction, SqliteFaultControl, SqliteFaultPoint, SqliteMedium,
            SqliteMediumConfig,
        };
        let fault = SqliteFaultControl::new().arm(
            SqliteFaultPoint::CommitFailure,
            SqliteFaultAction::InjectError,
        );
        let mut medium = SqliteMedium::open_with(
            self.root().join("store.db"),
            &SqliteMediumConfig::default(),
            Some(fault),
        )
        .map_err(|error| ServiceError::Refusal(format!("open project database: {error}")))?;
        let outcome = crate::app::scene::save_document(
            &mut medium,
            &self.document,
            self.runtime.spine.clock().as_u64(),
        )
        .map_err(ServiceError::Refusal)?;
        match outcome {
            AppendOutcome::Accepted { .. } => Err(ServiceError::Refusal(
                "the fault seam did not fire".to_owned(),
            )),
            AppendOutcome::Unknown { .. } => {
                self.recovery_required = true;
                self.write_refusal = Some(outcome);
                self.head_stores_document = false;
                Ok(())
            }
            other => Err(ServiceError::Refusal(format!(
                "the fault seam produced an unexpected outcome: {other:?}"
            ))),
        }
    }

    /// TEST-ONLY (N2, handoff-21814363 — the uncertain-commit DURING
    /// a history operation): swaps the service's OWN writer for a
    /// commit-failure-armed medium, so the NEXT append any history
    /// arm drives (an undo/redo's inverse or forward application)
    /// hits the real `Unknown{CommitUncertain}` seam exactly as the
    /// release blocker's probe armed it — the append absorbs
    /// honestly (recovery obligation set, write channel closed) and
    /// the step's advancement law gets the raw outcome to refuse
    /// on. The old writer is dropped (its connection closes before
    /// the faulted handle takes the journal's lock). The
    /// presentation composition alone (the hub battery is its
    /// consumer; the service battery arms the same fault directly).
    #[cfg(all(test, feature = "presentation"))]
    pub(crate) fn arm_writer_commit_fault_for_test(&mut self) -> ServiceResult<()> {
        use engine_persist::{
            SqliteFaultAction, SqliteFaultControl, SqliteFaultPoint, SqliteMedium,
            SqliteMediumConfig,
        };
        let fault = SqliteFaultControl::new().arm(
            SqliteFaultPoint::CommitFailure,
            SqliteFaultAction::InjectError,
        );
        self.writer = SqliteMedium::open_with(
            self.root().join("store.db"),
            &SqliteMediumConfig::default(),
            Some(fault),
        )
        .map_err(|error| ServiceError::Refusal(format!("open project database: {error}")))?;
        Ok(())
    }

    /// The offerable undo depth (in-session stack + recovered tail).
    #[cfg(feature = "presentation")]
    pub fn undo_depth(&self) -> usize {
        self.ops.depth() + self.history.depth()
    }

    /// Whether an undo step is available (stack first, then tail).
    #[cfg(feature = "presentation")]
    pub fn can_undo(&self) -> bool {
        self.ops.can_undo() || self.history.has_tail()
    }

    /// Whether a redo step is available.
    #[cfg(feature = "presentation")]
    pub fn can_redo(&self) -> bool {
        self.ops.can_redo()
    }

    /// The IN-SESSION op-stack depth only (the pre-D2 `OpStack`
    /// census). The recovered journal tail is deliberately separate:
    /// the stack dies at close; the journal tail reopens.
    #[cfg(feature = "presentation")]
    pub fn in_session_undo_depth(&self) -> usize {
        self.ops.depth()
    }

    /// Whether the in-session stack (not the recovered tail) can undo.
    #[cfg(feature = "presentation")]
    pub fn in_session_can_undo(&self) -> bool {
        self.ops.can_undo()
    }

    /// Whether the in-session stack can redo.
    #[cfg(feature = "presentation")]
    pub fn in_session_can_redo(&self) -> bool {
        self.ops.can_redo()
    }

    /// One journaled undo step — revision-level at D2 (OD-10): the
    /// op's before-value becomes a new authored revision, then the
    /// in-memory stack/tail advances. A refused append retains the
    /// history exactly as it was.
    ///
    /// N2 (the uncertain-commit repair, handoff-21814363): the
    /// stacks advance ONLY on a confirmed acceptance or a VERIFIED
    /// no-op — an uncertain or stale append returns
    /// [`ServiceError::Durability`] carrying the raw outcome (the
    /// step is never reported applied on an outcome the journal did
    /// not confirm), the op is RETAINED exactly where it was, the
    /// write channel stays closed (`Unknown` additionally marks the
    /// recovery obligation), and reopen is the only exit: the
    /// journal's head is the reconciliation, and the recovered tail
    /// serves the same op again once the session reopens clean.
    #[cfg(feature = "presentation")]
    pub fn undo(&mut self) -> ServiceResult<HistoryOutcome> {
        self.ensure_writable()?;
        let op = self
            .ops
            .next_undo()
            .cloned()
            .or_else(|| self.history.next_tail());
        let Some(mut op) = op else {
            return Ok(HistoryOutcome {
                object: None,
                applied: false,
                translation: None,
                rotation: None,
                scale: None,
                durability: None,
            });
        };
        let durability = self.apply_history_inverse(&mut op)?;
        // The N2 advancement law: confirmed acceptance or verified
        // no-op alone moves the history — anything else is a
        // durability outcome the caller must reconcile, never a
        // claimed step.
        match durability {
            None | Some(AppendOutcome::Accepted { .. }) => {}
            Some(other) => return Err(ServiceError::Durability(other)),
        }
        let redo = if self.ops.can_undo() {
            self.ops.undo().expect("the peeked undo op is present")
        } else {
            self.ops.offer_redo(self.history.take_tail())
        };
        let object = op.object();
        let outcome = HistoryOutcome {
            object: Some(object),
            applied: true,
            translation: match op {
                SceneOp::Move { before, .. } => Some(before),
                SceneOp::Reparent { local_before, .. } => Some(local_before),
                // A structural step names no translation (the hub
                // refreshes the machine from the restored object);
                // the rotation and scale steps name their own
                // triples below (a step restores exactly the field
                // its op recorded).
                SceneOp::Rotate { .. }
                | SceneOp::Scale { .. }
                | SceneOp::Create { .. }
                | SceneOp::Remove { .. } => None,
            },
            rotation: match op {
                SceneOp::Rotate { before, .. } => Some(before),
                _ => None,
            },
            scale: match op {
                SceneOp::Scale { before, .. } => Some(before),
                _ => None,
            },
            durability,
        };
        match (redo, op) {
            (SceneOp::Create { object }, SceneOp::Create { object: removed }) => {
                debug_assert_eq!(object.id, removed.id);
                *object = removed;
            }
            (popped, original) => debug_assert_eq!(*popped, original),
        }
        Ok(outcome)
    }

    /// One journaled redo step — the forward transaction over the
    /// op-stack's one redo branch (a recovered tail served onto it
    /// by undo included). N2: the same advancement law as
    /// [`Self::undo`] — a confirmed acceptance or a verified no-op
    /// alone re-applies the step; an uncertain or stale append
    /// returns the durability outcome with the redo branch
    /// untouched.
    #[cfg(feature = "presentation")]
    pub fn redo(&mut self) -> ServiceResult<HistoryOutcome> {
        self.ensure_writable()?;
        let Some(op) = self.ops.next_redo().cloned() else {
            return Ok(HistoryOutcome {
                object: None,
                applied: false,
                translation: None,
                rotation: None,
                scale: None,
                durability: None,
            });
        };
        let durability = self.apply_history_forward(&op)?;
        // The N2 advancement law (undo's own record).
        match durability {
            None | Some(AppendOutcome::Accepted { .. }) => {}
            Some(other) => return Err(ServiceError::Durability(other)),
        }
        let popped = self.ops.redo().expect("the peeked redo op is present");
        debug_assert_eq!(popped, op);
        let object = op.object();
        Ok(HistoryOutcome {
            object: Some(object),
            applied: true,
            translation: match op {
                SceneOp::Move { after, .. } => Some(after),
                SceneOp::Reparent { local_after, .. } => Some(local_after),
                SceneOp::Rotate { .. }
                | SceneOp::Scale { .. }
                | SceneOp::Create { .. }
                | SceneOp::Remove { .. } => None,
            },
            rotation: match op {
                SceneOp::Rotate { after, .. } => Some(after),
                _ => None,
            },
            scale: match op {
                SceneOp::Scale { after, .. } => Some(after),
                _ => None,
            },
            durability,
        })
    }

    /// One history step's INVERSE application (the ruling's
    /// requirement 2): a Move op's before-value re-commits through
    /// the edit channel; a Rotate/Scale op's recorded before triple
    /// re-applies through the non-recording value-op inner path
    /// (never a double mint); a Reparent op's RECORDED parent ref and
    /// local triple restore VERBATIM through the atomic restore op —
    /// never recomputed; a structural mint's inverse REMOVES the
    /// minted object (the inner path — no history forgetting: the
    /// op itself moves to the redo branch below, and the LIFO order
    /// guarantees any later parenting was already undone, so the
    /// in-use refusal cannot fire); a removal's inverse RESTORES the
    /// recorded value verbatim at its original id.
    ///
    /// N2 (the durability propagation, handoff-21814363): EVERY arm
    /// returns the append's durability result — `None` only for a
    /// VERIFIED no-op (the journal head already stores the value the
    /// step restores, so nothing appended and nothing is owed),
    /// `Some(AppendOutcome)` for a real append. A non-accepted
    /// outcome (stale or uncertain) surfaces through
    /// [`ServiceError::Durability`] or the raw receipt, and the
    /// caller's advancement law refuses to move the stacks on it —
    /// the step is never reported applied on an outcome the journal
    /// did not confirm.
    #[cfg(feature = "presentation")]
    fn apply_history_inverse(&mut self, op: &mut SceneOp) -> ServiceResult<Option<AppendOutcome>> {
        match op {
            SceneOp::Move { object, before, .. } => self
                .apply_edit_inner(
                    EditOp::MoveObject {
                        id: *object,
                        translation: *before,
                    },
                    false,
                )
                .map(|outcome| outcome.durability),
            SceneOp::Rotate { object, before, .. } => self
                .set_object_rotation_inner(*object, *before, false)
                .map(|outcome| outcome.durability),
            SceneOp::Scale { object, before, .. } => self
                .apply_history_scale(*object, *before)
                .map(|outcome| outcome.durability),
            SceneOp::Reparent {
                object,
                parent_before,
                local_before,
                ..
            } => self
                .restore_reparent_outcome(*object, *parent_before, *local_before)
                .map(Some),
            SceneOp::Create { object } => {
                // Asset assignments persist without adding an undo step.
                // Redo must reconstruct what undo actually removed.
                let (removed, outcome) = self.remove_object_inner(object.id)?;
                *object = removed;
                Ok(Some(outcome))
            }
            SceneOp::Remove { object } => self.restore_object_inner(object.clone()).map(Some),
        }
    }

    /// One history step's FORWARD application: a Move op's
    /// after-value re-commits; a Rotate/Scale op's recorded forward
    /// triple re-applies through the non-recording inner path; a
    /// Reparent op's recorded forward pair re-applies verbatim; a
    /// mint's forward RESTORES the recorded value verbatim; a
    /// removal's forward removes again (the LIFO order guarantees
    /// the in-use refusal cannot fire). N2: every arm carries the
    /// append's durability result —
    /// [`Self::apply_history_inverse`]'s own law.
    #[cfg(feature = "presentation")]
    fn apply_history_forward(&mut self, op: &SceneOp) -> ServiceResult<Option<AppendOutcome>> {
        match op {
            SceneOp::Move { object, after, .. } => self
                .apply_edit_inner(
                    EditOp::MoveObject {
                        id: *object,
                        translation: *after,
                    },
                    false,
                )
                .map(|outcome| outcome.durability),
            SceneOp::Rotate { object, after, .. } => self
                .set_object_rotation_inner(*object, *after, false)
                .map(|outcome| outcome.durability),
            SceneOp::Scale { object, after, .. } => self
                .apply_history_scale(*object, *after)
                .map(|outcome| outcome.durability),
            SceneOp::Reparent {
                object,
                parent_after,
                local_after,
                ..
            } => self
                .restore_reparent_outcome(*object, *parent_after, *local_after)
                .map(Some),
            SceneOp::Create { object } => self.restore_object_inner(object.clone()).map(Some),
            SceneOp::Remove { object } => self
                .remove_object_inner(object.id)
                .map(|(_, outcome)| Some(outcome)),
        }
    }
}
