//! The per-function virtual naga IR (E6-4).
//!
//! Byte-identity with naga's SPIR-V writer is easiest to see — and hardest
//! to break — when this crate's emitter consumes the same intermediate
//! shapes naga's own back end does. This module lowers one function of the
//! E6-1 typed IR into those shapes:
//!
//! - an expression **arena** in naga's lowering order (one entry per
//!   source occurrence, `let` bindings shared like naga's named
//!   expressions), with every WGSL const expression **folded** the way
//!   naga's `ConstantEvaluator` folds it at lowering time (in runtime
//!   functions too: `1.0 / 2.4` becomes a single `f32` literal, a const
//!   swizzle becomes a `Compose`, and the operands folded away are left
//!   unreferenced so the writer never emits their constants);
//! - the statement forms naga's front end produces: `Emit` ranges, `Block`
//!   scopes (real SPIR-V blocks), the `&&`/`||` short-circuit shape (an
//!   unnamed boolean local + an `If` + stores), `while`/`for` as `Loop`
//!   with a leading `If`/`Break` and a trailing `continuing` update, and
//!   `var` initializers hoisted into the `OpVariable` init when they are
//!   const and not inside a loop;
//! - the local-variable **arena** (only `var`s and the synthesized
//!   short-circuit temporaries; `let`s are plain expressions) whose index
//!   order drives the hash-brown serialization order.
//!
//! Expressions that naga lowers into statements of the current block —
//! user calls and the short-circuit operators — are pushed into the
//! innermost statement sink, exactly where naga's front end puts them.
//! Everything outside the mapped surface fails closed.

use crate::error::{CompileError, Span};
use crate::ir::{
    AddressSpace, BOOL_TYPE, BinaryOp, BuiltinFunction, Expr, ExprKind, FunctionId, Local, Module,
    ScalarType, Stmt, Type, TypeId, UnaryOp, VOID_TYPE, VectorSize,
};

pub(super) type VExprId = u32;

/// A folded literal value (naga `Literal`, 32-bit surface).
#[derive(Clone, Copy, Debug)]
pub(super) enum Lit {
    Bool(bool),
    I32(i32),
    U32(u32),
    F32(f32),
}

impl PartialEq for Lit {
    /// f32 compares by bits: the constant cache keys on the exact value.
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::I32(a), Self::I32(b)) => a == b,
            (Self::U32(a), Self::U32(b)) => a == b,
            (Self::F32(a), Self::F32(b)) => a.to_bits() == b.to_bits(),
            _ => false,
        }
    }
}

impl Eq for Lit {}

impl Lit {
    pub(super) fn scalar(self) -> ScalarType {
        match self {
            Self::Bool(_) => ScalarType::Bool,
            Self::I32(_) => ScalarType::I32,
            Self::U32(_) => ScalarType::U32,
            Self::F32(_) => ScalarType::F32,
        }
    }
}

/// The scalar kind of an `As` conversion target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CastKind {
    Bool,
    Sint,
    Uint,
    Float,
}

impl CastKind {
    fn of(scalar: ScalarType) -> Self {
        match scalar {
            ScalarType::Bool => Self::Bool,
            ScalarType::I32 => Self::Sint,
            ScalarType::U32 => Self::Uint,
            ScalarType::F32 => Self::Float,
        }
    }
}

/// The texture-sample level mode (naga `SampleLevel`).
#[derive(Clone, Copy, Debug)]
pub(super) enum SampleLevel {
    Auto,
    Exact(VExprId),
}

/// One arena expression (naga `Expression`, mapped surface).
#[derive(Clone, Debug)]
pub(super) enum VExprKind {
    Literal(Lit),
    Compose {
        components: Vec<VExprId>,
    },
    Splat {
        size: VectorSize,
        value: VExprId,
    },
    Access {
        base: VExprId,
        index: VExprId,
    },
    AccessIndex {
        base: VExprId,
        index: u32,
    },
    Global(crate::ir::GlobalId),
    LocalVar(u32),
    Argument(u32),
    Load {
        pointer: VExprId,
    },
    Unary {
        op: UnaryOp,
        expr: VExprId,
    },
    Binary {
        op: BinaryOp,
        left: VExprId,
        right: VExprId,
    },
    Math {
        fun: BuiltinFunction,
        args: Vec<VExprId>,
    },
    /// A value conversion (`f32(x)`, `vecN<T>(x)`): naga `Expression::As`.
    As {
        expr: VExprId,
        kind: CastKind,
    },
    Select {
        condition: VExprId,
        accept: VExprId,
        reject: VExprId,
    },
    Swizzle {
        size: VectorSize,
        vector: VExprId,
        pattern: [u8; 4],
    },
    ImageSample {
        image: VExprId,
        sampler: VExprId,
        coordinate: VExprId,
        level: SampleLevel,
        depth_ref: Option<VExprId>,
    },
    ImageLoad {
        image: VExprId,
        coordinate: VExprId,
        level: Option<VExprId>,
    },
    ImageQuerySize {
        image: VExprId,
        level: Option<VExprId>,
    },
    CallResult {
        #[expect(dead_code)]
        function: FunctionId,
    },
}

#[derive(Clone, Debug)]
pub(super) struct VExpr {
    pub kind: VExprKind,
    pub ty: TypeId,
    /// The WGSL const-ness of the **post-fold** arena entry, mirroring
    /// naga's `ExpressionKindTracker`: true for folded literals and
    /// composites of const components, false for everything runtime.
    pub is_const: bool,
}

/// One local variable of naga's per-function arena: a WGSL `var`, or a
/// synthesized short-circuit temporary.
#[derive(Clone, Debug)]
pub(super) struct VLocal {
    pub name: Option<String>,
    pub ty: TypeId,
    /// A const initializer hoisted into the `OpVariable` (naga hoists
    /// `var x = <const>` when the declaration is not inside a loop).
    pub init: Option<VExprId>,
}

/// The statement forms naga's front end produces.
#[derive(Clone, Debug)]
pub(super) enum VStmt {
    /// Emit the expressions `start..end` (arena indices), in order.
    Emit(u32, u32),
    Block(Vec<VStmt>),
    If {
        condition: VExprId,
        accept: Vec<VStmt>,
        reject: Vec<VStmt>,
    },
    Loop {
        body: Vec<VStmt>,
        continuing: Vec<VStmt>,
        break_if: Option<VExprId>,
    },
    Break,
    Return {
        value: Option<VExprId>,
    },
    Kill,
    Store {
        pointer: VExprId,
        value: VExprId,
    },
    Call {
        function: FunctionId,
        arguments: Vec<VExprId>,
        result: Option<VExprId>,
    },
}

/// One function, lowered.
pub(super) struct VFunction {
    pub name: String,
    pub expressions: Vec<VExpr>,
    pub locals: Vec<VLocal>,
    pub statements: Vec<VStmt>,
    /// The `let`-bound arena entries (naga `named_expressions`): emitted
    /// even when nothing else references them.
    pub named: Vec<bool>,
    /// Per-expression reference counts (operands of other arena entries
    /// and of statements), as naga's analyzer counts them.
    pub ref_counts: Vec<u32>,
    /// Plain functions: parameter and result types (with names). Entry
    /// points carry none (their interface is io variables).
    pub param_tys: Vec<TypeId>,
    pub param_names: Vec<String>,
    pub return_ty: Option<TypeId>,
}

/// How a source-level local resolves in the lowering.
enum Binding {
    /// A `let`: references share the initializer's arena entry.
    Let(VExprId),
    /// A `var`: references create fresh `LocalVar` arena entries.
    Var(u32),
}

