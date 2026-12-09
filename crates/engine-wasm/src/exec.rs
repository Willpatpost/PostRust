//! Execution (DIALECT.md §3, §5): the interpreter loop over validated
//! modules — the value stack, the label stack, activation frames,
//! calls and `call_indirect`, bounds-checked little-endian memory
//! access, and the deterministic numeric core.
//!
//! Loop structure: the current function's body is borrowed through
//! its frame's shared module (an `Rc`), the program counter is a loop
//! local, and control-transfer arms (`br`, calls, returns) manage the
//! pc and frame stack explicitly — so the instruction dispatch can
//! mutate the store freely with no borrow overlap and no per-
//! instruction copies.
//!
//! Trap atomicity (DIALECT.md §3): a trap unwinds the WHOLE
//! invocation; the executor (frames, labels, operand values) is
//! dropped, and the store keeps exactly the effects performed before
//! the trapping instruction — partial frame state stays unobservable.
//!
//! Resource accounting (DIALECT.md §4): the call-depth and
//! value-stack limits are checked at their only unbounded entry
//! points — calls (frame + locals) and loop back-edges (a
//! straight-line body's growth is bounded by the module's own size) —
//! so exhaustion is a deterministic function of the module, the store
//! limits and the inputs.

use std::error::Error;
use std::fmt;

use crate::instr::Instruction;
use crate::store::{ExhaustionKind, Func, FuncInst, Global, Memory, Store, Table};
use crate::types::Val;
use crate::validate::ValidModule;

/// A runtime trap (DIALECT.md §5, the execution stage): the spec's
/// runtime failures plus the typed resource exhaustion. `Display`
/// strings are calibrated to the official corpus's expected texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trap {
    /// `unreachable` executed.
    Unreachable,
    /// An integer division or remainder with a zero divisor.
    IntegerDivideByZero,
    /// A signed division overflow (`MIN / −1`) or a float-to-int
    /// conversion out of range.
    IntegerOverflow,
    /// A float-to-int conversion of NaN.
    InvalidConversionToInteger,
    /// A memory access outside the memory's current size.
    OutOfBoundsMemoryAccess,
    /// A `call_indirect` index outside the table.
    UndefinedElement,
    /// A `call_indirect` on an uninitialized (null) table slot.
    UninitializedElement(u32),
    /// A `call_indirect` on a function of the wrong signature.
    IndirectCallTypeMismatch,
    /// A resource limit was reached (DIALECT.md §4).
    Exhaustion(ExhaustionKind),
}

impl fmt::Display for Trap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Trap::Unreachable => f.write_str("unreachable"),
            Trap::IntegerDivideByZero => f.write_str("integer divide by zero"),
            Trap::IntegerOverflow => f.write_str("integer overflow"),
            Trap::InvalidConversionToInteger => f.write_str("invalid conversion to integer"),
            Trap::OutOfBoundsMemoryAccess => f.write_str("out of bounds memory access"),
            Trap::UndefinedElement => f.write_str("undefined element"),
            Trap::UninitializedElement(index) => write!(f, "uninitialized element {index}"),
            Trap::IndirectCallTypeMismatch => f.write_str("indirect call type mismatch"),
            Trap::Exhaustion(kind) => write!(f, "{kind}"),
        }
    }
}

impl Error for Trap {}

/// The canonical positive quiet NaNs (DIALECT.md §3: every
/// ARITHMETIC NaN result is the canonical element — the spec permits
/// any `nans` member; the house pins this one, so results are
/// bit-identical on every platform and every run).
const CANON_NAN32: f32 = f32::from_bits(0x7FC0_0000);
const CANON_NAN64: f64 = f64::from_bits(0x7FF8_0000_0000_0000);

/// A branch continuation.
enum Branch {
    /// Continue in this body at the pc.
    Stay(usize),
    /// Leave this function (a return or a frame switch).
    Leave,
}

/// One label: a branch target with its value-transfer contract.
struct Label {
    /// The jump target: a loop's body start, or one past a
    /// block/if/function's `end`.
    target: u32,
    /// The values transferred by a branch to this label.
    arity: u32,
    /// The value-stack height the label unwinds to.
    height: usize,
    /// Whether the label is a loop's (a branch RETAINS it).
    is_loop: bool,
}

/// One activation frame.
struct Frame {
    /// The validated module (the cheap-clone shared handle).
    module: ValidModule,
    /// The owning instance (store index), for entity resolution.
    instance: u32,
    /// The module-local own-function index.
    func: u32,
    /// The saved program counter (resumption point after a callee
    /// returns; kept current at every call site).
    pc: usize,
    /// Where this frame's locals begin on the value stack.
    locals_base: usize,
    /// The result arity (the function label's transfer contract).
    arity: usize,
    /// Where this frame's labels begin.
    label_base: usize,
}

/// Invokes a function entity with arguments (the public execution
/// entry — instantiation's start function and `Instance::invoke`
/// both route here).
pub(crate) fn invoke(store: &mut Store, func: Func, values: Vec<Val>) -> Result<Vec<Val>, Trap> {
    let mut ex = Executor {
        store,
        values,
        labels: Vec::new(),
        frames: Vec::new(),
    };
    ex.call(func)?;
    ex.run()
}

/// The interpreter.
struct Executor<'s> {
    store: &'s mut Store,
    values: Vec<Val>,
    labels: Vec<Label>,
    frames: Vec<Frame>,
}

