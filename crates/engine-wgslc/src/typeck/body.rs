//! Function-body type checking: statements, expressions, constructors, builtins.
//!
//! Split from the module-level checker by change reason: the body
//! rules (inference, conversion, swizzles, builtins) evolve with
//! the expression surface, while module declarations and entry-point
//! interfaces are stable.

use super::Checker;
use crate::ast::*;
use crate::error::{CompileError, Span, rule};
use crate::ir::*;

#[derive(Clone, Debug)]
pub(super) struct ScopeVar {
    pub(super) name: String,
    pub(super) ty: TypeId,
    pub(super) value: ValueRef,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ValueRef {
    Param(u32),
    Local(LocalId),
}

#[derive(Default)]
pub(super) struct Scope {
    pub(super) frames: Vec<Vec<ScopeVar>>,
}

impl Scope {
    fn push(&mut self) {
        self.frames.push(Vec::new());
    }

    fn pop(&mut self) {
        self.frames.pop();
    }

    fn declare(
        &mut self,
        var: ScopeVar,
        span: Span,
        checker: &Checker<'_>,
    ) -> Result<(), CompileError> {
        let frame = self.frames.last_mut().expect("a scope frame is active");
        if frame.iter().any(|existing| existing.name == var.name) {
            return Err(checker.error_at(
                span,
                rule::TYPE_DUPLICATE_VARIABLE,
                format!("`{}` is already declared in this scope", var.name),
            ));
        }
        frame.push(var);
        Ok(())
    }

    fn resolve(&self, name: &str) -> Option<ScopeVar> {
        for frame in self.frames.iter().rev() {
            if let Some(var) = frame.iter().rev().find(|var| var.name == name) {
                return Some(var.clone());
            }
        }
        None
    }
}

pub(super) struct BodyChecker<'a, 'b> {
    pub(super) checker: &'a mut Checker<'b>,
    pub(super) return_type: Option<TypeId>,
    pub(super) stage: Option<ShaderStage>,
    pub(super) scope: Scope,
    pub(super) locals: Vec<Local>,
}

impl<'a, 'b> BodyChecker<'a, 'b> {
    pub(super) fn finish(self) -> Vec<Local> {
        self.locals
    }

    fn error_at(
        &self,
        span: Span,
        rule_name: &'static str,
        message: impl Into<String>,
    ) -> CompileError {
        self.checker.error_at(span, rule_name, message)
    }

    pub(super) fn check_stmt_list(&mut self, stmts: &[AstStmt]) -> Result<Vec<Stmt>, CompileError> {
        let mut checked = Vec::new();
        for stmt in stmts {
            checked.push(self.check_stmt(stmt)?);
        }
        Ok(checked)
    }

    fn check_block(&mut self, stmts: &[AstStmt]) -> Result<Vec<Stmt>, CompileError> {
        self.scope.push();
        let checked = self.check_stmt_list(stmts)?;
        self.scope.pop();
        Ok(checked)
    }

    fn check_stmt(&mut self, stmt: &AstStmt) -> Result<Stmt, CompileError> {
        match stmt {
            AstStmt::Let {
                name,
                ty,
                init,
                span,
            } => {
                let declared = ty
                    .as_ref()
                    .map(|ty| self.checker.resolve_type(ty))
                    .transpose()?;
                let mut init_expr = self.check_expr(init, declared)?;
                if init_expr.ty == VOID_TYPE {
                    return Err(self.error_at(
                        init.span,
                        rule::TYPE_MISMATCH,
                        "a `let` initializer must produce a value",
                    ));
                }
                if let Some(declared) = declared {
                    init_expr = self.coerce_expr(
                        init_expr,
                        declared,
                        rule::TYPE_MISMATCH,
                        "the initializer's type does not match the declared type",
                    )?;
                }
                let final_ty = declared.unwrap_or(init_expr.ty);
                if self.is_handle_or_runtime_sized(final_ty) {
                    return Err(self.error_at(
                        *span,
                        rule::TYPE_LOCAL_HANDLE,
                        "a local `let` must have a constructible value type",
                    ));
                }
                let local = self.add_local(name, final_ty, false, *span);
                self.scope.declare(
                    ScopeVar {
                        name: name.clone(),
                        ty: final_ty,
                        value: ValueRef::Local(local),
                    },
                    *span,
                    self.checker,
                )?;
                Ok(Stmt::Let {
                    local,
                    init: init_expr,
                    span: *span,
                })
            }
            AstStmt::Var {
                name,
                ty,
                init,
                span,
            } => {
                let declared = ty
                    .as_ref()
                    .map(|ty| self.checker.resolve_type(ty))
                    .transpose()?;
                let init_expr = match (declared, init) {
                    (Some(declared), Some(init)) => {
                        let expr = self.check_expr(init, Some(declared))?;
                        Some(self.coerce_expr(
                            expr,
                            declared,
                            rule::TYPE_MISMATCH,
                            "the initializer's type does not match the declared type",
                        )?)
                    }
                    (Some(_), None) => None,
                    (None, Some(init)) => Some(self.check_expr(init, None)?),
                    (None, None) => {
                        return Err(self.error_at(
                            *span,
                            rule::TYPE_VAR_DECLARATION,
                            "a `var` declaration needs a type or an initializer",
                        ));
                    }
                };
                let final_ty = declared.unwrap_or_else(|| init_expr.as_ref().unwrap().ty);
                if self.is_handle_or_runtime_sized(final_ty) {
                    return Err(self.error_at(
                        *span,
                        rule::TYPE_LOCAL_HANDLE,
                        "a local `var` must have a constructible value type",
                    ));
                }
                let local = self.add_local(name, final_ty, true, *span);
                self.scope.declare(
                    ScopeVar {
                        name: name.clone(),
                        ty: final_ty,
                        value: ValueRef::Local(local),
                    },
                    *span,
                    self.checker,
                )?;
                Ok(Stmt::Var {
                    local,
                    init: init_expr,
                    span: *span,
                })
            }
            AstStmt::Assign {
                target,
                value,
                span,
            } => {
                let target_expr = self.check_expr(target, None)?;
                if !self.is_lvalue(&target_expr) {
                    return Err(self.error_at(
                        target.span,
                        rule::TYPE_ASSIGNMENT_TARGET,
                        "the left-hand side is not an assignable variable or component",
                    ));
                }
                if let ExprKind::Swizzle { components, .. } = &target_expr.kind {
                    let mut unique = components.clone();
                    unique.sort_unstable();
                    unique.dedup();
                    if unique.len() != components.len() {
                        return Err(self.error_at(
                            target.span,
                            rule::TYPE_ASSIGNMENT_TARGET,
                            "a swizzle assignment cannot repeat a component",
                        ));
                    }
                }
                let value_expr = self.check_expr(value, Some(target_expr.ty))?;
                let value_expr = self.coerce_expr(
                    value_expr,
                    target_expr.ty,
                    rule::TYPE_ASSIGNMENT_MISMATCH,
                    "the assigned value's type does not match the target",
                )?;
                Ok(Stmt::Assign {
                    target: target_expr,
                    value: value_expr,
                    span: *span,
                })
            }
            AstStmt::Call { expr, span } => {
                let checked = self.check_expr(expr, None)?;
                if !matches!(
                    checked.kind,
                    ExprKind::Call { .. } | ExprKind::Builtin { .. }
                ) {
                    return Err(self.error_at(
                        *span,
                        rule::PARSE_EXPRESSION_STATEMENT,
                        "only a call can be an expression statement",
                    ));
                }
                Ok(Stmt::Call {
                    expr: checked,
                    span: *span,
                })
            }
            AstStmt::If {
                condition,
                accept,
                reject,
                span,
            } => {
                let condition = self.check_condition(condition)?;
                let accept = self.check_block(accept)?;
                let reject = reject
                    .as_ref()
                    .map(|reject| self.check_block(reject))
                    .transpose()?
                    .unwrap_or_default();
                Ok(Stmt::If {
                    condition,
                    accept,
                    reject,
                    span: *span,
                })
            }
            AstStmt::Loop { body, span } => Ok(Stmt::Loop {
                body: self.check_block(body)?,
                span: *span,
            }),
            AstStmt::While {
                condition,
                body,
                span,
            } => {
                let condition = self.check_condition(condition)?;
                Ok(Stmt::While {
                    condition,
                    body: self.check_block(body)?,
                    span: *span,
                })
            }
            AstStmt::For {
                init,
                condition,
                continuing,
                body,
                span,
            } => {
                self.scope.push();
                let init = init
                    .as_ref()
                    .map(|init| self.check_stmt(init))
                    .transpose()?
                    .map(Box::new);
                let condition = condition
                    .as_ref()
                    .map(|condition| self.check_condition(condition))
                    .transpose()?;
                let body = self.check_block(body)?;
                let continuing = continuing
                    .as_ref()
                    .map(|continuing| self.check_stmt(continuing))
                    .transpose()?
                    .map(Box::new);
                self.scope.pop();
                Ok(Stmt::For {
                    init,
                    condition,
                    continuing,
                    body,
                    span: *span,
                })
            }
            AstStmt::Return { value, span } => match self.return_type {
                Some(return_type) => {
                    let Some(value) = value else {
                        return Err(self.error_at(
                            *span,
                            rule::TYPE_RETURN_MISMATCH,
                            "this function must return a value",
                        ));
                    };
                    let value = self.check_expr(value, Some(return_type))?;
                    let value = self.coerce_expr(
                        value,
                        return_type,
                        rule::TYPE_RETURN_MISMATCH,
                        "the returned value's type does not match the function result",
                    )?;
                    Ok(Stmt::Return {
                        value: Some(value),
                        span: *span,
                    })
                }
                None => {
                    if let Some(value) = value {
                        return Err(self.error_at(
                            value.span,
                            rule::TYPE_RETURN_MISMATCH,
                            "a void function cannot return a value",
                        ));
                    }
                    Ok(Stmt::Return {
                        value: None,
                        span: *span,
                    })
                }
            },
            AstStmt::Discard { span } => {
                if self.stage != Some(ShaderStage::Fragment) {
                    return Err(self.error_at(
                        *span,
                        rule::TYPE_DISCARD_STAGE,
                        "`discard` is only valid in a fragment shader",
                    ));
                }
                Ok(Stmt::Discard { span: *span })
            }
            AstStmt::Block { body, span } => Ok(Stmt::Block {
                body: self.check_block(body)?,
                span: *span,
            }),
        }
    }

