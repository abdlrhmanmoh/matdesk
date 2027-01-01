# Phase 1I: math, adjustments and color blending

Phase 1I adds per-pixel math and tone adjustments, multistop color mapping, linear grayscale conversion and component blend modes. All kernels are pure Rust CPU code in `src/adjust.rs`; they preserve the engine's finite-field and typed-socket contracts.

## Catalog and discovery

The new operations are declared once in `src/catalog.rs`. The DSL parses their argument grammar from that metadata, and compact discovery uses the same table:

```sh
cargo run -- --nodes adjust
cargo run -- --nodes blend
```

Each output line is the signature and category. Use `--inspect NAME` for details. Rust callers can use `catalog()`, `describe_node(name)` and `NodeInfo::signature()` for catalog operations or `matdesk::discovery` for the full index. Use positional arguments or [labels in any order](incremental.md). A pipe supplies the first field argument; the next argument follows without a leading comma, as with existing nodes:

```text
g=gradient()
tone=g |> curve(.25,.1,.75,.9) |> quantize(16)
red=g |> gradient_stops(0,rgb(0,0,0),1,rgb(1,0,0))
mix=blend_mode(a=red,b=rgb(0,0,1),mask=g,mode=multiply)
```

Repeated stop pairs are written `position, color, position, color, ...`.

## Math nodes (Gray only)

Fields are row-major finite f32 grayscale. Arithmetic runs in f64 and casts back to f32; any non-finite output fails evaluation with `Error::NonFinite`. Binary inputs and scalar literals are broadcast.

- `divide(a,b)` or `a/b` returns `a/b`; an exact zero denominator (including `-0`) returns `0`.
- `power(a,b)` raises `a` to finite `b` (`a.powf(b)`). Invalid domains such as negative base with fractional exponent, or `0` to a negative power, fail the run with `Error::NonFinite`.
- `min(a,b,...)` and `max(a,b,...)` select componentwise over two or more fields.
- `abs(input)` takes the absolute value. `sqrt(input)` returns `0` for negatives.
- `modulo(a,b)` uses floor modulo `a - b*floor(a/b)` so the result follows the divisor's sign; an exact zero divisor returns `0`.
- `fract(input)` is `input - floor(input)`, in `[0,1)`. `floor`, `ceil` and `round` round down, up, and to nearest; `round` sends midpoints away from zero.
- Either edge of `smoothstep` may be a field. Where the two meet or cross it is a step at `low`.
- `smoothstep(input,low,high)` clamps `(input-low)/(high-low)` to `[0,1]` and applies `t*t*(3-2*t)`. Validation requires `low <= high`; equal edges produce a hard step (`0` below, `1` at or above).
- `remap(input,from_min,from_max,to_min,to_max)` clamps the normalized source coordinate to `[0,1]`, then interpolates the output range. Input and output ranges may be reversed; equal source endpoints are rejected.

## Adjustments

- `quantize(input,steps)` clamps to `[0,1]` and snaps to `steps` evenly spaced levels via `round(x*(steps-1))/(steps-1)`. `steps` must be `2..=1024`. `soft=.2` lets a fifth of every step rise smoothly, which keeps terraces and ledges from showing jagged edges; the flats stay flat. A color snaps channel by channel in its sRGB form, so that the steps look even.
- `auto_levels(input)` stretches the field's global minimum and maximum to `[0,1]`. A constant field has no range and returns `0` everywhere.
- `histogram_range(input,low,high)` clamps `(input-low)/(high-low)` to `[0,1]`; validation requires `low < high`.
- `histogram_select(input,position,width)` returns a triangular band centered at `position` with full base width `width`: `max(0, 1 - 2*|input-position|/width)`. Width must be nonnegative; width `0` tests exact equality (`1` if `input == position`, else `0`).
- `curve(input,x1,y1,x2,y2)` evaluates a cubic Bezier tone curve with fixed endpoints `(0,0)` and `(1,1)` and handles `(x1,y1)`, `(x2,y2)`. Input is clamped to `[0,1]`. Handle x values must satisfy `0 <= x1 <= x2 <= 1`; y values are finite but may overshoot outside `[0,1]`. Inversion of x uses 32 bisection steps (coordinate resolution about `2^-33`), and exact input endpoints return exact `0` and `1`.
- `gradient_stops(input, position, color, ...)` maps a scalar field to linear RGB through 2 to 64 stops. Positions must be strictly increasing in `[0,1]`; each color is a `Color` field, which may vary spatially. Interpolation is linear between adjacent stops and clamps to the first or last stop outside the range. Output kind is `Color`.
- `grayscale(input)` converts a `Color` field to `Gray` using Rec.709 linear luminance `0.2126*R + 0.7152*G + 0.0722*B`. There is no implicit conversion from `Normal` or automatic gamma handling.

## Tone controls

The [1M.6 comparison graph](../examples/tone.matdesk) uses two new gray operations. Neither measures the image histogram. Both work on individual texels and preserve uniform inputs as uniform fields.

