# Bilva
- The menu bar shows the foreground app's icon (thumbnail layer 8) and its title at the top left; the Windows taskbar is hidden while the shell runs and restored on exit (`BILVA_KEEP_TASKBAR=1` leaves it alone).

A Windows desktop shell made of glass, over a wallpaper that is alive.

Bilva is two Rust binaries — `bilva-wallpaper` (the wallpaper host) and
`bilva-shell` (the glass shell) — that together draw an animated wallpaper
**behind** the desktop icons and a refractive glass UI **above** the windows.
One GPU stack (wgpu), one look.

Decided (Phase 0, 2026-12-31): **both** the wallpaper and the shell in one
process (the shell hosts the wallpaper; `-Separate` runs the two binaries
apart — see *Known limits*), **Windows 11 24H2+ only**,
**Rust + wgpu only** (no D3D11 island),
and the wallpaper is a **theme system** with the ASCII shoreline as its first
theme.

**The engine is native — Rust and wgpu on Win32. No web technology inside it:**
no WebView2, no HTML, no JavaScript, no browser process. (Lively's WebView2
host is also where its biggest leaks came from — `FINDINGS/lively.md`.) The
whole UI is drawn by wgpu.

> **Status (2027-01-02): the shell runs.** The wallpaper renders in the shell's
> own process (one event loop, one device, the RTX 3050) and puts the 7-pass
> ASCII shoreline behind the desktop icons; the glass shell draws its surfaces
> on a click-through DirectComposition window over the desktop — dock (with
> app icons, magnify, drag-reorder), menu bar with labelled status pills, the
> widget card (date, weather, music), the notification card, quick search,
> start menu, app switcher, overview, tray card, volume flyout, file panel,
> PC Settings, lock screen, magnifier, screenshots and tiling. The dock
> refracts the live wallpaper texture directly (Spike H); the rest refracts a
> captured backdrop. `-crx` renders any surface (or every surface in every
> preset) to a JPEG without starting the shell. The Win32 spikes (slot,
> capture, exclusion, click-through, DWM, DPI) pass on Windows 11; what is not
> implemented yet is listed under *Known limits*. What the program
> should be, what it borrows, what will break and
> in what order it gets built are in [`FINDINGS.md`](FINDINGS.md),
> [`FINDINGS/`](FINDINGS/README.md), [`PROBLEMS.md`](PROBLEMS.md) and
> [`TODO.md`](TODO.md).
- [`MANUAL_TESTS.md`](MANUAL_TESTS.md) — the checklist the machine has to run (hotkeys, screenshots, config, soak, display change, Spike H)

## The idea

Three layers, drawn by one program:

| layer | what it does |
|---|---|
| **wallpaper** | GPU compute passes draw an animated ASCII shoreline into a window parented under the desktop icons |
| **backdrop** | the screen is captured (Desktop Duplication) so the glass knows what is behind it |
| **glass shell** | a click-through, top-most layer where every dock, menu, widget and panel is a piece of glass that bends the wallpaper and the windows behind it |

Because the wallpaper is already a GPU texture, the glass can refract it
directly — a dock whose rim bends the waves — without going through the capture
at all.

The shell surface follows the BubuOS feature set: dock, menu bar, widgets,
quick search, notification panel, app overview, app switcher, screenshots,
per-app rounded window corners. The wider desktop-customisation feature list
(taskbar, flyouts, tiling, file manager) is the roadmap after that.

## What it borrows

Bilva is a combination of three studied sources, credited in
[`FINDINGS.md`](FINDINGS.md):

- **BubuOS** (`github.com/Hellomyfriend19/BubuOS`) — the glass shader
  (`shader/glass.hlsl`, MIT): SDF glass, exponential lens refraction, chromatic
  split, mip-chain blur, and a smooth-union merge that lets separate panes flow
  into one shape. Only the shader, the WebGL example and the HLSL→GLSL
  translator are MIT; the app source is not public.
- **ascii_wave** (`github.com/unknown-xenon-star/ascii_wave`) — the wgpu ASCII
  shoreline wallpaper and, more importantly, the measured Win32 window sequence
  that puts a layered window behind the desktop icons on Windows 11.
- **Themia's free-tools survey** — the feature checklist and the licence map of
  the free Windows customisation tools. All twelve tools on that list were read
  repo by repo (issues included) and written up in [`FINDINGS/`](FINDINGS/README.md).

## What is in this repository