impl Executor<'_> {
    /// Pushes a frame (or runs a host function) with the arguments on
    /// the value-stack top, zero-initializing the remaining locals.
    fn call(&mut self, func: Func) -> Result<(), Trap> {
        if self.frames.len() >= self.store.limits().call_depth as usize {
            return Err(Trap::Exhaustion(ExhaustionKind::CallDepth));
        }
        let ty = self.store.func_type(func).clone();
        let params = ty.params.len();
        match &self.store.funcs[func.0 as usize] {
            FuncInst::Host { ty, callback, .. } => {
                // Host functions are the capability-minimal surface:
                // arguments in, results out, no store access. The
                // engine is the BOUNDARY: the callback's results are
                // validated against the declared signature — a wrong
                // arity or type is a typed refusal, never operand-
                // stack corruption.
                let args = self.values.split_off(self.values.len() - params);
                let callback = callback.clone();
                let results = callback(&args)?;
                if results.len() != ty.results.len()
                    || results
                        .iter()
                        .zip(&ty.results)
                        .any(|(value, want)| value.ty() != *want)
                {
                    return Err(Trap::IndirectCallTypeMismatch);
                }
                self.values.extend(results);
                Ok(())
            }
            FuncInst::Wasm { instance, func } => {
                let module = self.store.instances[*instance as usize].module.clone();
                let (locals_total, body_len, results_len) = {
                    let body = &module.module.code[*func as usize];
                    (
                        body.locals
                            .iter()
                            .map(|&(count, _)| count as usize)
                            .sum::<usize>(),
                        body.body.len(),
                        ty.results.len(),
                    )
                };
                // The value-stack budget is checked at the frame
                // boundary: within a body, growth per iteration is
                // bounded by the body's own size (checked again at
                // loop back-edges).
                let locals_len = params + locals_total;
                if self.values.len() - params + locals_len > self.store.limits().value_stack {
                    return Err(Trap::Exhaustion(ExhaustionKind::ValueStack));
                }
                let locals_base = self.values.len() - params;
                {
                    let body = &module.module.code[*func as usize];
                    for &(count, ty) in &body.locals {
                        for _ in 0..count {
                            self.values.push(Val::zero(ty));
                        }
                    }
                }
                self.frames.push(Frame {
                    module,
                    instance: *instance,
                    func: *func,
                    pc: 0,
                    locals_base,
                    arity: results_len,
                    label_base: self.labels.len(),
                });
                // The function's implicit label: a branch to it
                // returns.
                self.labels.push(Label {
                    target: body_len as u32,
                    arity: results_len as u32,
                    height: locals_base + locals_len,
                    is_loop: false,
                });
                Ok(())
            }
        }
    }

    /// The main loop: runs the top frame's body until the invocation
    /// completes (the frame stack empties).
    fn run(&mut self) -> Result<Vec<Val>, Trap> {
        while let Some(frame) = self.frames.last() {
            let module = frame.module.clone();
            let instance = frame.instance;
            let func = frame.func;
            let body = &module.module.code[func as usize].body;
            let mut pc = frame.pc;
            loop {
                let instr = &body[pc];
                match instr {
                    // ---- control (DIALECT.md §1.2) ----
                    Instruction::Unreachable => return Err(Trap::Unreachable),
                    Instruction::Nop => pc += 1,
                    Instruction::Block { ty, end } => {
                        self.labels.push(Label {
                            target: *end + 1,
                            arity: ty.result_count(),
                            height: self.values.len(),
                            is_loop: false,
                        });
                        pc += 1;
                    }
                    Instruction::Loop { .. } => {
                        self.labels.push(Label {
                            target: pc as u32 + 1,
                            arity: 0,
                            height: self.values.len(),
                            is_loop: true,
                        });
                        pc += 1;
                    }
                    Instruction::If { ty, else_, end } => {
                        let condition = self.pop_i32()?;
                        self.labels.push(Label {
                            target: *end + 1,
                            arity: ty.result_count(),
                            height: self.values.len(),
                            is_loop: false,
                        });
                        pc = if condition != 0 {
                            pc + 1
                        } else {
                            // Jump PAST the else marker into the else
                            // branch — or onto the end itself when
                            // there is no else, so the end still pops
                            // the label.
                            match &body[*else_ as usize] {
                                Instruction::Else { .. } => *else_ as usize + 1,
                                _ => *else_ as usize,
                            }
                        };
                    }
                    Instruction::Else { end } => {
                        // The then-branch ran off its end: jump to the
                        // block's `end` instruction (it pops the
                        // label).
                        pc = *end as usize;
                    }
                    Instruction::End => {
                        self.labels.pop();
                        if self.labels.len() == self.frames.last().expect("frame").label_base {
                            // The function's own end: return.
                            self.do_return();
                            break;
                        }
                        pc += 1;
                    }
                    Instruction::Br(depth) => match self.branch(*depth)? {
                        Branch::Stay(next) => pc = next,
                        Branch::Leave => break,
                    },
                    Instruction::BrIf(depth) => {
                        let condition = self.pop_i32()?;
                        if condition != 0 {
                            match self.branch(*depth)? {
                                Branch::Stay(next) => pc = next,
                                Branch::Leave => break,
                            }
                        } else {
                            pc += 1;
                        }
                    }
                    Instruction::BrTable { targets, default } => {
                        let selector = self.pop_i32()? as u32 as usize;
                        let depth = if selector < targets.len() {
                            targets[selector]
                        } else {
                            *default
                        };
                        match self.branch(depth)? {
                            Branch::Stay(next) => pc = next,
                            Branch::Leave => break,
                        }
                    }
                    Instruction::Return => {
                        self.do_return();
                        break;
                    }
                    Instruction::Call(index) => {
                        let func = self.frame_func(instance, *index)?;
                        // Save the caller's pc before the callee frame
                        // pushes.
                        self.frames.last_mut().expect("frame").pc = pc + 1;
                        self.call(func)?;
                        break;
                    }
                    Instruction::CallIndirect(type_index) => {
                        let selector = self.pop_i32()? as u32;
                        let table = self.frame_table(instance)?;
                        let func = match self.store.table_size(table) {
                            size if selector >= size => return Err(Trap::UndefinedElement),
                            _ => match self.store.table_element(table, selector) {
                                Some(func) => func,
                                None => return Err(Trap::UninitializedElement(selector)),
                            },
                        };
                        let expected = &module.module.types[*type_index as usize];
                        if self.store.func_type(func) != expected {
                            return Err(Trap::IndirectCallTypeMismatch);
                        }
                        self.frames.last_mut().expect("frame").pc = pc + 1;
                        self.call(func)?;
                        break;
                    }
                    // ---- parametric / variable ----
                    Instruction::Drop => {
                        self.pop()?;
                        pc += 1;
                    }
                    Instruction::Select => {
                        let condition = self.pop_i32()?;
                        let alt = self.pop()?;
                        let consequent = self.pop()?;
                        self.values
                            .push(if condition != 0 { consequent } else { alt });
                        pc += 1;
                    }
                    Instruction::LocalGet(index) => {
                        let value = self.local(*index)?;
                        self.values.push(value);
                        pc += 1;
                    }
                    Instruction::LocalSet(index) => {
                        let value = self.pop()?;
                        *self.local_slot(*index)? = value;
                        pc += 1;
                    }
                    Instruction::LocalTee(index) => {
                        let value = *self.values.last().ok_or(Trap::Unreachable)?;
                        *self.local_slot(*index)? = value;
                        pc += 1;
                    }
                    Instruction::GlobalGet(index) => {
                        let global = self.frame_global(instance, *index);
                        let value = self.store.global_get(global);
                        self.values.push(value);
                        pc += 1;
                    }
                    Instruction::GlobalSet(index) => {
                        let value = self.pop()?;
                        let global = self.frame_global(instance, *index);
                        self.store.globals[global.0 as usize].value = value;
                        pc += 1;
                    }
                    // ---- memory, constants, numerics ----
                    simple => {
                        self.simple(simple)?;
                        pc += 1;
                    }
                }
                if pc >= body.len() {
                    // A branch to the function label targets one past
                    // the final end: the invocation of this frame is
                    // complete.
                    self.do_return();
                    break;
                }
            }
        }
        Ok(std::mem::take(&mut self.values))
    }

    /// The loads, stores, memory ops, constants, and numeric ops.
    fn simple(&mut self, instr: &Instruction) -> Result<(), Trap> {
        use Instruction::*;
        match instr {
            I32Const(v) => self.values.push(Val::I32(*v)),
            I64Const(v) => self.values.push(Val::I64(*v)),
            F32Const(v) => self.values.push(Val::F32(*v)),
            F64Const(v) => self.values.push(Val::F64(*v)),
            MemorySize => {
                let memory = self.frame_memory()?;
                let pages = self.store.memory_pages(memory);
                self.values.push(Val::I32(pages as i32));
            }
            MemoryGrow => {
                let delta = self.pop_i32()? as u32;
                let memory = self.frame_memory()?;
                // A refused growth returns −1, never a trap
                // (DIALECT.md §3).
                let result = match self.store.memory_grow(memory, delta) {
                    Ok(old) => old as i32,
                    Err(_) => -1,
                };
                self.values.push(Val::I32(result));
            }
            I32Load(m) => {
                let v = self.load(*m, 4, LoadKind::I32)?;
                self.values.push(v);
            }
            I64Load(m) => {
                let v = self.load(*m, 8, LoadKind::I64)?;
                self.values.push(v);
            }
            F32Load(m) => {
                let v = self.load(*m, 4, LoadKind::F32)?;
                self.values.push(v);
            }
            F64Load(m) => {
                let v = self.load(*m, 8, LoadKind::F64)?;
                self.values.push(v);
            }
            I32Load8S(m) => {
                let v = self.load(*m, 1, LoadKind::I32Ext(true))?;
                self.values.push(v);
            }
            I32Load8U(m) => {
                let v = self.load(*m, 1, LoadKind::I32Ext(false))?;
                self.values.push(v);
            }
            I32Load16S(m) => {
                let v = self.load(*m, 2, LoadKind::I32Ext(true))?;
                self.values.push(v);
            }
            I32Load16U(m) => {
                let v = self.load(*m, 2, LoadKind::I32Ext(false))?;
                self.values.push(v);
            }
            I64Load8S(m) => {
                let v = self.load(*m, 1, LoadKind::I64Ext(true))?;
                self.values.push(v);
            }
            I64Load8U(m) => {
                let v = self.load(*m, 1, LoadKind::I64Ext(false))?;
                self.values.push(v);
            }
            I64Load16S(m) => {
                let v = self.load(*m, 2, LoadKind::I64Ext(true))?;
                self.values.push(v);
            }
            I64Load16U(m) => {
                let v = self.load(*m, 2, LoadKind::I64Ext(false))?;
                self.values.push(v);
            }
            I64Load32S(m) => {
                let v = self.load(*m, 4, LoadKind::I64Ext(true))?;
                self.values.push(v);
            }
            I64Load32U(m) => {
                let v = self.load(*m, 4, LoadKind::I64Ext(false))?;
                self.values.push(v);
            }
            I32Store(m) => self.store_op(*m, 4, StoreKind::I32)?,
            I64Store(m) => self.store_op(*m, 8, StoreKind::I64)?,
            F32Store(m) => self.store_op(*m, 4, StoreKind::F32)?,
            F64Store(m) => self.store_op(*m, 8, StoreKind::F64)?,
            I32Store8(m) => self.store_op(*m, 1, StoreKind::I32)?,
            I32Store16(m) => self.store_op(*m, 2, StoreKind::I32)?,
            I64Store8(m) => self.store_op(*m, 1, StoreKind::I64)?,
            I64Store16(m) => self.store_op(*m, 2, StoreKind::I64)?,
            I64Store32(m) => self.store_op(*m, 4, StoreKind::I64)?,
            numeric => return self.numeric(numeric),
        }
        Ok(())
    }

    /// A branch to the label `depth` levels out: the label's arity
    /// values transfer to its height; a loop label is retained
    /// (control re-enters the body), any other label is consumed.
    /// Returns the continuation: a new pc in THIS body, or a leave.
    fn branch(&mut self, depth: u32) -> Result<Branch, Trap> {
        let frame_base = self.frames.last().expect("frame").label_base;
        let depth = depth as usize;
        if self.labels.len() - frame_base <= depth {
            // Validation guarantees the label exists; reaching here is
            // an internal contract failure, surfaced as a trap rather
            // than a panic.
            return Err(Trap::Unreachable);
        }
        let index = self.labels.len() - 1 - depth;
        let (target, arity, height, is_loop) = {
            let label = &self.labels[index];
            (label.target, label.arity, label.height, label.is_loop)
        };
        let arity = arity as usize;
        let keep_start = self.values.len() - arity;
        self.values.copy_within(keep_start.., height);
        self.values.truncate(height + arity);
        if is_loop {
            self.labels.truncate(index + 1);
            // The loop back-edge is a value-stack checkpoint: a body
            // grows the stack by at most its own instruction count per
            // iteration (DIALECT.md §4).
            if self.values.len() > self.store.limits().value_stack {
                return Err(Trap::Exhaustion(ExhaustionKind::ValueStack));
            }
            Ok(Branch::Stay(target as usize))
        } else if index == frame_base {
            // A branch to the function label returns.
            self.do_return();
            Ok(Branch::Leave)
        } else {
            self.labels.truncate(index);
            Ok(Branch::Stay(target as usize))
        }
    }

    /// Returns from the top frame: the results transfer to the
    /// frame's locals base.
    fn do_return(&mut self) {
        let frame = self.frames.pop().expect("a frame is always open");
        let arity = frame.arity;
        let keep_start = self.values.len() - arity;
        self.values.copy_within(keep_start.., frame.locals_base);
        self.values.truncate(frame.locals_base + arity);
        self.labels.truncate(frame.label_base);
    }

    fn pop(&mut self) -> Result<Val, Trap> {
        self.values.pop().ok_or(Trap::Unreachable)
    }

    fn pop_i32(&mut self) -> Result<i32, Trap> {
        match self.pop()? {
            Val::I32(v) => Ok(v),
            _ => Err(Trap::Unreachable),
        }
    }

    fn pop_i64(&mut self) -> Result<i64, Trap> {
        match self.pop()? {
            Val::I64(v) => Ok(v),
            _ => Err(Trap::Unreachable),
        }
    }

    fn pop_f32(&mut self) -> Result<f32, Trap> {
        match self.pop()? {
            Val::F32(v) => Ok(v),
            _ => Err(Trap::Unreachable),
        }
    }

    fn pop_f64(&mut self) -> Result<f64, Trap> {
        match self.pop()? {
            Val::F64(v) => Ok(v),
            _ => Err(Trap::Unreachable),
        }
    }

    fn local(&self, index: u32) -> Result<Val, Trap> {
        let frame = self.frames.last().expect("frame");
        self.values
            .get(frame.locals_base + index as usize)
            .copied()
            .ok_or(Trap::Unreachable)
    }

    fn local_slot(&mut self, index: u32) -> Result<&mut Val, Trap> {
        let base = {
            let frame = self.frames.last().expect("frame");
            frame.locals_base + index as usize
        };
        self.values.get_mut(base).ok_or(Trap::Unreachable)
    }

    fn frame_func(&self, instance: u32, index: u32) -> Result<Func, Trap> {
        self.store.instances[instance as usize]
            .func_addrs
            .get(index as usize)
            .map(|&addr| Func(addr))
            .ok_or(Trap::Unreachable)
    }

    fn frame_table(&self, instance: u32) -> Result<Table, Trap> {
        self.store.instances[instance as usize]
            .table_addrs
            .first()
            .map(|&addr| Table(addr))
            .ok_or(Trap::Unreachable)
    }

    fn frame_memory(&self) -> Result<Memory, Trap> {
        let instance = self.frames.last().expect("frame").instance;
        self.frame_memory_of(instance)
    }

    fn frame_memory_of(&self, instance: u32) -> Result<Memory, Trap> {
        self.store.instances[instance as usize]
            .memory_addrs
            .first()
            .map(|&addr| Memory(addr))
            .ok_or(Trap::Unreachable)
    }

    fn frame_global(&self, instance: u32, index: u32) -> Global {
        Global(self.store.instances[instance as usize].global_addrs[index as usize])
    }

    /// A bounds-checked little-endian load (DIALECT.md §3: the
    /// effective address is the u32 address plus the u32 static
    /// offset, in u64 arithmetic — no overflow, no wrap).
    fn load(
        &mut self,
        arg: crate::instr::MemArg,
        width: usize,
        kind: LoadKind,
    ) -> Result<Val, Trap> {
        let memory = self.frame_memory()?;
        let address = self.pop_i32()? as u32 as u64;
        let effective = address + u64::from(arg.offset);
        let end = effective + width as u64;
        let data = &self.store.memories[memory.0 as usize].data;
        if end > data.len() as u64 {
            return Err(Trap::OutOfBoundsMemoryAccess);
        }
        let bytes = &data[effective as usize..end as usize];
        Ok(match kind {
            LoadKind::I32 => Val::I32(i32::from_le_bytes(bytes.try_into().expect("4 bytes"))),
            LoadKind::I64 => Val::I64(i64::from_le_bytes(bytes.try_into().expect("8 bytes"))),
            LoadKind::F32 => Val::F32(f32::from_le_bytes(bytes.try_into().expect("4 bytes"))),
            LoadKind::F64 => Val::F64(f64::from_le_bytes(bytes.try_into().expect("8 bytes"))),
            LoadKind::I32Ext(signed) => {
                let v = match (width, signed) {
                    (1, true) => i32::from(bytes[0] as i8),
                    (1, false) => i32::from(bytes[0]),
                    (2, true) => i32::from(i16::from_le_bytes(bytes.try_into().expect("2 bytes"))),
                    (2, false) => i32::from(u16::from_le_bytes(bytes.try_into().expect("2 bytes"))),
                    _ => unreachable!("i32 extensions are 1 or 2 bytes"),
                };
                Val::I32(v)
            }
            LoadKind::I64Ext(signed) => {
                let v = match (width, signed) {
                    (1, true) => i64::from(bytes[0] as i8),
                    (1, false) => i64::from(bytes[0]),
                    (2, true) => i64::from(i16::from_le_bytes(bytes.try_into().expect("2 bytes"))),
                    (2, false) => i64::from(u16::from_le_bytes(bytes.try_into().expect("2 bytes"))),
                    (4, true) => i64::from(i32::from_le_bytes(bytes.try_into().expect("4 bytes"))),
                    (4, false) => i64::from(u32::from_le_bytes(bytes.try_into().expect("4 bytes"))),
                    _ => unreachable!("i64 extensions are 1, 2 or 4 bytes"),
                };
                Val::I64(v)
            }
        })
    }

    /// A bounds-checked little-endian store (zero-allocation: fixed
    /// byte arrays, no per-store vectors).
    fn store_op(
        &mut self,
        arg: crate::instr::MemArg,
        width: usize,
        kind: StoreKind,
    ) -> Result<(), Trap> {
        let value = self.pop()?;
        let address = self.pop_i32()? as u32 as u64;
        let effective = address + u64::from(arg.offset);
        let memory = self.frame_memory()?;
        let data = &mut self.store.memories[memory.0 as usize].data;
        let end = effective + width as u64;
        if end > data.len() as u64 {
            return Err(Trap::OutOfBoundsMemoryAccess);
        }
        let at = effective as usize;
        match (&value, kind, width) {
            (Val::I32(v), StoreKind::I32, 4) => data[at..at + 4].copy_from_slice(&v.to_le_bytes()),
            (Val::I32(v), StoreKind::I32, 2) => {
                data[at..at + 2].copy_from_slice(&(*v as u16).to_le_bytes())
            }
            (Val::I32(v), StoreKind::I32, 1) => data[at] = *v as u8,
            (Val::I64(v), StoreKind::I64, 8) => data[at..at + 8].copy_from_slice(&v.to_le_bytes()),
            (Val::I64(v), StoreKind::I64, 4) => {
                data[at..at + 4].copy_from_slice(&(*v as u32).to_le_bytes())
            }
            (Val::I64(v), StoreKind::I64, 2) => {
                data[at..at + 2].copy_from_slice(&(*v as u16).to_le_bytes())
            }
            (Val::I64(v), StoreKind::I64, 1) => data[at] = *v as u8,
            (Val::F32(v), StoreKind::F32, 4) => data[at..at + 4].copy_from_slice(&v.to_le_bytes()),
            (Val::F64(v), StoreKind::F64, 8) => data[at..at + 8].copy_from_slice(&v.to_le_bytes()),
            _ => unreachable!("store widths and kinds pair by validation"),
        }
        Ok(())
    }

    /// The numeric core (DIALECT.md §3): wrapping integer arithmetic
    /// with the spec's division/overflow edges, IEEE-exact float
    /// operations with no libm anywhere, and canonical-NaN
    /// propagation on every arithmetic result.
    fn numeric(&mut self, instr: &Instruction) -> Result<(), Trap> {
        use Instruction::*;
        match instr {
            I32Eqz => {
                let a = self.pop_i32()?;
                self.values.push(Val::I32((a == 0) as i32));
            }
            I32Eq | I32Ne | I32LtS | I32LtU | I32GtS | I32GtU | I32LeS | I32LeU | I32GeS
            | I32GeU => {
                let b = self.pop_i32()?;
                let a = self.pop_i32()?;
                let r = match instr {
                    I32Eq => a == b,
                    I32Ne => a != b,
                    I32LtS => a < b,
                    I32LtU => (a as u32) < (b as u32),
                    I32GtS => a > b,
                    I32GtU => (a as u32) > (b as u32),
                    I32LeS => a <= b,
                    I32LeU => (a as u32) <= (b as u32),
                    I32GeS => a >= b,
                    _ => (a as u32) >= (b as u32),
                };
                self.values.push(Val::I32(r as i32));
            }
            I64Eqz => {
                let a = self.pop_i64()?;
                self.values.push(Val::I32((a == 0) as i32));
            }
            I64Eq | I64Ne | I64LtS | I64LtU | I64GtS | I64GtU | I64LeS | I64LeU | I64GeS
            | I64GeU => {
                let b = self.pop_i64()?;
                let a = self.pop_i64()?;
                let r = match instr {
                    I64Eq => a == b,
                    I64Ne => a != b,
                    I64LtS => a < b,
                    I64LtU => (a as u64) < (b as u64),
                    I64GtS => a > b,
                    I64GtU => (a as u64) > (b as u64),
                    I64LeS => a <= b,
                    I64LeU => (a as u64) <= (b as u64),
                    I64GeS => a >= b,
                    _ => (a as u64) >= (b as u64),
                };
                self.values.push(Val::I32(r as i32));
            }
            F32Eq | F32Ne | F32Lt | F32Gt | F32Le | F32Ge => {
                let b = self.pop_f32()?;
                let a = self.pop_f32()?;
                let r = match instr {
                    F32Eq => a == b,
                    F32Ne => a != b,
                    F32Lt => a < b,
                    F32Gt => a > b,
                    F32Le => a <= b,
                    _ => a >= b,
                };
                self.values.push(Val::I32(r as i32));
            }
            F64Eq | F64Ne | F64Lt | F64Gt | F64Le | F64Ge => {
                let b = self.pop_f64()?;
                let a = self.pop_f64()?;
                let r = match instr {
                    F64Eq => a == b,
                    F64Ne => a != b,
                    F64Lt => a < b,
                    F64Gt => a > b,
                    F64Le => a <= b,
                    _ => a >= b,
                };
                self.values.push(Val::I32(r as i32));
            }
            I32Clz | I32Ctz | I32Popcnt => {
                let a = self.pop_i32()?;
                let r = match instr {
                    I32Clz => a.leading_zeros(),
                    I32Ctz => a.trailing_zeros(),
                    _ => a.count_ones(),
                };
                self.values.push(Val::I32(r as i32));
            }
            I32Add | I32Sub | I32Mul | I32And | I32Or | I32Xor | I32Shl | I32ShrS | I32ShrU
            | I32Rotl | I32Rotr => {
                let b = self.pop_i32()?;
                let a = self.pop_i32()?;
                let r = match instr {
                    I32Add => a.wrapping_add(b),
                    I32Sub => a.wrapping_sub(b),
                    I32Mul => a.wrapping_mul(b),
                    I32And => a & b,
                    I32Or => a | b,
                    I32Xor => a ^ b,
                    I32Shl => a.wrapping_shl(b as u32),
                    I32ShrS => a.wrapping_shr(b as u32),
                    I32ShrU => ((a as u32).wrapping_shr(b as u32)) as i32,
                    I32Rotl => (a as u32).rotate_left(b as u32) as i32,
                    _ => (a as u32).rotate_right(b as u32) as i32,
                };
                self.values.push(Val::I32(r));
            }
            I32DivS | I32DivU | I32RemS | I32RemU => {
                let b = self.pop_i32()?;
                let a = self.pop_i32()?;
                if b == 0 {
                    return Err(Trap::IntegerDivideByZero);
                }
                let r = match instr {
                    I32DivS => {
                        if a == i32::MIN && b == -1 {
                            return Err(Trap::IntegerOverflow);
                        }
                        a / b
                    }
                    I32DivU => ((a as u32) / (b as u32)) as i32,
                    // MIN % −1 is 0, not a trap (the 1.0 rule).
                    I32RemS => a.wrapping_rem(b),
                    _ => ((a as u32) % (b as u32)) as i32,
                };
                self.values.push(Val::I32(r));
            }
            I64Clz | I64Ctz | I64Popcnt => {
                let a = self.pop_i64()?;
                let r = match instr {
                    I64Clz => a.leading_zeros(),
                    I64Ctz => a.trailing_zeros(),
                    _ => a.count_ones(),
                };
                self.values.push(Val::I64(r as i64));
            }
            I64Add | I64Sub | I64Mul | I64And | I64Or | I64Xor | I64Shl | I64ShrS | I64ShrU
            | I64Rotl | I64Rotr => {
                let b = self.pop_i64()?;
                let a = self.pop_i64()?;
                let r = match instr {
                    I64Add => a.wrapping_add(b),
                    I64Sub => a.wrapping_sub(b),
                    I64Mul => a.wrapping_mul(b),
                    I64And => a & b,
                    I64Or => a | b,
                    I64Xor => a ^ b,
                    I64Shl => a.wrapping_shl(b as u32),
                    I64ShrS => a.wrapping_shr(b as u32),
                    I64ShrU => ((a as u64).wrapping_shr(b as u32)) as i64,
                    I64Rotl => (a as u64).rotate_left(b as u32) as i64,
                    _ => (a as u64).rotate_right(b as u32) as i64,
                };
                self.values.push(Val::I64(r));
            }
            I64DivS | I64DivU | I64RemS | I64RemU => {
                let b = self.pop_i64()?;
                let a = self.pop_i64()?;
                if b == 0 {
                    return Err(Trap::IntegerDivideByZero);
                }
                let r = match instr {
                    I64DivS => {
                        if a == i64::MIN && b == -1 {
                            return Err(Trap::IntegerOverflow);
                        }
                        a / b
                    }
                    I64DivU => ((a as u64) / (b as u64)) as i64,
                    I64RemS => a.wrapping_rem(b),
                    _ => ((a as u64) % (b as u64)) as i64,
                };
                self.values.push(Val::I64(r));
            }
            F32Abs | F32Neg | F32Copysign => {
                // copysign pops the sign source first, then the
                // magnitude; abs/neg are single-operand bit ops
                // (payloads preserved exactly).
                let r = match instr {
                    F32Abs => self.pop_f32()?.abs(),
                    F32Neg => -self.pop_f32()?,
                    _ => {
                        let sign = self.pop_f32()?;
                        let magnitude = self.pop_f32()?;
                        magnitude.copysign(sign)
                    }
                };
                self.values.push(Val::F32(r));
            }
            F32Ceil | F32Floor | F32Trunc | F32Nearest | F32Sqrt => {
                let a = self.pop_f32()?;
                let r = match instr {
                    F32Ceil => a.ceil(),
                    F32Floor => a.floor(),
                    F32Trunc => a.trunc(),
                    F32Nearest => a.round_ties_even(),
                    _ => a.sqrt(),
                };
                self.values.push(Val::F32(canonical32(r)));
            }
            F32Add | F32Sub | F32Mul | F32Div | F32Min | F32Max => {
                let b = self.pop_f32()?;
                let a = self.pop_f32()?;
                let r = match instr {
                    F32Add => canonical32(a + b),
                    F32Sub => canonical32(a - b),
                    F32Mul => canonical32(a * b),
                    F32Div => canonical32(a / b),
                    F32Min => wasm_f32_min(a, b),
                    _ => wasm_f32_max(a, b),
                };
                self.values.push(Val::F32(r));
            }
            F64Abs | F64Neg | F64Copysign => {
                let r = match instr {
                    F64Abs => self.pop_f64()?.abs(),
                    F64Neg => -self.pop_f64()?,
                    _ => {
                        let sign = self.pop_f64()?;
                        let magnitude = self.pop_f64()?;
                        magnitude.copysign(sign)
                    }
                };
                self.values.push(Val::F64(r));
            }
            F64Ceil | F64Floor | F64Trunc | F64Nearest | F64Sqrt => {
                let a = self.pop_f64()?;
                let r = match instr {
                    F64Ceil => a.ceil(),
                    F64Floor => a.floor(),
                    F64Trunc => a.trunc(),
                    F64Nearest => a.round_ties_even(),
                    _ => a.sqrt(),
                };
                self.values.push(Val::F64(canonical64(r)));
            }
            F64Add | F64Sub | F64Mul | F64Div | F64Min | F64Max => {
                let b = self.pop_f64()?;
                let a = self.pop_f64()?;
                let r = match instr {
                    F64Add => canonical64(a + b),
                    F64Sub => canonical64(a - b),
                    F64Mul => canonical64(a * b),
                    F64Div => canonical64(a / b),
                    F64Min => wasm_f64_min(a, b),
                    _ => wasm_f64_max(a, b),
                };
                self.values.push(Val::F64(r));
            }
            I32WrapI64 => {
                let a = self.pop_i64()?;
                self.values.push(Val::I32(a as i32));
            }
            I32TruncF32S | I32TruncF32U | I32TruncF64S | I32TruncF64U => {
                let r = match instr {
                    I32TruncF32S => Val::I32(trunc_i32_s(self.pop_f32()? as f64)?),
                    I32TruncF32U => Val::I32(trunc_i32_u(self.pop_f32()? as f64)? as i32),
                    I32TruncF64S => Val::I32(trunc_i32_s(self.pop_f64()?)?),
                    _ => Val::I32(trunc_i32_u(self.pop_f64()?)? as i32),
                };
                self.values.push(r);
            }
            I64ExtendI32S | I64ExtendI32U => {
                let a = self.pop_i32()?;
                let r = match instr {
                    I64ExtendI32S => a as i64,
                    _ => a as u32 as u64 as i64,
                };
                self.values.push(Val::I64(r));
            }
            I64TruncF32S | I64TruncF32U | I64TruncF64S | I64TruncF64U => {
                let r = match instr {
                    I64TruncF32S => Val::I64(trunc_i64_s(self.pop_f32()? as f64)?),
                    I64TruncF32U => Val::I64(trunc_i64_u(self.pop_f32()? as f64)? as i64),
                    I64TruncF64S => Val::I64(trunc_i64_s(self.pop_f64()?)?),
                    _ => Val::I64(trunc_i64_u(self.pop_f64()?)? as i64),
                };
                self.values.push(r);
            }
            F32ConvertI32S | F32ConvertI32U | F32ConvertI64S | F32ConvertI64U => {
                let r = match instr {
                    F32ConvertI32S => self.pop_i32()? as f32,
                    F32ConvertI32U => self.pop_i32()? as u32 as f32,
                    F32ConvertI64S => self.pop_i64()? as f32,
                    _ => self.pop_i64()? as u64 as f32,
                };
                self.values.push(Val::F32(r));
            }
            F32DemoteF64 => {
                let a = self.pop_f64()?;
                self.values.push(Val::F32(canonical32(a as f32)));
            }
            F64ConvertI32S | F64ConvertI32U | F64ConvertI64S | F64ConvertI64U => {
                let r = match instr {
                    F64ConvertI32S => self.pop_i32()? as f64,
                    F64ConvertI32U => self.pop_i32()? as u32 as f64,
                    F64ConvertI64S => self.pop_i64()? as f64,
                    _ => self.pop_i64()? as u64 as f64,
                };
                self.values.push(Val::F64(r));
            }
            F64PromoteF32 => {
                let a = self.pop_f32()?;
                self.values.push(Val::F64(canonical64(a as f64)));
            }
            I32ReinterpretF32 => {
                let a = self.pop_f32()?;
                self.values.push(Val::I32(a.to_bits() as i32));
            }
            I64ReinterpretF64 => {
                let a = self.pop_f64()?;
                self.values.push(Val::I64(a.to_bits() as i64));
            }
            F32ReinterpretI32 => {
                let a = self.pop_i32()?;
                self.values.push(Val::F32(f32::from_bits(a as u32)));
            }
            F64ReinterpretI64 => {
                let a = self.pop_i64()?;
                self.values.push(Val::F64(f64::from_bits(a as u64)));
            }
            _ => unreachable!("only numeric instructions route here"),
        }
        Ok(())
    }
}

