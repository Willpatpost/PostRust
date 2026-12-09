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
//!    **FA-03 (2026-12-08): the watch set follows the inputs
//!    actually used.** The stamped artifact is built from the
//!    package AND its contributing path dependencies — the
//!    path-dependency closure over the workspace — plus the
//!    workspace's own `Cargo.toml` (inherited fields, feature
//!    unification) and `Cargo.lock` (the registry resolution). An
//!    unstaged edit in any of those changes the binary while HEAD,
//!    the refs and the package's own files stay byte-identical, so
//!    without watching them the stamp keeps reading the pre-edit
//!    (clean) status — the reproduced defect. The root package's
//!    OPTIONAL path dependencies are watched only when an enabling
//!    feature is active in this build (`CARGO_FEATURE_*`), so the
//!    headless composition does not re-stamp on renderer/shell
//!    edits; a manifest the scanner cannot classify watches its
//!    PARENT directory instead (a bounded over-watch — never the
//!    silent under-watch that is the defect). The stamp's
//!    clean/dirty word therefore describes the build's INPUT SET,
//!    not every tracked file in the repository: an edit outside the
//!    inputs (docs, scripts) deliberately does not force a re-stamp
//!    — the rebuild-scope tradeoff, measured in the FA-03 evidence.
//!    The trichotomy itself is unchanged: clean, dirty and
//!    unverifiable trees stay distinguishable.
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
    let watch_paths = local_watch_paths(crate_root, env, git);
    BuildProvenance {
        commit,
        tree,
        source,
        watch_paths,
    }
}

// --------------------------------------------------------------------------
// FA-03: the contributing-input watch set. The stamped artifact is
// built from the package plus its path-dependency closure and the
// workspace's manifest/lock; the scanner below reads those
// declarations from the manifests themselves (the house
// dependency-free pillar — no toml crate), with a conservative
// failure mode: anything it cannot classify watches the manifest's
// PARENT directory, degrading to a bounded over-watch, never the
// silent under-watch that is the reproduced defect.
// --------------------------------------------------------------------------

/// One dependency-section path entry parsed from a manifest.
struct ParsedDep {
    name: String,
    path: String,
    optional: bool,
}

/// One `[features]` entry: the feature's name and activation list.
struct ParsedFeature {
    name: String,
    activates: Vec<String>,
}

/// What a manifest's dependency and feature declarations resolved
/// to. `coarse` is set by any line in those sections the scanner
/// could not classify — the caller must then watch the manifest's
/// parent directory (the sibling superset) rather than trust a
/// possibly-incomplete parse.
struct ManifestDeps {
    deps: Vec<ParsedDep>,
    features: Vec<ParsedFeature>,
    /// Dep names taken through `{ workspace = true }` inheritance —
    /// their paths are declared in the ROOT workspace's
    /// `[workspace.dependencies]`, which the caller must resolve (or
    /// fall back to coarse when it cannot; see
    /// `contributing_package_roots`).
    workspace_inherited: Vec<String>,
    coarse: bool,
}

/// The manifest sections whose packages feed the artifacts this
/// stamp describes: `[dependencies]` (every build shape),
/// `[dev-dependencies]` (the test binaries embed the same `env!()`
/// stamps), `[build-dependencies]` (they compile the build script
/// that emits the stamp), and the target-gated `dependencies`
/// variants. Headers of the `[dependencies.name]` subtable form are
/// accepted too.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ManifestSection {
    /// A whole dependency section; `sub_entry` marks the
    /// `[dependencies.<name>]` subtable form, whose lines are the
    /// entry's own keys (`path = "..."`) rather than `name = ...`.
    Deps {
        sub_entry: bool,
    },
    Features,
    Other,
}

/// The dependency-section header forms (plain, subtable, and
/// target-gated), or None when the header is something else.
fn dep_section(header: &str) -> Option<ManifestSection> {
    for prefix in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if header == prefix {
            return Some(ManifestSection::Deps { sub_entry: false });
        }
        if header.starts_with(&format!("{prefix}.")) {
            return Some(ManifestSection::Deps { sub_entry: true });
        }
        if header.starts_with("target.") && header.contains(&format!(".{prefix}")) {
            return Some(ManifestSection::Deps { sub_entry: false });
        }
    }
    None
}