| file | what it is |
|---|---|
| [`FINDINGS.md`](FINDINGS.md) | study of the three sources: what each does, what is worth borrowing, the combined architecture, risks |
| [`TODO.md`](TODO.md) | the phased plan: decide → spikes → wallpaper core → glass core → shell features → ship |
| [`FINDINGS/`](FINDINGS/README.md) | one file per tool from the Themia list: what its repo and issues say is worth using |
| [`PROBLEMS.md`](PROBLEMS.md) | the 15 problems Bilva will hit, each with ordered solution steps and its sources |
| `src/`, `tests/` | the first code: the glass shader's maths, the desktop-slot decision, the window styles and desktop-tree lookup, the pause rules and the frame grid, with tests; `tests/windows.rs` checks the Win32 side |
| `bilva-shell/` | the shell app: a click-through DirectComposition overlay drawing the glass surfaces with `bilva-glass` — `cargo run --release`. Modules: `main.rs` (the entry, constants, tests), `state.rs` (the `Shell` struct: one `SHELL.<field>` per state value), `shell.rs` (`shell_main` + the `-crx` preview), `wndprocs.rs` (window procedures, element windows, app bar), `items.rs` (item builders), `atlas.rs` (text SDF atlas), `shots.rs` (screenshots, icons, image helpers), `sources.rs` (wifi, weather, battery, volume, brightness, clock), `winrt.rs` (tray, GSMTC, notifications), `win.rs` (Win32 externs + structs), `capture.rs` (Desktop Duplication) |
| `bilva-glass/` | the glass shell layer: the WGSL glass shader on wgpu 31 — `cargo test` draws one rounded-rect glass item over a backdrop and checks the pixels |
| `bilva-wallpaper/` | the wallpaper layer: the ascii_wave 7-pass shoreline pipeline as a crate (wgpu 31) — `cargo test` renders one 1920×1080 frame, `cargo run --bin frame -- out.ppm` writes it, `cargo run --bin bilva-wallpaper` puts it on the desktop |
| `themes/example.toml` | an example theme: the glass of each surface role (`panel`, `row`, `pill`, `tile`, `menubar`, `flyout`) — see [The theme file](#the-theme-file) |
| `DISTRIBUTION.md` | what a release needs: zip, SHA-256, signing decision, Smart App Control |
| `LICENSE` | Apache-2.0 |

The code so far is the pure logic the documents pin down (glass maths, the
desktop slot, window styles, pause rules, the frame grid) plus the Windows
tests that check the Win32 side on a real desktop. Phase 0 of [`TODO.md`](TODO.md)
is the open decisions (target Windows build, GPU stack, how the wallpaper is
presented); Phase 1 is the spikes — the slot recipe, Desktop Duplication,
capture exclusion and click-through have passed on Windows 11.

## Building

The crate is a library of pure logic, plus one Windows-only test file that
calls the real Win32 API:

```sh
cargo test                   # 299 pure-logic tests, any OS (289 lib + 7 spec + 3 geometry WGSL)
cargo test --test windows    # on Windows: the slot recipe, Desktop Duplication, capture exclusion, click-through input, DWM, DPI, ...
cargo test --test windows -- --test-threads=1   # the same, one at a time (they share the desktop)
```

The Windows tests also take a lock inside the binary, so they never overlap
even when the harness runs them in parallel; `--test-threads=1` is still the
safest way to run them.

The GPU crates are their own workspaces, so the main crate never builds wgpu:

```sh
cd bilva-wallpaper && cargo test                  # one 1920x1080 frame of the shoreline
cd bilva-wallpaper && cargo run --bin frame -- out.ppm 3.0
cd bilva-wallpaper && cargo run --release --bin bilva-wallpaper   # the wallpaper on the desktop

cd bilva-glass && cargo test                      # 9 render tests: glass items, shapes, text, hot reload, config, flow.wgsl compile, the wallpaper selector

cd bilva-shell && cargo test                    # 15 unit tests: mean_of, crop_rgba, write_jpeg, glass_rects, card_rows, clock, text_sdf, ...
cd bilva-shell && cargo run --release             # the glass shell over the desktop
#   $env:BILVA_REFRESH_MS = "1000"  (PowerShell) refreshes the backdrop every second
#   .\scripts\run.ps1 -Separate      two processes (bilva-wallpaper + the shell) instead of one
#   .\scripts\run.ps1 -Static        no wallpaper host: the shell over the static desktop wallpaper
#   bilva.toml (see bilva.toml.example) sets the glass numbers; edit it while running
#   themes/<name>.toml + [shell] theme = "<name>" restyles every surface (see The theme file)
#   editing src/shaders/glass.wgsl hot-reloads the shader
#   bilva-shell -crx [out.jpg] [surface]   render a preview of the glass with the
#                                  current config to a JPEG and exit (no window,
#                                  no shell); surface = menu (default), dock,
#                                  widget, status, notify, start, settings,
#                                  switcher, lock, tray, flyout, files, search,
#                                  overview, all
#   bilva-shell --edit [surface]     (from the root: cargo run --release -p bilva-shell
#                                  -- --edit start) a window with a live preview of one surface
#                                  (menu by default) and the eight glass numbers
#                                  beside it: click a row to step the value,
#                                  right-click to reset, Left/Right cycles the
#                                  surface, Esc closes; bilva.toml is written
#   bilva-shell -crx batch [dir]           every surface in every config preset
#                                  (default, dark, light, sharp) into
#                                  dir/<preset>/<surface>.jpg (default dir images/)
#   bilva-shell --prefer-integrated   ask Windows for the built-in GPU next start

#   shell hotkeys (each prints whether it registered at start-up):
#     Alt+Space        quick search panel
#     Ctrl+Alt+O       window overview
#     Ctrl+Alt+V       volume flyout
#     Ctrl+Alt+P       PC Settings: click a row to step a glass number, written to bilva.toml
#     Ctrl+Alt+G       app switcher: the open windows from the state store; click one to switch (Ctrl+Alt+Tab is reserved by Windows)
#     Ctrl+Alt+L       lock screen: a full-screen card with the clock
#     Ctrl+Alt+Z       magnifier: a lens at the pointer (shape 5, zoom 2.5)
#     Ctrl+Alt+N       tray card: the tray icon names ITrayNotify reported
#     Ctrl+Alt+M       start menu
#     Ctrl+Alt+F       file panel (the current directory); Ctrl+Alt+B up, Ctrl+Alt+T new tab, Ctrl+Alt+Y next tab, Ctrl+Alt+K sort column
#     Ctrl+Alt+Shift+S screenshot -> screenshot.jpg  (falls back to Ctrl+Alt+S, Ctrl+Alt+PrintScreen, Ctrl+Alt+Shift+P)
#     Ctrl+Alt+A       area screenshot: drag a rectangle -> screenshot-area.jpg + clipboard
#     Ctrl+Alt+W       foreground-window screenshot -> screenshot-window.jpg
#     click the notification card / the pill: dismiss a note / element click
#     Ctrl+Alt+arrows  tile the foreground window into a 2x2 grid zone
#     Ctrl+Alt+Shift+Q quit (the escape hatch; Ctrl+Alt+Shift+X if the wallpaper host took Q)

cd spike-b && cargo run --release                 # the Spike B proof (DComp below the icons)
cd spike-b && cargo test                          # the click test on a DComp window
```

Two tests touch the desktop for a moment — the slot test parents a magenta
window behind the icons, the exclusion test shows a full-screen magenta window
— and both destroy their windows at the end. Run them on an unlocked desktop
with no fullscreen app open.

The toolchain is Rust with `wgpu` only, on Windows 11 24H2+; the first Windows
spike is Phase 1 of [`TODO.md`](TODO.md).

## Run the whole app

From the repository root, in PowerShell:

```powershell
.\scripts\run.ps1
```

For a long run, set `$env:BILVA_SOAK_MS = "2000"` before `run.ps1`: the shell
then opens and closes every surface in turn, one per tick, forever
(`[shell] soak: toggled …`), so a whole day's run exercises the frontend.

`run.ps1` bumps the `BUILD` stamp in the repository root and prints it first
(`bilva build N`); both programs print `[bilva] build N` as their first line, so
a running build can always be told apart.

`.\scripts\check.ps1` runs the whole check the same way — `cargo clippy
--all-targets -- -D warnings` and `cargo test` for the root crate and the three
app crates. Formatting is not gated: run `cargo fmt --all` by hand if you want
it (`rustfmt.toml` is still there).

It always builds first (cargo is incremental, so an unchanged tree costs
seconds) and then starts **one process**: `bilva-shell` hosts the shoreline
itself, on its own wgpu device, in a window behind the desktop icons — one
event loop, one adapter, one device. `-Separate` starts the old way instead:
`bilva-wallpaper` (the standalone host, its own device) and then `bilva-shell`
(`BILVA_WALLPAPER_IN_SHELL=0`); Ctrl+C stops both.
`scripts\release.ps1` packs the same two binaries into `bilva-release.zip`
with the SHA-256 printed.

**The binaries are unsigned** (no code-signing certificate — see
[`DISTRIBUTION.md`](DISTRIBUTION.md) §4). SmartScreen may show *Windows
protected your PC* → *More info* → *Run anyway*, and **Smart App Control** on
Windows 11 blocks unsigned executables outright: turn it off (it cannot be
turned back on without a reset) or run from source with `cargo run --release`.

## The theme file

`bilva.toml` holds the glass numbers and is what Ctrl+Alt+P writes back. A
**theme** is a second file that gives each kind of surface its own glass:

```toml
# themes/midnight.toml
schema = 1
name = "Midnight"

[glass]                  # the base every surface starts from
tint = [0.08, 0.09, 0.11]
frosted_opacity = 0.62
corner_radius = 20
blur_radius = 22

[glass.panel]            # one role overrides the base for its surfaces
shadow_opacity = 0.4

[glass.pill]
tint = [0.95, 0.97, 1.0]
```

Point the shell at it in `bilva.toml`:

```toml
[shell]
theme = "midnight"       # reads themes/midnight.toml next to bilva.toml
```

At start-up the shell prints `[shell] theme: Midnight (themes/midnight.toml)`,
or `[shell] theme error: … — using bilva.toml` when the file does not parse.
Saving `bilva.toml` re-reads the theme too, so both files can be edited while
the shell runs.

The six roles and what each one draws:

| role | surfaces |
|---|---|
| `panel` | start menu, PC Settings, tray card, file panel, app switcher, search field and results, notification card, widget card, dock menu, lock screen |
| `row` | the row pills inside those cards |
| `pill` | the menu bar status pills (tray, wifi, battery, clock) |
| `tile` | the dock chips |
| `menubar` | the menu bar pill |
| `flyout` | the volume / brightness card |

Every glass key `bilva.toml` knows works in a role: `refraction_strength`,
`edge_thickness`, `chromatic_aberration`, `frosted_opacity`, `grain_opacity`,
`corner_radius`, `shadow_opacity`, `shadow_softness`, `opacity`, `blur_radius`
and `tint = [r, g, b]`. A role the theme does not write keeps the theme's
`[glass]`; a key it does not write keeps the built-in default; an unknown role
or key is ignored, as in `bilva.toml`.

[`themes/example.toml`](themes/example.toml) is a full example to copy. Its
`[layout]` (`dock`, `density`, `widgets`) and `[tokens]` sections are read by
the parser but the shell does not use them yet: the row pitch is still 44 px,
the dock sits at the bottom and the motion timings still come from
`tokens.json`.

## Known limits

- The dock refracts the **live wallpaper texture** directly when the wallpaper
  is hosted in the shell (same device, no capture); the other glass refracts a
  **captured** desktop: the backdrop is taken before the glass appears and
  refreshed with `BILVA_REFRESH_MS`. The
  overlay is excluded from the capture (`WDA_EXCLUDEFROMCAPTURE`, measured to
  leave the desktop behind it), so a window moving behind a glass item bends
  only when the next refresh lands; if the exclusion is refused the shell
  falls back to skipping the glass rects.
- The surfaces that exist: dock (magnify, press, drag-reorder, right-click
  menu, running dot), menu bar (clock, wifi SSID, battery), Quick Search
  (typing, arrow-key selection, Enter, Everything + file walk), the widget card
  (calendar date, weather, battery), the notification card (click, drag-pull,
  right-click dismiss), the overview with live thumbnails (`PrintWindow`), the
  app switcher (Ctrl+Alt+G), start menu, file panel, volume flyout, screenshots,
  the lock screen (Ctrl+Alt+L, follows the session lock), PC Settings
  (Ctrl+Alt+P, writes `bilva.toml`), the magnifier (Ctrl+Alt+Z), tiling.
  The tray is read through `ITrayNotify`: the texts are logged at start-up, the
  menu bar shows the first three by name (or `tray 0`), and Ctrl+Alt+N opens a
  tray card with each icon (`DrawIconEx` → a 24 px chip) and its name.
  The widget card shows the date, the weather and, when something is playing,
  `Title - Artist` (GSMTC on a worker thread); the flyout has a volume bar and
  a brightness bar. The notification panel carries Bilva's own events and the
  Windows action-centre count (`UserNotificationListener`, after the user
  allows access), not the toast text yet.
  Not implemented: the actions of the natural-language commands (they are
  parsed and printed).
- One process by default: the shell hosts the wallpaper on its own device and
  adapter (`run.ps1`; `BILVA_WALLPAPER_IN_SHELL=0` or `run.ps1 -Separate` keeps
  the old two-process start, `-Static` runs the shell with no wallpaper host).
  All three crates are on **wgpu 31**; both layers ask for `HighPerformance`
  (`BILVA_LOW_POWER=1` keeps the glass on the integrated GPU).
- The glass is primary-monitor only: the wallpaper has one window for the whole
  virtual screen, and the secondary overlays are written (`bilva::monitors`)
  but never run — the machine has one monitor.
- Windows 11 24H2+ only (see `COMPATIBILITY.md`).

## Licence

Apache-2.0 — see [`LICENSE`](LICENSE).
