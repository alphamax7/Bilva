use std::cell::RefCell;
use std::ffi::c_void;
use std::os::raw::c_int;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crate::{Renderer, HEIGHT, WIDTH};

// --------------------------------------------------------------- win32 types
type HWND = isize;
type HDC = isize;
type HINSTANCE = isize;
type HMODULE = isize;
type HICON = isize;
type HCURSOR = isize;
type HBRUSH = isize;
type HMENU = isize;
type LPCWSTR = *const u16;
type LPVOID = *mut c_void;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type BOOL = c_int;
type UINT = u32;
type DWORD = u32;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct POINT {
    x: i32,
    y: i32,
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

/// The shared frame the shell reads for Spike H (glass over the live
/// wallpaper): 16-byte header (width, height, counter, pad) + RGBA pixels.
const MAP_NAME: &str = "Local\\BilvaWallpaper";
static MAP_VIEW: AtomicIsize = AtomicIsize::new(0);

fn publish_frame(frame: &[u8]) {
    unsafe {
        let mut view = MAP_VIEW.load(Ordering::SeqCst) as *mut c_void;
        if view.is_null() {
            let name = wide(MAP_NAME);
            let size = 16 + frame.len();
            let map = CreateFileMappingW(-1, ptr::null_mut(), 0x04, 0, size as u32, name.as_ptr());
            if map == 0 {
                return;
            }
            view = MapViewOfFile(map, 0x001F_0003, 0, 0, size); // FILE_MAP_READ | FILE_MAP_WRITE
            if view.is_null() {
                return;
            }
            MAP_VIEW.store(view as isize, Ordering::SeqCst);
        }
        let hdr = view as *mut u32;
        *hdr = WIDTH;
        *hdr.add(1) = HEIGHT;
        // sequence: odd while the frame is being written, even when complete
        let seq = (*hdr.add(2) | 1).wrapping_add(2);
        *hdr.add(2) = seq;
        let dst = (view as *mut u8).add(16);
        for (i, p) in frame.as_chunks::<4>().0.iter().enumerate() {
            let o = i * 4;
            *dst.add(o) = p[2];
            *dst.add(o + 1) = p[1];
            *dst.add(o + 2) = p[0];
            *dst.add(o + 3) = 255;
        }
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        *hdr.add(2) = seq + 1; // even: the frame is complete
    }
}

/// On battery the wallpaper draws every other tick (the lighter path).
static BATTERY_TICK: AtomicBool = AtomicBool::new(false);
static ON_BATTERY: AtomicBool = AtomicBool::new(false);

fn on_battery() -> bool {
    let mut st = SystemPowerStatus::default();
    unsafe {
        if GetSystemPowerStatus(&mut st) == 0 {
            return false;
        }
    }
    st.ac_line_status == 0
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MonitorInfo {
    cb_size: u32,
    monitor: RECT,
    work: RECT,
    flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MSG {
    hwnd: HWND,
    message: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
    time: DWORD,
    pt: POINT,
}

impl Default for MSG {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    erase: BOOL,
    rc: RECT,
    restore: BOOL,
    inc: BOOL,
    reserved: [u8; 32],
}

#[repr(C)]
struct WNDCLASSW {
    style: UINT,
    wnd_proc: Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>,
    cls_extra: c_int,
    wnd_extra: c_int,
    instance: HINSTANCE,
    icon: HICON,
    cursor: HCURSOR,
    background: HBRUSH,
    menu: LPCWSTR,
    class_name: LPCWSTR,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    size: DWORD,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: DWORD,
    size_image: DWORD,
    x_ppm: i32,
    y_ppm: i32,
    clr_used: DWORD,
    clr_important: DWORD,
}

// ------------------------------------------------------------------- win32
#[link(name = "user32")]
extern "system" {
    fn FindWindowW(class: LPCWSTR, name: LPCWSTR) -> HWND;
    fn RegisterWindowMessageW(name: LPCWSTR) -> UINT;
    fn FindWindowExW(parent: HWND, after: HWND, class: LPCWSTR, name: LPCWSTR) -> HWND;
    fn EnumChildWindows(
        parent: HWND,
        cb: Option<unsafe extern "system" fn(HWND, LPARAM) -> BOOL>,
        lparam: LPARAM,
    ) -> BOOL;
    fn GetClassNameW(hwnd: HWND, buf: *mut u16, len: c_int) -> c_int;
    fn SendMessageTimeoutW(
        hwnd: HWND,
        msg: UINT,
        wparam: WPARAM,
        lparam: LPARAM,
        flags: UINT,
        timeout: UINT,
        result: *mut usize,
    ) -> LRESULT;
    fn RegisterClassW(class: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(
        ex_style: DWORD,
        class: LPCWSTR,
        name: LPCWSTR,
        style: DWORD,
        x: c_int,
        y: c_int,
        width: c_int,
        height: c_int,
        parent: HWND,
        menu: HMENU,
        instance: HINSTANCE,
        param: LPVOID,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    fn SetParent(hwnd: HWND, parent: HWND) -> HWND;
    fn SetWindowLongW(hwnd: HWND, index: c_int, value: i32) -> i32;
    fn GetParent(hwnd: HWND) -> HWND;
    fn GetForegroundWindow() -> HWND;
    fn EnumDisplayMonitors(
        hdc: *mut c_void,
        clip: *const RECT,
        proc_: Option<unsafe extern "system" fn(HWND, *mut c_void, *mut RECT, isize) -> i32>,
        data: isize,
    ) -> i32;
    fn GetMonitorInfoW(monitor: HWND, info: *mut MonitorInfo) -> i32;
    fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> BOOL;
    fn RegisterHotKey(hwnd: HWND, id: i32, modifiers: UINT, vk: UINT) -> BOOL;
    fn ShowWindow(hwnd: HWND, cmd: c_int) -> BOOL;
    fn SetWindowPos(
        hwnd: HWND,
        after: HWND,
        x: c_int,
        y: c_int,
        cx: c_int,
        cy: c_int,
        flags: UINT,
    ) -> BOOL;
    fn DestroyWindow(hwnd: HWND) -> BOOL;
    fn SetLayeredWindowAttributes(hwnd: HWND, key: DWORD, alpha: u8, flags: DWORD) -> BOOL;
    fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: BOOL) -> BOOL;
    fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> BOOL;
    fn GetCursorPos(point: *mut POINT) -> BOOL;
    fn ScreenToClient(hwnd: HWND, point: *mut POINT) -> BOOL;
    fn GetSystemMetrics(index: c_int) -> c_int;
    fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    fn CreateFileMappingW(
        file: isize,
        attrs: *mut c_void,
        protect: u32,
        high: u32,
        low: u32,
        name: *const u16,
    ) -> isize;
    fn MapViewOfFile(
        mapping: isize,
        access: u32,
        off_high: u32,
        off_low: u32,
        bytes: usize,
    ) -> *mut c_void;
    fn SetProcessDPIAware() -> BOOL;
    fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: UINT, max: UINT) -> BOOL;
    fn TranslateMessage(msg: *const MSG) -> BOOL;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    fn PostQuitMessage(code: c_int);
    fn PostMessageW(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> BOOL;
    fn SetWinEventHook(
        event_min: u32,
        event_max: u32,
        module: HMODULE,
        proc_: Option<unsafe extern "system" fn(isize, u32, HWND, i32, i32, u32, u32)>,
        process: u32,
        thread: u32,
        flags: u32,
    ) -> isize;
    fn SetTimer(hwnd: HWND, id: usize, interval: UINT, proc_: LPVOID) -> usize;
    fn GetLastError() -> DWORD;
}

#[link(name = "gdi32")]
extern "system" {
    fn StretchDIBits(
        hdc: HDC,
        x_dst: c_int,
        y_dst: c_int,
        w_dst: c_int,
        h_dst: c_int,
        x_src: c_int,
        y_src: c_int,
        w_src: c_int,
        h_src: c_int,
        bits: *const c_void,
        bmi: *const BITMAPINFOHEADER,
        usage: UINT,
        rop: DWORD,
    ) -> c_int;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: LPCWSTR) -> HMODULE;
    fn GetCurrentProcess() -> isize;
    fn SetPriorityClass(process: isize, class: DWORD) -> BOOL;
    fn SetThreadExecutionState(flags: DWORD) -> DWORD;
    fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(u32) -> BOOL>,
        add: BOOL,
    ) -> BOOL;
}

// ---------------------------------------------------------------- constants
const WS_CHILD: DWORD = 0x4000_0000;
const WS_POPUP: DWORD = 0x8000_0000;
const WS_VISIBLE: DWORD = 0x1000_0000;
const WS_EX_LAYERED: DWORD = 0x0008_0000;
const WS_EX_NOACTIVATE: DWORD = 0x0800_0000;
const GWL_STYLE: c_int = -16;
const LWA_ALPHA: DWORD = 2;

const HWND_BOTTOM: HWND = 1;
const SWP_NOSIZE: UINT = 0x0001;
const SWP_NOMOVE: UINT = 0x0002;
const SWP_NOZORDER: UINT = 0x0004;
const SWP_NOACTIVATE: UINT = 0x0010;
const SWP_FRAMECHANGED: UINT = 0x0020;

const WM_PAINT: UINT = 0x000F;
const WM_TIMER: UINT = 0x0113;
const WM_CLOSE: UINT = 0x0010;
const WM_DESTROY: UINT = 0x0002;
const WM_ERASEBKGND: UINT = 0x0014;
const WM_NCCREATE: UINT = 0x0081;
const WM_CREATE: UINT = 0x0001;

// the virtual screen: every monitor side by side (multi-monitor, TODO Phase 2)
const SM_XVIRTUALSCREEN: c_int = 76;
const SM_YVIRTUALSCREEN: c_int = 77;
const SM_CXVIRTUALSCREEN: c_int = 78;
const SM_CYVIRTUALSCREEN: c_int = 79;
const SM_REMOTESESSION: c_int = 0x1000;

/// The escape hatch: Ctrl+Alt+Shift+Q quits (`TODO.md` Phase 5).
const WM_HOTKEY: UINT = 0x0312;
const WM_DISPLAYCHANGE: UINT = 0x007E;
const HOTKEY_QUIT: i32 = 1;
const MOD_ALT: UINT = 0x0001;
const MOD_CONTROL: UINT = 0x0002;
const MOD_SHIFT: UINT = 0x0004;
const MOD_NOREPEAT: UINT = 0x4000;
const VK_Q: UINT = 0x51;
const HIGH_PRIORITY_CLASS: DWORD = 0x0000_0080;
const ES_CONTINUOUS: DWORD = 0x8000_0000;
const ES_SYSTEM_REQUIRED: DWORD = 0x0000_0001;
const SRCCOPY: DWORD = 0x00CC_0020;

// -------------------------------------------------------------------- state
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
/// Every wallpaper window (one per monitor); the first is MAIN_HWND.
static MONITOR_HWNDS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());

/// The id of the shell's `TaskbarCreated` message — Explorer broadcasts it
/// whenever it restarts (`PROBLEMS.md` §7). 0 until it is registered.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

/// The shell windows the window is slotted into, so the destroy hook can tell
/// when the shell is rebuilt (PROBLEMS.md §7, step 3).
static SHELL_PROGMAN: AtomicIsize = AtomicIsize::new(0);
static SHELL_WORKER: AtomicIsize = AtomicIsize::new(0);

/// `EVENT_OBJECT_DESTROY` from the WinEvent hook, posted to the window thread.
const EVENT_OBJECT_DESTROY: u32 = 0x8001;
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
const WM_APP_RESLOT: UINT = 0x8001;

thread_local! {
    static STATE: RefCell<Option<Host>> = const { RefCell::new(None) };
}

struct Host {
    renderer: Renderer,
    start: Instant,
    /// Origin of the virtual screen (left-most, top-most monitor).
    screen_x: i32,
    screen_y: i32,
    /// Size of the whole virtual screen, every monitor together.
    screen_w: i32,
    screen_h: i32,
    frame: Vec<u8>, // BGRA, HEIGHT * WIDTH * 4
    bmi: BITMAPINFOHEADER,
    profile_start: Instant,
    frames: u32,
    render_ms: f64,
    paint_ms: f64,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), 128) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    (*(lparam as *mut Vec<HWND>)).push(hwnd);
    1
}

