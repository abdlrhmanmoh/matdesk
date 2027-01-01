# Phase 1H — Splatter

A layout is a cached list of placements, not a pixel field. Feed it to as many `splatter` passes as needed. Patterns, masks, density and backgrounds are ordinary expressions; native nodes and [subgraph outputs](subgraphs.md) follow exactly the same rules.

```text
spots = scatter_layout(47,120,.04,.17,360,noise(81,3,4))
disc = circle(.5,.5,.4) | levels(-.008,.008,1) | invert()
mask = splatter(spots,0,1,disc)
height = spots | splatter(.05,gradient(),disc)
base_color = spots | splatter(rgb(.02,.01,.01),rgb(.6,.1,.02),disc)
```

## Contract

- `scatter_layout(seed,count,min,max,degrees[,density])` takes a `u64` seed, 0–65,536 candidate stamps and a uniform square side length in normalized tile UV (`0 < min <= max <= 1`). Equal endpoints fix the size. `degrees` is a clockwise random range from zero up to the supplied maximum, 0–360, in image coordinates (+Y down). Zero fixes orientation. Uniform independent centers on the unit torus; no grid, spacing guarantee or collision rejection.
- Optional Gray `density` is a probability, not coverage. Sample periodically at the candidate center, clamp to [0,1] and compare against a separate seeded draw. Zero rejects everything; one keeps everything. Candidate index and separate random lanes determine center, acceptance, side, rotation and variant. Changing count preserves the common candidate prefix; thinning never re-rolls surviving stamps. Repeatability is for the same build and domain; rasterized density can change with resolution.
- `splatter(layout,background,pattern[,mask])` or `layout | splatter(background,pattern[,mask])`. Background and patterns must all be Gray or all Color (linear RGB); the result has that type. Without a Gray mask, the entire stamp square is opaque. For 2–16 variants supply pairs: `splatter(l,bg,a,mask_a,b,mask_b,...)`. Use `1` for opaque. Each placement's uniform choice selects one equal-width bin. **Keep variant order, number, masks and `resample` identical across passes**; independent calls do not validate this relationship. To inspect cumulative coverage, use zero background and constant one for every pattern.
- Later accepted candidates cover earlier ones. Inverse-transform destination texel centers, sample source and mask with the [filter](#small-stamps) (clamp to source edge), then `old * (1-alpha) + pattern * alpha`, with sampled alpha clamped to [0,1]. Supply straight, not premultiplied, data. Height and roughness use this same rule, not maximum or addition. Generate normals and AO from the final height; tangent normals cannot be splattered directly.
- The rasterizer copies the background once and visits only each rotated square's unwrapped bounding box. Destination addresses wrap in both axes, including corners. Large rotated stamps can overlap their own periodic copies; ties within a stamp use increasing unwrapped row then column. UV squares appear rectangular at non-square resolutions. The validation budget `count * max² <= 256` bounds nominal source area before density; rotated boxes can cost up to twice that plus pixel rounding. Not a memory budget. Each pass repeats sampling, not layout generation. Rows are shared among workers with the same result for any number of them.
- Layouts use the usual per-resolution session cache. A tint edit independent of density and masks can reuse layout, height, roughness, normals and AO. Layouts can be aliased but are not PNG targets or required field socket types. No special graph-instance syntax, per-stamp graph evaluation, weighted variant table or per-candidate graph inputs.

## Small stamps

A pattern is rendered at the size of the whole tile, then drawn at the size of the stamp. A leaf one tenth of the tile wide shows ten pattern texels per output texel.

- `resample=bilinear`, the default, reads only the four nearest of them. Thin veins and mask edges turn jagged or break up, and change with resolution.
- `resample=area` averages all of them, so small stamps look like the large ones seen from further away. Use it whenever stamps are smaller than about half the tile. It costs little: averaged copies are made once per pass, only at the sizes needed.
- `resample=fine` does the same and also keeps stamps smaller than a texel: they are drawn a texel and a half wide and as much fainter, so flecks and dust cover the same share of the tile at every size instead of breaking up.
- `resample=nearest` copies one texel unmixed. Use it when the pattern is an ID or a hard mask that must not gain values in between. It breaks up fine detail like bilinear does.
- `resample=bicubic` is a little sharper than bilinear for stamps near the full tile size.

```text
height = splatter(fall,.1,leaf.height,leaf.mask,resample=area)
```

Give the option by name, anywhere in the call. `filter=` is an older spelling of it and keeps working. Area weights the pattern by its mask, so whatever the pattern holds outside the mask does not bleed into the edge. A stamp drawn at the full tile size is unchanged. The square border of an unmasked stamp stays hard, which keeps grids free of seams. Stamps narrower than a texel can still be missed.

## One identity per piece

`stamp_regions(layout,mask[,mask...])` returns the visible part of every stamp as a [region](regions.md) grid. Pass the same masks as `splatter`, in the same order, and the same `resample`.

```text
pieces = stamp_regions(fall,leaf.mask,resample=area)
shade = region_random(pieces,5)
mean_height = region_stat(pieces,height)
```

Give each leaf, stone or tile its own color, roughness or tilt with `region_random`, using a different seed for each property. A piece owns a texel where its mask is above one half and no later piece does the same. Its identity is its place in the layout, not its position in the picture: it survives a higher `count`, thinning by `density`, another resolution and being partly covered. It changes with the order of a grid when `columns` or `rows` change. `region_gradient` and `region_map` follow the visible fragment, so for coordinates across a whole stamp splat `u()` or `v()` instead. See [leaf litter](../examples/leaf_litter.matdesk).

## Piles that cut into each other

By default a later stamp covers an earlier one, which suits leaves and paper. Stones, bark chips and scales are heights: where two meet, the higher one shows. Give these options by name, next to `resample`.

- `blend=max` keeps the higher value, so pieces cut into each other along natural lines. `blend=add` sums them, for lumps and stacked dust. The default is `blend=over`.
- `vary=.5` takes up to half of each stamp's brightness away at random. With heights this sinks some pieces below others; use .3 to .6 for gravel, where equal heights look printed.
- `stamp_tops(layout,pattern[,mask...],resample=,vary=)` returns the piece that shows at each place as a [region](regions.md). Give it the same heights, masks, `resample` and `vary` as the `splatter` with `blend=max`, then color each stone with `region_random`.

```text
bed = scatter_layout(4,900,.05,.13,360)
height = splatter(bed,0,stone.height,stone.mask,resample=area,blend=max,vary=.5)
pieces = stamp_tops(bed,stone.height,stone.mask,resample=area,vary=.5)
tint = region_random(pieces,3)
```

## Ordered grids

`grid_layout(columns,rows,seed=0,stagger=0,jitter=0,scale=1,degrees=0,density=1,size_map=1,rotation_map=1)` produces a reusable layout for the same `splatter` passes. See the [staggered bond and mapped marks](../examples/grid.matdesk).

- Choose 1–256 columns and rows. One candidate per cell starts at its center. Candidates are visited left to right, top to bottom; later stamps composite over earlier ones. No sorting after displacement. For alternating brick courses use `stagger=.5` with an even row count. Stagger shifts odd rows right by 0–1 cell. Odd row counts place two unshifted rows next to each other at the seam.
- Jitter 0–1 displaces each center independently by up to half a cell per axis. Sample the three optional gray maps bilinearly at that displaced center with wrapping. Clamp each sample to [0,1]. Density is the probability of keeping the stamp. Scale (0–1) times size map sets the fraction of a cell occupied per axis; zero skips it. Degrees (0–360) times rotation map gives a clockwise angle, not a random range. The seed controls jitter, thinning and variant choice on independent lanes. Editing density never moves surviving candidates.
- Rotation is in **cell space** before stretching to the rectangular cell. A full unrotated grid without jitter covers each destination texel exactly once. A 90° turn rotates the pattern inside that same footprint. Other angles or displaced centers can overlap, wrap or leave gaps. For undistorted stamps match the columns:rows ratio to the image aspect. The original scatter and path layouts still use UV squares.
- Share the same layout and variant masks for color, height and roughness. Placement depends only on the grid settings and controls, not the pattern. See [coverage, seam and cache tests](../tests/grid.rs).

## Rings

`ring_layout(rings,count,size,inner=.15,outer=.4,even=0,stagger=0,spiral=0,twist=0,start=0,arc=360,facing=out,seed=0)` places stamps around the middle of the tile.

- `count` is the number on the outer ring. With `even=0` every ring has as many, with `even=1` inner rings have fewer, so that the spacing along each ring stays the same.
- `stagger=.5` turns odd rings by half a gap. `twist` turns the outermost ones by up to that many degrees. `spiral=1` lets the radius grow along each ring, so all rings join into one spiral.
- `start` is the angle of the first stamp, clockwise from the top. An `arc` below 360 has a stamp at both of its ends. Stamps point away from the middle, or stay upright with `facing=up`.
- Move the whole figure off the middle with `stamp_move`.

## Change a layout

These steps take a layout and return one. They work on grids, scatters, rings and curves, in any order and any number. All settings are neutral by default.

```text
bricks = grid_layout(6,12,stagger=.5)
  | stamp_move(slide_x=.2,random_y=.05,seed=1)
  | stamp_size(random_x=.1,map=wear,seed=2)
  | stamp_turn(random=2,flip_x=.5,seed=3)
  | stamp_level(random=.4,seed=4)
height = splatter(bricks,0,brick.height,brick.mask,resample=area)
```

| Step | What it changes |
|---|---|
| `stamp_move` | All by `x`,`y`. Odd rows by `stagger_x`, odd columns by `stagger_y`. Each at random by `random_x`,`random_y`. Whole rows at random by `slide_x`, whole columns by `slide_y`. By `distance` times `map` towards `degrees`. Down the `slope` of a height map by `downhill`. |
| `stamp_size` | Times `x`,`y`. `random` takes up to that share off both sides, `random_x` and `random_y` off one. `map` scales both sides, or the one named by `axis`. `fit=square` undoes the stretch of cells that are not square. |
| `stamp_turn` | By `degrees` clockwise. At random within a range of `random` degrees around that, in multiples of `step` if given. By `map_degrees` times `map`. With a `slope` map the foot of the stamp points downhill. `flip_x`,`flip_y` mirror that share of the stamps. |
| `stamp_keep` | Drops stamps where `map` is not above `above`: at the center, anywhere inside (`test=inside` keeps only stamps that lie wholly in the mask) or everywhere (`test=touching`). `random` drops that share. |
| `stamp_pick` | Which variant of `splatter` each shows: `by=random`, in turn by `order`, `column` or `row` with `count` variants, or by `map`, 0 for the first and 1 for the last. |
| `stamp_order` | What lies on top: `reverse`, `random`, the small ones (`size`) or where a `map` is high. |
| `stamp_level` | Brightness of the pattern, which is height in a height pass: times `level`, less a `random` share, times `map`, times a ramp from 0 to 1 `by` order, column, row, size, x or y. |

- Random and moving ranges are full ranges: `random_x=1` moves by up to half a cell to either side, as `jitter` does. Lengths count in cells on a grid and in tiles elsewhere. Every map is read at the center of each stamp.
- `seed` belongs to the step alone. Changing the seed of one step leaves the others as they are, and dropping stamps never moves the rest.
- Turns happen in the space of the cell, so wide cells stretch a turned stamp. Put `stamp_size(fit=square)` before the turn to avoid it.
- A stamp keeps its identity through all steps, so `stamp_regions` and `stamp_tops` give the same piece the same number. `stamp_value(layout,pieces,what)` paints a number of each stamp on its piece: its order, column, row, center `x` or `y`, size, turn, level or variant. Use it to color pieces by their place, or grain by their turn.
- An evaluation is refused when stamps would cover the tile more than 256 times.

`blend=min` and `blend=subtract` are for dents: with `min` the lower value shows, so pits cut into each other. `subtract` takes the pattern away.

## Layouts along a curve

For pieces that are turned in space and rest on each other, see [solids](solids.md).

`packed_layout(seed,count,min,max[,degrees,gap,density,size_map,small,tight])` places random stamps that keep their distance, for stones, leaves, rivets or anything that lies side by side. Each stamp counts as a disc as wide as its side. The large ones are placed first and the small ones go where room is left, also across the border of the tile. A stamp that finds no room after 48 tries is left out, so a larger `count` fills more gaps. `gap` is the free space as a share of the size; below 0 the stamps overlap by that much, down to -0.75. `small=0` spreads the sizes evenly and `small=1` makes most of them small. `tight` compares up to 16 free places and takes the closest fit. `density` is the chance of a stamp at a place and `size_map` a factor on its size.

`curve_layout(path,seed,count,min,max,align=1)` produces the same kind of layout from a [path](path.md), evenly spaced by arc length instead of random. Everything above about `splatter` (backgrounds, masks, 2–16 variants, ordering, wrapping, aliasing) applies unchanged. It has no density of its own (add [steps](#change-a-layout) for that), and [settings](path.md#spacing-size-and-spread-along-a-path) for distance, size, offset and random turns; size and variant use the same random lanes as `scatter_layout`, and the same `count * max² <= 256` budget applies.

## Forest floor

[ForestFloor](../examples/forest_floor.matdesk) uses three editable Leaf → Veins graphs over procedural loam. Change `seed`, `count` or `green` in its header, or patch `fresh` independently in a loaded session. `fall` drives four aligned passes. Inspect the flat shaded `target/forest/preview.png`, the raw maps, a CPU quad and a non-square mask:

```sh
cargo build --release
target/release/matdesk examples/forest_floor.matdesk --pbr 768 768 target/forest
target/release/matdesk examples/forest_floor.matdesk --view quad 384 target/forest-quad.png
target/release/matdesk examples/forest_floor.matdesk mask 512 320 target/forest-mask.png
```
