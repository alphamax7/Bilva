//! Screenshots — `TODO.md` Phase 4: the area a drag selects, clamped to the
//! screen and normalised (a drag may go in any direction).

/// The rectangle a drag from `a` to `b` selects, clamped to `screen`.
/// Returns `None` when the drag is empty.
pub fn drag_rect(a: [i32; 2], b: [i32; 2], screen: [i32; 2]) -> Option<[i32; 4]> {
    let clamp_x = |v: i32| v.clamp(0, screen[0]);
    let clamp_y = |v: i32| v.clamp(0, screen[1]);
    let (x0, x1) = (
        clamp_x(a[0]).min(clamp_x(b[0])),
        clamp_x(a[0]).max(clamp_x(b[0])),
    );
    let (y0, y1) = (
        clamp_y(a[1]).min(clamp_y(b[1])),
        clamp_y(a[1]).max(clamp_y(b[1])),
    );
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some([x0, y0, x1 - x0, y1 - y0])
}

/// The whole-screen rectangle.
pub fn full_screen(screen: [i32; 2]) -> [i32; 4] {
    [0, 0, screen[0], screen[1]]
}

/// Where the floating thumbnail goes: bottom-right with an 8 px margin,
/// above the taskbar area.
pub fn thumbnail_rect(screen: [i32; 2], size: [i32; 2], margin: i32) -> [i32; 4] {
    [
        screen[0] - size[0] - margin,
        screen[1] - size[1] - margin,
        size[0],
        size[1],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_in_any_direction_gives_a_normal_rect() {
        let screen = [1920, 1080];
        assert_eq!(
            drag_rect([100, 100], [300, 250], screen),
            Some([100, 100, 200, 150])
        );
        assert_eq!(
            drag_rect([300, 250], [100, 100], screen),
            Some([100, 100, 200, 150])
        );
        assert_eq!(
            drag_rect([300, 100], [100, 250], screen),
            Some([100, 100, 200, 150])
        );
    }

    #[test]
    fn a_drag_is_clamped_to_the_screen() {
        let screen = [1920, 1080];
        assert_eq!(
            drag_rect([-50, -50], [2000, 1200], screen),
            Some([0, 0, 1920, 1080])
        );
    }

    #[test]
    fn an_empty_drag_selects_nothing() {
        let screen = [1920, 1080];
        assert_eq!(drag_rect([100, 100], [100, 100], screen), None);
        assert_eq!(drag_rect([100, 100], [100, 300], screen), None);
        assert_eq!(drag_rect([100, 100], [300, 100], screen), None);
    }

    #[test]
    fn a_drag_wholly_off_screen_selects_nothing() {
        let screen = [1920, 1080];
        assert_eq!(drag_rect([-100, -100], [-10, -10], screen), None);
    }

    #[test]
    fn the_full_screen_rect_is_the_screen() {
        assert_eq!(full_screen([1920, 1080]), [0, 0, 1920, 1080]);
    }

    #[test]
    fn the_thumbnail_sits_in_the_bottom_right() {
        let r = thumbnail_rect([1920, 1080], [240, 135], 8);
        assert_eq!(r, [1920 - 240 - 8, 1080 - 135 - 8, 240, 135]);
        assert!(r[0] + r[2] <= 1920 && r[1] + r[3] <= 1080);
    }
}
