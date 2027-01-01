//! The lighter shader path for integrated GPUs — PROBLEMS.md §11, TODO Phase 5.
//!
//! The machine that ran Spike B is an Intel UHD (integrated), so this is the
//! path that will run there: 8 blur taps instead of 20, half the wallpaper
//! resolution, a 30 fps cap.

/// What kind of GPU the adapter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterKind {
    Integrated,
    Discrete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// The integrated-GPU path.
    Performance,
    Full,
}

/// Integrated GPUs get the performance path.
pub fn quality_for(kind: AdapterKind) -> Quality {
    match kind {
        AdapterKind::Integrated => Quality::Performance,
        AdapterKind::Discrete => Quality::Full,
    }
}

/// Blur taps per pixel: 8 in performance mode, 20 otherwise (matches
/// `crate::glass::blur_taps`).
pub fn blur_taps(quality: Quality) -> u32 {
    match quality {
        Quality::Performance => 8,
        Quality::Full => 20,
    }
}

/// The wallpaper resolution scale: half on the performance path or on
/// battery, full otherwise.
pub fn wallpaper_scale(quality: Quality, on_battery: bool) -> f32 {
    match (quality, on_battery) {
        (Quality::Full, false) => 1.0,
        _ => 0.5,
    }
}

/// The frame cap, in frames per second.
pub fn frame_cap(quality: Quality) -> u32 {
    match quality {
        Quality::Performance => 30,
        Quality::Full => 60,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_integrated_gpu_gets_the_performance_path() {
        assert_eq!(quality_for(AdapterKind::Integrated), Quality::Performance);
        assert_eq!(quality_for(AdapterKind::Discrete), Quality::Full);
    }

    #[test]
    fn the_tap_counts_match_the_shader() {
        assert_eq!(blur_taps(Quality::Performance), 8);
        assert_eq!(blur_taps(Quality::Full), 20);
        // the same numbers the glass maths uses
        assert_eq!(
            blur_taps(Quality::Performance),
            crate::glass::blur_taps(true)
        );
        assert_eq!(blur_taps(Quality::Full), crate::glass::blur_taps(false));
    }

    #[test]
    fn the_wallpaper_drops_to_half_on_battery_or_on_the_slow_path() {
        assert_eq!(wallpaper_scale(Quality::Full, false), 1.0);
        assert_eq!(wallpaper_scale(Quality::Full, true), 0.5);
        assert_eq!(wallpaper_scale(Quality::Performance, false), 0.5);
        assert_eq!(wallpaper_scale(Quality::Performance, true), 0.5);
    }

    #[test]
    fn the_frame_cap_is_half_on_the_slow_path() {
        assert_eq!(frame_cap(Quality::Performance), 30);
        assert_eq!(frame_cap(Quality::Full), 60);
    }
}
