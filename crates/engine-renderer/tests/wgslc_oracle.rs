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
use engine_wgslc::layout::{LayoutClass, LayoutEngine};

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

fn naga_alignment(alignment: naga::proc::Alignment) -> u32 {
    // Alignment is a power-of-two newtype without a public getter;
    // rounding 1 up to it yields the byte value.
    alignment.round_up(1)
}

fn naga_type_by_shape(module: &naga::Module, shape: &str) -> Option<naga::Handle<naga::Type>> {
    module
        .types
        .iter()
        .find(|(handle, _)| naga_shape(module, *handle) == shape)
        .map(|(handle, _)| handle)
}

#[derive(Default)]
struct LayoutReport {
    problems: Vec<String>,
    types: usize,
    globals: usize,
    members: usize,
    lines: Vec<String>,
}

struct NagaLayoutContext<'a> {
    module: &'a naga::Module,
    layouter: &'a naga::proc::Layouter,
}

fn compare_layout_module(
    label: &str,
    our_module: &Module,
    naga_module: &naga::Module,
) -> LayoutReport {
    let mut report = LayoutReport::default();
    let mut layouter = naga::proc::Layouter::default();
    if let Err(error) = layouter.update(naga_module.to_ctx()) {
        report
            .problems
            .push(format!("naga layouter failed: {error:?}"));
        return report;
    }

    // Storage's std430-shaped rules are WGSL's natural AlignOf/SizeOf
    // table, which is what naga's layout table records independently of
    // the address space. This gives the full per-type agreement check;
    // the global checks below exercise the class-specific rules.
    let mut natural = LayoutEngine::new(our_module, LayoutClass::Storage);
    for (index, ty) in our_module.types.iter().enumerate() {
        let ty_id = index as TypeId;
        if matches!(
            ty,
            // bool has no host-shareable layout (the frontend rejects
            // it in resource types), so naga's internal 1/1 bool
            // layout is not a layout-pin comparison.
            Type::Bool
                | Type::Void
                | Type::Texture2D { .. }
                | Type::TextureDepth2D
                | Type::Sampler
                | Type::SamplerComparison
        ) {
            continue;
        }
        let shape = our_shape(our_module, ty_id);
        let Some(naga_ty) = naga_type_by_shape(naga_module, &shape) else {
            // The frontend predeclares bool/i32/u32/f32 even when the
            // module never uses them; naga only materializes used types.
            continue;
        };
        let our_layout = match natural.type_layout(ty_id) {
            Ok(layout) => layout,
            Err(error) => {
                report
                    .problems
                    .push(format!("type {shape}: our layout failed: {error}"));
                continue;
            }
        };
        let naga_layout = layouter[naga_ty];
        let naga_align = naga_alignment(naga_layout.alignment);
        let mut mismatches = Vec::new();
        if (our_layout.size, our_layout.alignment) != (naga_layout.size, naga_align) {
            mismatches.push(format!(
                "size/align ours={}/{} naga={}/{}",
                our_layout.size, our_layout.alignment, naga_layout.size, naga_align
            ));
        }
        let mut extra = String::new();
        match ty {
            Type::Array { .. } | Type::RuntimeArray { .. } => {
                let our_array = natural.array_layout(ty_id).unwrap();
                let naga::TypeInner::Array {
                    size: naga_size,
                    stride: naga_stride,
                    ..
                } = &naga_module.types[naga_ty].inner
                else {
                    mismatches.push("naga type is not an array".to_string());
                    report.types += 1;
                    report.lines.push(format!(
                        "LAYOUT TYPE {label} {shape} FAIL (naga shape mismatch)"
                    ));
                    continue;
                };
                let naga_count = match naga_size {
                    naga::ArraySize::Constant(count) => Some(count.get()),
                    naga::ArraySize::Dynamic => None,
                    naga::ArraySize::Pending(_) => Some(0),
                };
                if our_array.stride != *naga_stride || our_array.count != naga_count {
                    mismatches.push(format!(
                        "stride/count ours={}/{:?} naga={}/{:?}",
                        our_array.stride, our_array.count, naga_stride, naga_count
                    ));
                }
                extra = format!(
                    " stride={}/{} count={:?}/{:?}",
                    our_array.stride, naga_stride, our_array.count, naga_count
                );
            }
            Type::Matrix { columns, .. } => {
                let our_matrix = natural.matrix_layout(ty_id).unwrap();
                let naga_column_stride = naga_layout.size / u32::from(columns.components());
                if our_matrix.column_stride != naga_column_stride {
                    mismatches.push(format!(
                        "column stride ours={} naga={}",
                        our_matrix.column_stride, naga_column_stride
                    ));
                }
                extra = format!(
                    " column_stride={}/{}",
                    our_matrix.column_stride, naga_column_stride
                );
            }
            Type::Struct(_) => {
                let our_struct = natural.struct_layout(ty_id).unwrap();
                let naga::TypeInner::Struct {
                    members: naga_members,
                    ..
                } = &naga_module.types[naga_ty].inner
                else {
                    mismatches.push("naga type is not a struct".to_string());
                    report.types += 1;
                    report.lines.push(format!(
                        "LAYOUT TYPE {label} {shape} FAIL (naga shape mismatch)"
                    ));
                    continue;
                };
                if our_struct.members.len() != naga_members.len() {
                    mismatches.push(format!(
                        "member count ours={} naga={}",
                        our_struct.members.len(),
                        naga_members.len()
                    ));
                }
                let mut member_text = Vec::new();
                for (our_member, naga_member) in our_struct.members.iter().zip(naga_members.iter())
                {
                    let naga_member_size = layouter[naga_member.ty].size;
                    if our_member.name != naga_member.name.as_deref().unwrap_or("")
                        || our_member.offset != naga_member.offset
                        || our_member.size != naga_member_size
                    {
                        mismatches.push(format!(
                            "member {} ours={}@{},size{} naga={}@{},size{}",
                            our_member.name,
                            our_member.name,
                            our_member.offset,
                            our_member.size,
                            naga_member.name.as_deref().unwrap_or(""),
                            naga_member.offset,
                            naga_member_size
                        ));
                    }
                    report.members += 1;
                    member_text.push(format!(
                        "{}@{} / {}:{}/{}",
                        our_member.name,
                        our_member.offset,
                        naga_member.offset,
                        our_member.size,
                        naga_member_size
                    ));
                }
                extra = format!(" members=[{}]", member_text.join("; "));
            }
            _ => {}
        }
        let status = if mismatches.is_empty() {
            "AGREE"
        } else {
            for mismatch in &mismatches {
                report.problems.push(format!("type {shape}: {mismatch}"));
            }
            "FAIL"
        };
        report.types += 1;
        report.lines.push(format!(
            "LAYOUT TYPE {label} {shape} size={}/{} align={}/{}{extra}{status}",
            our_layout.size,
            our_layout.alignment,
            naga_layout.size,
            naga_align,
            status = if status == "AGREE" { " AGREE" } else { " FAIL" }
        ));
    }

    // Global checks: use the class named by the address space. WGSL 14.4
    // (the #284 review's MEDIUM correction): the layout is
    // ADDRESS-SPACE INDEPENDENT — the former uniform std140-shaped
    // re-rounding is gone; the class feeds address-space bookkeeping
    // only, so every class must agree with naga's ONE table.
    let naga = NagaLayoutContext {
        module: naga_module,
        layouter: &layouter,
    };
    let naga_globals: Vec<_> = naga_module.global_variables.iter().collect();
    for global in &our_module.globals {
        let Some(class) = LayoutClass::from_address_space(global.address_space) else {
            continue;
        };
        let Some((_, naga_global)) = naga_globals
            .iter()
            .find(|(_, candidate)| candidate.name.as_deref() == Some(global.name.as_str()))
        else {
            report
                .problems
                .push(format!("global {}: missing from naga", global.name));
            continue;
        };
        let mut engine = LayoutEngine::new(our_module, class);
        let our_layout = match engine.type_layout(global.ty) {
            Ok(layout) => layout,
            Err(error) => {
                report.problems.push(format!(
                    "global {} class {class:?}: our layout failed: {error}",
                    global.name
                ));
                continue;
            }
        };
        let naga_layout = layouter[naga_global.ty];
        let naga_align = naga_alignment(naga_layout.alignment);
        let before = report.problems.len();
        let checks = compare_class_type(
            &mut engine,
            our_module,
            &naga,
            global.ty,
            naga_global.ty,
            &format!("global {}", global.name),
            &mut report.problems,
        );
        let status = if report.problems.len() == before {
            "AGREE"
        } else {
            "FAIL"
        };
        report.globals += 1;
        report.lines.push(format!(
            "LAYOUT GLOBAL {label} {} class={class:?} shape={} size={}/{} align={}/{} checks={checks} {status}",
            global.name,
            our_shape(our_module, global.ty),
            our_layout.size,
            our_layout.alignment,
            naga_layout.size,
            naga_align,
        ));
    }
    report
}

