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

mod atlas;
mod items;
mod shell;
mod shots;
mod sources;
mod win;
mod winrt;
mod wndprocs;

use atlas::*;
use items::*;
use shell::*;
use shots::*;
use sources::*;
use win::*;
use winrt::*;
use wndprocs::*;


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


/// The area-selection drag: where it started, the rectangle so far, and the
/// rectangle to save when the button is released.
static SELECT_START: std::sync::Mutex<Option<[i32; 2]>> = std::sync::Mutex::new(None);
static SELECT_RECT: std::sync::Mutex<Option<[i32; 4]>> = std::sync::Mutex::new(None);
static SELECT_DONE: AtomicBool = AtomicBool::new(false);
static SELECTOR_HWND: AtomicIsize = AtomicIsize::new(0);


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


const ABM_NEW: u32 = 0;
const ABM_REMOVE: u32 = 1;
const ABM_QUERYPOS: u32 = 2;
const ABM_SETPOS: u32 = 3;
const ABE_TOP: u32 = 1;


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

/// GUID_ACDC_POWER_SOURCE {5d3e9a59-e9d5-4b00-a6bd-ff34ff516548}
const GUID_ACDC_POWER_SOURCE: Guid = Guid {
    data1: 0x5d3e_9a59,
    data2: 0xe9d5,
    data3: 0x4b00,
    data4: [0xa6, 0xbd, 0xff, 0x34, 0xff, 0x51, 0x65, 0x48],
};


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


const MF_BYPOSITION: u32 = 0x0400;


/// The text atlas: `TEXT_ROWS` rows of 512x128 SDF, one row per label.
/// Row 0 is the menu-bar text, 1..=6 the start menu, 7..=14 the settings,
/// 15..=16 the notifications, 17..=18 the dock menu, 19..=26 the app switcher,
/// 27 the lock screen clock, 28 the date, 29 the weather, 30..=37 the tray
/// card, 38 the music line, 39..=42 the status labels, 44..=53 the file panel.
const TEXT_ROWS: usize = 54;


/// The foreground window whose icon is in thumbnail layer 8 (0 = none yet).
static MENU_ICON_HWND: AtomicIsize = AtomicIsize::new(0);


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


/// The now-playing line the widget shows ("Title - Artist"), empty when
/// nothing is playing.
static MUSIC_TEXT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());


/// How many Windows notifications the listener reported, and a flag for the
/// loop to turn a change into a note.
static WINDOWS_NOTIFS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
static WINDOWS_NOTIFS_CHANGED: AtomicBool = AtomicBool::new(false);


/// The weather widget's line, refreshed every 10 minutes with a plain HTTP
/// GET to wttr.in (`?format=j1`) over WinHTTP; empty until the first reply.
static WEATHER_TEXT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());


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


/// A click on the notification card dismisses the newest note.
static NOTIFY_CLICKED: AtomicBool = AtomicBool::new(false);

/// Spike H: the live wallpaper frame shared by the wallpaper host
/// (`Local\BilvaWallpaper`: 16-byte header + RGBA pixels).
const WALLPAPER_MAP: &str = "Local\\BilvaWallpaper";
static WALLPAPER_VIEW: AtomicIsize = AtomicIsize::new(0);
static WALLPAPER_COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);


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


/// The Wi-Fi status, cached: the WlanQueryInterface call takes ~200 ms, so it
/// is cached for 5 s (the poll itself runs every 500 ms), never read per frame.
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


const TME_LEAVE: u32 = 0x0000_0002;
const WM_MOUSELEAVE: u32 = 0x02A3;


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


/// The dock element windows, in dock order, and the index clicked.
static DOCK_HWNDS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
static DOCK_CLICK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);


/// The notification bubble's pull: the pointer drags it down and the panel
/// melts out of it (BubuOS's PSPull). 0 = not pulling.
static NOTIFY_PULL: AtomicI32 = AtomicI32::new(0);
/// Right-click on the bubble: dismiss all of them.
static NOTIFY_DISMISS_ALL: AtomicBool = AtomicBool::new(false);
static NOTIFY_PULL_START: AtomicI32 = AtomicI32::new(0);


/// WDA_EXCLUDEFROMCAPTURE — measured 2027-01-01 on this machine: an excluded
/// window (layered or a DComp swap chain) leaves the **desktop** in the
/// capture behind it (nonblack 0.996 / 0.998), so the glass never sees itself
/// and the backdrop stays live behind it.
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;

/// Did the overlay accept `WDA_EXCLUDEFROMCAPTURE`? If not, the refresh skips
/// the glass rectangles instead (the old behaviour).
static OVERLAY_EXCLUDED: AtomicBool = AtomicBool::new(false);


const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;


fn main() {
    // a panic inside the window procedures aborts the process: print it on
    // stdout too, so the console log shows what happened
    std::panic::set_hook(Box::new(|info| {
        println!("[shell] PANIC: {info}");
    }));

    // -crx [path]: a headless preview of the glass with the current config
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "-crx") {
        // -crx [out.jpg] [surface] — or -crx batch|images [dir]: a word ending
        // in .jpg/.jpeg or holding a path separator is the file (or the batch
        // directory), the first bare word is the surface name
        let mut path: Option<String> = None;
        let mut surface: Option<String> = None;
        for a in args.iter().skip(i + 1) {
            let lower = a.to_lowercase();
            if lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || a.contains('/')
                || a.contains('\\')
            {
                path = Some(a.clone());
            } else if surface.is_none() {
                surface = Some(lower);
            } else {
                path = Some(a.clone());
            }
        }
        let surface = surface.unwrap_or_else(|| "menu".to_string());
        if surface == "batch" || surface == "images" {
            let dir = path.unwrap_or_else(|| "images".to_string());
            match crx_batch(&dir) {
                Ok(msg) => println!("[shell] -crx: {msg}"),
                Err(e) => eprintln!("[shell] -crx failed: {e}"),
            }
            return;
        }
        let path = path.unwrap_or_else(|| "bilva-preview.jpg".to_string());
        match crx_preview(&path, &surface) {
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_readme_hotkey_is_in_the_shell_source() {
        // the README's hotkey block and the RegisterHotKey table must agree:
        // every "Ctrl+Alt+X" the README lists is a string in the shell's
        // source (main.rs has the constants, shell.rs the registration table)
        let readme = include_str!("../../README.md");
        let src = [include_str!("main.rs"), include_str!("shell.rs")].join("\n");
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
