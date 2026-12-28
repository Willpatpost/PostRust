//! The E6-4/E6-5 byte-equality gate (a `harness = false` test target,
//! run by every `cargo test -p engine-renderer`).
//!
//! For every module build.rs emits, engine-wgslc emits it TWICE — the
//! bytes must be identical (the determinism proof) — and the SHA-256
//! digest must equal the recorded pin. Nineteen unchanged modules use naga-emitted
//! build outputs at main `f16d55d3` (the E6-4 qualification proved the
//! emitter byte-identical to the pinned naga 29.0.4's spv-out for the
//! original corpus). The coverage bloom module and both smooth variants use engine-wgslc pins,
//! measured separately with spirv-val and physical presentation checks.
//!
//! (depelim E-6, phase E6-5) naga is REMOVED from the dependency
//! graph: the oracle's former naga-consuming arms — the live
//! byte-compare against a fresh naga emission (which only matched
//! under debug-compiled naga, where its WriterFlags::DEBUG matched the
//! build script's) and the spv-in structural/validity comparison —
//! RETIRED with it. The recorded digests carry the contract alone:
//! a digest move is legitimate ONLY from a measured actual with a
//! rationale on a reviewed lane (a corpus source change moves its
//! module's pin); it is NEVER a way to make a divergence pass. A
//! failure here is a defect in the emitter (or a stale pin after an
//! un-reviewed corpus change) — the fix is on one side or the other,
//! never a quiet pin adjustment.
//!
//! The report is printed to stdout; the landing captures it as an
//! `e6-4-*.txt` / `e6-5-*.txt` artifact. Exit status is the gate.

use std::fmt::Write as _;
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
    "post_smooth.wgsl",
    "post_smooth_srgb.wgsl",
    "instanced_proxy_skinned.wgsl",
    "instanced_proxy_skinned_shadowed.wgsl",
    "instanced_proxy_shadowed.wgsl",
    "shadow_depth_skinned.wgsl",
    "shadow_depth_instanced.wgsl",
];

fn shader_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("shaders")
        .canonicalize()
        .unwrap()
}

