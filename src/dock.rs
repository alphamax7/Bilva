//! The dock — `TODO.md` Phase 4: magnification and layout.
//!
//! macOS-style magnification: an icon grows as the pointer comes near, the
//! neighbours grow less, and the icons spread apart to make room.

/// One dock icon.
#[derive(Debug, Clone, PartialEq)]
pub struct DockItem {
    pub name: String,
    /// Width in CSS px at rest.
    pub width: f32,
}

/// The scale of an icon `distance` px from the pointer, horizontally:
/// 1.0 beyond `reach`, `max_scale` directly under it.
pub fn magnification(distance: f32, reach: f32, max_scale: f32) -> f32 {
    if reach <= 0.0 || max_scale <= 1.0 {
        return 1.0;
    }
    if distance >= reach {
        return 1.0;
    }
    let t = 1.0 - distance / reach;
    1.0 + (max_scale - 1.0) * t * t
}

/// Is the pointer close enough to the dock to magnify it? The horizontal
/// reach is the vertical one too: a pointer in the same column but far above
/// the dock leaves it at rest.
pub fn pointer_near(pointer: [f32; 2], dock_y: f32, reach: f32) -> bool {
    (pointer[1] - dock_y).abs() <= reach
}

/// Where each icon ends up: its centre x and its scale.
///
/// `pointer_x` is relative to the dock's centre (0 = the middle of the dock,
/// the same space the returned centres are in); `None` (pointer away) leaves
/// the dock at rest. Icons keep their order and the dock stays centred on its
/// resting centre, so magnifying one icon pushes the others aside.
pub fn layout(
    items: &[DockItem],
    pointer_x: Option<f32>,
    reach: f32,
    max_scale: f32,
    gap: f32,
) -> Vec<(f32, f32)> {
    if items.is_empty() {
        return Vec::new();
    }
    // the resting layout, centred on 0
    let total: f32 = items.iter().map(|i| i.width).sum::<f32>() + gap * (items.len() - 1) as f32;
    let mut rest = Vec::with_capacity(items.len());
    let mut x = -total / 2.0;
    for item in items {
        rest.push(x + item.width / 2.0);
        x += item.width + gap;
    }

    match pointer_x {
        None => rest.iter().map(|&c| (c, 1.0)).collect(),
        Some(px) => {
            let scales: Vec<f32> = rest
                .iter()
                .map(|&c| magnification((px - c).abs(), reach, max_scale))
                .collect();
            // widths grow with the scale; keep the whole dock centred
            let widths: Vec<f32> = items
                .iter()
                .zip(&scales)
                .map(|(item, &s)| item.width * s)
                .collect();
            let total: f32 = widths.iter().sum::<f32>() + gap * (items.len() - 1) as f32;
            let mut out = Vec::with_capacity(items.len());
            let mut x = -total / 2.0;
            for (w, &s) in widths.iter().zip(&scales) {
                out.push((x + w / 2.0, s));
                x += w + gap;
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<DockItem> {
        (0..5)
            .map(|i| DockItem {
                name: format!("app{i}"),
                width: 64.0,
            })
            .collect()
    }

    #[test]
    fn a_pointer_above_the_dock_does_not_magnify_it() {
        assert!(pointer_near([0.0, 980.0], 1000.0, 120.0));
        assert!(pointer_near([0.0, 880.0], 1000.0, 120.0)); // exactly at the reach
        assert!(!pointer_near([0.0, 879.0], 1000.0, 120.0));
        assert!(!pointer_near([0.0, 300.0], 1000.0, 120.0)); // the same column, far above
    }

    #[test]
    fn far_from_the_pointer_nothing_grows() {
        assert_eq!(magnification(500.0, 120.0, 1.6), 1.0);
        let laid = layout(&items(), None, 120.0, 1.6, 8.0);
        assert!(laid.iter().all(|&(_, s)| s == 1.0));
    }

    #[test]
    fn directly_under_the_pointer_is_the_maximum() {
        assert!((magnification(0.0, 120.0, 1.6) - 1.6).abs() < 1e-6);
    }

    #[test]
    fn the_growth_falls_off_to_the_reach() {
        let near = magnification(30.0, 120.0, 1.6);
        let far = magnification(90.0, 120.0, 1.6);
        assert!(near > far);
        assert!(far > 1.0);
        assert_eq!(magnification(120.0, 120.0, 1.6), 1.0);
    }

    #[test]
    fn the_icon_under_the_pointer_is_the_biggest() {
        let laid = layout(&items(), Some(0.0), 120.0, 1.6, 8.0);
        // the middle icon sits at 0 in the resting layout: it is the one that grows
        let scales: Vec<f32> = laid.iter().map(|&(_, s)| s).collect();
        let max_index = scales
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap()
            .0;
        assert_eq!(max_index, 2, "scales {scales:?}");
        assert!((scales[2] - 1.6).abs() < 1e-5);
    }

    #[test]
    fn the_dock_stays_centred_when_one_icon_grows() {
        let laid = layout(&items(), Some(0.0), 120.0, 1.6, 8.0);
        let first = laid[0].0;
        let last = laid[laid.len() - 1].0;
        assert!((first + last).abs() < 1e-4, "{first} {last}");
    }

    #[test]
    fn the_icons_keep_their_order() {
        let laid = layout(&items(), Some(-100.0), 120.0, 1.6, 8.0);
        for pair in laid.windows(2) {
            assert!(pair[0].0 < pair[1].0, "{laid:?}");
        }
    }

    #[test]
    fn an_empty_dock_has_no_layout() {
        assert!(layout(&[], Some(0.0), 120.0, 1.6, 8.0).is_empty());
    }
}
