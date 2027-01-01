//! One animation state machine — the review's "make motion continuous".
//!
//! A tween is a value that eases towards a target: every surface (search,
//! start menu, file panel, flyout, overview) owns one and steps it on the same
//! clock, instead of appearing on a keypress.

/// An eased value between 0 and 1 that chases its target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tween {
    value: f32,
    target: f32,
    /// Units per second at full distance (0.5 = a 2 s open).
    speed: f32,
}

impl Tween {
    /// A tween at 0 that opens at `speed` per second.
    pub fn new(speed: f32) -> Self {
        Self {
            value: 0.0,
            target: 0.0,
            speed: speed.max(0.01),
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Ask for 1 (open) or 0 (closed).
    pub fn set(&mut self, target: f32) {
        self.target = target.clamp(0.0, 1.0);
    }

    /// Advance by `dt` seconds; returns the new value.
    pub fn step(&mut self, dt: f32) -> f32 {
        let d = self.target - self.value;
        let step = self.speed * dt.max(0.0);
        if d.abs() <= step {
            self.value = self.target;
        } else {
            self.value += d.signum() * step;
        }
        self.value
    }

    /// Has it reached its target?
    pub fn settled(&self) -> bool {
        (self.target - self.value).abs() < 0.001
    }

    /// The value eased with a smoothstep — what a surface should draw with.
    pub fn eased(&self) -> f32 {
        let t = self.value.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tween_eases_towards_its_target() {
        let mut t = Tween::new(1.0);
        t.set(1.0);
        assert_eq!(t.step(0.25), 0.25);
        assert_eq!(t.step(0.25), 0.5);
        assert!(!t.settled());
    }

    #[test]
    fn it_stops_exactly_on_the_target() {
        let mut t = Tween::new(4.0);
        t.set(1.0);
        assert_eq!(t.step(1.0), 1.0);
        assert!(t.settled());
        t.set(0.0);
        assert_eq!(t.step(1.0), 0.0);
        assert!(t.settled());
    }

    #[test]
    fn it_closes_as_well_as_opens() {
        let mut t = Tween::new(1.0);
        t.set(1.0);
        t.step(1.0);
        t.set(0.0);
        assert_eq!(t.step(0.4), 0.6);
        assert_eq!(t.eased(), 0.648);
    }

    #[test]
    fn the_eased_value_is_smooth_at_both_ends() {
        let mut t = Tween::new(1.0);
        t.set(1.0);
        t.step(0.0);
        assert_eq!(t.eased(), 0.0);
        t.step(1.0);
        assert_eq!(t.eased(), 1.0);
        let mut u = Tween::new(1.0);
        u.set(1.0);
        u.step(0.5);
        assert!((u.eased() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_target_outside_the_range_is_clamped() {
        let mut t = Tween::new(1.0);
        t.set(5.0);
        assert_eq!(t.target(), 1.0);
        t.set(-2.0);
        assert_eq!(t.target(), 0.0);
    }
}
