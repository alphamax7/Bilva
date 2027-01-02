//! Multi-monitor bookkeeping — `PROBLEMS.md` §10.
//!
//! The parts that are pure maths: which monitor a window mostly sits on, and
//! how the saved per-monitor state is matched again after the topology
//! changes (by device name, so a monitor that comes back gets its old
//! position and one that is gone is skipped).

/// A rectangle in virtual-screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub fn area(&self) -> i64 {
        self.w.max(0) as i64 * self.h.max(0) as i64
    }

    /// The area of the intersection with `other`.
    pub fn overlap_area(&self, other: &Rect) -> i64 {
        let x = (self.right().min(other.right()) - self.x.max(other.x)).max(0) as i64;
        let y = (self.bottom().min(other.bottom()) - self.y.max(other.y)).max(0) as i64;
        x * y
    }
}

/// The monitor a window mostly sits on: the one with the largest overlap, or
/// `None` when it overlaps none of them. A tie goes to the earlier monitor.
pub fn monitor_for(window: Rect, monitors: &[Rect]) -> Option<usize> {
    let mut best: Option<(usize, i64)> = None;
    for (i, m) in monitors.iter().enumerate() {
        let area = window.overlap_area(m);
        if area > 0 && best.map_or(true, |(_, b)| area > b) {
            best = Some((i, area));
        }
    }
    best.map(|(i, _)| i)
}

/// Match the saved per-monitor state to the monitors that exist now, by
/// device name. The result has one entry per current monitor: `Some(saved)`
/// when that monitor was there before, `None` for a new one.
pub fn restore<'a>(
    saved: &[(String, Rect)],
    monitors: &'a [(String, Rect)],
) -> Vec<(&'a str, Option<Rect>)> {
    monitors
        .iter()
        .map(|(name, _)| {
            let old = saved
                .iter()
                .find(|(saved_name, _)| saved_name == name)
                .map(|(_, rect)| *rect);
            (name.as_str(), old)
        })
        .collect()
}

/// The bounding box of every monitor: the virtual screen.
pub fn virtual_screen(monitors: &[Rect]) -> Rect {
    match monitors {
        [] => Rect {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        },
        [first, rest @ ..] => {
            let mut out = *first;
            for m in rest {
                let x0 = out.x.min(m.x);
                let y0 = out.y.min(m.y);
                let x1 = out.right().max(m.right());
                let y1 = out.bottom().max(m.bottom());
                out = Rect {
                    x: x0,
                    y: y0,
                    w: x1 - x0,
                    h: y1 - y0,
                };
            }
            out
        }
    }
}

/// The overlay rectangle for each monitor: one per monitor, the monitor's own
/// rectangle in virtual-screen pixels — a per-monitor overlay window covers
/// exactly its monitor (today the glass overlay is the primary one only).
pub fn overlay_rects(monitors: &[Rect]) -> Vec<Rect> {
    monitors.to_vec()
}

/// A screen-space rect in the local pixels of one monitor (the coordinates a
/// per-monitor swapchain draws in).
pub fn to_local(monitor: Rect, rect: Rect) -> Rect {
    Rect {
        x: rect.x - monitor.x,
        y: rect.y - monitor.y,
        w: rect.w,
        h: rect.h,
    }
}

/// A monitor-local rect back to screen space.
pub fn to_screen(monitor: Rect, local: Rect) -> Rect {
    Rect {
        x: local.x + monitor.x,
        y: local.y + monitor.y,
        w: local.w,
        h: local.h,
    }
}