    fn check_condition(&mut self, condition: &AstExpr) -> Result<Expr, CompileError> {
        let condition = self.check_expr(condition, Some(BOOL_TYPE))?;
        if condition.ty != BOOL_TYPE {
            return Err(self.error_at(
                condition.span,
                rule::TYPE_CONDITION,
                "a condition must be `bool`",
            ));
        }
        Ok(condition)
    }

    fn add_local(&mut self, name: &str, ty: TypeId, mutable: bool, span: Span) -> LocalId {
        let id = self.locals.len() as LocalId;
        self.locals.push(Local {
            name: name.to_string(),
            ty,
            mutable,
            span,
        });
        id
    }

    fn is_handle_or_runtime_sized(&self, ty: TypeId) -> bool {
        match self.checker.module.ty(ty) {
            Type::RuntimeArray { .. } => true,
            Type::Struct(struct_ty) => struct_ty
                .members
                .iter()
                .any(|member| self.is_handle_or_runtime_sized(member.ty)),
            other => other.is_handle(),
        }
    }

    fn is_lvalue(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Local(id) => self
                .locals
                .get(*id as usize)
                .is_some_and(|local| local.mutable),
            ExprKind::Param(_) | ExprKind::Global(_) => false,
            ExprKind::Index { base, .. }
            | ExprKind::Member { base, .. }
            | ExprKind::Swizzle { base, .. } => self.is_lvalue(base),
            _ => false,
        }
    }

    fn check_expr(
        &mut self,
        expr: &AstExpr,
        expected: Option<TypeId>,
    ) -> Result<Expr, CompileError> {
        match &expr.kind {
            AstExprKind::Int { value, kind } => {
                self.check_int_literal(*value, *kind, expected, expr.span)
            }
            AstExprKind::Float(value) => Ok(Expr {
                kind: ExprKind::Float(*value),
                ty: F32_TYPE,
                span: expr.span,
            }),
            AstExprKind::Bool(value) => Ok(Expr {
                kind: ExprKind::Bool(*value),
                ty: BOOL_TYPE,
                span: expr.span,
            }),
            AstExprKind::Ident(name) => {
                if let Some(var) = self.scope.resolve(name) {
                    let kind = match var.value {
                        ValueRef::Param(index) => ExprKind::Param(index),
                        ValueRef::Local(id) => ExprKind::Local(id),
                    };
                    return Ok(Expr {
                        kind,
                        ty: var.ty,
                        span: expr.span,
                    });
                }
                if let Some(global) = self.checker.global_id(name) {
                    return Ok(Expr {
                        kind: ExprKind::Global(global),
                        ty: self.checker.module.globals[global as usize].ty,
                        span: expr.span,
                    });
                }
                Err(self.error_at(
                    expr.span,
                    rule::TYPE_UNKNOWN_IDENTIFIER,
                    format!("unknown identifier `{name}`"),
                ))
            }
            AstExprKind::Unary { op, expr: operand } => {
                self.check_unary(*op, operand, expected, expr.span)
            }
            AstExprKind::Binary { op, left, right } => {
                self.check_binary(*op, left, right, expr.span, expected)
            }
            AstExprKind::Call {
                name,
                type_args,
                args,
            } => {
                if let Some(type_args) = type_args {
                    self.check_typed_constructor(name, type_args, args, expr.span)
                } else {
                    self.check_call(name, args, expr.span, expected)
                }
            }
            AstExprKind::Index { base, index } => {
                let base_expr = self.check_expr(base, None)?;
                let index_expr = self.check_index(index)?;
                let ty = match self.checker.module.ty(base_expr.ty) {
                    Type::Vector { scalar, .. } => scalar.type_id(),
                    Type::Matrix { rows, scalar, .. } => self.checker.intern_type(Type::Vector {
                        size: *rows,
                        scalar: *scalar,
                    }),
                    Type::Array { element, .. } | Type::RuntimeArray { element } => *element,
                    _ => {
                        return Err(self.error_at(
                            expr.span,
                            rule::TYPE_INDEX_BASE,
                            "only vectors, matrices, and arrays can be indexed",
                        ));
                    }
                };
                Ok(Expr {
                    kind: ExprKind::Index {
                        base: Box::new(base_expr),
                        index: Box::new(index_expr),
                    },
                    ty,
                    span: expr.span,
                })
            }
            AstExprKind::Member { base, name } => {
                let base_expr = self.check_expr(base, None)?;
                match self.checker.module.ty(base_expr.ty).clone() {
                    Type::Struct(struct_ty) => {
                        let found = struct_ty
                            .members
                            .iter()
                            .enumerate()
                            .find(|(_, member)| member.name == *name)
                            .map(|(index, member)| (index as u32, member.ty));
                        let Some((member, ty)) = found else {
                            return Err(self.error_at(
                                expr.span,
                                rule::TYPE_UNKNOWN_MEMBER,
                                format!("struct `{}` has no member `{name}`", struct_ty.name),
                            ));
                        };
                        Ok(Expr {
                            kind: ExprKind::Member {
                                base: Box::new(base_expr),
                                member,
                            },
                            ty,
                            span: expr.span,
                        })
                    }
                    Type::Vector { size, scalar } => {
                        let components = swizzle_components(name).ok_or_else(|| {
                            self.error_at(
                                expr.span,
                                rule::TYPE_INVALID_SWIZZLE,
                                format!("`{name}` is not a valid vector swizzle"),
                            )
                        })?;
                        if components.len() > size.components() as usize
                            || components
                                .iter()
                                .any(|component| *component >= size.components())
                        {
                            return Err(self.error_at(
                                expr.span,
                                rule::TYPE_INVALID_SWIZZLE,
                                format!("swizzle `{name}` has more components than the vector"),
                            ));
                        }
                        let ty = if components.len() == 1 {
                            scalar.type_id()
                        } else {
                            let size = VectorSize::from_components(components.len() as u8)
                                .expect("swizzle length is 2..=4");
                            self.checker.intern_type(Type::Vector { size, scalar })
                        };
                        Ok(Expr {
                            kind: ExprKind::Swizzle {
                                base: Box::new(base_expr),
                                components,
                            },
                            ty,
                            span: expr.span,
                        })
                    }
                    _ => Err(self.error_at(
                        expr.span,
                        rule::TYPE_MEMBER_BASE,
                        "member access requires a struct or vector",
                    )),
                }
            }
        }
    }

