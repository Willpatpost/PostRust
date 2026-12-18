//! E10 — the presentation preference types the CLI and the demo
//! option structs carry, INDEPENDENT of the renderer dependency.
//!
//! Why these exist: `engine-renderer`'s own
//! [`PresentModePreference`]/[`ValidationPreference`] are the
//! historical option types, but that crate resolves through the
//! `presentation` feature (E10: SDL and the renderer's shader build
//! ride its edge; ash left at E-5, naga at E-6). A headless consumer —
//! `--demo-persist <dir> --headless`, the `--sim` battery, the save/replay
//! selftests — still PARSES the same command lines (the typed CLI's
//! refusals are byte-identical in every configuration), and the
//! shared [`crate::persist_demo::DemoOptions`] carries the
//! preferences in BOTH the headless and the graphical form of the
//! campaign demo. The preferences therefore live here, always
//! compiled, as an EXACT MIRROR of the renderer's enums: the same
//! variants (so `Debug` formatting — the resolved-settings prints —
//! is byte-identical), the same `parse` acceptance map, the same
//! `as_str` resolution. The presentation adapter (behind the
//! feature) converts through `to_renderer` at the one place a
//! renderer is actually constructed.
//!
//! The mirror is PINNED both ways under the default configuration:
//! `tests/headless_surface.rs` asserts the parse acceptance maps and
//! the `as_str` resolutions against the renderer's own enums
//! whenever both are present, so the two can never drift.

/// Preferred presentation mode — the exact mirror of
/// `engine_renderer::PresentModePreference` (same variants, same
/// parse map, same `as_str` fallback resolution; FIFO is the
/// guaranteed baseline `Auto` selects).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PresentModePreference {
    /// FIFO (vsync on) — the guaranteed baseline.
    #[default]
    Auto,
    Fifo,
    /// Triple-buffered low-latency vsync; falls back to FIFO.
    Mailbox,
    /// Tearing-allowed uncapped present; falls back to FIFO.
    Immediate,
}

impl PresentModePreference {
    /// The renderer's own acceptance map, verbatim: `auto` and
    /// `fifo` both select the vsync baseline (the historical
    /// spelling pair), `mailbox` and `immediate` their named arms.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim_ascii().to_ascii_lowercase().as_str() {
            "auto" | "fifo" => Some(PresentModePreference::Auto),
            "mailbox" => Some(PresentModePreference::Mailbox),
            "immediate" => Some(PresentModePreference::Immediate),
            _ => None,
        }
    }

    /// The resolved mode's name (the renderer's own resolution:
    /// `Auto` and `Fifo` both present FIFO).
    pub fn as_str(self) -> &'static str {
        match self {
            PresentModePreference::Auto | PresentModePreference::Fifo => "fifo",
            PresentModePreference::Mailbox => "mailbox",
            PresentModePreference::Immediate => "immediate",
        }
    }

    /// The presentation adapter's conversion into the renderer's
    /// own enum — the ONE place the two types meet (behind the
    /// `presentation` feature, at renderer construction).
    #[cfg(feature = "presentation")]
    pub fn to_renderer(self) -> engine_renderer::PresentModePreference {
        match self {
            PresentModePreference::Auto => engine_renderer::PresentModePreference::Auto,
            PresentModePreference::Fifo => engine_renderer::PresentModePreference::Fifo,
            PresentModePreference::Mailbox => engine_renderer::PresentModePreference::Mailbox,
            PresentModePreference::Immediate => engine_renderer::PresentModePreference::Immediate,
        }
    }
}

/// Validation-layer preference — the exact mirror of
/// `engine_renderer::ValidationPreference`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ValidationPreference {
    #[default]
    Auto,
    On,
    Off,
}

impl ValidationPreference {
    /// The renderer's own acceptance map, verbatim.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim_ascii().to_ascii_lowercase().as_str() {
            "auto" => Some(ValidationPreference::Auto),
            "on" => Some(ValidationPreference::On),
            "off" => Some(ValidationPreference::Off),
            _ => None,
        }
    }

    /// The presentation adapter's conversion into the renderer's
    /// own enum (behind the `presentation` feature).
    #[cfg(feature = "presentation")]
    pub fn to_renderer(self) -> engine_renderer::ValidationPreference {
        match self {
            ValidationPreference::Auto => engine_renderer::ValidationPreference::Auto,
            ValidationPreference::On => engine_renderer::ValidationPreference::On,
            ValidationPreference::Off => engine_renderer::ValidationPreference::Off,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PresentModePreference;

    /// SHELL-10 (nov29audit): the acceptance map's historical
    /// spelling pair, pinned as the documented choice it is —
    /// `fifo` selects the SAME `Auto` arm as `auto` (the renderer's
    /// own map, mirrored verbatim per DECISION-E10 D-6), and the
    /// `Fifo` variant is therefore unreachable from the CLI BY
    /// DESIGN (constructible only in code). Mapping `fifo` to a
    /// distinct `Fifo` arm is a renderer-side acceptance-map change
    /// that must be taken in BOTH enums at once (the
    /// headless_surface parity battery); this pin refuses a silent
    /// unilateral drift here.
    #[test]
    fn fifo_is_the_documented_auto_spelling_pair_not_a_distinct_arm() {
        assert_eq!(
            PresentModePreference::parse("fifo"),
            Some(PresentModePreference::Auto)
        );
        assert_eq!(
            PresentModePreference::parse("fifo"),
            PresentModePreference::parse("auto")
        );
        for text in ["mailbox", "immediate"] {
            assert_ne!(
                PresentModePreference::parse(text),
                Some(PresentModePreference::Auto),
                "{text:?} must keep its own arm"
            );
        }
        // Case-insensitive like the CLI parsers (trim + lowercase),
        // and unknown words still refuse.
        assert_eq!(
            PresentModePreference::parse("FIFO"),
            Some(PresentModePreference::Auto)
        );
        for text in ["sometimes", ""] {
            assert_eq!(PresentModePreference::parse(text), None);
        }
    }

    /// SHELL-10's print half: `as_str` answers the RESOLVED mode's
    /// word (Auto and Fifo both present FIFO — the renderer's own
    /// resolution), so a resolved-settings print through `as_str`
    /// shows the resolved word for an explicit choice instead of the
    /// coerced variant's Debug. The demo-persist corpus witness pins
    /// the printed line end to end; this pin holds the word values
    /// the print depends on.
    #[test]
    fn as_str_answers_the_resolved_mode_word_for_every_variant() {
        for (preference, word) in [
            (PresentModePreference::Auto, "fifo"),
            (PresentModePreference::Fifo, "fifo"),
            (PresentModePreference::Mailbox, "mailbox"),
            (PresentModePreference::Immediate, "immediate"),
        ] {
            assert_eq!(preference.as_str(), word);
        }
    }
}
