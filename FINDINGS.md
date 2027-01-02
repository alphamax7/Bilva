# Bilva — findings from three sources

Date: 2026-12-31. Method: read the code and docs only; nothing was built or run.
Sources:

1. `https://github.com/alphamax7/Bilva` — the target repo (empty Cargo skeleton, Apache-2.0)
2. `https://github.com/Hellomyfriend19/BubuOS` — a glass shell for Windows, C++/D3D11/D2D/DirectComposition
3. `https://github.com/unknown-xenon-star/ascii_wave` — wgpu ASCII shoreline wallpaper for the Windows desktop
4. `https://themia.app/blog/best-free-windows-desktop-customization-tools/` (Themia, 21 Apr 2026) — a survey of 10 free Windows customisation tools

Companion documents:

- [`FINDINGS/`](FINDINGS/README.md) — one file per tool in the Themia list, read repo by repo, issues included
- [`PROBLEMS.md`](PROBLEMS.md) — the 15 problems this design will hit, each with ordered solution steps
- [`TODO.md`](TODO.md) — the phased plan

---

## 1. BubuOS

### What is actually in the repo

| path | what it is | licence |
|---|---|---|
| `shader/glass.hlsl` | the whole glass shader, 416 lines, D3D11 pixel shader | MIT |
| `examples/web.html` | 62-line WebGL2 harness that runs that shader on a canvas | MIT |
| `docs/glass.js` | the same shader auto-translated to GLSL ES 3.00 | MIT |
| `tools/build_web.py` | HLSL → SPIR-V → GLSL translator (glslangValidator + spirv-cross) | MIT |
| `docs/index.html` | the marketing site, which also runs the shader live | MIT |
| `docs/BubuOS-Setup.exe` | the built app, 4.9 MB | **not** MIT |

Later (2027-01-01): a static reverse-engineering report of the installer and
the shader compiled into the app were read — see
[`FINDINGS/bubuos-app-1.8.2.md`](FINDINGS/bubuos-app-1.8.2.md) and
[`FINDINGS/bubuos-glass-embedded.md`](FINDINGS/bubuos-glass-embedded.md). The
embedded shader is a newer build with a `Flow` neighbour buffer (the liquid
merge, drawn per piece), `KitFlow`, a magnifier (`PSLoupe`), the pull
(`PSPull`) and a frame pass with an occlusion list.

`NOTICE.md` is explicit: the MIT licence covers `shader/`, `examples/`, `tools/`, `docs/glass.js` and `docs/index.html` only. **The app source is not public** — the README's "build it yourself" instructions point at `build.bat`, `BUILD.txt`, `installer/BubuOS.iss`, `fonts/`, `art/`, `cursors/`, `sounds/` and `gen_res.py`, none of which are in the repository. So the only thing that can be reused is the shader and its web harness. That is enough: the shader is the interesting part.

### What the app is (from the README)

- C++ with Direct3D 11, Direct2D, DirectComposition. One window, click-through, on top.
- The backdrop is **DXGI Desktop Duplication** of the screen, changed parts only; the app's own window is excluded from the capture so the glass never sees itself.
- The shader runs once per glass item into a transparent premultiplied monitor-sized layer; Direct2D draws icons and text on top.
- The shader is **hot-reloaded from `glass.hlsl` next to the exe**.
- Shell features: dock (magnification, bounce, reorder, minimise-to-dock), menu bar, widgets (clock/calendar/weather/battery/music), Quick Panel, overview (`Win+Tab`), app switcher, screenshots, notification panel, file manager with tabs, per-app rounded window corners, quick search (`Alt+Space`).
- Stated limits: primary monitor only, no rotated screens, Windows 10 2004+.
- Safety design: a second process restores the taskbar if the app crashes; it steps aside for fullscreen apps.

### Techniques worth borrowing from `glass.hlsl`

