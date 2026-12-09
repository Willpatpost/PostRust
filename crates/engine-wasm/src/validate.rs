//! Validation (DIALECT.md §1, §5): the WebAssembly 1.0 type checker
//! — the module-level rules (signature arity, limits, index spaces,
//! uniqueness, the MVP single-table/single-memory laws, constant
//! expressions, the start signature) and the per-function instruction
//! check with the spec's value/control-stack algorithm, including
//! unreachable-code polymorphism.
//!
//! Validation is the SECOND of the four DISTINCT failure stages: a
//! [`ValidateError`] is never a decode refusal, a link error or a
//! trap. A validated module ([`ValidModule`]) is the only input
//! instantiation accepts.
//!
//! The instruction check implements the 1.0 validation algorithm
//! exactly: each control frame remembers its value-stack height, and
//! after `unreachable` (or an unconditional branch) the frame is
//! polymorphic — pops below the frame height yield the unknown type
//! instead of failing, which is what the corpus's
//! `unreached-valid`/`unreached-invalid` batteries exist to pin.

use std::error::Error;
use std::fmt;

use crate::decode::{Export, ExportDesc, Import, ImportDesc, Module};
use crate::instr::{BlockType, Instruction};
use crate::types::{FuncType, GlobalType, Limits, Mutability, ValType, WASM_MAX_PAGES};

/// A validation-stage refusal (DIALECT.md §5). `Display` strings are
/// calibrated to the official corpus's expected texts so the fixture
/// runner matches them as substrings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidateError {
    /// An operand or result type does not match the context.
    TypeMismatch,
    /// A `br`/`br_if`/`br_table` depth with no enclosing label.
    UnknownLabel,
    /// A local index beyond the function's locals.
    UnknownLocal,
    /// A global index beyond the module's import+own globals (or a
    /// constant expression reading a non-imported global).
    UnknownGlobal,
    /// A function index beyond the module's import+own functions
    /// (the corpus's message names the index).
    UnknownFunction(u32),
    /// A type index beyond the type section (or `call_indirect` on a
    /// missing type).
    UnknownType,
    /// A memory-referencing instruction or data segment with no
    /// memory in the module (the corpus's message names the index).
    UnknownMemory(u32),
    /// A `call_indirect` or element segment with no table in the
    /// module (the corpus's message names the index).
    UnknownTable(u32),
    /// A memarg alignment above the access's natural alignment.
    AlignmentTooLarge,
    /// Two exports sharing a name.
    DuplicateExportName,
    /// A constant expression containing a non-constant instruction
    /// (or reading a mutable global).
    ConstantExpressionRequired,
    /// More than one memory across imports and own definitions.
    MultipleMemories,
    /// More than one table across imports and own definitions.
    MultipleTables,
    /// A function signature (or block type) with more than one
    /// result — the multi-value proposal's surface, refused at this
    /// stage per the corpus's pinned message.
    InvalidResultArity,
    /// A memory limit above the 1.0 maximum (65536 pages).
    MemorySizeTooLarge,
    /// A limits pair with min > max.
    SizeMinimumGreaterThanMaximum,
    /// A start function whose type is not `[] -> []`.
    StartFunctionType,
    /// A `global.set` on an immutable global.
    GlobalImmutable,
    /// A known post-1.0 proposal surface that only validation can
    /// see (e.g. a multi-result signature), refused typed.
    UnsupportedProposal(&'static str),
}

impl fmt::Display for ValidateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            ValidateError::TypeMismatch => f.write_str("type mismatch"),
            ValidateError::UnknownLabel => f.write_str("unknown label"),
            ValidateError::UnknownLocal => f.write_str("unknown local"),
            ValidateError::UnknownGlobal => f.write_str("unknown global"),
            ValidateError::UnknownFunction(index) => write!(f, "unknown function {index}"),
            ValidateError::UnknownType => f.write_str("unknown type"),
            ValidateError::UnknownMemory(index) => write!(f, "unknown memory {index}"),
            ValidateError::UnknownTable(index) => write!(f, "unknown table {index}"),
            ValidateError::AlignmentTooLarge => {
                f.write_str("alignment must not be larger than natural")
            }
            ValidateError::DuplicateExportName => f.write_str("duplicate export name"),
            ValidateError::ConstantExpressionRequired => {
                f.write_str("constant expression required")
            }
            ValidateError::MultipleMemories => f.write_str("multiple memories"),
            ValidateError::MultipleTables => f.write_str("multiple tables"),
            ValidateError::InvalidResultArity => f.write_str("invalid result arity"),
            ValidateError::MemorySizeTooLarge => {
                f.write_str("memory size must be at most 65536 pages (4GiB)")
            }
            ValidateError::SizeMinimumGreaterThanMaximum => {
                f.write_str("size minimum must not be greater than maximum")
            }
            ValidateError::StartFunctionType => {
                f.write_str("start function must have type [] -> []")
            }
            ValidateError::GlobalImmutable => f.write_str("global is immutable"),
            ValidateError::UnsupportedProposal(name) => {
                write!(
                    f,
                    "unsupported proposal: {name} (refused by the MVP dialect)"
                )
            }
        }
    }
}

impl Error for ValidateError {}

/// A module that passed validation — the only shape instantiation
/// accepts. A cheap-clone shared handle (the decoded structure is
/// immutable from here on; instances and the caller share it).
#[derive(Debug, Clone)]
pub struct ValidModule {
    pub(crate) module: std::rc::Rc<Module>,
}

impl ValidModule {
    /// Wraps an already-validated module structure (validation's
    /// constructor).
    pub(crate) fn wrap(module: Module) -> ValidModule {
        ValidModule {
            module: std::rc::Rc::new(module),
        }
    }

    /// The validated module structure, read-only: instantiation's
    /// contract, and the host's source for import resolution (the
    /// two-level names and expected kinds).
    pub fn module(&self) -> &Module {
        &self.module
    }

    /// The import list, in declaration order (positional resolution
    /// order).
    pub fn imports(&self) -> &[Import] {
        &self.module.imports
    }

    /// The export list, in declaration order.
    pub fn exports(&self) -> &[Export] {
        &self.module.exports
    }
}

impl ValidModule {
    /// The decode+validate convenience: either failure stage refuses
    /// with its own typed kind (DIALECT.md §5).
    pub fn decode_and_validate(bytes: &[u8]) -> Result<ValidModule, ModuleError> {
        let module = Module::decode(bytes).map_err(ModuleError::Decode)?;
        module.validate().map_err(ModuleError::Validate)
    }
}

/// The decode-or-validate refusal: the stage is named, never
/// conflated (DIALECT.md §5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleError {
    /// The binary refused at decode.
    Decode(crate::decode::DecodeError),
    /// The structure refused at validation.
    Validate(ValidateError),
}

impl fmt::Display for ModuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModuleError::Decode(e) => write!(f, "{e}"),
            ModuleError::Validate(e) => write!(f, "{e}"),
        }
    }
}

impl Error for ModuleError {}

impl Module {
    /// Validates the decoded module: the module-level rules, then
    /// every function body. Consumes the module and returns the
    /// validated shape instantiation accepts.
    pub fn validate(self) -> Result<ValidModule, ValidateError> {
        validate_module(&self)?;
        Ok(ValidModule::wrap(self))
    }
}

/// The validation context: the module's index spaces with imports
/// first (the 1.0 index-space order).
struct Context<'a> {
    types: &'a [FuncType],
    /// Type indices of all functions (imports first, then own).
    funcs: Vec<u32>,
    tables: Vec<Limits>,
    memories: Vec<Limits>,
    globals: Vec<GlobalType>,
}

