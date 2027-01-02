//! The Win32 structs and the `extern "system"` declarations (the constants
//! stay in `main.rs`). `main.rs` re-exports these with `use win::*;`.

use super::*;

pub(crate) type Hwnd = *mut c_void;

#[repr(C)]
pub(crate) struct Point {
    pub(crate) x: i32,
    pub(crate) y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(crate) struct Rect {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

/// `MONITORINFO` for `GetMonitorInfoW`: the monitor rect, the work area and
/// the flags (`1` = primary).
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(crate) struct MonitorInfo {
    pub(crate) cb_size: u32,
    pub(crate) monitor: Rect,
    pub(crate) work: Rect,
    pub(crate) flags: u32,
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct SystemTime {
    pub(crate) year: u16,
    pub(crate) month: u16,
    pub(crate) day_of_week: u16,
    pub(crate) day: u16,
    pub(crate) hour: u16,
    pub(crate) minute: u16,
    pub(crate) second: u16,
    pub(crate) milliseconds: u16,
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct SystemPowerStatus {
    pub(crate) ac_line_status: u8,
    pub(crate) battery_flag: u8,
    pub(crate) battery_life_percent: u8,
    pub(crate) system_status_flag: u8,
    pub(crate) battery_life_time: u32,
    pub(crate) battery_full_life_time: u32,
}

#[link(name = "advapi32")]
extern "system" {
    /// The registry (GpuPreference=1 in `--prefer-integrated`).
    pub fn RegCreateKeyExW(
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
    pub fn RegSetValueExW(
        key: isize,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        len: u32,
    ) -> i32;
    pub fn RegCloseKey(key: isize) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetLocalTime(time: *mut SystemTime);
    pub fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    pub fn GetTickCount() -> u32;
    pub fn GetCurrentProcessId() -> u32;
}

#[link(name = "wlanapi")]
extern "system" {
    pub fn WlanOpenHandle(
        client_version: u32,
        reserved: *mut c_void,
        negotiated: *mut u32,
        handle: *mut *mut c_void,
    ) -> u32;
    pub fn WlanEnumInterfaces(
        handle: *mut c_void,
        reserved: *mut c_void,
        list: *mut *mut c_void,
    ) -> u32;
    pub fn WlanQueryInterface(
        handle: *mut c_void,
        guid: *const u8,
        opcode: u32,
        reserved: *mut c_void,
        size: *mut u32,
        data: *mut *mut c_void,
        opcode_value_type: *mut u32,
    ) -> u32;
    pub fn WlanFreeMemory(ptr: *mut c_void);
    pub fn WlanCloseHandle(handle: *mut c_void, reserved: *mut c_void) -> u32;
}

/// `BITMAPINFOHEADER` (wingdi.h), 40 bytes.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct BitmapInfoHeader {
    pub(crate) bi_size: u32,
    pub(crate) bi_width: i32,
    pub(crate) bi_height: i32,
    pub(crate) bi_planes: u16,
    pub(crate) bi_bit_count: u16,
    pub(crate) bi_compression: u32,
    pub(crate) bi_size_image: u32,
    pub(crate) bi_x_pels_per_meter: i32,
    pub(crate) bi_y_pels_per_meter: i32,
    pub(crate) bi_clr_used: u32,
    pub(crate) bi_clr_important: u32,
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    pub fn CreateDIBSection(
        hdc: *mut c_void,
        bmi: *const BitmapInfoHeader,
        usage: u32,
        bits: *mut *mut c_void,
        section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    pub fn SelectObject(hdc: *mut c_void, obj: *mut c_void) -> *mut c_void;
    pub fn DeleteObject(obj: *mut c_void) -> i32;
    pub fn DeleteDC(hdc: *mut c_void) -> i32;
    pub fn GdiFlush() -> i32;
    /// Blit a top-down 32-bit DIB straight into a DC (the editor window).
    pub fn SetDIBitsToDevice(
        hdc: *mut c_void,
        x_dest: i32,
        y_dest: i32,
        w: u32,
        h: u32,
        x_src: i32,
        y_src: i32,
        start_scan: u32,
        scan_lines: u32,
        bits: *const c_void,
        bmi: *const BitmapInfoHeader,
        usage: u32,
    ) -> i32;
}

#[link(name = "user32")]
extern "system" {
    /// PW_RENDERFULLCONTENT (2): what UWP and Chromium windows need.
    pub fn PrintWindow(hwnd: Hwnd, hdc: *mut c_void, flags: u32) -> i32;
    pub fn GetDC(hwnd: Hwnd) -> *mut c_void;
    pub fn ReleaseDC(hwnd: Hwnd, hdc: *mut c_void) -> i32;
    /// Block until the thread has a message (the editor idles here).
    pub fn WaitMessage() -> i32;
}

/// `APPBARDATA` (shellapi.h), 48 bytes on x64.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct AppBarData {
    pub(crate) cb_size: u32,
    pub(crate) hwnd: isize,
    pub(crate) callback_message: u32,
    pub(crate) edge: u32,
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
    pub(crate) lparam: isize,
}

#[link(name = "shell32")]
extern "system" {
    /// The menu bar as a real app bar (BubuOS's `FUN_1400be1c0`): ABM_NEW,
    /// ABM_QUERYPOS, ABM_SETPOS; ABM_REMOVE on exit.
    pub fn SHAppBarMessage(message: u32, data: *mut AppBarData) -> usize;
}

#[link(name = "wtsapi32")]
extern "system" {
    pub fn WTSRegisterSessionNotification(hwnd: Hwnd, flags: u32) -> i32;
    pub fn WTSUnRegisterSessionNotification(hwnd: Hwnd) -> i32;
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterPowerSettingNotification(
        hwnd: Hwnd,
        guid: *const Guid,
        flags: u32,
    ) -> *mut c_void;
    pub fn UnregisterPowerSettingNotification(handle: *mut c_void) -> i32;
}

/// A Windows GUID in its real memory layout (data1, data2, data3, data4) —
/// the same shape the Windows tests use.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Guid {
    pub(crate) data1: u32,
    pub(crate) data2: u16,
    pub(crate) data3: u16,
    pub(crate) data4: [u8; 8],
}

#[link(name = "wininet")]
extern "system" {
    /// Is the machine on a network (any adapter)?
    pub fn InternetGetConnectedState(flags: *mut u32, reserved: u32) -> i32;
}

/// `LASTINPUTINFO` (winuser.h).
#[repr(C)]
pub(crate) struct LastInputInfo {
    pub(crate) cb_size: u32,
    pub(crate) dw_time: u32,
}

#[link(name = "shell32")]
extern "system" {
    pub fn ShellExecuteW(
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
    pub fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    pub fn GlobalLock(handle: *mut c_void) -> *mut c_void;
    pub fn GlobalUnlock(handle: *mut c_void) -> i32;
    /// Ctrl+C in the console: the shell exits through its own cleanup instead
    /// of being killed mid-frame.
    pub fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
    /// Last-chance report for an access violation: the code, the faulting
    /// address, the DLL it is in and the last milestone reached.
    pub fn SetUnhandledExceptionFilter(
        filter: Option<unsafe extern "system" fn(*mut ExceptionPointers) -> i32>,
    ) -> *mut c_void;
    pub fn GetModuleHandleExW(flags: u32, addr: *const u16, module: *mut *mut c_void) -> i32;
    pub fn GetStdHandle(which: i32) -> *mut c_void;
    pub fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *mut c_void,
        disposition: u32,
        flags: u32,
        template: *mut c_void,
    ) -> *mut c_void;
    pub fn WriteFile(
        handle: *mut c_void,
        buf: *const c_void,
        len: u32,
        written: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
}

/// `EXCEPTION_RECORD` (winnt.h) — the fields the crash report reads.
#[repr(C)]
pub(crate) struct ExceptionRecord {
    pub(crate) code: u32,
    pub(crate) flags: u32,
    pub(crate) record: *mut c_void,
    pub(crate) address: *mut c_void,
    pub(crate) num_params: u32,
    pub(crate) info: [usize; 15],
}

#[repr(C)]
pub(crate) struct ExceptionPointers {
    pub(crate) record: *mut ExceptionRecord,
    pub(crate) context: *mut c_void,
}

/// A fixed buffer for the crash line: no heap, no locks.
pub(crate) struct CrashBuf {
    pub(crate) b: [u8; 600],
    pub(crate) n: usize,
}

impl CrashBuf {
    pub(crate) fn put(&mut self, s: &[u8]) {
        for &c in s {
            if self.n < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
    }
    pub(crate) fn hex(&mut self, mut v: usize) {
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

#[link(name = "winmm")]
extern "system" {
    /// The master output volume, 0..0xFFFF per channel (low = left, high = right).
    pub fn waveOutGetVolume(device: *mut c_void, volume: *mut u32) -> u32;
}

#[link(name = "dxva2")]
extern "system" {
    /// Monitor brightness, 0..=100 — the same value the OSD shows.
    pub fn GetMonitorBrightness(
        monitor: *mut c_void,
        minimum: *mut u32,
        current: *mut u32,
        maximum: *mut u32,
    ) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(hwnd: Hwnd, attr: u32, value: *const c_void, size: u32) -> i32;
    pub fn DwmGetWindowAttribute(hwnd: Hwnd, attr: u32, value: *mut c_void, size: u32) -> i32;
    pub fn GetWindowRgnBox(hwnd: Hwnd, rect: *mut Rect) -> i32;
    pub fn GetMenu(hwnd: Hwnd) -> *mut c_void;
    pub fn GetMenuItemCount(menu: *mut c_void) -> i32;
    pub fn GetMenuStringW(menu: *mut c_void, item: u32, buf: *mut u16, max: i32, flags: u32) -> i32;
    pub fn SetCapture(hwnd: Hwnd) -> Hwnd;
    pub fn SetWinEventHook(
        event_min: u32,
        event_max: u32,
        module: *mut c_void,
        proc_: Option<unsafe extern "system" fn(isize, u32, Hwnd, i32, i32, u32, u32)>,
        id_process: u32,
        id_thread: u32,
        flags: u32,
    ) -> isize;
    pub fn UnhookWinEvent(hook: isize) -> i32;
    pub fn ReleaseCapture() -> i32;
}

#[link(name = "runtimeobject")]
extern "system" {
    pub fn RoInitialize(init_type: u32) -> i32;
    pub fn WindowsCreateString(src: *const u16, len: u32, out: *mut *mut c_void) -> i32;
    pub fn RoGetActivationFactory(hstr: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32;
    pub fn WindowsDeleteString(hstr: *mut c_void) -> i32;
    pub fn WindowsGetStringRawBuffer(hstr: *mut c_void, len: *mut u32) -> *const u16;
}

/// `SHFILEINFOW` (shellapi.h): the icon the shell associates with a file.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ShFileInfo {
    pub(crate) hicon: isize,
    pub(crate) i_icon: i32,
    pub(crate) attributes: u32,
    pub(crate) display_name: [u16; 260],
    pub(crate) type_name: [u16; 80],
}

#[repr(C)]
pub(crate) struct Msg {
    pub(crate) hwnd: Hwnd,
    pub(crate) message: u32,
    pub(crate) wparam: usize,
    pub(crate) lparam: isize,
    pub(crate) time: u32,
    pub(crate) pt: Point,
    pub(crate) private: u32,
}

#[repr(C)]
pub(crate) struct WndClassW {
    pub(crate) style: u32,
    pub(crate) wnd_proc: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
    pub(crate) class_extra: i32,
    pub(crate) window_extra: i32,
    pub(crate) instance: *mut c_void,
    pub(crate) icon: *mut c_void,
    pub(crate) cursor: *mut c_void,
    pub(crate) background: *mut c_void,
    pub(crate) menu_name: *const u16,
    pub(crate) class_name: *const u16,
}

#[link(name = "user32")]
extern "system" {
    pub fn MonitorFromWindow(hwnd: Hwnd, flags: u32) -> *mut c_void;
    /// WDA_EXCLUDEFROMCAPTURE: the glass never sees itself in the capture.
    pub fn SetWindowDisplayAffinity(hwnd: Hwnd, affinity: u32) -> i32;
    pub fn RegisterClassW(wc: *const WndClassW) -> u16;
    pub fn CreateWindowExW(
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
    pub fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    pub fn ShowWindowAsync(hwnd: Hwnd, cmd: i32) -> i32;
    pub fn IsIconic(hwnd: Hwnd) -> i32;
    pub fn IsZoomed(hwnd: Hwnd) -> i32;
    pub fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, winini: u32) -> i32;
    pub fn GetLastInputInfo(lii: *mut LastInputInfo) -> i32;
    pub fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    pub fn DestroyWindow(hwnd: Hwnd) -> i32;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn EnumDisplayMonitors(
        hdc: *mut c_void,
        clip: *const Rect,
        cb: unsafe extern "system" fn(isize, isize, *mut Rect, isize) -> i32,
        lparam: isize,
    ) -> i32;
    pub fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
    pub fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    pub fn SetThreadDpiAwarenessContext(ctx: isize) -> isize;
    pub fn GetCursorPos(point: *mut Point) -> i32;
    pub fn SetCursorPos(x: i32, y: i32) -> i32;
    pub fn RegisterHotKey(hwnd: Hwnd, id: i32, modifiers: u32, vk: u32) -> i32;
    pub fn RegisterWindowMessageW(name: *const u16) -> u32;
    pub fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    pub fn PostQuitMessage(exit_code: i32);
    pub fn CreateMutexW(attrs: *mut c_void, owner: i32, name: *const u16) -> *mut c_void;
    pub fn GetLastError() -> u32;
    pub fn GetModuleFileNameW(module: *mut c_void, buf: *mut u16, max: u32) -> u32;
    pub fn FindWindowW(class: *const u16, name: *const u16) -> Hwnd;
    pub fn SendMessageTimeoutW(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
        flags: u32,
        timeout: u32,
        result: *mut isize,
    ) -> isize;
    pub fn GetClassLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    pub fn DestroyIcon(icon: isize) -> i32;
    pub fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
    pub fn QueryFullProcessImageNameW(
        process: *mut c_void,
        flags: u32,
        buf: *mut u16,
        size: *mut u32,
    ) -> i32;
    pub fn CloseHandle(handle: *mut c_void) -> i32;
    pub fn AddFontMemResourceEx(
        data: *const c_void,
        size: u32,
        reserved: *mut c_void,
        count: *mut u32,
    ) -> *mut c_void;
    pub fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> isize;
    pub fn MapViewOfFile(
        mapping: isize,
        access: u32,
        off_high: u32,
        off_low: u32,
        bytes: usize,
    ) -> *mut c_void;
    pub fn SHQueryUserNotificationState(state: *mut u32) -> i32;
    pub fn OpenClipboard(hwnd: Hwnd) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
    pub fn CloseClipboard() -> i32;
    pub fn GetForegroundWindow() -> Hwnd;
    pub fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    pub fn EnumWindows(proc_: unsafe extern "system" fn(Hwnd, isize) -> i32, lparam: isize) -> i32;
    pub fn IsWindowVisible(hwnd: Hwnd) -> i32;
    pub fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
    pub fn GetClassNameW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
    pub fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    pub fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    pub fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    pub fn TranslateMessage(msg: *const Msg) -> i32;
    pub fn DispatchMessageW(msg: *const Msg) -> isize;
}

/// `TRACKMOUSEEVENT` (winuser.h).
#[repr(C)]
pub(crate) struct TrackMouseEvent {
    pub(crate) cb_size: u32,
    pub(crate) flags: u32,
    pub(crate) hwnd_track: isize,
    pub(crate) hover_time: u32,
}

#[link(name = "user32")]
extern "system" {
    pub fn TrackMouseEvent(tme: *mut TrackMouseEvent) -> i32;
    // the low bit is "pressed since the last call": the keyboard for the
    // surfaces that have no focused window of their own
    pub fn GetAsyncKeyState(vk: i32) -> i16;
}