    fn check_int_literal(
        &mut self,
        value: u64,
        kind: IntKind,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Expr, CompileError> {
        let value = i128::from(value);
        match kind {
            IntKind::Abstract => match expected {
                Some(F32_TYPE) => Ok(Expr {
                    kind: ExprKind::Float(value as f32),
                    ty: F32_TYPE,
                    span,
                }),
                Some(U32_TYPE) => {
                    if value > i128::from(u32::MAX) {
                        return Err(self.error_at(
                            span,
                            rule::TYPE_INTEGER_RANGE,
                            "integer literal does not fit in u32",
                        ));
                    }
                    Ok(Expr {
                        kind: ExprKind::Int {
                            value,
                            kind: IntKind::U32,
                        },
                        ty: U32_TYPE,
                        span,
                    })
                }
                _ => {
                    if value > i128::from(i32::MAX) {
                        return Err(self.error_at(
                            span,
                            rule::TYPE_INTEGER_RANGE,
                            "integer literal does not fit in i32",
                        ));
                    }
                    Ok(Expr {
                        kind: ExprKind::Int {
                            value,
                            kind: IntKind::Abstract,
                        },
                        ty: I32_TYPE,
                        span,
                    })
                }
            },
            IntKind::I32 => {
                if value > i128::from(i32::MAX) {
                    return Err(self.error_at(
                        span,
                        rule::TYPE_INTEGER_RANGE,
                        "integer literal does not fit in i32",
                    ));
                }
                Ok(Expr {
                    kind: ExprKind::Int {
                        value,
                        kind: IntKind::I32,
                    },
                    ty: I32_TYPE,
                    span,
                })
            }
            IntKind::U32 => {
                if value > i128::from(u32::MAX) {
                    return Err(self.error_at(
                        span,
                        rule::TYPE_INTEGER_RANGE,
                        "integer literal does not fit in u32",
                    ));
                }
                Ok(Expr {
                    kind: ExprKind::Int {
                        value,
                        kind: IntKind::U32,
                    },
                    ty: U32_TYPE,
                    span,
                })
            }
        }
    }

    fn check_unary(
        &mut self,
        op: UnaryOp,
        operand: &AstExpr,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Expr, CompileError> {
        // `-2147483648` must be expressible even though the positive
        // magnitude is one past i32::MAX, so an abstract integer literal
        // under unary minus is resolved here rather than as a positive
        // literal first.
        if op == UnaryOp::Neg
            && let AstExprKind::Int { value, kind } = &operand.kind
            && *kind != IntKind::U32
        {
            let negative = -i128::from(*value);
            let target = match expected {
                Some(F32_TYPE) => F32_TYPE,
                Some(U32_TYPE) => {
                    if negative != 0 {
                        return Err(self.error_at(
                            span,
                            rule::TYPE_INTEGER_RANGE,
                            "a negative literal does not fit in u32",
                        ));
                    }
                    U32_TYPE
                }
                _ => I32_TYPE,
            };
            if target == F32_TYPE {
                return Ok(Expr {
                    kind: ExprKind::Float(negative as f32),
                    ty: F32_TYPE,
                    span,
                });
            }
            if target == I32_TYPE && negative < i128::from(i32::MIN) {
                return Err(self.error_at(
                    span,
                    rule::TYPE_INTEGER_RANGE,
                    "integer literal does not fit in i32",
                ));
            }
            return Ok(Expr {
                kind: ExprKind::Int {
                    value: negative,
                    kind: IntKind::I32,
                },
                ty: I32_TYPE,
                span,
            });
        }
        let operand = self.check_expr(operand, expected)?;
        let ty = match self.checker.module.ty(operand.ty) {
            Type::I32 if op == UnaryOp::Neg => I32_TYPE,
            Type::F32 if op == UnaryOp::Neg => F32_TYPE,
            Type::Vector { size, scalar }
                if op == UnaryOp::Neg && matches!(scalar, ScalarType::I32 | ScalarType::F32) =>
            {
                self.checker.intern_type(Type::Vector {
                    size: *size,
                    scalar: *scalar,
                })
            }
            Type::Bool if op == UnaryOp::Not => BOOL_TYPE,
            Type::Vector { size, scalar } if op == UnaryOp::Not && *scalar == ScalarType::Bool => {
                self.checker.intern_type(Type::Vector {
                    size: *size,
                    scalar: *scalar,
                })
            }
            Type::I32 | Type::U32 if op == UnaryOp::BitNot => operand.ty,
            Type::Vector { size, scalar } if op == UnaryOp::BitNot && scalar.is_integer() => {
                self.checker.intern_type(Type::Vector {
                    size: *size,
                    scalar: *scalar,
                })
            }
            _ => {
                return Err(self.error_at(
                    span,
                    rule::TYPE_UNARY_OPERAND,
                    format!("operator `{op:?}` is not defined for this operand type"),
                ));
            }
        };
        Ok(Expr {
            kind: ExprKind::Unary {
                op,
                expr: Box::new(operand),
            },
            ty,
            span,
        })
    }

    fn check_index(&mut self, index: &AstExpr) -> Result<Expr, CompileError> {
        let expr = self.check_expr(index, Some(I32_TYPE))?;
        if expr.ty == I32_TYPE || expr.ty == U32_TYPE {
            return Ok(expr);
        }
        Err(self.error_at(
            expr.span,
            rule::TYPE_INDEX_TYPE,
            "an index must be an i32 or u32 value",
        ))
    }

    fn coerce_expr(
        &mut self,
        expr: Expr,
        expected: TypeId,
        rule_name: &'static str,
        message: &str,
    ) -> Result<Expr, CompileError> {
        if expr.ty == expected {
            return Ok(expr);
        }
        if let ExprKind::Int { value, kind } = expr.kind
            && kind == IntKind::Abstract
        {
            match expected {
                I32_TYPE if value >= i128::from(i32::MIN) && value <= i128::from(i32::MAX) => {
                    return Ok(Expr {
                        kind: ExprKind::Int {
                            value,
                            kind: IntKind::I32,
                        },
                        ty: I32_TYPE,
                        span: expr.span,
                    });
                }
                U32_TYPE if value >= 0 && value <= i128::from(u32::MAX) => {
                    return Ok(Expr {
                        kind: ExprKind::Int {
                            value,
                            kind: IntKind::U32,
                        },
                        ty: U32_TYPE,
                        span: expr.span,
                    });
                }
                F32_TYPE => {
                    return Ok(Expr {
                        kind: ExprKind::Float(value as f32),
                        ty: F32_TYPE,
                        span: expr.span,
                    });
                }
                _ => {}
            }
        }
        Err(self.error_at(
            expr.span,
            rule_name,
            format!(
                "{message}: expected {}, found {}",
                self.type_name(expected),
                self.type_name(expr.ty)
            ),
        ))
    }

    fn type_name(&self, ty: TypeId) -> String {
        if ty == VOID_TYPE {
            return "void".to_string();
        }
        match self.checker.module.ty(ty) {
            Type::Bool => "bool".to_string(),
            Type::I32 => "i32".to_string(),
            Type::U32 => "u32".to_string(),
            Type::F32 => "f32".to_string(),
            Type::Void => "void".to_string(),
            Type::Vector { size, scalar } => {
                format!("vec{}<{}>", size.components(), scalar_name(*scalar))
            }
            Type::Matrix {
                columns,
                rows,
                scalar,
            } => format!(
                "mat{}x{}<{}>",
                columns.components(),
                rows.components(),
                scalar_name(*scalar)
            ),
            Type::Array { element, count } => {
                format!("array<{}, {}>", self.type_name(*element), count)
            }
            Type::RuntimeArray { element } => {
                format!("array<{}>", self.type_name(*element))
            }
            Type::Struct(struct_ty) => struct_ty.name.clone(),
            Type::Texture2D { sample_type } => {
                format!("texture_2d<{}>", scalar_name(*sample_type))
            }
            Type::TextureDepth2D => "texture_depth_2d".to_string(),
            Type::Sampler => "sampler".to_string(),
            Type::SamplerComparison => "sampler_comparison".to_string(),
        }
    }

    fn check_binary(
        &mut self,
        op: BinaryOp,
        left: &AstExpr,
        right: &AstExpr,
        span: Span,
        expected: Option<TypeId>,
    ) -> Result<Expr, CompileError> {
        // Comparisons and logical operators choose their own operand
        // types; every other operator propagates the expected result
        // type into constructors and literals.
        let hint = if op.is_comparison() || op.is_logical() {
            None
        } else {
            expected
        };
        let left = self.check_expr(left, hint)?;
        let right = self.check_expr(right, hint)?;
        let (left, right) = self.unify_operands_for(op, left, right, span)?;
        let ty = self.binary_result_type(op, left.ty, right.ty, span)?;
        Ok(Expr {
            kind: ExprKind::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            },
            ty,
            span,
        })
    }

    fn unify_operands(
        &mut self,
        left: Expr,
        right: Expr,
        span: Span,
    ) -> Result<(Expr, Expr), CompileError> {
        self.unify_operands_impl(None, left, right, span)
    }

    fn unify_operands_for(
        &mut self,
        op: BinaryOp,
        left: Expr,
        right: Expr,
        span: Span,
    ) -> Result<(Expr, Expr), CompileError> {
        self.unify_operands_impl(Some(op), left, right, span)
    }

    fn unify_operands_impl(
        &mut self,
        op: Option<BinaryOp>,
        left: Expr,
        right: Expr,
        span: Span,
    ) -> Result<(Expr, Expr), CompileError> {
        if left.ty == right.ty {
            return Ok((left, right));
        }
        if matches!(
            left.kind,
            ExprKind::Int {
                kind: IntKind::Abstract,
                ..
            }
        ) && let Some(target) = self.operand_scalar_type(right.ty)
        {
            let left = self.coerce_expr(
                left,
                target,
                rule::TYPE_BINARY_OPERANDS,
                "the integer literal cannot take the other operand's type",
            )?;
            return Ok((left, right));
        }
        if matches!(
            right.kind,
            ExprKind::Int {
                kind: IntKind::Abstract,
                ..
            }
        ) && let Some(target) = self.operand_scalar_type(left.ty)
        {
            let right = self.coerce_expr(
                right,
                target,
                rule::TYPE_BINARY_OPERANDS,
                "the integer literal cannot take the other operand's type",
            )?;
            return Ok((left, right));
        }
        // Multiplication and division have scalar/vector/matrix shape
        // combinations; their result-type rules reject the invalid
        // combinations, so the operands themselves need only be numeric.
        if matches!(op, Some(BinaryOp::Mul | BinaryOp::Div)) {
            return Ok((left, right));
        }
        Err(self.error_at(
            span,
            rule::TYPE_BINARY_OPERANDS,
            format!(
                "operands have incompatible types {} and {}",
                self.type_name(left.ty),
                self.type_name(right.ty)
            ),
        ))
    }

    fn operand_scalar_type(&self, ty: TypeId) -> Option<TypeId> {
        match self.checker.module.ty(ty) {
            Type::I32 | Type::U32 | Type::F32 => Some(ty),
            Type::Vector { scalar, .. } | Type::Matrix { scalar, .. } if scalar.is_numeric() => {
                Some(scalar.type_id())
            }
            _ => None,
        }
    }

    fn binary_result_type(
        &mut self,
        op: BinaryOp,
        left: TypeId,
        right: TypeId,
        span: Span,
    ) -> Result<TypeId, CompileError> {
        let left_ty = self.checker.module.ty(left).clone();
        let right_ty = self.checker.module.ty(right).clone();
        let same_numeric_scalar =
            left == right && matches!(left_ty, Type::I32 | Type::U32 | Type::F32);
        let same_integer_scalar = left == right && matches!(left_ty, Type::I32 | Type::U32);
        let same_numeric_vector =
            left == right && matches!(left_ty, Type::Vector { scalar, .. } if scalar.is_numeric());
        let same_integer_vector =
            left == right && matches!(left_ty, Type::Vector { scalar, .. } if scalar.is_integer());
        let same_numeric_matrix =
            left == right && matches!(left_ty, Type::Matrix { scalar, .. } if scalar.is_numeric());
        let result = match op {
            BinaryOp::Add | BinaryOp::Sub => {
                if same_numeric_scalar || same_numeric_vector || same_numeric_matrix {
                    Some(left)
                } else {
                    None
                }
            }
            BinaryOp::Mul => self.multiply_type(&left_ty, &right_ty),
            BinaryOp::Div => {
                if same_numeric_scalar || same_numeric_vector {
                    Some(left)
                } else if let (Type::Vector { scalar, .. }, Type::I32 | Type::U32 | Type::F32) =
                    (&left_ty, &right_ty)
                {
                    if scalar.is_numeric() && scalar.type_id() == right {
                        Some(left)
                    } else {
                        None
                    }
                } else if let (Type::Matrix { scalar, .. }, Type::F32) = (&left_ty, &right_ty) {
                    if *scalar == ScalarType::F32 {
                        Some(left)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            BinaryOp::Rem => {
                if same_integer_scalar || same_integer_vector {
                    Some(left)
                } else {
                    None
                }
            }
            BinaryOp::Shl | BinaryOp::Shr => {
                let left_ok = matches!(left_ty, Type::I32 | Type::U32)
                    || matches!(left_ty, Type::Vector { scalar, .. } if scalar.is_integer());
                let right_ok = matches!(right_ty, Type::I32 | Type::U32)
                    || matches!(right_ty, Type::Vector { scalar, .. } if scalar.is_integer());
                if left_ok && right_ok {
                    Some(left)
                } else {
                    None
                }
            }
            BinaryOp::BitAnd | BinaryOp::BitXor | BinaryOp::BitOr => {
                if same_integer_scalar || same_integer_vector {
                    Some(left)
                } else {
                    None
                }
            }
            BinaryOp::LogicalAnd | BinaryOp::LogicalOr => {
                if left == BOOL_TYPE && right == BOOL_TYPE {
                    Some(BOOL_TYPE)
                } else {
                    None
                }
            }
            BinaryOp::Equal | BinaryOp::NotEqual => {
                if left == right {
                    match left_ty {
                        Type::Bool | Type::I32 | Type::U32 | Type::F32 => Some(BOOL_TYPE),
                        Type::Vector { size, .. } => Some(self.checker.intern_type(Type::Vector {
                            size,
                            scalar: ScalarType::Bool,
                        })),
                        _ => None,
                    }
                } else {
                    None
                }
            }
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => {
                if left == right {
                    match left_ty {
                        Type::I32 | Type::U32 | Type::F32 => Some(BOOL_TYPE),
                        Type::Vector { size, scalar } if scalar.is_numeric() => {
                            Some(self.checker.intern_type(Type::Vector {
                                size,
                                scalar: ScalarType::Bool,
                            }))
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            }
        };
        result.ok_or_else(|| {
            self.error_at(
                span,
                rule::TYPE_BINARY_OPERANDS,
                format!(
                    "operator `{op:?}` is not defined for {} and {}",
                    self.type_name(left),
                    self.type_name(right)
                ),
            )
        })
    }

    fn multiply_type(&mut self, left: &Type, right: &Type) -> Option<TypeId> {
        match (left, right) {
            (Type::I32, Type::I32) | (Type::U32, Type::U32) | (Type::F32, Type::F32) => {
                Some(match left {
                    Type::I32 => I32_TYPE,
                    Type::U32 => U32_TYPE,
                    _ => F32_TYPE,
                })
            }
            (Type::Vector { size, scalar }, Type::I32 | Type::U32 | Type::F32)
            | (Type::I32 | Type::U32 | Type::F32, Type::Vector { size, scalar }) => {
                let scalar_ty = match (left, right) {
                    (Type::Vector { .. }, other) | (other, Type::Vector { .. }) => other,
                    _ => unreachable!(),
                };
                let scalar_ty = scalar_ty.scalar()?;
                if scalar_ty == *scalar && scalar.is_numeric() {
                    Some(self.checker.intern_type(Type::Vector {
                        size: *size,
                        scalar: *scalar,
                    }))
                } else {
                    None
                }
            }
            (
                Type::Vector { size, scalar },
                Type::Vector {
                    size: right_size,
                    scalar: right_scalar,
                },
            ) => {
                if size == right_size && scalar == right_scalar && scalar.is_numeric() {
                    Some(self.checker.intern_type(Type::Vector {
                        size: *size,
                        scalar: *scalar,
                    }))
                } else {
                    None
                }
            }
            (Type::Matrix { scalar, .. }, Type::F32) | (Type::F32, Type::Matrix { scalar, .. }) => {
                if *scalar == ScalarType::F32 {
                    let matrix = if matches!(left, Type::Matrix { .. }) {
                        left.clone()
                    } else {
                        right.clone()
                    };
                    Some(self.checker.intern_type(matrix))
                } else {
                    None
                }
            }
            (
                Type::Matrix {
                    columns,
                    rows,
                    scalar,
                },
                Type::Vector {
                    size,
                    scalar: vector_scalar,
                },
            ) => {
                if *scalar == ScalarType::F32
                    && *vector_scalar == ScalarType::F32
                    && columns == size
                {
                    Some(self.checker.intern_type(Type::Vector {
                        size: *rows,
                        scalar: *scalar,
                    }))
                } else {
                    None
                }
            }
            (
                Type::Vector { size, scalar },
                Type::Matrix {
                    columns,
                    rows,
                    scalar: matrix_scalar,
                },
            ) => {
                if *scalar == ScalarType::F32 && matrix_scalar == scalar && rows == size {
                    Some(self.checker.intern_type(Type::Vector {
                        size: *columns,
                        scalar: *scalar,
                    }))
                } else {
                    None
                }
            }
            (
                Type::Matrix {
                    columns: _,
                    rows: left_rows,
                    scalar: left_scalar,
                },
                Type::Matrix {
                    columns: right_columns,
                    rows: _,
                    scalar: right_scalar,
                },
            ) => {
                if left_scalar == right_scalar
                    && *left_scalar == ScalarType::F32
                    && left_rows == right_columns
                {
                    Some(self.checker.intern_type(Type::Matrix {
                        columns: *right_columns,
                        rows: *left_rows,
                        scalar: *left_scalar,
                    }))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn check_call(
        &mut self,
        name: &str,
        args: &[AstExpr],
        span: Span,
        expected: Option<TypeId>,
    ) -> Result<Expr, CompileError> {
        if let Some(function_id) = self.checker.function_id(name) {
            let function = self.checker.module.functions[function_id as usize].clone();
            if function.stage.is_some() {
                return Err(self.error_at(
                    span,
                    rule::TYPE_CALL_ENTRY_POINT,
                    "an entry point cannot be called as a function",
                ));
            }
            if args.len() != function.params.len() {
                return Err(self.error_at(
                    span,
                    rule::TYPE_CALL_ARITY,
                    format!(
                        "`{name}` expects {} argument(s), got {}",
                        function.params.len(),
                        args.len()
                    ),
                ));
            }
            let mut checked = Vec::new();
            for (arg, param) in args.iter().zip(&function.params) {
                let value = self.check_expr(arg, Some(param.ty))?;
                checked.push(self.coerce_expr(
                    value,
                    param.ty,
                    rule::TYPE_CALL_ARGUMENT,
                    "the argument's type does not match the parameter",
                )?);
            }
            return Ok(Expr {
                kind: ExprKind::Call {
                    function: function_id,
                    args: checked,
                },
                ty: function.return_type.unwrap_or(VOID_TYPE),
                span,
            });
        }
        self.check_builtin(name, args, span, expected)
    }

    fn check_builtin(
        &mut self,
        name: &str,
        args: &[AstExpr],
        span: Span,
        expected: Option<TypeId>,
    ) -> Result<Expr, CompileError> {
        match name {
            "vec2" | "vec3" | "vec4" => {
                let size = name.as_bytes()[3] - b'0';
                self.check_inferred_vector(size, args, span, expected)
            }
            "mat2x2" | "mat2x3" | "mat2x4" | "mat3x2" | "mat3x3" | "mat3x4" | "mat4x2"
            | "mat4x3" | "mat4x4" => self.check_inferred_matrix(name, args, span),
            "f32" | "i32" | "u32" | "bool" => self.check_scalar_conversion(name, args, span),
            "array" => Err(self.error_at(
                span,
                rule::TYPE_UNKNOWN_TYPE,
                "an array constructor requires an explicit `array<T, N>` type",
            )),
            "abs" => self.check_unary_numeric_builtin(BuiltinFunction::Abs, args, span),
            "sqrt" => self.check_float_builtin(BuiltinFunction::Sqrt, args, span),
            "normalize" => self.check_normalize(args, span),
            "dot" => self.check_dot(args, span),
            "pow" => self.check_pow(args, span),
            "min" | "max" => self.check_min_max(name, args, span, expected),
            "clamp" => self.check_clamp(args, span, expected),
            "select" => self.check_select(args, span, expected),
            "textureDimensions" => self.check_texture_dimensions(args, span),
            "textureLoad" => self.check_texture_load(args, span),
            "textureSample" => self.check_texture_sample(args, span, false),
            "textureSampleLevel" => self.check_texture_sample_level(args, span),
            "textureSampleCompare" => self.check_texture_sample_compare(args, span),
            _ if name.starts_with("texture") || name.starts_with("sampler") => Err(self.error_at(
                span,
                rule::REFUSE_TEXTURE_BUILTIN,
                format!("texture builtin `{name}` is outside the measured WGSL subset"),
            )),
            _ if is_known_builtin(name) => Err(self.error_at(
                span,
                rule::REFUSE_BUILTIN_FUNCTION,
                format!("builtin `{name}` is outside the measured WGSL subset"),
            )),
            _ => Err(self.error_at(
                span,
                rule::TYPE_UNKNOWN_FUNCTION,
                format!("unknown function `{name}`"),
            )),
        }
    }

    fn check_unary_numeric_builtin(
        &mut self,
        function: BuiltinFunction,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        if args.len() != 1 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                "this builtin expects one argument",
            ));
        }
        let arg = self.check_expr(&args[0], None)?;
        let ok = match self.checker.module.ty(arg.ty) {
            Type::I32 | Type::U32 | Type::F32 => true,
            Type::Vector { scalar, .. } => scalar.is_numeric(),
            _ => false,
        };
        if !ok {
            return Err(self.error_at(
                arg.span,
                rule::TYPE_CALL_ARGUMENT,
                "this builtin expects a numeric scalar or vector",
            ));
        }
        let ty = arg.ty;
        Ok(Expr {
            kind: ExprKind::Builtin {
                function,
                args: vec![arg],
            },
            ty,
            span,
        })
    }

    fn check_float_builtin(
        &mut self,
        function: BuiltinFunction,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        if args.len() != 1 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                "this builtin expects one argument",
            ));
        }
        let arg = self.check_expr(&args[0], None)?;
        let ok = match self.checker.module.ty(arg.ty) {
            Type::F32 => true,
            Type::Vector { scalar, .. } => *scalar == ScalarType::F32,
            _ => false,
        };
        if !ok {
            return Err(self.error_at(
                arg.span,
                rule::TYPE_CALL_ARGUMENT,
                "this builtin expects an f32 scalar or vector",
            ));
        }
        let ty = arg.ty;
        Ok(Expr {
            kind: ExprKind::Builtin {
                function,
                args: vec![arg],
            },
            ty,
            span,
        })
    }

    fn check_normalize(&mut self, args: &[AstExpr], span: Span) -> Result<Expr, CompileError> {
        if args.len() != 1 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                "`normalize` expects one argument",
            ));
        }
        let arg = self.check_expr(&args[0], None)?;
        let ok = matches!(
            self.checker.module.ty(arg.ty),
            Type::Vector { scalar, .. } if *scalar == ScalarType::F32
        );
        if !ok {
            return Err(self.error_at(
                arg.span,
                rule::TYPE_CALL_ARGUMENT,
                "`normalize` expects an f32 vector",
            ));
        }
        let ty = arg.ty;
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: BuiltinFunction::Normalize,
                args: vec![arg],
            },
            ty,
            span,
        })
    }

    fn check_dot(&mut self, args: &[AstExpr], span: Span) -> Result<Expr, CompileError> {
        if args.len() != 2 {
            return Err(self.error_at(span, rule::TYPE_CALL_ARITY, "`dot` expects two arguments"));
        }
        let left = self.check_expr(&args[0], None)?;
        let right = self.check_expr(&args[1], Some(left.ty))?;
        let right = self.coerce_expr(
            right,
            left.ty,
            rule::TYPE_CALL_ARGUMENT,
            "`dot` arguments must have the same vector type",
        )?;
        let ok = matches!(
            self.checker.module.ty(left.ty),
            Type::Vector { scalar, .. } if *scalar == ScalarType::F32
        );
        if !ok {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARGUMENT,
                "`dot` expects two f32 vectors",
            ));
        }
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: BuiltinFunction::Dot,
                args: vec![left, right],
            },
            ty: F32_TYPE,
            span,
        })
    }

    fn check_pow(&mut self, args: &[AstExpr], span: Span) -> Result<Expr, CompileError> {
        if args.len() != 2 {
            return Err(self.error_at(span, rule::TYPE_CALL_ARITY, "`pow` expects two arguments"));
        }
        let left = self.check_expr(&args[0], None)?;
        let right = self.check_expr(&args[1], Some(left.ty))?;
        let right = self.coerce_expr(
            right,
            left.ty,
            rule::TYPE_CALL_ARGUMENT,
            "`pow` arguments must have the same type",
        )?;
        let ok = match self.checker.module.ty(left.ty) {
            Type::F32 => true,
            Type::Vector { scalar, .. } => *scalar == ScalarType::F32,
            _ => false,
        };
        if !ok {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARGUMENT,
                "`pow` expects f32 scalars or vectors",
            ));
        }
        let ty = left.ty;
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: BuiltinFunction::Pow,
                args: vec![left, right],
            },
            ty,
            span,
        })
    }

    fn check_min_max(
        &mut self,
        name: &str,
        args: &[AstExpr],
        span: Span,
        expected: Option<TypeId>,
    ) -> Result<Expr, CompileError> {
        if args.len() != 2 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                format!("`{name}` expects two arguments"),
            ));
        }
        let left = self.check_expr(&args[0], expected)?;
        let right = self.check_expr(&args[1], Some(left.ty))?;
        let (left, right) = self.unify_operands(left, right, span)?;
        let ok = match self.checker.module.ty(left.ty) {
            Type::I32 | Type::U32 | Type::F32 => true,
            Type::Vector { scalar, .. } => scalar.is_numeric(),
            _ => false,
        };
        if !ok {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARGUMENT,
                format!("`{name}` expects numeric scalars or vectors"),
            ));
        }
        let ty = left.ty;
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: if name == "min" {
                    BuiltinFunction::Min
                } else {
                    BuiltinFunction::Max
                },
                args: vec![left, right],
            },
            ty,
            span,
        })
    }

    fn check_clamp(
        &mut self,
        args: &[AstExpr],
        span: Span,
        expected: Option<TypeId>,
    ) -> Result<Expr, CompileError> {
        if args.len() != 3 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                "`clamp` expects three arguments",
            ));
        }
        let value = self.check_expr(&args[0], expected)?;
        let low = self.check_expr(&args[1], Some(value.ty))?;
        let high = self.check_expr(&args[2], Some(value.ty))?;
        let (value, low) = self.unify_operands(value, low, span)?;
        let (value, high) = self.unify_operands(value, high, span)?;
        let ok = match self.checker.module.ty(value.ty) {
            Type::I32 | Type::U32 | Type::F32 => true,
            Type::Vector { scalar, .. } => scalar.is_numeric(),
            _ => false,
        };
        if !ok {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARGUMENT,
                "`clamp` expects numeric scalars or vectors",
            ));
        }
        let ty = value.ty;
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: BuiltinFunction::Clamp,
                args: vec![value, low, high],
            },
            ty,
            span,
        })
    }

    fn check_select(
        &mut self,
        args: &[AstExpr],
        span: Span,
        expected: Option<TypeId>,
    ) -> Result<Expr, CompileError> {
        if args.len() != 3 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                "`select` expects three arguments",
            ));
        }
        let false_value = self.check_expr(&args[0], expected)?;
        let true_value = self.check_expr(&args[1], Some(false_value.ty))?;
        let (false_value, true_value) = self.unify_operands(false_value, true_value, span)?;
        let condition = self.check_expr(&args[2], None)?;
        let condition_ok = match self.checker.module.ty(false_value.ty) {
            Type::Bool | Type::I32 | Type::U32 | Type::F32 => condition.ty == BOOL_TYPE,
            Type::Vector { size, .. } => {
                condition.ty == BOOL_TYPE
                    || matches!(
                        self.checker.module.ty(condition.ty),
                        Type::Vector { size: condition_size, scalar: ScalarType::Bool }
                            if *condition_size == *size
                    )
            }
            _ => false,
        };
        if !condition_ok {
            return Err(self.error_at(
                condition.span,
                rule::TYPE_CALL_ARGUMENT,
                "`select`'s condition must be bool (or a matching bool vector)",
            ));
        }
        let ty = false_value.ty;
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: BuiltinFunction::Select,
                args: vec![false_value, true_value, condition],
            },
            ty,
            span,
        })
    }

    fn check_typed_constructor(
        &mut self,
        name: &str,
        type_args: &AstType,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        let ty = self.checker.resolve_type(type_args)?;
        match self.checker.module.ty(ty).clone() {
            Type::Vector { size, scalar } => {
                self.check_vector_constructor(size, scalar, ty, args, span)
            }
            Type::Matrix {
                columns,
                rows,
                scalar,
            } => self.check_matrix_constructor(columns, rows, scalar, ty, args, span),
            Type::Array { element, count } => {
                self.check_array_constructor(element, count, ty, args, span)
            }
            Type::RuntimeArray { .. } => Err(self.error_at(
                span,
                rule::TYPE_CONSTRUCTOR_ARITY,
                "a runtime-sized array cannot be constructed",
            )),
            _ => Err(self.error_at(
                span,
                rule::TYPE_UNKNOWN_TYPE,
                format!("`{name}` is not a constructible type in the measured WGSL subset"),
            )),
        }
    }

    fn check_vector_constructor(
        &mut self,
        size: VectorSize,
        scalar: ScalarType,
        ty: TypeId,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        if args.is_empty() {
            return Err(self.error_at(
                span,
                rule::TYPE_CONSTRUCTOR_ARITY,
                "a vector constructor needs arguments",
            ));
        }
        let target_scalar_ty = scalar.type_id();
        let mut checked = Vec::new();
        if args.len() == 1 {
            let arg = self.check_expr(&args[0], Some(ty))?;
            if arg.ty == ty {
                checked.push(arg);
                return Ok(Expr {
                    kind: ExprKind::Construct { args: checked },
                    ty,
                    span,
                });
            }
            match self.checker.module.ty(arg.ty) {
                Type::Vector {
                    size: arg_size,
                    scalar: arg_scalar,
                } if *arg_size == size && arg_scalar.is_numeric() && scalar.is_numeric() => {
                    checked.push(arg);
                    return Ok(Expr {
                        kind: ExprKind::Construct { args: checked },
                        ty,
                        span,
                    });
                }
                Type::Bool | Type::I32 | Type::U32 | Type::F32 => {
                    let arg = self.coerce_expr(
                        arg,
                        target_scalar_ty,
                        rule::TYPE_CONSTRUCTOR_ARGUMENT,
                        "the scalar cannot be converted to the vector's element type",
                    )?;
                    checked.push(arg);
                    return Ok(Expr {
                        kind: ExprKind::Construct { args: checked },
                        ty,
                        span,
                    });
                }
                _ => {}
            }
            return Err(self.error_at(
                arg.span,
                rule::TYPE_CONSTRUCTOR_ARGUMENT,
                "a one-argument vector constructor needs a scalar or a same-size vector",
            ));
        }

        let mut components = 0u8;
        for arg in args {
            let value = self.check_expr(arg, Some(target_scalar_ty))?;
            match self.checker.module.ty(value.ty) {
                Type::Bool | Type::I32 | Type::U32 | Type::F32 => {
                    let value = self.coerce_expr(
                        value,
                        target_scalar_ty,
                        rule::TYPE_CONSTRUCTOR_ARGUMENT,
                        "the component's type does not match the vector element type",
                    )?;
                    components += 1;
                    checked.push(value);
                }
                Type::Vector {
                    size: arg_size,
                    scalar: arg_scalar,
                } => {
                    if *arg_scalar != scalar {
                        return Err(self.error_at(
                            value.span,
                            rule::TYPE_CONSTRUCTOR_ARGUMENT,
                            "the vector component's element type does not match",
                        ));
                    }
                    components += arg_size.components();
                    checked.push(value);
                }
                _ => {
                    return Err(self.error_at(
                        value.span,
                        rule::TYPE_CONSTRUCTOR_ARGUMENT,
                        "vector constructor arguments must be scalars or vectors",
                    ));
                }
            }
        }
        if components != size.components() {
            return Err(self.error_at(
                span,
                rule::TYPE_CONSTRUCTOR_ARITY,
                format!(
                    "vec{} constructor needs {} components, got {components}",
                    size.components(),
                    size.components()
                ),
            ));
        }
        Ok(Expr {
            kind: ExprKind::Construct { args: checked },
            ty,
            span,
        })
    }

    fn check_matrix_constructor(
        &mut self,
        columns: VectorSize,
        rows: VectorSize,
        scalar: ScalarType,
        ty: TypeId,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        let mut checked = Vec::new();
        if args.len() == 1 {
            let arg = self.check_expr(&args[0], Some(ty))?;
            if arg.ty == ty {
                return Ok(Expr {
                    kind: ExprKind::Construct { args: vec![arg] },
                    ty,
                    span,
                });
            }
            return Err(self.error_at(
                arg.span,
                rule::TYPE_CONSTRUCTOR_ARGUMENT,
                "a one-argument matrix constructor needs a same-shape matrix",
            ));
        }
        if args.len() == columns.components() as usize {
            let column_ty = self
                .checker
                .intern_type(Type::Vector { size: rows, scalar });
            for arg in args {
                let value = self.check_expr(arg, Some(column_ty))?;
                checked.push(self.coerce_expr(
                    value,
                    column_ty,
                    rule::TYPE_CONSTRUCTOR_ARGUMENT,
                    "matrix columns must be f32 vectors of the row count",
                )?);
            }
        } else if args.len() == (columns.components() * rows.components()) as usize {
            let scalar_ty = scalar.type_id();
            for arg in args {
                let value = self.check_expr(arg, Some(scalar_ty))?;
                checked.push(self.coerce_expr(
                    value,
                    scalar_ty,
                    rule::TYPE_CONSTRUCTOR_ARGUMENT,
                    "matrix elements must be f32 scalars",
                )?);
            }
        } else {
            return Err(self.error_at(
                span,
                rule::TYPE_CONSTRUCTOR_ARITY,
                format!(
                    "mat{}x{} constructor needs {} column vectors or {} scalars",
                    columns.components(),
                    rows.components(),
                    columns.components(),
                    columns.components() * rows.components()
                ),
            ));
        }
        Ok(Expr {
            kind: ExprKind::Construct { args: checked },
            ty,
            span,
        })
    }

    fn check_array_constructor(
        &mut self,
        element: TypeId,
        count: u32,
        ty: TypeId,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        if args.len() != count as usize {
            return Err(self.error_at(
                span,
                rule::TYPE_CONSTRUCTOR_ARITY,
                format!(
                    "array constructor needs {count} element(s), got {}",
                    args.len()
                ),
            ));
        }
        let mut checked = Vec::new();
        for arg in args {
            let value = self.check_expr(arg, Some(element))?;
            checked.push(self.coerce_expr(
                value,
                element,
                rule::TYPE_CONSTRUCTOR_ARGUMENT,
                "the element's type does not match the array element type",
            )?);
        }
        Ok(Expr {
            kind: ExprKind::Construct { args: checked },
            ty,
            span,
        })
    }

    fn check_inferred_vector(
        &mut self,
        size: u8,
        args: &[AstExpr],
        span: Span,
        expected: Option<TypeId>,
    ) -> Result<Expr, CompileError> {
        if args.is_empty() {
            return Err(self.error_at(
                span,
                rule::TYPE_CONSTRUCTOR_ARITY,
                "a vector constructor needs arguments",
            ));
        }
        let expected_scalar =
            expected.and_then(|expected| match self.checker.module.ty(expected) {
                Type::Vector { scalar, .. } => Some(*scalar),
                _ => None,
            });
        let hint = expected_scalar.map(ScalarType::type_id);
        let mut checked = Vec::new();
        let mut element_types = Vec::new();
        for arg in args {
            let value = self.check_expr(arg, hint)?;
            let is_abstract = matches!(
                value.kind,
                ExprKind::Int {
                    kind: IntKind::Abstract,
                    ..
                }
            );
            match self.checker.module.ty(value.ty) {
                Type::Bool | Type::I32 | Type::U32 | Type::F32 => {
                    element_types.push((value.ty, value.span, is_abstract));
                }
                Type::Vector { scalar, .. } => {
                    element_types.push((scalar.type_id(), value.span, false));
                }
                _ => {
                    return Err(self.error_at(
                        value.span,
                        rule::TYPE_CONSTRUCTOR_ARGUMENT,
                        "vector constructor arguments must be scalars or vectors",
                    ));
                }
            }
            checked.push(value);
        }
        let scalar = if let Some(expected_scalar) = expected_scalar {
            let compatible = element_types
                .iter()
                .all(|(ty, _, is_abstract)| *ty == expected_scalar.type_id() || *is_abstract);
            if compatible {
                expected_scalar
            } else {
                inferred_scalar(&element_types).ok_or_else(|| {
                    self.error_at(
                        span,
                        rule::TYPE_CONSTRUCTOR_ARGUMENT,
                        "vector constructor arguments have incompatible element types",
                    )
                })?
            }
        } else {
            inferred_scalar(&element_types).ok_or_else(|| {
                self.error_at(
                    span,
                    rule::TYPE_CONSTRUCTOR_ARGUMENT,
                    "vector constructor arguments have incompatible element types",
                )
            })?
        };
        let ty = self.checker.intern_type(Type::Vector {
            size: VectorSize::from_components(size).expect("vector size is 2..=4"),
            scalar,
        });
        self.check_vector_constructor(
            VectorSize::from_components(size).unwrap(),
            scalar,
            ty,
            args,
            span,
        )
    }

    fn check_inferred_matrix(
        &mut self,
        name: &str,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        let columns = name.as_bytes()[3] - b'0';
        let rows = name.as_bytes()[5] - b'0';
        let columns_size = VectorSize::from_components(columns).unwrap();
        let rows_size = VectorSize::from_components(rows).unwrap();
        let ty = self.checker.intern_type(Type::Matrix {
            columns: columns_size,
            rows: rows_size,
            scalar: ScalarType::F32,
        });
        self.check_matrix_constructor(columns_size, rows_size, ScalarType::F32, ty, args, span)
    }

    fn check_scalar_conversion(
        &mut self,
        name: &str,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        if args.len() != 1 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                format!("`{name}` conversion expects one argument"),
            ));
        }
        let target = match name {
            "f32" => F32_TYPE,
            "i32" => I32_TYPE,
            "u32" => U32_TYPE,
            "bool" => BOOL_TYPE,
            _ => unreachable!(),
        };
        let arg = self.check_expr(&args[0], Some(target))?;
        let valid = matches!(
            (name, self.checker.module.ty(arg.ty)),
            ("bool", Type::Bool) | ("f32" | "i32" | "u32", Type::I32 | Type::U32 | Type::F32)
        );
        if !valid {
            return Err(self.error_at(
                arg.span,
                rule::TYPE_CONSTRUCTOR_ARGUMENT,
                format!("`{name}` cannot convert this argument type"),
            ));
        }
        Ok(Expr {
            kind: ExprKind::Construct { args: vec![arg] },
            ty: target,
            span,
        })
    }

    fn check_texture_dimensions(
        &mut self,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        if args.is_empty() || args.len() > 2 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                "`textureDimensions` expects a texture and an optional level",
            ));
        }
        let texture = self.check_expr(&args[0], None)?;
        if !self.checker.module.ty(texture.ty).is_texture() {
            return Err(self.error_at(
                texture.span,
                rule::TYPE_CALL_ARGUMENT,
                "`textureDimensions` expects a texture",
            ));
        }
        let mut checked = vec![texture];
        if let Some(level) = args.get(1) {
            let level = self.check_expr(level, Some(I32_TYPE))?;
            if level.ty != I32_TYPE && level.ty != U32_TYPE {
                return Err(self.error_at(
                    level.span,
                    rule::TYPE_CALL_ARGUMENT,
                    "the mip level must be an integer",
                ));
            }
            checked.push(level);
        }
        let ty = self.checker.intern_type(Type::Vector {
            size: VectorSize::Two,
            scalar: ScalarType::U32,
        });
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: BuiltinFunction::TextureDimensions,
                args: checked,
            },
            ty,
            span,
        })
    }

    fn check_texture_load(&mut self, args: &[AstExpr], span: Span) -> Result<Expr, CompileError> {
        if args.len() != 3 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                "`textureLoad` expects a texture, coordinates, and a level",
            ));
        }
        let texture = self.check_expr(&args[0], None)?;
        let coords = self.check_expr(&args[1], None)?;
        let level = self.check_expr(&args[2], Some(I32_TYPE))?;
        let result = self.texture_result_type(texture.ty).ok_or_else(|| {
            self.error_at(
                texture.span,
                rule::TYPE_CALL_ARGUMENT,
                "`textureLoad` expects a sampled or depth texture",
            )
        })?;
        let coords_ok = matches!(
            self.checker.module.ty(coords.ty),
            Type::Vector { size: VectorSize::Two, scalar }
                if *scalar == ScalarType::I32 || *scalar == ScalarType::U32
        );
        if !coords_ok {
            return Err(self.error_at(
                coords.span,
                rule::TYPE_CALL_ARGUMENT,
                "`textureLoad` coordinates must be vec2<i32> or vec2<u32>",
            ));
        }
        if level.ty != I32_TYPE && level.ty != U32_TYPE {
            return Err(self.error_at(
                level.span,
                rule::TYPE_CALL_ARGUMENT,
                "`textureLoad`'s level must be an integer",
            ));
        }
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: BuiltinFunction::TextureLoad,
                args: vec![texture, coords, level],
            },
            ty: result,
            span,
        })
    }

    fn check_texture_sample(
        &mut self,
        args: &[AstExpr],
        span: Span,
        _level_form: bool,
    ) -> Result<Expr, CompileError> {
        if args.len() != 3 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                "`textureSample` expects a texture, sampler, and coordinates",
            ));
        }
        let texture = self.check_expr(&args[0], None)?;
        let sampler = self.check_expr(&args[1], None)?;
        let coords = self.check_expr(&args[2], None)?;
        let result = self.sampled_result_type(texture.ty, sampler.ty, span)?;
        self.check_sample_coords(&coords)?;
        self.note_pair(&texture, &sampler);
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: BuiltinFunction::TextureSample,
                args: vec![texture, sampler, coords],
            },
            ty: result,
            span,
        })
    }

    fn check_texture_sample_level(
        &mut self,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        if args.len() != 4 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                "`textureSampleLevel` expects a texture, sampler, coordinates, and level",
            ));
        }
        let texture = self.check_expr(&args[0], None)?;
        let sampler = self.check_expr(&args[1], None)?;
        let coords = self.check_expr(&args[2], None)?;
        let level = self.check_expr(&args[3], Some(F32_TYPE))?;
        let level = self.coerce_expr(
            level,
            F32_TYPE,
            rule::TYPE_CALL_ARGUMENT,
            "`textureSampleLevel`'s level must be f32",
        )?;
        let result = self.sampled_result_type(texture.ty, sampler.ty, span)?;
        self.check_sample_coords(&coords)?;
        self.note_pair(&texture, &sampler);
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: BuiltinFunction::TextureSampleLevel,
                args: vec![texture, sampler, coords, level],
            },
            ty: result,
            span,
        })
    }

    fn check_texture_sample_compare(
        &mut self,
        args: &[AstExpr],
        span: Span,
    ) -> Result<Expr, CompileError> {
        if args.len() != 4 {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARITY,
                "`textureSampleCompare` expects a depth texture, comparison sampler, coordinates, and reference depth",
            ));
        }
        let texture = self.check_expr(&args[0], None)?;
        let sampler = self.check_expr(&args[1], None)?;
        let coords = self.check_expr(&args[2], None)?;
        let reference = self.check_expr(&args[3], Some(F32_TYPE))?;
        let reference = self.coerce_expr(
            reference,
            F32_TYPE,
            rule::TYPE_CALL_ARGUMENT,
            "the reference depth must be f32",
        )?;
        if !matches!(self.checker.module.ty(texture.ty), Type::TextureDepth2D) {
            return Err(self.error_at(
                texture.span,
                rule::TYPE_CALL_ARGUMENT,
                "`textureSampleCompare` expects a depth texture",
            ));
        }
        if !matches!(self.checker.module.ty(sampler.ty), Type::SamplerComparison) {
            return Err(self.error_at(
                sampler.span,
                rule::TYPE_CALL_ARGUMENT,
                "`textureSampleCompare` expects a comparison sampler",
            ));
        }
        self.check_sample_coords(&coords)?;
        self.note_pair(&texture, &sampler);
        Ok(Expr {
            kind: ExprKind::Builtin {
                function: BuiltinFunction::TextureSampleCompare,
                args: vec![texture, sampler, coords, reference],
            },
            ty: F32_TYPE,
            span,
        })
    }

    fn sampled_result_type(
        &mut self,
        texture: TypeId,
        sampler: TypeId,
        span: Span,
    ) -> Result<TypeId, CompileError> {
        if !matches!(self.checker.module.ty(sampler), Type::Sampler) {
            return Err(self.error_at(
                span,
                rule::TYPE_CALL_ARGUMENT,
                "this texture builtin expects a `sampler`",
            ));
        }
        self.texture_result_type(texture).ok_or_else(|| {
            self.error_at(
                span,
                rule::TYPE_CALL_ARGUMENT,
                "this texture builtin expects a sampled or depth texture",
            )
        })
    }

    fn texture_result_type(&mut self, texture: TypeId) -> Option<TypeId> {
        match self.checker.module.ty(texture) {
            Type::Texture2D { sample_type } => Some(self.checker.intern_type(Type::Vector {
                size: VectorSize::Four,
                scalar: *sample_type,
            })),
            Type::TextureDepth2D => Some(F32_TYPE),
            _ => None,
        }
    }

    fn check_sample_coords(&mut self, coords: &Expr) -> Result<(), CompileError> {
        let ok = matches!(
            self.checker.module.ty(coords.ty),
            Type::Vector {
                size: VectorSize::Two,
                scalar: ScalarType::F32
            }
        );
        if ok {
            Ok(())
        } else {
            Err(self.error_at(
                coords.span,
                rule::TYPE_CALL_ARGUMENT,
                "texture sampling coordinates must be vec2<f32>",
            ))
        }
    }

    fn note_pair(&mut self, texture: &Expr, sampler: &Expr) {
        if let (ExprKind::Global(texture), ExprKind::Global(sampler)) =
            (&texture.kind, &sampler.kind)
        {
            let pair = TextureSamplerPair {
                texture: *texture,
                sampler: *sampler,
            };
            if !self.checker.pairs.contains(&pair) {
                self.checker.pairs.push(pair);
            }
        }
    }
}

