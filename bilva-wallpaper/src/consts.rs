//! Frame geometry — re-exported from the main crate, so there is one source
//! of truth (the shader side is generated from the same numbers by build.rs).

pub use bilva::geometry::{CELLS, CELL_H, CELL_W, COLS, HEIGHT, PERIOD, ROWS, WIDTH};

/// Swell heights of the two waves, as in the Python `SWELL = (2, 47)`.
pub const SWELL: (f32, f32) = (2.0, 47.0);

/// Spray particles.
pub const PARTICLE_COUNT: u32 = 940;
