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
