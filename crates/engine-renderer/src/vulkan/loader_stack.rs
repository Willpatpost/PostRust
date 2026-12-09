//! The Vulkan runtime loader stack — the acquisition of the Vulkan
//! loader before any Vulkan state exists (pp2m, the platform-parity
//! campaign's P2 ruling; the recorded trade lives in
//! `docs/engineering-excellence/DECISION-P2-macos-runtime-stack.md`).
//!
//! **STATE:** RATIFIED (the owner directive
//! `OWNER-DIRECTIVE-2026-12-03-PP1L-HOLD-PP2M-RATIFY.md`, the
//! pp2m decision's §10 points all ruled). The module is declared
//! in `vulkan.rs`, the context seam is one call
//! (`super::loader_stack::open()?`), and the witness battery below
//! was RED against the pre-change stubs before the three decision
//! cores were filled (the measured red-first baseline).
//!
//! ONE concern (AGENTS.md priority 2): everything between "renderer
//! construction" and "a live hand-rolled `ffi::Entry`" — the detection of a
//! bundled stack beside the executable, the self-configuration, the
//! fail-closed refusals, and the opening of BOTH loader entry points
//! (our `ffi::Entry` and SDL's `SDL_Vulkan_LoadLibrary` handle). The
//! ordering contract the context seam used to carry — SDL must hold
//! the loader open before the window's `vulkan_instance_extensions`
//! query — moves here with the code it governs.
//!
//! # Why this module exists (the measured macOS blocker)
//!
//! The release executables are self-contained on every platform
//! (ALPHA-PORTABLE: `ldd` = the libc family on Linux, Apple
//! frameworks only on macOS) — the ONE external runtime need is the
//! Vulkan loader plus an ICD. Windows and Linux machines with a
//! Vulkan driver carry the loader in the platform's default search
//! (the driver / Mesa install provides it). macOS has NO in-box
//! loader, and macOS 26 does not search `/usr/local/lib` either (the
//! P0-mac GUI addendum's measured blocker: every GUI launch needed
//! `DYLD_FALLBACK_LIBRARY_PATH=/usr/local/lib` — an env var a
//! double-clicked portable alpha cannot rely on). The ruling (a1,
//! bundle + self-configure): the distributed macOS directory ships
//! the loader dylib + the MoltenVK dylib + the ICD manifest beside
//! the executable, and THIS module loads that loader BY EXPLICIT
//! PATH (dlopen by name cannot find a file beside the executable on
//! any platform) and points the loader at the bundled manifest
//! through `VK_ICD_FILENAMES` before the loader constructs anything.
//!
//! # The activation gate (cfg discipline)
//!
//! The bundled stack is a macOS-only packaging shape:
//! [`BUNDLED_STACK_ACTIVATION`] is the module's single cfg surface —
//! `true` only on `target_os = "macos"`. Every other platform
//! compiles and clippy-checks the whole module (the SHELL-15 lesson:
//! cfg-hidden warning classes land unreviewed) but can never
//! activate: the decision core takes the gate as a plain `bool`, and
//! with it false [`plan`] returns [`StackPlan::System`] for every
//! scan — the system-loader path those platforms always had,
//! unchanged (witnessed:
//! `the_bundled_activation_never_fires_off_macos`).
//!
//! # The decision core (pure, Linux-testable)
//!
//! [`scan_bundled_layout`], [`plan`] and [`no_stack_refusal`] are
//! platform-independent and side-effect-free (fs reads and pure
//! construction only). The pod cannot EXECUTE macOS code, so the
//! witness battery drives them with a temp fake bundled layout and
//! an injected environment value. The platform-real arms — actually
//! dlopen'ing the bundled dylibs — are the owner-MacBook
//! verification legs named in the decision doc (no CI runner
//! carries a Vulkan loader to bundle, and the repo never commits
//! dylibs: the bundle is assembled owner-side at packaging time per
//! §1e).
//!
//! # The recorded precedence (an explicit user env wins)
//!
//! When `VK_ICD_FILENAMES` is already set, the bundled manifest is
//! NOT written over it: the explicit user value wins. The owner's
//! own differential-driver testing on the MacBook (MoltenVK against
//! the second Metal-backed ICD) is exactly this workflow, and a
//! distributed alpha has no user env — so the bundled stack applies
//! precisely where it must. A set-but-empty value is an explicit
//! user choice and also wins.
//!
//! # Fail-closed refusals
//!
//! A bundled layout that is INCOMPLETE (named files missing) or
//! whose manifest is CORRUPT (unreadable, oversized, no usable
//! `library_path`, or a `library_path` resolving to no file) refuses
//! construction TYPED through [`RendererError::NoLoader`] — never a
//! silent fall-back to the system loader, which would hide a
//! packaging error behind a confusing no-device refusal at instance
//! time. The no-stack refusal (bundle absent + the by-name system
//! load failed) names both remedies.

