//! Flyouts — `TODO.md` Phase 4: the volume and brightness popups Bilva shows
//! instead of the shell's own.

/// Clamp a level to 0..1.
pub fn clamp_level(level: f32) -> f32 {
    level.clamp(0.0, 1.0)
}

/// The flyout rectangle: above the tray icon, centred on it, kept on screen.
pub fn place_above(tray: [i32; 4], size: [i32; 2], screen: [i32; 2], gap: i32) -> [i32; 4] {
    let centre = tray[0] + tray[2] / 2;
    let mut x = centre - size[0] / 2;
    let mut y = tray[1] - size[1] - gap;
    x = x.clamp(0, (screen[0] - size[0]).max(0));
    y = y.clamp(0, (screen[1] - size[1]).max(0));
    [x, y, size[0], size[1]]
}

/// When a flyout should disappear: after `timeout` seconds of no input, or
/// immediately when the pointer leaves and nothing is dragging.
pub fn should_hide(seconds_since_input: f32, timeout: f32, dragging: bool) -> bool {
    !dragging && seconds_since_input >= timeout
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_clamped_to_zero_and_one() {
        assert_eq!(clamp_level(-0.5), 0.0);
        assert_eq!(clamp_level(0.42), 0.42);
        assert_eq!(clamp_level(3.0), 1.0);
    }

    #[test]
    fn the_flyout_sits_above_the_tray_icon() {
        // tray icon at the bottom right of a 1920x1080 screen
        let tray = [1880, 1040, 24, 24];
        let r = place_above(tray, [320, 80], [1920, 1080], 8);
        // centred on the icon would be 1732; it is pulled back on screen
        assert_eq!(r, [1600, 1040 - 80 - 8, 320, 80]);
        assert!(r[1] + r[3] <= tray[1]);
        assert!(r[0] + r[2] <= 1920);
    }

    #[test]
    fn the_flyout_never_leaves_the_screen() {
        let screen = [1920, 1080];
        let r = place_above([1900, 20, 24, 24], [320, 80], screen, 8);
        assert!(r[0] >= 0 && r[0] + r[2] <= 1920, "{r:?}");
        assert!(r[1] >= 0, "{r:?}");
    }

    #[test]
    fn a_flyout_hides_after_the_timeout() {
        assert!(!should_hide(1.0, 3.0, false));
        assert!(should_hide(3.0, 3.0, false));
        assert!(should_hide(10.0, 3.0, false));
    }

    #[test]
    fn a_drag_keeps_the_flyout_open() {
        assert!(!should_hide(100.0, 3.0, true));
    }
}
