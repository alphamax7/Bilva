//! The shell's shared state: one `Shell` value behind a `static` instead of
//! ~70 loose statics. Each field was a `static` in `main.rs` with the same
//! type and initial value; the code reaches it as `SHELL.<field>`.

use super::*;

pub(crate) struct Shell {
    /// Ctrl+Alt+S asks for a screenshot of the last captured desktop.
    pub(crate) screenshot_requested: AtomicBool,
    /// Ctrl+Alt+W asks for a screenshot of just the foreground window.
    pub(crate) window_shot_requested: AtomicBool,
    /// The file panel's sort column.
    pub(crate) file_sort: std::sync::atomic::AtomicUsize,
    /// The file panel's tabs (directories) and which one is shown.
    pub(crate) file_tabs: std::sync::Mutex<Vec<std::path::PathBuf>>,
    pub(crate) file_tab: std::sync::atomic::AtomicUsize,
    pub(crate) osd_hook: AtomicIsize,
    /// The area-selection drag: where it started, the rectangle so far, and the
    /// rectangle to save when the button is released.
    pub(crate) select_start: std::sync::Mutex<Option<[i32; 2]>>,
    pub(crate) select_rect: std::sync::Mutex<Option<[i32; 4]>>,
    pub(crate) select_done: AtomicBool,
    pub(crate) selector_hwnd: AtomicIsize,
    pub(crate) overview_open: AtomicBool,
    pub(crate) flyout_open: AtomicBool,
    /// When the OSD-triggered flyout closes by itself.
    pub(crate) flyout_until: std::sync::Mutex<Option<std::time::Instant>>,
    pub(crate) start_open: AtomicBool,
    pub(crate) files_open: AtomicBool,
    /// Alt+Space toggles the quick search panel.
    pub(crate) search_open: AtomicBool,
    /// Set by the power broadcast: the loop turns it into a notification.
    pub(crate) power_changed: AtomicBool,
    /// The `TaskbarCreated` message id (`RegisterWindowMessageW`) — Explorer
    /// restarted, so the app bar registration has to be redone.
    pub(crate) taskbar_created: std::sync::atomic::AtomicU32,
    /// Set by the console handler on Ctrl+C: the loop leaves through its cleanup.
    pub(crate) ctrl_c: AtomicBool,
    /// The foreground window whose icon is in thumbnail layer 8 (0 = none yet).
    pub(crate) menu_icon_hwnd: AtomicIsize,
    /// The tray icon texts collected from the callback.
    pub(crate) tray_icons: std::sync::Mutex<Vec<String>>,
    /// The tray icons' HICONs, in the same order as `tray_icons`.
    pub(crate) tray_hicons: std::sync::Mutex<Vec<isize>>,
    /// The now-playing line the widget shows ("Title - Artist"), empty when
    /// nothing is playing.
    pub(crate) music_text: std::sync::Mutex<String>,
    /// How many Windows notifications the listener reported, and a flag for the
    /// loop to turn a change into a note.
    pub(crate) windows_notifs: std::sync::atomic::AtomicUsize,
    pub(crate) windows_notifs_changed: AtomicBool,
    /// The weather widget's line, refreshed every 10 minutes with a plain HTTP
    /// GET to wttr.in (`?format=j1`) over WinHTTP; empty until the first reply.
    pub(crate) weather_text: std::sync::Mutex<String>,
    /// A click on the notification card dismisses the newest note.
    pub(crate) notify_clicked: AtomicBool,
    pub(crate) wallpaper_view: AtomicIsize,
    pub(crate) wallpaper_counter: std::sync::atomic::AtomicU32,
    /// The directory the file panel shows (the process cwd is never changed).
    /// The shell's view of the desktop, fed by window events (bilva::state).
    pub(crate) state: std::sync::Mutex<Option<bilva::state::ShellState>>,
    /// A window event arrived: the state needs a refresh.
    pub(crate) state_dirty: AtomicBool,
    /// The overlay handle, for the event callback to post to.
    pub(crate) shell_hwnd: AtomicIsize,
    /// The window whose corner request was last refused (log once per window).
    pub(crate) round_refused: AtomicIsize,
    /// Set by the pause rule (full-screen app, lock screen).
    pub(crate) paused: AtomicBool,
    /// The windows were hidden by the pause rule.
    pub(crate) hidden_for_pause: AtomicBool,
    pub(crate) file_dir: std::sync::Mutex<std::path::PathBuf>,
    /// What has been typed in the quick search.
    pub(crate) search_query: std::sync::Mutex<String>,
    /// The search input window (it takes the keyboard focus while search is open).
    pub(crate) search_hwnd: AtomicIsize,
    /// The selected row of the search results (arrow keys move it, Enter opens it).
    pub(crate) search_sel: std::sync::atomic::AtomicUsize,
    /// The Wi-Fi status, cached: the WlanQueryInterface call takes ~200 ms, so it
    /// is cached for 5 s (the poll itself runs every 500 ms), never read per frame.
    pub(crate) wifi_cache: std::sync::Mutex<Option<(String, u32)>>,
    pub(crate) wifi_until: std::sync::Mutex<Option<std::time::Instant>>,
    /// The app switcher (Ctrl+Alt+Tab): a card listing the open windows from the
    /// state store; a click brings the window to the front.
    pub(crate) switch_open: AtomicBool,
    pub(crate) switch_click: std::sync::atomic::AtomicUsize,
    pub(crate) switch_hwnds: std::sync::Mutex<Vec<isize>>,
    /// The window handles shown in the switcher, in row order.
    pub(crate) switch_list: std::sync::Mutex<Vec<isize>>,
    /// The lock screen (Ctrl+Alt+L): a full-screen card with the clock.
    pub(crate) lock_open: AtomicBool,
    /// The magnifier (Ctrl+Alt+Z): a lens that follows the pointer (shape 5).
    pub(crate) loupe_open: AtomicBool,
    /// The tray card (Ctrl+Alt+N): the tray icon texts as rows.
    pub(crate) tray_open: AtomicBool,
    /// PC Settings: the surface that edits `bilva.toml` from inside the app.
    pub(crate) settings_open: AtomicBool,
    pub(crate) settings_click: std::sync::atomic::AtomicUsize,
    pub(crate) settings_hwnds: std::sync::Mutex<Vec<isize>>,
    /// The settings row under the pointer, or MAX.
    pub(crate) settings_hover: std::sync::atomic::AtomicUsize,
    /// The settings row right-clicked: put that number back to its default.
    pub(crate) settings_rclick: std::sync::atomic::AtomicUsize,
    /// The switcher row under the pointer, or MAX.
    pub(crate) switch_hover: std::sync::atomic::AtomicUsize,
    /// The start menu row element windows and the index clicked.
    pub(crate) start_hwnds: std::sync::Mutex<Vec<isize>>,
    pub(crate) start_click: std::sync::atomic::AtomicUsize,
    /// The start menu row the pointer is over (a hover highlight), or MAX.
    pub(crate) start_hover: std::sync::atomic::AtomicUsize,
    /// The start menu row the arrow keys have selected (a focused window is not
    /// needed: the loop polls `GetAsyncKeyState` while the menu is open).
    pub(crate) start_sel: std::sync::atomic::AtomicUsize,
    /// The start menu row right-clicked: hide that app from the dock.
    pub(crate) start_rclick: std::sync::atomic::AtomicUsize,
    /// The settings row the arrow keys have selected, and the switcher row.
    pub(crate) settings_sel: std::sync::atomic::AtomicUsize,
    pub(crate) switch_sel: std::sync::atomic::AtomicUsize,
    /// The dock's press/drag state and the display order of the apps.
    pub(crate) dock_pressed: std::sync::atomic::AtomicUsize,
    pub(crate) dock_drag: std::sync::atomic::AtomicUsize,
    pub(crate) dock_drag_start: std::sync::atomic::AtomicUsize,
    pub(crate) dock_order: std::sync::Mutex<Vec<usize>>,
    /// The dock's right-click menu: the slot it is open for, the row clicked and
    /// the two row windows.
    pub(crate) dock_menu: std::sync::atomic::AtomicUsize,
    pub(crate) dock_menu_click: std::sync::atomic::AtomicUsize,
    pub(crate) dock_menu_hwnds: std::sync::Mutex<Vec<isize>>,
    /// When the menu closes by itself (a few seconds without a click).
    pub(crate) dock_menu_until: std::sync::Mutex<Option<std::time::Instant>>,
    /// The dock menu row under the pointer, or MAX.
    pub(crate) dock_menu_hover: std::sync::atomic::AtomicUsize,
    /// The dock element windows, in dock order, and the index clicked.
    pub(crate) dock_hwnds: std::sync::Mutex<Vec<isize>>,
    pub(crate) dock_click: std::sync::atomic::AtomicUsize,
    /// The notification bubble's pull: the pointer drags it down and the panel
    /// melts out of it (BubuOS's PSPull). 0 = not pulling.
    pub(crate) notify_pull: AtomicI32,
    /// Right-click on the bubble: dismiss all of them.
    pub(crate) notify_dismiss_all: AtomicBool,
    pub(crate) notify_pull_start: AtomicI32,
    /// Did the overlay accept `WDA_EXCLUDEFROMCAPTURE`? If not, the refresh skips
    /// the glass rectangles instead (the old behaviour).
    pub(crate) overlay_excluded: AtomicBool,
}

