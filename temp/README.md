# temp/ — work staged by the TODO pass (2026-12-31)

Everything here is pure logic or shader text that needs no Windows and no GPU,
so it can be tested on any machine. It is a crate of its own (`bilva-temp`,
path dependency on the main crate) so `cargo test` in the root is unchanged.

```sh
cd temp && cargo test      # 56 tests
```

| file | what it is | TODO item |
|---|---|---|
| `src/config.rs` | the one TOML config file: glass parameters (`[glass]`), wallpaper constants (`[wallpaper]`), widget list (`[widgets]`); a small TOML reader for the subset, range checks, errors that name the line | Phase 3 — "One config file (TOML)" |
| `src/shapes.rs` | `BubbleSd` from `glass.hlsl` (the speech bubble and its tail) and the pill — the SDF side of the shape switch | Phase 3 — "Shape switch" |
| `src/items.rs` | draw order (back to front, stable), the scissor rectangle grown by the shadow and clipped to the screen, the premultiplied "over" | Phase 3 — "Item list" |
| `src/glow.rs` | the cursor glow: hard rim (full to 0.80 R, gone by R) and the streak cap | Phase 2 — "Cursor glow" |
| `src/quality.rs` | the integrated-GPU path: 8 taps, half wallpaper, 30 fps | Phase 5 — "Lighter shader path" |
| `shaders/glass.wgsl` | **Spike F** — the WGSL port of `glass.hlsl` PSMain: squircle SDF, bubble, exponential lens refraction, spine rim, chromatic split, mip blur with Vogel taps (20 / 8), press light, grain, hairline, drop shadow, premultiplied over. Not ported: the Apple-kit layers (`uK`), the text shape (`uI.x = 2`), `PSFrame` | Spike F |
| `src/hot_reload.rs` | the shader hot-reload state machine: a change is validated, a bad one keeps the last good shader (PROBLEMS.md §13) | Phase 3 — "Shader hot-reload" |
| `src/text.rs` | SDF text: bilinear sample of the (distance, smoothed distance) texture, `SDF_RANGE` scaling, the 1-px edge | Phase 3 — "Text layer" |
| `src/monitors.rs` | multi-monitor bookkeeping: which monitor a window sits on, restore by device name | Phase 2 — "Multi-monitor" |
| `demo/index.html` | **browser demo** — one self-contained WebGL2 page: the glass maths in GLSL ES 3.00, six sliders, a draggable glass rect over a painted backdrop | Phase 5 — "Browser demo" |
| `shaders/flow.wgsl` | **Spike G** — `FlowSd` / `FlowOwn`: the log-sum-exp smooth union over ≤ 12 neighbours, the blend weight, ownership, blended opacity | Spike G |

## How to merge

- The Rust modules are written against `bilva` (they `use bilva::glass::…` and
  `bilva::geometry::…`). Move a file into `src/` and add `pub mod …;` to
  `src/lib.rs`, then change its `bilva::` paths to `crate::`.
- The shaders are text: put them under `src/shaders/` and `include_str!` them.
  `glass.wgsl` expects `Params` in the uniform block (the `uA`..`uK` layout of
  `glass.hlsl`, documented at the top of the file) and a sampler with mip
  filtering; `flow.wgsl` expects the `Flow` block at `@group(0) @binding(3)`.

## Not verified here

The WGSL has never been compiled — no `naga` in this sandbox. Compile it
before trusting it; `naga` will also tell you whether the `array<f32, 12>`
locals and the `select(...)` calls are fine.
