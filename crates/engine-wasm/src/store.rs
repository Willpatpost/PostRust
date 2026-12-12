//! The store (DIALECT.md §4): every runtime entity — functions,
//! tables, memories, globals, instances — owned by one `Store`, with
//! the explicit resource limits that make exhaustion DETERMINISTIC
//! (limits are store configuration, never ambient state: identical
//! configuration + identical inputs produce identical exhaustion
//! points).
//!
//! Handles ([`Func`], [`Table`], [`Memory`], [`Global`], [`Instance`])
//! are Copy indices into the store; every access goes through `&Store`
//! or `&mut Store`, so a handle can never outlive its entities and
//! nothing is shared mutably. There is no hash map anywhere in the
//! store: exports are scan-ordered vectors (the fixed-order
//! discipline).

use std::rc::Rc;

use crate::exec::Trap;
use crate::types::{FuncType, GlobalType, Limits, Val, WASM_MAX_PAGES, WASM_PAGE_SIZE};
use crate::validate::ValidModule;

/// The store's resource limits (DIALECT.md §4). The defaults are the
/// recorded product defaults; a host lowers them per store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreLimits {
    /// The maximum call depth (frames).
    pub call_depth: u32,
    /// The maximum value-stack entries.
    pub value_stack: usize,
    /// The maximum TOTAL memory pages across the store's memories.
    pub memory_pages: u32,
    /// The maximum elements per table.
    pub table_elems: u32,
}

impl Default for StoreLimits {
    fn default() -> StoreLimits {
        StoreLimits {
            call_depth: 1024,
            value_stack: 1 << 20,
            memory_pages: WASM_MAX_PAGES,
            table_elems: 1 << 20,
        }
    }
}

/// A host callback: pure — it receives the arguments and returns the
/// results or a trap, with NO access to the store or any ambient
/// state (the lane-minimal capability surface, DIALECT.md §4: the
/// host-API bridge is designed capability-minimal; the post-alpha
/// behavior seam owns the richer contract).
pub type HostCallback = Rc<dyn Fn(&[Val]) -> Result<Vec<Val>, Trap>>;

/// One function entity: a module's compiled body, or a host callback.
pub(crate) enum FuncInst {
    /// A wasm function: the owning instance (store index) and the
    /// module-local OWN-function index.
    Wasm { instance: u32, func: u32 },
    /// A host function with its signature and callback.
    Host {
        ty: FuncType,
        callback: HostCallback,
    },
}

/// One table entity: nullable function references.
pub(crate) struct TableInst {
    /// The elements (None = the 1.0 uninitialized slot).
    pub(crate) elements: Vec<Option<Func>>,
    /// The declared maximum, if any.
    pub(crate) max: Option<u32>,
}

/// One memory entity: little-endian linear memory in whole pages.
pub(crate) struct MemoryInst {
    /// The bytes; the length is always a whole multiple of the page
    /// size.
    pub(crate) data: Vec<u8>,
    /// The declared maximum, if any.
    pub(crate) max: Option<u32>,
}

/// One global entity.
pub(crate) struct GlobalInst {
    /// The current value.
    pub(crate) value: Val,
    /// The type (for import matching and `global.set` checks done at
    /// validation).
    pub(crate) ty: GlobalType,
}

/// One instance: a validated module bound to its store entities.
pub(crate) struct InstanceData {
    /// The validated module (the cheap-clone shared handle).
    pub(crate) module: ValidModule,
    /// Module function index (imports first) → store function handle.
    pub(crate) func_addrs: Vec<u32>,
    /// Table index → store table handle.
    pub(crate) table_addrs: Vec<u32>,
    /// Memory index → store memory handle.
    pub(crate) memory_addrs: Vec<u32>,
    /// Global index → store global handle.
    pub(crate) global_addrs: Vec<u32>,
    /// The exports, in declaration order (scan lookup).
    pub(crate) exports: Vec<(String, Extern)>,
}

