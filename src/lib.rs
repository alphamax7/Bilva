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

pub mod glass;
pub mod slot;
