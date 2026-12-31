# TranslucentTB

| | |
|---|---|
| Repo | https://github.com/TranslucentTB/TranslucentTB |
| Licence | GPL-3.0 |
| Language | C++ / WinRT |
| Stars | 21.3k (2026-12-31) |
| Status | active, branch `release` |

Read 2026-12-31: README, the source tree (477 paths), `ExplorerHooks/swcadetour.cpp`, the 60 newest issues.

## What it is

Makes the Windows 10/11 taskbar clear, blurred, acrylic or opaque — per state (desktop, visible window, maximised window, Start open…), with a colour picker and rules per app.

## Worth using in Bilva

- **How it reaches the taskbar** — two mechanisms, both by injecting into `explorer.exe`:
  - `ExplorerHooks/` — a DLL injected into Explorer that detours `SetWindowCompositionAttribute` (`swcadetour.cpp`) so Explorer's own calls are routed to the TranslucentTB worker through a registered window message. The detour deliberately forwards with `SendMessageTimeout(..., SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT, 100 ms)` and returns true if the worker answered — the comment says: *"avoid freezing Explorer if our main process is frozen"*. That is the pattern any Bilva hook into Explorer must copy.
  - `ExplorerTAP/` — a "Taskbar Appearance Provider": a COM interface (`ITaskbarAppearanceService`, `XamlBlurBrush`, `effects/CompositeEffect.cpp`, `FloodEffect.cpp`) injected into Explorer to set the Win11 XAML taskbar's brush directly, because on Windows 11 the old accent API no longer reaches the XAML tree.
  - `Common/undoc/explorer.hpp` collects the undocumented structures in one place.
- **The per-state appearance model** (`Common/config/taskbarappearance.hpp`, `optionaltaskbarappearance.hpp`, `ruledtaskbarappearance.hpp`): one struct per state, optional fields so "unchanged" is expressible, plus per-app rules. A clean config schema.
- **The worker-process split**: the injected DLL is tiny and only forwards; all policy lives in the main process. If Bilva ever tints the taskbar, this is the shape.

## Issues read (what breaks)

The issue tracker is dominated by one thing: **Windows updates break the taskbar effect**.

- #1453 — Windows 11 26H2 (build 26300.9974): taskbar renders **solid black** in every mode (the effect applies, wrongly).
- #1398 — Windows 11 26H1 (build 28120.3393): nothing applied, **while a direct API call still works** — i.e. the injection path failed, not the OS.
- #1390 — "Latest Windows update completely breaks TTB"; #1424 — build 26320.10003; #1397 — build 26320.9876; #1445 — taskbar never becomes transparent.
- #1454 — a feature request for macOS-style dock magnification and taskbar customisation (what Bilva is aiming at).
- #1458 — request for a custom Start button.

## Licence note

GPL-3.0. **Ideas only — no code.** And the issue list is the warning: any taskbar hook is one Windows build away from breaking, and the fallback has to be graceful.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — PROBLEMS.md §8 (taskbar hooks) and §14 (licence).