fn compare_class_type(
    engine: &mut LayoutEngine<'_>,
    our_module: &Module,
    naga: &NagaLayoutContext<'_>,
    our_ty: TypeId,
    naga_ty: naga::Handle<naga::Type>,
    path: &str,
    problems: &mut Vec<String>,
) -> usize {
    let mut checks = 0usize;
    let our_layout = match engine.type_layout(our_ty) {
        Ok(layout) => layout,
        Err(error) => {
            problems.push(format!("{path}: our layout failed: {error}"));
            return 1;
        }
    };
    let naga_layout = naga.layouter[naga_ty];
    let naga_align = naga_alignment(naga_layout.alignment);
    checks += 1;
    if (our_layout.size, our_layout.alignment) != (naga_layout.size, naga_align) {
        problems.push(format!(
            "{path}: size/align ours={}/{} naga={}/{}",
            our_layout.size, our_layout.alignment, naga_layout.size, naga_align
        ));
    }
    let our_type = our_module.ty(our_ty);
    match (our_type, &naga.module.types[naga_ty].inner) {
        (
            Type::Array { element, .. } | Type::RuntimeArray { element },
            naga::TypeInner::Array { base, size, stride },
        ) => {
            let our_array = engine.array_layout(our_ty).unwrap();
            let naga_count = match size {
                naga::ArraySize::Constant(count) => Some(count.get()),
                naga::ArraySize::Dynamic => None,
                naga::ArraySize::Pending(_) => Some(0),
            };
            checks += 1;
            if our_array.stride != *stride || our_array.count != naga_count {
                problems.push(format!(
                    "{path}: stride/count ours={}/{:?} naga={}/{:?}",
                    our_array.stride, our_array.count, stride, naga_count
                ));
            }
            checks += compare_class_type(
                engine,
                our_module,
                naga,
                *element,
                *base,
                &format!("{path}[]"),
                problems,
            );
        }
        (Type::Struct(_), naga::TypeInner::Struct { members, .. }) => {
            let our_struct = engine.struct_layout(our_ty).unwrap();
            if our_struct.members.len() != members.len() {
                problems.push(format!(
                    "{path}: member count ours={} naga={}",
                    our_struct.members.len(),
                    members.len()
                ));
            }
            for (our_member, naga_member) in our_struct.members.iter().zip(members.iter()) {
                let naga_member_size = naga.layouter[naga_member.ty].size;
                checks += 1;
                if our_member.name != naga_member.name.as_deref().unwrap_or("")
                    || our_member.offset != naga_member.offset
                    || our_member.size != naga_member_size
                {
                    problems.push(format!(
                        "{path}.{}: offset/size ours={}/{} naga={}/{} (name naga {})",
                        our_member.name,
                        our_member.offset,
                        our_member.size,
                        naga_member.offset,
                        naga_member_size,
                        naga_member.name.as_deref().unwrap_or("")
                    ));
                }
                checks += compare_class_type(
                    engine,
                    our_module,
                    naga,
                    our_member.ty,
                    naga_member.ty,
                    &format!("{path}.{}", our_member.name),
                    problems,
                );
            }
        }
        (Type::Matrix { columns, .. }, naga::TypeInner::Matrix { .. }) => {
            let our_matrix = engine.matrix_layout(our_ty).unwrap();
            let naga_column_stride = naga_layout.size / u32::from(columns.components());
            checks += 1;
            if our_matrix.column_stride != naga_column_stride {
                problems.push(format!(
                    "{path}: column stride ours={} naga={}",
                    our_matrix.column_stride, naga_column_stride
                ));
            }
        }
        (Type::Array { .. } | Type::RuntimeArray { .. }, _) => {
            problems.push(format!("{path}: naga type is not an array"));
        }
        (Type::Struct(_), _) => {
            problems.push(format!("{path}: naga type is not a struct"));
        }
        (Type::Matrix { .. }, _) => {
            problems.push(format!("{path}: naga type is not a matrix"));
        }
        _ => {}
    }
    checks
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

/// The #284 review's MEDIUM remediation: the DIFFERENTIAL BATTERY
/// BEYOND THE CORPUS — the valid WGSL shapes the corpus cannot express,
/// where the former std140-style Uniform rules diverged from WGSL 14.4.
/// Each module parses through BOTH frontends and compares layouts vs
/// naga's ONE address-space-independent table (rule-truth, not just
/// corpus-truth: the corpus's own shapes happen to be 16-aligned, which
/// is why the byte-identity alone could not catch the class bug).
const DIFFERENTIAL: &[(&str, &str)] = &[
    (
        "diff/small_struct",
        "struct Small { a: f32, }\n@group(0) @binding(0) var<uniform> u: Small;\n",
    ),
    (
        "diff/scalar_pair",
        "struct ScalarPair { a: f32, b: f32, }\n@group(0) @binding(0) var<uniform> u: ScalarPair;\n",
    ),
    (
        "diff/mat2x2_member",
        "struct M { m: mat2x2<f32>, }\n@group(0) @binding(0) var<uniform> u: M;\n",
    ),
    (
        "diff/scalar_then_mat2x2",
        "struct SM { a: f32, m: mat2x2<f32>, }\n@group(0) @binding(0) var<uniform> u: SM;\n",
    ),
    (
        "diff/mat3x3_uniform",
        "struct M3 { m: mat3x3<f32>, }\n@group(0) @binding(0) var<uniform> u: M3;\n",
    ),
    (
        "diff/vec3_tail",
        "struct Vec3Tail { v: vec3<f32>, tail: f32, }\n@group(0) @binding(0) var<uniform> u: Vec3Tail;\n",
    ),
    // These two shapes are INVALID as var<uniform> bindings under
    // naga's VALIDATOR (the uniform-buffer layout constraints — a
    // validation layer SEPARATE from the WGSL 14.4 layout table: naga
    // refuses MemberOffsetAfterStruct [12 < 20] and ArrayStride [4 vs
    // Alignment(16)] on uniform globals). They are valid in storage —
    // the layout-table agreement is what the differential proves, so
    // they bind as storage here. The uniform-VALIDITY constraint layer
    // (what naga's validator enforces) is the emitter phase's duty: the
    // E6-3 charter must carry the equivalent refusal so the toolchain
    // never emits a Vulkan-invalid uniform layout (the recorded gap).
    (
        "diff/nested_small",
        "struct Pair { a: f32, b: f32, }\nstruct Nested { head: f32, inner: Pair, tail: f32, }\n@group(0) @binding(0) var<storage, read> u: Nested;\n",
    ),
    (
        "diff/f32_array_storage",
        "struct A { data: array<f32, 4>, }\n@group(0) @binding(0) var<storage, read> u: A;\n",
    ),
    (
        "diff/mat2x2_array",
        "struct MA { ms: array<mat2x2<f32>, 2>, }\n@group(0) @binding(0) var<uniform> u: MA;\n",
    ),
    (
        "diff/aligned_inner",
        "struct Inner { v: vec4<f32>, }\nstruct Outer { head: f32, inner: Inner, tail: f32, }\n@group(0) @binding(0) var<uniform> u: Outer;\n",
    ),
];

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
    for (label, source) in DIFFERENTIAL {
        modules.push(((*label).to_string(), (*source).to_string()));
    }

    let mut failures = 0usize;
    let mut entry_points = 0usize;
    let mut globals = 0usize;
    let mut layout_types = 0usize;
    let mut layout_globals = 0usize;
    let mut layout_members = 0usize;
    let mut layout_failures = 0usize;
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
                let layout_report = compare_layout_module(label, our_module, naga_module);
                layout_types += layout_report.types;
                layout_globals += layout_report.globals;
                layout_members += layout_report.members;
                if !layout_report.problems.is_empty() {
                    layout_failures += 1;
                }
                for line in &layout_report.lines {
                    println!("{line}");
                }
                problems.extend(layout_report.problems);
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
    println!(
        "LAYOUT AGREEMENT: types={layout_types} globals={layout_globals} members={layout_members} modules_with_failures={layout_failures}"
    );
    if failures > 0 {
        std::process::exit(1);
    }
}
