#![cfg(all(feature = "sqlite", feature = "presentation"))]

//! Disposable OPTION 1 controls for direct creation and persisted call boundaries.
//! Direct creation is not atomic: every injected failure can leave a partial final
//! directory. These tests preserve that evidence, refuse overwrite/retry, and use
//! only public reopen/document/asset/binding oracles. The Night Market example's
//! private fault seam remains a separate heavy-leg witness driven by driver.py.

use engine_core::Encoder;
use engine_persist::hash::{Hash, hash_object};
use engine_persist::reclaim::{
    JournalRootBinding, find_installed_journal_root_binding, founding_identity_medium,
    journal_root_id,
};
use engine_persist::{CanonicalMedium, SqliteMedium};
use engine_renderer::textures::TextureRole;
use engine_renderer::{
    TextureAsset, TextureExtent,
    cook::{SourceIdentity, cook_asset},
};
use engine_slice::app::{AssetKind, AssetRef, ProjectService, gltf};
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static SCRATCH_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    Unfurnished,
    Furnished,
    Sample,
}

impl Flow {
    fn label(self) -> &'static str {
        match self {
            Self::Unfurnished => "unfurnished",
            Self::Furnished => "furnished",
            Self::Sample => "sample",
        }
    }

    fn expected_steps(self) -> usize {
        match self {
            Self::Unfurnished => 20,
            Self::Furnished => 38,
            Self::Sample => 5,
        }
    }

    fn expected_operations(self) -> Vec<&'static str> {
        if self == Self::Sample {
            return vec![
                "ProjectService::create",
                "register_asset",
                "attach_asset",
                "move_object",
                "close",
            ];
        }
        let mut operations = vec!["ProjectService::create"];
        for lot in 0..5 {
            operations.extend(["create_object", "publish_sign", "bind_sign"]);
            if lot == 2 {
                operations.extend([
                    "publish_alternate_sign",
                    "create_preset_definition",
                    "create_preset_definition",
                ]);
            }
        }
        if self == Self::Furnished {
            operations.extend([
                "register_counter_mesh",
                "publish_counter_finish",
                "create_counter_definition",
            ]);
            for _ in 0..6 {
                operations.extend(["create_counter_object", "set_counter_definition"]);
            }
            operations.extend([
                "publish_cinema_prints",
                "create_cinema_object",
                "bind_cinema_sign",
            ]);
        }
        operations.push("close");
        operations
    }
}

#[derive(Debug)]
enum Failure {
    Injected {
        step: usize,
        operation: &'static str,
    },
    Operation {
        step: usize,
        operation: &'static str,
        message: String,
    },
}

impl Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Injected { step, operation } => {
                write!(
                    formatter,
                    "injected failure after step {step} ({operation})"
                )
            }
            Self::Operation {
                step,
                operation,
                message,
            } => write!(
                formatter,
                "operation before step {step} ({operation}) failed: {message}"
            ),
        }
    }
}

