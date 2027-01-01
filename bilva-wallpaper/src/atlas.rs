//! The 8x12 glyph tiles used by the final pass.
//!
//! The Python rasterises each ASCII character with PIL at 140 px, crops the
//! ink, fits it into a 96x144 cell, box-filters that down to 8x12 and applies
//! a 0.7 gamma. This module does the same with `ab_glyph` and an embedded
//! monospace font, so the build needs no system font.

use ab_glyph::{point, Font, FontRef};

/// DejaVu Sans Mono, Bitstream Vera licence (see `assets/DejaVu-LICENSE.txt`).
const FONT: &[u8] = include_bytes!("../assets/DejaVuSansMono.ttf");

pub const GLYPH_W: usize = 8;
pub const GLYPH_H: usize = 12;
pub const GLYPH_COUNT: usize = 128;

/// Width of the atlas texture: 128 tiles side by side.
pub const ATLAS_W: usize = GLYPH_COUNT * GLYPH_W; // 1024
pub const ATLAS_H: usize = GLYPH_H;

/// The plate the glyph is drawn into, mirroring PIL's 136x192 canvas with the
/// baseline at y = 140 and the pen at x = 68.
const PLATE_W: i32 = 136;
const PLATE_H: i32 = 192;
const PEN_X: f32 = 68.0;
const PEN_Y: f32 = 140.0;
const EM: f32 = 140.0;

pub struct Atlas {
    /// Row-major RGBA-free coverage: `texels[y * ATLAS_W + x]`.
    pub texels: Vec<u8>,
    /// Per-glyph mean coverage in 0..1, used by the halo pass.
    pub mean: Vec<f32>,
}

pub fn build() -> Atlas {
    let font = FontRef::try_from_slice(FONT).expect("embedded font is invalid");

    let mut texels = vec![0u8; ATLAS_W * ATLAS_H];
    let mut mean = vec![0.0f32; GLYPH_COUNT];

    for n in 33u8..127u8 {
        let tile = render_tile(&font, n as char);
        let total: u32 = tile.iter().map(|v| *v as u32).sum();
        mean[n as usize] = total as f32 / (GLYPH_W * GLYPH_H) as f32 / 255.0;

        for y in 0..GLYPH_H {
            for x in 0..GLYPH_W {
                texels[y * ATLAS_W + n as usize * GLYPH_W + x] = tile[y * GLYPH_W + x];
            }
        }
    }

    Atlas { texels, mean }
}

