//! E5 — reliable build provenance for measurement artifacts: the
//! witness battery over the stamping logic extracted to
//! `build_provenance.rs` (include-shared with `build.rs`, so these
//! tests exercise the REAL algorithm the build runs, not a
//! re-implementation).
//!
//! WITNESS MAP (this file lands with the red-witness commit, while
//! `build_provenance.rs` still carries the pre-E5 algorithm — the
//! tests below assert the DESIRED contract, so they run RED until
//! the fix):
//!
//! * RED `a_git_free_export_discloses_unavailable_provenance` — a
//!   Git-free source export must stamp an UNKNOWN tree status with
//!   an explicit unavailability disclosure; the pre-E5 algorithm
//!   records the failed `git status` as CLEAN because unavailable
//!   and empty output follow the same path.
//! * RED `a_failed_git_status_is_unknown_never_silently_clean` —
//!   the same conflation isolated by injection: rev-parse
//!   succeeds, status fails, and the unavailable status must not
//!   read as clean.
//! * RED `a_branch_tip_advance_moves_the_watched_stamp` — the
//!   cached-build defect: an unchanged crate across a branch-tip
//!   advance. The symbolic HEAD file stays byte-identical
//!   (asserted directly — that is why watching HEAD alone cannot
//!   see an advance), so the watched set must include the ref file
//!   the advance rewrites; the pre-E5 watch path resolves ABOVE
//!   the repository and watches nothing at all.
//! * RED `a_linked_worktree_resolves_the_real_git_dir_through_the_git_file`
//!   — a linked worktree's `.git` is a FILE pointing into the main
//!   repository; the watched HEAD must be the per-worktree git
//!   dir's HEAD resolved through it, and the branch tip's ref file
//!   lives in the SHARED common dir, where a commit made in this
//!   worktree rewrites it.
//! * RED `an_explicit_archival_revision_is_stamped_verbatim` and
//!   RED `the_stamp_rebuilds_when_the_archival_environment_changes`
//!   — the archival job's explicit revision/tree-status inputs,
//!   and the cargo `rerun-if-env-changed` mechanism that forces a
//!   rebuild when a new revision is supplied.
//! * RED `the_evidence_manifest_identifies_the_revision_or_discloses`
//!   — the s6 evidence manifest must name the built revision AND
//!   carry the provenance-source disclosure.
//! * GREEN `a_clean_repository_stamps_the_commit_and_a_clean_tree`
//!   and GREEN `a_modified_tree_stamps_dirty` — the parts the
//!   pre-E5 algorithm already got right, pinned so the fix cannot
//!   regress them.
//!
//! FA-03 (2026-12-08) — the contributing-input watch set, the same
//! way: the tests below pin that the watched set FOLLOWS THE INPUTS
//! ACTUALLY USED (the path-dependency closure, feature-gated at the
//! root; the workspace manifest/lock), while the cargo-level
//! rebuild evidence (the stale-clean reproduction, the re-stamp,
//! the rebuild-scope controls) is retained in the lane report under
//! `~/.local/state/opencode/wave-2d-evidence/fa03-*.log`:
//!
//! * `a_contributing_path_dependency_edit_moves_the_watched_stamp` —
//!   the reproduced defect's contract: an unstaged edit in a
//!   contributing path dependency (no HEAD movement, no package
//!   file touched) must both be inside the watched set and flip the
//!   resolved tree status, so a re-run stamp can never keep reading
//!   the pre-edit clean word.
//! * `an_optional_path_dependency_watches_only_its_enabling_feature`
//!   — the headless composition must not re-stamp on renderer/shell
//!   edits: an optional path dependency is watched only when an
//!   enabling feature is active in the build being stamped.
//! * `the_watch_set_covers_the_transitive_path_dependency_closure` —
//!   a dependency's own path dependencies feed the artifact too.
//! * `a_manifest_the_scanner_cannot_parse_watches_the_sibling_superset`
//!   — parse drift degrades to a bounded over-watch, never the
//!   silent under-watch that is the defect.
//! * `a_workspace_inherited_dependency_watches_the_sibling_superset`
//!   — an UNRESOLVABLE `{ workspace = true }` inheritance (no
//!   [workspace.dependencies] declaration) falls back to coarse,
//!   never a silent skip.
//! * `a_workspace_inherited_path_is_resolved_and_watched_wherever_it_lies`
//!   — a RESOLVED inheritance watches the actual declared path,
//!   including one OUTSIDE the package tree (vendor/), and an edit to
//!   it flips the stamp to dirty (Ergo re-review, FA-03).
//! * `the_workspace_manifest_and_lock_stay_watched` — inherited
//!   fields and the registry resolution are build inputs HEAD
//!   movement cannot see.
//!
//! The full cargo-level demonstration (a scratch crate built
//! across a real branch-tip advance, an explicit-revision change,
//! a linked worktree and a Git-free export, proving the STAMPED
//! binary values move) is recorded in the lane report — these
//! tests pin the same contracts at the logic level so the
//! mechanism stays guarded in CI.

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "../build_provenance.rs"]
mod build_provenance;

