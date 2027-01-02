//! Check the typed WGSL guards and numeric plane invariants independently of
//! emitted byte pins. Invalid float-to-int conversions cannot be diagnosed
//! from a depth image alone.
use engine_wgslc::ir::{
    BinaryOp, BuiltinFunction, Expr, ExprKind, Function, Module, ScalarType, Stmt, Type, UnaryOp,
};

const INPUTS: [&str; 8] = ["xx", "yy", "zz", "nn", "nz", "xy", "xz", "yz"];

struct Sample {
    clip: [f32; 4],
    dots: [f32; 8],
    scaled: [f32; 2],
    shift: [f32; 2],
    snapped: [f32; 2],
    delta: [f32; 2],
    steps: f32,
    nx: f32,
    ny: f32,
    dz: f32,
    depth: f32,
}

enum Operand {
    Scalar(f32),
    Vector(Vec<f32>),
}

fn flag(value: bool) -> f32 {
    if value { 1.0 } else { 0.0 }
}

fn local_name(f: &Function, id: u32) -> &str {
    &f.locals[id as usize].name
}

fn param_name<'a>(f: &'a Function, expr: &Expr) -> &'a str {
    let ExprKind::Param(index) = expr.kind else {
        panic!("expected a function parameter")
    };
    &f.params[index as usize].name
}

fn value_name<'a>(f: &'a Function, expr: &Expr) -> &'a str {
    match expr.kind {
        ExprKind::Local(id) => local_name(f, id),
        ExprKind::Param(_) => param_name(f, expr),
        _ => panic!("expected a named value"),
    }
}

