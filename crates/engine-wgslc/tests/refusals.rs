//! Refusal law: every construct outside the measured subset, and every
//! malformed/type-error case, fails closed with a source location and
//! a stable rule name.

use engine_wgslc::CompileError;

fn error(source: &str) -> CompileError {
    engine_wgslc::parse(source).unwrap_err()
}

fn assert_rule(source: &str, expected: &str) {
    let error = error(source);
    assert_eq!(error.rule, expected, "{error}");
    assert!(error.line >= 1, "{error}");
    assert!(error.column >= 1, "{error}");
}

#[test]
fn absent_declarations_are_refused_by_name() {
    assert_rule("const x: f32 = 1.0;", "refuse/const");
    assert_rule("override x: f32 = 1.0;", "refuse/override");
    assert_rule("enable f16;", "refuse/enable");
    assert_rule(
        "diagnostic(off, derivative_uniformity);",
        "refuse/diagnostic",
    );
    assert_rule("alias T = f32;", "refuse/alias");
    assert_rule("const_assert true;", "refuse/const-assert");
    assert_rule(
        "@compute @workgroup_size(1) fn c() { return; }",
        "refuse/compute",
    );
}

#[test]
fn absent_control_flow_is_refused_by_name() {
    assert_rule(
        "fn f() { var x: i32 = 0; switch x { default: {} } }",
        "refuse/switch",
    );
    assert_rule("fn f() { loop { break; } }", "refuse/break");
    assert_rule("fn f() { loop { continue; } }", "refuse/continue");
    assert_rule("fn f() { loop { continuing { } } }", "refuse/continuing");
    assert_rule(
        "fn f() { var x: i32 = 0; x += 1; }",
        "refuse/compound-assignment",
    );
    assert_rule("fn f() { var x: i32 = 0; x++; }", "refuse/increment");
}

#[test]
fn absent_address_spaces_types_attributes_and_builtins_are_refused() {
    assert_rule(
        "@group(0) @binding(0) var<storage, read_write> x: array<f32>;",
        "refuse/address-space",
    );
    assert_rule(
        "@group(0) @binding(0) var<push_constant> x: f32;",
        "refuse/address-space",
    );
    assert_rule(
        "@group(0) @binding(0) var<workgroup> x: f32;",
        "refuse/address-space",
    );
    assert_rule("fn f(p: ptr<function, f32>) {}", "refuse/pointer");
    assert_rule(
        "@group(0) @binding(0) var t: texture_3d<f32>;",
        "refuse/texture-type",
    );
    assert_rule(
        "@vertex fn main(@interpolate(flat) @location(0) x: vec4<f32>) -> @builtin(position) vec4<f32> { return x; }",
        "refuse/attribute",
    );
    assert_rule(
        "@vertex fn main(@builtin(frag_coord) x: vec4<f32>) -> @builtin(position) vec4<f32> { return x; }",
        "refuse/builtin",
    );
    assert_rule(
        "fn f(x: f32) -> f32 { return sin(x); }",
        "refuse/builtin-function",
    );
    assert_rule(
        "fn f() { let x = textureStore; }",
        "type/unknown-identifier",
    );
    assert_rule(
        "@group(0) @binding(0) var t: texture_2d<f32>;
         @group(0) @binding(1) var s: sampler;
         fn f() { let x = textureGather(t, s, vec2<f32>(0.0)); }",
        "refuse/texture-builtin",
    );
}

#[test]
fn malformed_programs_refuse_with_a_parse_or_lex_rule() {
    assert_rule("fn f( {", "parse/expected-identifier");
    assert_rule("fn f() { let x = ; }", "parse/expected-expression");
    assert_rule("fn f() { let x = 1 }", "parse/expected-token");
    assert_rule("$", "lex/unexpected-char");
    assert_rule("/* unterminated", "lex/unterminated-block-comment");
}