use build_provenance::{
    ENV_EXPLICIT_REVISION, ENV_EXPLICIT_TREE_STATUS, ProvenanceSource, TreeStatus,
    cargo_directives, resolve,
};
use engine_slice::persist_demo::{DemoOptions, run_persist_demo_headless};
use engine_slice::soak_evidence::EvidenceConfig;

mod common;

/// A unique scratch root (removed on drop — best-effort), matching
/// the s6_soak convention.
struct TestDir {
    root: PathBuf,
}

impl TestDir {
    fn new(tag: &str) -> Self {
        let root = common::temp_root(&format!("s7-e5-provenance-{tag}"));
        TestDir { root }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The real git binary, with any environment that could REDIRECT
/// repository discovery scrubbed, so the resolver sees the
/// repository the test laid out (and none other).
fn real_git(args: &[&str], cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .output();
    let Ok(output) = output else {
        return None;
    };
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|text| text.trim().to_string())
}

/// Git with the witness identity injected (hermetic: no global
/// config dependency).
fn git_in(repo: &Path, args: &[&str]) -> Option<String> {
    let mut full = vec![
        "-c",
        "user.name=E5 Witness",
        "-c",
        "user.email=witness@postrust.invalid",
    ];
    full.extend_from_slice(args);
    real_git(&full, repo)
}

fn commit(repo: &Path, message: &str) {
    git_in(repo, &["commit", "-q", "--allow-empty", "-m", message])
        .unwrap_or_else(|| panic!("git commit {message}"));
}

/// The environment with no archival override set.
fn no_env(_name: &str) -> Option<String> {
    None
}

/// A repository shaped like the real checkout — the crate root at
/// `crates/engine-slice` INSIDE the repository — so the pre-E5
/// `../../../.git/HEAD` watch path resolves one directory ABOVE
/// the repository, exactly as it does in the real tree.
fn scaffold_repository(root: &Path) -> PathBuf {
    let repo = root.join("repo");
    std::fs::create_dir_all(repo.join("crates").join("engine-slice")).unwrap();
    git_in(&repo, &["init", "-q", "-b", "main"]).unwrap_or_else(|| {
        panic!("git is available — the provenance battery exercises real repositories")
    });
    commit(&repo, "founding");
    repo.join("crates").join("engine-slice")
}

/// Canonicalizing comparison (temp roots can contain symlinks on
/// some platforms; the watch paths are canonicalized).
fn same_path(left: &Path, right: &Path) -> bool {
    let left = std::fs::canonicalize(left).unwrap_or_else(|_| left.to_path_buf());
    let right = std::fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());
    left == right
}

/// GREEN at the extraction (the pre-E5 behavior that was already
/// right — pinned so the fix cannot regress it).
#[test]
fn a_clean_repository_stamps_the_commit_and_a_clean_tree() {
    let cleaner = TestDir::new("clean-pin");
    let crate_root = scaffold_repository(&cleaner.root);
    let provenance = resolve(&crate_root, &no_env, &real_git);
    let head = real_git(&["rev-parse", "HEAD"], &crate_root).expect("git resolves HEAD");
    assert_eq!(provenance.commit, head);
    assert_eq!(provenance.tree, TreeStatus::Clean);
    assert_eq!(provenance.source, ProvenanceSource::Git);
}

/// GREEN at the extraction (compat pin).
#[test]
fn a_modified_tree_stamps_dirty() {
    let cleaner = TestDir::new("dirty-pin");
    let crate_root = scaffold_repository(&cleaner.root);
    std::fs::write(crate_root.join("uncommitted.txt"), "an edit\n").unwrap();
    let provenance = resolve(&crate_root, &no_env, &real_git);
    assert_ne!(provenance.commit, "unknown");
    assert_eq!(provenance.tree, TreeStatus::Dirty);
}

/// RED at the extraction — a Git-free source export: the tree
/// exists, no repository does. The failed status must read UNKNOWN
/// with an explicit unavailability disclosure, never CLEAN.
#[test]
fn a_git_free_export_discloses_unavailable_provenance() {
    let cleaner = TestDir::new("git-free-export");
    let crate_root = cleaner
        .root
        .join("export")
        .join("crates")
        .join("engine-slice");
    std::fs::create_dir_all(&crate_root).unwrap();
    let provenance = resolve(&crate_root, &no_env, &real_git);
    assert_eq!(provenance.commit, "unknown");
    assert_eq!(
        provenance.tree,
        TreeStatus::Unknown,
        "a failed git status is UNAVAILABLE, never silently clean"
    );
    assert_eq!(provenance.source, ProvenanceSource::Unavailable);
}

