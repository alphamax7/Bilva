//! The glass item builders: the always-drawn list, the notification card, the
//! card rows, the dock/glass rectangles and the per-monitor translation.

use super::*;

pub(crate) unsafe extern "system" fn collect_monitor(
    monitor: isize,
    _hdc: isize,
    _clip: *mut Rect,
    lparam: isize,
) -> i32 {
    let out = &mut *(lparam as *mut Vec<Rect>);
    let mut info = MonitorInfo {
        cb_size: std::mem::size_of::<MonitorInfo>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut info) != 0 {
        if info.flags & 1 != 0 {
            out.insert(0, info.monitor); // the primary first
        } else {
            out.push(info.monitor);
        }
    }
    1
}

/// Every monitor's rectangle in virtual-screen pixels, the primary first.
pub(crate) fn monitor_rects() -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            collect_monitor,
            &mut out as *mut Vec<Rect> as isize,
        );
    }
    out
}

/// The same glass item in another monitor's local pixels: the centre, the clip
/// rect and the press point move by the monitor origin, and the window size
/// (`u.a.xy`, `u.c.xy`) becomes that monitor's size.
pub(crate) fn item_on_monitor(it: &GlassParams, mon: Rect) -> GlassParams {
    let (mx, my) = (mon.left as f32, mon.top as f32);
    let (mw, mh) = (
        (mon.right - mon.left) as f32,
        (mon.bottom - mon.top) as f32,
    );
    let mut p = *it;
    p.a = [mw, mh, it.a[2] - mx, it.a[3] - my];
    p.c = [mw, mh, it.c[2], it.c[3]];
    p.g = [it.g[0] - mx, it.g[1] - my, it.g[2] - mx, it.g[3] - my];
    p.h = [it.h[0] - mx, it.h[1] - my, it.h[2], it.h[3]];
    p
}

/// The screen rectangles the glass items cover, grown by `margin` (their
/// shadows), as (left, top, right, bottom) — the capture skips these.
pub(crate) fn glass_rects(items: &[GlassParams], margin: i32) -> Vec<(i32, i32, i32, i32)> {
    items
        .iter()
        .map(|p| {
            let half_w = p.b[0] * 0.5;
            let half_h = p.b[1] * 0.5;
            let m = margin as f32;
            (
                (p.a[2] - half_w - m) as i32,
                (p.a[3] - half_h - m) as i32,
                (p.a[2] + half_w + m) as i32,
                (p.a[3] + half_h + m) as i32,
            )
        })
        .collect()
}

/// The note titles the text atlas carries (rows 15..=16): the card shows no
/// more notes than it can label.
pub(crate) const NOTE_ROWS: usize = 2;

/// The notification panel: a glass card under the menu bar, one pill per
/// notification (`bilva::notifications::Panel`).
pub(crate) fn notification_items(
    panel: &bilva::notifications::Panel,
    width: f32,
    height: f32,
    glass_config: &bilva::config::GlassParams,
    surf: &SurfaceGlass,
) -> Vec<GlassParams> {
    let n = panel.items.len().min(NOTE_ROWS);
    if n == 0 {
        return Vec::new();
    }
    let row = 64.0;
    let card_w = 340.0;
    let card_h = 24.0 + row * n as f32;
    let cx = width - 190.0;
    let cy = 44.0 + 20.0 + card_h / 2.0;

    let mut card =
        GlassParams::from_config(&surf.panel, [width, height], [cx, cy], [card_w, card_h]);
    card.k[2] = 2.0; // the kit layer: a menu panel, like the other top-right cards

    let mut out = vec![card];
    for i in 0..n {
        let mut pill = GlassParams::from_config(
            &surf.row,
            [width, height],
            [cx, cy - card_h / 2.0 + 24.0 + row * (i as f32 + 0.5)],
            [card_w - 24.0, row - 12.0],
        );
        pill.i[0] = 1.0; // a pill
        out.push(pill);
        // the note's title, from the text atlas (rows 15..=16)
        out.push(atlas_text_item(
            glass_config,
            [width, height],
            [
                cx - card_w / 2.0 + 24.0 + 60.0,
                cy - card_h / 2.0 + 24.0 + row * (i as f32 + 0.5),
            ],
            [120.0, 30.0],
            15 + i,
        ));
    }
    out
}

