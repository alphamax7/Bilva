# Impossible OS — rizonesoft/impossible-os

| | |
|---|---|
| Repo | https://github.com/rizonesoft/impossible-os |
| Licence | **GPL-3.0-only** (Bilva is Apache-2.0 → ideas and numbers only, no code) |
| Language | C, NASM (clang-19), 1.73 M lines |
| Stars | 1,638 (2027-01-01) |
| Status | pre-alpha, active — pushed 2026-12-28; first release targeted August 2028 |

Read 2027-01-01: README, `docs/design/` (tokens, controls, shell), the
compositor (`src/kernel/gfx/`), the window manager (`src/desktop/wm.c`), the
issue tracker.

## What it is

A 64-bit x86-64 operating system written from scratch: a hand-written UEFI
bootloader, an SMP kernel, a compositing desktop with frosted glass, and a
Win32 API surface on top of an SSDT. The desktop deliberately follows Windows
11 — centred taskbar, Start menu, system icons — with one stated difference:
"the fill of a shell surface or a window frame is ours: a slight frosted glass".

The parts worth reading for Bilva are the **design system** (a complete,
machine-checked token file plus two specification pages) and the **compositor's
cached glass**, which solves the same "blur only what changed" problem Bilva has.

## Worth using in Bilva

### 1. The design token file — `docs/design/tokens.json`

One JSON file is the source of every number in the desktop; a generator makes
`include/desktop/theme_tokens.h` from it and a lint check fails the build when
the docs, the header or the mockup drift apart. Bilva has nothing like it —
its numbers live in `bilva.toml` defaults and in code.

* **radius** — control 4, overlay 8, window 8, taskbar_button 4, start_tile 4,
  search_box 18, card 8, dialog 8, toggle 10, check_box 4, tooltip 4.
* **size** (104 values) — taskbar_height 48, taskbar_button 40, taskbar_icon 24,
  indicator 6 wide idle / 16 active, 3 tall; start 640×720 (slide 48); flyout 360;
  caption 32; control_height 32; control_padding_x 12; control_glyph 16;
  context menu item 32; desktop icon 48 in a 76×86 cell; resize_margin 5.
* **spacing** — a 4 px grid, xxs 2 → xxl 32; 8 between related controls, 24
  between groups.
* **type** — caption 12/16, body 14/20, body_strong, body_large 18/24,
  subtitle 20/28, title 28/36, title_large 40/52, display 68/92; UI face
  Selawik, mono Cascadia Code.
* **elevation** — shadows as `[offset_y, blur, alpha]`: control [1, 2, 20],
  card [2, 4, 24], tooltip [4, 8, 36], flyout [8, 16, 56], start [16, 32, 72],
  window active [16, 32, 94], inactive [8, 16, 48].
* **motion** — fast 83 ms, normal 167 ms, slow 250 ms; start_open 250 /
  start_close 167; ease_standard (0.8, 0, 0.2, 1), ease_decelerate (0, 0, 0, 1),
  ease_accelerate (1, 0, 1, 1); toast_in 250, toast_dwell 5000, tooltip_delay 400,
  snap_hover_delay 500, peek_delay 500, taskbar_preview_delay 400.
* **colour** — 74 tokens per theme (dark and light), e.g. accent 0xFF60CDFF,
  control_fill / _hover / _pressed, text_primary / _secondary / _tertiary,
  stroke_control, selection_fill, status_* and their *_bg pairs.

### 2. The glass recipe, with numbers — `docs/design/shell.md` § Materials

| surface | dark tint | blur | saturate | edge | grain |
| --- | --- | --- | --- | --- | --- |
| taskbar | #1C1C1C at 169/255 | 30 | 125% | 15% | 6% |
| start | #202020 at 181/255 | 36 | 125% | 10% | 6% |
| flyout | #2C2C2C at 189/255 | 36 | 125% | 10% | 6% |
| menu | #2C2C2C at 199/255 | 26 | 125% | 10% | 4% |
| frame | #202020 at 189/255 | 28 | 125% | 10% | 4% |

