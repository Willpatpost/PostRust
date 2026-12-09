//! Binary decoding (DIALECT.md §1, §2, §5): the WebAssembly 1.0 binary
//! format reader — magic/version, the eleven known sections in order,
//! canonical LEB128 integers, well-formed-UTF-8 names, and the complete
//! admitted instruction set with decode-time structural branch linking.
//!
//! Decoding is the FIRST of the four DISTINCT failure stages: a
//! [`DecodeError`] is never a type error, a link error or a trap. Two
//! refusal families live here — MALFORMED binaries (the spec's
//! `assert_malformed` class: bad magic, non-canonical integers,
//! truncated sections, junk bytes) and UNSUPPORTED PROPOSALS (every
//! post-1.0 opcode, value type, block type or section the dialect
//! refuses — DIALECT.md §2, typed, never silent misbehavior).
//!
//! Structural `block`/`if`/`else`→`end` pairing happens in this
//! module's single forward pass (no types are needed to pair an `end`
//! with its opener), so validation only type-checks and nothing
//! rewrites code after decode. Constant EXPRESSIONS decode
//! permissively as ordinary instruction sequences here; their
//! constness and types are validation's refusal ("constant expression
//! required") — the stage separation the corpus pins.
//!
//! The reader enforces the 1.0 integer canon exactly: an over-long
//! LEB128 ("integer representation too long") and set unused bits
//! ("integer too large") both refuse typed — the adversarial surface
//! `binary.wast`/`binary-leb128.wast` exists to exercise. Vector
//! counts are never trusted for preallocation: every element consumes
//! container bytes, so reservations are bounded by the container's
//! remaining length and an over-long count refuses as a truncation
//! rather than exhausting memory.

use std::error::Error;
use std::fmt;

use crate::instr::{BlockType, Instruction, MemArg};
use crate::types::{
    FuncType, GlobalType, Limits, MemoryType, Mutability, TABLE_FUNCREF, TableType, ValType,
};

/// The module under decode — the binary structure of a WebAssembly 1.0
/// module, not yet type-checked (validation is the next stage). The
/// fields are public: the decoded structure is the host-facing read
/// surface (import resolution reads the two-level names; the
/// `validate` stage consumes it for typing, `ValidModule` wraps it).
#[derive(Debug)]
pub struct Module {
    /// The type section: function signatures, by type index.
    pub types: Vec<FuncType>,
    /// The import section, in declaration order.
    pub imports: Vec<Import>,
    /// Type indices of the module's own functions (the function
    /// section), in declaration order.
    pub func_types: Vec<u32>,
    /// The module's own tables (the table section). MVP admits at most
    /// one table across imports and own definitions — enforced at
    /// validation.
    pub tables: Vec<TableType>,
    /// The module's own memories (the memory section). MVP admits at
    /// most one memory across imports and own definitions — enforced
    /// at validation.
    pub memories: Vec<MemoryType>,
    /// The module's own globals: type plus initializer expression, in
    /// declaration order.
    pub globals: Vec<Global>,
    /// The export section, in declaration order (unique names enforced
    /// at validation).
    pub exports: Vec<Export>,
    /// The start function index, if any.
    pub start: Option<u32>,
    /// Element segments (the 1.0 active-only encoding): offset
    /// expression plus function indices.
    pub elems: Vec<ElemSegment>,
    /// Data segments (the 1.0 active-only encoding): offset expression
    /// plus bytes.
    pub datas: Vec<DataSegment>,
    /// The code section, one entry per own function, in declaration
    /// order (the function/code length equality is enforced here).
    pub code: Vec<FuncBody>,
}

/// One import entry: two-level name plus the imported kind's
/// descriptor.
#[derive(Debug)]
pub struct Import {
    /// The exporting module's name (well-formed UTF-8).
    pub module: String,
    /// The imported name within that module.
    pub name: String,
    /// What is imported.
    pub desc: ImportDesc,
}

/// The kind and descriptor of an import.
#[derive(Debug)]
pub enum ImportDesc {
    /// A function import, by type index.
    Func(u32),
    /// A table import, by table type.
    Table(TableType),
    /// A memory import, by memory type.
    Memory(MemoryType),
    /// A global import, by global type.
    Global(GlobalType),
}

/// A module's own global: its type and initializer expression.
#[derive(Debug)]
pub struct Global {
    /// The global's type and mutability.
    pub ty: GlobalType,
    /// The initializer expression (constness checked at validation).
    pub init: Vec<Instruction>,
}

/// One export entry.
#[derive(Debug)]
pub struct Export {
    /// The exported name (well-formed UTF-8; uniqueness at
    /// validation).
    pub name: String,
    /// What is exported.
    pub(crate) desc: ExportDesc,
}

/// The kind and index of an export.
#[derive(Debug)]
pub enum ExportDesc {
    /// A function export, by function index (imports first).
    Func(u32),
    /// A table export, by table index.
    Table(u32),
    /// A memory export, by memory index.
    Memory(u32),
    /// A global export, by global index.
    Global(u32),
}

/// An element segment (the active-only form): the table index (the
/// MVP dialect admits 0 — the single table), the `i32` offset
/// expression, and the function indices.
#[derive(Debug)]
pub struct ElemSegment {
    /// The target table index (0 in the admitted dialect; nonzero
    /// refuses at validation — the multi-table surface).
    pub table: u32,
    /// The `i32` offset expression.
    pub offset: Vec<Instruction>,
    /// The function indices placed at the offset.
    pub funcs: Vec<u32>,
}

/// A data segment (the active-only form): the memory index (the MVP
/// dialect admits 0 — the single memory), the `i32` offset
/// expression, and the bytes.
#[derive(Debug)]
pub struct DataSegment {
    /// The target memory index (0 in the admitted dialect; nonzero
    /// refuses at validation — the multi-memory surface).
    pub memory: u32,
    /// The `i32` offset expression.
    pub offset: Vec<Instruction>,
    /// The bytes placed at the offset.
    pub bytes: Vec<u8>,
}

/// One function body: local declarations (beyond the parameters) and
/// the structurally-linked instruction sequence.
#[derive(Debug)]
pub struct FuncBody {
    /// The locals, as (count, type) runs; the expanded count is
    /// checked against the format's u32 bound here ("too many
    /// locals").
    pub locals: Vec<(u32, ValType)>,
    /// The instruction sequence, terminated by the function's `end`.
    pub body: Vec<Instruction>,
}

