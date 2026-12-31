//! Work staged from the TODO pass (2026-12-31): the pure-logic parts of the
//! glass and wallpaper phases that need no Windows and no GPU.
//!
//! * [`config`] — one TOML file for glass parameters, wallpaper constants and
//!   the widget list (TODO Phase 3).
//! * [`shapes`] — the speech-bubble SDF from `glass.hlsl` and the pill.
//! * [`items`] — draw order, scissor rects and the premultiplied "over".
//! * [`glow`] — the cursor glow and its streak.
//! * [`quality`] — the integrated-GPU path (PROBLEMS.md §11).

pub mod config;
pub mod glow;
pub mod hot_reload;
pub mod items;
pub mod monitors;
pub mod quality;
pub mod shapes;
pub mod text;
