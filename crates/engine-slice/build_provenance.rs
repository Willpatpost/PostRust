//! Build-time provenance for the S6-C3 soak runner — the exact
//! revision and tree status the binary was BUILT FROM — extracted
//! from `build.rs` (E5) so the stamping logic is exercised by
//! `tests/build_provenance.rs` over real temporary repositories
//! instead of only through full cargo rebuilds.
//!
//! Two derivation paths, in precedence order:
//!
//! 1. **Archival runs** — the build job supplies the exact revision
//!    and tree status through [`ENV_EXPLICIT_REVISION`] /
//!    [`ENV_EXPLICIT_TREE_STATUS`], stamped VERBATIM (never
//!    re-derived from the local checkout). Both are registered
//!    with cargo's environment change tracking, so a new revision
//!    forces a rebuild of everything downstream of the stamp.
//!
//! 2. **Local work** — git resolves the commit (`rev-parse HEAD`)
//!    and the tree status (`status --porcelain`) with the honest
//!    TRICHOTOMY: clean, dirty, or UNKNOWN (a failed invocation is
//!    unavailable, never silently clean). The cargo watch set is
//!    resolved through git itself — including LINKED WORKTREES,
//!    where `.git` is a file pointing into the main repository:
//!    `rev-parse --absolute-git-dir` lands in the per-worktree git
//!    dir, and the symbolic HEAD's ref file (where a branch-tip
//!    advance actually writes) lives in the shared common dir. The
//!    package's own files are watched too, so an edit that flips
//!    the tree status re-stamps a rebuild from newly-dirty sources
//!    (the pre-directive default's package-wide sensitivity, kept
//!    explicit).
//!
//! A Git-free source export resolves nothing: the commit stamps
//! `unknown`, the tree status UNKNOWN, the source UNAVAILABLE —
//! the disclosure the evidence manifest and soak summary carry, so
//! a measurement artifact either identifies its built revision or
//! explicitly discloses that it cannot.
//!
//! The hardware runbooks verify the RUNTIME checkout independently
//! (`git rev-parse HEAD` + `git status --porcelain` before the run)
//! because a cached build can outlive a checkout change; binary
//! provenance (this stamp) and runtime checkout metadata stay
//! separate by design.

use std::path::{Path, PathBuf};

/// The env var an ARCHIVAL build job sets to stamp the exact
/// revision it built from (supplied by the job, never guessed from
/// the local checkout).
pub const ENV_EXPLICIT_REVISION: &str = "S7_BUILD_REVISION";

/// The env var an archival build job sets to stamp the tree status
/// of the revision it built from (`clean`, `dirty` or `unknown`).
pub const ENV_EXPLICIT_TREE_STATUS: &str = "S7_BUILD_TREE_STATUS";

/// The stamped commit when git cannot resolve one (an exported
/// source tree, or a failed invocation) — an explicit `unknown`,
/// never a guess.
pub const UNKNOWN_COMMIT: &str = "unknown";

/// The clean/dirty/unknown trichotomy (E5): an unavailable tree
/// status is UNKNOWN, never silently clean.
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
    /// moves the stamp (an explicit archival revision — the env
    /// vars own the rebuild).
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

/// Resolves the build provenance: the explicit archival override
/// first, then git over the build checkout.
pub fn resolve(crate_root: &Path, env: EnvFn<'_>, git: GitFn<'_>) -> BuildProvenance {
    // (1) Archival runs: the build job's explicit revision and tree
    // status, stamped verbatim. Cargo's environment change
    // tracking (the directives below) makes a new revision force a
    // rebuild; no git state is watched on this path.
    if let Some(revision) = env(ENV_EXPLICIT_REVISION)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        let tree = env(ENV_EXPLICIT_TREE_STATUS)
            .map(|value| TreeStatus::parse(value.trim()))
            .unwrap_or(TreeStatus::Unknown);
        return BuildProvenance {
            commit: revision,
            tree,
            source: ProvenanceSource::ExplicitEnv,
            watch_paths: Vec::new(),
        };
    }
    // (2) Local work: git over the checkout containing the crate.
    let commit = git(&["rev-parse", "HEAD"], crate_root)
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| UNKNOWN_COMMIT.to_string());
    // The trichotomy: a successful empty porcelain is CLEAN, a
    // successful non-empty one is DIRTY, and a FAILED invocation is
    // UNKNOWN — unavailable never reads as clean (the pre-E5
    // conflation the witnesses pin).
    let tree = match git(&["status", "--porcelain"], crate_root) {
        Some(status) if status.is_empty() => TreeStatus::Clean,
        Some(_) => TreeStatus::Dirty,
        None => TreeStatus::Unknown,
    };
    let source = match (commit != UNKNOWN_COMMIT, tree != TreeStatus::Unknown) {
        (true, true) => ProvenanceSource::Git,
        (true, false) | (false, true) => ProvenanceSource::Partial,
        (false, false) => ProvenanceSource::Unavailable,
    };
    let watch_paths = local_watch_paths(crate_root, git);
    BuildProvenance {
        commit,
        tree,
        source,
        watch_paths,
    }
}

