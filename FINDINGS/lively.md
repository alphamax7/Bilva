# Lively Wallpaper

| | |
|---|---|
| Repo | https://github.com/lively-community/lively (the Themia link `rocksdanister/lively` redirects here) |
| Licence | GPL-3.0 |
| Language | C# / WinUI 3 |
| Stars | 20.7k (2026-12-31) |
| Status | active, default branch `core-separation` |

Read 2026-12-31: README, the source tree (958 paths), `Core/WinDesktopCore.cs`, `Core/Suspend/Playback.cs`, the 60 newest issues.

## What it is

Animated wallpapers for Windows: video (mpv, libVLC, WMF), web (WebView2, CEF), GLSL shaders, Unity, static pictures. Per-monitor, with a screensaver, a watchdog process, and a playback policy.

## Worth using in Bilva

**The single most valuable find of this whole survey.** `src/Lively/Lively/Core/WinDesktopCore.cs` quotes Microsoft on the "raised desktop" and then implements it:

> When the desktop is split out from the list view window (aka the "raised desktop") we no longer create multiple top-level HWNDs… the top-level "Progman" window is now created with WS_EX_NOREDIRECTIONBITMAP … and the shell DefView child window is a WS_EX_LAYERED child window. When the desktop is raised, we create a child WorkerW window that is z-ordered under the DefView that will render the wallpaper. … If your application forces the "raised desktop" state, it will now need to create its own WS_EX_LAYERED child HWND that is z-ordered under the DefView window but above the WorkerW window. This window should likely be a SetLayeredWindowAttributes(bAlpha=0xFF) window so that you can do DX blt presents to it and not suffer performance issues.

That paragraph is the answer to Bilva's Spike A/B: the supported way to draw behind the icons on a raised desktop is a **layered child HWND under DefView**, presented to with DXGI (`bAlpha = 0xFF` so the layered window does not force a CPU path).

- Detection: `isRaisedDesktopWithLayeredShellView = HasExtendedStyle(progman, WS_EX_NOREDIRECTIONBITMAP)`; when raised, the WorkerW to use is `FindWindowEx(progman, NULL, "WorkerW", NULL)` instead of the sibling WorkerW found by the classic enumeration.
- `SendMessageTimeout(progman, 0x052C, 0xD, 0x1, SMTO_NORMAL, 1000)` to ask the shell to spawn a WorkerW (same message ascii_wave uses).
- **WorkerW destroy handling**: a WinEvent hook on `EVENT_OBJECT_DESTROY` for the WorkerW; when it dies, re-run `SetupDesktopLayer()` and re-slot every wallpaper window with `SetWindowPos(hwnd, shellDLL_DefView, …, SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE)`.
- **Pause policy** (`Core/Suspend/Playback.cs`) — the design worth copying wholesale:
  - `SystemEvents.SessionSwitch`: lock screen and remote-desktop sessions pause playback.
  - A timer (not a WinEvent hook — the comment says `EVENT_OBJECT_LOCATIONCHANGE` is "too much noise even with filtering") checks the foreground window: fullscreen, or the display covered by a window, or covered on a grid (`ProcessMonitorGridTileSize`, `ProcessMonitorGridTileCoverageThreshold`), or Game Mode.
  - Per-display pause (`DisplayPause.perdisplay`) vs all; per-app pause rules; audio muted unless the desktop is showing.
- **Player per wallpaper type** (`Wallpapers/VideoMpvPlayer.cs`, `VideoLibVlcPlayer.cs`, `WebWebView2.cs`, `WebCefSharpProcess.cs`, `PictureWinAPI.cs`, `DwmThumbnailPlayer.cs`) — a wallpaper type is a class with a host window, not a special case in the core.
- A separate **watchdog** process (`Lively.Utility.Watchdog`) that restarts the app — the same escape hatch BubuOS uses.

## Issues read (what breaks)

- #3368 — WebView2 leaves **1,073 temporary profiles (10.3 GiB, 187,627 files)** after repeated display reconnects. Bilva avoids this whole class of bug by rendering with wgpu instead of hosting WebView2 per wallpaper.
- #3361 — excessive SSD read/write from WebView2 processes.
- #3339 — video wallpapers flash a separate mpv window before attaching to the desktop (HRESULT 1400).
- #3371 — multi-monitor wallpapers get mixed up; #3356 — wallpaper unselected after an RDP session; #3360 — desktop-picture snapshots deleted while other virtual desktops still use them (blank Task View thumbnails).
- #3358 — animated wallpaper cuts out during the Windows slideshow rotation.
- #3334 — a 1-second delay after switching desktops before Lively covers the wallpaper.
- #3343 — "made Windows 11 font size smaller" (a side effect on shared settings).

## Licence note

GPL-3.0. **Ideas and the quoted Microsoft text only — no code.** The raised-desktop mechanism is a documented Win32 contract, not Lively's invention.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — PROBLEMS.md §1–§2 (raised desktop, presentation), §4 (capture), §6 (pause policy), §7 (Explorer restarts), §12 (WebView2 leaks).
