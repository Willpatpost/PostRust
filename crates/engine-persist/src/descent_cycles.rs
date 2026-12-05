//! (F-30) The two head-down descents' termination witnesses.
//!
//! `probe_confirmed` and `CommitVerifier::walk_chain` each carry
//! their own visited-set, so a cyclic medium refuses typed
//! (`MediumError::Chain { rule: "cycle" }`) instead of looping. The
//! fixture is the reachable cycle form the walk differential corpus
//! established — a skip-table jump targeting an already-walked
//! record (a literal parent cycle is a hash fixed point, so it is
//! unconstructible). The wrapper bypasses ONLY the provider's
//! open-time head validation (itself cycle-checked, the protected
//! destructive path), so the descent under test is the code that
//! meets the cycle. A read budget keeps a regression from hanging
//! the suite: it is a fail-visible backstop, never the termination
//! mechanism.

use std::fs;
use std::path::{Path, PathBuf};

use engine_core::Encoder;

use crate::checkpoint::{CheckpointMetadata, ReclaimedIndexEntry, SkipEntry};
use crate::consequence::ConsequenceId;
use crate::hash::Hash;
use crate::local::{HEAD_DOMAIN, HEAD_FILE, HEAD_VERSION, LocalFileMedium};
use crate::medium::{
    AdmittedAppend, AppendOutcome, CanonicalMedium, ChainSummary, MediumError, Reconciliation,
    StoredObject, SyncTier,
};
use crate::pipeline::{CommitVerifier, PipelineError};
use crate::range_completion::RangeCompletionContext;
use crate::range_installation::{CoordinatedObservation, RangeInstallationLimits};
use crate::reclaim::{BeginAuthority, BeginPublicationOutcome, ReclaimDirective, ReclaimOutcome};
use crate::record::{AuthorityMode, RevisionRecord};
use crate::residency::probe_confirmed;

