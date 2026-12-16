//! The statement and expression writer (E6-4): ports of naga's
//! `BlockContext::write_block` and `cache_expression_value` for the
//! mapped surface, including the force-loop-bounding polyfill, the
//! spilled-composite temporaries for dynamic rvalue indexing, the
//! float→int conversion clamps, and the entry-point return epilogue with
//! the position y-flip.

use super::binary::*;
use super::function::FnCtx;
use super::lower::{self, Lit, SampleLevel, VExprKind, VStmt};
use super::{
    Block, CompositeLookup, GlobalVar, NumericType, StorageClass, TypeId, VectorSize, push_op,
};
use crate::error::CompileError;
use crate::ir::{AddressSpace, BuiltinFunction, ScalarType, Type as IrType};

/// The loop context (naga's `LoopContext`).
#[derive(Clone, Copy, Default)]
struct LoopContext {
    break_id: Option<u32>,
}

/// The termination of a block (naga's `BlockExit`).
enum BlockExit {
    Return,
    Branch { target: u32 },
    BreakIf { condition: u32, preamble_id: u32 },
}

/// What a block's generated code did with its exit.
#[must_use]
enum BlockExitDisposition {
    Used,
    Discarded,
}

/// The value of a pointer expression (naga's `ExpressionPointer`).
enum ExpressionPointer {
    Ready { pointer_id: u32 },
}

/// Writes the function body (naga's `write_function_body`).
pub(super) fn write_function_body(
    ctx: &mut FnCtx<'_, '_>,
    entry_id: u32,
) -> Result<(), CompileError> {
    let _ = write_block(
        ctx,
        entry_id,
        &ctx.lowered.statements.clone(),
        BlockExit::Return,
        LoopContext::default(),
    )?;
    Ok(())
}

/// naga's `write_block`.
fn write_block(
    ctx: &mut FnCtx<'_, '_>,
    label_id: u32,
    statements: &[VStmt],
    exit: BlockExit,
    loop_context: LoopContext,
) -> Result<BlockExitDisposition, CompileError> {
    let mut block = Block::new(label_id);
    for statement in statements {
        match statement {
            VStmt::Emit(start, end) => {
                for id in *start..*end {
                    // Const expressions were cached by the pre-emit pass.
                    if !ctx.lowered.expressions[id as usize].is_const {
                        cache_expression_value(ctx, id, &mut block)?;
                    }
                }
            }
            VStmt::Block(body) => {
                let scope_id = ctx.gen_id();
                ctx.build.consume(block, OP_BRANCH, &[scope_id]);

                let merge_id = ctx.gen_id();
                let used = write_block(
                    ctx,
                    scope_id,
                    body,
                    BlockExit::Branch { target: merge_id },
                    loop_context,
                )?;

                match used {
                    BlockExitDisposition::Used => {
                        block = Block::new(merge_id);
                    }
                    BlockExitDisposition::Discarded => {
                        return Ok(BlockExitDisposition::Discarded);
                    }
                }
            }
            VStmt::If {
                condition,
                accept,
                reject,
            } => {
                // naga skips an `if` with both branches empty.
                if accept.is_empty() && reject.is_empty() {
                    continue;
                }
                let condition_id = cached(ctx, *condition)?;

                let merge_id = ctx.gen_id();
                block.push(OP_SELECTION_MERGE, &[merge_id, SELECTION_CONTROL_NONE]);

                let accept_id = (!accept.is_empty()).then(|| ctx.gen_id());
                let reject_id = (!reject.is_empty()).then(|| ctx.gen_id());

                ctx.build.consume(
                    block,
                    OP_BRANCH_CONDITIONAL,
                    &[
                        condition_id,
                        accept_id.unwrap_or(merge_id),
                        reject_id.unwrap_or(merge_id),
                    ],
                );

                if let Some(block_id) = accept_id {
                    let _ = write_block(
                        ctx,
                        block_id,
                        accept,
                        BlockExit::Branch { target: merge_id },
                        loop_context,
                    )?;
                }
                if let Some(block_id) = reject_id {
                    let _ = write_block(
                        ctx,
                        block_id,
                        reject,
                        BlockExit::Branch { target: merge_id },
                        loop_context,
                    )?;
                }

                block = Block::new(merge_id);
            }
            VStmt::Loop {
                body,
                continuing,
                break_if,
            } => {
                let preamble_id = ctx.gen_id();
                ctx.build.consume(block, OP_BRANCH, &[preamble_id]);

                let merge_id = ctx.gen_id();
                let body_id = ctx.gen_id();
                let continuing_id = ctx.gen_id();

                block = Block::new(preamble_id);
                block.push(OP_LOOP_MERGE, &[merge_id, continuing_id, LOOP_CONTROL_NONE]);
                // The build path always forces loop bounding.
                block = write_force_bounded_loop_instructions(ctx, block, merge_id);
                ctx.build.consume(block, OP_BRANCH, &[body_id]);

                let _ = write_block(
                    ctx,
                    body_id,
                    body,
                    BlockExit::Branch {
                        target: continuing_id,
                    },
                    LoopContext {
                        break_id: Some(merge_id),
                    },
                )?;

                let exit = match break_if {
                    Some(condition) => BlockExit::BreakIf {
                        condition: *condition,
                        preamble_id,
                    },
                    None => BlockExit::Branch {
                        target: preamble_id,
                    },
                };
                let _ = write_block(
                    ctx,
                    continuing_id,
                    continuing,
                    exit,
                    LoopContext {
                        break_id: Some(merge_id),
                    },
                )?;

                block = Block::new(merge_id);
            }
            VStmt::Break => {
                let break_id = loop_context
                    .break_id
                    .expect("a break inside a loop carries a merge id");
                ctx.build.consume(block, OP_BRANCH, &[break_id]);
                return Ok(BlockExitDisposition::Discarded);
            }
            VStmt::Return { value } => {
                match value {
                    Some(value) => {
                        let value_id = cached(ctx, *value)?;
                        if ctx.entry.is_some() {
                            write_entry_point_return(ctx, value_id, &mut block)?;
                        } else {
                            ctx.build.consume(block, OP_RETURN_VALUE, &[value_id]);
                        }
                    }
                    None => {
                        ctx.build.consume(block, OP_RETURN, &[]);
                    }
                }
                return Ok(BlockExitDisposition::Discarded);
            }
            VStmt::Kill => {
                ctx.build.consume(block, OP_KILL, &[]);
                return Ok(BlockExitDisposition::Discarded);
            }
            VStmt::Store { pointer, value } => {
                let value_id = cached(ctx, *value)?;
                let ExpressionPointer::Ready { pointer_id } =
                    write_access_chain(ctx, *pointer, &mut block)?;
                block.push(OP_STORE, &[pointer_id, value_id]);
            }
            VStmt::Call {
                function,
                arguments,
                result,
            } => {
                let id = ctx.gen_id();
                let mut argument_ids = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    argument_ids.push(cached(ctx, *argument)?);
                }
                let type_id = match result {
                    Some(result) => {
                        ctx.cached[*result as usize] = Some(id);
                        ctx.writer
                            .expression_type_id(ctx.lowered.expressions[*result as usize].ty)?
                    }
                    None => ctx.writer.void_type,
                };
                let function_id = ctx
                    .writer
                    .function_ids
                    .get(*function as usize)
                    .and_then(|slot| *slot)
                    .ok_or_else(|| {
                        ctx.invalid_ir("a call names a function that was not emitted")
                    })?;
                let mut operands = vec![type_id, id, function_id];
                operands.extend(argument_ids);
                block.push(OP_FUNCTION_CALL, &operands);
            }
        }
    }

    let termination = match exit {
        BlockExit::Return => match ctx.lowered.return_ty {
            Some(ty) if ctx.entry.is_none() => {
                let type_id = ctx.writer.expression_type_id(ty)?;
                let null_id = ctx.writer.get_constant_null(type_id);
                Terminator::Value(null_id)
            }
            _ => Terminator::Void,
        },
        BlockExit::Branch { target } => Terminator::Branch(target),
        BlockExit::BreakIf {
            condition,
            preamble_id,
        } => {
            let condition_id = cached(ctx, condition)?;
            let break_id = loop_context
                .break_id
                .expect("a break-if loop carries a merge id");
            Terminator::BreakIf(condition_id, break_id, preamble_id)
        }
    };
    match termination {
        Terminator::Void => ctx.build.consume(block, OP_RETURN, &[]),
        Terminator::Value(value) => ctx.build.consume(block, OP_RETURN_VALUE, &[value]),
        Terminator::Branch(target) => ctx.build.consume(block, OP_BRANCH, &[target]),
        Terminator::BreakIf(condition, merge, preamble) => {
            ctx.build
                .consume(block, OP_BRANCH_CONDITIONAL, &[condition, merge, preamble]);
        }
    }
    Ok(BlockExitDisposition::Used)
}

