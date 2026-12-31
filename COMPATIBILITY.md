# Compatibility by Windows build

What is verified, on what, and what is assumed. Every "verified" row was run
by `cargo test --test windows` / `spike-b` on 2026-12-31 on **Windows 11
24H2 (raised desktop)**, the only machine the project has been tested on.

| Windows build | desktop layout | status |
|---|---|---|
| 11 24H2+ (build 26100, the test machine) | raised: Progman has `WS_EX_NOREDIRECTIONBITMAP`, DefView is a child of Progman, the wallpaper WorkerW is a child of Progman | **verified** — slot recipe, DComp presentation, capture, exclusion, click-through, DWM corners; the wallpaper host (~35 fps) and the glass shell both run |
| 11 22000–23H2 | classic: top-level WorkerW sibling after the DefView owner | **untested** — the classic branch of `slot::desktop_kind` / `window::find_wallpaper_host` is written and unit-tested, never run on a real machine |
| 10 2004–22H2 (19041+) | classic | **untested** — `WDA_EXCLUDEFROMCAPTURE` needs 19041; everything else should behave as the classic branch |
| 10 before 19041 | classic | **not supported** — `SetWindowDisplayAffinity` only has `WDA_MONITOR` there, which paints a black box into the capture |

## What each feature needs

| feature | API | needs |
|---|---|---|
| the wallpaper slot | `Progman` + `0x052C` + `SHELLDLL_DefView` | undocumented, both layouts handled by `slot::desktop_kind` |
| the slot, raised | `WS_EX_NOREDIRECTIONBITMAP` on Progman | Windows 11 24H2 (build 26100) |
| presentation | `Dx12SwapchainKind::DxgiFromVisual` (wgpu 31) | Windows 10 1809+ for DirectComposition; verified on 24H2 |
| capture | `IDXGIOutput5::DuplicateOutput1` | Windows 10 1803+ (the 1.5 interface); needs per-monitor DPI v2 on the calling thread |
| exclude own window | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` | Windows 10 2004 (19041) |
| click-through | `WS_EX_TRANSPARENT` + `WS_EX_LAYERED` (+ `WS_EX_NOREDIRECTIONBITMAP`) | verified on 24H2, same-thread and cross-process, plain and DComp windows |
| rounded corners on other apps | `DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE)` | Windows 11 (22000) |
| fullscreen pause | `SHQueryUserNotificationState` | all supported builds; `QUNS_BUSY` is the noisy one |
| DPI | `SetProcessDpiAwarenessContext(-4)` (per-monitor v2) | Windows 10 1703+ |

## What the shell-hook tools' issue trackers say

From `FINDINGS/`: taskbar hooks (`SetWindowCompositionAttribute`, the XAML
taskbar appearance provider) break on nearly every Windows feature update —
TranslucentTB's tracker has "taskbar stays opaque on build N" reports for
26H1, 26H2 and 26320.x; ModernFlyouts is archived after five "not working
after 24H2" reports; Open-Shell crashes Explorer on the latest build;
FancyWM's virtual-desktop COM class fails.

Bilva avoids the taskbar hooks entirely (PROBLEMS.md §8: do not replace the
taskbar in v1), so the fragile surface is only the desktop slot and the
capture — both of which are in the table above.

## To extend this matrix

1. On the build: `cargo test --test windows -- --test-threads=1` and
   `cd spike-b && cargo run --release`.
2. Record the Progman extended style printed by
   `the_desktop_is_progman_and_defview` (bit `0x00200000` = raised).
3. Add a row above with the results; a failure names the call in the output.
