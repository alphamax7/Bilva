# Bilva — TODO

Derived from FINDINGS.md (2026-12-31). Ordered: decide → prove → build → polish.
Each item has a way to tell it is done. Nothing here has been started.

---

## Phase 0 — Decide (no code)

- [ ] Write one paragraph defining Bilva: wallpaper engine, glass shell, or both. **Done when** the README says what the program is in one sentence.
- [ ] Pick the Windows target: 11 24H2+ only, or Windows 10 2004+ too. **Done when** `Cargo.toml` and the manifest agree.
- [ ] Pick the GPU stack: wgpu-only (port the glass shader to WGSL) vs wgpu + a D3D11 island for the glass. **Done when** the choice and its reason are in the README.
- [ ] Pick the wallpaper presentation path: `StretchDIBits` readback (proven) or DirectComposition (unproven). **Done when** the spike in Phase 1 answers it.
- [ ] Fix the crate skeleton: `Cargo.toml` (name `bilva`, edition 2021), `src/main.rs` or `src/lib.rs`, `rustfmt.toml`, `cargo clippy` clean. **Done when** `cargo build` works from a clean clone.
- [ ] Fill the licence: replace `Copyright [yyyy] [name of copyright owner]` in `LICENSE` with the real year and name; add a `NOTICE` naming BubuOS and ascii_wave. **Done when** the appendix has no placeholder.
- [ ] Write a real README: what it is, a screenshot or GIF, build and run, known limits. **Done when** someone can build it without asking a question.

---

## Phase 1 — Spikes (throwaway code, one question each)

- [ ] **Spike A — wallpaper slot.** Reproduce ascii_wave's 7-step window sequence in a minimal wgpu program: manifest with `supportedOS`, popup → child of Progman, layered after parenting, `ShowWindow` + `SWP_FRAMECHANGED`, slot below `SHELLDLL_DefView`, `StretchDIBits` a magenta buffer. **Done when** a pixel count reads 100 % visible on the target Windows build.
- [ ] **Spike B — DirectComposition below the icons.** Try to attach a DComp visual to a child-of-Progman window and see whether it stays under the icons. **Done when** it either works (write down the exact call sequence) or fails (write down why, and fall back to readback).
- [ ] **Spike C — readback cost.** Double-buffer the readback buffer (render frame N+1 while frame N is copied out). **Done when** a frame-time log shows the fps ceiling above 24.
- [ ] **Spike D — desktop capture.** DXGI Desktop Duplication at the wallpaper slot: capture, exclude Bilva's own window, measure the copy cost. **Done when** a frame is on the GPU as a texture.
- [ ] **Spike E — shader port.** Port `glass.hlsl` PSMain to WGSL: squircle SDF, exponential lens refraction, chromatic split, mip blur + Vogel taps, premultiplied output. **Done when** a WGSL test frame matches the HLSL reference (same uniforms, pixel diff small).
- [ ] **Spike F — liquid merge.** Port `FlowSd` / `FlowOwn` (exponential smooth-min over ≤12 rects) to WGSL. **Done when** two rounded rects pulled together show one seamless lens.
- [ ] **Spike G — glass over the live wallpaper.** Refract the wallpaper texture directly (no capture) under the dock. **Done when** the dock's rim visibly bends the waves.
- [ ] Write down every spike result in FINDINGS.md, including failures. **Done when** Phase 2 has no unanswered question.

---

## Phase 2 — Core (the wallpaper layer)

- [ ] Bring in the ascii_wave pipeline: 7 passes (cells, spray, resolve, combine, light, halo, composite) as wgpu compute + one render pass. **Done when** the shoreline renders at 1920×1080 into a texture.
- [ ] Runtime glyph atlas from `DejaVuSansMono.ttf` with `ab_glyph` (`R8Unorm`), atlas licence file shipped. **Done when** glyphs are drawn from the atlas.
- [ ] One source of truth for frame geometry (1920×1080, 8×12 cells, 240×90, 14 s period) — generate the WGSL constants from Rust at build time instead of duplicating them. **Done when** changing one constant changes both sides.
- [ ] Cursor glow: `GetCursorPos` → client, previous-sample streak, uniform block. **Done when** the glow follows the pointer.
- [ ] Z-order watchdog on a timer, with the interval configurable. **Done when** an Explorer restart does not lose the wallpaper.
- [ ] Pause rule: fullscreen app → stop the passes and the capture; restore on exit. **Done when** a fullscreen game shows no measurable GPU use from Bilva.
- [ ] Multi-monitor from the start: enumerate outputs, one window and one capture per monitor. **Done when** two monitors show the wallpaper.

---

## Phase 3 — Core (the glass shell layer)

