# Microsoft PowerToys

| | |
|---|---|
| Repo | https://github.com/microsoft/PowerToys |
| Licence | MIT |
| Language | C++ / C# / WinUI 3 |
| Stars | 143k (2026-12-31) |
| Status | active, main branch |

Read 2026-12-31: README, the full source tree (11,824 paths), the 60 newest issues sorted by comment count.

## What it is

Microsoft's own toolbox, 30+ utilities in one installer. Relevant modules: `fancyzones`, `launcher` (PowerToys Run), `cmdpal` (Command Palette), `alwaysontop`, `awake`, `colorPicker`, `keyboardmanager`, `powerrename`, `mouseutils` (Mouse Jump, Mouse Highlighter, Mouse Without Borders), `peek`, `previewpane`, `powerdisplay`, `poweraccent`, `shortcutguide`, `workspaces`, `cropandlock`, `grabandmove`, `altwindowcycle`, `newplus`, `filelocksmith`, `measuretool`, `zoomit`, `advancedpaste`, `powerocr`, `imageresizer`, `hosts`, `environmentvariables`, `registrypreview`, `cmdNotFound`.

## Worth using in Bilva

- **FancyZones layout model** (`FancyZonesLib/FancyZonesDataTypes.h`) — the exact data model for snap zones: `ZoneSetLayoutType { Blank, Focus, Columns, Rows, Grid, PriorityGrid, Custom }`, `CustomLayoutType { Grid, Canvas }`, `CanvasLayoutInfo { vector<Rect> zones; sensitivityRadius }`, `GridLayoutInfo { rows, columns, rowsPercents, columnsPercents, cellChildMap, showSpacing, spacing, sensitivityRadius }`. A ready-made schema for Bilva's tiling, JSON-serialisable.
- **Zone assignment stored on the window itself** (`FancyZonesWindowProperties.cpp` sets a property on the HWND) so the assignment survives an app restart without a database.
- **Hooks for drag-snap**: `GenericKeyHook.h`, `MouseButtonsHook.cpp`, `KeyboardInput.cpp`, `DraggingState.cpp` — the event set that makes "drag a window to the edge and it snaps" work.
- **Module isolation**: every utility is its own `src/modules/<name>` with its own settings page, so a crash in one does not take the rest down. Bilva's shell features should be split the same way.
- **Always On Top** (`alwaysontop`) is a ~200-line example of toggling `HWND_TOPMOST` and drawing a border overlay — the smallest useful shell feature.
- **PowerToys Run plugin contract** (`Community.PowerToys.Run.Plugin.*`) — a launcher whose actions are plugins with a scoring query interface. Bilva's quick search can copy the scoring model.
- **Command Palette** (`cmdpal`) is the newer launcher: extensions, adaptive cards, a dock.

## Issues read (what breaks)

- #53229 — Workspaces fail to launch when UAC is disabled (`EnableLUA=0`): "Cannot create a non-elevated worker". A reminder that any feature that launches apps as the user needs a plan for UAC-off machines.
- #53200 — .NET-based modules crash at startup on Windows 10 19045 after an upgrade (`coreclr.dll`, exception 0x80131506) — the runtime, not the module.
- #53194 — CmdPal Performance Monitor updates charts while hidden: a widget must stop working when nobody can see it. Directly relevant to Bilva's widgets.
- #53184 — request for a "window stacker / layer container"; #53302 — request for an agenda flyout on the taskbar. Both are ideas Bilva could take.
- #53175 — PowerRename shell extension returns E_FAIL even when it succeeds: shell-extension error codes are not reliable.
- Most remaining recent issues are localization and documentation nits.

## Licence note

MIT — code can be reused with attribution. The Windows-specific parts are C++/WinRT and WinUI 3; a Rust port is a rewrite, not a copy.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — PROBLEMS.md §6 (fullscreen detection) and §14 (licence).
