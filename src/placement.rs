//! Window placement memory — Impossible OS's `wm_reg_placement` idea: a
//! window's position, size and state are kept per title, with a checksum, and
//! restored on start.
//!
//! Pure logic: the shell reads and writes the file; this decides what is
//! valid, what is restored and what is dropped.

use std::collections::BTreeMap;

/// One saved window placement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub maximised: bool,
}

impl Placement {
    /// A checksum over the numbers and the title — a corrupted line is
    /// dropped instead of restoring a window off-screen.
    pub fn checksum(&self, title: &str) -> u32 {
        let mut h: u32 = 2166136261; // FNV-1a
        for byte in title.as_bytes() {
            h ^= *byte as u32;
            h = h.wrapping_mul(16777619);
        }
        for v in [self.x, self.y, self.w, self.h, self.maximised as i32] {
            h ^= v as u32;
            h = h.wrapping_mul(16777619);
        }
        h
    }
}

/// The placements, keyed by window title.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Placements {
    map: BTreeMap<String, Placement>,
}

impl Placements {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, title: &str) -> Option<&Placement> {
        self.map.get(title)
    }

    pub fn set(&mut self, title: &str, placement: Placement) {
        self.map.insert(title.to_string(), placement);
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Serialise as one line per window: `title<TAB>x y w h maximised checksum`.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (title, p) in &self.map {
            let t = title.replace(['\t', '\n'], " ");
            out.push_str(&format!(
                "{t}\t{} {} {} {} {} {}\n",
                p.x,
                p.y,
                p.w,
                p.h,
                p.maximised as i32,
                p.checksum(title)
            ));
        }
        out
    }

    /// Read back what `to_text` wrote; lines whose checksum does not match
    /// are dropped.
    pub fn from_text(text: &str) -> Placements {
        let mut out = Placements::new();
        for line in text.lines() {
            let mut parts = line.split('\t');
            let (title, rest) = match (parts.next(), parts.next()) {
                (Some(t), Some(r)) => (t, r),
                _ => continue,
            };
            let nums: Vec<&str> = rest.split_whitespace().collect();
            if nums.len() != 6 {
                continue;
            }
            let n: Vec<i32> = nums[..5]
                .iter()
                .filter_map(|s| s.parse::<i32>().ok())
                .collect();
            let sum: u32 = match nums[5].parse::<u32>() {
                Ok(v) => v,
                Err(_) => continue,
            };
            if n.len() != 5 {
                continue;
            }
            let p = Placement {
                x: n[0],
                y: n[1],
                w: n[2],
                h: n[3],
                maximised: n[4] != 0,
            };
            if p.checksum(title) == sum {
                out.map.insert(title.to_string(), p);
            }
        }
        out
    }
}

/// Clamp a restored placement into the screen so a window that was on a
/// monitor that is gone still comes back visible.
pub fn clamp_to_screen(p: &Placement, screen: [i32; 4]) -> Placement {
    let [sx, sy, sw, sh] = screen;
    let w = p.w.clamp(200, sw.max(200));
    let h = p.h.clamp(120, sh.max(120));
    let x = p.x.clamp(sx, (sx + sw - w).max(sx));
    let y = p.y.clamp(sy, (sy + sh - h).max(sy));
    Placement {
        x,
        y,
        w,
        h,
        maximised: p.maximised,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> Placement {
        Placement {
            x: 100,
            y: 80,
            w: 800,
            h: 600,
            maximised: false,
        }
    }

    #[test]
    fn a_placement_round_trips_through_the_text() {
        let mut ps = Placements::new();
        ps.set("Notepad", p());
        ps.set(
            "Calculator",
            Placement {
                x: 1,
                y: 2,
                w: 300,
                h: 400,
                maximised: true,
            },
        );
        let text = ps.to_text();
        let back = Placements::from_text(&text);
        assert_eq!(back, ps);
    }

    #[test]
    fn a_corrupted_line_is_dropped() {
        let mut ps = Placements::new();
        ps.set("Notepad", p());
        let mut text = ps.to_text();
        // change the x without fixing the checksum
        text = text.replace("100 80", "999 80");
        let back = Placements::from_text(&text);
        assert!(back.is_empty(), "{back:?}");
    }

    #[test]
    fn a_placement_is_clamped_into_the_screen() {
        let off = Placement {
            x: -5000,
            y: 9000,
            w: 800,
            h: 600,
            maximised: false,
        };
        let c = clamp_to_screen(&off, [0, 0, 1920, 1080]);
        assert_eq!(c.x, 0);
        assert_eq!(c.y, 480);
        assert_eq!((c.w, c.h), (800, 600));
    }

    #[test]
    fn the_checksum_changes_with_the_title_and_the_numbers() {
        let a = p();
        let b = Placement { x: 101, ..p() };
        assert_ne!(a.checksum("Notepad"), a.checksum("Paint"));
        assert_ne!(a.checksum("Notepad"), b.checksum("Notepad"));
    }
}
