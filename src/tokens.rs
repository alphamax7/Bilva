//! Design tokens — one place for the numbers the desktop uses: radius, size,
//! spacing, type, elevation and motion (`FINDINGS/impossible-os.md` §1).
//!
//! Defaults are Impossible OS's published table (GPL-3.0: the values are
//! facts, no code was copied). A `tokens.json` next to the shell overrides
//! any of them.

/// Corner radii in css px.
#[derive(Debug, Clone, PartialEq)]
pub struct Radius {
    pub control: f32,
    pub overlay: f32,
    pub window: f32,
    pub taskbar_button: f32,
    pub start_tile: f32,
    pub search_box: f32,
    pub card: f32,
    pub dialog: f32,
    pub toggle: f32,
    pub check_box: f32,
    pub tooltip: f32,
}

/// Sizes in css px.
#[derive(Debug, Clone, PartialEq)]
pub struct Size {
    pub taskbar_height: f32,
    pub taskbar_button: f32,
    pub taskbar_icon: f32,
    pub indicator_w: f32,
    pub indicator_h: f32,
    pub start_w: f32,
    pub start_h: f32,
    pub flyout: f32,
    pub caption: f32,
    pub control_height: f32,
    pub control_padding_x: f32,
    pub control_glyph: f32,
    pub context_menu_item: f32,
    pub desktop_icon: f32,
    pub resize_margin: f32,
}

/// Motion durations in ms.
#[derive(Debug, Clone, PartialEq)]
pub struct Motion {
    pub fast_ms: u32,
    pub normal_ms: u32,
    pub slow_ms: u32,
    pub start_open_ms: u32,
    pub start_close_ms: u32,
    pub toast_in_ms: u32,
    pub toast_dwell_ms: u32,
    pub tooltip_delay_ms: u32,
    pub snap_hover_delay_ms: u32,
    pub peek_delay_ms: u32,
    pub taskbar_preview_delay_ms: u32,
}

/// Shadow elevation: `[offset_y, blur, alpha]` (alpha 0..255).
#[derive(Debug, Clone, PartialEq)]
pub struct Elevation {
    pub control: [f32; 3],
    pub card: [f32; 3],
    pub tooltip: [f32; 3],
    pub flyout: [f32; 3],
    pub start: [f32; 3],
    pub window_active: [f32; 3],
    pub window_inactive: [f32; 3],
}

/// Type ramp: `(size, line height)`.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeScale {
    pub caption: [f32; 2],
    pub body: [f32; 2],
    pub body_large: [f32; 2],
    pub subtitle: [f32; 2],
    pub title: [f32; 2],
    pub title_large: [f32; 2],
    pub display: [f32; 2],
}

/// Every token of the desktop.
#[derive(Debug, Clone, PartialEq)]
pub struct Tokens {
    pub radius: Radius,
    pub size: Size,
    pub spacing: [f32; 7],
    pub motion: Motion,
    pub elevation: Elevation,
    pub type_scale: TypeScale,
}

impl Default for Tokens {
    fn default() -> Self {
        Self {
            radius: Radius {
                control: 4.0,
                overlay: 8.0,
                window: 8.0,
                taskbar_button: 4.0,
                start_tile: 4.0,
                search_box: 18.0,
                card: 8.0,
                dialog: 8.0,
                toggle: 10.0,
                check_box: 4.0,
                tooltip: 4.0,
            },
            size: Size {
                taskbar_height: 48.0,
                taskbar_button: 40.0,
                taskbar_icon: 24.0,
                indicator_w: 16.0,
                indicator_h: 3.0,
                start_w: 640.0,
                start_h: 720.0,
                flyout: 360.0,
                caption: 32.0,
                control_height: 32.0,
                control_padding_x: 12.0,
                control_glyph: 16.0,
                context_menu_item: 32.0,
                desktop_icon: 48.0,
                resize_margin: 5.0,
            },
            spacing: [2.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0],
            motion: Motion {
                fast_ms: 83,
                normal_ms: 167,
                slow_ms: 250,
                start_open_ms: 250,
                start_close_ms: 167,
                toast_in_ms: 250,
                toast_dwell_ms: 5000,
                tooltip_delay_ms: 400,
                snap_hover_delay_ms: 500,
                peek_delay_ms: 500,
                taskbar_preview_delay_ms: 400,
            },
            elevation: Elevation {
                control: [1.0, 2.0, 20.0],
                card: [2.0, 4.0, 24.0],
                tooltip: [4.0, 8.0, 36.0],
                flyout: [8.0, 16.0, 56.0],
                start: [16.0, 32.0, 72.0],
                window_active: [16.0, 32.0, 94.0],
                window_inactive: [8.0, 16.0, 48.0],
            },
            type_scale: TypeScale {
                caption: [12.0, 16.0],
                body: [14.0, 20.0],
                body_large: [18.0, 24.0],
                subtitle: [20.0, 28.0],
                title: [28.0, 36.0],
                title_large: [40.0, 52.0],
                display: [68.0, 92.0],
            },
        }
    }
}

/// A tween's speed in "units per second" for a duration in ms.
pub fn speed_for(ms: u32) -> f32 {
    1000.0 / ms.max(1) as f32
}