#[derive(Clone, Debug)]
struct PublishedAsset {
    reference: AssetRef,
    bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
struct PrefixOracle {
    operation: &'static str,
    document: Vec<u8>,
    document_hash: Hash,
    tick: u64,
    published: Vec<PublishedAsset>,
}

impl PrefixOracle {
    fn capture(
        operation: &'static str,
        project: &ProjectService,
        published: &[PublishedAsset],
    ) -> Self {
        let document = project
            .load_document()
            .unwrap_or_else(|error| panic!("load document after {operation}: {error}"))
            .encode();
        assert_eq!(
            project.document().encode(),
            document,
            "the open service and disk document differ after {operation}"
        );
        let document_hash = hash_object(&document);
        for asset in published {
            let bytes = project
                .read_asset(&asset.reference)
                .unwrap_or_else(|error| {
                    panic!(
                        "read {} after {operation}: {error}",
                        asset.reference.hash.hex()
                    )
                });
            assert_eq!(bytes, asset.bytes, "asset bytes changed after {operation}");
            assert_eq!(hash_object(&bytes), asset.reference.hash);
        }
        for reference in project.document().asset_table() {
            assert!(
                published.iter().any(|asset| asset.reference == reference),
                "document reference {} was not published after {operation}",
                reference.hash.hex()
            );
        }
        assert_asset_inventory(project.root(), published);
        Self {
            operation,
            document,
            document_hash,
            tick: project.clock_tick(),
            published: published.to_vec(),
        }
    }
}

#[derive(Debug)]
struct BindingOracle {
    founding: Hash,
    root_id: Hash,
    location: String,
    record_id: Hash,
    record_bytes: Vec<u8>,
    object_id: Hash,
    object_bytes: Vec<u8>,
    active_journal: PathBuf,
}

impl BindingOracle {
    fn assert_unchanged(&self, before: &Self) {
        assert_eq!(self.founding, before.founding, "founding changed");
        assert_eq!(self.root_id, before.root_id, "journal root ID changed");
        assert_eq!(self.location, before.location, "journal location changed");
        assert_eq!(
            self.record_id, before.record_id,
            "binding record ID changed"
        );
        assert_eq!(
            self.record_bytes, before.record_bytes,
            "binding record bytes changed"
        );
        assert_eq!(
            self.object_id, before.object_id,
            "binding object ID changed"
        );
        assert_eq!(
            self.object_bytes, before.object_bytes,
            "binding object bytes changed"
        );
        assert_eq!(
            self.active_journal, before.active_journal,
            "active journal path changed"
        );
    }
}

#[derive(Debug)]
struct DriveSuccess {
    steps: usize,
    prefixes: Vec<PrefixOracle>,
    final_prefix: PrefixOracle,
    binding: BindingOracle,
}

struct Matrix {
    fail_after: Option<usize>,
    record: bool,
    step: usize,
    prefixes: Vec<PrefixOracle>,
}

impl Matrix {
    fn new(fail_after: Option<usize>, record: bool) -> Self {
        Self {
            fail_after,
            record,
            step: 0,
            prefixes: Vec::new(),
        }
    }

    fn operation<T, E: Display>(
        &self,
        operation: &'static str,
        result: Result<T, E>,
    ) -> Result<T, Failure> {
        result.map_err(|error| Failure::Operation {
            step: self.step + 1,
            operation,
            message: error.to_string(),
        })
    }

    fn advance(&mut self, operation: &'static str) -> Result<(), Failure> {
        self.step += 1;
        if self.fail_after == Some(self.step) {
            return Err(Failure::Injected {
                step: self.step,
                operation,
            });
        }
        Ok(())
    }

