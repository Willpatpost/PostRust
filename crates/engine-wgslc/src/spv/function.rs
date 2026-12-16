//! The function writer (E6-4): a port of naga's `write_function` for the
//! mapped surface.
//!
//! Per function: the prelude block (entry io loads, handle-global loads,
//! wrapped-global access chains, the const pre-emit pass), the
//! local-variable `OpVariable`s (ids in arena order, serialized in the
//! hash-brown order), the body via `block::write_block`, and the exact
//! `Function::to_words` serialization:
//!
//! `OpFunction`, the `OpFunctionParameter`s, block 0 (`OpLabel`, the
//! local variables in hash order, the loop-bounding counters, the spilled
//! composites, the prelude body), the remaining blocks, `OpFunctionEnd`.

use super::binary::*;
use super::lower::{self, VFunction};
use super::{Block, FnBuild, StorageClass, Type, TypeId, Writer, push_op, push_string_inst};
use crate::error::CompileError;
use crate::ir::{AddressSpace, Attribute, Builtin, IoBinding, IoVariable, ShaderStage};

/// One entry-point result member (naga's `ResultMember`).
#[derive(Clone)]
pub(super) struct ResultMember {
    pub id: u32,
    pub ty: TypeId,
    /// A vertex `@builtin(position)` output: the y-flip epilogue's target.
    pub position_output: bool,
}

/// The parameter records of a plain function (naga's `FunctionArgument`).
#[derive(Default)]
pub(super) struct Params {
    /// The `OpFunctionParameter` result ids.
    pub ids: Vec<u32>,
    /// The prelude-loaded handle ids (0 where the parameter is a value).
    pub handle_ids: Vec<u32>,
}

/// The entry-point interface under construction.
pub(super) struct EntryCtx<'e> {
    pub entry: &'e crate::ir::EntryPoint,
    /// The io variable ids, in creation order (the `OpEntryPoint`
    /// interface list).
    pub io_ids: Vec<u32>,
    /// The per-member result variables, in order.
    pub results: Vec<ResultMember>,
    /// The argument values (`parameter_id` for entries).
    pub argument_ids: Vec<u32>,
}

/// The per-function emission context (naga's `BlockContext`).
pub(super) struct FnCtx<'w, 'a> {
    pub writer: &'w mut Writer<'a>,
    pub lowered: &'w VFunction,
    pub build: FnBuild,
    /// The cached expression values (naga's `cached` table).
    pub cached: Vec<Option<u32>>,
    /// The local-variable ids, in arena order.
    pub local_ids: Vec<u32>,
    /// Plain-function parameters.
    pub params: Params,
    pub entry: Option<EntryCtx<'w>>,
}

impl<'w, 'a> FnCtx<'w, 'a> {
    pub fn gen_id(&mut self) -> u32 {
        self.writer.alloc()
    }

    pub fn invalid_ir(&self, message: impl Into<String>) -> CompileError {
        self.writer.invalid_ir(message)
    }

    /// naga's `parameter_id`: for entries the rebuilt argument values,
    /// for plain functions the `OpFunctionParameter` result ids.
    pub fn parameter_id(&self, index: u32) -> u32 {
        match &self.entry {
            Some(ctx) => ctx.argument_ids[index as usize],
            None => self.params.ids[index as usize],
        }
    }

    /// naga's `get_handle_id`: the prelude-loaded handle for a texture or
    /// sampler expression.
    pub fn handle_id(&self, expr: u32) -> Result<u32, CompileError> {
        match &self.lowered.expressions[expr as usize].kind {
            lower::VExprKind::Global(global) => self
                .writer
                .globals
                .get(*global as usize)
                .and_then(|slot| slot.as_ref().map(|var| var.handle_id))
                .filter(|id| *id != 0)
                .ok_or_else(|| {
                    self.writer
                        .invalid_ir("an image expression has no loaded handle")
                }),
            lower::VExprKind::Argument(index) => Ok(self.params.handle_ids[*index as usize]),
            _ => Err(self
                .writer
                .invalid_ir("an image expression is not a global or parameter")),
        }
    }
}

