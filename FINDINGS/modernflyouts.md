# ModernFlyouts

| | |
|---|---|
| Repo | https://github.com/ModernFlyouts-Community/ModernFlyouts |
| Licence | MIT |
| Language | C# / WPF (ModernWpf) |
| Stars | 4.0k (2026-12-31) |
| Status | **archived** (read-only) |

Read 2026-12-31: README, the source tree (428 paths), `ModernFlyouts/FlyoutHandler.cs`, the 60 newest issues.

## What it is

A replacement for the Windows volume / brightness / airplane-mode / lock-keys flyouts, drawn as Fluent-style panels with media session info (album art, track, controls) and an AirPods-style battery indicator.

## Worth using in Bilva

- **The interception design** (`FlyoutHandler.cs`): a `KeyboardHook` catches the volume/media keys, then one of four helpers decides what to show — `AudioFlyoutHelper`, `BrightnessFlyoutHelper`, `AirplaneModeFlyoutHelper`, `LockKeysFlyoutHelper` — and a single `FlyoutWindow` is placed on the preferred monitor. A flyout is "a hook plus a helper plus one window", which is the shape Bilva's flyouts should take.
- **`FlyoutHelperBase`** — the common lifecycle (show, auto-hide timer, focus, monitor selection, pin) is shared, each helper only supplies content. Avoids four copies of the same window logic.
- **The media session panel** — album art, title, transport controls, and a device battery readout — is a ready-made widget spec for Bilva's widget set.
- **Keyboard-hook only**: no injection, no explorer hooks. The least invasive feature in the whole Themia list.

## Issues read (what breaks)

- #1486, #1487, #1499, #1500, #1468 — **"not working after the Windows 11 24H2 update"** (five separate reports). The same breakage pattern as TranslucentTB.
- #1448, #1450, #1501, #1494 — the flyout does not pop up, or only intermittently; #1450 — HP SureView brightness slider not supported.
- #1467 — disabling the audio flyout crashes the app.
- #1496 — flyouts do not appear when Rainmeter is not responding: the hook depends on another app's message pump.
- #1458 — Copilot icon remains after use.
- The project is archived: the flyout APIs it depends on are WinRT/WinUI and keep moving.

## Licence note

MIT — code may be reused with attribution, but the app is archived and its stack (WPF + WinRT) does not match Bilva's wgpu plan. Take the design, not the code.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — PROBLEMS.md §8 (shell hooks) and §14 (licence).
