//! Helper for the cross-process click test (`tests/windows.rs`).
//!
//! Creates a topmost window at the given rectangle in **its own process**,
//! prints the window handle on stdout, then waits for a left click. Exits 0
//! if a click arrives before the timeout, 1 otherwise.
//!
//! Usage: `click_target <x> <y> <w> <h> <timeout_ms>`

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::io::Write;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    type Hwnd = *mut c_void;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const PM_REMOVE: u32 = 1;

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

    static CLICKED: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        if msg == WM_LBUTTONDOWN {
            CLICKED.store(true, Ordering::SeqCst);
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
        fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn run() {
        let args: Vec<String> = std::env::args().collect();
        let arg = |i: usize, default: i32| -> i32 {
            args.get(i).and_then(|s| s.parse().ok()).unwrap_or(default)
        };
        let x = arg(1, 200);
        let y = arg(2, 200);
        let w = arg(3, 240);
        let h = arg(4, 240);
        let timeout = arg(5, 4000) as u64;

        unsafe {
            let class = wide("BilvaClickTargetProc");
            let wc = WndClassW {
                style: 0,
                wnd_proc: wnd_proc,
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

            let title = wide("Bilva cross-process click target");
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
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
            );
            if hwnd.is_null() {
                eprintln!("click_target: CreateWindowExW failed");
                std::process::exit(2);
            }

            // the parent reads this line to learn the handle
            println!("{}", hwnd as usize);
            let _ = std::io::stdout().flush();

            let start = Instant::now();
            loop {
                let mut msg: Msg = std::mem::zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if CLICKED.load(Ordering::SeqCst) {
                    std::process::exit(0);
                }
                if start.elapsed() > Duration::from_millis(timeout) {
                    std::process::exit(1);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

#[cfg(windows)]
fn main() {
    imp::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("click_target is a Windows-only helper");
    std::process::exit(2);
}