fn validate_module(module: &Module) -> Result<(), ValidateError> {
    // Signatures: a multi-result signature is multi-value's surface.
    for ty in &module.types {
        if ty.results.len() > 1 {
            return Err(ValidateError::InvalidResultArity);
        }
    }

    let mut funcs = Vec::with_capacity(module.imports.len() + module.func_types.len());
    let mut tables = Vec::new();
    let mut memories = Vec::new();
    let mut globals = Vec::new();
    for import in &module.imports {
        match &import.desc {
            ImportDesc::Func(type_index) => {
                let index = *type_index;
                check_type_index(module, index)?;
                funcs.push(index);
            }
            ImportDesc::Table(ty) => {
                check_table_limits(&ty.limits)?;
                tables.push(ty.limits);
            }
            ImportDesc::Memory(ty) => {
                check_memory_limits(&ty.limits)?;
                memories.push(ty.limits);
            }
            ImportDesc::Global(ty) => {
                globals.push(*ty);
            }
        }
    }
    let imported_globals = globals.len();

    for type_index in &module.func_types {
        let index = *type_index;
        check_type_index(module, index)?;
        funcs.push(index);
    }
    for ty in &module.tables {
        check_table_limits(&ty.limits)?;
        tables.push(ty.limits);
    }
    for ty in &module.memories {
        check_memory_limits(&ty.limits)?;
        memories.push(ty.limits);
    }
    // The MVP single-table/single-memory laws count imports and own
    // definitions together.
    if tables.len() > 1 {
        return Err(ValidateError::MultipleTables);
    }
    if memories.len() > 1 {
        return Err(ValidateError::MultipleMemories);
    }

    // Own globals: initializer constant expressions (DIALECT.md
    // §1.1).
    for global in &module.globals {
        check_const_expr(&globals, imported_globals, &global.init, global.ty.ty)?;
        globals.push(global.ty);
    }

    // Exports: unique names (sort + dedup — a hostile export count
    // must not become a quadratic CPU-exhaustion surface), in-range
    // indices.
    {
        let mut names: Vec<&str> = module.exports.iter().map(|e| e.name.as_str()).collect();
        names.sort_unstable();
        if names.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(ValidateError::DuplicateExportName);
        }
    }
    for export in module.exports.iter() {
        match &export.desc {
            ExportDesc::Func(index) => {
                check_index(funcs.len(), *index, ValidateError::UnknownFunction)?
            }
            ExportDesc::Table(index) => {
                check_index(tables.len(), *index, ValidateError::UnknownTable)?
            }
            ExportDesc::Memory(index) => {
                check_index(memories.len(), *index, ValidateError::UnknownMemory)?
            }
            ExportDesc::Global(index) => {
                check_index(globals.len(), *index, |_| ValidateError::UnknownGlobal)?
            }
        }
    }

    // The start function: present, in range, `[] -> []`.
    if let Some(start) = module.start {
        let index = start as usize;
        if index >= funcs.len() {
            return Err(ValidateError::UnknownFunction(start));
        }
        let ty = &module.types[funcs[index] as usize];
        if !ty.params.is_empty() || !ty.results.is_empty() {
            return Err(ValidateError::StartFunctionType);
        }
    }

    // Element segments: the table index (0 in the dialect — nonzero
    // is the multi-table surface), an i32 offset constant expression,
    // in-range function indices, and a table to receive them.
    for elem in &module.elems {
        if elem.table != 0 {
            return Err(ValidateError::UnknownTable(elem.table));
        }
        check_const_expr(&globals, imported_globals, &elem.offset, ValType::I32)?;
        if tables.is_empty() {
            return Err(ValidateError::UnknownTable(0));
        }
        for &func in &elem.funcs {
            check_index(funcs.len(), func, ValidateError::UnknownFunction)?;
        }
    }

    // Data segments: the memory index (0 in the dialect — nonzero is
    // the multi-memory surface), an i32 offset constant expression,
    // and a memory to receive them.
    for data in &module.datas {
        if data.memory != 0 {
            return Err(ValidateError::UnknownMemory(data.memory));
        }
        check_const_expr(&globals, imported_globals, &data.offset, ValType::I32)?;
        if memories.is_empty() {
            return Err(ValidateError::UnknownMemory(0));
        }
    }

    let context = Context {
        types: &module.types,
        funcs,
        tables,
        memories,
        globals,
    };

    // Function bodies: locals are params first, then the declared
    // runs, zero-initialized (DIALECT.md §3).
    for (func_index, body) in module.code.iter().enumerate() {
        let ty = &module.types[module.func_types[func_index] as usize];
        let locals = Locals::build(&ty.params, &body.locals);
        validate_function(&context, ty, &locals, &body.body)?;
    }
    Ok(())
}

fn check_type_index(module: &Module, index: u32) -> Result<(), ValidateError> {
    check_index(module.types.len(), index, |_| ValidateError::UnknownType)
}

fn check_index(
    len: usize,
    index: u32,
    error: impl FnOnce(u32) -> ValidateError,
) -> Result<(), ValidateError> {
    if (index as usize) < len {
        Ok(())
    } else {
        Err(error(index))
    }
}

fn check_table_limits(limits: &Limits) -> Result<(), ValidateError> {
    if limits.max.is_some_and(|max| limits.min > max) {
        return Err(ValidateError::SizeMinimumGreaterThanMaximum);
    }
    Ok(())
}

fn check_memory_limits(limits: &Limits) -> Result<(), ValidateError> {
    if limits.min > WASM_MAX_PAGES || limits.max.is_some_and(|max| max > WASM_MAX_PAGES) {
        return Err(ValidateError::MemorySizeTooLarge);
    }
    if limits.max.is_some_and(|max| limits.min > max) {
        return Err(ValidateError::SizeMinimumGreaterThanMaximum);
    }
    Ok(())
}

/// Checks a constant expression (DIALECT.md §1.1): exactly one
/// constant of the expected type or a `global.get` of an imported
/// immutable global of the expected type, then `end`.
///
/// `globals` is the global INDEX SPACE under construction (the
/// imported globals first — the caller's vector IS that prefix in
/// order), so a `global.get` resolves its type by DIRECT indexing:
/// O(1) per initializer, never a rescan of the interleaved import
/// list (a module with G initializers over I imports must not cost
/// O(G×I) on the validation security boundary — the same quadratic
/// class the export uniqueness check eliminated).
fn check_const_expr(
    globals: &[GlobalType],
    imported_globals: usize,
    expr: &[Instruction],
    expected: ValType,
) -> Result<(), ValidateError> {
    let Some((last, body)) = expr.split_last() else {
        return Err(ValidateError::TypeMismatch);
    };
    if *last != Instruction::End {
        return Err(ValidateError::TypeMismatch);
    }
    // The sequence's SHAPE carries the corpus's message classes: an
    // empty sequence or a run of constants leaves the wrong arity
    // ("type mismatch"); a non-constant instruction is the constness
    // refusal ("constant expression required").
    if body.is_empty() {
        return Err(ValidateError::TypeMismatch);
    }
    let all_const = body.iter().all(|instr| {
        matches!(
            instr,
            Instruction::I32Const(_)
                | Instruction::I64Const(_)
                | Instruction::F32Const(_)
                | Instruction::F64Const(_)
                | Instruction::GlobalGet(_)
        )
    });
    if !all_const {
        return Err(ValidateError::ConstantExpressionRequired);
    }
    let [instr] = body else {
        return Err(ValidateError::TypeMismatch);
    };
    match *instr {
        Instruction::I32Const(value) => {
            let _ = value;
            expect_type(ValType::I32, expected)
        }
        Instruction::I64Const(value) => {
            let _ = value;
            expect_type(ValType::I64, expected)
        }
        Instruction::F32Const(value) => {
            let _ = value;
            expect_type(ValType::F32, expected)
        }
        Instruction::F64Const(value) => {
            let _ = value;
            expect_type(ValType::F64, expected)
        }
        Instruction::GlobalGet(index) => {
            let global = index as usize;
            // The 1.0 rule: initializers see only imported globals
            // (initialization order); the caller's globals vector is
            // that prefix in index-space order (imports first), so
            // the type resolves by direct indexing.
            if global >= imported_globals {
                return Err(ValidateError::UnknownGlobal);
            }
            let ty = &globals[global];
            if ty.mutability != Mutability::Const {
                return Err(ValidateError::ConstantExpressionRequired);
            }
            expect_type(ty.ty, expected)
        }
        _ => Err(ValidateError::ConstantExpressionRequired),
    }
}

