//! `bilva-shell --edit [surface]`: a window with a live preview of one surface
//! and the eight glass numbers beside it. A left click on a row steps the
//! value, a right click resets it — the preview is rendered again at once and
//! `bilva.toml` is written. Left/Right cycles the surfaces, Esc closes.
//!
//! The frame is one offscreen glass render (the preview on the left, the panel
//! on the right) blitted into the window with `SetDIBitsToDevice`: no wgpu
//! swap chain, no overlay, so it can run beside the shell.

use super::*;

const PREVIEW_W: u32 = 1280;
const PREVIEW_H: u32 = 720;
const PANEL_W: i32 = 320;
const WIN_W: u32 = PREVIEW_W + PANEL_W as u32;
const WIN_H: u32 = PREVIEW_H;
const ROW_TOP: i32 = 120;
const ROW_H: i32 = 64;
const WS_VISIBLE: u32 = 0x1000_0000;

static EDITOR_DIRTY: AtomicBool = AtomicBool::new(true);
static EDITOR_SURFACE: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static EDITOR_GLASS: std::sync::Mutex<Option<bilva::config::GlassParams>> =
    std::sync::Mutex::new(None);

/// The value of one glass row and the top of its range (for the bar).
fn glass_value(g: &bilva::config::GlassParams, row: usize) -> (f32, f32) {
    match row {
        0 => (g.refraction_strength, 8.0),
        1 => (g.edge_thickness, 60.0),
        2 => (g.chromatic_aberration, 0.2),
        3 => (g.frosted_opacity, 1.0),
        4 => (g.grain_opacity, 0.3),
        5 => (g.corner_radius, 60.0),
        6 => (g.shadow_opacity, 1.0),
        _ => (g.shadow_softness, 60.0),
    }
}

/// A click in the panel: step (or reset) that row's glass number.
fn editor_click(lparam: isize, reset: bool) {
    let [x, y] = mouse_xy(lparam);
    if x < PREVIEW_W as i32 || y < ROW_TOP {
        return;
    }
    let row = ((y - ROW_TOP) / ROW_H) as usize;
    if row >= SETTINGS_ROWS.len() {
        return;
    }
    if let Ok(mut guard) = EDITOR_GLASS.lock() {
        if let Some(glass) = guard.as_mut() {
            let line = if reset {
                settings_reset(glass, row)
            } else {
                settings_step(glass, row)
            };
            println!("[shell] editor: {line}");
            save_config(glass);
        }
    }
    EDITOR_DIRTY.store(true, Ordering::SeqCst);
}

/// Left/Right: the next surface to preview.
fn editor_cycle(step: isize) {
    let n = CRX_SURFACES.len();
    let now = EDITOR_SURFACE.load(Ordering::SeqCst) as isize;
    let next = (now + step).rem_euclid(n as isize) as usize;
    EDITOR_SURFACE.store(next, Ordering::SeqCst);
    println!("[shell] editor: preview {}", CRX_SURFACES[next]);
    EDITOR_DIRTY.store(true, Ordering::SeqCst);
}

unsafe extern "system" fn editor_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_LBUTTONDOWN {
        editor_click(lparam, false);
        return 0;
    }
    if msg == WM_RBUTTONDOWN {
        editor_click(lparam, true);
        return 0;
    }
    if msg == WM_KEYDOWN {
        if wparam == VK_ESCAPE {
            PostQuitMessage(0);
            return 0;
        }
        if wparam == VK_LEFT as usize {
            editor_cycle(-1);
            return 0;
        }
        if wparam == VK_RIGHT as usize {
            editor_cycle(1);
            return 0;
        }
    }
    if msg == WM_CLOSE {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Copy the rendered RGBA frame into the window (BGRA for the DIB).
unsafe fn editor_blit(hwnd: Hwnd, rgba: &[u8], bgra: &mut [u8], w: u32, h: u32) -> bool {
    let hdc = GetDC(hwnd);
    if hdc.is_null() {
        return false;
    }
    let bmi = BitmapInfoHeader {
        bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
        bi_width: w as i32,
        bi_height: -(h as i32), // top-down
        bi_planes: 1,
        bi_bit_count: 32,
        bi_compression: 0, // BI_RGB
        ..Default::default()
    };
    // RGBA -> BGRA a word at a time into the caller's buffer (no allocation
    // per frame): swap the red and blue bytes, alpha opaque
    for (dst, src) in bgra.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = 255;
    }
    let ok = SetDIBitsToDevice(
        hdc,
        0,
        0,
        w,
        h,
        0,
        0,
        0,
        h,
        bgra.as_ptr() as *const c_void,
        &bmi,
        0, // DIB_RGB_COLORS
    );
    ReleaseDC(hwnd, hdc);
    ok != 0
}

