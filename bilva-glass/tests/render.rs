//! One rounded-rect glass item over a backdrop, drawn by the WGSL shader
//! (`TODO.md` Phase 3: "Done when one rounded-rect glass item draws over the
//! wallpaper").
//!
//! Needs a GPU adapter; without one the test prints that it was skipped.

use bilva_glass::{GlassParams, GlassRenderer};

const W: u32 = 400;
const H: u32 = 300;

/// A checker of two colours, so the refraction has something to bend.
fn backdrop() -> Vec<u8> {
    let mut v = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            let i = ((y * W + x) * 4) as usize;
            let on = ((x / 20) + (y / 20)) % 2 == 0;
            v[i] = if on { 220 } else { 40 };
            v[i + 1] = if on { 120 } else { 60 };
            v[i + 2] = if on { 60 } else { 200 };
            v[i + 3] = 255;
        }
    }
    v
}

#[test]
fn one_rounded_rect_glass_item_draws() {
    let mut glass = match GlassRenderer::new(W, H) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("no GPU adapter, skipping the glass test: {e}");
            return;
        }
    };
    glass.set_backdrop(&backdrop());

    // a 200 x 120 glass item in the middle of the 400 x 300 layer
    let params = GlassParams::rounded_rect([W as f32, H as f32], [200.0, 150.0], [200.0, 120.0]);
    let frame = glass.render(&params);
    assert_eq!(frame.len(), (W * H * 4) as usize, "the layer is not full size");

    let at = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y * W + x) * 4) as usize;
        [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
    };

    // the middle of the glass is opaque (premultiplied alpha ~ 1)
    let mid = at(200, 150);
    assert!(mid[3] > 200, "the glass centre is not opaque: {mid:?}");

    // far from the glass there is nothing
    let corner = at(5, 5);
    assert_eq!(corner[3], 0, "the layer is not transparent outside: {corner:?}");

    // just under the glass the drop shadow shows: faint, not opaque
    let shadow = at(200, 212);
    assert!(
        shadow[3] > 0 && shadow[3] < 200,
        "no drop shadow under the glass: {shadow:?}"
    );
}

fn at(frame: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * W + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
}

#[test]
fn two_items_composite_back_to_front() {
    let mut glass = match GlassRenderer::new(W, H) {
        Ok(g) => g,
        Err(_) => return,
    };
    glass.set_backdrop(&backdrop());

    // a red-tinted item behind, a blue-tinted one in front, overlapping
    let mut back = GlassParams::rounded_rect([W as f32, H as f32], [160.0, 150.0], [200.0, 120.0]);
    back.f = [1.0, 0.2, 0.2, 1.0];
    let mut front = GlassParams::rounded_rect([W as f32, H as f32], [240.0, 150.0], [200.0, 120.0]);
    front.f = [0.2, 0.2, 1.0, 1.0];

    let frame = glass.render_items(&[back, front]);
    assert_eq!(frame.len(), (W * H * 4) as usize);

    // the overlap (x = 200) is opaque and shows the front item's blue tint
    let overlap = at(&frame, 200, 150);
    assert!(overlap[3] > 200, "the overlap is not opaque: {overlap:?}");
    assert!(
        overlap[2] > overlap[0],
        "the front (blue) item should win in the overlap: {overlap:?}"
    );

    // only the back item (x = 100): red wins
    let back_only = at(&frame, 100, 150);
    assert!(back_only[3] > 200, "{back_only:?}");
    assert!(back_only[0] > back_only[2], "{back_only:?}");
}

#[test]
fn the_shape_switch_draws_a_pill_and_a_speech_bubble() {
    let mut glass = match GlassRenderer::new(W, H) {
        Ok(g) => g,
        Err(_) => return,
    };
    glass.set_backdrop(&backdrop());

    // a pill: shape 1 — its bounding-box corner is outside the round end
    let mut pill = GlassParams::rounded_rect([W as f32, H as f32], [200.0, 150.0], [200.0, 120.0]);
    pill.i[0] = 1.0;
    let frame = glass.render(&pill);
    assert!(at(&frame, 200, 150)[3] > 200, "the pill centre is not opaque");
    // the bounding-box corner is outside the round end: only the faint drop
    // shadow reaches it, never the glass
    let corner = at(&frame, 295, 205);
    assert!(corner[3] < 80, "the pill's corner should be shadow only: {corner:?}");
    // and far from the pill there is nothing at all
    assert_eq!(at(&frame, 5, 5)[3], 0, "far corner should be clear");

    // a speech bubble: shape 3, tail 16 px down from the middle
    let mut bubble = GlassParams::rounded_rect([W as f32, H as f32], [200.0, 150.0], [200.0, 120.0]);
    bubble.i[0] = 3.0;
    bubble.j = [0.0, 16.0, 1.0, 0.0];
    let frame = glass.render(&bubble);
    assert!(at(&frame, 200, 150)[3] > 200, "the bubble body is not opaque");
    assert!(
        at(&frame, 200, 218)[3] > 100,
        "the tail under the bubble body should be drawn: {:?}",
        at(&frame, 200, 218)
    );
    // away from the tail the bubble is gone
    assert!(
        at(&frame, 60, 218)[3] < 20,
        "the tail should be local: {:?}",
        at(&frame, 60, 218)
    );
}

#[test]
fn an_empty_list_and_an_off_screen_item_leave_a_clear_layer() {
    let mut glass = match GlassRenderer::new(W, H) {
        Ok(g) => g,
        Err(_) => return,
    };
    glass.set_backdrop(&backdrop());

    // draw something first so the layer is not empty to begin with
    let params = GlassParams::rounded_rect([W as f32, H as f32], [200.0, 150.0], [200.0, 120.0]);
    let _ = glass.render(&params);

    // an empty list clears the layer
    let frame = glass.render_items(&[]);
    assert_eq!(frame.len(), (W * H * 4) as usize);
    assert!(
        frame.chunks(4).all(|p| p[3] == 0),
        "an empty list left a stale frame"
    );

    // an item wholly off screen is skipped (it used to draw unscissored)
    let mut off = GlassParams::rounded_rect([W as f32, H as f32], [200.0, 150.0], [200.0, 120.0]);
    off.a[2] = 2000.0;
    let frame = glass.render(&off);
    assert!(
        frame.chunks(4).all(|p| p[3] == 0),
        "an off-screen item drew something"
    );
}
