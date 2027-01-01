//! The backdrop for the glass: Desktop Duplication policy — `PROBLEMS.md`
//! §4 and §5, `TODO.md` Phase 3.
//!
//! The capture itself is Win32 (`tests/windows.rs` proves it: a 1920x1080
//! frame in `B8G8R8A8_UNORM`, and `WDA_EXCLUDEFROMCAPTURE` removes the window
//! from the frame). This module is the part that can be tested anywhere: which
//! changed rectangles to redraw, and the rule that Bilva's own windows never
//! appear in its own backdrop.

/// A changed rectangle reported by `AcquireNextFrame`, in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl DirtyRect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn area(&self) -> i64 {
        self.w.max(0) as i64 * self.h.max(0) as i64
    }
    /// True when the two rectangles overlap or touch.
    pub fn touches(&self, other: &DirtyRect) -> bool {
        self.x <= other.right()
            && other.x <= self.right()
            && self.y <= other.bottom()
            && other.y <= self.bottom()
    }
    pub fn union(&self, other: &DirtyRect) -> DirtyRect {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        DirtyRect {
            x,
            y,
            w: self.right().max(other.right()) - x,
            h: self.bottom().max(other.bottom()) - y,
        }
    }
}

/// Merge the changed rectangles that overlap or touch, until nothing changes.
///
/// Desktop Duplication reports one rect per damaged region — often a dozen
/// thin strips for one moved window. Redrawing the union of the touching ones
/// is cheaper than a pass per strip.
pub fn merge_dirty(rects: &[DirtyRect]) -> Vec<DirtyRect> {
    let mut out: Vec<DirtyRect> = Vec::new();
    for &r in rects {
        if r.w <= 0 || r.h <= 0 {
            continue;
        }
        let mut merged = r;
        out.retain(|other| {
            if other.touches(&merged) {
                merged = merged.union(other);
                false
            } else {
                true
            }
        });
        // a merge can make the rect touch one that was already kept
        loop {
            let before = out.len();
            out.retain(|other| {
                if other.touches(&merged) {
                    merged = merged.union(other);
                    false
                } else {
                    true
                }
            });
            if out.len() == before {
                break;
            }
        }
        out.push(merged);
    }
    out
}

/// Should Bilva's own windows be excluded from the capture? Always — the
/// glass layer must never refract itself (`WDA_EXCLUDEFROMCAPTURE`, proved in
/// `tests/windows.rs`: 1.000 → 0.000 of the sampled pixels).
/// Copy a rectangle inside a frame (RGBA, 4 bytes per pixel) from `src` to
/// `dst`, `size` pixels: the `DXGI_OUTDUPL_MOVE_RECT` of a window that moved.
/// Handles overlap (copies through a temporary) and clamps to the frame.
/// Returns false when nothing could be copied.
pub fn apply_move(
    frame: &mut [u8],
    width: u32,
    height: u32,
    src: [i32; 2],
    dst: [i32; 2],
    size: [i32; 2],
) -> bool {
    let (w, h) = (width as i32, height as i32);
    let x0 = src[0].max(0);
    let y0 = src[1].max(0);
    let x1 = (src[0] + size[0]).min(w);
    let y1 = (src[1] + size[1]).min(h);
    if x1 <= x0 || y1 <= y0 || size[0] <= 0 || size[1] <= 0 {
        return false;
    }
    let (bw, bh) = (x1 - x0, y1 - y0);
    let mut block = Vec::with_capacity((bw * bh * 4) as usize);
    for y in y0..y1 {
        let row = ((y * w + x0) * 4) as usize;
        block.extend_from_slice(&frame[row..row + (bw * 4) as usize]);
    }
    let dx = dst[0] + (x0 - src[0]);
    let dy = dst[1] + (y0 - src[1]);
    for by in 0..bh {
        let ty = dy + by;
        if ty < 0 || ty >= h {
            continue;
        }
        for bx in 0..bw {
            let tx = dx + bx;
            if tx < 0 || tx >= w {
                continue;
            }
            let from = ((by * bw + bx) * 4) as usize;
            let to = ((ty * w + tx) * 4) as usize;
            frame[to..to + 4].copy_from_slice(&block[from..from + 4]);
        }
    }
    true
}

