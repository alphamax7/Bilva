# TaskbarX

| | |
|---|---|
| Repo | https://github.com/ChrisAnd1998/TaskbarX |
| Licence | MIT |
| Language | VB.NET |
| Stars | 7.9k (2026-12-31) |
| Status | **archived** (read-only); TaskbarXI is the successor |

Read 2026-12-31: README, the source tree (66 paths), `TaskbarX/TaskbarX/TaskbarCenter.vb`, the 60 newest issues.

## What it is

Centres the Windows taskbar icons, with optional animation and per-monitor handling. It does it **without hooks or injection**: it finds the shell's taskbar windows and moves their child toolbars.

## Worth using in Bilva

- **The mechanism** (`TaskbarCenter.vb`): `EnumWindows` for `Shell_TrayWnd` and `Shell_SecondaryTrayWnd` (the primary and the per-monitor taskbars), then reposition the toolbar child windows to centre them. `FindWindow("Shell_TrayWnd", …)` as the fallback when the enumeration misses.
- **`Easings.vb`** — a small table of easing functions for the slide animation; reusable as-is (MIT) in any language.
- **`TrayLoopFix`** — a dedicated thread that corrects the tray when it re-lays out; a reminder that the taskbar re-lays out on its own schedule.
- **Event set**: `SystemEvents.DisplaySettingsChanged` and `SystemEvents.SessionSwitch` — the two events that invalidate a taskbar layout.
- **Per-monitor secondary taskbars** are a separate window class; any taskbar code must handle both.

## Issues read (what breaks)

- #1042 (24 comments) — not working on Windows 11 Pro KB5022913 (build 22621.1344); #1101 — not working on Windows 11 24H2 even with ExplorerPatcher.
- #1075 — breaks when a KVM switches the display; #1053 — no auto-refresh when a second monitor is connected.
- #1104 — icons only centre when animations are set to none.
- #1060 — "doesn't center and it keeps restarting all the time".
- #1047 — File Explorer opens when exiting fullscreen.
- #1054, #1064 — a fake TaskbarX site ranks above the real one: an archived, popular utility is a phishing magnet.

## Licence note

MIT — the easing table and the tray-window enumeration can be reused with attribution. The project is archived; the technique is simple enough to reimplement.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — PROBLEMS.md §10 (multi-monitor) and §14 (licence).
