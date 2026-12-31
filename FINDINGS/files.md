# Files

| | |
|---|---|
| Repo | https://github.com/files-community/Files |
| Licence | MIT (`LICENSE-MIT`) + MPL (`LICENSE-MPL`) |
| Language | C# / WinUI 3 |
| Stars | 47.6k (2026-12-31) |
| Status | active, main branch |

Read 2026-12-31: README, the source tree (2,757 paths), the 60 newest issues.

## What it is

A modern Windows file manager: tabs, column view, tags, dual-pane, Git integration, archives (7z), cloud drives, a sidebar, an info pane, a shelf for drag-and-drop.

## Worth using in Bilva

- **The Actions pattern** (`src/Files.App/Actions/`): every command is an `IAction` / `IToggleAction` grouped by area — `FileSystem`, `Display`, `Navigation`, `Open`, `Sidebar`, `Show`, `Start`, `Shelf`, `Git`, `Global`. Commands are objects with enabled-state and label, so menus, toolbars and shortcuts are all generated from one list. The right architecture for Bilva's shell commands.
- **App.Server.cs** — the app runs a small local server process; the UI and the file operations are separated.
- **Background tasks project** (`src/Files.App.BackgroundTasks`) — long operations (search index, cloud sync) live outside the window.
- **Feature list to match, in order**: tabs → columns → tags → dual-pane → archives → Git → cloud.
- **`src/Files.App.Controls`** — custom WinUI controls worth reading as a spec (tab bar, breadcrumb, sidebar, shelf).

## Issues read (what breaks)

The issue list is a checklist of file-manager edge cases Bilva should decide on up front:

- #19372 — search does not find text inside Windows-indexed files (works in Explorer).
- #19459 — a folder appears empty when most of its first 200 items are images.
- #19431 — undoing a copy that includes a folder with files deletes the **wrong** items.
- #19376 — ZIP archives open internally instead of the user's default app (legacy `UserChoice` lookup).
- #19428 — "Extract" extracts to the wrong drive letter; #19403 — "Extract to" truncates the folder name.
- #19427 — folder size calculation continues after navigating away (SMB server load); #19429 — deleting a folder on a mapped SMB drive leaves it pending.
- #19426 — ARM64 crash on close: `InvalidOperationException: Failed to enqueue callback on DispatcherQueue`.
- #19486 — apps launched from the context menu do not receive focus.
- #19395 — tag search results claim to be in "Home"; #19489 — Git sync pushes after a merge conflict.

## Licence note

MIT + MPL. Code is reusable with attribution, but this is a large C#/WinUI app — Bilva would borrow the Actions architecture and the edge-case checklist, not the code.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — PROBLEMS.md §14 (licence).
