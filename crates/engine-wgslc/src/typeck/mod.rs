//! Type checking and lowering to the typed module IR.
//!
//! The checker is deliberately a whole-module pass: struct names are
//! reserved before any member is resolved, function signatures are
//! collected before any body is checked, and only then are bodies
//! lowered in source order. The result is deterministic — every table
//! is a `Vec` and every lookup is a linear scan, so no hash iteration
//! can reach an output path.

mod body;
mod entry;

use body::{BodyChecker, Scope, ScopeVar, ValueRef, block_returns};

use crate::ast::*;
use crate::error::{CompileError, Span, rule};
use crate::ir::*;

pub(crate) fn check(file: &str, source: &str, ast: AstModule) -> Result<Module, CompileError> {
    let mut checker = Checker {
        file,
        source,
        module: Module {
            file: file.to_string(),
            types: vec![Type::Bool, Type::I32, Type::U32, Type::F32],
            globals: Vec::new(),
            functions: Vec::new(),
            entry_points: Vec::new(),
            bindings: Vec::new(),
            texture_sampler_pairs: Vec::new(),
            type_events: Vec::new(),
        },
        struct_ids: Vec::new(),
        struct_asts: Vec::new(),
        function_ids: Vec::new(),
        function_asts: Vec::new(),
        global_ids: Vec::new(),
        pairs: Vec::new(),
    };
    checker.run(ast)
}

struct Checker<'a> {
    file: &'a str,
    source: &'a str,
    module: Module,
    struct_ids: Vec<(String, TypeId)>,
    struct_asts: Vec<(TypeId, AstStruct)>,
    function_ids: Vec<(String, FunctionId)>,
    function_asts: Vec<(FunctionId, AstFunction)>,
    global_ids: Vec<(String, GlobalId)>,
    pairs: Vec<TextureSamplerPair>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AttrContext {
    Global,
    Function,
    Param,
    Return,
    StructMember,
}

impl<'a> Checker<'a> {
    fn run(&mut self, ast: AstModule) -> Result<Module, CompileError> {
        // Pass 1: reserve every struct name, so a global or signature
        // may name a struct declared later in the source.
        for decl in &ast.decls {
            if let AstDecl::Struct(struct_ast) = decl {
                if self.struct_id(&struct_ast.name).is_some() {
                    return Err(self.error_at(
                        struct_ast.span,
                        rule::TYPE_DUPLICATE_STRUCT,
                        format!("struct `{}` is declared twice", struct_ast.name),
                    ));
                }
                let id = self.module.types.len() as TypeId;
                self.module.types.push(Type::Struct(StructType {
                    name: struct_ast.name.clone(),
                    members: Vec::new(),
                }));
                self.struct_ids.push((struct_ast.name.clone(), id));
                self.struct_asts.push((id, struct_ast.clone()));
            }
        }

        // Pass 0: the type-resolution replay, in source order. Every
        // resolution below is idempotent (interning dedups by shape),
        // so this pass only fixes the EVENT ORDER; the later passes
        // re-resolve the same types and their duplicate events are
        // no-ops. Errors are ignored here and surface with proper
        // diagnostics from the later passes.
        self.replay_type_events(&ast)?;

        // Pass 2: declarations in source order. Structs were reserved
        // above; globals and function signatures land here.
        for decl in ast.decls {
            match decl {
                AstDecl::Struct(_) => {}
                AstDecl::Global(global) => self.declare_global(global)?,
                AstDecl::Function(function) => self.declare_function(function)?,
            }
        }

        // Pass 3: member types, then the structural checks that need
        // the complete type graph.
        self.resolve_structs()?;
        self.check_struct_cycles()?;
        self.validate_function_types()?;
        self.validate_globals()?;
        self.check_bodies()?;
        self.check_entry_points()?;
        self.check_recursion()?;
        self.build_bindings()?;
        self.module.texture_sampler_pairs = std::mem::take(&mut self.pairs);
        Ok(std::mem::take(&mut self.module))
    }

