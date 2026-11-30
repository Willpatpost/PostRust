//! SDL3 platform initialization (L0 Platform Shell seed, Stage 1).
//!
//! `Platform::init` owns the SDL3 context. SDL initialization is
//! refcounted, so constructing and dropping `Platform` repeatedly is
//! supported — the lifecycle tests exercise exactly that (repeated
//! initialization/shutdown, 100 create/close cycles).

use sdl3::Sdl;
use sdl3::version::Version;

/// Which SDL video/audio drivers to request at initialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverPreference {
    /// Let SDL pick the platform's real drivers (Wayland/X11 on Linux,
    /// Win32 on Windows). Requires a graphical session.
    Real,
    /// Force SDL's dummy video and audio drivers — for headless
    /// environments and CI. Windows created this way are logical only.
    /// This yields **dispatch-level** test evidence, not hardware input
    /// verification (Stage 1 authorization, item 4: synthetic events test
    /// dispatch; they do not update physical device state).
    Dummy,
}

/// Owns the SDL3 context for one shell instance.
pub struct Platform {
    sdl: Sdl,
}

impl Platform {
    /// Initializes SDL3. `DriverPreference::Dummy` selects SDL's dummy
    /// drivers through SDL3's safe hint interface — `SDL_HINT_VIDEO_DRIVER`
    /// and `SDL_HINT_AUDIO_DRIVER`, renamed from the SDL2-era concatenated
    /// hint names (Stage 1 corrective pass, review finding 1: the earlier
    /// implementation used the SDL2 names, failed, and fell back to an
    /// unsafe environment-variable write; with the correct names the
    /// project-owned unsafe code is removed entirely).
    ///
    /// Fail-closed hint discipline (nov29audit SHELL-02): both hint
    /// sets are CHECKED. `SDL_SetHint` returns false when an
    /// `SDL_VIDEODRIVER`/`SDL_AUDIODRIVER` environment variable or an
    /// already-set higher-priority hint owns the hint — a rejection
    /// means the dummy drivers were NOT forced, and proceeding would
    /// silently collect real-driver evidence under the dummy path's
    /// name (the CI-evidence foundation). A rejected hint therefore
    /// fails `init` typed, naming the hint key and the rejected
    /// value. The healthy path is unchanged: with no competing
    /// environment or hint, both sets succeed (including across
    /// repeated init/quit cycles — an equal-priority re-set of the
    /// same value also returns true).
    ///
    /// Process-wide limitation: hints are global while SDL is initialized,
    /// and SDL clears them on quit. Every `Platform::init` (re-)sets the
    /// hints it needs, and dropping a `Platform` (SDL quit) clears them,
    /// so sequential shells may switch driver modes freely — concurrently
    /// live shells must share one driver choice.
    pub fn init(driver: DriverPreference) -> Result<Platform, String> {
        if driver == DriverPreference::Dummy {
            for (name, value) in [("SDL_VIDEO_DRIVER", "dummy"), ("SDL_AUDIO_DRIVER", "dummy")] {
                // The SHELL-02 witness seam joins the check in test
                // builds only (the seam's own doc tells what it
                // simulates); production builds carry exactly the real
                // `SDL_SetHint` return.
                #[cfg(test)]
                let rejected =
                    !sdl3::hint::set(name, value) || tests::hint_rejection_armed_for(name);
                #[cfg(not(test))]
                let rejected = !sdl3::hint::set(name, value);
                if rejected {
                    return Err(format!(
                        "SDL rejected the {name}={value} hint (an environment \
                         variable or a higher-priority hint owns it) — the \
                         dummy-driver path cannot be established"
                    ));
                }
            }
        }
        let sdl = sdl3::init().map_err(|e| e.to_string())?;
        Ok(Platform { sdl })
    }

    pub fn sdl(&self) -> &Sdl {
        &self.sdl
    }

    /// The SDL3 version linked into this binary (the vendored build).
    pub fn linked_sdl_version() -> Version {
        sdl3::version::version()
    }
}