/// The cargo watch set for the git-resolved path. The package's
/// own files come first: an edit flips the tree status, so a
/// rebuild from newly-dirty sources must re-stamp. The repository
/// state follows, resolved THROUGH the `.git` entry — in a linked
/// worktree that is a gitdir FILE, so only `rev-parse` can find
/// the real git dir.
fn local_watch_paths(crate_root: &Path, git: GitFn<'_>) -> Vec<PathBuf> {
    let mut watch = vec![crate_root.to_path_buf()];
    let Some(git_dir) = absolute_path(
        git(&["rev-parse", "--absolute-git-dir"], crate_root),
        crate_root,
    ) else {
        // No repository above the crate (a Git-free export): the
        // stamp is static and only the package files can move a
        // re-stamp (which stays honest — unavailable stays
        // unavailable).
        return watch;
    };
    // The per-worktree (or main-repository) HEAD: checked-out
    // branch switches and detached-HEAD commits rewrite this file.
    let head = git_dir.join("HEAD");
    watch.push(head.clone());
    // HEAD is typically a SYMBOLIC ref (`ref: refs/heads/<branch>`),
    // which stays byte-identical while the checked-out branch's tip
    // advances — the cached-build defect. Resolve the ref it names
    // through `--git-path` (which applies the per-worktree/shared
    // mapping: branch refs live in the shared COMMON dir), and also
    // watch packed-refs, where a packed tip is rewritten.
    if let Ok(content) = std::fs::read_to_string(&head)
        && let Some(refname) = content
            .strip_prefix("ref: ")
            .map(str::trim)
            .filter(|refname| !refname.is_empty())
    {
        if let Some(ref_path) = absolute_path(
            git(&["rev-parse", "--git-path", refname], crate_root),
            crate_root,
        ) {
            watch.push(ref_path);
        }
        if let Some(common_dir) = absolute_path(
            git(&["rev-parse", "--git-common-dir"], crate_root),
            crate_root,
        ) {
            watch.push(common_dir.join("packed-refs"));
        }
    }
    watch
}

/// Makes a git-reported path absolute (git may answer relative to
/// the invocation's working directory — the crate root here),
/// canonicalized when it exists so the directives name one path
/// per file.
fn absolute_path(text: Option<String>, base: &Path) -> Option<PathBuf> {
    let text = text.filter(|text| !text.is_empty())?;
    let joined = base.join(text);
    Some(std::fs::canonicalize(&joined).unwrap_or(joined))
}

/// The `cargo:` directives `build.rs` prints for one resolution.
/// The environment change tracking is ALWAYS registered — the
/// documented mechanism by which an archival job's new revision
/// forces a rebuild — followed by one `rerun-if-changed` per
/// watched path (none on the explicit path, where the env vars own
/// the rebuild).
pub fn cargo_directives(provenance: &BuildProvenance) -> Vec<String> {
    let mut directives = vec![
        format!("cargo:rerun-if-env-changed={ENV_EXPLICIT_REVISION}"),
        format!("cargo:rerun-if-env-changed={ENV_EXPLICIT_TREE_STATUS}"),
    ];
    directives.extend(
        provenance
            .watch_paths
            .iter()
            .map(|path| format!("cargo:rerun-if-changed={}", path.display())),
    );
    directives
}

/// The `cargo:rustc-env` stamps `build.rs` prints: the commit, the
/// tree-status TRICHOTOMY (`clean`/`dirty`/`unknown` — the
/// pre-E5 boolean could not represent an unavailable status), and
/// the provenance-source disclosure.
pub fn rustc_env_exports(provenance: &BuildProvenance) -> Vec<(String, String)> {
    vec![
        ("S7_GIT_COMMIT".to_string(), provenance.commit.clone()),
        (
            "S7_GIT_DIRTY".to_string(),
            provenance.tree.as_str().to_string(),
        ),
        (
            "S7_GIT_PROVENANCE".to_string(),
            provenance.source.as_str().to_string(),
        ),
    ]
}