/// RED at the extraction — the unavailable/empty conflation,
/// isolated by injection: `rev-parse HEAD` succeeds while the
/// status invocation fails. The commit may still be identified,
/// but the tree status must be UNKNOWN (and the source discloses
/// the partial resolution).
#[test]
fn a_failed_git_status_is_unknown_never_silently_clean() {
    let sha = "0123456789abcdef0123456789abcdef01234567";
    let git = |args: &[&str], _cwd: &Path| -> Option<String> {
        if matches!(args, ["rev-parse", "HEAD"]) {
            Some(sha.to_string())
        } else {
            None // every other invocation fails — the status is unavailable
        }
    };
    let provenance = resolve(Path::new("/nonexistent"), &no_env, &git);
    assert_eq!(provenance.commit, sha);
    assert_eq!(
        provenance.tree,
        TreeStatus::Unknown,
        "the failed status must not read as clean"
    );
    assert_eq!(provenance.source, ProvenanceSource::Partial);
}

/// RED at the extraction — the cached-build defect: an unchanged
/// crate across a branch-tip advance. The tip moves by a commit
/// touching NO crate file; the symbolic HEAD file stays
/// byte-identical (asserted directly); the watched set must still
/// contain a path whose content changed, so cargo re-runs the
/// build script and the STAMPED revision moves with the tip.
#[test]
fn a_branch_tip_advance_moves_the_watched_stamp() {
    let cleaner = TestDir::new("tip-advance");
    let crate_root = scaffold_repository(&cleaner.root);
    let repo = cleaner.root.join("repo");
    let before = resolve(&crate_root, &no_env, &real_git);
    let tip_a = real_git(&["rev-parse", "HEAD"], &crate_root).unwrap();
    assert_eq!(before.commit, tip_a);
    // Nothing inside the crate is watched yet: snapshot every
    // watched path that exists (the pre-E5 algorithm watches
    // nothing at all — the defect this witness pins).
    let snapshot: Vec<(PathBuf, Option<Vec<u8>>)> = before
        .watch_paths
        .iter()
        .map(|path| (path.clone(), std::fs::read(path).ok()))
        .collect();
    let head_path = repo.join(".git").join("HEAD");
    let head_before = std::fs::read(&head_path).unwrap();
    // The advance: one commit on the checked-out branch, touching
    // no file in the crate (the cached-build shape).
    commit(&repo, "advance");
    let tip_b = real_git(&["rev-parse", "HEAD"], &crate_root).unwrap();
    assert_ne!(tip_a, tip_b, "the branch tip advanced");
    let head_after = std::fs::read(&head_path).unwrap();
    assert_eq!(
        head_before, head_after,
        "the symbolic HEAD file stays byte-identical across a branch-tip \
         advance — watching it alone cannot see the new tip"
    );
    let moved = before.watch_paths.iter().any(|path| {
        let was = snapshot
            .iter()
            .find(|(watched, _)| watched == path)
            .and_then(|(_, bytes)| bytes.clone());
        match was {
            Some(bytes) => std::fs::read(path).map(|now| now != bytes).unwrap_or(true),
            None => path.exists(), // a watched path APPEARING is a change
        }
    });
    assert!(
        moved,
        "the branch-tip advance must change something the build script \
         watches — otherwise the cached build publishes the older commit \
         {tip_a} as the built-from revision"
    );
    // And once cargo re-runs the script, the stamp follows the tip.
    let after = resolve(&crate_root, &no_env, &real_git);
    assert_eq!(after.commit, tip_b);
}

