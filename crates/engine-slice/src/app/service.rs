//! The project/application service boundary (R2-D2, audit §7.3).
//!
//! ONE boundary for every project operation the editor, the CLI,
//! and their tests drive: create/open/close, load/save the authored
//! document, register/read/verify assets, apply a validated edit,
//! undo/redo, derive the play instance, recover from interruption,
//! and report the persistence layer's durability outcome honestly.
//! Callers no longer compose journal + campaign details themselves.
//!
//! The split this module owns (R2-D0 §3.4): [`ProjectRuntime`] is
//! the campaign/session machinery, [`SceneDocument`] is the authored
//! value, and this service holds both plus the undo history. The
//! runtime never receives mutable access to the authored document:
//! edits are value-producing ([`SceneDocument::with_object`]) and
//! are adopted only after the journal's append is accepted.
//!
//! DURABILITY IS NEVER BLURRED. [`ProjectService::save_document`]
//! returns the persistence layer's [`AppendOutcome`] verbatim:
//! `Accepted` means exactly the tier it carries,
//! `RejectedStaleParent` means the candidate was not installed, and
//! `Unknown` means the outcome cannot be established — the service
//! never converts uncertainty into a confirmation or a silent retry.
//! The editing conveniences preserve the historical hub/CLI refusal
//! strings while carrying the typed outcome in [`ServiceError`].

use std::fmt;
use std::path::Path;

use engine_persist::{AppendOutcome, SqliteMedium};

use super::ProjectRuntime;
use super::scene::{
    self, AssetRef, DocumentDecodeLimits, DocumentHead, SceneDefinition, SceneDocument,
    SceneObject, triples_bit_identical,
};

#[cfg(feature = "presentation")]
use super::journal::JournalUndo;
#[cfg(feature = "presentation")]
use super::ops::{OpStack, SceneField, SceneOp};
use super::play::PlaySession;

/// The production document-decode reserve budget (R2-D0 §7 row 5).
///
/// D1 made the reserve a mandatory caller decision; the service owns
/// the production number. 64 MiB admits the full object-count ceiling
/// (`2^16` objects at the current value size) together with the full
/// derived asset-union ceiling (`2^20` references), while a document
/// whose transient reservations exceed the budget refuses typed as
/// [`engine_core::SaveError::Limit`] before allocation. This is a
/// decode budget, not a claim that a 64 MiB document is an honest
/// authored scene.
pub const DOCUMENT_DECODE_RESERVE_BYTES: u64 = 64 * 1024 * 1024;

/// The service's production decode budget, constructed through the
/// mandatory D1 seam (no `Default`, no unbounded escape hatch).
pub const DOCUMENT_DECODE_LIMITS: DocumentDecodeLimits =
    DocumentDecodeLimits::new(DOCUMENT_DECODE_RESERVE_BYTES);

/// A typed service refusal: either an ordinary operation refusal
/// (the historical message, preserved for the UI/CLI surfaces) or a
/// durability outcome the caller must reconcile rather than guess.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceError {
    /// A validation, lifecycle, I/O, or decode refusal.
    Refusal(String),
    /// The append completed with a non-accepted outcome. The outcome
    /// is carried as-is (R2-D0 §6): a stale parent is a definite
    /// refusal; an unknown outcome is uncertainty, never a failure
    /// claim and never a success claim.
    Durability(AppendOutcome),
}

impl ServiceError {
    /// The stale-parent/unknown message the pre-D2 scene seam
    /// surfaced; kept verbatim for the hub error line and CLI.
    fn durability_message(outcome: &AppendOutcome) -> String {
        match outcome {
            AppendOutcome::Accepted { .. } => "the authored scene save was accepted".to_owned(),
            AppendOutcome::RejectedStaleParent { .. } => {
                "the project changed during the edit. Reopen it before retrying".to_owned()
            }
            AppendOutcome::Unknown { reason } => format!(
                "the scene save outcome is uncertain ({reason:?}). Reopen the project to recover it"
            ),
        }
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refusal(message) => formatter.write_str(message),
            Self::Durability(outcome) => formatter.write_str(&Self::durability_message(outcome)),
        }
    }
}

impl std::error::Error for ServiceError {}

impl From<String> for ServiceError {
    fn from(message: String) -> Self {
        Self::Refusal(message)
    }
}

impl From<&str> for ServiceError {
    fn from(message: &str) -> Self {
        Self::Refusal(message.to_owned())
    }
}

impl From<ServiceError> for String {
    fn from(error: ServiceError) -> Self {
        error.to_string()
    }
}

/// The service result alias — ordinary operation errors and typed
/// durability outcomes share one error channel.
pub type ServiceResult<T> = Result<T, ServiceError>;

/// Bit-exact document identity for the FA-24 no-op — every field
/// the wire carries, compared the way the encoder writes it (the
/// #224 hotfix's `documents_bit_identical`, carried to its
/// COMPLETE form by the wave-1a lane: the hotfix was written
/// against the pre-#221 `SceneObject` and did not compare the
/// instance-reference field, the definition watermark, or the
/// definitions collection — an incomplete form would wrongly no-op
/// real definition-only and instance-only changes, silently
/// dropping them from the journal; the complete form is the
/// composition the orchestrator ruled this lane owns. The ladder's
/// step 2 carries the same law to the transform triples: the
/// rotation and scale fields compare by bit pattern through the
/// one seam, so a rotation-only or scale-only change — including a
/// signed-zero flip or a return to the default that drops the
/// section — is a REAL revision, never a suppressed edit. The
/// ladder's step 3 carries it to the parent reference: `Option<u64>`
/// compares BIT-EXACTLY BY TYPE — integer equality admits no
/// signed-zero class — so a parent-only change (a re-parent, a
/// detach-to-root that drops the section) is a real revision,
/// never a suppressed edit).
/// Translations, rotations, and scales compare by bit pattern (see
/// [`triples_bit_identical`] — `f32 ==` equates signed zeros);
/// every other field is bit-exact by type. `PartialEq` on
/// [`SceneDocument`] equates signed-zero translations, so the
/// no-op condition must not use it: a candidate whose save bytes
/// differ from the head's is a real revision, never a suppressed
/// edit.
fn documents_bit_identical(candidate: &SceneDocument, current: &SceneDocument) -> bool {
    candidate.next_id() == current.next_id()
        && candidate.next_definition_id() == current.next_definition_id()
        && candidate.objects().len() == current.objects().len()
        && candidate.definitions().len() == current.definitions().len()
        && candidate
            .objects()
            .iter()
            .zip(current.objects())
            .all(|(candidate, current)| {
                candidate.id == current.id
                    && candidate.name == current.name
                    && triples_bit_identical(&candidate.translation, &current.translation)
                    && triples_bit_identical(&candidate.rotation, &current.rotation)
                    && triples_bit_identical(&candidate.scale, &current.scale)
                    && candidate.parent == current.parent
                    && candidate.assets == current.assets
                    && candidate.definition == current.definition
            })
        && candidate
            .definitions()
            .iter()
            .zip(current.definitions())
            .all(|(candidate, current)| {
                candidate.id == current.id
                    && candidate.name == current.name
                    && candidate.assets == current.assets
            })
}

/// One validated edit request for the D2 single-object authoring
/// surface (FA-13: ONE command — the historical `SetTranslation`
/// twin and the `EditOperation`/`ProjectEdit` aliases are retired;
/// no on-disk or wire spelling ever carried them, so no externally
/// committed form exists to keep compiling — the compatibility
/// surface is the receipt and error contracts, unchanged). D3
/// extends this enum as the document grows; callers never reach
/// into the runtime to mutate it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EditOp {
    /// Set one object's whole translation (the gizmo/inspector
    /// operation — the numeric edit and the drag are ONE command,
    /// the owner's M3 ruling; revision-level undo at D2, OD-10).
    MoveObject { id: u64, translation: [f32; 3] },
}

impl EditOp {
    fn id(self) -> u64 {
        let Self::MoveObject { id, .. } = self;
        id
    }

    fn translation(self) -> [f32; 3] {
        let Self::MoveObject { translation, .. } = self;
        translation
    }
}

/// The receipt for one applied edit: what changed and the accepted
/// durability outcome. `durability` is `None` only for an honest
/// no-op (the requested value already equalled the document), which
/// appends nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct EditOutcome {
    pub object: u64,
    pub translation: [f32; 3],
    pub changed: bool,
    pub durability: Option<AppendOutcome>,
}

/// The receipt for one undo/redo step. `applied` is false when the
/// requested direction had no history; `durability` is the accepted
/// append when the step journaled (a step that restores an already
/// durable value honestly appends nothing).
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryOutcome {
    /// The target of the applied operation, including recovered moves.
    pub object: Option<u64>,
    pub applied: bool,
    pub translation: Option<[f32; 3]>,
    pub durability: Option<AppendOutcome>,
}

/// The receipt for one document save (FA-24's ruled contract): what
/// kind of save it was and the durability outcome it produced.
/// `changed` is false ONLY for the honest no-op — the requested
/// document already equalled the value the journal head stores, so
/// nothing was appended and no durability is claimed
/// (`durability: None`), mirroring [`EditOutcome`]'s no-op. A real
/// save — including the required first v1→v2 upgrade of a migrated
/// head and the first durable scene event of an unfounded chain —
/// is `changed: true` with the raw [`AppendOutcome`] carried as-is
/// for the caller to reconcile.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveOutcome {
    /// Whether this save was the honest no-op (`false`) or a real
    /// save attempt (`true` — including attempts whose outcome was
    /// rejected or uncertain: a real attempt is not a no-op, and
    /// `durability` carries the raw outcome for the caller to
    /// reconcile; only an accepted append actually installs a
    /// revision).
    pub changed: bool,
    /// The append outcome of a real save; `None` only for the
    /// no-op.
    pub durability: Option<AppendOutcome>,
}

/// The one project/application boundary.
///
/// `ProjectService` owns the runtime (campaign machinery + journal
/// lock), the authored [`SceneDocument`], and — in the presentation
/// composition — the in-session op stack and the journal-recovered
/// undo tail. The runtime never receives `&mut SceneDocument`.
pub struct ProjectService {
    // Keep one validated writer under the runtime journal lock. Drop the
    // connection before releasing the lock, including on an implicit drop.
    writer: SqliteMedium,
    runtime: ProjectRuntime,
    document: SceneDocument,
    #[cfg(feature = "presentation")]
    ops: OpStack,
    #[cfg(feature = "presentation")]
    history: JournalUndo,
    /// The D2 single-object compatibility view's stand-in for the
    /// EXPLICITLY-EMPTIED document (OD-1's owner-ruled product
    /// state — deletion-to-empty): the born default, the same value
    /// the v1 walk returned for an unfounded chain. The v2 walk's
    /// unfounded chain holds that object for real (a one-object
    /// document), so this stand-in serves only the emptied shape —
    /// a READ-ONLY presentation convenience. Every write door is
    /// explicit about the empty scene and refuses by name (the
    /// edit channel, the raw save's structure law, the asset
    /// attach), so nothing the stand-in presents can reach the
    /// journal. D3's stable selection replaces the view.
    empty_object: SceneObject,
    /// Set when an append's outcome is `Unknown`: the honest state
    /// is "reopen to reconcile", never a guessed success/failure.
    recovery_required: bool,
    /// The non-accepted outcome that closed the write channel until
    /// reopen. `Unknown` may mean the candidate installed; a stale
    /// parent definitely did not, but its successor is unknown to
    /// this service's authored value. Neither may be followed by a
    /// write derived from the now-untrusted in-memory value.
    write_refusal: Option<AppendOutcome>,
    /// Whether the journal head's scene content IS the current
    /// document's v2 encoding — the FA-24 no-op condition. False
    /// after opening a v1 head (the required first upgrade is a
    /// real revision, never suppressed) or an unfounded chain (the
    /// first save is the first durable scene event), false while a
    /// non-accepted outcome leaves the head's content unproven, and
    /// re-established by every accepted append.
    head_stores_document: bool,
}

impl ProjectService {
    /// Creates a project directory, publishes its runtime snapshot,
    /// and mints the v2 born authored document (D1's ratified
    /// upgrade: the born document embeds the pinned v1 born form).
    pub fn create(root: &Path) -> ServiceResult<Self> {
        let runtime = ProjectRuntime::create(root).map_err(ServiceError::Refusal)?;
        let born = SceneDocument::from_v1_object(&SceneObject::default()).map_err(|error| {
            ServiceError::Refusal(format!("initialize the authored scene: {error}"))
        })?;
        let writer = SqliteMedium::open_existing(runtime.root.join("store.db"))
            .map_err(|error| ServiceError::Refusal(format!("open project database: {error}")))?;
        let mut service = Self {
            writer,
            runtime,
            document: born.clone(),
            #[cfg(feature = "presentation")]
            ops: OpStack::new(),
            #[cfg(feature = "presentation")]
            history: JournalUndo::default(),
            empty_object: SceneObject::default(),
            recovery_required: false,
            write_refusal: None,
            head_stores_document: false,
        };
        // The born document is the create operation's own initial
        // value: this is its FIRST durable event, so it deliberately
        // uses the append path rather than the no-op-aware public
        // save surface.
        match service.append_document(&born)? {
            AppendOutcome::Accepted { .. } => Ok(service),
            other => Err(ServiceError::Durability(other)),
        }
    }

    /// Opens a project through recovery: the campaign snapshot and
    /// the authored-document head are both recovered from the
    /// journal, and the undo tail is rebuilt from the scene-family
    /// chain (v1 and v2 records each decoded by their own domain).
    /// This is also the service's recovery-from-interruption entry.
    /// The FA-24 no-op condition is recovered with the value: a
    /// `/2` head already stores the document (an identical re-save
    /// appends nothing), a v1 head owes its first upgrade (a real
    /// revision), and an unfounded chain owes its first durable
    /// scene event.
    pub fn open(root: &Path) -> ServiceResult<Self> {
        let runtime = ProjectRuntime::open(root).map_err(ServiceError::Refusal)?;
        let (mut writer, record) = SqliteMedium::open_existing_with_latest(
            runtime.root.join("store.db"),
            scene::SCENE_FAMILY.as_bytes(),
        )
        .map_err(|error| {
            ServiceError::Refusal(format!("read project {}: {error}", runtime.root.display()))
        })?;
        let (document, head_stores_document) = Self::decode_head(&mut writer, record)?;
        #[cfg(feature = "presentation")]
        let history = {
            let head = writer.verified_head();
            let history = JournalUndo::recover_on(&mut writer);
            if writer.verified_head() != head {
                return Err(ServiceError::Refusal(
                    "The project changed during recovery. Reopen it.".to_owned(),
                ));
            }
            history
        };
        Ok(Self {
            writer,
            runtime,
            document,
            #[cfg(feature = "presentation")]
            ops: OpStack::new(),
            #[cfg(feature = "presentation")]
            history,
            empty_object: SceneObject::default(),
            recovery_required: false,
            write_refusal: None,
            head_stores_document,
        })
    }

    /// The explicit name for the recovery-from-interruption
    /// operation (R2-D0 §6: reopen-and-walk). It is exactly
    /// [`Self::open`]; an interrupted or uncertain save reconciles
    /// under the journal lock, never by a guessed retry.
    pub fn recover_from_interruption(root: &Path) -> ServiceResult<Self> {
        Self::open(root)
    }

    /// Runs the campaign's graceful close checkpoint before
    /// releasing its lock.
    pub fn close(self) -> ServiceResult<()> {
        drop(self.writer);
        self.runtime.close().map_err(ServiceError::Refusal)
    }

    /// The project directory.
    pub fn root(&self) -> &Path {
        &self.runtime.root
    }

    /// The project name (the directory's non-empty Unicode name).
    pub fn name(&self) -> &str {
        &self.runtime.name
    }

    /// The runtime clock's current tick (informational for the CLI
    /// and the save tick).
    pub fn clock_tick(&self) -> u64 {
        self.runtime.spine.clock().0
    }

    /// The authored document, read-only. The runtime receives no
    /// mutable view (R2-D0 §2.2).
    pub fn document(&self) -> &SceneDocument {
        &self.document
    }

    /// The recovered region director — the runtime's read-only
    /// projection/session state, exposed for the same read surfaces
    /// that inspect an open project's clock.
    pub fn director(&self) -> &crate::region::RegionDirector {
        &self.runtime.director
    }

