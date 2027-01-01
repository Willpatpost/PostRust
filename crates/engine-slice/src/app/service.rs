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
use super::scene::{self, DocumentDecodeLimits, DocumentHead, SceneDocument, SceneObject};

#[cfg(feature = "presentation")]
use super::journal::JournalUndo;
#[cfg(feature = "presentation")]
use super::ops::{OpStack, SceneOp};
use super::play::PlaySession;
#[cfg(feature = "presentation")]
use super::scene::triples_bit_identical;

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

mod edits;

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
/// requested direction had no history; `translation`, `rotation`,
/// and `scale` carry the step's restored/re-applied triple when the
/// op recorded one (a step restores exactly the field its op
/// recorded — the hub's machine-absorb seam reads the field it
/// names); `durability` is the accepted append when the step
/// journaled (a step that restores an already durable value
/// honestly appends nothing).
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryOutcome {
    /// The target of the applied operation, including recovered moves.
    pub object: Option<u64>,
    pub applied: bool,
    pub translation: Option<[f32; 3]>,
    /// The restored/re-applied rotation triple (a Rotate op's step).
    pub rotation: Option<[f32; 3]>,
    /// The restored/re-applied scale triple (a Scale op's step).
    pub scale: Option<[f32; 3]>,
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
    /// The FA-07 session anchor: the latest-scene facts the open's
    /// mandatory walk proved (and every accepted append
    /// re-established from its own receipt) plus the authority-row
    /// copy that walk validated. `load_document`'s flat path serves
    /// only under these facts' head-equality + hash re-verification;
    /// any drift or failure degrades to the walked fallback. The
    /// initial value is unproven (create's born append replaces it
    /// before the service is ever returned).
    latest: scene::LatestSceneFacts,
    authority_row: Vec<u8>,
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
        let authority_row = writer
            .authority_row_bytes()
            .map_err(|error| ServiceError::Refusal(format!("read project authority: {error:?}")))?
            .ok_or_else(|| {
                ServiceError::Refusal("the founded project carries no authority row".to_owned())
            })?;
        let mut service = Self {
            writer,
            runtime,
            latest: scene::LatestSceneFacts {
                proven_head: engine_persist::Hash::ZERO,
                scene: None,
            },
            authority_row,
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
        // The FA-07 session anchor: capture the walk's own selection
        // (the record's identity and single content object) BEFORE
        // the decode consumes it, then keep the facts only after the
        // decode proved the record decodable (a malformed family
        // record refuses the open below exactly as before — the
        // anchor never outlives a refusal) together with the head
        // the walk verified and the authority row it validated.
        let walked_scene =
            record
                .as_ref()
                .and_then(|record| match record.content_refs.as_slice() {
                    [content] => Some((record.id(), *content)),
                    _ => None,
                });
        let (document, head_stores_document) = Self::decode_head(&mut writer, record)?;
        let proven_head = writer
            .verified_head()
            .expect("a service open follows a founded campaign");
        let authority_row = writer
            .authority_row_bytes()
            .map_err(|error| {
                ServiceError::Refusal(format!(
                    "read project authority for {}: {error:?}",
                    runtime.root.display()
                ))
            })?
            .ok_or_else(|| {
                ServiceError::Refusal("the founded project carries no authority row".to_owned())
            })?;
        let latest = scene::LatestSceneFacts {
            proven_head,
            scene: walked_scene,
        };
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
            latest,
            authority_row,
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
    /// the boundary operation that loads into a live session. The
    /// FA-07 session anchor serves the lookup when its facts hold
    /// (a flat number of record reads — see
    /// `scene::load_latest_document`; the served bytes are read
    /// from disk and hash-verified, so the audit still observes the
    /// durable truth independently of the writer's in-memory
    /// document); any drift or failed re-verification degrades to
    /// the mandatory verified walk, which remains exactly the
    /// pre-locator lookup for every chain ever written.
    pub fn load_document(&self) -> ServiceResult<SceneDocument> {
        // An explicit audit must observe disk independently of the writer.
        let root = self.root();
        let (document, _report) = scene::load_latest_document(
            &root.join("store.db"),
            &self.latest,
            &self.authority_row,
            &DOCUMENT_DECODE_LIMITS,
        )
        .map_err(|error| {
            ServiceError::Refusal(format!("read project {}: {error}", root.display()))
        })?;
        Ok(document)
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
        // `SceneDocument::same_encoding`). `PartialEq` is not the
        // condition: it equates signed-zero translations.
        if self.head_stores_document && document.same_encoding(&self.document) {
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
    /// blocker-2 second half). The KIND-2 boundary (D2-R amendment):
    /// every new kind-2 identity and newly activated sign passes its gate
    /// BEFORE any journal work — the one policy for every revision
    /// door (the raw save, the edit channel, the structural seam, the
    /// attach); a refusal leaves the held document, the journal and
    /// every existing reference untouched. Reopen is never gated
    /// (an old damaged project stays openable and repairable).
    fn append_under_authority(&mut self, document: &SceneDocument) -> ServiceResult<AppendOutcome> {
        document.admit(&DOCUMENT_DECODE_LIMITS).map_err(|error| {
            ServiceError::Refusal(format!(
                "the save would produce a revision the project cannot reopen: {error}"
            ))
        })?;
        let attachment_changed = self.validate_revision_references(document)?;
        self.runtime
            .assert_authoritative()
            .map_err(ServiceError::Refusal)?;
        #[cfg(feature = "crash-test-seams")]
        crate::interrupt_publication("import-before-append");
        let outcome = scene::save_document(
            &mut self.writer,
            document,
            self.runtime.spine.clock().as_u64(),
        )
        .map_err(ServiceError::Refusal)?;
        #[cfg(feature = "crash-test-seams")]
        if matches!(outcome, AppendOutcome::Accepted { .. }) {
            crate::interrupt_publication("import-before-ack");
        }
        #[cfg(feature = "presentation")]
        if attachment_changed && matches!(outcome, AppendOutcome::Accepted { .. }) {
            self.ops.clear_redo();
        }
        #[cfg(not(feature = "presentation"))]
        let _ = attachment_changed;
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
            self.ops.commit(SceneOp::Move {
                object: after.id,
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
            AppendOutcome::Accepted { id, .. } => {
                self.document = document.clone();
                self.recovery_required = false;
                self.write_refusal = None;
                self.head_stores_document = true;
                // The FA-07 session anchor's save-boundary refresh:
                // the append's own receipt IS the proof (the new
                // record is the head and the newest scene revision
                // by construction), so the facts update in memory —
                // no auxiliary write, nothing to interrupt. An
                // uncertain append (`Unknown` below) needs no
                // invalidation either way: if the candidate
                // installed, the observed head drifts from these
                // facts and the lookup degrades to the walk; if it
                // did not, the head is unchanged and the facts
                // remain the walk-proven truth.
                let content = engine_persist::hash::hash_object(&document.encode());
                self.latest = scene::LatestSceneFacts {
                    proven_head: *id,
                    scene: Some((*id, content)),
                };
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

    /// Legacy compatibility derivation from a working world position for the
    /// first object and the durable hierarchy for its siblings. New validated
    /// consumers use [`Self::derive_play_instance_checked`] instead.
    pub fn derive_play_instance(&self, working_translation: [f32; 3]) -> PlaySession {
        self.derive_scene_play(self.object().id, working_translation, |id| {
            scene::composed_world_translation(self.objects(), id)
        })
    }

    /// Legacy frozen collision snapshot for existing public callers.
    /// Non-held StaticMesh references are skipped, while the held object
    /// remains dynamic even when it carries artwork. Validated editor and
    /// opt-in consumers use [`Self::derive_scene_play_checked`] below, which
    /// refuses unsupported roles, invalid poses, and blocked starts instead
    /// of manufacturing a blocker for arbitrary imported artwork.
    pub(super) fn derive_scene_play(
        &self,
        held: u64,
        position: [f32; 3],
        pose: impl Fn(u64) -> Option<[f32; 3]>,
    ) -> PlaySession {
        let boxes = self.objects().iter().filter_map(|object| {
            if object.id == held {
                return None;
            }
            let shared = object
                .definition
                .and_then(|id| self.document.definition_with(id));
            if object
                .assets
                .iter()
                .chain(shared.into_iter().flat_map(|d| &d.assets))
                .any(|asset| asset.kind == scene::AssetKind::StaticMesh)
            {
                return None;
            }
            pose(object.id)
        });
        PlaySession::with_boxes(position, boxes)
    }

    /// Legacy saved-project derivation over durable world coordinates.
    /// Validated consumers use [`Self::derive_saved_play_instance_checked`].
    pub fn derive_saved_play_instance(&self) -> PlaySession {
        let first = self.object();
        self.derive_play_instance(
            scene::composed_world_translation(self.objects(), first.id)
                .unwrap_or(first.translation),
        )
    }

    /// The first real object for checked derivation, never the empty-scene
    /// compatibility stand-in.
    fn first_play_object(&self) -> ServiceResult<&SceneObject> {
        self.objects().first().ok_or_else(|| {
            ServiceError::Refusal(
                "the empty scene holds no object to play — create an object first".to_owned(),
            )
        })
    }

    /// Derive a Play session only when the current-format objects have
    /// supported collision roles and the fixed player spawn is clear.
    /// Legacy derivation above is unchanged for compatibility; actual editor
    /// starts and opt-in checked consumers use this path.
    pub(super) fn derive_scene_play_checked(
        &self,
        held: u64,
        world_override: Option<[f32; 3]>,
        local: impl Fn(&SceneObject) -> ([f32; 3], [f32; 3], [f32; 3]),
    ) -> ServiceResult<PlaySession> {
        if self.object_with(held).is_none() {
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {held}"
            )));
        }
        // One local source for transform admission and child-first
        // composition. Only the public working-world API overrides the
        // moving body's final position, leaving its siblings durable.
        let pose = |id| {
            scene::composed_world_translation_over(self.objects(), id, &|key| {
                self.object_with(key).map(|object| local(object).0)
            })
        };
        let position = world_override.or_else(|| pose(held)).ok_or_else(|| {
            ServiceError::Refusal(format!(
                "the scene cannot compose a Play position for object {held}"
            ))
        })?;
        if !position.iter().all(|value| value.is_finite()) {
            return Err(ServiceError::Refusal(format!(
                "object {held} has a non-finite composed Play position"
            )));
        }

        let mut static_poses = Vec::new();
        let mut actor = None;
        let mut spawn = super::play::PLAYER_SPAWN_FEET;
        for object in self.objects() {
            let role = scene::play_collision_role(self.document(), object, held)
                .map_err(ServiceError::Refusal)?;
            scene::validate_play_translation_only(object, local(object))
                .map_err(ServiceError::Refusal)?;
            if object
                .definition
                .and_then(|id| self.document().definition_with(id))
                .is_some_and(|d| {
                    d.assets
                        .iter()
                        .any(|r| r.kind == scene::AssetKind::Collider)
                })
            {
                return Err("assign colliders directly to instances".into());
            }
            if object
                .assets
                .iter()
                .any(|r| r.kind == scene::AssetKind::Collider)
            {
                self.verify_collider(object)?;
                if let Some(skin) = self.check_art(object)? {
                    if actor.is_some() {
                        return Err("only one player collider is supported".into());
                    }
                    spawn = pose(object.id).ok_or("invalid player position")?;
                    actor = Some(Box::new(super::pusher::Pusher::new(skin, spawn)?));
                }
            }
            if object.id == held || role != scene::PlayCollisionRole::StaticBox {
                continue;
            }
            let object_pose = pose(object.id).ok_or_else(|| {
                ServiceError::Refusal(format!(
                    "the scene cannot compose a Play position for object {}",
                    object.id
                ))
            })?;
            if !object_pose.iter().all(|value| value.is_finite()) {
                return Err(ServiceError::Refusal(format!(
                    "object {} has a non-finite composed Play position",
                    object.id
                )));
            }
            static_poses.push((object.id, object_pose));
        }

        let room = super::play::PlayRoom::new(
            position,
            static_poses.iter().map(|(_, object_pose)| *object_pose),
        );
        Self::validate_play_start(
            room.player_world(),
            held,
            &static_poses,
            spawn,
            actor.is_some(),
        )?;
        let mut session = PlaySession::from_room(room, spawn);
        #[cfg(feature = "presentation")]
        {
            session.proxies = Some(super::play::PlayProxies {
                moving: held,
                boxes: static_poses,
            });
        }
        session.pusher = actor;
        if session.pusher.is_some() {
            session.toggle_camera();
        }
        Ok(session)
    }

    /// Check the actual derived colliders in their deterministic order,
    /// refusing authored geometry outside the room or independent obstacles
    /// blocking the spawn. Only the legacy fixed spawn permits overlap
    /// with the moving body for first-step depenetration (CA-001).
    fn validate_play_start(
        world: &engine_core::CollisionWorld,
        held: u64,
        static_poses: &[(u64, [f32; 3])],
        spawn: [f32; 3],
        has_pusher: bool,
    ) -> ServiceResult<()> {
        let colliders = world.colliders();
        let Some(moving) = colliders.len().checked_sub(1) else {
            return Err(ServiceError::Refusal(
                "the derived Play world has no player spawn colliders".to_owned(),
            ));
        };
        let Some(first_authored) = moving.checked_sub(static_poses.len()) else {
            return Err(ServiceError::Refusal(
                "the derived Play world has an inconsistent collider order".to_owned(),
            ));
        };
        if let Some(bounds) = world.bounds() {
            for (index, collider) in colliders.iter().enumerate().skip(first_authored) {
                let outside = (0..3).any(|axis| {
                    collider.min[axis] < bounds.min[axis] || collider.max[axis] > bounds.max[axis]
                });
                if !outside {
                    continue;
                }
                let id = if index == moving {
                    held
                } else {
                    static_poses[index - first_authored].0
                };
                return Err(ServiceError::Refusal(format!(
                    "object {id} lies outside the Play room bounds; move it inside before Play"
                )));
            }
        }
        let (min, max) = engine_core::player_box(spawn, &crate::movement::player_config());
        if let Some(bounds) = world.bounds()
            && (0..3).any(|i| min[i] < bounds.min[i] || max[i] > bounds.max[i])
        {
            return Err("player collider is outside the room".into());
        }
        for (index, collider) in colliders.iter().enumerate() {
            if index == moving && !has_pusher {
                // CA-001: the moving held body keeps the legacy first-step
                // depenetration path. Only independent obstacles refuse start.
                continue;
            }
            let overlaps =
                (0..3).all(|axis| min[axis] < collider.max[axis] && max[axis] > collider.min[axis]);
            if !overlaps {
                continue;
            }
            if index == moving {
                return Err("the Pusher overlaps the moving crate".into());
            }
            if index >= first_authored {
                let id = static_poses[index - first_authored].0;
                return Err(ServiceError::Refusal(format!(
                    "the player spawn is blocked by object {id}; move it out of the room entrance before Play"
                )));
            }
            return Err(ServiceError::Refusal(
                "the player spawn is blocked by the room geometry; clear the entrance before Play"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    /// Checked counterpart to [`Self::derive_play_instance`] for opt-in
    /// service consumers. The first object remains the dynamic body.
    pub fn derive_play_instance_checked(
        &self,
        working_translation: [f32; 3],
    ) -> ServiceResult<PlaySession> {
        self.derive_play_at(self.first_play_object()?.id, Some(working_translation))
    }

    fn derive_play_at(
        &self,
        held: u64,
        world_override: Option<[f32; 3]>,
    ) -> ServiceResult<PlaySession> {
        self.derive_scene_play_checked(held, world_override, |object| {
            (object.translation, object.rotation, object.scale)
        })
    }

    /// Checked saved-project derivation over durable world coordinates.
    pub fn derive_saved_play_instance_checked(&self) -> ServiceResult<PlaySession> {
        self.derive_saved_play_for_object(self.first_play_object()?.id)
    }

    /// Use the selected object's composed position and the same scene-wide
    /// admission rules as editor Play. Selection never changes the document.
    pub fn derive_saved_play_for_object(&self, held: u64) -> ServiceResult<PlaySession> {
        self.derive_play_at(held, None)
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
mod tests;
