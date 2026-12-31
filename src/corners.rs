//! Rounded corners on other apps' windows — `PROBLEMS.md` §9, `TODO.md`
//! Phase 4.
//!
//! Windows 11 rounds a window's corners itself when asked with
//! `DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND)`.
//! Bilva never draws the corners; it only asks. This module is the decision
//! of *which* windows to ask about — the part that can be tested without
//! Windows.

/// What Bilva can see about a window before asking for rounded corners.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowFacts {
    /// The window runs elevated (`GetWindowLongPtr(GWL_EXSTYLE)` /
    /// `TokenElevation`); a non-elevated process cannot touch it.
    pub elevated: bool,
    /// `WS_EX_LAYERED` with per-pixel alpha — it draws its own shape.
    pub layered: bool,
    /// The window has a window region (`GetWindowRgn`).
    pub has_region: bool,
    /// `DWMWA_CLOAKED` — a suspended UWP app or a window on another desktop.
    pub cloaked: bool,
    /// One of Bilva's own windows.
    pub is_bilva: bool,
}

/// Should Bilva ask DWM to round this window's corners?
///
/// No when the window is elevated (DWM refuses), when it already has its own
/// shape (layered with alpha, or a region), when it is cloaked, or when it is
/// Bilva's own window.
pub fn should_round(facts: WindowFacts) -> bool {
    !facts.elevated && !facts.layered && !facts.has_region && !facts.cloaked && !facts.is_bilva
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_window_gets_rounded() {
        assert!(should_round(WindowFacts::default()));
    }

    #[test]
    fn an_elevated_window_is_left_alone() {
        // a non-elevated process cannot change it — DwmSetWindowAttribute fails
        assert!(!should_round(WindowFacts {
            elevated: true,
            ..Default::default()
        }));
    }

    #[test]
    fn a_window_with_its_own_shape_is_left_alone() {
        assert!(!should_round(WindowFacts {
            layered: true,
            ..Default::default()
        }));
        assert!(!should_round(WindowFacts {
            has_region: true,
            ..Default::default()
        }));
    }

    #[test]
    fn a_cloaked_or_bilva_window_is_skipped() {
        assert!(!should_round(WindowFacts {
            cloaked: true,
            ..Default::default()
        }));
        assert!(!should_round(WindowFacts {
            is_bilva: true,
            ..Default::default()
        }));
    }
}
