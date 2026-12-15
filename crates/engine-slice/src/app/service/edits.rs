//! Authoring commands and reversible edits. The service owns every durable append.
#[cfg(feature = "presentation")]
use super::HistoryOutcome;
use super::{EditOp, EditOutcome, ProjectService, SaveOutcome, ServiceError, ServiceResult};
#[cfg(feature = "presentation")]
use crate::app::ops::{SceneField, SceneOp};
use crate::app::scene::{AssetRef, SceneDefinition, SceneObject, triples_bit_identical};
#[cfg(feature = "presentation")]
use engine_persist::AppendOutcome;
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
            self.ops.commit(SceneOp {
                object: id,
                field: SceneField::Translation,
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
        Self::require_accepted(self.append_structural_document(&successor)?)?;
        #[cfg(feature = "presentation")]
        {
            self.ops.forget_object(id);
            self.history.forget_object(id);
        }
        Ok(object)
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
        self.ensure_writable()?;
        let successor = self
            .document
            .with_restored_object(object)
            .map_err(|error| {
                ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
            })?;
        Self::require_accepted(self.append_structural_document(&successor)?)?;
        Ok(())
    }

    /// D3: selects one object by its stable ID — the outliner's row
    /// identity, stable across reorder, delete, and reopen.
    pub fn object_with(&self, id: u64) -> Option<&SceneObject> {
        self.document
            .objects()
            .iter()
            .find(|object| object.id == id)
    }

    /// Phase 1 (a): duplicates one held object — the structural
    /// copy. The copy carries the source's WHOLE value (name kept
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
    /// sign-only flip is (the #226 law on the new triples). A
    /// rotation change is not a translation move and records no
    /// undo pair (the step-1 recorded choice for non-translation
    /// value edits; the journal's translation pair-diff skips the
    /// revision — no phantom step, the #211 lesson).
    pub fn set_object_rotation(
        &mut self,
        id: u64,
        rotation: [f32; 3],
    ) -> ServiceResult<SaveOutcome> {
        self.ensure_writable()?;
        let Some(mut object) = self.settable_object(id) else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {id}"
            )));
        };
        object.rotation = rotation;
        let edited = self.document.with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        self.save_document(&edited)
    }

    /// The schema ladder, step 2: sets one object's scale — its
    /// per-axis triple. The same law [`Self::set_object_rotation`]
    /// rides (the D2 value seam, the one field-integrity gate, the
    /// bit-exact no-op law, the v1-upgrade law, no translation undo
    /// pair); a value equal to the identity default BY BITS drops
    /// the scale section from the successor's bytes.
    pub fn set_object_scale(&mut self, id: u64, scale: [f32; 3]) -> ServiceResult<SaveOutcome> {
        self.ensure_writable()?;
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

    /// The schema ladder, step 3: sets one object's parent —
    /// `Some(id)` parents it to the held object, `None` detaches it
    /// to a root. The edit rides the D2 value seam
    /// ([`SceneDocument::with_object`](crate::app::scene::SceneDocument::with_object)):
    /// the parent admission is
    /// the decoder's own one rule set (a dangling parent, a
    /// self-parent, or a parent that would close a cycle refuses
    /// typed — the successor would be a document whose decode
    /// refuses), and the FA-24 no-op law carries through the
    /// bit-exact document identity — the parent compares by type
    /// (`Option<u64>` equality is bit-exact; there is no
    /// signed-zero class), so setting the parent to the value the
    /// journal head already stores appends nothing
    /// (`changed: false`), while the same edit on a v1 head is the
    /// required first v1→v2 upgrade (a real revision, never
    /// suppressed; the set_object_definition precedent). A detach
    /// to `None` DROPS the section from the successor's bytes — a
    /// real revision, exactly as a re-parent is. A parent change is
    /// not a translation move and records no undo pair (the
    /// step-1/2 recorded choice for non-translation value edits;
    /// the journal's translation pair-diff skips the revision — no
    /// phantom step, the #211 lesson), and the structural undo of a
    /// parented subtree's removal stays D3's restore primitive's
    /// own path.
    pub fn set_object_parent(
        &mut self,
        id: u64,
        parent: Option<u64>,
    ) -> ServiceResult<SaveOutcome> {
        self.ensure_writable()?;
        let Some(mut object) = self.settable_object(id) else {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {id}"
            )));
        };
        object.parent = parent;
        let edited = self.document.with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        self.save_document(&edited)
    }

    /// The step-2/step-3 value ops' shared object lookup: the held
    /// object with this id, cloned for the field write — one lookup
    /// shape for every single-object value seam (the
    /// instance-reference door, the two transform doors, and the
    /// parent door address the same object through it).
    fn settable_object(&self, id: u64) -> Option<SceneObject> {
        self.document
            .objects()
            .iter()
            .find(|object| object.id == id)
            .cloned()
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
            self.ops.commit(SceneOp {
                object,
                field: SceneField::Translation,
                before,
                after,
            });
        }
        Ok(())
    }

    /// Saves a working translation without minting a second history
    /// entry — the hub's Save gesture. The history entry was minted
    /// by [`Self::record_completed_edit`] when the gesture completed.
    #[cfg(feature = "presentation")]
    pub(crate) fn save_working_translation(
        &mut self,
        id: u64,
        translation: [f32; 3],
    ) -> ServiceResult<Option<AppendOutcome>> {
        self.apply_edit_inner(EditOp::MoveObject { id, translation }, false)
            .map(|outcome| outcome.durability)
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
    #[cfg(feature = "presentation")]
    pub fn undo(&mut self) -> ServiceResult<HistoryOutcome> {
        self.ensure_writable()?;
        let Some(op) = self.ops.next_undo().or_else(|| self.history.next_tail()) else {
            return Ok(HistoryOutcome {
                object: None,
                applied: false,
                translation: None,
                durability: None,
            });
        };
        let durability = self.apply_history_translation(op.object, op.before)?;
        if self.ops.can_undo() {
            let popped = self.ops.undo().expect("the peeked undo op is present");
            debug_assert_eq!(popped, op);
        } else {
            let pair = self.history.take_tail();
            debug_assert_eq!(pair, op);
            self.ops.offer_redo(pair);
        }
        Ok(HistoryOutcome {
            object: Some(op.object),
            applied: true,
            translation: Some(op.before),
            durability,
        })
    }

    /// One journaled redo step — the forward transaction over the
    /// op-stack's one redo branch (a recovered tail served onto it
    /// by undo included).
    #[cfg(feature = "presentation")]
    pub fn redo(&mut self) -> ServiceResult<HistoryOutcome> {
        self.ensure_writable()?;
        let Some(op) = self.ops.next_redo() else {
            return Ok(HistoryOutcome {
                object: None,
                applied: false,
                translation: None,
                durability: None,
            });
        };
        let durability = self.apply_history_translation(op.object, op.after)?;
        let popped = self.ops.redo().expect("the peeked redo op is present");
        debug_assert_eq!(popped, op);
        Ok(HistoryOutcome {
            object: Some(op.object),
            applied: true,
            translation: Some(op.after),
            durability,
        })
    }

    #[cfg(feature = "presentation")]
    fn apply_history_translation(
        &mut self,
        id: u64,
        translation: [f32; 3],
    ) -> ServiceResult<Option<AppendOutcome>> {
        self.apply_edit_inner(EditOp::MoveObject { id, translation }, false)
            .map(|outcome| outcome.durability)
    }
}