/// The result of attempting to fold a node.
enum Fold {
    /// Folded to a new const node (a literal or a compose of literals).
    Const(VExprKind),
    /// The fold result is an existing arena entry.
    Same(VExprId),
    /// Not foldable: keep the runtime node.
    Runtime,
}

struct Lowerer<'m> {
    module: &'m Module,
    fail: Option<CompileError>,
    exprs: Vec<VExpr>,
    locals: Vec<VLocal>,
    /// Our `LocalId` → resolution.
    bindings: Vec<Option<Binding>>,
    /// The function's own local definitions (name/type per our id).
    definitions: Vec<Local>,
    /// The statement sinks, innermost last (naga's block stack).
    sinks: Vec<Vec<VStmt>>,
    /// The start of the pending `Emit` range (naga `Emitter`).
    pending: u32,
    /// The `let`-bound arena entries (naga `named_expressions`).
    named_exprs: Vec<VExprId>,
}

impl<'m> Lowerer<'m> {
    fn new(module: &'m Module, function: &crate::ir::Function) -> Self {
        Self {
            module,
            fail: None,
            exprs: Vec::new(),
            locals: Vec::new(),
            bindings: (0..function.locals.len()).map(|_| None).collect(),
            definitions: function.locals.clone(),
            sinks: vec![Vec::new()],
            pending: 0,
            named_exprs: Vec::new(),
        }
    }

    fn invalid(&mut self, message: impl Into<String>) {
        if self.fail.is_none() {
            self.fail = Some(CompileError::at(
                &self.module.file,
                "",
                Span::empty(0),
                "emit/invalid-ir",
                message,
            ));
        }
    }

    fn sink(&mut self) -> &mut Vec<VStmt> {
        self.sinks.last_mut().expect("a statement sink is active")
    }

    fn push_stmt(&mut self, stmt: VStmt) {
        self.sink().push(stmt);
    }

    fn append(&mut self, kind: VExprKind, ty: TypeId, is_const: bool) -> VExprId {
        let id = self.exprs.len() as VExprId;
        self.exprs.push(VExpr { kind, ty, is_const });
        id
    }

    /// Appends a literal.
    fn lit(&mut self, value: Lit) -> VExprId {
        let ty = value.scalar().type_id();
        self.append(VExprKind::Literal(value), ty, true)
    }

    /// Appends a node whose children are already in the arena, folding it
    /// when every child is const (mirroring naga's `try_eval_and_append`
    /// for runtime contexts: fold, or fall back to the runtime node).
    fn append_foldable(&mut self, kind: VExprKind, ty: TypeId) -> VExprId {
        match self.fold(&kind, ty) {
            Fold::Runtime => self.append(kind, ty, false),
            Fold::Const(kind) => self.append(kind, ty, true),
            Fold::Same(id) => id,
        }
    }

    /// Whether the arena entry `id` is a WGSL const expression.
    fn is_const(&self, id: VExprId) -> bool {
        self.exprs[id as usize].is_const
    }

    /// The folded literal of a const arena entry, if it is one.
    fn literal(&self, id: VExprId) -> Option<Lit> {
        match &self.exprs[id as usize].kind {
            VExprKind::Literal(value) if self.exprs[id as usize].is_const => Some(*value),
            _ => None,
        }
    }

    /// The operands of an arena entry (in naga operand order).
    fn operands(&self, id: VExprId) -> Vec<VExprId> {
        match &self.exprs[id as usize].kind {
            VExprKind::Compose { components } => components.clone(),
            VExprKind::Splat { value, .. } => vec![*value],
            VExprKind::Access { base, index } => vec![*base, *index],
            VExprKind::AccessIndex { base, .. } => vec![*base],
            VExprKind::Load { pointer } => vec![*pointer],
            VExprKind::Unary { expr, .. } => vec![*expr],
            VExprKind::Binary { left, right, .. } => vec![*left, *right],
            VExprKind::Math { args, .. } => args.clone(),
            VExprKind::As { expr, .. } => vec![*expr],
            VExprKind::Select {
                condition,
                accept,
                reject,
            } => vec![*reject, *accept, *condition],
            VExprKind::Swizzle { vector, .. } => vec![*vector],
            VExprKind::ImageSample {
                image,
                sampler,
                coordinate,
                level,
                depth_ref,
            } => {
                let mut operands = vec![*image, *sampler, *coordinate];
                if let SampleLevel::Exact(level) = level {
                    operands.push(*level);
                }
                if let Some(depth_ref) = depth_ref {
                    operands.push(*depth_ref);
                }
                operands
            }
            VExprKind::ImageLoad {
                image,
                coordinate,
                level,
            } => {
                let mut operands = vec![*image, *coordinate];
                if let Some(level) = level {
                    operands.push(*level);
                }
                operands
            }
            VExprKind::ImageQuerySize { image, level } => {
                let mut operands = vec![*image];
                if let Some(level) = level {
                    operands.push(*level);
                }
                operands
            }
            VExprKind::Literal(_)
            | VExprKind::Global(_)
            | VExprKind::LocalVar(_)
            | VExprKind::Argument(_)
            | VExprKind::CallResult { .. } => Vec::new(),
        }
    }

    /// naga's `flatten_compose`: for a vector target, flatten `Compose`
    /// and `Splat` constituents (two levels of compose, one of splat).
    fn flatten(&self, ty: TypeId, components: &[VExprId]) -> Vec<VExprId> {
        let size = match self.module.ty(ty) {
            Type::Vector { size, .. } => size.components() as usize,
            _ => return components.to_vec(),
        };
        let mut flat: Vec<VExprId> = Vec::with_capacity(size);
        for component in components {
            match &self.exprs[*component as usize].kind {
                VExprKind::Compose { components: inner } => flat.extend_from_slice(inner),
                _ => flat.push(*component),
            }
        }
        for index in 0..flat.len() {
            let replacements: Option<Vec<VExprId>> = match self.exprs[flat[index] as usize].kind {
                VExprKind::Compose {
                    components: ref inner,
                } => Some(inner.clone()),
                VExprKind::Splat { size, value } => {
                    Some(core::iter::repeat_n(value, size.components() as usize).collect())
                }
                _ => None,
            };
            if let Some(replacements) = replacements {
                flat.splice(index..index + 1, replacements);
            }
        }
        flat.truncate(size);
        flat
    }

    /// Whether a type flattens to scalar components (vectors do).
    fn is_vector_ty(&self, ty: TypeId) -> bool {
        matches!(self.module.ty(ty), Type::Vector { .. })
    }

    /// The flattened components of a const composite (naga flattens only
    /// vector composites; a const splat flattens to its value repeated).
    fn const_components(&self, id: VExprId) -> Option<Vec<VExprId>> {
        if !self.exprs[id as usize].is_const {
            return None;
        }
        match &self.exprs[id as usize].kind {
            VExprKind::Compose { components } => {
                if components
                    .iter()
                    .any(|component| !self.is_const(*component))
                {
                    return None;
                }
                if self.is_vector_ty(self.exprs[id as usize].ty) {
                    Some(self.flatten(self.exprs[id as usize].ty, components))
                } else {
                    Some(components.clone())
                }
            }
            VExprKind::Splat { size, value } => {
                if !self.is_const(*value) {
                    return None;
                }
                Some(vec![*value; size.components() as usize])
            }
            _ => None,
        }
    }

