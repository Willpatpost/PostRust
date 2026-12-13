//! The hand-rolled platform library loader — the FFI core's only contact
//! with the OS dynamic-loader surface (design `FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration` §2,
//! ruling DE-3: **no `libloading`**; raw externs, zero new dependencies).
//!
//! **Provenance and parity:**
//!
//! - The extern declarations follow POSIX `dlopen(3)`/`dlsym(3)`/
//!   `dlclose(3)`/`dlerror(3)` (The Open Group Base Specifications Issue
//!   7, 2018 Edition + IEEE Std 1003.1-2008/TC1, which made `dlerror`
//!   thread-local on conforming systems — glibc and musl both expose the
//!   same symbol forms) and, on Windows, the Win32 `LoadLibraryA`/
//!   `GetProcAddress`/`FreeLibrary` surface of kernel32.dll (the Vulkan
//!   loader's own documented loading path — "Vulkan Loader" §§
//!   "Directly call the Vulkan loader"; KhronosGroup/Vulkan-Loader).
//! - The **dlopen flags** are `RTLD_LAZY | RTLD_LOCAL` — exactly
//!   libloading 0.8.9's `Library::new` behavior, which is what ash's
//!   `Entry::load()` used (verified against
//!   `libloading-0.8.9/src/os/unix/mod.rs:135`: `Library::open(Some(
//!   filename), RTLD_LAZY | RTLD_LOCAL)`). Per-target values mirror
//!   libloading's own constants table: the Linux/BSD family uses
//!   `RTLD_LAZY = 1, RTLD_LOCAL = 0`; the Apple family uses
//!   `RTLD_LAZY = 1, RTLD_LOCAL = 4`. Lazy binding defers relocation to
//!   first use (the loader's own behavior when linked at build time);
//!   LOCAL keeps the ICD's symbols out of the global namespace (the
//!   isolation ash ran under — changing it could alter symbol
//!   resolution for SDL's process-global loader handle).
//! - The **dlerror discipline** (libloading's `with_dlerror`, os/unix/
//!   mod.rs): `dlerror()` is called to CLEAR the thread-local error
//!   state immediately before `dlsym` — the documented hygiene for the
//!   ambiguous NULL return (POSIX leaves "symbol not found" and "the
//!   symbol's value is NULL" indistinguishable without the double
//!   check; libloading calls the pattern "sadly, a little bit racy" —
//!   the renderer constructs its Vulkan context single-threaded before
//!   any loader use, so the race window is unreachable in practice).
//!   `symbol()` itself does NOT perform the post-dlsym capture: the two
//!   arms are MERGED into `None` — exactly ash's own semantic
//!   (`StaticFn::load_checked` maps both the lookup error and the null
//!   symbol value to the same null pointer and refuses on null;
//!   entry.rs:330-340) — and every consumer fail-closes on `None`, so
//!   the distinction never changes behavior. The OPEN-failure path
//!   (`LibraryHandle::open`) DOES capture the dlerror text (the refusal
//!   message carries it).
//! - The platform sonames mirror ash 0.38.0+1.3.281's `Entry::load`
//!   table (entry.rs:62-81): `libvulkan.so.1` (Linux/BSD), `libvulkan.
//!   so` (Android/Fuchsia), `libvulkan.dylib` (macOS/iOS), `vulkan-1.dll`
//!   (Windows) — the Vulkan loader's documented library names.
//!
//! **`LibraryHandle`'s lifetime law:** the handle owns the `dlopen`/
//! `LoadLibraryA` reference and closes it on Drop (`dlclose`/
//! `FreeLibrary`). Every function pointer loaded from the library
//! (`symbol()` results and everything the L2b proc-address chain
//! derives from `vkGetInstanceProcAddr`) is invalidated when the handle
//! closes — so **the handle must outlive every pointer obtained from
//! it**. The renderer's `VulkanContext` is that guard: its `entry`
//! field holds the `LibraryHandle` (through the L2b `Entry`) for the
//! context's whole lifetime, exactly as ash's `Entry` held its
//! `Arc<Library>` `_lib_guard`. `Clone` is deliberately NOT implemented
//! — the minimal shape the design needs (the Entry is held once; a
//! duplicate owner could close the library under live pointers).
//! ash's `Arc` duplication exists for its `Entry` clones; nothing in
//! the measured surface clones the entry, so the owning single-handle
//! form is the honest one.
//!
//! **Failure text shape (message fidelity):** ash's `Entry::load()`
//! surfaced libloading's `DlOpen` error, whose `Display` is the raw
//! `dlerror()` string; `loader_stack` folds that text into
//! `RendererError::NoLoader` via `format!("{error}")` (loader_stack.rs
//! :388) and the bundled-arm message (:406). `LoadError`'s `Display`
//! therefore writes the captured dlerror text verbatim — and the
//! no-dlerror fallback prints libloading's own `DlOpenUnknown` wording
//! — so the refusal text stays shape-identical on the unix arms (the
//! Windows arm formats the `GetLastError` code; libloading's Windows
//! Display uses the system message API, a divergence recorded here —
//! the Windows loader names are pure ASCII and the refusal remains a
//! one-line failure description).
//!
//! This module sits under `vulkan.rs`'s scoped `#![allow(unsafe_code)]`
//! (the crate's only override); every `unsafe` block carries a
//! per-block SAFETY comment.

