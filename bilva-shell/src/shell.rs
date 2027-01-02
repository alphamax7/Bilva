//! `shell_main` (the whole shell: setup, the loop, every surface) and the
//! `-crx` headless preview.

use super::*;

/// The kit layer (u.k.z) every surface draws with. The shader's vocabulary is
/// 0 off, 1.0 dock, 1.3 dock light, 2.0 menu, 2.3 menu light, 3.0 dark window,
/// 4.0 light window, 6.0 light button, 7.0 dark button, 8.0 dock inner shadows.
/// Change a value here and in the surface's own `k[2] = …` line.
///
/// | surface | kit | | surface | kit |
/// |---|---|---|---|---|
/// | dock chips | 1.0 | | menu bar pill | 2.0 |
/// | status pills | 2.3 | | widget card | 2.0 |
/// | notification card | 2.0 | | tray card | 2.0 |
/// | start menu | 2.0 | | PC Settings | 2.0 |
/// | file panel | 2.0 | | app switcher | 2.0 |
/// | search + results | 2.0 | | volume flyout | 2.0 |
/// | dock menu | 2.0 | | lock screen | 3.0 |
///
/// Row pills inside a card keep 0: they are plain glass over the card.
/// The screen size the preview renders at (1920x1080 when it cannot be read).
pub(crate) fn crx_size() -> (u32, u32) {
    unsafe {
        let w = GetSystemMetrics(0);
        let h = GetSystemMetrics(1);
        if w > 0 && h > 0 {
            (w as u32, h as u32)
        } else {
            (1920, 1080)
        }
    }
}

/// The striped gradient backdrop the preview glass bends.
pub(crate) fn crx_backdrop(w: u32, h: u32) -> Vec<u8> {
    let mut backdrop = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let band = ((x / 24 + y / 24) % 2) as u8;
            backdrop[i] = 40 + (y * 120 / h) as u8 + band * 24;
            backdrop[i + 1] = 60 + (x * 100 / w) as u8;
            backdrop[i + 2] = 120 + band * 40;
            backdrop[i + 3] = 255;
        }
    }
    backdrop
}

/// The glass config exactly as the shell reads it (`bilva.toml`).
pub(crate) fn crx_config() -> bilva::config::GlassParams {
    let mut glass_config = bilva::config::GlassParams::default();
    if let Ok(text) = std::fs::read_to_string("bilva.toml") {
        if let Ok(c) = bilva::config::parse(&text) {
            glass_config = c.glass;
        }
    }
    glass_config
}

/// The surfaces `-crx` can draw, in the order the batch renders them.
pub(crate) const CRX_SURFACES: [&str; 15] = [
    "menu", "dock", "widget", "status", "notify", "start", "settings", "switcher", "lock", "tray",
    "flyout", "files", "search", "overview", "all",
];

/// The glass config presets the batch renders: the loaded config, a dark
/// tint, a light tint and a sharp (small corner, low refraction) look.
fn crx_presets(base: &bilva::config::GlassParams) -> Vec<(String, bilva::config::GlassParams)> {
    let mut dark = base.clone();
    dark.tint = [0.35, 0.40, 0.52];
    dark.frosted_opacity = 0.55;
    dark.shadow_opacity = 0.45;
    let mut light = base.clone();
    light.tint = [0.99, 0.99, 1.0];
    light.frosted_opacity = 0.28;
    light.shadow_opacity = 0.18;
    let mut sharp = base.clone();
    sharp.corner_radius = 6.0;
    sharp.refraction_strength = 0.6;
    sharp.blur_radius = 4.0;
    vec![
        ("default".to_string(), base.clone()),
        ("dark".to_string(), dark),
        ("light".to_string(), light),
        ("sharp".to_string(), sharp),
    ]
}

/// The font the preview draws its text with.
pub(crate) fn crx_font() -> Option<Vec<u8>> {
    std::fs::read("bilva-wallpaper/assets/DejaVuSansMono.ttf")
        .or_else(|_| std::fs::read("../bilva-wallpaper/assets/DejaVuSansMono.ttf"))
        .ok()
}

/// The theme the shell reads: `themes/<shell.theme>.toml` when `[shell] theme`
/// names one, else a theme whose glass is the one bilva.toml gave (so every
/// role falls back to it).
fn load_theme(
    glass: &bilva::config::GlassParams,
    shell: &bilva::config::ShellConfig,
) -> bilva::config::Theme {
    let fallback = bilva::config::Theme {
        glass: glass.clone(),
        ..Default::default()
    };
    if shell.theme.is_empty() {
        return fallback;
    }
    let path = std::path::Path::new("themes").join(format!("{}.toml", shell.theme));
    match std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|text| bilva::config::parse_theme(&text).map_err(|e| e.to_string()))
    {
        Ok(theme) => {
            println!("[shell] theme: {} ({})", theme.name, path.display());
            theme
        }
        Err(e) => {
            println!("[shell] theme error: {e} — using bilva.toml");
            fallback
        }
    }
}

/// The text rows and the glass items for one `-crx` surface. The caller
/// uploads the labels with its own `TextAtlas` — one atlas for the whole
/// batch (a fresh `set_sdf` per surface would create a 28 MB texture each).
pub(crate) fn crx_items(
    glass: &mut GlassRenderer,
    surface: &str,
    glass_config: &bilva::config::GlassParams,
    w: u32,
    h: u32,
) -> Result<(Vec<String>, Vec<GlassParams>), String> {
    let glass_config = glass_config.clone();
    let window = [w as f32, h as f32];
    let centre = [w as f32 / 2.0, h as f32 / 2.0];
    let size = [600.0, 220.0];
    let all = surface == "all";
    let want = |n: &str| all || surface == n;

    // the text rows: the shell's real sources where they exist
    let (tw, th) = (512usize, 128usize);
    let clock = local_clock_text();
    let mut labels = vec![String::new(); TEXT_ROWS];
    labels[0] = menu_bar_text("Bilva", &[], &clock);
    labels[28] = local_date_text();
    labels[29] = "19C smoky haze".to_string();
    labels[39] = tray_status_label();
    labels[40] = wifi_status_label();
    labels[41] = battery_status_label();
    labels[42] = clock.clone();
    if want("start") || want("search") {
        for (i, (name, _)) in APPS.iter().take(6).enumerate() {
            labels[1 + i] = name.to_string();
        }
    }
    if want("settings") {
        for (i, row) in SETTINGS_ROWS.iter().enumerate() {
            labels[7 + i] = row.to_string();
        }
    }
    if want("switcher") {
        for i in 0..8 {
            labels[19 + i] = format!("window {}", i + 1);
        }
    }
    if want("tray") {
        for i in 0..8 {
            labels[30 + i] = format!("tray icon {}", i + 1);
        }
    }
    if want("notify") {
        labels[15] = "screenshot.jpg 1920x1080".to_string();
        labels[16] = "started, build N".to_string();
    }
    if want("lock") {
        labels[27] = clock.clone();
    }
    if want("files") {
        let cur_dir = std::env::current_dir().unwrap_or_default();
        let entries = dir_entries(&cur_dir);
        for (i, e) in entries.iter().take(10).enumerate() {
            labels[44 + i] = e.name.chars().take(28).collect();
        }
    }
    let surf = SurfaceGlass::from_theme(&bilva::config::Theme {
        glass: glass_config.clone(),
        ..Default::default()
    });
    let mut items: Vec<GlassParams> = Vec::new();

    // the menu bar pill, the widget card and the menu bar text (make_items)
    if want("menu") || want("widget") {
        let base = make_items(&glass_config, &surf, window, centre, size, true, [40, 90]);
        for (i, it) in base.into_iter().enumerate() {
            if want("menu") || i == 1 {
                items.push(it);
            }
        }
        if want("widget") {
            let (wx, wy) = bilva::widgets::snap(40, 90, 20, [w as i32, h as i32], [220, 140]);
            items.push(atlas_text_item(
                &glass_config,
                window,
                [wx as f32 + 84.0, wy as f32 + 34.0],
                [120.0, 30.0],
                28,
            ));
            items.push(atlas_text_item(
                &glass_config,
                window,
                [wx as f32 + 84.0, wy as f32 + 70.0],
                [120.0, 30.0],
                29,
            ));
        }
    }

    // the dock: six glass pills
    if want("menu") || want("dock") {
        let dock: Vec<bilva::dock::DockItem> = APPS
            .iter()
            .map(|(name, _)| bilva::dock::DockItem {
                name: name.to_string(),
                width: 64.0,
            })
            .collect();
        let laid = bilva::dock::layout(&dock, None, 120.0, 1.6, 8.0);
        for (slot, &(cx, scale)) in laid.iter().enumerate() {
            let sz = dock[slot].width * scale;
            let mut p = GlassParams::from_config(
                &surf.tile,
                window,
                [window[0] / 2.0 + cx, window[1] - 80.0],
                [sz, sz],
            );
            p.e[1] = sz * 0.28; // a rounded square, not a circle
            p.k[2] = 1.0; // the kit layer: the dock
            items.push(p);
        }
    }

    // the four status pills with their labels
    if want("menu") || want("status") {
        let status = vec![
            bilva::menubar::StatusItem {
                title: tray_status_label(),
                width: 64.0,
            },
            bilva::menubar::StatusItem {
                title: wifi_status_label(),
                width: 80.0,
            },
            bilva::menubar::StatusItem {
                title: battery_status_label(),
                width: 56.0,
            },
            bilva::menubar::StatusItem {
                title: clock.clone(),
                width: 84.0,
            },
        ];
        let bar_left = w as f32 - 340.0;
        let bar_w = 320.0;
        let shown = bilva::menubar::fit(&status, bar_w, 12.0);
        let xs = bilva::menubar::positions(&status, &shown, bar_w, 12.0);
        for (slot, &i) in shown.iter().enumerate() {
            let iw = status[i].width;
            let cx = bar_left + xs[slot] + iw / 2.0;
            let mut pill =
                GlassParams::from_config(&surf.pill, window, [cx, 34.0], [iw - 6.0, 24.0]);
            pill.i[0] = 1.0;
            pill.k[2] = 2.3; // the kit layer: a light menu pill
            items.push(pill);
            let th = (iw - 10.0) / 4.0; // the SDF row is 4:1: keep the aspect
            // the label is centred on the pill, not left at the box edge
            let tw = text_width(&status[i].title, iw - 10.0, LABEL_PX);
            items.push(atlas_text_item(
                &glass_config,
                window,
                [cx - tw / 2.0 + (iw - 10.0) / 2.0, 34.0],
                [iw - 10.0, th],
                39 + i,
            ));
        }
    }

    // the notification card with two sample notes
    if want("notify") {
        let mut panel = bilva::notifications::Panel::new(3);
        panel.push(bilva::notifications::Notification {
            app: "Bilva".into(),
            title: "started, build N".into(),
            lifetime: 6.0,
            age: 0.0,
        });
        panel.push(bilva::notifications::Notification {
            app: "Bilva".into(),
            title: "screenshot.jpg 1920x1080".into(),
            lifetime: 6.0,
            age: 0.0,
        });
        items.extend(notification_items(
            &panel,
            window[0],
            window[1],
            &glass_config,
            &surf,
        ));
    }

    // the start menu: a card with a row per app
    if want("start") {
        let start_h = 16 + 44 * APPS.len() as i32;
        let card_rect = [24, h as i32 - 40 - start_h, 420, start_h];
        let mut card = GlassParams::from_config(
            &surf.panel,
            window,
            [
                card_rect[0] as f32 + card_rect[2] as f32 / 2.0,
                card_rect[1] as f32 + card_rect[3] as f32 / 2.0,
            ],
            [card_rect[2] as f32, card_rect[3] as f32],
        );
        card.k[2] = 2.0; // the kit layer: a menu
        items.push(card);
        items.extend(card_rows(card_rect, APPS.len(), &surf.row, window));
        for i in 0..APPS.len().min(6) {
            let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
            items.push(atlas_text_item(
                &glass_config,
                window,
                [card_rect[0] as f32 + 24.0 + 60.0, cy],
                [120.0, 30.0],
                1 + i,
            ));
        }
    }

    // PC Settings: the eight glass numbers as rows
    if want("settings") {
        let card_rect = [w as i32 - 20 - 440, 120, 440, 16 + 44 * SETTINGS_ROWS.len() as i32];
        let mut card = GlassParams::from_config(
            &surf.panel,
            window,
            [
                card_rect[0] as f32 + card_rect[2] as f32 / 2.0,
                card_rect[1] as f32 + card_rect[3] as f32 / 2.0,
            ],
            [card_rect[2] as f32, card_rect[3] as f32],
        );
        card.k[2] = 2.0;
        items.push(card);
        items.extend(card_rows(
            card_rect,
            SETTINGS_ROWS.len(),
            &surf.row,
            window,
        ));
        for i in 0..SETTINGS_ROWS.len() {
            let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
            items.push(atlas_text_item(
                &glass_config,
                window,
                [card_rect[0] as f32 + 24.0 + 60.0, cy],
                [120.0, 30.0],
                7 + i,
            ));
        }
    }

    // the app switcher: eight rows with titles
    if want("switcher") {
        let n = 8usize;
        let card_w = 420i32;
        let card_h = 16 + 44 * n as i32;
        let card_rect = [
            (w as i32 - card_w) / 2,
            (h as i32 - card_h) / 2,
            card_w,
            card_h,
        ];
        let mut card = GlassParams::from_config(
            &surf.panel,
            window,
            [
                card_rect[0] as f32 + card_w as f32 / 2.0,
                card_rect[1] as f32 + card_h as f32 / 2.0,
            ],
            [card_w as f32, card_h as f32],
        );
        card.k[2] = 2.0; // the kit layer: a menu panel
        items.push(card);
        items.extend(card_rows(card_rect, n, &surf.row, window));
        for i in 0..n {
            let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
            items.push(atlas_text_item(
                &glass_config,
                window,
                [card_rect[0] as f32 + 24.0 + 44.0 + 10.0 + 60.0, cy],
                [120.0, 30.0],
                19 + i,
            ));
        }
    }

    // the lock screen: a full-screen card with the clock
    if want("lock") {
        let mut card = GlassParams::from_config(&surf.panel, window, centre, [window[0], window[1]]);
        card.e[1] = 0.0; // square: it covers the screen
        card.k[2] = 3.0; // the kit layer: a dark window (nearly solid)
        items.push(card);
        items.push(atlas_text_item(
            &glass_config,
            window,
            [window[0] / 2.0, window[1] / 2.0],
            [320.0, 80.0],
            27,
        ));
    }

    // the tray card: eight rows with names
    if want("tray") {
        let n = 8usize;
        let card_w = 300i32;
        let card_h = 16 + 44 * n as i32;
        let card_rect = [w as i32 - card_w - 20, 70, card_w, card_h];
        let mut card = GlassParams::from_config(
            &surf.panel,
            window,
            [
                card_rect[0] as f32 + card_w as f32 / 2.0,
                card_rect[1] as f32 + card_h as f32 / 2.0,
            ],
            [card_w as f32, card_h as f32],
        );
        card.k[2] = 2.0;
        items.push(card);
        items.extend(card_rows(card_rect, n, &surf.row, window));
        for i in 0..n {
            let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
            items.push(atlas_text_item(
                &glass_config,
                window,
                [card_rect[0] as f32 + 24.0 + 24.0 + 10.0 + 60.0, cy],
                [120.0, 30.0],
                30 + i,
            ));
        }
    }

    // the volume / brightness flyout: the card and the two level bars
    if want("flyout") {
        let tray = [w as i32 - 60, h as i32 - 40, 24, 24];
        let r = bilva::flyouts::place_above(tray, [320, 90], [w as i32, h as i32], 8);
        let cx = r[0] as f32 + r[2] as f32 / 2.0;
        let cy = r[1] as f32 + r[3] as f32 / 2.0;
        let mut card = GlassParams::from_config(
            &surf.flyout,
            window,
            [cx, cy],
            [r[2] as f32, r[3] as f32],
        );
        card.k[2] = 2.0; // the kit layer: a menu panel
        items.push(card);
        let volume = master_volume().unwrap_or(50) as f32 / 100.0;
        let bar_w = ((r[2] as f32 - 48.0) * volume).max(14.0);
        let mut level = GlassParams::from_config(
            &glass_config,
            window,
            [r[0] as f32 + 24.0 + bar_w / 2.0, cy + 12.0],
            [bar_w, 14.0],
        );
        level.i[0] = 1.0;
        items.push(level);
        let bright = monitor_brightness().unwrap_or(50) as f32 / 100.0;
        let bw = ((r[2] as f32 - 48.0) * bright).max(14.0);
        let mut blevel = GlassParams::from_config(
            &glass_config,
            window,
            [r[0] as f32 + 24.0 + bw / 2.0, cy - 12.0],
            [bw, 14.0],
        );
        blevel.i[0] = 1.0;
        items.push(blevel);
    }

    // the file panel: the real listing of the working directory
    if want("files") {
        let cur_dir = std::env::current_dir().unwrap_or_default();
        let entries = dir_entries(&cur_dir);
        let n = entries.len().min(10);
        let card_rect = [w as i32 - 20 - 420, 120, 420, 40 + 44 * n as i32];
        let mut card = GlassParams::from_config(
            &surf.panel,
            window,
            [
                card_rect[0] as f32 + card_rect[2] as f32 / 2.0,
                card_rect[1] as f32 + card_rect[3] as f32 / 2.0,
            ],
            [card_rect[2] as f32, card_rect[3] as f32],
        );
        card.k[2] = 2.0; // the kit layer: a menu panel
        items.push(card);
        items.extend(card_rows(card_rect, n, &surf.row, window));
        for i in 0..n {
            let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
            items.push(atlas_text_item(
                &glass_config,
                window,
                [card_rect[0] as f32 + 24.0 + 60.0, cy],
                [120.0, 30.0],
                44 + i,
            ));
        }
    }

    // the search panel: the field, the results card and the rows
    if want("search") {
        let mut card = GlassParams::from_config(
            &surf.panel,
            window,
            [w as f32 / 2.0, h as f32 * 0.28],
            [720.0, 76.0],
        );
        card.e[1] = 30.0;
        card.k[2] = 2.0;
        items.push(card);
        let mut field = GlassParams::from_config(
            &glass_config,
            window,
            [w as f32 / 2.0, h as f32 * 0.28],
            [660.0, 52.0],
        );
        field.i[0] = 1.0;
        items.push(field);
        let names: Vec<&str> = APPS.iter().map(|(n, _)| *n).collect();
        let ranked = bilva::search::rank("", &names);
        let card_rect = [
            (w as i32 / 2 - 360),
            (h as f32 * 0.28) as i32 + 48,
            720,
            20 + 44 * ranked.len() as i32,
        ];
        let mut results_card = GlassParams::from_config(
            &surf.panel,
            window,
            [
                card_rect[0] as f32 + card_rect[2] as f32 / 2.0,
                card_rect[1] as f32 + card_rect[3] as f32 / 2.0,
            ],
            [card_rect[2] as f32, card_rect[3] as f32],
        );
        results_card.e[1] = 20.0;
        results_card.k[2] = 2.0;
        items.push(results_card);
        items.extend(card_rows(card_rect, ranked.len(), &surf.row, window));
        for (i, name) in ranked.iter().enumerate() {
            if let Some(app) = APPS.iter().position(|(n, _)| n == name) {
                let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
                items.push(atlas_text_item(
                    &glass_config,
                    window,
                    [card_rect[0] as f32 + 24.0 + 60.0, cy],
                    [120.0, 30.0],
                    1 + app,
                ));
            }
        }
    }

    // the overview: the tile grid
    if want("overview") {
        let tiles = 8usize;
        let cols = 4usize;
        let tw_px = 300i32;
        let th_px = 180i32;
        let gap = 16i32;
        let rows = tiles.div_ceil(cols);
        let grid_w = cols as i32 * tw_px + (cols as i32 - 1) * gap;
        let grid_h = rows as i32 * th_px + (rows as i32 - 1) * gap;
        let x0 = (w as i32 - grid_w) / 2;
        let y0 = (h as i32 - grid_h) / 2;
        for i in 0..tiles {
            let cx = x0 + (i % cols) as i32 * (tw_px + gap) + tw_px / 2;
            let cy = y0 + (i / cols) as i32 * (th_px + gap) + th_px / 2;
            let tile = GlassParams::from_config(
                &glass_config,
                window,
                [cx as f32, cy as f32],
                [tw_px as f32, th_px as f32],
            );
            items.push(tile);
        }
    }

    if items.is_empty() {
        return Err(format!(
            "unknown surface `{surface}` (menu, dock, widget, status, notify, start, settings, switcher, lock, tray, flyout, files, search, overview, all)"
        ));
    }
    Ok((labels, items))
}