    fn fold(&mut self, kind: &VExprKind, _ty: TypeId) -> Fold {
        let structural = match kind {
            VExprKind::Compose { components } => {
                components.iter().all(|component| self.is_const(*component))
            }
            VExprKind::Splat { value, .. } => self.is_const(*value),
            VExprKind::Access { base, index } => self.is_const(*base) && self.is_const(*index),
            VExprKind::AccessIndex { base, .. } => self.is_const(*base),
            VExprKind::Unary { expr, .. } => self.is_const(*expr),
            VExprKind::Binary { left, right, .. } => self.is_const(*left) && self.is_const(*right),
            VExprKind::Math { args, .. } => args.iter().all(|arg| self.is_const(*arg)),
            VExprKind::As { expr, .. } => self.is_const(*expr),
            VExprKind::Select {
                condition,
                accept,
                reject,
            } => self.is_const(*condition) && self.is_const(*accept) && self.is_const(*reject),
            VExprKind::Swizzle { vector, .. } => self.is_const(*vector),
            _ => return Fold::Runtime,
        };
        if !structural {
            return Fold::Runtime;
        }
        match kind {
            VExprKind::Compose { .. } | VExprKind::Splat { .. } => Fold::Const(kind.clone()),
            VExprKind::Access { base, index } => {
                let index = match self.literal(*index) {
                    Some(Lit::U32(value)) => value as usize,
                    Some(Lit::I32(value)) if value >= 0 => value as usize,
                    _ => return Fold::Runtime,
                };
                self.fold_access(*base, index)
            }
            VExprKind::AccessIndex { base, index } => self.fold_access(*base, *index as usize),
            VExprKind::Swizzle {
                size,
                vector,
                pattern,
            } => {
                let Some(components) = self.const_components(*vector) else {
                    return Fold::Runtime;
                };
                let mut selected = Vec::with_capacity(size.components() as usize);
                for component in &pattern[..size.components() as usize] {
                    let Some(component) = components.get(*component as usize) else {
                        return Fold::Runtime;
                    };
                    selected.push(*component);
                }
                Fold::Const(VExprKind::Compose {
                    components: selected,
                })
            }
            VExprKind::Unary { op, expr } => self.fold_unary(*op, *expr),
            VExprKind::Binary { op, left, right } => self.fold_binary(*op, *left, *right),
            VExprKind::Math { fun, args } => self.fold_math(*fun, args),
            VExprKind::As { expr, kind } => self.fold_cast(*expr, *kind),
            VExprKind::Select {
                condition,
                accept,
                reject,
            } => match self.literal(*condition) {
                Some(Lit::Bool(true)) if self.literal(*accept).is_some() => Fold::Same(*accept),
                Some(Lit::Bool(false)) if self.literal(*reject).is_some() => Fold::Same(*reject),
                _ => Fold::Runtime,
            },
            _ => Fold::Runtime,
        }
    }

    /// Folds an access to component `index` of the const composite `base`.
    fn fold_access(&mut self, base: VExprId, index: usize) -> Fold {
        let Some(components) = self.const_components(base) else {
            return Fold::Runtime;
        };
        match components.get(index) {
            Some(component) => Fold::Same(*component),
            None => Fold::Runtime,
        }
    }

    fn fold_unary(&mut self, op: UnaryOp, expr: VExprId) -> Fold {
        let fold_lit = |value: Lit| -> Option<Lit> {
            match (op, value) {
                (UnaryOp::Neg, Lit::I32(value)) => Some(Lit::I32(value.wrapping_neg())),
                (UnaryOp::Neg, Lit::F32(value)) => Some(Lit::F32(-value)),
                (UnaryOp::Not, Lit::Bool(value)) => Some(Lit::Bool(!value)),
                (UnaryOp::BitNot, Lit::I32(value)) => Some(Lit::I32(!value)),
                (UnaryOp::BitNot, Lit::U32(value)) => Some(Lit::U32(!value)),
                _ => None,
            }
        };
        if let Some(value) = self.literal(expr) {
            return match fold_lit(value) {
                Some(folded) => Fold::Const(VExprKind::Literal(folded)),
                None => Fold::Runtime,
            };
        }
        // Component-wise over a const vector (naga's compose arm).
        let Some(components) = self.const_components(expr) else {
            return Fold::Runtime;
        };
        let mut folded = Vec::with_capacity(components.len());
        for component in components {
            let Some(value) = self.literal(component) else {
                return Fold::Runtime;
            };
            let Some(value) = fold_lit(value) else {
                return Fold::Runtime;
            };
            folded.push(self.lit(value));
        }
        Fold::Const(VExprKind::Compose { components: folded })
    }

    fn fold_binary(&mut self, op: BinaryOp, left: VExprId, right: VExprId) -> Fold {
        // Scalar × scalar.
        if let (Some(a), Some(b)) = (self.literal(left), self.literal(right)) {
            return match fold_binary_lit(op, a, b) {
                Some(value) => Fold::Const(VExprKind::Literal(value)),
                None => Fold::Runtime,
            };
        }
        // Composite operands: fold component-wise (naga's compose/literal
        // and compose/compose arms). Non-vector composites (matrices,
        // arrays, structs) do not fold here.
        let left_components = self.const_components(left);
        let right_components = self.const_components(right);
        let (left_components, right_components) = match (left_components, right_components) {
            (Some(components), Some(other)) => (components, other),
            (Some(components), None) => {
                if !self.literal(right).is_some()
                    || !compose_scalar_op_allowed(self.module, self.exprs[left as usize].ty, op)
                    || !self.is_vector_ty(self.exprs[left as usize].ty)
                {
                    return Fold::Runtime;
                }
                (components.clone(), vec![right; components.len()])
            }
            (None, Some(components)) => {
                if !self.literal(left).is_some()
                    || !compose_scalar_op_allowed(self.module, self.exprs[right as usize].ty, op)
                    || !self.is_vector_ty(self.exprs[right as usize].ty)
                {
                    return Fold::Runtime;
                }
                (vec![left; components.len()], components.clone())
            }
            (None, None) => return Fold::Runtime,
        };
        if left_components.len() != right_components.len() || left_components.is_empty() {
            return Fold::Runtime;
        }
        let mut components = Vec::with_capacity(left_components.len());
        for (a, b) in left_components.iter().zip(right_components.iter()) {
            let (Some(a), Some(b)) = (self.literal(*a), self.literal(*b)) else {
                return Fold::Runtime;
            };
            match fold_binary_lit(op, a, b) {
                Some(value) => components.push(self.lit(value)),
                None => return Fold::Runtime,
            }
        }
        Fold::Const(VExprKind::Compose { components })
    }

