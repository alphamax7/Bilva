# Bilva — problems and solutions

Compiled 2026-12-31 from the findings in this repo (FINDINGS.md, FINDINGS/) and
from the public sources linked under each problem. Each entry says what goes
wrong, why Bilva will hit it, the fix, and where the fix is documented or
already implemented.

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
parented into Progman is clipped or invisible. ascii_wave's 7-step sequence is
a Windows 10 recipe; on 24H2 it needs the new branch.

**Fix.**
- Detect the raised desktop: `GetWindowLong(progman, GWL_EXSTYLE) & WS_EX_NOREDIRECTIONBITMAP`.
- Raised: create your own `WS_EX_LAYERED` child of Progman, z-ordered directly
  below `SHELLDLL_DefView` and above the WorkerW child, and call
  `SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA)` (alpha 255) so DXGI can
  present to it without the GDI path.
- Classic: keep the `0x052C` + top-level WorkerW enumeration.
- Handle both layouts in one function; never assume `FindWindowEx(NULL, …)`
  finds the wallpaper.
- Re-check the slot on `WM_DISPLAYCHANGE` and when Explorer restarts (see 7).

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

---

## 2. Getting pixels to the wallpaper window at more than 24 fps

**What goes wrong.** ascii_wave renders, reads the frame back to the CPU
(8 MB), and blits it with `StretchDIBits` — about 24 fps. Bilva wants a live
wallpaper plus a glass layer; a CPU readback per frame will not do.

**Fix.** Present through **DirectComposition** instead: create a swap chain
with `CreateSwapChainForComposition` (premultiplied alpha, flip-sequential) and
bind it to an `IDCompositionVisual` set as the content of a visual in the
window's DComp target. wgpu's DX12 backend does this itself now:

- `wgpu::Dx12SwapchainKind::DxgiFromVisual` makes a DComp swap chain from the
  window HWND automatically; `SurfaceTargetUnsafe::CompositionVisual` lets you
  pass your own visual if you manage the tree.
- The window then needs `WS_EX_NOREDIRECTIONBITMAP` (no GDI surface) — the
  combination used by every modern overlay.
- Caveats: `CreateSwapChainForComposition` only supports flip-sequential and
  `DXGI_SCALING_STRETCH`; a HWND swap chain cannot give per-pixel alpha, which
  is why DComp is required for the transparent glass layer.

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

**Fix.** Two workable designs, pick one per layer:
- **One window per interactive element** (a dock icon, a widget), each exactly
  the size of the element, with `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST |
  WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` plus `WS_EX_LAYERED | WS_EX_TRANSPARENT`
  only on the non-interactive parts. This is what the klip overlay does.
- **A window region** (`SetWindowRgn`) to cut the click-through holes — the
  region clips drawing and input together, so anything drawn is also clickable.
- For a click-through panel keep `WS_EX_LAYERED | WS_EX_TRANSPARENT` and set
  `SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA)` — the alpha-255 layered
  bit is what makes `WS_EX_TRANSPARENT` work across processes.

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

**Fix.**
- `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` before creating any
  device; set it on capture threads too.
