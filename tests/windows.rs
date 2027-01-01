//! Windows-only tests: do the methods described in `PROBLEMS.md` actually
//! work on this machine?
//!
//! Everything here calls the real Win32 API — no mocks. The rest of the suite
//! (`cargo test`) is pure logic; this file is compiled only on Windows and
//! runs with:
//!
//! ```text
//! cargo test --test windows
//! ```
//!
//! Two of the tests touch the desktop for a moment: the slot test parents a
//! magenta window under the icons for a fraction of a second and then
//! destroys it. Run them on an unlocked desktop, with no fullscreen app up.
//!
//! No crate dependency: the few functions needed are declared by hand, the
//! way ascii_wave does it.

#![cfg(windows)]

use std::ffi::c_void;
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::Once;
use std::time::Duration;

use bilva::pause::NotificationState;
use bilva::slot::{desktop_kind, slot_plan, DesktopKind, WallpaperHost};
use bilva::window::{
    ex_style, is_click_through, WindowNode, WindowRole, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

type Hwnd = *mut c_void;
type Hdc = *mut c_void;
type Hbrush = *mut c_void;
type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;

const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;

const WS_EX_LAYERED: u32 = 0x0008_0000;

const LWA_ALPHA: u32 = 0x2;
const SW_SHOWNOACTIVATE: i32 = 4;
const SWP_NOSIZE: u32 = 0x1;
const SWP_NOMOVE: u32 = 0x2;
const SWP_NOACTIVATE: u32 = 0x10;

const SMTO_NORMAL: u32 = 0;

const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;

const ERROR_ACCESS_DENIED: u32 = 5;
const E_INVALIDARG: u32 = 0x8007_0057;

const COLOR_MAGENTA: u32 = 0x00FF_00FF; // COLORREF is 0x00BBGGRR

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

const GW_HWNDNEXT: u32 = 2;
const GW_HWNDPREV: u32 = 3;
const GA_ROOT: u32 = 2;

/// The desktop-touching tests take this lock, so they never run on top of
/// each other (one opens a full-screen window, another samples pixels).
static DESKTOP: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn desktop_lock() -> std::sync::MutexGuard<'static, ()> {
    DESKTOP.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether `upper` sits above `lower` in the z-order. Siblings are compared
/// directly; windows under different parents are compared through their
/// top-level ancestors.
unsafe fn is_above(upper: Hwnd, lower: Hwnd) -> bool {
    let up_root = GetAncestor(upper, GA_ROOT);
    let low_root = GetAncestor(lower, GA_ROOT);
    if up_root == low_root {
        let mut cur = GetWindow(lower, GW_HWNDPREV);
        while !cur.is_null() {
            if cur == upper {
                return true;
            }
            cur = GetWindow(cur, GW_HWNDPREV);
        }
        return false;
    }
    let mut cur = GetTopWindow(null_mut());
    while !cur.is_null() {
        if cur == up_root {
            return true;
        }
        if cur == low_root {
            return false;
        }
        cur = GetWindow(cur, GW_HWNDNEXT);
    }
    false
}

/// A window of the desktop itself: Progman, the wallpaper WorkerW, the icon
/// list (DefView / SysListView32) or our own test window.
unsafe fn is_desktop_window(hwnd: Hwnd) -> bool {
    if hwnd.is_null() {
        return false;
    }
    matches!(
        class_name(hwnd).as_str(),
        "Progman" | "WorkerW" | "SHELLDLL_DefView" | "SysListView32" | "BilvaTestWindow"
    )
}

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: WndProc,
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
    fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
    fn FindWindowExW(parent: Hwnd, after: Hwnd, class: *const u16, title: *const u16) -> Hwnd;
    fn EnumWindows(cb: unsafe extern "system" fn(Hwnd, isize) -> i32, lparam: isize) -> i32;
    fn GetClassNameW(hwnd: Hwnd, buf: *mut u16, len: i32) -> i32;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn SendMessageTimeoutW(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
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
    fn SetParent(hwnd: Hwnd, parent: Hwnd) -> Hwnd;
    fn SetLayeredWindowAttributes(hwnd: Hwnd, key: u32, alpha: u8, flags: u32) -> i32;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn GetDC(hwnd: Hwnd) -> Hdc;
    fn ReleaseDC(hwnd: Hwnd, dc: Hdc) -> i32;
    fn GetPixel(dc: Hdc, x: i32, y: i32) -> u32;
    fn FillRect(dc: Hdc, rect: *const Rect, brush: Hbrush) -> i32;
    fn SetWindowDisplayAffinity(hwnd: Hwnd, affinity: u32) -> i32;
    fn GetWindowDisplayAffinity(hwnd: Hwnd, affinity: *mut u32) -> i32;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetTopWindow(hwnd: Hwnd) -> Hwnd;
    fn GetWindow(hwnd: Hwnd, cmd: u32) -> Hwnd;
    fn GetAncestor(hwnd: Hwnd, flags: u32) -> Hwnd;
    fn WindowFromPoint(point: Point) -> Hwnd;
    fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    fn SetThreadDpiAwarenessContext(ctx: isize) -> isize;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> Hbrush;
    fn DeleteObject(obj: *mut c_void) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: Hwnd, attr: u32, value: *const c_void, size: u32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn SHQueryUserNotificationState(state: *mut u32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLastError() -> u32;
}

// ---- helpers -------------------------------------------------------------

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn class_name(hwnd: Hwnd) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

fn ex_style_of(hwnd: Hwnd) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn top_level_windows() -> Vec<Hwnd> {
    unsafe extern "system" fn collect(hwnd: Hwnd, lparam: isize) -> i32 {
        let v = &mut *(lparam as *mut Vec<Hwnd>);
        v.push(hwnd);
        1
    }
    let mut v: Vec<Hwnd> = Vec::new();
    unsafe { EnumWindows(collect, &mut v as *mut _ as isize) };
    v
}

/// The `SHELLDLL_DefView` of the desktop and the window that owns it.
fn find_defview(progman: Hwnd) -> Option<(Hwnd, Hwnd)> {
    unsafe {
        let def = FindWindowExW(
            progman,
            null_mut(),
            wide("SHELLDLL_DefView").as_ptr(),
            null(),
        );
        if !def.is_null() {
            return Some((def, progman));
        }
        for top in top_level_windows() {
            let def = FindWindowExW(top, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
            if !def.is_null() {
                return Some((def, top));
            }
        }
    }
    None
}

/// The wallpaper WorkerW on a classic desktop: the top-level WorkerW after
/// the window that owns `SHELLDLL_DefView`.
fn find_workerw_sibling(defview_owner: Hwnd) -> Option<Hwnd> {
    let tops = top_level_windows();
    let mut after = false;
    for hwnd in tops {
        if hwnd == defview_owner {
            after = true;
            continue;
        }
        if after && class_name(hwnd) == "WorkerW" {
            return Some(hwnd);
        }
    }
    None
}

/// A described desktop tree, read from the live desktop, for
/// `bilva::window::find_wallpaper_host`.
fn desktop_tree() -> Vec<WindowNode<'static>> {
    let mut nodes: Vec<WindowNode<'static>> = Vec::new();
    for hwnd in top_level_windows() {
        let name = class_name(hwnd);
        let class: &'static str = match name.as_str() {
            "Progman" => "Progman",
            "WorkerW" => "WorkerW",
            _ => "",
        };
        let index = nodes.len();
        nodes.push(WindowNode {
            class,
            parent: None,
            ex_style: ex_style_of(hwnd),
        });
        unsafe {
            let def = FindWindowExW(hwnd, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
            if !def.is_null() {
                nodes.push(WindowNode {
                    class: "SHELLDLL_DefView",
                    parent: Some(index),
                    ex_style: 0,
                });
            }
            if name == "Progman" {
                let worker = FindWindowExW(hwnd, null_mut(), wide("WorkerW").as_ptr(), null());
                if !worker.is_null() {
                    nodes.push(WindowNode {
                        class: "WorkerW",
                        parent: Some(index),
                        ex_style: 0,
                    });
                }
            }
        }
    }
    nodes
}

fn register_test_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let name = wide("BilvaTestWindow");
        let wc = WndClassW {
            style: 0,
            wnd_proc: DefWindowProcW,
            class_extra: 0,
            window_extra: 0,
            instance: null_mut(),
            icon: null_mut(),
            cursor: null_mut(),
            background: null_mut(),
            menu_name: null(),
            class_name: name.as_ptr(),
        };
        RegisterClassW(&wc);
    });
}