    fn fold_math(&mut self, fun: BuiltinFunction, args: &[VExprId]) -> Fold {
        // Scalar arguments fold directly; a const vector argument folds
        // component-wise (naga's `component_wise_scalar` helpers), with
        // scalar further arguments splatted across the components.
        match fun {
            BuiltinFunction::Abs => {
                if let Some(value) = self.literal(args[0]) {
                    return match value {
                        Lit::F32(value) => Fold::Const(VExprKind::Literal(Lit::F32(value.abs()))),
                        Lit::I32(value) => {
                            Fold::Const(VExprKind::Literal(Lit::I32(value.wrapping_abs())))
                        }
                        // naga reuses the expression for u32 abs.
                        Lit::U32(_) => Fold::Same(args[0]),
                        Lit::Bool(_) => Fold::Runtime,
                    };
                }
                let Some(components) = self.const_components(args[0]) else {
                    return Fold::Runtime;
                };
                let mut folded = Vec::with_capacity(components.len());
                for component in components {
                    let Some(value) = self.literal(component) else {
                        return Fold::Runtime;
                    };
                    let folded_value = match value {
                        Lit::F32(value) => Lit::F32(value.abs()),
                        Lit::I32(value) => Lit::I32(value.wrapping_abs()),
                        Lit::U32(value) => Lit::U32(value),
                        Lit::Bool(_) => return Fold::Runtime,
                    };
                    folded.push(self.lit(folded_value));
                }
                Fold::Const(VExprKind::Compose { components: folded })
            }
            BuiltinFunction::Min | BuiltinFunction::Max | BuiltinFunction::Clamp => {
                let width = if let Some(components) = self.const_components(args[0]) {
                    components.len()
                } else if self.literal(args[0]).is_some() {
                    1
                } else {
                    return Fold::Runtime;
                };
                let column = |lower: &Lowerer, arg: VExprId, index: usize| -> Option<Lit> {
                    if let Some(components) = lower.const_components(arg) {
                        lower.literal(components[index])
                    } else {
                        lower.literal(arg)
                    }
                };
                let apply = |a: Lit, b: Lit, c: Option<Lit>| -> Option<Lit> {
                    let value = if fun == BuiltinFunction::Min {
                        min_lit(a, b)
                    } else if fun == BuiltinFunction::Max {
                        max_lit(a, b)
                    } else {
                        let low = b;
                        let high = c?;
                        if lit_less(low, high) || lit_equal(low, high) {
                            clamp_lit(a, low, high)
                        } else {
                            return None;
                        }
                    };
                    Some(value)
                };
                let mut folded = Vec::with_capacity(width);
                for index in 0..width {
                    let Some(a) = column(self, args[0], index) else {
                        return Fold::Runtime;
                    };
                    let Some(b) = column(self, args[1], index) else {
                        return Fold::Runtime;
                    };
                    let c = if fun == BuiltinFunction::Clamp {
                        match column(self, args[2], index) {
                            Some(value) => Some(value),
                            None => return Fold::Runtime,
                        }
                    } else {
                        None
                    };
                    match apply(a, b, c) {
                        Some(value) if width == 1 => return Fold::Const(VExprKind::Literal(value)),
                        Some(value) => folded.push(self.lit(value)),
                        None => return Fold::Runtime,
                    }
                }
                Fold::Const(VExprKind::Compose { components: folded })
            }
            BuiltinFunction::Sqrt => {
                let Some(Lit::F32(value)) = self.literal(args[0]) else {
                    return Fold::Runtime;
                };
                if value >= 0.0 {
                    Fold::Const(VExprKind::Literal(Lit::F32(value.sqrt())))
                } else {
                    Fold::Runtime
                }
            }
            BuiltinFunction::Pow => {
                let (Some(Lit::F32(x)), Some(Lit::F32(y))) =
                    (self.literal(args[0]), self.literal(args[1]))
                else {
                    return Fold::Runtime;
                };
                Fold::Const(VExprKind::Literal(Lit::F32(x.powf(y))))
            }
            _ => Fold::Runtime,
        }
    }

    fn fold_cast(&mut self, expr: VExprId, kind: CastKind) -> Fold {
        let cast_lit = |value: Lit, kind: CastKind| -> Option<Lit> {
            match (value, kind) {
                (Lit::I32(v), CastKind::Sint) => Some(Lit::I32(v)),
                (Lit::I32(v), CastKind::Uint) => Some(Lit::U32(v as u32)),
                (Lit::I32(v), CastKind::Float) => Some(Lit::F32(v as f32)),
                (Lit::U32(v), CastKind::Sint) => Some(Lit::I32(v as i32)),
                (Lit::U32(v), CastKind::Uint) => Some(Lit::U32(v)),
                (Lit::U32(v), CastKind::Float) => Some(Lit::F32(v as f32)),
                (Lit::F32(v), CastKind::Sint) => {
                    Some(Lit::I32(v.clamp(-2147483648.0_f32, 2147483520.0_f32) as i32))
                }
                (Lit::F32(v), CastKind::Uint) => {
                    Some(Lit::U32(v.clamp(0.0_f32, 4294967040.0_f32) as u32))
                }
                (Lit::F32(v), CastKind::Float) => Some(Lit::F32(v)),
                // Bool casts are outside the measured surface.
                (Lit::Bool(_), _) | (_, CastKind::Bool) => None,
            }
        };
        if let Some(value) = self.literal(expr) {
            return match cast_lit(value, kind) {
                Some(folded) => Fold::Const(VExprKind::Literal(folded)),
                None => Fold::Runtime,
            };
        }
        // Component-wise over a const vector.
        let Some(components) = self.const_components(expr) else {
            return Fold::Runtime;
        };
        let mut folded = Vec::with_capacity(components.len());
        for component in components {
            let Some(value) = self.literal(component) else {
                return Fold::Runtime;
            };
            let Some(value) = cast_lit(value, kind) else {
                return Fold::Runtime;
            };
            folded.push(self.lit(value));
        }
        Fold::Const(VExprKind::Compose { components: folded })
    }

    /// Appends the pending `Emit` range, if any (naga `Emitter::finish`).
    fn flush(&mut self) {
        let end = self.exprs.len() as u32;
        if end > self.pending {
            self.push_stmt(VStmt::Emit(self.pending, end));
        }
        self.pending = end;
    }

    // ------------------------------------------------------------------
    // Statements

    fn lower_block(&mut self, stmts: &[Stmt], inside_loop: bool) {
        for stmt in stmts {
            self.lower_stmt(stmt, inside_loop);
        }
    }

