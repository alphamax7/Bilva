# The glass shader inside BubuOS.exe (`R_GLASS_HLSL`)

Read on 2027-01-01 from `glass-embedded.hlsl` (537 lines, 35,730 bytes) — the
shader resource compiled into `BubuOS.exe` 1.8.2. It is a newer, larger build
of the public `shader/glass.hlsl` (416 lines, 25,960 bytes; ~230 diff lines).
Same `cbuffer Params : register(b0)` (uA…uK), same `VSMain`/`PSMain` skeleton.

**Licence note.** The public `shader/glass.hlsl` is MIT; this copy lives inside
the closed app, so treat it as reading, not as a file to port verbatim. What it
teaches is a set of techniques.

## What is new against the public shader

| new thing | what it does |
|---|---|
| `cbuffer Flow : register(b2)` | the neighbours of a piece that flows together: `vN = (count, softness, order)`, `vA[12] = (middle rel, half size)`, `vB[12] = (radius, opacity, order)` |
| `FlowSd` / `FlowOwn` | soft-min over ≤12 rounded-rect SDFs; per-pixel ownership and blended opacity |
| `gMelt` | how much of the shape at this pixel comes from the neighbours (`max(sdRoundRect − sd, 0)`) |
| `TailAt` / `BubbleSd` | a speech bubble with the tail in **four** directions (`uJ.z` = 1 below, −1 above, 2 right, −2 left) |
| `PanelFill`, `MenuDay`, `DockDay` for `uK` 8 | light-mode tint for menus and panels, lifted so black text stays readable on any wallpaper |
| `KitFlow` | the same kit highlights (Cdf bands) computed on the **joint** shape — one loop for tiles and menus |
| `uK.x > 9.5` | not glass at all: one plain colour (`uF.rgb`) — the bubble at the top of the screen |
| `PSLoupe` / `LoupeSee` | the magnifying glass (`Win+Shift+Z`): a real lens, calm in the middle, bent towards the rim, chromatic split, pixel grid at zoom > 5, a frame round the pixel being read |
| `PSPull` / `Thread` / `Melt` | pulling the Notification Panel out of the bubble: a tongue, a neck and a drop that melt into whatever they touch (marked "Pro" in the comments) |
| `cbuffer Frame : register(b1) { fN; fOver[16] }` + `PSFrame` | rounded corners and a lit edge on other programs' windows, with an **occlusion list of 16 windows in front** |

## The liquid merge, in detail

`FlowSd(p, h, r)`: `d0 = sdRoundRect(p, h, r)`; if `vN.x > 0.5`, take the plain
minimum `m` of `d0` and the neighbours' SDFs, then

```
s = exp((m − d0)/k) + Σ exp((m − d_i)/k);   d = m − k·log(s)      k = max(vN.y, 0.05)
```

— an exponential smooth-min that is **order-independent**, so every piece
arrives at the same number.

`FlowOwn(p, h, r)` returns `(own, opacity)`: `own` is 1 when this piece's own
SDF is the nearest (ties broken by `vB.z`, the draw order), and the opacity is
the soft-min-weighted blend of the pieces' opacities (`k = vN.y · 1.5`).

**Every piece is still drawn by itself**, in the part of the picture nearest to
it; all of them see the same joint shape there, so edges, refraction and
highlights run on from one piece into the next without a seam. In `PSMain`:

- only when `vN.x > 0.5 && uI.x < 0.5` (rounded rects);
- `join = saturate(vN.y / 3)`, `opacity = lerp(uF.w, own.y, join)`,
  `gMelt = max(sdRoundRect − sd, 0)`;
- a pixel that is not the owner gets `cov = 0` and `alone = 1 − join` (so it
  fades out as the join gets softer), and returns early if nothing is left;
- `mine = 1 − smoothstep(0.02, 0.6, gMelt)` — where two pieces have flowed
  together there is no rectangle to look at (used to drop the press light and
  the rectangular highlights);
- highlights: `KitFlow(p, h, r, sd)` when `vN.x > 0.5`, else `KitInner`.

`KitFlow` loops four Cdf bands on the joint SDF: two thin lines at ±2.5 css px
and two wide glows at ±16·k (dock) or ±40 (menu), with the weights the kit
uses (0.502/0.86 dock, 0.051 menu …).

