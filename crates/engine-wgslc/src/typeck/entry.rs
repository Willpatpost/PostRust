//! Entry-point interface validation and the call-graph recursion check.

use super::Checker;
use crate::error::{CompileError, Span, rule};
use crate::ir::*;

impl<'a> Checker<'a> {
    pub(super) fn check_entry_points(&mut self) -> Result<(), CompileError> {
        let mut entry_points = Vec::new();
        let mut seen: Vec<(ShaderStage, String)> = Vec::new();
        for function_id in 0..self.module.functions.len() as FunctionId {
            let function = self.module.functions[function_id as usize].clone();
            let Some(stage) = function.stage else {
                continue;
            };
            if seen
                .iter()
                .any(|(seen_stage, name)| *seen_stage == stage && *name == function.name)
            {
                return Err(self.error_at(
                    function.span,
                    rule::ENTRY_DUPLICATE,
                    format!("duplicate {:?} entry point `{}`", stage, function.name),
                ));
            }
            seen.push((stage, function.name.clone()));
            let mut inputs = Vec::new();
            let mut outputs = Vec::new();
            for param in &function.params {
                self.flatten_io(
                    IoContext {
                        stage,
                        direction: IoDirection::Input,
                    },
                    IoSource {
                        attrs: &param.attrs,
                        ty: param.ty,
                        name: &param.name,
                        span: param.span,
                    },
                    &mut inputs,
                )?;
            }
            if let Some(return_type) = function.return_type {
                self.flatten_io(
                    IoContext {
                        stage,
                        direction: IoDirection::Output,
                    },
                    IoSource {
                        attrs: &function.return_attrs,
                        ty: return_type,
                        name: "",
                        span: function.span,
                    },
                    &mut outputs,
                )?;
            }
            self.validate_io_list(&inputs, function.span)?;
            self.validate_io_list(&outputs, function.span)?;
            if stage == ShaderStage::Vertex
                && !outputs
                    .iter()
                    .any(|io| io.binding == IoBinding::Builtin(Builtin::Position))
            {
                return Err(self.error_at(
                    function.span,
                    rule::ENTRY_MISSING_POSITION,
                    "a vertex entry point must write `@builtin(position)`",
                ));
            }
            entry_points.push(EntryPoint {
                stage,
                name: function.name,
                function: function_id,
                inputs,
                outputs,
            });
        }
        self.module.entry_points = entry_points;
        Ok(())
    }

    fn flatten_io(
        &mut self,
        context: IoContext,
        source: IoSource<'_>,
        out: &mut Vec<IoVariable>,
    ) -> Result<(), CompileError> {
        let IoContext { stage, direction } = context;
        let IoSource {
            attrs,
            ty,
            name,
            span,
        } = source;
        let binding = self.io_binding(attrs, span)?;
        if let Some((binding, invariant)) = binding {
            self.validate_io_binding(stage, direction, binding, invariant, ty, span)?;
            out.push(IoVariable {
                name: name.to_string(),
                ty,
                binding,
                invariant,
            });
            return Ok(());
        }
        if !attrs.is_empty() {
            return Err(self.error_at(
                span,
                rule::ENTRY_INVARIANT_PLACEMENT,
                "`@invariant` requires a `@builtin(position)` output",
            ));
        }
        if let Type::Struct(struct_ty) = self.module.ty(ty).clone() {
            for member in &struct_ty.members {
                let member_span = member.span;
                let Some((binding, invariant)) = self.io_binding(&member.attrs, member_span)?
                else {
                    return Err(self.error_at(
                        member_span,
                        rule::ENTRY_STRUCT_BINDING,
                        format!(
                            "member `{}` of entry-point struct `{}` has no @location or @builtin",
                            member.name, struct_ty.name
                        ),
                    ));
                };
                self.validate_io_binding(
                    stage,
                    direction,
                    binding,
                    invariant,
                    member.ty,
                    member_span,
                )?;
                out.push(IoVariable {
                    name: member.name.clone(),
                    ty: member.ty,
                    binding,
                    invariant,
                });
            }
            return Ok(());
        }
        Err(self.error_at(
            span,
            rule::ENTRY_MISSING_BINDING,
            "an entry-point parameter or result needs @location or @builtin",
        ))
    }

