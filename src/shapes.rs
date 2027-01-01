//! The shape switch of `glass.hlsl`: rounded rect, pill, speech bubble —
//! the SDF side of `TODO.md` Phase 3's "shape switch".
//!
//! The rounded rect lives in `bilva::glass`; this adds the speech bubble
//! (`BubbleSd` in the shader, with its tail) and the pill (a rounded rect
//! whose radius is the short half-size).

use crate::glass::sd_round_rect;

/// A speech bubble's tail: where it sits along x (from the centre), how tall
/// it is, and which way it points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tail {
    /// Horizontal position of the tail, from the centre of the bubble.
    pub x: f32,
    /// Tail height.
    pub height: f32,
    /// True: points down (the label hangs above); false: up.
    pub down: bool,
}

/// Which way a bubble's tail points (BubuOS's `uJ.z`: 1 below, -1 above,
/// 2 right, -2 left).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TailDir {
    Down,
    Up,
    Right,
    Left,
}

impl TailDir {
    /// The `uJ.z` value the shader reads.
    pub fn z(self) -> f32 {
        match self {
            TailDir::Down => 1.0,
            TailDir::Up => -1.0,
            TailDir::Right => 2.0,
            TailDir::Left => -2.0,
        }
    }
}

/// `bubble_sd` for any of the four tail directions: a side tail swaps the axes
/// and halves its reach, exactly as `bubble_sd` in `glass.wgsl` does.
pub fn bubble_sd_dir(
    p: [f32; 2],
    half: [f32; 2],
    radius: f32,
    dir: TailDir,
    x: f32,
    height: f32,
) -> f32 {
    let (pp, hh, z) = match dir {
        TailDir::Down => (p, half, 1.0),
        TailDir::Up => (p, half, -1.0),
        // BubuOS's uJ.z is ±2 for a side tail; after the axis swap the sign
        // normalises to ±1 (the *0.5 in its shader is that normalisation)
        TailDir::Right => ([p[1], p[0]], [half[1], half[0]], 1.0),
        TailDir::Left => ([p[1], p[0]], [half[1], half[0]], -1.0),
    };
    let t = height.max(0.01);
    let b = t * 1.12;
    let tip = t * 0.16;
    let len = (t * t + b * b).sqrt();
    let body = sd_round_rect(pp, hh, radius);
    let q = [(pp[0] - x).abs(), pp[1] * z - (hh[1] + t - tip)];
    let side = q[0] * (t / len) + q[1] * (b / len);
    let along = q[0] * (b / len) - q[1] * (t / len);
    let near = if along < 0.0 {
        (q[0] * q[0] + q[1] * q[1]).sqrt()
    } else {
        side
    };
    let wedge = (near - tip).max(hh[1] - 3.0 - pp[1] * z);
    let k = t * 0.55;
    let h = (k - (body - wedge).abs()).max(0.0) / k;
    body.min(wedge) - h * h * k * 0.25
}

/// `BubbleSd` in `glass.hlsl`: the rounded body and a small rounded wedge
/// that flow into each other.
pub fn bubble_sd(p: [f32; 2], half: [f32; 2], radius: f32, tail: Tail) -> f32 {
    let t = tail.height.max(0.01);
    let b = t * 1.12;
    let tip = t * 0.16;
    let len = (t * t + b * b).sqrt();
    let body = sd_round_rect(p, half, radius);

    let z = if tail.down { 1.0 } else { -1.0 };
    let q = [(p[0] - tail.x).abs(), p[1] * z - (half[1] + t - tip)];
    let side = q[0] * (t / len) + q[1] * (b / len);
    let along = q[0] * (b / len) - q[1] * (t / len);
    let near = if along < 0.0 {
        (q[0] * q[0] + q[1] * q[1]).sqrt()
    } else {
        side
    };
    let wedge = (near - tip).max(half[1] - 3.0 - p[1] * z);

    let k = t * 0.55;
    let h = (k - (body - wedge).abs()).max(0.0) / k;
    body.min(wedge) - h * h * k * 0.25
}

/// A pill: a rounded rect whose corner radius is the short half-size.
pub fn pill_sd(p: [f32; 2], half: [f32; 2]) -> f32 {
    sd_round_rect(p, half, half[0].min(half[1]))
}

