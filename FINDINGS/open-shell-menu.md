# Open-Shell

| | |
|---|---|
| Repo | https://github.com/Open-Shell/Open-Shell-Menu |
| Licence | MIT (see caveat) |
| Language | C++ |
| Stars | 9.6k (2026-12-31) |
| Status | active, master branch |

Read 2026-12-31: README, the source tree (1,301 paths), `Src/StartMenu/StartMenu.cpp`, the 60 newest issues.

## What it is

The Classic Shell successor: a Windows 7-style Start menu for Windows 10/11 — nested folders, classic shutdown options, skinnable, keyboard-first, with its own search.

## Worth using in Bilva

- **The hook shape** (`Src/StartMenu/StartMenu.cpp`): `SetWindowsHookEx` with `StartMenuDLL.dll` injected into Explorer; it finds the Progman window and the Start button and retries for up to a minute (`for (int i = 0; i < 120; i++)`), with four hook modes — `HOOK_NONE` (run as a separate exe), `HOOK_NORMAL`, `HOOK_STARTUP`, `HOOK_STARTUP2` (secondary desktops). Retrying with a deadline is the practical answer to "Explorer was not ready yet".
- **The menu is drawn by the DLL** (`StartMenuDLL/`): `MenuContainer.cpp`, `MenuPaint.cpp`, `ItemManager.cpp`, `ProgramsTree.cpp`, `JumpLists.cpp`, `MenuCommands.cpp`, `Accessibility.cpp`, `DragDrop.cpp`. A complete, old-school, self-drawn Start menu — a reference for what a Start replacement must cover (jump lists, drag and drop, accessibility, keyboard).
- **Metro colour presets** (`Src/StartMenu/MetroColors/win10_blue.txt` …) — colour tables per Windows version and accent.
- **The settings surface**: a small COM-driven settings UI, skins in `Src/Skins`, and a localisation system.
- A separate `ClassicExplorer` and `ClassicIE` in the same repo — same injection technique applied to the file explorer.

## Issues read (what breaks)

- #2509 — "Open-Shell crashes explorer on the latest Windows 11 build"; #2539 — a 4.4.201 regression: blank File Explorer pane, broken context menus, repeated `explorer.exe` errors.
- #2567 — dragging a Start-menu folder onto an existing folder hangs Explorer at the Replace prompt: the file operation runs nested inside `DoDragDrop` on the taskbar thread.
- #2571 — taskbar opacity settings are not restored after an Explorer restart.
- #2540 — Explorer toolbar does not disappear.
- #2593 — custom Start button and taskbar textures do not scale with DPI (too small on 2K/4K); #2507 — precise Start button positioning by resolution.
- #2510 — Microsoft Office submenu limited to 10 items; #2519 — search auto-complete is case sensitive.

## Licence note

The repository LICENSE is MIT, **but the header of `Src/StartMenu/StartMenu.cpp` reads "Confidential information of Ivo Beltchev. Not for disclosure or distribution without prior written consent from the author"**. Treat the code as do-not-copy; the design and the retry/hook pattern are safe to reimplement.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — PROBLEMS.md §7 (Explorer restarts) and §14 (licence).