/// A store: owns every entity; the unit of resource accounting.
pub struct Store {
    limits: StoreLimits,
    pub(crate) instances: Vec<InstanceData>,
    pub(crate) funcs: Vec<FuncInst>,
    pub(crate) tables: Vec<TableInst>,
    pub(crate) memories: Vec<MemoryInst>,
    pub(crate) globals: Vec<GlobalInst>,
    /// The total pages across all memories (the store-level budget).
    total_pages: u32,
}

/// A snapshot of the store's entity extents — instantiation's
/// rollback boundary (a FAILED instantiation leaves the store
/// exactly as before: no leaked entities, no leaked page budget;
/// repeated hostile failures cannot consume the store).
pub(crate) struct EntitySnapshot {
    funcs: usize,
    tables: usize,
    memories: usize,
    globals: usize,
    instances: usize,
    total_pages: u32,
}

impl Store {
    /// A store with the given limits.
    pub fn new(limits: StoreLimits) -> Store {
        Store {
            limits,
            instances: Vec::new(),
            funcs: Vec::new(),
            tables: Vec::new(),
            memories: Vec::new(),
            globals: Vec::new(),
            total_pages: 0,
        }
    }

    /// The store's limits.
    pub fn limits(&self) -> &StoreLimits {
        &self.limits
    }

    /// Captures the entity extents (the rollback boundary for a
    /// transactional instantiation).
    pub(crate) fn entity_snapshot(&self) -> EntitySnapshot {
        EntitySnapshot {
            funcs: self.funcs.len(),
            tables: self.tables.len(),
            memories: self.memories.len(),
            globals: self.globals.len(),
            instances: self.instances.len(),
            total_pages: self.total_pages,
        }
    }

    /// Rolls the store back to a snapshot: entities allocated after
    /// it are dropped and the page budget restored. Effects on
    /// entities that existed before the snapshot (an imported shared
    /// memory's contents, for instance) are NOT rolled back — the
    /// spec's instantiation semantics keeps applied segment writes
    /// on shared entities when a start function traps (the linking
    /// corpus pins it); only the failed instance's OWN entities go.
    pub(crate) fn entity_rollback(&mut self, snap: &EntitySnapshot) {
        self.funcs.truncate(snap.funcs);
        self.tables.truncate(snap.tables);
        self.memories.truncate(snap.memories);
        self.globals.truncate(snap.globals);
        self.instances.truncate(snap.instances);
        self.total_pages = snap.total_pages;
    }

    /// Creates a host function entity (DIALECT.md §4: the
    /// capability-minimal host surface).
    pub fn new_host_func(&mut self, ty: FuncType, callback: HostCallback) -> Extern {
        let handle = Func(self.funcs.len() as u32);
        self.funcs.push(FuncInst::Host { ty, callback });
        Extern::Func(handle)
    }

    /// Creates a host global entity.
    pub fn define_global(&mut self, ty: GlobalType, value: Val) -> Global {
        let handle = Global(self.globals.len() as u32);
        self.globals.push(GlobalInst { value, ty });
        handle
    }

    /// Creates a host table entity (uninitialized slots).
    pub fn define_table(&mut self, min: u32, max: Option<u32>) -> Result<Table, Trap> {
        self.alloc_table(&Limits { min, max })
    }

    /// Creates a host memory under the same budget as guest memories.
    pub fn define_memory(&mut self, min_pages: u32, max: Option<u32>) -> Result<Memory, Trap> {
        self.alloc_memory(&Limits {
            min: min_pages,
            max,
        })
    }

    /// The signature of a function entity.
    pub(crate) fn func_type(&self, func: Func) -> &FuncType {
        match &self.funcs[func.0 as usize] {
            FuncInst::Wasm { instance, func } => {
                let data = &self.instances[*instance as usize];
                let module = &data.module.module;
                let type_index = module.func_types[*func as usize] as usize;
                &module.types[type_index]
            }
            FuncInst::Host { ty, .. } => ty,
        }
    }

    /// A function entity's signature (public read for hosts).
    pub fn func_type_of(&self, func: Func) -> &FuncType {
        self.func_type(func)
    }

