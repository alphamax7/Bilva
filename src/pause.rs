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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_values_match_the_win32_enum() {
        assert_eq!(NotificationState::from_raw(1), Some(NotificationState::NotPresent));
        assert_eq!(NotificationState::from_raw(3), Some(NotificationState::D3dFullScreen));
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
}
