# Paths, strokes, continuous patterns and curve layouts

A path is a reusable value, not a pixel field. Draw it with `stroke`, or place stamps along it with `curve_layout` and the existing [`splatter`](splatter.md). Geometry lives in `src/path.rs`.

```text
wire = path(0,1, .1,.7, .3,.25, .62,.55, .9,.2)
disc = circle(.5,.5,.45) | levels(-.01,.01,1) | invert()
curve = wire | stroke(.035) | levels(-.004,.004,1) | invert()
rivets = wire | curve_layout(17,18,.025,.045,1)
height = rivets | splatter(curve*.4,1,disc)
```

## `path(closed,smooth,x,y,...) -> path`

- `closed`: `0` open, `1` joins the last point back to the first. `smooth`: `0` straight segments, `1` a centripetal Catmull-Rom spline through every point. Both are required integers.
- Give 2–64 `x,y` pairs, each coordinate finite and in `[-1,2]`. `x` increases right and `y` down, in tile widths and heights. Labels, if used, repeat: `x=.1,y=.5,x=.9,y=.5`.
- Coordinates are **unwrapped**: `.95` to `1.05` is a short step over the seam, while `.95` to `.05` runs back across the whole tile.
- Consecutive equal points count once. A path whose points are all equal has zero length and is rejected. A closed path may repeat its first point at the end.
- An open spline leaves its ends along a reflected neighbor; a two-point spline is a straight line. Splines can bulge past the hull of their points, including slightly outside `[-1,2]`.

The path is flattened once into a polyline with cumulative arc lengths: one segment per straight span and 32 chords per spline span, so at most 2,048 segments. Flattening does not depend on output resolution. Very long, tight spans can show their chords at large sizes; add points there.

## `stroke(path,width) -> gray`

A periodic signed distance field, like `circle` and `rounded_box`: negative inside, positive outside, in tile UV units. `width` is the full thickness and must be positive. Caps and joins are round.

- The value is the distance to the nearest flattened segment, over all its periodic copies, minus `width/2`. Outside, that is the distance to the stroke's edge. Inside, it is depth relative to the centerline, so where a stroke overlaps itself it is not the distance to the merged outline.
- There is no antialiasing. Convert to a mask with `levels(-.004,.004,1) | invert()`, or feed the mask to `bevel` or `distance`.
- Distances are measured in UV. On a non-square raster a stroke has different pixel thickness horizontally and vertically, as circles do.
- Evaluation is exact on the CPU for the flattened path. Each 16×16 texel block first discards segments that cannot be nearest to any of its texels; this does not change results.

## Continuous mapping

`curve_map(path,pattern,width,repeats=1) -> gray|color` bends a gray or linear RGB pattern along a path without placing stamps. The result has the pattern's kind. See [the trim example](../examples/curve_map.matdesk).

```text
strand = path(0,1, 0,.82, .25,.76, .75,.88, 1,.82)
height = strand | curve_map(wave(1,1), width=.08, repeats=16)
mask = strand | curve_map(1,.08)
```

- The footprint is the same round-capped band as `stroke`, including the boundary. Full UV width must be positive. Outside is zero or black; use the mask above to blend onto a background. No edge antialiasing.
- Project each texel center onto the nearest periodic chord, clamping to its endpoints. Exact distance ties favor the earliest chord in traversal order, then the lowest tile shift in Y, then X. Crossings select one strand, not a blend.
- U is cumulative arc length to the projection divided by total length, times 1–64 whole repeats. Bilinear filtering wraps U, so the end and start share a phase on closed loops. Use a horizontally tileable pattern. Open caps hold the endpoint phase.
- For unit chord direction `(dx,dy)` and offset `(x,y)` from the projection, V is `.5 + (dx*y - dy*x)/width`. Positive points down on a rightward chord. Filtering clamps V to the outer row centers. Reversal flips both axes. Corners and changes of nearest chord can pinch or jump; smooth paths reduce this effect.
- Editing width, repeats or the pattern reuses cached path geometry. Rust callers use `Node::CurveMap`. The version 1 path, stroke and stamp algorithms are unchanged.

