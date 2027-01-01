# Findings — the Themia list, read one repo at a time

Each file below is one tool from the Themia article *10 Best Free Windows
Desktop Customization Tools* (21 Apr 2026), read on 2026-12-31: its README, its
source tree, the files that matter, and its most-discussed issues. What each
file records is **what is worth using in Bilva** and **what breaks in practice**.

| file | tool | licence | verdict |
|---|---|---|---|
| [lively.md](lively.md) | Lively Wallpaper | GPL-3.0 | **the key find** — quotes Microsoft on the raised-desktop window recipe and implements it; the pause policy is worth copying whole |
| [powertoys.md](powertoys.md) | Microsoft PowerToys | MIT | FancyZones' zone data model and the module isolation pattern |
| [rainmeter.md](rainmeter.md) | Rainmeter | GPL-2.0 | the measure/meter split, the skin window flags, the bang command channel |
| [translucenttb.md](translucenttb.md) | TranslucentTB | GPL-3.0 | how to reach the taskbar without freezing Explorer — and how often Windows breaks it |
| [modernflyouts.md](modernflyouts.md) | ModernFlyouts | MIT | the hook + helper + one window shape for flyouts (archived) |
| [open-shell-menu.md](open-shell-menu.md) | Open-Shell | MIT (see caveat) | the hook-and-retry Start menu injection |
| [files.md](files.md) | Files | MIT + MPL | the Actions command pattern and a file-manager edge-case checklist |
| [fancywm.md](fancywm.md) | FancyWM | PolyForm Perimeter | the tiling layout tree and its mocked tests (not open source) |
| [taskbarx.md](taskbarx.md) | TaskbarX | MIT | centring the taskbar by moving shell windows; the easing table (archived) |
| [themia.md](themia.md) | Themia | proprietary | no repo — the widget catalogue and the free-tier model |
| [nimi-places.md](nimi-places.md) | Nimi Places | donationware | no repo — the desktop icon container model |
| [8gadgetpack.md](8gadgetpack.md) | 8GadgetPack | free proprietary | no repo — the gadget package idea, and the security lesson |

Not on the Themia list, but read the same day:

| file | repo | licence | verdict |
|---|---|---|---|
| [rusty-hub.md](rusty-hub.md) | three repos called "Rusty Hub" (Leinnan, lKuroiKage, rusty-win-tools) | MIT, MIT, none | tray-icon hide/restore, per-app GPU/CPU usage via PDH, a declarative `mod.toml` settings schema, an egui command queue, snapshot UI tests |

Read on 2027-01-01, from a static reverse-engineering report of the closed
BubuOS installer and the shader compiled into the exe:

| file | what it is | licence | verdict |
|---|---|---|---|
| [bubuos-app-1.8.2.md](bubuos-app-1.8.2.md) | what the closed BubuOS 1.8.2 app does: unpacking, PE facts, architecture, feature surface, registry/network, security | **not** MIT (app) | the design knowledge: window-class-per-input, rider vs overlay, `GpuPreference=1`, Everything IPC, per-part frame-time logs |
| [bubuos-glass-embedded.md](bubuos-glass-embedded.md) | the shader inside `BubuOS.exe` (537 lines) vs the public `glass.hlsl` (416) | closed copy of an MIT shader | the liquid merge drawn per piece, `KitFlow`, the loupe, the pull (`Melt`/`Thread`), `PSFrame` with an occlusion list |
| [bubuos-decompiled.md](bubuos-decompiled.md) | the 4,661-function Ghidra decompile (alphamax7/BubuOS-reverse-engineering): APIs BubuOS calls and Bilva never mentions | closed-source app, decompiled | `PrintWindow(hwnd,hdc,2)` thumbnails, `SHAppBarMessage` (QUERYPOS/SETPOS), `StrCmpLogicalW` natural sort, `WlanQueryInterface` SSID, `SystemParametersInfoW`, `GetLastInputInfo`, session/power notifications |

Read on 2027-01-01, the maintained projects matched to Bilva's open problems
(capture, taskbar, search, tiling, bindings):

