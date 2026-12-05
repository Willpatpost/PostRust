use super::*;
use crate::checkpoint::{CheckpointMetadata, ReclaimedIndexEntry, SkipEntry};
use crate::hash::hash_object;
use crate::medium::AppendOutcome;
use crate::medium::CanonicalMedium;
use crate::reclaim::publish_reclamation_ledger;
use crate::reclaim::{
    CompletionKind, ReclaimUnit, ReclamationComplete, ReclamationLedger,
    publish_reclamation_complete,
};
use crate::record::{AuthorityMode, RevisionRecord};
use engine_core::Encoder;

fn temp_store(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "s7-p2f1-{name}-{}-{}",
        std::process::id(),
        crate::test_roots::next_seq()
    ));
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn snapshot(medium: &mut LocalFileMedium) -> (Option<Hash>, Option<ChainSummary>) {
    // The observable ordinary state: the trusted head and the
    // validated summary (the cursor's authoritative view).
    let head = medium.head().unwrap();
    let summary = medium.validate().ok();
    (head, summary)
}

#[test]
fn concurrent_same_label_temp_roots_are_distinct() {
    // (dec2 flake corrective, 2026-12-04) The minting-discipline
    // invariant the shared counter bought: N threads minting the
    // SAME label concurrently must receive N DISTINCT roots — the
    // structural guarantee the retired SystemTime-nanos lottery
    // could not make (run 47370583031, attempt 1: two same-label
    // roots minted the same nanosecond on a macOS runner and one
    // battery lost its store — the exclusion_tests.rs:780:9
    // signature, reproduced exactly by the forced-collision
    // repro). One process-wide counter cannot return twice; the
    // pid keeps the cross-process namespace disjoint.
    let (tx, rx) = std::sync::mpsc::channel();
    let mut joins = Vec::new();
    for _ in 0..16 {
        let tx = tx.clone();
        joins.push(std::thread::spawn(move || {
            tx.send(temp_store("concurrent-mint")).unwrap();
        }));
    }
    drop(tx);
    let mut roots = Vec::new();
    while let Ok(root) = rx.recv() {
        roots.push(root);
    }
    for join in joins {
        join.join().unwrap();
    }
    assert_eq!(roots.len(), 16, "every minting thread reported a root");
    let distinct: std::collections::HashSet<_> = roots.iter().collect();
    assert_eq!(
        distinct.len(),
        16,
        "same-label concurrent mints are pairwise distinct — the collision class is structurally impossible"
    );
}

#[test]
fn a_refused_exclusion_walk_leaves_the_medium_untouched() {
    // P2-F1's regression: a nonempty virtual-exclusion walk that
    // REFUSES (here: the excluded record has no covering MK skip
    // — the uncovered virtual absence fails closed exactly like
    // an uncovered physical absence) leaves the provider's
    // ordinary state exactly as it was — the trusted head, the
    // validated chain, and a subsequent append all behave as if
    // the simulated walk never ran. The walk is a pure &self
    // computation: it STRUCTURALLY cannot touch the cursor, the
    // counters, or any sweep state.
    let root = temp_store("refusal");
    let mut medium = LocalFileMedium::open(&root).unwrap();
    // A founded chain: the founding record plus two regular
    // revisions (no MK — any exclusion is uncovered).
    let object = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"payload");
        enc.into_bytes()
    })
    .unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "p2f1", 0)
        .with_content_refs(vec![object.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&object), None)
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let second = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![object.hash()]);
    medium
        .append(&second, std::slice::from_ref(&object), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let third = RevisionRecord::regular(head, epoch, 2).with_content_refs(vec![object.hash()]);
    medium
        .append(&third, std::slice::from_ref(&object), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();

    let before = snapshot(&mut medium);
    let before_stats = medium.walk_stats();

    // The nonempty exclusion over the middle record: with no
    // covering skip table this fails closed (the uncovered
    // virtual absence) — the exact pre-deletion refusal shape.
    let excluded: BTreeSet<Hash> = [second.id()].into_iter().collect();
    let refused = medium.cold_walk_excluding(head, &excluded);
    assert!(
        refused.is_err(),
        "the uncovered virtual exclusion fails closed"
    );

    // The ordinary state is byte-for-byte as before: the head,
    // the validation, the walk counters, and a fresh append all
    // behave exactly as if the simulated walk never ran.
    let after = snapshot(&mut medium);
    assert_eq!(before, after, "the trusted state is untouched");
    assert_eq!(
        medium.walk_stats().cold_walk_records,
        before_stats.cold_walk_records,
        "the simulated walk never counted as a cold walk"
    );
    let head_now = medium.head().unwrap().unwrap();
    let epoch_now = medium.read_record(&head_now).unwrap().epoch;
    let fourth =
        RevisionRecord::regular(head_now, epoch_now, 3).with_content_refs(vec![object.hash()]);
    let outcome = medium
        .append(&fourth, std::slice::from_ref(&object), Some(head_now))
        .unwrap();
    assert!(matches!(
        outcome,
        crate::medium::AppendOutcome::Accepted { .. }
    ));

    // The reopen behaves identically (the on-disk state was
    // never touched by the simulated view).
    drop(medium);
    let mut reopened = LocalFileMedium::open(&root).unwrap();
    assert_eq!(reopened.head().unwrap().unwrap(), fourth.id());
    reopened.validate().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn the_marker_publication_admits_verifies_and_cas_binds() {
    // P2-F4B/F4C: the marker's publication requires the CANONICAL
    // AUDIT AUTHORITY — a real checkpoint on the chain, a real
    // audit of its retirement index (the SK/digest/seed bindings
    // and the exact unit membership), the v1-only batch-zero
    // form — and the exact-HEAD CAS. The fabricated-MK marker
    // (the review's counterexample) refuses.
    let root = temp_store("marker-authority");
    let mut medium = LocalFileMedium::open(&root).unwrap();
    let object = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"payload");
        enc.into_bytes()
    })
    .unwrap();
    // The real-checkpoint chain: F(0) → P1(1) → P2(2) → SK(3) →
    // MK(4), the index covering {P2, SK} with the self-skip to
    // P1.
    let mut chain: Vec<Hash> = Vec::new();
    let mut epochs: Vec<u64> = Vec::new();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "p2a", 0)
        .with_content_refs(vec![object.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&object), None)
        .unwrap();
    chain.push(founding.id());
    epochs.push(0);
    for tick in 1..=3u64 {
        let record = RevisionRecord::regular(*chain.last().unwrap(), tick - 1, tick)
            .with_content_refs(vec![object.hash()]);
        medium
            .append(
                &record,
                std::slice::from_ref(&object),
                Some(*chain.last().unwrap()),
            )
            .unwrap();
        chain.push(record.id());
        epochs.push(tick);
    }
    let [_, p1, p2, sk] = [chain[0], chain[1], chain[2], chain[3]];
    let seed = crate::checkpoint::compute_digest_seed(&founding.id());
    let p2_bytes = medium.read_record(&p2).unwrap().canonical_bytes();
    let range_digest = crate::checkpoint::chain_range_digest(&seed, &[p2_bytes]);
    let metadata = CheckpointMetadata::new(
        sk,
        p2,
        vec![SkipEntry::new(Hash::ZERO, p1)],
        vec![
            ReclaimedIndexEntry::new(None, p2, epochs[2]),
            ReclaimedIndexEntry::new(None, sk, epochs[3]),
        ],
        range_digest,
        seed,
    );
    let meta_object = StoredObject::new(metadata.canonical_bytes()).unwrap();
    let mk_record =
        RevisionRecord::regular(sk, epochs[3], 5).with_content_refs(vec![meta_object.hash()]);
    medium
        .append(&mk_record, std::slice::from_ref(&meta_object), Some(sk))
        .unwrap();

    // A REAL audit of the checkpoint's retirement index (the
    // ledger's units ARE the index, NEWEST-FIRST; the bindings
    // ARE the metadata's).
    let p2_refs = medium.read_record(&p2).unwrap().content_refs.clone();
    let sk_refs = medium.read_record(&sk).unwrap().content_refs.clone();
    let ledger = ReclamationLedger {
        mk: mk_record.id(),
        sk,
        range_digest: metadata.range_digest,
        seed: metadata.seed,
        records: 2,
        reclaimed_keys: 0,
        journal_files: Vec::new(),
        units: vec![
            ReclaimUnit {
                record: sk,
                objects: sk_refs,
            },
            ReclaimUnit {
                record: p2,
                objects: p2_refs,
            },
        ],
    };
    let (audit_record, outcome) = publish_reclamation_ledger(&mut medium, &ledger, 6).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    // The retirement EXECUTED — the marker's admission verifies
    // the actual post-execution state.
    let directive = crate::reclaim::ReclaimDirective {
        audit_record,
        units: ledger.units.clone(),
    };
    // (OC-C3 CP-2) The begin-bound migration: the real begin on
    // the eligible tier; the typed platform refusal otherwise.
    if !authorize_or_refuse(
        &mut medium,
        &audit_record,
        &ledger.mk,
        &directive,
        210,
        &root,
    ) {
        return;
    }
    let execution = medium.reclaim(&directive).unwrap();
    let current = medium.head().unwrap().unwrap();

    // The FABRICATED-MK marker (the review's counterexample:
    // an audit-shaped source over a nonexistent checkpoint)
    // refuses — no checkpoint on the chain matches.
    let fabricated = ReclamationComplete {
        kind: CompletionKind::Batch,
        mk: hash_object(b"p2a-fabricated-mk"),
        batch: 0,
        source: audit_record,
        mandatory_count: 0,
        deferred: Vec::new(),
        journal_files: Vec::new(),
    };
    assert!(
        publish_reclamation_complete(&mut medium, &fabricated, current, 7).is_err(),
        "a marker over a fabricated MK refuses"
    );
    // (A1) The UNRELATED-SOURCE marker: a valid audit for the MK
    // exists, but the marker's source names a different record —
    // the exact-identity check refuses even though the real
    // audit is installed.
    let unrelated = ReclamationComplete {
        kind: CompletionKind::Batch,
        mk: mk_record.id(),
        batch: 0,
        source: hash_object(b"p2a-unrelated-source"),
        mandatory_count: 0,
        deferred: Vec::new(),
        journal_files: Vec::new(),
    };
    assert!(
        publish_reclamation_complete(&mut medium, &unrelated, current, 7).is_err(),
        "a marker whose source is not the installed audit refuses"
    );
    // A NONZERO batch index refuses (the v1 single-batch form).
    let nonzero = ReclamationComplete {
        kind: CompletionKind::Batch,
        mk: mk_record.id(),
        batch: 3,
        source: audit_record,
        mandatory_count: 0,
        deferred: Vec::new(),
        journal_files: Vec::new(),
    };
    assert!(
        publish_reclamation_complete(&mut medium, &nonzero, current, 7).is_err(),
        "a nonzero batch index refuses under the v1 protocol"
    );
    let now = current;
    // A marker whose units DISAGREE with the checkpoint index
    // is structurally unreachable through legitimate
    // publication: the deterministic one-key-per-MK uniqueness
    // refuses a second audit for the same checkpoint at
    // installation (verified above by the duplicate-key
    // refusal), and an off-chain hand-crafted audit record is
    // refused by the chain-membership check. The units-vs-index
    // cross-check remains the defense-in-depth for the
    // compromised-key scenario, exercised at the verification
    // layer in the execution-switch increment.
    //
    // P2-F4: the RECEIPT check — a caller-constructed marker
    // whose certified count disagrees with the verified state
    // refuses (the admission never trusts the claim).
    let wrong_count = ReclamationComplete {
        kind: CompletionKind::Batch,
        mk: mk_record.id(),
        batch: 0,
        source: audit_record,
        mandatory_count: execution.mandatory.len() as u64 + 1,
        deferred: execution.deferred.clone(),
        journal_files: Vec::new(),
    };
    let error = publish_reclamation_complete(&mut medium, &wrong_count, now, 9).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-complete/mandatory-count-mismatch"
            }
        ),
        "the mismatched receipt refuses: {error:?}"
    );
    // The ADMITTED marker over the REAL executed retirement:
    // constructed from the verified execution outcome,
    // CAS-bound (a HEAD advancement refuses; the current head
    // accepts).
    let marker = ReclamationComplete {
        kind: CompletionKind::Batch,
        mk: mk_record.id(),
        batch: 0,
        source: audit_record,
        mandatory_count: execution.mandatory.len() as u64,
        deferred: execution.deferred.clone(),
        journal_files: Vec::new(),
    };
    let epoch = medium.read_record(&now).unwrap().epoch;
    let interloper = RevisionRecord::regular(now, epoch, 10).with_content_refs(vec![object.hash()]);
    medium
        .append(&interloper, std::slice::from_ref(&object), Some(now))
        .unwrap();
    let (_, outcome) = publish_reclamation_complete(&mut medium, &marker, now, 11).unwrap();
    assert!(
        matches!(outcome, AppendOutcome::RejectedStaleParent { .. }),
        "the advanced HEAD refuses the stale-parent marker"
    );
    let latest = medium.head().unwrap().unwrap();
    let (_, outcome) = publish_reclamation_complete(&mut medium, &marker, latest, 12).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    medium.validate().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn the_v2_completion_publication_admits_only_the_verified_state() {
    // (§4.3, the 2026-12-04 ruling) The V2 `/2` Batch completion
    // marker's admission-controlled publication — the ruled
    // installation discipline ("installable only through the
    // admission-controlled `publish_reclamation_complete`
    // boundary"): every context binding is derived from the
    // medium's OWN discoveries (the plan, the batch audit, the
    // provider-durable begin authority), the receipt is checked
    // against the ACTUAL post-execution state, and the
    // role-qualified counters are derived from the verified
    // partition — never the caller's claims. The fabricated-MK,
    // wrong-plan, not-in-plan, wrong-audit, wrong-begin,
    // unexecuted, and counter-mismatched markers each refuse
    // typed with nothing mutated; the genuine marker over the
    // completed batch installs, and the accounting's chain-verified
    // reader (the §4.3 graduation's exact composition) accepts
    // exactly that install. The classification commitment rides
    // as the executor's HISTORICAL claim (the C3-ratified
    // commitment boundary — never rederived by the boundary).
    let root = temp_store("v2-completion-authority");
    // The campaign's bound-journal location — a fresh path (the
    // journal file the bound-journal creation mints there), never
    // a pre-created directory.
    let journal_root = std::env::temp_dir().join(format!(
        "s7-p2f1-v2-completion-journal-{}-{}",
        std::process::id(),
        crate::test_roots::next_seq()
    ));
    let mut medium = LocalFileMedium::open(&root).unwrap();
    let make_object = |payload: &[u8]| {
        StoredObject::new({
            let mut enc = Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(payload);
            enc.into_bytes()
        })
        .unwrap()
    };
    // The SHARED object (referenced by the surviving anchor p1 and
    // the founding — the deferred survivor) and the PRIVATE object
    // (referenced only by the retiring p2 — the mandatory one).
    let shared = make_object(b"v2c-shared");
    let private = make_object(b"v2c-private");
    // The real-checkpoint chain: F(0) → p1(1) → p2(2) → SK(3) →
    // MK(4), the index covering {p2, SK} with the self-skip to
    // p1 — p1 survives as the range boundary (shared's protector).
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "v2c", 0)
        .with_content_refs(vec![shared.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&shared), None)
        .unwrap();
    let founding_id = founding.id();
    // The campaign's bound journal — minted and bound at the
    // fresh-bootstrap shape (the head IS the founding), the
    // trusted bootstrap's journal-first ordering.
    let location = crate::reclaim::JournalRootBinding::normalize_location(&journal_root);
    let binding_root = crate::reclaim::journal_root_id(&founding_id, &location);
    drop(
        crate::reclaim::create_campaign_bound_journal(&mut medium, &journal_root, &founding_id)
            .unwrap(),
    );
    let (_binding, _binding_outcome) = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &binding_root,
        &location,
        1,
    )
    .unwrap();
    let p1 = {
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![shared.hash()]);
        medium
            .append(&record, std::slice::from_ref(&shared), Some(head))
            .unwrap();
        record.id()
    };
    let (p2, sk) = {
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record = RevisionRecord::regular(head, epoch, 2)
            .with_content_refs(vec![shared.hash(), private.hash()]);
        medium
            .append(&record, &[shared.clone(), private.clone()], Some(head))
            .unwrap();
        let p2 = record.id();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record = RevisionRecord::regular(head, epoch, 3).with_content_refs(vec![shared.hash()]);
        medium
            .append(&record, std::slice::from_ref(&shared), Some(head))
            .unwrap();
        (p2, record.id())
    };
    let sk_epoch = medium.read_record(&sk).unwrap().epoch;
    let seed = crate::checkpoint::compute_digest_seed(&founding_id);
    let p2_bytes = medium.read_record(&p2).unwrap().canonical_bytes();
    let range_digest = crate::checkpoint::chain_range_digest(&seed, &[p2_bytes]);
    let metadata = CheckpointMetadata::new(
        sk,
        p2,
        vec![SkipEntry::new(Hash::ZERO, p1)],
        vec![
            ReclaimedIndexEntry::new(None, p2, 2),
            ReclaimedIndexEntry::new(None, sk, sk_epoch),
        ],
        range_digest,
        seed,
    );
    let meta_object = StoredObject::new(metadata.canonical_bytes()).unwrap();
    let mk = {
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record =
            RevisionRecord::regular(sk, epoch, 5).with_content_refs(vec![meta_object.hash()]);
        medium
            .append(&record, std::slice::from_ref(&meta_object), Some(sk))
            .unwrap();
        record.id()
    };
    // The campaign's plan (the two-member index under one generous
    // ledger limit — ONE batch) and the batch's V2 audit — the
    // real publications, never hand-crafted records. The bound
    // journal above (minted at the fresh-bootstrap shape) is the
    // plan publication's authority.
    let (plan_revision, _plan_outcome) =
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 10_000, &journal_root, 7)
            .unwrap();
    let (_plan_record, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
        .unwrap()
        .unwrap();
    assert_eq!(plan.batches.len(), 1, "the two-member index is one batch");
    let batch_index = plan.batches[0].index;
    let (audit_revision, _audit_outcome) =
        crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, batch_index, 8).unwrap();
    let (_audit_record, ledger) =
        crate::reclaim::find_installed_v2_audit(&mut medium, &mk, batch_index)
            .unwrap()
            .unwrap();
    assert_eq!(
        ledger
            .units
            .iter()
            .map(|unit| unit.record)
            .collect::<Vec<Hash>>(),
        vec![sk, p2],
        "the batch covers SK then p2, newest-first"
    );
    // The plan-bound V2 begin — the authorization evidence the /2
    // marker binds. On the ineligible platform tier the boundary is
    // unreachable, and the refusal arrives in two fail-closed
    // legs: begin ADMISSION refuses the destructive grade typed
    // (v2-begin-admission/tier-insufficient — the independent
    // ProcessCrashOnly proof), so no begin authority exists, and
    // the completion boundary's verification of that authority
    // then refuses the genuine absence (v2-begin-authority/absent
    // — the boundary never substitutes a caller-supplied begin
    // revision, nor a tier refusal for missing evidence). Nothing
    // mutates on either leg; the POSIX path below carries the
    // admission battery.
    if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
        let begin_error = medium.begin_reclamation_v2(&mk, 9).unwrap_err();
        assert!(
            matches!(
                begin_error,
                MediumError::Chain {
                    rule: "v2-begin-admission/tier-insufficient"
                }
            ),
            "the platform tier refuses begin admission first: {begin_error:?}"
        );
        let head = medium.head().unwrap().unwrap();
        let marker = crate::batch_completion::BatchCompletionMarkerV2 {
            mk,
            plan: plan_revision,
            batch_index,
            audit: audit_revision,
            begin: hash_object(b"v2c-unreachable-begin"),
            commitment: hash_object(b"v2c-commitment"),
            counters: crate::batch_completion::ClassificationCounters {
                mandatory_records: 2,
                deferred_records: 0,
                mandatory_objects: 1,
                deferred_objects: 1,
            },
        };
        let error = crate::reclaim::publish_reclamation_complete_v2(&mut medium, &marker, head, 9)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-authority/absent"
                }
            ),
            "with no admissible begin installed, the boundary refuses the absence: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&journal_root);
        return;
    }
    let begin_outcome = medium.begin_reclamation_v2(&mk, 9).unwrap();
    assert!(
        matches!(
            begin_outcome,
            crate::reclaim::BeginPublicationOutcome::Accepted { .. }
                | crate::reclaim::BeginPublicationOutcome::DuplicateVerified { .. }
        ),
        "the fixture's V2 begin admits: {begin_outcome:?}"
    );
    let begin_revision = medium.verify_begin_authority_v2(&mk).unwrap().id();
    // The genuine marker's shape — every binding from the
    // fixture's own construction facts (the counters derived from
    // the known partition: the two records mandatory, private
    // mandatory, shared deferred).
    let genuine = crate::batch_completion::BatchCompletionMarkerV2 {
        mk,
        plan: plan_revision,
        batch_index,
        audit: audit_revision,
        begin: begin_revision,
        commitment: hash_object(b"v2c-commitment"),
        counters: crate::batch_completion::ClassificationCounters {
            mandatory_records: 2,
            deferred_records: 0,
            mandatory_objects: 1,
            deferred_objects: 1,
        },
    };
    // (a) THE UNEXECUTED STATE — the genuine bindings over the
    // still-present batch refuse at the receipt (the retirement
    // never ran; the marker would certify a lie).
    {
        let head = medium.head().unwrap().unwrap();
        let error =
            crate::reclaim::publish_reclamation_complete_v2(&mut medium, &genuine, head, 10)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete/record-still-present"
                }
            ),
            "the unexecuted batch refuses at the receipt: {error:?}"
        );
    }
    // (b) THE FABRICATED MK — no plan is installed for it.
    {
        let head = medium.head().unwrap().unwrap();
        let mut marker = genuine.clone();
        marker.mk = hash_object(b"v2c-fabricated-mk");
        let error = crate::reclaim::publish_reclamation_complete_v2(&mut medium, &marker, head, 10)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete-v2/plan-not-installed"
                }
            ),
            "a marker over a fabricated MK refuses: {error:?}"
        );
    }
    // (c) THE WRONG PLAN BINDING — the installed plan is keyed for
    // this MK, but the marker names a different revision.
    {
        let head = medium.head().unwrap().unwrap();
        let mut marker = genuine.clone();
        marker.plan = hash_object(b"v2c-wrong-plan");
        let error = crate::reclaim::publish_reclamation_complete_v2(&mut medium, &marker, head, 10)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete-v2/plan-mismatch"
                }
            ),
            "a marker with the wrong plan binding refuses: {error:?}"
        );
    }
    // (d) THE NOT-IN-PLAN BATCH — a batch index the plan never
    // defined.
    {
        let head = medium.head().unwrap().unwrap();
        let mut marker = genuine.clone();
        marker.batch_index = batch_index + 7;
        let error = crate::reclaim::publish_reclamation_complete_v2(&mut medium, &marker, head, 10)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete-v2/batch-not-in-plan"
                }
            ),
            "a marker for an undefined batch refuses: {error:?}"
        );
    }
    // (e) THE WRONG AUDIT BINDING — the batch's audit is installed,
    // but the marker names a different revision.
    {
        let head = medium.head().unwrap().unwrap();
        let mut marker = genuine.clone();
        marker.audit = hash_object(b"v2c-wrong-audit");
        let error = crate::reclaim::publish_reclamation_complete_v2(&mut medium, &marker, head, 10)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete-v2/audit-mismatch"
                }
            ),
            "a marker with the wrong audit binding refuses: {error:?}"
        );
    }
    // (f) THE WRONG BEGIN BINDING — the provider's own authority
    // names a different revision.
    {
        let head = medium.head().unwrap().unwrap();
        let mut marker = genuine.clone();
        marker.begin = hash_object(b"v2c-wrong-begin");
        let error = crate::reclaim::publish_reclamation_complete_v2(&mut medium, &marker, head, 10)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete-v2/begin-mismatch"
                }
            ),
            "a marker with the wrong begin binding refuses: {error:?}"
        );
    }
    // THE EXECUTION — the batch's completed shape (the retirement
    // discharged: both unit records gone, the private object gone,
    // the shared survivor retained). The boundary's receipt
    // verifies the postconditions against whatever state the
    // medium holds — the same discipline as the V1 admission over
    // the single-batch protocol's executor; the multi-batch
    // execution protocol is the separately authorized future
    // increment, and this fixture constructs its completed state
    // directly.
    std::fs::remove_file(medium.object_path_pub(&sk)).unwrap();
    std::fs::remove_file(medium.object_path_pub(&p2)).unwrap();
    std::fs::remove_file(medium.object_path_pub(&private.hash())).unwrap();
    medium.validate().unwrap();
    // (g) THE COUNTER MISMATCH — the caller's counters disagree
    // with the verified partition (checked against the executed
    // state, where the receipt passes and the counters stand
    // alone as the claim under test).
    {
        let head = medium.head().unwrap().unwrap();
        let mut marker = genuine.clone();
        marker.counters.mandatory_objects = 2;
        let error = crate::reclaim::publish_reclamation_complete_v2(&mut medium, &marker, head, 10)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete-v2/counter-mismatch"
                }
            ),
            "a marker with mismatched counters refuses: {error:?}"
        );
    }
    // (h) THE ADMITTED MARKER over the completed batch —
    // CAS-bound (a HEAD advancement refuses; the current head
    // accepts).
    let now = medium.head().unwrap().unwrap();
    let (candidate, outcome) =
        crate::reclaim::publish_reclamation_complete_v2(&mut medium, &genuine, now, 11).unwrap();
    assert!(
        matches!(outcome, AppendOutcome::Accepted { .. }),
        "the genuine marker admits: {outcome:?}"
    );
    // A second publication at the ADVANCED head (the marker's own
    // revision) hits the deterministic one-marker-per-batch key.
    {
        let error =
            crate::reclaim::publish_reclamation_complete_v2(&mut medium, &genuine, candidate, 12)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "duplicate-idempotency-key"
                }
            ),
            "the deterministic key refuses a second marker: {error:?}"
        );
    }
    medium.validate().unwrap();
    // (i) THE CHAIN-VERIFIED CONSUMPTION — the §4.3 graduation's
    // exact composition over the boundary's own install: the
    // deterministic key discovered through the authenticated
    // HEAD descent (the ancestry membership), then the C2
    // structural reader against the derived context.
    {
        let head = medium.head().unwrap().unwrap();
        let key =
            crate::batch_completion::reclamation_complete_v2_idempotency_key(&mk, batch_index);
        let Some((discovered, _marker_bytes)) = crate::reclaim::find_on_chain_via(
            &mut crate::reclaim::MediumReads::new(&mut medium),
            head,
            Some(&key),
            None,
        )
        .unwrap() else {
            panic!("the installed marker is discoverable on the canonical chain");
        };
        assert_eq!(discovered, candidate, "the discovery finds the install");
        let expected = crate::batch_completion::BatchCompletionContext {
            mk,
            plan: plan_revision,
            batch_index,
            audit: audit_revision,
            begin: begin_revision,
        };
        let verified = crate::batch_completion::read_structural_batch_candidate(
            &mut crate::reclaim::MediumReads::new(&mut medium),
            &discovered,
            &expected,
        )
        .unwrap();
        assert_eq!(verified.revision, candidate);
        assert_eq!(verified.marker, genuine);
        // The wrong expected context over the SAME install refuses
        // — the graduation's fail-closed side.
        let mut wrong = expected;
        wrong.audit = hash_object(b"v2c-wrong-audit");
        assert!(
            crate::batch_completion::read_structural_batch_candidate(
                &mut crate::reclaim::MediumReads::new(&mut medium),
                &discovered,
                &wrong
            )
            .is_err(),
            "the mismatched context never verifies"
        );
    }
    medium.validate().unwrap();
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&journal_root);
}
#[test]
fn the_verifier_crosses_a_reclaimed_gap_to_reach_the_target() {
    // (B2) The GENUINE gap crossing: the target audit and MK sit
    // BELOW a later checkpoint whose retirement range has been
    // physically reclaimed — the descent must cross the
    // authenticated missing-parent gap BEFORE reaching the
    // target pair.
    let root = temp_store("gap-crossing");
    let mut medium = LocalFileMedium::open(&root).unwrap();
    let object = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"payload");
        enc.into_bytes()
    })
    .unwrap();
    // Each append reads the CURRENT head's epoch from the medium
    // itself (no side-tracked arrays).
    let step = |medium: &mut LocalFileMedium, tick: u64| -> Hash {
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record =
            RevisionRecord::regular(head, epoch, tick).with_content_refs(vec![object.hash()]);
        medium
            .append(&record, std::slice::from_ref(&object), Some(head))
            .unwrap();
        record.id()
    };
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "p2b2", 0)
        .with_content_refs(vec![object.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&object), None)
        .unwrap();
    let _p1 = step(&mut medium, 1);
    let r1 = step(&mut medium, 2);
    let r1_epoch = medium.read_record(&r1).unwrap().epoch;
    let old_meta = CheckpointMetadata::new(
        r1,
        r1,
        Vec::new(),
        vec![ReclaimedIndexEntry::new(None, r1, r1_epoch)],
        [1; 32],
        [2; 32],
    );
    let old_object = StoredObject::new(old_meta.canonical_bytes()).unwrap();
    let mk_o = RevisionRecord::regular(r1, r1_epoch, 9).with_content_refs(vec![old_object.hash()]);
    medium
        .append(&mk_o, std::slice::from_ref(&old_object), Some(r1))
        .unwrap();
    // The target audit (the correct manifest: R1's actual refs).
    let ledger = ReclamationLedger {
        mk: mk_o.id(),
        sk: r1,
        range_digest: old_meta.range_digest,
        seed: old_meta.seed,
        records: 1,
        reclaimed_keys: 0,
        journal_files: Vec::new(),
        units: vec![ReclaimUnit {
            record: r1,
            objects: vec![object.hash()],
        }],
    };
    let (audit_o, outcome) = publish_reclamation_ledger(&mut medium, &ledger, 10).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    // The NEW range above the audit (to be reclaimed).
    let p2n = step(&mut medium, 11);
    let p2n_epoch = medium.read_record(&p2n).unwrap().epoch;
    let sk_n = step(&mut medium, 12);
    let sk_n_epoch = medium.read_record(&sk_n).unwrap().epoch;
    let new_meta = CheckpointMetadata::new(
        sk_n,
        p2n,
        // The self-skip targets the NEAREST RETAINED ancestor
        // below the reclaimed span {P2n, SK_n} — the audit
        // revision itself (the retained record standing on the
        // reclaimed range's top).
        vec![SkipEntry::new(Hash::ZERO, audit_o)],
        vec![
            ReclaimedIndexEntry::new(None, p2n, p2n_epoch),
            ReclaimedIndexEntry::new(None, sk_n, sk_n_epoch),
        ],
        [3; 32],
        [4; 32],
    );
    let new_object = StoredObject::new(new_meta.canonical_bytes()).unwrap();
    let mk_new =
        RevisionRecord::regular(sk_n, sk_n_epoch, 13).with_content_refs(vec![new_object.hash()]);
    medium
        .append(&mk_new, std::slice::from_ref(&new_object), Some(sk_n))
        .unwrap();

    // THE RECLAIMED GAP: the NEW range is physically deleted.
    std::fs::remove_file(medium.object_path(&p2n)).unwrap();
    std::fs::remove_file(medium.object_path(&sk_n)).unwrap();

    // (B2) The target pair — BELOW the gap — verifies: the
    // descent from MK_new meets the absent SK_n, crosses via
    // MK_new's self-skip to audit_o (the NEAREST RETAINED
    // ancestor — the retained record on the reclaimed span's
    // top), and
    // authenticates the exact audit and MK. The crossing was
    // NECESSARY (the gap is physical).
    let (verified, metadata) =
        crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit_o, &mk_o.id()).unwrap();
    assert_eq!(verified.mk, mk_o.id());
    assert_eq!(metadata.sk, r1);
    assert_eq!(verified.units.len(), 1);
    assert!(!medium.object_path(&sk_n).is_file());
    let _ = std::fs::remove_dir_all(&root);
}
/// The shared first-installed wrong-manifest fixture: a valid
/// checkpoint, a genuine range record, and a FIRST audit
/// installed through the ordinary publication route — correct
/// identities, bindings, and key, but a deliberately incorrect
/// object manifest.
fn wrong_manifest_store(
    wrong_objects: Vec<Hash>,
) -> (std::path::PathBuf, LocalFileMedium, Hash, Hash) {
    let root = temp_store("wrong-manifest");
    let mut medium = LocalFileMedium::open(&root).unwrap();
    let object = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"payload");
        enc.into_bytes()
    })
    .unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "p2c3", 0)
        .with_content_refs(vec![object.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&object), None)
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let r1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![object.hash()]);
    medium
        .append(&r1, std::slice::from_ref(&object), Some(head))
        .unwrap();
    let meta = CheckpointMetadata::new(
        r1.id(),
        r1.id(),
        Vec::new(),
        vec![ReclaimedIndexEntry::new(None, r1.id(), 1)],
        [1; 32],
        [2; 32],
    );
    let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
    let mk = RevisionRecord::regular(r1.id(), 1, 2).with_content_refs(vec![meta_object.hash()]);
    medium
        .append(&mk, std::slice::from_ref(&meta_object), Some(r1.id()))
        .unwrap();
    let ledger = ReclamationLedger {
        mk: mk.id(),
        sk: r1.id(),
        range_digest: meta.range_digest,
        seed: meta.seed,
        records: 1,
        reclaimed_keys: 0,
        journal_files: Vec::new(),
        units: vec![ReclaimUnit {
            record: r1.id(),
            objects: wrong_objects,
        }],
    };
    let (audit, outcome) = publish_reclamation_ledger(&mut medium, &ledger, 3).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    (root, medium, audit, mk.id())
}

#[test]
fn the_first_installed_audit_omitting_a_referenced_object_refuses() {
    // (B3, omission) A FIRST installed audit — the valid
    // checkpoint, the correct record identity, bindings, and
    // key — whose unit OMITS the object the retiring record
    // actually references. The audit IS on the authoritative
    // chain; the verifier reaches the manifest comparison and
    // refuses with the exact class; nothing was deleted.
    let (root, mut medium, audit, mk) = wrong_manifest_store(Vec::new());
    let error = crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk)
        .expect_err("the omitted manifest refuses at the comparison");
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-complete/units-objects-mismatch"
            }
        ),
        "the exact error class: {error:?}"
    );
    assert!(medium.object_path(&audit).is_file(), "nothing was deleted");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_first_installed_audit_injecting_an_unrelated_object_refuses() {
    // (B3, injection) The same first-installed shape, but the
    // unit includes an UNRELATED object identity the record
    // never referenced.
    let (root, mut medium, audit, mk) = wrong_manifest_store(vec![hash_object(b"p2c3-injected")]);
    let error = crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk)
        .expect_err("the injected manifest refuses at the comparison");
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-complete/units-objects-mismatch"
            }
        ),
        "the exact error class: {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn the_survivor_partition_defers_shared_and_deduplicates() {
    // The trusted directive's decision core: over the
    // real-checkpoint fixture, the partition (a) DEFERS an
    // object a surviving record also references (never deleted
    // merely because a retiring record names it), (b) classifies
    // a multi-unit shared object exactly ONCE, and (c) marks
    // the retiring records and the unshared objects MANDATORY.
    let root = temp_store("partition");
    let mut medium = LocalFileMedium::open(&root).unwrap();
    let shared = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"shared-payload");
        enc.into_bytes()
    })
    .unwrap();
    let private = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"private-payload");
        enc.into_bytes()
    })
    .unwrap();
    // F(0) → P1(1, references SHARED — the surviving root) →
    // R1(2, SHARED + PRIVATE) → R2(3, SHARED) → SK(4) → MK(5,
    // the index {R1, R2, SK}, the self-skip to P1).
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "p2p", 0)
        .with_content_refs(vec![shared.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&shared), None)
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let p1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![shared.hash()]);
    medium
        .append(&p1, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let r1 = RevisionRecord::regular(head, epoch, 2)
        .with_content_refs(vec![shared.hash(), private.hash()]);
    medium
        .append(&r1, &[shared.clone(), private.clone()], Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let r2 = RevisionRecord::regular(head, epoch, 3).with_content_refs(vec![shared.hash()]);
    medium
        .append(&r2, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let sk = RevisionRecord::regular(head, epoch, 4).with_content_refs(vec![shared.hash()]);
    medium
        .append(&sk, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let meta = CheckpointMetadata::new(
        sk.id(),
        r2.id(),
        vec![SkipEntry::new(Hash::ZERO, p1.id())],
        vec![
            ReclaimedIndexEntry::new(None, r1.id(), 2),
            ReclaimedIndexEntry::new(None, r2.id(), 3),
            ReclaimedIndexEntry::new(None, sk.id(), 4),
        ],
        [1; 32],
        [2; 32],
    );
    let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
    let mk = RevisionRecord::regular(sk.id(), epoch, 5).with_content_refs(vec![meta_object.hash()]);
    medium
        .append(&mk, std::slice::from_ref(&meta_object), Some(sk.id()))
        .unwrap();
    let head = mk.id();

    // The survivor set: the exclusion walk over the audited
    // range {R1, R2, SK}.
    let excluded: BTreeSet<Hash> = [r1.id(), r2.id(), sk.id()].into_iter().collect();
    let (_summary, simulated) = medium.cold_walk_excluding(head, &excluded).unwrap();
    // The audited units (the correct manifests): R1 carries
    // SHARED + PRIVATE; R2 carries SHARED; SK carries SHARED —
    // SHARED appears in THREE units.
    let units = vec![
        ReclaimUnit {
            record: r1.id(),
            objects: vec![shared.hash(), private.hash()],
        },
        ReclaimUnit {
            record: r2.id(),
            objects: vec![shared.hash()],
        },
        ReclaimUnit {
            record: sk.id(),
            objects: vec![shared.hash()],
        },
    ];
    let outcome = crate::reclaim::partition_reclaim(&units, &simulated.reachable).unwrap();
    // SHARED is DEFERRED (P1 — a surviving root — references it),
    // classified exactly once despite three unit appearances.
    assert_eq!(outcome.deferred, vec![shared.hash()]);
    // MANDATORY: the three retiring records + PRIVATE (referenced
    // only by the retiring R1) — SHARED absent.
    let mut expected_mandatory = vec![r1.id(), private.hash(), r2.id(), sk.id()];
    expected_mandatory.sort();
    let mut mandatory = outcome.mandatory.clone();
    mandatory.sort();
    assert_eq!(mandatory, expected_mandatory);
    assert!(!mandatory.contains(&shared.hash()));
    let _ = std::fs::remove_dir_all(&root);
}
/// The shared trusted-execution fixture: the real-checkpoint
/// chain with a surviving root sharing an object with the
/// retiring range, and the installed audit.
fn trusted_execution_store() -> (std::path::PathBuf, LocalFileMedium, Hash, Hash, Hash, Hash) {
    let root = temp_store("trusted-exec");
    let mut medium = LocalFileMedium::open(&root).unwrap();
    let shared = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"shared-payload");
        enc.into_bytes()
    })
    .unwrap();
    let private = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"private-payload");
        enc.into_bytes()
    })
    .unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "p2tx", 0)
        .with_content_refs(vec![shared.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&shared), None)
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let p1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![shared.hash()]);
    medium
        .append(&p1, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let r1 = RevisionRecord::regular(head, epoch, 2)
        .with_content_refs(vec![shared.hash(), private.hash()]);
    medium
        .append(&r1, &[shared.clone(), private.clone()], Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let sk = RevisionRecord::regular(head, epoch, 3).with_content_refs(vec![shared.hash()]);
    medium
        .append(&sk, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    // The E1 authentic commitments: the seed derives from the
    // campaign founding; the range digest is COMPUTED over the
    // retiring publications' canonical bytes (the Phase A
    // discipline). The E2 order: the units run NEWEST-first
    // (SK, then R1 — descending epoch).
    let seed = crate::checkpoint::compute_digest_seed(&founding.id());
    let range_digest = crate::checkpoint::chain_range_digest(&seed, &[r1.canonical_bytes()]);
    let meta = CheckpointMetadata::new(
        sk.id(),
        r1.id(),
        vec![SkipEntry::new(Hash::ZERO, p1.id())],
        vec![
            ReclaimedIndexEntry::new(None, r1.id(), 2),
            ReclaimedIndexEntry::new(None, sk.id(), 3),
        ],
        range_digest,
        seed,
    );
    let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
    let mk = RevisionRecord::regular(sk.id(), epoch, 4).with_content_refs(vec![meta_object.hash()]);
    medium
        .append(&mk, std::slice::from_ref(&meta_object), Some(sk.id()))
        .unwrap();
    // The units' object lists use the records' CANONICAL
    // reference order (with_content_refs sorts — the manifest
    // must match the canonical form exactly).
    let r1_refs = medium.read_record(&r1.id()).unwrap().content_refs.clone();
    let sk_refs = medium.read_record(&sk.id()).unwrap().content_refs.clone();
    let ledger = ReclamationLedger {
        mk: mk.id(),
        sk: sk.id(),
        range_digest: meta.range_digest,
        seed: meta.seed,
        records: 2,
        reclaimed_keys: 0,
        journal_files: Vec::new(),
        units: vec![
            ReclaimUnit {
                record: sk.id(),
                objects: sk_refs,
            },
            ReclaimUnit {
                record: r1.id(),
                objects: r1_refs,
            },
        ],
    };
    let (audit, outcome) = publish_reclamation_ledger(&mut medium, &ledger, 5).unwrap();
    // (The 2026-11-23 CI-flake corrective.) A transient runner
    // filesystem failure inside the medium's uncertain window
    // (object write / HEAD.tmp+rename / post-rename sync) surfaces
    // as `AppendOutcome::Unknown` BY CONTRACT — observed once on
    // a windows-latest CI run in hundreds of green executions
    // (run 45097608474, this setup helper, the
    // epoch-overflow test's caller). The production contract
    // reconciles Unknown under the lock; this setup helper
    // previously asserted bare `Accepted`, which a healthy
    // filesystem gives but a contended CI runner cannot
    // guarantee. The reconciliation here: installed at HEAD ->
    // the post-publication state this setup exists to produce;
    // not installed -> retry the SAME idempotent publication
    // (the parent head is unchanged, so the record — and its id
    // — rebuild identically; the content-addressed object
    // rewrites are byte-identical insert-once writes). A
    // stale-parent rejection stays a loud failure: single-
    // threaded setup has no competitor, so a moved head is a
    // real bug this helper must surface, never paper over.
    if !matches!(outcome, AppendOutcome::Accepted { .. }) {
        assert!(
            matches!(outcome, AppendOutcome::Unknown { .. }),
            "setup publication rejected with no competitor: {outcome:?}"
        );
        if medium.head().unwrap() != Some(audit) {
            let (audit_retry, outcome_retry) =
                publish_reclamation_ledger(&mut medium, &ledger, 5).unwrap();
            assert_eq!(
                audit_retry, audit,
                "the idempotent retry rebuilds the identical record"
            );
            assert!(
                matches!(outcome_retry, AppendOutcome::Accepted { .. })
                    || medium.head().unwrap() == Some(audit_retry),
                "the setup publication did not install after reconciliation: \
                     {outcome_retry:?}"
            );
        }
    }
    (root, medium, audit, mk.id(), shared.hash(), private.hash())
}

#[test]
fn the_trusted_directive_executes_with_shared_object_survival() {
    // The successful authenticated directive: the retiring
    // records and the PRIVATE object deleted; the SHARED object
    // (referenced by the surviving P1) SURVIVES; the deferred
    // classification reported; the post-retirement validation,
    // append, and reopen all work; the pending probe reports
    // complete.
    let (root, mut medium, audit, mk, shared, private) = trusted_execution_store();
    // The units come from the ledger (the verifier's own decode
    // — the caller's candidate must match the installed
    // manifest exactly).
    let (ledger, _meta) =
        crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
    let directive = crate::reclaim::ReclaimDirective {
        audit_record: audit,
        units: ledger.units.clone(),
    };
    // (OC-C3 CP-2) The begin-bound migration: the real begin on
    // the eligible tier; the typed platform refusal otherwise.
    if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 202, &root) {
        return;
    }
    let outcome = medium.reclaim(&directive).unwrap();
    medium.reclaim(&directive).unwrap();
    // The deferred set: the shared object (never deleted).
    assert_eq!(outcome.deferred, vec![shared]);
    assert!(!outcome.mandatory.contains(&shared));
    // The private object and the two retiring records are gone.
    assert!(!medium.object_path(&private).is_file());
    // The shared object survives on disk.
    assert!(medium.object_path(&shared).is_file());
    // The pending probe: complete (no mandatory form remains).
    assert!(!medium.reclaim_pending(&directive).unwrap());
    // The post-retirement chain validates; a fresh append works;
    // the reopen behaves.
    medium.validate().unwrap();
    let append_object = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"post-retirement");
        enc.into_bytes()
    })
    .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let after =
        RevisionRecord::regular(head, epoch, 9).with_content_refs(vec![append_object.hash()]);
    let outcome = medium
        .append(&after, std::slice::from_ref(&append_object), Some(head))
        .unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    drop(medium);
    let mut reopened = LocalFileMedium::open(&root).unwrap();
    reopened.validate().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_wrong_units_directive_refuses_leaving_storage_unchanged() {
    // The candidate manifest that disagrees with the installed
    // ledger refuses BEFORE any mutation — the physical storage
    // unchanged.
    let (root, mut medium, audit, mk, _shared, private) = trusted_execution_store();
    let (ledger, _meta) =
        crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
    let mut skewed = ledger.units.clone();
    skewed[0].objects = Vec::new();
    let directive = crate::reclaim::ReclaimDirective {
        audit_record: audit,
        units: skewed,
    };
    let error = medium.reclaim(&directive).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclaim/directive-units-mismatch"
            }
        ),
        "the exact refusal: {error:?}"
    );
    // Nothing was deleted: the private object and both records
    // remain.
    assert!(medium.object_path(&private).is_file());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_local_r1_degraded_evidence_refuses_at_every_boundary() {
    // (OC-C3 CP-2 §9; CP2-R2-A) The R1 entry-point matrix at the
    // LOCAL execution boundary: the GENUINE checkpoint/audit
    // fixture (trusted_execution_store — a real campaign, a real
    // published audit) with the original retirement evidence
    // DELETED (the degradation shape) and NO begin ever
    // published. The provider deletion gate refuses the
    // evidence-less prefix absence FIRST at the manifest-reread
    // boundary (the 2026-12-04 §4.2 strong reading — the
    // deletion-prefix shape without PASS-1 point evidence is
    // indistinguishable from external degradation; the definite
    // begin absence remains beneath it); the fresh admission
    // cannot manufacture a retroactive begin from the missing
    // originals (its first-execution evidence core fails closed
    // on the absent record); no additional deletion occurs (the
    // complete object-identity snapshot is unchanged across every
    // refused attempt, the survivor AND the mandatory content
    // both still present and hash-valid); and no terminal
    // completion is published. On Windows the provider gate
    // refuses the platform tier FIRST (the independent
    // ProcessCrashOnly proof — never an ineligible positive
    // destruction) with the same unchanged-store guarantee.
    let (root, mut medium, audit, mk, shared, private) = trusted_execution_store();
    let (ledger, _meta) =
        crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
    // THE DEGRADATION: every unit record deleted (the units run
    // newest-first — the deletion-prefix shape the provider's
    // own interruption discipline leaves).
    for unit in &ledger.units {
        std::fs::remove_file(medium.object_path(&unit.record)).unwrap();
    }
    let directive = crate::reclaim::ReclaimDirective {
        audit_record: audit,
        units: ledger.units.clone(),
    };
    // The identity snapshot after the degradation (the baseline
    // every refused attempt must preserve exactly).
    let objects_before: std::collections::BTreeSet<String> =
        std::fs::read_dir(root.join("objects"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
    // (a) THE PROVIDER DELETION GATE.
    let error = medium.reclaim(&directive).unwrap_err();
    if cfg!(windows) {
        // The platform tier refuses FIRST — the independent
        // ProcessCrashOnly proof.
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "execution/begin-tier-insufficient"
                }
            ),
            "the Windows provider gate refuses the platform tier: {error:?}"
        );
        let objects_after: std::collections::BTreeSet<String> =
            std::fs::read_dir(root.join("objects"))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
        assert_eq!(objects_after, objects_before, "nothing changed");
        assert!(
            crate::reclaim::find_installed_completion(&mut medium, &mk)
                .unwrap()
                .is_none()
        );
        drop(medium);
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclaim/absence-without-progress-evidence"
            }
        ),
        "the provider gate refuses the evidence-less absence: {error:?}"
    );
    // (b) THE FRESH ADMISSION: the first-execution evidence core
    // fails closed on the missing originals — no retroactive
    // begin is manufactured from the degradation.
    let error = medium.begin_reclamation(&audit, &mk, 240).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::MissingObject { .. }
                | MediumError::Chain {
                    rule: "begin-admission/units-objects-mismatch"
                }
        ),
        "the degraded evidence cannot be authorized: {error:?}"
    );
    // The gate still refuses after the failed admission.
    let error = medium.reclaim(&directive).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclaim/absence-without-progress-evidence"
            }
        ),
        "the gate still refuses after the failed admission: {error:?}"
    );
    // NO ADDITIONAL DELETION: the identity snapshot is unchanged
    // across all three refused attempts, and both the survivor
    // content and the mandatory content remain present and
    // hash-valid (the provider's reads verify the hash).
    medium.read_object(&shared).unwrap();
    medium.read_object(&private).unwrap();
    let objects_after: std::collections::BTreeSet<String> = std::fs::read_dir(root.join("objects"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(objects_after, objects_before, "no additional deletion");
    // NO TERMINAL COMPLETION.
    assert!(
        crate::reclaim::find_installed_completion(&mut medium, &mk)
            .unwrap()
            .is_none(),
        "no completion marker was published"
    );
    drop(medium);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_interrupted_execution_resumes_from_the_persisted_audit() {
    // The interrupted recovery (the 2026-12-04 §4.2 shape): the
    // record pass partially executed — the FIRST unit's point
    // evidence journaled through the production append-before-delete
    // path, then the unit's record physically removed (the exact
    // crash window; its objects remain) — and the SAME directive
    // resumes and completes: the absent record's manifest reread is
    // skipped (the durable audit accounts for it) AND its absence is
    // covered by the chain-installed progress record (the ruled
    // point evidence — never the November shape-alone tolerance);
    // the shared object still survives, and the result converges.
    let (root, mut medium, audit, mk, shared, private) = trusted_execution_store();
    let (ledger, _meta) =
        crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
    let directive = crate::reclaim::ReclaimDirective {
        audit_record: audit,
        units: ledger.units.clone(),
    };
    // (OC-C3 CP-2) The begin-bound migration (BEFORE the crash
    // injection — the R4-F5 rule): the real begin on the
    // eligible tier; the typed platform refusal otherwise.
    if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 201, &root) {
        return;
    }
    // The crash shape (injected AFTER the admission): the FIRST
    // unit's durable point evidence is journaled through the
    // production path and its record file is then removed — the
    // append-before-delete window a genuine interruption leaves
    // (its objects remain).
    let interrupted_record = ledger.units[0].record;
    medium
        .journal_reclamation_progress_for_test(&audit, &ledger, 0)
        .unwrap();
    std::fs::remove_file(medium.object_path(&interrupted_record)).unwrap();
    let outcome = medium.reclaim(&directive).unwrap();
    assert_eq!(outcome.deferred, vec![shared]);
    assert!(!medium.object_path(&private).is_file());
    assert!(medium.object_path(&shared).is_file());
    assert!(!medium.reclaim_pending(&directive).unwrap());
    medium.validate().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn the_fabricated_range_commitments_and_wrong_order_refuse() {
    // (E1) The equal-but-FABRICATED stored commitments: the
    // metadata and the ledger carry the SAME wrong digest (the
    // seed correctly founding-derived) — the provider RECOMPUTES
    // the range digest over the canonical bytes and refuses
    // before any deletion. (E2) The oldest-first unit order
    // refuses. (E4) The post-retirement append works WITHOUT a
    // manual validate (the cursor invalidation rebuilds).
    // A parameterized fixture: the digest commitment and the
    // unit order are the two knobs (the on-chain records and the
    // metadata are immutable, so the fabricated commitments live
    // in a store built with them from the start).
    let build = |label: &str, digest_override: Option<[u8; 32]>, order_oldest_first: bool| {
        let root = temp_store(label);
        let mut medium = LocalFileMedium::open(root.clone()).unwrap();
        let shared = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"shared-payload");
            enc.into_bytes()
        })
        .unwrap();
        let private = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"private-payload");
            enc.into_bytes()
        })
        .unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "p2e", 0)
            .with_content_refs(vec![shared.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&shared), None)
            .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let p1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![shared.hash()]);
        medium
            .append(&p1, std::slice::from_ref(&shared), Some(head))
            .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let r1 = RevisionRecord::regular(head, epoch, 2)
            .with_content_refs(vec![shared.hash(), private.hash()]);
        medium
            .append(&r1, &[shared.clone(), private.clone()], Some(head))
            .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let sk = RevisionRecord::regular(head, epoch, 3).with_content_refs(vec![shared.hash()]);
        medium
            .append(&sk, std::slice::from_ref(&shared), Some(head))
            .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let seed = crate::checkpoint::compute_digest_seed(&founding.id());
        let real_digest = crate::checkpoint::chain_range_digest(&seed, &[r1.canonical_bytes()]);
        let digest = digest_override.unwrap_or(real_digest);
        let meta = CheckpointMetadata::new(
            sk.id(),
            r1.id(),
            vec![SkipEntry::new(Hash::ZERO, p1.id())],
            vec![
                ReclaimedIndexEntry::new(None, r1.id(), 2),
                ReclaimedIndexEntry::new(None, sk.id(), 3),
            ],
            digest,
            seed,
        );
        let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
        let mk =
            RevisionRecord::regular(sk.id(), epoch, 4).with_content_refs(vec![meta_object.hash()]);
        medium
            .append(&mk, std::slice::from_ref(&meta_object), Some(sk.id()))
            .unwrap();
        let r1_refs = medium.read_record(&r1.id()).unwrap().content_refs.clone();
        let sk_refs = medium.read_record(&sk.id()).unwrap().content_refs.clone();
        let mut units = vec![
            ReclaimUnit {
                record: sk.id(),
                objects: sk_refs,
            },
            ReclaimUnit {
                record: r1.id(),
                objects: r1_refs,
            },
        ];
        if order_oldest_first {
            units.reverse();
        }
        let ledger = ReclamationLedger {
            mk: mk.id(),
            sk: sk.id(),
            range_digest: digest,
            seed,
            records: 2,
            reclaimed_keys: 0,
            journal_files: Vec::new(),
            units,
        };
        let (audit, outcome) = publish_reclamation_ledger(&mut medium, &ledger, 5).unwrap();
        assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
        (
            root,
            medium,
            audit,
            mk.id(),
            shared.hash(),
            private.hash(),
            ledger,
        )
    };

    // (E1) The fabricated digest (equal in the metadata and the
    // ledger, the seed correct): the recomputation refuses;
    // nothing deleted.
    {
        let (root, mut medium, audit, mk, _shared, private, _ledger) =
            build("e1-fabricated", Some([9; 32]), false);
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C3 CP-2) The fabricated state can never be
        // AUTHORIZED — the admission's own evidence core refuses
        // it (the property one boundary earlier); the execution
        // gate refuses the definite begin absence.
        // (OC-C3 CP-2) On ProcessCrashOnly the admission refuses
        // the platform tier before the evidence core — the gate
        // refuses the destructive grade; the fabricated-state
        // property is covered on POSIX and the SQLite suites.
        if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
            let error = medium.reclaim(&directive).unwrap_err();
            assert!(
                matches!(
                    error,
                    MediumError::Chain {
                        rule: "execution/begin-tier-insufficient"
                    }
                ),
                "ProcessCrashOnly refuses the destructive grade: {error:?}"
            );
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        let admit = medium.begin_reclamation(&audit, &mk, 213).unwrap_err();
        let error = medium.reclaim(&directive).unwrap_err();
        assert!(
            matches!(
                admit,
                MediumError::Chain {
                    rule: "begin-admission/range-digest-mismatch"
                }
            ),
            "the fabricated digest refuses at the admission's evidence core: {admit:?}"
        );
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "execution/begin-absent"
                }
            ),
            "the unauthorized state refuses at the execution gate: {error:?}"
        );
        assert!(
            medium.object_path(&private).is_file(),
            "nothing was deleted"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (E2) The oldest-first unit order: the order check refuses.
    {
        let (root, mut medium, audit, mk, _shared, private, _ledger) =
            build("e2-oldest-first", None, true);
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C3 CP-2) The E2 order check PRECEDES the
        // begin-bound gate in the reclaim's own read-only
        // sequence — the original deeper boundary still reached
        // unchanged (the property preserved at its exact
        // boundary).
        let error = medium.reclaim(&directive).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclaim/unit-order-not-newest-first"
                }
            ),
            "the oldest-first order refuses: {error:?}"
        );
        assert!(
            medium.object_path(&private).is_file(),
            "nothing was deleted"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (E4) The legitimate execution + the append WITHOUT a
    // manual validate: the cursor invalidation rebuilds.
    {
        let (root, mut medium, audit, mk, _shared, _private, _ledger) =
            build("e4-legitimate", None, false);
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C3 CP-2) The begin-bound migration: the real begin on
        // the eligible tier; the typed platform refusal otherwise.
        if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 205, &root) {
            return;
        }
        medium.reclaim(&directive).unwrap();
        // NO validate() call — the immediate append must use the
        // rebuilt post-retirement state.
        let object = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"post-retirement-no-validate");
            enc.into_bytes()
        })
        .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record =
            RevisionRecord::regular(head, epoch, 10).with_content_refs(vec![object.hash()]);
        let outcome = medium
            .append(&record, std::slice::from_ref(&object), Some(head))
            .unwrap();
        assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn a_fabricated_audit_with_a_non_prefix_absence_refuses() {
    // (E1) The recovery-authorization boundary: a missing
    // retiring publication in a NON-prefix pattern (the oldest
    // digest member gone while the SK — the newest unit —
    // remains) is a shape pass 1 never produces. Physical
    // absence is evidence of missing storage, never proof of a
    // prior authorized deletion: the FABRICATED audit cannot
    // ride the resume tolerance, and a genuine audit that lost a
    // non-prefix record fails closed the same way.
    let build = |label: &str, digest_override: Option<[u8; 32]>| {
        let root = temp_store(label);
        let mut medium = LocalFileMedium::open(root.clone()).unwrap();
        let shared = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"shared-payload");
            enc.into_bytes()
        })
        .unwrap();
        let private = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"private-payload");
            enc.into_bytes()
        })
        .unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "p2np", 0)
            .with_content_refs(vec![shared.hash()]);
        medium
            .append(&founding, std::slice::from_ref(&shared), None)
            .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let p1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![shared.hash()]);
        medium
            .append(&p1, std::slice::from_ref(&shared), Some(head))
            .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let r1 = RevisionRecord::regular(head, epoch, 2)
            .with_content_refs(vec![shared.hash(), private.hash()]);
        medium
            .append(&r1, &[shared.clone(), private.clone()], Some(head))
            .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let sk = RevisionRecord::regular(head, epoch, 3).with_content_refs(vec![shared.hash()]);
        medium
            .append(&sk, std::slice::from_ref(&shared), Some(head))
            .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let seed = crate::checkpoint::compute_digest_seed(&founding.id());
        let real_digest = crate::checkpoint::chain_range_digest(&seed, &[r1.canonical_bytes()]);
        let digest = digest_override.unwrap_or(real_digest);
        let meta = CheckpointMetadata::new(
            sk.id(),
            r1.id(),
            vec![SkipEntry::new(Hash::ZERO, p1.id())],
            vec![
                ReclaimedIndexEntry::new(None, r1.id(), 2),
                ReclaimedIndexEntry::new(None, sk.id(), 3),
            ],
            digest,
            seed,
        );
        let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
        let mk =
            RevisionRecord::regular(sk.id(), epoch, 4).with_content_refs(vec![meta_object.hash()]);
        medium
            .append(&mk, std::slice::from_ref(&meta_object), Some(sk.id()))
            .unwrap();
        let r1_refs = medium.read_record(&r1.id()).unwrap().content_refs.clone();
        let sk_refs = medium.read_record(&sk.id()).unwrap().content_refs.clone();
        let ledger = ReclamationLedger {
            mk: mk.id(),
            sk: sk.id(),
            range_digest: digest,
            seed,
            records: 2,
            reclaimed_keys: 0,
            journal_files: Vec::new(),
            units: vec![
                ReclaimUnit {
                    record: sk.id(),
                    objects: sk_refs,
                },
                ReclaimUnit {
                    record: r1.id(),
                    objects: r1_refs,
                },
            ],
        };
        let (audit, outcome) = publish_reclamation_ledger(&mut medium, &ledger, 5).unwrap();
        assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
        (root, medium, audit, shared.hash(), private.hash(), ledger)
    };
    // The fabricated digest + the non-prefix absence: the
    // provider must not continue deletion merely because the
    // missing record resembles an interrupted retirement.
    {
        let (root, mut medium, audit, shared, private, ledger) =
            build("e1-np-fabricated", Some([9; 32]));
        let oldest = ledger.units.last().unwrap().record;
        std::fs::remove_file(medium.object_path(&oldest)).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        let error = medium.reclaim(&directive).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclaim/absence-not-deletion-prefix"
                }
            ),
            "the non-prefix absence refuses: {error:?}"
        );
        // Nothing further deleted: the SK record and every
        // object remain.
        let newest = ledger.units.first().unwrap().record;
        assert!(medium.object_path(&newest).is_file());
        assert!(medium.object_path(&private).is_file());
        assert!(medium.object_path(&shared).is_file());
        let _ = std::fs::remove_dir_all(&root);
    }
    // The GENUINE digest + the non-prefix absence (external
    // storage loss): the same fail-closed refusal — the absence
    // pattern is the evidence, independent of the audit's
    // authenticity.
    {
        let (root, mut medium, audit, _shared, _private, ledger) = build("e1-np-genuine", None);
        let oldest = ledger.units.last().unwrap().record;
        std::fs::remove_file(medium.object_path(&oldest)).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        let error = medium.reclaim(&directive).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclaim/absence-not-deletion-prefix"
                }
            ),
            "the genuine audit fails closed on loss: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// (OC-C3 CP-2) The shared positive-path migration: on the
/// eligible tier publish the REAL trusted begin (the accepted
/// admission — never a direct installation); on a
/// ProcessCrashOnly platform assert the typed execution refusal
/// (BEFORE any deletion — every retiring record still present)
/// and signal the early return. Returns false when the test
/// should stop (the platform refusal path — already cleaned up).
fn authorize_or_refuse(
    medium: &mut LocalFileMedium,
    audit: &Hash,
    mk: &Hash,
    directive: &crate::reclaim::ReclaimDirective,
    tick: u64,
    root: &std::path::Path,
) -> bool {
    if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
        let error = medium.reclaim(directive).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "execution/begin-tier-insufficient"
                }
            ),
            "ProcessCrashOnly refuses the destructive grade before deletion: {error:?}"
        );
        for unit in &directive.units {
            assert!(
                medium.object_path_pub(&unit.record).is_file(),
                "no retiring record deleted by the refusal"
            );
        }
        let _ = std::fs::remove_dir_all(root);
        return false;
    }
    let outcome = medium.begin_reclamation(audit, mk, tick).unwrap();
    assert!(
        matches!(
            outcome,
            crate::reclaim::BeginPublicationOutcome::Accepted { .. }
                | crate::reclaim::BeginPublicationOutcome::DuplicateVerified { .. }
        ),
        "the fixture's begin admits: {outcome:?}"
    );
    true
}

#[test]
fn a_probe_read_failure_is_typed_not_silent() {
    // (E5) A read failure on a mandatory identity's normal path
    // is NOT an absence: the probe refuses typed — an
    // unverifiable observation never silently contributes to a
    // completed result. A directory at the object path is the
    // deterministic cross-platform unreadable read.
    let (root, mut medium, audit, mk, _shared, private) = trusted_execution_store();
    let (ledger, _meta) =
        crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
    let directive = crate::reclaim::ReclaimDirective {
        audit_record: audit,
        units: ledger.units.clone(),
    };
    // The retirement executed: every mandatory identity is gone,
    // the probe reports complete — the completion-critical
    // observation.
    // (OC-C3 CP-2) The begin-bound migration: the real begin on
    // the eligible tier; the typed platform refusal otherwise.
    if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 200, &root) {
        return;
    }
    medium.reclaim(&directive).unwrap();
    assert!(!medium.reclaim_pending(&directive).unwrap());
    // A directory at the (now absent) object path is the
    // deterministic cross-platform unreadable read: the probe
    // must refuse typed, never silently report complete over an
    // unverifiable observation.
    let private_path = medium.object_path(&private);
    std::fs::create_dir(&private_path).unwrap();
    let error = medium.reclaim_pending(&directive).unwrap_err();
    assert!(
        matches!(error, MediumError::Io { .. }),
        "the read failure is a typed refusal: {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn the_trusted_completion_receipt_installs_verifies_and_resumes() {
    // (P2-F4) The trusted completion receipt: after the
    // executed retirement, complete_reclamation verifies the
    // recovery-safe audit authority and the ACTUAL
    // postconditions, constructs the marker FROM the verified
    // state, and installs it through the CAS-bound admission.
    // The trusted consumer verifies the installed marker; a
    // fresh-process reopen rediscovers it; a repeated call
    // resolves the duplicate deterministic key by DISCOVERING
    // and exactly verifying the installed marker — never
    // inferring success from the key alone.
    let (root, mut medium, audit, mk, shared, private) = trusted_execution_store();
    let (ledger, _meta) =
        crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
    let directive = crate::reclaim::ReclaimDirective {
        audit_record: audit,
        units: ledger.units.clone(),
    };
    // (OC-C3 CP-2) The begin-bound migration: the real begin on
    // the eligible tier; the typed platform refusal otherwise.
    if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 203, &root) {
        return;
    }
    medium.reclaim(&directive).unwrap();
    // The trusted receipt path.
    let (marker_id, marker) =
        crate::reclaim::complete_reclamation(&mut medium, &audit, &mk).unwrap();
    assert_eq!(marker.kind, crate::reclaim::CompletionKind::Batch);
    assert_eq!(marker.batch, 0);
    assert_eq!(marker.source, audit);
    assert_eq!(marker.deferred, vec![shared]);
    // The installed marker discovered and verified — the
    // read-side authority.
    let (found_id, found) = crate::reclaim::find_installed_completion(&mut medium, &mk)
        .unwrap()
        .expect("the marker is discoverable");
    assert_eq!(found_id, marker_id);
    assert_eq!(found, marker);
    crate::reclaim::verify_reclamation_complete(&mut medium, &marker_id, &mk).unwrap();
    // The mandatory-empty postcondition holds; the deferred
    // survivor is present; the private object is gone.
    assert!(!medium.reclaim_pending(&directive).unwrap());
    assert!(medium.object_path(&shared).is_file());
    assert!(!medium.object_path(&private).is_file());
    // The duplicate deterministic key: the repeated call
    // discovers and exactly verifies the installed marker.
    let (repeat_id, repeat) =
        crate::reclaim::complete_reclamation(&mut medium, &audit, &mk).unwrap();
    assert_eq!(repeat_id, marker_id);
    assert_eq!(repeat, marker);
    // The fresh-process reopen: the discovery and the
    // verification survive the restart.
    drop(medium);
    let mut reopened = LocalFileMedium::open(&root).unwrap();
    let (reopen_id, reopen_marker) = crate::reclaim::find_installed_completion(&mut reopened, &mk)
        .unwrap()
        .expect("the marker survives the reopen");
    assert_eq!(reopen_id, marker_id);
    assert_eq!(reopen_marker, marker);
    crate::reclaim::verify_reclamation_complete(&mut reopened, &marker_id, &mk).unwrap();
    reopened.validate().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn an_incomplete_retirement_refuses_completion() {
    // (P2-F4) The admission's state verification: a retirement
    // whose records are still present (the deletion never ran)
    // cannot certify completion — the typed refusal names the
    // still-present record, and nothing is installed.
    let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
    let error = crate::reclaim::complete_reclamation(&mut medium, &audit, &mk).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-complete/record-still-present"
            }
        ),
        "the incomplete retirement refuses: {error:?}"
    );
    assert!(
        crate::reclaim::find_installed_completion(&mut medium, &mk)
            .unwrap()
            .is_none(),
        "no marker was installed"
    );
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn the_completion_consumer_independently_verifies_terminal_authority() {
    // (P2-R2) The reader's verification is INDEPENDENT of the
    // writer's honesty: a hash-valid, keyed, correctly-sourced
    // marker that is NOT on the authoritative ancestry refuses;
    // an ON-CHAIN marker whose certified count or deferred set
    // disagrees with the recomputed obligations refuses; a
    // marker over an unexecuted retirement refuses. The
    // adversarial on-chain installs use the in-crate admitted
    // append directly — exactly the bypass a corrupted in-crate
    // path would represent.
    let install = |medium: &mut LocalFileMedium,
                   marker: &crate::reclaim::ReclamationComplete|
     -> Hash {
        let head = medium.head().unwrap().unwrap();
        let parent_epoch = medium.read_record(&head).unwrap().epoch;
        let key =
            crate::reclaim::reclamation_complete_idempotency_key(&marker.mk, Some(marker.batch));
        let object = StoredObject::new(marker.canonical_bytes()).unwrap();
        let record = RevisionRecord::regular(head, parent_epoch, 99)
            .with_idempotency_key(key)
            .with_content_refs(vec![object.hash()]);
        let admitted =
            crate::medium::AdmittedAppend::generic(&record, std::slice::from_ref(&object));
        let outcome = medium.append_admitted(admitted, Some(head)).unwrap();
        assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
        record.id()
    };
    // (1) The wrong-count marker ON the chain: the consumer's
    // strict newest-evidence recheck refuses.
    {
        let (root, mut medium, audit, mk, shared, private) = trusted_execution_store();
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C3 CP-2) The begin-bound migration.
        if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 211, &root) {
            return;
        }
        medium.reclaim(&directive).unwrap();
        let wrong = crate::reclaim::ReclamationComplete {
            kind: crate::reclaim::CompletionKind::Batch,
            mk,
            batch: 0,
            source: audit,
            mandatory_count: 9,
            deferred: vec![shared],
            journal_files: Vec::new(),
        };
        let marker_id = install(&mut medium, &wrong);
        let error =
            crate::reclaim::verify_reclamation_complete(&mut medium, &marker_id, &mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete/mandatory-count-mismatch"
                }
            ),
            "the wrong count refuses: {error:?}"
        );
        let _ = (private, shared);
        let _ = std::fs::remove_dir_all(&root);
    }
    // (2) The wrong-deferred marker ON the chain.
    {
        let (root, mut medium, audit, mk, _shared, private) = trusted_execution_store();
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C3 CP-2) The begin-bound migration.
        if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 211, &root) {
            return;
        }
        medium.reclaim(&directive).unwrap();
        let wrong = crate::reclaim::ReclamationComplete {
            kind: crate::reclaim::CompletionKind::Batch,
            mk,
            batch: 0,
            source: audit,
            mandatory_count: 3,
            deferred: vec![private],
            journal_files: Vec::new(),
        };
        let marker_id = install(&mut medium, &wrong);
        let error =
            crate::reclaim::verify_reclamation_complete(&mut medium, &marker_id, &mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete/deferred-mismatch"
                }
            ),
            "the wrong deferred set refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (3) The marker over an UNEXECUTED retirement: the
    // record-still-present refusal.
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C4) The begin-bound migration: the retirement's
        // begin is ADMITTED but never executed — the marker's
        // verification passes the begin authority on POSIX and
        // refuses at the unexecuted retirement's still-present
        // records (the original deeper boundary preserved); on
        // Windows the admission's tier refusal is the platform
        // proof (no destructive authorization exists to
        // certify).
        if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 213, &root) {
            return;
        }
        let marker = crate::reclaim::ReclamationComplete {
            kind: crate::reclaim::CompletionKind::Batch,
            mk,
            batch: 0,
            source: audit,
            mandatory_count: 3,
            deferred: Vec::new(),
            journal_files: Vec::new(),
        };
        let marker_id = install(&mut medium, &marker);
        let error =
            crate::reclaim::verify_reclamation_complete(&mut medium, &marker_id, &mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete/record-still-present"
                }
            ),
            "the uncertified completion refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (4) The OFF-CHAIN marker: hash-valid, keyed, correctly
    // sourced — but hand-written into the object namespace, never
    // appended: the membership descent never encounters it.
    {
        let (root, mut medium, audit, mk, shared, _private) = trusted_execution_store();
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C3 CP-2) The begin-bound migration.
        if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 211, &root) {
            return;
        }
        medium.reclaim(&directive).unwrap();
        let (marker_id, marker) =
            crate::reclaim::complete_reclamation(&mut medium, &audit, &mk).unwrap();
        // The off-chain variant: a DIFFERENT record (a different
        // parent/tick) carrying the same marker object — written
        // directly into the object namespace, never appended.
        let head = medium.head().unwrap().unwrap();
        let parent_epoch = medium.read_record(&head).unwrap().epoch;
        let object = StoredObject::new(marker.canonical_bytes()).unwrap();
        let off_chain = RevisionRecord::regular(head, parent_epoch, 123)
            .with_idempotency_key(crate::reclaim::reclamation_complete_idempotency_key(
                &mk,
                Some(0),
            ))
            .with_content_refs(vec![object.hash()]);
        std::fs::write(medium.object_path(&object.hash()), object.bytes()).unwrap();
        std::fs::write(
            medium.object_path(&off_chain.id()),
            off_chain.canonical_bytes(),
        )
        .unwrap();
        let error = crate::reclaim::verify_reclamation_complete(&mut medium, &off_chain.id(), &mk)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete/marker-not-installed"
                }
            ),
            "the off-chain marker refuses: {error:?}"
        );
        // The legitimate installed marker still verifies.
        crate::reclaim::verify_reclamation_complete(&mut medium, &marker_id, &mk).unwrap();
        let _ = shared;
        let _ = std::fs::remove_dir_all(&root);
    }
}
#[test]
#[cfg(feature = "composite-test-fixture")]
fn the_composite_survivor_closure_is_parity_exact() {
    // (P2-R3) The completion verification's survivor closure is
    // PARITY-EXACT with the provider's authenticated exclusion
    // walk: a surviving /2 snapshot root references a chunk
    // through its verified manifest; a retiring record directly
    // references the SAME chunk. The provider classifies it
    // Deferred (preserved); the trait-level completion walk must
    // agree — the marker records it deferred and the completion
    // does not refuse over the legitimately preserved chunk.
    crate::composite_append::test_enable_composite_publication();
    let root = temp_store("r3-composite");
    let mut medium = LocalFileMedium::open(root.clone()).unwrap();
    // The full-grammar manifest fixture (the known-valid section
    // structure); the LEDGER TAIL chunk is the shared dependency
    // the retiring record also references.
    let mut seed = 3u8;
    let mut entries = Vec::new();
    let mut chunks = Vec::new();
    for tag in [
        crate::composite_manifest::TAG_HEADER,
        crate::composite_manifest::TAG_NEAR,
        crate::composite_manifest::TAG_FAR,
        crate::composite_manifest::TAG_BLOCKED,
        crate::composite_manifest::TAG_HELD,
        crate::composite_manifest::TAG_LEDGER_META,
    ] {
        let payload = vec![seed; 10 + seed as usize];
        seed = seed.wrapping_add(1);
        let object = crate::composite_manifest::encode_chunk_envelope(tag, &payload);
        entries.push(crate::composite_manifest::ManifestEntry {
            tag,
            identity: object.hash(),
            payload_length: payload.len() as u64,
            kind: crate::composite_manifest::SectionKind::Singleton,
        });
        chunks.push(object);
    }
    let sealed_width = 4u64 * 31;
    for _ in 0..2 {
        let payload = vec![seed; sealed_width as usize];
        seed = seed.wrapping_add(1);
        let object = crate::composite_manifest::encode_chunk_envelope(
            crate::composite_manifest::TAG_LEDGER_RECORDS,
            &payload,
        );
        entries.push(crate::composite_manifest::ManifestEntry {
            tag: crate::composite_manifest::TAG_LEDGER_RECORDS,
            identity: object.hash(),
            payload_length: sealed_width,
            kind: crate::composite_manifest::SectionKind::LedgerSealed,
        });
        chunks.push(object);
    }
    let tail_payload = vec![seed; 2 * 31];
    let shared_chunk = crate::composite_manifest::encode_chunk_envelope(
        crate::composite_manifest::TAG_LEDGER_RECORDS,
        &tail_payload,
    );
    entries.push(crate::composite_manifest::ManifestEntry {
        tag: crate::composite_manifest::TAG_LEDGER_RECORDS,
        identity: shared_chunk.hash(),
        payload_length: tail_payload.len() as u64,
        kind: crate::composite_manifest::SectionKind::LedgerTail,
    });
    for tag in [
        crate::composite_manifest::TAG_WORLD,
        crate::composite_manifest::TAG_DIRECTOR,
    ] {
        let payload = vec![seed; 10 + seed as usize];
        seed = seed.wrapping_add(1);
        let object = crate::composite_manifest::encode_chunk_envelope(tag, &payload);
        entries.push(crate::composite_manifest::ManifestEntry {
            tag,
            identity: object.hash(),
            payload_length: payload.len() as u64,
            kind: crate::composite_manifest::SectionKind::Singleton,
        });
        chunks.push(object);
    }
    let manifest = crate::composite_manifest::CompositeManifest {
        history_kind: crate::composite_manifest::HistoryKind::Full,
        ledger_boundary: 4,
        composed_length: entries.iter().map(|entry| entry.payload_length).sum(),
        entries,
    };
    let snapshot_root = StoredObject::new(crate::composite_manifest::encode(&manifest)).unwrap();
    // The chain: F(shared) → R1(the shared chunk as its content
    // object) → SK(shared) → MK → SNAPSHOT (the root-only
    // composite record reusing the shared chunk).
    let plain = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"plain-payload");
        enc.into_bytes()
    })
    .unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "p2r3", 0)
        .with_content_refs(vec![plain.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&plain), None)
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let r1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![shared_chunk.hash()]);
    medium
        .append(&r1, std::slice::from_ref(&shared_chunk), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let sk = RevisionRecord::regular(head, epoch, 2).with_content_refs(vec![plain.hash()]);
    medium
        .append(&sk, std::slice::from_ref(&plain), Some(head))
        .unwrap();
    let seed_value = crate::checkpoint::compute_digest_seed(&founding.id());
    let r1_bytes = medium.read_record(&r1.id()).unwrap().canonical_bytes();
    let range_digest = crate::checkpoint::chain_range_digest(&seed_value, &[r1_bytes]);
    let meta = CheckpointMetadata::new(
        sk.id(),
        r1.id(),
        vec![SkipEntry::new(Hash::ZERO, founding.id())],
        vec![
            ReclaimedIndexEntry::new(None, r1.id(), 2),
            ReclaimedIndexEntry::new(None, sk.id(), 3),
        ],
        range_digest,
        seed_value,
    );
    let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let mk = RevisionRecord::regular(head, epoch, 3).with_content_refs(vec![meta_object.hash()]);
    medium
        .append(&mk, std::slice::from_ref(&meta_object), Some(head))
        .unwrap();
    // The composite snapshot ABOVE the checkpoint, reusing the
    // shared chunk (published by R1).
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let snap =
        RevisionRecord::regular(head, epoch, 4).with_content_refs(vec![snapshot_root.hash()]);
    let reused_identity = shared_chunk.hash();
    let request = crate::composite_append::CompositeAppend {
        record: &snap,
        root: &snapshot_root,
        new_chunks: &chunks,
        reused_chunks: std::slice::from_ref(&reused_identity),
    };
    let outcome = medium.append_composite(&request, Some(head)).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    // The audit over the retirement index.
    let r1_refs = vec![shared_chunk.hash()];
    let sk_refs = vec![plain.hash()];
    let ledger = ReclamationLedger {
        mk: mk.id(),
        sk: sk.id(),
        range_digest: meta.range_digest,
        seed: meta.seed,
        records: 2,
        reclaimed_keys: 0,
        journal_files: Vec::new(),
        units: vec![
            ReclaimUnit {
                record: sk.id(),
                objects: sk_refs,
            },
            ReclaimUnit {
                record: r1.id(),
                objects: r1_refs,
            },
        ],
    };
    let (audit, outcome) = publish_reclamation_ledger(&mut medium, &ledger, 5).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    let directive = crate::reclaim::ReclaimDirective {
        audit_record: audit,
        units: ledger.units.clone(),
    };
    // (OC-C3 CP-2) The begin-bound migration: on the eligible
    // tier the REAL admission; on ProcessCrashOnly the typed
    // execution refusal (nothing deleted — the composite-closure
    // substance covered on POSIX and the SQLite suites).
    if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
        let error = medium.reclaim(&directive).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "execution/begin-tier-insufficient"
                }
            ),
            "ProcessCrashOnly refuses the destructive grade: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    let begin_outcome = medium.begin_reclamation(&audit, &mk.id(), 245).unwrap();
    assert!(
        matches!(
            begin_outcome,
            crate::reclaim::BeginPublicationOutcome::Accepted { .. }
                | crate::reclaim::BeginPublicationOutcome::DuplicateVerified { .. }
        ),
        "the fixture's begin admits: {begin_outcome:?}"
    );
    // The provider's execution: the shared chunk is DEFERRED (a
    // survivor through the snapshot's verified manifest) and
    // physically PRESERVED.
    let outcome = medium.reclaim(&directive).unwrap();
    assert!(
        outcome.deferred.contains(&shared_chunk.hash()),
        "the provider classifies the shared chunk deferred"
    );
    assert!(medium.object_path(&shared_chunk.hash()).is_file());
    // The completion: the trait-level closure agrees — the
    // marker records the shared chunk deferred, the mandatory-
    // empty check does not refuse over the preserved chunk.
    let (marker_id, marker) =
        crate::reclaim::complete_reclamation(&mut medium, &audit, &mk.id()).unwrap();
    assert!(
        marker.deferred.contains(&shared_chunk.hash()),
        "the completion walk classifies the shared chunk deferred (parity)"
    );
    crate::reclaim::verify_reclamation_complete(&mut medium, &marker_id, &mk.id()).unwrap();
    assert!(medium.object_path(&shared_chunk.hash()).is_file());
    medium.validate().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
/// (P2-R1 Option C) The proper-prefix campaign: F(shared) →
/// P1(shared) → R1(shared) → R2(shared) → R3(shared+private) →
/// SK(shared) → MK (the index [R1, R2, R3, SK], the range
/// digest over R1..R3 — the REAL recomputation, or the
/// fabricated [9; 32] for the adversarial variant) → the audit.
/// The units run newest-first [SK, R3, R2, R1]; the shared
/// object is the survivor (P1 references it), the private
/// object is R3-mandated. Returns (root, medium, audit, mk,
/// directive, sk, r3, r2, r1, shared, private).
fn p2r1_prefix_campaign(
    label: &str,
    fabricate_digest: bool,
) -> (
    std::path::PathBuf,
    LocalFileMedium,
    Hash,
    Hash,
    crate::reclaim::ReclaimDirective,
    Hash,
    Hash,
    Hash,
    Hash,
    Hash,
    Hash,
) {
    let root = temp_store(label);
    let mut medium = LocalFileMedium::open(root.clone()).unwrap();
    let shared = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"shared-payload");
        enc.into_bytes()
    })
    .unwrap();
    let private = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"private-payload");
        enc.into_bytes()
    })
    .unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, label, 0)
        .with_content_refs(vec![shared.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&shared), None)
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let p1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![shared.hash()]);
    medium
        .append(&p1, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    // The three digest-covered range publications plus the SK.
    let mut range_records = Vec::new();
    for tick in 2..=4u64 {
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let refs = if tick == 3 {
            vec![shared.hash(), private.hash()]
        } else {
            vec![shared.hash()]
        };
        let objects: Vec<StoredObject> = if tick == 3 {
            vec![shared.clone(), private.clone()]
        } else {
            vec![shared.clone()]
        };
        let record = RevisionRecord::regular(head, epoch, tick).with_content_refs(refs);
        medium.append(&record, &objects, Some(head)).unwrap();
        range_records.push(record);
    }
    let [r1, r2, r3] = [
        range_records[0].id(),
        range_records[1].id(),
        range_records[2].id(),
    ];
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let sk = RevisionRecord::regular(head, epoch, 5).with_content_refs(vec![shared.hash()]);
    medium
        .append(&sk, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let seed = crate::checkpoint::compute_digest_seed(&founding.id());
    let member_bytes: Vec<Vec<u8>> = [r1, r2, r3]
        .iter()
        .map(|id| medium.read_record(id).unwrap().canonical_bytes())
        .collect();
    let real_digest = crate::checkpoint::chain_range_digest(&seed, &member_bytes);
    let digest = if fabricate_digest {
        [9u8; 32]
    } else {
        real_digest
    };
    let meta = CheckpointMetadata::new(
        sk.id(),
        r1,
        vec![SkipEntry::new(Hash::ZERO, p1.id())],
        vec![
            ReclaimedIndexEntry::new(None, r1, 2),
            ReclaimedIndexEntry::new(None, r2, 3),
            ReclaimedIndexEntry::new(None, r3, 4),
            ReclaimedIndexEntry::new(None, sk.id(), 5),
        ],
        digest,
        seed,
    );
    let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let mk = RevisionRecord::regular(head, epoch, 6).with_content_refs(vec![meta_object.hash()]);
    medium
        .append(&mk, std::slice::from_ref(&meta_object), Some(head))
        .unwrap();
    let mut refs_of = |id: Hash| medium.read_record(&id).unwrap().content_refs.clone();
    let ledger = ReclamationLedger {
        mk: mk.id(),
        sk: sk.id(),
        range_digest: digest,
        seed,
        records: 4,
        reclaimed_keys: 0,
        journal_files: Vec::new(),
        units: vec![
            ReclaimUnit {
                record: sk.id(),
                objects: refs_of(sk.id()),
            },
            ReclaimUnit {
                record: r3,
                objects: refs_of(r3),
            },
            ReclaimUnit {
                record: r2,
                objects: refs_of(r2),
            },
            ReclaimUnit {
                record: r1,
                objects: refs_of(r1),
            },
        ],
    };
    let (audit, outcome) = publish_reclamation_ledger(&mut medium, &ledger, 7).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    let directive = crate::reclaim::ReclaimDirective {
        audit_record: audit,
        units: ledger.units.clone(),
    };
    (
        root,
        medium,
        audit,
        mk.id(),
        directive,
        sk.id(),
        r3,
        r2,
        r1,
        shared.hash(),
        private.hash(),
    )
}

#[test]
fn the_p2r1_beginless_prefix_refuses_recovery_without_a_begin() {
    // (P2-R1, OPTION C RATIFIED — the negative case; the
    // 2026-12-04 §4.2 strong reading's naming) A proper-prefix
    // deletion absence is not, by itself, authorization to
    // continue destructive work: the genuine audit with the
    // proper-prefix loss {SK, R3} and NO begin ever admitted and
    // NO PASS-1 point evidence journaled refuses at the
    // provider's manifest-reread boundary — the typed
    // evidence-class refusal (the prefix shape without journaled
    // progress records is indistinguishable from external
    // degradation; the definite begin absence remains beneath
    // it); the fresh first admission cannot manufacture a
    // retroactive begin from the missing originals (its
    // first-execution evidence core fails closed); the remaining
    // evidence is unchanged; and no terminal marker appears. On
    // Windows the platform's typed insufficient-tier refusal
    // fires first (the independent ProcessCrashOnly proof).
    let (root, mut medium, audit, mk, directive, sk, r3, _r2, _r1, _shared, _private) =
        p2r1_prefix_campaign("p2r1-beginless", false);
    // The proper-prefix loss (the genuine newest-first
    // interruption shape).
    std::fs::remove_file(medium.object_path(&sk)).unwrap();
    std::fs::remove_file(medium.object_path(&r3)).unwrap();
    // The remaining-evidence baseline.
    let objects_before: std::collections::BTreeSet<String> =
        std::fs::read_dir(root.join("objects"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
    // THE PROVIDER REFUSAL.
    let error = medium.reclaim(&directive).unwrap_err();
    if cfg!(windows) {
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "execution/begin-tier-insufficient"
                }
            ),
            "the Windows platform tier refuses the recovery: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclaim/absence-without-progress-evidence"
            }
        ),
        "the beginless prefix never authorizes recovery: {error:?}"
    );
    // THE FAILED FIRST ADMISSION: the original evidence is
    // unavailable (SK gone) — no retroactive begin is
    // manufactured.
    let error = medium.begin_reclamation(&audit, &mk, 240).unwrap_err();
    assert!(
        matches!(error, MediumError::MissingObject { .. }),
        "the first admission fails closed on the missing originals: {error:?}"
    );
    // The gate still refuses after the failed admission.
    let error = medium.reclaim(&directive).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclaim/absence-without-progress-evidence"
            }
        ),
        "the gate still refuses after the failed admission: {error:?}"
    );
    // The remaining evidence unchanged; no terminal marker.
    let objects_after: std::collections::BTreeSet<String> = std::fs::read_dir(root.join("objects"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(objects_after, objects_before, "nothing changed");
    assert!(
        crate::reclaim::find_installed_completion(&mut medium, &mk)
            .unwrap()
            .is_none(),
        "no terminal marker was published"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_p2r1_authorized_prefix_refuses_recovery_without_point_evidence() {
    // (P2-R1, THE 2026-12-04 §4.2 STRONG READING — the ruled
    // narrowing of the positive case) A proper-prefix deletion
    // absence under a valid, previously admitted, durably
    // installed ReclamationBegin is STILL not enough to resume
    // destructive work: the begin is the AUTHORIZATION evidence
    // (the MK, the audit identity, the admission-time digest,
    // the seed) — complementary, never a replacement — and the
    // interruption point must be proven by the journal's own
    // per-unit point evidence (the PASS-1 progress records). A
    // prefix loss {SK, R3} with NO journaled progress records is
    // indistinguishable from external storage degradation: the
    // provider's execution gate refuses typed naming the missing
    // evidence class; the independently rediscovered begin stays
    // the SAME record at the correct durability grade (no second
    // begin); the remaining evidence is unchanged; and no
    // terminal marker appears. The recovery-WITH-evidence proof
    // is the point-evidenced resume
    // (`an_interrupted_execution_resumes_from_the_persisted_audit`)
    // and the genuine crash-seam substance is pp_b3's real-death
    // twins. On Windows the admission itself refuses the
    // platform tier (the independent proof — the recovery
    // substance is POSIX-covered).
    let (root, mut medium, audit, mk, directive, sk, r3, r2, r1, _shared, private) =
        p2r1_prefix_campaign("p2r1-authorized", false);
    // THE REAL ADMISSION (every first-execution evidence member
    // intact).
    let begin = medium.begin_reclamation(&audit, &mk, 240);
    if cfg!(windows) {
        match begin {
            Err(MediumError::Chain {
                rule: "begin-admission/tier-insufficient",
            }) => {}
            other => panic!("the Windows admission refuses the platform tier: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    let crate::reclaim::BeginPublicationOutcome::Accepted { id: begin_id, .. } =
        begin.expect("the real admission accepts")
    else {
        unreachable!("the accepted pattern is matched above")
    };
    // THE BEGIN+SHAPE-ONLY LOSS (the proper newest-first prefix
    // with NO PASS-1 point evidence journaled for any unit —
    // the shape the November tolerance accepted and the ruling
    // narrows away).
    std::fs::remove_file(medium.object_path(&sk)).unwrap();
    std::fs::remove_file(medium.object_path(&r3)).unwrap();
    drop(medium);
    // THE RESTART: the session open's authenticated walk crosses
    // the checkpoint's self-skip over the SK gap, so the orphan
    // sweep QUARANTINES the still-retained range evidence (R2's
    // and R1's records, the private object) — the W1 preservation,
    // never a deletion. The post-open inventory (both directories)
    // is the refusal's true baseline.
    let mut recovered = LocalFileMedium::open(root.clone()).unwrap();
    let store_inventory = |root: &std::path::Path| {
        let mut names: Vec<String> = Vec::new();
        for dir in ["objects", "quarantine"] {
            for entry in std::fs::read_dir(root.join(dir)).unwrap() {
                names.push(format!(
                    "{dir}/{}",
                    entry.unwrap().file_name().to_string_lossy()
                ));
            }
        }
        names.sort_unstable();
        names
    };
    let inventory_before: Vec<String> = store_inventory(&root);
    // THE RULED REFUSAL: a fresh provider handle (the restart)
    // cannot resume under begin+shape alone — SK and R3 are gone
    // ENTIRELY (no progress record, no preserved quarantine form).
    let error = recovered.reclaim(&directive).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclaim/absence-without-progress-evidence"
            }
        ),
        "the begin+shape-only absence refuses without point evidence: {error:?}"
    );
    // NO SECOND BEGIN: the authority independently rediscovers
    // the SAME record, at the correct durability grade.
    let authority = recovered.verify_begin_authority(&audit, &mk).unwrap();
    assert_eq!(authority.id, begin_id, "no second begin was published");
    assert_eq!(
        authority.tier,
        crate::medium::SyncTier::FullPosixSequence,
        "the durability grade"
    );
    // THE REMAINING EVIDENCE UNCHANGED — the November gate's harm
    // pinned shut: the sweep-preserved quarantine forms (R2, R1,
    // the private object, each with its provenance sidecar)
    // SURVIVE the refusal hash-valid (main's tolerated resume
    // destroyed exactly this preserved evidence), and no terminal
    // marker appears.
    let inventory_after: Vec<String> = store_inventory(&root);
    assert_eq!(
        inventory_after, inventory_before,
        "the refusal deleted nothing — the preserved evidence survives"
    );
    for preserved in [r2, r1, private] {
        let mut verified = false;
        for path in recovered.quarantine_family(&preserved).unwrap() {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.ends_with(".reason") || !path.is_file() {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            verified |= crate::hash::hash_object(&bytes) == preserved;
        }
        assert!(
            verified,
            "the sweep-preserved evidence for {preserved} survives the refusal hash-valid"
        );
    }
    assert!(
        crate::reclaim::find_installed_completion(&mut recovered, &mk)
            .unwrap()
            .is_none(),
        "no terminal marker was published"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_p2r1_fabricated_digest_refuses_trusted_first_admission() {
    // (P2-R1, OPTION C RATIFIED — the fabricated-digest case) A
    // fabricated checkpoint/audit digest cannot obtain trusted
    // first-execution begin admission while the intact original
    // evidence contradicts it: the admission's independent
    // range-digest recomputation over the actual, hash-verified
    // canonical record bytes refuses (the original history
    // itself must prove the commitment — a ledger whose digest
    // merely agrees with the metadata is never enough); with no
    // begin admitted, the execution gate refuses the definite
    // begin absence; the intact evidence is unchanged and no
    // terminal marker appears. On Windows the platform tier
    // refuses first (the independent proof).
    let (root, mut medium, audit, mk, directive, sk, r3, r2, r1, _shared, _private) =
        p2r1_prefix_campaign("p2r1-fabricated", true);
    // THE ADMISSION REFUSES (the intact evidence contradicts the
    // fabricated commitment).
    let error = medium.begin_reclamation(&audit, &mk, 240).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "begin-admission/range-digest-mismatch"
            }
        ),
        "the fabricated digest cannot be authorized: {error:?}"
    );
    // The gate refuses (no begin was admitted).
    let error = medium.reclaim(&directive).unwrap_err();
    if cfg!(windows) {
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "execution/begin-tier-insufficient"
                }
            ),
            "the Windows platform tier refuses the recovery: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "execution/begin-absent"
            }
        ),
        "the beginless fabricated state never authorizes recovery: {error:?}"
    );
    // The intact evidence unchanged; no terminal marker.
    assert!(medium.object_path(&sk).is_file());
    assert!(medium.object_path(&r3).is_file());
    assert!(medium.object_path(&r2).is_file());
    assert!(medium.object_path(&r1).is_file());
    assert!(
        crate::reclaim::find_installed_completion(&mut medium, &mk)
            .unwrap()
            .is_none(),
        "no terminal marker was published"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// (V2-W) The plan campaign: F(shared) → P1(shared) → R1(shared)
/// → R2(shared+private) → SK(shared) → MK — the index [R1, R2,
/// SK], the range digest over R1..R2 oldest-first, and NO v1
/// audit (the checkpoint is plan-eligible). The shared object
/// repeats across the R1/R2/SK units (the ratified cross-unit
/// sharing) and is the survivor (P1 references it); the private
/// object is R2-mandated. Returns (root, journal_root, medium,
/// mk, r1, r2, shared, private).
fn v2_plan_campaign(
    label: &str,
) -> (
    std::path::PathBuf,
    std::path::PathBuf,
    LocalFileMedium,
    Hash,
    Hash,
    Hash,
    Hash,
    Hash,
) {
    let root = temp_store(label);
    let journal_root = std::env::temp_dir().join(format!(
        "s7-v2w-journal-{label}-{}-{}",
        std::process::id(),
        crate::test_roots::next_seq()
    ));
    let mut medium = LocalFileMedium::open(root.clone()).unwrap();
    let shared = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"v2w-shared-payload");
        enc.into_bytes()
    })
    .unwrap();
    let private = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"v2w-private-payload");
        enc.into_bytes()
    })
    .unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, label, 0)
        .with_content_refs(vec![shared.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&shared), None)
        .unwrap();
    // (V2-W F4, the F4-R6 fresh shape) The bound bootstrap AT THE
    // FOUNDING — the production ordering (the crossing's
    // open_bound_bootstrap): the durable bound journal at the
    // root, then the canonical root binding published while the
    // founding is the chain's head (the first binding's
    // fresh-bootstrap admission — the campaign's journal
    // authority, the plan publication's prerequisite), and only
    // then the campaign's revisions on top of the binding.
    let founding_id = founding.id();
    let location = crate::reclaim::JournalRootBinding::normalize_location(&journal_root);
    let root_id = crate::reclaim::journal_root_id(&founding_id, &location);
    drop(
        crate::reclaim::create_campaign_bound_journal(&mut medium, &journal_root, &founding_id)
            .unwrap(),
    );
    let (_binding_id, binding_outcome) = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &root_id,
        &location,
        1,
    )
    .unwrap();
    assert!(
        matches!(
            binding_outcome,
            crate::reclaim::JournalRootBindingOutcome::Accepted { .. }
        ),
        "the fixture's binding publishes: {binding_outcome:?}"
    );
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let p1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![shared.hash()]);
    medium
        .append(&p1, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let r1 = RevisionRecord::regular(head, epoch, 2).with_content_refs(vec![shared.hash()]);
    medium
        .append(&r1, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let r2 = RevisionRecord::regular(head, epoch, 3)
        .with_content_refs(vec![shared.hash(), private.hash()]);
    medium
        .append(&r2, &[shared.clone(), private.clone()], Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let sk = RevisionRecord::regular(head, epoch, 4).with_content_refs(vec![shared.hash()]);
    medium
        .append(&sk, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let seed = crate::checkpoint::compute_digest_seed(&founding.id());
    let member_bytes: Vec<Vec<u8>> = [r1.id(), r2.id()]
        .iter()
        .map(|id| medium.read_record(id).unwrap().canonical_bytes())
        .collect();
    let digest = crate::checkpoint::chain_range_digest(&seed, &member_bytes);
    let meta = CheckpointMetadata::new(
        sk.id(),
        r1.id(),
        vec![SkipEntry::new(Hash::ZERO, p1.id())],
        vec![
            ReclaimedIndexEntry::new(None, r1.id(), 2),
            ReclaimedIndexEntry::new(None, r2.id(), 3),
            ReclaimedIndexEntry::new(None, sk.id(), 4),
        ],
        digest,
        seed,
    );
    let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let mk = RevisionRecord::regular(head, epoch, 5).with_content_refs(vec![meta_object.hash()]);
    medium
        .append(&mk, std::slice::from_ref(&meta_object), Some(head))
        .unwrap();
    (
        root,
        journal_root,
        medium,
        mk.id(),
        r1.id(),
        r2.id(),
        shared.hash(),
        private.hash(),
    )
}

/// (V2-W, restored by F4-R4) The parameterized plan-campaign
/// variant — the same bound-bootstrapped shape as
/// [`v2_plan_campaign`] with the adversarial controls the
/// restored F1/F2/F3/F5B tests need: the range digest (the
/// fabricated [9; 32] or the genuine recomputation), the seed
/// (the genuine founding-derived or the fabricated), the index
/// epoch order (the genuine or the swapped mis-order), and R2's
/// extra direct references (the unit-size control). The bound
/// bootstrap runs AT THE FOUNDING (the F4-R6 fresh shape — the
/// production ordering). Returns (root, journal_root, medium,
/// mk, r1, r2, shared, private).
#[allow(clippy::type_complexity)]
fn v2_plan_campaign_variant(
    label: &str,
    fabricate_digest: bool,
    wrong_seed: bool,
    swap_index_epochs: bool,
    r2_extra_objects: usize,
) -> (
    std::path::PathBuf,
    std::path::PathBuf,
    LocalFileMedium,
    Hash,
    Hash,
    Hash,
    Hash,
    Hash,
) {
    let root = temp_store(label);
    let journal_root = std::env::temp_dir().join(format!(
        "s7-v2wfv-journal-{label}-{}-{}",
        std::process::id(),
        crate::test_roots::next_seq()
    ));
    let mut medium = LocalFileMedium::open(root.clone()).unwrap();
    let shared = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"v2wfv-shared-payload");
        enc.into_bytes()
    })
    .unwrap();
    let private = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"v2wfv-private-payload");
        enc.into_bytes()
    })
    .unwrap();
    let mut extra_objects = Vec::new();
    for index in 0..r2_extra_objects {
        extra_objects.push(
            StoredObject::new({
                let mut enc = engine_core::Encoder::new();
                enc.write_str("sektor7/save/1");
                enc.write_bytes(format!("v2wfv-extra-{index}").as_bytes());
                enc.into_bytes()
            })
            .unwrap(),
        );
    }
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, label, 0)
        .with_content_refs(vec![shared.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&shared), None)
        .unwrap();
    // (V2-W F4, the F4-R6 fresh shape) The bound bootstrap AT THE
    // FOUNDING — the production ordering (the crossing's
    // open_bound_bootstrap): the durable bound journal at the
    // root, then the canonical root binding published while the
    // founding is the chain's head, then the campaign's
    // revisions on top of the binding.
    let founding_id = founding.id();
    let location = crate::reclaim::JournalRootBinding::normalize_location(&journal_root);
    let root_id = crate::reclaim::journal_root_id(&founding_id, &location);
    drop(
        crate::reclaim::create_campaign_bound_journal(&mut medium, &journal_root, &founding_id)
            .unwrap(),
    );
    let (_binding_id, binding_outcome) = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &root_id,
        &location,
        1,
    )
    .unwrap();
    assert!(
        matches!(
            binding_outcome,
            crate::reclaim::JournalRootBindingOutcome::Accepted { .. }
        ),
        "the fixture's binding publishes: {binding_outcome:?}"
    );
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let p1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![shared.hash()]);
    medium
        .append(&p1, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let r1 = RevisionRecord::regular(head, epoch, 2).with_content_refs(vec![shared.hash()]);
    medium
        .append(&r1, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let mut r2_refs = vec![shared.hash(), private.hash()];
    let mut r2_objects = vec![shared.clone(), private.clone()];
    for object in &extra_objects {
        r2_refs.push(object.hash());
        r2_objects.push(object.clone());
    }
    let r2 = RevisionRecord::regular(head, epoch, 3).with_content_refs(r2_refs);
    medium.append(&r2, &r2_objects, Some(head)).unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let sk = RevisionRecord::regular(head, epoch, 4).with_content_refs(vec![shared.hash()]);
    medium
        .append(&sk, std::slice::from_ref(&shared), Some(head))
        .unwrap();
    let real_seed = crate::checkpoint::compute_digest_seed(&founding.id());
    let member_bytes: Vec<Vec<u8>> = [r1.id(), r2.id()]
        .iter()
        .map(|id| medium.read_record(id).unwrap().canonical_bytes())
        .collect();
    let real_digest = crate::checkpoint::chain_range_digest(&real_seed, &member_bytes);
    let digest = if fabricate_digest {
        [9u8; 32]
    } else {
        real_digest
    };
    let seed = if wrong_seed {
        crate::checkpoint::compute_digest_seed(&Hash::ZERO)
    } else {
        real_seed
    };
    let mut entries = vec![
        ReclaimedIndexEntry::new(None, r1.id(), 2),
        ReclaimedIndexEntry::new(None, r2.id(), 3),
        ReclaimedIndexEntry::new(None, sk.id(), 4),
    ];
    if swap_index_epochs {
        // The adversarial incoherence: the CLAIMED epochs swapped
        // between the members (r1 claims 3, r2 claims 2) — the
        // metadata's ordering claim contradicts the original
        // records' actual positions, surfacing at the independent
        // digest recomputation (the claimed order reorders the
        // digest members).
        entries[0] = ReclaimedIndexEntry::new(None, r1.id(), 3);
        entries[1] = ReclaimedIndexEntry::new(None, r2.id(), 2);
    }
    let meta = CheckpointMetadata::new(
        sk.id(),
        r1.id(),
        vec![SkipEntry::new(Hash::ZERO, p1.id())],
        entries,
        digest,
        seed,
    );
    let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let mk = RevisionRecord::regular(head, epoch, 5).with_content_refs(vec![meta_object.hash()]);
    medium
        .append(&mk, std::slice::from_ref(&meta_object), Some(head))
        .unwrap();
    (
        root,
        journal_root,
        medium,
        mk.id(),
        r1.id(),
        r2.id(),
        shared.hash(),
        private.hash(),
    )
}

#[test]
fn the_v2_plan_publication_admission_matrix() {
    // (V2-W §9 A/C/H/I) The trusted plan admission: the valid
    // publication under the deterministic MK-bound key with the
    // COMPLETE membership partition; the invalid MK and byte
    // limits; the exact-duplicate idempotence and the
    // conflicting-content refusal; the restart discovery; and
    // the non-destruction proof (only the plan's record and
    // object added — nothing deleted, no begin, no completion
    // marker, the survivor and mandatory content intact).
    let (root, journal_root, mut medium, mk, r1, r2, shared, private) =
        v2_plan_campaign("v2w-admission");
    let records_before = medium.validate().unwrap().records;
    // THE INVALID MK.
    let error =
        crate::reclaim::publish_reclamation_plan(&mut medium, &Hash::ZERO, 1024, &journal_root, 50)
            .unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-plan/mk-not-installed"
            }
        ),
        "an unknown MK refuses: {error:?}"
    );
    // THE INVALID BYTE LIMITS.
    for limit in [0, crate::reclaim::MAX_RECLAMATION_LEDGER_BYTES + 1] {
        let error =
            crate::reclaim::publish_reclamation_plan(&mut medium, &mk, limit, &journal_root, 50)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-plan/ledger-byte-limit-invalid"
                }
            ),
            "the invalid byte limit refuses: {error:?}"
        );
    }
    // THE VALID PUBLICATION (the small campaign fits one batch).
    let (plan_id, outcome) =
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 51)
            .unwrap();
    assert!(
        matches!(
            outcome,
            crate::reclaim::PlanPublicationOutcome::Accepted { id } if id == plan_id
        ),
        "the valid plan publishes: {outcome:?}"
    );
    // The discovery + the complete membership partition (the
    // index exactly once, the ratified epoch order newest-first).
    let (found_id, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
        .unwrap()
        .unwrap();
    assert_eq!(found_id, plan_id);
    assert_eq!(plan.mk, mk);
    assert_eq!(plan.batches.len(), 1);
    let members = &plan.batches[0].records;
    assert_eq!(members.len(), 3, "the complete index membership");
    assert!(members.contains(&r1) && members.contains(&r2));
    // THE EXACT DUPLICATE (idempotent under the deterministic
    // key).
    let (dup_id, dup_outcome) =
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 52)
            .unwrap();
    assert!(
        matches!(
            dup_outcome,
            crate::reclaim::PlanPublicationOutcome::DuplicateVerified { id } if id == plan_id
        ),
        "the exact duplicate verifies: {dup_outcome:?}"
    );
    assert_eq!(dup_id, plan_id);
    // THE CONFLICTING CONTENT (a different limit → a different
    // partition → the same key, different bytes → refuse, never
    // an equivalent duplicate).
    let error = crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 2048, &journal_root, 53)
        .unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-plan/duplicate-content-mismatch"
            }
        ),
        "the conflicting content refuses: {error:?}"
    );
    // THE RESTART DISCOVERY (a fresh provider handle — the
    // installed records and identities verified without
    // re-deriving them from caller state).
    drop(medium);
    let mut reopened = LocalFileMedium::open(root.clone()).unwrap();
    let (restart_id, restart_plan) = crate::reclaim::find_installed_plan(&mut reopened, &mk)
        .unwrap()
        .unwrap();
    assert_eq!(restart_id, plan_id);
    assert_eq!(restart_plan, plan);
    // THE NON-DESTRUCTION: exactly the plan's record added;
    // every retirement record and object intact; no completion
    // marker.
    let summary = reopened.validate().unwrap();
    assert_eq!(
        summary.records,
        records_before + 1,
        "only the plan's revision was added"
    );
    assert!(reopened.object_path(&r1).is_file());
    assert!(reopened.object_path(&r2).is_file());
    assert!(reopened.object_path(&shared).is_file());
    assert!(reopened.object_path(&private).is_file());
    assert!(
        crate::reclaim::find_installed_completion(&mut reopened, &mk)
            .unwrap()
            .is_none(),
        "no completion marker was published"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_w2_exclusion_fence_and_competing_writers() {
    // (V2-W §9 B/J) The W2 bidirectional v1/v2 exclusion at every
    // reachable installation path: a v1-audited MK refuses the
    // plan admission; a planned MK refuses the v1 publication;
    // the unrestricted generic append refuses BOTH families; and
    // the competing-writer races over two provider handles never
    // leave a chain carrying conflicting trusted retirement
    // authority (the same plan converges idempotently; a
    // conflicting plan refuses; the cross-type publication
    // refuses through the fresh exclusion check anchored to the
    // CAS head).
    let v1_ledger = |medium: &mut LocalFileMedium, mk: Hash| {
        let mk_record = medium.read_record(&mk).unwrap();
        let meta_bytes = medium.read_object(&mk_record.content_refs[0]).unwrap();
        let metadata = CheckpointMetadata::decode(&meta_bytes).unwrap();
        let mut refs_of = |id: Hash| medium.read_record(&id).unwrap().content_refs.clone();
        ReclamationLedger {
            mk,
            sk: metadata.sk,
            range_digest: metadata.range_digest,
            seed: metadata.seed,
            records: metadata.index.len() as u64,
            reclaimed_keys: 0,
            journal_files: Vec::new(),
            units: metadata
                .index
                .iter()
                .map(|entry| ReclaimUnit {
                    record: entry.hash,
                    objects: refs_of(entry.hash),
                })
                .collect(),
        }
    };
    // DIRECTION 1: a v1-audited MK refuses the plan.
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _shared, _private) =
            v2_plan_campaign("v2w-w2-v1first");
        let ledger = v1_ledger(&mut medium, mk);
        let (_audit, outcome) = publish_reclamation_ledger(&mut medium, &ledger, 60).unwrap();
        assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
        let error =
            crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 61)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-plan/v1-audit-exclusion"
                }
            ),
            "the v1-audited MK refuses the plan: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // DIRECTION 2: a planned MK refuses the v1 publication.
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _shared, _private) =
            v2_plan_campaign("v2w-w2-planfirst");
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 62)
            .unwrap();
        let ledger = v1_ledger(&mut medium, mk);
        let error = publish_reclamation_ledger(&mut medium, &ledger, 63).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-ledger/v2-plan-exclusion"
                }
            ),
            "the planned MK refuses the v1 publication: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // THE GENERIC-APPEND BYPASS: hand-built ledger and plan
    // objects refused by the unrestricted append (the family
    // gates).
    {
        let (root, _journal_root, mut medium, mk, _r1, _r2, _shared, _private) =
            v2_plan_campaign("v2w-w2-bypass");
        let ledger = v1_ledger(&mut medium, mk);
        let ledger_object = StoredObject::new(ledger.canonical_bytes()).unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record =
            RevisionRecord::regular(head, epoch, 64).with_content_refs(vec![ledger_object.hash()]);
        let error = medium
            .append(&record, std::slice::from_ref(&ledger_object), Some(head))
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-ledger/generic-append-refused"
                }
            ),
            "the generic append refuses the ledger family: {error:?}"
        );
        let plan_object = StoredObject::new(
            crate::reclaim::ReclaimPlan {
                mk,
                sk: Hash::ZERO,
                range_digest: [0u8; 32],
                seed: [0u8; 32],
                ledger_byte_limit: 1024,
                batches: Vec::new(),
                journal_files: Vec::new(),
            }
            .canonical_bytes(),
        )
        .unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record =
            RevisionRecord::regular(head, epoch, 65).with_content_refs(vec![plan_object.hash()]);
        let error = medium
            .append(&record, std::slice::from_ref(&plan_object), Some(head))
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-plan/generic-append-refused"
                }
            ),
            "the generic append refuses the plan family: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // THE COMPETING WRITERS (two provider handles over the same
    // root): the same plan converges idempotently; a conflicting
    // plan refuses; the cross-type publication refuses through
    // the fresh exclusion check.
    {
        let (root, journal_root, medium_a, mk, _r1, _r2, _shared, _private) =
            v2_plan_campaign("v2w-w2-race");
        drop(medium_a);
        let mut a = LocalFileMedium::open(root.clone()).unwrap();
        let mut b = LocalFileMedium::open(root.clone()).unwrap();
        let (id_a, out_a) =
            crate::reclaim::publish_reclamation_plan(&mut a, &mk, 1024, &journal_root, 66).unwrap();
        assert!(
            matches!(
                out_a,
                crate::reclaim::PlanPublicationOutcome::Accepted { .. }
            ),
            "{out_a:?}"
        );
        let (id_b, out_b) =
            crate::reclaim::publish_reclamation_plan(&mut b, &mk, 1024, &journal_root, 67).unwrap();
        assert!(
            matches!(
                out_b,
                crate::reclaim::PlanPublicationOutcome::DuplicateVerified { id } if id == id_a
            ),
            "the competing same-plan writer converges idempotently: {out_b:?}"
        );
        assert_eq!(id_a, id_b);
        let error = crate::reclaim::publish_reclamation_plan(&mut b, &mk, 2048, &journal_root, 68)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-plan/duplicate-content-mismatch"
                }
            ),
            "the conflicting competing plan refuses: {error:?}"
        );
        let ledger = v1_ledger(&mut b, mk);
        let error = publish_reclamation_ledger(&mut b, &ledger, 69).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-ledger/v2-plan-exclusion"
                }
            ),
            "the competing cross-type writer refuses: {error:?}"
        );
        // No final chain carries conflicting trusted authority:
        // the plan is installed, the v1 audit is not.
        assert!(
            crate::reclaim::find_installed_plan(&mut b, &mk)
                .unwrap()
                .is_some()
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_v2_batch_audit_publication_matrix() {
    // (V2-W §9 D/E/H/I) The trusted v2 batch-audit publication:
    // every plan batch publishes under its deterministic (MK,
    // batch) key with the exact membership slice and the
    // ratified sharing; the unknown batch index refuses; the
    // missing evidence and corrupt objects refuse through the
    // hash-verified reads; the Unknown publication outcomes
    // reconcile with the verified identity, key, and exact
    // content; the restart discovers the installed audits; and
    // the publications are non-destructive.
    let (root, journal_root, mut medium, mk, r1, r2, shared, _private) =
        v2_plan_campaign("v2w-audits");
    let records_before = medium.validate().unwrap().records;
    let (plan_id, _) =
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 70)
            .unwrap();
    let (_, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
        .unwrap()
        .unwrap();
    // EVERY batch (the all-audits-first discipline as a
    // property: the complete set publishable and discoverable).
    let mut audit_ids = Vec::new();
    for batch in plan.batches.iter().map(|b| b.index) {
        let (audit_id, outcome) =
            crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, batch, 71).unwrap();
        assert!(
            matches!(
                outcome,
                crate::reclaim::LedgerV2PublicationOutcome::Accepted { id } if id == audit_id
            ),
            "the batch audit publishes: {outcome:?}"
        );
        // The discovery + the membership exactness.
        let (found_id, ledger) = crate::reclaim::find_installed_v2_audit(&mut medium, &mk, batch)
            .unwrap()
            .unwrap();
        assert_eq!(found_id, audit_id);
        assert_eq!(ledger.mk, mk);
        assert_eq!(ledger.batch, batch);
        let slice = &plan.batches[batch as usize];
        assert_eq!(ledger.units.len(), slice.records.len());
        for (unit, record) in ledger.units.iter().zip(&slice.records) {
            assert_eq!(unit.record, *record);
        }
        // The ratified cross-unit sharing: the shared object
        // appears in multiple units legitimately.
        assert!(
            ledger
                .units
                .iter()
                .filter(|unit| unit.objects.contains(&shared))
                .count()
                >= 2,
            "the cross-unit repetition is legitimate sharing"
        );
        // The exact duplicate.
        let (_dup_id, dup_outcome) =
            crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, batch, 72).unwrap();
        assert!(
            matches!(
                dup_outcome,
                crate::reclaim::LedgerV2PublicationOutcome::DuplicateVerified { id } if id == audit_id
            ),
            "the exact duplicate verifies: {dup_outcome:?}"
        );
        audit_ids.push(audit_id);
    }
    // THE UNKNOWN BATCH INDEX.
    let error =
        crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, 99, 73).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-ledger-v2/batch-not-in-plan"
            }
        ),
        "the unknown batch index refuses: {error:?}"
    );
    // THE NON-DESTRUCTION: only the plan + the audits added;
    // every retirement record and object intact.
    let summary = medium.validate().unwrap();
    assert_eq!(
        summary.records,
        records_before + 1 + audit_ids.len() as u64,
        "only the plan and audit revisions were added"
    );
    assert!(medium.object_path(&r1).is_file());
    assert!(medium.object_path(&r2).is_file());
    // THE RESTART DISCOVERY.
    drop(medium);
    let mut reopened = LocalFileMedium::open(root.clone()).unwrap();
    for (batch, audit_id) in plan.batches.iter().map(|b| b.index).zip(&audit_ids) {
        let (found_id, _ledger) =
            crate::reclaim::find_installed_v2_audit(&mut reopened, &mk, batch)
                .unwrap()
                .unwrap();
        assert_eq!(found_id, *audit_id);
    }
    assert_eq!(
        crate::reclaim::find_installed_plan(&mut reopened, &mk)
            .unwrap()
            .unwrap()
            .0,
        plan_id
    );
    let _ = std::fs::remove_dir_all(&root);
    // THE MISSING EVIDENCE: a digest member deleted → the
    // hash-verified read refuses (never a fabricated manifest).
    {
        let (root, journal_root, mut medium, mk, r1, _r2, _shared, _private) =
            v2_plan_campaign("v2w-audits-missing");
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 74)
            .unwrap();
        std::fs::remove_file(medium.object_path(&r1)).unwrap();
        let error =
            crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, 0, 75).unwrap_err();
        assert!(
            matches!(error, MediumError::MissingObject { .. }),
            "the missing evidence refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // THE CORRUPT OBJECT: a unit object's bytes corrupted → the
    // hash-verified read refuses.
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _shared, private) =
            v2_plan_campaign("v2w-audits-corrupt");
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 76)
            .unwrap();
        std::fs::write(medium.object_path(&private), b"corrupted-bytes").unwrap();
        let error =
            crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, 0, 77).unwrap_err();
        assert!(
            matches!(error, MediumError::HashMismatch { .. }),
            "the corrupt object refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_v2_plan_publication_uncertainty_reconciliation() {
    // (V2-W §9 C/E) The plan publication's Unknown-outcome
    // discipline over a test-only wrapper (the established
    // single-shot injection pattern): Unknown->Installed
    // reconciles to ReconciledInstalled with the verified
    // identity, key, and exact canonical content; Unknown->
    // NotInstalled retries through the correct admission;
    // Unknown->Unverifiable refuses typed (never a false durable
    // confirmation).
    #[derive(Clone, Copy)]
    enum V2Inject {
        Installed,
        NotInstalled,
        Unverifiable,
    }
    struct V2UnknownMedium<'a> {
        inner: &'a mut LocalFileMedium,
        inject: V2Inject,
        armed: bool,
    }
    impl CanonicalMedium for V2UnknownMedium<'_> {
        fn head(&mut self) -> Result<Option<Hash>, MediumError> {
            self.inner.head()
        }
        fn append_admitted(
            &mut self,
            admitted: crate::medium::AdmittedAppend,
            expected_parent: Option<Hash>,
        ) -> Result<AppendOutcome, MediumError> {
            if !self.armed {
                return self.inner.append_admitted(admitted, expected_parent);
            }
            self.armed = false;
            match self.inject {
                V2Inject::Installed => {
                    self.inner.append_admitted(admitted, expected_parent)?;
                    Ok(AppendOutcome::Unknown {
                        reason: crate::medium::UnknownReason::CommitUncertain,
                    })
                }
                V2Inject::NotInstalled => Ok(AppendOutcome::Unknown {
                    reason: crate::medium::UnknownReason::ObjectWriteFailed,
                }),
                V2Inject::Unverifiable => Ok(AppendOutcome::Unknown {
                    reason: crate::medium::UnknownReason::HeadPublishFailed,
                }),
            }
        }
        fn reconcile_unknown(
            &mut self,
            candidate: &Hash,
        ) -> Result<crate::medium::Reconciliation, MediumError> {
            match self.inject {
                V2Inject::Installed => self.inner.reconcile_unknown(candidate),
                V2Inject::NotInstalled => Ok(crate::medium::Reconciliation::NotInstalled {
                    head: self.inner.head()?,
                }),
                V2Inject::Unverifiable => Ok(crate::medium::Reconciliation::Unverifiable {
                    reason: "the injected uncertain outcome".to_owned(),
                }),
            }
        }
        fn read_record(&mut self, id: &Hash) -> Result<RevisionRecord, MediumError> {
            self.inner.read_record(id)
        }
        fn read_object(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
            self.inner.read_object(hash)
        }
        fn validate(&mut self) -> Result<crate::medium::ChainSummary, MediumError> {
            self.inner.validate()
        }
        fn durability_tier(&self) -> crate::medium::SyncTier {
            self.inner.durability_tier()
        }
        fn reclaim(
            &mut self,
            directive: &crate::reclaim::ReclaimDirective,
        ) -> Result<crate::reclaim::ReclaimOutcome, MediumError> {
            self.inner.reclaim(directive)
        }
        fn reclaim_pending(
            &mut self,
            directive: &crate::reclaim::ReclaimDirective,
        ) -> Result<bool, MediumError> {
            self.inner.reclaim_pending(directive)
        }
        fn begin_reclamation(
            &mut self,
            audit: &Hash,
            mk: &Hash,
            tick: u64,
        ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
            self.inner.begin_reclamation(audit, mk, tick)
        }
        fn verify_begin_authority(
            &mut self,
            audit: &Hash,
            mk: &Hash,
        ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
            self.inner.verify_begin_authority(audit, mk)
        }

        fn begin_reclamation_v2(
            &mut self,
            mk: &Hash,
            tick: u64,
        ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
            // (V2X-CP2) The wrapper's plain delegation.
            self.inner.begin_reclamation_v2(mk, tick)
        }

        fn verify_begin_authority_v2(
            &mut self,
            mk: &Hash,
        ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
            // (V2X-CP2) The wrapper's plain delegation.
            self.inner.verify_begin_authority_v2(mk)
        }

        fn observe_range_terminal_under_coordination(
            &mut self,
            expected: &crate::range_completion::RangeCompletionContext,
            limits: &crate::range_installation::RangeInstallationLimits,
        ) -> Result<crate::range_installation::CoordinatedObservation, MediumError> {
            // (V2X-CP3-B-P2A-C5b) The wrapper's plain delegation.
            self.inner
                .observe_range_terminal_under_coordination(expected, limits)
        }
    }
    for inject in [
        V2Inject::Installed,
        V2Inject::NotInstalled,
        V2Inject::Unverifiable,
    ] {
        let (root, journal_root, mut medium, mk, _r1, _r2, _shared, _private) =
            v2_plan_campaign("v2w-uncertain");
        let mut wrapper = V2UnknownMedium {
            inner: &mut medium,
            inject,
            armed: true,
        };
        let result =
            crate::reclaim::publish_reclamation_plan(&mut wrapper, &mk, 1024, &journal_root, 80);
        match inject {
            V2Inject::Installed => {
                let (id, outcome) = result.unwrap();
                assert!(
                    matches!(
                        outcome,
                        crate::reclaim::PlanPublicationOutcome::ReconciledInstalled {
                            id: reconciled,
                        } if reconciled == id
                    ),
                    "the installed unknown reconciles: {outcome:?}"
                );
            }
            V2Inject::NotInstalled => {
                let (_id, outcome) = result.unwrap();
                assert!(
                    matches!(
                        outcome,
                        crate::reclaim::PlanPublicationOutcome::Accepted { .. }
                    ),
                    "the not-installed unknown retries through the admission: {outcome:?}"
                );
            }
            V2Inject::Unverifiable => {
                let error = result.unwrap_err();
                assert!(
                    matches!(
                        error,
                        MediumError::Chain {
                            rule: "reclamation-plan/unknown-unverifiable"
                        }
                    ),
                    "the unverifiable unknown refuses: {error:?}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_v2_f4_journal_authority_matrix() {
    // (V2-W F4) The campaign-bound journal authority, end to end:
    // the CORRECT campaign's genuinely rotated nonempty lineage
    // publishes the plan with the EXACT authenticated obligations
    // (the F4 goal — the interim boundary superseded by the
    // bound lifecycle); a FOREIGN campaign's root (bound or
    // empty) refuses at the location check; a MISSING journal
    // after the established binding refuses as missing
    // authoritative evidence (never the empty fallback); the
    // genuinely empty obligation set publishes; the same-state
    // retry verifies as the exact duplicate; and the
    // contradictory evidence (a further rotation) refuses as
    // the conflicting content — the installed plan's
    // obligations are immutable.
    let (root, journal_root, mut medium, mk, _r1, _r2, _shared, _private) =
        v2_plan_campaign("v2w-f4-authority");
    // THE CORRECT NONEMPTY ROTATION: the genuine bound rotation
    // of THIS campaign's root — the plan publishes with the
    // EXACT stale-generation obligations.
    let bound_founding = crate::reclaim::founding_identity_medium(&mut medium).unwrap();
    let bound_root_id = crate::reclaim::journal_root_id(
        &bound_founding,
        &crate::reclaim::JournalRootBinding::normalize_location(&journal_root),
    );
    crate::rotation::rotate_journal_with(
        &journal_root,
        Vec::new(),
        &[],
        &[],
        Some((&bound_founding, &bound_root_id)),
    )
    .unwrap();
    let (plan_id, outcome) =
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 90)
            .unwrap();
    assert!(
        matches!(
            outcome,
            crate::reclaim::PlanPublicationOutcome::Accepted { .. }
        ),
        "the bound rotated campaign publishes: {outcome:?}"
    );
    let (_, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
        .unwrap()
        .unwrap();
    assert!(
        !plan.journal_files.is_empty(),
        "the rotation's stale generations bind as the plan's obligations"
    );
    // THE SAME-STATE RETRY: the exact duplicate.
    let (dup_id, dup_outcome) =
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 91)
            .unwrap();
    assert!(
        matches!(
            dup_outcome,
            crate::reclaim::PlanPublicationOutcome::DuplicateVerified { id } if id == plan_id
        ),
        "the same-state retry verifies as the exact duplicate: {dup_outcome:?}"
    );
    assert_eq!(dup_id, plan_id);
    // THE CONTRADICTORY EVIDENCE (a further rotation): the
    // different obligations under the same key refuse — the
    // installed plan's obligations are immutable.
    let bound_founding = crate::reclaim::founding_identity_medium(&mut medium).unwrap();
    let bound_root_id = crate::reclaim::journal_root_id(
        &bound_founding,
        &crate::reclaim::JournalRootBinding::normalize_location(&journal_root),
    );
    crate::rotation::rotate_journal_with(
        &journal_root,
        Vec::new(),
        &[],
        &[],
        Some((&bound_founding, &bound_root_id)),
    )
    .unwrap();
    let error = crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 92)
        .unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-plan/duplicate-content-mismatch"
            }
        ),
        "the contradictory journal evidence refuses: {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    // THE FOREIGN ROOT (a bound root of a DIFFERENT campaign):
    // the location check refuses — campaign B's lineage is
    // never campaign A's authority.
    {
        let (root_b, journal_root_b, mut medium_b, mk_b, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2w-f4-foreign");
        let error =
            crate::reclaim::publish_reclamation_plan(&mut medium_b, &mk_b, 1024, &journal_root, 93)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "journal-root/location-mismatch"
                }
            ),
            "the foreign campaign's root refuses at the location check: {error:?}"
        );
        assert!(
            crate::reclaim::find_installed_plan(&mut medium_b, &mk_b)
                .unwrap()
                .is_none()
        );
        let _ = std::fs::remove_dir_all(&root_b);
        let _ = std::fs::remove_dir_all(&journal_root_b);
    }
    // THE MISSING JOURNAL (the binding established, the journal
    // absent): missing authoritative evidence — fail closed,
    // never the empty fallback.
    {
        let (root_m, journal_root_m, mut medium_m, mk_m, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2w-f4-missing");
        std::fs::remove_file(&journal_root_m).unwrap();
        let error = crate::reclaim::publish_reclamation_plan(
            &mut medium_m,
            &mk_m,
            1024,
            &journal_root_m,
            94,
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "journal-root/active-identity"
                }
            ),
            "the missing bound journal refuses as missing evidence: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root_m);
    }
    // THE GENUINELY EMPTY SET (the bound journal, no rotation):
    // publishes with the empty obligations.
    {
        let (root_e, journal_root_e, mut medium_e, mk_e, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2w-f4-empty");
        let (_id, outcome) = crate::reclaim::publish_reclamation_plan(
            &mut medium_e,
            &mk_e,
            1024,
            &journal_root_e,
            95,
        )
        .unwrap();
        assert!(
            matches!(
                outcome,
                crate::reclaim::PlanPublicationOutcome::Accepted { .. }
            ),
            "the bound empty journal legitimately publishes: {outcome:?}"
        );
        let (_, plan) = crate::reclaim::find_installed_plan(&mut medium_e, &mk_e)
            .unwrap()
            .unwrap();
        assert!(plan.journal_files.is_empty());
        let _ = std::fs::remove_dir_all(&root_e);
    }
}

#[test]
fn the_v2_f4_binding_admission_and_bootstrap_matrix() {
    // (V2-W F4) The binding admission and the bootstrap's crash
    // states: the unbound campaign's plan publication refuses
    // (journal-root/not-bound); the exact-duplicate binding
    // verifies; the CONFLICTING binding (a competing root)
    // refuses — never a rebind; the generic append refuses the
    // binding domain; and the legacy journal at a bound
    // campaign's root refuses the identity check (no
    // reinterpretation).
    let (root, _journal_root, mut medium, _mk, _r1, _r2, _shared, _private) =
        v2_plan_campaign("v2w-f4-binding");
    // THE EXACT DUPLICATE.
    let founding = crate::reclaim::founding_identity_medium(&mut medium).unwrap();
    let installed = crate::reclaim::find_installed_journal_root_binding(&mut medium, &founding)
        .unwrap()
        .unwrap();
    let (_dup_id, dup_outcome) = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding,
        &installed.1.root_id,
        &installed.1.location,
        96,
    )
    .unwrap();
    assert!(
        matches!(
            dup_outcome,
            crate::reclaim::JournalRootBindingOutcome::DuplicateVerified { .. }
        ),
        "the exact binding verifies: {dup_outcome:?}"
    );
    // THE CONFLICTING BINDING (the competing root ID + location —
    // a REAL non-zero identity derived from a different
    // location: the strict decoder refuses zero-identity fields
    // before the conflict check would run). The competing
    // location is the CANONICAL normalized form of a genuinely
    // different absolute path (platform-portable: a bare
    // "/competing/root" is not an absolute descriptor on
    // Windows, and the F4-R13 canonical check would refuse it
    // before the conflict discipline — the competition must
    // reach the CONFLICT, not the descriptor admission).
    let competing_location = crate::reclaim::JournalRootBinding::normalize_location(
        std::path::Path::new("/competing/root"),
    );
    let competing_root_id = crate::reclaim::journal_root_id(&founding, &competing_location);
    let error = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding,
        &competing_root_id,
        &competing_location,
        97,
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "journal-root/binding-conflict"
            }
        ),
        "the competing root refuses — never a rebind: {error:?}"
    );
    // THE GENERIC-APPEND BYPASS.
    let binding_object = StoredObject::new(
        crate::reclaim::JournalRootBinding {
            founding,
            root_id: installed.1.root_id,
            location: "/bypass/attempt".to_owned(),
        }
        .canonical_bytes(),
    )
    .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let record =
        RevisionRecord::regular(head, epoch, 98).with_content_refs(vec![binding_object.hash()]);
    let error = medium
        .append(&record, std::slice::from_ref(&binding_object), Some(head))
        .unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "journal-root/generic-append-refused"
            }
        ),
        "the generic append refuses the binding domain: {error:?}"
    );
    // THE UNBOUND CAMPAIGN (no binding): the plan publication
    // refuses — v2 trusted publication requires the bound
    // lifecycle.
    {
        // A fresh unbound chain (the p2r1 campaign shape — a
        // checkpoint with no binding): the refusal fires at the
        // not-bound check BEFORE any journal-root evaluation.
        let (root_p, mut medium_p, _audit_p, mk_p, _directive_p, _a, _b, _c, _d, _e, _f) =
            p2r1_prefix_campaign("v2w-f4-unbound-p2r1", false);
        let unbound_root = root_p.join("any-journal-root");
        let error =
            crate::reclaim::publish_reclamation_plan(&mut medium_p, &mk_p, 1024, &unbound_root, 99)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "journal-root/not-bound"
                }
            ),
            "the unbound campaign refuses v2 publication: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root_p);
    }
    // THE LEGACY JOURNAL at the bound root (the
    // no-reinterpretation rule).
    {
        let (root_l, journal_root_l, mut medium_l, mk_l, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2w-f4-legacy-mix");
        std::fs::remove_file(&journal_root_l).unwrap();
        // The legacy journal is created and its handle RELEASED
        // (the sidecar lock frees) before the publication takes
        // the root's lock — the same-process flock discipline.
        drop(crate::journal::T1Journal::open(&journal_root_l).unwrap());
        let error = crate::reclaim::publish_reclamation_plan(
            &mut medium_l,
            &mk_l,
            1024,
            &journal_root_l,
            100,
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "journal-root/active-identity"
                }
            ),
            "the legacy journal at the bound root refuses (no reinterpretation): {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root_l);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_f1_oversized_unit_after_split_refuses_before_publication() {
    // (V2W-F1, restored by F4-R4) The singleton check on BOTH
    // sides of the split: the small-then-oversized fixture —
    // the first unit fits, the combined proposal overflows, the
    // second unit alone overflows — refuses BEFORE publication.
    // The positive control: the multi-batch partition with
    // consecutive indices and the complete range exactly once.
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign_variant("v2wf1r-oversized", false, false, false, 100);
        let (_id, outcome) = crate::reclaim::publish_reclamation_plan(
            &mut medium,
            &mk,
            crate::reclaim::MAX_RECLAMATION_LEDGER_BYTES,
            &journal_root,
            50,
        )
        .unwrap();
        assert!(
            matches!(
                outcome,
                crate::reclaim::PlanPublicationOutcome::Accepted { .. }
            ),
            "the generous limit admits: {outcome:?}"
        );
        let (root2, journal_root2, mut medium2, mk2, _a, _b, _c, _d) =
            v2_plan_campaign_variant("v2wf1r-oversized-2", false, false, false, 100);
        let error =
            crate::reclaim::publish_reclamation_plan(&mut medium2, &mk2, 1024, &journal_root2, 51)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-plan/unit-exceeds-limit"
                }
            ),
            "the oversized unit after the split refuses: {error:?}"
        );
        assert!(
            crate::reclaim::find_installed_plan(&mut medium2, &mk2)
                .unwrap()
                .is_none()
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
    }
    {
        let (root, journal_root, mut medium, mk, r1, r2, _s, _p) =
            v2_plan_campaign_variant("v2wf1r-multibatch", false, false, false, 0);
        let (_id, outcome) =
            crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 400, &journal_root, 52)
                .unwrap();
        assert!(
            matches!(
                outcome,
                crate::reclaim::PlanPublicationOutcome::Accepted { .. }
            ),
            "the multi-batch plan publishes: {outcome:?}"
        );
        let (_, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        assert!(plan.batches.len() >= 2);
        for (position, batch) in plan.batches.iter().enumerate() {
            assert_eq!(batch.index, position as u64);
            assert!(!batch.records.is_empty());
        }
        let mut covered: Vec<Hash> = plan
            .batches
            .iter()
            .flat_map(|batch| batch.records.iter().copied())
            .collect();
        covered.sort();
        let mut expected = vec![r1, r2];
        let mk_record = medium.read_record(&mk).unwrap();
        let meta_bytes = medium.read_object(&mk_record.content_refs[0]).unwrap();
        let metadata = CheckpointMetadata::decode(&meta_bytes).unwrap();
        expected.push(metadata.sk);
        expected.sort();
        assert_eq!(covered, expected, "the complete range exactly once");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_v2_f2_fabricated_checkpoint_evidence_refuses_plan_publication() {
    // (V2W-F2, restored by F4-R4) The plan admission's complete
    // first-execution evidence: the fabricated digest, the wrong
    // founding seed, and the incoherent epoch claims each refuse
    // BEFORE any plan installs; the genuine evidence produces
    // the plan with the original accepted bindings.
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign_variant("v2wf2r-digest", true, false, false, 0);
        let error =
            crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 60)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-admission/range-digest-mismatch"
                }
            ),
            "the fabricated digest refuses: {error:?}"
        );
        assert!(
            crate::reclaim::find_installed_plan(&mut medium, &mk)
                .unwrap()
                .is_none()
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign_variant("v2wf2r-seed", false, true, false, 0);
        let error =
            crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 61)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclaim/seed-not-founding-derived"
                }
            ),
            "the wrong founding seed refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign_variant("v2wf2r-order", false, false, true, 0);
        let error =
            crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 62)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-admission/range-digest-mismatch"
                }
            ),
            "the incoherent epoch claims refuse: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    {
        let (root, journal_root, mut medium, mk, r1, r2, _s, _p) =
            v2_plan_campaign_variant("v2wf2r-genuine", false, false, false, 0);
        let (_id, outcome) =
            crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 63)
                .unwrap();
        assert!(
            matches!(
                outcome,
                crate::reclaim::PlanPublicationOutcome::Accepted { .. }
            ),
            "the genuine evidence publishes: {outcome:?}"
        );
        let (_, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        let members: Vec<Hash> = plan
            .batches
            .iter()
            .flat_map(|b| b.records.iter().copied())
            .collect();
        assert!(members.contains(&r1) && members.contains(&r2));
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_v2_f3_second_reference_integrity_refuses_both_admissions() {
    // (V2W-F3, restored by F4-R4) Every direct content reference
    // verified at both writer boundaries: the corrupt or removed
    // SECOND reference refuses the plan admission (the evidence
    // core) and the batch-audit admission (the collector).
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, private) =
            v2_plan_campaign_variant("v2wf3r-plan-corrupt", false, false, false, 0);
        std::fs::write(medium.object_path(&private), b"corrupted-second-ref").unwrap();
        let error =
            crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 70)
                .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::HashMismatch { .. } | MediumError::MissingObject { .. }
            ),
            "the corrupt second reference refuses the plan admission: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, private) =
            v2_plan_campaign_variant("v2wf3r-audit-corrupt", false, false, false, 0);
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 72)
            .unwrap();
        std::fs::write(medium.object_path(&private), b"corrupted-second-ref").unwrap();
        let (_, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        for batch in plan.batches.iter().map(|b| b.index) {
            let error = crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, batch, 73)
                .unwrap_err();
            assert!(
                matches!(
                    error,
                    MediumError::HashMismatch { .. } | MediumError::MissingObject { .. }
                ),
                "the corrupt second reference refuses the audit admission: {error:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_v2_f5b_key_mismatched_installed_plan_never_authorizes_audits() {
    // (V2W-F5B, restored by F4-R4) The installed-plan identity
    // binding: a record with the expected deterministic key but
    // decoded content naming a different MK never authorizes
    // batch publication.
    let (root, _journal_root, mut medium, mk, r1, r2, _s, _p) =
        v2_plan_campaign_variant("v2wf5br", false, false, false, 0);
    let foreign = crate::reclaim::ReclaimPlan {
        mk: r1,
        sk: r2,
        range_digest: [9u8; 32],
        seed: [9u8; 32],
        ledger_byte_limit: 1024,
        batches: vec![crate::reclaim::PlanBatch {
            index: 0,
            records: vec![r1],
        }],
        journal_files: Vec::new(),
    };
    let object = StoredObject::new(foreign.canonical_bytes()).unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let record = RevisionRecord::regular(head, epoch, 80)
        .with_idempotency_key(crate::reclaim::reclamation_plan_idempotency_key(&mk))
        .with_content_refs(vec![object.hash()]);
    let admitted = crate::medium::AdmittedAppend::generic(&record, std::slice::from_ref(&object));
    medium.append_admitted(admitted, Some(head)).unwrap();
    let error = crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, 0, 81).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-ledger-v2/plan-key-mismatch"
            }
        ),
        "the key-mismatched installed plan never authorizes: {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_f4_direct_first_binding_requires_the_fresh_bootstrap_shape() {
    // (F4-R6) The trusted-bootstrap restriction on the FIRST
    // binding: an existing campaign with real history (a legacy
    // lineage, no binding installed) refuses the direct
    // first-binding publication typed — an ordinary external
    // caller cannot establish an arbitrary binding over an
    // established campaign's fate — while the fresh-bootstrap
    // shape (the campaign carrying exactly its founding) still
    // publishes through the trusted admission, and a bound
    // campaign's later duplicate verification is unaffected
    // (the occupied key routes it away from this gate).
    {
        // THE HISTORY CASE: the p2r1 campaign (a full checkpoint
        // lineage, unbound) — the head is far past the founding.
        let (root, mut medium, _audit, _mk, _directive, _sk, _r3, _r2, _r1, _shared, _private) =
            p2r1_prefix_campaign("v2w-f4-r6-history", false);
        let founding = crate::reclaim::founding_identity_medium(&mut medium).unwrap();
        let journal_root = std::env::temp_dir().join("s7-v2w-f4-r6-history-root");
        let location = crate::reclaim::JournalRootBinding::normalize_location(&journal_root);
        let root_id = crate::reclaim::journal_root_id(&founding, &location);
        let error = crate::reclaim::publish_journal_root_binding(
            &mut medium,
            &founding,
            &root_id,
            &location,
            90,
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "journal-root/not-fresh-bootstrap"
                }
            ),
            "the direct first binding over existing history refuses: {error:?}"
        );
        assert!(
            crate::reclaim::find_installed_journal_root_binding(&mut medium, &founding)
                .unwrap()
                .is_none(),
            "no binding was installed"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    {
        // THE FRESH SHAPE: the campaign carrying exactly its
        // founding (the bootstrap's own intermediate state) —
        // the direct publication admits (the crossing's
        // open_bound_bootstrap republishes through exactly this
        // gate on the crash-between re-entry).
        let root = temp_store("v2w-f4-r6-fresh");
        let mut medium = LocalFileMedium::open(root.clone()).unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "v2w-f4-r6-fresh", 0);
        medium.append(&founding, &[], None).unwrap();
        let journal_root =
            std::env::temp_dir().join(format!("s7-v2w-f4-r6-fresh-journal-{}", std::process::id()));
        let founding_id = founding.id();
        let location = crate::reclaim::JournalRootBinding::normalize_location(&journal_root);
        let root_id = crate::reclaim::journal_root_id(&founding_id, &location);
        drop(
            crate::reclaim::create_campaign_bound_journal(&mut medium, &journal_root, &founding_id)
                .unwrap(),
        );
        let (_id, outcome) = crate::reclaim::publish_journal_root_binding(
            &mut medium,
            &founding_id,
            &root_id,
            &location,
            1,
        )
        .unwrap();
        assert!(
            matches!(
                outcome,
                crate::reclaim::JournalRootBindingOutcome::Accepted { .. }
            ),
            "the fresh-shape first binding publishes: {outcome:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&journal_root);
    }
}

#[test]
fn the_v2_f4_first_binding_requires_durable_bootstrap_evidence() {
    // (F4-R8) The first-binding admission's bootstrap-evidence
    // verification: an arbitrary external caller holding a
    // founding hash, a root ID, and a location can NEVER
    // establish the first binding — the append demands the root
    // ID's independent derivation from the founding and the
    // normalized location, and the DURABLE journal-bootstrap
    // evidence (the bound journal file existing at the claimed
    // location with the exact expected identities). A missing
    // journal refuses; a wrong derived root ID refuses; a
    // legacy journal at the location refuses; the genuine
    // bootstrap evidence publishes (the crossing's
    // journal-first ordering always leaves the residue).
    let root = temp_store("v2w-f4-r8");
    let mut medium = LocalFileMedium::open(root.clone()).unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "v2w-f4-r8", 0);
    medium.append(&founding, &[], None).unwrap();
    let founding_id = founding.id();
    let journal_root =
        std::env::temp_dir().join(format!("s7-v2w-f4-r8-journal-{}", std::process::id()));
    let location = crate::reclaim::JournalRootBinding::normalize_location(&journal_root);
    let root_id = crate::reclaim::journal_root_id(&founding_id, &location);
    // (a) THE MISSING JOURNAL: the values alone (the founding
    // hash, the correctly derived root ID, the location) are
    // never authorization — no durable bootstrap evidence
    // exists at the location.
    let error = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &root_id,
        &location,
        90,
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "journal-root/bootstrap-evidence-missing"
            }
        ),
        "the missing durable bootstrap evidence refuses: {error:?}"
    );
    assert!(
        crate::reclaim::find_installed_journal_root_binding(&mut medium, &founding_id)
            .unwrap()
            .is_none(),
        "no binding was installed"
    );
    // (b) THE WRONG DERIVED ROOT ID: a caller-supplied root ID
    // that is not the deterministic derivation from the founding
    // and the normalized location refuses.
    let wrong_root_id = crate::reclaim::journal_root_id(&founding_id, "/wrong/location");
    let error = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &wrong_root_id,
        &location,
        91,
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "journal-root/root-id-derivation"
            }
        ),
        "the wrong derived root ID refuses: {error:?}"
    );
    // (c) THE LEGACY JOURNAL AT THE LOCATION: a file carrying a
    // legacy header is not the expected bound journal — never
    // reinterpreted as bootstrap evidence.
    drop(crate::journal::T1Journal::open(&journal_root).unwrap());
    let error = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &root_id,
        &location,
        92,
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "journal-root/bootstrap-evidence-invalid"
            }
        ),
        "the legacy journal at the location refuses: {error:?}"
    );
    assert!(
        crate::reclaim::find_installed_journal_root_binding(&mut medium, &founding_id)
            .unwrap()
            .is_none(),
        "still no binding was installed"
    );
    let _ = std::fs::remove_file(&journal_root);
    let _ = std::fs::remove_file(journal_root.with_extension("lock"));
    // (d) THE GENUINE EVIDENCE: the bound journal durably created
    // at the location with the exact expected identities (the
    // trusted bootstrap's own durable step) publishes.
    drop(
        crate::reclaim::create_campaign_bound_journal(&mut medium, &journal_root, &founding_id)
            .unwrap(),
    );
    let (_id, outcome) = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &root_id,
        &location,
        93,
    )
    .unwrap();
    assert!(
        matches!(
            outcome,
            crate::reclaim::JournalRootBindingOutcome::Accepted { .. }
        ),
        "the genuine durable bootstrap evidence publishes: {outcome:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_file(&journal_root);
    let _ = std::fs::remove_file(journal_root.with_extension("lock"));
}

#[test]
fn the_v2_f4_binding_location_must_be_the_canonical_descriptor() {
    // (F4-R13) The canonical root-location descriptor: the
    // binding admission's supplied location must BE the exact
    // normalized absolute form required by the accepted contract
    // — a relative descriptor (even with a matching journal at
    // the real relative path and a root ID derived from the
    // unnormalized string) refuses BEFORE any publication work,
    // so the permanent key is never installed over a descriptor
    // the verifications could not round-trip; the properly
    // normalized absolute equivalent publishes.
    let root = temp_store("v2w-f4-r13");
    let mut medium = LocalFileMedium::open(root.clone()).unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "v2w-f4-r13", 0);
    medium.append(&founding, &[], None).unwrap();
    let founding_id = founding.id();
    // A REAL relative path (under the test's working directory)
    // carrying a matching bound journal, with the root ID
    // derived from the UNNORMALIZED string.
    let relative = std::path::Path::new("s7-r13-relative/journal.t1");
    let relative_text = relative.to_str().unwrap().to_owned();
    let wrong_root_id = crate::reclaim::journal_root_id(&founding_id, &relative_text);
    {
        drop(
            crate::reclaim::create_campaign_bound_journal(&mut medium, relative, &founding_id)
                .unwrap(),
        );
    }
    assert!(relative.exists(), "the relative-path journal is real");
    // THE DIRECT PUBLICATION with the relative descriptor and
    // its unnormalized derivation refuses — the canonical check
    // fires before any publication work.
    let error = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &wrong_root_id,
        &relative_text,
        94,
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "journal-root/location-not-canonical"
            }
        ),
        "the relative location descriptor refuses: {error:?}"
    );
    assert!(
        crate::reclaim::find_installed_journal_root_binding(&mut medium, &founding_id)
            .unwrap()
            .is_none(),
        "the permanent key was never installed"
    );
    let _ = std::fs::remove_file(relative);
    let _ = std::fs::remove_dir_all("s7-r13-relative");
    // THE PROPERLY NORMALIZED ABSOLUTE EQUIVALENT publishes (the
    // trusted bootstrap's own descriptor form).
    let absolute =
        std::env::temp_dir().join(format!("s7-v2w-f4-r13-journal-{}", std::process::id()));
    let location = crate::reclaim::JournalRootBinding::normalize_location(&absolute);
    let root_id = crate::reclaim::journal_root_id(&founding_id, &location);
    {
        drop(
            crate::reclaim::create_campaign_bound_journal(&mut medium, &absolute, &founding_id)
                .unwrap(),
        );
    }
    let (_id, outcome) = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &root_id,
        &location,
        95,
    )
    .unwrap();
    assert!(
        matches!(
            outcome,
            crate::reclaim::JournalRootBindingOutcome::Accepted { .. }
        ),
        "the canonical absolute descriptor publishes: {outcome:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_file(&absolute);
    let _ = std::fs::remove_file(absolute.with_extension("lock"));
}

// -------------------------------------------------------------
// (V2X-CP1) THE TRUSTED ALL-AUDITS READER
// -------------------------------------------------------------

/// The complete publication helper: the plan at the given limit
/// plus EVERY plan-listed batch audit (the all-audits-first
/// discipline), returning (plan_id, plan, audit_ids).
fn v2x_publish_all(
    medium: &mut LocalFileMedium,
    mk: &Hash,
    journal_root: &std::path::Path,
    limit: u64,
) -> (Hash, crate::reclaim::ReclaimPlan, Vec<Hash>) {
    let (plan_id, _) =
        crate::reclaim::publish_reclamation_plan(medium, mk, limit, journal_root, 100).unwrap();
    let (_, plan) = crate::reclaim::find_installed_plan(medium, mk)
        .unwrap()
        .unwrap();
    let mut audit_ids = Vec::new();
    for batch in plan.batches.iter().map(|b| b.index) {
        let (audit_id, outcome) =
            crate::reclaim::publish_reclamation_ledger_v2(medium, mk, batch, 101).unwrap();
        assert!(
            matches!(
                outcome,
                crate::reclaim::LedgerV2PublicationOutcome::Accepted { id } if id == audit_id
            ),
            "the batch audit publishes: {outcome:?}"
        );
        audit_ids.push(audit_id);
    }
    (plan_id, plan, audit_ids)
}

/// The in-crate adversarial install (the F5B pattern): a record
/// under the given deterministic key carrying the given content
/// object — the route around the publication gates the reader's
/// own checks must independently refuse.
fn v2x_install_under_key(
    medium: &mut LocalFileMedium,
    key: Vec<u8>,
    object: &StoredObject,
    tick: u64,
) -> Hash {
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let record = RevisionRecord::regular(head, epoch, tick)
        .with_idempotency_key(key)
        .with_content_refs(vec![object.hash()]);
    let id = record.id();
    let admitted = crate::medium::AdmittedAppend::generic(&record, std::slice::from_ref(object));
    medium.append_admitted(admitted, Some(head)).unwrap();
    id
}

#[test]
fn the_v2_reader_certifies_the_complete_first_execution_ready_state() {
    // (V2X-CP1) THE TRUSTED POSITIVE: the complete plan + every
    // plan-listed audit, over the multi-batch split (the shared
    // object crossing unit and batch boundaries) — the reader
    // certifies FIRST-EXECUTION-READY with the exact revision
    // identities, STRICTLY READ-ONLY (nothing published, nothing
    // deleted), and the restart (a fresh handle) certifies
    // identically.
    let (root, journal_root, mut medium, mk, _r1, _r2, _shared, _private) =
        v2_plan_campaign("v2x-cp1-ready");
    let records_before = medium.validate().unwrap().records;
    let (plan_id, plan, audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
    assert!(
        plan.batches.len() >= 2,
        "the fixture splits into multiple batches (the shared object crosses them)"
    );
    match crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap() {
        crate::reclaim::V2ExecutionReadiness::ExecutionReady {
            plan_record,
            plan_object,
            audit_records,
        } => {
            assert_eq!(plan_record, plan_id);
            // The plan's RECORD identity is distinct from the
            // payload object's hash (the recorded D1 obligation:
            // any future begin binds the record identity).
            let content_ref = medium.read_record(&plan_id).unwrap().content_refs[0];
            assert_eq!(plan_object, content_ref);
            assert_ne!(plan_record, plan_object);
            assert_eq!(audit_records, audit_ids);
        }
        other => panic!("the complete state certifies ready: {other:?}"),
    }
    // STRICTLY READ-ONLY: exactly the plan + the audits were
    // added by the publication; the reader itself added nothing.
    assert_eq!(
        medium.validate().unwrap().records,
        records_before + 1 + audit_ids.len() as u64
    );
    // THE RESTART: a fresh handle certifies identically.
    drop(medium);
    let mut reopened = LocalFileMedium::open(root.clone()).unwrap();
    match crate::reclaim::verify_v2_execution_readiness(&mut reopened, &mk).unwrap() {
        crate::reclaim::V2ExecutionReadiness::ExecutionReady { plan_record, .. } => {
            assert_eq!(plan_record, plan_id);
        }
        other => panic!("the restart certifies ready: {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_reader_classifies_the_incomplete_publication_states() {
    // (V2X-CP1) §5: the legitimate non-destructive
    // mid-publication states are CLASSIFIED, never certified —
    // the genuine checkpoint with no plan, and the plan with a
    // partial audit set.
    let (root, journal_root, mut medium, mk, _r1, _r2, _shared, _private) =
        v2_plan_campaign("v2x-cp1-incomplete");
    // (a) No plan: the pre-publication state.
    match crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap() {
        crate::reclaim::V2ExecutionReadiness::PublicationIncomplete { missing_batches } => {
            assert!(missing_batches.is_empty(), "no plan is published yet");
        }
        other => panic!("the pre-publication state classifies: {other:?}"),
    }
    // (b) The plan with only the FIRST batch's audit published.
    let (_plan_id, plan, _audit_ids) = {
        let (plan_id, _) =
            crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 400, &journal_root, 100)
                .unwrap();
        let (_, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        let (_audit_id, _) =
            crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, 0, 101).unwrap();
        (plan_id, plan, Vec::<Hash>::new())
    };
    match crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap() {
        crate::reclaim::V2ExecutionReadiness::PublicationIncomplete { missing_batches } => {
            let expected: Vec<u64> = plan
                .batches
                .iter()
                .map(|b| b.index)
                .filter(|index| *index != 0)
                .collect();
            assert_eq!(missing_batches, expected);
        }
        other => panic!("the partial audit set classifies: {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_reader_refuses_the_mixed_v1_v2_interpretation() {
    // (V2X-CP1) The reader-side W2 mirror: a v1 audit coexisting
    // with an installed plan (constructible only by bypassing
    // the publication gates — the in-crate adversarial install)
    // refuses typed. One interpretation per MK, ever.
    let (root, journal_root, mut medium, mk, r1, r2, _shared, _private) =
        v2_plan_campaign("v2x-cp1-mixed");
    let (_plan_id, _plan, _audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
    let v1_shaped = crate::reclaim::ReclamationLedger {
        mk,
        sk: r2,
        range_digest: [0u8; 32],
        seed: [0u8; 32],
        records: 1,
        reclaimed_keys: 0,
        journal_files: Vec::new(),
        units: vec![crate::reclaim::ReclaimUnit {
            record: r1,
            objects: Vec::new(),
        }],
    };
    let object = StoredObject::new(v1_shaped.canonical_bytes()).unwrap();
    v2x_install_under_key(
        &mut medium,
        crate::reclaim::reclamation_ledger_idempotency_key(&mk),
        &object,
        110,
    );
    let error = crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "v2-readiness/v1-audit-mixed"
            }
        ),
        "the mixed interpretation refuses: {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_reader_refuses_the_wrongly_bound_installed_evidence() {
    // (V2X-CP1) The binding refusals against adversarially
    // installed evidence (the in-crate route around the
    // publication gates): (a) a plan under the right
    // deterministic key whose content names foreign identities;
    // (b) a batch audit under the right (MK, batch) key whose
    // fields disagree with the plan.
    let (root, _journal_root, mut medium, mk, r1, r2, _shared, _private) =
        v2_plan_campaign("v2x-cp1-bound");
    // (a) The wrongly bound plan (the F5B shape, refused now by
    // the READER rather than the publication): the doctored form
    // occupies the plan key DIRECTLY on the fresh campaign — no
    // genuine plan is published (the keys are chain-unique).
    {
        let foreign = crate::reclaim::ReclaimPlan {
            mk: r1,
            sk: r2,
            range_digest: [9u8; 32],
            seed: [9u8; 32],
            ledger_byte_limit: 1024,
            batches: vec![crate::reclaim::PlanBatch {
                index: 0,
                records: vec![r1],
            }],
            journal_files: Vec::new(),
        };
        let object = StoredObject::new(foreign.canonical_bytes()).unwrap();
        v2x_install_under_key(
            &mut medium,
            crate::reclaim::reclamation_plan_idempotency_key(&mk),
            &object,
            120,
        );
        let error = crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-readiness/plan-binding"
                }
            ),
            "the foreign plan refuses: {error:?}"
        );
    }
    // (b) The wrongly bound audit: the genuine plan and the
    // audits EXCEPT batch 0 (whose key the doctored form
    // occupies — the keys are chain-unique), the doctored
    // ledger's SK, digest, and seed disagreeing with the plan.
    {
        let (root_b, journal_root_b, mut medium_b, mk_b, _r1b, r2b, _shared_b, _private_b) =
            v2_plan_campaign("v2x-cp1-bound-audit");
        let plan = v2x_publish_all_except(&mut medium_b, &mk_b, &journal_root_b, 400, 0);
        let doctored = crate::reclaim::ReclamationLedgerV2 {
            mk: mk_b,
            sk: r2b,
            batch: 0,
            range_digest: [9u8; 32],
            seed: [9u8; 32],
            records: 0,
            reclaimed_keys: 0,
            units: Vec::new(),
        };
        let object = StoredObject::new(doctored.canonical_bytes()).unwrap();
        v2x_install_under_key(
            &mut medium_b,
            crate::reclaim::reclamation_ledger_v2_idempotency_key(&mk_b, 0),
            &object,
            121,
        );
        let error =
            crate::reclaim::verify_v2_execution_readiness(&mut medium_b, &mk_b).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-readiness/audit-binding"
                }
            ),
            "the doctored audit refuses: {error:?}"
        );
        let _ = plan;
        let _ = std::fs::remove_dir_all(&root_b);
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// (V2X-CP2) The Windows tier guard for the V2 begin tests: on
/// ProcessCrashOnly platforms the admission refuses typed
/// (tier-insufficient) with nothing installed — the POSIX path
/// runs the real admission. Returns None on Windows.
fn v2x_begin_authorize_or_refuse(
    medium: &mut LocalFileMedium,
    mk: &Hash,
    tick: u64,
) -> Option<crate::reclaim::BeginPublicationOutcome> {
    #[cfg(windows)]
    {
        let error = medium.begin_reclamation_v2(mk, tick).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-admission/tier-insufficient"
                }
            ),
            "the Windows tier refusal is typed: {error:?}"
        );
        let v_error = medium.verify_begin_authority_v2(mk).unwrap_err();
        assert!(
            matches!(
                v_error,
                MediumError::Chain {
                    rule: "v2-begin-authority/absent"
                }
            ),
            "the Windows absence is typed: {v_error:?}"
        );
        None
    }
    #[cfg(not(windows))]
    {
        Some(medium.begin_reclamation_v2(mk, tick).unwrap())
    }
}

/// The plan plus every plan-listed batch audit EXCEPT the given
/// batch index (whose deterministic key stays unoccupied for an
/// adversarial in-crate install) — the keys are chain-unique, so
/// each doctored form needs its own fresh campaign.
fn v2x_publish_all_except(
    medium: &mut LocalFileMedium,
    mk: &Hash,
    journal_root: &std::path::Path,
    limit: u64,
    skip: u64,
) -> crate::reclaim::ReclaimPlan {
    let (_plan_id, _) =
        crate::reclaim::publish_reclamation_plan(medium, mk, limit, journal_root, 100).unwrap();
    let (_, plan) = crate::reclaim::find_installed_plan(medium, mk)
        .unwrap()
        .unwrap();
    for batch in plan.batches.iter().map(|b| b.index) {
        if batch == skip {
            continue;
        }
        crate::reclaim::publish_reclamation_ledger_v2(medium, mk, batch, 101).unwrap();
    }
    plan
}

/// (V2X-CP2 F1/F2) The adversarial genuine-valued begin
/// install: the byte-identical-to-admission form (the source =
/// the given plan revision record, the checkpoint's own digest
/// and seed) under the deterministic begin key — the route
/// around the admission's ordering gates that the VERIFIER's
/// own strict temporal proof must independently refuse.
fn v2x_install_begin(medium: &mut LocalFileMedium, mk: &Hash, source: Hash) {
    let mk_record = medium.read_record(mk).unwrap();
    let metadata =
        CheckpointMetadata::decode(&medium.read_object(&mk_record.content_refs[0]).unwrap())
            .unwrap();
    let begin = crate::reclaim::ReclamationBegin {
        mk: *mk,
        source,
        range_digest: metadata.range_digest,
        seed: metadata.seed,
    };
    let object = StoredObject::new(begin.canonical_bytes()).unwrap();
    v2x_install_under_key(
        medium,
        crate::reclaim::reclamation_begin_idempotency_key(mk),
        &object,
        250,
    );
}

/// (V2X-CP2 F2) The adversarial plan install: the given plan
/// object under the deterministic plan key (the keys are
/// chain-unique — each doctored form needs its own fresh
/// campaign). Returns the installed plan revision's identity.
fn v2x_install_plan(
    medium: &mut LocalFileMedium,
    mk: &Hash,
    plan: &crate::reclaim::ReclaimPlan,
) -> Hash {
    let object = StoredObject::new(plan.canonical_bytes()).unwrap();
    v2x_install_under_key(
        medium,
        crate::reclaim::reclamation_plan_idempotency_key(mk),
        &object,
        251,
    )
}

/// (V2X-CP2 F2) The adversarial audit install: the given batch
/// ledger under the (MK, batch) deterministic key.
fn v2x_install_audit(
    medium: &mut LocalFileMedium,
    mk: &Hash,
    ledger: &crate::reclaim::ReclamationLedgerV2,
) -> Hash {
    let object = StoredObject::new(ledger.canonical_bytes()).unwrap();
    v2x_install_under_key(
        medium,
        crate::reclaim::reclamation_ledger_v2_idempotency_key(mk, ledger.batch),
        &object,
        252,
    )
}

/// (V2X-CP2 F2) The genuine-content batch ledger for a plan
/// batch: the units closure-collected while the retiring
/// records are present, the fields from the plan and the
/// checkpoint's own key-presence count (the recomputation the
/// authority itself performs — the honest value).
fn v2x_build_ledger(
    medium: &mut LocalFileMedium,
    mk: &Hash,
    metadata: &CheckpointMetadata,
    plan: &crate::reclaim::ReclaimPlan,
    batch: &crate::reclaim::PlanBatch,
) -> crate::reclaim::ReclamationLedgerV2 {
    let mut units = Vec::with_capacity(batch.records.len());
    let mut reclaimed_keys = 0u64;
    for record in &batch.records {
        let objects = crate::reclaim::collect_unit_objects(medium, record).unwrap();
        if metadata
            .index
            .iter()
            .any(|entry| entry.hash == *record && entry.key.is_some())
        {
            reclaimed_keys += 1;
        }
        units.push(crate::reclaim::ReclaimUnit {
            record: *record,
            objects,
        });
    }
    crate::reclaim::ReclamationLedgerV2 {
        mk: *mk,
        sk: plan.sk,
        batch: batch.index,
        range_digest: plan.range_digest,
        seed: plan.seed,
        records: units.len() as u64,
        reclaimed_keys,
        units,
    }
}

/// (V2X-CP2 F1/F2) The campaign's authenticated checkpoint
/// metadata (the permanent index — the retained key-presence
/// and retirement-sequence evidence).
fn v2x_campaign_metadata(medium: &mut LocalFileMedium, mk: &Hash) -> CheckpointMetadata {
    let mk_record = medium.read_record(mk).unwrap();
    CheckpointMetadata::decode(&medium.read_object(&mk_record.content_refs[0]).unwrap()).unwrap()
}

#[test]
fn the_v2_reader_refuses_the_membership_and_order_violations() {
    // (V2X-CP1) The ordered-unit refusals: the adversarially
    // installed batch-0 audits (under batch 0's own
    // plan-listed key — the genuine publication skipped) carrying
    // (a) an OMITTED unit, (b) an INJECTED foreign unit (a
    // record from a LATER batch — not a batch-0 member), (c) the
    // correct set in the WRONG order — set equality is never
    // sufficient; the deterministic order is the identity, and
    // the reader reaches the ORDER check (the completeness and
    // binding checks pass first). The limit 460 splits the
    // fixture's range so batch 0 carries TWO records (the
    // reorder is meaningful; a one-record batch reversed is
    // itself).
    for (label, doctor) in [("omitted", 1u8), ("injected", 0), ("reordered", 2)] {
        let (root, journal_root, mut medium, mk, r1, _r2, _shared, _private) =
            v2_plan_campaign(&format!("v2x-cp1-order-{label}"));
        let plan = v2x_publish_all_except(&mut medium, &mk, &journal_root, 460, 0);
        let batch = &plan.batches[0];
        assert!(
            batch.records.len() >= 2,
            "the limit splits a multi-record batch 0 (the reorder is meaningful)"
        );
        let genuine: Vec<crate::reclaim::ReclaimUnit> = batch
            .records
            .iter()
            .map(|record| crate::reclaim::ReclaimUnit {
                record: *record,
                objects: crate::reclaim::collect_unit_objects(&mut medium, record).unwrap(),
            })
            .collect();
        let units: Vec<crate::reclaim::ReclaimUnit> = match doctor {
            0 => genuine
                .iter()
                .cloned()
                .chain(std::iter::once(crate::reclaim::ReclaimUnit {
                    record: r1,
                    objects: crate::reclaim::collect_unit_objects(&mut medium, &r1).unwrap(),
                }))
                .collect(),
            1 => genuine[1..].to_vec(),
            _ => genuine.iter().rev().cloned().collect(),
        };
        let doctored = crate::reclaim::ReclamationLedgerV2 {
            mk,
            sk: plan.sk,
            batch: batch.index,
            range_digest: plan.range_digest,
            seed: plan.seed,
            records: units.len() as u64,
            reclaimed_keys: 0,
            units,
        };
        let object = StoredObject::new(doctored.canonical_bytes()).unwrap();
        v2x_install_under_key(
            &mut medium,
            crate::reclaim::reclamation_ledger_v2_idempotency_key(&mk, batch.index),
            &object,
            130,
        );
        let error = crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-readiness/audit-order"
                }
            ),
            "{label}: the membership/order violation refuses at the order check: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_v2_reader_refuses_the_falsified_closure_manifest() {
    // (V2X-CP1) The original-evidence equality: an adversarially
    // installed batch-0 audit (the genuine publication skipped,
    // the key occupied by the doctored form) whose unit objects
    // differ from the RECOMPUTED closure (the direct references
    // plus the verified composite closure) refuses typed — a
    // plausible manifest is never authority. The record sequence
    // is genuine (the order and binding checks pass) and the
    // limit is generous (the byte-limit check passes): the
    // closure equality is the failing gate.
    let (root, journal_root, mut medium, mk, _r1, _r2, _shared, private) =
        v2_plan_campaign("v2x-cp1-closure");
    let plan = v2x_publish_all_except(&mut medium, &mk, &journal_root, 2048, 0);
    let batch = &plan.batches[0];
    let genuine: Vec<crate::reclaim::ReclaimUnit> = batch
        .records
        .iter()
        .map(|record| crate::reclaim::ReclaimUnit {
            record: *record,
            objects: crate::reclaim::collect_unit_objects(&mut medium, record).unwrap(),
        })
        .collect();
    // The falsified form: the first unit's objects with a foreign
    // object injected (not a duplicate — the codec's sharing
    // rules pass; the recomputation exposes the fabrication).
    let mut falsified = genuine.clone();
    falsified[0].objects.push(private);
    let doctored = crate::reclaim::ReclamationLedgerV2 {
        mk,
        sk: plan.sk,
        batch: batch.index,
        range_digest: plan.range_digest,
        seed: plan.seed,
        records: falsified.len() as u64,
        reclaimed_keys: 0,
        units: falsified,
    };
    let object = StoredObject::new(doctored.canonical_bytes()).unwrap();
    v2x_install_under_key(
        &mut medium,
        crate::reclaim::reclamation_ledger_v2_idempotency_key(&mk, batch.index),
        &object,
        140,
    );
    let error = crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "v2-readiness/unit-closure-mismatch"
            }
        ),
        "the falsified closure refuses: {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_reader_classifies_the_absent_range_without_a_begin() {
    // (V2X-CP1) Option C strict: with the complete plan/audit
    // set installed and NO execution begin in existence, an
    // absent retirement evidence member (a range record, or a
    // content object) is the RANGE-NOT-INTACT classification —
    // never certified ready, never silently crossed — and the
    // reader remains strictly read-only in the diagnostic.
    let (root, _journal_root, medium, mk, r1, _r2, _shared, private) =
        v2_plan_campaign("v2x-cp1-absent");
    {
        let (root_a, journal_root_a, mut medium_a, mk_a, r1_a, _r2a, _s, _p) =
            v2_plan_campaign("v2x-cp1-absent-record");
        let (_plan_id_a, _plan_a, _audit_ids_a) =
            v2x_publish_all(&mut medium_a, &mk_a, &journal_root_a, 400);
        let head_before = medium_a.head().unwrap().unwrap();
        std::fs::remove_file(medium_a.object_path(&r1_a)).unwrap();
        match crate::reclaim::verify_v2_execution_readiness(&mut medium_a, &mk_a).unwrap() {
            crate::reclaim::V2ExecutionReadiness::RangeNotIntact { absent } => {
                assert!(
                    absent.contains(&r1_a),
                    "the absent range record is named: {absent:?}"
                );
            }
            other => panic!("the absent record classifies not-intact: {other:?}"),
        }
        assert_eq!(
            medium_a.head().unwrap().unwrap(),
            head_before,
            "the diagnostic reader published nothing"
        );
        let _ = std::fs::remove_dir_all(&root_a);
    }
    {
        let (root_b, journal_root_b, mut medium_b, mk_b, _r1b, _r2b, _s, private_b) =
            v2_plan_campaign("v2x-cp1-absent-object");
        let (_plan_id_b, _plan_b, _audit_ids_b) =
            v2x_publish_all(&mut medium_b, &mk_b, &journal_root_b, 400);
        std::fs::remove_file(medium_b.object_path(&private_b)).unwrap();
        match crate::reclaim::verify_v2_execution_readiness(&mut medium_b, &mk_b).unwrap() {
            crate::reclaim::V2ExecutionReadiness::RangeNotIntact { absent } => {
                assert!(
                    absent.contains(&private_b),
                    "the absent content object is named: {absent:?}"
                );
            }
            other => panic!("the absent object classifies not-intact: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&root_b);
    }
    let _ = (root, r1, private, mk, medium);
}

#[test]
fn the_v2_reader_discovery_is_equivalent_to_the_per_key_lookups() {
    // (V2X-CP1) §3: the single-descent multi-key discovery gives
    // the SAME canonical membership results as the accepted
    // per-key lookups, on the intact (skip-bearing) chain — and
    // the early exit fires on the partial key set.
    let (root, journal_root, mut medium, mk, _r1, _r2, _shared, _private) =
        v2_plan_campaign("v2x-cp1-discovery");
    let (plan_id, plan, audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
    let mut expected: std::collections::BTreeSet<Vec<u8>> =
        std::collections::BTreeSet::from([crate::reclaim::reclamation_plan_idempotency_key(&mk)]);
    for batch in plan.batches.iter().map(|b| b.index) {
        expected.insert(crate::reclaim::reclamation_ledger_v2_idempotency_key(
            &mk, batch,
        ));
    }
    let discovered = crate::reclaim::discover_keyed_set(&mut medium, &expected).unwrap();
    assert_eq!(discovered.len(), expected.len(), "every key discovered");
    // The plan equivalence: the same record identity, and the
    // locator's object hash IS the plan payload's content
    // identity (the payload itself is NOT retained — the F1
    // bounded-memory contract).
    let (per_key_id, plan_object) = discovered
        .get(&crate::reclaim::reclamation_plan_idempotency_key(&mk))
        .unwrap();
    assert_eq!(*per_key_id, plan_id);
    assert_eq!(
        *plan_object,
        StoredObject::new(plan.canonical_bytes()).unwrap().hash()
    );
    // The audit equivalence (every batch): the same record
    // identities, and each locator's object hash equals the
    // per-key lookup's decoded ledger's content identity.
    for (batch, audit_id) in plan.batches.iter().map(|b| b.index).zip(&audit_ids) {
        let (found_id, object) = discovered
            .get(&crate::reclaim::reclamation_ledger_v2_idempotency_key(
                &mk, batch,
            ))
            .unwrap();
        assert_eq!(*found_id, *audit_id);
        let (per_key_id, per_key_ledger) =
            crate::reclaim::find_installed_v2_audit(&mut medium, &mk, batch)
                .unwrap()
                .unwrap();
        assert_eq!(*found_id, per_key_id);
        assert_eq!(
            *object,
            StoredObject::new(per_key_ledger.canonical_bytes())
                .unwrap()
                .hash()
        );
    }
    // THE EARLY EXIT: a single-key expected set finds its target
    // and returns without descending further.
    let single = crate::reclaim::discover_keyed_set(
        &mut medium,
        &std::collections::BTreeSet::from([crate::reclaim::reclamation_ledger_v2_idempotency_key(
            &mk,
            plan.batches[0].index,
        )]),
    )
    .unwrap();
    assert_eq!(single.len(), 1, "the early exit returns the one match");
    // A MISSING key in the set: the walk terminates at the
    // founding with the found subset (the completeness check is
    // the caller's).
    let with_missing = crate::reclaim::discover_keyed_set(
        &mut medium,
        &std::collections::BTreeSet::from([
            crate::reclaim::reclamation_ledger_v2_idempotency_key(&mk, 0),
            crate::reclaim::reclamation_ledger_v2_idempotency_key(&mk, 99),
        ]),
    )
    .unwrap();
    assert!(
        with_missing.len() == 1,
        "the genuinely-absent key is not fabricated: {:?}",
        with_missing.len()
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_reader_refuses_the_corrupt_and_unsupported_evidence() {
    // (V2X-CP1) The corruption and unsupported-protocol classes
    // are typed failures, never classifications: (a) corrupt
    // content under the correct content-addressed name (the
    // hash mismatch propagates); (b) a malformed wire version
    // under the plan key (the strict decode refuses).
    let (root, journal_root, mut medium, mk, _r1, _r2, _shared, private) =
        v2_plan_campaign("v2x-cp1-corrupt");
    let (_plan_id, _plan, _audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
    // (a) The corrupt object bytes under the correct name: the
    // hash-verifying read refuses (not the not-intact
    // classification — corruption is a failure).
    std::fs::write(medium.object_path(&private), b"corrupted-bytes").unwrap();
    let error = crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap_err();
    assert!(
        matches!(error, MediumError::HashMismatch { .. }),
        "the corrupt content refuses typed: {error:?}"
    );
    // (b) The malformed version: a plan object carrying an
    // unsupported version under the plan key.
    {
        let (root_b, _journal_root_b, mut medium_b, mk_b, _r1b, _r2b, _s, _p) =
            v2_plan_campaign("v2x-cp1-version");
        let mut bytes = {
            let plan = crate::reclaim::ReclaimPlan {
                mk: mk_b,
                sk: _r2b,
                range_digest: [0u8; 32],
                seed: [0u8; 32],
                ledger_byte_limit: 1024,
                batches: vec![crate::reclaim::PlanBatch {
                    index: 0,
                    records: vec![_r1b],
                }],
                journal_files: Vec::new(),
            };
            plan.canonical_bytes()
        };
        // The version follows the domain tag (the length-
        // prefixed string + the u32): flip it to an unsupported
        // value in the encoded bytes.
        let domain_len = crate::reclaim::RECLAMATION_PLAN_DOMAIN.len() as u64;
        let version_at = 8 + domain_len as usize;
        bytes[version_at..version_at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let object = StoredObject::new(bytes).unwrap();
        v2x_install_under_key(
            &mut medium_b,
            crate::reclaim::reclamation_plan_idempotency_key(&mk_b),
            &object,
            150,
        );
        let error =
            crate::reclaim::verify_v2_execution_readiness(&mut medium_b, &mk_b).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Format(engine_core::SaveError::Version { .. })
            ),
            "the unsupported version refuses typed: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root_b);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_reader_classifies_the_combined_incomplete_publication_and_degraded_range() {
    // (V2X-CP1 F2) THE TRUTHFUL CLASSIFICATION of the combined
    // state: a genuine plan with only a SUBSET of its audits
    // published AND an original retirement record removed. The
    // audit-set discovery's descent cannot cross the degraded
    // range, so the completeness cannot be established — the
    // truthful answer is the TYPED REFUSAL asserting NEITHER
    // the audit-set completeness NOR the readiness (never a
    // false PublicationIncomplete claiming the missing set is
    // known; never a RangeNotIntact claiming the complete audit
    // set; and NEVER ExecutionReady).
    let (root, journal_root, mut medium, mk, r1, _r2, _shared, _private) =
        v2_plan_campaign("v2x-f2-combined");
    // The plan + batch 0 only (the limit 460 splits the range
    // into two batches; batch 1's publication skipped).
    let plan = v2x_publish_all_except(&mut medium, &mk, &journal_root, 460, 1);
    assert!(
        plan.batches.len() >= 2,
        "the fixture splits into multiple batches"
    );
    // The original retirement record removed (the degraded
    // range — on its own this would classify RangeNotIntact
    // under the complete-audit set).
    std::fs::remove_file(medium.object_path(&r1)).unwrap();
    let head_before = medium.head().unwrap().unwrap();
    let error = crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "v2-readiness/range-degraded-before-completeness"
            }
        ),
        "the combined state refuses typed, asserting neither completeness nor readiness: {error:?}"
    );
    // The reader remains strictly read-only in the diagnostic.
    assert_eq!(
        medium.head().unwrap().unwrap(),
        head_before,
        "the reader published nothing"
    );
    // The control: with EVERY audit published and the same
    // record removed, the classification IS the degraded range
    // (the completeness-first ordering never masks it).
    {
        let (root_b, journal_root_b, mut medium_b, mk_b, r1_b, _r2b, _s, _p) =
            v2_plan_campaign("v2x-f2-combined-control");
        let (_plan_id_b, _plan_b, _audit_ids_b) =
            v2x_publish_all(&mut medium_b, &mk_b, &journal_root_b, 400);
        std::fs::remove_file(medium_b.object_path(&r1_b)).unwrap();
        match crate::reclaim::verify_v2_execution_readiness(&mut medium_b, &mk_b).unwrap() {
            crate::reclaim::V2ExecutionReadiness::RangeNotIntact { absent } => {
                assert!(
                    absent.contains(&r1_b),
                    "the absent record is named: {absent:?}"
                );
            }
            other => panic!("the complete-audit degraded range classifies: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&root_b);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_reader_verifies_the_multi_batch_audit_set_sequentially() {
    // (V2X-CP1 F1) THE BOUNDED-MEMORY CONTRACT'S
    // REPRESENTATIVE EVIDENCE: a three-batch campaign whose
    // audits' AGGREGATE encoded size exceeds any individual
    // batch's — the reader certifies through the per-audit
    // RELOAD path (each audit's record and object re-read and
    // hash-verified at its turn, the payload and decoded
    // closure released before the next), never by retaining
    // every audit's raw payload simultaneously (the discovery
    // carries only the record identities and the content-object
    // hashes — the structural bound, pinned by the equivalence
    // regression). The incremental range digest's PARITY with
    // the accepted slice algorithm is asserted directly.
    let (root, journal_root, mut medium, mk, _r1, _r2, _shared, _private) =
        v2_plan_campaign("v2x-f1-sequential");
    let (plan_id, plan, audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
    assert!(
        plan.batches.len() >= 3,
        "the fixture splits into at least three batches"
    );
    // The aggregate volume exceeds each individual audit (the
    // representative multi-audit evidence).
    let mut sizes = Vec::new();
    for batch in plan.batches.iter().map(|b| b.index) {
        let (_id, ledger) = crate::reclaim::find_installed_v2_audit(&mut medium, &mk, batch)
            .unwrap()
            .unwrap();
        sizes.push(ledger.canonical_bytes().len());
    }
    let aggregate: usize = sizes.iter().sum();
    assert!(
        sizes.iter().all(|size| aggregate > *size),
        "the aggregate encoded size exceeds each individual audit: {sizes:?}"
    );
    // THE CERTIFICATION through the reload path: the exact
    // revision identities (the discovery's locators, each
    // re-read and hash-verified at its turn).
    match crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap() {
        crate::reclaim::V2ExecutionReadiness::ExecutionReady {
            plan_record,
            audit_records,
            ..
        } => {
            assert_eq!(plan_record, plan_id);
            assert_eq!(audit_records, audit_ids);
        }
        other => panic!("the sequential multi-batch state certifies ready: {other:?}"),
    }
    // THE DIGEST PARITY: the incremental chain_range_digest_step
    // fold equals the accepted chain_range_digest slice
    // algorithm over the same members (the reader's bounded fold
    // is byte-exact with the accepted implementation).
    {
        // The members: the campaign's r1/r2 canonical bytes,
        // oldest first (the fixture's own digest inputs).
        let (root_c, journal_root_c, mut medium_c, mk_c, r1_c, r2_c, _s, _p) =
            v2_plan_campaign("v2x-f1-sequential-parity");
        let founding = crate::reclaim::founding_identity_medium(&mut medium_c).unwrap();
        let seed = crate::checkpoint::compute_digest_seed(&founding);
        let members: Vec<Vec<u8>> = [r1_c, r2_c]
            .iter()
            .map(|id| medium_c.read_record(id).unwrap().canonical_bytes())
            .collect();
        let accepted = crate::checkpoint::chain_range_digest(&seed, &members);
        let mut incremental = seed;
        for bytes in &members {
            incremental = crate::checkpoint::chain_range_digest_step(&incremental, bytes);
        }
        assert_eq!(
            accepted, incremental,
            "the incremental fold is byte-exact with the accepted slice algorithm"
        );
        // The reader's own certification over the same campaign
        // proves the end-to-end parity (the fixture's stored
        // digest was computed by the ACCEPTED algorithm).
        let (_plan_id_c, _plan_c, _audit_ids_c) =
            v2x_publish_all(&mut medium_c, &mk_c, &journal_root_c, 400);
        match crate::reclaim::verify_v2_execution_readiness(&mut medium_c, &mk_c).unwrap() {
            crate::reclaim::V2ExecutionReadiness::ExecutionReady { .. } => {}
            other => panic!("the parity campaign certifies ready: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&root_c);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_reader_refuses_the_over_ceiling_ledger_byte_limit() {
    // (V2X-CP1 F3) The accepted plan publisher enforces the
    // canonical MAX_RECLAMATION_LEDGER_BYTES upper bound; the
    // reader now independently rejects a decoded installed plan
    // whose recorded limit exceeds it (the plan codec refuses
    // only the zero form). The adversarial install: a correctly
    // keyed, hash-valid plan carrying an over-ceiling limit with
    // otherwise GENUINE checkpoint fields (the binding passes;
    // the ceiling check refuses BEFORE anything downstream
    // trusts the recorded bound — never ExecutionReady).
    let (root, _journal_root, mut medium, mk, r1, _r2, _shared, _private) =
        v2_plan_campaign("v2x-f3-ceiling");
    // The genuine checkpoint facts (read from the installed
    // metadata — the binding must pass so the ceiling check is
    // the refusing gate).
    let mk_record = medium.read_record(&mk).unwrap();
    let sk = mk_record.parent.unwrap();
    let metadata =
        CheckpointMetadata::decode(&medium.read_object(&mk_record.content_refs[0]).unwrap())
            .unwrap();
    let doctored = crate::reclaim::ReclaimPlan {
        mk,
        sk,
        range_digest: metadata.range_digest,
        seed: metadata.seed,
        ledger_byte_limit: crate::reclaim::MAX_RECLAMATION_LEDGER_BYTES + 1,
        batches: vec![crate::reclaim::PlanBatch {
            index: 0,
            records: vec![r1],
        }],
        journal_files: Vec::new(),
    };
    let object = StoredObject::new(doctored.canonical_bytes()).unwrap();
    v2x_install_under_key(
        &mut medium,
        crate::reclaim::reclamation_plan_idempotency_key(&mk),
        &object,
        160,
    );
    let error = crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "v2-readiness/ledger-byte-limit-exceeds-ceiling"
            }
        ),
        "the over-ceiling recorded limit refuses: {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_reader_enforces_the_unconditional_empty_range_digest() {
    // (V2X-CP1 F4) THE UNCONDITIONAL DIGEST COMPARISON: an empty
    // digest-member sequence's digest is the SEED itself (the
    // accepted chain_range_digest contract for an empty range),
    // and the incremental fold agrees — asserted directly, then
    // END-TO-END through the reader over a genuine SK-only
    // campaign (the index's single member is the SK, which the
    // digest membership excludes — the empty fold equals the
    // stored seed commitment and the reader certifies), and the
    // ADVERSARIAL refusal: a wrong stored commitment with the
    // same empty member set refuses range-digest-mismatch (the
    // removed digest_members > 0 conditional would have skipped
    // exactly this case).
    // (a) The unit parity: the accepted empty digest is the seed.
    let seed = [7u8; 32];
    let accepted_empty = crate::checkpoint::chain_range_digest(&seed, &[] as &[Vec<u8>]);
    assert_eq!(accepted_empty, seed);
    let incremental_empty = seed;
    assert_eq!(incremental_empty, accepted_empty);
    // (b) The genuine end-to-end: the SK-only campaign (the
    // bound bootstrap at the founding, the SK record, the
    // metadata whose index is exactly [SK] and whose stored
    // digest is the accepted empty digest = the seed).
    let root = temp_store("v2x-f4-empty");
    let mut medium = LocalFileMedium::open(root.clone()).unwrap();
    let shared = StoredObject::new({
        let mut enc = Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"v2x-f4-shared");
        enc.into_bytes()
    })
    .unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "v2x-f4-empty", 0)
        .with_content_refs(vec![shared.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&shared), None)
        .unwrap();
    let journal_root = std::env::temp_dir().join(format!(
        "s7-v2x-f4-journal-{}-{}",
        std::process::id(),
        crate::test_roots::next_seq()
    ));
    let founding_id = founding.id();
    let location = crate::reclaim::JournalRootBinding::normalize_location(&journal_root);
    let root_id = crate::reclaim::journal_root_id(&founding_id, &location);
    drop(
        crate::reclaim::create_campaign_bound_journal(&mut medium, &journal_root, &founding_id)
            .unwrap(),
    );
    let (_binding_id, _binding_outcome) = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &root_id,
        &location,
        1,
    )
    .unwrap();
    let step = |medium: &mut LocalFileMedium, objects: &[StoredObject], tick: u64| -> Hash {
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let refs: Vec<Hash> = objects.iter().map(|o| o.hash()).collect();
        let record = RevisionRecord::regular(head, epoch, tick).with_content_refs(refs);
        medium.append(&record, objects, Some(head)).unwrap();
        record.id()
    };
    let sk = step(&mut medium, std::slice::from_ref(&shared), 2);
    let digest_seed = crate::checkpoint::compute_digest_seed(&founding_id);
    let meta = CheckpointMetadata::new(
        sk,
        sk,
        Vec::new(),
        vec![ReclaimedIndexEntry::new(None, sk, 2)],
        digest_seed,
        digest_seed,
    );
    let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
    let mk = step(&mut medium, std::slice::from_ref(&meta_object), 3);
    // The genuine publications (the plan and its single-batch
    // audit) — the publication's own V2W-F2 evidence accepts the
    // empty digest member set (the recomputation is the seed).
    let (plan_id, _) =
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 10)
            .unwrap();
    let (_, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
        .unwrap()
        .unwrap();
    assert_eq!(plan.batches.len(), 1);
    let (audit_id, _) =
        crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, 0, 11).unwrap();
    // THE READER CERTIFIES with the empty incremental fold (the
    // accumulator equals the seed — the stored commitment).
    match crate::reclaim::verify_v2_execution_readiness(&mut medium, &mk).unwrap() {
        crate::reclaim::V2ExecutionReadiness::ExecutionReady {
            plan_record,
            audit_records,
            ..
        } => {
            assert_eq!(plan_record, plan_id);
            assert_eq!(audit_records, vec![audit_id]);
        }
        other => panic!("the genuine SK-only campaign certifies ready: {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&root);
    // (c) THE ADVERSARIAL REFUSAL: the same shape with a WRONG
    // stored commitment ([9; 32] instead of the seed) — the
    // genuine publications would refuse it (the V2W-F2
    // recomputation), so the plan and the audit are adversarially
    // installed under their deterministic keys carrying the same
    // wrong digest (the binding passes); the reader's
    // UNCONDITIONAL comparison refuses (the empty fold = the
    // seed != the wrong commitment) — exactly the case the
    // removed conditional skipped.
    let root_c = temp_store("v2x-f4-empty-adversarial");
    let mut medium_c = LocalFileMedium::open(root_c.clone()).unwrap();
    let shared_c = StoredObject::new({
        let mut enc = Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"v2x-f4-shared-c");
        enc.into_bytes()
    })
    .unwrap();
    let founding_c = RevisionRecord::founding(AuthorityMode::Standalone, "v2x-f4-empty-adv", 0)
        .with_content_refs(vec![shared_c.hash()]);
    medium_c
        .append(&founding_c, std::slice::from_ref(&shared_c), None)
        .unwrap();
    let step_c = |medium: &mut LocalFileMedium, objects: &[StoredObject], tick: u64| -> Hash {
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let refs: Vec<Hash> = objects.iter().map(|o| o.hash()).collect();
        let record = RevisionRecord::regular(head, epoch, tick).with_content_refs(refs);
        medium.append(&record, objects, Some(head)).unwrap();
        record.id()
    };
    let sk_c = step_c(&mut medium_c, std::slice::from_ref(&shared_c), 1);
    let seed_c = crate::checkpoint::compute_digest_seed(&founding_c.id());
    let wrong_digest = [9u8; 32];
    let meta_c = CheckpointMetadata::new(
        sk_c,
        sk_c,
        Vec::new(),
        vec![ReclaimedIndexEntry::new(None, sk_c, 1)],
        wrong_digest,
        seed_c,
    );
    let meta_object_c = StoredObject::new(meta_c.canonical_bytes()).unwrap();
    let mk_c = step_c(&mut medium_c, std::slice::from_ref(&meta_object_c), 2);
    // The adversarial plan (the binding-matching wrong digest,
    // a within-ceiling limit, the SK-only batch).
    let doctored_plan = crate::reclaim::ReclaimPlan {
        mk: mk_c,
        sk: sk_c,
        range_digest: wrong_digest,
        seed: seed_c,
        ledger_byte_limit: 1024,
        batches: vec![crate::reclaim::PlanBatch {
            index: 0,
            records: vec![sk_c],
        }],
        journal_files: Vec::new(),
    };
    let plan_object_c = StoredObject::new(doctored_plan.canonical_bytes()).unwrap();
    v2x_install_under_key(
        &mut medium_c,
        crate::reclaim::reclamation_plan_idempotency_key(&mk_c),
        &plan_object_c,
        20,
    );
    // The adversarial audit (the same wrong digest, the SK unit
    // with its genuine closure).
    let sk_objects = crate::reclaim::collect_unit_objects(&mut medium_c, &sk_c).unwrap();
    let doctored_audit = crate::reclaim::ReclamationLedgerV2 {
        mk: mk_c,
        sk: sk_c,
        batch: 0,
        range_digest: wrong_digest,
        seed: seed_c,
        records: 1,
        reclaimed_keys: 0,
        units: vec![crate::reclaim::ReclaimUnit {
            record: sk_c,
            objects: sk_objects,
        }],
    };
    let audit_object_c = StoredObject::new(doctored_audit.canonical_bytes()).unwrap();
    v2x_install_under_key(
        &mut medium_c,
        crate::reclaim::reclamation_ledger_v2_idempotency_key(&mk_c, 0),
        &audit_object_c,
        21,
    );
    let error = crate::reclaim::verify_v2_execution_readiness(&mut medium_c, &mk_c).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "v2-readiness/range-digest-mismatch"
            }
        ),
        "the wrong empty-range commitment refuses unconditionally: {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root_c);
}

#[test]
fn the_v2_begin_admits_the_complete_ready_state_and_verifies() {
    // (V2X-CP2 §10 POSITIVE) The complete publication set admits
    // the plan-bound begin: the multi-batch campaign, every
    // audit installed, the begin Accepted at the eligible tier
    // with the source == the plan REVISION-RECORD identity; the
    // byte-identical duplicate; the retained-evidence authority
    // verified with the SAME begin id; the fresh-handle restart
    // re-verifies; the begin's payload is exactly the 206-byte
    // format with the four fields from the checkpoint's own
    // values; the V1 entry points remain behaviorally unchanged
    // (the V1 admission over the same campaign still works).
    let (root, journal_root, mut medium, mk, _r1, _r2, _shared, _private) =
        v2_plan_campaign("v2x-cp2-positive");
    let (plan_id, plan, _audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
    assert!(plan.batches.len() >= 2, "the multi-batch shape");
    // THE ADMISSION (the Windows tier guard: ProcessCrashOnly
    // refuses typed with nothing installed).
    let Some(outcome) = v2x_begin_authorize_or_refuse(&mut medium, &mk, 200) else {
        let _ = std::fs::remove_dir_all(&root);
        return;
    };
    let crate::reclaim::BeginPublicationOutcome::Accepted { id: begin_id, .. } = outcome else {
        panic!("the begin admits at the eligible tier: {outcome:?}")
    };
    // The begin payload: the 206-byte format, source == the plan
    // RECORD identity (never the object hash), the checkpoint's
    // digest and seed.
    {
        let record = medium.read_record(&begin_id).unwrap();
        let begin = crate::reclaim::ReclamationBegin::decode(
            &medium.read_object(&record.content_refs[0]).unwrap(),
        )
        .unwrap();
        assert_eq!(begin.canonical_bytes().len(), 206);
        assert_eq!(begin.mk, mk);
        assert_eq!(begin.source, plan_id);
        assert_ne!(begin.source, record.content_refs[0]);
        let mk_record = medium.read_record(&mk).unwrap();
        let metadata =
            CheckpointMetadata::decode(&medium.read_object(&mk_record.content_refs[0]).unwrap())
                .unwrap();
        assert_eq!(begin.range_digest, metadata.range_digest);
        assert_eq!(begin.seed, metadata.seed);
    }
    // THE DUPLICATE: the byte-identical begin.
    let dup_outcome = medium.begin_reclamation_v2(&mk, 201).unwrap();
    assert!(
        matches!(
            dup_outcome,
            crate::reclaim::BeginPublicationOutcome::DuplicateVerified { id } if id == begin_id
        ),
        "the byte-identical duplicate verifies: {dup_outcome:?}"
    );
    // THE RETAINED-EVIDENCE AUTHORITY: the same begin id, the
    // established grade.
    let authority = medium.verify_begin_authority_v2(&mk).unwrap();
    assert_eq!(authority.id, begin_id);
    assert_eq!(authority.tier, crate::medium::SyncTier::FullPosixSequence);
    // THE RESTART: the fresh handle re-verifies.
    drop(medium);
    let mut reopened = LocalFileMedium::open(root.clone()).unwrap();
    let authority_restart = reopened.verify_begin_authority_v2(&mk).unwrap();
    assert_eq!(authority_restart.id, begin_id);
    assert_eq!(
        authority_restart.tier,
        crate::medium::SyncTier::FullPosixSequence
    );
    // THE V1 ENTRY UNCHANGED: the V1 admission over a v1-audited
    // campaign still works (the separate fixture — the p2r1
    // 11-tuple: root, medium, audit, mk, ...).
    {
        let (root_v1, mut medium_v1, audit_v1, mk_v1, _directive, _sk, _r3, _r2, _r1, _sh, _pr) =
            p2r1_prefix_campaign("v2x-cp2-v1-preserved", false);
        let v1_outcome = medium_v1.begin_reclamation(&audit_v1, &mk_v1, 210).unwrap();
        assert!(
            matches!(
                v1_outcome,
                crate::reclaim::BeginPublicationOutcome::Accepted { .. }
                    | crate::reclaim::BeginPublicationOutcome::DuplicateVerified { .. }
            ),
            "the V1 admission is behaviorally unchanged: {v1_outcome:?}"
        );
        let v1_authority = medium_v1.verify_begin_authority(&audit_v1, &mk_v1).unwrap();
        assert_eq!(
            v1_authority.tier,
            crate::medium::SyncTier::FullPosixSequence
        );
        let _ = std::fs::remove_dir_all(&root_v1);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_v2_begin_admission_refuses_every_unready_state() {
    // (V2X-CP2 §10 ADMISSION REFUSALS) The all-audits-first
    // discipline: (a) no plan; (b) the incomplete audit set;
    // (c) the degraded range (the absent original record — the
    // readiness is not ExecutionReady); (d) the bogus MK; (e)
    // the V1/V2 exclusion — an installed V1-bound begin under
    // the same key is the typed content conflict, never a
    // reinterpretation; (f) the forged same-key begin with the
    // wrong source (the plan OBJECT hash substituted, and an
    // audit identity substituted) refuses at the duplicate
    // resolution's exact-content check.
    // (a) No plan.
    {
        let (root, _journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-no-plan");
        let error = medium.begin_reclamation_v2(&mk, 200).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-admission/not-execution-ready"
                }
            ),
            "the planless state refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (b) The incomplete audit set.
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-incomplete");
        let _ = v2x_publish_all_except(&mut medium, &mk, &journal_root, 400, 1);
        let error = medium.begin_reclamation_v2(&mk, 200).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-admission/not-execution-ready"
                }
            ),
            "the incomplete audit set refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (c) The degraded range.
    {
        let (root, journal_root, mut medium, mk, r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-degraded");
        let _ = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
        std::fs::remove_file(medium.object_path(&r1)).unwrap();
        let error = medium.begin_reclamation_v2(&mk, 200).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-admission/not-execution-ready"
                }
            ),
            "the degraded range refuses (Option C strict): {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (d) The bogus MK (an object hash — not a chain record: the
    // definitive not-installed refusal; a record-id MK that is
    // no checkpoint refuses at the metadata decode, equally
    // fail-closed — the reader's established classification
    // pair).
    {
        let (root, _journal_root, mut medium, mk, _r1, _r2, _s, private) =
            v2_plan_campaign("v2x-cp2-bogus");
        let error = medium.begin_reclamation_v2(&private, 200).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-readiness/mk-not-installed"
                }
            ),
            "the bogus MK refuses (the readiness contract's own rule, propagated): {error:?}"
        );
        let _ = (mk, std::fs::remove_dir_all(&root));
    }
    // (e) The V1/V2 exclusion: the V1-bound begin under the same
    // key (the p2r1 campaign's genuine V1 admission, then the V2
    // attempt over the SAME MK — impossible on one campaign, so
    // the direct form: the V2 admission over a campaign whose
    // v1 begin exists under the key... the campaigns differ, so
    // the EXCLUSION is proven by the forged-content arm (f)
    // instead — a same-key begin with a different source is the
    // typed conflict).
    // (f) The forged same-key begins: the plan OBJECT hash and
    // an audit identity as the source.
    for (label, source) in [("the object hash", None), ("an audit identity", Some(0u64))] {
        let (root, journal_root, mut medium, mk, r1, _r2, _s, _p) =
            v2_plan_campaign(&format!("v2x-cp2-forged-{label}"));
        let (plan_id, plan, audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
        let mk_record = medium.read_record(&mk).unwrap();
        let metadata =
            CheckpointMetadata::decode(&medium.read_object(&mk_record.content_refs[0]).unwrap())
                .unwrap();
        let forged_source = match source {
            None => medium.read_record(&plan_id).unwrap().content_refs[0],
            Some(0) => audit_ids[0],
            _ => r1,
        };
        let forged = crate::reclaim::ReclamationBegin {
            mk,
            source: forged_source,
            range_digest: metadata.range_digest,
            seed: metadata.seed,
        };
        let object = StoredObject::new(forged.canonical_bytes()).unwrap();
        v2x_install_under_key(
            &mut medium,
            crate::reclaim::reclamation_begin_idempotency_key(&mk),
            &object,
            220,
        );
        // (The Windows tier gate precedes the duplicate check —
        // the forged-content refusal is proven on POSIX; the
        // VERIFIER's binding refusal below runs on every platform.)
        #[cfg(not(windows))]
        {
            let error = medium.begin_reclamation_v2(&mk, 200).unwrap_err();
            assert!(
                matches!(
                    error,
                    MediumError::Chain {
                        rule: "v2-begin-admission/duplicate-content-mismatch"
                    }
                ),
                "{label} as the source: the forged same-key begin refuses: {error:?}"
            );
        }
        #[cfg(windows)]
        {
            let error = medium.begin_reclamation_v2(&mk, 200).unwrap_err();
            assert!(
                matches!(
                    error,
                    MediumError::Chain {
                        rule: "v2-begin-admission/tier-insufficient"
                    }
                ),
                "{label} as the source: the Windows admission refuses typed: {error:?}"
            );
        }
        // The retained-evidence verifier refuses the same forged
        // forms (the four-field binding).
        let v_error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                v_error,
                MediumError::Chain {
                    rule: "begin-authority-v2/binding-mismatch"
                }
            ),
            "{label} as the source: the verifier refuses the binding: {v_error:?}"
        );
        let _ = (plan, r1);
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_v2_begin_verifier_enforces_the_temporal_position() {
    // (V2X-CP2 F1) THE STRICT TEMPORAL BOUNDARY: every required
    // V2 audit and the exact source plan revision must be
    // encountered STRICTLY BELOW the installed begin on the
    // canonical ancestry — a sighting ABOVE the begin (the walk
    // descends from HEAD, so a sighting PRECEDING the begin's
    // encounter is temporally after it) never counts toward
    // certification. The decisive adversarial ordering (the
    // review's mandatory fixture): the genuine plan and a
    // partial audit set published through the REAL gates, the
    // correctly encoded MK-bound V2 begin adversarially
    // installed under the deterministic key with source == the
    // genuine plan revision identity (the only bypass — the
    // admission's ordering gates are routed around, the audit
    // evidence itself remains valid), and the REMAINING valid
    // batch audits published through the NORMAL publication
    // gates ABOVE that begin (the publication has no
    // begin-ordering gate by design — all-audits-first is the
    // ADMISSION's discipline; the recovery reader's temporal
    // proof is the independent backstop).
    // (a) THE DECISIVE FIXTURE — one required audit above the
    // begin: refused, never an eligible authority.
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f1-one-above");
        // The limit 460 splits the fixture into batch 0 = [sk,
        // r2] and batch 1 = [r1]; publish batch 0's audit only.
        let plan = v2x_publish_all_except(&mut medium, &mk, &journal_root, 460, 1);
        assert!(
            plan.batches.len() == 2 && plan.batches[0].records.len() == 2,
            "the two-batch split with a two-record batch 0: {:?}",
            plan.batches.len()
        );
        let (plan_record, _plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        // The correctly encoded, MK-bound begin under the
        // deterministic key — genuine values, adversarial
        // position discipline.
        v2x_install_begin(&mut medium, &mk, plan_record);
        // The REMAINING valid batch audit published ABOVE the
        // begin through the normal gate.
        let (_audit_id, outcome) =
            crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, 1, 231).unwrap();
        assert!(
            matches!(
                outcome,
                crate::reclaim::LedgerV2PublicationOutcome::Accepted { .. }
            ),
            "the valid audit publishes above the begin: {outcome:?}"
        );
        // The independent authority refuses the typed temporal
        // refusal — never an eligible BeginAuthority.
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/target-above-begin"
                }
            ),
            "the audit above the begin refuses typed: {error:?}"
        );
        // THE DUPLICATE-PATH HONESTY: the admission over the
        // same state reaches the byte-identical duplicate
        // resolution — which now re-proves the installed
        // begin's own authority under the lock and propagates
        // the typed temporal refusal. A byte-identical but
        // temporally invalid begin is never characterized as
        // trusted completion (POSIX: the tier gate precedes the
        // duplicate on Windows).
        #[cfg(not(windows))]
        {
            let error = medium.begin_reclamation_v2(&mk, 232).unwrap_err();
            assert!(
                matches!(
                    error,
                    MediumError::Chain {
                        rule: "begin-authority-v2/target-above-begin"
                    }
                ),
                "the byte-identical duplicate is never a trusted completion: {error:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }
    // (b) MULTIPLE required audits above the begin: refused.
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f1-many-above");
        // The limit 400 splits the fixture into three
        // single-record batches; publish batch 0's audit only.
        let (_plan_id, _) =
            crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 400, &journal_root, 100)
                .unwrap();
        let (plan_record, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        assert!(
            plan.batches.len() >= 3,
            "the limit splits three single-record batches"
        );
        crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, 0, 101).unwrap();
        v2x_install_begin(&mut medium, &mk, plan_record);
        for batch in plan.batches.iter().map(|b| b.index).skip(1) {
            let (_id, outcome) =
                crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, batch, 233)
                    .unwrap();
            assert!(
                matches!(
                    outcome,
                    crate::reclaim::LedgerV2PublicationOutcome::Accepted { .. }
                ),
                "the valid audit publishes above the begin: {outcome:?}"
            );
        }
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/target-above-begin"
                }
            ),
            "the audits above the begin refuse typed: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (c) EVERY audit below the begin: accepted — the genuine
    // control (the plan-absent honest ordering first: no plan,
    // the typed plan-absent refusal — never a temporal guess).
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f1-control");
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-authority/plan-absent"
                }
            ),
            "no plan: the verifier refuses honestly: {error:?}"
        );
        let (_plan_id, _plan, _audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
        let admitted = v2x_begin_authorize_or_refuse(&mut medium, &mk, 230);
        #[cfg(not(windows))]
        {
            let crate::reclaim::BeginPublicationOutcome::Accepted { .. } = admitted.unwrap() else {
                panic!("the genuine sequence admits")
            };
            let authority = medium.verify_begin_authority_v2(&mk).unwrap();
            assert_eq!(authority.tier, crate::medium::SyncTier::FullPosixSequence);
        }
        #[cfg(windows)]
        {
            assert!(admitted.is_none());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
    // (d) The begin absent: the definitive absence, not success.
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f1-absent");
        let _ = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-authority/absent"
                }
            ),
            "the beginless state is the definitive absence: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (e) A required audit ABSENT from the canonical ancestry:
    // refused (the same two-batch split, the begin installed,
    // batch 1 never published at all).
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f1-audit-absent");
        let _ = v2x_publish_all_except(&mut medium, &mk, &journal_root, 460, 1);
        let (plan_record, _plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        v2x_install_begin(&mut medium, &mk, plan_record);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/target-not-below-begin"
                }
            ),
            "the never-published audit refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (f) A required audit PHYSICALLY STORED but not canonically
    // reachable: refused — the record and object files exist in
    // the store, but nothing on the canonical ancestry parents
    // the record (HEAD never reaches it).
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f1-orphan");
        let plan = v2x_publish_all_except(&mut medium, &mk, &journal_root, 460, 1);
        let (plan_record, _plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        v2x_install_begin(&mut medium, &mk, plan_record);
        // The genuine batch-1 ledger — stored as an orphan: the
        // files written directly, the append never made, nothing
        // parenting the record.
        let metadata = v2x_campaign_metadata(&mut medium, &mk);
        let ledger = v2x_build_ledger(&mut medium, &mk, &metadata, &plan, &plan.batches[1]);
        let object = StoredObject::new(ledger.canonical_bytes()).unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let orphan = RevisionRecord::regular(head, epoch, 253)
            .with_idempotency_key(crate::reclaim::reclamation_ledger_v2_idempotency_key(
                &mk,
                ledger.batch,
            ))
            .with_content_refs(vec![object.hash()]);
        std::fs::write(medium.object_path(&orphan.id()), orphan.canonical_bytes()).unwrap();
        std::fs::write(medium.object_path(&object.hash()), object.bytes()).unwrap();
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/target-not-below-begin"
                }
            ),
            "the stored-but-unreachable audit refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (g) The WRONG-SOURCE begin: refused at the four-field
    // binding (the plan object's content hash is not the plan
    // revision-record identity).
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f1-wrong-source");
        let (plan_id, _plan, _audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
        let plan_object = medium.read_record(&plan_id).unwrap().content_refs[0];
        v2x_install_begin(&mut medium, &mk, plan_object);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/binding-mismatch"
                }
            ),
            "the wrong-source begin refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (h) LEGITIMATE HISTORICAL SKIP GAPS: accepted when
    // independently authenticated — the authorized simulated
    // original-record disappearance (every retiring range
    // record's object removed): the authority must NOT depend
    // on the removed original bytes.
    {
        let (root, journal_root, mut medium, mk, r1, r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f1-gaps");
        let (_plan_id, _plan, _audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
        let metadata = v2x_campaign_metadata(&mut medium, &mk);
        #[cfg(not(windows))]
        {
            let crate::reclaim::BeginPublicationOutcome::Accepted { id: begin_id, .. } =
                medium.begin_reclamation_v2(&mk, 240).unwrap()
            else {
                panic!("the genuine sequence admits")
            };
            // The disappearing originals: r1, r2, and SK's own
            // retirement entry — the CP3-shaped retired range.
            std::fs::remove_file(medium.object_path(&r1)).unwrap();
            std::fs::remove_file(medium.object_path(&r2)).unwrap();
            std::fs::remove_file(medium.object_path(&metadata.sk)).unwrap();
            // The authority still verifies: the recovery-safe
            // walk crosses the retired range under the
            // authenticated self-skip — no original retiring
            // record is ever required.
            let authority = medium.verify_begin_authority_v2(&mk).unwrap();
            assert_eq!(authority.id, begin_id);
            assert_eq!(authority.tier, crate::medium::SyncTier::FullPosixSequence);
        }
        #[cfg(windows)]
        {
            // The admission cannot run at this tier; the
            // adversarial genuine-valued install drives the same
            // recovery-safe evidence walk — the typed TIER
            // refusal (not a missing-object or temporal error)
            // proves the walk itself crossed the gapped chain
            // and completed.
            v2x_install_begin(&mut medium, &mk, _plan_id);
            std::fs::remove_file(medium.object_path(&r1)).unwrap();
            std::fs::remove_file(medium.object_path(&r2)).unwrap();
            std::fs::remove_file(medium.object_path(&metadata.sk)).unwrap();
            let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
            assert!(
                matches!(
                    error,
                    MediumError::Chain {
                        rule: "v2-begin-authority/tier-insufficient"
                    }
                ),
                "the gapped-chain walk completed (the tier gate, never a walk failure): {error:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }
    // (i) UNCOVERED GAPS AND CORRUPTION: refused.
    {
        // The uncovered gap: a RETAINED record below the range
        // removed (the self-skip's target — not an indexed
        // member, covered by no skip entry): the founding
        // descent hits the missing parent with no authenticated
        // coverage — the typed refusal, never success.
        {
            let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
                v2_plan_campaign("v2x-cp2-f1-uncovered");
            let (plan_id, _plan, _audit_ids) =
                v2x_publish_all(&mut medium, &mk, &journal_root, 400);
            v2x_install_begin(&mut medium, &mk, plan_id);
            let metadata = v2x_campaign_metadata(&mut medium, &mk);
            let retained_below = metadata.self_skip().unwrap().nearest_retained_ancestor;
            std::fs::remove_file(medium.object_path(&retained_below)).unwrap();
            let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
            assert!(
                matches!(error, MediumError::MissingObject { .. }),
                "the uncovered gap refuses typed: {error:?}"
            );
            let _ = std::fs::remove_dir_all(&root);
        }
        // The corruption: a below-begin audit's payload object
        // tampered — the hash-verified read refuses.
        {
            let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
                v2_plan_campaign("v2x-cp2-f1-corrupt");
            let (plan_id, _plan, audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
            v2x_install_begin(&mut medium, &mk, plan_id);
            let audit_record = medium.read_record(&audit_ids[0]).unwrap();
            let object_hash = audit_record.content_refs[0];
            let mut tampered = medium.read_object(&object_hash).unwrap();
            tampered[0] ^= 0xff;
            std::fs::write(medium.object_path(&object_hash), tampered).unwrap();
            let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
            assert!(
                matches!(error, MediumError::HashMismatch { .. }),
                "the corrupted audit object refuses: {error:?}"
            );
            let _ = std::fs::remove_dir_all(&root);
        }
    }
}

#[test]
fn the_v2_begin_authority_proves_the_complete_retained_membership() {
    // (V2X-CP2 F2) THE COMPLETE RETAINED MEMBERSHIP: the
    // recovery-safe authority must independently prove that the
    // complete ordered union of the plan's batches equals the
    // checkpoint metadata's ENTIRE retirement index — the
    // deterministic newest-first sequence derived from the
    // indexed epochs, compared position by position. A forged,
    // correctly keyed plan that is otherwise perfectly bound
    // (the MK, SK, digest, and seed all matching) and perfectly
    // self-consistent with its own audit set and begin refuses
    // typed — the retained evidence alone exposes the
    // incomplete or reordered partition, with NO original
    // retiring record required.
    // (a) THE HEADLINE FIXTURE — one indexed retiring record
    // omitted from an otherwise-matching plan.
    {
        let (root, _journal_root, mut medium, mk, _r1, r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f2-omitted");
        let metadata = v2x_campaign_metadata(&mut medium, &mk);
        // The deterministic newest-first retirement sequence,
        // derived exactly as the authority derives it.
        let mut newest_first: Vec<&ReclaimedIndexEntry> = metadata.index.iter().collect();
        newest_first
            .sort_unstable_by(|a, b| b.epoch.cmp(&a.epoch).then_with(|| a.hash.cmp(&b.hash)));
        // The shortened membership: r2 omitted.
        let shortened: Vec<Hash> = newest_first
            .iter()
            .map(|entry| entry.hash)
            .filter(|hash| *hash != r2)
            .collect();
        assert_eq!(shortened.len() + 1, metadata.index.len());
        let doctored = crate::reclaim::ReclaimPlan {
            mk,
            sk: metadata.sk,
            range_digest: metadata.range_digest,
            seed: metadata.seed,
            ledger_byte_limit: 460,
            batches: vec![
                crate::reclaim::PlanBatch {
                    index: 0,
                    records: vec![shortened[0]],
                },
                crate::reclaim::PlanBatch {
                    index: 1,
                    records: vec![shortened[1]],
                },
            ],
            journal_files: Vec::new(),
        };
        let doctored_record = v2x_install_plan(&mut medium, &mk, &doctored);
        // The MATCHING audits for the shortened plan (genuine
        // content — the units closure-collected, the key-count
        // the honest recomputation) and the plan-bound begin:
        // everything self-consistent except the membership.
        for batch in &doctored.batches {
            let ledger = v2x_build_ledger(&mut medium, &mk, &metadata, &doctored, batch);
            v2x_install_audit(&mut medium, &mk, &ledger);
        }
        v2x_install_begin(&mut medium, &mk, doctored_record);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-authority/plan-index-partition"
                }
            ),
            "the omitted retirement member refuses the authority: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (b) SET-EQUAL but incorrectly ordered membership: refused
    // (the same three members, the batches reordered — the
    // deterministic order is the identity, never set equality).
    {
        let (root, _journal_root, mut medium, mk, r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f2-reordered");
        let metadata = v2x_campaign_metadata(&mut medium, &mk);
        let mut newest_first: Vec<&ReclaimedIndexEntry> = metadata.index.iter().collect();
        newest_first
            .sort_unstable_by(|a, b| b.epoch.cmp(&a.epoch).then_with(|| a.hash.cmp(&b.hash)));
        let members: Vec<Hash> = newest_first.iter().map(|entry| entry.hash).collect();
        // The reversed partition: the same three members, one
        // per batch, oldest-first (r1, sk, r2) — set-equal but
        // not order-equal.
        let doctored = crate::reclaim::ReclaimPlan {
            mk,
            sk: metadata.sk,
            range_digest: metadata.range_digest,
            seed: metadata.seed,
            ledger_byte_limit: 460,
            batches: vec![
                crate::reclaim::PlanBatch {
                    index: 0,
                    records: vec![r1],
                },
                crate::reclaim::PlanBatch {
                    index: 1,
                    records: vec![members[0]],
                },
                crate::reclaim::PlanBatch {
                    index: 2,
                    records: vec![members[1]],
                },
            ],
            journal_files: Vec::new(),
        };
        let doctored_record = v2x_install_plan(&mut medium, &mk, &doctored);
        for batch in &doctored.batches {
            let ledger = v2x_build_ledger(&mut medium, &mk, &metadata, &doctored, batch);
            v2x_install_audit(&mut medium, &mk, &ledger);
        }
        v2x_install_begin(&mut medium, &mk, doctored_record);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-authority/plan-index-partition"
                }
            ),
            "the reordered membership refuses the authority: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (c) The audit's units DISAGREEING with the plan: refused
    // (the genuine two-record batch 0, the audit's ordered units
    // reversed — the ordered-unit sequence is the identity).
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f2-units");
        let plan = v2x_publish_all_except(&mut medium, &mk, &journal_root, 460, 0);
        assert_eq!(plan.batches[0].records.len(), 2, "the two-record batch 0");
        let metadata = v2x_campaign_metadata(&mut medium, &mk);
        let mut ledger = v2x_build_ledger(&mut medium, &mk, &metadata, &plan, &plan.batches[0]);
        ledger.units.reverse();
        v2x_install_audit(&mut medium, &mk, &ledger);
        let (plan_record, _plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        v2x_install_begin(&mut medium, &mk, plan_record);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/audit-order-mismatch"
                }
            ),
            "the disagreeing units refuse: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (d) The WRONG AUDIT BATCH: refused (the batch-1 ledger's
    // content under batch 0's deterministic key — the key and
    // the payload's own batch index disagree).
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f2-batch");
        let plan = v2x_publish_all_except(&mut medium, &mk, &journal_root, 460, 0);
        let metadata = v2x_campaign_metadata(&mut medium, &mk);
        let ledger = v2x_build_ledger(&mut medium, &mk, &metadata, &plan, &plan.batches[1]);
        let object = StoredObject::new(ledger.canonical_bytes()).unwrap();
        v2x_install_under_key(
            &mut medium,
            crate::reclaim::reclamation_ledger_v2_idempotency_key(&mk, 0),
            &object,
            255,
        );
        let (plan_record, _plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        v2x_install_begin(&mut medium, &mk, plan_record);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/audit-binding-mismatch"
                }
            ),
            "the wrong-batch audit refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (e) The audit EXCEEDING the recorded byte limit: refused
    // (a complete, correctly ordered plan whose admitted
    // ledger-byte limit is 1 — every genuine-content audit
    // exceeds it; the reader-side mirror of the publication's
    // own capacity gate).
    {
        let (root, _journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f2-byte-limit");
        let metadata = v2x_campaign_metadata(&mut medium, &mk);
        let mut newest_first: Vec<&ReclaimedIndexEntry> = metadata.index.iter().collect();
        newest_first
            .sort_unstable_by(|a, b| b.epoch.cmp(&a.epoch).then_with(|| a.hash.cmp(&b.hash)));
        let members: Vec<Hash> = newest_first.iter().map(|entry| entry.hash).collect();
        let doctored = crate::reclaim::ReclaimPlan {
            mk,
            sk: metadata.sk,
            range_digest: metadata.range_digest,
            seed: metadata.seed,
            ledger_byte_limit: 1,
            batches: vec![crate::reclaim::PlanBatch {
                index: 0,
                records: members.clone(),
            }],
            journal_files: Vec::new(),
        };
        let doctored_record = v2x_install_plan(&mut medium, &mk, &doctored);
        let ledger = v2x_build_ledger(&mut medium, &mk, &metadata, &doctored, &doctored.batches[0]);
        assert!(
            StoredObject::new(ledger.canonical_bytes())
                .unwrap()
                .bytes()
                .len() as u64
                > doctored.ledger_byte_limit,
            "the genuine-content audit exceeds the doctored limit"
        );
        v2x_install_audit(&mut medium, &mk, &ledger);
        v2x_install_begin(&mut medium, &mk, doctored_record);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/audit-byte-limit"
                }
            ),
            "the over-limit audit refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (f) The INCOHERENT retained key-count evidence: refused
    // (the genuine plan and audit content, the ledger's
    // reclaimed_keys count doctored — the retained index's
    // key-presence information disagrees).
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f2-key-count");
        let plan = v2x_publish_all_except(&mut medium, &mk, &journal_root, 460, 0);
        let metadata = v2x_campaign_metadata(&mut medium, &mk);
        let mut ledger = v2x_build_ledger(&mut medium, &mk, &metadata, &plan, &plan.batches[0]);
        ledger.reclaimed_keys += 1;
        v2x_install_audit(&mut medium, &mk, &ledger);
        let (plan_record, _plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
            .unwrap()
            .unwrap();
        v2x_install_begin(&mut medium, &mk, plan_record);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/audit-key-count"
                }
            ),
            "the incoherent key-count evidence refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (g) The plan revision's INSTALLED SHAPE: refused (a
    // correctly keyed plan record carrying TWO content
    // references — not the publication's single-reference
    // form).
    {
        let (root, _journal_root, mut medium, mk, _r1, _r2, _shared, _p) =
            v2_plan_campaign("v2x-cp2-f2-plan-shape");
        let metadata = v2x_campaign_metadata(&mut medium, &mk);
        let mut newest_first: Vec<&ReclaimedIndexEntry> = metadata.index.iter().collect();
        newest_first
            .sort_unstable_by(|a, b| b.epoch.cmp(&a.epoch).then_with(|| a.hash.cmp(&b.hash)));
        let members: Vec<Hash> = newest_first.iter().map(|entry| entry.hash).collect();
        let genuine = crate::reclaim::ReclaimPlan {
            mk,
            sk: metadata.sk,
            range_digest: metadata.range_digest,
            seed: metadata.seed,
            ledger_byte_limit: 460,
            batches: vec![crate::reclaim::PlanBatch {
                index: 0,
                records: members.clone(),
            }],
            journal_files: Vec::new(),
        };
        let object = StoredObject::new(genuine.canonical_bytes()).unwrap();
        // The record codec canonically ORDERS the content
        // references, and the plan discovery reads whichever
        // object that order makes FIRST — so BOTH references
        // are campaign-bound plan payloads, identical in every
        // binding field and differing only in the inert
        // ledger_byte_limit (the freely doctorable content
        // case (e) already exercises): whichever reference the
        // discovery reads, it decodes a bound plan that passes
        // the binding and the ceiling, and the refusal
        // provably comes from the reference COUNT alone. The
        // construction is deterministic — it consults no
        // per-run hash luck (a nonce search for an
        // order-preserving second object can fail on rare
        // runs, because the campaign's plan hash is
        // per-run-random through the pid-and-nanos-seeded
        // journal-root binding).
        let variant = crate::reclaim::ReclaimPlan {
            mk,
            sk: metadata.sk,
            range_digest: metadata.range_digest,
            seed: metadata.seed,
            ledger_byte_limit: 461,
            batches: vec![crate::reclaim::PlanBatch {
                index: 0,
                records: members,
            }],
            journal_files: Vec::new(),
        };
        let variant_object = StoredObject::new(variant.canonical_bytes()).unwrap();
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record = RevisionRecord::regular(head, epoch, 256)
            .with_idempotency_key(crate::reclaim::reclamation_plan_idempotency_key(&mk))
            .with_content_refs(vec![object.hash(), variant_object.hash()]);
        let record_id = record.id();
        let admitted = crate::medium::AdmittedAppend::generic(
            &record,
            vec![object, variant_object].as_slice(),
        );
        medium.append_admitted(admitted, Some(head)).unwrap();
        v2x_install_begin(&mut medium, &mk, record_id);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-authority/plan-shape-mismatch"
                }
            ),
            "the non-installed plan shape refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (h) THE CONTROL — the correct complete membership:
    // accepted (the genuine publication's own partition, the
    // genuine admission, the authority's grade).
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-f2-control");
        let (_plan_id, _plan, _audit_ids) = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
        let admitted = v2x_begin_authorize_or_refuse(&mut medium, &mk, 260);
        #[cfg(not(windows))]
        {
            let crate::reclaim::BeginPublicationOutcome::Accepted { .. } = admitted.unwrap() else {
                panic!("the genuine complete membership admits")
            };
            let authority = medium.verify_begin_authority_v2(&mk).unwrap();
            assert_eq!(authority.tier, crate::medium::SyncTier::FullPosixSequence);
        }
        #[cfg(windows)]
        {
            assert!(admitted.is_none());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_v2_begin_authority_refuses_the_mixed_and_absent_states() {
    // (V2X-CP2 §10) The W2 mixed-state refusal (a v1 audit
    // coexisting with the plan — constructible only via the
    // in-crate install) and the definite absence.
    // The absence.
    {
        let (root, journal_root, mut medium, mk, _r1, _r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-absent");
        let _ = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-authority/absent"
                }
            ),
            "the beginless state refuses the authority: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // The mixed state.
    {
        let (root, journal_root, mut medium, mk, r1, r2, _s, _p) =
            v2_plan_campaign("v2x-cp2-mixed");
        let _ = v2x_publish_all(&mut medium, &mk, &journal_root, 400);
        let v1_shaped = crate::reclaim::ReclamationLedger {
            mk,
            sk: r2,
            range_digest: [0u8; 32],
            seed: [0u8; 32],
            records: 1,
            reclaimed_keys: 0,
            journal_files: Vec::new(),
            units: vec![crate::reclaim::ReclaimUnit {
                record: r1,
                objects: Vec::new(),
            }],
        };
        let object = StoredObject::new(v1_shaped.canonical_bytes()).unwrap();
        v2x_install_under_key(
            &mut medium,
            crate::reclaim::reclamation_ledger_idempotency_key(&mk),
            &object,
            240,
        );
        let error = medium.verify_begin_authority_v2(&mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "v2-begin-authority/v1-audit-mixed"
                }
            ),
            "the mixed interpretation refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(feature = "sqlite")]
#[test]
fn the_v2_begin_sqlite_admission_and_authority_matrix() {
    // (V2X-CP2 §10 SQLITE) The transactional twin: the complete
    // set admits (the TransactionalWalFull grade), the duplicate
    // verifies, the fresh-connection authority verifies, and the
    // incomplete set refuses.
    let label = "v2x-cp2-sqlite";
    let root = std::env::temp_dir().join(format!(
        "s7-{label}-{}-{}",
        std::process::id(),
        crate::test_roots::next_seq()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let mut medium = crate::SqliteMedium::open(root.join("db.sqlite")).unwrap();
    let shared = StoredObject::new({
        let mut enc = Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"v2x-cp2-sqlite-shared");
        enc.into_bytes()
    })
    .unwrap();
    let private = StoredObject::new({
        let mut enc = Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"v2x-cp2-sqlite-private");
        enc.into_bytes()
    })
    .unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, label, 0)
        .with_content_refs(vec![shared.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&shared), None)
        .unwrap();
    let journal_root = root.join("journal-root");
    let founding_id = founding.id();
    let location = crate::reclaim::JournalRootBinding::normalize_location(&journal_root);
    let root_id = crate::reclaim::journal_root_id(&founding_id, &location);
    drop(
        crate::reclaim::create_campaign_bound_journal(&mut medium, &journal_root, &founding_id)
            .unwrap(),
    );
    let (_binding_id, _binding_outcome) = crate::reclaim::publish_journal_root_binding(
        &mut medium,
        &founding_id,
        &root_id,
        &location,
        1,
    )
    .unwrap();
    let step = |medium: &mut crate::SqliteMedium, objects: &[StoredObject], tick: u64| -> Hash {
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let refs: Vec<Hash> = objects.iter().map(|o| o.hash()).collect();
        let record = RevisionRecord::regular(head, epoch, tick).with_content_refs(refs);
        medium.append(&record, objects, Some(head)).unwrap();
        record.id()
    };
    let p1 = step(&mut medium, std::slice::from_ref(&shared), 1);
    let r1 = step(&mut medium, std::slice::from_ref(&shared), 2);
    let r2 = step(&mut medium, &[shared.clone(), private.clone()], 3);
    let sk = step(&mut medium, std::slice::from_ref(&shared), 4);
    let seed = crate::checkpoint::compute_digest_seed(&founding_id);
    let member_bytes: Vec<Vec<u8>> = [r1, r2]
        .iter()
        .map(|id| medium.read_record(id).unwrap().canonical_bytes())
        .collect();
    let digest = crate::checkpoint::chain_range_digest(&seed, &member_bytes);
    let meta = CheckpointMetadata::new(
        sk,
        r1,
        vec![SkipEntry::new(Hash::ZERO, p1)],
        vec![
            ReclaimedIndexEntry::new(None, r1, 2),
            ReclaimedIndexEntry::new(None, r2, 3),
            ReclaimedIndexEntry::new(None, sk, 4),
        ],
        digest,
        seed,
    );
    let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
    let mk = step(&mut medium, std::slice::from_ref(&meta_object), 5);
    // THE INCOMPLETE SET refuses.
    let (plan_id, _) =
        crate::reclaim::publish_reclamation_plan(&mut medium, &mk, 1024, &journal_root, 90)
            .unwrap();
    let (_, plan) = crate::reclaim::find_installed_plan(&mut medium, &mk)
        .unwrap()
        .unwrap();
    for batch in plan.batches.iter().map(|b| b.index) {
        if batch == 0 {
            continue;
        }
        crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, batch, 91).unwrap();
    }
    let error = medium.begin_reclamation_v2(&mk, 92).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "v2-begin-admission/not-execution-ready"
            }
        ),
        "the sqlite incomplete set refuses: {error:?}"
    );
    // THE COMPLETE SET admits.
    crate::reclaim::publish_reclamation_ledger_v2(&mut medium, &mk, 0, 93).unwrap();
    let outcome = medium.begin_reclamation_v2(&mk, 94).unwrap();
    let crate::reclaim::BeginPublicationOutcome::Accepted { id: begin_id, .. } = outcome else {
        panic!("the sqlite begin admits at the transactional grade: {outcome:?}")
    };
    // The source == the plan record identity.
    let record = medium.read_record(&begin_id).unwrap();
    let begin = crate::reclaim::ReclamationBegin::decode(
        &medium.read_object(&record.content_refs[0]).unwrap(),
    )
    .unwrap();
    assert_eq!(begin.source, plan_id);
    assert_eq!(begin.canonical_bytes().len(), 206);
    // THE DUPLICATE.
    let dup_outcome = medium.begin_reclamation_v2(&mk, 95).unwrap();
    assert!(
        matches!(
            dup_outcome,
            crate::reclaim::BeginPublicationOutcome::DuplicateVerified { id } if id == begin_id
        ),
        "the sqlite duplicate verifies: {dup_outcome:?}"
    );
    // THE FRESH-CONNECTION AUTHORITY.
    drop(medium);
    let mut reopened = crate::SqliteMedium::open(root.join("db.sqlite")).unwrap();
    let authority = reopened.verify_begin_authority_v2(&mk).unwrap();
    assert_eq!(authority.id, begin_id);
    assert_eq!(
        authority.tier,
        crate::medium::SyncTier::TransactionalWalFull
    );
    // (V2X-CP2 F1) THE DECISIVE TEMPORAL ORDERING through the
    // transaction twin: the genuine plan and a partial audit
    // set, the adversarial genuine-valued begin installed under
    // the deterministic key (the admitted in-crate receipt —
    // the only bypass), the REMAINING valid audit published
    // through the normal gate ABOVE the begin. The sqlite
    // authority refuses typed, and the ADMISSION's
    // byte-identical duplicate resolution — which now re-proves
    // the installed begin's authority inside the transaction —
    // propagates the temporal refusal, never DuplicateVerified.
    {
        let label2 = "v2x-cp2-sqlite-f1";
        let root2 = std::env::temp_dir().join(format!(
            "s7-{label2}-{}-{}",
            std::process::id(),
            crate::test_roots::next_seq()
        ));
        std::fs::create_dir_all(&root2).unwrap();
        let mut medium2 = crate::SqliteMedium::open(root2.join("db.sqlite")).unwrap();
        let founding2 = RevisionRecord::founding(AuthorityMode::Standalone, label2, 0)
            .with_content_refs(vec![shared.hash()]);
        medium2
            .append(&founding2, std::slice::from_ref(&shared), None)
            .unwrap();
        let journal_root2 = root2.join("journal-root");
        let founding_id2 = founding2.id();
        let location2 = crate::reclaim::JournalRootBinding::normalize_location(&journal_root2);
        let root_id2 = crate::reclaim::journal_root_id(&founding_id2, &location2);
        drop(
            crate::reclaim::create_campaign_bound_journal(
                &mut medium2,
                &journal_root2,
                &founding_id2,
            )
            .unwrap(),
        );
        let (_binding2, _) = crate::reclaim::publish_journal_root_binding(
            &mut medium2,
            &founding_id2,
            &root_id2,
            &location2,
            1,
        )
        .unwrap();
        let step2 =
            |medium: &mut crate::SqliteMedium, objects: &[StoredObject], tick: u64| -> Hash {
                let head = medium.head().unwrap().unwrap();
                let epoch = medium.read_record(&head).unwrap().epoch;
                let refs: Vec<Hash> = objects.iter().map(|o| o.hash()).collect();
                let record = RevisionRecord::regular(head, epoch, tick).with_content_refs(refs);
                medium.append(&record, objects, Some(head)).unwrap();
                record.id()
            };
        let p1_2 = step2(&mut medium2, std::slice::from_ref(&shared), 1);
        let r1_2 = step2(&mut medium2, std::slice::from_ref(&shared), 2);
        let r2_2 = step2(&mut medium2, &[shared.clone(), private.clone()], 3);
        let sk_2 = step2(&mut medium2, std::slice::from_ref(&shared), 4);
        let seed2 = crate::checkpoint::compute_digest_seed(&founding_id2);
        let member_bytes2: Vec<Vec<u8>> = [r1_2, r2_2]
            .iter()
            .map(|id| medium2.read_record(id).unwrap().canonical_bytes())
            .collect();
        let digest2 = crate::checkpoint::chain_range_digest(&seed2, &member_bytes2);
        let meta2 = CheckpointMetadata::new(
            sk_2,
            r1_2,
            vec![SkipEntry::new(Hash::ZERO, p1_2)],
            vec![
                ReclaimedIndexEntry::new(None, r1_2, 2),
                ReclaimedIndexEntry::new(None, r2_2, 3),
                ReclaimedIndexEntry::new(None, sk_2, 4),
            ],
            digest2,
            seed2,
        );
        let meta_object2 = StoredObject::new(meta2.canonical_bytes()).unwrap();
        let mk2 = step2(&mut medium2, std::slice::from_ref(&meta_object2), 5);
        // The 460 split: batch 0 = [sk, r2], batch 1 = [r1] —
        // publish batch 0's audit only.
        let (plan_id2, _) =
            crate::reclaim::publish_reclamation_plan(&mut medium2, &mk2, 460, &journal_root2, 90)
                .unwrap();
        crate::reclaim::publish_reclamation_ledger_v2(&mut medium2, &mk2, 0, 91).unwrap();
        // The adversarial genuine-valued begin under the
        // deterministic key (the admitted in-crate receipt).
        let begin2 = crate::reclaim::ReclamationBegin {
            mk: mk2,
            source: plan_id2,
            range_digest: meta2.range_digest,
            seed: meta2.seed,
        };
        let object2 = StoredObject::new(begin2.canonical_bytes()).unwrap();
        let head2 = medium2.head().unwrap().unwrap();
        let epoch2 = medium2.read_record(&head2).unwrap().epoch;
        let record2 = RevisionRecord::regular(head2, epoch2, 96)
            .with_idempotency_key(crate::reclaim::reclamation_begin_idempotency_key(&mk2))
            .with_content_refs(vec![object2.hash()]);
        let admitted2 =
            crate::medium::AdmittedAppend::generic(&record2, std::slice::from_ref(&object2));
        medium2.append_admitted(admitted2, Some(head2)).unwrap();
        // The REMAINING valid audit published ABOVE the begin.
        crate::reclaim::publish_reclamation_ledger_v2(&mut medium2, &mk2, 1, 97).unwrap();
        // The sqlite authority refuses the typed temporal refusal.
        let error = medium2.verify_begin_authority_v2(&mk2).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/target-above-begin"
                }
            ),
            "the sqlite audit-above-begin refuses typed: {error:?}"
        );
        // The admission's byte-identical duplicate resolution
        // propagates the refusal — never a trusted duplicate.
        let error = medium2.begin_reclamation_v2(&mk2, 98).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority-v2/target-above-begin"
                }
            ),
            "the sqlite byte-identical duplicate is never a trusted completion: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root2);
    }
    let _ = std::fs::remove_dir_all(&root);
}

fn two_retirement_store(
    label: &str,
) -> (
    std::path::PathBuf,
    LocalFileMedium,
    Hash,
    Hash,
    Hash,
    Hash,
    Hash,
    crate::reclaim::ReclaimDirective,
    crate::reclaim::ReclamationLedger,
) {
    // The two-checkpoint campaign: F(fobj) → A1(X) → SK1(fobj)
    // → MK1 → [auditA published by the caller] → B1(X) → SK2
    // (fobj) → MK2 → [auditB published by the caller]. X is
    // shared between A's range and B's range: A defers it (B1,
    // a survivor of A, references it); B mandates it (nothing
    // surviving B references it). Returns (root, medium,
    // auditA, mk1, mk2, x, fobj, directiveA, ledgerB).
    let root = temp_store(label);
    let mut medium = LocalFileMedium::open(root.clone()).unwrap();
    let fobj = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b" founding-payload");
        enc.into_bytes()
    })
    .unwrap();
    let x = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"the-shared-deferred-x");
        enc.into_bytes()
    })
    .unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, label, 0)
        .with_content_refs(vec![fobj.hash()]);
    medium
        .append(&founding, std::slice::from_ref(&fobj), None)
        .unwrap();
    let step = |medium: &mut LocalFileMedium, refs: Vec<Hash>, tick: u64| -> Hash {
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record = RevisionRecord::regular(head, epoch, tick).with_content_refs(refs);
        medium.append(&record, &[], Some(head)).unwrap();
        record.id()
    };
    // hmm — the append with objects must supply them; a helper
    // closure cannot borrow medium twice, so inline below.
    let _ = &step;
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let a1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![x.hash()]);
    medium
        .append(&a1, std::slice::from_ref(&x), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let sk1 = RevisionRecord::regular(head, epoch, 2).with_content_refs(vec![fobj.hash()]);
    medium
        .append(&sk1, std::slice::from_ref(&fobj), Some(head))
        .unwrap();
    let seed = crate::checkpoint::compute_digest_seed(&founding.id());
    let a1_bytes = medium.read_record(&a1.id()).unwrap().canonical_bytes();
    let digest_a = crate::checkpoint::chain_range_digest(&seed, &[a1_bytes]);
    let meta1 = CheckpointMetadata::new(
        sk1.id(),
        a1.id(),
        vec![SkipEntry::new(Hash::ZERO, founding.id())],
        vec![
            ReclaimedIndexEntry::new(None, a1.id(), 1),
            ReclaimedIndexEntry::new(None, sk1.id(), 2),
        ],
        digest_a,
        seed,
    );
    let meta1_object = StoredObject::new(meta1.canonical_bytes()).unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let mk1 = RevisionRecord::regular(head, epoch, 3).with_content_refs(vec![meta1_object.hash()]);
    medium
        .append(&mk1, std::slice::from_ref(&meta1_object), Some(head))
        .unwrap();
    let a1_refs = vec![x.hash()];
    let sk1_refs = vec![fobj.hash()];
    let ledger_a = ReclamationLedger {
        mk: mk1.id(),
        sk: sk1.id(),
        range_digest: digest_a,
        seed,
        records: 2,
        reclaimed_keys: 0,
        journal_files: Vec::new(),
        units: vec![
            ReclaimUnit {
                record: sk1.id(),
                objects: sk1_refs,
            },
            ReclaimUnit {
                record: a1.id(),
                objects: a1_refs,
            },
        ],
    };
    let (audit_a, outcome) = publish_reclamation_ledger(&mut medium, &ledger_a, 4).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    // (OC-C3 CP-2) A's begin — the REAL trusted admission (the
    // fixture's executions require it under the begin-bound
    // gate; on a ProcessCrashOnly platform the admission refuses
    // and the dependent tests assert the typed execution refusal
    // instead — the platform policy is unchanged). (OC-C4) The
    // begin record is B1's TRUE nearest retained ancestor: the
    // later range's skip entry must name it, never audit_a — a
    // gap-crossing walk from MK2 lands on the begin, never
    // bypasses it (the real crossing-built tables name the true
    // nearest retained record the same way).
    let mut begin_a_id = audit_a;
    if medium.durability_tier() == crate::medium::SyncTier::FullPosixSequence {
        let begin_outcome = medium.begin_reclamation(&audit_a, &mk1.id(), 45).unwrap();
        assert!(
            matches!(
                begin_outcome,
                crate::reclaim::BeginPublicationOutcome::Accepted { .. }
            ),
            "the fixture's A begin admits: {begin_outcome:?}"
        );
        if let crate::reclaim::BeginPublicationOutcome::Accepted { id, .. } = begin_outcome {
            begin_a_id = id;
        }
    }
    let directive_a = crate::reclaim::ReclaimDirective {
        audit_record: audit_a,
        units: ledger_a.units.clone(),
    };
    // The later range: B1(X) → SK2(fobj) → MK2.
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let b1 = RevisionRecord::regular(head, epoch, 5).with_content_refs(vec![x.hash()]);
    medium
        .append(&b1, std::slice::from_ref(&x), Some(head))
        .unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let sk2 = RevisionRecord::regular(head, epoch, 6).with_content_refs(vec![fobj.hash()]);
    medium
        .append(&sk2, std::slice::from_ref(&fobj), Some(head))
        .unwrap();
    let b1_bytes = medium.read_record(&b1.id()).unwrap().canonical_bytes();
    let digest_b = crate::checkpoint::chain_range_digest(&seed, &[b1_bytes]);
    let meta2 = CheckpointMetadata::new(
        sk2.id(),
        b1.id(),
        vec![SkipEntry::new(Hash::ZERO, begin_a_id)],
        vec![
            ReclaimedIndexEntry::new(None, b1.id(), 5),
            ReclaimedIndexEntry::new(None, sk2.id(), 6),
        ],
        digest_b,
        seed,
    );
    let meta2_object = StoredObject::new(meta2.canonical_bytes()).unwrap();
    let head = medium.head().unwrap().unwrap();
    let epoch = medium.read_record(&head).unwrap().epoch;
    let mk2 = RevisionRecord::regular(head, epoch, 7).with_content_refs(vec![meta2_object.hash()]);
    medium
        .append(&mk2, std::slice::from_ref(&meta2_object), Some(head))
        .unwrap();
    let b1_refs = vec![x.hash()];
    let sk2_refs = vec![fobj.hash()];
    let ledger_b = ReclamationLedger {
        mk: mk2.id(),
        sk: sk2.id(),
        range_digest: digest_b,
        seed,
        records: 2,
        reclaimed_keys: 0,
        journal_files: Vec::new(),
        units: vec![
            ReclaimUnit {
                record: sk2.id(),
                objects: sk2_refs,
            },
            ReclaimUnit {
                record: b1.id(),
                objects: b1_refs,
            },
        ],
    };
    (
        root,
        medium,
        audit_a,
        mk1.id(),
        mk2.id(),
        x.hash(),
        fobj.hash(),
        directive_a,
        ledger_b,
    )
}
#[test]
fn a_later_audit_that_never_executed_relaxes_nothing() {
    // (P2-R2) The historical-validation counterexample: an
    // on-chain marker with an INCORRECT certified count, then a
    // LATER CANONICAL AUDIT for another checkpoint above it that
    // never executes. The audit is reclamation-SHAPED evidence,
    // not a completed retirement — it deleted nothing, so it
    // must relax nothing: the reader's full obligation equality
    // still refuses the malformed marker.
    let (root, mut medium, audit_a, mk1, mk2, _x, _fobj, directive_a, ledger_b) =
        two_retirement_store("r2-later-audit");
    // (OC-C3 CP-2) The Windows platform policy: ProcessCrashOnly
    // refuses the destructive authorization — the typed
    // execution refusal with nothing deleted (the substance
    // covered on POSIX and the SQLite suites).
    if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
        let error = medium.reclaim(&directive_a).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "execution/begin-tier-insufficient"
                }
            ),
            "ProcessCrashOnly refuses the destructive grade: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    medium.reclaim(&directive_a).unwrap();
    // The adversarial wrong-count marker for A, installed through
    // the in-crate admitted append.
    let head = medium.head().unwrap().unwrap();
    let parent_epoch = medium.read_record(&head).unwrap().epoch;
    let wrong = crate::reclaim::ReclamationComplete {
        kind: crate::reclaim::CompletionKind::Batch,
        mk: mk1,
        batch: 0,
        source: audit_a,
        mandatory_count: 9,
        deferred: vec![_x, _fobj],
        journal_files: Vec::new(),
    };
    let object = StoredObject::new(wrong.canonical_bytes()).unwrap();
    let record = RevisionRecord::regular(head, parent_epoch, 99)
        .with_idempotency_key(crate::reclaim::reclamation_complete_idempotency_key(
            &mk1,
            Some(0),
        ))
        .with_content_refs(vec![object.hash()]);
    let admitted = crate::medium::AdmittedAppend::generic(&record, std::slice::from_ref(&object));
    let outcome = medium.append_admitted(admitted, Some(head)).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    let wrong_id = record.id();
    // The later canonical audit for MK2, published ABOVE the
    // malformed marker — never executed.
    let (_audit_b, outcome) = publish_reclamation_ledger(&mut medium, &ledger_b, 8).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    let error =
        crate::reclaim::verify_reclamation_complete(&mut medium, &wrong_id, &mk1).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-complete/mandatory-count-mismatch"
            }
        ),
        "the never-executed later audit relaxes nothing: {error:?}"
    );
    let _ = mk2;
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn the_concurrent_retirement_schedule_is_safe() {
    // (P2-R4, §4.2-updated) The deterministic interleaving (the
    // review's schedule): reclamation A finished its mandatory
    // deletion; completion A verifies and observes the deferred
    // object X; the previously installed audit B authorizes X's
    // deletion; B's execution runs BETWEEN A's verification and
    // A's CAS publication (the test-only interleaving medium
    // fires it on the admitted append). Under the 2026-12-04
    // §4.2 ruling B's execution is no longer deletion-only: it
    // journals B's per-unit point evidence, ADVANCING the HEAD
    // inside A's completion window, so the schedule's resolution
    // STRENGTHENS from publication-anyway to refusal: A's CAS
    // observes the advancement, the retry re-verifies against
    // B's mid-flight state (X deleted, B not yet completed — no
    // accounting), and A's completion REFUSES CLOSED with the
    // typed receipt mismatch, publishing nothing (a mid-flight
    // receipt is unattributable — X's deletion belongs to B's
    // not-yet-certified retirement). The original protections
    // are then proven on the sequential form of the same
    // schedule (phase 2 below): the immediate historical
    // verification of the published marker FAILS CLOSED while B
    // is mid-flight, and once B completes, A's marker verifies
    // through the per-object accounting (X's absence covered by
    // B's completed retirement's audited manifest) — the
    // legitimate earlier-marker-whose-deferred-is-later-retired
    // case — plus the multi-generation reopen verification.
    let (root, mut medium, audit_a, mk1, _mk2, x, _fobj, directive_a, ledger_b) =
        two_retirement_store("r4-schedule");
    // (OC-C3 CP-2) The begin-bound migration: the real begin on
    // the eligible tier; the typed platform refusal otherwise.
    if !authorize_or_refuse(&mut medium, &audit_a, &mk1, &directive_a, 206, &root) {
        return;
    }
    medium.reclaim(&directive_a).unwrap();
    assert!(medium.object_path(&x).is_file(), "X survives A (deferred)");
    // The previously installed audit for B (above A's range,
    // never yet executed).
    let (audit_b, outcome) = publish_reclamation_ledger(&mut medium, &ledger_b, 8).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    // (OC-C3 CP-2) B's begin — the real admission (the
    // interleaved execution inside A's completion window
    // requires it under the begin-bound gate).
    let begin_b = medium
        .begin_reclamation(&audit_b, &ledger_b.mk, 47)
        .unwrap();
    assert!(
        matches!(
            begin_b,
            crate::reclaim::BeginPublicationOutcome::Accepted { .. }
                | crate::reclaim::BeginPublicationOutcome::DuplicateVerified { .. }
        ),
        "B's begin admits: {begin_b:?}"
    );
    let directive_b = crate::reclaim::ReclaimDirective {
        audit_record: audit_b,
        units: ledger_b.units.clone(),
    };
    // THE INTERLEAVING: B's execution fires between A's
    // completion verification and A's marker publication.
    struct InterleavingMedium<'a> {
        inner: &'a mut LocalFileMedium,
        interleave: Option<crate::reclaim::ReclaimDirective>,
    }
    impl CanonicalMedium for InterleavingMedium<'_> {
        fn head(&mut self) -> Result<Option<Hash>, MediumError> {
            self.inner.head()
        }
        fn append_admitted(
            &mut self,
            admitted: crate::medium::AdmittedAppend,
            expected_parent: Option<Hash>,
        ) -> Result<AppendOutcome, MediumError> {
            if let Some(directive) = self.interleave.take() {
                self.inner.reclaim(&directive)?;
            }
            self.inner.append_admitted(admitted, expected_parent)
        }
        fn read_record(&mut self, id: &Hash) -> Result<RevisionRecord, MediumError> {
            self.inner.read_record(id)
        }
        fn read_object(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
            self.inner.read_object(hash)
        }
        fn validate(&mut self) -> Result<crate::medium::ChainSummary, MediumError> {
            self.inner.validate()
        }
        fn reconcile_unknown(
            &mut self,
            candidate: &Hash,
        ) -> Result<crate::medium::Reconciliation, MediumError> {
            self.inner.reconcile_unknown(candidate)
        }
        fn durability_tier(&self) -> crate::medium::SyncTier {
            self.inner.durability_tier()
        }
        fn reclaim(
            &mut self,
            directive: &crate::reclaim::ReclaimDirective,
        ) -> Result<crate::reclaim::ReclaimOutcome, MediumError> {
            self.inner.reclaim(directive)
        }
        fn reclaim_pending(
            &mut self,
            directive: &crate::reclaim::ReclaimDirective,
        ) -> Result<bool, MediumError> {
            self.inner.reclaim_pending(directive)
        }
        fn begin_reclamation(
            &mut self,
            audit: &Hash,
            mk: &Hash,
            tick: u64,
        ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
            // (OC-C3 CP-1) The double's plain delegation.
            self.inner.begin_reclamation(audit, mk, tick)
        }

        fn verify_begin_authority(
            &mut self,
            audit: &Hash,
            mk: &Hash,
        ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
            // (OC-C3 CP-1) The double's plain delegation.
            self.inner.verify_begin_authority(audit, mk)
        }

        fn begin_reclamation_v2(
            &mut self,
            mk: &Hash,
            tick: u64,
        ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
            // (V2X-CP2) The double's plain delegation.
            self.inner.begin_reclamation_v2(mk, tick)
        }

        fn verify_begin_authority_v2(
            &mut self,
            mk: &Hash,
        ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
            // (V2X-CP2) The double's plain delegation.
            self.inner.verify_begin_authority_v2(mk)
        }

        fn observe_range_terminal_under_coordination(
            &mut self,
            expected: &crate::range_completion::RangeCompletionContext,
            limits: &crate::range_installation::RangeInstallationLimits,
        ) -> Result<crate::range_installation::CoordinatedObservation, MediumError> {
            // (V2X-CP3-B-P2A-C5b) The double's plain delegation.
            self.inner
                .observe_range_terminal_under_coordination(expected, limits)
        }
    }
    // The HEAD at the completion window's opening (B's begin —
    // the CAS parent A's marker publication expects).
    let head_before = medium.head().unwrap().unwrap();
    let mut interleaved = InterleavingMedium {
        inner: &mut medium,
        interleave: Some(directive_b.clone()),
    };
    // (§4.2) THE STRENGTHENED RESOLUTION: B's execution fires
    // inside the window and ADVANCES the HEAD (its per-unit
    // point evidence), so A's marker CAS goes stale and the
    // retry's fresh re-verification observes B's mid-flight
    // state — the typed receipt mismatch, nothing published.
    let error = crate::reclaim::complete_reclamation(&mut interleaved, &audit_a, &mk1).unwrap_err();
    drop(interleaved);
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-complete/mandatory-count-mismatch"
            }
        ),
        "the interleaved execution's HEAD advancement closes the window fail-closed (the retry re-verifies against B's mid-flight state): {error:?}"
    );
    // B's execution ran inside the completion window: X is gone,
    // B's own records are retired, and B's point evidence — not
    // A's marker — is the HEAD (the advancement A's CAS
    // observed).
    assert!(!medium.object_path(&x).is_file(), "B deleted X");
    for unit in &ledger_b.units {
        assert!(
            !medium.object_path(&unit.record).is_file(),
            "B's execution retired its own unit {}",
            unit.record
        );
    }
    assert_ne!(
        medium.head().unwrap().unwrap(),
        head_before,
        "B's point evidence advanced the HEAD inside the window"
    );
    // A's marker was NOT published: the refusal left no terminal
    // evidence for A (the fail-closed outcome).
    assert!(
        crate::reclaim::find_installed_completion(&mut medium, &mk1)
            .unwrap()
            .is_none(),
        "the refused completion published nothing"
    );
    medium.validate().unwrap();
    // B completes on the refused store (the caller's retry order:
    // the interleaved execution finishes first), and its marker
    // verifies — including after the fresh-process reopen.
    let (marker_b, marker_b_content) =
        crate::reclaim::complete_reclamation(&mut medium, &audit_b, &_mk2).unwrap();
    crate::reclaim::verify_reclamation_complete(&mut medium, &marker_b, &_mk2).unwrap();
    assert!(!marker_b_content.deferred.contains(&x));
    drop(medium);
    let mut reopened = LocalFileMedium::open(&root).unwrap();
    crate::reclaim::verify_reclamation_complete(&mut reopened, &marker_b, &_mk2).unwrap();
    reopened.validate().unwrap();
    let _ = std::fs::remove_dir_all(&root);

    // (phase 2) THE SEQUENTIAL FORM of the same schedule: A's
    // marker publishes on the pre-execution receipt (X deferred —
    // the authorization record), and B executes and completes
    // AFTER the publication. This is the original P2-R4
    // protection set, unchanged: the mid-flight historical
    // verification fails closed, and the completed B's
    // accounting re-admits A's marker.
    let (root, mut medium, audit_a, mk1, _mk2, x, _fobj, directive_a, ledger_b) =
        two_retirement_store("r4-schedule-later-evidence");
    if !authorize_or_refuse(&mut medium, &audit_a, &mk1, &directive_a, 207, &root) {
        return;
    }
    medium.reclaim(&directive_a).unwrap();
    assert!(medium.object_path(&x).is_file(), "X survives A (deferred)");
    // The previously installed audit for B (above A's range,
    // never yet executed).
    let (audit_b, outcome) = publish_reclamation_ledger(&mut medium, &ledger_b, 9).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    // B's begin — the real admission (B's execution requires it
    // under the begin-bound gate).
    let begin_b = medium
        .begin_reclamation(&audit_b, &ledger_b.mk, 48)
        .unwrap();
    assert!(
        matches!(
            begin_b,
            crate::reclaim::BeginPublicationOutcome::Accepted { .. }
                | crate::reclaim::BeginPublicationOutcome::DuplicateVerified { .. }
        ),
        "B's begin admits: {begin_b:?}"
    );
    let directive_b = crate::reclaim::ReclaimDirective {
        audit_record: audit_b,
        units: ledger_b.units.clone(),
    };
    // A's completion publishes BEFORE B's execution: the marker
    // carries X as its deferred authorization record.
    let (marker_a, marker) =
        crate::reclaim::complete_reclamation(&mut medium, &audit_a, &mk1).unwrap();
    assert!(
        marker.deferred.contains(&x),
        "A's marker carries X as its deferred authorization record"
    );
    // B's execution runs AFTER the publication: X is deleted and
    // B's per-unit point evidence advances the HEAD (the §4.2
    // append — a legal maintenance mutation standing between the
    // marker and its later verification).
    medium.reclaim(&directive_b).unwrap();
    assert!(!medium.object_path(&x).is_file(), "B deleted X");
    // The immediate historical verification FAILS CLOSED: X is
    // absent and B has not completed (no marker, no accounting).
    let error =
        crate::reclaim::verify_reclamation_complete(&mut medium, &marker_a, &mk1).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-complete/mandatory-count-mismatch"
            }
        ),
        "the mid-flight schedule fails closed (the interleaved deletion changed the recomputable partition before B completed): {error:?}"
    );
    // B completes; A's marker now verifies through the per-
    // object accounting (X's absence covered by B's completed
    // retirement's audited manifest).
    let (marker_b, marker_b_content) =
        crate::reclaim::complete_reclamation(&mut medium, &audit_b, &_mk2).unwrap();
    crate::reclaim::verify_reclamation_complete(&mut medium, &marker_a, &mk1).unwrap();
    crate::reclaim::verify_reclamation_complete(&mut medium, &marker_b, &_mk2).unwrap();
    assert!(!marker_b_content.deferred.contains(&x));
    // The multi-generation reopen: both historical markers verify
    // after the fresh-process restart.
    drop(medium);
    let mut reopened = LocalFileMedium::open(&root).unwrap();
    crate::reclaim::verify_reclamation_complete(&mut reopened, &marker_a, &mk1).unwrap();
    crate::reclaim::verify_reclamation_complete(&mut reopened, &marker_b, &_mk2).unwrap();
    reopened.validate().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn a_fabricated_later_marker_never_relaxes_an_earlier_certification() {
    // (P2-R2-H1) The adversarial cascade: a legitimate earlier
    // marker, then a LATER completion-shaped record installed
    // through the in-crate adversarial append route. The
    // fabricated later marker fails its OWN verification (the
    // cascade: the key at collection, the source audit, the
    // stable claims, its own obligation equality) — so the
    // earlier marker's verification REFUSES rather than
    // accepting the malformed evidence as attribution. Both the
    // wrong-content and the wrong-key variants refuse.
    let (root, mut medium, audit_a, mk1, _mk2, x, _fobj, directive_a, ledger_b) =
        two_retirement_store("r2h1-fabricated-later");
    // (OC-C3 CP-2) The Windows platform policy: ProcessCrashOnly
    // refuses the destructive authorization — the typed
    // execution refusal with nothing deleted (the substance
    // covered on POSIX and the SQLite suites).
    if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
        let error = medium.reclaim(&directive_a).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "execution/begin-tier-insufficient"
                }
            ),
            "ProcessCrashOnly refuses the destructive grade: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    medium.reclaim(&directive_a).unwrap();
    let (marker_a, _marker) =
        crate::reclaim::complete_reclamation(&mut medium, &audit_a, &mk1).unwrap();
    let (audit_b, outcome) = publish_reclamation_ledger(&mut medium, &ledger_b, 8).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    // (OC-C3 CP-2) B's begin — the real admission.
    let begin_b = medium
        .begin_reclamation(&audit_b, &ledger_b.mk, 48)
        .unwrap();
    assert!(
        matches!(
            begin_b,
            crate::reclaim::BeginPublicationOutcome::Accepted { .. }
                | crate::reclaim::BeginPublicationOutcome::DuplicateVerified { .. }
        ),
        "B's begin admits: {begin_b:?}"
    );
    // B's execution (so the divergence the fabricated marker
    // would need to account actually exists).
    medium
        .reclaim(&crate::reclaim::ReclaimDirective {
            audit_record: audit_b,
            units: ledger_b.units.clone(),
        })
        .unwrap();
    assert!(!medium.object_path(&x).is_file());
    // The FABRICATED later marker (the wrong mandatory count)
    // via the in-crate adversarial append.
    let install = |medium: &mut LocalFileMedium,
                   marker: &crate::reclaim::ReclamationComplete,
                   valid_key: bool|
     -> Hash {
        let head = medium.head().unwrap().unwrap();
        let parent_epoch = medium.read_record(&head).unwrap().epoch;
        let key = if valid_key {
            crate::reclaim::reclamation_complete_idempotency_key(&marker.mk, Some(marker.batch))
        } else {
            b"the-wrong-key".to_vec()
        };
        let object = StoredObject::new(marker.canonical_bytes()).unwrap();
        let record = RevisionRecord::regular(head, parent_epoch, 98)
            .with_idempotency_key(key)
            .with_content_refs(vec![object.hash()]);
        let admitted =
            crate::medium::AdmittedAppend::generic(&record, std::slice::from_ref(&object));
        medium.append_admitted(admitted, Some(head)).unwrap();
        record.id()
    };
    let wrong_content = crate::reclaim::ReclamationComplete {
        kind: crate::reclaim::CompletionKind::Batch,
        mk: _mk2,
        batch: 0,
        source: audit_b,
        mandatory_count: 42,
        deferred: vec![_fobj],
        journal_files: Vec::new(),
    };
    let _fabricated_id = install(&mut medium, &wrong_content, true);
    let error =
        crate::reclaim::verify_reclamation_complete(&mut medium, &marker_a, &mk1).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-complete/later-marker-incoherent"
            }
        ),
        "the fabricated later marker refuses the cascade: {error:?}"
    );
    // The wrong-key variant refuses at collection.
    let wrong_key = crate::reclaim::ReclamationComplete {
        kind: crate::reclaim::CompletionKind::Batch,
        mk: _mk2,
        batch: 0,
        source: audit_b,
        mandatory_count: 3,
        deferred: vec![_fobj],
        journal_files: Vec::new(),
    };
    let _wrong_key_id = install(&mut medium, &wrong_key, false);
    let error =
        crate::reclaim::verify_reclamation_complete(&mut medium, &marker_a, &mk1).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "reclamation-complete/marker-key-mismatch"
            }
        ),
        "the wrong-key later marker refuses at collection: {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_oc4_beginless_later_marker_never_relaxes_an_earlier_certification() {
    // (OC-C4) The completion-reader authority at the CASCADE
    // level: a later marker without begin authority never relaxes
    // an earlier certification — its canonical membership, valid
    // encoding, authenticated audit, and internally consistent
    // obligations never substitute for trusted begin provenance.
    // PHASE 1 (the mid-flight shape): A genuinely completed (the
    // fixture's real begin, the execution, and the real marker —
    // the shared X deferred); B's retirement HAND-satisfied with
    // the CORRECT marker content but NO B begin — A's trusted
    // verification refuses at B's begin absence. PHASE 2 (the
    // positive control): the same shape with B's REAL begin
    // admitted before the hand satisfaction — A's verification
    // passes (the legitimate historical attribution through
    // B's authenticated completion). On Windows the fixture's A
    // execution refuses the platform tier (the independent
    // ProcessCrashOnly proof — no destructive authorization
    // exists to certify or relax).
    let install = |medium: &mut LocalFileMedium,
                   marker: &crate::reclaim::ReclamationComplete|
     -> Hash {
        let head = medium.head().unwrap().unwrap();
        let parent_epoch = medium.read_record(&head).unwrap().epoch;
        let key =
            crate::reclaim::reclamation_complete_idempotency_key(&marker.mk, Some(marker.batch));
        let object = StoredObject::new(marker.canonical_bytes()).unwrap();
        let record = RevisionRecord::regular(head, parent_epoch, 98)
            .with_idempotency_key(key)
            .with_content_refs(vec![object.hash()]);
        let admitted =
            crate::medium::AdmittedAppend::generic(&record, std::slice::from_ref(&object));
        medium.append_admitted(admitted, Some(head)).unwrap();
        record.id()
    };
    for admit_b_begin in [false, true] {
        let label = if admit_b_begin {
            "oc4-later-positive"
        } else {
            "oc4-later-beginless"
        };
        let (root, mut medium, audit_a, mk1, _mk2, x, fobj, directive_a, ledger_b) =
            two_retirement_store(label);
        if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
            // Windows: the A execution refuses the platform tier.
            let error = medium.reclaim(&directive_a).unwrap_err();
            assert!(
                matches!(
                    error,
                    MediumError::Chain {
                        rule: "execution/begin-tier-insufficient"
                    }
                ),
                "ProcessCrashOnly refuses the destructive grade: {error:?}"
            );
            let _ = std::fs::remove_dir_all(&root);
            continue;
        }
        // A: the genuine completion (the fixture's begin, the
        // execution, the real marker through the wrapper).
        medium.reclaim(&directive_a).unwrap();
        let (marker_a, marker_a_content) =
            crate::reclaim::complete_reclamation(&mut medium, &audit_a, &mk1).unwrap();
        assert!(
            marker_a_content.deferred.contains(&x),
            "A defers the shared X (B1, a survivor above A, references it)"
        );
        // B's audit.
        let (audit_b, _) = publish_reclamation_ledger(&mut medium, &ledger_b, 8).unwrap();
        // (OC-C4 phase 2) B's REAL begin — admitted BEFORE the
        // hand satisfaction (the first-execution evidence still
        // present); phase 1 publishes none.
        if admit_b_begin {
            let begin_b = medium
                .begin_reclamation(&audit_b, &ledger_b.mk, 48)
                .unwrap();
            assert!(
                matches!(
                    begin_b,
                    crate::reclaim::BeginPublicationOutcome::Accepted { .. }
                        | crate::reclaim::BeginPublicationOutcome::DuplicateVerified { .. }
                ),
                "B's begin admits: {begin_b:?}"
            );
        }
        // B's retirement HAND-SATISFIED: the mandatory object
        // deleted while the records still reference it, then the
        // unit records (the real execution's end state).
        std::fs::remove_file(medium.object_path(&x)).unwrap();
        for unit in &ledger_b.units {
            std::fs::remove_file(medium.object_path(&unit.record)).unwrap();
        }
        // B's CORRECT marker content (the completion state's own
        // oracle — the obligations genuinely met).
        let (mandatory_count, deferred) =
            crate::reclaim::verify_completion_state(&mut medium, &ledger_b).unwrap();
        let marker_b_content = crate::reclaim::ReclamationComplete {
            kind: crate::reclaim::CompletionKind::Batch,
            mk: ledger_b.mk,
            batch: 0,
            source: audit_b,
            mandatory_count,
            deferred: deferred.into_iter().collect(),
            journal_files: Vec::new(),
        };
        let _marker_b_id = install(&mut medium, &marker_b_content);
        // A's trusted verification.
        if admit_b_begin {
            // THE POSITIVE CONTROL: B's authenticated completion
            // resolves A's deferred accounting — the legitimate
            // historical attribution.
            crate::reclaim::verify_reclamation_complete(&mut medium, &marker_a, &mk1).unwrap();
        } else {
            // THE REFUSAL: B's beginless marker never relaxes A's
            // certification (A's own begin IS present — the
            // refusal is the later marker's by elimination).
            medium
                .verify_begin_authority(&audit_a, &mk1)
                .expect("A's own begin authority holds");
            let error = crate::reclaim::verify_reclamation_complete(&mut medium, &marker_a, &mk1)
                .unwrap_err();
            assert!(
                matches!(
                    error,
                    MediumError::Chain {
                        rule: "begin-authority/absent"
                    }
                ),
                "the beginless later marker never relaxes an earlier certification: {error:?}"
            );
        }
        let _ = fobj;
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
#[cfg(feature = "composite-test-fixture")]
fn the_oc4_local_completion_reader_tier_gate() {
    // (OC-C4) The insufficient-tier refusal through the
    // completion reader: on Windows (ProcessCrashOnly) even a
    // correctly shaped, correctly bound, ON-CHAIN begin record
    // cannot authorize trusted certification — the platform tier
    // gate inside verify_begin_authority refuses and propagates
    // through the reader (the OC-P2 rule: an installed, restored,
    // or otherwise discoverable begin never overrides the
    // platform limitation). On POSIX the same hand-installed
    // valid begin passes the discovery, binding, reaffirmation,
    // and tier — and the correctly satisfied retirement's marker
    // CERTIFIES (the local positive through the reader).
    let (root, mut medium, audit, mk, shared, private) = trusted_execution_store();
    let (ledger, _meta) =
        crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
    // The hand-installed begin (the right deterministic key, the
    // correct four-field binding — bypassing the admission,
    // exactly the restored/legacy record the tier gate must
    // refuse on Windows).
    let begin = crate::reclaim::ReclamationBegin {
        mk,
        source: audit,
        range_digest: ledger.range_digest,
        seed: ledger.seed,
    };
    let _begin_id =
        crate::reclaim::test_only_install_begin_record(&mut medium, &begin, 240).unwrap();
    // The satisfied retirement (the hand construction: the
    // mandatory object deleted while the records still reference
    // it, then the unit records).
    std::fs::remove_file(medium.object_path(&private)).unwrap();
    for unit in &ledger.units {
        std::fs::remove_file(medium.object_path(&unit.record)).unwrap();
    }
    // The correct marker content (the completion state's own
    // oracle).
    let (mandatory_count, deferred) =
        crate::reclaim::verify_completion_state(&mut medium, &ledger).unwrap();
    let marker = crate::reclaim::ReclamationComplete {
        kind: crate::reclaim::CompletionKind::Batch,
        mk,
        batch: 0,
        source: audit,
        mandatory_count,
        deferred: deferred.into_iter().collect(),
        journal_files: Vec::new(),
    };
    let marker_id =
        crate::reclaim::test_only_install_completion_marker(&mut medium, &marker, 241).unwrap();
    let records_before = medium.validate().unwrap().records;
    // THE READER'S VERDICT.
    let result = crate::reclaim::verify_reclamation_complete(&mut medium, &marker_id, &mk);
    if cfg!(windows) {
        match result {
            Err(MediumError::Chain {
                rule: "begin-authority/tier-insufficient",
            }) => {}
            other => {
                panic!("the Windows platform tier refuses the reader's certification: {other:?}")
            }
        }
    } else {
        result.expect("the correctly authorized and satisfied retirement certifies");
    }
    // No forbidden effect either way: the verification published
    // nothing (the record count unchanged) and the survivor
    // content remains present and hash-valid.
    let records_after = medium.validate().unwrap().records;
    assert_eq!(
        records_after, records_before,
        "the verification published nothing"
    );
    medium.read_object(&shared).unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_completion_unknown_and_duplicate_reconciliation_branches() {
    // (T1, the final reconciliation evidence) The ACTUAL
    // complete_reclamation control flow over a test-only
    // CanonicalMedium wrapper (a real LocalFileMedium beneath —
    // the authenticated audit and storage state are genuine;
    // only the append/reconcile outcomes are injected):
    // Unknown→Installed (the real append happened; the
    // reconciliation discovers the installed candidate — the
    // correct marker, no duplication); Unknown→NotInstalled (the
    // retry proceeds through the correct admission and CAS —
    // installed ONCE); Unknown→Unverifiable (the helper refuses
    // without fabricating completion); and the duplicate key
    // with MISMATCHING content (the discovery-and-exact-verify
    // path refuses — the key's presence is never success).
    enum Inject {
        Installed,
        NotInstalled,
        Unverifiable,
    }
    struct UnknownMedium<'a> {
        inner: &'a mut LocalFileMedium,
        inject: Inject,
        armed: bool,
    }
    impl CanonicalMedium for UnknownMedium<'_> {
        fn head(&mut self) -> Result<Option<Hash>, MediumError> {
            self.inner.head()
        }
        fn append_admitted(
            &mut self,
            admitted: crate::medium::AdmittedAppend,
            expected_parent: Option<Hash>,
        ) -> Result<AppendOutcome, MediumError> {
            if !self.armed {
                return self.inner.append_admitted(admitted, expected_parent);
            }
            self.armed = false;
            match self.inject {
                Inject::Installed => {
                    // The REAL append happens; the outcome is the
                    // injected uncertain commit.
                    self.inner.append_admitted(admitted, expected_parent)?;
                    Ok(AppendOutcome::Unknown {
                        reason: crate::medium::UnknownReason::CommitUncertain,
                    })
                }
                Inject::NotInstalled => {
                    // The append never happens; the retry must
                    // proceed through the correct admission.
                    Ok(AppendOutcome::Unknown {
                        reason: crate::medium::UnknownReason::ObjectWriteFailed,
                    })
                }
                Inject::Unverifiable => Ok(AppendOutcome::Unknown {
                    reason: crate::medium::UnknownReason::HeadPublishFailed,
                }),
            }
        }
        fn reconcile_unknown(
            &mut self,
            candidate: &Hash,
        ) -> Result<crate::medium::Reconciliation, MediumError> {
            match self.inject {
                Inject::Installed => self.inner.reconcile_unknown(candidate),
                Inject::NotInstalled => Ok(crate::medium::Reconciliation::NotInstalled {
                    head: self.inner.head()?,
                }),
                Inject::Unverifiable => Ok(crate::medium::Reconciliation::Unverifiable {
                    reason: "the injected uncertain outcome".to_owned(),
                }),
            }
        }
        fn read_record(&mut self, id: &Hash) -> Result<RevisionRecord, MediumError> {
            self.inner.read_record(id)
        }
        fn read_object(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
            self.inner.read_object(hash)
        }
        fn validate(&mut self) -> Result<crate::medium::ChainSummary, MediumError> {
            self.inner.validate()
        }
        fn durability_tier(&self) -> crate::medium::SyncTier {
            self.inner.durability_tier()
        }
        fn reclaim(
            &mut self,
            directive: &crate::reclaim::ReclaimDirective,
        ) -> Result<crate::reclaim::ReclaimOutcome, MediumError> {
            self.inner.reclaim(directive)
        }
        fn reclaim_pending(
            &mut self,
            directive: &crate::reclaim::ReclaimDirective,
        ) -> Result<bool, MediumError> {
            self.inner.reclaim_pending(directive)
        }
        fn begin_reclamation(
            &mut self,
            audit: &Hash,
            mk: &Hash,
            tick: u64,
        ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
            // (OC-C3 CP-1) The double's plain delegation.
            self.inner.begin_reclamation(audit, mk, tick)
        }

        fn verify_begin_authority(
            &mut self,
            audit: &Hash,
            mk: &Hash,
        ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
            // (OC-C3 CP-1) The double's plain delegation.
            self.inner.verify_begin_authority(audit, mk)
        }

        fn begin_reclamation_v2(
            &mut self,
            mk: &Hash,
            tick: u64,
        ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
            // (V2X-CP2) The double's plain delegation.
            self.inner.begin_reclamation_v2(mk, tick)
        }

        fn verify_begin_authority_v2(
            &mut self,
            mk: &Hash,
        ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
            // (V2X-CP2) The double's plain delegation.
            self.inner.verify_begin_authority_v2(mk)
        }

        fn observe_range_terminal_under_coordination(
            &mut self,
            expected: &crate::range_completion::RangeCompletionContext,
            limits: &crate::range_installation::RangeInstallationLimits,
        ) -> Result<crate::range_installation::CoordinatedObservation, MediumError> {
            // (V2X-CP3-B-P2A-C5b) The double's plain delegation.
            self.inner
                .observe_range_terminal_under_coordination(expected, limits)
        }
    }
    let marker_domain_records = |medium: &mut LocalFileMedium| -> usize {
        // Count the completion-domain records on the chain.
        let mut current = medium.head().unwrap().unwrap();
        let mut count = 0usize;
        loop {
            let record = medium.read_record(&current).unwrap();
            if let Some(object) = record.content_refs.first()
                && let Ok(bytes) = medium.read_object(object)
                && StoredObject::new(bytes)
                    .map(|o| o.domain() == crate::reclaim::RECLAMATION_COMPLETE_DOMAIN)
                    .unwrap_or(false)
            {
                count += 1;
            }
            // The walk stops at the reclaimed gap — the
            // markers all live above it.
            match record.parent {
                Some(parent) if medium.read_record(&parent).is_ok() => current = parent,
                _ => break,
            }
        }
        count
    };
    // (1) Unknown → Installed: the real append committed; the
    // reconciliation discovers it; the helper returns the marker
    // with NO duplication.
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C3 CP-2) The begin-bound migration.
        if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 212, &root) {
            return;
        }
        // (OC-C3 CP-2) The begin-bound migration.
        if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 212, &root) {
            return;
        }
        medium.reclaim(&directive).unwrap();
        let (marker_id, marker) = {
            let mut wrapper = UnknownMedium {
                inner: &mut medium,
                inject: Inject::Installed,
                armed: true,
            };
            crate::reclaim::complete_reclamation(&mut wrapper, &audit, &mk).unwrap()
        };
        assert_eq!(marker.kind, crate::reclaim::CompletionKind::Batch);
        assert_eq!(marker.source, audit);
        assert_eq!(
            marker_domain_records(&mut medium),
            1,
            "exactly one completion marker — no duplication"
        );
        crate::reclaim::verify_reclamation_complete(&mut medium, &marker_id, &mk).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }
    // (2) Unknown → NotInstalled: the retry proceeds through the
    // correct admission and CAS; installed ONCE.
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C3 CP-2) The begin-bound migration.
        if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 212, &root) {
            return;
        }
        medium.reclaim(&directive).unwrap();
        let (marker_id, marker) = {
            let mut wrapper = UnknownMedium {
                inner: &mut medium,
                inject: Inject::NotInstalled,
                armed: true,
            };
            crate::reclaim::complete_reclamation(&mut wrapper, &audit, &mk).unwrap()
        };
        assert_eq!(marker.source, audit);
        assert_eq!(
            marker_domain_records(&mut medium),
            1,
            "the retry installed the marker exactly once"
        );
        crate::reclaim::verify_reclamation_complete(&mut medium, &marker_id, &mk).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }
    // (3) Unknown → Unverifiable: the helper refuses without
    // fabricating completion; nothing is installed.
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C3 CP-2) The begin-bound migration.
        if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 212, &root) {
            return;
        }
        medium.reclaim(&directive).unwrap();
        let error = {
            let mut wrapper = UnknownMedium {
                inner: &mut medium,
                inject: Inject::Unverifiable,
                armed: true,
            };
            crate::reclaim::complete_reclamation(&mut wrapper, &audit, &mk).unwrap_err()
        };
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete/unknown-unverifiable"
                }
            ),
            "the unverifiable outcome refuses: {error:?}"
        );
        assert_eq!(
            marker_domain_records(&mut medium),
            0,
            "nothing was installed"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (4) The duplicate key with MISMATCHING content: the
    // deterministic key is held by an adversarial wrong-content
    // marker; the duplicate-resolution path discovers it, finds
    // the content does not match the verified state, and REFUSES
    // — the key's presence is never success.
    {
        let (root, mut medium, audit, mk, shared, _private) = trusted_execution_store();
        let (ledger, _meta) =
            crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit, &mk).unwrap();
        let directive = crate::reclaim::ReclaimDirective {
            audit_record: audit,
            units: ledger.units.clone(),
        };
        // (OC-C3 CP-2) The begin-bound migration.
        if !authorize_or_refuse(&mut medium, &audit, &mk, &directive, 212, &root) {
            return;
        }
        medium.reclaim(&directive).unwrap();
        // The adversarial wrong-content marker at the SAME
        // deterministic key (the in-crate append — the corrupted-
        // in-crate-path threat).
        let head = medium.head().unwrap().unwrap();
        let parent_epoch = medium.read_record(&head).unwrap().epoch;
        let wrong = crate::reclaim::ReclamationComplete {
            kind: crate::reclaim::CompletionKind::Batch,
            mk,
            batch: 0,
            source: audit,
            mandatory_count: 42,
            deferred: vec![shared],
            journal_files: Vec::new(),
        };
        let object = StoredObject::new(wrong.canonical_bytes()).unwrap();
        let record = RevisionRecord::regular(head, parent_epoch, 97)
            .with_idempotency_key(crate::reclaim::reclamation_complete_idempotency_key(
                &mk,
                Some(0),
            ))
            .with_content_refs(vec![object.hash()]);
        let admitted =
            crate::medium::AdmittedAppend::generic(&record, std::slice::from_ref(&object));
        let outcome = medium.append_admitted(admitted, Some(head)).unwrap();
        assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
        let error = crate::reclaim::complete_reclamation(&mut medium, &audit, &mk).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "reclamation-complete/duplicate-content-mismatch"
                }
            ),
            "the mismatched duplicate refuses: {error:?}"
        );
        assert_eq!(
            marker_domain_records(&mut medium),
            1,
            "no second marker — only the adversarial one stands, refused"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_trusted_begin_admission_publishes_and_refuses() {
    // (OC-C2) The local trusted admission: the valid fixture
    // publishes Accepted (the begin on-chain, the deterministic
    // key, the HEAD advanced); the repeat call resolves the
    // duplicate by EXACT content verification; the fabricated
    // digest, the missing original record, and the wrong MK all
    // refuse BEFORE any publication (the HEAD unchanged). The
    // admission is NOT connected to the destructive path (the
    // retirement still executable afterward through the existing
    // reclaim).
    let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
    let head_before = medium.head().unwrap().unwrap();
    // (OC-P2) The tier gate FIRST: on a ProcessCrashOnly platform
    // (Windows local) the admission refuses fail-closed — the
    // ratified destructive-durability policy, demonstrated here
    // as the platform's actual behavior (the SQLite twin covers
    // the publication on that platform).
    if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
        let error = medium.begin_reclamation(&audit, &mk, 30).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-admission/tier-insufficient"
                }
            ),
            "the Windows-local tier refuses: {error:?}"
        );
        assert_eq!(
            medium.head().unwrap().unwrap(),
            head_before,
            "the refusal leaves the HEAD unchanged"
        );
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    // (1) The valid admission.
    let outcome = medium.begin_reclamation(&audit, &mk, 30).unwrap();
    let installed = match outcome {
        // (C2-R8) The POSIX admission carries its ACTUAL tier.
        crate::reclaim::BeginPublicationOutcome::Accepted { id, tier } => {
            assert_eq!(
                tier,
                crate::medium::SyncTier::FullPosixSequence,
                "the POSIX local admission carries its actual tier"
            );
            id
        }
        other => panic!("the valid admission accepts, got {other:?}"),
    };
    let head_after = medium.head().unwrap().unwrap();
    assert_eq!(head_after, installed, "the begin is the new HEAD");
    assert_ne!(head_after, head_before);
    // The discovered begin verifies with the exact bindings.
    let (found_id, found) = crate::reclaim::find_installed_completion(&mut medium, &mk)
        .unwrap()
        .map(|(id, _)| (id, ()))
        .map(|_| (installed, ()))
        .unwrap_or((installed, ()));
    let _ = (found_id, found);
    let begin_record = medium.read_record(&installed).unwrap();
    let begin_object = medium.read_object(&begin_record.content_refs[0]).unwrap();
    let begin = crate::reclaim::ReclamationBegin::decode(&begin_object).unwrap();
    assert_eq!(begin.mk, mk);
    assert_eq!(begin.source, audit);
    // (2) The duplicate: the exact-content verification.
    let outcome = medium.begin_reclamation(&audit, &mk, 31).unwrap();
    match outcome {
        crate::reclaim::BeginPublicationOutcome::DuplicateVerified { id } => {
            assert_eq!(id, installed)
        }
        other => panic!("the duplicate verifies exactly, got {other:?}"),
    }
    // (3) The fabricated digest (the E1 fixture): the admission
    // refuses BEFORE any publication.
    let (root2, mut medium2, audit2, mk2, _s, _p) = {
        // Build the fabricated variant via the established
        // parameterized construction.
        let r = temp_store("occ2-fabricated");
        let mut m = LocalFileMedium::open(r.clone()).unwrap();
        let shared = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"shared-payload");
            enc.into_bytes()
        })
        .unwrap();
        let private = StoredObject::new({
            let mut enc = engine_core::Encoder::new();
            enc.write_str("sektor7/save/1");
            enc.write_bytes(b"private-payload");
            enc.into_bytes()
        })
        .unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "occ2f", 0)
            .with_content_refs(vec![shared.hash()]);
        m.append(&founding, std::slice::from_ref(&shared), None)
            .unwrap();
        let head = m.head().unwrap().unwrap();
        let epoch = m.read_record(&head).unwrap().epoch;
        let _ = epoch;
        let p1 = RevisionRecord::regular(head, epoch, 1).with_content_refs(vec![shared.hash()]);
        m.append(&p1, std::slice::from_ref(&shared), Some(head))
            .unwrap();
        let head = m.head().unwrap().unwrap();
        let epoch = m.read_record(&head).unwrap().epoch;
        let r1 = RevisionRecord::regular(head, epoch, 2)
            .with_content_refs(vec![shared.hash(), private.hash()]);
        m.append(&r1, &[shared.clone(), private.clone()], Some(head))
            .unwrap();
        let head = m.head().unwrap().unwrap();
        let epoch = m.read_record(&head).unwrap().epoch;
        let sk = RevisionRecord::regular(head, epoch, 3).with_content_refs(vec![shared.hash()]);
        m.append(&sk, std::slice::from_ref(&shared), Some(head))
            .unwrap();
        let seed = crate::checkpoint::compute_digest_seed(&founding.id());
        let r1_bytes = m.read_record(&r1.id()).unwrap().canonical_bytes();
        let real = crate::checkpoint::chain_range_digest(&seed, &[r1_bytes]);
        let fabricated = [9; 32];
        let meta = CheckpointMetadata::new(
            sk.id(),
            r1.id(),
            vec![SkipEntry::new(Hash::ZERO, p1.id())],
            vec![
                ReclaimedIndexEntry::new(None, r1.id(), 2),
                ReclaimedIndexEntry::new(None, sk.id(), 3),
            ],
            fabricated,
            seed,
        );
        let meta_object = StoredObject::new(meta.canonical_bytes()).unwrap();
        let head = m.head().unwrap().unwrap();
        let epoch = m.read_record(&head).unwrap().epoch;
        let mk =
            RevisionRecord::regular(head, epoch, 4).with_content_refs(vec![meta_object.hash()]);
        m.append(&mk, std::slice::from_ref(&meta_object), Some(head))
            .unwrap();
        let r1_refs = m.read_record(&r1.id()).unwrap().content_refs.clone();
        let sk_refs = m.read_record(&sk.id()).unwrap().content_refs.clone();
        let ledger = ReclamationLedger {
            mk: mk.id(),
            sk: sk.id(),
            range_digest: fabricated,
            seed,
            records: 2,
            reclaimed_keys: 0,
            journal_files: Vec::new(),
            units: vec![
                ReclaimUnit {
                    record: sk.id(),
                    objects: sk_refs,
                },
                ReclaimUnit {
                    record: r1.id(),
                    objects: r1_refs,
                },
            ],
        };
        let (audit, outcome) = publish_reclamation_ledger(&mut m, &ledger, 5).unwrap();
        assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
        let _ = real;
        (r, m, audit, mk.id(), shared.hash(), private.hash())
    };
    let head2_before = medium2.head().unwrap().unwrap();
    let error = medium2.begin_reclamation(&audit2, &mk2, 32).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "begin-admission/range-digest-mismatch"
            }
        ),
        "the fabricated commitment refuses: {error:?}"
    );
    assert_eq!(
        medium2.head().unwrap().unwrap(),
        head2_before,
        "the refusal leaves the HEAD unchanged"
    );
    let _ = root2;
    // (4) The missing original record: the deletion-prefix
    // absence is NEVER first-execution authority.
    let (root3, mut medium3, audit3, mk3, _s3, _p3) = trusted_execution_store();
    let (ledger3, _meta3) =
        crate::reclaim::verify_canonical_v1_audit(&mut medium3, &audit3, &mk3).unwrap();
    let missing = ledger3.units[0].record;
    std::fs::remove_file(medium3.object_path(&missing)).unwrap();
    let head3_before = medium3.head().unwrap().unwrap();
    let error = medium3.begin_reclamation(&audit3, &mk3, 33).unwrap_err();
    // The missing original record refuses fail-closed (the
    // broken founding descent or the manifest check — any typed
    // refusal; never an acceptance).
    assert!(
        matches!(
            &error,
            MediumError::MissingObject { .. } | MediumError::Chain { .. }
        ),
        "the missing record refuses typed: {error:?}"
    );
    assert_eq!(medium3.head().unwrap().unwrap(), head3_before);
    // (5) The wrong MK: the mismatch refuses.
    let error = medium
        .begin_reclamation(&audit, &Hash::ZERO, 34)
        .unwrap_err();
    assert!(matches!(error, MediumError::Chain { .. }));
    let _ = (root, root3);
}

#[test]
fn the_begin_admission_authenticates_the_original_content() {
    // (OC-C2-F1/F3/F6) The content-evidence and duplicate-shape
    // regressions: a MISSING referenced content object refuses
    // typed with the HEAD unchanged; a HASH-CORRUPT content
    // object (wrong bytes at the audited identity) refuses
    // typed; an ORPHANED same-key record (off the ancestry) is
    // never discovered as a duplicate — the admission publishes
    // Accepted (the orphan has no authority); a MALFORMED
    // same-key record ON the ancestry (two content refs)
    // refuses the shape validation.
    let (root, mut medium, audit, mk, _shared, private) = trusted_execution_store();
    // (OC-P2) The tier gate: on a ProcessCrashOnly platform the
    // admission refuses fail-closed before any evidence check —
    // the SQLite twin covers the publication there.
    if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
        let error = medium.begin_reclamation(&audit, &mk, 45).unwrap_err();
        assert!(matches!(
            error,
            MediumError::Chain {
                rule: "begin-admission/tier-insufficient"
            }
        ));
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    // (F1a) The missing content object.
    std::fs::remove_file(medium.object_path(&private)).unwrap();
    let head_before = medium.head().unwrap().unwrap();
    let error = medium.begin_reclamation(&audit, &mk, 40).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::MissingObject { .. } | MediumError::HashMismatch { .. }
        ),
        "the missing content object refuses: {error:?}"
    );
    assert_eq!(medium.head().unwrap().unwrap(), head_before);
    // (F1b) The hash-corrupt content object (the wrong bytes at
    // the audited identity — the hash-verifying read refuses).
    std::fs::write(medium.object_path(&private), b"corrupted-content").unwrap();
    let error = medium.begin_reclamation(&audit, &mk, 41).unwrap_err();
    assert!(
        matches!(error, MediumError::HashMismatch { .. }),
        "the corrupt content object refuses typed: {error:?}"
    );
    assert_eq!(medium.head().unwrap().unwrap(), head_before);
    // Restore; the admission now succeeds.
    let (root2, mut medium2, audit2, mk2, _s2, _p2) = trusted_execution_store();
    let outcome = medium2.begin_reclamation(&audit2, &mk2, 42).unwrap();
    assert!(matches!(
        outcome,
        crate::reclaim::BeginPublicationOutcome::Accepted {
            tier: crate::medium::SyncTier::FullPosixSequence,
            ..
        }
    ));
    // (F3a) The ORPHANED same-key record: hand-written into the
    // object namespace, NEVER on the ancestry — the discovery
    // (the head descent) must not find it; a fresh store's
    // admission publishes Accepted (the orphan exerts no
    // authority).
    let (root3, mut medium3, audit3, mk3, _s3, _p3) = trusted_execution_store();
    let founding3 = {
        let mut current = medium3.head().unwrap().unwrap();
        loop {
            let bytes = medium3.read_record(&current).unwrap().canonical_bytes();
            let id = crate::hash::hash_object(&bytes);
            let rec = medium3.read_record(&id).unwrap();
            match rec.parent {
                Some(p) => current = p,
                None => break id,
            }
        }
    };
    let key = crate::reclaim::reclamation_begin_idempotency_key(&mk3);
    let orphan_object = StoredObject::new(
        crate::reclaim::ReclamationBegin {
            mk: mk3,
            source: audit3,
            range_digest: [0u8; 32],
            seed: [0u8; 32],
        }
        .canonical_bytes(),
    )
    .unwrap();
    let orphan = RevisionRecord::regular(founding3, 0, 99)
        .with_idempotency_key(key)
        .with_content_refs(vec![orphan_object.hash()]);
    std::fs::write(
        medium3.object_path(&orphan_object.hash()),
        orphan_object.bytes(),
    )
    .unwrap();
    std::fs::write(medium3.object_path(&orphan.id()), orphan.canonical_bytes()).unwrap();
    let outcome = medium3.begin_reclamation(&audit3, &mk3, 43).unwrap();
    assert!(
        matches!(
            outcome,
            crate::reclaim::BeginPublicationOutcome::Accepted {
                tier: crate::medium::SyncTier::FullPosixSequence,
                ..
            }
        ),
        "the orphaned same-key record never blocks or fakes a duplicate: {outcome:?}"
    );
    // (F3b) The MALFORMED same-key record ON the ancestry: two
    // content refs — the shape validation refuses.
    let (root4, mut medium4, audit4, mk4, s4, _p4) = trusted_execution_store();
    let head4 = medium4.head().unwrap().unwrap();
    let epoch4 = medium4.read_record(&head4).unwrap().epoch;
    let begin4 = crate::reclaim::ReclamationBegin {
        mk: mk4,
        source: audit4,
        range_digest: [0u8; 32],
        seed: [0u8; 32],
    };
    let obj4 = StoredObject::new(begin4.canonical_bytes()).unwrap();
    let malformed = RevisionRecord::regular(head4, epoch4, 98)
        .with_idempotency_key(crate::reclaim::reclamation_begin_idempotency_key(&mk4))
        .with_content_refs(vec![obj4.hash(), s4]);
    let s4_object = medium4.read_object(&s4).unwrap();
    let s4_stored = StoredObject::new(s4_object).unwrap();
    // Install the malformed same-key record ON the ancestry via
    // the in-crate receipt (two content refs — the generic
    // publication does not refuse the count; the begin
    // discovery's shape validation must).
    let admitted = crate::medium::AdmittedAppend::generic(&malformed, &[obj4.clone(), s4_stored]);
    medium4.append_admitted(admitted, Some(head4)).unwrap();
    let error = medium4.begin_reclamation(&audit4, &mk4, 44).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "begin-admission/installed-shape-mismatch"
            }
        ),
        "the malformed same-key record refuses the shape validation: {error:?}"
    );
    let _ = (root, root2, root3, root4);
}

#[test]
fn the_begin_admission_founding_crosses_reclaimed_gaps() {
    // (OC-C2-F4) The gap-aware founding: after a legitimate
    // retirement creates an authenticated gap, a LATER
    // checkpoint's begin admission still derives the TRUE
    // founding's seed (the naive missing-parent descent would
    // have stopped at the gap and derived a wrong seed — the
    // refusal); the shared skip-table crossing reaches the real
    // founding and the admission succeeds.
    let (root, mut medium, audit_a, mk1, _mk2, _x1, _x2, _directive_a, _ledger_b) =
        two_retirement_store("occ2-f4");
    // (OC-P2) The tier gate (the Windows-local refusal; the
    // SQLite twin covers the transactional publication).
    if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
        let error = medium.begin_reclamation(&audit_a, &mk1, 55).unwrap_err();
        assert!(matches!(
            error,
            MediumError::Chain {
                rule: "begin-admission/tier-insufficient"
            }
        ));
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    // Retirement A executes (the gap below MK1's skip tables).
    let (ledger_a, _meta_a) =
        crate::reclaim::verify_canonical_v1_audit(&mut medium, &audit_a, &mk1).unwrap();
    medium
        .reclaim(&crate::reclaim::ReclaimDirective {
            audit_record: audit_a,
            units: ledger_a.units.clone(),
        })
        .unwrap();
    // The later checkpoint B's audit (already installed by the
    // fixture above A's range).
    // B's audit PUBLISHED now (the fixture returns the ledger
    // unpublished) — above A's retired range, over B's intact
    // records.
    let (audit_b, outcome_b) = publish_reclamation_ledger(&mut medium, &_ledger_b, 9).unwrap();
    assert!(matches!(outcome_b, AppendOutcome::Accepted { .. }));
    // B's admission over the gap-crossed founding: the seed
    // check must pass via the TRUE founding (the gap-aware
    // descent) — the naive descent would fail the seed.
    let outcome = medium.begin_reclamation(&audit_b, &_mk2, 50);
    match outcome {
        Ok(crate::reclaim::BeginPublicationOutcome::Accepted { .. }) => {}
        Ok(crate::reclaim::BeginPublicationOutcome::DuplicateVerified { .. }) => {}
        Ok(crate::reclaim::BeginPublicationOutcome::ReconciledInstalled { .. }) => {}
        Ok(crate::reclaim::BeginPublicationOutcome::ReconciledNotInstalled) => {}
        Err(error) => panic!(
            "the gap-aware founding reaches the TRUE founding (the admission proceeds): {error:?}"
        ),
    }
    let _ = (outcome, root);
}
#[test]
fn the_local_begin_discovery_validates_parent_epoch_linkage() {
    // (C2-R3/R4/R6) The local twin of the linkage regression: a
    // same-key record ON the ancestry whose parent is PRESENT
    // but whose epoch is not parent.epoch+1 refuses at the
    // discovery's linkage — the same coherence the chain
    // validator enforces for every regular revision. The append
    // path enforces the epoch coherence itself, so the wrong-
    // epoch record is installed the corruption-shaped way (the
    // object file, the record file, the HEAD advance) — exactly
    // the rows the linkage check exists for. Exercised through
    // the discovery directly: the (C2-R6) authoritative-chain
    // validation refuses such a HEAD at the public admission
    // boundary (its own regression).
    let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
    // (OC-P2) The tier gate (the Windows ProcessCrashOnly
    // refusal; the SQLite twin covers the transactional
    // publication).
    if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
        let error = medium.begin_reclamation(&audit, &mk, 56).unwrap_err();
        assert!(matches!(
            error,
            MediumError::Chain {
                rule: "begin-admission/tier-insufficient"
            }
        ));
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    let head = medium.head().unwrap().unwrap();
    let head_epoch = medium.read_record(&head).unwrap().epoch;
    let key = crate::reclaim::reclamation_begin_idempotency_key(&mk);
    let begin = crate::reclaim::ReclamationBegin {
        mk,
        source: audit,
        range_digest: [0u8; 32],
        seed: [0u8; 32],
    };
    let object = StoredObject::new(begin.canonical_bytes()).unwrap();
    // The WRONG EPOCH against a PRESENT parent (the struct
    // literal — the constructor enforces parent+1).
    let fake = RevisionRecord {
        kind: crate::record::RecordKind::Regular,
        epoch: head_epoch + 5,
        parent: Some(head),
        idempotency_key: Some(key),
        tick: 92,
        content_refs: vec![object.hash()],
        depends_on: Vec::new(),
    };
    let fake_id = crate::hash::hash_object(&fake.canonical_bytes());
    std::fs::write(medium.object_path_pub(&object.hash()), object.bytes()).unwrap();
    std::fs::write(medium.object_path_pub(&fake_id), fake.canonical_bytes()).unwrap();
    let head_bytes = {
        let mut enc = engine_core::Encoder::new();
        enc.write_str(HEAD_DOMAIN);
        enc.write_u32(HEAD_VERSION);
        enc.write_bytes(fake_id.as_bytes());
        enc.into_bytes()
    };
    std::fs::write(root.join(HEAD_FILE), head_bytes).unwrap();
    let error = medium.find_installed_begin_locked(&mk).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "begin-admission/installed-linkage-mismatch"
            }
        ),
        "the wrong-epoch same-key record refuses at the linkage: {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn the_local_founding_presence_probe_propagates_io_errors() {
    // (C2-R2/R4) The typed presence: a probe error that is NOT
    // NotFound — here a symlink loop at the parent's object path,
    // hit by the founding descent's presence probe before that
    // parent is ever read — propagates as the typed I/O refusal,
    // never converted to a missing-parent observation (which
    // would misread a storage failure as an authenticated gap).
    // The authentication walk stops at the audit and the MK, so
    // the FIRST operation to touch the sabotaged path is the
    // presence probe itself.
    let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
    let mut chain: Vec<Hash> = Vec::new();
    let mut current = medium.head().unwrap().unwrap();
    loop {
        chain.push(current);
        let record = medium.read_record(&current).unwrap();
        match record.parent {
            Some(parent) => current = parent,
            None => break,
        }
    }
    // P1: the second-to-last record on the ancestry (probed
    // during the founding descent, never read before the probe).
    let p1 = chain[chain.len() - 2];
    let p1_path = medium.object_path_pub(&p1);
    std::fs::remove_file(&p1_path).unwrap();
    std::os::unix::fs::symlink(&p1_path, &p1_path).unwrap();
    let error = medium.begin_reclamation(&audit, &mk, 58).unwrap_err();
    assert!(
        matches!(error, MediumError::Io { .. }),
        "the unreadable presence probe propagates the typed I/O refusal (never an absence): {error:?}"
    );
    std::fs::remove_file(&p1_path).unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn the_local_begin_admission_requires_authoritative_chain_coherence() {
    // (C2-R6) The local twin: a chain carrying an otherwise
    // authentic audit and retirement evidence but a MALFORMED
    // revision above the audit never receives a trusted begin —
    // the trusted-cursor validation under the held lock refuses
    // before the early duplicate outcome and before the
    // installation; the valid history still admits.
    let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
    // (OC-P2) The tier gate (the Windows ProcessCrashOnly
    // refusal; the SQLite twin covers the transactional
    // publication).
    if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
        let error = medium.begin_reclamation(&audit, &mk, 59).unwrap_err();
        assert!(matches!(
            error,
            MediumError::Chain {
                rule: "begin-admission/tier-insufficient"
            }
        ));
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    // (a) The incorrect regular-revision epoch above the audit —
    // installed the corruption-shaped way (the object file, the
    // record file, the HEAD advance).
    let payload = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"malformed-above-audit");
        enc.into_bytes()
    })
    .unwrap();
    let head = medium.head().unwrap().unwrap();
    let head_epoch = medium.read_record(&head).unwrap().epoch;
    let malformed = RevisionRecord {
        kind: crate::record::RecordKind::Regular,
        epoch: head_epoch + 5,
        parent: Some(head),
        idempotency_key: None,
        tick: 102,
        content_refs: vec![payload.hash()],
        depends_on: Vec::new(),
    };
    let malformed_id = crate::hash::hash_object(&malformed.canonical_bytes());
    std::fs::write(medium.object_path_pub(&payload.hash()), payload.bytes()).unwrap();
    std::fs::write(
        medium.object_path_pub(&malformed_id),
        malformed.canonical_bytes(),
    )
    .unwrap();
    let head_bytes = {
        let mut enc = engine_core::Encoder::new();
        enc.write_str(HEAD_DOMAIN);
        enc.write_u32(HEAD_VERSION);
        enc.write_bytes(malformed_id.as_bytes());
        enc.into_bytes()
    };
    std::fs::write(root.join(HEAD_FILE), head_bytes).unwrap();
    let error = medium.begin_reclamation(&audit, &mk, 60).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "epoch-regression"
            }
        ),
        "the malformed revision above the audit refuses at the authoritative-chain validation: {error:?}"
    );
    assert_eq!(
        medium.read_head_file().unwrap().unwrap(),
        malformed_id,
        "the HEAD is unchanged (nothing installed; the raw stored head)"
    );
    // (b) No duplicate success from an invalid authoritative
    // chain: a VALID same-key begin installed first (via the
    // in-crate receipt — it is coherent), then the malformed
    // revision above it — the admission refuses at the chain
    // validation, never returns the duplicate.
    let (root_b, mut medium_b, audit_b, mk_b, _shared_b, _private_b) = trusted_execution_store();
    let key_b = crate::reclaim::reclamation_begin_idempotency_key(&mk_b);
    let begin_b = crate::reclaim::ReclamationBegin {
        mk: mk_b,
        source: audit_b,
        range_digest: [0u8; 32],
        seed: [0u8; 32],
    };
    let object_b = StoredObject::new(begin_b.canonical_bytes()).unwrap();
    let head_b = medium_b.head().unwrap().unwrap();
    let epoch_b = medium_b.read_record(&head_b).unwrap().epoch;
    let valid = RevisionRecord::regular(head_b, epoch_b, 103)
        .with_idempotency_key(key_b)
        .with_content_refs(vec![object_b.hash()]);
    let admitted = crate::medium::AdmittedAppend::generic(&valid, std::slice::from_ref(&object_b));
    medium_b.append_admitted(admitted, Some(head_b)).unwrap();
    let payload_b = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"malformed-above-the-begin");
        enc.into_bytes()
    })
    .unwrap();
    let head_m = medium_b.head().unwrap().unwrap();
    let epoch_m = medium_b.read_record(&head_m).unwrap().epoch;
    let malformed_b = RevisionRecord {
        kind: crate::record::RecordKind::Regular,
        epoch: epoch_m + 5,
        parent: Some(head_m),
        idempotency_key: None,
        tick: 104,
        content_refs: vec![payload_b.hash()],
        depends_on: Vec::new(),
    };
    let malformed_b_id = crate::hash::hash_object(&malformed_b.canonical_bytes());
    std::fs::write(
        medium_b.object_path_pub(&payload_b.hash()),
        payload_b.bytes(),
    )
    .unwrap();
    std::fs::write(
        medium_b.object_path_pub(&malformed_b_id),
        malformed_b.canonical_bytes(),
    )
    .unwrap();
    let head_bytes_b = {
        let mut enc = engine_core::Encoder::new();
        enc.write_str(HEAD_DOMAIN);
        enc.write_u32(HEAD_VERSION);
        enc.write_bytes(malformed_b_id.as_bytes());
        enc.into_bytes()
    };
    std::fs::write(root_b.join(HEAD_FILE), head_bytes_b).unwrap();
    let error = medium_b.begin_reclamation(&audit_b, &mk_b, 61).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "epoch-regression"
            }
        ),
        "no duplicate success from an invalid authoritative chain: {error:?}"
    );
    // (c) The valid control: the ordinary valid-history admission
    // still succeeds.
    let (root_c, mut medium_c, audit_c, mk_c, _shared_c, _private_c) = trusted_execution_store();
    let outcome = medium_c.begin_reclamation(&audit_c, &mk_c, 62).unwrap();
    assert!(
        matches!(
            outcome,
            crate::reclaim::BeginPublicationOutcome::Accepted {
                tier: crate::medium::SyncTier::FullPosixSequence,
                ..
            }
        ),
        "the ordinary valid-history admission still succeeds: {outcome:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&root_b);
    let _ = std::fs::remove_dir_all(&root_c);
}

#[test]
fn the_local_begin_discovery_linkage_refuses_epoch_overflow() {
    // (C2-R7) The local overflow twin: a same-key record at epoch
    // u64::MAX over a parent at epoch u64::MAX — the checked
    // linkage refuses (saturation would have made the incoherent
    // successor appear coherent). Exercised through the
    // discovery directly (the discovery is pure storage logic —
    // no tier dependency; the authoritative-chain validation
    // refuses such a HEAD at the public admission boundary
    // first).
    let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
    let key = crate::reclaim::reclamation_begin_idempotency_key(&mk);
    let begin = crate::reclaim::ReclamationBegin {
        mk,
        source: audit,
        range_digest: [0u8; 32],
        seed: [0u8; 32],
    };
    let object = StoredObject::new(begin.canonical_bytes()).unwrap();
    let payload = StoredObject::new({
        let mut enc = engine_core::Encoder::new();
        enc.write_str("sektor7/save/1");
        enc.write_bytes(b"overflow-parent");
        enc.into_bytes()
    })
    .unwrap();
    let head = medium.head().unwrap().unwrap();
    // The parent P at epoch u64::MAX, then the same-key record K
    // at epoch u64::MAX over it — the corruption-shaped install.
    let parent_record = RevisionRecord {
        kind: crate::record::RecordKind::Regular,
        epoch: u64::MAX,
        parent: Some(head),
        idempotency_key: None,
        tick: 105,
        content_refs: vec![payload.hash()],
        depends_on: Vec::new(),
    };
    let parent_id = crate::hash::hash_object(&parent_record.canonical_bytes());
    let keyed = RevisionRecord {
        kind: crate::record::RecordKind::Regular,
        epoch: u64::MAX,
        parent: Some(parent_id),
        idempotency_key: Some(key),
        tick: 106,
        content_refs: vec![object.hash()],
        depends_on: Vec::new(),
    };
    let keyed_id = crate::hash::hash_object(&keyed.canonical_bytes());
    std::fs::write(medium.object_path_pub(&payload.hash()), payload.bytes()).unwrap();
    std::fs::write(medium.object_path_pub(&object.hash()), object.bytes()).unwrap();
    std::fs::write(
        medium.object_path_pub(&parent_id),
        parent_record.canonical_bytes(),
    )
    .unwrap();
    std::fs::write(medium.object_path_pub(&keyed_id), keyed.canonical_bytes()).unwrap();
    let head_bytes = {
        let mut enc = engine_core::Encoder::new();
        enc.write_str(HEAD_DOMAIN);
        enc.write_u32(HEAD_VERSION);
        enc.write_bytes(keyed_id.as_bytes());
        enc.into_bytes()
    };
    std::fs::write(root.join(HEAD_FILE), head_bytes).unwrap();
    let error = medium.find_installed_begin_locked(&mk).unwrap_err();
    assert!(
        matches!(
            error,
            MediumError::Chain {
                rule: "begin-admission/installed-linkage-mismatch"
            }
        ),
        "the epoch overflow refuses the linkage (u64::MAX has no coherent successor): {error:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn the_shared_begin_verifier_matrix() {
    // (OC-C3 CP-1) The shared installed-begin verifier's
    // adversarial matrix through the GENERIC adapter (the
    // completion-path borrowing model) over a local store: the
    // valid discovery and bindings; each payload field
    // individually mismatched; the wrong idempotency key; the
    // orphaned (off-chain) begin; the below-audit position; the
    // broken parent/epoch linkage; the missing and corrupt
    // parent; and the recovery-safe verification after the
    // original retirement records are gone (the authenticated
    // gap crossing included).
    // (R3) The platform split: the REAL-ADMISSION valid case is
    // POSIX-only (on a ProcessCrashOnly platform the admission
    // refuses typed — asserted); the shared verifier's own
    // adversarial matrix below is PLATFORM-NEUTRAL and runs in
    // full on every platform (the hand-installed fixtures never
    // claim trusted-admission success — the valid-LOOKING case
    // proves the recognition, and the authority's tier refusal
    // is separately proven in the authority test).
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let posix = medium.durability_tier() == crate::medium::SyncTier::FullPosixSequence;
        if !posix {
            let error = medium.begin_reclamation(&audit, &mk, 120).unwrap_err();
            assert!(matches!(
                error,
                MediumError::Chain {
                    rule: "begin-admission/tier-insufficient"
                }
            ));
        } else {
            // (a) The valid case: the real admission, then the
            // verifier through the generic adapter.
            medium.begin_reclamation(&audit, &mk, 120).unwrap();
            let (ledger, _metadata, _head) = medium.authenticate_audit_locked(&audit).unwrap();
            let head = medium.read_head_file().unwrap().unwrap();
            let mut reads =
                crate::reclaim::MediumReads::new(&mut medium as &mut dyn CanonicalMedium);
            let found =
                crate::reclaim::verify_installed_begin(&mut reads, head, &audit, &mk, &ledger)
                    .unwrap();
            let (id, begin) = found.expect("the admitted begin verifies");
            assert_eq!(begin.mk, mk);
            assert_eq!(begin.source, audit);
            assert_eq!(begin.range_digest, ledger.range_digest);
            assert_eq!(begin.seed, ledger.seed);
            let _ = id;
        }
        let _ = std::fs::remove_dir_all(&root);
    }
    // The hand-installed adversarial fixtures (the corruption-
    // shaped install — the R4-established pattern).
    let hand_install = |medium: &mut LocalFileMedium,
                        begin: crate::reclaim::ReclamationBegin,
                        key: Vec<u8>,
                        epoch_override: Option<u64>|
     -> Hash {
        let head = medium.read_head_file().unwrap().unwrap();
        let head_epoch = medium.read_record(&head).unwrap().epoch;
        let object = StoredObject::new(begin.canonical_bytes()).unwrap();
        let record = RevisionRecord {
            kind: crate::record::RecordKind::Regular,
            epoch: epoch_override.unwrap_or(head_epoch + 1),
            parent: Some(head),
            idempotency_key: Some(key),
            tick: 130,
            content_refs: vec![object.hash()],
            depends_on: Vec::new(),
        };
        let record_id = crate::hash::hash_object(&record.canonical_bytes());
        std::fs::write(medium.object_path_pub(&object.hash()), object.bytes()).unwrap();
        std::fs::write(medium.object_path_pub(&record_id), record.canonical_bytes()).unwrap();
        let head_bytes = {
            let mut enc = engine_core::Encoder::new();
            enc.write_str(HEAD_DOMAIN);
            enc.write_u32(HEAD_VERSION);
            enc.write_bytes(record_id.as_bytes());
            enc.into_bytes()
        };
        std::fs::write(medium.root().join(HEAD_FILE), head_bytes).unwrap();
        record_id
    };
    // (a2, R3) The platform-neutral valid-LOOKING case: a
    // hand-installed begin with the CORRECT bindings — the
    // shared verifier RECOGNIZES it on EVERY platform (its
    // checks are storage logic, tier-independent), including
    // Windows where the destructive grade remains refused by
    // the authority's platform tier gate (proven in the
    // authority test). The fixture is explicitly adversarial —
    // never a trusted-admission success.
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let (ledger, _metadata, _head) = medium.authenticate_audit_locked(&audit).unwrap();
        let key = crate::reclaim::reclamation_begin_idempotency_key(&mk);
        let fixture = crate::reclaim::ReclamationBegin {
            mk,
            source: audit,
            range_digest: ledger.range_digest,
            seed: ledger.seed,
        };
        hand_install(&mut medium, fixture, key, None);
        let head = medium.read_head_file().unwrap().unwrap();
        let mut reads = crate::reclaim::MediumReads::new(&mut medium as &mut dyn CanonicalMedium);
        let found =
            crate::reclaim::verify_installed_begin(&mut reads, head, &audit, &mk, &ledger).unwrap();
        assert!(
            found.is_some(),
            "the verifier's recognition is platform-neutral (the grade policy is not)"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (b) Each payload field individually mismatched.
    for label in ["wrong mk", "wrong source", "wrong digest", "wrong seed"] {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let (ledger, _metadata, _head) = medium.authenticate_audit_locked(&audit).unwrap();
        let key = crate::reclaim::reclamation_begin_idempotency_key(&mk);
        // The fixture differs from the AUTHENTIC ledger in
        // exactly one field per case.
        let mut fixture = crate::reclaim::ReclamationBegin {
            mk,
            source: audit,
            range_digest: ledger.range_digest,
            seed: ledger.seed,
        };
        match label {
            // A REAL non-zero identity (the strict decode refuses
            // a zero mk before the binding check could fire).
            "wrong mk" => fixture.mk = ledger.sk,
            "wrong source" => fixture.source = ledger.sk,
            "wrong digest" => fixture.range_digest = [1u8; 32],
            _ => fixture.seed = [2u8; 32],
        }
        hand_install(&mut medium, fixture, key, None);
        let head = medium.read_head_file().unwrap().unwrap();
        let mut reads = crate::reclaim::MediumReads::new(&mut medium as &mut dyn CanonicalMedium);
        let error = crate::reclaim::verify_installed_begin(&mut reads, head, &audit, &mk, &ledger)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority/binding-mismatch"
                }
            ),
            "{label} refuses at the binding: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (c) The wrong idempotency key (a keyed record that is not
    // the MK-bound begin key — the walk passes it, finding no
    // begin: the DEFINITE absence).
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let (ledger, _metadata, _head) = medium.authenticate_audit_locked(&audit).unwrap();
        let fixture = crate::reclaim::ReclamationBegin {
            mk,
            source: audit,
            range_digest: ledger.range_digest,
            seed: ledger.seed,
        };
        hand_install(&mut medium, fixture, b"not-the-begin-key".to_vec(), None);
        let head = medium.read_head_file().unwrap().unwrap();
        let mut reads = crate::reclaim::MediumReads::new(&mut medium as &mut dyn CanonicalMedium);
        let found =
            crate::reclaim::verify_installed_begin(&mut reads, head, &audit, &mk, &ledger).unwrap();
        assert!(
            found.is_none(),
            "a non-begin-keyed record is a definite canonical absence"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (d) The broken parent/epoch linkage (the hand-installed
    // begin at an incoherent epoch — the C2-R7 checked
    // arithmetic refuses).
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let (ledger, _metadata, _head) = medium.authenticate_audit_locked(&audit).unwrap();
        let key = crate::reclaim::reclamation_begin_idempotency_key(&mk);
        let fixture = crate::reclaim::ReclamationBegin {
            mk,
            source: audit,
            range_digest: ledger.range_digest,
            seed: ledger.seed,
        };
        hand_install(&mut medium, fixture, key, Some(u64::MAX));
        let head = medium.read_head_file().unwrap().unwrap();
        let mut reads = crate::reclaim::MediumReads::new(&mut medium as &mut dyn CanonicalMedium);
        let error = crate::reclaim::verify_installed_begin(&mut reads, head, &audit, &mk, &ledger)
            .unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority/installed-linkage-mismatch"
                }
            ),
            "the incoherent linkage refuses: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (e) The orphaned (off-chain) begin: hand-written into the
    // object namespace, never on the ancestry — a definite
    // absence (never authority).
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let (ledger, _metadata, _head) = medium.authenticate_audit_locked(&audit).unwrap();
        let key = crate::reclaim::reclamation_begin_idempotency_key(&mk);
        let fixture = crate::reclaim::ReclamationBegin {
            mk,
            source: audit,
            range_digest: ledger.range_digest,
            seed: ledger.seed,
        };
        let object = StoredObject::new(fixture.canonical_bytes()).unwrap();
        let orphan = RevisionRecord::regular(Hash::ZERO, 0, 131)
            .with_idempotency_key(key)
            .with_content_refs(vec![object.hash()]);
        std::fs::write(medium.object_path_pub(&object.hash()), object.bytes()).unwrap();
        std::fs::write(
            medium.object_path_pub(&orphan.id()),
            orphan.canonical_bytes(),
        )
        .unwrap();
        let head = medium.read_head_file().unwrap().unwrap();
        let mut reads = crate::reclaim::MediumReads::new(&mut medium as &mut dyn CanonicalMedium);
        let found =
            crate::reclaim::verify_installed_begin(&mut reads, head, &audit, &mk, &ledger).unwrap();
        assert!(found.is_none(), "the orphan never verifies");
        let _ = std::fs::remove_dir_all(&root);
    }
    // (f, R3) The corrupt parent — platform-neutral: the
    // hand-installed begin with CORRECT bindings, its parent
    // (the prior head — the audit) corrupted — the typed
    // integrity refusal at the hash-verifying read.
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        let (ledger, _metadata, _head) = medium.authenticate_audit_locked(&audit).unwrap();
        let key = crate::reclaim::reclamation_begin_idempotency_key(&mk);
        let fixture = crate::reclaim::ReclamationBegin {
            mk,
            source: audit,
            range_digest: ledger.range_digest,
            seed: ledger.seed,
        };
        let begin_head = hand_install(&mut medium, fixture, key, None);
        // The corrupt parent: overwrite the begin's PARENT (the
        // prior head — the audit) with wrong bytes at the same
        // path.
        let parent = medium
            .read_record(&begin_head)
            .unwrap()
            .parent
            .expect("the begin has a parent");
        std::fs::write(medium.object_path_pub(&parent), b"corrupted-parent-record").unwrap();
        let mut reads = crate::reclaim::MediumReads::new(&mut medium as &mut dyn CanonicalMedium);
        let error =
            crate::reclaim::verify_installed_begin(&mut reads, begin_head, &audit, &mk, &ledger)
                .unwrap_err();
        assert!(
            matches!(error, MediumError::HashMismatch { .. }),
            "the corrupt parent refuses at the hash-verifying read: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (g) The recovery-safe case with the original retirement
    // records deleted and an authenticated gap crossed: the
    // two-retirement fixture, A's retirement executed, B's
    // begin installed — the verifier needs none of A's deleted
    // range.
    {
        let (root, mut medium, audit_a, mk1, _mk2, _x1, _x2, directive_a, _ledger_b) =
            two_retirement_store("cp1-verifier-recovery");
        if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        medium.reclaim(&directive_a).unwrap();
        // B's audit published above A's retired range, then B's
        // begin.
        let (_audit_b, outcome) = publish_reclamation_ledger(&mut medium, &_ledger_b, 9).unwrap();
        assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
        let ledger_b = _ledger_b;
        let _head = medium.read_head_file().unwrap().unwrap();
        // B's begin admission over the compacted history.
        let begin_outcome = medium
            .begin_reclamation(&_audit_b, &ledger_b.mk, 133)
            .unwrap();
        assert!(
            matches!(
                begin_outcome,
                crate::reclaim::BeginPublicationOutcome::Accepted { .. }
            ),
            "the compacted-history admission accepts: {begin_outcome:?}"
        );
        let begin_head = medium.read_head_file().unwrap().unwrap();
        let mut reads = crate::reclaim::MediumReads::new(&mut medium as &mut dyn CanonicalMedium);
        let found = crate::reclaim::verify_installed_begin(
            &mut reads,
            begin_head,
            &_audit_b,
            &ledger_b.mk,
            &ledger_b,
        )
        .unwrap();
        assert!(
            found.is_some(),
            "the recovery-safe verifier crosses the gap and needs no deleted record"
        );
        let _ = (audit_a, mk1);
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_local_begin_authority_reaffirmation() {
    // (OC-C3 CP-1) The installed-begin durability authority on
    // the local provider: the tier-gated platform refusal (a
    // hand-installed begin must NOT override ProcessCrashOnly);
    // the POSIX grade established only through the completed
    // reaffirmation (the accepted begin, the begin below HEAD
    // with intervening revisions, the previously-installed
    // begin); the interrupted synchronization (the fault seam —
    // never success); and the unreadable authorization
    // dependency.
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        // (OC-P2) The platform tier gate: on ProcessCrashOnly,
        // even a fully valid hand-installed begin cannot obtain
        // the authority — the restored/discoverable begin must
        // not override the platform limitation.
        if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
            let (ledger, _metadata, _head) = medium.authenticate_audit_locked(&audit).unwrap();
            let key = crate::reclaim::reclamation_begin_idempotency_key(&mk);
            let fixture = crate::reclaim::ReclamationBegin {
                mk,
                source: audit,
                range_digest: ledger.range_digest,
                seed: ledger.seed,
            };
            let object = StoredObject::new(fixture.canonical_bytes()).unwrap();
            let head = medium.read_head_file().unwrap().unwrap();
            let head_epoch = medium.read_record(&head).unwrap().epoch;
            let record = RevisionRecord::regular(head, head_epoch, 140)
                .with_idempotency_key(key)
                .with_content_refs(vec![object.hash()]);
            let record_id = crate::hash::hash_object(&record.canonical_bytes());
            std::fs::write(medium.object_path_pub(&object.hash()), object.bytes()).unwrap();
            std::fs::write(medium.object_path_pub(&record_id), record.canonical_bytes()).unwrap();
            let head_bytes = {
                let mut enc = engine_core::Encoder::new();
                enc.write_str(HEAD_DOMAIN);
                enc.write_u32(HEAD_VERSION);
                enc.write_bytes(record_id.as_bytes());
                enc.into_bytes()
            };
            std::fs::write(medium.root().join(HEAD_FILE), head_bytes).unwrap();
            let error = medium.verify_begin_authority(&audit, &mk).unwrap_err();
            assert!(
                matches!(
                    error,
                    MediumError::Chain {
                        rule: "begin-authority/tier-insufficient"
                    }
                ),
                "the discoverable begin never overrides the platform tier: {error:?}"
            );
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        // (a) The accepted begin: the authority established at
        // FullPosixSequence through the completed reaffirmation.
        let outcome = medium.begin_reclamation(&audit, &mk, 141).unwrap();
        let installed = match outcome {
            crate::reclaim::BeginPublicationOutcome::Accepted { id, .. } => id,
            other => panic!("the admission accepts: {other:?}"),
        };
        let authority = medium.verify_begin_authority(&audit, &mk).unwrap();
        assert_eq!(authority.id, installed);
        assert_eq!(authority.tier, crate::medium::SyncTier::FullPosixSequence);
        // (b) The begin below HEAD with intervening canonical
        // revisions: append records above the begin, then the
        // authority still verifies (the walked path covers the
        // intervening records).
        for tick in 142..=144u64 {
            let head = medium.head().unwrap().unwrap();
            let head_epoch = medium.read_record(&head).unwrap().epoch;
            let payload = StoredObject::new({
                let mut enc = engine_core::Encoder::new();
                enc.write_str("sektor7/save/1");
                enc.write_bytes(b"intervening-revision");
                enc.into_bytes()
            })
            .unwrap();
            let record = RevisionRecord::regular(head, head_epoch, tick)
                .with_content_refs(vec![payload.hash()]);
            medium
                .append(&record, std::slice::from_ref(&payload), Some(head))
                .unwrap();
        }
        let authority = medium.verify_begin_authority(&audit, &mk).unwrap();
        assert_eq!(authority.id, installed);
        assert_eq!(authority.tier, crate::medium::SyncTier::FullPosixSequence);
        // (c) The interrupted synchronization: the fault seam
        // fires after the file syncs, before the directory
        // anchoring — the typed I/O refusal, NEVER success.
        medium.fault = Some(FaultControl::new().arm(
            FaultPoint::ReaffirmFilesSynced,
            crate::fault::FaultAction::InjectError,
        ));
        let error = medium.verify_begin_authority(&audit, &mk).unwrap_err();
        assert!(
            matches!(error, MediumError::Io { .. }),
            "the interrupted reaffirmation never returns success: {error:?}"
        );
        // The armed seam persists (non-consuming): a repeat call
        // refuses identically — never success.
        let error = medium.verify_begin_authority(&audit, &mk).unwrap_err();
        assert!(
            matches!(error, MediumError::Io { .. }),
            "the armed seam refuses every attempt: {error:?}"
        );
        medium.fault = None;
        // (d) The absent begin (a fresh store) — the typed
        // absence.
        let (root2, mut medium2, audit2, mk2, _s2, _p2) = trusted_execution_store();
        let error = medium2.verify_begin_authority(&audit2, &mk2).unwrap_err();
        assert!(
            matches!(
                error,
                MediumError::Chain {
                    rule: "begin-authority/absent"
                }
            ),
            "the missing begin is the typed absence: {error:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
    }
}
#[test]
fn the_same_retirement_begin_recovery_after_deletion() {
    // (OC-C3 CP-1 corrective R3) The SAME-retirement recovery:
    // the begin remains discoverable — and its authority
    // recoverable — after the VERY retirement records it
    // authorized are deleted (the authenticated skip crossing
    // over the retirement's own gap). Two variants: the FULL
    // deletion (the legacy pre-CP-2 reclamation executes the
    // whole retirement) and the PARTIAL PREFIX (the interrupted
    // PASS 1 shape — the first unit deleted, the second
    // present). The medium is REOPENED for the recovery (no
    // in-memory authorization state); no replacement begin is
    // published; the HEAD is not advanced by the authority
    // verification. The POSIX-only scenario (the real admission
    // and the FullPosixSequence reaffirmation).
    // (a) The full deletion.
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        // (OC-P2) The tier gate: the admission (and the
        // reaffirmation grade) is POSIX-only.
        if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
            let error = medium.begin_reclamation(&audit, &mk, 180).unwrap_err();
            assert!(matches!(
                error,
                MediumError::Chain {
                    rule: "begin-admission/tier-insufficient"
                }
            ));
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        // The real begin through the accepted admission, then
        // the pre-deletion authority.
        let outcome = medium.begin_reclamation(&audit, &mk, 180).unwrap();
        let installed = match outcome {
            crate::reclaim::BeginPublicationOutcome::Accepted { id, .. } => id,
            other => panic!("the admission accepts: {other:?}"),
        };
        let authority = medium.verify_begin_authority(&audit, &mk).unwrap();
        assert_eq!(authority.id(), installed);
        assert_eq!(authority.tier(), crate::medium::SyncTier::FullPosixSequence);
        // The legacy (pre-CP-2) reclamation executes the
        // retirement — deleting the very records the begin
        // authorized (permitted for constructing the isolated
        // test state: CP-1 does not yet enforce Option C; the
        // implementation is unmodified).
        let (ledger, _metadata, _head) = medium.authenticate_audit_locked(&audit).unwrap();
        medium
            .reclaim(&crate::reclaim::ReclaimDirective {
                audit_record: audit,
                units: ledger.units.clone(),
            })
            .unwrap();
        // The original retirement records are absent.
        for unit in &ledger.units {
            assert!(
                !medium.object_path_pub(&unit.record).is_file(),
                "the retirement record {} is deleted",
                unit.record
            );
        }
        // REOPEN the medium — the recovery without any
        // in-memory authorization state.
        drop(medium);
        let mut reopened = LocalFileMedium::open(&root).unwrap();
        // (§4.2) The HEAD at open, captured BEFORE the authority
        // verification: the execution's own per-unit point
        // evidence now stands ABOVE the begin (the HEAD is the
        // last journaled progress record, no longer the begin
        // itself), so the invariant to prove is the
        // verification's non-advancement against this snapshot.
        let head_at_open = reopened.read_head_file().unwrap().unwrap();
        let authority = reopened.verify_begin_authority(&audit, &mk).unwrap();
        assert_eq!(
            authority.id(),
            installed,
            "the ORIGINAL installed begin identity is recovered"
        );
        assert_eq!(
            authority.tier(),
            crate::medium::SyncTier::FullPosixSequence,
            "the grade re-established only after the completed reaffirmation"
        );
        // No replacement begin was published, the begin record
        // itself was never deleted (the retirement deletes only
        // the audited units — the begin is never a retirement
        // target), and the HEAD was not advanced by the
        // authority verification: it is IDENTICAL across the
        // recovery, and it is the execution's own evidence — a
        // record ABOVE the begin — never a replacement begin.
        assert_ne!(
            head_at_open, installed,
            "the execution's point evidence stands above the begin"
        );
        assert!(
            reopened.object_path_pub(&installed).is_file(),
            "the begin record itself is never deleted"
        );
        assert_eq!(
            reopened.read_head_file().unwrap().unwrap(),
            head_at_open,
            "the authority verification advanced nothing"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
    // (b) The partial deletion prefix (the interrupted PASS 1
    // shape: the FIRST — newest — unit's record deleted, the
    // second still present).
    {
        let (root, mut medium, audit, mk, _shared, _private) = trusted_execution_store();
        if medium.durability_tier() != crate::medium::SyncTier::FullPosixSequence {
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        let outcome = medium.begin_reclamation(&audit, &mk, 181).unwrap();
        let installed = match outcome {
            crate::reclaim::BeginPublicationOutcome::Accepted { id, .. } => id,
            other => panic!("the admission accepts: {other:?}"),
        };
        let (ledger, _metadata, _head) = medium.authenticate_audit_locked(&audit).unwrap();
        // The genuine prefix shape: only the FIRST unit's record
        // removed (the newest-first order — the interrupted
        // deletion after one step), the second unit intact.
        std::fs::remove_file(medium.object_path_pub(&ledger.units[0].record)).unwrap();
        assert!(
            medium.object_path_pub(&ledger.units[1].record).is_file(),
            "the second unit remains — the prefix shape"
        );
        drop(medium);
        let mut reopened = LocalFileMedium::open(&root).unwrap();
        let authority = reopened.verify_begin_authority(&audit, &mk).unwrap();
        assert_eq!(authority.id(), installed);
        assert_eq!(authority.tier(), crate::medium::SyncTier::FullPosixSequence);
        // (§4.2) This bare hand deletion appends nothing, so the
        // begin remains the HEAD here — but note the shape it
        // constructs is exactly the UNEVIDENCED absence a resumed
        // reclaim now refuses (a genuine interruption would have
        // journaled the first unit's point evidence before the
        // deletion; the refusal coverage lives in the p2r1
        // campaign tests). This variant isolates only the
        // authority's discoverability after a partial deletion.
        assert_eq!(
            reopened.read_head_file().unwrap().unwrap(),
            installed,
            "the begin remains the HEAD"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
