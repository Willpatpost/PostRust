//! E6-3 emitter battery: determinism, uniform validity, instruction
//! coverage, the coordinate epilogue, and the binding map.

use std::fs;
use std::path::{Path, PathBuf};

use engine_wgslc::ir::ShaderStage;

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
        .join("../engine-renderer/shaders")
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

fn corpus() -> Vec<(String, String)> {
    let mut modules = Vec::new();
    for file in DIRECT {
        modules.push((
            (*file).to_string(),
            fs::read_to_string(shader_dir().join(file)).unwrap(),
        ));
    }
    for variant in VARIANTS {
        modules.push((format!("variants/{variant}"), compose(variant)));
    }
    modules
}

fn emit_ok(source: &str) -> Vec<u8> {
    let module = engine_wgslc::parse(source).unwrap_or_else(|error| panic!("{error}"));
    engine_wgslc::emit(&module, source).unwrap_or_else(|error| panic!("{error}"))
}

fn instructions(bytes: &[u8]) -> Vec<(u32, Vec<u32>)> {
    let words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_le_bytes(*word))
        .collect();
    assert!(words.len() >= 5, "short SPIR-V header");
    assert_eq!(words[0], 0x0723_0203, "SPIR-V magic");
    assert_eq!(words[1], 0x0001_0000, "SPIR-V 1.0");
    let mut result = Vec::new();
    let mut cursor = 5;
    while cursor < words.len() {
        let head = words[cursor];
        let count = (head >> 16) as usize;
        assert!(
            count > 0 && cursor + count <= words.len(),
            "malformed instruction"
        );
        result.push((head & 0xffff, words[cursor + 1..cursor + count].to_vec()));
        cursor += count;
    }
    result
}

fn has_opcode(bytes: &[u8], opcode: u32) -> bool {
    instructions(bytes).iter().any(|(have, _)| *have == opcode)
}