/// A decode-stage refusal: MALFORMED binary or UNSUPPORTED PROPOSAL
/// (DIALECT.md §5). `Display` strings are calibrated to the official
/// corpus's expected texts so the fixture runner matches them as
/// substrings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// The 8-byte magic is not `\0asm`.
    MagicHeaderNotDetected,
    /// The 4-byte version is not `0x1`.
    UnknownBinaryVersion,
    /// A field read ran past the end of its container.
    UnexpectedEnd,
    /// A section's declared size exceeds the remaining input.
    LengthOutOfBounds,
    /// A section's declared size does not match its parsed content.
    SectionSizeMismatch,
    /// A non-custom section outside the 1..11 ascending order, or a
    /// duplicate id (the message is the house's; the 1.0 corpus pins
    /// this class only in its text-format twins).
    SectionOutOfOrder(u8),
    /// A section id above the 1.0 range.
    InvalidSectionId(u8),
    /// A u32/i32 LEB128 longer than five bytes (u64/i64: ten).
    IntegerRepresentationTooLong,
    /// A canonical LEB128 with set unused bits.
    IntegerTooLarge,
    /// A reserved zero byte (memory.size/grow, call_indirect's table)
    /// was nonzero — a single fixed byte, not a LEB, so even a
    /// multi-byte zero encoding refuses.
    ZeroFlagExpected,
    /// The function and code section lengths differ.
    FunctionCodeLengthMismatch,
    /// The local-count sum exceeded the format's u32 bound.
    TooManyLocals,
    /// A name is not well-formed UTF-8.
    InvalidUtf8Encoding,
    /// A mutability byte outside `0x00`/`0x01`.
    InvalidMutability(u8),
    /// A value-type byte outside the admitted four (with the byte, for
    /// the typed report).
    InvalidValueType(u8),
    /// An opcode byte (or prefix subopcode) outside the admitted set.
    UnknownOpcode(u8),
    /// A known post-1.0 proposal surface, refused typed with the
    /// proposal named (DIALECT.md §2).
    UnsupportedProposal(&'static str),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            DecodeError::MagicHeaderNotDetected => f.write_str("magic header not detected"),
            DecodeError::UnknownBinaryVersion => f.write_str("unknown binary version"),
            DecodeError::UnexpectedEnd => f.write_str("unexpected end of section or function"),
            DecodeError::LengthOutOfBounds => f.write_str("length out of bounds"),
            DecodeError::SectionSizeMismatch => f.write_str("section size mismatch"),
            DecodeError::SectionOutOfOrder(id) => {
                write!(f, "unexpected content after last section (id {id})")
            }
            DecodeError::InvalidSectionId(id) => write!(f, "invalid section id {id}"),
            DecodeError::IntegerRepresentationTooLong => {
                f.write_str("integer representation too long")
            }
            DecodeError::IntegerTooLarge => f.write_str("integer too large"),
            DecodeError::ZeroFlagExpected => f.write_str("zero flag expected"),
            DecodeError::FunctionCodeLengthMismatch => {
                f.write_str("function and code section have inconsistent lengths")
            }
            DecodeError::TooManyLocals => f.write_str("too many locals"),
            DecodeError::InvalidUtf8Encoding => f.write_str("invalid UTF-8 encoding"),
            DecodeError::InvalidMutability(byte) => write!(f, "invalid mutability {byte}"),
            DecodeError::InvalidValueType(byte) => write!(f, "invalid value type {byte}"),
            DecodeError::UnknownOpcode(byte) => write!(f, "unknown opcode {byte}"),
            DecodeError::UnsupportedProposal(name) => {
                write!(
                    f,
                    "unsupported proposal: {name} (refused by the MVP dialect)"
                )
            }
        }
    }
}

impl Error for DecodeError {}

/// The section ids of the 1.0 binary format.
const SEC_CUSTOM: u8 = 0;
const SEC_TYPE: u8 = 1;
const SEC_IMPORT: u8 = 2;
const SEC_FUNCTION: u8 = 3;
const SEC_TABLE: u8 = 4;
const SEC_MEMORY: u8 = 5;
const SEC_GLOBAL: u8 = 6;
const SEC_EXPORT: u8 = 7;
const SEC_START: u8 = 8;
const SEC_ELEMENT: u8 = 9;
const SEC_CODE: u8 = 10;
const SEC_DATA: u8 = 11;

impl Module {
    /// Decodes a WebAssembly 1.0 binary. Structural branch linking
    /// happens here (single forward pass); type checking is the next
    /// stage.
    pub fn decode(bytes: &[u8]) -> Result<Module, DecodeError> {
        let mut r = Reader::new(bytes);
        if r.read_bytes(4)? != b"\0asm" {
            return Err(DecodeError::MagicHeaderNotDetected);
        }
        if r.read_bytes(4)? != [0x01, 0x00, 0x00, 0x00] {
            return Err(DecodeError::UnknownBinaryVersion);
        }

        let mut module = Module {
            types: Vec::new(),
            imports: Vec::new(),
            func_types: Vec::new(),
            tables: Vec::new(),
            memories: Vec::new(),
            globals: Vec::new(),
            exports: Vec::new(),
            start: None,
            elems: Vec::new(),
            datas: Vec::new(),
            code: Vec::new(),
        };

        let mut last_section: Option<u8> = None;
        while !r.is_empty() {
            let id = r.read_u8()?;
            // The section size carries the reference's `len32` bound:
            // a size beyond the TOTAL buffer length is the length
            // refusal (the corpus's concatenated-module case).
            let size = r.read_u32()? as usize;
            if size > r.bytes.len() {
                return Err(DecodeError::LengthOutOfBounds);
            }
            let start = r.pos;
            if id == SEC_CUSTOM {
                // Custom sections are skipped everywhere; their names
                // must still be well-formed UTF-8 per the 1.0 spec
                // (the corpus's utf8-custom-section-id battery). The
                // payload skip targets the section's declared end: a
                // name that over-consumes it, or an end beyond the
                // buffer, is the truncation refusal.
                let _name = r.read_name()?;
                let end = start + size;
                if r.pos > end || end > r.bytes.len() {
                    return Err(DecodeError::UnexpectedEnd);
                }
                r.pos = end;
                continue;
            }
            if id == 12 {
                // The 2.0 data-count section, refused typed as the
                // bulk-memory surface it is (DIALECT.md §2).
                return Err(DecodeError::UnsupportedProposal("bulk-memory"));
            }
            if id > SEC_DATA {
                return Err(DecodeError::InvalidSectionId(id));
            }
            if last_section.is_some_and(|last| id <= last) {
                // The 1.0 section order is ascending and each id
                // appears at most once.
                return Err(DecodeError::SectionOutOfOrder(id));
            }
            last_section = Some(id);
            // Known sections parse their fields against the WHOLE
            // input: the corpus's LEB battery reads immediates that
            // cross their section's declared end and refuses them on
            // the integer canon, not on a truncation — the declared
            // end is checked after the fields parse (the reference's
            // `sized` post-check).
            let end = start + size;
            decode_known_section(id, &mut r, &mut module)?;
            if r.pos != end {
                return Err(DecodeError::SectionSizeMismatch);
            }
        }

        if module.func_types.len() != module.code.len() {
            return Err(DecodeError::FunctionCodeLengthMismatch);
        }
        Ok(module)
    }
}

