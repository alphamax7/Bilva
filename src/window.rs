//! Window logic that can be checked without Windows: the style bits each kind
//! of Bilva window carries, the order of the slotting recipe, and the lookup
//! of the wallpaper host in a described desktop tree.
//!
//! These are a model of the Win32 behaviour described in `PROBLEMS.md` §1 and
//! §3 — no Win32 call is made here.

use crate::slot::{desktop_kind, DesktopKind, WallpaperHost, WS_EX_NOREDIRECTIONBITMAP};

// Window styles.
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;

// Extended window styles.
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_LAYERED: u32 = 0x0008_0000;
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

/// What a Bilva window is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowRole {
    /// The wallpaper layer, parented under the desktop icons.
    Wallpaper,
    /// Decoration over everything: the glass slab, glow, shadow.
    GlassOverlay,
    /// A clickable piece of glass: a dock icon, a widget, a button.
    GlassElement,
}

/// The extended style a window of this role carries (`PROBLEMS.md` §3).
///
/// The overlay is click-through — `WS_EX_TRANSPARENT` **and** `WS_EX_LAYERED`,
/// because the transparent bit alone only passes clicks inside one thread.
/// The element must not carry `WS_EX_TRANSPARENT`, or it could never be
/// clicked.
pub fn ex_style(role: WindowRole) -> u32 {
    match role {
        WindowRole::Wallpaper => WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        WindowRole::GlassOverlay => {
            WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
        }
        WindowRole::GlassElement => {
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
        }
    }
}

/// Whether a window with this extended style passes clicks through to what is
/// below it. Both bits are needed across processes.
pub fn is_click_through(ex_style: u32) -> bool {
    ex_style & WS_EX_TRANSPARENT != 0 && ex_style & WS_EX_LAYERED != 0
}

/// The steps of the slotting recipe, in order (`PROBLEMS.md` §1, steps 6–10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotStep {
    /// Create the window first as a top-level `WS_POPUP | WS_EX_LAYERED`
    /// window: creating a layered child directly fails.
    CreateTopLevelLayeredPopup,
    /// Change the style to `WS_CHILD | WS_VISIBLE`.
    FlipToChild,
    /// `SetParent` to the host from the plan.
    SetParent,
    /// `SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA)` — after parenting.
    SetLayeredWindowAttributes,
    /// `ShowWindow` with `SW_SHOWNOACTIVATE`.
    ShowWindow,
    /// `SetWindowPos` directly below `SHELLDLL_DefView`.
    SetWindowPosBelowDefView,
}

/// The recipe, in order. The order matters: doing `SetLayeredWindowAttributes`
/// before `SetParent` leaves the window invisible.
pub const SLOT_SEQUENCE: [SlotStep; 6] = [
    SlotStep::CreateTopLevelLayeredPopup,
    SlotStep::FlipToChild,
    SlotStep::SetParent,
    SlotStep::SetLayeredWindowAttributes,
    SlotStep::ShowWindow,
    SlotStep::SetWindowPosBelowDefView,
];

/// One window in a described desktop tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowNode<'a> {
    pub class: &'a str,
    /// Index of the parent node, or `None` for a top-level window.
    pub parent: Option<usize>,
    pub ex_style: u32,
}

