//! The corpus acceptance test: every file in the renderer's 43-file
//! WGSL corpus is exercised through the 20 modules build.rs emits.
//! The `// @core:` composition is reproduced byte-for-byte from
//! build.rs's splice; the frontend sees only composed text.

use std::fs;
use std::path::{Path, PathBuf};

const DIRECT: &[&str] = &[
    "scene.vert.wgsl",
    "scene.frag.wgsl",
    "overlay.vert.wgsl",
    "overlay.frag.wgsl",
    "overlay_atlas.wgsl",
    "particle.wgsl",
    "sky.wgsl",
    "bloom.wgsl",
    "ground_reflect.wgsl",
];

const VARIANTS: &[&str] = &[
    "lit_scene.wgsl",
    "instanced_proxy.wgsl",
    "shadow_depth.wgsl",
    "lit_scene_shadowed.wgsl",
    "post.wgsl",
    "post_srgb.wgsl",
    "instanced_proxy_skinned.wgsl",
    "instanced_proxy_skinned_shadowed.wgsl",
    "instanced_proxy_shadowed.wgsl",
    "shadow_depth_skinned.wgsl",
    "shadow_depth_instanced.wgsl",
];

fn shader_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-renderer/shaders")
        .canonicalize()
        .unwrap()
}

/// build.rs's `compose`, transcribed exactly: line-oriented, byte-level,
/// `\r` stripped only for anchor recognition, core bytes inserted
/// verbatim.
fn compose(variant: &str) -> (String, Vec<PathBuf>) {
    let dir = shader_dir();
    let shell_path = dir.join("variants").join(variant);
    let shell = fs::read(&shell_path).unwrap();
    let mut deps = vec![shell_path];
    let mut source = Vec::with_capacity(shell.len() * 2);
    for line in shell.split_inclusive(|byte| *byte == b'\n') {
        let body = line.strip_suffix(&b"\n"[..]).unwrap_or(line);
        let body = body.strip_suffix(&b"\r"[..]).unwrap_or(body);
        if let Some(name) = body.strip_prefix(b"// @core:") {
            let name = std::str::from_utf8(name).unwrap().trim();
            let core_path = dir.join("core").join(format!("{name}.wgsl"));
            let core = fs::read(&core_path).unwrap();
            deps.push(core_path);
            source.extend_from_slice(&core);
        } else {
            source.extend_from_slice(line);
        }
    }
    (String::from_utf8(source).unwrap(), deps)
}

fn all_wgsl_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all_wgsl_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "wgsl") {
            out.push(path);
        }
    }
}

#[test]
fn every_corpus_module_parses_and_typechecks() {
    let dir = shader_dir();
    let mut failures = Vec::new();
    let mut modules = 0usize;
    let mut entry_points = 0usize;
    let mut exercised = Vec::new();
    for file in DIRECT {
        let path = dir.join(file);
        exercised.push(path.clone());
        let source = fs::read_to_string(&path).unwrap();
        match engine_wgslc::parse_with_name(file, &source) {
            Ok(module) => {
                modules += 1;
                entry_points += module.entry_points.len();
            }
            Err(error) => failures.push(error.to_string()),
        }
    }
    for variant in VARIANTS {
        let (source, mut deps) = compose(variant);
        exercised.append(&mut deps);
        match engine_wgslc::parse_with_name(&format!("variants/{variant}"), &source) {
            Ok(module) => {
                modules += 1;
                entry_points += module.entry_points.len();
            }
            Err(error) => failures.push(error.to_string()),
        }
    }
    if !failures.is_empty() {
        panic!(
            "{} corpus module(s) refused:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
    assert_eq!(modules, 20, "build.rs emits 20 modules");
    assert_eq!(entry_points, 38, "the composed corpus has 38 entry points");

    // Every one of the 43 authored files was consumed: 9 direct, 11
    // variant shells, and the 23 core fragments through the splice.
    let mut all = Vec::new();
    all_wgsl_files(&dir, &mut all);
    all.sort();
    exercised.sort();
    exercised.dedup();
    assert_eq!(all.len(), 43, "the corpus is frozen at 43 files");
    assert_eq!(exercised, all, "every corpus file must be exercised");
}

#[test]
fn corpus_parse_is_deterministic() {
    let (source, _) = compose("lit_scene_shadowed.wgsl");
    let first = engine_wgslc::parse(&source).unwrap();
    let second = engine_wgslc::parse(&source).unwrap();
    assert_eq!(first, second);
}