/// Decodes one known section's fields against the whole-input
/// reader (the section-end discipline is the caller's — DIALECT.md
/// §1). Vector counts are bounded-reserved against the reader.
fn decode_known_section(
    id: u8,
    r: &mut Reader<'_>,
    module: &mut Module,
) -> Result<(), DecodeError> {
    match id {
        SEC_TYPE => decode_type_section(r, module)?,
        SEC_IMPORT => decode_import_section(r, module)?,
        SEC_FUNCTION => {
            let n = r.read_count()?;
            module.func_types = Vec::with_capacity(r.bounded(n));
            for _ in 0..n {
                module.func_types.push(r.read_u32()?);
            }
        }
        SEC_TABLE => {
            let n = r.read_count()?;
            module.tables = Vec::with_capacity(r.bounded(n));
            for _ in 0..n {
                module.tables.push(r.read_table_type()?);
            }
        }
        SEC_MEMORY => {
            let n = r.read_count()?;
            module.memories = Vec::with_capacity(r.bounded(n));
            for _ in 0..n {
                module.memories.push(r.read_memory_type()?);
            }
        }
        SEC_GLOBAL => {
            let n = r.read_count()?;
            module.globals = Vec::with_capacity(r.bounded(n));
            for _ in 0..n {
                let ty = r.read_global_type()?;
                let init = decode_expr(r)?;
                module.globals.push(Global { ty, init });
            }
        }
        SEC_EXPORT => {
            let n = r.read_count()?;
            module.exports = Vec::with_capacity(r.bounded(n));
            for _ in 0..n {
                let name = r.read_name()?;
                let kind = r.read_u8()?;
                let index = r.read_u32()?;
                let desc = match kind {
                    0x00 => ExportDesc::Func(index),
                    0x01 => ExportDesc::Table(index),
                    0x02 => ExportDesc::Memory(index),
                    0x03 => ExportDesc::Global(index),
                    _ => return Err(DecodeError::UnknownOpcode(kind)),
                };
                module.exports.push(Export { name, desc });
            }
        }
        SEC_START => module.start = Some(r.read_u32()?),
        SEC_ELEMENT => {
            let n = r.read_count()?;
            module.elems = Vec::with_capacity(r.bounded(n));
            for _ in 0..n {
                let table = r.read_u32()?;
                let offset = decode_expr(r)?;
                let m = r.read_count()?;
                let mut funcs = Vec::with_capacity(r.bounded(m));
                for _ in 0..m {
                    funcs.push(r.read_u32()?);
                }
                module.elems.push(ElemSegment {
                    table,
                    offset,
                    funcs,
                });
            }
        }
        SEC_CODE => {
            let n = r.read_count()?;
            module.code = Vec::with_capacity(r.bounded(n));
            for _ in 0..n {
                let body_size = r.read_count()?;
                let body_bytes = r.read_bytes(body_size)?;
                module.code.push(decode_func_body(body_bytes)?);
            }
        }
        SEC_DATA => {
            let n = r.read_count()?;
            module.datas = Vec::with_capacity(r.bounded(n));
            for _ in 0..n {
                let memory = r.read_u32()?;
                let offset = decode_expr(r)?;
                let m = r.read_count()?;
                let bytes = r.read_bytes(m)?;
                module.datas.push(DataSegment {
                    memory,
                    offset,
                    bytes: bytes.to_vec(),
                });
            }
        }
        _ => unreachable!("ids <= SEC_DATA and != SEC_CUSTOM are matched by the caller"),
    }
    Ok(())
}

fn decode_type_section(cr: &mut Reader<'_>, module: &mut Module) -> Result<(), DecodeError> {
    let n = cr.read_count()?;
    module.types = Vec::with_capacity(cr.bounded(n));
    for _ in 0..n {
        let form = cr.read_u8()?;
        if form != 0x60 {
            return Err(DecodeError::UnknownOpcode(form));
        }
        let params = cr.read_valtypes()?;
        let results = cr.read_valtypes()?;
        // A multi-result signature is the multi-value proposal's
        // surface; the corpus pins its refusal message at the
        // VALIDATION stage ("invalid result arity"), so the shape is
        // carried and validation refuses it there (DIALECT.md §2).
        module.types.push(FuncType { params, results });
    }
    Ok(())
}

fn decode_import_section(cr: &mut Reader<'_>, module: &mut Module) -> Result<(), DecodeError> {
    let n = cr.read_count()?;
    module.imports = Vec::with_capacity(cr.bounded(n));
    for _ in 0..n {
        let module_name = cr.read_name()?;
        let name = cr.read_name()?;
        let kind = cr.read_u8()?;
        let desc = match kind {
            0x00 => ImportDesc::Func(cr.read_u32()?),
            0x01 => ImportDesc::Table(cr.read_table_type()?),
            0x02 => ImportDesc::Memory(cr.read_memory_type()?),
            0x03 => ImportDesc::Global(cr.read_global_type()?),
            _ => return Err(DecodeError::UnknownOpcode(kind)),
        };
        module.imports.push(Import {
            module: module_name,
            name,
            desc,
        });
    }
    Ok(())
}

/// Decodes one function body: local runs then the structurally-linked
/// instruction sequence ending in the function's `end`.
fn decode_func_body(bytes: &[u8]) -> Result<FuncBody, DecodeError> {
    let mut r = Reader::new(bytes);
    let n = r.read_count()?;
    let mut locals = Vec::with_capacity(r.bounded(n));
    let mut total: u32 = 0;
    for _ in 0..n {
        let count = r.read_u32()?;
        let ty = r.read_valtype()?;
        // The 1.0 bound: the expanded local count is a u32; the
        // corpus's adversarial case (0xFFFFFFFF + 2) must refuse
        // here, never wrap.
        total = total.checked_add(count).ok_or(DecodeError::TooManyLocals)?;
        locals.push((count, ty));
    }
    let body = decode_expr(&mut r)?;
    if !r.is_empty() {
        return Err(DecodeError::SectionSizeMismatch);
    }
    Ok(FuncBody { locals, body })
}

/// One open control construct during the structural pairing pass.
enum Open {
    /// The function body's implicit outer block.
    Function,
    /// A `block` or `loop` (a loop never pairs an `else`).
    Block(usize),
    /// An `if` awaiting its `else`/`end`.
    If(usize),
    /// An `else` was seen for the `if` at the position.
    Else(usize),
}

/// Decodes an instruction sequence through its terminating `end`,
/// pairing `block`/`if`/`else` with their matches structurally. The
/// function body is one implicit outer block: the sequence's final
/// `end` closes it and must be the last decoded instruction.
fn decode_expr(r: &mut Reader<'_>) -> Result<Vec<Instruction>, DecodeError> {
    let mut body = Vec::new();
    let mut open: Vec<Open> = vec![Open::Function];
    loop {
        let opcode = r.read_u8()?;
        let instr = decode_instruction(r, opcode)?;
        match instr {
            Instruction::Block { .. } | Instruction::Loop { .. } => {
                open.push(Open::Block(body.len()));
                body.push(instr);
            }
            Instruction::If { .. } => {
                open.push(Open::If(body.len()));
                body.push(instr);
            }
            Instruction::Else { .. } => {
                // An `else` pairs with the innermost open `if`; an
                // `else` under a plain block or at function level is
                // malformed.
                let if_pos = match open.last() {
                    Some(Open::If(pos)) => *pos,
                    _ => return Err(DecodeError::UnexpectedEnd),
                };
                // The `else` replaces the `if` on the open stack: the
                // matching `end` pops the `else` and fills BOTH links,
                // so the `if` entry must not remain below it.
                open.pop();
                let else_pos = body.len() as u32;
                if let Instruction::If { else_, .. } = &mut body[if_pos] {
                    *else_ = else_pos;
                }
                body.push(instr);
                open.push(Open::Else(if_pos));
            }
            Instruction::End => {
                body.push(instr);
                let end_pos = body.len() - 1;
                match open.pop() {
                    Some(Open::Function) => {
                        // The function-level `end` terminates the
                        // expression; leftover bytes in the
                        // CONTAINING reader are the caller's check
                        // (a function body and a section both refuse
                        // leftovers — an init expression inside a
                        // section legitimately has more content
                        // after it).
                        return Ok(body);
                    }
                    Some(Open::Block(pos)) => {
                        if let Instruction::Block { end, .. } = &mut body[pos] {
                            *end = end_pos as u32;
                        }
                        // A loop's label is its body start (pos + 1),
                        // computed at runtime — nothing to fill.
                    }
                    Some(Open::If(pos)) => {
                        if let Instruction::If { else_, end, .. } = &mut body[pos] {
                            // No `else`: the false path runs to the
                            // `end` itself.
                            if *else_ == 0 {
                                *else_ = end_pos as u32;
                            }
                            *end = end_pos as u32;
                        }
                    }
                    Some(Open::Else(if_pos)) => {
                        // The `else` branch closed: both the `else`'s
                        // and the `if`'s links target this `end`.
                        if let Instruction::If { end, .. } = &mut body[if_pos] {
                            *end = end_pos as u32;
                        }
                        let else_pos = match &body[if_pos] {
                            Instruction::If { else_, .. } => *else_ as usize,
                            _ => unreachable!("paired with an Open::If"),
                        };
                        if let Instruction::Else { end } = &mut body[else_pos] {
                            *end = end_pos as u32;
                        }
                    }
                    None => return Err(DecodeError::UnexpectedEnd),
                }
            }
            _ => body.push(instr),
        }
    }
}

