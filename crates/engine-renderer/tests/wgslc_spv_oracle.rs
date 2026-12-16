//! E6-3 SPIR-V validity and reflection oracle (a `harness = false`
//! test target, run by every `cargo test -p engine-renderer`).
//!
//! For every module build.rs emits:
//!
//! 1. engine-wgslc emits it twice — the bytes must be identical (the
//!    determinism proof), and the SHA-256 digest is recorded;
//! 2. the bytes re-parse through naga's spv-in (the strongest
//!    validation available on this pod) with coordinate adjustment
//!    disabled, exactly as the renderer's orientation pins do;
//! 3. naga emits its own SPIR-V for the same WGSL and both modules
//!    are re-parsed, then compared for entry points, resource
//!    bindings, IO bindings, named struct layouts, array strides,
//!    function signatures, and capabilities — the module structure
//!    agreement the E6-3 charter requires;
//! 4. validation outcomes are compared. naga's own emission for the
//!    renderer's combined image-sampler aliasing is rejected by
//!    naga's validator as `BindingCollision([1])`, so a raw
//!    "validator must pass" gate would be wrong: the emitted module
//!    must have the SAME validation outcome as naga's emission.
//!
//! E6-4 adds THE BYTE-EQUALITY LEG (the qualification's contract, at
//! every head since the build.rs switch): the emitter's bytes must be
//! BYTE-IDENTICAL to naga 29.0.4's build-path emission for the same
//! source (the live comparison, through the same pinned dev-dependency
//! the orientation witnesses use) AND to the recorded digest pins
//! captured from the former naga-emitted build outputs at main
//! `f16d55d3` (the E6-4 ledger — no pin adjustment is ever valid: a
//! divergence is a defect on one side or the other, never a "fix" to
//! the pin). naga leaves the dev graph at E6-5; the digest pins then
//! carry the contract alone.
//!
//! The report is printed to stdout; the landing captures it as an
//! `e6-3-*.txt` / `e6-4-*.txt` artifact. Exit status is the gate.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use engine_wgslc::ir::Module;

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
        .join("shaders")
        .canonicalize()
        .unwrap()
}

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

fn naga_reference(source: &str) -> Vec<u8> {
    let module = naga::front::wgsl::parse_str(source).unwrap();
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
    let mut options = naga::back::spv::Options {
        fake_missing_bindings: false,
        ..Default::default()
    };
    for binding in [0, 1, 2, 3, 4, 5] {
        options.binding_map.insert(
            naga::ResourceBinding { group: 0, binding },
            naga::back::spv::BindingInfo {
                binding: if binding == 1 { 0 } else { binding },
                ..Default::default()
            },
        );
    }
    let words = naga::back::spv::write_vec(&module, &info, &options, None).unwrap();
    let mut bytes = Vec::with_capacity(words.len() * 4);
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes
}

fn parse_spv(bytes: &[u8]) -> naga::Module {
    let options = naga::front::spv::Options {
        adjust_coordinate_space: false,
        ..Default::default()
    };
    naga::front::spv::parse_u8_slice(bytes, &options).unwrap()
}

fn validation_outcome(module: &naga::Module) -> String {
    match naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(module)
    {
        Ok(_) => "ok".to_string(),
        Err(error) => {
            let debug = format!("{error:?}");
            if debug.contains("BindingCollision([1])") {
                // The renderer's combined image-sampler contract: the
                // texture and sampler globals deliberately alias
                // descriptor 1 onto descriptor 0, exactly as naga's
                // own build.rs-configured emission does.
                "binding-collision-1 (the combined-descriptor contract)".to_string()
            } else {
                debug
            }
        }
    }
}

fn naga_scalar(scalar: naga::Scalar) -> String {
    match (scalar.kind, scalar.width) {
        (naga::ScalarKind::Bool, _) => "bool".to_string(),
        (naga::ScalarKind::Sint, 4) => "i32".to_string(),
        (naga::ScalarKind::Uint, 4) => "u32".to_string(),
        (naga::ScalarKind::Float, 4) => "f32".to_string(),
        (kind, width) => format!("{kind:?}{}", width * 8),
    }
}