/// The load shapes.
enum LoadKind {
    /// A plain i32 load.
    I32,
    /// A plain i64 load.
    I64,
    /// A plain f32 load.
    F32,
    /// A plain f64 load.
    F64,
    /// A sign/zero-extended i32 load.
    I32Ext(bool),
    /// A sign/zero-extended i64 load.
    I64Ext(bool),
}

/// The store shapes.
enum StoreKind {
    /// An i32-family store.
    I32,
    /// An i64-family store.
    I64,
    /// An f32 store.
    F32,
    /// An f64 store.
    F64,
}

/// Canonical NaN propagation (DIALECT.md §3): any NaN result of an
/// ARITHMETIC operation is the canonical element. Bit-manipulation
/// ops (abs, neg, copysign, reinterpret) preserve payloads exactly.
fn canonical32(v: f32) -> f32 {
    if v.is_nan() { CANON_NAN32 } else { v }
}

fn canonical64(v: f64) -> f64 {
    if v.is_nan() { CANON_NAN64 } else { v }
}

/// The 1.0 `fmin`/`fmax`: an NaN operand yields the canonical NaN;
/// the zeroes rule picks −0 for min and +0 for max (DIALECT.md §3 —
/// NOT Rust's skip-NaN `f32::min` semantics).
fn wasm_f32_min(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        CANON_NAN32
    } else if a == b {
        if a.is_sign_negative() { a } else { b }
    } else if a < b {
        a
    } else {
        b
    }
}

