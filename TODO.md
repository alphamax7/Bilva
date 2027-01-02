# Bilva — TODO

Derived from [`FINDINGS.md`](FINDINGS.md), [`FINDINGS/`](FINDINGS/README.md) and
[`PROBLEMS.md`](PROBLEMS.md) (2026-12-31). Ordered: decide → prove → build →
polish. Each item has a way to tell it is done, and a pointer to the problem
entry whose solution steps it follows. Phase 1 has started: the first tests
pass on Windows 11 (see "Results so far").

---

## Goal: the frontend complete (2027-01-01)

**Priority: finish the frontend before anything else** — the shell a person
sees and touches. "Complete" means every surface exists, every surface answers
the pointer and the keyboard, and nothing is a hotkey-only demo or a
placeholder value.

- [x] Every surface exists and is finished: dock, menu bar, Quick Search, widgets (clock, calendar, weather, battery, music), notification panel, overview, app switcher, start menu, file panel, volume/brightness flyouts, screenshots, lock screen, PC Settings.
  **Text path 2027-01-02:** the SDF is an atlas of **54** rows of 512×128 (`u.j.w`
  picks the row) — row 0 the menu bar, 1..=6 the start menu app names, 7..=14
  the settings labels, 15..=16 the notifications, 17..=18 the dock menu,
  19..=26 the app switcher's window titles, 27 the lock screen clock, 28 the
  calendar date, 29 the weather, 30..=37 the tray card, 38 the music line,
  39..=42 the menu bar status labels (tray, wifi, battery, clock), 44..=53 the
  file panel's entry names. Only the rows whose label changed are re-SDF'd and
  uploaded (`TextAtlas`, `GlassRenderer::set_sdf_row`).
  **New surfaces 2027-01-01:** the app switcher (Ctrl+Alt+G — the state
  store's windows as rows, a click brings one to the front), the lock screen
  (Ctrl+Alt+L — a full-screen card with the clock), the calendar date and the
  weather (WinHTTP GET to wttr.in `?format=j1`, 10-minute refresh,
  `bilva::weather::parse_wttr` 4 tests) on the widget card.
  **The music widget 2027-01-02:** `now_playing()` on a worker thread — WinRT
  through raw FFI: `RoInitialize(MTA)` → `RoGetActivationFactory` of
  `GlobalSystemMediaTransportControlsSessionManager` (statics
  `2050C4EE-…`) → `RequestAsync` (slot 6) → `IAsyncOperation` polled through
  `IAsyncInfo.get_Status` (slot 7) → `GetResults` (slot 8) → manager
  `GetCurrentSession` (6) → session `TryGetMediaPropertiesAsync` (7) →
  properties `Title` (6) and `Artist` (9), released in order; the line
  `Title - Artist` goes on the widget card (atlas row 38) and is logged when
  it changes (`now playing: …`). The flyout gained a **brightness bar**
  (dxva2) under the volume bar.
- [x] Every surface answers: hover, press, right-click, keyboard (arrows, Enter, Esc) — a hotkey is an accelerator, never the only way in.
  **Hover 2027-01-01:** the start menu rows track the pointer (`WM_MOUSEMOVE` +
  `TrackMouseEvent(TME_LEAVE)` → `START_HOVER`, reset when the menu closes) and
  the hovered row gets the press light (`row_hover` is shared by the settings
  and app switcher rows too); the dock already magnifies and presses.
  **And 2027-01-01:** the dock menu rows hover too; **arrow keys move the
  search selection** (`SEARCH_SEL`, `VK_UP`/`VK_DOWN`, the selected row lit,
  Enter opens it) with Esc closing; **right-click on the notification bubble
  dismisses all of them**. **And the start menu's keyboard 2027-01-01:** the
  overlay has no focused window, so the loop polls `GetAsyncKeyState` while
  the menu is open — up/down move `START_SEL` (the row lights up steadily),
  Enter launches it and closes the menu, Esc closes. **The settings and app
  switcher too:** up/down move `SETTINGS_SEL` / `SWITCH_SEL` (the row lights),
  Enter steps the setting / switches to the window, Esc closes; the selection
  resets when the surface opens. **Right-click 2027-01-01:** on a start menu
  row it hides that app from the dock (`start menu: Notepad hidden from the
  dock`), on a PC Settings row it puts that number back to its default
  (`settings: corner_radius = default`, `bilva.toml` written) — so every
  surface with rows answers hover, left-click and right-click, and the
  keyboard-driven ones answer the arrows, Enter and Esc. The tray card is a
  display card (no element windows yet); the volume flyout is its own surface
  (a level bar, Ctrl+Alt+V) and the overview is click-free by design.
- [x] No placeholder data: what is shown comes from the state store or a real source (windows, apps, tray, media, power, network, wallpaper).
  **Audit 2027-01-01:** the two hard-coded "Bilva" notes are gone — the
  notification panel now carries the start note with the **build stamp**
  (`started, build N`), one when the power source changes
  (`WM_POWERBROADCAST`), and one per screenshot (`screenshot.jpg 1920x1080`).
  The rest reads a real source: windows (state store), clock and date
  (`GetLocalTime`), battery (`GetSystemPowerStatus`), Wi-Fi SSID and signal
  (`WlanQueryInterface`), weather (wttr.in over WinHTTP), volume
  (`waveOutGetVolume`), brightness (`GetMonitorBrightness`), file panel (the
  real directory), overview thumbnails (`PrintWindow`), settings (`bilva.toml`).
  The tray (`ITrayNotify`) and the media (GSMTC) came in later the same day —
  see the WinRT items; the notification count is real, the toast text is not
  read yet.
- [x] One look and one motion: one glass config, one tween clock, an open/close animation on every surface.
  **Done 2027-01-01:** every surface fades and slides on `bilva::anim::Tween`
  (search, start menu, settings, app switcher, flyout, lock screen, file
  panel, overview, dock menu), the hover highlight fades on the same clock,
  the dock's pressed pill uses the shader's press light, and the look is the
  kit layer stack (`u.k.z`) over one glass config.
  **Tweens 2027-01-01:** `fade_slide` + a `Tween` per surface — search,
  start menu, settings, app switcher, volume flyout and lock screen now fade
  and slide in on the one clock (`tokens.motion.normal_ms`), plus the file
  panel, the overview and the dock menu; the **hover highlight** fades in and
  out on the same clock (`hover_anim`, one tween for whichever row the pointer
  is over).
- [x] A PC Settings surface that edits `bilva.toml` from inside the app (no hand editing).
  **Ctrl+Alt+P** opens a card with the eight glass numbers as labelled rows
  (text atlas rows 7..=14), on the menu kit layer; a click or Enter steps the
  value and writes `bilva.toml` through `bilva::config::to_toml` (round-trip
  test); the arrow keys move the selection and Esc closes.
- [ ] Every hotkey in the README works from a clean start; the README's "Known limits" has nothing frontend left.
  **2027-01-01:** the README's hotkey block matches the shell's `RegisterHotKey`
  table one for one (Alt+Space, Ctrl+Alt+O/V/P/G/L/Z/M/F/B/T/Y/K/S/A/W, the
  four tile keys, Ctrl+Alt+Shift+Q with the X fallback) and *Known limits* now
  lists what is really left: the music widget, the tray, the command actions,
  keyboard on the non-search surfaces, a hover animation. **2027-01-02:** a
  shell test now reads the README (`every_readme_hotkey_is_in_the_shell_source`)
  and fails if a documented `Ctrl+Alt+X` / `Alt+Space` is not a string in the
  shell's source (`main.rs` + `shell.rs` after the module split) — 14 combos
  checked. The clean-start run is the user's.
  **Run 2027-01-02 (in-shell, static wallpaper):** quick search (open, arrows
  1/6→5/6, close), start menu (open, close), settings (open, close), app
  switcher (6 thumbnails captured), volume flyout (volume 100 %, brightness
  n/a), tray card (open), magnifier (on, off) all logged and closed cleanly,
  ~36 fps / 9 ms glass draw throughout, Ctrl+C exit code 0, taskbar hidden
  and restored. Not seen in that log: overview (Ctrl+Alt+O), file panel
  (Ctrl+Alt+F with B/T/Y/K), lock screen (Ctrl+Alt+L), the three screenshots
  (S/A/W), the four tile keys, Ctrl+Alt+Shift+Q.
- [ ] A whole day without a crash: surfaces open, close and reopen; a monitor change and an Explorer restart.
  **Soak mode 2027-01-01:** `$env:BILVA_SOAK_MS` makes the shell toggle one
  surface per tick in rotation (start, settings, switcher, overview, lock,
  flyout, file panel, search, tray card, magnifier) — the run to leave going
  for a day. **2027-01-02:** the shell now handles `WM_DISPLAYCHANGE` (logs
  the new size; the overlay keeps its size until restart) and the
  `TaskbarCreated` message (`RegisterWindowMessageW`) — an Explorer restart
  re-registers the menu bar app bar (`Explorer restarted — app bar
  re-registered`). The day-long run itself is the user's.
  **Smoke run 2027-01-02 (BILVA_SOAK_MS=2000, static wallpaper):** two full
  cycles of the 10 surfaces in ~40 s — start menu, settings, app switcher
  (8 thumbnails), overview (8), lock screen, flyout, file panel, search, tray
  card, magnifier — no crash, `exit code 0`, screenshots written
  (`screenshot.jpg 1920x1080, clipboard: yes`). The soak toggles surfaces
  independently so they **stack**: 53 → 119 items on screen at once (the
  switcher rows over the start menu, the notification card over the settings
  card) and the frame rate falls from ~36 to 17.6–24.0 fps as the item count
  grows. Not a bug in normal use (one surface at a time), but the soak is a
  worst case for the item count.

---

## Phase 0 — Decide (no code)

- [x] Write one paragraph defining Bilva: wallpaper engine, glass shell, or both. **Done when** the README says what the program is in one sentence. — **both**, 2026-12-31.
- [x] Answer the four open questions at the end of FINDINGS.md. **Done when** the answers are in the README or recorded here. — answered in `FINDINGS.md` "Decisions", 2026-12-31.
- [x] Pick the Windows target: 11 24H2+ only, or Windows 10 2004+ too. — **Windows 11 24H2+ only**, 2026-12-31; the classic branch stays in code but is unsupported.
- [x] Pick the GPU stack: wgpu-only (port the glass shader to WGSL) vs wgpu + a D3D11 island for the glass. — **Rust + wgpu only**, 2026-12-31 (Spike B: `DxgiFromVisual` works).
- [x] Pick the wallpaper presentation path: `StretchDIBits` readback (proven) or DirectComposition (the plan). — **DirectComposition**, answered by Spike B, 2026-12-31.
- [x] Crate skeleton: `Cargo.toml` (name `bilva`, edition 2021), `src/lib.rs`, and the first tests — `src/glass.rs` (the shader maths), `src/slot.rs` (the desktop decision), `src/pause.rs` (PROBLEMS.md §6), `src/geometry.rs` (the frame grid), `src/window.rs` (styles, slotting order, desktop-tree lookup), `tests/spec.rs`. **Done when** `cargo test` passes: 53 tests.
- [x] `cargo clippy --all-targets -- -D warnings` clean on every crate, tests
  pass — **`check.ps1` reached "all green" on 2027-01-01** (root 265 + 3 + 7,
  bilva-glass render tests, bilva-shell, bilva-wallpaper).
  **`cargo fmt --check` is no longer part of the gate** (dropped 2027-01-01 at
  the user's request — the formatting churn was too much work); `rustfmt.toml`
  stays and `cargo fmt --all` can be run by hand. The path there: the 56
  rustfmt hunks applied, the wgpu 31 `swizzle` field on the thumbnail view
  (`..Default::default()`), the `FlowParams` align assertion (4, not 16), the
  `rounded_rect` `k` field zeroed (it had carried the old glow/strength 1s,
  which now mean thumbnail layer and kit layer), the text render test's 32-row
  atlas, four shell clippy lints, and `check.ps1` stopping on the first failing
  crate.
- [x] Fill the licence: replace `Copyright [yyyy] [name of copyright owner]` in `LICENSE` with the real year and name; create the `NOTICE` file (PROBLEMS.md §14). **Done when** the appendix has no placeholder and `NOTICE` names BubuOS and ascii_wave. — done 2026-12-31 (`Copyright 2026 alphamax7`, `NOTICE` written).
- [x] Write a real README: what it is, a screenshot or GIF, build and run, known limits. **Done 2026-12-31:** what it is, the crates and their commands, the hotkeys, the known limits and the build/run steps are in `README.md` (the picture is the separate item below).

---

## Phase 1 — Spikes (throwaway code, one question each)

- [x] **Spike A — the wallpaper slot (PROBLEMS.md §1).** `tests/windows.rs` runs the whole recipe against the live desktop. **Result, 2026-12-31, Windows 11 raised desktop:** Progman extended style `0x00200080` → `Raised`; the desktop-tree lookup found `Progman`; the magenta window showed behind the icons — 23 of 81 sampled points magenta, the rest covered by icons and the console window running the test. **Result, 2026-12-31 (stricter test):** z-order check passed (DefView above the window), 49 of 53 desktop points magenta, 28 of 81 sample points covered by other windows and ignored. **Still to do:** the oldest Windows version claimed (the classic branch).
- [x] **Spike B — DirectComposition below the icons (PROBLEMS.md §2).** Written as its own crate, `spike-b/` (wgpu 31), so the main crate never builds wgpu:

  ```text
  cd spike-b
  cargo run --release
  ```

  It does the Spike A slotting with a `WS_EX_NOREDIRECTIONBITMAP` window, builds a DX12 wgpu instance with `Dx12SwapchainKind::DxgiFromVisual`, creates the surface from the HWND, clears the frame to magenta, presents it with `queue.present`, and counts desktop points that turn magenta (same check as the slot test). **Result, 2026-12-31 — `SPIKE B: OK`:** the DComp frame is visible behind the icons (47/54 desktop points magenta, 27 of 81 covered by other windows), on an Intel UHD (integrated) adapter, `Bgra8UnormSrgb`, alpha `PreMultiplied`. **Still to do:** measure the frame cost (Spike C is now only the fallback). The click test on the DComp window — `spike-b/tests/click.rs` — **passes on Windows 11, 2026-12-31**: a click over the DComp overlay reaches the window below, one over the DComp element lands on the element.
- [x] ~~**Spike C — readback cost.**~~ Not needed: Spike B passed (DirectComposition), so the readback path is only the fallback. Kept here in case the DComp path is ever dropped.
- [x] **Spike D — desktop capture (PROBLEMS.md §4, §5).** `tests/windows.rs::desktop_duplication_gives_a_frame_of_the_screen_size` — **passes on Windows 11, 2026-12-31**: a 1920×1080 frame in format 87 (`B8G8R8A8_UNORM`). The format list now asks for `R16G16B16A16_FLOAT` first and the dirty rects are read. `an_excluded_window_is_absent_from_the_capture` — **passes on Windows 11, 2026-12-31**: the magenta window is 32400/32400 sampled pixels of the frame before `WDA_EXCLUDEFROMCAPTURE` and 0/32400 after. **Added 2026-12-31:** `Capture::reopen` on `DXGI_ERROR_ACCESS_LOST`. Not measured: the cost per frame.
- [x] **Spike E — click-through input (PROBLEMS.md §3).** `tests/windows.rs::a_click_passes_through_the_glass_overlay_but_not_through_an_element` — **passes on Windows 11, 2026-12-31**: a synthetic click over a layered + transparent overlay reaches the window below, and so does one over the DComp-style overlay (with `WS_EX_NOREDIRECTIONBITMAP`) — the style bits from `window::ex_style(GlassOverlay)` work as designed; a `GlassElement` window takes the click itself. **Added 2026-12-31:** a `GlassElement` window over the pill in `bilva-shell` takes the click (prints `element clicked`), so a click on a glass element reaches Bilva. The `SetWindowRgn` alternative was not needed.
- [x] **Spike F — shader port.** Port `glass.hlsl` PSMain to WGSL: squircle SDF, exponential lens refraction, chromatic split, mip blur + Vogel taps, premultiplied output. **Written 2026-12-31:** `src/shaders/glass.wgsl` (the kit layers, the text shape and PSFrame are not ported; `src/shaders.rs` includes it). **Compiles and draws, 2026-12-31:** naga accepts it and the `bilva-glass` render tests pass on the RTX 3050 (rounded rect, two items, pill + bubble, text SDF).
- [x] **Spike G — liquid merge.** Port `FlowSd` / `FlowOwn` (exponential smooth-min over ≤12 rects) to WGSL. **Written 2026-12-31:** `src/shaders/flow.wgsl` (flow_sd, flow_weight, flow_own, flow_opacity). **Passes on Windows, 2026-12-31:** `bilva-glass` `cargo test` — 8/8, including `the_flow_shader_compiles` (naga accepts flow.wgsl). The merge itself is not drawn yet.
- [x] **Spike H — glass over the live wallpaper.** Refract the wallpaper texture directly (no capture) under the dock. **Code 2026-12-31:** the wallpaper host publishes its frame in `Local\\BilvaWallpaper` (16-byte header + RGBA); the shell maps it, calls `GlassRenderer::set_wallpaper` and sets `u.k.x = 1` on the dock pills, which makes the shader sample `gWallpaper` (binding 4) instead of the captured desktop. A `bilva-glass` render test covers the selector. The shell reads the shared frame at 20 Hz (not on the 500 ms poll), the wallpaper texture is reused when the size does not change, and the frame carries a sequence counter (odd while the host writes). **Done when** the dock's rim visibly bends the waves. **Confirmed 2027-01-02 (in-shell host, build 59):** `[shell] live wallpaper 1920x1080 (Spike H)`; the wallpaper runs at 26.0-31.3 fps (render 19.3-21.1 ms, paint 1.3-1.4 ms); the dock chips in the screenshot show the ASCII shoreline waves and the rim bends them; the desktop behind the icons is the shoreline. **Cost seen in the same run:** the shell dropped to `8.9 fps, glass draw 8.92 ms/frame, 34 items` - the wallpaper's ~33 ms frame (render + `read_pixels` poll) runs on the shell's message-pump thread and the shared-memory round trip copies 8 MB out and 8 MB in at 20 Hz; the one-device in-shell host could sample the wallpaper's own texture instead (open item below).
- [x] Write down every spike result in FINDINGS.md, including failures. **Done 2026-12-31:** `FINDINGS.md` §6 — A, B, D, E, F pass; C dropped; G has a compile test; H was open then, **confirmed 2027-01-02** (see the Spike H item).

- [x] **In-shell wallpaper cost (direct texture) 2027-01-02:** the shared-memory round trip is gone in the in-shell host — `bilva_wallpaper::Renderer::output_view()`, `host::hosted_output_view()` and `GlassRenderer::set_wallpaper_view` (swaps the binding-4 view, rebuilds the bind group, resets `wallpaper_size` so `set_wallpaper` still works) let the glass sample the wallpaper's own `target_view` on the same device; the shell sets it right after `create_hosted` (`live wallpaper 1920x1080 (Spike H) — sampled directly from the hosted renderer`) and skips `read_wallpaper`/`set_wallpaper` (`wallpaper_direct`). The wallpaper target already had `TEXTURE_BINDING` usage. **Still open:** the wallpaper's own frame (render ~20 ms + `read_pixels` poll, ~33 ms) still runs on the shell's message-pump thread, because the host paints its window from the CPU pixels (StretchDIBits) — that is what keeps the shell near 9 fps in in-shell mode; the next step is to paint the host window differently (e.g. a swap chain on its own window, or fewer frames).

---

## Phase 2 — Core (the wallpaper layer)

- [x] Bring in the ascii_wave pipeline: 7 passes (cells, spray, resolve, combine, light, halo, composite) as wgpu compute + one render pass. **Runs, 2026-12-31:** `cargo run --bin frame -- out.ppm 3.0` on the RTX 3050 (Vulkan, DiscreteGpu) wrote a 1920×1080 frame. **Started 2026-12-31:** `bilva-wallpaper/` — the crate (wgpu 0.19, ascii_wave's version), the 12 shaders, `renderer.rs`, `atlas.rs`, the font + licence; the geometry constants are generated from `bilva::geometry` by its `build.rs`; a headless test `tests/render.rs` and a `frame` bin that writes a PPM. **Not compiled here** (cargo 1.65 cannot build the 2024-edition crates in the tree). **Done when** the shoreline renders at 1920×1080 into a texture.
- [x] Runtime glyph atlas from `DejaVuSansMono.ttf` with `ab_glyph` (`R8Unorm`), atlas licence file shipped. **Runs, 2026-12-31:** the atlas builds — 3223 of 12288 texels inked, mean coverage 0.1515. **Brought in 2026-12-31:** `bilva-wallpaper/src/atlas.rs`, the font and `DejaVu-LICENSE.txt`. **Done when** glyphs are drawn from the atlas.
- [x] One source of truth for frame geometry (1920×1080, 8×12 cells, 240×90, 14 s period) — generate the WGSL constants from Rust at build time instead of duplicating them. **Done 2026-12-31:** `build.rs` reads `src/geometry.rs` (evaluates `WIDTH / CELL_W` and the like) and writes `$OUT_DIR/geometry.wgsl`; `tests/geometry_wgsl.rs` checks the 8 constants and that every `pub const` is generated.
- [x] Cursor glow: `GetCursorPos` → client, previous-sample streak, uniform block. **Maths in the crate:** `src/glow.rs` (hard rim to 0.80 R, the streak cap). **Host ported 2026-12-31:** `bilva-wallpaper/src/main.rs` polls `GetCursorPos` and passes the pointer and its previous sample to the renderer. The host ran on the desktop at ~35 fps.
- [x] Explorer-restart handling (PROBLEMS.md §7): handle the `TaskbarCreated` message, hook `EVENT_OBJECT_DESTROY` on the WorkerW, re-run the slotting, retry with a deadline. **Done 2026-12-31:** the host registers `TaskbarCreated`, a `SetWinEventHook(EVENT_OBJECT_DESTROY)` watches the shell's Progman/WorkerW and posts a re-slot, and the 1 s watchdog retries while Explorer has no Progman.
- [x] Z-order watchdog on a timer, with the interval configurable. **Done 2026-12-31:** the host's 1 s `WM_TIMER` re-parents the window and re-slots it below DefView (`reslot`) if the shell rebuilt its layers. The interval is the `SetTimer(hwnd, 2, 1000, …)` constant in `bilva-wallpaper/src/main.rs`.
- [x] Pause rule (PROBLEMS.md §6): `SHQueryUserNotificationState` on a 1–2 s timer; pause on D3D fullscreen and presentation mode; `QUNS_BUSY` as an optional heuristic; geometric fallback; pause on lock and remote session. **Added 2026-12-31:** the host calls it on the 1 s timer and skips drawing while `bilva::pause::should_pause` says so (fullscreen, presentation mode, locked screen; busy off by default). **Added 2026-12-31 (2):** the geometric fallback (`pause::covers_monitor`, tested) and the remote-session check (`SM_REMOTESESSION`) are wired into the host's pause update. 
- [x] Multi-monitor from the start (PROBLEMS.md §10): enumerate monitors, one window and one capture per monitor, `WM_DISPLAYCHANGE` re-enumeration, per-monitor position restore. **Maths in the crate:** `src/monitors.rs` (monitor of a window, restore by device name; 8 tests). **Host 2026-12-31:** the window now covers the whole virtual screen (`SM_XVIRTUALSCREEN`…), so every monitor shows the wallpaper — stretched across them. **Host 2026-12-31 (2):** `WM_DISPLAYCHANGE` re-measures the virtual screen and moves the window over it. **Per-monitor windows 2027-01-01:** the host enumerates the monitors, keeps the main window on the first and creates one more layered child of Progman per extra monitor (`MONITOR_HWNDS`); `paint` slices the frame by the window's rectangle (`StretchDIBits` source offset), `InvalidateRect` and `reslot` loop over the window list, and `WM_DISPLAYCHANGE` repositions every window (hiding the ones whose monitor is gone). The glass is still primary-monitor only, and per-monitor position restore is not done.

---

## Phase 3 — Core (the glass shell layer)

- [x] Ported glass shader in WGSL with the parameter block from `glass.hlsl` (`uA`..`uK`): refraction, edge thickness, chromatic aberration, frosted opacity, grain, corner radius, shadow, tint, opacity. **Staged:** `src/shaders/glass.wgsl` (included by `src/shaders.rs`). **Renderer 2026-12-31:** `bilva-glass/` (wgpu 31) — `GlassRenderer` builds the pipeline from the WGSL, takes a backdrop texture and the `uA`..`uK` parameter block, and `tests/render.rs` draws one 200x120 rounded-rect item over a 400x300 checker and checks the centre is opaque, the outside transparent and the drop shadow present. **Passes on Windows, 2026-12-31:** `cd bilva-glass && cargo test` — 4/4 (one rounded-rect item, two items back to front, pill and bubble, empty list and off-screen item). **Shell app 2026-12-31:** `bilva-shell/` — the overlay window (`bilva::window::ex_style(GlassOverlay)` + topmost), a wgpu 31 `DxgiFromVisual` surface on it, and `GlassRenderer::draw_to` drawing the item into the swap-chain image each frame. **Runs, 2026-12-31:** `cargo run --release` in `bilva-shell` — overlay window created, adapter Intel UHD, surface 1536x864 `Bgra8Unorm` `PreMultiplied`. That 1536x864 was the DPI-virtualised screen (1920x1080 at 125%) because the shell did not set DPI awareness; fixed with `SetProcessDpiAwarenessContext(-4)`. **Runs, 2026-12-31 (2):** the glass item draws over the desktop — backdrop captured (mean 246.0 of 255), click-through, 1920x1080, four items per frame (panel, pill, bubble, clock text).
- [x] Shape switch: rounded rect, pill thumb, text SDF, speech bubble. **SDFs in the crate:** `src/shapes.rs` (bubble + pill, 7 tests); rounded rect is in `src/glass.rs`; text is `src/text.rs`. **Renderer 2026-12-31:** `bilva-glass` draws the pill and the speech bubble (shape 1 and 3) — `tests/render.rs::the_shape_switch_draws_a_pill_and_a_speech_bubble`. the shell draws a rounded rect, a pill and a bubble as a three-item list; **All four draw, 2026-12-31:** `bilva-shell` builds the text SDF from the font (`bilva::sdf::coverage_to_sdf` — a chamfer distance transform, 5 tests) and adds a text item beside the pill and the bubble.
- [x] Backdrop from Desktop Duplication, changed rects only; own window excluded (PROBLEMS.md §4, §5). **Policy in the crate 2026-12-31:** `src/capture.rs` — `merge_dirty` merges the touching dirty rects (6 tests) and `exclude_own_window`; the capture itself is `tests/windows.rs` (a 1920x1080 frame, `WDA_EXCLUDEFROMCAPTURE` 1.000 → 0.000). **Found 2026-12-31:** with the overlay visible and excluded from capture (`WDA_EXCLUDEFROMCAPTURE`), Desktop Duplication returns the overlay's area as BLACK (the capture's mean brightness was 0.0) — so `bilva-shell` now captures the backdrop once while the overlay is still hidden, then shows it. **Live refresh added 2026-12-31:** `BILVA_REFRESH_MS` (off by default) grabs a new frame every N ms; the overlay is no longer excluded from capture and the refresh skips the dirty rects under the glass items (the hide/transparent-frame variants blinked the glass). The area behind a glass item is not refreshed — a window moving *behind* the glass will not bend until the item moves. **Changed rects only 2026-12-31:** `Capture::grab` reads `GetFrameDirtyRects` (slot 9) and converts only the changed rectangles into the backdrop buffer (full copy on the first frame or when the size changes). Still to do: the wallpaper-texture route (Spike H). **Backdrop works, 2026-12-31:** capturing with the overlay hidden and retrying (plus a cursor nudge) gave a real frame — `backdrop captured (1920x1080), mean 246.0 of 255` — so the glass now refracts the desktop. **Done 2026-12-31:** the first capture (before the glass is shown) gives the clean backdrop; `BILVA_REFRESH_MS` then grabs the changed rects only, skipping the rects under the glass items, so nothing blinks. A window moving behind the glass itself stays stale until the glass item moves (the price of not hiding the glass).
- [x] Item list: draw back-to-front, scissor each item to its bounding box, premultiplied "over". **Logic in the crate:** `src/items.rs` (`draw_order`, `scissor_rect`, `over`, 9 tests). **Renderer 2026-12-31:** `bilva-glass` `render_items` draws a list back to front — one pass per item, scissored to its box plus the shadow, premultiplied blend — and `tests/render.rs::two_items_composite_back_to_front` checks the front item wins in the overlap. **Done when** overlapping glass items composite without seams.
- [x] Input layer per Spike E (PROBLEMS.md §3): one window per interactive element, or a window region; `MA_NOACTIVATE`; no reliance on `WM_NCHITTEST` on a DComp window. **Hit test in the crate 2026-12-31:** `src/input.rs` (`hit_test`: topmost interactive window, decorative windows fall through; 6 tests) and the style bits in `src/window.rs`. **Shell 2026-12-31:** `bilva-shell` creates one `GlassElement` window over the pill (no redirection bitmap, not click-through) whose wndproc prints `element clicked`; the overlay stays click-through (proved in `tests/windows.rs` and `spike-b`).
- [x] Shader hot-reload (PROBLEMS.md §13): watch the `.wgsl` files, validate with `naga` before swapping, keep the last good pipeline on error, behind a debug flag. **State machine in the crate:** `src/hot_reload.rs` (5 tests). **Renderer 2026-12-31:** `bilva-glass` `reload` / `reload_file` rebuild the pipeline inside a wgpu error scope — a bad shader is refused and the last good pipeline keeps running; `tests/render.rs` proves it. **Wired into the shell 2026-12-31:** `bilva-shell` polls `src/shaders/glass.wgsl` (or `$BILVA_SHADER`) every 500 ms by mtime and calls `reload_file`; a refused shader prints the reason and keeps running. Still missing: the debug flag. **Done when** saving the file changes the glass without a restart.
- [x] One config file (TOML) for glass parameters, wallpaper constants and widget list. **Parser in the crate:** `src/config.rs` (a TOML subset reader, range checks, 10 tests). **Wired 2026-12-31:** `GlassParams::from_config` in `bilva-glass` takes the glass numbers from a parsed config (test); `bilva-shell` reads `bilva.toml` at startup (a bad line falls back to the defaults with the error printed) and `bilva.toml.example` documents every key (test). **Live reload added 2026-12-31:** the shell polls `bilva.toml` by mtime every 500 ms and rebuilds the item list from the new numbers; a bad line prints the error and keeps the last config.
- [x] Text layer: SDF text for the glass, plain atlas text for widgets. **SDF sampling in the crate:** `src/text.rs` (bilinear sample, `SDF_RANGE` scaling, coverage; 7 tests). **Shader + renderer 2026-12-31:** `glass.wgsl` has the text shape (`u.i.x = 2`, `text_sd` reading the SDF texture at binding 3) and `bilva-glass::set_sdf` uploads it as `Rgba16Float` (half-float encoder in the crate); `tests/render.rs::the_text_shape_draws_from_the_sdf_texture`. **Done 2026-12-31:** `bilva-shell` rasterises "12:30" with `ab_glyph` from `DejaVuSansMono.ttf`, converts the coverage with `bilva::sdf::coverage_to_sdf` and uploads it with `set_sdf`; the text item draws in the glass. **Live clock 2026-12-31:** the shell reads `GetLocalTime`, formats it with `menubar::clock_text` and rebuilds the SDF whenever the minute changes. The plain atlas text for widgets is the wallpaper crate's atlas.

---

## Phase 4 — Shell features (after the core is stable)

Ordered by value per unit of risk. The first three are the BubuOS feature set; the rest come from the Themia list.

- [x] **Dock**: magnification, launch bounce, drag to reorder, minimise-to-dock. **Maths in the crate 2026-12-31:** `src/dock.rs` (`magnification`, `layout` — icons grow near the pointer and the dock stays centred; 7 tests). **Shell 2026-12-31:** six glass pills along the bottom that magnify around the pointer; each has a `GlassElement` window that follows the magnified layout, and a click launches its app (`ShellExecuteW`: notepad, calc, mspaint, explorer, cmd, ms-settings). No launch bounce or minimise-to-dock; drag-reorder came later (see Dock grammar).
- [x] **Quick search** (`Alt+Space`): apps, files, settings, sums. **Scoring in the crate 2026-12-31:** `src/search.rs` (`score`, `rank` — prefix > word start > substring > subsequence; 7 tests). **Shell 2026-12-31:** `RegisterHotKey(Alt+Space)` (or a click on the pill) toggles a glass search panel: the field plus a results card listing the dock apps ranked by `search::rank`. **Typing 2026-12-31:** a small focusable `BilvaSearch` window takes `WM_CHAR` (append, backspace, Escape closes, Enter launches the best `search::rank` match via `ShellExecuteW`); the results card follows the typed query. **Done when** typing a name launches the app.
- [x] **Widgets**: clock, calendar, weather, battery, music; drag and snap. **Maths in the crate 2026-12-31:** `src/widgets.rs` (`snap` to a grid, clamped to the screen; `to_toml`/`from_toml` persist positions; 6 tests). **Shell 2026-12-31:** a glass widget card positioned with `widgets::snap`; its position is read from `widgets.toml` at start and written back on exit (`widgets::from_toml` / `to_toml`). Dragging is not implemented. **Done when** they persist position across restarts.
- [x] **Menu bar** with the active app's menus, network, battery, volume, clock. **Shell 2026-12-31:** a glass pill at the top right, the live clock text (re-rasterised each minute) and status pills (wifi, battery from `GetSystemPowerStatus`, clock) laid out by `menubar::fit`/`positions`. **Title 2026-12-31:** the menu bar text is `"<foreground window title>  HH:MM"`, rebuilt when the title or the minute changes. **Menus 2026-12-31:** `GetMenu`/`GetMenuItemCount`/`GetMenuStringW` on the foreground window — the classic Win32 menu titles replace the title when there are any (`"File Edit  12:30"`), and `fit_px` shrinks the font so a long menu line fits the 512-wide SDF. **Status bar in the crate 2026-12-31:** `src/menubar.rs` (`fit` drops items that do not fit, right to left, keeping the clock; `positions`; `clock_text` 24 h and 12 h; 6 tests).
- [x] **Notification panel** under a large glass clock. **Queue in the crate 2026-12-31:** `src/notifications.rs` (`Panel`: newest first, capacity, dismiss, lifetime tick; 6 tests). **Shell 2026-12-31:** a glass card under the menu bar with one pill per notification; the panel ages once a second (a 30 s note expires) and clicking the card (a `GlassElement` window over it) dismisses the newest note.
- [x] **Overview** (`Win+Tab`) and **app switcher** (`Alt+Tab`) with live previews. **Layout in the crate 2026-12-31:** `src/overview.rs` (`grid_layout` keeps each window's aspect ratio, `tile_at` for the selection; 6 tests). **Shell 2026-12-31:** Ctrl+Alt+O toggles an overview: `EnumWindows` collects the visible titled windows and each one gets a glass tile from `overview::grid_layout`. **Plan for live thumbnails:** the glass shader samples one texture by the item's screen position, so a preview needs a texture per tile (a texture array bound at a new slot, or a thumbnails sheet with a source rect in the params) — a `bilva-glass` change.
  **Live previews 2027-01-01:** the thumbnail texture array is in (binding 6,
  `set_thumbnail`, `u.k.y = layer + 1`); the overview captures each window
  with `PrintWindow(PW_RENDERFULLCONTENT)` when it opens and shows it as the
  tile, and the app switcher captures on open too and puts a 28 px preview
  chip on each row (`app switcher: N thumbnail(s) captured`).
- [x] **Screenshots** (screen / area / window) with a floating thumbnail. **Maths in the crate 2026-12-31:** `src/screenshots.rs` (`drag_rect` in any direction, clamped; `full_screen`; `thumbnail_rect`; 6 tests). **Shell 2026-12-31:** `RegisterHotKey(Ctrl+Alt+Shift+S)` (falls back to Ctrl+Alt+S, Ctrl+Alt+PrintScreen, Ctrl+Alt+Shift+P) writes the last captured desktop to `screenshot.jpg` (JPEG, `bilva::jpeg`) and shows a floating glass thumbnail for 4 s (`screenshots::thumbnail_rect`); `Ctrl+Alt+W` crops the foreground window out of the backdrop to `screenshot-window.jpg`. **Clipboard 2026-12-31:** after a full screenshot the image is also put on the clipboard as a DIB (`copy_to_clipboard`, CF_DIB). **Area 2026-12-31:** Ctrl+Alt+A shows a full-screen `BilvaSelect` window; the drag (WM_LBUTTONDOWN/MOUSEMOVE/LBUTTONUP → `screenshots::drag_rect`) draws a glass outline and on release writes `screenshot-area.jpg` and puts the crop on the clipboard. **JPEG 2027-01-02:** the three screenshot files are JPEG now (baseline 4:4:4, quality 88, Huffman tables built from each image's own symbol counts, all-ones code left free) — `src/jpeg.rs`, 4 tests; a 1920×1080 frame encodes in ~55 ms at ~136 KB for a synthetic image, PSNR 46.7 dB at q88 on a test pattern (checked with Pillow). **The glass is in the shot 2027-01-02:** the overlay is excluded from Desktop Duplication while the shell runs, so a screenshot lifts that exclusion for the grab (`SetWindowDisplayAffinity(hwnd, WDA_NONE)`, 60 ms, grab twice) and puts it back — the file now shows the shell's own glass and panels, not just the desktop behind them.
- [x] **Rounded corners on other apps' windows** (PROBLEMS.md §9): `DwmSetWindowAttribute` with `DWMWA_WINDOW_CORNER_PREFERENCE` on Windows 11 build 22000+; skip elevated windows and windows with per-pixel alpha or window regions. **Decision logic in the crate 2026-12-31:** `src/corners.rs` (`should_round`: skip elevated, layered, region, cloaked, own windows; 4 tests) — the DWM call itself is the existing `tests/windows.rs` test. **Shell 2026-12-31:** every 500 ms the shell asks DWM to round the foreground window (`DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND)`) unless `should_round` says no (layered, or Bilva's own). **Done when** the corners round without Bilva drawing anything.
- [x] **Flyouts**: replace the volume/brightness popups (the ModernFlyouts idea — hook + helper + one window). **Placement in the crate 2026-12-31:** `src/flyouts.rs` (`place_above` centres on the tray icon and clamps to the screen, `should_hide`, `clamp_level`; 5 tests). **Shell 2026-12-31:** Ctrl+Alt+V toggles a glass volume flyout placed with `flyouts::place_above` above the tray corner (card + level pill). **Hook 2026-12-31:** `SetWinEventHook(EVENT_OBJECT_SHOW)` hides a window titled "Volume" / "Brightness" and opens the glass flyout instead. Unhooked on exit.
- [x] **Taskbar** (PROBLEMS.md §8): decide tint vs replace first; do not replace in v1; if tinted, keep the injected part tiny and never block Explorer. **Decided 2026-12-31: leave the taskbar alone in v1 — no tint, no replace, no hook into Explorer.** The fallback path is that nothing is hooked: closing Bilva leaves the shell untouched.
- [x] **Tiling**: FancyZones-style snap zones or FancyWM-style keyboard tiling. **Zones in the crate 2026-12-31:** `src/tiling.rs` (`grid` splits a monitor with no gap, `zone_at`, `window_rect` with a gap; 6 tests). **Shell 2026-12-31:** Ctrl+Alt+Left/Right/Up/Down snaps the foreground window into one of a 2x2 grid's zones (8 px gap) with `SetWindowPos`.
- [x] **File manager** with tabs, columns, tags — last, it is the biggest. **Listing in the crate 2026-12-31:** `src/filemanager.rs` (`sort` with directories first, name/size/kind, `select_range`; 5 tests). **Shell 2026-12-31:** Ctrl+Alt+F toggles a glass file panel listing the current directory (up to 10 entries, sorted by `filemanager::sort`), one pill row each; Ctrl+Alt+B goes up a directory (its own `FILE_DIR`, not the process cwd); Ctrl+Alt+T opens a new tab, Ctrl+Alt+Y cycles tabs (`FILE_TABS`/`FILE_TAB`), Ctrl+Alt+K cycles the sort column (name/size/kind); the listing is cached (re-read on a folder or sort change, or every 2 s). No tags or column headers.
- [x] **Start menu** replacement — last, and the riskiest (hooks into Explorer). **List in the crate 2026-12-31:** `src/startmenu.rs` (`groups` by first letter, `filter` using the quick-search score, `page`; 7 tests). **Shell 2026-12-31:** Ctrl+Alt+M toggles a glass start-menu card at the bottom left; each of the eight rows is a `GlassElement` window shown with the card, and a click launches the app (`ShellExecuteW`).

---

## Phase 5 — Polish and ship

- [x] Lighter shader path for integrated GPUs (PROBLEMS.md §11): pick the 8-tap mode automatically, drop the wallpaper resolution on battery, cap the frame rate. **Rules in the crate:** `src/quality.rs` (integrated → 8 taps, half resolution, 30 fps; 4 tests). **Shell 2026-12-31:** the adapter's `DeviceType::IntegratedGpu` selects the 8-tap path (`u.k.w = 1` on every item) and prints the quality, tap count and fps cap at start-up. **Shell 2026-12-31 (2):** the frame loop sleeps `1000 / quality::frame_cap(quality)` ms — 33 ms (30 fps) on the performance path, 16 ms otherwise. **Host 2026-12-31:** `GetSystemPowerStatus` — on battery the wallpaper draws every other tick (half the frame rate, instead of a lower resolution) and prints the power state when it changes. **Shell:** the 8-tap path and the 30 fps cap on integrated GPUs (above).
- [x] Escape hatch: `Ctrl+Alt+Shift+Q` to quit, a watchdog that restores the taskbar, a `restore-taskbar` fallback. **Done 2026-12-31:** the host registers `Ctrl+Alt+Shift+Q` with `RegisterHotKey` (WM_HOTKEY → WM_CLOSE) and keeps Ctrl+C; destroying the window restores the desktop. **Changed 2027-01-02:** the shell now hides the Windows taskbar while it runs (`Shell_TrayWnd`, `ShowWindow(SW_HIDE)`; `BILVA_KEEP_TASKBAR=1` or `[shell] hide_taskbar = false` keeps it) and shows it again on a clean exit — and, since a hidden taskbar must not survive a crash, in the unhandled-exception handler and after a panicking shell thread (`taskbar restored`). There is still no watchdog process: a hard kill (Task Manager) leaves it hidden until Explorer restarts.
- [x] Crash-safe: no leftover layered window, no orphan process. **Done 2026-12-31:** there is no helper process; the windows belong to the process and Windows destroys them when it ends (normal exit via `WM_CLOSE`/Ctrl+C, or a kill), and the wallpaper host's window is a child of Progman so the desktop returns to normal. The glass shell's `WM_CLOSE` runs the widget save before `DestroyWindow`.
- [x] Distribution (PROBLEMS.md §15): zip with the exe, SHA-256 on the release page, code signing decided, Smart App Control noted in the README. **Checklist written 2026-12-31:** `DISTRIBUTION.md` (zip layout, SHA-256 command, signing decided: unsigned, Smart App Control note). **README note 2027-01-02:** the unsigned binaries, the SmartScreen "More info → Run anyway" path and the Smart App Control warning (turn it off or run from source) are in the README's run section. `scripts\release.ps1` builds the zip and prints the hash; **publishing the hash is the user's step** (the last one came from a build whose shell failed).
- [x] ~~Browser demo of the glass shader~~ — **dropped 2026-12-31: the engine is native (Rust + wgpu on Win32), no web technology inside it.** A WebGL2 page was written and then removed for that reason; nothing of the engine is HTML or JS.
- [ ] README with a GIF of the glass over the wallpaper.
- [x] A compatibility matrix by Windows build (the slotting and layering are undocumented and will break). — `COMPATIBILITY.md` written 2026-12-31.

---

## Results so far

2026-12-31 — `cargo test --test windows -- --nocapture` on Windows 11 (raised desktop), 13/13 passed:

| test | result |
|---|---|
| `the_desktop_is_progman_and_defview` | Progman extended style `0x00200080` → `Raised` |
| `spike-b` (own crate, wgpu 31) | `DxgiFromVisual` surface below the icons: 47/54 desktop points magenta, Intel UHD, `Bgra8UnormSrgb`, alpha `PreMultiplied` |
| `desktop_duplication_gives_a_frame_of_the_screen_size` | `DuplicateOutput1` + `AcquireNextFrame` → 1920×1080, format 87 (`B8G8R8A8_UNORM`) |
| `an_excluded_window_is_absent_from_the_capture` | magenta in the frame 1.000 before `WDA_EXCLUDEFROMCAPTURE`, 0.000 after |
| `bilva-glass` `cargo test` (wgpu 31) | 4/4 at first; now 7 render tests: rounded-rect item, two items back to front, pill + speech bubble, empty list and off-screen item, text shape from the SDF, hot reload, config → params |
| `bilva-shell` on the desktop | overlay 1920×1080 excluded from capture, Intel UHD, surface `Bgra8Unorm` `PreMultiplied`, backdrop captured (mean 246.0 of 255), text SDF built (512×128), hot reload watching the shader, element window over the pill; glass items drawn (panel, pill, bubble, clock text) |
| `bilva-wallpaper` host on the desktop | running: ~35 fps (render 9.3–11.1 ms, paint 1.4–2.2 ms), RTX 3050 (Vulkan), 1920×1080, 3223/12288 atlas texels |
| `spike-b` `a_click_passes_through_a_dcomp_overlay_but_not_through_a_dcomp_element` | click over the DComp overlay → target; click over the DComp element → element |
| `a_click_passes_through_the_glass_overlay_but_not_through_an_element` | both overlays pass the click to the target — layered+transparent **and** the DComp-style one with `WS_EX_NOREDIRECTIONBITMAP`; the element takes the click itself |
| `the_wallpaper_host_lookup_finds_the_real_host` | kind `Raised`, expected `Progman`, found `Some(Progman)` |
| `the_slot_recipe_puts_a_layered_window_behind_the_icons` | `0x052C` sent; z-order check passed; 49/53 desktop points magenta (28 of 81 covered by other windows) |
| `dwm_rounds_corners_on_windows_11` | `DwmSetWindowAttribute` → `0x0` (S_OK) |
| `a_window_can_be_excluded_from_capture` | `WDA_EXCLUDEFROMCAPTURE` accepted |
| `the_overlay_style_is_accepted_by_the_window_manager` | style bits accepted |
| `the_element_style_has_no_transparent_bit` | no `WS_EX_TRANSPARENT` |
| `the_notification_state_is_readable` | `AcceptsNotifications` |
| `the_taskbar_created_message_is_registered` | registered |
| `per_monitor_dpi_awareness_can_be_set` | set |

## Study list (read before writing the matching code)

- [x] `BubuOS/shader/glass.hlsl` — lines 42–71 (SDFs), 227–392 (PSMain), 394–416 (PSFrame).
- [x] `BubuOS/docs/glass.js` — `FlowSd` / `FlowOwn` (the liquid merge).
- [x] `BubuOS/examples/web.html` — the 62-line WebGL2 harness and its uniform block layout.
- [x] `BubuOS/tools/build_web.py` — HLSL → GLSL ES translation.
- [x] `ascii_wave/src/main.rs` — the window sequence and the watchdog.
- [x] `ascii_wave/build.rs` — the manifest that makes layered children work.
- [x] `ascii_wave/src/renderer.rs` — the 7-pass pipeline, texture formats, readback.
- [x] `ascii_wave/src/atlas.rs` — the glyph atlas.
- [x] `lively/WinDesktopCore.cs` — the raised-desktop branch and the WorkerW destroy hook (FINDINGS/lively.md).
- [x] `lively/Core/Suspend/Playback.cs` — the pause policy (FINDINGS/lively.md).
- [x] `TranslucentTB/ExplorerHooks/swcadetour.cpp` — the worker-forwarding detour (FINDINGS/translucenttb.md).
- [x] `PROBLEMS.md` — the solution steps for the problems you are about to hit.
- [x] Themia article — the licence column and the feature list; the "how to pick" decision tree.
- [x] `windows-capture/src/dxgi_duplication_api.rs` — the DDA sequence: per-monitor DPI awareness first, output by HMONITOR, `DuplicateOutput1` with a format list (B8G8R8A8 always appended), AccessLost → recreate, release before acquire (FINDINGS/windows-capture.md).
- [x] `Seelen-UI/libs/slu-ipc/src/taskbar_guard.rs` — the taskbar guard protocol: `TaskbarGuardCallWndProc`, `ATTACH_MESSAGE`/`DETACH_MESSAGE`, wParam = shell pid (fails open) (FINDINGS/seelen-ui.md).
- [x] `Seelen-UI/src/background/widgets/wallpaper_manager/windows.rs` — the two WorkerW layouts, `0x052C` only when no WorkerW exists (else a destroy loop), the style fix, and the `SPI_SETDESKWALLPAPER` warning (FINDINGS/seelen-ui.md).
- [x] `ManagedShell/WindowsTray/{ExplorerTrayService,NotificationArea}.cs` — the `TrayNotify` class, `ITrayNotify` / `INotificationCB` GUIDs, `NOTIFYITEM`, the `EnableAutoTray(false)` → enumerate → `true` trick and the `TB_GETBUTTON` fallback (FINDINGS/retrobar-managed-shell.md).
- [x] `ManagedShell/AppBar/AppBarManager.cs` — the `ABM_*` list, `APPBARDATAV2` through `SHAllocShared` in Explorer's process, `ABN_FULLSCREENAPP` (FINDINGS/retrobar-managed-shell.md).
- [x] `Flow.Launcher.Plugin.Explorer/Search/` — the Everything SDK calls (`Everything_SetSearchW` → `SetRequestFlags` → `QueryW(true)` → `GetResultFullPathNameW` → `Reset`) and the Windows Index OLE DB query (`SystemIndex`, `System.FileName/ItemUrl/ItemType`, a reserved-character guard) (FINDINGS/flow-launcher.md).
- [x] `windows-rs/crates/libs/bindgen` — filters (function / namespace / interface, dependencies auto-included), the committed-`bindings.rs` + regeneration-test pattern, `.output()`, `write_diff`, no dependency tracking emitted (FINDINGS/windows-rs.md).

## Licensing checklist (PROBLEMS.md §14)

- [x] `NOTICE` file exists at the repo root.
- [x] `NOTICE` entry for BubuOS (MIT; `shader/`, `examples/`, `tools/`, `docs/glass.js`, `docs/index.html` only — not the app, installer, video or screenshots).
- [x] `NOTICE` entry for ascii_wave (declared `MIT OR Apache-2.0` in `Cargo.toml`, no LICENSE file in the repo — name the repo and author).
- [x] `assets/DejaVu-LICENSE.txt` shipped with the font.
- [x] No code copied from GPL tools (Rainmeter, Lively Wallpaper, TranslucentTB, ModernFlyouts), proprietary ones (Themia, Nimi Places, 8GadgetPack), FancyWM (PolyForm Perimeter), or Open-Shell's `StartMenu.cpp` (confidential header).
- [x] MIT code (PowerToys, TaskbarX, Files, ModernFlyouts) is usable only with attribution — if any is borrowed.
- [x] ManagedShell / RetroBar — **no code borrowed** (the tray and app-bar findings are notes only); `NOTICE` says so explicitly.
- [x] windows-capture, Flow Launcher, windows-rs — **no code borrowed**; `NOTICE` says so.
- [x] Seelen UI is **AGPL-3.0** — ideas only, no code; `NOTICE` says so. Impossible OS (GPL-3.0, token values only) is listed there too.

## Review fixes (2026-12-31)

A code review of the Windows-facing code (the 213 pure-logic tests do not
reach it) found 16 real defects. All fixed in the shell and the wallpaper host:

- [x] **Pause on desktop focus** — `foreground_covers_the_screen` now skips
  `Progman` / `WorkerW` / `SHELLDLL_DefView` and tests each monitor
  (`EnumDisplayMonitors` + `GetMonitorInfoW`) instead of the virtual-screen
  union.
- [x] **Null duplication after a failed reopen** — `Capture::grab` re-tries
  `reopen()` and returns `None` while `duplication` is null.
- [x] **Refresh skipped only the static items** — the skip list is now the last
  drawn frame's full item list (`last_items`: dock, status pills, notification
  card, widgets, open panels).
- [x] **Changed rects dropped whole at glass** — `Capture::subtract_rect` cuts
  the glass rectangles out of each dirty rect instead of discarding it, and the
  dirty-rect buffer is sized from `GetFrameDirtyRects` (no 64 cap).
- [x] **Notification click target never resized** — it is resized with the card
  and hidden when the last note is dismissed.
- [x] **Window screenshot header vs pixels** — the rect is clamped to the
  screen before both the crop and the PPM header.
- [x] **Ctrl+Alt+B changed the process cwd** — the file panel keeps its own
  `FILE_DIR` path; `set_current_dir` is gone.
- [x] **Quit hotkey did not end the loop** — the shell wndproc handles
  `WM_CLOSE` → `DestroyWindow`, `WM_DESTROY` → `PostQuitMessage(0)`, and the
  loop breaks on `WM_QUIT`.
- [x] **Ctrl+Alt+Up went to the bottom-left** — left/right use a 2×1 grid,
  up/down a 1×2 grid.
- [x] **Rounded corners checked only `layered`** — `has_region` (`GetWindowRgn`)
  and `cloaked` (`DWMWA_CLOAKED`) are read too.
- [x] **Overview listed Bilva's own element windows** — every element handle
  (dock, start rows, search, notify, pill) is filtered.
- [x] **A game on one monitor was not detected** — covered by the per-monitor
  pause check above.
- [x] **Screenshots were the start-up desktop** — a fresh grab happens when a
  screenshot is requested.
- [x] **README said one binary / one process** — corrected: two binaries.
- [x] **Both apps registered Ctrl+Alt+Shift+Q** — the shell falls back to
  Ctrl+Alt+Shift+X when the host owns Q.
- [x] **The shell never paused** — it now reads `SHQueryUserNotificationState`
  and skips drawing while `pause::should_pause` says so.
- [x] **README said the shell features were "not yet UI"** — the status block
  now says they are glass surfaces in the shell.

The dirty-rect subtraction now has four unit tests in `bilva-shell/src/capture.rs`
(no overlap, a glass rect in the middle, a full-screen rect, overlapping glass
rects), and the pause decision moved into `bilva::pause`: `is_desktop_class`
(Progman/WorkerW/SHELLDLL_DefView) and `covers_any_monitor` (a game on one
monitor), 3 more tests — the host calls them.

## Review 2 fixes (2026-12-31)

A second review of the shell after the first fix batch. Fixed:

- [x] **File panel navigation did nothing visible** — the panel drew a local
  `file_dir` that Ctrl+Alt+B and the tabs never changed; it now locks `FILE_DIR`
  every frame.
- [x] **Live wallpaper almost never loaded** — `next_poll` was reset just
  before the wallpaper check; one `poll_due` flag per loop now drives every
  periodic check (clock, notifications, config, shader, pause, corners, wallpaper).
- [x] **Clipboard copy would fail** — `OpenClipboard(NULL)` + `EmptyClipboard`
  makes `SetClipboardData` fail; the shell window handle is passed now.
- [x] **Clicking the pill opened search without its input window** — the pill
  click now shows the `BilvaSearch` window and gives it the foreground.
- [x] **Start menu rows 7 and 8 were invisible extras** — one row per app
  (`APPS.len()`), not eight.
- [x] **The OSD-triggered flyout never closed** — it closes itself after 3 s;
  the hook now also requires a CoreWindow / XAML-island class, so a normal
  window titled "Volume" is left alone.
- [x] **Notification click window not resized when a note expires** —
  `sync_notify_element` runs on expiry too (shared with the dismiss path).
- [x] **Rounded corners: `GetWindowRgn(fg, null)`** — `GetWindowRgnBox` now
  decides whether the window has a region. (Elevation is still not checked:
  it needs a token query.)
- [x] **Window and area screenshots could be the start-up desktop** — both take
  a fresh frame first, like Ctrl+Alt+S.
- [x] **The shell paused drawing but left its windows up** — the overlay, the
  element windows, the dock and the start rows are hidden while paused and
  restored after.
- [x] **Dock element windows moved every frame** — moved only when the layout
  changes.

Checked and found **not** a bug: the published wallpaper frame is RGBA already
(the host swaps BGRA → RGBA in `publish_frame`).

**Done since 2026-12-31:** the folder listing is cached (re-read on a folder or
sort change, or every 2 s) and the shared wallpaper frame carries a sequence
counter (odd while the host writes; the shell skips a torn frame).

Not done from the review: uploading only changed backdrop rectangles, copying
only changed capture regions, publishing only when a shell is listening,
reusing the wallpaper texture, the CI for the three app crates.

**Split 2027-01-02:** `bilva-shell/src/main.rs` went 7,579 → 862 lines; the
code moved to `win.rs` (Win32 structs + extern blocks), `winrt.rs` (tray
callback, GSMTC, notifications), `atlas.rs` (TextAtlas, fit_px, text_sdf),
`items.rs` (make_items, card_rows, notification_items, glass_rects,
fade_slide, item_on_monitor), `shots.rs` (screenshots, icons, crop,
downscale, JPEG, mean), `sources.rs` (wifi, weather, battery, volume,
brightness, clock, foreground, menu bar text), `wndprocs.rs` (every
window procedure, element windows, app bar, state refresh) and
`shell.rs` (shell_main + the `-crx` preview). Each module starts with
`use super::*;` (the constants stay in main.rs) and main.rs re-exports them
with `use <mod>::*;`.

**Shell struct refactor 2027-01-02 (step 1):** the 76 loose `static`s of
main.rs (every `AtomicBool` / `AtomicUsize` / `AtomicIsize` / `Mutex<…>` the
shell kept as globals) are fields of one `Shell` struct in `state.rs`, with
one `pub(crate) static SHELL: Shell = Shell::new()` — the code reads
`SHELL.start_open.load(…)` instead of `START_OPEN.load(…)`. The two `NotifyCb`
COM statics stay plain statics. main.rs is 687 lines now. **Step 2 (open):**
pass `&Shell` into the per-surface functions (or make them methods on
`Shell`), so `shell_main` (still one ~3.3k line function in `shell.rs`) can
split.

## From the BubuOS reverse-engineering (2027-01-01)

Read from the closed BubuOS 1.8.2 app: the reverse-engineering report of its
installer and the shader compiled into the exe —
[`FINDINGS/bubuos-app-1.8.2.md`](FINDINGS/bubuos-app-1.8.2.md) and
[`FINDINGS/bubuos-glass-embedded.md`](FINDINGS/bubuos-glass-embedded.md). None
of this is MIT code; it is design knowledge. What it confirms: Bilva's overlay
ex-style (`0x082800A8` = LAYERED | TRANSPARENT | NOREDIRECTIONBITMAP |
TOOLWINDOW | NOACTIVATE | TOPMOST) is bit-for-bit BubuOS's, and the
`GlassElement` windows (`0x08280088`) match its 10×10 input helpers.

Open items it suggests:

- [x] **Re-test `WDA_EXCLUDEFROMCAPTURE` with the BubuOS recipe** — **ran
  2027-01-01, `the_bubuos_exclusion_recipe_shows_the_desktop_behind_the_window`
  passes**: a layered window (`0x08080088` = LAYERED | TOOLWINDOW | TOPMOST |
  NOACTIVATE) with `SetLayeredWindowAttributes(0, 255, LWA_ALPHA)` and
  `SetWindowDisplayAffinity(0x11)` reads `magenta 1.000 -> 0.000, nonblack
  0.996` — the capture shows the **desktop behind** the excluded window, not
  black. A window with `WS_EX_NOREDIRECTIONBITMAP` (BubuOS's overlay
  `0x082800A8`, Bilva's overlay) has no GDI surface: painted magenta it is
  invisible in the capture (0/32400 magenta, 32397/32400 nonblack).
  **Still open:** the shell's own overlay is a DComp swap chain on a
  `NOREDIRECTIONBITMAP` window and was measured black when excluded — so the
  remaining question is whether a DComp-presented window can be excluded and
  still leave the desktop in the capture. **Test written 2027-01-01:**
  `tests/windows.rs::an_excluded_dcomp_window_shows_the_desktop_in_the_capture`
  builds the shell's real shape (GlassOverlay window, D3D11 device,
  `DCompositionCreateDevice` → target → visual → composition swap chain cleared
  to magenta → `SetContent` → `SetRoot` → `Commit` → `Present`), excludes it and
  measures magenta/nonblack. **Ran 2027-01-01: passes — `magenta 1.000 -> 0.000,
  nonblack 0.998`, the desktop shows behind the excluded DComp window.**
  **The shell now excludes the overlay and its element windows** and skips the
  glass rects only if the call is refused (`OVERLAY_EXCLUDED`).
- [x] **Re-assert topmost on the overlay** on a timer, and log when it was lost
  (BubuOS does it at four call sites: "topmost state was lost" / "on top
  again").
- [x] **Step aside for fullscreen with `HWND_NOTOPMOST`**: the pause branch drops the overlay's topmost state first, then hides the windows; the resume restores `HWND_TOPMOST`.
- [x] **Draw the liquid merge per piece**: `FlowParams` (n, a[12], b[12]) is a
  uniform at binding 5 of the glass shader; `flow_sd` / `flow_own` are in
  `glass.wgsl` (rounded rects and pills), a pixel owned by a neighbour returns
  early, and `draw_items_flow_to` writes one flow per item. **The dock pills
  use it** (k = 10 css px, every pill a neighbour of every other). The card
  rows (start menu, settings, app switcher, dock menu, search results) flow
  into each other too (k = 6 css px, `flow_row_sets`), and the flows are built
  just before the draw so the list covers every item (an item past the end
  would otherwise inherit the previous item's flow). `gMelt` (`mine`) drops
  the press light and the hairline where pieces joined, `KitFlow` draws the
  joint highlights; the `alone` fade is not needed (a pixel owned by a
  neighbour returns early).
- [x] **An occlusion list of 16 windows** (`fOver[16]`) — `bilva::occlusion`
  (`Occlusion` with `MAX_OVER = 16`, `push` counting the dropped, `covers`,
  `overlaps`; 4 tests). Bilva rounds corners through DWM, so the list is only
  for the day Bilva draws its own frames. **Was:** for the rounded-corner
  pass — BubuOS skips pixels covered by a window in front and mirror-samples
  outside the edge to fill the cut corner; Bilva only calls
  `DwmSetWindowAttribute` on the foreground window.
- [x] **The magnifier** — shape 5 in `glass.wgsl` (a circle) sampling the
  backdrop as a lens: flat in the middle (`p / zoom`), bent towards the rim
  (`smoothstep(0.30, 0.96, rim)`), chromatic split at the rim; the shell draws
  it at the pointer, toggled by **Ctrl+Alt+Z** (zoom 2.5); above zoom 3 the
  lens reads pixels with `textureLoad` (`sample_src_load`) instead of the mip
  chain.
- [x] **The pull gesture** (`PSPull`): shape 7 in `glass.wgsl` — `melt_sd`
  (cubic smooth-min) + `thread_sd` (capsule) melting a thread into the panel's
  bottom edge, drawn as the black shadow shape only (`u.j.x` thread x, `u.j.y`
  pull distance, `u.i.w` melt radius). **Wired:** the notification bubble's
  element window tracks the drag (`SetCapture`, `WM_MOUSEMOVE` with
  `MK_LBUTTON`, `WM_LBUTTONUP`), the loop draws shape 7 at the card with the
  pull distance, and a pull over 40 px opens the panel.
  (BubuOS's `Melt` + `Thread` — the Notification Panel drawn out of the
  bubble; the `uE`/`uH`/`uB` extra melts for drags between windows are not
  ported).
- [x] **The kit fill** — `kit_fill` / `panel_fill` / `dock_day` / `menu_day` /
  `set_lum` / `lum3` in `glass.wgsl`, driven by `u.k.z` (0 off, 1 dock dark …
  1.3 dock light, 2 menu … 2.3 menu light, 3/4 windows, 6/7 buttons, 8 dock
  inner shadows, 9 label): BubuOS's `KitFill` and `PanelFill` numbers. The
  dock pills are layer 1 and the menu bar layer 2. **And** `KitInner`
  (all layers: dock 0.086/0.502·0.86 pairs, buttons, windows, menu) and
  `KitShadow` (dock outline, buttons, the menu's wide + side + outline
  darkening) — the glow size is 1 (no free field for BubuOS's uK.y).
  **And** `KitFlow` (the joint highlights when `flow.n.x > 0.5`, else
  `KitInner`).
- [x] **Shader items**: `uK.x = 10` plain-colour item — shape 4 (`u.i.x >
  3.5`: the tint only, no glass, no shadow); bubble tails in four directions
  (`u.j.z` 2 right / -2 left, `bilva::shapes::bubble_sd_dir` + `TailDir`, 4
  tests); `PanelFill` — the kit layer stack (`u.k.z`, `kit_fill`/`panel_fill`)
  with the start menu and settings cards on the menu layer (2.0).
- [x] **Ask for the integrated GPU with `GpuPreference=1`**: `bilva-shell --prefer-integrated` writes `HKCU\Software\Microsoft\DirectX\UserGpuPreferences\<exe> = "GpuPreference=1;"` and prints that a restart is needed.
- [x] **Everything IPC / SDK** — `everything_search` in the shell loads
  `Everything64.dll` / `Everything32.dll` by name (Flow Launcher's path, no
  DLL at build time): `Everything_SetSearchW` → `SetRequestFlags(0x4)` →
  `SetMax` → `QueryW(true)` → `GetNumResults` / `GetResultFullPathNameW` →
  `Reset` / `CleanUp`; `None` when Everything is not installed, so the file
  walk still runs. `bilva::everything::escape_query` (quotes a phrase, strips
  inner quotes, 4 tests). **Was:** Bilva's search ranks the dock
  names only).
- [x] **Per-part frame-time logging**: the shell prints `fps, glass draw ms/frame, N items` every 30 s (was 5 s until 2027-01-02, when the log was quieted).
- [x] **Private fonts** with `AddFontMemResourceEx`: the shell registers the TTF with the process at start-up.
- [x] **A single-instance mutex** (`BilvaShellRunning`): a second start prints and exits.
- [x] **Natural-language commands** in Quick Search: `src/commands.rs` parses `volume 40`, `brightness 70`, `timer 10 minutes`, `dark mode` / `light mode`, `mute`, `close Chrome` (5 tests); Enter prints the parsed command — the actions themselves are not wired yet.
- [x] **The update flow** written down: `DISTRIBUTION.md` §6 — `version.txt` on
  the release page, the SHA-256 from the release checked before running, no
  other host. (The check itself is not coded yet.)
- [x] **`SHAppBarMessage`** for the menu bar: the bar is a real app bar now
  (`register_appbar`, `AppBarData` 48 bytes, `ABM_NEW`/`QUERYPOS`/`SETPOS`/
  `REMOVE`).

## From the maintained-project review (2027-01-01)

Read: [FINDINGS/windows-capture.md](FINDINGS/windows-capture.md),
[FINDINGS/seelen-ui.md](FINDINGS/seelen-ui.md),
[FINDINGS/retrobar-managed-shell.md](FINDINGS/retrobar-managed-shell.md),
[FINDINGS/flow-launcher.md](FINDINGS/flow-launcher.md),
[FINDINGS/windows-rs.md](FINDINGS/windows-rs.md).

- [x] **Process move rects before dirty rects**: `bilva-shell/src/capture.rs`
  calls `GetFrameMoveRects` (slot 10) first and copies each block with
  `bilva::capture::apply_move` (3 tests), then the dirty rects.
- [x] **Overview previews: `PrintWindow`, not Windows Graphics Capture** —
  decided 2027-01-02: the thumbnail array (binding 6) already exists and
  `PrintWindow(PW_RENDERFULLCONTENT)` into a 32-bpp DIB fills it on open for
  the overview tiles, the app switcher chips and the tray card icons; a WGC
  session per window would add a second capture API and its own
  `AccessLost`/recreate loop for the same picture (Seelen UI's issue #2168 —
  `PrintWindow` on every window — is why the captures happen **once on open**,
  never per frame).
- [x] **Tray via `ITrayNotify`** — `tray_icons()` in the shell: `CoInitializeEx`,
  `CoCreateInstance` of `TrayNotify` `{25DEAD04-…}` for `ITrayNotify`
  `{D133CE13-…}`, a static `INotificationCB` (QueryInterface/AddRef/Release/
  Notify) whose `Notify` reads `NOTIFYITEM.icon_text`, `RegisterCallback`
  (slot 3) → `EnableAutoTray(false)` → `EnableAutoTray(true)` (slot 6) →
  `Release` (slot 2); the startup log prints `tray: N icon(s)` and the texts.
  **The menu bar 2027-01-01:** the first three icon names as status pills
  (`fit()` drops what does not fit), or `tray 0`. **And a tray card
  (Ctrl+Alt+N):** the texts as rows (atlas rows 30..=37, `TEXT_ROWS` then 44, now 54),
  on the menu kit layer, fading in on the shared clock and flowing into each
  other. **And the icons 2027-01-01:** the callback keeps each `HICON`
  (`TRAY_HICONS`), and opening the card draws it into a 32×32 DIB with
  `DrawIconEx(DI_NORMAL)` → RGBA → the thumbnail array, so each row has a 24 px
  icon chip (`tray card: N icon(s) drawn`). **Not done on purpose:** the
  pinned system-icon GUIDs and `ShellServiceObject` — both are for a shell
  that *replaces* the taskbar/tray; Bilva only reads the icons, so the
  callbacks (`Notify` events) are enough.
- [x] **`SHAppBarMessage`** — `ABM_NEW`/`QUERYPOS`/`SETPOS`/`REMOVE` with the
  `APPBARDATA` struct (the v3 callback is not needed: no auto-hide).
  **Was:** the `APPBARMSGDATAV3` callback and
  `AppBarWindow` base from ManagedShell as the reference (the open item above).
- [x] **Search**: Everything SDK/IPC, then Windows Index over OLE DB
  (`SystemIndex`), then the directory walk — the Flow Launcher split
  (`FINDINGS/flow-launcher.md`). **The walk backend is in 2027-01-01:**
  `bilva::filesearch` (depth 4, 20 000-entry budget, skips hidden/AppData/
  node_modules/target/Windows, scores 100 exact / 80 prefix / 60 substring /
  30 subsequence; 4 tests) and Quick Search falls back to it when no app
  matches (walks `%USERPROFILE%`, prints the top 5, opens the first).
  **And 2027-01-01:** the Everything SDK lookup runs before the walk
  (`everything_search`, `bilva::everything::escape_query`).
  **The Windows Index is deliberately not built:** it would mean an OLE DB
  client plus a `SystemIndex` SQL query builder for the worst of the three
  indexes (the flow-launcher findings are written up if it is ever wanted).
- [x] **Taskbar guard** — **not needed in v1**: Bilva does not hide the native
  taskbar, so nothing can bring it back. The protocol to copy if a taskbar
  replacement ever ships (Seelen UI: `WH_CALLWNDPROC`, suppress
  `SWP_SHOWWINDOW` in `WM_WINDOWPOSCHANGING`, fail open on the PID) is written
  up in `FINDINGS/seelen-ui.md`. **Changed 2027-01-02:** the shell now hides
  the taskbar (`ShowWindow(SW_HIDE)` on `Shell_TrayWnd`) and restores it on a
  clean exit, in the crash handler and after a panicking shell thread — so
  there is still no guard process; a hard kill leaves it hidden.
- [x] **`windows-rs`: not adopted for v1** — decided 2027-01-02. The FFI is
  hand-written but small and every vtable slot and IID used is now named in a
  comment beside it (DComp/DXGI in `tests/windows.rs`, `ITrayNotify`,
  `ITrayNotify`'s callback, GSMTC and `UserNotificationListener` in the shell),
  and the interfaces were checked against the SDK IDL / the windows crate's own
  metadata rather than guessed. `windows-bindgen` per module would add a
  generated-code dependency and a second `windows` version beside wgpu's own
  crate for no new capability; revisit if a vtable bug shows up
  (`FINDINGS/windows-rs.md` keeps the notes).
- [x] **Elevated windows**: the policy is skip and say so — `round_foreground`
  logs `rounded corners refused for <hwnd> (elevated window?) — skipped` once
  per window when `DwmSetWindowAttribute` returns an error.

## From the "glass demo, not an OS" review (2027-01-01)

The critique: nothing in the shell is always there and always right — the
surfaces are hotkeys, the data is written into the code, and no window event
ever reaches the shell. Started on the shortest path it names.

- [x] **A state store fed by events**: `bilva::state` (`ShellState`, `WindowInfo`:
  windows in z-order, the focused one, `running_apps`, `windows_of`; 5 tests).
  The shell installs `SetWinEventHook` for `EVENT_SYSTEM_FOREGROUND`,
  `EVENT_OBJECT_CREATE`, `EVENT_OBJECT_DESTROY` and `EVENT_OBJECT_NAMECHANGE`
  (they post `WM_APP_STATE`), rebuilds the state on the event instead of on the
  500 ms poll, and the menu-bar title and the overview read from it. The app
  name comes from `QueryFullProcessImageNameW`.
- [x] **Dock grammar**: press (`DOCK_PRESSED`), drag to reorder (`DOCK_ORDER`,
  the icon swaps slots under the pointer and the dock list is rebuilt), click
  launches (only when the press did not move), right-click reports the app.
- [x] **Hover and press animation**: the pressed dock pill uses the shader's press light (`uJ.x = 1`, radius 0.6·size); the search panel fades and slides in on a tween. The other panels still appear at once.
- [x] **The real sources**: tray via `ITrayNotify`, notifications via
  `UserNotificationListener`, media via GSMTC; search: Everything, Windows
  Index, then a walk. **Done 2027-01-01:** volume via winmm `waveOutGetVolume`
  and brightness via dxva2 `GetMonitorBrightness` — the flyout's level bar is
  the real master volume, and opening it logs both values; the menu-bar wifi
  pill reads `InternetGetConnectedState` (wifi/offline) and the battery pill
  adds `+` while charging (`GetSystemPowerStatus` flag 0x08); the search walk
  is `bilva::filesearch`. **The tray 2027-01-01:** `tray_icons()` via
  `ITrayNotify` (see the tray item), the menu-bar names and the tray card with
  icons. **Media 2027-01-02:** GSMTC `now_playing()` on a worker thread (see
  the surfaces item). **Notifications 2027-01-02:** `UserNotificationListener`
  on the same worker thread: statics `FF6123CF-…` → `get_Current` (slot 6) →
  listener `62553E41-…`: `GetAccessStatus` (7), `RequestAccessAsync` (6) when
  not allowed (the consent dialog is the user's), `GetNotificationsAsync(1)`
  (10, `NotificationKinds::Toast`) → `IVectorView.get_Size` (slot **7** — the
  WinRT ABI does not flatten `IIterable<T>`; slot 8 is `IndexOf` and faulted); a change is
  logged (`windows notifications: N`) and becomes a note
  (`Windows: N notification(s) in the action centre`). The panel still shows
  no per-app text: the toast XML (Visual → binding → text) needs the
  NotificationVisual interfaces, not wired yet. That is the one place the
  item stops short: the count is real, the toast text is not read.
- [x] **A right-click menu on the dock icon**: a glass card above the icon with
  two rows ("Close windows" — posts `WM_CLOSE` to every window of the app from
  the state store; "Hide from dock" — removes it from `DOCK_ORDER`, the dock
  and the exe list), two hidden element windows shown over the rows, closing
  after 5 s without a click.
- [x] **Running indicator**: a small dot under each dock icon whose app has a
  window right now, read from the state store (so it follows the window events).
- [x] **A tween on one clock**: `bilva::anim::Tween` (value chases a target at a speed, `eased()` smoothstep; 5 tests), stepped once per frame with `frame_dt` — the search panel is the first user.
- [ ] **One event loop, one wgpu version, one adapter, one overlay per
  monitor** — then the backdrop can be live.
  **Plan 2027-01-02** (the last engineering item; it is a merge, not a
  feature, and every step needs the user's GPU to verify):
  1. **One wgpu version — DONE 2027-01-02:** `bilva-wallpaper` moved 0.19 → 31:
     `entry_point: Some(..)` + `compilation_options` + `cache` on both
     pipelines, `multiview` → `multiview_mask`, `bind_group_layouts:
     &[Some(bgl)]` + `immediate_size: 0`, `ImageCopyTexture` →
     `TexelCopyTextureInfo` and `ImageDataLayout` → `TexelCopyBufferLayout`
     (and `ImageCopyBuffer` → `TexelCopyBufferInfo`), `Maintain::Wait` →
     `PollType::wait_indefinitely()`, `get_mapped_range()` → `Result`,
     `DeviceDescriptor` + `..Default::default()`, `request_device` one
     argument, `request_adapter` → `Result`, `SurfaceConfiguration`
     `view_formats` → `color_space: Auto`, `TextureDescriptor` +
     `texture_binding_view_dimension: None`, and
     `InstanceDescriptor::new_without_display_handle()` (no `Default` in 31).
     **Verified 2027-01-02:** `cargo check` on `bilva-wallpaper` passes after
     the eight follow-up fixes (apply_limit_buckets, get_default_config for the
     dropped `is_srgb`, view_formats, depth_slice, multiview_mask,
     MipmapFilterMode).
  2. **One adapter — same GPU 2027-01-02:** the shell now requests
     `PowerPreference::HighPerformance` like the wallpaper host (it used
     `Default`, which on the laptop picked the Intel UHD while the wallpaper
     sat on the RTX 3050); `BILVA_LOW_POWER=1` takes the integrated one
     instead, and the quality path still follows the device type it got. **Left:**
     one `Instance` + one `Adapter` + one `Device` in one process (with step
     3), so the wallpaper texture can be sampled by the glass directly and
     Spike H's shared-memory path becomes a shared texture.
  3. **One event loop — in-shell host 2027-01-02:** the wallpaper host's
     window, slot, timers and wndproc moved out of the binary into
     `bilva_wallpaper::host` (`create(renderer) -> hwnd`,
     `run_message_loop(hwnd)`), and `Renderer::from_device(device, queue,
     format)` builds the shoreline renderer on a device the caller owns. The
     shell hosts it behind **`BILVA_WALLPAPER_IN_SHELL=1`**
     (`run.ps1 -InShell`): same process, same wgpu instance, same adapter and
     device, and the shell's own `PeekMessageW` loop dispatches the wallpaper
     window's `WM_TIMER` (the host keeps its timers). **Ran on the machine
     2027-01-02:** `[wallpaper] progman=… defview=… worker=…`, `1 monitor
     window(s)`, `[shell] wallpaper hosted in the shell, window 0x…`, and the
     shoreline behind the icons on the RTX 3050 (the same adapter as the
     glass: `adapter … (HighPerformance)`). **Now the default:**
     `run.ps1` starts one process (`-Separate` keeps the old two-process
     start; `BILVA_WALLPAPER_IN_SHELL=0` turns the host off).
     **The in-shell crash 2027-01-02:** the shell died with `0xC0000409`
     (stack-buffer fastfail) inside `WinHttpOpen` when the weather was fetched
     on the message-pump thread while the hosted wallpaper's 16 ms timer was
     dispatching there; on a worker thread the same call works. The weather
     fetch now runs on the GSMTC worker thread (it blocked the frame loop
     anyway) and the in-shell mode runs — loops, `set_wallpaper`, the live
     wallpaper on the dock, the weather line. The 16 MB shell stack thread
     (the first theory) stayed in.
  4. **One overlay per monitor — written 2027-01-02:** the shell enumerates
     the monitors (`EnumDisplayMonitors` + `GetMonitorInfoW`, primary first)
     and for every monitor after the first creates its own click-through
     overlay window, a wgpu surface and a `GlassRenderer::from_device` on the
     same device; each frame the same items are drawn on it translated into
     that monitor's local pixels (`item_on_monitor`: centre, clip rect and
     press point move by the monitor origin, the window size becomes the
     monitor's), the flows carry over (they are offsets). Shown and
     `WDA_EXCLUDEFROMCAPTURE`-excluded like the primary. The maths is in
     `bilva::monitors` (`virtual_screen`, `overlay_rects`, `to_local`/
     `to_screen`, `contains`, 2 tests). **Not run on a second monitor** — the
     machine has one, so this path is written and parse-checked only; the
     secondary overlays have no backdrop capture of their own yet (the
     capture is the primary's output).
  `BILVA_REFRESH_MS` already gives a live backdrop through Desktop Duplication
  with dirty-region uploads, so this item is about the architecture, not the
  picture.
- [x] **Persist the dock order**: `dock.txt`, one app index per line; loaded at start (validated as a permutation), written on exit.

## From the BubuOS decompile (2027-01-01)

Read from `decompiled/bubuos-decompiled.c` (alphamax7/BubuOS-reverse-engineering,
Ghidra 12.2, full analyzer set) — APIs BubuOS calls and Bilva never mentions:
[`FINDINGS/bubuos-decompiled.md`](FINDINGS/bubuos-decompiled.md).

- [x] **Overview thumbnails with `PrintWindow(hwnd, hdc, 2)`** — `capture_window_thumbnail`
  in the shell (GetWindowRect, reject < 64 or > 4096, 32-bpp top-down DIB,
  `PrintWindow(…, PW_RENDERFULLCONTENT)`, `GdiFlush`, BGRA→RGBA, scaled to
  512×288); the renderer has an 8-layer thumbnail texture array (binding 6,
  `set_thumbnail`), the shader samples it when `u.k.y = layer + 1`, and the
  overview captures each window once when it opens. **Was:** BubuOS's recipe
  (`FUN_14012a0c0`): GetWindowRect → reject w/h < 0x40 or > 20000 → 32-bpp
  top-down DIB → `PrintWindow(…, PW_RENDERFULLCONTENT)` → `GdiFlush`; scale with
  `SetStretchBltMode(hdc, HALFTONE)` + `StretchBlt` (`FUN_140140150`). One
  texture per tile (texture array) — the plan in the overview item above.
- [x] **`SHAppBarMessage` for the menu bar** — `register_appbar`: `ABM_NEW`,
  `ABM_QUERYPOS`, `ABM_SETPOS` (top 56 px), `ABM_REMOVE` on exit; the log says
  `menu bar app bar registered (top 56 px)`.
- [x] **Natural sort in the file panel** — `bilva::filemanager::natural_cmp`
  (digit runs compared as numbers, the rest case-insensitive; `file2` before
  `file10`, `file007 == file7`), 2 tests. Pure Rust, so it sorts the same on
  every machine as `StrCmpLogicalW` does.
- [x] **Wi-Fi SSID and signal** — `wifi_status()` in the shell: `WlanOpenHandle` →
  `WlanEnumInterfaces` → the connected interface → `WlanQueryInterface(…, 7)`,
  `WLAN_CONNECTION_ATTRIBUTES`: SSID length at 520, SSID bytes at 524, signal at 576 (the first version forgot the 4-byte wlanConnectionMode and read 516/520/572); the menu-bar pill shows
  the SSID (12 chars) or `wifi` / `offline`.
- [x] **`SystemParametersInfoW`**: `SPI_GETDESKWALLPAPER` (0x73) prints the
  desktop wallpaper path at start-up; `SPI_GETCLIENTAREAANIMATION` (0x1042)
  makes every tween complete in one frame when animations are off.
- [x] **Idle + session events** — `GetLastInputInfo` (idle seconds in the 5 s
  profile line), `WTSRegisterSessionNotification` (`WM_WTSSESSION_CHANGE`:
  lock → the lock screen surface on, unlock → off), and
  `RegisterPowerSettingNotification(GUID_ACDC_POWER_SOURCE)` (`WM_POWERBROADCAST`
  logged); both unregistered on exit.
- [x] **`ShowWindowAsync`** for the overlay's show/hide (a hung app cannot block
  the shell) and `IsIconic` for the dock dot (a minimised window's dot is 6 px
  instead of 8); `IsZoomed` is wrapped in `window_flags`.

## From Impossible OS (2027-01-01)

[`FINDINGS/impossible-os.md`](FINDINGS/impossible-os.md) — a from-scratch OS whose
desktop follows Windows 11; GPL-3.0, so numbers and recipes only.

- [x] **A design token file**: `bilva::tokens` (Radius, Size, spacing, Motion,
  Elevation, TypeScale with Impossible OS's numbers; 4 tests), `Tokens::from_json`
  reads a flat `tokens.json`, `to_json` writes it; the shell loads `tokens.json`
  if present and takes the tween speed from `motion.normal_ms`.
- [x] **Cached acrylic** — `bilva::dirty` (`changed_box` = the bounding box of
  the differing pixels, `expand`, `blur_patch` = 6 × radius, `is_worth_patching`;
  5 tests): the shell compares the new capture with the previous one and
  uploads only that patch (`GlassRenderer::update_backdrop_region`), the whole
  frame when the patch is over half the screen, and **nothing at all when the
  desktop is still**.
- [x] **Centre-sampled shadow mask** — `bilva::shadow` (`mask_index`,
  `ShadowMask::new/sample`: `band` top rows, one centre sample, `band` bottom
  rows; 4 tests). Bilva's shadows are analytic in the shader, so this is the
  cached-mask piece for a CPU-side shadow; the elevation table is
  `bilva::tokens::Elevation` (control [1,2,20] … window active [16,32,94]).
- [x] **Work area = screen − taskbar** — `bilva::geometry::work_area` (1 test).
  **Window placement** — `bilva::placement` (`Placements`, `Placement::checksum`
  FNV-1a, text round-trip, a corrupted line dropped, `clamp_to_screen`; 4
  tests): the shell restores `placements.txt` on start (clamped) and writes it
  on exit. Snap and maximise do not go through `work_area` yet.
- [x] **State rules written down** in `DESIGN.md` (status never colour alone;
  destructive never a red button; the focus ring never for mouse focus; motion
  83 / 167 / 250 ms) with the token table and the two spec pages as the
  frontend checklist.
- [x] **The two spec pages as the frontend checklist** — `DESIGN.md` lists the
  control states and every surface from `controls.md` / `shell.md`.

- [x] **Screenshot review fixes 2027-01-02** (from the first in-glass screenshot): the early demo items (centre panel, pill, speech bubble) are gone from `make_items` — only the menu bar pill, the widget card and the menu bar text remain; the menu bar's four status pills now carry labels (atlas rows 39..=42: tray, wifi, battery, clock; `TEXT_ROWS` 40 → 44 in shell and shader); the dock chips draw the app icons (thumbnail layers 9..=14, `exe_icon_rgba` via `SearchPathW` + `SHGetFileInfoW`); the widget default moved to (40, 90) so it no longer sits under the menu bar text.

- [x] **Architecture pass 2027-01-02:** a `[shell]` section in `bilva.toml` (and a separate `shell.toml` that overrides it) for `dock_icon_scale`, `menu_icon_size`, `hide_taskbar`, `soak_ms` — `bilva::config::ShellConfig` with range checks and two tests; the dock icons are larger by default (0.55 → 0.72 of the chip) and the menu bar icon 22 → 26 px; the text atlas is now updated per row (`TextAtlas` + `GlassRenderer::set_sdf_row`): a clock tick used to re-SDF and re-upload all 44 rows (20 MB) every minute, now only the changed rows are redrawn; `MANUAL_TESTS.md` is the checklist for the machine; FINDINGS.md records the wgpu tracker pitfalls (the 1 s `get_current_texture` stall after a dropped frame, #11502 configure-per-resize, `DxgiFromVisual` below child windows).

- [x] **UI bugs 2027-01-02 (from the screenshots + the code):** (1) the notification card was drawn last, over the lock screen, the settings card and the file panel — it stays last only because the lock screen now draws after it; (2) the tray card, the settings card and the file panel shared the notification card's corner (x width-350..width-10, y 64..) and overlapped it — they now start below it (`notes_bottom`); (3) the lock screen card was drawn *before* the start menu, settings, file panel and overview, so those panels showed on top of the lock screen — the lock block now draws after everything except the dock menu; (4) the app switcher listed the shell's own element windows (`Bilva Notify` 340x88 and the full-screen `Bilva Select` pass the title + 80 px size test in `refresh_state`) — `refresh_state` now skips every window of its own process. **Fixed 2027-01-02 (third pass):** the top-right cards now stack — notification card, then the tray card, PC Settings and the file panel below it (`tray_top` / `settings_top` / `files_top`, clamped to the screen); the tray card with 0 icons draws a small card with "no tray icons" (atlas row 43); the widget's date / weather / music rows are 36 px apart with 30 px boxes (they just touched before).

- [x] **Z-order 2027-01-02 (second pass):** the dock pills and the dock app icons were pushed *after* the magnifier lens and after the lock screen, so the dock drew over both (the lens moving across the dock disappeared behind the chips, and the dock showed through the lock screen). Order is now: every surface → notification card → dock (pills, icons, dots, menu) → lock screen → magnifier → draw. The dock's icons still follow `dock_laid` (same geometry as the pills) and stay under the dock menu, the running dots and the loupe.

- [x] **UI deep pass 2027-01-02 (4 more bugs):** (1) the pause branch hid the dock and start row windows but not the settings, app switcher and dock-menu row windows — those element windows stayed over a full-screen app; now hidden and restored on resume. (2) the click element that toggles quick search sat at the old demo pill's rect (560,730 160x60) where nothing is drawn any more — an invisible hit target; it now covers the menu bar pill (width-340, 12, 320x44). (3) the search input window (400x40 at y = height*0.28+10) hung 24 px below the drawn 660x52 search field; it is now 640x44 centred in the field. (4) the app switcher's 28x28 preview chip sampled 512x288 thumbnails, squashing them 1.78x vertically; the chip is 44x25 (16:9). Checked OK: the dock icon canvas (32x32 stretched to 512x288, shown in a square chip — the two stretches cancel), the notification element rect vs the card, dock/start/dock-menu element rects, status pill widths (64+80+56+84+3x12 = 320 = the bar).