    /// The D2 single-object compatibility view: the first held
    /// object, or — for the explicitly-emptied document (OD-1's
    /// deletion-to-empty product state) — the born-default
    /// stand-in, the v1 unfounded-chain presentation precedent.
    /// The stand-in is READ-ONLY presentation: every write door
    /// (the edit channel, the raw save, the asset attach) refuses
    /// on the empty scene by name, so the emptied state is never
    /// fabricated back into the journal, and the document's own
    /// collection views ([`Self::objects`], [`Self::object_with`])
    /// carry the explicit truth. D3 replaces this view with stable
    /// selection over [`Self::document`]'s collection; the service
    /// never hands out a mutable object.
    pub fn object(&self) -> &SceneObject {
        self.document
            .objects()
            .first()
            .unwrap_or(&self.empty_object)
    }

    /// The authored objects, canonical ascending-id order — the
    /// D3-facing collection view (D2 edits still address one
    /// validated object at a time).
    pub fn objects(&self) -> &[SceneObject] {
        self.document.objects()
    }

    /// Whether an uncertain append requires reopen-and-reconcile
    /// before its durability can be claimed.
    pub fn recovery_required(&self) -> bool {
        self.recovery_required
    }

    /// Loads the authored document at the journal head — v2 by its
    /// `/2` decoder, a v1 head through the explicit migration. This
    /// read does not replace the service's current value; `open` is
    /// the boundary operation that loads into a live session.
    pub fn load_document(&self) -> ServiceResult<SceneDocument> {
        // An explicit audit must observe disk independently of the writer.
        let root = self.root();
        let (mut audit, record) = SqliteMedium::open_read_only_with_latest(
            root.join("store.db"),
            scene::SCENE_FAMILY.as_bytes(),
        )
        .map_err(|error| {
            ServiceError::Refusal(format!("read project {}: {error}", root.display()))
        })?;
        Self::decode_head(&mut audit, record).map(|(document, _)| document)
    }

    fn decode_head(
        medium: &mut SqliteMedium,
        record: Option<engine_persist::RevisionRecord>,
    ) -> ServiceResult<(SceneDocument, bool)> {
        match scene::decode_document_record(medium, record, &DOCUMENT_DECODE_LIMITS)
            .map_err(ServiceError::Refusal)?
        {
            DocumentHead::Document(document) => Ok((document, true)),
            DocumentHead::Migrated(document) | DocumentHead::Unfounded(document) => {
                Ok((document, false))
            }
        }
    }

    /// Saves the authored document as one journal revision. The
    /// receipt is FA-24's ruled contract: a candidate identical to
    /// the value the journal head already stores is an honest NO-OP
    /// (`changed: false`, `durability: None`, mirroring
    /// [`EditOutcome`]'s no-op) — it appends nothing, so the head
    /// identity, the byte content, and the recovery walk's
    /// revision allowance stay untouched. Every other save is a
    /// real revision with the raw [`AppendOutcome`] carried as-is
    /// (R2-D0 §6): the service's current document advances only on
    /// `Accepted`; `Unknown` also sets
    /// [`Self::recovery_required`]. The write gate PRECEDES the
    /// no-op (a stale or uncertain append still refuses — the
    /// durability battery's witnesses), and the required first
    /// v1→v2 upgrade is never suppressed (a migrated head does not
    /// store the document's bytes, so its first save is real).
    pub fn save_document(&mut self, document: &SceneDocument) -> ServiceResult<SaveOutcome> {
        self.ensure_writable()?;
        // (The bit-exact no-op law) A candidate whose save bytes
        // differ from the head's is a real revision, never a
        // suppressed edit: translations compare by bit pattern (a
        // signed-zero flip changes the bytes — `f32 ==` would
        // equate it) and EVERY field the wire carries is compared
        // (the #224 law, complete over the ladder's fields — see
        // [`documents_bit_identical`]). `PartialEq` is not the
        // condition: it equates signed-zero translations.
        if self.head_stores_document && documents_bit_identical(document, &self.document) {
            return Ok(SaveOutcome {
                changed: false,
                durability: None,
            });
        }
        let before = self.document.clone();
        let outcome = self.append_document(document)?;
        if matches!(outcome, AppendOutcome::Accepted { .. }) {
            self.record_saved_transition(&before, document);
        }
        Ok(SaveOutcome {
            changed: true,
            durability: Some(outcome),
        })
    }

    /// The service write gate: after a non-accepted outcome, NO
    /// operation that could claim progress from the now-untrusted
    /// in-memory value is allowed — not even a no-op save/undo/redo.
    /// Reopen is the only exit.
    pub(super) fn ensure_writable(&self) -> ServiceResult<()> {
        match &self.write_refusal {
            Some(refusal) => Err(ServiceError::Durability(refusal.clone())),
            None => Ok(()),
        }
    }