1. **SDF glass with a squircle corner.** `sdRoundRect` blends a circular corner into a superellipse (`n = 2 + 0.96k`) only in the corner region; straight edges stay cheap.
2. **Refraction as an exponential lens.** `slope = exp(-d_edge / edgeThickness) / edgeThickness` — strongest bend at the rim, dying out within a few pixels. The surface normal comes from the SDF gradient by finite difference; the sample offset is `normal * slope * refractionStrength`. This is the one-line trick that makes a flat rounded rect read as a lens.
3. **Chromatic aberration for free.** The same offset scaled by `(1 ± aberration·4)` for R and B, one tap each, clamped inside the texture.
4. **Blur from the mip chain.** `lod = log2(blur * dpr / 2.2)` picks a mip, then 20 taps on a golden-angle spiral (Vogel disc) smooth it. A "performance mode" (8 taps at `lod + 0.5`) is selected by one flag.
5. **The "reflection spine".** The outermost ~3 px of the rim does not look straight inward; it looks at a *shrunken rectangle inside* the glass, so what the short side reflects runs around the corner and meets the real thing. This is what makes the rim look like it carries colour around corners.
6. **Liquid merging by exponential smooth-min.** `FlowSd` (in the web build) replaces `min` with a log-sum-exp over up to 12 neighbouring rounded rects, with a blend radius `k`. Because the merged shape is one SDF, the refraction runs through the joint with no seam. `FlowOwn` gives each pixel an ownership weight so tint and opacity blend per shape.
7. **Shadows as a normal CDF.** `Cdf(z)` is an Abramowitz–Stegun erf approximation; a soft drop shadow is one call.
8. **One shader, many shapes.** `uI.x` selects rounded rect / pill thumb / text (SDF from a texture) / speech bubble; `uK.x` selects a preset layer stack (dock, menu, dark window, light window, button …) with measured highlight values.
9. **Premultiplied "over"** output, and a scissor rect per item (`uG`) so only the item's bounding box is shaded.
10. **Glass on other people's windows** (`PSFrame`): draws the corner cut and a single 1-px lit edge, sampling the desktop behind to fill the cut corner — no window content is touched, nothing is injected.
11. **Text as an SDF texture** (`gSdf`, 2 channels: distance and smoothed distance) so text can also be refracted and get inner shadows.

### The web-port trick (`tools/build_web.py`)

`glslangValidator -D -V -S frag -e PSMain glass.hlsl` → `spirv-cross --version 300 --es` → a GLSL ES 3.00 string in `docs/glass.js`. The script then patches three things: `gl_FragCoord` is y-flipped (WebGL counts rows from the bottom, D3D from the top), unused compiler temporaries are given `const` initialisers, and `precision highp`. If Bilva ever wants a browser demo of its glass, this pipeline is ready-made. It also means the shader can be authored once in HLSL and run in three places.

---

## 2. ascii_wave (wgpu-shoreline)

### What it is

A single-binary Windows wallpaper, wgpu 0.19 + ab_glyph + bytemuck + pollster, edition 2021, `MIT OR Apache-2.0`. 1920×1080 as a 240×90 grid of 8×12 character cells, 7 GPU passes: cells → spray → resolve → combine → light → halo → composite, then a blit. ~2,800 lines total.

### The part that is hard to get right: the window sequence

The README documents a 7-step sequence, each step measured against a framebuffer pixel-count test (magenta fill, 100 % = visible):

| variant | visible |
|---|---|
| popup → child of Progman, layered, below DefView, `StretchDIBits` | **100 %** |
| same slot, `UpdateLayeredWindow` | 0 % |
| layered child created directly | `CreateWindowEx` fails |
| parented into the wallpaper `WorkerW` | 0 % |
| non-layered child of Progman | 0 % |

Steps: `SendMessageTimeout(Progman, 0x052C, 0xD, 1)` → create a top-level `WS_POPUP | WS_EX_LAYERED` → flip to `WS_CHILD | WS_VISIBLE`, `SetParent(hwnd, Progman)` → `SetLayeredWindowAttributes` **after** parenting → `ShowWindow` + `SetWindowPos(SWP_FRAMECHANGED)` without touching z-order → slot directly below `SHELLDLL_DefView`, push the shell's `WorkerW` to `HWND_BOTTOM` → paint from `WM_PAINT` with `StretchDIBits` of a top-down 32-bpp BGRA buffer.

And `build.rs` embeds an application manifest declaring Windows 8+ in `supportedOS`. Without it Windows refuses `WS_EX_LAYERED` on child windows, and Windows 11 24H2 will not draw a Progman child that is not layered — the wallpaper is simply invisible. Two practical details from that file: the manifest path is passed to the linker **relative** (a space in a user name splits the link argument), and a copy is written as `<exe>.exe.manifest` as a fallback.

This is the single most valuable artifact in the three sources: it is a measured, reproducible recipe for putting pixels behind desktop icons on current Windows.

### Other borrowables

