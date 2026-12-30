# Flood Fill tools

`flood_fill(mask)` returns a typed `region` grid, not an image of random gray values. All operations here take that grid as their first input, produce gray and leave background at zero. Aliases and graph inputs declared `region` preserve the grid. `stamp_regions` makes the same type from [scattered stamps](splatter.md#one-identity-per-piece). See [region identity](cobblestone.md#region-identity) for four-connected wrapping and stable random shades.

```text
parts = flood_fill(mask)
size = region_area(parts)
value = parts | region_stat(noise(47,4,3),mode=mean)
u = parts | region_gradient()
v = parts | region_gradient(90)
stripes = parts | region_map(wave(3,1))
```

Render the [complete example](../examples/regions.matdesk) with `cargo run -- examples/regions.matdesk height 384 256 target/regions.png`. Inspect `average`, `brightest`, `u`, `v`, `stripes` and `slope` separately. Area fractions are often dark; scale them before previewing.

## Measurements

- `region_area(input)` is the number of texels in the component divided by the **whole tile** texel count. The same value is painted on every member. A full tile returns one.
- `region_stat(input,source,mode=mean)` reduces a gray source over just the component's member texels. Modes are `mean`, `min` and `max`. Values are not clipped; the mean uses row-major f64 accumulation. Use `region_random(parts,0)` explicitly if the source or pattern should be the label preview, not a second region grid.

## Local coordinates and mapping

`region_gradient(input,degrees=0)` projects a component's local bounding box onto a direction clockwise from the right (0–360 degrees). The projected box, not the set of occupied samples, spans 0–1. At 0 degrees this is local U, at 90 local V. At 45 it is their average. A one-texel span reads .5. `region_map(input,pattern)` samples a gray pattern once across each local box with wrapped bilinear filtering, or as [`resample=`](transform.md#resampling) says. It stretches the pattern to fit, not to preserve aspect. Holes and exterior pixels stay black.

Each component is walked in texel steps across both seams. For a four-texel segment occupying columns 6,7,0,1 on an eight-wide tile, U is .125,.375,.625,.875 in that order. A component that winds all the way around an axis has no unique local origin there. Only that axis falls back to tile UV, still at texel centers. A ramp can therefore have a cut at the origin on a winding axis; a repeating pattern such as `wave` avoids this discontinuity.

The original flood fill and identity keys are unchanged. Measurements use per-label scratch. Each local operation walks labels on demand with a temporary position plane and a queue sized to the largest component; it does not expand the persistent region buffer. Session caching reuses the finished gray fields. See [seam, winding, type and edit tests](../tests/region_tools.rs).