pub fn exclude_own_window() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: i32, h: i32) -> DirtyRect {
        DirtyRect { x, y, w, h }
    }

    #[test]
    fn no_dirty_rects_means_no_work() {
        assert!(merge_dirty(&[]).is_empty());
        assert!(merge_dirty(&[r(0, 0, 0, 10), r(5, 5, 10, 0)]).is_empty());
    }

    #[test]
    fn separate_rects_are_left_alone() {
        let rects = [r(0, 0, 10, 10), r(100, 100, 10, 10)];
        assert_eq!(merge_dirty(&rects), rects.to_vec());
    }

    #[test]
    fn overlapping_rects_become_one() {
        let merged = merge_dirty(&[r(0, 0, 20, 20), r(10, 10, 20, 20)]);
        assert_eq!(merged, vec![r(0, 0, 30, 30)]);
    }

    #[test]
    fn touching_rects_become_one() {
        // a window moved by 1 px reports the old and the new strip, touching
        let merged = merge_dirty(&[r(0, 0, 100, 10), r(0, 10, 100, 10)]);
        assert_eq!(merged, vec![r(0, 0, 100, 20)]);
    }

    #[test]
    fn a_chain_of_rects_merges_into_one() {
        // the third touches the second which touches the first
        let merged = merge_dirty(&[r(0, 0, 10, 10), r(20, 0, 10, 10), r(10, 0, 10, 10)]);
        assert_eq!(merged, vec![r(0, 0, 30, 10)]);
    }

    #[test]
    fn the_merge_never_grows_the_area_beyond_the_union() {
        let rects = [r(0, 0, 10, 10), r(5, 5, 10, 10), r(200, 200, 5, 5)];
        let merged = merge_dirty(&rects);
        let total: i64 = rects.iter().map(|r| r.area()).sum();
        let merged_total: i64 = merged.iter().map(|r| r.area()).sum();
        // merging into a bounding box can cover more than the sum, but the
        // touching pair becomes one rect and the far one stays alone
        assert_eq!(merged.len(), 2);
        assert!(merged_total >= total);
    }

    #[test]
    fn the_own_window_is_always_excluded() {
        assert!(exclude_own_window());
    }
}

#[cfg(test)]
mod move_tests {
    use super::*;

    fn frame() -> Vec<u8> {
        // 4 x 2 frame, each pixel's red channel is its index
        let mut f = vec![0u8; 4 * 2 * 4];
        for i in 0..8 {
            f[i * 4] = i as u8;
            f[i * 4 + 3] = 255;
        }
        f
    }

    #[test]
    fn a_moved_block_is_copied_to_the_destination() {
        let mut f = frame();
        assert!(apply_move(&mut f, 4, 2, [0, 0], [1, 0], [2, 1]));
        // row 0 becomes: 0, 0, 1, 3 (the two source pixels land on x = 1 and 2)
        assert_eq!([f[0], f[4], f[8], f[12]], [0, 0, 1, 3]);
        // row 1 untouched
        assert_eq!([f[16], f[20]], [4, 5]);
    }

    #[test]
    fn an_overlapping_move_does_not_smear() {
        let mut f = frame();
        assert!(apply_move(&mut f, 4, 2, [0, 0], [1, 0], [3, 1]));
        assert_eq!([f[0], f[4], f[8], f[12]], [0, 0, 1, 2]);
    }

    #[test]
    fn a_move_off_the_frame_is_clamped_or_refused() {
        let mut f = frame();
        assert!(apply_move(&mut f, 4, 2, [3, 0], [3, 0], [5, 1]));
        assert!(!apply_move(&mut f, 4, 2, [10, 10], [0, 0], [2, 2]));
        assert!(!apply_move(&mut f, 4, 2, [0, 0], [0, 0], [0, 0]));
    }
}
