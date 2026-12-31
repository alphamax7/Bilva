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
use std::ptr::{null, null_mut};
use std::sync::Once;
use std::time::Duration;

use bilva::pause::NotificationState;
use bilva::slot::{desktop_kind, slot_plan, DesktopKind, WallpaperHost};
use bilva::window::{ex_style, is_click_through, WindowNode, WindowRole};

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
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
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
    fn SetWindowPos(
        hwnd: Hwnd,
        after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn GetDC(hwnd: Hwnd) -> Hdc;
    fn ReleaseDC(hwnd: Hwnd, dc: Hdc) -> i32;
    fn GetPixel(dc: Hdc, x: i32, y: i32) -> u32;
    fn FillRect(dc: Hdc, rect: *const Rect, brush: Hbrush) -> i32;
    fn SetWindowDisplayAffinity(hwnd: Hwnd, affinity: u32) -> i32;
    fn GetWindowDisplayAffinity(hwnd: Hwnd, affinity: *mut u32) -> i32;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn GetSystemMetrics(index: i32) -> i32;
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
        let def = FindWindowExW(progman, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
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
        assert!(!hwnd.is_null(), "CreateWindowExW failed: {}", GetLastError());

        // step 7: flip to a child and parent it
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let child_style = (style & !WS_POPUP) | WS_CHILD | WS_VISIBLE;
        SetWindowLongPtrW(hwnd, GWL_STYLE, child_style as isize);
        SetParent(hwnd, host);

        // step 8: the alpha, after parenting
        let ok = SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        assert!(ok != 0, "SetLayeredWindowAttributes failed: {}", GetLastError());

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

        // read the screen back and count magenta pixels on a grid
        let screen = GetDC(null_mut());
        let mut hits = 0;
        let mut total = 0;
        for gy in 0..9 {
            for gx in 0..9 {
                let x = width * (2 * gx + 1) / 18;
                let y = height * (2 * gy + 1) / 18;
                if GetPixel(screen, x, y) == COLOR_MAGENTA {
                    hits += 1;
                }
                total += 1;
            }
        }
        ReleaseDC(null_mut(), screen);

        DestroyWindow(hwnd);

        println!("magenta points: {hits}/{total}");
        assert!(
            hits * 5 >= total,
            "the window is not visible behind the icons: {hits}/{total} magenta points"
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
        println!("corner preference is a Windows 11 (build 22000+) attribute; this build refused it");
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
// names the interface method and its vtable slot.

const D3D11_SDK_VERSION: u32 = 7;
const D3D_DRIVER_TYPE_HARDWARE: u32 = 1;
const D3D11_CREATE_DEVICE_BGRA_SUPPORT: u32 = 0x20;
const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
const DXGI_FORMAT_R16G16B16A16_FLOAT: u32 = 10;
const DXGI_ERROR_WAIT_TIMEOUT: u32 = 0x887A_0027;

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

#[test]
fn desktop_duplication_gives_a_frame_of_the_screen_size() {
    unsafe {
        // DuplicateOutput1 needs a DPI awareness context on the calling thread
        // (PROBLEMS.md §4); without one it returns DXGI_ERROR_UNSUPPORTED.
        // The process one may already be set (another test), so set the
        // thread's too — that is the ShareX fix.
        let _ = SetProcessDpiAwarenessContext(-4isize);
        let _ = SetThreadDpiAwarenessContext(-4isize);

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
        assert_eq!(hr, 0, "D3D11CreateDevice failed: {hr:#x}");
        assert!(!device.is_null());

        let dxgi_device = qi(device, &IID_IDXGIDEVICE).expect("no IDXGIDevice");

        // IDXGIDevice::GetAdapter — slot 7
        let get_adapter: extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(slot(dxgi_device, 7));
        let mut adapter: *mut c_void = null_mut();
        let hr = get_adapter(dxgi_device, &mut adapter);
        assert_eq!(hr, 0, "IDXGIDevice::GetAdapter failed: {hr:#x}");

        // IDXGIAdapter::EnumOutputs — slot 7
        let enum_outputs: extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(slot(adapter, 7));
        let mut output: *mut c_void = null_mut();
        let hr = enum_outputs(adapter, 0, &mut output);
        assert_eq!(hr, 0, "IDXGIAdapter::EnumOutputs failed: {hr:#x}");

        let output5 = qi(output, &IID_IDXGI_OUTPUT5).expect("no IDXGIOutput5");

        // IDXGIOutput5::DuplicateOutput1 — slot 26
        let duplicate_output1: extern "system" fn(
            *mut c_void,
            *mut c_void,
            u32,
            u32,
            *const u32,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(slot(output5, 26));
        let formats = [DXGI_FORMAT_B8G8R8A8_UNORM];
        let mut duplication: *mut c_void = null_mut();
        let hr = duplicate_output1(
            output5,
            device,
            0,
            formats.len() as u32,
            formats.as_ptr(),
            &mut duplication,
        );
        assert_eq!(hr, 0, "IDXGIOutput5::DuplicateOutput1 failed: {hr:#x}");
        assert!(!duplication.is_null());

        // IDXGIOutputDuplication::AcquireNextFrame — slot 8
        // (0-2 IUnknown, 3-6 IDXGIObject, 7 GetDesc, 8 AcquireNextFrame)
        let acquire_next_frame: extern "system" fn(
            *mut c_void,
            u32,
            *mut u8,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(slot(duplication, 8));
        let mut frame_info = [0u64; 16]; // DXGI_OUTDUPL_FRAME_INFO, 8-aligned
        let mut resource: *mut c_void = null_mut();
        let hr = acquire_next_frame(
            duplication,
            1000,
            frame_info.as_mut_ptr() as *mut u8,
            &mut resource,
        );
        assert!(
            hr == 0 || hr as u32 == DXGI_ERROR_WAIT_TIMEOUT,
            "AcquireNextFrame failed: {hr:#x}"
        );

        if hr == 0 {
            let texture = qi(resource, &IID_ID3D11_TEXTURE2D).expect("no ID3D11Texture2D");

            // ID3D11Texture2D::GetDesc — slot 10
            let get_desc: extern "system" fn(*mut c_void, *mut TextureDesc) =
                std::mem::transmute(slot(texture, 10));
            let mut desc = TextureDesc::default();
            get_desc(texture, &mut desc);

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

            release(texture);
            release(resource);

            // IDXGIOutputDuplication::ReleaseFrame — slot 14
            let release_frame: extern "system" fn(*mut c_void) -> i32 =
                std::mem::transmute(slot(duplication, 14));
            let _ = release_frame(duplication);
        }

        release(duplication);
        release(output5);
        release(output);
        release(adapter);
        release(dxgi_device);
        release(device);
    }
}