/// Whether `rect` lies wholly inside `monitor` (an item that straddles two
/// monitors is clipped per monitor, not drawn twice).
pub fn contains(monitor: Rect, rect: Rect) -> bool {
    rect.x >= monitor.x
        && rect.y >= monitor.y
        && rect.right() <= monitor.right()
        && rect.bottom() <= monitor.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn the_window_belongs_to_the_monitor_it_mostly_sits_on() {
        let monitors = [r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440)];
        // mostly on the second
        assert_eq!(monitor_for(r(1800, 100, 400, 300), &monitors), Some(1));
        // mostly on the first
        assert_eq!(monitor_for(r(1700, 100, 400, 300), &monitors), Some(0));
    }

    #[test]
    fn a_window_on_no_monitor_has_none() {
        let monitors = [r(0, 0, 1920, 1080)];
        assert_eq!(monitor_for(r(5000, 5000, 100, 100), &monitors), None);
    }

    #[test]
    fn an_exact_tie_goes_to_the_first_monitor() {
        let monitors = [r(0, 0, 100, 100), r(100, 0, 100, 100)];
        let window = r(50, 0, 100, 100); // 50 px on each
        assert_eq!(monitor_for(window, &monitors), Some(0));
    }

    #[test]
    fn a_window_straddling_two_monitors_takes_the_bigger_half() {
        let monitors = [r(0, 0, 100, 100), r(100, 0, 100, 100)];
        assert_eq!(monitor_for(r(80, 0, 100, 100), &monitors), Some(1));
        assert_eq!(monitor_for(r(20, 0, 100, 100), &monitors), Some(0));
    }

    #[test]
    fn no_monitors_means_none() {
        assert_eq!(monitor_for(r(0, 0, 10, 10), &[]), None);
    }

    #[test]
    fn restore_matches_by_name_and_skips_a_monitor_that_is_gone() {
        let saved = vec![
            ("\\\\.\\DISPLAY1".to_string(), r(0, 0, 1920, 1080)),
            ("\\\\.\\DISPLAY2".to_string(), r(1920, 0, 2560, 1440)),
        ];
        let now = vec![
            ("\\\\.\\DISPLAY2".to_string(), r(0, 0, 2560, 1440)),
            ("\\\\.\\DISPLAY3".to_string(), r(2560, 0, 1920, 1080)),
        ];
        let restored = restore(&saved, &now);
        assert_eq!(restored.len(), 2);
        assert_eq!(restored[0].0, "\\\\.\\DISPLAY2");
        assert_eq!(restored[0].1, Some(r(1920, 0, 2560, 1440)));
        assert_eq!(restored[1].0, "\\\\.\\DISPLAY3");
        assert_eq!(restored[1].1, None);
    }

    #[test]
    fn a_monitor_that_comes_back_gets_its_old_rect() {
        let saved = vec![("\\\\.\\DISPLAY1".to_string(), r(0, 0, 1920, 1080))];
        let now = vec![("\\\\.\\DISPLAY1".to_string(), r(0, 0, 1920, 1080))];
        assert_eq!(restore(&saved, &now)[0].1, Some(r(0, 0, 1920, 1080)));
    }

    #[test]
    fn the_virtual_screen_spans_every_monitor() {
        let monitors = [r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440)];
        assert_eq!(virtual_screen(&monitors), r(0, 0, 4480, 1440));
        // a monitor above the primary stretches the box upwards
        let stacked = [r(0, 0, 1920, 1080), r(0, -1440, 2560, 1440)];
        assert_eq!(virtual_screen(&stacked), r(0, -1440, 2560, 2520));
        assert_eq!(virtual_screen(&[]), r(0, 0, 0, 0));
    }

    #[test]
    fn one_overlay_per_monitor_and_local_coordinates_round_trip() {
        let monitors = [r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440)];
        let overlays = overlay_rects(&monitors);
        assert_eq!(overlays.len(), 2);
        assert_eq!(overlays[1], r(1920, 0, 2560, 1440));
        // an item on the second monitor in its local pixels
        let item = r(2000, 100, 300, 80);
        let local = to_local(monitors[1], item);
        assert_eq!(local, r(80, 100, 300, 80));
        assert_eq!(to_screen(monitors[1], local), item);
        assert!(contains(monitors[1], item));
        assert!(!contains(monitors[0], item));
    }

    #[test]
    fn the_overlap_of_touching_edges_is_zero() {
        let a = r(0, 0, 100, 100);
        let b = r(100, 0, 100, 100);
        assert_eq!(a.overlap_area(&b), 0);
        assert_eq!(a.area(), 10_000);
    }
}
