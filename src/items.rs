//! The item list of the glass layer (`TODO.md` Phase 3): draw order,
//! scissor rectangles and the premultiplied "over".

/// One glass item, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item {
    /// x, y, width, height.
    pub rect: [f32; 4],
    /// Higher draws later (on top).
    pub z: i32,
}

/// The indices of the items in draw order: back to front, stable for equal z.
pub fn draw_order(items: &[Item]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| items[i].z);
    order
}

/// The scissor rectangle of an item, clipped to the screen, grown by `margin`
/// (the shadow) and rounded outwards to whole pixels.
pub fn scissor_rect(rect: [f32; 4], screen: [u32; 2], margin: f32) -> Option<[u32; 4]> {
    let left = (rect[0] - margin).floor().max(0.0);
    let top = (rect[1] - margin).floor().max(0.0);
    let right = (rect[0] + rect[2] + margin).ceil().min(screen[0] as f32);
    let bottom = (rect[1] + rect[3] + margin).ceil().min(screen[1] as f32);
    if right <= left || bottom <= top {
        return None;
    }
    Some([
        left as u32,
        top as u32,
        (right - left) as u32,
        (bottom - top) as u32,
    ])
}

/// Premultiplied "over": `src` (already multiplied by its alpha) on top of
/// `dst` (also premultiplied).
pub fn over(dst: [f32; 4], src: [f32; 4]) -> [f32; 4] {
    let keep = 1.0 - src[3];
    [
        src[0] + dst[0] * keep,
        src[1] + dst[1] * keep,
        src[2] + dst[2] * keep,
        src[3] + dst[3] * keep,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(x: f32, y: f32, w: f32, h: f32, z: i32) -> Item {
        Item {
            rect: [x, y, w, h],
            z,
        }
    }

    #[test]
    fn draw_order_is_back_to_front_and_stable() {
        let items = vec![
            item(0.0, 0.0, 10.0, 10.0, 2),
            item(0.0, 0.0, 10.0, 10.0, 0),
            item(0.0, 0.0, 10.0, 10.0, 2),
            item(0.0, 0.0, 10.0, 10.0, 1),
        ];
        assert_eq!(draw_order(&items), vec![1, 3, 0, 2]);
    }

    #[test]
    fn an_empty_list_draws_nothing() {
        assert!(draw_order(&[]).is_empty());
    }

    #[test]
    fn the_scissor_is_grown_by_the_shadow_and_clipped_to_the_screen() {
        let screen = [1920, 1080];
        let scissor = scissor_rect([100.0, 200.0, 300.0, 50.0], screen, 8.0).unwrap();
        assert_eq!(scissor, [92, 192, 316, 66]);
    }

    #[test]
    fn an_item_off_screen_has_no_scissor() {
        let screen = [1920, 1080];
        assert!(scissor_rect([2000.0, 10.0, 100.0, 100.0], screen, 8.0).is_none());
        assert!(scissor_rect([-200.0, 10.0, 100.0, 100.0], screen, 8.0).is_none());
    }

    #[test]
    fn an_item_hanging_off_the_edge_is_clipped() {
        let screen = [1920, 1080];
        let scissor = scissor_rect([1900.0, 1070.0, 100.0, 100.0], screen, 0.0).unwrap();
        assert_eq!(scissor, [1900, 1070, 20, 10]);
    }

    #[test]
    fn a_zero_sized_item_has_no_scissor() {
        let screen = [1920, 1080];
        assert!(scissor_rect([100.0, 100.0, 0.0, 0.0], screen, 0.0).is_none());
    }

    #[test]
    fn over_puts_the_source_on_top() {
        let dst = [0.2, 0.4, 0.6, 1.0];
        let src = [0.5, 0.0, 0.0, 0.5]; // premultiplied half-red
        let out = over(dst, src);
        assert!((out[0] - 0.6).abs() < 1e-6);
        assert!((out[1] - 0.2).abs() < 1e-6);
        assert!((out[2] - 0.3).abs() < 1e-6);
        assert!((out[3] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn an_opaque_source_hides_what_is_under_it() {
        let dst = [1.0, 1.0, 1.0, 1.0];
        let src = [0.1, 0.2, 0.3, 1.0];
        assert_eq!(over(dst, src), src);
    }

    #[test]
    fn a_transparent_source_changes_nothing() {
        let dst = [0.3, 0.4, 0.5, 0.8];
        assert_eq!(over(dst, [0.0, 0.0, 0.0, 0.0]), dst);
    }

    #[test]
    fn two_items_in_order_composite_the_same_as_one_after_the_other() {
        let base = [0.1, 0.1, 0.1, 1.0];
        let a = [0.4, 0.0, 0.0, 0.5];
        let b = [0.0, 0.4, 0.0, 0.5];
        let ab = over(over(base, a), b);
        let ba = over(over(base, b), a);
        // order matters, and both stay premultiplied (alpha within 0..1)
        assert!(ab != ba);
        for c in ab {
            assert!((0.0..=1.0).contains(&c), "{c}");
        }
    }
}