fn scalar_name(scalar: ScalarType) -> &'static str {
    match scalar {
        ScalarType::Bool => "bool",
        ScalarType::I32 => "i32",
        ScalarType::U32 => "u32",
        ScalarType::F32 => "f32",
    }
}

fn inferred_scalar(types: &[(TypeId, Span, bool)]) -> Option<ScalarType> {
    let mut saw_f32 = false;
    let mut saw_u32 = false;
    let mut all_f32_or_abstract = true;
    let mut all_u32_or_abstract = true;
    let mut all_i32_or_abstract = true;
    let mut all_bool = true;
    for (ty, _, is_abstract) in types {
        if *ty == F32_TYPE {
            saw_f32 = true;
        } else if !is_abstract {
            all_f32_or_abstract = false;
        }
        if *ty == U32_TYPE {
            saw_u32 = true;
        } else if !is_abstract {
            all_u32_or_abstract = false;
        }
        if *ty != I32_TYPE && !is_abstract {
            all_i32_or_abstract = false;
        }
        if *ty != BOOL_TYPE {
            all_bool = false;
        }
    }
    if saw_f32 && all_f32_or_abstract {
        Some(ScalarType::F32)
    } else if saw_u32 && all_u32_or_abstract {
        Some(ScalarType::U32)
    } else if all_bool {
        Some(ScalarType::Bool)
    } else if all_i32_or_abstract {
        Some(ScalarType::I32)
    } else {
        None
    }
}
fn swizzle_components(name: &str) -> Option<Vec<u8>> {
    if name.is_empty() || name.len() > 4 {
        return None;
    }
    let xyzw = name
        .bytes()
        .all(|ch| matches!(ch, b'x' | b'y' | b'z' | b'w'));
    let rgba = name
        .bytes()
        .all(|ch| matches!(ch, b'r' | b'g' | b'b' | b'a'));
    if !xyzw && !rgba {
        return None;
    }
    name.bytes()
        .map(|ch| match ch {
            b'x' | b'r' => Some(0),
            b'y' | b'g' => Some(1),
            b'z' | b'b' => Some(2),
            b'w' | b'a' => Some(3),
            _ => None,
        })
        .collect()
}