fn string_operand(words: &[u32]) -> String {
    let mut bytes = Vec::new();
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// The orientation pin's structural law: the Position output is
/// accessed at index 1 (Y), loaded, negated, and stored back.
fn negates_position_y(bytes: &[u8]) -> bool {
    let instructions = instructions(bytes);
    let position_vars: Vec<u32> = instructions
        .iter()
        .filter(|(opcode, operands)| {
            *opcode == 71 && operands.len() >= 3 && operands[1] == 11 && operands[2] == 0
        })
        .map(|(_, operands)| operands[0])
        .collect();
    if position_vars.is_empty() {
        return false;
    }
    let one_constants: Vec<u32> = instructions
        .iter()
        .filter(|(opcode, operands)| *opcode == 43 && operands.len() == 3 && operands[2] == 1)
        .map(|(_, operands)| operands[1])
        .collect();
    for (opcode, operands) in &instructions {
        if *opcode != 65
            || operands.len() != 4
            || !position_vars.contains(&operands[2])
            || !one_constants.contains(&operands[3])
        {
            continue;
        }
        let access = operands[1];
        let load = instructions
            .iter()
            .find_map(|(op, o)| (*op == 61 && o.len() == 3 && o[2] == access).then(|| o[1]));
        let Some(load) = load else { continue };
        let negate = instructions
            .iter()
            .find_map(|(op, o)| (*op == 127 && o.len() == 3 && o[2] == load).then(|| o[1]));
        let Some(negate) = negate else { continue };
        if instructions
            .iter()
            .any(|(op, o)| *op == 62 && o.len() == 2 && o[0] == access && o[1] == negate)
        {
            return true;
        }
    }
    false
}

fn named_ids(bytes: &[u8]) -> Vec<(u32, String)> {
    instructions(bytes)
        .into_iter()
        .filter(|(opcode, _)| *opcode == 5)
        .filter_map(|(_, operands)| {
            let (target, name) = operands.split_first()?;
            Some((*target, string_operand(name)))
        })
        .collect()
}

fn decorated_bindings(bytes: &[u8]) -> Vec<(u32, u32)> {
    instructions(bytes)
        .into_iter()
        .filter(|(opcode, operands)| *opcode == 71 && operands.len() == 3 && operands[1] == 33)
        .map(|(_, operands)| (operands[0], operands[2]))
        .collect()
}

#[test]
fn corpus_emission_is_byte_identical_across_two_runs() {
    let mut count = 0usize;
    for (label, source) in corpus() {
        let module = engine_wgslc::parse_with_name(&label, &source).unwrap();
        let first = engine_wgslc::emit(&module, &source).unwrap();
        let second = engine_wgslc::emit(&module, &source).unwrap();
        assert_eq!(first, second, "{label}: compile-twice law");
        assert!(
            first.len() >= 20 && first.len().is_multiple_of(4),
            "{label}: words"
        );
        count += 1;
    }
    assert_eq!(count, 22, "the corpus is 22 modules");
}

#[test]
fn uniform_validity_refusals_carry_the_source_location_and_rule() {
    let cases = [
        (
            "struct Pair { a: f32, b: f32, }\n\
             struct Nested { head: f32, inner: Pair, tail: f32, }\n\
             @group(0) @binding(0) var<uniform> u: Nested;\n",
            "uniform/member-offset-after-struct",
            3,
        ),
        (
            "struct A { data: array<f32, 4>, }\n\
             @group(0) @binding(0) var<uniform> u: A;\n",
            "uniform/array-stride",
            2,
        ),
    ];
    for (source, rule, line) in cases {
        let module = engine_wgslc::parse_with_name("uniform_refusal.wgsl", source).unwrap();
        let error = engine_wgslc::emit(&module, source).unwrap_err();
        assert_eq!(error.file, "uniform_refusal.wgsl");
        assert_eq!(error.rule, rule);
        assert_eq!(error.line, line, "{error}");
        assert_eq!(error.column, 1, "{error}");
        assert!(error.message.contains("16"), "{error}");
    }
}

#[test]
fn uniform_validity_accepts_the_valid_differential_shapes() {
    let valid = [
        "struct Small { a: f32, }\n@group(0) @binding(0) var<uniform> u: Small;\n",
        "struct ScalarPair { a: f32, b: f32, }\n@group(0) @binding(0) var<uniform> u: ScalarPair;\n",
        "struct M { m: mat2x2<f32>, }\n@group(0) @binding(0) var<uniform> u: M;\n",
        "struct SM { a: f32, m: mat2x2<f32>, }\n@group(0) @binding(0) var<uniform> u: SM;\n",
        "struct M3 { m: mat3x3<f32>, }\n@group(0) @binding(0) var<uniform> u: M3;\n",
        "struct Vec3Tail { v: vec3<f32>, tail: f32, }\n@group(0) @binding(0) var<uniform> u: Vec3Tail;\n",
        "struct MA { ms: array<mat2x2<f32>, 2>, }\n@group(0) @binding(0) var<uniform> u: MA;\n",
        "struct Inner { v: vec4<f32>, }\nstruct Outer { head: f32, inner: Inner, tail: f32, }\n@group(0) @binding(0) var<uniform> u: Outer;\n",
    ];
    for source in valid {
        let module = engine_wgslc::parse(source).unwrap();
        engine_wgslc::emit(&module, source).unwrap_or_else(|error| panic!("{error}"));
    }

    // The two invalid-as-uniform shapes are valid in storage (the
    // differential battery binds them there).
    let storage = [
        "struct Pair { a: f32, b: f32, }\nstruct Nested { head: f32, inner: Pair, tail: f32, }\n@group(0) @binding(0) var<storage, read> u: Nested;\n",
        "struct A { data: array<f32, 4>, }\n@group(0) @binding(0) var<storage, read> u: A;\n",
    ];
    for source in storage {
        let module = engine_wgslc::parse(source).unwrap();
        engine_wgslc::emit(&module, source).unwrap_or_else(|error| panic!("{error}"));
    }
}

#[test]
fn emission_covers_control_flow_and_short_circuit_logic() {
    let source = r#"
fn flow(n: u32) -> u32 {
    var total: u32 = 0u;
    for (var i: u32 = 0u; i < n; i = i + 1u) {
        total = total + i;
    }
    var j: u32 = 0u;
    while (j < n) {
        j = j + 1u;
    }
    loop {
        if (j > 10u) {
            return total;
        }
        j = j + 1u;
    }
    return total;
}
fn logic(a: bool, b: bool, x: f32) -> f32 {
    if (a && b || !a) {
        return 1.0;
    }
    return select(0.0, x, a && b);
}
@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = flow(index) + u32(logic(true, false, 2.0));
    return vec4<f32>(f32(x), 0.0, 0.0, 1.0);
}
"#;
    let bytes = emit_ok(source);
    for opcode in [
        247, // OpSelectionMerge
        246, // OpLoopMerge
        250, // OpBranchConditional
        249, // OpBranch
        168, // OpLogicalNot (the `||` condition negation and `!a`)
        169, // OpSelect
        253, // OpReturn
    ] {
        assert!(has_opcode(&bytes, opcode), "missing opcode {opcode}");
    }
    assert!(
        has_short_circuit_temporary(&bytes),
        "the short-circuit lowering's boolean temporary (an unnamed function-\
         local bool variable stored by both If arms and loaded as the result)"
    );
}

