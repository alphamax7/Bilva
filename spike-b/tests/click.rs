//! Does a click pass through a glass overlay that really has a
//! DirectComposition surface?
//!
//! The root crate's click test (`tests/windows.rs`) uses plain windows with
//! the right style bits. This one gives the overlay a wgpu 31 DX12 surface
//! (`DxgiFromVisual`) and clicks again: a click over the DComp overlay must
//! reach the window below, and a click over a glass element must land on the
//! element.
//!
//! Windows only: `cargo test` inside `spike-b/`.

#![cfg(windows)]

use std::ffi::c_void;
use std::num::NonZeroIsize;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;
use std::time::Duration;

use bilva::window::{ex_style, WindowRole};

type Hwnd = *mut c_void;
type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

const LWA_ALPHA: u32 = 0x2;
const HWND_TOPMOST: Hwnd = -1isize as Hwnd;

const WM_LBUTTONDOWN: u32 = 0x0201;
const PM_REMOVE: u32 = 1;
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

static LAST_HIT: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn click_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    if msg == WM_LBUTTONDOWN {
        LAST_HIT.store(hwnd as usize, Ordering::SeqCst);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[link(name = "user32")]
extern "system" {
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
    fn SetWindowPos(
        hwnd: Hwnd,
        after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn SetLayeredWindowAttributes(hwnd: Hwnd, key: u32, alpha: u8, flags: u32) -> i32;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn mouse_event(flags: u32, dx: u32, dy: u32, data: u32, extra: usize);
    fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    fn SetThreadDpiAwarenessContext(ctx: isize) -> isize;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let name = wide("BilvaSpikeBOverlay");
        let wc = WndClassW {
            style: 0,
            wnd_proc: click_proc,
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

unsafe fn create_window(ex: u32, x: i32, y: i32, w: i32, h: i32) -> Hwnd {
    register_class();
    let class = wide("BilvaSpikeBOverlay");
    let title = wide("Bilva DComp overlay");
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

/// Click at a screen point, pump the queue, return the window that got it.
unsafe fn click_and_who(x: i32, y: i32) -> Hwnd {
    LAST_HIT.store(0, Ordering::SeqCst);
    SetCursorPos(x, y);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    pump(300);
    LAST_HIT.load(Ordering::SeqCst) as Hwnd
}

/// Everything that must stay alive while the frame is on screen.
struct Presented {
    _instance: wgpu::Instance,
    _surface: wgpu::Surface<'static>,
    _device: wgpu::Device,
    _queue: wgpu::Queue,
}

/// Create a DX12 `DxgiFromVisual` surface on `hwnd`, clear it to magenta and
/// present one frame.
fn present_magenta(hwnd: Hwnd, width: u32, height: u32) -> Presented {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::DX12;
    desc.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    let instance = wgpu::Instance::new(desc);

    let handle =
        wgpu::rwh::Win32WindowHandle::new(NonZeroIsize::new(hwnd as isize).expect("window handle"));
    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(wgpu::rwh::RawDisplayHandle::Windows(
                wgpu::rwh::WindowsDisplayHandle::new(),
            )),
            raw_window_handle: wgpu::rwh::RawWindowHandle::Win32(handle),
        })
    }
    .expect("create_surface_unsafe");

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        compatible_surface: Some(&surface),
        ..Default::default()
    }))
    .expect("no adapter for the surface");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("device");

    let caps = surface.get_capabilities(&adapter);
    let mut config = surface
        .get_default_config(&adapter, width, height)
        .expect("no default surface config");
    config.present_mode = wgpu::PresentMode::Fifo;
    config.alpha_mode = if caps
        .alpha_modes
        .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
    {
        wgpu::CompositeAlphaMode::PreMultiplied
    } else {
        wgpu::CompositeAlphaMode::Opaque
    };
    surface.configure(&device, &config);

    let frame = match surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
        other => panic!("get_current_texture: {other:?}"),
    };
    let view = frame
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("spike_b click test"),
    });
    {
        let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clear to magenta"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 1.0,
                        g: 0.0,
                        b: 1.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }
    queue.submit(std::iter::once(encoder.finish()));
    queue.present(frame);

    Presented {
        _instance: instance,
        _surface: surface,
        _device: device,
        _queue: queue,
    }
}

#[test]
fn a_click_passes_through_a_dcomp_overlay_but_not_through_a_dcomp_element() {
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

        let target = create_window(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, x, y, size, size);
        assert!(!target.is_null(), "the click target window failed");

        // 1. the glass overlay: the GlassOverlay style bits + a real DComp surface
        let overlay = create_window(
            ex_style(WindowRole::GlassOverlay) | WS_EX_TOPMOST,
            x,
            y,
            size,
            size,
        );
        assert!(!overlay.is_null(), "the overlay window failed");
        SetWindowPos(overlay, HWND_TOPMOST, x, y, size, size, 0x10);
        SetLayeredWindowAttributes(overlay, 0, 255, LWA_ALPHA);
        let presented = present_magenta(overlay, size as u32, size as u32);
        std::thread::sleep(Duration::from_millis(300));

        let hit_overlay = click_and_who(cx, cy);
        drop(presented);
        DestroyWindow(overlay);

        // 2. the glass element: not click-through, with the same DComp surface
        let element = create_window(
            ex_style(WindowRole::GlassElement) | WS_EX_TOPMOST,
            x,
            y,
            size,
            size,
        );
        assert!(!element.is_null(), "the element window failed");
        SetWindowPos(element, HWND_TOPMOST, x, y, size, size, 0x10);
        let presented = present_magenta(element, size as u32, size as u32);
        std::thread::sleep(Duration::from_millis(300));

        let hit_element = click_and_who(cx, cy);
        drop(presented);
        DestroyWindow(element);

        DestroyWindow(target);
        SetCursorPos(old_cursor.x, old_cursor.y);

        println!(
            "click over the DComp overlay -> {hit_overlay:p} (target {target:p}, overlay {overlay:p})"
        );
        println!(
            "click over the DComp element -> {hit_element:p} (element {element:p})"
        );

        assert_eq!(
            hit_overlay, target,
            "a click did not pass through the DirectComposition overlay"
        );
        assert_eq!(
            hit_element, element,
            "a click went through the DirectComposition element"
        );
    }
}
