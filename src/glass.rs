//! The glass shader's maths, ported from BubuOS `shader/glass.hlsl` (MIT).
//!
//! These are the functions the WGSL port (`TODO.md` Phase 3) has to match.
//! They are plain Rust so they can be tested without a GPU; the reference
//! values in the tests below are computed from the HLSL formulas, not from
//! this port.

/// Signed distance to a rounded rectangle with "continuous" (squircle)
/// corners — `sdRoundRect` in `glass.hlsl`.
///
/// `p` is relative to the centre, `b` the half extents, `r` the corner
/// radius, all in CSS px. Negative inside. The corner exponent grows with the
/// radius: a pill (`r` = half the short side) stays a true circle, a small
/// radius on a big rectangle becomes a superellipse.
pub fn sd_round_rect(p: [f32; 2], b: [f32; 2], r: f32) -> f32 {
    let k = ((b[0].min(b[1]) / r.max(0.01) - 1.0) / 0.4).clamp(0.0, 1.0);
    if k > 0.001 && r > 0.5 {
        let big_r = r * (1.0 + 0.4 * k);
        let n = 2.0 + 0.96 * k;
        let qx = p[0].abs() - b[0] + big_r;
        let qy = p[1].abs() - b[1] + big_r;
        let mut d = qx.max(qy);
        if qx.min(qy) > 0.0 {
            d = (qx.abs().powf(n) + qy.abs().powf(n)).powf(1.0 / n);
        }
        d - big_r
    } else {
        let dx = p[0].abs() - b[0] + r;
        let dy = p[1].abs() - b[1] + r;
        dx.max(dy).min(0.0)
            + (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt()
            - r
    }
}

/// The exponential "lens" profile from `PSMain`: strongest bend right at the
/// rim, dying out within a few pixels.
///
/// `d_edge` is the distance inside the rim, `edge_thickness` the falloff
/// length, both in CSS px.
pub fn lens_slope(d_edge: f32, edge_thickness: f32) -> f32 {
    (-d_edge / edge_thickness).exp() / edge_thickness
}

/// How far the backdrop is sampled from, in CSS px, along the SDF normal:
/// `slope * refractionStrength * 120`, the offset `glass.hlsl` builds before
/// dividing by the capture size.
pub fn refraction_offset(d_edge: f32, edge_thickness: f32, refraction_strength: f32) -> f32 {
    lens_slope(d_edge, edge_thickness) * refraction_strength * 120.0
}

/// Exponential smooth-minimum over a shape and its neighbours — `FlowSd` in
/// the WebGL build of the shader (`docs/glass.js`).
///
/// `d0` is this shape's distance, `others` the neighbours' distances, `k` the
/// blend radius. With no neighbours this is `d0`; with several shapes the
/// result is the union, rounded at the joints, and always at most the plain
/// `min`.
pub fn flow_sd(d0: f32, others: &[f32], k: f32) -> f32 {
    // FlowSd clamps the blend radius: a zero k would divide by zero (NaN).
    let k = k.max(0.05);
    let m = others.iter().copied().fold(d0, f32::min);
    let mut s = ((m - d0) / k).exp();
    for &d in others {
        s += ((m - d) / k).exp();
    }
    m - k * s.ln()
}

/// Blended opacity at a pixel where several shapes meet — the second component
/// of `FlowOwn`. `opacities` is the neighbours' opacity, same length as
/// `others`; `own_opacity` is this shape's.
///
/// With every shape equally opaque the result is that opacity, wherever the
/// pixel is.
pub fn flow_opacity(
    d0: f32,
    own_opacity: f32,
    others: &[f32],
    opacities: &[f32],
    k: f32,
) -> f32 {
    debug_assert_eq!(others.len(), opacities.len());
    let k = k.max(0.05);
    let m = others.iter().copied().fold(d0, f32::min);
    let mut w = ((m - d0) / k).exp();
    let mut a = w * own_opacity;
    for (&d, &o) in others.iter().zip(opacities) {
        let q = ((m - d) / k).exp();
        w += q;
        a += q * o;
    }
    a / w
}

/// Whether this shape is the nearest one at a pixel — the first component of
/// `FlowOwn`. Ties go to this shape (the caller draws it first).
pub fn flow_own(d0: f32, others: &[f32]) -> bool {
    others.iter().all(|&d| d >= d0)
}

/// Anti-aliased coverage of the glass shape at a pixel: `saturate(0.5 - sd * dpr)`.
/// One device pixel of transition at the edge; 1 inside, 0 outside.
pub fn coverage(sd: f32, dpr: f32) -> f32 {
    (0.5 - sd * dpr).clamp(0.0, 1.0)
}

/// The three sample multipliers for the chromatic split: red looks further
/// out, blue further in, green straight through (`uvR/uvG/uvB` in PSMain).
pub fn chromatic_offsets(aberration: f32) -> [f32; 3] {
    [
        1.0 + aberration * 4.0,
        1.0,
        1.0 - aberration * 4.0,
    ]
}

/// The Gaussian CDF approximation the drop shadow is built from — `Cdf` in
/// `glass.hlsl` (Abramowitz & Stegun 26.2.17).
pub fn cdf(z: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.2316419 * z.abs());
    let q = 0.3989423
        * (-0.5 * z * z).exp()
        * t
        * (0.3193815
            + t * (-0.3565638 + t * (1.781478 + t * (-1.821256 + t * 1.330274))));
    if z > 0.0 {
        1.0 - q
    } else {
        q
    }
}

