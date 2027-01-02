# Seelen UI

| | |
|---|---|
| Repo | https://github.com/eythaann/Seelen-UI |
| Licence | **AGPL-3.0** |
| Language | Rust (Tauri) + TypeScript/React, one hook DLL (`sluhk.dll`) |
| Stars | 19.4k (2027-01-01) |
| Status | active, pushed 2026-12-30 |

Read 2027-01-01: README, the source tree (3,234 paths), the taskbar guard, the
wallpaper manager, the window manager and the widgets tree.

## What it is

A full Windows desktop environment replacement: toolbar/taskbar, dock, app
launcher, tiling window manager, widgets on the wallpaper layer, flyouts,
virtual desktops, a CSS/JSON theme engine, a plugin widget system. A Tauri
background process (`src/background/`) with one webview window per widget
(`src/background/widgets/webview/`).

## Worth using in Bilva — ideas only (AGPL)

- **The taskbar guard — how to hide the real taskbar and keep it hidden.**
  `libs/slu-ipc/src/taskbar_guard.rs` documents the protocol:
  - `sluhk.dll` is loaded into `explorer.exe`; the taskbar threads are hooked
    with `SetWindowsHookExW(WH_CALLWNDPROC)` and sent a registered message
    (`RegisterWindowMessageW("SeelenUI.TaskbarGuard.Attach")`, `wParam` = the
    Seelen PID, so the guard **fails open** when Seelen is gone).
  - In-process, the taskbar window is subclassed and **`SWP_SHOWWINDOW` is
    suppressed in `WM_WINDOWPOSCHANGING`** while Seelen is alive — that is
    what stops Explorer re-showing `Shell_TrayWnd` on bottom-edge hover or a
    window-attention event.
  - Attach is retried **5 more times, 1 s apart**, after `TaskbarCreated` and
    `WM_DISPLAYCHANGE`: secondary-monitor taskbars (`Shell_SecondaryTrayWnd`)
    are created late and must be guarded too. `SendMessageTimeoutW` 1500 ms,
    detach retried up to 5 times at 300 ms.
  - A SHA-256 check of the DLL and a locked file handle keep the DLL from
    being swapped while it is loaded.
- **The WorkerW pitfalls** (`src/background/widgets/wallpaper_manager/windows.rs`):
  - **Do not send `0x052C` again when a raised WorkerW already exists** —
    Explorer tears down and recreates it, destroying the child that was
    `SetParent`-ed into it, which re-triggers the same code: an infinite
    create/destroy loop.
  - **Never call `SPI_SETDESKWALLPAPER`** to refresh: Explorer re-applies the
    native wallpaper and may recreate the WorkerW (their issues #1704, #1883 —
    the widget then flashes in and out forever). Refresh with
    `InvalidateRect` + `UpdateWindow` on `SHELLDLL_DefView` only.
  - Both layouts are detected: classic (WorkerW sibling of the window that
    owns `SHELLDLL_DefView`) and raised (WorkerW is a child of Progman, retried
    10 × 100 ms).
  - Before `SetParent`: add `WS_CHILDWINDOW`, clear `WS_CLIPSIBLINGS`, and
    strip `WS_EX_WINDOWEDGE` (the window framework adds it), `WS_EX_APPWINDOW`
    and `WS_EX_ACCEPTFILES`.
- **Module split** to copy as a shape: `widgets/{webview, popups, toolbar,
  wallpaper_manager, window_manager, weg, task_switcher}`, `libs/positioning`
  (monitor placement), `libs/slu-ipc` (typed IPC), `src/hook_dll` (only the
  in-Explorer part).
- **Window manager** (`widgets/window_manager/hook.rs`, `state_v2.rs`): a
  WinEvent hook feeding a window state store — the same `SetWinEventHook`
  model Bilva uses for the pause logic.

## Issues read (what breaks)

- #2168 — `AppPreviewsManager` runs **synchronous `PrintWindow` on every
  window** even when previews are off: the exact cost Bilva's overview must
  avoid (capture lazily, only the tiles on screen).
- #2163 — dock "Close Window" silently fails for visible **elevated** apps.
- #2149 — tray icon cache grows unbounded (an app that changes its `HICON`
  each update).
- #2146 — the Bluetooth popup leaks `BluetoothLEDevice` handles, pinning a
  service at high CPU.
- #2167 — `ShowWindow(SW_RESTORE)` on a WinUI 3 / WebView2 window leaves it
  half-white.
- #2162 — tray icons in a top toolbar: left click does not restore the app.
- #2158 — feature request: move files to the Recycle Bin on drop.

## Licence note

AGPL-3.0. **Ideas only — no code, no copy.** The value is the protocol design
(taskbar guard attach/detach, the WorkerW loop and the `SPI_SETDESKWALLPAPER`
warning), which is written up here in Bilva's own words.


## The taskbar guard protocol (`libs/slu-ipc/src/taskbar_guard.rs`, 17 lines)

Read 2027-01-01. Seelen hides `Shell_TrayWnd` / `Shell_SecondaryTrayWnd`, and
Explorer can still bring the bar back on bottom-edge hover or a window
attention event. The guard is a `WH_CALLWNDPROC` hook on the taskbar threads
plus an in-process subclass that drops `SWP_SHOWWINDOW` in
`WM_WINDOWPOSCHANGING` while the shell is alive:

* `HOOK_PROC` = `"TaskbarGuardCallWndProc"` — the procedure exported by
  `sluhk.dll`.
* `ATTACH_MESSAGE` = `"SeelenUI.TaskbarGuard.Attach"` (a
  `RegisterWindowMessageW` message; `wParam` is the shell's process id so the
  guard **fails open** when the shell exits).
