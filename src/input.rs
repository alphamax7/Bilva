//! The input layer — `PROBLEMS.md` §3, `TODO.md` Phase 3.
//!
//! Every glass item is its own window (a `GlassElement`, not click-through),
//! or a region of one; the decorative overlay is click-through (proved in
//! `tests/windows.rs` and in `spike-b`'s click test on a DComp window). What
//! can be tested here is the rule: which item takes a click at a point.

/// One interactive window of the glass layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InputWindow {
    /// x, y, width, height in screen pixels.
    pub rect: [f32; 4],
    /// Higher is on top.
    pub z: i32,
    /// False for a decorative item: the click falls through it.
    pub interactive: bool,
}

impl InputWindow {
    pub fn contains(&self, point: [f32; 2]) -> bool {
        point[0] >= self.rect[0]
            && point[1] >= self.rect[1]
            && point[0] < self.rect[0] + self.rect[2]
            && point[1] < self.rect[1] + self.rect[3]
    }
}

/// The window that takes a click at `point`: the topmost interactive window
/// that contains it, or `None` when the click falls through to the desktop.
///
/// Ties in z go to the later window (the one drawn last, i.e. on top).
pub fn hit_test(point: [f32; 2], windows: &[InputWindow]) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for (index, window) in windows.iter().enumerate() {
        if !window.interactive || !window.contains(point) {
            continue;
        }
        if best.map_or(true, |(_, z)| window.z >= z) {
            best = Some((index, window.z));
        }
    }
    best.map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(x: f32, y: f32, width: f32, height: f32, z: i32) -> InputWindow {
        InputWindow {
            rect: [x, y, width, height],
            z,
            interactive: true,
        }
    }

    #[test]
    fn a_click_on_an_item_hits_it() {
        let windows = [w(100.0, 100.0, 50.0, 50.0, 0)];
        assert_eq!(hit_test([120.0, 120.0], &windows), Some(0));
    }

    #[test]
    fn a_click_between_items_falls_through() {
        let windows = [w(100.0, 100.0, 50.0, 50.0, 0)];
        assert_eq!(hit_test([10.0, 10.0], &windows), None);
    }

    #[test]
    fn the_topmost_interactive_window_wins() {
        let windows = [
            w(100.0, 100.0, 50.0, 50.0, 0),
            w(120.0, 120.0, 50.0, 50.0, 5),
        ];
        assert_eq!(hit_test([130.0, 130.0], &windows), Some(1));
    }

    #[test]
    fn a_decorative_window_never_takes_the_click() {
        let mut decorative = w(100.0, 100.0, 50.0, 50.0, 10);
        decorative.interactive = false;
        let windows = [w(100.0, 100.0, 50.0, 50.0, 0), decorative];
        assert_eq!(hit_test([120.0, 120.0], &windows), Some(0));
    }

    #[test]
    fn the_edges_are_half_open() {
        let windows = [w(100.0, 100.0, 50.0, 50.0, 0)];
        assert_eq!(hit_test([100.0, 100.0], &windows), Some(0));
        assert_eq!(hit_test([150.0, 100.0], &windows), None);
        assert_eq!(hit_test([100.0, 150.0], &windows), None);
    }

    #[test]
    fn an_equal_z_goes_to_the_later_window() {
        let windows = [
            w(100.0, 100.0, 50.0, 50.0, 3),
            w(100.0, 100.0, 50.0, 50.0, 3),
        ];
        assert_eq!(hit_test([120.0, 120.0], &windows), Some(1));
    }
}