    fn lower_stmt(&mut self, stmt: &Stmt, inside_loop: bool) {
        match stmt {
            Stmt::Let { local, init, .. } => {
                let value = self.lower_value(init);
                self.bindings[*local as usize] = Some(Binding::Let(value));
                self.named_exprs.push(value);
                self.flush();
            }
            Stmt::Var { local, init, .. } => {
                let init = init.as_ref().map(|init| self.lower_value(init));
                // naga hoists a const initializer into the OpVariable
                // unless the declaration is inside a loop.
                let hoist = init.is_some_and(|init| self.is_const(init)) && !inside_loop;
                let Some(definition) = self.definitions.get(*local as usize) else {
                    self.invalid("a var declaration names a missing local");
                    return;
                };
                let index = self.locals.len() as u32;
                self.locals.push(VLocal {
                    name: Some(definition.name.clone()),
                    ty: definition.ty,
                    init: if hoist { init } else { None },
                });
                self.bindings[*local as usize] = Some(Binding::Var(index));
                let pointer = self.append(VExprKind::LocalVar(index), definition.ty, false);
                match init {
                    Some(init) if !hoist => {
                        self.flush();
                        self.push_stmt(VStmt::Store {
                            pointer,
                            value: init,
                        });
                    }
                    _ => self.flush(),
                }
            }
            Stmt::Assign { target, value, .. } => {
                // naga lowers the left-hand side first, then the value.
                let pointer = self.lower_reference(target);
                let value = self.lower_value(value);
                self.flush();
                self.push_stmt(VStmt::Store { pointer, value });
            }
            Stmt::Call { expr, .. } => {
                let ExprKind::Call { function, args } = &expr.kind else {
                    self.invalid("a call statement holds a call expression");
                    return;
                };
                let mut arguments = Vec::with_capacity(args.len());
                for arg in args {
                    arguments.push(self.lower_value(arg));
                }
                self.flush();
                let result = if expr.ty == VOID_TYPE {
                    None
                } else {
                    Some(self.append(
                        VExprKind::CallResult {
                            function: *function,
                        },
                        expr.ty,
                        false,
                    ))
                };
                self.push_stmt(VStmt::Call {
                    function: *function,
                    arguments,
                    result,
                });
            }
            Stmt::If {
                condition,
                accept,
                reject,
                ..
            } => {
                let condition = self.lower_value(condition);
                self.flush();
                self.sinks.push(Vec::new());
                self.lower_block(accept, inside_loop);
                let lowered_accept = self.sinks.pop().expect("the accept sink");
                self.sinks.push(Vec::new());
                self.lower_block(reject, inside_loop);
                let lowered_reject = self.sinks.pop().expect("the reject sink");
                self.push_stmt(VStmt::If {
                    condition,
                    accept: lowered_accept,
                    reject: lowered_reject,
                });
            }
            Stmt::Loop { body, .. } => {
                self.sinks.push(Vec::new());
                self.lower_block(body, true);
                let lowered = self.sinks.pop().expect("the loop sink");
                self.push_stmt(VStmt::Loop {
                    body: lowered,
                    continuing: Vec::new(),
                    break_if: None,
                });
            }
            Stmt::While {
                condition, body, ..
            } => {
                // The parser-level shape: the condition guards the loop as
                // a leading If over an empty accept and a Break.
                self.sinks.push(Vec::new());
                let condition = self.lower_value(condition);
                self.flush();
                self.sink().push(VStmt::If {
                    condition,
                    accept: Vec::new(),
                    reject: vec![VStmt::Break],
                });
                self.sinks.push(Vec::new());
                self.lower_block(body, true);
                let lowered = self.sinks.pop().expect("the body sink");
                self.sink().push(VStmt::Block(lowered));
                let inner = self.sinks.pop().expect("the loop sink");
                self.push_stmt(VStmt::Loop {
                    body: inner,
                    continuing: Vec::new(),
                    break_if: None,
                });
            }
            Stmt::For {
                init,
                condition,
                continuing,
                body,
                ..
            } => {
                // The init statement is hoisted before the loop.
                if let Some(init) = init {
                    self.lower_stmt(init, inside_loop);
                }
                self.sinks.push(Vec::new());
                if let Some(condition) = condition {
                    let condition = self.lower_value(condition);
                    self.flush();
                    self.sink().push(VStmt::If {
                        condition,
                        accept: Vec::new(),
                        reject: vec![VStmt::Break],
                    });
                }
                self.sinks.push(Vec::new());
                self.lower_block(body, true);
                let lowered = self.sinks.pop().expect("the body sink");
                self.sink().push(VStmt::Block(lowered));
                self.sinks.push(Vec::new());
                if let Some(continuing) = continuing {
                    self.lower_stmt(continuing, true);
                }
                let update = self.sinks.pop().expect("the continuing sink");
                let inner = self.sinks.pop().expect("the loop sink");
                self.push_stmt(VStmt::Loop {
                    body: inner,
                    continuing: update,
                    break_if: None,
                });
            }
            Stmt::Return { value, .. } => {
                let value = value.as_ref().map(|value| self.lower_value(value));
                self.flush();
                self.push_stmt(VStmt::Return { value });
            }
            Stmt::Discard { .. } => self.push_stmt(VStmt::Kill),
            Stmt::Block { body, .. } => {
                self.sinks.push(Vec::new());
                self.lower_block(body, inside_loop);
                let lowered = self.sinks.pop().expect("the scope sink");
                self.push_stmt(VStmt::Block(lowered));
            }
        }
    }

    // ------------------------------------------------------------------
    // Expressions