fn create_test_window(ex: u32, style: u32, w: i32, h: i32) -> Hwnd {
    register_test_class();
    let class = wide("BilvaTestWindow");
    let title = wide("Bilva test");
    unsafe {
        CreateWindowExW(
            ex,
            class.as_ptr(),
            title.as_ptr(),
            style,
            0,
            0,
            w,
            h,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    }
}

// ---- tests ---------------------------------------------------------------

#[test]
fn the_desktop_is_progman_and_defview() {
    let progman = unsafe { FindWindowW(wide("Progman").as_ptr(), null()) };
    assert!(!progman.is_null(), "no Progman window");

    let ex = ex_style_of(progman);
    let kind = desktop_kind(ex);
    println!("Progman extended style {ex:#010x} -> {kind:?}");

    // the raw bit and the decision must agree
    let expected = if ex & bilva::slot::WS_EX_NOREDIRECTIONBITMAP != 0 {
        DesktopKind::Raised
    } else {
        DesktopKind::Classic
    };
    assert_eq!(kind, expected);

    assert!(
        find_defview(progman).is_some(),
        "no SHELLDLL_DefView on the desktop"
    );
}

#[test]
fn the_wallpaper_host_lookup_finds_the_real_host() {
    let progman = unsafe { FindWindowW(wide("Progman").as_ptr(), null()) };
    assert!(!progman.is_null(), "no Progman window");

    let kind = desktop_kind(ex_style_of(progman));
    let expected = slot_plan(kind).host;
    let tree = desktop_tree();
    let found = bilva::window::find_wallpaper_host(&tree);
    println!("kind {kind:?}, expected {expected:?}, found {found:?}");

    assert_eq!(
        found,
        Some(expected),
        "the desktop-tree lookup did not find the host"
    );
}

#[test]
fn the_slot_recipe_puts_a_layered_window_behind_the_icons() {
    let _guard = desktop_lock();
    unsafe {
        let progman = FindWindowW(wide("Progman").as_ptr(), null());
        assert!(!progman.is_null(), "no Progman window");

        // step 4: ask the shell for its wallpaper layer
        let mut result: usize = 0;
        let sent = SendMessageTimeoutW(progman, 0x052C, 0xD, 1, SMTO_NORMAL, 1000, &mut result);
        println!("0x052C sent: {sent}, result {result}");

        let (defview, owner) = find_defview(progman).expect("no SHELLDLL_DefView");
        let kind = desktop_kind(ex_style_of(progman));
        let plan = slot_plan(kind);

        let host = match plan.host {
            WallpaperHost::Progman => progman,
            WallpaperHost::WorkerW => {
                find_workerw_sibling(owner).expect("no WorkerW sibling after DefView")
            }
        };

        let width = GetSystemMetrics(0); // SM_CXSCREEN
        let height = GetSystemMetrics(1); // SM_CYSCREEN
        assert!(width > 0 && height > 0);

        // step 6: create it first as a top-level layered popup
        let hwnd = create_test_window(WS_EX_LAYERED, WS_POPUP, width, height);
        assert!(
            !hwnd.is_null(),
            "CreateWindowExW failed: {}",
            GetLastError()
        );

        // step 7: flip to a child and parent it
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let child_style = (style & !WS_POPUP) | WS_CHILD | WS_VISIBLE;
        SetWindowLongPtrW(hwnd, GWL_STYLE, child_style as isize);
        SetParent(hwnd, host);

        // step 8: the alpha, after parenting
        let ok = SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        assert!(
            ok != 0,
            "SetLayeredWindowAttributes failed: {}",
            GetLastError()
        );

        // step 9: show, then slot directly below DefView
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetWindowPos(
            hwnd,
            defview,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );

        // the icons must be above the window in the z-order
        let icons_above = is_above(defview, hwnd);
        assert!(
            icons_above,
            "SHELLDLL_DefView is not above the wallpaper window"
        );

        // paint it magenta
        let dc = GetDC(hwnd);
        let brush = CreateSolidBrush(COLOR_MAGENTA);
        let rect = Rect {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        FillRect(dc, &rect, brush);
        DeleteObject(brush);
        ReleaseDC(hwnd, dc);

        std::thread::sleep(Duration::from_millis(300));

        // read the screen back: at every sample point where the desktop is
        // what shows (not another window), the pixel should be magenta
        let screen = GetDC(null_mut());
        let mut hits = 0;
        let mut desktop_points = 0;
        let mut covered = 0;
        for gy in 0..9 {
            for gx in 0..9 {
                let x = width * (2 * gx + 1) / 18;
                let y = height * (2 * gy + 1) / 18;
                let top = WindowFromPoint(Point { x, y });
                if is_desktop_window(top) {
                    desktop_points += 1;
                    if GetPixel(screen, x, y) == COLOR_MAGENTA {
                        hits += 1;
                    }
                } else {
                    covered += 1;
                }
            }
        }
        ReleaseDC(null_mut(), screen);
        DestroyWindow(hwnd);

        println!(
            "magenta points: {hits}/{desktop_points} desktop points ({covered} of 81 covered by other windows)"
        );
        assert!(
            desktop_points >= 20,
            "another window covers the desktop ({covered} of 81 points) — close it and re-run"
        );
        assert!(
            hits * 2 >= desktop_points,
            "the window is not visible behind the icons: {hits}/{desktop_points} desktop points magenta"
        );
    }
}

#[test]
fn a_window_can_be_excluded_from_capture() {
    let hwnd = create_test_window(0, WS_POPUP, 200, 200);
    assert!(!hwnd.is_null(), "CreateWindowExW failed: {}", unsafe {
        GetLastError()
    });
    unsafe {
        let ok = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        assert!(
            ok != 0,
            "SetWindowDisplayAffinity failed: {}",
            GetLastError()
        );
        let mut affinity: u32 = 0;
        let got = GetWindowDisplayAffinity(hwnd, &mut affinity);
        assert!(got != 0);
        assert_eq!(affinity, WDA_EXCLUDEFROMCAPTURE);
        DestroyWindow(hwnd);
    }
}

#[test]
fn the_overlay_style_is_accepted_by_the_window_manager() {
    let ex = ex_style(WindowRole::GlassOverlay);
    let hwnd = create_test_window(ex, WS_POPUP, 200, 200);
    assert!(!hwnd.is_null(), "CreateWindowExW failed: {}", unsafe {
        GetLastError()
    });
    let got = ex_style_of(hwnd);
    assert_eq!(got & ex, ex, "some style bits were refused");
    assert!(is_click_through(got));
    unsafe {
        DestroyWindow(hwnd);
    }
}

#[test]
fn the_element_style_has_no_transparent_bit() {
    let ex = ex_style(WindowRole::GlassElement);
    let hwnd = create_test_window(ex, WS_POPUP, 200, 200);
    assert!(!hwnd.is_null(), "CreateWindowExW failed: {}", unsafe {
        GetLastError()
    });
    let got = ex_style_of(hwnd);
    assert_eq!(got & 0x20, 0, "WS_EX_TRANSPARENT was set on an element");
    unsafe {
        DestroyWindow(hwnd);
    }
}

#[test]
fn dwm_rounds_corners_on_windows_11() {
    let hwnd = create_test_window(0, WS_POPUP, 200, 200);
    assert!(!hwnd.is_null());
    let pref: u32 = DWMWCP_ROUND;
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const u32 as *const c_void,
            4,
        )
    };
    unsafe {
        DestroyWindow(hwnd);
    }
    let hr_u = hr as u32;
    println!("DwmSetWindowAttribute(corner) -> {hr:#x}");
    assert!(
        hr_u == 0 || hr_u == E_INVALIDARG,
        "unexpected HRESULT {hr:#x}"
    );
    if hr_u == E_INVALIDARG {
        println!(
            "corner preference is a Windows 11 (build 22000+) attribute; this build refused it"
        );
    }
}

