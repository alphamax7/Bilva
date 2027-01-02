//! The Windows desktop wallpaper host: draws the wgpu ASCII shoreline on the
//! desktop, behind the icons. Ported from ascii_wave (MIT OR Apache-2.0).
//!
//! The window, the slot below the icons, the timers and the frame loop live in
//! `bilva_wallpaper::host`, so the shell can host the wallpaper on its own
//! device (one event loop, one adapter) and this binary is just the standalone
//! host: its own device and its own message loop.
#![allow(clippy::upper_case_acronyms)] // Win32 names kept as Windows spells them

use bilva_wallpaper::{host, Renderer};

fn build_version() -> String {
    if let Ok(v) = std::env::var("BILVA_BUILD") {
        let v = v.trim().to_string();
        if !v.is_empty() {
            return v;
        }
    }
    for p in ["BUILD", "../BUILD"] {
        if let Ok(t) = std::fs::read_to_string(p) {
            let t = t.trim().to_string();
            if !t.is_empty() {
                return t;
            }
        }
    }
    "?".to_string()
}

fn main() {
    println!("[bilva] build {}", build_version());
    println!("bilva-wallpaper {}", bilva_wallpaper::VERSION);

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let renderer = match pollster::block_on(Renderer::new(&instance)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[wallpaper] {e}");
            return;
        }
    };

    let hwnd = host::create(renderer);
    if hwnd == 0 {
        return;
    }
    println!("[wallpaper] running, hwnd {hwnd}. Ctrl+C or Ctrl+Alt+Shift+Q to stop.");
    host::run_message_loop(hwnd);
}
