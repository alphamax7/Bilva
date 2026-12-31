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
    fn flow_sd_of_two_touching_shapes_is_less_than_the_minimum() {
        // two shapes at the same distance, k = 1: 0 - ln(2)
        near(flow_sd(0.0, &[0.0], 1.0), -0.693147);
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
}