/// naga's `write_varying` for one flattened io variable.
fn write_varying(
    writer: &mut Writer<'_>,
    io: &IoVariable,
    class: StorageClass,
) -> Result<u32, CompileError> {
    let id = writer.alloc();
    let pointer = writer.get_handle_pointer_type_id(io.ty, class)?;
    push_op(
        &mut writer.declarations,
        OP_VARIABLE,
        &[pointer, id, class.word()],
    );
    // LABEL_VARYINGS | DEBUG are both on for the build path; naga skips
    // empty debug names (direct returns carry none).
    if !io.name.is_empty() {
        push_string_inst(&mut writer.debugs, OP_NAME, id, &io.name);
    }
    match io.binding {
        IoBinding::Location(location) => {
            push_decorate1(&mut writer.annotations, id, DECORATION_LOCATION, location);
        }
        IoBinding::Builtin(Builtin::Position) => {
            // naga's `map_binding`: vertex outputs are `Position`;
            // fragment inputs are `FragCoord`.
            let builtin = if class == StorageClass::Output {
                BUILTIN_POSITION
            } else {
                BUILTIN_FRAG_COORD
            };
            push_decorate1(&mut writer.annotations, id, DECORATION_BUILTIN, builtin);
        }
        IoBinding::Builtin(Builtin::VertexIndex) => {
            push_decorate1(
                &mut writer.annotations,
                id,
                DECORATION_BUILTIN,
                BUILTIN_VERTEX_INDEX,
            );
        }
    }
    if io.invariant {
        push_decorate0(&mut writer.annotations, id, DECORATION_INVARIANT);
    }
    Ok(id)
}

/// naga's `write_function` (mapped surface). Returns the function id and,
/// for entry points, the io-variable ids in interface order.
pub(super) struct FunctionOut {
    pub id: u32,
    pub io_ids: Vec<u32>,
}