enum Terminator {
    Void,
    Value(u32),
    Branch(u32),
    BreakIf(u32, u32, u32),
}

/// naga's `write_force_bounded_loop_instructions` (block.rs 293-430),
/// replicated exactly: the counter is a hoisted, unnamed `vec2<u32>`
/// initialized to the maximal pair, decremented in the `inc_counter`
/// block, and branched to the loop merge when it reaches zero.
fn write_force_bounded_loop_instructions(
    ctx: &mut FnCtx<'_, '_>,
    mut block: Block,
    merge_id: u32,
) -> Block {
    let writer = &mut ctx.writer;
    let uint_type_id = writer.get_numeric_type_id(NumericType::Scalar(ScalarType::U32));
    let uint2_type_id = writer.get_numeric_type_id(NumericType::Vector {
        size: VectorSize::Two,
        scalar: ScalarType::U32,
    });
    let uint2_ptr_type_id = writer.get_localtype_id(super::LocalType::Pointer {
        base: uint2_type_id,
        class: StorageClass::Function,
    });
    let bool_type_id = writer.get_numeric_type_id(NumericType::Scalar(ScalarType::Bool));
    let bool2_type_id = writer.get_numeric_type_id(NumericType::Vector {
        size: VectorSize::Two,
        scalar: ScalarType::Bool,
    });
    let zero_uint_const_id = writer.get_constant_scalar(Lit::U32(0));
    let zero_uint2_const_id = writer
        .get_constant_composite(
            CompositeLookup::LocalVector {
                size: VectorSize::Two,
                scalar: ScalarType::U32,
            },
            &[zero_uint_const_id, zero_uint_const_id],
        )
        .expect("the zero counter constant");
    let one_uint_const_id = writer.get_constant_scalar(Lit::U32(1));
    let max_uint_const_id = writer.get_constant_scalar(Lit::U32(u32::MAX));
    let max_uint2_const_id = writer
        .get_constant_composite(
            CompositeLookup::LocalVector {
                size: VectorSize::Two,
                scalar: ScalarType::U32,
            },
            &[max_uint_const_id, max_uint_const_id],
        )
        .expect("the maximal counter constant");

    let loop_counter_var_id = ctx.gen_id();
    push_string_inst(
        &mut ctx.writer.debugs,
        OP_NAME,
        loop_counter_var_id,
        "loop_bound",
    );
    let mut counter_instruction = Vec::new();
    push_op(
        &mut counter_instruction,
        OP_VARIABLE,
        &[
            uint2_ptr_type_id,
            loop_counter_var_id,
            StorageClass::Function.word(),
            max_uint2_const_id,
        ],
    );
    ctx.build.loop_counters.push(counter_instruction);

    let break_if_block = ctx.gen_id();
    ctx.build.consume(block, OP_BRANCH, &[break_if_block]);
    block = Block::new(break_if_block);

    let load_id = ctx.gen_id();
    block.push(OP_LOAD, &[uint2_type_id, load_id, loop_counter_var_id]);

    let eq_id = ctx.gen_id();
    block.push(
        OP_I_EQUAL,
        &[bool2_type_id, eq_id, zero_uint2_const_id, load_id],
    );
    let all_eq_id = ctx.gen_id();
    block.push(OP_ALL, &[bool_type_id, all_eq_id, eq_id]);

    let inc_counter_block_id = ctx.gen_id();
    block.push(
        OP_SELECTION_MERGE,
        &[inc_counter_block_id, SELECTION_CONTROL_NONE],
    );
    ctx.build.consume(
        block,
        OP_BRANCH_CONDITIONAL,
        &[all_eq_id, merge_id, inc_counter_block_id],
    );
    block = Block::new(inc_counter_block_id);

    let low_id = ctx.gen_id();
    block.push(OP_COMPOSITE_EXTRACT, &[uint_type_id, low_id, load_id, 1]);
    let low_overflow_id = ctx.gen_id();
    block.push(
        OP_I_EQUAL,
        &[bool_type_id, low_overflow_id, low_id, zero_uint_const_id],
    );
    let carry_bit_id = ctx.gen_id();
    block.push(
        OP_SELECT,
        &[
            uint_type_id,
            carry_bit_id,
            low_overflow_id,
            one_uint_const_id,
            zero_uint_const_id,
        ],
    );
    let decrement_id = ctx.gen_id();
    block.push(
        OP_COMPOSITE_CONSTRUCT,
        &[uint2_type_id, decrement_id, carry_bit_id, one_uint_const_id],
    );
    let result_id = ctx.gen_id();
    block.push(OP_I_SUB, &[uint2_type_id, result_id, load_id, decrement_id]);
    block.push(OP_STORE, &[loop_counter_var_id, result_id]);

    block
}

/// The cached value of an expression (naga's `self.cached[handle]`).
fn cached(ctx: &mut FnCtx<'_, '_>, id: u32) -> Result<u32, CompileError> {
    ctx.cached[id as usize].ok_or_else(|| {
        ctx.invalid_ir(format!(
            "the expression {id} ({:?}) was not emitted before its use",
            ctx.lowered
                .expressions
                .get(id as usize)
                .map(|expr| &expr.kind)
        ))
    })
}

/// naga's `cache_expression_value` (mapped surface).
pub(super) fn cache_expression_value(
    ctx: &mut FnCtx<'_, '_>,
    id: u32,
    block: &mut Block,
) -> Result<(), CompileError> {
    if ctx.cached[id as usize].is_some() {
        return Ok(());
    }
    let ref_count = ctx.lowered.ref_counts[id as usize];
    let named = ctx.lowered.named.get(id as usize).copied().unwrap_or(false);
    if ref_count == 0 && !named {
        return Ok(());
    }
    let value = emit_expression(ctx, id, block)?;
    ctx.cached[id as usize] = Some(value);
    Ok(())
}

