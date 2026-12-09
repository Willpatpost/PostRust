//! Instantiation (DIALECT.md §5, the third DISTINCT failure stage):
//! resolves imports positionally against the module's declarations
//! (the 1.0 matching rules), allocates the module's own entities,
//! evaluates global initializers, applies element and data segments
//! (bounds-checked — an out-of-bounds active segment is an
//! instantiation refusal, never a silent truncation), and runs the
//! start function.
//!
//! An [`InstantiateError`] is never a decode refusal, a validation
//! error or a runtime trap — though a trapping start function or
//! segment write CARRIES the trap value (the spec's instantiation
//! trap), typed distinctly.

use std::error::Error;
use std::fmt;

use crate::decode::{ExportDesc, ImportDesc};
use crate::exec::{self, Trap};
use crate::instr::Instruction;
use crate::store::{
    ExhaustionKind, Extern, Func, FuncInst, Global, Instance, InstanceData, Memory, Store, Table,
};
use crate::types::{Limits, Val};
use crate::validate::ValidModule;

/// An instantiation-stage refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstantiateError {
    /// An import was not provided (the module and name are in the
    /// message).
    UnknownImport(String),
    /// The provided value's kind or type does not match the
    /// declaration (the 1.0 matching rules).
    IncompatibleImportType,
    /// An active element segment outside the table.
    ElementSegmentDoesNotFit,
    /// An active data segment outside the memory.
    DataSegmentDoesNotFit,
    /// A store resource limit was exceeded (DIALECT.md §4).
    ExceedsStoreLimit(ExhaustionKind),
    /// The start function (or a segment initialization) trapped.
    Trapped(Trap),
}

impl fmt::Display for InstantiateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstantiateError::UnknownImport(name) => write!(f, "unknown import {name}"),
            InstantiateError::IncompatibleImportType => f.write_str("incompatible import type"),
            InstantiateError::ElementSegmentDoesNotFit => {
                f.write_str("elements segment does not fit")
            }
            InstantiateError::DataSegmentDoesNotFit => f.write_str("data segment does not fit"),
            InstantiateError::ExceedsStoreLimit(kind) => {
                write!(f, "instantiation exceeded a store limit: {kind}")
            }
            InstantiateError::Trapped(trap) => write!(f, "{trap}"),
        }
    }
}

impl Error for InstantiateError {}

impl Instance {
    /// Instantiates a validated module against the positional import
    /// values (in the module's import declaration order).
    ///
    /// TRANSACTIONAL up to the commit point: a failure BEFORE the
    /// instance's segments apply (an unsatisfied or mismatched
    /// import, a budget refusal, a segment that does not fit — the
    /// two-phase discipline guarantees no write landed) rolls the
    /// store back exactly; repeated hostile failures cannot consume
    /// the store. A trapping START function runs AFTER the commit:
    /// the spec's instantiation semantics keeps the applied state
    /// (the linking corpus pins the shared-memory writes and the
    /// shared-table entries — a failed instance's functions remain
    /// callable through a shared table), so the store is NOT rolled
    /// back there.
    pub fn new(
        store: &mut Store,
        module: &ValidModule,
        imports: &[Extern],
    ) -> Result<Instance, InstantiateError> {
        let snapshot = store.entity_snapshot();
        let instance = match Instance::new_inner(store, module, imports) {
            Ok(instance) => instance,
            Err(e) => {
                store.entity_rollback(&snapshot);
                return Err(e);
            }
        };
        // The start function (post-commit): a trap keeps the store.
        if let Some(start) = module.module().start {
            let func = Func(store.instance_func(instance, start));
            exec::invoke(store, func, Vec::new()).map_err(InstantiateError::Trapped)?;
        }
        Ok(instance)
    }