pub(super) fn write_function(
    writer: &mut Writer<'_>,
    lowered: &VFunction,
    entry: Option<&crate::ir::EntryPoint>,
    used_globals: &[u32],
) -> Result<FunctionOut, CompileError> {
    let prelude_id = writer.alloc();
    let mut prelude = Block::new(prelude_id);
    let mut build = FnBuild::new();

    let mut parameter_type_ids = Vec::new();
    let mut params = Params::default();
    let mut entry_ctx = entry.map(|entry| EntryCtx {
        entry,
        io_ids: Vec::new(),
        results: Vec::new(),
        argument_ids: Vec::new(),
    });

    // ------------------------------------------------------------------
    // The interface: entry io variables (with prelude loads and struct
    // rebuilds), or plain-function parameters (handle params load).
    if let Some(entry) = &entry {
        let function = &writer.module.functions[entry.function as usize];
        let mut next_input = 0usize;
        for param in &function.params {
            let has_binding = param
                .attrs
                .iter()
                .any(|attr| matches!(attr, Attribute::Location(_) | Attribute::Builtin(_)));
            if has_binding {
                let input = entry.inputs.get(next_input).ok_or_else(|| {
                    writer.invalid_ir("the entry point inputs do not match its parameters")
                })?;
                let argument_type_id = writer.get_handle_type_id(input.ty)?;
                let varying_id = write_varying(writer, input, StorageClass::Input)?;
                let ctx = entry_ctx.as_mut().expect("the entry context is active");
                ctx.io_ids.push(varying_id);
                let load_id = writer.alloc();
                prelude.push(OP_LOAD, &[argument_type_id, load_id, varying_id]);
                ctx.argument_ids.push(load_id);
                next_input += 1;
                continue;
            }
            let Type::Struct(struct_ty) = writer.module.ty(param.ty) else {
                return Err(
                    writer.invalid_ir("an entry parameter has no binding and is not a struct")
                );
            };
            let argument_type_id = writer.get_handle_type_id(param.ty)?;
            let mut constituent_ids = Vec::with_capacity(struct_ty.members.len());
            for member in &struct_ty.members {
                let input = entry.inputs.get(next_input).ok_or_else(|| {
                    writer.invalid_ir("the entry point inputs do not match its parameters")
                })?;
                let type_id = writer.get_handle_type_id(member.ty)?;
                let varying_id = write_varying(writer, input, StorageClass::Input)?;
                let ctx = entry_ctx.as_mut().expect("the entry context is active");
                ctx.io_ids.push(varying_id);
                let load_id = writer.alloc();
                prelude.push(OP_LOAD, &[type_id, load_id, varying_id]);
                constituent_ids.push(load_id);
                next_input += 1;
            }
            let struct_id = writer.alloc();
            let mut operands = vec![argument_type_id, struct_id];
            operands.extend(constituent_ids);
            prelude.push(OP_COMPOSITE_CONSTRUCT, &operands);
            let ctx = entry_ctx.as_mut().expect("the entry context is active");
            ctx.argument_ids.push(struct_id);
        }
        if next_input != entry.inputs.len() {
            return Err(writer.invalid_ir("the entry point inputs do not match its parameters"));
        }
        // The result side: one io variable per output member, no loads.
        for output in &entry.outputs {
            let varying_id = write_varying(writer, output, StorageClass::Output)?;
            let ctx = entry_ctx.as_mut().expect("the entry context is active");
            ctx.io_ids.push(varying_id);
            let position_output = entry.stage == ShaderStage::Vertex
                && output.binding == IoBinding::Builtin(Builtin::Position);
            ctx.results.push(ResultMember {
                id: varying_id,
                ty: output.ty,
                position_output,
            });
        }
    } else {
        for (param_index, param_ty) in lowered.param_tys.clone().iter().enumerate() {
            let is_handle = writer
                .module
                .types
                .get(*param_ty as usize)
                .is_some_and(|ty| ty.is_handle());
            let argument_type_id = if is_handle {
                writer.get_handle_pointer_type_id(*param_ty, StorageClass::UniformConstant)?
            } else {
                writer.get_handle_type_id(*param_ty)?
            };
            let parameter_id = writer.alloc();
            let mut instruction = Vec::new();
            push_op(
                &mut instruction,
                OP_FUNCTION_PARAMETER,
                &[argument_type_id, parameter_id],
            );
            build.parameters.push(instruction);
            if let Some(name) = lowered.param_names.get(param_index) {
                push_string_inst(&mut writer.debugs, OP_NAME, parameter_id, name);
            }
            params.ids.push(parameter_id);
            params.handle_ids.push(0);
            if is_handle {
                let handle_id = writer.alloc();
                let value_type_id = writer.get_handle_type_id(*param_ty)?;
                prelude.push(OP_LOAD, &[value_type_id, handle_id, parameter_id]);
                *params.handle_ids.last_mut().expect("the handle slot") = handle_id;
            }
            parameter_type_ids.push(argument_type_id);
        }
    }

    let function_id = writer.alloc();
    push_string_inst(&mut writer.debugs, OP_NAME, function_id, &lowered.name);

    let return_type_id = match lowered.return_ty {
        Some(ty) => writer.get_handle_type_id(ty)?,
        None => writer.void_type,
    };
    let function_type = get_function_type(writer, return_type_id, &parameter_type_ids);
    let mut signature = Vec::new();
    push_op(
        &mut signature,
        OP_FUNCTION,
        &[
            return_type_id,
            function_id,
            FUNCTION_CONTROL_NONE,
            function_type,
        ],
    );

    // ------------------------------------------------------------------
    // The globals this function uses (module arena order): handle globals
    // load into the prelude; wrapped globals get a prelude access chain.
    for global_id in used_globals {
        let global_id = *global_id;
        let Some(mut global_var) = writer.globals[global_id as usize] else {
            return Err(writer.invalid_ir(format!("global id {global_id} was not emitted")));
        };
        let space = writer.module.globals[global_id as usize].address_space;
        if space == AddressSpace::Handle {
            let type_id = writer.get_handle_type_id(global_var.ty)?;
            let id = writer.alloc();
            prelude.push(OP_LOAD, &[type_id, id, global_var.var_id]);
            global_var.handle_id = id;
        } else if global_var.wrapped {
            // naga resolves the pointer type before the index constant.
            let base_type_id = writer.get_handle_type_id(global_var.ty)?;
            let pointer = writer.get_pointer_type_id(base_type_id, global_var.class);
            let index_id = writer.get_index_constant(0);
            let id = writer.alloc();
            prelude.push(OP_ACCESS_CHAIN, &[pointer, id, global_var.var_id, index_id]);
            global_var.access_id = id;
        }
        writer.globals[global_id as usize] = Some(global_var);
    }

    // ------------------------------------------------------------------
    // The pre-emit pass: const expressions and the pre-emittable leaves
    // (naga skips zero-reference expressions unless they are named).
    let mut ctx = FnCtx {
        writer,
        lowered,
        build,
        cached: (0..lowered.expressions.len()).map(|_| None).collect(),
        local_ids: Vec::new(),
        params,
        entry: entry_ctx,
    };
    for id in 0..lowered.expressions.len() as u32 {
        let expr = &lowered.expressions[id as usize];
        let needs_pre_emit = matches!(
            expr.kind,
            lower::VExprKind::Literal(_)
                | lower::VExprKind::Argument(_)
                | lower::VExprKind::Global(_)
        );
        if (needs_pre_emit && !matches!(expr.kind, lower::VExprKind::LocalVar(_))) || expr.is_const
        {
            super::block::cache_expression_value(&mut ctx, id, &mut prelude)?;
        }
    }

    // ------------------------------------------------------------------
    // The local variables: ids in arena order, initializers from the
    // cached const (or `OpConstantNull`).
    for local in lowered.locals.clone() {
        let id = ctx.writer.alloc();
        if let Some(name) = &local.name {
            push_string_inst(&mut ctx.writer.debugs, OP_NAME, id, name);
        }
        // naga resolves the local's pointer type before its null
        // initializer.
        let pointer = ctx
            .writer
            .get_handle_pointer_type_id(local.ty, StorageClass::Function)?;
        let init_word = match local.init {
            Some(init) => ctx.cached[init as usize],
            None => {
                let type_id = ctx.writer.get_handle_type_id(local.ty)?;
                Some(ctx.writer.write_constant_null(type_id))
            }
        };
        let mut instruction = Vec::new();
        match init_word {
            Some(init) => push_op(
                &mut instruction,
                OP_VARIABLE,
                &[pointer, id, StorageClass::Function.word(), init],
            ),
            None => push_op(
                &mut instruction,
                OP_VARIABLE,
                &[pointer, id, StorageClass::Function.word()],
            ),
        }
        ctx.build.local_vars.push(instruction);
        ctx.local_ids.push(id);
    }

    // The `LocalVar` expressions cache to their variable's id.
    for id in 0..lowered.expressions.len() as u32 {
        if let lower::VExprKind::LocalVar(index) = lowered.expressions[id as usize].kind {
            ctx.cached[id as usize] = Some(ctx.local_ids[index as usize]);
        }
    }

    // naga's `access_uses`: the reference counts of `Access` bases.
    for id in 0..lowered.expressions.len() as u32 {
        match lowered.expressions[id as usize].kind {
            lower::VExprKind::Access { base, .. } | lower::VExprKind::AccessIndex { base, .. } => {
                if let Some(slot) = ctx
                    .build
                    .access_uses
                    .iter_mut()
                    .find(|(have, _)| *have == base)
                {
                    slot.1 += 1;
                } else {
                    ctx.build.access_uses.push((base, 1));
                }
            }
            _ => {}
        }
    }

    let next_id = ctx.gen_id();
    ctx.build.consume(prelude, OP_BRANCH, &[next_id]);

    super::block::write_function_body(&mut ctx, next_id)?;

    // ------------------------------------------------------------------
    // Serialization (naga's `Function::to_words`).
    let Some(order) = super::hashorder::local_variable_order(lowered.locals.len()) else {
        return Err(
            ctx.invalid_ir("the local-variable hash order is outside the replicated table sizes")
        );
    };
    let mut words = signature;
    for parameter in &ctx.build.parameters {
        words.extend_from_slice(parameter);
    }
    for (index, block) in ctx.build.blocks.iter().enumerate() {
        push_op(&mut words, OP_LABEL, &[block.label]);
        if index == 0 {
            for local_index in &order {
                words.extend_from_slice(&ctx.build.local_vars[*local_index as usize]);
            }
            for counter in &ctx.build.loop_counters {
                words.extend_from_slice(counter);
            }
            for (_, spilled) in &ctx.build.spilled {
                words.extend_from_slice(spilled);
            }
        }
        words.extend_from_slice(&block.body);
    }
    push_op(&mut words, OP_FUNCTION_END, &[]);
    let io_ids = ctx
        .entry
        .as_ref()
        .map(|entry| entry.io_ids.clone())
        .unwrap_or_default();
    ctx.writer.function_definitions.extend(words);
    Ok(FunctionOut {
        id: function_id,
        io_ids,
    })
}

/// The emitted function-type cache lookup (naga's `get_function_type`).
fn get_function_type(writer: &mut Writer<'_>, return_type: u32, params: &[u32]) -> u32 {
    if let Some((_, _, id)) = writer
        .function_types
        .iter()
        .find(|(have_return, have_params, _)| {
            *have_return == return_type && have_params.as_slice() == params
        })
    {
        return *id;
    }
    let id = writer.alloc();
    let mut operands = vec![id, return_type];
    operands.extend_from_slice(params);
    push_op(&mut writer.declarations, OP_TYPE_FUNCTION, &operands);
    writer
        .function_types
        .push((return_type, params.to_vec(), id));
    id
}
