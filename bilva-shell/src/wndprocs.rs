//! The window procedures, the element windows, the app bar and the shell state
//! refresh.

use super::*;

#[allow(clippy::too_many_arguments)] // the WinEventProc signature
pub(crate) unsafe extern "system" fn osd_hook(
    _hook: isize,
    _event: u32,
    hwnd: Hwnd,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.is_null() {
        return;
    }
    let mut buf = [0u16; 64];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
    let title = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    if title != "Volume" && title != "Brightness" {
        return;
    }
    // only the system OSD (a CoreWindow / XAML island), never a normal app
    let mut cls = [0u16; 64];
    let c = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
    let class = String::from_utf16_lossy(&cls[..c.min(cls.len())]);
    let is_osd = class.contains("CoreWindow")
        || class == "NativeHWNDHost"
        || class == "XamlExplorerHostIslandWindow";
    if !is_osd {
        return;
    }
    ShowWindowAsync(hwnd, SW_HIDE);
    SHELL.flyout_open.store(true, Ordering::SeqCst);
    if let Ok(mut until) = SHELL.flyout_until.lock() {
        *until = Some(std::time::Instant::now() + Duration::from_secs(3));
    }
    println!("[shell] system OSD \"{title}\" replaced by the glass flyout");
}

/// Resize or hide the notification click target to match the card.
pub(crate) fn sync_notify_element(el: Hwnd, width: i32, count: usize) {
    if el.is_null() {
        return;
    }
    unsafe {
        if count == 0 {
            ShowWindow(el, SW_HIDE);
        } else {
            // the card is centred at width - 190 and shows at most NOTE_ROWS
            // notes: the click target follows both
            SetWindowPos(
                el,
                HWND_TOPMOST,
                width - 190 - 170,
                64,
                340,
                24 + 64 * count.min(NOTE_ROWS) as i32,
                SWP_NOACTIVATE,
            );
        }
    }
}

pub(crate) fn mouse_xy(lparam: isize) -> [i32; 2] {
    [
        (lparam & 0xFFFF) as u16 as i16 as i32,
        ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32,
    ]
}

pub(crate) unsafe extern "system" fn selector_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_LBUTTONDOWN {
        if let Ok(mut st) = SHELL.select_start.lock() {
            *st = Some(mouse_xy(lparam));
        }
        SetCapture(hwnd);
        return 0;
    }
    if msg == WM_MOUSEMOVE {
        if let Ok(st) = SHELL.select_start.lock() {
            if let Some(a) = *st {
                let b = mouse_xy(lparam);
                let screen = [GetSystemMetrics(0), GetSystemMetrics(1)];
                if let Ok(mut r) = SHELL.select_rect.lock() {
                    *r = bilva::screenshots::drag_rect(a, b, screen);
                }
            }
        }
        return 0;
    }
    if msg == WM_LBUTTONUP {
        if let Ok(mut st) = SHELL.select_start.lock() {
            if let Some(a) = *st {
                let b = mouse_xy(lparam);
                let screen = [GetSystemMetrics(0), GetSystemMetrics(1)];
                if let Ok(mut r) = SHELL.select_rect.lock() {
                    *r = bilva::screenshots::drag_rect(a, b, screen);
                }
                SHELL.select_done.store(true, Ordering::SeqCst);
            }
            *st = None;
        }
        ReleaseCapture();
        ShowWindowAsync(hwnd, SW_HIDE);
        return 0;
    }
    if msg == WM_CAPTURECHANGED {
        if let Ok(mut st) = SHELL.select_start.lock() {
            *st = None;
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Register the menu bar as an app bar across the top of the screen: the
/// work area shrinks by the bar height, like a real shell bar.
pub(crate) fn register_appbar(hwnd: Hwnd, width: i32, bar_bottom: i32) -> bool {
    unsafe {
        let mut abd = AppBarData {
            cb_size: std::mem::size_of::<AppBarData>() as u32,
            hwnd: hwnd as isize,
            callback_message: 0,
            edge: ABE_TOP,
            ..Default::default()
        };
        if SHAppBarMessage(ABM_NEW, &mut abd) == 0 {
            return false;
        }
        abd.left = 0;
        abd.top = 0;
        abd.right = width;
        abd.bottom = bar_bottom;
        SHAppBarMessage(ABM_QUERYPOS, &mut abd);
        // the system may adjust the top edge; keep our height
        abd.bottom = abd.top + bar_bottom;
        SHAppBarMessage(ABM_SETPOS, &mut abd);
        true
    }
}

/// Undo the app bar registration.
pub(crate) fn remove_appbar(hwnd: Hwnd) {
    unsafe {
        let mut abd = AppBarData {
            cb_size: std::mem::size_of::<AppBarData>() as u32,
            hwnd: hwnd as isize,
            ..Default::default()
        };
        SHAppBarMessage(ABM_REMOVE, &mut abd);
    }
}

// Session notifications (wtsapi32) and power-setting notifications (user32
// + the AC/DC source GUID): pushed, not polled.

/// Launch a program for a dock item.
pub(crate) fn launch(exe: &str) -> bool {
    unsafe {
        let verb = wide("open");
        let file = wide(exe);
        let r = ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), null(), null(), 1);
        r > 32
    }
}

