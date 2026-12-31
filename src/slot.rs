//! Which desktop we are on, and where the wallpaper window goes.
//!
//! `PROBLEMS.md` §1: Windows 11 24H2 ("raised desktop") creates Progman with
//! `WS_EX_NOREDIRECTIONBITMAP`, makes `SHELLDLL_DefView` a layered child of
//! Progman, and puts the wallpaper `WorkerW` **inside** Progman instead of as
//! a top-level sibling. Everything else in the slotting recipe follows from
//! that one bit, so the decision is a pure function and is tested here.

/// `WS_EX_NOREDIRECTIONBITMAP` — set on Progman on the raised desktop.
pub const WS_EX_NOREDIRECTIONBITMAP: u32 = 0x0020_0000;

/// The alpha passed to `SetLayeredWindowAttributes` after parenting: 255, so
/// DXGI can present to the layered window without the GDI path.
pub const LAYERED_ALPHA: u8 = 255;

/// Classic (Windows 10 – Windows 11 23H2) or raised (Windows 11 24H2+).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopKind {
    /// WorkerW is a top-level sibling of the window that owns `SHELLDLL_DefView`.
    Classic,
    /// Progman has no redirection bitmap; DefView is layered and WorkerW is
    /// its child.
    Raised,
}

/// What the wallpaper window is parented to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallpaperHost {
    /// A top-level `WorkerW` sibling found after the DefView owner.
    WorkerW,
    /// Progman itself, z-ordered directly below `SHELLDLL_DefView`.
    Progman,
}

/// Read the raised-desktop bit out of Progman's extended style.
pub fn desktop_kind(progman_ex_style: u32) -> DesktopKind {
    if progman_ex_style & WS_EX_NOREDIRECTIONBITMAP != 0 {
        DesktopKind::Raised
    } else {
        DesktopKind::Classic
    }
}

/// Where the wallpaper window is parented for a given desktop.
pub fn wallpaper_host(kind: DesktopKind) -> WallpaperHost {
    match kind {
        DesktopKind::Classic => WallpaperHost::WorkerW,
        DesktopKind::Raised => WallpaperHost::Progman,
    }
}

/// What the slotting recipe does for a given desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotPlan {
    /// What the wallpaper window is parented to.
    pub host: WallpaperHost,
    /// Always true: the window sits directly below `SHELLDLL_DefView`.
    pub z_below_defview: bool,
    /// On the raised desktop the WorkerW child is pushed to `HWND_BOTTOM` so
    /// it stays under the wallpaper window.
    pub push_workerw_to_bottom: bool,
}

/// The plan from `PROBLEMS.md` §1, steps 7–10.
pub fn slot_plan(kind: DesktopKind) -> SlotPlan {
    match kind {
        DesktopKind::Classic => SlotPlan {
            host: WallpaperHost::WorkerW,
            z_below_defview: true,
            push_workerw_to_bottom: false,
        },
        DesktopKind::Raised => SlotPlan {
            host: WallpaperHost::Progman,
            z_below_defview: true,
            push_workerw_to_bottom: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_desktop_has_no_noredirectionbitmap() {
        assert_eq!(desktop_kind(0), DesktopKind::Classic);
        assert_eq!(wallpaper_host(DesktopKind::Classic), WallpaperHost::WorkerW);
    }

    #[test]
    fn raised_desktop_sets_noredirectionbitmap() {
        assert_eq!(
            desktop_kind(WS_EX_NOREDIRECTIONBITMAP),
            DesktopKind::Raised
        );
        assert_eq!(wallpaper_host(DesktopKind::Raised), WallpaperHost::Progman);
    }

    #[test]
    fn other_style_bits_do_not_change_the_decision() {
        // WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP
        let style = 0x0000_0080 | 0x0008_0000 | WS_EX_NOREDIRECTIONBITMAP;
        assert_eq!(desktop_kind(style), DesktopKind::Raised);
        assert_eq!(desktop_kind(0x0008_0080), DesktopKind::Classic);
    }

    #[test]
    fn layered_alpha_is_opaque() {
        assert_eq!(LAYERED_ALPHA, 255);
    }

    #[test]
    fn the_classic_plan_parents_to_the_workerw_and_slots_below_defview() {
        let plan = slot_plan(DesktopKind::Classic);
        assert_eq!(plan.host, WallpaperHost::WorkerW);
        assert!(plan.z_below_defview);
        assert!(!plan.push_workerw_to_bottom);
    }

    #[test]
    fn the_raised_plan_parents_to_progman_and_pushes_the_workerw_down() {
        let plan = slot_plan(DesktopKind::Raised);
        assert_eq!(plan.host, WallpaperHost::Progman);
        assert!(plan.z_below_defview);
        assert!(plan.push_workerw_to_bottom);
    }
}
