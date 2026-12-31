//! The cursor glow (TODO Phase 2): a hard-rimmed pool of light at the pointer
//! and a streak back to where it was.
//!
//! The shape is the one the wallpaper project settled on: full strength out
//! to 0.80 of the radius, gone by the radius — no gaussian falloff.

/// How strongly the glow covers a point at `distance` from the pointer.
pub fn intensity(distance: f32, radius: f32) -> f32 {
    if radius <= 0.0 {
        return 0.0;
    }
    let inner = radius * 0.8;
    if distance <= inner {
        1.0
    } else if distance >= radius {
        0.0
    } else {
        (radius - distance) / (radius - inner)
    }
}

/// The streak behind a moving pointer: the start of the drawn segment and its
/// length, capped at `max_len` so a fast jump does not smear the screen.
pub fn streak(from: [f32; 2], to: [f32; 2], max_len: f32) -> ([f32; 2], f32) {
    let max_len = max_len.max(0.0);
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let len = (dx * dx + dy * dy).sqrt();
    if len <= max_len || len == 0.0 {
        (from, len)
    } else {
        let t = max_len / len;
        ([to[0] - dx * t, to[1] - dy * t], max_len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pool_is_full_inside_eighty_percent() {
        let r = 48.0;
        assert_eq!(intensity(0.0, r), 1.0);
        assert_eq!(intensity(38.0, r), 1.0);
        assert_eq!(intensity(48.0, r), 0.0);
        assert_eq!(intensity(60.0, r), 0.0);
    }

    #[test]
    fn the_rim_falls_off_linearly() {
        let r = 48.0;
        let mid = intensity(43.2, r); // halfway between 0.8 R and R
        assert!((mid - 0.5).abs() < 1e-6, "{mid}");
    }

    #[test]
    fn a_zero_radius_glows_nowhere() {
        assert_eq!(intensity(0.0, 0.0), 0.0);
    }

    #[test]
    fn a_slow_move_keeps_the_whole_step() {
        let (start, len) = streak([100.0, 100.0], [110.0, 100.0], 40.0);
        assert_eq!(start, [100.0, 100.0]);
        assert!((len - 10.0).abs() < 1e-6);
    }

    #[test]
    fn a_fast_move_is_cut_to_the_cap() {
        let (start, len) = streak([0.0, 0.0], [300.0, 0.0], 40.0);
        assert!((len - 40.0).abs() < 1e-6);
        assert!((start[0] - 260.0).abs() < 1e-6);
    }

    #[test]
    fn a_negative_cap_is_treated_as_zero() {
        let (start, len) = streak([0.0, 0.0], [30.0, 0.0], -5.0);
        assert_eq!(len, 0.0);
        assert_eq!(start, [30.0, 0.0]);
    }

    #[test]
    fn a_still_pointer_has_no_streak() {
        let (_, len) = streak([5.0, 5.0], [5.0, 5.0], 40.0);
        assert_eq!(len, 0.0);
    }
}