/// The value of `key = "value"` inside `text` (double-quoted form).
fn quoted_value(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key} = \"");
    let start = text.find(&prefix)?;
    let rest = &text[start + prefix.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// The subtable keys that legitimately appear inside a
/// `[dependencies.name]` entry but carry no watch-relevant fact
/// (the entry's own key-value lines).
fn known_entry_key(line: &str) -> bool {
    [
        "version",
        "registry",
        "default-features",
        "features",
        "workspace",
        "git",
        "branch",
        "tag",
        "package",
        "public",
        "artifact",
        "lib",
        "optional",
        "path",
    ]
    .iter()
    .any(|known| line.starts_with(&format!("{known} =")))
        || line == "optional = true"
        || line == "optional = false"
        || line == "workspace = true"
}

/// Parses a manifest. Deliberately minimal (a line scanner over the
/// forms the tree's manifests use), and honest about its limits: an
/// unclassifiable line in a dependency or features section sets
/// `coarse` instead of being silently skipped.
fn parse_manifest(text: &str) -> ManifestDeps {
    let mut deps = Vec::new();
    let mut features = Vec::new();
    let mut workspace_inherited = Vec::new();
    let mut coarse = false;
    let mut section = ManifestSection::Other;
    let mut sub_name = String::new();
    let mut sub_path: Option<String> = None;
    let mut sub_optional = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            // Flush any pending `[dependencies.<name>]` entry.
            if let Some(path) = sub_path.take()
                && !sub_name.is_empty()
            {
                deps.push(ParsedDep {
                    name: sub_name.clone(),
                    path,
                    optional: sub_optional,
                });
            }
            sub_optional = false;
            let header = &line[1..line.len() - 1];
            section = if header == "features" {
                ManifestSection::Features
            } else if let Some(found) = dep_section(header) {
                if let ManifestSection::Deps { sub_entry: true } = found {
                    sub_name = header.rsplit('.').next().unwrap_or_default().to_string();
                }
                found
            } else {
                ManifestSection::Other
            };
            continue;
        }
        match section {
            ManifestSection::Deps { sub_entry: true } => {
                if let Some(path) = quoted_value(line, "path") {
                    sub_path = Some(path);
                } else if line == "optional = true" {
                    sub_optional = true;
                } else if line == "workspace = true" {
                    // A workspace-inherited dep in subtable form: the
                    // path (if any) lives in the root workspace's
                    // [workspace.dependencies], not here — recorded for
                    // the caller to resolve (see
                    // contributing_package_roots); unresolvable ones
                    // fall back to coarse there.
                    workspace_inherited.push(sub_name.clone());
                } else if !known_entry_key(line) {
                    coarse = true;
                }
            }
            ManifestSection::Deps { sub_entry: false } => {
                let Some((name, value)) = line.split_once('=') else {
                    coarse = true;
                    continue;
                };
                let (name, value) = (name.trim(), value.trim());
                if value.starts_with('"') {
                    continue; // `name = "version"` — a registry dep, no path
                }
                let Some(table) = value.strip_prefix('{') else {
                    coarse = true;
                    continue;
                };
                let Some((body, _tail)) = table.rsplit_once('}') else {
                    coarse = true; // an unterminated inline table
                    continue;
                };
                if let Some(path) = quoted_value(body, "path") {
                    deps.push(ParsedDep {
                        name: name.to_string(),
                        path,
                        optional: body.contains("optional = true"),
                    });
                } else if body.contains("workspace = true") {
                    // A workspace-inherited dep (`{ workspace = true }`):
                    // the path (if any) is declared in the ROOT
                    // workspace's [workspace.dependencies], not in this
                    // manifest — recorded for the caller to resolve (see
                    // contributing_package_roots); unresolvable ones fall
                    // back to coarse there.
                    workspace_inherited.push(name.to_string());
                }
                // An inline table without a `path` and without
                // `workspace = true` is a registry dep (`{ version = "..." }`)
                // — not a contributing package.
            }
            ManifestSection::Features => {
                let Some((name, value)) = line.split_once('=') else {
                    coarse = true;
                    continue;
                };
                let (name, value) = (name.trim(), value.trim());
                let Some(list) = value.strip_prefix('[') else {
                    coarse = true;
                    continue;
                };
                let mut activates = Vec::new();
                let mut rest = list;
                while let Some(start) = rest.find('"') {
                    let after = &rest[start + 1..];
                    let Some(end) = after.find('"') else {
                        break;
                    };
                    activates.push(after[..end].to_string());
                    rest = &after[end + 1..];
                }
                if !value.ends_with(']') {
                    coarse = true; // an unterminated activation list
                }
                features.push(ParsedFeature {
                    name: name.to_string(),
                    activates,
                });
            }
            ManifestSection::Other => {}
        }
    }
    if let Some(path) = sub_path
        && !sub_name.is_empty()
    {
        deps.push(ParsedDep {
            name: sub_name,
            path,
            optional: sub_optional,
        });
    }
    ManifestDeps {
        deps,
        features,
        workspace_inherited,
        coarse,
    }
}

