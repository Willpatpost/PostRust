//! E6-1 cross-validation oracle (a `harness = false` test target).
//!
//! Runs on every `cargo test -p engine-renderer` without adding a
//! `test result:` line, so the renderer suite's pinned counts hold.
//! For every module build.rs emits, it checks:
//!
//! 1. where naga parses, engine-wgslc parses (and vice versa);
//! 2. entry points, globals, address spaces, bindings, function
//!    signatures, and named struct shapes agree with naga's IR.
//!
//! The report is printed to stdout; the landing captures it as
//! `e6-1-oracle-report.txt`. Exit status is the gate.

use std::fs;
use std::path::{Path, PathBuf};

use engine_wgslc::ir::{
    AddressSpace as OurAddressSpace, Attribute, Builtin, IoBinding, Module, ScalarType,
    ShaderStage, Type, TypeId,
};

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

fn our_shape(module: &Module, ty: TypeId) -> String {
    match module.ty(ty) {
        Type::Bool => "bool".to_string(),
        Type::I32 => "i32".to_string(),
        Type::U32 => "u32".to_string(),
        Type::F32 => "f32".to_string(),
        Type::Void => "void".to_string(),
        Type::Vector { size, scalar } => {
            format!("vec{}<{}>", size.components(), our_scalar(*scalar))
        }
        Type::Matrix {
            columns,
            rows,
            scalar,
        } => format!(
            "mat{}x{}<{}>",
            columns.components(),
            rows.components(),
            our_scalar(*scalar)
        ),
        Type::Array { element, count } => {
            format!("array<{},{}>", our_shape(module, *element), count)
        }
        Type::RuntimeArray { element } => format!("array<{}>", our_shape(module, *element)),
        Type::Struct(struct_ty) => format!("struct:{}", struct_ty.name),
        Type::Texture2D { sample_type } => {
            format!("texture_2d<{}>", our_scalar(*sample_type))
        }
        Type::TextureDepth2D => "texture_depth_2d".to_string(),
        Type::Sampler => "sampler".to_string(),
        Type::SamplerComparison => "sampler_comparison".to_string(),
    }
}