- **Glyph atlas** rasterised at runtime from `DejaVuSansMono.ttf` with `ab_glyph` into an `R8Unorm` texture — no font atlas shipped, no text shaping dependency.
- **Compute-pipeline layout**: `Rgba16Float` storage textures for light and halo, `Rgba8Unorm` target with `RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_SRC`, a `readback` buffer.
- **Cursor glow** driven by `GetCursorPos` → `ScreenToClient`, passed as a per-frame uniform with the previous sample (a streak).
- **Watchdog**: re-applies the z-order every second via `SetTimer`; the README flags that interval as the first thing to widen if the desktop flickers.
- **Step aside for fullscreen apps** is *not* done here; BubuOS does it.
- **Known ceiling: ~24 fps**, because each frame is rendered, read back to the CPU (8 MB) and blitted. The README says double-buffering the readback is the fix and that nothing else is close to the bottleneck (~10 ms render, ~1.5 ms blit).
- **A footgun to avoid**: frame geometry is duplicated in `consts.rs` and `shaders/prelude.wgsl` and "must agree". In Bilva this should be generated at build time from one source.
- `Cargo.toml` says `MIT OR Apache-2.0` but there is **no LICENSE file** in the repo — only `assets/DejaVu-LICENSE.txt`. Attribution for reuse would have to name the repo and its author, since the licence text is only declared in the manifest.

---

## 3. The Themia list (10 free Windows customisation tools)

| # | tool | licence | what it covers |
|---|---|---|---|
| 1 | Microsoft PowerToys | MIT | FancyZones tiling, PowerToys Run launcher, PowerRename, Color Picker, Keyboard Manager, Always On Top, Text Extractor, Mouse Highlighter |
| 2 | Rainmeter | GPLv2 | desktop widget engine, INI "skins", huge community skin library |
| 3 | Themia | proprietary, free tier (10 widgets / 2 screens) | modern native (Tauri, <10 MB) widgets, visual editor, connected calendar/mail/stocks |
| 4 | Lively Wallpaper | GPL-3.0 | animated wallpapers: video, HTML/JS, GLSL shaders; per-monitor; auto-pause on fullscreen |
| 5 | TranslucentTB | GPLv3 | taskbar clear / blurred / acrylic / opaque, per state (desktop, maximised, Start) |
| 6 | ModernFlyouts | MIT (the article says GPLv3; the repo says MIT) | replaces the volume/brightness flyouts, adds media session info — archived |
| 7 | Open-Shell | MIT | classic (Win7-style) Start menu, skinnable |
| 8 | Nimi Places | donationware, proprietary | icon containers on the desktop (a free Fences), auto-sort rules, folder mirroring |
| 9 | 8GadgetPack | free proprietary | revives the deprecated Win7 gadget platform, 50+ gadgets |
| 10 | Files | MIT | Explorer replacement: tabs, columns, tags, dual-pane |

Honourable mentions: FancyWM (PolyForm Perimeter — source-available, **not** open source; keyboard tiling WM), TaskbarX (MIT, archived; centres taskbar icons).

### What the list tells us

- The **feature surface** of a "desktop customisation suite" is: wallpaper, taskbar, start menu, widgets, launcher, flyouts, icon organiser, file manager, tiling. BubuOS alone covers eight of those nine.
- The **licence split matters**. Rainmeter, Lively, TranslucentTB, ModernFlyouts are GPL — their *code* cannot go into an Apache-2.0 Rust project; only their feature ideas can. PowerToys, Open-Shell and Files are MIT, so code-level borrowing is legally possible (with attribution). Themia, Nimi Places and 8GadgetPack are proprietary: features only.
- Every tool on the list is narrow and does one layer. **The gap Bilva could fill is the opposite: one process, one GPU stack, one look**, with the glass shader as the unifying surface — which is exactly what BubuOS is, minus the open source.
- Two features recur as "expected" and are cheap to copy conceptually: **pause the animated wallpaper when a fullscreen app is up** (Lively, BubuOS) and **per-state taskbar appearance** (TranslucentTB).

---

## 4. The combination: what Bilva could be

Bilva = **one Rust binary that is both the wallpaper renderer and the glass shell**, built on a single GPU stack.

### Layers

```
  ┌─ wallpaper layer ────────────────────────────────────────────┐
  │ wgpu compute passes (ascii_wave) → target texture            │
  │ window: child of Progman, layered, below SHELLDLL_DefView    │
  └──────────────────────────────────────────────────────────────┘
  ┌─ capture layer ──────────────────────────────────────────────┐
  │ DXGI Desktop Duplication (BubuOS) → monitor-sized backdrop   │
  │ (the wallpaper above is inside that capture, so glass        │
  │  refracts the living wallpaper for free)                     │
  └──────────────────────────────────────────────────────────────┘
  ┌─ glass shell layer ──────────────────────────────────────────┐
  │ glass shader (BubuOS glass.hlsl, ported to WGSL)             │
  │ items drawn back-to-front, scissored, premultiplied          │
  │ click-through top-level window, DirectComposition present    │
  └──────────────────────────────────────────────────────────────┘
  ┌─ shell features ─────────────────────────────────────────────┐
  │ dock · menu bar · widgets · quick search · flyouts ·          │
  │ notification panel · overview · rounded window corners        │
  └──────────────────────────────────────────────────────────────┘
```