use std::ffi::{CStr, CString, OsStr};
use std::path::{Path, PathBuf};

use super::ffi::platform::PLATFORM_LOADER_NAME;
use super::ffi::wrappers::{Entry, EntryError};

use super::RendererError;

/// The environment variable the Vulkan loader reads for explicit
/// ICD manifests (the loader's documented override). On Unix the
/// value is a colon-separated list of manifest paths; this module
/// writes exactly one absolute path.
const ICD_FILENAMES_ENV: &str = "VK_ICD_FILENAMES";

/// The bundled Vulkan loader's file name — the Vulkan-Loader
/// project's canonical macOS name (what the SDK installs at
/// `/usr/local/lib`; loaded BY EXPLICIT PATH because no platform's
/// by-name dlopen search covers the executable's own directory, and
/// macOS 26 covers neither that nor `/usr/local/lib`).
const BUNDLED_LOADER_NAME: &str = "libvulkan.1.dylib";

/// The bundled ICD runtime's file name — MoltenVK's canonical dylib
/// name (the manifest's `library_path` target under the recipe).
const BUNDLED_DRIVER_NAME: &str = "libMoltenVK.dylib";

/// The bundled ICD manifest's file name — MoltenVK's canonical
/// manifest name (what the SDK installs at
/// `/usr/local/share/vulkan/icd.d/`; the recipe writes its own copy
/// whose `library_path` is manifest-relative).
const BUNDLED_MANIFEST_NAME: &str = "MoltenVK_icd.json";

/// The manifest read bound (bytes): a real ICD manifest is a few
/// hundred bytes, so anything larger is not a manifest this recipe
/// would ship — refusing it keeps a corrupt file from setting the
/// memory cost of the pre-flight (bounded by construction, AGENTS.md
/// priorities 3 and 6).
const MANIFEST_READ_BOUND: usize = 8 * 1024;

/// The bundled stack's manifest shape, as the recipe writes it (the
/// SDK's own manifest with a manifest-relative `library_path` so the
/// directory stays relocatable; the loader resolves a relative
/// `library_path` against the manifest's own directory — its
/// documented behavior, which the scan's resolution check mirrors).
#[cfg(test)]
const BUNDLED_MANIFEST_CONTENT: &str = "{\n    \"file_format_version\" : \"1.0.0\",\n    \"ICD\" : {\n        \"library_path\" : \"./libMoltenVK.dylib\",\n        \"api_version\" : \"1.2.357\"\n    }\n}\n";

/// The activation gate — the module's single cfg surface (see the
/// module doc): the bundled stack is a macOS-only packaging shape,
/// so the gate is true exactly on `target_os = "macos"`. Everything
/// downstream reads it as a plain `bool` (the decision core takes it
/// as a parameter, keeping the logic Linux-testable); the gate pair
/// is pinned by the twin witnesses
/// `the_bundled_activation_gate_is_compiled_*`.
#[cfg(target_os = "macos")]
const BUNDLED_STACK_ACTIVATION: bool = true;
#[cfg(not(target_os = "macos"))]
const BUNDLED_STACK_ACTIVATION: bool = false;

/// What the executable-adjacent scan found (the decision core's
/// first input). Plain data: the paths are absolute (joined from the
/// executable's own directory), so a decision carries everything
/// needed to act on it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum LayoutScan {
    /// No bundled file beside the executable — the ordinary
    /// development checkout, and every machine without the bundle.
    Absent,
    /// The complete bundled stack: loader + driver + manifest, the
    /// manifest carrying a usable `library_path` that resolves
    /// against its own directory.
    Complete { loader: PathBuf, manifest: PathBuf },
    /// Some named bundled files exist but not all — a broken package
    /// (`missing` names each absent entry, in the layout's fixed
    /// order).
    Incomplete { missing: Vec<&'static str> },
    /// The manifest exists but is unusable (`problem` names the
    /// exact defect; the refusal message carries the file's path).
    CorruptManifest {
        manifest: PathBuf,
        problem: &'static str,
    },
}

/// The configured stack — the decision core's output. Plain data
/// again: [`open`] turns it into loads and environment writes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StackPlan {
    /// Open the system loader by name — the path every platform
    /// without a bundled stack takes, and the only path non-macOS
    /// platforms ever take (gate or no gate).
    System,
    /// Open the bundled loader by EXPLICIT path. `manifest_to_apply`
    /// is the manifest [`open`] must point the loader at through
    /// `VK_ICD_FILENAMES`; `None` means an explicit user value wins
    /// and the environment is left untouched (the recorded
    /// precedence).
    Bundled {
        loader: PathBuf,
        manifest_to_apply: Option<PathBuf>,
    },
}

