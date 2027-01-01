//! Widgets — `TODO.md` Phase 4: drag, snap to a grid, and persist the
//! position across restarts.

/// One widget on the desktop.
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    pub kind: String,
    /// Top-left corner in screen pixels.
    pub x: i32,
    pub y: i32,
}

/// Snap a dragged widget's corner to the nearest grid step and keep it on
/// screen (the widget's own size counts).
pub fn snap(x: i32, y: i32, grid: i32, screen: [i32; 2], size: [i32; 2]) -> (i32, i32) {
    let grid = grid.max(1);
    let snap_to = |v: i32, limit: i32| -> i32 {
        let snapped = ((v as f32 / grid as f32).round() as i32) * grid;
        snapped.clamp(0, (limit - 1).max(0))
    };
    (
        snap_to(x, screen[0] - size[0]),
        snap_to(y, screen[1] - size[1]),
    )
}

/// The widget list as TOML lines for the config file, so positions survive a
/// restart (`[widgets]` in `src/config.rs`).
pub fn to_toml(widgets: &[Widget]) -> String {
    let mut out = String::from("[widgets]\nlist = [");
    for (i, w) in widgets.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&format!("\"{}\"", w.kind));
    }
    out.push_str("]\n");
    for w in widgets {
        out.push_str(&format!("{} = [{}, {}]\n", w.kind, w.x, w.y));
    }
    out
}

/// Read the positions back: `kind = [x, y]` lines under `[widgets]`.
pub fn from_toml(text: &str) -> Vec<Widget> {
    let mut out = Vec::new();
    let mut in_widgets = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_widgets = line == "[widgets]";
            continue;
        }
        if !in_widgets || line.starts_with("list") || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (kind, rest) = match line.split_once('=') {
            Some(pair) => pair,
            None => continue,
        };
        let rest = rest.trim().trim_start_matches('[').trim_end_matches(']');
        let mut parts = rest.split(',');
        let (x, y) = match (parts.next(), parts.next()) {
            (Some(x), Some(y)) => (x, y),
            _ => continue,
        };
        if let (Ok(x), Ok(y)) = (x.trim().parse::<i32>(), y.trim().parse::<i32>()) {
            out.push(Widget {
                kind: kind.trim().to_string(),
                x,
                y,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_widget_snaps_to_the_nearest_grid_step() {
        assert_eq!(snap(37, 61, 20, [1920, 1080], [200, 100]), (40, 60));
        // exactly halfway rounds up
        assert_eq!(snap(10, 30, 20, [1920, 1080], [200, 100]), (20, 40));
    }

    #[test]
    fn a_widget_never_leaves_the_screen() {
        // dragged past the right edge: the widget's width counts
        let (x, y) = snap(5000, 5000, 20, [1920, 1080], [200, 100]);
        assert!(x <= 1920 - 200, "{x}");
        assert!(y <= 1080 - 100, "{y}");
        let (x, y) = snap(-50, -50, 20, [1920, 1080], [200, 100]);
        assert_eq!((x, y), (0, 0));
    }

    #[test]
    fn a_grid_of_one_is_a_no_op() {
        assert_eq!(snap(37, 61, 1, [1920, 1080], [10, 10]), (37, 61));
    }

    #[test]
    fn positions_survive_a_round_trip() {
        let widgets = vec![
            Widget {
                kind: "clock".into(),
                x: 40,
                y: 60,
            },
            Widget {
                kind: "weather".into(),
                x: 300,
                y: 500,
            },
        ];
        let text = to_toml(&widgets);
        assert_eq!(from_toml(&text), widgets);
    }

    #[test]
    fn a_file_without_widgets_reads_empty() {
        assert!(from_toml("[glass]\ncorner_radius = 12.0\n").is_empty());
        assert!(from_toml("").is_empty());
    }

    #[test]
    fn a_broken_line_is_skipped() {
        let text = "[widgets]\nclock = [10, 20]\nweather = oops\n";
        let widgets = from_toml(text);
        assert_eq!(widgets.len(), 1);
        assert_eq!(widgets[0].kind, "clock");
    }
}
