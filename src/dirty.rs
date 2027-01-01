//! Cached-acrylic dirty rectangles — Impossible OS's `gfx_cached_acrylic`
//! idea: compare the new backdrop with the cached one row by row, shrink the
//! change to one box, and expand it by 3 × the blur radius (three blur passes
//! spread a change by 3r) plus the same again as input margin, so a static
//! desktop costs no blur work.

/// The bounding box of the pixels that differ between two RGBA frames, as
/// `[x, y, w, h]`. `None` when the frames are identical.
pub fn changed_box(prev: &[u8], next: &[u8], width: u32, height: u32) -> Option<[u32; 4]> {
    let (w, h) = (width as usize, height as usize);
    if prev.len() < w * h * 4 || next.len() < w * h * 4 {
        return None;
    }
    let row = w * 4;
    let mut top = h;
    let mut bottom = 0usize;
    let mut left = w;
    let mut right = 0usize;
    for y in 0..h {
        let a = &prev[y * row..(y + 1) * row];
        let b = &next[y * row..(y + 1) * row];
        if a == b {
            continue;
        }
        top = top.min(y);
        bottom = y + 1;
        // the first and last differing column in this row
        for x in 0..w {
            let i = x * 4;
            if a[i..i + 4] != b[i..i + 4] {
                left = left.min(x);
                break;
            }
        }
        for x in (0..w).rev() {
            let i = x * 4;
            if a[i..i + 4] != b[i..i + 4] {
                right = right.max(x + 1);
                break;
            }
        }
    }
    if top >= bottom {
        return None;
    }
    Some([
        left as u32,
        top as u32,
        (right - left) as u32,
        (bottom - top) as u32,
    ])
}

/// Expand a box by `by` px on every side and clamp it to the screen.
pub fn expand(box_: [u32; 4], by: u32, screen: [u32; 2]) -> [u32; 4] {
    let [x, y, w, h] = box_;
    let x0 = x.saturating_sub(by);
    let y0 = y.saturating_sub(by);
    let x1 = (x + w + by).min(screen[0]);
    let y1 = (y + h + by).min(screen[1]);
    [x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)]
}

/// The patch a blur of `radius` px needs to be recomputed when `box_` changed:
/// 3 × radius to cover the spread of three blur passes, and another 3 ×
/// radius of input margin (Impossible OS's recipe).
pub fn blur_patch(box_: [u32; 4], radius: u32, screen: [u32; 2]) -> [u32; 4] {
    expand(box_, radius * 6, screen)
}

/// Is the patch cheaper than the whole screen (so it is worth uploading only
/// the patch)?
pub fn is_worth_patching(patch: [u32; 4], screen: [u32; 2]) -> bool {
    let whole = screen[0] as u64 * screen[1] as u64;
    let part = patch[2] as u64 * patch[3] as u64;
    part * 2 < whole
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u32, h: u32, fill: u8) -> Vec<u8> {
        vec![fill; (w * h * 4) as usize]
    }

    #[test]
    fn identical_frames_have_no_dirty_box() {
        let a = frame(64, 32, 10);
        let b = frame(64, 32, 10);
        assert_eq!(changed_box(&a, &b, 64, 32), None);
    }

    #[test]
    fn one_changed_pixel_gives_a_one_pixel_box() {
        let a = frame(64, 32, 10);
        let mut b = a.clone();
        let i = (7 * 64 + 20) * 4;
        b[i] = 200;
        assert_eq!(changed_box(&a, &b, 64, 32), Some([20, 7, 1, 1]));
    }

    #[test]
    fn a_changed_rect_is_the_bounding_box() {
        let a = frame(64, 32, 10);
        let mut b = a.clone();
        for y in 5..12 {
            for x in 3..9 {
                let i = (y * 64 + x) * 4;
                b[i] = 99;
            }
        }
        assert_eq!(changed_box(&a, &b, 64, 32), Some([3, 5, 6, 7]));
    }

    #[test]
    fn the_patch_expands_by_six_radii_and_clamps() {
        let patch = blur_patch([10, 10, 4, 4], 5, [64, 32]);
        assert_eq!(patch, [0, 0, 44, 32]);
        // clamped to the screen
        let edge = blur_patch([60, 28, 4, 4], 5, [64, 32]);
        assert_eq!(edge, [30, 0, 34, 32]);
    }

    #[test]
    fn a_small_patch_is_worth_it_and_a_full_screen_one_is_not() {
        assert!(is_worth_patching([0, 0, 10, 10], [1920, 1080]));
        assert!(!is_worth_patching([0, 0, 1920, 1080], [1920, 1080]));
    }
}