    /// Lowers an expression in value context (naga's load rule applies).
    fn lower_value(&mut self, expr: &Expr) -> VExprId {
        match &expr.kind {
            ExprKind::Bool(value) => self.lit(Lit::Bool(*value)),
            ExprKind::Int { value, .. } => match self.module.ty(expr.ty) {
                Type::I32 => self.lit(Lit::I32(*value as i32)),
                Type::U32 => self.lit(Lit::U32(*value as u32)),
                _ => {
                    self.invalid("an integer literal has no concrete type");
                    0
                }
            },
            ExprKind::Float(value) => self.lit(Lit::F32(*value)),
            ExprKind::Param(index) => self.append(VExprKind::Argument(*index), expr.ty, false),
            ExprKind::Local(local) => match self.bindings.get(*local as usize) {
                Some(Some(Binding::Let(value))) => *value,
                Some(Some(Binding::Var(index))) => {
                    let pointer = self.append(VExprKind::LocalVar(*index), expr.ty, false);
                    self.append(VExprKind::Load { pointer }, expr.ty, false)
                }
                _ => {
                    self.invalid("a local reference has no binding");
                    0
                }
            },
            ExprKind::Global(global) => {
                let is_handle = self
                    .module
                    .globals
                    .get(*global as usize)
                    .is_some_and(|global| global.address_space == AddressSpace::Handle);
                let id = self.append(VExprKind::Global(*global), expr.ty, false);
                if is_handle {
                    id
                } else {
                    self.append(VExprKind::Load { pointer: id }, expr.ty, false)
                }
            }
            ExprKind::Unary { op, expr: operand } => {
                let operand = self.lower_value(operand);
                self.append_foldable(
                    VExprKind::Unary {
                        op: *op,
                        expr: operand,
                    },
                    expr.ty,
                )
            }
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr) {
                    // The short-circuit result is the synthesized local;
                    // consuming it as a value loads it (naga's load rule).
                    let pointer = self.lower_logical(*op, left, right);
                    return self.append(VExprKind::Load { pointer }, BOOL_TYPE, false);
                }
                // naga concretizes an abstract literal *left* operand only
                // after the right operand is lowered (the automatic
                // conversion consensus runs after both operands), and the
                // dead abstract is compacted away: the surviving concrete
                // literal lands after the right subtree's constants.
                let defer_left = Self::is_bare_abstract_literal(left);
                let left_id = if defer_left {
                    None
                } else {
                    Some(self.lower_value(left))
                };
                let right_id = self.lower_value(right);
                let left_id = match left_id {
                    Some(id) => id,
                    None => self.lower_value(left),
                };
                // naga's `binary_op_splat`: Add/Sub/Div/Rem over a vector
                // and a scalar splats the scalar at the IR level.
                let (left_id, right_id) =
                    self.maybe_splat(*op, left_id, right_id, left.ty, right.ty);
                self.append_foldable(
                    VExprKind::Binary {
                        op: *op,
                        left: left_id,
                        right: right_id,
                    },
                    expr.ty,
                )
            }
            ExprKind::Call { function, args } => {
                let mut arguments = Vec::with_capacity(args.len());
                for arg in args {
                    arguments.push(self.lower_value(arg));
                }
                // naga flushes the arguments, then appends the `CallResult`
                // outside any emit range (interrupt_emitter): the Call
                // statement itself caches its value.
                self.flush();
                let result = self.append(
                    VExprKind::CallResult {
                        function: *function,
                    },
                    expr.ty,
                    false,
                );
                self.push_stmt(VStmt::Call {
                    function: *function,
                    arguments,
                    result: Some(result),
                });
                result
            }
            ExprKind::Builtin { function, args } => self.lower_builtin(*function, args, expr.ty),
            ExprKind::Construct { args } => self.lower_construct(expr.ty, args),
            ExprKind::Index { base, index } => {
                if self.is_reference(base) {
                    // An access over a reference stays a deferred pointer
                    // chain; the value context loads it.
                    let pointer = self.lower_reference(expr);
                    return self.append(VExprKind::Load { pointer }, expr.ty, false);
                }
                let base_id = self.lower_value(base);
                let (index_id, known) = self.lower_index(index);
                match known {
                    // naga lowers a const index to `AccessIndex`: the
                    // index literal is left unreferenced (and compacted
                    // away) instead of becoming an `OpConstant`.
                    Some(known) => self.append_foldable(
                        VExprKind::AccessIndex {
                            base: base_id,
                            index: known,
                        },
                        expr.ty,
                    ),
                    None => self.append_foldable(
                        VExprKind::Access {
                            base: base_id,
                            index: index_id,
                        },
                        expr.ty,
                    ),
                }
            }
            ExprKind::Member { base, member } => {
                if self.is_reference(base) {
                    let pointer = self.lower_reference(expr);
                    return self.append(VExprKind::Load { pointer }, expr.ty, false);
                }
                let base_id = self.lower_value(base);
                self.append_foldable(
                    VExprKind::AccessIndex {
                        base: base_id,
                        index: *member,
                    },
                    expr.ty,
                )
            }
            ExprKind::Swizzle { base, components } => {
                if components.len() == 1 {
                    // A single-component swizzle is an access; over a
                    // reference it defers to the access chain.
                    if self.is_reference(base) {
                        let pointer = self.lower_reference(expr);
                        return self.append(VExprKind::Load { pointer }, expr.ty, false);
                    }
                    let base_id = self.lower_value(base);
                    return self.append_foldable(
                        VExprKind::AccessIndex {
                            base: base_id,
                            index: u32::from(components[0]),
                        },
                        expr.ty,
                    );
                }
                let base_id = self.lower_value(base);
                let mut pattern = [0u8; 4];
                pattern[..components.len()].copy_from_slice(components.as_slice());
                let size =
                    VectorSize::from_components(components.len() as u8).unwrap_or(VectorSize::Four);
                self.append_foldable(
                    VExprKind::Swizzle {
                        size,
                        vector: base_id,
                        pattern,
                    },
                    expr.ty,
                )
            }
        }
    }

    /// Whether an expression is a bare abstract literal (an unsuffixed
    /// WGSL number): naga concretizes these at the enclosing conversion
    /// site, not at their own position.
    fn is_bare_abstract_literal(expr: &Expr) -> bool {
        matches!(
            &expr.kind,
            ExprKind::Float(_)
                | ExprKind::Int {
                    kind: crate::ir::IntKind::Abstract,
                    ..
                }
        )
    }

    /// The `binary_op_splat` rule: for Add/Sub/Div/Rem with one vector and
    /// one scalar operand, naga appends a `Splat` of the scalar.
    fn maybe_splat(
        &mut self,
        op: BinaryOp,
        left: VExprId,
        right: VExprId,
        left_ty: TypeId,
        right_ty: TypeId,
    ) -> (VExprId, VExprId) {
        if !matches!(
            op,
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Div | BinaryOp::Rem
        ) {
            return (left, right);
        }
        let size = |ty: TypeId| match self.module.ty(ty) {
            Type::Vector { size, .. } => Some(*size),
            _ => None,
        };
        match (size(left_ty), size(right_ty)) {
            (Some(size), None) => {
                let splat = self.append_foldable(VExprKind::Splat { size, value: right }, left_ty);
                (left, splat)
            }
            (None, Some(size)) => {
                let splat = self.append_foldable(VExprKind::Splat { size, value: left }, right_ty);
                (splat, right)
            }
            _ => (left, right),
        }
    }

    /// The short-circuit lowering: an unnamed boolean local, an `If` that
    /// stores the right side or the short-circuit value, and the local as
    /// the result (the consumer loads it).
    fn lower_logical(&mut self, op: BinaryOp, left: &Expr, right: &Expr) -> VExprId {
        let left_id = self.lower_value(left);
        // For `||` the condition is `!left`.
        let condition = if op == BinaryOp::LogicalOr {
            self.append_foldable(
                VExprKind::Unary {
                    op: UnaryOp::Not,
                    expr: left_id,
                },
                BOOL_TYPE,
            )
        } else {
            left_id
        };
        let else_value = self.lit(Lit::Bool(op == BinaryOp::LogicalOr));
        let index = self.locals.len() as u32;
        self.locals.push(VLocal {
            name: None,
            ty: BOOL_TYPE,
            init: None,
        });
        let pointer = self.append(VExprKind::LocalVar(index), BOOL_TYPE, false);
        // naga's nested runtime expression context: flush the pending
        // range (the left side, the negation, the short-circuit value,
        // the pointer) into the enclosing block, then lower the right
        // side into the accept block.
        self.flush();
        self.sinks.push(Vec::new());
        let right_id = self.lower_value(right);
        self.flush();
        self.sink().push(VStmt::Store {
            pointer,
            value: right_id,
        });
        let accept = self.sinks.pop().expect("the accept sink");
        let reject = vec![VStmt::Store {
            pointer,
            value: else_value,
        }];
        self.push_stmt(VStmt::If {
            condition,
            accept,
            reject,
        });
        // The result is the local variable; the consumer loads it.
        self.append(VExprKind::LocalVar(index), BOOL_TYPE, false)
    }

    fn lower_builtin(
        &mut self,
        function: BuiltinFunction,
        args: &[Expr],
        result_ty: TypeId,
    ) -> VExprId {
        match function {
            BuiltinFunction::TextureSample
            | BuiltinFunction::TextureSampleLevel
            | BuiltinFunction::TextureSampleCompare => {
                let image = self.lower_value(&args[0]);
                let sampler = self.lower_value(&args[1]);
                let coordinate = self.lower_value(&args[2]);
                let (level, depth_ref) = match function {
                    BuiltinFunction::TextureSample => (SampleLevel::Auto, None),
                    BuiltinFunction::TextureSampleLevel => {
                        (SampleLevel::Exact(self.lower_value(&args[3])), None)
                    }
                    _ => (SampleLevel::Auto, Some(self.lower_value(&args[3]))),
                };
                self.append(
                    VExprKind::ImageSample {
                        image,
                        sampler,
                        coordinate,
                        level,
                        depth_ref,
                    },
                    result_ty,
                    false,
                )
            }
            BuiltinFunction::TextureLoad => {
                let image = self.lower_value(&args[0]);
                let coordinate = self.lower_value(&args[1]);
                let level = self.lower_value(&args[2]);
                self.append(
                    VExprKind::ImageLoad {
                        image,
                        coordinate,
                        level: Some(level),
                    },
                    result_ty,
                    false,
                )
            }
            BuiltinFunction::TextureDimensions => {
                let image = self.lower_value(&args[0]);
                let level = if args.len() > 1 {
                    Some(self.lower_value(&args[1]))
                } else {
                    None
                };
                self.append(VExprKind::ImageQuerySize { image, level }, result_ty, false)
            }
            BuiltinFunction::Select => {
                let reject = self.lower_value(&args[0]);
                let accept = self.lower_value(&args[1]);
                let condition = self.lower_value(&args[2]);
                self.append_foldable(
                    VExprKind::Select {
                        condition,
                        accept,
                        reject,
                    },
                    result_ty,
                )
            }
            BuiltinFunction::Abs
            | BuiltinFunction::Min
            | BuiltinFunction::Max
            | BuiltinFunction::Clamp
            | BuiltinFunction::Dot
            | BuiltinFunction::Normalize
            | BuiltinFunction::Sqrt
            | BuiltinFunction::Pow => {
                let mut lowered = Vec::with_capacity(args.len());
                for arg in args {
                    lowered.push(self.lower_value(arg));
                }
                self.append_foldable(
                    VExprKind::Math {
                        fun: function,
                        args: lowered,
                    },
                    result_ty,
                )
            }
        }
    }

    fn lower_construct(&mut self, ty: TypeId, args: &[Expr]) -> VExprId {
        match self.module.ty(ty).clone() {
            Type::Bool | Type::I32 | Type::U32 | Type::F32 => {
                // A scalar conversion: naga `As`.
                let expr = self.lower_value(&args[0]);
                let kind = match self.module.ty(ty) {
                    Type::Bool => CastKind::Bool,
                    Type::I32 => CastKind::Sint,
                    Type::U32 => CastKind::Uint,
                    _ => CastKind::Float,
                };
                self.append_foldable(VExprKind::As { expr, kind }, ty)
            }
            Type::Vector { size, scalar } => {
                if args.len() == 1 {
                    match self.module.ty(args[0].ty) {
                        Type::Vector { size: arg_size, .. } if *arg_size == size => {
                            // A same-shape vector conversion: naga `As`.
                            let expr = self.lower_value(&args[0]);
                            self.append_foldable(
                                VExprKind::As {
                                    expr,
                                    kind: CastKind::of(scalar),
                                },
                                ty,
                            )
                        }
                        Type::Bool | Type::I32 | Type::U32 | Type::F32 => {
                            // A splat of the (already concretized) scalar.
                            let value = self.lower_value(&args[0]);
                            self.append_foldable(VExprKind::Splat { size, value }, ty)
                        }
                        _ => {
                            self.invalid("an invalid vector constructor argument");
                            0
                        }
                    }
                } else {
                    let mut components = Vec::with_capacity(args.len());
                    for arg in args {
                        components.push(self.lower_value(arg));
                    }
                    self.append_foldable(VExprKind::Compose { components }, ty)
                }
            }
            Type::Matrix { columns, rows, .. } => {
                if args.len() == 1 {
                    // A same-shape matrix conversion (identity here): the
                    // `As` folds to its operand.
                    let expr = self.lower_value(&args[0]);
                    self.append_foldable(
                        VExprKind::As {
                            expr,
                            kind: CastKind::Float,
                        },
                        ty,
                    )
                } else if args.len() == columns.components() as usize {
                    let mut components = Vec::with_capacity(args.len());
                    for arg in args {
                        components.push(self.lower_value(arg));
                    }
                    self.append_foldable(VExprKind::Compose { components }, ty)
                } else {
                    // Scalar elements: per-column vector composes, then the
                    // matrix compose (naga's construction.rs).
                    let column_ty = self.matrix_column_type(rows);
                    let mut columns_ids = Vec::with_capacity(columns.components() as usize);
                    for column in args.chunks(rows.components() as usize) {
                        let mut components = Vec::with_capacity(column.len());
                        for arg in column {
                            components.push(self.lower_value(arg));
                        }
                        columns_ids.push(
                            self.append_foldable(VExprKind::Compose { components }, column_ty),
                        );
                    }
                    self.append_foldable(
                        VExprKind::Compose {
                            components: columns_ids,
                        },
                        ty,
                    )
                }
            }
            Type::Array { .. } | Type::Struct(_) => {
                let mut components = Vec::with_capacity(args.len());
                for arg in args {
                    components.push(self.lower_value(arg));
                }
                self.append_foldable(VExprKind::Compose { components }, ty)
            }
            other => {
                self.invalid(format!("a constructor for an unsupported type ({other:?})"));
                0
            }
        }
    }

    /// The f32 vector type of `size` (matrix columns on this surface).
    fn matrix_column_type(&mut self, size: VectorSize) -> TypeId {
        for (index, ty) in self.module.types.iter().enumerate() {
            if let Type::Vector {
                size: have,
                scalar: ScalarType::F32,
            } = ty
                && *have == size
            {
                return index as TypeId;
            }
        }
        self.invalid("a matrix column type is missing from the arena");
        0
    }

    /// Whether an expression is a reference (naga's `Typed::Reference`):
    /// `var` locals, non-handle globals, and accesses over references.
    fn is_reference(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Local(local) => {
                matches!(
                    self.bindings.get(*local as usize),
                    Some(Some(Binding::Var(_)))
                )
            }
            ExprKind::Global(global) => self
                .module
                .globals
                .get(*global as usize)
                .is_some_and(|global| global.address_space != AddressSpace::Handle),
            ExprKind::Index { base, .. } | ExprKind::Member { base, .. } => self.is_reference(base),
            ExprKind::Swizzle { base, components } => {
                components.len() == 1 && self.is_reference(base)
            }
            _ => false,
        }
    }

    /// Lowers an index expression, reporting its value when it is a
    /// const expression (naga's `get_const_val` on the index).
    fn lower_index(&mut self, index: &Expr) -> (VExprId, Option<u32>) {
        let id = self.lower_value(index);
        let known = match &self.exprs[id as usize].kind {
            VExprKind::Literal(Lit::U32(value)) => Some(*value),
            VExprKind::Literal(Lit::I32(value)) if *value >= 0 => Some(*value as u32),
            _ => None,
        };
        (id, known)
    }

    /// Lowers an expression in reference context (naga's
    /// `expression_for_reference`): pointer chains stay deferred.
    fn lower_reference(&mut self, expr: &Expr) -> VExprId {
        match &expr.kind {
            ExprKind::Local(local) => match self.bindings.get(*local as usize) {
                Some(Some(Binding::Var(index))) => {
                    self.append(VExprKind::LocalVar(*index), expr.ty, false)
                }
                _ => {
                    self.invalid("an assignment target is not a mutable place");
                    0
                }
            },
            ExprKind::Global(global) => self.append(VExprKind::Global(*global), expr.ty, false),
            ExprKind::Index { base, index } => {
                let base_id = self.lower_reference(base);
                let (index_id, known) = self.lower_index(index);
                match known {
                    Some(known) => self.append(
                        VExprKind::AccessIndex {
                            base: base_id,
                            index: known,
                        },
                        expr.ty,
                        false,
                    ),
                    None => self.append(
                        VExprKind::Access {
                            base: base_id,
                            index: index_id,
                        },
                        expr.ty,
                        false,
                    ),
                }
            }
            ExprKind::Member { base, member } => {
                let base_id = self.lower_reference(base);
                self.append(
                    VExprKind::AccessIndex {
                        base: base_id,
                        index: *member,
                    },
                    expr.ty,
                    false,
                )
            }
            ExprKind::Swizzle { base, components } if components.len() == 1 => {
                let base_id = self.lower_reference(base);
                self.append(
                    VExprKind::AccessIndex {
                        base: base_id,
                        index: u32::from(components[0]),
                    },
                    expr.ty,
                    false,
                )
            }
            _ => {
                self.invalid("an assignment target is not a reference");
                0
            }
        }
    }
}

