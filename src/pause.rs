//! When the wallpaper and the glass must stop — `PROBLEMS.md` §6.
//!
//! The rule is a pure function of `SHQueryUserNotificationState` and two
//! settings: "really fullscreen" (`QUNS_RUNNING_D3D_FULL_SCREEN` or
//! `QUNS_PRESENTATION_MODE`) is one switch, the `QUNS_BUSY` heuristic is
//! another, off by default because it fires for overlays and for
//! fullscreen-optimised games.

/// The values of `QUERY_USER_NOTIFICATION_STATE` that matter to Bilva.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationState {
    /// Locked screen, screensaver, or a non-active user session.
    NotPresent,
    /// A full-screen app, or Presentation Settings. The heuristic one.
    Busy,
    /// An exclusive-mode Direct3D app.
    D3dFullScreen,
    /// Presentation mode is on.
    PresentationMode,
    /// Nothing is in the way.
    AcceptsNotifications,
    /// The first hour after a new user logs in.
    QuietTime,
    /// A Store app is running.
    App,
}

impl NotificationState {
    /// The raw value of `QUERY_USER_NOTIFICATION_STATE`.
    pub fn from_raw(raw: u32) -> Option<Self> {
        Some(match raw {
            1 => Self::NotPresent,
            2 => Self::Busy,
            3 => Self::D3dFullScreen,
            4 => Self::PresentationMode,
            5 => Self::AcceptsNotifications,
            6 => Self::QuietTime,
            7 => Self::App,
            _ => return None,
        })
    }

    /// Really fullscreen: the two states that mean a full-screen app is up.
    pub fn is_fullscreen(self) -> bool {
        matches!(self, Self::D3dFullScreen | Self::PresentationMode)
    }
}

/// The two pause settings. `pause_busy` is off by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PauseRules {
    pub pause_fullscreen: bool,
    pub pause_busy: bool,
}

impl Default for PauseRules {
    fn default() -> Self {
        Self {
            pause_fullscreen: true,
            pause_busy: false,
        }
    }
}

/// Should the wallpaper passes, the capture and the glass stop?
pub fn should_pause(state: NotificationState, rules: PauseRules) -> bool {
    match state {
        NotificationState::D3dFullScreen | NotificationState::PresentationMode => {
            rules.pause_fullscreen
        }
        NotificationState::Busy => rules.pause_busy,
        NotificationState::NotPresent => true,
        NotificationState::AcceptsNotifications
        | NotificationState::QuietTime
        | NotificationState::App => false,
    }
}

/// Does a window cover a whole monitor — the geometric fallback for
/// `SHQueryUserNotificationState`, which some fullscreen games leave reporting
/// "accepts notifications"?
///
/// Rects are `[left, top, right, bottom]` in screen pixels; `tolerance` is the
/// frame a window may have and still count as fullscreen.
pub fn covers_monitor(window: [i32; 4], monitor: [i32; 4], tolerance: i32) -> bool {
    let t = tolerance.max(0);
    window[0] <= monitor[0] + t
        && window[1] <= monitor[1] + t
        && window[2] >= monitor[2] - t
        && window[3] >= monitor[3] - t
}

/// Is this a desktop window class? Focusing the desktop is not a full-screen
/// app: `Progman`, `WorkerW` and `SHELLDLL_DefView` cover the whole screen but
/// are just the desktop (found by the review, 2026-12-31).
pub fn is_desktop_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "SHELLDLL_DefView")
}