fn wasm_f32_max(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        CANON_NAN32
    } else if a == b {
        if a.is_sign_negative() { b } else { a }
    } else if a > b {
        a
    } else {
        b
    }
}

fn wasm_f64_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        CANON_NAN64
    } else if a == b {
        if a.is_sign_negative() { a } else { b }
    } else if a < b {
        a
    } else {
        b
    }
}

fn wasm_f64_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        CANON_NAN64
    } else if a == b {
        if a.is_sign_negative() { b } else { a }
    } else if a > b {
        a
    } else {
        b
    }
}

/// Float-to-int truncation (DIALECT.md §3): traps on NaN and on
/// out-of-range, never saturates. All checks run in f64 (exact for
/// every f32 input) against the exactly representable power-of-two
/// bounds.
fn trunc_i32_s(x: f64) -> Result<i32, Trap> {
    if x.is_nan() {
        return Err(Trap::InvalidConversionToInteger);
    }
    let t = x.trunc();
    if t < -2147483648.0 || t > 2147483647.0 {
        return Err(Trap::IntegerOverflow);
    }
    Ok(t as i32)
}

fn trunc_i32_u(x: f64) -> Result<u32, Trap> {
    if x.is_nan() {
        return Err(Trap::InvalidConversionToInteger);
    }
    let t = x.trunc();
    if t < 0.0 || t > 4294967295.0 {
        return Err(Trap::IntegerOverflow);
    }
    Ok(t as u32)
}

fn trunc_i64_s(x: f64) -> Result<i64, Trap> {
    if x.is_nan() {
        return Err(Trap::InvalidConversionToInteger);
    }
    let t = x.trunc();
    if t < -9223372036854775808.0 || t >= 9223372036854775808.0 {
        return Err(Trap::IntegerOverflow);
    }
    Ok(t as i64)
}

fn trunc_i64_u(x: f64) -> Result<u64, Trap> {
    if x.is_nan() {
        return Err(Trap::InvalidConversionToInteger);
    }
    let t = x.trunc();
    // The truncated value must lie in [0, 2^64); −0.0 passes (IEEE
    // −0.0 == 0.0).
    if t < 0.0 || t >= 18446744073709551616.0 {
        return Err(Trap::IntegerOverflow);
    }
    Ok(t as u64)
}