- `histogram_compress(input,low,high)` clamps the input to [0,1], then maps it linearly into the output interval: `low + clamp(input,0,1) * (high-low)`. Require `0 <= low <= high <= 1`. Equal bounds give a constant. For example, bounds .25 and .75 map black to .25 and white to .75. In contrast, `histogram_range` maps .25 to black and .75 to white with those same bounds.
- `histogram_band(input,low,high,feather=0)` returns one throughout the inclusive interval. Require finite `low <= high` and nonnegative feather. Outside, the weight falls linearly to zero over the feather distance on each side, measured in input units. A zero feather makes a hard cutoff. Equal bounds select a single value, or a triangular band when feather is positive.

Use `levels` before compression to set input black, white and gamma. Use `histogram_scan` for a single threshold rather than a bounded selection. The existing stretch, scan, select and curve calls are unchanged.

## Shaping comparison

[Compare levels, scan and curves](../examples/shaping.matdesk) on the same ramp. For input black .25 and white .75, `levels(.25,.75,1)` matches `histogram_scan(.5,.5)`. Gamma .5 squares that normalized value; gamma 2 takes its square root. Add `histogram_compress(.125,.875)` after gamma for output black and white. This keeps the gamma stage reusable when only the endpoints change.

For a hard cut, use a zero-width scan (equality stays black). For eased shoulders, feed a soft scan into `curve(.33333334,0,.6666667,1)`. This approximates cubic smoothstep while leaving the scan position and width independently editable. These combinations cover the grayscale comparison without changing any version 1 signatures.

## Per-channel levels

Import [ChannelLevels](../examples/materials/channel_levels.matdesk) and pipe a linear color through it. The default is neutral. Each channel has independent `_black`, `_white` and `_gamma` parameters. The correction is `x + (levels(unit,black,white,gamma) - unit)` with `unit = clamp(x,0,1)`. The offset outside [0,1] is retained; this is not a display gamut clamp. Use `srgb` to decode picked bytes before grading, never on already linear fields.

```sh
target/release/matdesk examples/channel_levels.matdesk source 384 256 target/source.png
target/release/matdesk examples/channel_levels.matdesk graded 384 256 target/graded.png --set red_gamma=.6 --compare target/source.png
```

Only red changes in this [example](../examples/channel_levels.matdesk); the original height and normal are reusable.

## Three-stop palettes

Import [Palette](../examples/materials/palette.matdesk) and use `tone | @Palette(shadow=dark,middle=mid,light=pale,pivot=.4,ease=.6)` with three linear color fields. The middle stop must lie strictly between 0 and 1. At ease 0 the result follows the existing linear gradient; at 1 each interval uses smoothstep, keeping all three swatches fixed. Use `srgb` for byte swatches or `rgb` for already-linear components. [Swatches](../examples/palettes.matdesk) renders the two settings in the top and bottom halves of `comparison`.

## Blend modes

`blend_mode(a,b,mask,mode)` accepts either two `Gray` fields or two `Color` fields with a `Gray` mask. It preserves the input kind and rejects mixed kinds or a non-gray mask. The mask is clamped to `[0,1]`; output is `a` when the mask is `0`, the blended value when `1`, and linear interpolation between them otherwise.

|`mode`|Operation|Formula on `a` and `b`|
|---:|---|---|
|0|normal|`b`|
|1|multiply|`a*b`|
|2|screen|`1-(1-a)*(1-b)`|
|3|overlay|`2*a*b` if `a<=.5`, else `1-2*(1-a)*(1-b)`|
|4|darken|`min(a,b)`|
|5|lighten|`max(a,b)`|
|6|add|`a+b`|
|7|subtract|`a-b`|
|8|difference|`abs(a-b)`|
|9|exclusion|`a+b-2*a*b`|
|10|soft_light|`a+(2*b-1)*a*(1-a)`|
|11|hard_light|`2*a*b` if `b<=.5`, else `1-2*(1-a)*(1-b)`|

Modes `6`–`8` and the mask mix are not clamped to `[0,1]`; values are linear scene components and may go out of gamut. No mode includes gamma conversion. Use integer `0..=11` or, respectively, `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `add`, `subtract`, `difference`, `exclusion`, `soft_light`, `hard_light`.

## Typing, validation and caching

Math and adjustment inputs are `Gray` only. `GradientStops` is `Gray -> Color`; `Grayscale` is `Color -> Gray`; `BlendMode` preserves `Gray` or `Color`. New `Node` variants validate finite scalar parameters during `Graph::insert` and `Session::apply`; invalid patches leave existing cached fields untouched. Session identity compares all scalar parameters bit-for-bit, including signed zero and arbitrary-length stop positions, while the untyped `Graph` API remains compatible.

Limitations: most operations are pointwise; `auto_levels` scans the full input for extrema and participates in session caching. There is no antialiasing, per-channel curve editor or alpha channel. `auto_levels` and histogram nodes operate on finite floating values, not normalized histograms. See [the transforms pack](transform.md) for periodic spatial operations and [the PBR guide](pbr.md) for map conventions.