    /// The current size of a memory in pages.
    pub fn memory_pages(&self, memory: Memory) -> u32 {
        (self.memories[memory.0 as usize].data.len() / WASM_PAGE_SIZE) as u32
    }

    /// The declared maximum of a memory, if any.
    pub fn memory_max(&self, memory: Memory) -> Option<u32> {
        self.memories[memory.0 as usize].max
    }

    /// Reads memory bytes (None when the range is out of bounds).
    pub fn memory_read(&self, memory: Memory, offset: usize, len: usize) -> Option<&[u8]> {
        let data = &self.memories[memory.0 as usize].data;
        let end = offset.checked_add(len)?;
        data.get(offset..end)
    }

    /// Writes memory bytes; `false` when the range is out of bounds.
    /// Host/test surface: guest stores go through execution.
    pub fn memory_write(&mut self, memory: Memory, offset: usize, bytes: &[u8]) -> bool {
        let data = &mut self.memories[memory.0 as usize].data;
        let Some(end) = offset.checked_add(bytes.len()) else {
            return false;
        };
        if end > data.len() {
            return false;
        }
        data[offset..end].copy_from_slice(bytes);
        true
    }

    /// The current element count of a table.
    pub fn table_size(&self, table: Table) -> u32 {
        self.tables[table.0 as usize].elements.len() as u32
    }

    /// A global's current value.
    pub fn global_get(&self, global: Global) -> Val {
        self.globals[global.0 as usize].value
    }

    /// A global's type.
    pub fn global_type_of(&self, global: Global) -> GlobalType {
        self.globals[global.0 as usize].ty
    }

    /// A table entity's element (None = uninitialized).
    pub(crate) fn table_element(&self, table: Table, index: u32) -> Option<Func> {
        self.tables[table.0 as usize]
            .elements
            .get(index as usize)
            .copied()
            .flatten()
    }

    /// Places a function in a table slot (element segment
    /// initialization; bounds were checked by the caller).
    pub(crate) fn set_table_element(&mut self, table: Table, index: u32, func: Func) {
        let slot = &mut self.tables[table.0 as usize].elements[index as usize];
        *slot = Some(func);
    }

    /// A function handle from an instance's function index space
    /// (the start-function entry point).
    pub(crate) fn instance_func(&self, instance: Instance, index: u32) -> u32 {
        self.instances[instance.0 as usize].func_addrs[index as usize]
    }

    /// A table's declared maximum, if any.
    pub(crate) fn table_max(&self, table: Table) -> Option<u32> {
        self.tables[table.0 as usize].max
    }

    /// Grows a memory by `delta` pages (DIALECT.md §3: growth returns
    /// the OLD size on success, −1 on refusal — never a trap; grown
    /// pages are zero-filled). Refusals: the spec ceiling, the
    /// declared maximum, the store budget.
    pub(crate) fn memory_grow(&mut self, memory: Memory, delta: u32) -> Result<u32, u32> {
        let inst = &self.memories[memory.0 as usize];
        let current = (inst.data.len() / WASM_PAGE_SIZE) as u32;
        let Some(new_pages) = current.checked_add(delta) else {
            return Err(current);
        };
        if new_pages > WASM_MAX_PAGES {
            return Err(current);
        }
        if inst.max.is_some_and(|max| new_pages > max) {
            return Err(current);
        }
        if delta > self.limits.memory_pages.saturating_sub(self.total_pages) {
            return Err(current);
        }
        let inst = &mut self.memories[memory.0 as usize];
        let bytes = (new_pages as usize)
            .checked_mul(WASM_PAGE_SIZE)
            .ok_or(current)?;
        inst.data
            .try_reserve_exact(bytes - inst.data.len())
            .map_err(|_| current)?;
        inst.data.resize(bytes, 0);
        self.total_pages += delta;
        Ok(current)
    }