fn min_lit(a: Lit, b: Lit) -> Lit {
    match (a, b) {
        (Lit::F32(a), Lit::F32(b)) => Lit::F32(a.min(b)),
        (Lit::I32(a), Lit::I32(b)) => Lit::I32(a.min(b)),
        (Lit::U32(a), Lit::U32(b)) => Lit::U32(a.min(b)),
        (Lit::Bool(a), Lit::Bool(b)) => Lit::Bool(a && b),
        other => other.0,
    }
}

fn max_lit(a: Lit, b: Lit) -> Lit {
    match (a, b) {
        (Lit::F32(a), Lit::F32(b)) => Lit::F32(a.max(b)),
        (Lit::I32(a), Lit::I32(b)) => Lit::I32(a.max(b)),
        (Lit::U32(a), Lit::U32(b)) => Lit::U32(a.max(b)),
        (Lit::Bool(a), Lit::Bool(b)) => Lit::Bool(a || b),
        other => other.0,
    }
}

fn clamp_lit(e: Lit, low: Lit, high: Lit) -> Lit {
    min_lit(max_lit(e, low), high)
}

fn lit_less(a: Lit, b: Lit) -> bool {
    match (a, b) {
        (Lit::F32(a), Lit::F32(b)) => a < b,
        (Lit::I32(a), Lit::I32(b)) => a < b,
        (Lit::U32(a), Lit::U32(b)) => a < b,
        _ => false,
    }
}