/// naga's short-circuit shape: `&&`/`||` lower to an unnamed boolean
/// local, an `If` storing it in both arms, and a load of it as the
/// value. The E6-3 emitter used `OpPhi`; the naga-identical shape is the
/// store/load pair this checks for.
fn has_short_circuit_temporary(bytes: &[u8]) -> bool {
    let instructions = instructions(bytes);
    // Function-class pointers to bool: OpTypePointer(32) [id, 7, bool_ty].
    let bool_types: Vec<u32> = instructions
        .iter()
        .filter(|(opcode, operands)| {
            *opcode == 20 && operands.len() == 1 // OpTypeBool
        })
        .map(|(_, operands)| operands[0])
        .collect();
    let bool_pointers: Vec<u32> = instructions
        .iter()
        .filter(|(opcode, operands)| {
            *opcode == 32
                && operands.len() == 3
                && operands[1] == 7
                && bool_types.contains(&operands[2])
        })
        .map(|(_, operands)| operands[0])
        .collect();
    // Local OpVariables of those pointers, with no OpName (unnamed).
    let named = named_ids(bytes);
    for (opcode, operands) in &instructions {
        if *opcode != 59 || operands.len() < 3 || operands[2] != 7 {
            continue;
        }
        let variable = operands[1];
        if !bool_pointers.contains(&operands[0]) || named.iter().any(|(id, _)| *id == variable) {
            continue;
        }
        let stores = instructions
            .iter()
            .filter(|(op, operands)| *op == 62 && operands.len() == 2 && operands[0] == variable)
            .count();
        let loads = instructions
            .iter()
            .any(|(op, operands)| *op == 61 && operands.len() == 3 && operands[2] == variable);
        if stores == 2 && loads {
            return true;
        }
    }
    false
}

#[test]
fn emission_covers_swizzles_select_and_matrix_operations() {
    let source = r#"
fn ops(a: vec3<f32>, b: vec3<f32>, m: mat4x4<f32>, n: mat4x4<f32>, v: vec4<f32>) -> vec4<f32> {
    let scalar_times_vector = 2.0 * a;
    let vector_times_scalar = a * 2.0;
    let matrix_vector = m * v;
    let matrix_matrix = m * n;
    let matrix_scalar = m * 2.0;
    let vector_matrix = v * n;
    let dot_product = dot(a, b);
    let normalized = normalize(a);
    let column = m[0].xyz;
    let chosen = select(scalar_times_vector, vector_times_scalar, dot_product > 0.5);
    return matrix_vector + matrix_matrix * v + matrix_scalar * v + vector_matrix
        + vec4<f32>(normalized + column, chosen.x);
}
@vertex
fn vs(@location(0) p: vec3<f32>) -> @builtin(position) vec4<f32> {
    let identity = mat4x4<f32>(
        vec4<f32>(1.0, 0.0, 0.0, 0.0),
        vec4<f32>(0.0, 1.0, 0.0, 0.0),
        vec4<f32>(0.0, 0.0, 1.0, 0.0),
        vec4<f32>(0.0, 0.0, 0.0, 1.0),
    );
    return ops(p, p, identity, identity, vec4<f32>(p, 1.0));
}
"#;
    let bytes = emit_ok(source);
    for opcode in [
        79,  // OpVectorShuffle
        81,  // OpCompositeExtract (m[0], .x)
        169, // OpSelect
        145, // OpMatrixTimesVector
        146, // OpMatrixTimesMatrix
        143, // OpMatrixTimesScalar
        144, // OpVectorTimesMatrix
        142, // OpVectorTimesScalar
        148, // OpDot
        127, // OpFNegate (the epilogue)
    ] {
        assert!(has_opcode(&bytes, opcode), "missing opcode {opcode}");
    }
}

