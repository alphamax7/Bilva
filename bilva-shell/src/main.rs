//! bilva-shell — the glass layer on a click-through window over the desktop.
//!
//! ```text
//! cargo run --release
//! ```
//!
//! It creates the overlay window with the style bits `bilva::window` picked
//! for `GlassOverlay` (layered + transparent + no redirection bitmap, always
//! on top), makes a wgpu 31 DX12 surface on it with
//! `Dx12SwapchainKind::DxgiFromVisual` (the Spike B recipe), and draws one
//! rounded-rect glass item into the swap-chain image every frame with
//! `bilva-glass`. Clicks pass through it; Ctrl+C stops it.

use std::ffi::c_void;
use std::num::NonZeroIsize;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use std::time::Duration;

use ab_glyph::{point, Font, FontRef, ScaleFont};
use bilva::window::{ex_style, WindowRole};
use bilva_glass::{FlowParams, GlassParams, GlassRenderer};

mod capture;
use capture::Capture;

type Hwnd = *mut c_void;

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_HOTKEY: u32 = 0x0312;
const HOTKEY_SEARCH: i32 = 2;
const MOD_ALT: u32 = 0x0001;
const MOD_NOREPEAT: u32 = 0x4000;
const VK_SPACE: u32 = 0x20;
const HOTKEY_SHOT: i32 = 3;
const HOTKEY_TILE_LEFT: i32 = 10;
const HOTKEY_TILE_RIGHT: i32 = 11;
const HOTKEY_TILE_UP: i32 = 12;
const HOTKEY_TILE_DOWN: i32 = 13;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const SWP_NOZORDER: u32 = 0x0004;
const MOD_CONTROL: u32 = 0x0002;
const VK_S: u32 = 0x53;
const VK_P: u32 = 0x50;
const VK_SNAPSHOT: u32 = 0x2C;
const MOD_SHIFT: u32 = 0x0004;

/// Ctrl+Alt+S asks for a screenshot of the last captured desktop.
static SCREENSHOT_REQUESTED: AtomicBool = AtomicBool::new(false);
/// Ctrl+Alt+W asks for a screenshot of just the foreground window.
static WINDOW_SHOT_REQUESTED: AtomicBool = AtomicBool::new(false);
const HOTKEY_SHOT_WINDOW: i32 = 9;
const VK_W: u32 = 0x57;
/// Ctrl+Alt+B: go up one directory in the file panel.
const HOTKEY_DIR_UP: i32 = 14;
const VK_B: u32 = 0x42;
/// Ctrl+Alt+A: drag out an area to screenshot.
const HOTKEY_SHOT_AREA: i32 = 15;
const VK_A: u32 = 0x41;
/// Ctrl+Alt+T: a new file-panel tab; Ctrl+Alt+Y: the next tab;
/// Ctrl+Alt+K: cycle the sort column (name -> size -> kind).
const HOTKEY_TAB_NEW: i32 = 16;
const HOTKEY_TAB_NEXT: i32 = 17;
const HOTKEY_SORT: i32 = 18;
/// Ctrl+Alt+P: PC Settings (edits bilva.toml in the app).
const VK_G: u32 = 0x47; // Ctrl+Alt+Tab is reserved by Windows (it failed to register)
const VK_L: u32 = 0x4C;
const HOTKEY_SETTINGS: i32 = 21;
/// Ctrl+Alt+G: the app switcher; Ctrl+Alt+L: the lock screen; Ctrl+Alt+Z:
/// the magnifier.
const HOTKEY_SWITCH: i32 = 22;
const HOTKEY_LOCK: i32 = 23;
const HOTKEY_LOUPE: i32 = 24;
/// Ctrl+Alt+N: the tray card (the icon texts ITrayNotify reported).
const HOTKEY_TRAY: i32 = 25;
const VK_N: u32 = 0x4E;
const VK_Z: u32 = 0x5A;
const VK_T: u32 = 0x54;
const VK_Y: u32 = 0x59;
const VK_K: u32 = 0x4B;

/// The file panel's sort column.
static FILE_SORT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The file panel's tabs (directories) and which one is shown.
static FILE_TABS: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());
static FILE_TAB: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_CAPTURECHANGED: u32 = 0x0215;

/// The system volume/brightness OSD is a window titled "Volume" /
/// "Brightness": when it appears, hide it and show Bilva's glass flyout
/// instead (the ModernFlyouts idea — a WinEvent hook, PROBLEMS.md §9).
const EVENT_OBJECT_SHOW: u32 = 0x8002;
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
static OSD_HOOK: AtomicIsize = AtomicIsize::new(0);

#[allow(clippy::too_many_arguments)] // the WinEventProc signature
unsafe extern "system" fn osd_hook(
    _hook: isize,
    _event: u32,
    hwnd: Hwnd,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.is_null() {
        return;
    }
    let mut buf = [0u16; 64];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
    let title = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    if title != "Volume" && title != "Brightness" {
        return;
    }
    // only the system OSD (a CoreWindow / XAML island), never a normal app
    let mut cls = [0u16; 64];
    let c = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
    let class = String::from_utf16_lossy(&cls[..c.min(cls.len())]);
    let is_osd = class.contains("CoreWindow")
        || class == "NativeHWNDHost"
        || class == "XamlExplorerHostIslandWindow";
    if !is_osd {
        return;
    }
    ShowWindowAsync(hwnd, SW_HIDE);
    FLYOUT_OPEN.store(true, Ordering::SeqCst);
    if let Ok(mut until) = FLYOUT_UNTIL.lock() {
        *until = Some(std::time::Instant::now() + Duration::from_secs(3));
    }
    println!("[shell] system OSD \"{title}\" replaced by the glass flyout");
}

/// Resize or hide the notification click target to match the card.
fn sync_notify_element(el: Hwnd, width: i32, count: usize) {
    if el.is_null() {
        return;
    }
    unsafe {
        if count == 0 {
            ShowWindow(el, SW_HIDE);
        } else {
            SetWindowPos(
                el,
                HWND_TOPMOST,
                width - 180 - 170,
                64,
                340,
                24 + 64 * count as i32,
                SWP_NOACTIVATE,
            );
        }
    }
}

/// The area-selection drag: where it started, the rectangle so far, and the
/// rectangle to save when the button is released.
static SELECT_START: std::sync::Mutex<Option<[i32; 2]>> = std::sync::Mutex::new(None);
static SELECT_RECT: std::sync::Mutex<Option<[i32; 4]>> = std::sync::Mutex::new(None);
static SELECT_DONE: AtomicBool = AtomicBool::new(false);
static SELECTOR_HWND: AtomicIsize = AtomicIsize::new(0);

fn mouse_xy(lparam: isize) -> [i32; 2] {
    [
        (lparam & 0xFFFF) as u16 as i16 as i32,
        ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32,
    ]
}

unsafe extern "system" fn selector_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_LBUTTONDOWN {
        if let Ok(mut st) = SELECT_START.lock() {
            *st = Some(mouse_xy(lparam));
        }
        SetCapture(hwnd);
        return 0;
    }
    if msg == WM_MOUSEMOVE {
        if let Ok(st) = SELECT_START.lock() {
            if let Some(a) = *st {
                let b = mouse_xy(lparam);
                let screen = [GetSystemMetrics(0), GetSystemMetrics(1)];
                if let Ok(mut r) = SELECT_RECT.lock() {
                    *r = bilva::screenshots::drag_rect(a, b, screen);
                }
            }
        }
        return 0;
    }
    if msg == WM_LBUTTONUP {
        if let Ok(mut st) = SELECT_START.lock() {
            if let Some(a) = *st {
                let b = mouse_xy(lparam);
                let screen = [GetSystemMetrics(0), GetSystemMetrics(1)];
                if let Ok(mut r) = SELECT_RECT.lock() {
                    *r = bilva::screenshots::drag_rect(a, b, screen);
                }
                SELECT_DONE.store(true, Ordering::SeqCst);
            }
            *st = None;
        }
        ReleaseCapture();
        ShowWindowAsync(hwnd, SW_HIDE);
        return 0;
    }
    if msg == WM_CAPTURECHANGED {
        if let Ok(mut st) = SELECT_START.lock() {
            *st = None;
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Ctrl+Alt+O toggles the window overview.
const HOTKEY_OVERVIEW: i32 = 4;
const VK_O: u32 = 0x4F;
static OVERVIEW_OPEN: AtomicBool = AtomicBool::new(false);

/// Ctrl+Alt+V flyout, Ctrl+Alt+M start menu, Ctrl+Alt+F file panel,
/// Ctrl+Alt+Shift+Q the escape hatch (PROBLEMS.md §12: always quits).
const HOTKEY_FLYOUT: i32 = 5;
const HOTKEY_START: i32 = 6;
const HOTKEY_FILES: i32 = 7;
const HOTKEY_QUIT: i32 = 8;
const VK_V: u32 = 0x56;
const VK_M: u32 = 0x4D;
const VK_F: u32 = 0x46;
const VK_Q: u32 = 0x51;
const VK_X: u32 = 0x58;
const WM_CLOSE: u32 = 0x0010;
const WM_DESTROY: u32 = 0x0002;
const WM_QUIT: u32 = 0x0012;
static FLYOUT_OPEN: AtomicBool = AtomicBool::new(false);
/// When the OSD-triggered flyout closes by itself.
static FLYOUT_UNTIL: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
static START_OPEN: AtomicBool = AtomicBool::new(false);
static FILES_OPEN: AtomicBool = AtomicBool::new(false);

/// Alt+Space toggles the quick search panel.
static SEARCH_OPEN: AtomicBool = AtomicBool::new(false);

const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const SW_SHOW: i32 = 5;
const HWND_TOPMOST: Hwnd = -1isize as Hwnd;
const HWND_NOTOPMOST: Hwnd = -2isize as Hwnd;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;
const PM_REMOVE: u32 = 0x0001;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// `MONITORINFO` for `GetMonitorInfoW`: the monitor rect, the work area and
/// the flags (`1` = primary).
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct MonitorInfo {
    cb_size: u32,
    monitor: Rect,
    work: Rect,
    flags: u32,
}

unsafe extern "system" fn collect_monitor(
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
fn monitor_rects() -> Vec<Rect> {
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
fn item_on_monitor(it: &GlassParams, mon: Rect) -> GlassParams {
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

#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[repr(C)]
#[derive(Default)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[link(name = "advapi32")]
extern "system" {
    /// The registry (GpuPreference=1 in `--prefer-integrated`).
    fn RegCreateKeyExW(
        key: isize,
        subkey: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        sam: u32,
        security: *mut c_void,
        out: *mut isize,
        disposition: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: isize,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        len: u32,
    ) -> i32;
    fn RegCloseKey(key: isize) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(time: *mut SystemTime);
    fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    fn GetTickCount() -> u32;
}

#[link(name = "wlanapi")]
extern "system" {
    fn WlanOpenHandle(
        client_version: u32,
        reserved: *mut c_void,
        negotiated: *mut u32,
        handle: *mut *mut c_void,
    ) -> u32;
    fn WlanEnumInterfaces(
        handle: *mut c_void,
        reserved: *mut c_void,
        list: *mut *mut c_void,
    ) -> u32;
    fn WlanQueryInterface(
        handle: *mut c_void,
        guid: *const u8,
        opcode: u32,
        reserved: *mut c_void,
        size: *mut u32,
        data: *mut *mut c_void,
        opcode_value_type: *mut u32,
    ) -> u32;
    fn WlanFreeMemory(ptr: *mut c_void);
    fn WlanCloseHandle(handle: *mut c_void, reserved: *mut c_void) -> u32;
}

/// The connected Wi-Fi SSID and its signal quality (0..100), from
/// `WlanQueryInterface(wlan_intf_opcode_current_connection = 7)`
/// (BubuOS's `FUN_140141370`). None when no interface is connected.
fn wifi_status() -> Option<(String, u32)> {
    // BILVA_NO_WIFI=1 skips the WLAN query entirely (a crash hunt switch)
    if std::env::var("BILVA_NO_WIFI")
        .map(|v| {
            let v = v.trim();
            !v.is_empty() && v != "0"
        })
        .unwrap_or(false)
    {
        return None;
    }
    unsafe {
        let mut handle: *mut c_void = null_mut();
        let mut negotiated: u32 = 0;
        if WlanOpenHandle(2, null_mut(), &mut negotiated, &mut handle) != 0 {
            return None;
        }
        bilva::trace!("wifi: WlanOpenHandle ok, enumerating");
        let mut list: *mut c_void = null_mut();
        if WlanEnumInterfaces(handle, null_mut(), &mut list) != 0 || list.is_null() {
            WlanCloseHandle(handle, null_mut());
            return None;
        }
        // WLAN_INTERFACE_INFO_LIST: count (u32), index (u32), then 532-byte
        // entries (16-byte GUID, 256 wchar description, state)
        let count = *(list as *const u32) as usize;
        bilva::trace!("wifi: {count} interface(s)");
        let mut out = None;
        for i in 0..count {
            let entry = (list as *const u8).add(8 + i * 532);
            let state = *(entry.add(16 + 512) as *const u32);
            if state != 1 {
                continue; // not wlan_interface_state_connected
            }
            let mut size: u32 = 0;
            let mut data: *mut c_void = null_mut();
            let mut optype: u32 = 0;
            bilva::trace!("wifi: querying interface {i}");
            if WlanQueryInterface(
                handle,
                entry,
                7,
                null_mut(),
                &mut size,
                &mut data,
                &mut optype,
            ) != 0
                || data.is_null()
            {
                continue;
            }
            bilva::trace!("wifi: queried {size} bytes");
            // WLAN_CONNECTION_ATTRIBUTES: isState(4), wlanConnectionMode(4),
            // strProfileName[256] wchar(512) → the association attributes start
            // at 520: DOT11_SSID { uSSIDLength(4) at 520, ucSSID[32] at 524 },
            // bssType(4) at 556, bssid(6+2) at 560, phyType(4) at 568,
            // uDot11PhyIndex(4) at 572, wlanSignalQuality(4) at 576
            let p = data as *const u8;
            let len = (*(p.add(520) as *const u32) as usize).min(32);
            let ssid =
                String::from_utf8_lossy(std::slice::from_raw_parts(p.add(524), len)).to_string();
            let signal = *(p.add(576) as *const u32);
            WlanFreeMemory(data);
            out = Some((ssid, signal));
            break;
        }
        WlanFreeMemory(list);
        WlanCloseHandle(handle, null_mut());
        bilva::trace!("wifi: done");
        out
    }
}

/// `BITMAPINFOHEADER` (wingdi.h), 40 bytes.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn CreateDIBSection(
        hdc: *mut c_void,
        bmi: *const BitmapInfoHeader,
        usage: u32,
        bits: *mut *mut c_void,
        section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    fn SelectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
    fn DeleteObject(obj: *mut c_void) -> i32;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn GdiFlush() -> i32;
}

#[link(name = "user32")]
extern "system" {
    /// PW_RENDERFULLCONTENT (2): what UWP and Chromium windows need.
    fn PrintWindow(hwnd: Hwnd, hdc: *mut c_void, flags: u32) -> i32;
    fn GetDC(hwnd: Hwnd) -> *mut c_void;
    fn ReleaseDC(hwnd: Hwnd, hdc: *mut c_void) -> i32;
}

/// Capture a window into a 512x288 RGBA thumbnail with `PrintWindow(hwnd,
/// hdc, PW_RENDERFULLCONTENT)` into a 32-bpp top-down DIB (BubuOS's
/// `FUN_14012a0c0` recipe), scaled to the tile.
fn capture_window_thumbnail(hwnd: Hwnd) -> Option<Vec<u8>> {
    unsafe {
        let mut r = Rect::default();
        if GetWindowRect(hwnd, &mut r) == 0 {
            return None;
        }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w < 64 || h < 64 || w > 4096 || h > 4096 {
            return None;
        }
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        if mem.is_null() {
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: w,
            bi_height: -h, // top-down
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0, // BI_RGB
            ..Default::default()
        };
        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(mem, &bmi, 0, &mut bits, null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let old = SelectObject(mem, dib);
        let ok = PrintWindow(hwnd, mem, 2);
        GdiFlush();
        SelectObject(mem, old);
        let mut out = None;
        if ok != 0 {
            // BGRA -> RGBA and scale to 512x288 (nearest)
            let src = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
            let (tw, th) = (512usize, 288usize);
            let mut rgba = vec![0u8; tw * th * 4];
            for ty in 0..th {
                let sy = (ty * h as usize / th).min(h as usize - 1);
                for tx in 0..tw {
                    let sx = (tx * w as usize / tw).min(w as usize - 1);
                    let si = (sy * w as usize + sx) * 4;
                    let di = (ty * tw + tx) * 4;
                    rgba[di] = src[si + 2];
                    rgba[di + 1] = src[si + 1];
                    rgba[di + 2] = src[si];
                    rgba[di + 3] = 255;
                }
            }
            out = Some(rgba);
        }
        DeleteObject(dib);
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);
        out
    }
}

/// `APPBARDATA` (shellapi.h), 48 bytes on x64.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AppBarData {
    cb_size: u32,
    hwnd: isize,
    callback_message: u32,
    edge: u32,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    lparam: isize,
}

const ABM_NEW: u32 = 0;
const ABM_REMOVE: u32 = 1;
const ABM_QUERYPOS: u32 = 2;
const ABM_SETPOS: u32 = 3;
const ABE_TOP: u32 = 1;

#[link(name = "shell32")]
extern "system" {
    /// The menu bar as a real app bar (BubuOS's `FUN_1400be1c0`): ABM_NEW,
    /// ABM_QUERYPOS, ABM_SETPOS; ABM_REMOVE on exit.
    fn SHAppBarMessage(message: u32, data: *mut AppBarData) -> usize;
}

/// Register the menu bar as an app bar across the top of the screen: the
/// work area shrinks by the bar height, like a real shell bar.
fn register_appbar(hwnd: Hwnd, width: i32, bar_bottom: i32) -> bool {
    unsafe {
        let mut abd = AppBarData {
            cb_size: std::mem::size_of::<AppBarData>() as u32,
            hwnd: hwnd as isize,
            callback_message: 0,
            edge: ABE_TOP,
            ..Default::default()
        };
        if SHAppBarMessage(ABM_NEW, &mut abd) == 0 {
            return false;
        }
        abd.left = 0;
        abd.top = 0;
        abd.right = width;
        abd.bottom = bar_bottom;
        SHAppBarMessage(ABM_QUERYPOS, &mut abd);
        // the system may adjust the top edge; keep our height
        abd.bottom = abd.top + bar_bottom;
        SHAppBarMessage(ABM_SETPOS, &mut abd);
        true
    }
}

/// Undo the app bar registration.
fn remove_appbar(hwnd: Hwnd) {
    unsafe {
        let mut abd = AppBarData {
            cb_size: std::mem::size_of::<AppBarData>() as u32,
            hwnd: hwnd as isize,
            ..Default::default()
        };
        SHAppBarMessage(ABM_REMOVE, &mut abd);
    }
}

// Session notifications (wtsapi32) and power-setting notifications (user32
// + the AC/DC source GUID): pushed, not polled.
#[link(name = "wtsapi32")]
extern "system" {
    fn WTSRegisterSessionNotification(hwnd: Hwnd, flags: u32) -> i32;
    fn WTSUnRegisterSessionNotification(hwnd: Hwnd) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterPowerSettingNotification(
        hwnd: Hwnd,
        guid: *const Guid,
        flags: u32,
    ) -> *mut c_void;
    fn UnregisterPowerSettingNotification(handle: *mut c_void) -> i32;
}

const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WTS_SESSION_LOCK: usize = 0x7;
const WTS_SESSION_UNLOCK: usize = 0x8;
const WM_POWERBROADCAST: u32 = 0x0218;
/// Set by the power broadcast: the loop turns it into a notification.
static POWER_CHANGED: AtomicBool = AtomicBool::new(false);
/// `WM_DISPLAYCHANGE`: a monitor was added, removed or resized.
const WM_DISPLAYCHANGE: u32 = 0x007E;
/// The `TaskbarCreated` message id (`RegisterWindowMessageW`) — Explorer
/// restarted, so the app bar registration has to be redone.
static TASKBAR_CREATED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
const PBT_POWERSETTINGCHANGE: usize = 0x8013;
/// A Windows GUID in its real memory layout (data1, data2, data3, data4) —
/// the same shape the Windows tests use.
#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

/// GUID_ACDC_POWER_SOURCE {5d3e9a59-e9d5-4b00-a6bd-ff34ff516548}
const GUID_ACDC_POWER_SOURCE: Guid = Guid {
    data1: 0x5d3e_9a59,
    data2: 0xe9d5,
    data3: 0x4b00,
    data4: [0xa6, 0xbd, 0xff, 0x34, 0xff, 0x51, 0x65, 0x48],
};

#[link(name = "wininet")]
extern "system" {
    /// Is the machine on a network (any adapter)?
    fn InternetGetConnectedState(flags: *mut u32, reserved: u32) -> i32;
}

/// Is the machine online (a connected adapter, Wi-Fi or wired)?
fn online() -> bool {
    unsafe { InternetGetConnectedState(&mut 0u32, 0) != 0 }
}

/// Is the battery charging (AC online or the charging flag)?
fn battery_charging() -> bool {
    let mut st = SystemPowerStatus::default();
    unsafe {
        if GetSystemPowerStatus(&mut st) == 0 {
            return false;
        }
    }
    st.battery_flag & 0x08 != 0 || st.battery_flag & 0x01 != 0
}

/// `LASTINPUTINFO` (winuser.h).
#[repr(C)]
struct LastInputInfo {
    cb_size: u32,
    dw_time: u32,
}

/// Are Windows animations on? `SPI_GETCLIENTAREAANIMATION` (0x1042) — a
/// "the user turned animations off" flag for the tween and the pause rule.
fn animations_on() -> bool {
    let mut on: i32 = 1;
    unsafe {
        SystemParametersInfoW(0x1042, 0, &mut on as *mut i32 as *mut c_void, 0);
    }
    on != 0
}

/// The desktop wallpaper path (`SPI_GETDESKWALLPAPER`, 0x73), as Explorer
/// reads it.
fn wallpaper_path() -> String {
    let mut buf = [0u16; 512];
    unsafe {
        let ok = SystemParametersInfoW(0x73, buf.len() as u32, buf.as_mut_ptr() as *mut c_void, 0);
        if ok == 0 {
            return String::new();
        }
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

/// Seconds since the last key or mouse input (`GetLastInputInfo`).
fn idle_seconds() -> u32 {
    let mut li = LastInputInfo {
        cb_size: std::mem::size_of::<LastInputInfo>() as u32,
        dw_time: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut li) == 0 {
            return 0;
        }
        let now = GetTickCount();
        now.wrapping_sub(li.dw_time) / 1000
    }
}

/// Is the window minimised / maximised (the dock's dot and the corner rule)?
fn window_flags(hwnd: Hwnd) -> (bool, bool) {
    unsafe { (IsIconic(hwnd) != 0, IsZoomed(hwnd) != 0) }
}

/// The battery percentage, or `None` when there is no battery.
fn battery_percent() -> Option<u8> {
    let mut st = SystemPowerStatus::default();
    unsafe {
        if GetSystemPowerStatus(&mut st) == 0 || st.battery_life_percent == 255 {
            return None;
        }
    }
    Some(st.battery_life_percent)
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: Hwnd,
        verb: *const u16,
        file: *const u16,
        args: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(handle: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(handle: *mut c_void) -> i32;
    /// Ctrl+C in the console: the shell exits through its own cleanup instead
    /// of being killed mid-frame.
    fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
    /// Last-chance report for an access violation: the code, the faulting
    /// address, the DLL it is in and the last milestone reached.
    fn SetUnhandledExceptionFilter(
        filter: Option<unsafe extern "system" fn(*mut ExceptionPointers) -> i32>,
    ) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, addr: *const u16, module: *mut *mut c_void) -> i32;
    fn GetStdHandle(which: i32) -> *mut c_void;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *mut c_void,
        disposition: u32,
        flags: u32,
        template: *mut c_void,
    ) -> *mut c_void;
    fn WriteFile(
        handle: *mut c_void,
        buf: *const c_void,
        len: u32,
        written: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
}

/// `EXCEPTION_RECORD` (winnt.h) — the fields the crash report reads.
#[repr(C)]
struct ExceptionRecord {
    code: u32,
    flags: u32,
    record: *mut c_void,
    address: *mut c_void,
    num_params: u32,
    info: [usize; 15],
}

#[repr(C)]
struct ExceptionPointers {
    record: *mut ExceptionRecord,
    context: *mut c_void,
}

/// A fixed buffer for the crash line: no heap, no locks.
struct CrashBuf {
    b: [u8; 600],
    n: usize,
}

impl CrashBuf {
    fn put(&mut self, s: &[u8]) {
        for &c in s {
            if self.n < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
    }
    fn hex(&mut self, mut v: usize) {
        let mut d = [0u8; 16];
        let mut k = 16;
        while k > 0 {
            k -= 1;
            d[k] = b"0123456789abcdef"[v & 15];
            v >>= 4;
        }
        self.put(&d);
    }
}

unsafe extern "system" fn on_unhandled_exception(ep: *mut ExceptionPointers) -> i32 {
    // the shell hides the taskbar while it runs: a crash must not leave the
    // desktop without one (no allocation: a fixed name, FindWindowW, ShowWindow)
    {
        let mut tb = [0u16; 16];
        for (i, c) in b"Shell_TrayWnd".iter().enumerate() {
            tb[i] = *c as u16;
        }
        let taskbar = FindWindowW(tb.as_ptr(), null());
        if !taskbar.is_null() {
            ShowWindow(taskbar, SW_SHOW);
        }
    }
    // Nothing here allocates or takes a lock: the crash may have taken the
    // heap, the stdout lock or the milestone lock with it.
    if !ep.is_null() && !(*ep).record.is_null() {
        let rec = (*ep).record;
        let code = (*rec).code as usize;
        let addr = (*rec).address as usize;
        let mut out = CrashBuf {
            b: [0u8; 600],
            n: 0,
        };
        out.put(b"[shell] CRASH code 0x");
        out.hex(code);
        out.put(b" at 0x");
        out.hex(addr);
        out.put(b" in ");
        // which module owns the faulting address: our exe or a Windows DLL
        let mut hmod: *mut c_void = null_mut();
        if GetModuleHandleExW(4, addr as *const u16, &mut hmod) != 0 && !hmod.is_null() {
            let mut wbuf = [0u16; 260];
            let wn = GetModuleFileNameW(hmod, wbuf.as_mut_ptr(), 260) as usize;
            for &c in &wbuf[..wn.min(260)] {
                let c = if c < 128 { c as u8 } else { b'?' };
                out.put(&[c]);
            }
        } else {
            out.put(b"?");
        }
        out.put(b" - last milestone: ");
        let mut mb = [0u8; 160];
        let mn = bilva::trace::last_into(&mut mb);
        if mn > 0 {
            out.put(&mb[..mn]);
        } else {
            out.put(b"(none or locked)");
        }
        out.put(b"\n");

        let line = &out.b[..out.n];
        // the console, then a file next to the exe: whichever survives
        for which in [-11i32, -12i32] {
            let h = GetStdHandle(which);
            if h.is_null() || h == -1isize as *mut c_void {
                continue;
            }
            let mut wrote: u32 = 0;
            WriteFile(
                h,
                line.as_ptr() as *const c_void,
                line.len() as u32,
                &mut wrote,
                null_mut(),
            );
        }
        let mut name = [0u16; 16];
        for (i, c) in b"bilva-crash.txt".iter().enumerate() {
            name[i] = *c as u16;
        }
        let f = CreateFileW(name.as_ptr(), 0x4000_0000, 1, null_mut(), 2, 0x80, null_mut());
        if !f.is_null() && f != -1isize as *mut c_void {
            let mut wrote: u32 = 0;
            WriteFile(
                f,
                line.as_ptr() as *const c_void,
                line.len() as u32,
                &mut wrote,
                null_mut(),
            );
            CloseHandle(f);
        }
    }
    0 // EXCEPTION_CONTINUE_SEARCH: the process still dies as Windows expects
}

/// Set by the console handler on Ctrl+C: the loop leaves through its cleanup.
static CTRL_C: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn on_console_ctrl(kind: u32) -> i32 {
    // 0 = CTRL_C_EVENT, 1 = CTRL_BREAK_EVENT
    if kind == 0 || kind == 1 {
        CTRL_C.store(true, Ordering::SeqCst);
        return 1;
    }
    0
}

#[link(name = "winmm")]
extern "system" {
    /// The master output volume, 0..0xFFFF per channel (low = left, high = right).
    fn waveOutGetVolume(device: *mut c_void, volume: *mut u32) -> u32;
}

#[link(name = "dxva2")]
extern "system" {
    /// Monitor brightness, 0..=100 — the same value the OSD shows.
    fn GetMonitorBrightness(
        monitor: *mut c_void,
        minimum: *mut u32,
        current: *mut u32,
        maximum: *mut u32,
    ) -> i32;
}

/// The master volume as a percentage, read from winmm (`waveOutGetVolume`).
fn master_volume() -> Option<u8> {
    unsafe {
        let mut v: u32 = 0;
        if waveOutGetVolume(null_mut(), &mut v) != 0 {
            return None;
        }
        let left = (v & 0xFFFF) as f32 / 65535.0;
        let right = (v >> 16) as f32 / 65535.0;
        Some((((left + right) * 0.5) * 100.0).round() as u8)
    }
}

/// The monitor brightness as a percentage (dxva2), if the panel supports it.
fn monitor_brightness() -> Option<u8> {
    unsafe {
        let monitor = MonitorFromWindow(GetForegroundWindow(), 2); // MONITOR_DEFAULTTONEAREST
        if monitor.is_null() {
            return None;
        }
        let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
        if GetMonitorBrightness(monitor, &mut min, &mut cur, &mut max) != 0 {
            return None;
        }
        if max <= min {
            return None;
        }
        Some((((cur - min) as f32 / (max - min) as f32) * 100.0).round() as u8)
    }
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: Hwnd, attr: u32, value: *const c_void, size: u32) -> i32;
    fn DwmGetWindowAttribute(hwnd: Hwnd, attr: u32, value: *mut c_void, size: u32) -> i32;
    fn GetWindowRgnBox(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn GetMenu(hwnd: Hwnd) -> *mut c_void;
    fn GetMenuItemCount(menu: *mut c_void) -> i32;
    fn GetMenuStringW(menu: *mut c_void, item: u32, buf: *mut u16, max: i32, flags: u32) -> i32;
    fn SetCapture(hwnd: Hwnd) -> Hwnd;
    fn SetWinEventHook(
        event_min: u32,
        event_max: u32,
        module: *mut c_void,
        proc_: Option<unsafe extern "system" fn(isize, u32, Hwnd, i32, i32, u32, u32)>,
        id_process: u32,
        id_thread: u32,
        flags: u32,
    ) -> isize;
    fn UnhookWinEvent(hook: isize) -> i32;
    fn ReleaseCapture() -> i32;
}

/// The apps the dock and the start menu launch.
const APPS: [(&str, &str); 6] = [
    ("Notepad", "notepad.exe"),
    ("Calculator", "calc.exe"),
    ("Paint", "mspaint.exe"),
    ("Explorer", "explorer.exe"),
    ("Terminal", "cmd.exe"),
    ("Settings", "ms-settings:"),
];

const GWL_EXSTYLE: i32 = -20;
const WS_EX_LAYERED: isize = 0x0008_0000;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_CLOAKED: u32 = 14;
const DWMWCP_ROUND: u32 = 2;

/// Ask DWM to round the corners of the foreground window when
/// `bilva::corners::should_round` says it is safe to (not elevated, not
/// layered, no region, not ours). Runs on the 500 ms poll.
fn round_foreground(own: &[Hwnd]) {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() || own.contains(&fg) {
            return;
        }
        let ex = GetWindowLongPtrW(fg, GWL_EXSTYLE);
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            fg,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let mut rgn_box = Rect::default();
        let has_region = GetWindowRgnBox(fg, &mut rgn_box) != 0; // 0 = ERROR: no region
        let facts = bilva::corners::WindowFacts {
            layered: ex & WS_EX_LAYERED != 0,
            has_region,
            cloaked: cloaked != 0,
            ..Default::default()
        };
        if bilva::corners::should_round(facts) {
            let pref: u32 = DWMWCP_ROUND;
            let hr = DwmSetWindowAttribute(
                fg,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
            // a non-elevated shell cannot touch an elevated window: skip it
            // and say so once (the policy for elevated windows)
            if hr != 0 {
                let last = ROUND_REFUSED.swap(fg as isize, Ordering::SeqCst);
                if last != fg as isize {
                    println!(
                        "[shell] rounded corners refused for {fg:p} (elevated window?) — skipped"
                    );
                }
            }
        }
    }
}

/// The clock text for the menu bar: the local time as `HH:MM`
const MF_BYPOSITION: u32 = 0x0400;

/// The foreground window's menu bar titles (classic Win32 menus, `GetMenu`).
/// Modern/UWP apps have none — then the bar shows the window title instead.
fn foreground_menus() -> Vec<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return Vec::new();
        }
        let menu = GetMenu(hwnd);
        if menu.is_null() {
            return Vec::new();
        }
        let n = GetMenuItemCount(menu).max(0);
        let mut out = Vec::new();
        for i in 0..n {
            let mut buf = [0u16; 64];
            let len = GetMenuStringW(
                menu,
                i as u32,
                buf.as_mut_ptr(),
                buf.len() as i32,
                MF_BYPOSITION,
            );
            if len > 0 {
                let t = String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]);
                let t = t.replace('&', "");
                if !t.is_empty() {
                    out.push(t);
                }
            }
        }
        out
    }
}