#[test]
fn declaration_and_type_errors_refuse_with_a_type_rule() {
    assert_rule("struct S { a: f32, a: f32 };", "type/duplicate-member");
    assert_rule("struct S { x: S };", "type/recursive-struct");
    assert_rule(
        "struct S { a: f32, data: array<f32>, b: f32 };",
        "type/runtime-array-placement",
    );
    assert_rule(
        "struct S { a: f32 }; struct S { b: f32 };",
        "type/duplicate-struct",
    );
    assert_rule(
        "fn f() -> f32 { return 1.0; } fn f() -> f32 { return 2.0; }",
        "type/duplicate-function",
    );
    assert_rule("fn f(a: f32, a: f32) {}", "type/duplicate-parameter");
    assert_rule("fn f() -> f32 { }", "type/missing-return");
    assert_rule("fn f() -> f32 { return 1u; }", "type/return-mismatch");
    assert_rule("fn f() { let x: f32 = 1u; }", "type/mismatch");
    assert_rule(
        "fn f() { let x: f32 = 1.0; let y: u32 = x; }",
        "type/mismatch",
    );
    assert_rule("fn f() { let x = 1; x = 2; }", "type/assignment-target");
    assert_rule(
        "fn f() { let x: f32 = 1.0; x.foo = 1.0; }",
        "type/member-base",
    );
    assert_rule(
        "fn f() { var v: vec2<f32>; v.z = 1.0; }",
        "type/invalid-swizzle",
    );
    assert_rule(
        "fn f() { var v: vec2<f32>; v.xx = vec2<f32>(1.0, 2.0); }",
        "type/assignment-target",
    );
    assert_rule(
        "fn f() { let a = array<f32, 2>(1.0, 2u); }",
        "type/constructor-argument",
    );
    assert_rule(
        "fn f() { let x: f32 = 1.0; let y = x[0]; }",
        "type/index-base",
    );
    assert_rule(
        "fn f() { let x: f32 = 1.0; let y = x + 1u; }",
        "type/binary-operands",
    );
    assert_rule(
        "fn f() { let x = vec2<f32>(1.0, 2.0, 3.0); }",
        "type/constructor-arity",
    );
    assert_rule(
        "fn f() { let x = vec2<f32>(1.0, true); }",
        "type/constructor-argument",
    );
    assert_rule(
        "fn f() { let x = vec2<f32>(1.0); let y = x.xyz; }",
        "type/invalid-swizzle",
    );
    assert_rule(
        "fn f() { let x = vec2<f32>(1.0); let y = x.xg; }",
        "type/invalid-swizzle",
    );
    assert_rule("fn f() { let x = 1.0 + true; }", "type/binary-operands");
    assert_rule("fn f() { let x = -1u; }", "type/unary-operand");
    assert_rule("fn f() { let x = !1; }", "type/unary-operand");
    assert_rule("fn f() { let x = ~1.0; }", "type/unary-operand");
    assert_rule(
        "fn f() { let x = 1; let x = 2; }",
        "type/duplicate-variable",
    );
    assert_rule("fn f() { let x = f32(true); }", "type/constructor-argument");
    assert_rule("fn f() { let x = missing; }", "type/unknown-identifier");
    assert_rule(
        "fn f() { let x = array<f32>(1.0); }",
        "type/constructor-arity",
    );
    assert_rule(
        "fn f() { let x = array<f32, 0>(1.0); }",
        "parse/array-count",
    );
    assert_rule(
        "fn f() -> f32 { return g(); } fn g() -> f32 { return f(); }",
        "call/recursion",
    );
    assert_rule(
        "fn f(m: mat4x4<f32>, v: vec4<i32>) -> vec4<f32> { return m * v; }",
        "type/binary-operands",
    );
    assert_rule(
        "struct Inner { data: array<f32>, }; struct Outer { inner: Inner, };",
        "type/runtime-array-placement",
    );
    assert_rule(
        "struct S { data: array<f32>, }; fn f(s: S) {}",
        "type/mismatch",
    );
}

#[test]
fn binding_errors_refuse_with_a_binding_rule() {
    assert_rule("@group(0) var<uniform> x: f32;", "binding/missing");
    assert_rule(
        "@group(0) @binding(0) var<uniform> a: f32;
         @group(0) @binding(0) var<uniform> b: f32;",
        "binding/duplicate",
    );
    assert_rule(
        "@group(0) @binding(0) var x: f32;",
        "binding/address-space-type",
    );
    assert_rule(
        "@group(0) @binding(0) var<uniform> t: texture_2d<f32>;",
        "binding/address-space-type",
    );
    assert_rule(
        "var<immediate> a: f32; var<immediate> b: f32;",
        "binding/multiple-immediate",
    );
    assert_rule(
        "@group(0) @binding(0) var<immediate> x: f32;",
        "binding/unexpected",
    );
}

