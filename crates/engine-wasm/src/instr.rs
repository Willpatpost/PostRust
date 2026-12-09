//! The instruction vocabulary (DIALECT.md §1.2): the complete admitted
//! MVP opcode set as one enum, with the STRUCTURAL link fields the
//! decoder fills in its single forward pass.
//!
//! Branch targets are paired at DECODE time — `block`/`if`/`else`
//! carry the position of their matching `end` — because pairing is
//! purely structural (no types are needed to match an `end` to its
//! opener). Validation then only type-checks; nothing rewrites code
//! after decode. `br`/`br_if`/`br_table` keep DEPTH immediates and
//! resolve against the interpreter's label stack at runtime, exactly
//! as the 1.0 semantics specify.
//!
//! Every post-1.0 opcode (sign-extension, saturating conversions,
//! bulk memory, reference types, threads, SIMD, tail calls) refuses
//! typed at decode — DIALECT.md §2 — so no variant exists for them
//! and none can execute.

use crate::types::ValType;

/// A block's result shape (the MVP blocktype: empty or one value — a
/// multi-result blocktype is multi-value, refused typed at decode).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockType {
    /// `[] -> []`
    Void,
    /// `[] -> [ty]`
    Value(ValType),
}

impl BlockType {
    /// The number of results the block leaves on the stack — the
    /// label arity for `br` to a block/if label (DIALECT.md §1.2).
    pub const fn result_count(self) -> u32 {
        match self {
            BlockType::Void => 0,
            BlockType::Value(_) => 1,
        }
    }

    /// The result type, for validation.
    pub const fn result(self) -> Option<ValType> {
        match self {
            BlockType::Void => None,
            BlockType::Value(ty) => Some(ty),
        }
    }
}

/// A memory access immediate: alignment exponent (log2 of the access
/// width in bytes) plus the static byte offset added to the effective
/// address. Validation enforces `align <= log2(natural width)`
/// (DIALECT.md §1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemArg {
    /// log2 of the access width; the 1.0 encoding's u32.
    pub align: u32,
    /// The static offset (u32 in the 1.0 encoding).
    pub offset: u32,
}