/// A constant of the wrong type is a type mismatch, not a constness
/// failure (the corpus pins the distinction).
fn expect_type(actual: ValType, expected: ValType) -> Result<(), ValidateError> {
    if actual == expected {
        Ok(())
    } else {
        Err(ValidateError::TypeMismatch)
    }
}

/// One control frame for the instruction check.
struct Frame {
    /// The label's branch types: a loop's start types (empty in MVP),
    /// a block/if's end types.
    label_types: Vec<ValType>,
    /// The frame's end types (the results checked at `end`).
    end_types: Vec<ValType>,
    /// The value-stack height at entry.
    height: usize,
    /// Whether the frame is in unreachable code (polymorphic).
    unreachable: bool,
    /// Whether this frame is an `if` (its false path needs an else
    /// when results are demanded).
    is_if: bool,
    /// Whether the frame's `else` was seen.
    saw_else: bool,
}

/// A function's locals as the RUN TABLE (params as runs of one,
/// then the declared runs): O(runs) memory — never O(locals) — so a
/// hostile declared count (bounded only by the format's u32 sum)
/// validates in bounded time and refuses typed at the STORE's
/// value-stack budget when invoked (DIALECT.md §4).
struct Locals {
    /// Cumulative start offset of each run (runs.len() + 1 entries,
    /// the last being the total).
    starts: Vec<u64>,
    /// Each run's type.
    types: Vec<ValType>,
}

impl Locals {
    /// Builds the table (the params first, then the declared runs).
    fn build(params: &[ValType], runs: &[(u32, ValType)]) -> Locals {
        let mut starts = Vec::with_capacity(params.len() + runs.len() + 1);
        let mut types = Vec::with_capacity(params.len() + runs.len());
        let mut offset: u64 = 0;
        for &ty in params {
            starts.push(offset);
            types.push(ty);
            offset += 1;
        }
        for &(count, ty) in runs {
            starts.push(offset);
            types.push(ty);
            offset += u64::from(count);
        }
        starts.push(offset);
        Locals { starts, types }
    }

    /// The type of local `index` (None beyond the locals).
    fn ty(&self, index: u32) -> Option<ValType> {
        let index = u64::from(index);
        let total = *self.starts.last().expect("the total sentinel");
        if index >= total {
            return None;
        }
        let run = self.starts.partition_point(|&start| start <= index) - 1;
        Some(self.types[run])
    }
}

/// The per-function instruction checker (the 1.0 validation
/// algorithm).
struct Checker<'a> {
    context: &'a Context<'a>,
    locals: &'a Locals,
    /// The value stack; `None` is the unknown type (unreachable-code
    /// polymorphism).
    values: Vec<Option<ValType>>,
    frames: Vec<Frame>,
    results: Vec<ValType>,
}

impl<'a> Checker<'a> {
    fn push(&mut self, ty: Option<ValType>) {
        self.values.push(ty);
    }

    fn pop_any(&mut self) -> Result<Option<ValType>, ValidateError> {
        let frame = self.frames.last().expect("a frame is always open");
        if self.values.len() == frame.height {
            if frame.unreachable {
                // Polymorphic: the unknown type without popping.
                return Ok(None);
            }
            return Err(ValidateError::TypeMismatch);
        }
        Ok(self.values.pop().expect("values above the frame height"))
    }

    fn pop_expect(&mut self, expected: ValType) -> Result<(), ValidateError> {
        let actual = self.pop_any()?;
        match actual {
            None => Ok(()),
            Some(ty) if ty == expected => Ok(()),
            Some(_) => Err(ValidateError::TypeMismatch),
        }
    }

    fn push_known(&mut self, ty: ValType) {
        self.values.push(Some(ty));
    }

    fn label_types(&self, depth: u32) -> Result<&[ValType], ValidateError> {
        let len = self.frames.len();
        let depth = depth as usize;
        if depth >= len {
            return Err(ValidateError::UnknownLabel);
        }
        Ok(&self.frames[len - 1 - depth].label_types)
    }

    /// After an unconditional control transfer the frame is
    /// polymorphic.
    fn set_unreachable(&mut self) {
        let frame = self.frames.last_mut().expect("a frame is always open");
        self.values.truncate(frame.height);
        frame.unreachable = true;
    }

    fn memory_op(&self) -> Result<(), ValidateError> {
        if self.context.memories.is_empty() {
            Err(ValidateError::UnknownMemory(0))
        } else {
            Ok(())
        }
    }

    fn check_align(&self, natural_log2: u32, align: u32) -> Result<(), ValidateError> {
        if align > natural_log2 {
            Err(ValidateError::AlignmentTooLarge)
        } else {
            Ok(())
        }
    }

    fn func_type(&self, index: u32) -> Result<&'a FuncType, ValidateError> {
        let index_usize = index as usize;
        if index_usize >= self.context.funcs.len() {
            return Err(ValidateError::UnknownFunction(index));
        }
        let type_index = self.context.funcs[index_usize] as usize;
        Ok(&self.context.types[type_index])
    }
}

