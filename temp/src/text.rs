//! SDF text for the glass — the text shape of `glass.hlsl` (uI.x = 2).
//!
//! The text SDF is a texture of `vec2`: x = distance, y = smoothed distance
//! (for normals), both in units of `SDF_RANGE` (512) SDF pixels. The shader
//! turns a sample into CSS pixels with `uJ.x` (css px per SDF px), and the
//! same 1-device-pixel coverage edge as the rest of the glass.

/// Distance in SDF px that a stored value of 1.0 stands for — `SDF_RANGE` in
/// `glass.hlsl`.
pub const SDF_RANGE: f32 = 512.0;

/// One texel of the SDF texture: x = distance, y = smoothed distance.
pub type Texel = [f32; 2];

/// Bilinear sample at normalised coordinates (u, v), clamped at the edges.
/// `texels` is row-major, `width` × `height`.
pub fn sample(texels: &[Texel], width: usize, height: usize, u: f32, v: f32) -> Texel {
    if width == 0 || height == 0 || texels.len() < width * height {
        return [0.0, 0.0];
    }
    // texel centres sit at (i + 0.5) / width
    // clamp to the texel centres so the edges repeat the border texel
    let x = (u.clamp(0.0, 1.0) * width as f32 - 0.5).clamp(0.0, (width - 1) as f32);
    let y = (v.clamp(0.0, 1.0) * height as f32 - 0.5).clamp(0.0, (height - 1) as f32);
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;

    let ix0 = x0.max(0.0) as usize;
    let iy0 = y0.max(0.0) as usize;
    let ix1 = (ix0 + 1).min(width - 1);
    let iy1 = (iy0 + 1).min(height - 1);
    let ix0 = ix0.min(width - 1);
    let iy0 = iy0.min(height - 1);

    let at = |i: usize, j: usize| -> Texel { texels[j * width + i] };
    let a = at(ix0, iy0);
    let b = at(ix1, iy0);
    let c = at(ix0, iy1);
    let d = at(ix1, iy1);

    let top = [
        a[0] + (b[0] - a[0]) * fx,
        a[1] + (b[1] - a[1]) * fx,
    ];
    let bottom = [
        c[0] + (d[0] - c[0]) * fx,
        c[1] + (d[1] - c[1]) * fx,
    ];
    [
        top[0] + (bottom[0] - top[0]) * fy,
        top[1] + (bottom[1] - top[1]) * fy,
    ]
}

/// The sample in CSS pixels: `value * SDF_RANGE * css_per_sdf` (the shader's
/// `uJ.x` is css px per SDF px).
pub fn to_css(texel: Texel, css_per_sdf: f32) -> [f32; 2] {
    [
        texel[0] * SDF_RANGE * css_per_sdf,
        texel[1] * SDF_RANGE * css_per_sdf,
    ]
}

/// The anti-aliased coverage of a text SDF distance in CSS px — the same
/// 1-device-pixel edge as `bilva::glass::coverage`.
pub fn coverage(sd_css: f32, dpr: f32) -> f32 {
    (0.5 - sd_css * dpr).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 2;
    const H: usize = 2;
    // a 2x2 texture: top-left 0, top-right 1, bottom-left 2, bottom-right 3
    fn tex() -> Vec<Texel> {
        vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0], [3.0, 3.0]]
    }

    #[test]
    fn a_texel_centre_returns_that_texel() {
        let t = tex();
        let s = sample(&t, W, H, 0.25, 0.25); // centre of texel (0,0)
        assert!((s[0] - 0.0).abs() < 1e-6);
        let s = sample(&t, W, H, 0.75, 0.75); // centre of texel (1,1)
        assert!((s[0] - 3.0).abs() < 1e-6);
    }

    #[test]
    fn between_texels_it_averages() {
        let t = tex();
        let s = sample(&t, W, H, 0.5, 0.5); // exactly between the four
        assert!((s[0] - 1.5).abs() < 1e-6, "{:?}", s);
    }

    #[test]
    fn the_edges_clamp() {
        let t = tex();
        let s = sample(&t, W, H, 0.0, 0.0);
        assert!((s[0] - 0.0).abs() < 1e-6);
        let s = sample(&t, W, H, 1.0, 1.0);
        assert!((s[0] - 3.0).abs() < 1e-6);
    }

    #[test]
    fn an_empty_texture_is_zero() {
        assert_eq!(sample(&[], 0, 0, 0.5, 0.5), [0.0, 0.0]);
    }

    #[test]
    fn a_short_texture_is_zero_instead_of_panicking() {
        // 2x2 declared, only two texels given
        assert_eq!(sample(&[[1.0, 1.0], [2.0, 2.0]], 2, 2, 0.75, 0.75), [0.0, 0.0]);
    }

    #[test]
    fn a_full_texel_is_one_sdf_range_in_css_px() {
        let css = to_css([1.0, 1.0], 1.0);
        assert!((css[0] - SDF_RANGE).abs() < 1e-6);
        // half the css px per SDF px: half the distance
        let half = to_css([1.0, 1.0], 0.5);
        assert!((half[0] - SDF_RANGE / 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_text_edge_is_one_device_pixel_wide() {
        // inside by a pixel: covered; outside by a pixel: not
        assert_eq!(coverage(-1.0, 1.0), 1.0);
        assert_eq!(coverage(1.0, 1.0), 0.0);
        assert!((coverage(0.0, 1.0) - 0.5).abs() < 1e-6);
        // at 2x dpr the same CSS distance covers half a device pixel less
        assert!((coverage(0.25, 2.0) - 0.0).abs() < 1e-6);
    }
}
