//! Construct acceptance: every measured construct in the census is
//! parsed, typed, and represented in the IR.

use engine_wgslc::Module;
use engine_wgslc::ir::*;

fn module(source: &str) -> Module {
    engine_wgslc::parse(source).unwrap_or_else(|error| panic!("{error}"))
}

fn function<'a>(module: &'a Module, name: &str) -> &'a Function {
    &module.functions[module.function_named(name).unwrap().0 as usize]
}

fn struct_type<'a>(module: &'a Module, name: &str) -> &'a StructType {
    module
        .types
        .iter()
        .find_map(|ty| match ty {
            Type::Struct(struct_ty) if struct_ty.name == name => Some(struct_ty),
            _ => None,
        })
        .unwrap()
}

#[test]
fn declarations_types_and_bindings_are_represented() {
    let module = module(
        r#"
struct Light { color: vec4<f32>, intensity: f32, };
struct Frame {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    taps: array<vec4<f32>, 32>,
};
struct Push { mvp: mat4x4<f32>, };
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> poses: array<mat4x4<f32>>;
@group(0) @binding(2) var albedo: texture_2d<f32>;
@group(0) @binding(3) var albedo_sampler: sampler;
@group(0) @binding(4) var shadow_map: texture_depth_2d;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;
var<immediate> push: Push;
fn helper(x: f32) -> f32 { return x; }
"#,
    );
    let frame = struct_type(&module, "Frame");
    assert_eq!(
        frame
            .members
            .iter()
            .map(|member| member.name.as_str())
            .collect::<Vec<_>>(),
        vec!["view_proj", "light_dir", "taps"]
    );
    assert!(matches!(
        module.ty(frame.members[0].ty),
        Type::Matrix {
            columns: VectorSize::Four,
            rows: VectorSize::Four,
            ..
        }
    ));
    assert!(matches!(
        module.ty(frame.members[2].ty),
        Type::Array { count: 32, .. }
    ));
    assert!(matches!(
        module.ty(struct_type(&module, "Push").members[0].ty),
        Type::Matrix { .. }
    ));

    assert_eq!(module.globals.len(), 7);
    assert_eq!(module.globals[0].address_space, AddressSpace::Uniform);
    assert_eq!(module.globals[1].address_space, AddressSpace::StorageRead);
    assert_eq!(module.globals[2].address_space, AddressSpace::Handle);
    assert_eq!(module.globals[6].address_space, AddressSpace::Immediate);
    assert_eq!(module.globals[6].group, None);
    assert_eq!(module.bindings.len(), 6);
    assert_eq!(module.bindings[0].kind, BindingKind::UniformBuffer);
    assert_eq!(module.bindings[1].kind, BindingKind::StorageBufferRead);
    assert_eq!(module.bindings[2].kind, BindingKind::Texture2D);
    assert_eq!(module.bindings[3].kind, BindingKind::Sampler);
    assert_eq!(module.bindings[4].kind, BindingKind::TextureDepth2D);
    assert_eq!(module.bindings[5].kind, BindingKind::SamplerComparison);
    assert!(module.function_named("helper").is_some());
}

#[test]
fn control_flow_forms_are_accepted_and_typed() {
    let module = module(
        r#"
fn classify(n: u32) -> u32 {
    var total: u32 = 0u;
    for (var i: u32 = 0u; i < n; i = i + 1u) {
        total = total + i;
    }
    var j: u32 = 0u;
    while (j < n) {
        j = j + 1u;
    }
    if n == 0u {
        return 0u;
    } else if n == 1u {
        return 1u;
    } else {
        total = total + 2u;
    }
    loop {
        return total;
    }
}
"#,
    );
    let function = function(&module, "classify");
    assert_eq!(function.return_type, Some(U32_TYPE));
    assert!(
        function
            .body
            .iter()
            .any(|stmt| matches!(stmt, Stmt::For { .. }))
    );
    assert!(
        function
            .body
            .iter()
            .any(|stmt| matches!(stmt, Stmt::While { .. }))
    );
    assert!(
        function
            .body
            .iter()
            .any(|stmt| matches!(stmt, Stmt::Loop { .. }))
    );
}

#[test]
fn expressions_constructors_swizzles_and_indexing_are_typed() {
    let module = module(
        r#"
struct Frame { view: mat4x4<f32>, };
@group(0) @binding(0) var<uniform> frame: Frame;
fn math(a: f32, b: f32, v: vec3<f32>, u: vec4<u32>, m: mat4x4<f32>) -> vec4<f32> {
    let x = a * b + a / b - a;
    let y = (a + b) * 0.5;
    let z = v * 2.0 + v / 2.0 + v * v;
    let w = m * vec4<f32>(v, 1.0);
    let n = mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz) * v;
    let p = vec4<f32>(n, x + y);
    let q = vec4<f32>(p.w, p.zyx);
    let r = vec2<i32>(vec2<f32>(q.xy)) + vec2<i32>(0, 0);
    let s = u.x + u.y;
    let t = u[0] + u[1];
    let arr = array<vec2<f32>, 3>(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(2.0, 2.0));
    let e = arr[1];
    var out = vec4<f32>(q.xyz + vec3<f32>(e, 0.0), f32(s + t));
    out.x = f32(r.x) + f32(r.y);
    out.y = 1.0 - out.y;
    return out;
}
"#,
    );
    let function = function(&module, "math");
    assert!(matches!(
        module.ty(function.return_type.unwrap()),
        Type::Vector {
            size: VectorSize::Four,
            scalar: ScalarType::F32
        }
    ));
    // The body is fully typed: every local initializer has a concrete type.
    for local in &function.locals {
        assert_ne!(local.ty, VOID_TYPE);
    }
}