### Three decisions the sources do not settle

**a) One GPU API or two?** BubuOS is D3D11 + Direct2D + DirectComposition; ascii_wave is wgpu. Options:
- *Two stacks*: keep `glass.hlsl` verbatim in D3D11 and run the wallpaper in wgpu. Cheapest to start, two devices, two sets of textures, a shared-texture copy between them.
- *One stack (wgpu)*: port the ~400-line shader to WGSL (`textureSampleLevel`, uniform buffer with manual padding, `@builtin(frag_coord)`). Then one device, one pipeline cache, and the shader's parameters become one Rust struct. Cost: the HLSL hot-reload path and the D3D11-only PSFrame need rework.
- The WGSL port looks like the right call for a Rust project, and it also unlocks the `build_web.py` route for a browser demo later.

**b) How to present the wallpaper without the 24 fps CPU readback.** Three paths, in order of risk:
1. `StretchDIBits` from a readback buffer (ascii_wave, proven, ~24 fps).
2. Double-buffered readback (ascii_wave's own suggested fix) — likely 40–60 fps.
3. **GPU-only**: present through DirectComposition, as BubuOS does for the glass. Lively's `WinDesktopCore.cs` quotes Microsoft on the "raised desktop" and gives the shape: a **layered child HWND under `SHELLDLL_DefView`**, with `SetLayeredWindowAttributes(bAlpha = 0xFF)` so DXGI can present to it — and wgpu's DX12 backend now has a built-in DComp swap chain (`Dx12SwapchainKind::DxgiFromVisual`). The pieces exist; it is still the first experiment to run (`PROBLEMS.md` §2).

**c) Backdrop source.** Desktop Duplication (BubuOS) gives changed rects and a monitor-sized texture, which matches the "only redraw what changed" design, but it is per-output and the app must exclude its own window. `Windows.Graphics.Capture` is the modern alternative but adds WinRT and a consent path.

### What the combination gives that no single source has

1. **Glass over a living wallpaper.** The wallpaper is already a GPU texture, so the dock can refract the shoreline without going through the capture at all. BubuOS refracts a captured desktop; ascii_wave has no UI. Together: a dock whose rim bends the waves.
2. **The ASCII halo as a light source.** ascii_wave's `light` and `halo` passes produce exactly the kind of edge light the glass shader wants on its rim; the halo texture can tint the glass.
3. **Liquid from the menu bar.** BubuOS's `FlowSd` smooth-union over up to 12 rects is the hard part of "a drop runs out of the menu bar and parts into tiles"; reusing it over the wallpaper makes the drop show bent waves inside it.
4. **Widgets on glass tiles.** Rainmeter/Themia's widget surface drawn with ascii_wave's `ab_glyph` atlas and the same glass shader — no second UI toolkit.
5. **One "step aside" rule for everything.** Fullscreen app → pause wallpaper passes, hide glass, stop capture (Lively's auto-pause + BubuOS's game rule).
6. **A single config**, not one per layer: the glass parameters, the wallpaper constants and the widget list in one file, hot-reloaded the way `glass.hlsl` already is.

### What not to take

- **No web runtime in the engine.** The engine is native (Rust + wgpu on
  Win32); no WebView2, no HTML, no JavaScript. Lively's WebView2 host is also
  where its worst issues came from (1,073 leftover temp profiles, 10.3 GiB).

- Any code from Rainmeter, Lively, TranslucentTB, ModernFlyouts (GPL) and Themia, Nimi Places, 8GadgetPack (proprietary).
- BubuOS's app code — it is not published. Only the MIT shader, the web example, the translator script and the site.
- Apple's design-kit values are the author's own measurements of macOS visuals (`uK` presets); copying them is a design choice, not a licence question, but they should not be presented as Apple assets.
- `docs/BubuOS-Setup.exe`, the background video and the screenshots are explicitly outside the MIT grant.
- FancyWM's code (PolyForm Perimeter forbids distributing competing software) and Open-Shell's `StartMenu.cpp` (its file header says "confidential … not for disclosure or distribution" despite the MIT repo licence).
- Details per tool: [`FINDINGS/`](FINDINGS/README.md).

### Risks

Full list with fixes: [`PROBLEMS.md`](PROBLEMS.md) (15 problems). The short form:

- **Undocumented Win32 surfaces.** The Progman/WorkerW/DefView slotting, `SetWindowCompositionAttribute`, layered child windows and DirectComposition attachment all break between Windows builds; ascii_wave's manifest note and BubuOS's "Windows 10 2004+" are evidence of that. Budget for a per-build test.
- **Layered + composed.** `WS_EX_LAYERED` and DirectComposition are alternative presentation paths; the wallpaper slot that works for a layered child may not accept a DComp visual. Test before designing around it.
- **Two shells fighting.** Replacing the taskbar means Explorer's taskbar still exists underneath; BubuOS keeps a watchdog process to restore it. Any Bilva shell needs the same escape hatch (`Ctrl+Alt+Shift+Q` equivalent, and restore on crash).
- **Multi-monitor and DPI.** Both sources are primary-monitor-only. This is the first feature that will be asked for and it changes the window and capture design.
- **GPU cost.** Two GPU workloads (wallpaper compute + capture + glass) on integrated graphics: BubuOS already ships a lighter shader for iGPUs and only redraws changed regions; the wallpaper must do the same (pause on fullscreen, lower resolution).
- **Licence hygiene.** Bilva is Apache-2.0; MIT code (BubuOS shader, ascii_wave, PowerToys, Open-Shell, Files) is compatible but needs attribution and a NOTICE entry. ascii_wave has no LICENSE file, so attribution must name the repo explicitly.

### Decisions (answered 2026-12-31)

These four were the open questions; they are now settled — Phase 0 of [`TODO.md`](TODO.md).

1. **Both** — one process: the wallpaper behind the icons and the glass shell above the windows.
2. **Windows 11 24H2+ only.** The raised desktop is the layout that was tested; the classic branch (Windows 10 / pre-24H2) stays in the code but is not supported — no matrix row, no testing budget.
3. **Rust + wgpu only.** No D3D11 island: Spike B proved wgpu 31's `Dx12SwapchainKind::DxgiFromVisual` presents below the icons on the Intel UHD, so the glass and the wallpaper share one GPU stack.
4. **A theme system.** The wallpaper is a WGSL shader theme; the ASCII shoreline is the first theme, not the only one.

## 5. What the build taught (2026-12-31)

Everything below was measured on the Windows 11 24H2 machine (RTX 3050 +
Intel UHD, 1920x1080 at 125% scaling), not read in a document.

### The wallpaper host

- The ascii_wave pipeline runs as a library: `bilva-wallpaper` renders the
  1920x1080 shoreline at **~35 fps** (render 9.3–11.1 ms, paint 1.4–2.2 ms) on
  the RTX 3050 (Vulkan, DiscreteGpu), glyph atlas 3223 of 12288 texels inked.
- The host's Win32 recipe (slot, 16 ms timer, StretchDIBits paint, cursor
  glow, 1 s watchdog) works unchanged once the geometry constants come from
  `bilva::geometry` via a build script.

### The glass layer

- `bilva-glass` (wgpu 31) draws a rounded-rect item, two items composited
  back to front, a pill, a speech bubble, an SDF text item, an empty list and
  an off-screen item — 5 render tests, all passing on the RTX 3050.
- **wgpu 31 API changes that bit** (all found by compiling, not by reading):
  `TextureDescriptor` has `texture_binding_view_dimension`;
  `PipelineLayoutDescriptor.bind_group_layouts` is `&[Option<&BindGroupLayout>]`
  and `push_constant_ranges` became `immediate_size`;
  `PollType::Wait` is a struct variant (`PollType::wait_indefinitely()`);
  `get_mapped_range()` returns a `Result`, and the view must be dropped before
  `unmap()`; `copy_texture_to_buffer` needs the row stride to be a multiple of
  256 bytes (pad and strip).
- **An excluded window is BLACK in Desktop Duplication.** With
  `WDA_EXCLUDEFROMCAPTURE` on the full-screen overlay the capture's mean
  brightness was 0.0 — not "absent, with the desktop showing". The backdrop is
  therefore captured while the overlay is transparent (or hidden).
- The **first** `AcquireNextFrame` after `DuplicateOutput1` can come back
  black, and a still desktop produces no further frames: retry, and nudge the
  cursor a pixel to force a fresh frame.
- On a hybrid laptop `D3D11CreateDevice(null, …)` can pick an adapter with no
  outputs; enumerate adapters and take the first whose `EnumOutputs(0)`
  succeeds.
- `ReleaseFrame` must be called on **every** path after a successful
  `AcquireNextFrame`, or the next acquire fails.
