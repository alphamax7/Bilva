//! The menu bar — `TODO.md` Phase 4: the right-aligned status items and the
//! clock.

/// One status item in the bar.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusItem {
    pub title: String,
    /// Width in CSS px.
    pub width: f32,
}

/// Which items fit in a bar of `width` px, in order, from the right.
///
/// Items are taken right to left; the first one that does not fit stops the
/// fill, so the clock (the last item) is always kept.
pub fn fit(items: &[StatusItem], width: f32, padding: f32) -> Vec<usize> {
    let mut out = Vec::new();
    let mut used = padding;
    for (i, item) in items.iter().enumerate().rev() {
        if used + item.width > width {
            break;
        }
        used += item.width;
        out.push(i);
    }
    out.reverse();
    out
}

/// The x of each shown item, right-aligned inside `width`.
pub fn positions(items: &[StatusItem], shown: &[usize], width: f32, padding: f32) -> Vec<f32> {
    let mut x = width - padding;
    let mut out = vec![0.0; shown.len()];
    for (slot, &i) in shown.iter().enumerate().rev() {
        x -= items[i].width;
        out[slot] = x;
    }
    out
}

/// The clock text: `14:05` in 24-hour mode, `2:05 PM` otherwise.
pub fn clock_text(seconds_since_midnight: u32, twenty_four_hour: bool) -> String {
    let s = seconds_since_midnight % 86_400;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    if twenty_four_hour {
        format!("{h:02}:{m:02}")
    } else {
        let suffix = if h < 12 { "AM" } else { "PM" };
        let h12 = match h % 12 {
            0 => 12,
            other => other,
        };
        format!("{h12}:{m:02} {suffix}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str, width: f32) -> StatusItem {
        StatusItem {
            title: title.into(),
            width,
        }
    }

    #[test]
    fn everything_fits_in_a_wide_bar() {
        let items = [
            item("wifi", 30.0),
            item("battery", 40.0),
            item("clock", 60.0),
        ];
        assert_eq!(fit(&items, 500.0, 8.0), vec![0, 1, 2]);
    }

    #[test]
    fn the_clock_is_kept_when_the_bar_is_narrow() {
        let items = [
            item("wifi", 30.0),
            item("battery", 40.0),
            item("clock", 60.0),
        ];
        // 8 + 60 = 68 fits; adding battery (40) = 108 > 80
        assert_eq!(fit(&items, 80.0, 8.0), vec![2]);
    }

    #[test]
    fn positions_are_right_aligned() {
        let items = [item("a", 30.0), item("b", 40.0)];
        let shown = [0, 1];
        let pos = positions(&items, &shown, 200.0, 10.0);
        assert_eq!(pos, vec![200.0 - 10.0 - 40.0 - 30.0, 200.0 - 10.0 - 40.0]);
    }

    #[test]
    fn the_clock_is_24_hour_by_default_shape() {
        assert_eq!(clock_text(0, true), "00:00");
        assert_eq!(clock_text(14 * 3600 + 5 * 60, true), "14:05");
        assert_eq!(clock_text(23 * 3600 + 59 * 60 + 59, true), "23:59");
    }

    #[test]
    fn the_twelve_hour_clock_has_am_pm_and_midnight_is_12() {
        assert_eq!(clock_text(0, false), "12:00 AM");
        assert_eq!(clock_text(12 * 3600 + 30 * 60, false), "12:30 PM");
        assert_eq!(clock_text(14 * 3600 + 5 * 60, false), "2:05 PM");
        assert_eq!(clock_text(9 * 3600, false), "9:00 AM");
    }

    #[test]
    fn a_day_rolls_over() {
        assert_eq!(clock_text(86_400 + 3600, true), "01:00");
    }

    #[test]
    fn an_empty_bar_fits_nothing() {
        assert!(fit(&[], 200.0, 8.0).is_empty());
    }
}