/// `-crx [path] [surface]`: render the shell's glass with the current config
/// into a JPEG and exit — no window, no shell, no wallpaper.
///
/// `surface` picks what to draw: `menu` (the default: menu bar pill + text,
/// widget, dock pills, status pills), `dock`, `widget`, `status`, `notify`,
/// `start`, `settings`, `switcher`, `lock`, `tray`, `flyout`, `files`,
/// `search`, `overview`, or `all` (every surface at once). The text labels
/// are the shell's real sources where they exist (clock, date, app names,
/// settings rows) and sample text where a surface shows live data.
pub(crate) fn crx_preview(path: &str, surface: &str) -> Result<String, String> {
    let glass_config = crx_config();
    let (w, h) = crx_size();
    let mut glass = GlassRenderer::new(w, h)?;
    glass.set_backdrop(&crx_backdrop(w, h));
    let font = crx_font();
    let mut atlas = TextAtlas::new(512, 128);
    let (labels, items) = crx_items(&mut glass, surface, &glass_config, w, h)?;
    if let Some(bytes) = &font {
        atlas.update(&mut glass, bytes, &labels);
    }
    let rgba = glass.render_items(&items);
    if rgba.len() != (w * h * 4) as usize {
        return Err(format!("render gave {} bytes", rgba.len()));
    }
    let jpg = bilva::jpeg::encode_rgba(&rgba, w as usize, h as usize, 88);
    std::fs::write(path, jpg).map_err(|e| e.to_string())?;
    Ok(format!(
        "{path} ({w}x{h}, {surface}, {} items)",
        items.len()
    ))
}

/// `-crx batch|images [dir]`: every surface in every config preset, written
/// to `<dir>/<preset>/<surface>.jpg` (default `images/`) — the whole matrix
/// of what the glass can look like with the current `bilva.toml`.
pub(crate) fn crx_batch(dir: &str) -> Result<String, String> {
    let base = crx_config();
    let (w, h) = crx_size();
    let mut glass = GlassRenderer::new(w, h)?;
    glass.set_backdrop(&crx_backdrop(w, h));
    let presets = crx_presets(&base);
    let font = crx_font();
    let mut atlas = TextAtlas::new(512, 128);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut count = 0usize;
    for (name, cfg) in &presets {
        let sub = format!("{dir}/{name}");
        std::fs::create_dir_all(&sub).map_err(|e| e.to_string())?;
        for surface in CRX_SURFACES {
            let (labels, items) = crx_items(&mut glass, surface, cfg, w, h)?;
            if let Some(bytes) = &font {
                atlas.update(&mut glass, bytes, &labels);
            }
            let rgba = glass.render_items(&items);
            if rgba.len() != (w * h * 4) as usize {
                return Err(format!("{surface}: render gave {} bytes", rgba.len()));
            }
            let jpg = bilva::jpeg::encode_rgba(&rgba, w as usize, h as usize, 88);
            let file = format!("{sub}/{surface}.jpg");
            std::fs::write(&file, jpg).map_err(|e| e.to_string())?;
            count += 1;
            println!("[shell] -crx: wrote {file}");
        }
    }
    Ok(format!("{count} image(s) in {dir}"))
}

