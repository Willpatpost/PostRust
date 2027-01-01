//! Native presentation ownership. The mode supplies settings and any
//! work that must happen after window creation but before renderer startup.

use engine_renderer::{RenderConfig, Renderer, RendererError};
use engine_shell::{ShellApp, ShellConfig};

/// Shell-only window and soak modes stop at this acquisition step.
pub(crate) fn open_window(config: ShellConfig) -> Result<ShellApp, String> {
    ShellApp::new(config)
}

/// Fields drop in declaration order. Renderer teardown waits for GPU work
/// and destroys the surface while the window is alive. Mode resources
/// (including audio callbacks) also finish before the SDL owner goes away.
pub(crate) struct Presentation<T, S = ShellApp, R = Renderer> {
    renderer: R,
    prepared: T,
    shell: S,
}

impl Presentation<()> {
    /// Compatibility boundary for the existing public census helper.
    /// Its callers take responsibility for dropping the renderer first.
    pub(crate) fn into_census_pair(self) -> (ShellApp, Renderer) {
        (self.shell, self.renderer)
    }

    pub(crate) fn without_capture(
        shell: ShellConfig,
        render: RenderConfig,
    ) -> Result<Self, String> {
        Self::open(shell, render, |_| Ok(()))
    }

    /// Free-flight modes capture the pointer before initializing graphics.
    pub(crate) fn captured(shell: ShellConfig, render: RenderConfig) -> Result<Self, String> {
        Self::open(shell, render, |app| {
            app.set_relative_mouse(true);
            Ok(())
        })
    }
}

impl<T> Presentation<T> {
    pub(crate) fn open(
        shell: ShellConfig,
        render: RenderConfig,
        prepare: impl FnOnce(&mut ShellApp) -> Result<T, String>,
    ) -> Result<Self, String> {
        Self::open_with_diagnostic(shell, render, prepare, |error| error.to_string())
    }

    pub(crate) fn open_with_diagnostic(
        shell: ShellConfig,
        render: RenderConfig,
        prepare: impl FnOnce(&mut ShellApp) -> Result<T, String>,
        renderer_error: impl FnOnce(RendererError) -> String,
    ) -> Result<Self, String> {
        acquire(open_window(shell), prepare, |app| {
            Renderer::new(app.window(), render).map_err(renderer_error)
        })
    }

    pub(crate) fn parts(&mut self) -> (&mut ShellApp, &mut Renderer, &mut T) {
        (&mut self.shell, &mut self.renderer, &mut self.prepared)
    }
}

fn acquire<T, S, R>(
    shell: Result<S, String>,
    prepare: impl FnOnce(&mut S) -> Result<T, String>,
    render: impl FnOnce(&S) -> Result<R, String>,
) -> Result<Presentation<T, S, R>, String> {
    let mut shell = shell?;
    let prepared = prepare(&mut shell)?;
    let renderer = render(&shell)?;
    Ok(Presentation {
        renderer,
        prepared,
        shell,
    })
}

/// Drive the actual acquisition and drop order without a native window.
#[cfg(all(test, feature = "sqlite"))]
pub(crate) fn check_lifetime() {
    use std::cell::RefCell;

    struct Probe<'a>(&'static str, &'a RefCell<Vec<&'static str>>);
    impl Drop for Probe<'_> {
        fn drop(&mut self) {
            self.1.borrow_mut().push(self.0);
        }
    }

    for (failure, released) in [
        ("shell", &[][..]),
        ("prepare", &["shell"]),
        ("renderer", &["prepare", "shell"]),
        ("loop", &["renderer", "prepare", "shell"]),
        ("", &["renderer", "prepare", "shell"]),
    ] {
        let log = RefCell::new(Vec::new());
        let start = |name| {
            if name == failure {
                Err(String::from(name))
            } else {
                Ok(Probe(name, &log))
            }
        };
        let run = || {
            let _owner = acquire(start("shell"), |_| start("prepare"), |_| start("renderer"))?;
            if failure == "loop" {
                return Err(String::from("loop"));
            }
            Ok(())
        };
        let result = run();
        assert_eq!(
            result.as_ref().err().map(String::as_str),
            (!failure.is_empty()).then_some(failure)
        );
        assert_eq!(&*log.borrow(), released, "failure at {failure}");
    }
}