    fn io_binding(
        &self,
        attrs: &[Attribute],
        span: Span,
    ) -> Result<Option<(IoBinding, bool)>, CompileError> {
        let mut binding = None;
        let mut invariant = false;
        for attr in attrs {
            match attr {
                Attribute::Location(location) => {
                    if binding.is_some() {
                        return Err(self.error_at(
                            span,
                            rule::ENTRY_BINDING_TYPE,
                            "an IO value cannot have both @location and @builtin",
                        ));
                    }
                    binding = Some(IoBinding::Location(*location));
                }
                Attribute::Builtin(builtin) => {
                    if binding.is_some() {
                        return Err(self.error_at(
                            span,
                            rule::ENTRY_BINDING_TYPE,
                            "an IO value cannot have both @location and @builtin",
                        ));
                    }
                    binding = Some(IoBinding::Builtin(*builtin));
                }
                Attribute::Invariant => invariant = true,
                _ => {
                    return Err(self.error_at(
                        span,
                        rule::ENTRY_BINDING_TYPE,
                        "this attribute is not valid on entry-point IO",
                    ));
                }
            }
        }
        Ok(binding.map(|binding| (binding, invariant)))
    }

    fn validate_io_binding(
        &self,
        stage: ShaderStage,
        direction: IoDirection,
        binding: IoBinding,
        invariant: bool,
        ty: TypeId,
        span: Span,
    ) -> Result<(), CompileError> {
        match binding {
            IoBinding::Location(_) => {
                let valid = match self.module.ty(ty) {
                    Type::I32 | Type::U32 | Type::F32 => true,
                    Type::Vector { scalar, .. } => scalar.is_numeric(),
                    _ => false,
                };
                if !valid {
                    return Err(self.error_at(
                        span,
                        rule::ENTRY_BINDING_TYPE,
                        "a @location IO value must be a numeric scalar or vector",
                    ));
                }
                if invariant {
                    return Err(self.error_at(
                        span,
                        rule::ENTRY_INVARIANT_PLACEMENT,
                        "`@invariant` is only valid on a position builtin",
                    ));
                }
            }
            IoBinding::Builtin(Builtin::VertexIndex) => {
                if ty != U32_TYPE {
                    return Err(self.error_at(
                        span,
                        rule::ENTRY_BINDING_TYPE,
                        "`@builtin(vertex_index)` must be u32",
                    ));
                }
                if stage != ShaderStage::Vertex || direction != IoDirection::Input {
                    return Err(self.error_at(
                        span,
                        rule::ENTRY_BUILTIN_STAGE,
                        "`@builtin(vertex_index)` is only a vertex-stage input",
                    ));
                }
                if invariant {
                    return Err(self.error_at(
                        span,
                        rule::ENTRY_INVARIANT_PLACEMENT,
                        "`@invariant` is only valid on a position builtin",
                    ));
                }
            }
            IoBinding::Builtin(Builtin::Position) => {
                let is_vec4_f32 = matches!(
                    self.module.ty(ty),
                    Type::Vector {
                        size: VectorSize::Four,
                        scalar: ScalarType::F32
                    }
                );
                if !is_vec4_f32 {
                    return Err(self.error_at(
                        span,
                        rule::ENTRY_BINDING_TYPE,
                        "`@builtin(position)` must be vec4<f32>",
                    ));
                }
                let valid_stage = matches!(
                    (stage, direction),
                    (ShaderStage::Vertex, IoDirection::Output)
                        | (ShaderStage::Fragment, IoDirection::Input)
                );
                if !valid_stage {
                    return Err(self.error_at(
                        span,
                        rule::ENTRY_BUILTIN_STAGE,
                        "`@builtin(position)` is a vertex output or fragment input",
                    ));
                }
                if invariant && !(stage == ShaderStage::Vertex && direction == IoDirection::Output)
                {
                    return Err(self.error_at(
                        span,
                        rule::ENTRY_INVARIANT_PLACEMENT,
                        "`@invariant` is only valid on a vertex position output",
                    ));
                }
            }
        }
        Ok(())
    }

    fn validate_io_list(&self, ios: &[IoVariable], span: Span) -> Result<(), CompileError> {
        let mut locations = Vec::new();
        let mut builtins = Vec::new();
        for io in ios {
            match io.binding {
                IoBinding::Location(location) => {
                    if locations.contains(&location) {
                        return Err(self.error_at(
                            span,
                            rule::ENTRY_DUPLICATE_LOCATION,
                            format!("location {location} is used twice in one interface"),
                        ));
                    }
                    locations.push(location);
                }
                IoBinding::Builtin(builtin) => {
                    if builtins.contains(&builtin) {
                        return Err(self.error_at(
                            span,
                            rule::ENTRY_DUPLICATE_BUILTIN,
                            format!("builtin `{builtin:?}` is used twice in one interface"),
                        ));
                    }
                    builtins.push(builtin);
                }
            }
        }
        Ok(())
    }