/// The font size that makes `text` fit the 512-wide SDF texture.
/// The text atlas: `TEXT_ROWS` rows of 512x128 SDF, one row per label.
/// Row 0 is the menu-bar text, 1..=6 the start menu, 7..=14 the settings,
/// 15..=16 the notifications, 17..=18 the dock menu.
const TEXT_ROWS: usize = 44;

/// The text atlas: the SDF values of all TEXT_ROWS rows and the labels they
/// were built from, so a change redraws only the rows that changed. The first
/// upload is the whole atlas (`set_sdf`); after that each changed row goes in
/// on its own (`set_sdf_row`) — the clock tick used to re-SDF and re-upload
/// all 44 rows (20 MB) every minute.
struct TextAtlas {
    tw: usize,
    th: usize,
    values: Vec<f32>,
    labels: Vec<String>,
    built: bool,
}

impl TextAtlas {
    fn new(tw: usize, th: usize) -> Self {
        TextAtlas {
            tw,
            th,
            values: vec![0.0f32; tw * th * TEXT_ROWS],
            labels: vec![String::new(); TEXT_ROWS],
            built: false,
        }
    }

    /// Recompute the rows whose label changed and upload them; returns the
    /// number of rows redrawn (0 when nothing changed).
    fn update(&mut self, glass: &mut GlassRenderer, font: &[u8], labels: &[String]) -> usize {
        let mut changed: Vec<usize> = Vec::new();
        for (i, prev) in self.labels.iter().enumerate() {
            let new = labels.get(i).map(|s| s.as_str()).unwrap_or("");
            if new != prev.as_str() {
                changed.push(i);
            }
        }
        if changed.is_empty() {
            return 0;
        }
        let row_len = self.tw * self.th;
        for &i in &changed {
            let label = labels.get(i).map(|s| s.as_str()).unwrap_or("").to_string();
            self.labels[i] = label.clone();
            let start = i * row_len;
            if label.is_empty() {
                for v in self.values[start..start + row_len].iter_mut() {
                    *v = 0.0;
                }
            } else {
                // row 0 is the menu bar text in a 420x36 box: a short label
                // ("  13:04") would get a 96 px font and render ~79 px tall —
                // cap it at 40 px
                let max_px = if i == 0 { 40.0 } else { 96.0 };
                let values =
                    text_sdf(font, &label, fit_px(&label, self.tw, max_px), self.tw, self.th);
                if values.len() == row_len {
                    self.values[start..start + row_len].copy_from_slice(&values);
                }
            }
        }
        if !self.built {
            self.built = true;
            bilva::trace!("atlas: full upload {tw}x{}", self.th * TEXT_ROWS, tw = self.tw);
            glass.set_sdf(&self.values, self.tw as u32, (self.th * TEXT_ROWS) as u32);
        } else {
            for &i in &changed {
                let start = i * row_len;
                glass.set_sdf_row(
                    i,
                    &self.values[start..start + row_len],
                    self.tw as u32,
                    self.th as u32,
                );
            }
            bilva::trace!("atlas: {} row(s) redrawn", changed.len());
        }
        changed.len()
    }
}

/// A text item for one row of the atlas, centred at `centre`, `size` css px.
fn atlas_text_item(
    glass_config: &bilva::config::GlassParams,
    window: [f32; 2],
    centre: [f32; 2],
    size: [f32; 2],
    row: usize,
) -> GlassParams {
    let mut t = GlassParams::from_config(glass_config, window, centre, size);
    t.i[0] = 2.0; // the text shape
    t.j[0] = (size[0] / 512.0).max(0.05); // css px per SDF px
    t.j[3] = row as f32; // the atlas row
    t
}

fn fit_px(text: &str, width: usize, max_px: f32) -> f32 {
    let chars = text.chars().count().max(1) as f32;
    // DejaVuSansMono advance is about 0.6 em
    (width as f32 * 0.95 / (chars * 0.62)).min(max_px).max(18.0)
}

/// The menu bar text: the active app's menus (or its title) and the clock.
fn menu_bar_text(title: &str, menus: &[String], clock: &str) -> String {
    let left = if menus.is_empty() {
        title.to_string()
    } else {
        menus.join(" ")
    };
    format!("{left}  {clock}")
}

/// The menu bar's status labels (atlas rows 39..=42): tray, wifi, battery,
/// clock. The drawing block and the atlas block both use these.
fn tray_status_label() -> String {
    match TRAY_ICONS.lock() {
        Ok(icons) if !icons.is_empty() => icons[0].chars().take(8).collect(),
        _ => "tray 0".into(),
    }
}

fn wifi_status_label() -> String {
    match WIFI_CACHE.lock().ok().and_then(|c| c.clone()) {
        Some((ssid, _)) => ssid.chars().take(12).collect::<String>(),
        None if online() => "wifi".into(),
        None => "offline".into(),
    }
}

fn battery_status_label() -> String {
    match battery_percent() {
        Some(p) if battery_charging() => format!("{p}%+"),
        Some(p) => format!("{p}%"),
        None => "ac".into(),
    }
}

/// The foreground window's icon: WM_GETICON (big, then small), then the
/// class icon — 0 when the window has none.
fn foreground_icon(hwnd: Hwnd) -> isize {
    if hwnd.is_null() {
        return 0;
    }
    unsafe {
        for which in [1usize, 0usize] {
            // ICON_BIG, ICON_SMALL
            let mut r: isize = 0;
            if SendMessageTimeoutW(hwnd, 0x7F, which, 0, 0x0002, 100, &mut r) != 0 && r != 0 {
                return r;
            }
        }
        for index in [-14i32, -34i32] {
            // GCLP_HICON, GCLP_HICONSM
            let h = GetClassLongPtrW(hwnd, index);
            if h != 0 {
                return h;
            }
        }
    }
    0
}

/// The foreground window whose icon is in thumbnail layer 8 (0 = none yet).
static MENU_ICON_HWND: AtomicIsize = AtomicIsize::new(0);

/// The foreground window's title (the menu bar shows it next to the clock).
fn foreground_title() -> String {
    // read from the state store, which the window events keep fresh
    if let Ok(guard) = STATE.lock() {
        if let Some(st) = guard.as_ref() {
            let t = st.focused_title();
            if !t.is_empty() {
                return t.chars().take(18).collect();
            }
        }
    }
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 128];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        let t = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
        t.chars().take(18).collect()
    }
}

// ---- the tray via ITrayNotify (FINDINGS/retrobar-managed-shell.md) ---------
//
// `TrayNotify` {25DEAD04-1EAC-4911-9E3A-AD0A4AB560FD}, interface `ITrayNotify`
// {D133CE13-3537-48BA-93A7-AFCD5D2053B4}: RegisterCallback (slot 3),
// UnregisterCallback (4), SetPreference (5), EnableAutoTray (6), DoAction (7).
// With "show hidden icons" on the hidden icons are not reported, so the
// callback is registered, EnableAutoTray(false) → the icons arrive →
// EnableAutoTray(true).

#[repr(C)]
struct NotifyItem {
    exe_name: *const u16,
    icon_text: *const u16,
    h_icon: *mut c_void,
    hwnd: isize,
    user_pref: u32,
    id: u32,
    guid: Guid,
}

#[repr(C)]
struct NotifyCbVtbl {
    query_interface:
        unsafe extern "system" fn(*mut NotifyCb, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut NotifyCb) -> u32,
    release: unsafe extern "system" fn(*mut NotifyCb) -> u32,
    notify: unsafe extern "system" fn(*mut NotifyCb, u32, *const NotifyItem),
}

