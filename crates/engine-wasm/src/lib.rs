//! The house WebAssembly interpreter (Wave-2a, the scripting ladder's
//! ruled mechanism: FUTURE-DEPS-AT-SCALE.md ruling 1 — hand-rolled, pure
//! safe Rust, `wasmi` never a dependency, the whole crate permanently
//! ZERO-dependency).
//!
//! The dialect is **WebAssembly 1.0 (MVP), binary format only**. The
//! complete contract — the admitted surface, every refused proposal with
//! its typed refusal kind, the deterministic NaN and resource-accounting
//! choices at observable host boundaries, and the four DISTINCT failure
//! stages — is [`DIALECT.md`](../DIALECT.md) at this crate's root. That
//! table precedes the code and the tests cite it; nothing outside the
//! admitted surface executes, and every refusal is typed, never a panic
//! and never silent misbehavior.
//!
//! # The four failure stages
//!
//! Decoding produces the module structure or a decode refusal (malformed
//! binaries and unsupported proposals, DIALECT.md §5); validation
//! type-checks it (value/control stacks, indices, constant expressions);
//! instantiation links imports, allocates store entities, initializes
//! segments and runs the start function, or refuses typed; invocation
//! runs instructions and either yields values or traps — traps are the
//! spec's runtime failures plus the typed resource exhaustion of
//! DIALECT.md §4, and they unwind the invocation atomically.
//!
//! # Determinism
//!
//! Identical bytes, store limits and inputs produce bit-identical
//! execution on every platform: MVP float semantics are exactly
//! specified (no libm on any path), every NaN-producing operation
//! yields the canonical positive quiet NaN (the spec permits any `nans`
//! element; the house pins the canonical one), and there is no hash
//! map or ambient state on any execution path. See DIALECT.md §3 for
//! the full record against the specification and the engine's
//! finite-input policy.

#[cfg(test)]
pub(crate) mod testkit;

pub mod decode;
pub mod instr;
pub mod types;
pub mod validate;

pub use decode::{DecodeError, Module};
pub use validate::{ModuleError, ValidModule, ValidateError};

pub use instr::{BlockType, Instruction, MemArg};
pub use types::{
    FuncType, GlobalType, Limits, MemoryType, Mutability, TableElemType, TableType, Val, ValType,
    WASM_MAX_PAGES, WASM_PAGE_SIZE,
};