#[test]
fn the_notification_state_is_readable() {
    let mut raw: u32 = 0;
    let hr = unsafe { SHQueryUserNotificationState(&mut raw) };
    assert_eq!(hr, 0, "SHQueryUserNotificationState failed: {hr:#x}");
    let state = NotificationState::from_raw(raw).expect("unknown notification state");
    println!("notification state: {state:?}");
}

#[test]
fn the_taskbar_created_message_is_registered() {
    let id = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    assert_ne!(id, 0, "TaskbarCreated did not register");
}

#[test]
fn per_monitor_dpi_awareness_can_be_set() {
    // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
    let ok = unsafe { SetProcessDpiAwarenessContext(-4isize) };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        assert_eq!(
            err, ERROR_ACCESS_DENIED,
            "SetProcessDpiAwarenessContext failed: {err}"
        );
    }
}

// ---- Desktop Duplication (PROBLEMS.md §4) ---------------------------------
//
// COM is called through the vtable by hand: no crate dependency. Each call
// names the interface method and its vtable slot, checked against the Windows
// SDK headers (dxgi.h, dxgi1_2.h, dxgi1_5.h, d3d11.h).

const D3D11_SDK_VERSION: u32 = 7;
const D3D_DRIVER_TYPE_HARDWARE: u32 = 1;
const D3D11_CREATE_DEVICE_BGRA_SUPPORT: u32 = 0x20;
const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
const DXGI_FORMAT_R16G16B16A16_FLOAT: u32 = 10;
const DXGI_ERROR_WAIT_TIMEOUT: u32 = 0x887A_0027;

const D3D11_USAGE_STAGING: u32 = 3;
const D3D11_CPU_ACCESS_READ: u32 = 0x20000;
const D3D11_MAP_READ: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

// The three GUIDs and the vtable slots below were checked against the Windows
// SDK headers (dxgi.h, dxgi1_2.h, dxgi1_5.h, d3d11.h).
const IID_IDXGIDEVICE: Guid = Guid {
    data1: 0x54ec_77fa,
    data2: 0x1377,
    data3: 0x44e6,
    data4: [0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c],
};
const IID_IDXGI_OUTPUT5: Guid = Guid {
    data1: 0x80a0_7424,
    data2: 0xab52,
    data3: 0x42eb,
    data4: [0x83, 0x3c, 0x0c, 0x42, 0xfd, 0x28, 0x2d, 0x98],
};
const IID_ID3D11_TEXTURE2D: Guid = Guid {
    data1: 0x6f15_aaf2,
    data2: 0xd208,
    data3: 0x4e89,
    data4: [0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c],
};

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct TextureDesc {
    width: u32,
    height: u32,
    mip_levels: u32,
    array_size: u32,
    format: u32,
    sample_count: u32,
    sample_quality: u32,
    usage: u32,
    bind_flags: u32,
    cpu_access_flags: u32,
    misc_flags: u32,
}

/// `D3D11_MAPPED_SUBRESOURCE` — pData comes first, then the two pitches
/// (d3d11.h).
#[repr(C)]
struct MappedSubresource {
    data: *mut c_void,
    row_pitch: u32,
    depth_pitch: u32,
}

#[link(name = "d3d11")]
extern "system" {
    fn D3D11CreateDevice(
        adapter: *mut c_void,
        driver_type: u32,
        software: *mut c_void,
        flags: u32,
        feature_levels: *const u32,
        feature_level_count: u32,
        sdk_version: u32,
        device: *mut *mut c_void,
        feature_level: *mut u32,
        immediate_context: *mut *mut c_void,
    ) -> i32;
}

/// The vtable of a COM object.
unsafe fn vtable_of(this: *mut c_void) -> *const *const c_void {
    *(this as *const *const *const c_void)
}

/// One vtable slot as a raw pointer, to be `transmute`d into a function.
unsafe fn slot(this: *mut c_void, index: usize) -> *const c_void {
    *vtable_of(this).add(index)
}

/// `IUnknown::QueryInterface`, slot 0.
unsafe fn qi(this: *mut c_void, iid: &Guid) -> Option<*mut c_void> {
    let f: extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(this, 0));
    let mut out: *mut c_void = null_mut();
    let hr = f(this, iid, &mut out);
    if hr == 0 && !out.is_null() {
        Some(out)
    } else {
        None
    }
}

/// `IUnknown::Release`, slot 2.
unsafe fn release(this: *mut c_void) {
    let f: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(slot(this, 2));
    f(this);
}

struct Gpu {
    device: *mut c_void,
    context: *mut c_void,
}