pub(super) fn block_returns(stmts: &[Stmt]) -> bool {
    stmts.iter().any(stmt_returns)
}

fn stmt_returns(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Return { value: Some(_), .. } => true,
        Stmt::Block { body, .. } => block_returns(body),
        Stmt::If { accept, reject, .. } => {
            !reject.is_empty() && block_returns(accept) && block_returns(reject)
        }
        Stmt::Loop { body, .. } => block_returns(body),
        _ => false,
    }
}

fn is_known_builtin(name: &str) -> bool {
    matches!(
        name,
        "all"
            | "any"
            | "arrayLength"
            | "asin"
            | "acos"
            | "atan"
            | "atan2"
            | "ceil"
            | "clamp"
            | "cos"
            | "cosh"
            | "countLeadingZeros"
            | "countOneBits"
            | "countTrailingZeros"
            | "cross"
            | "degrees"
            | "determinant"
            | "distance"
            | "dot"
            | "exp"
            | "exp2"
            | "extractBits"
            | "faceForward"
            | "firstLeadingBit"
            | "firstTrailingBit"
            | "floor"
            | "fma"
            | "fract"
            | "frexp"
            | "fwidth"
            | "insertBits"
            | "inverse"
            | "inverseSqrt"
            | "ldexp"
            | "length"
            | "log"
            | "log2"
            | "max"
            | "min"
            | "mix"
            | "modf"
            | "normalize"
            | "pow"
            | "quantizeToF16"
            | "radians"
            | "reflect"
            | "refract"
            | "reverseBits"
            | "round"
            | "saturate"
            | "select"
            | "sign"
            | "sin"
            | "sinh"
            | "smoothstep"
            | "sqrt"
            | "step"
            | "storageBarrier"
            | "tan"
            | "tanh"
            | "transpose"
            | "trunc"
            | "workgroupBarrier"
            | "workgroupUniformLoad"
    )
}