    fn after(
        &mut self,
        operation: &'static str,
        project: &ProjectService,
        published: &[PublishedAsset],
    ) -> Result<(), Failure> {
        self.advance(operation)?;
        if self.record {
            self.prefixes
                .push(PrefixOracle::capture(operation, project, published));
        }
        Ok(())
    }
}

fn scratch_root(label: &str) -> PathBuf {
    let sequence = SCRATCH_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::var_os("STORE_ART_FAULT_MAX_SCRATCH")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join(format!(
        "postrust-store-art-fault-max-{label}-{}-{sequence}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir(&root).unwrap();
    root
}

fn sample_envelope() -> Vec<u8> {
    let source = include_bytes!("../../../sample/crate-mesh.glb");
    let (_, envelope) = gltf::import_for_store(source).unwrap();
    let mut independent = Encoder::new();
    independent.write_str("postrust/admitted-mesh/1");
    independent.write_bytes(source);
    assert_eq!(envelope, independent.into_bytes());
    assert_eq!(
        hash_object(&envelope).hex(),
        "0f1fdfa6a73cd7cc073b8c9acc9b4e343a39166cb5e7155a684faba6bd5d8051"
    );
    envelope
}

fn texture(marker: u8) -> TextureAsset {
    TextureAsset {
        bytes: vec![marker; 4 * 4 * 4],
        extent: TextureExtent {
            width: 4,
            height: 4,
            bytes_per_texel: 4,
        },
        role: TextureRole::WorldMaterial,
        cooked: None,
    }
}

fn remember(
    matrix: &Matrix,
    project: &ProjectService,
    reference: AssetRef,
    operation: &'static str,
    published: &mut Vec<PublishedAsset>,
) -> Result<(), Failure> {
    let bytes = matrix.operation(operation, project.read_asset(&reference))?;
    assert_eq!(hash_object(&bytes), reference.hash);
    published.push(PublishedAsset { reference, bytes });
    Ok(())
}

fn register_mesh(
    matrix: &Matrix,
    project: &ProjectService,
    envelope: Vec<u8>,
    operation: &'static str,
    published: &mut Vec<PublishedAsset>,
) -> Result<AssetRef, Failure> {
    let reference = matrix
        .operation(
            operation,
            project.register_asset(AssetKind::StaticMesh, envelope),
        )?
        .reference;
    remember(matrix, project, reference, operation, published)?;
    Ok(reference)
}

fn publish(
    matrix: &Matrix,
    project: &ProjectService,
    marker: u8,
    name: &str,
    operation: &'static str,
    published: &mut Vec<PublishedAsset>,
) -> Result<AssetRef, Failure> {
    let source = texture(marker);
    let cooked = matrix.operation(
        operation,
        cook_asset(
            &source,
            &SourceIdentity {
                name: name.to_owned(),
                license: "PostRust store-art fault-max disposable fixture".to_owned(),
                source_sha256: engine_core::sha256::digest(&source.bytes),
            },
        ),
    )?;
    let reference = matrix
        .operation(operation, project.register_cooked_texture(&cooked))?
        .reference;
    remember(matrix, project, reference, operation, published)?;
    Ok(reference)
}

fn populate_sample(
    matrix: &mut Matrix,
    project: &mut ProjectService,
    envelope: Vec<u8>,
    published: &mut Vec<PublishedAsset>,
) -> Result<(), Failure> {
    let reference = register_mesh(matrix, project, envelope, "register_asset", published)?;
    matrix.after("register_asset", project, published)?;
    let id = project.object().id;
    matrix.operation("attach_asset", project.attach_asset(id, reference))?;
    matrix.after("attach_asset", project, published)?;
    let translation = project.object().translation;
    matrix.operation("move_object", project.move_object(id, translation))?;
    matrix.after("move_object", project, published)?;
    Ok(())
}

fn populate_market(
    matrix: &mut Matrix,
    project: &mut ProjectService,
    furnished: bool,
    published: &mut Vec<PublishedAsset>,
) -> Result<(), Failure> {
    for lot in 0..5 {
        let id = matrix.operation(
            "create_object",
            project.create_object(
                format!("Night Market stall {lot}"),
                [8.0 * lot as f32, 0.0, 0.0],
            ),
        )?;
        matrix.after("create_object", project, published)?;
        let sign = publish(
            matrix,
            project,
            0x10 + lot as u8,
            &format!("Fault-max sign {lot}"),
            "publish_sign",
            published,
        )?;
        matrix.after("publish_sign", project, published)?;
        let _ = matrix.operation("bind_sign", project.bind_sign(id, sign))?;
        matrix.after("bind_sign", project, published)?;
        if lot == 2 {
            let alternate = publish(
                matrix,
                project,
                0xa5,
                "Fault-max alternate sign",
                "publish_alternate_sign",
                published,
            )?;
            matrix.after("publish_alternate_sign", project, published)?;
            for (face, reference) in [("KITE", sign), ("PULSE", alternate)] {
                let _ = matrix.operation(
                    "create_preset_definition",
                    project.create_definition(format!("Market preset {face}"), vec![reference]),
                )?;
                matrix.after("create_preset_definition", project, published)?;
            }
        }
    }

    if furnished {
        let mesh = register_mesh(
            matrix,
            project,
            sample_envelope(),
            "register_counter_mesh",
            published,
        )?;
        matrix.after("register_counter_mesh", project, published)?;
        let finish = publish(
            matrix,
            project,
            0x5a,
            "Market counter finishes",
            "publish_counter_finish",
            published,
        )?;
        matrix.after("publish_counter_finish", project, published)?;
        let mut assets = vec![mesh, finish];
        assets.sort_by_key(|reference| reference.hash);
        let kit = matrix.operation(
            "create_counter_definition",
            project.create_definition("Market counter kit".to_owned(), assets),
        )?;
        matrix.after("create_counter_definition", project, published)?;
        for slot in 0..6 {
            let id = matrix.operation(
                "create_counter_object",
                project.create_object(
                    format!("Market counter {slot}"),
                    [40.0 + slot as f32, 0.0, 0.0],
                ),
            )?;
            matrix.after("create_counter_object", project, published)?;
            let _ = matrix.operation(
                "set_counter_definition",
                project.set_object_definition(id, Some(kit)),
            )?;
            matrix.after("set_counter_definition", project, published)?;
        }
        let posters = publish(
            matrix,
            project,
            0xc3,
            "Luna cinema prints",
            "publish_cinema_prints",
            published,
        )?;
        matrix.after("publish_cinema_prints", project, published)?;
        let cinema = matrix.operation(
            "create_cinema_object",
            project.create_object("Luna poster sheet".to_owned(), [24.0, 0.0, 0.0]),
        )?;
        matrix.after("create_cinema_object", project, published)?;
        let _ = matrix.operation("bind_cinema_sign", project.bind_sign(cinema, posters))?;
        matrix.after("bind_cinema_sign", project, published)?;
    }
    Ok(())
}

fn drive(
    root: &Path,
    flow: Flow,
    fail_after: Option<usize>,
    record: bool,
) -> Result<DriveSuccess, Failure> {
    let sample = (flow == Flow::Sample).then(sample_envelope);
    let mut matrix = Matrix::new(fail_after, record);
    let mut published = Vec::new();
    // Service-internal bootstrap writes stay inside this one existing public boundary;
    // no new product fault seam or atomic-creation claim is introduced.
    let mut project = matrix.operation("ProjectService::create", ProjectService::create(root))?;
    matrix.after("ProjectService::create", &project, &published)?;
    match flow {
        Flow::Sample => populate_sample(
            &mut matrix,
            &mut project,
            sample.expect("the sample envelope precedes direct creation"),
            &mut published,
        )?,
        Flow::Unfurnished => populate_market(&mut matrix, &mut project, false, &mut published)?,
        Flow::Furnished => populate_market(&mut matrix, &mut project, true, &mut published)?,
    }
    matrix.operation("close", project.close())?;
    matrix.advance("close")?;

    let binding_before = binding_oracle(root);
    let reopened = ProjectService::open(root)
        .unwrap_or_else(|error| panic!("reopen completed control {}: {error}", root.display()));
    let final_prefix = PrefixOracle::capture("close", &reopened, &published);
    reopened.close().unwrap();
    let binding_after = binding_oracle(root);
    binding_after.assert_unchanged(&binding_before);
    if matrix.record {
        matrix.prefixes.push(final_prefix.clone());
    }
    Ok(DriveSuccess {
        steps: matrix.step,
        prefixes: matrix.prefixes,
        final_prefix,
        binding: binding_after,
    })
}

fn binding_oracle(root: &Path) -> BindingOracle {
    let canonical_root = root.canonicalize().unwrap();
    let journal = canonical_root.join("journal.t1");
    let mut medium = SqliteMedium::open_read_only(canonical_root.join("store.db")).unwrap();
    let founding = founding_identity_medium(&mut medium).unwrap();
    let (record_id, binding) = find_installed_journal_root_binding(&mut medium, &founding)
        .unwrap()
        .expect("direct creation installed its journal-root binding");
    let record = medium.read_record(&record_id).unwrap();
    let record_bytes = record.canonical_bytes();
    assert_eq!(record.id(), record_id);
    assert_eq!(hash_object(&record_bytes), record_id);
    let [object_id] = record.content_refs.as_slice() else {
        panic!("the journal-root binding record has one content object");
    };
    let object_bytes = medium.read_object(object_id).unwrap();
    assert_eq!(hash_object(&object_bytes), *object_id);
    assert_eq!(object_bytes, binding.canonical_bytes());
    assert_eq!(binding.founding, founding);
    let location = JournalRootBinding::location_descriptor(&journal).unwrap();
    assert_eq!(binding.location, location);
    let root_id = journal_root_id(&founding, &location);
    assert_eq!(binding.root_id, root_id);
    let active_journal = engine_persist::active_journal_path(&journal).unwrap();
    assert_eq!(active_journal, journal);
    engine_persist::journal::scan_bound_file(&active_journal, &founding, &root_id).unwrap();
    BindingOracle {
        founding,
        root_id,
        location,
        record_id,
        record_bytes,
        object_id: *object_id,
        object_bytes,
        active_journal,
    }
}

fn assert_asset_inventory(root: &Path, published: &[PublishedAsset]) {
    let entries = match std::fs::read_dir(root.join("assets")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            assert!(
                published.is_empty(),
                "published assets need an asset directory"
            );
            return;
        }
        Err(error) => panic!("read asset directory {}: {error}", root.display()),
    };
    let mut actual: Vec<String> = entries
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    actual.sort();
    let mut expected: Vec<String> = published
        .iter()
        .map(|asset| asset.reference.hash.hex())
        .collect();
    expected.sort();
    expected.dedup();
    assert_eq!(
        actual,
        expected,
        "asset directory differs at {}",
        root.display()
    );
}

fn assert_prefix(root: &Path, project: &ProjectService, expected: &PrefixOracle) {
    let document = project
        .load_document()
        .unwrap_or_else(|error| panic!("load partial document {}: {error}", root.display()))
        .encode();
    assert_eq!(document, expected.document, "document prefix differs");
    assert_eq!(hash_object(&document), expected.document_hash);
    assert_eq!(project.document().encode(), document);
    assert_eq!(
        project.clock_tick(),
        expected.tick,
        "clock tick changed across reopen"
    );
    for asset in &expected.published {
        let bytes = project.read_asset(&asset.reference).unwrap();
        assert_eq!(bytes, asset.bytes, "published asset bytes differ");
        assert_eq!(hash_object(&bytes), asset.reference.hash);
    }
    assert_asset_inventory(root, &expected.published);
}

fn tree_snapshot(root: &Path) -> Vec<(String, String)> {
    fn walk(root: &Path, directory: &Path, rows: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let metadata = std::fs::symlink_metadata(&path).unwrap();
            if metadata.file_type().is_symlink() {
                rows.push((
                    relative,
                    format!("symlink:{}", std::fs::read_link(path).unwrap().display()),
                ));
            } else if metadata.is_dir() {
                rows.push((format!("{relative}/"), "directory".to_owned()));
                walk(root, &path, rows);
            } else {
                let bytes = std::fs::read(path).unwrap();
                rows.push((
                    relative,
                    format!("file:{}:{}", bytes.len(), hash_object(&bytes).hex()),
                ));
            }
        }
    }
    let mut rows = Vec::new();
    walk(root, root, &mut rows);
    rows
}

fn assert_injected(failure: Failure, step: usize, operation: &'static str) {
    match failure {
        Failure::Injected {
            step: actual_step,
            operation: actual_operation,
        } => {
            assert_eq!(actual_step, step);
            assert_eq!(actual_operation, operation);
        }
        other => panic!("step {step} failed before its injected boundary: {other}"),
    }
}

fn run_flow(flow: Flow) {
    let expected_steps = flow.expected_steps();
    let expected_operations = flow.expected_operations();
    assert_eq!(expected_steps, expected_operations.len());
    let scratch = scratch_root(flow.label());
    let reference = drive(&scratch.join("reference"), flow, None, true)
        .unwrap_or_else(|error| panic!("reference flow failed: {error}"));
    assert_eq!(reference.steps, expected_steps);
    assert_eq!(reference.prefixes.len(), expected_steps);
    let operations: Vec<_> = reference
        .prefixes
        .iter()
        .map(|prefix| prefix.operation)
        .collect();
    assert_eq!(operations, expected_operations);
    if flow == Flow::Sample {
        assert_eq!(
            reference.prefixes[2].document,
            reference.prefixes[3].document
        );
        assert_eq!(reference.prefixes[2].tick, reference.prefixes[3].tick);
        println!("STORE_ART_FAULT_MAX_SAMPLE_NOOP document_unchanged=true tick_unchanged=true");
    }
    for (index, prefix) in reference.prefixes.iter().enumerate() {
        println!(
            "STORE_ART_FAULT_MAX_PREFIX flow={} step={} operation={} scene_sha256={} bytes={} tick={} assets={}",
            flow.label(),
            index + 1,
            prefix.operation,
            prefix.document_hash.hex(),
            prefix.document.len(),
            prefix.tick,
            prefix.published.len()
        );
    }

    for step in 1..=expected_steps {
        let case = scratch.join(format!("fault-{step:02}"));
        std::fs::create_dir(&case).unwrap();
        let root = case.join("project");
        std::fs::write(case.join("user-sentinel"), b"preserve me").unwrap();
        let failure = drive(&root, flow, Some(step), false)
            .expect_err("the injected boundary must fail direct creation");
        assert_injected(failure, step, expected_operations[step - 1]);
        assert!(
            root.is_dir(),
            "step {step} left no partial-project evidence"
        );

        let before_retry = tree_snapshot(&case);
        assert!(
            ProjectService::create(&root).is_err(),
            "retry overwrote a partial project"
        );
        assert_eq!(
            tree_snapshot(&case),
            before_retry,
            "retry changed either side"
        );

        let binding_before = binding_oracle(&root);
        let reopened = ProjectService::open(&root)
            .unwrap_or_else(|error| panic!("partial reopen at step {step}: {error}"));
        assert_prefix(&root, &reopened, &reference.prefixes[step - 1]);
        reopened.close().unwrap();
        let binding_after = binding_oracle(&root);
        binding_after.assert_unchanged(&binding_before);

        let before_second_retry = tree_snapshot(&case);
        assert!(
            ProjectService::create(&root).is_err(),
            "post-reopen retry overwrote evidence"
        );
        assert_eq!(tree_snapshot(&case), before_second_retry);
        let expected = &reference.prefixes[step - 1];
        println!(
            "STORE_ART_FAULT_MAX_REOPEN flow={} step={step} operation={} scene_sha256={} bytes={} tick={} assets={} binding_record={} binding_root={} document_oracle=true asset_oracle=true binding_unchanged=true retry_preserved=true",
            flow.label(),
            expected.operation,
            expected.document_hash.hex(),
            expected.document.len(),
            expected.tick,
            expected.published.len(),
            binding_after.record_id.hex(),
            binding_after.root_id.hex()
        );
    }

    let clean_case = scratch.join("clean-control");
    std::fs::create_dir(&clean_case).unwrap();
    let clean_root = clean_case.join("project");
    std::fs::write(clean_case.join("user-sentinel"), b"preserve me").unwrap();
    let clean = drive(&clean_root, flow, Some(expected_steps + 1), false)
        .unwrap_or_else(|error| panic!("clean control failed: {error}"));
    assert_eq!(
        clean.steps, expected_steps,
        "an unmodelled persisted boundary exists"
    );
    let reopened = ProjectService::open(&clean_root).unwrap();
    assert_prefix(&clean_root, &reopened, &reference.final_prefix);
    reopened.close().unwrap();
    clean.binding.assert_unchanged(&binding_oracle(&clean_root));
    let before_retry = tree_snapshot(&clean_case);
    assert!(ProjectService::create(&clean_root).is_err());
    assert_eq!(tree_snapshot(&clean_case), before_retry);
    println!(
        "STORE_ART_FAULT_MAX_SUMMARY flow={} steps={expected_steps} partial_reopens={expected_steps} clean_controls=1",
        flow.label()
    );
    println!(
        "STORE_ART_FAULT_MAX_LIMITATION flow={} direct creation is not atomic; partial projects are preserved and never repaired",
        flow.label()
    );
    // Remove only this test's fresh disposable root, never a pre-existing user directory.
    std::fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn unfurnished_example_faults_reopen_all_twenty_prefixes() {
    run_flow(Flow::Unfurnished);
}

#[test]
fn furnished_example_faults_reopen_all_thirty_eight_prefixes() {
    run_flow(Flow::Furnished);
}

#[test]
fn sample_faults_reopen_all_five_call_boundaries() {
    run_flow(Flow::Sample);
}

#[test]
fn collisions_nonempty_symlinks_and_retries_preserve_both_sides() {
    let scratch = scratch_root("collisions");
    let case = scratch.join("case");
    std::fs::create_dir(&case).unwrap();
    let empty = case.join("empty-directory");
    std::fs::create_dir(&empty).unwrap();
    let nonempty = case.join("nonempty-directory");
    std::fs::create_dir(&nonempty).unwrap();
    std::fs::write(nonempty.join("user-work"), b"keep").unwrap();
    let file = case.join("ordinary-file");
    std::fs::write(&file, b"keep").unwrap();
    let cases = if cfg!(unix) { 5 } else { 3 };
    for path in [&empty, &nonempty, &file] {
        let before = tree_snapshot(&case);
        assert!(ProjectService::create(path).is_err());
        assert_eq!(tree_snapshot(&case), before);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let target = case.join("symlink-target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("user-work"), b"keep").unwrap();
        let link = case.join("project-symlink");
        symlink(&target, &link).unwrap();
        let before = tree_snapshot(&case);
        assert!(ProjectService::create(&link).is_err());
        assert_eq!(tree_snapshot(&case), before);

        let dangling = case.join("dangling-symlink");
        let missing = case.join("missing-target");
        symlink(&missing, &dangling).unwrap();
        let before = tree_snapshot(&case);
        assert!(ProjectService::create(&dangling).is_err());
        assert_eq!(tree_snapshot(&case), before);
        assert!(std::fs::symlink_metadata(&missing).is_err());
        assert!(
            std::fs::symlink_metadata(&dangling)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    let complete_case = case.join("complete-control");
    std::fs::create_dir(&complete_case).unwrap();
    let complete_root = complete_case.join("project");
    let complete = drive(&complete_root, Flow::Sample, Some(6), false).unwrap();
    let binding_before = binding_oracle(&complete_root);
    let before = tree_snapshot(&case);
    assert!(ProjectService::create(&complete_root).is_err());
    assert_eq!(tree_snapshot(&case), before);
    let reopened = ProjectService::open(&complete_root).unwrap();
    assert_prefix(&complete_root, &reopened, &complete.final_prefix);
    reopened.close().unwrap();
    binding_oracle(&complete_root).assert_unchanged(&binding_before);
    println!("STORE_ART_FAULT_MAX_COLLISIONS cases={cases} preserved=true");
    // Remove only this test's fresh disposable root, never a pre-existing user directory.
    std::fs::remove_dir_all(scratch).unwrap();
}