/// The P4 S5 composition splice (design §6.3), identical to build.rs:
/// each `// @core:<name>` anchor line replaced by the verbatim bytes of
/// `shaders/core/<name>.wgsl`.
fn compose(variant: &str) -> String {
    let dir = shader_dir();
    let shell = fs::read(dir.join("variants").join(variant)).unwrap();
    let mut source = Vec::with_capacity(shell.len() * 2);
    for line in shell.split_inclusive(|byte| *byte == b'\n') {
        let body = line.strip_suffix(&b"\n"[..]).unwrap_or(line);
        let body = body.strip_suffix(&b"\r"[..]).unwrap_or(body);
        if let Some(name) = body.strip_prefix(b"// @core:") {
            let name = std::str::from_utf8(name).unwrap().trim();
            source.extend_from_slice(
                &fs::read(dir.join("core").join(format!("{name}.wgsl"))).unwrap(),
            );
        } else {
            source.extend_from_slice(line);
        }
    }
    String::from_utf8(source).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The original E6-4 digest pins: the SHA-256 of each original module's
/// `.spv`, captured from the naga-emitted build outputs at main
/// `f16d55d3` (the last naga-path build before the E6-4 switch; the
/// four ported shaders' digests cross-check the E6-0 ledger). The
/// build has emitted through engine-wgslc since E6-4 — byte-identical
/// by that qualification — and these pins hold the identity at every
/// head. A digest move is legitimate ONLY from a measured actual with
/// a rationale on a reviewed lane (a corpus source change moves its
/// module's pin); it is NEVER a way to make a divergence pass.
const PIN_DIGESTS: &[(&str, &str)] = &[
    (
        "scene.vert.wgsl",
        "085f540a39871a0004483e75bc3e5710ae0d2fb0c072c789540b5025dacf0369",
    ),
    (
        "scene.frag.wgsl",
        "1711642c397abcf2778eb88366938caf60ca0ab68722f5de501d8b700019823f",
    ),
    (
        "overlay.vert.wgsl",
        "5cd8db5945fe24d3f6e63f39e716a0f86bfca9a8c5bcccbfc9751fe7e4ca0788",
    ),
    (
        "overlay.frag.wgsl",
        "d88befbce7b700e001a84942c4f5a46e3f26d162486ff5a1523e60231cb39347",
    ),
    (
        "overlay_atlas.wgsl",
        "f2809b6c10af819edfbc1241f7859558db1628980e4c9fd094a1099f885a54d3",
    ),
    (
        "particle.wgsl",
        "0b7561977e6316c2b999a32e2db6816853284480ab34f9cec0496bf87e3ad887",
    ),
    (
        "sky.wgsl",
        "8a4d23dfb42bb143351569c0cc9e7e3e4edb2f56fe70fa325811028a40330d08",
    ),
    (
        "bloom.wgsl",
        "bc89f33815f19a75ac0bbcf9f7c02c4eb774b56345c952681ce8da27d376f717",
    ),
    (
        "ground_reflect.wgsl",
        "acd0e5df9a7278934fb0b094ee80ff3e413e8d358ff0f3866ac7cf4f832375e5",
    ),
    (
        "variants/lit_scene.wgsl",
        "f239c86e89cf0ebcde2412ea9178294996cca5f65adcddaca2d9e626e0e859f6",
    ),
    (
        "variants/instanced_proxy.wgsl",
        "5687170d1579771cfda79ce89c00e6a601dc5f83dff4f0746f6511d8d29c64aa",
    ),
    (
        "variants/shadow_depth.wgsl",
        "455a9625ef15ceeec02d5cd3ebfa73f8a99ca894b4512f3b7248c77350e097a0",
    ),
    (
        "variants/lit_scene_shadowed.wgsl",
        "124dc6b765ebbc1edcadbbc945b01ea6570f986bfe5ce82d3b1a634c18492778",
    ),
    (
        "variants/post.wgsl",
        "e358c2091316fc5d6dc2c422611811786106b1b178cab74908480e897a194723",
    ),
    (
        "variants/post_srgb.wgsl",
        "b4cc991cd91d6a66b117ab1638832548846f00ce3486010306f22a11538f2ff0",
    ),
    (
        "variants/post_smooth.wgsl",
        "8bbebd9c530eec8668b0691bbfcf7e51041d9e4538bd2c0f490f16787e6b7319",
    ),
    (
        "variants/post_smooth_srgb.wgsl",
        "00af9d066e0dc4b65357aa0c9b5299b4c7e340a612532d82fb47773e6b5c19dd",
    ),
    (
        "variants/instanced_proxy_skinned.wgsl",
        "c227b4a9d42d43ca9138938a9568ee4e7f747bbdeeadddf4e148ecd8a75ee10a",
    ),
    (
        "variants/instanced_proxy_skinned_shadowed.wgsl",
        "f22f5910f5c1f63610197c6e345b17c55269e92719fe432af9c08d235a1e2c45",
    ),
    (
        "variants/instanced_proxy_shadowed.wgsl",
        "cac42a80d9ed3f7b7b6d5e2d95b0f150b7eedfe1e193d56f99e9490afde21703",
    ),
    (
        "variants/shadow_depth_skinned.wgsl",
        "9ccf4af303ed3b6c70bacddf3ff239497df03063223d6979e3b373898ab450e0",
    ),
    (
        "variants/shadow_depth_instanced.wgsl",
        "ca98e1bab380f8b0741853398ae3a8a09212de08bb8482641259583f7270d9e6",
    ),
];

fn main() {
    let mut failures = 0usize;
    let mut modules: Vec<(String, String)> = Vec::new();
    for file in DIRECT {
        modules.push((
            (*file).to_string(),
            fs::read_to_string(shader_dir().join(file)).unwrap(),
        ));
    }
    for variant in VARIANTS {
        modules.push((format!("variants/{variant}"), compose(variant)));
    }

    for (label, source) in &modules {
        let our_module = engine_wgslc::parse_with_name(label, source).unwrap();
        let first = engine_wgslc::emit(&our_module, source).unwrap();
        let second = engine_wgslc::emit(&our_module, source).unwrap();
        if first != second {
            failures += 1;
            println!("FAIL {label}: emission is not deterministic");
            continue;
        }
        let digest = hex(&engine_core::sha256::digest(&first));
        match PIN_DIGESTS.iter().find(|(pin_label, _)| pin_label == label) {
            Some((_, pin)) if *pin == digest => {
                println!("PIN {label}: bytes={} sha256={digest}", first.len());
            }
            Some((_, pin)) => {
                failures += 1;
                println!("FAIL {label}: digest {digest} != recorded pin {pin}");
            }
            None => {
                failures += 1;
                println!("FAIL {label}: no recorded pin digest for this module");
            }
        }
    }
    println!(
        "SPV PIN ORACLE SUMMARY: modules={} failures={failures}",
        modules.len()
    );
    if failures > 0 {
        std::process::exit(1);
    }
}