fn validate_function(
    context: &Context<'_>,
    ty: &FuncType,
    locals: &Locals,
    body: &[Instruction],
) -> Result<(), ValidateError> {
    let mut checker = Checker {
        context,
        locals,
        values: Vec::new(),
        frames: vec![Frame {
            label_types: ty.results.clone(),
            end_types: ty.results.clone(),
            height: 0,
            unreachable: false,
            is_if: false,
            saw_else: false,
        }],
        results: ty.results.clone(),
    };

    for instr in body {
        match instr {
            Instruction::Unreachable => checker.set_unreachable(),
            Instruction::Nop => {}
            Instruction::Block { ty: bt, .. } => {
                let end_types = block_results(bt)?;
                checker.frames.push(Frame {
                    label_types: end_types.clone(),
                    end_types,
                    height: checker.values.len(),
                    unreachable: false,
                    is_if: false,
                    saw_else: false,
                });
            }
            Instruction::Loop { ty: bt } => {
                // A loop's label types are its START types — empty in
                // the MVP dialect (params are multi-value).
                let end_types = block_results(bt)?;
                checker.frames.push(Frame {
                    label_types: Vec::new(),
                    end_types,
                    height: checker.values.len(),
                    unreachable: false,
                    is_if: false,
                    saw_else: false,
                });
            }
            Instruction::If { ty: bt, .. } => {
                checker.pop_expect(ValType::I32)?;
                let end_types = block_results(bt)?;
                checker.frames.push(Frame {
                    label_types: end_types.clone(),
                    end_types,
                    height: checker.values.len(),
                    unreachable: false,
                    is_if: true,
                    saw_else: false,
                });
            }
            Instruction::Else { .. } => {
                // The then-branch must have produced the frame's end
                // types; the else-branch starts from the entry height.
                let end_types = checker
                    .frames
                    .last()
                    .expect("a frame is always open")
                    .end_types
                    .clone();
                for ty in end_types.iter().rev() {
                    checker.pop_expect(*ty)?;
                }
                let frame = checker.frames.last_mut().expect("a frame is always open");
                checker.values.truncate(frame.height);
                frame.unreachable = false;
                frame.saw_else = true;
            }
            Instruction::End => {
                // The frame's end types are checked with the frame
                // still current (its height governs the polymorphic
                // underflow rule), then the frame closes and its
                // results become the parent's stack top.
                let (end_types, is_if, saw_else) = {
                    let frame = checker.frames.last().expect("a frame is always open");
                    (frame.end_types.clone(), frame.is_if, frame.saw_else)
                };
                // A result-typed `if` without an else cannot produce
                // its result on the false path — the 1.0 rule (the
                // corpus's no-else-vs-num battery; at runtime the
                // false path would underflow the operand stack).
                if is_if && !saw_else && !end_types.is_empty() {
                    return Err(ValidateError::TypeMismatch);
                }
                for ty in end_types.iter().rev() {
                    checker.pop_expect(*ty)?;
                }
                let frame = checker.frames.pop().expect("a frame is always open");
                if checker.values.len() != frame.height {
                    return Err(ValidateError::TypeMismatch);
                }
                for ty in &frame.end_types {
                    checker.push_known(*ty);
                }
            }
            Instruction::Br(depth) => {
                let types = checker.label_types(*depth)?.to_vec();
                for ty in types.iter().rev() {
                    checker.pop_expect(*ty)?;
                }
                checker.set_unreachable();
            }
            Instruction::BrIf(depth) => {
                checker.pop_expect(ValType::I32)?;
                let types = checker.label_types(*depth)?.to_vec();
                for ty in types.iter().rev() {
                    checker.pop_expect(*ty)?;
                }
                for ty in &types {
                    checker.push_known(*ty);
                }
            }
            Instruction::BrTable { targets, default } => {
                checker.pop_expect(ValType::I32)?;
                let default_types = checker.label_types(*default)?.to_vec();
                for &depth in targets.iter() {
                    let types = checker.label_types(depth)?.to_vec();
                    if types.len() != default_types.len() {
                        return Err(ValidateError::TypeMismatch);
                    }
                    for ty in types.iter().rev() {
                        checker.pop_expect(*ty)?;
                    }
                    for ty in &types {
                        checker.push_known(*ty);
                    }
                }
                for ty in default_types.iter().rev() {
                    checker.pop_expect(*ty)?;
                }
                checker.set_unreachable();
            }
            Instruction::Return => {
                let results = checker.results.clone();
                for ty in results.iter().rev() {
                    checker.pop_expect(*ty)?;
                }
                checker.set_unreachable();
            }
            Instruction::Call(index) => {
                let ty = checker.func_type(*index)?;
                for ty in ty.params.iter().rev() {
                    checker.pop_expect(*ty)?;
                }
                for ty in &ty.results {
                    checker.push_known(*ty);
                }
            }
            Instruction::CallIndirect(type_index) => {
                if (*type_index as usize) >= context.types.len() {
                    return Err(ValidateError::UnknownType);
                }
                if context.tables.is_empty() {
                    return Err(ValidateError::UnknownTable(0));
                }
                checker.pop_expect(ValType::I32)?;
                let ty = &context.types[*type_index as usize];
                for ty in ty.params.iter().rev() {
                    checker.pop_expect(*ty)?;
                }
                for ty in &ty.results {
                    checker.push_known(*ty);
                }
            }
            Instruction::Drop => {
                checker.pop_any()?;
            }
            Instruction::Select => {
                checker.pop_expect(ValType::I32)?;
                let t2 = checker.pop_any()?;
                let t1 = checker.pop_any()?;
                // The 1.0 select is over the numeric types only, and
                // both operands must agree (an unknown operand from
                // unreachable code adopts the other's type).
                match (t1, t2) {
                    (None, None) => checker.push(None),
                    (None, Some(t)) | (Some(t), None) => checker.push(Some(t)),
                    (Some(a), Some(b)) if a == b => checker.push(Some(a)),
                    (Some(_), Some(_)) => return Err(ValidateError::TypeMismatch),
                }
            }
            Instruction::LocalGet(index) => {
                let ty = checker
                    .locals
                    .ty(*index)
                    .ok_or(ValidateError::UnknownLocal)?;
                checker.push_known(ty);
            }
            Instruction::LocalSet(index) => {
                let ty = checker
                    .locals
                    .ty(*index)
                    .ok_or(ValidateError::UnknownLocal)?;
                checker.pop_expect(ty)?;
            }
            Instruction::LocalTee(index) => {
                let ty = checker
                    .locals
                    .ty(*index)
                    .ok_or(ValidateError::UnknownLocal)?;
                checker.pop_expect(ty)?;
                checker.push_known(ty);
            }
            Instruction::GlobalGet(index) => {
                let ty = checker
                    .context
                    .globals
                    .get(*index as usize)
                    .ok_or(ValidateError::UnknownGlobal)?
                    .ty;
                checker.push_known(ty);
            }
            Instruction::GlobalSet(index) => {
                let global = checker
                    .context
                    .globals
                    .get(*index as usize)
                    .ok_or(ValidateError::UnknownGlobal)?;
                if global.mutability == Mutability::Const {
                    return Err(ValidateError::GlobalImmutable);
                }
                checker.pop_expect(global.ty)?;
            }
            Instruction::I32Load(m) => {
                checker.memory_op()?;
                checker.check_align(2, m.align)?;
                checker.pop_expect(ValType::I32)?;
                checker.push_known(ValType::I32);
            }
            Instruction::I64Load(m) | Instruction::F64Load(m) => {
                checker.memory_op()?;
                checker.check_align(3, m.align)?;
                checker.pop_expect(ValType::I32)?;
                checker.push_known(load_result(instr));
            }
            Instruction::F32Load(m) => {
                checker.memory_op()?;
                checker.check_align(2, m.align)?;
                checker.pop_expect(ValType::I32)?;
                checker.push_known(ValType::F32);
            }
            Instruction::I32Load8S(m) | Instruction::I32Load8U(m) => {
                checker.memory_op()?;
                checker.check_align(0, m.align)?;
                checker.pop_expect(ValType::I32)?;
                checker.push_known(ValType::I32);
            }
            Instruction::I32Load16S(m) | Instruction::I32Load16U(m) => {
                checker.memory_op()?;
                checker.check_align(1, m.align)?;
                checker.pop_expect(ValType::I32)?;
                checker.push_known(ValType::I32);
            }
            Instruction::I64Load8S(m) | Instruction::I64Load8U(m) => {
                checker.memory_op()?;
                checker.check_align(0, m.align)?;
                checker.pop_expect(ValType::I32)?;
                checker.push_known(ValType::I64);
            }
            Instruction::I64Load16S(m) | Instruction::I64Load16U(m) => {
                checker.memory_op()?;
                checker.check_align(1, m.align)?;
                checker.pop_expect(ValType::I32)?;
                checker.push_known(ValType::I64);
            }
            Instruction::I64Load32S(m) | Instruction::I64Load32U(m) => {
                checker.memory_op()?;
                checker.check_align(2, m.align)?;
                checker.pop_expect(ValType::I32)?;
                checker.push_known(ValType::I64);
            }
            Instruction::I32Store(m) | Instruction::F32Store(m) => {
                checker.memory_op()?;
                checker.check_align(2, m.align)?;
                checker.pop_expect(store_operand(instr))?;
                checker.pop_expect(ValType::I32)?;
            }
            Instruction::I64Store(m) | Instruction::F64Store(m) => {
                checker.memory_op()?;
                checker.check_align(3, m.align)?;
                checker.pop_expect(store_operand(instr))?;
                checker.pop_expect(ValType::I32)?;
            }
            Instruction::I32Store8(m) | Instruction::I64Store8(m) => {
                checker.memory_op()?;
                checker.check_align(0, m.align)?;
                checker.pop_expect(store_operand(instr))?;
                checker.pop_expect(ValType::I32)?;
            }
            Instruction::I32Store16(m) | Instruction::I64Store16(m) => {
                checker.memory_op()?;
                checker.check_align(1, m.align)?;
                checker.pop_expect(store_operand(instr))?;
                checker.pop_expect(ValType::I32)?;
            }
            Instruction::I64Store32(m) => {
                checker.memory_op()?;
                checker.check_align(2, m.align)?;
                checker.pop_expect(ValType::I64)?;
                checker.pop_expect(ValType::I32)?;
            }
            Instruction::MemorySize => {
                checker.memory_op()?;
                checker.push_known(ValType::I32);
            }
            Instruction::MemoryGrow => {
                checker.memory_op()?;
                checker.pop_expect(ValType::I32)?;
                checker.push_known(ValType::I32);
            }
            Instruction::I32Const(_) => checker.push_known(ValType::I32),
            Instruction::I64Const(_) => checker.push_known(ValType::I64),
            Instruction::F32Const(_) => checker.push_known(ValType::F32),
            Instruction::F64Const(_) => checker.push_known(ValType::F64),
            other => check_numeric(other, &mut checker)?,
        }
    }

    // The function frame must have closed exactly with its results on
    // the stack (the final `end` popped it; nothing else may remain).
    let expected: Vec<Option<ValType>> = checker.results.iter().map(|t| Some(*t)).collect();
    if checker.values != expected || !checker.frames.is_empty() {
        return Err(ValidateError::TypeMismatch);
    }
    Ok(())
}

