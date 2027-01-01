# BubuOS decompiled — what the code shows that the strings did not

Source: [`alphamax7/BubuOS-reverse-engineering/decompiled/bubuos-decompiled.c`](https://github.com/alphamax7/BubuOS-reverse-engineering/blob/main/decompiled/bubuos-decompiled.c)
— Ghidra 12.2, full analyzer set, 4,661 of 4,662 functions. `FUN_<addr>` names
are Ghidra's; the exe has no symbols.

Read 2027-01-01: a pass over the 4,661 functions for **APIs BubuOS calls and
Bilva never mentions** — the imported API list was counted in the decompiled C
and grepped in Bilva's sources. Everything below is one of those, with the
function it lives in.

## Worth using in Bilva

### 1. Overview thumbnails — `PrintWindow(hwnd, hdc, 2)` (PW_RENDERFULLCONTENT)

Three functions do the whole picture pipeline:

* `FUN_1400c9330` — one helper for both cases: `hwnd == NULL` → `BitBlt` from the
  screen DC, otherwise `PrintWindow(hwnd, hdc, 2)`; 32-bpp **top-down** DIB
  (`biHeight` negative, `biBitCount` 32), `GdiFlush()` after.
* `FUN_14012a0c0` — per-window: `GetWindowRect` → reject `w`/`h` < 0x40 or
  > 20000 → `GetDC(NULL)` → `CreateCompatibleDC` → `CreateDIBSection` →
  `PrintWindow(hwnd, hdc, 2)`.
* `FUN_140140150` — scaling to the tile: `SetStretchBltMode(hdc, 4)` (HALFTONE)
  + `SetBrushOrgEx(hdc, 0, 0, NULL)` → `StretchBlt`.

Bilva today: the overview tiles are empty glass
(`bilva-shell/src/main.rs`, the `OVERVIEW_OPEN` block) and the TODO plan is a
texture per tile. This is the missing capture half: one `PrintWindow` per
window into a 32-bit DIB, upload as a texture-array layer, HALFTONE-scale to
the tile. The `2` matters — plain `PrintWindow(…, 0)` returns white for UWP and
Chromium windows.

### 2. Menu bar as an app bar — `SHAppBarMessage`

* `FUN_1400be1c0` — `ABM_QUERYPOS` (2) then `ABM_SETPOS` (3) for the edge the
  bar sits on (top / right / bottom), rect from the bar height.
* elsewhere: `ABM_NEW` (0), `ABM_REMOVE` (1), `ABM_GETSTATE` (4),
  `ABM_SETSTATE` (10).

That is the open TODO item ("`SHAppBarMessage` for the menu bar instead of a
plain topmost window") answered with four messages.

### 3. Natural sort — `StrCmpLogicalW` (27 call sites)

`FUN_140148ff0` (8 uses), `FUN_140148ba0` (3), `FUN_1401494f0` (2)… Explorer's
ordering, where `file2` sorts before `file10`.

Bilva: `src/filemanager.rs` compares `to_lowercase()` — so `file10` < `file2`.
Swap the `SortKey::Name` comparator for a natural compare.

### 4. Wi-Fi SSID — `WlanQueryInterface`

`FUN_140141370`: `WlanOpenHandle` → `WlanEnumInterfaces` → for each interface
with `isState == wlan_interface_state_connected` → `WlanQueryInterface(…,
wlan_intf_opcode_current_connection = 7, …)` → SSID (and signal).

Bilva has `InternetGetConnectedState` only: connected / not, no SSID, no signal.

### 5. Real Windows settings — `SystemParametersInfoW`

The SPI codes in the binary: `0x1042`/`0x1043` SPI_GET/SETCLIENTAREAANIMATION,
`0x3A`/`0x3B` SPI_GET/SETSTICKYKEYS, `0x70`/`0x71` SPI_GET/SETMOUSESPEED,
`0x68` SPI_GETWHEELSCROLLLINES, `3`/`4` SPI_GET/SETMOUSE,
`0x73` SPI_GETDESKWALLPAPER, `0x14` SPI_SETDESKWALLPAPER, `0x49`, `0x48`,
`0x57`.

Two uses for Bilva: `SPI_GETDESKWALLPAPER` (0x73) reads the wallpaper path the
way Explorer does, and `SPI_GETCLIENTAREAANIMATION` (0x1042) is a ready
"the user turned animations off" flag for the tween / pause rule.

### 6. Idle and session events instead of polling

* `GetLastInputInfo` (4 calls) — seconds since the last key or mouse input.
* `WTSRegisterSessionNotification` (4) — `WM_WTSSESSION_CHANGE` for lock / unlock.
* `RegisterPowerSettingNotification` (1) — AC / battery changes pushed, not polled.
* `ShowWindowAsync` (20) — show or hide a window without blocking when the app
  is hung (Bilva's `ShowWindow` blocks).
* `IsIconic` (48), `IsZoomed` (27), `GetWindowPlacement` (6) — the dock's
  "is it minimised / maximised" state.

## Checked, not worth copying

* No UI Automation, no `GetMenu` — BubuOS's menu bar does not read other apps'
  menus either.
* `SendInput` (9) only to synthesise the volume / brightness keys.
* No move-rect handling was identifiable in the decompiled capture path
  (COM vtable calls are not named in the C), so Bilva's slot-10 work stands.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — §4 (capture), §10 (multi-monitor);
[`../TODO.md`](../TODO.md) — "From the BubuOS decompile (2027-01-01)".