/// A D3D11 device and its immediate context.
unsafe fn create_device() -> Option<Gpu> {
    let mut device: *mut c_void = null_mut();
    let hr = D3D11CreateDevice(
        null_mut(),
        D3D_DRIVER_TYPE_HARDWARE,
        null_mut(),
        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        null(),
        0,
        D3D11_SDK_VERSION,
        &mut device,
        null_mut(),
        null_mut(),
    );
    if hr != 0 || device.is_null() {
        return None;
    }
    // ID3D11Device::GetImmediateContext — slot 40
    let get_context: extern "system" fn(*mut c_void, *mut *mut c_void) =
        std::mem::transmute(slot(device, 40));
    let mut context: *mut c_void = null_mut();
    get_context(device, &mut context);
    if context.is_null() {
        return None;
    }
    Some(Gpu { device, context })
}

/// Open the Desktop Duplication interface on the primary output, asking for
/// both the HDR and the SDR format (`PROBLEMS.md` §4).
unsafe fn open_duplication(gpu: &Gpu) -> Option<*mut c_void> {
    let dxgi_device = qi(gpu.device, &IID_IDXGIDEVICE)?;

    // IDXGIDevice::GetAdapter — slot 7
    let get_adapter: extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(dxgi_device, 7));
    let mut adapter: *mut c_void = null_mut();
    if get_adapter(dxgi_device, &mut adapter) != 0 || adapter.is_null() {
        release(dxgi_device);
        return None;
    }

    // IDXGIAdapter::EnumOutputs — slot 7
    let enum_outputs: extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(adapter, 7));
    let mut output: *mut c_void = null_mut();
    if enum_outputs(adapter, 0, &mut output) != 0 || output.is_null() {
        release(adapter);
        release(dxgi_device);
        return None;
    }

    let output5 = match qi(output, &IID_IDXGI_OUTPUT5) {
        Some(o) => o,
        None => {
            release(output);
            release(adapter);
            release(dxgi_device);
            return None;
        }
    };

    // IDXGIOutput5::DuplicateOutput1 — slot 26
    let duplicate_output1: extern "system" fn(
        *mut c_void,
        *mut c_void,
        u32,
        u32,
        *const u32,
        *mut *mut c_void,
    ) -> i32 = std::mem::transmute(slot(output5, 26));

    let formats = [DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_B8G8R8A8_UNORM];
    let mut duplication: *mut c_void = null_mut();
    let hr = duplicate_output1(
        output5,
        gpu.device,
        0,
        formats.len() as u32,
        formats.as_ptr(),
        &mut duplication,
    );

    release(output5);
    release(output);
    release(adapter);
    release(dxgi_device);

    if hr != 0 || duplication.is_null() {
        None
    } else {
        Some(duplication)
    }
}

struct Frame {
    resource: *mut c_void,
    texture: *mut c_void,
}

/// `IDXGIOutputDuplication::AcquireNextFrame` — slot 8 — and the texture it
/// hands back. `None` on timeout (a static desktop produces no frame).
unsafe fn acquire_frame(duplication: *mut c_void, timeout_ms: u32) -> Option<Frame> {
    let acquire: extern "system" fn(*mut c_void, u32, *mut u8, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(duplication, 8));
    let mut frame_info = [0u64; 16]; // DXGI_OUTDUPL_FRAME_INFO, 8-aligned
    let mut resource: *mut c_void = null_mut();
    let hr = acquire(
        duplication,
        timeout_ms,
        frame_info.as_mut_ptr() as *mut u8,
        &mut resource,
    );
    if hr as u32 == DXGI_ERROR_WAIT_TIMEOUT {
        return None;
    }
    if hr != 0 || resource.is_null() {
        panic!("AcquireNextFrame failed: {hr:#x}");
    }
    let texture = qi(resource, &IID_ID3D11_TEXTURE2D).expect("no ID3D11Texture2D");
    Some(Frame { resource, texture })
}

/// `IDXGIOutputDuplication::ReleaseFrame` — slot 14.
unsafe fn release_frame(duplication: *mut c_void) {
    let f: extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(slot(duplication, 14));
    let _ = f(duplication);
}

/// `ID3D11Texture2D::GetDesc` — slot 10.
unsafe fn texture_desc(texture: *mut c_void) -> TextureDesc {
    let get_desc: extern "system" fn(*mut c_void, *mut TextureDesc) =
        std::mem::transmute(slot(texture, 10));
    let mut desc = TextureDesc::default();
    get_desc(texture, &mut desc);
    desc
}

/// What a frame looks like: the fraction of sampled pixels that are magenta,
/// and the fraction that are not black.
struct Scan {
    magenta: f32,
    nonblack: f32,
}

/// Copy the frame to a staging texture and scan it, sampling every 8th pixel
/// in each direction.
unsafe fn scan_frame(gpu: &Gpu, texture: *mut c_void, desc: &TextureDesc) -> Scan {
    assert_eq!(
        desc.format, DXGI_FORMAT_B8G8R8A8_UNORM,
        "the scan only reads BGRA8"
    );

    let staging_desc = TextureDesc {
        width: desc.width,
        height: desc.height,
        mip_levels: 1,
        array_size: 1,
        format: desc.format,
        sample_count: 1,
        sample_quality: 0,
        usage: D3D11_USAGE_STAGING,
        bind_flags: 0,
        cpu_access_flags: D3D11_CPU_ACCESS_READ,
        misc_flags: 0,
    };

    // ID3D11Device::CreateTexture2D — slot 5
    let create_texture: extern "system" fn(
        *mut c_void,
        *const TextureDesc,
        *const c_void,
        *mut *mut c_void,
    ) -> i32 = std::mem::transmute(slot(gpu.device, 5));
    eprintln!(
        "  staging: {}x{} format {} usage {} cpu {}",
        staging_desc.width,
        staging_desc.height,
        staging_desc.format,
        staging_desc.usage,
        staging_desc.cpu_access_flags
    );
    let mut staging: *mut c_void = null_mut();
    let hr = create_texture(gpu.device, &staging_desc, null(), &mut staging);
    eprintln!("  CreateTexture2D -> {hr:#x}");
    assert_eq!(hr, 0, "CreateTexture2D(staging) failed: {hr:#x}");

    // ID3D11DeviceContext::CopyResource — slot 47
    let copy: extern "system" fn(*mut c_void, *mut c_void, *mut c_void) =
        std::mem::transmute(slot(gpu.context, 47));
    copy(gpu.context, staging, texture);
    eprintln!("  CopyResource done");

    // ID3D11DeviceContext::Map — slot 14
    let map: extern "system" fn(
        *mut c_void,
        *mut c_void,
        u32,
        u32,
        u32,
        *mut MappedSubresource,
    ) -> i32 = std::mem::transmute(slot(gpu.context, 14));
    let mut mapped: MappedSubresource = std::mem::zeroed();
    let hr = map(gpu.context, staging, 0, D3D11_MAP_READ, 0, &mut mapped);
    eprintln!(
        "  Map -> {hr:#x}, row_pitch {}, data {:p}",
        mapped.row_pitch, mapped.data
    );
    assert_eq!(hr, 0, "Map failed: {hr:#x}");
    assert!(!mapped.data.is_null(), "Map returned a null pointer");

    let mut hits = 0u32;
    let mut lit = 0u32;
    let mut total = 0u32;
    for y in (0..desc.height).step_by(8) {
        let row = (mapped.data as *const u8).add((y * mapped.row_pitch) as usize);
        for x in (0..desc.width).step_by(8) {
            let px = row.add((x * 4) as usize);
            let b = *px;
            let g = *px.add(1);
            let r = *px.add(2);
            if r > 200 && g < 60 && b > 200 {
                hits += 1;
            }
            if r > 8 || g > 8 || b > 8 {
                lit += 1;
            }
            total += 1;
        }
    }

    // ID3D11DeviceContext::Unmap — slot 15
    let unmap: extern "system" fn(*mut c_void, *mut c_void, u32) =
        std::mem::transmute(slot(gpu.context, 15));
    eprintln!("  scanned {hits}/{total} magenta, {lit}/{total} not black");
    unmap(gpu.context, staging, 0);
    release(staging);
    eprintln!("  staging released");

    if total == 0 {
        Scan {
            magenta: 0.0,
            nonblack: 0.0,
        }
    } else {
        Scan {
            magenta: hits as f32 / total as f32,
            nonblack: lit as f32 / total as f32,
        }
    }
}