#[repr(C)]
struct NotifyCb {
    vtbl: *const NotifyCbVtbl,
}

// the single callback object: its vtable never changes, so one static is enough
unsafe impl Sync for NotifyCb {}
static NOTIFY_CB_VTBL: NotifyCbVtbl = NotifyCbVtbl {
    query_interface: cb_query_interface,
    add_ref: cb_add_ref,
    release: cb_release,
    notify: cb_notify,
};
static NOTIFY_CB: NotifyCb = NotifyCb {
    vtbl: &NOTIFY_CB_VTBL,
};

/// The tray icon texts collected from the callback.
static TRAY_ICONS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// The tray icons' HICONs, in the same order as `TRAY_ICONS`.
static TRAY_HICONS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());

unsafe extern "system" fn cb_query_interface(
    this: *mut NotifyCb,
    _iid: *const Guid,
    out: *mut *mut c_void,
) -> i32 {
    // IUnknown and INotificationCB are the same pointer here
    *out = this as *mut c_void;
    0
}

unsafe extern "system" fn cb_add_ref(_this: *mut NotifyCb) -> u32 {
    2 // a static object: never freed
}

unsafe extern "system" fn cb_release(_this: *mut NotifyCb) -> u32 {
    1
}

unsafe extern "system" fn cb_notify(_this: *mut NotifyCb, _event: u32, item: *const NotifyItem) {
    if item.is_null() {
        return;
    }
    let p = (*item).icon_text;
    if p.is_null() {
        return;
    }
    let mut len = 0usize;
    while len < 256 && *p.add(len) != 0 {
        len += 1;
    }
    let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
    if text.is_empty() {
        return;
    }
    if let Ok(mut v) = TRAY_ICONS.lock() {
        if !v.contains(&text) {
            v.push(text);
            if let Ok(mut h) = TRAY_HICONS.lock() {
                h.push((*item).h_icon as isize);
            }
        }
    }
}

// ---- the music widget via GSMTC (WinRT, on a worker thread) ----------------
//
// Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager:
// statics IID 2050C4EE-11A0-57DE-AED7-C97C70338245 (RequestAsync, slot 6),
// manager CACE8EAC-E86E-504A-AB31-5FF8FF1BCE49 (GetCurrentSession, slot 6),
// session 7148C835-9B14-5AE2-AB85-DC9B1C14E1A8 (TryGetMediaPropertiesAsync,
// slot 7), properties 68856CF6-ADB4-54B2-AC16-05837907ACB6 (Title slot 6,
// Artist slot 9). IAsyncOperation: GetResults slot 8; IAsyncInfo
// {00000036-0000-0000-C000-000000000046}: get_Status slot 7.

/// The now-playing line the widget shows ("Title - Artist"), empty when
/// nothing is playing.
static MUSIC_TEXT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

#[link(name = "runtimeobject")]
extern "system" {
    fn RoInitialize(init_type: u32) -> i32;
    fn WindowsCreateString(src: *const u16, len: u32, out: *mut *mut c_void) -> i32;
    fn RoGetActivationFactory(hstr: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32;
    fn WindowsDeleteString(hstr: *mut c_void) -> i32;
    fn WindowsGetStringRawBuffer(hstr: *mut c_void, len: *mut u32) -> *const u16;
}

/// One GSMTC query: the current session's title and artist.
fn now_playing() -> Option<String> {
    const IID_STATICS: Guid = Guid {
        data1: 0x2050_c4ee,
        data2: 0x11a0,
        data3: 0x57de,
        data4: [0xae, 0xd7, 0xc9, 0x7c, 0x70, 0x33, 0x82, 0x45],
    };
    const IID_ASYNC_INFO: Guid = Guid {
        data1: 0x0000_0036,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    unsafe fn hstring(s: &str) -> Option<*mut c_void> {
        let w: Vec<u16> = s.encode_utf16().collect();
        let mut out: *mut c_void = null_mut();
        if WindowsCreateString(w.as_ptr(), w.len() as u32, &mut out) < 0 {
            None
        } else {
            Some(out)
        }
    }
    unsafe fn hstring_string(h: *mut c_void) -> String {
        if h.is_null() {
            return String::new();
        }
        let mut len: u32 = 0;
        let p = WindowsGetStringRawBuffer(h, &mut len);
        if p.is_null() {
            return String::new();
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len as usize))
    }
    unsafe fn release(p: *mut c_void) {
        if p.is_null() {
            return;
        }
        let vt = *(p as *const *const usize);
        let r: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(2));
        r(p);
    }
    /// Wait for an IAsyncOperation (poll IAsyncInfo.get_Status) and take its
    /// results.
    unsafe fn wait_async(op: *mut c_void) -> Option<*mut c_void> {
        if op.is_null() {
            return None;
        }
        let vt = *(op as *const *const usize);
        let qi: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            std::mem::transmute(*vt.add(0));
        let mut info: *mut c_void = null_mut();
        if qi(op, &IID_ASYNC_INFO, &mut info) < 0 || info.is_null() {
            return None;
        }
        let ivt = *(info as *const *const usize);
        let get_status: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
            std::mem::transmute(*ivt.add(7));
        let mut status = 0i32;
        for _ in 0..2000 {
            if get_status(info, &mut status) < 0 {
                break;
            }
            if status != 0 {
                break; // 0 = Started
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        release(info);
        if status != 1 {
            return None; // 1 = Completed
        }
        let get_results: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*vt.add(8));
        let mut out: *mut c_void = null_mut();
        if get_results(op, &mut out) < 0 {
            return None;
        }
        Some(out)
    }
    unsafe {
        let _ = RoInitialize(1); // RO_INIT_MULTITHREADED (this runs on a worker thread)
        bilva::trace!("gsmtc: factory");
        let class =
            hstring("Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager")?;
        let mut statics: *mut c_void = null_mut();
        let hr = RoGetActivationFactory(class, &IID_STATICS, &mut statics);
        WindowsDeleteString(class);
        if hr < 0 || statics.is_null() {
            return None;
        }
        let svt = *(statics as *const *const usize);
        let request_async: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*svt.add(6));
        bilva::trace!("gsmtc: request async");
        let mut op: *mut c_void = null_mut();
        if request_async(statics, &mut op) < 0 {
            release(statics);
            return None;
        }
        bilva::trace!("gsmtc: wait for the manager");
        let manager = wait_async(op);
        release(op);
        release(statics);
        let manager = manager?;
        bilva::trace!("gsmtc: current session");
        let mvt = *(manager as *const *const usize);
        let get_current: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*mvt.add(6));
        let mut session: *mut c_void = null_mut();
        let hr = get_current(manager, &mut session);
        release(manager);
        if hr < 0 || session.is_null() {
            return None;
        }
        let ssvt = *(session as *const *const usize);
        bilva::trace!("gsmtc: media properties");
        let try_props: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*ssvt.add(7));
        let mut pop: *mut c_void = null_mut();
        let hr = try_props(session, &mut pop);
        release(session);
        if hr < 0 {
            return None;
        }
        let props = wait_async(pop);
        release(pop);
        let props = props?;
        let pvt = *(props as *const *const usize);
        bilva::trace!("gsmtc: title and artist");
        let get_title: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*pvt.add(6));
        let get_artist: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*pvt.add(9));
        let mut th: *mut c_void = null_mut();
        let mut ah: *mut c_void = null_mut();
        get_title(props, &mut th);
        get_artist(props, &mut ah);
        let title = hstring_string(th);
        let artist = hstring_string(ah);
        if !th.is_null() {
            WindowsDeleteString(th);
        }
        if !ah.is_null() {
            WindowsDeleteString(ah);
        }
        release(props);
        if title.is_empty() {
            return None;
        }
        Some(if artist.is_empty() {
            title
        } else {
            format!("{title} - {artist}")
        })
    }
}

// ---- the Windows notifications: UserNotificationListener (WinRT) ----------
//
// Windows.UI.Notifications.Management.UserNotificationListener: statics
// FF6123CF-4386-4AA3-B73D-B804E5B63B23 (get_Current, slot 6), listener
// 62553E41-8A06-4CEF-8215-6033A5BE4B03 (RequestAccessAsync 6, GetAccessStatus
// 7, GetNotificationsAsync 10). IVectorView<T>: GetAt 6, get_Size 7.
// GetAccessStatus: 0 unspecified, 1 allowed, 2 denied.

/// How many Windows notifications the listener reported, and a flag for the
/// loop to turn a change into a note.
static WINDOWS_NOTIFS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
static WINDOWS_NOTIFS_CHANGED: AtomicBool = AtomicBool::new(false);

/// The number of toast notifications in the action centre, or None when the
/// listener is not allowed.
fn windows_notification_count() -> Option<usize> {
    const IID_LISTENER_STATICS: Guid = Guid {
        data1: 0xff61_23cf,
        data2: 0x4386,
        data3: 0x4aa3,
        data4: [0xb7, 0x3d, 0xb8, 0x04, 0xe5, 0xb6, 0x3b, 0x23],
    };
    const IID_ASYNC_INFO: Guid = Guid {
        data1: 0x0000_0036,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    unsafe fn hstring(s: &str) -> Option<*mut c_void> {
        let w: Vec<u16> = s.encode_utf16().collect();
        let mut out: *mut c_void = null_mut();
        if WindowsCreateString(w.as_ptr(), w.len() as u32, &mut out) < 0 {
            None
        } else {
            Some(out)
        }
    }
    unsafe fn release(p: *mut c_void) {
        if p.is_null() {
            return;
        }
        let vt = *(p as *const *const usize);
        let r: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(2));
        r(p);
    }
    unsafe fn wait_async(op: *mut c_void) -> Option<*mut c_void> {
        if op.is_null() {
            return None;
        }
        let vt = *(op as *const *const usize);
        let qi: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            std::mem::transmute(*vt.add(0));
        let mut info: *mut c_void = null_mut();
        if qi(op, &IID_ASYNC_INFO, &mut info) < 0 || info.is_null() {
            return None;
        }
        let ivt = *(info as *const *const usize);
        let get_status: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
            std::mem::transmute(*ivt.add(7));
        let mut status = 0i32;
        for _ in 0..2000 {
            if get_status(info, &mut status) < 0 || status != 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        release(info);
        if status != 1 {
            return None;
        }
        let get_results: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*vt.add(8));
        let mut out: *mut c_void = null_mut();
        if get_results(op, &mut out) < 0 {
            return None;
        }
        Some(out)
    }
    unsafe {
        bilva::trace!("unl: factory");
        let class =
            hstring("Windows.UI.Notifications.Management.UserNotificationListener")?;
        let mut statics: *mut c_void = null_mut();
        let hr = RoGetActivationFactory(class, &IID_LISTENER_STATICS, &mut statics);
        WindowsDeleteString(class);
        if hr < 0 || statics.is_null() {
            return None;
        }
        let svt = *(statics as *const *const usize);
        let get_current: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*svt.add(6));
        let mut listener: *mut c_void = null_mut();
        let hr = get_current(statics, &mut listener);
        release(statics);
        if hr < 0 || listener.is_null() {
            return None;
        }
        bilva::trace!("unl: access status");
        let lvt = *(listener as *const *const usize);
        let get_access: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
            std::mem::transmute(*lvt.add(7));
        let mut access = 0i32;
        get_access(listener, &mut access);
        if access != 1 {
            // ask once: the consent dialog is the user's to answer
            let request: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(*lvt.add(6));
            let mut op: *mut c_void = null_mut();
            if request(listener, &mut op) >= 0 {
                release(op);
            }
            release(listener);
            return None;
        }
        bilva::trace!("unl: get notifications");
        let get_list: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32 =
            std::mem::transmute(*lvt.add(10));
        let mut op: *mut c_void = null_mut();
        let hr = get_list(listener, 1, &mut op); // NotificationKinds::Toast = 1
        release(listener);
        if hr < 0 {
            return None;
        }
        bilva::trace!("unl: wait for the list");
        let list = wait_async(op);
        release(op);
        let list = list?;
        bilva::trace!("unl: count");
        let vvt = *(list as *const *const usize);
        // IVectorView<T>: GetAt 6, get_Size 7, IndexOf 8, GetMany 9 (the WinRT
        // ABI does not flatten IIterable<T> into the vtable; slot 8 is IndexOf,
        // which takes three arguments and faulted)
        let get_size: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
            std::mem::transmute(*vvt.add(7));
        let mut size: u32 = 0;
        get_size(list, &mut size);
        release(list);
        Some(size as usize)
    }
}

/// Draw an HICON into a 32x32 DIB and scale it to the 512x288 thumbnail a
/// tray chip samples (`DrawIconEx` with `DI_NORMAL`).
fn icon_rgba(hicon: isize) -> Option<Vec<u8>> {
    #[link(name = "user32")]
    extern "system" {
        fn DrawIconEx(
            hdc: *mut c_void,
            x: i32,
            y: i32,
            hicon: isize,
            cx: i32,
            cy: i32,
            istep: u32,
            hbr: *mut c_void,
            flags: u32,
        ) -> i32;
    }
    if hicon == 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        if mem.is_null() {
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let (w, h) = (32i32, 32i32);
        let bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: w,
            bi_height: -h,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            ..Default::default()
        };
        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(mem, &bmi, 0, &mut bits, null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let old = SelectObject(mem, dib);
        // DI_NORMAL = 3: the mask and the colour together
        let ok = DrawIconEx(mem, 0, 0, hicon, w, h, 0, null_mut(), 3);
        GdiFlush();
        SelectObject(mem, old);
        let mut out = None;
        if ok != 0 {
            let src = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
            let (tw, th) = (512usize, 288usize);
            let mut rgba = vec![0u8; tw * th * 4];
            for ty in 0..th {
                let sy = (ty * h as usize / th).min(h as usize - 1);
                for tx in 0..tw {
                    let sx = (tx * w as usize / tw).min(w as usize - 1);
                    let si = (sy * w as usize + sx) * 4;
                    let di = (ty * tw + tx) * 4;
                    rgba[di] = src[si + 2];
                    rgba[di + 1] = src[si + 1];
                    rgba[di + 2] = src[si];
                    rgba[di + 3] = 255;
                }
            }
            out = Some(rgba);
        }
        DeleteObject(dib);
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);
        out
    }
}

/// `SHFILEINFOW` (shellapi.h): the icon the shell associates with a file.
#[repr(C)]
#[allow(dead_code)]
struct ShFileInfo {
    hicon: isize,
    i_icon: i32,
    attributes: u32,
    display_name: [u16; 260],
    type_name: [u16; 80],
}

/// The icon of a dock app: the exe's full path (SearchPathW) and its icon
/// (SHGetFileInfoW, SHGFI_ICON), drawn into the 512x288 thumbnail shape.
fn exe_icon_rgba(exe: &str) -> Option<Vec<u8>> {
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetFileInfoW(
            path: *const u16,
            attributes: u32,
            info: *mut ShFileInfo,
            size: u32,
            flags: u32,
        ) -> usize;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn SearchPathW(
            path: *const u16,
            name: *const u16,
            extension: *const u16,
            len: u32,
            buf: *mut u16,
            file_part: *mut *mut u16,
        ) -> u32;
    }
    if exe.is_empty() || exe.contains(':') && !exe.contains('\\') {
        // "ms-settings:" is a URI, not a file: no icon
        return None;
    }
    unsafe {
        let name = wide(exe);
        let mut full = [0u16; 520];
        let n = SearchPathW(
            null(),
            name.as_ptr(),
            null(),
            full.len() as u32,
            full.as_mut_ptr(),
            null_mut(),
        );
        if n == 0 || n as usize >= full.len() {
            return None;
        }
        let mut info: ShFileInfo = std::mem::zeroed();
        let ok = SHGetFileInfoW(
            full.as_ptr(),
            0,
            &mut info,
            std::mem::size_of::<ShFileInfo>() as u32,
            0x100, // SHGFI_ICON
        );
        if ok == 0 || info.hicon == 0 {
            return None;
        }
        let rgba = icon_rgba(info.hicon);
        DestroyIcon(info.hicon);
        rgba
    }
}

/// Upload the dock apps' icons into thumbnail layers 9..=14.
fn upload_dock_icons(glass: &mut GlassRenderer, dock_exe: &[&str]) {
    for (slot, exe) in dock_exe.iter().take(6).enumerate() {
        if let Some(rgba) = exe_icon_rgba(exe) {
            glass.set_thumbnail(9 + slot as u32, 512, 288, &rgba);
        }
    }
}

/// Ask Explorer for the tray icons through ITrayNotify; returns how many were
/// collected (the texts are in `TRAY_ICONS`).
fn tray_icons() -> usize {
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
        fn CoCreateInstance(
            clsid: *const Guid,
            outer: *mut c_void,
            clsctx: u32,
            iid: *const Guid,
            out: *mut *mut c_void,
        ) -> i32;
    }
    const CLSID_TRAY_NOTIFY: Guid = Guid {
        data1: 0x25de_ad04,
        data2: 0x1eac,
        data3: 0x4911,
        data4: [0x9e, 0x3a, 0xad, 0x0a, 0x4a, 0xb5, 0x60, 0xfd],
    };
    const IID_ITRAY_NOTIFY: Guid = Guid {
        data1: 0xd133_ce13,
        data2: 0x3537,
        data3: 0x48ba,
        data4: [0x93, 0xa7, 0xaf, 0xcd, 0x5d, 0x20, 0x53, 0xb4],
    };
    unsafe {
        // S_OK / S_FALSE / RPC_E_CHANGED_MODE (already initialised) are all fine
        let _ = CoInitializeEx(null_mut(), 0x2); // COINIT_APARTMENTTHREADED
        let mut obj: *mut c_void = null_mut();
        let hr = CoCreateInstance(
            &CLSID_TRAY_NOTIFY,
            null_mut(),
            1, // CLSCTX_INPROC_SERVER
            &IID_ITRAY_NOTIFY,
            &mut obj,
        );
        if hr < 0 || obj.is_null() {
            return 0;
        }
        let vtbl = *(obj as *const *const usize);
        let register: unsafe extern "system" fn(*mut c_void, *const NotifyCb, *mut u64) -> i32 =
            std::mem::transmute(*vtbl.add(3));
        let enable: unsafe extern "system" fn(*mut c_void, i32) -> i32 =
            std::mem::transmute(*vtbl.add(6));
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(*vtbl.add(2));
        let mut handle: u64 = 0;
        let hr_cb = register(obj, &NOTIFY_CB, &mut handle);
        if hr_cb >= 0 {
            // the hidden icons are only reported while auto-tray is off
            enable(obj, 0);
            enable(obj, 1);
        }
        release(obj);
    }
    TRAY_ICONS.lock().map(|v| v.len()).unwrap_or(0)
}

/// The weather widget's line, refreshed every 10 minutes with a plain HTTP
/// GET to wttr.in (`?format=j1`) over WinHTTP; empty until the first reply.
static WEATHER_TEXT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// One blocking GET to wttr.in, parsed by `bilva::weather`.
fn fetch_weather() -> Option<String> {
    #[link(name = "winhttp")]
    extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access_type: u32,
            proxy: *const u16,
            bypass: *const u16,
            flags: u32,
        ) -> *mut c_void;
        fn WinHttpConnect(
            session: *mut c_void,
            server: *const u16,
            port: u16,
            reserved: u32,
        ) -> *mut c_void;
        fn WinHttpOpenRequest(
            connect: *mut c_void,
            verb: *const u16,
            object: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept: *const *const u16,
            flags: u32,
        ) -> *mut c_void;
        fn WinHttpSendRequest(
            request: *mut c_void,
            headers: *const u16,
            headers_len: u32,
            optional: *mut c_void,
            optional_len: u32,
            total_len: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: *mut c_void, reserved: *mut c_void) -> i32;
        fn WinHttpReadData(
            request: *mut c_void,
            buffer: *mut c_void,
            to_read: u32,
            read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(handle: *mut c_void) -> i32;
    }
    unsafe {
        bilva::trace!("weather: WinHttpOpen");
        let session = WinHttpOpen(wide("Bilva/0.1").as_ptr(), 0, null(), null(), 0);
        if session.is_null() {
            return None;
        }
        bilva::trace!("weather: WinHttpConnect");
        let connect = WinHttpConnect(session, wide("wttr.in").as_ptr(), 80, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return None;
        }
        bilva::trace!("weather: WinHttpOpenRequest");
        let request = WinHttpOpenRequest(
            connect,
            wide("GET").as_ptr(),
            wide("/?format=j1").as_ptr(),
            null(),
            null(),
            null(),
            0,
        );
        let mut out = None;
        bilva::trace!("weather: WinHttpSendRequest");
        if !request.is_null()
            && WinHttpSendRequest(request, null(), 0, null_mut(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(request, null_mut()) != 0
        {
            bilva::trace!("weather: reading the body");
            let mut body: Vec<u8> = Vec::new();
            loop {
                let mut buf = [0u8; 4096];
                let mut got: u32 = 0;
                if WinHttpReadData(
                    request,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len() as u32,
                    &mut got,
                ) == 0
                    || got == 0
                {
                    break;
                }
                body.extend_from_slice(&buf[..got as usize]);
                if body.len() > 200_000 {
                    break;
                }
            }
            bilva::trace!("weather: read {} bytes, parsing", body.len());
            let text = String::from_utf8_lossy(&body);
            out = bilva::weather::parse_wttr(&text).map(|w| w.line());
            bilva::trace!("weather: parsed");
        }
        bilva::trace!("weather: closing the handles");
        if !request.is_null() {
            WinHttpCloseHandle(request);
        }
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
        bilva::trace!("weather: done");
        out
    }
}

/// The date for the widget: "Fri 1 Jan".
fn local_date_text() -> String {
    let mut st = SystemTime::default();
    unsafe { GetLocalTime(&mut st) };
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let d = DAYS[(st.day_of_week as usize).min(6)];
    let m = MONTHS[(st.month as usize).clamp(1, 12) - 1];
    format!("{d} {} {m}", st.day)
}

fn local_clock_text() -> String {
    let mut st = SystemTime::default();
    unsafe { GetLocalTime(&mut st) };
    let seconds = st.hour as u32 * 3600 + st.minute as u32 * 60;
    bilva::menubar::clock_text(seconds, true)
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
    private: u32,
}

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
    class_extra: i32,
    window_extra: i32,
    instance: *mut c_void,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu_name: *const u16,
    class_name: *const u16,
}