fn lit_equal(a: Lit, b: Lit) -> bool {
    matches!(
        (a, b),
        (Lit::F32(a), Lit::F32(b)) if a == b
    ) || matches!((a, b), (Lit::I32(a), Lit::I32(b)) if a == b)
        || matches!((a, b), (Lit::U32(a), Lit::U32(b)) if a == b)
        || matches!((a, b), (Lit::Bool(a), Lit::Bool(b)) if a == b)
}

fn compose_scalar_op_allowed(module: &Module, ty: TypeId, op: BinaryOp) -> bool {
    let numeric_vec = matches!(
        module.ty(ty),
        Type::Vector { scalar, .. } if scalar.is_numeric()
    );
    let is_mat = matches!(module.ty(ty), Type::Matrix { .. });
    let vec_scalar = matches!(
        op,
        BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem
    );
    (numeric_vec && vec_scalar) || (is_mat && op == BinaryOp::Mul)
}

/// naga's scalar binary folding (the `Literal`×`Literal` arm).
fn fold_binary_lit(op: BinaryOp, a: Lit, b: Lit) -> Option<Lit> {
    use BinaryOp as Op;
    let compare = |ordered: Option<std::cmp::Ordering>| -> Option<Lit> {
        let ordered = ordered?;
        Some(match op {
            Op::Equal => Lit::Bool(ordered == std::cmp::Ordering::Equal),
            Op::NotEqual => Lit::Bool(ordered != std::cmp::Ordering::Equal),
            Op::Less => Lit::Bool(ordered == std::cmp::Ordering::Less),
            Op::LessEqual => Lit::Bool(ordered != std::cmp::Ordering::Greater),
            Op::Greater => Lit::Bool(ordered == std::cmp::Ordering::Greater),
            Op::GreaterEqual => Lit::Bool(ordered != std::cmp::Ordering::Less),
            _ => return None,
        })
    };
    match (a, b) {
        (Lit::F32(a), Lit::F32(b)) => match op {
            Op::Add => Some(Lit::F32(a + b)),
            Op::Sub => Some(Lit::F32(a - b)),
            Op::Mul => Some(Lit::F32(a * b)),
            Op::Div => Some(Lit::F32(a / b)),
            Op::Rem => Some(Lit::F32(a % b)),
            _ => compare(a.partial_cmp(&b)),
        },
        (Lit::I32(a), Lit::I32(b)) => match op {
            Op::Add => Some(Lit::I32(a.wrapping_add(b))),
            Op::Sub => Some(Lit::I32(a.wrapping_sub(b))),
            Op::Mul => Some(Lit::I32(a.wrapping_mul(b))),
            Op::Div if b != 0 => Some(Lit::I32(a.wrapping_div(b))),
            Op::Rem if b != 0 => Some(Lit::I32(a.wrapping_rem(b))),
            Op::BitAnd => Some(Lit::I32(a & b)),
            Op::BitXor => Some(Lit::I32(a ^ b)),
            Op::BitOr => Some(Lit::I32(a | b)),
            Op::Shl if (0..32).contains(&b) => Some(Lit::I32(a.checked_shl(b as u32)?)),
            Op::Shr if (0..32).contains(&b) => Some(Lit::I32(a.checked_shr(b as u32)?)),
            _ => compare(Some(a.cmp(&b))),
        },
        (Lit::U32(a), Lit::U32(b)) => match op {
            Op::Add => Some(Lit::U32(a.wrapping_add(b))),
            Op::Sub => Some(Lit::U32(a.wrapping_sub(b))),
            Op::Mul => Some(Lit::U32(a.wrapping_mul(b))),
            Op::Div => b.checked_div(a).map(Lit::U32),
            Op::Rem => b.checked_rem(a).map(Lit::U32),
            Op::BitAnd => Some(Lit::U32(a & b)),
            Op::BitXor => Some(Lit::U32(a ^ b)),
            Op::BitOr => Some(Lit::U32(a | b)),
            Op::Shl if b < 32 => Some(Lit::U32(a << b)),
            Op::Shr if b < 32 => Some(Lit::U32(a >> b)),
            _ => compare(Some(a.cmp(&b))),
        },
        (Lit::Bool(a), Lit::Bool(b)) => match op {
            Op::LogicalAnd => Some(Lit::Bool(a && b)),
            Op::LogicalOr => Some(Lit::Bool(a || b)),
            Op::Equal => Some(Lit::Bool(a == b)),
            Op::NotEqual => Some(Lit::Bool(a != b)),
            _ => None,
        },
        _ => None,
    }
}

/// naga's analyzer reference counts: one per operand occurrence in the
/// arena, in the statements, and in the local variables' hoisted
/// initializers.
fn compute_ref_counts(lowerer: &Lowerer<'_>, statements: &[VStmt]) -> Vec<u32> {
    let mut counts = vec![0u32; lowerer.exprs.len()];
    for id in 0..lowerer.exprs.len() as VExprId {
        for operand in lowerer.operands(id) {
            counts[operand as usize] += 1;
        }
    }
    for local in &lowerer.locals {
        if let Some(init) = local.init {
            counts[init as usize] += 1;
        }
    }
    fn walk(stmts: &[VStmt], counts: &mut [u32]) {
        for stmt in stmts {
            match stmt {
                VStmt::Emit(..) | VStmt::Break | VStmt::Kill => {}
                VStmt::Block(body) => walk(body, counts),
                VStmt::If {
                    condition,
                    accept,
                    reject,
                } => {
                    counts[*condition as usize] += 1;
                    walk(accept, counts);
                    walk(reject, counts);
                }
                VStmt::Loop {
                    body,
                    continuing,
                    break_if,
                } => {
                    if let Some(condition) = break_if {
                        counts[*condition as usize] += 1;
                    }
                    walk(body, counts);
                    walk(continuing, counts);
                }
                VStmt::Return { value } => {
                    if let Some(value) = value {
                        counts[*value as usize] += 1;
                    }
                }
                VStmt::Store { pointer, value } => {
                    counts[*pointer as usize] += 1;
                    counts[*value as usize] += 1;
                }
                VStmt::Call { arguments, .. } => {
                    for argument in arguments {
                        counts[*argument as usize] += 1;
                    }
                }
            }
        }
    }
    walk(statements, &mut counts);
    counts
}

/// Lowers one function of the module. `is_entry` selects the entry-point
/// interface (no `OpFunctionParameter`s; the io variables carry the
/// arguments).
pub(super) fn lower_function(
    module: &Module,
    function: &crate::ir::Function,
    is_entry: bool,
) -> Result<VFunction, CompileError> {
    let mut lowerer = Lowerer::new(module, function);
    lowerer.lower_block(&function.body, false);
    let statements = lowerer.sinks.pop().expect("the root sink");
    debug_assert!(lowerer.sinks.is_empty());
    let mut named = vec![false; lowerer.exprs.len()];
    for expr in lowerer.named_exprs.clone() {
        named[expr as usize] = true;
    }
    let ref_counts = compute_ref_counts(&lowerer, &statements);
    let lowered = VFunction {
        name: function.name.clone(),
        expressions: lowerer.exprs,
        locals: lowerer.locals,
        statements,
        named,
        ref_counts,
        param_tys: if is_entry {
            Vec::new()
        } else {
            function.params.iter().map(|param| param.ty).collect()
        },
        param_names: if is_entry {
            Vec::new()
        } else {
            function
                .params
                .iter()
                .map(|param| param.name.clone())
                .collect()
        },
        return_ty: if is_entry { None } else { function.return_type },
    };
    match lowerer.fail {
        Some(error) => Err(error),
        None => Ok(lowered),
    }
}
