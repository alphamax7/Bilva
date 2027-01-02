//! Tiling — `TODO.md` Phase 4: a grid of snap zones and the rectangle a
//! window takes when it is dropped into one.

/// A snap zone, in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zone {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Zone {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    /// The window rectangle for a zone, with `gap` px between neighbours.
    pub fn window_rect(&self, gap: i32) -> [i32; 4] {
        let g = gap.max(0);
        [self.x + g, self.y + g, self.w - 2 * g, self.h - 2 * g]
    }
}

/// The outer rectangle a window needs so its *visible* frame lands in `zone`
/// with `gap` px on every side.
///
/// `insets` is `[left, top, right, bottom]`: the invisible resize border of a
/// window frame, i.e. the outer rectangle minus the visible frame
/// (`DWMWA_EXTENDED_FRAME_BOUNDS`). Setting the outer rect to the zone leaves
/// the visible frame short by those borders — on a 1920-wide monitor with a
/// 7 px border the tiled window looks 7 px off the edge and its gap doubles.
/// Passing zeros is the plain outer-rect snap.
pub fn snap_rect(zone: Zone, gap: i32, insets: [i32; 4]) -> [i32; 4] {
    let g = gap.max(0);
    let [l, t, r, b] = [insets[0].max(0), insets[1].max(0), insets[2].max(0), insets[3].max(0)];
    [
        zone.x + g - l,
        zone.y + g - t,
        (zone.w - 2 * g).max(1) + l + r,
        (zone.h - 2 * g).max(1) + t + b,
    ]
}

/// Split a monitor into a `cols` x `rows` grid of zones.
pub fn grid(monitor: [i32; 4], cols: i32, rows: i32) -> Vec<Zone> {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let (x, y, w, h) = (monitor[0], monitor[1], monitor[2], monitor[3]);
    let mut zones = Vec::with_capacity((cols * rows) as usize);
    for r in 0..rows {
        for c in 0..cols {
            // integer split; the last column/row takes the remainder so the
            // zones cover the monitor exactly
            let x0 = x + w * c / cols;
            let x1 = x + w * (c + 1) / cols;
            let y0 = y + h * r / rows;
            let y1 = y + h * (r + 1) / rows;
            zones.push(Zone {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
            });
        }
    }
    zones
}

/// The zone a point falls in, if any.
pub fn zone_at(zones: &[Zone], x: i32, y: i32) -> Option<usize> {
    zones.iter().position(|z| z.contains(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snap_rect_keeps_the_visible_frame_inside_the_zone() {
        let zone = Zone {
            x: 0,
            y: 0,
            w: 960,
            h: 540,
        };
        // no border: the plain outer rect
        assert_eq!(snap_rect(zone, 8, [0, 0, 0, 0]), [8, 8, 944, 524]);
        // a 7 px invisible border: the outer rect grows by it, the visible
        // frame still starts 8 px in and ends 8 px from the far edge
        let [x, y, w, h] = snap_rect(zone, 8, [7, 7, 7, 7]);
        assert_eq!([x, y, w, h], [1, 1, 958, 538]);
        let visible = [x + 7, y + 7, w - 14, h - 14];
        assert_eq!(visible, [8, 8, 944, 524]);
    }

    #[test]
    fn a_two_by_two_grid_covers_the_monitor_exactly() {
        let zones = grid([0, 0, 1920, 1080], 2, 2);
        assert_eq!(zones.len(), 4);
        let area: i32 = zones.iter().map(|z| z.w * z.h).sum();
        assert_eq!(area, 1920 * 1080);
        assert_eq!(
            zones[0],
            Zone {
                x: 0,
                y: 0,
                w: 960,
                h: 540
            }
        );
        assert_eq!(
            zones[3],
            Zone {
                x: 960,
                y: 540,
                w: 960,
                h: 540
            }
        );
    }

    #[test]
    fn an_odd_size_splits_without_a_gap() {
        let zones = grid([0, 0, 1921, 1081], 3, 3);
        assert_eq!(zones.iter().map(|z| z.w).max(), Some(641));
        // the last column ends exactly at the monitor edge
        let right = zones.iter().map(|z| z.x + z.w).max().unwrap();
        let bottom = zones.iter().map(|z| z.y + z.h).max().unwrap();
        assert_eq!((right, bottom), (1921, 1081));
    }

    #[test]
    fn a_point_finds_its_zone() {
        let zones = grid([0, 0, 1920, 1080], 2, 2);
        assert_eq!(zone_at(&zones, 10, 10), Some(0));
        assert_eq!(zone_at(&zones, 1000, 10), Some(1));
        assert_eq!(zone_at(&zones, 1000, 600), Some(3));
    }

    #[test]
    fn a_point_outside_finds_nothing() {
        let zones = grid([0, 0, 1920, 1080], 2, 2);
        assert_eq!(zone_at(&zones, -5, 10), None);
        assert_eq!(zone_at(&zones, 5000, 10), None);
    }

    #[test]
    fn the_window_rect_leaves_the_gap_on_both_sides() {
        let zone = Zone {
            x: 0,
            y: 0,
            w: 960,
            h: 540,
        };
        assert_eq!(zone.window_rect(8), [8, 8, 944, 524]);
        assert_eq!(zone.window_rect(0), [0, 0, 960, 540]);
    }

    #[test]
    fn a_zone_can_be_placed_on_a_second_monitor() {
        let zones = grid([1920, 0, 2560, 1440], 1, 1);
        assert_eq!(
            zones,
            vec![Zone {
                x: 1920,
                y: 0,
                w: 2560,
                h: 1440
            }]
        );
        assert_eq!(zone_at(&zones, 2000, 10), Some(0));
    }
}