/// The desktop's own SHELLDLL_DefView - never one belonging to a File Explorer
/// window, which also contains one.
fn desktop_defview(progman: HWND) -> HWND {
    let mut kids: Vec<HWND> = Vec::new();
    unsafe {
        EnumChildWindows(
            progman,
            Some(collect),
            &mut kids as *mut Vec<HWND> as LPARAM,
        )
    };
    for k in kids {
        if class_name(k) == "SHELLDLL_DefView" {
            return k;
        }
    }
    0
}

/// Below the icons, with the shell's wallpaper WorkerW underneath us.
fn place(hwnd: HWND, def_view: HWND, worker: HWND) {
    unsafe {
        if def_view != 0 {
            SetWindowPos(
                hwnd,
                def_view,
                0,
                0,
                0,
                0,
                SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
            );
        }
        if worker != 0 {
            SetWindowPos(
                worker,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
            );
        }
    }
}

// ------------------------------------------------------------------ painting
/// A monitor was added, removed or resized: re-measure the virtual screen and
/// move the window over it (multi-monitor, TODO Phase 2).
fn on_display_change(hwnd: HWND) {
    let (x, y, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if w <= 0 || h <= 0 {
        return;
    }
    STATE.with(|cell| {
        if let Some(host) = cell.borrow_mut().as_mut() {
            host.screen_x = x;
            host.screen_y = y;
            host.screen_w = w;
            host.screen_h = h;
        }
    });
    // move every window onto its monitor again (the monitor list may have
    // changed: fewer monitors → the extra windows are hidden)
    let mons = monitor_rects();
    unsafe {
        let list: Vec<HWND> = MONITOR_HWNDS
            .lock()
            .map(|l| l.iter().map(|h| *h as HWND).collect())
            .unwrap_or_else(|_| vec![hwnd]);
        if list.len() <= 1 {
            SetWindowPos(hwnd, 0, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            InvalidateRect(hwnd, ptr::null(), 0);
        } else {
            for (i, h) in list.iter().enumerate() {
                match mons.get(i) {
                    Some(m) => {
                        let (mw, mh) = ((m[2] - m[0]).max(1), (m[3] - m[1]).max(1));
                        ShowWindow(*h, 5);
                        SetWindowPos(*h, 0, m[0], m[1], mw, mh, SWP_NOZORDER | SWP_NOACTIVATE);
                        InvalidateRect(*h, ptr::null(), 0);
                    }
                    None => {
                        ShowWindow(*h, 0); // SW_HIDE: this monitor is gone
                    }
                }
            }
        }
    }
    println!(
        "[wallpaper] display changed: virtual screen {w}x{h} at ({x},{y}), {} monitor(s)",
        mons.len()
    );
}

fn draw_frame(hwnd: HWND) {
    if PAUSED.load(Ordering::SeqCst) {
        return; // a fullscreen app or the lock screen is in front
    }
    STATE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let host = match borrow.as_mut() {
            Some(h) => h,
            None => return,
        };

        let start = Instant::now();
        // the first frame is traced step by step: a crash right after the
        // host starts is located by the last of these lines
        let frame_no = FRAMES.fetch_add(1, Ordering::SeqCst) + 1;
        let first = frame_no <= 3; // trace the first three frames
        if first {
            bilva::trace!("host: frame {frame_no}: render");
        }

        let mut point = POINT::default();
        unsafe {
            GetCursorPos(&mut point);
            ScreenToClient(hwnd, &mut point);
        }
        let t = host.start.elapsed().as_secs_f32();
        let mx = (point.x - host.screen_x) as f32 * WIDTH as f32 / host.screen_w as f32;
        let my = (point.y - host.screen_y) as f32 * HEIGHT as f32 / host.screen_h as f32;

        host.renderer.render(t, Some((mx, my)));
        if first {
            bilva::trace!("host: frame {frame_no}: read back");
        }
        let rgba = host.renderer.read_pixels();
        if first {
            bilva::trace!("host: frame {frame_no}: read {} bytes", rgba.len());
        }

        for (dst, src) in host
            .frame
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(rgba.as_chunks::<4>().0)
        {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        }
        if first {
            bilva::trace!("host: frame {frame_no}: publish");
        }
        publish_frame(&host.frame);
        host.render_ms += start.elapsed().as_secs_f64() * 1000.0;
        host.frames += 1;

        if first {
            bilva::trace!("host: frame {frame_no}: invalidate");
        }
        unsafe {
            if let Ok(list) = MONITOR_HWNDS.lock() {
                if list.is_empty() {
                    InvalidateRect(hwnd, ptr::null(), 0);
                } else {
                    for h in list.iter() {
                        InvalidateRect(*h as HWND, ptr::null(), 0);
                    }
                }
            }
        }

        let now = Instant::now();
        let elapsed = now.duration_since(host.profile_start).as_secs_f64();
        if elapsed >= 5.0 {
            let frames = host.frames as f64;
            println!(
                "[wallpaper] {:.1} fps, render {:.1} ms, paint {:.1} ms",
                frames / elapsed,
                host.render_ms / frames,
                host.paint_ms / frames,
            );
            host.profile_start = now;
            host.frames = 0;
            host.render_ms = 0.0;
            host.paint_ms = 0.0;
        }
    });
}