/// Decodes one instruction at `opcode`, reading its immediates.
fn decode_instruction(r: &mut Reader<'_>, opcode: u8) -> Result<Instruction, DecodeError> {
    Ok(match opcode {
        0x00 => Instruction::Unreachable,
        0x01 => Instruction::Nop,
        0x02 => Instruction::Block {
            ty: r.read_blocktype()?,
            end: 0, // filled by the structural pass
        },
        0x03 => Instruction::Loop {
            ty: r.read_blocktype()?,
        },
        0x04 => Instruction::If {
            ty: r.read_blocktype()?,
            else_: 0, // filled by the structural pass
            end: 0,   // filled by the structural pass
        },
        0x05 => Instruction::Else {
            end: 0, // filled by the structural pass
        },
        0x0B => Instruction::End,
        0x0C => Instruction::Br(r.read_u32()?),
        0x0D => Instruction::BrIf(r.read_u32()?),
        0x0E => {
            let n = r.read_count()?;
            let mut targets = Vec::with_capacity(r.bounded(n));
            for _ in 0..n {
                targets.push(r.read_u32()?);
            }
            let default = r.read_u32()?;
            Instruction::BrTable {
                targets: targets.into_boxed_slice(),
                default,
            }
        }
        0x0F => Instruction::Return,
        0x10 => Instruction::Call(r.read_u32()?),
        0x11 => {
            let type_index = r.read_u32()?;
            // The reserved table byte is a single fixed zero byte (not
            // a LEB): even a multi-byte zero encoding refuses.
            r.expect_zero_flag()?;
            Instruction::CallIndirect(type_index)
        }
        0x1A => Instruction::Drop,
        0x1B => Instruction::Select,
        0x20 => Instruction::LocalGet(r.read_u32()?),
        0x21 => Instruction::LocalSet(r.read_u32()?),
        0x22 => Instruction::LocalTee(r.read_u32()?),
        0x23 => Instruction::GlobalGet(r.read_u32()?),
        0x24 => Instruction::GlobalSet(r.read_u32()?),
        0x28 => Instruction::I32Load(r.read_memarg()?),
        0x29 => Instruction::I64Load(r.read_memarg()?),
        0x2A => Instruction::F32Load(r.read_memarg()?),
        0x2B => Instruction::F64Load(r.read_memarg()?),
        0x2C => Instruction::I32Load8S(r.read_memarg()?),
        0x2D => Instruction::I32Load8U(r.read_memarg()?),
        0x2E => Instruction::I32Load16S(r.read_memarg()?),
        0x2F => Instruction::I32Load16U(r.read_memarg()?),
        0x30 => Instruction::I64Load8S(r.read_memarg()?),
        0x31 => Instruction::I64Load8U(r.read_memarg()?),
        0x32 => Instruction::I64Load16S(r.read_memarg()?),
        0x33 => Instruction::I64Load16U(r.read_memarg()?),
        0x34 => Instruction::I64Load32S(r.read_memarg()?),
        0x35 => Instruction::I64Load32U(r.read_memarg()?),
        0x36 => Instruction::I32Store(r.read_memarg()?),
        0x37 => Instruction::I64Store(r.read_memarg()?),
        0x38 => Instruction::F32Store(r.read_memarg()?),
        0x39 => Instruction::F64Store(r.read_memarg()?),
        0x3A => Instruction::I32Store8(r.read_memarg()?),
        0x3B => Instruction::I32Store16(r.read_memarg()?),
        0x3C => Instruction::I64Store8(r.read_memarg()?),
        0x3D => Instruction::I64Store16(r.read_memarg()?),
        0x3E => Instruction::I64Store32(r.read_memarg()?),
        0x3F => {
            r.expect_zero_flag()?;
            Instruction::MemorySize
        }
        0x40 => {
            r.expect_zero_flag()?;
            Instruction::MemoryGrow
        }
        0x41 => Instruction::I32Const(r.read_i32()?),
        0x42 => Instruction::I64Const(r.read_i64()?),
        0x43 => Instruction::F32Const(f32::from_le_bytes(r.read_f32_bytes()?)),
        0x44 => Instruction::F64Const(f64::from_le_bytes(r.read_f64_bytes()?)),
        0x45 => Instruction::I32Eqz,
        0x46 => Instruction::I32Eq,
        0x47 => Instruction::I32Ne,
        0x48 => Instruction::I32LtS,
        0x49 => Instruction::I32LtU,
        0x4A => Instruction::I32GtS,
        0x4B => Instruction::I32GtU,
        0x4C => Instruction::I32LeS,
        0x4D => Instruction::I32LeU,
        0x4E => Instruction::I32GeS,
        0x4F => Instruction::I32GeU,
        0x50 => Instruction::I64Eqz,
        0x51 => Instruction::I64Eq,
        0x52 => Instruction::I64Ne,
        0x53 => Instruction::I64LtS,
        0x54 => Instruction::I64LtU,
        0x55 => Instruction::I64GtS,
        0x56 => Instruction::I64GtU,
        0x57 => Instruction::I64LeS,
        0x58 => Instruction::I64LeU,
        0x59 => Instruction::I64GeS,
        0x5A => Instruction::I64GeU,
        0x5B => Instruction::F32Eq,
        0x5C => Instruction::F32Ne,
        0x5D => Instruction::F32Lt,
        0x5E => Instruction::F32Gt,
        0x5F => Instruction::F32Le,
        0x60 => Instruction::F32Ge,
        0x61 => Instruction::F64Eq,
        0x62 => Instruction::F64Ne,
        0x63 => Instruction::F64Lt,
        0x64 => Instruction::F64Gt,
        0x65 => Instruction::F64Le,
        0x66 => Instruction::F64Ge,
        0x67 => Instruction::I32Clz,
        0x68 => Instruction::I32Ctz,
        0x69 => Instruction::I32Popcnt,
        0x6A => Instruction::I32Add,
        0x6B => Instruction::I32Sub,
        0x6C => Instruction::I32Mul,
        0x6D => Instruction::I32DivS,
        0x6E => Instruction::I32DivU,
        0x6F => Instruction::I32RemS,
        0x70 => Instruction::I32RemU,
        0x71 => Instruction::I32And,
        0x72 => Instruction::I32Or,
        0x73 => Instruction::I32Xor,
        0x74 => Instruction::I32Shl,
        0x75 => Instruction::I32ShrS,
        0x76 => Instruction::I32ShrU,
        0x77 => Instruction::I32Rotl,
        0x78 => Instruction::I32Rotr,
        0x79 => Instruction::I64Clz,
        0x7A => Instruction::I64Ctz,
        0x7B => Instruction::I64Popcnt,
        0x7C => Instruction::I64Add,
        0x7D => Instruction::I64Sub,
        0x7E => Instruction::I64Mul,
        0x7F => Instruction::I64DivS,
        0x80 => Instruction::I64DivU,
        0x81 => Instruction::I64RemS,
        0x82 => Instruction::I64RemU,
        0x83 => Instruction::I64And,
        0x84 => Instruction::I64Or,
        0x85 => Instruction::I64Xor,
        0x86 => Instruction::I64Shl,
        0x87 => Instruction::I64ShrS,
        0x88 => Instruction::I64ShrU,
        0x89 => Instruction::I64Rotl,
        0x8A => Instruction::I64Rotr,
        0x8B => Instruction::F32Abs,
        0x8C => Instruction::F32Neg,
        0x8D => Instruction::F32Ceil,
        0x8E => Instruction::F32Floor,
        0x8F => Instruction::F32Trunc,
        0x90 => Instruction::F32Nearest,
        0x91 => Instruction::F32Sqrt,
        0x92 => Instruction::F32Add,
        0x93 => Instruction::F32Sub,
        0x94 => Instruction::F32Mul,
        0x95 => Instruction::F32Div,
        0x96 => Instruction::F32Min,
        0x97 => Instruction::F32Max,
        0x98 => Instruction::F32Copysign,
        0x99 => Instruction::F64Abs,
        0x9A => Instruction::F64Neg,
        0x9B => Instruction::F64Ceil,
        0x9C => Instruction::F64Floor,
        0x9D => Instruction::F64Trunc,
        0x9E => Instruction::F64Nearest,
        0x9F => Instruction::F64Sqrt,
        0xA0 => Instruction::F64Add,
        0xA1 => Instruction::F64Sub,
        0xA2 => Instruction::F64Mul,
        0xA3 => Instruction::F64Div,
        0xA4 => Instruction::F64Min,
        0xA5 => Instruction::F64Max,
        0xA6 => Instruction::F64Copysign,
        0xA7 => Instruction::I32WrapI64,
        0xA8 => Instruction::I32TruncF32S,
        0xA9 => Instruction::I32TruncF32U,
        0xAA => Instruction::I32TruncF64S,
        0xAB => Instruction::I32TruncF64U,
        0xAC => Instruction::I64ExtendI32S,
        0xAD => Instruction::I64ExtendI32U,
        0xAE => Instruction::I64TruncF32S,
        0xAF => Instruction::I64TruncF32U,
        0xB0 => Instruction::I64TruncF64S,
        0xB1 => Instruction::I64TruncF64U,
        0xB2 => Instruction::F32ConvertI32S,
        0xB3 => Instruction::F32ConvertI32U,
        0xB4 => Instruction::F32ConvertI64S,
        0xB5 => Instruction::F32ConvertI64U,
        0xB6 => Instruction::F32DemoteF64,
        0xB7 => Instruction::F64ConvertI32S,
        0xB8 => Instruction::F64ConvertI32U,
        0xB9 => Instruction::F64ConvertI64S,
        0xBA => Instruction::F64ConvertI64U,
        0xBB => Instruction::F64PromoteF32,
        0xBC => Instruction::I32ReinterpretF32,
        0xBD => Instruction::I64ReinterpretF64,
        0xBE => Instruction::F32ReinterpretI32,
        0xBF => Instruction::F64ReinterpretI64,
        // 0xC0..0xC4: the sign-extension-operators proposal.
        0xC0..=0xC4 => {
            return Err(DecodeError::UnsupportedProposal("sign-extension-operators"));
        }
        // 0x12/0x13: the tail-call proposal (unassigned in 1.0;
        // refusing them typed names the proposal).
        0x12 | 0x13 => return Err(DecodeError::UnsupportedProposal("tail-call")),
        // 0xD0..0xD4: the reference-types proposal's ref ops.
        0xD0..=0xD4 => {
            return Err(DecodeError::UnsupportedProposal("reference-types"));
        }
        0xFC => {
            // The 0xFC prefix: subopcodes 0..7 are the
            // nontrapping-float-to-int proposal, 8..17 bulk-memory.
            let sub = r.read_u8()?;
            if sub <= 7 {
                return Err(DecodeError::UnsupportedProposal(
                    "nontrapping-float-to-int-conversions",
                ));
            }
            return Err(DecodeError::UnsupportedProposal("bulk-memory"));
        }
        0xFD => return Err(DecodeError::UnsupportedProposal("fixed-width SIMD")),
        0xFE => return Err(DecodeError::UnsupportedProposal("threads")),
        _ => return Err(DecodeError::UnknownOpcode(opcode)),
    })
}