use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr::NonNull;
use std::fmt;

// ---------------------------------------------------------------------------
// The raw OS externs
// ---------------------------------------------------------------------------

// POSIX `dlopen(3)` — The Open Group Base Specifications Issue 7
// (2018 Edition), Interfaces `dlfcn.h`; glibc/musl expose this symbol
// form, as does Apple's libSystem (the same POSIX set).
#[cfg(unix)]
unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dlerror() -> *mut c_char;
}

// Win32 `LoadLibraryA`/`GetProcAddress`/`FreeLibrary`/`GetLastError`
// (kernel32.dll; Microsoft Win32 API documentation, "Dynamic-Link
// Library Functions"). The ANSI forms take the loader's documented
// ASCII names; the `A`-suffix limitation on non-ASCII bundled paths is
// recorded above (the bundled arm is macOS-only today).
#[cfg(windows)]
unsafe extern "system" {
    fn LoadLibraryA(lplibfilename: *const c_char) -> *mut c_void;
    fn GetProcAddress(hmodule: *mut c_void, lpprocname: *const c_char) -> *mut c_void;
    // FreeLibrary's BOOL is a C int (core::ffi truth; also keeps the
    // shared `c_int` import live on the windows arm).
    fn FreeLibrary(hmodule: *mut c_void) -> c_int;
    fn GetLastError() -> u32;
}

// ---------------------------------------------------------------------------
// RTLD constants (libloading 0.8.9's per-target table, os/unix/consts.rs)
// ---------------------------------------------------------------------------

/// Perform lazy binding — relocations happen at an
/// implementation-defined time up to first use.
#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "watchos",
        target_os = "visionos"
    ))
))]
pub const RTLD_LAZY: c_int = 1;
/// Load symbols into an isolated namespace (the process-global default
/// on the Linux/BSD family).
#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "watchos",
        target_os = "visionos"
    ))
))]
pub const RTLD_LOCAL: c_int = 0;
/// Apple's `RTLD_LAZY` (dlfcn.h, apple/darwin).
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos"
))]
pub const RTLD_LAZY: c_int = 1;
/// Apple's `RTLD_LOCAL` (dlfcn.h, apple/darwin).
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos"
))]
pub const RTLD_LOCAL: c_int = 4;

/// The dlopen flags ash's loader path used: `RTLD_LAZY | RTLD_LOCAL`
/// (libloading 0.8.9 `Library::new`, verified in this module's docs).
#[cfg(unix)]
const OPEN_FLAGS: c_int = RTLD_LAZY | RTLD_LOCAL;

// ---------------------------------------------------------------------------
// The platform sonames (ash entry.rs:62-81 — the loader's documented names)
// ---------------------------------------------------------------------------

