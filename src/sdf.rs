//! Signed distance fields from a coverage bitmap — the texture the glass
//! shader's text shape samples (`TODO.md` Phase 3, "Text layer").
//!
//! `coverage_to_sdf` turns a glyph's anti-aliased coverage (0..255, as a
//! rasteriser gives it) into a signed distance in pixels: negative inside the
//! ink, positive outside. The shader divides it by `SDF_RANGE` (512) — the
//! same unit `src/text.rs` uses.

/// How far a pixel's distance may be before it stops mattering.
const FAR: f32 = 1.0e6;

/// A chamfer distance transform: for every pixel, the distance (in pixels) to
/// the nearest edge of the ink, signed — negative inside, positive outside.
///
/// `coverage` is row-major, `width` x `height`, 0..255; ink is `>= 128`.
pub fn coverage_to_sdf(coverage: &[u8], width: usize, height: usize) -> Vec<f32> {
    let n = width * height;
    if n == 0 || coverage.len() < n {
        return Vec::new();
    }
    let inside: Vec<bool> = coverage[..n].iter().map(|&c| c >= 128).collect();
    let any_ink = inside.iter().any(|&i| i);
    let any_gap = inside.iter().any(|&i| !i);
    if !any_ink {
        return vec![FAR; n];
    }
    if !any_gap {
        return vec![-FAR; n];
    }

    // boundary pixels: ink with a non-ink 4-neighbour, or the reverse
    let mut dist = vec![FAR; n];
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let me = inside[i];
            let mut edge = false;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                let other = if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                    me // the bitmap edge is not an ink edge: it continues the pixel
                } else {
                    inside[ny as usize * width + nx as usize]
                };
                if other != me {
                    edge = true;
                    break;
                }
            }
            if edge {
                dist[i] = 0.0;
            }
        }
    }

    const D: f32 = 1.0;
    const D2: f32 = std::f32::consts::SQRT_2;

    // forward pass: top-left to bottom-right
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let mut d = dist[i];
            if x > 0 {
                d = d.min(dist[i - 1] + D);
            }
            if y > 0 {
                d = d.min(dist[i - width] + D);
                if x > 0 {
                    d = d.min(dist[i - width - 1] + D2);
                }
                if x + 1 < width {
                    d = d.min(dist[i - width + 1] + D2);
                }
            }
            dist[i] = d;
        }
    }
    // backward pass: bottom-right to top-left
    for y in (0..height).rev() {
        for x in (0..width).rev() {
            let i = y * width + x;
            let mut d = dist[i];
            if x + 1 < width {
                d = d.min(dist[i + 1] + D);
            }
            if y + 1 < height {
                d = d.min(dist[i + width] + D);
                if x + 1 < width {
                    d = d.min(dist[i + width + 1] + D2);
                }
                if x > 0 {
                    d = d.min(dist[i + width - 1] + D2);
                }
            }
            dist[i] = d;
        }
    }

    // inside negative, outside positive; a pixel on the edge sits at ±0.5
    // (d = 0 means "this pixel is the boundary", half a pixel from the edge)
    for i in 0..n {
        let d = dist[i].min(FAR) + 0.5;
        dist[i] = if inside[i] { -d } else { d };
    }
    dist
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filled_square_has_ink_inside_and_air_outside() {
        let (w, h) = (32usize, 32usize);
        let mut cov = vec![0u8; w * h];
        for y in 10..22 {
            for x in 10..22 {
                cov[y * w + x] = 255;
            }
        }
        let sdf = coverage_to_sdf(&cov, w, h);
        assert_eq!(sdf.len(), w * h);
        // the centre of the square is inside by a few pixels
        let centre = sdf[16 * w + 16];
        assert!(centre < 0.0, "centre {centre}");
        assert!(centre.abs() > 4.0, "centre should be deep inside: {centre}");
        // the far corner is outside
        let corner = sdf[0];
        assert!(corner > 8.0, "corner {corner}");
    }

    #[test]
    fn the_edge_of_the_ink_is_near_zero() {
        let (w, h) = (16usize, 16usize);
        let mut cov = vec![0u8; w * h];
        for y in 0..16 {
            for x in 0..8 {
                cov[y * w + x] = 255; // left half inked
            }
        }
        let sdf = coverage_to_sdf(&cov, w, h);
        // x = 7 is the last ink column: about half a pixel inside
        assert!(sdf[8 * w + 7].abs() < 1.0, "{}", sdf[8 * w + 7]);
        // x = 8 is the first air column: about half a pixel outside
        assert!(sdf[8 * w + 8].abs() < 1.0, "{}", sdf[8 * w + 8]);
    }

    #[test]
    fn an_empty_bitmap_is_all_air() {
        let sdf = coverage_to_sdf(&[0u8; 16], 4, 4);
        assert!(sdf.iter().all(|&d| d > 0.0));
    }

    #[test]
    fn a_full_bitmap_is_all_ink() {
        let sdf = coverage_to_sdf(&[255u8; 16], 4, 4);
        assert!(sdf.iter().all(|&d| d < 0.0));
    }

    #[test]
    fn a_short_or_empty_buffer_is_handled() {
        assert!(coverage_to_sdf(&[], 4, 4).is_empty());
        assert!(coverage_to_sdf(&[255u8; 3], 4, 4).is_empty());
        assert!(coverage_to_sdf(&[255u8; 16], 0, 0).is_empty());
    }
}