- [ ] Ported glass shader in WGSL with the parameter block from `glass.hlsl` (`uA`..`uK`): refraction, edge thickness, chromatic aberration, frosted opacity, grain, corner radius, shadow, tint, opacity. **Done when** one rounded-rect glass item draws over the wallpaper.
- [ ] Shape switch: rounded rect, pill thumb, text SDF, speech bubble. **Done when** all four draw.
- [ ] Backdrop from Desktop Duplication, changed rects only; own window excluded. **Done when** a moving window behind the glass bends correctly.
- [ ] Item list: draw back-to-front, scissor each item to its bounding box, premultiplied "over". **Done when** overlapping glass items composite without seams.
- [ ] Click-through top-level window: `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP`, hit-test only where an item is. **Done when** clicks pass through the glass to the desktop and the item still takes clicks.
- [ ] Shader hot-reload from a file next to the exe. **Done when** saving the file changes the glass without a restart.
- [ ] One config file (TOML) for glass parameters, wallpaper constants and widget list. **Done when** editing it changes the running app.
- [ ] Text layer: SDF text for the glass, plain atlas text for widgets. **Done when** the clock renders in glass.

---

## Phase 4 — Shell features (after the core is stable)

Ordered by value per unit of risk. The first three are the BubuOS feature set; the rest come from the Themia list.

- [ ] **Dock**: magnification, launch bounce, drag to reorder, minimise-to-dock. **Done when** icons launch and windows minimise into it.
- [ ] **Quick search** (`Alt+Space`): apps, files, settings, sums. **Done when** typing a name launches the app.
- [ ] **Widgets**: clock, calendar, weather, battery, music; drag and snap. **Done when** they persist position across restarts.
- [ ] **Menu bar** with the active app's menus, network, battery, volume, clock.
- [ ] **Notification panel** under a large glass clock.
- [ ] **Overview** (`Win+Tab`) and **app switcher** (`Alt+Tab`) with live previews.
- [ ] **Screenshots** (screen / area / window) with a floating thumbnail.
- [ ] **Rounded corners on other apps' windows** (the `PSFrame` idea): corner cut + 1-px lit edge, per-app toggle, no injection.
- [ ] **Flyouts**: replace the volume/brightness popups (the ModernFlyouts idea).
- [ ] **Taskbar**: either tint it (the TranslucentTB idea, `SetWindowCompositionAttribute`) or replace it. Decide which before writing code.
- [ ] **Tiling**: FancyZones-style snap zones or FancyWM-style keyboard tiling.
- [ ] **File manager** with tabs, columns, tags — last, it is the biggest.
- [ ] **Start menu** replacement — last, and the riskiest (hooks into Explorer).

---

## Phase 5 — Polish and ship

- [ ] Lighter shader path for integrated GPUs (the 8-tap "performance mode" from `glass.hlsl`). **Done when** it is selected automatically.
- [ ] Escape hatch: `Ctrl+Alt+Shift+Q` to quit, a watchdog that restores the taskbar, `restore-taskbar` fallback.
- [ ] Crash-safe: no leftover layered window, no orphan process.
- [ ] Installer or single-file build; code signing question decided.
- [ ] Browser demo of the glass shader (reuse `tools/build_web.py`: glslangValidator → spirv-cross → WebGL2, with the `gl_FragCoord` y-flip). **Done when** the site runs the real shader.
- [ ] README with a GIF of the glass over the wallpaper.
- [ ] A compatibility matrix by Windows build (the slotting and layering are undocumented and will break).

---

## Study list (read before writing the matching code)

- [ ] `BubuOS/shader/glass.hlsl` — lines 42–71 (SDFs), 227–392 (PSMain), 394–416 (PSFrame).
- [ ] `BubuOS/docs/glass.js` — `FlowSd` / `FlowOwn` (the liquid merge).
- [ ] `BubuOS/examples/web.html` — the 62-line WebGL2 harness and its uniform block layout.
- [ ] `BubuOS/tools/build_web.py` — HLSL → GLSL ES translation.
- [ ] `ascii_wave/src/main.rs` — the window sequence and the watchdog.
- [ ] `ascii_wave/build.rs` — the manifest that makes layered children work.
- [ ] `ascii_wave/src/renderer.rs` — the 7-pass pipeline, texture formats, readback.
- [ ] `ascii_wave/src/atlas.rs` — the glyph atlas.
- [ ] Themia article — the licence column and the feature list; the "how to pick" decision tree.

## Licensing checklist

- [ ] `NOTICE` entry for BubuOS (MIT; `shader/`, `examples/`, `tools/`, `docs/glass.js`, `docs/index.html` only — not the app, installer, video or screenshots).
- [ ] `NOTICE` entry for ascii_wave (declared `MIT OR Apache-2.0` in `Cargo.toml`, no LICENSE file in the repo — name the repo and author).
- [ ] `assets/DejaVu-LICENSE.txt` shipped with the font.
- [ ] No code copied from GPL tools (Rainmeter, Lively Wallpaper, TranslucentTB, ModernFlyouts) or proprietary ones (Themia, Nimi Places, 8GadgetPack).
- [ ] MIT code (PowerToys, Open-Shell, Files) is usable only with attribution — if any is borrowed.
