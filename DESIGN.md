# Design rules — one place for the numbers

From `FINDINGS/impossible-os.md` (rizonesoft/impossible-os, GPL-3.0: values and
recipes only, no code). The numbers live in `bilva::tokens` and can be
overridden by a `tokens.json` next to the shell.

## Tokens (`bilva::tokens`, `tokens.json`)

| group | values |
|---|---|
| radius | control 4, overlay 8, window 8, taskbar_button 4, start_tile 4, search_box 18, card 8, dialog 8, toggle 10, check_box 4, tooltip 4 |
| size | taskbar_height 48, taskbar_button 40, taskbar_icon 24, indicator 16×3, start 640×720, flyout 360, caption 32, control_height 32, control_padding_x 12, control_glyph 16, context_menu_item 32, desktop_icon 48, resize_margin 5 |
| spacing | 4 px grid: 2, 4, 8, 12, 16, 24, 32 (8 between related controls, 24 between groups) |
| type | caption 12/16, body 14/20, body_large 18/24, subtitle 20/28, title 28/36, title_large 40/52, display 68/92 |
| elevation | `[offset_y, blur, alpha]`: control [1,2,20], card [2,4,24], tooltip [4,8,36], flyout [8,16,56], start [16,32,72], window active [16,32,94], inactive [8,16,48] |
| motion | fast 83 ms, normal 167 ms, slow 250 ms; start open 250 / close 167; toast in 250, dwell 5000; tooltip 400; snap hover 500; peek 500; taskbar preview 400 |
| easing | standard (0.8, 0, 0.2, 1), decelerate (0, 0, 0, 1), accelerate (1, 0, 1, 1) |

`tokens.json` is flat: `"radius.card": 8` and so on; unknown keys are ignored
and a missing file uses the defaults (`[shell] tokens from defaults`).

## State rules

- **Status is never colour alone** — pair the status colour with a glyph and
  text (the dock dot is a shape, not a colour).
- **Destructive actions are never red buttons** — a standard button that opens
  a confirmation whose default is the safe choice (the dock menu's "Close
  windows" is a plain row).
- **The focus ring is never shown for mouse focus** — only for keyboard focus.
- **Motion**: 83 ms for a state change, 167 ms to close a panel, 250 ms to open
  one; a tween steps on the one clock (`bilva::anim::Tween`, speed from
  `tokens.motion.normal_ms`).

## Work area

`bilva::geometry::work_area(screen, taskbar)` is the screen minus the bar
(48 px): snap and maximise go through it, never through the full screen.

## The frontend checklist (the two spec pages)

- controls: rest / hover / pressed fills, focus ring, disabled, the 3 px ring,
  the 83 ms state change.
- surfaces: taskbar, Start, quick settings, notifications and calendar, context
  menus, window chrome, Explorer, scaling, toasts, Alt+Tab, snap layouts, task
  view, lock, OSD, clipboard, snipping, magnifier, accessibility.

Bilva's status against this list is tracked in `TODO.md` — "Goal: the frontend
complete".