fn init_named<'a>(f: &Function, body: &'a [Stmt], name: &str) -> &'a Expr {
    body.iter()
        .find_map(|stmt| match stmt {
            Stmt::Let { local, init, .. } if local_name(f, *local) == name => Some(init),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {name} initializer"))
}

fn returned(f: &Function) -> &Expr {
    let Some(Stmt::Return {
        value: Some(expr), ..
    }) = f.body.last()
    else {
        panic!("missing return from {}", f.name)
    };
    expr
}

fn assert_local(f: &Function, expr: &Expr, name: &str) {
    assert!(
        matches!(expr.kind, ExprKind::Local(id) if local_name(f, id) == name),
        "expected local {name}"
    );
}

impl Sample {
    fn valid() -> Self {
        Self {
            clip: [-0.25, 0.5, 0.75, 1.0],
            dots: [1., 1., 1., 1., -0.5, 0., 0., 0.],
            scaled: [0.; 2],
            shift: [0.; 2],
            snapped: [0.; 2],
            delta: [0.; 2],
            steps: 131072.0,
            nx: 0.,
            ny: 0.,
            dz: 0.,
            depth: 0.75,
        }
    }

    fn dot(&self, f: &Function, left: &Expr, right: &Expr) -> f32 {
        match (value_name(f, left), value_name(f, right)) {
            ("x", "x") => self.dots[0],
            ("y", "y") => self.dots[1],
            ("z", "z") => self.dots[2],
            ("n", "n") => self.dots[3],
            ("n", "z") | ("z", "n") => self.dots[4],
            ("x", "y") | ("y", "x") => self.dots[5],
            ("x", "z") | ("z", "x") => self.dots[6],
            ("y", "z") | ("z", "y") => self.dots[7],
            ("n", "x") | ("x", "n") => self.nx,
            ("n", "y") | ("y", "n") => self.ny,
            other => panic!("unexpected dot operands {other:?}"),
        }
    }

    fn scalar(&self, f: &Function, expr: &Expr) -> f32 {
        match &expr.kind {
            ExprKind::Float(value) => *value,
            ExprKind::Local(id) => match local_name(f, *id) {
                "dz" => self.dz,
                "depth" => self.depth,
                "steps" => self.steps,
                name => self.dots[INPUTS.iter().position(|input| *input == name).unwrap()],
            },
            ExprKind::Swizzle { base, components } => {
                let ExprKind::Local(id) = base.kind else {
                    panic!("expected a named vector")
                };
                let values: &[f32] = match local_name(f, id) {
                    "clip" => &self.clip,
                    "scaled" => &self.scaled,
                    "shift" => &self.shift,
                    "snapped" => &self.snapped,
                    "delta" => &self.delta,
                    other => panic!("unexpected swizzle base {other}"),
                };
                values[components[0] as usize]
            }
            ExprKind::Builtin {
                function: BuiltinFunction::Abs,
                args,
            } => self.scalar(f, &args[0]).abs(),
            ExprKind::Builtin {
                function: BuiltinFunction::Dot,
                args,
            } => self.dot(f, &args[0], &args[1]),
            ExprKind::Builtin {
                function: BuiltinFunction::Select,
                args,
            } => {
                if self.scalar(f, &args[2]) != 0.0 {
                    self.scalar(f, &args[1])
                } else {
                    self.scalar(f, &args[0])
                }
            }
            ExprKind::Unary {
                op: UnaryOp::Neg,
                expr,
            } => -self.scalar(f, expr),
            ExprKind::Binary { op, left, right } => {
                let left = self.scalar(f, left);
                let right = self.scalar(f, right);
                match op {
                    BinaryOp::Add => left + right,
                    BinaryOp::Sub => left - right,
                    BinaryOp::Mul => left * right,
                    BinaryOp::Div => left / right,
                    BinaryOp::Equal => flag(left == right),
                    BinaryOp::NotEqual => flag(left != right),
                    BinaryOp::Less => flag(left < right),
                    BinaryOp::LessEqual => flag(left <= right),
                    BinaryOp::Greater => flag(left > right),
                    BinaryOp::GreaterEqual => flag(left >= right),
                    other => panic!("unexpected scalar operator {other:?}"),
                }
            }
            other => panic!("unexpected shadow guard operand {other:?}"),
        }
    }

    fn operand(&self, module: &Module, f: &Function, expr: &Expr) -> Operand {
        match module.ty(expr.ty) {
            Type::Vector { .. } => Operand::Vector(self.vector(module, f, expr)),
            _ => Operand::Scalar(self.scalar(f, expr)),
        }
    }

    fn binary_values(&self, op: BinaryOp, left: Operand, right: Operand) -> Operand {
        fn apply(op: BinaryOp, left: f32, right: f32) -> f32 {
            match op {
                BinaryOp::Add => left + right,
                BinaryOp::Sub => left - right,
                BinaryOp::Mul => left * right,
                BinaryOp::Div => left / right,
                other => panic!("unexpected vector operator {other:?}"),
            }
        }
        match (left, right) {
            (Operand::Scalar(left), Operand::Scalar(right)) => {
                Operand::Scalar(apply(op, left, right))
            }
            (Operand::Vector(left), Operand::Scalar(right)) => Operand::Vector(
                left.into_iter()
                    .map(|value| apply(op, value, right))
                    .collect(),
            ),
            (Operand::Scalar(left), Operand::Vector(right)) => Operand::Vector(
                right
                    .into_iter()
                    .map(|value| apply(op, left, value))
                    .collect(),
            ),
            (Operand::Vector(left), Operand::Vector(right)) => {
                assert_eq!(left.len(), right.len());
                Operand::Vector(
                    left.into_iter()
                        .zip(right)
                        .map(|(left, right)| apply(op, left, right))
                        .collect(),
                )
            }
        }
    }

    fn vector(&self, module: &Module, f: &Function, expr: &Expr) -> Vec<f32> {
        match &expr.kind {
            ExprKind::Local(id) => match local_name(f, *id) {
                "clip" => self.clip.to_vec(),
                "scaled" => self.scaled.to_vec(),
                "shift" => self.shift.to_vec(),
                "snapped" => self.snapped.to_vec(),
                "delta" => self.delta.to_vec(),
                other => panic!("unexpected vector local {other}"),
            },
            ExprKind::Swizzle { base, components } => {
                let base = self.vector(module, f, base);
                components
                    .iter()
                    .map(|component| base[*component as usize])
                    .collect()
            }
            ExprKind::Construct { args } => {
                let mut values = Vec::new();
                for arg in args {
                    match self.operand(module, f, arg) {
                        Operand::Scalar(value) => values.push(value),
                        Operand::Vector(arg) => values.extend(arg),
                    }
                }
                let scalar = match module.ty(expr.ty) {
                    Type::Vector { scalar, .. } => scalar,
                    other => panic!("expected a vector constructor, got {other:?}"),
                };
                values
                    .into_iter()
                    .map(|value| match scalar {
                        ScalarType::I32 => value as i32 as f32,
                        ScalarType::U32 => value as u32 as f32,
                        _ => value,
                    })
                    .collect()
            }
            ExprKind::Binary { op, left, right } => {
                let left = self.operand(module, f, left);
                let right = self.operand(module, f, right);
                match self.binary_values(*op, left, right) {
                    Operand::Vector(values) => values,
                    Operand::Scalar(_) => panic!("expected a vector binary expression"),
                }
            }
            other => panic!("unexpected vector expression {other:?}"),
        }
    }

    fn pair(&self, module: &Module, f: &Function, expr: &Expr) -> [f32; 2] {
        let values = self.vector(module, f, expr);
        assert_eq!(values.len(), 2);
        [values[0], values[1]]
    }

    fn admitted(&self, f: &Function, expr: &Expr) -> bool {
        let ExprKind::Binary { op, left, right } = &expr.kind else {
            panic!("expected comparison")
        };
        match op {
            BinaryOp::LogicalAnd => self.admitted(f, left) && self.admitted(f, right),
            BinaryOp::Equal => self.scalar(f, left) == self.scalar(f, right),
            BinaryOp::LessEqual => self.scalar(f, left) <= self.scalar(f, right),
            BinaryOp::GreaterEqual => self.scalar(f, left) >= self.scalar(f, right),
            other => panic!("unexpected shadow guard operator {other:?}"),
        }
    }
}

fn snap(value: f32) -> f32 {
    const STEPS: f32 = 131072.0;
    let scaled = value * STEPS;
    let shift = if scaled >= 0.0 { 0.5 } else { -0.5 };
    ((scaled + shift) as i32) as f32 / STEPS
}

fn instanced_normal(
    f: &Function,
    init: &Expr,
    instance: [[f32; 4]; 4],
    normal: [f32; 3],
) -> [f32; 3] {
    let ExprKind::Binary {
        op: BinaryOp::Mul,
        left,
        right,
    } = &init.kind
    else {
        panic!("expected the instance-normal product")
    };
    assert_eq!(param_name(f, right), "normal");
    let ExprKind::Construct { args } = &left.kind else {
        panic!("expected the instance matrix constructor")
    };
    assert_eq!(args.len(), 3);
    let mut columns = [[0.0; 3]; 3];
    for (column, expr) in args.iter().enumerate() {
        let ExprKind::Swizzle { base, components } = &expr.kind else {
            panic!("expected an instance-column swizzle")
        };
        let name = param_name(f, base);
        let index = name
            .strip_prefix("i_col")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        assert_eq!(components, &[0, 1, 2]);
        for component in 0..3 {
            columns[column][component] = instance[index][component];
        }
    }
    let mut transformed = [0.0; 3];
    for row in 0..3 {
        for column in 0..3 {
            transformed[row] += columns[column][row] * normal[column];
        }
    }
    transformed
}

pub(super) fn check(module: &Module) {
    let (id, plane) = module
        .functions
        .iter()
        .enumerate()
        .find(|(_, f)| f.name == "plane_position")
        .unwrap();
    let vertex = module
        .functions
        .iter()
        .find(|f| f.name == "vs_main")
        .unwrap();
    assert!(
        matches!(returned(vertex).kind, ExprKind::Call { function, .. } if function as usize == id)
    );

    let [
        ..,
        Stmt::If {
            condition,
            accept,
            reject,
            ..
        },
        Stmt::Return {
            value: Some(fallback),
            ..
        },
    ] = plane.body.as_slice()
    else {
        panic!("missing guarded projection and fallback")
    };
    assert!(reject.is_empty());
    assert_local(plane, fallback, "clip");
    for name in [
        "steps", "scaled", "shift", "snapped", "delta", "dz", "depth",
    ] {
        init_named(plane, accept, name);
    }
    let Some(Stmt::If {
        condition: inner_condition,
        accept: inner_accept,
        reject: inner_reject,
        ..
    }) = accept.iter().find(|stmt| matches!(stmt, Stmt::If { .. }))
    else {
        panic!("missing corrected-depth guard")
    };
    assert!(inner_reject.is_empty());
    let ExprKind::Construct { args } = &returned_from(inner_accept).kind else {
        panic!("expected the corrected position constructor")
    };
    assert_eq!(args.len(), 3);
    assert_local(plane, &args[0], "snapped");
    assert_local(plane, &args[1], "depth");
    assert!(
        matches!(&args[2].kind, ExprKind::Swizzle { base, components }
        if matches!(base.kind, ExprKind::Local(id) if local_name(plane, id) == "clip")
            && components.as_slice() == [3])
    );

    let valid = Sample::valid;
    assert!(valid().admitted(plane, condition));
    for i in 0..12 {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
            let mut sample = valid();
            *sample
                .clip
                .iter_mut()
                .chain(&mut sample.dots)
                .nth(i)
                .unwrap() = bad;
            assert!(
                !sample.admitted(plane, condition),
                "invalid input {i}: {bad}"
            );
        }
    }
    for (i, name) in INPUTS.iter().enumerate() {
        let mut sample = valid();
        sample.dots[i] = if i < 5 { 0. } else { 1. };
        assert!(!sample.admitted(plane, condition), "degenerate {name}");
    }
    for clip in [[-2., 2., 0., 1.], [2., -2., 1., 1.]] {
        assert!(Sample { clip, ..valid() }.admitted(plane, condition));
    }
    for clip in [
        [3., 0., 0., 1.],
        [0., -3., 0., 1.],
        [0., 0., 0., 0.],
        [0., 0., 1.1, 1.],
    ] {
        assert!(!Sample { clip, ..valid() }.admitted(plane, condition));
    }

    for (dz, depth, expected) in [
        (0.0, 0.0, true),
        (0.0, 1.0, true),
        (0.00001, 0.5, true),
        (0.000010001, 0.5, false),
        (f32::NAN, 0.5, false),
        (f32::INFINITY, 0.5, false),
        (0.0, f32::NAN, false),
        (0.0, -0.01, false),
        (0.0, 1.01, false),
    ] {
        let sample = Sample {
            dz,
            depth,
            ..valid()
        };
        assert_eq!(sample.admitted(plane, inner_condition), expected);
    }

    let dz_init = init_named(plane, accept, "dz");
    let depth_init = init_named(plane, accept, "depth");
    let corrected_init = returned_from(inner_accept);
    let mut math = valid();
    math.clip = [0.2500017, -0.4999931, 0.75, 1.0];
    math.steps = math.scalar(plane, init_named(plane, accept, "steps"));
    assert_eq!(
        math.steps, 131072.0,
        "the shader changed the independent grid contract"
    );
    math.scaled = math.pair(module, plane, init_named(plane, accept, "scaled"));
    math.shift = math.pair(module, plane, init_named(plane, accept, "shift"));
    math.snapped = math.pair(module, plane, init_named(plane, accept, "snapped"));
    math.delta = math.pair(module, plane, init_named(plane, accept, "delta"));
    let expected_snapped = [snap(math.clip[0]), snap(math.clip[1])];
    let expected_shift = [
        if math.scaled[0] >= 0.0 { 0.5 } else { -0.5 },
        if math.scaled[1] >= 0.0 { 0.5 } else { -0.5 },
    ];
    assert_eq!(math.shift, expected_shift);
    for (component, expected) in expected_snapped.iter().enumerate() {
        assert!((math.scaled[component] - math.clip[component] * math.steps).abs() < 1e-12);
        assert!((math.snapped[component] - expected).abs() < 1e-12);
        assert!((math.delta[component] - (expected - math.clip[component])).abs() < 1e-12);
    }
    assert!(math.delta.iter().any(|value| *value != 0.0));
    math.nx = 0.25;
    math.ny = 0.5;
    math.dots[4] = 1.0;
    let expected_dz = (math.delta[0] * math.nx / math.dots[0]
        + math.delta[1] * math.ny / math.dots[1])
        * math.dots[2]
        / math.dots[4];
    let dz = math.scalar(plane, dz_init);
    assert!(
        dz != 0.0,
        "the off-grid fixture must exercise a nonzero correction"
    );
    assert!((dz - expected_dz).abs() < 1e-12);
    math.dz = dz;
    let depth = math.scalar(plane, depth_init);
    assert!((depth - (math.clip[2] - expected_dz)).abs() < 1e-12);
    math.depth = depth;
    assert!(
        Sample {
            dz,
            depth,
            ..valid()
        }
        .admitted(plane, inner_condition)
    );
    let corrected = math.vector(module, plane, corrected_init);
    let expected = [math.snapped[0], math.snapped[1], depth, math.clip[3]];
    assert_eq!(corrected.len(), expected.len());
    for (index, (actual, expected)) in corrected.iter().zip(expected).enumerate() {
        assert!(
            (*actual - expected).abs() < 1e-12,
            "corrected component {index}: actual {actual:?}, expected {expected:?}; \
             snapped={:?}, delta={:?}, dz={dz:?}, depth={depth:?}",
            math.snapped,
            math.delta,
        );
    }

    math.nx *= 10.0;
    math.ny *= 10.0;
    math.dots[4] *= 10.0;
    let scaled_dz = math.scalar(plane, dz_init);
    assert!(
        (scaled_dz - dz).abs() < 1e-12,
        "uniform normal scale changed dz"
    );

    if module.file.ends_with("shadow_depth_instanced.wgsl") {
        let instance = [
            [0.0, 2.0, 0.0, 0.0],
            [-2.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 2.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let transformed = instanced_normal(
            vertex,
            init_named(vertex, &vertex.body, "n"),
            instance,
            [1.0, 1.0, 1.0],
        );
        assert_eq!(transformed, [-2.0, 2.0, 2.0]);
        let mut math = valid();
        math.delta = [0.000001, -0.000002];
        math.nx = transformed[0];
        math.ny = transformed[1];
        math.dots[4] = transformed[2];
        let baseline = math.scalar(plane, dz_init);
        assert!(baseline != 0.0);
        math.nx *= 3.0;
        math.ny *= 3.0;
        math.dots[4] *= 3.0;
        let scaled = math.scalar(plane, dz_init);
        assert!((scaled - baseline).abs() < 1e-12);
    }

    if let Some((world_id, world)) = module
        .functions
        .iter()
        .enumerate()
        .find(|(_, f)| f.name == "vs_world")
    {
        assert!(
            module
                .entry_points
                .iter()
                .any(|entry| { entry.name == "vs_world" && entry.function as usize == world_id })
        );
        let ExprKind::Binary {
            op: BinaryOp::Mul,
            left,
            right,
        } = &returned(world).kind
        else {
            panic!("the position-only world path must remain a direct projection")
        };
        let ExprKind::Member { base, member } = &left.kind else {
            panic!("expected the light-matrix member")
        };
        let ExprKind::Global(global) = base.kind else {
            panic!("expected the light global")
        };
        let (light_id, light) = module.global_named("light").unwrap();
        assert_eq!(global, light_id);
        let (expected_member, _) = module.struct_member(light.ty, "light_view_proj").unwrap();
        assert_eq!(*member, expected_member);
        let ExprKind::Construct { args } = &right.kind else {
            panic!("expected the world-position constructor")
        };
        assert_eq!(args.len(), 2);
        assert_eq!(param_name(world, &args[0]), "pos");
        assert!(matches!(args[1].kind, ExprKind::Float(value) if value == 1.0));
    }
}

fn returned_from(body: &[Stmt]) -> &Expr {
    body.iter()
        .find_map(|stmt| match stmt {
            Stmt::Return {
                value: Some(expr), ..
            } => Some(expr),
            _ => None,
        })
        .expect("missing corrected-position return")
}