pub(crate) unsafe extern "system" fn wndproc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    if msg == WM_APP_STATE {
        SHELL.state_dirty.store(true, Ordering::SeqCst);
        return 0;
    }
    if msg == WM_WTSSESSION_CHANGE {
        // the session locked or unlocked: the lock screen surface follows it
        if wparam == WTS_SESSION_LOCK {
            SHELL.lock_open.store(true, Ordering::SeqCst);
            println!("[shell] session locked");
        } else if wparam == WTS_SESSION_UNLOCK {
            SHELL.lock_open.store(false, Ordering::SeqCst);
            println!("[shell] session unlocked");
        }
        return 0;
    }
    if msg == WM_DISPLAYCHANGE {
        // a monitor changed: the overlay keeps its size until the next start
        let (w, h) = unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) };
        println!("[shell] display changed ({w}x{h}) — the overlay keeps its size until restart");
        return 0;
    }
    if msg != 0 && msg == SHELL.taskbar_created.load(Ordering::SeqCst) {
        // Explorer restarted: the app bar registration is gone with it
        let w = unsafe { GetSystemMetrics(0) };
        let ok = register_appbar(hwnd, w, 56);
        println!(
            "[shell] Explorer restarted — app bar {}",
            if ok { "re-registered" } else { "refused" }
        );
        return 0;
    }
    if msg == WM_POWERBROADCAST && wparam == PBT_POWERSETTINGCHANGE {
        // AC / battery changed: the battery pill is read fresh next frame
        SHELL.power_changed.store(true, Ordering::SeqCst);
        println!("[shell] power source changed");
        return 0;
    }
    if msg == WM_CLOSE {
        DestroyWindow(hwnd);
        return 0;
    }
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if msg == WM_HOTKEY {
        match wparam as i32 {
            // left/right split the screen into halves; up/down into rows
            HOTKEY_TILE_LEFT => snap_foreground(2, 1, 0),
            HOTKEY_TILE_RIGHT => snap_foreground(2, 1, 1),
            HOTKEY_TILE_UP => snap_foreground(1, 2, 0),
            HOTKEY_TILE_DOWN => snap_foreground(1, 2, 1),
            _ => {}
        }
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_QUIT as usize {
        println!("[shell] escape hatch: quitting");
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_FLYOUT as usize {
        let open = !SHELL.flyout_open.load(Ordering::SeqCst);
        SHELL.flyout_open.store(open, Ordering::SeqCst);
        println!(
            "[shell] volume flyout {} (volume {}, brightness {})",
            if open { "open" } else { "closed" },
            master_volume()
                .map(|v| format!("{v}%"))
                .unwrap_or_else(|| "n/a".into()),
            monitor_brightness()
                .map(|b| format!("{b}%"))
                .unwrap_or_else(|| "n/a".into()),
        );
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SWITCH as usize {
        let open = !SHELL.switch_open.load(Ordering::SeqCst);
        SHELL.switch_open.store(open, Ordering::SeqCst);
        SHELL.switch_sel.store(0, Ordering::SeqCst); // the keyboard starts at the top
        println!(
            "[shell] app switcher {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_TRAY as usize {
        let open = !SHELL.tray_open.load(Ordering::SeqCst);
        SHELL.tray_open.store(open, Ordering::SeqCst);
        println!("[shell] tray card {}", if open { "open" } else { "closed" });
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_LOUPE as usize {
        let open = !SHELL.loupe_open.load(Ordering::SeqCst);
        SHELL.loupe_open.store(open, Ordering::SeqCst);
        println!("[shell] magnifier {}", if open { "on" } else { "off" });
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_LOCK as usize {
        let open = !SHELL.lock_open.load(Ordering::SeqCst);
        SHELL.lock_open.store(open, Ordering::SeqCst);
        println!(
            "[shell] lock screen {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SETTINGS as usize {
        let open = !SHELL.settings_open.load(Ordering::SeqCst);
        SHELL.settings_open.store(open, Ordering::SeqCst);
        SHELL.settings_sel.store(0, Ordering::SeqCst); // the keyboard starts at the top
        println!("[shell] settings {}", if open { "open" } else { "closed" });
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_START as usize {
        let open = !SHELL.start_open.load(Ordering::SeqCst);
        SHELL.start_open.store(open, Ordering::SeqCst);
        SHELL.start_hover.store(usize::MAX, Ordering::SeqCst); // no stale hover on reopen
        SHELL.start_sel.store(0, Ordering::SeqCst); // the keyboard starts at the top
        println!(
            "[shell] start menu {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_FILES as usize {
        let open = !SHELL.files_open.load(Ordering::SeqCst);
        SHELL.files_open.store(open, Ordering::SeqCst);
        println!(
            "[shell] file panel {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_OVERVIEW as usize {
        let open = !SHELL.overview_open.load(Ordering::SeqCst);
        SHELL.overview_open.store(open, Ordering::SeqCst);
        println!("[shell] overview {}", if open { "open" } else { "closed" });
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SORT as usize {
        let next = (SHELL.file_sort.load(Ordering::SeqCst) + 1) % 3;
        SHELL.file_sort.store(next, Ordering::SeqCst);
        let name = match next {
            0 => "name",
            1 => "size",
            _ => "kind",
        };
        println!("[shell] file panel sort: {name}");
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_TAB_NEW as usize {
        if let Ok(mut tabs) = SHELL.file_tabs.lock() {
            let here = SHELL.file_dir.lock().map(|d| d.clone()).unwrap_or_default();
            tabs.push(here);
            SHELL.file_tab.store(tabs.len() - 1, Ordering::SeqCst);
            println!("[shell] file panel tab {} of {}", tabs.len(), tabs.len());
        }
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_TAB_NEXT as usize {
        if let Ok(tabs) = SHELL.file_tabs.lock() {
            if !tabs.is_empty() {
                let next = (SHELL.file_tab.load(Ordering::SeqCst) + 1) % tabs.len();
                SHELL.file_tab.store(next, Ordering::SeqCst);
                if let Ok(mut d) = SHELL.file_dir.lock() {
                    *d = tabs[next].clone();
                    println!(
                        "[shell] file panel tab {}/{}: {}",
                        next + 1,
                        tabs.len(),
                        d.display()
                    );
                }
            }
        }
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SHOT_AREA as usize {
        let sel = SHELL.selector_hwnd.load(Ordering::SeqCst) as Hwnd;
        if !sel.is_null() {
            if let Ok(mut r) = SHELL.select_rect.lock() {
                *r = None;
            }
            SHELL.select_done.store(false, Ordering::SeqCst);
            ShowWindow(sel, SW_SHOWNOACTIVATE);
            SetForegroundWindow(sel);
            println!("[shell] area screenshot: drag a rectangle");
        }
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_DIR_UP as usize {
        // the panel has its own directory: the process cwd is left alone
        if let Ok(mut d) = SHELL.file_dir.lock() {
            if let Some(parent) = d.parent().map(|p| p.to_path_buf()) {
                *d = parent;
                println!("[shell] file panel: {}", d.display());
            }
        }
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SHOT_WINDOW as usize {
        SHELL.window_shot_requested.store(true, Ordering::SeqCst);
        println!("[shell] window screenshot requested");
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SHOT as usize {
        SHELL.screenshot_requested.store(true, Ordering::SeqCst);
        println!("[shell] screenshot requested");
        return 0;
    }
    if msg == WM_HOTKEY && wparam == HOTKEY_SEARCH as usize {
        let open = !SHELL.search_open.load(Ordering::SeqCst);
        SHELL.search_open.store(open, Ordering::SeqCst);
        let input = SHELL.search_hwnd.load(Ordering::SeqCst) as Hwnd;
        if !input.is_null() {
            if open {
                if let Ok(mut q) = SHELL.search_query.lock() {
                    q.clear();
                }
                ShowWindow(input, SW_SHOWNOACTIVATE);
                SetForegroundWindow(input);
            } else {
                ShowWindow(input, SW_HIDE);
            }
        }
        println!(
            "[shell] quick search {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Open the shared wallpaper frame; returns the view or null when the host is
/// not running.
pub(crate) fn open_wallpaper() -> *mut u8 {
    let existing = SHELL.wallpaper_view.load(Ordering::SeqCst);
    if existing != 0 {
        return existing as *mut u8;
    }
    unsafe {
        let name = wide(WALLPAPER_MAP);
        let map = OpenFileMappingW(0x0004, 0, name.as_ptr()); // FILE_MAP_READ
        if map == 0 {
            return null_mut();
        }
        let view = MapViewOfFile(map, 0x0004, 0, 0, 0);
        if view.is_null() {
            return null_mut();
        }
        SHELL.wallpaper_view.store(view as isize, Ordering::SeqCst);
        view as *mut u8
    }
}

/// Read the shared frame if the host has drawn a new one: (rgba, w, h).
pub(crate) fn read_wallpaper() -> Option<(Vec<u8>, u32, u32)> {
    let view = open_wallpaper();
    if view.is_null() {
        return None;
    }
    unsafe {
        let hdr = view as *const u32;
        let (w, h) = (*hdr, *hdr.add(1));
        if w == 0 || h == 0 || w > 8192 || h > 8192 {
            return None;
        }
        // sequence counter: odd means the host is mid-write — skip that frame
        let seq = *hdr.add(2);
        if seq % 2 == 1 || seq == SHELL.wallpaper_counter.load(Ordering::SeqCst) {
            return None;
        }
        let src = view.add(16);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        std::ptr::copy_nonoverlapping(src, rgba.as_mut_ptr(), rgba.len());
        std::sync::atomic::fence(Ordering::SeqCst);
        if *hdr.add(2) != seq {
            return None; // torn: the host wrote while we copied
        }
        SHELL.wallpaper_counter.store(seq, Ordering::SeqCst);
        Some((rgba, w, h))
    }
}

/// The application name of a window: its process's file name without `.exe`.
pub(crate) fn app_name_of(hwnd: Hwnd) -> String {
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return String::new();
        }
        let proc_ = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if proc_.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc_, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(proc_);
        if ok == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        let file = full.rsplit('\\').next().unwrap_or("");
        file.trim_end_matches(".exe").to_string()
    }
}

/// Rebuild the state from the desktop: every visible titled window, and the
/// foreground one.
pub(crate) fn refresh_state() {
    unsafe {
        let mut list: Vec<Hwnd> = Vec::new();
        EnumWindows(collect_window, &mut list as *mut Vec<Hwnd> as isize);
        let mut windows = Vec::new();
        for h in list {
            // the shell's own element windows ("Bilva Notify", the full-screen
            // "Bilva Select") have titles and can pass the size test: skip
            // every window of this process so they never reach the state
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            if pid == GetCurrentProcessId() {
                continue;
            }
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
            if n <= 0 {
                continue;
            }
            let mut r = Rect::default();
            if GetWindowRect(h, &mut r) == 0 {
                continue;
            }
            if r.right - r.left < 80 || r.bottom - r.top < 80 {
                continue;
            }
            windows.push(bilva::state::WindowInfo {
                hwnd: h as isize,
                title: String::from_utf16_lossy(&buf[..n as usize]),
                rect: [r.left, r.top, r.right, r.bottom],
                app: app_name_of(h),
            });
        }
        let fg = GetForegroundWindow();
        if let Ok(mut guard) = SHELL.state.lock() {
            let st = guard.get_or_insert_with(bilva::state::ShellState::new);
            st.set_windows(windows);
            st.focus(fg as isize);
        }
    }
}

/// The window events that change the state.
pub(crate) unsafe extern "system" fn state_hook(
    _hook: isize,
    _event: u32,
    _hwnd: Hwnd,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    SHELL.state_dirty.store(true, Ordering::SeqCst);
    let shell = SHELL.shell_hwnd.load(Ordering::SeqCst) as Hwnd;
    if !shell.is_null() {
        PostMessageW(shell, WM_APP_STATE, 0, 0);
    }
}

pub(crate) unsafe extern "system" fn search_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_CHAR {
        if let Ok(mut q) = SHELL.search_query.lock() {
            if wparam == 8 {
                q.pop();
            } else if (32..127).contains(&wparam) && q.len() < 40 {
                q.push(wparam as u8 as char);
            }
            SHELL.search_sel.store(0, Ordering::SeqCst); // a new query starts at the top
            println!("[shell] search: \"{}\"", *q);
        }
        return 0;
    }
    if msg == WM_KEYDOWN {
        if wparam == VK_DOWN_KEY || wparam == VK_UP_KEY {
            // the arrow keys move the selection down and up the results
            let query = SHELL.search_query.lock().map(|q| q.clone()).unwrap_or_default();
            let n = ranked_apps(&query).len();
            if n > 0 {
                let sel = SHELL.search_sel.load(Ordering::SeqCst);
                let sel = if wparam == VK_DOWN_KEY {
                    (sel + 1).min(n - 1)
                } else {
                    sel.saturating_sub(1)
                };
                SHELL.search_sel.store(sel, Ordering::SeqCst);
                println!("[shell] search: selection {}/{}", sel + 1, n);
            }
            return 0;
        }
        if wparam == VK_ESCAPE {
            SHELL.search_open.store(false, Ordering::SeqCst);
            ShowWindowAsync(hwnd, SW_HIDE);
            return 0;
        }
        if wparam == VK_RETURN {
            // a natural-language command first ("volume 40", "timer 10 minutes")
            let query = SHELL.search_query.lock().map(|q| q.clone()).unwrap_or_default();
            if let Some(cmd) = bilva::commands::parse(&query) {
                println!("[shell] command: {cmd:?}");
                return 0;
            }
            // launch the best match for what was typed
            let names: Vec<&str> = APPS.iter().map(|(n, _)| *n).collect();
            let ranked = bilva::search::rank(&query, &names);
            let app_score = ranked
                .first()
                .and_then(|n| bilva::search::score(&query, n))
                .unwrap_or(0);
            let sel = SHELL.search_sel
                .load(Ordering::SeqCst)
                .min(ranked.len().saturating_sub(1));
            let chosen = ranked.get(sel).copied().or(ranked.first().copied());
            if let Some(name) = chosen {
                if app_score >= 60 || sel > 0 {
                    if let Some((_, exe)) = APPS.iter().find(|(n, _)| *n == name) {
                        let ok = launch(exe);
                        println!(
                            "[shell] search \"{query}\" -> {name} ({exe}) {}",
                            if ok { "launched" } else { "failed" }
                        );
                    }
                    return 0;
                }
            }
            // no app matches well: Everything first (instant), then the walk
            if let Some(hits) = everything_search(&query, 5) {
                println!(
                    "[shell] search \"{query}\" -> Everything: {} hit(s)",
                    hits.len()
                );
                for hit in hits.iter().take(5) {
                    println!("[shell]   {hit}");
                }
                return 0;
            }
            if let Ok(home) = std::env::var("USERPROFILE") {
                let hits = bilva::filesearch::search(std::path::Path::new(&home), &query, 5);
                println!(
                    "[shell] file search \"{query}\" in {home}: {} hit(s)",
                    hits.len()
                );
                for h in hits.iter().take(5) {
                    println!("[shell]   {} ({})", h.path, h.score);
                }
                if let Some(first) = hits.first() {
                    let ok = launch(&first.path);
                    println!(
                        "[shell] search \"{query}\" -> {} {}",
                        first.path,
                        if ok { "opened" } else { "failed" }
                    );
                }
            }
            return 0;
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(crate) unsafe extern "system" fn switch_row_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if row_hover(hwnd, msg, &SHELL.switch_hwnds, &SHELL.switch_hover) {
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        if let Ok(list) = SHELL.switch_hwnds.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SHELL.switch_click.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Track the pointer over a row: set `hover` to the row index, ask for a
/// leave message, and clear it on leave.
pub(crate) fn row_hover(
    hwnd: Hwnd,
    msg: u32,
    list: &std::sync::Mutex<Vec<isize>>,
    hover: &std::sync::atomic::AtomicUsize,
) -> bool {
    if msg == WM_MOUSEMOVE {
        if let Ok(l) = list.lock() {
            if let Some(i) = l.iter().position(|&h| h == hwnd as isize) {
                hover.store(i, Ordering::SeqCst);
            }
        }
        let mut tme = TrackMouseEvent {
            cb_size: std::mem::size_of::<TrackMouseEvent>() as u32,
            flags: TME_LEAVE,
            hwnd_track: hwnd as isize,
            hover_time: 0,
        };
        unsafe { TrackMouseEvent(&mut tme) };
        return true;
    }
    if msg == WM_MOUSELEAVE {
        if let Ok(l) = list.lock() {
            if let Some(i) = l.iter().position(|&h| h == hwnd as isize) {
                if hover.load(Ordering::SeqCst) == i {
                    hover.store(usize::MAX, Ordering::SeqCst);
                }
            }
        }
        return true;
    }
    false
}

pub(crate) unsafe extern "system" fn settings_row_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if row_hover(hwnd, msg, &SHELL.settings_hwnds, &SHELL.settings_hover) {
        return 0;
    }
    if msg == WM_RBUTTONDOWN {
        if let Ok(list) = SHELL.settings_hwnds.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SHELL.settings_rclick.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        if let Ok(list) = SHELL.settings_hwnds.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SHELL.settings_click.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Write the glass numbers back into `bilva.toml` (the rest of the file is
/// kept as it was; a missing file is written from the defaults).
pub(crate) fn save_config(glass: &bilva::config::GlassParams) {
    let path = std::path::Path::new("bilva.toml");
    // the file is edited in place: only the [glass] values change, so the
    // comments, unknown keys and other sections the user wrote stay
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|_| bilva::config::to_toml(&bilva::config::Config::default()));
    match std::fs::write(path, bilva::config::set_glass(&text, glass)) {
        Ok(()) => println!("[shell] settings: bilva.toml written"),
        Err(e) => println!("[shell] settings: bilva.toml not written: {e}"),
    }
}

/// One row's step: (new value) for the field at `row`.
pub(crate) fn settings_step(glass: &mut bilva::config::GlassParams, row: usize) -> String {
    match row {
        0 => {
            glass.refraction_strength = (glass.refraction_strength + 0.25).min(8.0);
            format!("refraction_strength = {:.2}", glass.refraction_strength)
        }
        1 => {
            glass.edge_thickness = (glass.edge_thickness + 1.0).min(60.0);
            format!("edge_thickness = {:.1}", glass.edge_thickness)
        }
        2 => {
            glass.chromatic_aberration = (glass.chromatic_aberration + 0.01).min(0.2);
            format!("chromatic_aberration = {:.2}", glass.chromatic_aberration)
        }
        3 => {
            glass.frosted_opacity = (glass.frosted_opacity + 0.05).min(1.0);
            format!("frosted_opacity = {:.2}", glass.frosted_opacity)
        }
        4 => {
            glass.grain_opacity = (glass.grain_opacity + 0.05).min(1.0);
            format!("grain_opacity = {:.2}", glass.grain_opacity)
        }
        5 => {
            glass.corner_radius = (glass.corner_radius + 4.0).min(200.0);
            format!("corner_radius = {:.1}", glass.corner_radius)
        }
        6 => {
            glass.shadow_opacity = (glass.shadow_opacity + 0.05).min(1.0);
            format!("shadow_opacity = {:.2}", glass.shadow_opacity)
        }
        _ => {
            glass.shadow_softness = (glass.shadow_softness + 2.0).min(200.0);
            format!("shadow_softness = {:.1}", glass.shadow_softness)
        }
    }
}

/// Put one setting back to its default (a right-click on the row).
pub(crate) fn settings_reset(glass: &mut bilva::config::GlassParams, row: usize) -> String {
    let d = bilva::config::GlassParams::default();
    match row {
        0 => glass.refraction_strength = d.refraction_strength,
        1 => glass.edge_thickness = d.edge_thickness,
        2 => glass.chromatic_aberration = d.chromatic_aberration,
        3 => glass.frosted_opacity = d.frosted_opacity,
        4 => glass.grain_opacity = d.grain_opacity,
        5 => glass.corner_radius = d.corner_radius,
        6 => glass.shadow_opacity = d.shadow_opacity,
        _ => glass.shadow_softness = d.shadow_softness,
    }
    format!("{} = default", SETTINGS_ROWS[row.min(SETTINGS_ROWS.len() - 1)])
}

pub(crate) unsafe extern "system" fn start_row_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_MOUSEMOVE {
        if let Ok(list) = SHELL.start_hwnds.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SHELL.start_hover.store(i, Ordering::SeqCst);
            }
        }
        // ask for a WM_MOUSELEAVE so the highlight goes when the pointer does
        let mut tme = TrackMouseEvent {
            cb_size: std::mem::size_of::<TrackMouseEvent>() as u32,
            flags: TME_LEAVE,
            hwnd_track: hwnd as isize,
            hover_time: 0,
        };
        TrackMouseEvent(&mut tme);
        return 0;
    }
    if msg == WM_MOUSELEAVE {
        if let Ok(list) = SHELL.start_hwnds.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                if SHELL.start_hover.load(Ordering::SeqCst) == i {
                    SHELL.start_hover.store(usize::MAX, Ordering::SeqCst);
                }
            }
        }
        return 0;
    }
    if msg == WM_RBUTTONDOWN {
        if let Ok(list) = SHELL.start_hwnds.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SHELL.start_rclick.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        if let Ok(list) = SHELL.start_hwnds.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SHELL.start_click.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(crate) unsafe extern "system" fn dock_menu_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if row_hover(hwnd, msg, &SHELL.dock_menu_hwnds, &SHELL.dock_menu_hover) {
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        if let Ok(list) = SHELL.dock_menu_hwnds.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SHELL.dock_menu_click.store(i, Ordering::SeqCst);
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(crate) unsafe extern "system" fn dock_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_LBUTTONDOWN {
        if let Ok(list) = SHELL.dock_hwnds.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SHELL.dock_pressed.store(i, Ordering::SeqCst);
                SHELL.dock_drag.store(i, Ordering::SeqCst);
                SHELL.dock_drag_start.store(i, Ordering::SeqCst);
                SetCapture(hwnd);
            }
        }
        return 0;
    }
    if msg == WM_MOUSEMOVE {
        let from = SHELL.dock_drag.load(Ordering::SeqCst);
        if from != usize::MAX {
            // the pointer's x decides which slot the dragged icon is over
            let mut pt = Point { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            let screen_w = GetSystemMetrics(0) as f32;
            if let Ok(mut order) = SHELL.dock_order.lock() {
                let n = order.len();
                if n > 1 {
                    // the resting layout: 64 px icons with an 8 px gap
                    let total = n as f32 * 64.0 + (n - 1) as f32 * 8.0;
                    let left = screen_w / 2.0 - total / 2.0;
                    let to = (((pt.x as f32 - left) / 72.0).floor() as i32).clamp(0, n as i32 - 1)
                        as usize;
                    if to != from {
                        let moved = order.remove(from);
                        order.insert(to, moved);
                        SHELL.dock_drag.store(to, Ordering::SeqCst);
                        println!("[shell] dock: moved to slot {to}");
                    }
                }
            }
        }
        return 0;
    }
    if msg == WM_LBUTTONUP {
        let start = SHELL.dock_drag_start.swap(usize::MAX, Ordering::SeqCst);
        let now = SHELL.dock_drag.swap(usize::MAX, Ordering::SeqCst);
        SHELL.dock_pressed.store(usize::MAX, Ordering::SeqCst);
        ReleaseCapture();
        if start != usize::MAX && now == start {
            // no drag: a click launches the app
            SHELL.dock_click.store(start, Ordering::SeqCst);
        }
        return 0;
    }
    if msg == WM_RBUTTONDOWN {
        if let Ok(list) = SHELL.dock_hwnds.lock() {
            if let Some(i) = list.iter().position(|&h| h == hwnd as isize) {
                SHELL.dock_menu.store(i, Ordering::SeqCst);
                if let Ok(mut until) = SHELL.dock_menu_until.lock() {
                    *until = Some(std::time::Instant::now() + Duration::from_secs(5));
                }
                let app = SHELL.dock_order
                    .lock()
                    .ok()
                    .and_then(|o| o.get(i).copied())
                    .and_then(|k| APPS.get(k).map(|(n, _)| *n))
                    .unwrap_or("?");
                println!("[shell] dock menu for {app}");
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(crate) unsafe extern "system" fn notify_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
    if msg == WM_RBUTTONDOWN {
        SHELL.notify_dismiss_all.store(true, Ordering::SeqCst);
        return 0;
    }
    if msg == WM_LBUTTONDOWN {
        SHELL.notify_pull_start.store(y, Ordering::SeqCst);
        SHELL.notify_pull.store(0, Ordering::SeqCst);
        SetCapture(hwnd); // the drag keeps coming when the pointer leaves the bubble
        return 0;
    }
    if msg == WM_MOUSEMOVE && (wparam & 0x0001) != 0 {
        // MK_LBUTTON: the pull distance is how far down the pointer went
        let start = SHELL.notify_pull_start.load(Ordering::SeqCst);
        SHELL.notify_pull.store((y - start).clamp(0, 220), Ordering::SeqCst);
        return 0;
    }
    if msg == WM_LBUTTONUP {
        ReleaseCapture();
        let pull = SHELL.notify_pull.load(Ordering::SeqCst);
        SHELL.notify_pull.store(0, Ordering::SeqCst);
        if pull > 40 {
            SHELL.notify_clicked.store(true, Ordering::SeqCst);
            println!("[shell] notification pulled open ({pull} px)");
        } else {
            SHELL.notify_clicked.store(true, Ordering::SeqCst);
            println!("[shell] notification clicked");
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// The click target of an interactive glass element: it is not click-through,
/// so the click lands here instead of on the desktop (PROBLEMS.md §3).
pub(crate) unsafe extern "system" fn element_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_LBUTTONDOWN {
        let open = !SHELL.search_open.load(Ordering::SeqCst);
        SHELL.search_open.store(open, Ordering::SeqCst);
        let input = SHELL.search_hwnd.load(Ordering::SeqCst) as Hwnd;
        if !input.is_null() {
            if open {
                if let Ok(mut q) = SHELL.search_query.lock() {
                    q.clear();
                }
                ShowWindow(input, SW_SHOWNOACTIVATE);
                SetForegroundWindow(input);
            } else {
                ShowWindow(input, SW_HIDE);
            }
        }
        println!(
            "[shell] pill clicked — quick search {}",
            if open { "open" } else { "closed" }
        );
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// One `GlassElement` window over a rectangle — the click target of a button.
/// The glass itself is drawn by the click-through overlay; this window only
/// takes the input.
pub(crate) fn create_element(x: i32, y: i32, w: i32, h: i32) -> Hwnd {
    create_element_with("BilvaElement", "Bilva Element", element_wndproc, x, y, w, h)
}

pub(crate) fn create_element_with(
    class_name: &str,
    title_text: &str,
    proc_: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Hwnd {
    let ex = ex_style(WindowRole::GlassElement) | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    let class = wide(class_name);
    let title = wide(title_text);
    unsafe {
        let wc = WndClassW {
            style: 0,
            wnd_proc: proc_,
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
        let hwnd = CreateWindowExW(
            ex,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | 0x1000_0000, // WS_POPUP | WS_VISIBLE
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
            eprintln!("[shell] element window failed");
        } else {
            SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
            // the glass never sees itself in the capture
            SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
        hwnd
    }
}

/// `--prefer-integrated`: ask Windows for the built-in graphics chip for this
/// exe (`HKCU\Software\Microsoft\DirectX\UserGpuPreferences`,
/// `GpuPreference=1;`), the same switch BubuOS flips. Takes effect next start.
pub(crate) fn prefer_integrated() {
    unsafe {
        let mut path = [0u16; 512];
        let n = GetModuleFileNameW(null_mut(), path.as_mut_ptr(), path.len() as u32) as usize;
        if n == 0 {
            println!("[shell] could not find my own path");
            return;
        }
        let exe = String::from_utf16_lossy(&path[..n.min(path.len())]);
        let subkey = wide("Software\\Microsoft\\DirectX\\UserGpuPreferences");
        let mut key: isize = 0;
        let r = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            null(),
            0,
            0x0001 | 0x0002, // KEY_QUERY_VALUE | KEY_SET_VALUE
            null_mut(),
            &mut key,
            null_mut(),
        );
        if r != 0 {
            println!("[shell] could not open the GPU preference key ({r})");
            return;
        }
        let value = wide("GpuPreference=1;");
        let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2);
        let name = wide(&exe);
        let r2 = RegSetValueExW(key, name.as_ptr(), 0, 1, bytes.as_ptr(), bytes.len() as u32);
        RegCloseKey(key);
        if r2 == 0 {
            println!("[shell] GpuPreference=1 set for {exe} — restart to use the integrated GPU");
        } else {
            println!("[shell] could not set the GPU preference ({r2})");
        }
    }
}