fn our_scalar(scalar: ScalarType) -> &'static str {
    match scalar {
        ScalarType::Bool => "bool",
        ScalarType::I32 => "i32",
        ScalarType::U32 => "u32",
        ScalarType::F32 => "f32",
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
        naga::TypeInner::Array { base, size, .. } => {
            let base = naga_shape(module, *base);
            match size {
                naga::ArraySize::Constant(count) => format!("array<{base},{}>", count.get()),
                naga::ArraySize::Dynamic => format!("array<{base}>"),
                naga::ArraySize::Pending(_) => format!("array<{base},pending>"),
            }
        }
        naga::TypeInner::Struct { .. } => {
            format!("struct:{}", ty.name.as_deref().unwrap_or("<anonymous>"))
        }
        naga::TypeInner::Image {
            dim: naga::ImageDimension::D2,
            arrayed: false,
            class: naga::ImageClass::Sampled { kind, multi: false },
        } => format!(
            "texture_2d<{}>",
            naga_scalar(naga::Scalar {
                kind: *kind,
                width: 4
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

fn naga_named_type(module: &naga::Module, name: &str) -> Option<naga::Handle<naga::Type>> {
    module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some(name))
        .map(|(handle, _)| handle)
}

fn naga_io_binding(binding: &naga::Binding) -> (String, bool) {
    match binding {
        naga::Binding::Location { location, .. } => (format!("L{location}"), false),
        naga::Binding::BuiltIn(naga::BuiltIn::Position { invariant }) => {
            ("Bposition".to_string(), *invariant)
        }
        naga::Binding::BuiltIn(naga::BuiltIn::VertexIndex) => ("Bvertex_index".to_string(), false),
        naga::Binding::BuiltIn(other) => (format!("Bother:{other:?}"), false),
    }
}

fn our_io_binding(binding: IoBinding) -> String {
    match binding {
        IoBinding::Location(location) => format!("L{location}"),
        IoBinding::Builtin(Builtin::Position) => "Bposition".to_string(),
        IoBinding::Builtin(Builtin::VertexIndex) => "Bvertex_index".to_string(),
    }
}

fn our_io_list(
    module: &Module,
    ios: &[engine_wgslc::ir::IoVariable],
) -> Vec<(String, String, bool)> {
    ios.iter()
        .map(|io| {
            (
                our_io_binding(io.binding),
                our_shape(module, io.ty),
                io.invariant,
            )
        })
        .collect()
}

fn naga_io_list(
    module: &naga::Module,
    arguments: &[naga::FunctionArgument],
) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    for argument in arguments {
        match &argument.binding {
            Some(binding) => {
                let (binding, invariant) = naga_io_binding(binding);
                out.push((binding, naga_shape(module, argument.ty), invariant));
            }
            None => {
                if let naga::TypeInner::Struct { members, .. } = &module.types[argument.ty].inner {
                    for member in members {
                        let Some(binding) = &member.binding else {
                            out.push((
                                "<missing>".to_string(),
                                naga_shape(module, member.ty),
                                false,
                            ));
                            continue;
                        };
                        let (binding, invariant) = naga_io_binding(binding);
                        out.push((binding, naga_shape(module, member.ty), invariant));
                    }
                } else {
                    out.push((
                        "<missing>".to_string(),
                        naga_shape(module, argument.ty),
                        false,
                    ));
                }
            }
        }
    }
    out
}

fn naga_result_io(
    module: &naga::Module,
    result: &Option<naga::FunctionResult>,
) -> Vec<(String, String, bool)> {
    let Some(result) = result else {
        return Vec::new();
    };
    match &result.binding {
        Some(binding) => {
            let (binding, invariant) = naga_io_binding(binding);
            vec![(binding, naga_shape(module, result.ty), invariant)]
        }
        None => {
            if let naga::TypeInner::Struct { members, .. } = &module.types[result.ty].inner {
                members
                    .iter()
                    .map(|member| {
                        let Some(binding) = &member.binding else {
                            return (
                                "<missing>".to_string(),
                                naga_shape(module, member.ty),
                                false,
                            );
                        };
                        let (binding, invariant) = naga_io_binding(binding);
                        (binding, naga_shape(module, member.ty), invariant)
                    })
                    .collect()
            } else {
                vec![(
                    "<missing>".to_string(),
                    naga_shape(module, result.ty),
                    false,
                )]
            }
        }
    }
}

fn compare_module(label: &str, our_module: &Module, naga_module: &naga::Module) -> Vec<String> {
    let mut problems = Vec::new();

    // Entry points: name, stage, function signature, and flattened IO.
    if our_module.entry_points.len() != naga_module.entry_points.len() {
        problems.push(format!(
            "entry-point count ours={} naga={}",
            our_module.entry_points.len(),
            naga_module.entry_points.len()
        ));
    }
    for entry in &our_module.entry_points {
        let stage = match entry.stage {
            ShaderStage::Vertex => naga::ShaderStage::Vertex,
            ShaderStage::Fragment => naga::ShaderStage::Fragment,
        };
        let Some(naga_entry) = naga_module
            .entry_points
            .iter()
            .find(|candidate| candidate.name == entry.name && candidate.stage == stage)
        else {
            problems.push(format!("missing naga entry point {}", entry.name));
            continue;
        };
        let our_inputs = our_io_list(our_module, &entry.inputs);
        let naga_inputs = naga_io_list(naga_module, &naga_entry.function.arguments);
        if our_inputs != naga_inputs {
            problems.push(format!(
                "entry {} inputs ours={our_inputs:?} naga={naga_inputs:?}",
                entry.name
            ));
        }
        let our_outputs = our_io_list(our_module, &entry.outputs);
        let naga_outputs = naga_result_io(naga_module, &naga_entry.function.result);
        if our_outputs != naga_outputs {
            problems.push(format!(
                "entry {} outputs ours={our_outputs:?} naga={naga_outputs:?}",
                entry.name
            ));
        }
    }

    // Globals: name, address space, resource binding, type shape.
    let naga_globals: Vec<_> = naga_module.global_variables.iter().collect();
    if our_module.globals.len() != naga_globals.len() {
        problems.push(format!(
            "global count ours={} naga={}",
            our_module.globals.len(),
            naga_globals.len()
        ));
    }
    for global in &our_module.globals {
        let Some((_, naga_global)) = naga_globals
            .iter()
            .find(|(_, candidate)| candidate.name.as_deref() == Some(global.name.as_str()))
        else {
            problems.push(format!("missing naga global {}", global.name));
            continue;
        };
        let our_space = match global.address_space {
            OurAddressSpace::Uniform => "uniform",
            OurAddressSpace::StorageRead => "storage-read",
            OurAddressSpace::Immediate => "immediate",
            OurAddressSpace::Handle => "handle",
        };
        let naga_space = match naga_global.space {
            naga::AddressSpace::Uniform => "uniform",
            naga::AddressSpace::Storage { access } if access == naga::StorageAccess::LOAD => {
                "storage-read"
            }
            naga::AddressSpace::Storage { .. } => "storage-other",
            naga::AddressSpace::Immediate => "immediate",
            naga::AddressSpace::Handle => "handle",
            _ => "other",
        };
        if our_space != naga_space {
            problems.push(format!(
                "global {} space ours={our_space} naga={naga_space}",
                global.name
            ));
        }
        let our_binding = global.group.zip(global.binding);
        let naga_binding = naga_global
            .binding
            .map(|binding| (binding.group, binding.binding));
        if our_binding != naga_binding {
            problems.push(format!(
                "global {} binding ours={our_binding:?} naga={naga_binding:?}",
                global.name
            ));
        }
        let our_shape = our_shape(our_module, global.ty);
        let naga_shape = naga_shape(naga_module, naga_global.ty);
        if our_shape != naga_shape {
            problems.push(format!(
                "global {} type ours={our_shape} naga={naga_shape}",
                global.name
            ));
        }
    }

    // Named structs: names, member order/names, member type shapes.
    let mut our_struct_names: Vec<&str> = our_module
        .types
        .iter()
        .filter_map(|ty| match ty {
            Type::Struct(struct_ty) => Some(struct_ty.name.as_str()),
            _ => None,
        })
        .collect();
    let mut naga_struct_names: Vec<&str> = naga_module
        .types
        .iter()
        .filter_map(|(_, ty)| ty.name.as_deref())
        .collect();
    our_struct_names.sort_unstable();
    naga_struct_names.sort_unstable();
    if our_struct_names != naga_struct_names {
        problems.push(format!(
            "struct names ours={our_struct_names:?} naga={naga_struct_names:?}"
        ));
    }
    for ty in &our_module.types {
        let Type::Struct(struct_ty) = ty else {
            continue;
        };
        let Some(naga_ty) = naga_named_type(naga_module, &struct_ty.name) else {
            continue;
        };
        let naga::TypeInner::Struct { members, .. } = &naga_module.types[naga_ty].inner else {
            problems.push(format!("naga type {} is not a struct", struct_ty.name));
            continue;
        };
        if members.len() != struct_ty.members.len() {
            problems.push(format!(
                "struct {} member count ours={} naga={}",
                struct_ty.name,
                struct_ty.members.len(),
                members.len()
            ));
            continue;
        }
        for (our_member, naga_member) in struct_ty.members.iter().zip(members) {
            let our_shape = our_shape(our_module, our_member.ty);
            let naga_shape = naga_shape(naga_module, naga_member.ty);
            if our_member.name != naga_member.name.as_deref().unwrap_or("")
                || our_shape != naga_shape
            {
                problems.push(format!(
                    "struct {} member ours={}:{} naga={}:{} (attrs ours={:?})",
                    struct_ty.name,
                    our_member.name,
                    our_shape,
                    naga_member.name.as_deref().unwrap_or(""),
                    naga_shape,
                    our_member
                        .attrs
                        .iter()
                        .map(attribute_name)
                        .collect::<Vec<_>>()
                ));
            }
        }
    }

    // Function signatures (entry-point functions live in naga's
    // entry_points, not module.functions).
    let our_functions: Vec<_> = our_module
        .functions
        .iter()
        .filter(|function| function.stage.is_none())
        .collect();
    let naga_functions: Vec<_> = naga_module.functions.iter().collect();
    if our_functions.len() != naga_functions.len() {
        problems.push(format!(
            "function count ours={} naga={}",
            our_functions.len(),
            naga_functions.len()
        ));
    }
    for function in our_functions {
        let Some((_, naga_function)) = naga_functions
            .iter()
            .find(|(_, candidate)| candidate.name.as_deref() == Some(function.name.as_str()))
        else {
            problems.push(format!("missing naga function {}", function.name));
            continue;
        };
        let our_params: Vec<String> = function
            .params
            .iter()
            .map(|param| our_shape(our_module, param.ty))
            .collect();
        let naga_params: Vec<String> = naga_function
            .arguments
            .iter()
            .map(|argument| naga_shape(naga_module, argument.ty))
            .collect();
        if our_params != naga_params {
            problems.push(format!(
                "function {} params ours={our_params:?} naga={naga_params:?}",
                function.name
            ));
        }
        let our_result = function
            .return_type
            .map(|ty| our_shape(our_module, ty))
            .unwrap_or_else(|| "void".to_string());
        let naga_result = naga_function
            .result
            .as_ref()
            .map(|result| naga_shape(naga_module, result.ty))
            .unwrap_or_else(|| "void".to_string());
        if our_result != naga_result {
            problems.push(format!(
                "function {} result ours={our_result} naga={naga_result}",
                function.name
            ));
        }
    }

    let _ = label;
    problems
}

fn attribute_name(attribute: &Attribute) -> String {
    match attribute {
        Attribute::Group(value) => format!("group({value})"),
        Attribute::Binding(value) => format!("binding({value})"),
        Attribute::Location(value) => format!("location({value})"),
        Attribute::Builtin(builtin) => format!("builtin({builtin:?})"),
        Attribute::Invariant => "invariant".to_string(),
        Attribute::Vertex => "vertex".to_string(),
        Attribute::Fragment => "fragment".to_string(),
    }
}

fn main() {
    let dir = shader_dir();
    let mut modules: Vec<(String, String)> = Vec::new();
    for file in DIRECT {
        modules.push((
            (*file).to_string(),
            fs::read_to_string(dir.join(file)).unwrap(),
        ));
    }
    for variant in VARIANTS {
        modules.push((format!("variants/{variant}"), compose(variant)));
    }

    let mut failures = 0usize;
    let mut entry_points = 0usize;
    let mut globals = 0usize;
    for (label, source) in &modules {
        let naga_parsed = naga::front::wgsl::parse_str(source);
        let our_parsed = engine_wgslc::parse_with_name(label, source);
        match (&naga_parsed, &our_parsed) {
            (Err(naga_error), Err(our_error)) => {
                println!("AGREE-REFUSE {label}: naga={naga_error}; ours={our_error}");
            }
            (Ok(_), Err(our_error)) => {
                failures += 1;
                println!("FAIL {label}: naga parsed, ours refused: {our_error}");
            }
            (Err(naga_error), Ok(_)) => {
                failures += 1;
                println!("FAIL {label}: ours parsed, naga refused: {naga_error}");
            }
            (Ok(naga_module), Ok(our_module)) => {
                let validation = naga::valid::Validator::new(
                    naga::valid::ValidationFlags::all(),
                    naga::valid::Capabilities::all(),
                )
                .validate(naga_module);
                let mut problems = Vec::new();
                if let Err(error) = validation {
                    problems.push(format!("naga validation failed: {error:?}"));
                }
                problems.extend(compare_module(label, our_module, naga_module));
                if problems.is_empty() {
                    entry_points += our_module.entry_points.len();
                    globals += our_module.globals.len();
                    println!(
                        "AGREE {label}: entry_points={} globals={} functions={} types={}",
                        our_module.entry_points.len(),
                        our_module.globals.len(),
                        our_module.functions.len(),
                        our_module.types.len()
                    );
                } else {
                    failures += 1;
                    println!("FAIL {label}:");
                    for problem in problems {
                        println!("  {problem}");
                    }
                }
            }
        }
    }
    println!(
        "ORACLE SUMMARY: modules={} entry_points={entry_points} globals={globals} failures={failures}",
        modules.len()
    );
    if failures > 0 {
        std::process::exit(1);
    }
}