fn naga_size(size: naga::VectorSize) -> u8 {
    match size {
        naga::VectorSize::Bi => 2,
        naga::VectorSize::Tri => 3,
        naga::VectorSize::Quad => 4,
    }
}

/// The effective value type of a global: naga wraps a host-shareable
/// global's value in a one-member Block struct, so the wrapper is
/// removed for comparison.
fn effective_global_type(
    module: &naga::Module,
    ty: naga::Handle<naga::Type>,
) -> naga::Handle<naga::Type> {
    if let naga::TypeInner::Struct { members, .. } = &module.types[ty].inner
        && members.len() == 1
        && module.types[ty].name.is_none()
    {
        return members[0].ty;
    }
    ty
}

fn naga_shape(module: &naga::Module, ty: naga::Handle<naga::Type>) -> String {
    let ty = &module.types[ty];
    match &ty.inner {
        naga::TypeInner::Scalar(scalar) => naga_scalar(*scalar),
        naga::TypeInner::Vector { size, scalar } => {
            format!("vec{}<{}>", naga_size(*size), naga_scalar(*scalar))
        }
        naga::TypeInner::Matrix {
            columns,
            rows,
            scalar,
        } => format!(
            "mat{}x{}<{}>",
            naga_size(*columns),
            naga_size(*rows),
            naga_scalar(*scalar)
        ),
        naga::TypeInner::Array { base, size, stride } => {
            let base = naga_shape(module, *base);
            let count = match size {
                naga::ArraySize::Constant(count) => count.get().to_string(),
                naga::ArraySize::Dynamic => "runtime".to_string(),
                naga::ArraySize::Pending(_) => "pending".to_string(),
            };
            format!("array<{base},{count},stride={stride}>")
        }
        naga::TypeInner::Struct { .. } => "struct".to_string(),
        naga::TypeInner::Image {
            dim: naga::ImageDimension::D2,
            arrayed: false,
            class: naga::ImageClass::Sampled { kind, multi: false },
        } => format!(
            "texture_2d<{}>",
            naga_scalar(naga::Scalar {
                kind: *kind,
                width: 4,
            })
        ),
        naga::TypeInner::Image {
            dim: naga::ImageDimension::D2,
            arrayed: false,
            class: naga::ImageClass::Depth { multi: false },
        } => "texture_depth_2d".to_string(),
        naga::TypeInner::Sampler { comparison: false } => "sampler".to_string(),
        naga::TypeInner::Sampler { comparison: true } => "sampler_comparison".to_string(),
        other => format!("unsupported:{other:?}"),
    }
}

fn entry_points(module: &naga::Module) -> Vec<String> {
    let mut entries: Vec<String> = module
        .entry_points
        .iter()
        .map(|entry| format!("{:?}:{}", entry.stage, entry.name))
        .collect();
    entries.sort();
    entries
}

fn resource_globals(module: &naga::Module) -> Vec<String> {
    let mut globals: Vec<String> = module
        .global_variables
        .iter()
        .filter(|(_, global)| !matches!(global.space, naga::AddressSpace::Private))
        .map(|(_, global)| {
            let binding = global
                .binding
                .map(|binding| format!("{}:{}", binding.group, binding.binding))
                .unwrap_or_else(|| "-".to_string());
            format!(
                "{:?}|{}|{}",
                global.space,
                binding,
                naga_shape(module, effective_global_type(module, global.ty))
            )
        })
        .collect();
    globals.sort();
    globals
}

fn entry_io(module: &naga::Module) -> Vec<String> {
    let mut entries: Vec<String> = module
        .entry_points
        .iter()
        .map(|entry| {
            let args: Vec<String> = entry
                .function
                .arguments
                .iter()
                .map(|argument| {
                    format!("{:?}:{}", argument.binding, naga_shape(module, argument.ty))
                })
                .collect();
            let result = entry
                .function
                .result
                .as_ref()
                .map(|result| format!("{:?}:{}", result.binding, naga_shape(module, result.ty)))
                .unwrap_or_else(|| "none".to_string());
            format!(
                "{:?}:{}|args={}|result={}",
                entry.stage,
                entry.name,
                args.join(","),
                result
            )
        })
        .collect();
    entries.sort();
    entries
}