/// The path declarations in a manifest's `[workspace.dependencies]`
/// section: (dep name, path) pairs for the entries that declare a
/// path, in BOTH forms — the inline table
/// (`name = { path = "..." }`) and the `[workspace.dependencies.name]`
/// subtable (`path = "..."` under the header). The paths are relative
/// to the manifest's directory (the workspace root). Entries without
/// a `path` are registry deps — no source path to watch (the lock
/// covers their version).
fn workspace_dependency_paths(text: &str) -> Vec<(String, String)> {
    let mut result = Vec::new();
    let mut in_section = false;
    let mut sub_name = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            let header = &line[1..line.len() - 1];
            in_section =
                header == "workspace.dependencies" || header.starts_with("workspace.dependencies.");
            sub_name = header
                .strip_prefix("workspace.dependencies.")
                .unwrap_or_default()
                .to_string();
            continue;
        }
        if !in_section || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !sub_name.is_empty() {
            // The subtable form: only the `path` key carries a
            // watch-relevant fact; the entry's other keys (version,
            // features, ...) are not source paths.
            if let Some(path) = quoted_value(line, "path") {
                result.push((sub_name.clone(), path));
            }
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let Some(table) = value.trim().strip_prefix('{') else {
            continue;
        };
        let Some((body, _tail)) = table.rsplit_once('}') else {
            continue;
        };
        if let Some(path) = quoted_value(body, "path") {
            result.push((name.trim().to_string(), path));
        }
    }
    result
}

/// Whether `feature` is enabled in the build being stamped: cargo
/// exposes every enabled feature of the package under construction
/// as `CARGO_FEATURE_<NAME>` (upper-case, `-` to `_`).
fn feature_enabled(env: EnvFn<'_>, feature: &str) -> bool {
    let var = format!("CARGO_FEATURE_{}", feature.to_uppercase().replace('-', "_"));
    env(&var).is_some()
}

/// Whether a parsed dependency is an input of this build. Non-
/// optional deps always are. Optional ones activate through a
/// feature whose list names the dependency (`dep:<name>` — the
/// modern form — or the bare legacy form); only the ROOT package's
/// enabled features are observable through the environment, so
/// deeper packages' optional deps are watched unconditionally once
/// the package is included (over-watch is a bounded re-stamp;
/// under-watch is the defect).
fn dep_is_input(parsed: &ManifestDeps, dep: &ParsedDep, root: bool, env: EnvFn<'_>) -> bool {
    if !dep.optional || !root {
        return true;
    }
    parsed.features.iter().any(|feature| {
        feature
            .activates
            .iter()
            .any(|token| token == &dep.name || token == &format!("dep:{}", dep.name))
            && feature_enabled(env, &feature.name)
    })
}