fn paint(hwnd: HWND) {
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let start = Instant::now();

        let first_paint = !PAINTED.swap(true, Ordering::SeqCst);
        if first_paint {
            bilva::trace!("host: first paint: begin");
        }
        STATE.with(|cell| {
            if let Some(host) = cell.borrow_mut().as_mut() {
                // this window's slice of the virtual-screen frame: with one
                // window per monitor each paints only its own monitor
                let mut wr: RECT = std::mem::zeroed();
                GetWindowRect(hwnd, &mut wr);
                let ww = (wr.right - wr.left).max(1);
                let wh = (wr.bottom - wr.top).max(1);
                let sx = host.screen_x;
                let sy = host.screen_y;
                let sw = host.screen_w.max(1);
                let sh = host.screen_h.max(1);
                let src_x = ((wr.left - sx) as f32 * WIDTH as f32 / sw as f32) as c_int;
                let src_y = ((wr.top - sy) as f32 * HEIGHT as f32 / sh as f32) as c_int;
                let src_w = ((ww as f32 * WIDTH as f32 / sw as f32) as c_int).max(1);
                let src_h = ((wh as f32 * HEIGHT as f32 / sh as f32) as c_int).max(1);
                StretchDIBits(
                    hdc,
                    0,
                    0,
                    ww,
                    wh,
                    src_x,
                    src_y,
                    src_w,
                    src_h,
                    host.frame.as_ptr() as *const c_void,
                    &host.bmi,
                    0,
                    SRCCOPY,
                );
                host.paint_ms += start.elapsed().as_secs_f64() * 1000.0;
                if first_paint {
                    bilva::trace!("host: first paint: stretched");
                }
            }
        });

        EndPaint(hwnd, &ps);
        if first_paint {
            bilva::trace!("host: first paint: done");
        }
    }
}

