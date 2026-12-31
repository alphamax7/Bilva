//! The WGSL constants are generated from `src/geometry.rs` by `build.rs`
//! (TODO Phase 2: one source of truth for the frame geometry).

const WGSL: &str = include_str!(concat!(env!("OUT_DIR"), "/geometry.wgsl"));
const GEOMETRY: &str = include_str!("../src/geometry.rs");

#[test]
fn the_generated_constants_match_geometry() {
    assert!(WGSL.contains("const WIDTH: u32 = 1920u;"), "{WGSL}");
    assert!(WGSL.contains("const HEIGHT: u32 = 1080u;"));
    assert!(WGSL.contains("const CELL_W: u32 = 8u;"));
    assert!(WGSL.contains("const CELL_H: u32 = 12u;"));
    assert!(WGSL.contains("const COLS: u32 = 240u;"));
    assert!(WGSL.contains("const ROWS: u32 = 90u;"));
    assert!(WGSL.contains("const CELLS: u32 = 21600u;"));
    assert!(WGSL.contains("const PERIOD: f32 = 14.0;"));
}

#[test]
fn every_constant_in_geometry_is_generated() {
    let declared = GEOMETRY
        .lines()
        .filter(|l| l.trim_start().starts_with("pub const "))
        .count();
    let generated = WGSL.lines().filter(|l| l.starts_with("const ")).count();
    assert_eq!(declared, generated, "{WGSL}");
}

#[test]
fn the_generated_values_agree_with_the_rust_ones() {
    use bilva::geometry as g;
    assert!(WGSL.contains(&format!("const WIDTH: u32 = {}u;", g::WIDTH)));
    assert!(WGSL.contains(&format!("const COLS: u32 = {}u;", g::COLS)));
    assert!(WGSL.contains(&format!("const CELLS: u32 = {}u;", g::CELLS)));
    assert!(WGSL.contains(&format!("const PERIOD: f32 = {:?};", g::PERIOD)));
}