/// The numeric instructions: pop/push per the 1.0 typing tables.
fn check_numeric(instr: &Instruction, c: &mut Checker<'_>) -> Result<(), ValidateError> {
    use Instruction::*;
    // (operands popped, in reverse order; result)
    let (pops, push): (&[ValType], Option<ValType>) = match instr {
        I32Eqz => (&[ValType::I32], Some(ValType::I32)),
        I32Eq | I32Ne | I32LtS | I32LtU | I32GtS | I32GtU | I32LeS | I32LeU | I32GeS | I32GeU => {
            (&[ValType::I32, ValType::I32], Some(ValType::I32))
        }
        I64Eqz => (&[ValType::I64], Some(ValType::I32)),
        I64Eq | I64Ne | I64LtS | I64LtU | I64GtS | I64GtU | I64LeS | I64LeU | I64GeS | I64GeU => {
            (&[ValType::I64, ValType::I64], Some(ValType::I32))
        }
        F32Eq | F32Ne | F32Lt | F32Gt | F32Le | F32Ge => {
            (&[ValType::F32, ValType::F32], Some(ValType::I32))
        }
        F64Eq | F64Ne | F64Lt | F64Gt | F64Le | F64Ge => {
            (&[ValType::F64, ValType::F64], Some(ValType::I32))
        }
        I32Clz | I32Ctz | I32Popcnt => (&[ValType::I32], Some(ValType::I32)),
        I32Add | I32Sub | I32Mul | I32DivS | I32DivU | I32RemS | I32RemU | I32And | I32Or
        | I32Xor | I32Shl | I32ShrS | I32ShrU | I32Rotl | I32Rotr => {
            (&[ValType::I32, ValType::I32], Some(ValType::I32))
        }
        I64Clz | I64Ctz | I64Popcnt => (&[ValType::I64], Some(ValType::I64)),
        I64Add | I64Sub | I64Mul | I64DivS | I64DivU | I64RemS | I64RemU | I64And | I64Or
        | I64Xor | I64Shl | I64ShrS | I64ShrU | I64Rotl | I64Rotr => {
            (&[ValType::I64, ValType::I64], Some(ValType::I64))
        }
        F32Abs | F32Neg | F32Ceil | F32Floor | F32Trunc | F32Nearest | F32Sqrt => {
            (&[ValType::F32], Some(ValType::F32))
        }
        F32Add | F32Sub | F32Mul | F32Div | F32Min | F32Max | F32Copysign => {
            (&[ValType::F32, ValType::F32], Some(ValType::F32))
        }
        F64Abs | F64Neg | F64Ceil | F64Floor | F64Trunc | F64Nearest | F64Sqrt => {
            (&[ValType::F64], Some(ValType::F64))
        }
        F64Add | F64Sub | F64Mul | F64Div | F64Min | F64Max | F64Copysign => {
            (&[ValType::F64, ValType::F64], Some(ValType::F64))
        }
        I32WrapI64 => (&[ValType::I64], Some(ValType::I32)),
        I32TruncF32S | I32TruncF32U | I32ReinterpretF32 => (&[ValType::F32], Some(ValType::I32)),
        I32TruncF64S | I32TruncF64U => (&[ValType::F64], Some(ValType::I32)),
        I64ExtendI32S | I64ExtendI32U => (&[ValType::I32], Some(ValType::I64)),
        I64TruncF32S | I64TruncF32U => (&[ValType::F32], Some(ValType::I64)),
        I64TruncF64S | I64TruncF64U | I64ReinterpretF64 => (&[ValType::F64], Some(ValType::I64)),
        F32ConvertI32S | F32ConvertI32U | F32ReinterpretI32 => {
            (&[ValType::I32], Some(ValType::F32))
        }
        F32ConvertI64S | F32ConvertI64U => (&[ValType::I64], Some(ValType::F32)),
        F32DemoteF64 => (&[ValType::F64], Some(ValType::F32)),
        F64ConvertI32S | F64ConvertI32U => (&[ValType::I32], Some(ValType::F64)),
        F64ConvertI64S | F64ConvertI64U | F64ReinterpretI64 => {
            (&[ValType::I64], Some(ValType::F64))
        }
        F64PromoteF32 => (&[ValType::F32], Some(ValType::F64)),
        _ => unreachable!("only numeric instructions route here"),
    };
    for ty in pops.iter().rev() {
        c.pop_expect(*ty)?;
    }
    if let Some(ty) = push {
        c.push_known(ty);
    }
    Ok(())
}

fn block_results(bt: &BlockType) -> Result<Vec<ValType>, ValidateError> {
    match bt.result() {
        None => Ok(Vec::new()),
        Some(ty) => Ok(vec![ty]),
    }
}

fn load_result(instr: &Instruction) -> ValType {
    match instr {
        Instruction::I64Load(_) => ValType::I64,
        Instruction::F64Load(_) => ValType::F64,
        _ => unreachable!("only i64/f64 loads route here"),
    }
}

