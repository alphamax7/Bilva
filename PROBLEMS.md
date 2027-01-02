# Bilva — problems and solutions

Compiled 2026-12-31 from the findings in this repo (FINDINGS.md, FINDINGS/) and
from the public sources linked under each problem. Each entry says what goes
wrong, why Bilva will hit it, the fix as ordered steps, and where the fix is
documented or already implemented.

**Read this first:** three problems decide whether Bilva works at all — the
desktop slot (1), presenting pixels to it (2), and click-through input (3).
Everything else is a quality-of-life or robustness problem.

---

## 1. The desktop slot changed in Windows 11 24H2 ("raised desktop")

**What goes wrong.** On Windows 10 and Windows 11 up to 23H2 the wallpaper
layer is a top-level `WorkerW` sibling, found with
`FindWindowEx(NULL, defview_owner, "WorkerW", NULL)` after sending `0x052C` to
Progman. On **Windows 11 24H2 (build 26100+)** Progman is created with
`WS_EX_NOREDIRECTIONBITMAP`, `SHELLDLL_DefView` is a layered child of Progman,
and the wallpaper `WorkerW` is a **child of Progman**, not a top-level sibling.
The old lookup returns NULL or an unrelated WorkerW, and a non-layered child
parented into Progman is clipped or invisible. ascii_wave's 7-step sequence
was measured on Windows 11 24H2 and parents its window to Progman, which is the
raised-desktop branch; the top-level WorkerW sibling is the pre-24H2 layout.

Two traps once the window is parented (Seelen UI, `FINDINGS/seelen-ui.md`):

- **Do not send `0x052C` again when a raised WorkerW already exists** —
  Explorer tears the WorkerW down and recreates it, destroying the child
  parented into it, which re-runs the same code: an endless create/destroy
  loop. Send it only when no WorkerW is found.
