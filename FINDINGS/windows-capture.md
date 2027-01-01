# windows-capture — NiiightmareXD/windows-capture

| | |
|---|---|
| Repo | https://github.com/NiiightmareXD/windows-capture |
| Licence | MIT (Bilva is Apache-2.0 → ideas only, no code copied) |
| Read | 2027-01-01, `src/dxgi_duplication_api.rs` (883 lines) |

## What Bilva takes from it

Bilva's capture (`bilva-shell/src/capture.rs`) already does Desktop Duplication;
this file is the reference for the order and the error handling.

### The DDA sequence (`DxgiDuplicationApi::new`)

1. **Per-monitor DPI awareness first** — `SetProcessDpiAwarenessContext(
   DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)`; `E_ACCESSDENIED` means the
   process already has an awareness set, which is fine (not an error).
2. Find the output for the monitor: `IDXGIDevice4::GetAdapter` →
   `IDXGIAdapter::EnumOutputs(i)` → `IDXGIOutput::GetDesc` → compare
   `desc.Monitor` with the monitor's HMONITOR; `DXGI_ERROR_NOT_FOUND` ends the
   loop.
3. **`DuplicateOutput1(&d3d_device, 0, formats.len(), formats.as_ptr())`** —
   the format list is a preference order, not a demand; B8G8R8A8_UNORM is always
   appended (`map_supported_formats`), so the call cannot fail on an unknown
   format. `DuplicateOutput` (no list) is not used.
4. `GetDesc` on the duplication gives the format and dimensions the internal
   staging texture is made from — the format is whatever DXGI picked, so the
   copy path must handle R16G16B16A16_FLOAT, R8G8B8A8 and B8G8R8A8.

### Errors

* `DXGI_ERROR_ACCESS_LOST` (from `AcquireNextFrame` or `ReleaseFrame`) →
  `Error::AccessLost` → the caller **recreates** the duplication
  (`recreate_with_formats`); a second live duplication on the same output is
  rejected, so the old one must be dropped first.
* `DXGI_ERROR_WAIT_TIMEOUT` → `Error::Timeout` (no new frame), not a failure.
* `release_frame_if_needed` runs at the start of every acquire: holding two
  frames is an error, so release the previous one before acquiring.

### What Bilva does differently

Bilva uses `DuplicateOutput` (no format list) on the primary output and falls
back to a GDI copy; the DPI awareness call and the AccessLost → recreate loop
are the two things worth adopting if the capture ever fails on a scaled or
secondary display.
