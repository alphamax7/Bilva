# Rusty Hub — three unrelated repos with the same name

Studied 2026-12-31 (clone, README, source tree, key files; no issues open on any
of the three). None is on the Themia list; all three are small Rust Windows
apps worth reading for specific techniques.

| repo | what it is | licence | stars | size |
|---|---|---|---|---|
| [Leinnan/rusty_hub](https://github.com/Leinnan/rusty_hub) | Unity Hub alternative (egui) | MIT | 27 | ~9,300 lines Rust |
| [lKuroiKage/RustyHub](https://github.com/lKuroiKage/RustyHub) | dashboard for Rust apps and mods | MIT | 2 | ~6,400 lines Rust |
| [rusty-win-tools/Hub](https://github.com/rusty-win-tools/Hub) | library / installer for the "Rusty" app family | **none** | 0 | ~4,600 lines Rust |

---

## Leinnan/rusty_hub — Unity Hub alternative

egui desktop app (eframe 0.37, glow backend). Scans folders for Unity editors
and projects, imports Unity Hub's project list, creates projects from
templates, opens a project in the editor it asks for. Created Sep 2022, last
push Nov 2026 — the most mature of the three.

### Worth using in Bilva

- **Command queue** (`src/commands.rs`): widgets never mutate state; they push
  a `Command` enum onto a thread-local `VecDeque` (`ViewCmd::Refresh.schedule()`),
  and the app applies the queue once per frame. Background work hands results
  back through `src/jobs.rs` (one disk job at a time, result by channel).
  A clean answer to "who owns state in an immediate-mode UI".
- **Library crate that knows nothing about the UI** (`crates/unity-hub`):
  `unity_editor.rs`, `unity_project.rs`, `hub_import.rs`, `new_project.rs`,
  `online_templates.rs`. Everything file-system-facing lives there and is
  unit-testable without a window.
- **Headless UI tests with `egui_kittest`** (`src/tests/`, 13 snapshot PNGs in
  `tests/snapshots/`), re-recorded with `UPDATE_SNAPSHOTS=1 just snapshots`.
  The recipe: make the UI state a value, then snapshot it.
- **`justfile` as the single task list**: `validate` = fmt check + workspace
  tests + clippy `-D warnings` + `cargo check` for the Windows and Linux
  targets; `snapshots`; per-OS packaging recipes (`msi`, `app`/`dmg`,
  `linux-package`) all into `target/dist`.
- **`xtask`** generates icons and licence files; `build.rs` renders the icon
  from `assets/icon/icon.svg` via `crates/app-icon`.
- Same honesty as BubuOS: the packages are unsigned and the README says so.

### Not for Bilva

Nothing negative — it is a different domain. It is the best-written of the
three and the patterns transfer.

---

## lKuroiKage/RustyHub — dashboard for Rust apps and mods

Created 30 Dec 2026, v0.6.0 the next day. Workspace of two crates (`rustyhub`,
`rustyhub-mod`), edition 2024, eframe 0.38, `windows` 0.62, resvg, toml 0.9.
Adds your Rust apps to one window, hides their tray icons, and runs "mods" as
supervised child processes.

### Worth using in Bilva

- **Hiding tray icons** (`src/tray.rs`): removes an app's icon with
  `Shell_NotifyIconW(NIM_DELETE, …)` after finding it in
  `HKCU\Control Panel\NotifyIconSettings` (the Settings → Taskbar list:
  `ExecutablePath`, `IconGuid`, `UID`), and restores it by posting
  `RegisterWindowMessageW("TaskbarCreated")` to the app's windows — the same
  message from `PROBLEMS.md` §7. Pairs with an icon list that refreshes on a
  slow loop (every 10 s) and a 1 s scan of the process list.
- **Per-process GPU and memory** (`src/usage.rs`): PDH counter
  `\GPU Engine(*)\Utilization Percentage` via `PdhOpenQueryW` +
  `PdhAddEnglishCounterW` + `PdhGetFormattedCounterArrayW`, and
  `GetProcessMemoryInfo` with `PROCESS_MEMORY_COUNTERS_EX2`
  (`PrivateWorkingSetSize`) + `GetProcessTimes` for CPU %. Read only while the
  window is open; a thread per second. The recipe for Bilva's widget "what is
  this app using".
- **Declarative mod config** (`src/definition.rs`, `template/mod.toml`): a
  `mod.toml` declares the tile and the settings page — types `switch`, `text`,
  `choice`, `number`, `file`, `folder`, `action`, `list` (with `items`, `add`,
  `path`, `new`). RustyHub draws the settings UI from that file, so a mod
  never draws a window. Directly reusable shape for Bilva's widgets.
- **Process supervision**: each mod is its own process; if it freezes,
  RustyHub restarts it (`mod.toml` key `restart`); closing RustyHub restores
  the desktop.
- **Agent hand-off**: the `template/` folder ships `AGENTS.md` (+ `CLAUDE.md`,
  `GEMINI.md` pointers) and a button that writes one file to give a coding
  agent — a neat pattern for "make a mod with AI".
- Italian identifiers and comments throughout (`Misura`, `togli`, `processo`) —
  the code is readable but names are not English.

### Not for Bilva

The tray-icon hiding is the most fragile thing in it (it depends on the
NotifyIconSettings registry layout and on apps honouring `TaskbarCreated`), and
the UI is a single 1,800-line `window.rs`.

---

## rusty-win-tools/Hub — library for the Rusty app family

Created 29 Dec 2026. egui with its own `ui` crate (`pulse_ui`), `windows` crate
for MSIX/COM. About 115 catalog entries (`app!` macro in `src/catalog.rs`:
`name`, `title`, `settings_dir`, `detail`, `group`, `icon`), installs and
updates apps from GitHub releases, and passes files between them ("handoff").

### Worth using in Bilva

- **Install verification** (`src/packages.rs`): before installing a downloaded
  EXE it checks size, SHA-256, Windows product name, version and architecture;
  `src/handoff.rs` checks file type, folder support and batch limits. The
  pattern for Bilva's "install a theme/widget" path.
- **Catalog as a static table** (`src/catalog.rs`): ~115 `app!` entries with a
  group and a one-line description; the search filters it by keywords. Cheap
  and fast — no index needed.
- **File handoff** (`src/handoff.rs`): drop files on the window → suggests the
  compatible apps → opens them; capped at 64 items. A model for "drop a file
  on the dock".
- **Packaging**: per-user MSI + portable ZIP for x64 and ARM64, `SHA256SUMS.txt`,
  CI on both architectures, a Microsoft Store packaging folder (currently
  disabled). `store/README.md` is a full Partner Center checklist.
- **`windows` crate usage** for `FindPackagesByPackageFamily` and
  `IApplicationActivationManager` — the MSIX-launch path.

### Not for Bilva

**There is no licence file** (`licenseInfo` is null on GitHub). Treat it as
read-only reference; no code can be copied.

---

## The useful bits, in one list

1. `Shell_NotifyIcon(NIM_DELETE)` + `NotifyIconSettings` registry + a
   `TaskbarCreated` post → hide and restore tray icons (lKuroiKage).
2. PDH `\GPU Engine(*)\Utilization Percentage` + `GetProcessMemoryInfo` →
   per-app GPU/CPU/RAM (lKuroiKage).
3. A `mod.toml`-style declarative settings schema that draws the UI (lKuroiKage).
4. A command queue + one-job-at-a-time background worker for an egui UI
   (Leinnan).
5. `egui_kittest` snapshot tests for a headless UI (Leinnan).
6. SHA-256 + product-name + version + architecture checks before installing a
   downloaded EXE (rusty-win-tools).
7. A `justfile` `validate` recipe that checks fmt, tests, clippy and two other
   targets in one command (Leinnan).

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — §7 (TaskbarCreated / Explorer
restarts), §14 (licence), §15 (unsigned binaries).