/// Scans the executable's own directory for the bundled stack (the
/// a1 layout: loader + driver + manifest, three fixed names). Pure
/// fs — no environment, no unsafe — so the witness battery drives it
/// against a temp layout on every platform.
fn scan_bundled_layout(exe_dir: &Path) -> LayoutScan {
    let loader = exe_dir.join(BUNDLED_LOADER_NAME);
    let driver = exe_dir.join(BUNDLED_DRIVER_NAME);
    let manifest = exe_dir.join(BUNDLED_MANIFEST_NAME);

    // Presence is the layout's fixed order (loader, driver,
    // manifest), so the refusal names missing entries in the order
    // the recipe copies them. `exists` (not `is_file`): a named
    // entry that is not a regular file is PRESENT-but-unusable —
    // the manifest pre-flight classifies it (unreadable) instead of
    // misreporting it as missing, and an unopenable loader lands in
    // the typed bundled-loader-open refusal.
    let present = [
        (BUNDLED_LOADER_NAME, loader.exists()),
        (BUNDLED_DRIVER_NAME, driver.exists()),
        (BUNDLED_MANIFEST_NAME, manifest.exists()),
    ];
    let missing: Vec<&'static str> = present
        .iter()
        .filter(|(_, there)| !there)
        .map(|(name, _)| *name)
        .collect();
    if missing.len() == present.len() {
        return LayoutScan::Absent;
    }
    if !missing.is_empty() {
        return LayoutScan::Incomplete { missing };
    }

    match preflight_manifest(&manifest) {
        Ok(()) => LayoutScan::Complete { loader, manifest },
        Err(problem) => LayoutScan::CorruptManifest { manifest, problem },
    }
}

/// The bounded manifest pre-flight (NOT a JSON parser — the
/// dependency pillar): read at most [`MANIFEST_READ_BOUND`] bytes
/// plus one overflow probe, require UTF-8, extract the
/// `library_path` string member, and require it to resolve to a
/// file beside the manifest. The loader
/// remains the authority on full manifest validity; this catches
/// exactly the corruption classes that would otherwise surface as a
/// confusing no-device refusal after a silent zero-ICD instance.
fn preflight_manifest(manifest: &Path) -> Result<(), &'static str> {
    use std::io::Read;

    let file = std::fs::File::open(manifest).map_err(|_| "the file could not be read")?;
    let mut bytes = Vec::new();
    file.take(MANIFEST_READ_BOUND as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "the file could not be read")?;
    if bytes.len() > MANIFEST_READ_BOUND {
        return Err("the file exceeds the manifest read bound (not a manifest this recipe writes)");
    }
    let text = String::from_utf8(bytes).map_err(|_| "the file is not UTF-8 text")?;
    let library_path =
        scan_library_path_member(&text).ok_or("the file carries no library_path member")?;
    if library_path.is_empty() {
        return Err("the file's library_path is empty");
    }
    // The loader resolves a relative `library_path` against the
    // manifest's own directory (its documented behavior) — the
    // recipe's `"library_path": "./libMoltenVK.dylib"` relies on
    // exactly that, and so does this check.
    let target = Path::new(library_path);
    let resolved = if target.is_absolute() {
        target.to_path_buf()
    } else {
        manifest
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .join(target)
    };
    if !resolved.is_file() {
        return Err("its library_path names no file beside it");
    }
    Ok(())
}

/// The bounded member scan: the first `"library_path"` key, its
/// colon, and its string value — the one member the pre-flight
/// needs (full validity stays the loader's). Returns `None` when
/// the key or its `:` / quoted value is absent (the corrupt class
/// the refusal names).
fn scan_library_path_member(manifest_text: &str) -> Option<&str> {
    const KEY: &str = "\"library_path\"";
    let after_key = &manifest_text[manifest_text.find(KEY)? + KEY.len()..];
    let after_colon = after_key.trim_start().strip_prefix(':')?.trim_start();
    let value = after_colon.strip_prefix('"')?;
    let end = value.find('"')?;
    Some(&value[..end])
}

/// The decision core (PURE — no fs, no env, no unsafe): given what
/// the scan found, the user's explicit `VK_ICD_FILENAMES` (if any),
/// and whether the bundled activation is compiled in, decide how the
/// loader opens. Fail-closed on broken packaging: an incomplete or
/// corrupt bundle REFUSES typed — it never falls back to the system
/// loader, which would hide the packaging error behind a confusing
/// no-device refusal at instance time.
fn plan(
    scan: LayoutScan,
    user_icd: Option<&OsStr>,
    bundled_activation: bool,
) -> Result<StackPlan, RendererError> {
    // Off the activation platform the module is inert: the scan (if
    // any) cannot change the platform's always-system contract, so
    // the refusal text and every other observable stay
    // byte-identical to the pre-pp2m behavior.
    if !bundled_activation {
        return Ok(StackPlan::System);
    }
    match scan {
        LayoutScan::Absent => Ok(StackPlan::System),
        LayoutScan::Complete { loader, manifest } => Ok(StackPlan::Bundled {
            loader,
            // The recorded precedence: an explicit user value wins
            // (set-but-empty included); the loader still opens from
            // the bundle — the search blocker is orthogonal to driver
            // selection.
            manifest_to_apply: if user_icd.is_some() {
                None
            } else {
                Some(manifest)
            },
        }),
        LayoutScan::Incomplete { missing } => Err(RendererError::NoLoader(format!(
            "the bundled Vulkan stack beside the executable is incomplete — {} missing; \
             restore the alpha's original files",
            missing.join(", ")
        ))),
        LayoutScan::CorruptManifest { manifest, problem } => Err(RendererError::NoLoader(format!(
            "the bundled Vulkan ICD manifest {} is corrupt ({problem}); \
                 restore the alpha's original files",
            manifest.display()
        ))),
    }
}