#[test]
fn desktop_duplication_gives_a_frame_of_the_screen_size() {
    let _guard = desktop_lock();
    unsafe {
        // DuplicateOutput1 needs a DPI awareness context on the calling thread
        // (PROBLEMS.md §4); without one it returns DXGI_ERROR_UNSUPPORTED.
        // The process one may already be set (another test), so set the
        // thread's too — that is the ShareX fix.
        let _ = SetProcessDpiAwarenessContext(-4isize);
        let _ = SetThreadDpiAwarenessContext(-4isize);

        let gpu = create_device().expect("D3D11CreateDevice failed");
        let duplication = open_duplication(&gpu).expect("DuplicateOutput1 failed");

        let frame = acquire_frame(duplication, 1000).expect("no frame in 1 s");
        let desc = texture_desc(frame.texture);

        println!(
            "captured frame: {}x{}, format {}",
            desc.width, desc.height, desc.format
        );

        let width = GetSystemMetrics(0) as u32;
        let height = GetSystemMetrics(1) as u32;
        assert_eq!(desc.width, width, "frame width");
        assert_eq!(desc.height, height, "frame height");
        assert!(
            desc.format == DXGI_FORMAT_B8G8R8A8_UNORM
                || desc.format == DXGI_FORMAT_R16G16B16A16_FLOAT,
            "unexpected frame format {}",
            desc.format
        );

        // IDXGIOutputDuplication::GetFrameDirtyRects — slot 9
        let get_dirty: extern "system" fn(*mut c_void, u32, *mut Rect, *mut u32) -> i32 =
            std::mem::transmute(slot(duplication, 9));
        let mut rects = [Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        }; 32];
        let mut needed: u32 = 0;
        let hr = get_dirty(
            duplication,
            std::mem::size_of::<Rect>() as u32 * rects.len() as u32,
            rects.as_mut_ptr(),
            &mut needed,
        );
        if hr == 0 {
            println!(
                "dirty rects: {} (buffer {} bytes)",
                needed as usize / std::mem::size_of::<Rect>(),
                needed
            );
        } else {
            println!("GetFrameDirtyRects -> {hr:#x}");
        }

        release(frame.texture);
        release(frame.resource);
        release_frame(duplication);
        release(duplication);
        release(gpu.context);
        release(gpu.device);
    }
}

/// Paint a window's client area magenta.
unsafe fn paint_magenta(hwnd: Hwnd, w: i32, h: i32) {
    let dc = GetDC(hwnd);
    let brush = CreateSolidBrush(COLOR_MAGENTA);
    let rect = Rect {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(dc, &rect, brush);
    DeleteObject(brush);
    ReleaseDC(hwnd, dc);
}

/// The frame the duplication returns after a change; `None` if none arrived.
unsafe fn capture_fraction(gpu: &Gpu, duplication: *mut c_void) -> Option<Scan> {
    let frame = acquire_frame(duplication, 1000)?;
    let desc = texture_desc(frame.texture);
    let scan = scan_frame(gpu, frame.texture, &desc);
    release(frame.texture);
    release(frame.resource);
    release_frame(duplication);
    Some(scan)
}

/// Try a few times: a static desktop may hand back no frame at all.
unsafe fn capture_fraction_retry(gpu: &Gpu, duplication: *mut c_void) -> Option<Scan> {
    for _ in 0..10 {
        if let Some(f) = capture_fraction(gpu, duplication) {
            return Some(f);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

#[test]
fn an_excluded_window_is_absent_from_the_capture() {
    let _guard = desktop_lock();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4isize);
        let _ = SetThreadDpiAwarenessContext(-4isize);

        eprintln!("exclusion: creating the device");
        let gpu = create_device().expect("D3D11CreateDevice failed");
        let duplication = open_duplication(&gpu).expect("DuplicateOutput1 failed");
        eprintln!("exclusion: duplication open");

        let width = GetSystemMetrics(0);
        let height = GetSystemMetrics(1);

        // a full-screen, topmost, magenta window
        let hwnd = create_test_window(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            WS_POPUP | WS_VISIBLE,
            width,
            height,
        );
        assert!(!hwnd.is_null(), "CreateWindowExW failed");
        paint_magenta(hwnd, width, height);
        eprintln!("exclusion: window painted {width}x{height}");
        std::thread::sleep(Duration::from_millis(300));

        // nudge the window so the compositor produces a fresh frame
        SetWindowPos(hwnd, HWND_TOPMOST, 1, 0, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        eprintln!("exclusion: capturing (before)");
        let before = capture_fraction_retry(&gpu, duplication)
            .expect("no frame arrived before the exclusion");
        eprintln!(
            "magenta in the capture before exclusion: {:.3} (not black {:.3})",
            before.magenta, before.nonblack
        );

        assert!(
            SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) != 0,
            "SetWindowDisplayAffinity failed: {}",
            GetLastError()
        );
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        std::thread::sleep(Duration::from_millis(300));

        eprintln!("exclusion: capturing (after)");
        let after = capture_fraction_retry(&gpu, duplication)
            .expect("no frame arrived after the exclusion");
        eprintln!(
            "magenta in the capture after exclusion:  {:.3} (not black {:.3})",
            after.magenta, after.nonblack
        );

        DestroyWindow(hwnd);
        release(duplication);
        release(gpu.context);
        release(gpu.device);

        assert!(
            before.magenta > 0.5,
            "the window was not in the capture: {:.3}",
            before.magenta
        );
        assert!(
            after.magenta < 0.05,
            "the excluded window is still in the capture: {:.3}",
            after.magenta
        );
        assert!(
            after.nonblack > 0.05,
            "the frame is black, not the desktop behind the window: {:.3}",
            after.nonblack
        );
    }
}

/// The BubuOS recipe for a layered window: `SetLayeredWindowAttributes(0, 255,
/// LWA_ALPHA)` and `WDA_EXCLUDEFROMCAPTURE`, in the ex-style its helper windows
/// use (0x08080088 = LAYERED | TOOLWINDOW | TOPMOST | NOACTIVATE).
///
/// `WS_EX_NOREDIRECTIONBITMAP` (BubuOS's overlay 0x082800A8, Bilva's overlay
/// too) cannot be tested this way: a window without a redirection bitmap has
/// no GDI surface, so a `paint_magenta` window is simply invisible in the
/// capture (measured: 0/32400 magenta, 32397/32400 not black — the desktop).
/// Its content comes from a DirectComposition swap chain.
///
/// The question this test answers: does the capture show the **desktop behind**
/// the excluded window (so the backdrop can be live), or is the frame black?
#[test]
fn the_bubuos_exclusion_recipe_shows_the_desktop_behind_the_window() {
    let _guard = desktop_lock();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4isize);
        let _ = SetThreadDpiAwarenessContext(-4isize);
        let gpu = create_device().expect("D3D11CreateDevice failed");
        let duplication = open_duplication(&gpu).expect("DuplicateOutput1 failed");
        let width = GetSystemMetrics(0);
        let height = GetSystemMetrics(1);

        // (name, ex-style): BubuOS's helper style — layered, topmost, tool,
        // noactivate, and no redirection bitmap so GDI can paint it
        let recipes: [(&str, u32); 1] = [("bubuos helper 0x08080088", 0x0808_0088)];
        for (name, ex) in recipes {
            let hwnd = create_test_window(ex, WS_POPUP | WS_VISIBLE, width, height);
            assert!(
                !hwnd.is_null(),
                "CreateWindowExW failed: {}",
                GetLastError()
            );
            assert!(
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) != 0,
                "SetLayeredWindowAttributes failed: {}",
                GetLastError()
            );
            paint_magenta(hwnd, width, height);
            std::thread::sleep(Duration::from_millis(300));
            SetWindowPos(hwnd, HWND_TOPMOST, 1, 0, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            let before = capture_fraction_retry(&gpu, duplication)
                .expect("no frame arrived before the exclusion");
            assert!(
                before.magenta > 0.5,
                "{name}: the window was not in the capture: {:.3}",
                before.magenta
            );

            assert!(
                SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) != 0,
                "SetWindowDisplayAffinity failed: {}",
                GetLastError()
            );
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            std::thread::sleep(Duration::from_millis(300));
            let after = capture_fraction_retry(&gpu, duplication)
                .expect("no frame arrived after the exclusion");
            println!(
                "{name}: magenta {:.3} -> {:.3}, nonblack {:.3} (1.0 = the desktop behind)",
                before.magenta, after.magenta, after.nonblack
            );

            DestroyWindow(hwnd);
            assert!(
                after.magenta < 0.05,
                "{name}: the excluded window is still in the capture: {:.3}",
                after.magenta
            );
            assert!(
                after.nonblack > 0.5,
                "{name}: the frame is black behind the excluded window ({:.3}) — the capture does not show the desktop",
                after.nonblack
            );
        }

        release(duplication);
        release(gpu.context);
        release(gpu.device);
    }
}

