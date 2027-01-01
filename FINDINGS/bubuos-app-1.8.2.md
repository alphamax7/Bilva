# BubuOS 1.8.2 — what the closed app does

Read on 2027-01-01 from two attached files: a static reverse-engineering
report of `docs/BubuOS-Setup.exe` and the shader compiled into the app
(`glass-embedded.hlsl`, written up in
[bubuos-glass-embedded.md](bubuos-glass-embedded.md)). Nothing was executed;
everything below comes from the PE structures, resources, imports and strings
of the image.

**Licence note.** `NOTICE.md` of BubuOS covers only `shader/`, `examples/`,
`tools/`, `docs/glass.js` and `docs/index.html` with MIT. The app, its
installer and everything unpacked from it are **not** MIT — these notes are
knowledge, not code to copy.

## 1. What was unpacked

- Installer: **Inno Setup 7.1.1**, x86 loader, 5,166,630 bytes, SHA-256
  `991857f1…b031`. (No stock tool opens 7.1.1: innoextract stops at 6.3.3.)
- Payload: **one file**, `BubuOS.exe`, 8,232,960 bytes, SHA-256 `09ced13d…8c73`
  (matches the installer's own hash field). LZMA2 inside Inno's 7 framing plus
  the "call instruction optimized" transform.
- Image: PE32+, 5,276 functions (`.pdata`), 117 resources (5.72 MB), 71 imported
  DLLs, no overlay, **no Authenticode signature**, CFG guard, TLS with 0
  callbacks, MSVC (VS 2022 toolchain), no PDB path, manifest `asInvoker`,
  `uiAccess=false`, Win10+.
- Resources: 10 icons; 77 PNG art entries (dark + light, incl. 5 "HIDDEN"
  icons); 14 cursors (12 `.cur`, 2 `.ani`, 1.1 MB each — the "BubuOS cursors"
  feature, `SetSystemCursor`); 6 fonts (Inter Light/Regular/Medium/SemiBold,
  Nunito-VF, LICENSES.txt); 6 sounds; and `R_GLASS_HLSL` (35,730 bytes).

## 2. Installer facts

- AppId `{{EB0903B3-3C1A-4E56-8D15-F146F3A6A855}}`, AppName `BubuOS`, version
  `1.8.2`, `DefaultDirName = {autopf}\BubuOS`, `ArchitecturesAllowed = x64compatible`.
- One payload file `{app}\BubuOS.exe`; shortcuts in the Start menu, Desktop and
  the **Startup folder** (`{userstartup}\BubuOS`) — a second auto-start path
  beside the app's own; runs `taskkill.exe /IM BubuOS.exe` before copying.
- Named mutexes in the header: `BubuOSFiles`, `BubuOSFinder`, `BubuOSPrefs`,
  `BubuOSLook`, `BubuOSOverlay`.

## 3. Architecture (from imports and log strings)

The README's diagram is confirmed:

- **DXGI Desktop Duplication** capture (`capture: screen mode %u x %u, format %d`)
  → D3D11 → `D3DCompile` (`d3dcompiler_47.dll`: "blit", "scale", "soft shader",
  "pour shader", "pen shader", "window edges") → **Direct2D** + DirectWrite for
  icons and text → **DirectComposition** (`CreateSwapChainForComposition` + a
  visual tree on a click-through window). The window is excluded from the
  capture.
- Window classes: `BubuOSScreen`, `BubuOSScreenChrome`, `BubuOSOverlay`,
  `BubuOSShade`, `BubuOSRider`, `BubuOSProxy`, `BubuOSWidget`, `BubuOSWidgets`,
  `BubuOSWidgetIn`, `BubuOSStart`, `BubuOSCover`, `BubuOSRunning`, `BubuOSKeys`
  plus input-only windows (`BubuOS dock input`, `BubuOS top input`,
  `BubuOS popup input`, `BubuOS settings input`, `BubuOS about input`,
  `BubuOS recording input`, `BubuOS screenshot thumbnail`, `BubuOS dock space`,
  `BubuOS bar space`, `BubuOS volume input`, `BubuOS icon drop`). The same
  pattern as Bilva's `GlassElement` windows.
- The exe relaunches itself with internal switches: `--boot`, `--restart <n>`,
  `--icons`, `--watch <…>`, `--screen <hwnd>` (the screen-share recorder,
  `Windows.Graphics.Capture`), `--memtest`, `--restore`, `--icon`.
- The **rider** (`BubuOSRider`) draws rounded-corner outlines on other apps'
  windows, falling back to the overlay ("rider window not possible, using the
  overlay").
- Single instance via mutex `BubuOSRunning`; if already running it offers to
  quit it and bring the Windows taskbar back.
- Hotkeys: `RegisterHotKey` **and** a `SetWindowsHookExW` keyboard hook;
  `Alt+Space`, `Win+Tab`, `Alt+Tab` takeover, `Win+Shift+3/4/5`,
  `Ctrl+Alt+Shift+Q` quit; `SHAppBarMessage` for the bar, `SetWinEventHook` for
  window tracking, `SetWindowDisplayAffinity` on its own windows.
- GPU: writes `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`
  `GpuPreference=1;` ("asking Windows for the built-in graphics chip,
  restarting") — the same adapter question Bilva has (Intel UHD for the glass,
  RTX 3050 for the wallpaper). Frame-time log lines per part: outlines, texts
  and icons, behind the glass, glass.
- OS integration: `wlanapi` (Wi-Fi scan/connect), `bthprops.cpl` (Bluetooth),
  `powrprof` (power plans), `dxva2` (monitor brightness), `winspool`,
  `rasapi32` + `iphlpapi` (VPN/adapters), `WINMM` PlaySound, `dwmapi`,
  `WTSAPI32` session notifications, `bcrypt` SHA-256, `winhttp`, WinRT via
  `RoGetActivationFactory`: `UserNotificationListener`,
  `GlobalSystemMediaTransportControlsSessionManager`, `Radio`,
  `GraphicsCaptureItem`; `Microsoft.Update.Session` COM (Windows Update page);
  **Everything** (voidtools) IPC for file search
  (`EVERYTHING_TASKBAR_NOTIFICATION`).
- Fonts installed privately with `AddFontMemResourceEx`, fallback to Segoe UI.
- Everything logged to `BubuOS.log` (memory per part, capture failures, shader
  errors, `crash 0x%08X at %p`).

## 4. Feature surface (strings, beyond the README)

Dock (magnification, bounce, pour, reorder, hide-until-needed); menu bar
(active app's menus, network, battery, volume, language, clock, custom logo);
Quick Search (`Alt+Space`: apps, files, settings, maths, **natural-language
commands** — "volume 40", "dark mode and mute", "timer 10 minutes",
"close Chrome"); Quick Panel (Wi-Fi, Bluetooth, dark mode, Quiet Mode, music,
brightness, sound); widgets (clock, calendar, weather, battery, music — desktop
and notification panel); Notification Panel; Overview / Mission Control
(`Win+Tab`, hot corners); Alt+Tab app switcher; Folders (tabs, icon/list/column
views, tags, path bar, bin, Everything-backed search); screenshots
(screen/area/window, timer, thumbnail, clipboard); **screen-share recording**
("BubuOS Screen"); PC Settings (`ms-settings:` pages); Lock Screen overlay;
startup "BubuOS 27" writing animation; **look editor** (refraction, edge
thickness, chromatic aberration, tint, blur, corner radius, grain, shadow —
live preview); **presets** (Liquid / Flow / Drop / Frosted / Prism);
`.bubuos` icon/cursor/sound packages; export/import JSON; cursor replacement;
interface sounds; rounded window corners + edge light; virtual desktops;
notifications; startup task; updates.

**"BubuOS Pro"** appears twice as a gating string ("This is part of BubuOS
Pro.", "Glass icons are part of BubuOS Pro.") — the "clear/glass icons"
command is the only Pro-gated feature visible in the binary; there is no
licence key, activation or payment code path in the image.

## 5. Files, registry, network

Files: `settings.json`, `my-look.json`, `look.ver`, `dock.txt`, `tags.txt`,
`files.txt`, `widgets.txt`, `icons.ini` (in `icons\`, `icons\dark`,
`icons\light`), `BubuOS-pictures.bin`, `BubuOS-export.json`,
`BubuOS-Setup-*.exe`, `BubuOS.log`, `glass.hlsl` (hot-reloaded from next to the
exe), `fonts\*.ttf`, `cursors\*.cur|*.ani`, `sounds\*.wav`, `BubuOS Screenshots\`.

Registry: `HKCU\Software\BubuOS`; `…\CurrentVersion\Run` value `LiquidShell`
(the app's earlier name, with a migration path); a Task Scheduler logon task
`\BubuOS` with `--boot`; context-menu verbs `BubuOSAddIcon` /
`LiquidShellAddIcon`; `Themes\Personalize` (`AppsUseLightTheme`),
`Control Panel\Desktop`/`Cursors`, `CapabilityAccessManager\ConsentStore`,
`Explorer\Taskband`, `Explorer\VirtualDesktops`, `PushNotifications`,
`AccountPicture\Users`, `Microsoft\Windows NT\CurrentVersion`,
`HARDWARE\DESCRIPTION\System\*`.

Network (the only endpoints in the image):

| purpose | endpoint |
|---|---|
| city from IP | `ipwho.is/?fields=city,latitude,longitude` |
| city search | `geocoding-api.open-meteo.com/v1/search?count=1&name=` |
| weather | `api.open-meteo.com/v1/forecast?…current=temperature_2m,weather_code,is_day&daily=…&forecast_days=1` |
| update check | `hellomyfriend19.github.io/BubuOS/version.txt` |
| update download | `…/BubuOS-Setup.exe` → `%TEMP%\BubuOS-Setup-*.exe`, SHA-256 checked, run `/SILENT /NORESTART` |

No analytics, telemetry or other host names in the strings.

## 6. Security and privacy observations

- Unsigned (no certificate table) and installed `asInvoker`; the installer is
  unsigned too.
- No code injection: no `WriteProcessMemory` / `CreateRemoteThread` imports. It
  hooks the keyboard with `SetWindowsHookExW` (for its shortcuts) and reads the
  screen with Desktop Duplication — consistent with its purpose.
- Reads the clipboard, drag-drops, enumerates windows/processes (toolhelp),
  reads registry consent keys for camera/mic indicators, queries Wi-Fi/BT/power
  APIs.
- Can run `taskkill`, `shutdown.exe`, `rundll32 powrprof.dll,SetSuspendState`,
  `explorer.exe`, `ms-settings:` URIs and its own updater with `/SILENT`.
- Writes a logon scheduled task and an `HKCU\…\Run` value for auto-start, and a
  shell context-menu entry.
- `IsDebuggerPresent` is imported (from the CRT); no anti-debug logic in strings.

## 7. What is useful to Bilva

1. **The window-class-per-input pattern** (`BubuOS dock input`, `BubuOS top
   input`, …) is exactly Bilva's `GlassElement` windows — confirmation the
   approach scales to a full shell.
2. **Rider vs overlay** for rounded corners: the app first tries a real window
   per app, falls back to its overlay. Bilva only calls
   `DwmSetWindowAttribute` on the foreground window; the rider is the fallback
   design if DWM refuses.
3. **`GpuPreference=1`** in `UserGpuPreferences` is how an app asks for the
   integrated GPU — relevant to Bilva's two-adapter split (Intel UHD glass,
   RTX 3050 wallpaper).
4. **Per-part frame-time logging** (outlines / text and icons / behind the
   glass / glass) is a cheaper profile than Bilva's single fps line.
5. **Everything IPC** for instant file search (Bilva's search only ranks the
   dock names).
6. **Private fonts with `AddFontMemResourceEx`** — Bilva reads its TTF from a
   file path and fails silently if it is missing.
7. **Update flow**: `version.txt` on GitHub Pages + SHA-256 of the installer +
   silent run. Bilva's DISTRIBUTION.md only says "publish the hash".
8. **Natural-language commands** in Quick Search ("volume 40", "timer 10
   minutes") — Bilva's search is name scoring only.
9. **A single-instance mutex** (`BubuOSRunning`) with a "quit the other one"
   offer; Bilva has none.
10. **`SHAppBarMessage`** for the menu bar instead of a plain topmost window.

## 8. Limits of this reading

- No function-level decompilation: `rea analyze` needs a native provider
  (Ghidra/IDA) and none was available. Everything is PE structure, resources,
  imports and strings.
- The report's own caveat: nothing was executed, so behaviour is inferred.
- The app is closed source and not MIT — the points above are design knowledge.