/// Re-find the shell's desktop and put the window back in its slot. Called by
/// the 1 s watchdog and whenever Explorer restarts (`TaskbarCreated`).
///
/// If Explorer is between shells there is no Progman yet: the watchdog runs
/// again in a second, so this is the retry with a deadline (`PROBLEMS.md` §7).
fn reslot(hwnd: HWND) {
    let progman = unsafe { FindWindowW(wide("Progman").as_ptr(), ptr::null()) };
    if progman == 0 {
        return;
    }
    let worker = unsafe { FindWindowExW(progman, 0, wide("WorkerW").as_ptr(), ptr::null()) };
    SHELL_PROGMAN.store(progman, Ordering::SeqCst);
    SHELL_WORKER.store(worker, Ordering::SeqCst);
    let mut wins: Vec<HWND> = vec![hwnd];
    if let Ok(list) = MONITOR_HWNDS.lock() {
        for h in list.iter() {
            let h = *h as HWND;
            if h != 0 && !wins.contains(&h) {
                wins.push(h);
            }
        }
    }
    unsafe {
        let def_view = desktop_defview(progman);
        for w in wins {
            if GetParent(w) != progman {
                SetParent(w, progman);
            }
            place(w, def_view, worker);
        }
    }
}

/// A shell window was destroyed — Explorer is restarting. Post the re-slot to
/// the window thread; the WinEvent callback runs on this thread's message
/// loop, so it must not do the work itself.
#[allow(clippy::too_many_arguments)] // the WinEventProc signature
unsafe extern "system" fn on_object_destroy(
    _hook: isize,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event != EVENT_OBJECT_DESTROY {
        return;
    }
    if hwnd == SHELL_WORKER.load(Ordering::SeqCst) || hwnd == SHELL_PROGMAN.load(Ordering::SeqCst) {
        let main = MAIN_HWND.load(Ordering::SeqCst);
        if main != 0 && main != hwnd {
            PostMessageW(main, WM_APP_RESLOT, 0, 0);
        }
    }
}

