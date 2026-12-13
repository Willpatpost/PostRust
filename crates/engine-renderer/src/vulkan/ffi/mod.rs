//! The hand-rolled Vulkan FFI core (design `FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration` §2,
//! ruling DE-3) — the ash-replacement seam's data layer.
//!
//! - [`platform`] — the hand-rolled library loader (`dlopen`/
//!   `LoadLibraryA` raw externs, zero new dependencies; the DE-3 law).
//! - [`types`] — the Khronos registry transcription (§4): the `repr(C)`
//!   type closure of the measured 99-command call surface, pinned at
//!   registry tag v1.3.281, cross-checked against ash 0.38.0+1.3.281
//!   (never transcribed from it).
//! - [`tables`] — the function-pointer tables (§3): Entry/Instance/Device/
//!   Surface/Swapchain/DebugUtils, fail-closed loaders over the resolver
//!   seam (the SwapchainTable landed at L3f — design §5's deferred loader).
//! - [`wrappers`] — the Entry/Instance/Device wrappers + the three extension
//!   loaders (§5-§6: Surface, Swapchain, DebugUtils): the thin owned
//!   surfaces the creation path and the migrated consumers ride.
//!
//! The ABI parity battery lives in the `abi` test module. This tree sits
//! under `vulkan.rs`'s scoped `#![allow(unsafe_code)]` — the crate's only
//! override — with per-block SAFETY comments throughout.

// INERT-PHASE ALLOW, dated 2026-12-09 (E-5 L2a), REFRESHED 2026-12-09
// (E-5 L2b): this module lands BEFORE its consumers — the L2b tables/
// wrappers consume the bootstrap + creation-path fraction; the module-by-
// module consumer migration (L3..) is the declared reader of the rest, so
// `dead_code` still fires on the not-yet-consumed fraction (the L3-phase
// device-command table fields, the unconsumed transcription types).
// COLLAPSE LAW: every landing that consumes types re-runs clippy WITHOUT
// this allow first; it is removed the moment the unconsumed remainder is
// empty, and it MUST NOT survive the final ash-removal landing (any item
// still unconsumed there is dead by the census discipline and gets
// deleted, not allowed). Never extended to per-item hollow allows.

// INERT-PHASE ALLOW, dated 2026-12-09 (E-5 L2a; AUDITED at the L3f
// review — the seam audit's seventh finding): the allow MASKED one
// genuinely dead method (Entry::instance_proc_addr — deleted, zero
// callers; the review's lesson: the allow must be AUDITED at every
// landing, not just collapsed at the end). The remaining masked set is
// the legitimate not-yet-consumed surface (verified by the masking
// test: the instance-table fields awaiting the resources/textures
// landings + the battery-only constants) — CLOSED at the final removal
// (every consumer landed; the allow retired with the battery). This module lands

pub(crate) mod platform;
pub(crate) mod signatures;
pub(crate) mod tables;
pub(crate) mod types;
pub(crate) mod wrappers;
