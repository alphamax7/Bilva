# Bilva — manual test list

Everything the machine has to confirm (the sandbox cannot run Win32 or wgpu).
Run from `E:\ti\Bilva` after `git pull` and `.\scripts\check.ps1`.

## 0. Build and start

- [ ] `.\scripts\check.ps1` → all green (clippy, tests, no warnings).
- [ ] `.\scripts\run.ps1` (in-shell wallpaper) starts, prints `[bilva] build N`,
      the adapter line (RTX 3050, HighPerformance), `quality Full`, the atlas
      size `512x5632`, `overlay excluded from the capture: yes`,
      `taskbar hidden`, `drawing; Ctrl+C to stop`.
- [ ] `.\scripts\run.ps1 -Static` starts the same without the wallpaper lines
      (no `[atlas] … inked`, no `[wallpaper] progman=…`).
- [ ] `.\scripts\run.ps1 -Separate` starts two processes (wallpaper host then
      shell), both stay up.
- [ ] The desktop shows: menu bar text at the top left (normal size), the
      widget card at (40, 90), the four status pills top right with labels,
      the dock at the bottom centre with app icons, no Windows taskbar.
- [ ] Ctrl+C → `[shell] Ctrl+C — leaving` → `menu bar app bar removed` →
      `taskbar shown again` → placements / dock order / widgets saved →
      `[shell] exit code 0`.
- [ ] Second start: no crash, the widget keeps its position, the dock order
      is the saved one.

## 1. Hotkeys (from a clean start, each once)

| key | expect |
|---|---|
| `Alt+Space` | quick search opens; type, ↑/↓ moves the selection, Enter opens, Esc closes |
| `Ctrl+Alt+M` | start menu opens (6 rows), arrows + Enter launches, Esc closes |
| `Ctrl+Alt+P` | settings card opens (8 rows), Enter/click steps a value and writes `bilva.toml`, right-click resets a row, Esc closes |
| `Ctrl+Alt+G` | app switcher opens, `N thumbnail(s) captured`, Enter switches, Esc closes |
| `Ctrl+Alt+O` | overview opens with thumbnails, click opens a window, Esc closes |
| `Ctrl+Alt+V` | volume flyout opens (volume %), bar follows the real volume, closes by itself |
| `Ctrl+Alt+N` | tray card opens (icons + names), Esc closes |
| `Ctrl+Alt+F` | file panel opens; `B` up, `T` new tab, `Y` next tab, `K` sort column, Esc closes |
| `Ctrl+Alt+Z` | magnifier on, moves with the pointer, off again |
| `Ctrl+Alt+L` | lock screen card with the clock, Esc closes |
| `Ctrl+Alt+Shift+S` | `screenshot.jpg written (1920x1080), clipboard: yes`, thumbnail card bottom right shows the picture for 4 s, notification appears |
| `Ctrl+Alt+A` | area selector: drag a rectangle → `screenshot-area.jpg written (WxH)`, clipboard |
| `Ctrl+Alt+W` | `screenshot-window.jpg written (WxH)` of the foreground window |
| `Ctrl+Alt+←/→/↑/↓` | the foreground window snaps to a quarter (4 of 4 registered) |
| `Ctrl+Alt+Shift+Q` | quits through the cleanup (same lines as Ctrl+C) |

- [ ] Every hotkey logs `registered` at start-up (a taken combo says
      `not available` and the screenshot key falls back through its list).
- [ ] After the sweep: no surface is left open, the shell still runs at
      ~30+ fps (`[shell] N fps` every 30 s).

## 2. Screenshots and the glass

- [ ] A full screenshot contains the shell's own glass (dock, menu bar,
      status pills, widget, open panels) — not just the desktop behind it.
- [ ] The JPEG opens in Windows Photos / a browser and looks right.
- [ ] After the shot the shell keeps running (the capture exclusion is put
      back: `overlay excluded from the capture: yes` stays true).

## 2b. The `-crx` preview

- [ ] `cd bilva-shell; cargo run --release -- -crx preview.jpg` → prints
      `[shell] -crx: wrote preview.jpg (1920x1080, N items)` and exits at once
      (no window, no taskbar change).
- [ ] `preview.jpg` shows the menu bar pill + text, the widget card, the six
      dock pills and the four status pills with their labels over a striped
      backdrop, with the glass rim bending the stripes.
- [ ] Edit `bilva.toml` (e.g. `corner_radius = 60`, `refraction_strength = 6`)
      and run `-crx` again → the preview changes accordingly.
- [ ] `-crx` with no path → `bilva-preview.jpg` in the working directory.
- [ ] `-crx start.jpg start` → the start menu card with one row per app (six)
      and the app names; `-crx settings.jpg settings` → the PC Settings card
      with its eight labelled rows; `-crx notify.jpg notify` → the
      notification card with two notes; `-crx switcher.jpg switcher` → eight
      rows with titles.
