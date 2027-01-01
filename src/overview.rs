//! Overview and app switcher — `TODO.md` Phase 4: laying window previews
//! out in a grid.

/// A window to preview.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowPreview {
    pub title: String,
    /// The window's rectangle on screen.
    pub rect: [i32; 4],
}

/// A preview tile: the screen rectangle the thumbnail occupies and the index
/// of the window it shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile {
    pub window: usize,
    pub rect: [i32; 4],
}

/// Lay the previews out in a grid inside `area` (x, y, w, h), keeping each
/// window's aspect ratio and fitting the column count to the screen.
pub fn grid_layout(previews: &[WindowPreview], area: [i32; 4], gap: i32) -> Vec<Tile> {
    let n = previews.len();
    if n == 0 {
        return Vec::new();
    }
    let cols = (n as f32).sqrt().ceil() as i32;
    let rows = (n as i32 + cols - 1) / cols;
    let cell_w = (area[2] - gap * (cols - 1)) / cols;
    let cell_h = (area[3] - gap * (rows - 1)) / rows;

    let mut tiles = Vec::with_capacity(n);
    for (i, preview) in previews.iter().enumerate() {
        let col = (i as i32) % cols;
        let row = (i as i32) / cols;
        let cx = area[0] + col * (cell_w + gap);
        let cy = area[1] + row * (cell_h + gap);

        // fit the window's aspect ratio inside the cell
        let w = preview.rect[2].max(1) as f32;
        let h = preview.rect[3].max(1) as f32;
        let scale = (cell_w as f32 / w).min(cell_h as f32 / h);
        let tw = (w * scale) as i32;
        let th = (h * scale) as i32;
        tiles.push(Tile {
            window: i,
            rect: [cx + (cell_w - tw) / 2, cy + (cell_h - th) / 2, tw, th],
        });
    }
    tiles
}

/// Which preview is under a point (the app switcher's selection).
pub fn tile_at(tiles: &[Tile], x: i32, y: i32) -> Option<usize> {
    tiles
        .iter()
        .find(|t| {
            x >= t.rect[0]
                && y >= t.rect[1]
                && x < t.rect[0] + t.rect[2]
                && y < t.rect[1] + t.rect[3]
        })
        .map(|t| t.window)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn previews(n: usize) -> Vec<WindowPreview> {
        (0..n)
            .map(|i| WindowPreview {
                title: format!("w{i}"),
                rect: [0, 0, 800, 600],
            })
            .collect()
    }

    #[test]
    fn no_windows_no_tiles() {
        assert!(grid_layout(&[], [0, 0, 1920, 1080], 16).is_empty());
    }

    #[test]
    fn four_windows_make_a_two_by_two_grid() {
        let tiles = grid_layout(&previews(4), [0, 0, 1000, 600], 0);
        assert_eq!(tiles.len(), 4);
        // the cells are 500x300; a 800x600 window fits at 0.5 and is centred
        assert_eq!(tiles[0].rect, [50, 0, 400, 300]);
        assert_eq!(tiles[3].rect, [550, 300, 400, 300]);
    }

    #[test]
    fn tiles_stay_inside_the_area() {
        let area = [100, 50, 1600, 900];
        let tiles = grid_layout(&previews(5), area, 16);
        for t in &tiles {
            assert!(t.rect[0] >= area[0] && t.rect[1] >= area[1], "{:?}", t.rect);
            assert!(t.rect[0] + t.rect[2] <= area[0] + area[2], "{:?}", t.rect);
            assert!(t.rect[1] + t.rect[3] <= area[1] + area[3], "{:?}", t.rect);
        }
    }

    #[test]
    fn the_aspect_ratio_is_kept() {
        // a very wide window in a square cell keeps its shape
        let wide = vec![WindowPreview {
            title: "wide".into(),
            rect: [0, 0, 1600, 400],
        }];
        let tiles = grid_layout(&wide, [0, 0, 800, 800], 0);
        let r = tiles[0].rect;
        assert!((r[2] as f32 / r[3] as f32 - 4.0).abs() < 0.05, "{r:?}");
    }

    #[test]
    fn a_point_finds_its_tile() {
        let tiles = grid_layout(&previews(4), [0, 0, 1000, 600], 0);
        assert_eq!(tile_at(&tiles, 100, 100), Some(0));
        assert_eq!(tile_at(&tiles, 700, 400), Some(3));
        assert_eq!(tile_at(&tiles, 10, 10), None); // the gutter beside a tile
        assert_eq!(tile_at(&tiles, 2000, 2000), None);
    }

    #[test]
    fn a_zero_sized_window_does_not_divide_by_zero() {
        let odd = vec![WindowPreview {
            title: "zero".into(),
            rect: [0, 0, 0, 0],
        }];
        let tiles = grid_layout(&odd, [0, 0, 800, 600], 0);
        assert_eq!(tiles.len(), 1);
        assert!(tiles[0].rect[2] > 0 && tiles[0].rect[3] > 0);
    }
}
