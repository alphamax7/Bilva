# FancyWM

| | |
|---|---|
| Repo | https://github.com/FancyWM/fancywm |
| Licence | **PolyForm Perimeter 1.0.1** (source-available, not OSI open source) |
| Language | C# / WPF |
| Stars | 1.3k (2026-12-31) |
| Status | active, main branch |

Read 2026-12-31: README, the source tree (309 paths), the 60 newest issues.

## What it is

A dynamic tiling window manager for Windows 10/11: windows flow into vertical, horizontal and stacked panels; keyboard-driven; no config files needed.

## Worth using in Bilva

- **The layout model** (`FancyWM.Layouts/`): `Tiling/DesktopTree.cs`, `SplitPanelNode.cs`, `StackPanelNode.cs`, `GridLikeNode.cs`, `WindowNode.cs`, `PlaceholderNode.cs`, plus `Flex.cs`, `GridLayout.cs`, `RatioLayout.cs`, `Partition.cs`, `ILayoutFunction.cs`. A tree of panels with ratio-based partitioning — the data structure for Bilva's tiling.
- **Testable layout math**: `FancyWM.Layouts.Tests/` and `FancyWM.Tests/` with `WindowMockFactory`, `VirtualDesktopMockFactory` — the layout engine is unit-tested with mocked windows, no real desktop needed. Worth copying as a testing approach.
- **Input layer**: `Utilities/LowLevelKeyboardHook.cs`, `LowLevelMouseHook.cs`, `TilingWorkspace.cs`, `MultiDisplayTilingService.cs` — how a window manager listens for keys and tracks windows across monitors.
- **The ThemeEngine**: a CSS-like stylesheet parsed into WPF resources (`StyledDocument.cs`, `CssValueConverter`, `Wpf/*Converters`) — a small theme system worth studying for Bilva's glass theme.
- **The overlay** (`Controls/TilingOverlay.xaml`, `NonHitTestableTilingOverlay.xaml`) — draw a non-interactive hint layer on top of everything; Bilva's snap-zone preview would be the same.

## Issues read (what breaks)

- #447, #482, #488, #477 — `COMException` retrieving the virtual desktop COM class (`CLSID {C2F03A33-21F5-47FA-B4BB-156362A2F239}`): the Virtual Desktop API is per-Windows-build and fails on some.
- #443, #489 — "Windows Explorer just crashed and this caused the virtual desktop service to fail".
- #452 — a Windows setting ("Window docking") gets disabled as a side effect.
- #445 — display order does not match Windows Display Settings.
- #505, #486, #485 — `InvalidOperationException: Sequence contains no elements` (repeated).
- #483 — feature request: export settings / external config file; #484 — stack panel rules.

## Licence note

**PolyForm Perimeter 1.0.1 is not an open-source licence**: it forbids distributing software that competes with it. Bilva must not copy code from this repository. The layout tree design and the test structure are ideas only.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — PROBLEMS.md §10 (multi-monitor) and §14 (licence).
