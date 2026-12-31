//! Spike B — present a wgpu frame through a DirectComposition swap chain in
//! the wallpaper slot (`PROBLEMS.md` §2, `TODO.md` Spike B).
//!
//! Windows only. Build and run:
//!
//! ```text
//! cargo run --release --features spike-b --bin spike_b
//! ```
//!
//! It does the Spike A slotting (a child of Progman, or of the WorkerW
//! sibling on a classic desktop, z-ordered directly below `SHELLDLL_DefView`)
//! with a `WS_EX_NOREDIRECTIONBITMAP` window, creates a wgpu DX12 surface with
//! `Dx12SwapchainKind::DxgiFromVisual`, clears the frame to magenta, presents
//! it, and counts how many desktop pixels are magenta afterwards.
//!
//! Exit code 0: the frame is visible behind the icons.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::num::NonZeroIsize;
    use std::ptr::{null, null_mut};
    use std::time::Duration;

    type Hwnd = *mut c_void;
    type Hdc = *mut c_void;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

    const GWL_STYLE: i32 = -16;
    const GWL_EXSTYLE: i32 = -20;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;

    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const WS_EX_NOREDIRECTIONBITMAP: u32 = 0x0020_0000;

    const SW_SHOWNOACTIVATE: i32 = 4;
    const SWP_NOSIZE: u32 = 0x1;
    const SWP_NOMOVE: u32 = 0x2;
    const SWP_NOACTIVATE: u32 = 0x10;
    const SMTO_NORMAL: u32 = 0;

    const COLOR_MAGENTA: u32 = 0x00FF_00FF;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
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
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetDC(hwnd: Hwnd) -> Hdc;
        fn ReleaseDC(hwnd: Hwnd, dc: Hdc) -> i32;
        fn GetPixel(dc: Hdc, x: i32, y: i32) -> u32;
        fn WindowFromPoint(point: Point) -> Hwnd;
        fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
        fn SetThreadDpiAwarenessContext(ctx: isize) -> isize;
    }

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

    /// `SHELLDLL_DefView` and the window that owns it.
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

    /// Classic desktop: the top-level WorkerW after the window that owns
    /// `SHELLDLL_DefView`.
    fn find_workerw_sibling(defview_owner: Hwnd) -> Option<Hwnd> {
        let mut after = false;
        for hwnd in top_level_windows() {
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

    unsafe fn register_test_class() {
        let name = wide("BilvaSpikeB");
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
    }

    /// Create the wallpaper window and slot it below the icons
    /// (`PROBLEMS.md` §1, steps 6–10). Returns the window and the DefView it
    /// sits under.
    unsafe fn slot_window(width: i32, height: i32) -> (Hwnd, Hwnd) {
        let progman = FindWindowW(wide("Progman").as_ptr(), null());
        assert!(!progman.is_null(), "no Progman window");

        // step 4: ask the shell for its wallpaper layer
        let mut result: usize = 0;
        SendMessageTimeoutW(progman, 0x052C, 0xD, 1, SMTO_NORMAL, 1000, &mut result);

        let (defview, owner) = find_defview(progman).expect("no SHELLDLL_DefView");
        let raised = ex_style_of(progman) & WS_EX_NOREDIRECTIONBITMAP != 0;
        let host = if raised {
            progman
        } else {
            find_workerw_sibling(owner).expect("no WorkerW sibling after DefView")
        };

        register_test_class();
        let class = wide("BilvaSpikeB");
        let title = wide("Bilva Spike B");

        // step 6: a top-level popup first; with the DComp presentation the
        // window carries WS_EX_NOREDIRECTIONBITMAP instead of WS_EX_LAYERED
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            width,
            height,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        assert!(!hwnd.is_null(), "CreateWindowExW failed");

        // step 7: flip to a child and parent it
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let child_style = (style & !WS_POPUP) | WS_CHILD | WS_VISIBLE;
        SetWindowLongPtrW(hwnd, GWL_STYLE, child_style as isize);
        SetParent(hwnd, host);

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

        (hwnd, defview)
    }

    fn is_desktop_window(hwnd: Hwnd) -> bool {
        if hwnd.is_null() {
            return false;
        }
        matches!(
            class_name(hwnd).as_str(),
            "Progman" | "WorkerW" | "SHELLDLL_DefView" | "SysListView32" | "BilvaSpikeB"
        )
    }

    pub fn run() {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(-4isize);
            let _ = SetThreadDpiAwarenessContext(-4isize);
        }

        let width = unsafe { GetSystemMetrics(0) };
        let height = unsafe { GetSystemMetrics(1) };
        assert!(width > 0 && height > 0);

        let (hwnd, defview) = unsafe { slot_window(width, height) };
        println!("window {hwnd:p} slotted below DefView {defview:p}");

        // ---- the wgpu surface: DX12 + DirectComposition ----
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::DX12;
        desc.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
        let instance = wgpu::Instance::new(desc);

        let handle = wgpu::rwh::Win32WindowHandle::new(
            NonZeroIsize::new(hwnd as isize).expect("window handle"),
        );
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(wgpu::rwh::RawDisplayHandle::Windows(
                    wgpu::rwh::WindowsDisplayHandle::new(),
                )),
                raw_window_handle: wgpu::rwh::RawWindowHandle::Win32(handle),
            })
        }
        .expect("create_surface_unsafe");
        println!("surface created (DxgiFromVisual)");

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .expect("no adapter for the surface");
        let info = adapter.get_info();
        println!(
            "adapter: {} ({:?}, {:?})",
            info.name, info.backend, info.device_type
        );

        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("device");

        let caps = surface.get_capabilities(&adapter);
        let mut config = surface
            .get_default_config(&adapter, width as u32, height as u32)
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
        println!(
            "config: {}x{} {:?} alpha {:?}, alpha modes {:?}",
            config.width, config.height, config.format, config.alpha_mode, caps.alpha_modes
        );
        surface.configure(&device, &config);

        // ---- clear the frame to magenta and present it ----
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            other => {
                eprintln!("get_current_texture: {other:?}");
                unsafe { DestroyWindow(hwnd) };
                std::process::exit(3);
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("spike_b"),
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

        std::thread::sleep(Duration::from_millis(500));

        // ---- is it visible behind the icons? ----
        let mut hits = 0;
        let mut desktop_points = 0;
        let mut covered = 0;
        unsafe {
            let screen = GetDC(null_mut());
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
        }

        println!(
            "magenta points: {hits}/{desktop_points} desktop points ({covered} of 81 covered by other windows)"
        );

        unsafe { DestroyWindow(hwnd) };

        if desktop_points >= 20 && hits * 2 >= desktop_points {
            println!("SPIKE B: OK — the DirectComposition frame is visible behind the icons");
        } else {
            eprintln!("SPIKE B: FAILED — the frame is not visible behind the icons");
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
fn main() {
    imp::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("spike_b is Windows only");
    std::process::exit(2);
}