/// (test-only) The lib battery's SDL serialization lock — the lib-test
/// analog of the integration suites' `common::sdl_lock` (tests/common):
/// SDL's initialization, hint table, and event queue are process-global
/// while the libtest default harness runs tests in parallel, so every
/// lib test that constructs a platform (or arms the SHELL-02 rejection
/// seam below) serializes on this lock. The integration suites keep
/// their own copy because test binaries cannot share items.
#[cfg(test)]
pub(crate) fn sdl_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Mutex;

    /// SHELL-02's rejection-injection seam (nov29audit, test-only — the
    /// na9 journal.rs `SYNC_CENSUS` precedent): while armed for a hint
    /// name, that dummy-driver hint is treated as REJECTED by SDL. It
    /// simulates exactly one thing — the `false` return of
    /// `SDL_SetHint` on this call, which the vendored SDL 3.4.18
    /// produces when an `SDL_VIDEODRIVER`/`SDL_AUDIODRIVER` environment
    /// variable or an already-set higher-priority hint owns the hint
    /// (SDL_hints.c: "An environment variable is taking priority").
    /// What it does NOT simulate: any SDL state change — the real hint
    /// table is untouched, so every healthy battery is unaffected; only
    /// `Platform::init`'s checked return observes the seam. The real
    /// rejection cannot be provoked in-process without `unsafe`
    /// process-global environment mutation (denied by the workspace),
    /// which is why the seam exists. Production builds compile none of
    /// this (cfg(test); the static is const-initialized).
    static REJECTED_HINT: Mutex<Option<&'static str>> = Mutex::new(None);

    /// Arms the seam for one hint name. The returned guard disarms on
    /// drop, so a failed assertion cannot leave the seam armed for the
    /// tests that follow in this process.
    fn arm_rejected_hint(name: &'static str) -> RejectedHintGuard {
        *REJECTED_HINT.lock().unwrap_or_else(|p| p.into_inner()) = Some(name);
        RejectedHintGuard { _private: () }
    }

    /// The drop side of [`arm_rejected_hint`].
    struct RejectedHintGuard {
        _private: (),
    }

    impl Drop for RejectedHintGuard {
        fn drop(&mut self) {
            *REJECTED_HINT.lock().unwrap_or_else(|p| p.into_inner()) = None;
        }
    }

    /// Whether the seam rejects `name` — the consult
    /// [`Platform::init`]'s dummy path makes in test builds.
    pub(super) fn hint_rejection_armed_for(name: &str) -> bool {
        REJECTED_HINT
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some_and(|armed| armed == name)
    }

    /// SHELL-02 (nov29audit): a rejected dummy-driver hint must fail
    /// `Platform::init` typed, naming the hint key and the rejected
    /// value — the dummy path is the CI-evidence foundation, and SDL
    /// rejecting the hint (an `SDL_VIDEODRIVER`/`SDL_AUDIODRIVER`
    /// environment variable or a higher-priority hint taking priority)
    /// means the dummy drivers were NOT forced: proceeding would
    /// silently collect real-driver evidence under the dummy path's
    /// name. Both hints carry the contract independently.
    #[test]
    fn rejected_dummy_driver_hint_fails_platform_init_typed() {
        let _guard = sdl_lock();
        for name in ["SDL_VIDEO_DRIVER", "SDL_AUDIO_DRIVER"] {
            let _seam = arm_rejected_hint(name);
            match Platform::init(DriverPreference::Dummy) {
                Ok(_) => panic!(
                    "SHELL-02: a rejected {name}=dummy hint must fail \
                     Platform::init typed; it returned Ok and would \
                     silently proceed to real-driver evidence on the \
                     CI-evidence foundation's dummy path"
                ),
                Err(message) => {
                    assert!(
                        message.contains(name) && message.contains("dummy"),
                        "the Err must name the hint key and the rejected \
                         value: {message}"
                    );
                }
            }
        }
    }
}