impl Tokens {
    /// The tween speed of the normal motion duration (167 ms by default).
    pub fn normal_speed(&self) -> f32 {
        speed_for(self.motion.normal_ms)
    }

    /// Read the tokens from a flat `key = value` JSON-ish text: every
    /// `"section.name": number` pair sets that field; unknown keys are
    /// ignored.
    pub fn from_json(text: &str) -> Tokens {
        let mut t = Tokens::default();
        for line in text.lines() {
            let line = line.trim().trim_end_matches(',');
            let (key, value) = match line.split_once(':') {
                Some((k, v)) => (k.trim().trim_matches('"'), v.trim()),
                None => continue,
            };
            let v: f32 = match value
                .trim_matches(|c| c == '"' || c == '[' || c == ']')
                .parse()
            {
                Ok(v) => v,
                Err(_) => continue,
            };
            match key {
                "radius.card" => t.radius.card = v,
                "radius.overlay" => t.radius.overlay = v,
                "radius.control" => t.radius.control = v,
                "radius.search_box" => t.radius.search_box = v,
                "size.taskbar_height" => t.size.taskbar_height = v,
                "size.start_w" => t.size.start_w = v,
                "size.start_h" => t.size.start_h = v,
                "size.flyout" => t.size.flyout = v,
                "motion.fast_ms" => t.motion.fast_ms = v as u32,
                "motion.normal_ms" => t.motion.normal_ms = v as u32,
                "motion.slow_ms" => t.motion.slow_ms = v as u32,
                "motion.start_open_ms" => t.motion.start_open_ms = v as u32,
                "motion.start_close_ms" => t.motion.start_close_ms = v as u32,
                "motion.toast_in_ms" => t.motion.toast_in_ms = v as u32,
                "motion.toast_dwell_ms" => t.motion.toast_dwell_ms = v as u32,
                "motion.tooltip_delay_ms" => t.motion.tooltip_delay_ms = v as u32,
                "spacing.xs" => t.spacing[1] = v,
                "spacing.sm" => t.spacing[2] = v,
                "spacing.md" => t.spacing[3] = v,
                "spacing.lg" => t.spacing[4] = v,
                _ => {}
            }
        }
        t
    }

    /// The tokens as a `tokens.json` text (flat keys, one per line).
    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"radius.card\": {},\n  \"radius.overlay\": {},\n  \"radius.control\": {},\n  \"radius.search_box\": {},\n  \"size.taskbar_height\": {},\n  \"size.start_w\": {},\n  \"size.start_h\": {},\n  \"size.flyout\": {},\n  \"motion.fast_ms\": {},\n  \"motion.normal_ms\": {},\n  \"motion.slow_ms\": {},\n  \"motion.start_open_ms\": {},\n  \"motion.start_close_ms\": {},\n  \"motion.toast_in_ms\": {},\n  \"motion.toast_dwell_ms\": {},\n  \"motion.tooltip_delay_ms\": {},\n  \"spacing.xs\": {},\n  \"spacing.sm\": {},\n  \"spacing.md\": {},\n  \"spacing.lg\": {}\n}}\n",
            self.radius.card,
            self.radius.overlay,
            self.radius.control,
            self.radius.search_box,
            self.size.taskbar_height,
            self.size.start_w,
            self.size.start_h,
            self.size.flyout,
            self.motion.fast_ms,
            self.motion.normal_ms,
            self.motion.slow_ms,
            self.motion.start_open_ms,
            self.motion.start_close_ms,
            self.motion.toast_in_ms,
            self.motion.toast_dwell_ms,
            self.motion.tooltip_delay_ms,
            self.spacing[1],
            self.spacing[2],
            self.spacing[3],
            self.spacing[4],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_impossible_os_s_table() {
        let t = Tokens::default();
        assert_eq!(t.radius.card, 8.0);
        assert_eq!(t.size.taskbar_height, 48.0);
        assert_eq!(t.motion.fast_ms, 83);
        assert_eq!(t.motion.normal_ms, 167);
        assert_eq!(t.motion.slow_ms, 250);
        assert_eq!(t.elevation.card, [2.0, 4.0, 24.0]);
        assert_eq!(t.type_scale.body, [14.0, 20.0]);
        assert_eq!(t.spacing[2], 8.0);
    }

    #[test]
    fn a_tokens_json_round_trips() {
        let t = Tokens::default();
        let text = t.to_json();
        let back = Tokens::from_json(&text);
        assert_eq!(back, t);
    }

    #[test]
    fn an_edited_token_overrides_only_that_field() {
        let t = Tokens::from_json("{\n  \"motion.normal_ms\": 250,\n  \"radius.card\": 12\n}");
        assert_eq!(t.motion.normal_ms, 250);
        assert_eq!(t.radius.card, 12.0);
        assert_eq!(t.motion.fast_ms, 83); // untouched
    }

    #[test]
    fn the_tween_speed_follows_the_motion_duration() {
        let t = Tokens::default();
        assert!((t.normal_speed() - 1000.0 / 167.0).abs() < 1e-3);
        assert_eq!(speed_for(0), 1000.0);
    }
}
