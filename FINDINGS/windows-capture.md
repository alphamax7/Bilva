# windows-capture

| | |
|---|---|
| Repo | https://github.com/NiiightmareXD/windows-capture |
| Licence | MIT (`LICENCE`) |
| Language | Rust (crate `windows-capture` 2.1.0) |
| Stars | 541 (2027-01-01) |
| Status | active, pushed 2026-12-30 |

Read 2027-01-01: README, `src/dxgi_duplication_api.rs`, `src/frame.rs`, the
20 newest issues.

## What it is

A Rust wrapper over **Windows Graphics Capture** (a per-monitor or per-window
capture session with a callback) and, in a separate module, over the **DXGI
Desktop Duplication** API (`DxgiDuplicationApi`). It also carries a video
encoder and a Python binding.

## Worth using in Bilva

- **The DDA sequence, as Bilva should write it** (`dxgi_duplication_api.rs`):
  - calls `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` before
    `DuplicateOutput1` — the same measured requirement as PROBLEMS.md §4;
  - passes the format list `{ R16G16B16A16_FLOAT, R8G8B8A8_UNORM, B8G8R8A8_UNORM }`
    and always appends `B8G8R8A8_UNORM` so the fallback is safe;
  - `DXGI_ERROR_ACCESS_LOST` → `recreate()` (rebuilds the duplication), the
    normal path after a mode change;
  - `DXGI_ERROR_WAIT_TIMEOUT` → `Error::Timeout`, keep the last frame.
- **The WGC settings struct** (`src/settings.rs`) is the complete list of
  toggles a WGC capture session has: `ColorFormat`, `CursorCaptureSettings`,
  `DirtyRegionSettings`, `DrawBorderSettings` (the yellow border),
  `MinimumUpdateIntervalSettings`, `SecondaryWindowSettings` — the same set
  Bilva would need for **per-window previews in the overview**.
- **Dirty regions exist only on the WGC path**: `Frame::dirty_regions()`
  (`IDirect3D11CaptureFrame2::DirtyRegions`, Windows 11). The DDA path exposes
  the raw `DXGI_OUTDUPL_FRAME_INFO` (`frame_info()`) but **does not parse**
  dirty or move rects — you read the metadata buffer yourself. So this crate
  does not fix Bilva's missing move-rect handling (PROBLEMS.md §4).
- **Frames are CPU-side.** Both paths give a `FrameBuffer` from a staging
  texture (`buffer()`, `save_as_image()`), not a GPU texture. Bilva's wgpu
  pipeline would still do its own copy — the crate is a reference, not a
  drop-in.

## Issues read (what breaks)

- #222 (open) — request to allow an **external D3D11 device** and to decouple
  frame consumption from the WGC callback cadence: the crate does not let the
  caller supply the device.
- #210 — `minimum_update_interval` 0/1 capped at ~55 fps on a Win11 laptop
  with Optimus (two adapters) despite a 165 Hz display.
- #221 — `Monitor::name()` queries the target name on the source adapter and
  can return another monitor's name.
- #207 — `window_name` capture always fails for own-process windows, and the
  frame buffer dangles after the capture stops.
- #223 (open) — `RequestAccessAsync(Borderless)` must come before
  `IsBorderRequired(false)`; the border API is unsupported on some builds.
- #187 — `graphics_capture` example panicked with `0x800401FD` (object not
  connected to server): the WGC handler runs on a different thread.

## Licence note

MIT — usable with attribution in `NOTICE`. The crate's dependency tree is the
`windows` crates plus rayon; Bilva would add it as a dev/reference dependency,
not necessarily link it.

---

See also: [`PROBLEMS.md`](../PROBLEMS.md) — §4 (capture pitfalls), §13 (shader
loop), §10 (multi-monitor).
