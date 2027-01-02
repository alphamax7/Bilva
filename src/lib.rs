//! Bilva — the parts that can be checked without Windows.
//!
//! The project is at design stage (see `FINDINGS.md`, `PROBLEMS.md`,
//! `TODO.md`). This crate starts with the two pieces of pure logic the
//! documents already pin down:
//!
//! * [`glass`] — the maths of the glass shader, ported from BubuOS
//!   `shader/glass.hlsl` (MIT), so the WGSL port has something to match.
//! * [`slot`] — which desktop we are on and where the wallpaper window goes
//!   (`PROBLEMS.md` §1).
//! * [`pause`] — when the wallpaper and the glass must stop (`PROBLEMS.md` §6).
//! * [`geometry`] — the wallpaper's frame grid (ascii_wave's constants).
//! * [`window`] — the style bits, the slotting order and the desktop-tree
//!   lookup (`PROBLEMS.md` §1, §3).

pub mod anim;
pub mod capture;
pub mod commands;
pub mod config;
pub mod corners;
pub mod dirty;
pub mod dock;
pub mod everything;
pub mod filemanager;
pub mod filesearch;
pub mod flyouts;
pub mod geometry;
pub mod glass;
pub mod glow;
pub mod hot_reload;
pub mod input;
pub mod items;
pub mod menubar;
pub mod monitors;
pub mod notifications;
pub mod occlusion;
pub mod overview;
pub mod jpeg;
pub mod pause;
pub mod placement;
pub mod quality;
pub mod screenshots;
pub mod sdf;
pub mod search;
pub mod shaders;
pub mod shadow;
pub mod shapes;
pub mod slot;
pub mod startmenu;
pub mod state;
pub mod text;
pub mod trace;
pub mod tiling;
pub mod tokens;
pub mod weather;
pub mod widgets;
pub mod window;