/// The refusal when NO stack exists: the scan found no bundle and
/// the by-name system load failed (`failure` carries the loader
/// library error verbatim — our `LoadError`'s Display, libloading-
/// shaped per `ffi::platform`). On an
/// activation platform the message names both remedies (restore the
/// bundled files / install a runtime); everywhere else it is exactly
/// the pre-pp2m form — the family's `Display` prefix plus the raw
/// failure — so the non-macOS refusal is byte-identical to before
/// this module existed (witnessed:
/// `the_system_refusal_off_macos_keeps_the_family_message_exact`).
fn no_stack_refusal(failure: &str, bundled_activation: bool) -> RendererError {
    if !bundled_activation {
        return RendererError::NoLoader(failure.to_owned());
    }
    RendererError::NoLoader(format!(
        "no system Vulkan loader ({failure}) and no bundled stack beside the executable — \
         restore the alpha's bundled Vulkan files ({BUNDLED_LOADER_NAME}, {BUNDLED_DRIVER_NAME}, \
         {BUNDLED_MANIFEST_NAME}) or install a Vulkan runtime (MoltenVK or the Vulkan SDK)"
    ))
}

/// Opens the Vulkan loader — BOTH entry points, in the order the
/// context seam always required: our hand-rolled `ffi::Entry` first, then
/// SDL's process-global handle (SDL must hold the loader open before the
/// window's `vulkan_instance_extensions` query: its offscreen video
/// driver only advertises `VK_EXT_headless_surface` when its own
/// enumeration can see it, and that enumeration needs SDL's loader
/// handle; windowed drivers return their static platform list either
/// way — the comment moved here from the seam it governs). Returns
/// the live `Entry`; SDL's handle stays SDL's own (the library stays
/// open for the process lifetime next to our own dlopen;
/// `SDL_Quit` releases it at process exit).
pub(super) fn open() -> Result<Entry, RendererError> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    // A `current_exe` failure (a removed binary, an exotic /proc)
    // makes the bundled stack undetectable — never a construction
    // failure: the system path proceeds exactly as it did before
    // this module existed.
    let scan = exe_dir
        .as_deref()
        .map_or(LayoutScan::Absent, scan_bundled_layout);
    let configured = plan(
        scan,
        std::env::var_os(ICD_FILENAMES_ENV).as_deref(),
        BUNDLED_STACK_ACTIVATION,
    )?;
    match configured {
        StackPlan::System => {
            // The hand-rolled bootstrap (design §2): dlopen the platform
            // loader, dlsym vkGetInstanceProcAddr, load the entry table
            // fail-closed — the loading contract (the RTLD flags, the
            // dlerror discipline, the typed refusals) lives in
            // `ffi::platform`/`ffi::wrappers`; the call is one-shot here,
            // before any Vulkan state exists to interfere with. The
            // library-open failure keeps the seam's exact refusal
            // composition; a missing required entry surfaces the typed
            // refusal DIRECTLY (the loader is present but incomplete —
            // "no system Vulkan loader available" would misdescribe it).
            let entry = match Entry::open_by_name(PLATFORM_LOADER_NAME) {
                Ok(entry) => entry,
                Err(EntryError::Library(error)) => {
                    return Err(no_stack_refusal(
                        &format!("{error}"),
                        BUNDLED_STACK_ACTIVATION,
                    ));
                }
                Err(EntryError::Missing(error)) => return Err(error),
            };
            open_sdl_loader(None)?;
            Ok(entry)
        }
        StackPlan::Bundled {
            loader,
            manifest_to_apply,
        } => {
            if let Some(manifest) = manifest_to_apply {
                apply_icd_filenames(&manifest);
            }
            // A path containing an interior NUL cannot exist on the
            // POSIX filesystems this runs on (the bundled arm is
            // macOS-only); treating the impossible conversion as
            // unopenable keeps the refusal typed rather than panicking at
            // the FFI boundary — the same discipline `open_sdl_loader`
            // applies to the same path below.
            let Some(loader_cstring) = CString::new(loader.as_os_str().as_encoded_bytes()).ok()
            else {
                return Err(RendererError::Surface(
                    "the bundled Vulkan loader path is not a C string".into(),
                ));
            };
            // The same bootstrap on the loader the scan verified beside
            // the executable — loaded BY EXPLICIT PATH because dlopen by
            // name cannot find it (macOS 26 searches neither
            // `/usr/local/lib` nor the executable's directory; the P0-mac
            // measured blocker this arm answers). Same refusal split as
            // the system arm.
            // SAFETY: a CString's buffer is NUL-terminated with no
            // interior NUL (the constructor's guarantee) and the binding
            // below keeps it alive across the call.
            let bundled_path = unsafe { CStr::from_ptr(loader_cstring.as_ptr()) };
            let entry = match Entry::open_by_path(bundled_path) {
                Ok(entry) => entry,
                Err(EntryError::Library(error)) => {
                    return Err(RendererError::NoLoader(format!(
                        "the bundled Vulkan loader {} could not be opened ({error}); \
                         restore the alpha's original files",
                        loader.display()
                    )));
                }
                Err(EntryError::Missing(error)) => return Err(error),
            };
            open_sdl_loader(Some(&loader))?;
            Ok(entry)
        }
    }
}