    /// The instantiation body through the segment applies (the
    /// caller owns the pre-commit rollback).
    fn new_inner(
        store: &mut Store,
        module: &ValidModule,
        imports: &[Extern],
    ) -> Result<Instance, InstantiateError> {
        let m = module.module();
        if imports.len() != m.imports.len() {
            // The first missing import names the failure.
            let missing = m
                .imports
                .get(imports.len())
                .map(|i| format!("\"{}\".\"{}\"", i.module, i.name))
                .unwrap_or_default();
            return Err(InstantiateError::UnknownImport(missing));
        }

        // 1. Resolve and match imports (the 1.0 matching rules).
        let mut func_addrs = Vec::with_capacity(m.imports.len() + m.func_types.len());
        let mut table_addrs = Vec::new();
        let mut memory_addrs = Vec::new();
        let mut global_addrs = Vec::new();
        for (import, provided) in m.imports.iter().zip(imports) {
            match (&import.desc, provided) {
                (ImportDesc::Func(type_index), Extern::Func(func)) => {
                    let expected = &m.types[*type_index as usize];
                    if store.func_type(*func) != expected {
                        return Err(InstantiateError::IncompatibleImportType);
                    }
                    func_addrs.push(func.0);
                }
                (ImportDesc::Table(expected), Extern::Table(table)) => {
                    let actual = Limits {
                        min: store.table_size(*table),
                        max: store.table_max(*table),
                    };
                    if !limits_match(actual, &expected.limits) {
                        return Err(InstantiateError::IncompatibleImportType);
                    }
                    table_addrs.push(table.0);
                }
                (ImportDesc::Memory(expected), Extern::Memory(memory)) => {
                    let actual = Limits {
                        min: store.memory_pages(*memory),
                        max: store.memory_max(*memory),
                    };
                    if !limits_match(actual, &expected.limits) {
                        return Err(InstantiateError::IncompatibleImportType);
                    }
                    // The memory's pages were counted when the store
                    // created (or first instantiated) it — importing
                    // references the same entity and must not count
                    // them again (a tight store budget must not
                    // refuse a valid import of a memory that already
                    // fits).
                    memory_addrs.push(memory.0);
                }
                (ImportDesc::Global(expected), Extern::Global(global)) => {
                    let actual = store.global_type_of(*global);
                    if actual.ty != expected.ty || actual.mutability != expected.mutability {
                        return Err(InstantiateError::IncompatibleImportType);
                    }
                    global_addrs.push(global.0);
                }
                _ => return Err(InstantiateError::IncompatibleImportType),
            }
        }

        // 2. Allocate own entities. The instance index is the store's
        // next slot (the instance record is pushed below, before any
        // of these entities can run).
        let instance_index = store.instances.len() as u32;
        let shared = module.clone();
        for index in 0..m.func_types.len() as u32 {
            let handle = Func(store.funcs.len() as u32);
            store.funcs.push(FuncInst::Wasm {
                instance: instance_index,
                func: index,
            });
            func_addrs.push(handle.0);
        }
        for table in &m.tables {
            let handle = store.alloc_table(&table.limits).map_err(instantiate_trap)?;
            table_addrs.push(handle.0);
        }
        for memory in &m.memories {
            let handle = store
                .alloc_memory(&memory.limits)
                .map_err(instantiate_trap)?;
            memory_addrs.push(handle.0);
        }
        // 3. Globals, in declaration order; initializers see only
        // imported globals (validated).
        for global in &m.globals {
            let value = eval_const(&global.init, &global_addrs, store)?;
            let handle = store.alloc_global(global.ty, value);
            global_addrs.push(handle.0);
        }

        let exports = m
            .exports
            .iter()
            .map(|export| {
                let value = match &export.desc {
                    ExportDesc::Func(index) => Extern::Func(Func(func_addrs[*index as usize])),
                    ExportDesc::Table(index) => Extern::Table(Table(table_addrs[*index as usize])),
                    ExportDesc::Memory(index) => {
                        Extern::Memory(Memory(memory_addrs[*index as usize]))
                    }
                    ExportDesc::Global(index) => {
                        Extern::Global(Global(global_addrs[*index as usize]))
                    }
                };
                (export.name.clone(), value)
            })
            .collect();

        let instance = Instance(store.instances.len() as u32);
        store.instances.push(InstanceData {
            module: shared,
            func_addrs,
            table_addrs,
            memory_addrs,
            global_addrs,
            exports,
        });

        // 4. + 5. Active segments, TWO-PHASE (the spec's
        // transactional instantiation — the corpus's linking battery
        // pins it: when any segment does not fit, NO segment effect
        // lands, not even the earlier ones'). Phase one evaluates
        // every offset and bounds-checks every segment; phase two
        // applies.
        let mut elem_plans = Vec::with_capacity(m.elems.len());
        for elem in &m.elems {
            let offset = match eval_i32(&elem.offset, &store.instances[instance.0 as usize], store)?
            {
                Some(v) => v as u32 as u64,
                None => {
                    return Err(InstantiateError::Trapped(Trap::Unreachable));
                }
            };
            let table = Table(store.instances[instance.0 as usize].table_addrs[0]);
            let table_len = store.table_size(table) as u64;
            if offset + elem.funcs.len() as u64 > table_len {
                return Err(InstantiateError::ElementSegmentDoesNotFit);
            }
            elem_plans.push((table, offset));
        }
        let mut data_plans = Vec::with_capacity(m.datas.len());
        for segment in &m.datas {
            let offset = match eval_i32(
                &segment.offset,
                &store.instances[instance.0 as usize],
                store,
            )? {
                Some(v) => v as u32 as u64,
                None => {
                    return Err(InstantiateError::Trapped(Trap::Unreachable));
                }
            };
            let memory = Memory(store.instances[instance.0 as usize].memory_addrs[0]);
            if offset + segment.bytes.len() as u64 > u64::from(store.memory_pages(memory)) * 65536 {
                return Err(InstantiateError::DataSegmentDoesNotFit);
            }
            data_plans.push((memory, offset));
        }
        for (elem, (table, offset)) in m.elems.iter().zip(elem_plans) {
            for (i, &func) in elem.funcs.iter().enumerate() {
                let handle = Func(store.instances[instance.0 as usize].func_addrs[func as usize]);
                store.set_table_element(table, offset as u32 + i as u32, handle);
            }
        }
        for (segment, (memory, offset)) in m.datas.iter().zip(data_plans) {
            let wrote = store.memory_write(memory, offset as usize, &segment.bytes);
            debug_assert!(wrote, "phase one bounds-checked this write");
        }

        Ok(instance)
    }