/// One decoded instruction. Positions (`end`, `else_`) are indices
/// into the function body's instruction vector, filled structurally
/// at decode.
#[derive(Debug, Clone, PartialEq)]
pub enum Instruction {
    // Control (DIALECT.md §1.2).
    /// `unreachable` — traps when reached.
    Unreachable,
    /// `nop`.
    Nop,
    /// `block bt` — `end` is the index of the matching `end`.
    Block {
        /// The block's result shape.
        ty: BlockType,
        /// The matching `end`'s index.
        end: u32,
    },
    /// `loop bt` — the label targets this instruction's successor.
    Loop {
        /// The loop's result shape (params are always empty in MVP).
        ty: BlockType,
    },
    /// `if bt` — `else_` is the `else`'s index (or the `end`'s, when
    /// the branch has no else); `end` is the matching `end`'s index.
    If {
        /// The branch's result shape.
        ty: BlockType,
        /// The `else`'s index, or the matching `end`'s if absent.
        else_: u32,
        /// The matching `end`'s index.
        end: u32,
    },
    /// `else` — `end` is the matching `end`'s index (jump target when
    /// the then-branch runs off its end).
    Else {
        /// The matching `end`'s index.
        end: u32,
    },
    /// `end`.
    End,
    /// `br depth`.
    Br(u32),
    /// `br_if depth`.
    BrIf(u32),
    /// `br_table targets default`.
    BrTable {
        /// The labeled targets, in order.
        targets: Box<[u32]>,
        /// The default target.
        default: u32,
    },
    /// `return`.
    Return,
    /// `call funcidx`.
    Call(u32),
    /// `call_indirect typeidx` (the reserved table byte is validated
    /// as zero at decode).
    CallIndirect(u32),
    // Parametric.
    /// `drop`.
    Drop,
    /// `select` (untyped — the 1.0 form).
    Select,
    // Variable.
    /// `local.get idx`.
    LocalGet(u32),
    /// `local.set idx`.
    LocalSet(u32),
    /// `local.tee idx`.
    LocalTee(u32),
    /// `global.get idx`.
    GlobalGet(u32),
    /// `global.set idx`.
    GlobalSet(u32),
    // Memory loads (DIALECT.md §1.2).
    /// `i32.load`.
    I32Load(MemArg),
    /// `i64.load`.
    I64Load(MemArg),
    /// `f32.load`.
    F32Load(MemArg),
    /// `f64.load`.
    F64Load(MemArg),
    /// `i32.load8_s`.
    I32Load8S(MemArg),
    /// `i32.load8_u`.
    I32Load8U(MemArg),
    /// `i32.load16_s`.
    I32Load16S(MemArg),
    /// `i32.load16_u`.
    I32Load16U(MemArg),
    /// `i64.load8_s`.
    I64Load8S(MemArg),
    /// `i64.load8_u`.
    I64Load8U(MemArg),
    /// `i64.load16_s`.
    I64Load16S(MemArg),
    /// `i64.load16_u`.
    I64Load16U(MemArg),
    /// `i64.load32_s`.
    I64Load32S(MemArg),
    /// `i64.load32_u`.
    I64Load32U(MemArg),
    /// `i32.store`.
    I32Store(MemArg),
    /// `i64.store`.
    I64Store(MemArg),
    /// `f32.store`.
    F32Store(MemArg),
    /// `f64.store`.
    F64Store(MemArg),
    /// `i32.store8`.
    I32Store8(MemArg),
    /// `i32.store16`.
    I32Store16(MemArg),
    /// `i64.store8`.
    I64Store8(MemArg),
    /// `i64.store16`.
    I64Store16(MemArg),
    /// `i64.store32`.
    I64Store32(MemArg),
    /// `memory.size`.
    MemorySize,
    /// `memory.grow`.
    MemoryGrow,
    // Constants.
    /// `i32.const`.
    I32Const(i32),
    /// `i64.const`.
    I64Const(i64),
    /// `f32.const` (exact IEEE bits preserved).
    F32Const(f32),
    /// `f64.const` (exact IEEE bits preserved).
    F64Const(f64),
    // i32 comparisons.
    /// `i32.eqz`.
    I32Eqz,
    /// `i32.eq`.
    I32Eq,
    /// `i32.ne`.
    I32Ne,
    /// `i32.lt_s`.
    I32LtS,
    /// `i32.lt_u`.
    I32LtU,
    /// `i32.gt_s`.
    I32GtS,
    /// `i32.gt_u`.
    I32GtU,
    /// `i32.le_s`.
    I32LeS,
    /// `i32.le_u`.
    I32LeU,
    /// `i32.ge_s`.
    I32GeS,
    /// `i32.ge_u`.
    I32GeU,
    // i32 arithmetic.
    /// `i32.clz`.
    I32Clz,
    /// `i32.ctz`.
    I32Ctz,
    /// `i32.popcnt`.
    I32Popcnt,
    /// `i32.add`.
    I32Add,
    /// `i32.sub`.
    I32Sub,
    /// `i32.mul`.
    I32Mul,
    /// `i32.div_s`.
    I32DivS,
    /// `i32.div_u`.
    I32DivU,
    /// `i32.rem_s`.
    I32RemS,
    /// `i32.rem_u`.
    I32RemU,
    /// `i32.and`.
    I32And,
    /// `i32.or`.
    I32Or,
    /// `i32.xor`.
    I32Xor,
    /// `i32.shl`.
    I32Shl,
    /// `i32.shr_s`.
    I32ShrS,
    /// `i32.shr_u`.
    I32ShrU,
    /// `i32.rotl`.
    I32Rotl,
    /// `i32.rotr`.
    I32Rotr,
    // i64 comparisons.
    /// `i64.eqz`.
    I64Eqz,
    /// `i64.eq`.
    I64Eq,
    /// `i64.ne`.
    I64Ne,
    /// `i64.lt_s`.
    I64LtS,
    /// `i64.lt_u`.
    I64LtU,
    /// `i64.gt_s`.
    I64GtS,
    /// `i64.gt_u`.
    I64GtU,
    /// `i64.le_s`.
    I64LeS,
    /// `i64.le_u`.
    I64LeU,
    /// `i64.ge_s`.
    I64GeS,
    /// `i64.ge_u`.
    I64GeU,
    // i64 arithmetic.
    /// `i64.clz`.
    I64Clz,
    /// `i64.ctz`.
    I64Ctz,
    /// `i64.popcnt`.
    I64Popcnt,
    /// `i64.add`.
    I64Add,
    /// `i64.sub`.
    I64Sub,
    /// `i64.mul`.
    I64Mul,
    /// `i64.div_s`.
    I64DivS,
    /// `i64.div_u`.
    I64DivU,
    /// `i64.rem_s`.
    I64RemS,
    /// `i64.rem_u`.
    I64RemU,
    /// `i64.and`.
    I64And,
    /// `i64.or`.
    I64Or,
    /// `i64.xor`.
    I64Xor,
    /// `i64.shl`.
    I64Shl,
    /// `i64.shr_s`.
    I64ShrS,
    /// `i64.shr_u`.
    I64ShrU,
    /// `i64.rotl`.
    I64Rotl,
    /// `i64.rotr`.
    I64Rotr,
    // f32 comparisons.
    /// `f32.eq`.
    F32Eq,
    /// `f32.ne`.
    F32Ne,
    /// `f32.lt`.
    F32Lt,
    /// `f32.gt`.
    F32Gt,
    /// `f32.le`.
    F32Le,
    /// `f32.ge`.
    F32Ge,
    // f32 arithmetic.
    /// `f32.abs`.
    F32Abs,
    /// `f32.neg`.
    F32Neg,
    /// `f32.ceil`.
    F32Ceil,
    /// `f32.floor`.
    F32Floor,
    /// `f32.trunc`.
    F32Trunc,
    /// `f32.nearest`.
    F32Nearest,
    /// `f32.sqrt`.
    F32Sqrt,
    /// `f32.add`.
    F32Add,
    /// `f32.sub`.
    F32Sub,
    /// `f32.mul`.
    F32Mul,
    /// `f32.div`.
    F32Div,
    /// `f32.min`.
    F32Min,
    /// `f32.max`.
    F32Max,
    /// `f32.copysign`.
    F32Copysign,
    // f64 comparisons.
    /// `f64.eq`.
    F64Eq,
    /// `f64.ne`.
    F64Ne,
    /// `f64.lt`.
    F64Lt,
    /// `f64.gt`.
    F64Gt,
    /// `f64.le`.
    F64Le,
    /// `f64.ge`.
    F64Ge,
    // f64 arithmetic.
    /// `f64.abs`.
    F64Abs,
    /// `f64.neg`.
    F64Neg,
    /// `f64.ceil`.
    F64Ceil,
    /// `f64.floor`.
    F64Floor,
    /// `f64.trunc`.
    F64Trunc,
    /// `f64.nearest`.
    F64Nearest,
    /// `f64.sqrt`.
    F64Sqrt,
    /// `f64.add`.
    F64Add,
    /// `f64.sub`.
    F64Sub,
    /// `f64.mul`.
    F64Mul,
    /// `f64.div`.
    F64Div,
    /// `f64.min`.
    F64Min,
    /// `f64.max`.
    F64Max,
    /// `f64.copysign`.
    F64Copysign,
    // Conversions (the fifteen MVP set).
    /// `i32.wrap_i64`.
    I32WrapI64,
    /// `i32.trunc_f32_s`.
    I32TruncF32S,
    /// `i32.trunc_f32_u`.
    I32TruncF32U,
    /// `i32.trunc_f64_s`.
    I32TruncF64S,
    /// `i32.trunc_f64_u`.
    I32TruncF64U,
    /// `i64.extend_i32_s`.
    I64ExtendI32S,
    /// `i64.extend_i32_u`.
    I64ExtendI32U,
    /// `i64.trunc_f32_s`.
    I64TruncF32S,
    /// `i64.trunc_f32_u`.
    I64TruncF32U,
    /// `i64.trunc_f64_s`.
    I64TruncF64S,
    /// `i64.trunc_f64_u`.
    I64TruncF64U,
    /// `f32.convert_i32_s`.
    F32ConvertI32S,
    /// `f32.convert_i32_u`.
    F32ConvertI32U,
    /// `f32.convert_i64_s`.
    F32ConvertI64S,
    /// `f32.convert_i64_u`.
    F32ConvertI64U,
    /// `f32.demote_f64`.
    F32DemoteF64,
    /// `f64.convert_i32_s`.
    F64ConvertI32S,
    /// `f64.convert_i32_u`.
    F64ConvertI32U,
    /// `f64.convert_i64_s`.
    F64ConvertI64S,
    /// `f64.convert_i64_u`.
    F64ConvertI64U,
    /// `f64.promote_f32`.
    F64PromoteF32,
    /// `i32.reinterpret_f32`.
    I32ReinterpretF32,
    /// `i64.reinterpret_f64`.
    I64ReinterpretF64,
    /// `f32.reinterpret_i32`.
    F32ReinterpretI32,
    /// `f64.reinterpret_i64`.
    F64ReinterpretI64,
}