## The other new passes

- **`PSLoupe`** (magnifier): `sd = (length(p) − R)/dpr`; inside the lens the
  sample point is `lerp(flat, around, w)` where `w = smoothstep(0.30, 0.96, rim)`
  and `around = centre + n·(R + in·dpr·1.6)` — flat in the middle, squeezed in
  from the rim. Chromatic split `n·w·2.2·dpr`; at `zoom > 5` it draws the pixel
  grid and a frame around the read pixel; a specular line `exp(−((in−1)/0.8)²)`
  plus a wide shade. `LoupeSee` switches from `SampleLevel` to `Load` when
  `zoom > 3` ("sharp pixels when they are big").
- **`PSPull`**: `Melt(a, b, k, part)` is a **cubic** smooth-min
  (`min − h³·k/6` with `h = saturate(1 − |a−b|/k)`), and `Thread(p, a, b, ra, rb)`
  is the SDF of a capsule between two points. The shape is
  `sdRoundRect` → melted with a tongue → with the two halves of the neck →
  with the drop; `uI.w` ("ink") makes the drop turn from black to glass as it
  grows; a shadow `0.18·exp(−max(sd,0)/9)` sits around it; the result is a
  black premultiplied shape (a "hole" the glass will pour into).
- **`PSFrame`**: `fOver[16]` — skip a pixel covered by a window in front;
  `uI` = which corners are cut (tl tr br bl); the cut corner is filled by
  sampling the desktop **mirrored outside the nearer edge** (`mx`, `my`) so the
  background and the window's own shadow continue; a 1 px line: white 20 % on
  dark, black 10 % on light; `uJ` = where the window was in the captured
  picture; `uH.x` = sample further out while the window is moving; `uH.w` =
  strength of the edge light.
- **Search field gradient**: `g = lerp(saturate(g), 0.01, lerp(floor(uI.w)/200,
  frac(uI.w), saturate((p.y + uJ.y)/uJ.z)))` — the dark top edge of the search
  field is *part of the glass*, so what buds off it is just as dark, neck and
  all.
- A comment pins the coupling: `SDF_RANGE = 512.0 // must match kSdfRange in
  main.cpp`, and the sources are assembled from `frames.inl` and other `.inl`
  fragments (the repo `.gitignore` ignores `*.cpp`, `*.inl`, `*.h`).

## What Bilva already has, and what this adds

| technique | Bilva |
|---|---|
| squircle SDF, exponential lens, chromatic split, Vogel blur, spine, Cdf shadows, shapes, kit stacks | ported (`src/shaders/glass.wgsl`, `src/shaders/flow.wgsl`) |
| `FlowSd` soft-min, `FlowOwn` | written in `flow.wgsl`, compiles; **not drawn** in the shell yet |
| per-piece drawing over a joint shape (`gMelt`, `alone`) | not in Bilva — Bilva draws one item per piece |
| `KitFlow` on the joint shape | not in Bilva |
| bubble tails in 4 directions | Bilva's `shapes.rs` bubble has one tail direction |
| `uK.x = 10` plain colour item | not in Bilva |
| `PanelFill` / light-mode menu tint | Bilva has the dark kit stacks only |
| `PSLoupe` magnifier | not in Bilva |
| `PSPull` + `Melt`/`Thread` | not in Bilva (no gesture layer) |
| `PSFrame` with an occlusion list | Bilva uses `DwmSetWindowAttribute` on the foreground window only |

## Worth copying (ideas, not code)

1. **Draw the merge per piece** with an ownership weight instead of building
   one merged item — it keeps each piece's own scissor and layer, and the seam
   disappears because every piece evaluates the same joint SDF.
2. **An occlusion list of 16 windows** for anything drawn on other windows'
   frames — cheap and exact (Bilva's corner call ignores windows in front).
3. **Mirror-sample outside the edge** to fill a cut corner: the background and
   the window's own shadow continue into the corner.
4. **`Melt` (cubic smooth-min) + `Thread` (capsule SDF)** is a much smaller
   recipe for the pull gesture than a full flow field.
5. **`LoupeSee`**: `SampleLevel` for smooth magnification, `Load` when the zoom
   is high enough that one texel is several pixels.
6. **A gradient that is part of the glass** (the search field) so anything that
   buds off it inherits the same colour.