/// Where the wallpaper window goes, read from a described desktop tree.
///
/// Raised desktop: a `WorkerW` child of Progman. Classic: the first top-level
/// `WorkerW` after the window that owns `SHELLDLL_DefView`.
pub fn find_wallpaper_host(tree: &[WindowNode]) -> Option<WallpaperHost> {
    let progman = tree.iter().position(|w| w.class == "Progman")?;
    match desktop_kind(tree[progman].ex_style) {
        DesktopKind::Raised => {
            let has_worker = tree
                .iter()
                .any(|w| w.class == "WorkerW" && w.parent == Some(progman));
            has_worker.then_some(WallpaperHost::Progman)
        }
        DesktopKind::Classic => {
            let defview = tree.iter().position(|w| w.class == "SHELLDLL_DefView")?;
            let owner = tree[defview].parent?;
            // a described tree can be wrong: never index past its end
            if owner >= tree.len() {
                return None;
            }
            tree[owner + 1..]
                .iter()
                .find(|w| w.class == "WorkerW" && w.parent.is_none())
                .map(|_| WallpaperHost::WorkerW)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_malformed_tree_returns_none_instead_of_panicking() {
        let tree = [
            WindowNode {
                class: "Progman",
                parent: None,
                ex_style: 0,
            },
            WindowNode {
                class: "SHELLDLL_DefView",
                parent: Some(99),
                ex_style: 0,
            },
        ];
        assert_eq!(find_wallpaper_host(&tree), None);
    }

    #[test]
    fn the_overlay_is_click_through_and_the_element_is_not() {
        assert!(is_click_through(ex_style(WindowRole::GlassOverlay)));
        assert!(!is_click_through(ex_style(WindowRole::GlassElement)));
        assert!(!is_click_through(ex_style(WindowRole::Wallpaper)));
    }

    #[test]
    fn the_element_is_never_transparent() {
        assert_eq!(ex_style(WindowRole::GlassElement) & WS_EX_TRANSPARENT, 0);
        assert_eq!(
            ex_style(WindowRole::GlassElement) & WS_EX_TOPMOST,
            WS_EX_TOPMOST
        );
        assert_eq!(
            ex_style(WindowRole::GlassElement) & WS_EX_NOACTIVATE,
            WS_EX_NOACTIVATE
        );
    }

    #[test]
    fn the_overlay_has_the_layered_bit_too() {
        let ex = ex_style(WindowRole::GlassOverlay);
        assert_eq!(ex & WS_EX_TRANSPARENT, WS_EX_TRANSPARENT);
        assert_eq!(ex & WS_EX_LAYERED, WS_EX_LAYERED);
        assert_eq!(ex & WS_EX_NOREDIRECTIONBITMAP, WS_EX_NOREDIRECTIONBITMAP);
    }

    #[test]
    fn the_wallpaper_window_is_layered_and_never_activates() {
        let ex = ex_style(WindowRole::Wallpaper);
        assert_eq!(ex & WS_EX_LAYERED, WS_EX_LAYERED);
        assert_eq!(ex & WS_EX_NOACTIVATE, WS_EX_NOACTIVATE);
        assert_eq!(ex & WS_EX_TRANSPARENT, 0);
    }

    #[test]
    fn the_layered_alpha_comes_after_the_parenting() {
        let pos = |step: SlotStep| SLOT_SEQUENCE.iter().position(|&s| s == step).unwrap();
        assert!(pos(SlotStep::SetLayeredWindowAttributes) > pos(SlotStep::SetParent));
        assert!(pos(SlotStep::SetParent) > pos(SlotStep::FlipToChild));
        assert_eq!(SLOT_SEQUENCE[0], SlotStep::CreateTopLevelLayeredPopup);
        assert_eq!(
            SLOT_SEQUENCE[SLOT_SEQUENCE.len() - 1],
            SlotStep::SetWindowPosBelowDefView
        );
    }

    #[test]
    fn every_step_appears_once() {
        for step in SLOT_SEQUENCE {
            let n = SLOT_SEQUENCE.iter().filter(|&&s| s == step).count();
            assert_eq!(n, 1, "{step:?}");
        }
    }

    const CLASSIC: [WindowNode; 4] = [
        WindowNode {
            class: "Progman",
            parent: None,
            ex_style: 0,
        },
        WindowNode {
            class: "WorkerW",
            parent: None,
            ex_style: 0,
        },
        WindowNode {
            class: "SHELLDLL_DefView",
            parent: Some(1),
            ex_style: 0,
        },
        WindowNode {
            class: "WorkerW",
            parent: None,
            ex_style: 0,
        },
    ];

    const RAISED: [WindowNode; 3] = [
        WindowNode {
            class: "Progman",
            parent: None,
            ex_style: WS_EX_NOREDIRECTIONBITMAP,
        },
        WindowNode {
            class: "SHELLDLL_DefView",
            parent: Some(0),
            ex_style: 0,
        },
        WindowNode {
            class: "WorkerW",
            parent: Some(0),
            ex_style: 0,
        },
    ];

    #[test]
    fn classic_tree_gives_the_workerw_sibling_after_defview() {
        assert_eq!(find_wallpaper_host(&CLASSIC), Some(WallpaperHost::WorkerW));
    }

    #[test]
    fn raised_tree_gives_progman() {
        assert_eq!(find_wallpaper_host(&RAISED), Some(WallpaperHost::Progman));
    }

    #[test]
    fn a_tree_without_progman_has_no_host() {
        let tree = [WindowNode {
            class: "WorkerW",
            parent: None,
            ex_style: 0,
        }];
        assert_eq!(find_wallpaper_host(&tree), None);
    }

    #[test]
    fn a_raised_tree_without_a_workerw_child_has_no_host() {
        let tree = [
            WindowNode {
                class: "Progman",
                parent: None,
                ex_style: WS_EX_NOREDIRECTIONBITMAP,
            },
            WindowNode {
                class: "SHELLDLL_DefView",
                parent: Some(0),
                ex_style: 0,
            },
        ];
        assert_eq!(find_wallpaper_host(&tree), None);
    }

    #[test]
    fn a_classic_tree_without_defview_has_no_host() {
        let tree = [
            WindowNode {
                class: "Progman",
                parent: None,
                ex_style: 0,
            },
            WindowNode {
                class: "WorkerW",
                parent: None,
                ex_style: 0,
            },
        ];
        assert_eq!(find_wallpaper_host(&tree), None);
    }
}