#[test]
fn scalar_vector_matrix_operations_follow_the_corpus_rules() {
    let module = module(
        r#"
fn ops(a: vec3<f32>, b: vec3<f32>, m: mat4x4<f32>, n: mat4x4<f32>, v: vec4<f32>) -> vec4<f32> {
    let scalar_times_vector = 2.0 * a;
    let vector_times_scalar = a * 2.0;
    let vector_over_scalar = a / 2.0;
    let vector_over_vector = a / b;
    let matrix_vector = m * v;
    let matrix_matrix = m * n;
    let matrix_scalar = m * 2.0;
    let vector_matrix = v * n;
    let dot_product = dot(a, b);
    let normalized = normalize(a);
    let root = sqrt(dot_product);
    let power = pow(root, 2.0);
    let clamped = clamp(power, 0.0, 1.0);
    let chosen = select(scalar_times_vector, vector_times_scalar, clamped > 0.5);
    return matrix_vector + matrix_matrix * v + matrix_scalar * v + vector_matrix
        + vec4<f32>(vector_over_scalar + vector_over_vector + normalized, chosen.x);
}
"#,
    );
    let function = function(&module, "ops");
    assert!(matches!(
        module.ty(function.return_type.unwrap()),
        Type::Vector {
            size: VectorSize::Four,
            scalar: ScalarType::F32
        }
    ));
}

#[test]
fn abstract_integer_vector_elements_take_the_concrete_element_type() {
    let module = module(
        r#"
fn inferred() -> vec3<u32> {
    let v = vec3(1, 2, 3u);
    let w = vec3(1, 2, 3);
    let f = vec3(1, 2.0, 3);
    return v + vec3<u32>(w) + vec3<u32>(f);
}
"#,
    );
    let function = function(&module, "inferred");
    assert!(matches!(
        module.ty(function.return_type.unwrap()),
        Type::Vector {
            size: VectorSize::Three,
            scalar: ScalarType::U32
        }
    ));
}

#[test]
fn texture_builtins_and_pairs_are_recorded() {
    let module = module(
        r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var tex_sampler: sampler;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var comparison_sampler: sampler_comparison;

fn sample_stuff(uv: vec2<f32>, p: vec2<i32>, up: vec2<u32>) -> vec4<f32> {
    let a = textureSample(tex, tex_sampler, uv);
    let b = textureSampleLevel(tex, tex_sampler, uv, 0.0);
    let c = textureLoad(tex, p, 0);
    let d = textureLoad(tex, up, 0);
    let extent = textureDimensions(tex);
    return a + b + c + d + vec4<f32>(vec2<f32>(extent), 0.0, 0.0);
}

fn depth_stuff(uv: vec2<f32>, p: vec2<u32>) -> f32 {
    let loaded = textureLoad(depth_tex, p, 0);
    let compared = textureSampleCompare(depth_tex, comparison_sampler, uv, 0.5);
    let sampled = textureSample(depth_tex, tex_sampler, uv);
    return loaded + compared + sampled;
}
"#,
    );
    let sample_stuff = function(&module, "sample_stuff");
    assert!(matches!(
        module.ty(sample_stuff.return_type.unwrap()),
        Type::Vector {
            size: VectorSize::Four,
            scalar: ScalarType::F32
        }
    ));
    assert_eq!(function(&module, "depth_stuff").return_type, Some(F32_TYPE));
    assert_eq!(
        module.texture_sampler_pairs,
        vec![
            TextureSamplerPair {
                texture: 0,
                sampler: 1
            },
            TextureSamplerPair {
                texture: 2,
                sampler: 3
            },
            TextureSamplerPair {
                texture: 2,
                sampler: 1
            },
        ]
    );
}

#[test]
fn entry_point_io_is_flattened_with_builtins_and_locations() {
    let module = module(
        r#"
struct VertexOut {
    @invariant @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@vertex
fn vs_main(@location(0) pos: vec3<f32>, @builtin(vertex_index) index: u32) -> VertexOut {
    var out: VertexOut;
    out.position = vec4<f32>(pos, 1.0);
    out.uv = pos.xy;
    return out;
}
@fragment
fn fs_main(@location(0) uv: vec2<f32>, @builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(uv, 0.0, 1.0) + frag * 0.0;
}
"#,
    );
    assert_eq!(module.entry_points.len(), 2);
    let vertex = &module.entry_points[0];
    assert_eq!(vertex.stage, ShaderStage::Vertex);
    assert_eq!(vertex.inputs.len(), 2);
    assert_eq!(vertex.inputs[0].binding, IoBinding::Location(0));
    assert_eq!(
        vertex.inputs[1].binding,
        IoBinding::Builtin(Builtin::VertexIndex)
    );
    assert_eq!(vertex.outputs.len(), 2);
    assert_eq!(
        vertex.outputs[0].binding,
        IoBinding::Builtin(Builtin::Position)
    );
    assert!(vertex.outputs[0].invariant);
    assert_eq!(vertex.outputs[1].name, "uv");
    let fragment = &module.entry_points[1];
    assert_eq!(fragment.stage, ShaderStage::Fragment);
    assert_eq!(
        fragment.inputs[1].binding,
        IoBinding::Builtin(Builtin::Position)
    );
    assert_eq!(fragment.outputs[0].binding, IoBinding::Location(0));
}

#[test]
fn direct_builtin_returns_and_empty_fragment_are_accepted() {
    let module = module(
        r#"
@vertex
fn vs(@location(0) pos: vec2<f32>) -> @builtin(position) vec4<f32> {
    return vec4<f32>(pos, 0.0, 1.0);
}
@fragment
fn fs() {}
"#,
    );
    assert_eq!(module.entry_points[0].outputs.len(), 1);
    assert!(module.entry_points[1].outputs.is_empty());
}