/// Far above the crafted cycle's handful of reads; a descent without
/// its seen-set hits this instead of hanging the suite.
const READ_BUDGET: usize = 256;

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let seq = crate::test_roots::next_seq();
        let path =
            std::env::temp_dir().join(format!("s7-f30-{label}-{}-{seq}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create test root");
        TestDir(path)
    }

    fn store(&self) -> PathBuf {
        self.0.join("store")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A plain framed content object (the differential corpus's standard
/// payload).
fn plain_object(payload: &[u8]) -> StoredObject {
    let mut enc = Encoder::new();
    enc.write_str("sektor7/save/1");
    enc.write_bytes(payload);
    StoredObject::new(enc.into_bytes()).unwrap()
}

fn write_head(root: &Path, head: Hash) {
    let mut enc = Encoder::new();
    enc.write_str(HEAD_DOMAIN);
    enc.write_u32(HEAD_VERSION);
    enc.write_bytes(head.as_bytes());
    fs::write(root.join(HEAD_FILE), enc.into_bytes()).unwrap();
}

/// Builds the reachable cycle form: founding → base → standing → SK →
/// MK, where MK's checkpoint metadata carries a skip for `standing`
/// targeting `sk` (an already-walked record) and `base` is absent, so
/// the descent must take that skip. Returns the OPEN medium (its
/// cursor never validated the crafted head — the wrapper supplies
/// it), the crafted head, and the store root.
fn cyclic_store() -> (TestDir, LocalFileMedium, Hash) {
    let dir = TestDir::new("store");
    let medium = LocalFileMedium::open(dir.store()).unwrap();
    let object = plain_object(b"f30-descent-cycle");
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "f30-cycle", 0)
        .with_content_refs(vec![object.hash()]);
    let base = RevisionRecord::regular(founding.id(), 0, 1).with_content_refs(vec![object.hash()]);
    let standing = RevisionRecord::regular(base.id(), 1, 2).with_content_refs(vec![object.hash()]);
    let sk = RevisionRecord::regular(standing.id(), 2, 3).with_content_refs(vec![object.hash()]);
    let metadata = CheckpointMetadata::new(
        sk.id(),
        standing.id(),
        // The jump targets SK itself — an already-walked record.
        vec![SkipEntry::new(standing.id(), sk.id())],
        vec![ReclaimedIndexEntry::new(None, base.id(), 1)],
        [7; 32],
        [9; 32],
    );
    let meta_object = StoredObject::new(metadata.canonical_bytes()).unwrap();
    let mk = RevisionRecord::regular(sk.id(), 3, 4).with_content_refs(vec![meta_object.hash()]);
    for object in [&object, &meta_object] {
        fs::write(medium.object_path_pub(&object.hash()), object.bytes()).unwrap();
    }
    for record in [&founding, &base, &standing, &sk, &mk] {
        fs::write(
            medium.object_path_pub(&record.id()),
            record.canonical_bytes(),
        )
        .unwrap();
    }
    // The gap that forces the skip: `standing`'s parent is absent.
    fs::remove_file(medium.object_path_pub(&base.id())).unwrap();
    write_head(&dir.store(), mk.id());
    (dir, medium, mk.id())
}

/// A provider-discipline-absent test medium (the F-14
/// `epoch_audit_media` precedent): `head()` reports the crafted
/// identity WITHOUT the provider's open-time validation walk, and
/// every other operation delegates to the real local medium beneath.
/// The descents under test therefore meet the cycle themselves.
struct UnvalidatedHeadMedium {
    inner: LocalFileMedium,
    head: Hash,
    reads: usize,
}

impl UnvalidatedHeadMedium {
    fn over(inner: LocalFileMedium, head: Hash) -> Self {
        Self {
            inner,
            head,
            reads: 0,
        }
    }

    fn spend_read(&mut self) -> Result<(), MediumError> {
        self.reads += 1;
        if self.reads > READ_BUDGET {
            return Err(MediumError::Chain {
                rule: "test/read-budget-exhausted",
            });
        }
        Ok(())
    }
}

impl CanonicalMedium for UnvalidatedHeadMedium {
    fn head(&mut self) -> Result<Option<Hash>, MediumError> {
        Ok(Some(self.head))
    }

    fn append_admitted(
        &mut self,
        admitted: AdmittedAppend,
        expected_parent: Option<Hash>,
    ) -> Result<AppendOutcome, MediumError> {
        self.inner.append_admitted(admitted, expected_parent)
    }

    fn read_record(&mut self, id: &Hash) -> Result<RevisionRecord, MediumError> {
        self.spend_read()?;
        self.inner.read_record(id)
    }

    fn read_object(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
        self.inner.read_object(hash)
    }

    fn validate(&mut self) -> Result<ChainSummary, MediumError> {
        self.inner.validate()
    }

    fn reconcile_unknown(&mut self, candidate: &Hash) -> Result<Reconciliation, MediumError> {
        self.inner.reconcile_unknown(candidate)
    }

    fn durability_tier(&self) -> SyncTier {
        self.inner.durability_tier()
    }

    fn reclaim(&mut self, directive: &ReclaimDirective) -> Result<ReclaimOutcome, MediumError> {
        self.inner.reclaim(directive)
    }

    fn reclaim_pending(&mut self, directive: &ReclaimDirective) -> Result<bool, MediumError> {
        self.inner.reclaim_pending(directive)
    }

    fn begin_reclamation(
        &mut self,
        audit: &Hash,
        mk: &Hash,
        tick: u64,
    ) -> Result<BeginPublicationOutcome, MediumError> {
        self.inner.begin_reclamation(audit, mk, tick)
    }

    fn verify_begin_authority(
        &mut self,
        audit: &Hash,
        mk: &Hash,
    ) -> Result<BeginAuthority, MediumError> {
        self.inner.verify_begin_authority(audit, mk)
    }

    fn begin_reclamation_v2(
        &mut self,
        mk: &Hash,
        tick: u64,
    ) -> Result<BeginPublicationOutcome, MediumError> {
        self.inner.begin_reclamation_v2(mk, tick)
    }

    fn verify_begin_authority_v2(&mut self, mk: &Hash) -> Result<BeginAuthority, MediumError> {
        self.inner.verify_begin_authority_v2(mk)
    }

    fn observe_range_terminal_under_coordination(
        &mut self,
        expected: &RangeCompletionContext,
        limits: &RangeInstallationLimits,
    ) -> Result<CoordinatedObservation, MediumError> {
        self.inner
            .observe_range_terminal_under_coordination(expected, limits)
    }
}

fn assert_cycle_refusal(result: Result<(), PipelineError>) {
    match result {
        Err(PipelineError::Medium(MediumError::Chain { rule: "cycle" })) => {}
        other => panic!("expected the typed cycle refusal, got {other:?}"),
    }
}

#[test]
fn probe_confirmed_refuses_a_cyclic_descent_typed() {
    let (_dir, medium, head) = cyclic_store();
    let mut medium = UnvalidatedHeadMedium::over(medium, head);
    assert_cycle_refusal(probe_confirmed(&mut medium, ConsequenceId::new(1, 1, 1)).map(|_| ()));
}

#[test]
fn walk_chain_refuses_a_cyclic_descent_typed() {
    let (_dir, mut medium, head) = cyclic_store();
    // The control: the provider's own open-time survivor walk is
    // cycle-checked and refuses the same store — the fixture is
    // genuinely cyclic, and the destructive path was already
    // protected.
    match medium.validate() {
        Err(MediumError::Chain { rule: "cycle" }) => {}
        other => panic!("the survivor walk must refuse the crafted cycle: {other:?}"),
    }
    let medium = UnvalidatedHeadMedium::over(medium, head);
    assert_cycle_refusal(CommitVerifier::open(medium).map(|_| ()));
}