// ---- The DirectComposition overlay, excluded (the shell's own case) --------

const IID_IDCOMPOSITION_DEVICE: Guid = Guid {
    data1: 0xc37e_a93a,
    data2: 0xe7aa,
    data3: 0x450d,
    data4: [0xb1, 0x6f, 0x97, 0x46, 0xcb, 0x04, 0x07, 0xf3],
};
const IID_IDXGI_FACTORY2: Guid = Guid {
    data1: 0x50c8_3a1c,
    data2: 0xe072,
    data3: 0x4c48,
    data4: [0x87, 0xb0, 0x36, 0x30, 0xfa, 0x36, 0xa6, 0xd0],
};

/// `DXGI_SWAP_CHAIN_DESC1` (dxgi1_2.h).
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct SwapChainDesc1 {
    width: u32,
    height: u32,
    format: u32,
    stereo: u32,
    sample_count: u32,
    sample_quality: u32,
    buffer_usage: u32,
    buffer_count: u32,
    scaling: u32,
    swap_effect: u32,
    alpha_mode: u32,
    flags: u32,
}

#[link(name = "dcomp")]
extern "system" {
    fn DCompositionCreateDevice(
        dxgi_device: *mut c_void,
        iid: *const Guid,
        out: *mut *mut c_void,
    ) -> i32;
}

