//! Writes `$OUT_DIR/geometry.wgsl` from `bilva::geometry` so the shader
//! constants and the Rust constants cannot drift apart.
//!
//! The wallpaper crate keeps wgpu 0.19 for now (ascii_wave's version); the
//! geometry constants come from the main crate, which is dependency-free.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let out = format!(
        "// generated from bilva::geometry by build.rs — do not edit\n\
         const WIDTH: u32 = {}u;\n\
         const HEIGHT: u32 = {}u;\n\
         const COLS: u32 = {}u;\n\
         const ROWS: u32 = {}u;\n\
         const PERIOD: f32 = {:?};\n",
        bilva::geometry::WIDTH,
        bilva::geometry::HEIGHT,
        bilva::geometry::COLS,
        bilva::geometry::ROWS,
        bilva::geometry::PERIOD,
    );
    let dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(dir.join("geometry.wgsl"), out).expect("write geometry.wgsl");
}
