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

pub mod geometry;
pub mod glass;
pub mod pause;
pub mod slot;
pub mod window;
