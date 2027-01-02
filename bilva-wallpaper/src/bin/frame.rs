//! Render one frame of the shoreline headlessly and write a PPM (P6) file.
//!
//! ```text
//! cargo run --bin frame -- out.ppm [t]
//! ```
//!
//! `t` is the time in seconds (the shoreline period is 14 s).

use bilva_wallpaper::{Renderer, HEIGHT, WIDTH};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| "frame.ppm".to_string());
    let t: f32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let mut renderer = pollster::block_on(Renderer::new(&instance))
        .expect("no GPU adapter for the wallpaper pipeline");

    renderer.render(t, None);
    let pixels = renderer.read_pixels();
    assert_eq!(
        pixels.len(),
        (WIDTH * HEIGHT * 4) as usize,
        "the readback is not a full frame"
    );

    let mut out = Vec::with_capacity(pixels.len() / 4 * 3 + 32);
    out.extend_from_slice(format!("P6\n{} {}\n255\n", WIDTH, HEIGHT).as_bytes());
    for p in pixels.chunks(4) {
        out.extend_from_slice(&p[..3]);
    }
    std::fs::write(&path, &out).expect("write the PPM");
    println!("wrote {path}: {WIDTH}x{HEIGHT} at t = {t}");
}