fn store_operand(instr: &Instruction) -> ValType {
    match instr {
        Instruction::I32Store(_) | Instruction::I32Store8(_) | Instruction::I32Store16(_) => {
            ValType::I32
        }
        Instruction::I64Store(_) | Instruction::I64Store8(_) | Instruction::I64Store16(_) => {
            ValType::I64
        }
        Instruction::F32Store(_) => ValType::F32,
        Instruction::F64Store(_) => ValType::F64,
        _ => unreachable!("only stores route here"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::Bin;
    use crate::types::Val;

    /// Pushes a u32 LEB128 into a test payload.
    fn leb_push(out: &mut Vec<u8>, mut v: u32) {
        loop {
            let mut byte = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if v == 0 {
                return;
            }
        }
    }

    /// One void function with the given body, one type `[] -> []`,
    /// decoded and validated.
    fn validate_body(body: &[u8]) -> Result<ValidModule, ValidateError> {
        module_with(body, &[], &[]).validate()
    }

    /// A module with one function of the given param/result shape and
    /// body, decoded.
    fn module_with(body: &[u8], params: &[u8], results: &[u8]) -> Module {
        let mut b = Bin::new();
        let (funcs, code) = Bin::func_code(body);
        b.section(1, &Bin::type_section_payload(params, results));
        b.section(3, &funcs);
        b.section(10, &code);
        Module::decode(&b.finish()).expect("the module decodes")
    }

    /// DIALECT.md §2/§5: a multi-result signature is multi-value's
    /// surface and refuses at validation with the corpus's pinned
    /// message.
    #[test]
    fn multi_result_signature_refuses_as_multi_value() {
        let mut b = Bin::new();
        b.section(1, &[0x01, 0x60, 0x00, 0x02, 0x7F, 0x7F]);
        let module = Module::decode(&b.finish()).expect("decodes (the shape is validation's)");
        let err = module.validate().unwrap_err();
        assert_eq!(err, ValidateError::InvalidResultArity);
        assert!(err.to_string().contains("invalid result arity"));
    }

    /// DIALECT.md §1: the MVP single-table/single-memory laws count
    /// imports and own definitions together.
    #[test]
    fn multiple_memories_and_tables_refuse_typed() {
        // Two own memories.
        let mut b = Bin::new();
        b.section(5, &[0x02, 0x00, 0x01, 0x00, 0x01]);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::MultipleMemories);
        assert!(err.to_string().contains("multiple memories"));

        // Two own tables.
        let mut b = Bin::new();
        b.section(4, &[0x02, 0x70, 0x00, 0x01, 0x70, 0x00, 0x01]);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::MultipleTables);
        assert!(err.to_string().contains("multiple tables"));

        // An imported memory plus an own memory.
        let mut b = Bin::new();
        b.section(2, &[0x01, 0x01, b'm', 0x01, b'm', 0x02, 0x00, 0x01]);
        b.section(5, &[0x01, 0x00, 0x01]);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::MultipleMemories);
    }

    /// DIALECT.md §1: memory limits — the 65536-page ceiling and
    /// min <= max.
    #[test]
    fn memory_limits_refuse_typed() {
        let mut b = Bin::new();
        b.section(5, &[0x01, 0x00, 0x81, 0x80, 0x04]); // min 65537
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::MemorySizeTooLarge);
        assert!(
            err.to_string()
                .contains("memory size must be at most 65536 pages")
        );

        let mut b = Bin::new();
        b.section(5, &[0x01, 0x01, 0x02, 0x01]); // min 2 max 1
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::SizeMinimumGreaterThanMaximum);
        assert!(
            err.to_string()
                .contains("size minimum must not be greater than maximum")
        );

        // The legal boundary passes.
        let mut b = Bin::new();
        b.section(5, &[0x01, 0x01, 0x00, 0x80, 0x80, 0x04]); // 0..=65536
        assert!(
            Module::decode(&b.finish())
                .expect("decodes")
                .validate()
                .is_ok()
        );
    }

    /// DIALECT.md §5: exports — unique names, in-range indices.
    #[test]
    fn export_rules_refuse_typed() {
        let mut b = Bin::new();
        let (funcs, code) = Bin::func_code(&[0x0B]);
        b.section(1, &Bin::type_section_payload(&[], &[]));
        b.section(3, &funcs);
        // Two exports named "a" (the export section precedes code).
        b.section(7, &[0x02, 0x01, b'a', 0x00, 0x00, 0x01, b'a', 0x00, 0x00]);
        b.section(10, &code);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::DuplicateExportName);
        assert!(err.to_string().contains("duplicate export name"));

        // A function export index beyond the index space.
        let mut b = Bin::new();
        b.section(1, &Bin::type_section_payload(&[], &[]));
        b.section(7, &[0x01, 0x01, b'a', 0x00, 0x00]);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::UnknownFunction(0));
        assert!(err.to_string().contains("unknown function"));
    }

    /// DIALECT.md §5: the start function must be `[] -> []`.
    #[test]
    fn start_function_type_refuses_typed() {
        let mut b = Bin::new();
        let (funcs, code) = Bin::func_code(&[0x41, 0x2A, 0x0B]);
        b.section(1, &Bin::type_section_payload(&[], &[0x7F]));
        b.section(3, &funcs);
        b.section(8, &[0x00]); // start (the start section precedes code)
        b.section(10, &code);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::StartFunctionType);
        assert!(err.to_string().contains("start function"));
    }

    /// DIALECT.md §1.1: constant expressions — the constness, the
    /// type, and the imported-globals-only rule.
    #[test]
    fn constant_expression_rules_refuse_typed() {
        // A non-constant initializer: (global i32 (nop)) decodes
        // permissively and refuses here.
        let mut b = Bin::new();
        b.section(6, &[0x01, 0x7F, 0x00, 0x01, 0x0B]);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::ConstantExpressionRequired);
        assert!(err.to_string().contains("constant expression required"));

        // A constant of the wrong type.
        let mut b = Bin::new();
        b.section(6, &[0x01, 0x7F, 0x00, 0x42, 0x00, 0x0B]);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::TypeMismatch);
        assert!(err.to_string().contains("type mismatch"));

        // global.get of an own (non-imported) global.
        let mut b = Bin::new();
        b.section(
            6,
            &[
                0x02, 0x7F, 0x00, 0x41, 0x00, 0x0B, 0x7F, 0x00, 0x23, 0x00, 0x0B,
            ],
        );
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::UnknownGlobal);
        assert!(err.to_string().contains("unknown global"));
    }

    /// DIALECT.md §5: the per-function checks — operand types,
    /// indices, alignment, and the memory/table presence rules.
    #[test]
    fn function_checks_refuse_typed() {
        // A result type mismatch: (func (result i32) (i64.const 0)).
        let err = module_with(&[0x42, 0x00, 0x0B], &[], &[0x7F])
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::TypeMismatch);

        // An unknown local.
        let err = validate_body(&[0x20, 0x00, 0x1A, 0x0B]).unwrap_err();
        assert_eq!(err, ValidateError::UnknownLocal);
        assert!(err.to_string().contains("unknown local"));

        // An unknown label.
        let err = validate_body(&[0x0C, 0x01, 0x0B]).unwrap_err();
        assert_eq!(err, ValidateError::UnknownLabel);
        assert!(err.to_string().contains("unknown label"));

        // An unknown global.
        let err = validate_body(&[0x23, 0x00, 0x1A, 0x0B]).unwrap_err();
        assert_eq!(err, ValidateError::UnknownGlobal);

        // An unknown function (call 1: only function 0 exists, so 0
        // would be a valid self-call). The corpus's message names
        // the index.
        let err = validate_body(&[0x10, 0x01, 0x0B]).unwrap_err();
        assert_eq!(err, ValidateError::UnknownFunction(1));
        assert!(err.to_string().contains("unknown function 1"));

        // A load without a memory.
        let err = validate_body(&[0x41, 0x00, 0x28, 0x02, 0x00, 0x1A, 0x0B]).unwrap_err();
        assert_eq!(err, ValidateError::UnknownMemory(0));
        assert!(err.to_string().contains("unknown memory"));

        // call_indirect without a table.
        let err = validate_body(&[0x41, 0x00, 0x11, 0x00, 0x00, 0x0B]).unwrap_err();
        assert_eq!(err, ValidateError::UnknownTable(0));
        assert!(err.to_string().contains("unknown table"));

        // Alignment above natural: i32.load8_s align=1 (2 bytes).
        let mut b = Bin::new();
        let (funcs, code) = Bin::func_code(&[0x41, 0x00, 0x2C, 0x01, 0x00, 0x1A, 0x0B]);
        b.section(1, &Bin::type_section_payload(&[], &[]));
        b.section(3, &funcs);
        b.section(5, &[0x01, 0x00, 0x01]);
        b.section(10, &code);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::AlignmentTooLarge);
        assert!(
            err.to_string()
                .contains("alignment must not be larger than natural")
        );

        // global.set on an immutable global.
        let mut b = Bin::new();
        let (funcs, code) = Bin::func_code(&[0x41, 0x00, 0x24, 0x00, 0x0B]);
        b.section(1, &Bin::type_section_payload(&[], &[]));
        b.section(3, &funcs);
        b.section(6, &[0x01, 0x7F, 0x00, 0x41, 0x00, 0x0B]);
        b.section(10, &code);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::GlobalImmutable);
        assert!(err.to_string().contains("global is immutable"));

        // select with disagreeing operand types.
        let err = validate_body(&[
            0x41, 0x00, // i32 (the condition)
            0x42, 0x00, // i64
            0x41, 0x00, // i32
            0x1B, // select
            0x1A, 0x0B,
        ])
        .unwrap_err();
        assert_eq!(err, ValidateError::TypeMismatch);
    }

    /// RED (blocker 1): a result-typed `if` WITHOUT an else cannot
    /// produce its result on the false path — the 1.0 rule (the
    /// corpus's if.wast no-else-vs-num battery; the false path
    /// would underflow the operand stack at runtime).
    #[test]
    fn result_typed_if_without_else_refuses() {
        // (func (result i32) (i32.const 0) (if (result i32)
        //   (then (i32.const 1))))
        let body: &[u8] = &[
            0x41, 0x00, // i32.const 0 (the condition)
            0x04, 0x7F, // if (result i32)
            0x41, 0x01, // then: 1
            0x0B, // end (the if has NO else)
            0x0B, // end (function)
        ];
        let err = module_with(body, &[], &[0x7F]).validate().unwrap_err();
        assert_eq!(err, ValidateError::TypeMismatch);

        // With an else producing the result, it validates.
        let body: &[u8] = &[
            0x41, 0x00, // the condition
            0x04, 0x7F, // if (result i32)
            0x41, 0x01, // then: 1
            0x05, // else
            0x41, 0x02, // else: 2
            0x0B, 0x0B,
        ];
        assert!(module_with(body, &[], &[0x7F]).validate().is_ok());

        // A VOID if without an else stays valid (the false path
        // produces nothing — the void shape).
        let body: &[u8] = &[
            0x41, 0x00, 0x04, 0x40, 0x01, 0x0B, // if (void) nop end
            0x0B,
        ];
        assert!(module_with(body, &[], &[]).validate().is_ok());
    }

    /// (low 9) A large export section validates in bounded time —
    /// the uniqueness check is sort+dedup, not the quadratic pair
    /// scan (a hostile export count must not become a CPU-
    /// exhaustion surface).
    #[test]
    fn large_export_section_uniqueness_is_bounded() {
        let mut b = crate::testkit::Bin::new();
        let (funcs, code) = crate::testkit::Bin::func_code(&[0x0B]);
        b.section(1, &crate::testkit::Bin::type_section_payload(&[], &[]));
        b.section(3, &funcs);
        // 4000 uniquely-named exports of the same function.
        let mut payload = vec![0xA0, 0x1F]; // 4000 as LEB (4000 = 0x20 | 31<<7)
        for i in 0..4000u32 {
            let name = format!("f{i}");
            payload.push(name.len() as u8);
            payload.extend_from_slice(name.as_bytes());
            payload.push(0x00);
            payload.push(0x00);
        }
        b.section(7, &payload);
        b.section(10, &code);
        let module = Module::decode(&b.finish()).expect("decodes");
        module.validate().expect("4000 unique exports validate");

        // A duplicate still refuses.
        let mut payload = vec![0x02];
        for name in ["a", "a"] {
            payload.push(1);
            payload.push(name.as_bytes()[0]);
            payload.push(0x00);
            payload.push(0x00);
        }
        let mut b = crate::testkit::Bin::new();
        b.section(1, &crate::testkit::Bin::type_section_payload(&[], &[]));
        b.section(3, &funcs);
        b.section(7, &payload);
        b.section(10, &code);
        let err = Module::decode(&b.finish())
            .expect("decodes")
            .validate()
            .unwrap_err();
        assert_eq!(err, ValidateError::DuplicateExportName);
    }

    /// (the re-review's medium) Many initializers over many
    /// imports — the count-based regression witness for the
    /// constant-expression global lookup: 1,000 interleaved imports
    /// (500 functions, 500 globals — the global index space is NOT
    /// the import-list order, the blocker-3 class), 500 own globals
    /// each initialized by `global.get` of a DISTINCT imported
    /// global, and the exported samples verified by exact VALUE
    /// through a real instantiation (a wrong index mapping produces
    /// wrong values; a rescan-shaped regression reappears as the
    /// same).
    #[test]
    fn many_global_get_initializers_over_many_imports_resolve_exactly() {
        const GLOBALS: usize = 500;
        let mut b = Bin::new();
        // type 0: [] -> [] (the interleaved function imports).
        b.section(1, &Bin::type_section_payload(&[], &[]));
        // 1,000 imports: even = function "m"."f<i>", odd = global
        // "m"."g<i>" (i32, const) — the global index space is the
        // odd positions' order, not the import-list order.
        let mut imports = vec![];
        leb_push(&mut imports, (2 * GLOBALS) as u32);
        for i in 0..GLOBALS {
            // import "m"."f{i}": func of type 0.
            imports.push(0x01);
            imports.push(b'm');
            let name = format!("f{i}");
            leb_push(&mut imports, name.len() as u32);
            imports.extend_from_slice(name.as_bytes());
            imports.push(0x00); // func
            imports.push(0x00); // of type index 0
            // import "m"."g{i}": global i32 const.
            imports.push(0x01);
            imports.push(b'm');
            let name = format!("g{i}");
            leb_push(&mut imports, name.len() as u32);
            imports.extend_from_slice(name.as_bytes());
            imports.push(0x03); // global
            imports.push(0x7F); // i32
            imports.push(0x00); // const
        }
        b.section(2, &imports);
        // 500 own globals: own global j initialized by global.get of
        // imported global j (index j in the global index space).
        let mut globals_payload = vec![];
        leb_push(&mut globals_payload, GLOBALS as u32);
        for j in 0..GLOBALS {
            globals_payload.push(0x7F); // i32
            globals_payload.push(0x00); // const
            globals_payload.push(0x23); // global.get
            leb_push(&mut globals_payload, j as u32);
            globals_payload.push(0x0B); // end
        }
        b.section(6, &globals_payload);
        // Export samples: the first, middle, and last OWN globals —
        // the global index space is 500 imported then 500 own, so
        // own global j carries index 500+j (exporting j itself would
        // sample the IMPORTED globals and verify nothing about the
        // initializers).
        let mut exports = vec![0x03];
        for (name, j) in [("e0", 0usize), ("e250", 250), ("e499", 499)] {
            leb_push(&mut exports, name.len() as u32);
            exports.extend_from_slice(name.as_bytes());
            exports.push(0x03); // global
            leb_push(&mut exports, (GLOBALS + j) as u32);
        }
        b.section(7, &exports);
        let module = ValidModule::decode_and_validate(&b.finish())
            .expect("1,000 imports x 500 initializers validates");

        // Instantiate with DISTINCT imported-global values (1000+i)
        // and the function imports resolved positionally; the
        // exported samples must carry exactly the corresponding
        // imported values.
        let mut store = crate::store::Store::new(crate::store::StoreLimits::default());
        let void = FuncType {
            params: vec![],
            results: vec![],
        };
        let mut import_values: Vec<crate::store::Extern> = Vec::new();
        for i in 0..GLOBALS {
            import_values
                .push(store.new_host_func(void.clone(), std::rc::Rc::new(|_a| Ok(vec![]))));
            import_values.push(crate::store::Extern::Global(store.define_global(
                crate::types::GlobalType {
                    ty: ValType::I32,
                    mutability: Mutability::Const,
                },
                Val::I32(1000 + i as i32),
            )));
        }
        let instance =
            crate::Instance::new(&mut store, &module, &import_values).expect("instantiates");
        for (name, j) in [("e0", 0usize), ("e250", 250), ("e499", 499)] {
            let Some(crate::store::Extern::Global(global)) = instance.export(&store, name) else {
                panic!("the export {name}");
            };
            assert_eq!(
                store.global_get(global),
                Val::I32(1000 + j as i32),
                "own global {j} (index {}) reads imported global {j} exactly",
                GLOBALS + j
            );
        }
    }

    /// RED (blocker 3): a constant expression's `global.get` maps
    /// its GLOBAL-INDEX-SPACE index to the nth GLOBAL import — a
    /// function import preceding the global must not shift the
    /// lookup (the import list is interleaved kinds; the global
    /// index space counts globals only).
    #[test]
    fn const_expr_global_get_maps_the_global_index_space() {
        // import 0: a func; import 1: a global (i32, const 42-ish);
        // a module global initialized by global.get 0 (the GLOBAL
        // import, index 0 in the global index space).
        let mut b = crate::testkit::Bin::new();
        // types: 0 = [] -> [] (the imported func), 1 = [] -> [i32]
        // (the own function).
        b.section(1, &[0x02, 0x60, 0x00, 0x00, 0x60, 0x00, 0x01, 0x7F]);
        // import "m"."f" func 0, then "m"."g" global i32 const.
        b.section(
            2,
            &[
                0x02, 0x01, b'm', 0x01, b'f', 0x00, 0x00, 0x01, b'm', 0x01, b'g', 0x03, 0x7F, 0x00,
            ],
        );
        // own function of type 1 ([] -> [i32]: the body returns the
        // global's value), exported "f".
        let mut code = vec![0x01];
        let body = [0x00, 0x23, 0x00, 0x0B]; // no locals; global.get 0; end
        code.push(body.len() as u8);
        code.extend_from_slice(&body);
        b.section(3, &[0x01, 0x01]);
        // global 0 (own): i32, initialized by global.get 0 (the
        // imported global).
        b.section(6, &[0x01, 0x7F, 0x00, 0x23, 0x00, 0x0B]);
        b.section(7, &[0x02, 0x01, b'f', 0x00, 0x01, 0x01, b'g', 0x03, 0x01]);
        b.section(10, &code);
        let bytes = b.finish();
        let module = Module::decode(&bytes).expect("decodes");
        module
            .validate()
            .expect("the global.get 0 initializer reads the imported global");
    }

    /// RED (blocker 2): a hostile local count (near u32::MAX) must
    /// refuse typed at the resource boundary — never expand into
    /// memory during validation (DIALECT.md §4: the value-stack
    /// budget is the dial; validation is store-independent and must
    /// stay O(runs), not O(locals)).
    #[test]
    fn hostile_local_count_never_expands_or_ooms() {
        // A function declaring 0xFFFFFFF0 i32 locals: decode accepts
        // (the u32 sum bound), validation must accept in bounded
        // time and memory (the INDEX check is over the run table),
        // and only the store's value-stack budget refuses — typed,
        // at invocation.
        let mut b = crate::testkit::Bin::new();
        let (funcs, _) = crate::testkit::Bin::func_code(&[0x0B]);
        b.section(1, &crate::testkit::Bin::type_section_payload(&[], &[]));
        b.section(3, &funcs);
        b.section(7, &[0x01, 0x01, b'f', 0x00, 0x00]);
        let mut code = vec![0x01];
        let body = [
            0x01, 0xF0, 0xFF, 0xFF, 0xFF, 0x0F, 0x7F, // 1 run: 0xFFFFFFF0 i32
            0x0B,
        ];
        code.push(body.len() as u8);
        code.extend_from_slice(&body);
        b.section(10, &code);
        let bytes = b.finish();
        let module = Module::decode(&bytes).expect("decodes (the sum fits u32)");
        let valid = module
            .validate()
            .expect("validation is O(runs): the hostile count passes the type check");
        // The invocation refuses typed at the value-stack budget —
        // never an OOM, never a panic.
        let mut store = crate::store::Store::new(crate::store::StoreLimits::default());
        let instance = crate::Instance::new(&mut store, &valid, &[]).expect("instantiates");
        let err = instance.invoke(&mut store, "f", &[]).unwrap_err();
        assert!(
            matches!(
                err,
                crate::exec::Trap::Exhaustion(crate::store::ExhaustionKind::ValueStack)
            ),
            "the typed exhaustion, got {err}"
        );
        assert!(err.to_string().contains("call stack exhausted"));
    }

    /// DIALECT.md §5: unreachable-code polymorphism — after
    /// `unreachable` the frame's pops yield the unknown type (the
    /// corpus's unreached-valid battery), but a genuinely
    /// inconsistent stack still refuses (unreached-invalid).
    #[test]
    fn unreachable_polymorphism_is_spec_exact() {
        // Valid: unreachable, then a polymorphic drop and end.
        assert!(validate_body(&[0x00, 0x1A, 0x0B]).is_ok());
        // Valid: unreachable makes the missing operand polymorphic.
        assert!(validate_body(&[0x00, 0x1A, 0x1A, 0x0B]).is_ok());
        // Valid: a br makes the rest unreachable; the extra typed
        // value never materializes.
        assert!(validate_body(&[0x41, 0x00, 0x0C, 0x00, 0x41, 0x00, 0x0B]).is_err());
        // (br 0 in a void function needs no operand: valid.)
        assert!(validate_body(&[0x0C, 0x00, 0x0B]).is_ok());
        // Invalid: after unreachable a REAL operand still type-checks.
        let err = validate_body(&[0x00, 0x42, 0x00, 0x46, 0x1A, 0x0B]).unwrap_err();
        assert_eq!(err, ValidateError::TypeMismatch);
        // Valid: unreachable in a block with a result — the result is
        // polymorphic.
        assert!(
            validate_body(&[
                0x02, 0x7F, // block (result i32)
                0x00, // unreachable
                0x0B, // end
                0x1A, // drop
                0x0B,
            ])
            .is_ok()
        );
        // Invalid: the block's typed result is still required on the
        // reachable path.
        let err = validate_body(&[
            0x02, 0x7F, // block (result i32)
            0x0B, // end — no operand
            0x1A, 0x0B,
        ])
        .unwrap_err();
        assert_eq!(err, ValidateError::TypeMismatch);
    }

    /// DIALECT.md §1.2: the control frames type-check — block/loop/if
    /// with results, br_if returning the label types, and the
    /// else-branch checking both arms.
    #[test]
    fn control_flow_types_check() {
        // if/else with a typed result: both arms produce i32.
        assert!(
            validate_body(&[
                0x41, 0x01, // i32.const 1 (condition)
                0x04, 0x7F, // if (result i32)
                0x41, 0x01, // then: 1
                0x05, // else
                0x41, 0x02, // else: 2
                0x0B, // end
                0x1A, 0x0B,
            ])
            .is_ok()
        );
        // The else arm producing the wrong type refuses.
        let err = validate_body(&[
            0x41, 0x01, // condition
            0x04, 0x7F, // if (result i32)
            0x41, 0x01, // then: 1
            0x05, // else
            0x42, 0x02, // else: i64 — mismatch
            0x0B, 0x1A, 0x0B,
        ])
        .unwrap_err();
        assert_eq!(err, ValidateError::TypeMismatch);
        // br_if leaves the label types on the stack.
        assert!(
            validate_body(&[
                0x02, 0x7F, // block (result i32)
                0x41, 0x2A, // i32.const 42
                0x41, 0x01, // condition
                0x0D, 0x00, // br_if 0
                0x0B, // end
                0x1A, 0x0B,
            ])
            .is_ok()
        );
        // A loop's label is its (empty) start types: br 0 to a loop
        // needs nothing.
        assert!(
            validate_body(&[
                0x03, 0x40, // loop (void)
                0x0C, 0x00, // br 0
                0x0B, 0x0B,
            ])
            .is_ok()
        );
    }

    /// DIALECT.md §5: the decode-then-validate convenience names the
    /// failing stage, and the validated module exposes its import and
    /// export surfaces for host resolution.
    #[test]
    fn stage_naming_and_host_surface() {
        // A decode refusal names decode.
        let err = ValidModule::decode_and_validate(b"\0wsm\x01\0\0\0").unwrap_err();
        assert_eq!(
            err,
            ModuleError::Decode(crate::decode::DecodeError::MagicHeaderNotDetected)
        );
        // A validation refusal names validation.
        let mut b = Bin::new();
        b.section(5, &[0x02, 0x00, 0x01, 0x00, 0x01]);
        let err = ValidModule::decode_and_validate(&b.finish()).unwrap_err();
        assert_eq!(err, ModuleError::Validate(ValidateError::MultipleMemories));

        // The host surface: imports and exports in declaration order.
        let mut b = Bin::new();
        let (funcs, code) = Bin::func_code(&[0x10, 0x00, 0x0B]);
        b.section(1, &Bin::type_section_payload(&[], &[]));
        // import: func "m"."f" of type 0
        b.section(2, &[0x01, 0x01, b'm', 0x01, b'f', 0x00, 0x00]);
        b.section(3, &funcs);
        // export: func 1 named "run"
        b.section(7, &[0x01, 0x03, b'r', b'u', b'n', 0x00, 0x01]);
        b.section(10, &code);
        let valid = ValidModule::decode_and_validate(&b.finish()).expect("valid");
        assert_eq!(valid.imports().len(), 1);
        assert_eq!(valid.imports()[0].module, "m");
        assert_eq!(valid.imports()[0].name, "f");
        assert_eq!(valid.exports().len(), 1);
        assert_eq!(valid.exports()[0].name, "run");
    }
}