    /// Allocates an own memory of `limits` (import matching already
    /// happened; this is the module's own definition).
    pub(crate) fn alloc_memory(&mut self, limits: &Limits) -> Result<Memory, Trap> {
        let pages = limits.min;
        if pages > WASM_MAX_PAGES
            || limits.max.is_some_and(|m| m < pages || m > WASM_MAX_PAGES)
            || pages > self.limits.memory_pages.saturating_sub(self.total_pages)
        {
            // The store budget is the host's dial (DIALECT.md §4); a
            // module over it refuses typed at instantiation.
            return Err(Trap::Exhaustion(ExhaustionKind::MemoryPages));
        }
        let failure = || Trap::Exhaustion(ExhaustionKind::MemoryPages);
        let size = (pages as usize)
            .checked_mul(WASM_PAGE_SIZE)
            .ok_or_else(failure)?;
        let mut data = Vec::new();
        data.try_reserve_exact(size).map_err(|_| failure())?;
        data.resize(size, 0);
        let handle = Memory(self.memories.len() as u32);
        self.memories.push(MemoryInst {
            data,
            max: limits.max,
        });
        self.total_pages += pages;
        Ok(handle)
    }

    /// Allocates an own table of `limits` (uninitialized elements —
    /// the 1.0 initial state).
    pub(crate) fn alloc_table(&mut self, limits: &Limits) -> Result<Table, Trap> {
        if limits.min > self.limits.table_elems || limits.max.is_some_and(|m| m < limits.min) {
            return Err(Trap::Exhaustion(ExhaustionKind::TableElems));
        }
        let mut elements = Vec::new();
        elements
            .try_reserve_exact(limits.min as usize)
            .map_err(|_| Trap::Exhaustion(ExhaustionKind::TableElems))?;
        elements.resize(limits.min as usize, None);
        let handle = Table(self.tables.len() as u32);
        self.tables.push(TableInst {
            elements,
            max: limits.max,
        });
        Ok(handle)
    }

    /// Allocates an own global with its initializer value.
    pub(crate) fn alloc_global(&mut self, ty: GlobalType, value: Val) -> Global {
        let handle = Global(self.globals.len() as u32);
        self.globals.push(GlobalInst { value, ty });
        handle
    }
}

/// A function handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Func(pub(crate) u32);

/// A table handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Table(pub(crate) u32);

/// A memory handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory(pub(crate) u32);

/// A global handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Global(pub(crate) u32);

/// An instance handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instance(pub(crate) u32);

/// An external value: the currency of imports and exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extern {
    /// A function.
    Func(Func),
    /// A table.
    Table(Table),
    /// A memory.
    Memory(Memory),
    /// A global.
    Global(Global),
}

/// The typed resource-exhaustion causes (DIALECT.md §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExhaustionKind {
    /// The call-depth limit.
    CallDepth,
    /// The value-stack limit.
    ValueStack,
    /// The store's total memory-page budget.
    MemoryPages,
    /// The per-table element limit.
    TableElems,
}

impl std::fmt::Display for ExhaustionKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            // Both stack kinds are the corpus's stack-exhaustion
            // class (DIALECT.md §4).
            ExhaustionKind::CallDepth | ExhaustionKind::ValueStack => {
                f.write_str("call stack exhausted")
            }
            ExhaustionKind::MemoryPages => f.write_str("memory pages exhausted"),
            ExhaustionKind::TableElems => f.write_str("table elements exhausted"),
        }
    }
}

#[test]
fn host_limits_refuse_without_consuming_handles_or_pages() {
    let mut store = Store::new(StoreLimits {
        memory_pages: 1,
        table_elems: 1,
        ..Default::default()
    });
    assert!(store.define_memory(1, Some(0)).is_err());
    let first = store.define_memory(1, None).unwrap();
    assert_eq!(first.0, 0);
    assert!(matches!(
        store.define_memory(1, None),
        Err(Trap::Exhaustion(ExhaustionKind::MemoryPages))
    ));
    assert_eq!(store.memory_pages(first), 1);
    assert_eq!(store.total_pages, 1);
    assert_eq!(store.memories.len(), 1);
    assert!(store.define_table(1, Some(0)).is_err());
    assert!(matches!(
        store.define_table(2, None),
        Err(Trap::Exhaustion(ExhaustionKind::TableElems))
    ));
    assert_eq!(store.define_table(1, None).unwrap().0, 0);
}
