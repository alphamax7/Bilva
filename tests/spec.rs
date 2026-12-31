//! The specs from `PROBLEMS.md` and `FINDINGS.md` that can be checked here.
//!
//! These use only the public API of the crate, the way a caller would.

use bilva::glass::{flow_sd, refraction_offset, sd_round_rect};
use bilva::slot::{
    desktop_kind, wallpaper_host, DesktopKind, WallpaperHost, WS_EX_NOREDIRECTIONBITMAP,
};
use bilva::window::{ex_style, is_click_through, WindowRole};

#[test]
fn problem_1_classic_desktop_parents_to_the_workerw_sibling() {
    let kind = desktop_kind(0);
    assert_eq!(kind, DesktopKind::Classic);
    assert_eq!(wallpaper_host(kind), WallpaperHost::WorkerW);
}

#[test]
fn problem_1_raised_desktop_parents_to_progman() {
    let kind = desktop_kind(WS_EX_NOREDIRECTIONBITMAP);
    assert_eq!(kind, DesktopKind::Raised);
    assert_eq!(wallpaper_host(kind), WallpaperHost::Progman);
}

#[test]
fn glass_is_symmetric_around_its_centre() {
    // the SDF is the same at mirrored points, which is what lets the shader
    // build its normal from a finite difference on one side
    let b = [50.0, 20.0];
    let r = 10.0;
    let a = sd_round_rect([13.0, 4.0], b, r);
    for p in [[-13.0, 4.0], [13.0, -4.0], [-13.0, -4.0]] {
        assert!((sd_round_rect(p, b, r) - a).abs() < 1e-5);
    }
}

#[test]
fn refraction_is_strongest_at_the_rim_and_dies_out_inside() {
    // 20 px inside a 40 px tall item is its centre: the bend is under 1 px
    // there, against 51.6 px at the rim
    let middle = refraction_offset(20.0, 5.0, 2.15);
    let rim = refraction_offset(0.0, 5.0, 2.15);
    assert!(middle < 1.0, "{middle}");
    assert!(rim > middle * 50.0, "{rim} vs {middle}");
    assert!((rim - 51.6).abs() < 1e-3, "{rim}");
    // and it falls off monotonically
    assert!(refraction_offset(1.0, 5.0, 2.15) < rim);
}

#[test]
fn liquid_merge_is_one_shape_while_two_touch() {
    // two rounded rects 1 px apart: the smooth union pulls them together
    let d0 = 0.5;
    let d1 = 0.5;
    let merged = flow_sd(d0, &[d1], 2.0);
    assert!(merged < d0, "merged {merged} should be inside both");
    // far apart, the union is the plain minimum
    let apart = flow_sd(0.5, &[40.0], 2.0);
    assert!((apart - 0.5).abs() < 1e-6);
}

#[test]
fn problem_3_the_glass_overlay_passes_clicks_and_the_element_does_not() {
    assert!(is_click_through(ex_style(WindowRole::GlassOverlay)));
    assert!(!is_click_through(ex_style(WindowRole::GlassElement)));
}

#[test]
fn the_example_config_parses_and_is_in_range() {
    let text = include_str!("../bilva.toml.example");
    let config = bilva::config::parse(text).expect("the example config must parse");
    assert_eq!(config.glass.refraction_strength, 2.15);
    assert_eq!(config.glass.corner_radius, 24.0);
    assert_eq!(config.glass.tint, [0.92, 0.96, 1.0]);
    assert_eq!(config.wallpaper.cols, 240);
    assert_eq!(config.widgets.len(), 2);
}