/// The expression arms (naga's `cache_expression_value` match).
fn emit_expression(
    ctx: &mut FnCtx<'_, '_>,
    id: u32,
    block: &mut Block,
) -> Result<u32, CompileError> {
    let expr = ctx.lowered.expressions[id as usize].clone();
    let result_type = ctx.writer.expression_type_id(expr.ty)?;
    let value = match expr.kind {
        VExprKind::Literal(value) => ctx.writer.get_constant_scalar(value),
        VExprKind::Compose { components } => {
            if expr.is_const {
                let flattened = flatten_const_compose(ctx, expr.ty, &components);
                let mut constituent_ids = Vec::with_capacity(flattened.len());
                for component in flattened {
                    constituent_ids.push(cached(ctx, component)?);
                }
                ctx.writer
                    .get_constant_composite(CompositeLookup::Handle(expr.ty), &constituent_ids)?
            } else {
                let mut constituent_ids = Vec::with_capacity(components.len());
                for component in components {
                    constituent_ids.push(cached(ctx, component)?);
                }
                let result = ctx.gen_id();
                let mut operands = vec![result_type, result];
                operands.extend(constituent_ids);
                block.push(OP_COMPOSITE_CONSTRUCT, &operands);
                result
            }
        }
        VExprKind::Splat { size, value } => {
            let value_id = cached(ctx, value)?;
            if expr.is_const {
                let constituents = &[value_id; 4][..size.components() as usize];
                ctx.writer.get_constant_composite(
                    CompositeLookup::LocalVector {
                        size,
                        scalar: scalar_of(ctx, expr.ty),
                    },
                    constituents,
                )?
            } else {
                let result = ctx.gen_id();
                let mut operands = vec![result_type, result];
                for _ in 0..size.components() {
                    operands.push(value_id);
                }
                block.push(OP_COMPOSITE_CONSTRUCT, &operands);
                result
            }
        }
        VExprKind::Access { base, index } => {
            let base_expr = ctx.lowered.expressions[base as usize].clone();
            let base_is_pointer = is_pointer_expr(ctx, base);
            if base_is_pointer {
                // Deferred: the consumer's access chain handles it. naga
                // still resolves the expression's pointer result type at
                // the top of `cache_expression_value`, which allocates it
                // before any later code — replicate that ordering.
                resolve_chain_pointer_type(ctx, id)?;
                0
            } else if is_spilled(ctx, base) {
                ctx.build.spilled_accesses.push(id);
                maybe_access_spilled_composite(ctx, id, &result_type, block)?
            } else {
                match ctx.writer.module.ty(base_expr.ty) {
                    IrType::Vector { .. } => {
                        let index_id = cached(ctx, index)?;
                        let base_id = cached(ctx, base)?;
                        match literal_index(ctx, index) {
                            Some(known) => {
                                let result = ctx.gen_id();
                                block.push(
                                    OP_COMPOSITE_EXTRACT,
                                    &[result_type, result, base_id, known],
                                );
                                result
                            }
                            None => {
                                let result = ctx.gen_id();
                                block.push(
                                    OP_VECTOR_EXTRACT_DYNAMIC,
                                    &[result_type, result, base_id, index_id],
                                );
                                result
                            }
                        }
                    }
                    IrType::Array { .. } | IrType::Matrix { .. } => {
                        match literal_index(ctx, index) {
                            Some(known) => {
                                let base_id = cached(ctx, base)?;
                                let result = ctx.gen_id();
                                block.push(
                                    OP_COMPOSITE_EXTRACT,
                                    &[result_type, result, base_id, known],
                                );
                                result
                            }
                            None => {
                                // Dynamic rvalue indexing: spill to a
                                // temporary, then access it.
                                spill_to_internal_variable(ctx, base, block);
                                ctx.build.spilled_accesses.push(id);
                                maybe_access_spilled_composite(ctx, id, &result_type, block)?
                            }
                        }
                    }
                    other => {
                        return Err(ctx.invalid_ir(format!(
                            "an access on an unsupported base type ({other:?})"
                        )));
                    }
                }
            }
        }
        VExprKind::AccessIndex { base, index } => {
            if is_pointer_expr(ctx, base) {
                resolve_chain_pointer_type(ctx, id)?;
                0
            } else if is_spilled(ctx, base) {
                ctx.build.spilled_accesses.push(id);
                maybe_access_spilled_composite(ctx, id, &result_type, block)?
            } else {
                let base_id = cached(ctx, base)?;
                let result = ctx.gen_id();
                block.push(OP_COMPOSITE_EXTRACT, &[result_type, result, base_id, index]);
                result
            }
        }
        VExprKind::Global(global) => ctx.global_access_id(global)?,
        VExprKind::LocalVar(_) => unreachable!("local variables are cached by their id"),
        VExprKind::Argument(index) => ctx.parameter_id(index),
        VExprKind::Load { pointer } => write_checked_load(ctx, pointer, &result_type, block)?,
        VExprKind::Unary { op, expr: operand } => {
            let operand_id = cached(ctx, operand)?;
            let operand_expr = ctx.lowered.expressions[operand as usize].clone();
            if matches!(ctx.writer.module.ty(operand_expr.ty), IrType::Matrix { .. }) {
                // Matrix negation: per column.
                write_matrix_unary(ctx, op, operand_id, expr.ty, &result_type, block)?
            } else {
                let opcode = match op {
                    crate::ir::UnaryOp::Neg => match scalar_of(ctx, operand_expr.ty) {
                        ScalarType::F32 => OP_F_NEGATE,
                        ScalarType::I32 => OP_S_NEGATE,
                        _ => return Err(ctx.invalid_ir("negation of a non-numeric value")),
                    },
                    crate::ir::UnaryOp::Not => OP_LOGICAL_NOT,
                    crate::ir::UnaryOp::BitNot => OP_NOT,
                };
                let result = ctx.gen_id();
                block.push(opcode, &[result_type, result, operand_id]);
                result
            }
        }
        VExprKind::Binary { op, left, right } => emit_binary(ctx, op, left, right, expr.ty, block)?,
        VExprKind::Math { fun, args } => emit_math(ctx, fun, &args, expr.ty, block)?,
        VExprKind::As { expr, kind } => write_as_expression(ctx, expr, kind, &result_type, block)?,
        VExprKind::Select {
            condition,
            accept,
            reject,
        } => {
            let mut condition_id = cached(ctx, condition)?;
            let accept_id = cached(ctx, accept)?;
            let reject_id = cached(ctx, reject)?;
            let condition_expr = ctx.lowered.expressions[condition as usize].clone();
            let accept_expr = ctx.lowered.expressions[accept as usize].clone();
            let result = ctx.gen_id();
            if matches!(ctx.writer.module.ty(condition_expr.ty), IrType::Bool)
                && matches!(ctx.writer.module.ty(accept_expr.ty), IrType::Vector { .. })
            {
                // A scalar condition over vector objects: build the bool
                // vector (naga splats the condition).
                let size = match ctx.writer.module.ty(accept_expr.ty) {
                    IrType::Vector { size, .. } => *size,
                    _ => unreachable!("the accept type is a vector"),
                };
                let bool_vector_type = ctx.writer.get_numeric_type_id(NumericType::Vector {
                    size,
                    scalar: ScalarType::Bool,
                });
                let splat = ctx.gen_id();
                let mut operands = vec![bool_vector_type, splat];
                for _ in 0..size.components() {
                    operands.push(condition_id);
                }
                block.push(OP_COMPOSITE_CONSTRUCT, &operands);
                condition_id = splat;
            }
            block.push(
                OP_SELECT,
                &[result_type, result, condition_id, accept_id, reject_id],
            );
            result
        }
        VExprKind::Swizzle {
            size,
            vector,
            pattern,
        } => {
            let vector_id = cached(ctx, vector)?;
            let result = ctx.gen_id();
            let mut operands = vec![result_type, result, vector_id, vector_id];
            for component in &pattern[..size.components() as usize] {
                operands.push(u32::from(*component));
            }
            block.push(OP_VECTOR_SHUFFLE, &operands);
            result
        }
        VExprKind::ImageSample {
            image,
            sampler,
            coordinate,
            level,
            depth_ref,
        } => emit_image_sample(
            ctx, image, sampler, coordinate, level, depth_ref, expr.ty, block,
        )?,
        VExprKind::ImageLoad {
            image,
            coordinate,
            level,
        } => emit_image_load(ctx, image, coordinate, level, expr.ty, block)?,
        VExprKind::ImageQuerySize { image, level } => {
            emit_image_query_size(ctx, image, level, &result_type, block)?
        }
        VExprKind::CallResult { .. } => 0,
    };
    Ok(value)
}

