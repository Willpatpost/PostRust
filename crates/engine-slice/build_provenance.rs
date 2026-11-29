//! Build-time provenance for the S6-C3 soak runner — the exact
//! revision and tree status the binary was BUILT FROM — extracted
//! from `build.rs` (E5) so the stamping logic is exercised by
//! `tests/build_provenance.rs` over real temporary repositories
//! instead of only through full cargo rebuilds.
//!
//! EXTRACTION STATE (the E5 red-witness commit): this module
//! reproduces the pre-E5 `build.rs` behavior verbatim, defects
//! included, so the witness battery runs red against the REAL
//! algorithm rather than a re-implementation of it:
//!
//! * the cargo watch path is the crate-root-relative
//!   `../../../.git/HEAD`, which resolves ABOVE this repository
//!   from `crates/engine-slice/` (and in a linked worktree the
//!   `.git` entry is a FILE, so the path never exists at all);
//! * a FAILED `git status` and an EMPTY `git status --porcelain`
//!   follow the same path, so an unavailable tree status is
//!   recorded as CLEAN;
//! * the environment is ignored — an archival build job has no way
//!   to supply the revision it built from.
//!
//! The hardware runbooks verify the RUNTIME checkout independently
//! (`git rev-parse HEAD` + `git status --porcelain` before the run)
//! because a cached build can outlive a checkout change; binary
//! provenance (this stamp) and runtime checkout metadata stay
//! separate by design.

use std::path::{Path, PathBuf};

/// The env var an ARCHIVAL build job sets to stamp the exact
/// revision it built from (E5: supplied by the job, never guessed
/// from the local checkout).
#[allow(dead_code)] // (the E5 fix consumes this; the witnesses exercise it now)
pub const ENV_EXPLICIT_REVISION: &str = "S7_BUILD_REVISION";

/// The env var an archival build job sets to stamp the tree status
/// of the revision it built from (`clean`, `dirty` or `unknown`).
#[allow(dead_code)] // (the E5 fix consumes this; the witnesses exercise it now)
pub const ENV_EXPLICIT_TREE_STATUS: &str = "S7_BUILD_TREE_STATUS";

/// The stamped commit when git cannot resolve one (an exported
/// source tree, or a failed invocation) — an explicit `unknown`,
/// never a guess.
pub const UNKNOWN_COMMIT: &str = "unknown";

/// The clean/dirty/unknown trichotomy (E5): an unavailable tree
/// status is UNKNOWN, never silently clean.
#[allow(dead_code)] // (Unknown/parse are the fix's surface; the witnesses pin them now)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeStatus {
    /// `git status --porcelain` succeeded with empty output.
    Clean,
    /// `git status --porcelain` succeeded with findings.
    Dirty,
    /// The invocation failed or git is absent — UNAVAILABLE, which
    /// must never read as clean.
    Unknown,
}

impl TreeStatus {
    /// The stamped value (the manifest and summary carry these
    /// words).
    #[allow(dead_code)] // (the E5 fix consumes this; the witnesses exercise it now)
    pub fn as_str(self) -> &'static str {
        match self {
            TreeStatus::Clean => "clean",
            TreeStatus::Dirty => "dirty",
            TreeStatus::Unknown => "unknown",
        }
    }

    /// Parses the archival job's explicit status; anything missing
    /// or unrecognized is UNKNOWN (the honest default — the job's
    /// word is taken verbatim or not at all).
    #[allow(dead_code)] // (the E5 fix consumes this; the witnesses exercise it now)
    pub fn parse(text: &str) -> TreeStatus {
        match text {
            "clean" => TreeStatus::Clean,
            "dirty" => TreeStatus::Dirty,
            _ => TreeStatus::Unknown,
        }
    }
}

/// Where the stamped provenance came from — the evidence manifest
/// discloses this alongside the values.
#[allow(dead_code)] // (ExplicitEnv/Partial/as_str are the fix's surface; the witnesses pin them now)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProvenanceSource {
    /// The archival build job supplied the revision and status.
    ExplicitEnv,
    /// Git resolved both the commit and the tree status.
    Git,
    /// Git resolved only part of the provenance (for example the
    /// commit but not the tree status).
    Partial,
    /// No provenance at all (a Git-free export).
    Unavailable,
}