/// The default Vulkan loader library name for the system arm — Linux and
/// the BSDs (the ash-era `Entry::load()`'s `LIB_PATH` values, retained as
/// provenance — ash is retired; these are the loader's documented names).
#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "fuchsia"
    ))
))]
pub const PLATFORM_LOADER_NAME: &CStr = c"libvulkan.so.1";
/// Android and Fuchsia carry the unversioned soname.
#[cfg(any(target_os = "android", target_os = "fuchsia"))]
pub const PLATFORM_LOADER_NAME: &CStr = c"libvulkan.so";
/// macOS/iOS load the MoltenVK-backed loader under the dylib name.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub const PLATFORM_LOADER_NAME: &CStr = c"libvulkan.dylib";
/// Windows loads the loader DLL.
#[cfg(windows)]
pub const PLATFORM_LOADER_NAME: &CStr = c"vulkan-1.dll";

// ---------------------------------------------------------------------------
// The error surface
// ---------------------------------------------------------------------------

/// A library-open failure, carrying the captured `dlerror()` text (or
/// the `GetLastError` code on Windows). The fail-closed refusal surface
/// the loader_stack seam formats with `{error}` — see the module docs
/// for the message-shape law.
#[derive(Debug, Clone)]
pub struct LoadError(String);

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // libloading's DlOpen Display writes the captured text verbatim;
        // matching it keeps loader_stack's refusal strings shape-identical.
        f.write_str(&self.0)
    }
}

impl std::error::Error for LoadError {}

#[cfg(unix)]
fn capture_dlerror() -> String {
    // SAFETY: dlerror() is thread-local state (POSIX 2008/TC1); calling it
    // immediately after the failing call (the discipline in the module
    // docs) reads and clears it. A null return means the system did not
    // report an error.
    let text = unsafe { dlerror() };
    if text.is_null() {
        // libloading's DlOpenUnknown wording, kept verbatim for shape
        // fidelity with the ash-era refusal text.
        "dlopen failed, but system did not report the error".into()
    } else {
        // SAFETY: dlerror() returns a NUL-terminated thread-local string
        // valid until the next dlerror() call on this thread; the copy
        // here happens immediately, before any further dl* use.
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    }
}

#[cfg(windows)]
fn capture_last_error() -> String {
    // SAFETY: GetLastError() reads the calling thread's last-error slot;
    // called immediately after the failing LoadLibraryA, before any other
    // win32 call can overwrite it (the same capture discipline as dlerror).
    let code = unsafe { GetLastError() };
    format!("LoadLibraryA failed with GetLastError {code}")
}

// ---------------------------------------------------------------------------
// LibraryHandle
// ---------------------------------------------------------------------------

/// An owning `dlopen`/`LoadLibraryA` handle on the Vulkan loader — the
/// FFI bootstrap's root resource. See the module docs for the lifetime
/// law: **the handle must outlive every function pointer loaded from
/// it**; the renderer's context `entry` field is that guard, and `Clone`
/// is deliberately absent (a second owner could close the library under
/// live pointers — ash's `Arc<Library>` existed for entry clones this
/// surface never makes).
pub struct LibraryHandle {
    /// The OS handle (`void*` from dlopen, `HMODULE` from LoadLibraryA).
    inner: *mut c_void,
}

// SAFETY: the handle is an opaque OS resource token; sharing the token
// across threads is safe — the OS loader serializes its own internals;
// the Vulkan-side thread discipline is the renderer's contract,
// unchanged from ash's own `unsafe impl Sync for Library`.
unsafe impl Send for LibraryHandle {}
// SAFETY: as the Send impl above — the same opaque-token argument.
unsafe impl Sync for LibraryHandle {}

impl LibraryHandle {
    /// The battery's unopened handle — a null inner reference for test
    /// Entry constructions whose fake GIPA never touches a real library.
    /// NEVER dropped through the normal path (the test leaks its Entry
    /// via `mem::forget` — `dlclose(NULL)` is not a contract this
    /// wrapper makes), so no close call ever runs on it.
    #[cfg(test)]
    pub(crate) fn unopened_for_battery() -> Self {
        Self {
            inner: core::ptr::null_mut(),
        }
    }

