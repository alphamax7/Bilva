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

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — §1 (raised desktop), §7 (Explorer
restarts), §8 (taskbar hooks), §10 (multi-monitor).
