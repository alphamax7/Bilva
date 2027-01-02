//! One headless frame of the shoreline at 1920x1080 — the "Done when" of the
//! Phase 2 pipeline item: "the shoreline renders at 1920x1080 into a texture".
//!
//! Needs a GPU adapter (any wgpu 0.19 backend). Without one the test prints
//! that it was skipped and passes — CI runners have no GPU.

use bilva_wallpaper::{Renderer, HEIGHT, WIDTH};

#[test]
fn one_frame_renders_at_full_size() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let mut renderer = match pollster::block_on(Renderer::new(&instance)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("no GPU adapter, skipping the render test: {e}");
            return;
        }
    };

    renderer.render(0.0, None);
    let pixels = renderer.read_pixels();
    assert_eq!(
        pixels.len(),
        (WIDTH * HEIGHT * 4) as usize,
        "the readback is not a full 1920x1080 RGBA frame"
    );

    let lit = pixels
        .chunks(4)
        .filter(|p| p[0] > 8 || p[1] > 8 || p[2] > 8)
        .count();
    eprintln!("lit pixels: {lit} of {}", WIDTH * HEIGHT);
    assert!(lit > 1000, "the frame is blank: {lit} lit pixels");
}
