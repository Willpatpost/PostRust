//! Build-time provenance for the S6-C3 soak runner: the revision
//! and tree status the binary was BUILT FROM. Archival build jobs
//! supply the exact revision (`S7_BUILD_REVISION` /
//! `S7_BUILD_TREE_STATUS`, stamped verbatim, with cargo
//! environment change tracking so a new revision forces a
//! rebuild); local work resolves both from git with the honest
//! clean/dirty/UNKNOWN trichotomy (a failed invocation is
//! unavailable, never silently clean). The cargo watch set follows
//! the build's INPUTS (FA-03): the package's own files, its
//! contributing path dependencies (the workspace path-dependency
//! closure, feature-gated at the root), the workspace manifest and
//! lock, and the repository state resolved through the `.git` entry
//! — including linked worktrees, where `.git` is a file pointing
//! into the main repository — so neither a branch-tip advance nor an
//! edit in a contributing crate leaves the cached build stamped
//! stale. A Git-free source export stamps `unknown`/`unknown`/
//! `unavailable` explicitly. The full derivation lives in
//! `build_provenance.rs`.
//!
//! This is the "built-from" record the soak summary and evidence
//! manifest carry; the hardware runbooks verify the RUNTIME
//! checkout independently (`git rev-parse HEAD` + `git status
//! --porcelain` before the run), because a cached build can
//! outlive a checkout change — binary provenance and runtime
//! checkout metadata stay separate by design.
//!
//! The stamping logic lives in `build_provenance.rs` (E5) so
//! `tests/build_provenance.rs` exercises it over real temporary
//! repositories; this file only wires the real environment, git
//! binary, and cargo directive output.

use std::path::{Path, PathBuf};
use std::process::Command;

mod build_provenance;

/// The real git runner (the resolver's contract: `Some` on a
/// successful invocation — EMPTY output included — `None` when git
/// is missing or the invocation fails).
fn real_git(args: &[&str], cwd: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|text| text.trim().to_string())
}

fn main() {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let provenance =
        build_provenance::resolve(&crate_root, &|name| std::env::var(name).ok(), &real_git);
    for directive in build_provenance::cargo_directives(&provenance) {
        println!("{directive}");
    }
    for (name, value) in build_provenance::rustc_env_exports(&provenance) {
        println!("cargo:rustc-env={name}={value}");
    }
}
