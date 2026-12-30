# Phase 1J: periodic 2D transforms

Phase 1J adds coordinate transformations for `Gray` and `Color` fields in `src/transform.rs`. Every node preserves dimensions and kind and resamples its input periodically with a [selectable filter](#resampling). The default is the bilinear filter of `Field::sample` / `RgbField::sample`. Coordinates are normalized to one tile: `u` increases right, `v` increases down. Rotations are clockwise degrees in UV space. A non-square raster still describes one square UV tile, so circles and rotations in UV appear stretched at native pixel aspect; account for aspect in the source if needed.

Only `Gray` and `Color` are accepted. Signed distance is stored as Gray, so it can be resampled, but scaling can change its distance calibration. Normals, paths and layouts are not accepted. All scalar parameters must be finite, and every node returns an error on invalid parameters. Sampling wraps instead of clamping. That does not guarantee matching output edges: a crop, arbitrary rotation or fractional scale may introduce a seam. A render [warns about it](inspect.md#seams). Repeated transforms resample repeatedly, compounding the filter's softening or ringing; there is no antialiasing or mip filtering.

## Nodes

- `translate(input,tx,ty,resample=bilinear)` samples at `(u-tx, v-ty)`: positive `tx` moves features right and positive `ty` moves them down by tile widths/heights, wrapping at the edges.
- `rotate(input,degrees,cx=.5,cy=.5,resample=bilinear)` samples at
  `u' = cx + cos*du + sin*dv`, `v' = cy - sin*du + cos*dv`, where `(du,dv) = (u-cx, v-cy)` and angles are clockwise degrees.
- `scale(input,sx,sy,cx=.5,cy=.5,resample=bilinear)` samples at `(cx + (u-cx)/sx, cy + (v-cy)/sy)`. Factors must be nonzero; `sx=2` doubles feature size, and negative factors mirror that axis.
- `mirror(input,axis=0,resample=bilinear)` reflects with `u -> 1-u` when `axis` is `0` or `2`, and `v -> 1-v` when `axis` is `1` or `2` (`0` flips x, `1` flips y, `2` flips both).
- `symmetry(input,x,y,resample=bilinear)` mirror-folds with repeated triangular copies: `fold(u*x, 2)` and `fold(v*y, 2)`, where `fold(t,2)` is the triangle wave over period 2. `x` and `y` are integers in `1..=64`; `1,1` is identity.
- `skew(input,amount,axis=0,resample=bilinear)` samples at `(u - amount*(v-.5), v)` for `axis=0` (horizontal skew) or `(u, v - amount*(u-.5))` for `axis=1` (vertical skew).
- `polar(input,cx=.5,cy=.5,resample=bilinear)` samples at `(atan2(v-cy, u-cx)/tau, 2*hypot(u-cx, v-cy))`; the angle runs `[0,1)` around the tile and radius is scaled by 2 so the inscribed disk maps to the full `[0,1]` input height. The angle seam is at the positive-u ray.
- `cartesian(input,cx=.5,cy=.5,resample=bilinear)` samples at `(cx + (v/2)*cos(tau*u), cy + (v/2)*sin(tau*u))`. It is the coordinate inverse of `polar`: rows are radius `0..0.5` and columns are angle `0..1`. The center is sampled at the top row's angle `0`; like all transforms it wraps at tile edges.
- `tile(input,x,y,offset_x=0,offset_y=0,resample=bilinear)` repeats the input `x` by `y` times (integers `1..=64`) and samples at `(u*x + offset_x, v*y + offset_y)`. Offsets are added in input-tile units, so a positive offset moves the sampled pattern left/up in output space.
- `crop(input,x,y,width,height,resample=bilinear)` samples the sub-rectangle from `(x,y)` with size `(width,height)` in tile units and stretches it to the full output tile: `(x + u*width, y + v*height)`. `width` and `height` must be positive; coordinates outside `[0,1]` wrap because sampling is periodic.
- `transform2d(input,tx,ty,degrees,sx,sy,resample=bilinear)` combines scale, clockwise rotation and translation around the tile center `(.5,.5)`. It samples at
  `center + S^-1 * R(-degrees) * (p - center - (tx,ty))`, where `p=(u,v)` and `S=diag(sx,sy)`. Equivalently, in forward sampling order it scales by `(sx,sy)`, rotates clockwise by `degrees`, then translates by `(tx,ty)` in output tile widths. `sx` and `sy` must be nonzero; negative values mirror. This is the continuous coordinate composition of `scale(sx,sy) |> rotate(degrees) |> translate(tx,ty)`, though applying separate nodes re-samples between stages and can differ at high frequencies or wrap seams.

## Resampling

A step that moves, scales, bends or stamps a picture has to read it between its texels. All of them take the same setting, `resample=bilinear` (0, default), `nearest` (1) or `bicubic` (2):

- every transform above and `sample`;
- `warp`, `directional_warp`, `slope_warp` and `flow_warp`, for `input` only: the fields that steer them are always read smoothly;
- `region_map`, for the pattern;
- `slope_blur`, `directional_blur` and `pixel_processor`, for each tap. With `mode=min` or `max` nearest keeps exact values; averaging still mixes them;
- `splatter`, `stamp_tops` and `stamp_regions`, for patterns and masks. They also take [`resample=area`](splatter.md#small-stamps) (3), and `filter=` as an older spelling of the same setting.

Everything else works texel by texel or on its own geometry, and refuses the setting with a message.

**Which one:** keep bilinear for heights, noise and color. Use nearest for IDs, regions, hard masks and anything that goes into `edge_detect`, `flood_fill` or a comparison: bilinear puts shades between two cells that belong to neither, so an ID rotated by it gains thin false pieces along every border. Use bicubic to enlarge fine detail, followed by a clamp.

```text
id = voronoi(5,8,output=shade) | rotate(27,resample=nearest)
lines = edge_detect(id,tolerance=.001)
```

It changes only how the source is read, not where, and applies identically to Gray and to each Color channel.

| Code | Filter | Character |
|---:|---|---|
| `0` (default) | bilinear, 2×2 texels | smooth, softens high frequencies |
| `1` | nearest neighbor, one texel | exact source values and crisp edges; blocky when enlarging |
| `2` | bicubic Catmull-Rom, 4×4 texels | sharper than bilinear; can ring and overshoot |

For an axis with `n` texels and sample coordinate `u`, let `p = n*fract(u) - .5`, `i = floor(p)` and `t = p - i`. Texel `k` is centered at `(k+.5)/n`, and all indices wrap modulo `n`, independently per axis, so every filter wraps its sample indices even on non-square rasters.

- **Bilinear** weights texels `i, i+1` by `1-t, t`.
- **Nearest** reads texel `floor(n*fract(u))` without mixing. A sample midway between two centers goes to the right/lower texel. Such ties are routine (`tile(2,2)` hits one at every pixel), so samples within `1e-9` texel below the midpoint count as ties too. This keeps rounding error from choosing sides unevenly.
- **Bicubic** weights texels `i-1, i, i+1, i+2` by
  `(-t+2t²-t³)/2`, `(2-5t²+3t³)/2`, `(t+4t²-3t³)/2`, `(-t²+t³)/2`.
  This is the Keys cubic with `a=-0.5`, accumulated in f64. It passes through source values at texel centers.

Bicubic output is **not** clamped, because linear fields have no fixed range. Next to a hard 0-to-1 step it reaches `-.0625` and `1.0625` at half-texel offsets along one axis. Append `clamp(0,1)` where the range matters, such as masks, roughness or base color.

Name the filter to skip earlier optional controls:

```text
a = rotate(g, 90, .5, .5, 1)
b = g |> tile(2, 2, resample=nearest)
c = crop(g, .125, .125, .75, .75, 2)
```

`rotate(g,90,resample=1)` is equivalent to `a` above. Omitting `resample` and writing `0` give the same node, so switching between them keeps cached results; any other change recomputes that node and its descendants. Rust callers constructing transform `Node` variants directly must set the `resample` field.

None of the filters widens when shrinking, so `scale` below 1 or a large `tile` count can alias in every mode. Lanczos, mipmaps/antialiasing, physical-aspect-aware sampling and a global default filter are deferred. For stamps, `resample=area` does widen.

## Validation and examples

`mirror` axis is `0..=2`; `symmetry` and `tile` repeats are `1..=64`; `skew` axis is `0` or `1`; `scale` and `transform2d` factors are nonzero; `crop` dimensions are positive; rotation and center values must be finite; numeric `resample` is `0..=2`. Invalid patches are rejected before evaluation and leave session caches intact. The transforms integrate with subgraph sockets and `Session` reuse; a Color input produces a Color output and never implicitly converts to Gray.

Try [the transforms example](../examples/transforms.matdesk) (its `pixelated` and `sharpened` bindings compare nearest and bicubic enlargement) and [the adjustment example](../examples/adjustments.matdesk) with the CLI or `Session`. Repeatability is for the same build/platform; there is no GPU path, antialiasing, physical aspect correction or arbitrary affine matrix input.