/// Opens SDL's process-global handle on the SAME loader our bootstrap
/// just opened: `None` selects SDL's own default discovery (the
/// system-loader path — today's exact behavior), a path opens that
/// exact file (the bundled arm). The bundled path is the same
/// absolute path our `LibraryHandle` holds, so SDL's
/// `vkGetInstanceProcAddr` and our function table come from ONE loaded
/// library — dlopen
/// returns the same handle for the same resolved path, satisfying
/// SDL's non-null-path contract ("retrieve the functions through SDL
/// unless you can guarantee path points to the same loader library
/// the application linked to" — here the guarantee is by
/// construction).
fn open_sdl_loader(loader: Option<&Path>) -> Result<(), RendererError> {
    // A path containing an interior NUL cannot exist on the
    // filesystems this runs on (NUL is the POSIX path separator);
    // treating the impossible conversion as unopenable keeps the
    // refusal typed rather than panicking at the FFI boundary.
    let owned = loader.and_then(|path| {
        CString::new(path.as_os_str().as_encoded_bytes())
            .ok()
            .map(|c| (path, c))
    });
    let Some(pair) = owned else {
        if loader.is_some() {
            return Err(RendererError::Surface(
                "SDL could not open the Vulkan loader (the bundled path is not a \
                 C string)"
                    .into(),
            ));
        }
        return sdl_open(core::ptr::null(), "SDL could not open the Vulkan loader");
    };
    let (path, cstring) = pair;
    sdl_open(
        cstring.as_ptr(),
        // The new arm's message names the file (the system arm's
        // message stays byte-identical to the pre-pp2m form).
        &format!("SDL could not open the Vulkan loader ({})", path.display()),
    )
}

/// The SDL FFI call (one site, so the SAFETY contract is written
/// once): `message` is the refusal text for the failed open.
///
/// # Panics
/// Never; a failed open refuses typed through
/// [`RendererError::Surface`].
fn sdl_open(raw_path: *const core::ffi::c_char, message: &str) -> Result<(), RendererError> {
    // SAFETY: SDL FFI opening the loader process-globally — a null
    // argument selects SDL's default Vulkan loader; a non-null
    // argument is the bundled loader's absolute path (the same file
    // ash opened, so one library serves both handles). Called before
    // any SDL Vulkan enumeration (the ordering `open`'s doc names)
    // and released only by `SDL_Quit` at process exit, so nothing
    // tears it down under a live renderer.
    if !unsafe { sdl3::sys::vulkan::SDL_Vulkan_LoadLibrary(raw_path) } {
        return Err(RendererError::Surface(message.to_owned()));
    }
    Ok(())
}