    /// Pass 0: replay naga's type-arena insertion sequence in source
    /// order (see `Module::type_events`). Every `resolve_type` call is
    /// idempotent (shape interning), so this pass only fixes the event
    /// order; the later passes' own resolutions push duplicate events
    /// that are no-ops. Errors are dropped here — the later passes
    /// re-report them with their proper diagnostics.
    fn replay_type_events(&mut self, ast: &AstModule) -> Result<(), CompileError> {
        for decl in &ast.decls {
            match decl {
                AstDecl::Struct(struct_ast) => {
                    for member in &struct_ast.members {
                        let _ = self.resolve_type(&member.ty);
                    }
                    // The struct itself enters the arena after its
                    // members' types.
                    if let Some((_, id)) = self
                        .struct_ids
                        .iter()
                        .find(|(name, _)| *name == struct_ast.name)
                    {
                        self.module.type_events.push(*id);
                    }
                }
                AstDecl::Global(global) => {
                    let _ = self.resolve_type(&global.ty);
                }
                AstDecl::Function(function) => {
                    for param in &function.params {
                        let _ = self.resolve_type(&param.ty);
                    }
                    if let Some(return_type) = &function.return_type {
                        let _ = self.resolve_type(return_type);
                    }
                    self.replay_stmts(&function.body);
                }
            }
        }
        Ok(())
    }

    fn replay_stmts(&mut self, stmts: &[AstStmt]) {
        for stmt in stmts {
            self.replay_stmt(stmt);
        }
    }

    fn replay_stmt(&mut self, stmt: &AstStmt) {
        match stmt {
            AstStmt::Let { ty, init, .. } => {
                if let Some(ty) = ty {
                    let _ = self.resolve_type(ty);
                }
                self.replay_expr(init);
            }
            AstStmt::Var { ty, init, .. } => {
                if let Some(ty) = ty {
                    let _ = self.resolve_type(ty);
                } else if let Some(init) = init {
                    // An inferred `var` registers its resolved type
                    // with the typifier; for a literal initializer the
                    // type is the concretized scalar.
                    if let Some(scalar) = literal_inferred_scalar(init) {
                        self.module.type_events.push(scalar.type_id());
                    }
                }
                if let Some(init) = init {
                    self.replay_expr(init);
                }
            }
            AstStmt::Assign { target, value, .. } => {
                self.replay_expr(target);
                self.replay_expr(value);
            }
            AstStmt::Call { expr, .. } => self.replay_expr(expr),
            AstStmt::If {
                condition,
                accept,
                reject,
                ..
            } => {
                self.replay_expr(condition);
                self.replay_stmts(accept);
                if let Some(reject) = reject {
                    self.replay_stmts(reject);
                }
            }
            AstStmt::Loop { body, .. } => self.replay_stmts(body),
            AstStmt::While {
                condition, body, ..
            } => {
                self.replay_expr(condition);
                self.replay_stmts(body);
            }
            AstStmt::For {
                init,
                condition,
                continuing,
                body,
                ..
            } => {
                if let Some(init) = init {
                    self.replay_stmt(init);
                }
                if let Some(condition) = condition {
                    self.replay_expr(condition);
                }
                self.replay_stmts(body);
                if let Some(continuing) = continuing {
                    self.replay_stmt(continuing);
                }
            }
            AstStmt::Return { value, .. } => {
                if let Some(value) = value {
                    self.replay_expr(value);
                }
            }
            AstStmt::Discard { .. } => {}
            AstStmt::Block { body, .. } => self.replay_stmts(body),
        }
    }

    fn replay_expr(&mut self, expr: &AstExpr) {
        match &expr.kind {
            AstExprKind::Int { .. } | AstExprKind::Float(_) | AstExprKind::Bool(_) => {}
            AstExprKind::Ident(_) => {}
            AstExprKind::Unary { expr, .. } => self.replay_expr(expr),
            AstExprKind::Binary { op, left, right } => {
                self.replay_expr(left);
                self.replay_expr(right);
                // A short-circuit `&&`/`||` lowers through a synthesized
                // boolean temporary in naga's front end, which registers
                // the `bool` type at this point.
                if matches!(op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr) {
                    self.module.type_events.push(crate::ir::BOOL_TYPE);
                }
            }
            AstExprKind::Call {
                type_args, args, ..
            } => {
                // An explicitly typed constructor resolves its type
                // expression before its arguments are lowered.
                if let Some(type_args) = type_args {
                    let _ = self.resolve_type(type_args);
                }
                for arg in args {
                    self.replay_expr(arg);
                }
            }
            AstExprKind::Index { base, index } => {
                self.replay_expr(base);
                self.replay_expr(index);
            }
            AstExprKind::Member { base, .. } => self.replay_expr(base),
        }
    }

    fn error_at(
        &self,
        span: Span,
        rule_name: &'static str,
        message: impl Into<String>,
    ) -> CompileError {
        CompileError::at(self.file, self.source, span, rule_name, message)
    }