- `DuplicateOutput1` with `{R16G16B16A16_FLOAT, B8G8R8A8_UNORM}`; do your own
  HDR→SDR tone map in a shader if needed (DXGI's built-in conversion is poor).
- Recreate the duplicator on `ACCESS_LOST` and on `WM_DISPLAYCHANGE`.
- Use the dirty rects (`GetFrameDirtyRects`) and move rects
  (`GetFrameMoveRects`) so the glass only re-shades what changed.
- If per-window capture is ever needed, `Windows.Graphics.Capture` can capture
  one HWND without occlusion — but it draws a yellow border, needs a picker or
  `IGraphicsCaptureItemInterop` (Win10 1903+), and cannot capture exclusive
  fullscreen.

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

**Fix.** `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)` on every
top-level Bilva window (Windows 10 2004+, build 19041+). On older builds the
same call behaves as `WDA_MONITOR`, which shows a **black rectangle** in the
capture instead of nothing — so check the build. Only the owning process can
exclude its own top-level window; it works while DWM is composing.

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

**Fix.**
- `SHQueryUserNotificationState()` → `QUNS_RUNNING_D3D_FULL_SCREEN`,
  `QUNS_PRESENTATION_MODE`, `QUNS_BUSY`, `QUNS_NOT_PRESENT` (locked /
  screensaver).
- Split the guard: treat `QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE`
  as "really fullscreen" and `QUNS_BUSY` as a separate, optional heuristic —
  that is exactly what PowerToys' CmdPal PR did (and it polls every 2 s).
- Add the geometric check as a fallback: foreground window rectangle equals the
  monitor rectangle and the window has no `WS_THICKFRAME`/`WS_DLGFRAME`/
  `WS_EX_WINDOWEDGE`/`WS_EX_TOOLWINDOW` (Chromium's `IsFullScreenWindowMode`).
- Also pause on `WM_SETTINGCHANGE`, session lock, and remote desktop sessions
  (Lively's `Playback.cs` does all of these).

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

**Fix.**
- Listen for the registered **`TaskbarCreated`** broadcast message
  (`RegisterWindowMessage("TaskbarCreated")`) and re-add tray icons and
  re-attach hooks when it arrives. On Windows 10 it is also broadcast when the
  primary display DPI changes.
- Hook `EVENT_OBJECT_DESTROY` on the WorkerW and re-run the slotting (Lively).
- Retry with a deadline instead of failing once (Open-Shell retries the Start
  button hook for up to a minute, 120 iterations of 1 s).
- Run a tiny **watchdog process** that restarts the main process and restores
  the taskbar if Bilva is the one replacing it (BubuOS and Lively both ship one).
- The z-order watchdog (ascii_wave re-applies the z-order every second) is the
  cheap version of the same idea.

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

**Fix.**
- Prefer **not** replacing the taskbar in the first version; a dock (BubuOS) and
  a menu bar are independent windows and do not touch Explorer.
- If a taskbar effect is added: keep the injected DLL tiny, forward with
  `SendMessageTimeout(..., SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT, 100 ms)`
  so a frozen Bilva cannot freeze Explorer, and fall back to "no effect" on
  failure.
- Feature-detect by build number and test per Windows build; treat every
  Windows update as a regression risk.
- For Bilva's **own** windows, use the supported DWM attributes instead of
  custom drawing: `DWMWA_WINDOW_CORNER_PREFERENCE` for corners (see 9).

**Sources.**
- TranslucentTB's detour and the "avoid freezing Explorer" comment:
  https://github.com/TranslucentTB/TranslucentTB/blob/release/ExplorerHooks/swcadetour.cpp
- Its issue tracker (search "not working" by build):
  https://github.com/TranslucentTB/TranslucentTB/issues
- The archived ModernFlyouts tracker:
  https://github.com/ModernFlyouts-Community/ModernFlyouts/issues

---

## 9. Rounded corners on other apps' windows

**What goes wrong.** BubuOS draws the corner cut and a lit edge itself in
`PSFrame`. That is a lot of code and a lot of per-window tracking, for
something Windows 11 now does natively.

**Fix.** Call `DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, ...)`
with `DWMWCP_ROUND` (8 px) or `DWMWCP_ROUNDSMALL` (4 px) on Windows 11 build
22000+. It is a hint, and apps with per-pixel alpha layering or window regions
cannot be rounded at all. Only the same privilege level can change another
app's window.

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

**Fix.**
- One window and one capture per output, enumerated with `EnumDisplayMonitors`.
- `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` at startup — also
  required for `DuplicateOutput1` (see 4).
- Listen to `WM_DISPLAYCHANGE` and re-enumerate; never cache a monitor handle
  across a topology change.
- Taskbar per monitor is a different class: `Shell_TrayWnd` for the primary and
  `Shell_SecondaryTrayWnd` for the others (TaskbarX).
- Store window positions per monitor and restore them when a monitor returns.

**Sources.**
- Lively's issues: https://github.com/lively-community/lively/issues
- Rainmeter's issues: https://github.com/rainmeter/rainmeter/issues
- TaskbarX's issues: https://github.com/ChrisAnd1998/TaskbarX/issues

---

## 11. GPU cost and battery on integrated graphics

**What goes wrong.** Two GPU workloads (wallpaper compute + capture + glass) on
a laptop iGPU. BubuOS already ships a lighter shader for iGPUs and only redraws
changed regions; Lively pauses playback by policy.

**Fix.**
- Pause both layers when fullscreen or locked (see 6).
- Only re-shade the dirty rects the capture reports.
- Ship the 8-tap "performance mode" of the glass shader (it exists in
  `glass.hlsl` as `uK.w`) and pick it automatically.
- Drop the wallpaper to half resolution on battery / on iGPUs.

**Sources.** FINDINGS.md §1 (glass.hlsl performance mode), FINDINGS/lively.md
(pause policy), FINDINGS/translucenttb.md.

---

## 12. Memory and disk leaks from a web-view host

**What goes wrong.** Lively's WebView2 wallpapers left 1,073 temporary profiles
and 10.3 GiB after repeated display reconnects, plus constant SSD read/write.

**Fix.** Do not host wallpapers in a WebView2/CEF process: Bilva renders with
wgpu. If a web view is ever added (a widget using HTML), use one shared user
data folder, cap its size, and clean up on exit.

**Sources.**
- Lively #3368: https://github.com/lively-community/lively/issues/3368
- Lively #3361: https://github.com/lively-community/lively/issues/3361

---

## 13. Shader development loop

**What goes wrong.** The glass shader is the most-tuned file in the project
(BubuOS hot-reloads `glass.hlsl` from next to the exe). Without hot reload
every tweak is a rebuild.

**Fix.** Watch the `.wgsl` files with the `notify` crate (or poll mtime), parse
and validate with `naga` before swapping the pipeline, and keep the last good
pipeline on a compile error. Several small crates do exactly this.

**Sources.**
- https://wgmath.rs/docs/user_guides/wgcore/hot_reloading/
- https://docs.rs/comfy-wgpu/latest/src/comfy_wgpu/hot_reload.rs.html
- https://docs.rs/egui-shader-layers/latest/src/egui_shader_layers/hot.rs.html

---

## 14. Licensing

**What goes wrong.** The sources Bilva studies are a mix of MIT, GPL and
proprietary. Copying a file from the wrong one poisons an Apache-2.0 repo.

**Fix.**
- Never copy from: Rainmeter, Lively, TranslucentTB, ModernFlyouts (GPL);
  Themia, Nimi Places, 8GadgetPack (proprietary); FancyWM (PolyForm Perimeter —
  not open source); Open-Shell's `StartMenu.cpp` (the file header says
  "confidential … not for disclosure or distribution" despite the MIT repo
  licence).
- Copy with attribution: BubuOS shader, ascii_wave, PowerToys, TaskbarX,
  Files — and keep a `NOTICE` file.
- Add a `NOTICE` entry the moment a file is borrowed.

**Sources.** FINDINGS/README.md (the licence column), FINDINGS/*.md.

---

## 15. Distribution: unsigned binaries and Smart App Control

**What goes wrong.** BubuOS's README has to tell users "if Windows says it
protected your PC, choose More info, then Run anyway — the installer isn't
signed yet". Rainmeter has an issue about its installer not working with
Windows Smart App Control.

**Fix.** Sign the binary (or document the More-info path), keep the SHA-256 on
the release page, and do not depend on an installer for the first version.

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