/// Bilva's own overlay is a DirectComposition swap chain on a window with
/// `WS_EX_NOREDIRECTIONBITMAP`, and that window was measured **black** in the
/// capture when excluded (the reason the shell skips the glass rects instead).
/// The plain layered window test passed (`nonblack 0.996`), so the question is
/// whether the DComp-presented window is the difference.
///
/// This builds the shell's real shape: a `GlassOverlay`-styled window, a D3D11
/// device, `DCompositionCreateDevice` → target → visual → a composition swap
/// chain cleared to magenta, `SetContent`, `SetRoot`, `Commit`, `Present` — then
/// excludes it and measures what the capture holds behind it.
#[test]
fn an_excluded_dcomp_window_shows_the_desktop_in_the_capture() {
    let _guard = desktop_lock();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4isize);
        let _ = SetThreadDpiAwarenessContext(-4isize);
        let gpu = create_device().expect("D3D11CreateDevice failed");
        let duplication = open_duplication(&gpu).expect("DuplicateOutput1 failed");
        let width = GetSystemMetrics(0);
        let height = GetSystemMetrics(1);

        let hwnd = create_test_window(
            ex_style(WindowRole::GlassOverlay) | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            WS_POPUP | WS_VISIBLE,
            width,
            height,
        );
        assert!(
            !hwnd.is_null(),
            "CreateWindowExW failed: {}",
            GetLastError()
        );
        assert!(
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) != 0,
            "SetLayeredWindowAttributes failed: {}",
            GetLastError()
        );

        let dxgi_device = qi(gpu.device, &IID_IDXGIDEVICE).expect("no IDXGIDevice");
        let mut dcomp: *mut c_void = null_mut();
        let hr = DCompositionCreateDevice(dxgi_device, &IID_IDCOMPOSITION_DEVICE, &mut dcomp);
        assert_eq!(hr, 0, "DCompositionCreateDevice: {hr:#x}");
        assert!(!dcomp.is_null());

        // IDCompositionDevice::CreateTargetForHwnd — slot 6
        let create_target: extern "system" fn(*mut c_void, Hwnd, i32, *mut *mut c_void) -> i32 =
            std::mem::transmute(slot(dcomp, 6));
        let mut target: *mut c_void = null_mut();
        let hr = create_target(dcomp, hwnd, 1, &mut target);
        assert_eq!(hr, 0, "CreateTargetForHwnd: {hr:#x}");

        // IDCompositionDevice::CreateVisual — slot 7
        let create_visual: extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(slot(dcomp, 7));
        let mut visual: *mut c_void = null_mut();
        let hr = create_visual(dcomp, &mut visual);
        assert_eq!(hr, 0, "CreateVisual: {hr:#x}");

        // IDXGIDevice::GetAdapter — slot 7 → IDXGIAdapter::GetParent — slot 6
        let get_adapter: extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(slot(dxgi_device, 7));
        let mut adapter: *mut c_void = null_mut();
        let hr = get_adapter(dxgi_device, &mut adapter);
        assert_eq!(hr, 0, "GetAdapter: {hr:#x}");
        let get_parent: extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            std::mem::transmute(slot(adapter, 6));
        let mut factory: *mut c_void = null_mut();
        let hr = get_parent(adapter, &IID_IDXGI_FACTORY2, &mut factory);
        assert_eq!(hr, 0, "GetParent(IDXGIFactory2): {hr:#x}");

        // IDXGIFactory2::CreateSwapChainForComposition — slot 24
        let create_swapchain: extern "system" fn(
            *mut c_void,
            *mut c_void,
            *const SwapChainDesc1,
            *mut c_void,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(slot(factory, 24));
        let desc = SwapChainDesc1 {
            width: width as u32,
            height: height as u32,
            format: 87, // DXGI_FORMAT_B8G8R8A8_UNORM
            stereo: 0,
            sample_count: 1,
            sample_quality: 0,
            buffer_usage: 0x20, // DXGI_USAGE_RENDER_TARGET_OUTPUT
            buffer_count: 2,
            scaling: 0,     // DXGI_SCALING_STRETCH
            swap_effect: 4, // DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL
            alpha_mode: 1,  // DXGI_ALPHA_MODE_PREMULTIPLIED
            flags: 0,
        };
        let mut swapchain: *mut c_void = null_mut();
        let hr = create_swapchain(factory, gpu.device, &desc, null_mut(), &mut swapchain);
        assert_eq!(hr, 0, "CreateSwapChainForComposition: {hr:#x}");
        assert!(!swapchain.is_null());

        // IDXGISwapChain::GetBuffer — slot 9; ID3D11Device::CreateRenderTargetView — slot 9
        let get_buffer: extern "system" fn(*mut c_void, u32, *const Guid, *mut *mut c_void) -> i32 =
            std::mem::transmute(slot(swapchain, 9));
        let mut backbuffer: *mut c_void = null_mut();
        let hr = get_buffer(swapchain, 0, &IID_ID3D11_TEXTURE2D, &mut backbuffer);
        assert_eq!(hr, 0, "GetBuffer: {hr:#x}");
        let create_rtv: extern "system" fn(
            *mut c_void,
            *mut c_void,
            *const c_void,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(slot(gpu.device, 9));
        let mut rtv: *mut c_void = null_mut();
        let hr = create_rtv(gpu.device, backbuffer, null(), &mut rtv);
        assert_eq!(hr, 0, "CreateRenderTargetView: {hr:#x}");
        // ID3D11DeviceContext::ClearRenderTargetView — slot 50
        let clear: extern "system" fn(*mut c_void, *mut c_void, *const [f32; 4]) =
            std::mem::transmute(slot(gpu.context, 50));
        let magenta = [1.0f32, 0.0, 1.0, 1.0];
        clear(gpu.context, rtv, &magenta);
        // IDXGISwapChain::Present — slot 8
        let present: extern "system" fn(*mut c_void, u32, u32) -> i32 =
            std::mem::transmute(slot(swapchain, 8));

        // IDCompositionVisual::SetContent — slot 15; IDCompositionTarget::SetRoot — slot 3;
        // IDCompositionDevice::Commit — slot 3
        let set_content: extern "system" fn(*mut c_void, *mut c_void) -> i32 =
            std::mem::transmute(slot(visual, 15));
        let set_root: extern "system" fn(*mut c_void, *mut c_void) -> i32 =
            std::mem::transmute(slot(target, 3));
        let commit: extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(slot(dcomp, 3));
        assert_eq!(set_content(visual, swapchain), 0, "SetContent failed");
        assert_eq!(set_root(target, visual), 0, "SetRoot failed");
        assert_eq!(commit(dcomp), 0, "Commit failed");
        let hr = present(swapchain, 1, 0);
        assert_eq!(hr, 0, "Present: {hr:#x}");
        std::thread::sleep(Duration::from_millis(300));

        SetWindowPos(hwnd, HWND_TOPMOST, 1, 0, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        let before = capture_fraction_retry(&gpu, duplication)
            .expect("no frame arrived before the exclusion");
        println!(
            "dcomp overlay: magenta {:.3}, nonblack {:.3} before the exclusion",
            before.magenta, before.nonblack
        );
        assert!(
            before.magenta > 0.5,
            "the DComp window is not in the capture: {:.3} magenta",
            before.magenta
        );

        assert!(
            SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) != 0,
            "SetWindowDisplayAffinity failed: {}",
            GetLastError()
        );
        present(swapchain, 1, 0);
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        std::thread::sleep(Duration::from_millis(300));
        let after = capture_fraction_retry(&gpu, duplication)
            .expect("no frame arrived after the exclusion");
        println!(
            "dcomp overlay: magenta {:.3} -> {:.3}, nonblack {:.3} (1.0 = the desktop behind)",
            before.magenta, after.magenta, after.nonblack
        );

        DestroyWindow(hwnd);
        release(duplication);
        release(gpu.context);
        release(gpu.device);

        assert!(
            after.magenta < 0.05,
            "the excluded DComp window is still in the capture: {:.3}",
            after.magenta
        );
        assert!(
            after.nonblack > 0.5,
            "the frame is black behind the excluded DComp window ({:.3}) — the capture does not show the desktop",
            after.nonblack
        );
    }
}

// ---- Click-through input (PROBLEMS.md §3) ---------------------------------

use std::sync::atomic::{AtomicUsize, Ordering};

const WM_LBUTTONDOWN: u32 = 0x0201;
const PM_REMOVE: u32 = 1;
const HWND_TOPMOST: Hwnd = -1isize as Hwnd;
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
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

/// The window that received the last click, as an address.
static LAST_HIT: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn click_target_proc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_LBUTTONDOWN {
        LAST_HIT.store(hwnd as usize, Ordering::SeqCst);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[link(name = "user32")]
extern "system" {
    fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn mouse_event(flags: u32, dx: u32, dy: u32, data: u32, extra: usize);
}

/// Pump the thread's message queue for `ms`, dispatching to the window procs.
unsafe fn pump(ms: u64) {
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        let mut msg: Msg = std::mem::zeroed();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn register_click_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let name = wide("BilvaClickTarget");
        let wc = WndClassW {
            style: 0,
            wnd_proc: click_target_proc,
            class_extra: 0,
            window_extra: 0,
            instance: null_mut(),
            icon: null_mut(),
            cursor: null_mut(),
            background: null_mut(),
            menu_name: null(),
            class_name: name.as_ptr(),
        };
        RegisterClassW(&wc);
    });
}

/// A window that records the clicks it receives.
unsafe fn create_click_window(ex: u32, x: i32, y: i32, w: i32, h: i32) -> Hwnd {
    register_click_class();
    let class = wide("BilvaClickTarget");
    let title = wide("Bilva click target");
    CreateWindowExW(
        ex,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP | WS_VISIBLE,
        x,
        y,
        w,
        h,
        null_mut(),
        null_mut(),
        null_mut(),
        null_mut(),
    )
}