    fn struct_id(&self, name: &str) -> Option<TypeId> {
        self.struct_ids
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, id)| *id)
    }

    fn function_id(&self, name: &str) -> Option<FunctionId> {
        self.function_ids
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, id)| *id)
    }

    fn global_id(&self, name: &str) -> Option<GlobalId> {
        self.global_ids
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, id)| *id)
    }

    fn intern_type(&mut self, ty: Type) -> TypeId {
        debug_assert!(!matches!(ty, Type::Struct(_)));
        if let Some(index) = self
            .module
            .types
            .iter()
            .position(|existing| *existing == ty)
        {
            return index as TypeId;
        }
        let id = self.module.types.len() as TypeId;
        self.module.types.push(ty);
        id
    }

    fn resolve_type(&mut self, ast: &AstType) -> Result<TypeId, CompileError> {
        match ast {
            AstType::Scalar(scalar, _) => {
                let id = scalar_type(*scalar).type_id();
                self.module.type_events.push(id);
                Ok(id)
            }
            AstType::Vector { size, scalar, span } => {
                let scalar = scalar_type(*scalar);
                let size = VectorSize::from_components(*size).ok_or_else(|| {
                    self.error_at(*span, rule::TYPE_MISMATCH, "invalid vector size")
                })?;
                // The replay order: the scalar template argument resolves
                // before the composite (naga's `tl.scalar_ty`).
                self.module.type_events.push(scalar.type_id());
                let id = self.intern_type(Type::Vector { size, scalar });
                self.module.type_events.push(id);
                Ok(id)
            }
            AstType::Matrix {
                columns,
                rows,
                scalar,
                span,
            } => {
                let scalar = scalar_type(*scalar);
                if scalar != ScalarType::F32 {
                    return Err(self.error_at(
                        *span,
                        rule::TYPE_MISMATCH,
                        "matrix elements must be f32",
                    ));
                }
                let columns = VectorSize::from_components(*columns).ok_or_else(|| {
                    self.error_at(*span, rule::TYPE_MISMATCH, "invalid matrix column count")
                })?;
                let rows = VectorSize::from_components(*rows).ok_or_else(|| {
                    self.error_at(*span, rule::TYPE_MISMATCH, "invalid matrix row count")
                })?;
                self.module.type_events.push(scalar.type_id());
                let id = self.intern_type(Type::Matrix {
                    columns,
                    rows,
                    scalar,
                });
                self.module.type_events.push(id);
                Ok(id)
            }
            AstType::Array {
                element,
                count,
                span,
            } => {
                let element = self.resolve_type(element)?;
                match count {
                    Some(count) if *count > 0 => {
                        let id = self.intern_type(Type::Array {
                            element,
                            count: *count,
                        });
                        self.module.type_events.push(id);
                        Ok(id)
                    }
                    Some(_) => Err(self.error_at(
                        *span,
                        rule::PARSE_ARRAY_COUNT,
                        "an array count must be positive",
                    )),
                    None => {
                        let id = self.intern_type(Type::RuntimeArray { element });
                        self.module.type_events.push(id);
                        Ok(id)
                    }
                }
            }
            AstType::Texture2D { scalar, span } => {
                let sample_type = scalar_type(*scalar);
                if !sample_type.is_numeric() {
                    return Err(self.error_at(
                        *span,
                        rule::TYPE_MISMATCH,
                        "a sampled texture's element type must be numeric",
                    ));
                }
                self.module.type_events.push(sample_type.type_id());
                let id = self.intern_type(Type::Texture2D { sample_type });
                self.module.type_events.push(id);
                Ok(id)
            }
            AstType::TextureDepth2D(_) => {
                let id = self.intern_type(Type::TextureDepth2D);
                self.module.type_events.push(id);
                Ok(id)
            }
            AstType::Sampler(_) => {
                let id = self.intern_type(Type::Sampler);
                self.module.type_events.push(id);
                Ok(id)
            }
            AstType::SamplerComparison(_) => {
                let id = self.intern_type(Type::SamplerComparison);
                self.module.type_events.push(id);
                Ok(id)
            }
            // A named type resolves to an existing arena entry: no new
            // insertion, so no replay event.
            AstType::Named(name, span) => self.struct_id(name).ok_or_else(|| {
                self.error_at(
                    *span,
                    rule::TYPE_UNKNOWN_TYPE,
                    format!("unknown type `{name}`"),
                )
            }),
        }
    }

    fn lower_attributes(
        &mut self,
        attrs: &[AstAttribute],
        context: AttrContext,
    ) -> Result<Vec<Attribute>, CompileError> {
        let mut lowered = Vec::new();
        for attr in attrs {
            let name = attr.name.as_str();
            let (allowed_here, expected) = match name {
                "group" | "binding" => (context == AttrContext::Global, "global resource"),
                "location" | "builtin" | "invariant" => (
                    matches!(
                        context,
                        AttrContext::Param | AttrContext::Return | AttrContext::StructMember
                    ),
                    "entry-point IO",
                ),
                "vertex" | "fragment" => (context == AttrContext::Function, "function"),
                "compute" => {
                    return Err(self.error_at(
                        attr.span,
                        rule::REFUSE_COMPUTE,
                        "`@compute` is outside the measured WGSL subset",
                    ));
                }
                "workgroup_size" => {
                    return Err(self.error_at(
                        attr.span,
                        rule::REFUSE_COMPUTE,
                        "`@workgroup_size` is outside the measured WGSL subset",
                    ));
                }
                "diagnostic" => {
                    return Err(self.error_at(
                        attr.span,
                        rule::REFUSE_DIAGNOSTIC,
                        "`@diagnostic` is outside the measured WGSL subset",
                    ));
                }
                _ => {
                    return Err(self.error_at(
                        attr.span,
                        rule::REFUSE_ATTRIBUTE,
                        format!("attribute `@{name}` is outside the measured WGSL subset"),
                    ));
                }
            };
            if !allowed_here {
                return Err(self.error_at(
                    attr.span,
                    rule::ATTRIBUTE_CONTEXT,
                    format!("`@{name}` requires a {expected} context"),
                ));
            }
            let lowered_attr = match name {
                "group" => Attribute::Group(self.attribute_u32(attr)?),
                "binding" => Attribute::Binding(self.attribute_u32(attr)?),
                "location" => Attribute::Location(self.attribute_u32(attr)?),
                "builtin" => {
                    let builtin = self.attribute_ident(attr)?;
                    let builtin = match builtin.as_str() {
                        "position" => Builtin::Position,
                        "vertex_index" => Builtin::VertexIndex,
                        _ => {
                            return Err(self.error_at(
                                attr.span,
                                rule::REFUSE_BUILTIN,
                                format!("builtin `{builtin}` is outside the measured WGSL subset"),
                            ));
                        }
                    };
                    Attribute::Builtin(builtin)
                }
                "invariant" => {
                    self.attribute_no_args(attr)?;
                    Attribute::Invariant
                }
                "vertex" => {
                    self.attribute_no_args(attr)?;
                    Attribute::Vertex
                }
                "fragment" => {
                    self.attribute_no_args(attr)?;
                    Attribute::Fragment
                }
                _ => unreachable!("attribute names were classified above"),
            };
            if lowered
                .iter()
                .any(|existing| same_attribute_kind(existing, &lowered_attr))
            {
                return Err(self.error_at(
                    attr.span,
                    rule::ATTRIBUTE_DUPLICATE,
                    format!("duplicate `@{name}` attribute"),
                ));
            }
            lowered.push(lowered_attr);
        }
        Ok(lowered)
    }

    fn attribute_u32(&self, attr: &AstAttribute) -> Result<u32, CompileError> {
        match attr.args.as_slice() {
            [AstAttributeArg::Int(value)] if *value <= u64::from(u32::MAX) => Ok(*value as u32),
            _ => Err(self.error_at(
                attr.span,
                rule::ATTRIBUTE_ARGUMENT,
                format!("`@{}` requires one u32 argument", attr.name),
            )),
        }
    }

    fn attribute_ident(&self, attr: &AstAttribute) -> Result<String, CompileError> {
        match attr.args.as_slice() {
            [AstAttributeArg::Ident(name)] => Ok(name.clone()),
            _ => Err(self.error_at(
                attr.span,
                rule::ATTRIBUTE_ARGUMENT,
                format!("`@{}` requires one identifier argument", attr.name),
            )),
        }
    }

    fn attribute_no_args(&self, attr: &AstAttribute) -> Result<(), CompileError> {
        if attr.args.is_empty() {
            Ok(())
        } else {
            Err(self.error_at(
                attr.span,
                rule::ATTRIBUTE_ARGUMENT,
                format!("`@{}` takes no arguments", attr.name),
            ))
        }
    }

    fn declare_global(&mut self, global: AstGlobal) -> Result<(), CompileError> {
        if self.global_id(&global.name).is_some() || self.function_id(&global.name).is_some() {
            return Err(self.error_at(
                global.span,
                rule::TYPE_DUPLICATE_GLOBAL,
                format!("`{}` is already declared", global.name),
            ));
        }
        let attrs = self.lower_attributes(&global.attrs, AttrContext::Global)?;
        let ty = self.resolve_type(&global.ty)?;
        let address_space = match &global.address_space {
            None => AddressSpace::Handle,
            Some(space) => match (space.name.as_str(), space.access.as_deref()) {
                ("uniform", None) => AddressSpace::Uniform,
                ("storage", Some("read")) => AddressSpace::StorageRead,
                ("storage", _) => {
                    return Err(self.error_at(
                        space.span,
                        rule::REFUSE_ADDRESS_SPACE,
                        "only `var<storage, read>` is in the measured WGSL subset",
                    ));
                }
                ("immediate", None) => AddressSpace::Immediate,
                _ => {
                    return Err(self.error_at(
                        space.span,
                        rule::REFUSE_ADDRESS_SPACE,
                        format!(
                            "address space `{}` is outside the measured WGSL subset",
                            space.name
                        ),
                    ));
                }
            },
        };
        let mut group = None;
        let mut binding = None;
        for attr in &attrs {
            match attr {
                Attribute::Group(value) => group = Some(*value),
                Attribute::Binding(value) => binding = Some(*value),
                _ => {}
            }
        }
        let id = self.module.globals.len() as GlobalId;
        self.module.globals.push(Global {
            name: global.name.clone(),
            ty,
            address_space,
            group,
            binding,
            attrs,
            span: global.span,
        });
        self.global_ids.push((global.name, id));
        Ok(())
    }

    fn declare_function(&mut self, function: AstFunction) -> Result<(), CompileError> {
        if self.function_id(&function.name).is_some() || self.global_id(&function.name).is_some() {
            return Err(self.error_at(
                function.span,
                rule::TYPE_DUPLICATE_FUNCTION,
                format!("`{}` is already declared", function.name),
            ));
        }
        let attrs = self.lower_attributes(&function.attrs, AttrContext::Function)?;
        let mut stage = None;
        for attr in &attrs {
            let next = match attr {
                Attribute::Vertex => Some(ShaderStage::Vertex),
                Attribute::Fragment => Some(ShaderStage::Fragment),
                _ => None,
            };
            if let Some(next) = next {
                if stage.is_some() {
                    return Err(self.error_at(
                        function.span,
                        rule::ENTRY_STAGE_ATTRIBUTE,
                        "an entry point has exactly one stage attribute",
                    ));
                }
                stage = Some(next);
            }
        }
        let mut params = Vec::new();
        let mut param_names = Vec::new();
        for param in &function.params {
            if param_names.iter().any(|name| name == &param.name) {
                return Err(self.error_at(
                    param.span,
                    rule::TYPE_DUPLICATE_PARAMETER,
                    format!("parameter `{}` is declared twice", param.name),
                ));
            }
            param_names.push(param.name.clone());
            let attrs = self.lower_attributes(&param.attrs, AttrContext::Param)?;
            if stage.is_none() && !attrs.is_empty() {
                return Err(self.error_at(
                    param.span,
                    rule::ENTRY_FUNCTION_IO_ATTRIBUTE,
                    "a non-entry function parameter cannot carry IO attributes",
                ));
            }
            let ty = self.resolve_type(&param.ty)?;
            params.push(Param {
                name: param.name.clone(),
                ty,
                attrs,
                span: param.span,
            });
        }
        let return_attrs = self.lower_attributes(&function.return_attrs, AttrContext::Return)?;
        let return_type = function
            .return_type
            .as_ref()
            .map(|ty| self.resolve_type(ty))
            .transpose()?;
        if stage.is_none() && !return_attrs.is_empty() {
            return Err(self.error_at(
                function.span,
                rule::ENTRY_FUNCTION_IO_ATTRIBUTE,
                "a non-entry function result cannot carry IO attributes",
            ));
        }
        let id = self.module.functions.len() as FunctionId;
        self.module.functions.push(Function {
            name: function.name.clone(),
            stage,
            attrs,
            params,
            return_type,
            return_attrs,
            body: Vec::new(),
            locals: Vec::new(),
            span: function.span,
        });
        self.function_ids.push((function.name.clone(), id));
        self.function_asts.push((id, function));
        Ok(())
    }

    fn resolve_structs(&mut self) -> Result<(), CompileError> {
        let struct_asts = self.struct_asts.clone();
        for (id, struct_ast) in struct_asts {
            let mut members = Vec::new();
            let mut member_names = Vec::new();
            for member in &struct_ast.members {
                if member_names.iter().any(|name| name == &member.name) {
                    return Err(self.error_at(
                        member.span,
                        rule::TYPE_DUPLICATE_MEMBER,
                        format!(
                            "member `{}` is declared twice in `{}`",
                            member.name, struct_ast.name
                        ),
                    ));
                }
                member_names.push(member.name.clone());
                let attrs = self.lower_attributes(&member.attrs, AttrContext::StructMember)?;
                let ty = self.resolve_type(&member.ty)?;
                members.push(StructMember {
                    name: member.name.clone(),
                    ty,
                    attrs,
                    span: member.span,
                });
            }
            if members.is_empty() {
                return Err(self.error_at(
                    struct_ast.span,
                    rule::TYPE_MISMATCH,
                    format!("struct `{}` has no members", struct_ast.name),
                ));
            }
            if let Type::Struct(struct_ty) = &mut self.module.types[id as usize] {
                struct_ty.members = members;
            }
        }
        // Runtime-sized members are checked after every struct is
        // resolved, so a struct declared later is seen at its full
        // size (a struct containing a runtime array is itself
        // runtime-sized and can never be a member).
        let struct_asts = self.struct_asts.clone();
        for (id, struct_ast) in struct_asts {
            let members = match &self.module.types[id as usize] {
                Type::Struct(struct_ty) => struct_ty.members.clone(),
                _ => continue,
            };
            for (index, member) in members.iter().enumerate() {
                if !self.type_is_runtime_sized(member.ty) {
                    continue;
                }
                if !matches!(self.module.ty(member.ty), Type::RuntimeArray { .. })
                    || index + 1 != members.len()
                {
                    return Err(self.error_at(
                        struct_ast.members[index].span,
                        rule::TYPE_RUNTIME_ARRAY_PLACEMENT,
                        "a runtime-sized array must be the last struct member, and a struct containing one cannot be a member",
                    ));
                }
            }
        }
        Ok(())
    }

    fn check_struct_cycles(&mut self) -> Result<(), CompileError> {
        fn visit(
            checker: &Checker<'_>,
            id: TypeId,
            colors: &mut [u8],
            struct_order: &[(TypeId, Span)],
        ) -> Result<(), CompileError> {
            let index = id as usize;
            if colors[index] == 2 {
                return Ok(());
            }
            if colors[index] == 1 {
                let span = struct_order
                    .iter()
                    .find(|(struct_id, _)| *struct_id == id)
                    .map_or(Span::empty(0), |(_, span)| *span);
                let name = match checker.module.ty(id) {
                    Type::Struct(struct_ty) => struct_ty.name.as_str(),
                    _ => "<struct>",
                };
                return Err(checker.error_at(
                    span,
                    rule::TYPE_RECURSIVE_STRUCT,
                    format!("struct `{name}` contains itself by value"),
                ));
            }
            colors[index] = 1;
            if let Type::Struct(struct_ty) = checker.module.ty(id) {
                for member in &struct_ty.members {
                    let mut refs = Vec::new();
                    checker.collect_struct_refs(member.ty, &mut refs);
                    for referenced in refs {
                        visit(checker, referenced, colors, struct_order)?;
                    }
                }
            }
            colors[index] = 2;
            Ok(())
        }

        let struct_order: Vec<(TypeId, Span)> = self
            .struct_asts
            .iter()
            .map(|(id, ast)| (*id, ast.span))
            .collect();
        let mut colors = vec![0u8; self.module.types.len()];
        for (id, _) in &struct_order {
            visit(self, *id, &mut colors, &struct_order)?;
        }
        Ok(())
    }

    fn collect_struct_refs(&self, ty: TypeId, refs: &mut Vec<TypeId>) {
        match self.module.ty(ty) {
            Type::Struct(_) => refs.push(ty),
            Type::Array { element, .. } | Type::RuntimeArray { element } => {
                self.collect_struct_refs(*element, refs);
            }
            _ => {}
        }
    }

    fn type_is_runtime_sized(&self, ty: TypeId) -> bool {
        fn walk(checker: &Checker<'_>, ty: TypeId, seen: &mut Vec<TypeId>) -> bool {
            match checker.module.ty(ty) {
                Type::RuntimeArray { .. } => true,
                Type::Struct(struct_ty) => {
                    if seen.contains(&ty) {
                        return false;
                    }
                    seen.push(ty);
                    let runtime_sized = struct_ty
                        .members
                        .iter()
                        .any(|member| walk(checker, member.ty, seen));
                    seen.pop();
                    runtime_sized
                }
                _ => false,
            }
        }
        walk(self, ty, &mut Vec::new())
    }

    fn type_is_fixed_host_shareable(&self, ty: TypeId) -> bool {
        match self.module.ty(ty) {
            Type::I32 | Type::U32 | Type::F32 => true,
            Type::Vector { scalar, .. } | Type::Matrix { scalar, .. } => scalar.is_numeric(),
            Type::Array { element, count } => {
                *count > 0 && self.type_is_fixed_host_shareable(*element)
            }
            Type::Struct(struct_ty) => {
                !struct_ty.members.is_empty()
                    && struct_ty
                        .members
                        .iter()
                        .all(|member| self.type_is_fixed_host_shareable(member.ty))
            }
            _ => false,
        }
    }

    fn type_is_storage_ok(&self, ty: TypeId) -> bool {
        match self.module.ty(ty) {
            Type::RuntimeArray { element } => self.type_is_fixed_host_shareable(*element),
            Type::Struct(struct_ty) => struct_ty.members.iter().all(|member| {
                if let Type::RuntimeArray { element } = self.module.ty(member.ty) {
                    self.type_is_fixed_host_shareable(*element)
                } else {
                    self.type_is_fixed_host_shareable(member.ty)
                }
            }),
            _ => self.type_is_fixed_host_shareable(ty),
        }
    }

    fn validate_globals(&mut self) -> Result<(), CompileError> {
        let mut seen_bindings: Vec<(u32, u32)> = Vec::new();
        let mut immediate_count = 0u32;
        for id in 0..self.module.globals.len() as GlobalId {
            let global = self.module.globals[id as usize].clone();
            let ty = self.module.ty(global.ty);
            match global.address_space {
                AddressSpace::Handle => {
                    if !ty.is_handle() {
                        return Err(self.error_at(
                            global.span,
                            rule::BINDING_ADDRESS_SPACE_TYPE,
                            "a module-scope `var` without an address space must be a texture or sampler",
                        ));
                    }
                    if global.group.is_none() || global.binding.is_none() {
                        return Err(self.error_at(
                            global.span,
                            rule::BINDING_MISSING,
                            format!("`{}` requires @group and @binding", global.name),
                        ));
                    }
                }
                AddressSpace::Uniform => {
                    if global.group.is_none() || global.binding.is_none() {
                        return Err(self.error_at(
                            global.span,
                            rule::BINDING_MISSING,
                            format!("`{}` requires @group and @binding", global.name),
                        ));
                    }
                    if !self.type_is_fixed_host_shareable(global.ty)
                        || self.type_has_io_attributes(global.ty)
                    {
                        return Err(self.error_at(
                            global.span,
                            rule::BINDING_ADDRESS_SPACE_TYPE,
                            "a uniform variable must have a fixed-size host-shareable type without IO attributes",
                        ));
                    }
                }
                AddressSpace::StorageRead => {
                    if global.group.is_none() || global.binding.is_none() {
                        return Err(self.error_at(
                            global.span,
                            rule::BINDING_MISSING,
                            format!("`{}` requires @group and @binding", global.name),
                        ));
                    }
                    if !self.type_is_storage_ok(global.ty) || self.type_has_io_attributes(global.ty)
                    {
                        return Err(self.error_at(
                            global.span,
                            rule::BINDING_ADDRESS_SPACE_TYPE,
                            "a storage variable must have a host-shareable or runtime-array type without IO attributes",
                        ));
                    }
                }
                AddressSpace::Immediate => {
                    immediate_count += 1;
                    if global.group.is_some() || global.binding.is_some() {
                        return Err(self.error_at(
                            global.span,
                            rule::BINDING_UNEXPECTED,
                            "an immediate variable has no descriptor binding",
                        ));
                    }
                    if !self.type_is_fixed_host_shareable(global.ty)
                        || self.type_has_io_attributes(global.ty)
                    {
                        return Err(self.error_at(
                            global.span,
                            rule::BINDING_ADDRESS_SPACE_TYPE,
                            "an immediate variable must have a fixed-size host-shareable type without IO attributes",
                        ));
                    }
                }
            }
            if let (Some(group), Some(binding)) = (global.group, global.binding) {
                if seen_bindings.contains(&(group, binding)) {
                    return Err(self.error_at(
                        global.span,
                        rule::BINDING_DUPLICATE,
                        format!("@group({group}) @binding({binding}) is used twice"),
                    ));
                }
                seen_bindings.push((group, binding));
            }
        }
        if immediate_count > 1 {
            return Err(self.error_at(
                self.module.globals[0].span,
                rule::BINDING_MULTIPLE_IMMEDIATE,
                "a module may declare at most one immediate variable",
            ));
        }
        Ok(())
    }

    fn type_has_io_attributes(&self, ty: TypeId) -> bool {
        match self.module.ty(ty) {
            Type::Struct(struct_ty) => struct_ty
                .members
                .iter()
                .any(|member| !member.attrs.is_empty() || self.type_has_io_attributes(member.ty)),
            _ => false,
        }
    }

    fn build_bindings(&mut self) -> Result<(), CompileError> {
        let mut bindings = Vec::new();
        for id in 0..self.module.globals.len() as GlobalId {
            let global = &self.module.globals[id as usize];
            let kind = match global.address_space {
                AddressSpace::Uniform => BindingKind::UniformBuffer,
                AddressSpace::StorageRead => BindingKind::StorageBufferRead,
                AddressSpace::Immediate => continue,
                AddressSpace::Handle => match self.module.ty(global.ty) {
                    Type::Texture2D { .. } => BindingKind::Texture2D,
                    Type::TextureDepth2D => BindingKind::TextureDepth2D,
                    Type::Sampler => BindingKind::Sampler,
                    Type::SamplerComparison => BindingKind::SamplerComparison,
                    _ => {
                        return Err(self.error_at(
                            global.span,
                            rule::BINDING_ADDRESS_SPACE_TYPE,
                            "a handle binding must be a texture or sampler",
                        ));
                    }
                },
            };
            bindings.push(Binding {
                group: global.group.unwrap_or_default(),
                binding: global.binding.unwrap_or_default(),
                global: id,
                kind,
            });
        }
        self.module.bindings = bindings;
        Ok(())
    }

    fn validate_function_types(&mut self) -> Result<(), CompileError> {
        for function in &self.module.functions {
            for param in &function.params {
                if self.type_is_runtime_sized(param.ty) {
                    return Err(self.error_at(
                        param.span,
                        rule::TYPE_MISMATCH,
                        "a runtime-sized array type cannot be a function parameter",
                    ));
                }
            }
            if let Some(return_type) = function.return_type
                && self.type_is_runtime_sized(return_type)
            {
                return Err(self.error_at(
                    function.span,
                    rule::TYPE_MISMATCH,
                    "a runtime-sized array type cannot be a function result",
                ));
            }
        }
        Ok(())
    }

    fn check_bodies(&mut self) -> Result<(), CompileError> {
        let function_asts = self.function_asts.clone();
        for (function_id, ast) in function_asts {
            let function = self.module.functions[function_id as usize].clone();
            let mut scope = Scope::default();
            let mut frame = Vec::new();
            for (index, param) in function.params.iter().enumerate() {
                frame.push(ScopeVar {
                    name: param.name.clone(),
                    ty: param.ty,
                    value: ValueRef::Param(index as u32),
                });
            }
            scope.frames.push(frame);
            let mut body_checker = BodyChecker {
                checker: self,
                return_type: function.return_type,
                stage: function.stage,
                scope,
                locals: Vec::new(),
            };
            let body = body_checker.check_stmt_list(&ast.body)?;
            if function.return_type.is_some() && !block_returns(&body) {
                return Err(body_checker.checker.error_at(
                    function.span,
                    rule::TYPE_MISSING_RETURN,
                    format!(
                        "function `{}` can reach its end without returning",
                        function.name
                    ),
                ));
            }
            let locals = body_checker.finish();
            self.module.functions[function_id as usize].body = body;
            self.module.functions[function_id as usize].locals = locals;
        }
        Ok(())
    }
}

fn scalar_type(scalar: AstScalar) -> ScalarType {
    match scalar {
        AstScalar::Bool => ScalarType::Bool,
        AstScalar::I32 => ScalarType::I32,
        AstScalar::U32 => ScalarType::U32,
        AstScalar::F32 => ScalarType::F32,
    }
}

/// The concretized scalar type of a literal initializer: an inferred
/// `var depth = 1.0;` registers `f32`, `var i = 0;` registers `i32`.
fn literal_inferred_scalar(expr: &AstExpr) -> Option<ScalarType> {
    match &expr.kind {
        AstExprKind::Float(_) => Some(ScalarType::F32),
        AstExprKind::Int { kind, .. } => Some(match kind {
            IntKind::Abstract | IntKind::I32 => ScalarType::I32,
            IntKind::U32 => ScalarType::U32,
        }),
        AstExprKind::Bool(_) => Some(ScalarType::Bool),
        _ => None,
    }
}

fn same_attribute_kind(left: &Attribute, right: &Attribute) -> bool {
    std::mem::discriminant(left) == std::mem::discriminant(right)
}