- Without `SetProcessDpiAwarenessContext(-4)` `GetSystemMetrics` reports the
  virtualised size: 1920x1080 at 125% came back as 1536x864.
- The glass shell runs on the **Intel UHD** adapter (DX12), the wallpaper host
  on the **RTX 3050** (Vulkan) — two adapters until the layers share a device.

### The shell

- A click-through overlay (`WS_EX_LAYERED | WS_EX_TRANSPARENT |
  WS_EX_NOREDIRECTIONBITMAP`, topmost) plus one `GlassElement` window per
  button works: the overlay passes clicks through, the element takes them.
- Hot reload (wgpu error scope + `Reloader`) and live config reload (mtime
  polling) both work in the running shell.
- `RegisterHotKey` is the shell's input for global actions (search, overview,
  flyout, start menu, file panel, screenshot, tiling, the escape hatch). A
  hotkey that is already taken simply fails to register — `Ctrl+Alt+S` is taken
  on the test machine, so the screenshot key is `Ctrl+Alt+Shift+S` with
  fallbacks.
- The glass item list is rebuilt every frame from the state: the menu-bar pill
  with its labelled status pills and the app icon, the widget card (date,
  weather, music), the notification card, the dock pills with their app icons
  (magnified around the pointer via `bilva::dock::layout`), and the toggled
  panels. (The early demo panel, pill and speech bubble were removed
  2027-01-02 — only the surfaces above are drawn.) The shell's state is one
  `Shell` struct (`SHELL.<field>`) since the 2027-01-02 refactor, and its code
  is split into `win`, `winrt`, `atlas`, `items`, `shots`, `sources`,
  `wndprocs`, `shell` and `state` modules; `-crx` renders any of the surfaces
  (or all of them in four config presets) to a JPEG without the shell.
- Rounded corners on the foreground window come from DWM
  (`DWMWA_WINDOW_CORNER_PREFERENCE`), gated by `bilva::corners::should_round`;
  tiling snaps the foreground window with `SetWindowPos` to a
  `bilva::tiling::grid` zone.

## 6. Spike results (2026-12-31)

| spike | question | result |
|---|---|---|
| **A** — the wallpaper slot | can a window be parented below the icons on 24H2? | **yes** — Progman `0x00200080` → raised; slot recipe works; 49/53 desktop points magenta, z-order check passed |
| **B** — DirectComposition below the icons | does wgpu `DxgiFromVisual` present in the slot? | **yes** — surface created, `SPIKE B: OK`, 47/54 points magenta on Intel UHD; the click test on a DComp window passes |
| **C** — readback cost | only if B fails | **dropped** — B passed |
| **D** — desktop capture | does `DuplicateOutput1` work? | **yes** — 1920×1080, format 87; exclusion 1.000 → 0.000 magenta; `ACCESS_LOST` now re-opens the duplication |
| **E** — click-through input | do clicks pass through the glass? | **yes** — both overlay styles pass the click to the target, the element takes its own; a `GlassElement` window over the pill prints `element clicked` |
| **F** — shader port | does the WGSL glass shader compile and draw? | **yes** — naga accepts `glass.wgsl`; the `bilva-glass` render tests pass on the RTX 3050 |
| **G** — liquid merge | does `flow.wgsl` compile? | **compile test added** (`the_flow_shader_compiles`) — run on Windows to confirm |
| **H** — glass over the live wallpaper | refract the wallpaper texture directly | **not done** — the glass refracts the captured desktop instead |

Failures and surprises are recorded in §5 above (the black capture from an excluded
window, the black first frame, the display adapter, the DPI virtualisation).

## 7. What the shell taught (2027-01-02)

The in-shell host (one process, one event loop, one wgpu device, one adapter)
ran on the Windows 11 24H2 machine: RTX 3050 (HighPerformance), 1920x1080 at
125%, single monitor. Everything below was measured, not read.

### Crashes and how they were found

- **`0xC0000409` (stack-buffer fastfail) inside `WinHttpOpen`.** The weather
  fetch ran on the message-pump thread; with the hosted wallpaper's 16 ms
  `WM_TIMER` dispatching on that same thread the first `WinHttpOpen` died.
  Moving the fetch to the GSMTC worker thread fixed it (and it blocked the
  frame loop anyway — a 10-minute HTTP GET on the pump). A 16 MB shell stack
  thread (the first theory) changed nothing.
- **A `continue` while holding a surface frame.** The pause rule (full-screen
  app / lock screen) was checked *after* `surface.get_current_texture()` and
  did `continue` without presenting; the next acquire with a frame outstanding
  broke the swapchain. The pause block now runs before the acquire.