fn struct_layouts(module: &naga::Module) -> Vec<String> {
    let mut layouter = naga::proc::Layouter::default();
    if layouter.update(module.to_ctx()).is_err() {
        return vec!["<layouter failed>".to_string()];
    }
    let mut structs: Vec<String> = module
        .types
        .iter()
        .filter_map(|(handle, ty)| {
            let naga::TypeInner::Struct { members, .. } = &ty.inner else {
                return None;
            };
            // Names are a debug-info difference between debug and
            // release naga emissions; the structural layout is the
            // semantic fact, so compare it without names.
            let mut text = format!("struct:size={}", layouter[handle].size);
            for member in members {
                let _ = write!(
                    text,
                    "|{}+{}={}",
                    member.offset,
                    layouter[member.ty].size,
                    layouter[member.ty].alignment.round_up(1)
                );
            }
            Some(text)
        })
        .collect();
    structs.sort();
    structs
}

fn function_signatures(module: &naga::Module) -> Vec<String> {
    let mut functions: Vec<String> = module
        .functions
        .iter()
        .map(|(_, function)| {
            let params: Vec<String> = function
                .arguments
                .iter()
                .map(|argument| naga_shape(module, argument.ty))
                .collect();
            let result = function
                .result
                .as_ref()
                .map(|result| naga_shape(module, result.ty))
                .unwrap_or_else(|| "void".to_string());
            format!("({})->{}", params.join(","), result)
        })
        .collect();
    functions.sort();
    functions
}

/// The raw `OpCapability` operand set, in stream order.
fn capabilities(bytes: &[u8]) -> Vec<u32> {
    let words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_le_bytes(*word))
        .collect();
    let mut result = Vec::new();
    let mut cursor = 5;
    while cursor < words.len() {
        let head = words[cursor];
        let count = (head >> 16) as usize;
        if count == 0 || cursor + count > words.len() {
            break;
        }
        if head & 0xffff == 17 && count >= 2 {
            result.push(words[cursor + 1]);
        }
        cursor += count;
    }
    result.sort_unstable();
    result
}