/// Drop-shadow alpha at a pixel `sd` px outside the shape:
/// `shadowOpacity * exp(-max(sd, 0) / shadowSoftness)`.
pub fn shadow_alpha(sd: f32, shadow_opacity: f32, shadow_softness: f32) -> f32 {
    shadow_opacity * (-sd.max(0.0) / shadow_softness).exp()
}

/// Premultiplied "over": the glass on top of its shadow, then faded by the
/// overall opacity (`uF.w`). Returns premultiplied RGBA, ready to blend with
/// `ONE, ONE_MINUS_SRC_ALPHA`.
pub fn premultiplied_over(
    glass_rgb: [f32; 3],
    cov: f32,
    shadow_a: f32,
    opacity: f32,
) -> [f32; 4] {
    let k = 1.0 - cov;
    [
        glass_rgb[0] * cov * opacity,
        glass_rgb[1] * cov * opacity,
        glass_rgb[2] * cov * opacity,
        (cov + shadow_a * k) * opacity,
    ]
}

/// Blur taps: 20 in the full path, 8 in the "performance mode" (`uK.w`) that
/// integrated graphics get (`PROBLEMS.md` §11).
pub fn blur_taps(performance_mode: bool) -> u32 {
    if performance_mode {
        8
    } else {
        20
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: [f32; 2] = [50.0, 20.0]; // half extents of a 100 x 40 glass item
    const R: f32 = 10.0;

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    #[test]
    fn round_rect_centre_is_the_distance_to_the_nearest_edge() {
        near(sd_round_rect([0.0, 0.0], B, R), -20.0);
    }

    #[test]
    fn round_rect_is_zero_on_the_edge() {
        near(sd_round_rect([50.0, 0.0], B, R), 0.0);
        near(sd_round_rect([0.0, 20.0], B, R), 0.0);
    }

    #[test]
    fn round_rect_corner_uses_the_squircle() {
        // 3.694054 is the HLSL value at the corner of a 100 x 40 rect with r = 10
        near(sd_round_rect([50.0, 20.0], B, R), 3.694054);
        near(sd_round_rect([60.0, 30.0], B, R), 16.332665);
    }

    #[test]
    fn round_rect_inside_near_the_corner() {
        near(sd_round_rect([45.0, 15.0], B, R), -2.625251);
        near(sd_round_rect([30.0, 10.0], B, R), -10.0);
    }

    #[test]
    fn round_rect_is_symmetric() {
        for p in [[12.0, 7.0], [-12.0, 7.0], [12.0, -7.0], [-12.0, -7.0]] {
            near(sd_round_rect(p, B, R), sd_round_rect([12.0, 7.0], B, R));
        }
    }

    #[test]
    fn round_rect_falls_back_to_a_plain_rounded_rect_for_tiny_radii() {
        // r <= 0.5 takes the second branch of sdRoundRect
        near(sd_round_rect([0.0, 0.0], B, 0.25), -20.0);
        near(sd_round_rect([60.0, 0.0], B, 0.25), 10.0);
    }

    #[test]
    fn lens_slope_is_strongest_at_the_rim() {
        near(lens_slope(0.0, 5.0), 0.2);
        near(lens_slope(5.0, 5.0), 0.073576);
        assert!(lens_slope(0.0, 5.0) > lens_slope(1.0, 5.0));
    }

    #[test]
    fn refraction_offset_scales_with_strength() {
        // 0.2 * 2.15 * 120 = 51.6 CSS px at the rim
        near(refraction_offset(0.0, 5.0, 2.15), 51.6);
        near(refraction_offset(0.0, 5.0, 0.0), 0.0);
    }

    #[test]
    fn flow_sd_without_neighbours_is_the_shape() {
        near(flow_sd(-3.0, &[], 1.0), -3.0);
    }

    #[test]
    fn a_zero_blend_radius_does_not_produce_nan() {
        // FlowSd clamps k to 0.05; without the clamp this was 0/0
        near(flow_sd(-3.0, &[], 0.0), -3.0);
        assert!(flow_sd(0.0, &[0.0], 0.0).is_finite());
        assert!(flow_opacity(-3.0, 1.0, &[], &[], 0.0).is_finite());
        near(flow_opacity(-3.0, 0.5, &[], &[], 0.0), 0.5);
    }

    #[test]
    fn flow_sd_of_two_touching_shapes_is_less_than_the_minimum() {
        // two shapes at the same distance, k = 1: 0 - ln(2)
        near(flow_sd(0.0, &[0.0], 1.0), -std::f32::consts::LN_2);
        near(flow_sd(0.0, &[0.0, 0.0], 1.0), -1.098612);
        assert!(flow_sd(0.0, &[0.0], 1.0) <= 0.0);
    }

    #[test]
    fn flow_sd_approaches_the_plain_min_far_from_the_joint() {
        // 40 units apart with k = 1: the neighbour contributes nothing
        near(flow_sd(0.0, &[40.0], 1.0), 0.0);
    }

    #[test]
    fn flow_opacity_of_equal_shapes_is_that_opacity() {
        near(flow_opacity(0.0, 0.5, &[0.0, 2.0], &[0.5, 0.5], 1.0), 0.5);
    }

    #[test]
    fn flow_opacity_follows_the_nearer_shape() {
        // a shape at 0 is fully inside (opacity 1), the neighbour far away (0)
        let a = flow_opacity(0.0, 1.0, &[20.0], &[0.0], 1.0);
        assert!(a > 0.99, "{a}");
    }

    #[test]
    fn flow_own_is_the_nearest_shape() {
        assert!(flow_own(1.0, &[2.0, 3.0]));
        assert!(!flow_own(3.0, &[1.0]));
        assert!(flow_own(1.0, &[1.0]));
    }

    #[test]
    fn coverage_is_one_inside_and_zero_outside() {
        near(coverage(-1.0, 1.0), 1.0);
        near(coverage(0.0, 1.0), 0.5);
        near(coverage(0.5, 1.0), 0.0);
        near(coverage(1.0, 1.0), 0.0);
        // the transition is one device pixel wide at any dpr
        near(coverage(0.0, 2.0), 0.5);
        near(coverage(0.2, 2.0), 0.1);
    }

    #[test]
    fn chromatic_split_is_symmetric_around_green() {
        assert_eq!(chromatic_offsets(0.0), [1.0, 1.0, 1.0]);
        let c = chromatic_offsets(0.02);
        near(c[0], 1.08);
        near(c[1], 1.0);
        near(c[2], 0.92);
        near(c[0] - 1.0, 1.0 - c[2]);
    }

    #[test]
    fn cdf_matches_the_gaussian() {
        near(cdf(0.0), 0.5);
        near(cdf(1.0), 0.841345);
        near(cdf(-1.0), 0.158655);
        near(cdf(2.0), 0.97725);
        near(cdf(3.0), 0.99865);
        near(cdf(-2.0), 1.0 - cdf(2.0));
    }

    #[test]
    fn shadow_fades_with_distance() {
        near(shadow_alpha(-5.0, 0.2, 8.0), 0.2); // inside: full
        near(shadow_alpha(0.0, 0.2, 8.0), 0.2); // on the edge: full
        near(shadow_alpha(8.0, 0.2, 8.0), 0.2 * 0.367879); // exp(-1)
        assert!(shadow_alpha(16.0, 0.2, 8.0) < shadow_alpha(8.0, 0.2, 8.0));
    }

    #[test]
    fn premultiplied_over_puts_glass_on_top_of_shadow() {
        // fully covered, no shadow, opaque: the glass colour as it is
        assert_eq!(
            premultiplied_over([0.2, 0.4, 0.6], 1.0, 0.0, 1.0),
            [0.2, 0.4, 0.6, 1.0]
        );
        // nothing covered: only the shadow's alpha
        let a = premultiplied_over([0.2, 0.4, 0.6], 0.0, 0.5, 1.0);
        assert_eq!(a, [0.0, 0.0, 0.0, 0.5]);
        // half covered: shadow shows through the other half
        let b = premultiplied_over([1.0, 1.0, 1.0], 0.5, 0.5, 1.0);
        near(b[0], 0.5);
        near(b[3], 0.5 + 0.5 * 0.5);
        // overall opacity fades everything, alpha included
        let c = premultiplied_over([0.2, 0.4, 0.6], 1.0, 0.0, 0.5);
        near(c[0], 0.1);
        near(c[3], 0.5);
    }

    #[test]
    fn blur_taps_drop_in_performance_mode() {
        assert_eq!(blur_taps(false), 20);
        assert_eq!(blur_taps(true), 8);
    }
}