/// RED at the extraction — the linked worktree: `.git` is a FILE
/// pointing into the main repository's worktrees directory. The
/// watched HEAD must be the PER-WORKTREE git dir's HEAD, resolved
/// through that file, and the branch tip's ref file lives in the
/// SHARED common dir — where a commit made in this worktree
/// rewrites it.
#[test]
fn a_linked_worktree_resolves_the_real_git_dir_through_the_git_file() {
    let cleaner = TestDir::new("linked-worktree");
    let repo = cleaner.root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git_in(&repo, &["init", "-q", "-b", "main"])
        .expect("git is available — the provenance battery exercises real repositories");
    commit(&repo, "founding");
    let worktree = cleaner.root.join("wt");
    git_in(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            worktree.to_str().unwrap(),
            "-b",
            "witness-wt",
        ],
    )
    .expect("git worktree add");
    let crate_root = worktree.join("crates").join("engine-slice");
    std::fs::create_dir_all(&crate_root).unwrap();
    // The linked-worktree shape, documented: `.git` is a gitdir
    // FILE, never a directory.
    let dot_git = std::fs::read_to_string(worktree.join(".git")).unwrap();
    assert!(
        dot_git.starts_with("gitdir: "),
        "the linked worktree's .git is a gitdir file: {dot_git}"
    );
    let before = resolve(&crate_root, &no_env, &real_git);
    let tip_a = real_git(&["rev-parse", "HEAD"], &crate_root)
        .expect("git resolves the worktree HEAD through the gitdir file");
    assert_eq!(before.commit, tip_a);
    let git_dir = real_git(&["rev-parse", "--absolute-git-dir"], &crate_root).unwrap();
    let worktree_head = PathBuf::from(&git_dir).join("HEAD");
    assert!(
        before
            .watch_paths
            .iter()
            .any(|path| same_path(path, &worktree_head)),
        "the watched HEAD must be the per-worktree git dir's HEAD \
         ({}), resolved through the gitdir file",
        worktree_head.display()
    );
    let common = real_git(&["rev-parse", "--git-common-dir"], &crate_root).unwrap();
    let branch_ref = PathBuf::from(&common)
        .join("refs")
        .join("heads")
        .join("witness-wt");
    assert!(
        before
            .watch_paths
            .iter()
            .any(|path| same_path(path, &branch_ref)),
        "the watched set must include the branch tip's ref file in the \
         SHARED common dir ({})",
        branch_ref.display()
    );
    // The advance FROM INSIDE the worktree (no crate file touched).
    let head_before = std::fs::read(&worktree_head).unwrap();
    let snapshot: Vec<(PathBuf, Option<Vec<u8>>)> = before
        .watch_paths
        .iter()
        .map(|path| (path.clone(), std::fs::read(path).ok()))
        .collect();
    commit(&worktree, "worktree-advance");
    let tip_b = real_git(&["rev-parse", "HEAD"], &crate_root).unwrap();
    assert_ne!(tip_a, tip_b, "the worktree's branch tip advanced");
    assert_eq!(
        std::fs::read(&worktree_head).unwrap(),
        head_before,
        "the per-worktree HEAD file stays byte-identical across the advance"
    );
    let moved = before.watch_paths.iter().any(|path| {
        let was = snapshot
            .iter()
            .find(|(watched, _)| watched == path)
            .and_then(|(_, bytes)| bytes.clone());
        match was {
            Some(bytes) => std::fs::read(path).map(|now| now != bytes).unwrap_or(true),
            None => path.exists(),
        }
    });
    assert!(
        moved,
        "the worktree's branch-tip advance must change something watched \
         (the shared ref file) — otherwise the cached build keeps {tip_a}"
    );
    let after = resolve(&crate_root, &no_env, &real_git);
    assert_eq!(after.commit, tip_b);
}

/// RED at the extraction — the archival override: a build job that
/// supplies the exact revision and tree status it built from must
/// be stamped VERBATIM (never re-derived from the local checkout),
/// and an unrecognized explicit status is the honest UNKNOWN.
#[test]
fn an_explicit_archival_revision_is_stamped_verbatim() {
    let cleaner = TestDir::new("explicit-override");
    let crate_root = scaffold_repository(&cleaner.root);
    let revision = "cafebabecafebabecafebabecafebabecafebabe";
    let explicit = |name: &str| -> Option<String> {
        if name == ENV_EXPLICIT_REVISION {
            Some(revision.to_string())
        } else if name == ENV_EXPLICIT_TREE_STATUS {
            Some("dirty".to_string())
        } else {
            None
        }
    };
    let provenance = resolve(&crate_root, &explicit, &real_git);
    assert_eq!(
        provenance.commit, revision,
        "the job's revision is stamped verbatim"
    );
    assert_eq!(
        provenance.tree,
        TreeStatus::Dirty,
        "the job's tree status is stamped verbatim"
    );
    assert_eq!(provenance.source, ProvenanceSource::ExplicitEnv);
    assert!(
        provenance.watch_paths.is_empty(),
        "an explicit stamp watches no git paths — the env vars own the rebuild"
    );
    let unrecognized = |name: &str| -> Option<String> {
        if name == ENV_EXPLICIT_REVISION {
            Some(revision.to_string())
        } else if name == ENV_EXPLICIT_TREE_STATUS {
            Some("not-a-status".to_string())
        } else {
            None
        }
    };
    let provenance = resolve(&crate_root, &unrecognized, &real_git);
    assert_eq!(provenance.tree, TreeStatus::Unknown);
    assert_eq!(provenance.source, ProvenanceSource::ExplicitEnv);
}

