//! The notification panel — `TODO.md` Phase 4: a small queue with a lifetime.

/// One notification in the panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Notification {
    pub app: String,
    pub title: String,
    /// Seconds it stays on screen; 0 means until dismissed.
    pub lifetime: f32,
    /// Seconds it has been shown.
    pub age: f32,
}

/// A bounded list of notifications, newest first.
#[derive(Debug, Clone, Default)]
pub struct Panel {
    pub items: Vec<Notification>,
    /// The most the panel keeps.
    pub capacity: usize,
}

impl Panel {
    pub fn new(capacity: usize) -> Self {
        Self {
            items: Vec::new(),
            capacity: capacity.max(1),
        }
    }

    /// Show a new notification at the top; the oldest falls off when full.
    pub fn push(&mut self, notification: Notification) {
        self.items.insert(0, notification);
        self.items.truncate(self.capacity);
    }

    /// Dismiss one by index.
    pub fn dismiss(&mut self, index: usize) {
        if index < self.items.len() {
            self.items.remove(index);
        }
    }

    /// Advance time: drop the notifications whose lifetime ran out.
    pub fn tick(&mut self, dt: f32) {
        for n in &mut self.items {
            n.age += dt;
        }
        self.items
            .retain(|n| n.lifetime <= 0.0 || n.age < n.lifetime);
    }

    /// Dismiss everything.
    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(app: &str, lifetime: f32) -> Notification {
        Notification {
            app: app.into(),
            title: "hello".into(),
            lifetime,
            age: 0.0,
        }
    }

    #[test]
    fn the_newest_is_first() {
        let mut panel = Panel::new(4);
        panel.push(n("a", 0.0));
        panel.push(n("b", 0.0));
        assert_eq!(panel.items[0].app, "b");
        assert_eq!(panel.items[1].app, "a");
    }

    #[test]
    fn the_oldest_falls_off_when_full() {
        let mut panel = Panel::new(2);
        panel.push(n("a", 0.0));
        panel.push(n("b", 0.0));
        panel.push(n("c", 0.0));
        assert_eq!(panel.items.len(), 2);
        assert_eq!(panel.items[0].app, "c");
        assert_eq!(panel.items[1].app, "b");
    }

    #[test]
    fn a_dismissed_one_is_gone() {
        let mut panel = Panel::new(4);
        panel.push(n("a", 0.0));
        panel.push(n("b", 0.0));
        panel.dismiss(0);
        assert_eq!(panel.items.len(), 1);
        assert_eq!(panel.items[0].app, "a");
        panel.dismiss(99); // out of range: nothing happens
        assert_eq!(panel.items.len(), 1);
    }

    #[test]
    fn a_lifetime_expires_the_notification() {
        let mut panel = Panel::new(4);
        panel.push(n("a", 5.0));
        panel.push(n("sticky", 0.0));
        panel.tick(3.0);
        assert_eq!(panel.items.len(), 2);
        panel.tick(3.0); // 6 s: the first one is gone
        assert_eq!(panel.items.len(), 1);
        assert_eq!(panel.items[0].app, "sticky");
    }

    #[test]
    fn clear_empties_the_panel() {
        let mut panel = Panel::new(4);
        panel.push(n("a", 0.0));
        panel.clear();
        assert!(panel.items.is_empty());
    }

    #[test]
    fn a_zero_capacity_still_keeps_one() {
        let mut panel = Panel::new(0);
        panel.push(n("a", 0.0));
        assert_eq!(panel.items.len(), 1);
    }
}