// ----------------------------------------------------------------- pause rule
// PROBLEMS.md §6: pause on a D3D fullscreen app or presentation mode (and on
// the locked screen); the QUNS_BUSY heuristic stays off.

#[link(name = "shell32")]
extern "system" {
    fn SHQueryUserNotificationState(state: *mut u32) -> i32;
}

static PAUSED: AtomicBool = AtomicBool::new(false);

/// Ask Windows whether something fullscreen is in front, and remember it.
/// Runs on the 1 s watchdog timer.
fn update_pause() {
    let mut raw: u32 = 0;
    let hr = unsafe { SHQueryUserNotificationState(&mut raw) };
    let reported = hr == 0
        && match bilva::pause::NotificationState::from_raw(raw) {
            Some(state) => bilva::pause::should_pause(state, bilva::pause::PauseRules::default()),
            None => false,
        };
    // the geometric fallback: some games leave the notification state alone
    let remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 };
    let paused = reported || remote || foreground_covers_the_screen();
    PAUSED.store(paused, Ordering::SeqCst);
}

/// Is the foreground window a fullscreen one? Checked against the primary
/// monitor with a 2 px tolerance for a borderless window's overshoot.
unsafe extern "system" fn collect_monitor(
    monitor: HWND,
    _hdc: *mut c_void,
    _rect: *mut RECT,
    data: isize,
) -> i32 {
    let list = &mut *(data as *mut Vec<[i32; 4]>);
    let mut info = MonitorInfo {
        cb_size: std::mem::size_of::<MonitorInfo>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut info) != 0 {
        list.push([
            info.monitor.left,
            info.monitor.top,
            info.monitor.right,
            info.monitor.bottom,
        ]);
    }
    1
}