- **`0xC0000005` in `wintypes.dll` — the wrong WinRT vtable slot.** See below.
- **The crash report that never printed.** `SetUnhandledExceptionFilter` +
  `println!` lost its line (the crash may have taken the heap or the stdout
  lock). The handler now builds the line in a stack buffer, reads the last
  milestone with `try_lock`, and writes with raw `WriteFile` to both console
  handles **and** `bilva-crash.txt`.
- **Milestones must be per-thread.** One global "last milestone" string is
  overwritten by the main loop ~12x a second, so a crash in the worker thread
  reported the main loop's step. `thread_local!` + `bilva::trace!` (always
  records, prints only with `BILVA_TRACE`, 4000-line cap) fixed that: the
  handler runs on the crashing thread and reads its own milestone.
- `0xC0000005` = access violation, `0xC0000409` = fastfail/abort,
  `0xC00000FD` = stack overflow. `echo $LASTEXITCODE` after a run tells them
  apart; the shell also prints `[shell] exit code N` at the end.

### The WinRT ABI does not flatten inherited interfaces

Every derived interface's vtable starts its **own** methods at slot 6; the
base interface is reached by `QueryInterface`, never by index:

| interface | slots |
|---|---|
| `IAsyncOperation<T>` | SetCompleted 6, GetCompleted 7, **GetResults 8** (not 13) |
| `IAsyncInfo` | get_Id 6, **get_Status 7**, get_ErrorCode 8, Cancel 9, Close 10 |
| `IVectorView<T>` | GetAt 6, **get_Size 7**, IndexOf 8, GetMany 9 (no `First`: that is `IIterable<T>`'s slot 6) |
| `IGlobalSystemMediaTransportControlsSession` | GetSourceAppUserModelId 6, TryGetMediaPropertiesAsync 7, GetTimelineProperties 8, GetPlaybackInfo 9 |
| session media properties | Title 6, Subtitle 7, AlbumArtist 8, Artist 9 |
| `IUserNotificationListener` | RequestAccessAsync 6, GetAccessStatus 7, add/remove NotificationChanged 8/9, GetNotificationsAsync 10 (class is `[threading(mta)]`) |
| `ITrayNotify` | RegisterCallback 3, EnableAutoTray 6 |

Calling slot 8 of `IVectorView` (believed to be `get_Size`) actually called
`IndexOf`, which takes three arguments: the garbage `value`/`index`/`out`
faulted inside `wintypes.dll`. `get_Size` is slot 7.

### Win32 layout facts worth writing down

- `WLAN_CONNECTION_ATTRIBUTES` (opcode 7, `wlan_intf_opcode_current_connection`):
  isState 0, wlanConnectionMode 4, strProfileName[256] 8..520, then
  DOT11_SSID { uSSIDLength 520, ucSSID 524 }, bssType 556, bssid 560,
  phyType 568, uDot11PhyIndex 572, **wlanSignalQuality 576** (the 4-byte
  wlanConnectionMode is easy to forget — reading 516/520/572 gave a garbage
  SSID).
- `SHFILEINFOW` = HICON 8 + int iIcon 4 + DWORD attributes 4 + WCHAR[260] +
  WCHAR[80] = 696 bytes; `SearchPathW` resolves a bare exe name before
  `SHGetFileInfoW(SHGFI_ICON)`.
- The `Shell_TrayWnd` window hides with `ShowWindow(SW_HIDE)` and shows again
  on exit; `BILVA_KEEP_TASKBAR=1` leaves it alone.

### Screenshots

- The overlay is excluded from Desktop Duplication (`WDA_EXCLUDEFROMCAPTURE`)
  while the shell runs, so a plain capture never contains the glass. Lifting
  the exclusion for the grab — `SetWindowDisplayAffinity(hwnd, 0)`, wait
  60 ms, grab twice, restore — puts the shell's own glass, dock, menu bar and
  panels into the picture.
- A full-screen selector window that hides itself with `ShowWindowAsync` is
  still on screen for a moment: wait ~40 ms before grabbing the area shot.

### The JPEG encoder (`src/jpeg.rs`, no crates)

- Baseline 4:4:4, 8x8 FDCT, the standard quantisation tables scaled by quality,
  Huffman tables built from the image's own symbol counts (two passes).
- **A Huffman tree always has Kraft sum 1**, so it assigns the all-ones code
  somewhere — the decoders reserve that code for markers and report a broken
  data stream. Growing the all-ones symbol's code length by one (and rebuilding
  the canonical codes) leaves the code free. Adding dummy symbols instead just
  re-fills the code space (the loop never ends).
