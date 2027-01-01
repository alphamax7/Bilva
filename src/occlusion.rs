//! The occlusion list — BubuOS's `fOver[16]`: the windows stacked above a
//! window in z-order, capped at 16, used by its rounded-corner pass to know
//! what covers what.
//!
//! Bilva asks DWM for the corners (`DwmSetWindowAttribute`), so this list is
//! only needed if Bilva ever draws its own window frames.

/// The most windows the list keeps (BubuOS's `fOver[16]`).
pub const MAX_OVER: usize = 16;

/// A window rectangle in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }
}

/// The windows above one window, topmost first, at most 16.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Occlusion {
    over: Vec<Rect>,
    /// How many windows were dropped because the list was full.
    dropped: usize,
}

impl Occlusion {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a window above; returns false when the list is full (the rest are
    /// counted in `dropped`).
    pub fn push(&mut self, rect: Rect) -> bool {
        if self.over.len() >= MAX_OVER {
            self.dropped += 1;
            return false;
        }
        self.over.push(rect);
        true
    }

    pub fn len(&self) -> usize {
        self.over.len()
    }

    pub fn is_empty(&self) -> bool {
        self.over.is_empty()
    }

    pub fn dropped(&self) -> usize {
        self.dropped
    }

    pub fn clear(&mut self) {
        self.over.clear();
        self.dropped = 0;
    }

    /// Is this point hidden by a window above?
    pub fn covers(&self, px: i32, py: i32) -> bool {
        self.over.iter().any(|r| r.contains(px, py))
    }

    /// Does any window above overlap this rectangle (so its corner may be
    /// covered)?
    pub fn overlaps(&self, rect: &Rect) -> bool {
        self.over.iter().any(|r| r.intersects(rect))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn the_list_stops_at_sixteen() {
        let mut o = Occlusion::new();
        for i in 0..20 {
            o.push(r(i, 0, 10, 10));
        }
        assert_eq!(o.len(), MAX_OVER);
        assert_eq!(o.dropped(), 4);
    }

    #[test]
    fn a_point_inside_a_window_above_is_covered() {
        let mut o = Occlusion::new();
        o.push(r(100, 100, 50, 50));
        assert!(o.covers(120, 120));
        assert!(!o.covers(99, 120));
        assert!(!o.covers(150, 120)); // the right edge is exclusive
    }

    #[test]
    fn overlap_is_tested_on_the_whole_rectangle() {
        let mut o = Occlusion::new();
        o.push(r(0, 0, 100, 100));
        assert!(o.overlaps(&r(90, 90, 20, 20)));
        assert!(!o.overlaps(&r(100, 0, 20, 20)));
    }

    #[test]
    fn clear_empties_the_list_and_the_counter() {
        let mut o = Occlusion::new();
        for i in 0..17 {
            o.push(r(i, 0, 1, 1));
        }
        o.clear();
        assert!(o.is_empty());
        assert_eq!(o.dropped(), 0);
    }
}