#[test]
fn emission_covers_texture_builtins_and_storage_reads() {
    let source = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var tex_sampler: sampler;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var comparison_sampler: sampler_comparison;
@group(0) @binding(4) var<storage, read> poses: array<mat4x4<f32>>;

fn sample_all(uv: vec2<f32>, p: vec2<i32>) -> vec4<f32> {
    let sampled = textureSample(tex, tex_sampler, uv);
    let leveled = textureSampleLevel(tex, tex_sampler, uv, 0.0);
    let loaded = textureLoad(tex, p, 0);
    let compared = textureSampleCompare(depth_tex, comparison_sampler, uv, 0.5);
    let extent = vec2<f32>(textureDimensions(tex));
    return sampled + leveled + loaded + vec4<f32>(compared) + vec4<f32>(extent, 0.0, 0.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let pose = poses[0];
    return sample_all(pos.xy, vec2<i32>(0, 0)) + pose[0];
}
"#;
    let bytes = emit_ok(source);
    for opcode in [
        86,  // OpSampledImage
        87,  // OpImageSampleImplicitLod
        88,  // OpImageSampleExplicitLod
        89,  // OpImageSampleDrefImplicitLod
        95,  // OpImageFetch
        103, // OpImageQuerySizeLod
        65,  // OpAccessChain (the storage read)
        61,  // OpLoad
    ] {
        assert!(has_opcode(&bytes, opcode), "missing opcode {opcode}");
    }
}

#[test]
fn every_vertex_position_output_carries_the_coordinate_epilogue() {
    let mut vertex_modules = 0usize;
    let mut fragment_only_modules = 0usize;
    for (label, source) in corpus() {
        let module = engine_wgslc::parse_with_name(&label, &source).unwrap();
        let bytes = engine_wgslc::emit(&module, &source).unwrap();
        let has_vertex = module
            .entry_points
            .iter()
            .any(|entry| entry.stage == ShaderStage::Vertex);
        if has_vertex {
            vertex_modules += 1;
            assert!(negates_position_y(&bytes), "{label}: missing Y-flip");
        } else {
            fragment_only_modules += 1;
            assert!(!negates_position_y(&bytes), "{label}: unexpected Y-flip");
        }
    }
    assert!(vertex_modules >= 18, "the corpus has vertex stages");
    assert!(fragment_only_modules >= 2, "the direct fragment modules");
}

#[test]
fn the_binding_map_aliases_texture_and_sampler_to_one_descriptor() {
    let source = compose("lit_scene.wgsl");
    let module = engine_wgslc::parse(&source).unwrap();
    let bytes = engine_wgslc::emit(&module, &source).unwrap();
    let names = named_ids(&bytes);
    let id_of = |name: &str| {
        names
            .iter()
            .find(|(_, have)| have == name)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("missing OpName {name}"))
    };
    let bindings = decorated_bindings(&bytes);
    let binding_of = |id: u32| {
        bindings
            .iter()
            .find(|(target, _)| *target == id)
            .map(|(_, binding)| *binding)
            .unwrap_or_else(|| panic!("missing Binding for id {id}"))
    };
    assert_eq!(binding_of(id_of("albedo_tex")), 0);
    assert_eq!(binding_of(id_of("albedo_sampler")), 0);
    assert_eq!(binding_of(id_of("frame")), 2);
    assert_eq!(binding_of(id_of("material")), 3);
}

#[test]
fn nested_entry_structs_are_rebuilt_and_decomposed() {
    let source = r#"
struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) a: vec4<f32>,
    @location(1) b: vec2<f32>,
};
struct FragmentIn {
    @location(0) a: vec4<f32>,
    @location(1) b: vec2<f32>,
};
@vertex
fn vs(@location(0) p: vec3<f32>) -> VertexOut {
    var out: VertexOut;
    out.position = vec4<f32>(p, 1.0);
    out.a = vec4<f32>(p, 1.0);
    out.b = p.xy;
    return out;
}
@fragment
fn fs(inp: FragmentIn) -> @location(0) vec4<f32> {
    return inp.a + vec4<f32>(inp.b, 0.0, 1.0);
}
"#;
    let bytes = emit_ok(source);
    assert!(has_opcode(&bytes, 80), "struct inputs rebuilt");
    assert!(has_opcode(&bytes, 81), "struct outputs decomposed");
}
