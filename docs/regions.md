# Flood Fill tools

`flood_fill(mask)` returns a typed `region` grid, not an image of random gray values. All operations here take that grid as their first input and leave background at zero. They give gray, or color where noted. Aliases and graph inputs declared `region` preserve the grid. `stamp_regions` makes the same type from [scattered stamps](splatter.md#one-identity-per-piece). See [region identity](cobblestone.md#region-identity) for four-connected wrapping and stable random shades.

```text
parts = flood_fill(mask)
size = region_area(parts)
value = parts | region_stat(noise(47,4,3),mode=mean)
u = parts | region_gradient()
v = parts | region_gradient(90)
stripes = parts | region_map(wave(3,1))
```

Render the [complete example](../examples/regions.matdesk) with `cargo run -- examples/regions.matdesk height 384 256 target/regions.png`. Inspect `average`, `brightest`, `u`, `v`, `stripes` and `slope` separately. Area fractions are often dark; scale them before previewing.

## Which one

|To give each piece its own|use|
|---|---|
|shade, for height, roughness or a mask|`region_random(parts,3)`|
|color around a middle color|`region_color(parts,3,color=stone,hue=.1)`|
|color from a picture or a gradient map|`region_stat(parts,picture,mode=middle)`|
|tilt in a direction of its own|`region_gradient(parts,random=360)`|
|grain, wood or stone, turned and moved|`region_map(parts,wood,fit=tile,random_turn=360,random_shift=1)`|
|one of several patterns|`region_map(parts,a,b,c)`|
|number, to select or sort by|`region_value(parts,index)`|

[Slabs of slate](../examples/crazy_paving.matdesk) use most of them.

## Measurements

- `region_area(input)` is the number of texels in the component divided by the **whole tile** texel count. The same value is painted on every member. A full tile returns one.
- `region_stat(input,source,mode=mean)` reduces a gray source over just the component's member texels. Modes are `mean`, `min`, `max` and `middle`, which reads the source at the middle of the piece. `mean` and `middle` also take a color and give one. Values are not clipped; the mean uses row-major f64 accumulation. Use `region_random(parts,0)` explicitly if the source or pattern should be the label preview, not a second region grid.

- `region_value(input,what)` paints a number of each piece: `x` and `y` of the middle of its area, `width` and `height` of its box, all as shares of the tile, `index` from 1 up in reading order, or `order`, the same from 0 to 1. The order follows the middles, so it is the same at every resolution as long as the pieces are. `modulo(region_value(parts,index),3)` counts 0, 1, 2 over and over.
- `region_color(input,seed,color=,hue=1,saturation=.3,brightness=.3)` draws a color around `color`, which may be a picture: then each piece starts from its mean there. `hue` is the share of the color circle to draw from, .05 for slates or bricks of one kind and 1 for confetti.

## Local coordinates and mapping

`region_gradient(input,degrees=0)` projects a component's local bounding box onto a direction clockwise from the right (0–360 degrees). The projected box, not the set of occupied samples, spans 0–1. At 0 degrees this is local U, at 90 local V. At 45 it is their average. A one-texel span reads .5. `region_map(input,pattern)` samples a gray pattern once across each local box with wrapped bilinear filtering, or as [`resample=`](transform.md#resampling) says. It stretches the pattern to fit, not to preserve aspect. Holes and exterior pixels stay black.

Each component is walked in texel steps across both seams. For a four-texel segment occupying columns 6,7,0,1 on an eight-wide tile, U is .125,.375,.625,.875 in that order. A component that winds all the way around an axis has no unique local origin there. Only that axis falls back to tile UV, still at texel centers. A ramp can therefore have a cut at the origin on a winding axis; a repeating pattern such as `wave` avoids this discontinuity.

### A direction and slope for each piece

`region_gradient` has settings that count for a piece as a whole. `random=360` turns each ramp any way, less keeps them within that range around `degrees`. `map` turns by `map_degrees` times its mean on the piece, `slope` scales the ramp around .5, as a number or a map. `fit=box` runs from 0 to 1 over every piece. `fit=even` rises by the same amount per distance on all of them, a full 0 to 1 over the shorter side of the tile, as real slabs that lie at an angle do.

### Patterns with a will of their own

`region_map` takes up to 16 patterns, all gray or all color. Each piece gets one at random, or the one that `pick` says from 0 to 1.

- `fit=box` stretches the pattern to the box, `cover` keeps its proportions and covers the box, `tile` leaves it at the size it has on the tile. Use `tile` for wood, stone and cloth: large and small pieces then look cut from the same sheet.
- `turn` in degrees, `scale` as a factor and `shift_x`, `shift_y` as shares of the pattern are numbers or maps. A map counts by its mean on the piece, so `turn=region_random(parts,4)*90` works. `random_turn`, `random_scale`, `random_shift` and `flip` add chance.
- `vary=.4` takes up to 40 % of the brightness away from each piece, `lift` adds to it.
- `resample=area` averages what a small piece shrinks. Use it when hundreds of pieces get a detailed pattern.

### What counts as one piece

Pieces that touch at a corner only stay apart, unless `flood_fill(mask,diagonal=on)` joins them. Two pieces merge when the joint between them closes at a low resolution, so keep joints two texels wide or more. A stamp from `stamp_regions` that others cut in two is one piece for `region_value`, `region_color` and every setting above. Plain `region_gradient(parts)` and `region_map(parts,gray)` treat its parts apart, as they always have; `slope=1` makes the difference.

The original flood fill and identity keys are unchanged. Measurements use per-label scratch. Each local operation walks labels on demand with a temporary position plane and a queue sized to the largest component; it does not expand the persistent region buffer. Session caching reuses the finished gray fields. See [seam, winding, type and edit tests](../tests/region_tools.rs).