fn render_tile(font: &FontRef<'_>, ch: char) -> [u8; GLYPH_W * GLYPH_H] {
    let mut plate = vec![0u8; (PLATE_W * PLATE_H) as usize];

    let glyph = font
        .glyph_id(ch)
        .with_scale_and_position(EM, point(PEN_X, PEN_Y));

    if let Some(outlined) = font.outline_glyph(glyph) {
        let bounds = outlined.px_bounds();
        outlined.draw(|x, y, coverage| {
            // px_bounds() is absolute: it already includes the pen position
            // (PEN_X, PEN_Y), and draw() hands back coordinates relative to
            // bounds.min. Adding the pen again would push every glyph off the
            // plate and leave the atlas empty.
            let px = bounds.min.x as i32 + x as i32;
            let py = bounds.min.y as i32 + y as i32;
            if px >= 0 && py >= 0 && px < PLATE_W && py < PLATE_H {
                let idx = (py * PLATE_W + px) as usize;
                let v = (coverage * 255.0).round().clamp(0.0, 255.0) as u8;
                if v > plate[idx] {
                    plate[idx] = v;
                }
            }
        });
    }

    // PIL draws the text with stroke_width = 2, i.e. the outline grows two
    // pixels; a radius-2 dilation reproduces that closely (measured against
    // PIL: per-tile max difference 10.7 at radius 2, 23.1 at radius 1).
    let plate = dilate(&plate, PLATE_W, PLATE_H, 2);

    // Ink bounding box, as PIL's getbbox() would report it.
    let (mut x0, mut y0, mut x1, mut y1) = (PLATE_W, PLATE_H, -1i32, -1i32);
    for y in 0..PLATE_H {
        for x in 0..PLATE_W {
            if plate[(y * PLATE_W + x) as usize] > 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x1 < x0 {
        return [0u8; GLYPH_W * GLYPH_H];
    }

    let box_w = x1 - x0 + 1;
    let box_h = y1 - y0 + 1;
    let w = box_w.min(87);
    let h = box_h.min(128);

    let mut top = 4.max((141 - h).min(y0 - 15));
    if ".,'".contains(ch) {
        top = 66;
    }
    if "-~+=*".contains(ch) {
        top = (144 - h) / 2;
    }

    let crop = crop(&plate, PLATE_W, x0, y0, box_w, box_h);
    let scaled = resize_bilinear(
        &crop,
        box_w as usize,
        box_h as usize,
        w as usize,
        h as usize,
    );

    // Paste into a 96x144 cell and box-filter down to 8x12.
    let mut blank = vec![0u8; 96 * 144];
    let left = (96 - w) / 2;
    for y in 0..h {
        let dy = top + y;
        if !(0..144).contains(&dy) {
            continue;
        }
        for x in 0..w {
            let dx = left + x;
            if !(0..96).contains(&dx) {
                continue;
            }
            blank[(dy * 96 + dx) as usize] = scaled[(y * w + x) as usize];
        }
    }

    let mut tile = [0u8; GLYPH_W * GLYPH_H];
    for ty in 0..GLYPH_H {
        for tx in 0..GLYPH_W {
            let mut acc = 0u32;
            for sy in 0..12 {
                for sx in 0..12 {
                    let px = tx * 12 + sx;
                    let py = ty * 12 + sy;
                    acc += blank[py * 96 + px] as u32;
                }
            }
            let avg = acc as f32 / 144.0;
            let v = 255.0 * (avg / 255.0).powf(0.7);
            tile[ty * GLYPH_W + tx] = v.round().clamp(0.0, 255.0) as u8;
        }
    }
    tile
}

fn crop(src: &[u8], stride: i32, x0: i32, y0: i32, w: i32, h: i32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            out[(y * w + x) as usize] = src[((y0 + y) * stride + (x0 + x)) as usize];
        }
    }
    out
}

fn dilate(src: &[u8], w: i32, h: i32, r: i32) -> Vec<u8> {
    let mut out = vec![0u8; src.len()];
    for y in 0..h {
        for x in 0..w {
            let mut m = 0u8;
            for dy in -r..=r {
                for dx in -r..=r {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx >= 0 && ny >= 0 && nx < w && ny < h {
                        m = m.max(src[(ny * w + nx) as usize]);
                    }
                }
            }
            out[(y * w + x) as usize] = m;
        }
    }
    out
}

/// Centre-aligned bilinear resize.
fn resize_bilinear(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    let mut out = vec![0u8; dw * dh];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return out;
    }
    let sx_scale = sw as f32 / dw as f32;
    let sy_scale = sh as f32 / dh as f32;

    for y in 0..dh {
        let sy = (y as f32 + 0.5) * sy_scale - 0.5;
        let y0 = sy.floor();
        let fy = sy - y0;
        let y0 = y0.max(0.0) as usize;
        let y1 = (y0 + 1).min(sh - 1);

        for x in 0..dw {
            let sx = (x as f32 + 0.5) * sx_scale - 0.5;
            let x0 = sx.floor();
            let fx = sx - x0;
            let x0 = x0.max(0.0) as usize;
            let x1 = (x0 + 1).min(sw - 1);

            let p00 = src[y0 * sw + x0] as f32;
            let p10 = src[y0 * sw + x1] as f32;
            let p01 = src[y1 * sw + x0] as f32;
            let p11 = src[y1 * sw + x1] as f32;

            let top = p00 + (p10 - p00) * fx;
            let bottom = p01 + (p11 - p01) * fx;
            let v = top + (bottom - top) * fy;
            out[y * dw + x] = v.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}
