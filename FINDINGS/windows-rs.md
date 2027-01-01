# windows-rs

| | |
|---|---|
| Repo | https://github.com/microsoft/windows-rs |
| Licence | MIT OR Apache-2.0 (`license-mit`, `license-apache-2.0`) |
| Language | Rust |
| Stars | 13.2k (2027-01-01) |
| Status | active, pushed 2027-01-01 |

Read 2027-01-01: the repo README, the crate list, `crates/libs/*`.

## What it is

Microsoft's own Rust bindings for Win32, COM and WinRT. Not one crate: the
README lists a family — `windows` (projected COM/WinRT APIs behind feature
flags), `windows-sys` (raw, flat bindings), `windows-core` (COM/WinRT types
and the `#[implement]` macros), `windows-result`, `windows-strings`,
`windows-link` (link C functions without import libraries), `windows-bindgen`
(generate a project-specific subset), plus focused crates:
`windows-registry`, `windows-version`, `windows-composition`, `windows-text`
(DirectWrite), `windows-webview`, `windows-window`, `windows-pickers`,
`windows-canvas` (Direct2D), `windows-future`, `windows-threading`.

## Worth using in Bilva

Bilva today has **53 `extern "system"` blocks** and **17 hand-indexed vtable
calls** in `bilva-shell/src/capture.rs` — e.g. `slot(self.duplication, 8)` =
`AcquireNextFrame`, `slot(self.duplication, 9)` = `GetFrameDirtyRects`,
`slot(self.duplication, 14)` = `ReleaseFrame`, `slot(output5, 26)` =
`DuplicateOutput1`, `slot(device, 40)` = `CreateTexture2D`,
`slot(self.gpu.context, 47 / 14 / 15)` = the D3D11 context map/unmap. A wrong
slot index is not a compile error — it is a crash or a silent wrong call at
runtime. With `windows` these become typed calls on `IDXGIOutputDuplication`,
`ID3D11Device`, `ID3D11DeviceContext`:

- `windows-bindgen` can emit **only the interfaces Bilva uses** (a `--filter`
  over `IDXGIOutputDuplication`, `ID3D11DeviceContext`, `IDXGIOutput5`,
  `IDCompositionDevice`, …), which keeps compile time and code size down and
  is the right way to adopt it without pulling the whole Win32 surface.
- `windows-link` links the plain C functions (the `extern "system"` blocks in
  `bilva-shell/src/main.rs` and `bilva-wallpaper/src/main.rs` — 18 and 14 of
  them) without import libraries.
- `windows-version` answers the build checks Bilva already does by hand
  (Windows 10 2004 for `WDA_EXCLUDEFROMCAPTURE`, 22000 for the corner
  attribute, 26100 for the raised desktop).
- `windows-registry` replaces the `HKCU\…\UserGpuPreferences` and
  `Control Panel\Desktop` string reads.
- `windows-text` (DirectWrite) and `windows-canvas` (Direct2D) are the safe
  wrappers if Bilva ever wants DWrite text metrics without hand bindings.

**Caveats.** The `windows` crate is heavy to compile and its API changes
between major versions — pin the exact version and adopt **one module at a
time** (capture first: it is the file with the most vtable slots). wgpu already
depends on the `windows`/`windows-sys` crates; a second major version in the
graph still builds (major versions are distinct crates) but doubles the
compile time, so pick the same major wgpu uses. `windows-sys` is the cheaper
choice where only raw FFI is needed.

## Licence note

MIT OR Apache-2.0 — compatible with Bilva's Apache-2.0; use the Apache-2.0
branch for the `NOTICE`.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — §4 (capture), §14 (licence).