#[test]
fn entry_point_errors_refuse_with_an_entry_rule() {
    assert_rule(
        "@vertex fn main() -> @location(0) vec4<f32> { return vec4<f32>(0.0); }",
        "entry/missing-position",
    );
    assert_rule(
        "@vertex fn main() -> @builtin(vertex_index) u32 { return 0u; }",
        "entry/builtin-stage",
    );
    assert_rule(
        "@fragment fn main() -> @builtin(position) vec4<f32> { return vec4<f32>(0.0); }",
        "entry/builtin-stage",
    );
    assert_rule(
        "@vertex fn main(@location(0) a: vec4<f32>, @location(0) b: vec4<f32>) -> @builtin(position) vec4<f32> { return a + b; }",
        "entry/duplicate-location",
    );
    assert_rule(
        "@vertex fn main(@location(0) a: bool) -> @builtin(position) vec4<f32> { return vec4<f32>(0.0); }",
        "entry/binding-type",
    );
    assert_rule(
        "struct Out { @location(0) a: vec4<f32>, b: vec4<f32>, };
         @vertex fn main() -> Out {
             var o: Out;
             o.a = vec4<f32>(0.0);
             o.b = vec4<f32>(0.0);
             return o;
         }",
        "entry/struct-binding",
    );
    assert_rule(
        "@vertex fn main() -> @invariant @location(0) vec4<f32> { return vec4<f32>(0.0); }",
        "entry/invariant-placement",
    );
    assert_rule(
        "@vertex fn main(@builtin(position) p: vec4<f32>) -> @builtin(position) vec4<f32> { return p; }",
        "entry/builtin-stage",
    );
    assert_rule(
        "@fragment fn main(@builtin(vertex_index) i: u32) -> @location(0) vec4<f32> { return vec4<f32>(f32(i)); }",
        "entry/builtin-stage",
    );
    assert_rule("fn f() { discard; }", "type/discard-stage");
}

#[test]
fn entry_struct_member_diagnostics_point_at_the_member() {
    let missing_binding = "struct Out {\n    @location(0) a: vec4<f32>,\n    b: vec4<f32>,\n};\n@vertex\nfn main() -> Out {\n    var o: Out;\n    return o;\n}\n";
    let missing_error = error(missing_binding);
    assert_eq!(
        missing_error.rule, "entry/struct-binding",
        "{missing_error}"
    );
    assert_eq!(
        (missing_error.line, missing_error.column),
        (3, 5),
        "{missing_error}"
    );

    let bad_type = "struct Out {\n    @location(0) a: mat4x4<f32>,\n};\n@vertex\nfn main() -> Out {\n    var o: Out;\n    return o;\n}\n";
    let type_error = error(bad_type);
    assert_eq!(type_error.rule, "entry/binding-type", "{type_error}");
    assert_eq!((type_error.line, type_error.column), (2, 5), "{type_error}");
}

#[test]
fn errors_name_the_file_and_the_source_line() {
    let error = engine_wgslc::parse_with_name("sample.wgsl", "fn f() {\n  let x: f32 = 1u;\n}\n")
        .unwrap_err();
    assert_eq!(error.file, "sample.wgsl");
    assert_eq!(error.line, 2);
    assert!(error.column > 1);

    let error = engine_wgslc::parse("fn f() {\n  switch x {}\n}").unwrap_err();
    assert_eq!(error.rule, "refuse/switch");
    assert_eq!((error.line, error.column), (2, 3));
}

/// (E6-5, the #290 review's tracked item) Integer `/` and `%` refuse
/// at EMISSION with a located rule — the corpus never reaches them,
/// and naga's own shape wraps them in synthesized helper functions
/// (`naga_div`/`naga_mod`) that are outside the mapped surface. This
/// witness pins the refusal so a silent `OpSDiv`/`OpUDiv`/`OpSRem`
/// emission cannot regress in unnoticed: an integer divide that
/// starts emitting plain SPIR-V division changes semantics on the
/// min/max clamp contract and must be a reviewed decision, never an
/// accident.
#[test]
fn integer_division_and_remainder_refuse_at_emission() {
    let source = "fn f(a: i32, b: i32) -> i32 {\n    return a / b;\n}\n";
    let module = engine_wgslc::parse(source).expect("the frontend accepts integer division");
    let error = engine_wgslc::emit(&module, source)
        .expect_err("integer division must refuse at emission, not emit OpSDiv");
    assert_eq!(error.rule, "emit/invalid-ir", "{error}");
    assert!(
        error.message.contains("integer division"),
        "the refusal names the construct: {error}"
    );

    let source = "fn f(a: u32, b: u32) -> u32 {\n    return a % b;\n}\n";
    let module = engine_wgslc::parse(source).expect("the frontend accepts integer remainder");
    let error = engine_wgslc::emit(&module, source)
        .expect_err("integer remainder must refuse at emission, not emit OpSRem");
    assert_eq!(error.rule, "emit/invalid-ir", "{error}");
    assert!(
        error.message.contains("integer remainder"),
        "the refusal names the construct: {error}"
    );
}