pub(crate) fn shell_main() {
    println!("[bilva] build {}", build_version());
    if bilva::trace::enabled() {
        println!("[shell] milestone tracing on (BILVA_TRACE=1) — clear it for a quiet log");
    }
    // Ctrl+C leaves through the loop's cleanup (app bar removed, placements
    // saved) instead of killing the process mid-frame
    unsafe { SetConsoleCtrlHandler(Some(on_console_ctrl), 1) };
    // a crash prints its code, address, module and the last milestone
    unsafe { SetUnhandledExceptionFilter(Some(on_unhandled_exception)) };
    if std::env::args().any(|a| a == "--prefer-integrated") {
        prefer_integrated();
        return;
    }

    // per-monitor DPI awareness v2: without it GetSystemMetrics reports the
    // virtualised size (1920x1080 at 125% came back as 1536x864)
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4isize);
        let _ = SetThreadDpiAwarenessContext(-4isize);
    }

    // one shell at a time: a named mutex (BubuOS does the same with
    // BubuOSRunning); a second start exits with a message
    unsafe {
        let name = wide("BilvaShellRunning");
        let _mutex = CreateMutexW(null_mut(), 0, name.as_ptr());
        if GetLastError() == 183 {
            // ERROR_ALREADY_EXISTS
            eprintln!("[shell] another bilva-shell is already running — exiting");
            return;
        }
    }
    let width = unsafe { GetSystemMetrics(0) }.max(1) as u32;
    let height = unsafe { GetSystemMetrics(1) }.max(1) as u32;

    // the click-through overlay: GlassOverlay's bits plus always-on-top
    let ex = ex_style(WindowRole::GlassOverlay) | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    let class = wide("BilvaShell");
    let title = wide("Bilva Shell");
    let hwnd = unsafe {
        let wc = WndClassW {
            style: 0,
            wnd_proc: wndproc,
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
        // hidden for now: the backdrop is captured before the glass is shown
        let hwnd = CreateWindowExW(
            ex,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            width as i32,
            height as i32,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if hwnd.is_null() {
            eprintln!("[shell] CreateWindowExW failed");
            std::process::exit(1);
        }
        hwnd
    };
    // The overlay is NOT excluded from capture: an excluded window comes back
    // black in Desktop Duplication (measured). Instead the refresh skips the
    // dirty rects under the glass items.
    println!("[shell] overlay window {hwnd:p}, {width}x{height}");

    // the wgpu surface: DX12 + DirectComposition (Spike B)
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::DX12;
    desc.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    let instance = wgpu::Instance::new(desc);

    let handle = wgpu::rwh::Win32WindowHandle::new(NonZeroIsize::new(hwnd as isize).unwrap());
    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(wgpu::rwh::RawDisplayHandle::Windows(
                wgpu::rwh::WindowsDisplayHandle::new(),
            )),
            raw_window_handle: wgpu::rwh::RawWindowHandle::Win32(handle),
        })
    }
    .expect("create_surface_unsafe");

    // the same adapter the wallpaper host asks for (HighPerformance), so the
    // two layers sit on one GPU; BILVA_LOW_POWER=1 takes the integrated one
    // instead (battery)
    let low_power = std::env::var("BILVA_LOW_POWER")
        .map(|v| v.trim() != "0" && !v.trim().is_empty())
        .unwrap_or(false);
    let power_preference = if low_power {
        wgpu::PowerPreference::LowPower
    } else {
        wgpu::PowerPreference::HighPerformance
    };
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .expect("no adapter for the surface");
    let adapter_info = adapter.get_info();
    println!(
        "[shell] adapter {} ({power_preference:?})",
        adapter_info.name
    );

    // integrated GPUs get the lighter shader path: 8 blur taps instead of 20
    // (PROBLEMS.md §11, bilva::quality)
    let quality = bilva::quality::quality_for(match adapter_info.device_type {
        wgpu::DeviceType::IntegratedGpu => bilva::quality::AdapterKind::Integrated,
        _ => bilva::quality::AdapterKind::Discrete,
    });
    let performance_mode = quality == bilva::quality::Quality::Performance;
    println!(
        "[shell] quality {:?}: {} blur taps, {} fps cap",
        quality,
        bilva::quality::blur_taps(quality),
        bilva::quality::frame_cap(quality)
    );

    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("request_device");

    let caps = surface.get_capabilities(&adapter);
    let mut config = surface
        .get_default_config(&adapter, width, height)
        .expect("no default surface config");
    // a non-sRGB format keeps the shader's numbers as written
    if caps.formats.contains(&wgpu::TextureFormat::Bgra8Unorm) {
        config.format = wgpu::TextureFormat::Bgra8Unorm;
    }
    config.present_mode = wgpu::PresentMode::Fifo;
    if caps
        .alpha_modes
        .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
    {
        config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
    }
    surface.configure(&device, &config);
    println!(
        "[shell] surface {}x{} {:?} alpha {:?}",
        config.width, config.height, config.format, config.alpha_mode
    );

    let mut glass =
        GlassRenderer::from_device(device.clone(), queue.clone(), width, height, config.format)
            .expect("glass renderer");

    // one overlay per monitor: the primary keeps the window created above;
    // every other monitor gets its own click-through window, surface and
    // glass renderer on the same device (one monitor: this list is empty)
    let mut extra: Vec<(
        Rect,
        Hwnd,
        wgpu::Surface<'static>,
        wgpu::SurfaceConfiguration,
        GlassRenderer,
    )> = Vec::new();
    {
        let mons = monitor_rects();
        for m in mons.iter().skip(1) {
            let (mw, mh) = ((m.right - m.left).max(1), (m.bottom - m.top).max(1));
            let h2 = unsafe {
                CreateWindowExW(
                    ex,
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_POPUP,
                    m.left,
                    m.top,
                    mw,
                    mh,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if h2.is_null() {
                continue;
            }
            let handle2 = wgpu::rwh::Win32WindowHandle::new(NonZeroIsize::new(h2 as isize).unwrap());
            let surf2 = match unsafe {
                instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: Some(wgpu::rwh::RawDisplayHandle::Windows(
                        wgpu::rwh::WindowsDisplayHandle::new(),
                    )),
                    raw_window_handle: wgpu::rwh::RawWindowHandle::Win32(handle2),
                })
            } {
                Ok(s) => s,
                Err(e) => {
                    println!("[shell] monitor overlay surface failed: {e}");
                    continue;
                }
            };
            let mut cfg2 = config.clone();
            cfg2.width = mw as u32;
            cfg2.height = mh as u32;
            surf2.configure(&device, &cfg2);
            match GlassRenderer::from_device(
                device.clone(),
                queue.clone(),
                mw as u32,
                mh as u32,
                cfg2.format,
            ) {
                Ok(r2) => {
                    println!(
                        "[shell] overlay for monitor at ({},{}) {mw}x{mh}",
                        m.left, m.top
                    );
                    extra.push((*m, h2, surf2, cfg2, r2));
                }
                Err(e) => println!("[shell] monitor overlay renderer failed: {e}"),
            }
        }
    }

    // one config file for the glass numbers (TODO Phase 3): bilva.toml next
    // to where the shell is started, or defaults
    let window = [width as f32, height as f32];
    let centre = [width as f32 / 2.0, height as f32 / 2.0];
    let size = [600.0, 220.0];
    // design tokens: radius, size, spacing, motion (FINDINGS/impossible-os.md)
    let tokens_path = std::path::Path::new("tokens.json");
    let tokens = std::fs::read_to_string(tokens_path)
        .map(|t| bilva::tokens::Tokens::from_json(&t))
        .unwrap_or_default();
    println!(
        "[shell] tokens from {} (normal motion {} ms)",
        if tokens_path.exists() {
            "tokens.json"
        } else {
            "defaults"
        },
        tokens.motion.normal_ms
    );
    let config_path = std::path::Path::new("bilva.toml");
    // the [shell] section: icon sizes, the taskbar, the soak timer
    let mut shell_config = bilva::config::ShellConfig::default();
    let mut glass_config = if config_path.exists() {
        match std::fs::read_to_string(config_path)
            .map_err(|e| e.to_string())
            .and_then(|text| bilva::config::parse(&text).map_err(|e| e.to_string()))
        {
            Ok(config) => {
                println!(
                    "[shell] config: {} ({} widgets)",
                    config_path.display(),
                    config.widgets.len()
                );
                shell_config = config.shell.clone();
                config.glass
            }
            Err(e) => {
                println!("[shell] config error: {e} — using the defaults");
                Default::default()
            }
        }
    } else {
        Default::default()
    };
    // a separate shell.toml (the same keys as the [shell] section, no header
    // needed) overrides the shell settings from bilva.toml
    let shell_path = std::path::Path::new("shell.toml");
    if shell_path.exists() {
        match std::fs::read_to_string(shell_path)
            .map_err(|e| e.to_string())
            .and_then(|text| {
                let prefixed = format!("[shell]\n{text}");
                bilva::config::parse(&prefixed).map_err(|e| e.to_string())
            }) {
            Ok(c) => {
                shell_config = c.shell;
                println!("[shell] shell.toml loaded");
            }
            Err(e) => println!("[shell] shell.toml error: {e} — using bilva.toml / defaults"),
        }
    }
    // the theme: [glass] replaces bilva.toml's glass and [glass.<role>] the
    // glass of that role's surfaces (panel, row, pill, tile, menubar, flyout)
    let theme = load_theme(&glass_config, &shell_config);
    glass_config = theme.glass.clone();
    let mut surf = SurfaceGlass::from_theme(&theme);

    // the widget position survives restarts (bilva::widgets)
    let widget_path = std::path::Path::new("widgets.toml");
    let mut widgets_now = std::fs::read_to_string(widget_path)
        .map(|text| bilva::widgets::from_toml(&text))
        .unwrap_or_default();
    if widgets_now.is_empty() {
        widgets_now.push(bilva::widgets::Widget {
            kind: "clock".into(),
            x: 40,
            y: 90,
        });
    }
    // the menu bar is 56 px: a widget saved under it (an older widgets.toml)
    // is moved down so it does not sit behind the menu bar text
    if widgets_now[0].y < 70 {
        widgets_now[0].y = 90;
    }
    let widget_pos = [widgets_now[0].x, widgets_now[0].y];
    println!(
        "[shell] widget at ({},{}) from {}",
        widget_pos[0],
        widget_pos[1],
        if widget_path.exists() {
            "widgets.toml"
        } else {
            "defaults"
        }
    );

    let mut items = make_items(&glass_config, &surf, window, centre, size, false, widget_pos);
    let mut has_text = false;

    // the notification panel: real events only — the start note carries the
    // build stamp, and the loop pushes one when the power source changes or a
    // screenshot lands
    let mut notifications = bilva::notifications::Panel::new(4);
    notifications.push(bilva::notifications::Notification {
        app: "Bilva".into(),
        title: format!("started, build {}", build_version()),
        lifetime: 30.0,
        age: 0.0,
    });

    // the dock: six glass pills along the bottom
    let dock_apps = APPS;
    let mut dock_exe: Vec<&str> = dock_apps.iter().map(|(_, exe)| *exe).collect();
    let mut dock: Vec<bilva::dock::DockItem> = dock_apps
        .iter()
        .map(|(name, _)| bilva::dock::DockItem {
            name: name.to_string(),
            width: 64.0,
        })
        .collect();

    // the dock order survives restarts (dock.txt, one app index per line)
    let dock_order_path = std::path::Path::new("dock.txt");
    {
        let saved: Vec<usize> = std::fs::read_to_string(dock_order_path)
            .map(|t| {
                t.split_whitespace()
                    .filter_map(|w| w.parse::<usize>().ok())
                    .collect()
            })
            .unwrap_or_default();
        // a valid saved order is a permutation of 0..APPS.len()
        let valid = saved.len() == APPS.len() && {
            let mut u = saved.clone();
            u.sort_unstable();
            u.dedup();
            u.len() == APPS.len() && u.iter().all(|&i| i < APPS.len())
        };
        let order: Vec<usize> = if valid {
            saved
        } else {
            (0..APPS.len()).collect()
        };
        if let Ok(mut o) = SHELL.dock_order.lock() {
            *o = order;
        }
    }
    println!(
        "[shell] dock order from {}",
        if dock_order_path.exists() {
            "dock.txt"
        } else {
            "defaults"
        }
    );

    // one element window per dock icon: a click launches the app
    let dock_elements: Vec<Hwnd> = {
        let resting = bilva::dock::layout(&dock, None, 120.0, 1.6, 8.0);
        let mut v = Vec::new();
        if let Ok(mut list) = SHELL.dock_hwnds.lock() {
            list.clear();
        }
        for (i, &(cx, _)) in resting.iter().enumerate() {
            let size = dock[i].width as i32;
            let x = (width as f32 / 2.0 + cx) as i32 - size / 2;
            let y = height as i32 - 80 - size / 2;
            let h = create_element_with("BilvaDock", "Bilva Dock", dock_wndproc, x, y, size, size);
            if !h.is_null() {
                if let Ok(mut list) = SHELL.dock_hwnds.lock() {
                    list.push(h as isize);
                }
            }
            v.push(h);
        }
        println!(
            "[shell] dock: {} element windows",
            v.iter().filter(|h| !h.is_null()).count()
        );
        v
    };

    // a text item: the clock, drawn from an SDF built from the font
    let font_bytes = std::fs::read("bilva-wallpaper/assets/DejaVuSansMono.ttf")
        .or_else(|_| std::fs::read("../bilva-wallpaper/assets/DejaVuSansMono.ttf"))
        .ok();
    // register the font privately with the process too (AddFontMemResourceEx,
    // like BubuOS): text drawn through DirectWrite or GDI sees the same face
    if let Some(bytes) = &font_bytes {
        unsafe {
            let mut count: u32 = 0;
            let ok = AddFontMemResourceEx(
                bytes.as_ptr() as *const c_void,
                bytes.len() as u32,
                null_mut(),
                &mut count,
            );
            if !ok.is_null() {
                println!("[shell] font registered privately ({count} face)");
            }
        }
    }

    let (tw, th) = (512usize, 128usize);
    let mut clock_text = local_clock_text();
    let mut menu_text = String::new();
    let mut atlas_labels: Vec<String> = vec![String::new(); TEXT_ROWS];
    let mut atlas = TextAtlas::new(tw, th);
    match &font_bytes {
        Some(bytes) => {
            menu_text = menu_bar_text(&foreground_title(), &foreground_menus(), &clock_text);
            atlas_labels[0] = menu_text.clone();
            if atlas.update(&mut glass, bytes, &atlas_labels) > 0 {
                has_text = true;
                items = make_items(&glass_config, &surf, window, centre, size, has_text, widget_pos);
                println!(
                    "[shell] text atlas built ({tw}x{}) for {menu_text}",
                    th * TEXT_ROWS
                );
            }
        }
        None => println!("[shell] no font found — no text item"),
    }

    // shader hot reload (TODO Phase 3, PROBLEMS.md §13): poll a WGSL file
    let shader_path = match std::env::var("BILVA_SHADER") {
        Ok(p) => std::path::PathBuf::from(p),
        Err(_) => ["src/shaders/glass.wgsl", "../src/shaders/glass.wgsl"]
            .iter()
            .map(std::path::PathBuf::from)
            .find(|p| p.exists())
            .unwrap_or_else(|| std::path::PathBuf::from("src/shaders/glass.wgsl")),
    };
    let mut shader_mtime = std::fs::metadata(&shader_path)
        .and_then(|m| m.modified())
        .ok();
    if shader_mtime.is_some() {
        println!("[shell] watching {} for hot reload", shader_path.display());
    }
    let mut next_poll = std::time::Instant::now() + Duration::from_millis(500);
    let mut config_mtime = std::fs::metadata(config_path)
        .and_then(|m| m.modified())
        .ok();

    // Optional live backdrop: every `BILVA_REFRESH_MS` milliseconds the overlay
    // is hidden for a moment, the desktop is captured again, and the overlay
    // is shown. Hiding is needed because an excluded window blacks out its
    // area in the capture. Off by default (0): the backdrop stays the frame
    // taken at start-up.
    let refresh_ms: u64 = match std::env::var("BILVA_REFRESH_MS") {
        Ok(v) => match v.trim().parse::<u64>() {
            Ok(ms) => ms,
            Err(_) => {
                println!("[shell] BILVA_REFRESH_MS=\"{v}\" is not a number — refresh off");
                0
            }
        },
        Err(_) => 0,
    };
    let mut next_refresh = std::time::Instant::now() + Duration::from_millis(refresh_ms.max(1));
    if refresh_ms > 0 {
        println!("[shell] backdrop refresh every {refresh_ms} ms");
    } else {
        println!("[shell] backdrop refresh off (set BILVA_REFRESH_MS, e.g. 1000)");
    }

    // the backdrop: the desktop behind the glass, via Desktop Duplication
    let mut capture = match Capture::new() {
        Ok(c) => Some(c),
        Err(e) => {
            println!("[shell] no Desktop Duplication ({e}) — drawing without a backdrop");
            None
        }
    };
    let mut backdrop: Vec<u8> = Vec::new();
    if let Some(c) = &mut capture {
        println!("[shell] Desktop Duplication open");
        match capture_backdrop(c, &mut backdrop) {
            Some((w, h, mean)) => {
                if (w, h) == (width, height) {
                    glass.set_backdrop(&backdrop);
                    println!("[shell] backdrop captured ({w}x{h}), mean {mean:.1} of 255");
                } else {
                    println!("[shell] capture is {w}x{h}, the layer is {width}x{height} — skipped");
                }
            }
            None => println!("[shell] the capture stayed black — drawing without a backdrop"),
        }
    }

    // The capture must be taken while the overlay is hidden: an excluded
    // window (WDA_EXCLUDEFROMCAPTURE) covers its area with BLACK in the
    // capture, so a visible full-screen overlay gives a black backdrop.
    unsafe {
        ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        // the other monitors' overlays: shown and excluded like the primary
        for (_, h2, _, _, _) in extra.iter() {
            SetWindowDisplayAffinity(*h2, WDA_EXCLUDEFROMCAPTURE);
            ShowWindowAsync(*h2, SW_SHOWNOACTIVATE);
            SetWindowPos(
                *h2,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    // the screenshot hotkey: Ctrl+Alt+S is often taken by another program,
    // so try a few combinations and use the first one that registers
    for (id, vk, name) in [
        (HOTKEY_TAB_NEW, VK_T, "Ctrl+Alt+T (new file tab)"),
        (HOTKEY_TAB_NEXT, VK_Y, "Ctrl+Alt+Y (next file tab)"),
        (HOTKEY_SORT, VK_K, "Ctrl+Alt+K (file sort column)"),
        (HOTKEY_SETTINGS, VK_P, "Ctrl+Alt+P (PC Settings)"),
        (HOTKEY_SWITCH, VK_G, "Ctrl+Alt+G (app switcher)"),
        (HOTKEY_LOCK, VK_L, "Ctrl+Alt+L (lock screen)"),
        (HOTKEY_LOUPE, VK_Z, "Ctrl+Alt+Z (magnifier)"),
        (HOTKEY_TRAY, VK_N, "Ctrl+Alt+N (tray card)"),
    ] {
        let ok = unsafe { RegisterHotKey(hwnd, id, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, vk) };
        println!(
            "[shell] hotkey {name}: {}",
            if ok != 0 {
                "registered"
            } else {
                "not available"
            }
        );
    }
    let shot_area = unsafe {
        RegisterHotKey(
            hwnd,
            HOTKEY_SHOT_AREA,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_A,
        )
    };
    println!(
        "[shell] area screenshot hotkey Ctrl+Alt+A: {}",
        if shot_area != 0 {
            "registered"
        } else {
            "not available"
        }
    );
    let dir_up = unsafe {
        RegisterHotKey(
            hwnd,
            HOTKEY_DIR_UP,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_B,
        )
    };
    println!(
        "[shell] file panel up hotkey Ctrl+Alt+B: {}",
        if dir_up != 0 {
            "registered"
        } else {
            "not available"
        }
    );
    let win_shot = unsafe {
        RegisterHotKey(
            hwnd,
            HOTKEY_SHOT_WINDOW,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_W,
        )
    };
    println!(
        "[shell] window screenshot hotkey Ctrl+Alt+W: {}",
        if win_shot != 0 {
            "registered"
        } else {
            "not available"
        }
    );
    // Ctrl+Alt+S is taken on many machines (snipping tools, GPU overlays), so
    // Ctrl+Alt+Shift+S is tried first; the rest are fallbacks
    let shot_candidates = [
        (MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_S, "Ctrl+Alt+Shift+S"),
        (MOD_CONTROL | MOD_ALT, VK_S, "Ctrl+Alt+S"),
        (MOD_CONTROL | MOD_ALT, VK_SNAPSHOT, "Ctrl+Alt+PrintScreen"),
        (MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_P, "Ctrl+Alt+Shift+P"),
    ];
    let mut shot_name = None;
    for (mods, vk, name) in shot_candidates {
        if unsafe { RegisterHotKey(hwnd, HOTKEY_SHOT, mods | MOD_NOREPEAT, vk) } != 0 {
            shot_name = Some(name);
            break;
        }
    }
    match shot_name {
        Some(name) => println!("[shell] screenshot hotkey {name}: registered"),
        None => println!("[shell] screenshot hotkey: none available"),
    }

    // Alt+Space opens the quick search panel
    let tile_keys = [
        (HOTKEY_TILE_LEFT, VK_LEFT, "Ctrl+Alt+Left"),
        (HOTKEY_TILE_RIGHT, VK_RIGHT, "Ctrl+Alt+Right"),
        (HOTKEY_TILE_UP, VK_UP, "Ctrl+Alt+Up"),
        (HOTKEY_TILE_DOWN, VK_DOWN, "Ctrl+Alt+Down"),
    ];
    let mut tiled = 0;
    for (id, vk, name) in tile_keys {
        if unsafe { RegisterHotKey(hwnd, id, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, vk) } != 0 {
            tiled += 1;
        } else {
            println!("[shell] tiling hotkey {name}: not available");
        }
    }
    println!("[shell] tiling hotkeys: {tiled} of 4 registered");
    let more_keys = [
        (
            HOTKEY_FLYOUT,
            MOD_CONTROL | MOD_ALT,
            VK_V,
            "Ctrl+Alt+V (volume flyout)",
        ),
        (
            HOTKEY_START,
            MOD_CONTROL | MOD_ALT,
            VK_M,
            "Ctrl+Alt+M (start menu)",
        ),
        (
            HOTKEY_FILES,
            MOD_CONTROL | MOD_ALT,
            VK_F,
            "Ctrl+Alt+F (file panel)",
        ),
    ];
    for (id, mods, vk, name) in more_keys {
        let ok = unsafe { RegisterHotKey(hwnd, id, mods | MOD_NOREPEAT, vk) };
        println!(
            "[shell] hotkey {name}: {}",
            if ok != 0 {
                "registered"
            } else {
                "not available"
            }
        );
    }
    // the escape hatch: the wallpaper host owns Ctrl+Alt+Shift+Q when it runs,
    // so the shell falls back to Ctrl+Alt+Shift+X
    let mut quit_name = None;
    for (vk, name) in [(VK_Q, "Ctrl+Alt+Shift+Q"), (VK_X, "Ctrl+Alt+Shift+X")] {
        let ok = unsafe {
            RegisterHotKey(
                hwnd,
                HOTKEY_QUIT,
                MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
                vk,
            )
        };
        if ok != 0 {
            quit_name = Some(name);
            break;
        }
    }
    match quit_name {
        Some(name) => println!("[shell] hotkey {name} (escape hatch): registered"),
        None => println!("[shell] hotkey escape hatch: none available"),
    }
    let overview_key = unsafe {
        RegisterHotKey(
            hwnd,
            HOTKEY_OVERVIEW,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_O,
        )
    };
    println!(
        "[shell] overview hotkey Ctrl+Alt+O: {}",
        if overview_key != 0 {
            "registered"
        } else {
            "not available"
        }
    );
    let hotkey = unsafe { RegisterHotKey(hwnd, HOTKEY_SEARCH, MOD_ALT | MOD_NOREPEAT, VK_SPACE) };
    println!(
        "[shell] quick search hotkey Alt+Space: {}",
        if hotkey != 0 {
            "registered"
        } else {
            "not available"
        }
    );

    // the input layer: one GlassElement window over the menu bar pill takes
    // the clicks (a click opens quick search); the overlay stays click-through.
    // It used to sit at the old demo pill (560,730 160x60) — an invisible hit
    // target where nothing is drawn any more
    let pill_x = width as i32 - 340;
    let pill_y = 12;
    let element = create_element(pill_x, pill_y, 320, 44);
    if !element.is_null() {
        println!("[shell] element window {element:p} over the menu bar pill ({pill_x},{pill_y} 320x44)");
    }

    // the notification card is clickable too: clicking it dismisses a note
    let notify_h = 24 + 64 * notifications.items.len() as i32;
    let notify_el = create_element_with(
        "BilvaNotify",
        "Bilva Notify",
        notify_wndproc,
        width as i32 - 180 - 170,
        64,
        340,
        notify_h,
    );
    if !notify_el.is_null() {
        println!("[shell] notification element {notify_el:p} ({notify_h}px tall)");
    }

    // the dock's right-click menu rows: two hidden element windows, shown
    // when the menu opens
    {
        let mut rows: Vec<Hwnd> = Vec::new();
        for _ in 0..DOCK_MENU_ROWS.len() {
            let h = create_element_with(
                "BilvaDockMenu",
                "Bilva Dock Menu",
                dock_menu_wndproc,
                0,
                0,
                200,
                40,
            );
            if !h.is_null() {
                unsafe { ShowWindow(h, SW_HIDE) };
                rows.push(h);
            }
        }
        if let Ok(mut list) = SHELL.dock_menu_hwnds.lock() {
            *list = rows.iter().map(|h| *h as isize).collect();
        }
        println!("[shell] dock menu: {} row window(s)", rows.len());
    }

    // the PC Settings rows: eight hidden element windows, shown when it opens
    {
        let mut rows: Vec<Hwnd> = Vec::new();
        for _ in 0..SETTINGS_ROWS.len() {
            let h = create_element_with(
                "BilvaSettingsRow",
                "Bilva Settings Row",
                settings_row_wndproc,
                0,
                0,
                300,
                36,
            );
            if !h.is_null() {
                unsafe { ShowWindow(h, SW_HIDE) };
                rows.push(h);
            }
        }
        if let Ok(mut list) = SHELL.settings_hwnds.lock() {
            *list = rows.iter().map(|h| *h as isize).collect();
        }
        println!("[shell] settings: {} row window(s)", rows.len());
    }

    // the app switcher rows: eight hidden element windows
    {
        let mut rows: Vec<Hwnd> = Vec::new();
        for _ in 0..8 {
            let h = create_element_with(
                "BilvaSwitchRow",
                "Bilva Switch Row",
                switch_row_wndproc,
                0,
                0,
                300,
                36,
            );
            if !h.is_null() {
                unsafe { ShowWindow(h, SW_HIDE) };
                rows.push(h);
            }
        }
        if let Ok(mut list) = SHELL.switch_hwnds.lock() {
            *list = rows.iter().map(|h| *h as isize).collect();
        }
        println!("[shell] app switcher: {} row window(s)", rows.len());
    }

    let mut thumb_until: Option<std::time::Instant> = None;
    let mut start_rows_shown = false;
    let mut quit = false;
    // the dock element positions of the last frame (moved only on change)
    let mut last_dock_geom: Vec<(i32, i32, i32)> = Vec::new();
    let mut next_wallpaper = std::time::Instant::now();
    // the hosted wallpaper's own texture sampled by the glass (same device)
    let mut wallpaper_direct = false;
    // the cached backdrop for the dirty-rect upload (bilva::dirty)
    let mut prev_backdrop: Vec<u8> = Vec::new();
    // soak mode (BILVA_SOAK_MS): opens and closes every surface in turn so a
    // long run exercises the whole frontend — "a day without a crash"
    let soak_ms: u64 = std::env::var("BILVA_SOAK_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(shell_config.soak_ms as u64);
    let mut soak_next = std::time::Instant::now() + Duration::from_millis(soak_ms.max(1));
    let mut soak_step = 0usize;
    if soak_ms > 0 {
        println!("[shell] soak mode: every {soak_ms} ms, one surface toggled");
    }
    // empty on purpose: the first loop iteration then applies the saved order,
    // sets the names and uploads the dock app icons
    let mut dock_order_seen: Vec<usize> = Vec::new();
    let mut overview_captured = false;
    let mut switch_captured = false;
    let mut tray_captured = false;
    // the one clock every tween steps on
    let mut search_anim = bilva::anim::Tween::new(tokens.normal_speed());
    let mut start_anim = bilva::anim::Tween::new(tokens.normal_speed());
    let mut settings_anim = bilva::anim::Tween::new(tokens.normal_speed());
    let mut switch_anim = bilva::anim::Tween::new(tokens.normal_speed());
    let mut flyout_anim = bilva::anim::Tween::new(tokens.normal_speed());
    let mut lock_anim = bilva::anim::Tween::new(tokens.normal_speed());
    let mut files_anim = bilva::anim::Tween::new(tokens.normal_speed());
    let mut overview_anim = bilva::anim::Tween::new(tokens.normal_speed());
    let mut dock_menu_anim = bilva::anim::Tween::new(tokens.normal_speed());
    let mut tray_anim = bilva::anim::Tween::new(tokens.normal_speed());
    // the hover highlight fades in and out on the one clock
    let mut hover_anim = bilva::anim::Tween::new(tokens.normal_speed());
    let mut last_frame = std::time::Instant::now();

    // frame-time profile (printed every 30 s)
    let mut frame_profile = std::time::Instant::now();
    let mut frame_count: u32 = 0;
    let mut frame_draw_ms: f64 = 0.0;
    let mut wallpaper_size_seen = (0u32, 0u32);
    // the file panel's cached listing: (dir, sort key, when read, entries)
    type DirCache = Option<(
        std::path::PathBuf,
        usize,
        std::time::Instant,
        Vec<bilva::filemanager::Entry>,
    )>;
    let mut dir_cache: DirCache = None;
    // the file panel starts in the directory the shell was started from
    let file_dir: std::path::PathBuf = std::env::current_dir().unwrap_or_default();
    if let Ok(mut d) = SHELL.file_dir.lock() {
        *d = file_dir.clone();
    }
    if let Ok(mut tabs) = SHELL.file_tabs.lock() {
        tabs.clear();
        tabs.push(file_dir.clone());
    }
    SHELL.file_tab.store(0, Ordering::SeqCst);
    // the item list of the last drawn frame (the refresh skips these rects)
    let mut last_items: Vec<GlassParams> = Vec::new();

    // the search input: a small focusable window that takes the typing
    // the input window sits inside the drawn search field (660x52 centred at
    // height * 0.28): it used to hang 24 px below the field
    let search_input = create_element_with(
        "BilvaSearch",
        "Bilva Search",
        search_wndproc,
        (width as i32 / 2) - 320,
        (height as f32 * 0.28) as i32 - 22,
        640,
        44,
    );
    SHELL.search_hwnd.store(search_input as isize, Ordering::SeqCst);
    if !search_input.is_null() {
        unsafe { ShowWindow(search_input, SW_HIDE) };
        println!("[shell] search input window {search_input:p}");
    }

    // the start menu rows: one element window per app, hidden until it opens
    let start_h = 16 + 44 * APPS.len() as i32;
    let start_rect = [24, height as i32 - 40 - start_h, 420, start_h];
    let mut start_elements: Vec<Hwnd> = Vec::new();
    if let Ok(mut list) = SHELL.start_hwnds.lock() {
        list.clear();
    }
    for i in 0..APPS.len() {
        let cy = start_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
        let h = create_element_with(
            "BilvaStartRow",
            "Bilva Start Row",
            start_row_wndproc,
            start_rect[0] + 12,
            (cy - 17.0) as i32,
            start_rect[2] - 24,
            34,
        );
        if !h.is_null() {
            unsafe { ShowWindow(h, SW_HIDE) };
            if let Ok(mut list) = SHELL.start_hwnds.lock() {
                list.push(h as isize);
            }
        }
        start_elements.push(h);
    }
    println!(
        "[shell] start menu: {} row elements",
        start_elements.iter().filter(|h| !h.is_null()).count()
    );

    // the area selector: a full-screen element window shown only while dragging
    let selector = create_element_with(
        "BilvaSelect",
        "Bilva Select",
        selector_wndproc,
        0,
        0,
        width as i32,
        height as i32,
    );
    SHELL.selector_hwnd.store(selector as isize, Ordering::SeqCst);
    if !selector.is_null() {
        unsafe { ShowWindow(selector, SW_HIDE) };
        println!("[shell] area selector window {selector:p}");
    }

    // the OSD hook: hide the system volume/brightness popup, show the glass one
    let osd = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_SHOW,
            null_mut(),
            Some(osd_hook),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    SHELL.osd_hook.store(osd, Ordering::SeqCst);
    println!(
        "[shell] OSD hook: {}",
        if osd != 0 {
            "installed"
        } else {
            "not available"
        }
    );

    // the window events that keep the state fresh: focus, create, destroy,
    // name change — the shell no longer waits for the 500 ms poll
    SHELL.shell_hwnd.store(hwnd as isize, Ordering::SeqCst);
    let state_hooks = unsafe {
        [
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(state_hook),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            ),
            SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_CREATE,
                null_mut(),
                Some(state_hook),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            ),
            SetWinEventHook(
                EVENT_OBJECT_DESTROY,
                EVENT_OBJECT_DESTROY,
                null_mut(),
                Some(state_hook),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            ),
            SetWinEventHook(
                EVENT_OBJECT_NAMECHANGE,
                EVENT_OBJECT_NAMECHANGE,
                null_mut(),
                Some(state_hook),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            ),
        ]
    };
    println!(
        "[shell] window event hooks: {} of 4 installed",
        state_hooks.iter().filter(|h| **h != 0).count()
    );
    refresh_state();

    // the overlay itself is excluded from the capture (measured: the desktop
    // stays behind an excluded window, nonblack 0.998)
    let excluded = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
    SHELL.overlay_excluded.store(excluded != 0, Ordering::SeqCst);
    println!(
        "[shell] overlay excluded from the capture: {}",
        if excluded != 0 {
            "yes (the backdrop is live behind the glass)"
        } else {
            "no — the glass rects will be skipped instead"
        }
    );

    println!("[shell] desktop wallpaper: {}", {
        let p = wallpaper_path();
        if p.is_empty() {
            "(none)".to_string()
        } else {
            p
        }
    });
    // window placements: restore the saved position/size per title (clamped
    // to the screen), like Impossible OS's wm_reg_placement
    {
        let text = std::fs::read_to_string("placements.txt").unwrap_or_default();
        let saved = bilva::placement::Placements::from_text(&text);
        let mut restored = 0;
        if !saved.is_empty() {
            refresh_state();
            let screen = [0, 0, width as i32, height as i32];
            let windows: Vec<(isize, String)> = SHELL.state
                .lock()
                .ok()
                .and_then(|g| {
                    g.as_ref().map(|st| {
                        st.windows
                            .iter()
                            .map(|w| (w.hwnd, w.title.clone()))
                            .collect::<Vec<_>>()
                    })
                })
                .unwrap_or_default();
            for (hwnd, title) in windows {
                if let Some(p) = saved.get(&title) {
                    let c = bilva::placement::clamp_to_screen(p, screen);
                    unsafe {
                        SetWindowPos(
                            hwnd as Hwnd,
                            null_mut(),
                            c.x,
                            c.y,
                            c.w,
                            c.h,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        )
                    };
                    restored += 1;
                }
            }
        }
        println!(
            "[shell] placements: {} saved, {restored} restored",
            saved.len()
        );
    }

    // pushed events: session lock/unlock and the power source
    let session_ok = unsafe { WTSRegisterSessionNotification(hwnd, 0) } != 0;
    let power_notify =
        unsafe { RegisterPowerSettingNotification(hwnd, &GUID_ACDC_POWER_SOURCE, 0) };
    println!(
        "[shell] session notifications: {}, power notification: {}",
        if session_ok { "on" } else { "off" },
        if power_notify.is_null() { "off" } else { "on" }
    );

    // the tray icons Explorer keeps: ITrayNotify, the callback registered
    // first, then EnableAutoTray(false) → (true)
    let tray_count = tray_icons();
    println!("[shell] tray: {tray_count} icon(s)");
    if let Ok(icons) = SHELL.tray_icons.lock() {
        if !icons.is_empty() {
            println!("[shell] tray: {}", icons.join(", "));
        }
    }

    // the music widget: GSMTC on a worker thread (WinRT wants its own init and
    // its async operations need a thread that is not the message pump).
    // The weather goes here too: the HTTP fetch blocks, and on the message
    // pump it stopped the frame loop for the length of a request.
    std::thread::spawn(|| {
        let mut last_weather = std::time::Instant::now();
        let mut weather_first = true;
        loop {
            if weather_first || last_weather.elapsed() >= Duration::from_secs(600) {
                weather_first = false;
                last_weather = std::time::Instant::now();
                bilva::trace!("worker: weather fetch");
                if let Some(line) = fetch_weather() {
                    println!("[shell] weather: {line}");
                    if let Ok(mut w) = SHELL.weather_text.lock() {
                        *w = line;
                    }
                }
            }
        bilva::trace!("worker: now_playing");
        let line = now_playing().unwrap_or_default();
        bilva::trace!("worker: now_playing done");
        if let Ok(mut m) = SHELL.music_text.lock() {
            if *m != line {
                *m = line.clone();
                if line.is_empty() {
                    println!("[shell] now playing: (nothing)");
                } else {
                    println!("[shell] now playing: {line}");
                }
            }
        }
        bilva::trace!("worker: notification count");
        let count = windows_notification_count();
        bilva::trace!("worker: notification count done");
        if let Some(n) = count {
            if SHELL.windows_notifs.swap(n, Ordering::SeqCst) != n {
                SHELL.windows_notifs_changed.store(true, Ordering::SeqCst);
                println!("[shell] windows notifications: {n}");
            }
        }
            std::thread::sleep(Duration::from_secs(15));
        }
    });

    // the TaskbarCreated message: Explorer restarting sends it, and the app
    // bar has to be registered again
    unsafe {
        let name = wide("TaskbarCreated");
        let id = RegisterWindowMessageW(name.as_ptr());
        SHELL.taskbar_created.store(id, Ordering::SeqCst);
    }

    // the wallpaper in this process (one event loop, one adapter, one device):
    // the shoreline renders on the shell's own device, in a window of its own
    // behind the icons. On by default; BILVA_WALLPAPER_IN_SHELL=0 leaves the
    // wallpaper to the separate bilva-wallpaper host
    let wallpaper_in_shell = std::env::var("BILVA_WALLPAPER_IN_SHELL")
        .map(|v| v.trim() != "0")
        .unwrap_or(true);
    if wallpaper_in_shell {
        match bilva_wallpaper::Renderer::from_device(
            device.clone(),
            queue.clone(),
            wgpu::TextureFormat::Rgba8Unorm,
        ) {
            Ok(r) => {
                let whwnd = bilva_wallpaper::host::create_hosted(r);
                if whwnd != 0 {
                    println!("[shell] wallpaper hosted in the shell, window {whwnd:#x}");
                    // the wallpaper renders into the shell's own device: the
                    // glass samples that texture directly, so no 8 MB readback
                    // and re-upload per frame (the shared memory is skipped)
                    if let Some(view) = bilva_wallpaper::host::hosted_output_view() {
                        glass.set_wallpaper_view(&view);
                        wallpaper_direct = true;
                        println!(
                            "[shell] live wallpaper {}x{} (Spike H) — sampled directly from the hosted renderer",
                            bilva_wallpaper::WIDTH,
                            bilva_wallpaper::HEIGHT
                        );
                    }
                } else {
                    println!("[shell] wallpaper host refused the slot (see above)");
                }
            }
            Err(e) => println!("[shell] wallpaper in the shell failed: {e}"),
        }
    }

    // the menu bar as an app bar: the work area shrinks by its height
    if register_appbar(hwnd, width as i32, 56) {
        println!("[shell] menu bar app bar registered (top 56 px)");
    } else {
        println!("[shell] menu bar app bar not registered (SHAppBarMessage failed)");
    }

    // the Windows taskbar steps aside: Bilva's dock and menu bar replace it.
    // BILVA_KEEP_TASKBAR=1 leaves it alone; it comes back when the shell exits
    let taskbar = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) };
    let keep_taskbar = std::env::var("BILVA_KEEP_TASKBAR")
        .map(|v| {
            let v = v.trim();
            !v.is_empty() && v != "0"
        })
        .unwrap_or(!shell_config.hide_taskbar);
    if !taskbar.is_null() && !keep_taskbar {
        unsafe { ShowWindow(taskbar, SW_HIDE) };
        println!("[shell] taskbar hidden (BILVA_KEEP_TASKBAR=1 keeps it)");
    }

    println!("[shell] drawing; Ctrl+C to stop");

    // the first few loop iterations are traced: a crash right after the
    // start is located by the last of these lines
    let mut loop_trace = 0u32;
    loop {
        if quit {
            break;
        }
        if SHELL.ctrl_c.load(Ordering::SeqCst) {
            println!("[shell] Ctrl+C — leaving");
            break;
        }
        loop_trace += 1;

        // SPI_GETCLIENTAREAANIMATION: the user turned animations off → every
        // tween completes in one frame
        let frame_dt = if animations_on() {
            last_frame.elapsed().as_secs_f32().min(0.1)
        } else {
            1.0
        };
        last_frame = std::time::Instant::now();

        // the window events set the flag: rebuild the state when they do
        if SHELL.state_dirty.swap(false, Ordering::SeqCst) {
            refresh_state();
        }

        // one poll tick per 500 ms, shared by every periodic check: the clock,
        // the notification tick, the config and shader reloads, the pause
        // rule, rounded corners and the live wallpaper
        let poll_due = std::time::Instant::now() >= next_poll;
        if poll_due {
            next_poll = std::time::Instant::now() + Duration::from_millis(500);
        }

        // pump whatever the window got
        unsafe {
            let mut msg: Msg = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    quit = true;
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        // live backdrop: grab the desktop and copy only the changed rects
        // that are NOT under a glass item. The overlay is not excluded from
        // capture any more, so the glass is never hidden: the capture simply
        // contains our own glass in the glass rectangles, and those rects are
        // skipped. The first frame (taken before the glass was shown) gives
        // the clean backdrop everywhere.
        if refresh_ms > 0 && std::time::Instant::now() >= next_refresh {
            next_refresh = std::time::Instant::now() + Duration::from_millis(refresh_ms);
            if let Some(c) = capture.as_mut() {
                // every glass item drawn last frame: the panel, pill, bubble,
                // menu bar, dock, notifications, widgets and open panels
                // excluded from the capture → nothing to skip, the backdrop is
                // live behind the glass; if the exclusion was refused, fall
                // back to skipping the glass rects
                let avoid: Vec<(i32, i32, i32, i32)> = if SHELL.overlay_excluded.load(Ordering::SeqCst) {
                    Vec::new()
                } else {
                    glass_rects(&last_items, 70)
                };
                if let Some((w, h)) = c.grab(&mut backdrop, &avoid) {
                    if (w, h) == (width, height) {
                        // the cached acrylic: upload only the patch that
                        // changed (3 × blur radius + 3 × margin), nothing at
                        // all when the desktop is still
                        let screen = [width, height];
                        if prev_backdrop.is_empty() {
                            // the first frame: the whole picture
                            glass.set_backdrop(&backdrop);
                            prev_backdrop.clone_from(&backdrop);
                        } else {
                            match bilva::dirty::changed_box(
                                &prev_backdrop,
                                &backdrop,
                                width,
                                height,
                            ) {
                                None => {}
                                Some(box_) => {
                                    let patch = bilva::dirty::blur_patch(
                                        box_,
                                        glass_config.blur_radius.round().max(1.0) as u32,
                                        screen,
                                    );
                                    if bilva::dirty::is_worth_patching(patch, screen) {
                                        let [px, py, pw, ph] = patch;
                                        let mut sub = vec![0u8; pw as usize * ph as usize * 4];
                                        for row_i in 0..ph as usize {
                                            let src = ((py as usize + row_i) * width as usize
                                                + px as usize)
                                                * 4;
                                            let dst = row_i * pw as usize * 4;
                                            sub[dst..dst + pw as usize * 4].copy_from_slice(
                                                &backdrop[src..src + pw as usize * 4],
                                            );
                                        }
                                        glass.update_backdrop_region(px, py, pw, ph, &sub);
                                    } else {
                                        glass.set_backdrop(&backdrop);
                                    }
                                    prev_backdrop.clone_from(&backdrop);
                                }
                            }
                        }
                    }
                }
            }
        }

        // the pause rule: no drawing over a full-screen app or the lock screen
        if poll_due {
            let mut raw: u32 = 0;
            let paused = unsafe { SHQueryUserNotificationState(&mut raw) } == 0
                && bilva::pause::NotificationState::from_raw(raw)
                    .map(|st| bilva::pause::should_pause(st, bilva::pause::PauseRules::default()))
                    .unwrap_or(false);
            SHELL.paused.store(paused, Ordering::SeqCst);
        }
        if SHELL.paused.load(Ordering::SeqCst) {
            // hide every Bilva window too: nothing of the shell may sit over
            // a full-screen app or the lock screen
            if !SHELL.hidden_for_pause.swap(true, Ordering::SeqCst) {
                println!("[shell] paused: a full-screen app or the lock screen is in front — hidden");
                unsafe {
                    // step aside first (BubuOS's HWND_NOTOPMOST), then hide
                    SetWindowPos(
                        hwnd,
                        HWND_NOTOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    ShowWindowAsync(hwnd, SW_HIDE);
                    ShowWindow(element, SW_HIDE);
                    ShowWindow(notify_el, SW_HIDE);
                    ShowWindow(search_input, SW_HIDE);
                    ShowWindow(selector, SW_HIDE);
                    for h in &dock_elements {
                        ShowWindow(*h, SW_HIDE);
                    }
                    for h in &start_elements {
                        ShowWindow(*h, SW_HIDE);
                    }
                    // the settings, app switcher and dock menu rows are element
                    // windows too: they must not stay over the full-screen app
                    for list in [&SHELL.settings_hwnds, &SHELL.switch_hwnds, &SHELL.dock_menu_hwnds] {
                        if let Ok(hs) = list.lock() {
                            for h in hs.iter() {
                                if *h != 0 {
                                    ShowWindow(*h as Hwnd, SW_HIDE);
                                }
                            }
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        if SHELL.hidden_for_pause.swap(false, Ordering::SeqCst) {
            println!("[shell] resumed: drawing again");
            // back to normal: show the overlay, the dock and whatever is open
            unsafe {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
                ShowWindow(element, SW_SHOWNOACTIVATE);
                for h in &dock_elements {
                    ShowWindow(*h, SW_SHOWNOACTIVATE);
                }
                if !notifications.items.is_empty() {
                    sync_notify_element(notify_el, width as i32, notifications.items.len());
                }
                if SHELL.search_open.load(Ordering::SeqCst) {
                    ShowWindow(search_input, SW_SHOWNOACTIVATE);
                }
                if SHELL.start_open.load(Ordering::SeqCst) {
                    for h in &start_elements {
                        ShowWindow(*h, SW_SHOWNOACTIVATE);
                    }
                }
                if SHELL.settings_open.load(Ordering::SeqCst) {
                    if let Ok(hs) = SHELL.settings_hwnds.lock() {
                        for h in hs.iter() {
                            if *h != 0 {
                                ShowWindow(*h as Hwnd, SW_SHOWNOACTIVATE);
                            }
                        }
                    }
                }
                if SHELL.switch_open.load(Ordering::SeqCst) {
                    if let Ok(hs) = SHELL.switch_hwnds.lock() {
                        for h in hs.iter() {
                            if *h != 0 {
                                ShowWindow(*h as Hwnd, SW_SHOWNOACTIVATE);
                            }
                        }
                    }
                }
                if SHELL.dock_menu.load(Ordering::SeqCst) != usize::MAX {
                    if let Ok(hs) = SHELL.dock_menu_hwnds.lock() {
                        for h in hs.iter() {
                            if *h != 0 {
                                ShowWindow(*h as Hwnd, SW_SHOWNOACTIVATE);
                            }
                        }
                    }
                }
            }
        }

        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                std::thread::sleep(Duration::from_millis(16));
                continue;
            }
            other => {
                eprintln!("[shell] get_current_texture: {other:?}");
                break;
            }
        };
        bilva::trace!("loop {loop_trace}: frame acquired");
        // No per-frame capture: the overlay is visible now, and an excluded
        // window blacks out its area in the capture. The backdrop stays the
        // one taken before the glass appeared.

        // re-assert topmost: another topmost window can win the band
        if poll_due {
            let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
            if ex & (WS_EX_TOPMOST as isize) == 0 {
                unsafe {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    )
                };
                println!("[shell] topmost state was lost — back on top");
            }
        }

        // rounded corners on the foreground window
        if poll_due {
            round_foreground(&[hwnd, element]);
        }

        // a click on the notification card dismisses the newest note
        if SHELL.windows_notifs_changed.swap(false, Ordering::SeqCst) {
            let n = SHELL.windows_notifs.load(Ordering::SeqCst);
            notifications.push(bilva::notifications::Notification {
                app: "Windows".into(),
                title: format!("{n} notification(s) in the action centre"),
                lifetime: 8.0,
                age: 0.0,
            });
            sync_notify_element(notify_el, width as i32, notifications.items.len());
        }
        if SHELL.power_changed.swap(false, Ordering::SeqCst) {
            notifications.push(bilva::notifications::Notification {
                app: "Bilva".into(),
                title: "power source changed".into(),
                lifetime: 8.0,
                age: 0.0,
            });
            sync_notify_element(notify_el, width as i32, notifications.items.len());
        }
        if SHELL.notify_dismiss_all.swap(false, Ordering::SeqCst) {
            let n = notifications.items.len();
            notifications.items.clear();
            println!("[shell] notification: all dismissed ({n})");
            sync_notify_element(notify_el, width as i32, notifications.items.len());
        }
        if SHELL.notify_clicked.swap(false, Ordering::SeqCst) && !notifications.items.is_empty() {
            notifications.dismiss(0);
            println!(
                "[shell] notification dismissed ({} left)",
                notifications.items.len()
            );
            sync_notify_element(notify_el, width as i32, notifications.items.len());
        }

        // screenshot: Ctrl+Alt+S wrote the last captured desktop to a PPM
        if SHELL.screenshot_requested.swap(false, Ordering::SeqCst) {
            // take a fresh frame first: with refresh off the backdrop would be
            // the desktop as it was when the shell started
            // the glass is in the picture: the capture exclusion is lifted
            // for the shot and put back afterwards
            let avoid = glass_rects(&last_items, 70);
            grab_for_screenshot(&mut capture, &mut backdrop, hwnd, &avoid);
            if backdrop.len() == (width * height * 4) as usize {
                match write_jpeg("screenshot.jpg", &backdrop, width, height) {
                    Ok(()) => {
                        let clip = copy_to_clipboard(hwnd, &backdrop, width, height);
                        println!(
                            "[shell] screenshot.jpg written ({width}x{height}), clipboard: {}",
                            if clip { "yes" } else { "no" }
                        );
                        thumb_until = Some(std::time::Instant::now() + Duration::from_secs(4));
                        let thumb = downscale_rgba(&backdrop, width, height, 512, 288);
                        if !thumb.is_empty() {
                            glass.set_thumbnail(15, 512, 288, &thumb);
                        }
                        notifications.push(bilva::notifications::Notification {
                            app: "Bilva".into(),
                            title: format!("screenshot.jpg {width}x{height}"),
                            lifetime: 8.0,
                            age: 0.0,
                        });
                        sync_notify_element(notify_el, width as i32, notifications.items.len());
                    }
                    Err(e) => println!("[shell] screenshot failed: {e}"),
                }
            } else {
                println!("[shell] screenshot: no backdrop yet");
            }
        }

        // the area drag finished: save that rectangle
        if SHELL.select_done.swap(false, Ordering::SeqCst) {
            // the glass is in the picture: the capture exclusion is lifted
            // for the shot and put back afterwards
            let avoid = glass_rects(&last_items, 70);
            grab_for_screenshot(&mut capture, &mut backdrop, hwnd, &avoid);
            let rect = SHELL.select_rect.lock().ok().and_then(|r| *r);
            if let Some(r) = rect {
                match crop_rgba(&backdrop, width, height, r) {
                    Some(crop) => {
                        let cw = r[2].max(1) as u32;
                        let ch = r[3].max(1) as u32;
                        match write_jpeg("screenshot-area.jpg", &crop, cw, ch) {
                            Ok(()) => {
                                let clip = copy_to_clipboard(hwnd, &crop, cw, ch);
                                println!(
                                    "[shell] screenshot-area.jpg written ({cw}x{ch}), clipboard: {}",
                                    if clip { "yes" } else { "no" }
                                );
                                thumb_until =
                                    Some(std::time::Instant::now() + Duration::from_secs(4));
                            }
                            Err(e) => println!("[shell] area screenshot failed: {e}"),
                        }
                    }
                    None => println!("[shell] area screenshot: empty rectangle"),
                }
            }
            if let Ok(mut r) = SHELL.select_rect.lock() {
                *r = None;
            }
        }

        // Ctrl+Alt+W: crop the foreground window out of the backdrop
        if SHELL.window_shot_requested.swap(false, Ordering::SeqCst) {
            // the glass is in the picture: the capture exclusion is lifted
            // for the shot and put back afterwards
            let avoid = glass_rects(&last_items, 70);
            grab_for_screenshot(&mut capture, &mut backdrop, hwnd, &avoid);
            unsafe {
                let fg = GetForegroundWindow();
                let mut r = Rect::default();
                if !fg.is_null() && GetWindowRect(fg, &mut r) != 0 {
                    // clamp to the screen first: the header must match the pixels
                    let x0 = r.left.max(0);
                    let y0 = r.top.max(0);
                    let x1 = r.right.min(width as i32).max(x0);
                    let y1 = r.bottom.min(height as i32).max(y0);
                    let rect = [x0, y0, x1 - x0, y1 - y0];
                    match crop_rgba(&backdrop, width, height, rect) {
                        Some(crop) => {
                            let cw = rect[2].max(1) as u32;
                            let ch = rect[3].max(1) as u32;
                            match write_jpeg("screenshot-window.jpg", &crop, cw, ch) {
                                Ok(()) => {
                                    println!("[shell] screenshot-window.jpg written ({cw}x{ch})");
                                    thumb_until =
                                        Some(std::time::Instant::now() + Duration::from_secs(4));
                                }
                                Err(e) => println!("[shell] window screenshot failed: {e}"),
                            }
                        }
                        None => {
                            println!("[shell] window screenshot: the window is off the backdrop")
                        }
                    }
                }
            }
        }

        // the start menu's keyboard: up/down move the selection, Enter opens
        // it, Esc closes — polled because the overlay has no focused window
        if SHELL.start_open.load(Ordering::SeqCst) {
            unsafe {
                let pressed = |vk: usize| -> bool {
                    GetAsyncKeyState(vk as i32) & 0x0001 != 0
                };
                let n = APPS.len();
                if pressed(VK_DOWN_KEY) {
                    let sel = (SHELL.start_sel.load(Ordering::SeqCst) + 1).min(n - 1);
                    SHELL.start_sel.store(sel, Ordering::SeqCst);
                    println!("[shell] start menu: selection {}/{}", sel + 1, n);
                }
                if pressed(VK_UP_KEY) {
                    let sel = SHELL.start_sel.load(Ordering::SeqCst).saturating_sub(1);
                    SHELL.start_sel.store(sel, Ordering::SeqCst);
                    println!("[shell] start menu: selection {}/{}", sel + 1, n);
                }
                if pressed(VK_RETURN) {
                    let sel = SHELL.start_sel.load(Ordering::SeqCst).min(n - 1);
                    let (name, exe) = APPS[sel];
                    let ok = launch(exe);
                    println!(
                        "[shell] start menu: {name} -> {exe} ({})",
                        if ok { "launched" } else { "failed" }
                    );
                    SHELL.start_open.store(false, Ordering::SeqCst);
                }
                if pressed(VK_ESCAPE) {
                    SHELL.start_open.store(false, Ordering::SeqCst);
                }
            }
        }
        if SHELL.settings_open.load(Ordering::SeqCst) {
            unsafe {
                let pressed = |vk: usize| -> bool { GetAsyncKeyState(vk as i32) & 0x0001 != 0 };
                let n = SETTINGS_ROWS.len();
                if pressed(VK_DOWN_KEY) {
                    let sel = (SHELL.settings_sel.load(Ordering::SeqCst) + 1).min(n - 1);
                    SHELL.settings_sel.store(sel, Ordering::SeqCst);
                }
                if pressed(VK_UP_KEY) {
                    let sel = SHELL.settings_sel.load(Ordering::SeqCst).saturating_sub(1);
                    SHELL.settings_sel.store(sel, Ordering::SeqCst);
                }
                if pressed(VK_RETURN) {
                    let sel = SHELL.settings_sel.load(Ordering::SeqCst).min(n - 1);
                    let line = settings_step(&mut glass_config, sel);
                    println!("[shell] settings: {line}");
                    save_config(&glass_config);
                }
                if pressed(VK_ESCAPE) {
                    SHELL.settings_open.store(false, Ordering::SeqCst);
                }
            }
        }
        if SHELL.switch_open.load(Ordering::SeqCst) {
            unsafe {
                let pressed = |vk: usize| -> bool { GetAsyncKeyState(vk as i32) & 0x0001 != 0 };
                let n = SHELL.switch_list.lock().map(|l| l.len()).unwrap_or(0);
                if n > 0 {
                    if pressed(VK_DOWN_KEY) {
                        let sel = (SHELL.switch_sel.load(Ordering::SeqCst) + 1).min(n - 1);
                        SHELL.switch_sel.store(sel, Ordering::SeqCst);
                    }
                    if pressed(VK_UP_KEY) {
                        let sel = SHELL.switch_sel.load(Ordering::SeqCst).saturating_sub(1);
                        SHELL.switch_sel.store(sel, Ordering::SeqCst);
                    }
                    if pressed(VK_RETURN) {
                        let sel = SHELL.switch_sel.load(Ordering::SeqCst).min(n - 1);
                        if let Ok(list) = SHELL.switch_list.lock() {
                            if let Some(hwnd) = list.get(sel).copied() {
                                if hwnd != 0 {
                                    SetForegroundWindow(hwnd as Hwnd);
                                    println!("[shell] app switcher: switched to {hwnd:#x}");
                                }
                            }
                        }
                        SHELL.switch_open.store(false, Ordering::SeqCst);
                    }
                    if pressed(VK_ESCAPE) {
                        SHELL.switch_open.store(false, Ordering::SeqCst);
                    }
                }
            }
        }

        // soak mode: one surface per tick, all of them, forever
        if soak_ms > 0 && std::time::Instant::now() >= soak_next {
            soak_next = std::time::Instant::now() + Duration::from_millis(soak_ms);
            let name = match soak_step % 10 {
                0 => {
                    let o = !SHELL.start_open.load(Ordering::SeqCst);
                    SHELL.start_open.store(o, Ordering::SeqCst);
                    "start menu"
                }
                1 => {
                    let o = !SHELL.settings_open.load(Ordering::SeqCst);
                    SHELL.settings_open.store(o, Ordering::SeqCst);
                    "settings"
                }
                2 => {
                    let o = !SHELL.switch_open.load(Ordering::SeqCst);
                    SHELL.switch_open.store(o, Ordering::SeqCst);
                    "app switcher"
                }
                3 => {
                    let o = !SHELL.overview_open.load(Ordering::SeqCst);
                    SHELL.overview_open.store(o, Ordering::SeqCst);
                    "overview"
                }
                4 => {
                    let o = !SHELL.lock_open.load(Ordering::SeqCst);
                    SHELL.lock_open.store(o, Ordering::SeqCst);
                    "lock screen"
                }
                5 => {
                    let o = !SHELL.flyout_open.load(Ordering::SeqCst);
                    SHELL.flyout_open.store(o, Ordering::SeqCst);
                    "flyout"
                }
                6 => {
                    let o = !SHELL.files_open.load(Ordering::SeqCst);
                    SHELL.files_open.store(o, Ordering::SeqCst);
                    "file panel"
                }
                7 => {
                    let o = !SHELL.search_open.load(Ordering::SeqCst);
                    SHELL.search_open.store(o, Ordering::SeqCst);
                    "search"
                }
                8 => {
                    let o = !SHELL.tray_open.load(Ordering::SeqCst);
                    SHELL.tray_open.store(o, Ordering::SeqCst);
                    "tray card"
                }
                _ => {
                    let o = !SHELL.loupe_open.load(Ordering::SeqCst);
                    SHELL.loupe_open.store(o, Ordering::SeqCst);
                    "magnifier"
                }
            };
            soak_step += 1;
            println!("[shell] soak: toggled {name}");
        }

        // the weather: a 10-minute refresh, blocking on the poll only
        // the weather is fetched on the worker thread (SHELL.weather_text); nothing
        // blocking on the message pump

        // the Wi-Fi status: a cached 5 s refresh (WlanQueryInterface is slow)
        bilva::trace!("loop {loop_trace}: wifi");
        if poll_due {
            let due = SHELL.wifi_until
                .lock()
                .map(|u| u.is_none_or(|t| std::time::Instant::now() >= t))
                .unwrap_or(true);
            if due {
                let w = wifi_status();
                if let Ok(mut c) = SHELL.wifi_cache.lock() {
                    *c = w;
                }
                if let Ok(mut u) = SHELL.wifi_until.lock() {
                    *u = Some(std::time::Instant::now() + Duration::from_secs(5));
                }
            }
        }

        // the OSD-triggered flyout closes after a few seconds
        if poll_due {
            if let Ok(mut until) = SHELL.flyout_until.lock() {
                if let Some(t) = *until {
                    if std::time::Instant::now() >= t {
                        *until = None;
                        SHELL.flyout_open.store(false, Ordering::SeqCst);
                        println!("[shell] volume flyout closed");
                    }
                }
            }
        }

        // the notification panel ages once a second
        if poll_due {
            let before = notifications.items.len();
            notifications.tick(0.5);
            if notifications.items.len() != before {
                // a note expired: the card shrank, so does its click target
                sync_notify_element(notify_el, width as i32, notifications.items.len());
            }
        }

        // the text atlas: row 0 the menu bar, then the labels of the open
        // surfaces — rebuilt when any of them changes
        if poll_due {
            if let Some(bytes) = &font_bytes {
                let clock = local_clock_text();
                if clock != clock_text {
                    clock_text = clock;
                }
                let text = menu_bar_text(&foreground_title(), &foreground_menus(), &clock_text);
                if text != menu_text {
                    menu_text = text.clone();
                    // every focus change would print this: only with BILVA_TRACE
                    bilva::trace!("menu bar text: {menu_text}");
                }
                let mut want: Vec<String> = vec![String::new(); TEXT_ROWS];
                want[0] = menu_text.clone();
                let names_shown = SHELL.start_open.load(Ordering::SeqCst)
                    || SHELL.search_open.load(Ordering::SeqCst);
                if names_shown {
                    for (i, (name, _)) in APPS.iter().enumerate().take(6) {
                        want[1 + i] = name.to_string();
                    }
                }
                if SHELL.settings_open.load(Ordering::SeqCst) {
                    for (i, label) in SETTINGS_ROWS.iter().enumerate() {
                        want[7 + i] = label.to_string();
                    }
                }
                for (i, note) in notifications.items.iter().enumerate().take(NOTE_ROWS) {
                    want[15 + i] = note.title.clone();
                }
                if SHELL.dock_menu.load(Ordering::SeqCst) != usize::MAX {
                    want[17] = DOCK_MENU_ROWS[0].to_string();
                    want[18] = DOCK_MENU_ROWS[1].to_string();
                }
                if SHELL.switch_open.load(Ordering::SeqCst) {
                    if let Ok(g) = SHELL.state.lock() {
                        if let Some(st) = g.as_ref() {
                            for (i, w) in st.windows.iter().take(8).enumerate() {
                                want[19 + i] = w.title.clone();
                            }
                        }
                    }
                }
                if SHELL.lock_open.load(Ordering::SeqCst) {
                    want[27] = clock_text.clone();
                }
                want[28] = local_date_text();
                want[29] = SHELL.weather_text.lock().map(|w| w.clone()).unwrap_or_default();
                want[38] = SHELL.music_text.lock().map(|m| m.clone()).unwrap_or_default();
                want[39] = tray_status_label();
                want[40] = wifi_status_label();
                want[41] = battery_status_label();
                want[42] = clock_text.clone();
                if SHELL.tray_open.load(Ordering::SeqCst) {
                    if let Ok(icons) = SHELL.tray_icons.lock() {
                        for (i, text) in icons.iter().take(8).enumerate() {
                            want[30 + i] = text.clone();
                        }
                        if icons.is_empty() {
                            want[43] = "no tray icons".to_string();
                        }
                    }
                }
                if SHELL.files_open.load(Ordering::SeqCst) {
                    // the file panel's rows: the cached listing's names (44..=53)
                    let cur_dir = SHELL.file_dir.lock().map(|d| d.clone()).unwrap_or_default();
                    let sort_key = SHELL.file_sort.load(Ordering::SeqCst);
                    let stale = match &dir_cache {
                        Some((d, k, t, _)) => {
                            *d != cur_dir || *k != sort_key || t.elapsed() >= Duration::from_secs(2)
                        }
                        None => true,
                    };
                    if stale {
                        dir_cache = Some((
                            cur_dir.clone(),
                            sort_key,
                            std::time::Instant::now(),
                            dir_entries(&cur_dir),
                        ));
                    }
                    if let Some(c) = &dir_cache {
                        for (i, e) in c.3.iter().take(10).enumerate() {
                            want[44 + i] = e.name.chars().take(28).collect();
                        }
                    }
                }
                if want != atlas_labels {
                    atlas_labels = want;
                    atlas.update(&mut glass, bytes, &atlas_labels);
                }
            }
        }

        // the menu bar's app icon: the foreground window's, into thumbnail
        // layer 8, uploaded when the foreground changes
        if poll_due {
            let fg = unsafe { GetForegroundWindow() };
            if fg as isize != SHELL.menu_icon_hwnd.load(Ordering::SeqCst) {
                SHELL.menu_icon_hwnd.store(fg as isize, Ordering::SeqCst);
                let hicon = foreground_icon(fg);
                if hicon != 0 {
                    if let Some(rgba) = icon_rgba(hicon) {
                        glass.set_thumbnail(8, 512, 288, &rgba);
                    }
                }
            }
        }

        // config live reload: an edited bilva.toml changes the glass
        if poll_due {
            if let Ok(mtime) = std::fs::metadata(config_path).and_then(|m| m.modified()) {
                if config_mtime.is_none_or(|last| mtime > last) {
                    config_mtime = Some(mtime);
                    match std::fs::read_to_string(config_path)
                        .map_err(|e| e.to_string())
                        .and_then(|text| bilva::config::parse(&text).map_err(|e| e.to_string()))
                    {
                        Ok(config) => {
                            // the theme still wins: its [glass] replaces the file's
                            let theme = load_theme(&config.glass, &shell_config);
                            glass_config = theme.glass.clone();
                            surf = SurfaceGlass::from_theme(&theme);
                            items = make_items(
                                &glass_config,
                                &surf,
                                window,
                                centre,
                                size,
                                has_text,
                                widget_pos,
                            );
                            println!("[shell] config reloaded from {}", config_path.display());
                        }
                        Err(e) => println!("[shell] config error: {e} — keeping the last one"),
                    }
                }
            }
        }

        // hot reload: a saved shader file replaces the pipeline if it compiles
        if poll_due {
            if let Ok(mtime) = std::fs::metadata(&shader_path).and_then(|m| m.modified()) {
                if shader_mtime.is_none_or(|last| mtime > last) {
                    shader_mtime = Some(mtime);
                    match glass.reload_file(&shader_path) {
                        Ok(version) => println!("[shell] shader reloaded, version {version}"),
                        Err(e) => println!("[shell] shader reload refused: {e}"),
                    }
                }
            }
        }

        // the dock magnifies around the pointer
        bilva::trace!("loop {loop_trace}: dock");
        // Spike H: the live wallpaper from the host, and the dock refracts it.
        // It follows the host's frame rate (20 Hz), not the 500 ms poll.
        let mut wallpaper_ready = wallpaper_direct;
        if !wallpaper_direct && std::time::Instant::now() >= next_wallpaper {
            next_wallpaper = std::time::Instant::now() + Duration::from_millis(50);
            if let Some((rgba, w, h)) = read_wallpaper() {
                glass.set_wallpaper(&rgba, w, h);
                wallpaper_ready = true;
                if (w, h) != wallpaper_size_seen {
                    wallpaper_size_seen = (w, h);
                    println!("[shell] live wallpaper {w}x{h} (Spike H)");
                }
            }
        }


        // the start menu rows follow the panel's visibility
        bilva::trace!("loop {loop_trace}: start rows");
        let start_open = SHELL.start_open.load(Ordering::SeqCst);
        if start_open != start_rows_shown {
            start_rows_shown = start_open;
            for h in &start_elements {
                if !h.is_null() {
                    unsafe {
                        ShowWindow(
                            *h,
                            if start_open {
                                SW_SHOWNOACTIVATE
                            } else {
                                SW_HIDE
                            },
                        )
                    };
                }
            }
        }
        let start_clicked = SHELL.start_click.swap(usize::MAX, Ordering::SeqCst);
        if let Some(&(name, exe)) = APPS.get(start_clicked) {
            let ok = launch(exe);
            println!(
                "[shell] start menu: {name} -> {exe} ({})",
                if ok { "launched" } else { "failed" }
            );
        }

        // the dock: magnified pills, with the element windows following.
        // A drag reorders SHELL.dock_order, so the dock list is rebuilt when it moves
        let order_now: Vec<usize> = SHELL.dock_order.lock().map(|o| o.clone()).unwrap_or_default();
        if order_now != dock_order_seen {
            dock_order_seen = order_now.clone();
            for (slot, &app) in order_now.iter().enumerate() {
                if let Some((name, _)) = APPS.get(app) {
                    dock[slot].name = name.to_string();
                }
                if let Some(exe) = APPS.get(app).map(|(_, e)| *e) {
                    dock_exe[slot] = exe;
                }
            }
            // the dock apps' icons: thumbnail layers 9..=14
            upload_dock_icons(&mut glass, &dock_exe);
        }
        let mut pointer = Point { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pointer) };
        // the pointer only magnifies the dock while it is near it: the same
        // reach is used vertically, so a pointer at the top of the screen in
        // the dock's column leaves the icons at rest
        let dock_y = height as f32 - 80.0;
        let near_dock =
            bilva::dock::pointer_near([pointer.x as f32, pointer.y as f32], dock_y, 120.0);
        // layout() is centred on the dock (0 = its middle): the pointer is a
        // screen x, so subtract the dock centre (width / 2) or the icons at
        // the screen's left edge would be the ones that grow
        let dock_px = pointer.x as f32 - width as f32 / 2.0;
        let dock_laid = bilva::dock::layout(
            &dock,
            if near_dock { Some(dock_px) } else { None },
            120.0,
            1.6,
            8.0,
        );
        // move the dock element windows only when the layout actually changed
        let dock_geom: Vec<(i32, i32, i32)> = dock_laid
            .iter()
            .enumerate()
            .map(|(i, &(cx, scale))| {
                let size = (dock[i].width * scale) as i32;
                (
                    (width as f32 / 2.0 + cx) as i32 - size / 2,
                    height as i32 - 80 - size / 2,
                    size,
                )
            })
            .collect();
        if dock_geom != last_dock_geom {
            last_dock_geom = dock_geom.clone();
            for (i, &(x, y, size)) in dock_geom.iter().enumerate() {
                if let Some(h) = dock_elements.get(i) {
                    if !h.is_null() {
                        unsafe { SetWindowPos(*h, HWND_TOPMOST, x, y, size, size, SWP_NOACTIVATE) };
                    }
                }
            }
        }

        // a click on a dock icon launches its app
        let clicked = SHELL.dock_click.swap(usize::MAX, Ordering::SeqCst);
        if clicked != usize::MAX && clicked < dock_exe.len() {
            let exe = dock_exe[clicked];
            let ok = launch(exe);
            println!(
                "[shell] dock: {} -> {exe} ({})",
                dock[clicked].name,
                if ok { "launched" } else { "failed" }
            );
        }

        let mut frame_items = items.clone();
        // the top-right cards stack: the notification card, then the tray card,
        // PC Settings and the file panel below it — they all share the corner
        let notes_bottom = if notifications.items.is_empty() {
            0
        } else {
            let shown = notifications.items.len().min(NOTE_ROWS);
            (64.0 + 24.0 + 64.0 * shown as f32 + 8.0) as i32
        };
        let mut stack_y = notes_bottom.max(70);
        let tray_top = stack_y;
        if SHELL.tray_open.load(Ordering::SeqCst) {
            let n = SHELL.tray_icons.lock().map(|v| v.len()).unwrap_or(0).min(8);
            stack_y = tray_top + if n > 0 { 16 + 44 * n as i32 } else { 56 } + 8;
        }
        let settings_h = 16 + 44 * SETTINGS_ROWS.len() as i32;
        let settings_top = stack_y.max(120).min((height as i32 - settings_h - 8).max(120));
        if SHELL.settings_open.load(Ordering::SeqCst) {
            stack_y = settings_top + settings_h + 8;
        }
        let files_top = stack_y.max(120);
        // the row sets that flow into each other (the liquid merge): (start, count)
        let mut flow_row_sets: Vec<(usize, usize)> = Vec::new();
        // the hover highlight: one tween for whichever row the pointer is over
        let any_hover = SHELL.start_hover.load(Ordering::SeqCst) != usize::MAX
            || SHELL.settings_hover.load(Ordering::SeqCst) != usize::MAX
            || SHELL.switch_hover.load(Ordering::SeqCst) != usize::MAX
            || SHELL.dock_menu_hover.load(Ordering::SeqCst) != usize::MAX;
        hover_anim.set(if any_hover { 1.0 } else { 0.0 });
        let hover_a = hover_anim.step(frame_dt);
        // the calendar widget: today's date on the widget card (atlas row 28)
        bilva::trace!("loop {loop_trace}: calendar");
        {
            let (wx, wy) = bilva::widgets::snap(
                widget_pos[0],
                widget_pos[1],
                20,
                [width as i32, height as i32],
                [220, 140],
            );
            frame_items.push(atlas_text_item(
                &glass_config,
                [width as f32, height as f32],
                [wx as f32 + 84.0, wy as f32 + 34.0],
                [120.0, 30.0],
                28,
            ));
            if !SHELL.weather_text.lock().map(|w| w.is_empty()).unwrap_or(true) {
                frame_items.push(atlas_text_item(
                    &glass_config,
                    [width as f32, height as f32],
                    [wx as f32 + 84.0, wy as f32 + 70.0],
                    [120.0, 30.0],
                    29,
                ));
            }
            if !SHELL.music_text.lock().map(|m| m.is_empty()).unwrap_or(true) {
                frame_items.push(atlas_text_item(
                    &glass_config,
                    [width as f32, height as f32],
                    [wx as f32 + 84.0, wy as f32 + 106.0],
                    [120.0, 30.0],
                    38,
                ));
            }
        }
        // the search panel fades and slides in on one tween (bilva::anim)
        search_anim.set(if SHELL.search_open.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let search_a = search_anim.step(frame_dt);
        if search_a > 0.01 {
            let search_start = frame_items.len();
            let slide = (1.0 - search_anim.eased()) * -24.0;
            let mut card = GlassParams::from_config(
                &surf.panel,
                [width as f32, height as f32],
                [width as f32 / 2.0, height as f32 * 0.28],
                [720.0, 76.0],
            );
            card.e[1] = 30.0; // a softer corner radius for the search field
            card.k[2] = 2.0; // the kit layer: a menu panel
            frame_items.push(card);
            let mut field = GlassParams::from_config(
                &glass_config,
                [width as f32, height as f32],
                [width as f32 / 2.0, height as f32 * 0.28],
                [660.0, 52.0],
            );
            field.i[0] = 1.0; // a pill
            frame_items.push(field);

            // results: the dock apps, ranked by bilva::search (empty query =
            // all of them), drawn as rows under the field
            let query = SHELL.search_query.lock().map(|q| q.clone()).unwrap_or_default();
            // the same ranking the arrow keys and Enter use (APPS order), so
            // the highlighted row is the app Enter launches
            let ranked = ranked_apps(&query);
            let card_rect = [
                (width as i32 / 2 - 360),
                (height as f32 * 0.28) as i32 + 48,
                720,
                20 + 44 * ranked.len() as i32,
            ];
            let mut results_card = GlassParams::from_config(
                &surf.panel,
                [width as f32, height as f32],
                [
                    card_rect[0] as f32 + card_rect[2] as f32 / 2.0,
                    card_rect[1] as f32 + card_rect[3] as f32 / 2.0,
                ],
                [card_rect[2] as f32, card_rect[3] as f32],
            );
            results_card.e[1] = 20.0;
            results_card.k[2] = 2.0;
            frame_items.push(results_card);
            let results_rows_start = frame_items.len();
            frame_items.extend(card_rows(
                card_rect,
                ranked.len(),
                &surf.row,
                [width as f32, height as f32],
            ));
            flow_row_sets.push((results_rows_start, ranked.len()));
            // the app names, from the start menu's atlas rows (1..=6)
            for (i, name) in ranked.iter().enumerate() {
                if let Some(app) = APPS.iter().position(|(n, _)| n == name) {
                    let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
                    frame_items.push(atlas_text_item(
                        &glass_config,
                        [width as f32, height as f32],
                        [card_rect[0] as f32 + 24.0 + 60.0, cy],
                        [120.0, 30.0],
                        1 + app,
                    ));
                }
            }
            // the arrow-key selection lights its row (like a hover, but steady:
            // it is the keyboard's selection, not the pointer's)
            let sel = SHELL.search_sel.load(Ordering::SeqCst);
            if sel < ranked.len() {
                if let Some(row) = frame_items.get_mut(results_rows_start + sel) {
                    row.j[0] = 0.55;
                }
            }
            if search_a < 0.999 {
                for it in frame_items[search_start..].iter_mut() {
                    it.f[3] *= search_a;
                    it.a[3] += slide;
                }
            }
        }
        // the area being dragged: a glass outline over the selection
        if let Ok(sel) = SHELL.select_rect.lock() {
            if let Some(r) = *sel {
                let mut card = GlassParams::from_config(
                    &surf.panel,
                    [width as f32, height as f32],
                    [
                        r[0] as f32 + r[2] as f32 / 2.0,
                        r[1] as f32 + r[3] as f32 / 2.0,
                    ],
                    [r[2] as f32, r[3] as f32],
                );
                card.e[1] = 6.0;
                frame_items.push(card);
            }
        }

        // the floating thumbnail for 4 s after a screenshot
        if let Some(until) = thumb_until {
            if std::time::Instant::now() < until {
                let r = bilva::screenshots::thumbnail_rect(
                    [width as i32, height as i32],
                    [240, 135],
                    16,
                );
                let mut card = GlassParams::from_config(
                    &surf.panel,
                    [width as f32, height as f32],
                    [
                        r[0] as f32 + r[2] as f32 / 2.0,
                        r[1] as f32 + r[3] as f32 / 2.0,
                    ],
                    [r[2] as f32, r[3] as f32],
                );
                card.e[1] = 12.0;
                card.k[1] = 16.0; // the thumbnail layer (15 + 1): the screenshot
                frame_items.push(card);
            }
        }

        // the menu bar status items: wifi, battery, clock (bilva::menubar)
        {
            // the foreground app's icon, a square chip from thumbnail layer 8
            // (the icon is drawn stretched to 512x288, so a square item shows
            // it square again)
            if SHELL.menu_icon_hwnd.load(Ordering::SeqCst) != 0 {
                let icon_px = shell_config.menu_icon_size;
                let mut icon_item = GlassParams::from_config(
                    &glass_config,
                    [width as f32, height as f32],
                    [24.0 + icon_px / 2.0, 34.0],
                    [icon_px, icon_px],
                );
                icon_item.k[1] = 9.0; // the thumbnail layer (8 + 1)
                frame_items.push(icon_item);
            }
            // tray, wifi, battery, clock — each with its label (atlas rows
            // 39..=42, the same strings the atlas block builds)
            let items_status = vec![
                bilva::menubar::StatusItem {
                    title: tray_status_label(),
                    width: 64.0,
                },
                bilva::menubar::StatusItem {
                    title: wifi_status_label(),
                    width: 80.0,
                },
                bilva::menubar::StatusItem {
                    title: battery_status_label(),
                    width: 56.0,
                },
                bilva::menubar::StatusItem {
                    title: clock_text.clone(),
                    width: 84.0,
                },
            ];
            let bar_left = width as f32 - 340.0;
            let bar_w = 320.0;
            let shown = bilva::menubar::fit(&items_status, bar_w, 12.0);
            let xs = bilva::menubar::positions(&items_status, &shown, bar_w, 12.0);
            for (slot, &i) in shown.iter().enumerate() {
                let w = items_status[i].width;
                let cx = bar_left + xs[slot] + w / 2.0;
                let mut pill = GlassParams::from_config(
                    &surf.pill,
                    [width as f32, height as f32],
                    [cx, 34.0],
                    [w - 6.0, 24.0],
                );
                pill.i[0] = 1.0; // a pill
                pill.k[2] = 2.3; // the kit layer: a light menu pill
                frame_items.push(pill);
                // the label on the pill (atlas row 39 + the item's index)
                let th = (w - 10.0) / 4.0; // the SDF row is 4:1: keep the aspect
                // the label is centred on the pill, not left at the box edge
                let tw = text_width(&items_status[i].title, w - 10.0, LABEL_PX);
                frame_items.push(atlas_text_item(
                    &glass_config,
                    [width as f32, height as f32],
                    [cx - tw / 2.0 + (w - 10.0) / 2.0, 34.0],
                    [w - 10.0, th],
                    39 + i,
                ));
            }
        }
        flyout_anim.set(if SHELL.flyout_open.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let flyout_anim_a = flyout_anim.step(frame_dt);
        if flyout_anim_a > 0.01 {
            let flyout_anim_start = frame_items.len();
            if SHELL.flyout_open.load(Ordering::SeqCst) {
                // the volume flyout: placed above the tray icon (bottom right)
        bilva::trace!("loop {loop_trace}: volume flyout");
                let tray = [width as i32 - 60, height as i32 - 40, 24, 24];
                let r =
                    bilva::flyouts::place_above(tray, [320, 90], [width as i32, height as i32], 8);
                let cx = r[0] as f32 + r[2] as f32 / 2.0;
                let cy = r[1] as f32 + r[3] as f32 / 2.0;
                let mut card = GlassParams::from_config(
                    &surf.flyout,
                    [width as f32, height as f32],
                    [cx, cy],
                    [r[2] as f32, r[3] as f32],
                );
                card.k[2] = 2.0; // the kit layer: a menu panel
                frame_items.push(card);
                // the level bar: the real master volume (winmm), not a fixed pill
                let volume = master_volume().unwrap_or(50) as f32 / 100.0;
                let bar_w = ((r[2] as f32 - 48.0) * volume).max(14.0);
                let mut level = GlassParams::from_config(
                    &glass_config,
                    [width as f32, height as f32],
                    [r[0] as f32 + 24.0 + bar_w / 2.0, cy + 12.0],
                    [bar_w, 14.0],
                );
                level.i[0] = 1.0; // the level bar, a pill
                frame_items.push(level);
                // the brightness bar (dxva2), under the volume one
                let bright = monitor_brightness().unwrap_or(50) as f32 / 100.0;
                let bw = ((r[2] as f32 - 48.0) * bright).max(14.0);
                let mut blevel = GlassParams::from_config(
                    &glass_config,
                    [width as f32, height as f32],
                    [r[0] as f32 + 24.0 + bw / 2.0, cy - 12.0],
                    [bw, 14.0],
                );
                blevel.i[0] = 1.0;
                frame_items.push(blevel);
            }
            fade_slide(
                &mut frame_items,
                flyout_anim_start,
                flyout_anim_a,
                flyout_anim.eased(),
                -24.0,
            );
        }

        // the app switcher: the state store's windows, a click brings one to
        bilva::trace!("loop {loop_trace}: app switcher");
        // the front
        switch_anim.set(if SHELL.switch_open.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let switch_anim_a = switch_anim.step(frame_dt);
        if switch_anim_a > 0.01 {
            let switch_anim_start = frame_items.len();
            if SHELL.switch_open.load(Ordering::SeqCst) {
                let wins: Vec<(isize, String)> = SHELL.state
                    .lock()
                    .ok()
                    .and_then(|g| {
                        g.as_ref().map(|st| {
                            st.windows
                                .iter()
                                .take(8)
                                .map(|w| (w.hwnd, w.title.clone()))
                                .collect::<Vec<_>>()
                        })
                    })
                    .unwrap_or_default();
                if let Ok(mut list) = SHELL.switch_list.lock() {
                    *list = wins.iter().map(|(h, _)| *h).collect();
                }
                if !wins.is_empty() {
                    let n = wins.len();
                    let card_w = 420i32;
                    let card_h = 16 + 44 * n as i32;
                    let card_rect = [
                        (width as i32 - card_w) / 2,
                        (height as i32 - card_h) / 2,
                        card_w,
                        card_h,
                    ];
                    let mut card = GlassParams::from_config(
                        &surf.panel,
                        [width as f32, height as f32],
                        [
                            card_rect[0] as f32 + card_w as f32 / 2.0,
                            card_rect[1] as f32 + card_h as f32 / 2.0,
                        ],
                        [card_w as f32, card_h as f32],
                    );
                    card.k[2] = 2.0; // the kit layer: a menu panel
                    frame_items.push(card);
                    let switch_rows_start = frame_items.len();
                    frame_items.extend(card_rows(
                        card_rect,
                        n,
                        &surf.row,
                        [width as f32, height as f32],
                    ));
                    flow_row_sets.push((switch_rows_start, n));
                    // each row's picture, captured once when the switcher opens
                    if !switch_captured {
                        switch_captured = true;
                        let mut shots = 0;
                        for (i, (hwnd, _)) in wins.iter().take(8).enumerate() {
                            if let Some(rgba) = capture_window_thumbnail(*hwnd as Hwnd) {
                                glass.set_thumbnail(i as u32, 512, 288, &rgba);
                                shots += 1;
                            }
                        }
                        println!("[shell] app switcher: {shots} thumbnail(s) captured");
                    }
                    let hovered = SHELL.switch_hover.load(Ordering::SeqCst);
                    if hovered < n {
                        if let Some(row) = frame_items.get_mut(switch_rows_start + hovered) {
                            row.j[0] = 0.55 * hover_a;
                        }
                    }
                    let sel = SHELL.switch_sel.load(Ordering::SeqCst);
                    if sel < n {
                        if let Some(row) = frame_items.get_mut(switch_rows_start + sel) {
                            row.j[0] = row.j[0].max(0.55);
                        }
                    }
                    for i in 0..n {
                        let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
                        // a 16:9 preview chip from the thumbnail array (the
                        // thumbnails are 512x288: a square chip squashed them)
                        let mut chip = GlassParams::from_config(
                            &glass_config,
                            [width as f32, height as f32],
                            [card_rect[0] as f32 + 24.0 + 22.0, cy],
                            [44.0, 25.0],
                        );
                        chip.k[1] = (i + 1) as f32; // the thumbnail layer
                        frame_items.push(chip);
                        frame_items.push(atlas_text_item(
                            &glass_config,
                            [width as f32, height as f32],
                            [card_rect[0] as f32 + 24.0 + 44.0 + 10.0 + 60.0, cy],
                            [120.0, 30.0],
                            19 + i,
                        ));
                    }
                    if let Ok(list) = SHELL.switch_hwnds.lock() {
                        for (i, h) in list.iter().enumerate().take(n) {
                            let h = *h as Hwnd;
                            if h.is_null() {
                                continue;
                            }
                            let y = card_rect[1] + 16 + 44 * i as i32;
                            unsafe {
                                SetWindowPos(
                                    h,
                                    HWND_TOPMOST,
                                    card_rect[0] + 8,
                                    y,
                                    card_w - 16,
                                    36,
                                    SWP_NOACTIVATE,
                                );
                                ShowWindowAsync(h, SW_SHOWNOACTIVATE);
                            }
                        }
                    }
                }
            }
            fade_slide(
                &mut frame_items,
                switch_anim_start,
                switch_anim_a,
                switch_anim.eased(),
                -24.0,
            );
        } else if let Ok(list) = SHELL.switch_hwnds.lock() {
            for h in list.iter() {
                unsafe { ShowWindowAsync(*h as Hwnd, SW_HIDE) };
            }
        }
        let switch_clicked = SHELL.switch_click.swap(usize::MAX, Ordering::SeqCst);
        if switch_clicked != usize::MAX {
            if let Ok(list) = SHELL.switch_list.lock() {
                if let Some(hwnd) = list.get(switch_clicked).copied() {
                    if hwnd != 0 {
                        unsafe { SetForegroundWindow(hwnd as Hwnd) };
                        println!("[shell] app switcher: switched to {hwnd:#x}");
                    }
                }
            }
            SHELL.switch_open.store(false, Ordering::SeqCst);
        }

        // the tray card: the icon texts ITrayNotify reported, one row each
        bilva::trace!("loop {loop_trace}: tray card");
        tray_anim.set(if SHELL.tray_open.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let tray_anim_a = tray_anim.step(frame_dt);
        if tray_anim_a > 0.01 {
            let tray_anim_start = frame_items.len();
            if SHELL.tray_open.load(Ordering::SeqCst) {
                let n = SHELL.tray_icons.lock().map(|v| v.len()).unwrap_or(0).min(8);
                if n > 0 && !tray_captured {
                    tray_captured = true;
                    let mut shots = 0;
                    if let Ok(hicons) = SHELL.tray_hicons.lock() {
                        for (i, hicon) in hicons.iter().take(8).enumerate() {
                            if let Some(rgba) = icon_rgba(*hicon) {
                                glass.set_thumbnail(i as u32, 512, 288, &rgba);
                                shots += 1;
                            }
                        }
                    }
                    println!("[shell] tray card: {shots} icon(s) drawn");
                }
                if n > 0 {
                    let card_w = 300i32;
                    let card_h = 16 + 44 * n as i32;
                    let card_rect = [width as i32 - card_w - 20, tray_top, card_w, card_h];
                    let mut card = GlassParams::from_config(
                        &surf.panel,
                        [width as f32, height as f32],
                        [
                            card_rect[0] as f32 + card_w as f32 / 2.0,
                            card_rect[1] as f32 + card_h as f32 / 2.0,
                        ],
                        [card_w as f32, card_h as f32],
                    );
                    card.k[2] = 2.0; // the kit layer: a menu
                    frame_items.push(card);
                    let tray_rows_start = frame_items.len();
                    frame_items.extend(card_rows(
                        card_rect,
                        n,
                        &surf.row,
                        [width as f32, height as f32],
                    ));
                    flow_row_sets.push((tray_rows_start, n));
                    for i in 0..n {
                        let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
                        // the icon itself, a 24 px chip from the thumbnail array
                        let mut chip = GlassParams::from_config(
                            &glass_config,
                            [width as f32, height as f32],
                            [card_rect[0] as f32 + 24.0 + 12.0, cy],
                            [24.0, 24.0],
                        );
                        chip.k[1] = (i + 1) as f32; // the thumbnail layer
                        frame_items.push(chip);
                        frame_items.push(atlas_text_item(
                            &glass_config,
                            [width as f32, height as f32],
                            [card_rect[0] as f32 + 24.0 + 24.0 + 10.0 + 60.0, cy],
                            [120.0, 30.0],
                            30 + i,
                        ));
                    }
                } else {
                    // no tray icons reported: say so instead of drawing nothing
                    let card_w = 300i32;
                    let card_h = 56i32;
                    let card_rect = [width as i32 - card_w - 20, tray_top, card_w, card_h];
                    let mut card = GlassParams::from_config(
                        &surf.panel,
                        [width as f32, height as f32],
                        [
                            card_rect[0] as f32 + card_w as f32 / 2.0,
                            card_rect[1] as f32 + card_h as f32 / 2.0,
                        ],
                        [card_w as f32, card_h as f32],
                    );
                    card.k[2] = 2.0; // the kit layer: a menu
                    frame_items.push(card);
                    let msg = "no tray icons";
                    let mw = text_width(msg, 120.0, LABEL_PX);
                    frame_items.push(atlas_text_item(
                        &glass_config,
                        [width as f32, height as f32],
                        [
                            card_rect[0] as f32 + card_w as f32 / 2.0 - mw / 2.0 + 60.0,
                            card_rect[1] as f32 + card_h as f32 / 2.0,
                        ],
                        [120.0, 30.0],
                        43,
                    ));
                }
            }
            fade_slide(&mut frame_items, tray_anim_start, tray_anim_a, tray_anim.eased(), 12.0);
        }

        start_anim.set(if SHELL.start_open.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let start_anim_a = start_anim.step(frame_dt);
        if start_anim_a > 0.01 {
            let start_anim_start = frame_items.len();
            if SHELL.start_open.load(Ordering::SeqCst) {
                // the start menu: a card with a row per app
                let start_h = 16 + 44 * APPS.len() as i32;
                let card_rect = [24, height as i32 - 40 - start_h, 420, start_h];
                let mut card = GlassParams::from_config(
                    &surf.panel,
                    [width as f32, height as f32],
                    [
                        card_rect[0] as f32 + card_rect[2] as f32 / 2.0,
                        card_rect[1] as f32 + card_rect[3] as f32 / 2.0,
                    ],
                    [card_rect[2] as f32, card_rect[3] as f32],
                );
                card.k[2] = 2.0; // the kit layer: a menu
                frame_items.push(card);
                let start_rows_start = frame_items.len();
                frame_items.extend(card_rows(
                    card_rect,
                    APPS.len(),
                    &surf.row,
                    [width as f32, height as f32],
                ));
                flow_row_sets.push((start_rows_start, APPS.len()));
                // the hover highlight: the row under the pointer lights up
                let hovered = SHELL.start_hover.load(Ordering::SeqCst);
                if hovered < APPS.len() {
                    if let Some(row) = frame_items.get_mut(start_rows_start + hovered) {
                        row.j[0] = 0.55 * hover_a; // the press light, fading in
                    }
                }
                // the arrow-key selection is steady, like the search selection
                let sel = SHELL.start_sel.load(Ordering::SeqCst);
                if sel < APPS.len() {
                    if let Some(row) = frame_items.get_mut(start_rows_start + sel) {
                        row.j[0] = row.j[0].max(0.55);
                    }
                }
                // the app names, one atlas row each (rows 1..=6)
                for i in 0..APPS.len().min(6) {
                    let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
                    frame_items.push(atlas_text_item(
                        &glass_config,
                        [width as f32, height as f32],
                        [card_rect[0] as f32 + 24.0 + 60.0, cy],
                        [120.0, 30.0],
                        1 + i,
                    ));
                }
            }
            fade_slide(
                &mut frame_items,
                start_anim_start,
                start_anim_a,
                start_anim.eased(),
                -24.0,
            );
        }

        // PC Settings: the glass numbers as rows; a click steps the value and
        // writes bilva.toml
        settings_anim.set(if SHELL.settings_open.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let settings_anim_a = settings_anim.step(frame_dt);
        if settings_anim_a > 0.01 {
            let settings_anim_start = frame_items.len();
            if SHELL.settings_open.load(Ordering::SeqCst) {
                let card_rect = [width as i32 - 20 - 440, settings_top, 440, settings_h];
                let mut card = GlassParams::from_config(
                    &surf.panel,
                    [width as f32, height as f32],
                    [
                        card_rect[0] as f32 + card_rect[2] as f32 / 2.0,
                        card_rect[1] as f32 + card_rect[3] as f32 / 2.0,
                    ],
                    [card_rect[2] as f32, card_rect[3] as f32],
                );
                card.k[2] = 2.0; // the kit layer: a menu
                frame_items.push(card);
                let settings_rows_start = frame_items.len();
                frame_items.extend(card_rows(
                    card_rect,
                    SETTINGS_ROWS.len(),
                    &surf.row,
                    [width as f32, height as f32],
                ));
                flow_row_sets.push((settings_rows_start, SETTINGS_ROWS.len()));
                let hovered = SHELL.settings_hover.load(Ordering::SeqCst);
                if hovered < SETTINGS_ROWS.len() {
                    if let Some(row) = frame_items.get_mut(settings_rows_start + hovered) {
                        row.j[0] = 0.55 * hover_a;
                    }
                }
                let sel = SHELL.settings_sel.load(Ordering::SeqCst);
                if sel < SETTINGS_ROWS.len() {
                    if let Some(row) = frame_items.get_mut(settings_rows_start + sel) {
                        row.j[0] = row.j[0].max(0.55);
                    }
                }
                for i in 0..SETTINGS_ROWS.len() {
                    let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
                    frame_items.push(atlas_text_item(
                        &glass_config,
                        [width as f32, height as f32],
                        [card_rect[0] as f32 + 24.0 + 60.0, cy],
                        [120.0, 30.0],
                        7 + i,
                    ));
                }
                if let Ok(list) = SHELL.settings_hwnds.lock() {
                    for (i, h) in list.iter().enumerate() {
                        let h = *h as Hwnd;
                        if h.is_null() {
                            continue;
                        }
                        let y = card_rect[1] + 16 + 44 * i as i32;
                        unsafe {
                            SetWindowPos(
                                h,
                                HWND_TOPMOST,
                                card_rect[0] + 8,
                                y,
                                card_rect[2] - 16,
                                36,
                                SWP_NOACTIVATE,
                            );
                            ShowWindowAsync(h, SW_SHOWNOACTIVATE);
                        }
                    }
                }
            }
            fade_slide(
                &mut frame_items,
                settings_anim_start,
                settings_anim_a,
                settings_anim.eased(),
                -24.0,
            );
        } else if let Ok(list) = SHELL.settings_hwnds.lock() {
            for h in list.iter() {
                unsafe { ShowWindowAsync(*h as Hwnd, SW_HIDE) };
            }
        }
        let settings_reset_row = SHELL.settings_rclick.swap(usize::MAX, Ordering::SeqCst);
        if settings_reset_row < SETTINGS_ROWS.len() {
            let line = settings_reset(&mut glass_config, settings_reset_row);
            println!("[shell] settings: {line}");
            save_config(&glass_config);
        }
        let settings_clicked = SHELL.settings_click.swap(usize::MAX, Ordering::SeqCst);
        if settings_clicked != usize::MAX && settings_clicked < SETTINGS_ROWS.len() {
            let line = settings_step(&mut glass_config, settings_clicked);
            println!("[shell] settings: {line}");
            save_config(&glass_config);
        }
        files_anim.set(if SHELL.files_open.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let files_anim_a = files_anim.step(frame_dt);
        if files_anim_a > 0.01 {
            let files_anim_start = frame_items.len();
            if SHELL.files_open.load(Ordering::SeqCst) {
                // the file panel: the current directory, one row per entry
                let cur_dir = SHELL.file_dir.lock().map(|d| d.clone()).unwrap_or_default();
                // the listing is cached: re-read when the folder or the sort
                // column changes, or every 2 s (review 2 optimisation)
                let sort_key = SHELL.file_sort.load(Ordering::SeqCst);
                let stale = match &dir_cache {
                    Some((d, k, t, _)) => {
                        *d != cur_dir || *k != sort_key || t.elapsed() >= Duration::from_secs(2)
                    }
                    None => true,
                };
                if stale {
                    dir_cache = Some((
                        cur_dir.clone(),
                        sort_key,
                        std::time::Instant::now(),
                        dir_entries(&cur_dir),
                    ));
                }
                let entries = &dir_cache
                    .as_ref()
                    .map(|c| &c.3)
                    .cloned()
                    .unwrap_or_default();
                let n = entries.len().min(10);
                let card_rect = [width as i32 - 20 - 420, files_top, 420, 40 + 44 * n as i32];
                let mut card = GlassParams::from_config(
                    &surf.panel,
                    [width as f32, height as f32],
                    [
                        card_rect[0] as f32 + card_rect[2] as f32 / 2.0,
                        card_rect[1] as f32 + card_rect[3] as f32 / 2.0,
                    ],
                    [card_rect[2] as f32, card_rect[3] as f32],
                );
                card.k[2] = 2.0; // the kit layer: a menu panel
                frame_items.push(card);
                frame_items.extend(card_rows(
                    card_rect,
                    n,
                    &surf.row,
                    [width as f32, height as f32],
                ));
                // the entry names, one atlas row each (rows 44..=53)
                for i in 0..n {
                    let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
                    frame_items.push(atlas_text_item(
                        &glass_config,
                        [width as f32, height as f32],
                        [card_rect[0] as f32 + 24.0 + 60.0, cy],
                        [120.0, 30.0],
                        44 + i,
                    ));
                }
            }
            fade_slide(
                &mut frame_items,
                files_anim_start,
                files_anim_a,
                files_anim.eased(),
                -24.0,
            );
        }

        if !SHELL.overview_open.load(Ordering::SeqCst) {
            overview_captured = false;
        }
        if !SHELL.switch_open.load(Ordering::SeqCst) {
            switch_captured = false;
        }
        if !SHELL.tray_open.load(Ordering::SeqCst) {
            tray_captured = false;
        }
        overview_anim.set(if SHELL.overview_open.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let overview_anim_a = overview_anim.step(frame_dt);
        if overview_anim_a > 0.01 {
            let overview_anim_start = frame_items.len();
            if SHELL.overview_open.load(Ordering::SeqCst) {
                let mut own: Vec<Hwnd> = vec![hwnd, element, notify_el, search_input, selector];
                own.extend(dock_elements.iter().copied());
                own.extend(start_elements.iter().copied());
                let win_list: Vec<(isize, bilva::overview::WindowPreview)> = SHELL.state
                    .lock()
                    .ok()
                    .and_then(|g| {
                        g.as_ref().map(|st| {
                            st.windows
                                .iter()
                                .filter(|w| !own.iter().any(|o| *o as isize == w.hwnd))
                                .map(|w| {
                                    (
                                        w.hwnd,
                                        bilva::overview::WindowPreview {
                                            title: w.title.clone(),
                                            rect: [w.rect[0], w.rect[1], w.width(), w.height()],
                                        },
                                    )
                                })
                                .collect()
                        })
                    })
                    .unwrap_or_default();
                // capture each window's picture once, when the overview opens
                if !overview_captured {
                    overview_captured = true;
                    let mut shots = 0;
                    for (i, (hwnd, _)) in win_list.iter().take(8).enumerate() {
                        if let Some(rgba) = capture_window_thumbnail(*hwnd as Hwnd) {
                            glass.set_thumbnail(i as u32, 512, 288, &rgba);
                            shots += 1;
                        }
                    }
                    println!("[shell] overview: {shots} thumbnail(s) captured");
                }
                let previews: Vec<bilva::overview::WindowPreview> =
                    win_list.iter().map(|(_, p)| p.clone()).collect();
                let area = [80, 120, width as i32 - 160, height as i32 - 240];
                for (i, tile) in bilva::overview::grid_layout(&previews, area, 24)
                    .into_iter()
                    .enumerate()
                {
                    let mut t = GlassParams::from_config(
                        &glass_config,
                        [width as f32, height as f32],
                        [
                            tile.rect[0] as f32 + tile.rect[2] as f32 / 2.0,
                            tile.rect[1] as f32 + tile.rect[3] as f32 / 2.0,
                        ],
                        [tile.rect[2] as f32, tile.rect[3] as f32],
                    );
                    t.e[1] = 16.0;
                    if i < 8 {
                        t.k[1] = (i + 1) as f32; // the thumbnail layer
                    }
                    frame_items.push(t);
                }
            }
            fade_slide(
                &mut frame_items,
                overview_anim_start,
                overview_anim_a,
                overview_anim.eased(),
                -24.0,
            );
        }

        frame_items.extend(notification_items(
            &notifications,
            width as f32,
            height as f32,
            &glass_config,
            &surf,
        ));
        // the pull: the bubble's shadow melts down into the panel
        let pull = SHELL.notify_pull.load(Ordering::SeqCst);
        if pull > 0 {
            let card_w = 340.0f32;
            let card_h = 24.0 + 64.0 * notifications.items.len().max(1) as f32;
            let mut pull_item = GlassParams::from_config(
                &glass_config,
                [width as f32, height as f32],
                [width as f32 - 190.0, 64.0 + card_h / 2.0],
                [card_w, card_h],
            );
            pull_item.i[0] = 7.0; // the pull shape (PSPull)
            pull_item.i[3] = 16.0; // the melt radius
            pull_item.j[0] = 0.0; // the thread x
            pull_item.j[1] = pull as f32; // the pull distance
            frame_items.push(pull_item);
        }

        let dock_wallpaper = SHELL.wallpaper_counter.load(Ordering::SeqCst) != 0 || wallpaper_ready;
        let pressed_slot = SHELL.dock_pressed.load(Ordering::SeqCst);
        let dock_start = frame_items.len();
        frame_items.extend(dock_laid.iter().enumerate().zip(dock.iter()).map(
            |((slot, &(cx, scale)), item)| {
                let size = item.width * scale;
                let mut p = GlassParams::from_config(
                    &surf.tile,
                    [width as f32, height as f32],
                    [width as f32 / 2.0 + cx, height as f32 - 80.0],
                    [size, size],
                );
                p.e[1] = size * 0.28; // a rounded square, not a circle
                p.k[2] = 1.0; // the kit layer: the dock
                if dock_wallpaper {
                    p.k[0] = 1.0; // refract the live wallpaper, not the capture
                }
                if slot == pressed_slot {
                    // the pressed look: the shader's press light (uJ.x)
                    p.j[0] = 1.0;
                    p.j[1] = 0.0;
                    p.j[2] = 0.0;
                    p.j[3] = size * 0.6;
                }
                p
            },
        ));


        // the app icons on the dock chips: thumbnail layers 9..=14
        for (slot, &(cx, scale)) in dock_laid.iter().enumerate() {
            let size = dock[slot].width * scale * shell_config.dock_icon_scale;
            let mut icon_item = GlassParams::from_config(
                &glass_config,
                [width as f32, height as f32],
                [width as f32 / 2.0 + cx, height as f32 - 80.0],
                [size, size],
            );
            icon_item.k[1] = (10 + slot) as f32; // the thumbnail layer (9 + slot) + 1
            frame_items.push(icon_item);
        }

        // running indicator: a small dot under each dock icon whose app has a
        // window right now (the state store, kept fresh by the window events)
        let running: Vec<String> = SHELL.state
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|st| st.running_apps()))
            .unwrap_or_default();
        for (slot, &(cx, scale)) in dock_laid.iter().enumerate() {
            let exe = dock_exe.get(slot).copied().unwrap_or("");
            let app = exe
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(exe)
                .trim_end_matches(".exe")
                .to_lowercase();
            if app.is_empty() || !running.iter().any(|r| r.to_lowercase() == app) {
                continue;
            }
            let size = dock[slot].width * scale;
            // a minimised window gets a smaller dot (IsIconic)
            let iconic = SHELL.state
                .lock()
                .ok()
                .and_then(|g| {
                    g.as_ref().map(|st| {
                        st.windows
                            .iter()
                            .any(|w| w.app.to_lowercase() == app && window_flags(w.hwnd as Hwnd).0)
                    })
                })
                .unwrap_or(false);
            let d = if iconic { 6.0 } else { 8.0 };
            let mut dot = GlassParams::from_config(
                &glass_config,
                [width as f32, height as f32],
                [
                    width as f32 / 2.0 + cx,
                    height as f32 - 80.0 + size * 0.5 + 9.0,
                ],
                [d, d],
            );
            dot.i[0] = 1.0; // a pill
            frame_items.push(dot);
        }

        // the dock's right-click menu: a card above the icon with two rows
        if let Ok(until) = SHELL.dock_menu_until.lock() {
            if let Some(t) = *until {
                if std::time::Instant::now() >= t {
                    SHELL.dock_menu.store(usize::MAX, Ordering::SeqCst);
                }
            }
        }
        let menu_slot = SHELL.dock_menu.load(Ordering::SeqCst);
        dock_menu_anim.set(if menu_slot != usize::MAX { 1.0 } else { 0.0 });
        let dock_menu_a = dock_menu_anim.step(frame_dt);
        if dock_menu_a > 0.01
            && menu_slot != usize::MAX
            && menu_slot < dock_laid.len()
            && menu_slot < dock.len()
        {
            let dock_menu_start = frame_items.len();
            let (cx, scale) = dock_laid[menu_slot];
            let size = dock[menu_slot].width * scale;
            let card_w = 220i32;
            let card_h = 16 + 44 * DOCK_MENU_ROWS.len() as i32;
            let centre_x = width as f32 / 2.0 + cx;
            let card_x = (centre_x - card_w as f32 / 2.0) as i32;
            let card_y = (height as f32 - 80.0 - size / 2.0 - 12.0 - card_h as f32) as i32;
            let card_rect = [card_x, card_y, card_w, card_h];
            let mut card = GlassParams::from_config(
                &surf.panel,
                [width as f32, height as f32],
                [
                    card_x as f32 + card_w as f32 / 2.0,
                    card_y as f32 + card_h as f32 / 2.0,
                ],
                [card_w as f32, card_h as f32],
            );
            card.k[2] = 2.0; // the kit layer: a menu panel
            frame_items.push(card);
            let dock_menu_rows_start = frame_items.len();
            frame_items.extend(card_rows(
                card_rect,
                DOCK_MENU_ROWS.len(),
                &surf.row,
                [width as f32, height as f32],
            ));
            flow_row_sets.push((dock_menu_rows_start, DOCK_MENU_ROWS.len()));
            let hovered = SHELL.dock_menu_hover.load(Ordering::SeqCst);
            if hovered < DOCK_MENU_ROWS.len() {
                if let Some(row) = frame_items.get_mut(dock_menu_rows_start + hovered) {
                    row.j[0] = 0.55 * hover_a;
                }
            }
            for i in 0..DOCK_MENU_ROWS.len() {
                let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
                frame_items.push(atlas_text_item(
                    &glass_config,
                    [width as f32, height as f32],
                    [card_rect[0] as f32 + 24.0 + 60.0, cy],
                    [120.0, 30.0],
                    17 + i,
                ));
            }
            if let Ok(list) = SHELL.dock_menu_hwnds.lock() {
                for (i, h) in list.iter().enumerate() {
                    let h = *h as Hwnd;
                    if h.is_null() {
                        continue;
                    }
                    let y = card_y + 16 + 44 * i as i32;
                    unsafe {
                        SetWindowPos(
                            h,
                            HWND_TOPMOST,
                            card_x + 8,
                            y,
                            card_w - 16,
                            40,
                            SWP_NOACTIVATE,
                        );
                        ShowWindow(h, SW_SHOWNOACTIVATE);
                    }
                }
            }
            fade_slide(
                &mut frame_items,
                dock_menu_start,
                dock_menu_a,
                dock_menu_anim.eased(),
                12.0,
            );
        } else if let Ok(list) = SHELL.dock_menu_hwnds.lock() {
            for h in list.iter() {
                unsafe { ShowWindow(*h as Hwnd, SW_HIDE) };
            }
        }

        // a row of the dock menu was clicked
        // right-click on a start menu row: hide that app from the dock
        let rclicked = SHELL.start_rclick.swap(usize::MAX, Ordering::SeqCst);
        if rclicked < APPS.len() {
            let (name, exe) = APPS[rclicked];
            if let Some(slot) = dock_exe.iter().position(|e| *e == exe) {
                if let Ok(mut order) = SHELL.dock_order.lock() {
                    if slot < order.len() {
                        order.remove(slot);
                    }
                }
                dock.remove(slot);
                dock_exe.remove(slot);
                println!("[shell] start menu: {name} hidden from the dock");
            } else {
                println!("[shell] start menu: {name} is not in the dock");
            }
        }

        let row_clicked = SHELL.dock_menu_click.swap(usize::MAX, Ordering::SeqCst);
        if row_clicked != usize::MAX {
            let slot = SHELL.dock_menu.load(Ordering::SeqCst);
            if slot != usize::MAX && slot < dock.len() {
                let name = dock[slot].name.clone();
                let exe = dock_exe.get(slot).copied().unwrap_or("");
                let app = exe
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(exe)
                    .trim_end_matches(".exe")
                    .to_lowercase();
                if row_clicked == 0 {
                    // close every window of that app
                    let mut closed = 0;
                    if let Ok(g) = SHELL.state.lock() {
                        if let Some(st) = g.as_ref() {
                            for w in st.windows.iter() {
                                if !app.is_empty() && w.app.to_lowercase() == app {
                                    unsafe { PostMessageW(w.hwnd as Hwnd, WM_CLOSE, 0, 0) };
                                    closed += 1;
                                }
                            }
                        }
                    }
                    println!("[shell] dock menu: closed {closed} window(s) of {name}");
                } else {
                    // hide from the dock: the order, the dock list and the exe
                    // list all shrink together
                    if let Ok(mut order) = SHELL.dock_order.lock() {
                        if slot < order.len() {
                            order.remove(slot);
                        }
                    }
                    if slot < dock.len() {
                        dock.remove(slot);
                    }
                    if slot < dock_exe.len() {
                        dock_exe.remove(slot);
                    }
                    println!("[shell] dock menu: {name} hidden from the dock");
                }
            }
            SHELL.dock_menu.store(usize::MAX, Ordering::SeqCst);
        }

        if performance_mode {
        bilva::trace!("loop {loop_trace}: performance mode");
            // u.k.w = 1: the shader's 8-tap performance path
            for p in frame_items.iter_mut() {
                p.k[3] = 1.0;
            }
        }

        // the lock screen: a full-screen card with the clock
        bilva::trace!("loop {loop_trace}: lock screen");
        lock_anim.set(if SHELL.lock_open.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let lock_anim_a = lock_anim.step(frame_dt);
        if lock_anim_a > 0.01 {
            let lock_anim_start = frame_items.len();
            if SHELL.lock_open.load(Ordering::SeqCst) {
                let mut card = GlassParams::from_config(
                    &surf.panel,
                    [width as f32, height as f32],
                    [width as f32 / 2.0, height as f32 / 2.0],
                    [width as f32, height as f32],
                );
                card.e[1] = 0.0; // square: it covers the screen
                card.k[2] = 3.0; // the kit layer: a dark window (nearly solid)
                frame_items.push(card);
                frame_items.push(atlas_text_item(
                    &glass_config,
                    [width as f32, height as f32],
                    [width as f32 / 2.0, height as f32 / 2.0],
                    [320.0, 80.0],
                    27,
                ));
            }
            fade_slide(
                &mut frame_items,
                lock_anim_start,
                lock_anim_a,
                lock_anim.eased(),
                -24.0,
            );
        }

        // the magnifier: a lens at the pointer (shape 5, zoom 2.5)
        if SHELL.loupe_open.load(Ordering::SeqCst) {
            let mut pt = Point { x: 0, y: 0 };
            unsafe { GetCursorPos(&mut pt) };
            let mut lens = GlassParams::from_config(
                &glass_config,
                [width as f32, height as f32],
                [pt.x as f32, pt.y as f32],
                [240.0, 240.0],
            );
            lens.i[0] = 5.0; // the loupe shape
            lens.i[3] = 2.5; // the zoom
            frame_items.push(lens);
        }

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let draw_start = std::time::Instant::now();
        // the liquid merge: every dock pill flows into its neighbours, so the
        // seam between two touching icons disappears (FlowSd / FlowOwn)
        // sized to every item now that all of them are pushed
        let mut dock_flows: Vec<FlowParams> = vec![FlowParams::default(); frame_items.len()];
        for i in 0..dock_laid.len().min(12) {
            let (cx, _) = dock_laid[i];
            // k = 10 css px
            let mut f = FlowParams {
                n: [0.0, 10.0, i as f32, 0.0],
                ..Default::default()
            };
            let mut count = 0usize;
            for j in 0..dock_laid.len() {
                if j == i || count >= 12 {
                    continue;
                }
                let (cxj, sj) = dock_laid[j];
                let size_j = dock[j].width * sj;
                f.a[count] = [cxj - cx, 0.0, size_j / 2.0, size_j / 2.0];
                f.b[count] = [size_j / 2.0, 1.0, j as f32, 0.0];
                count += 1;
            }
            f.n[0] = count as f32;
            dock_flows[dock_start + i] = f;
        }

        // the card rows flow into each other the same way (k = 6 css px)
        for &(rows_start, rows_count) in &flow_row_sets {
            if rows_start + rows_count > frame_items.len() || rows_count == 0 {
                continue;
            }
            let rows: Vec<GlassParams> = frame_items[rows_start..rows_start + rows_count].to_vec();
            for (i, row) in rows.iter().enumerate() {
                let mut f = FlowParams {
                    n: [0.0, 6.0, i as f32, 0.0],
                    ..Default::default()
                };
                let mut count = 0usize;
                for (j, other) in rows.iter().enumerate() {
                    if j == i || count >= 12 {
                        continue;
                    }
                    f.a[count] = [
                        other.a[2] - row.a[2],
                        other.a[3] - row.a[3],
                        other.b[0] / 2.0,
                        other.b[1] / 2.0,
                    ];
                    f.b[count] = [other.b[1] / 2.0, 1.0, j as f32, 0.0];
                    count += 1;
                }
                f.n[0] = count as f32;
                dock_flows[rows_start + i] = f;
            }
        }

        glass.draw_items_flow_to(&view, &frame_items, Some(&dock_flows), true);
        queue.present(frame);
        // every other monitor: the same items in its own local pixels (the
        // flows are offsets, so they carry over unchanged)
        for (mon, _h2, surf2, cfg2, r2) in extra.iter_mut() {
            let f2 = match surf2.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(t)
                | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                _ => continue,
            };
            let items2: Vec<GlassParams> = frame_items
                .iter()
                .map(|it| item_on_monitor(it, *mon))
                .collect();
            let v2 = f2
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            let _ = cfg2;
            r2.draw_items_flow_to(&v2, &items2, Some(&dock_flows), true);
            queue.present(f2);
        }
        // per-part frame time (like BubuOS's log lines): glass draw, then the
        // rest of the loop
        frame_draw_ms += draw_start.elapsed().as_secs_f64() * 1000.0;
        frame_count += 1;
        if frame_profile.elapsed().as_secs_f64() >= 30.0 {
            let secs = frame_profile.elapsed().as_secs_f64();
            println!(
                "[shell] {:.1} fps, glass draw {:.2} ms/frame, {} items, idle {}s",
                frame_count as f64 / secs,
                frame_draw_ms / frame_count as f64,
                frame_items.len(),
                idle_seconds()
            );
            frame_profile = std::time::Instant::now();
            frame_count = 0;
            frame_draw_ms = 0.0;
        }
        last_items = frame_items.clone();

        // the frame cap: 30 fps on the performance path, 60 otherwise
        let frame_ms = 1000 / bilva::quality::frame_cap(quality) as u64;
        std::thread::sleep(Duration::from_millis(frame_ms));
    }

    remove_appbar(hwnd);
    println!("[shell] menu bar app bar removed");
    if !taskbar.is_null() && !keep_taskbar {
        unsafe { ShowWindow(taskbar, SW_SHOW) };
        println!("[shell] taskbar shown again");
    }
    unsafe {
        WTSUnRegisterSessionNotification(hwnd);
        if !power_notify.is_null() {
            UnregisterPowerSettingNotification(power_notify);
        }
    }

    // save the window placements for the next start
    {
        let mut ps = bilva::placement::Placements::new();
        if let Ok(g) = SHELL.state.lock() {
            if let Some(st) = g.as_ref() {
                for w in st.windows.iter() {
                    if w.title.is_empty() || w.hwnd as Hwnd == hwnd {
                        continue;
                    }
                    ps.set(
                        &w.title,
                        bilva::placement::Placement {
                            x: w.rect[0],
                            y: w.rect[1],
                            w: w.width(),
                            h: w.height(),
                            maximised: false,
                        },
                    );
                }
            }
        }
        match std::fs::write("placements.txt", ps.to_text()) {
            Ok(()) => println!("[shell] placements saved ({} windows)", ps.len()),
            Err(e) => println!("[shell] placements not saved: {e}"),
        }
    }

    // save the dock order for the next start
    if let Ok(order) = SHELL.dock_order.lock() {
        let text: String = order.iter().map(|i| format!("{i}\n")).collect();
        match std::fs::write("dock.txt", text) {
            Ok(()) => println!("[shell] dock order saved to dock.txt"),
            Err(e) => println!("[shell] dock order not saved: {e}"),
        }
    }

    // save the widget position for the next start
    widgets_now[0].x = widget_pos[0];
    widgets_now[0].y = widget_pos[1];
    match std::fs::write(widget_path, bilva::widgets::to_toml(&widgets_now)) {
        Ok(()) => println!("[shell] widgets saved to widgets.toml"),
        Err(e) => println!("[shell] widgets not saved: {e}"),
    }

    let hook = SHELL.osd_hook.load(Ordering::SeqCst);
    if hook != 0 {
        unsafe { UnhookWinEvent(hook) };
    }
    unsafe { DestroyWindow(hwnd) };
}