    /// Looks up an export by name (scan in declaration order — the
    /// fixed-order discipline).
    pub fn export(&self, store: &Store, name: &str) -> Option<Extern> {
        store.instances[self.0 as usize]
            .exports
            .iter()
            .find(|(export, _)| export == name)
            .map(|&(_, value)| value)
    }

    /// Invokes an exported function by name (DIALECT.md §3: results
    /// are exact IEEE values; a trap unwinds the invocation
    /// atomically, keeping every pre-trap effect).
    pub fn invoke(&self, store: &mut Store, name: &str, args: &[Val]) -> Result<Vec<Val>, Trap> {
        let Some(Extern::Func(func)) = self.export(store, name) else {
            return Err(Trap::Unreachable);
        };
        let ty = store.func_type(func).clone();
        if args.len() != ty.params.len() {
            // The host-side arity contract, surfaced typed rather
            // than panicking.
            return Err(Trap::IndirectCallTypeMismatch);
        }
        for (arg, param) in args.iter().zip(&ty.params) {
            if arg.ty() != *param {
                return Err(Trap::IndirectCallTypeMismatch);
            }
        }
        exec::invoke(store, func, args.to_vec())
    }
}

/// Evaluates a validated constant expression to its value.
fn eval_const(
    expr: &[Instruction],
    global_addrs: &[u32],
    store: &Store,
) -> Result<Val, InstantiateError> {
    let [instr, end] = expr else {
        return Err(InstantiateError::Trapped(Trap::Unreachable));
    };
    if *end != Instruction::End {
        return Err(InstantiateError::Trapped(Trap::Unreachable));
    }
    Ok(match *instr {
        Instruction::I32Const(v) => Val::I32(v),
        Instruction::I64Const(v) => Val::I64(v),
        Instruction::F32Const(v) => Val::F32(v),
        Instruction::F64Const(v) => Val::F64(v),
        Instruction::GlobalGet(index) => store.global_get(Global(global_addrs[index as usize])),
        _ => return Err(InstantiateError::Trapped(Trap::Unreachable)),
    })
}

/// Evaluates a constant expression that must be i32 (segment
/// offsets).
fn eval_i32(
    expr: &[Instruction],
    instance: &InstanceData,
    store: &Store,
) -> Result<Option<i32>, InstantiateError> {
    match eval_const(expr, &instance.global_addrs, store)? {
        Val::I32(v) => Ok(Some(v)),
        _ => Ok(None),
    }
}

/// The 1.0 import-matching rule: the provided limits cover the
/// declared minimum, and a declared maximum bounds the provided one.
fn limits_match(provided: Limits, expected: &Limits) -> bool {
    if provided.min < expected.min {
        return false;
    }
    match expected.max {
        None => true,
        Some(expected_max) => provided.max.is_some_and(|actual| actual <= expected_max),
    }
}

fn instantiate_trap(trap: Trap) -> InstantiateError {
    match trap {
        Trap::Exhaustion(kind) => InstantiateError::ExceedsStoreLimit(kind),
        other => InstantiateError::Trapped(other),
    }
}