/// The tail's own distance (the wedge alone), for tests and for drawing the
/// tail separately.
pub fn tail_sd(p: [f32; 2], half: [f32; 2], tail: Tail) -> f32 {
    let t = tail.height.max(0.01);
    let b = t * 1.12;
    let tip = t * 0.16;
    let len = (t * t + b * b).sqrt();
    let z = if tail.down { 1.0 } else { -1.0 };
    let q = [(p[0] - tail.x).abs(), p[1] * z - (half[1] + t - tip)];
    let side = q[0] * (t / len) + q[1] * (b / len);
    let along = q[0] * (b / len) - q[1] * (t / len);
    let near = if along < 0.0 {
        (q[0] * q[0] + q[1] * q[1]).sqrt()
    } else {
        side
    };
    (near - tip).max(half[1] - 3.0 - p[1] * z)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() <= tol
    }

    const HALF: [f32; 2] = [60.0, 20.0];
    const R: f32 = 10.0;

    fn tail_down() -> Tail {
        Tail {
            x: 0.0,
            height: 8.0,
            down: true,
        }
    }

    #[test]
    fn a_pill_is_a_rounded_rect_with_the_short_radius() {
        // 120 x 40 pill: the ends are half circles, the middle is straight
        let p = [0.0, 0.0];
        assert!(near(pill_sd(p, HALF), sd_round_rect(p, HALF, 20.0), 1e-4));
        // on the top edge
        assert!(near(pill_sd([0.0, -20.0], HALF), 0.0, 1e-4));
        // past the round end
        assert!(pill_sd([61.0, 0.0], HALF) > 0.0);
    }

    #[test]
    fn the_bubble_is_the_body_away_from_the_tail() {
        // far from the tail the wedge is far away, so the body wins
        let p = [-50.0, -10.0];
        let bubble = bubble_sd(p, HALF, R, tail_down());
        let body = sd_round_rect(p, HALF, R);
        assert!(near(bubble, body, 1e-3), "{bubble} vs {body}");
    }

    #[test]
    fn the_tail_adds_area_below_the_body() {
        // a point just under the middle of the bottom edge is outside the
        // body but inside the tail
        let p = [0.0, 22.0];
        let body = sd_round_rect(p, HALF, R);
        let bubble = bubble_sd(p, HALF, R, tail_down());
        assert!(body > 0.0, "expected the point outside the body: {body}");
        assert!(
            bubble < body,
            "the tail should pull the distance down: {bubble} vs {body}"
        );
        assert!(bubble <= 0.0, "the point is inside the bubble: {bubble}");
    }

    #[test]
    fn the_tail_can_point_up() {
        let down = Tail {
            x: 0.0,
            height: 8.0,
            down: true,
        };
        let up = Tail {
            down: false,
            ..down
        };
        let p = [0.0, 22.0];
        // below the body: inside the down tail, outside the up one
        assert!(bubble_sd(p, HALF, R, down) < 0.0);
        assert!(bubble_sd(p, HALF, R, up) > 0.0);
    }

    #[test]
    fn the_tail_moves_with_its_x() {
        let left = Tail {
            x: -40.0,
            height: 8.0,
            down: true,
        };
        let p = [-40.0, 22.0];
        assert!(bubble_sd(p, HALF, R, left) < bubble_sd(p, HALF, R, tail_down()));
    }

    #[test]
    fn the_bubble_keeps_the_body_round_away_from_the_tail() {
        // the top edge is unchanged by the tail
        let p = [0.0, -20.0];
        assert!(near(bubble_sd(p, HALF, R, tail_down()), 0.0, 1e-3));
    }

    #[test]
    fn a_tiny_tail_is_still_well_defined() {
        let tiny = Tail {
            x: 0.0,
            height: 0.0,
            down: true,
        };
        let d = bubble_sd([0.0, 0.0], HALF, R, tiny);
        assert!(d.is_finite());
        assert!(d < 0.0);
    }

    #[test]
    fn the_tail_directions_encode_as_bubos_u_j_z() {
        assert_eq!(TailDir::Down.z(), 1.0);
        assert_eq!(TailDir::Up.z(), -1.0);
        assert_eq!(TailDir::Right.z(), 2.0);
        assert_eq!(TailDir::Left.z(), -2.0);
    }

    #[test]
    fn a_down_tail_matches_the_single_direction_bubble() {
        let p = [10.0, 30.0];
        let a = bubble_sd_dir(p, HALF, R, TailDir::Down, 5.0, 12.0);
        let b = bubble_sd(
            p,
            HALF,
            R,
            Tail {
                x: 5.0,
                height: 12.0,
                down: true,
            },
        );
        assert!(near(a, b, 1e-4), "{a} vs {b}");
    }

    #[test]
    fn a_right_tail_is_the_down_tail_on_swapped_axes() {
        // a point above the bubble (no tail there) is the body in both
        let p = [10.0, -40.0];
        let right = bubble_sd_dir(p, HALF, R, TailDir::Right, 0.0, 12.0);
        let body = sd_round_rect(p, HALF, R);
        assert!(near(right, body, 1e-3), "{right} vs {body}");
        // the tail sticks out to the right: a point just past the right edge
        let out = [HALF[0] + 4.0, 0.0];
        let tail = bubble_sd_dir(out, HALF, R, TailDir::Right, 0.0, 12.0);
        let plain = sd_round_rect(out, HALF, R);
        assert!(
            tail < plain,
            "the right tail should reach out: {tail} vs {plain}"
        );
    }

    #[test]
    fn a_left_tail_points_the_other_way() {
        let out = [-HALF[0] - 4.0, 0.0];
        let tail = bubble_sd_dir(out, HALF, R, TailDir::Left, 0.0, 12.0);
        let plain = sd_round_rect(out, HALF, R);
        assert!(
            tail < plain,
            "the left tail should reach out: {tail} vs {plain}"
        );
    }
}