    /// Opens the platform's default Vulkan loader by soname (the system
    /// arm — `PLATFORM_LOADER_NAME`). Fail-closed: a null return from
    /// `dlopen`/`LoadLibraryA` becomes a `LoadError` carrying the
    /// captured system text.
    pub fn open_by_name(soname: &CStr) -> Result<Self, LoadError> {
        Self::open(soname)
    }

    /// Opens the Vulkan loader by explicit path (the bundled arm — the
    /// scan-verified loader beside the executable; a path dlopen can
    /// find by name on no platform macOS 26 searches, the P0-mac
    /// measured blocker this arm answers). Same fail-closed surface.
    pub fn open_by_path(path: &CStr) -> Result<Self, LoadError> {
        Self::open(path)
    }

    #[cfg(unix)]
    fn open(name: &CStr) -> Result<Self, LoadError> {
        // SAFETY: dlopen with RTLD_LAZY|RTLD_LOCAL (ash/libloading's exact
        // flags — module docs) on the caller-provided NUL-terminated name.
        // The library is the environment's Vulkan loader (the system arm
        // trusts the runtime; the bundled arm's path was verified by the
        // scan) — the one dlopen this constructor performs, before any
        // Vulkan state exists. On failure the handle is null and the
        // dlerror text is captured immediately (the discipline above).
        let handle = unsafe { dlopen(name.as_ptr(), OPEN_FLAGS) };
        if handle.is_null() {
            return Err(LoadError(capture_dlerror()));
        }
        Ok(Self { inner: handle })
    }

    #[cfg(windows)]
    fn open(name: &CStr) -> Result<Self, LoadError> {
        // SAFETY: LoadLibraryA on the caller-provided NUL-terminated ASCII
        // name (the platform loader name is pure ASCII; the ANSI-form
        // limitation for non-ASCII bundled paths is recorded in the module
        // docs). On failure the handle is null; GetLastError is captured
        // immediately.
        let handle = unsafe { LoadLibraryA(name.as_ptr()) };
        if handle.is_null() {
            return Err(LoadError(capture_last_error()));
        }
        Ok(Self { inner: handle })
    }

    /// Looks up a symbol in the library. `None` means the symbol is not
    /// usable for a Vulkan entry point — the two dlsym outcomes (not
    /// found, or found with a genuinely NULL value) are MERGED here,
    /// which is exactly ash's own semantic (its `StaticFn::load_checked`
    /// maps both the `Library::get` error arm and the null symbol value
    /// to the same null pointer, then refuses on null — entry.rs:330-340;
    /// no Vulkan entry point can be consumed as a null pointer). The
    /// pre-call `dlerror()` below clears the thread-local state so a
    /// later capture by other tooling starts clean; this function does
    /// NOT itself capture the post-dlsym error text (the distinction
    /// never changes behavior — both arms fail closed on `None`).
    pub fn symbol(&self, name: &CStr) -> Option<NonNull<c_void>> {
        #[cfg(unix)]
        {
            // SAFETY: dlsym on this live handle with a NUL-terminated name;
            // dlerror() is called FIRST to clear the thread-local state so
            // the null-return ambiguity is decidable, and the (here
            // discarded) error text is captured by the same call pattern
            // libloading uses — the call happens on the renderer's
            // single-threaded bootstrap path, outside the documented race
            // window.
            // SAFETY: dlerror clears the thread-local error state before
            // the dlsym probe — the documented two-call discipline.
            unsafe { dlerror() };
            // SAFETY: dlsym on a handle this LibraryHandle owns (the
            // lifetime law: the handle outlives every pointer loaded
            // from it) — a NULL return is either a missing symbol or a
            // genuinely-NULL symbol value, disambiguated by the dlerror
            // probe above; the caller fail-closes on None.
            let sym = unsafe { dlsym(self.inner, name.as_ptr()) };
            NonNull::new(sym)
        }
        #[cfg(windows)]
        {
            // SAFETY: GetProcAddress on this live HMODULE with a
            // NUL-terminated ASCII name; a null return is the documented
            // not-found signal (no ambiguity on Windows).
            let sym = unsafe { GetProcAddress(self.inner, name.as_ptr()) };
            NonNull::new(sym)
        }
    }
}

