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
//! The report is printed to stdout; the landing captures it as an
//! `e6-3-*.txt` artifact. Exit status is the gate.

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
                "AGREE {label}: bytes={} sha256={} entry_points={} globals={} validation={}",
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