| file | repo | licence | verdict |
|---|---|---|---|
| [windows-capture.md](windows-capture.md) | NiiightmareXD/windows-capture | MIT | the DDA sequence done right in Rust (DPI context, `DuplicateOutput1` format list, `AccessLost` → recreate); WGC for per-window previews; frames are CPU-side, and it does **not** parse move rects |
| [seelen-ui.md](seelen-ui.md) | eythaann/Seelen-UI | **AGPL-3.0** | the **taskbar guard** (WH_CALLWNDPROC in Explorer, suppress `SWP_SHOWWINDOW` in `WM_WINDOWPOSCHANGING`, fail-open on the PID) and the WorkerW destroy loop |
| [retrobar-managed-shell.md](retrobar-managed-shell.md) | dremin/RetroBar + cairoshell/ManagedShell | **Apache-2.0** both | the tray (`ITrayNotify`, `ShellServiceObject`, pinned icon GUIDs), the task list (`ICollectionView` live filter on `HMonitor`), the `SHAppBarMessage` implementation, full-screen events |
| [flow-launcher.md](flow-launcher.md) | Flow-Launcher/Flow.Launcher | MIT | three file-search backends: Everything SDK, Windows Index over OLE DB, directory walk; the plugin contract and `Result` scoring |
| [windows-rs.md](windows-rs.md) | microsoft/windows-rs | MIT OR Apache-2.0 | what replaces Bilva's 53 `extern "system"` blocks and 17 hand-indexed vtable slots; `windows-bindgen` for a subset |
| [impossible-os.md](impossible-os.md) | rizonesoft/impossible-os | **GPL-3.0-only** (ideas and numbers only) | a complete design-token file (radius, size, spacing, type, elevation, motion), the glass recipe per surface with numbers, `gfx_cached_acrylic` (dirty box → 3r + 3r halo → cached result), the centre-sampled shadow mask, work area = screen − taskbar, placement persisted per title |

Two corrections to that list: the RetroBar link (`pmprog/RetroBar`) is a fork
with 0 stars — the maintained repo is **dremin/RetroBar**; and Lively now lives
at **lively-community/lively** (the old `rocksdanister/lively` redirects).

## The three things this folder adds to FINDINGS.md

1. **Lively documents the answer to Bilva's open question.** Its `WinDesktopCore.cs`
   quotes Microsoft on the "raised desktop": the Progman window is
   `WS_EX_NOREDIRECTIONBITMAP`, DefView is a layered child, and an app that wants
   to draw behind the icons must create **its own layered child HWND under
   DefView**, with `SetLayeredWindowAttributes(bAlpha = 0xFF)` so that DXGI
   presents to it without a CPU path.
2. **Every shell hook breaks on every Windows build.** TranslucentTB's issue
   tracker is a list of "taskbar stays opaque after build N" reports (26H1, 26H2,
   26320.10003 …); ModernFlyouts has five "not working after 24H2" reports and is
   archived; Open-Shell crashes Explorer on the latest build; FancyWM's virtual
   desktop COM class fails. Any Bilva feature that hooks the shell needs a
   graceful fallback and a per-build test.
3. **Licence map.** PowerToys, ModernFlyouts, TaskbarX and Files are MIT and can be reused with
   attribution; Open-Shell is MIT in the repo but its `StartMenu.cpp` header says "confidential",
   so treat the code as do-not-copy. Rainmeter, Lively and TranslucentTB are GPL — ideas only.
   FancyWM is PolyForm Perimeter (not open source). Themia, Nimi Places and 8GadgetPack are
   proprietary.

## Where this leads

The problems these repos exposed, and their fixes, are collected in
[`../PROBLEMS.md`](../PROBLEMS.md) — Lively's raised-desktop recipe is §1–§2
there, TranslucentTB's breakage is §8, FancyWM's virtual-desktop failures are
§10.

## Method

- Source: `gh api repos/<owner>/<repo>/git/trees/HEAD?recursive=1`, the README,
  and `gh issue list --state all --limit 60` sorted by comment count.
- Numbers (stars, licence, branch) are as of 2026-12-31.
- No code was copied; nothing was built or run.