/// Click at a screen point, pump the queue, and return the window that got it
/// (null if none of ours did).
unsafe fn click_and_who(x: i32, y: i32) -> Hwnd {
    LAST_HIT.store(0, Ordering::SeqCst);
    SetCursorPos(x, y);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    pump(300);
    LAST_HIT.load(Ordering::SeqCst) as Hwnd
}

#[test]
fn a_click_passes_through_the_glass_overlay_but_not_through_an_element() {
    let _guard = desktop_lock();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4isize);
        let _ = SetThreadDpiAwarenessContext(-4isize);

        let mut old_cursor = Point { x: 0, y: 0 };
        GetCursorPos(&mut old_cursor);

        let x = 200;
        let y = 200;
        let size = 240;
        let cx = x + size / 2;
        let cy = y + size / 2;

        // the target: a topmost window that records clicks
        let target = create_click_window(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, x, y, size, size);
        assert!(!target.is_null(), "the click target window failed");

        // 1. a layered, transparent window with no NOREDIRECTIONBITMAP — the
        //    documented click-through arrangement (PROBLEMS.md §3)
        let overlay = create_click_window(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            x,
            y,
            size,
            size,
        );
        assert!(!overlay.is_null(), "the overlay window failed");
        let set_alpha = SetLayeredWindowAttributes(overlay, 0, 255, LWA_ALPHA);
        std::thread::sleep(Duration::from_millis(150));
        let hit_overlay = click_and_who(cx, cy);
        DestroyWindow(overlay);

        // 2. the DComp-style overlay: the same bits plus WS_EX_NOREDIRECTIONBITMAP,
        //    which is what the glass will actually use. Measured, not asserted.
        let dcomp = create_click_window(
            ex_style(WindowRole::GlassOverlay) | WS_EX_TOPMOST,
            x,
            y,
            size,
            size,
        );
        assert!(!dcomp.is_null(), "the DComp overlay window failed");
        let set_alpha_dcomp = SetLayeredWindowAttributes(dcomp, 0, 255, LWA_ALPHA);
        std::thread::sleep(Duration::from_millis(150));
        let hit_dcomp = click_and_who(cx, cy);
        DestroyWindow(dcomp);

        // 3. a glass element: not click-through, it takes the click itself
        let element = create_click_window(
            ex_style(WindowRole::GlassElement) | WS_EX_TOPMOST,
            x,
            y,
            size,
            size,
        );
        assert!(!element.is_null(), "the element window failed");
        std::thread::sleep(Duration::from_millis(150));
        let hit_element = click_and_who(cx, cy);
        DestroyWindow(element);

        DestroyWindow(target);
        SetCursorPos(old_cursor.x, old_cursor.y);

        println!("SetLayeredWindowAttributes(overlay) -> {set_alpha}");
        println!("SetLayeredWindowAttributes(dcomp)   -> {set_alpha_dcomp}");
        println!(
            "click over the layered+transparent overlay -> {hit_overlay:p} (target {target:p})"
        );
        println!("click over the NOREDIRECTIONBITMAP overlay -> {hit_dcomp:p} (target {target:p}, overlay {dcomp:p})");
        println!(
            "click over the element                     -> {hit_element:p} (element {element:p})"
        );

        assert_eq!(
            hit_overlay, target,
            "a click did not pass through the layered + transparent overlay"
        );
        assert_eq!(
            hit_dcomp, target,
            "a click did not pass through the NOREDIRECTIONBITMAP overlay"
        );
        assert_eq!(
            hit_element, element,
            "a click went through the glass element instead of landing on it"
        );
    }
}

/// Read the window handle the helper process prints on its first line.
fn read_child_hwnd(child: &mut Child) -> Hwnd {
    let out = child.stdout.as_mut().expect("the helper's stdout");
    let mut reader = std::io::BufReader::new(out);
    let mut line = String::new();
    std::io::BufRead::read_line(&mut reader, &mut line).expect("read the hwnd line");
    line.trim().parse::<usize>().expect("parse the hwnd") as Hwnd
}

/// The same click-through check, but the window under the overlay belongs to
/// another process: `WS_EX_TRANSPARENT` alone only passes clicks inside one
/// thread, so this is the case that matters (PROBLEMS.md §3).
#[test]
fn a_click_passes_through_the_overlay_across_processes() {
    let _guard = desktop_lock();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4isize);
        let _ = SetThreadDpiAwarenessContext(-4isize);

        let mut old_cursor = Point { x: 0, y: 0 };
        GetCursorPos(&mut old_cursor);

        let x = 200;
        let y = 200;
        let size = 240;
        let cx = x + size / 2;
        let cy = y + size / 2;
        let exe = env!("CARGO_BIN_EXE_click_target");
        let args = |timeout: &str| {
            [
                x.to_string(),
                y.to_string(),
                size.to_string(),
                size.to_string(),
                timeout.to_string(),
            ]
        };

        // 1. the glass overlay over a window owned by another process
        let mut child = Command::new(exe)
            .args(args("2500"))
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn click_target");
        let child_hwnd = read_child_hwnd(&mut child);

        let overlay = create_test_window(
            ex_style(WindowRole::GlassOverlay) | WS_EX_TOPMOST,
            WS_POPUP | WS_VISIBLE,
            size,
            size,
        );
        assert!(!overlay.is_null(), "the overlay window failed");
        SetWindowPos(overlay, HWND_TOPMOST, x, y, size, size, SWP_NOACTIVATE);
        SetLayeredWindowAttributes(overlay, 0, 255, LWA_ALPHA);
        std::thread::sleep(Duration::from_millis(200));

        click_and_who(cx, cy);
        let status = child.wait().expect("wait for the helper");
        DestroyWindow(overlay);
        println!(
            "cross-process click through the overlay: {status:?} (helper hwnd {child_hwnd:p})"
        );
        assert!(
            status.success(),
            "the other process did not receive the click through the overlay"
        );

        // 2. a glass element blocks it
        let mut child = Command::new(exe)
            .args(args("2500"))
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn click_target");
        let child_hwnd2 = read_child_hwnd(&mut child);

        let element = create_test_window(
            ex_style(WindowRole::GlassElement) | WS_EX_TOPMOST,
            WS_POPUP | WS_VISIBLE,
            size,
            size,
        );
        assert!(!element.is_null(), "the element window failed");
        SetWindowPos(element, HWND_TOPMOST, x, y, size, size, SWP_NOACTIVATE);
        std::thread::sleep(Duration::from_millis(200));

        click_and_who(cx, cy);
        let status = child.wait().expect("wait for the helper");
        DestroyWindow(element);
        println!(
            "cross-process click through the element: {status:?} (helper hwnd {child_hwnd2:p})"
        );
        assert!(
            !status.success(),
            "the click went through the element into the other process"
        );

        SetCursorPos(old_cursor.x, old_cursor.y);
    }
}