/// Points the Vulkan loader at the bundled manifest through
/// `VK_ICD_FILENAMES` — the loader's documented ICD override, read
/// at instance construction (after this write, before
/// `vkCreateInstance`). The value is the manifest's absolute path;
/// the loader resolves the manifest's own relative `library_path`
/// against the manifest's directory — the bundled directory — so the
/// whole stack stays relocatable with the directory.
fn apply_icd_filenames(manifest: &Path) {
    // SAFETY: `set_var`'s contract forbids concurrent environment
    // reads from other threads. Every write happens at renderer
    // construction on the application's main thread, and the value
    // is idempotent (the same absolute manifest path): after SDL's
    // own initialization reads (they happen at `SDL_Init`, on the
    // calling thread, before this renderer exists) and before the
    // hub opens any project (the persistence workers spawn at
    // project open, after `run_hub` constructs this renderer); no
    // engine code reads the process environment from a background
    // thread — the tree's environment reads are main-thread paths
    // (preferences, CLI parsing, this module).
    unsafe { std::env::set_var(ICD_FILENAMES_ENV, manifest) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A per-test scratch directory (the engine-persist battery's
    /// idiom): process-unique and nanosecond-unique under the system
    /// temp root, removed on drop. The witness battery builds fake
    /// bundled layouts here — the pod cannot execute macOS code, so
    /// the dylib files are content-free placeholders: the logic
    /// layer only ever stats them (the real loading arms are the
    /// owner-MacBook verification legs named in the decision doc).
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "engine-renderer-loader-stack-{}-{}-{name}",
                std::process::id(),
                {
                    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                    SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                }
            ));
            std::fs::create_dir_all(&path).unwrap();
            Scratch(path)
        }

        /// Places one bundled-layout file (content only ever matters
        /// for the manifest).
        fn file(&self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
            std::fs::write(self.0.join(name), bytes)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The complete fake layout: the recipe's three files, the
    /// manifest in the recipe's exact shape (the SDK manifest with a
    /// manifest-relative `library_path`).
    fn complete_layout(scratch: &Scratch) {
        scratch
            .file(BUNDLED_LOADER_NAME, b"mach-o placeholder")
            .unwrap();
        scratch
            .file(BUNDLED_DRIVER_NAME, b"mach-o placeholder")
            .unwrap();
        scratch
            .file(BUNDLED_MANIFEST_NAME, BUNDLED_MANIFEST_CONTENT.as_bytes())
            .unwrap();
    }

    /// WITNESS (the a1 selection): a complete bundled layout with no
    /// user `VK_ICD_FILENAMES` selects the bundled stack — the
    /// loader opens BY EXPLICIT PATH and the manifest to apply is
    /// the bundled one (the self-containment bar: a Mac without the
    /// SDK opens the bundled alpha and the hub appears).
    #[test]
    fn bundled_present_selects_the_bundled_icd() {
        let scratch = Scratch::new("complete");
        complete_layout(&scratch);
        let scan = scan_bundled_layout(&scratch.0);
        assert_eq!(
            scan,
            LayoutScan::Complete {
                loader: scratch.0.join(BUNDLED_LOADER_NAME),
                manifest: scratch.0.join(BUNDLED_MANIFEST_NAME),
            },
            "the recipe's three files scan complete"
        );
        let planned = plan(scan, None, true).expect("a complete layout plans the bundle");
        assert_eq!(
            planned,
            StackPlan::Bundled {
                loader: scratch.0.join(BUNDLED_LOADER_NAME),
                manifest_to_apply: Some(scratch.0.join(BUNDLED_MANIFEST_NAME)),
            },
            "no user env: the bundled manifest is the one to apply"
        );
    }

    /// WITNESS (the recorded precedence): an explicit user
    /// `VK_ICD_FILENAMES` WINS over the bundled stack — the loader
    /// still opens from the bundle (the measured macOS search
    /// blocker), but the environment is left untouched so the
    /// developer's differential-driver workflow (MoltenVK against
    /// the second ICD, the owner's own MacBook practice) keeps
    /// working on a bundled build.
    #[test]
    fn an_explicit_user_icd_environment_wins_over_the_bundled_stack() {
        let scratch = Scratch::new("user-wins");
        complete_layout(&scratch);
        let scan = scan_bundled_layout(&scratch.0);
        let planned = plan(
            scan.clone(),
            Some(OsStr::new("/opt/alternate/icd.json")),
            true,
        )
        .expect("a complete layout plans the bundle");
        assert_eq!(
            planned,
            StackPlan::Bundled {
                loader: scratch.0.join(BUNDLED_LOADER_NAME),
                manifest_to_apply: None,
            },
            "the user's explicit manifest wins; no environment write"
        );

        // The ratified precedence includes the set-but-EMPTY value
        // (an explicit user choice): it wins exactly like a non-empty
        // one, so the plan still leaves the environment untouched.
        // Pinned here without a new test so the witness count stays
        // uniform (the count companion's +11 shape).
        let planned_empty =
            plan(scan, Some(OsStr::new("")), true).expect("a complete layout plans the bundle");
        assert_eq!(
            planned_empty,
            StackPlan::Bundled {
                loader: scratch.0.join(BUNDLED_LOADER_NAME),
                manifest_to_apply: None,
            },
            "a set-but-empty VK_ICD_FILENAMES is an explicit user choice too"
        );
    }

    /// WITNESS (the no-stack refusal): bundle absent (the scan) +
    /// the by-name system load failed (our bootstrap's error) composes into
    /// the typed [`RendererError::NoLoader`] refusal carrying the
    /// corrective hint — both remedies named, the missing bundled
    /// files listed — inside the family's existing `Display`
    /// prefix. This is exactly the composition `open` executes on
    /// the system arm when the gate is open.
    #[test]
    fn bundled_absent_without_a_system_stack_refuses_typed_with_the_corrective_hint() {
        let scratch = Scratch::new("absent");
        let scan = scan_bundled_layout(&scratch.0);
        assert_eq!(scan, LayoutScan::Absent, "an empty directory scans absent");
        // The plan keeps the system path (the refusal composes at
        // the load site, not here) ...
        assert_eq!(
            plan(scan, None, true).expect("absent plans the system path"),
            StackPlan::System
        );
        // ... and the load failure flows through the composed
        // refusal.
        let refusal = no_stack_refusal("dlopen('libvulkan.dylib') failed", true);
        let RendererError::NoLoader(message) = &refusal else {
            panic!("the no-stack refusal is the typed NoLoader arm: {refusal:?}")
        };
        assert!(
            message.contains("no system Vulkan loader (dlopen('libvulkan.dylib') failed)"),
            "the raw loader failure rides the message: {message}"
        );
        for name in [
            BUNDLED_LOADER_NAME,
            BUNDLED_DRIVER_NAME,
            BUNDLED_MANIFEST_NAME,
        ] {
            assert!(
                message.contains(name),
                "the hint names the bundled file {name}: {message}"
            );
        }
        assert!(
            message.contains("MoltenVK or the Vulkan SDK"),
            "the hint names the install remedy: {message}"
        );
        let text = refusal.to_string();
        assert!(
            text.starts_with("no Vulkan loader available — is a Vulkan runtime installed? ("),
            "the family Display prefix is intact: {text}"
        );
    }

    /// WITNESS (fail-closed packaging): a PARTIAL bundled layout —
    /// some named files present, some missing — refuses typed,
    /// naming every missing entry. Never a silent fall-back to the
    /// system loader: a half-shipped bundle is a packaging error to
    /// surface (the confusing no-device refusal it would otherwise
    /// become at instance time hides exactly this defect).
    #[test]
    fn a_partial_bundled_layout_refuses_typed_naming_the_missing_file() {
        let scratch = Scratch::new("partial");
        scratch
            .file(BUNDLED_LOADER_NAME, b"mach-o placeholder")
            .unwrap();
        scratch
            .file(BUNDLED_MANIFEST_NAME, BUNDLED_MANIFEST_CONTENT.as_bytes())
            .unwrap();
        // The MoltenVK dylib is absent.
        let scan = scan_bundled_layout(&scratch.0);
        assert_eq!(
            scan,
            LayoutScan::Incomplete {
                missing: vec![BUNDLED_DRIVER_NAME],
            }
        );
        let refusal = plan(scan, None, true).expect_err("a partial layout refuses");
        let RendererError::NoLoader(message) = &refusal else {
            panic!("the packaging refusal is the typed NoLoader arm: {refusal:?}")
        };
        assert!(
            message.contains("incomplete") && message.contains(BUNDLED_DRIVER_NAME),
            "the refusal names the missing file: {message}"
        );
        assert!(
            message.contains("restore the alpha's original files"),
            "the refusal states the remedy: {message}"
        );
    }

    /// WITNESS (fail-closed packaging): a bundled manifest that is
    /// not usable JSON for the member scanner — garbage — refuses
    /// typed, naming the manifest file. The pre-flight catches the
    /// corruption classes that would otherwise surface as a
    /// confusing no-device refusal after a silent zero-ICD instance
    /// creation.
    #[test]
    fn a_corrupt_bundled_icd_manifest_refuses_typed() {
        let scratch = Scratch::new("corrupt");
        complete_layout(&scratch);
        scratch
            .file(BUNDLED_MANIFEST_NAME, b"{ this is not a manifest")
            .unwrap();
        let scan = scan_bundled_layout(&scratch.0);
        let manifest = scratch.0.join(BUNDLED_MANIFEST_NAME);
        assert_eq!(
            scan,
            LayoutScan::CorruptManifest {
                manifest: manifest.clone(),
                problem: "the file carries no library_path member",
            }
        );
        let refusal = plan(scan, None, true).expect_err("a corrupt manifest refuses");
        let RendererError::NoLoader(message) = &refusal else {
            panic!("the packaging refusal is the typed NoLoader arm: {refusal:?}")
        };
        assert!(
            message.contains(manifest.file_name().unwrap().to_string_lossy().as_ref())
                && message.contains("corrupt"),
            "the refusal names the corrupt manifest and its defect: {message}"
        );
    }

    /// WITNESS (fail-closed packaging): a manifest whose
    /// `library_path` member is present but EMPTY refuses — an empty
    /// library names no driver, which is a packaging defect, not a
    /// usable stack.
    #[test]
    fn an_icd_manifest_with_an_empty_library_path_refuses() {
        let scratch = Scratch::new("empty-path");
        complete_layout(&scratch);
        scratch
            .file(
                BUNDLED_MANIFEST_NAME,
                b"{\"ICD\": {\"library_path\": \"\"}}",
            )
            .unwrap();
        let scan = scan_bundled_layout(&scratch.0);
        assert_eq!(
            scan,
            LayoutScan::CorruptManifest {
                manifest: scratch.0.join(BUNDLED_MANIFEST_NAME),
                problem: "the file's library_path is empty",
            }
        );
        assert!(plan(scan, None, true).is_err());
    }

    /// WITNESS (fail-closed packaging): a manifest whose
    /// `library_path` resolves to NO file beside it refuses — the
    /// loader would skip the unloadable ICD and the instance would
    /// come up with zero drivers (the confusing no-device refusal);
    /// the pre-flight names the defect at construction instead. This
    /// is the check that pins the recipe's manifest-relative
    /// `library_path` contract (the SDK's own manifests use
    /// installation-relative paths that do not survive copying).
    #[test]
    fn an_icd_manifest_pointing_at_a_missing_library_refuses() {
        let scratch = Scratch::new("dangling");
        complete_layout(&scratch);
        scratch
            .file(
                BUNDLED_MANIFEST_NAME,
                b"{\"ICD\": {\"library_path\": \"../../lib/libMoltenVK.dylib\"}}",
            )
            .unwrap();
        let scan = scan_bundled_layout(&scratch.0);
        assert_eq!(
            scan,
            LayoutScan::CorruptManifest {
                manifest: scratch.0.join(BUNDLED_MANIFEST_NAME),
                problem: "its library_path names no file beside it",
            }
        );
        assert!(plan(scan, None, true).is_err());
    }

    /// WITNESS (the bounded pre-flight): a "manifest" past the read
    /// bound refuses — a real manifest is a few hundred bytes, and
    /// the bound keeps a corrupt file from setting the memory cost
    /// of the check (AGENTS.md priorities 3 and 6; bounded by
    /// construction, not by assertion).
    #[test]
    fn an_oversized_icd_manifest_refuses() {
        let scratch = Scratch::new("oversize");
        complete_layout(&scratch);
        let oversized = vec![b'x'; MANIFEST_READ_BOUND + 1];
        scratch.file(BUNDLED_MANIFEST_NAME, &oversized).unwrap();
        let scan = scan_bundled_layout(&scratch.0);
        assert_eq!(
            scan,
            LayoutScan::CorruptManifest {
                manifest: scratch.0.join(BUNDLED_MANIFEST_NAME),
                problem: "the file exceeds the manifest read bound (not a manifest \
                          this recipe writes)",
            }
        );
    }

    /// WITNESS (the cfg discipline): with the activation gate CLOSED
    /// — every non-macOS platform — even a COMPLETE bundled layout
    /// plans the system loader. The Linux/Windows contract is
    /// unchanged by this module: their machines carry the loader in
    /// the platform's default search, and files beside the
    /// executable are inert to them.
    #[test]
    fn the_bundled_activation_never_fires_off_macos() {
        let scratch = Scratch::new("gate-closed");
        complete_layout(&scratch);
        let scan = scan_bundled_layout(&scratch.0);
        // Note: this asserts the DECISION with the gate closed, not
        // the platform constant (the twin witnesses below pin the
        // constant itself).
        assert_eq!(
            plan(scan, None, false).expect("the closed gate plans the system path"),
            StackPlan::System,
            "no bundled activation off macOS, complete layout or not"
        );
    }

    /// WITNESS (the unchanged non-macOS refusal): with the gate
    /// closed, the system-arm load failure maps to EXACTLY the
    /// pre-pp2m refusal — [`RendererError::NoLoader`] carrying the
    /// raw loader failure — so the Linux/Windows refusal text is
    /// byte-identical to before this module existed.
    #[test]
    fn the_system_refusal_off_macos_keeps_the_family_message_exact() {
        assert_eq!(
            no_stack_refusal("dlopen('libvulkan.so.1') failed", false),
            RendererError::NoLoader("dlopen('libvulkan.so.1') failed".to_owned())
        );
    }

    /// WITNESS (the activation gate, macOS side): the gate constant
    /// is true exactly on `target_os = "macos"` — the one platform
    /// without an in-box loader (the measured P0-mac blocker). The
    /// twin below pins the other side; together they hold the count
    /// uniform across CI legs (one of the pair runs on each).
    #[cfg(target_os = "macos")]
    #[test]
    fn the_bundled_activation_gate_is_compiled_in_on_macos() {
        const {
            assert!(
                BUNDLED_STACK_ACTIVATION,
                "the a1 activation platform: the gate must be open here"
            )
        };
    }

    /// WITNESS (the activation gate, everywhere else): the gate
    /// constant is false on every non-macOS platform — the unchanged
    /// system-loader contract.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_bundled_activation_gate_is_compiled_out_elsewhere() {
        const {
            assert!(
                !BUNDLED_STACK_ACTIVATION,
                "the bundled stack never activates off macOS"
            )
        };
    }
}
