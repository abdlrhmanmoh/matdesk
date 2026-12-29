# Phase 1J: periodic 2D transforms

Phase 1J adds coordinate transformations for `Gray` and `Color` fields in `src/transform.rs`. Every node preserves dimensions and kind and samples its input with the same periodic bilinear filter as `Field::sample` / `RgbField::sample` at texel centers. Coordinates are normalized to one tile: `u` increases right, `v` increases down. Rotations are clockwise degrees in UV space. A non-square raster still describes one square UV tile, so circles and rotations in UV appear stretched at native pixel aspect; account for aspect in the source if needed.

Signed distance, normal and layout fields are rejected; only `Gray` and `Color` are accepted. All scalar parameters must be finite, and every node returns an error on invalid parameters. Transforms wrap across tile edges instead of clamping, so periodic sources stay seamless. Bilinear resampling softens high frequencies and repeated transforms compound that softening; there is no antialiasing or mip filtering.

## Nodes

- `translate(input,tx,ty)` samples at `(u-tx, v-ty)`: positive `tx` moves features right and positive `ty` moves them down by tile widths/heights, wrapping at the edges.
- `rotate(input,degrees,cx=.5,cy=.5)` samples at
  `u' = cx + cos*du + sin*dv`, `v' = cy - sin*du + cos*dv`, where `(du,dv) = (u-cx, v-cy)` and angles are clockwise degrees.
- `scale(input,sx,sy,cx=.5,cy=.5)` samples at `(cx + (u-cx)/sx, cy + (v-cy)/sy)`. Factors must be nonzero; `sx=2` doubles feature size, and negative factors mirror that axis.
- `mirror(input,axis=0)` reflects with `u -> 1-u` when `axis` is `0` or `2`, and `v -> 1-v` when `axis` is `1` or `2` (`0` flips x, `1` flips y, `2` flips both).
- `symmetry(input,x,y)` mirror-folds with repeated triangular copies: `fold(u*x, 2)` and `fold(v*y, 2)`, where `fold(t,2)` is the triangle wave over period 2. `x` and `y` are integers in `1..=64`; `1,1` is identity.
- `skew(input,amount,axis=0)` samples at `(u - amount*(v-.5), v)` for `axis=0` (horizontal skew) or `(u, v - amount*(u-.5))` for `axis=1` (vertical skew).
- `polar(input,cx=.5,cy=.5)` samples at `(atan2(v-cy, u-cx)/tau, 2*hypot(u-cx, v-cy))`; the angle runs `[0,1)` around the tile and radius is scaled by 2 so the inscribed disk maps to the full `[0,1]` input height. The angle seam is at the positive-u ray.
- `cartesian(input,cx=.5,cy=.5)` samples at `(cx + (v/2)*cos(tau*u), cy + (v/2)*sin(tau*u))`. It is the coordinate inverse of `polar`: rows are radius `0..0.5` and columns are angle `0..1`. The center is sampled at the top row's angle `0`; like all transforms it wraps at tile edges.
- `tile(input,x,y,offset_x=0,offset_y=0)` repeats the input `x` by `y` times (integers `1..=64`) and samples at `(u*x + offset_x, v*y + offset_y)`. Offsets are added in input-tile units, so a positive offset moves the sampled pattern left/up in output space.
- `crop(input,x,y,width,height)` samples the sub-rectangle from `(x,y)` with size `(width,height)` in tile units and stretches it to the full output tile: `(x + u*width, y + v*height)`. `width` and `height` must be positive; coordinates outside `[0,1]` wrap because sampling is periodic.
- `transform2d(input,tx,ty,degrees,sx,sy)` combines scale, clockwise rotation and translation around the tile center `(.5,.5)`. It samples at
  `center + S^-1 * R(-degrees) * (p - center - (tx,ty))`, where `p=(u,v)` and `S=diag(sx,sy)`. Equivalently, in forward sampling order it scales by `(sx,sy)`, rotates clockwise by `degrees`, then translates by `(tx,ty)` in output tile widths. `sx` and `sy` must be nonzero; negative values mirror. This is the continuous coordinate composition of `scale(sx,sy) |> rotate(degrees) |> translate(tx,ty)`, though applying separate nodes re-samples between stages and can differ at high frequencies or wrap seams.

## Validation and examples

`mirror` axis is `0..=2`; `symmetry` and `tile` repeats are `1..=64`; `skew` axis is `0` or `1`; `scale` and `transform2d` factors are nonzero; `crop` dimensions are positive; rotation and center values must be finite. Invalid patches are rejected before evaluation and leave session caches intact. The transforms integrate with subgraph sockets and `Session` reuse; a Color input produces a Color output and never implicitly converts to Gray.

Try [the transforms example](../examples/transforms.strata) and [the adjustment example](../examples/adjustments.strata) with the CLI or `Session`. Repeatability is for the same build/platform; there is no GPU path, antialiasing, physical aspect correction or arbitrary affine matrix input.