/// Does the window cover any one of the monitors? (A game on one monitor is a
/// full-screen app even when another monitor is free.)
pub fn covers_any_monitor(window: [i32; 4], monitors: &[[i32; 4]], tolerance: i32) -> bool {
    monitors
        .iter()
        .any(|m| covers_monitor(window, *m, tolerance))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_values_match_the_win32_enum() {
        assert_eq!(
            NotificationState::from_raw(1),
            Some(NotificationState::NotPresent)
        );
        assert_eq!(
            NotificationState::from_raw(3),
            Some(NotificationState::D3dFullScreen)
        );
        assert_eq!(
            NotificationState::from_raw(5),
            Some(NotificationState::AcceptsNotifications)
        );
        assert_eq!(NotificationState::from_raw(0), None);
        assert_eq!(NotificationState::from_raw(8), None);
    }

    #[test]
    fn fullscreen_pauses_by_default() {
        let rules = PauseRules::default();
        assert!(should_pause(NotificationState::D3dFullScreen, rules));
        assert!(should_pause(NotificationState::PresentationMode, rules));
        assert!(NotificationState::D3dFullScreen.is_fullscreen());
        assert!(NotificationState::PresentationMode.is_fullscreen());
    }

    #[test]
    fn busy_is_off_by_default_and_can_be_turned_on() {
        let off = PauseRules::default();
        assert!(!should_pause(NotificationState::Busy, off));
        let on = PauseRules {
            pause_busy: true,
            ..off
        };
        assert!(should_pause(NotificationState::Busy, on));
        assert!(!NotificationState::Busy.is_fullscreen());
    }

    #[test]
    fn a_locked_screen_always_pauses() {
        let none = PauseRules {
            pause_fullscreen: false,
            pause_busy: false,
        };
        assert!(should_pause(NotificationState::NotPresent, none));
    }

    #[test]
    fn the_calm_states_never_pause() {
        for rules in [
            PauseRules::default(),
            PauseRules {
                pause_fullscreen: true,
                pause_busy: true,
            },
        ] {
            for state in [
                NotificationState::AcceptsNotifications,
                NotificationState::QuietTime,
                NotificationState::App,
            ] {
                assert!(!should_pause(state, rules), "{state:?}");
            }
        }
    }

    #[test]
    fn fullscreen_pause_can_be_turned_off() {
        let rules = PauseRules {
            pause_fullscreen: false,
            pause_busy: false,
        };
        assert!(!should_pause(NotificationState::D3dFullScreen, rules));
    }

    #[test]
    fn a_window_that_covers_the_monitor_is_fullscreen() {
        let monitor = [0, 0, 1920, 1080];
        assert!(covers_monitor([0, 0, 1920, 1080], monitor, 2));
        // borderless windows often overshoot by a pixel or two
        assert!(covers_monitor([-1, -1, 1921, 1081], monitor, 2));
    }

    #[test]
    fn a_window_that_leaves_a_gap_is_not_fullscreen() {
        let monitor = [0, 0, 1920, 1080];
        assert!(!covers_monitor([0, 40, 1920, 1080], monitor, 2));
        assert!(!covers_monitor([0, 0, 1200, 1080], monitor, 2));
        // a 1 px gap is within the tolerance
        assert!(covers_monitor([0, 1, 1920, 1079], monitor, 2));
        assert!(!covers_monitor([0, 1, 1920, 1079], monitor, 0));
    }

    #[test]
    fn a_second_monitor_is_checked_against_its_own_rect() {
        let monitor = [1920, 0, 4480, 1440];
        assert!(covers_monitor([1920, 0, 4480, 1440], monitor, 0));
        assert!(!covers_monitor([0, 0, 1920, 1080], monitor, 0));
    }
}

#[cfg(test)]
mod desktop_tests {
    use super::*;

    #[test]
    fn the_desktop_classes_are_not_fullscreen_apps() {
        assert!(is_desktop_class("Progman"));
        assert!(is_desktop_class("WorkerW"));
        assert!(is_desktop_class("SHELLDLL_DefView"));
        assert!(!is_desktop_class("UnityWndClass"));
        assert!(!is_desktop_class("Chrome_WidgetWin_1"));
    }

    #[test]
    fn a_game_on_one_monitor_covers_that_monitor() {
        let left = [0, 0, 1920, 1080];
        let right = [1920, 0, 3840, 1080];
        let game = [0, 0, 1920, 1080];
        assert!(covers_any_monitor(game, &[left, right], 2));
        assert!(!covers_any_monitor(game, &[right], 2));
    }

    #[test]
    fn a_small_window_covers_no_monitor() {
        let left = [0, 0, 1920, 1080];
        let right = [1920, 0, 3840, 1080];
        assert!(!covers_any_monitor([100, 100, 900, 700], &[left, right], 2));
    }
}
