//! The glass shader sources, staged for the WGSL port (`TODO.md` Phase 3,
//! Spikes F and G).
//!
//! `glass.wgsl` is the port of BubuOS `shader/glass.hlsl` PSMain (squircle
//! SDF, exponential lens refraction, the spine rim, chromatic split, mip blur
//! with Vogel taps, press light, grain, hairline, drop shadow, premultiplied
//! over). `flow.wgsl` is `FlowSd` / `FlowOwn` from `docs/glass.js`.
//!
//! Neither has been compiled by naga yet — they are text until the glass
//! layer has a wgpu 31 renderer to load them into.

/// The glass item shader (`uA`..`uK` parameter block, see the file header).
pub const GLASS: &str = include_str!("shaders/glass.wgsl");

/// The liquid merge (`FlowSd` / `FlowOwn` over at most 12 neighbours).
pub const FLOW: &str = include_str!("shaders/flow.wgsl");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_shaders_are_there_and_have_an_entry_point() {
        assert!(GLASS.contains("fn fs_main"));
        assert!(GLASS.contains("fn vs_main"));
        assert!(FLOW.contains("fn flow_sd"));
        assert!(FLOW.contains("fn flow_own"));
    }

    #[test]
    fn the_geometry_constants_are_not_hardcoded_in_the_glass_shader() {
        // they live in bilva::geometry and reach the shader through build.rs
        assert!(!GLASS.contains("const WIDTH"));
        assert!(!GLASS.contains("const COLS"));
    }

    #[test]
    fn the_blend_radius_is_clamped_like_the_shader_does() {
        // the same guard the Rust port needed (glass::flow_sd NaN at k = 0)
        assert!(FLOW.contains("max(flow.k, 0.05)"));
    }
}