#[link(name = "user32")]
extern "system" {
    fn MonitorFromWindow(hwnd: Hwnd, flags: u32) -> *mut c_void;
    /// WDA_EXCLUDEFROMCAPTURE: the glass never sees itself in the capture.
    fn SetWindowDisplayAffinity(hwnd: Hwnd, affinity: u32) -> i32;
    fn RegisterClassW(wc: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn ShowWindowAsync(hwnd: Hwnd, cmd: i32) -> i32;
    fn IsIconic(hwnd: Hwnd) -> i32;
    fn IsZoomed(hwnd: Hwnd) -> i32;
    fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, winini: u32) -> i32;
    fn GetLastInputInfo(lii: *mut LastInputInfo) -> i32;
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn EnumDisplayMonitors(
        hdc: *mut c_void,
        clip: *const Rect,
        cb: unsafe extern "system" fn(isize, isize, *mut Rect, isize) -> i32,
        lparam: isize,
    ) -> i32;
    fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
    fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    fn SetThreadDpiAwarenessContext(ctx: isize) -> isize;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn RegisterHotKey(hwnd: Hwnd, id: i32, modifiers: u32, vk: u32) -> i32;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn PostQuitMessage(exit_code: i32);
    fn CreateMutexW(attrs: *mut c_void, owner: i32, name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
    fn GetModuleFileNameW(module: *mut c_void, buf: *mut u16, max: u32) -> u32;
    fn FindWindowW(class: *const u16, name: *const u16) -> Hwnd;
    fn SendMessageTimeoutW(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
        flags: u32,
        timeout: u32,
        result: *mut isize,
    ) -> isize;
    fn GetClassLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn DestroyIcon(icon: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
    fn QueryFullProcessImageNameW(
        process: *mut c_void,
        flags: u32,
        buf: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn AddFontMemResourceEx(
        data: *const c_void,
        size: u32,
        reserved: *mut c_void,
        count: *mut u32,
    ) -> *mut c_void;
    fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> isize;
    fn MapViewOfFile(
        mapping: isize,
        access: u32,
        off_high: u32,
        off_low: u32,
        bytes: usize,
    ) -> *mut c_void;
    fn SHQueryUserNotificationState(state: *mut u32) -> i32;
    fn OpenClipboard(hwnd: Hwnd) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
    fn CloseClipboard() -> i32;
    fn GetForegroundWindow() -> Hwnd;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn EnumWindows(proc_: unsafe extern "system" fn(Hwnd, isize) -> i32, lparam: isize) -> i32;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
    fn GetClassNameW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
    fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
}

/// Grab a backdrop that is not black.
///
/// The first frames after `DuplicateOutput1` can come back empty, and a
/// still desktop produces no frame at all — so retry, and if it stays black
/// nudge the cursor by a pixel to make the compositor produce a fresh frame.
fn capture_backdrop(capture: &mut Capture, out: &mut Vec<u8>) -> Option<(u32, u32, f32)> {
    for attempt in 0..40 {
        if attempt == 20 {
            unsafe {
                let mut p = Point { x: 0, y: 0 };
                if GetCursorPos(&mut p) != 0 {
                    SetCursorPos(p.x + 1, p.y);
                    SetCursorPos(p.x, p.y);
                }
            }
        }
        if let Some((w, h)) = capture.grab(out, &[]) {
            let mean = mean_of(out);
            if mean > 0.0 {
                return Some((w, h, mean));
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// The screen rectangles the glass items cover, grown by `margin` (their
/// shadows), as (left, top, right, bottom) — the capture skips these.
fn glass_rects(items: &[GlassParams], margin: i32) -> Vec<(i32, i32, i32, i32)> {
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

/// The notification panel: a glass card under the menu bar, one pill per
/// notification (`bilva::notifications::Panel`).
fn notification_items(
    panel: &bilva::notifications::Panel,
    width: f32,
    height: f32,
    glass_config: &bilva::config::GlassParams,
) -> Vec<GlassParams> {
    let n = panel.items.len();
    if n == 0 {
        return Vec::new();
    }
    let row = 64.0;
    let card_w = 340.0;
    let card_h = 24.0 + row * n as f32;
    let cx = width - 180.0;
    let cy = 44.0 + 20.0 + card_h / 2.0;

    let card = GlassParams::from_config(glass_config, [width, height], [cx, cy], [card_w, card_h]);

    let mut out = vec![card];
    for i in 0..n {
        let mut pill = GlassParams::from_config(
            glass_config,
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
fn card_rows(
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
fn dir_entries(dir: &std::path::Path) -> Vec<bilva::filemanager::Entry> {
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
    let key = match FILE_SORT.load(Ordering::SeqCst) {
        1 => bilva::filemanager::SortKey::Size,
        2 => bilva::filemanager::SortKey::Kind,
        _ => bilva::filemanager::SortKey::Name,
    };
    bilva::filemanager::sort(&mut v, key, true);
    v
}

/// The always-drawn item list: the menu bar pill, the widget card and (when
/// the text SDF was built) the menu bar text. The early demo items (a centre
/// panel, a pill and a speech bubble) are gone — they sat over every window.
fn make_items(
    glass_config: &bilva::config::GlassParams,
    window: [f32; 2],
    centre: [f32; 2],
    size: [f32; 2],
    has_text: bool,
    widget: [i32; 2],
) -> Vec<GlassParams> {
    let mut menu_bar = GlassParams::from_config(glass_config, window, centre, size);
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
        glass_config,
        window,
        [wx as f32 + 110.0, wy as f32 + 70.0],
        [220.0, 140.0],
    );
    widget.e[1] = 20.0;
    items.push(widget);

    if has_text {
        // the menu bar text: top left, right of the app icon
        let mut text_item = GlassParams::from_config(glass_config, window, centre, size);
        text_item.b = [420.0, 36.0, 0.0, 0.0];
        text_item.a[2] = 24.0 + 24.0 + 8.0 + 210.0;
        text_item.a[3] = 34.0;
        text_item.i[0] = 2.0; // the text shape
        text_item.j[0] = 0.5; // css px per SDF px (512 px bitmap over 256 css px)
        items.push(text_item);
    }
    items
}

/// Fade and slide the items pushed since `start` by a surface tween.
fn fade_slide(items: &mut [GlassParams], start: usize, a: f32, eased: f32, slide_px: f32) {
    if a >= 0.999 || start > items.len() {
        return;
    }
    let slide = (1.0 - eased) * slide_px;
    for it in items[start..].iter_mut() {
        it.f[3] *= a;
        it.a[3] += slide;
    }
}

/// Rasterise `text` with the embedded monospace font and turn the coverage
/// into a signed distance field (`bilva::sdf`), normalised to `SDF_RANGE`.
fn text_sdf(font_bytes: &[u8], text: &str, px: f32, w: usize, h: usize) -> Vec<f32> {
    let font = match FontRef::try_from_slice(font_bytes) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    let scaled = font.as_scaled(px);
    let mut cov = vec![0u8; w * h];
    let mut pen = px * 0.1;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        let glyph = id.with_scale_and_position(px, point(pen, px * 0.8));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            outlined.draw(|x, y, c| {
                let gx = b.min.x as i32 + x as i32;
                let gy = b.min.y as i32 + y as i32;
                if gx >= 0 && gy >= 0 && (gx as usize) < w && (gy as usize) < h {
                    let idx = gy as usize * w + gx as usize;
                    let v = (c * 255.0).round().clamp(0.0, 255.0) as u8;
                    if v > cov[idx] {
                        cov[idx] = v;
                    }
                }
            });
        }
        pen += scaled.h_advance(id);
    }
    bilva::sdf::coverage_to_sdf(&cov, w, h)
        .into_iter()
        .map(|d| d / 512.0) // SDF_RANGE
        .collect()
}

/// Put an RGBA image on the clipboard as a DIB (CF_DIB) — a 40-byte
/// BITMAPINFOHEADER followed by bottom-up BGRA rows.
fn copy_to_clipboard(hwnd: Hwnd, rgba: &[u8], width: u32, height: u32) -> bool {
    if rgba.len() < (width * height * 4) as usize {
        return false;
    }
    unsafe {
        // a real window handle: OpenClipboard(NULL) + EmptyClipboard makes
        // SetClipboardData fail (Microsoft docs)
        if OpenClipboard(hwnd) == 0 {
            return false;
        }
        EmptyClipboard();
        let size = 40 + (width * height * 4) as usize;
        let mem = GlobalAlloc(0x0002, size); // GMEM_MOVEABLE
        if mem.is_null() {
            CloseClipboard();
            return false;
        }
        let dst = GlobalLock(mem) as *mut u8;
        if dst.is_null() {
            CloseClipboard();
            return false;
        }
        let mut header = [0u8; 40];
        header[0..4].copy_from_slice(&40u32.to_le_bytes());
        header[4..8].copy_from_slice(&(width as i32).to_le_bytes());
        header[8..12].copy_from_slice(&(height as i32).to_le_bytes()); // bottom-up
        header[12..14].copy_from_slice(&1u16.to_le_bytes()); // planes
        header[14..16].copy_from_slice(&32u16.to_le_bytes()); // bits
        std::ptr::copy_nonoverlapping(header.as_ptr(), dst, 40);
        for y in 0..height {
            let src_row = ((height - 1 - y) * width * 4) as usize;
            let dst_row = 40 + (y * width * 4) as usize;
            for x in 0..width {
                let i = src_row + (x * 4) as usize;
                let o = dst_row + (x * 4) as usize;
                *dst.add(o) = rgba[i + 2]; // B
                *dst.add(o + 1) = rgba[i + 1]; // G
                *dst.add(o + 2) = rgba[i]; // R
                *dst.add(o + 3) = 255;
            }
        }
        GlobalUnlock(mem);
        let ok = !SetClipboardData(8, mem).is_null(); // CF_DIB
        CloseClipboard();
        ok
    }
}

/// Launch a program for a dock item.
fn launch(exe: &str) -> bool {
    unsafe {
        let verb = wide("open");
        let file = wide(exe);
        let r = ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), null(), null(), 1);
        r > 32
    }
}

/// Everything's DLL search (the Flow Launcher path): the SDK exports are
/// loaded by name, so no DLL is needed at build time and a machine without
/// Everything simply gets `None` (the file walk still runs).
fn everything_search(query: &str, limit: usize) -> Option<Vec<String>> {
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
    }
    unsafe {
        let mut module = LoadLibraryW(wide("Everything64.dll").as_ptr());
        if module.is_null() {
            module = LoadLibraryW(wide("Everything32.dll").as_ptr());
        }
        if module.is_null() {
            return None;
        }
        let sym = |name: &str| -> *mut c_void {
            match std::ffi::CString::new(name) {
                Ok(c) => GetProcAddress(module, c.as_ptr() as *const u8),
                Err(_) => null_mut(),
            }
        };
        let set_search = sym("Everything_SetSearchW");
        let set_flags = sym("Everything_SetRequestFlags");
        let set_max = sym("Everything_SetMax");
        let query_w = sym("Everything_QueryW");
        let num_results = sym("Everything_GetNumResults");
        let full_path = sym("Everything_GetResultFullPathNameW");
        let reset = sym("Everything_Reset");
        let cleanup = sym("Everything_CleanUp");
        if set_search.is_null()
            || set_flags.is_null()
            || set_max.is_null()
            || query_w.is_null()
            || num_results.is_null()
            || full_path.is_null()
        {
            FreeLibrary(module);
            return None;
        }
        let set_search: unsafe extern "system" fn(*const u16) = std::mem::transmute(set_search);
        let set_flags: unsafe extern "system" fn(u32) = std::mem::transmute(set_flags);
        let set_max: unsafe extern "system" fn(u32) = std::mem::transmute(set_max);
        let query_w: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(query_w);
        let num_results: unsafe extern "system" fn() -> u32 = std::mem::transmute(num_results);
        let full_path: unsafe extern "system" fn(u32, *mut u16, u32) -> u32 =
            std::mem::transmute(full_path);
        let reset: Option<unsafe extern "system" fn()> = if reset.is_null() {
            None
        } else {
            Some(std::mem::transmute::<
                *mut c_void,
                unsafe extern "system" fn(),
            >(reset))
        };
        let cleanup: Option<unsafe extern "system" fn()> = if cleanup.is_null() {
            None
        } else {
            Some(std::mem::transmute::<
                *mut c_void,
                unsafe extern "system" fn(),
            >(cleanup))
        };

        let q = wide(&bilva::everything::escape_query(query));
        set_search(q.as_ptr());
        // EVERYTHING_REQUEST_FULL_PATH_AND_FILE_NAME = 0x4
        set_flags(0x4);
        set_max(limit as u32);
        let mut out = Vec::new();
        if query_w(1) != 0 {
            let n = num_results().min(limit as u32);
            let mut buf = [0u16; 1024];
            for i in 0..n {
                let len = full_path(i, buf.as_mut_ptr(), buf.len() as u32) as usize;
                if len > 0 {
                    let take = len.min(buf.len());
                    out.push(String::from_utf16_lossy(&buf[..take]));
                }
            }
        }
        if let Some(r) = reset {
            r();
        }
        if let Some(c) = cleanup {
            c();
        }
        FreeLibrary(module);
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }
}

/// Crop a rectangle out of an RGBA frame.
fn crop_rgba(rgba: &[u8], width: u32, height: u32, rect: [i32; 4]) -> Option<Vec<u8>> {
    let (x0, y0) = (rect[0].max(0) as u32, rect[1].max(0) as u32);
    let x1 = (rect[0] + rect[2]).clamp(0, width as i32) as u32;
    let y1 = (rect[1] + rect[3]).clamp(0, height as i32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * width + x) * 4) as usize;
            out.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    Some(out)
}

/// Write an RGBA frame as a binary PPM (P6), the simplest image file there is.
/// Write RGBA pixels as a JPEG (the encoder lives in `bilva::jpeg`, no crates).
fn write_jpeg(path: &str, rgba: &[u8], width: u32, height: u32) -> std::io::Result<()> {
    let jpg = bilva::jpeg::encode_rgba(rgba, width as usize, height as usize, 88);
    if jpg.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "nothing to encode",
        ));
    }
    std::fs::write(path, jpg)
}

/// Scale an RGBA image (nearest) to `tw` x `th` — the screenshot thumbnail.
fn downscale_rgba(rgba: &[u8], w: u32, h: u32, tw: usize, th: usize) -> Vec<u8> {
    let (wu, hu) = (w.max(1) as usize, h.max(1) as usize);
    if rgba.len() < wu * hu * 4 {
        return Vec::new();
    }
    let mut out = vec![0u8; tw * th * 4];
    for ty in 0..th {
        let sy = (ty * hu / th).min(hu - 1);
        for tx in 0..tw {
            let sx = (tx * wu / tw).min(wu - 1);
            let si = (sy * wu + sx) * 4;
            let di = (ty * tw + tx) * 4;
            out[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
        }
    }
    out
}

/// The mean brightness of an RGBA frame, to tell a real capture from black.
fn mean_of(rgba: &[u8]) -> f32 {
    if rgba.is_empty() {
        return 0.0;
    }
    let mut sum = 0u64;
    let mut n = 0u64;
    for p in rgba.as_chunks::<4>().0.iter().step_by(997) {
        sum += p[0] as u64 + p[1] as u64 + p[2] as u64;
        n += 3;
    }
    sum as f32 / n as f32
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn collect_window(hwnd: Hwnd, lparam: isize) -> i32 {
    if IsWindowVisible(hwnd) != 0 {
        let list = &mut *(lparam as *mut Vec<Hwnd>);
        list.push(hwnd);
    }
    1
}

/// Snap the foreground window into one zone of a 2x2 grid over the screen
/// (`bilva::tiling`), with an 8 px gap.
fn snap_foreground(cols: i32, rows: i32, zone: usize) {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return;
        }
        let w = GetSystemMetrics(0);
        let h = GetSystemMetrics(1);
        let zones = bilva::tiling::grid([0, 0, w, h], cols, rows);
        if let Some(z) = zones.get(zone) {
            let [x, y, zw, zh] = z.window_rect(8);
            SetWindowPos(fg, null_mut(), x, y, zw, zh, SWP_NOZORDER | SWP_NOACTIVATE);
            println!("[shell] tiled the foreground window to {cols}x{rows} zone {zone}");
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    if msg == WM_APP_STATE {
        STATE_DIRTY.store(true, Ordering::SeqCst);
        return 0;
    }
    if msg == WM_WTSSESSION_CHANGE {
        // the session locked or unlocked: the lock screen surface follows it
        if wparam == WTS_SESSION_LOCK {
            LOCK_OPEN.store(true, Ordering::SeqCst);
            println!("[shell] session locked");
        } else if wparam == WTS_SESSION_UNLOCK {
            LOCK_OPEN.store(false, Ordering::SeqCst);
            println!("[shell] session unlocked");
        }
        return 0;
    }
    if msg == WM_DISPLAYCHANGE {
        // a monitor changed: the overlay keeps its size until the next start
        let (w, h) = unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) };
        println!("[shell] display changed ({w}x{h}) — the overlay keeps its size until restart");
        return 0;
    }
    if msg != 0 && msg == TASKBAR_CREATED.load(Ordering::SeqCst) {
        // Explorer restarted: the app bar registration is gone with it
        let w = unsafe { GetSystemMetrics(0) };
        let ok = register_appbar(hwnd, w, 56);
        println!(
            "[shell] Explorer restarted — app bar {}",
            if ok { "re-registered" } else { "refused" }
        );
        return 0;
    }
    if msg == WM_POWERBROADCAST && wparam == PBT_POWERSETTINGCHANGE {
        // AC / battery changed: the battery pill is read fresh next frame
        POWER_CHANGED.store(true, Ordering::SeqCst);
        println!("[shell] power source changed");
        return 0;
    }
    if msg == WM_CLOSE {
        DestroyWindow(hwnd);
        return 0;
    }
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if msg == WM_HOTKEY {
        match wparam as i32 {
            // left/right split the screen into halves; up/down into rows
            HOTKEY_TILE_LEFT => snap_foreground(2, 1, 0),
            HOTKEY_TILE_RIGHT => snap_foreground(2, 1, 1),
            HOTKEY_TILE_UP => snap_foreground(1, 2, 0),
            HOTKEY_TILE_DOWN => snap_foreground(1, 2, 1),
            _ => {}
        }
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_QUIT as usize {
        println!("[shell] escape hatch: quitting");
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_FLYOUT as usize {
        let open = !FLYOUT_OPEN.load(Ordering::SeqCst);
        FLYOUT_OPEN.store(open, Ordering::SeqCst);
        println!(
            "[shell] volume flyout {} (volume {}, brightness {})",
            if open { "open" } else { "closed" },
            master_volume()
                .map(|v| format!("{v}%"))
                .unwrap_or_else(|| "n/a".into()),
            monitor_brightness()
                .map(|b| format!("{b}%"))
                .unwrap_or_else(|| "n/a".into()),
        );
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SWITCH as usize {
        let open = !SWITCH_OPEN.load(Ordering::SeqCst);
        SWITCH_OPEN.store(open, Ordering::SeqCst);
        SWITCH_SEL.store(0, Ordering::SeqCst); // the keyboard starts at the top
        println!(
            "[shell] app switcher {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_TRAY as usize {
        let open = !TRAY_OPEN.load(Ordering::SeqCst);
        TRAY_OPEN.store(open, Ordering::SeqCst);
        println!("[shell] tray card {}", if open { "open" } else { "closed" });
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_LOUPE as usize {
        let open = !LOUPE_OPEN.load(Ordering::SeqCst);
        LOUPE_OPEN.store(open, Ordering::SeqCst);
        println!("[shell] magnifier {}", if open { "on" } else { "off" });
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_LOCK as usize {
        let open = !LOCK_OPEN.load(Ordering::SeqCst);
        LOCK_OPEN.store(open, Ordering::SeqCst);
        println!(
            "[shell] lock screen {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SETTINGS as usize {
        let open = !SETTINGS_OPEN.load(Ordering::SeqCst);
        SETTINGS_OPEN.store(open, Ordering::SeqCst);
        SETTINGS_SEL.store(0, Ordering::SeqCst); // the keyboard starts at the top
        println!("[shell] settings {}", if open { "open" } else { "closed" });
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_START as usize {
        let open = !START_OPEN.load(Ordering::SeqCst);
        START_OPEN.store(open, Ordering::SeqCst);
        START_HOVER.store(usize::MAX, Ordering::SeqCst); // no stale hover on reopen
        START_SEL.store(0, Ordering::SeqCst); // the keyboard starts at the top
        println!(
            "[shell] start menu {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_FILES as usize {
        let open = !FILES_OPEN.load(Ordering::SeqCst);
        FILES_OPEN.store(open, Ordering::SeqCst);
        println!(
            "[shell] file panel {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_OVERVIEW as usize {
        let open = !OVERVIEW_OPEN.load(Ordering::SeqCst);
        OVERVIEW_OPEN.store(open, Ordering::SeqCst);
        println!("[shell] overview {}", if open { "open" } else { "closed" });
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SORT as usize {
        let next = (FILE_SORT.load(Ordering::SeqCst) + 1) % 3;
        FILE_SORT.store(next, Ordering::SeqCst);
        let name = match next {
            0 => "name",
            1 => "size",
            _ => "kind",
        };
        println!("[shell] file panel sort: {name}");
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_TAB_NEW as usize {
        if let Ok(mut tabs) = FILE_TABS.lock() {
            let here = FILE_DIR.lock().map(|d| d.clone()).unwrap_or_default();
            tabs.push(here);
            FILE_TAB.store(tabs.len() - 1, Ordering::SeqCst);
            println!("[shell] file panel tab {} of {}", tabs.len(), tabs.len());
        }
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_TAB_NEXT as usize {
        if let Ok(tabs) = FILE_TABS.lock() {
            if !tabs.is_empty() {
                let next = (FILE_TAB.load(Ordering::SeqCst) + 1) % tabs.len();
                FILE_TAB.store(next, Ordering::SeqCst);
                if let Ok(mut d) = FILE_DIR.lock() {
                    *d = tabs[next].clone();
                    println!(
                        "[shell] file panel tab {}/{}: {}",
                        next + 1,
                        tabs.len(),
                        d.display()
                    );
                }
            }
        }
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SHOT_AREA as usize {
        let sel = SELECTOR_HWND.load(Ordering::SeqCst) as Hwnd;
        if !sel.is_null() {
            if let Ok(mut r) = SELECT_RECT.lock() {
                *r = None;
            }
            SELECT_DONE.store(false, Ordering::SeqCst);
            ShowWindow(sel, SW_SHOWNOACTIVATE);
            SetForegroundWindow(sel);
            println!("[shell] area screenshot: drag a rectangle");
        }
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_DIR_UP as usize {
        // the panel has its own directory: the process cwd is left alone
        if let Ok(mut d) = FILE_DIR.lock() {
            if let Some(parent) = d.parent().map(|p| p.to_path_buf()) {
                *d = parent;
                println!("[shell] file panel: {}", d.display());
            }
        }
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SHOT_WINDOW as usize {
        WINDOW_SHOT_REQUESTED.store(true, Ordering::SeqCst);
        println!("[shell] window screenshot requested");
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SHOT as usize {
        SCREENSHOT_REQUESTED.store(true, Ordering::SeqCst);
        println!("[shell] screenshot requested");
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SEARCH as usize {
        let open = !SEARCH_OPEN.load(Ordering::SeqCst);
        SEARCH_OPEN.store(open, Ordering::SeqCst);
        let input = SEARCH_HWND.load(Ordering::SeqCst) as Hwnd;
        if !input.is_null() {
            if open {
                if let Ok(mut q) = SEARCH_QUERY.lock() {
                    q.clear();
                }
                ShowWindow(input, SW_SHOWNOACTIVATE);
                SetForegroundWindow(input);
            } else {
                ShowWindow(input, SW_HIDE);
            }
        }
        println!(
            "[shell] quick search {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// A click on the notification card dismisses the newest note.
static NOTIFY_CLICKED: AtomicBool = AtomicBool::new(false);

/// Spike H: the live wallpaper frame shared by the wallpaper host
/// (`Local\BilvaWallpaper`: 16-byte header + RGBA pixels).
const WALLPAPER_MAP: &str = "Local\\BilvaWallpaper";
static WALLPAPER_VIEW: AtomicIsize = AtomicIsize::new(0);
static WALLPAPER_COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Open the shared wallpaper frame; returns the view or null when the host is
/// not running.
fn open_wallpaper() -> *mut u8 {
    let existing = WALLPAPER_VIEW.load(Ordering::SeqCst);
    if existing != 0 {
        return existing as *mut u8;
    }
    unsafe {
        let name = wide(WALLPAPER_MAP);
        let map = OpenFileMappingW(0x0004, 0, name.as_ptr()); // FILE_MAP_READ
        if map == 0 {
            return null_mut();
        }
        let view = MapViewOfFile(map, 0x0004, 0, 0, 0);
        if view.is_null() {
            return null_mut();
        }
        WALLPAPER_VIEW.store(view as isize, Ordering::SeqCst);
        view as *mut u8
    }
}

/// Read the shared frame if the host has drawn a new one: (rgba, w, h).
fn read_wallpaper() -> Option<(Vec<u8>, u32, u32)> {
    let view = open_wallpaper();
    if view.is_null() {
        return None;
    }
    unsafe {
        let hdr = view as *const u32;
        let (w, h) = (*hdr, *hdr.add(1));
        if w == 0 || h == 0 || w > 8192 || h > 8192 {
            return None;
        }
        // sequence counter: odd means the host is mid-write — skip that frame
        let seq = *hdr.add(2);
        if seq % 2 == 1 || seq == WALLPAPER_COUNTER.load(Ordering::SeqCst) {
            return None;
        }
        let src = view.add(16);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        std::ptr::copy_nonoverlapping(src, rgba.as_mut_ptr(), rgba.len());
        std::sync::atomic::fence(Ordering::SeqCst);
        if *hdr.add(2) != seq {
            return None; // torn: the host wrote while we copied
        }
        WALLPAPER_COUNTER.store(seq, Ordering::SeqCst);
        Some((rgba, w, h))
    }
}

/// The directory the file panel shows (the process cwd is never changed).
/// The shell's view of the desktop, fed by window events (bilva::state).
static STATE: std::sync::Mutex<Option<bilva::state::ShellState>> = std::sync::Mutex::new(None);
/// A window event arrived: the state needs a refresh.
static STATE_DIRTY: AtomicBool = AtomicBool::new(true);
/// The overlay handle, for the event callback to post to.
static SHELL_HWND: AtomicIsize = AtomicIsize::new(0);
const WM_APP_STATE: u32 = 0x8001;
const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
const EVENT_OBJECT_CREATE: u32 = 0x8000;
const EVENT_OBJECT_DESTROY: u32 = 0x8001;
const EVENT_OBJECT_NAMECHANGE: u32 = 0x800C;

/// The application name of a window: its process's file name without `.exe`.
fn app_name_of(hwnd: Hwnd) -> String {
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return String::new();
        }
        let proc_ = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if proc_.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc_, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(proc_);
        if ok == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        let file = full.rsplit('\\').next().unwrap_or("");
        file.trim_end_matches(".exe").to_string()
    }
}

/// Rebuild the state from the desktop: every visible titled window, and the
/// foreground one.
fn refresh_state() {
    unsafe {
        let mut list: Vec<Hwnd> = Vec::new();
        EnumWindows(collect_window, &mut list as *mut Vec<Hwnd> as isize);
        let mut windows = Vec::new();
        for h in list {
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
            if n <= 0 {
                continue;
            }
            let mut r = Rect::default();
            if GetWindowRect(h, &mut r) == 0 {
                continue;
            }
            if r.right - r.left < 80 || r.bottom - r.top < 80 {
                continue;
            }
            windows.push(bilva::state::WindowInfo {
                hwnd: h as isize,
                title: String::from_utf16_lossy(&buf[..n as usize]),
                rect: [r.left, r.top, r.right, r.bottom],
                app: app_name_of(h),
            });
        }
        let fg = GetForegroundWindow();
        if let Ok(mut guard) = STATE.lock() {
            let st = guard.get_or_insert_with(bilva::state::ShellState::new);
            st.set_windows(windows);
            st.focus(fg as isize);
        }
    }
}

/// The window events that change the state.
unsafe extern "system" fn state_hook(
    _hook: isize,
    _event: u32,
    _hwnd: Hwnd,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    STATE_DIRTY.store(true, Ordering::SeqCst);
    let shell = SHELL_HWND.load(Ordering::SeqCst) as Hwnd;
    if !shell.is_null() {
        PostMessageW(shell, WM_APP_STATE, 0, 0);
    }
}

/// The window whose corner request was last refused (log once per window).
static ROUND_REFUSED: AtomicIsize = AtomicIsize::new(0);

/// Set by the pause rule (full-screen app, lock screen).
static PAUSED: AtomicBool = AtomicBool::new(false);
/// The windows were hidden by the pause rule.
static HIDDEN_FOR_PAUSE: AtomicBool = AtomicBool::new(false);

static FILE_DIR: std::sync::Mutex<std::path::PathBuf> =
    std::sync::Mutex::new(std::path::PathBuf::new());

/// What has been typed in the quick search.
static SEARCH_QUERY: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// The search input window (it takes the keyboard focus while search is open).
static SEARCH_HWND: AtomicIsize = AtomicIsize::new(0);
const WM_CHAR: u32 = 0x0102;
const WM_KEYDOWN: u32 = 0x0100;
const VK_RETURN: usize = 0x0D;
const VK_ESCAPE: usize = 0x1B;
const VK_DOWN_KEY: usize = 0x28;
const VK_UP_KEY: usize = 0x26;
/// The selected row of the search results (arrow keys move it, Enter opens it).
static SEARCH_SEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The ranked app matches for the current query.
fn ranked_apps(query: &str) -> Vec<&'static str> {
    let names: Vec<&str> = APPS.iter().map(|(n, _)| *n).collect();
    bilva::search::rank(query, &names)
}

unsafe extern "system" fn search_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_CHAR {
        if let Ok(mut q) = SEARCH_QUERY.lock() {
            if wparam == 8 {
                q.pop();
            } else if (32..127).contains(&wparam) && q.len() < 40 {
                q.push(wparam as u8 as char);
            }
            SEARCH_SEL.store(0, Ordering::SeqCst); // a new query starts at the top
            println!("[shell] search: \"{}\"", *q);
        }
        return 0;
    }
    if msg == WM_KEYDOWN {
        if wparam == VK_DOWN_KEY || wparam == VK_UP_KEY {
            // the arrow keys move the selection down and up the results
            let query = SEARCH_QUERY.lock().map(|q| q.clone()).unwrap_or_default();
            let n = ranked_apps(&query).len();
            if n > 0 {
                let sel = SEARCH_SEL.load(Ordering::SeqCst);
                let sel = if wparam == VK_DOWN_KEY {
                    (sel + 1).min(n - 1)
                } else {
                    sel.saturating_sub(1)
                };
                SEARCH_SEL.store(sel, Ordering::SeqCst);
                println!("[shell] search: selection {}/{}", sel + 1, n);
            }
            return 0;
        }
        if wparam == VK_ESCAPE {
            SEARCH_OPEN.store(false, Ordering::SeqCst);
            ShowWindowAsync(hwnd, SW_HIDE);
            return 0;
        }
        if wparam == VK_RETURN {
            // a natural-language command first ("volume 40", "timer 10 minutes")
            let query = SEARCH_QUERY.lock().map(|q| q.clone()).unwrap_or_default();
            if let Some(cmd) = bilva::commands::parse(&query) {
                println!("[shell] command: {cmd:?}");
                return 0;
            }
            // launch the best match for what was typed
            let names: Vec<&str> = APPS.iter().map(|(n, _)| *n).collect();
            let ranked = bilva::search::rank(&query, &names);
            let app_score = ranked
                .first()
                .and_then(|n| bilva::search::score(&query, n))
                .unwrap_or(0);
            let sel = SEARCH_SEL
                .load(Ordering::SeqCst)
                .min(ranked.len().saturating_sub(1));
            let chosen = ranked.get(sel).copied().or(ranked.first().copied());
            if let Some(name) = chosen {
                if app_score >= 60 || sel > 0 {
                    if let Some((_, exe)) = APPS.iter().find(|(n, _)| *n == name) {
                        let ok = launch(exe);
                        println!(
                            "[shell] search \"{query}\" -> {name} ({exe}) {}",
                            if ok { "launched" } else { "failed" }
                        );
                    }
                    return 0;
                }
            }
            // no app matches well: Everything first (instant), then the walk
            if let Some(hits) = everything_search(&query, 5) {
                println!(
                    "[shell] search \"{query}\" -> Everything: {} hit(s)",
                    hits.len()
                );
                for hit in hits.iter().take(5) {
                    println!("[shell]   {hit}");
                }
                return 0;
            }
            if let Ok(home) = std::env::var("USERPROFILE") {
                let hits = bilva::filesearch::search(std::path::Path::new(&home), &query, 5);
                println!(
                    "[shell] file search \"{query}\" in {home}: {} hit(s)",
                    hits.len()
                );
                for h in hits.iter().take(5) {
                    println!("[shell]   {} ({})", h.path, h.score);
                }
                if let Some(first) = hits.first() {
                    let ok = launch(&first.path);
                    println!(
                        "[shell] search \"{query}\" -> {} {}",
                        first.path,
                        if ok { "opened" } else { "failed" }
                    );
                }
            }
            return 0;
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// The Wi-Fi status, cached: the WlanQueryInterface call takes ~200 ms, so it
/// runs on the poll (every 5 s), never per frame.
static WIFI_CACHE: std::sync::Mutex<Option<(String, u32)>> = std::sync::Mutex::new(None);
static WIFI_UNTIL: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// The app switcher (Ctrl+Alt+Tab): a card listing the open windows from the
/// state store; a click brings the window to the front.
static SWITCH_OPEN: AtomicBool = AtomicBool::new(false);
static SWITCH_CLICK: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
static SWITCH_HWNDS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
/// The window handles shown in the switcher, in row order.
static SWITCH_LIST: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
/// The lock screen (Ctrl+Alt+L): a full-screen card with the clock.
static LOCK_OPEN: AtomicBool = AtomicBool::new(false);
/// The magnifier (Ctrl+Alt+Z): a lens that follows the pointer (shape 5).
static LOUPE_OPEN: AtomicBool = AtomicBool::new(false);
/// The tray card (Ctrl+Alt+N): the tray icon texts as rows.
static TRAY_OPEN: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn switch_row_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if row_hover(hwnd, msg, &SWITCH_HWNDS, &SWITCH_HOVER) {
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        if let Ok(list) = SWITCH_HWNDS.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SWITCH_CLICK.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// PC Settings: the surface that edits `bilva.toml` from inside the app.
static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);
static SETTINGS_CLICK: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
static SETTINGS_HWNDS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
/// The eight glass numbers the settings rows change, in row order.
const SETTINGS_ROWS: [&str; 8] = [
    "refraction_strength",
    "edge_thickness",
    "chromatic_aberration",
    "frosted_opacity",
    "grain_opacity",
    "corner_radius",
    "shadow_opacity",
    "shadow_softness",
];

/// The settings row under the pointer, or MAX.
static SETTINGS_HOVER: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
/// The settings row right-clicked: put that number back to its default.
static SETTINGS_RCLICK: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
/// The switcher row under the pointer, or MAX.
static SWITCH_HOVER: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);

/// Track the pointer over a row: set `hover` to the row index, ask for a
/// leave message, and clear it on leave.
fn row_hover(
    hwnd: Hwnd,
    msg: u32,
    list: &std::sync::Mutex<Vec<isize>>,
    hover: &std::sync::atomic::AtomicUsize,
) -> bool {
    if msg == WM_MOUSEMOVE {
        if let Ok(l) = list.lock() {
            if let Some(i) = l.iter().position(|&h| h == hwnd as isize) {
                hover.store(i, Ordering::SeqCst);
            }
        }
        let mut tme = TrackMouseEvent {
            cb_size: std::mem::size_of::<TrackMouseEvent>() as u32,
            flags: TME_LEAVE,
            hwnd_track: hwnd as isize,
            hover_time: 0,
        };
        unsafe { TrackMouseEvent(&mut tme) };
        return true;
    }
    if msg == WM_MOUSELEAVE {
        if let Ok(l) = list.lock() {
            if let Some(i) = l.iter().position(|&h| h == hwnd as isize) {
                if hover.load(Ordering::SeqCst) == i {
                    hover.store(usize::MAX, Ordering::SeqCst);
                }
            }
        }
        return true;
    }
    false
}

unsafe extern "system" fn settings_row_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if row_hover(hwnd, msg, &SETTINGS_HWNDS, &SETTINGS_HOVER) {
        return 0;
    }
    if msg == WM_RBUTTONDOWN {
        if let Ok(list) = SETTINGS_HWNDS.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SETTINGS_RCLICK.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        if let Ok(list) = SETTINGS_HWNDS.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SETTINGS_CLICK.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Write the glass numbers back into `bilva.toml` (the rest of the file is
/// kept as it was; a missing file is written from the defaults).
fn save_config(glass: &bilva::config::GlassParams) {
    let path = std::path::Path::new("bilva.toml");
    let mut cfg = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| bilva::config::parse(&t).ok())
        .unwrap_or_default();
    cfg.glass = glass.clone();
    match std::fs::write(path, bilva::config::to_toml(&cfg)) {
        Ok(()) => println!("[shell] settings: bilva.toml written"),
        Err(e) => println!("[shell] settings: bilva.toml not written: {e}"),
    }
}

/// One row's step: (new value) for the field at `row`.
fn settings_step(glass: &mut bilva::config::GlassParams, row: usize) -> String {
    match row {
        0 => {
            glass.refraction_strength = (glass.refraction_strength + 0.25).min(8.0);
            format!("refraction_strength = {:.2}", glass.refraction_strength)
        }
        1 => {
            glass.edge_thickness = (glass.edge_thickness + 1.0).min(60.0);
            format!("edge_thickness = {:.1}", glass.edge_thickness)
        }
        2 => {
            glass.chromatic_aberration = (glass.chromatic_aberration + 0.01).min(0.2);
            format!("chromatic_aberration = {:.2}", glass.chromatic_aberration)
        }
        3 => {
            glass.frosted_opacity = (glass.frosted_opacity + 0.05).min(1.0);
            format!("frosted_opacity = {:.2}", glass.frosted_opacity)
        }
        4 => {
            glass.grain_opacity = (glass.grain_opacity + 0.05).min(1.0);
            format!("grain_opacity = {:.2}", glass.grain_opacity)
        }
        5 => {
            glass.corner_radius = (glass.corner_radius + 4.0).min(200.0);
            format!("corner_radius = {:.1}", glass.corner_radius)
        }
        6 => {
            glass.shadow_opacity = (glass.shadow_opacity + 0.05).min(1.0);
            format!("shadow_opacity = {:.2}", glass.shadow_opacity)
        }
        _ => {
            glass.shadow_softness = (glass.shadow_softness + 2.0).min(200.0);
            format!("shadow_softness = {:.1}", glass.shadow_softness)
        }
    }
}

/// Put one setting back to its default (a right-click on the row).
fn settings_reset(glass: &mut bilva::config::GlassParams, row: usize) -> String {
    let d = bilva::config::GlassParams::default();
    match row {
        0 => glass.refraction_strength = d.refraction_strength,
        1 => glass.edge_thickness = d.edge_thickness,
        2 => glass.chromatic_aberration = d.chromatic_aberration,
        3 => glass.frosted_opacity = d.frosted_opacity,
        4 => glass.grain_opacity = d.grain_opacity,
        5 => glass.corner_radius = d.corner_radius,
        6 => glass.shadow_opacity = d.shadow_opacity,
        _ => glass.shadow_softness = d.shadow_softness,
    }
    format!("{} = default", SETTINGS_ROWS[row.min(SETTINGS_ROWS.len() - 1)])
}

/// The start menu row element windows and the index clicked.
static START_HWNDS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
static START_CLICK: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);

/// The start menu row the pointer is over (a hover highlight), or MAX.
static START_HOVER: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
/// The start menu row the arrow keys have selected (a focused window is not
/// needed: the loop polls `GetAsyncKeyState` while the menu is open).
static START_SEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// The start menu row right-clicked: hide that app from the dock.
static START_RCLICK: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
/// The settings row the arrow keys have selected, and the switcher row.
static SETTINGS_SEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static SWITCH_SEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `TRACKMOUSEEVENT` (winuser.h).
#[repr(C)]
struct TrackMouseEvent {
    cb_size: u32,
    flags: u32,
    hwnd_track: isize,
    hover_time: u32,
}

const TME_LEAVE: u32 = 0x0000_0002;
const WM_MOUSELEAVE: u32 = 0x02A3;

#[link(name = "user32")]
extern "system" {
    fn TrackMouseEvent(tme: *mut TrackMouseEvent) -> i32;
    // the low bit is "pressed since the last call": the keyboard for the
    // surfaces that have no focused window of their own
    fn GetAsyncKeyState(vk: i32) -> i16;
}

unsafe extern "system" fn start_row_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_MOUSEMOVE {
        if let Ok(list) = START_HWNDS.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                START_HOVER.store(i, Ordering::SeqCst);
            }
        }
        // ask for a WM_MOUSELEAVE so the highlight goes when the pointer does
        let mut tme = TrackMouseEvent {
            cb_size: std::mem::size_of::<TrackMouseEvent>() as u32,
            flags: TME_LEAVE,
            hwnd_track: hwnd as isize,
            hover_time: 0,
        };
        TrackMouseEvent(&mut tme);
        return 0;
    }
    if msg == WM_MOUSELEAVE {
        if let Ok(list) = START_HWNDS.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                if START_HOVER.load(Ordering::SeqCst) == i {
                    START_HOVER.store(usize::MAX, Ordering::SeqCst);
                }
            }
        }
        return 0;
    }
    if msg == WM_RBUTTONDOWN {
        if let Ok(list) = START_HWNDS.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                START_RCLICK.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        if let Ok(list) = START_HWNDS.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                START_CLICK.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// The dock's press/drag state and the display order of the apps.
static DOCK_PRESSED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
static DOCK_DRAG: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);
static DOCK_DRAG_START: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
static DOCK_ORDER: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// The dock's right-click menu: the slot it is open for, the row clicked and
/// the two row windows.
static DOCK_MENU: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);
static DOCK_MENU_CLICK: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
static DOCK_MENU_HWNDS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
/// When the menu closes by itself (a few seconds without a click).
static DOCK_MENU_UNTIL: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
const DOCK_MENU_ROWS: [&str; 2] = ["Close windows", "Hide from dock"];

/// The dock menu row under the pointer, or MAX.
static DOCK_MENU_HOVER: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);

unsafe extern "system" fn dock_menu_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if row_hover(hwnd, msg, &DOCK_MENU_HWNDS, &DOCK_MENU_HOVER) {
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        if let Ok(list) = DOCK_MENU_HWNDS.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                DOCK_MENU_CLICK.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// The dock element windows, in dock order, and the index clicked.
static DOCK_HWNDS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
static DOCK_CLICK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);

unsafe extern "system" fn dock_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_LBUTTONDOWN {
        if let Ok(list) = DOCK_HWNDS.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                DOCK_PRESSED.store(i, Ordering::SeqCst);
                DOCK_DRAG.store(i, Ordering::SeqCst);
                DOCK_DRAG_START.store(i, Ordering::SeqCst);
                SetCapture(hwnd);
            }
        }
        return 0;
    }
    if msg == WM_MOUSEMOVE {
        let from = DOCK_DRAG.load(Ordering::SeqCst);
        if from != usize::MAX {
            // the pointer's x decides which slot the dragged icon is over
            let mut pt = Point { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            let screen_w = GetSystemMetrics(0) as f32;
            if let Ok(mut order) = DOCK_ORDER.lock() {
                let n = order.len();
                if n > 1 {
                    // the resting layout: 64 px icons with an 8 px gap
                    let total = n as f32 * 64.0 + (n - 1) as f32 * 8.0;
                    let left = screen_w / 2.0 - total / 2.0;
                    let to = (((pt.x as f32 - left) / 72.0).floor() as i32).clamp(0, n as i32 - 1)
                        as usize;
                    if to != from {
                        let moved = order.remove(from);
                        order.insert(to, moved);
                        DOCK_DRAG.store(to, Ordering::SeqCst);
                        println!("[shell] dock: moved to slot {to}");
                    }
                }
            }
        }
        return 0;
    }
    if msg == WM_LBUTTONUP {
        let start = DOCK_DRAG_START.swap(usize::MAX, Ordering::SeqCst);
        let now = DOCK_DRAG.swap(usize::MAX, Ordering::SeqCst);
        DOCK_PRESSED.store(usize::MAX, Ordering::SeqCst);
        ReleaseCapture();
        if start != usize::MAX && now == start {
            // no drag: a click launches the app
            DOCK_CLICK.store(start, Ordering::SeqCst);
        }
        return 0;
    }
    if msg == WM_RBUTTONDOWN {
        if let Ok(list) = DOCK_HWNDS.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                DOCK_MENU.store(i, Ordering::SeqCst);
                if let Ok(mut until) = DOCK_MENU_UNTIL.lock() {
                    *until = Some(std::time::Instant::now() + Duration::from_secs(5));
                }
                let app = DOCK_ORDER
                    .lock()
                    .ok()
                    .and_then(|o| o.get(i).copied())
                    .and_then(|k| APPS.get(k).map(|(n, _)| *n))
                    .unwrap_or("?");
                println!("[shell] dock menu for {app}");
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// The notification bubble's pull: the pointer drags it down and the panel
/// melts out of it (BubuOS's PSPull). 0 = not pulling.
static NOTIFY_PULL: AtomicI32 = AtomicI32::new(0);
/// Right-click on the bubble: dismiss all of them.
static NOTIFY_DISMISS_ALL: AtomicBool = AtomicBool::new(false);
static NOTIFY_PULL_START: AtomicI32 = AtomicI32::new(0);

unsafe extern "system" fn notify_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
    if msg == WM_RBUTTONDOWN {
        NOTIFY_DISMISS_ALL.store(true, Ordering::SeqCst);
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        NOTIFY_PULL_START.store(y, Ordering::SeqCst);
        NOTIFY_PULL.store(0, Ordering::SeqCst);
        SetCapture(hwnd); // the drag keeps coming when the pointer leaves the bubble
        return 0;
    }
    if msg == WM_MOUSEMOVE && (wparam & 0x0001) != 0 {
        // MK_LBUTTON: the pull distance is how far down the pointer went
        let start = NOTIFY_PULL_START.load(Ordering::SeqCst);
        NOTIFY_PULL.store((y - start).clamp(0, 220), Ordering::SeqCst);
        return 0;
    }
    if msg == WM_LBUTTONUP {
        ReleaseCapture();
        let pull = NOTIFY_PULL.load(Ordering::SeqCst);
        NOTIFY_PULL.store(0, Ordering::SeqCst);
        if pull > 40 {
            NOTIFY_CLICKED.store(true, Ordering::SeqCst);
            println!("[shell] notification pulled open ({pull} px)");
        } else {
            NOTIFY_CLICKED.store(true, Ordering::SeqCst);
            println!("[shell] notification clicked");
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// The click target of an interactive glass element: it is not click-through,
/// so the click lands here instead of on the desktop (PROBLEMS.md §3).
unsafe extern "system" fn element_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_LBUTTONDOWN {
        let open = !SEARCH_OPEN.load(Ordering::SeqCst);
        SEARCH_OPEN.store(open, Ordering::SeqCst);
        let input = SEARCH_HWND.load(Ordering::SeqCst) as Hwnd;
        if !input.is_null() {
            if open {
                if let Ok(mut q) = SEARCH_QUERY.lock() {
                    q.clear();
                }
                ShowWindow(input, SW_SHOWNOACTIVATE);
                SetForegroundWindow(input);
            } else {
                ShowWindow(input, SW_HIDE);
            }
        }
        println!(
            "[shell] pill clicked — quick search {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// One `GlassElement` window over a rectangle — the click target of a button.
/// The glass itself is drawn by the click-through overlay; this window only
/// takes the input.
fn create_element(x: i32, y: i32, w: i32, h: i32) -> Hwnd {
    create_element_with("BilvaElement", "Bilva Element", element_wndproc, x, y, w, h)
}

/// Grab a fresh frame for a screenshot. The overlay is excluded from Desktop
/// Duplication while the shell runs, so the exclusion is lifted for the shot
/// (the glass then appears in the picture) and put back afterwards.
fn grab_for_screenshot(
    capture: &mut Option<Capture>,
    backdrop: &mut Vec<u8>,
    hwnd: Hwnd,
    avoid_if_visible: &[(i32, i32, i32, i32)],
) {
    let was_excluded = OVERLAY_EXCLUDED.load(Ordering::SeqCst);
    if was_excluded {
        unsafe { SetWindowDisplayAffinity(hwnd, 0) }; // WDA_NONE: visible to the capture
        std::thread::sleep(Duration::from_millis(60));
    } else {
        // let a window that just hid itself (the area selector) leave the screen
        std::thread::sleep(Duration::from_millis(40));
    }
    if let Some(c) = capture.as_mut() {
        let avoid: &[(i32, i32, i32, i32)] = if was_excluded {
            &[]
        } else {
            avoid_if_visible
        };
        let _ = c.grab(backdrop, avoid);
        if was_excluded {
            // the first frame may predate the change: take the next one too
            let _ = c.grab(backdrop, avoid);
        }
    }
    if was_excluded {
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
    }
}

/// WDA_EXCLUDEFROMCAPTURE — measured 2027-01-01 on this machine: an excluded
/// window (layered or a DComp swap chain) leaves the **desktop** in the
/// capture behind it (nonblack 0.996 / 0.998), so the glass never sees itself
/// and the backdrop stays live behind it.
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;

/// Did the overlay accept `WDA_EXCLUDEFROMCAPTURE`? If not, the refresh skips
/// the glass rectangles instead (the old behaviour).
static OVERLAY_EXCLUDED: AtomicBool = AtomicBool::new(false);

fn create_element_with(
    class_name: &str,
    title_text: &str,
    proc_: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Hwnd {
    let ex = ex_style(WindowRole::GlassElement) | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    let class = wide(class_name);
    let title = wide(title_text);
    unsafe {
        let wc = WndClassW {
            style: 0,
            wnd_proc: proc_,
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
            ex,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | 0x1000_0000, // WS_POPUP | WS_VISIBLE
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if hwnd.is_null() {
            eprintln!("[shell] element window failed");
        } else {
            SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
            // the glass never sees itself in the capture
            SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
        hwnd
    }
}

const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;

/// `--prefer-integrated`: ask Windows for the built-in graphics chip for this
/// exe (`HKCU\Software\Microsoft\DirectX\UserGpuPreferences`,
/// `GpuPreference=1;`), the same switch BubuOS flips. Takes effect next start.
fn prefer_integrated() {
    unsafe {
        let mut path = [0u16; 512];
        let n = GetModuleFileNameW(null_mut(), path.as_mut_ptr(), path.len() as u32) as usize;
        if n == 0 {
            println!("[shell] could not find my own path");
            return;
        }
        let exe = String::from_utf16_lossy(&path[..n.min(path.len())]);
        let subkey = wide("Software\\Microsoft\\DirectX\\UserGpuPreferences");
        let mut key: isize = 0;
        let r = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            null(),
            0,
            0x0001 | 0x0002, // KEY_QUERY_VALUE | KEY_SET_VALUE
            null_mut(),
            &mut key,
            null_mut(),
        );
        if r != 0 {
            println!("[shell] could not open the GPU preference key ({r})");
            return;
        }
        let value = wide("GpuPreference=1;");
        let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2);
        let name = wide(&exe);
        let r2 = RegSetValueExW(key, name.as_ptr(), 0, 1, bytes.as_ptr(), bytes.len() as u32);
        RegCloseKey(key);
        if r2 == 0 {
            println!("[shell] GpuPreference=1 set for {exe} — restart to use the integrated GPU");
        } else {
            println!("[shell] could not set the GPU preference ({r2})");
        }
    }
}

/// The build stamp: `BILVA_BUILD` (run.ps1 bumps and sets it) or the `BUILD`
/// file next to where the program runs, or "dev".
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
    "dev".into()
}

/// `-crx [path]`: render the shell's glass with the current config into a
/// JPEG and exit — no window, no shell, no wallpaper. The preview is the menu
/// bar (pill + text), the widget card, the dock pills and the status pills
/// with their labels, over a generated striped backdrop so the refraction
/// shows. Useful to check a `bilva.toml` / `shell.toml` edit without starting
/// the shell.
fn crx_preview(path: &str) -> Result<String, String> {
    // the glass config exactly as the shell reads it
    let mut glass_config = bilva::config::GlassParams::default();
    if let Ok(text) = std::fs::read_to_string("bilva.toml") {
        if let Ok(c) = bilva::config::parse(&text) {
            glass_config = c.glass;
        }
    }

    let (w, h) = unsafe {
        let w = GetSystemMetrics(0);
        let h = GetSystemMetrics(1);
        if w > 0 && h > 0 {
            (w as u32, h as u32)
        } else {
            (1920, 1080)
        }
    };
    let mut glass = GlassRenderer::new(w, h)?;

    // a striped gradient backdrop: the glass bends something visible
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
    glass.set_backdrop(&backdrop);

    // the text rows the preview needs: menu bar, date, the four status labels
    let (tw, th) = (512usize, 128usize);
    let clock = local_clock_text();
    let mut labels = vec![String::new(); TEXT_ROWS];
    labels[0] = menu_bar_text("Bilva", &[], &clock);
    labels[28] = local_date_text();
    labels[39] = tray_status_label();
    labels[40] = wifi_status_label();
    labels[41] = battery_status_label();
    labels[42] = clock.clone();
    if let Some(bytes) = std::fs::read("bilva-wallpaper/assets/DejaVuSansMono.ttf")
        .or_else(|_| std::fs::read("../bilva-wallpaper/assets/DejaVuSansMono.ttf"))
        .ok()
    {
        let mut atlas = TextAtlas::new(tw, th);
        atlas.update(&mut glass, &bytes, &labels);
    }

    // the items: the always-drawn list, the dock pills, the status pills
    let window = [w as f32, h as f32];
    let centre = [w as f32 / 2.0, h as f32 / 2.0];
    let size = [600.0, 220.0];
    let mut items = make_items(&glass_config, window, centre, size, true, [40, 90]);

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
            &glass_config,
            window,
            [window[0] / 2.0 + cx, window[1] - 80.0],
            [sz, sz],
        );
        p.i[0] = 1.0; // a pill
        p.k[2] = 1.0; // the kit layer: the dock
        items.push(p);
    }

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
            GlassParams::from_config(&glass_config, window, [cx, 34.0], [iw - 6.0, 24.0]);
        pill.i[0] = 1.0;
        items.push(pill);
        items.push(atlas_text_item(
            &glass_config,
            window,
            [cx, 34.0],
            [iw - 10.0, 20.0],
            39 + i,
        ));
    }

    let rgba = glass.render_items(&items);
    if rgba.len() != (w * h * 4) as usize {
        return Err(format!("render gave {} bytes", rgba.len()));
    }
    let jpg = bilva::jpeg::encode_rgba(&rgba, w as usize, h as usize, 88);
    std::fs::write(path, jpg).map_err(|e| e.to_string())?;
    Ok(format!("{path} ({w}x{h}, {} items)", items.len()))
}

fn main() {
    // a panic inside the window procedures aborts the process: print it on
    // stdout too, so the console log shows what happened
    std::panic::set_hook(Box::new(|info| {
        println!("[shell] PANIC: {info}");
    }));

    // -crx [path]: a headless preview of the glass with the current config
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "-crx") {
        let path = args
            .get(i + 1)
            .cloned()
            .unwrap_or_else(|| "bilva-preview.jpg".to_string());
        match crx_preview(&path) {
            Ok(msg) => println!("[shell] -crx: wrote {msg}"),
            Err(e) => eprintln!("[shell] -crx failed: {e}"),
        }
        return;
    }

    // The shell's frame is huge (one function, the whole frontend) and the
    // wallpaper host adds Win32 calls under it when it runs in this process.
    // On the default 1 MB main-thread stack that ended in 0xC0000409 (a
    // stack-cookie fastfail) inside whatever Win32 call came next, so the
    // work runs on a thread with a 16 MB stack.
    let shell = std::thread::Builder::new()
        .name("bilva-shell".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(shell_main)
        .expect("spawn the shell thread");
    let code = if shell.join().is_ok() { 0 } else { 1 };
    if code != 0 {
        // the shell thread panicked and unwound past its cleanup: put the
        // taskbar back so the desktop is usable again
        unsafe {
            let name = wide("Shell_TrayWnd");
            let taskbar = FindWindowW(name.as_ptr(), null());
            if !taskbar.is_null() {
                ShowWindow(taskbar, SW_SHOW);
            }
        }
        println!("[shell] the shell thread ended abnormally — taskbar restored");
    }
    println!("[shell] exit code {code}");
}

fn shell_main() {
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

    let mut items = make_items(&glass_config, window, centre, size, false, widget_pos);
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
        if let Ok(mut o) = DOCK_ORDER.lock() {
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
        if let Ok(mut list) = DOCK_HWNDS.lock() {
            list.clear();
        }
        for (i, &(cx, _)) in resting.iter().enumerate() {
            let size = dock[i].width as i32;
            let x = (width as f32 / 2.0 + cx) as i32 - size / 2;
            let y = height as i32 - 80 - size / 2;
            let h = create_element_with("BilvaDock", "Bilva Dock", dock_wndproc, x, y, size, size);
            if !h.is_null() {
                if let Ok(mut list) = DOCK_HWNDS.lock() {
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
                items = make_items(&glass_config, window, centre, size, has_text, widget_pos);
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

    // the input layer: one GlassElement window over the pill takes clicks;
    // the overlay stays click-through
    let pill_x = (centre[0] - 320.0 - 80.0) as i32;
    let pill_y = (centre[1] + 220.0 - 30.0) as i32;
    let element = create_element(pill_x, pill_y, 160, 60);
    if !element.is_null() {
        println!("[shell] element window {element:p} over the pill ({pill_x},{pill_y} 160x60)");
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
        if let Ok(mut list) = DOCK_MENU_HWNDS.lock() {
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
        if let Ok(mut list) = SETTINGS_HWNDS.lock() {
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
        if let Ok(mut list) = SWITCH_HWNDS.lock() {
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

    // frame-time profile (printed every 5 s)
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
    if let Ok(mut d) = FILE_DIR.lock() {
        *d = file_dir.clone();
    }
    if let Ok(mut tabs) = FILE_TABS.lock() {
        tabs.clear();
        tabs.push(file_dir.clone());
    }
    FILE_TAB.store(0, Ordering::SeqCst);
    // the item list of the last drawn frame (the refresh skips these rects)
    let mut last_items: Vec<GlassParams> = Vec::new();

    // the search input: a small focusable window that takes the typing
    let search_input = create_element_with(
        "BilvaSearch",
        "Bilva Search",
        search_wndproc,
        (width as i32 / 2) - 200,
        (height as f32 * 0.28) as i32 + 10,
        400,
        40,
    );
    SEARCH_HWND.store(search_input as isize, Ordering::SeqCst);
    if !search_input.is_null() {
        unsafe { ShowWindow(search_input, SW_HIDE) };
        println!("[shell] search input window {search_input:p}");
    }

    // the start menu rows: eight element windows, hidden until the menu opens
    let start_rect = [24, height as i32 - 560, 420, 520];
    let mut start_elements: Vec<Hwnd> = Vec::new();
    if let Ok(mut list) = START_HWNDS.lock() {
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
            if let Ok(mut list) = START_HWNDS.lock() {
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
    SELECTOR_HWND.store(selector as isize, Ordering::SeqCst);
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
    OSD_HOOK.store(osd, Ordering::SeqCst);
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
    SHELL_HWND.store(hwnd as isize, Ordering::SeqCst);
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
    OVERLAY_EXCLUDED.store(excluded != 0, Ordering::SeqCst);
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
            let windows: Vec<(isize, String)> = STATE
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
    if let Ok(icons) = TRAY_ICONS.lock() {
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
                    if let Ok(mut w) = WEATHER_TEXT.lock() {
                        *w = line;
                    }
                }
            }
        bilva::trace!("worker: now_playing");
        let line = now_playing().unwrap_or_default();
        bilva::trace!("worker: now_playing done");
        if let Ok(mut m) = MUSIC_TEXT.lock() {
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
            if WINDOWS_NOTIFS.swap(n, Ordering::SeqCst) != n {
                WINDOWS_NOTIFS_CHANGED.store(true, Ordering::SeqCst);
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
        TASKBAR_CREATED.store(id, Ordering::SeqCst);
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
        if CTRL_C.load(Ordering::SeqCst) {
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
        if STATE_DIRTY.swap(false, Ordering::SeqCst) {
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
                let avoid: Vec<(i32, i32, i32, i32)> = if OVERLAY_EXCLUDED.load(Ordering::SeqCst) {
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
            PAUSED.store(paused, Ordering::SeqCst);
        }
        if PAUSED.load(Ordering::SeqCst) {
            // hide every Bilva window too: nothing of the shell may sit over
            // a full-screen app or the lock screen
            if !HIDDEN_FOR_PAUSE.swap(true, Ordering::SeqCst) {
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
                }
            }
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        if HIDDEN_FOR_PAUSE.swap(false, Ordering::SeqCst) {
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
                if SEARCH_OPEN.load(Ordering::SeqCst) {
                    ShowWindow(search_input, SW_SHOWNOACTIVATE);
                }
                if START_OPEN.load(Ordering::SeqCst) {
                    for h in &start_elements {
                        ShowWindow(*h, SW_SHOWNOACTIVATE);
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
        if WINDOWS_NOTIFS_CHANGED.swap(false, Ordering::SeqCst) {
            let n = WINDOWS_NOTIFS.load(Ordering::SeqCst);
            notifications.push(bilva::notifications::Notification {
                app: "Windows".into(),
                title: format!("{n} notification(s) in the action centre"),
                lifetime: 8.0,
                age: 0.0,
            });
            sync_notify_element(notify_el, width as i32, notifications.items.len());
        }
        if POWER_CHANGED.swap(false, Ordering::SeqCst) {
            notifications.push(bilva::notifications::Notification {
                app: "Bilva".into(),
                title: "power source changed".into(),
                lifetime: 8.0,
                age: 0.0,
            });
            sync_notify_element(notify_el, width as i32, notifications.items.len());
        }
        if NOTIFY_DISMISS_ALL.swap(false, Ordering::SeqCst) {
            let n = notifications.items.len();
            notifications.items.clear();
            println!("[shell] notification: all dismissed ({n})");
            sync_notify_element(notify_el, width as i32, notifications.items.len());
        }
        if NOTIFY_CLICKED.swap(false, Ordering::SeqCst) && !notifications.items.is_empty() {
            notifications.dismiss(0);
            println!(
                "[shell] notification dismissed ({} left)",
                notifications.items.len()
            );
            sync_notify_element(notify_el, width as i32, notifications.items.len());
        }

        // screenshot: Ctrl+Alt+S wrote the last captured desktop to a PPM
        if SCREENSHOT_REQUESTED.swap(false, Ordering::SeqCst) {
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
        if SELECT_DONE.swap(false, Ordering::SeqCst) {
            // the glass is in the picture: the capture exclusion is lifted
            // for the shot and put back afterwards
            let avoid = glass_rects(&last_items, 70);
            grab_for_screenshot(&mut capture, &mut backdrop, hwnd, &avoid);
            let rect = SELECT_RECT.lock().ok().and_then(|r| *r);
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
            if let Ok(mut r) = SELECT_RECT.lock() {
                *r = None;
            }
        }

        // Ctrl+Alt+W: crop the foreground window out of the backdrop
        if WINDOW_SHOT_REQUESTED.swap(false, Ordering::SeqCst) {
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
        if START_OPEN.load(Ordering::SeqCst) {
            unsafe {
                let pressed = |vk: usize| -> bool {
                    GetAsyncKeyState(vk as i32) & 0x0001 != 0
                };
                let n = APPS.len();
                if pressed(VK_DOWN_KEY) {
                    let sel = (START_SEL.load(Ordering::SeqCst) + 1).min(n - 1);
                    START_SEL.store(sel, Ordering::SeqCst);
                    println!("[shell] start menu: selection {}/{}", sel + 1, n);
                }
                if pressed(VK_UP_KEY) {
                    let sel = START_SEL.load(Ordering::SeqCst).saturating_sub(1);
                    START_SEL.store(sel, Ordering::SeqCst);
                    println!("[shell] start menu: selection {}/{}", sel + 1, n);
                }
                if pressed(VK_RETURN) {
                    let sel = START_SEL.load(Ordering::SeqCst).min(n - 1);
                    let (name, exe) = APPS[sel];
                    let ok = launch(exe);
                    println!(
                        "[shell] start menu: {name} -> {exe} ({})",
                        if ok { "launched" } else { "failed" }
                    );
                    START_OPEN.store(false, Ordering::SeqCst);
                }
                if pressed(VK_ESCAPE) {
                    START_OPEN.store(false, Ordering::SeqCst);
                }
            }
        }
        if SETTINGS_OPEN.load(Ordering::SeqCst) {
            unsafe {
                let pressed = |vk: usize| -> bool { GetAsyncKeyState(vk as i32) & 0x0001 != 0 };
                let n = SETTINGS_ROWS.len();
                if pressed(VK_DOWN_KEY) {
                    let sel = (SETTINGS_SEL.load(Ordering::SeqCst) + 1).min(n - 1);
                    SETTINGS_SEL.store(sel, Ordering::SeqCst);
                }
                if pressed(VK_UP_KEY) {
                    let sel = SETTINGS_SEL.load(Ordering::SeqCst).saturating_sub(1);
                    SETTINGS_SEL.store(sel, Ordering::SeqCst);
                }
                if pressed(VK_RETURN) {
                    let sel = SETTINGS_SEL.load(Ordering::SeqCst).min(n - 1);
                    let line = settings_step(&mut glass_config, sel);
                    println!("[shell] settings: {line}");
                    save_config(&glass_config);
                }
                if pressed(VK_ESCAPE) {
                    SETTINGS_OPEN.store(false, Ordering::SeqCst);
                }
            }
        }
        if SWITCH_OPEN.load(Ordering::SeqCst) {
            unsafe {
                let pressed = |vk: usize| -> bool { GetAsyncKeyState(vk as i32) & 0x0001 != 0 };
                let n = SWITCH_LIST.lock().map(|l| l.len()).unwrap_or(0);
                if n > 0 {
                    if pressed(VK_DOWN_KEY) {
                        let sel = (SWITCH_SEL.load(Ordering::SeqCst) + 1).min(n - 1);
                        SWITCH_SEL.store(sel, Ordering::SeqCst);
                    }
                    if pressed(VK_UP_KEY) {
                        let sel = SWITCH_SEL.load(Ordering::SeqCst).saturating_sub(1);
                        SWITCH_SEL.store(sel, Ordering::SeqCst);
                    }
                    if pressed(VK_RETURN) {
                        let sel = SWITCH_SEL.load(Ordering::SeqCst).min(n - 1);
                        if let Ok(list) = SWITCH_LIST.lock() {
                            if let Some(hwnd) = list.get(sel).copied() {
                                if hwnd != 0 {
                                    SetForegroundWindow(hwnd as Hwnd);
                                    println!("[shell] app switcher: switched to {hwnd:#x}");
                                }
                            }
                        }
                        SWITCH_OPEN.store(false, Ordering::SeqCst);
                    }
                    if pressed(VK_ESCAPE) {
                        SWITCH_OPEN.store(false, Ordering::SeqCst);
                    }
                }
            }
        }

        // soak mode: one surface per tick, all of them, forever
        if soak_ms > 0 && std::time::Instant::now() >= soak_next {
            soak_next = std::time::Instant::now() + Duration::from_millis(soak_ms);
            let name = match soak_step % 10 {
                0 => {
                    let o = !START_OPEN.load(Ordering::SeqCst);
                    START_OPEN.store(o, Ordering::SeqCst);
                    "start menu"
                }
                1 => {
                    let o = !SETTINGS_OPEN.load(Ordering::SeqCst);
                    SETTINGS_OPEN.store(o, Ordering::SeqCst);
                    "settings"
                }
                2 => {
                    let o = !SWITCH_OPEN.load(Ordering::SeqCst);
                    SWITCH_OPEN.store(o, Ordering::SeqCst);
                    "app switcher"
                }
                3 => {
                    let o = !OVERVIEW_OPEN.load(Ordering::SeqCst);
                    OVERVIEW_OPEN.store(o, Ordering::SeqCst);
                    "overview"
                }
                4 => {
                    let o = !LOCK_OPEN.load(Ordering::SeqCst);
                    LOCK_OPEN.store(o, Ordering::SeqCst);
                    "lock screen"
                }
                5 => {
                    let o = !FLYOUT_OPEN.load(Ordering::SeqCst);
                    FLYOUT_OPEN.store(o, Ordering::SeqCst);
                    "flyout"
                }
                6 => {
                    let o = !FILES_OPEN.load(Ordering::SeqCst);
                    FILES_OPEN.store(o, Ordering::SeqCst);
                    "file panel"
                }
                7 => {
                    let o = !SEARCH_OPEN.load(Ordering::SeqCst);
                    SEARCH_OPEN.store(o, Ordering::SeqCst);
                    "search"
                }
                8 => {
                    let o = !TRAY_OPEN.load(Ordering::SeqCst);
                    TRAY_OPEN.store(o, Ordering::SeqCst);
                    "tray card"
                }
                _ => {
                    let o = !LOUPE_OPEN.load(Ordering::SeqCst);
                    LOUPE_OPEN.store(o, Ordering::SeqCst);
                    "magnifier"
                }
            };
            soak_step += 1;
            println!("[shell] soak: toggled {name}");
        }

        // the weather: a 10-minute refresh, blocking on the poll only
        // the weather is fetched on the worker thread (WEATHER_TEXT); nothing
        // blocking on the message pump

        // the Wi-Fi status: a cached 5 s refresh (WlanQueryInterface is slow)
        bilva::trace!("loop {loop_trace}: wifi");
        if poll_due {
            let due = WIFI_UNTIL
                .lock()
                .map(|u| u.is_none_or(|t| std::time::Instant::now() >= t))
                .unwrap_or(true);
            if due {
                let w = wifi_status();
                if let Ok(mut c) = WIFI_CACHE.lock() {
                    *c = w;
                }
                if let Ok(mut u) = WIFI_UNTIL.lock() {
                    *u = Some(std::time::Instant::now() + Duration::from_secs(5));
                }
            }
        }

        // the OSD-triggered flyout closes after a few seconds
        if poll_due {
            if let Ok(mut until) = FLYOUT_UNTIL.lock() {
                if let Some(t) = *until {
                    if std::time::Instant::now() >= t {
                        *until = None;
                        FLYOUT_OPEN.store(false, Ordering::SeqCst);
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
                if START_OPEN.load(Ordering::SeqCst) {
                    for (i, (name, _)) in APPS.iter().enumerate().take(6) {
                        want[1 + i] = name.to_string();
                    }
                }
                if SETTINGS_OPEN.load(Ordering::SeqCst) {
                    for (i, label) in SETTINGS_ROWS.iter().enumerate() {
                        want[7 + i] = label.to_string();
                    }
                }
                for (i, note) in notifications.items.iter().enumerate().take(2) {
                    want[15 + i] = note.title.clone();
                }
                if DOCK_MENU.load(Ordering::SeqCst) != usize::MAX {
                    want[17] = DOCK_MENU_ROWS[0].to_string();
                    want[18] = DOCK_MENU_ROWS[1].to_string();
                }
                if SWITCH_OPEN.load(Ordering::SeqCst) {
                    if let Ok(g) = STATE.lock() {
                        if let Some(st) = g.as_ref() {
                            for (i, w) in st.windows.iter().take(8).enumerate() {
                                want[19 + i] = w.title.clone();
                            }
                        }
                    }
                }
                if LOCK_OPEN.load(Ordering::SeqCst) {
                    want[27] = clock_text.clone();
                }
                want[28] = local_date_text();
                want[29] = WEATHER_TEXT.lock().map(|w| w.clone()).unwrap_or_default();
                want[38] = MUSIC_TEXT.lock().map(|m| m.clone()).unwrap_or_default();
                want[39] = tray_status_label();
                want[40] = wifi_status_label();
                want[41] = battery_status_label();
                want[42] = clock_text.clone();
                if TRAY_OPEN.load(Ordering::SeqCst) {
                    if let Ok(icons) = TRAY_ICONS.lock() {
                        for (i, text) in icons.iter().take(8).enumerate() {
                            want[30 + i] = text.clone();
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
            if fg as isize != MENU_ICON_HWND.load(Ordering::SeqCst) {
                MENU_ICON_HWND.store(fg as isize, Ordering::SeqCst);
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
                            glass_config = config.glass.clone();
                            items = make_items(
                                &glass_config,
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
        let mut pointer = Point { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pointer) };
        // Spike H: the live wallpaper from the host, and the dock refracts it.
        // It follows the host's frame rate (20 Hz), not the 500 ms poll.
        let mut wallpaper_ready = false;
        if std::time::Instant::now() >= next_wallpaper {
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
        let start_open = START_OPEN.load(Ordering::SeqCst);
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
        let start_clicked = START_CLICK.swap(usize::MAX, Ordering::SeqCst);
        if start_clicked != usize::MAX {
            let (name, exe) = APPS[start_clicked % APPS.len()];
            let ok = launch(exe);
            println!(
                "[shell] start menu: {name} -> {exe} ({})",
                if ok { "launched" } else { "failed" }
            );
        }

        // the dock: magnified pills, with the element windows following.
        // A drag reorders DOCK_ORDER, so the dock list is rebuilt when it moves
        let order_now: Vec<usize> = DOCK_ORDER.lock().map(|o| o.clone()).unwrap_or_default();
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
        let dock_laid = bilva::dock::layout(&dock, Some(pointer.x as f32), 120.0, 1.6, 8.0);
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
        let clicked = DOCK_CLICK.swap(usize::MAX, Ordering::SeqCst);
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
        // the row sets that flow into each other (the liquid merge): (start, count)
        let mut flow_row_sets: Vec<(usize, usize)> = Vec::new();
        // the hover highlight: one tween for whichever row the pointer is over
        let any_hover = START_HOVER.load(Ordering::SeqCst) != usize::MAX
            || SETTINGS_HOVER.load(Ordering::SeqCst) != usize::MAX
            || SWITCH_HOVER.load(Ordering::SeqCst) != usize::MAX
            || DOCK_MENU_HOVER.load(Ordering::SeqCst) != usize::MAX;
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
                [wx as f32 + 110.0, wy as f32 + 70.0 - 32.0],
                [140.0, 35.0],
                28,
            ));
            if !WEATHER_TEXT.lock().map(|w| w.is_empty()).unwrap_or(true) {
                frame_items.push(atlas_text_item(
                    &glass_config,
                    [width as f32, height as f32],
                    [wx as f32 + 110.0, wy as f32 + 70.0 + 8.0],
                    [140.0, 35.0],
                    29,
                ));
            }
            if !MUSIC_TEXT.lock().map(|m| m.is_empty()).unwrap_or(true) {
                frame_items.push(atlas_text_item(
                    &glass_config,
                    [width as f32, height as f32],
                    [wx as f32 + 110.0, wy as f32 + 70.0 + 44.0],
                    [140.0, 35.0],
                    38,
                ));
            }
        }
        // the search panel fades and slides in on one tween (bilva::anim)
        search_anim.set(if SEARCH_OPEN.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let search_a = search_anim.step(frame_dt);
        if search_a > 0.01 {
            let search_start = frame_items.len();
            let slide = (1.0 - search_anim.eased()) * -24.0;
            let mut card = GlassParams::from_config(
                &glass_config,
                [width as f32, height as f32],
                [width as f32 / 2.0, height as f32 * 0.28],
                [720.0, 76.0],
            );
            card.e[1] = 30.0; // a softer corner radius for the search field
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
            let names: Vec<&str> = dock.iter().map(|d| d.name.as_str()).collect();
            let query = SEARCH_QUERY.lock().map(|q| q.clone()).unwrap_or_default();
            let ranked = bilva::search::rank(&query, &names);
            let card_rect = [
                (width as i32 / 2 - 360),
                (height as f32 * 0.28) as i32 + 48,
                720,
                20 + 44 * ranked.len() as i32,
            ];
            let mut results_card = GlassParams::from_config(
                &glass_config,
                [width as f32, height as f32],
                [
                    card_rect[0] as f32 + card_rect[2] as f32 / 2.0,
                    card_rect[1] as f32 + card_rect[3] as f32 / 2.0,
                ],
                [card_rect[2] as f32, card_rect[3] as f32],
            );
            results_card.e[1] = 20.0;
            frame_items.push(results_card);
            let results_rows_start = frame_items.len();
            frame_items.extend(card_rows(
                card_rect,
                ranked.len(),
                &glass_config,
                [width as f32, height as f32],
            ));
            flow_row_sets.push((results_rows_start, ranked.len()));
            // the arrow-key selection lights its row (like a hover, but steady:
            // it is the keyboard's selection, not the pointer's)
            let sel = SEARCH_SEL.load(Ordering::SeqCst);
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
        if let Ok(sel) = SELECT_RECT.lock() {
            if let Some(r) = *sel {
                let mut card = GlassParams::from_config(
                    &glass_config,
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
                    &glass_config,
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
            if MENU_ICON_HWND.load(Ordering::SeqCst) != 0 {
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
                    &glass_config,
                    [width as f32, height as f32],
                    [cx, 34.0],
                    [w - 6.0, 24.0],
                );
                pill.i[0] = 1.0; // a pill
                frame_items.push(pill);
                // the label on the pill (atlas row 39 + the item's index)
                frame_items.push(atlas_text_item(
                    &glass_config,
                    [width as f32, height as f32],
                    [cx, 34.0],
                    [w - 10.0, 20.0],
                    39 + i,
                ));
            }
        }
        flyout_anim.set(if FLYOUT_OPEN.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let flyout_anim_a = flyout_anim.step(frame_dt);
        if flyout_anim_a > 0.01 {
            let flyout_anim_start = frame_items.len();
            if FLYOUT_OPEN.load(Ordering::SeqCst) {
                // the volume flyout: placed above the tray icon (bottom right)
        bilva::trace!("loop {loop_trace}: volume flyout");
                let tray = [width as i32 - 60, height as i32 - 40, 24, 24];
                let r =
                    bilva::flyouts::place_above(tray, [320, 90], [width as i32, height as i32], 8);
                let cx = r[0] as f32 + r[2] as f32 / 2.0;
                let cy = r[1] as f32 + r[3] as f32 / 2.0;
                let card = GlassParams::from_config(
                    &glass_config,
                    [width as f32, height as f32],
                    [cx, cy],
                    [r[2] as f32, r[3] as f32],
                );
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
        switch_anim.set(if SWITCH_OPEN.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let switch_anim_a = switch_anim.step(frame_dt);
        if switch_anim_a > 0.01 {
            let switch_anim_start = frame_items.len();
            if SWITCH_OPEN.load(Ordering::SeqCst) {
                let wins: Vec<(isize, String)> = STATE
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
                if let Ok(mut list) = SWITCH_LIST.lock() {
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
                    let card = GlassParams::from_config(
                        &glass_config,
                        [width as f32, height as f32],
                        [
                            card_rect[0] as f32 + card_w as f32 / 2.0,
                            card_rect[1] as f32 + card_h as f32 / 2.0,
                        ],
                        [card_w as f32, card_h as f32],
                    );
                    frame_items.push(card);
                    let switch_rows_start = frame_items.len();
                    frame_items.extend(card_rows(
                        card_rect,
                        n,
                        &glass_config,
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
                    let hovered = SWITCH_HOVER.load(Ordering::SeqCst);
                    if hovered < n {
                        if let Some(row) = frame_items.get_mut(switch_rows_start + hovered) {
                            row.j[0] = 0.55 * hover_a;
                        }
                    }
                    let sel = SWITCH_SEL.load(Ordering::SeqCst);
                    if sel < n {
                        if let Some(row) = frame_items.get_mut(switch_rows_start + sel) {
                            row.j[0] = row.j[0].max(0.55);
                        }
                    }
                    for i in 0..n {
                        let cy = card_rect[1] as f32 + 16.0 + 44.0 * (i as f32 + 0.5);
                        // a 28 px preview chip from the thumbnail array
                        let mut chip = GlassParams::from_config(
                            &glass_config,
                            [width as f32, height as f32],
                            [card_rect[0] as f32 + 26.0, cy],
                            [28.0, 28.0],
                        );
                        chip.k[1] = (i + 1) as f32; // the thumbnail layer
                        frame_items.push(chip);
                        frame_items.push(atlas_text_item(
                            &glass_config,
                            [width as f32, height as f32],
                            [card_rect[0] as f32 + 12.0 + 80.0, cy],
                            [160.0, 40.0],
                            19 + i,
                        ));
                    }
                    if let Ok(list) = SWITCH_HWNDS.lock() {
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
        } else if let Ok(list) = SWITCH_HWNDS.lock() {
            for h in list.iter() {
                unsafe { ShowWindowAsync(*h as Hwnd, SW_HIDE) };
            }
        }
        let switch_clicked = SWITCH_CLICK.swap(usize::MAX, Ordering::SeqCst);
        if switch_clicked != usize::MAX {
            if let Ok(list) = SWITCH_LIST.lock() {
                if let Some(hwnd) = list.get(switch_clicked).copied() {
                    if hwnd != 0 {
                        unsafe { SetForegroundWindow(hwnd as Hwnd) };
                        println!("[shell] app switcher: switched to {hwnd:#x}");
                    }
                }
            }
            SWITCH_OPEN.store(false, Ordering::SeqCst);
        }

        // the magnifier: a lens at the pointer (shape 5, zoom 2.5)
        if LOUPE_OPEN.load(Ordering::SeqCst) {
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

        // the tray card: the icon texts ITrayNotify reported, one row each
        bilva::trace!("loop {loop_trace}: tray card");
        tray_anim.set(if TRAY_OPEN.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let tray_anim_a = tray_anim.step(frame_dt);
        if tray_anim_a > 0.01 {
            let tray_anim_start = frame_items.len();
            if TRAY_OPEN.load(Ordering::SeqCst) {
                let n = TRAY_ICONS.lock().map(|v| v.len()).unwrap_or(0).min(8);
                if n > 0 && !tray_captured {
                    tray_captured = true;
                    let mut shots = 0;
                    if let Ok(hicons) = TRAY_HICONS.lock() {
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
                    let card_h = 16 + 40 * n as i32;
                    let card_rect = [width as i32 - card_w - 20, 70, card_w, card_h];
                    let mut card = GlassParams::from_config(
                        &glass_config,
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
                        &glass_config,
                        [width as f32, height as f32],
                    ));
                    flow_row_sets.push((tray_rows_start, n));
                    for i in 0..n {
                        let cy = card_rect[1] as f32 + 16.0 + 40.0 * (i as f32 + 0.5);
                        // the icon itself, a 24 px chip from the thumbnail array
                        let mut chip = GlassParams::from_config(
                            &glass_config,
                            [width as f32, height as f32],
                            [card_rect[0] as f32 + 26.0, cy],
                            [24.0, 24.0],
                        );
                        chip.k[1] = (i + 1) as f32; // the thumbnail layer
                        frame_items.push(chip);
                        frame_items.push(atlas_text_item(
                            &glass_config,
                            [width as f32, height as f32],
                            [card_rect[0] as f32 + 12.0 + 76.0, cy],
                            [120.0, 30.0],
                            30 + i,
                        ));
                    }
                }
            }
            fade_slide(&mut frame_items, tray_anim_start, tray_anim_a, tray_anim.eased(), 12.0);
        }

        // the lock screen: a full-screen card with the clock
        bilva::trace!("loop {loop_trace}: lock screen");
        lock_anim.set(if LOCK_OPEN.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let lock_anim_a = lock_anim.step(frame_dt);
        if lock_anim_a > 0.01 {
            let lock_anim_start = frame_items.len();
            if LOCK_OPEN.load(Ordering::SeqCst) {
                let mut card = GlassParams::from_config(
                    &glass_config,
                    [width as f32, height as f32],
                    [width as f32 / 2.0, height as f32 / 2.0],
                    [width as f32, height as f32],
                );
                card.e[1] = 0.0; // square: it covers the screen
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

        start_anim.set(if START_OPEN.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let start_anim_a = start_anim.step(frame_dt);
        if start_anim_a > 0.01 {
            let start_anim_start = frame_items.len();
            if START_OPEN.load(Ordering::SeqCst) {
                // the start menu: a card with a row per app
                let card_rect = [24, height as i32 - 560, 420, 520];
                let mut card = GlassParams::from_config(
                    &glass_config,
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
                    8,
                    &glass_config,
                    [width as f32, height as f32],
                ));
                flow_row_sets.push((start_rows_start, 8));
                // the hover highlight: the row under the pointer lights up
                let hovered = START_HOVER.load(Ordering::SeqCst);
                if hovered < APPS.len() {
                    if let Some(row) = frame_items.get_mut(start_rows_start + hovered) {
                        row.j[0] = 0.55 * hover_a; // the press light, fading in
                    }
                }
                // the arrow-key selection is steady, like the search selection
                let sel = START_SEL.load(Ordering::SeqCst);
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
                        [card_rect[0] as f32 + 12.0 + 60.0, cy],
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
        settings_anim.set(if SETTINGS_OPEN.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let settings_anim_a = settings_anim.step(frame_dt);
        if settings_anim_a > 0.01 {
            let settings_anim_start = frame_items.len();
            if SETTINGS_OPEN.load(Ordering::SeqCst) {
                let card_rect = [
                    width as i32 - 500,
                    120,
                    440,
                    16 + 44 * SETTINGS_ROWS.len() as i32,
                ];
                let mut card = GlassParams::from_config(
                    &glass_config,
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
                    &glass_config,
                    [width as f32, height as f32],
                ));
                flow_row_sets.push((settings_rows_start, SETTINGS_ROWS.len()));
                let hovered = SETTINGS_HOVER.load(Ordering::SeqCst);
                if hovered < SETTINGS_ROWS.len() {
                    if let Some(row) = frame_items.get_mut(settings_rows_start + hovered) {
                        row.j[0] = 0.55 * hover_a;
                    }
                }
                let sel = SETTINGS_SEL.load(Ordering::SeqCst);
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
                        [card_rect[0] as f32 + 12.0 + 70.0, cy],
                        [140.0, 35.0],
                        7 + i,
                    ));
                }
                if let Ok(list) = SETTINGS_HWNDS.lock() {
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
        } else if let Ok(list) = SETTINGS_HWNDS.lock() {
            for h in list.iter() {
                unsafe { ShowWindowAsync(*h as Hwnd, SW_HIDE) };
            }
        }
        let settings_reset_row = SETTINGS_RCLICK.swap(usize::MAX, Ordering::SeqCst);
        if settings_reset_row < SETTINGS_ROWS.len() {
            let line = settings_reset(&mut glass_config, settings_reset_row);
            println!("[shell] settings: {line}");
            save_config(&glass_config);
        }
        let settings_clicked = SETTINGS_CLICK.swap(usize::MAX, Ordering::SeqCst);
        if settings_clicked != usize::MAX && settings_clicked < SETTINGS_ROWS.len() {
            let line = settings_step(&mut glass_config, settings_clicked);
            println!("[shell] settings: {line}");
            save_config(&glass_config);
        }
        files_anim.set(if FILES_OPEN.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let files_anim_a = files_anim.step(frame_dt);
        if files_anim_a > 0.01 {
            let files_anim_start = frame_items.len();
            if FILES_OPEN.load(Ordering::SeqCst) {
                // the file panel: the current directory, one row per entry
                let cur_dir = FILE_DIR.lock().map(|d| d.clone()).unwrap_or_default();
                // the listing is cached: re-read when the folder or the sort
                // column changes, or every 2 s (review 2 optimisation)
                let sort_key = FILE_SORT.load(Ordering::SeqCst);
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
                let card_rect = [width as i32 - 444, 120, 420, 40 + 44 * n as i32];
                let card = GlassParams::from_config(
                    &glass_config,
                    [width as f32, height as f32],
                    [
                        card_rect[0] as f32 + card_rect[2] as f32 / 2.0,
                        card_rect[1] as f32 + card_rect[3] as f32 / 2.0,
                    ],
                    [card_rect[2] as f32, card_rect[3] as f32],
                );
                frame_items.push(card);
                frame_items.extend(card_rows(
                    card_rect,
                    n,
                    &glass_config,
                    [width as f32, height as f32],
                ));
            }
            fade_slide(
                &mut frame_items,
                files_anim_start,
                files_anim_a,
                files_anim.eased(),
                -24.0,
            );
        }

        if !OVERVIEW_OPEN.load(Ordering::SeqCst) {
            overview_captured = false;
        }
        if !SWITCH_OPEN.load(Ordering::SeqCst) {
            switch_captured = false;
        }
        if !TRAY_OPEN.load(Ordering::SeqCst) {
            tray_captured = false;
        }
        overview_anim.set(if OVERVIEW_OPEN.load(Ordering::SeqCst) {
            1.0
        } else {
            0.0
        });
        let overview_anim_a = overview_anim.step(frame_dt);
        if overview_anim_a > 0.01 {
            let overview_anim_start = frame_items.len();
            if OVERVIEW_OPEN.load(Ordering::SeqCst) {
                let mut own: Vec<Hwnd> = vec![hwnd, element, notify_el, search_input, selector];
                own.extend(dock_elements.iter().copied());
                own.extend(start_elements.iter().copied());
                let win_list: Vec<(isize, bilva::overview::WindowPreview)> = STATE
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
        ));
        // the pull: the bubble's shadow melts down into the panel
        let pull = NOTIFY_PULL.load(Ordering::SeqCst);
        if pull > 0 {
            let card_w = 340.0f32;
            let card_h = 24.0 + 64.0 * notifications.items.len().max(1) as f32;
            let mut pull_item = GlassParams::from_config(
                &glass_config,
                [width as f32, height as f32],
                [width as f32 - 180.0, 64.0 + card_h / 2.0],
                [card_w, card_h],
            );
            pull_item.i[0] = 7.0; // the pull shape (PSPull)
            pull_item.i[3] = 16.0; // the melt radius
            pull_item.j[0] = 0.0; // the thread x
            pull_item.j[1] = pull as f32; // the pull distance
            frame_items.push(pull_item);
        }
        let dock_wallpaper = WALLPAPER_COUNTER.load(Ordering::SeqCst) != 0 || wallpaper_ready;
        let pressed_slot = DOCK_PRESSED.load(Ordering::SeqCst);
        let dock_start = frame_items.len();
        frame_items.extend(dock_laid.iter().enumerate().zip(dock.iter()).map(
            |((slot, &(cx, scale)), item)| {
                let size = item.width * scale;
                let mut p = GlassParams::from_config(
                    &glass_config,
                    [width as f32, height as f32],
                    [width as f32 / 2.0 + cx, height as f32 - 80.0],
                    [size, size],
                );
                p.i[0] = 1.0; // a pill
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
        let running: Vec<String> = STATE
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
            let iconic = STATE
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
        if let Ok(until) = DOCK_MENU_UNTIL.lock() {
            if let Some(t) = *until {
                if std::time::Instant::now() >= t {
                    DOCK_MENU.store(usize::MAX, Ordering::SeqCst);
                }
            }
        }
        let menu_slot = DOCK_MENU.load(Ordering::SeqCst);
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
            let card = GlassParams::from_config(
                &glass_config,
                [width as f32, height as f32],
                [
                    card_x as f32 + card_w as f32 / 2.0,
                    card_y as f32 + card_h as f32 / 2.0,
                ],
                [card_w as f32, card_h as f32],
            );
            frame_items.push(card);
            let dock_menu_rows_start = frame_items.len();
            frame_items.extend(card_rows(
                card_rect,
                DOCK_MENU_ROWS.len(),
                &glass_config,
                [width as f32, height as f32],
            ));
            flow_row_sets.push((dock_menu_rows_start, DOCK_MENU_ROWS.len()));
            let hovered = DOCK_MENU_HOVER.load(Ordering::SeqCst);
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
                    [card_rect[0] as f32 + 12.0 + 60.0, cy],
                    [120.0, 30.0],
                    17 + i,
                ));
            }
            if let Ok(list) = DOCK_MENU_HWNDS.lock() {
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
        } else if let Ok(list) = DOCK_MENU_HWNDS.lock() {
            for h in list.iter() {
                unsafe { ShowWindow(*h as Hwnd, SW_HIDE) };
            }
        }

        // a row of the dock menu was clicked
        // right-click on a start menu row: hide that app from the dock
        let rclicked = START_RCLICK.swap(usize::MAX, Ordering::SeqCst);
        if rclicked < APPS.len() {
            let (name, exe) = APPS[rclicked];
            if let Some(slot) = dock_exe.iter().position(|e| *e == exe) {
                if let Ok(mut order) = DOCK_ORDER.lock() {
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

        let row_clicked = DOCK_MENU_CLICK.swap(usize::MAX, Ordering::SeqCst);
        if row_clicked != usize::MAX {
            let slot = DOCK_MENU.load(Ordering::SeqCst);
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
                    if let Ok(g) = STATE.lock() {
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
                    if let Ok(mut order) = DOCK_ORDER.lock() {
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
            DOCK_MENU.store(usize::MAX, Ordering::SeqCst);
        }

        if performance_mode {
        bilva::trace!("loop {loop_trace}: performance mode");
            // u.k.w = 1: the shader's 8-tap performance path
            for p in frame_items.iter_mut() {
                p.k[3] = 1.0;
            }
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
        if let Ok(g) = STATE.lock() {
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
    if let Ok(order) = DOCK_ORDER.lock() {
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

    let hook = OSD_HOOK.load(Ordering::SeqCst);
    if hook != 0 {
        unsafe { UnhookWinEvent(hook) };
    }
    unsafe { DestroyWindow(hwnd) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_readme_hotkey_is_in_the_shell_source() {
        // the README's hotkey block and the RegisterHotKey table must agree:
        // every "Ctrl+Alt+X" the README lists is a string in this file
        let readme = include_str!("../../README.md");
        let src = include_str!("main.rs");
        let mut checked = 0;
        for line in readme.lines() {
            let t = line.trim_start_matches('#').trim();
            let combo = t.split_whitespace().next().unwrap_or("");
            let wanted = match combo.strip_prefix("Ctrl+Alt+") {
                Some(rest) => rest.len() == 1 || rest.starts_with("Shift+"),
                None => combo == "Alt+Space",
            };
            if !wanted {
                continue;
            }
            assert!(
                src.contains(combo),
                "the README lists {combo} but the shell never registers it"
            );
            checked += 1;
        }
        assert!(
            checked >= 12,
            "only {checked} hotkey lines found in the README — did the block change?"
        );
    }

    #[test]
    fn the_mean_brightness_separates_black_from_white() {
        let black = vec![0u8; 4 * 16];
        assert_eq!(mean_of(&black), 0.0);
        let mut white = vec![0u8; 4 * 16];
        for p in white.as_chunks_mut::<4>().0 {
            p[0] = 255;
            p[1] = 255;
            p[2] = 255;
            p[3] = 255;
        }
        assert!((mean_of(&white) - 255.0).abs() < 0.01);
        assert_eq!(mean_of(&[]), 0.0);
    }

    #[test]
    fn a_crop_takes_the_right_pixels() {
        // a 4x4 frame: the red channel is the x, the green channel the y
        let (w, h) = (4u32, 4u32);
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                rgba.extend_from_slice(&[x as u8, y as u8, 0, 255]);
            }
        }
        let crop = crop_rgba(&rgba, w, h, [1, 2, 2, 2]).expect("a 2x2 crop");
        assert_eq!(crop.len(), 2 * 2 * 4);
        assert_eq!(&crop[0..4], &[1, 2, 0, 255]); // (1,2)
        assert_eq!(&crop[4..8], &[2, 2, 0, 255]); // (2,2)
        assert_eq!(&crop[8..12], &[1, 3, 0, 255]); // (1,3)
    }

    #[test]
    fn a_crop_is_clamped_to_the_frame() {
        let rgba = vec![9u8; 4 * 16];
        let crop = crop_rgba(&rgba, 4, 4, [-2, -2, 3, 3]).expect("clamped crop");
        assert_eq!(crop.len(), 4);
        assert!(crop_rgba(&rgba, 4, 4, [10, 10, 4, 4]).is_none());
        assert!(crop_rgba(&rgba, 4, 4, [1, 1, 0, 0]).is_none());
    }

    #[test]
    fn a_screenshot_is_a_jpeg() {
        let path = std::env::temp_dir().join("bilva_test_frame.jpg");
        let path_str = path.to_string_lossy().to_string();
        let mut rgba = vec![0u8; 16 * 16 * 4];
        for (i, p) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            p[0] = (i * 7) as u8;
            p[1] = (i * 3) as u8;
            p[2] = 90;
            p[3] = 255;
        }
        write_jpeg(&path_str, &rgba, 16, 16).expect("write the jpeg");
        let bytes = std::fs::read(&path).expect("read it back");
        assert_eq!(&bytes[..2], &[0xff, 0xd8], "SOI");
        assert_eq!(&bytes[bytes.len() - 2..], &[0xff, 0xd9], "EOI");
        assert!(bytes.len() > 200 && bytes.len() < 20000, "{} bytes", bytes.len());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_glass_rects_grow_by_the_margin() {
        let mut p = GlassParams::rounded_rect([1920.0, 1080.0], [500.0, 300.0], [200.0, 100.0]);
        p.b = [200.0, 100.0, 0.0, 0.0];
        let rects = glass_rects(&[p], 70);
        assert_eq!(rects.len(), 1);
        // half size 100 x 50, margin 70 → 400..600 x 250..350, grown to 330..670 x 180..420
        assert_eq!(rects[0], (330, 180, 670, 420));
    }

    #[test]
    fn card_rows_sit_inside_the_card() {
        let cfg = bilva::config::GlassParams::default();
        let rows = card_rows([100, 200, 400, 20 + 44 * 3], 3, &cfg, [1920.0, 1080.0]);
        assert_eq!(rows.len(), 3);
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row.b[0], 376.0); // 400 - 24
            let expect_y = 200.0 + 16.0 + 44.0 * (i as f32 + 0.5);
            assert!((row.a[3] - expect_y).abs() < 0.01);
            assert_eq!(row.i[0], 1.0); // a pill
        }
    }

    #[test]
    fn the_menu_bar_shows_menus_when_there_are_any_and_the_title_otherwise() {
        let menus = vec!["File".to_string(), "Edit".to_string()];
        assert_eq!(
            menu_bar_text("Untitled", &menus, "12:30"),
            "File Edit  12:30"
        );
        assert_eq!(menu_bar_text("Untitled", &[], "12:30"), "Untitled  12:30");
    }

    #[test]
    fn the_font_shrinks_to_fit_a_long_menu_line() {
        let short = fit_px("12:30", 512, 96.0);
        let long = fit_px(
            "File Edit View Insert Format Tools Window Help  12:30",
            512,
            96.0,
        );
        assert!(short > long, "{short} vs {long}");
        assert!(long >= 18.0);
    }

    #[test]
    fn the_local_clock_reads_hh_mm() {
        let text = local_clock_text();
        assert_eq!(text.len(), 5, "{text}");
        assert_eq!(&text[2..3], ":");
        assert!(text[..2].chars().all(|c| c.is_ascii_digit()), "{text}");
        assert!(text[3..].chars().all(|c| c.is_ascii_digit()), "{text}");
    }

    #[test]
    fn the_text_sdf_is_negative_inside_the_glyph_and_positive_outside() {
        let bytes = std::fs::read("../bilva-wallpaper/assets/DejaVuSansMono.ttf")
            .or_else(|_| std::fs::read("bilva-wallpaper/assets/DejaVuSansMono.ttf"))
            .expect("the font");
        let values = text_sdf(&bytes, "12:30", 96.0, 512, 128);
        assert_eq!(values.len(), 512 * 128);
        let inside = values.iter().filter(|v| **v < 0.0).count();
        let outside = values.iter().filter(|v| **v > 0.0).count();
        assert!(
            inside > 500,
            "the glyphs should have ink: {inside} negative texels"
        );
        assert!(
            outside > 1000,
            "and air around them: {outside} positive texels"
        );
    }
}
