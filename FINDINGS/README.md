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
