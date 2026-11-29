//! Build-time provenance for the S6-C3 soak runner: the exact git
//! commit and clean/dirty status the binary was BUILT FROM (best
//! effort — `unknown` when git is unavailable, e.g. an exported
//! source tree). This is the "built-from" record the soak summary
//! and evidence manifest carry; the hardware runbooks verify the
//! RUNTIME checkout independently (`git rev-parse HEAD` + `git
//! status --porcelain` before the run), because a cached build can
//! outlive a checkout change.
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
    let output = Command::new("git").args(args).current_dir(cwd).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|text| text.trim().to_string())
}

fn main() {
    let crate_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let provenance = build_provenance::resolve(
        &crate_root,
        &|name| std::env::var(name).ok(),
        &real_git,
    );
    for directive in build_provenance::cargo_directives(&provenance) {
        println!("{directive}");
    }
    for (name, value) in build_provenance::rustc_env_exports(&provenance) {
        println!("cargo:rustc-env={name}={value}");
    }
}