/// The scalar of a (scalar or composite) type.
fn scalar_of(ctx: &FnCtx<'_, '_>, ty: TypeId) -> ScalarType {
    match ctx.writer.module.ty(ty) {
        IrType::Bool => ScalarType::Bool,
        IrType::I32 => ScalarType::I32,
        IrType::U32 => ScalarType::U32,
        IrType::F32 => ScalarType::F32,
        IrType::Vector { scalar, .. } | IrType::Matrix { scalar, .. } => *scalar,
        _ => ScalarType::F32,
    }
}

/// Whether an expression yields a pointer (a reference chain root or an
/// access over one): the consumer defers these to its access chain.
fn is_pointer_expr(ctx: &FnCtx<'_, '_>, id: u32) -> bool {
    match ctx.lowered.expressions[id as usize].kind {
        VExprKind::Global(global) => {
            ctx.writer.globals[global as usize]
                .is_some_and(|var| var.class != StorageClass::UniformConstant)
                && ctx.writer.module.globals[global as usize].address_space != AddressSpace::Handle
        }
        VExprKind::LocalVar(_) => true,
        VExprKind::Access { .. } | VExprKind::AccessIndex { .. } => true,
        _ => false,
    }
}

/// Whether a base expression was spilled to a temporary.
fn is_spilled(ctx: &FnCtx<'_, '_>, id: u32) -> bool {
    ctx.build.spilled.iter().any(|(have, _)| *have == id)
}

/// A literal index value, when the index expression is a const integer.
fn literal_index(ctx: &FnCtx<'_, '_>, index: u32) -> Option<u32> {
    match &ctx.lowered.expressions[index as usize].kind {
        VExprKind::Literal(Lit::U32(value)) => Some(*value),
        VExprKind::Literal(Lit::I32(value)) if *value >= 0 => Some(*value as u32),
        _ => None,
    }
}