/// Every monitor's rectangle in virtual-screen pixels.
fn monitor_rects() -> Vec<[i32; 4]> {
    let mut list: Vec<[i32; 4]> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect_monitor),
            &mut list as *mut Vec<[i32; 4]> as isize,
        );
    }
    list
}

fn foreground_covers_the_screen() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 || hwnd == MAIN_HWND.load(Ordering::SeqCst) {
            return false;
        }
        // the desktop itself covers the screen — focusing it is not a game
        let mut cls = [0u16; 64];
        let n = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as c_int).max(0) as usize;
        let class = String::from_utf16_lossy(&cls[..n.min(cls.len())]);
        if bilva::pause::is_desktop_class(&class) {
            return false;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return false;
        }
        let win = [rect.left, rect.top, rect.right, rect.bottom];
        // per monitor: a game on one monitor covers that monitor, not the union
        let monitors = monitor_rects();
        if monitors.is_empty() {
            return false;
        }
        bilva::pause::covers_any_monitor(win, &monitors, 2)
    }
}

// -------------------------------------------------------------- window proc
unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Explorer restarted: the old Progman, DefView and WorkerW are gone, so
    // re-slot into the new shell as soon as it has one.
    let taskbar_created = TASKBAR_CREATED.load(Ordering::SeqCst);
    if taskbar_created != 0 && msg == taskbar_created {
        reslot(hwnd);
        return 0;
    }
    if msg == WM_APP_RESLOT {
        reslot(hwnd);
        return 0;
    }
    match msg {
        WM_NCCREATE => 1,
        WM_CREATE => 0,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_DISPLAYCHANGE => {
            on_display_change(hwnd);
            0
        }
        WM_TIMER => {
            if wparam == 1 {
                // on battery: half the frame rate (PROBLEMS.md §11)
                let battery = on_battery();
                if battery != ON_BATTERY.swap(battery, Ordering::SeqCst) {
                    println!(
                        "[wallpaper] power: {}",
                        if battery {
                            "battery — every other frame"
                        } else {
                            "ac"
                        }
                    );
                }
                if battery && BATTERY_TICK.fetch_xor(true, Ordering::SeqCst) {
                    return 0;
                }
                draw_frame(hwnd);
            } else {
                // watchdog: keep the slot if the shell rebuilt its layers,
                // and pause the wallpaper while a fullscreen app is in front
                reslot(hwnd);
                update_pause();
            }
            0
        }
        WM_HOTKEY => {
            // Ctrl+Alt+Shift+Q — the escape hatch (only our own id: the shell
            // has hotkeys of its own on this thread)
            if wparam as i32 == HOTKEY_QUIT && !HOSTED.load(Ordering::SeqCst) {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            // a hosted host must not end the shell's message loop
            if !HOSTED.load(Ordering::SeqCst) {
                PostQuitMessage(0);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn on_ctrl(_t: u32) -> BOOL {
    let hwnd = MAIN_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
    1
}

/// How many frames draw_frame has started.
static FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The first WM_PAINT has been traced.
static PAINTED: AtomicBool = AtomicBool::new(false);

/// Hosted inside the shell: the wallpaper window must not end the shell's
/// message loop (no `PostQuitMessage` on `WM_DESTROY`), and the shell owns the
/// console handler and the escape hatch.
static HOSTED: AtomicBool = AtomicBool::new(false);

/// Host the wallpaper: measure the virtual screen, create the layered child of
/// Progman (one window per monitor), register the timers and the escape hatch.
/// Takes a `Renderer` the caller built — in the shell that is the glass's own
/// device, so both layers share one adapter. Returns the main window, or 0 on
/// failure.
pub fn create(renderer: Renderer) -> isize {
    create_with(renderer, false)
}

/// Like [`create`], but for a host inside the shell's own event loop: the
/// wallpaper window never posts `WM_QUIT`, and the console handler and the
/// escape-hatch hotkey are left to the shell.
pub fn create_hosted(renderer: Renderer) -> isize {
    create_with(renderer, true)
}

/// The texture the hosted wallpaper renders into: the shell's glass can
/// sample it directly (same device) instead of reading the 8 MB shared frame
/// back and uploading it again. `None` when no host is running.
pub fn hosted_output_view() -> Option<wgpu::TextureView> {
    STATE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|h| h.renderer.output_view().clone())
    })
}

fn create_with(renderer: Renderer, hosted: bool) -> isize {
    HOSTED.store(hosted, Ordering::SeqCst);
    // The window covers the whole virtual screen, so every monitor shows the
    // wallpaper (one window for now — one per monitor is still to do).
    let (screen_x, screen_y, screen_w, screen_h) = unsafe {
        SetProcessDPIAware();
        let _ = SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
        SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };

    let host = Host {
        renderer,
        start: Instant::now(),
        screen_x,
        screen_y,
        screen_w,
        screen_h,
        frame: vec![0u8; (WIDTH * HEIGHT * 4) as usize],
        bmi: BITMAPINFOHEADER {
            size: 40,
            width: WIDTH as i32,
            height: -(HEIGHT as i32), // top-down
            planes: 1,
            bit_count: 32,
            compression: 0,
            size_image: 0,
            x_ppm: 0,
            y_ppm: 0,
            clr_used: 0,
            clr_important: 0,
        },
        profile_start: Instant::now(),
        frames: 0,
        render_ms: 0.0,
        paint_ms: 0.0,
    };
    STATE.with(|c| *c.borrow_mut() = Some(host));

    // 1. the shell's wallpaper layer
    let progman = unsafe { FindWindowW(wide("Progman").as_ptr(), ptr::null()) };
    unsafe {
        SendMessageTimeoutW(progman, 0x052C, 0xD, 1, 0, 1000, ptr::null_mut());
    }
    std::thread::sleep(Duration::from_millis(300));

    let def_view = desktop_defview(progman);
    let worker = unsafe { FindWindowExW(progman, 0, wide("WorkerW").as_ptr(), ptr::null()) };
    if progman == 0 || def_view == 0 {
        eprintln!(
            "[wallpaper] desktop shell not found (progman={progman:#x} defview={def_view:#x})"
        );
        return 0;
    }
    println!(
        "[wallpaper] progman={progman:#x} defview={def_view:#x} worker={worker:#x} virtual screen {screen_w}x{screen_h} at ({screen_x},{screen_y})"
    );

    // Explorer broadcasts TaskbarCreated when it restarts; the wndproc
    // re-slots on it (PROBLEMS.md §7).
    let taskbar_created = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    TASKBAR_CREATED.store(taskbar_created, Ordering::SeqCst);

    // PROBLEMS.md §7, step 3: watch the shell windows die (Explorer restart).
    let destroy_hook = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_DESTROY,
            EVENT_OBJECT_DESTROY,
            0,
            Some(on_object_destroy),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if destroy_hook != 0 {
        println!("[wallpaper] watching the shell for restarts (hook {destroy_hook:#x})");
    }

    let class = wide("MiniWP");
    let empty = wide("");

    let hwnd = unsafe {
        let instance_handle = GetModuleHandleW(ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.wnd_proc = Some(wndproc);
        wc.instance = instance_handle;
        wc.class_name = class.as_ptr();
        if RegisterClassW(&wc) == 0 {
            eprintln!("[wallpaper] RegisterClassW failed: {}", GetLastError());
            return 0;
        }

        // 2. a layered popup: a layered child cannot be created directly
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE,
            class.as_ptr(),
            empty.as_ptr(),
            WS_POPUP,
            screen_x,
            screen_y,
            screen_w,
            screen_h,
            0,
            0,
            instance_handle,
            ptr::null_mut(),
        );
        if hwnd == 0 {
            eprintln!("[wallpaper] CreateWindowEx failed: {}", GetLastError());
            return 0;
        }

        // 3. become a child of Progman, then apply the alpha
        SetWindowLongW(hwnd, GWL_STYLE, (WS_CHILD | WS_VISIBLE) as i32);
        SetParent(hwnd, progman);
        SetWindowPos(
            hwnd,
            0,
            screen_x,
            screen_y,
            screen_w,
            screen_h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);

        // 4. show, refresh the frame, then take the slot below the icons
        ShowWindow(hwnd, 5);
        SetWindowPos(
            hwnd,
            0,
            screen_x,
            screen_y,
            screen_w,
            screen_h,
            SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        place(hwnd, def_view, worker);

        // one window per monitor (TODO Phase 2): the main window takes the
        // first monitor, every other monitor gets its own layered child of
        // Progman; paint() slices the frame by the window's rectangle
        let mons = monitor_rects();
        let mut all: Vec<HWND> = vec![hwnd];
        if mons.len() > 1 {
            let first = mons[0];
            let (fw, fh) = ((first[2] - first[0]).max(1), (first[3] - first[1]).max(1));
            SetWindowPos(
                hwnd,
                0,
                first[0],
                first[1],
                fw,
                fh,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            for m in &mons[1..] {
                let (w, h) = ((m[2] - m[0]).max(1), (m[3] - m[1]).max(1));
                let h2 = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_NOACTIVATE,
                    class.as_ptr(),
                    empty.as_ptr(),
                    WS_POPUP,
                    m[0],
                    m[1],
                    w,
                    h,
                    0,
                    0,
                    instance_handle,
                    ptr::null_mut(),
                );
                if h2 == 0 {
                    eprintln!("[wallpaper] monitor window failed: {}", GetLastError());
                    continue;
                }
                SetWindowLongW(h2, GWL_STYLE, (WS_CHILD | WS_VISIBLE) as i32);
                SetParent(h2, progman);
                SetWindowPos(
                    h2,
                    0,
                    m[0],
                    m[1],
                    w,
                    h,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                SetLayeredWindowAttributes(h2, 0, 255, LWA_ALPHA);
                ShowWindow(h2, 5);
                SetWindowPos(h2, 0, m[0], m[1], w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED);
                place(h2, def_view, worker);
                all.push(h2);
            }
        }
        if let Ok(mut list) = MONITOR_HWNDS.lock() {
            *list = all.to_vec();
        }
        println!(
            "[wallpaper] {} monitor window(s) over {} monitor(s)",
            all.len(),
            mons.len()
        );

        MAIN_HWND.store(hwnd, Ordering::SeqCst);
        if !hosted {
            SetConsoleCtrlHandler(Some(on_ctrl), 1);
        }
        // the escape hatch: Ctrl+Alt+Shift+Q quits (the shell owns it when hosted)
        let hotkey_ok = hosted
            || RegisterHotKey(
                hwnd,
                HOTKEY_QUIT,
                MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
                VK_Q,
            ) != 0;
        if !hotkey_ok {
            eprintln!(
                "[wallpaper] RegisterHotKey(Ctrl+Alt+Shift+Q) failed: {} — Ctrl+C still works",
                GetLastError()
            );
        }
        SetTimer(hwnd, 1, 16, ptr::null_mut());
        SetTimer(hwnd, 2, 1000, ptr::null_mut());
        hwnd
    };
    hwnd
}

/// The wallpaper binary's own message loop. The shell has its own loop and
/// dispatches this window's messages there (its `PeekMessageW` covers every
/// window of the thread), so it never calls this.
pub fn run_message_loop(hwnd: HWND) {
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        DestroyWindow(hwnd);
    }
}

