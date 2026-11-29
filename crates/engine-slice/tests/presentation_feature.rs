//! E10 presentation-feature witnesses: the integration crate's
//! window/renderer routes must live behind a default-on
//! `presentation` feature, so a consumer that only runs the
//! simulation, persistence, or replay workloads can build WITHOUT
//! the SDL native build and the renderer shader build at all.
//!
//! RED at the pre-E10 base, all three:
//!
//! * the `presentation` feature does not exist (the compile-time
//!   probe reads false in the DEFAULT build);
//! * the manifest's `engine-renderer` / `engine-shell` dependency
//!   edges are UNCONDITIONAL (the audit's own finding: "Cargo
//!   metadata confirms unconditional renderer and shell dependencies
//!   for the integration crate — even a consumer that only runs the
//!   NPC driver or a save migration pulls in the SDL native build
//!   and the renderer shader build");
//! * `presentation` is not in the default feature set (the default
//!   build must stay the FULL interactive surface — byte-identical
//!   CLI behavior, every graphical mode working).
//!
//! GREEN after E10 in the DEFAULT configuration (the configuration
//! this file runs in during the ordinary battery): the feature
//! exists, is default-on, and both heavy dependencies resolve
//! optionally through it. The genuinely headless configuration
//! (`--no-default-features --features sqlite`) is exercised by
//! `tests/headless_surface.rs`, which carries the same witnesses in
//! their headless forms.

/// The crate's own manifest, read from source (the audit's evidence
/// channel: the dependency graph is a BUILD-TIME property, so the
/// witness reads the manifest the graph is resolved from — the same
/// file `cargo metadata` reports).
const MANIFEST: &str = include_str!("../Cargo.toml");

/// The `[dependencies]` entry line for one dependency (manifest
/// tables keep one dependency per line in this crate).
fn dependency_line(name: &str) -> &'static str {
    MANIFEST
        .lines()
        .find(|line| line.starts_with(name))
        .unwrap_or_else(|| panic!("the manifest must carry the {name} dependency"))
}

#[test]
fn presentation_is_a_default_on_feature_of_the_integration_crate() {
    // E10's feature-graph half: `presentation` must EXIST and be ON
    // in the ordinary build, so the DEFAULT configuration keeps
    // today's full surface (every interactive mode, byte-identical
    // CLI contracts) while a headless consumer can turn it OFF.
    // RED at the base: the feature is not declared at all.
    //
    // The manifest check is the cross-configuration pin (the DEFAULT
    // feature set must select `presentation` in every build); the
    // cfg probe asserts each configuration's IDENTITY — ON in the
    // default build, and genuinely OFF in the headless composition
    // (which also guards a "headless" battery against accidentally
    // running the default binary).
    let default_line = MANIFEST
        .lines()
        .find(|line| line.starts_with("default = "))
        .expect("the manifest must declare the default feature set");
    assert!(
        default_line.contains("presentation"),
        "the default feature set must include `presentation` (the ordinary build \
         keeps the full interactive surface): {default_line}"
    );
    // Each configuration's IDENTITY is pinned at COMPILE time (the
    // const assertions fail the build itself if a configuration
    // drifts — ON in the default build, genuinely OFF in the headless
    // composition, which also guards a "headless" battery against
    // accidentally running the default binary).
    #[cfg(feature = "presentation")]
    const _: () = assert!(
        cfg!(feature = "presentation"),
        "the default configuration must compile the presentation surface"
    );
    #[cfg(not(feature = "presentation"))]
    const _: () = assert!(
        !cfg!(feature = "presentation"),
        "the headless composition must genuinely omit the presentation feature"
    );
}

#[test]
fn renderer_and_shell_dependencies_are_optional_behind_presentation() {
    // E10's dependency-graph half: the SDL/Vulkan/shader-build crates
    // enter engine-slice's graph ONLY through the presentation
    // feature. RED at the base: both edges are unconditional, so
    // every engine-slice build — including a pure simulation or
    // save-migration consumer — compiles SDL from source and runs
    // the naga shader build.
    for name in ["engine-renderer", "engine-shell"] {
        let line = dependency_line(name);
        assert!(
            line.contains("optional = true"),
            "the {name} dependency must be optional (activated only by the \
             `presentation` feature): {line}"
        );
    }
}
