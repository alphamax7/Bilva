//! Real sources: Wi-Fi, weather, battery, volume, brightness, the clock and
//! the date, the foreground window and the menu bar text.

use super::*;

/// The connected Wi-Fi SSID and its signal quality (0..100), from
/// `WlanQueryInterface(wlan_intf_opcode_current_connection = 7)`
/// (BubuOS's `FUN_140141370`). None when no interface is connected.
pub(crate) fn wifi_status() -> Option<(String, u32)> {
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

/// Is the machine online (a connected adapter, Wi-Fi or wired)?
pub(crate) fn online() -> bool {
    unsafe { InternetGetConnectedState(&mut 0u32, 0) != 0 }
}

/// Is the battery charging (AC online or the charging flag)?
pub(crate) fn battery_charging() -> bool {
    let mut st = SystemPowerStatus::default();
    unsafe {
        if GetSystemPowerStatus(&mut st) == 0 {
            return false;
        }
    }
    st.battery_flag & 0x08 != 0 || st.battery_flag & 0x01 != 0
}

/// Are Windows animations on? `SPI_GETCLIENTAREAANIMATION` (0x1042) — a
/// "the user turned animations off" flag for the tween and the pause rule.
pub(crate) fn animations_on() -> bool {
    let mut on: i32 = 1;
    unsafe {
        SystemParametersInfoW(0x1042, 0, &mut on as *mut i32 as *mut c_void, 0);
    }
    on != 0
}

/// The desktop wallpaper path (`SPI_GETDESKWALLPAPER`, 0x73), as Explorer
/// reads it.
pub(crate) fn wallpaper_path() -> String {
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
pub(crate) fn idle_seconds() -> u32 {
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
pub(crate) fn window_flags(hwnd: Hwnd) -> (bool, bool) {
    unsafe { (IsIconic(hwnd) != 0, IsZoomed(hwnd) != 0) }
}

/// The battery percentage, or `None` when there is no battery.
pub(crate) fn battery_percent() -> Option<u8> {
    let mut st = SystemPowerStatus::default();
    unsafe {
        if GetSystemPowerStatus(&mut st) == 0 || st.battery_life_percent == 255 {
            return None;
        }
    }
    Some(st.battery_life_percent)
}

/// The master volume as a percentage, read from winmm (`waveOutGetVolume`).
pub(crate) fn master_volume() -> Option<u8> {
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
pub(crate) fn monitor_brightness() -> Option<u8> {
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

/// Ask DWM to round the corners of the foreground window when
/// `bilva::corners::should_round` says it is safe to (not elevated, not
/// layered, no region, not ours). Runs on the 500 ms poll.
pub(crate) fn round_foreground(own: &[Hwnd]) {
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
                let last = SHELL.round_refused.swap(fg as isize, Ordering::SeqCst);
                if last != fg as isize {
                    println!(
                        "[shell] rounded corners refused for {fg:p} (elevated window?) — skipped"
                    );
                }
            }
        }
    }
}

/// The foreground window's menu bar titles (classic Win32 menus, `GetMenu`).
/// Modern/UWP apps have none — then the bar shows the window title instead.
pub(crate) fn foreground_menus() -> Vec<String> {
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

/// The menu bar text: the active app's menus (or its title) and the clock.
pub(crate) fn menu_bar_text(title: &str, menus: &[String], clock: &str) -> String {
    let left = if menus.is_empty() {
        title.to_string()
    } else {
        menus.join(" ")
    };
    format!("{left}  {clock}")
}

/// The menu bar's status labels (atlas rows 39..=42): tray, wifi, battery,
/// clock. The drawing block and the atlas block both use these.
pub(crate) fn tray_status_label() -> String {
    match SHELL.tray_icons.lock() {
        Ok(icons) if !icons.is_empty() => icons[0].chars().take(8).collect(),
        _ => "tray 0".into(),
    }
}

pub(crate) fn wifi_status_label() -> String {
    match SHELL.wifi_cache.lock().ok().and_then(|c| c.clone()) {
        Some((ssid, _)) => ssid.chars().take(12).collect::<String>(),
        None if online() => "wifi".into(),
        None => "offline".into(),
    }
}

pub(crate) fn battery_status_label() -> String {
    match battery_percent() {
        Some(p) if battery_charging() => format!("{p}%+"),
        Some(p) => format!("{p}%"),
        None => "ac".into(),
    }
}

/// The foreground window's icon: WM_GETICON (big, then small), then the
/// class icon — 0 when the window has none.
pub(crate) fn foreground_icon(hwnd: Hwnd) -> isize {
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

/// The foreground window's title (the menu bar shows it next to the clock).
pub(crate) fn foreground_title() -> String {
    // read from the state store, which the window events keep fresh
    if let Ok(guard) = SHELL.state.lock() {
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

/// One blocking GET to wttr.in, parsed by `bilva::weather`.
pub(crate) fn fetch_weather() -> Option<String> {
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
pub(crate) fn local_date_text() -> String {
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

/// The clock text for the menu bar: the local time as `HH:MM`.
pub(crate) fn local_clock_text() -> String {
    let mut st = SystemTime::default();
    unsafe { GetLocalTime(&mut st) };
    let seconds = st.hour as u32 * 3600 + st.minute as u32 * 60;
    bilva::menubar::clock_text(seconds, true)
}

/// The build stamp: `BILVA_BUILD` (run.ps1 bumps and sets it) or the `BUILD`
/// file next to where the program runs, or "dev".
pub(crate) fn build_version() -> String {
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
