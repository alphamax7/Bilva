//! Bilva's wallpaper layer — the ascii_wave 7-pass shoreline pipeline.
//!
//! Ported from ascii_wave (`github.com/unknown-xenon-star/ascii_wave`,
//! MIT OR Apache-2.0) — see `NOTICE`. The shaders are byte-for-byte
//! ascii_wave's except the prelude, whose geometry constants now come from
//! `bilva::geometry` through `build.rs`.
//!
//! ```text
//!   cells    (240x90)  shoreline + beach + sea per character cell
//!   spray    (940)     particles stamp the cell they land on
//!   resolve  (240x90)  winning particle per cell is written over the sea
//!   combine  (240x90)  sea over beach, then the cursor glow
//!   light    (240x90)  per-cell mean glyph coverage times the ink
//!   halo     (240x90)  near + far gaussian blur of that light image
//!   composite (1920x1080) glyph tiles screened with the upsampled halo
//! ```
#![allow(clippy::upper_case_acronyms)] // Win32 names kept as Windows spells them

pub mod atlas;
pub mod consts;
pub mod host;
pub mod renderer;

pub use consts::{COLS, HEIGHT, PERIOD, ROWS, WIDTH};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub use renderer::Renderer;