/// naga's `flatten_compose` over a const compose's components.
fn flatten_const_compose(ctx: &mut FnCtx<'_, '_>, ty: TypeId, components: &[u32]) -> Vec<u32> {
    let size = match ctx.writer.module.ty(ty) {
        IrType::Vector { size, .. } => size.components() as usize,
        _ => return components.to_vec(),
    };
    let mut flat: Vec<u32> = Vec::with_capacity(size);
    for component in components {
        match ctx.lowered.expressions[*component as usize].kind {
            VExprKind::Compose {
                components: ref inner,
            } => flat.extend_from_slice(inner),
            _ => flat.push(*component),
        }
    }
    for index in 0..flat.len() {
        let replacements: Option<Vec<u32>> =
            match ctx.lowered.expressions[flat[index] as usize].kind {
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

/// The access id of a global for this function.
impl<'w, 'a> FnCtx<'w, 'a> {
    fn global_access_id(&mut self, global: u32) -> Result<u32, CompileError> {
        self.writer
            .globals
            .get(global as usize)
            .and_then(|slot| slot.as_ref().map(|var: &GlobalVar| var.access_id))
            .ok_or_else(|| self.invalid_ir("a global reference was not emitted"))
    }
}

/// naga's `write_access_chain`: walk a deferred pointer chain to its
/// root, then emit one `OpAccessChain` with the indices in order.
fn write_access_chain(
    ctx: &mut FnCtx<'_, '_>,
    mut expr: u32,
    block: &mut Block,
) -> Result<ExpressionPointer, CompileError> {
    // The chain's result type: a pointer to the expression's value type
    // in the root's storage class.
    let value_type = ctx.lowered.expressions[expr as usize].ty;
    let mut indices: Vec<u32> = Vec::new();
    let root = loop {
        if let Some((_, spilled_id, _)) = spilled_entry(ctx, expr) {
            break spilled_id;
        }
        let kind = ctx.lowered.expressions[expr as usize].kind.clone();
        match kind {
            VExprKind::Access { base, index } => {
                let index_id = cached(ctx, index)?;
                indices.push(index_id);
                expr = base;
            }
            VExprKind::AccessIndex { base, index } => {
                let index_id = ctx.writer.get_index_constant(index);
                indices.push(index_id);
                expr = base;
            }
            VExprKind::Global(global) => {
                let var = ctx.writer.globals[global as usize]
                    .ok_or_else(|| ctx.invalid_ir("a global reference was not emitted"))?;
                break var.access_id;
            }
            VExprKind::LocalVar(local) => {
                break ctx.local_ids[local as usize];
            }
            VExprKind::Argument(index) => {
                break ctx.parameter_id(index);
            }
            other => {
                return Err(ctx.invalid_ir(format!("an unexpected pointer expression ({other:?})")));
            }
        }
    };
    if indices.is_empty() {
        return Ok(ExpressionPointer::Ready { pointer_id: root });
    }
    indices.reverse();
    // The pointer's class: the root's class (locals are Function).
    let class = root_class(ctx, expr);
    let value_type_id = ctx.writer.expression_type_id(value_type)?;
    let pointer_type = ctx.writer.get_pointer_type_id(value_type_id, class);
    let pointer_id = ctx.gen_id();
    let mut operands = vec![pointer_type, pointer_id, root];
    operands.extend(indices);
    block.push(OP_ACCESS_CHAIN, &operands);
    Ok(ExpressionPointer::Ready { pointer_id })
}

/// The spilled entry for an expression, if any: `(base, var id)`.
fn spilled_entry(ctx: &FnCtx<'_, '_>, expr: u32) -> Option<(u32, u32, ())> {
    ctx.build
        .spilled
        .iter()
        .find(|(have, _)| *have == expr)
        .map(|(have, _)| (*have, spilled_id_of(ctx, *have), ()))
}

/// The temporary variable id a base was spilled to.
fn spilled_id_of(ctx: &FnCtx<'_, '_>, base: u32) -> u32 {
    // The spill instruction's result id is encoded as the second word of
    // the stored OpVariable instruction.
    let (_, instruction) = ctx
        .build
        .spilled
        .iter()
        .find(|(have, _)| *have == base)
        .expect("the base was spilled");
    instruction[2]
}

/// Resolves (and thereby allocates, in naga's order) the pointer type of
/// a deferred access chain.
fn resolve_chain_pointer_type(ctx: &mut FnCtx<'_, '_>, expr: u32) -> Result<(), CompileError> {
    let value_ty = ctx.lowered.expressions[expr as usize].ty;
    let class = root_class(ctx, chain_root(ctx, expr));
    let base = ctx.writer.expression_type_id(value_ty)?;
    ctx.writer.get_pointer_type_id(base, class);
    Ok(())
}

/// The root expression of a deferred access chain.
fn chain_root(ctx: &FnCtx<'_, '_>, mut expr: u32) -> u32 {
    loop {
        match ctx.lowered.expressions[expr as usize].kind {
            VExprKind::Access { base, .. } | VExprKind::AccessIndex { base, .. } => expr = base,
            _ => return expr,
        }
    }
}

/// The storage class of a chain's root expression.
fn root_class(ctx: &FnCtx<'_, '_>, root: u32) -> StorageClass {
    match ctx.lowered.expressions[root as usize].kind {
        VExprKind::Global(global) => ctx
            .writer
            .globals
            .get(global as usize)
            .and_then(|slot| slot.as_ref().map(|var| var.class))
            .unwrap_or(StorageClass::Function),
        _ => StorageClass::Function,
    }
}

/// naga's `write_checked_load` (unchecked bounds policies: the access
/// chain plus the load).
fn write_checked_load(
    ctx: &mut FnCtx<'_, '_>,
    pointer: u32,
    result_type: &u32,
    block: &mut Block,
) -> Result<u32, CompileError> {
    let ExpressionPointer::Ready { pointer_id } = write_access_chain(ctx, pointer, block)?;
    let result = ctx.gen_id();
    block.push(OP_LOAD, &[*result_type, result, pointer_id]);
    Ok(result)
}

/// naga's `spill_to_internal_variable`.
fn spill_to_internal_variable(ctx: &mut FnCtx<'_, '_>, base: u32, block: &mut Block) {
    let base_ty = ctx.lowered.expressions[base as usize].ty;
    let spill_variable_id = match ctx.build.spilled.iter().find(|(have, _)| *have == base) {
        Some((_, instruction)) => instruction[2],
        None => {
            let type_id = ctx
                .writer
                .expression_type_id(base_ty)
                .expect("the spilled type resolves");
            let pointer = ctx
                .writer
                .get_pointer_type_id(type_id, StorageClass::Function);
            let id = ctx.gen_id();
            let mut instruction = Vec::new();
            push_op(
                &mut instruction,
                OP_VARIABLE,
                &[pointer, id, StorageClass::Function.word()],
            );
            ctx.build.spilled.push((base, instruction));
            id
        }
    };
    let base_id = cached(ctx, base).expect("the spilled base was emitted");
    block.push(OP_STORE, &[spill_variable_id, base_id]);
}

/// naga's `maybe_access_spilled_composite`.
fn maybe_access_spilled_composite(
    ctx: &mut FnCtx<'_, '_>,
    access: u32,
    result_type: &u32,
    block: &mut Block,
) -> Result<u32, CompileError> {
    let access_uses = ctx
        .build
        .access_uses
        .iter()
        .find(|(have, _)| *have == access)
        .map(|(_, count)| *count)
        .unwrap_or(0);
    if access_uses == ctx.lowered.ref_counts[access as usize] {
        // Only other accesses use this expression: defer.
        Ok(0)
    } else {
        write_checked_load(ctx, access, result_type, block)
    }
}

/// The binary-op table (naga's `Expression::Binary` arm).
fn emit_binary(
    ctx: &mut FnCtx<'_, '_>,
    op: crate::ir::BinaryOp,
    left: u32,
    right: u32,
    result_ty: TypeId,
    block: &mut Block,
) -> Result<u32, CompileError> {
    use crate::ir::BinaryOp as Op;
    let result_type = ctx.writer.expression_type_id(result_ty)?;
    let left_expr = ctx.lowered.expressions[left as usize].clone();
    let right_expr = ctx.lowered.expressions[right as usize].clone();
    let left_id = cached(ctx, left)?;
    let right_id = cached(ctx, right)?;

    let left_def = ctx.writer.module.ty(left_expr.ty).clone();
    let right_def = ctx.writer.module.ty(right_expr.ty).clone();
    let scalar = scalar_of(ctx, left_expr.ty);
    let is_matrix = |ty: &IrType| matches!(ty, IrType::Matrix { .. });
    let is_vector = |ty: &IrType| matches!(ty, IrType::Vector { .. });

    let result = ctx.gen_id();

    match op {
        Op::Add | Op::Sub => {
            if is_matrix(&left_def) {
                // Matrix add/subtract: per column, then a composite.
                write_matrix_matrix_column_op(
                    ctx,
                    op,
                    left_id,
                    right_id,
                    result_ty,
                    &result_type,
                    block,
                )?;
                return Ok(result);
            }
            let opcode = if scalar == ScalarType::F32 {
                if op == Op::Add { OP_F_ADD } else { OP_F_SUB }
            } else if op == Op::Add {
                OP_I_ADD
            } else {
                OP_I_SUB
            };
            block.push(opcode, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::Mul => match (&left_def, &right_def) {
            (IrType::Matrix { .. }, IrType::Matrix { .. }) => {
                block.push(
                    OP_MATRIX_TIMES_MATRIX,
                    &[result_type, result, left_id, right_id],
                );
                Ok(result)
            }
            (IrType::Matrix { .. }, IrType::Vector { .. }) => {
                block.push(
                    OP_MATRIX_TIMES_VECTOR,
                    &[result_type, result, left_id, right_id],
                );
                Ok(result)
            }
            (IrType::Vector { .. }, IrType::Matrix { .. }) => {
                block.push(
                    OP_VECTOR_TIMES_MATRIX,
                    &[result_type, result, left_id, right_id],
                );
                Ok(result)
            }
            (IrType::Matrix { .. }, IrType::F32) | (IrType::F32, IrType::Matrix { .. }) => {
                let (matrix, scalar_value) = if is_matrix(&left_def) {
                    (left_id, right_id)
                } else {
                    (right_id, left_id)
                };
                block.push(
                    OP_MATRIX_TIMES_SCALAR,
                    &[result_type, result, matrix, scalar_value],
                );
                Ok(result)
            }
            (IrType::Vector { .. }, IrType::I32 | IrType::U32 | IrType::F32)
            | (IrType::I32 | IrType::U32 | IrType::F32, IrType::Vector { .. }) => {
                let (vector, scalar_value) = if is_vector(&left_def) {
                    (left_id, right_id)
                } else {
                    (right_id, left_id)
                };
                if scalar == ScalarType::F32 {
                    block.push(
                        OP_VECTOR_TIMES_SCALAR,
                        &[result_type, result, vector, scalar_value],
                    );
                } else {
                    // naga's `write_vector_scalar_mult` for integers: a
                    // splat, then `OpIMul`.
                    let size = match if is_vector(&left_def) {
                        &left_def
                    } else {
                        &right_def
                    } {
                        IrType::Vector { size, .. } => *size,
                        _ => unreachable!("the operand is a vector"),
                    };
                    let splat = ctx.gen_id();
                    let mut operands = vec![result_type, splat];
                    for _ in 0..size.components() {
                        operands.push(scalar_value);
                    }
                    block.push(OP_COMPOSITE_CONSTRUCT, &operands);
                    block.push(OP_I_MUL, &[result_type, result, vector, splat]);
                }
                Ok(result)
            }
            _ => {
                let opcode = if scalar == ScalarType::F32 {
                    OP_F_MUL
                } else {
                    OP_I_MUL
                };
                block.push(opcode, &[result_type, result, left_id, right_id]);
                Ok(result)
            }
        },
        Op::Div => {
            if scalar.is_integer() {
                // naga wraps integer division in a helper function
                // (`naga_div`) that is outside the mapped surface.
                return Err(ctx
                    .invalid_ir("integer division is outside the mapped surface (naga wraps it)"));
            }
            block.push(OP_F_DIV, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::Rem => {
            if scalar.is_integer() {
                return Err(ctx.invalid_ir(
                    "integer remainder is outside the mapped surface (naga wraps it)",
                ));
            }
            block.push(OP_F_REM, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::Shl => {
            block.push(
                OP_SHIFT_LEFT_LOGICAL,
                &[result_type, result, left_id, right_id],
            );
            Ok(result)
        }
        Op::Shr => {
            let opcode = if scalar == ScalarType::I32 {
                OP_SHIFT_RIGHT_ARITHMETIC
            } else {
                OP_SHIFT_RIGHT_LOGICAL
            };
            block.push(opcode, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::BitAnd => {
            block.push(OP_BITWISE_AND, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::BitXor => {
            block.push(OP_BITWISE_XOR, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::BitOr => {
            block.push(OP_BITWISE_OR, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::LogicalAnd => {
            block.push(OP_LOGICAL_AND, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::LogicalOr => {
            block.push(OP_LOGICAL_OR, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::Equal => {
            let opcode = match scalar {
                ScalarType::F32 => OP_F_ORD_EQUAL,
                ScalarType::Bool => OP_LOGICAL_EQUAL,
                _ => OP_I_EQUAL,
            };
            block.push(opcode, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::NotEqual => {
            let opcode = match scalar {
                ScalarType::F32 => OP_F_ORD_NOT_EQUAL,
                ScalarType::Bool => OP_LOGICAL_NOT_EQUAL,
                _ => OP_I_NOT_EQUAL,
            };
            block.push(opcode, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::Less => {
            let opcode = match scalar {
                ScalarType::F32 => OP_F_ORD_LESS_THAN,
                ScalarType::I32 => OP_S_LESS_THAN,
                _ => OP_U_LESS_THAN,
            };
            block.push(opcode, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::LessEqual => {
            let opcode = match scalar {
                ScalarType::F32 => OP_F_ORD_LESS_THAN_EQUAL,
                ScalarType::I32 => OP_S_LESS_THAN_EQUAL,
                _ => OP_U_LESS_THAN_EQUAL,
            };
            block.push(opcode, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::Greater => {
            let opcode = match scalar {
                ScalarType::F32 => OP_F_ORD_GREATER_THAN,
                ScalarType::I32 => OP_S_GREATER_THAN,
                _ => OP_U_GREATER_THAN,
            };
            block.push(opcode, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
        Op::GreaterEqual => {
            let opcode = match scalar {
                ScalarType::F32 => OP_F_ORD_GREATER_THAN_EQUAL,
                ScalarType::I32 => OP_S_GREATER_THAN_EQUAL,
                _ => OP_U_GREATER_THAN_EQUAL,
            };
            block.push(opcode, &[result_type, result, left_id, right_id]);
            Ok(result)
        }
    }
}

/// naga's `write_matrix_matrix_column_op`.
fn write_matrix_matrix_column_op(
    ctx: &mut FnCtx<'_, '_>,
    op: crate::ir::BinaryOp,
    left_id: u32,
    right_id: u32,
    result_ty: TypeId,
    result_type: &u32,
    block: &mut Block,
) -> Result<(), CompileError> {
    let (columns, rows, scalar) = match ctx.writer.module.ty(result_ty) {
        IrType::Matrix {
            columns,
            rows,
            scalar,
        } => (*columns, *rows, *scalar),
        _ => return Err(ctx.invalid_ir("matrix arithmetic on a non-matrix")),
    };
    let vector_type = ctx
        .writer
        .get_numeric_type_id(NumericType::Vector { size: rows, scalar });
    let opcode = if op == crate::ir::BinaryOp::Add {
        OP_F_ADD
    } else {
        OP_F_SUB
    };
    let mut column_ids = Vec::with_capacity(columns.components() as usize);
    for column in 0..columns.components() {
        let left_column = ctx.gen_id();
        block.push(
            OP_COMPOSITE_EXTRACT,
            &[vector_type, left_column, left_id, u32::from(column)],
        );
        let right_column = ctx.gen_id();
        block.push(
            OP_COMPOSITE_EXTRACT,
            &[vector_type, right_column, right_id, u32::from(column)],
        );
        let value = ctx.gen_id();
        block.push(opcode, &[vector_type, value, left_column, right_column]);
        column_ids.push(value);
    }
    let result = ctx.gen_id();
    let mut operands = vec![*result_type, result];
    operands.extend(column_ids);
    block.push(OP_COMPOSITE_CONSTRUCT, &operands);
    Ok(())
}

/// Matrix negation: per column.
fn write_matrix_unary(
    ctx: &mut FnCtx<'_, '_>,
    op: crate::ir::UnaryOp,
    operand_id: u32,
    result_ty: TypeId,
    result_type: &u32,
    block: &mut Block,
) -> Result<u32, CompileError> {
    if op != crate::ir::UnaryOp::Neg {
        return Err(ctx.invalid_ir("the only matrix unary is negation"));
    }
    let (columns, rows, scalar) = match ctx.writer.module.ty(result_ty) {
        IrType::Matrix {
            columns,
            rows,
            scalar,
        } => (*columns, *rows, *scalar),
        _ => return Err(ctx.invalid_ir("matrix negation on a non-matrix")),
    };
    let vector_type = ctx
        .writer
        .get_numeric_type_id(NumericType::Vector { size: rows, scalar });
    let mut column_ids = Vec::with_capacity(columns.components() as usize);
    for column in 0..columns.components() {
        let source = ctx.gen_id();
        block.push(
            OP_COMPOSITE_EXTRACT,
            &[vector_type, source, operand_id, u32::from(column)],
        );
        let negated = ctx.gen_id();
        block.push(OP_F_NEGATE, &[vector_type, negated, source]);
        column_ids.push(negated);
    }
    let result = ctx.gen_id();
    let mut operands = vec![*result_type, result];
    operands.extend(column_ids);
    block.push(OP_COMPOSITE_CONSTRUCT, &operands);
    Ok(result)
}

/// The math builtins (naga's `Expression::Math` arm).
fn emit_math(
    ctx: &mut FnCtx<'_, '_>,
    fun: BuiltinFunction,
    args: &[u32],
    result_ty: TypeId,
    block: &mut Block,
) -> Result<u32, CompileError> {
    let result_type = ctx.writer.expression_type_id(result_ty)?;
    let mut arg_ids = Vec::with_capacity(args.len());
    for arg in args {
        arg_ids.push(cached(ctx, *arg)?);
    }
    let scalar = scalar_of(ctx, ctx.lowered.expressions[args[0] as usize].ty);
    let result = ctx.gen_id();
    match fun {
        BuiltinFunction::Abs => match scalar {
            ScalarType::F32 => {
                ext_inst(ctx, block, result_type, result, GLSL_STD450_F_ABS, &arg_ids)
            }
            ScalarType::I32 => {
                ext_inst(ctx, block, result_type, result, GLSL_STD450_S_ABS, &arg_ids)
            }
            ScalarType::U32 => {
                // naga emits a copy for u32 abs.
                block.push(OP_COPY_OBJECT, &[result_type, result, arg_ids[0]]);
                Ok(result)
            }
            ScalarType::Bool => Err(ctx.invalid_ir("abs of a boolean")),
        },
        BuiltinFunction::Min => {
            let op = match scalar {
                ScalarType::F32 => GLSL_STD450_F_MIN,
                ScalarType::I32 => GLSL_STD450_S_MIN,
                ScalarType::U32 => GLSL_STD450_U_MIN,
                ScalarType::Bool => return Err(ctx.invalid_ir("min of a boolean")),
            };
            ext_inst(ctx, block, result_type, result, op, &arg_ids)
        }
        BuiltinFunction::Max => {
            let op = match scalar {
                ScalarType::F32 => GLSL_STD450_F_MAX,
                ScalarType::I32 => GLSL_STD450_S_MAX,
                ScalarType::U32 => GLSL_STD450_U_MAX,
                ScalarType::Bool => return Err(ctx.invalid_ir("max of a boolean")),
            };
            ext_inst(ctx, block, result_type, result, op, &arg_ids)
        }
        BuiltinFunction::Clamp => match scalar {
            ScalarType::F32 => ext_inst(
                ctx,
                block,
                result_type,
                result,
                GLSL_STD450_F_CLAMP,
                &arg_ids,
            ),
            ScalarType::I32 | ScalarType::U32 => {
                // WGSL's integer clamp is min(max(x, low), high).
                let (min_op, max_op) = if scalar == ScalarType::I32 {
                    (GLSL_STD450_S_MIN, GLSL_STD450_S_MAX)
                } else {
                    (GLSL_STD450_U_MIN, GLSL_STD450_U_MAX)
                };
                let max_id = ctx.gen_id();
                ext_inst(ctx, block, result_type, max_id, max_op, &arg_ids[0..2])?;
                ext_inst(
                    ctx,
                    block,
                    result_type,
                    result,
                    min_op,
                    &[max_id, arg_ids[2]],
                )
            }
            ScalarType::Bool => Err(ctx.invalid_ir("clamp of a boolean")),
        },
        BuiltinFunction::Dot => {
            block.push(OP_DOT, &[result_type, result, arg_ids[0], arg_ids[1]]);
            Ok(result)
        }
        BuiltinFunction::Normalize => ext_inst(
            ctx,
            block,
            result_type,
            result,
            GLSL_STD450_NORMALIZE,
            &arg_ids,
        ),
        BuiltinFunction::Sqrt => {
            ext_inst(ctx, block, result_type, result, GLSL_STD450_SQRT, &arg_ids)
        }
        BuiltinFunction::Pow => {
            ext_inst(ctx, block, result_type, result, GLSL_STD450_POW, &arg_ids)
        }
        _ => Err(ctx.invalid_ir(format!(
            "a math builtin outside the mapped surface ({fun:?})"
        ))),
    }
}

/// One `OpExtInst` on GLSL.std.450 (id 1).
fn ext_inst(
    ctx: &mut FnCtx<'_, '_>,
    block: &mut Block,
    result_type: u32,
    result: u32,
    instruction: u32,
    operands: &[u32],
) -> Result<u32, CompileError> {
    let mut words = vec![result_type, result, ctx.writer.gl450, instruction];
    words.extend_from_slice(operands);
    block.push(OP_EXT_INST, &words);
    Ok(result)
}

/// naga's `write_as_expression` (value conversions). naga builds the
/// `Cast` first and allocates the result id when the instruction is
/// pushed — after any clamp the float→int path emits.
fn write_as_expression(
    ctx: &mut FnCtx<'_, '_>,
    expr: u32,
    kind: lower::CastKind,
    result_type: &u32,
    block: &mut Block,
) -> Result<u32, CompileError> {
    use lower::CastKind as Sk;
    let expr_id = cached(ctx, expr)?;
    let operand = ctx.lowered.expressions[expr as usize].clone();
    let src_scalar = scalar_of(ctx, operand.ty);
    let src_kind = match src_scalar {
        ScalarType::Bool => Sk::Bool,
        ScalarType::I32 => Sk::Sint,
        ScalarType::U32 => Sk::Uint,
        ScalarType::F32 => Sk::Float,
    };
    // Identity casts emit nothing (some Adreno drivers are confused by
    // no-op bitcasts).
    if src_kind == kind {
        return Ok(expr_id);
    }
    match (src_kind, kind) {
        (Sk::Float, Sk::Sint) | (Sk::Float, Sk::Uint) => {
            // Clamp against the representable range, then convert.
            let (min, max) = if kind == Sk::Sint {
                (-2147483648.0_f32, 2147483520.0_f32)
            } else {
                (0.0_f32, 4294967040.0_f32)
            };
            let expr_type = ctx.writer.expression_type_id(operand.ty)?;
            // naga interleaves: min constant, min splat, max constant,
            // max splat.
            let (min_const, max_const) = match ctx.writer.module.ty(operand.ty) {
                IrType::Vector { size, scalar } => {
                    let lookup = CompositeLookup::LocalVector {
                        size: *size,
                        scalar: *scalar,
                    };
                    let min_id = ctx.writer.get_constant_scalar(Lit::F32(min));
                    let min_vec = ctx.writer.get_constant_composite(
                        lookup,
                        &vec![min_id; size.components() as usize],
                    )?;
                    let max_id = ctx.writer.get_constant_scalar(Lit::F32(max));
                    let max_vec = ctx.writer.get_constant_composite(
                        lookup,
                        &vec![max_id; size.components() as usize],
                    )?;
                    (min_vec, max_vec)
                }
                _ => (
                    ctx.writer.get_constant_scalar(Lit::F32(min)),
                    ctx.writer.get_constant_scalar(Lit::F32(max)),
                ),
            };
            let clamp_id = ctx.gen_id();
            ext_inst(
                ctx,
                block,
                expr_type,
                clamp_id,
                GLSL_STD450_F_CLAMP,
                &[expr_id, min_const, max_const],
            )?;
            let opcode = if kind == Sk::Sint {
                OP_CONVERT_F_TO_S
            } else {
                OP_CONVERT_F_TO_U
            };
            let result = ctx.gen_id();
            block.push(opcode, &[*result_type, result, clamp_id]);
            Ok(result)
        }
        (Sk::Sint, Sk::Float) => {
            let result = ctx.gen_id();
            block.push(OP_CONVERT_S_TO_F, &[*result_type, result, expr_id]);
            Ok(result)
        }
        (Sk::Uint, Sk::Float) => {
            let result = ctx.gen_id();
            block.push(OP_CONVERT_U_TO_F, &[*result_type, result, expr_id]);
            Ok(result)
        }
        // Same-width int↔uint is a bitcast.
        (Sk::Sint, Sk::Uint) | (Sk::Uint, Sk::Sint) => {
            let result = ctx.gen_id();
            block.push(OP_BITCAST, &[*result_type, result, expr_id]);
            Ok(result)
        }
        _ => Err(ctx.invalid_ir("a conversion outside the mapped surface (bool casts)")),
    }
}

/// The image-sample path (naga's `write_image_sample`).
#[expect(
    clippy::too_many_arguments,
    reason = "the port carries naga's operand list verbatim"
)]
fn emit_image_sample(
    ctx: &mut FnCtx<'_, '_>,
    image: u32,
    sampler: u32,
    coordinate: u32,
    level: SampleLevel,
    depth_ref: Option<u32>,
    result_ty: TypeId,
    block: &mut Block,
) -> Result<u32, CompileError> {
    let image_id = ctx.handle_id(image)?;
    let image_ty = ctx.lowered.expressions[image as usize].ty;
    let is_depth = matches!(ctx.writer.module.ty(image_ty), IrType::TextureDepth2D);
    // A depth image without a depth reference yields vec4 and needs the
    // first component extracted.
    let needs_sub_access = is_depth && depth_ref.is_none();
    let sample_result_type = if needs_sub_access {
        ctx.writer.get_numeric_type_id(NumericType::Vector {
            size: VectorSize::Four,
            scalar: ScalarType::F32,
        })
    } else {
        ctx.writer.expression_type_id(result_ty)?
    };

    let image_type_id = ctx.writer.get_handle_type_id(image_ty)?;
    let sampled_image_type = ctx
        .writer
        .get_localtype_id(super::LocalType::SampledImage { image_type_id });

    let sampler_id = ctx.handle_id(sampler)?;
    let coordinates_id = cached(ctx, coordinate)?;

    let sampled_image_id = ctx.gen_id();
    block.push(
        OP_SAMPLED_IMAGE,
        &[sampled_image_type, sampled_image_id, image_id, sampler_id],
    );
    let result = ctx.gen_id();
    let depth_id = match depth_ref {
        Some(depth_ref) => Some(cached(ctx, depth_ref)?),
        None => None,
    };
    match level {
        SampleLevel::Auto => {
            let mut operands = vec![sample_result_type, result, sampled_image_id, coordinates_id];
            if let Some(depth_id) = depth_id {
                operands.push(depth_id);
            }
            block.push(
                if depth_id.is_some() {
                    OP_IMAGE_SAMPLE_DREF_IMPLICIT_LOD
                } else {
                    OP_IMAGE_SAMPLE_IMPLICIT_LOD
                },
                &operands,
            );
        }
        SampleLevel::Exact(level_expr) => {
            let mut operands = vec![sample_result_type, result, sampled_image_id, coordinates_id];
            if let Some(depth_id) = depth_id {
                operands.push(depth_id);
            }
            let mut lod_id = cached(ctx, level_expr)?;
            // SPIR-V expects a float LOD; a depth image's integer level
            // converts.
            if is_depth {
                let operand_ty = ctx.lowered.expressions[level_expr as usize].ty;
                let convert = match ctx.writer.module.ty(operand_ty) {
                    IrType::U32 => OP_CONVERT_U_TO_F,
                    _ => OP_CONVERT_S_TO_F,
                };
                let converted = ctx.gen_id();
                let f32_type = ctx
                    .writer
                    .get_numeric_type_id(NumericType::Scalar(ScalarType::F32));
                block.push(convert, &[f32_type, converted, lod_id]);
                lod_id = converted;
            }
            operands.push(IMAGE_OPERANDS_LOD);
            operands.push(lod_id);
            block.push(
                if depth_id.is_some() {
                    OP_IMAGE_SAMPLE_DREF_EXPLICIT_LOD
                } else {
                    OP_IMAGE_SAMPLE_EXPLICIT_LOD
                },
                &operands,
            );
        }
    }

    if needs_sub_access {
        let result_type = ctx.writer.expression_type_id(result_ty)?;
        let sub_id = ctx.gen_id();
        block.push(OP_COMPOSITE_EXTRACT, &[result_type, sub_id, result, 0]);
        Ok(sub_id)
    } else {
        Ok(result)
    }
}

/// The image-fetch path (naga's `write_image_load` for sampled images).
fn emit_image_load(
    ctx: &mut FnCtx<'_, '_>,
    image: u32,
    coordinate: u32,
    level: Option<u32>,
    result_ty: TypeId,
    block: &mut Block,
) -> Result<u32, CompileError> {
    let image_id = ctx.handle_id(image)?;
    let image_ty = ctx.lowered.expressions[image as usize].ty;
    let is_depth = matches!(ctx.writer.module.ty(image_ty), IrType::TextureDepth2D);
    let fetch_type = if is_depth {
        ctx.writer.get_numeric_type_id(NumericType::Vector {
            size: VectorSize::Four,
            scalar: ScalarType::F32,
        })
    } else {
        ctx.writer.expression_type_id(result_ty)?
    };
    let coordinates_id = cached(ctx, coordinate)?;
    let level_id = match level {
        Some(level) => Some(cached(ctx, level)?),
        None => None,
    };
    let result = ctx.gen_id();
    let mut operands = vec![fetch_type, result, image_id, coordinates_id];
    if let Some(level_id) = level_id {
        operands.push(IMAGE_OPERANDS_LOD);
        operands.push(level_id);
    }
    block.push(OP_IMAGE_FETCH, &operands);
    if is_depth {
        // The fetch yields vec4; take the first component.
        let result_type = ctx.writer.expression_type_id(result_ty)?;
        let component_id = ctx.gen_id();
        block.push(
            OP_COMPOSITE_EXTRACT,
            &[result_type, component_id, result, 0],
        );
        Ok(component_id)
    } else {
        Ok(result)
    }
}

/// The texture-dimensions path (naga's `ImageQuery::Size`).
fn emit_image_query_size(
    ctx: &mut FnCtx<'_, '_>,
    image: u32,
    level: Option<u32>,
    result_type: &u32,
    block: &mut Block,
) -> Result<u32, CompileError> {
    let image_id = ctx.handle_id(image)?;
    // The ImageQuery capability (insertion order after Shader).
    if !ctx.writer.capabilities.contains(&CAPABILITY_IMAGE_QUERY) {
        push_op(
            &mut ctx.writer.capabilities,
            OP_CAPABILITY,
            &[CAPABILITY_IMAGE_QUERY],
        );
    }
    let level_id = match level {
        Some(level) => cached(ctx, level)?,
        None => ctx.writer.get_index_constant(0),
    };
    let result = ctx.gen_id();
    block.push(
        OP_IMAGE_QUERY_SIZE_LOD,
        &[*result_type, result, image_id, level_id],
    );
    Ok(result)
}

/// naga's `write_entry_point_return`: per result member in order, the
/// store (with the struct decomposition), then the position y-flip
/// epilogue, then `OpReturn`.
fn write_entry_point_return(
    ctx: &mut FnCtx<'_, '_>,
    value_id: u32,
    block: &mut Block,
) -> Result<(), CompileError> {
    let function_index = ctx
        .entry
        .as_ref()
        .expect("the entry context is active")
        .entry
        .function as usize;
    let return_ty = ctx.writer.module.functions[function_index].return_type;
    let results = ctx
        .entry
        .as_ref()
        .expect("the entry context is active")
        .results
        .clone();
    let is_struct = return_ty
        .and_then(|ty| ctx.writer.module.types.get(ty as usize))
        .is_some_and(|ty| matches!(ty, IrType::Struct(_)));
    for (index, member) in results.iter().enumerate() {
        let member_value_id = if is_struct {
            let type_id = ctx.writer.expression_type_id(member.ty)?;
            let extract = ctx.gen_id();
            block.push(
                OP_COMPOSITE_EXTRACT,
                &[type_id, extract, value_id, index as u32],
            );
            extract
        } else {
            value_id
        };
        block.push(OP_STORE, &[member.id, member_value_id]);
        if member.position_output {
            write_epilogue_position_y_flip(ctx, member.id, block)?;
        }
    }
    ctx.build
        .consume(core::mem::replace(block, Block::new(0)), OP_RETURN, &[]);
    Ok(())
}

/// naga's `write_epilogue_position_y_flip`.
fn write_epilogue_position_y_flip(
    ctx: &mut FnCtx<'_, '_>,
    position_id: u32,
    block: &mut Block,
) -> Result<(), CompileError> {
    let float_type = ctx
        .writer
        .get_numeric_type_id(NumericType::Scalar(ScalarType::F32));
    let float_ptr_type = ctx
        .writer
        .get_pointer_type_id(float_type, StorageClass::Output);
    let index_y = ctx.writer.get_index_constant(1);
    let access = ctx.gen_id();
    block.push(
        OP_ACCESS_CHAIN,
        &[float_ptr_type, access, position_id, index_y],
    );
    let loaded = ctx.gen_id();
    block.push(OP_LOAD, &[float_type, loaded, access]);
    let negated = ctx.gen_id();
    block.push(OP_F_NEGATE, &[float_type, negated, loaded]);
    block.push(OP_STORE, &[access, negated]);
    Ok(())
}
