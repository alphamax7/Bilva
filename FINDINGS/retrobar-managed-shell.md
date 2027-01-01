# RetroBar + ManagedShell

| | |
|---|---|
| Repo | https://github.com/dremin/RetroBar · https://github.com/cairoshell/ManagedShell |
| Licence | **Apache-2.0** (both) |
| Language | C# / WPF (.NET) |
| Stars | 4,540 · 428 (2027-01-01) |
| Status | active — RetroBar pushed 2026-12-31, ManagedShell 2026-12-28 |

Read 2027-01-01: READMEs, the source trees (RetroBar 213 paths, ManagedShell
~170 paths), the tray, tasks and AppBar sources.

> The list this came from links `pmprog/RetroBar` — that is a **fork** with
> 0 stars. The maintained repo is **dremin/RetroBar** (formerly
> xanderfrangos/RetroBar).

## What it is

RetroBar is a working **taskbar replacement** (Windows 95 → Vista look) built
on **ManagedShell**, a reusable C# library for shell replacements: tray,
task list, app bars, shell folders, UWP interop. Both are Apache-2.0, the same
licence as Bilva, so code can be reused with attribution.

## Worth using in Bilva

- **Tray — how a shell enumerates notification-area icons without injecting.**
  `WindowsTray/ExplorerTrayService.cs` uses the `ITrayNotify` COM interface
  (`TrayNotify`) to list the icons, and **temporarily turns the auto-tray
  ("hidden icons") setting off** with `SetAutoTrayEnabled(false)`, reads the
  items, then turns it back on — otherwise the hidden icons are not returned.
  `WindowsTray/NotificationArea.cs` keeps the well-known system-icon GUIDs
  (`7820ae73-…` volume, `…74` network, `…75` power, `…76` health, `…77`
  location, `…78` hardware, `…81` update, `…82` microphone, `…83` meet-now) and
  a `DEFAULT_PINNED` list.
- **`ShellServiceObject.cs`** — starts the `SysTrayObject` through
  `CGID_SHELLSERVICEOBJECT` (`{000214D2-0000-0000-C000-000000000046}`) with
  `IOleCommandTarget::Exec`; only meaningful when the app runs **as the shell**
  (`IsAppRunningAsShell`).
- **Task list** (`WindowsTasks/Tasks.cs`, `TasksService.cs`,
  `ApplicationWindow.cs`): a `ListCollectionView` with **live filtering on
  `HMonitor` and `ShowInTaskbar` and live grouping on `Category`** — a clean
  model for "which window appears on which monitor's task list", plus an
  `ITaskCategoryProvider` hook for custom grouping.
- **AppBar** (`AppBar/AppBarManager.cs`, `AppBarWindow.cs`, `AppBarScreen.cs`):
  a full `SHAppBarMessage` implementation on top of the newer
  `APPBARMSGDATAV3` callback (`ABM_GETTASKBARPOS` is handled, the rest goes to
  the default handler), with `AutoHideBars` and `OverlappingBars` lists, and
  `AppBarWindow` as the base class every taskbar inherits (RetroBar's
  `Taskbar : AppBarWindow`, built from `AppBarScreen`, `AppBarEdge`,
  `AppBarMode`). This is the reference for Bilva's open **`SHAppBarMessage`**
  item.
- **Full-screen detection** (`AppBar/FullScreenHelper.cs`): on Windows 8+ it
  does **not poll** — it subscribes to `TasksService.FullScreenChanged`,
  `MonitorChanged`, `DesktopActivated`, `WindowActivated`; the 100 ms timer
  path only exists for Windows 7. Bilva's pause logic (PROBLEMS.md §6) is the
  same problem.
- **UWP interop** (`ManagedShell.UWPInterop/Interfaces/`):
  `ITrayBatteryFlyoutExperienceManager`, `ITrayClockFlyoutExperienceManager`,
  `ITrayMtcUvcFlyoutExperienceManager` — the COM entry points a shell uses to
  host the Windows 11 system flyouts (battery, clock, media/volume).

## Issues read (what breaks)

- Elevation: a non-elevated shell cannot manage elevated windows — the same
  wall PowerToys' FancyZones documents (run as administrator to zone elevated
  apps).
- Windows 11 taskbar churn: the `Shell_TrayWnd` / `Shell_SecondaryTrayWnd`
  handles are recreated on DPI and display changes — the reason ManagedShell
  re-runs its screen/AppBar setup on `WM_DISPLAYCHANGE` (`ScreenSetupReason`).
- `IsAppRunningAsShell` paths (ShellServiceObject, the tray) only work when
  the process really is the shell — the fallback path has to exist.

## Licence note

Apache-2.0 on both repos — compatible with Bilva's Apache-2.0. Reuse needs the
attribution in `NOTICE` and the Apache-2.0 licence text kept.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — §6 (full-screen detection), §7
(Explorer restarts), §8 (taskbar hooks), §10 (multi-monitor), §14 (licence).