* `DETACH_MESSAGE` = `"SeelenUI.TaskbarGuard.Detach"`.

Bilva does not hide the taskbar in v1, so this is only the protocol to copy
if a taskbar replacement ever ships (TODO "Taskbar guard").

## The wallpaper manager (`src/background/widgets/wallpaper_manager/windows.rs`, 147 lines)

Read 2027-01-01. How Seelen puts its widget under the desktop icons:

* `detect_worker_w` — two layouts. **Standard**: a `WorkerW` sibling of the one
  holding `SHELLDLL_DefView`. **Raised desktop (Win11)**: `Progman` holds
  `SHELLDLL_DefView` and `WorkerW` as direct children; wait up to 10 × 100 ms
  for the child.
* `setup_desktop_layer` sends `Progman` the undocumented `0x052C` with
  `wParam 0xD, lParam 0x1` to spawn the WorkerW — **only when none exists**:
  sending it while a raised WorkerW is already there makes Explorer tear it
  down and recreate it, destroying the child window, which retriggers the
  attach — an infinite create/destroy loop.
* Style fix before `SetParent`: add `WS_CHILDWINDOW`, drop `WS_CLIPSIBLINGS`
  from the style and `WS_EX_ACCEPTFILES` / `WS_EX_APPWINDOW` /
  `WS_EX_WINDOWEDGE` from the ex-style.
* `refresh_desktop` invalidates only `SHELLDLL_DefView` under `Progman` — the
  comment is explicit: **never `SPI_SETDESKWALLPAPER` here**, Explorer
  re-applies the native wallpaper and on some systems tears down and recreates
  the WorkerW we are parented to (issues #1704, #1883).

Bilva's wallpaper host uses the raised-desktop branch only (COMPATIBILITY.md);
the "only spawn when missing" and "never SPI_SETDESKWALLPAPER" rules are the
two worth keeping in mind if the host is ever parented into the desktop tree.

## Second pass (2027-01-02): positioning, tiling and easing

Read the same snapshot (master at 2026-12-30, 19,451 stars, v2.9.0): the
`libs/positioning` crate, the tiling plugin types, the window positioning
service and the window manager.

### `libs/positioning` — a DWM thumbnail overlay that animates a window

`src/windows/overlay.rs` is the idea worth having. To move a window from one
rect to another smoothly, Seelen does not resize it frame by frame: it creates
one click-through, non-activating, **no-redirection-bitmap** window over the
**whole virtual screen** (`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT
| WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP`), registers a DWM thumbnail of the
window in it (`DwmRegisterThumbnail`) and steps the thumbnail's destination
rect with an easing over the duration, then sets the real window rect once and
drops the overlay.

Three details that make it work:

* **Whole virtual screen, not the from/to bounds** — overshooting easings
  (back, elastic) leave the from/to box and would be clipped at its edge.
* **Insets**: a DWM thumbnail captures only the *visible* frame, so a
  destination given as an outer rect is stretched by the border ratio. Seelen
  reads `DWMWA_EXTENDED_FRAME_BOUNDS` and shrinks the destination by the
  invisible resize border (outer rect minus the visible frame).
* `SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` on
  the creating thread: the overlay's metrics, rects and thumbnail destinations
  must all be physical pixels whatever the host manifest says.

Bilva's `snap_foreground` now borrows the second point: it reads
`DWMWA_EXTENDED_FRAME_BOUNDS` and passes the insets to
`bilva::tiling::snap_rect`, so the *visible* frame lands in the zone with the
8 px gap (before, the invisible border ate into the gap and pushed the window
off the zone's edge). The animation itself (the thumbnail overlay) is not built
yet — it needs `DwmRegisterThumbnail`, `DwmUpdateThumbnailProperties` and
`DwmUnregisterThumbnail`, none of which Bilva declares.

### Tiling — a tree, not a grid

`libs/core/src/resource/plugin/twm.rs`: a tiling plugin is one recursive
`TwmPluginNode` — `kind` (leaf, stack, …), `lifetime` (how long a node lives),
`priority` (traversal order), `grow_factor` (share of the remaining space),
`condition`, `children`, `max_stack_size`, `stack_policy`. `structure: None`
means float-only. A stack node with unlimited size is the monocle layout.

Bilva's `bilva::tiling` is a flat `cols × rows` grid (`grid`, `zone_at`). The
tree model is the direction if tiling grows past a 2×2: the grid can be
expressed as one stack of equal `grow_factor`.

### Easing set and the window state table

* `libs/positioning/src/easings.rs` — 31 named curves (linear, in/out/in-out
  for quad, cubic, quart, quint, expo, circ, back, elastic, bounce). Bilva's
  `bilva::anim::Tween` has one ease; the names are the vocabulary to keep.
* `src/service/modules/window_positioning/application/windows.rs` — one
  `WindowState → SW_*` table (`Shown → SW_SHOW`, `ShownNoActivate →
  SW_SHOWNOACTIVATE`, `Hidden → SW_HIDE`, `Normal → SW_NORMAL`, `Minimized →
  SW_MINIMIZE`, `ForceMinimized → SW_FORCEMINIMIZE`, `Maximized → SW_MAXIMIZE`,
  `Restored → SW_RESTORE`), with a test that the serialized codes still match.

### What was not borrowed

The taskbar guard, the WorkerW pitfalls and the module split were already in
this file (2027-01-01). Seelen is **AGPL-3.0**: everything here is an idea and
a number — no code was copied.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — §1 (raised desktop), §7 (Explorer
restarts), §8 (taskbar hooks), §10 (multi-monitor).
