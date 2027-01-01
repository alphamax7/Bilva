//! The shell's state store — what is on the desktop right now, fed by the
//! window events (the "nothing is event-driven" gap in the review).
//!
//! Pure data: the shell fills it from `EnumWindows` and `SetWinEventHook`
//! callbacks; every surface (menu bar, overview, dock, search) reads from it
//! instead of asking Windows again.

/// One top-level window the shell knows about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    /// The HWND as an integer.
    pub hwnd: isize,
    pub title: String,
    /// Screen rectangle: left, top, right, bottom.
    pub rect: [i32; 4],
    /// The application name (the process's file name without `.exe`).
    pub app: String,
}

impl WindowInfo {
    pub fn width(&self) -> i32 {
        self.rect[2] - self.rect[0]
    }
    pub fn height(&self) -> i32 {
        self.rect[3] - self.rect[1]
    }
}

/// The shell's view of the desktop.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShellState {
    /// Every visible, titled top-level window, in z-order (top first).
    pub windows: Vec<WindowInfo>,
    /// The window that has the focus, if any.
    pub focused: Option<isize>,
}

impl ShellState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the window list (from `EnumWindows`), keeping the focus if the
    /// window is still there.
    pub fn set_windows(&mut self, windows: Vec<WindowInfo>) {
        self.windows = windows;
        if let Some(f) = self.focused {
            if !self.windows.iter().any(|w| w.hwnd == f) {
                self.focused = None;
            }
        }
    }

    /// The foreground window changed.
    pub fn focus(&mut self, hwnd: isize) {
        self.focused = if hwnd == 0 { None } else { Some(hwnd) };
    }

    pub fn focused_window(&self) -> Option<&WindowInfo> {
        self.focused
            .and_then(|f| self.windows.iter().find(|w| w.hwnd == f))
    }

    /// The focused window's title, or empty.
    pub fn focused_title(&self) -> &str {
        self.focused_window()
            .map(|w| w.title.as_str())
            .unwrap_or("")
    }

    /// The applications that have a window, once each, in z-order.
    pub fn running_apps(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for w in &self.windows {
            if !w.app.is_empty() && !out.contains(&w.app) {
                out.push(w.app.clone());
            }
        }
        out
    }

    /// Is this application running?
    pub fn is_running(&self, app: &str) -> bool {
        self.windows.iter().any(|w| w.app == app)
    }

    /// The windows of one application, in z-order.
    pub fn windows_of(&self, app: &str) -> Vec<&WindowInfo> {
        self.windows.iter().filter(|w| w.app == app).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(hwnd: isize, title: &str, app: &str) -> WindowInfo {
        WindowInfo {
            hwnd,
            title: title.into(),
            rect: [0, 0, 800, 600],
            app: app.into(),
        }
    }

    #[test]
    fn the_focused_window_is_the_one_with_the_focus() {
        let mut s = ShellState::new();
        s.set_windows(vec![w(1, "A", "a"), w(2, "B", "b")]);
        s.focus(2);
        assert_eq!(s.focused_title(), "B");
        s.focus(0);
        assert_eq!(s.focused_title(), "");
    }

    #[test]
    fn a_destroyed_focus_is_dropped() {
        let mut s = ShellState::new();
        s.set_windows(vec![w(1, "A", "a"), w(2, "B", "b")]);
        s.focus(2);
        s.set_windows(vec![w(1, "A", "a")]);
        assert_eq!(s.focused, None);
        assert_eq!(s.focused_title(), "");
    }

    #[test]
    fn running_apps_are_listed_once_in_z_order() {
        let mut s = ShellState::new();
        s.set_windows(vec![
            w(1, "A1", "notepad"),
            w(2, "B", "calc"),
            w(3, "A2", "notepad"),
        ]);
        assert_eq!(
            s.running_apps(),
            vec!["notepad".to_string(), "calc".to_string()]
        );
        assert!(s.is_running("calc"));
        assert!(!s.is_running("paint"));
        assert_eq!(s.windows_of("notepad").len(), 2);
    }

    #[test]
    fn a_window_without_an_app_is_skipped_in_the_app_list() {
        let mut s = ShellState::new();
        s.set_windows(vec![w(1, "A", ""), w(2, "B", "calc")]);
        assert_eq!(s.running_apps(), vec!["calc".to_string()]);
    }

    #[test]
    fn the_size_comes_from_the_rectangle() {
        let w = w(1, "A", "a");
        assert_eq!((w.width(), w.height()), (800, 600));
    }
}