/// The package roots of the path-dependency closure rooted at
/// `crate_root` — the crates whose compiled bytes flow into the
/// artifacts this stamp describes (FA-03). A manifest the scanner
/// cannot classify watches its parent directory (the sibling
/// superset) instead of trusting a partial parse.
fn contributing_package_roots(crate_root: &Path, env: EnvFn<'_>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut visited = vec![crate_root.to_path_buf()];
    let mut queue = vec![(crate_root.to_path_buf(), true)];
    while let Some((package, is_root)) = queue.pop() {
        let Ok(text) = std::fs::read_to_string(package.join("Cargo.toml")) else {
            continue; // no manifest: nothing further follows
        };
        let parsed = parse_manifest(&text);
        if parsed.coarse {
            if let Some(parent) = normalize(&package).parent() {
                let parent = parent.to_path_buf();
                if !visited.contains(&parent) {
                    visited.push(parent.clone());
                    roots.push(parent);
                }
            }
            continue;
        }
        // FA-03 (Ergo re-review): resolve `{ workspace = true }`
        // inheritance through the ROOT workspace's
        // [workspace.dependencies] — the declared path can lie OUTSIDE
        // the package tree (vendor/, or beyond the repository), where
        // the coarse package-parent watch would NOT cover it and an
        // edit would leave the cached build stamped stale. Unresolvable
        // inheritance (no workspace root, the name not declared, or a
        // registry-only declaration with no source path) falls back to
        // the coarse parent watch — over-watch, never the silent
        // under-watch that is the defect.
        let mut resolved_workspace: Vec<PathBuf> = Vec::new();
        if !parsed.workspace_inherited.is_empty() {
            let ws_root = workspace_root(&package);
            let declarations = ws_root
                .as_ref()
                .and_then(|root| std::fs::read_to_string(root.join("Cargo.toml")).ok())
                .map(|root_text| workspace_dependency_paths(&root_text))
                .unwrap_or_default();
            for name in &parsed.workspace_inherited {
                let resolved = ws_root.as_ref().and_then(|root| {
                    declarations
                        .iter()
                        .find(|(dep, _)| dep == name)
                        .map(|(_, rel_path)| normalize(&root.join(rel_path)))
                });
                match resolved {
                    Some(path) => resolved_workspace.push(path),
                    None => {
                        if let Some(parent) = normalize(&package).parent() {
                            let parent = parent.to_path_buf();
                            if !visited.contains(&parent) {
                                visited.push(parent.clone());
                                roots.push(parent);
                            }
                        }
                    }
                }
            }
        }
        for dep in &parsed.deps {
            if !dep_is_input(&parsed, dep, is_root, env) {
                continue;
            }
            let root = normalize(&package.join(&dep.path));
            if visited.contains(&root) {
                continue;
            }
            visited.push(root.clone());
            roots.push(root.clone());
            queue.push((root, false));
        }
        for resolved in resolved_workspace {
            if visited.contains(&resolved) {
                continue;
            }
            visited.push(resolved.clone());
            roots.push(resolved.clone());
            queue.push((resolved, false));
        }
    }
    roots
}

/// The workspace root above `crate_root`: the nearest ancestor whose
/// Cargo.toml declares a `[workspace]` table. Its Cargo.toml
/// (inherited package fields, lints) and Cargo.lock (the registry
/// resolution) are build inputs — an edit to either changes the
/// artifact while HEAD stays byte-identical.
fn workspace_root(crate_root: &Path) -> Option<PathBuf> {
    let mut dir = normalize(crate_root).parent()?.to_path_buf();
    loop {
        if let Ok(text) = std::fs::read_to_string(dir.join("Cargo.toml"))
            && text.lines().any(|line| line.trim() == "[workspace]")
        {
            return Some(dir);
        }
        dir = dir.parent()?.to_path_buf();
    }
}

/// Absolute and canonical where the path exists, so the directives
/// name one path per package.
fn normalize(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The cargo watch set for the git-resolved path. The package's own
/// files come first (an edit flips the tree status, so a rebuild
/// from newly-dirty sources must re-stamp); then the FA-03
/// contributing set — the path-dependency closure and the workspace
/// manifest/lock — and the repository state resolved THROUGH the
/// `.git` entry (in a linked worktree that is a gitdir FILE, so only
/// `rev-parse` can find the real git dir).
fn local_watch_paths(crate_root: &Path, env: EnvFn<'_>, git: GitFn<'_>) -> Vec<PathBuf> {
    let mut watch = vec![crate_root.to_path_buf()];
    for dep_root in contributing_package_roots(crate_root, env) {
        if !watch.contains(&dep_root) {
            watch.push(dep_root);
        }
    }
    if let Some(root) = workspace_root(crate_root) {
        for input in [root.join("Cargo.toml"), root.join("Cargo.lock")] {
            if !watch.contains(&input) {
                watch.push(input);
            }
        }
    }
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