/// The panel items: a plain dark card, a row pill, the row's label (atlas rows
/// 7..=14) and a bar showing the value's share of its range.
fn editor_panel_items(
    glass_config: &bilva::config::GlassParams,
    glass: &bilva::config::GlassParams,
) -> Vec<GlassParams> {
    let window = [WIN_W as f32, WIN_H as f32];
    let cx = PREVIEW_W as f32 + PANEL_W as f32 / 2.0;
    let mut items = Vec::new();
    let mut panel = GlassParams::from_config(
        glass_config,
        window,
        [cx, WIN_H as f32 / 2.0],
        [PANEL_W as f32, WIN_H as f32],
    );
    panel.i[0] = 4.0; // plain colour
    panel.f = [0.07, 0.08, 0.10, 1.0];
    items.push(panel);
    for i in 0..SETTINGS_ROWS.len() {
        let cy = ROW_TOP as f32 + ROW_H as f32 * (i as f32 + 0.5);
        let mut row = GlassParams::from_config(
            glass_config,
            window,
            [cx, cy],
            [PANEL_W as f32 - 24.0, ROW_H as f32 - 12.0],
        );
        row.i[0] = 4.0;
        row.f = [0.16, 0.18, 0.22, 1.0];
        items.push(row);
        items.push(atlas_text_item(
            glass_config,
            window,
            [PREVIEW_W as f32 + 24.0 + 60.0, cy - 8.0],
            [120.0, 30.0],
            7 + i,
        ));
        let (v, max) = glass_value(glass, i);
        let frac = (v / max).clamp(0.0, 1.0);
        let bar_w = ((PANEL_W as f32 - 48.0) * frac).max(6.0);
        let mut bar = GlassParams::from_config(
            glass_config,
            window,
            [PREVIEW_W as f32 + 24.0 + bar_w / 2.0, cy + 14.0],
            [bar_w, 6.0],
        );
        bar.i[0] = 1.0; // a pill
        bar.f = [0.55, 0.80, 0.95, 1.0];
        items.push(bar);
    }
    items
}

/// The editor window: render, blit, pump the messages, repeat.
pub(crate) fn editor_main(surface: &str) -> Result<String, String> {
    let glass_config = crx_config();
    if let Ok(mut g) = EDITOR_GLASS.lock() {
        *g = Some(glass_config.clone());
    }
    let surf_i = CRX_SURFACES
        .iter()
        .position(|s| *s == surface)
        .ok_or_else(|| {
            format!(
                "unknown surface `{surface}` ({})",
                CRX_SURFACES.join(", ")
            )
        })?;
    EDITOR_SURFACE.store(surf_i, Ordering::SeqCst);
    EDITOR_DIRTY.store(true, Ordering::SeqCst);

    unsafe {
        let class = wide("BilvaEditor");
        let title = wide("Bilva editor");
        let wc = WndClassW {
            style: 0,
            wnd_proc: editor_wndproc,
            class_extra: 0,
            window_extra: 0,
            instance: null_mut(),
            icon: null_mut(),
            cursor: null_mut(),
            background: null_mut(),
            menu_name: null(),
            class_name: class.as_ptr(),
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST, // above the shell's overlay, which covers the screen
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            80,
            60,
            WIN_W as i32,
            WIN_H as i32,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if hwnd.is_null() {
            return Err("CreateWindowExW failed".to_string());
        }
        SetForegroundWindow(hwnd);
        println!(
            "[shell] editor: {} — left click a row to step it, right click to reset, \
             Left/Right cycles the surface, Esc closes",
            CRX_SURFACES[surf_i]
        );

        let mut renderer = GlassRenderer::new(WIN_W, WIN_H)?;
        renderer.set_backdrop(&crx_backdrop(WIN_W, WIN_H));
        let font = crx_font()
            .ok_or("the font bilva-wallpaper/assets/DejaVuSansMono.ttf was not found")?;
        let mut atlas = TextAtlas::new(512, 128);
        let mut shown = usize::MAX;
        let mut msg: Msg = std::mem::zeroed();
        // one blit buffer for the life of the window: no allocation per frame
        let mut bgra = vec![0u8; (WIN_W * WIN_H * 4) as usize];
        loop {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return Ok(format!(
                        "closed ({})",
                        CRX_SURFACES[shown.min(CRX_SURFACES.len() - 1)]
                    ));
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let want = EDITOR_SURFACE.load(Ordering::SeqCst);
            let mut drew = false;
            if EDITOR_DIRTY.swap(false, Ordering::SeqCst) || want != shown {
                shown = want;
                let glass = EDITOR_GLASS
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .unwrap_or_else(|| glass_config.clone());
                let (mut labels, mut items) = crx_items(
                    &mut renderer,
                    CRX_SURFACES[shown],
                    &glass,
                    PREVIEW_W,
                    PREVIEW_H,
                )?;
                for (i, row) in SETTINGS_ROWS.iter().enumerate() {
                    labels[7 + i] = row.to_string();
                }
                atlas.update(&mut renderer, &font, &labels);
                items.extend(editor_panel_items(&glass, &glass));
                let rgba = renderer.render_items(&items);
                if rgba.len() == (WIN_W * WIN_H * 4) as usize {
                    editor_blit(hwnd, &rgba, &mut bgra, WIN_W, WIN_H);
                    drew = true;
                }
            }
            // idle: block until a message arrives (a click, a key, a close)
            if !drew {
                WaitMessage();
            }
        }
    }
}