- [ ] `-crx lock.jpg lock` (full-screen card + clock), `-crx tray.jpg tray`,
      `-crx flyout.jpg flyout` (two level bars), `-crx files.jpg files` (the
      working directory's listing), `-crx search.jpg search` (field + results),
      `-crx overview.jpg overview` (8 tiles), `-crx dock.jpg dock`,
      `-crx widget.jpg widget`, `-crx status.jpg status`.
- [ ] `-crx all.jpg all` → every surface at once.
- [ ] `-crx x.jpg nonsense` → `[shell] -crx failed: unknown surface
      `nonsense` (…)` and no file.
- [ ] `-crx batch` → `[shell] -crx: wrote images/default/menu.jpg` … and
      `[shell] -crx: 60 image(s) in images`; the folder holds 4 presets
      (default, dark, light, sharp) × 15 surfaces = 60 JPEGs.
- [ ] `-crx images mydir` → the same 60 files under `mydir/`.

## 3. Config file (`bilva.toml`)

- [ ] Copy `bilva.toml.example` to `bilva.toml`; start → `[shell] config:
      bilva.toml (N widgets)`.
- [ ] Change `[glass] corner_radius` and save → `[shell] config reloaded`
      within 500 ms, the glass corners change, no restart needed.
- [ ] `[shell] dock_icon_scale = 0.9` → restart → the dock icons are bigger.
- [ ] `[shell] menu_icon_size = 32` → restart → the menu bar icon is bigger.
- [ ] `[shell] hide_taskbar = false` → restart → the Windows taskbar stays.
- [ ] `[shell] soak_ms = 2000` → restart → `[shell] soak mode: every 2000 ms`.
- [ ] A bad line (`corner_radius = abc`) → `[shell] config error: line N …`
      and the defaults are used; the shell still runs.

## 4. Soak (the day-long check)

- [ ] `$env:BILVA_SOAK_MS = "2000"` → two cycles of the ten surfaces with no
      crash (`soak: toggled start menu` … `magnifier`).
- [ ] `$env:BILVA_SOAK_MS = "10000"` and `.\scripts\run.ps1 -Static > soak.log`
      left running for a day.
- [ ] After the day: `Select-String soak.log -Pattern "CRASH|exit code"` shows
      no CRASH, `bilva-crash.txt` was not created, the log ends with a soak
      line, Ctrl+C → `exit code 0`.

## 5. Display change and Explorer restart

- [ ] Change the display resolution (or scale) once: the shell logs the new
      size (`WM_DISPLAYCHANGE`), keeps drawing (the overlay keeps its old size
      until restart — known).
- [ ] Task Manager → restart Windows Explorer: the shell logs
      `Explorer restarted — app bar re-registered`, the menu bar stays, the
      taskbar comes back (restart the shell to hide it again).

## 6. Spike H (the live wallpaper under the glass)

- [ ] In-shell mode (`run.ps1`): the dock refracts the shoreline —
      `[shell] live wallpaper 1920x1080 (Spike H)` appears, and the dock's rim
      visibly bends the waves.
- [ ] The wallpaper's frame rate line (`[wallpaper] N fps, render … ms`) is
      printed and the shell stays at 30+ fps.

## 7. Things that should not happen

- [ ] No `[shell] CRASH …` line and no `bilva-crash.txt`.
- [ ] No `PANIC` line.
- [ ] The taskbar comes back after Ctrl+C / Ctrl+Alt+Shift+Q.
- [ ] A window dragged over the dock stays visible (the glass is on top; that
      is the chosen behaviour).
- [ ] No console spam: with no `-Trace`, the log is startup lines + user
      actions + the 30-second fps line only.

## 8. The README GIF (open TODO item)

- [ ] Start the shell in the in-shell mode: `.\scripts\run.ps1` (the wallpaper
      is hosted in the shell — the dock refracts the shoreline).
- [ ] Open a few surfaces so the clip shows what the shell does: start menu
      (`Ctrl+Alt+M`), quick search (`Alt+Space`), app switcher (`Ctrl+Alt+G`),
      PC Settings (`Ctrl+Alt+P`), then close them.
- [ ] Record 6–10 s of the desktop with the shell running: `Win+G` (Game Bar),
      or ShareX / ScreenToGif for a direct GIF.
- [ ] Keep it small: 1280×720, 12–15 fps, ~8 s, under ~5 MB.
- [ ] Save it as `demo.gif` in the repository root and add, under the README
      status block: `![Bilva — the glass shell over the live wallpaper](demo.gif)`
- [ ] Check the GIF shows the dock bending the waves and at least one panel
      opening (that is what the item asks for).
