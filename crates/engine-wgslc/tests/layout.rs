//! E6-2 memory-layout rule battery.
//!
//! Each test names the layout invariant it protects: scalar/vector
//! alignment, matrix column strides, ArrayStride per class, nested
//! propagation, trailing rounding, and fail-closed malformed IR.

use engine_wgslc::Span;
use engine_wgslc::ir::*;
use engine_wgslc::layout::*;

fn module(source: &str) -> Module {
    engine_wgslc::parse(source).unwrap_or_else(|error| panic!("{error}"))
}

fn named_struct(module: &Module, name: &str) -> TypeId {
    module
        .types
        .iter()
        .enumerate()
        .find_map(|(index, ty)| match ty {
            Type::Struct(struct_ty) if struct_ty.name == name => Some(index as TypeId),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing struct {name}"))
}

fn member_ty(module: &Module, struct_ty: TypeId, name: &str) -> TypeId {
    match module.ty(struct_ty) {
        Type::Struct(struct_ty) => {
            struct_ty
                .members
                .iter()
                .find(|member| member.name == name)
                .unwrap_or_else(|| panic!("missing member {name}"))
                .ty
        }
        other => panic!("expected struct, got {other:?}"),
    }
}

fn struct_layout_for(module: &Module, name: &str, class: LayoutClass) -> StructLayout {
    struct_layout(module, named_struct(module, name), class)
        .unwrap_or_else(|error| panic!("{name} {class:?}: {error}"))
}

#[test]
fn scalar_and_vector_alignment_are_class_independent() {
    let module = module(
        r#"
struct S {
    b: bool,
    i: i32,
    u: u32,
    f: f32,
    v2: vec2<f32>,
    v3: vec3<f32>,
    v4: vec4<f32>,
};
"#,
    );
    let layout = struct_layout_for(&module, "S", LayoutClass::Storage);
    let expected = [
        ("b", 4, 4),
        ("i", 4, 4),
        ("u", 4, 4),
        ("f", 4, 4),
        ("v2", 8, 8),
        ("v3", 12, 16),
        ("v4", 16, 16),
    ];
    for (member, (name, size, alignment)) in layout.members.iter().zip(expected) {
        assert_eq!(member.name, name);
        assert_eq!((member.size, member.alignment), (size, alignment));
    }
    let vec3 = type_layout(
        &module,
        member_ty(&module, named_struct(&module, "S"), "v3"),
        LayoutClass::Storage,
    )
    .unwrap();
    assert_eq!(vec3.to_stride(), 16, "vec3's stride includes its padding");
}

#[test]
fn matrix_columns_use_the_class_array_stride_rule() {
    let module = module(
        r#"
struct S {
    m22: mat2x2<f32>,
    m23: mat2x3<f32>,
    m33: mat3x3<f32>,
    m44: mat4x4<f32>,
    m42: mat4x2<f32>,
};
"#,
    );
    let struct_ty = named_struct(&module, "S");
    let storage_expected = [
        ("m22", 16, 8, 8),
        ("m23", 32, 16, 16),
        ("m33", 48, 16, 16),
        ("m44", 64, 16, 16),
        ("m42", 32, 8, 8),
    ];
    for (name, size, alignment, column_stride) in storage_expected {
        let ty = member_ty(&module, struct_ty, name);
        for class in [LayoutClass::Storage, LayoutClass::Immediate] {
            let layout = matrix_layout(&module, ty, class).unwrap();
            assert_eq!(
                (layout.size, layout.alignment, layout.column_stride),
                (size, alignment, column_stride),
                "{name} {class:?}"
            );
        }
    }
    // WGSL 14.4 (the #284 review's MEDIUM correction): a matrix's
    // alignment is its column vector's own alignment — vec2's 8 for the
    // two-row matrices, 16 for three/four-row — with the stride
    // roundUp(align, size). Address-space independent.
    for (name, size, alignment, column_stride) in [
        ("m22", 16, 8, 8),
        ("m23", 32, 16, 16),
        ("m33", 48, 16, 16),
        ("m44", 64, 16, 16),
        ("m42", 32, 8, 8),
    ] {
        let layout = matrix_layout(
            &module,
            member_ty(&module, struct_ty, name),
            LayoutClass::Uniform,
        )
        .unwrap();
        assert_eq!(
            (layout.size, layout.alignment, layout.column_stride),
            (size, alignment, column_stride),
            "{name} uniform"
        );
    }
}

#[test]
fn array_strides_follow_the_storage_class() {
    let module = module(
        r#"
struct S {
    scalars: array<f32, 4>,
    vectors: array<vec3<f32>, 3>,
    matrices: array<mat4x4<f32>, 2>,
    runtime: array<f32>,
};
"#,
    );
    let struct_ty = named_struct(&module, "S");
    let scalars = member_ty(&module, struct_ty, "scalars");
    let storage = array_layout(&module, scalars, LayoutClass::Storage).unwrap();
    assert_eq!(
        (
            storage.size,
            storage.alignment,
            storage.stride,
            storage.count
        ),
        (16, 4, 4, Some(4))
    );
    let immediate = array_layout(&module, scalars, LayoutClass::Immediate).unwrap();
    assert_eq!(immediate, storage, "immediate uses the std430-shaped rules");
    let uniform = array_layout(&module, scalars, LayoutClass::Uniform).unwrap();
    // WGSL 14.4: no std140 array re-rounding — the uniform array's
    // layout is IDENTICAL to storage (address-space independent).
    assert_eq!(uniform, storage, "uniform uses the same rules as storage");

    let vectors = member_ty(&module, struct_ty, "vectors");
    for class in [
        LayoutClass::Storage,
        LayoutClass::Immediate,
        LayoutClass::Uniform,
    ] {
        let layout = array_layout(&module, vectors, class).unwrap();
        assert_eq!(
            (layout.size, layout.alignment, layout.stride),
            (48, 16, 16),
            "vec3 arrays already have 16-byte elements ({class:?})"
        );
    }

    let matrices = member_ty(&module, struct_ty, "matrices");
    for class in [
        LayoutClass::Storage,
        LayoutClass::Immediate,
        LayoutClass::Uniform,
    ] {
        let layout = array_layout(&module, matrices, class).unwrap();
        assert_eq!(
            (layout.size, layout.alignment, layout.stride),
            (128, 16, 64),
            "mat4x4 arrays have a 64-byte stride ({class:?})"
        );
    }

    let runtime = member_ty(&module, struct_ty, "runtime");
    let runtime_storage = array_layout(&module, runtime, LayoutClass::Storage).unwrap();
    assert_eq!(runtime_storage.count, None);
    assert_eq!(runtime_storage.stride, 4);
    assert_eq!(runtime_storage.size, 4, "nominal one-element table size");
    for class in [LayoutClass::Uniform, LayoutClass::Immediate] {
        assert_eq!(
            array_layout(&module, runtime, class),
            Err(LayoutError::RuntimeArrayRequiresStorage(runtime))
        );
    }
}

#[test]
fn nested_structs_propagate_offsets_alignment_and_rounding() {
    let module = module(
        r#"
struct ScalarPair { a: f32, b: f32, };
struct Vec3Tail { v: vec3<f32>, tail: f32, };
struct Nested { head: f32, inner: ScalarPair, tail: f32, };
struct AlignedInner { v: vec4<f32>, };
struct AlignedOuter { head: f32, inner: AlignedInner, tail: f32, };
"#,
    );

    let scalar_pair = struct_layout_for(&module, "ScalarPair", LayoutClass::Storage);
    assert_eq!((scalar_pair.size, scalar_pair.alignment), (8, 4));
    assert_eq!(
        scalar_pair
            .members
            .iter()
            .map(|member| member.offset)
            .collect::<Vec<_>>(),
        vec![0, 4]
    );
    let uniform_pair = struct_layout_for(&module, "ScalarPair", LayoutClass::Uniform);
    // WGSL 14.4: no std140 struct re-rounding — identical to storage.
    let storage_pair = struct_layout_for(&module, "ScalarPair", LayoutClass::Storage);
    assert_eq!(
        uniform_pair, storage_pair,
        "uniform uses the same rules as storage (address-space independent)"
    );

    let vec3_tail = struct_layout_for(&module, "Vec3Tail", LayoutClass::Storage);
    assert_eq!((vec3_tail.size, vec3_tail.alignment), (16, 16));
    assert_eq!(
        vec3_tail
            .members
            .iter()
            .map(|member| (member.offset, member.size))
            .collect::<Vec<_>>(),
        vec![(0, 12), (12, 4)],
        "the tail packs into vec3's trailing four bytes"
    );

    let nested = struct_layout_for(&module, "Nested", LayoutClass::Storage);
    assert_eq!((nested.size, nested.alignment), (16, 4));
    assert_eq!(
        nested
            .members
            .iter()
            .map(|member| member.offset)
            .collect::<Vec<_>>(),
        vec![0, 4, 12],
        "std430 keeps the nested struct at its natural offset"
    );
    let uniform_nested = struct_layout_for(&module, "Nested", LayoutClass::Uniform);
    // WGSL 14.4: the nested struct keeps its NATURAL alignment (4) —
    // no std140 base re-rounding; identical to storage.
    assert_eq!((uniform_nested.size, uniform_nested.alignment), (16, 4));
    assert_eq!(
        uniform_nested
            .members
            .iter()
            .map(|member| member.offset)
            .collect::<Vec<_>>(),
        vec![0, 4, 12],
        "the nested struct sits at its natural offset in every class"
    );

    for class in [LayoutClass::Storage, LayoutClass::Uniform] {
        let outer = struct_layout_for(&module, "AlignedOuter", class);
        assert_eq!((outer.size, outer.alignment), (48, 16), "{class:?}");
        assert_eq!(
            outer
                .members
                .iter()
                .map(|member| member.offset)
                .collect::<Vec<_>>(),
            vec![0, 16, 32],
            "an already-16-aligned nested struct has the same offsets in both classes"
        );
    }
}

#[test]
fn malformed_ir_fails_closed() {
    assert_eq!(
        type_layout(&Module::default(), 0, LayoutClass::Storage),
        Err(LayoutError::InvalidType(0))
    );

    let mut void_module = Module::default();
    void_module.types.push(Type::Void);
    assert_eq!(
        type_layout(&void_module, 0, LayoutClass::Storage),
        Err(LayoutError::UnsupportedType(0))
    );

    let mut zero_array = Module::default();
    zero_array.types.push(Type::F32);
    zero_array.types.push(Type::Array {
        element: 0,
        count: 0,
    });
    assert_eq!(
        type_layout(&zero_array, 1, LayoutClass::Storage),
        Err(LayoutError::InvalidArrayCount(1))
    );

    let mut recursive_array = Module::default();
    recursive_array.types.push(Type::Array {
        element: 0,
        count: 2,
    });
    assert_eq!(
        type_layout(&recursive_array, 0, LayoutClass::Storage),
        Err(LayoutError::RecursiveType(0))
    );

    let mut overflow_array = Module::default();
    overflow_array.types.push(Type::F32);
    overflow_array.types.push(Type::Array {
        element: 0,
        count: u32::MAX,
    });
    assert_eq!(
        type_layout(&overflow_array, 1, LayoutClass::Storage),
        Err(LayoutError::SizeOverflow)
    );

    let mut empty_struct = Module::default();
    empty_struct.types.push(Type::Struct(StructType {
        name: "Empty".to_string(),
        members: Vec::new(),
    }));
    assert_eq!(
        type_layout(&empty_struct, 0, LayoutClass::Storage),
        Err(LayoutError::EmptyStruct(0))
    );

    let mut bad_matrix = Module::default();
    bad_matrix.types.push(Type::Matrix {
        columns: VectorSize::Two,
        rows: VectorSize::Two,
        scalar: ScalarType::I32,
    });
    assert_eq!(
        type_layout(&bad_matrix, 0, LayoutClass::Storage),
        Err(LayoutError::InvalidMatrixScalar {
            ty: 0,
            scalar: ScalarType::I32
        })
    );

    let mut runtime_module = Module::default();
    runtime_module.types.push(Type::F32);
    runtime_module.types.push(Type::RuntimeArray { element: 0 });
    runtime_module.types.push(Type::Struct(StructType {
        name: "Bad".to_string(),
        members: vec![
            StructMember {
                name: "head".to_string(),
                ty: 0,
                attrs: Vec::new(),
                span: Span::empty(0),
            },
            StructMember {
                name: "runtime".to_string(),
                ty: 1,
                attrs: Vec::new(),
                span: Span::empty(0),
            },
            StructMember {
                name: "tail".to_string(),
                ty: 0,
                attrs: Vec::new(),
                span: Span::empty(0),
            },
        ],
    }));
    assert_eq!(
        struct_layout(&runtime_module, 2, LayoutClass::Storage),
        Err(LayoutError::RuntimeArrayPlacement { ty: 2, member: 1 })
    );

    let mut nested_runtime = Module::default();
    nested_runtime.types.push(Type::F32);
    nested_runtime.types.push(Type::RuntimeArray { element: 0 });
    nested_runtime.types.push(Type::Struct(StructType {
        name: "Inner".to_string(),
        members: vec![StructMember {
            name: "data".to_string(),
            ty: 1,
            attrs: Vec::new(),
            span: Span::empty(0),
        }],
    }));
    nested_runtime.types.push(Type::Struct(StructType {
        name: "Outer".to_string(),
        members: vec![StructMember {
            name: "inner".to_string(),
            ty: 2,
            attrs: Vec::new(),
            span: Span::empty(0),
        }],
    }));
    assert_eq!(
        struct_layout(&nested_runtime, 3, LayoutClass::Storage),
        Err(LayoutError::RuntimeArrayPlacement { ty: 3, member: 0 })
    );
}

#[test]
fn repeated_calculation_is_deterministic() {
    let source = r#"
struct Inner { a: f32, values: array<vec3<f32>, 4>, };
struct Outer { head: vec4<f32>, inner: Inner, tail: f32, };
"#;
    let first = module(source);
    let second = module(source);
    for class in [
        LayoutClass::Uniform,
        LayoutClass::Storage,
        LayoutClass::Immediate,
    ] {
        for name in ["Inner", "Outer"] {
            assert_eq!(
                struct_layout_for(&first, name, class),
                struct_layout_for(&second, name, class),
                "{name} {class:?} must be a pure function of the IR"
            );
        }
    }
}
