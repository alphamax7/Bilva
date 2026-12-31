# Rainmeter

| | |
|---|---|
| Repo | https://github.com/rainmeter/rainmeter |
| Licence | GPL-2.0 |
| Language | C++ (Direct2D) |
| Stars | 6.3k (2026-12-31) |
| Status | active, master branch, 5.0 in RC |

Read 2026-12-31: README, the source tree (1,340 paths), the 60 newest issues sorted by comment count.

## What it is

The classic desktop widget engine: a skin is an INI file with sections; each section is a **measure** (a data source: time, CPU, registry, WebParser, UsageMonitor…) or a **meter** (a drawing: text, image, bar, line, shape…), tied together by variables and **bangs** (`!SetOption`, `!ZPos`, `!WriteKeyValue`). LuaJIT scripting for logic.

## Worth using in Bilva

- **The measure/meter split.** `Library/Measure.cpp` + `Library/Meter*.cpp`: a widget is a data source plus a view, and one source can feed many views. Bilva's widgets (clock, battery, music) should be modelled the same way.
- **Skin window flags** (`Library/Skin.cpp`, 6,400 lines): `WS_EX_LAYERED | WS_EX_TOOLWINDOW`, click-through toggled by `WS_EX_TRANSPARENT`, z-order by `SetWindowPos` with `HWND_BOTTOM` / `HWND_TOPMOST`, plus a `GetBackmostTopWindow()` helper to sit "on the desktop" without going under the icons. A worked reference for a widget window.
- **The bang command system** (`Library/CommandHandler.cpp`): a text command channel that can drive the whole app (`!ZPos`, `!Move`, `!SetOption`…). A cheap, scriptable automation surface for Bilva's shell.
- **GameMode** (`Library/GameMode.cpp`): pause skin updates while a fullscreen game runs — the same rule Bilva needs.
- **ImageCache** (`Library/ImageCache.cpp`) and the async task pool (`AsyncTask.cpp`) — a 10-year-old answer to "don't decode the same PNG twice".
- **ConfigParser** with a name registry (`IniNameRegistry.cpp`) — fast INI reading at scale (thousands of skins).
- Skin packages (`.rmskin`) and the Manage dialog (`DialogManage.cpp`) — a template for installing third-party content.

## Issues read (what breaks)

- #504 — alt-tabbing on Windows 11 stops skins from updating (5.0 RC1, not in 4.5.28); also triggered by some screen recorders. A redraw bug caused by DWM composition.
- #441 — skin positions stay clamped after a display topology change: a monitor that was off at start comes back and the skins do not return.
- #496 — skins fail to auto-adapt across display resolutions.
- #534 — memory leak in `Meter=Image` when `ImageName`/`ImageCrop` changes dynamically (5.0.1–5.0.3).
- #438 — UAC popup on Windows start; #490 — installer vs. Smart App Control (SAC blocks unsigned installers).
- #521 — the "manage" dialog pops up repeatedly; #429 — Registry measure crashes the app.
- #513 — `!WriteKeyValue` writes multi-line values as raw line breaks, corrupting the INI.
- #503 — raw mouse input events are not disabled correctly.

## Licence note

GPL-2.0. **Ideas only — no code can go into Apache-2.0 Bilva.** The file format and the measure/meter concept are not copyrightable; the implementation is.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — PROBLEMS.md §10 (display topology) and §14 (licence).
