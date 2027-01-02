//! WinRT through raw FFI: the tray callback (`ITrayNotify`), the media widget
//! (GSMTC) and the notification count (`UserNotificationListener`).

use super::*;

#[repr(C)]
pub(crate) struct NotifyItem {
    pub(crate) exe_name: *const u16,
    pub(crate) icon_text: *const u16,
    pub(crate) h_icon: *mut c_void,
    pub(crate) hwnd: isize,
    pub(crate) user_pref: u32,
    pub(crate) id: u32,
    pub(crate) guid: Guid,
}

#[repr(C)]
pub(crate) struct NotifyCbVtbl {
    pub(crate) query_interface:
        unsafe extern "system" fn(*mut NotifyCb, *const Guid, *mut *mut c_void) -> i32,
    pub(crate) add_ref: unsafe extern "system" fn(*mut NotifyCb) -> u32,
    pub(crate) release: unsafe extern "system" fn(*mut NotifyCb) -> u32,
    pub(crate) notify: unsafe extern "system" fn(*mut NotifyCb, u32, *const NotifyItem),
}

#[repr(C)]
pub(crate) struct NotifyCb {
    pub(crate) vtbl: *const NotifyCbVtbl,
}

// the single callback object: its vtable never changes, so one static is enough

pub(crate) unsafe extern "system" fn cb_query_interface(
    this: *mut NotifyCb,
    _iid: *const Guid,
    out: *mut *mut c_void,
) -> i32 {
    // IUnknown and INotificationCB are the same pointer here
    *out = this as *mut c_void;
    0
}

pub(crate) unsafe extern "system" fn cb_add_ref(_this: *mut NotifyCb) -> u32 {
    2 // a static object: never freed
}

pub(crate) unsafe extern "system" fn cb_release(_this: *mut NotifyCb) -> u32 {
    1
}

pub(crate) unsafe extern "system" fn cb_notify(_this: *mut NotifyCb, _event: u32, item: *const NotifyItem) {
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
    if let Ok(mut v) = SHELL.tray_icons.lock() {
        if !v.contains(&text) {
            v.push(text);
            if let Ok(mut h) = SHELL.tray_hicons.lock() {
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

/// One GSMTC query: the current session's title and artist.
pub(crate) fn now_playing() -> Option<String> {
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

/// The number of toast notifications in the action centre, or None when the
/// listener is not allowed.
pub(crate) fn windows_notification_count() -> Option<usize> {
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

/// Ask Explorer for the tray icons through ITrayNotify; returns how many were
/// collected (the texts are in `SHELL.tray_icons`).
pub(crate) fn tray_icons() -> usize {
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
    SHELL.tray_icons.lock().map(|v| v.len()).unwrap_or(0)
}