/// RED at the extraction — the cargo environment change tracking:
/// the directives must ALWAYS include `rerun-if-env-changed` for
/// BOTH archival inputs (the documented mechanism by which a new
/// revision forces a rebuild), and a git-resolved stamp must watch
/// the repository state AND the package's own files (an edit flips
/// the tree status, so a rebuild from newly-dirty sources must
/// re-stamp — the pre-directive default's package-wide
/// sensitivity, kept explicit).
#[test]
fn the_stamp_rebuilds_when_the_archival_environment_changes() {
    let cleaner = TestDir::new("env-tracking");
    let crate_root = scaffold_repository(&cleaner.root);
    let provenance = resolve(&crate_root, &no_env, &real_git);
    let directives = cargo_directives(&provenance);
    assert!(
        directives.contains(&format!(
            "cargo:rerun-if-env-changed={ENV_EXPLICIT_REVISION}"
        )),
        "a new archival revision must force a rebuild: {directives:?}"
    );
    assert!(
        directives.contains(&format!(
            "cargo:rerun-if-env-changed={ENV_EXPLICIT_TREE_STATUS}"
        )),
        "a new archival tree status must force a rebuild: {directives:?}"
    );
    assert!(
        directives.iter().any(|directive| directive
            == &format!("cargo:rerun-if-changed={}", crate_root.display())
            || same_path(
                Path::new(
                    directive
                        .strip_prefix("cargo:rerun-if-changed=")
                        .unwrap_or(directive)
                ),
                &crate_root,
            )),
        "the package's own files must stay watched (an edit flips the tree \
         status): {directives:?}"
    );
    assert!(
        directives
            .iter()
            .any(|directive| directive.starts_with("cargo:rerun-if-changed=")),
        "the repository state must be watched: {directives:?}"
    );
}

/// The stamped `cargo:rustc-env` exports — the exact names and
/// value vocabulary `persist_demo`'s `env!()` sites read: the
/// commit, the tree TRICHOTOMY word, and the source disclosure.
/// The Git-free export shape is pinned too: `unknown` commit,
/// `unknown` tree, `unavailable` source — the words the manifest
/// disclosure relies on.
#[test]
fn the_stamps_carry_the_trichotomy_and_the_disclosure() {
    let cleaner = TestDir::new("stamp-shape");
    let crate_root = scaffold_repository(&cleaner.root);
    let provenance = resolve(&crate_root, &no_env, &real_git);
    let exports = build_provenance::rustc_env_exports(&provenance);
    assert_eq!(exports[0].0, "S7_GIT_COMMIT");
    assert_eq!(exports[0].1, provenance.commit);
    assert_eq!(exports[1].0, "S7_GIT_DIRTY");
    assert_eq!(exports[1].1, TreeStatus::Clean.as_str());
    assert_eq!(exports[2].0, "S7_GIT_PROVENANCE");
    assert_eq!(exports[2].1, ProvenanceSource::Git.as_str());

    let export_root = cleaner
        .root
        .join("export")
        .join("crates")
        .join("engine-slice");
    std::fs::create_dir_all(&export_root).unwrap();
    let provenance = resolve(&export_root, &no_env, &real_git);
    let exports = build_provenance::rustc_env_exports(&provenance);
    assert_eq!(exports[0].1, "unknown");
    assert_eq!(exports[1].1, TreeStatus::Unknown.as_str());
    assert_eq!(exports[2].1, ProvenanceSource::Unavailable.as_str());
}