impl Shell {
    const fn new() -> Self {
        Self {
            screenshot_requested: AtomicBool::new(false),
            window_shot_requested: AtomicBool::new(false),
            file_sort: std::sync::atomic::AtomicUsize::new(0),
            file_tabs: std::sync::Mutex::new(Vec::new()),
            file_tab: std::sync::atomic::AtomicUsize::new(0),
            osd_hook: AtomicIsize::new(0),
            select_start: std::sync::Mutex::new(None),
            select_rect: std::sync::Mutex::new(None),
            select_done: AtomicBool::new(false),
            selector_hwnd: AtomicIsize::new(0),
            overview_open: AtomicBool::new(false),
            flyout_open: AtomicBool::new(false),
            flyout_until: std::sync::Mutex::new(None),
            start_open: AtomicBool::new(false),
            files_open: AtomicBool::new(false),
            search_open: AtomicBool::new(false),
            power_changed: AtomicBool::new(false),
            taskbar_created: std::sync::atomic::AtomicU32::new(0),
            ctrl_c: AtomicBool::new(false),
            menu_icon_hwnd: AtomicIsize::new(0),
            tray_icons: std::sync::Mutex::new(Vec::new()),
            tray_hicons: std::sync::Mutex::new(Vec::new()),
            music_text: std::sync::Mutex::new(String::new()),
            windows_notifs: std::sync::atomic::AtomicUsize::new(usize::MAX),
            windows_notifs_changed: AtomicBool::new(false),
            weather_text: std::sync::Mutex::new(String::new()),
            notify_clicked: AtomicBool::new(false),
            wallpaper_view: AtomicIsize::new(0),
            wallpaper_counter: std::sync::atomic::AtomicU32::new(0),
            state: std::sync::Mutex::new(None::<bilva::state::ShellState>),
            state_dirty: AtomicBool::new(true),
            shell_hwnd: AtomicIsize::new(0),
            round_refused: AtomicIsize::new(0),
            paused: AtomicBool::new(false),
            hidden_for_pause: AtomicBool::new(false),
            file_dir: std::sync::Mutex::new(std::path::PathBuf::new()),
            search_query: std::sync::Mutex::new(String::new()),
            search_hwnd: AtomicIsize::new(0),
            search_sel: std::sync::atomic::AtomicUsize::new(0),
            wifi_cache: std::sync::Mutex::new(None),
            wifi_until: std::sync::Mutex::new(None),
            switch_open: AtomicBool::new(false),
            switch_click: std::sync::atomic::AtomicUsize::new(usize::MAX),
            switch_hwnds: std::sync::Mutex::new(Vec::new()),
            switch_list: std::sync::Mutex::new(Vec::new()),
            lock_open: AtomicBool::new(false),
            loupe_open: AtomicBool::new(false),
            tray_open: AtomicBool::new(false),
            settings_open: AtomicBool::new(false),
            settings_click: std::sync::atomic::AtomicUsize::new(usize::MAX),
            settings_hwnds: std::sync::Mutex::new(Vec::new()),
            settings_hover: std::sync::atomic::AtomicUsize::new(usize::MAX),
            settings_rclick: std::sync::atomic::AtomicUsize::new(usize::MAX),
            switch_hover: std::sync::atomic::AtomicUsize::new(usize::MAX),
            start_hwnds: std::sync::Mutex::new(Vec::new()),
            start_click: std::sync::atomic::AtomicUsize::new(usize::MAX),
            start_hover: std::sync::atomic::AtomicUsize::new(usize::MAX),
            start_sel: std::sync::atomic::AtomicUsize::new(0),
            start_rclick: std::sync::atomic::AtomicUsize::new(usize::MAX),
            settings_sel: std::sync::atomic::AtomicUsize::new(0),
            switch_sel: std::sync::atomic::AtomicUsize::new(0),
            dock_pressed: std::sync::atomic::AtomicUsize::new(usize::MAX),
            dock_drag: std::sync::atomic::AtomicUsize::new(usize::MAX),
            dock_drag_start: std::sync::atomic::AtomicUsize::new(usize::MAX),
            dock_order: std::sync::Mutex::new(Vec::new()),
            dock_menu: std::sync::atomic::AtomicUsize::new(usize::MAX),
            dock_menu_click: std::sync::atomic::AtomicUsize::new(usize::MAX),
            dock_menu_hwnds: std::sync::Mutex::new(Vec::new()),
            dock_menu_until: std::sync::Mutex::new(None),
            dock_menu_hover: std::sync::atomic::AtomicUsize::new(usize::MAX),
            dock_hwnds: std::sync::Mutex::new(Vec::new()),
            dock_click: std::sync::atomic::AtomicUsize::new(usize::MAX),
            notify_pull: AtomicI32::new(0),
            notify_dismiss_all: AtomicBool::new(false),
            notify_pull_start: AtomicI32::new(0),
            overlay_excluded: AtomicBool::new(false),
        }
    }
}

/// The one shell state value: `SHELL.<field>` reads what used to be a
/// `static` in `main.rs`.
pub(crate) static SHELL: Shell = Shell::new();
