# Phase 1C: grayscale rendering

> **Historical Phase 1C reference.** The scalar CLI form below still works, but the current CLI also renders color and normal targets, PBR maps, 3D views, discovery and global `--threads` / `--error-format` options; see [README](../README.md), [PBR export](pbr.md), [inspection](inspect.md) and [decisions](decisions.md).

`cargo build --release`, then `target/release/matdesk FILE|- NODE WIDTH HEIGHT OUTPUT.png` renders one scalar binding. Use `-` for UTF-8 stdin. Each dimension is 1–8192. The CLI validates the whole document, evaluates the selected binding and its ancestors, then creates or replaces one 8-bit grayscale PNG (clamp to 0–1, multiply by 255 and round; no gamma conversion). Color/normal targets and PBR export use other PNG formats described in [PBR export](pbr.md); `--view` renders inspection images. Use a separate destination in an existing directory. Errors go to stderr with nonzero exit status (`--error-format json` selects machine-readable reports); writes aren't atomic.

```sh
target/release/matdesk examples/ceramic.matdesk tile 768 768 target/ceramic.png
printf 'a=circle(.5,.5,.34) | levels(-.02,.02,1) | invert()\n' | target/release/matdesk - a 320 200 target/disc.png
```

The [compact syntax](incremental.md) still applies. Optional labels can be supplied in any order. Pipes supply the first field argument, e.g. `clay | blur(.004)` is `blur(clay,.004)`. Scalar parameters are literals. Coordinates are fractions of one tile, right and down from top left. A UV circle on a rectangular raster appears elliptical in square pixels. All operations sample at texel centers.

- [`shape` and `cube`](shapes.md) draw filled shapes with relief.
- [`text`, `svg` and `image`](drawing.md) bring words, drawings and pictures.
- `circle(x,y,radius)` and `rounded_box(x,y,width,height,radius)` return signed UV distance to the nearest repeated shape (negative inside), not a mask. Centers wrap. Circle radius and full box dimensions must be positive; box rounding is 0 through half the shorter side. Overlapping copies use minimum distance, not distance to the boundary of their union.
- `fbm(seed,x,y,octaves)` averages periodic value noise with weights 1, ½, ¼, … normalized by their sum. Each layer doubles both positive integer lattice periods and increments the u64 seed with wrapping. Use 1–16 layers; all periods must fit u32.
- `levels(input,black,white,gamma)` clamps `(input-black)/(white-black)` to 0–1 and raises to `1/gamma`. White must exceed black and gamma must be positive.
- `blend(a,b,mask)` interpolates from field a to b using mask clamped to 0–1. Constants broadcast.
- `blur(input,sigma)` uses two normalized, wrapped Gaussian passes with standard deviations `sigma*width` and `sigma*height` in pixels. Radius is rounded up from three standard deviations. Sigma 0–0.25; zero is identity.
- `warp(input,x,y,amount)` samples the repeating input at `uv + amount*(x,y)`. The signed displacement fields are **not** automatically centered; use `noise(7,8)-.5` for bipolar motion. Amount 0.1 with x=1 samples 10% of the tile width to the right (features move left).
- `directional_warp(input,map,amount,degrees)` uses `(x,y) = map*(cos(angle),sin(angle))`, clockwise degrees from right in UV space.

## Even shares

`equalize(x)` gives each place the share of the tile that is darker than it. Every value then covers the same area: `smoothstep(equalize(x),.3,.31)` leaves 30% black, and in `gradient_stops(equalize(x),...)` the distance between two stops is the share of the tile between them. A tone that covers over a fifth of the tile keeps one value.

## Directional filters and flow

See [the comparison](../examples/flow.matdesk) and [wrapped sampling tests](../tests/flow.rs).

- `directional_blur(input,radius,degrees,samples=8,mode=blur)` places 1–32 evenly spaced taps **on each side** of the center, including the end of each ray. The center is included once. Mode `blur` averages all taps, `min` erodes bright detail and `max` extends it. Radius is 0–.25 of the shorter side, measured in square texels, not per-axis UV. Angle is clockwise from right (0–360); reversing both rays gives the same line. A zero radius returns the input. Increase samples to reduce gaps in long lines.
- `directional_blur(...,way=one)` averages the center and the taps behind it only, so that everything is wiped ahead, in the direction of the angle. `map` from 0 to 1 is the share of the radius at each place. Colors blur too, with `mode=blur`.
- `extend(input,length,degrees=0,falloff=none)` pulls a shape one way by an exact length, 0–2 of the shorter side. A disc becomes a capsule with the same clean edge all around. Each place shows the strongest one behind it, with its gray or color, at full strength or fading along a `linear` or `smooth` falloff. `map` gives each part of the shape its share of the length, so `map=noise(5,40)` makes uneven runs. `mask` says what counts as the shape when brightness does not: use it for colors and for dark things. `output=distance` gives the way travelled, 0 on the shape and 1 at the end of its run and beyond, ready for a curve of your own.
- To grow or shrink a shape to all sides, use [`distance`](cobblestone.md) or `bevel`. `streak` is a cheaper run that takes the fade off the brightness instead of scaling it, which suits rust and dirt.
- `flow_warp(input,x,y,amount,steps=4)` traces a signed UV vector field. From each texel center take 1–32 steps of size `amount/steps`, reading both velocity components at the same wrapped position before moving. Sample the original input only at the final position. This follows a changing direction without repeatedly filtering the image. At one step it has the ordinary XY warp displacement. A zero amount or stationary start is identity. Use negative amounts to trace backward; this does not promise an exact inverse. Subtract .5 from unipolar noise for signed velocities.
- `streak(input,length,degrees=90)` drags bright marks one way: down by default, clockwise from right. Each mark loses 1 of brightness over `length` of the shorter side, so brighter marks run further. Feed it spots of varied brightness and warp the result a little for rust runs, leaks and rain marks. For the opposite tone, invert before and after.
- All warps, `slope_blur` and `directional_blur` read with wrapped bilinear sampling unless [`resample=`](transform.md#resampling) says otherwise.

For the ceramic example, inspect `body`, `chips` and `stamp` separately. Widen the levels interval on `edge` for a softer bevel, or change the seed of `grain` to move pits and chips. The CLI starts fresh each time and has no persistent cache; use `Session` to reuse unchanged fields across edits in memory. Repeatability is for the same build/platform. No automatic antialiasing, color management or GPU acceleration. Gaussian blur uses direct summation through radius 64 per axis, then periodic FFT convolution with the same truncated weights. Floating-point ordering changes: expect small rounding differences, especially near zero. See [cache limits](incremental.md); each retained f32 field costs four bytes per pixel, including anonymous stages. Start small, especially for long graphs.