/// One pill row per entry inside a card rect `[x, y, w, h]`.
pub(crate) fn card_rows(
    card: [i32; 4],
    n: usize,
    glass_config: &bilva::config::GlassParams,
    window: [f32; 2],
) -> Vec<GlassParams> {
    let row_h = 44.0;
    let mut out = Vec::new();
    for i in 0..n {
        let cy = card[1] as f32 + 16.0 + row_h * (i as f32 + 0.5);
        let mut p = GlassParams::from_config(
            glass_config,
            window,
            [card[0] as f32 + card[2] as f32 / 2.0, cy],
            [card[2] as f32 - 24.0, row_h - 10.0],
        );
        p.i[0] = 1.0; // a pill
        out.push(p);
    }
    out
}

/// The entries of the current directory, sorted the way `bilva::filemanager`
/// says (directories first, then by name).
pub(crate) fn dir_entries(dir: &std::path::Path) -> Vec<bilva::filemanager::Entry> {
    let mut v: Vec<bilva::filemanager::Entry> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| {
                    let md = e.metadata().ok();
                    bilva::filemanager::Entry {
                        name: e.file_name().to_string_lossy().into_owned(),
                        is_dir: md.as_ref().map(|m| m.is_dir()).unwrap_or(false),
                        size: md.map(|m| m.len()).unwrap_or(0),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let key = match SHELL.file_sort.load(Ordering::SeqCst) {
        1 => bilva::filemanager::SortKey::Size,
        2 => bilva::filemanager::SortKey::Kind,
        _ => bilva::filemanager::SortKey::Name,
    };
    bilva::filemanager::sort(&mut v, key, true);
    v
}

/// The glass each surface role draws with — the theme's `[glass.<role>]`
/// sections, each falling back to the theme's `[glass]`. The shell builds one
/// of these at start-up and every surface takes its glass from here.
#[derive(Clone)]
pub(crate) struct SurfaceGlass {
    pub panel: bilva::config::GlassParams,
    pub row: bilva::config::GlassParams,
    pub pill: bilva::config::GlassParams,
    pub tile: bilva::config::GlassParams,
    pub menubar: bilva::config::GlassParams,
    pub flyout: bilva::config::GlassParams,
}

impl SurfaceGlass {
    pub(crate) fn from_theme(theme: &bilva::config::Theme) -> Self {
        Self {
            panel: theme.surface("panel").clone(),
            row: theme.surface("row").clone(),
            pill: theme.surface("pill").clone(),
            tile: theme.surface("tile").clone(),
            menubar: theme.surface("menubar").clone(),
            flyout: theme.surface("flyout").clone(),
        }
    }
}

/// The always-drawn item list: the menu bar pill, the widget card and (when
/// the text SDF was built) the menu bar text. The early demo items (a centre
/// panel, a pill and a speech bubble) are gone — they sat over every window.
pub(crate) fn make_items(
    glass_config: &bilva::config::GlassParams,
    surf: &SurfaceGlass,
    window: [f32; 2],
    centre: [f32; 2],
    size: [f32; 2],
    has_text: bool,
    widget: [i32; 2],
) -> Vec<GlassParams> {
    let mut menu_bar = GlassParams::from_config(&surf.menubar, window, centre, size);
    menu_bar.b = [320.0, 44.0, 0.0, 0.0];
    menu_bar.a[2] = window[0] - 180.0;
    menu_bar.a[3] = 34.0;
    menu_bar.i[0] = 1.0; // a pill
    menu_bar.k[2] = 2.0; // the kit layer: a menu

    let mut items = vec![menu_bar];

    // a widget card, snapped to a 20 px grid and persisted in widgets.toml
    let (wx, wy) = bilva::widgets::snap(
        widget[0],
        widget[1],
        20,
        [window[0] as i32, window[1] as i32],
        [220, 140],
    );
    let mut widget = GlassParams::from_config(
        &surf.panel,
        window,
        [wx as f32 + 110.0, wy as f32 + 70.0],
        [220.0, 140.0],
    );
    widget.e[1] = 20.0;
    widget.k[2] = 2.0; // the kit layer: a menu panel
    items.push(widget);

    if has_text {
        // the menu bar text: top left, right of the app icon
        // the SDF row is 512 x 128 (4:1): the box is 144 x 36 and the text
        // starts 8 px right of the 22 px app icon at 24 px
        let mut text_item = GlassParams::from_config(glass_config, window, centre, size);
        text_item.b = [144.0, 36.0, 0.0, 0.0];
        text_item.a[2] = 24.0 + 24.0 + 8.0 + 72.0;
        text_item.a[3] = 34.0;
        text_item.i[0] = 2.0; // the text shape
        text_item.j[0] = 144.0 / 512.0; // css px per SDF px
        items.push(text_item);
    }
    items
}

/// Fade and slide the items pushed since `start` by a surface tween.
pub(crate) fn fade_slide(items: &mut [GlassParams], start: usize, a: f32, eased: f32, slide_px: f32) {
    if a >= 0.999 || start > items.len() {
        return;
    }
    let slide = (1.0 - eased) * slide_px;
    for it in items[start..].iter_mut() {
        it.f[3] *= a;
        it.a[3] += slide;
    }
}

/// Snap the foreground window into one zone of a 2x2 grid over the screen
/// (`bilva::tiling`), with an 8 px gap.
/// The window the last snap moved, the zone it went to and the rect it had
/// before: pressing the same zone again puts the window back.
static LAST_SNAP: std::sync::Mutex<Option<(isize, usize, [i32; 4])>> =
    std::sync::Mutex::new(None);

pub(crate) fn snap_foreground(cols: i32, rows: i32, zone: usize) {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return;
        }
        let w = GetSystemMetrics(0);
        let h = GetSystemMetrics(1);
        let zones = bilva::tiling::grid([0, 0, w, h], cols, rows);
        let Some(z) = zones.get(zone).copied() else {
            return;
        };
        let mut outer = Rect::default();
        GetWindowRect(fg, &mut outer);
        let before = [
            outer.left,
            outer.top,
            outer.right - outer.left,
            outer.bottom - outer.top,
        ];
        // the same window to the same zone again: back to where it was
        if let Ok(mut last) = LAST_SNAP.lock() {
            if let Some((h, z0, r)) = *last {
                if h == fg as isize && z0 == zone {
                    SetWindowPos(fg, null_mut(), r[0], r[1], r[2], r[3], SWP_NOZORDER | SWP_NOACTIVATE);
                    *last = None;
                    println!("[shell] tiling: window restored to {r:?}");
                    return;
                }
            }
        }
        // the invisible resize border (outer rect minus the visible frame): the
        // visible frame must land in the zone, not the outer rect
        let mut frame = Rect::default();
        let insets = if DwmGetWindowAttribute(
            fg,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut frame as *mut Rect as *mut c_void,
            std::mem::size_of::<Rect>() as u32,
        ) == 0
        {
            [
                frame.left - outer.left,
                frame.top - outer.top,
                outer.right - frame.right,
                outer.bottom - frame.bottom,
            ]
        } else {
            [0, 0, 0, 0]
        };
        let [x, y, zw, zh] = bilva::tiling::snap_rect(z, 8, insets);
        SetWindowPos(fg, null_mut(), x, y, zw, zh, SWP_NOZORDER | SWP_NOACTIVATE);
        if let Ok(mut last) = LAST_SNAP.lock() {
            *last = Some((fg as isize, zone, before));
        }
        println!("[shell] tiled the foreground window to {cols}x{rows} zone {zone}");
    }
}

/// The ranked app matches for the current query.
pub(crate) fn ranked_apps(query: &str) -> Vec<&'static str> {
    let names: Vec<&str> = APPS.iter().map(|(n, _)| *n).collect();
    bilva::search::rank(query, &names)
}