impl ProvenanceSource {
    #[allow(dead_code)] // (the E5 fix consumes this; the witnesses exercise it now)
    pub fn as_str(self) -> &'static str {
        match self {
            ProvenanceSource::ExplicitEnv => "explicit",
            ProvenanceSource::Git => "git",
            ProvenanceSource::Partial => "partial",
            ProvenanceSource::Unavailable => "unavailable",
        }
    }
}

/// The provenance one build stamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildProvenance {
    /// The built-from commit (`unknown` when unresolvable).
    pub commit: String,
    /// The built-from tree status.
    pub tree: TreeStatus,
    /// The disclosure marker carried next to the values.
    pub source: ProvenanceSource,
    /// The paths whose change must re-run the build script
    /// (`cargo:rerun-if-changed`); empty when nothing observable
    /// moves the stamp.
    pub watch_paths: Vec<PathBuf>,
}

/// How the resolver reads the environment (test-injectable; the
/// real build passes `std::env::var`).
pub type EnvFn<'a> = &'a dyn Fn(&str) -> Option<String>;

/// How the resolver talks to git: `Some(stdout)` on a SUCCESSFUL
/// invocation (stdout may be EMPTY — an empty `status --porcelain`
/// is a clean tree), `None` when git is missing or the invocation
/// fails (an UNAVAILABLE result, never a clean one).
pub type GitFn<'a> = &'a dyn Fn(&[&str], &Path) -> Option<String>;

/// The pre-E5 watch path, kept verbatim: from the crate root it
/// resolves ABOVE this repository (`crates/engine-slice/../../..`
/// is one directory above the repository root).
const LEGACY_WATCH_RELATIVE: &str = "../../../.git/HEAD";

/// Resolves the build provenance — the pre-E5 algorithm, extracted
/// verbatim (see the module docs for the defects the witnesses
/// pin).
pub fn resolve(crate_root: &Path, env: EnvFn<'_>, git: GitFn<'_>) -> BuildProvenance {
    let _ = env; // the pre-E5 stamp ignored the environment entirely
    let commit = git(&["rev-parse", "HEAD"], crate_root)
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| UNKNOWN_COMMIT.to_string());
    // THE CONFLATION (E5): a failed invocation and an empty output
    // both land here as "not dirty" — unavailable reads as clean.
    let dirty = git(&["status", "--porcelain"], crate_root)
        .is_some_and(|status| !status.is_empty());
    let legacy = crate_root.join(LEGACY_WATCH_RELATIVE);
    let watch_paths = if legacy.exists() {
        vec![legacy]
    } else {
        Vec::new()
    };
    let source = if commit == UNKNOWN_COMMIT {
        ProvenanceSource::Unavailable
    } else {
        ProvenanceSource::Git
    };
    BuildProvenance {
        commit,
        tree: if dirty {
            TreeStatus::Dirty
        } else {
            TreeStatus::Clean
        },
        source,
        watch_paths,
    }
}

/// The `cargo:` directives `build.rs` prints for one resolution —
/// exactly the pre-E5 set: the single legacy watch path, and only
/// when it exists (in this repository's layout it never does, so
/// cargo falls back to the package-wide default and a branch-tip
/// advance that touches no crate file never re-stamps).
pub fn cargo_directives(provenance: &BuildProvenance) -> Vec<String> {
    provenance
        .watch_paths
        .iter()
        .map(|path| format!("cargo:rerun-if-changed={}", path.display()))
        .collect()
}

/// The `cargo:rustc-env` stamps `build.rs` prints — exactly the
/// pre-E5 pair (`S7_GIT_DIRTY` is the boolean `true`/`false`, with
/// no third state for an unavailable status).
pub fn rustc_env_exports(provenance: &BuildProvenance) -> Vec<(String, String)> {
    vec![
        ("S7_GIT_COMMIT".to_string(), provenance.commit.clone()),
        (
            "S7_GIT_DIRTY".to_string(),
            if provenance.tree == TreeStatus::Dirty {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
    ]
}
