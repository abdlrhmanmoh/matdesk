# 1X: scalar programs

Try [embossed dots](../examples/processors.matdesk): `matdesk examples/processors.matdesk height 384 256 dots.png`. Inspect `stripe` to see the field before stamp placement.

`pixel_processor(input,seed,op,value,...)` returns gray. `pattern_processor(input,columns,rows,seed,op,value,...)` returns a layout for `splatter`. Both start a scalar accumulator at the periodic bilinear gray input sampled at the current center (texel or grid cell). No reads from the result, loops, branches or external state.

Each of 1–32 instruction pairs transforms the accumulator `a` with a finite number `k`:

- `add,k` and `mul,k`: add k or multiply by k.
- `u,k` and `v,k`: add k times the respective normalized center coordinate. These ramps can introduce a discontinuity; `wave,1` after integer ramps closes the phase.
- `wave,k`: replace with `0.5 - 0.5*cos(2πka)`.
- `random,k`: add k times a [0,1) draw keyed by seed, row-major index and zero-based instruction slot.
- `tap_x,k` and `tap_y,k`: add another sample of the original input shifted by k tile widths or heights, wrapping both axes.

Pixel output is unclamped. Pattern grids have 1–256 cells per axis. Clamp the final value to [0,1] for stamp side in cell units; zero skips emission. Emit centered, unrotated stamps in row-major order, with a separate seeded variant draw. At most 65,536 stamps and 33 reads per invocation. Invalid programs, counts and types reject edits before publication. Nonfinite arithmetic fails evaluation even if a later clamp could hide it.
