//! Frame geometry, from ascii_wave (`src/consts.rs`).
//!
//! One source of truth: the WGSL constants are generated from these numbers
//! instead of being duplicated (ascii_wave had to keep `consts.rs` and
//! `shaders/prelude.wgsl` in step by hand).

/// Design resolution in pixels.
pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;

/// One character cell, in pixels.
pub const CELL_W: u32 = 8;
pub const CELL_H: u32 = 12;

/// Character grid.
pub const COLS: u32 = WIDTH / CELL_W; // 240
pub const ROWS: u32 = HEIGHT / CELL_H; // 90
pub const CELLS: u32 = COLS * ROWS; // 21600

/// Seconds in one shoreline cycle.
pub const PERIOD: f32 = 14.0;

/// The cell that contains a pixel, or `None` outside the frame.
pub fn cell_at(x: u32, y: u32) -> Option<usize> {
    if x >= WIDTH || y >= HEIGHT {
        return None;
    }
    Some(((y / CELL_H) * COLS + (x / CELL_W)) as usize)
}

/// The top-left pixel of a cell.
pub fn cell_origin(index: usize) -> (u32, u32) {
    let index = index as u32;
    ((index % COLS) * CELL_W, (index / COLS) * CELL_H)
}

/// The work area: the screen rectangle minus a taskbar of `taskbar` px at the
/// bottom (Impossible OS's `wm_compute_usable_outer`, the 48 px bar). Snap and
/// maximise go through this, never through the full screen.
pub fn work_area(screen: [i32; 4], taskbar: i32) -> [i32; 4] {
    let [x, y, w, h] = screen;
    let bar = taskbar.max(0).min(h);
    [x, y, w, h - bar]
}

/// The work area for a screen `[0, 0, w, h]` with a bar of `taskbar` px.
pub fn work_area_of(w: i32, h: i32, taskbar: i32) -> [i32; 4] {
    work_area([0, 0, w, h], taskbar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_is_the_ascii_wave_one() {
        assert_eq!(COLS, 240);
        assert_eq!(ROWS, 90);
        assert_eq!(CELLS, 21_600);
        assert_eq!(COLS * CELL_W, WIDTH);
        assert_eq!(ROWS * CELL_H, HEIGHT);
        assert_eq!(PERIOD, 14.0);
    }

    #[test]
    fn a_cell_spans_its_8x12_pixels() {
        assert_eq!(cell_at(0, 0), Some(0));
        assert_eq!(cell_at(7, 11), Some(0));
        assert_eq!(cell_at(8, 0), Some(1));
        assert_eq!(cell_at(0, 12), Some(COLS as usize));
        assert_eq!(cell_at(WIDTH - 1, HEIGHT - 1), Some(CELLS as usize - 1));
    }

    #[test]
    fn pixels_outside_the_frame_have_no_cell() {
        assert_eq!(cell_at(WIDTH, 0), None);
        assert_eq!(cell_at(0, HEIGHT), None);
        assert_eq!(cell_at(WIDTH, HEIGHT), None);
    }

    #[test]
    fn cell_origin_round_trips_through_cell_at() {
        for index in [0, 1, 239, 240, 12_345, CELLS as usize - 1] {
            let (x, y) = cell_origin(index);
            assert!(x < WIDTH && y < HEIGHT);
            assert_eq!(cell_at(x, y), Some(index));
        }
    }

    #[test]
    fn the_work_area_is_the_screen_minus_the_bar() {
        assert_eq!(work_area_of(1920, 1080, 48), [0, 0, 1920, 1032]);
        assert_eq!(work_area_of(1920, 1080, 0), [0, 0, 1920, 1080]);
        // a bar taller than the screen cannot make the area negative
        assert_eq!(work_area_of(800, 100, 500), [0, 0, 800, 0]);
    }
}