- The DC predictor must run across the whole scan per component; encoding each
  block with its own predictor changes the categories and the symbol table no
  longer matches (broken stream).
- 1920x1080 at q88: ~55 ms, ~136 KB for a synthetic frame, PSNR 46.7 dB on a
  test pattern (checked with Pillow in the sandbox — the encoder is pure Rust,
  so it can be tested without Windows).

### From the first in-glass screenshots

- The early demo items (a centre panel, a pill, a speech bubble) were still in
  `make_items` and sat over every window — removed; the always-drawn list is
  the menu-bar pill, the widget card and the menu-bar text.
- The menu-bar status pills (tray, wifi, battery, clock) had no labels: they
  need atlas rows (39..=42; `TEXT_ROWS` 40 → 44 in the shell **and**
  `glass.wgsl`, which divides uv.y by it).
- The dock chips drew no icons: the upload lived in the dock-order block, and
  `dock_order_seen` started as the identity order — the block never ran. It
  starts empty now. Dock icons are thumbnail layers 9..=14 (the array went
  8 → 9 for the menu-bar icon and 9 → 15 for the dock).
- A widget saved under the menu bar (an older `widgets.toml` at y = 40) sits
  behind the menu-bar text; anything with y < 70 is moved to 90 on load.

### Behaviour decisions

- The glass stays **on top** of normal windows (the overlay is topmost, like
  BubuOS's element style) — asked and confirmed; windows do not cover the
  dock or the menu bar.
- Hotkey sweep from a clean start: quick search (arrows, Enter), start menu,
  settings, app switcher (6 thumbnails), overview, volume flyout (volume read
  via winmm; brightness n/a on this panel), tray card, file panel (B/T/Y/K),
  lock screen, magnifier, screenshots, tiling and the escape hatch all opened,
  closed and logged at ~36 fps / ~9 ms glass draw; Ctrl+C leaves through the
  cleanup (`menu bar app bar removed` → `taskbar shown again` → placements,
  dock order and widgets saved → `exit code 0`).

### From the wgpu tracker (read 2027-01-02)

- wgpu 31.0.0 fixed "a 1 second stall in `Surface::get_current_texture` after a
  surface texture was dropped without being presented" (#10511) — exactly the
  pause-rule bug we hit (a `continue` while holding a frame); the fix is still
  to never drop a frame, and the 1 s stall is what "freeze then exit" looked
  like before the crash.
- **Open issue #11502**: `Surface::configure` on an already-configured surface
  now unconfigures first, so every configure builds a new swapchain (~100 ms
  per resize). Bilva configures once at startup (and once per extra monitor
  overlay), never on resize — keep it that way.
- `DxgiFromVisual` puts the DirectComposition visual *below* the window's
  child windows (`DxgiFromTopmostVisual`, PR #11392, would put it above).
  Bilva's overlay has no child windows (the element hit-targets are separate
  top-level windows), so this does not bite.
- The Vulkan backend can present through a DXGI swapchain in 31
  (`VulkanBackendOptions::swapchain_kind`, default off) — not used; the shell
  is DX12 on the NVIDIA adapter.

### The JPEG Huffman tables (found 2027-01-02, from corrupted -crx batch images)

- The encoder's `build_huffman` grew the length of the symbol that got the
  all-ones code by one — but when that symbol already sat at length **16** it
  could not grow, and the loop returned the table anyway: the all-ones code
  (reserved for markers) was assigned to a real symbol, and libjpeg/Pillow
  answered **"broken data stream when reading image file"** on 7 of 40 random
  images. The all-ones code must never be assigned: a table is either short by
  one code at the longest length (that is how the standard tables look —
  Kraft = 1 - 2^-9), or the symbol grows one level.
- The length limiting was a "flat fallback" (every symbol at ceil(log2 n))
  when the merge tree went deeper than 16 — valid but terrible: a 512x288
  noisy image became 895 KB. Replaced by the JPEG Annex K.3 shift
  (`limit_lengths`: bits[i] -= 2, bits[i-1] += 1, bits[j+1] += 2, bits[j] -= 1)
  with the lengths handed out again, longest to the least frequent symbols.
- With both fixes: 200 of 200 random images (noise, flat, sparse, stripes,
  gradients, blocks; sizes 16..516, quality 10..99) decode in Pillow, and the
  same 40-image set that had 7 failures went from ~5 MB to 726 KB in total.
- Regression test: `the_huffman_tables_never_use_the_all_ones_code` (a skewed
  frequency table: lengths ≤ 16, no code equals (1<<len)-1, Kraft ≤ 1 and
  close to 1).