    pub(super) fn check_recursion(&mut self) -> Result<(), CompileError> {
        fn visit(
            checker: &Checker<'_>,
            edges: &[Vec<FunctionId>],
            id: FunctionId,
            colors: &mut [u8],
        ) -> Result<(), CompileError> {
            let index = id as usize;
            if colors[index] == 2 {
                return Ok(());
            }
            if colors[index] == 1 {
                let function = &checker.module.functions[index];
                return Err(checker.error_at(
                    function.span,
                    rule::CALL_RECURSION,
                    format!("function `{}` is recursive", function.name),
                ));
            }
            colors[index] = 1;
            for callee in &edges[index] {
                visit(checker, edges, *callee, colors)?;
            }
            colors[index] = 2;
            Ok(())
        }

        let mut edges = vec![Vec::new(); self.module.functions.len()];
        for (index, function) in self.module.functions.iter().enumerate() {
            for stmt in &function.body {
                collect_stmt_calls(stmt, &mut edges[index]);
            }
        }
        let mut colors = vec![0u8; self.module.functions.len()];
        for id in 0..self.module.functions.len() as FunctionId {
            visit(self, &edges, id, &mut colors)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct IoContext {
    stage: ShaderStage,
    direction: IoDirection,
}

struct IoSource<'a> {
    attrs: &'a [Attribute],
    ty: TypeId,
    name: &'a str,
    span: Span,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IoDirection {
    Input,
    Output,
}

fn collect_stmt_calls(stmt: &Stmt, calls: &mut Vec<FunctionId>) {
    match stmt {
        Stmt::Let { init, .. } => collect_expr_calls(init, calls),
        Stmt::Var { init, .. } => {
            if let Some(init) = init {
                collect_expr_calls(init, calls);
            }
        }
        Stmt::Assign { target, value, .. } => {
            collect_expr_calls(target, calls);
            collect_expr_calls(value, calls);
        }
        Stmt::Call { expr, .. } => collect_expr_calls(expr, calls),
        Stmt::If {
            condition,
            accept,
            reject,
            ..
        } => {
            collect_expr_calls(condition, calls);
            for stmt in accept {
                collect_stmt_calls(stmt, calls);
            }
            for stmt in reject {
                collect_stmt_calls(stmt, calls);
            }
        }
        Stmt::Loop { body, .. } | Stmt::Block { body, .. } => {
            for stmt in body {
                collect_stmt_calls(stmt, calls);
            }
        }
        Stmt::While {
            condition, body, ..
        } => {
            collect_expr_calls(condition, calls);
            for stmt in body {
                collect_stmt_calls(stmt, calls);
            }
        }
        Stmt::For {
            init,
            condition,
            continuing,
            body,
            ..
        } => {
            if let Some(init) = init {
                collect_stmt_calls(init, calls);
            }
            if let Some(condition) = condition {
                collect_expr_calls(condition, calls);
            }
            if let Some(continuing) = continuing {
                collect_stmt_calls(continuing, calls);
            }
            for stmt in body {
                collect_stmt_calls(stmt, calls);
            }
        }
        Stmt::Return { value, .. } => {
            if let Some(value) = value {
                collect_expr_calls(value, calls);
            }
        }
        Stmt::Discard { .. } => {}
    }
}

fn collect_expr_calls(expr: &Expr, calls: &mut Vec<FunctionId>) {
    match &expr.kind {
        ExprKind::Call { function, args } => {
            calls.push(*function);
            for arg in args {
                collect_expr_calls(arg, calls);
            }
        }
        ExprKind::Builtin { args, .. } | ExprKind::Construct { args } => {
            for arg in args {
                collect_expr_calls(arg, calls);
            }
        }
        ExprKind::Unary { expr, .. } => collect_expr_calls(expr, calls),
        ExprKind::Binary { left, right, .. } => {
            collect_expr_calls(left, calls);
            collect_expr_calls(right, calls);
        }
        ExprKind::Index { base, index } => {
            collect_expr_calls(base, calls);
            collect_expr_calls(index, calls);
        }
        ExprKind::Member { base, .. } | ExprKind::Swizzle { base, .. } => {
            collect_expr_calls(base, calls);
        }
        ExprKind::Bool(_)
        | ExprKind::Int { .. }
        | ExprKind::Float(_)
        | ExprKind::Param(_)
        | ExprKind::Local(_)
        | ExprKind::Global(_) => {}
    }
}
