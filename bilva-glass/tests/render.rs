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
    assert_eq!(
        frame.len(),
        (W * H * 4) as usize,
        "the layer is not full size"
    );

    let at = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y * W + x) * 4) as usize;
        [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
    };

    // the middle of the glass is opaque (premultiplied alpha ~ 1)
    let mid = at(200, 150);
    assert!(mid[3] > 200, "the glass centre is not opaque: {mid:?}");

    // far from the glass there is nothing
    let corner = at(5, 5);
    assert_eq!(
        corner[3], 0,
        "the layer is not transparent outside: {corner:?}"
    );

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
    assert!(
        at(&frame, 200, 150)[3] > 200,
        "the pill centre is not opaque"
    );
    // the bounding-box corner is outside the round end: only the faint drop
    // shadow reaches it, never the glass
    let corner = at(&frame, 295, 205);
    assert!(
        corner[3] < 80,
        "the pill's corner should be shadow only: {corner:?}"
    );
    // and far from the pill there is nothing at all
    assert_eq!(at(&frame, 5, 5)[3], 0, "far corner should be clear");

    // a speech bubble: shape 3, tail 16 px down from the middle
    let mut bubble =
        GlassParams::rounded_rect([W as f32, H as f32], [200.0, 150.0], [200.0, 120.0]);
    bubble.i[0] = 3.0;
    bubble.j = [0.0, 16.0, 1.0, 0.0];
    let frame = glass.render(&bubble);
    assert!(
        at(&frame, 200, 150)[3] > 200,
        "the bubble body is not opaque"
    );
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

#[test]
fn a_bad_reload_keeps_the_last_good_shader_and_a_good_one_bumps_the_version() {
    let mut glass = match GlassRenderer::new(W, H) {
        Ok(g) => g,
        Err(_) => return,
    };
    glass.set_backdrop(&backdrop());
    assert_eq!(glass.shader_version(), 1);

    let params = GlassParams::rounded_rect([W as f32, H as f32], [200.0, 150.0], [200.0, 120.0]);

    // a shader that does not compile is refused; the old pipeline keeps running
    let bad = format!("{}\nfn broken( -> {{", bilva::shaders::GLASS);
    assert!(glass.reload(&bad).is_err(), "a broken shader was accepted");
    assert_eq!(glass.shader_version(), 1);
    let frame = glass.render(&params);
    assert!(
        at(&frame, 200, 150)[3] > 200,
        "the last good shader stopped working after a bad reload"
    );

    // the same source again is not a change
    assert_eq!(glass.reload(bilva::shaders::GLASS).unwrap(), 1);

    // a valid change is accepted and bumps the version
    let good = format!("{}\n// hot reload works", bilva::shaders::GLASS);
    assert_eq!(glass.reload(&good).unwrap(), 2);
    assert_eq!(glass.shader_version(), 2);
    let frame = glass.render(&params);
    assert!(at(&frame, 200, 150)[3] > 200);
}

#[test]
fn the_config_numbers_reach_the_params() {
    let config = bilva::config::parse(
        "[glass]\nrefraction_strength = 3.5\ncorner_radius = 30.0\nblur_radius = 20.0\n",
    )
    .unwrap();
    let p = GlassParams::from_config(
        &config.glass,
        [W as f32, H as f32],
        [200.0, 150.0],
        [200.0, 120.0],
    );
    assert_eq!(p.d[0], 3.5, "refraction");
    assert_eq!(p.e[1], 30.0, "corner radius");
    assert_eq!(p.i[2], 20.0, "blur radius");
    // and the rest keeps the default
    assert_eq!(p.e[3], 18.0, "shadow softness default");
}

#[test]
fn the_text_shape_draws_from_the_sdf_texture() {
    let mut glass = match GlassRenderer::new(W, H) {
        Ok(g) => g,
        Err(_) => return,
    };
    glass.set_backdrop(&backdrop());

    // an 8x8 SDF: the middle 4x4 is inside the glyph (negative), the border
    // outside. 1.0 stands for 512 px, so 0.05 is 25.6 px.
    // The SDF is an atlas of 32 rows (u.j.w picks the row), so the glyph goes
    // in row 0 and the other 31 rows stay empty.
    let mut row0 = vec![0.05f32; 8 * 8];
    for y in 2..6 {
        for x in 2..6 {
            row0[y * 8 + x] = -0.05;
        }
    }
    let mut values = vec![0.0f32; 8 * 8 * 32];
    values[..64].copy_from_slice(&row0);
    glass.set_sdf(&values, 8, 8 * 32);

    let mut text = GlassParams::rounded_rect([W as f32, H as f32], [200.0, 150.0], [200.0, 120.0]);
    text.i[0] = 2.0; // the text shape
    text.j[0] = 1.0; // css px per SDF px

    let frame = glass.render(&text);
    assert!(
        at(&frame, 200, 150)[3] > 200,
        "the glyph centre is not drawn: {:?}",
        at(&frame, 200, 150)
    );
    // the box edge samples the positive part of the SDF: no glass there
    let edge = at(&frame, 200, 92);
    assert!(edge[3] < 80, "the glyph edge should be outside: {edge:?}");
}

#[test]
fn the_flow_shader_compiles() {
    // Spike G: flow.wgsl is not used by the glass pipeline yet, but it must
    // pass naga — create the module inside an error scope and check.
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        {
            Ok(a) => a,
            Err(_) => return,
        };
    let (device, _queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let guard = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let _module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("flow.wgsl"),
        source: wgpu::ShaderSource::Wgsl(bilva::shaders::FLOW.into()),
    });
    let error = pollster::block_on(guard.pop());
    assert!(error.is_none(), "flow.wgsl failed to compile: {error:?}");
}

#[test]
fn the_wallpaper_texture_is_refracted_when_the_item_asks_for_it() {
    // Spike H: an item with u.k.x > 0.5 samples the live wallpaper instead of
    // the captured desktop.
    let mut glass = match GlassRenderer::new(W, H) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("no GPU adapter, skipping the glass test: {e}");
            return;
        }
    };
    glass.set_backdrop(&backdrop());
    // a flat green wallpaper: unmistakable next to the checker backdrop
    let mut wallpaper = vec![0u8; (W * H * 4) as usize];
    for p in wallpaper.as_chunks_mut::<4>().0 {
        p[0] = 20;
        p[1] = 220;
        p[2] = 40;
        p[3] = 255;
    }
    glass.set_wallpaper(&wallpaper, W, H);

    let mut params =
        GlassParams::rounded_rect([W as f32, H as f32], [200.0, 150.0], [200.0, 120.0]);
    params.k[0] = 1.0; // sample the wallpaper texture

    let frame = glass.render(&params);
    let mid = at(&frame, 200, 150);
    assert!(mid[3] > 200, "the glass centre is not opaque: {mid:?}");
    assert!(
        mid[1] > mid[0] + 40 && mid[1] > mid[2] + 40,
        "the centre is not the green wallpaper: {mid:?}"
    );
}