/// A byte-cursor over one length-bounded container (the whole input,
/// a section, or a function body). Every read past the end is the
/// typed [`DecodeError::UnexpectedEnd`] refusal; LEB128 reads enforce
/// the 1.0 integer canon.
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, pos: 0 }
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let end = self.pos.checked_add(n).ok_or(DecodeError::UnexpectedEnd)?;
        if end > self.bytes.len() {
            return Err(DecodeError::UnexpectedEnd);
        }
        let out = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    fn read_u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_f32_bytes(&mut self) -> Result<[u8; 4], DecodeError> {
        let b = self.read_bytes(4)?;
        Ok([b[0], b[1], b[2], b[3]])
    }

    fn read_f64_bytes(&mut self) -> Result<[u8; 8], DecodeError> {
        let b = self.read_bytes(8)?;
        Ok([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
    }

    /// A vector count (the reference's `len32`: a u32 bounded by the
    /// TOTAL buffer length — a count beyond it is the length
    /// refusal; a count within it but past the remaining bytes
    /// truncates in the item reads). Never trusted for
    /// preallocation: see [`Reader::bounded`].
    fn read_count(&mut self) -> Result<usize, DecodeError> {
        let n = self.read_u32()? as usize;
        if n > self.bytes.len() {
            return Err(DecodeError::LengthOutOfBounds);
        }
        Ok(n)
    }

    /// A safe reservation hint for a decoded vector of `n` elements:
    /// every element consumes at least one container byte, so an
    /// honest count never exceeds the remaining length — a hostile
    /// one is bounded to it and refuses as a truncation during the
    /// element loop instead of exhausting memory up front.
    fn bounded(&self, n: usize) -> usize {
        n.min(self.remaining())
    }

    /// A canonical u32 LEB128: at most five bytes, the fifth's unused
    /// high bits clear.
    fn read_u32(&mut self) -> Result<u32, DecodeError> {
        let mut result: u64 = 0;
        let mut shift = 0u32;
        loop {
            let byte = self.read_u8()?;
            let low = u64::from(byte & 0x7F);
            if shift == 28 {
                // Fifth byte: contributes exactly bits 28..31; any
                // set bit above that is "integer too large".
                if low > 0x0F {
                    return Err(DecodeError::IntegerTooLarge);
                }
            }
            result |= low << shift;
            if byte & 0x80 == 0 {
                return Ok(result as u32);
            }
            shift += 7;
            if shift > 28 {
                return Err(DecodeError::IntegerRepresentationTooLong);
            }
        }
    }

    /// A canonical i32 LEB128 (sign-extended): at most five bytes, the
    /// fifth's unused bits must be the sign extension of bit 31.
    fn read_i32(&mut self) -> Result<i32, DecodeError> {
        let mut result: i64 = 0;
        let mut shift = 0u32;
        loop {
            let byte = self.read_u8()?;
            let low = i64::from(byte & 0x7F);
            if shift == 28 {
                // Fifth byte: bits 28..31 significant; bits 32.. must
                // sign-extend bit 31 (byte 0x00..=0x07 or
                // 0x78..=0x7F). A continuation bit here is an
                // over-long encoding — checked before the return so a
                // sixth byte can never be silently dropped.
                if byte & 0x80 != 0 {
                    return Err(DecodeError::IntegerRepresentationTooLong);
                }
                let sign_set = low & 0x08 != 0;
                let upper = byte & 0x70;
                if (sign_set && upper != 0x70) || (!sign_set && upper != 0x00) {
                    return Err(DecodeError::IntegerTooLarge);
                }
                result |= low << shift;
                result = (result << 32) >> 32;
                return Ok(result as i32);
            }
            result |= low << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                if shift < 32 && byte & 0x40 != 0 {
                    // A short negative: sign-extend the remaining
                    // bits.
                    result |= -1i64 << shift;
                }
                return Ok(result as i32);
            }
        }
    }

    /// A canonical i64 LEB128 (sign-extended): at most ten bytes, the
    /// tenth must be 0x00 or 0x7F.
    fn read_i64(&mut self) -> Result<i64, DecodeError> {
        let mut result: i128 = 0;
        let mut shift = 0u32;
        loop {
            let byte = self.read_u8()?;
            let low = i128::from(byte & 0x7F);
            if shift == 63 {
                // Tenth byte: bit 63 significant; bits 64.. must
                // sign-extend it (byte 0x00 or 0x7F). A continuation
                // bit here is an over-long encoding — checked before
                // the return so an eleventh byte can never be
                // silently dropped.
                if byte & 0x80 != 0 {
                    return Err(DecodeError::IntegerRepresentationTooLong);
                }
                let sign_set = low & 0x01 != 0;
                let upper = byte & 0x7E;
                if (sign_set && upper != 0x7E) || (!sign_set && upper != 0x00) {
                    return Err(DecodeError::IntegerTooLarge);
                }
                result |= low << shift;
                return Ok(result as i64);
            }
            result |= low << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                if shift < 64 && byte & 0x40 != 0 {
                    result |= -1i128 << shift;
                }
                return Ok(result as i64);
            }
        }
    }

    /// A well-formed-UTF-8 name (length-prefixed, the length bounded
    /// by the total buffer per the reference's `len32`).
    fn read_name(&mut self) -> Result<String, DecodeError> {
        let n = self.read_count()?;
        let bytes = self.read_bytes(n)?;
        match std::str::from_utf8(bytes) {
            Ok(s) => Ok(s.to_string()),
            Err(_) => Err(DecodeError::InvalidUtf8Encoding),
        }
    }

    fn read_valtype(&mut self) -> Result<ValType, DecodeError> {
        let byte = self.read_u8()?;
        match byte {
            0x7F => Ok(ValType::I32),
            0x7E => Ok(ValType::I64),
            0x7D => Ok(ValType::F32),
            0x7C => Ok(ValType::F64),
            0x7B => Err(DecodeError::UnsupportedProposal("fixed-width SIMD")),
            0x70 | 0x6F => Err(DecodeError::UnsupportedProposal("reference-types")),
            _ => Err(DecodeError::InvalidValueType(byte)),
        }
    }

    fn read_valtypes(&mut self) -> Result<Vec<ValType>, DecodeError> {
        let n = self.read_count()?;
        let mut out = Vec::with_capacity(self.bounded(n));
        for _ in 0..n {
            out.push(self.read_valtype()?);
        }
        Ok(out)
    }

    fn read_limits(&mut self) -> Result<Limits, DecodeError> {
        let flags = self.read_u8()?;
        let min = self.read_u32()?;
        let max = match flags {
            0x00 => None,
            0x01 => Some(self.read_u32()?),
            // The flags byte is exactly 0x00/0x01 in 1.0 (a house-
            // documented refusal: the 1.0 corpus pins no binary case
            // for it).
            _ => return Err(DecodeError::ZeroFlagExpected),
        };
        Ok(Limits { min, max })
    }

    fn read_table_type(&mut self) -> Result<TableType, DecodeError> {
        let elem = self.read_u8()?;
        if elem != 0x70 {
            // 0x6F is reference-types' externref; anything else is an
            // unknown element type.
            if elem == 0x6F {
                return Err(DecodeError::UnsupportedProposal("reference-types"));
            }
            return Err(DecodeError::InvalidValueType(elem));
        }
        Ok(TableType {
            element: TABLE_FUNCREF,
            limits: self.read_limits()?,
        })
    }

    fn read_memory_type(&mut self) -> Result<MemoryType, DecodeError> {
        Ok(MemoryType {
            limits: self.read_limits()?,
        })
    }

    fn read_global_type(&mut self) -> Result<GlobalType, DecodeError> {
        let ty = self.read_valtype()?;
        let mutability = match self.read_u8()? {
            0x00 => Mutability::Const,
            0x01 => Mutability::Var,
            other => return Err(DecodeError::InvalidMutability(other)),
        };
        Ok(GlobalType { ty, mutability })
    }

    /// A block type: `0x40` (void) or one value type. Any multi-byte
    /// LEB here can only be an s33 type index — the multi-value
    /// proposal's block type, refused typed.
    fn read_blocktype(&mut self) -> Result<BlockType, DecodeError> {
        let byte = self.read_u8()?;
        match byte {
            0x40 => Ok(BlockType::Void),
            0x7F => Ok(BlockType::Value(ValType::I32)),
            0x7E => Ok(BlockType::Value(ValType::I64)),
            0x7D => Ok(BlockType::Value(ValType::F32)),
            0x7C => Ok(BlockType::Value(ValType::F64)),
            0x7B => Err(DecodeError::UnsupportedProposal("fixed-width SIMD")),
            0x70 | 0x6F => Err(DecodeError::UnsupportedProposal("reference-types")),
            _ if byte & 0x80 != 0 => Err(DecodeError::UnsupportedProposal("multi-value")),
            _ => Err(DecodeError::InvalidValueType(byte)),
        }
    }

    /// A memarg: alignment exponent plus static offset. The exponent
    /// is a plain u32 here; the natural-alignment ceiling is
    /// validation's refusal ("alignment must not be larger than
    /// natural").
    fn read_memarg(&mut self) -> Result<MemArg, DecodeError> {
        let align = self.read_u32()?;
        let offset = self.read_u32()?;
        Ok(MemArg { align, offset })
    }

    /// A reserved single zero byte (memory.size/grow, call_indirect's
    /// table): exactly `0x00`, not a LEB — a multi-byte zero encoding
    /// refuses (the corpus's zero-flag battery).
    fn expect_zero_flag(&mut self) -> Result<(), DecodeError> {
        if self.read_u8()? == 0x00 {
            Ok(())
        } else {
            Err(DecodeError::ZeroFlagExpected)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::Bin;

    /// A type section payload: one `[] -> []` signature.
    fn type_void_void() -> Vec<u8> {
        Bin::type_section_payload(&[], &[])
    }

    /// A function + code section payload pair for `n` own functions
    /// of type 0 with empty bodies (`end` only).
    fn func_code(n: usize) -> (Vec<u8>, Vec<u8>) {
        let funcs = {
            let mut f = vec![n as u8];
            f.extend(std::iter::repeat_n(0x00, n));
            f
        };
        let code = {
            let mut c = vec![n as u8];
            for _ in 0..n {
                c.push(0x02); // body size: locals-count + end
                c.push(0x00); // no local runs
                c.push(0x0B); // end
            }
            c
        };
        (funcs, code)
    }

    /// DIALECT.md §1: the canonical minimal module (one type, one
    /// function, one empty body) decodes.
    #[test]
    fn minimal_module_decodes() {
        let mut b = Bin::new();
        let (funcs, code) = func_code(1);
        b.section(SEC_TYPE, &type_void_void());
        b.section(SEC_FUNCTION, &funcs);
        b.section(SEC_CODE, &code);
        let module = Module::decode(&b.finish()).expect("the minimal module decodes");
        assert_eq!(module.types.len(), 1);
        assert_eq!(module.func_types, vec![0]);
        assert_eq!(module.code.len(), 1);
        assert_eq!(module.code[0].body.last(), Some(&Instruction::End));
    }

    /// DIALECT.md §5: the two header refusals are distinct typed
    /// kinds with the corpus's exact texts.
    #[test]
    fn bad_magic_and_version_refuse_typed() {
        let err = Module::decode(b"\0wsm\x01\0\0\0").unwrap_err();
        assert_eq!(err, DecodeError::MagicHeaderNotDetected);
        assert!(err.to_string().contains("magic header not detected"));

        let err = Module::decode(b"\0asm\x02\0\0\0").unwrap_err();
        assert_eq!(err, DecodeError::UnknownBinaryVersion);
        assert!(err.to_string().contains("unknown binary version"));

        // Truncated headers are the truncation refusal, whose text
        // covers the corpus's "unexpected end".
        let err = Module::decode(b"\0asm").unwrap_err();
        assert_eq!(err, DecodeError::UnexpectedEnd);
        assert!(err.to_string().contains("unexpected end"));
    }

    /// DIALECT.md §2: every refused proposal surface refuses at
    /// decode with the proposal named, never silently.
    #[test]
    fn unsupported_proposals_refuse_typed_with_names() {
        fn code_with(opcode_bytes: &[u8]) -> Vec<u8> {
            let mut b = Bin::new();
            let (funcs, _) = func_code(1);
            b.section(SEC_TYPE, &type_void_void());
            b.section(SEC_FUNCTION, &funcs);
            let mut body = vec![0x00]; // no locals
            body.extend_from_slice(opcode_bytes);
            body.push(0x0B);
            let mut code = vec![0x01];
            code.push(body.len() as u8);
            code.extend_from_slice(&body);
            b.section(SEC_CODE, &code);
            b.finish()
        }
        let cases: &[(&[u8], &'static str)] = &[
            (&[0xC0], "sign-extension-operators"),
            (&[0xFC, 0x00], "nontrapping-float-to-int-conversions"),
            (&[0xFC, 0x08], "bulk-memory"),
            (&[0xD0], "reference-types"),
            (&[0x12], "tail-call"),
            (&[0xFD, 0x00], "fixed-width SIMD"),
            (&[0xFE, 0x00], "threads"),
        ];
        for (bytes, name) in cases {
            let err = Module::decode(&code_with(bytes))
                .err()
                .unwrap_or_else(|| panic!("opcode {bytes:?} must refuse"));
            assert_eq!(err, DecodeError::UnsupportedProposal(name), "{bytes:?}");
            assert!(err.to_string().contains(name));
        }
        // The data-count section (id 12) is bulk-memory's surface.
        let mut b = Bin::new();
        b.section(12, &[0x00]);
        assert_eq!(
            Module::decode(&b.finish()).unwrap_err(),
            DecodeError::UnsupportedProposal("bulk-memory")
        );
        // A value type / block type from refused proposals.
        let mut b = Bin::new();
        b.section(SEC_TYPE, &[0x01, 0x60, 0x01, 0x7B, 0x00]); // v128 param
        assert_eq!(
            Module::decode(&b.finish()).unwrap_err(),
            DecodeError::UnsupportedProposal("fixed-width SIMD")
        );
        // A multi-result signature carries to validation (the corpus
        // pins "invalid result arity" there, not a decode refusal).
        let mut b = Bin::new();
        b.section(SEC_TYPE, &[0x01, 0x60, 0x00, 0x02, 0x7F, 0x7F]);
        assert!(Module::decode(&b.finish()).is_ok());
    }

    /// DIALECT.md §1: the 1.0 integer canon — over-long and
    /// unused-bit LEB128s refuse with the corpus's exact texts.
    #[test]
    fn non_canonical_leb128_refuses_typed() {
        fn with_i32_const(leb: &[u8]) -> Vec<u8> {
            let mut b = Bin::new();
            let (funcs, _) = func_code(1);
            b.section(SEC_TYPE, &type_void_void());
            b.section(SEC_FUNCTION, &funcs);
            let mut body = vec![0x00, 0x41];
            body.extend_from_slice(leb);
            body.push(0x1A); // drop
            body.push(0x0B);
            let mut code = vec![0x01, body.len() as u8];
            code.extend_from_slice(&body);
            b.section(SEC_CODE, &code);
            b.finish()
        }
        // Six-byte u-class LEB for an i32 immediate.
        let err =
            Module::decode(&with_i32_const(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x00])).unwrap_err();
        assert_eq!(err, DecodeError::IntegerRepresentationTooLong);
        assert!(err.to_string().contains("integer representation too long"));
        // Fifth byte with set unused bits.
        let err = Module::decode(&with_i32_const(&[0x80, 0x80, 0x80, 0x80, 0x10])).unwrap_err();
        assert_eq!(err, DecodeError::IntegerTooLarge);
        assert!(err.to_string().contains("integer too large"));
        // The canonical boundary values decode: i32::MAX and -1 in
        // their canonical five-byte forms (the sign extension of the
        // final byte's unused bits must match bit 31 — 0x0F with the
        // sign bit set is the non-canonical shape that refuses).
        assert!(Module::decode(&with_i32_const(&[0xFF, 0xFF, 0xFF, 0xFF, 0x07])).is_ok());
        assert!(Module::decode(&with_i32_const(&[0xFF, 0xFF, 0xFF, 0xFF, 0x7F])).is_ok());
        assert_eq!(
            Module::decode(&with_i32_const(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F])).unwrap_err(),
            DecodeError::IntegerTooLarge
        );
    }

    /// DIALECT.md §5: section discipline — size, order, ids, and the
    /// function/code length equality all refuse typed.
    #[test]
    fn section_discipline_refuses_typed() {
        // A declared size past the input is the length refusal.
        let mut b = Bin::new();
        b.bytes.clear();
        b.bytes.extend_from_slice(b"\0asm\x01\0\0\0");
        b.bytes.push(SEC_TYPE);
        b.bytes.extend_from_slice(&[0x7F]); // size 127, no content
        let err = Module::decode(&b.finish()).unwrap_err();
        assert_eq!(err, DecodeError::LengthOutOfBounds);
        assert!(err.to_string().contains("length out of bounds"));

        // Leftover bytes inside a section.
        let mut b = Bin::new();
        b.section(SEC_TYPE, &[0x01, 0x60, 0x00, 0x00, 0x00]);
        let err = Module::decode(&b.finish()).unwrap_err();
        assert_eq!(err, DecodeError::SectionSizeMismatch);

        // An id above the 1.0 range.
        let mut b = Bin::new();
        b.section(0x24, &[0x00]);
        let err = Module::decode(&b.finish()).unwrap_err();
        assert_eq!(err, DecodeError::InvalidSectionId(0x24));
        assert!(err.to_string().contains("invalid section id"));

        // Out-of-order non-custom sections.
        let mut b = Bin::new();
        let (funcs, _) = func_code(1);
        b.section(SEC_FUNCTION, &funcs);
        b.section(SEC_TYPE, &type_void_void());
        let err = Module::decode(&b.finish()).unwrap_err();
        assert_eq!(err, DecodeError::SectionOutOfOrder(SEC_TYPE));

        // The function/code length equality.
        let mut b = Bin::new();
        let (funcs, _) = func_code(1);
        b.section(SEC_TYPE, &type_void_void());
        b.section(SEC_FUNCTION, &funcs);
        b.section(SEC_CODE, &[0x00]);
        let err = Module::decode(&b.finish()).unwrap_err();
        assert_eq!(err, DecodeError::FunctionCodeLengthMismatch);
        assert!(
            err.to_string()
                .contains("function and code section have inconsistent lengths")
        );
    }

    /// DIALECT.md §1: names are well-formed UTF-8; the corpus's
    /// 704-case UTF-8 battery's decode side.
    #[test]
    fn malformed_utf8_names_refuse_typed() {
        let mut b = Bin::new();
        // An import with a lone 0xC0 continuation byte in the module
        // name.
        b.section(
            SEC_IMPORT,
            &[0x01, 0x02, 0xC0, 0xAE, 0x01, b'a', 0x00, 0x00],
        );
        let err = Module::decode(&b.finish()).unwrap_err();
        assert_eq!(err, DecodeError::InvalidUtf8Encoding);
        assert!(err.to_string().contains("invalid UTF-8 encoding"));
    }

    /// DIALECT.md §1: reserved zero bytes are single fixed bytes (a
    /// multi-byte zero LEB refuses), and the local-count sum is a
    /// checked u32.
    #[test]
    fn reserved_bytes_and_local_counts_refuse_typed() {
        // memory.grow with the reserved byte 0x01.
        let mut b = Bin::new();
        let (funcs, _) = func_code(1);
        b.section(SEC_TYPE, &type_void_void());
        b.section(SEC_FUNCTION, &funcs);
        let body = [0x00, 0x41, 0x00, 0x40, 0x01, 0x1A, 0x0B];
        let mut code = vec![0x01, body.len() as u8];
        code.extend_from_slice(&body);
        b.section(SEC_CODE, &code);
        let err = Module::decode(&b.finish()).unwrap_err();
        assert_eq!(err, DecodeError::ZeroFlagExpected);
        assert!(err.to_string().contains("zero flag expected"));

        // The corpus's adversarial local count: 0xFFFFFFFF + 2 must
        // refuse, never wrap.
        let mut b = Bin::new();
        let (funcs, _) = func_code(1);
        b.section(SEC_TYPE, &type_void_void());
        b.section(SEC_FUNCTION, &funcs);
        let mut body = vec![0x02];
        body.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F, 0x7F]);
        body.extend_from_slice(&[0x02, 0x7E]);
        body.push(0x0B);
        let mut code = vec![0x01];
        code.push(body.len() as u8);
        code.extend_from_slice(&body);
        b.section(SEC_CODE, &code);
        let err = Module::decode(&b.finish()).unwrap_err();
        assert_eq!(err, DecodeError::TooManyLocals);
        assert!(err.to_string().contains("too many locals"));
    }

    /// DIALECT.md §1.2: structural linking pairs every opener with
    /// its `end`, `if` with its `else`, and the function `end` must
    /// be last.
    #[test]
    fn structural_linking_pairs_control_flow() {
        fn module_with(body: &[u8]) -> Vec<u8> {
            let mut b = Bin::new();
            let (funcs, _) = func_code(1);
            b.section(SEC_TYPE, &type_void_void());
            b.section(SEC_FUNCTION, &funcs);
            let mut full = vec![0x00];
            full.extend_from_slice(body);
            let mut code = vec![0x01];
            code.push(full.len() as u8);
            code.extend_from_slice(&full);
            b.section(SEC_CODE, &code);
            b.finish()
        }
        // block(i32) ... end end: the block's matching end is index 2
        // (block@0, i32.const@1, end@2, drop@3, the function end@4).
        let bytes = module_with(&[
            0x02, 0x7F, // block (result i32)
            0x41, 0x2A, // i32.const 42
            0x0B, // end (block)
            0x1A, // drop
            0x0B, // end (function)
        ]);
        let module = Module::decode(&bytes).expect("links");
        let body = &module.code[0].body;
        match &body[0] {
            Instruction::Block { ty, end } => {
                assert_eq!(*ty, BlockType::Value(ValType::I32));
                assert_eq!(*end, 2, "the block's matching end index");
            }
            other => panic!("expected a block, got {other:?}"),
        }
        assert_eq!(body[2], Instruction::End);

        // if/else/end: the if's else_ is the else's index, both link
        // to the shared end.
        let bytes = module_with(&[
            0x41, 0x01, // i32.const 1
            0x04, 0x40, // if (void)
            0x05, // else
            0x0B, // end
            0x0B, // end (function)
        ]);
        let module = Module::decode(&bytes).expect("links");
        let body = &module.code[0].body;
        match &body[1] {
            Instruction::If { ty, else_, end } => {
                assert_eq!(*ty, BlockType::Void);
                assert_eq!(*else_, 2, "the else's index");
                assert_eq!(*end, 3, "the matching end index");
            }
            other => panic!("expected an if, got {other:?}"),
        }
        match &body[2] {
            Instruction::Else { end } => assert_eq!(*end, 3),
            other => panic!("expected an else, got {other:?}"),
        }

        // An if with no else links else_ to the end itself.
        let bytes = module_with(&[
            0x41, 0x01, // i32.const 1
            0x04, 0x40, // if (void)
            0x0B, // end
            0x0B, // end (function)
        ]);
        let module = Module::decode(&bytes).expect("links");
        match &module.code[0].body[1] {
            Instruction::If { else_, end, .. } => {
                assert_eq!(*else_, 2);
                assert_eq!(*end, 2);
            }
            other => panic!("expected an if, got {other:?}"),
        }

        // An `else` without an open `if` is malformed.
        let bytes = module_with(&[0x05, 0x0B]);
        assert_eq!(
            Module::decode(&bytes).unwrap_err(),
            DecodeError::UnexpectedEnd
        );

        // A dangling extra `end` after the function's own leaves body
        // bytes past the expression — the body-size refusal (a lone
        // `end` is the minimal VALID empty function).
        let bytes = module_with(&[0x0B, 0x0B]);
        assert_eq!(
            Module::decode(&bytes).unwrap_err(),
            DecodeError::SectionSizeMismatch
        );
    }
}