- **Never call `SPI_SETDESKWALLPAPER` to refresh the desktop** — Explorer
  re-applies the native wallpaper and can recreate the WorkerW (Seelen UI
  #1704, #1883). Invalidate `SHELLDLL_DefView` instead.

**Solution — steps.**

1. At process start, set per-monitor DPI awareness v2 (`SetProcessDpiAwarenessContext`) before creating any window.
2. Find `Progman` with `FindWindowW("Progman", NULL)`.
3. Read its extended style. `WS_EX_NOREDIRECTIONBITMAP` set means raised desktop (24H2+); unset means classic (Win10–23H2).
4. Send the wallpaper message anyway: `SendMessageTimeout(progman, 0x052C, 0xD, 1, SMTO_NORMAL, 1000 ms)`. It raises the desktop on 24H2 and spawns the WorkerW on classic.
5. Locate `SHELLDLL_DefView` by enumerating top-level windows for a child of that class.
   - Classic: the wallpaper WorkerW is the next `WorkerW` sibling after the window that owns DefView.
   - Raised: the WorkerW is a child of Progman — `FindWindowEx(progman, NULL, "WorkerW", NULL)`.
6. Create the wallpaper window first as a **top-level** `WS_POPUP | WS_EX_LAYERED` window; creating a layered child directly fails.
7. Change the style to `WS_CHILD | WS_VISIBLE`, then `SetParent` to the WorkerW (classic) or to Progman (raised).
8. Only after parenting, call `SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA)` — alpha 255, so DXGI presents to it without the GDI path.
9. `ShowWindow` with `SW_SHOWNOACTIVATE`, then `SetWindowPos(hwnd, SHELLDLL_DefView, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)` to slot directly below the icons.
10. On the raised desktop, also push the WorkerW child to `HWND_BOTTOM` so it stays under the wallpaper window.
11. Verify the slot with a pixel count: fill magenta, grab the screen, count magenta pixels. 0 % means the slot failed — log it rather than shipping silently.
12. Re-run steps 2–10 on `WM_DISPLAYCHANGE` and whenever the WorkerW is destroyed (see 7).

**Confirmed on a real desktop** (2026-12-31, `tests/windows.rs`): Progman extended
style `0x00200080` → raised desktop; the tree lookup returned `Progman`; the
slot recipe put a magenta window behind the icons.

**Sources.**
- Lively's `WinDesktopCore.cs` quotes Microsoft's own description of the raised
  desktop and implements both branches:
  https://github.com/lively-community/lively/blob/core-separation/src/Lively/Lively/Core/WinDesktopCore.cs
- A written-up investigation with the window trees for both layouts:
  https://github.com/aliumutidiz/frame-rust/blob/main/docs/research/desktop-embedding.md
- A Rust implementation that detects `WS_EX_NOREDIRECTIONBITMAP` and falls back:
  https://github.com/Ivy-Interactive/Ivy-Windows-Wallpaper
- The classic recipe (pre-24H2), C single-header library:
  https://github.com/Francesco149/weebp
- Seelen UI's Rust implementation and its WorkerW destroy-loop notes:
  https://github.com/eythaann/Seelen-UI/blob/main/src/background/widgets/wallpaper_manager/windows.rs

---

## 2. Getting pixels to the wallpaper window at more than 24 fps

**What goes wrong.** ascii_wave renders, reads the frame back to the CPU
(8 MB), and blits it with `StretchDIBits` — about 24 fps. Bilva wants a live
wallpaper plus a glass layer; a CPU readback per frame will not do.

**Solution — steps.**

1. Build with a wgpu version that has the built-in DirectComposition swap chain (`Dx12SwapchainKind::DxgiFromVisual`, added by wgpu PR #7550).
2. Create the window with `WS_EX_NOREDIRECTIONBITMAP` (no GDI surface), plus `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` so it never appears in Alt+Tab.
3. Configure the wgpu surface with the `DxgiFromVisual` swap-chain kind. If you need to manage the composition tree yourself, create the `IDCompositionDevice`, target and visual and pass the visual through `SurfaceTargetUnsafe::CompositionVisual`.
4. Create the swap chain with premultiplied alpha, flip-sequential, `DXGI_SCALING_STRETCH`, two or three buffers, sized to the monitor in physical pixels.
5. After configuring the surface, call `IDCompositionDevice::Commit()` — the visual tree only becomes live after the commit.
6. Keep the DComp device, target and visual alive for the window's lifetime (store them in the window state).
7. Each frame: run the wallpaper passes into the swap chain's back buffer, then present.
8. Keep the CPU-readback + `StretchDIBits` path behind a flag as the fallback for machines where the composition path fails.

**Confirmed on a real desktop** (2026-12-31, `spike-b/`): a wgpu 31 DX12 surface with
`Dx12SwapchainKind::DxgiFromVisual` presents below the icons — 47/54 desktop points
magenta, on an Intel UHD (integrated) adapter, `Bgra8UnormSrgb`, alpha
`PreMultiplied`.

**Sources.**
- wgpu's swap-chain kinds:
  https://docs.rs/wgpu/latest/wgpu/enum.Dx12SwapchainKind.html
- The wgpu PR that added built-in DComp swap chains:
  https://github.com/gfx-rs/wgpu/pull/7550
- A worked wgpu + DirectComposition design (and why every alternative fails):
  https://github.com/RomainROCH/GLASS/blob/master/docs/architecture/composition-pipeline.md
- `CreateSwapChainForComposition` reference:
  https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgifactory2-createswapchainforcomposition
- How a DComp window is put together (styles, no redirection bitmap):
  https://learn.microsoft.com/en-us/archive/msdn-magazine/2014/june/windows-with-c-high-performance-window-layering-using-the-windows-composition-engine

---

## 3. Click-through: input must pass through the glass, but not through a button

**What goes wrong.** A DirectComposition window does **not** hit-test per pixel:
its whole rectangle takes input, including the transparent parts.
`WS_EX_TRANSPARENT` alone only passes clicks within one thread — across
processes Windows wants the layered bit too. And on a `WS_EX_NOREDIRECTIONBITMAP`
window composed by DComp, the documented `WM_NCHITTEST` → `HTTRANSPARENT`
arrangement has been measured **not** to produce click-through.

**Solution — steps.**

1. List every glass element and mark it interactive (dock icon, widget, button) or decorative (background slab, glow, shadow).
2. Give each **interactive** element its own child window sized exactly to the element; style it `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`, with no `WS_EX_TRANSPARENT`, so it receives clicks.
3. Give every **decorative** window `WS_EX_LAYERED | WS_EX_TRANSPARENT` and `WS_EX_NOREDIRECTIONBITMAP`; call `SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA)` so the layered bit exists (it is what makes `WS_EX_TRANSPARENT` work across processes).
4. Do not rely on `WM_NCHITTEST` returning `HTTRANSPARENT` on a DComp window — it was measured not to pass clicks.
5. If one big window is wanted instead, cut the holes with `SetWindowRgn` — the region clips drawing and input together, so anything drawn there is also clickable.
6. Return `MA_NOACTIVATE` from `WM_MOUSEACTIVATE` so clicking the glass does not take focus from the app below.
7. Handle `WM_NCHITTEST` only for Bilva's own drag and resize areas.
8. Test with a real click, not a hit-test call: `WindowFromPoint` reports pass-through even when clicks do not.

**Confirmed on a real desktop** (2026-12-31, `tests/windows.rs`): a synthetic
click over a layered + transparent overlay — and over the same window with
`WS_EX_NOREDIRECTIONBITMAP` added — reaches the window below, while a
`GlassElement` window takes the click. Confirmed again on a window with a real
DirectComposition surface (`spike-b/tests/click.rs`, wgpu `DxgiFromVisual`):
the DComp overlay passes the click through, the DComp element takes it. The `WS_EX_TRANSPARENT` bit does the
work; the `WM_NCHITTEST` route below is what fails on a DComp window.

**Sources.**
- The measured failure of `WM_NCHITTEST` on a DComp window, with the
  `SetWindowRgn` workaround: https://github.com/helloyork/shittim-logon
- Per-element windows with the style comments:
  https://github.com/imkirit/klip/blob/main/crates/klip-overlay/src/engine.rs
- "Layered + LWA_ALPHA 255 is what makes WS_EX_TRANSPARENT pass clicks":
  https://github.com/ayoub-yone/lucent-obsidian/blob/main/crates/lucent-app/src/overlay.rs
- The DirectComposition click-through question on Microsoft Q&A:
  https://learn.microsoft.com/en-us/answers/questions/2153247/directcomposition-click-through-in-transparent-are

---

## 4. Capturing the desktop behind the glass (Desktop Duplication pitfalls)

**What goes wrong.**
- One duplication interface per output per process; a session allows four
  duplicating processes, after that `DXGI_ERROR_NOT_CURRENTLY_AVAILABLE`.
- The D3D device must be created on the adapter that owns the output.
- `AcquireNextFrame` fails with `DXGI_ERROR_ACCESS_LOST` after a mode change,
  a secure-desktop switch (UAC), or a display change — the duplication object
  must be recreated.
- The duplicated image is always `DXGI_FORMAT_B8G8R8A8_UNORM` with
  `DuplicateOutput`; on an HDR display it can come back as
  `R16G16B16A16_FLOAT` — use `IDXGIOutput5::DuplicateOutput1` with an explicit
  format list to get a stable format and HDR content.
- **`DuplicateOutput1` needs a DPI-awareness context on the calling thread.**
  Measured: with `PER_MONITOR_AWARE_V2` 3/3 success; without it 3/3
  `DXGI_ERROR_UNSUPPORTED`, and a retry loop can access-violate.
- Duplication cannot see the secure desktop unless running as SYSTEM, and
  cannot capture a window with another window in front of it.
- **Move regions are not dirty regions.** A window that moves reports the
  pixels it *moved* in `GetFrameMoveRects` (destination rect + source point)
  and only the new pixels in `GetFrameDirtyRects`. Microsoft's guide is
  explicit: *"your client app must first process all the move regions and then
  process all the dirty regions"*. `bilva-shell/src/capture.rs` calls
  `GetFrameMoveRects` (vtable slot 10) first and copies each block with
  `bilva::capture::apply_move`, then reads the dirty rects (slot 9) — fixed
  2027-01-01 (it used to read only the dirty rects, so a moved window left
  stale pixels behind).

**Solution — steps.**

1. Enumerate the outputs with `EnumDisplayMonitors`, and for each one find the adapter that owns it (`IDXGIFactory1::EnumAdapters1` + `IDXGIOutput1`).
2. Create the D3D device on that adapter — a device on another adapter cannot duplicate the output.
3. Set the calling thread's DPI context to `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` around the duplication call, and restore it afterwards.
4. Call `IDXGIOutput5::DuplicateOutput1` with a format list `{ R16G16B16A16_FLOAT, B8G8R8A8_UNORM }`; if the interface is missing, fall back to `DuplicateOutput`.
5. Call `AcquireNextFrame` with a timeout (about 100 ms). On `DXGI_ERROR_WAIT_TIMEOUT` keep the previous texture — there is no new frame.
6. On `DXGI_ERROR_ACCESS_LOST`: release the duplication object and recreate it from step 3. This is the normal path after a mode change, UAC prompt or display change.
7. Read `GetFrameMoveRects` **first** and apply each move to your own copy of the previous frame (copy the source point's pixels to the destination rect). Then read `GetFrameDirtyRects` and copy those rects from the new frame. Skipping the move pass leaves stale pixels wherever a window was.
8. Call `ReleaseFrame` before the next `AcquireNextFrame`.
9. Tone-map HDR frames yourself in a shader — DXGI's built-in conversion to 8-bit is poor.
10. On `WM_DISPLAYCHANGE`, tear down every duplication object and re-run from step 1.
11. If per-window capture is ever needed, use `Windows.Graphics.Capture` with `IGraphicsCaptureItemInterop` (Windows 10 1903+); know that it draws a yellow border and cannot capture exclusive fullscreen.

**Sources.**
- Desktop Duplication API reference (formats, dirty/move rects):
  https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api
- `DuplicateOutput1` / HDR:
  https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/dxgi-1-5-improvements
- The DPI-awareness requirement, measured:
  https://github.com/ShareX/XerahS/pull/327
- HDR capture and tone mapping:
  https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range
- WGC vs. Desktop Duplication, side by side:
  https://mediacoding.dev/snippets/compare-windows-graphics-capture-and-dxgi-duplication
  and https://ryanzh.me/en/blog/pc-window-capture

---

## 5. The glass ends up in its own backdrop (feedback loop)

**What goes wrong.** The glass samples the captured desktop; if the capture
includes the glass window, the image bends into itself and smears.

**Solution — steps.**

1. After each top-level Bilva window is created, call `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)`.
2. Check the build first: the flag exists on Windows 10 2004 (build 19041) and later. On older builds the same call falls back to `WDA_MONITOR`, which paints a **black rectangle** into the capture — skip it there.
3. Apply it to the top-level window only; children are covered by their parent.
4. Verify by capturing a frame: the glass must be **absent** and the
   **desktop behind it** must be there. Measured 2027-01-01 on this machine:
   a layered window (`0x08080088`) and a DirectComposition swap-chain window
   (`GlassOverlay` style) both read `magenta 1.000 -> 0.000, nonblack
   0.996 / 0.998` — the desktop shows through. (The earlier 2026-12-31
   reading of "black" was the shell's overlay measured while it was hidden or
   fully transparent; it does not reproduce with the window on screen.)
5. Re-apply whenever a window is recreated (display change, Explorer restart, slot re-parenting).

**Confirmed on a real desktop** (2026-12-31, `tests/windows.rs`): a full-screen
magenta window covered 32400/32400 sampled pixels of the captured frame before
`WDA_EXCLUDEFROMCAPTURE`, and 0/32400 after.

**Sources.**
- `SetWindowDisplayAffinity` reference:
  https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity
- Practical write-up with the older-Windows caveat:
  https://www.meziantou.net/how-to-exclude-your-windows-app-from-screen-capture-and-recall.htm

---

## 6. Knowing when a game is fullscreen (to pause the wallpaper)

**What goes wrong.** The wallpaper and the glass must stop when a fullscreen
game runs, or the game stutters. Naively checking "is the foreground window as
big as the monitor" is not enough; a `QUNS_BUSY` reading can be an NVIDIA
overlay, and fullscreen-optimised games report `QUNS_BUSY` rather than
`QUNS_RUNNING_D3D_FULL_SCREEN`.

**Solution — steps.**

1. On a timer of 1–2 seconds (not per frame), call `SHQueryUserNotificationState`.
2. Treat `QUNS_RUNNING_D3D_FULL_SCREEN` and `QUNS_PRESENTATION_MODE` as "fullscreen — pause".
3. Treat `QUNS_BUSY` as a separate, optional heuristic, off by default — it fires for overlays and for fullscreen-optimised games.
4. Add the geometric fallback: the foreground window's rectangle equals the monitor's rectangle, and the window has none of `WS_THICKFRAME`, `WS_DLGFRAME`, `WS_EX_WINDOWEDGE`, `WS_EX_TOOLWINDOW`.
5. Also pause on `QUNS_NOT_PRESENT` (locked screen, screensaver) and on session lock / remote desktop.
6. Run the check on a worker thread and never block the render loop.
7. While paused: stop the wallpaper passes, stop the capture, hide the glass layer. Resume on the next unpaused reading.
8. Expose each rule as its own setting (fullscreen, presentation mode, busy) so a false positive can be turned off.

**Sources.**
- `SHQueryUserNotificationState`:
  https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shqueryusernotificationstate
  and the state enum:
  https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ne-shellapi-query_user_notification_state
- PowerToys' one-line game-mode check:
  https://github.com/microsoft/PowerToys/blob/main/src/common/utils/game_mode.h
- The "split the guard" fix and its rationale:
  https://github.com/microsoft/PowerToys/pull/45891
- Chromium's fullscreen heuristic:
  https://chromium.googlesource.com/chromium/src/+/HEAD/ui/base/fullscreen_win.cc
- The `QUNS_BUSY` vs `QUNS_RUNNING_D3D_FULL_SCREEN` gotcha:
  https://learn.microsoft.com/en-us/answers/questions/1086527/shqueryusernotificationstate-returns-quns-busy-ins

---

## 7. Explorer restarts and the shell is gone

**What goes wrong.** Every shell hook (taskbar, tray, WorkerW, Start menu) dies
when `explorer.exe` restarts. Lively's WorkerW hook re-runs the whole setup
when the WorkerW is destroyed; TranslucentTB, Open-Shell and TaskbarX all have
issue reports about the taskbar coming back wrong after an Explorer restart.

**Solution — steps.**

1. At startup, register the `TaskbarCreated` message with `RegisterWindowMessage` and handle it in every top-level window procedure.
2. When it arrives: re-add tray icons, re-create hooks, re-run the desktop slot setup (problem 1).
3. Install a `SetWinEventHook` for `EVENT_OBJECT_DESTROY` on the WorkerW and re-run the slotting when it dies.
4. Retry with a deadline instead of failing once — Open-Shell retries the Start button hook for up to a minute (120 attempts, 1 s apart).
5. Keep a watchdog process that restarts Bilva if it crashes and restores the taskbar if Bilva replaced it.
6. Re-apply the z-order on a one-second timer as a cheap safety net.
7. Note that Windows 10 also broadcasts `TaskbarCreated` when the primary display DPI changes — the same handler should re-check the slot.

**Sources.**
- The TaskbarCreated notification:
  https://learn.microsoft.com/en-us/windows/win32/shell/taskbar
- Lively's WorkerW destroy handler:
  https://github.com/lively-community/lively/blob/core-separation/src/Lively/Lively/Core/WinDesktopCore.cs
- A recent fix that re-registers the tray icon on TaskbarCreated:
  https://github.com/tauri-apps/tray-icon/pull/325

---

## 8. Hooking the taskbar breaks on every Windows build

**What goes wrong.** TranslucentTB's issue tracker is a list of it: solid-black
taskbar on 26H2 (build 26300.9974), nothing applied on 26H1 (28120.3393) while
a direct API call still works, "latest Windows update completely breaks TTB".
ModernFlyouts is archived after five "not working after 24H2" reports.
Open-Shell crashes Explorer on the latest build. The Windows 11 taskbar is
XAML, and the old `SetWindowCompositionAttribute` accent path no longer reaches
it — TranslucentTB had to add a COM "Taskbar Appearance Provider" injected into
Explorer.

**Solution — steps.**

1. Do not replace the taskbar in the first version; ship the dock and menu bar first — they are independent windows and do not touch Explorer.
2. If a taskbar effect is added, put the injected part in a tiny DLL that only forwards; keep all policy in the main process.
3. Forward `SetWindowCompositionAttribute` calls to the worker with `SendMessageTimeout(..., SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT, 100 ms)` and return true only if the worker answered — a frozen Bilva must never freeze Explorer.
4. On Windows 11, the accent path no longer reaches the XAML taskbar; reaching it needs a Taskbar Appearance Provider COM object injected into Explorer. Treat that as phase-5 work.
5. Feature-detect by Windows build and switch the effect off gracefully when the call fails.
6. Keep a restore path: a "restore taskbar" action in the watchdog and a script.
7. Test on every Windows build you claim to support, and re-test after each Windows update.
8. To hide the real taskbar and keep it hidden, Seelen UI's **taskbar guard** is the pattern (`FINDINGS/seelen-ui.md`): hook the taskbar thread with `SetWindowsHookExW(WH_CALLWNDPROC)` from a tiny DLL, subclass the window and **suppress `SWP_SHOWWINDOW` in `WM_WINDOWPOSCHANGING`** while Bilva is alive; attach with a registered message whose `wParam` is the Bilva PID so the guard fails open when Bilva dies; re-attach (5 retries, 1 s apart) after `TaskbarCreated` and `WM_DISPLAYCHANGE` for the secondary taskbars.

**Sources.**
- TranslucentTB's detour and the "avoid freezing Explorer" comment:
  https://github.com/TranslucentTB/TranslucentTB/blob/release/ExplorerHooks/swcadetour.cpp
- Its issue tracker (search "not working" by build):
  https://github.com/TranslucentTB/TranslucentTB/issues
- The archived ModernFlyouts tracker:
  https://github.com/ModernFlyouts-Community/ModernFlyouts/issues
- Seelen UI's taskbar guard:
  https://github.com/eythaann/Seelen-UI/blob/main/libs/slu-ipc/src/taskbar_guard.rs

---

## 9. Rounded corners on other apps' windows

**What goes wrong.** BubuOS draws the corner cut and a lit edge itself in
`PSFrame`. That is a lot of code and a lot of per-window tracking, for
something Windows 11 now does natively.

**Solution — steps.**

1. At startup check the build is 22000 or later; the attribute does not exist on Windows 10.
2. For each window Bilva owns, call `DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, ...)` with `DWMWCP_ROUND` (8 px) for normal windows and `DWMWCP_ROUNDSMALL` (4 px) for menus and popups.
3. For other apps' windows the same call works only at the same privilege level — skip elevated windows.
4. Skip windows that use per-pixel alpha layering or window regions; they cannot be rounded.
5. Treat the attribute as a hint: if the window still looks square, do not draw corners yourself unless the app opts in.
6. Re-apply after a DPI or display change if the window is recreated.

**Sources.**
- "Apply rounded corners in desktop apps":
  https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/ui/apply-rounded-corners
- `DWMWINDOWATTRIBUTE` (value 33):
  https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute

---

## 10. Multi-monitor and per-monitor DPI

**What goes wrong.** Both reference projects are primary-monitor-only. Lively's
tracker has "multi-monitor wallpapers get mixed up", "wallpaper unselected
after RDP", and "old snapshot files deleted while other desktops use them".
Rainmeter's tracker has "skin positions stay clamped after display topology
changes". TaskbarX has "breaks when a KVM switches the display".

**Solution — steps.**

1. Call `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` at startup, before any window or device.
2. Enumerate monitors with `EnumDisplayMonitors`; create one wallpaper window and one capture per monitor.
3. Size every window in physical pixels, converting from the monitor's DPI (`GetDpiForMonitor`).
4. Handle `WM_DISPLAYCHANGE`: destroy the per-monitor windows and captures, re-enumerate, and re-run the slotting.
5. Taskbar per monitor is a different class: `Shell_TrayWnd` for the primary and `Shell_SecondaryTrayWnd` for the others.
6. Persist window positions per monitor (store the monitor's device name and rectangle) and restore them when a monitor returns.
7. Never cache an `HMONITOR` across a topology change.
8. Re-verify the slot after a monitor is plugged in or unplugged.

**Sources.**
- Lively's issues: https://github.com/lively-community/lively/issues
- Rainmeter's issues: https://github.com/rainmeter/rainmeter/issues
- TaskbarX's issues: https://github.com/ChrisAnd1998/TaskbarX/issues

---

## 11. GPU cost and battery on integrated graphics

**What goes wrong.** Two GPU workloads (wallpaper compute + capture + glass) on
a laptop iGPU. BubuOS already ships a lighter shader for iGPUs and only redraws
changed regions; Lively pauses playback by policy.

**Solution — steps.**

1. Pause the wallpaper passes and the capture when fullscreen, locked or covered (see 6).
2. Re-shade only the dirty rectangles the capture reports.
3. Detect the adapter type at startup and pick the 8-tap performance path of the glass shader (`uK.w` in `glass.hlsl`) automatically on integrated graphics.
4. Drop the wallpaper to half resolution on battery or on an iGPU.
5. Cap the wallpaper frame rate (about 30 fps) and let it idle when the desktop is covered.
6. Log GPU time per pass behind a flag so the cost can be measured rather than guessed.

**Sources.** FINDINGS.md §1 (glass.hlsl performance mode), FINDINGS/lively.md
(pause policy), FINDINGS/translucenttb.md.

---

## 12. Memory and disk leaks from a web-view host

**What goes wrong.** Lively's WebView2 wallpapers left 1,073 temporary profiles
and 10.3 GiB after repeated display reconnects, plus constant SSD read/write.

**Solution — steps.**

1. Do not host wallpapers in a WebView2 or CEF process — Bilva renders with wgpu.
2. If a web view is ever added for a widget, use one shared user-data folder, cap its size, and delete it on exit.
3. Sweep the temp folder on startup and remove folders older than a set number of days.
4. Warn at startup if the folder grows past a threshold.

**Sources.**
- Lively #3368: https://github.com/lively-community/lively/issues/3368
- Lively #3361: https://github.com/lively-community/lively/issues/3361

---

## 13. Shader development loop

**What goes wrong.** The glass shader is the most-tuned file in the project
(BubuOS hot-reloads `glass.hlsl` from next to the exe). Without hot reload
every tweak is a rebuild.

**Solution — steps.**

1. Watch the `.wgsl` files with the `notify` crate, or poll the file modification time each frame.
2. On a change: read the file, parse and validate it with `naga`, and only then rebuild the pipeline.
3. On a compile error: keep the last good pipeline and log the error.
4. Ignore temporary files (names ending in `~` or `.tmp`) and wait for the write to finish before reloading.
5. Gate it behind a debug flag or environment variable so release builds do not watch files.
6. Use the same mechanism for the config file, as BubuOS does with `glass.hlsl`.

**Sources.**
- https://wgmath.rs/docs/user_guides/wgcore/hot_reloading/
- https://docs.rs/comfy-wgpu/latest/src/comfy_wgpu/hot_reload.rs.html
- https://docs.rs/egui-shader-layers/latest/src/egui_shader_layers/hot.rs.html

---

## 14. Licensing

**What goes wrong.** The sources Bilva studies are a mix of MIT, GPL and
proprietary. Copying a file from the wrong one poisons an Apache-2.0 repo.

**Solution — steps.**

1. Create a `NOTICE` file at the repo root.
2. On every borrowed file, add an entry: source repo, file path, licence, date.
3. Never copy from: Rainmeter, Lively, TranslucentTB, ModernFlyouts (GPL); Themia, Nimi Places, 8GadgetPack (proprietary); FancyWM (PolyForm Perimeter — not open source); Open-Shell's `StartMenu.cpp` (its header says "confidential … not for disclosure or distribution" despite the MIT repo licence).
4. Reimplement the ideas instead, and keep a note of what was learned from where (FINDINGS/).
5. Before a release, grep the tree for copied code and check each file's origin.
6. Ship the DejaVu font licence alongside the font.

**Sources.** FINDINGS/README.md (the licence column), FINDINGS/*.md.

---

## 15. Distribution: unsigned binaries and Smart App Control

**What goes wrong.** BubuOS's README has to tell users "if Windows says it
protected your PC, choose More info, then Run anyway — the installer isn't
signed yet". Rainmeter has an issue about its installer not working with
Windows Smart App Control.

**Solution — steps.**

1. Sign the binary; if signing is not possible yet, put the SHA-256 on the release page and say "More info → Run anyway" in the README.
2. Ship a zip with the exe for v1 — no installer.
3. Keep a restore script for the taskbar.
4. Mention Smart App Control in the README, since it blocks unsigned installers outright.

**Sources.** FINDINGS.md §1 (BubuOS README), FINDINGS/rainmeter.md (#490).

---

## Order of attack

| # | problem | when |
|---|---|---|
| 1 | desktop slot on 24H2 | Spike A — first thing |
| 2 | present via DComp | Spike B — decides the whole GPU design |
| 3 | click-through input | Spike B, same window |
| 4 | desktop capture | Spike D |
| 5 | self-capture exclusion | Spike D (one call) |
| 6 | fullscreen detection | Phase 2 |
| 7 | Explorer restarts | Phase 2 |
| 9 | rounded corners | Phase 4 |
| 8, 10, 11 | taskbar hooking, multi-monitor, GPU cost | Phase 4–5 |
| 12, 13, 14, 15 | leaks, hot reload, licence, signing | throughout |