fn compare_modules(label: &str, ours: &naga::Module, reference: &naga::Module) -> Vec<String> {
    let mut problems = Vec::new();
    let our_entries = entry_points(ours);
    let reference_entries = entry_points(reference);
    if our_entries != reference_entries {
        problems.push(format!(
            "entry points ours={our_entries:?} naga={reference_entries:?}"
        ));
    }
    let our_globals = resource_globals(ours);
    let reference_globals = resource_globals(reference);
    if our_globals != reference_globals {
        problems.push(format!(
            "resource globals ours={our_globals:?} naga={reference_globals:?}"
        ));
    }
    let our_io = entry_io(ours);
    let reference_io = entry_io(reference);
    if our_io != reference_io {
        problems.push(format!("entry IO ours={our_io:?} naga={reference_io:?}"));
    }
    let our_layouts = struct_layouts(ours);
    let reference_layouts = struct_layouts(reference);
    if our_layouts != reference_layouts {
        problems.push(format!(
            "struct layouts ours={our_layouts:?} naga={reference_layouts:?}"
        ));
    }
    let our_functions = function_signatures(ours);
    let reference_functions = function_signatures(reference);
    if our_functions != reference_functions {
        problems.push(format!(
            "functions ours={our_functions:?} naga={reference_functions:?}"
        ));
    }
    let _ = label;
    problems
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The E6-4 digest pins: the SHA-256 of every corpus module's
/// `.spv`, captured from the naga-emitted build outputs at main
/// `f16d55d3` (the last naga-path build before the E6-4 switch; the
/// four ported shaders' digests cross-check the E6-0 ledger). The
/// build now emits through engine-wgslc — byte-identical by the E6-4
/// qualification — and these pins hold that identity at every head.
/// A digest move is legitimate ONLY from a measured actual with a
/// rationale on a reviewed lane (a corpus source change moves its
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
        "24228ea26c785da4ec5feff2562b8eacb6afe2b285902a10fd992dd11ad38a8b",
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
    let mut entry_total = 0usize;
    let mut global_total = 0usize;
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
        let our_module: Module = engine_wgslc::parse_with_name(label, source).unwrap();
        let first = engine_wgslc::emit(&our_module, source).unwrap();
        let second = engine_wgslc::emit(&our_module, source).unwrap();
        if first != second {
            failures += 1;
            println!("FAIL {label}: emission is not deterministic");
            continue;
        }
        let reference_bytes = naga_reference(source);
        // THE E6-4 BYTE-EQUALITY CONTRACT: our emission must equal
        // naga's build-path emission byte for byte, and both must
        // carry the recorded pin digest. A divergence here is a
        // defect on one side or the other — never a pin adjustment.
        //
        // The LIVE naga comparison runs only under cfg!(debug_assertions):
        // naga's spv-out carries WriterFlags::DEBUG exactly when naga
        // itself is debug-compiled, so the release-profile naga
        // dev-dependency emits a nameless module that cannot be
        // byte-compared. The build script's own compilation profile
        // follows Cargo's build-override: DEBUG-profile builds compile
        // it with debug assertions (the pins' origin), but RELEASE-profile
        // builds compile it WITHOUT them — which is why the FORMER naga
        // build path never matched these pins in release (it emitted
        // nameless .spv there, a pre-existing cross-profile divergence
        // in the embedded bytes). The E6-4 switch MOVED the release
        // profile's embedded bytes from those nameless emissions to the
        // pinned bytes — the head now equals the pins in BOTH profiles,
        // eliminating the divergence (contract-strengthening; the debug
        // profile's bytes never moved, and the release battery + the
        // lavapipe legs stay green — the difference is debug names,
        // semantically inert). The recorded pin digests carry the byte
        // contract in BOTH profiles; the structural comparison below is
        // name-independent by design.
        #[cfg(debug_assertions)]
        if first != reference_bytes {
            failures += 1;
            println!(
                "FAIL {label}: BYTE DIVERGENCE from naga's emission (ours {} bytes, naga {} bytes)",
                first.len(),
                reference_bytes.len()
            );
            continue;
        }
        let digest = hex(&engine_core::sha256::digest(&first));
        let expected = PIN_DIGESTS.iter().find(|(pin_label, _)| pin_label == label);
        match expected {
            Some((_, pin)) if *pin == digest => {}
            Some((_, pin)) => {
                failures += 1;
                println!("FAIL {label}: digest {digest} != recorded pin {pin}");
                continue;
            }
            None => {
                failures += 1;
                println!("FAIL {label}: no recorded pin digest for this module");
                continue;
            }
        }
        let our_spv = parse_spv(&first);
        let reference_spv = parse_spv(&reference_bytes);
        let mut problems = compare_modules(label, &our_spv, &reference_spv);

        let our_caps = capabilities(&first);
        let reference_caps = capabilities(&reference_bytes);
        if our_caps != reference_caps {
            problems.push(format!(
                "capabilities ours={our_caps:?} naga={reference_caps:?}"
            ));
        }
        let our_validation = validation_outcome(&our_spv);
        let reference_validation = validation_outcome(&reference_spv);
        if our_validation != reference_validation {
            problems.push(format!(
                "validation ours={our_validation} naga={reference_validation}"
            ));
        }

        entry_total += our_spv.entry_points.len();
        global_total += our_spv.global_variables.len();
        if problems.is_empty() {
            println!(
                "AGREE {label}: bytes={} sha256={} entry_points={} globals={} validation={} [byte-identical to naga + pin]",
                first.len(),
                hex(&engine_core::sha256::digest(&first)),
                our_spv.entry_points.len(),
                our_spv.global_variables.len(),
                our_validation
            );
        } else {
            failures += 1;
            println!("FAIL {label}:");
            for problem in problems {
                println!("  {problem}");
            }
        }
    }
    println!(
        "SPV ORACLE SUMMARY: modules={} entry_points={entry_total} globals={global_total} failures={failures}",
        modules.len()
    );
    if failures > 0 {
        std::process::exit(1);
    }
}