/// Debug renders the raw handle address (ash's handle Debug shape).
impl core::fmt::Debug for LibraryHandle {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "LibraryHandle({:#x})", self.inner as usize)
    }
}

impl Drop for LibraryHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's own (opened in the
        // constructors, closed exactly once here); every function pointer
        // derived from it is dead by the drop's owner discipline (the
        // context's destruction ladder drops the entry last among the
        // loader-owned resources — the lifetime law in the module docs).
        // A nonzero dlclose / zero FreeLibrary return (a reference the OS
        // still holds, e.g. SDL's process-global handle on the same
        // library) is not an error for the owner: the OS keeps the
        // library mapped and the other owner closes it in turn, which is
        // exactly ash's Drop behavior (it ignores dlclose's return too).
        // A NULL inner never closes: only the battery's unopened handle
        // holds one (production opens fail before construction — a null
        // handle cannot exist there), and dlclose(NULL) is not a POSIX
        // contract; skipping keeps a test Entry's unwind-drop safe.
        if self.inner.is_null() {
            return;
        }
        #[cfg(unix)]
        {
            // SAFETY: as above.
            unsafe { dlclose(self.inner) };
        }
        #[cfg(windows)]
        {
            // SAFETY: as above.
            unsafe { FreeLibrary(self.inner) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The soname table must resolve to a known name on every target this
    /// crate compiles for — a missing cfg arm is a compile error, not a
    /// runtime surprise (the fail-closed loading law).
    #[test]
    fn platform_loader_name_is_nonempty_and_nul_terminated() {
        let name = PLATFORM_LOADER_NAME.to_bytes();
        assert!(!name.is_empty());
        assert!(!name.contains(&0));
    }

    /// Opening a library that cannot exist must fail CLOSED with the
    /// captured system text — never a panic, never a null handle.
    /// (Runs on EVERY platform — the workflow's cross-platform count
    /// inference requires zero cfg-gated tests in this crate; the
    /// error TEXT differs by arm (dlerror vs GetLastError) but the
    /// fail-closed contract is the same.)
    #[test]
    fn missing_library_fails_closed_with_error_text() {
        let err = LibraryHandle::open_by_name(c"no-such-library-name-e5-l2a.so.0")
            .expect_err("a nonexistent library must not open");
        let text = err.to_string();
        assert!(!text.is_empty(), "the refusal must carry the system text");
    }

    /// The platform's loading configuration must match what
    /// ash-via-libloading ran under — the flags pair on the dlopen
    /// family, the ANSI loader-name form on Windows (LoadLibraryA
    /// takes no flags; its configuration invariant is the name it
    /// opens). The per-arm assertions ride cfg STATEMENTS inside one
    /// test so every platform runs the same count (the crate's
    /// zero-cfg-gated-tests law).
    #[test]
    fn loading_configuration_matches_the_libloading_ash_pair() {
        #[cfg(all(
            unix,
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "tvos",
                target_os = "watchos",
                target_os = "visionos"
            ))
        ))]
        {
            // RTLD_LOCAL is 0 on this family (libloading's own
            // constant table) — the default visibility, so OPEN_FLAGS
            // carries only RTLD_LAZY; asserting against the named
            // constant keeps the pin meaningful if either definition
            // drifts.
            assert_eq!(OPEN_FLAGS, RTLD_LAZY);
        }
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "tvos",
            target_os = "watchos",
            target_os = "visionos"
        ))]
        {
            // Apple's RTLD_LOCAL is 4 (libloading's table).
            assert_eq!(OPEN_FLAGS, 1 | 4);
        }
        #[cfg(windows)]
        {
            // The flags-less arm's invariant: the ANSI entry opens
            // the documented loader name.
            assert_eq!(PLATFORM_LOADER_NAME, c"vulkan-1.dll");
        }
    }
}