    /// D2's accepted successor law. The operation surface edits the
    /// existing object collection in place; structural changes and
    /// watermark movement belong to D3's create/remove operations.
    /// A raw document save may change the existing objects' values
    /// and the existing definitions' values (names, transforms —
    /// translation, rotation, scale — and reference sets), but may
    /// not smuggle in a different collection, a
    /// different instance wiring the value seams did not produce,
    /// or a lower persisted identity watermark — on EITHER
    /// watermark.
    fn validate_successor(&self, candidate: &SceneDocument) -> ServiceResult<()> {
        if candidate.next_id() < self.document.next_id() {
            return Err(ServiceError::Refusal(
                "the authored scene save would move the id watermark backwards".to_owned(),
            ));
        }
        if candidate.next_definition_id() < self.document.next_definition_id() {
            return Err(ServiceError::Refusal(
                "the authored scene save would move the definition id watermark backwards"
                    .to_owned(),
            ));
        }
        let same_structure = candidate.next_id() == self.document.next_id()
            && candidate.next_definition_id() == self.document.next_definition_id()
            && candidate.objects().len() == self.document.objects().len()
            && candidate
                .objects()
                .iter()
                .zip(self.document.objects())
                .all(|(candidate, current)| candidate.id == current.id)
            && candidate.definitions().len() == self.document.definitions().len()
            && candidate
                .definitions()
                .iter()
                .zip(self.document.definitions())
                .all(|(candidate, current)| candidate.id == current.id);
        if !same_structure {
            return Err(ServiceError::Refusal(
                "the authored scene save changes the document structure outside the service's edit operations"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    /// The typed append channel. A non-accepted outcome closes the
    /// write side until reopen, because the next candidate would be
    /// derived from an authored value that is no longer known to
    /// match the journal's head. `Unknown` additionally marks the
    /// recovery obligation; a stale parent is a definite refusal
    /// with a different required message, never conflated with it.
    fn append_document(&mut self, document: &SceneDocument) -> ServiceResult<AppendOutcome> {
        self.ensure_writable()?;
        self.validate_successor(document)?;
        self.append_under_authority(document)
    }

    /// The structural successor law (D3): the successor was built
    /// INTERNALLY from the current value by the structural
    /// operations — never handed in by a caller — so the raw-save
    /// structure refusal does not apply. The law that does apply is
    /// the watermarks': the successor's object AND definition
    /// watermarks are at least the current ones (a structural op
    /// never lowers either — the never-reuse lineage invariant,
    /// journal-enforced per D0 §3.1, now on both id spaces).
    fn append_structural_document(
        &mut self,
        successor: &SceneDocument,
    ) -> ServiceResult<AppendOutcome> {
        self.ensure_writable()?;
        if successor.next_id() < self.document.next_id() {
            return Err(ServiceError::Refusal(
                "the structural edit would move the id watermark backwards".to_owned(),
            ));
        }
        if successor.next_definition_id() < self.document.next_definition_id() {
            return Err(ServiceError::Refusal(
                "the structural edit would move the definition id watermark backwards".to_owned(),
            ));
        }
        self.append_under_authority(successor)
    }

    /// The shared append body under the session's authority: the
    /// one journal path every write takes (the CAS append, the
    /// outcome absorption). FA-05's save-side gate: every successor
    /// is admitted under the PRODUCTION decode limits before any
    /// journal work — a value decoded under larger caller limits
    /// (or forged through any future seam) cannot be appended as a
    /// revision the project could not reopen (the review's
    /// blocker-2 second half).
    fn append_under_authority(&mut self, document: &SceneDocument) -> ServiceResult<AppendOutcome> {
        document.admit(&DOCUMENT_DECODE_LIMITS).map_err(|error| {
            ServiceError::Refusal(format!(
                "the save would produce a revision the project cannot reopen: {error}"
            ))
        })?;
        self.runtime
            .assert_authoritative()
            .map_err(ServiceError::Refusal)?;
        let outcome = scene::save_document(
            &mut self.writer,
            document,
            self.runtime.spine.clock().as_u64(),
        )
        .map_err(ServiceError::Refusal)?;
        self.absorb_outcome(document, &outcome);
        Ok(outcome)
    }

    /// A directly saved translation is the same revision-level undo
    /// fact as an edit-driven one: the journal is the history, so the
    /// in-session stack must see the transition immediately rather
    /// than only after a reopen. Asset-only transitions are not
    /// undoable moves (the M5 pair-diff law), so they record nothing.
    #[cfg(feature = "presentation")]
    fn record_saved_transition(&mut self, before: &SceneDocument, after: &SceneDocument) {
        if let ([before], [after]) = (before.objects(), after.objects())
            && before.id == after.id
            && !triples_bit_identical(&before.translation, &after.translation)
        {
            self.ops.commit(SceneOp {
                object: after.id,
                field: SceneField::Translation,
                before: before.translation,
                after: after.translation,
            });
        }
    }

    #[cfg(not(feature = "presentation"))]
    fn record_saved_transition(&mut self, _before: &SceneDocument, _after: &SceneDocument) {}

    /// The one outcome-adoption rule (R2-D0 §6): only `Accepted`
    /// advances the service's authored value. `Unknown` marks the
    /// recovery obligation; a stale parent leaves the known-good
    /// value untouched without claiming uncertainty. Both close
    /// the write channel until reopen — neither is a retry hint.
    /// The first caller still receives the raw outcome; this
    /// function never converts it into a different result. The
    /// FA-24 no-op condition follows the outcome: an accepted
    /// append means the head now stores the appended value; a
    /// non-accepted outcome leaves the head's content unproven (a
    /// foreign revision, or an uncertain install), so the flag
    /// drops until reopen re-derives it from the chain.
    fn absorb_outcome(&mut self, document: &SceneDocument, outcome: &AppendOutcome) {
        match outcome {
            AppendOutcome::Accepted { .. } => {
                self.document = document.clone();
                self.recovery_required = false;
                self.write_refusal = None;
                self.head_stores_document = true;
            }
            AppendOutcome::Unknown { .. } => {
                self.recovery_required = true;
                self.write_refusal = Some(outcome.clone());
                self.head_stores_document = false;
            }
            AppendOutcome::RejectedStaleParent { .. } => {
                self.write_refusal = Some(outcome.clone());
                self.head_stores_document = false;
            }
        }
    }

    /// The typed edit-channel view of one raw append outcome:
    /// accepted passes through; every other outcome is a
    /// [`ServiceError::Durability`] carrying it as-is, never a
    /// success and never a guessed failure.
    fn require_accepted(outcome: AppendOutcome) -> ServiceResult<AppendOutcome> {
        match outcome {
            AppendOutcome::Accepted { .. } => Ok(outcome),
            other => Err(ServiceError::Durability(other)),
        }
    }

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
    /// ([`SceneDocument::with_object`]): the instance-reference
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
    /// seam ([`SceneDocument::with_object`]): the field-integrity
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
    /// ([`SceneDocument::with_object`]): the parent admission is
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

    /// Derives the runtime play instance from a WORKING translation
    /// (the hub passes the edit machine's value — the room the
    /// author sees is the room that plays). The session owns its
    /// derived world and holds no reference to this service or its
    /// document: runtime changes cannot reach authored data.
    pub fn derive_play_instance(&self, working_translation: [f32; 3]) -> PlaySession {
        PlaySession::start(working_translation)
    }

    /// The same derivation from the durable document value — for
    /// callers (CLI/tests) that play the saved scene.
    pub fn derive_saved_play_instance(&self) -> PlaySession {
        PlaySession::start(self.object().translation)
    }
}

impl fmt::Debug for ProjectService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProjectService")
            .field("root", &self.runtime.root)
            .field("name", &self.runtime.name)
            .field("document", &self.document)
            .field("recovery_required", &self.recovery_required)
            .field("write_refusal", &self.write_refusal)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use engine_core::Encoder;
    use engine_persist::hash::{Hash, hash_object};
    use engine_persist::{
        CanonicalMedium, SqliteFaultAction, SqliteFaultControl, SqliteFaultPoint, SqliteMedium,
        SqliteMediumConfig, SyncTier, UnknownReason,
    };

    use super::super::{AssetError, AssetKind, AssetRef};
    use super::*;

    static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

    fn scratch_root() -> PathBuf {
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-service-{}-{seq}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    /// Scratch cleanup is test mechanics only. Windows cannot unlink
    /// a database another handle still has open, and even after every
    /// owner has dropped, the OS/AV release can lag the final close.
    /// Retry only that sharing violation, bounded; every other error
    /// and an exhausted budget stay a hard failure.
    #[cfg(windows)]
    fn remove_scratch_root(root: &Path) {
        use std::time::{Duration, Instant};

        let started = Instant::now();
        let mut backoff = Duration::from_millis(10);
        loop {
            match fs::remove_dir_all(root) {
                Ok(()) => break,
                Err(error)
                    if error.raw_os_error() == Some(32)
                        && started.elapsed() < Duration::from_secs(2) =>
                {
                    std::thread::sleep(backoff);
                    backoff = (backoff * 2).min(Duration::from_millis(50));
                }
                Err(error) => panic!("remove scratch project {}: {error}", root.display()),
            }
        }
    }

    #[cfg(not(windows))]
    fn remove_scratch_root(root: &Path) {
        fs::remove_dir_all(root).unwrap();
    }

    /// A real pre-D2 project: runtime snapshot plus v1 scene
    /// revisions through the frozen test-tier v1 seam.
    fn create_v1_project(dir: &Path, moves: &[[f32; 3]]) {
        let runtime = ProjectRuntime::create(dir).unwrap();
        let mut medium = SqliteMedium::open_existing(runtime.root.join("store.db")).unwrap();
        let mut object = SceneObject::default();
        scene::save(&mut medium, &object, runtime.spine.clock().as_u64()).unwrap();
        for translation in moves {
            object.translation = *translation;
            scene::save(&mut medium, &object, runtime.spine.clock().as_u64()).unwrap();
        }
        drop(medium);
        runtime.close().unwrap();
    }

    /// Production retains the session writer. This test opens the
    /// same store with the existing SQLite fault seam and/or places
    /// one foreign write after the service's advisory parent read.
    /// Every other step is the production outcome-adoption path:
    /// the raw `AppendOutcome` is absorbed exactly as `append_document`
    /// absorbs it, so the witnesses below are about real persistence
    /// outcomes, not fabricated enum values.
    impl ProjectService {
        fn append_document_for_test(
            &mut self,
            document: &SceneDocument,
            fault: Option<SqliteFaultControl>,
            before_append: impl FnOnce() -> Result<(), String>,
        ) -> ServiceResult<AppendOutcome> {
            if let Some(refusal) = &self.write_refusal {
                return Err(ServiceError::Durability(refusal.clone()));
            }
            self.runtime
                .assert_authoritative()
                .map_err(ServiceError::Refusal)?;
            let mut medium = SqliteMedium::open_with(
                self.root().join("store.db"),
                &SqliteMediumConfig::default(),
                fault,
            )
            .map_err(|error| ServiceError::Refusal(format!("open project database: {error}")))?;
            let outcome = scene::save_document_with_before_append(
                &mut medium,
                document,
                self.runtime.spine.clock().as_u64(),
                before_append,
            )
            .map_err(ServiceError::Refusal)?;
            self.absorb_outcome(document, &outcome);
            Ok(outcome)
        }
    }

    /// The authored-scene head's content bytes from a project's
    /// store — the same read-only head-to-parent family walk the
    /// service's load performs (the document battery's
    /// `scene_content` shape).
    fn scene_content_bytes(medium: &mut SqliteMedium) -> Vec<u8> {
        let mut next = medium.head().unwrap();
        while let Some(id) = next {
            let record = medium.read_record(&id).unwrap();
            if record
                .idempotency_key
                .as_deref()
                .is_some_and(|key| key.starts_with(b"postrust/editor-scene/"))
            {
                let [hash] = record.content_refs.as_slice() else {
                    panic!("the authored scene revision references one object");
                };
                return medium.read_object(hash).unwrap();
            }
            next = record.parent;
        }
        panic!("no authored scene revision");
    }

    fn admitted_asset(domain: &str, payload: &[u8]) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str(domain);
        encoder.write_bytes(payload);
        encoder.into_bytes()
    }

    /// D2 (a): create/open/close are one boundary, and the born
    /// document is the v2 one-object value. The load/save half is
    /// asserted against the same service value, never by composing
    /// journal and campaign internals in the caller.
    #[test]
    fn the_service_owns_create_open_load_save_and_close() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        assert_eq!(service.root(), dir.canonicalize().unwrap());
        assert_eq!(service.name(), "project");
        assert_eq!(service.objects().len(), 1);
        assert_eq!(service.object().id, 1);
        assert_eq!(service.document().next_id(), 2);
        assert_eq!(service.load_document().unwrap(), *service.document());
        assert!(!service.recovery_required());

        let mut edited = service.document().clone();
        let mut object = service.object().clone();
        object.translation = [1.25, 0.0, -1.5];
        edited = edited.with_object(object).unwrap();
        let initial_walk = service.writer.walk_stats().cold_walk_records;
        let outcome = service.save_document(&edited).unwrap();
        assert!(outcome.changed);
        let Some(AppendOutcome::Accepted { id, .. }) = outcome.durability else {
            panic!("the edit must commit");
        };
        // Independent reads must not replace the verified writer. Its
        // head advances without walking the already validated prefix.
        assert_eq!(service.writer.verified_head(), Some(id));
        assert_eq!(service.writer.walk_stats().cold_walk_records, initial_walk);
        assert_eq!(service.writer.walk_stats().last_append_walked, 0);
        assert_eq!(service.document(), &edited);
        assert_eq!(service.load_document().unwrap(), edited);
        service.close().unwrap();

        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document(), &edited);
        assert_eq!(reopened.object().translation, [1.25, 0.0, -1.5]);
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D2 (b): register/read/verify are service operations; the
    /// typed asset refusals survive the boundary unchanged, and
    /// verification notices corruption rather than repairing it.
    #[test]
    fn the_service_registers_reads_and_verifies_assets_with_typed_refusals() {
        let root = scratch_root();
        let dir = root.join("project");
        let service = ProjectService::create(&dir).unwrap();
        let bytes = admitted_asset("postrust/test-asset/1", b"mesh-bytes");
        let reference = service
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap()
            .reference;
        assert_eq!(
            service
                .register_asset(AssetKind::StaticMesh, bytes.clone())
                .unwrap()
                .reference,
            reference,
            "the same admitted bytes dedup to one identity"
        );
        assert_eq!(service.read_asset(&reference).unwrap(), bytes);
        service.verify_asset(&reference).unwrap();

        let missing = AssetRef {
            kind: AssetKind::StaticMesh,
            hash: hash_object(b"a different asset"),
        };
        assert!(matches!(
            service.read_asset(&missing),
            Err(AssetError::Missing { hash }) if hash == missing.hash
        ));
        assert!(matches!(
            service.verify_asset(&missing),
            Err(AssetError::Missing { hash }) if hash == missing.hash
        ));

        let inadmissible = service
            .register_asset(AssetKind::StaticMesh, b"not canonical".to_vec())
            .unwrap_err();
        assert!(matches!(inadmissible, AssetError::Inadmissible { .. }));

        let path = dir.join("assets").join(reference.hash.hex());
        fs::write(&path, b"corrupted evidence").unwrap();
        assert!(matches!(
            service.read_asset(&reference),
            Err(AssetError::Corrupt { hash }) if hash == reference.hash
        ));
        assert!(matches!(
            service.verify_asset(&reference),
            Err(AssetError::Corrupt { hash }) if hash == reference.hash
        ));
        assert!(
            path.exists(),
            "corruption is evidence: verify/read never repair or delete it"
        );
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D2 (c): the validated edit operation is value-producing,
    /// its ordinary refusals stay typed, and a no-op appends
    /// nothing (no durability claim without a durable event).
    #[test]
    fn the_service_validates_edits_and_keeps_no_ops_honest() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        let born = service.object().translation;

        let non_finite = service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [f32::NAN, 0.0, 0.0],
            })
            .unwrap_err();
        assert_eq!(
            non_finite,
            ServiceError::Refusal("translation coordinates must be finite".to_owned())
        );
        let unknown = service
            .apply_edit(EditOp::MoveObject {
                id: id + 100,
                translation: [1.0, 2.0, 3.0],
            })
            .unwrap_err();
        assert_eq!(
            unknown,
            ServiceError::Refusal(format!("the scene has no object with ID {}", id + 100))
        );

        let no_op = service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: born,
            })
            .unwrap();
        assert!(!no_op.changed);
        assert_eq!(no_op.durability, None);
        assert_eq!(service.object().translation, born);

        let moved = service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [1.0, 2.0, 3.0],
            })
            .unwrap();
        assert!(moved.changed);
        assert!(matches!(
            moved.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        assert_eq!(service.object().translation, [1.0, 2.0, 3.0]);
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D2 (c), the FA-05 service leg: the value-op admission gap the
    /// audit reproduced THROUGH this boundary. `attach_asset` edits
    /// the one object through `with_object`, so at the base tree the
    /// 4,097th reference SAVED a revision whose decode refuses at
    /// reopen — a legal identity with an unreadable payload. The
    /// admission rule (one rule set with the decoder) must refuse
    /// the 4,097th reference typed at the attach, having appended
    /// nothing: the old head, the old object, and every recorded
    /// reference remain readable, and the project reopens clean at
    /// the 4,096-reference ceiling.
    #[test]
    fn the_service_never_saves_a_revision_the_reopen_refuses() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        // The ceiling through the service's own value seam: 4,096
        // ascending identities on the one object — one save, and the
        // project reopens at the ceiling.
        let ceiling: Vec<AssetRef> = (0..4096u64)
            .map(|index| AssetRef {
                kind: AssetKind::StaticMesh,
                hash: Hash::from_bytes(&index.to_be_bytes().repeat(4)).unwrap(),
            })
            .collect();
        let mut object = service.object().clone();
        object.assets = ceiling;
        let edited = service.document().with_object(object).unwrap();
        let saved = service.save_document(&edited).unwrap();
        assert!(saved.changed);
        assert!(matches!(
            saved.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document(), &edited);
        assert_eq!(reopened.object().assets.len(), 4096);
        reopened.close().unwrap();

        // The 4,097th reference through the public attach operation
        // refuses typed (the shared parse's own error, carried
        // through the service's edit mapping) and appends nothing.
        let mut service = ProjectService::open(&dir).unwrap();
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);
        let over = AssetRef {
            kind: AssetKind::StaticMesh,
            hash: Hash::from_bytes(&4096u64.to_be_bytes().repeat(4)).unwrap(),
        };
        let refusal = service.attach_asset(over).unwrap_err().to_string();
        assert!(
            refusal.contains("asset-reference count 4097")
                && refusal.contains("exceeds its maximum 4096"),
            "the refusal is the decoder's own typed error: {refusal}"
        );
        // The old head, object, and references remain readable.
        assert_eq!(
            service.load_document().unwrap(),
            edited,
            "the refused attach left the authored value untouched"
        );
        assert_eq!(service.object().assets.len(), 4096);
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            audit.head().unwrap(),
            head,
            "the refused attach appended nothing"
        );
        drop(audit);
        service.close().unwrap();
        // And the project still reopens clean at the ceiling.
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document(), &edited);
        assert_eq!(reopened.object().assets.len(), 4096);
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D2 (c), the lineage half: a raw document save may change the
    /// existing objects' values, but it may not lower the persisted
    /// watermark or smuggle in D3 structural changes. A refused
    /// candidate leaves the journal and the known-good value
    /// untouched, and it is not a durability outcome.
    #[test]
    fn raw_saves_refuse_watermark_regression_and_d2_structure_changes() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let known = service.document().clone();
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);

        let empty = SceneDocument::empty();
        let refusal = service.save_document(&empty).unwrap_err();
        assert!(
            matches!(refusal, ServiceError::Refusal(ref message) if message.contains("watermark")),
            "{refusal:?}"
        );
        assert_eq!(service.document(), &known);
        assert!(!service.recovery_required());
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            audit.head().unwrap(),
            head,
            "the refused save appended nothing"
        );
        drop(audit);

        let mut multi = SceneDocument::from_v1_object(service.object()).unwrap();
        multi.create("Second".to_owned(), [1.0, 0.0, 0.0]).unwrap();
        let refusal = service.save_document(&multi).unwrap_err();
        assert!(
            matches!(refusal, ServiceError::Refusal(ref message) if message.contains("structure")),
            "{refusal:?}"
        );
        assert_eq!(service.document(), &known);
        assert!(!service.recovery_required());
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            audit.head().unwrap(),
            head,
            "a D3 structural change cannot enter through raw D2 save"
        );
        drop(audit);
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D2 (e): undo/redo are service operations, and the journal is
    /// the durable history: a restart rebuilds the tail while the
    /// in-session op stack starts empty.
    #[cfg(feature = "presentation")]
    #[test]
    fn the_service_undoes_redoes_and_recovers_history_after_restart() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [1.0, 0.0, 0.0],
            })
            .unwrap();
        service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [2.0, 0.0, 0.0],
            })
            .unwrap();
        assert_eq!(service.in_session_undo_depth(), 2);
        assert_eq!(service.undo_depth(), 2);

        let undone = service.undo().unwrap();
        assert!(undone.applied);
        assert_eq!(undone.translation, Some([1.0, 0.0, 0.0]));
        assert!(matches!(
            undone.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        assert_eq!(service.object().translation, [1.0, 0.0, 0.0]);
        assert!(service.can_redo());
        let redone = service.redo().unwrap();
        assert_eq!(redone.translation, Some([2.0, 0.0, 0.0]));
        assert_eq!(service.object().translation, [2.0, 0.0, 0.0]);
        service.close().unwrap();

        // A separate clean session: two saved moves, then restart.
        // The recovered tail is journal-derived, not the dead
        // session's op stack.
        let restart = root.join("restart");
        let mut service = ProjectService::create(&restart).unwrap();
        for translation in [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]] {
            service
                .apply_edit(EditOp::MoveObject { id, translation })
                .unwrap();
        }
        service.close().unwrap();

        let mut reopened = ProjectService::open(&restart).unwrap();
        assert_eq!(reopened.in_session_undo_depth(), 0);
        assert_eq!(reopened.undo_depth(), 2, "the journal tail recovered");
        assert_eq!(reopened.undo().unwrap().translation, Some([1.0, 0.0, 0.0]));
        assert_eq!(reopened.undo().unwrap().translation, Some([0.0, 0.0, 0.0]));
        assert_eq!(reopened.redo().unwrap().translation, Some([1.0, 0.0, 0.0]));
        assert_eq!(reopened.redo().unwrap().translation, Some([2.0, 0.0, 0.0]));
        assert!(!reopened.can_redo());
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// FA-24 (the audit's reproduced defect), the base-shape RED:
    /// saving the UNCHANGED document appends a real revision every
    /// time — 129 such saves consume the recovery walk's whole
    /// content allowance, so undo after reopen offers nothing (the
    /// base behavior this test pins the DEPARTURE from: 129
    /// Accepted head-advances, undo depth 0 after reopen). The
    /// ruled contract: the unchanged save is an honest no-op at the
    /// writable service boundary — the receipt mirroring
    /// `apply_edit`'s no-op (`changed: false`, `durability: None`),
    /// appending nothing, leaving the head identity and byte
    /// content untouched, and keeping the walk's allowance
    /// available for real edits. The write gate still precedes the
    /// no-op (a stale or uncertain append refuses first — the
    /// durability battery's own witnesses), and the first v1→v2
    /// upgrade is NEVER suppressed (a migrated head's first save is
    /// a real revision).
    #[test]
    fn repeated_saves_of_an_unchanged_document_append_nothing() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        // One meaningful edit — the real revision the history should
        // retain.
        service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [1.0, 0.0, 0.0],
            })
            .unwrap();
        service.close().unwrap();
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);

        // 129 identical saves — the count that consumed the walk's
        // entire content allowance at the base tree. Each is the
        // honest no-op: no revision, no durability claim.
        let mut service = ProjectService::open(&dir).unwrap();
        let identical = service.document().clone();
        for _ in 0..129 {
            let outcome = service.save_document(&identical).unwrap();
            assert!(!outcome.changed, "the unchanged save is a no-op");
            assert_eq!(
                outcome.durability, None,
                "no durability claim without a durable event"
            );
        }
        // The head identity is unchanged — and because the revision
        // identity is the content hash over the stored bytes, an
        // unchanged head is unchanged BYTE CONTENT.
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            audit.head().unwrap(),
            head,
            "129 unchanged saves appended nothing"
        );
        drop(audit);
        assert_eq!(
            service.load_document().unwrap(),
            identical,
            "the stored value is the saved value"
        );
        assert!(!service.recovery_required());
        service.close().unwrap();

        // Undo after reopen still reaches the real edit — at the
        // base tree the identical revisions consumed the walk's
        // whole allowance and the recovered depth was 0. Ordinary
        // undo/redo work after the no-ops. (The undo surface is the
        // presentation composition's; the headless build carries
        // the same journal, witnessed by the history batteries.)
        #[cfg(feature = "presentation")]
        {
            // The born translation (the state before the edit) is
            // this block's witness — the binding lives with it so
            // the headless composition compiles clean.
            let born = [0.0f32, 0.0, 0.0];
            let mut reopened = ProjectService::open(&dir).unwrap();
            assert_eq!(
                reopened.undo_depth(),
                1,
                "the real edit is the recoverable history"
            );
            let undone = reopened.undo().unwrap();
            assert!(undone.applied);
            assert_eq!(undone.translation, Some(born));
            assert_eq!(reopened.object().translation, born);
            let redone = reopened.redo().unwrap();
            assert_eq!(redone.translation, Some([1.0, 0.0, 0.0]));
            assert_eq!(reopened.object().translation, [1.0, 0.0, 0.0]);
            reopened.close().unwrap();
        }

        // Edit-away-and-back, a repeated explicit Save of the
        // returned value, and a real content change after a no-op:
        // every real change appends exactly once, every unchanged
        // save appends nothing, and the history reflects the real
        // edits only.
        let mut service = ProjectService::open(&dir).unwrap();
        let id = service.object().id;
        service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [2.0, 0.0, 0.0],
            })
            .unwrap();
        let away = service.document().clone();
        let repeated = service.save_document(&away).unwrap();
        assert!(!repeated.changed);
        assert_eq!(repeated.durability, None);
        service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [1.0, 0.0, 0.0],
            })
            .unwrap();
        let back = service.document().clone();
        for _ in 0..3 {
            let again = service.save_document(&back).unwrap();
            assert!(!again.changed);
        }
        // The real change after a no-op is a real revision.
        service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [3.0, 0.0, 0.0],
            })
            .unwrap();
        let real = service.save_document(&service.document().clone()).unwrap();
        assert!(!real.changed, "apply_edit already journaled the value");
        assert_eq!(real.durability, None);
        service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [4.0, 0.0, 0.0],
            })
            .unwrap();
        let next_real = service.save_document(&service.document().clone()).unwrap();
        assert!(!next_real.changed);
        service.close().unwrap();

        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.object().translation, [4.0, 0.0, 0.0]);
        // The journal holds exactly the real transitions — the five
        // authored edits (born→1, 1→2, 2→1, 1→3, 3→4) plus the
        // undo/redo pair's own journaled revisions (1→0, 0→1: the
        // journal IS the history) — seven transitions, not one per
        // no-op (the depth surface is the presentation
        // composition's).
        #[cfg(feature = "presentation")]
        assert_eq!(reopened.undo_depth(), 7, "only real edits are history");
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// FA-24 (b) on the REAL edit paths (the review's blocker 1,
    /// reproduced): the equality no-op in `apply_edit_inner` fired
    /// on translation equality ALONE, so on a v1 head a same-value
    /// edit through `move_object` (the CLI's route) or the hub's
    /// save gesture (`save_working_translation`) appended nothing —
    /// the v1→v2 upgrade never landed. The no-op now requires the
    /// head to already store the document: on a v1 head the
    /// equal-value edit appends the REQUIRED upgrade revision (the
    /// head content becomes the v2 form), and only the saves after
    /// it are no-ops.
    #[test]
    fn the_first_v1_upgrade_lands_through_the_edit_paths() {
        let root = scratch_root();
        // The CLI's route: move_object to the SAME translation.
        let dir = root.join("cli-route");
        create_v1_project(&dir, &[[1.25, 0.0, -1.5]]);
        let mut service = ProjectService::open(&dir).unwrap();
        let id = service.object().id;
        let migrated = service.document().clone();

        // Before: the head content is the v1 form.
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let v1_head = audit.head().unwrap();
        let v1_bytes = scene_content_bytes(&mut audit);
        drop(audit);
        assert_ne!(v1_bytes, migrated.encode());

        // The same-value move: the upgrade revision lands.
        service.move_object(id, [1.25, 0.0, -1.5]).unwrap();
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_ne!(
            audit.head().unwrap(),
            v1_head,
            "the equal-value edit on a v1 head appended the upgrade revision"
        );
        assert_eq!(
            scene_content_bytes(&mut audit),
            migrated.encode(),
            "the head content is now the v2 form"
        );
        drop(audit);
        // And the head now stores the value: the identical move is
        // the honest no-op (the head identity stands).
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let upgraded_head = audit.head().unwrap();
        drop(audit);
        service.move_object(id, [1.25, 0.0, -1.5]).unwrap();
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            audit.head().unwrap(),
            upgraded_head,
            "the identical move after the upgrade appends nothing"
        );
        drop(audit);
        // History consistency (the re-review's phantom-step blocker):
        // the upgrade is a real revision but minted NO undo pair
        // (the translation did not change) — the in-session depth is
        // exactly the one real move, and the reopened walk agrees.
        #[cfg(feature = "presentation")]
        assert_eq!(
            service.undo_depth(),
            1,
            "no phantom pair for the equal-value upgrade: the one real move is the history"
        );
        service.close().unwrap();
        #[cfg(feature = "presentation")]
        {
            let mut reopened = ProjectService::open(&dir).unwrap();
            assert_eq!(
                reopened.undo_depth(),
                1,
                "the reopened walk offers the same depth the session did"
            );
            // The undo serves the REAL move honestly — never a
            // before==after phantom step.
            let undone = reopened.undo().unwrap();
            assert!(undone.applied);
            assert_eq!(
                undone.translation,
                Some([0.0, 0.0, 0.0]),
                "the real move's before-value, not a phantom no-op"
            );
            assert!(matches!(
                undone.durability,
                Some(AppendOutcome::Accepted { .. })
            ));
            reopened.close().unwrap();
        }

        // The hub's save gesture (the presentation route): the same
        // v1 shape through save_working_translation.
        #[cfg(feature = "presentation")]
        {
            let dir = root.join("hub-route");
            create_v1_project(&dir, &[[1.25, 0.0, -1.5]]);
            let mut service = ProjectService::open(&dir).unwrap();
            let id = service.object().id;
            let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
            let v1_head = audit.head().unwrap();
            drop(audit);
            let durability = service
                .save_working_translation(id, [1.25, 0.0, -1.5])
                .unwrap();
            assert!(
                matches!(durability, Some(AppendOutcome::Accepted { .. })),
                "the hub's unchanged save on a v1 head carries the upgrade's durability: {durability:?}"
            );
            let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
            assert_ne!(audit.head().unwrap(), v1_head);
            drop(audit);
            // The stored value now no-ops the gesture.
            assert_eq!(
                service
                    .save_working_translation(id, [1.25, 0.0, -1.5])
                    .unwrap(),
                None,
                "the hub's unchanged save after the upgrade appends nothing"
            );
            assert_eq!(
                service.undo_depth(),
                1,
                "the upgrade through the gesture mints no phantom pair either"
            );
            service.close().unwrap();
        }
        remove_scratch_root(&root);
    }

    /// FA-24 (b), the direct-save leg's twin through the edit door
    /// (kept from the original corpus): the scaffold-era project's
    /// first scene event through apply_edit is real too.
    #[test]
    fn a_scaffold_era_projects_first_edit_is_a_real_revision() {
        let root = scratch_root();
        let dir = root.join("project");
        ProjectRuntime::create(&dir).unwrap().close().unwrap();
        let mut service = ProjectService::open(&dir).unwrap();
        let id = service.object().id;
        let born = service.object().translation;

        // The equal-value edit on an unfounded chain: the first
        // durable scene event, a real revision.
        let edited = service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: born,
            })
            .unwrap();
        assert!(edited.changed, "the first durable scene event is real");
        assert!(matches!(
            edited.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        // And now the head stores the value: the identical edit is
        // the honest no-op.
        let repeated = service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: born,
            })
            .unwrap();
        assert!(!repeated.changed);
        assert_eq!(repeated.durability, None);
        // History consistency (the re-review's phantom-step blocker):
        // the first event minted NO undo pair (the translation did
        // not change) — the depth is zero in-session, zero after
        // reopen, and a REAL move then mints exactly one pair that
        // undo serves honestly.
        #[cfg(feature = "presentation")]
        assert_eq!(
            service.undo_depth(),
            0,
            "no phantom pair for the equal-value first event"
        );
        service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [9.0, 0.0, 0.0],
            })
            .unwrap();
        #[cfg(feature = "presentation")]
        assert_eq!(service.undo_depth(), 1, "the real move mints its one pair");
        service.close().unwrap();
        #[cfg(feature = "presentation")]
        {
            let mut reopened = ProjectService::open(&dir).unwrap();
            assert_eq!(reopened.undo_depth(), 1, "the reopened walk agrees");
            let undone = reopened.undo().unwrap();
            assert_eq!(
                undone.translation,
                Some(born),
                "the real move's before-value"
            );
            reopened.close().unwrap();
        }
        remove_scratch_root(&root);
    }

    /// FA-24 (b), the upgrade leg: the first v1→v2 upgrade is NEVER
    /// suppressed. A migrated head does not store the document's
    /// bytes (the head content is the v1 form), so the unchanged
    /// migrated document's first save is the REQUIRED upgrade — a
    /// real revision carrying the v2 form — and only the saves
    /// after it are no-ops.
    #[test]
    fn the_first_v1_upgrade_save_is_a_real_revision_never_a_no_op() {
        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[[1.25, 0.0, -1.5]]);
        let mut service = ProjectService::open(&dir).unwrap();
        let migrated = service.document().clone();
        assert_eq!(migrated.next_id(), 2);

        // The required first upgrade: a real revision.
        let first = service.save_document(&migrated).unwrap();
        assert!(first.changed, "the v1→v2 upgrade is a real revision");
        assert!(matches!(
            first.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        // The stored head now carries the v2 form: the revision's
        // content bytes are exactly the migrated document's encode.
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap().unwrap();
        let record = audit.read_record(&head).unwrap();
        let [content] = record.content_refs.as_slice() else {
            panic!("one content object per revision");
        };
        assert_eq!(
            audit.read_object(content).unwrap(),
            migrated.encode(),
            "the upgrade revision stores the v2 form"
        );
        drop(audit);

        // And now the head stores the value: the identical save is
        // the honest no-op.
        let repeated = service.save_document(&migrated).unwrap();
        assert!(!repeated.changed);
        assert_eq!(repeated.durability, None);
        service.close().unwrap();

        // The reopened project holds the v2 head with the same
        // authored value, and the walk's history is the real
        // transitions only.
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document(), &migrated);
        assert_eq!(reopened.object().translation, [1.25, 0.0, -1.5]);
        #[cfg(feature = "presentation")]
        assert_eq!(
            reopened.undo_depth(),
            1,
            "the v1→v2 upgrade pair is translation-unchanged (skipped); the one real move recovers"
        );
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// FA-24 (b), the unfounded leg: a scaffold-era project (a
    /// founded campaign with NO scene-family revision) owes its
    /// first durable scene event — the recovery default's first
    /// save is a real revision, never a no-op, mirroring
    /// [`ProjectService::create`]'s deliberate first append.
    #[test]
    fn a_scaffold_era_projects_first_scene_save_is_a_real_revision() {
        let root = scratch_root();
        let dir = root.join("project");
        ProjectRuntime::create(&dir).unwrap().close().unwrap();
        let mut service = ProjectService::open(&dir).unwrap();
        let document = service.document().clone();
        assert_eq!(
            document,
            SceneDocument::from_v1_object(&SceneObject::default()).unwrap()
        );

        let first = service.save_document(&document).unwrap();
        assert!(first.changed, "the first durable scene event is real");
        assert!(matches!(
            first.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        let second = service.save_document(&document).unwrap();
        assert!(!second.changed, "the stored value now no-ops");
        assert_eq!(second.durability, None);
        service.close().unwrap();

        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document(), &document);
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (P2-2, the external review's finding): the empty
    /// scene is EXPLICIT at every door that consumes the D2
    /// single-object compatibility view. Deletion-to-empty is
    /// OD-1's owner-ruled product state (a real count-0 revision on
    /// the journal), and the boundary must not alias it onto the
    /// born default: `object()`'s stand-in is the documented
    /// read-only D2 presentation shape (D3's stable selection
    /// replaces it), while every WRITE door refuses on the empty
    /// document BY NAME — the edit channel names the missing id,
    /// the raw save refuses the structural change, and the asset
    /// attach names the empty scene itself (never the fabricated
    /// stand-in's unknown-id confusion the base tree produced).
    /// No door fabricates data: nothing an emptied scene presents
    /// ever reaches the journal.
    #[test]
    fn the_empty_scene_is_explicit_at_every_door() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let born = service.object().clone();

        // Deletion-to-empty: OD-1's product state, a real revision.
        service.remove_object(1).unwrap();
        assert!(service.document().objects().is_empty());
        service.close().unwrap();
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert!(
            reopened.document().objects().is_empty(),
            "the count-0 revision reopens as the empty scene"
        );

        // The D2 compatibility view's DOCUMENTED shape: the born
        // default stands in for the empty scene (read-only; the
        // v1-unfounded-chain presentation precedent) — pinned here
        // as the contract D3's stable-selection rework replaces.
        assert_eq!(reopened.object(), &born);
        // The document's own collection views carry the explicit
        // truth.
        assert!(reopened.objects().is_empty());
        assert!(reopened.object_with(1).is_none());
        assert!(reopened.asset_references().is_empty());

        // THE EDIT DOOR names the missing object.
        let edit = reopened
            .apply_edit(EditOp::MoveObject {
                id: 1,
                translation: [1.0, 0.0, 0.0],
            })
            .unwrap_err();
        assert_eq!(
            edit,
            ServiceError::Refusal("the scene has no object with ID 1".to_owned())
        );
        // THE RAW-SAVE DOOR refuses the structural change.
        let mut phantom = born.clone();
        phantom.translation = [9.0, 0.0, 0.0];
        let one_object = SceneDocument::from_v1_object(&phantom).unwrap();
        let structural = reopened.save_document(&one_object).unwrap_err();
        assert_eq!(
            structural,
            ServiceError::Refusal(
                "the authored scene save changes the document structure outside the \
                 service's edit operations"
                    .to_owned()
            )
        );
        // THE ASSET-ATTACH DOOR names the empty scene itself — at
        // the base tree it cloned the compatibility stand-in and
        // refused with the fabricated object's unknown-id (the
        // review's indistinguishability: the emptied scene read as
        // a born crate that then was not there).
        let bytes = admitted_asset("postrust/test-asset/1", b"mesh-bytes");
        let reference = reopened
            .register_asset(AssetKind::StaticMesh, bytes)
            .unwrap()
            .reference;
        let attach = reopened.attach_asset(reference).unwrap_err();
        assert_eq!(
            attach,
            ServiceError::Refusal(
                "the empty scene holds no object to reference assets on — create an \
                 object first"
                    .to_owned()
            )
        );

        // Nothing was fabricated: the head still stores the empty
        // document after the refusal storm.
        reopened.close().unwrap();
        let rechecked = ProjectService::open(&dir).unwrap();
        assert!(rechecked.document().objects().is_empty());
        rechecked.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D2 (e), the direct-save half: an accepted raw document save
    /// is immediately undoable in the same session. The journal is
    /// the one history; the in-session stack must not disagree with
    /// what a reopen would recover.
    #[cfg(feature = "presentation")]
    #[test]
    fn an_accepted_direct_save_is_undoable_in_the_same_session() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let born = service.document().clone();
        let mut edited_object = service.object().clone();
        edited_object.translation = [4.0, 0.5, -2.0];
        let edited = born.with_object(edited_object).unwrap();

        let outcome = service.save_document(&edited).unwrap();
        assert!(outcome.changed);
        assert!(matches!(
            outcome.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        assert_eq!(service.in_session_undo_depth(), 1);
        let undone = service.undo().unwrap();
        assert!(undone.applied);
        assert_eq!(undone.translation, Some(born.objects()[0].translation));
        assert_eq!(service.document(), &born);
        let redone = service.redo().unwrap();
        assert!(redone.applied);
        assert_eq!(redone.translation, Some([4.0, 0.5, -2.0]));
        assert_eq!(service.document(), &edited);
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D3 (plan §2 item 6, the structural core): the object
    /// lifecycle through the service's validated structural
    /// operations — create two, delete either, delete to empty,
    /// create again — with strictly ordered IDs minted from the
    /// persisted watermark (never reused across delete and
    /// create-again), selection by ID stable across reorder, delete,
    /// and reopen, the undo-of-a-removal-after-a-later-allocation
    /// (the restored object keeps its ORIGINAL id while the
    /// watermark has moved past ids minted in between — the
    /// never-reuse guarantee), and save/reopen equality at every
    /// checkpoint.
    #[test]
    fn structural_operations_create_remove_restore_and_reopen() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        assert_eq!(service.object().id, 1, "the born crate");

        // Create two more: ids strictly ordered from the watermark.
        let second = service
            .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        let third = service
            .create_object("Lamp".to_owned(), [2.0, 0.0, 0.0])
            .unwrap();
        assert_eq!((second, third), (2, 3));
        assert_eq!(service.document().next_id(), 4);
        assert_eq!(
            service
                .objects()
                .iter()
                .map(|object| object.id)
                .collect::<Vec<_>>(),
            vec![1, 2, 3],
            "the collection is strictly ordered"
        );
        // Select by ID.
        assert_eq!(service.object_with(2).unwrap().name, "Pallet");
        assert!(service.object_with(9).is_none());
        // Save/reopen equality at the populated checkpoint.
        service.close().unwrap();
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.objects().len(), 3);
        assert_eq!(
            reopened.object_with(third).unwrap().translation,
            [2.0, 0.0, 0.0]
        );
        assert_eq!(reopened.document().next_id(), 4);

        // Delete either: the removed value returns (the restore
        // primitive's input), the watermark holds.
        let removed = reopened.remove_object(second).unwrap();
        assert_eq!(removed.id, 2);
        assert_eq!(removed.name, "Pallet");
        assert!(reopened.object_with(second).is_none());
        assert_eq!(
            reopened.document().next_id(),
            4,
            "removal never lowers the watermark"
        );
        // Delete to empty: the OD-1 product state, round-tripping.
        reopened.remove_object(1).unwrap();
        reopened.remove_object(third).unwrap();
        assert!(reopened.objects().is_empty());
        assert_eq!(reopened.document().next_id(), 4);
        reopened.close().unwrap();
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert!(reopened.objects().is_empty());
        assert_eq!(
            reopened.document().next_id(),
            4,
            "the empty state reopens with the watermark"
        );

        // Create again: a FRESH id (never-reuse across the emptying).
        let fresh = reopened
            .create_object("Sign".to_owned(), [3.0, 0.0, 0.0])
            .unwrap();
        assert_eq!(fresh, 4);
        assert_eq!(reopened.document().next_id(), 5);
        reopened.close().unwrap();

        // The undo of a removal after a later allocation: restore
        // the removed object at its ORIGINAL id while the watermark
        // has moved past every id minted in between — no collision,
        // the same value, a real revision.
        let mut service = ProjectService::open(&dir).unwrap();
        service.restore_object(removed).unwrap();
        assert_eq!(service.object_with(2).unwrap().name, "Pallet");
        assert_eq!(
            service.object_with(2).unwrap().translation,
            [1.0, 0.0, 0.0],
            "the restored value is the recorded one"
        );
        assert_eq!(service.object_with(fresh).unwrap().name, "Sign");
        assert_eq!(
            service
                .objects()
                .iter()
                .map(|object| object.id)
                .collect::<Vec<_>>(),
            vec![2, 4],
            "the restored id sits at its canonical position beside the later id"
        );
        assert_eq!(service.document().next_id(), 5);
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened
                .objects()
                .iter()
                .map(|object| object.id)
                .collect::<Vec<_>>(),
            vec![2, 4],
            "the restoration survives the reopen"
        );
        assert_eq!(
            reopened.object_with(2).unwrap().translation,
            [1.0, 0.0, 0.0]
        );
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D3: the structural refusals are typed and append nothing —
    /// an unknown removal, a restore of a held id, a restore of an
    /// unminted id (at or above the watermark — that is
    /// create_object's), and FA-05's admission rules through the
    /// structural operations themselves.
    #[test]
    fn structural_refusals_are_typed_and_append_nothing() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        service
            .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);

        let unknown = service.remove_object(9).unwrap_err();
        assert_eq!(
            unknown,
            ServiceError::Refusal("the scene has no object with ID 9".to_owned())
        );
        let held = service
            .restore_object(SceneObject {
                id: 1,
                name: "Imposter".to_owned(),
                translation: [0.0; 3],
                rotation: [0.0; 3],
                scale: [1.0, 1.0, 1.0],
                parent: None,
                assets: Vec::new(),
                definition: None,
            })
            .unwrap_err()
            .to_string();
        assert!(
            held.contains("duplicate identity"),
            "a held id refuses the restore: {held}"
        );
        let unminted = service
            .restore_object(SceneObject {
                id: 7,
                name: "Never Minted".to_owned(),
                translation: [0.0; 3],
                rotation: [0.0; 3],
                scale: [1.0, 1.0, 1.0],
                parent: None,
                assets: Vec::new(),
                definition: None,
            })
            .unwrap_err()
            .to_string();
        assert!(
            unminted.contains("id-above-watermark"),
            "an unminted id refuses the restore: {unminted}"
        );
        let blank = service
            .create_object("   ".to_owned(), [0.0; 3])
            .unwrap_err()
            .to_string();
        assert!(blank.contains("invalid-object"), "{blank}");
        let non_finite = service
            .create_object("NaN".to_owned(), [f32::NAN, 0.0, 0.0])
            .unwrap_err()
            .to_string();
        assert!(non_finite.contains("invalid-object"), "{non_finite}");

        assert_eq!(service.objects().len(), 2, "the refusals mutated nothing");
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(audit.head().unwrap(), head, "the refusals appended nothing");
        drop(audit);
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D3: a stale structural edit refuses. A foreign writer commits
    /// between the service's advisory parent read and its CAS
    /// append; the structural candidate is not installed, and the
    /// write channel closes until reopen (the existing durability
    /// law, holding for the structural door exactly as it holds for
    /// the edit door).
    #[test]
    fn a_stale_structural_edit_refuses() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        // The structural successor a create would append, raced by
        // a foreign write through the battery's CAS-window seam.
        let mut successor = service.document().clone();
        successor
            .create("Raced".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        let foreign_dir = dir.clone();
        let foreign_write = successor.clone();
        let outcome = service
            .append_document_for_test(&successor, None, || {
                let mut foreign = SqliteMedium::open_existing(foreign_dir.join("store.db"))
                    .map_err(|error| error.to_string())?;
                match scene::save_document(&mut foreign, &foreign_write, 0)? {
                    AppendOutcome::Accepted { .. } => Ok(()),
                    other => Err(format!("the foreign write was not accepted: {other:?}")),
                }
            })
            .unwrap();
        assert!(matches!(outcome, AppendOutcome::RejectedStaleParent { .. }));
        // The stale outcome closes the structural door too: the
        // next create refuses with the durability refusal, never a
        // write derived from the now-untrusted value.
        assert!(matches!(
            service.create_object("After The Race".to_owned(), [2.0, 0.0, 0.0]),
            Err(ServiceError::Durability(
                AppendOutcome::RejectedStaleParent { .. }
            ))
        ));
        service.close().unwrap();
        // Reopen reconciles: the foreign revision is the head.
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.objects().len(), 2);
        assert_eq!(reopened.object_with(2).unwrap().name, "Raced");
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D3, the walk-boundary witness: a structural revision is a
    /// revision boundary for the translation history — the recovery
    /// walk's pair-diff pairs an object only with ITSELF, so a
    /// removal that changes which object the walk's first-object
    /// projection names mints no PHANTOM translation step for an
    /// object that never moved.
    #[cfg(feature = "presentation")]
    #[test]
    fn a_structural_boundary_mints_no_phantom_translation_step() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        // The born crate at the origin; a second object elsewhere.
        service
            .create_object("Pallet".to_owned(), [5.0, 0.0, 0.0])
            .unwrap();
        // Remove the FIRST object: the walk's projection now names
        // the second object — which never moved.
        service.remove_object(1).unwrap();
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.undo_depth(),
            0,
            "no translation step spans the structural boundary: the surviving object never moved"
        );
        assert_eq!(
            reopened.object_with(2).unwrap().translation,
            [5.0, 0.0, 0.0]
        );
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// The schema ladder, step 1 (the definition lifecycle through
    /// the service's validated structural operations): register
    /// real art, create two definitions sharing it, instantiate
    /// objects onto them, save/reopen equality at every checkpoint
    /// (the document value AND the head's content bytes —
    /// byte-identical), remove-while-instantiated refuses (detach
    /// first), delete-to-empty keeps the ADVANCED definition
    /// watermark through the round trip (the count-0 section),
    /// create-again mints a fresh id, and the restore of a removal
    /// after a later allocation reoccupies its ORIGINAL id (the
    /// never-reuse guarantee, mirrored).
    #[test]
    fn definitions_create_remove_restore_and_reopen() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        // Real art: two admitted assets, one shared by both
        // definitions (the joint-acceptance shape, one level up).
        let shared = service
            .register_asset(
                AssetKind::StaticMesh,
                admitted_asset("postrust/ladder-shared/1", b"ladder-shared-art"),
            )
            .unwrap()
            .reference;
        let distinct = service
            .register_asset(
                AssetKind::StaticMesh,
                admitted_asset("postrust/ladder-distinct/1", b"ladder-distinct-art"),
            )
            .unwrap()
            .reference;
        let second = service
            .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        // Create two definitions: ids strictly ordered from the
        // definition watermark.
        let first_definition = service
            .create_definition("Crate Kit".to_owned(), vec![shared, distinct])
            .unwrap();
        let second_definition = service
            .create_definition("Pallet Kit".to_owned(), vec![shared])
            .unwrap();
        assert_eq!((first_definition, second_definition), (1, 2));
        assert_eq!(service.document().next_definition_id(), 3);
        assert_eq!(
            service
                .document()
                .definitions()
                .iter()
                .map(|definition| definition.id)
                .collect::<Vec<_>>(),
            vec![1, 2],
            "the collection is strictly ordered"
        );
        // Select by ID.
        assert_eq!(
            service.definition_with(first_definition).unwrap().name,
            "Crate Kit"
        );
        assert!(service.definition_with(9).is_none());
        // Instantiate: both objects onto the first definition.
        service
            .set_object_definition(1, Some(first_definition))
            .unwrap();
        let instantiated = service
            .set_object_definition(second, Some(first_definition))
            .unwrap();
        assert!(instantiated.changed);
        assert_eq!(service.object_with(1).unwrap().definition, Some(1));
        assert_eq!(service.object_with(second).unwrap().definition, Some(1));
        // The derived table counts the definitions' art beside the
        // objects' own (none carried directly): the shared identity
        // appears ONCE — the deduped union.
        let mut expected_table = vec![shared, distinct];
        expected_table.sort_by_key(|reference| reference.hash);
        assert_eq!(service.document().asset_table(), expected_table);
        // Save/reopen equality at the populated checkpoint — the
        // document value AND the head's exact content bytes.
        let populated = service.document().clone();
        service.close().unwrap();
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document(), &populated);
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            scene_content_bytes(&mut audit),
            populated.encode(),
            "the head content is exactly the document's bytes"
        );
        drop(audit);
        assert_eq!(reopened.document().next_definition_id(), 3);

        // Remove-while-instantiated refuses (the one rule, the
        // service's own message), appending nothing.
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);
        let in_use = reopened.remove_definition(first_definition).unwrap_err();
        assert_eq!(
            in_use,
            ServiceError::Refusal(format!(
                "the definition {first_definition} is referenced by an object (detach the \
                 instances first)"
            ))
        );
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(audit.head().unwrap(), head, "the refusal appended nothing");
        drop(audit);
        // Detach, then remove: the value returns (the restore
        // primitive's input), the watermark holds.
        reopened.set_object_definition(1, None).unwrap();
        reopened.set_object_definition(second, None).unwrap();
        let removed = reopened.remove_definition(first_definition).unwrap();
        assert_eq!(removed.id, 1);
        assert_eq!(removed.name, "Crate Kit");
        assert_eq!(removed.assets.len(), 2);
        assert!(reopened.definition_with(1).is_none());
        assert_eq!(
            reopened.document().next_definition_id(),
            3,
            "removal never lowers the watermark"
        );
        // Delete to empty: the count-0 section state, round-tripping.
        reopened.remove_definition(second_definition).unwrap();
        assert!(reopened.document().definitions().is_empty());
        assert_eq!(reopened.document().next_definition_id(), 3);
        reopened.close().unwrap();
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert!(reopened.document().definitions().is_empty());
        assert_eq!(
            reopened.document().next_definition_id(),
            3,
            "the empty state reopens with the watermark"
        );
        // Create again: a FRESH id (never-reuse across the emptying).
        let fresh = reopened
            .create_definition("Sign Kit".to_owned(), vec![shared])
            .unwrap();
        assert_eq!(fresh, 3);
        assert_eq!(reopened.document().next_definition_id(), 4);
        reopened.close().unwrap();

        // The undo of a definition removal after a later allocation:
        // restore at its ORIGINAL id while the watermark has moved
        // past every id minted in between — no collision, the same
        // value, a real revision.
        let mut service = ProjectService::open(&dir).unwrap();
        service.restore_definition(removed.clone()).unwrap();
        assert_eq!(
            service.definition_with(first_definition).unwrap().name,
            "Crate Kit"
        );
        assert_eq!(
            service
                .document()
                .definitions()
                .iter()
                .map(|definition| definition.id)
                .collect::<Vec<_>>(),
            vec![1, 3],
            "the restored id sits at its canonical position beside the later id"
        );
        assert_eq!(service.document().next_definition_id(), 4);
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened
                .document()
                .definitions()
                .iter()
                .map(|definition| definition.id)
                .collect::<Vec<_>>(),
            vec![1, 3],
            "the restoration survives the reopen"
        );
        assert_eq!(
            reopened.definition_with(first_definition).unwrap().assets,
            removed.assets,
            "the restored value is the recorded one"
        );
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// The schema ladder, step 1 (the typed refusals, appending
    /// nothing): an unknown removal, a restore of a held id, a
    /// restore of an unminted id, the admission rules through the
    /// structural operations themselves (blank name, empty and
    /// noncanonical reference sets), and the write gate — a
    /// durability-closed service refuses the definition door too
    /// (the same door every structural edit takes).
    #[test]
    fn definition_refusals_are_typed_and_append_nothing() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let reference = service
            .register_asset(
                AssetKind::StaticMesh,
                admitted_asset("postrust/ladder-refusal/1", b"ladder-refusal-art"),
            )
            .unwrap()
            .reference;
        service
            .create_definition("Held".to_owned(), vec![reference])
            .unwrap();
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);

        let unknown = service.remove_definition(9).unwrap_err();
        assert_eq!(
            unknown,
            ServiceError::Refusal("the scene has no definition with ID 9".to_owned())
        );
        let held = service
            .restore_definition(SceneDefinition {
                id: 1,
                name: "Imposter".to_owned(),
                assets: vec![reference],
            })
            .unwrap_err()
            .to_string();
        assert!(
            held.contains("duplicate identity"),
            "a held id refuses the restore: {held}"
        );
        let unminted = service
            .restore_definition(SceneDefinition {
                id: 7,
                name: "Never Minted".to_owned(),
                assets: vec![reference],
            })
            .unwrap_err()
            .to_string();
        assert!(
            unminted.contains("definition-id-above-watermark"),
            "an unminted id refuses the restore: {unminted}"
        );
        let blank = service
            .create_definition("   ".to_owned(), vec![reference])
            .unwrap_err()
            .to_string();
        assert!(blank.contains("invalid-definition"), "{blank}");
        let empty = service
            .create_definition("Empty".to_owned(), Vec::new())
            .unwrap_err()
            .to_string();
        assert!(empty.contains("empty-asset-section"), "{empty}");
        let noncanonical = service
            .create_definition("Backwards".to_owned(), vec![reference, reference])
            .unwrap_err()
            .to_string();
        assert!(noncanonical.contains("duplicate"), "{noncanonical}");

        assert_eq!(
            service.document().definitions().len(),
            1,
            "the refusals mutated nothing"
        );
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(audit.head().unwrap(), head, "the refusals appended nothing");
        drop(audit);

        // The write gate: after a non-accepted outcome the
        // definition door closes exactly like the edit door — no
        // definition write is derived from the untrusted value.
        let stale = AppendOutcome::RejectedStaleParent {
            observed: Some(engine_persist::hash::hash_object(b"foreign winner")),
        };
        let current = service.document().clone();
        service.absorb_outcome(&current, &stale);
        assert!(matches!(
            service.create_definition("After The Refusal".to_owned(), vec![reference]),
            Err(ServiceError::Durability(
                AppendOutcome::RejectedStaleParent { .. }
            ))
        ));
        drop(service);
        // Reopen reconciles: the definition survives, the head
        // stands where the accepted appends left it.
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document().definitions().len(), 1);
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// The schema ladder, step 1 (the instance-reference edit
    /// seam): the FA-24 no-op law carries — setting the reference
    /// to the value the head already stores appends nothing
    /// (`changed: false`), the same edit on a v1 head is the
    /// REQUIRED first v1→v2 upgrade (a real revision, never
    /// suppressed), an unknown definition refuses typed (the one
    /// admission rule), and the change records no translation undo
    /// pair (the M5 asset-only transition's own recorded choice —
    /// the walk's pair-diff skips it, and a definition-only
    /// structural revision is not a translation step either).
    #[test]
    fn instance_reference_edits_follow_the_no_op_law_and_leave_history_honest() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let reference = service
            .register_asset(
                AssetKind::StaticMesh,
                admitted_asset("postrust/ladder-instance/1", b"ladder-instance-art"),
            )
            .unwrap()
            .reference;
        let definition = service
            .create_definition("Crate Kit".to_owned(), vec![reference])
            .unwrap();
        let id = service.object().id;

        // An unknown definition refuses typed through the service
        // seam (the decoder's own rule, mapped).
        let dangling = service.set_object_definition(id, Some(9)).unwrap_err();
        assert!(
            dangling.to_string().contains("unknown-definition"),
            "the refusal is the decoder's own typed error: {dangling}"
        );
        // The real instantiation: a real revision.
        let instantiated = service.set_object_definition(id, Some(definition)).unwrap();
        assert!(instantiated.changed);
        assert!(matches!(
            instantiated.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        assert_eq!(
            service.object_with(id).unwrap().definition,
            Some(definition)
        );
        // The no-op: setting the SAME reference again appends
        // nothing (the FA-24 law, the same receipt shape).
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);
        let no_op = service.set_object_definition(id, Some(definition)).unwrap();
        assert!(!no_op.changed, "the equal-value set is a no-op");
        assert_eq!(no_op.durability, None);
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(audit.head().unwrap(), head, "the no-op appended nothing");
        drop(audit);
        // The instance-reference change is not a translation move:
        // no undo pair for it (in-session and after reopen).
        #[cfg(feature = "presentation")]
        {
            assert_eq!(
                service.undo_depth(),
                0,
                "an instance-reference change mints no translation pair"
            );
        }
        // Detach: a real revision returning to None.
        let detached = service.set_object_definition(id, None).unwrap();
        assert!(detached.changed);
        assert_eq!(service.object_with(id).unwrap().definition, None);
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.object_with(id).unwrap().definition, None);
        #[cfg(feature = "presentation")]
        assert_eq!(
            reopened.undo_depth(),
            0,
            "the reopened walk offers no phantom step for the instance edits"
        );
        reopened.close().unwrap();

        // The v1-head leg: the same-value set on a migrated head is
        // the REQUIRED first v1→v2 upgrade — a real revision (the
        // FA-24 law through the new seam).
        let v1_dir = root.join("v1-route");
        create_v1_project(&v1_dir, &[[1.25, 0.0, -1.5]]);
        let mut service = ProjectService::open(&v1_dir).unwrap();
        let id = service.object().id;
        let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
        let v1_head = audit.head().unwrap();
        drop(audit);
        // The equal-value detach (None -> None) on a v1 head: the
        // upgrade revision lands.
        let upgrade = service.set_object_definition(id, None).unwrap();
        assert!(upgrade.changed, "the v1 head's first scene event is real");
        assert!(matches!(
            upgrade.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
        assert_ne!(
            audit.head().unwrap(),
            v1_head,
            "the equal-value set on a v1 head appended the upgrade revision"
        );
        assert_eq!(
            scene_content_bytes(&mut audit),
            service.document().encode(),
            "the head content is now the v2 form"
        );
        drop(audit);
        // And the stored value now no-ops.
        let repeated = service.set_object_definition(id, None).unwrap();
        assert!(!repeated.changed);
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (the unified bit-exact no-op law — the #224 hotfix's
    /// P2-1 carried to its COMPLETE form over the ladder's fields):
    /// a candidate whose save bytes differ from the head's is a
    /// REAL revision, never a suppressed edit. RED at the
    /// pre-unification tree on the signed-zero arm: `PartialEq` and
    /// `f32 ==` equate −0.0/+0.0 while the wire writes `to_bits()`,
    /// so a sign-only flip was swallowed by the no-op on BOTH doors
    /// (the raw save and apply_edit). The composition arm guards
    /// the #224 merge hazard: candidates differing ONLY in the
    /// ladder's fields (the instance reference, the definitions
    /// collection's values) are real revisions — an incomplete
    /// bit-identity form would silently drop them from the journal.
    #[test]
    fn the_no_op_law_is_bit_exact_and_composition_complete() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        // The born translation is [0.0; 3] and the head stores it:
        // a sign-only flip is a real revision through the raw-save
        // door (RED at base: the no-op swallowed it).
        let mut flipped = service.object().clone();
        flipped.translation = [-0.0, 0.0, 0.0];
        let edited = service.document().with_object(flipped).unwrap();
        let saved = service.save_document(&edited).unwrap();
        assert!(
            saved.changed,
            "a signed-zero flip is a real revision, never a no-op"
        );
        assert!(matches!(
            saved.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        assert_eq!(service.object().translation, [-0.0, 0.0, 0.0]);
        // The equal-BITS save still no-ops (the law's honest arm).
        let repeated = service.save_document(&edited).unwrap();
        assert!(!repeated.changed);
        assert_eq!(repeated.durability, None);
        // The edit door agrees: the flip back is real (RED at base:
        // the equal-value no-op read the flipped bits as equal),
        // and the equal-bits edit then no-ops.
        let back = service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [0.0, 0.0, 0.0],
            })
            .unwrap();
        assert!(back.changed, "the flip back through the edit door is real");
        let repeated = service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [0.0, 0.0, 0.0],
            })
            .unwrap();
        assert!(!repeated.changed);
        service.close().unwrap();

        // The composition arm: definition-only and instance-only
        // changes are real revisions (an incomplete bit-identity
        // form — the #224 hazard — would no-op them away).
        let mut service = ProjectService::open(&dir).unwrap();
        let reference = service
            .register_asset(
                AssetKind::StaticMesh,
                admitted_asset("postrust/unify-guard/1", b"unify-guard-art"),
            )
            .unwrap()
            .reference;
        let definition = service
            .create_definition("Kit".to_owned(), vec![reference])
            .unwrap();
        // A definition VALUE edit through the public seams: remove
        // (not yet instantiated) + restore at the same id with a
        // new name — two real structural revisions.
        let removed = service.remove_definition(definition).unwrap();
        let mut renamed = removed.clone();
        renamed.name = "Renamed Kit".to_owned();
        service.restore_definition(renamed).unwrap();
        // An instance-reference-only change: a real revision.
        let instantiated = service.set_object_definition(id, Some(definition)).unwrap();
        assert!(
            instantiated.changed,
            "an instance-reference-only change is a real revision"
        );
        service.close().unwrap();
        // Every real revision is durable — nothing was swallowed.
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.object().translation, [0.0, 0.0, 0.0]);
        assert_eq!(
            reopened.object_with(id).unwrap().definition,
            Some(definition)
        );
        assert_eq!(
            reopened.definition_with(definition).unwrap().name,
            "Renamed Kit"
        );
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (the definition half of the #224 hazard, pinned at
    /// the raw-save door — the review's finding 2): a candidate
    /// differing from the head ONLY in a definition's VALUE (the
    /// rename) or ONLY in the definition watermark is NOT a no-op —
    /// the value edit is a real revision the reopen carries, and
    /// the watermark-only difference reaches the successor law's
    /// TYPED structure refusal, never a silent swallow. The
    /// structural seams (remove/restore/create) bypass
    /// `save_document`'s no-op entirely, so only THIS door pins the
    /// comparison's definition coverage: an incomplete
    /// `documents_bit_identical` (the hotfix's pre-#221 form) would
    /// no-op the rename away and swallow the watermark difference
    /// where the law should refuse it loudly.
    #[test]
    fn definition_value_edits_through_the_raw_save_door_are_real_revisions() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let reference = service
            .register_asset(
                AssetKind::StaticMesh,
                admitted_asset("postrust/definition-door/1", b"definition-door-art"),
            )
            .unwrap()
            .reference;
        service
            .create_definition("Kit".to_owned(), vec![reference])
            .unwrap();
        let stored = service.document().clone();
        service.close().unwrap();
        let mut service = ProjectService::open(&dir).unwrap();
        assert_eq!(service.document(), &stored);

        // The rename candidate: the SAME construction replayed with
        // the new name — identical ids, watermarks, and structure;
        // the ONLY difference is the definition's value. Built by
        // construction (the document's fields are private to its
        // module; the replay is the value-level twin).
        let mut renamed = SceneDocument::empty();
        renamed.create("Crate".to_owned(), [0.0; 3]).unwrap();
        renamed
            .create_definition("Renamed Kit".to_owned(), vec![reference])
            .unwrap();
        assert_eq!(renamed.next_id(), stored.next_id());
        assert_eq!(renamed.next_definition_id(), stored.next_definition_id());
        let saved = service.save_document(&renamed).unwrap();
        assert!(
            saved.changed,
            "a definition-value-only edit is a real revision, never a no-op"
        );
        assert!(matches!(
            saved.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        // The reopen carries it — nothing was swallowed.
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.definition_with(1).unwrap().name,
            "Renamed Kit",
            "the rename is durable"
        );
        assert_eq!(reopened.document().definitions().len(), 1);
        drop(reopened);

        // The watermark arm: a candidate identical except the
        // definition watermark (one extra mint, since removed — the
        // same held collection) must NOT no-op; it reaches the
        // successor law's typed structure refusal, the honest loud
        // outcome an incomplete comparison would silence.
        let mut watermark = SceneDocument::empty();
        watermark.create("Crate".to_owned(), [0.0; 3]).unwrap();
        watermark
            .create_definition("Renamed Kit".to_owned(), vec![reference])
            .unwrap();
        watermark
            .create_definition("Extra".to_owned(), vec![reference])
            .unwrap();
        watermark.remove_definition(2).unwrap();
        assert_eq!(watermark.next_definition_id(), 3);
        let mut reopened = ProjectService::open(&dir).unwrap();
        let refused = reopened.save_document(&watermark).unwrap_err();
        assert!(
            matches!(refused, ServiceError::Refusal(ref message) if message.contains("structure")),
            "the watermark-only difference refuses loudly at the successor law: {refused:?}"
        );
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (the history consumers, isolated per site — the
    /// review's finding 3): every "did the value change" decision
    /// that MINTS history has its own witness, so a regression at
    /// any one site fails its own test. The raw-save door's
    /// transition (`record_saved_transition`): a signed-zero flip
    /// saved through the raw door lands AND mints the undo pair.
    #[cfg(feature = "presentation")]
    #[test]
    fn a_signed_zero_raw_save_mints_the_undo_transition() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let mut flipped = service.object().clone();
        flipped.translation = [-0.0, 0.0, 0.0];
        let edited = service.document().with_object(flipped).unwrap();
        let saved = service.save_document(&edited).unwrap();
        assert!(saved.changed, "the flip is a real revision");
        assert_eq!(
            service.in_session_undo_depth(),
            1,
            "the raw save's transition mints the undo pair for the flip"
        );
        let undone = service.undo().unwrap();
        assert!(undone.applied);
        assert_eq!(
            undone.translation,
            Some([0.0, 0.0, 0.0]),
            "the pair's before-value is the pre-flip bits"
        );
        assert_eq!(service.object().translation, [0.0, 0.0, 0.0]);
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (the history consumers, site 2): the edit door's own
    /// pair (`apply_edit_inner`'s history mint) — a signed-zero flip
    /// through `apply_edit` lands AND records, and the undo serves
    /// the pre-flip bits.
    #[cfg(feature = "presentation")]
    #[test]
    fn a_signed_zero_edit_mints_the_undo_pair() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        let edited = service
            .apply_edit(EditOp::MoveObject {
                id,
                translation: [-0.0, 0.0, 0.0],
            })
            .unwrap();
        assert!(edited.changed, "the flip through the edit door is real");
        assert_eq!(
            service.in_session_undo_depth(),
            1,
            "the edit's history pair mints for the flip"
        );
        let undone = service.undo().unwrap();
        assert_eq!(
            undone.translation,
            Some([0.0, 0.0, 0.0]),
            "the pair's before-value is the pre-flip bits"
        );
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (the history consumers, site 3 — fully isolated at
    /// base): the hub-gesture seam's own gate
    /// (`record_completed_edit`): a sign-only flip between the
    /// gesture's before and after RECORDS (the pre-fix `!=` read it
    /// as no change — RED at base with no other site involved: the
    /// seam is called directly with the pair).
    #[cfg(feature = "presentation")]
    #[test]
    fn a_signed_zero_gesture_records_its_history_entry() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        assert_eq!(service.in_session_undo_depth(), 0);
        service
            .record_completed_edit(id, [0.0, 0.0, 0.0], [-0.0, 0.0, 0.0])
            .unwrap();
        assert_eq!(
            service.in_session_undo_depth(),
            1,
            "a sign-only flip between the gesture's before and after records"
        );
        let undone = service.undo().unwrap();
        assert_eq!(
            undone.translation,
            Some([0.0, 0.0, 0.0]),
            "the recorded pair's before-value is the pre-flip bits"
        );
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// (The wave-1a integration exit) Builds the backup lane's
    /// joint-acceptance fixture archive — the RATIFIED oracle
    /// inputs (plan §2 Wave-1b): a closed disposable v2 project
    /// whose two objects carry two references to SHARED content
    /// and one reference to a DISTINCT payload, plus a real v1
    /// project (the migration fixture), plus the oracle manifest
    /// (the acknowledged head, IDs, translations, the
    /// referenced-asset inventory, and every asset's identity and
    /// byte length). `#[ignore]`d — the sample-generator precedent:
    /// it writes REAL projects at a chosen target, never a scratch
    /// witness; run explicitly with the archive path deliberate:
    /// `WAVE_1A_FIXTURE_ARCHIVE=<dir> cargo test -p engine-slice
    /// --lib archive_joint_acceptance_fixtures -- --ignored`.
    #[test]
    #[ignore = "writes the real fixture archive (set WAVE_1A_FIXTURE_ARCHIVE)"]
    fn archive_joint_acceptance_fixtures() {
        let archive = std::env::var("WAVE_1A_FIXTURE_ARCHIVE")
            .expect("the archive path is deliberate: set WAVE_1A_FIXTURE_ARCHIVE=<dir>");
        let target = std::path::PathBuf::from(archive);
        let _ = fs::remove_dir_all(&target);
        fs::create_dir_all(&target).unwrap();

        // The v2 project: shared + distinct art across two objects.
        let dir = target.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        assert_eq!(service.object().id, 1);
        let shared_bytes = admitted_asset("postrust/joint-shared/1", b"joint-acceptance-shared");
        let distinct_bytes =
            admitted_asset("postrust/joint-distinct/1", b"joint-acceptance-distinct");
        let shared = service
            .register_asset(AssetKind::StaticMesh, shared_bytes.clone())
            .unwrap()
            .reference;
        let distinct = service
            .register_asset(AssetKind::StaticMesh, distinct_bytes.clone())
            .unwrap()
            .reference;
        // Object 1 carries the shared reference; a real move records
        // a distinct translation.
        service.attach_asset(shared).unwrap();
        service
            .apply_edit(EditOp::MoveObject {
                id: 1,
                translation: [1.25, 0.0, -1.5],
            })
            .unwrap();
        // Object 2 carries the shared reference AND the distinct
        // one — two references to the shared content in one
        // document, plus another distinct payload.
        let second = service
            .create_object("Pallet".to_owned(), [3.0, 4.0, -5.0])
            .unwrap();
        let mut object = service.object_with(second).unwrap().clone();
        object.assets = vec![shared, distinct];
        object.assets.sort_by_key(|reference| reference.hash);
        let edited = service.document().with_object(object).unwrap();
        let saved = service.save_document(&edited).unwrap();
        assert!(
            saved.changed,
            "the second object's references are a real revision"
        );

        // The v1 project: one moved object, no assets — checkpointed
        // so the fixture's store.db is self-contained (no live WAL:
        // a copier taking the database alone must not miss frames).
        let v1_dir = target.join("v1-project");
        create_v1_project(&v1_dir, &[[1.25, 0.0, -1.5]]);

        // The oracle manifest: everything the backup lane's joint
        // acceptance compares — the acknowledged head, the IDs and
        // translations, the referenced-asset inventory (bound to the
        // same head), and every asset's identity and byte length.
        // Capture the oracle's view before the close consumes the
        // service.
        let next_id = service.document().next_id();
        let objects: Vec<(u64, String, [f32; 3], Vec<AssetRef>)> = service
            .objects()
            .iter()
            .map(|object| {
                (
                    object.id,
                    object.name.clone(),
                    object.translation,
                    object.assets.clone(),
                )
            })
            .collect();
        service.close().unwrap();
        let mut medium = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = medium.head().unwrap().expect("a founded project");
        drop(medium);
        let inventory = super::scene::referenced_assets_root(&dir).unwrap();
        assert_eq!(inventory.head, Some(head));
        let super::scene::AssetInventoryScope::HeadAndRetainedUndo { revisions_walked } =
            inventory.scope;
        let mut manifest = String::new();
        manifest.push_str("# wave-1a joint-acceptance fixture oracle\n");
        manifest.push_str(
            "# generated by archive_joint_acceptance_fixtures (the service battery's\n\
             # #[ignore]d entry; the generator is the provenance)\n\n",
        );
        manifest.push_str("[project]\n");
        manifest.push_str(&format!("root = {}\n", dir.display()));
        manifest.push_str(&format!("acknowledged_head = {}\n", head.hex()));
        manifest.push_str(&format!(
            "inventory_revisions_walked = {revisions_walked}\n"
        ));
        manifest.push_str(&format!("next_id = {next_id}\n"));
        for (id, name, translation, references) in &objects {
            manifest.push_str(&format!("object {id} {name:?} at {translation:?}\n"));
            for reference in references {
                manifest.push_str(&format!(
                    "  reference {} {}\n",
                    reference.hash.hex(),
                    engine_persist::hash::hash_object(
                        &fs::read(dir.join("assets").join(reference.hash.hex())).unwrap()
                    )
                    .hex()
                ));
            }
        }
        manifest.push_str("\n[v1-project]\n");
        manifest.push_str(&format!("root = {}\n", v1_dir.display()));
        let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
        manifest.push_str(&format!(
            "acknowledged_head = {}\n",
            audit.head().unwrap().expect("a founded project").hex()
        ));
        drop(audit);
        manifest.push_str("\n[assets]\n");
        for (label, bytes, reference) in [
            ("shared", shared_bytes.clone(), shared),
            ("distinct", distinct_bytes.clone(), distinct),
        ] {
            let stored = fs::read(dir.join("assets").join(reference.hash.hex())).unwrap();
            assert_eq!(stored, bytes, "the stored bytes are the offered bytes");
            manifest.push_str(&format!(
                "{label} = {} bytes={}\n",
                reference.hash.hex(),
                bytes.len()
            ));
        }
        // The archive's own acceptance: the project reopens with
        // the oracle's values and every reference resolves.
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.object_with(1).unwrap().translation,
            [1.25, 0.0, -1.5]
        );
        assert_eq!(
            reopened.object_with(second).unwrap().translation,
            [3.0, 4.0, -5.0]
        );
        assert_eq!(reopened.read_asset(&shared).unwrap(), shared_bytes);
        assert_eq!(reopened.read_asset(&distinct).unwrap(), distinct_bytes);
        reopened.close().unwrap();

        // The archive's final shape: both databases checkpointed —
        // self-contained, no live WAL (a copier taking store.db
        // alone must not miss frames) — and the empty sidecars a
        // read connection may have created removed (the projects
        // are closed; the lock files are inert relics).
        for project in [&dir, &v1_dir] {
            let mut checkpoint = SqliteMedium::open_existing(project.join("store.db")).unwrap();
            engine_persist::CanonicalMedium::checkpoint(&mut checkpoint).unwrap();
            drop(checkpoint);
            for sidecar in ["store.db-wal", "store.db-shm", "journal.t1.lock"] {
                let _ = fs::remove_file(project.join(sidecar));
            }
        }
        fs::write(target.join("ORACLE.txt"), manifest).unwrap();
    }

    /// D2 (f): play derives from the authored value by value; the
    /// runtime session can advance without reaching back into the
    /// service's document.
    #[test]
    fn the_service_derives_an_isolated_play_instance() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        service
            .apply_edit(EditOp::MoveObject {
                id: service.object().id,
                translation: [1.5, 0.0, -2.0],
            })
            .unwrap();
        let authored = service.document().clone();
        let mut play = service.derive_saved_play_instance();
        play.pause();
        assert!(play.step(engine_core::MoveIntent::default()));
        play.toggle_camera();
        assert_eq!(
            service.document(),
            &authored,
            "runtime changes never reach the authored document"
        );
        assert_eq!(service.object().translation, [1.5, 0.0, -2.0]);
        drop(play);
        assert_eq!(service.document(), &authored, "stopping is dropping");
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D2 (g): reopen-and-walk is the interruption recovery. An
    /// ungraceful drop leaves the accepted journal head authoritative;
    /// the service's recovery entry rebuilds value and history.
    #[test]
    fn the_service_recovers_from_an_interrupted_session() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        service
            .apply_edit(EditOp::MoveObject {
                id: service.object().id,
                translation: [3.0, 1.0, -2.0],
            })
            .unwrap();
        // No close checkpoint: this is the interrupted-session shape.
        drop(service);

        let recovered = ProjectService::recover_from_interruption(&dir).unwrap();
        assert_eq!(recovered.object().translation, [3.0, 1.0, -2.0]);
        assert!(!recovered.recovery_required());
        assert_eq!(
            recovered.load_document().unwrap(),
            *recovered.document(),
            "the recovered value is the journal head"
        );
        recovered.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D2 (g), the old-project leg: the service opens a v1 head by
    /// explicit migration, in memory, with the `id + 1` watermark;
    /// an unmigratable head fails closed without writing the
    /// journal, and the old v1 content remains decodable.
    #[test]
    fn the_service_opens_v1_heads_by_migration_and_fails_closed_without_writes() {
        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[[1.25, 0.0, -1.5]]);
        let service = ProjectService::open(&dir).unwrap();
        assert_eq!(service.document().next_id(), 2);
        assert_eq!(service.object().translation, [1.25, 0.0, -1.5]);
        assert_eq!(
            service.document(),
            &SceneDocument::from_v1_object(&SceneObject {
                translation: [1.25, 0.0, -1.5],
                ..SceneObject::default()
            })
            .unwrap()
        );
        service.close().unwrap();

        // The id-ceiling v1 head is v1-valid but has no v2 watermark.
        let runtime = ProjectRuntime::open(&dir).unwrap();
        let mut medium = SqliteMedium::open_existing(runtime.root.join("store.db")).unwrap();
        let ceiling = SceneObject {
            id: u64::MAX,
            name: "Ceiling".to_owned(),
            ..SceneObject::default()
        };
        scene::save(&mut medium, &ceiling, runtime.spine.clock().as_u64()).unwrap();
        drop(medium);
        runtime.close().unwrap();
        let journal = dir.join("journal.t1");
        let before = fs::read(&journal).unwrap();
        let refusal = ProjectService::open(&dir).unwrap_err().to_string();
        assert!(refusal.contains("checked arithmetic overflow"), "{refusal}");
        assert_eq!(
            fs::read(&journal).unwrap(),
            before,
            "the failed service migration wrote nothing"
        );
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let old = scene::load(&mut audit).unwrap();
        assert_eq!(old.id, u64::MAX);
        assert_eq!(old.name, "Ceiling");
        drop(audit);
        remove_scratch_root(&root);
    }

    /// D2 (h): `Accepted`, `RejectedStaleParent`, and `Unknown` stay
    /// three different facts. The first advances the value; the
    /// second is a definite rejected write with a reopen refusal;
    /// the third is uncertainty and the recovery obligation. Neither
    /// non-accepted outcome permits a follow-on write from the stale
    /// in-memory value, and neither turns into a success.
    #[test]
    fn durability_outcomes_are_never_blurred_or_silently_retried() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let born = service.document().clone();
        let mut moved = born.clone();
        let mut object = service.object().clone();
        object.translation = [9.0, 0.0, 0.0];
        moved = moved.with_object(object).unwrap();

        let accepted = AppendOutcome::Accepted {
            id: hash_object(b"accepted"),
            tier: SyncTier::FullPosixSequence,
        };
        service.absorb_outcome(&moved, &accepted);
        assert_eq!(service.document(), &moved);
        assert!(!service.recovery_required());
        assert_eq!(
            ProjectService::require_accepted(accepted.clone()),
            Ok(accepted)
        );

        // A different candidate must never replace known-good state
        // on a stale rejection.
        let observed = Some(hash_object(b"foreign winner"));
        let stale = AppendOutcome::RejectedStaleParent { observed };
        let known = service.document().clone();
        service.absorb_outcome(&born, &stale);
        assert_eq!(service.document(), &known);
        assert!(
            !service.recovery_required(),
            "a definite stale rejection is not uncertainty"
        );
        assert_eq!(
            ProjectService::require_accepted(stale.clone()),
            Err(ServiceError::Durability(stale.clone()))
        );
        assert_eq!(
            ServiceError::Durability(stale.clone()).to_string(),
            "the project changed during the edit. Reopen it before retrying"
        );
        assert_eq!(
            service.append_document(&born),
            Err(ServiceError::Durability(stale.clone())),
            "no write is derived from the stale value"
        );

        // Unknown is the distinct uncertain fact: it names its
        // reason, requires recovery, and blocks every further write.
        let unknown = AppendOutcome::Unknown {
            reason: UnknownReason::CommitUncertain,
        };
        service.absorb_outcome(&born, &unknown);
        assert_eq!(service.document(), &known);
        assert!(service.recovery_required());
        assert_eq!(
            ProjectService::require_accepted(unknown.clone()),
            Err(ServiceError::Durability(unknown.clone()))
        );
        assert_eq!(
            ServiceError::Durability(unknown.clone()).to_string(),
            "the scene save outcome is uncertain (CommitUncertain). Reopen the project to \
             recover it"
        );
        assert_eq!(
            service.apply_edit(EditOp::MoveObject {
                id: service.object().id,
                translation: [10.0, 0.0, 0.0],
            }),
            Err(ServiceError::Durability(unknown.clone())),
            "uncertainty never becomes a silent retry"
        );
        assert_eq!(
            service.save_document(&born).unwrap_err(),
            ServiceError::Durability(unknown.clone())
        );
        drop(service);

        // The only way past either non-accepted state is the
        // recovery boundary, which derives value from the journal.
        let recovered = ProjectService::recover_from_interruption(&dir).unwrap();
        assert!(!recovered.recovery_required());
        assert_eq!(
            recovered.document(),
            &born,
            "recovery re-derives from the real journal, never the simulated in-memory candidate"
        );
        recovered.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D2 (h), the real stale-parent leg: a foreign writer commits
    /// between the service's advisory parent read and its SQLite
    /// CAS append. The outcome is the medium's genuine
    /// `RejectedStaleParent` (with the foreign head observed), the
    /// candidate is not installed, and the service's known-good
    /// value and write channel stay closed until reopen.
    #[test]
    fn stale_parent_is_a_real_sqlite_cas_outcome() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let born = service.document().clone();
        let mut candidate_object = service.object().clone();
        candidate_object.translation = [9.0, 0.0, 0.0];
        let candidate = born.with_object(candidate_object).unwrap();
        let mut foreign_object = service.object().clone();
        foreign_object.translation = [7.0, 0.0, 0.0];
        let foreign_document = born.with_object(foreign_object).unwrap();

        let foreign_dir = dir.clone();
        let foreign_write = foreign_document.clone();
        let outcome = service
            .append_document_for_test(&candidate, None, || {
                let mut foreign = SqliteMedium::open_existing(foreign_dir.join("store.db"))
                    .map_err(|error| error.to_string())?;
                match scene::save_document(&mut foreign, &foreign_write, 0)? {
                    AppendOutcome::Accepted { .. } => Ok(()),
                    other => Err(format!("the foreign write was not accepted: {other:?}")),
                }
            })
            .unwrap();
        let stale = match outcome {
            AppendOutcome::RejectedStaleParent { observed } => {
                AppendOutcome::RejectedStaleParent { observed }
            }
            other => panic!("expected a genuine stale-parent rejection, got {other:?}"),
        };
        let AppendOutcome::RejectedStaleParent { observed } = stale else {
            unreachable!()
        };
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(observed, audit.head().unwrap());
        // Windows cannot remove a directory while the audit connection
        // still holds the database open; release it before cleanup.
        drop(audit);
        assert_eq!(
            service.load_document().unwrap(),
            foreign_document,
            "the foreign revision is authoritative; the stale candidate did not install"
        );
        assert_eq!(service.document(), &born);
        assert!(
            !service.recovery_required(),
            "a definite stale rejection is not uncertainty"
        );
        assert_eq!(
            service.apply_edit(EditOp::MoveObject {
                id: service.object().id,
                translation: [10.0, 0.0, 0.0],
            }),
            Err(ServiceError::Durability(stale.clone())),
            "no write is derived from the stale in-memory value"
        );
        assert_eq!(
            service.apply_edit(EditOp::MoveObject {
                id: service.object().id,
                translation: born.objects()[0].translation,
            }),
            Err(ServiceError::Durability(stale.clone())),
            "a no-op after a stale rejection cannot claim success"
        );
        assert_eq!(
            service.save_document(&born),
            Err(ServiceError::Durability(stale.clone())),
            "a no-op save after a stale rejection cannot claim success"
        );
        assert_eq!(
            ServiceError::Durability(stale).to_string(),
            "the project changed during the edit. Reopen it before retrying"
        );
        service.close().unwrap();

        // A different writer can also win *before* save preparation.
        // The session must still compare against its original snapshot.
        let mut service = ProjectService::open(&dir).unwrap();
        let mut other = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let AppendOutcome::Accepted { id, .. } =
            scene::save_document(&mut other, &born, 0).unwrap()
        else {
            panic!("foreign write must win");
        };
        drop(other);
        assert_eq!(
            service.save_document(&candidate).unwrap().durability,
            Some(AppendOutcome::RejectedStaleParent { observed: Some(id) })
        );
        assert_eq!(service.document(), &foreign_document);
        assert_eq!(service.load_document().unwrap(), born);
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// D2 (h), the real uncertainty legs: the existing SQLite fault
    /// seam produces `Unknown{CommitUncertain}` at the two distinct
    /// commit windows. The service exposes the raw outcome and
    /// recovery obligation without guessing; reopen establishes the
    /// different durable truths (rolled back vs. installed).
    #[test]
    fn unknown_outcomes_are_real_sqlite_commit_windows() {
        let root = scratch_root();
        for (name, point, installed) in [
            ("commit-failure", SqliteFaultPoint::CommitFailure, false),
            ("after-commit", SqliteFaultPoint::AfterCommit, true),
        ] {
            let dir = root.join(name);
            let mut service = ProjectService::create(&dir).unwrap();
            let born = service.document().clone();
            let mut candidate_object = service.object().clone();
            candidate_object.translation = [9.0, 0.0, 0.0];
            let candidate = born.with_object(candidate_object).unwrap();
            let fault = SqliteFaultControl::new().arm(point, SqliteFaultAction::InjectError);

            let outcome = service
                .append_document_for_test(&candidate, Some(fault), || Ok(()))
                .unwrap();
            assert_eq!(
                outcome,
                AppendOutcome::Unknown {
                    reason: UnknownReason::CommitUncertain
                }
            );
            assert!(service.recovery_required());
            assert_eq!(
                service.document(),
                &born,
                "Unknown never adopts the candidate into the known-good value"
            );
            let durable = service.load_document().unwrap();
            assert_eq!(
                durable,
                if installed {
                    candidate.clone()
                } else {
                    born.clone()
                },
                "the fault window's durable truth is established by a fresh read"
            );
            assert_eq!(
                service.apply_edit(EditOp::MoveObject {
                    id: service.object().id,
                    translation: [10.0, 0.0, 0.0],
                }),
                Err(ServiceError::Durability(outcome.clone())),
                "uncertainty never becomes a silent retry"
            );
            // The no-op paths are write claims too: a save/undo/redo
            // that would have returned Ok (or a no-op receipt) must
            // not report success while recovery is owed.
            assert_eq!(
                service.apply_edit(EditOp::MoveObject {
                    id: service.object().id,
                    translation: born.objects()[0].translation,
                }),
                Err(ServiceError::Durability(outcome.clone())),
                "a no-op edit cannot clear the recovery obligation"
            );
            assert_eq!(
                service.save_document(&born),
                Err(ServiceError::Durability(outcome.clone())),
                "a no-op save cannot claim success while recovery is owed"
            );
            #[cfg(feature = "presentation")]
            {
                assert_eq!(
                    service.save_working_translation(
                        service.object().id,
                        born.objects()[0].translation,
                    ),
                    Err(ServiceError::Durability(outcome.clone())),
                    "the hub's save gesture cannot clear dirty after Unknown"
                );
                assert_eq!(
                    service.undo(),
                    Err(ServiceError::Durability(outcome.clone())),
                    "undo cannot report success while recovery is owed"
                );
                assert_eq!(
                    service.redo(),
                    Err(ServiceError::Durability(outcome.clone())),
                    "redo cannot report success while recovery is owed"
                );
            }
            drop(service);

            let recovered = ProjectService::recover_from_interruption(&dir).unwrap();
            assert!(!recovered.recovery_required());
            assert_eq!(
                recovered.document(),
                if installed { &candidate } else { &born },
                "reopen reconciles the actual durable chain, never the service's guess"
            );
            recovered.close().unwrap();
        }
        remove_scratch_root(&root);
    }
    /// The schema ladder, step 2 (the transform value ops' no-op law
    /// and history honesty — the set_object_definition twin): a
    /// real rotation change is a real revision the reopen carries;
    /// the same-value set appends NOTHING (the FA-24 law through
    /// the bit-exact document identity); the same-value set on a
    /// v1 head is the REQUIRED first v1→v2 upgrade (never
    /// suppressed); an unknown id and a non-finite value refuse
    /// typed appending nothing; and a transform change is not a
    /// translation move — no undo pair in-session and no phantom
    /// step after the reopen (the #211 lesson).
    #[test]
    fn transform_value_edits_follow_the_no_op_law_and_leave_history_honest() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;

        // The unknown id and the non-finite value refuse typed
        // (the one admission rule, mapped), appending nothing.
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);
        let unknown = service.set_object_rotation(9, [1.0, 0.0, 0.0]).unwrap_err();
        assert_eq!(
            unknown,
            ServiceError::Refusal("the scene has no object with ID 9".to_owned())
        );
        let non_finite = service
            .set_object_rotation(id, [f32::NAN, 0.0, 0.0])
            .unwrap_err()
            .to_string();
        assert!(
            non_finite.contains("invalid-object"),
            "the non-finite rotation is the field-integrity gate's own error: {non_finite}"
        );
        let non_finite_scale = service
            .set_object_scale(id, [1.0, f32::INFINITY, 1.0])
            .unwrap_err()
            .to_string();
        assert!(
            non_finite_scale.contains("invalid-object"),
            "{non_finite_scale}"
        );
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(audit.head().unwrap(), head, "the refusals appended nothing");
        drop(audit);

        // The real rotation change: a real revision.
        let rotated = service.set_object_rotation(id, [90.0, 0.0, 0.0]).unwrap();
        assert!(rotated.changed);
        assert!(matches!(
            rotated.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        assert_eq!(service.object_with(id).unwrap().rotation, [90.0, 0.0, 0.0]);
        // The scale beside it: a second real revision, and the
        // head's content bytes are exactly the document's encode
        // (save/reopen equality at the populated checkpoint).
        let scaled = service.set_object_scale(id, [2.0, 2.0, 2.0]).unwrap();
        assert!(scaled.changed);
        let populated = service.document().clone();
        service.close().unwrap();
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document(), &populated);
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            scene_content_bytes(&mut audit),
            populated.encode(),
            "the head content is exactly the document's bytes"
        );
        drop(audit);
        assert_eq!(reopened.object_with(id).unwrap().rotation, [90.0, 0.0, 0.0]);
        assert_eq!(reopened.object_with(id).unwrap().scale, [2.0, 2.0, 2.0]);

        // The no-op: setting the SAME rotation and scale appends
        // nothing (the FA-24 law, the same receipt shape).
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);
        let no_op = reopened.set_object_rotation(id, [90.0, 0.0, 0.0]).unwrap();
        assert!(!no_op.changed, "the equal-value rotation set is a no-op");
        assert_eq!(no_op.durability, None);
        let no_op = reopened.set_object_scale(id, [2.0, 2.0, 2.0]).unwrap();
        assert!(!no_op.changed);
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(audit.head().unwrap(), head, "the no-ops appended nothing");
        drop(audit);
        // A value equal to the DEFAULT by bits is a real revision
        // through this door too — the section DROPS from the
        // successor's bytes (the absent-when-default law: the
        // save bytes differ).
        let defaulted = reopened.set_object_rotation(id, [0.0, 0.0, 0.0]).unwrap();
        assert!(
            defaulted.changed,
            "returning to the no-rotation default is a real revision — the section drops"
        );
        assert!(matches!(
            defaulted.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        assert_eq!(reopened.object_with(id).unwrap().rotation, [0.0; 3]);
        reopened.close().unwrap();
        let defaulted_reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            defaulted_reopened.object_with(id).unwrap().rotation,
            [0.0; 3]
        );
        defaulted_reopened.close().unwrap();

        // History honesty (the #211 lesson): a transform change is
        // not a translation move — no undo pair in-session, and the
        // reopened walk offers no phantom step (the surface is the
        // presentation composition's; the headless build carries
        // the same journal).
        #[cfg(feature = "presentation")]
        {
            let mut service = ProjectService::open(&dir).unwrap();
            assert_eq!(
                service.undo_depth(),
                0,
                "the transform edits minted no translation pair"
            );
            service.set_object_scale(id, [3.0, 3.0, 3.0]).unwrap();
            assert_eq!(
                service.undo_depth(),
                0,
                "an in-session transform edit mints no pair either"
            );
            service.close().unwrap();
            let reopened = ProjectService::open(&dir).unwrap();
            assert_eq!(
                reopened.undo_depth(),
                0,
                "the reopened walk offers no phantom step for the transform edits"
            );
            assert_eq!(reopened.object_with(id).unwrap().scale, [3.0, 3.0, 3.0]);
            reopened.close().unwrap();
        }

        // The v1-head leg: the same-value set on a migrated head is
        // the REQUIRED first v1→v2 upgrade — a real revision (the
        // FA-24 law through the new seams).
        let v1_dir = root.join("v1-route");
        create_v1_project(&v1_dir, &[[1.25, 0.0, -1.5]]);
        let mut service = ProjectService::open(&v1_dir).unwrap();
        let id = service.object().id;
        let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
        let v1_head = audit.head().unwrap();
        drop(audit);
        // The equal-DEFAULT set (None -> absent) on a v1 head: the
        // upgrade revision lands.
        let upgrade = service.set_object_rotation(id, [0.0, 0.0, 0.0]).unwrap();
        assert!(upgrade.changed, "the v1 head's first scene event is real");
        assert!(matches!(
            upgrade.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
        assert_ne!(
            audit.head().unwrap(),
            v1_head,
            "the equal-value set on a v1 head appended the upgrade revision"
        );
        assert_eq!(
            scene_content_bytes(&mut audit),
            service.document().encode(),
            "the head content is now the v2 form"
        );
        drop(audit);
        // And the stored value now no-ops.
        let repeated = service.set_object_rotation(id, [0.0, 0.0, 0.0]).unwrap();
        assert!(!repeated.changed);
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (the unified bit-exact no-op law, the #226 hazard's
    /// step-2 arm — pinned at the raw-save door): a candidate
    /// differing from the head ONLY in a rotation or ONLY in a
    /// scale is a REAL revision, never a suppressed edit — an
    /// incomplete `documents_bit_identical` (one that omitted the
    /// transform comparisons) would no-op them away and silently
    /// drop them from the journal. The candidates are built through
    /// the value seams (identical ids, watermarks, and structure —
    /// the successor law admits a VALUE change on the existing
    /// objects).
    #[test]
    fn transform_only_changes_are_real_revisions_through_the_raw_save_door() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        service.set_object_rotation(id, [45.0, 0.0, 0.0]).unwrap();
        service.set_object_scale(id, [2.0, 1.0, 1.0]).unwrap();
        let stored = service.document().clone();
        service.close().unwrap();
        let mut service = ProjectService::open(&dir).unwrap();
        assert_eq!(service.document(), &stored);

        // The rotation-only candidate: the SAME value construction
        // replayed with one rotation axis moved — the ONLY
        // difference is the rotation value.
        let mut rotated = stored.clone();
        let mut object = rotated.objects()[0].clone();
        object.rotation = [90.0, 0.0, 0.0];
        rotated = rotated.with_object(object).unwrap();
        let saved = service.save_document(&rotated).unwrap();
        assert!(
            saved.changed,
            "a rotation-only edit is a real revision, never a no-op"
        );
        assert!(matches!(
            saved.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        // The scale-only candidate: the same shape on the scale.
        let mut scaled = service.document().clone();
        let mut object = scaled.objects()[0].clone();
        object.scale = [2.0, 4.0, 1.0];
        scaled = scaled.with_object(object).unwrap();
        let saved = service.save_document(&scaled).unwrap();
        assert!(
            saved.changed,
            "a scale-only edit is a real revision, never a no-op"
        );
        // The signed-zero arm (the #226 law's own class on the new
        // triples): a sign-only flip on a rotation axis is REAL.
        let mut flipped = service.document().clone();
        let mut object = flipped.objects()[0].clone();
        object.rotation = [90.0, -0.0, 0.0];
        flipped = flipped.with_object(object).unwrap();
        let saved = service.save_document(&flipped).unwrap();
        assert!(
            saved.changed,
            "a signed-zero rotation flip is a real revision — the wire bits differ"
        );
        assert_eq!(
            service.object_with(id).unwrap().rotation.map(f32::to_bits),
            [90.0, -0.0, 0.0].map(f32::to_bits),
            "the signed-zero flip is stored as its own bits (the == form equates it)"
        );
        // Every real revision is durable — nothing was swallowed.
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.object_with(id).unwrap().rotation.map(f32::to_bits),
            [90.0, -0.0, 0.0].map(f32::to_bits),
            "the signed-zero flip reopened as its own bits (the == form equates it)"
        );
        assert_eq!(reopened.object_with(id).unwrap().scale, [2.0, 4.0, 1.0]);
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (the ladder's step 2, save/reopen equality at the
    /// value boundaries — the bounds measured from the wire form):
    /// the f32 boundary values (±MAX, the smallest subnormal, the
    /// signed zeros) set through the service's value ops save,
    /// close, and reopen BIT-EXACTLY — the head's content bytes are
    /// exactly the document's encode — and the signed-zero rotation
    /// rides its section as a REAL value (the absent-when-default
    /// law compares bits, never `f32 ==`).
    #[test]
    fn transform_boundaries_save_and_reopen_bit_exactly_through_the_service() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        let rotation = [f32::MAX, f32::from_bits(1), -0.0];
        let scale = [-f32::MAX, f32::MIN_POSITIVE, 1.0e-45];
        assert!(service.set_object_rotation(id, rotation).unwrap().changed);
        assert!(service.set_object_scale(id, scale).unwrap().changed);
        let stored = service.document().clone();
        service.close().unwrap();

        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document(), &stored);
        let object = reopened.object_with(id).unwrap();
        assert_eq!(
            object.rotation.map(f32::to_bits),
            rotation.map(f32::to_bits),
            "the rotation boundary values reopen bit-exactly"
        );
        assert_eq!(
            object.scale.map(f32::to_bits),
            scale.map(f32::to_bits),
            "the scale boundary values reopen bit-exactly"
        );
        assert_eq!(
            object.rotation[2].to_bits(),
            (-0.0f32).to_bits(),
            "the signed zero survives the round trip as its own bits"
        );
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            scene_content_bytes(&mut audit),
            stored.encode(),
            "the head content is exactly the document's bytes"
        );
        drop(audit);
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (the ladder's step 3, the parent value op's whole
    /// law set): a real re-parent is a real revision the reopen
    /// carries; the same-value set appends nothing (the FA-24 law
    /// through the parent comparison); a detach to `None` DROPS
    /// the section — a real revision, exactly as a re-parent is;
    /// the unknown id and the bad edges (self, dangling,
    /// cycle-forming) refuse typed appending nothing; a parent
    /// change is not a translation move — no undo pair in-session
    /// and no phantom step after the reopen (the step-1/2 recorded
    /// choice); and the same-value set on a v1 head is the
    /// REQUIRED first v1→v2 upgrade (never suppressed).
    #[test]
    fn parent_value_edits_follow_the_no_op_law_and_leave_history_honest() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let root_id = service.object().id;
        let child = service
            .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();

        // The unknown id and the bad edges refuse typed (the one
        // admission rule set, mapped), appending nothing.
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);
        let unknown = service.set_object_parent(9, Some(root_id)).unwrap_err();
        assert_eq!(
            unknown,
            ServiceError::Refusal("the scene has no object with ID 9".to_owned())
        );
        let self_parent = service
            .set_object_parent(child, Some(child))
            .unwrap_err()
            .to_string();
        assert!(
            self_parent.contains("self-parent"),
            "the self-parent is the admission's own error: {self_parent}"
        );
        let dangling = service
            .set_object_parent(child, Some(99))
            .unwrap_err()
            .to_string();
        assert!(
            dangling.contains("dangling-parent"),
            "the dangling parent is the admission's own error: {dangling}"
        );
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(audit.head().unwrap(), head, "the refusals appended nothing");
        drop(audit);

        // The real re-parent: a real revision, durable and carried
        // by the reopen.
        let parented = service.set_object_parent(child, Some(root_id)).unwrap();
        assert!(parented.changed);
        assert!(matches!(
            parented.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        assert_eq!(service.object_with(child).unwrap().parent, Some(root_id));
        let stored = service.document().clone();
        service.close().unwrap();
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document(), &stored);
        assert_eq!(reopened.object_with(child).unwrap().parent, Some(root_id));
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            scene_content_bytes(&mut audit),
            stored.encode(),
            "the head content is exactly the document's bytes"
        );
        drop(audit);

        // The no-op: setting the SAME parent appends nothing (the
        // FA-24 law, the same receipt shape).
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);
        let no_op = reopened.set_object_parent(child, Some(root_id)).unwrap();
        assert!(!no_op.changed, "the equal-value parent set is a no-op");
        assert_eq!(no_op.durability, None);
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(audit.head().unwrap(), head, "the no-op appended nothing");
        drop(audit);

        // The cycle-forming edge: parenting the ROOT to its own
        // child would close the ring — refused typed, appending
        // nothing.
        let cycle = reopened
            .set_object_parent(root_id, Some(child))
            .unwrap_err()
            .to_string();
        assert!(
            cycle.contains("parent-cycle"),
            "the cycle-forming parent is the forest rule's own error: {cycle}"
        );
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            audit.head().unwrap(),
            head,
            "the cycle refusal appended nothing"
        );
        drop(audit);

        // The detach: `None` DROPS the section from the successor's
        // bytes — a real revision (the absent-when-None law), not a
        // suppressed edit.
        let detached = reopened.set_object_parent(child, None).unwrap();
        assert!(
            detached.changed,
            "the detach-to-root is a real revision — the section drops"
        );
        assert!(matches!(
            detached.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        assert_eq!(reopened.object_with(child).unwrap().parent, None);
        reopened.close().unwrap();
        let detached_reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(detached_reopened.object_with(child).unwrap().parent, None);
        detached_reopened.close().unwrap();

        // History honesty (the #211 lesson, the recorded choice): a
        // parent change is not a translation move — no undo pair
        // in-session, and the reopened walk offers no phantom step.
        #[cfg(feature = "presentation")]
        {
            let mut service = ProjectService::open(&dir).unwrap();
            assert_eq!(
                service.undo_depth(),
                0,
                "the parent edits minted no translation pair"
            );
            service.set_object_parent(child, Some(root_id)).unwrap();
            assert_eq!(
                service.undo_depth(),
                0,
                "an in-session parent edit mints no pair either"
            );
            service.close().unwrap();
            let reopened = ProjectService::open(&dir).unwrap();
            assert_eq!(
                reopened.undo_depth(),
                0,
                "the reopened walk offers no phantom step for the parent edits"
            );
            assert_eq!(reopened.object_with(child).unwrap().parent, Some(root_id));
            reopened.close().unwrap();
        }

        // The v1-head leg: the same-value set (None -> absent) on a
        // migrated head is the REQUIRED first v1→v2 upgrade — a
        // real revision (the FA-24 law through the new seam).
        let v1_dir = root.join("v1-route");
        create_v1_project(&v1_dir, &[[1.25, 0.0, -1.5]]);
        let mut service = ProjectService::open(&v1_dir).unwrap();
        let id = service.object().id;
        let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
        let v1_head = audit.head().unwrap();
        drop(audit);
        let upgrade = service.set_object_parent(id, None).unwrap();
        assert!(upgrade.changed, "the v1 head's first scene event is real");
        assert!(matches!(
            upgrade.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
        assert_ne!(
            audit.head().unwrap(),
            v1_head,
            "the equal-value set on a v1 head appended the upgrade revision"
        );
        assert_eq!(
            scene_content_bytes(&mut audit),
            service.document().encode(),
            "the head content is now the v2 form"
        );
        drop(audit);
        // And the stored value now no-ops.
        let repeated = service.set_object_parent(id, None).unwrap();
        assert!(!repeated.changed);
        service.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (the unified bit-exact no-op law, the #226 hazard's
    /// step-3 arm — pinned at the raw-save door): a candidate
    /// differing from the head ONLY in a parent edge is a REAL
    /// revision, never a suppressed edit — an incomplete
    /// `documents_bit_identical` (one that omitted the parent
    /// comparison) would no-op it away and silently drop it from
    /// the journal. The candidates are built through the value
    /// seams (identical ids, watermarks, and structure — the
    /// successor law admits a VALUE change on the existing
    /// objects).
    #[test]
    fn parent_only_changes_are_real_revisions_through_the_raw_save_door() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let root_id = service.object().id;
        let child = service
            .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        service.set_object_parent(child, Some(root_id)).unwrap();
        let stored = service.document().clone();
        service.close().unwrap();
        let mut service = ProjectService::open(&dir).unwrap();
        assert_eq!(service.document(), &stored);

        // The re-parent-only candidate: the ONLY difference is the
        // parent edge (a grandchild chain — the second object
        // re-parented to a THIRD minted object, then that object
        // removed... the simple form: the same two objects, the
        // child detached and re-parented — each edit changes only
        // the parent field).
        let mut detached = stored.clone();
        let mut object = detached.objects()[1].clone();
        object.parent = None;
        detached = detached.with_object(object).unwrap();
        let saved = service.save_document(&detached).unwrap();
        assert!(
            saved.changed,
            "a detach-only edit is a real revision, never a no-op"
        );
        assert!(matches!(
            saved.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        // The re-parent-only candidate: the child re-parented back.
        let mut reparented = service.document().clone();
        let mut object = reparented.objects()[1].clone();
        object.parent = Some(root_id);
        reparented = reparented.with_object(object).unwrap();
        let saved = service.save_document(&reparented).unwrap();
        assert!(
            saved.changed,
            "a re-parent-only edit is a real revision, never a no-op"
        );
        // Every real revision is durable — nothing was swallowed.
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.object_with(child).unwrap().parent,
            Some(root_id),
            "the parent-only revisions reopened as their final value"
        );
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }

    /// WITNESS (the ladder's step 3, the in-use removal — the
    /// remove_definition precedent): an object another object
    /// parents to refuses removal (the successor would strand the
    /// children's parent edges — a document whose decode refuses),
    /// the refusal appends nothing, and the removal proceeds once
    /// the child detaches; the reopened project holds the honest
    /// post-removal state, and the D3 restore primitive re-admits
    /// the removed object with a legal parent edge.
    #[test]
    fn remove_object_refuses_while_parented_to() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let root_id = service.object().id;
        let child = service
            .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        service.set_object_parent(child, Some(root_id)).unwrap();
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = audit.head().unwrap();
        drop(audit);

        // The in-use refusal: the parented-to object refuses the
        // removal, appending nothing.
        let refusal = service.remove_object(root_id).unwrap_err();
        assert_eq!(
            refusal,
            ServiceError::Refusal(
                "the object 1 is parented to by another object (detach the children first)"
                    .to_owned()
            )
        );
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_eq!(
            audit.head().unwrap(),
            head,
            "the in-use refusal appended nothing"
        );
        drop(audit);

        // Detached, the removal proceeds — and the D3 restore
        // primitive re-admits the removed object with a LEGAL
        // parent edge (the child re-parented to the restored
        // root).
        service.set_object_parent(child, None).unwrap();
        let removed = service.remove_object(root_id).unwrap();
        assert_eq!(removed.id, root_id);
        service.restore_object(removed).unwrap();
        service.set_object_parent(child, Some(root_id)).unwrap();
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.objects().len(), 2);
        assert_eq!(reopened.object_with(child).unwrap().parent, Some(root_id));
        reopened.close().unwrap();
        remove_scratch_root(&root);
    }
}