## `curve_layout(path,seed,count,min,max,align=1) -> layout`

Creates `count` stamps (1–65,536) evenly spaced by arc length, for use by any number of `splatter` passes.

- **Closed** paths place stamp `i` at `i/count` of the length, so the start is not repeated. **Open** paths use `i/(count-1)` and include both ends; `count=1` uses the midpoint.
- Each stamp's side is drawn from `min` to `max` (`0 < min` and `max <= 1`; none is larger than `max`), and it picks one `splatter` variant. Both depend only on `seed` (u64) and stamp index, not on the path. The seed never moves stamps. Validation requires `count * max² <= 256`.
- `align=1` turns each stamp's local +X (left to right in the pattern) along the path direction. `align=0` keeps stamps upright. Reversing the point order reverses aligned stamps.
- The direction is that of the flattened segment, so on splines it is within one chord of the true tangent. At a corner a stamp follows the outgoing segment; at an open end, the incoming one.
- Later stamps cover earlier ones. On a closed path the last stamp can therefore overlap the first.

## Seams

Paths themselves never wrap; `stroke`, `curve_map` and `splatter` do. Moving every point by a whole tile gives the same image, up to floating-point rounding.

For a strand that repeats across the tile, use an open path whose ends are exactly one tile apart, such as `0,.88` and `1,.88`, with matching end slopes. When scattering on such a path, its two end stamps land on the same spot. To avoid that, end the path one stamp spacing early.

## Curves with handles and from files

- `bezier("M.1 .7C.2 .2 .4 .2 .5 .5S.8 .8 .9 .3")` takes the path data of SVG in tile coordinates: `C` gives two handles and a point, `S` continues smoothly, `Z` closes. One curve per call, within -1 to 2.
- `svg_path("logo.svg",3)` takes the third curve of a drawing. See [drawings](drawing.md#drawings).
- `fill(path)` is white inside, also for paths that cross the border.

## Spacing, size and spread along a path

`curve_layout` takes these settings by name. Without them layouts stay as they were.

|Setting|Effect|
|---|---|
|`step=.05`|a stamp every .05 tiles instead of a fixed number; `count` is then the most. Loops, and paths that end whole tiles from their start, stretch the step a little to close evenly|
|`from=.2,to=.8`|only this part of the path|
|`scale_start=1,scale_end=.2`|size changes evenly along the way|
|`side=.04`|a row beside the path, to the right of its direction; negative is left|
|`random_side=.03`|each stamp up to this far to either side|
|`random_turn=25`|each stamp turned by up to 25 degrees either way, from the path or from upright|

Everything that changes a layout works after it: `stamp_size` with a map for any other course of the size, `stamp_move`, `stamp_turn`, `stamp_keep`.

`stroke(path,width,start=1,end=0)` narrows a line to a point, for roots, cracks and hairs.

## Types, caching and errors

- Paths can be aliased, passed to subgraphs as `name:path` and exported with `out`. They are not implicitly converted: transforms, blurs and arithmetic reject them. See [subgraphs](subgraphs.md).
- A [session](incremental.md) reuses path geometry at every resolution. Strokes and layouts are cached per resolution. Editing a stroke's width leaves the path and layouts cached; editing a path recomputes everything derived from it, including for a signed-zero change. Rejected edits leave caches intact.
- A path or layout cannot be written as a PNG; the CLI says to render it through `stroke` or `splatter`. Rust callers can build `Node::Path`, `Node::Stroke` and `Node::CurveLayout` directly, with the same validation. There is no public geometry accessor on `Run`.

[The example](../examples/curve_scatter.matdesk) combines riveted wire, stitches around a loop and a strand that tiles:

```sh
cargo run --release -- examples/curve_scatter.matdesk --pbr 512 512 target/curve
cargo run --release -- examples/curve_scatter.matdesk --view tiled 512 target/curve-tiled.png
cargo run -- --nodes path
```

Deferred: ribbons of changing width and path booleans.
