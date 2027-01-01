# Tileable sources

[Compare three sources](../examples/sources.matdesk) or render the combined relief:

```sh
cargo run -- examples/sources.matdesk height 384 256 target/sources.png
```

## Periodic gradient

`wave(x,y,phase=0)` evaluates `(1-cos(2π(xu+yv+phase)))/2` at normalized texel centers. Both cycle counts are integers in 0–1024. `(1,0)` gives vertical bands, `(0,1)` horizontal bands and `(3,2)` a diagonal pattern. With both zero the value is constant. Phase is in turns; adding one turn gives the same pattern. Negative phase is allowed. Whole cycles guarantee periodicity along both axes without resampling a rotated ramp. Equal cycles need not mean equal physical wavelengths on a rectangle. Sample well above two texels per cycle to avoid aliasing. Use `gradient()` for a non-repeating linear ramp within one tile.

## Natural noise

`fractal(seed,x,y=x,octaves=8,roughness=.5,style=smooth)` is the noise to reach for first. Each cell holds one jittered bump with a random slope, so patches have no square corners and no preferred axis, which `noise` and `fbm` do. Values center on .5 and keep the same spread for any number of octaves, so a threshold set on a preview still fits after adding detail. Octaves finer than two texels are left out instead of aliasing.

| Style | Looks like | Use for |
|---|---|---|
| `smooth` | Clouds | Tone variation, warps, patch masks |
| `billow` | Round lumps with sharp creases | Plaster, clay, moss, clouds of rust |
| `ridged` | Sharp crests that branch | Rock, creases, veins; invert for cracks |

- `x`, `y` are base cycles per tile. Unequal counts stretch the pattern along the axis with fewer cycles: `fractal(1,3,60,style=ridged)` gives long horizontal fibers.
- `roughness` is the strength of each octave relative to the one before. Use .35 for soft swells, .5 for natural surfaces and .7 for gritty ones.

`voronoi(seed,x,y=x,jitter=1,output=near)` returns random cells. All outputs of one seed and count share the same cells, so call it once per output. `id` is a whole number for each cell, `x` and `y` the place beside its point in cell units; none of them changes with the size of the picture. `id_regions(voronoi(9,14,output=id))` turns the cells into regions without the gap that `flood_fill` needs.

| Output | Meaning |
|---|---|
| `near`, `second` | Distance to the nearest and second nearest point, in cells |
| `gap` | Their difference: zero on borders, a cheap crack or pebble mask |
| `border` | Exact distance to the border, for joints and cracks of even width |
| `smooth` | Nearest distance with rounded creases, for soft dents and bubbles |
| `shade` | One value per cell in [0,1), the same at every size |
| `facet` | A randomly tilted plane per cell, for crystals, crushed foil and hammered metal |

More values per cell come from the shade: `random(shade*1048576,0,7)`. `cells` also measures the border, but over other cells.

```text
rock = fractal(4,5,style=ridged)
stones = voronoi(9,14,output=gap) | smoothstep(.02,.2)
tint = voronoi(9,14,output=shade)
```

## Editable generators

- [Ridges](../library/ridges.matdesk) folds four layers of periodic value noise around midgray. Increase `sharpness` to narrow the crests. Edit `seed` to change the terrain without changing its base scale.
- [Studs](../library/studs.matdesk) multiplies perpendicular waves. Increase `cutoff` for a smaller footprint or raise `gamma` for a fuller crown. Each tile has `repeats` crowns along each axis. The output is height, not signed distance. For signed UV distance use `circle` or `rounded_box`.

Both are [bundled graphs](../library/README.md), so a local edit can override them without rebuilding the evaluator. Their default outputs and the editable sources are checked together in [discovery tests](../tests/discovery.rs). See [source tests](../tests/sources.rs) for wrapped phase shifts and cache behavior.