The edge is a 1 px white line on the top inside edge, the other three edges 45 %
of it; saturation is applied to the blurred backdrop before the tint; the blur
radius is a box-blur radius, three passes ≈ a Gaussian 1.7× as wide. "Glass
strength" is a user setting (Light / Balanced / Rich) that adds a delta to
every surface at once. A solid content area stays solid — only frames and shell
surfaces are glass.

### 3. The cached acrylic — the dirty-rect recipe (`gfx_effects.c`)

`gfx_cached_acrylic()` is the answer to "blur only what changed", and it is the
closest thing to Bilva's backdrop invalidation problem:

1. keep a cached copy of the backdrop (`cache->backdrop`) and of the result;
2. find the changed box by comparing rows with `memcmp` and shrinking to the
   first and last differing column (`changed_pixels`);
3. expand it by **3 × radius** — three blur passes spread a change by 3r — and
   then by another 3r of input margin so the output is independent of the
   artificial edge of the work view;
4. frost only that patch in the destination, then restore the halo from the
   cache (`restore`);
5. if nothing changed, copy the cached result — **a static desktop costs no
   blur work per frame**.

### 4. Cached shadow with a centre-sampled mask (`gfx_cached_shadow`)

Pad the mask by `radius × 4`, fill a rounded rect, blur it twice, blit with
alpha. For a big window the mask stores only the edge bands plus one centre
sample (`mask_index(pos, extent, stored)`) — so a screen-sized window needs
O(radius) rows, not a screen-sized mask. Elevation numbers are in the token
table above.

### 5. The tween engine (`gfx_animate.c`)

16.16 fixed-point, integer only, caller-owned state: `gfx_tween_start(tw, from,
to, duration_ms, easing)`, `gfx_tween_update(tw, delta_ms)`, an `on_complete`
callback, `active` flag. No heap, no globals. Durations and curves come from
the motion tokens.

### 6. Work area and window placement

* `wm_compute_usable_outer()` — the work area is the screen minus
  `TASKBAR_H` (48). Maximise and snap both go through it, and the outer↔client
  conversion accounts for the border and title bar.
* Window placement is persisted per title under
  `HKCU\Software\Impossible\Shell\Windows\{title}` with a checksum
  (`wm_reg_placement_checksum`) and restored on start — position, size,
  maximised / snapped flags.

### 7. The two spec pages as a frontend checklist

`docs/design/controls.md` fixes every control's geometry and state (rest /
hover / pressed fills, the 3 px focus ring that is never shown for mouse focus,
motion 83 ms for state changes, 167/250 ms for panels) and `shell.md` every
surface (taskbar, Start, quick settings, notifications and calendar, context
menus, window chrome, Explorer, scaling, toasts, Alt+Tab, snap layouts, task
view, lock, OOBE, OSD, clipboard, snipping, magnifier, accessibility). Three
rules worth copying verbatim:

* **status is never colour alone** — pair the status colour with a glyph and text;
* **destructive actions are never red buttons** — a standard button that opens a
  confirmation dialog whose default button is the safe choice;
* **the focus ring is never shown for mouse focus**.

### 8. Process notes

The repo carries 245 roadmap files and 4,706 kernel test suites that run on
every commit; a demo image is published every Sunday only when every check
passes. Its own issue list is the honest part: issue 6 (the March demo hangs
with 2+ CPUs and an AHCI disk), issue 5 (licence change request), issue 16
("this is scam"). Native Windows is not a build host (use WSL2).

## What does not transfer

* Everything is kernel-side (blur runs in the kernel on a linear framebuffer) —
  the algorithms transfer, the plumbing does not.
* GPL-3.0-only: no code may be copied into Bilva. The token **values** and the
  recipes above are facts, not code.
* Its glass is acrylic/mica blur + tint + grain, not refraction — Bilva's shader
  does more; the token table is a reference to compare, not a target.

---

See also: [`../TODO.md`](../TODO.md) — "From Impossible OS (2027-01-01)";
[`../PROBLEMS.md`](../PROBLEMS.md) §4 (capture), §5 (feedback loop).