/// A repository shaped like the real checkout AND carrying a real
/// dependency edge: `crates/engine-slice` declares
/// `crates/engine-core` as a path dependency, the workspace root
/// manifest and lock sit above both, and everything is committed so
/// the tree starts CLEAN (the FA-03 measurement shape). Returns the
/// slice package root.
fn scaffold_dependent_repository(root: &Path, slice_manifest: &str) -> PathBuf {
    let repo = root.join("repo");
    let slice = repo.join("crates").join("engine-slice");
    let core = repo.join("crates").join("engine-core");
    std::fs::create_dir_all(slice.join("src")).unwrap();
    std::fs::create_dir_all(core.join("src")).unwrap();
    git_in(&repo, &["init", "-q", "-b", "main"]).unwrap_or_else(|| {
        panic!("git is available — the provenance battery exercises real repositories")
    });
    commit(&repo, "founding");
    std::fs::write(
        core.join("Cargo.toml"),
        "[package]\nname = \"engine-core\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(core.join("src").join("lib.rs"), "pub fn core_entry() {}\n").unwrap();
    std::fs::write(slice.join("Cargo.toml"), slice_manifest).unwrap();
    std::fs::write(
        slice.join("src").join("lib.rs"),
        "pub fn slice_entry() {}\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/engine-core\", \"crates/engine-slice\"]\n",
    )
    .unwrap();
    std::fs::write(repo.join("Cargo.lock"), "\n# a committed lock\n").unwrap();
    git_in(&repo, &["add", "-A"]).expect("git add the dependent shape");
    commit(&repo, "the dependent shape");
    slice
}

/// The plain FA-03 shape: one contributing path dependency.
fn plain_dependent_manifest() -> &'static str {
    "[package]\nname = \"engine-slice\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
     \n[dependencies]\nengine-core = { path = \"../engine-core\" }\n"
}

/// FA-03 — the reproduced defect's contract: the watched set must
/// include the contributing path dependency's package root, and an
/// unstaged edit there (no HEAD movement, no package file touched)
/// must flip the resolved tree status — so a re-run stamp reads
/// DIRTY, never the pre-edit clean word the base algorithm kept.
#[test]
fn a_contributing_path_dependency_edit_moves_the_watched_stamp() {
    let cleaner = TestDir::new("contributing-dep");
    let slice_root = scaffold_dependent_repository(&cleaner.root, plain_dependent_manifest());
    let core_root = cleaner.root.join("repo").join("crates").join("engine-core");
    let before = resolve(&slice_root, &no_env, &real_git);
    assert_eq!(before.tree, TreeStatus::Clean);
    assert_eq!(before.source, ProvenanceSource::Git);
    assert!(
        before
            .watch_paths
            .iter()
            .any(|path| same_path(path, &core_root)),
        "the contributing dependency's package root must be watched (FA-03): {:?}",
        before.watch_paths
    );
    // The edit: unstaged, inside the contributing crate, touching no
    // file of the stamped package and moving no ref.
    std::fs::write(
        core_root.join("src").join("lib.rs"),
        "pub fn core_entry() -> u32 { 1 }\n",
    )
    .unwrap();
    let after = resolve(&slice_root, &no_env, &real_git);
    assert_eq!(
        after.commit, before.commit,
        "HEAD did not move — only the tree content did"
    );
    assert_eq!(
        after.tree,
        TreeStatus::Dirty,
        "an edit inside a watched contributing crate must flip the resolved \
         status — the re-run stamp reads dirty, never stale-clean"
    );
}

/// FA-03 — the optional path dependency is watched only when an
/// enabling feature is active in the build being stamped (the
/// headless composition must not re-stamp on renderer/shell edits).
#[test]
fn an_optional_path_dependency_watches_only_its_enabling_feature() {
    let cleaner = TestDir::new("optional-dep");
    let manifest = "[package]\nname = \"engine-slice\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                    \n[dependencies]\nengine-core = { path = \"../engine-core\" }\n\
                    engine-extra = { path = \"../engine-extra\", optional = true }\n\
                    \n[features]\npresentation = [\"dep:engine-extra\"]\n";
    let slice_root = scaffold_dependent_repository(&cleaner.root, manifest);
    let extra_root = cleaner
        .root
        .join("repo")
        .join("crates")
        .join("engine-extra");
    std::fs::create_dir_all(extra_root.join("src")).unwrap();
    std::fs::write(
        extra_root.join("Cargo.toml"),
        "[package]\nname = \"engine-extra\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(
        extra_root.join("src").join("lib.rs"),
        "pub fn extra_entry() {}\n",
    )
    .unwrap();

    let without = resolve(&slice_root, &no_env, &real_git);
    assert!(
        !without
            .watch_paths
            .iter()
            .any(|path| same_path(path, &extra_root)),
        "an optional dependency whose feature is OFF is not an input of this \
         build — watching it would re-stamp the headless composition on \
         renderer/shell edits: {:?}",
        without.watch_paths
    );
    let presentation_on = |name: &str| -> Option<String> {
        if name == "CARGO_FEATURE_PRESENTATION" {
            Some("1".to_string())
        } else {
            None
        }
    };
    let with = resolve(&slice_root, &presentation_on, &real_git);
    assert!(
        with.watch_paths
            .iter()
            .any(|path| same_path(path, &extra_root)),
        "an optional dependency activated by an enabled feature IS an input \
         of this build and must be watched: {:?}",
        with.watch_paths
    );
}

/// FA-03 — a dependency's own path dependencies feed the artifact
/// too: the closure, not just the direct edges.
#[test]
fn the_watch_set_covers_the_transitive_path_dependency_closure() {
    let cleaner = TestDir::new("transitive-deps");
    let slice_root = scaffold_dependent_repository(&cleaner.root, plain_dependent_manifest());
    // engine-core itself depends on engine-anim.
    let core = cleaner.root.join("repo").join("crates").join("engine-core");
    let anim = cleaner.root.join("repo").join("crates").join("engine-anim");
    std::fs::create_dir_all(anim.join("src")).unwrap();
    std::fs::write(
        anim.join("Cargo.toml"),
        "[package]\nname = \"engine-anim\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(anim.join("src").join("lib.rs"), "pub fn anim_entry() {}\n").unwrap();
    std::fs::write(
        core.join("Cargo.toml"),
        "[package]\nname = \"engine-core\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         \n[dependencies]\nengine-anim = { path = \"../engine-anim\" }\n",
    )
    .unwrap();
    let provenance = resolve(&slice_root, &no_env, &real_git);
    assert!(
        provenance
            .watch_paths
            .iter()
            .any(|path| same_path(path, &anim)),
        "the transitive path dependency's root must be watched: {:?}",
        provenance.watch_paths
    );
}

/// FA-03 — parse drift must degrade to a bounded over-watch (the
/// manifest's parent directory, the sibling superset), never the
/// silent under-watch that is the defect: an unclassifiable
/// dependency line cannot leave a contributing crate unwatched.
#[test]
fn a_manifest_the_scanner_cannot_parse_watches_the_sibling_superset() {
    let cleaner = TestDir::new("coarse-fallback");
    let broken = "[package]\nname = \"engine-slice\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                  \n[dependencies]\nengine-core = { path = \"../engine-core\"  // unterminated\n";
    let slice_root = scaffold_dependent_repository(&cleaner.root, broken);
    let crates_dir = cleaner.root.join("repo").join("crates");
    let provenance = resolve(&slice_root, &no_env, &real_git);
    assert!(
        provenance
            .watch_paths
            .iter()
            .any(|path| same_path(path, &crates_dir)),
        "an unparseable dependency section must watch the sibling superset \
         (over-watch), never risk an unwatched contributor: {:?}",
        provenance.watch_paths
    );
}

/// FA-03 (Ergo review) — a workspace-inherited dependency
/// (`{ workspace = true }`) with an UNRESOLVABLE declaration — this
/// scaffold's workspace root declares no [workspace.dependencies], so
/// the inheritance cannot be resolved to a path. It must therefore
/// fall back to coarse (the sibling superset) rather than be silently
/// skipped — a broken inheritance must not reintroduce the stale-clean
/// defect. (No current manifest uses this form; this guards the
/// future. The RESOLVED case is the next witness.)
#[test]
fn a_workspace_inherited_dependency_watches_the_sibling_superset() {
    let cleaner = TestDir::new("workspace-inherited");
    let manifest = "[package]\nname = \"engine-slice\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                    \n[dependencies]\nengine-core = { workspace = true }\n";
    let slice_root = scaffold_dependent_repository(&cleaner.root, manifest);
    let crates_dir = cleaner.root.join("repo").join("crates");
    let provenance = resolve(&slice_root, &no_env, &real_git);
    assert!(
        provenance
            .watch_paths
            .iter()
            .any(|path| same_path(path, &crates_dir)),
        "an unresolvable workspace inheritance must fall back to the \
         sibling superset (coarse), never be silently skipped: {:?}",
        provenance.watch_paths
    );
}

/// A repository whose MEMBER manifest takes its dependencies through
/// `{ workspace = true }` inheritance with the workspace root
/// DECLARING their paths in `[workspace.dependencies]` — one inside
/// the package tree (`crates/engine-core`, inline form) and one
/// OUTSIDE it (`vendor/shared`, `[workspace.dependencies.name]`
/// subtable form — both declaration forms resolve), the outside case
/// being one a package-parent watch would not cover. Everything is
/// committed so the tree starts CLEAN.
fn scaffold_workspace_inheritance(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let repo = root.join("repo");
    let slice = repo.join("crates").join("engine-slice");
    let core = repo.join("crates").join("engine-core");
    let vendor = repo.join("vendor").join("shared");
    std::fs::create_dir_all(slice.join("src")).unwrap();
    std::fs::create_dir_all(core.join("src")).unwrap();
    std::fs::create_dir_all(vendor.join("src")).unwrap();
    git_in(&repo, &["init", "-q", "-b", "main"]).unwrap_or_else(|| {
        panic!("git is available — the provenance battery exercises real repositories")
    });
    commit(&repo, "founding");
    std::fs::write(
        repo.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/engine-core\", \"crates/engine-slice\"]\n\
         \n[workspace.dependencies]\n\
         engine-core = { path = \"crates/engine-core\" }\n\
         \n[workspace.dependencies.vendor-shared]\n\
         path = \"vendor/shared\"\n",
    )
    .unwrap();
    std::fs::write(
        core.join("Cargo.toml"),
        "[package]\nname = \"engine-core\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(core.join("src").join("lib.rs"), "pub fn core_entry() {}\n").unwrap();
    std::fs::write(
        vendor.join("Cargo.toml"),
        "[package]\nname = \"vendor-shared\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(
        vendor.join("src").join("lib.rs"),
        "pub fn vendor_entry() {}\n",
    )
    .unwrap();
    std::fs::write(
        slice.join("Cargo.toml"),
        "[package]\nname = \"engine-slice\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         \n[dependencies]\n\
         engine-core = { workspace = true }\n\
         vendor-shared = { workspace = true }\n",
    )
    .unwrap();
    std::fs::write(
        slice.join("src").join("lib.rs"),
        "pub fn slice_entry() {}\n",
    )
    .unwrap();
    std::fs::write(repo.join("Cargo.lock"), "\n# a committed lock\n").unwrap();
    git_in(&repo, &["add", "-A"]).expect("git add the workspace-inheritance shape");
    commit(&repo, "the workspace-inheritance shape");
    (slice, core, vendor)
}

/// FA-03 (Ergo re-review) — a `{ workspace = true }` dependency's path
/// is declared in the ROOT workspace's [workspace.dependencies], which
/// the scanner must RESOLVE and watch wherever it lies: the declared
/// path can sit OUTSIDE the package tree (vendor/), where the coarse
/// package-parent watch would not cover it and an edit would leave
/// the cached build stamped stale (the FA-03 defect class). The edit
/// witness: editing the outside-the-tree declared path is inside the
/// watched set, so the re-run stamp reads DIRTY.
#[test]
fn a_workspace_inherited_path_is_resolved_and_watched_wherever_it_lies() {
    let cleaner = TestDir::new("workspace-dep-resolution");
    let (slice_root, core_root, vendor_root) = scaffold_workspace_inheritance(&cleaner.root);
    let before = resolve(&slice_root, &no_env, &real_git);
    assert_eq!(before.tree, TreeStatus::Clean);
    assert!(
        before
            .watch_paths
            .iter()
            .any(|path| same_path(path, &core_root)),
        "the workspace-declared path INSIDE the package tree must be watched \
         (resolved, not just the coarse parent): {:?}",
        before.watch_paths
    );
    assert!(
        before
            .watch_paths
            .iter()
            .any(|path| same_path(path, &vendor_root)),
        "the workspace-declared path OUTSIDE the package tree (vendor/) must \
         be watched — the package-parent watch would not cover it: {:?}",
        before.watch_paths
    );
    // The edit witness: an unstaged edit to the outside-the-tree
    // declared path, moving no ref and touching no package file.
    std::fs::write(
        vendor_root.join("src").join("lib.rs"),
        "pub fn vendor_entry() -> u32 { 1 }\n",
    )
    .unwrap();
    let after = resolve(&slice_root, &no_env, &real_git);
    assert_eq!(
        after.commit, before.commit,
        "HEAD did not move — only the tree content did"
    );
    assert_eq!(
        after.tree,
        TreeStatus::Dirty,
        "an edit to the workspace-declared path outside crates/ is watched, \
         so the re-run stamp reads dirty — never the pre-edit clean word"
    );
    assert!(
        after
            .watch_paths
            .iter()
            .any(|path| same_path(path, &vendor_root)),
        "the outside-the-tree declared path stays in the watched set after \
         the edit: {:?}",
        after.watch_paths
    );
}

/// FA-03 — the workspace's own manifest and lock are build inputs
/// (inherited fields, feature unification, the registry resolution)
/// that no HEAD movement can see.
#[test]
fn the_workspace_manifest_and_lock_stay_watched() {
    let cleaner = TestDir::new("workspace-inputs");
    let slice_root = scaffold_dependent_repository(&cleaner.root, plain_dependent_manifest());
    let repo = cleaner.root.join("repo");
    let provenance = resolve(&slice_root, &no_env, &real_git);
    assert!(
        provenance
            .watch_paths
            .iter()
            .any(|path| same_path(path, &repo.join("Cargo.toml"))),
        "the workspace manifest (inherited fields) must be watched: {:?}",
        provenance.watch_paths
    );
    assert!(
        provenance
            .watch_paths
            .iter()
            .any(|path| same_path(path, &repo.join("Cargo.lock"))),
        "the workspace lock (the registry resolution) must be watched: {:?}",
        provenance.watch_paths
    );
}

/// RED at the extraction — the disclosure contract on the real
/// evidence path: the s6 evidence manifest must name the built
/// revision, carry the honest tree-status trichotomy, and disclose
/// WHERE the provenance came from — an unidentified revision must
/// carry the explicit unavailability disclosure, never an implied
/// clean.
#[test]
fn the_evidence_manifest_identifies_the_revision_or_discloses() {
    let cleaner = TestDir::new("manifest-disclosure");
    let options = DemoOptions {
        campaign_dir: cleaner.root.join("campaign"),
        fps: 60,
        present: engine_slice::presentation_options::PresentModePreference::Auto,
        frames: None,
        overlay: true,
        validation: engine_slice::presentation_options::ValidationPreference::Auto,
        headless: true,
        headless_ticks: 2,
        action_at: None,
        poison_at_tick: None,
        abort_at_tick: None,
        park_publication_at_tick: None,
        evidence: Some(EvidenceConfig::new(
            cleaner.root.join("evidence"),
            "provenance-disclosure",
        )),
        evidence_fail_writes: false,
        scenario: None,
        scenario_seed: None,
        soak_wall_seconds: None,
        stabilization_deadline_secs: None,
    };
    let report = run_persist_demo_headless(options).expect("the run completes");
    assert!(
        report
            .evidence
            .as_ref()
            .is_some_and(|outcome| outcome.is_complete()),
        "the evidence package is complete"
    );
    let manifest =
        std::fs::read_to_string(cleaner.root.join("evidence").join("manifest.json")).unwrap();
    assert!(
        manifest.contains("\"git_commit\""),
        "the manifest names the built revision"
    );
    assert!(
        manifest.contains("\"git_dirty\""),
        "the manifest names the built-from tree status"
    );
    assert!(
        manifest.contains("\"git_provenance\""),
        "the manifest discloses where the provenance came from"
    );
    let unidentified = manifest.contains("unknown");
    let disclosed = manifest.contains("unavailable") || manifest.contains("partial");
    assert!(
        !unidentified || disclosed,
        "an unknown provenance must be explicitly disclosed, never implied clean"
    );
}
