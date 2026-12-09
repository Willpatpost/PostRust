//! The hand-rolled Vulkan FFI core (design `depelim-e5-design.md` §2,
//! ruling DE-3) — the ash-replacement seam's data layer.
//!
//! - [`platform`] — the hand-rolled library loader (`dlopen`/
//!   `LoadLibraryA` raw externs, zero new dependencies; the DE-3 law).
//! - [`types`] — the Khronos registry transcription (§4): the `repr(C)`
//!   type closure of the measured 99-command call surface, pinned at
//!   registry tag v1.3.281, cross-checked against ash 0.38.0+1.3.281
//!   (never transcribed from it).
//!
//! The function-pointer tables and the Entry/Instance/Device wrappers
//! (design §3/§6) land in the follow-up phase (`tables.rs`,
//! `wrappers.rs`); the ABI parity battery lives in the `abi` test
//! module. This tree sits under `vulkan.rs`'s scoped
//! `#![allow(unsafe_code)]` — the crate's only override — with per-block
//! SAFETY comments throughout.

// INERT-PHASE ALLOW, dated 2026-12-09 (E-5 L2a): this module lands
// BEFORE its consumers — `tables.rs`/`wrappers.rs` (L2b) and the
// module-by-module consumer migration (L3..) are the declared readers
// of this surface, so `dead_code` fires on the not-yet-consumed
// fraction today. COLLAPSE LAW: every landing that consumes types
// re-runs clippy WITHOUT this allow first; it is removed the moment
// the unconsumed remainder is empty, and it MUST NOT survive the
// final ash-removal landing (any item still unconsumed there is dead
// by the census discipline and gets deleted, not allowed). Never
// extended to per-item hollow allows.
#![allow(dead_code)]

pub(crate) mod platform;
pub(crate) mod types;

#[cfg(test)]
mod abi;
